use crate::{Pt, Rect};

/// One step of a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    /// Starts a new piece at a point.
    Move(Pt),
    /// A straight line to a point.
    Line(Pt),
    /// A curve to a point, bent by a control point.
    Quad {
        /// What it bends towards.
        control: Pt,
        /// Where it ends.
        to: Pt,
    },
    /// Part of an upright ellipse, clockwise on screen: middle, radii, first and last angle in radians. A line joins it to
    /// what came before in the same piece.
    Arc {
        /// The middle of the ellipse.
        center: Pt,
        /// Half its width and half its height.
        radii: Pt,
        /// The angle it starts at.
        from: f64,
        /// The angle it ends at.
        to: f64,
    },
    /// A rounded corner at the first point, towards the second, as canvas `arcTo` does. The corner is always a right angle.
    Corner {
        /// Where the two sides would meet.
        at: Pt,
        /// The point that the second side leads to.
        towards: Pt,
        /// How round the corner is.
        radius: f64,
    },
    /// A line back to the start of the piece.
    Close,
}

/// What can be filled and outlined.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape<'path> {
    /// With square corners.
    Rect(Rect),
    /// With round corners.
    Round {
        /// Where it is.
        rect: Rect,
        /// How round the corners are. Never rounder than half the shorter side.
        radius: f64,
    },
    /// An upright ellipse.
    Ellipse {
        /// The middle of the ellipse.
        center: Pt,
        /// Half its width and half its height.
        radii: Pt,
    },
    /// Its steps, in order.
    Path(&'path [Seg]),
}
