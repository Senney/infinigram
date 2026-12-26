//! Puts the pieces of one set in lanes, side by side.

use std::cmp::Ordering;
use std::iter;

use super::Strand;
use super::order;
use super::piece::{self, Piece};
use crate::routes::{Span, Walls};
use infinigram_draw::Rect;

/// How far a piece may move before it runs into a box or slips off the side of the box it meets.
fn limits(p: &Piece, strand: &Strand, flat: bool, walls: &Walls) -> Span {
    let (mut min, mut max) = (f64::NEG_INFINITY, f64::INFINITY);
    let first = p.index == 1;
    let last = p.index as usize == strand.pts.len() - 1;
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
            if at + size <= p.across {
                min = min.max(at + size);
            } else if at >= p.across {
                max = max.min(at);
            }
        }
        Span { min, max }
    };
    walls.nearest(flat, Span { min: lo, max: hi }, p.across, &mut wall);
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
    Span {
        min: min.min(p.across),
        max: max.max(p.across),
    }
}

pub(super) const END: u32 = u32::MAX;

/// A piece and how far up in the order of its line it goes.
pub(super) struct Ranked {
    score: i32,
    piece: u32,
}

/// Pieces that share a place across, because none of them runs beside another.
pub(super) struct Lane {
    /// Where across it was.
    across: f64,
    /// Its first piece. The pieces of a lane are chained by `next`.
    first: u32,
}

/// Lanes next to each other that were too close, and are spaced out together.
pub(super) struct Block {
    /// The sum, over its lanes, of where each would put the first lane of the block.
    sum: f64,
    /// Its first lane.
    start: usize,
    /// How many lanes it has.
    len: usize,
}

/// Lists that are used again for each set of pieces, so that sets cost no allocations.
#[derive(Default)]
pub(super) struct Room {
    pub(super) set: Vec<u32>,
    pub(super) run: Vec<Ranked>,
    pub(super) lanes: Vec<Lane>,
    /// By piece.
    pub(super) next: Vec<u32>,
    /// By piece: how far it may go, once that has been worked out. It stays the same from round to round.
    pub(super) own: Vec<Span>,
    pub(super) known: Vec<bool>,
    pub(super) blocks: Vec<Block>,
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
pub(super) struct Direction<'strands> {
    pub(super) strands: &'strands [Strand],
    pub(super) walls: &'strands Walls,
    pub(super) flat: bool,
    pub(super) gap: f64,
    pub(super) eps: f64,
}

/// Spreads one set of pieces that touch each other, moving them as little as possible.
pub(super) fn spread(pieces: &mut [Piece], room: &mut Room, direction: &Direction<'_>) {
    let &Direction {
        strands,
        walls,
        flat,
        gap,
        eps,
    } = direction;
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
        p.across
            .partial_cmp(&q.across)
            .unwrap_or(Ordering::Equal)
            .then_with(|| (p.strand, p.index).cmp(&(q.strand, q.index)))
    });
    // Pieces that lie on exactly the same line are put in the order that makes the fewest crossings. Ones that do not
    // run beside each other can share a lane.
    lanes.clear();
    let across = |k: usize| pieces[set[k] as usize].across;
    let mut i = 0;
    while i < set.len() {
        let mut j = i + 1;
        while j < set.len() && across(j) - across(j - 1) < eps {
            j += 1;
        }
        run.clear();
        run.extend(set[i..j].iter().map(|&piece| Ranked { score: 0, piece }));
        let base = lanes.len();
        if run.len() > 1 && run.len() <= 80 {
            for k in 0..run.len() {
                let p = &pieces[run[k].piece as usize];
                for m in k + 1..run.len() {
                    let q = &pieces[run[m].piece as usize];
                    if piece::together(p, q, eps) {
                        let o = order::order(strands, p, q, flat, eps);
                        run[k].score += o;
                        run[m].score -= o;
                    }
                }
            }
            // Stable, so that equal ones stay as they are.
            run.sort_by_key(|ranked| ranked.score);
        }
        for &Ranked { piece: p, .. } in run.iter() {
            let piece = &pieces[p as usize];
            let mut at = lanes.len();
            while at > base
                && !chain(next, lanes[at - 1].first)
                    .any(|q| piece::together(piece, &pieces[q], eps))
            {
                at -= 1;
            }
            if at < lanes.len() {
                next[p as usize] = lanes[at].first;
                lanes[at].first = p;
            } else {
                next[p as usize] = END;
                lanes.push(Lane {
                    across: piece.across,
                    first: p,
                });
            }
        }
        i = j;
    }
    // Lanes that are too close join a block. Blocks are kept centred on where their lanes were.
    blocks.clear();
    for (k, lane) in lanes.iter().enumerate() {
        let mut b = Block {
            sum: lane.across - k as f64 * gap,
            start: k,
            len: 1,
        };
        while let Some(p) = blocks.last() {
            if p.sum / p.len as f64 <= b.sum / b.len as f64 {
                break;
            }
            b = Block {
                sum: p.sum + b.sum,
                start: p.start,
                len: p.len + b.len,
            };
            blocks.pop();
        }
        blocks.push(b);
    }
    for &Block { start, len: n, .. } in blocks.iter() {
        let mine = &lanes[start..start + n];
        if n == 1 {
            for p in chain(next, mine[0].first) {
                pieces[p].moved = pieces[p].across;
            }
            continue;
        }
        let (mut min, mut max) = (f64::NEG_INFINITY, f64::INFINITY);
        for lane in mine {
            for p in chain(next, lane.first) {
                if !known[p] {
                    let piece = &pieces[p];
                    own[p] = limits(piece, &strands[piece.strand as usize], flat, walls);
                    known[p] = true;
                }
                let m = own[p];
                min = min.max(m.min);
                max = max.min(m.max);
            }
        }
        let mut mid = mine.iter().fold(0.0, |s, l| s + l.across) / n as f64;
        let mut step = gap;
        if max > min {
            step = gap.min((max - min) / (n - 1) as f64);
            let half = (step * (n - 1) as f64) / 2.0;
            mid = mid.max(min + half).min(max - half);
        }
        held.clear();
        held.extend((0..n).filter(|&k| chain(next, mine[k].first).any(|p| pieces[p].held)));
        let mut first = (n - 1) as f64 / 2.0;
        if !held.is_empty() {
            // Lines that were given the same place share it evenly. The rest go beside them, as far as there is room.
            first = held.iter().fold(0.0, |s, &k| s + k as f64) / held.len() as f64;
            mid = held.iter().fold(0.0, |s, &k| s + mine[k].across) / held.len() as f64;
            step = gap;
            for (k, lane) in mine.iter().enumerate() {
                if k as f64 == first || held.binary_search(&k).is_ok() {
                    continue;
                }
                for p in chain(next, lane.first) {
                    let limit = if k as f64 > first {
                        own[p].max
                    } else {
                        own[p].min
                    };
                    step = step.min((limit - mid) / (k as f64 - first));
                }
            }
            step = step.max(gap * 0.3);
        }
        for (k, lane) in mine.iter().enumerate() {
            for p in chain(next, lane.first) {
                let m = own[p];
                pieces[p].moved = (mid + (k as f64 - first) * step).max(m.min).min(m.max);
            }
        }
    }
}
