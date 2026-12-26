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
    pub const ALL: [Tool; 5] = [Tool::Move, Tool::Box, Tool::Arrow, Tool::Text, Tool::Pen];

    /// The key that picks it.
    pub fn key(self) -> char {
        match self {
            Tool::Move => 'v',
            Tool::Box => 'b',
            Tool::Arrow => 'a',
            Tool::Text => 't',
            Tool::Pen => 'p',
        }
    }

    /// What the toolbar calls it.
    pub fn name(self) -> &'static str {
        match self {
            Tool::Move => "Move",
            Tool::Box => "Box",
            Tool::Arrow => "Arrow",
            Tool::Text => "Text",
            Tool::Pen => "Pen",
        }
    }

    /// The name of its icon.
    pub fn icon(self) -> &'static str {
        match self {
            Tool::Move => "mouse-pointer-2",
            Tool::Box => "square",
            Tool::Arrow => "move-right",
            Tool::Text => "type",
            Tool::Pen => "pencil",
        }
    }
}
