//! The diagram and everything worked out from it. No screen, window or disk code.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod json;

pub mod icons;
pub mod library;
pub mod links;
pub mod model;
pub mod store;
pub mod stress;
pub mod util;

/// The sample diagram that the app starts with, as a file.
pub fn sample() -> &'static str {
    include_str!("../../../../src/sample.json")
}
pub mod kinds;
pub mod lanes;
pub mod layout;
pub mod routes;
pub mod shapes;
pub mod steer;
pub mod tidy;
