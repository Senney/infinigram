//! The path of an arrow between two boxes: level and upright pieces only, around other boxes where it can.

use std::sync::OnceLock;

use crate::model::Shape;
use foldhash::HashMap;
use infinigram_draw::{Pt, Rect, pt};
use smallvec::SmallVec;

/// The points of a path. The paths made here have up to four, which are kept without allocating.
pub type Path = SmallVec<[Pt; 4]>;

/// A box as an arrow meets it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    /// Where it is.
    pub rect: Rect,
    /// Arrows meet it at the middle of a side.
    pub mid: bool,
    /// The outline of such a box.
    pub shape: Option<Shape>,
    /// Met at the left or right only.
    pub flat: bool,
}

/// Up to this many boxes are looked through one by one.
const FEW: usize = 24;
/// A box over more cells than this is kept aside and always looked at.
const WIDE: usize = 16;
const NONE: u32 = u32::MAX;

/// A stretch along one direction, or across it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Span {
    pub(crate) min: f64,
    pub(crate) max: f64,
}

/// The cells a box is in: columns and rows, both ends included.
#[derive(Clone, Copy)]
struct Cover {
    left: usize,
    right: usize,
    top: usize,
    bottom: usize,
}

impl Cover {
    /// The one that is in no cell.
    const NOTHING: Self = Self {
        left: 1,
        right: 0,
        top: 1,
        bottom: 0,
    };
}

/// Which boxes are in which part of the plane.
#[derive(Debug, Clone)]
struct Grid {
    x0: f64,
    y0: f64,
    /// Cells to a unit.
    per_x: f64,
    per_y: f64,
    nx: usize,
    ny: usize,
    /// Where the list of each cell starts in `items`.
    starts: Vec<u32>,
    items: Vec<u32>,
    /// The first column and row of each box.
    from: Vec<[u32; 2]>,
    /// Boxes that are in no cell.
    big: Vec<u32>,
}

impl Grid {
    fn new(boxes: &[Rect]) -> Self {
        let finite = |r: &Rect| (r.x + r.w).is_finite() && (r.y + r.h).is_finite();
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        let (mut w, mut h, mut n) = (0.0, 0.0, 0usize);
        for r in boxes.iter().filter(|r| finite(r)) {
            (x0, y0) = (x0.min(r.x), y0.min(r.y));
            (x1, y1) = (x1.max(r.x + r.w), y1.max(r.y + r.h));
            (w, h, n) = (w + r.w, h + r.h, n + 1);
        }
        if n == 0 {
            (x0, y0, x1, y1) = (0.0, 0.0, 0.0, 0.0);
        }
        // Cells about the size of a box, but not many more of them than there are boxes.
        // At least one, also where there is no span or size to divide.
        let cells = |span: f64, size: f64| {
            let cells = (span / size).ceil();
            if cells >= 1.0 { cells.min(1024.0) } else { 1.0 }
        };
        let mut across = cells(x1 - x0, w / n as f64);
        let mut down = cells(y1 - y0, h / n as f64);
        let over = across * down / (4.0 * boxes.len() as f64);
        if over > 1.0 {
            across = (across / over.sqrt()).ceil();
            down = (down / over.sqrt()).ceil();
        }
        let per = |cells: f64, span: f64| {
            let per = cells / span;
            if per.is_finite() { per } else { 0.0 }
        };
        let mut grid = Self {
            x0,
            y0,
            per_x: per(across, x1 - x0),
            per_y: per(down, y1 - y0),
            nx: across as usize,
            ny: down as usize,
            starts: Vec::new(),
            items: Vec::new(),
            from: vec![[0, 0]; boxes.len()],
            big: Vec::new(),
        };
        let mut count = vec![0u32; grid.nx * grid.ny + 1];
        let mut covers: Vec<Cover> = Vec::with_capacity(boxes.len());
        for (k, r) in boxes.iter().enumerate() {
            let cover = Cover {
                left: grid.col(r.x),
                right: grid.col(r.x + r.w),
                top: grid.row(r.y),
                bottom: grid.row(r.y + r.h),
            };
            let wide = !finite(r)
                || (cover.right + 1 - cover.left) * (cover.bottom + 1 - cover.top) > WIDE;
            if wide {
                grid.big.push(k as u32);
                covers.push(Cover::NOTHING);
                continue;
            }
            grid.from[k] = [cover.left as u32, cover.top as u32];
            for y in cover.top..=cover.bottom {
                for x in cover.left..=cover.right {
                    count[y * grid.nx + x] += 1;
                }
            }
            covers.push(cover);
        }
        let mut sum = 0;
        for c in &mut count {
            let here = *c;
            *c = sum;
            sum += here;
        }
        grid.items = vec![0; sum as usize];
        let mut next = count.clone();
        for (k, cover) in covers.iter().enumerate() {
            for y in cover.top..=cover.bottom {
                for x in cover.left..=cover.right {
                    let at = &mut next[y * grid.nx + x];
                    grid.items[*at as usize] = k as u32;
                    *at += 1;
                }
            }
        }
        grid.starts = count;
        grid
    }

