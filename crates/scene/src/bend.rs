//! Steering the selected arrow: the dots on it, and the points that they stand for.

use std::sync::Arc;

use infinigram_core::model::{BoxId, Diagram, EdgeField, EdgeId, EdgePatch, Op};
use infinigram_draw::{Pt, pt};

use crate::layout::Layout;
use crate::view::View;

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

/// A guide line, from one point to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    /// Where it starts.
    pub from: Pt,
    /// Where it ends.
    pub to: Pt,
}

/// The change that gives an arrow these points to pass. With none, it finds its own way again.
///
/// # Panics
///
/// When the arrow is not in the diagram.
pub fn set_via(diagram: &Diagram, edge: EdgeId, via: Vec<Pt>) -> Op {
    let via: Option<Arc<[Pt]>> = (!via.is_empty()).then(|| via.into());
    Op::set_edge(
        Arc::clone(&diagram[edge].id),
        EdgePatch(vec![EdgeField::Via(via)]),
    )
}

/// The change that takes one point out, if the arrow has it.
pub fn remove_dot(diagram: &Diagram, edge: EdgeId, i: usize) -> Option<Op> {
    let via = diagram[edge].via.as_deref()?;
    let mut via = via.to_vec();
    if i < via.len() {
        via.remove(i);
    }
    Some(set_via(diagram, edge, via))
}

/// An arrow whose points should come along with boxes that are moved.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    /// Which arrow.
    pub edge: EdgeId,
    /// Its points before the move.
    pub via: Arc<[Pt]>,
    /// Pixels per unit where they are.
    pub scale: f64,
}

/// Points moved by a distance on screen.
#[must_use]
pub fn shifted(via: &[Pt], dx: f64, dy: f64, k: f64) -> Vec<Pt> {
    via.iter().map(|p| pt(p.x + dx / k, p.y + dy / k)).collect()
}

impl View {
    /// The points an arrow has to pass, on screen.
    pub fn via_of(&self, diagram: &Diagram, edge: EdgeId) -> Vec<Pt> {
        let Some(top) = diagram.edge_top(edge) else {
            return Vec::new();
        };
        let space = self.space(diagram, top);
        diagram[edge].via.as_deref().map_or_else(Vec::new, |via| {
            via.iter()
                .map(|p| pt(space.x + p.x * space.scale, space.y + p.y * space.scale))
                .collect()
        })
    }

    /// A place on screen, in the units that the arrow's points are in.
    pub fn to_units(&self, diagram: &Diagram, edge: EdgeId, at: Pt) -> Pt {
        let top = diagram.edge_top(edge).unwrap_or_else(|| diagram.root());
        let space = self.space(diagram, top);
        pt(
            tidy_number((at.x - space.x) / space.scale),
            tidy_number((at.y - space.y) / space.scale),
        )
    }

