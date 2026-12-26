//! A frame as a compact list of numbers. Crossing from WebAssembly to JavaScript for every drawing call would cost more
//! than the drawing, so the calls are written down here and a small loop in `web/main.js` plays them back in one go.

use std::collections::HashMap;

use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Ruler, Seg, Shape, Size, Stroke, Surface, Text,
};

/// What the browser has to answer.
pub trait Host {
    /// The canvas width of a text in a face at 100 pixels.
    fn measure(&mut self, text: &str, face: Face) -> f64;
    /// Width and height of a picture, once it has loaded. The first question about one starts loading it.
    fn picture_size(&mut self, id: &str, src: &str) -> Option<Size>;
}

/// The numbers that stand for each call. `web/main.js` has the same ones.
pub mod op {
    #![expect(missing_docs, reason = "each is named after the call it stands for")]
    pub const BEGIN: f64 = 0.0;
    pub const MOVE: f64 = 1.0;
    pub const LINE: f64 = 2.0;
    pub const QUAD: f64 = 3.0;
    pub const ARC: f64 = 4.0;
    pub const CORNER: f64 = 5.0;
    pub const CLOSE: f64 = 6.0;
    pub const ROUND: f64 = 7.0;
    pub const ELLIPSE: f64 = 8.0;
    pub const FILL: f64 = 9.0;
    pub const STROKE: f64 = 10.0;
    pub const FILL_RECT: f64 = 11.0;
    pub const TEXT: f64 = 12.0;
    pub const ICON: f64 = 13.0;
    pub const PICTURE: f64 = 14.0;
    pub const CLIP: f64 = 15.0;
    pub const UNCLIP: f64 = 16.0;
    /// A new string: its number, address and length in bytes. It comes before its first use.
    pub const STRING: f64 = 17.0;
    /// Every string is forgotten.
    pub const FORGET: f64 = 18.0;
}

/// Strings and widths kept before starting over, so that hours of zooming do not fill the memory.
const MOST_STRINGS: usize = 100_000;
const MOST_WIDTHS: usize = 200_000;

/// Writes drawing calls down for the browser's canvas.
#[derive(Debug)]
pub struct CanvasSurface<H> {
    /// What answers questions.
    pub host: H,
    list: Vec<f64>,
    /// Strings the other side has, by number. Their bytes stay where they are until forgotten.
    strings: HashMap<Box<str>, u32>,
    /// Widths at 100 pixels, for each face.
    widths: [HashMap<Box<str>, f64>; 5],
    kept: usize,
}

/// The number `web/main.js` knows a face by.
pub(crate) fn face_number(face: Face) -> u32 {
    match face {
        Face::Sans => 0,
        Face::SansMedium => 1,
        Face::SansBold => 2,
        Face::Mono => 3,
        Face::MonoSemi => 4,
    }
}

fn rgb(c: Color) -> f64 {
    f64::from(u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b))
}

impl<H: Host> CanvasSurface<H> {
    /// An empty list.
    pub fn new(host: H) -> Self {
        Self {
            host,
            list: Vec::new(),
            strings: HashMap::new(),
            widths: Default::default(),
            kept: 0,
        }
    }

    /// Starts the list of another frame.
    pub fn begin(&mut self) {
        self.list.clear();
        if self.strings.len() > MOST_STRINGS {
            self.strings.clear();
            self.list.push(op::FORGET);
        }
    }

    /// The calls since [`CanvasSurface::begin`].
    pub fn list(&self) -> &[f64] {
        &self.list
    }

    /// Measures everything again, as after a font has arrived.
    pub fn forget_widths(&mut self) {
        self.widths = Default::default();
        self.kept = 0;
    }

    fn put(&mut self, values: &[f64]) {
        self.list.extend_from_slice(values);
    }

    /// The number of a string, sending it first if it is new.
    fn string(&mut self, s: &str) -> f64 {
        if let Some(&number) = self.strings.get(s) {
            return f64::from(number);
        }
        let number = self.strings.len() as u32;
        let own: Box<str> = s.into();
        let at = own.as_ptr() as usize;
        self.list
            .extend_from_slice(&[op::STRING, f64::from(number), at as f64, own.len() as f64]);
        self.strings.insert(own, number);
        f64::from(number)
    }

