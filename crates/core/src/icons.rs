//! The built-in icons.

#[cfg(feature = "given-icons")]
use std::sync::OnceLock;

/// One icon, drawn as a path on a 24 by 24 grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Icon {
    /// The name files use.
    pub name: &'static str,
    /// SVG path data.
    pub path: &'static str,
    /// Words to find it by.
    pub words: &'static str,
}

#[cfg(not(feature = "given-icons"))]
include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// The icons handed over at start, sorted by name.
#[cfg(feature = "given-icons")]
static GIVEN: OnceLock<Vec<Icon>> = OnceLock::new();

/// Sets the icons there are, once, in a build without the built-in ones. Later calls change nothing.
#[cfg(feature = "given-icons")]
pub fn provide(mut icons: Vec<Icon>) {
    icons.sort_by_key(|i| i.name);
    let _ = GIVEN.set(icons);
}

/// Every icon, in the order the app lists them.
#[cfg(not(feature = "given-icons"))]
#[must_use]
pub fn all() -> &'static [Icon] {
    ALL
}

/// The icon with this name.
#[cfg(not(feature = "given-icons"))]
#[must_use]
pub fn get(name: &str) -> Option<&'static Icon> {
    BY_NAME
        .binary_search_by(|&i| ALL[usize::from(i)].name.cmp(name))
        .ok()
        .map(|at| &ALL[usize::from(BY_NAME[at])])
}

/// Every icon that was handed over, by name.
#[cfg(feature = "given-icons")]
pub fn all() -> &'static [Icon] {
    GIVEN.get().map_or(&[], Vec::as_slice)
}

/// The icon with this name.
#[cfg(feature = "given-icons")]
#[must_use]
pub fn get(name: &str) -> Option<&'static Icon> {
    let all = all();
    all.binary_search_by(|i| i.name.cmp(name))
        .ok()
        .map(|at| &all[at])
}
