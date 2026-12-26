//! What comes out of the panels.

use std::path::PathBuf;

use infinigram_desk::files::SaveKind;
use infinigram_draw::Rect;
use infinigram_editor::ExportKind;

use super::ThemeChoice;

/// Something for the shell to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// A new, empty diagram.
    Blank,
    /// A new, empty diagram, and then the window for a database schema.
    BlankWithSql,
    /// The sample.
    Sample,
    /// Choose a diagram file, or open this one.
    Open(Option<PathBuf>),
    /// Save, or save under another name.
    Save(SaveKind),
    /// Export the diagram or the view.
    Export(ExportKind),
    /// Choose a `.sql` file. The answer comes back through [`Ui::open_sql`](super::Ui::open_sql).
    ChooseSql,
    /// Choose icon files to add.
    ChooseIcons,
    /// An answer to [`Ui::ask_unsaved`](super::Ui::ask_unsaved).
    Unsaved(Unsaved),
    /// Use these colours.
    Theme(ThemeChoice),
    /// Whether the wheel pans was changed in the editor, so that it is remembered.
    WheelChanged,
    /// Copy this text.
    Copy(String),
    /// Let AI apps read the open diagram, or not.
    AllowAi(bool),
    /// Hand the extension to Claude Desktop, or show where it is.
    Extension {
        /// Show the file only.
        show: bool,
    },
    /// The menu entry about updates was chosen.
    CheckForUpdate,
    /// The button of the notice about updates was pressed.
    UpdateAction,
    /// The notice about updates was dismissed.
    DismissUpdate,
    /// Look for updates by itself, or not.
    AutoUpdate(bool),
}

/// What to do with unsaved changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsaved {
    /// Save first.
    Save,
    /// Go on without saving.
    Discard,
    /// Stay.
    Cancel,
}

/// What came of one frame of the panels.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Things for the shell to do, in order.
    pub asks: Vec<Ask>,
    /// Where the canvas is not covered, for [`Editor::resize`](infinigram_editor::Editor::resize): the bars and side panels are outside it.
    pub free: Option<Rect>,
}
