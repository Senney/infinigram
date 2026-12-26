//! What is drawn over the diagram: selection outlines, handles, arrow dots, and the guides of a gesture. It is given as
//! plain data, in window units, so that the app's gestures can fill it in. Ported from `marks` and `ring` in
//! `src/main.ts` and `src/stage.ts`, and the drawing in `src/gestures.ts`.

use infinigram_core::kinds::{self, Tone};
use infinigram_core::model::{BoxId, Diagram, EdgeId};
use infinigram_draw::{Color, Ends, Fill, Pt, Rect, Seg, Shape, Stroke, Surface, pt, rect};

use crate::bend::{self, Dot, Guide};
use crate::camera::View;
use crate::layout::Layout;
use crate::paint;
use crate::theme::Theme;

/// An arrow being pulled out of a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pull {
    /// The box it comes from.
    pub from: Rect,
    /// Where the pointer is.
    pub to: Pt,
    /// The box it would join.
    pub target: Option<Rect>,
}

/// A line being drawn by hand.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroking {
    /// The places so far.
    pub pts: Vec<Pt>,
    /// The ink of the box that it is drawn in.
    pub color: Color,
}

/// Everything to draw over the diagram. Fields that are empty draw nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    /// The selected boxes.
    pub rings: Vec<Rect>,
    /// The one selected box that can be resized by its corner.
    pub corner: Option<Rect>,
    /// The places around a selected box where an arrow can be pulled out.
    pub handles: Option<[Pt; 4]>,
    /// The dots of the selected arrow.
    pub dots: Vec<Dot>,
    /// Lines that show what something is lined up with.
    pub guides: Vec<Guide>,
    /// The box that what is dragged would drop into.
    pub drop: Option<Rect>,
    /// A frame being dragged out, to select or to make a box.
    pub frame: Option<Rect>,
    /// An arrow being pulled out.
    pub link: Option<Pull>,
    /// A line being drawn by hand.
    pub ink: Option<Stroking>,
}

/// What the pointer is doing, as far as it decides what the selection shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drag {
    /// It has moved far enough to be more than a click.
    pub moved: bool,
    /// The selected arrow keeps its dots meanwhile.
    pub keeps_dots: bool,
}

impl View {
    /// The outlines, handles and dots of what is selected. `drag` is what the pointer is doing, if it is down, and
    /// `layout` is what was last drawn in the window.
    pub fn marks(
        &self,
        d: &Diagram,
        layout: &Layout,
        selected: &[BoxId],
        edge: Option<EdgeId>,
        drag: Option<Drag>,
    ) -> Overlay {
        let mut over = Overlay::default();
        for &n in selected {
            let r = self.rect(d, n);
            if r.w > 3.0 {
                over.rings.push(r);
            }
        }
        if let [one] = selected
            && self.movable(d, *one)
        {
            if !kinds::is_ink(d[*one].kind) {
                let r = self.rect(d, *one);
                over.corner = (r.w > 24.0).then_some(r);
            }
            if drag.is_none() && self.shows_handles(d, *one) {
                over.handles = Some(self.handles(d, *one));
            }
        }
        if let Some(e) = edge
            && drag.is_none_or(|g| !g.moved || g.keeps_dots)
        {
            over.dots = bend::dots(self, d, layout, e);
        }
        over
    }
}

fn stroke(color: Color, width: f64, dash: Option<[f64; 2]>, ends: Ends) -> Option<Stroke> {
    Some(Stroke {
        color,
        alpha: 1.0,
        width,
        ends,
        dash,
    })
}

fn fill(color: Color) -> Option<Fill> {
    Some(Fill { color, alpha: 1.0 })
}

/// Draws an overlay in a window `w` by `h`.
pub fn paint_overlay<S: Surface + ?Sized>(g: &mut S, o: &Overlay, theme: Theme, w: f64, h: f64) {
    let hot = theme.tone(Tone::Hot);
    let white = theme.tone(Tone::White);
    // An outline just outside a box.
    let ring = |g: &mut S, r: Rect, m: f64, width: f64| {
        let around = paint::cut_rect(rect(r.x - m, r.y - m, r.w + 2.0 * m, r.h + 2.0 * m), w, h);
        g.shape(
            Shape::Round(around, 12f64.min(r.w * 0.2 + m)),
            None,
            stroke(hot, width, None, Ends::Butt),
        );
    };
    for &r in &o.rings {
        ring(g, r, 3.0, 2.5);
    }
    if let Some(r) = o.corner {
        let to = rect(r.x + r.w - 4.0, r.y + r.h - 4.0, 11.0, 11.0);
        g.shape(Shape::Rect(to), fill(hot), None);
    }
    for p in o.handles.iter().flatten() {
        g.shape(Shape::Ellipse(*p, pt(5.0, 5.0)), fill(hot), None);
    }
    for dot in &o.dots {
        let size = if dot.solid { 6.0 } else { 4.5 };
        let (inside, around, width) = if dot.solid {
            (hot, white, 2.0)
        } else {
            (white, hot, 1.75)
        };
        g.shape(
            Shape::Ellipse(dot.at, pt(size, size)),
            fill(inside),
            stroke(around, width, None, Ends::Butt),
        );
    }
    for &[a, b, c, d] in &o.guides {
        g.shape(
            Shape::Path(&[Seg::Move(pt(a, b)), Seg::Line(pt(c, d))]),
            None,
            stroke(hot, 1.0, None, Ends::Butt),
        );
    }
    if let Some(r) = o.drop {
        ring(g, r, -4.0, 3.0);
    }
    if let Some(r) = o.frame {
        let segs = [
            Seg::Move(pt(r.x, r.y)),
            Seg::Line(pt(r.x + r.w, r.y)),
            Seg::Line(pt(r.x + r.w, r.y + r.h)),
            Seg::Line(pt(r.x, r.y + r.h)),
            Seg::Close,
        ];
        g.shape(
            Shape::Path(&segs),
            None,
            stroke(hot, 2.0, Some([7.0, 5.0]), Ends::Butt),
        );
    }
    if let Some(link) = o.link {
        g.shape(
            Shape::Path(&[Seg::Move(link.from.center()), Seg::Line(link.to)]),
            None,
            stroke(hot, 2.5, None, Ends::Butt),
        );
        ring(g, link.from, 3.0, 2.5);
        if let Some(target) = link.target {
            ring(g, target, 3.0, 2.5);
        }
    }
    if let Some(ink) = &o.ink {
        let segs: Vec<Seg> = ink
            .pts
            .iter()
            .enumerate()
            .map(|(i, &p)| if i == 0 { Seg::Move(p) } else { Seg::Line(p) })
            .collect();
        g.shape(
            Shape::Path(&segs),
            None,
            stroke(ink.color, 2.5, None, Ends::Round),
        );
    }
}
