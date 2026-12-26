//! Tidies one level: works out where its boxes go, as changes to apply.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::layout::{Direction, Link};
use crate::model::{BoxId, BoxPatch, Diagram, EdgePatch, Op, UNIT};
use crate::{layout, util};
use infinigram_draw::Size;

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
    fn set(&mut self, box_id: BoxId, to: Move) {
        if let Some(&i) = self.at.get(&box_id) {
            self.list[i].1 = to;
        } else {
            self.at.insert(box_id, self.list.len());
            self.list.push((box_id, to));
        }
    }

    fn get(&self, box_id: BoxId) -> Move {
        self.list[self.at[&box_id]].1
    }
}

/// What of a level is tidied.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// All the boxes on it, apart from notes, text and drawings.
    Level,
    /// The ones that are selected.
    Selection,
}

/// The changes that tidy the boxes `boxes`, which are directly in the box `parent`. With [`Scope::Selection`] they are only some
/// of its boxes: they stay within the area they cover, keep their sizes, and notes are left alone. Fewer than
/// two boxes need nothing.
#[expect(
    clippy::manual_midpoint,
    reason = "midpoint rounds differently at the ends of the range"
)]
pub fn tidy_ops(diagram: &Diagram, parent: BoxId, boxes: &[BoxId], scope: Scope) -> Vec<Op> {
    let partial = scope == Scope::Selection;
    if boxes.len() < 2 {
        return Vec::new();
    }
    let height = diagram[parent].interior_h();
    let head = f64::min(70.0, height * 0.2);
    let mut moved = Moves::default();
    if !partial
        && boxes
            .iter()
            .all(|&box_id| diagram[box_id].kind.definition().row)
    {
        // Rows of a class or table: one column, in the order they have now, sharing the height.
        let mut list = boxes.to_vec();
        list.sort_by(|&a, &b| {
            diagram[a]
                .y
                .partial_cmp(&diagram[b].y)
                .unwrap_or(Ordering::Equal)
        });
        let gap = 10.0;
        let total = list.iter().fold(0.0, |s, &box_id| s + diagram[box_id].h);
        let free = height - head - 34.0 - gap * (list.len() - 1) as f64;
        // Rows with no height at all give 0/0 when there is no room either. JavaScript keeps that.
        let scale = if (free / total).is_nan() {
            f64::NAN
        } else {
            f64::min(free / total, 1.6)
        };
        let mut y = head + 14.0;
        for box_id in list {
            let h = diagram[box_id].h * scale;
            let to = Move {
                x: 40.0,
                y,
                size: Some((920.0, h)),
            };
            moved.set(box_id, to);
            y += h + gap;
        }
    } else {
        let place: HashMap<BoxId, usize> = boxes
            .iter()
            .enumerate()
            .map(|(i, &box_id)| (box_id, i))
            .collect();
        let links: Vec<Link> = diagram
            .links_between_kids(parent)
            .iter()
            .filter_map(|(a, b)| {
                Some(Link {
                    from: *place.get(a)?,
                    to: *place.get(b)?,
                })
            })
            .collect();
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &box_id in boxes {
            let node = &diagram[box_id];
            x0 = x0.min(node.x);
            y0 = y0.min(node.y);
            x1 = x1.max(node.x + node.w);
            y1 = y1.max(node.y + node.h);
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
        let sizes: Vec<Size> = boxes
            .iter()
            .map(|&box_id| Size {
                w: diagram[box_id].w,
                h: diagram[box_id].h,
            })
            .collect();
        let numbers: Vec<Option<u32>> = boxes
            .iter()
            .map(|&box_id| whole_number(&diagram[box_id].id))
            .collect();
        let across = boxes
            .iter()
            .all(|&box_id| diagram[box_id].kind.definition().across);
        let plan = layout::arrange_numbered(
            &sizes,
            &links,
            aw / f64::max(ah, 1.0),
            if across {
                Direction::Across
            } else {
                Direction::ByShape
            },
            &numbers,
        );
        // On the open canvas and in a selection, sizes stay as they are. Inside a box, everything has to fit.
        let open = parent == diagram.root() || partial;
        let scale = if open {
            1.0
        } else {
            f64::min(f64::min(aw / plan.w, ah / plan.h), 1.5)
        };
        let cx = if open { (x0 + x1) / 2.0 } else { ax + aw / 2.0 };
        let cy = if open { (y0 + y1) / 2.0 } else { ay + ah / 2.0 };
        for (i, &box_id) in boxes.iter().enumerate() {
            let at = plan.at[i];
            let Size { w, h } = sizes[i];
            let to = Move {
                x: cx + (at.x - plan.w / 2.0) * scale,
                y: cy + (at.y - plan.h / 2.0) * scale,
                size: Some((w * scale, h * scale)),
            };
            moved.set(box_id, to);
        }
    }
    // Notes, text and drawings stay beside whichever box they were nearest.
    if !partial {
        for &id in diagram.kids(parent) {
            let note = &diagram[id];
            if note.kind.definition().leaf.is_none() {
                continue;
            }
            let far = |box_id: BoxId| {
                let other = &diagram[box_id];
                hypot(
                    other.x + other.w / 2.0 - note.x - note.w / 2.0,
                    other.y + other.h / 2.0 - note.y - note.h / 2.0,
                )
            };
            let mut near = boxes[0];
            for &box_id in &boxes[1..] {
                if far(box_id) < far(near) {
                    near = box_id;
                }
            }
            let to = moved.get(near);
            let mut x = note.x + to.x - diagram[near].x;
            let mut y = note.y + to.y - diagram[near].y;
            if parent != diagram.root() {
                x = util::clamp(x, 0.0, f64::max(0.0, UNIT - note.w));
                y = util::clamp(y, 0.0, f64::max(0.0, height - note.h));
            }
            moved.set(id, Move { x, y, size: None });
        }
    }

    let mut shifted = HashSet::new();
    let mut ops = Vec::new();
    for &(box_id, to) in &moved.list {
        let node = &diagram[box_id];
        let differs = |a: f64, b: f64| (a - b).abs() > 0.01;
        if !(differs(node.x, to.x)
            || differs(node.y, to.y)
            || to
                .size
                .is_some_and(|(w, h)| differs(node.w, w) || differs(node.h, h)))
        {
            continue;
        }
        let mut patch = BoxPatch::new().x(to.x).y(to.y);
        if let Some((w, h)) = to.size {
            patch = patch.w(w).h(h);
        }
        ops.push(Op::set(Arc::clone(&node.id), patch));
        shifted.insert(box_id);
    }
    // Points that lines were given made sense for the old places, so lines between boxes that moved find their
    // own way.
    for &edge_id in diagram.edges_in(parent) {
        let edge = &diagram[edge_id];
        let Some((a, b)) = diagram.ends(edge_id) else {
            continue;
        };
        if edge.via.is_some()
            && diagram.shared(a, b) == parent
            && [a, b].iter().any(|&box_id| {
                diagram
                    .child_toward(parent, box_id)
                    .is_some_and(|c| shifted.contains(&c))
            })
        {
            ops.push(Op::set_edge(
                Arc::clone(&edge.id),
                EdgePatch::new().via(None),
            ));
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
