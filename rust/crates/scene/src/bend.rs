//! Steering the selected arrow: the dots on it, and the points that they stand for. Ported from `src/bend.ts`.

use std::sync::Arc;

use infinigram_core::model::{BoxId, Diagram, EdgeField, EdgeId, EdgePatch, Op};
use infinigram_draw::{Pt, pt};

use crate::camera::View;
use crate::layout::Layout;

/// A dot on an arrow. A solid one is a point the line has to pass. A hollow one is a good place to pull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    /// Where it is on screen.
    pub at: Pt,
    /// Which of the arrow's points it is, or where in the list a new one goes.
    pub i: usize,
    /// Whether it is one of the points.
    pub solid: bool,
}

/// `+v.toFixed(3)`.
fn tidy_number(v: f64) -> f64 {
    let eighths = v * 16.0;
    if eighths == eighths.trunc() && (eighths as i64) % 2 != 0 {
        return ((v.abs() * 1000.0 + 0.5).floor() / 1000.0).copysign(v);
    }
    format!("{v:.3}").parse().unwrap_or(v)
}

/// The points an arrow has to pass, on screen.
pub fn via_of(view: &View, d: &Diagram, e: EdgeId) -> Vec<Pt> {
    let Some(top) = d.edge_top(e) else {
        return Vec::new();
    };
    let s = view.space(d, top);
    d[e].via.as_deref().map_or_else(Vec::new, |via| {
        via.iter()
            .map(|&[x, y]| pt(s.x + x * s.k, s.y + y * s.k))
            .collect()
    })
}

/// A place on screen, in the units that the arrow's points are in.
pub fn to_units(view: &View, d: &Diagram, e: EdgeId, at: Pt) -> [f64; 2] {
    let top = d.edge_top(e).unwrap_or(d.root());
    let s = view.space(d, top);
    [
        tidy_number((at.x - s.x) / s.k),
        tidy_number((at.y - s.y) / s.k),
    ]
}

/// The nearest place on a path, no earlier than a distance along it.
struct Near {
    at: Pt,
    along: f64,
    off: f64,
}

fn nearest(pts: &[Pt], p: Pt, after: f64) -> Near {
    let mut best = Near {
        at: pts[0],
        along: after,
        off: f64::INFINITY,
    };
    let mut sum = 0.0;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        if len != 0.0 && sum + len >= after {
            let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / (len * len))
                .max((after - sum) / len)
                .clamp(0.0, 1.0);
            let at = pt(a.x + t * dx, a.y + t * dy);
            let off = (at.x - p.x).hypot(at.y - p.y);
            if off < best.off - 0.01 {
                best = Near {
                    at,
                    along: sum + t * len,
                    off,
                };
            }
        }
        sum += len;
    }
    best
}

fn distance(a: Pt, b: Pt) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Every dot of an arrow, as it was last drawn.
pub fn dots(view: &View, d: &Diagram, layout: &Layout, e: EdgeId) -> Vec<Dot> {
    let Some(path) = layout.path(e) else {
        return Vec::new();
    };
    let (pts, spot) = (path.pts, path.spot.map(|s| s.rect));
    let via = via_of(view, d, e);
    let mut out: Vec<Dot> = Vec::new();
    let mut along = 0.0;
    let places: Vec<f64> = via
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let n = nearest(pts, v, along);
            along = n.along;
            // Lines side by side are drawn a little beside their points, and the dot belongs on the line.
            out.push(Dot {
                at: if n.off < 40.0 { n.at } else { v },
                i,
                solid: true,
            });
            n.along
        })
        .collect();
    let mut sum = 0.0;
    for w in pts.windows(2) {
        let (p, q) = (w[0], w[1]);
        let level = (p.x - q.x).abs() > (p.y - q.y).abs();
        // Along the piece, and across it.
        let split = |v: Pt| if level { (v.x, v.y) } else { (v.y, v.x) };
        let ((pa, pc), (qa, _)) = (split(p), split(q));
        let end = if level { view.w } else { view.h };
        let mut a = pa.min(qa).max(0.0);
        let mut b = pa.max(qa).min(end);
        if let Some(s) = spot {
            let (cross, size) = if level { (s.y, s.h) } else { (s.x, s.w) };
            if pc > cross - 12.0 && pc < cross + size + 12.0 {
                // Beside the label, on the side with more room.
                let (from, to) = if level {
                    (s.x, s.x + s.w)
                } else {
                    (s.y, s.y + s.h)
                };
                if from < b && to > a {
                    if from - a > b - to {
                        b = from;
                    } else {
                        a = to;
                    }
                }
            }
        }
        let m = (a + b) / 2.0;
        let at = if level { pt(m, p.y) } else { pt(p.x, m) };
        let here = sum + (m - pa).abs();
        if b - a > 36.0 && out.iter().all(|o| distance(o.at, at) > 26.0) {
            out.push(Dot {
                at,
                i: places.iter().filter(|&&v| v < here).count(),
                solid: false,
            });
        }
        sum += distance(p, q);
    }
    out
}

