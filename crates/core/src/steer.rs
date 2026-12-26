//! Takes an arrow through the points it has to pass, with level and upright pieces only.

use crate::model::{BoxId, Diagram, EdgeId, UNIT};
use crate::routes::{Anchor, Path, Walls};
use crate::{kinds, routes, shapes};
use infinigram_draw::{Pt, Rect, pt, rect};
use smallvec::SmallVec;

fn inside(r: Rect, p: Pt) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}

/// The ways from a box to a point: at most four for leaving sideways and four for up or down.
type Leaves = SmallVec<[Path; 8]>;

/// Ways from a box to a point: straight, with one corner, and with a short stub first.
fn leave(a: &Anchor, p: Pt, gap: f64) -> Leaves {
    let r = a.rect;
    let mut out = Leaves::new();
    let ways: &[bool] = if a.flat { &[true] } else { &[true, false] };
    for &flat in ways {
        // Worked out for leaving sideways. Leaving up or down is the same with x and y swapped.
        let turn = |x: f64, y: f64| if flat { pt(x, y) } else { pt(y, x) };
        let (x, y) = if flat { (p.x, p.y) } else { (p.y, p.x) };
        let (lo, size, side, long) = if flat {
            (r.x, r.w, r.y, r.h)
        } else {
            (r.y, r.h, r.x, r.w)
        };
        let hi = lo + size;
        let mid = side + long / 2.0;
        let edge = long * if a.mid { 0.2 } else { 0.1 };
        let from = if x > hi { hi } else { lo };
        if (x < lo || x > hi) && y >= side + edge && y <= side + long - edge {
            out.push(Path::from_slice(&[turn(from, y), p]));
        }
        if x <= lo - gap / 2.0 || x >= hi + gap / 2.0 {
            out.push(Path::from_slice(&[turn(from, mid), turn(x, mid), p]));
        }
        for (at, stub) in [(lo, lo - gap), (hi, hi + gap)] {
            out.push(Path::from_buf([
                turn(at, mid),
                turn(stub, mid),
                turn(stub, y),
                p,
            ]));
        }
    }
    out
}

const NONE: u32 = u32::MAX;

/// The way a piece runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Heading {
    Right,
    Down,
    Left,
    Up,
}

impl Heading {
    fn is_flat(self) -> bool {
        matches!(self, Self::Right | Self::Left)
    }
}

/// A path as far as it has got.
#[derive(Clone, Copy)]
struct Partial {
    /// Its last point, by place in `Walk::points`.
    end: u32,
    cost: f64,
    /// The way it is heading. `None` when nowhere yet.
    heading: Option<Heading>,
}

/// A point of a path.
#[derive(Clone, Copy)]
struct Node {
    at: Pt,
    /// The place of the point before it.
    before: u32,
}

/// What all ways share.
struct Walk<'walls> {
    /// The points of all ways.
    points: SmallVec<[Node; 64]>,
    walls: &'walls Walls,
    skip: [Option<usize>; 2],
    ends: [Rect; 2],
    tiny: f64,
    bend: f64,
}

