//! The window, files, AI apps and updates, joined to the editor and the panels.
//!
//! [`App`] is everything without a window: it takes [`Event`]s and asks a [`Host`] for what only a system can do.
//! [`window`] is the real window around it. Tests feed an `App` with a pretend host, so nothing opens.

mod app;
mod event;
mod host;
pub mod page;
pub mod system_fonts;
pub mod window;

pub use app::{App, Config, Post};
pub use event::{Clip, Event, MenuAction, Picture};
pub use host::{About, FileDialog, Host, MessageBox, Purpose};

/// The version the program was built as: the release's tag without its "v".
pub const VERSION: &str = env!("APP_VERSION");

/// Whether this build was made to be installed, and so may update itself.
pub const PACKAGED: bool = matches!(env!("APP_PACKAGED").as_bytes(), b"1");
