//! The shapes of the pointer.

/// The shape of the pointer over the canvas.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    /// The usual arrow.
    #[default]
    Default,
    /// A text bar.
    Text,
    /// A cross, where something can be drawn or pulled out.
    Crosshair,
    /// An open hand.
    Grab,
    /// A closed hand, while panning.
    Grabbing,
    /// Arrows in four directions, over a dot of an arrow.
    Move,
}

impl Cursor {
    /// The CSS name.
    #[must_use]
    pub fn css(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Text => "text",
            Self::Crosshair => "crosshair",
            Self::Grab => "grab",
            Self::Grabbing => "grabbing",
            Self::Move => "move",
        }
    }
}
