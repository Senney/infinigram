//! Finds the pieces that run beside each other, by sweeping along them.

use std::collections::BTreeSet;

use super::sets::{Item, Sets};
use super::spread::END;

/// Joins pieces that run beside each other, where all of them are close enough across to touch. It sweeps along them.
fn sweep(items: &mut [Item], live: &mut Vec<Item>, sets: &mut Sets, eps: f64) {
    items.sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo));
    sweep_sorted(items, live, sets, eps);
}

/// [`sweep`] over pieces that are already in the order they start in.
pub(super) fn sweep_sorted(items: &[Item], live: &mut Vec<Item>, sets: &mut Sets, eps: f64) {
    live.clear();
    for &q in items.iter() {
        // A piece too short to overlap anything joins nothing.
        if q.hi - q.lo <= eps {
            continue;
        }
        live.retain(|p| p.hi - q.lo > eps);
        for p in live.iter() {
            if p.s != q.s {
                sets.join(p.p as usize, q.p as usize);
            }
        }
        live.push(q);
        // Pieces of two strands or more are now all in one set, so the two that reach furthest speak for them.
        if live.len() > 2 {
            let mut best = live[0];
            for p in live.iter() {
                if p.hi > best.hi {
                    best = *p;
                }
            }
            let mut other: Option<Item> = None;
            for p in live.iter() {
                if p.s != best.s && other.is_none_or(|o| p.hi > o.hi) {
                    other = Some(*p);
                }
            }
            if let Some(other) = other {
                live.clear();
                live.extend([best, other]);
            }
        }
    }
}

/// The same where the pieces reach further across than two can and still touch.
fn sweep_wide(items: &mut [Item], near: f64, sets: &mut Sets, eps: f64) {
    // Room for rounding when the range is looked up. The exact test comes after.
    let reach = near * 1.001;
    // Numbers in the order of their value, as whole numbers. Adding zero makes `-0.0` the same as `0.0`.
    let key = |x: f64| {
        let k = (x + 0.0).to_bits() as i64;
        k ^ (((k >> 63) as u64) >> 1) as i64
    };
    items.sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo));
    let mut open: BTreeSet<(i64, usize)> = BTreeSet::new();
    let mut gone = Vec::new();
    for (at, q) in items.iter().enumerate() {
        // A piece too short to overlap anything joins nothing.
        if q.hi - q.lo <= eps {
            continue;
        }
        for &(k, i) in open.range((key(q.x - reach), 0)..=(key(q.x + reach), usize::MAX)) {
            let p = &items[i];
            if p.hi - q.lo <= eps {
                gone.push((k, i));
            } else if p.s != q.s && p.x.max(q.x) - p.x.min(q.x) < near {
                sets.join(p.p as usize, q.p as usize);
            }
        }
        for g in gone.drain(..) {
            open.remove(&g);
        }
        open.insert((key(q.x), at));
    }
}

/// What stays the same from round to round, for pieces packed closer than they can be told apart.
pub(super) struct Packed {
    /// The pieces in the order they start in along. Those too short to overlap anything join nothing and are left out.
    pub(super) along: Vec<Item>,
    /// By piece: the set it would be in if all pieces were on one line. No round can join more than that.
    pub(super) group: Vec<u32>,
}

impl Packed {
    pub(super) fn new(items: &[Item], live: &mut Vec<Item>, eps: f64) -> Packed {
        let n = items.len();
        let mut along: Vec<Item> = items
            .iter()
            .filter(|q| q.hi - q.lo > eps)
            .copied()
            .collect();
        along.sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo));
        let mut ever = Sets::new(n);
        sweep_sorted(&along, live, &mut ever, eps);
        let group = (0..n).map(|p| ever.find(p) as u32).collect();
        Packed { along, group }
    }

    /// Whether each set holds all it ever could, so that another look would find nothing.
    pub(super) fn whole(&self, sets: &mut Sets, first: &mut Vec<u32>) -> bool {
        first.clear();
        first.resize(self.group.len(), END);
        self.along.iter().all(|q| {
            let root = sets.find(q.p as usize) as u32;
            let first = &mut first[self.group[q.p as usize] as usize];
            if *first == END {
                *first = root;
            }
            *first == root
        })
    }
}

/// Whether pieces that are near each other across, one after the next, reach further than two can and still touch.
pub(super) fn crowded(items: &[Item], near: f64) -> bool {
    let mut start = 0.0;
    let mut last = f64::NEG_INFINITY;
    items.iter().any(|q| {
        if q.x - last < near {
            last = q.x;
            q.x - start >= near
        } else {
            (start, last) = (q.x, q.x);
            false
        }
    })
}