    fn col(&self, x: f64) -> usize {
        // A cast takes what is below zero, and what is not a number, to 0.
        (((x - self.x0) * self.per_x) as usize).min(self.nx - 1)
    }

    fn row(&self, y: f64) -> usize {
        (((y - self.y0) * self.per_y) as usize).min(self.ny - 1)
    }

    fn cell(&self, x: usize, y: usize) -> &[u32] {
        let i = y * self.nx + x;
        &self.items[self.starts[i] as usize..self.starts[i + 1] as usize]
    }
}

/// Which side of a box, in the order they are tried.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum BoxSide {
    Left,
    Right,
    Top,
    Bottom,
}

/// A side that a path can turn beside, of some boxes.
#[derive(Debug)]
struct Side {
    at: f64,
    of_box: BoxSide,
    /// The first three boxes that have it. Two can be left out, so one of these remains if any does.
    by: [u32; 3],
}

/// A side whose turn comes later, at the box with this number.
struct Late {
    box_and_side: (u32, BoxSide),
    at: f64,
}

fn sides_of(r: &Rect) -> [(BoxSide, f64); 4] {
    [
        (BoxSide::Left, r.x),
        (BoxSide::Right, r.x + r.w),
        (BoxSide::Top, r.y),
        (BoxSide::Bottom, r.y + r.h),
    ]
}

/// Boxes to keep clear of, with a quick way to find those near a path.
#[derive(Default, Debug)]
pub struct Walls {
    boxes: Vec<Rect>,
    grid: Option<Grid>,
    /// Each side once, in the order the boxes first have it. Worked out when a path has to go around.
    sides: OnceLock<Vec<Side>>,
}

/// Whether a piece of a path runs through a box, its very edge aside.
fn hits(r: &Rect, a: Pt, b: Pt) -> bool {
    let (ix, iy) = (r.w * 0.02, r.h * 0.02);
    a.x.max(b.x) > r.x + ix
        && a.x.min(b.x) < r.x + r.w - ix
        && a.y.max(b.y) > r.y + iy
        && a.y.min(b.y) < r.y + r.h - iy
}

/// How many of the boxes a path runs through.
#[must_use]
pub fn crossings(pts: &[Pt], boxes: &[Rect]) -> usize {
    boxes
        .iter()
        .filter(|r| pts.windows(2).any(|p| hits(r, p[0], p[1])))
        .count()
}

impl Walls {
    /// Takes the boxes in. `route`, `steer` and `separate` name them by their place in this list.
    #[must_use]
    pub fn new(boxes: &[Rect]) -> Self {
        Self {
            grid: (boxes.len() > FEW).then(|| Grid::new(boxes)),
            boxes: boxes.to_vec(),
            sides: OnceLock::new(),
        }
    }

