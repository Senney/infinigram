//! The updater without an installed app: which releases it takes and what it does with them, against a
//! server on this computer and pretend commands.

use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, fs, process, thread};

use infinigram_desk::update;
#[cfg(unix)]
use infinigram_desk::update::SWAP;
use infinigram_desk::update::{
    FEED, Http, Launch, Net, PER_PAGE, Phase, Platform, REPO, Reached, Release, Setup, Shutdown,
    Status, System, SystemError, Updater,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FILE: &[u8] = b"pretend installer";

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::new(), |mut text, byte| {
            write!(text, "{byte:02x}").expect("a String takes all");
            text
        })
}

// ---------- reading releases ----------

fn asset(name: &str) -> Value {
    json!({
        "name": name, "size": 5, "digest": format!("sha256:{SHA}"),
        "browser_download_url": format!("{REPO}/releases/download/v0.5.0/{name}"),
    })
}
fn tagged(version: &str, prerelease: bool) -> Value {
    json!({ "tag_name": format!("v{version}"), "prerelease": prerelease, "assets": [] })
}
fn pick(list: &[Value], platform: Platform, current: &str) -> Option<String> {
    update::newest(&json!(list), platform, current, None)
        .expect("the list is read")
        .map(|release| release.version)
}

#[test]
fn versions_are_compared_as_numbers() {
    assert!(update::newer("0.4.10", "0.4.9"));
    assert!(update::newer("v1.0.0", "0.9.9"));
    assert!(!update::newer("0.4.1", "0.4.1"));
    assert!(!update::newer("0.4.9", "0.5.0"));
    assert!(!update::newer("nightly", "0.4.0"));
    assert!(!update::newer("1.0.0.0", "0.4.0"));
    assert!(!update::newer("+1.0.0", "0.4.0"));
}

#[test]
fn dev_versions_are_compared_by_version_then_by_time() {
    assert!(update::newer(
        "0.4.5-dev.1798192800000",
        "0.4.5-dev.1798192799000"
    ));
    assert!(!update::newer(
        "0.4.5-dev.1798192799000",
        "0.4.5-dev.1798192800000"
    ));
    assert!(update::newer("0.5.1-dev.1", "0.4.5-dev.2"));
}

#[test]
fn stable_and_dev_versions_never_replace_each_other() {
    assert!(!update::newer("0.4.5-dev.2", "0.4.4"));
    assert!(!update::newer("0.5.0", "0.4.5-dev.2"));
    let list = [
        tagged("0.5.1-dev.4", true),
        tagged("0.6.0", true),
        tagged("0.5.0", false),
        tagged("0.4.5-dev.3", true),
    ];
    let linux = Platform::Linux;
    assert_eq!(pick(&list, linux, "0.4.4").as_deref(), Some("0.5.0"));
    assert_eq!(
        pick(&list, linux, "0.4.5-dev.2").as_deref(),
        Some("0.5.1-dev.4")
    );
    assert_eq!(pick(&list[2..3], linux, "0.4.5-dev.2"), None);
}

#[test]
fn picks_the_file_for_the_computer() {
    let release = json!({ "tag_name": "v0.5.0", "assets": [asset("Infinigram-0.5.0.dmg"), asset("Infinigram-Setup-0.5.0.exe")] });
    let file = |page| {
        update::read_release(&release, page, None)
            .expect("the release is read")
            .file
    };
    let windows = file(Platform::Windows).expect("there is a file for this system");
    assert_eq!(windows.name, "Infinigram-Setup-0.5.0.exe");
    assert_eq!(windows.sha256, SHA);
    assert_eq!(
        file(Platform::Mac)
            .expect("there is a file for this system")
            .name,
        "Infinigram-0.5.0.dmg"
    );
    assert_eq!(
        update::read_release(&release, Platform::Linux, None).expect("the release is read"),
        Release {
            version: "0.5.0".into(),
            page: format!("{REPO}/releases/tag/v0.5.0"),
            file: None
        }
    );
}

#[test]
fn refuses_files_without_a_checksum_or_from_somewhere_else() {
    let name = "Infinigram-Setup-0.5.0.exe";
    for (key, value) in [
        ("digest", Value::Null),
        ("digest", json!("sha256:abc")),
        ("size", json!(0)),
        (
            "browser_download_url",
            json!(format!("https://example.com/{name}")),
        ),
    ] {
        let mut asset = asset(name);
        asset[key] = value;
        let release = json!({ "tag_name": "v0.5.0", "assets": [asset] });
        assert_eq!(
            update::read_release(&release, Platform::Windows, None)
                .expect("the release is read")
                .file,
            None
        );
    }
}

