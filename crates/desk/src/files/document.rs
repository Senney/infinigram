//! What is known about the file the open diagram belongs to, and the rules for opening, saving and leaving it.

use super::session;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use std::{fmt, fs, io};

use infinigram_core::model::{Diagram, LoadError, Op};
use infinigram_core::store::Changes;

/// A question to ask, with its buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    /// The question.
    pub message: &'static str,
    /// What is said under it.
    pub detail: &'static str,
    /// The buttons, in order.
    pub buttons: [&'static str; 3],
}

/// Asked before another diagram takes the place of one with unsaved changes.
pub const UNSAVED: Question = Question {
    message: "Save your changes first?",
    detail: "This diagram has changes that are not in a file yet.",
    buttons: ["Don't save", "Cancel", "Save"],
};

/// Asked when the window is closed with unsaved changes.
pub const CLOSING: Question = Question {
    message: "Save your changes before closing?",
    detail: "",
    buttons: ["Save", "Don't save", "Cancel"],
};

/// The buttons under [`SaveStep::ChangedElsewhere`], the second being the default.
pub const CHANGED_BUTTONS: [&str; 3] = ["Replace", "Save a copy…", "Cancel"];
/// What is said under its message.
pub const CHANGED_DETAIL: &str = "Saving now replaces those changes.";

/// Which of the two ways of saving is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveKind {
    /// Save: to the diagram's file, if it has one.
    Save,
    /// Save as: ask where.
    SaveAs,
}

/// What has to happen next for a save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveStep {
    /// Write to this file.
    Write(PathBuf),
    /// Ask where, offering this.
    AskWhere(PathBuf),
    /// Another program has changed the file. Ask whether to replace it, save a copy (ask where) or leave it.
    ChangedElsewhere {
        /// The file.
        path: PathBuf,
        /// What to say.
        message: String,
    },
}

/// When a file was last changed, in milliseconds since 1970, as Node gives it.
#[must_use]
pub fn modified(path: &Path) -> Option<f64> {
    let time = fs::metadata(path).ok()?.modified().ok()?;
    let since = time.duration_since(UNIX_EPOCH).ok()?;
    Some(since.as_secs() as f64 * 1e3 + f64::from(since.subsec_nanos()) / 1e6)
}

/// The file behind the open diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Document {
    path: Option<PathBuf>,
    stamp: f64,
    dirty: bool,
    /// Goes up with every change.
    edits: u64,
    /// Goes up when another diagram takes this one's place.
    generation: u64,
}

/// What a document was when a save started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    edits: u64,
    generation: u64,
}

impl Document {
    /// The file, if the diagram belongs to one.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// When the file was last written by us or read.
    #[must_use]
    pub fn stamp(&self) -> f64 {
        self.stamp
    }

    /// Whether there are changes that are not in the file.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The file's name, or "Untitled".
    pub fn name(&self) -> String {
        self.path
            .as_deref()
            .map_or_else(|| "Untitled".into(), session::base_name)
    }

    /// The window's title.
    #[must_use]
    pub fn title(&self) -> String {
        let dot = if self.dirty { "• " } else { "" };
        format!("{dot}{} - Infinigram", self.name())
    }

    /// The diagram was changed.
    pub fn edited(&mut self) {
        self.dirty = true;
        self.edits += 1;
    }

    /// Another diagram takes this one's place, and it belongs to no file: new, the sample, or a dropped file.
    pub fn forget(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }

    /// The diagram was just read from this file.
    pub fn opened(&mut self, path: PathBuf) {
        self.forget();
        self.stamp = modified(&path).unwrap_or(0.0);
        self.path = Some(path);
    }

    /// Takes up where the last launch left off.
    pub fn restore(&mut self, path: Option<PathBuf>, stamp: f64, changes: Changes) {
        self.forget();
        (self.path, self.stamp, self.dirty) = (path, stamp, changes == Changes::Unsaved);
    }

    /// The changes are given up, when closing.
    pub fn discard(&mut self) {
        self.dirty = false;
    }

