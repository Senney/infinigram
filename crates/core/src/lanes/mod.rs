//! Moves arrows that would lie on top of each other into lanes side by side, like the lines on a transit map. It only
//! shifts the level and upright pieces that `routes.rs` made, so arrows keep their shape.

mod order;
mod piece;
mod separate;
mod sets;
mod sort;
mod spread;
mod sweep;

pub use separate::{Strand, separate};
