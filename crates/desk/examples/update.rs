//! Updates an installed copy as the app would, from a pretend release page, for installer/test/update.mjs. The app has no
//! setting that points it elsewhere when it is shown, so this stands in for its window.
//!
//! `update <release list> <installed program> <its version> <data folder> <the app's process id>`
//!
//! It prints "ready <version>" once the newer version is downloaded and checked, then waits for a line: "restart" is the
//! button, anything else is closing the app.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, io};

use infinigram_desk::update::{Build, Http, Os, Phase, Setup, Updater};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let [feed, exe, version, data, pid] = &args[..] else {
        eprintln!("update <release list> <installed program> <its version> <data folder> <pid>");
        return ExitCode::from(2);
    };
    let Ok(pid) = pid.parse() else {
        eprintln!("Not a process id: {pid}");
        return ExitCode::from(2);
    };
    let mut setup = Setup::here(version, PathBuf::from(data), Build::Packaged);
    setup.exe = PathBuf::from(exe);
    setup.pid = pid;
    setup.portable = false;
    setup.hidden = true;
    setup.test_feed = Some(feed.clone());
    let http = Http::new(setup.test_origin());
    let updater = Updater::new(setup, http, Os, |_| {});
    let status = updater.check();
    if status.phase != Phase::Ready {
        eprintln!("{status:?} {}", updater.error().unwrap_or_default());
        return ExitCode::FAILURE;
    }
    println!("ready {}", status.version);
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line).is_err() {
        return ExitCode::FAILURE;
    }
    if line.trim() == "restart" {
        let _restarting = updater.restart();
    }
    updater.install();
    match updater.error() {
        Some(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
        None => ExitCode::SUCCESS,
    }
}
