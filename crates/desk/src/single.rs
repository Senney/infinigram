//! One running copy of the app: a second start hands its file to the first one and ends.
//!
//! Who is first is settled by a lock on a file in the settings folder, which the system lets go of when a process
//! ends, however it ends. The first one listens on a local socket (a named pipe on Windows) and writes its address
//! and a password to another file there, which only this person can read.

#[cfg(unix)]
use std::env;
use std::ffi::OsString;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use std::{fs, thread};

use interprocess::local_socket::{Listener, ListenerOptions, Name, Stream};
use serde::{Deserialize, Serialize};

use crate::files::Settings;
use crate::hex;

const LOCK: &str = "single.lock";
const ADDRESS: &str = "single.addr";
/// The most that is read from a second start.
const MOST: u64 = 1 << 20;
/// How long a second start tries to reach the first.
const PATIENCE: Duration = Duration::from_secs(5);

/// A second start, or the system asking for files. Bring the window forward, then open each file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Second {
    /// Files to open, with full paths. May be empty.
    pub files: Vec<PathBuf>,
}

/// What a start turns out to be.
pub enum Start {
    /// The only copy. Keep the value for as long as the app runs.
    First(Single),
    /// The running copy has the files. End now.
    HandedOver,
    /// Another copy runs but does not answer. End now too: two would overwrite each other's recovery copy.
    Unreachable,
}

/// Puts events into the first copy's queue: for files that the Mac opens by an event, not by an argument.
#[derive(Clone)]
pub struct Opener {
    events: Sender<Second>,
    notify: Arc<dyn Fn() + Send + Sync>,
}

