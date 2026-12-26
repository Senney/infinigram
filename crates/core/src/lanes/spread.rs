//! Puts the pieces of one set in lanes, side by side.

use std::cmp::Ordering;
use std::iter;

use super::Strand;
use super::order;
use super::piece::{self, Piece};
use crate::routes::Walls;
use infinigram_draw::Rect;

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

pub(super) const END: u32 = u32::MAX;

/// Lists that are used again for each set of pieces, so that sets cost no allocations.
#[derive(Default)]
pub(super) struct Room {
    pub(super) set: Vec<u32>,
    pub(super) run: Vec<(i32, u32)>,
    /// Each lane: where it was, and its first piece. The pieces of a lane are chained by `next`.
    pub(super) lanes: Vec<(f64, u32)>,
    /// By piece.
    pub(super) next: Vec<u32>,
    /// By piece: how far it may go, once that has been worked out. It stays the same from round to round.
    pub(super) own: Vec<(f64, f64)>,
    pub(super) known: Vec<bool>,
    pub(super) blocks: Vec<(f64, usize, usize)>,
    pub(super) held: Vec<usize>,
}

/// The pieces of one lane.
fn chain(next: &[u32], first: u32) -> impl Iterator<Item = usize> + '_ {
    iter::successors((first != END).then_some(first as usize), |&p| {
        let n = next[p];
        (n != END).then_some(n as usize)
    })
}

/// What all sets of one direction are spread with.
pub(super) struct Ctx<'a> {
    pub(super) strands: &'a [Strand],
    pub(super) walls: &'a Walls,
    pub(super) flat: bool,
    pub(super) gap: f64,
    pub(super) eps: f64,
}

/// Spreads one set of pieces that touch each other, moving them as little as possible.
pub(super) fn spread(pieces: &mut [Piece], room: &mut Room, ctx: &Ctx) {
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
                    if piece::together(p, q, eps) {
                        let o = order::order(strands, p, q, flat, eps);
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
                && !chain(next, lanes[at - 1].1).any(|q| piece::together(piece, &pieces[q], eps))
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
