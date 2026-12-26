/// A point, or a pair of sizes such as the radii of an ellipse.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    /// Across, to the right.
    pub x: f64,
    /// Down.
    pub y: f64,
}

/// The point at `x`, `y`.
#[must_use]
pub const fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}
