//! Which of two pieces on the same line goes first, so that their arrows cross as little as they can.

use super::Strand;
use super::piece::{self, Piece};
use infinigram_draw::Pt;

/// Where a walk along a path is, and which way it goes.
#[derive(Clone, Copy)]
struct Cursor<'path> {
    points: &'path [Pt],
    /// The point it is heading for. A step back before the start wraps to a number far past the end.
    next: usize,
    /// 1 or -1.
    step: isize,
}

impl Cursor<'_> {
    /// The point it is heading for. `None` past either end.
    fn ahead(&self) -> Option<Pt> {
        self.points.get(self.next).copied()
    }

    /// The point it comes from.
    fn behind(&self) -> Pt {
        self.points[self.next.wrapping_add_signed(-self.step)]
    }

    /// Which way the path turns at the point ahead: 1, -1, or 0 at its end.
    fn turn(&self) -> i32 {
        let Some(&c) = self.points.get(self.next.wrapping_add_signed(self.step)) else {
            return 0;
        };
        let (a, b) = (self.behind(), self.points[self.next]);
        piece::sign((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)) as i32
    }

    fn advance(&mut self) {
        self.next = self.next.wrapping_add_signed(self.step);
    }
}

/// Follows two paths that run together until they part. Returns 1 or -1 for the side of `q` that `p` has to be on so
/// they do not cross there, seen in the direction of travel, or 0 if they never part.
fn parting(mut p: Cursor<'_>, mut q: Cursor<'_>, eps: f64) -> i32 {
    while let (Some(b), Some(other)) = (p.ahead(), q.ahead()) {
        let a = p.behind();
        let ahead = if (b.x - a.x).abs() > (b.y - a.y).abs() {
            (b.x - other.x) * piece::sign(b.x - a.x)
        } else {
            (b.y - other.y) * piece::sign(b.y - a.y)
        };
        let (tp, tq) = (p.turn(), q.turn());
        if ahead < -eps {
            return tp;
        }
        if ahead > eps {
            return -tq;
        }
        if tp != tq {
            return if tp != 0 && tq != 0 { tp } else { 0 };
        }
        if tp == 0 {
            return 0;
        }
        p.advance();
        q.advance();
    }
    0
}

/// Negative when `p` should come before `q` (above it, or left of it) where both lie on the same line.
pub(super) fn order(strands: &[Strand], p: &Piece, q: &Piece, flat: bool, eps: f64) -> i32 {
    if p.strand > q.strand {
        return -order(strands, q, p, flat, eps);
    }
    let a = &strands[p.strand as usize].points;
    let b = &strands[q.strand as usize].points;
    let dir = piece::sign(p.to - p.from);
    let same = dir == piece::sign(q.to - q.from);
    let (pi, qi) = (p.index as usize, q.index as usize);
    let step = if same { 1 } else { -1 };
    let cursor = |points, next, step| Cursor { points, next, step };
    let on = parting(
        cursor(a, pi, 1),
        cursor(b, if same { qi } else { qi - 1 }, step),
        eps,
    );
    let back = -parting(
        cursor(a, pi - 1, -1),
        cursor(b, if same { qi - 1 } else { qi }, -step),
        eps,
    );
    // If they have to cross somewhere, or never part, any fixed side will do as long as it is the same all the way.
    let way = if on != 0 {
        on
    } else if back != 0 {
        back
    } else {
        1
    };
    way * if flat { dir as i32 } else { -(dir as i32) }
}
