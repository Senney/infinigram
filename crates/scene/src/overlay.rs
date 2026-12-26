//! What is drawn over the diagram: selection outlines, handles, arrow dots, and the guides of a gesture. It is given as
//! plain data, in window units, so that the app's gestures can fill it in. Ported from `marks` and `ring` in
//! `src/main.ts` and `src/stage.ts`, and the drawing in `src/gestures.ts`.

use infinigram_core::kinds::{self, Tone};
use infinigram_core::model::{BoxId, Diagram, EdgeId};
use infinigram_draw::{Color, Ends, Fill, Pt, Rect, Seg, Shape, Stroke, Surface, pt, rect};

use crate::bend::{self, Dot, Guide};
use crate::layout::Layout;
use crate::paint;
use crate::theme::Theme;
use crate::view::View;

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
        diagram: &Diagram,
        layout: &Layout,
        selected: &[BoxId],
        edge: Option<EdgeId>,
        drag: Option<Drag>,
    ) -> Overlay {
        let mut overlay = Overlay::default();
        for &id in selected {
            let bounds = self.rect(diagram, id);
            if bounds.w > 3.0 {
                overlay.rings.push(bounds);
            }
        }
        if let [one] = selected
            && self.movable(diagram, *one)
        {
            if !kinds::is_ink(diagram[*one].kind) {
                let bounds = self.rect(diagram, *one);
                overlay.corner = (bounds.w > 24.0).then_some(bounds);
            }
            if drag.is_none() && self.shows_handles(diagram, *one) {
                overlay.handles = Some(self.handles(diagram, *one));
            }
        }
        if let Some(edge) = edge
            && drag.is_none_or(|drag_so_far| !drag_so_far.moved || drag_so_far.keeps_dots)
        {
            overlay.dots = bend::dots(self, diagram, layout, edge);
        }
        overlay
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a surface takes one that may be absent"
)]
fn stroke(color: Color, width: f64, dash: Option<[f64; 2]>, ends: Ends) -> Option<Stroke> {
    Some(Stroke {
        color,
        alpha: 1.0,
        width,
        ends,
        dash,
    })
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "a surface takes one that may be absent"
)]
fn fill(color: Color) -> Option<Fill> {
    Some(Fill { color, alpha: 1.0 })
}

/// Draws an overlay in a window `w` by `h`.
pub fn paint_overlay<S: Surface + ?Sized>(
    surface: &mut S,
    overlay: &Overlay,
    theme: Theme,
    w: f64,
    h: f64,
) {
    let hot = theme.tone(Tone::Hot);
    let white = theme.tone(Tone::White);
    // An outline just outside a box.
    let ring = |surface: &mut S, bounds: Rect, margin: f64, width: f64| {
        let around = paint::cut_rect(
            rect(
                bounds.x - margin,
                bounds.y - margin,
                bounds.w + 2.0 * margin,
                bounds.h + 2.0 * margin,
            ),
            w,
            h,
        );
        surface.shape(
            Shape::Round {
                rect: around,
                radius: 12f64.min(bounds.w * 0.2 + margin),
            },
            None,
            stroke(hot, width, None, Ends::Butt),
        );
    };
    for &bounds in &overlay.rings {
        ring(surface, bounds, 3.0, 2.5);
    }
    if let Some(bounds) = overlay.corner {
        let to = rect(
            bounds.x + bounds.w - 4.0,
            bounds.y + bounds.h - 4.0,
            11.0,
            11.0,
        );
        surface.shape(Shape::Rect(to), fill(hot), None);
    }
    for p in overlay.handles.iter().flatten() {
        surface.shape(
            Shape::Ellipse {
                center: *p,
                radii: pt(5.0, 5.0),
            },
            fill(hot),
            None,
        );
    }
    for dot in &overlay.dots {
        let size = if dot.solid { 6.0 } else { 4.5 };
        let (inside, around, width) = if dot.solid {
            (hot, white, 2.0)
        } else {
            (white, hot, 1.75)
        };
        surface.shape(
            Shape::Ellipse {
                center: dot.at,
                radii: pt(size, size),
            },
            fill(inside),
            stroke(around, width, None, Ends::Butt),
        );
    }
    for &[x1, y1, x2, y2] in &overlay.guides {
        surface.shape(
            Shape::Path(&[Seg::Move(pt(x1, y1)), Seg::Line(pt(x2, y2))]),
            None,
            stroke(hot, 1.0, None, Ends::Butt),
        );
    }
    if let Some(bounds) = overlay.drop {
        ring(surface, bounds, -4.0, 3.0);
    }
    if let Some(bounds) = overlay.frame {
        let segs = [
            Seg::Move(pt(bounds.x, bounds.y)),
            Seg::Line(pt(bounds.x + bounds.w, bounds.y)),
            Seg::Line(pt(bounds.x + bounds.w, bounds.y + bounds.h)),
            Seg::Line(pt(bounds.x, bounds.y + bounds.h)),
            Seg::Close,
        ];
        surface.shape(
            Shape::Path(&segs),
            None,
            stroke(hot, 2.0, Some([7.0, 5.0]), Ends::Butt),
        );
    }
    if let Some(link) = overlay.link {
        surface.shape(
            Shape::Path(&[Seg::Move(link.from.center()), Seg::Line(link.to)]),
            None,
            stroke(hot, 2.5, None, Ends::Butt),
        );
        ring(surface, link.from, 3.0, 2.5);
        if let Some(target) = link.target {
            ring(surface, target, 3.0, 2.5);
        }
    }
    if let Some(ink) = &overlay.ink {
        let segs: Vec<Seg> = ink
            .pts
            .iter()
            .enumerate()
            .map(|(i, &p)| if i == 0 { Seg::Move(p) } else { Seg::Line(p) })
            .collect();
        surface.shape(
            Shape::Path(&segs),
            None,
            stroke(ink.color, 2.5, None, Ends::Round),
        );
    }
}
