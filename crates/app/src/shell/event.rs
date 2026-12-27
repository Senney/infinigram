//! Everything that can happen to the app.

use std::path::PathBuf;

use infinigram_desk::connect::Setup;
use infinigram_desk::update::Status;
use infinigram_draw::Pt;
use infinigram_editor::{Key, Mods, Pointer, Wheel};

use super::host::{About, Purpose};
use super::system_fonts::SystemFont;

/// Something that happened: what the person did, what a window of the system answered, or what another thread finished.
///
/// Places are in points from the top left of the window.
#[derive(Debug)]
pub enum Event {
    /// The window has this size now.
    Resized {
        /// Width in points.
        width: f64,
        /// Height in points.
        height: f64,
    },
    /// A button went down, or a finger touched.
    PointerDown(Pointer),
    /// The pointer moved, passing these places since the last time.
    PointerMoved(Pointer, Vec<Pt>),
    /// A button came up.
    PointerUp(Pointer),
    /// The system took the pointer away.
    PointerLost(u64),
    /// The system wants a right-click menu here.
    ContextMenu(Pt),
    /// The wheel turned, or a pinch.
    Wheel(Wheel, Pt),
    /// A key went down.
    KeyDown(Key, Mods),
    /// A key came up.
    KeyUp(Key),
    /// The window lost the keyboard.
    Blur,
    /// Something in the system's menu bar.
    Menu(MenuAction),
    /// The files that were chosen; none if the window was closed.
    Chosen(Purpose, Vec<PathBuf>),
    /// The button pressed in a question, or `None` if the system could not show it.
    Answered(About, Option<usize>),
    /// What is on the clipboard.
    Clipboard(Clip),
    /// A file that nothing would open.
    NotOpened(PathBuf),
    /// There is nothing on the system to choose files with.
    NoFileWindow,
    /// Files were dropped on the window.
    Dropped {
        /// The files.
        paths: Vec<PathBuf>,
        /// Where they were let go.
        at: Pt,
    },
    /// The app was started again, or the system asks it to open files. There may be none.
    Second(Vec<PathBuf>),
    /// The person wants the window closed.
    CloseRequested,
    /// The person wants to leave the app.
    QuitRequested,
    /// The Mac's dock icon was pressed.
    Reopen,
    /// An AI app has asked something.
    LinkWaiting,
    /// A file was written, or could not be.
    FilesDone,
    /// Something that is drawn has arrived, such as a picture or the system's fonts.
    Redraw,
    /// Updating moved on.
    Update(Status),
    /// The check for updates that was asked for is over.
    UpdateLooked(Status),
    /// The setup for AI apps is in place.
    Connected(Setup),
    /// Whether the system uses dark colours.
    SystemDark(bool),
    /// Whether the person asked the system for less movement.
    ReducedMotion(bool),
    /// Fonts for the panels, found among the system's.
    Fonts(Vec<SystemFont>),
}

/// What the clipboard holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Clip {
    /// Files that were copied.
    pub files: Vec<PathBuf>,
    /// A picture.
    pub image: Option<Picture>,
    /// Text.
    pub text: Option<String>,
}

/// A picture from the clipboard: straight RGBA, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Four bytes to a pixel.
    pub rgba: Vec<u8>,
}

/// The entries of the system's menu bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    /// New…
    New,
    /// Open…
    Open,
    /// Save.
    Save,
    /// Save as…
    SaveAs,
    /// Import a database schema…
    ImportSql,
    /// Export as interactive HTML…
    ExportHtml,
    /// Export this view as SVG…
    ExportSvg,
    /// Export this view as PNG…
    ExportPng,
    /// Connect Claude…
    Connect,
    /// Close the window (Mac).
    Close,
    /// Leave the app.
    Quit,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Cut.
    Cut,
    /// Copy.
    Copy,
    /// Paste.
    Paste,
    /// Tidy this level.
    Tidy,
    /// Find…
    Find,
    /// Fit everything.
    Fit,
    /// Full screen, which the window does itself.
    Fullscreen,
    /// Keyboard shortcuts.
    Shortcuts,
    /// Check for updates.
    CheckForUpdates,
}
