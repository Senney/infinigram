//! `updates.json`, and the update that it says is waiting.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// An update that is downloaded and checked: the installer on Windows, the new app itself on a Mac.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub(super) struct Ready {
    pub(super) version: String,
    pub(super) path: PathBuf,
    pub(super) sha256: String,
    /// How often installing it was started.
    pub(super) tries: u32,
}

/// `updates.json`, in the form today's app writes it.
#[derive(Clone, Serialize, Debug)]
pub(super) struct Saved {
    pub(super) auto: bool,
    pub(super) ready: Option<Ready>,
}

impl Saved {
    /// What the file says, with the defaults for what it does not say or if it cannot be read.
    pub(super) fn load(file: &Path) -> Self {
        let value: Value = fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            auto: value["auto"].as_bool().unwrap_or(true),
            ready: Ready::deserialize(&value["ready"]).ok(),
        }
    }
}
