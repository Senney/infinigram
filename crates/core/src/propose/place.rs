//! Works out where new boxes go.

use std::collections::{HashMap, HashSet};

use super::Mark;
use super::refusal::Refusal;
use super::work::{Loose, Newcomer, Work};
use crate::model::{BoxId, BoxPatch, Diagram, Op, UNIT};
use crate::{ask, convert, kinds, tidy, util};
use infinigram_draw::{Rect, rect};

impl Work<'_> {
    /// Works out where the new boxes go.
    pub(super) fn place_boxes(&mut self) -> Result<(), Refusal> {
        // A new table or class is as tall as its rows need.
        for n in self.d.by_age() {
            let node = &self.d[n];
            if self.marks.get(&node.id) == Some(Mark::Add) && kinds::kind_of(node.kind).list {
                let kids = node.kids();
                let rows = kids
                    .iter()
                    .filter(|&&k| kinds::is_row(self.d[k].kind))
                    .count();
                if rows > 0 && rows == kids.len() {
                    let h = (node.w * f64::max(108.0 + 72.0 * rows as f64, 300.0)) / UNIT;
                    let id = node.id.clone();
                    self.run(vec![Op::set(id, BoxPatch::new().h(h))])?;
                }
            }
        }
        for Loose { home: p, newcomers } in std::mem::take(&mut self.loose) {
            if self.tidied.has.contains(&p) {
                continue;
            }
            let solid: Vec<BoxId> = self
                .d
                .kids(p)
                .iter()
                .copied()
                .filter(|&k| !kinds::is_leaf(self.d[k].kind))
                .collect();
            let new: HashSet<BoxId> = newcomers.iter().map(|newcomer| newcomer.id).collect();
            let settled = solid.iter().any(|k| !new.contains(k));
            let mut unplaced = new;
            let rows = solid.iter().all(|&k| kinds::is_row(self.d[k].kind));
            if solid.len() > 1 && (!settled || rows) {
                self.run(tidy::tidy_ops(&self.d, p, &solid, false))?;
                for k in &solid {
                    unplaced.remove(k);
                }
            }
            let joins = self.d.links_between_kids(p);
            // The joins of each box, so that many new boxes do not each go through all of them.
            let mut joined: HashMap<BoxId, Vec<BoxId>> = HashMap::new();
            for (a, b) in joins {
                joined.entry(a).or_default().push(b);
                if a != b {
                    joined.entry(b).or_default().push(a);
                }
            }
            for &Newcomer { id: n, near } in &newcomers {
                if !unplaced.contains(&n) {
                    continue;
                }
                let mates: Vec<BoxId> = match near {
                    Some(near) => vec![near],
                    None => joined
                        .get(&n)
                        .into_iter()
                        .flatten()
                        .copied()
                        .filter(|k| !unplaced.contains(k))
                        .collect(),
                };
                let others: Vec<BoxId> = self
                    .d
                    .kids(p)
                    .iter()
                    .copied()
                    .filter(|&k| k != n && !unplaced.contains(&k))
                    .collect();
                let v = spot(&self.d, p, n, &others, &mates);
                unplaced.remove(&n);
                match v {
                    Some(v) => {
                        let id = self.d[n].id.clone();
                        self.run(vec![Op::set(id, v)])?;
                    }
                    None => {
                        self.run(tidy::tidy_ops(&self.d, p, &solid, false))?;
                        self.lines.push(format!(
                            "Rearrange {} to make room",
                            ask::path_of(&self.d, p)
                        ));
                        break;
                    }
                }
            }
        }
        for p in std::mem::take(&mut self.tidied.list) {
            let mut list: Vec<BoxId> = self
                .d
                .kids(p)
                .iter()
                .copied()
                .filter(|&k| !kinds::is_leaf(self.d[k].kind) && !self.gone.has.contains(&k))
                .collect();
            if list.len() > 1 && list.iter().all(|&k| kinds::is_row(self.d[k].kind)) {
                // The same height for every row, and in a class, fields above methods.
                let first = kinds::kind_of(self.d[p].kind).first;
                let after = |k: BoxId| first.is_some_and(|f| self.d[k].kind != f);
                list.sort_by(|&a, &b| {
                    after(a)
                        .cmp(&after(b))
                        .then(self.d[a].y.total_cmp(&self.d[b].y))
                });
                let ops = list
                    .iter()
                    .enumerate()
                    .map(|(i, &k)| {
                        let v = BoxPatch::new().y(i as f64 * 72.0).h(72.0);
                        Op::set(self.d[k].id.clone(), v)
                    })
                    .collect();
                self.run(ops)?;
            }
            self.run(tidy::tidy_ops(&self.d, p, &list, false))?;
        }
        Ok(())
    }
}

/// A place to try for a box.
struct Candidate {
    x: f64,
    y: f64,
    /// How much worse than its distance it is.
    penalty: f64,
}

/// The best free place so far.
struct Best {
    x: f64,
    y: f64,
    cost: f64,
}