/// The most pieces that a cell of [`sweep_cells`] holds.
const CELL: usize = 24;

/// The pieces that [`sweep_cells`] has passed the start of and not yet the end, by where they are across. The lists are
/// kept to be filled again.
#[derive(Default)]
pub(super) struct Cells {
    len: Vec<u8>,
    held: Vec<[Item; CELL]>,
}

/// Joins pieces that run beside each other, sweeping along them once with those still open in cells across, each as wide
/// as two pieces can be apart and still touch. That needs no sorting and no tree, but only holds up while few pieces
/// share a place. `false` when a cell fills up, or the pieces are spread too thin for cells; what it joined by then
/// stays joined.
pub(super) fn sweep_cells(
    items: &[Item],
    cells: &mut Cells,
    near: f64,
    sets: &mut Sets,
    eps: f64,
) -> bool {
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for q in items {
        min = min.min(q.x);
        max = max.max(q.x);
    }
    // A little wider than `near`, so that rounding never puts two that touch two cells apart.
    let per = 1.0 / (near * 1.001);
    let across = (max - min) * per;
    if !(per > 0.0 && across >= 0.0 && across < (2 * items.len() + 64) as f64) {
        return false;
    }
    let n = across as usize + 1;
    cells.len.clear();
    cells.len.resize(n, 0);
    if cells.held.len() < n {
        cells.held.resize(n, [Item::default(); CELL]);
    }
    for q in items {
        let at = (((q.x - min) * per) as usize).min(n - 1);
        for c in at.saturating_sub(1)..(at + 2).min(n) {
            let open = &mut cells.held[c];
            let mut len = usize::from(cells.len[c]);
            let mut i = 0;
            while i < len {
                let p = open[i];
                if p.hi - q.lo <= eps {
                    len -= 1;
                    open[i] = open[len];
                    continue;
                }
                if p.s != q.s && (p.x - q.x).abs() < near {
                    sets.join(p.p as usize, q.p as usize);
                }
                i += 1;
            }
            cells.len[c] = len as u8;
        }
        let len = usize::from(cells.len[at]);
        if len == CELL {
            return false;
        }
        cells.held[at][len] = *q;
        cells.len[at] += 1;
    }
    true
}

/// The same for any pieces: in runs of those that are near each other across.
pub(super) fn sweep_runs(
    items: &mut [Item],
    live: &mut Vec<Item>,
    near: f64,
    sets: &mut Sets,
    eps: f64,
) {
    items.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
    // Pieces further apart across than `near` cannot touch, which splits them into runs.
    let n = items.len();
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && items[j].x - items[j - 1].x < near {
            j += 1;
        }
        if j - i > 1 {
            let part = &mut items[i..j];
            if part[part.len() - 1].x - part[0].x < near {
                sweep(part, live, sets, eps);
            } else {
                sweep_wide(part, near, sets, eps);
            }
        }
        i = j;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The quick sweep has to find the same sets as the one that sorts.
    #[test]
    fn cells_and_runs_join_the_same_pieces() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move |k: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % k
        };
        let (mut cells, mut live, mut used) = (Cells::default(), Vec::new(), 0);
        for case in 0..3000u32 {
            let n = 2 + next(if case % 100 == 0 { 800 } else { 60 }) as usize;
            let across = 1 + next(200);
            let mut items: Vec<Item> = (0..n as u32)
                .map(|p| {
                    let lo = next(100) as f64;
                    Item {
                        x: next(across) as f64,
                        lo,
                        hi: lo + next(30) as f64,
                        s: next(n as u64) as u32,
                        p,
                    }
                })
                .filter(|q| q.hi - q.lo > 0.5)
                .collect();
            items.sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo));
            let near = 1.0 + next(20) as f64;
            let mut quick = Sets::new(n);
            if !sweep_cells(&items, &mut cells, near, &mut quick, 0.5) {
                continue;
            }
            used += 1;
            let mut full = Sets::new(n);
            sweep_runs(&mut items.clone(), &mut live, near, &mut full, 0.5);
            assert_eq!(quick.joined, full.joined, "case {case}");
            for p in 0..n {
                for q in 0..p {
                    assert_eq!(
                        quick.find(p) == quick.find(q),
                        full.find(p) == full.find(q),
                        "case {case}: {p} and {q}"
                    );
                }
                let (a, b) = (quick.find(p), full.find(p));
                assert_eq!(quick.grew[a], full.grew[b], "case {case}: {p}");
            }
        }
        assert!(used > 1000, "the quick sweep took {used} cases");
    }
}
