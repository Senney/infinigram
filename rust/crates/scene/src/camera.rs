//! What a person is looking at: zoom, pan and flying, and what is under the pointer. A view is a plain value, and
//! drawing takes a view and a diagram. Ported from `src/camera.ts` and `src/geometry.ts`.

use std::cell::RefCell;

use infinigram_core::kinds::{is_ink, is_leaf};
use infinigram_core::model::{BoxId, Diagram, EdgeId, UNIT};
use infinigram_core::propose::Marks;
use infinigram_core::util::clamp;
use infinigram_draw::{Pt, Rect, pt, rect};

use crate::layout::{Layout, Scene};
use crate::places::{self, Camera, Frame, Space, Where, openness};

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
pub struct View {
    /// Width of the window.
    pub w: f64,
    /// Height of the window.
    pub h: f64,
    /// Where the person is looking. Set it with [`View::look`] so that it stays settled.
    pub cam: Camera,
    /// Space taken by the panel on the left.
    pub inset: f64,
    /// Space taken by the suggested changes bar at the bottom.
    pub foot: f64,
    at: RefCell<Where>,
}

fn over(r: Rect, x: f64, y: f64) -> bool {
    x >= r.x && y >= r.y && x <= r.x + r.w && y <= r.y + r.h
}

/// How far a point is from a piece of a line.
pub(crate) fn to_segment(x: f64, y: f64, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let long = dx * dx + dy * dy;
    let t = clamp(
        ((x - a.x) * dx + (y - a.y) * dy) / if long == 0.0 { 1.0 } else { long },
        0.0,
        1.0,
    );
    (x - a.x - t * dx).hypot(y - a.y - t * dy)
}

fn near_ink(d: &Diagram, n: BoxId, r: Rect, x: f64, y: f64) -> bool {
    let b = &d[n];
    let Some(p) = b.pts.as_deref() else {
        return false;
    };
    let s = r.w / UNIT;
    let near = f64::max(8.0, (b.sw.unwrap_or(0.0) * r.w) / b.w / 2.0 + 4.0);
    let at = |i: usize| pt(r.x + p[i] * s, r.y + p[i + 1] * s);
    (2..p.len().saturating_sub(1))
        .step_by(2)
        .any(|i| to_segment(x, y, at(i - 2), at(i)) < near)
}

impl View {
    /// A window of this size, with the whole diagram in it.
    pub fn new(d: &Diagram, w: f64, h: f64) -> View {
        let mut view = View::at(
            w,
            h,
            Camera {
                f: d.root(),
                x: 0.0,
                y: 0.0,
                k: 1.0,
            },
        );
        view.look(d, view.frame(d, d.root()));
        view
    }

    /// A window with a camera that is taken as it is.
    pub fn at(w: f64, h: f64, cam: Camera) -> View {
        View {
            w,
            h,
            cam,
            inset: 0.0,
            foot: 0.0,
            at: RefCell::default(),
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
    pub fn scene<'a>(
        &self,
        d: &'a Diagram,
        boxes: &'a [BoxId],
        edge: Option<EdgeId>,
        marks: Option<&'a Marks>,
    ) -> Scene<'a> {
        Scene {
            d,
            cam: self.cam,
            w: self.w,
            h: self.h,
            inset: self.inset,
            boxes,
            edge,
            marks,
        }
    }

    /// Positions on screen, worked out afresh.
    fn with<T>(&self, d: &Diagram, f: impl FnOnce(&mut Where) -> T) -> T {
        let mut at = self.at.borrow_mut();
        at.reset(d, self.cam, self.w, self.h);
        f(&mut at)
    }

    /// Holds the camera in the deepest box that fills the window. Call after the window or the diagram changed.
    pub fn rebase(&mut self, d: &Diagram) {
        self.cam = places::settle(d, self.cam, self.w, self.h);
    }

    /// Makes sure the camera's box is still there, after a change to the diagram, and settles the view.
    pub fn changed(&mut self, d: &Diagram) {
        if !d.contains(self.cam.f) {
            self.cam = self.frame(d, d.root());
        }
        self.rebase(d);
    }

    /// Gives the window a new size. A view that showed the whole diagram goes on doing so.
    pub fn resize(&mut self, d: &Diagram, w: f64, h: f64) {
        let fitted = self.is_fitted(d);
        (self.w, self.h) = (w, h);
        if fitted {
            self.cam = self.frame(d, d.root());
        }
        self.rebase(d);
    }

    /// Looks from here. A flight under way should be dropped first.
    pub fn look(&mut self, d: &Diagram, at: Camera) {
        self.cam = at;
        self.rebase(d);
    }

