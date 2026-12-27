//! Diagram files, recent files, settings, and unsaved work kept after a crash.
//!
//! [`Files`] ties them together for the window. It never holds the diagram: it hands one out when a file is read, and
//! takes a copy when one is to be written, which happens on another thread.

pub mod document;
pub mod pictures;
pub mod session;
pub mod settings;
pub mod writer;

mod desk;

pub use desk::{Event, Files, Restored};
pub use document::{Document, SaveKind, SaveStep, blank, read, sample};
pub use session::{Recent, Session};
pub use settings::{Prefs, Settings, write_safely};