#[test]
fn refuses_an_answer_that_is_not_a_release() {
    for release in [
        json!({ "message": "rate limit" }),
        json!({ "tag_name": "v1/../../x" }),
        json!({ "tag_name": "v1.0.0-dev.1/../x" }),
    ] {
        assert!(update::read_release(&release, Platform::Windows, None).is_err());
        assert!(update::newest(&release, Platform::Windows, "0.5.0", None).is_err());
    }
}

#[test]
fn a_release_without_a_file_for_this_system_does_not_count() {
    let at = |version: &str, names: &[&str]| {
        let assets: Vec<Value> = names
            .iter()
            .map(|n| {
                let mut asset = asset(n);
                asset["browser_download_url"] =
                    json!(format!("{REPO}/releases/download/v{version}/{n}"));
                asset
            })
            .collect();
        json!({ "tag_name": format!("v{version}"), "assets": assets })
    };
    let mut list = vec![
        at("0.5.10", &["Infinigram-0.5.10.dmg"]),
        at(
            "0.5.9",
            &["Infinigram-0.5.9.dmg", "Infinigram-Setup-0.5.9.exe"],
        ),
        at("0.5.8", &["Infinigram-Setup-0.5.8.exe"]),
    ];
    assert_eq!(
        pick(&list, Platform::Mac, "0.5.0").as_deref(),
        Some("0.5.10")
    );
    assert_eq!(
        pick(&list, Platform::Windows, "0.5.0").as_deref(),
        Some("0.5.9")
    );
    assert_eq!(
        pick(&list, Platform::Linux, "0.5.0").as_deref(),
        Some("0.5.10")
    );
    assert_eq!(pick(&list[..1], Platform::Windows, "0.5.0"), None);
    list[1]["draft"] = json!(true);
    assert_eq!(
        pick(&list[1..], Platform::Windows, "0.5.0").as_deref(),
        Some("0.5.8")
    );
}

// ---------- the network ----------

#[test]
fn only_goes_to_github_and_the_test_server() {
    let test = Some("http://127.0.0.1:5/");
    for url in [
        FEED,
        "https://github.com/x",
        "https://release-assets.githubusercontent.com/x?sig=1",
    ] {
        assert!(update::allowed(url, None), "{url}");
    }
    for url in [
        "http://github.com/x",
        "https://example.com/",
        "https://github.com.example.com/",
        "https://github.com@example.com/",
        "https://evilgithubusercontent.com/",
        "http://127.0.0.1:5/x",
        "file:///etc/passwd",
    ] {
        assert!(!update::allowed(url, None), "{url}");
    }
    assert!(update::allowed("http://127.0.0.1:5/x", test));
    assert!(!update::allowed("http://127.0.0.1:55/x", test));
}

#[test]
fn reads_the_proxy_of_a_mac() {
    let on =
        "<dictionary> {\n  HTTPSEnable : 1\n  HTTPSPort : 8080\n  HTTPSProxy : proxy.example\n}\n";
    assert_eq!(
        update::mac_proxy(on).as_deref(),
        Some("http://proxy.example:8080")
    );
    assert_eq!(
        update::mac_proxy(&on.replace("Enable : 1", "Enable : 0")),
        None
    );
    assert_eq!(update::mac_proxy(""), None);
}

// ---------- the pretend release page ----------

#[derive(Default)]
struct Page {
    /// What the first and later pages of the list hold.
    pages: Vec<Value>,
    status: u16,
    /// What the file address gives; `stall` holds back the second half.
    file: Vec<u8>,
    stall: bool,
    redirect: Option<String>,
    /// The request lines and headers that came in.
    seen: Vec<String>,
}

