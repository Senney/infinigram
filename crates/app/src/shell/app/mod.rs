//! Everything the app does apart from having a window: what is open, what is asked and answered, and when to draw.

mod ai;
#[expect(
    clippy::module_inception,
    reason = "the file is named after its main item"
)]
mod app;
mod config;
mod documents;
mod input;
mod updates;

use app::start_files;
pub use app::{App, MIN_SIZE, Post, SIZE};
pub use config::Config;
