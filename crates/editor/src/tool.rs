//! The tools of the toolbar.

/// What a press on the canvas does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Selects, moves and pans.
    #[default]
    Move,
    /// Draws a new box.
    Box,
    /// Pulls an arrow.
    Arrow,
    /// Places words.
    Text,
    /// Draws by hand.
    Pen,
}

impl Tool {
    /// In the order of the toolbar.
    pub const ALL: [Self; 5] = [Self::Move, Self::Box, Self::Arrow, Self::Text, Self::Pen];

    /// The key that picks it.
    #[must_use]
    pub fn key(self) -> char {
        match self {
            Self::Move => 'v',
            Self::Box => 'b',
            Self::Arrow => 'a',
            Self::Text => 't',
            Self::Pen => 'p',
        }
    }

    /// What the toolbar calls it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Box => "Box",
            Self::Arrow => "Arrow",
            Self::Text => "Text",
            Self::Pen => "Pen",
        }
    }

    /// The name of its icon.
    #[must_use]
    pub fn icon(self) -> &'static str {
        match self {
            Self::Move => "mouse-pointer-2",
            Self::Box => "square",
            Self::Arrow => "move-right",
            Self::Text => "type",
            Self::Pen => "pencil",
        }
    }
}
