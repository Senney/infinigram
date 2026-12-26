//! Draws what the layout worked out: the boxes on screen, their arrows and the labels.

use std::collections::HashMap;
use std::f64::consts::PI;

use infinigram_core::kinds::Tone;
use infinigram_core::links::Way;
use infinigram_core::model::{BoxId, Color as Pick, Diagram, End, Kind, Node, UNIT};
use infinigram_core::propose::Mark;
use infinigram_core::shapes::Outline;
use infinigram_core::{icons, kinds, library, links, shapes, util};
use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Ruler, Seg, Shape, Stroke, Surface, Text, pt, rect,
};

use crate::layout::{Arrow, Label, Layout, Layouter, Scene};
use crate::text::{Font, TextCache};
use crate::theme::{Look, Theme};
use crate::{text, theme};

/// The box whose text is being typed over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typing {
    /// Its words are left out, as the text box shows them.
    pub n: Option<BoxId>,
    /// A text box shows, so empty boxes give no hint.
    pub open: bool,
}

/// How to draw, apart from what the scene says.
#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    /// Light or dark.
    pub theme: Theme,
    /// What is being typed into.
    pub typing: Typing,
    /// Nothing can be changed, so empty boxes do not ask for anything.
    pub read_only: bool,
}

impl Style {
    /// Nothing being typed, in this theme.
    pub fn new(theme: Theme) -> Style {
        Style {
            theme,
            ..Style::default()
        }
    }
}

/// Draws scenes. Keep one for each window: what it has worked out for one frame is used again for the next.
#[derive(Default)]
pub struct Painter {
    layouter: Layouter,
    texts: TextCache,
    /// [`Ruler::revision`](infinigram_draw::Ruler::revision) of what `texts` was measured with.
    measured: u64,
    segs: Vec<Seg>,
}

/// A rounded box cut to just past the window, so that far-off corners of huge ones stay exact.
pub(crate) fn cut_rect(r: Rect, w: f64, h: f64) -> Rect {
    const PAST: f64 = 60.0;
    let x1 = r.x.max(-PAST);
    let y1 = r.y.max(-PAST);
    let x2 = (r.x + r.w).min(w + PAST);
    let y2 = (r.y + r.h).min(h + PAST);
    rect(x1, y1, (x2 - x1).max(0.0), (y2 - y1).max(0.0))
}

fn solid(color: Color, alpha: f64) -> Option<Fill> {
    Some(Fill { color, alpha })
}

fn line(color: Color, width: f64, alpha: f64, dash: Option<[f64; 2]>) -> Option<Stroke> {
    Some(Stroke {
        color,
        alpha,
        width,
        ends: Ends::Butt,
        dash,
    })
}

fn outline_of(s: &Look, width: f64, color: Color, alpha: f64) -> Option<Stroke> {
    line(color, width, alpha, s.dash.then_some([6.0, 4.0]))
}

fn draw_outline<S: Surface + ?Sized>(
    g: &mut S,
    outline: &Outline,
    fill: Option<Fill>,
    stroke: Option<Stroke>,
) {
    let shape = match outline {
        Outline::Round(r, radius) => Shape::Round(*r, *radius),
        Outline::Ellipse(c, r) => Shape::Ellipse(*c, *r),
        Outline::Path(segs) => Shape::Path(segs),
    };
    g.shape(shape, fill, stroke);
}

#[derive(Clone, Copy)]
struct Words {
    face: Face,
    px: f64,
    align: Align,
    color: Color,
    alpha: f64,
}

impl Words {
    fn new(face: Face, px: f64, color: Color, alpha: f64) -> Words {
        Words {
            face,
            px: text::round1(px),
            align: Align::Left,
            color,
            alpha,
        }
    }

    fn align(self, align: Align) -> Words {
        Words { align, ..self }
    }

    fn put<S: Surface + ?Sized>(self, g: &mut S, text: &str, x: f64, y: f64) {
        g.text(Text {
            text,
            face: self.face,
            px: self.px,
            at: pt(x, y),
            align: self.align,
            up: false,
            fill: Fill {
                color: self.color,
                alpha: self.alpha,
            },
        });
    }

    fn width<S: Surface + ?Sized>(self, g: &mut S, text: &str) -> f64 {
        g.width(text, self.face, self.px)
    }

