//! Running other programs, kept behind a trait so that tests only pretend.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// A program to start and leave running after the app has ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Launch {
    /// The program.
    pub program: PathBuf,
    /// What it is given.
    pub args: Vec<OsString>,
    /// The folder it starts in.
    pub cwd: PathBuf,
    /// On Windows: the arguments are passed as they are, without quotes.
    pub verbatim: bool,
}

/// What the updater asks of the system.
pub trait System: Send + Sync {
    /// Runs a program and waits for it to succeed.
    ///
    /// # Errors
    ///
    /// What to log, if the program cannot be started or does not succeed.
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<(), String>;
    /// Starts a program on its own, so that it outlives the app.
    ///
    /// # Errors
    ///
    /// What to log, if the program cannot be started.
    fn start(&self, launch: &Launch) -> Result<(), String>;
}

/// The real system.
pub struct Os;

impl System for Os {
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<(), String> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("{program}: {error}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let why = String::from_utf8_lossy(&output.stderr);
            Err(format!("{program}: {} {}", output.status, why.trim()))
        }
    }

    fn start(&self, launch: &Launch) -> Result<(), String> {
        let mut command = Command::new(&launch.program);
        command
            .current_dir(&launch.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const DETACHED_PROCESS: u32 = 0x8;
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
            command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
            if launch.verbatim {
                // The program's own name is quoted by the standard library; the rest goes as written.
                for arg in &launch.args {
                    command.raw_arg(arg);
                }
            } else {
                command.args(&launch.args);
            }
        }
        #[cfg(not(windows))]
        {
            command.args(&launch.args);
            // Ending the app must not end what it started.
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt as _;
                command.process_group(0);
            }
        }
        command.spawn().map(drop).map_err(|error| error.to_string())
    }
}