#[derive(Clone)]
struct Server {
    origin: String,
    page: Arc<Mutex<Page>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local port is free");
        let origin = format!(
            "http://{}/",
            listener.local_addr().expect("the listener has an address")
        );
        let page = Arc::new(Mutex::new(Page {
            status: 200,
            file: FILE.to_vec(),
            ..Page::default()
        }));
        let shared = Arc::clone(&page);
        thread::spawn(move || {
            let streams = listener.incoming().flatten();
            for stream in streams {
                let shared = Arc::clone(&shared);
                thread::spawn(move || serve(stream, &shared));
            }
        });
        Self { origin, page }
    }

    fn release(&self, version: &str) -> Value {
        let asset = |name: String| {
            json!({
                "name": name, "size": FILE.len(), "digest": format!("sha256:{}", sha(FILE)),
                "browser_download_url": format!("{}{name}", self.origin),
            })
        };
        json!({
            "tag_name": format!("v{version}"), "prerelease": version.contains("-dev."),
            "assets": [asset(format!("Infinigram-Setup-{version}.exe")), asset(format!("Infinigram-{version}.dmg"))],
        })
    }

    fn offer(&self, version: &str) {
        let list = json!([self.release(version)]);
        self.page
            .lock()
            .expect("no test thread panicked while holding it")
            .pages = vec![list];
    }

    fn asked(&self) -> usize {
        self.page
            .lock()
            .expect("no test thread panicked while holding it")
            .seen
            .len()
    }
}

fn serve(stream: TcpStream, page: &Mutex<Page>) {
    let mut reader = BufReader::new(stream.try_clone().expect("the stream is cloned"));
    let mut head = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        head += &line;
    }
    let path = head.split(' ').nth(1).unwrap_or("").to_string();
    let (status, extra, body, stall) = {
        let mut page = page
            .lock()
            .expect("no test thread panicked while holding it");
        page.seen.push(head);
        if let Some(to) = path
            .strip_prefix("/moved")
            .and_then(|_| page.redirect.clone())
        {
            (302, format!("location: {to}\r\n"), Vec::new(), false)
        } else if path.starts_with("/latest") {
            let n: usize = path
                .rsplit_once("page=")
                .map_or(1, |(_, n)| n.parse().expect("it is a number"));
            let list = page.pages.get(n - 1).cloned().unwrap_or(json!([]));
            (
                page.status,
                String::new(),
                list.to_string().into_bytes(),
                false,
            )
        } else {
            (200, String::new(), page.file.clone(), page.stall)
        }
    };
    let mut out = stream;
    let _ = write!(
        out,
        "HTTP/1.1 {status} X\r\n{extra}content-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    if stall {
        let _ = out.write_all(&body[..body.len() / 2]);
        thread::sleep(Duration::from_secs(3));
    } else {
        let _ = out.write_all(&body);
    }
}

// ---------- pretend commands ----------

#[derive(Default)]
struct Commands {
    ran: Vec<Vec<OsString>>,
    started: Vec<Launch>,
    fail: Option<&'static str>,
}

#[derive(Clone, Default)]
struct Pretend(Arc<Mutex<Commands>>);

impl System for Pretend {
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<(), SystemError> {
        let mut c = self
            .0
            .lock()
            .expect("no test thread panicked while holding it");
        let mut line = vec![OsString::from(program)];
        line.extend(args.iter().map(|arg| arg.to_os_string()));
        c.ran.push(line);
        if c.fail.is_some_and(|f| program.ends_with(f)) {
            return Err(SystemError::Other("no".into()));
        }
        // ditto "copies" the app.
        if program.ends_with("ditto") {
            fs::create_dir_all(Path::new(args[1]).join("Contents")).expect("a folder is made");
        }
        Ok(())
    }

    fn start(&self, launch: &Launch) -> Result<(), SystemError> {
        self.0
            .lock()
            .expect("no test thread panicked while holding it")
            .started
            .push(launch.clone());
        Ok(())
    }
}

