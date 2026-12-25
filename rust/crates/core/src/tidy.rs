//! Tidies one level: works out where its boxes go, as changes to apply. Ported from `src/tidy.ts`.

use std::collections::{HashMap, HashSet};

use crate::kinds::kind_of;
use crate::layout::arrange_numbered;
use crate::model::{BoxId, BoxPatch, Diagram, EdgePatch, Op, UNIT};
use crate::util::clamp;

/// The new place of a box, and its new size if that is set too.
#[derive(Clone, Copy)]
struct Move {
    x: f64,
    y: f64,
    size: Option<(f64, f64)>,
}

/// The new places, in the order the boxes were first given one.
#[derive(Default)]
struct Moves {
    list: Vec<(BoxId, Move)>,
    at: HashMap<BoxId, usize>,
}

impl Moves {
    fn set(&mut self, n: BoxId, to: Move) {
        match self.at.get(&n) {
            Some(&i) => self.list[i].1 = to,
            None => {
                self.at.insert(n, self.list.len());
                self.list.push((n, to));
            }
        }
    }

    fn get(&self, n: BoxId) -> Move {
        self.list[self.at[&n]].1
    }
}

/// The changes that tidy the boxes `ns`, which are directly in the box `p`. With `partial` they are only some
/// of its boxes: they stay within the area they cover, keep their sizes, and notes are left alone. Fewer than
/// two boxes need nothing.
pub fn tidy_ops(d: &Diagram, p: BoxId, ns: &[BoxId], partial: bool) -> Vec<Op> {
    if ns.len() < 2 {
        return Vec::new();
    }
    let height = d[p].interior_h();
    let head = f64::min(70.0, height * 0.2);
    let mut moved = Moves::default();
    if !partial && ns.iter().all(|&n| kind_of(d[n].kind).row) {
        // Rows of a class or table: one column, in the order they have now, sharing the height.
        let mut list = ns.to_vec();
        list.sort_by(|&a, &b| {
            d[a].y
                .partial_cmp(&d[b].y)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let gap = 10.0;
        let total = list.iter().fold(0.0, |s, &n| s + d[n].h);
        let free = height - head - 34.0 - gap * (list.len() - 1) as f64;
        // Rows with no height at all give 0/0 when there is no room either. JavaScript keeps that.
        let k = if (free / total).is_nan() {
            f64::NAN
        } else {
            f64::min(free / total, 1.6)
        };
        let mut y = head + 14.0;
        for n in list {
            let h = d[n].h * k;
            let to = Move {
                x: 40.0,
                y,
                size: Some((920.0, h)),
            };
            moved.set(n, to);
            y += h + gap;
        }
    } else {
        let place: HashMap<BoxId, usize> = ns.iter().enumerate().map(|(i, &n)| (n, i)).collect();
        let links: Vec<(usize, usize)> = d
            .links_between_kids(p)
            .iter()
            .filter_map(|(a, b)| Some((*place.get(a)?, *place.get(b)?)))
            .collect();
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &n in ns {
            let b = &d[n];
            x0 = x0.min(b.x);
            y0 = y0.min(b.y);
            x1 = x1.max(b.x + b.w);
            y1 = y1.max(b.y + b.h);
        }
        let (ax, ay, aw, ah) = if partial {
            (x0, y0, x1 - x0, y1 - y0)
        } else {
            (
                40.0,
                head + 24.0,
                UNIT - 80.0,
                f64::max(height - head - 64.0, 40.0),
            )
        };
        let sizes: Vec<(f64, f64)> = ns.iter().map(|&n| (d[n].w, d[n].h)).collect();
        let numbers: Vec<Option<u32>> = ns.iter().map(|&n| whole_number(&d[n].id)).collect();
        let across = ns.iter().all(|&n| kind_of(d[n].kind).across);
        let plan = arrange_numbered(&sizes, &links, aw / f64::max(ah, 1.0), across, &numbers);
        // On the open canvas and in a selection, sizes stay as they are. Inside a box, everything has to fit.
        let open = p == d.root() || partial;
        let k = if open {
            1.0
        } else {
            f64::min(f64::min(aw / plan.w, ah / plan.h), 1.5)
        };
        let cx = if open { (x0 + x1) / 2.0 } else { ax + aw / 2.0 };
        let cy = if open { (y0 + y1) / 2.0 } else { ay + ah / 2.0 };
        for (i, &n) in ns.iter().enumerate() {
            let at = plan.at[i];
            let (w, h) = sizes[i];
            let to = Move {
                x: cx + (at.x - plan.w / 2.0) * k,
                y: cy + (at.y - plan.h / 2.0) * k,
                size: Some((w * k, h * k)),
            };
            moved.set(n, to);
        }
    }
    // Notes, text and drawings stay beside whichever box they were nearest.
    if !partial {
        for &id in d.kids(p) {
            let note = &d[id];
            if kind_of(note.kind).leaf.is_none() {
                continue;
            }
            let far = |n: BoxId| {
                let n = &d[n];
                hypot(
                    n.x + n.w / 2.0 - note.x - note.w / 2.0,
                    n.y + n.h / 2.0 - note.y - note.h / 2.0,
                )
            };
            let mut near = ns[0];
            for &n in &ns[1..] {
                if far(n) < far(near) {
                    near = n;
                }
            }
            let to = moved.get(near);
            let mut x = note.x + to.x - d[near].x;
            let mut y = note.y + to.y - d[near].y;
            if p != d.root() {
                x = clamp(x, 0.0, f64::max(0.0, UNIT - note.w));
                y = clamp(y, 0.0, f64::max(0.0, height - note.h));
            }
            moved.set(id, Move { x, y, size: None });
        }
    }

    let mut shifted = HashSet::new();
    let mut ops = Vec::new();
    for &(n, to) in &moved.list {
        let b = &d[n];
        let differs = |a: f64, b: f64| (a - b).abs() > 0.01;
        if !(differs(b.x, to.x)
            || differs(b.y, to.y)
            || to
                .size
                .is_some_and(|(w, h)| differs(b.w, w) || differs(b.h, h)))
        {
            continue;
        }
        let mut v = BoxPatch::new().x(to.x).y(to.y);
        if let Some((w, h)) = to.size {
            v = v.w(w).h(h);
        }
        ops.push(Op::set(b.id.clone(), v));
        shifted.insert(n);
    }
    // Points that lines were given made sense for the old places, so lines between boxes that moved find their
    // own way.
    for &e in d.edges_in(p) {
        let edge = &d[e];
        let Some((a, b)) = d.ends(e) else { continue };
        if edge.via.is_some()
            && d.shared(a, b) == p
            && [a, b]
                .iter()
                .any(|&n| d.child_toward(p, n).is_some_and(|c| shifted.contains(&c)))
        {
            ops.push(Op::eset(edge.id.clone(), EdgePatch::new().via(None)));
        }
    }
    ops
}

/// The number that an id is, if JavaScript would treat it as one when it is the key of an object.
fn whole_number(id: &str) -> Option<u32> {
    let digits = !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit());
    if !digits || (id.len() > 1 && id.starts_with('0')) {
        return None;
    }
    id.parse().ok().filter(|&n| n != u32::MAX)
}

/// `Math.hypot` as V8 works it out, which can differ from `f64::hypot` in the last bit and so settle a tie
/// the other way.
fn hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    let most = a.max(b);
    if most == 0.0 || most == f64::INFINITY {
        return most;
    }
    let (mut sum, mut lost) = (0.0f64, 0.0);
    for v in [a, b] {
        let n = v / most;
        let term = n * n - lost;
        let next = sum + term;
        lost = (next - sum) - term;
        sum = next;
    }
    sum.sqrt() * most
}
