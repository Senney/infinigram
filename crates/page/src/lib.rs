//! The page inside an HTML export: a diagram that can be looked around in, drawn on the browser's own canvas.
//!
//! [`assemble`](crate::assemble) puts a file together from the [`PageParts`] that `build.mjs` makes. The rest is what
//! runs inside the file, compiled to WebAssembly: [`Page`] holds the diagram and the view, [`CanvasSurface`] writes a
//! frame as a list of numbers, and `web/main.js` plays it back and passes on input.
#![warn(missing_docs)]

#[cfg(not(target_arch = "wasm32"))]
mod assemble;
mod canvas_surface;
#[cfg(target_arch = "wasm32")]
mod ffi;
mod page;

#[cfg(not(target_arch = "wasm32"))]
pub use assemble::{PageParts, PartsError, assemble};
pub use canvas_surface::{CanvasSurface, Host, op};
pub use page::Page;
