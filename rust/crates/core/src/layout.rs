//! Automatic layout. Ported from `src/layout.ts`.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
}

pub struct Plan {
    /// In the order of the sizes given.
    pub at: Vec<Placed>,
    pub w: f64,
    pub h: f64,
}

/// `sizes` are widths and heights, and `links` join them by their place in that list. The usual `aspect` is 1.4.
pub fn arrange(
    _sizes: &[(f64, f64)],
    _links: &[(usize, usize)],
    _aspect: f64,
    _across: bool,
) -> Plan {
    todo!()
}