    /// Calls `f` with every box that may touch the area, once each, until it says to stop.
    fn visit(&self, lo: Pt, hi: Pt, mut f: impl FnMut(usize) -> bool) {
        let mut all = || {
            for k in 0..self.boxes.len() {
                if f(k) {
                    return;
                }
            }
        };
        let Some(grid) = &self.grid else {
            return all();
        };
        let (x0, x1, y0, y1) = (
            grid.col(lo.x),
            grid.col(hi.x),
            grid.row(lo.y),
            grid.row(hi.y),
        );
        if (x1 + 1 - x0) * (y1 + 1 - y0) >= self.boxes.len() {
            return all();
        }
        if grid.big.iter().any(|&k| f(k as usize)) {
            return;
        }
        for y in y0..=y1 {
            for x in x0..=x1 {
                for &k in grid.cell(x, y) {
                    let [bx, by] = grid.from[k as usize];
                    // A box in several of these cells counts in the first of them.
                    if x == x0.max(bx as usize) && y == y0.max(by as usize) && f(k as usize) {
                        return;
                    }
                }
            }
        }
    }

    /// How many boxes the path runs through. `None` once `keep` says no to the number so far.
    pub(crate) fn count(
        &self,
        pts: &[Pt],
        skip: [Option<usize>; 2],
        keep: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let mut n = 0;
        let mut kept = true;
        if self.boxes.is_empty() {
            return Some(0);
        }
        for i in 1..pts.len() {
            let (a, b) = (pts[i - 1], pts[i]);
            let lo = pt(a.x.min(b.x), a.y.min(b.y));
            let hi = pt(a.x.max(b.x), a.y.max(b.y));
            self.visit(lo, hi, |k| {
                let r = &self.boxes[k];
                if hits(r, a, b)
                    && skip[0] != Some(k)
                    && skip[1] != Some(k)
                    && !pts[..i].windows(2).any(|p| hits(r, p[0], p[1]))
                {
                    n += 1;
                    kept = keep(n);
                }
                !kept
            });
            if !kept {
                return None;
            }
        }
        Some(n)
    }

    /// Calls `f` with the boxes that reach into the stretch from `lo` to `hi` along one direction and can be the
    /// nearest to `c` on either side across it. `flat` is for a level stretch. `f` returns the nearest found so far on
    /// the two sides of `c`, so that the search can stop. It can be given a box more than once.
    pub(crate) fn nearest(
        &self,
        flat: bool,
        Span { min: lo, max: hi }: Span,
        c: f64,
        mut f: impl FnMut(&Rect) -> Span,
    ) {
        let Some(grid) = &self.grid else {
            for r in &self.boxes {
                f(r);
            }
            return;
        };
        let along = |v| if flat { grid.col(v) } else { grid.row(v) };
        let across = |v| if flat { grid.row(v) } else { grid.col(v) };
        let (from, to) = (along(lo), along(hi));
        let start = across(c);
        let rows = if flat { grid.ny } else { grid.nx };
        let mut near = Span {
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
        };
        for &k in &grid.big {
            near = f(&self.boxes[k as usize]);
        }
        // Long stretches far from any box would look through more cells than there are boxes. Then all are taken.
        let mut left = self.boxes.len() * 2;
        for down in [true, false] {
            let mut r = start;
            loop {
                left = left.saturating_sub(to + 1 - from);
                if left == 0 {
                    for b in &self.boxes {
                        f(b);
                    }
                    return;
                }
                for i in from..=to {
                    let cell = if flat {
                        grid.cell(i, r)
                    } else {
                        grid.cell(r, i)
                    };
                    for &k in cell {
                        near = f(&self.boxes[k as usize]);
                    }
                }
                // Towards lower numbers, a box not seen yet ends before this row. Towards higher ones, it starts after it.
                let done = if down {
                    r == 0 || (near.min.is_finite() && across(near.min) >= r)
                } else {
                    r + 1 == rows || (near.max.is_finite() && across(near.max) <= r)
                };
                if done {
                    break;
                }
                r = if down { r - 1 } else { r + 1 };
            }
        }
    }

