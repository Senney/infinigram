use crate::{Fill, Pt};

/// One of the five bundled fonts. Characters that a font lacks come from the system's fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Schibsted Grotesk at 400, 500 or 700.
    /// The sans at 400.
    Sans,
    /// The sans at 500.
    SansMedium,
    /// The sans at 700.
    SansBold,
    /// `JetBrains` Mono at 400 or 600, without joined-up code symbols.
    /// The monospace at 400.
    Mono,
    /// The monospace at 600.
    MonoSemi,
}

/// Which part of a line of text is at the point it is put at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Its left end.
    #[default]
    Left,
    /// Its middle.
    Center,
    /// Its right end.
    Right,
}

/// One line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text<'text> {
    /// The words.
    pub text: &'text str,
    /// The font.
    pub face: Face,
    /// The text size.
    pub px: f64,
    /// `y` is the middle of the line, as with canvas `textBaseline = "middle"`.
    pub at: Pt,
    /// Which part of the line is at `at`.
    pub align: Align,
    /// Reads from bottom to top, centred on `at`.
    pub up: bool,
    /// Its colour.
    pub fill: Fill,
}
