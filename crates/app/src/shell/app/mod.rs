//! Everything the app does apart from having a window: what is open, what is asked and answered, and when to draw.

mod ai;
#[expect(
    clippy::module_inception,
    reason = "the file is named after its main item"
)]
mod app;
mod config;
mod documents;
mod export_error;
mod input;
mod updates;

use app::Pictures;
pub use app::{App, Post};
pub(crate) use app::{MIN_SIZE, SIZE};
pub use config::Config;
