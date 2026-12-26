//! Everything on screen that is not the canvas: the bar, menus, side panels, dialogs and notices, made with `egui`.
//!
//! It reads and changes the [`Editor`](infinigram_editor::Editor) directly. What it cannot do itself, such as opening a file, it asks for with
//! an [`Ask`]. It never touches a disk, the network or the window.

mod ask;
mod bar;
mod canvas_text;
mod dialogs;
mod facts;
mod icons;
mod kit;
mod menus;
mod outline;
mod props;
mod review;
mod shapes;
mod symbols;
#[doc(hidden)]
pub mod testing;
#[expect(
    clippy::module_inception,
    reason = "the file is named after its main item"
)]
mod ui;

pub use ask::{Ask, Shown, Unsaved};
pub use facts::{Claude, Facts, Notice, Recent, ThemeChoice, Update};
pub use ui::Ui;
use ui::{Popup, Side};