impl Walk<'_> {
    fn last(&self, w: Partial) -> Pt {
        self.points[w.end as usize].at
    }

    /// How many boxes a piece runs through, those at its ends included.
    fn through(&self, piece: [Pt; 2]) -> usize {
        self.walls.count(&piece, self.skip, |_| true).unwrap_or(0)
            + routes::crossings(&piece, &self.ends)
    }

    fn walk(&mut self, mut way: Partial, pts: impl IntoIterator<Item = Pt>) -> Partial {
        for to in pts {
            if way.end == NONE {
                way.end = self.points.len() as u32;
                self.points.push(Node {
                    at: to,
                    before: NONE,
                });
                continue;
            }
            let p = self.last(way);
            let (dx, dy) = (to.x - p.x, to.y - p.y);
            if dx.abs() <= self.tiny && dy.abs() <= self.tiny {
                continue;
            }
            let flat = dx.abs() > dy.abs();
            let now = if flat {
                if dx > 0.0 {
                    Heading::Right
                } else {
                    Heading::Left
                }
            } else if dy > 0.0 {
                Heading::Down
            } else {
                Heading::Up
            };
            let q = if flat { pt(to.x, p.y) } else { pt(p.x, to.y) };
            way.cost += dx.abs() + dy.abs() + self.through([p, q]) as f64 * self.bend * 1e3;
            if let Some(was) = way.heading.filter(|&was| was != now) {
                // Doubling back hides a piece.
                way.cost += if was.is_flat() == now.is_flat() {
                    self.bend * 100.0
                } else {
                    self.bend
                };
            }
            way.heading = Some(now);
            self.points.push(Node {
                at: q,
                before: way.end,
            });
            way.end = self.points.len() as u32 - 1;
        }
        way
    }
}

/// Only the best way to be heading in each direction can be part of the best path. Earlier ones win ties.
#[derive(Default)]
struct Best([Option<Partial>; 5]);

impl Best {
    fn add(&mut self, w: Partial) {
        // One slot for each heading, in their order, and the last for none.
        let slot = &mut self.0[w.heading.map_or(4, |heading| heading as usize)];
        if slot.is_none_or(|a| w.cost < a.cost) {
            *slot = Some(w);
        }
    }
}

fn flat_at(p: Pt, q: Pt) -> bool {
    (p.x - q.x).abs() >= (p.y - q.y).abs()
}

/// The path through the points, in order. Where it needs a corner between two of them, it takes the one that runs
/// through the fewest boxes, and then the one that gives the fewest bends. Points inside the box at either end are left
/// out. `None` when no points remain. `skip` is as for `route`.
pub fn steer(
    a: &Anchor,
    b: &Anchor,
    via: &[Pt],
    walls: &Walls,
    skip: [Option<usize>; 2],
    gap: f64,
) -> Option<Path> {
    let (mut i, mut j) = (0, via.len());
    while i < j && inside(a.rect, via[i]) {
        i += 1;
    }
    while j > i && inside(b.rect, via[j - 1]) {
        j -= 1;
    }
    let stops = &via[i..j];
    let (&first, &last) = (stops.first()?, stops.last()?);
    let bend = gap * 1e3;
    let mut walk = Walk {
        points: SmallVec::new(),
        walls,
        skip,
        ends: [a.rect, b.rect],
        tiny: gap * 1e-6,
        bend,
    };
    // When it makes no other difference, it leaves and arrives the way it would by itself.
    let plain = routes::direct(a, b);
    let taste = |pts: &[Pt], end: Option<(Pt, Pt)>| match end {
        Some((p, q)) if flat_at(pts[0], pts[1]) != flat_at(p, q) => bend * 0.4,
        _ => 0.0,
    };
    let start = plain.as_ref().map(|p| (p[0], p[1]));
    let mut ways = Best::default();
    for pts in leave(a, first, gap) {
        let way = Partial {
            end: NONE,
            cost: taste(&pts, start),
            heading: None,
        };
        ways.add(walk.walk(way, pts.iter().copied()));
    }
    for &q in &stops[1..] {
        let mut next = Best::default();
        for w in ways.0.into_iter().flatten() {
            let p = walk.last(w);
            next.add(walk.walk(w, [pt(q.x, p.y), q]));
            next.add(walk.walk(w, [pt(p.x, q.y), q]));
        }
        ways = next;
    }
    let ends = leave(b, last, gap);
    let arrive = plain.as_ref().map(|p| (p[p.len() - 1], p[p.len() - 2]));
    let mut best: Option<Partial> = None;
    for mut w in ways.0.into_iter().flatten() {
        let so_far = w.cost;
        for pts in &ends {
            w.cost = so_far + taste(pts, arrive);
            let done = walk.walk(w, pts.iter().rev().skip(1).copied());
            if best.is_none_or(|a| done.cost < a.cost) {
                best = Some(done);
            }
        }
    }
    let mut pts: SmallVec<[Pt; 16]> = SmallVec::new();
    let mut at = best?.end;
    while at != NONE {
        let Node { at: p, before } = walk.points[at as usize];
        pts.push(p);
        at = before;
    }
    // Pieces have to take turns between level and upright, so points along a straight piece go.
    let mut out = Path::new();
    for &p in pts.iter().rev() {
        let flat = |a: Pt, b: Pt| a.y == b.y;
        while out.len() > 1
            && flat(out[out.len() - 2], out[out.len() - 1]) == flat(out[out.len() - 1], p)
        {
            out.pop();
        }
        if out.last() == Some(&p) {
            continue;
        }
        out.push(p);
    }
    from_outside(&mut out, a.rect);
    out.reverse();
    from_outside(&mut out, b.rect);
    out.reverse();
    (out.len() > 1).then_some(out)
}