    /// Zooms by `z` while the point `(px, py)` stays where it is.
    pub fn zoom_at(&mut self, d: &Diagram, px: f64, py: f64, z: f64) {
        let mut c = self.cam;
        let wx = c.x + (px - self.w / 2.0) / c.k;
        let wy = c.y + (py - self.h / 2.0) / c.k;
        c.k *= z;
        c.x = wx - (px - self.w / 2.0) / c.k;
        c.y = wy - (py - self.h / 2.0) / c.k;
        self.look(d, c);
    }

    /// Moves the diagram by a distance on screen.
    pub fn pan(&mut self, d: &Diagram, dx: f64, dy: f64) {
        let c = self.cam;
        self.look(
            d,
            Camera {
                x: c.x - dx / c.k,
                y: c.y - dy / c.k,
                ..c
            },
        );
    }

    /// Scrolling and trackpad pinches, at a point. With `pans`, the wheel alone pans instead of zooming.
    pub fn wheel(&mut self, d: &Diagram, e: Wheel, x: f64, y: f64, pans: bool) {
        let u = match e.delta_mode {
            1 => 18.0,
            2 => 300.0,
            _ => 1.0,
        };
        if e.ctrl || e.meta || (!pans && !e.shift) {
            let rate = if e.ctrl && e.delta_y.abs() < 50.0 {
                0.01
            } else {
                0.0022
            };
            let z = (-clamp(e.delta_y * u, -160.0, 160.0) * rate).exp();
            return self.zoom_at(d, x, y, z);
        }
        let sideways = e.shift && e.delta_x == 0.0;
        let dx = if sideways { e.delta_y } else { e.delta_x };
        let dy = if sideways { 0.0 } else { e.delta_y };
        self.pan(d, -dx * u, -dy * u);
    }

    /// The camera that fits a box in the window.
    pub fn frame(&self, d: &Diagram, n: BoxId) -> Camera {
        places::fit(d, n, self.frame_size())
    }

    /// Whether the whole diagram is shown, as "Fit" does it.
    pub fn is_fitted(&self, d: &Diagram) -> bool {
        self.cam.f == d.root() && (self.cam.k / self.frame(d, d.root()).k - 1.0).abs() < 0.01
    }

    /// Where the inside of a box starts on screen, and pixels per unit there.
    pub fn space(&self, d: &Diagram, n: BoxId) -> Space {
        self.with(d, |at| at.space(d, n))
    }

    /// The rectangle of a box on screen.
    pub fn rect(&self, d: &Diagram, n: BoxId) -> Rect {
        self.with(d, |at| at.rect(d, n))
    }

    /// 0 when a box is closed, 1 when its contents are fully shown.
    pub fn openness(&self, d: &Diagram, n: BoxId) -> f64 {
        openness(d, n, self.rect(d, n))
    }

    /// Whether a box fills the window.
    pub fn covers(&self, r: Rect) -> bool {
        r.x <= 0.0 && r.y <= 0.0 && r.x + r.w >= self.w && r.y + r.h >= self.h
    }

    /// The smallest rectangle on screen around these boxes.
    pub fn bounds_of(&self, d: &Diagram, ns: &[BoxId]) -> Rect {
        self.with(d, |at| {
            let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
            let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for &n in ns {
                let r = at.rect(d, n);
                x0 = x0.min(r.x);
                y0 = y0.min(r.y);
                x1 = x1.max(r.x + r.w);
                y1 = y1.max(r.y + r.h);
            }
            rect(x0, y0, x1 - x0, y1 - y0)
        })
    }

    /// The deepest box that fills most of the window: "where you are".
    pub fn here(&self, d: &Diagram) -> BoxId {
        self.with(d, |at| {
            let mut n = self.cam.f;
            loop {
                let found = d.kids(n).iter().copied().find(|&k| {
                    if is_leaf(d[k].kind) {
                        return false;
                    }
                    let r = at.rect(d, k);
                    over(r, (self.w + self.inset) / 2.0, self.h / 2.0)
                        && (r.w > (self.w - self.inset) * 0.55 || r.h > self.h * 0.6)
                        && openness(d, k, r) > 0.5
                });
                let Some(q) = found else { return n };
                n = q;
            }
        })
    }

