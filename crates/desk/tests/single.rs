//! One running copy: handing files over, and a copy that was killed.

use std::ffi::OsString;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use std::{env, fs, process, thread};

use infinigram_desk::files::Settings;
use infinigram_desk::single;
use infinigram_desk::single::{Second, Single, Start};

const HOLD: &str = "DESK_TEST_HOLD";

fn folder(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("desk-{name}-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    dir
}

fn first(settings: &Settings, told: Arc<AtomicUsize>) -> Single {
    match single::start(settings, &[], move || {
        told.fetch_add(1, Ordering::SeqCst);
    }) {
        Ok(Start::First(one)) => one,
        _ => panic!("not the first"),
    }
}

fn hand_over(settings: &Settings, files: &[PathBuf]) {
    assert!(matches!(
        single::start(settings, files, || {}),
        Ok(Start::HandedOver)
    ));
}

fn hands_over_in(dir: &Path) {
    let settings = Settings::at(dir);
    let told = Arc::new(AtomicUsize::new(0));
    let one = first(&settings, Arc::clone(&told));
    let files = vec![dir.join("a b.izd")];
    hand_over(&settings, &files);
    assert_eq!(
        one.wait(Duration::from_secs(5)),
        Some(Second {
            files: files.clone()
        })
    );
    hand_over(&settings, &[]);
    assert_eq!(one.wait(Duration::from_secs(5)), Some(Second::default()));
    assert_eq!(one.next(), None);
    assert_eq!(told.load(Ordering::SeqCst), 2);
    one.opener().open(files.clone());
    assert_eq!(one.next(), Some(Second { files }));
    drop(one);
    assert!(!dir.join("single.addr").exists());
    drop(first(&settings, told));
}

#[test]
fn a_second_start_hands_its_file_to_the_first() {
    let dir = folder("single");
    hands_over_in(&dir);
    fs::remove_dir_all(&dir).expect("the folder is removed");
}

#[test]
fn a_long_settings_path_still_works() {
    let dir = folder("long");
    hands_over_in(&dir.join("x".repeat(90)).join("y".repeat(40)));
    fs::remove_dir_all(&dir).expect("the folder is removed");
}

#[cfg(unix)]
#[test]
fn the_line_is_private_and_takes_no_strangers() {
    use std::io::Write as _;
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixStream;
    let dir = folder("private");
    let settings = Settings::at(&dir);
    let one = first(&settings, Arc::default());
    let mode = |path: &Path| {
        fs::metadata(path)
            .expect("the file is there")
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&dir.join("single.addr")), 0o600);
    assert_eq!(mode(&dir.join("single.sock")), 0o600);
    let mut connection =
        UnixStream::connect(dir.join("single.sock")).expect("the first copy listens");
    connection
        .write_all(b"{\"token\":\"guess\",\"files\":[]}\n")
        .expect("it is sent");
    let mut answer = String::new();
    let _ = BufReader::new(connection).read_line(&mut answer);
    assert_eq!(answer, "");
    assert_eq!(one.next(), None);
    drop(one);
    fs::remove_dir_all(&dir).expect("the folder is removed");
}

/// Run by the next test in a process of its own, which is then killed.
#[test]
fn holds_until_killed() {
    let Some(dir) = env::var_os(HOLD) else {
        return;
    };
    let _one = first(&Settings::at(dir), Arc::default());
    println!("held");
    thread::sleep(Duration::from_secs(30));
}

#[test]
fn a_copy_that_was_killed_is_no_hindrance() {
    for (name, tail) in [("crash", String::new()), ("crash-long", "z".repeat(120))] {
        let top = folder(name);
        let dir = top.join(tail);
        let mut child = Command::new(env::current_exe().expect("the test program has a path"))
            .args(["--exact", "holds_until_killed", "--nocapture"])
            .env(HOLD, &dir)
            .stdout(Stdio::piped())
            .spawn()
            .expect("the program starts");
        let out = BufReader::new(child.stdout.take().expect("the output is piped"));
        assert!(
            out.lines()
                .any(|l| l.expect("a line is read").ends_with("held")),
            "{name}: the other copy did not start"
        );
        let settings = Settings::at(&dir);
        hand_over(&settings, &[]);
        child.kill().expect("the program is ended");
        child.wait().expect("the program ends");
        assert!(dir.join("single.addr").exists(), "left behind");
        let one = first(&settings, Arc::default());
        hand_over(&settings, &[]);
        assert_eq!(one.wait(Duration::from_secs(5)), Some(Second::default()));
        drop(one);
        fs::remove_dir_all(&top).expect("the folder is removed");
    }
}

#[test]
fn the_file_named_by_the_arguments() {
    let args: Vec<OsString> = ["app.izd", "--flag", "a.txt", "sub/Shop.IZD"]
        .map(OsString::from)
        .to_vec();
    let cwd = env::temp_dir();
    assert_eq!(
        single::file_from_args(&args, &cwd),
        Some(cwd.join("sub/Shop.IZD"))
    );
    assert_eq!(single::file_from_args(&args[..3], &cwd), None);
}
