//! A diagram as SVG and PNG, pictures of one box for AI apps, and where an exported page is put. The page itself is
//! put together by `infinigram-page`.
//!
//! Each gives the contents of the file; [`crate::files::Files::export_to`] writes it where the person chose.

mod downloads;
#[cfg(windows)]
mod known_folder;
mod names;
mod place;
mod png;
mod svg;

pub use downloads::downloads;
pub use names::{kind_name, suggested_name};
pub use place::{Existing, PlaceError, place_page};
pub use png::{PICTURE, PNG_SCALE, PictureError, encode_png, picture_of, png};
pub use svg::{svg, svg_with};
