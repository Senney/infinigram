//! Draws what the layout worked out: the boxes on screen, their arrows and the labels.

use std::collections::HashMap;
use std::f64::consts::PI;

use infinigram_core::kinds::Tone;
use infinigram_core::links::Way;
use infinigram_core::model::{BoxId, Color as Pick, Diagram, End, Kind, Node, UNIT};
use infinigram_core::propose::Mark;
use infinigram_core::shapes::{Outline, Room};
use infinigram_core::{icons, kinds, library, links, shapes, util};
use infinigram_draw::{
    Align, Color, Ends, Face, Fill, Pt, Rect, Ruler, Seg, Shape, Size, Stroke, Surface, Text, pt,
    rect,
};

use crate::layout::{Arrow, Label, Layout, Layouter, Scene};
use crate::text::{Font, TextCache};
use crate::theme::{Look, Theme};
use crate::{text, theme};

/// The box whose text is being typed over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typing {
    /// Its words are left out, as the text box shows them.
    pub node: Option<BoxId>,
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
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        Self {
            theme,
            ..Self::default()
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
    /// Kept for the next path that is put together.
    path: Vec<Seg>,
}

/// A rounded box cut to just past the window, so that far-off corners of huge ones stay exact.
pub(crate) fn cut_rect(bounds: Rect, w: f64, h: f64) -> Rect {
    const PAST: f64 = 60.0;
    let x1 = bounds.x.max(-PAST);
    let y1 = bounds.y.max(-PAST);
    let x2 = (bounds.x + bounds.w).min(w + PAST);
    let y2 = (bounds.y + bounds.h).min(h + PAST);
    rect(x1, y1, (x2 - x1).max(0.0), (y2 - y1).max(0.0))
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a surface takes one that may be absent"
)]
fn solid(color: Color, alpha: f64) -> Option<Fill> {
    Some(Fill { color, alpha })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a surface takes one that may be absent"
)]
fn line(color: Color, width: f64, alpha: f64, dash: Option<[f64; 2]>) -> Option<Stroke> {
    Some(Stroke {
        color,
        alpha,
        width,
        ends: Ends::Butt,
        dash,
    })
}

fn outline_of(look: &Look, width: f64, color: Color, alpha: f64) -> Option<Stroke> {
    line(color, width, alpha, look.dash.then_some([6.0, 4.0]))
}

