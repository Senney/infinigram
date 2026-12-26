//! What the editor asks the window to do.

use crate::{Answer, ExportKind, Panel, TextField};

/// Something for the window to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Something changed: paint again, and read the panel data again.
    Redraw,
    /// Put this on the clipboard.
    CopyText(String),
    /// Read the clipboard, then call [`crate::Editor::paste_text`] or [`crate::Editor::add_pictures`].
    RequestPaste,
    /// Show a text field on the canvas, filled, focused and with all of it selected.
    StartRename(TextField),
    /// Take that text field away.
    EndRename,
    /// Focus the field for the selected arrow's label, in the properties panel.
    FocusArrowLabel,
    /// Give the keyboard to the canvas.
    FocusCanvas,
    /// Open a panel.
    OpenPanel(Panel),
    /// Close a panel.
    ClosePanel(Panel),
    /// Close menus, such as the right-click menu.
    ClosePopups,
    /// Show these words to the person for a few seconds.
    Notice(String),
    /// Save the diagram ([`crate::Editor::to_json`]), asking for a name only if it has none.
    Save,
    /// Save the diagram, always asking where.
    SaveAs,
    /// Ask for a diagram to open, then call [`crate::Editor::open`].
    Open,
    /// Start a new diagram, such as with [`crate::Editor::new_diagram`].
    New,
    /// Make a picture or page.
    Export(ExportKind),
    /// The answer to a request that was waiting. See [`Reply::Later`](crate::Reply::Later).
    Answer {
        /// The number that [`Reply::Later`](crate::Reply::Later) gave.
        ticket: u64,
        /// What to send.
        answer: Answer,
    },
    /// Scroll the outline so that the selected row shows.
    RevealSelected,
}
