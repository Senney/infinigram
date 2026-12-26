//! Moves arrows that would lie on top of each other into lanes side by side, like the lines on a transit map. It only
//! shifts the level and upright pieces that `routes.rs` made, so arrows keep their shape.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::iter;

use crate::routes::{Anchor, Path, Walls};
use crate::shapes::RectSide;
use crate::{shapes, util};
use infinigram_draw::{Pt, Rect};

/// An arrow's path, and the boxes it joins.
pub struct Strand {
    /// The path.
    pub pts: Path,
    /// The box it starts at.
    pub a: Anchor,
    /// The box it ends at.
    pub b: Anchor,
    /// The points it was given to pass, if any. The pieces through them keep their place, and others make room.
    pub via: Vec<Pt>,
}

/// One straight piece of a path.
struct Piece {
    /// Which strand, and which piece of it.
    s: u32,
    i: u32,
    /// Where it is across its direction: y for level pieces, x for upright ones.
    c: f64,
    /// Where it starts and ends along its direction.
    from: f64,
    to: f64,
    /// Where it has been moved to.
    x: f64,
    held: bool,
}

impl Piece {
    fn lo(&self) -> f64 {
        self.from.min(self.to)
    }
    fn hi(&self) -> f64 {
        self.from.max(self.to)
    }
}

fn together(p: &Piece, q: &Piece, eps: f64) -> bool {
    p.s != q.s && p.hi().min(q.hi()) - p.lo().max(q.lo()) > eps
}