fn draw_outline<S: Surface + ?Sized>(
    surface: &mut S,
    outline: &Outline,
    fill: Option<Fill>,
    stroke: Option<Stroke>,
) {
    let shape = match outline {
        Outline::Round { rect: r, radius } => Shape::Round {
            rect: *r,
            radius: *radius,
        },
        Outline::Ellipse {
            center: c,
            radii: r,
        } => Shape::Ellipse {
            center: *c,
            radii: *r,
        },
        Outline::Path(segs) => Shape::Path(segs),
    };
    surface.shape(shape, fill, stroke);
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
    fn new(face: Face, px: f64, color: Color, alpha: f64) -> Self {
        Self {
            face,
            px: text::round1(px),
            align: Align::Left,
            color,
            alpha,
        }
    }

    fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }

    fn put<S: Surface + ?Sized>(self, surface: &mut S, text: &str, x: f64, y: f64) {
        surface.text(Text {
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

    fn width<S: Surface + ?Sized>(self, surface: &mut S, text: &str) -> f64 {
        surface.width(text, self.face, self.px)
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

fn mark_sign(mark: Mark) -> Sign {
    let (color, text) = match mark {
        Mark::Add => (Pick::Green, "+"),
        Mark::Change => (Pick::Blue, "~"),
        Mark::Move => (Pick::Blue, "→"),
        Mark::Delete => (Pick::Red, "×"),
    };
    Sign { color, text }
}

fn mark_color(theme: Theme, mark: Mark) -> Color {
    theme
        .pen(mark_sign(mark).color)
        .unwrap_or(Color { r: 0, g: 0, b: 0 })
}

/// Such as "4 components inside".
fn contents(diagram: &Diagram, node: &Node) -> Option<String> {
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
    for &child in node.kids() {
        let child = &diagram[child];
        if kinds::is_leaf(child.kind) {
            continue;
        }
        // A type from a later version goes by what the file calls it.
        let other = if child.kind == Kind::Other {
            child.extra("kind").and_then(|v| v.as_str()).unwrap_or("")
        } else {
            ""
        };
        match count[..used]
            .iter_mut()
            .find(|t| t.kind == child.kind && t.other == other)
        {
            Some(found) => found.many += 1,
            None if used < MOST => {
                count[used] = Tally {
                    kind: child.kind,
                    other,
                    many: 1,
                };
                used += 1;
            }
            None => {}
        }
    }
    // The most, and of equals the one that came first.
    let mut top: Option<Tally<'_>> = None;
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

/// Where and how the name of a box is drawn.
#[derive(Clone, Copy)]
struct Heading {
    bounds: Rect,
    look: Look,
    /// From 0 (closed, in the middle of the box) to 1 (open, a title along the top).
    open: f64,
    /// Height of the title of an open box.
    head: f64,
    alpha: f64,
}

/// One frame being drawn.
struct Draw<'diagram, 'frame, S: Surface + ?Sized> {
    surface: &'frame mut S,
    scene: &'frame Scene<'diagram>,
    style: &'frame Style,
    layout: &'frame Layout,
    texts: &'frame mut TextCache,
    path: &'frame mut Vec<Seg>,
    /// How lines end and turn now. A sketch rounds them and only the next arrow ends them flat again, so outlines drawn
    /// in between are rounded too, as they are in the first app and its recordings.
    ends: Ends,
    /// Picture ids already looked up this frame.
    picture_sizes: HashMap<&'diagram str, Option<Size>>,
}

impl<S: Surface + ?Sized> Draw<'_, '_, S> {
    fn tone(&self, tone: Tone) -> Color {
        self.style.theme.tone(tone)
    }

    fn held(&self, stroke: Option<Stroke>) -> Option<Stroke> {
        stroke.map(|s| Stroke {
            ends: self.ends,
            ..s
        })
    }

    /// The part of a rectangle that is near the window.
    fn cut(&self, bounds: Rect) -> Rect {
        cut_rect(bounds, self.scene.w, self.scene.h)
    }

    fn picture(&mut self, id: &str, bounds: Rect, alpha: f64) {
        let diagram = self.scene.diagram;
        let Some((key, asset)) = diagram.assets().iter().find(|(k, _)| *k == id) else {
            return;
        };
        let src: &str = &asset.src;
        let size = *self
            .picture_sizes
            .entry(key)
            .or_insert_with(|| self.surface.picture_size(key, &asset.src));
        let Some(Size { w, h }) = size.filter(|s| s.w > 0.0) else {
            return;
        };
        let scale = (bounds.w / w).min(bounds.h / h);
        let (width, height) = (w * scale, h * scale);
        self.surface.picture(
            id,
            src,
            rect(
                bounds.x + (bounds.w - width) / 2.0,
                bounds.y + (bounds.h - height) / 2.0,
                width,
                height,
            ),
            alpha,
        );
    }

    /// The icon or picture of a box, in a rectangle.
    fn mark(&mut self, node: &Node, bounds: Rect, color: Color, alpha: f64) {
        if let Some(image) = node.image.as_deref().filter(|i| !i.is_empty()) {
            return self.picture(image, bounds, alpha);
        }
        let Some(icon) = node.icon.as_deref().and_then(icons::get) else {
            return;
        };
        let side = bounds.w.min(bounds.h);
        self.surface.icon(
            icon.path,
            pt(
                bounds.x + (bounds.w - side) / 2.0,
                bounds.y + (bounds.h - side) / 2.0,
            ),
            side,
            color,
            alpha,
        );
    }

    fn paint(&mut self, i: usize, host: Look) {
        let (diagram, theme) = (self.scene.diagram, self.style.theme);
        let layout = self.layout;
        let seen = &layout.seen[i];
        let (id, bounds, alpha, open, inner) =
            (seen.node, seen.rect, seen.alpha, seen.open, seen.inner);
        let node = &diagram[id];
        if kinds::is_leaf(node.kind) {
            return self.leaf(id, bounds, host, alpha);
        }
        let root = id == diagram.root();
        let look = theme::look(theme, diagram, id);
        let head = (70f64.min(node.interior_h() * 0.2) * bounds.w) / UNIT;
        if !root {
            self.frame(node, bounds, look, open, alpha);
            if bounds.w > 30.0 {
                let heading = Heading {
                    bounds,
                    look,
                    open: 1f64.min(open * 2.0),
                    head,
                    alpha,
                };
                if kinds::is_row(node.kind) {
                    self.row_label(node, heading);
                } else {
                    self.label(node, heading, host);
                }
            }
        }
        if open <= 0.5 {
            return;
        }
        if !node.code.is_empty() && node.kids().is_empty() {
            self.code(node, bounds, head, inner);
        }
        for arrow in seen.arrows.clone() {
            self.arrow(&layout.arrows[arrow as usize], bounds, inner, &look);
        }
        for label in seen.labels.clone() {
            self.arrow_label(&layout.labels[label as usize], bounds, inner, &look);
        }
        let mut child = i + 1;
        while child < seen.end as usize {
            self.paint(child, look);
            child = layout.seen[child].end as usize;
        }
        if node.kids().is_empty()
            && node.code.is_empty()
            && (bounds.w > 300.0 || root)
            && !self.style.typing.open
        {
            let opacity = inner
                * if root {
                    1.0
                } else {
                    util::smooth((bounds.w - 300.0) / 200.0)
                };
            self.hint(root, bounds, look.dim, opacity);
        }
    }

    /// The ground and outline of a box: a rounded rectangle as it opens, and its shape while it is closed.
    fn frame(&mut self, node: &Node, bounds: Rect, look: Look, open: f64, alpha: f64) {
        let theme = self.style.theme;
        let shape = shapes::shape_of(node.shape);
        let thin = if kinds::is_row(node.kind) { 0.5 } else { 1.25 };
        if open > 0.0 {
            let mut opacity = alpha
                * 1f64.min(if node.shape.is_some() {
                    2.0 * open
                } else {
                    1.0
                });
            let to = Shape::Round {
                rect: self.cut(bounds),
                radius: 10f64.min(bounds.w * 0.03),
            };
            let mut fill = None;
            if !look.clear {
                fill = solid(look.fill, opacity);
            } else if let Some(c) = node.color.and_then(|c| theme.fill(c)) {
                fill = solid(c, opacity * 0.35);
                opacity = alpha;
            }
            let stroke = if bounds.x > 0.0
                || bounds.y > 0.0
                || bounds.x + bounds.w < self.scene.w
                || bounds.y + bounds.h < self.scene.h
            {
                let color = if look.clear {
                    look.dim
                } else {
                    self.tone(Tone::Line)
                };
                outline_of(&look, thin, color, opacity)
            } else {
                None
            };
            self.surface.shape(to, fill, self.held(stroke));
        }
        if (node.shape.is_some() || open == 0.0) && open < 1.0 && !shape.bare {
            let opacity = alpha * 1f64.min(2.0 - 2.0 * open);
            let outline = (shape.outline)(bounds);
            let fill = if look.clear {
                None
            } else {
                solid(look.fill, opacity)
            };
            let stroke = if bounds.w > 8.0 {
                outline_of(&look, thin, self.tone(Tone::Line), opacity)
            } else {
                None
            };
            draw_outline(self.surface, &outline, fill, self.held(stroke));
            if bounds.w > 8.0
                && let Some(detail) = shape.detail
            {
                let stroke = self.held(line(look.dim, thin, opacity, None));
                draw_outline(self.surface, &detail(bounds), None, stroke);
            }
        }
    }

    /// What an empty box that fills much of the window asks for.
    fn hint(&mut self, root: bool, bounds: Rect, color: Color, opacity: f64) {
        let hint = if self.style.read_only {
            "Nothing in here."
        } else if root {
            "Drag a shape in, or press B and draw a box."
        } else {
            "Empty so far. Draw in here, or drag a shape in."
        };
        Words::new(
            Face::Sans,
            util::clamp(bounds.w * 0.022, 13.0, 18.0),
            color,
            opacity,
        )
        .align(Align::Center)
        .put(
            self.surface,
            hint,
            bounds.x + bounds.w / 2.0,
            bounds.y + bounds.h * 0.55,
        );
    }

    fn code(&mut self, node: &Node, bounds: Rect, head: f64, alpha: f64) {
        let mut count = 0;
        let mut long = 24;
        for text_line in node.code.split('\n') {
            count += 1;
            // No line is longer in UTF-16 units than in bytes.
            if text_line.len() > long {
                long = long.max(text_line.encode_utf16().count());
            }
        }
        let pad = 0.03 * bounds.w;
        let top = bounds.y + head * 1.05;
        let width = bounds.w - 2.0 * pad;
        let height = bounds.h - head * 1.05 - pad * 0.7;
        if height <= 8.0 {
            return;
        }
        let ground = self.cut(rect(bounds.x + pad, top, width, height));
        self.surface.shape(
            Shape::Round {
                rect: ground,
                radius: 8.0,
            },
            solid(self.tone(Tone::Code), alpha),
            None,
        );
        let px = ((width * 0.94) / (long as f64 * 0.602))
            .min((height * 0.9) / (f64::from(count) * 1.5))
            .min(bounds.w * 0.03);
        if px <= 3.0 {
            return;
        }
        let words = Words::new(Face::Mono, px, self.tone(Tone::CodeInk), alpha);
        let first = top + (height - f64::from(count) * px * 1.5) / 2.0;
        for (i, text_line) in node.code.split('\n').enumerate() {
            let y = first + (i as f64 + 0.5) * px * 1.5;
            if y > -px && y < self.scene.h + px {
                words.put(self.surface, text_line, bounds.x + pad + width * 0.03, y);
            }
        }
    }

    /// A text, cut short to fit in `width`.
    fn put_cut(&mut self, words: Words, text: &str, width: f64, x: f64, y: f64) {
        match self.texts.cut(self.surface, text, words.font(), width) {
            Some(short) => words.put(self.surface, &short, x, y),
            None => words.put(self.surface, text, x, y),
        }
    }

    /// One line: name on the left, type on the right.
    fn row_label(&mut self, node: &Node, heading: Heading) {
        let Heading {
            bounds,
            look,
            open,
            head,
            alpha,
        } = heading;
        let px = util::lerp(
            (bounds.h * 0.42).min(bounds.w * 0.045),
            util::clamp(head * 0.55, 12.0, 26.0),
            open,
        )
        .min(26.0);
        let y = util::lerp(bounds.y + bounds.h / 2.0, bounds.y + head * 0.62, open);
        if px < 3.5 {
            return;
        }
        let words = Words::new(Face::MonoSemi, px, look.ink, alpha);
        let part = if node.description.is_empty() {
            0.94
        } else {
            0.58
        };
        self.put_cut(
            words,
            &node.name,
            bounds.w * part,
            bounds.x + bounds.w * 0.025,
            y,
        );
        if node.description.is_empty() {
            return;
        }
        let words = Words::new(Face::Mono, px * 0.9, look.dim, alpha).align(Align::Right);
        self.put_cut(
            words,
            &node.description,
            bounds.w * 0.36,
            bounds.x + bounds.w * 0.975,
            y,
        );
    }

    /// Name, icon and description.
    fn label(&mut self, node: &Node, heading: Heading, host: Look) {
        let Heading {
            bounds,
            look,
            open,
            head,
            alpha,
        } = heading;
        let closed = 1.0 - open;
        let shape = shapes::shape_of(node.shape);
        let (bare, center, name_at) = (shape.bare, shape.center, shape.name);
        let room = shape.room.unwrap_or(Room {
            name: 0.88,
            description: 0.86,
        });
        let kind = kinds::kind_of(node.kind);
        let pictured = node.image.as_deref().is_some_and(|index| !index.is_empty())
            || node.icon.as_deref().is_some_and(|index| !index.is_empty());
        let (ink, dim) = if bare && open < 0.5 {
            (host.ink, host.dim)
        } else {
            (look.ink, look.dim)
        };
        let closed_px = util::clamp((bounds.w * 0.095).min(bounds.h * 0.15), 0.0, 26.0);
        let open_px = if kind.list {
            util::clamp(head * 0.6, 10.0, 30.0)
        } else {
            util::clamp(head * 0.42, 13.0, 30.0)
        };
        let small = if bare {
            util::clamp((bounds.w * 0.13).min(bounds.h * 0.14), 0.0, 20.0)
        } else {
            closed_px
        };
        let mut px = util::lerp(small, open_px, open);
        if px <= 3.0 {
            if bare && closed > 0.0 && bounds.w > 6.0 {
                let to = rect(
                    bounds.x + bounds.w * 0.2,
                    bounds.y + bounds.h * 0.1,
                    bounds.w * 0.6,
                    bounds.h * 0.6,
                );
                self.mark(node, to, ink, alpha * closed);
            }
            return;
        }
        let mut words = Words::new(Face::SansBold, px, ink, alpha);
        let max = bounds.w * room.name;
        let mut title_width = words.width(self.surface, &node.name);
        if title_width > max {
            px *= max / title_width;
            words = Words::new(Face::SansBold, px, ink, alpha);
            title_width = max;
        }
        let down = if kind.brief && !center {
            0.36
        } else if pictured {
            name_at.pictured
        } else if !node.description.is_empty() {
            name_at.described
        } else {
            name_at.alone
        };
        let closed_y = bounds.y + bounds.h * down;
        let x = util::lerp(
            if center {
                bounds.x + (bounds.w - title_width) / 2.0
            } else {
                bounds.x + bounds.w * 0.07
            },
            bounds.x + bounds.w * 0.028,
            open,
        );
        let y = util::lerp(closed_y, bounds.y + head * 0.6, open);
        words.put(self.surface, &node.name, x, y);
        if closed > 0.02 {
            let opacity = alpha * closed;
            if pictured && bare {
                let to = rect(
                    bounds.x + bounds.w * 0.15,
                    bounds.y + bounds.h * 0.06,
                    bounds.w * 0.7,
                    bounds.h * 0.66,
                );
                self.mark(node, to, ink, opacity);
            } else if pictured {
                let side = (bounds.h * 0.24).min(bounds.w * 0.2);
                let corner = (shape.icon)(bounds, side);
                self.mark(node, rect(corner.x, corner.y, side, side), ink, opacity);
            }
            let size = closed_px * 0.64;
            if size > 4.0 && !bare {
                let mut words = Words::new(Face::Sans, size, dim, opacity);
                if center {
                    words = words.align(Align::Center);
                }
                let at_x = if center {
                    bounds.x + bounds.w / 2.0
                } else {
                    bounds.x + bounds.w * 0.07
                };
                let most = if kind.brief || center || pictured {
                    2
                } else {
                    3
                };
                if !node.description.is_empty() {
                    let lines = self.texts.wrap(
                        self.surface,
                        &node.description,
                        words.font(),
                        bounds.w * room.description,
                        most,
                    );
                    for (index, text_line) in lines.iter().enumerate() {
                        words.put(
                            self.surface,
                            text_line,
                            at_x,
                            closed_y + closed_px * (1.15 + index as f64 * 0.82),
                        );
                    }
                }
                if !center
                    && !kind.brief
                    && let Some(inside) = contents(self.scene.diagram, node)
                {
                    words.align(Align::Left).put(
                        self.surface,
                        &inside,
                        bounds.x + bounds.w * 0.07,
                        bounds.y + bounds.h * 0.87,
                    );
                }
            }
        }
        if open > 0.02 && !node.description.is_empty() {
            let words = Words::new(Face::Sans, open_px * 0.66, look.dim, alpha * open);
            let spare = bounds.w * 0.94 - title_width - open_px * 1.2;
            if spare > 70.0 {
                self.put_cut(
                    words,
                    &node.description,
                    spare,
                    x + title_width + open_px * 0.8,
                    y + open_px * 0.08,
                );
            }
        }
    }

    #[expect(
        clippy::manual_midpoint,
        reason = "the recorded numbers are these, to the last bit"
    )]
    fn ink(&mut self, node: &Node, bounds: Rect, host: Look, alpha: f64) {
        if bounds.w > 4e6 {
            return;
        }
        let Some(places) = node.points.as_deref().filter(|places| places.len() >= 2) else {
            return;
        };
        let scale = bounds.w / node.w;
        let unit = bounds.w / UNIT;
        let at = |i: usize| pt(bounds.x + places[i] * unit, bounds.y + places[i + 1] * unit);
        let color = node
            .color
            .and_then(|c| self.style.theme.pen(c))
            .unwrap_or(host.ink);
        let path = &mut *self.path;
        path.clear();
        path.push(Seg::Move(at(0)));
        let mut i = 2;
        while i + 2 < places.len() {
            let (a, b) = (at(i), at(i + 2));
            path.push(Seg::Quad {
                control: a,
                to: pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
            });
            i += 2;
        }
        path.push(Seg::Line(at((places.len() - 2) & !1)));
        self.ends = Ends::Round;
        self.surface.shape(
            Shape::Path(path),
            None,
            Some(Stroke {
                color,
                alpha,
                width: f64::max(0.6, node.stroke_width.unwrap_or(0.0) * scale),
                ends: Ends::Round,
                dash: None,
            }),
        );
    }

    fn leaf(&mut self, id: BoxId, bounds: Rect, host: Look, alpha: f64) {
        let (diagram, theme) = (self.scene.diagram, self.style.theme);
        let node = &diagram[id];
        let scale = bounds.w / node.w;
        if kinds::is_ink(node.kind) {
            return self.ink(node, bounds, host, alpha);
        }
        let typed = self.style.typing.node == Some(id);
        if kinds::is_words(node.kind) {
            let px = node.font_size.unwrap_or(0.0) * scale;
            if !(2.5..=4000.0).contains(&px) || typed {
                return;
            }
            let color = node.color.and_then(|c| theme.pen(c)).unwrap_or(host.ink);
            let words = Words::new(Face::SansMedium, px, color, alpha);
            for (i, text_line) in node.name.split('\n').enumerate() {
                words.put(
                    self.surface,
                    text_line,
                    bounds.x,
                    bounds.y + (i as f64 + 0.5) * px * 1.3,
                );
            }
            return;
        }
        let look = theme::look(theme, diagram, id);
        let shadow = self.cut(rect(bounds.x + 2.0, bounds.y + 3.0, bounds.w, bounds.h));
        self.surface.shape(
            Shape::Round {
                rect: shadow,
                radius: 3.0,
            },
            solid(Color { r: 0, g: 0, b: 0 }, alpha * 0.13),
            None,
        );
        let card = self.cut(bounds);
        self.surface.shape(
            Shape::Round {
                rect: card,
                radius: 3.0,
            },
            solid(look.fill, alpha),
            None,
        );
        let mut px = bounds.w * 0.095;
        if px < 3.0 || typed {
            return;
        }
        let mut words = Words::new(Face::SansMedium, px, look.ink, alpha);
        let mut lines = None;
        for _ in 0..8 {
            words = Words::new(Face::SansMedium, px, look.ink, alpha);
            let wrapped =
                self.texts
                    .wrap(self.surface, &node.name, words.font(), bounds.w * 0.86, 60);
            let fits = wrapped.len() as f64 * px * 1.3 < bounds.h * 0.88;
            lines = Some(wrapped);
            if fits {
                break;
            }
            px *= 0.85;
        }
        for (i, text_line) in lines.as_deref().unwrap_or_default().iter().enumerate() {
            let y = bounds.y + bounds.h * 0.07 + (i as f64 + 0.5) * px * 1.3;
            words.put(self.surface, text_line, bounds.x + bounds.w * 0.07, y);
        }
    }

    // ---------- arrows ----------

    fn color_of(&self, arrow: &Arrow, look: &Look) -> Color {
        let theme = self.style.theme;
        // Lines on a dark fill are as in the dark theme, whatever the theme.
        let hot = if look.dark { Theme::Dark } else { theme };
        if let Some(note) = arrow.note {
            return mark_color(theme, note);
        }
        if arrow.on {
            let inward = arrow.way == Some(Way::In) && self.scene.edge != Some(arrow.edge);
            return hot.tone(if inward { Tone::Inward } else { Tone::Hot });
        }
        self.scene.diagram[arrow.edge]
            .color
            .and_then(|c| theme.pen(c))
            .unwrap_or(look.ink)
    }

    fn arrow(&mut self, arrow: &Arrow, bounds: Rect, mut alpha: f64, look: &Look) {
        let layout = self.layout;
        let pts = layout.points(arrow);
        let size = arrow.size;
        let color = self.color_of(arrow, look);
        if arrow.clipped {
            let to = self.cut(bounds);
            self.surface.clip(to);
        }
        let edge = &self.scene.diagram[arrow.edge];
        let width = if arrow.on || arrow.note.is_some() {
            2.5
        } else {
            1.6
        } * size;
        if arrow.note == Some(Mark::Delete) {
            alpha *= 0.55;
        }
        let dashed = edge.dash.is_some_and(|dash| dash != 0.0) || arrow.note == Some(Mark::Delete);
        let half = |p: Pt, q: Pt| (p.x - q.x).hypot(p.y - q.y) / 2.0;
        let path = &mut *self.path;
        path.clear();
        path.push(Seg::Move(pts[0]));
        for i in 1..pts.len().saturating_sub(1) {
            path.push(Seg::Corner {
                at: pts[i],
                towards: pts[i + 1],
                radius: (10.0 * size)
                    .min(half(pts[i], pts[i + 1]))
                    .min(half(pts[i], pts[i - 1])),
            });
        }
        path.push(Seg::Line(pts[pts.len() - 1]));
        let pen = Stroke {
            color,
            alpha,
            width,
            ends: Ends::Butt,
            dash: dashed.then_some([7.0 * size, 5.0 * size]),
        };
        self.surface.shape(Shape::Path(path), None, Some(pen));
        let links::Ends { tail, head } = links::ends_of(edge);
        let pen = Stroke { dash: None, ..pen };
        let (last, before) = (pts[pts.len() - 1], pts[pts.len() - 2]);
        tip(self.surface, head, last, before, size, pen, look.fill);
        tip(self.surface, tail, pts[0], pts[1], size, pen, look.fill);
        if arrow.clipped {
            self.surface.unclip();
        } else {
            self.ends = Ends::Butt;
        }
    }

    fn arrow_label(&mut self, label: &Label, bounds: Rect, alpha: f64, look: &Look) {
        let layout = self.layout;
        let arrow = &layout.arrows[label.arrow as usize];
        let text = self.scene.diagram[arrow.edge]
            .label
            .as_deref()
            .unwrap_or_default();
        let color = self.color_of(arrow, look);
        if arrow.clipped {
            let to = self.cut(bounds);
            self.surface.clip(to);
        }
        if let Some(back) = label.spot.back {
            self.surface.shape(
                Shape::Round {
                    rect: back,
                    radius: 4.0,
                },
                solid(look.fill, alpha),
                None,
            );
        }
        let at = label.spot.rect.center();
        let words = Words::new(Face::SansMedium, label.font_size, color, alpha);
        self.surface.text(Text {
            text,
            face: words.face,
            px: words.px,
            at,
            align: Align::Center,
            up: label.spot.up,
            fill: Fill { color, alpha },
        });
        if arrow.clipped {
            self.surface.unclip();
        }
    }

    /// Dashed outlines and a sign on what would change, drawn over everything else. The sign means it never rests on
    /// colour alone.
    fn badge(&mut self, bounds: Rect, mark: Mark, alpha: f64) {
        let color = mark_color(self.style.theme, mark);
        let opacity = 1f64.min(alpha * if mark == Mark::Delete { 2.5 } else { 1.0 });
        let around = self.cut(rect(
            bounds.x - 4.0,
            bounds.y - 4.0,
            bounds.w + 8.0,
            bounds.h + 8.0,
        ));
        self.surface.shape(
            Shape::Round {
                rect: around,
                radius: 12f64.min(bounds.w * 0.05 + 3.0),
            },
            None,
            self.held(line(color, 2.5, opacity, Some([8.0, 5.0]))),
        );
        if bounds.w < 36.0 || bounds.h < 14.0 {
            return;
        }
        self.surface.shape(
            Shape::Ellipse {
                center: pt(bounds.x + bounds.w, bounds.y),
                radii: pt(10.0, 10.0),
            },
            solid(color, opacity),
            None,
        );
        Words::new(Face::SansBold, 15.0, self.tone(Tone::Bg), opacity)
            .align(Align::Center)
            .put(
                self.surface,
                mark_sign(mark).text,
                bounds.x + bounds.w,
                bounds.y + 1.0,
            );
    }
}

/// Draws the end of an arrow at `z`, coming from `y`. `ground` is the background, for hollow shapes.
fn tip<S: Surface + ?Sized>(
    surface: &mut S,
    kind: End,
    end: Pt,
    from: Pt,
    size: f64,
    pen: Stroke,
    ground: Color,
) {
    if kind == End::Nothing {
        return;
    }
    let angle = (end.y - from.y).atan2(end.x - from.x);
    let (sin, cos) = angle.sin_cos();
    // A point so far back along the line, and so far to one side.
    let at = |back: f64, side: f64| {
        pt(
            end.x - back * size * cos - side * size * sin,
            end.y - back * size * sin + side * size * cos,
        )
    };
    let fill = Fill {
        color: pen.color,
        alpha: pen.alpha,
    };
    let hollow = solid(ground, pen.alpha);
    let three = |surface: &mut S, angle: Pt, b: Pt, c: Pt| {
        surface.shape(
            Shape::Path(&[Seg::Move(angle), Seg::Line(b), Seg::Line(c)]),
            None,
            Some(pen),
        );
    };
    let two = |surface: &mut S, angle: Pt, b: Pt| {
        surface.shape(
            Shape::Path(&[Seg::Move(angle), Seg::Line(b)]),
            None,
            Some(pen),
        );
    };
    match kind {
        End::Arrow => surface.shape(
            Shape::Path(&[
                Seg::Move(end),
                Seg::Line(at(10.0, 4.4)),
                Seg::Line(at(10.0, -4.4)),
                Seg::Close,
            ]),
            Some(fill),
            None,
        ),
        End::Open => three(surface, at(9.0, 5.0), end, at(9.0, -5.0)),
        End::Triangle => surface.shape(
            Shape::Path(&[
                Seg::Move(end),
                Seg::Line(at(13.0, 7.0)),
                Seg::Line(at(13.0, -7.0)),
                Seg::Close,
            ]),
            hollow,
            Some(pen),
        ),
        End::Diamond => surface.shape(
            Shape::Path(&[
                Seg::Move(end),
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
                three(surface, at(0.0, 6.0), at(11.0, 0.0), at(0.0, -6.0));
            } else {
                two(surface, at(6.0, 6.0), at(6.0, -6.0));
            }
            if matches!(kind, End::ZeroOne | End::ZeroMany) {
                let circle = Seg::Arc {
                    center: at(15.0, 0.0),
                    radii: pt(3.8 * size, 3.8 * size),
                    from: 0.0,
                    to: 2.0 * PI,
                };
                surface.shape(Shape::Path(&[circle, Seg::Close]), hollow, Some(pen));
            } else {
                let b = if kind == End::One { 10.0 } else { 14.0 };
                two(surface, at(b, 6.0), at(b, -6.0));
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
        *self = Self::default();
    }

    /// What the last frame was made of, for clicks and steering.
    #[must_use]
    pub fn layout(&self) -> &Layout {
        self.layouter.last()
    }

    /// Works out a scene without drawing it, for clicks on what has not been drawn yet.
    pub fn arrange<R: Ruler + ?Sized>(&mut self, scene: &Scene<'_>, ruler: &mut R) -> &Layout {
        self.layouter.layout(scene, ruler)
    }

    /// Draws a scene, and gives back what was worked out for it.
    pub fn paint<S: Surface + ?Sized>(
        &mut self,
        g: &mut S,
        scene: &Scene<'_>,
        style: &Style,
    ) -> &Layout {
        if g.revision() != self.measured {
            self.measured = g.revision();
            self.texts.clear();
        }
        self.layouter.layout(scene, g);
        let layout = self.layouter.last();
        let diagram = scene.diagram;
        let mut draw = Draw {
            surface: g,
            scene,
            style,
            layout,
            texts: &mut self.texts,
            path: &mut self.path,
            ends: Ends::Butt,
            picture_sizes: HashMap::new(),
        };
        let window = rect(0.0, 0.0, scene.w, scene.h);
        draw.surface.shape(
            Shape::Rect(window),
            solid(style.theme.tone(Tone::Bg), 1.0),
            None,
        );
        if let Some(top) = layout.start() {
            let mut base = top;
            while kinds::is_frame(diagram[base].kind) {
                let Some(p) = diagram.up(base) else { break };
                base = p;
            }
            if base != diagram.root() {
                let ground = theme::look(style.theme, diagram, base).fill;
                draw.surface
                    .shape(Shape::Rect(window), solid(ground, 1.0), None);
            }
            draw.paint(0, theme::look(style.theme, diagram, top));
            if scene.marks.is_some() {
                for seen in &layout.seen {
                    if let Some(note) = seen.note {
                        draw.badge(seen.rect, note, seen.alpha);
                    }
                }
            }
        }
        self.layouter.last()
    }
}
