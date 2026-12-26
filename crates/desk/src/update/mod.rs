//! Looks for a newer release on GitHub, of the same kind (stable or dev) as this one, downloads it in the background and
//! installs it when the app closes. Nothing about the person or their diagrams is sent.
//!
//! The app makes one [`Updater`], calls [`Updater::start`] once its window is up, shows what [`Status`] says, and calls
//! [`Updater::install`] when it is about to end.

mod net;
mod notice;
mod release;
mod system;

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

pub use net::{Http, Net, allowed, mac_proxy};
pub use notice::{AUTOMATIC, LOOKING, Notice, downloading, downloading_keep_working};
pub use release::{Asset, FEED, PER_PAGE, Platform, REPO, Release, newer, newest, read_release};
pub use system::{Launch, Os, System};

/// After launch, so that it does not slow the start down.
const FIRST: Duration = Duration::from_secs(10);
const EVERY: Duration = Duration::from_secs(4 * 3600);
const TRIES: u32 = 3;
const PAGES: usize = 10;

/// Waits until the app is closed, then swaps the two. If the new one cannot be put in place, the old one goes back.
/// Its arguments are the app's process id, the app, the new app, a place for the old one, and "1" to open it again.
pub const SWAP: &str = r#"
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
rm -rf "$4"
if mv "$2" "$4"; then
  if mv "$3" "$2"; then rm -rf "$4"; else rm -rf "$2"; mv "$4" "$2"; fi
fi
if [ "$5" = 1 ]; then open "$2"; fi
"#;

/// Where updating stands.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Phase {
    /// Nothing has been looked for.
    #[default]
    Idle,
    /// Asking GitHub.
    Checking,
    /// There is nothing newer.
    Newest,
    /// Fetching the new version.
    Downloading,
    /// Downloaded, and installed when the app closes.
    Ready,
    /// This copy cannot update itself, so get it from the web.
    Manual,
    /// Looking or downloading did not work.
    Failed,
}

/// What the window shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Status {
    /// Where updating stands.
    pub phase: Phase,
    /// The newest version known.
    pub version: String,
    /// The version that is running.
    pub current: String,
    /// Look for updates without being asked.
    pub auto: bool,
}

/// What the updater has to know about this copy of the app.
#[derive(Clone, Debug)]
pub struct Setup {
    /// The kind of system.
    pub platform: Platform,
    /// The version that is running, exactly as its release is tagged, without the "v".
    pub version: String,
    /// The app's own folder of data, the same as today's: `.../Infinigram`.
    pub data: PathBuf,
    /// The program that is running.
    pub exe: PathBuf,
    /// Where short-lived folders go.
    pub temp: PathBuf,
    /// False for development builds, which never update.
    pub packaged: bool,
    /// The single-file version, which cannot replace itself.
    pub portable: bool,
    /// Running for a test, off screen.
    pub hidden: bool,
    /// Another release list, for tests. Only used together with `hidden`, so that nothing else can point the app
    /// elsewhere.
    pub test_feed: Option<String>,
    /// The app's process id, which the swap on a Mac waits for.
    pub pid: u32,
}

impl Setup {
    /// This process. `packaged` must be true only for a build that was made to be installed.
    pub fn here(version: &str, data: PathBuf, packaged: bool) -> Self {
        Self {
            platform: Platform::here(),
            version: version.into(),
            data,
            exe: std::env::current_exe().unwrap_or_default(),
            temp: std::env::temp_dir(),
            packaged,
            portable: std::env::var_os("PORTABLE_EXECUTABLE_FILE").is_some(),
            hidden: false,
            test_feed: None,
            pid: std::process::id(),
        }
    }

    fn feed(&self) -> Option<&str> {
        self.test_feed.as_deref().filter(|_| self.hidden)
    }

    /// The origin of the test feed, with its "/". [`Http::new`] takes it.
    pub fn test_origin(&self) -> Option<String> {
        let feed = self.feed()?;
        let host = feed.find("://")? + 3;
        let end = feed[host..].find('/').map_or(feed.len(), |i| host + i);
        Some(format!("{}/", &feed[..end]))
    }

    /// The .app folder on a Mac, or the folder with the program on Windows.
    fn home(&self) -> PathBuf {
        let up = if self.platform == Platform::Mac { 3 } else { 1 };
        self.exe.ancestors().nth(up).unwrap_or(&self.exe).into()
    }

