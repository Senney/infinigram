//! What each shape is: its outline, where arrows meet it, and where its name and icon go. Ported from
//! `src/shapes.ts`. A new shape needs only an entry here, and a row in `library.rs` to offer it in the panel.

use std::f64::consts::PI;

use crate::model::Shape;
use infinigram_draw::{Pt, Rect, Seg, pt};

/// One side of a rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectSide {
    /// The left one.
    Left,
    /// The right one.
    Right,
    /// The upper one.
    Top,
    /// The lower one.
    Bottom,
}

/// The outline of a shape, in the simplest form a surface can draw it in.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    /// A rectangle with rounded corners of this radius.
    Round(Rect, f64),
    /// Middle and radii.
    Ellipse(Pt, Pt),
    /// Any other outline.
    Path(Vec<Seg>),
}

/// All that depends on the shape of a box.
#[derive(Debug)]
pub struct ShapeDef {
    /// The outline for a box in this rectangle.
    pub outline: fn(Rect) -> Outline,
    /// One more line, drawn over the outline.
    pub detail: Option<fn(Rect) -> Outline>,
    /// Only an icon with its name below, so there is no outline to draw.
    pub bare: bool,
    /// Arrows aim for the middle of a side, because the outline is further off elsewhere.
    pub mid: bool,
    /// How far the outline is inside its rectangle, on one side of it. The number goes from -1 to 1, from the left or
    /// the top.
    pub inset: Option<fn(Rect, RectSide, f64) -> f64>,
    /// The name and description are centred.
    pub center: bool,
    /// How far down the name is, as a part of the height: with an icon, with only a description, and alone.
    pub name: [f64; 3],
    /// The top left corner of its icon, of the size given.
    pub icon: fn(Rect, f64) -> Pt,
    /// The widest that the name and the description can be, as a part of the width.
    pub room: Option<[f64; 2]>,
    /// Its width in pixels when it is placed by hand.
    pub placed: Option<f64>,
    /// Its width next to that of others when an AI app places it.
    pub scale: Option<f64>,
}

fn polygon(pts: &[Pt]) -> Outline {
    let mut path = Vec::with_capacity(pts.len() + 1);
    path.extend(
        pts.iter()
            .enumerate()
            .map(|(i, &p)| if i == 0 { Seg::Move(p) } else { Seg::Line(p) }),
    );
    path.push(Seg::Close);
    Outline::Path(path)
}

fn sideways(side: RectSide) -> bool {
    matches!(side, RectSide::Left | RectSide::Right)
}

/// Half the size of the rectangle, from a side to the middle.
fn deep(r: Rect, side: RectSide) -> f64 {
    (if sideways(side) { r.w } else { r.h }) / 2.0
}

fn corner(r: Rect) -> f64 {
    (r.w * 0.16).min(r.h * 0.4)
}

fn slope(r: Rect) -> f64 {
    (r.w * 0.12).min(r.h * 0.4)
}

fn rim(r: Rect) -> f64 {
    r.h * 0.09
}

fn rounded(r: Rect) -> Outline {
    Outline::Round(r, 10f64.min(r.w * 0.03))
}

/// A box without a shape: a rectangle.
pub static PLAIN: ShapeDef = ShapeDef {
    outline: rounded,
    detail: None,
    bare: false,
    mid: false,
    inset: None,
    center: false,
    name: [0.45, 0.3, 0.3],
    icon: |r, _| pt(r.x + r.w * 0.07, r.y + r.h * 0.11),
    room: None,
    placed: None,
    scale: None,
};

const CENTERED: ShapeDef = ShapeDef {
    outline: rounded,
    detail: None,
    bare: false,
    mid: true,
    inset: None,
    center: true,
    name: [0.56, 0.42, 0.5],
    icon: |r, m| pt(r.x + (r.w - m) / 2.0, r.y + r.h * 0.2),
    room: None,
    placed: None,
    scale: None,
};

static PILL: ShapeDef = ShapeDef {
    outline: |r| Outline::Round(r, r.w.min(r.h) / 2.0),
    inset: Some(|r, side, at| {
        let round = r.w.min(r.h) / 2.0;
        let half = (if sideways(side) { r.h } else { r.w }) / 2.0;
        let over = 0f64.max(at.abs() * half - (half - round));
        round - 0f64.max(round * round - over * over).sqrt()
    }),
    ..CENTERED
};

