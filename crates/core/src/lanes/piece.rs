//! One straight piece of a path, and what can be told from the pieces alone.

use infinigram_draw::Pt;

/// One straight piece of a path.
pub(super) struct Piece {
    /// Which strand it is part of.
    pub(super) strand: u32,
    /// Which piece of that strand: it ends at the point with this number.
    pub(super) index: u32,
    /// Where it is across its direction: y for level pieces, x for upright ones.
    pub(super) across: f64,
    /// Where it starts and ends along its direction.
    pub(super) from: f64,
    pub(super) to: f64,
    /// Where across it has been moved to.
    pub(super) moved: f64,
    pub(super) held: bool,
}

impl Piece {
    pub(super) fn lo(&self) -> f64 {
        self.from.min(self.to)
    }
    pub(super) fn hi(&self) -> f64 {
        self.from.max(self.to)
    }
}

pub(super) fn together(p: &Piece, q: &Piece, eps: f64) -> bool {
    p.strand != q.strand && p.hi().min(q.hi()) - p.lo().max(q.lo()) > eps
}

/// Like `Math.sign`: zero gives zero.
pub(super) fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// True when the first piece is level. Pieces take turns, so this settles the rest, even ones of no length.
pub(super) fn starts_flat(pts: &[Pt]) -> bool {
    for i in 1..pts.len() {
        let dx = (pts[i].x - pts[i - 1].x).abs();
        let dy = (pts[i].y - pts[i - 1].y).abs();
        if dx != dy {
            return (dx > dy) == (i % 2 == 1);
        }
    }
    true
}
