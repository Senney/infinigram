//! The diagram itself. Every change goes through `Diagram::apply`, which returns the changes that undo it.

mod arena;
mod codes;
mod data;
mod diagram;
mod fields;
mod file;
mod json_form;
mod op;
mod order;
mod patch;
mod uid;

pub use data::{Asset, Assets, BoxData, Color, EdgeData, End, Heads, Id, Kind, Pt, Shape, Tree};
pub use diagram::{Ancestors, BoxId, Diagram, Edge, EdgeId, Node, Walk};
pub use file::Clip;
pub use op::{LoadError, Op, OpError};
pub use patch::{BoxField, BoxPatch, EdgeField, EdgePatch};
pub use uid::uid;

/// The inside of any box is always this many units wide, so depth costs no precision.
pub const UNIT: f64 = 1000.0;
