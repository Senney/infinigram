//! What a person is looking at: zoom and pan, and what is under the pointer. A view is a plain value, and drawing
//! takes a view and a diagram.

use std::cell::RefCell;

use infinigram_core::model::{BoxId, Diagram, EdgeId, UNIT};
use infinigram_core::propose::Marks;
use infinigram_core::util;
use infinigram_draw::{Pt, Rect, pt, rect};

use crate::layout::{Hit, Layout, Scene};
use crate::places::{self, Camera, Frame, Positions, Space};

/// What the wheel does when neither Ctrl nor Shift is held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wheeling {
    /// It zooms.
    Zooms,
    /// It pans.
    Pans,
}

/// A turn of the wheel or a trackpad pinch, with the fields a browser gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wheel {
    /// 0 for pixels, 1 for lines, 2 for pages.
    pub delta_mode: u32,
    /// Sideways.
    pub delta_x: f64,
    /// Up and down.
    pub delta_y: f64,
    /// Control is held, or it is a pinch.
    pub ctrl: bool,
    /// The command key is held.
    pub meta: bool,
    /// Shift is held.
    pub shift: bool,
}

/// A window onto a diagram.
#[derive(Debug, Clone)]
pub struct View {
    /// Width of the window.
    pub w: f64,
    /// Height of the window.
    pub h: f64,
    /// Where the person is looking. Set it with [`View::look`] so that it stays settled.
    pub camera: Camera,
    /// Space taken by the panel on the left.
    pub inset: f64,
    /// Space taken by the suggested changes bar at the bottom.
    pub foot: f64,
    positions: RefCell<Positions>,
}

fn over(bounds: Rect, x: f64, y: f64) -> bool {
    x >= bounds.x && y >= bounds.y && x <= bounds.x + bounds.w && y <= bounds.y + bounds.h
}

/// How far a point is from a piece of a line.
fn to_segment(x: f64, y: f64, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let long = dx * dx + dy * dy;
    let t = util::clamp(
        ((x - a.x) * dx + (y - a.y) * dy) / if long == 0.0 { 1.0 } else { long },
        0.0,
        1.0,
    );
    (x - a.x - t * dx).hypot(y - a.y - t * dy)
}

fn near_ink(diagram: &Diagram, id: BoxId, bounds: Rect, x: f64, y: f64) -> bool {
    let node = &diagram[id];
    let Some(places) = node.points.as_deref() else {
        return false;
    };
    let unit = bounds.w / UNIT;
    let near = f64::max(
        8.0,
        (node.stroke_width.unwrap_or(0.0) * bounds.w) / node.w / 2.0 + 4.0,
    );
    let at = |i: usize| pt(bounds.x + places[i] * unit, bounds.y + places[i + 1] * unit);
    (2..places.len().saturating_sub(1))
        .step_by(2)
        .any(|i| to_segment(x, y, at(i - 2), at(i)) < near)
}

impl View {
    /// A window of this size, with the whole diagram in it.
    pub fn new(diagram: &Diagram, w: f64, h: f64) -> Self {
        let mut view = Self::at(
            w,
            h,
            Camera {
                box_id: diagram.root(),
                x: 0.0,
                y: 0.0,
                scale: 1.0,
            },
        );
        view.look(diagram, view.frame(diagram, diagram.root()));
        view
    }

    /// A window with a camera that is taken as it is.
    #[must_use]
    pub fn at(w: f64, h: f64, camera: Camera) -> Self {
        Self {
            w,
            h,
            camera,
            inset: 0.0,
            foot: 0.0,
            positions: RefCell::default(),
        }
    }

    /// The window and what covers parts of it.
    pub fn frame_size(&self) -> Frame {
        Frame {
            w: self.w,
            h: self.h,
            inset: self.inset,
            foot: self.foot,
        }
    }