    fn font(self) -> Font {
        Font {
            face: self.face,
            px: self.px,
        }
    }
}

/// How a suggested change is pointed out.
struct Sign {
    color: Pick,
    text: &'static str,
}

fn mark_sign(m: Mark) -> Sign {
    let (color, text) = match m {
        Mark::Add => (Pick::Green, "+"),
        Mark::Change => (Pick::Blue, "~"),
        Mark::Move => (Pick::Blue, "→"),
        Mark::Delete => (Pick::Red, "×"),
    };
    Sign { color, text }
}

fn mark_color(theme: Theme, m: Mark) -> Color {
    theme.pen(mark_sign(m).color).unwrap_or(Color(0, 0, 0))
}

/// Such as "4 components inside".
fn contents(d: &Diagram, n: &Node) -> Option<String> {
    /// The boxes of one type.
    #[derive(Clone, Copy)]
    struct Tally<'diagram> {
        kind: Kind,
        /// What the file calls a type that this version does not know.
        other: &'diagram str,
        many: usize,
    }
    const MOST: usize = 24;
    let none = Tally {
        kind: Kind::Other,
        other: "",
        many: 0,
    };
    let mut count = [none; MOST];
    let mut used = 0;
    for &q in n.kids() {
        let q = &d[q];
        if kinds::is_leaf(q.kind) {
            continue;
        }
        // A type from a later version goes by what the file calls it.
        let other = if q.kind == Kind::Other {
            q.extra("kind").and_then(|v| v.as_str()).unwrap_or("")
        } else {
            ""
        };
        match count[..used]
            .iter_mut()
            .find(|t| t.kind == q.kind && t.other == other)
        {
            Some(found) => found.many += 1,
            None if used < MOST => {
                count[used] = Tally {
                    kind: q.kind,
                    other,
                    many: 1,
                };
                used += 1;
            }
            None => {}
        }
    }
    // The most, and of equals the one that came first.
    let mut top: Option<Tally> = None;
    for &tally in &count[..used] {
        if top.is_none_or(|t| tally.many > t.many) {
            top = Some(tally);
        }
    }
    let Tally { kind, other, many } = top?;
    let label = if kind == Kind::Other {
        other
    } else {
        kinds::kind_of(kind).label
    };
    Some(format!(
        "{many} {} inside",
        library::plural(&label.to_lowercase(), many)
    ))
}

/// One frame being drawn.
struct Draw<'a, 's, S: Surface + ?Sized> {
    g: &'s mut S,
    scene: &'s Scene<'a>,
    style: &'s Style,
    layout: &'s Layout,
    texts: &'s mut TextCache,
    segs: &'s mut Vec<Seg>,
    /// How lines end and turn now. A sketch rounds them and only the next arrow ends them flat again, so outlines drawn
    /// in between are rounded too, as they are in the first app and its recordings.
    ends: Ends,
    /// Picture ids already looked up this frame.
    sizes: HashMap<&'a str, Option<(f64, f64)>>,
}

