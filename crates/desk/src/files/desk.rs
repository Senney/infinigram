//! The session, the document and the writer together: what the window calls.

use super::{document, session};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::{fs, io, path};

use infinigram_core::model::Diagram;
use infinigram_core::store::Changes;

use super::document::{Document, ReadError, SaveKind, SaveStep};
use super::session::{Recent, Session};
use super::settings::Settings;
use super::writer::{Done, Job, Notify, SmallFile, Writer};

const DRAFT: &str = "draft.json";
/// How long after a change the recovery copy is written.
const SOON: Duration = Duration::from_millis(500);
/// The same for a diagram of more than [`BIG`] boxes.
const LATER: Duration = Duration::from_millis(5000);
const BIG: usize = 20_000;

/// What the last launch left behind.
#[derive(Debug)]
pub enum Restored {
    /// Never run before: show the sample with the start window.
    FirstLaunch,
    /// The recovery copy: unsaved work, or a diagram that was never in a file.
    Draft(Box<Diagram>),
    /// The file that was open.
    File(Box<Diagram>),
    /// Nothing to bring back: show the sample with the start window.
    Nothing,
    /// The recovery copy is damaged. Show the sample with the start window, and say this.
    Unreadable(&'static str),
}

/// Something finished that the person should hear about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Say `Saved name`. The window may now close, or go on to what was waiting.
    Saved {
        /// The file's name.
        name: String,
    },
    /// Say this. Whatever was waiting for the save is called off.
    NotSaved(String),
    /// Say `Saved name`.
    Exported {
        /// The file's name.
        name: String,
    },
    /// Say this.
    NotExported(String),
}

/// The files of one running app.
pub struct Files {
    settings: Settings,
    session: Session,
    document: Document,
    writer: Writer,
    saving: bool,
    draft_due: Option<Instant>,
}

impl Files {
    /// Reads what was remembered. `notify` is called from another thread when [`Files::poll`] has something.
    pub fn start(
        settings: Settings,
        notify: impl Fn() + Send + Sync + 'static,
    ) -> (Self, Restored) {
        // Failing to make it shows up at the first save of anything.
        let _ = settings.create();
        let remembered = Session::load(&settings);
        let notify: Notify = Arc::new(notify);
        let mut files = Self {
            session: remembered.clone().unwrap_or_default(),
            settings,
            document: Document::default(),
            writer: Writer::new(notify),
            saving: false,
            draft_due: None,
        };
        let restored = match remembered {
            None => Restored::FirstLaunch,
            Some(_) => files.restore(),
        };
        (files, restored)
    }

    fn restore(&mut self) -> Restored {
        let session = &self.session;
        let file = session
            .file
            .as_deref()
            .filter(|file| !file.is_empty())
            .map(PathBuf::from);
        match file {
            Some(path) if !session.dirty => match document::read(&path) {
                Ok(diagram) => {
                    self.document.opened(path);
                    self.belongs();
                    Restored::File(Box::new(diagram))
                }
                Err(_) => Restored::Nothing,
            },
            file => {
                let stamp = session.stamp;
                let changes = if session.dirty {
                    Changes::Unsaved
                } else {
                    Changes::Saved
                };
                let Some(text) = fs::read(self.settings.path(DRAFT))
                    .ok()
                    .filter(|text| !text.is_empty())
                else {
                    return Restored::Nothing;
                };
                match document::parse(DRAFT, &text) {
                    Ok(diagram) => {
                        self.document.restore(file, stamp, changes);
                        Restored::Draft(Box::new(diagram))
                    }
                    // It stays tied to no file, so that Save cannot put the sample over one.
                    Err(_) => Restored::Unreadable(
                        "The last diagram could not be read, so it was not opened.",
                    ),
                }
            }
        }
    }

    /// The settings folder.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The file behind the open diagram.
    #[must_use]
    pub fn document(&self) -> &Document {
        &self.document
    }

    /// What is remembered between launches.
    #[must_use]
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// The recent files that are still there.
    #[must_use]
    pub fn recent(&self) -> Vec<Recent> {
        self.session.recent_there()
    }

    /// Turns the access of AI apps on or off.
    pub fn allow_ai(&mut self, on: bool) {
        self.session.ai = on;
        self.remember();
    }

    fn session_bytes(&mut self) -> Vec<u8> {
        let path = self
            .document
            .path()
            .map(|path| path.to_string_lossy().into_owned());
        self.session.file = path;
        self.session.stamp = self.document.stamp();
        self.session.dirty = self.document.is_dirty();
        self.session.to_json()
    }

