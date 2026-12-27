//! Sorts the pieces of one direction into sets, and spreads each, until nothing touches.

use super::piece::Piece;
use super::sets::{Item, Sets};
use super::spread::{self, Direction, END, Room};
use super::sweep::{self, Cells, Packed};
use crate::routes::Span;

/// Moves every piece of one direction that needs it.
pub(super) fn sort(pieces: &mut [Piece], room: &mut Room, direction: &Direction<'_>) {
    let (gap, eps) = (direction.gap, direction.eps);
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
    room.own.resize(n, Span::default());
    room.known.clear();
    room.known.resize(n, false);
    // Spreading one set can push it into the next, so look again until nothing touches.
    for _round in 0..6 {
        items.clear();
        items.extend(pieces.iter().enumerate().map(|(p, q)| Item {
            across: q.moved,
            lo: q.lo(),
            hi: q.hi(),
            strand: q.strand,
            piece: p as u32,
        }));
        items.sort_unstable_by(|a, b| a.across.total_cmp(&b.across));
        sets.grew.fill(false);
        sets.joined = false;
        let mut done = false;
        if sweep::crowded(&items, near) {
            let packed = packed.get_or_insert_with(|| Packed::new(&items, &mut live, eps));
            for q in &mut packed.along {
                q.across = pieces[q.piece as usize].moved;
            }
            done = sweep::sweep_cells(&packed.along, &mut cells, near, &mut sets, eps);
        }
        if !done {
            sweep::sweep_runs(&mut items, &mut live, near, &mut sets, eps);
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
                spread::spread(pieces, room, direction);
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