    /// Calls `f` with the sides that a path can turn beside, and where each is, in the order of the boxes that are not
    /// left out. A side that several boxes share may come once only: trying it again changes nothing.
    fn sides(&self, skip: [Option<usize>; 2], mut f: impl FnMut(BoxSide, f64)) {
        let skipped = |k: usize| skip[0] == Some(k) || skip[1] == Some(k);
        if self.boxes.len() <= FEW {
            for (k, r) in self.boxes.iter().enumerate() {
                if !skipped(k) {
                    for (side, at) in sides_of(r) {
                        f(side, at);
                    }
                }
            }
            return;
        }
        let all = self.sides.get_or_init(|| {
            let mut all: Vec<Side> = Vec::new();
            let mut seen: HashMap<(u64, BoxSide), u32> = HashMap::default();
            for (k, r) in self.boxes.iter().enumerate() {
                for (side, at) in sides_of(r) {
                    let i = *seen.entry((at.to_bits(), side)).or_insert_with(|| {
                        all.push(Side {
                            at,
                            of_box: side,
                            by: [NONE; 3],
                        });
                        all.len() as u32 - 1
                    });
                    if let Some(free) = all[i as usize].by.iter_mut().find(|b| **b == NONE) {
                        *free = k as u32;
                    }
                }
            }
            all
        });
        // Sides whose first box is left out come later, at the next box that has them.
        let mut late: SmallVec<[Late; 8]> = SmallVec::new();
        for s in all {
            while let Some(&Late { box_and_side, at }) = late.first() {
                if box_and_side > (s.by[0], s.of_box) {
                    break;
                }
                late.remove(0);
                f(box_and_side.1, at);
            }
            if !skipped(s.by[0] as usize) {
                f(s.of_box, s.at);
            } else if let Some(&k) = s.by[1..]
                .iter()
                .find(|&&k| k != NONE && !skipped(k as usize))
            {
                let box_and_side = (k, s.of_box);
                let i = late.partition_point(|other| other.box_and_side < box_and_side);
                late.insert(
                    i,
                    Late {
                        box_and_side,
                        at: s.at,
                    },
                );
            }
        }
        for Late { box_and_side, at } in late {
            f(box_and_side.1, at);
        }
    }
}

/// The path if nothing were in the way. `None` when the boxes overlap.
#[must_use]
#[expect(
    clippy::manual_midpoint,
    reason = "paths have to come out bit for bit as they were recorded"
)]
pub fn direct(a: &Anchor, b: &Anchor) -> Option<Path> {
    let (ra, rb) = (a.rect, b.rect);
    let y0 = ra.y.max(rb.y);
    let y1 = (ra.y + ra.h).min(rb.y + rb.h);
    let x0 = ra.x.max(rb.x);
    let x1 = (ra.x + ra.w).min(rb.x + rb.w);
    let ax = ra.x + ra.w / 2.0;
    let ay = ra.y + ra.h / 2.0;
    let bx = rb.x + rb.w / 2.0;
    let by = rb.y + rb.h / 2.0;
    let right = rb.x >= ra.x + ra.w;
    let left = ra.x >= rb.x + rb.w;
    let below = rb.y >= ra.y + ra.h;
    let above = ra.y >= rb.y + rb.h;
    // Where one straight line can meet both boxes.
    let line = |lo: f64, hi: f64, am: f64, bm: f64, min: f64| {
        if hi - lo <= min {
            return None;
        }
        if a.mid {
            return (am > lo && am < hi && (!b.mid || (am - bm).abs() < 3.0)).then_some(am);
        }
        if b.mid {
            return (bm > lo && bm < hi).then_some(bm);
        }
        Some((lo + hi) / 2.0)
    };
    let two = |p: Pt, q: Pt| Path::from_slice(&[p, q]);
    let four = |p: Pt, q: Pt, r: Pt, s: Pt| Path::from_buf([p, q, r, s]);
    if right || left {
        let p = if right { ra.x + ra.w } else { ra.x };
        let q = if right { rb.x } else { rb.x + rb.w };
        if let Some(y) = line(y0, y1, ay, by, ra.h.min(rb.h) * 0.25) {
            return Some(two(pt(p, y), pt(q, y)));
        }
        if !((below || above) && (q - p).abs() < ra.w.min(rb.w) * 0.15) {
            let m = (p + q) / 2.0;
            return Some(four(pt(p, ay), pt(m, ay), pt(m, by), pt(q, by)));
        }
    }
    if below || above {
        let p = if below { ra.y + ra.h } else { ra.y };
        let q = if below { rb.y } else { rb.y + rb.h };
        if let Some(x) = line(x0, x1, ax, bx, ra.w.min(rb.w) * 0.25) {
            return Some(two(pt(x, p), pt(x, q)));
        }
        let m = (p + q) / 2.0;
        return Some(four(pt(ax, p), pt(ax, m), pt(bx, m), pt(bx, q)));
    }
    None
}