// ---------- the app ----------

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("infinigram-update-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("a folder is made");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An installed copy of one system, in a folder of its own.
fn installed(dir: &Folder, server: &Server, platform: Platform, version: &str) -> Setup {
    let exe = match platform {
        Platform::Mac => dir.0.join("apps/Infinigram.app/Contents/MacOS/Infinigram"),
        _ => dir.0.join("My Programs/Infinigram/Infinigram.exe"),
    };
    fs::create_dir_all(exe.parent().expect("the path has a folder")).expect("a folder is made");
    if platform == Platform::Windows {
        fs::write(exe.with_file_name("Uninstall.exe"), "").expect("the file is written");
    }
    fs::create_dir_all(dir.0.join("temp")).expect("a folder is made");
    Setup {
        platform,
        version: version.into(),
        data: dir.0.join("data"),
        exe,
        temp: dir.0.join("temp"),
        packaged: true,
        portable: false,
        hidden: true,
        test_feed: Some(format!("{}latest", server.origin)),
        pid: 4242,
    }
}

type Heard = Arc<Mutex<Vec<Status>>>;

fn open(setup: &Setup, commands: &Pretend) -> (Updater, Heard) {
    let heard = Heard::default();
    let into = Arc::clone(&heard);
    let updater = Updater::new(
        setup.clone(),
        Http::new(setup.test_origin()),
        commands.clone(),
        move |status| {
            into.lock()
                .expect("no test thread panicked while holding it")
                .push(status);
        },
    );
    (updater, heard)
}

fn state(setup: &Setup) -> Value {
    serde_json::from_slice(&fs::read(setup.data.join("updates.json")).expect("the file is read"))
        .expect("it is JSON")
}

fn names(folder: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(folder).map_or_default(|d| {
        d.flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect()
    });
    out.sort();
    out
}

fn until(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "waited too long for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn says_nothing_when_there_is_nothing_newer_and_answers_when_asked() {
    let (dir, server) = (Folder::new("nothing"), Server::new());
    server.offer("0.0.1");
    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let (updater, _) = open(&setup, &Pretend::default());
    let status = updater.check();
    assert_eq!(status.phase, Phase::Newest);
    assert_eq!(status.notice(), None);
    assert_eq!(status.menu_label(), "Check for updates");
    assert_eq!(
        status
            .answer(Reached::Looking)
            .expect("there is something to say"),
        "You have the newest version, 0.4.0."
    );

    server
        .page
        .lock()
        .expect("no test thread panicked while holding it")
        .status = 500;
    let status = updater
        .check_in_background()
        .recv()
        .expect("the check ends");
    assert_eq!(status.phase, Phase::Failed);
    assert_eq!(status.notice(), None);
    assert_eq!(
        updater.error().expect("the check failed"),
        "GitHub answered 500."
    );
    assert_eq!(
        status
            .answer(Reached::Looking)
            .expect("there is something to say"),
        "GitHub could not be reached to look for updates."
    );
    assert_eq!(
        status
            .answer(Reached::Downloading)
            .expect("there is something to say"),
        "The update could not be downloaded. Please try again later."
    );

    // The app says who it is, and nothing about the computer.
    let head = server
        .page
        .lock()
        .expect("no test thread panicked while holding it")
        .seen[0]
        .to_lowercase();
    assert!(head.starts_with("get /latest?page=1 "), "{head}");
    assert!(head.contains("user-agent: infinigram\r\n"), "{head}");
    assert!(
        head.contains("accept: application/vnd.github+json"),
        "{head}"
    );
}

#[test]
fn looks_for_nothing_when_automatic_updates_are_off() {
    let (dir, server) = (Folder::new("off"), Server::new());
    server.offer("99.0.0");
    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let (updater, heard) = open(&setup, &Pretend::default());
    updater.set_auto(false);
    assert!(
        !heard
            .lock()
            .expect("no test thread panicked while holding it")
            .last()
            .expect("something was heard")
            .auto
    );
    assert_eq!(state(&setup), json!({ "auto": false, "ready": null }));
    drop(updater);

    let (updater, _) = open(&setup, &Pretend::default());
    updater.start();
    thread::sleep(Duration::from_millis(300));
    assert_eq!(server.asked(), 0);
    let status = updater.status();
    assert_eq!((status.phase, status.auto), (Phase::Idle, false));

    // Turning it on looks at once.
    updater.set_auto(true);
    until("the download", || updater.status().phase == Phase::Ready);
}

#[test]
fn a_development_build_never_looks_by_itself_nor_updates() {
    let (dir, server) = (Folder::new("source"), Server::new());
    server.offer("99.0.0");
    let mut setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    setup.packaged = false;
    setup.hidden = false;
    // Without `hidden`, the other feed is not listened to.
    assert_eq!(setup.test_origin(), None);
    let (updater, _) = open(&setup, &Pretend::default());
    updater.start_every(Duration::ZERO, Duration::from_millis(10));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(updater.status().phase, Phase::Idle);
    assert_eq!(server.asked(), 0);
}

type Change = fn(&mut Setup);

#[test]
fn a_copy_that_cannot_update_itself_points_to_the_download() {
    let (dir, server) = (Folder::new("manual"), Server::new());
    server.offer("99.0.0");
    let cases: [(Platform, Change); 5] = [
        (Platform::Windows, |setup| setup.packaged = false),
        (Platform::Windows, |setup| setup.portable = true),
        (Platform::Windows, |setup| {
            setup.exe = setup.temp.join("Infinigram.exe");
        }),
        (Platform::Mac, |setup| {
            setup.exe = setup
                .temp
                .join("AppTranslocation/x/Infinigram.app/Contents/MacOS/Infinigram");
        }),
        (Platform::Linux, |_| {}),
    ];
    for (platform, change) in cases {
        let mut setup = installed(&dir, &server, platform, "0.4.0");
        change(&mut setup);
        let (updater, _) = open(&setup, &Pretend::default());
        let status = updater.check();
        assert_eq!(status.phase, Phase::Manual, "{setup:?}");
        let notice = status.notice().expect("there is a notice");
        assert_eq!(notice.text, "Version 99.0.0 is out");
        assert_eq!(notice.button, "Download");
        assert_eq!(notice.title, "You have version 0.4.0.");
        assert_eq!(updater.page(), format!("{REPO}/releases/tag/v99.0.0"));
        assert!(!updater.restart());
        updater.install();
    }
}

#[test]
fn downloads_past_the_other_kind_installs_on_close_and_restarts() {
    let (dir, server) = (Folder::new("windows"), Server::new());
    // The first page only has higher versions of the other kind; the newest of ours is only out for Macs.
    let other: Vec<Value> = (0..PER_PAGE)
        .map(|i| server.release(&format!("100.0.{i}-dev.1798192800000")))
        .collect();
    let mut mac_only = server.release("99.0.1");
    mac_only["assets"]
        .as_array_mut()
        .expect("it is a list")
        .remove(0);
    let list = vec![json!(other), json!([mac_only, server.release("99.0.0")])];
    server
        .page
        .lock()
        .expect("no test thread panicked while holding it")
        .pages = list;

    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let commands = Pretend::default();
    let (updater, heard) = open(&setup, &commands);
    updater.start();
    // It is told just after the state changes.
    until("the news of the download", || {
        heard
            .lock()
            .expect("no test thread panicked while holding it")
            .last()
            .map(|status| status.phase)
            == Some(Phase::Ready)
    });
    let phases: Vec<Phase> = heard
        .lock()
        .expect("no test thread panicked while holding it")
        .iter()
        .map(|status| status.phase)
        .collect();
    assert_eq!(phases, [Phase::Checking, Phase::Downloading, Phase::Ready]);
    let status = updater.status();
    assert_eq!(status.version, "99.0.0");
    let notice = status.notice().expect("there is a notice");
    assert_eq!(
        (notice.text.as_str(), notice.button),
        ("Update ready", "Restart now")
    );
    assert_eq!(
        notice.title,
        "Infinigram 99.0.0 installs when you close the app."
    );
    assert_eq!(notice.key, (Phase::Ready, "99.0.0".into()));
    assert_eq!(status.menu_label(), "Restart to update to 99.0.0");

    // The folder and the state are as today's app leaves them.
    let folder = setup.data.join("updates");
    let file = folder.join("Infinigram-Setup-99.0.0.exe");
    assert_eq!(names(&folder), ["Infinigram-Setup-99.0.0.exe"]);
    let ready = json!({ "version": "99.0.0", "path": file, "sha256": sha(FILE), "tries": 0 });
    assert_eq!(state(&setup), json!({ "auto": true, "ready": ready }));

    // Closing installs, and stays closed.
    updater.install();
    let started = commands
        .0
        .lock()
        .expect("no test thread panicked while holding it")
        .started
        .clone();
    let mut to = OsString::from("/D=");
    to.push(setup.exe.parent().expect("the path has a folder"));
    assert_eq!(
        started,
        [Launch {
            program: file,
            args: vec!["/S".into(), "/UPDATE".into(), to.clone()],
            cwd: folder,
            verbatim: true,
        }]
    );
    assert_eq!(state(&setup)["ready"]["tries"], 1);

    // "Restart now" installs and opens the app again. The waiting update is taken up without a new download.
    let asked = server.asked();
    let (updater, _) = open(&setup, &commands);
    assert_eq!(updater.status().phase, Phase::Idle, "not looked at yet");
    updater.start_every(Duration::from_secs(60), Duration::from_secs(60));
    until("the resume", || updater.status().phase == Phase::Ready);
    assert_eq!(server.asked(), asked);
    assert!(updater.restart());
    assert!(updater.is_restarting());
    updater.stay();
    assert!(!updater.is_restarting());
    assert!(updater.restart());
    updater.install();
    let last = commands
        .0
        .lock()
        .expect("no test thread panicked while holding it")
        .started
        .pop()
        .expect("something was started");
    assert_eq!(
        last.args,
        ["/S".into(), "/UPDATE".into(), "/RELAUNCH".into(), to]
    );
}

#[test]
fn stops_after_three_tries_and_takes_a_newer_version() {
    let (dir, server) = (Folder::new("tries"), Server::new());
    server.offer("99.0.0");
    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let commands = Pretend::default();
    for _ in 0..3 {
        let (updater, _) = open(&setup, &commands);
        assert_eq!(updater.check().phase, Phase::Ready);
        updater.install();
    }
    let (updater, _) = open(&setup, &commands);
    let status = updater.check();
    assert_eq!(status.phase, Phase::Manual);
    assert_eq!(
        status.notice().expect("there is a notice").text,
        "Version 99.0.0 is out"
    );
    updater.install();
    assert_eq!(
        commands
            .0
            .lock()
            .expect("no test thread panicked while holding it")
            .started
            .len(),
        3
    );

    server.offer("99.0.1");
    assert_eq!(updater.check().phase, Phase::Ready);
    assert_eq!(state(&setup)["ready"]["tries"], 0);
    assert_eq!(
        names(&setup.data.join("updates")),
        ["Infinigram-Setup-99.0.1.exe"]
    );
}

#[test]
fn nothing_is_installed_while_shutting_down() {
    let (dir, server) = (Folder::new("shutdown"), Server::new());
    server.offer("99.0.0");
    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let commands = Pretend::default();
    let (updater, _) = open(&setup, &commands);
    updater.check();
    updater.shutdown(Shutdown::Begun);
    updater.install();
    assert!(
        commands
            .0
            .lock()
            .expect("no test thread panicked while holding it")
            .started
            .is_empty(),
        "nothing is started"
    );
    assert_eq!(state(&setup)["ready"]["tries"], 0);
    updater.shutdown(Shutdown::CalledOff);
    updater.install();
    assert_eq!(
        commands
            .0
            .lock()
            .expect("no test thread panicked while holding it")
            .started
            .len(),
        1
    );
}

#[test]
fn takes_up_what_today_left_and_drops_what_is_no_good() {
    let (dir, server) = (Folder::new("resume"), Server::new());
    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let folder = setup.data.join("updates");
    let file = folder.join("Infinigram-Setup-0.4.1.exe");
    let leave = |version: &str, contents: &[u8]| {
        fs::create_dir_all(folder.join("Infinigram-0.3.0.app")).expect("a folder is made");
        fs::write(folder.join("part"), "half").expect("the file is written");
        fs::write(&file, contents).expect("the file is written");
        // As `JSON.stringify` writes it.
        let text = format!(
            r#"{{"auto":true,"ready":{{"version":"{version}","path":{},"sha256":"{}","tries":2}}}}"#,
            json!(file),
            sha(FILE)
        );
        fs::write(setup.data.join("updates.json"), text).expect("the file is written");
    };
    let resumed = || {
        server
            .page
            .lock()
            .expect("no test thread panicked while holding it")
            .status = 500;
        let (updater, _) = open(&setup, &Pretend::default());
        updater.check()
    };

    leave("0.4.1", FILE);
    let status = resumed();
    assert_eq!(
        (status.phase, status.version.as_str()),
        (Phase::Ready, "0.4.1")
    );
    assert_eq!(names(&folder), ["Infinigram-Setup-0.4.1.exe"]);

    // Installed by now, or damaged.
    for (version, contents) in [("0.4.0", FILE), ("0.4.1", &b"changed"[..])] {
        leave(version, contents);
        assert_eq!(resumed().phase, Phase::Failed);
        assert_eq!(state(&setup)["ready"], Value::Null);
        let left = names(&folder);
        assert!(left.is_empty(), "{left:?}");
    }

    // A file that cannot be read starts afresh.
    fs::write(setup.data.join("updates.json"), "{").expect("the file is written");
    assert!(resumed().auto);
}

#[test]
fn refuses_a_damaged_download() {
    let (dir, server) = (Folder::new("damaged"), Server::new());
    server.offer("99.0.0");
    let setup = installed(&dir, &server, Platform::Windows, "0.4.0");
    let commands = Pretend::default();
    let (updater, _) = open(&setup, &commands);
    for (file, why) in [
        (b"pretend installeR".to_vec(), "The download was damaged."),
        (b"short".to_vec(), "The download was damaged."),
        (
            [FILE, b"and more"].concat(),
            "The download is larger than it should be.",
        ),
    ] {
        server
            .page
            .lock()
            .expect("no test thread panicked while holding it")
            .file = file;
        let status = updater.check();
        assert_eq!(status.phase, Phase::Failed);
        assert_eq!(status.notice(), None);
        assert_eq!(updater.error().expect("the check failed"), why);
        updater.install();
    }
    assert!(
        commands
            .0
            .lock()
            .expect("no test thread panicked while holding it")
            .started
            .is_empty(),
        "nothing is started"
    );
}

#[test]
fn gives_up_a_stalled_download() {
    let server = Server::new();
    server
        .page
        .lock()
        .expect("no test thread panicked while holding it")
        .stall = true;
    let http = Http::with_stall(Some(server.origin.clone()), Duration::from_millis(300));
    let mut body = http
        .file(&format!("{}file", server.origin))
        .expect("the answer starts");
    let started = Instant::now();
    assert!(body.read_to_end(&mut Vec::new()).is_err());
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn follows_redirects_only_where_allowed() {
    let server = Server::new();
    let http = Http::new(Some(server.origin.clone()));
    let moved = format!("{}moved", server.origin);
    let get = |to: &str| {
        server
            .page
            .lock()
            .expect("no test thread panicked while holding it")
            .redirect = Some(to.into());
        let mut body = Vec::new();
        http.file(&moved)
            .map(|mut release| release.read_to_end(&mut body).map(|_| body))
    };
    for to in ["/file", &format!("{}file", server.origin)] {
        assert_eq!(
            get(to)
                .expect("the address is allowed")
                .expect("the answer is read"),
            FILE
        );
    }
    for to in [
        "https://example.com/file",
        "http://github.com/file",
        "//example.com/file",
    ] {
        assert!(
            get(to)
                .expect_err("it is refused")
                .to_string()
                .starts_with("Refused"),
            "{to}"
        );
    }
    assert_eq!(
        get("/moved").expect_err("it is refused").to_string(),
        "Too many redirects."
    );
    assert!(http.file("https://example.com/x").is_err());
}

// ---------- the Mac ----------

#[cfg(unix)]
#[test]
fn takes_the_app_out_of_the_disk_image_and_swaps_it() {
    let (dir, server) = (Folder::new("mac"), Server::new());
    server.offer("99.0.0");
    let setup = installed(&dir, &server, Platform::Mac, "0.4.0");
    let commands = Pretend::default();
    let (updater, _) = open(&setup, &commands);
    assert_eq!(updater.check().phase, Phase::Ready);

    let folder = setup.data.join("updates");
    let app = folder.join("Infinigram-99.0.0.app");
    assert_eq!(names(&folder), ["Infinigram-99.0.0.app"]);
    let ran = commands
        .0
        .lock()
        .expect("no test thread panicked while holding it")
        .ran
        .clone();
    let mount = ran[0][6].clone();
    assert!(Path::new(&mount).starts_with(&setup.temp));
    assert!(!Path::new(&mount).exists());
    let line = |words: &[&OsStr]| words.iter().map(|w| w.to_os_string()).collect::<Vec<_>>();
    let output = OsStr::new;
    let part = folder.join("part");
    let inside = Path::new(&mount).join("Infinigram.app");
    assert_eq!(
        ran,
        [
            line(&[
                output("/usr/bin/hdiutil"),
                output("attach"),
                part.as_os_str(),
                output("-nobrowse"),
                output("-readonly"),
                output("-mountpoint"),
                &mount
            ]),
            line(&[
                output("/usr/bin/ditto"),
                inside.as_os_str(),
                app.as_os_str()
            ]),
            line(&[
                output("/usr/bin/hdiutil"),
                output("detach"),
                &mount,
                output("-force")
            ]),
            line(&[
                output("/usr/bin/codesign"),
                output("--verify"),
                output("--deep"),
                output("--strict"),
                app.as_os_str()
            ]),
        ]
    );

    let _restarting = updater.restart();
    updater.install();
    let started = commands
        .0
        .lock()
        .expect("no test thread panicked while holding it")
        .started
        .pop()
        .expect("something was started");
    assert_eq!(started.program, Path::new("/bin/sh"));
    assert_eq!(started.cwd, folder);
    let home = dir.0.join("apps/Infinigram.app");
    let expected: Vec<OsString> = vec![
        "-c".into(),
        SWAP.into(),
        "sh".into(),
        "4242".into(),
        home.into(),
        app.clone().into(),
        folder.join("old.app").into(),
        "1".into(),
    ];
    assert_eq!(started.args, expected);

    // A signature that no longer holds drops the waiting app at the next start.
    commands
        .0
        .lock()
        .expect("no test thread panicked while holding it")
        .fail = Some("codesign");
    let (updater, _) = open(&setup, &commands);
    server
        .page
        .lock()
        .expect("no test thread panicked while holding it")
        .status = 500;
    assert_eq!(updater.check().phase, Phase::Failed);
    assert!(!app.exists());
}

#[test]
fn a_disk_image_that_cannot_be_used_is_a_failed_download() {
    let (dir, server) = (Folder::new("dmg"), Server::new());
    server.offer("99.0.0");
    let setup = installed(&dir, &server, Platform::Mac, "0.4.0");
    if !setup.replaceable() {
        return; // the access check is only real on Unix
    }
    for fail in ["hdiutil", "ditto", "codesign"] {
        let commands = Pretend::default();
        commands
            .0
            .lock()
            .expect("no test thread panicked while holding it")
            .fail = Some(fail);
        let (updater, _) = open(&setup, &commands);
        assert_eq!(updater.check().phase, Phase::Failed, "{fail}");
        let left = names(&setup.temp);
        assert!(left.is_empty(), "{left:?}");
    }
}

/// The script itself, on real folders, with a pretend `open`.
#[cfg(unix)]
#[test]
fn the_swap_waits_for_the_app_and_keeps_the_old_one_if_it_fails() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    let dir = Folder::new("swap");
    let bin = dir.0.join("bin");
    fs::create_dir_all(&bin).expect("a folder is made");
    let opened = dir.0.join("opened");
    fs::write(
        bin.join("open"),
        format!("#!/bin/sh\necho \"$1\" >> '{}'\n", opened.display()),
    )
    .expect("the file is written");
    fs::set_permissions(bin.join("open"), fs::Permissions::from_mode(0o755))
        .expect("the permissions are set");
    let path = format!(
        "{}:{}",
        bin.display(),
        env::var("PATH").expect("the system sets PATH")
    );
    let (home, new, old) = (
        dir.0.join("My Apps.app"),
        dir.0.join("new.app"),
        dir.0.join("old.app"),
    );
    let app = |at: &Path, what: &str| {
        fs::create_dir_all(at).expect("a folder is made");
        fs::write(at.join("v"), what).expect("the file is written");
    };
    let swap = |pid: u32, relaunch: &str| {
        Command::new("/bin/sh")
            .args(["-c", SWAP, "sh", &pid.to_string()])
            .args([&home, &new, &old])
            .arg(relaunch)
            .env("PATH", &path)
            // The failing case complains, as it should.
            .stderr(Stdio::null())
            .spawn()
            .expect("the program starts")
    };

    app(&home, "old");
    app(&new, "new");
    let mut running = Command::new("sleep")
        .arg("30")
        .spawn()
        .expect("the program starts");
    let mut script = swap(running.id(), "1");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(
        fs::read_to_string(home.join("v")).expect("the file is read"),
        "old"
    );
    running.kill().expect("the program is ended");
    running.wait().expect("the program ends");
    assert!(script.wait().expect("the program ends").success());
    assert_eq!(
        fs::read_to_string(home.join("v")).expect("the file is read"),
        "new"
    );
    assert!(!new.exists() && !old.exists());
    assert_eq!(
        fs::read_to_string(&opened)
            .expect("the file is read")
            .trim(),
        home.to_str().expect("the path is text")
    );

    // There is no new one to move in: the old one goes back, and nothing is opened.
    fs::remove_file(&opened).expect("the file is removed");
    swap(running.id(), "0").wait().expect("the program ends");
    assert_eq!(
        fs::read_to_string(home.join("v")).expect("the file is read"),
        "new"
    );
    assert!(!old.exists() && !opened.exists());
}
