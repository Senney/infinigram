//! Looks for mistakes in drawing by trying things that nobody thought of: random drawings, and random diagrams looked at
//! from random places while they are changed. There is no right picture to compare with, so it checks what has to be true
//! of every picture. See `check.rs` for the list, and ARCHITECTURE.md for how to use it.
#![forbid(unsafe_code)]

pub mod call;
pub mod case;
mod check;
mod dice;
mod look;
mod make;
mod shrink;

pub use case::Case;
pub use check::{Failure, check, picture};
pub use make::case as make;
pub use shrink::shrink;