    /// A copy that was not installed, such as the single-file version or one run from source, cannot replace itself.
    pub fn replaceable(&self) -> bool {
        if !self.packaged {
            return false;
        }
        let home = self.home();
        match self.platform {
            Platform::Windows => !self.portable && home.join("Uninstall.exe").exists(),
            // A Mac runs a freshly downloaded app from a hidden read-only copy until someone moves it to Applications.
            Platform::Mac => {
                let name = home.to_string_lossy();
                name.ends_with(".app")
                    && !name.contains("/AppTranslocation/")
                    && writable(&home)
                    && home.parent().is_some_and(writable)
            }
            Platform::Linux => false,
        }
    }
}

#[cfg(unix)]
fn writable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: the pointer is to a string that ends in a zero and lives through the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}
#[cfg(not(unix))]
fn writable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| !m.permissions().readonly())
}

/// An update that is downloaded and checked: the installer on Windows, the new app itself on a Mac.
#[derive(Clone, Serialize, Deserialize)]
struct Ready {
    version: String,
    path: PathBuf,
    sha256: String,
    /// How often installing it was started.
    tries: u32,
}

/// `updates.json`, in the form today's app writes it.
#[derive(Clone, Serialize)]
struct Saved {
    auto: bool,
    ready: Option<Ready>,
}

fn load(file: &Path) -> Saved {
    let v: Value = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    Saved {
        auto: v["auto"].as_bool().unwrap_or(true),
        ready: Ready::deserialize(&v["ready"]).ok(),
    }
}

struct State {
    saved: Saved,
    /// Whether what was saved has been looked at again. Until then it is neither shown nor installed.
    checked: bool,
    phase: Phase,
    found: Option<Release>,
    restarting: bool,
    shutting_down: bool,
    error: Option<String>,
}

type Listener = Box<dyn Fn(Status) + Send + Sync>;

struct Inner {
    setup: Setup,
    net: Box<dyn Net>,
    system: Box<dyn System>,
    listener: Listener,
    state: Mutex<State>,
    /// Held while looking, so that there is only one look at a time.
    busy: Mutex<()>,
    looks: AtomicU64,
    /// Dropped with the last handle, which ends the timer.
    timer: Mutex<Option<Sender<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Finds, fetches and installs new versions. Clones share one state.
#[derive(Clone)]
pub struct Updater(Arc<Inner>);

impl Updater {
    /// `listener` hears every change of phase, on whatever thread made it.
    pub fn new(
        setup: Setup,
        net: impl Net + 'static,
        system: impl System + 'static,
        listener: impl Fn(Status) + Send + Sync + 'static,
    ) -> Self {
        let saved = load(&setup.data.join("updates.json"));
        Self(Arc::new(Inner {
            setup,
            net: Box::new(net),
            system: Box::new(system),
            listener: Box::new(listener),
            state: Mutex::new(State {
                saved,
                checked: false,
                phase: Phase::Idle,
                found: None,
                restarting: false,
                shutting_down: false,
                error: None,
            }),
            busy: Mutex::new(()),
            looks: AtomicU64::new(0),
            timer: Mutex::new(None),
        }))
    }

    /// Call once, when the app is up. Looks at what was left from last time, then checks now and then.
    pub fn start(&self) {
        let first = if self.0.setup.feed().is_some() {
            Duration::ZERO
        } else {
            FIRST
        };
        self.start_every(first, EVERY);
    }

    /// As [`Updater::start`], with other waits.
    pub fn start_every(&self, first: Duration, every: Duration) {
        let (send, receive) = mpsc::channel();
        *lock(&self.0.timer) = Some(send);
        let weak = Arc::downgrade(&self.0);
        std::thread::spawn(move || tick(&weak, &receive, first, every));
    }

    /// Where things stand.
    pub fn status(&self) -> Status {
        self.status_of(&lock(&self.0.state))
    }