/// Like `Math.sign`: zero gives zero.
fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// True when the first piece is level. Pieces take turns, so this settles the rest, even ones of no length.
fn starts_flat(pts: &[Pt]) -> bool {
    for i in 1..pts.len() {
        let dx = (pts[i].x - pts[i - 1].x).abs();
        let dy = (pts[i].y - pts[i - 1].y).abs();
        if dx != dy {
            return (dx > dy) == (i % 2 == 1);
        }
    }
    true
}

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
        sign((b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)) as i32
    }
    // An index before the start is turned into one far past the end.
    while let (Some(&b), Some(&other)) = (p.get(i as usize), q.get(j as usize)) {
        let a = p[(i - di) as usize];
        let ahead = if (b.x - a.x).abs() > (b.y - a.y).abs() {
            (b.x - other.x) * sign(b.x - a.x)
        } else {
            (b.y - other.y) * sign(b.y - a.y)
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
fn order(strands: &[Strand], p: &Piece, q: &Piece, flat: bool, eps: f64) -> i32 {
    if p.s > q.s {
        return -order(strands, q, p, flat, eps);
    }
    let a = &strands[p.s as usize].pts;
    let b = &strands[q.s as usize].pts;
    let dir = sign(p.to - p.from);
    let same = dir == sign(q.to - q.from);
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

/// How far a piece may move before it runs into a box or slips off the side of the box it meets.
fn limits(p: &Piece, strand: &Strand, flat: bool, walls: &Walls) -> (f64, f64) {
    let (mut min, mut max) = (f64::NEG_INFINITY, f64::INFINITY);
    let first = p.i == 1;
    let last = p.i as usize == strand.pts.len() - 1;
    let (lo, hi) = (p.lo(), p.hi());
    let parts = |r: &Rect| {
        if flat {
            (r.y, r.h, r.x, r.w)
        } else {
            (r.x, r.w, r.y, r.h)
        }
    };
    let mut wall = |r: &Rect| {
        let (at, size, along, long) = parts(r);
        let e = long * 0.02;
        if !(hi <= along + e || lo >= along + long - e) {
            if at + size <= p.c {
                min = min.max(at + size);
            } else if at >= p.c {
                max = max.min(at);
            }
        }
        (min, max)
    };
    walls.nearest(flat, (lo, hi), p.c, &mut wall);
    let (a, b) = (&strand.a, &strand.b);
    if !first {
        wall(&a.rect);
    }
    if !last {
        wall(&b.rect);
    }
    let pad = (max - min) * 0.12;
    if pad.is_finite() {
        min += pad;
        max -= pad;
    }
    for (here, r) in [(first, a), (last, b)] {
        if !here {
            continue;
        }
        let (at, size, ..) = parts(&r.rect);
        let edge = size * if r.mid { 0.2 } else { 0.1 };
        min = min.max(at + edge);
        max = max.min(at + size - edge);
    }
    (min.min(p.c), max.max(p.c))
}

const END: u32 = u32::MAX;

/// Lists that are used again for each set of pieces, so that sets cost no allocations.
#[derive(Default)]
struct Room {
    set: Vec<u32>,
    run: Vec<(i32, u32)>,
    /// Each lane: where it was, and its first piece. The pieces of a lane are chained by `next`.
    lanes: Vec<(f64, u32)>,
    /// By piece.
    next: Vec<u32>,
    /// By piece: how far it may go, once that has been worked out. It stays the same from round to round.
    own: Vec<(f64, f64)>,
    known: Vec<bool>,
    blocks: Vec<(f64, usize, usize)>,
    held: Vec<usize>,
}

/// The pieces of one lane.
fn chain(next: &[u32], first: u32) -> impl Iterator<Item = usize> + '_ {
    iter::successors((first != END).then_some(first as usize), |&p| {
        let n = next[p];
        (n != END).then_some(n as usize)
    })
}

/// What all sets of one direction are spread with.
struct Ctx<'a> {
    strands: &'a [Strand],
    walls: &'a Walls,
    flat: bool,
    gap: f64,
    eps: f64,
}

/// Spreads one set of pieces that touch each other, moving them as little as possible.
fn spread(pieces: &mut [Piece], room: &mut Room, ctx: &Ctx) {
    let &Ctx {
        strands,
        walls,
        flat,
        gap,
        eps,
    } = ctx;
    let Room {
        set,
        run,
        lanes,
        next,
        own,
        known,
        blocks,
        held,
    } = room;
    set.sort_unstable_by(|&p, &q| {
        let (p, q) = (&pieces[p as usize], &pieces[q as usize]);
        p.c.partial_cmp(&q.c)
            .unwrap_or(Ordering::Equal)
            .then_with(|| (p.s, p.i).cmp(&(q.s, q.i)))
    });
    // Pieces that lie on exactly the same line are put in the order that makes the fewest crossings. Ones that do not
    // run beside each other can share a lane.
    lanes.clear();
    let c = |k: usize| pieces[set[k] as usize].c;
    let mut i = 0;
    while i < set.len() {
        let mut j = i + 1;
        while j < set.len() && c(j) - c(j - 1) < eps {
            j += 1;
        }
        run.clear();
        run.extend(set[i..j].iter().map(|&p| (0, p)));
        let base = lanes.len();
        if run.len() > 1 && run.len() <= 80 {
            for k in 0..run.len() {
                let p = &pieces[run[k].1 as usize];
                for m in k + 1..run.len() {
                    let q = &pieces[run[m].1 as usize];
                    if together(p, q, eps) {
                        let o = order(strands, p, q, flat, eps);
                        run[k].0 += o;
                        run[m].0 -= o;
                    }
                }
            }
            // Stable, so that equal ones stay as they are.
            run.sort_by_key(|&(score, _)| score);
        }
        for &(_, p) in run.iter() {
            let piece = &pieces[p as usize];
            let mut at = lanes.len();
            while at > base
                && !chain(next, lanes[at - 1].1).any(|q| together(piece, &pieces[q], eps))
            {
                at -= 1;
            }
            if at < lanes.len() {
                next[p as usize] = lanes[at].1;
                lanes[at].1 = p;
            } else {
                next[p as usize] = END;
                lanes.push((piece.c, p));
            }
        }
        i = j;
    }
    // Lanes that are too close join a block. Blocks are kept centred on where their lanes were.
    blocks.clear();
    for (k, &(c, _)) in lanes.iter().enumerate() {
        let mut b = (c - k as f64 * gap, k, 1usize);
        while let Some(&p) = blocks.last() {
            if p.0 / p.2 as f64 <= b.0 / b.2 as f64 {
                break;
            }
            blocks.pop();
            b = (p.0 + b.0, p.1, p.2 + b.2);
        }
        blocks.push(b);
    }
    for &(_, from, n) in blocks.iter() {
        let mine = &lanes[from..from + n];
        if n == 1 {
            for p in chain(next, mine[0].1) {
                pieces[p].x = pieces[p].c;
            }
            continue;
        }
        let (mut min, mut max) = (f64::NEG_INFINITY, f64::INFINITY);
        for &(_, first) in mine {
            for p in chain(next, first) {
                if !known[p] {
                    let piece = &pieces[p];
                    own[p] = limits(piece, &strands[piece.s as usize], flat, walls);
                    known[p] = true;
                }
                let m = own[p];
                min = min.max(m.0);
                max = max.min(m.1);
            }
        }
        let mut mid = mine.iter().fold(0.0, |s, l| s + l.0) / n as f64;
        let mut step = gap;
        if max > min {
            step = gap.min((max - min) / (n - 1) as f64);
            let half = (step * (n - 1) as f64) / 2.0;
            mid = mid.max(min + half).min(max - half);
        }
        held.clear();
        held.extend((0..n).filter(|&k| chain(next, mine[k].1).any(|p| pieces[p].held)));
        let mut first = (n - 1) as f64 / 2.0;
        if !held.is_empty() {
            // Lines that were given the same place share it evenly. The rest go beside them, as far as there is room.
            first = held.iter().fold(0.0, |s, &k| s + k as f64) / held.len() as f64;
            mid = held.iter().fold(0.0, |s, &k| s + mine[k].0) / held.len() as f64;
            step = gap;
            for (k, &(_, lane)) in mine.iter().enumerate() {
                if k as f64 == first || held.binary_search(&k).is_ok() {
                    continue;
                }
                for p in chain(next, lane) {
                    let limit = if k as f64 > first { own[p].1 } else { own[p].0 };
                    step = step.min((limit - mid) / (k as f64 - first));
                }
            }
            step = step.max(gap * 0.3);
        }
        for (k, &(_, lane)) in mine.iter().enumerate() {
            for p in chain(next, lane) {
                let m = own[p];
                pieces[p].x = (mid + (k as f64 - first) * step).max(m.0).min(m.1);
            }
        }
    }
}

/// Which pieces are in one set, as a forest.
struct Sets {
    parent: Vec<u32>,
    /// Set for a root when its set grew in this round.
    grew: Vec<bool>,
    joined: bool,
}

impl Sets {
    fn new(n: usize) -> Sets {
        Sets {
            parent: (0..n as u32).collect(),
            grew: vec![false; n],
            joined: false,
        }
    }

    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] as usize != i {
            self.parent[i] = self.parent[self.parent[i] as usize];
            i = self.parent[i] as usize;
        }
        i
    }

    fn join(&mut self, i: usize, j: usize) {
        let (p, q) = (self.find(i), self.find(j));
        if p != q {
            self.parent[p] = q as u32;
            self.grew[q] = true;
            self.joined = true;
        }
    }
}