impl Opener {
    /// Queues files to be opened.
    pub fn open(&self, files: Vec<PathBuf>) {
        if self.events.send(Second { files }).is_ok() {
            (self.notify)();
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Address {
    address: String,
    token: String,
}

#[derive(Serialize, Deserialize)]
struct Message {
    token: String,
    files: Vec<OsString>,
}

/// The first copy's end of the line.
pub struct Single {
    events: Receiver<Second>,
    opener: Opener,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    address: String,
    note: PathBuf,
    /// Held until the end.
    _lock: fs::File,
}

/// The file to open that the arguments name, as a full path: the first diagram after the program's own name.
pub fn file_from_args(args: &[OsString], cwd: &Path) -> Option<PathBuf> {
    args.iter()
        .skip(1)
        .map(Path::new)
        .find(|path| {
            path.extension()
                .is_some_and(|ending| ending.eq_ignore_ascii_case("izd"))
        })
        .map(|path| cwd.join(path))
}

/// Settles whether this is the only copy, and if not hands `files` (full paths) to the one that runs. `notify` is
/// called from another thread when [`Single::next`] has something. On an error the app can run all the same.
///
/// # Errors
///
/// When the settings folder or the lock file cannot be used, or listening fails.
pub fn start(
    settings: &Settings,
    files: &[PathBuf],
    notify: impl Fn() + Send + Sync + 'static,
) -> io::Result<Start> {
    settings.create()?;
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let lock = options.open(settings.path(LOCK))?;
    let until = Instant::now() + PATIENCE;
    loop {
        match lock.try_lock() {
            Ok(()) => return listen(settings, lock, Arc::new(notify)).map(Start::First),
            Err(fs::TryLockError::WouldBlock) => {}
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
        // The first one may still be starting, or may just have ended, which the next try at the lock finds.
        if hand_over(settings, files).is_ok() {
            return Ok(Start::HandedOver);
        }
        if Instant::now() > until {
            return Ok(Start::Unreachable);
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn read_address(settings: &Settings) -> io::Result<Address> {
    Ok(serde_json::from_slice(&fs::read(settings.path(ADDRESS))?)?)
}

#[cfg(unix)]
fn name_of(address: &str) -> io::Result<Name<'_>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName as _};
    address.to_fs_name::<GenericFilePath>()
}

#[cfg(windows)]
fn name_of(address: &str) -> io::Result<Name<'_>> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
    address.to_ns_name::<GenericNamespaced>()
}

fn hand_over(settings: &Settings, files: &[PathBuf]) -> io::Result<()> {
    use interprocess::local_socket::traits::Stream as _;
    use std::io::{BufRead as _, Read as _, Write as _};

    let first = read_address(settings)?;
    let message = Message {
        token: first.token,
        files: files
            .iter()
            .map(|file| file.clone().into_os_string())
            .collect(),
    };
    let mut line = serde_json::to_vec(&message)?;
    line.push(b'\n');
    let (send, receive) = mpsc::channel();
    // On its own thread, so that a copy that hangs does not hang this one.
    thread::Builder::new().spawn(move || {
        let answer = (|| {
            let mut stream = Stream::connect(name_of(&first.address)?)?;
            stream.write_all(&line)?;
            let mut answer = String::new();
            BufReader::new(stream.take(8)).read_line(&mut answer)?;
            Ok::<_, io::Error>(answer)
        })();
        let _ = send.send(answer);
    })?;
    match receive.recv_timeout(PATIENCE) {
        Ok(Ok(answer)) if answer.trim() == "ok" => Ok(()),
        _ => Err(io::ErrorKind::TimedOut.into()),
    }
}

fn random() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    Ok(hex::encode(&bytes))
}

/// A socket in the settings folder, or in a private folder of its own where that path is too long for one.
#[cfg(unix)]
fn new_address(settings: &Settings) -> io::Result<String> {
    // Systems allow a little over 100 bytes.
    const LONGEST: usize = 100;
    // Left over by a copy that crashed. Nobody else listens, as we hold the lock.
    if let Ok(old) = read_address(settings) {
        remove_socket(&old.address);
    }
    let here = settings.path("single.sock");
    if let Some(path) = here.to_str().filter(|path| path.len() < LONGEST) {
        let _ = fs::remove_file(path);
        return Ok(path.to_owned());
    }
    let name = format!("infinigram-{}", &random()?[..16]);
    let mut dir = env::temp_dir().join(&name);
    if dir.as_os_str().len() + 2 >= LONGEST {
        dir = Path::new("/tmp").join(&name);
    }
    let mut builder = fs::DirBuilder::new();
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    dir.join("s")
        .into_os_string()
        .into_string()
        .map_err(|_| io::ErrorKind::InvalidInput.into())
}

#[cfg(windows)]
fn new_address(_: &Settings) -> io::Result<String> {
    // Others may at most read from a pipe made with the default rules, and remote ones are refused.
    Ok(format!("infinigram-{}", random()?))
}

#[cfg(unix)]
fn remove_socket(address: &str) {
    let path = Path::new(address);
    let own_folder = path.parent().filter(|folder| {
        path.file_name().is_some_and(|name| name == "s")
            && folder
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("infinigram-"))
    });
    if path
        .file_name()
        .is_some_and(|name| name == "s" || name == "single.sock")
    {
        let _ = fs::remove_file(path);
    }
    if let Some(folder) = own_folder {
        let _ = fs::remove_dir(folder);
    }
}

#[cfg(windows)]
fn remove_socket(_: &str) {}

fn write_note(to: &Path, address: &Address) -> io::Result<()> {
    use std::io::Write as _;

    let _ = fs::remove_file(to);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(to)?.write_all(&serde_json::to_vec(address)?)
}

fn listen(
    settings: &Settings,
    lock: fs::File,
    notify: Arc<dyn Fn() + Send + Sync>,
) -> io::Result<Single> {
    use interprocess::local_socket::traits::ListenerExt as _;

    let address = Address {
        address: new_address(settings)?,
        token: random()?,
    };
    let listener: Listener = ListenerOptions::new()
        .name(name_of(&address.address)?)
        .create_sync()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&address.address, fs::Permissions::from_mode(0o600))?;
    }
    let note = settings.path(ADDRESS);
    write_note(&note, &address)?;
    let (send, events) = mpsc::channel();
    let opener = Opener {
        events: send,
        notify,
    };
    let stop = Arc::new(AtomicBool::new(false));
    let (opener_there, stopped, token) = (opener.clone(), Arc::clone(&stop), address.token);
    let thread = thread::Builder::new()
        .name("single".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else {
                    // Not to spin if the system keeps refusing.
                    thread::sleep(Duration::from_millis(100));
                    continue;
                };
                let (opener_there, token) = (opener_there.clone(), token.clone());
                // One that sends nothing does not keep the next one waiting.
                let _ = thread::Builder::new().spawn(move || serve(&stream, &token, &opener_there));
            }
        })?;
    Ok(Single {
        events,
        opener,
        stop,
        thread: Some(thread),
        address: address.address,
        note,
        _lock: lock,
    })
}

fn serve(stream: &Stream, token: &str, opener: &Opener) {
    use std::io::{BufRead as _, Read as _, Write as _};

    let mut reader = BufReader::new(stream.take(MOST));
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line).is_err() {
        return;
    }
    let Ok(message) = serde_json::from_slice::<Message>(&line) else {
        return;
    };
    if message.token != token {
        return;
    }
    opener.open(message.files.into_iter().map(PathBuf::from).collect());
    let mut back = stream;
    let _ = back.write_all(b"ok\n");
}

impl Single {
    /// The next second start, if one is waiting.
    #[must_use]
    pub fn next(&self) -> Option<Second> {
        self.events.try_recv().ok()
    }

    /// Waits this long for the next one.
    #[must_use]
    pub fn wait(&self, at_most: Duration) -> Option<Second> {
        self.events.recv_timeout(at_most).ok()
    }

    /// For events from the system.
    #[must_use]
    pub fn opener(&self) -> Opener {
        self.opener.clone()
    }
}

impl Drop for Single {
    fn drop(&mut self) {
        use interprocess::local_socket::traits::Stream as _;

        let _ = fs::remove_file(&self.note);
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the thread from waiting for the next one. The line stays open until then: on Windows, one that is closed
        // before the thread has started waiting goes unnoticed.
        let woke = name_of(&self.address).and_then(Stream::connect);
        if let Some(thread) = self.thread.take()
            && woke.is_ok()
        {
            let _ = thread.join();
        }
        drop(woke);
        remove_socket(&self.address);
    }
}
