//! A frame as a list of instances, in the order it is painted. One instance is one rounded box, ellipse, straight or
//! curved piece of a line, small polygon, letter, picture or triangle. All of them are drawn by the same shader, so
//! they stay in order without breaking the draw call. Positions are in physical pixels here.

use std::f32::consts::{FRAC_PI_2, TAU};

use crate::path::{self, Vec2};

pub(crate) mod kind {
    pub(crate) const RECT: u32 = 0;
    pub(crate) const ELLIPSE: u32 = 1;
    pub(crate) const CYLINDER: u32 = 2;
    /// The lower half of an ellipse, outline only.
    pub(crate) const LID: u32 = 3;
    pub(crate) const LINE: u32 = 4;
    pub(crate) const ARC: u32 = 5;
    pub(crate) const POLY: u32 = 6;
    pub(crate) const MASK: u32 = 7;
    pub(crate) const COLOR: u32 = 8;
    pub(crate) const IMAGE: u32 = 9;
    pub(crate) const TRIANGLE: u32 = 10;
}

/// Flags sit above the kind, and 24 bits of anything else above those.
pub(crate) mod flag {
    pub(crate) const ROUND: u32 = 1 << 4;
    pub(crate) const JOINT0: u32 = 1 << 4;
    pub(crate) const ROUND0: u32 = 1 << 5;
    pub(crate) const JOINT1: u32 = 1 << 6;
    pub(crate) const ROUND1: u32 = 1 << 7;
    pub(crate) const ROTATED: u32 = 1 << 4;
    pub(crate) const SCALED: u32 = 1 << 5;
    pub(crate) const TEXT: u32 = 1 << 6;
}

