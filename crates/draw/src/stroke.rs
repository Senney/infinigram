use crate::Color;

/// How lines end and turn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ends {
    /// Flat ends and sharp corners.
    #[default]
    Butt,
    /// Round ends and corners.
    Round,
}

/// How an outline or a line is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    /// The colour.
    pub color: Color,
    /// From 0, not to be seen, to 1, opaque.
    pub alpha: f64,
    /// How wide the line is.
    pub width: f64,
    /// How it ends and turns.
    pub ends: Ends,
    /// Lengths of a dash and of the gap after it.
    pub dash: Option<[f64; 2]>,
}
