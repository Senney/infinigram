use crate::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ends {
    /// Flat ends and sharp corners.
    #[default]
    Butt,
    /// Round ends and corners.
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub alpha: f64,
    pub width: f64,
    pub ends: Ends,
    /// Lengths of a dash and of the gap after it.
    pub dash: Option<[f64; 2]>,
}
