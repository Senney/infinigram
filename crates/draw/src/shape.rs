use crate::{Pt, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Pt),
    Line(Pt),
    /// A control point, then the end.
    Quad(Pt, Pt),
    /// Part of an upright ellipse, clockwise on screen: middle, radii, first and last angle in radians. A line joins it to
    /// what came before in the same piece.
    Arc {
        center: Pt,
        radii: Pt,
        from: f64,
        to: f64,
    },
    /// A rounded corner at the first point, towards the second, as canvas `arcTo` does. The corner is always a right angle.
    Corner {
        at: Pt,
        towards: Pt,
        radius: f64,
    },
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape<'a> {
    Rect(Rect),
    /// Never rounder than half the shorter side.
    Round(Rect, f64),
    /// Middle and radii.
    Ellipse(Pt, Pt),
    Path(&'a [Seg]),
}