fn length(pts: &[Pt]) -> f64 {
    pts.windows(2).fold(0.0, |s, p| {
        s + (p[1].x - p[0].x).abs() + (p[1].y - p[0].y).abs()
    })
}

/// How many times two paths cross or run along each other.
fn meets(a: &[Pt], b: &[Pt]) -> usize {
    let mut n = 0;
    for i in a.windows(2) {
        for j in b.windows(2) {
            let (p, q, r, s) = (i[0], i[1], j[0], j[1]);
            if p.x.max(q.x) >= r.x.min(s.x)
                && r.x.max(s.x) >= p.x.min(q.x)
                && p.y.max(q.y) >= r.y.min(s.y)
                && r.y.max(s.y) >= p.y.min(q.y)
            {
                n += 1;
            }
        }
    }
    n
}

/// Picks the path through the fewest boxes, and of those the shortest. Earlier ones win ties.
struct Pick<'walls> {
    walls: &'walls Walls,
    skip: [Option<usize>; 2],
    others: &'walls [Path],
    cost: f64,
    score: f64,
    best: Option<Path>,
}

impl<'walls> Pick<'walls> {
    fn new(walls: &'walls Walls, skip: [Option<usize>; 2]) -> Self {
        Pick {
            walls,
            skip,
            others: &[],
            cost: 0.0,
            score: f64::INFINITY,
            best: None,
        }
    }

    fn consider(&mut self, pts: &[Pt]) {
        let bound = self.score - 0.5;
        let length = length(pts);
        // Boxes and other arrows only add to the score, so most paths are out before those are looked at.
        let within = |n: usize| n as f64 * 1e9 + length < bound;
        if !within(0) {
            return;
        }
        let Some(n) = self.walls.count(pts, self.skip, within) else {
            return;
        };
        let met: usize = self.others.iter().map(|o| meets(pts, o)).sum();
        let score = n as f64 * 1e9 + length + met as f64 * self.cost;
        if score < bound {
            self.best = Some(Path::from_slice(pts));
            self.score = score;
        }
    }
}

/// The side of the box that a turn at `v` leaves from, if it is clear of the box.
fn side(start: f64, size: f64, v: f64, gap: f64) -> Option<f64> {
    if v >= start + size + gap / 2.0 {
        Some(start + size)
    } else if v <= start - gap / 2.0 {
        Some(start)
    } else {
        None
    }
}