impl<'a, S: Surface + ?Sized> Draw<'a, '_, S> {
    fn tone(&self, t: Tone) -> Color {
        self.style.theme.tone(t)
    }

    fn held(&self, stroke: Option<Stroke>) -> Option<Stroke> {
        stroke.map(|s| Stroke {
            ends: self.ends,
            ..s
        })
    }

    /// The part of a rectangle that is near the window.
    fn cut(&self, r: Rect) -> Rect {
        cut_rect(r, self.scene.w, self.scene.h)
    }

    fn picture(&mut self, id: &str, r: Rect, alpha: f64) {
        let d = self.scene.d;
        let Some(asset) = d.assets().get(id) else {
            return;
        };
        let Some((key, a)) = d.assets().iter().find(|(k, _)| *k == id) else {
            return;
        };
        let src: &str = &a.src;
        let size = *self
            .sizes
            .entry(key)
            .or_insert_with(|| self.g.picture_size(key, &asset.src));
        let Some((w, h)) = size.filter(|s| s.0 > 0.0) else {
            return;
        };
        let k = (r.w / w).min(r.h / h);
        let (iw, ih) = (w * k, h * k);
        self.g.picture(
            id,
            src,
            rect(r.x + (r.w - iw) / 2.0, r.y + (r.h - ih) / 2.0, iw, ih),
            alpha,
        );
    }

    /// The icon or picture of a box, in a rectangle.
    fn mark(&mut self, n: &Node, r: Rect, color: Color, alpha: f64) {
        if let Some(img) = n.img.as_deref().filter(|i| !i.is_empty()) {
            return self.picture(img, r, alpha);
        }
        let Some(icon) = n.icon.as_deref().and_then(icons::get) else {
            return;
        };
        let m = r.w.min(r.h);
        self.g.icon(
            icon.path,
            pt(r.x + (r.w - m) / 2.0, r.y + (r.h - m) / 2.0),
            m,
            color,
            alpha,
        );
    }

    fn paint(&mut self, i: usize, host: Look) {
        let (d, theme) = (self.scene.d, self.style.theme);
        let layout = self.layout;
        let seen = &layout.seen[i];
        let (id, r, alpha, o, a) = (seen.n, seen.r, seen.alpha, seen.open, seen.inner);
        let n = &d[id];
        if kinds::is_leaf(n.kind) {
            return self.leaf(id, r, host, alpha);
        }
        let root = id == d.root();
        let s = theme::look(theme, d, id);
        let shape = shapes::shape_of(n.shape);
        let head = (70f64.min(n.interior_h() * 0.2) * r.w) / UNIT;
        if !root {
            let thin = if kinds::is_row(n.kind) { 0.5 } else { 1.25 };
            if o > 0.0 {
                let mut ga = alpha * 1f64.min(if n.shape.is_some() { 2.0 * o } else { 1.0 });
                let to = Shape::Round(self.cut(r), 10f64.min(r.w * 0.03));
                let mut fill = None;
                if !s.clear {
                    fill = solid(s.fill, ga);
                } else if let Some(c) = n.color.and_then(|c| theme.fill(c)) {
                    fill = solid(c, ga * 0.35);
                    ga = alpha;
                }
                let stroke = if r.x > 0.0
                    || r.y > 0.0
                    || r.x + r.w < self.scene.w
                    || r.y + r.h < self.scene.h
                {
                    let color = if s.clear {
                        s.dim
                    } else {
                        self.tone(Tone::Line)
                    };
                    outline_of(&s, thin, color, ga)
                } else {
                    None
                };
                self.g.shape(to, fill, self.held(stroke));
            }
            if (n.shape.is_some() || o == 0.0) && o < 1.0 && !shape.bare {
                let ga = alpha * 1f64.min(2.0 - 2.0 * o);
                let outline = (shape.outline)(r);
                let fill = if s.clear { None } else { solid(s.fill, ga) };
                let stroke = if r.w > 8.0 {
                    outline_of(&s, thin, self.tone(Tone::Line), ga)
                } else {
                    None
                };
                draw_outline(self.g, &outline, fill, self.held(stroke));
                if r.w > 8.0
                    && let Some(detail) = shape.detail
                {
                    let stroke = self.held(line(s.dim, thin, ga, None));
                    draw_outline(self.g, &detail(r), None, stroke);
                }
            }
            if r.w > 30.0 {
                if kinds::is_row(n.kind) {
                    self.row_label(n, r, s, 1f64.min(o * 2.0), head, alpha);
                } else {
                    self.label(n, r, s, 1f64.min(o * 2.0), head, alpha, host);
                }
            }
        }
        if o <= 0.5 {
            return;
        }
        if !n.code.is_empty() && n.kids().is_empty() {
            self.code(n, r, head, a);
        }
        for w in seen.arrows.clone() {
            self.arrow(&layout.arrows[w as usize], r, a, &s);
        }
        for l in seen.labels.clone() {
            self.arrow_label(&layout.labels[l as usize], r, a, &s);
        }
        let mut q = i + 1;
        while q < seen.end as usize {
            self.paint(q, s);
            q = layout.seen[q].end as usize;
        }
        if n.kids().is_empty()
            && n.code.is_empty()
            && (r.w > 300.0 || root)
            && !self.style.typing.open
        {
            let ga = a * if root {
                1.0
            } else {
                util::smooth((r.w - 300.0) / 200.0)
            };
            let hint = if self.style.read_only {
                "Nothing in here."
            } else if root {
                "Drag a shape in, or press B and draw a box."
            } else {
                "Empty so far. Draw in here, or drag a shape in."
            };
            Words::new(Face::Sans, util::clamp(r.w * 0.022, 13.0, 18.0), s.dim, ga)
                .align(Align::Center)
                .put(self.g, hint, r.x + r.w / 2.0, r.y + r.h * 0.55);
        }
    }

    fn code(&mut self, n: &Node, r: Rect, head: f64, alpha: f64) {
        let mut count = 0;
        let mut long = 24;
        for l in n.code.split('\n') {
            count += 1;
            // No line is longer in UTF-16 units than in bytes.
            if l.len() > long {
                long = long.max(l.encode_utf16().count());
            }
        }
        let pad = 0.03 * r.w;
        let top = r.y + head * 1.05;
        let bw = r.w - 2.0 * pad;
        let bh = r.h - head * 1.05 - pad * 0.7;
        if bh <= 8.0 {
            return;
        }
        let ground = self.cut(rect(r.x + pad, top, bw, bh));
        self.g.shape(
            Shape::Round(ground, 8.0),
            solid(self.tone(Tone::Code), alpha),
            None,
        );
        let px = ((bw * 0.94) / (long as f64 * 0.602))
            .min((bh * 0.9) / (f64::from(count) * 1.5))
            .min(r.w * 0.03);
        if px <= 3.0 {
            return;
        }
        let words = Words::new(Face::Mono, px, self.tone(Tone::CodeInk), alpha);
        let y0 = top + (bh - f64::from(count) * px * 1.5) / 2.0;
        for (i, l) in n.code.split('\n').enumerate() {
            let y = y0 + (i as f64 + 0.5) * px * 1.5;
            if y > -px && y < self.scene.h + px {
                words.put(self.g, l, r.x + pad + bw * 0.03, y);
            }
        }
    }

    /// A text, cut short to fit in `width`.
    fn put_cut(&mut self, words: Words, text: &str, width: f64, x: f64, y: f64) {
        match self.texts.cut(self.g, text, words.font(), width) {
            Some(short) => words.put(self.g, &short, x, y),
            None => words.put(self.g, text, x, y),
        }
    }

    /// One line: name on the left, type on the right.
    fn row_label(&mut self, n: &Node, r: Rect, s: Look, o: f64, head: f64, alpha: f64) {
        let px = util::lerp(
            (r.h * 0.42).min(r.w * 0.045),
            util::clamp(head * 0.55, 12.0, 26.0),
            o,
        )
        .min(26.0);
        let y = util::lerp(r.y + r.h / 2.0, r.y + head * 0.62, o);
        if px < 3.5 {
            return;
        }
        let words = Words::new(Face::MonoSemi, px, s.ink, alpha);
        let part = if n.desc.is_empty() { 0.94 } else { 0.58 };
        self.put_cut(words, &n.name, r.w * part, r.x + r.w * 0.025, y);
        if n.desc.is_empty() {
            return;
        }
        let words = Words::new(Face::Mono, px * 0.9, s.dim, alpha).align(Align::Right);
        self.put_cut(words, &n.desc, r.w * 0.36, r.x + r.w * 0.975, y);
    }

    /// Name, icon and description. `o` goes from 0 (closed, in the middle of the box) to 1 (open, a title along the
    /// top).
    #[allow(clippy::too_many_arguments)]
    fn label(&mut self, n: &Node, r: Rect, s: Look, o: f64, head: f64, alpha: f64, host: Look) {
        let c = 1.0 - o;
        let shape = shapes::shape_of(n.shape);
        let (bare, center, name) = (shape.bare, shape.center, shape.name);
        let room = shape.room.unwrap_or([0.88, 0.86]);
        let kind = kinds::kind_of(n.kind);
        let pic = n.img.as_deref().is_some_and(|i| !i.is_empty())
            || n.icon.as_deref().is_some_and(|i| !i.is_empty());
        let (ink, dim) = if bare && o < 0.5 {
            (host.ink, host.dim)
        } else {
            (s.ink, s.dim)
        };
        let px0 = util::clamp((r.w * 0.095).min(r.h * 0.15), 0.0, 26.0);
        let px1 = if kind.list {
            util::clamp(head * 0.6, 10.0, 30.0)
        } else {
            util::clamp(head * 0.42, 13.0, 30.0)
        };
        let small = if bare {
            util::clamp((r.w * 0.13).min(r.h * 0.14), 0.0, 20.0)
        } else {
            px0
        };
        let mut px = util::lerp(small, px1, o);
        if px <= 3.0 {
            if bare && c > 0.0 && r.w > 6.0 {
                let to = rect(r.x + r.w * 0.2, r.y + r.h * 0.1, r.w * 0.6, r.h * 0.6);
                self.mark(n, to, ink, alpha * c);
            }
            return;
        }
        let mut words = Words::new(Face::SansBold, px, ink, alpha);
        let max = r.w * room[0];
        let mut tw = words.width(self.g, &n.name);
        if tw > max {
            px *= max / tw;
            words = Words::new(Face::SansBold, px, ink, alpha);
            tw = max;
        }
        let at = if kind.brief && !center {
            0.36
        } else if pic {
            name[0]
        } else if !n.desc.is_empty() {
            name[1]
        } else {
            name[2]
        };
        let y0 = r.y + r.h * at;
        let x = util::lerp(
            if center {
                r.x + (r.w - tw) / 2.0
            } else {
                r.x + r.w * 0.07
            },
            r.x + r.w * 0.028,
            o,
        );
        let y = util::lerp(y0, r.y + head * 0.6, o);
        words.put(self.g, &n.name, x, y);
        if c > 0.02 {
            let ga = alpha * c;
            if pic && bare {
                let to = rect(r.x + r.w * 0.15, r.y + r.h * 0.06, r.w * 0.7, r.h * 0.66);
                self.mark(n, to, ink, ga);
            } else if pic {
                let m = (r.h * 0.24).min(r.w * 0.2);
                let p = (shape.icon)(r, m);
                self.mark(n, rect(p.x, p.y, m, m), ink, ga);
            }
            let size = px0 * 0.64;
            if size > 4.0 && !bare {
                let mut words = Words::new(Face::Sans, size, dim, ga);
                if center {
                    words = words.align(Align::Center);
                }
                let at_x = if center {
                    r.x + r.w / 2.0
                } else {
                    r.x + r.w * 0.07
                };
                let most = if kind.brief || center || pic { 2 } else { 3 };
                if !n.desc.is_empty() {
                    let lines = self
                        .texts
                        .wrap(self.g, &n.desc, words.font(), r.w * room[1], most);
                    for (i, l) in lines.iter().enumerate() {
                        words.put(self.g, l, at_x, y0 + px0 * (1.15 + i as f64 * 0.82));
                    }
                }
                if !center
                    && !kind.brief
                    && let Some(inside) = contents(self.scene.d, n)
                {
                    words.align(Align::Left).put(
                        self.g,
                        &inside,
                        r.x + r.w * 0.07,
                        r.y + r.h * 0.87,
                    );
                }
            }
        }
        if o > 0.02 && !n.desc.is_empty() {
            let words = Words::new(Face::Sans, px1 * 0.66, s.dim, alpha * o);
            let spare = r.w * 0.94 - tw - px1 * 1.2;
            if spare > 70.0 {
                self.put_cut(words, &n.desc, spare, x + tw + px1 * 0.8, y + px1 * 0.08);
            }
        }
    }

    fn ink(&mut self, n: &Node, r: Rect, host: Look, alpha: f64) {
        if r.w > 4e6 {
            return;
        }
        let Some(p) = n.pts.as_deref().filter(|p| p.len() >= 2) else {
            return;
        };
        let k = r.w / n.w;
        let s = r.w / UNIT;
        let at = |i: usize| pt(r.x + p[i] * s, r.y + p[i + 1] * s);
        let color = n
            .color
            .and_then(|c| self.style.theme.pen(c))
            .unwrap_or(host.ink);
        let segs = &mut *self.segs;
        segs.clear();
        segs.push(Seg::Move(at(0)));
        let mut i = 2;
        while i + 2 < p.len() {
            let (a, b) = (at(i), at(i + 2));
            segs.push(Seg::Quad(a, pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)));
            i += 2;
        }
        segs.push(Seg::Line(at((p.len() - 2) & !1)));
        self.ends = Ends::Round;
        self.g.shape(
            Shape::Path(segs),
            None,
            Some(Stroke {
                color,
                alpha,
                width: f64::max(0.6, n.sw.unwrap_or(0.0) * k),
                ends: Ends::Round,
                dash: None,
            }),
        );
    }

    fn leaf(&mut self, id: BoxId, r: Rect, host: Look, alpha: f64) {
        let (d, theme) = (self.scene.d, self.style.theme);
        let n = &d[id];
        let k = r.w / n.w;
        if kinds::is_ink(n.kind) {
            return self.ink(n, r, host, alpha);
        }
        let typed = self.style.typing.n == Some(id);
        if kinds::is_words(n.kind) {
            let px = n.fs.unwrap_or(0.0) * k;
            if !(2.5..=4000.0).contains(&px) || typed {
                return;
            }
            let color = n.color.and_then(|c| theme.pen(c)).unwrap_or(host.ink);
            let words = Words::new(Face::SansMedium, px, color, alpha);
            for (i, l) in n.name.split('\n').enumerate() {
                words.put(self.g, l, r.x, r.y + (i as f64 + 0.5) * px * 1.3);
            }
            return;
        }
        let s = theme::look(theme, d, id);
        let shadow = self.cut(rect(r.x + 2.0, r.y + 3.0, r.w, r.h));
        self.g.shape(
            Shape::Round(shadow, 3.0),
            solid(Color(0, 0, 0), alpha * 0.13),
            None,
        );
        let card = self.cut(r);
        self.g
            .shape(Shape::Round(card, 3.0), solid(s.fill, alpha), None);
        let mut px = r.w * 0.095;
        if px < 3.0 || typed {
            return;
        }
        let mut words = Words::new(Face::SansMedium, px, s.ink, alpha);
        let mut lines = None;
        for _ in 0..8 {
            words = Words::new(Face::SansMedium, px, s.ink, alpha);
            let wrapped = self
                .texts
                .wrap(self.g, &n.name, words.font(), r.w * 0.86, 60);
            let fits = wrapped.len() as f64 * px * 1.3 < r.h * 0.88;
            lines = Some(wrapped);
            if fits {
                break;
            }
            px *= 0.85;
        }
        for (i, l) in lines.iter().flat_map(|l| l.iter()).enumerate() {
            let y = r.y + r.h * 0.07 + (i as f64 + 0.5) * px * 1.3;
            words.put(self.g, l, r.x + r.w * 0.07, y);
        }
    }

    // ---------- arrows ----------

    fn color_of(&self, a: &Arrow, s: &Look) -> Color {
        let theme = self.style.theme;
        // Lines on a dark fill are as in the dark theme, whatever the theme.
        let hot = if s.dark { Theme::Dark } else { theme };
        if let Some(note) = a.note {
            return mark_color(theme, note);
        }
        if a.on {
            let inward = a.way == Some(Way::In) && self.scene.edge != Some(a.e);
            return hot.tone(if inward { Tone::Inward } else { Tone::Hot });
        }
        self.scene.d[a.e]
            .color
            .and_then(|c| theme.pen(c))
            .unwrap_or(s.ink)
    }

    fn arrow(&mut self, a: &Arrow, r: Rect, mut alpha: f64, s: &Look) {
        let layout = self.layout;
        let pts = layout.points(a);
        let size = a.size;
        let color = self.color_of(a, s);
        if a.clipped {
            let to = self.cut(r);
            self.g.clip(to);
        }
        let e = &self.scene.d[a.e];
        let width = if a.on || a.note.is_some() { 2.5 } else { 1.6 } * size;
        if a.note == Some(Mark::Delete) {
            alpha *= 0.55;
        }
        let dashed = e.dash.is_some_and(|d| d != 0.0) || a.note == Some(Mark::Delete);
        let half = |p: Pt, q: Pt| (p.x - q.x).hypot(p.y - q.y) / 2.0;
        let segs = &mut *self.segs;
        segs.clear();
        segs.push(Seg::Move(pts[0]));
        for i in 1..pts.len().saturating_sub(1) {
            segs.push(Seg::Corner {
                at: pts[i],
                towards: pts[i + 1],
                radius: (10.0 * size)
                    .min(half(pts[i], pts[i + 1]))
                    .min(half(pts[i], pts[i - 1])),
            });
        }
        segs.push(Seg::Line(pts[pts.len() - 1]));
        let pen = Stroke {
            color,
            alpha,
            width,
            ends: Ends::Butt,
            dash: dashed.then_some([7.0 * size, 5.0 * size]),
        };
        self.g.shape(Shape::Path(segs), None, Some(pen));
        let (tail, head) = links::ends_of(e);
        let pen = Stroke { dash: None, ..pen };
        let (last, before) = (pts[pts.len() - 1], pts[pts.len() - 2]);
        tip(self.g, head, last, before, size, pen, s.fill);
        tip(self.g, tail, pts[0], pts[1], size, pen, s.fill);
        if a.clipped {
            self.g.unclip();
        } else {
            self.ends = Ends::Butt;
        }
    }

    fn arrow_label(&mut self, l: &Label, r: Rect, alpha: f64, s: &Look) {
        let layout = self.layout;
        let arrow = &layout.arrows[l.arrow as usize];
        let text = self.scene.d[arrow.e].label.as_deref().unwrap_or_default();
        let color = self.color_of(arrow, s);
        if arrow.clipped {
            let to = self.cut(r);
            self.g.clip(to);
        }
        if let Some(back) = l.spot.back {
            self.g
                .shape(Shape::Round(back, 4.0), solid(s.fill, alpha), None);
        }
        let at = l.spot.rect.center();
        let words = Words::new(Face::SansMedium, l.px, color, alpha);
        self.g.text(Text {
            text,
            face: words.face,
            px: words.px,
            at,
            align: Align::Center,
            up: l.spot.up,
            fill: Fill { color, alpha },
        });
        if arrow.clipped {
            self.g.unclip();
        }
    }

    /// Dashed outlines and a sign on what would change, drawn over everything else. The sign means it never rests on
    /// colour alone.
    fn badge(&mut self, r: Rect, m: Mark, alpha: f64) {
        let color = mark_color(self.style.theme, m);
        let ga = 1f64.min(alpha * if m == Mark::Delete { 2.5 } else { 1.0 });
        let around = self.cut(rect(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0));
        self.g.shape(
            Shape::Round(around, 12f64.min(r.w * 0.05 + 3.0)),
            None,
            self.held(line(color, 2.5, ga, Some([8.0, 5.0]))),
        );
        if r.w < 36.0 || r.h < 14.0 {
            return;
        }
        self.g.shape(
            Shape::Ellipse(pt(r.x + r.w, r.y), pt(10.0, 10.0)),
            solid(color, ga),
            None,
        );
        Words::new(Face::SansBold, 15.0, self.tone(Tone::Bg), ga)
            .align(Align::Center)
            .put(self.g, mark_sign(m).text, r.x + r.w, r.y + 1.0);
    }
}

