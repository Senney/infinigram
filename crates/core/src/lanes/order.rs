//! Which of two pieces on the same line goes first, so that their arrows cross as little as they can.

use super::Strand;
use super::piece::{self, Piece};
use infinigram_draw::Pt;

/// Follows two paths that run together until they part. Returns 1 or -1 for the side of `q` that `p` has to be on so
/// they do not cross there, seen in the direction of travel, or 0 if they never part. `i` and `j` are the points they
/// are heading for, and `di` and `dj` are 1 or -1 for the way along each path.
fn parting(p: &[Pt], mut i: isize, di: isize, q: &[Pt], mut j: isize, dj: isize, eps: f64) -> i32 {
    /// Which way a path turns at a point: 1, -1, or 0 at its end.
    fn turn(t: &[Pt], k: isize, d: isize) -> i32 {
        let Some(&c) = t.get((k + d) as usize) else {
            return 0;
        };
        let (a, b) = (t[(k - d) as usize], t[k as usize]);
        piece::sign((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)) as i32
    }
    // An index before the start is turned into one far past the end.
    while let (Some(&b), Some(&other)) = (p.get(i as usize), q.get(j as usize)) {
        let a = p[(i - di) as usize];
        let ahead = if (b.x - a.x).abs() > (b.y - a.y).abs() {
            (b.x - other.x) * piece::sign(b.x - a.x)
        } else {
            (b.y - other.y) * piece::sign(b.y - a.y)
        };
        let (tp, tq) = (turn(p, i, di), turn(q, j, dj));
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
        i += di;
        j += dj;
    }
    0
}

/// Negative when `p` should come before `q` (above it, or left of it) where both lie on the same line.
pub(super) fn order(strands: &[Strand], p: &Piece, q: &Piece, flat: bool, eps: f64) -> i32 {
    if p.s > q.s {
        return -order(strands, q, p, flat, eps);
    }
    let a = &strands[p.s as usize].pts;
    let b = &strands[q.s as usize].pts;
    let dir = piece::sign(p.to - p.from);
    let same = dir == piece::sign(q.to - q.from);
    let (pi, qi) = (p.i as isize, q.i as isize);
    let step = if same { 1 } else { -1 };
    let on = parting(a, pi, 1, b, if same { qi } else { qi - 1 }, step, eps);
    let back = -parting(a, pi - 1, -1, b, if same { qi - 1 } else { qi }, -step, eps);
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
