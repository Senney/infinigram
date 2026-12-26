//! What the updater knows about this copy of the app.

#[cfg(not(unix))]
use std::fs;
use std::path::{Path, PathBuf};

use super::Platform;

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

    pub(super) fn feed(&self) -> Option<&str> {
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
    pub(super) fn home(&self) -> PathBuf {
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