/// Draws the end of an arrow at `z`, coming from `y`. `ground` is the background, for hollow shapes.
fn tip<S: Surface + ?Sized>(
    g: &mut S,
    kind: End,
    z: Pt,
    y: Pt,
    size: f64,
    pen: Stroke,
    ground: Color,
) {
    if kind == End::Nothing {
        return;
    }
    let a = (z.y - y.y).atan2(z.x - y.x);
    let (sin, cos) = a.sin_cos();
    // A point so far back along the line, and so far to one side.
    let at = |back: f64, side: f64| {
        pt(
            z.x - back * size * cos - side * size * sin,
            z.y - back * size * sin + side * size * cos,
        )
    };
    let fill = Fill {
        color: pen.color,
        alpha: pen.alpha,
    };
    let hollow = solid(ground, pen.alpha);
    let three = |g: &mut S, a: Pt, b: Pt, c: Pt| {
        g.shape(
            Shape::Path(&[Seg::Move(a), Seg::Line(b), Seg::Line(c)]),
            None,
            Some(pen),
        );
    };
    let two = |g: &mut S, a: Pt, b: Pt| {
        g.shape(Shape::Path(&[Seg::Move(a), Seg::Line(b)]), None, Some(pen));
    };
    match kind {
        End::Arrow => g.shape(
            Shape::Path(&[
                Seg::Move(z),
                Seg::Line(at(10.0, 4.4)),
                Seg::Line(at(10.0, -4.4)),
                Seg::Close,
            ]),
            Some(fill),
            None,
        ),
        End::Open => three(g, at(9.0, 5.0), z, at(9.0, -5.0)),
        End::Triangle => g.shape(
            Shape::Path(&[
                Seg::Move(z),
                Seg::Line(at(13.0, 7.0)),
                Seg::Line(at(13.0, -7.0)),
                Seg::Close,
            ]),
            hollow,
            Some(pen),
        ),
        End::Diamond => g.shape(
            Shape::Path(&[
                Seg::Move(z),
                Seg::Line(at(9.0, 5.0)),
                Seg::Line(at(18.0, 0.0)),
                Seg::Line(at(9.0, -5.0)),
                Seg::Close,
            ]),
            Some(fill),
            None,
        ),
        // Crow's foot: what is nearest the box says "one" or "many", the mark behind it says whether there can be
        // none.
        _ => {
            if matches!(kind, End::Many | End::ZeroMany) {
                three(g, at(0.0, 6.0), at(11.0, 0.0), at(0.0, -6.0));
            } else {
                two(g, at(6.0, 6.0), at(6.0, -6.0));
            }
            if matches!(kind, End::ZeroOne | End::ZeroMany) {
                let circle = Seg::Arc {
                    center: at(15.0, 0.0),
                    radii: pt(3.8 * size, 3.8 * size),
                    from: 0.0,
                    to: 2.0 * PI,
                };
                g.shape(Shape::Path(&[circle, Seg::Close]), hollow, Some(pen));
            } else {
                let b = if kind == End::One { 10.0 } else { 14.0 };
                two(g, at(b, 6.0), at(b, -6.0));
            }
        }
    }
}

