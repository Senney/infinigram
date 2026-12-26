//! Flying from where a view is to a box.

use infinigram_core::model::{BoxId, Diagram};
use infinigram_core::{kinds, util};

use crate::places::{self, Camera};
use crate::view::View;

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
        if kinds::is_leaf(d[n].kind) {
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
        let u = util::clamp((t - start) / hop.time, 0.0, 1.0);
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
