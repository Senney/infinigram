//! What the server is started with.

use std::env;
use std::path::{Path, PathBuf};

use crate::link;

/// What the server has to be told.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The app's settings folder, where `link.json` is.
    pub settings: PathBuf,
    /// The app's version.
    pub version: String,
}

impl Config {
    /// For this program, run as it is: see [`settings_for`].
    pub fn here(version: impl Into<String>) -> Self {
        let program = env::current_exe().unwrap_or_default();
        Self {
            settings: settings_for(&program),
            version: version.into(),
        }
    }
}

/// The settings folder that a server at `program` talks to. A copy that the app put in a folder inside its settings
/// belongs to that app alone, so when it is closed or has AI access turned off, no other copy may answer in its place.
pub fn settings_for(program: &Path) -> PathBuf {
    program
        .parent()
        .and_then(Path::parent)
        .filter(|own| own.join("session.json").is_file())
        .map(Path::to_owned)
        .or_else(link::settings_dir)
        .unwrap_or_default()
}