    /// What this view shows, for drawing, with what is selected and pointed out.
    pub fn scene<'diagram>(
        &self,
        diagram: &'diagram Diagram,
        boxes: &'diagram [BoxId],
        edge: Option<EdgeId>,
        marks: Option<&'diagram Marks>,
    ) -> Scene<'diagram> {
        Scene {
            diagram,
            camera: self.camera,
            w: self.w,
            h: self.h,
            inset: self.inset,
            boxes,
            edge,
            marks,
        }
    }

    /// Positions on screen, worked out afresh.
    fn with<T>(&self, diagram: &Diagram, ask: impl FnOnce(&mut Positions) -> T) -> T {
        let mut positions = self.positions.borrow_mut();
        positions.reset(diagram, self.camera, self.w, self.h);
        ask(&mut positions)
    }

    /// Holds the camera in the deepest box that fills the window. Call after the window or the diagram changed.
    pub fn rebase(&mut self, diagram: &Diagram) {
        self.camera = places::settle(diagram, self.camera, self.w, self.h);
    }

    /// Makes sure the camera's box is still there, after a change to the diagram, and settles the view.
    pub fn changed(&mut self, diagram: &Diagram) {
        if !diagram.contains(self.camera.box_id) {
            self.camera = self.frame(diagram, diagram.root());
        }
        self.rebase(diagram);
    }

    /// Gives the window a new size. A view that showed the whole diagram goes on doing so.
    pub fn resize(&mut self, diagram: &Diagram, w: f64, h: f64) {
        let fitted = self.is_fitted(diagram);
        (self.w, self.h) = (w, h);
        if fitted {
            self.camera = self.frame(diagram, diagram.root());
        }
        self.rebase(diagram);
    }

    /// Looks from here. A flight under way should be dropped first.
    pub fn look(&mut self, diagram: &Diagram, at: Camera) {
        self.camera = at;
        self.rebase(diagram);
    }

    /// Zooms by `z` while the point `(px, py)` stays where it is.
    pub fn zoom_at(&mut self, diagram: &Diagram, px: f64, py: f64, factor: f64) {
        let mut camera = self.camera;
        let held_x = camera.x + (px - self.w / 2.0) / camera.scale;
        let held_y = camera.y + (py - self.h / 2.0) / camera.scale;
        camera.scale *= factor;
        camera.x = held_x - (px - self.w / 2.0) / camera.scale;
        camera.y = held_y - (py - self.h / 2.0) / camera.scale;
        self.look(diagram, camera);
    }

    /// Moves the diagram by a distance on screen.
    pub fn pan(&mut self, diagram: &Diagram, dx: f64, dy: f64) {
        let camera = self.camera;
        self.look(
            diagram,
            Camera {
                x: camera.x - dx / camera.scale,
                y: camera.y - dy / camera.scale,
                ..camera
            },
        );
    }

    /// Scrolling and trackpad pinches, at a point.
    pub fn wheel(&mut self, diagram: &Diagram, turn: Wheel, x: f64, y: f64, alone: Wheeling) {
        let unit = match turn.delta_mode {
            1 => 18.0,
            2 => 300.0,
            _ => 1.0,
        };
        if turn.ctrl || turn.meta || (alone == Wheeling::Zooms && !turn.shift) {
            let rate = if turn.ctrl && turn.delta_y.abs() < 50.0 {
                0.01
            } else {
                0.0022
            };
            let factor = (-util::clamp(turn.delta_y * unit, -160.0, 160.0) * rate).exp();
            return self.zoom_at(diagram, x, y, factor);
        }
        let sideways = turn.shift && turn.delta_x == 0.0;
        let dx = if sideways { turn.delta_y } else { turn.delta_x };
        let dy = if sideways { 0.0 } else { turn.delta_y };
        self.pan(diagram, -dx * unit, -dy * unit);
    }

    /// The camera that fits a box in the window.
    pub fn frame(&self, diagram: &Diagram, id: BoxId) -> Camera {
        places::fit(diagram, id, self.frame_size())
    }

    /// Whether the whole diagram is shown, as "Fit" does it.
    pub fn is_fitted(&self, diagram: &Diagram) -> bool {
        self.camera.box_id == diagram.root()
            && (self.camera.scale / self.frame(diagram, diagram.root()).scale - 1.0).abs() < 0.01
    }

    /// Where the inside of a box starts on screen, and pixels per unit there.
    pub fn space(&self, diagram: &Diagram, id: BoxId) -> Space {
        self.with(diagram, |at| at.space(diagram, id))
    }

    /// The rectangle of a box on screen.
    pub fn rect(&self, diagram: &Diagram, id: BoxId) -> Rect {
        self.with(diagram, |at| at.rect(diagram, id))
    }

    /// 0 when a box is closed, 1 when its contents are fully shown.
    pub fn openness(&self, diagram: &Diagram, id: BoxId) -> f64 {
        places::openness(diagram, id, self.rect(diagram, id))
    }

    /// Whether a box fills the window.
    pub fn covers(&self, bounds: Rect) -> bool {
        bounds.x <= 0.0
            && bounds.y <= 0.0
            && bounds.x + bounds.w >= self.w
            && bounds.y + bounds.h >= self.h
    }

    /// The smallest rectangle on screen around these boxes.
    pub fn bounds_of(&self, diagram: &Diagram, ids: &[BoxId]) -> Rect {
        self.with(diagram, |positions| {
            let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
            let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &id in ids {
                let bounds = positions.rect(diagram, id);
                x0 = x0.min(bounds.x);
                y0 = y0.min(bounds.y);
                x1 = x1.max(bounds.x + bounds.w);
                y1 = y1.max(bounds.y + bounds.h);
            }
            rect(x0, y0, x1 - x0, y1 - y0)
        })
    }

    /// The deepest box that fills most of the window: "where you are".
    #[expect(
        clippy::manual_midpoint,
        reason = "the recorded numbers are these, to the last bit"
    )]
    pub fn here(&self, diagram: &Diagram) -> BoxId {
        self.with(diagram, |positions| {
            let mut id = self.camera.box_id;
            loop {
                let found = diagram.kids(id).iter().copied().find(|&k| {
                    if diagram[k].kind.is_leaf() {
                        return false;
                    }
                    let bounds = positions.rect(diagram, k);
                    over(bounds, (self.w + self.inset) / 2.0, self.h / 2.0)
                        && (bounds.w > (self.w - self.inset) * 0.55 || bounds.h > self.h * 0.6)
                        && places::openness(diagram, k, bounds) > 0.5
                });
                let Some(child) = found else { return id };
                id = child;
            }
        })
    }

    /// The deepest visible box under a point, leaving out those that `skip` names and all in them.
    pub fn hit_skipping(
        &self,
        diagram: &Diagram,
        x: f64,
        y: f64,
        skip: impl Fn(BoxId) -> bool,
    ) -> BoxId {
        self.with(diagram, |positions| {
            let mut id = self.camera.box_id;
            while let Some(parent) = diagram.up(id) {
                if over(positions.rect(diagram, id), x, y) {
                    break;
                }
                id = parent;
            }
            loop {
                let bounds = positions.rect(diagram, id);
                if places::openness(diagram, id, bounds) < 0.5 {
                    return id;
                }
                let found = diagram.kids(id).iter().rev().copied().find(|&k| {
                    if skip(k) {
                        return false;
                    }
                    let bounds = positions.rect(diagram, k);
                    if diagram[k].kind.is_ink() {
                        near_ink(diagram, k, bounds, x, y)
                    } else {
                        bounds.w > 6.0 && over(bounds, x, y)
                    }
                });
                let Some(child) = found else { return id };
                id = child;
            }
        })
    }

    /// The deepest visible box under a point.
    pub fn hit(&self, diagram: &Diagram, x: f64, y: f64) -> BoxId {
        self.hit_skipping(diagram, x, y, |_| false)
    }

    /// The open box under a point: where something dropped there would go.
    pub fn room(&self, diagram: &Diagram, x: f64, y: f64, skip: impl Fn(BoxId) -> bool) -> BoxId {
        let id = self.hit_skipping(diagram, x, y, |k| diagram[k].kind.is_leaf() || skip(k));
        match diagram.up(id) {
            Some(parent) if self.openness(diagram, id) < 0.5 => parent,
            _ => id,
        }
    }

    /// Whether a box can be dragged: not the outermost, and not one that fills the window.
    pub fn movable(&self, diagram: &Diagram, id: BoxId) -> bool {
        diagram.up(id).is_some() && !self.covers(self.rect(diagram, id))
    }

    /// The arrow nearest to a point, if one is close enough to mean. `layout` is what was last drawn in the window.
    pub fn hit_edge(&self, layout: &Layout, x: f64, y: f64) -> Option<EdgeId> {
        let mut best = None;
        let mut near = 7.0;
        for &Hit {
            edge,
            from: p,
            to: q,
        } in &layout.hits
        {
            let away = to_segment(x, y, p, q);
            if away < 7.0 && away <= near {
                best = Some(edge);
                near = away;
            }
        }
        best
    }

    /// Whether an arrow can join two boxes.
    pub fn can_link(&self, diagram: &Diagram, a: Option<BoxId>, b: Option<BoxId>) -> bool {
        let (Some(a), Some(b)) = (a, b) else {
            return false;
        };
        a != b
            && diagram.up(a).is_some()
            && diagram.up(b).is_some()
            && !diagram.inside(a, b)
            && !diagram.inside(b, a)
    }

    /// The four places beside a selected box where an arrow can be pulled out: right, below, left and above.
    pub fn handles(&self, diagram: &Diagram, id: BoxId) -> [Pt; 4] {
        let bounds = self.rect(diagram, id);
        let gap = 16.0;
        [
            pt(bounds.x + bounds.w + gap, bounds.y + bounds.h / 2.0),
            pt(bounds.x + bounds.w / 2.0, bounds.y + bounds.h + gap),
            pt(bounds.x - gap, bounds.y + bounds.h / 2.0),
            pt(bounds.x + bounds.w / 2.0, bounds.y - gap),
        ]
    }

    /// Whether a selected box shows those four places.
    pub fn shows_handles(&self, diagram: &Diagram, id: BoxId) -> bool {
        let bounds = self.rect(diagram, id);
        !diagram[id].kind.is_leaf()
            && self.movable(diagram, id)
            && bounds.w > 50.0
            && bounds.h > 24.0
    }
}