    fn status_of(&self, state: &State) -> Status {
        let current = &self.0.setup.version;
        let ready = state.saved.ready.as_ref().filter(|_| state.checked);
        let phase = match ready {
            Some(r) if r.tries >= TRIES => Phase::Manual,
            Some(_) => Phase::Ready,
            None => state.phase,
        };
        Status {
            phase,
            version: ready
                .map(|r| &r.version)
                .or(state.found.as_ref().map(|f| &f.version))
                .unwrap_or(current)
                .clone(),
            current: current.clone(),
            auto: state.saved.auto,
        }
    }

    /// Where to download the version that the notice is about.
    pub fn page(&self) -> String {
        format!("{REPO}/releases/tag/v{}", self.status().version)
    }

    /// Why the last look failed, for a log.
    pub fn error(&self) -> Option<String> {
        lock(&self.0.state).error.clone()
    }

    fn automatic(&self) -> bool {
        let s = &self.0.setup;
        lock(&self.0.state).saved.auto && (s.feed().is_some() || (s.packaged && !s.hidden))
    }

    fn tell(&self) {
        (self.0.listener)(self.status());
    }

    fn set(&self, phase: Phase) {
        lock(&self.0.state).phase = phase;
        self.tell();
    }

    /// The switch in the menu.
    pub fn set_auto(&self, on: bool) {
        {
            let mut state = lock(&self.0.state);
            state.saved.auto = on;
            let _ = self.keep(&state.saved);
        }
        self.tell();
        if self.automatic() {
            self.check_in_background();
        }
    }

    fn folder(&self) -> PathBuf {
        self.0.setup.data.join("updates")
    }

    fn keep(&self, saved: &Saved) -> std::io::Result<()> {
        let data = &self.0.setup.data;
        fs::create_dir_all(data)?;
        let new = data.join("updates.json.saving");
        fs::write(&new, serde_json::to_vec(saved)?)?;
        fs::rename(new, data.join("updates.json"))
    }

    /// An update from last time: installed by now, or still waiting, for example because the computer was shut down.
    fn resume(&self) {
        let (ready, checked) = {
            let state = lock(&self.0.state);
            (state.saved.ready.clone(), state.checked)
        };
        if checked {
            return;
        }
        let intact = ready.as_ref().is_some_and(|r| {
            newer(&r.version, &self.0.setup.version)
                && self.0.setup.replaceable()
                && if self.0.setup.platform == Platform::Mac {
                    self.verify_app(&r.path).is_ok()
                } else {
                    digest(&r.path).is_ok_and(|d| d == r.sha256)
                }
        });
        {
            let mut state = lock(&self.0.state);
            state.checked = true;
            if ready.is_some() && !intact {
                state.saved.ready = None;
                let _ = self.keep(&state.saved);
            }
        }
        if ready.is_some() {
            self.tell();
        }
        self.tidy();
    }

    /// Empties the folder, except for the update that is ready.
    fn tidy(&self) {
        let keep = lock(&self.0.state)
            .saved
            .ready
            .as_ref()
            .and_then(|r| r.path.file_name().map(OsStr::to_os_string));
        for entry in fs::read_dir(self.folder()).into_iter().flatten().flatten() {
            if Some(entry.file_name()) == keep {
                continue;
            }
            // A link is removed itself, never what it points to.
            let _ = if entry.file_type().is_ok_and(|t| t.is_dir()) {
                fs::remove_dir_all(entry.path())
            } else {
                fs::remove_file(entry.path())
            };
        }
    }

    /// Looks for a newer version and fetches it, waiting until that is done. Never fails: what went wrong shows in the
    /// phase. A call made while another runs waits for that one instead.
    pub fn check(&self) -> Status {
        let seen = self.0.looks.load(Ordering::SeqCst);
        let _busy = lock(&self.0.busy);
        if self.0.looks.load(Ordering::SeqCst) == seen {
            self.resume();
            lock(&self.0.state).error = None;
            if let Err(why) = self.look() {
                lock(&self.0.state).error = Some(why);
                self.set(Phase::Failed);
            }
            self.0.looks.fetch_add(1, Ordering::SeqCst);
        }
        self.status()
    }

    /// [`Updater::check`] on its own thread. The receiver gets the status once it is over.
    pub fn check_in_background(&self) -> Receiver<Status> {
        let (send, receive) = mpsc::channel();
        let me = self.clone();
        std::thread::spawn(move || {
            // Nobody has to wait for it.
            let _ = send.send(me.check());
        });
        receive
    }

