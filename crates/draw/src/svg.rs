//! Records drawing calls as SVG, the same text that the TypeScript app wrote for the same calls, so that picture export uses
//! exactly the same drawing as the screen.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Ruler, Seg, Shape, Size, Stroke, Surface, Text,
};

/// `v.toFixed(places)`: the nearest number with that many decimals, a tie going away from zero.
fn to_fixed(value: f64, places: i32) -> String {
    // Only a number with few enough binary places can be exactly halfway, and then it is this odd number of halves.
    let halves = value * f64::from(1 << (places + 1));
    let scale = 10f64.powi(places);
    if halves == halves.trunc() && halves.abs() < 1e15 && (halves as i64) % 2 != 0 {
        let up = (value.abs() * scale + 0.5).floor() / scale;
        let sign = if value < 0.0 { "-" } else { "" };
        return format!("{sign}{up:.*}", places as usize);
    }
    format!("{value:.*}", places as usize)
}

/// Writes `+v.toFixed(places)`, as JavaScript writes a number.
fn rounded(out: &mut String, value: f64, places: i32) {
    // Numbers this large have no decimals, and JavaScript writes very large ones with an exponent.
    if value.abs() >= 1e15 {
        if value.abs() >= 1e21 {
            let written = format!("{value:e}");
            out.push_str(&written.replace('e', "e+").replace("e+-", "e-"));
        } else {
            let _ = write!(out, "{value}");
        }
        return;
    }
    let written = to_fixed(value, places);
    let written = if written.contains('.') {
        written.trim_end_matches('0').trim_end_matches('.')
    } else {
        &written
    };
    out.push_str(if written == "-0" { "0" } else { written });
}

fn number(out: &mut String, value: f64) {
    rounded(out, value, 2);
}

/// Numbers with a space between.
fn numbers(out: &mut String, values: &[f64]) {
    for (i, &v) in values.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        number(out, v);
    }
}

fn escape(out: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' | '<' | '>' | '"' | '\'' => {
                let _ = write!(out, "&#{};", u32::from(character));
            }
            '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            _ => out.push(character),
        }
    }
}

