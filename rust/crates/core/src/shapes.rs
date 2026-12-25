//! What each shape is. Ported from `src/shapes.ts`.
use crate::model::Shape;
use infinigram_draw::{Pt, Rect, Seg};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectSide {
    Left,
    Right,
    Top,
    Bottom,
}

/// The outline of a shape, in the simplest form a surface can draw it in.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    Round(Rect, f64),
    Ellipse(Pt, Pt),
    Path(Vec<Seg>),
}

pub struct ShapeDef {
    pub outline: fn(Rect) -> Outline,
    pub detail: Option<fn(Rect) -> Outline>,
    pub bare: bool,
    pub mid: bool,
    pub inset: Option<fn(Rect, RectSide, f64) -> f64>,
    pub center: bool,
    /// How far down the name is, as a part of the height: with an icon, with only a description, and alone.
    pub name: [f64; 3],
    pub icon: fn(Rect, f64) -> Pt,
    /// The widest that the name and the description can be, as a part of the width.
    pub room: Option<[f64; 2]>,
    pub placed: Option<f64>,
    pub scale: Option<f64>,
}

/// What a shape is. None, or one that is not known here, is a rectangle.
pub fn shape_of(_s: Option<Shape>) -> &'static ShapeDef {
    todo!()
}
