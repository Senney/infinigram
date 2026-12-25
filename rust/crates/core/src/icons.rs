//! The built-in icons.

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

include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// Every icon, in the order the app lists them.
pub fn all() -> &'static [Icon] {
    ALL
}

/// The icon with this name.
pub fn get(name: &str) -> Option<&'static Icon> {
    BY_NAME
        .binary_search_by(|&i| ALL[usize::from(i)].name.cmp(name))
        .ok()
        .map(|at| &ALL[usize::from(BY_NAME[at])])
}
