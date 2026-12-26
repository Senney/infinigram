//! What the app is told when it starts.

use std::path::PathBuf;

use infinigram_desk::export;
use infinigram_desk::files::Settings;
use infinigram_desk::update::Updater;

use crate::shell::VERSION;
use crate::shell::page::{self, PageParts};

/// What an [`App`](super::App) is started with.
pub struct Config {
    /// The folder for the session, preferences and the private line.
    pub settings: Settings,
    /// A file named at the start.
    pub open: Option<PathBuf>,
    /// Behave as on a Mac: the app stays when its window is closed, and keys are named its way.
    pub mac: bool,
    /// Updating, if this copy looks for updates. Its listener posts [`Event::Update`](crate::shell::Event::Update).
    pub updater: Option<Updater>,
    /// Where exports for AI apps go when they name no place.
    pub downloads: Option<PathBuf>,
    /// Whether to set up for AI apps at the start: a copy of the program and the extension for Claude Desktop.
    pub connect: bool,
    /// The parts of the exported page.
    pub page: Option<PageParts<'static>>,
    /// The version that is running.
    pub version: String,
}

impl Config {
    /// What the released app uses, with the settings in this folder.
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            open: None,
            mac: cfg!(target_os = "macos"),
            updater: None,
            downloads: export::downloads(),
            connect: true,
            page: page::PARTS,
            version: VERSION.to_owned(),
        }
    }
}
