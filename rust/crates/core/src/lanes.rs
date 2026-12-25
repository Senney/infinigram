//! Moves arrows that run along each other apart. Ported from `src/lanes.ts`.
use crate::routes::{Anchor, Walls};
use infinigram_draw::Pt;

pub struct Strand {
    pub pts: Vec<Pt>,
    pub a: Anchor,
    pub b: Anchor,
    /// The points it was given to pass, if any.
    pub via: Vec<Pt>,
}

pub fn separate(_strands: Vec<Strand>, _walls: &Walls, _gap: f64, _eps: f64) -> Vec<Vec<Pt>> {
    todo!()
}
