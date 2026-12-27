//! What the updater knows about this copy of the app.

use super::{Platform, writable};
use std::path::PathBuf;
use std::{env, process};

/// How the running program was built.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Build {
    /// To be installed.
    Packaged,
    /// To be run where it was made.
    Unpackaged,
}

/// What the updater has to know about this copy of the app.
#[derive(Clone, Debug, PartialEq)]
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
    /// This process. `build` must be [`Build::Packaged`] only for one that was made to be installed.
    #[must_use]
    pub fn here(version: &str, data: PathBuf, build: Build) -> Self {
        Self {
            platform: Platform::here(),
            version: version.into(),
            data,
            exe: env::current_exe().unwrap_or_default(),
            temp: env::temp_dir(),
            packaged: build == Build::Packaged,
            portable: env::var_os("PORTABLE_EXECUTABLE_FILE").is_some(),
            hidden: false,
            test_feed: None,
            pid: process::id(),
        }
    }

    pub(super) fn feed(&self) -> Option<&str> {
        self.test_feed.as_deref().filter(|_| self.hidden)
    }

    /// The origin of the test feed, with its "/". [`Http::new`](super::Http::new) takes it.
    #[must_use]
    pub fn test_origin(&self) -> Option<String> {
        let feed = self.feed()?;
        let host = feed.find("://")? + 3;
        let end = feed[host..].find('/').map_or(feed.len(), |i| host + i);
        Some(format!("{}/", &feed[..end]))
    }

    /// The .app folder on a Mac, or the folder with the program on Windows.
    pub(super) fn home(&self) -> PathBuf {
        let levels_up = if self.platform == Platform::Mac { 3 } else { 1 };
        self.exe
            .ancestors()
            .nth(levels_up)
            .unwrap_or(&self.exe)
            .into()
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
                    && writable::is_writable(&home)
                    && home.parent().is_some_and(writable::is_writable)
            }
            Platform::Linux => false,
        }
    }
}
