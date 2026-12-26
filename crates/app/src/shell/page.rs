//! The parts of the exported web page, which the build puts in if `crates/page/build.mjs` has made them.

pub use infinigram_page::{PageParts, assemble};

/// The parts, or nothing in a build made without them.
pub const PARTS: Option<PageParts<'static>> = include!(concat!(env!("OUT_DIR"), "/page.rs"));

/// Said when a page is asked for and this build cannot make one.
pub const MISSING: &str =
    "This copy of Infinigram was built without the parts of a web page, so it cannot make one.";
