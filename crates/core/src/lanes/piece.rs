//! One straight piece of a path, and what can be told from the pieces alone.

use infinigram_draw::Pt;

/// One straight piece of a path.
pub(super) struct Piece {
    /// Which strand, and which piece of it.
    pub(super) s: u32,
    pub(super) i: u32,
    /// Where it is across its direction: y for level pieces, x for upright ones.
    pub(super) c: f64,
    /// Where it starts and ends along its direction.
    pub(super) from: f64,
    pub(super) to: f64,
    /// Where it has been moved to.
    pub(super) x: f64,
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
    p.s != q.s && p.hi().min(q.hi()) - p.lo().max(q.lo()) > eps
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