    fn remember(&mut self) {
        let data = self.session_bytes();
        let to = self.settings.path(Session::FILE);
        self.writer.put(Job::Bytes { to, data });
    }

    fn belongs(&mut self) {
        if let Some(path) = self.document.path() {
            self.session.add_recent(&path.to_string_lossy());
        }
        self.remember();
    }

    /// Opens a file: from the Open window, the recent list, a double click or a second start. Ask about unsaved
    /// changes first. On an error nothing has changed, and its text says what to tell.
    ///
    /// # Errors
    ///
    /// As [`document::read`].
    pub fn open(&mut self, path: &Path) -> Result<Diagram, ReadError> {
        let path = path::absolute(path).unwrap_or_else(|_| path.to_owned());
        let diagram = document::read(&path)?;
        self.draft_due = None;
        self.document.opened(path);
        self.belongs();
        Ok(diagram)
    }

    /// Another diagram takes this one's place: new, sample, import into a blank one, or a dropped file. Call
    /// [`Files::keep`] with it next.
    pub fn forget(&mut self) {
        self.document.forget();
        self.draft_due = None;
        self.remember();
    }

    /// The diagram of `boxes` boxes was changed. The recovery copy is due a while after the last change.
    pub fn edited(&mut self, boxes: usize, now: Instant) {
        self.document.edited();
        self.draft_due = Some(now + if boxes > BIG { LATER } else { SOON });
    }

    /// When to call [`Files::keep`], if a change is waiting for its copy.
    #[must_use]
    pub fn draft_due(&self) -> Option<Instant> {
        self.draft_due
    }

    /// Writes the recovery copy. Give it the diagram as it is, without a waiting suggestion.
    pub fn keep(&mut self, snapshot: Diagram) {
        self.draft_due = None;
        let session = SmallFile {
            to: self.settings.path(Session::FILE),
            data: self.session_bytes(),
        };
        self.writer.put(Job::Draft {
            to: self.settings.path(DRAFT),
            diagram: Box::new(snapshot),
            session,
        });
    }

    /// Whether a save is being written. Another one has to wait.
    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.saving
    }

    /// What Save has to do next, or `None` while one is being written. `name` is offered for a new file.
    #[must_use]
    pub fn save_step(&self, kind: SaveKind, name: &str) -> Option<SaveStep> {
        (!self.saving).then(|| self.document.save_step(kind, name))
    }

    /// Writes the diagram to `to`, which then is its file. [`Files::poll`] says how it went.
    pub fn save_to(&mut self, to: &Path, snapshot: Diagram) {
        self.saving = true;
        self.writer.put(Job::Save {
            to: path::absolute(to).unwrap_or_else(|_| to.to_owned()),
            diagram: Box::new(snapshot),
            mark: self.document.mark(),
        });
    }

    /// Writes an exported SVG, PNG or page to the file the person chose.
    pub fn export_to(&mut self, to: &Path, data: Vec<u8>) {
        self.writer.put(Job::Export {
            to: to.to_owned(),
            data,
        });
    }

    /// What has finished since the last call.
    pub fn poll(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        while let Some(done) = self.writer.take() {
            events.push(match done {
                Done::Saved { to, mark, result } => {
                    self.saving = false;
                    match result {
                        Ok(stamp) => {
                            let name = session::base_name(&to);
                            self.session.add_recent(&to.to_string_lossy());
                            self.document.saved(mark, to, stamp);
                            self.remember();
                            Event::Saved { name }
                        }
                        Err(error) => Event::NotSaved(format!("Not saved: {error}")),
                    }
                }
                Done::Exported { to, result } => match result {
                    Ok(()) => Event::Exported {
                        name: session::base_name(&to),
                    },
                    Err(error) => Event::NotExported(format!("Not exported: {error}")),
                },
            });
        }
        events
    }

    /// The window closes without saving, as asked for.
    pub fn discard(&mut self) {
        self.draft_due = None;
        self.document.discard();
        self.remember();
        // It was never in a file, so let it go.
        if self.document.path().is_none() {
            self.writer.put(Job::Remove(self.settings.path(DRAFT)));
        }
    }

    /// Waits until everything is written. Dropping does too.
    pub fn flush(&self) {
        self.writer.flush();
    }

    /// Makes sure the folder is there, for callers that write their own files in it.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn create_folder(&self) -> io::Result<()> {
        self.settings.create()
    }
}
