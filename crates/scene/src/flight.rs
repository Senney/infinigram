//! Flying from where a view is to a box.

use infinigram_core::model::{BoxId, Diagram};
use infinigram_core::util;

use crate::places::{self, Camera};
use crate::view::View;

/// The zoom and pan path of van Wijk and Nuij (2003), in the units of the nearest shared parent.
#[derive(Clone, Copy, Debug)]
enum Curve {
    /// Straight in or out.
    Zoom { w0: f64 },
    Arc {
        w0: f64,
        /// How far apart the middles are.
        dist: f64,
        r0: f64,
        cosh_r0: f64,
        sinh_r0: f64,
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
    fn new(diagram: &Diagram, view: &View, id: BoxId) -> Self {
        let to = view.frame(diagram, id);
        let shared = diagram.shared(view.camera.box_id, id);
        let bring = |mut camera: Camera| {
            while camera.box_id != shared {
                camera = places::out_of(diagram, camera);
            }
            camera
        };
        let (p, q) = (bring(view.camera), bring(to));
        let (w0, w1) = (view.w / p.scale, view.w / q.scale);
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
                dist,
                r0,
                cosh_r0: r0.cosh(),
                sinh_r0: r0.sinh(),
            };
            (curve, (r1 - r0) / RHO)
        };
        Self {
            to,
            from: p,
            dx,
            dy,
            curve,
            len,
            time: util::clamp(len.abs() * 420.0, 300.0, 2600.0),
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
            Curve::Arc {
                w0,
                dist,
                r0,
                cosh_r0,
                sinh_r0,
            } => (
                (w0 / (RHO * RHO * dist)) * (cosh_r0 * (RHO * s + r0).tanh() - sinh_r0),
                (w0 * cosh_r0) / (RHO * s + r0).cosh(),
            ),
        }
    }
}

/// How a view gets somewhere.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    /// It flies there.
    Animated,
    /// It is there at once, as a person who asked for reduced motion has it.
    Reduced,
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
    /// Sets off from where the view is. With [`Motion::Reduced`] the view is there at once and the flight is over.
    pub fn new(diagram: &Diagram, view: &mut View, mut id: BoxId, motion: Motion) -> Self {
        /// How many levels one stage goes down or up.
        const MAX: usize = 5;
        if diagram[id].kind.is_leaf() {
            id = diagram.up(id).unwrap_or(id);
        }
        let from_path = diagram.path(view.camera.box_id);
        let to_path = diagram.path(id);
        let top = diagram.shared(view.camera.box_id, id);
        let i = from_path.iter().position(|&q| q == top).unwrap_or(0);
        let mut stops = Vec::new();
        let mut depth = from_path.len() - 1;
        while depth >= MAX && depth - MAX > i {
            depth -= MAX;
            stops.push(from_path[depth]);
        }
        if !stops.is_empty() {
            stops.push(top);
        }
        let mut depth = i + MAX;
        while depth + 1 < to_path.len() {
            stops.push(to_path[depth]);
            depth += MAX;
        }
        stops.push(id);
        if motion == Motion::Reduced {
            for &stop in &stops {
                view.look(diagram, view.frame(diagram, stop));
            }
            return Self {
                stops: Vec::new(),
                hop: None,
            };
        }
        stops.reverse();
        let hop = stops.pop().map(|stop| Hop::new(diagram, view, stop));
        Self { stops, hop }
    }

    /// Whether it has arrived.
    #[must_use]
    pub fn done(&self) -> bool {
        self.hop.is_none()
    }

    /// Moves the view to where the flight is at time `t`, in milliseconds. The first call of each stage sets its
    /// start. True once it has arrived.
    pub fn tick(&mut self, diagram: &Diagram, view: &mut View, now: f64) -> bool {
        let Some(hop) = self.hop.as_mut() else {
            return true;
        };
        let start = *hop.started.get_or_insert(now);
        let part = util::clamp((now - start) / hop.time, 0.0, 1.0);
        let hop = *hop;
        if !diagram.contains(hop.from.box_id) || !diagram.contains(hop.to.box_id) {
            self.hop = None;
            view.changed(diagram);
            return true;
        }
        if part == 1.0 {
            view.camera = hop.to;
        } else {
            let eased = if part < 0.5 {
                2.0 * part * part
            } else {
                1.0 - 2.0 * (1.0 - part) * (1.0 - part)
            };
            let (across, width) = hop.at(eased * hop.len);
            view.camera = Camera {
                box_id: hop.from.box_id,
                x: hop.from.x + hop.dx * across,
                y: hop.from.y + hop.dy * across,
                scale: view.w / width,
            };
        }
        view.rebase(diagram);
        if part < 1.0 {
            return false;
        }
        self.hop = loop {
            match self.stops.pop() {
                Some(stop) if diagram.contains(stop) => break Some(Hop::new(diagram, view, stop)),
                Some(_) => {}
                None => break None,
            }
        };
        self.hop.is_none()
    }
}