/// What a press on the selected arrow takes hold of: one of its dots, or the line itself.
pub fn grab(
    view: &View,
    d: &Diagram,
    layout: &Layout,
    e: EdgeId,
    x: f64,
    y: f64,
    near: f64,
) -> Option<Dot> {
    let p = pt(x, y);
    let far = |o: &Dot| distance(o.at, p);
    let mut hits: Vec<Dot> = dots(view, d, layout, e)
        .into_iter()
        .filter(|o| far(o) < near)
        .collect();
    hits.sort_by(|a, b| b.solid.cmp(&a.solid).then(far(a).total_cmp(&far(b))));
    if let Some(&first) = hits.first() {
        return Some(first);
    }
    let path = layout.path(e)?;
    let on = nearest(path.pts, p, 0.0);
    if on.off > 7.0 {
        return None;
    }
    let mut along = 0.0;
    let i = via_of(view, d, e)
        .into_iter()
        .filter(|&v| {
            along = nearest(path.pts, v, along).along;
            along < on.along
        })
        .count();
    Some(Dot {
        at: on.at,
        i,
        solid: false,
    })
}

/// A guide line, from one point to another: `[x1, y1, x2, y2]`.
pub type Guide = [f64; 4];

/// Lines a dragged point up with the points or boxes before and after it, so that the line stays straight there.
pub fn straighten(
    view: &View,
    d: &Diagram,
    layout: &Layout,
    e: EdgeId,
    i: usize,
    from: Pt,
) -> (Pt, Vec<Guide>) {
    let pts = layout.path(e).map_or(&[][..], |p| p.pts);
    let via = via_of(view, d, e);
    let (x, y) = (from.x, from.y);
    let mut guides: [Option<Guide>; 2] = [None, None];
    let (mut bx, mut by) = (6.0, 6.0);
    let mut at = from;
    let before = i
        .checked_sub(1)
        .and_then(|j| via.get(j))
        .or(pts.first())
        .copied();
    let after = via.get(i + 1).or(pts.last()).copied();
    for p in [before, after].into_iter().flatten() {
        if (p.x - x).abs() < bx {
            bx = (p.x - x).abs();
            at.x = p.x;
            guides[0] = Some([p.x, p.y, p.x, y]);
        }
        if (p.y - y).abs() < by {
            by = (p.y - y).abs();
            at.y = p.y;
            guides[1] = Some([p.x, p.y, x, p.y]);
        }
    }
    (at, guides.into_iter().flatten().collect())
}

/// The change that gives an arrow these points to pass. With none, it finds its own way again.
pub fn set_via(d: &Diagram, e: EdgeId, via: Vec<[f64; 2]>) -> Op {
    let via: Option<Arc<[[f64; 2]]>> = (!via.is_empty()).then(|| via.into());
    Op::eset(d[e].id.clone(), EdgePatch(vec![EdgeField::Via(via)]))
}

/// The change that takes one point out, if the arrow has it.
pub fn remove_dot(d: &Diagram, e: EdgeId, i: usize) -> Option<Op> {
    let via = d[e].via.as_deref()?;
    let mut via = via.to_vec();
    if i < via.len() {
        via.remove(i);
    }
    Some(set_via(d, e, via))
}

/// An arrow whose points should come along with boxes that are moved.
#[derive(Clone, Debug)]
pub struct Carried {
    /// Which arrow.
    pub e: EdgeId,
    /// Its points before the move.
    pub via: Arc<[[f64; 2]]>,
    /// Pixels per unit where they are.
    pub k: f64,
}

/// Arrows whose points should come along when these boxes move together: both ends are in the boxes, the points are
/// not.
pub fn carried(view: &View, d: &Diagram, ns: &[BoxId]) -> Vec<Carried> {
    let holds = |end: BoxId| ns.iter().any(|&n| d.inside(end, n));
    d.edges()
        .iter()
        .filter_map(|&e| {
            let via = d[e].via.clone()?;
            let (a, b) = d.ends(e)?;
            let top = d.shared(a, b);
            (holds(a) && holds(b) && !holds(top)).then(|| Carried {
                e,
                via,
                k: view.space(d, top).k,
            })
        })
        .collect()
}

/// Points moved by a distance on screen.
pub fn shifted(via: &[[f64; 2]], dx: f64, dy: f64, k: f64) -> Vec<[f64; 2]> {
    via.iter().map(|&[x, y]| [x + dx / k, y + dy / k]).collect()
}
