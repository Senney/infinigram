//! The notice about a new version, the check from the menu, and installing when the app closes, with a pretend
//! release list and pretend commands.

mod shell_support;

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::sync::{Arc, Mutex};

use infinigram_app::shell::{Event, MenuAction};
use infinigram_desk::update::{
    Launch, Net, NetError, Platform, REPO, Setup, System, SystemError, Updater,
};
use serde_json::json;
use shell_support::{Folder, Run};

/// The installer that is offered, and its digest.
const FILE: &[u8] = b"pretend installer";
const SHA: &str = "03f96f8328165bef8e2c19d9613e087fd0bf3694c2374ca1e2e03a68f2d7810b";

/// A release list with this version.
struct Releases(&'static str);

impl Net for Releases {
    fn list(&self, url: &str) -> Result<String, NetError> {
        if !url.ends_with("page=1") {
            return Ok("[]".into());
        }
        let v = self.0;
        let asset = |name: String| {
            json!({
                "name": name, "size": FILE.len(), "digest": format!("sha256:{SHA}"),
                "browser_download_url": format!("{REPO}/releases/download/v{v}/{name}"),
            })
        };
        Ok(json!([{
            "tag_name": format!("v{v}"), "prerelease": false,
            "assets": [asset(format!("Infinigram-Setup-{v}.exe"))],
        }])
        .to_string())
    }

    fn file(&self, _: &str) -> Result<Box<dyn Read>, NetError> {
        Ok(Box::new(FILE))
    }
}

#[derive(Clone, Default)]
struct Commands(Arc<Mutex<Vec<Launch>>>);

impl System for Commands {
    fn run(&self, _: &str, _: &[&OsStr]) -> Result<(), SystemError> {
        Ok(())
    }

    fn start(&self, launch: &Launch) -> Result<(), SystemError> {
        self.0
            .lock()
            .expect("no test panics while it notes a launch")
            .push(launch.clone());
        Ok(())
    }
}

/// An app installed on Windows, running 1.0.0, while `offered` is the newest release.
fn installed(dir: &Folder, offered: &'static str, commands: &Commands) -> Run {
    let exe = dir.join("programs/Infinigram/Infinigram.exe");
    fs::create_dir_all(exe.parent().expect("the program lies in a folder"))
        .expect("the program folder can be made");
    fs::write(exe.with_file_name("Uninstall.exe"), "").expect("the uninstaller can be written");
    fs::create_dir_all(dir.join("temp")).expect("the temporary folder can be made");
    let setup = Setup {
        platform: Platform::Windows,
        version: "1.0.0".into(),
        data: dir.join("data"),
        exe,
        temp: dir.join("temp"),
        packaged: true,
        portable: false,
        hidden: false,
        test_feed: None,
        pid: 4242,
    };
    let mut run = Run::wired(|post| {
        let post = Arc::clone(post);
        let mut config = shell_support::config(dir);
        config.updater = Some(Updater::new(
            setup,
            Releases(offered),
            commands.clone(),
            move |status| post(Event::Update(status)),
        ));
        config
    });
    run.click("Sample shop Explore a finished example");
    run.app.start_services();
    run.settle();
    run
}

#[test]
fn a_new_version_is_fetched_announced_and_installed_on_closing() {
    let dir = Folder::new();
    let commands = Commands::default();
    let mut run = installed(&dir, "1.1.0", &commands);
    run.tell(Event::Menu(MenuAction::CheckForUpdates));
    run.until("ready", |r| r.has("Update ready"));
    let update = run.app.facts().update.clone();
    assert_eq!(update.menu.as_deref(), Some("Restart to update to 1.1.0"));
    assert_eq!(
        update.notice.expect("there is a notice").button,
        "Restart now"
    );
    assert!(
        commands
            .0
            .lock()
            .expect("nothing panics while it holds the launches")
            .is_empty(),
        "installed too soon"
    );

    run.click("Restart now");
    assert_eq!(run.host().quit, 1);
    let started = commands
        .0
        .lock()
        .expect("nothing panics while it holds the launches");
    assert_eq!(started.len(), 1, "{started:?}");
}

#[test]
fn a_check_from_the_menu_always_says_what_came_of_it() {
    let dir = Folder::new();
    let commands = Commands::default();
    let mut run = installed(&dir, "1.0.0", &commands);
    run.tell(Event::Menu(MenuAction::CheckForUpdates));
    run.until("answered", |r| r.has("You have the newest version, 1.0.0."));
    assert!(run.app.facts().update.notice.is_none());
    run.tell(Event::CloseRequested);
    assert_eq!(run.host().quit, 1);
    assert!(
        commands
            .0
            .lock()
            .expect("nothing panics while it holds the launches")
            .is_empty()
    );
}
