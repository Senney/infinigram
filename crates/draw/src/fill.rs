use crate::Color;

/// What the inside of a shape or of letters is painted with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    /// The colour.
    pub color: Color,
    /// From 0, not to be seen, to 1, opaque.
    pub alpha: f64,
}
