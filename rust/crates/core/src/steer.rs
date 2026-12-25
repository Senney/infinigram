//! Takes an arrow through the points it has to pass. Ported from `src/steer.ts`.
use crate::model::{BoxId, Diagram, EdgeId};
use crate::routes::{Anchor, Walls};
use infinigram_draw::Pt;

pub fn steer(
    _a: &Anchor,
    _b: &Anchor,
    _via: &[Pt],
    _walls: &Walls,
    _skip: [Option<usize>; 2],
    _gap: f64,
) -> Option<Vec<Pt>> {
    todo!()
}

/// The boxes that an arrow passes behind.
pub fn behind(_d: &Diagram, _e: EdgeId) -> Vec<BoxId> {
    todo!()
}
