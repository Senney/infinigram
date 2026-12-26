//! The way in: paths go in, and come out with their pieces in lanes.

use super::piece::{self, Piece};
use super::sort;
use super::spread::{Direction, Room};
use crate::routes::{Anchor, Path, Walls};
use crate::shapes::{self, RectSide};
use crate::util;
use infinigram_draw::Pt;

/// An arrow's path, and the boxes it joins.
#[derive(Debug, Clone)]
pub struct Strand {
    /// The path.
    pub points: Path,
    /// The box it starts at.
    pub start: Anchor,
    /// The box it ends at.
    pub end: Anchor,
    /// The points it was given to pass, if any. The pieces through them keep their place, and others make room.
    pub via: Vec<Pt>,
}

/// The same paths, with pieces that ran along each other moved apart. `gap` is the distance to aim for; it gets
/// smaller where there is no room. `eps` is the distance under which two lines count as the same line.
pub fn separate(mut strands: Vec<Strand>, walls: &Walls, gap: f64, eps: f64) -> Vec<Path> {
    let count: usize = strands.iter().map(|s| s.points.len()).sum();
    let mut level: Vec<Piece> = Vec::with_capacity(count / 2);
    let mut upright: Vec<Piece> = Vec::with_capacity(count / 2);
    let flats: Vec<bool> = strands
        .iter()
        .enumerate()
        .map(|(s, strand)| {
            let pts = &strand.points;
            let first = piece::starts_flat(pts);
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
                    strand: s as u32,
                    index: i as u32,
                    across: c,
                    from,
                    to,
                    moved: c,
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
        let direction = Direction {
            strands: &strands,
            walls,
            flat,
            gap,
            eps,
        };
        sort::sort(pieces, &mut room, &direction);
    }
    for (pieces, flat) in [(&level, true), (&upright, false)] {
        for p in pieces {
            if p.moved != p.across {
                let pts = &mut strands[p.strand as usize].points;
                for k in [p.index as usize - 1, p.index as usize] {
                    if flat {
                        pts[k].y = p.moved;
                    } else {
                        pts[k].x = p.moved;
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
            let Strand {
                points: mut pts,
                start: a,
                end: b,
                ..
            } = strand;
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