/// Tries every simple path that turns in a gap beside one of the boxes: Z and U shapes, and single corners.
fn detours(a: &Anchor, b: &Anchor, gap: f64, pick: &mut Pick<'_>) {
    let (ra, rb) = (a.rect, b.rect);
    let ax = ra.x + ra.w / 2.0;
    let ay = ra.y + ra.h / 2.0;
    let bx = rb.x + rb.w / 2.0;
    let by = rb.y + rb.h / 2.0;
    let side_x = |r: Rect, x: f64| side(r.x, r.w, x, gap);
    let side_y = |r: Rect, y: f64| side(r.y, r.h, y, gap);
    let turn = |side: BoxSide, at: f64, pick: &mut Pick<'_>| {
        let at = match side {
            BoxSide::Left | BoxSide::Top => at - gap,
            BoxSide::Right | BoxSide::Bottom => at + gap,
        };
        if matches!(side, BoxSide::Left | BoxSide::Right) {
            if let (Some(p), Some(q)) = (side_x(ra, at), side_x(rb, at)) {
                pick.consider(&[pt(p, ay), pt(at, ay), pt(at, by), pt(q, by)]);
            }
        } else if let (Some(p), Some(q)) = (side_y(ra, at), side_y(rb, at)) {
            pick.consider(&[pt(ax, p), pt(ax, at), pt(bx, at), pt(bx, q)]);
        }
    };
    let (walls, skip) = (pick.walls, pick.skip);
    walls.sides(skip, |side, at| turn(side, at, pick));
    for r in [ra, rb] {
        for (side, at) in sides_of(&r) {
            turn(side, at, pick);
        }
    }
    if let (Some(px), Some(qy)) = (side_x(ra, bx), side_y(rb, ay)) {
        pick.consider(&[pt(px, ay), pt(bx, ay), pt(bx, qy)]);
    }
    if let (Some(py), Some(qx)) = (side_y(ra, by), side_x(rb, ax)) {
        pick.consider(&[pt(ax, py), pt(ax, by), pt(qx, by)]);
    }
}

/// Leaves both boxes sideways: straight across, a Z between them, or a C around one side.
fn sideways(a: &Anchor, b: &Anchor, gap: f64, pick: &mut Pick<'_>) {
    let (ra, rb) = (a.rect, b.rect);
    let ay = ra.y + ra.h / 2.0;
    let by = rb.y + rb.h / 2.0;
    let add = |x: f64, pick: &mut Pick<'_>| {
        let end = |r: Rect| {
            if x >= r.x + r.w {
                Some(r.x + r.w)
            } else if x <= r.x {
                Some(r.x)
            } else {
                None
            }
        };
        let (Some(p), Some(q)) = (end(ra), end(rb)) else {
            return;
        };
        if (ay - by).abs() < 1.0 && p != q {
            pick.consider(&[pt(p, ay), pt(q, ay)]);
        } else {
            pick.consider(&[pt(p, ay), pt(x, ay), pt(x, by), pt(q, by)]);
        }
    };
    let between = if ra.x + ra.w <= rb.x {
        (ra.x + ra.w + rb.x) / 2.0
    } else {
        (rb.x + rb.w + ra.x) / 2.0
    };
    add(between, pick);
    add((ra.x + ra.w).max(rb.x + rb.w) + gap, pick);
    add(ra.x.min(rb.x) - gap, pick);
    let (walls, skip) = (pick.walls, pick.skip);
    walls.sides(skip, |side, at| match side {
        BoxSide::Left => add(at - gap, pick),
        BoxSide::Right => add(at + gap, pick),
        BoxSide::Top | BoxSide::Bottom => {}
    });
}

/// The path of an arrow from one box to another, `gap` away from what it goes around. `None` when there is none.
///
/// `skip` names walls that do not count for this arrow, by place in the list given to `Walls::new`: those that hold
/// an end. `others` gives the plain paths of the arrows nearby. It is only called when an arrow has to go around
/// something.
pub fn route(
    a: &Anchor,
    b: &Anchor,
    walls: &Walls,
    skip: [Option<usize>; 2],
    gap: f64,
    others: Option<&dyn Fn() -> Vec<Path>>,
) -> Option<Path> {
    if a.flat || b.flat {
        let mut pick = Pick::new(walls, skip);
        sideways(a, b, gap * 1.6, &mut pick);
        return pick.best;
    }
    let plain = direct(a, b)?;
    if walls.count(&plain, skip, |_| false).is_some() {
        return Some(plain);
    }
    let others = others.map_or_else(Vec::new, |f| f());
    let mut pick = Pick {
        others: &others,
        cost: gap * 12.0,
        ..Pick::new(walls, skip)
    };
    pick.consider(&plain);
    detours(a, b, gap, &mut pick);
    pick.best
}
