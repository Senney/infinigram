//! `infinigram-draw`'s surface on the graphics card, through `wgpu`.
//!
//! [`Canvas`] turns drawing calls into one small record per shape or letter and draws them with a single pipeline, in
//! the order they were given. [`Offscreen`] draws the same into memory, with no window.

mod atlas;
mod canvas;
mod error;
mod fonts;
mod offscreen;
mod path;
mod pictures;
mod recorder;
mod renderer;
mod text_ruler;

pub use canvas::{Canvas, Pace, Stats};
pub use error::Error;
pub use offscreen::{Handles, Image, Offscreen, instance};
pub use text_ruler::TextRuler;
