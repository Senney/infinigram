use crate::{Fill, Pt};

/// One of the five bundled fonts. Characters that a font lacks come from the system's fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Schibsted Grotesk at 400, 500 or 700.
    Sans,
    SansMedium,
    SansBold,
    /// JetBrains Mono at 400 or 600, without joined-up code symbols.
    Mono,
    MonoSemi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// One line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text<'a> {
    pub text: &'a str,
    pub face: Face,
    pub px: f64,
    /// `y` is the middle of the line, as with canvas `textBaseline = "middle"`.
    pub at: Pt,
    pub align: Align,
    /// Reads from bottom to top, centred on `at`.
    pub up: bool,
    pub fill: Fill,
}
