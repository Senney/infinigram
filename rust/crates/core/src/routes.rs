//! The path of an arrow between two boxes. Ported from `src/routes.ts`.
use crate::model::Shape;
use infinigram_draw::{Pt, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub rect: Rect,
    /// Arrows meet it at the middle of a side.
    pub mid: bool,
    pub shape: Option<Shape>,
    /// Met at the left or right only.
    pub flat: bool,
}

/// Boxes to keep clear of, with a quick way to find those near a path.
#[derive(Default)]
pub struct Walls;

impl Walls {
    pub fn new(_boxes: &[Rect]) -> Self {
        todo!()
    }
}

pub fn direct(_a: &Anchor, _b: &Anchor) -> Option<Vec<Pt>> {
    todo!()
}

/// `skip` names walls that do not count for this arrow, by place in the list given to `Walls::new`: those that hold an end.
pub fn route(
    _a: &Anchor,
    _b: &Anchor,
    _walls: &Walls,
    _skip: [Option<usize>; 2],
    _gap: f64,
    _others: Option<&dyn Fn() -> Vec<Vec<Pt>>>,
) -> Option<Vec<Pt>> {
    todo!()
}
