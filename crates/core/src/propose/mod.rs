//! Turns what a model asks for ("put Cache in Orders service, next to Checkout") into changes with positions.
//! It works on a copy, so nothing here touches the person's diagram.

mod apply;
mod edit;
mod lines;
mod look;
mod marks;
mod parse;
mod place;
mod proposal;
mod refusal;
mod work;

pub use edit::{Edit, Side, Stop};
pub use marks::{Mark, Marks};
pub use parse::parse_edits;
pub use proposal::{Proposal, propose};
pub use refusal::ProposeError;