impl Painter {
    /// Forgets what was kept from earlier frames. Call this when another diagram is opened or shown, and after a change
    /// that does not go through `Diagram::apply`, such as the direct setters used while dragging.
    pub fn forget(&mut self) {
        self.layouter.forget();
    }

    /// Throws away everything, the measured text too, as after the fonts changed.
    pub fn reset(&mut self) {
        *self = Painter::default();
    }

    /// What the last frame was made of, for clicks and steering.
    pub fn layout(&self) -> &Layout {
        self.layouter.last()
    }

    /// Works out a scene without drawing it, for clicks on what has not been drawn yet.
    pub fn arrange<R: Ruler + ?Sized>(&mut self, scene: &Scene, ruler: &mut R) -> &Layout {
        self.layouter.layout(scene, ruler)
    }

    /// Draws a scene, and gives back what was worked out for it.
    pub fn paint<S: Surface + ?Sized>(
        &mut self,
        g: &mut S,
        scene: &Scene,
        style: &Style,
    ) -> &Layout {
        if g.revision() != self.measured {
            self.measured = g.revision();
            self.texts.clear();
        }
        self.layouter.layout(scene, g);
        let layout = self.layouter.last();
        let d = scene.d;
        let mut draw = Draw {
            g,
            scene,
            style,
            layout,
            texts: &mut self.texts,
            segs: &mut self.segs,
            ends: Ends::Butt,
            sizes: HashMap::new(),
        };
        let window = rect(0.0, 0.0, scene.w, scene.h);
        draw.g.shape(
            Shape::Rect(window),
            solid(style.theme.tone(Tone::Bg), 1.0),
            None,
        );
        if let Some(top) = layout.start() {
            let mut base = top;
            while kinds::is_frame(d[base].kind) {
                let Some(p) = d.up(base) else { break };
                base = p;
            }
            if base != d.root() {
                let ground = theme::look(style.theme, d, base).fill;
                draw.g.shape(Shape::Rect(window), solid(ground, 1.0), None);
            }
            draw.paint(0, theme::look(style.theme, d, top));
            if scene.marks.is_some() {
                for seen in &layout.seen {
                    if let Some(note) = seen.note {
                        draw.badge(seen.r, note, seen.alpha);
                    }
                }
            }
        }
        self.layouter.last()
    }
}