    fn look(&self) -> Result<(), String> {
        let setup = &self.0.setup;
        let (waiting, phase) = {
            let state = lock(&self.0.state);
            (
                state.saved.ready.as_ref().map(|r| r.version.clone()),
                state.phase,
            )
        };
        if waiting.is_none() {
            self.set(Phase::Checking);
        }
        let found = self.latest()?;
        lock(&self.0.state).found = found.clone();
        let than = waiting.as_ref().unwrap_or(&setup.version);
        let Some(found) = found.filter(|f| newer(&f.version, than)) else {
            self.set(if waiting.is_some() {
                phase
            } else {
                Phase::Newest
            });
            return Ok(());
        };
        let Some(file) = found.file.filter(|_| setup.replaceable()) else {
            self.set(Phase::Manual);
            return Ok(());
        };
        self.set(Phase::Downloading);
        let folder = self.folder();
        fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        self.tidy();
        let part = folder.join("part");
        self.download(&file, &part)?;
        let to = if setup.platform == Platform::Mac {
            let to = folder.join(format!("Infinigram-{}.app", found.version));
            self.unpack(&part, &to)?;
            to
        } else {
            let to = folder.join(&file.name);
            fs::rename(&part, &to).map_err(|e| e.to_string())?;
            to
        };
        {
            let mut state = lock(&self.0.state);
            state.saved.ready = Some(Ready {
                version: found.version,
                path: to,
                sha256: file.sha256,
                tries: 0,
            });
            let _ = self.keep(&state.saved);
        }
        self.tidy();
        self.set(Phase::Ready);
        Ok(())
    }

    /// GitHub lists the latest releases first. Many dev versions can come after the last stable one, so it may be pages
    /// down.
    fn latest(&self) -> Result<Option<Release>, String> {
        let setup = &self.0.setup;
        let from = setup.test_origin();
        let feed = setup.feed().unwrap_or(FEED);
        let and = if feed.contains('?') { '&' } else { '?' };
        for page in 1..=PAGES {
            let text = self.0.net.list(&format!("{feed}{and}page={page}"))?;
            let list: Value = serde_json::from_str(&text).map_err(|_| release::UNREADABLE)?;
            let best = newest(&list, setup.platform, &setup.version, from.as_deref())?;
            if best.is_some() || list.as_array().is_none_or(|l| l.len() < PER_PAGE) {
                return Ok(best);
            }
        }
        Ok(None)
    }

    fn download(&self, file: &Asset, to: &Path) -> Result<(), String> {
        const DAMAGED: &str = "The download was damaged.";
        let mut out = fs::File::create(to).map_err(|e| e.to_string())?;
        let mut from = self.0.net.file(&file.url)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut part = vec![0; 64 * 1024];
        loop {
            let n = from.read(&mut part).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            size += n as u64;
            if size > file.size {
                return Err("The download is larger than it should be.".into());
            }
            hash.update(&part[..n]);
            out.write_all(&part[..n]).map_err(|e| e.to_string())?;
        }
        if size != file.size || hex(&hash.finalize()) != file.sha256 {
            return Err(DAMAGED.into());
        }
        // All of it has to be on disk before it is run.
        out.sync_all().map_err(|e| e.to_string())
    }

    /// Takes the app out of the disk image, so that only a quick swap is left for when the app closes.
    fn unpack(&self, dmg: &Path, to: &Path) -> Result<(), String> {
        let system = &self.0.system;
        let mount = fresh_folder(&self.0.setup.temp).map_err(|e| e.to_string())?;
        let copied = system
            .run(
                "/usr/bin/hdiutil",
                &[
                    "attach".as_ref(),
                    dmg.as_os_str(),
                    "-nobrowse".as_ref(),
                    "-readonly".as_ref(),
                    "-mountpoint".as_ref(),
                    mount.as_os_str(),
                ],
            )
            .and_then(|()| {
                let app = mount.join("Infinigram.app");
                let copied = system.run("/usr/bin/ditto", &[app.as_os_str(), to.as_os_str()]);
                let _ = system.run(
                    "/usr/bin/hdiutil",
                    &["detach".as_ref(), mount.as_os_str(), "-force".as_ref()],
                );
                copied
            });
        // Only if it is empty: never what a disk image that stayed mounted holds.
        let _ = fs::remove_dir(&mount);
        copied?;
        self.verify_app(to)
    }

