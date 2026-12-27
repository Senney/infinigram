//! What the diagram is drawn with: a small set of shapes and text, in window units (points, y down).
//!
//! `infinigram-scene` calls a [`Surface`]. The GPU, SVG export and tests each implement it, so all of them show the same
//! picture. Coordinates are `f64` here. The scene keeps them near the screen, so a surface may turn them into `f32`.

mod color;
mod fill;
mod pt;
mod rect;
mod ruler;
mod shape;
mod size;
mod stroke;
mod surface;
pub mod svg;
mod text;

pub use color::Color;
pub use fill::Fill;
pub use pt::{Pt, pt};
pub use rect::{Rect, rect};
pub use ruler::Ruler;
pub use shape::{Seg, Shape};
pub use size::Size;
pub use stroke::{Ends, Stroke};
pub use surface::Surface;
pub use text::{Align, Face, Text};