    /// The deepest visible box under a point, leaving out those that `skip` names and all in them.
    pub fn hit_skipping(&self, d: &Diagram, x: f64, y: f64, skip: impl Fn(BoxId) -> bool) -> BoxId {
        self.with(d, |at| {
            let mut n = self.cam.f;
            while let Some(p) = d.up(n) {
                if over(at.rect(d, n), x, y) {
                    break;
                }
                n = p;
            }
            loop {
                let r = at.rect(d, n);
                if openness(d, n, r) < 0.5 {
                    return n;
                }
                let found = d.kids(n).iter().rev().copied().find(|&k| {
                    if skip(k) {
                        return false;
                    }
                    let r = at.rect(d, k);
                    if is_ink(d[k].kind) {
                        near_ink(d, k, r, x, y)
                    } else {
                        r.w > 6.0 && over(r, x, y)
                    }
                });
                let Some(q) = found else { return n };
                n = q;
            }
        })
    }

    /// The deepest visible box under a point.
    pub fn hit(&self, d: &Diagram, x: f64, y: f64) -> BoxId {
        self.hit_skipping(d, x, y, |_| false)
    }

    /// The open box under a point: where something dropped there would go.
    pub fn room(&self, d: &Diagram, x: f64, y: f64, skip: impl Fn(BoxId) -> bool) -> BoxId {
        let n = self.hit_skipping(d, x, y, |k| is_leaf(d[k].kind) || skip(k));
        match d.up(n) {
            Some(p) if self.openness(d, n) < 0.5 => p,
            _ => n,
        }
    }

    /// Whether a box can be dragged: not the outermost, and not one that fills the window.
    pub fn movable(&self, d: &Diagram, n: BoxId) -> bool {
        d.up(n).is_some() && !self.covers(self.rect(d, n))
    }

    /// The arrow nearest to a point, if one is close enough to mean. `layout` is what was last drawn in the window.
    pub fn hit_edge(&self, layout: &Layout, x: f64, y: f64) -> Option<EdgeId> {
        let mut best = None;
        let mut near = 7.0;
        for &(e, p, q) in &layout.hits {
            let off = to_segment(x, y, p, q);
            if off < 7.0 && off <= near {
                best = Some(e);
                near = off;
            }
        }
        best
    }

    /// Whether an arrow can join two boxes.
    pub fn can_link(&self, d: &Diagram, a: Option<BoxId>, b: Option<BoxId>) -> bool {
        let (Some(a), Some(b)) = (a, b) else {
            return false;
        };
        a != b && d.up(a).is_some() && d.up(b).is_some() && !d.inside(a, b) && !d.inside(b, a)
    }

    /// The four places beside a selected box where an arrow can be pulled out: right, below, left and above.
    pub fn handles(&self, d: &Diagram, n: BoxId) -> [Pt; 4] {
        let r = self.rect(d, n);
        let g = 16.0;
        [
            pt(r.x + r.w + g, r.y + r.h / 2.0),
            pt(r.x + r.w / 2.0, r.y + r.h + g),
            pt(r.x - g, r.y + r.h / 2.0),
            pt(r.x + r.w / 2.0, r.y - g),
        ]
    }

    /// Whether a selected box shows those four places.
    pub fn shows_handles(&self, d: &Diagram, n: BoxId) -> bool {
        let r = self.rect(d, n);
        !is_leaf(d[n].kind) && self.movable(d, n) && r.w > 50.0 && r.h > 24.0
    }
}

// ---------- flying ----------

/// The zoom and pan path of van Wijk and Nuij (2003), in the units of the nearest shared parent.
#[derive(Clone, Copy, Debug)]
enum Curve {
    /// Straight in or out.
    Zoom { w0: f64 },
    Arc {
        w0: f64,
        d: f64,
        r0: f64,
        ch: f64,
        sh: f64,
    },
}

const RHO: f64 = 1.3;

#[derive(Clone, Copy, Debug)]
struct Hop {
    to: Camera,
    from: Camera,
    dx: f64,
    dy: f64,
    curve: Curve,
    len: f64,
    /// How long it takes, in milliseconds.
    time: f64,
    started: Option<f64>,
}

