//! The look of today's app: its colours, fonts and controls, drawn by hand so that nothing of `egui`'s own shows.

mod button;
mod checkbox;
mod face;
mod field;
mod fonts;
mod keys;
#[expect(
    clippy::module_inception,
    reason = "the file is named after its main item"
)]
mod kit;
mod layer;
mod paint;
mod palette;
mod scroll;
mod select;
mod style;
mod text;

pub(crate) use button::{Button, Look};
pub(crate) use face::{BODY, Face, SMALL, Type};
pub(crate) use field::{Area, Lines, select_all};
pub(crate) use fonts::{Added, fonts};
pub(crate) use keys::{id, key};
pub(crate) use kit::{Control, Kit, Reach, Scrolls, Shade};
pub(crate) use layer::{child, describe, layer};
pub(crate) use paint::{boxed, ring, triangle};
pub(crate) use palette::Palette;
pub(crate) use scroll::scrolled;
pub(crate) use style::style;
pub(crate) use text::{elided, galley, galley_anywhere, tabular, tail, tall, text, width};
