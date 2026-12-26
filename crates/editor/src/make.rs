//! A new box, ready to be filled in.

use infinigram_core::model;
use infinigram_core::model::{Kind, Tree};

/// A new box of this kind, with nothing in it yet.
pub(crate) fn tree(kind: Kind, x: f64, y: f64, w: f64, h: f64) -> Tree {
    Tree::new(model::uid(), kind, x, y, w, h)
}
