//! The diagram on screen: the camera and flying, what is under the pointer, colours, the layout of arrows and labels,
//! and drawing onto any [`Surface`](infinigram_draw::Surface).
//!
//! A frame is a [`Scene`] (diagram, camera, window, selection) drawn by a [`Painter`], which gives back the [`Layout`]
//! that clicks and steering read. A [`View`] holds the camera and window of one place that shows a diagram.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bend;
mod flight;
mod grid;
mod layout;
mod overlay;
mod paint;
mod places;
mod slots;
mod text;
mod theme;
mod view;

pub use bend::{
    Carried, Dot, Guide, carried, dots, grab, remove_dot, set_via, shifted, straighten, to_units,
    via_of,
};
pub use flight::Flight;
pub use infinigram_core::propose::{Mark, Marks};
pub use layout::{Arrow, Label, Layout, Layouter, Path, Scene, Seen, Spot};
pub use overlay::{Drag, Overlay, Pull, Stroking, paint_overlay};
pub use paint::{Painter, Style, Typing};
pub use places::{Camera, Frame, Space, Where, extent, fit, out_of, picture_camera, settle};
pub use theme::{Look, Theme, look};
pub use view::{View, Wheel};
