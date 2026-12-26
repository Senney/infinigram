//! `session.json`: which file was open, whether it had unsaved changes, and the recent files. The same format as the
//! Electron app writes.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::settings::Settings;

/// The most recent files that are remembered.
pub const RECENT_KEPT: usize = 10;
/// The most that the start window lists.
pub const RECENT_SHOWN: usize = 5;

/// What is remembered between launches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    /// The file the diagram belongs to.
    pub file: Option<String>,
    /// When that file was last written by us or read, in milliseconds since 1970.
    pub stamp: f64,
    /// There are changes that are only in `draft.json`.
    pub dirty: bool,
    /// Newest first.
    pub recent: Vec<String>,
    /// AI apps on this computer may read the open diagram and suggest changes.
    pub ai: bool,
    /// What another version keeps here.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            file: None,
            stamp: 0.0,
            dirty: false,
            recent: Vec::new(),
            ai: true,
            other: Map::new(),
        }
    }
}

/// A recent file that is still there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    /// The file's name.
    pub name: String,
    /// Where it is.
    pub path: PathBuf,
}

/// The name of a file without its folders.
#[must_use]
pub fn base_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

impl Session {
    /// The file it is kept in.
    pub const FILE: &str = "session.json";

    /// What was remembered. `None` on the first launch, or when it cannot be read.
    #[must_use]
    pub fn load(settings: &Settings) -> Option<Self> {
        serde_json::from_slice(&fs::read(settings.path(Self::FILE)).ok()?).ok()
    }

    /// The text of the file.
    #[must_use]
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// Puts a file at the top of the recent ones.
    pub fn add_recent(&mut self, path: &str) {
        self.recent.retain(|kept| kept != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT_KEPT);
    }

    /// The recent files that are still there, newest first.
    pub fn recent_there(&self) -> Vec<Recent> {
        self.recent
            .iter()
            .map(PathBuf::from)
            .filter(|path| path.exists())
            .map(|path| Recent {
                name: base_name(&path),
                path,
            })
            .collect()
    }
}