/// Where the shader reads this as a clip, nothing is clipped.
const UNCLIPPED: [i16; 4] = [0, 0, i16::MIN, 0];
pub(crate) const NO_PICTURE: u32 = u32::MAX;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct Instance {
    pub a: [f32; 4],
    pub b: [f32; 4],
    /// Red in the lowest byte.
    pub color: u32,
    /// A second colour, or the directions at the two ends of a line piece.
    pub aux: u32,
    pub kind: u32,
    /// Left, top, right and bottom in quarter pixels.
    pub clip: [i16; 4],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Batch {
    /// The picture that has to be bound for this run, if any.
    pub picture: u32,
    pub start: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Pen {
    pub color: u32,
    /// Half the line width.
    pub half: f32,
    pub round: bool,
    pub dash: Option<[f32; 2]>,
}

/// The directions of travel at the two ends of a piece.
#[derive(Clone, Copy)]
struct Directions {
    start: Vec2,
    end: Vec2,
}

/// One part of a stroked line.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Piece {
    Line {
        from: Vec2,
        to: Vec2,
    },
    /// A quarter circle, or less, from one point to another around a centre.
    Arc {
        from: Vec2,
        to: Vec2,
        center: Vec2,
    },
}

impl Piece {
    fn length(&self) -> f32 {
        match *self {
            Self::Line { from: a, to: b } => path::len(path::sub(b, a)),
            Self::Arc { from, to, center } => {
                let (a, b) = (path::sub(from, center), path::sub(to, center));
                let (along, across) = (path::dot(a, b), path::cross(a, b).abs());
                let angle = if along.abs() <= across * 1e-4 {
                    FRAC_PI_2
                } else {
                    across.atan2(along)
                };
                path::len(a) * angle
            }
        }
    }

    fn directions(&self) -> Directions {
        match *self {
            Self::Line { from: a, to: b } => {
                let d = path::unit(path::sub(b, a));
                Directions { start: d, end: d }
            }
            Self::Arc { from, to, center } => {
                let (a, b) = (path::sub(from, center), path::sub(to, center));
                let turn = path::cross(a, b).signum();
                let tangent = |r: Vec2| path::unit([-r[1] * turn, r[0] * turn]);
                Directions {
                    start: tangent(a),
                    end: tangent(b),
                }
            }
        }
    }
}

/// A direction as a 16-bit fraction of a turn. Arrows run level or upright, which needs no arithmetic.
fn pack_direction(d: Vec2) -> u32 {
    if d[1].abs() < 1e-6 {
        return if d[0] >= 0.0 { 0 } else { 0x8000 };
    }
    if d[0].abs() < 1e-6 {
        return if d[1] >= 0.0 { 0x4000 } else { 0xc000 };
    }
    let turn = d[1].atan2(d[0]) / TAU;
    (path::nearest(turn * 65536.0) & 0xffff) as u32
}

pub(crate) fn rgba(r: u8, g: u8, b: u8, a: f64) -> u32 {
    u32::from_le_bytes([r, g, b, (a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8])
}

pub(crate) fn alpha_of(color: u32) -> u32 {
    color >> 24
}

#[derive(Default, Debug)]
pub(crate) struct Recorder {
    pub instances: Vec<Instance>,
    pub batches: Vec<Batch>,
    stack: Vec<[f32; 4]>,
    /// What shows: left, top, right, bottom.
    clip: [f32; 4],
    packed: [i16; 4],
    size: [f32; 2],
}

impl Recorder {
    pub(crate) fn begin(&mut self, width: f32, height: f32) {
        self.instances.clear();
        self.batches.clear();
        self.batches.push(Batch {
            picture: NO_PICTURE,
            start: 0,
        });
        self.stack.clear();
        self.size = [width, height];
        self.clip = [0.0, 0.0, width, height];
        self.packed = UNCLIPPED;
    }

    pub(crate) fn depth(&self) -> usize {
        self.stack.len()
    }

    pub(crate) fn clip(&mut self, to: [f32; 4]) {
        self.stack.push(self.clip);
        let c = self.clip;
        self.clip = [
            c[0].max(to[0]),
            c[1].max(to[1]),
            c[2].min(to[2]),
            c[3].min(to[3]),
        ];
        self.pack_clip();
    }

    pub(crate) fn unclip(&mut self) {
        if let Some(c) = self.stack.pop() {
            self.clip = c;
            self.pack_clip();
        }
    }

    fn pack_clip(&mut self) {
        let q = |v: f32| path::nearest(v * 4.0).clamp(-32767, 32767) as i16;
        self.packed = if self.stack.is_empty() {
            UNCLIPPED
        } else {
            let c = self.clip;
            [q(c[0]), q(c[1]), q(c[2].max(c[0])), q(c[3].max(c[1]))]
        };
    }

    /// Whether anything inside these bounds can show.
    pub(crate) fn shows(&self, min: Vec2, max: Vec2) -> bool {
        let c = self.clip;
        max[0] > c[0] - 1.0
            && max[1] > c[1] - 1.0
            && min[0] < c[2] + 1.0
            && min[1] < c[3] + 1.0
            && c[2] > c[0]
            && c[3] > c[1]
    }

    /// Whether these bounds are wholly in view.
    pub(crate) fn contains(&self, min: Vec2, max: Vec2) -> bool {
        let c = self.clip;
        min[0] >= c[0] && min[1] >= c[1] && max[0] <= c[2] && max[1] <= c[3]
    }

    #[inline]
    pub(crate) fn push(&mut self, kind: u32, a: [f32; 4], b: [f32; 4], color: u32, aux: u32) {
        self.instances.push(Instance {
            a,
            b,
            color,
            aux,
            kind,
            clip: self.packed,
        });
    }

    /// Makes `picture` the one that is bound from here on.
    pub(crate) fn use_picture(&mut self, picture: u32) {
        let start = self.instances.len() as u32;
        match self.batches.last_mut() {
            Some(b) if b.picture == picture => {}
            Some(b) if b.picture == NO_PICTURE => b.picture = picture,
            _ => self.batches.push(Batch { picture, start }),
        }
    }

    /// A rectangle, rounded box, ellipse or cylinder: `bounds` is its path, `radius` the corner or lid radius.
    pub(crate) fn boxed(
        &mut self,
        shape: u32,
        bounds: [f32; 4],
        radius: f32,
        fill: u32,
        pen: Option<Pen>,
    ) {
        let half = pen.map_or(0.0, |p| p.half);
        let [x0, y0, x1, y1] = bounds;
        if !self.shows([x0 - half, y0 - half], [x1 + half, y1 + half]) {
            return;
        }
        let dash = pen.and_then(|p| p.dash).unwrap_or([0.0; 2]);
        let round = if pen.is_some_and(|p| p.round) {
            flag::ROUND
        } else {
            0
        };
        self.push(
            shape | round,
            bounds,
            [radius, half, dash[0], dash[1]],
            fill,
            pen.map_or(0, |p| p.color),
        );
    }

    /// A convex polygon of three or four corners. Edges named in `cuts` are inside a larger shape: not outlined or
    /// softened, and meeting the other part exactly.
    pub(crate) fn polygon(&mut self, points: &[Vec2], cuts: u32, fill: u32, pen: Option<Pen>) {
        let n = points.len().min(4);
        if n < 3 {
            return;
        }
        let mut v = [points[n - 1]; 4];
        v[..n].copy_from_slice(&points[..n]);
        let mut twice_area = 0.0;
        for i in 0..4 {
            twice_area += path::cross(v[i], v[(i + 1) % 4]);
        }
        // With no outline, a polygon with no area shows nothing.
        if pen.is_none() && twice_area.abs() < 0.01 {
            return;
        }
        let mut cuts = cuts;
        if twice_area < 0.0 {
            // The shader expects corners to run clockwise on screen.
            v.reverse();
            let mut turned = 0;
            for i in 0..4 {
                if cuts & (1 << i) != 0 {
                    turned |= 1 << ((6 - i) % 4);
                }
            }
            cuts = turned;
        }
        let half = pen.map_or(0.0, |p| p.half);
        let (mut min, mut max) = (v[0], v[0]);
        for p in &v[1..] {
            min = [min[0].min(p[0]), min[1].min(p[1])];
            max = [max[0].max(p[0]), max[1].max(p[1])];
        }
        // How far a sharp corner of the outline reaches, in half widths.
        let mut reach = 1.0f32;
        if pen.is_some() {
            for i in 0..n {
                let a = path::unit(path::sub(points[i], points[(i + n - 1) % n]));
                let b = path::unit(path::sub(points[(i + 1) % n], points[i]));
                reach = reach.max((2.0 / (1.0 + path::dot(a, b)).max(0.02)).sqrt());
            }
        }
        let reach = reach.ceil().min(10.0);
        let pad = half * reach + 1.0;
        if !self.shows(path::sub(min, [pad, pad]), path::add(max, [pad, pad])) {
            return;
        }
        let extra = ((half * 256.0).round().min(65535.0) as u32)
            | ((cuts & 0xf) << 16)
            | ((reach as u32) << 20);
        let round = if pen.is_some_and(|p| p.round) {
            flag::ROUND
        } else {
            0
        };
        self.push(
            kind::POLY | round | (extra << 8),
            [v[0][0], v[0][1], v[1][0], v[1][1]],
            [v[2][0], v[2][1], v[3][0], v[3][1]],
            fill,
            pen.map_or(0, |p| p.color),
        );
    }

    /// A line made of straight pieces and arcs. Where two pieces meet, each draws its own side of the line halving
    /// the angle between them, so that a see-through line has no darker spots.
    pub(crate) fn stroke(&mut self, pieces: &[Piece], closed: bool, pen: Pen) {
        let n = pieces.len();
        if n == 0 || pen.half <= 0.0 || alpha_of(pen.color) == 0 {
            return;
        }
        // The direction halving a joint, if there is a joint.
        let joint = |out: Vec2, into: Vec2| {
            if out == into {
                return Some(pack_direction(out));
            }
            let sum = path::add(out, into);
            // Turning straight back leaves nothing to halve.
            (path::len(sum) >= 0.1).then(|| pack_direction(path::unit(sum)))
        };
        let first = pieces[0].directions();
        let mut current = first;
        let mut before = if closed {
            joint(pieces[n - 1].directions().end, first.start)
        } else {
            None
        };
        let dash = pen.dash.unwrap_or([0.0; 2]);
        let pad = pen.half * 10.0 + 1.0;
        let mut travelled = 0.0;
        for (i, piece) in pieces.iter().enumerate() {
            let next = match pieces.get(i + 1) {
                Some(p) => Some(p.directions()),
                None => closed.then_some(first),
            };
            let after = next.and_then(|d| joint(current.end, d.start));
            let mut flags = 0;
            if before.is_some() {
                flags |= flag::JOINT0;
            }
            if after.is_some() {
                flags |= flag::JOINT1;
            }
            if pen.round {
                flags |= flag::ROUND0 | flag::ROUND1;
            }
            let b = [pen.half, dash[0], dash[1], travelled];
            let aux = before.unwrap_or(0) | (after.unwrap_or(0) << 16);
            if pen.dash.is_some() {
                travelled += piece.length();
            }
            before = after;
            current = next.unwrap_or(current);
            match *piece {
                Piece::Line { from: p, to: q } => {
                    if self.shows(
                        [p[0].min(q[0]) - pad, p[1].min(q[1]) - pad],
                        [p[0].max(q[0]) + pad, p[1].max(q[1]) + pad],
                    ) {
                        self.push(
                            kind::LINE | flags,
                            [p[0], p[1], q[0], q[1]],
                            b,
                            pen.color,
                            aux,
                        );
                    }
                }
                Piece::Arc { from, to, center } => {
                    let radius = path::len(path::sub(from, center));
                    if self.shows(
                        path::sub(center, [radius + pad, radius + pad]),
                        path::add(center, [radius + pad, radius + pad]),
                    ) {
                        // The centre is found again from the ends: it is on one side of the line between them.
                        let half_chord = path::mul(path::sub(to, from), 0.5);
                        let middle = path::add(from, half_chord);
                        let side =
                            path::dot(path::sub(center, middle), [-half_chord[1], half_chord[0]])
                                > 0.0;
                        self.push(
                            kind::ARC | flags | (u32::from(side) << 8),
                            [from[0], from[1], to[0], to[1]],
                            b,
                            pen.color,
                            aux,
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn triangle(&mut self, p: [Vec2; 3], cover: [u8; 3], color: u32) {
        let min = [
            p[0][0].min(p[1][0]).min(p[2][0]),
            p[0][1].min(p[1][1]).min(p[2][1]),
        ];
        let max = [
            p[0][0].max(p[1][0]).max(p[2][0]),
            p[0][1].max(p[1][1]).max(p[2][1]),
        ];
        if !self.shows(min, max) {
            return;
        }
        let extra = u32::from(cover[0]) | (u32::from(cover[1]) << 8) | (u32::from(cover[2]) << 16);
        self.push(
            kind::TRIANGLE | (extra << 8),
            [p[0][0], p[0][1], p[1][0], p[1][1]],
            [p[2][0], p[2][1], 0.0, 0.0],
            color,
            0,
        );
    }
}