/// A piece in the order of one round, with what the search needs beside it.
#[derive(Clone, Copy, Default)]
struct Item {
    x: f64,
    lo: f64,
    hi: f64,
    s: u32,
    p: u32,
}

/// Joins pieces that run beside each other, where all of them are close enough across to touch. It sweeps along them.
fn sweep(items: &mut [Item], live: &mut Vec<Item>, sets: &mut Sets, eps: f64) {
    items.sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo));
    sweep_sorted(items, live, sets, eps);
}

/// [`sweep`] over pieces that are already in the order they start in.
fn sweep_sorted(items: &[Item], live: &mut Vec<Item>, sets: &mut Sets, eps: f64) {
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
struct Packed {
    /// The pieces in the order they start in along. Those too short to overlap anything join nothing and are left out.
    along: Vec<Item>,
    /// By piece: the set it would be in if all pieces were on one line. No round can join more than that.
    group: Vec<u32>,
}

impl Packed {
    fn new(items: &[Item], live: &mut Vec<Item>, eps: f64) -> Packed {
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
    fn whole(&self, sets: &mut Sets, first: &mut Vec<u32>) -> bool {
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
fn crowded(items: &[Item], near: f64) -> bool {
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
struct Cells {
    len: Vec<u8>,
    held: Vec<[Item; CELL]>,
}

/// Joins pieces that run beside each other, sweeping along them once with those still open in cells across, each as wide
/// as two pieces can be apart and still touch. That needs no sorting and no tree, but only holds up while few pieces
/// share a place. `false` when a cell fills up, or the pieces are spread too thin for cells; what it joined by then
/// stays joined.
fn sweep_cells(items: &[Item], cells: &mut Cells, near: f64, sets: &mut Sets, eps: f64) -> bool {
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
fn sweep_runs(items: &mut [Item], live: &mut Vec<Item>, near: f64, sets: &mut Sets, eps: f64) {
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

/// Moves every piece of one direction that needs it.
fn sort(pieces: &mut [Piece], room: &mut Room, ctx: &Ctx) {
    let (gap, eps) = (ctx.gap, ctx.eps);
    let n = pieces.len();
    let near = gap * 0.99;
    let mut sets = Sets::new(n);
    let mut items: Vec<Item> = Vec::with_capacity(n);
    let mut live = Vec::new();
    // Set up the first time pieces are crowded, which is when sorting them again in every round starts to cost.
    let mut packed: Option<Packed> = None;
    let mut cells = Cells::default();
    // The sets to spread, one after the other, and where each ends.
    let mut members: Vec<u32> = Vec::new();
    let mut ends: Vec<u32> = Vec::new();
    let mut roots: Vec<u32> = Vec::new();
    room.next.clear();
    room.next.resize(n, END);
    room.own.clear();
    room.own.resize(n, (0.0, 0.0));
    room.known.clear();
    room.known.resize(n, false);
    // Spreading one set can push it into the next, so look again until nothing touches.
    for _round in 0..6 {
        items.clear();
        items.extend(pieces.iter().enumerate().map(|(p, q)| Item {
            x: q.x,
            lo: q.lo(),
            hi: q.hi(),
            s: q.s,
            p: p as u32,
        }));
        items.sort_unstable_by(|a, b| a.x.total_cmp(&b.x));
        sets.grew.fill(false);
        sets.joined = false;
        let mut done = false;
        if crowded(&items, near) {
            let packed = packed.get_or_insert_with(|| Packed::new(&items, &mut live, eps));
            for q in &mut packed.along {
                q.x = pieces[q.p as usize].x;
            }
            done = sweep_cells(&packed.along, &mut cells, near, &mut sets, eps);
        }
        if !done {
            sweep_runs(&mut items, &mut live, near, &mut sets, eps);
        }
        if !sets.joined {
            return;
        }
        // A set that did not grow would be spread just as before. The others are listed by counting, each set's pieces
        // in the order they have.
        roots.clear();
        ends.clear();
        ends.resize(n, 0);
        for p in 0..n {
            let root = sets.find(p);
            let root = if sets.grew[root] { root as u32 } else { END };
            roots.push(root);
            if root != END {
                ends[root as usize] += 1;
            }
        }
        let mut sum = 0;
        for c in &mut ends {
            let here = *c;
            *c = sum;
            sum += here;
        }
        members.clear();
        members.resize(sum as usize, 0);
        for (p, &root) in roots.iter().enumerate() {
            if root != END {
                let at = &mut ends[root as usize];
                members[*at as usize] = p as u32;
                *at += 1;
            }
        }
        let mut from = 0;
        for &to in &ends {
            // Roots with no set here were left where the one before ends.
            if to as usize > from {
                room.set.clear();
                room.set.extend_from_slice(&members[from..to as usize]);
                spread(pieces, room, ctx);
                from = to as usize;
            }
        }
        if packed
            .as_ref()
            .is_some_and(|p| p.whole(&mut sets, &mut ends))
        {
            return;
        }
    }
}

/// The same paths, with pieces that ran along each other moved apart. `gap` is the distance to aim for; it gets
/// smaller where there is no room. `eps` is the distance under which two lines count as the same line.
pub fn separate(mut strands: Vec<Strand>, walls: &Walls, gap: f64, eps: f64) -> Vec<Path> {
    let count: usize = strands.iter().map(|s| s.pts.len()).sum();
    let mut level: Vec<Piece> = Vec::with_capacity(count / 2);
    let mut upright: Vec<Piece> = Vec::with_capacity(count / 2);
    let flats: Vec<bool> = strands
        .iter()
        .enumerate()
        .map(|(s, strand)| {
            let pts = &strand.pts;
            let first = starts_flat(pts);
            for i in 1..pts.len() {
                let flat = first == (i % 2 == 1);
                let split = |p: Pt| if flat { (p.x, p.y) } else { (p.y, p.x) };
                let (to, c) = split(pts[i]);
                let (from, _) = split(pts[i - 1]);
                let held = strand.via.iter().any(|&v| {
                    let (along, across) = split(v);
                    (across - c).abs() < eps
                        && along > from.min(to) - eps
                        && along < from.max(to) + eps
                });
                let piece = Piece {
                    s: s as u32,
                    i: i as u32,
                    c,
                    from,
                    to,
                    x: c,
                    held,
                };
                if flat {
                    level.push(piece);
                } else {
                    upright.push(piece);
                }
            }
            first
        })
        .collect();
    let mut room = Room::default();
    for (pieces, flat) in [(&mut level, true), (&mut upright, false)] {
        let ctx = Ctx {
            strands: &strands,
            walls,
            flat,
            gap,
            eps,
        };
        sort(pieces, &mut room, &ctx);
    }
    for (pieces, flat) in [(&level, true), (&upright, false)] {
        for p in pieces {
            if p.x != p.c {
                let pts = &mut strands[p.s as usize].pts;
                for k in [p.i as usize - 1, p.i as usize] {
                    if flat {
                        pts[k].y = p.x;
                    } else {
                        pts[k].x = p.x;
                    }
                }
            }
        }
    }
    // Shapes are not as wide everywhere as their rectangle, so the arrow goes on to the outline.
    strands
        .into_iter()
        .zip(flats)
        .map(|(strand, first)| {
            let Strand { mut pts, a, b, .. } = strand;
            if pts.len() < 2 {
                return pts;
            }
            let n = pts.len() - 1;
            for (r, end, next, flat) in [(a, 0, 1, first), (b, n, n - 1, first == (n % 2 == 1))] {
                let Some(inset) = shapes::shape_of(r.shape).inset.filter(|_| r.mid) else {
                    continue;
                };
                let split = |p: Pt| if flat { (p.x, p.y) } else { (p.y, p.x) };
                let (at, size) = if flat {
                    (r.rect.y, r.rect.h)
                } else {
                    (r.rect.x, r.rect.w)
                };
                let half = if size / 2.0 == 0.0 { 1.0 } else { size / 2.0 };
                let t = util::clamp((split(pts[end]).1 - at - size / 2.0) / half, -1.0, 1.0);
                // The side it is on. Where boxes overlap, the way it leaves can be across the box.
                let on = split(pts[end]).0;
                if on == split(pts[next]).0 {
                    continue;
                }
                let (lo, hi) = if flat {
                    (r.rect.x, r.rect.right())
                } else {
                    (r.rect.y, r.rect.bottom())
                };
                let far = (on - hi).abs() < (on - lo).abs();
                let side = match (flat, far) {
                    (true, true) => RectSide::Right,
                    (true, false) => RectSide::Left,
                    (false, true) => RectSide::Bottom,
                    (false, false) => RectSide::Top,
                };
                let by = if far { 1.0 } else { -1.0 } * inset(r.rect, side, t);
                if flat {
                    pts[end].x -= by;
                } else {
                    pts[end].y -= by;
                }
            }
            pts
        })
        .collect()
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