    fn segment(&mut self, seg: Seg) {
        match seg {
            Seg::Move(p) => self.put(&[op::MOVE, p.x, p.y]),
            Seg::Line(p) => self.put(&[op::LINE, p.x, p.y]),
            Seg::Quad { control: c, to: p } => self.put(&[op::QUAD, c.x, c.y, p.x, p.y]),
            Seg::Arc {
                center: c,
                radii: r,
                from,
                to,
            } => self.put(&[op::ARC, c.x, c.y, r.x, r.y, from, to]),
            Seg::Corner {
                at,
                towards,
                radius,
            } => {
                self.put(&[op::CORNER, at.x, at.y, towards.x, towards.y, radius]);
            }
            Seg::Close => self.put(&[op::CLOSE]),
        }
    }
}

impl<H: Host> Ruler for CanvasSurface<H> {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        let kept = &mut self.widths[face_number(face) as usize];
        let at_100 = if let Some(&w) = kept.get(text) {
            w
        } else {
            let w = self.host.measure(text, face);
            if self.kept >= MOST_WIDTHS {
                self.forget_widths();
            }
            self.kept += 1;
            self.widths[face_number(face) as usize].insert(text.into(), w);
            w
        };
        // The hair of letter spacing that switches off joined-up code symbols does not grow with the size.
        let spacing = match face {
            Face::Mono | Face::MonoSemi => 0.01 * text.chars().count() as f64,
            _ => 0.0,
        };
        at_100 * px / 100.0 + spacing
    }
}

impl<H: Host> Surface for CanvasSurface<H> {
    fn shape(&mut self, shape: Shape<'_>, fill: Option<Fill>, stroke: Option<Stroke>) {
        if let (Shape::Rect(r), Some(f), None) = (shape, fill, stroke) {
            return self.put(&[op::FILL_RECT, r.x, r.y, r.w, r.h, rgb(f.color), f.alpha]);
        }
        self.put(&[op::BEGIN]);
        match shape {
            Shape::Rect(r) => self.put(&[op::ROUND, r.x, r.y, r.w, r.h, 0.0]),
            Shape::Round { rect: r, radius } => {
                self.put(&[op::ROUND, r.x, r.y, r.w, r.h, radius.max(0.0)]);
            }
            Shape::Ellipse {
                center: c,
                radii: r,
            } => self.put(&[op::ELLIPSE, c.x, c.y, r.x, r.y]),
            Shape::Path(segs) => {
                for &seg in segs {
                    self.segment(seg);
                }
            }
        }
        if let Some(f) = fill {
            self.put(&[op::FILL, rgb(f.color), f.alpha]);
        }
        if let Some(s) = stroke {
            let round = f64::from(u8::from(s.ends == Ends::Round));
            let [on, off] = s.dash.unwrap_or([0.0, 0.0]);
            self.put(&[op::STROKE, rgb(s.color), s.alpha, s.width, round, on, off]);
        }
    }

    fn text(&mut self, t: Text<'_>) {
        let s = self.string(t.text);
        let align = match t.align {
            Align::Left => 0.0,
            Align::Center => 1.0,
            Align::Right => 2.0,
        };
        self.put(&[
            op::TEXT,
            s,
            f64::from(face_number(t.face)),
            t.px,
            t.at.x,
            t.at.y,
            align,
            f64::from(u8::from(t.up)),
            rgb(t.fill.color),
            t.fill.alpha,
        ]);
    }

    fn icon(&mut self, path: &'static str, at: Pt, size: f64, color: Color, alpha: f64) {
        let s = self.string(path);
        self.put(&[op::ICON, s, at.x, at.y, size, rgb(color), alpha]);
    }

    fn picture_size(&mut self, id: &str, src: &str) -> Option<Size> {
        self.host.picture_size(id, src)
    }

    fn picture(&mut self, id: &str, _src: &str, at: Rect, alpha: f64) {
        let s = self.string(id);
        self.put(&[op::PICTURE, s, at.x, at.y, at.w, at.h, alpha]);
    }

    fn clip(&mut self, to: Rect) {
        self.put(&[op::CLIP, to.x, to.y, to.w, to.h]);
    }

    fn unclip(&mut self) {
        self.put(&[op::UNCLIP]);
    }
}
