//! The folder the app keeps its settings in, safe writing, and the small choices kept between launches.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{env, fs, io, path};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The argument that moves the settings folder, as it does in the Electron app.
pub const DIR_ARG: &str = "--user-data-dir=";
/// The environment variable that does the same.
pub const DIR_ENV: &str = "INFINIGRAM_USER_DATA_DIR";

/// Whether this is the released app, rather than a build to try out.
pub const RELEASE: bool =
    matches!(option_env!("INFINIGRAM_RELEASE"), Some(v) if matches!(v.as_bytes(), b"1"));

/// The settings folder's name. Builds to try out get their own, so that they can run beside the released app without
/// the two mixing up their unsaved work.
pub const FOLDER: &str = if RELEASE {
    "Infinigram"
} else {
    "Infinigram Rust preview"
};

/// Where the app keeps its settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    dir: PathBuf,
}

impl Settings {
    /// Uses this folder. It is made when something is first written.
    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    /// The folder named by the arguments or the environment, else [`FOLDER`]. `None` when the
    /// system does not say where a person's files are.
    pub fn locate(args: &[OsString]) -> Option<Self> {
        let named = args
            .iter()
            .find_map(|arg| arg.to_str()?.strip_prefix(DIR_ARG))
            .map(PathBuf::from)
            .or_else(|| env::var_os(DIR_ENV).map(PathBuf::from))
            .filter(|path| !path.as_os_str().is_empty());
        match named {
            Some(dir) => Some(Self::at(path::absolute(&dir).unwrap_or(dir))),
            None => Some(Self::at(config_dir()?.join(FOLDER))),
        }
    }

    /// The folder.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A file in the folder.
    #[must_use]
    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Makes the folder, for this person only.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn create(&self) -> io::Result<()> {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(&self.dir)
    }
}

fn var_dir(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Electron's `appData`, as the Electron app used it.
fn config_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        var_dir("APPDATA").or_else(|| Some(var_dir("USERPROFILE")?.join("AppData/Roaming")))
    } else if cfg!(target_os = "macos") {
        Some(var_dir("HOME")?.join("Library/Application Support"))
    } else {
        var_dir("XDG_CONFIG_HOME").or_else(|| Some(var_dir("HOME")?.join(".config")))
    }
}

/// Writes beside the target and then swaps, so a crash half-way never damages the old file. A file that was there
/// keeps its permissions, and a link to a file stays a link.
///
/// # Errors
///
/// When the new file cannot be written or put in place of the old one, which is then left as it was.
pub fn write_safely(to: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write as _;

    let real = match fs::symlink_metadata(to) {
        Ok(m) if m.is_symlink() => fs::canonicalize(to)?,
        _ => to.to_owned(),
    };
    let mut temporary = real.clone().into_os_string();
    temporary.push(".saving");
    let temporary = PathBuf::from(temporary);
    // Left behind by a crash. Making it anew never writes through a link someone put there.
    let _ = fs::remove_file(&temporary);
    let written = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        // Windows keeps a file's rules with its folder, and a read-only one refuses the swap anyway.
        #[cfg(unix)]
        if let Ok(was) = fs::metadata(&real) {
            file.set_permissions(was.permissions())?;
        }
        file.write_all(data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, &real)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    // So that the swap itself is on the disk. Not every file system lets a folder be synced.
    #[cfg(unix)]
    if written.is_ok()
        && let Some(dir) = real.parent()
        && let Ok(folder) = fs::File::open(dir)
    {
        let _ = folder.sync_all();
    }
    written
}

/// The small choices kept on this device, in `prefs.json`. The Electron app kept them inside Chromium, where they
/// cannot be read, so they start at their defaults once.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// `"light"`, `"dark"`, or empty to follow the system.
    pub theme: String,
    /// `"pan"` or `"zoom"`; empty means zoom.
    pub wheel: String,
    /// What a later version keeps here.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Prefs {
    const FILE: &str = "prefs.json";

    /// What was kept, or the defaults. Nothing may depend on it.
    #[must_use]
    pub fn load(settings: &Settings) -> Self {
        fs::read(settings.path(Self::FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Keeps them.
    ///
    /// # Errors
    ///
    /// When the folder or the file cannot be written.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        settings.create()?;
        write_safely(&settings.path(Self::FILE), &serde_json::to_vec(self)?)
    }

    /// Whether scrolling moves the view rather than zooming.
    #[must_use]
    pub fn wheel_pans(&self) -> bool {
        self.wheel == "pan"
    }
}