    /// Every dot of an arrow, as it was last drawn.
    #[expect(
        clippy::manual_midpoint,
        reason = "the recorded numbers are these, to the last bit"
    )]
    pub fn dots(&self, diagram: &Diagram, layout: &Layout, edge: EdgeId) -> Vec<Dot> {
        let Some(path) = layout.path(edge) else {
            return Vec::new();
        };
        let (pts, spot) = (path.points, path.spot.map(|s| s.rect));
        let via = self.via_of(diagram, edge);
        let mut found: Vec<Dot> = Vec::new();
        let mut along = 0.0;
        let places: Vec<f64> = via
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let near = nearest(pts, v, along);
                along = near.along;
                // Lines side by side are drawn a little beside their points, and the dot belongs on the line.
                found.push(Dot {
                    at: if near.off < 40.0 { near.at } else { v },
                    i,
                    solid: true,
                });
                near.along
            })
            .collect();
        let mut sum = 0.0;
        for w in pts.windows(2) {
            let (p, end_of) = (w[0], w[1]);
            let level = (p.x - end_of.x).abs() > (p.y - end_of.y).abs();
            // Along the piece, and across it.
            let split = |v: Pt| if level { (v.x, v.y) } else { (v.y, v.x) };
            let ((pa, pc), (qa, _)) = (split(p), split(end_of));
            let end = if level { self.w } else { self.h };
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
            if b - a > 36.0 && found.iter().all(|dot| distance(dot.at, at) > 26.0) {
                found.push(Dot {
                    at,
                    i: places.iter().filter(|&&v| v < here).count(),
                    solid: false,
                });
            }
            sum += distance(p, end_of);
        }
        found
    }

    /// What a press on the selected arrow takes hold of: one of its dots, or the line itself.
    pub fn grab(
        &self,
        diagram: &Diagram,
        layout: &Layout,
        edge: EdgeId,
        x: f64,
        y: f64,
        near: f64,
    ) -> Option<Dot> {
        let p = pt(x, y);
        let distance_to = |dot: &Dot| distance(dot.at, p);
        let mut hits: Vec<Dot> = self
            .dots(diagram, layout, edge)
            .into_iter()
            .filter(|dot| distance_to(dot) < near)
            .collect();
        hits.sort_by(|a, b| {
            b.solid
                .cmp(&a.solid)
                .then(distance_to(a).total_cmp(&distance_to(b)))
        });
        if let Some(&first) = hits.first() {
            return Some(first);
        }
        let path = layout.path(edge)?;
        let on_line = nearest(path.points, p, 0.0);
        if on_line.off > 7.0 {
            return None;
        }
        let mut along = 0.0;
        let i = self
            .via_of(diagram, edge)
            .into_iter()
            .filter(|&v| {
                along = nearest(path.points, v, along).along;
                along < on_line.along
            })
            .count();
        Some(Dot {
            at: on_line.at,
            i,
            solid: false,
        })
    }

    /// Lines a dragged point up with the points or boxes before and after it, so that the line stays straight there.
    pub fn straighten(
        &self,
        diagram: &Diagram,
        layout: &Layout,
        edge: EdgeId,
        i: usize,
        from: Pt,
    ) -> (Pt, Vec<Guide>) {
        let pts = layout.path(edge).map_or(&[][..], |p| p.points);
        let via = self.via_of(diagram, edge);
        let (x, y) = (from.x, from.y);
        let mut guides: [Option<Guide>; 2] = [None, None];
        let (mut best_x, mut best_y) = (6.0, 6.0);
        let mut at = from;
        let before = i
            .checked_sub(1)
            .and_then(|j| via.get(j))
            .or_else(|| pts.first())
            .copied();
        let after = via.get(i + 1).or_else(|| pts.last()).copied();
        for p in [before, after].into_iter().flatten() {
            if (p.x - x).abs() < best_x {
                best_x = (p.x - x).abs();
                at.x = p.x;
                guides[0] = Some(Guide {
                    from: p,
                    to: pt(p.x, y),
                });
            }
            if (p.y - y).abs() < best_y {
                best_y = (p.y - y).abs();
                at.y = p.y;
                guides[1] = Some(Guide {
                    from: p,
                    to: pt(x, p.y),
                });
            }
        }
        (at, guides.into_iter().flatten().collect())
    }

    /// Arrows whose points should come along when these boxes move together: both ends are in the boxes, the points are
    /// not.
    pub fn carried(&self, diagram: &Diagram, ids: &[BoxId]) -> Vec<Carried> {
        let holds = |end: BoxId| ids.iter().any(|&id| diagram.inside(end, id));
        diagram
            .edges()
            .iter()
            .filter_map(|&edge| {
                let via = diagram[edge].via.clone()?;
                let (a, b) = diagram.ends(edge)?;
                let top = diagram.shared(a, b);
                (holds(a) && holds(b) && !holds(top)).then(|| Carried {
                    edge,
                    via,
                    scale: self.space(diagram, top).scale,
                })
            })
            .collect()
    }
}