impl Hop {
    fn new(d: &Diagram, view: &View, n: BoxId) -> Hop {
        let to = view.frame(d, n);
        let a = d.shared(view.cam.f, n);
        let bring = |mut c: Camera| {
            while c.f != a {
                c = places::out_of(d, c);
            }
            c
        };
        let (p, q) = (bring(view.cam), bring(to));
        let (w0, w1) = (view.w / p.k, view.w / q.k);
        let (dx, dy) = (q.x - p.x, q.y - p.y);
        let d2 = dx * dx + dy * dy;
        let dist = d2.sqrt();
        let (curve, len) = if dist < w0.min(w1) * 1e-3 {
            (Curve::Zoom { w0 }, (w0 / w1).ln() / RHO)
        } else {
            let r4 = RHO.powi(4);
            let b0 = (w1 * w1 - w0 * w0 + r4 * d2) / (2.0 * w0 * RHO * RHO * dist);
            let b1 = (w1 * w1 - w0 * w0 - r4 * d2) / (2.0 * w1 * RHO * RHO * dist);
            let (r0, r1) = (-b0.asinh(), -b1.asinh());
            let curve = Curve::Arc {
                w0,
                d: dist,
                r0,
                ch: r0.cosh(),
                sh: r0.sinh(),
            };
            (curve, (r1 - r0) / RHO)
        };
        Hop {
            to,
            from: p,
            dx,
            dy,
            curve,
            len,
            time: clamp(len.abs() * 420.0, 300.0, 2600.0),
            started: None,
        }
    }

    /// The part of the way across, and the width seen, a distance `s` along the path.
    fn at(&self, s: f64) -> (f64, f64) {
        match self.curve {
            Curve::Zoom { w0 } => {
                let part = if self.len != 0.0 && !self.len.is_nan() {
                    s / self.len
                } else {
                    1.0
                };
                (part, w0 * (-RHO * s).exp())
            }
            Curve::Arc { w0, d, r0, ch, sh } => (
                (w0 / (RHO * RHO * d)) * (ch * (RHO * s + r0).tanh() - sh),
                (w0 * ch) / (RHO * s + r0).cosh(),
            ),
        }
    }
}

/// A flight to a box, which is asked where the camera is at each frame. Long trips go in stages, so each stage is
/// worked out close to where it happens. Dropping it stops the flight where it is.
#[derive(Clone, Debug)]
pub struct Flight {
    /// The boxes still to fly to, the last one first.
    stops: Vec<BoxId>,
    hop: Option<Hop>,
}

impl Flight {
    /// Sets off from where the view is. With `calm`, as a person who asked for reduced motion has it, the view is
    /// there at once and the flight is over.
    pub fn new(d: &Diagram, view: &mut View, mut n: BoxId, calm: bool) -> Flight {
        if is_leaf(d[n].kind) {
            n = d.up(n).unwrap_or(n);
        }
        const MAX: usize = 5;
        let a = d.path(view.cam.f);
        let b = d.path(n);
        let top = d.shared(view.cam.f, n);
        let i = a.iter().position(|&q| q == top).unwrap_or(0);
        let mut stops = Vec::new();
        let mut depth = a.len() - 1;
        while depth >= MAX && depth - MAX > i {
            depth -= MAX;
            stops.push(a[depth]);
        }
        if !stops.is_empty() {
            stops.push(top);
        }
        let mut depth = i + MAX;
        while depth + 1 < b.len() {
            stops.push(b[depth]);
            depth += MAX;
        }
        stops.push(n);
        if calm {
            for &s in &stops {
                view.look(d, view.frame(d, s));
            }
            return Flight {
                stops: Vec::new(),
                hop: None,
            };
        }
        stops.reverse();
        let hop = stops.pop().map(|s| Hop::new(d, view, s));
        Flight { stops, hop }
    }

    /// Whether it has arrived.
    pub fn done(&self) -> bool {
        self.hop.is_none()
    }

    /// Moves the view to where the flight is at time `t`, in milliseconds. The first call of each stage sets its
    /// start. True once it has arrived.
    pub fn tick(&mut self, d: &Diagram, view: &mut View, t: f64) -> bool {
        let Some(hop) = self.hop.as_mut() else {
            return true;
        };
        let start = *hop.started.get_or_insert(t);
        let u = clamp((t - start) / hop.time, 0.0, 1.0);
        let hop = *hop;
        if !d.contains(hop.from.f) || !d.contains(hop.to.f) {
            self.hop = None;
            view.changed(d);
            return true;
        }
        if u == 1.0 {
            view.cam = hop.to;
        } else {
            let e = if u < 0.5 {
                2.0 * u * u
            } else {
                1.0 - 2.0 * (1.0 - u) * (1.0 - u)
            };
            let (f, w) = hop.at(e * hop.len);
            view.cam = Camera {
                f: hop.from.f,
                x: hop.from.x + hop.dx * f,
                y: hop.from.y + hop.dy * f,
                k: view.w / w,
            };
        }
        view.rebase(d);
        if u < 1.0 {
            return false;
        }
        self.hop = loop {
            match self.stops.pop() {
                Some(s) if d.contains(s) => break Some(Hop::new(d, view, s)),
                Some(_) => {}
                None => break None,
            }
        };
        self.hop.is_none()
    }
}
