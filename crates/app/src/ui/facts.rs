//! What the panels are told.

use std::path::PathBuf;

/// What the panels show that the editor does not know.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// Recent files, newest first.
    pub recent: Vec<Recent>,
    /// The chosen colours.
    pub theme: ThemeChoice,
    /// The colours in use.
    pub dark: bool,
    /// Whether this is a Mac, for the names of keys.
    pub mac: bool,
    /// For "Connect Claude".
    pub claude: Claude,
    /// For the notice in the bar and the entry in the menu.
    pub update: Update,
}

/// A file opened before.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub path: PathBuf,
}

/// Which colours to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ThemeChoice {
    /// The same as the computer.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// How AI apps are connected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Claude {
    /// What to type to add the app to Claude Code.
    pub command: String,
    /// Whether AI apps may read the open diagram.
    pub allowed: bool,
}

/// A notice in the bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notice {
    /// What it says.
    pub text: String,
    /// What its button says.
    pub button: String,
    /// A key by which a dismissed one stays away.
    pub key: String,
}

/// What there is to say about updates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Update {
    /// The notice in the bar.
    pub notice: Option<Notice>,
    /// What the menu entry says. `None` hides it.
    pub menu: Option<String>,
    /// Whether to look for updates by itself.
    pub automatic: bool,
}
