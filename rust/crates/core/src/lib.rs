//! The diagram and everything worked out from it. No screen, window or disk code.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod dagre;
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
pub mod ask;
pub mod convert;
pub mod kinds;
pub mod lanes;
pub mod layout;
pub mod place;
pub mod propose;
pub mod routes;
pub mod schema;
pub mod shapes;
pub mod sql;
pub mod steer;
pub mod tidy;