fn color(out: &mut String, color: Color) {
    // Black is only used for the shadow of a card, which the TypeScript app writes short.
    if color == Color::hex(0x000000) {
        out.push_str("#000");
    } else {
        let _ = write!(out, "#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
    }
}

fn opacity(out: &mut String, alpha: f64) {
    if alpha < 1.0 {
        out.push_str(" opacity=\"");
        number(out, alpha);
        out.push('"');
    }
}

/// Which of the two arcs between two points, as SVG's large-arc flag says it.
#[derive(Clone, Copy)]
enum ArcSize {
    Small,
    Large,
}

/// Which way round an arc goes on screen, as SVG's sweep flag says it.
#[derive(Clone, Copy)]
enum Sweep {
    Counterclockwise,
    Clockwise,
}

/// The path being put together.
#[derive(Default, Debug)]
struct PathData {
    d: String,
    /// Where the pen is, for rounding corners.
    at: Pt,
}

impl PathData {
    fn clear(&mut self) {
        self.d.clear();
        self.at = Pt::default();
    }

    fn command(&mut self, letter: char, values: &[f64]) {
        self.d.push(letter);
        numbers(&mut self.d, values);
    }

    fn move_to(&mut self, p: Pt) {
        self.command('M', &[p.x, p.y]);
        self.at = p;
    }

    fn line_to(&mut self, p: Pt) {
        let letter = if self.d.is_empty() { 'M' } else { 'L' };
        self.command(letter, &[p.x, p.y]);
        self.at = p;
    }

    fn arc(&mut self, radii: Pt, size: ArcSize, sweep: Sweep, to: Pt) {
        self.d.push('A');
        numbers(&mut self.d, &[radii.x, radii.y]);
        let _ = write!(self.d, " 0 {} {} ", size as u8, sweep as u8);
        numbers(&mut self.d, &[to.x, to.y]);
    }

    fn corner(&mut self, at: Pt, towards: Pt, radius: f64) {
        // Only used for right-angled corners, where the curve starts and ends r away from the corner.
        let from = self.at;
        let or_one = |v: f64| if v == 0.0 || v.is_nan() { 1.0 } else { v };
        let back = or_one((from.x - at.x).hypot(from.y - at.y));
        let onward = or_one((towards.x - at.x).hypot(towards.y - at.y));
        self.line_to(Pt {
            x: at.x + ((from.x - at.x) / back) * radius,
            y: at.y + ((from.y - at.y) / back) * radius,
        });
        let end = Pt {
            x: at.x + ((towards.x - at.x) / onward) * radius,
            y: at.y + ((towards.y - at.y) / onward) * radius,
        };
        let turn =
            if (at.x - from.x) * (towards.y - at.y) - (at.y - from.y) * (towards.x - at.x) > 0.0 {
                Sweep::Clockwise
            } else {
                Sweep::Counterclockwise
            };
        self.arc(
            Pt {
                x: radius,
                y: radius,
            },
            ArcSize::Small,
            turn,
            end,
        );
        self.at = end;
    }

    fn round_rect(&mut self, rect: Rect, radius: f64) {
        let Rect { x, y, w, h } = rect;
        let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
        let radii = Pt {
            x: radius,
            y: radius,
        };
        let to = |x: f64, y: f64| Pt { x, y };
        self.command('M', &[x + radius, y]);
        self.command('H', &[x + w - radius]);
        self.arc(
            radii,
            ArcSize::Small,
            Sweep::Clockwise,
            to(x + w, y + radius),
        );
        self.command('V', &[y + h - radius]);
        self.arc(
            radii,
            ArcSize::Small,
            Sweep::Clockwise,
            to(x + w - radius, y + h),
        );
        self.command('H', &[x + radius]);
        self.arc(
            radii,
            ArcSize::Small,
            Sweep::Clockwise,
            to(x, y + h - radius),
        );
        self.command('V', &[y + radius]);
        self.arc(radii, ArcSize::Small, Sweep::Clockwise, to(x + radius, y));
        self.d.push('Z');
    }

    fn ellipse(&mut self, center: Pt, radii: Pt, from: f64, to: f64) {
        let on = |a: f64| Pt {
            x: center.x + radii.x * a.cos(),
            y: center.y + radii.y * a.sin(),
        };
        let start = on(from);
        let letter = if !self.d.is_empty() && !self.d.ends_with('Z') {
            'L'
        } else {
            'M'
        };
        self.command(letter, &[start.x, start.y]);
        let arc = |p: &mut Self, a: f64, b: f64| {
            // A renderer works out the centre from the ends, all rounded. For half an ellipse the last digit of a radius
            // that is too large moves the centre by pixels. One that is too small is made to fit.
            let half = (b - a - PI).abs() < 1e-6;
            let by = if half { 0.012 } else { 0.0 };
            let radii = Pt {
                x: (radii.x - by).max(0.0),
                y: (radii.y - by).max(0.0),
            };
            let size = if b - a > PI + 1e-6 {
                ArcSize::Large
            } else {
                ArcSize::Small
            };
            p.arc(radii, size, Sweep::Clockwise, on(b));
        };
        if to - from >= 2.0 * PI - 1e-6 {
            arc(self, from, from + PI);
            arc(self, from + PI, from + 2.0 * PI);
        } else {
            arc(self, from, to);
        }
    }

    fn set(&mut self, shape: Shape<'_>) {
        self.clear();
        match shape {
            Shape::Rect(r) => {
                self.move_to(Pt { x: r.x, y: r.y });
                self.line_to(Pt {
                    x: r.right(),
                    y: r.y,
                });
                self.line_to(Pt {
                    x: r.right(),
                    y: r.bottom(),
                });
                self.line_to(Pt {
                    x: r.x,
                    y: r.bottom(),
                });
                self.d.push('Z');
            }
            Shape::Round { rect: r, radius } => self.round_rect(r, radius),
            Shape::Ellipse {
                center: c,
                radii: r,
            } => self.ellipse(c, r, 0.0, 2.0 * PI),
            Shape::Path(segs) => {
                for &seg in segs {
                    match seg {
                        Seg::Move(p) => self.move_to(p),
                        Seg::Line(p) => self.line_to(p),
                        Seg::Quad { control: c, to: p } => {
                            self.command('Q', &[c.x, c.y, p.x, p.y]);
                            self.at = p;
                        }
                        Seg::Arc {
                            center,
                            radii,
                            from,
                            to,
                        } => self.ellipse(center, radii, from, to),
                        Seg::Corner {
                            at,
                            towards,
                            radius,
                        } => self.corner(at, towards, radius),
                        Seg::Close => self.d.push('Z'),
                    }
                }
            }
        }
    }
}

/// A [`Surface`] that writes SVG. Text is measured by the [`Ruler`] it is given.
#[derive(Debug)]
pub struct SvgSurface<R: Ruler> {
    w: f64,
    h: f64,
    ruler: R,
    out: String,
    path: PathData,
    clips: u32,
    pictures: HashMap<String, Size>,
}

impl<R: Ruler> SvgSurface<R> {
    /// An empty picture of this size. The app rounds the window's size to whole numbers.
    pub fn new(w: f64, h: f64, ruler: R) -> Self {
        Self {
            w,
            h,
            ruler,
            out: String::new(),
            path: PathData::default(),
            clips: 0,
            pictures: HashMap::new(),
        }
    }

    /// The natural size of an imported picture, which decides how it is placed. A picture without one is left out.
    pub fn set_picture_size(&mut self, id: impl Into<String>, size: Size) {
        self.pictures.insert(id.into(), size);
    }

    /// The finished file, with `style` in a style block when it is not empty. See [`font_css`].
    pub fn into_svg(self, style: &str) -> String {
        let mut out = String::with_capacity(self.out.len() + style.len() + 200);
        out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 ");
        numbers(&mut out, &[self.w, self.h]);
        out.push_str("\" width=\"");
        number(&mut out, self.w);
        out.push_str("\" height=\"");
        number(&mut out, self.h);
        out.push_str("\">");
        if !style.is_empty() {
            let _ = write!(out, "<style>{style}</style>");
        }
        out.push('\n');
        // Every element ends with a line break, and the last one serves the closing tag.
        out.push_str(&self.out);
        if self.out.is_empty() {
            out.push('\n');
        }
        out.push_str("</svg>\n");
        out
    }

    fn filled(&mut self, fill: Fill) {
        self.out.push_str("<path d=\"");
        self.out.push_str(&self.path.d);
        self.out.push_str("\" fill=\"");
        color(&mut self.out, fill.color);
        self.out.push('"');
        opacity(&mut self.out, fill.alpha);
        self.out.push_str("/>\n");
    }

    fn line_look(&mut self, stroke: Stroke) {
        color(&mut self.out, stroke.color);
        self.out.push_str("\" stroke-width=\"");
        number(&mut self.out, stroke.width);
        let (cap, join) = match stroke.ends {
            Ends::Butt => ("butt", "miter"),
            Ends::Round => ("round", "round"),
        };
        let _ = write!(
            self.out,
            "\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\""
        );
    }

    fn stroked(&mut self, stroke: Stroke) {
        self.out.push_str("<path d=\"");
        self.out.push_str(&self.path.d);
        self.out.push_str("\" fill=\"none\" stroke=\"");
        self.line_look(stroke);
        if let Some(dash) = stroke.dash {
            self.out.push_str(" stroke-dasharray=\"");
            numbers(&mut self.out, &dash);
            self.out.push('"');
        }
        opacity(&mut self.out, stroke.alpha);
        self.out.push_str("/>\n");
    }

    fn box_attrs(&mut self, bounds: Rect) {
        for (name, value) in [
            ("x", bounds.x),
            ("y", bounds.y),
            ("width", bounds.w),
            ("height", bounds.h),
        ] {
            let _ = write!(self.out, " {name}=\"");
            number(&mut self.out, value);
            self.out.push('"');
        }
    }
}

impl<R: Ruler> Ruler for SvgSurface<R> {
    fn width(&mut self, text: &str, face: Face, px: f64) -> f64 {
        self.ruler.width(text, face, px)
    }

    fn revision(&self) -> u64 {
        self.ruler.revision()
    }
}

impl<R: Ruler> Surface for SvgSurface<R> {
    fn shape(&mut self, shape: Shape<'_>, fill: Option<Fill>, stroke: Option<Stroke>) {
        if let Shape::Rect(r) = shape
            && let Some(fill) = fill
        {
            self.out.push_str("<rect");
            self.box_attrs(r);
            self.out.push_str(" fill=\"");
            color(&mut self.out, fill.color);
            self.out.push('"');
            opacity(&mut self.out, fill.alpha);
            self.out.push_str("/>\n");
            if let Some(stroke) = stroke {
                self.path.set(shape);
                self.stroked(stroke);
            }
            return;
        }
        self.path.set(shape);
        if let Some(fill) = fill {
            self.filled(fill);
        }
        if let Some(stroke) = stroke {
            self.stroked(stroke);
        }
    }

    fn text(&mut self, text: Text<'_>) {
        if text
            .text
            .chars()
            .all(|c| c.is_whitespace() || c == '\u{feff}')
        {
            return;
        }
        let Text { at, px, face, .. } = text;
        if text.up {
            self.out.push_str("<g transform=\"rotate(-90 ");
            numbers(&mut self.out, &[at.x, at.y]);
            self.out.push_str(")\">\n");
        }
        let (family, weight) = match face {
            Face::Sans => (SANS, 400),
            Face::SansMedium => (SANS, 500),
            Face::SansBold => (SANS, 700),
            Face::Mono => (MONO, 400),
            Face::MonoSemi => (MONO, 600),
        };
        self.out.push_str("<text x=\"");
        number(&mut self.out, at.x);
        self.out.push_str("\" y=\"");
        number(&mut self.out, at.y);
        self.out.push_str("\" dy=\".34em\" font-family=\"");
        escape(&mut self.out, family);
        let _ = write!(
            self.out,
            "\" font-size=\"{}\" font-weight=\"{weight}\" fill=\"",
            to_fixed(px, 1)
        );
        color(&mut self.out, text.fill.color);
        self.out.push_str("\" xml:space=\"preserve\"");
        match if text.up { Align::Center } else { text.align } {
            Align::Center => self.out.push_str(" text-anchor=\"middle\""),
            Align::Right => self.out.push_str(" text-anchor=\"end\""),
            Align::Left => {}
        }
        opacity(&mut self.out, text.fill.alpha);
        self.out.push('>');
        escape(&mut self.out, text.text);
        self.out.push_str("</text>\n");
        if text.up {
            self.out.push_str("</g>\n");
        }
    }

    fn icon(&mut self, path: &'static str, at: Pt, size: f64, tint: Color, alpha: f64) {
        self.out.push_str("<path d=\"");
        self.out.push_str(path);
        self.out.push_str("\" transform=\"translate(");
        numbers(&mut self.out, &[at.x, at.y]);
        self.out.push_str(") scale(");
        rounded(&mut self.out, size / 24.0, 4);
        self.out.push_str(")\" fill=\"none\" stroke=\"");
        color(&mut self.out, tint);
        self.out.push_str(
            "\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"",
        );
        opacity(&mut self.out, alpha);
        self.out.push_str("/>\n");
    }

    fn picture_size(&mut self, id: &str, _src: &str) -> Option<Size> {
        self.pictures.get(id).copied()
    }

    fn picture(&mut self, _id: &str, src: &str, at: Rect, alpha: f64) {
        self.out.push_str("<image");
        self.box_attrs(at);
        self.out.push_str(" href=\"");
        escape(&mut self.out, src);
        self.out.push('"');
        opacity(&mut self.out, alpha);
        self.out.push_str("/>\n");
    }

    fn clip(&mut self, to: Rect) {
        self.clips += 1;
        let id = self.clips;
        self.path.set(Shape::Round {
            rect: to,
            radius: 0.0,
        });
        let _ = writeln!(
            self.out,
            "<clipPath id=\"clip{id}\"><path d=\"{}\"/></clipPath><g clip-path=\"url(#clip{id})\">",
            self.path.d
        );
    }

    fn unclip(&mut self) {
        self.out.push_str("</g>\n");
    }
}

const SANS: &str = "\"Schibsted Grotesk\",system-ui,sans-serif";
const MONO: &str = "\"JetBrains Mono\",ui-monospace,monospace";

fn base64(out: &mut String, data: &[u8]) {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for chunk in data.chunks(3) {
        let bits = chunk
            .iter()
            .enumerate()
            .fold(0u32, |bits, (i, &b)| bits | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(DIGITS[(bits >> (18 - 6 * i)) as usize & 63])
            } else {
                '='
            });
        }
    }
}