    fn verify_app(&self, app: &Path) -> Result<(), String> {
        self.0.system.run(
            "/usr/bin/codesign",
            &[
                "--verify".as_ref(),
                "--deep".as_ref(),
                "--strict".as_ref(),
                app.as_os_str(),
            ],
        )
    }

    /// For "Restart now". If it returns true, close the app; the new version opens afterwards. The person may still
    /// choose to stay, because of unsaved changes: then call [`Updater::stay`].
    pub fn restart(&self) -> bool {
        let ready = self.status().phase == Phase::Ready;
        if ready {
            lock(&self.0.state).restarting = true;
        }
        ready
    }

    /// Whether the app is closing in order to restart. A Mac app has to quit then, not only close its window.
    pub fn is_restarting(&self) -> bool {
        lock(&self.0.state).restarting
    }

    /// The app is not closing after all.
    pub fn stay(&self) {
        lock(&self.0.state).restarting = false;
    }

    /// The computer is shutting down (or, with false, is not after all). That leaves no time to install, and being cut
    /// off half-way could damage the app.
    pub fn shutdown(&self, now: bool) {
        lock(&self.0.state).shutting_down = now;
    }

    /// Call when the app is about to end.
    pub fn install(&self) {
        if self.status().phase != Phase::Ready {
            return;
        }
        let setup = &self.0.setup;
        let (ready, restarting) = {
            let mut state = lock(&self.0.state);
            if state.shutting_down {
                return;
            }
            let Some(ready) = state.saved.ready.as_mut() else {
                return;
            };
            ready.tries += 1;
            let ready = ready.clone();
            // Without a count, an update that never works would be tried forever.
            if self.keep(&state.saved).is_err() {
                return;
            }
            (ready, state.restarting)
        };
        let folder = self.folder();
        let launch = if setup.platform == Platform::Windows {
            // The installer wants its folder last and without quotes, even when it has spaces.
            let mut args: Vec<OsString> = vec!["/S".into(), "/UPDATE".into()];
            if restarting {
                args.push("/RELAUNCH".into());
            }
            let mut to = OsString::from("/D=");
            to.push(setup.home());
            args.push(to);
            Launch {
                program: ready.path,
                args,
                cwd: folder,
                verbatim: true,
            }
        } else {
            let old = folder.join("old.app");
            let args = vec![
                "-c".into(),
                SWAP.into(),
                "sh".into(),
                setup.pid.to_string().into(),
                setup.home().into(),
                ready.path.into(),
                old.into(),
                if restarting { "1" } else { "0" }.into(),
            ];
            Launch {
                program: "/bin/sh".into(),
                args,
                cwd: folder,
                verbatim: false,
            }
        };
        if let Err(why) = self.0.system.start(&launch) {
            lock(&self.0.state).error = Some(why);
        }
    }
}

fn tick(weak: &Weak<Inner>, stop: &Receiver<()>, first: Duration, every: Duration) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let me = Updater(inner);
    {
        let _busy = lock(&me.0.busy);
        me.resume();
    }
    drop(me);
    let mut wait = first;
    while stop.recv_timeout(wait) == Err(RecvTimeoutError::Timeout) {
        let Some(inner) = weak.upgrade() else {
            return;
        };
        let me = Updater(inner);
        if me.automatic() {
            me.check();
        }
        wait = every;
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(file: &Path) -> std::io::Result<String> {
    let mut hash = Sha256::new();
    let mut from = fs::File::open(file)?;
    let mut part = vec![0; 64 * 1024];
    loop {
        match from.read(&mut part)? {
            0 => return Ok(hex(&hash.finalize())),
            n => hash.update(&part[..n]),
        }
    }
}

/// A new folder that only this person can read, to mount a disk image on.
fn fresh_folder(in_: &Path) -> std::io::Result<PathBuf> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut last = std::io::ErrorKind::AlreadyExists.into();
    for n in 0..100u128 {
        let path = in_.join(format!(
            "infinigram-{:x}-{:x}",
            std::process::id(),
            time + n
        ));
        match builder.create(&path) {
            Ok(()) => return Ok(path),
            Err(e) => last = e,
        }
    }
    Err(last)
}
