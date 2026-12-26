//! The parts of the window that can be opened and closed.

/// A part of the window that the editor can ask to be opened or closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    /// The box that searches names.
    Find,
    /// Shapes and icons, on the left.
    Library,
    /// The outline and links, on the left.
    Outline,
}
