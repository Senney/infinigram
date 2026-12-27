#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! The `infinigram` program: the app, and with `mcp` the server that AI apps start.

use std::env;
use std::ffi::OsString;
use std::process::ExitCode;

use infinigram_app::shell::{VERSION, window};
use infinigram_desk::files::{Settings, settings};
use infinigram_desk::{mcp, running};

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().collect();
    // Before anything else is started: it needs no window and nothing of the app's.
    if args.get(1).is_some_and(|a| a == "mcp") {
        return serve(&args);
    }
    // For the Windows uninstaller: a program that runs cannot be deleted.
    if args.get(1).is_some_and(|a| a == "--stop-mcp") {
        running::stop_mcp(&env::current_exe().unwrap_or_default());
        return ExitCode::SUCCESS;
    }
    if args.iter().skip(1).any(|a| a == "--version") {
        console();
        println!("{VERSION}");
        return ExitCode::SUCCESS;
    }
    window::run(&args)
}

/// Speaks the Model Context Protocol on standard input and output until the input closes.
fn serve(args: &[OsString]) -> ExitCode {
    let _running = running::hold_mcp();
    let mut config = mcp::Config::here(VERSION);
    let named = args
        .iter()
        .any(|a| a.to_str().is_some_and(|a| a.starts_with(settings::DIR_ARG)))
        || env::var_os(settings::DIR_ENV).is_some_and(|v| !v.is_empty());
    if let Some(settings) = named.then(|| Settings::locate(args)).flatten() {
        settings.dir().clone_into(&mut config.settings);
    }
    match mcp::run_stdio(config) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("infinigram mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

/// A Windows program without a console of its own writes to the one it was started from, if it is asked to. What
/// was given to it as its input and output stays.
fn console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
        // SAFETY: it takes no pointers, and fails harmlessly when there is no console.
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
    }
}