/// A free place for a box, close to the ones it belongs with. `None` when there is no room.
fn spot(d: &Diagram, p: BoxId, n: BoxId, others: &[BoxId], mates: &[BoxId]) -> Option<BoxPatch> {
    let open = p == d.root();
    let height = d[p].interior_h();
    let n = &d[n];
    if others.is_empty() {
        // Alone in there: in the middle, below the title.
        let head = if open {
            0.0
        } else {
            f64::min(70.0, height * 0.2)
        };
        let k = if open {
            1.0
        } else {
            f64::min(
                1.0,
                f64::min((UNIT * 0.8) / n.w, ((height - head) * 0.75) / n.h),
            )
        };
        return Some(
            BoxPatch::new()
                .w(n.w * k)
                .h(n.h * k)
                .x((UNIT - n.w * k) / 2.0)
                .y(head + (height - head - n.h * k) / 2.0),
        );
    }
    let group = if mates.is_empty() { others } else { mates };
    let count = group.len() as f64;
    let cx = group.iter().fold(0.0, |s, &k| s + d[k].x + d[k].w / 2.0) / count;
    let cy = group.iter().fold(0.0, |s, &k| s + d[k].y + d[k].h / 2.0) / count;
    let shrink: &[f64] = if open {
        &[1.0]
    } else {
        &[1.0, 0.85, 0.7, 0.55]
    };
    let least_of =
        |f: &dyn Fn(BoxId) -> f64| others.iter().map(|&o| f(o)).fold(f64::INFINITY, f64::min);
    let most_of = |f: &dyn Fn(BoxId) -> f64| {
        others
            .iter()
            .map(|&o| f(o))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (left, top) = (least_of(&|o| d[o].x), least_of(&|o| d[o].y));
    let (right, bottom) = (most_of(&|o| d[o].x + d[o].w), most_of(&|o| d[o].y + d[o].h));
    // Looking at every box for every place is slow in a crowded box, so they are sorted by their left edges.
    let mut by_left: Vec<Rect> = others
        .iter()
        .map(|&o| rect(d[o].x, d[o].y, d[o].w, d[o].h))
        .collect();
    by_left.sort_by(|a, b| a.x.total_cmp(&b.x));
    let widest = by_left.iter().map(|o| o.w).fold(0.0, f64::max);
    for &k in shrink {
        let (w, h) = (n.w * k, n.h * k);
        let gap = f64::min(w, h) * 0.45;
        let least = gap * 0.5;
        let (x0, y0, x1, y1) = if open {
            (left - w - gap, top - h - gap, right + gap, bottom + gap)
        } else {
            (
                25.0,
                f64::min(70.0, height * 0.2) + 12.0,
                UNIT - 25.0 - w,
                height - 20.0 - h,
            )
        };
        if x1 < x0 || y1 < y0 {
            continue;
        }
        let mut tries: Vec<Candidate> = Vec::new();
        let candidate = |x, y, penalty| Candidate { x, y, penalty };
        for &m in mates {
            let m = &d[m];
            let mx = m.x + (m.w - w) / 2.0;
            let my = m.y + (m.h - h) / 2.0;
            tries.extend([
                candidate(m.x + m.w + gap, my, 0.7),
                candidate(mx, m.y + m.h + gap, 0.7),
                candidate(m.x - w - gap, my, 0.75),
                candidate(mx, m.y - h - gap, 0.75),
            ]);
        }
        for i in 0..=36 {
            for j in 0..=36 {
                tries.push(candidate(
                    x0 + ((x1 - x0) * f64::from(i)) / 36.0,
                    y0 + ((y1 - y0) * f64::from(j)) / 36.0,
                    1.0,
                ));
            }
        }
        let mut best: Option<Best> = None;
        for Candidate { x, y, penalty } in tries {
            if x < x0 - 0.01 || y < y0 - 0.01 || x > x1 + 0.01 || y > y1 + 0.01 {
                continue;
            }
            let cost = convert::js_hypot(x + w / 2.0 - cx, y + h / 2.0 - cy) * penalty;
            if best.as_ref().is_some_and(|best| cost >= best.cost) {
                continue;
            }
            // Boxes that start further left than this cannot reach the place.
            let from = by_left.partition_point(|o| o.x < x - widest - least - 1.0);
            let taken = by_left[from..]
                .iter()
                .take_while(|o| o.x < x + w + least)
                .any(|o| {
                    x < o.x + o.w + least
                        && o.x < x + w + least
                        && y < o.y + o.h + least
                        && o.y < y + h + least
                });
            if !taken {
                best = Some(Best { x, y, cost });
            }
        }
        if let Some(Best { x, y, .. }) = best {
            let mut v = BoxPatch::new()
                .x(util::clamp(x, x0, x1))
                .y(util::clamp(y, y0, y1))
                .w(w)
                .h(h);
            if let Some(fs) = n.fs.filter(|&v| v != 0.0) {
                v = v.fs(Some(fs * k));
            }
            if let Some(sw) = n.sw.filter(|&v| v != 0.0) {
                v = v.sw(Some(sw * k));
            }
            return Some(v);
        }
    }
    None
}