/// Lets a path start where it leaves the box, if it turned back and runs through it first.
fn from_outside(pts: &mut Path, r: Rect) {
    let across = |p: Pt| p.x > r.x && p.x < r.right();
    let down = |p: Pt| p.y > r.y && p.y < r.bottom();
    let [p, q, ..] = pts[..] else {
        return;
    };
    if p.y == q.y && down(p) {
        if p.x < r.right() && q.x >= r.right() {
            pts[0].x = r.right();
        } else if p.x > r.x && q.x <= r.x {
            pts[0].x = r.x;
        }
    } else if p.x == q.x && across(p) {
        if p.y < r.bottom() && q.y >= r.bottom() {
            pts[0].y = r.bottom();
        } else if p.y > r.y && q.y <= r.y {
            pts[0].y = r.y;
        }
    }
}

/// The boxes that an arrow passes behind, seen from the box that holds both its ends, with everything closed.
pub fn behind(diagram: &Diagram, edge_id: EdgeId) -> Vec<BoxId> {
    let (Some((a, b)), Some(edge)) = (diagram.ends(edge_id), diagram.edge(edge_id)) else {
        return Vec::new();
    };
    let top = diagram.shared(a, b);
    // There is none when an end is the box that holds the other.
    let (Some(p), Some(q)) = (diagram.child_toward(top, a), diagram.child_toward(top, b)) else {
        return Vec::new();
    };
    let others: Vec<BoxId> = diagram
        .kids(top)
        .iter()
        .copied()
        .filter(|&kid| kid != p && kid != q && kinds::is_solid(diagram[kid].kind))
        .collect();
    let gap = UNIT * 0.026;
    let area = |id: BoxId| rect(diagram[id].x, diagram[id].y, diagram[id].w, diagram[id].h);
    let anchor = |id: BoxId| Anchor {
        rect: area(id),
        mid: shapes::shape_of(diagram[id].shape).mid,
        shape: None,
        flat: kinds::is_row(diagram[id].kind),
    };
    let rects: Vec<Rect> = others.iter().map(|&kid| area(kid)).collect();
    let walls = Walls::new(&rects);
    let via: Vec<Pt> = edge
        .via
        .as_deref()
        .map_or_else(Vec::new, |v| v.iter().map(|&[x, y]| pt(x, y)).collect());
    let none = [None, None];
    let (from, to) = (anchor(p), anchor(q));
    let pts = steer(&from, &to, &via, &walls, none, gap)
        .or_else(|| routes::route(&from, &to, &walls, none, gap, None));
    let Some(pts) = pts else {
        return Vec::new();
    };
    others
        .iter()
        .zip(&rects)
        .filter(|&(_, &r)| routes::crossings(&pts, &[r]) > 0)
        .map(|(&kid, _)| kid)
        .collect()
}