/// The bundled fonts as a style block for [`SvgSurface::into_svg`], so that an exported picture looks the same
/// anywhere.
#[must_use]
pub fn font_css() -> String {
    macro_rules! font {
        ($file:literal) => {
            include_bytes!(concat!("../../../assets/fonts/", $file))
        };
    }
    let faces: [(&str, u16, &[u8]); 5] = [
        (
            "Schibsted Grotesk",
            400,
            font!("schibsted-grotesk-latin-400-normal.woff2"),
        ),
        (
            "Schibsted Grotesk",
            500,
            font!("schibsted-grotesk-latin-500-normal.woff2"),
        ),
        (
            "Schibsted Grotesk",
            700,
            font!("schibsted-grotesk-latin-700-normal.woff2"),
        ),
        (
            "JetBrains Mono",
            400,
            font!("jetbrains-mono-latin-400-normal.woff2"),
        ),
        (
            "JetBrains Mono",
            600,
            font!("jetbrains-mono-latin-600-normal.woff2"),
        ),
    ];
    let mut out = String::new();
    for (family, weight, data) in faces {
        let _ = write!(
            out,
            "@font-face{{font-family:\"{family}\";font-weight:{weight};src:url(data:font/woff2;base64,"
        );
        base64(&mut out, data);
        out.push_str(")}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(v: f64) -> String {
        let mut s = String::new();
        number(&mut s, v);
        s
    }

    #[test]
    fn numbers_are_written_as_javascript_writes_them() {
        for (v, s) in [
            (0.125, "0.13"),
            (-0.125, "-0.13"),
            (2.375, "2.38"),
            (1.005, "1"),
            (-0.001, "0"),
            (-0.0, "0"),
            (12.0, "12"),
            (12.5, "12.5"),
            (-3000000000.25, "-3000000000.25"),
            (1e21, "1e+21"),
        ] {
            assert_eq!(written(v), s, "{v}");
        }
        assert_eq!(to_fixed(0.25, 1), "0.3");
        assert_eq!(to_fixed(13.0, 1), "13.0");
    }

    #[test]
    fn base64_pads() {
        let mut s = String::new();
        base64(&mut s, b"ab");
        assert_eq!(s, "YWI=");
    }
}
