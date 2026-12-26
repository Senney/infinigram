//! The parts of dagre 3.1.5 that `layout` uses: a layered layout of plain boxes and unlabelled arrows.
//! Ported under the MIT licence in `LICENSE`, beside this file.
//!
//! Nodes are numbers, in the order they were added. Where the original depends on the order of the keys of a
//! JavaScript object, that order is kept, because the result depends on it. JavaScript puts keys that are
//! whole numbers first, so the caller says how many such nodes it put at the front (`numbered`).
//!
//! Left out, as they cannot change where a node goes here: compound graphs (no node has children), edge labels
//! (no edge has a size, so no label gets a place), self edges (none are added), the other rankers, the line
//! drawn for each edge, and `removeEmptyRanks` (nothing is nested, so it removes nothing). Still here are the
//! halved rank gap and doubled edge length that dagre makes room for labels with.

mod adjacent;
mod layered;
mod ordered;
mod position;
mod rank;
mod sweep;

use adjacent::Adjacent;
use layered::Layered;
pub(crate) use ordered::{Dir, Ordered, order};

#[cfg(test)]
mod tests;
