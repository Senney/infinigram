//! What the diagram is drawn with: a small set of shapes and text, in window units (points, y down).
//!
//! `infinigram-scene` calls a [`Surface`]. The GPU, SVG export and tests each implement it, so all of them show the same
//! picture. Coordinates are `f64` here. The scene keeps them near the screen, so a surface may turn them into `f32`.

pub mod svg;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

pub const fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub const fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> Pt {
        pt(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

/// An opaque sRGB colour. How see-through something is goes in `alpha` beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    /// `0xc8371e` for `#c8371e`.
    pub const fn hex(v: u32) -> Self {
        Self((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fill {
    pub color: Color,
    pub alpha: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ends {
    /// Flat ends and sharp corners.
    #[default]
    Butt,
    /// Round ends and corners.
    Round,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub alpha: f64,
    pub width: f64,
    pub ends: Ends,
    /// Lengths of a dash and of the gap after it.
    pub dash: Option<[f64; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(Pt),
    Line(Pt),
    /// A control point, then the end.
    Quad(Pt, Pt),
    /// Part of an upright ellipse, clockwise on screen: middle, radii, first and last angle in radians. A line joins it to
    /// what came before in the same piece.
    Arc {
        center: Pt,
        radii: Pt,
        from: f64,
        to: f64,
    },
    /// A rounded corner at the first point, towards the second, as canvas `arcTo` does. The corner is always a right angle.
    Corner {
        at: Pt,
        towards: Pt,
        radius: f64,
    },
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape<'a> {
    Rect(Rect),
    /// Never rounder than half the shorter side.
    Round(Rect, f64),
    /// Middle and radii.
    Ellipse(Pt, Pt),
    Path(&'a [Seg]),
}

/// One of the five bundled fonts. Characters that a font lacks come from the system's fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Face {
    /// Schibsted Grotesk at 400, 500 or 700.
    Sans,
    SansMedium,
    SansBold,
    /// JetBrains Mono at 400 or 600, without joined-up code symbols.
    Mono,
    MonoSemi,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// One line of text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Text<'a> {
    pub text: &'a str,
    pub face: Face,
    pub px: f64,
    /// `y` is the middle of the line, as with canvas `textBaseline = "middle"`.
    pub at: Pt,
    pub align: Align,
    /// Reads from bottom to top, centred on `at`.
    pub up: bool,
    pub fill: Fill,
}

/// Measures text the way it is drawn. The answer for one text grows in step with `px`, so it can be kept for any size.
pub trait Ruler {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64;

    /// Changes when texts measure differently than before, as when more fonts have arrived, so that what was kept
    /// from earlier widths can be thrown away.
    fn revision(&self) -> u64 {
        0
    }
}

pub trait Surface: Ruler {
    /// Fills first, then draws the outline.
    fn shape(&mut self, shape: Shape, fill: Option<Fill>, stroke: Option<Stroke>);
    fn text(&mut self, text: Text);
    /// A built-in icon: SVG path data on a 24 by 24 grid, drawn as round-ended lines 1.75 wide on that grid.
    fn icon(&mut self, path: &'static str, at: Pt, size: f64, color: Color, alpha: f64);
    /// Width and height of an imported picture, once it is ready. `src` is its data address, and `id` its name in the diagram.
    fn picture_size(&mut self, id: &str, src: &str) -> Option<(f64, f64)>;
    fn picture(&mut self, id: &str, src: &str, at: Rect, alpha: f64);
    /// Until the matching `unclip`, nothing shows outside this rectangle, or outside those around it.
    fn clip(&mut self, to: Rect);
    fn unclip(&mut self);
}
