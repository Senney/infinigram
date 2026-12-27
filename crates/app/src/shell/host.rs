//! What only a system can do, behind a trait, so that the app can be run and tested without one.
//!
//! Nothing here waits. A question or a choice of files comes back later as an [`crate::shell::Event`].

use std::path::{Path, PathBuf};

use infinigram_gpu::{Error, Offscreen};

/// What a choice of files is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// A diagram to open.
    Open,
    /// Where to save the diagram.
    Save,
    /// Where to save a picture or page.
    Export,
    /// A database script.
    Sql,
    /// Pictures and libraries for "Your icons".
    Icons,
}

/// A window for choosing files. The answer is [`crate::shell::Event::Chosen`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDialog {
    /// What it is for, which the answer names.
    pub purpose: Purpose,
    /// Kinds of file: what each is called, and their endings.
    pub filters: Vec<(String, Vec<&'static str>)>,
    /// For a save window: the file name offered, with its folder if it has one.
    pub start: Option<PathBuf>,
}

impl FileDialog {
    /// Whether it asks where to write, rather than what to read.
    #[must_use]
    pub fn saves(&self) -> bool {
        matches!(self.purpose, Purpose::Save | Purpose::Export)
    }

    /// Whether more than one file can be chosen.
    #[must_use]
    pub fn many(&self) -> bool {
        self.purpose == Purpose::Icons
    }
}

/// What a question is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// The window is closing with unsaved changes.
    Closing,
    /// Another program changed the file that is being saved.
    ChangedElsewhere,
}

/// A question in a box of the system's. The answer is [`crate::shell::Event::Answered`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageBox {
    /// What it is about, which the answer names.
    pub about: About,
    /// The question.
    pub message: String,
    /// What is said under it, or nothing.
    pub detail: String,
    /// The buttons, in order.
    pub buttons: [&'static str; 3],
    /// The button that Enter presses.
    pub default: usize,
    /// The button that Escape presses.
    pub cancel: usize,
}

/// The system, as the app needs it.
pub trait Host {
    /// Opens a window for choosing files.
    fn choose(&mut self, dialog: FileDialog);
    /// Asks a question.
    fn question(&mut self, question: MessageBox);
    /// Puts text on the clipboard.
    fn set_clipboard(&mut self, text: &str);
    /// Reads the clipboard. The answer is [`crate::shell::Event::Clipboard`].
    fn read_clipboard(&mut self);
    /// Names the window.
    fn set_title(&mut self, title: &str);
    /// Opens a web page in the browser.
    fn open_url(&mut self, url: &str);
    /// Opens a file with the program for it. [`crate::shell::Event::NotOpened`] says if it could not.
    fn open_file(&mut self, path: &Path);
    /// Shows a file in its folder.
    fn show_file(&mut self, path: &Path);
    /// Brings the window to the front.
    fn focus_window(&mut self);
    /// Takes the window away while the app keeps running, as on a Mac.
    fn close_window(&mut self);
    /// Brings it back.
    fn show_window(&mut self);
    /// Ends the program.
    fn quit(&mut self);
    /// Something to draw pictures with, away from the window.
    ///
    /// # Errors
    /// When there is no usable graphics at all.
    fn offscreen(&mut self) -> Result<Offscreen, Error>;
}