    /// Whether another program has written the file since we read or wrote it.
    #[must_use]
    pub fn changed_elsewhere(&self) -> bool {
        self.path
            .as_deref()
            .is_some_and(|path| modified(path).unwrap_or(0.0) > self.stamp + 1.0)
    }

    /// What Save or Save as has to do. `name` is the file name offered for a new one.
    #[must_use]
    pub fn save_step(&self, kind: SaveKind, name: &str) -> SaveStep {
        match &self.path {
            Some(path) if kind == SaveKind::Save && self.changed_elsewhere() => {
                SaveStep::ChangedElsewhere {
                    path: path.clone(),
                    message: format!(
                        "{} was changed by another program.",
                        session::base_name(path)
                    ),
                }
            }
            Some(path) if kind == SaveKind::Save => SaveStep::Write(path.clone()),
            path => SaveStep::AskWhere(path.clone().unwrap_or_else(|| name.into())),
        }
    }

    /// To be kept while a save runs.
    #[must_use]
    pub fn mark(&self) -> Mark {
        Mark {
            edits: self.edits,
            generation: self.generation,
        }
    }

    /// A save that started at `mark` has written `path`. False when another diagram has taken this one's place
    /// meanwhile, which leaves it as it is.
    pub fn saved(&mut self, mark: Mark, path: PathBuf, stamp: f64) -> bool {
        if mark.generation != self.generation {
            return false;
        }
        self.path = Some(path);
        self.stamp = stamp;
        // Unless something changed while it was being written.
        self.dirty = mark.edits != self.edits;
        true
    }
}

/// Why a diagram file was not read. The text is what the app says.
#[derive(Debug)]
pub enum ReadError {
    /// The file could not be read from disk.
    NotFound {
        /// The file's name.
        name: String,
        /// What the system said.
        error: io::Error,
    },
    /// The file is not JSON, or not of a diagram.
    NotADiagram {
        /// The file's name.
        name: String,
        /// What was wrong with it.
        error: LoadError,
    },
    /// Why it cannot be loaded, in the words of [`LoadError`].
    Load(LoadError),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { name, .. } => write!(f, "{name} could not be found."),
            Self::NotADiagram { name, .. } => write!(f, "{name} is not a diagram file."),
            Self::Load(error) => error.fmt(f),
        }
    }
}

impl Error for ReadError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotFound { error, .. } => Some(error),
            Self::NotADiagram { error, .. } => Some(error),
            // Its text is this one's.
            Self::Load(error) => error.source(),
        }
    }
}

/// Reads a diagram file, of this or an earlier version.
///
/// # Errors
///
/// [`ReadError::NotFound`] if the file cannot be read, or as [`parse`] says.
pub fn read(path: &Path) -> Result<Diagram, ReadError> {
    let name = session::base_name(path);
    match fs::read(path) {
        Ok(bytes) => parse(&name, &bytes),
        Err(error) => Err(ReadError::NotFound { name, error }),
    }
}

/// The same for the contents of a file called `name`.
///
/// # Errors
///
/// If the text is not a diagram, or is one of a later version.
pub fn parse(name: &str, bytes: &[u8]) -> Result<Diagram, ReadError> {
    Diagram::from_json(&String::from_utf8_lossy(bytes)).map_err(|error| match error {
        LoadError::Json | LoadError::NotADiagram => ReadError::NotADiagram {
            name: name.to_owned(),
            error,
        },
        other => ReadError::Load(other),
    })
}

/// A new, empty diagram. Your icons come along from the one before.
#[must_use]
pub fn blank(before: Option<&Diagram>) -> Diagram {
    let mut diagram = Diagram::blank();
    if let Some(before) = before {
        let operations = before
            .assets()
            .iter()
            .map(|(id, asset)| Op::asset(id, Some(asset.clone())))
            .collect();
        // Adding pictures to a new diagram cannot fail.
        let _ = diagram.apply(operations);
    }
    diagram
}

/// The sample that the first launch shows.
#[must_use]
pub fn sample() -> Diagram {
    // It is part of the program, and core's tests read it.
    Diagram::from_json(infinigram_core::sample()).unwrap_or_else(|_| Diagram::blank())
}