static ELLIPSE: ShapeDef = ShapeDef {
    outline: |r| Outline::Ellipse(r.center(), pt(r.w / 2.0, r.h / 2.0)),
    inset: Some(|r, side, at| deep(r, side) * (1.0 - (1.0 - at * at).sqrt())),
    ..CENTERED
};

static DIAMOND: ShapeDef = ShapeDef {
    outline: |Rect { x, y, w, h }| {
        polygon(&[
            pt(x + w / 2.0, y),
            pt(x + w, y + h / 2.0),
            pt(x + w / 2.0, y + h),
            pt(x, y + h / 2.0),
        ])
    },
    inset: Some(|r, side, at| deep(r, side) * at.abs()),
    room: Some([0.66, 0.5]),
    ..CENTERED
};

static HEXAGON: ShapeDef = ShapeDef {
    outline: |r| {
        let Rect { x, y, w, h } = r;
        let d = corner(r);
        polygon(&[
            pt(x + d, y),
            pt(x + w - d, y),
            pt(x + w, y + h / 2.0),
            pt(x + w - d, y + h),
            pt(x + d, y + h),
            pt(x, y + h / 2.0),
        ])
    },
    inset: Some(|r, side, at| {
        if sideways(side) {
            corner(r) * at.abs()
        } else {
            0.0
        }
    }),
    ..CENTERED
};

static SLANT: ShapeDef = ShapeDef {
    outline: |r| {
        let Rect { x, y, w, h } = r;
        let d = slope(r);
        polygon(&[
            pt(x + d, y),
            pt(x + w, y),
            pt(x + w - d, y + h),
            pt(x, y + h),
        ])
    },
    // Its sides lean, so even their middles are off the rectangle.
    inset: Some(|r, side, at| {
        if sideways(side) {
            (slope(r)
                * (if side == RectSide::Left {
                    1.0 - at
                } else {
                    1.0 + at
                }))
                / 2.0
        } else {
            0.0
        }
    }),
    ..CENTERED
};

static CYLINDER: ShapeDef = ShapeDef {
    outline: |r| {
        let Rect { x, y, w, h } = r;
        let e = rim(r);
        Outline::Path(vec![
            Seg::Arc {
                center: pt(x + w / 2.0, y + e),
                radii: pt(w / 2.0, e),
                from: PI,
                to: 2.0 * PI,
            },
            Seg::Line(pt(x + w, y + h - e)),
            Seg::Arc {
                center: pt(x + w / 2.0, y + h - e),
                radii: pt(w / 2.0, e),
                from: 0.0,
                to: PI,
            },
            Seg::Close,
        ])
    },
    detail: Some(|r| {
        let e = rim(r);
        Outline::Path(vec![Seg::Arc {
            center: pt(r.x + r.w / 2.0, r.y + e),
            radii: pt(r.w / 2.0, e),
            from: 0.0,
            to: PI,
        }])
    }),
    bare: false,
    mid: false,
    inset: None,
    center: false,
    name: [0.45, 0.36, 0.36],
    icon: |r, m| pt(r.x + r.w * 0.93 - m, r.y + r.h * 0.24),
    room: None,
    placed: None,
    scale: None,
};

static ICON: ShapeDef = ShapeDef {
    bare: true,
    name: [0.86, 0.86, 0.86],
    placed: Some(96.0),
    scale: Some(0.5),
    ..CENTERED
};

/// What a shape is. None, or one that is not known here, is a rectangle.
#[must_use]
pub fn shape_of(shape: Option<Shape>) -> &'static ShapeDef {
    match shape {
        Some(Shape::Pill) => &PILL,
        Some(Shape::Ellipse) => &ELLIPSE,
        Some(Shape::Diamond) => &DIAMOND,
        Some(Shape::Hexagon) => &HEXAGON,
        Some(Shape::Slant) => &SLANT,
        Some(Shape::Cylinder) => &CYLINDER,
        Some(Shape::Icon) => &ICON,
        Some(Shape::Other) | None => &PLAIN,
    }
}
