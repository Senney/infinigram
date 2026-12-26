//! The editor without a window or panels: a value [`Editor`] that is fed input and time, and gives back what to
//! draw and what the window should do.
//!
//! A window uses it like this. Pointer, wheel and key events go in through [`Editor::pointer_down`] and its
//! neighbours. After each, the window takes the [`Effect`]s with [`Editor::take_effects`] and does what they say.
//! While [`Editor::needs_frame`] is true it calls [`Editor::tick`] and [`Editor::paint`]; [`Editor::next_wake`] says
//! when something will happen with no input. Panels read [`Editor::properties`], [`Editor::outline`] and the other
//! data, and change things with [`Editor::run`].
#![forbid(unsafe_code)]

mod answer;
mod clipboard;
mod command;
mod cursor;
mod edit;
mod editor;
mod effect;
mod export_kind;
mod field;
mod gesture;
mod input;
mod library;
mod make;
mod panel;
mod panels;
mod review;
mod tool;
mod tour;

pub use answer::{Answer, ExportJob, PictureJob, Reply};
pub use command::{
    Align, BINDINGS, Binding, Chord, Command, Item, Key, Mods, Shortcut, Stride, ZOOM_BUTTON,
    ZOOM_KEY, shortcuts,
};
pub use cursor::Cursor;
pub use editor::Editor;
pub use effect::Effect;
pub use export_kind::ExportKind;
pub use field::TextField;
pub use infinigram_core::library::LibraryItem;
pub use infinigram_scene::{Camera, Theme, Wheel};
pub use input::{Button, Pointer, PointerKind};
pub use library::{ImportError, Incoming, Section, Shelf};
pub use panel::Panel;
pub use panels::{
    ArrowProps, BoxProps, Crumb, END_NAMES, EndName, Found, LinkGroup, LinkList, LinkRow, Outline,
    OutlineRow, Properties, kind_options,
};
pub use review::ReviewBar;
pub use tool::Tool;
