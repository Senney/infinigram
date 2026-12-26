//! Running other programs, kept behind a trait so that tests only pretend.

use std::error::Error;
use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::{fmt, io};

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

/// Why another program did not do what was asked. The text is for a log.
#[derive(Debug)]
pub enum SystemError {
    /// A program that was to be waited for did not start.
    Run {
        /// The program.
        program: String,
        /// What the system said.
        error: io::Error,
    },
    /// A program ended without success.
    Failed {
        /// The program.
        program: String,
        /// How it ended.
        status: ExitStatus,
        /// What it wrote to its error output.
        said: String,
    },
    /// A program that was to be left running did not start.
    Start(io::Error),
    /// What another [`System`] has to say.
    Other(Box<dyn Error + Send + Sync>),
}

impl fmt::Display for SystemError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Run { program, error } => write!(f, "{program}: {error}"),
            Self::Failed {
                program,
                status,
                said,
            } => write!(f, "{program}: {status} {said}"),
            Self::Start(error) => error.fmt(f),
            Self::Other(error) => error.fmt(f),
        }
    }
}

impl Error for SystemError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        // The text of what is held is part of this one, so the chain goes on from there.
        match self {
            Self::Run { error, .. } | Self::Start(error) => error.source(),
            Self::Other(error) => error.source(),
            Self::Failed { .. } => None,
        }
    }
}

/// What the updater asks of the system.
pub trait System: Send + Sync {
    /// Runs a program and waits for it to succeed.
    ///
    /// # Errors
    ///
    /// If the program cannot be started or does not succeed.
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<(), SystemError>;
    /// Starts a program on its own, so that it outlives the app.
    ///
    /// # Errors
    ///
    /// If the program cannot be started.
    fn start(&self, launch: &Launch) -> Result<(), SystemError>;
}

/// The real system.
#[derive(Debug)]
pub struct Os;

impl System for Os {
    fn run(&self, program: &str, args: &[&OsStr]) -> Result<(), SystemError> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| SystemError::Run {
                program: program.to_owned(),
                error,
            })?;
        if output.status.success() {
            Ok(())
        } else {
            let why = String::from_utf8_lossy(&output.stderr);
            Err(SystemError::Failed {
                program: program.to_owned(),
                status: output.status,
                said: why.trim().to_owned(),
            })
        }
    }

    fn start(&self, launch: &Launch) -> Result<(), SystemError> {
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
        command.spawn().map(drop).map_err(SystemError::Start)
    }
}
