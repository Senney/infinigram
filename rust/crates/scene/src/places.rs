//! Where the boxes of a diagram are when it is looked at from somewhere. Nothing here knows about a window or about
//! what is open in the app, so it works for a picture of another diagram, and in a test, just the same.
//! Ported from `src/where.ts`.

use infinigram_core::kinds::{is_leaf, is_row, kind_of};
use infinigram_core::model::{BoxId, Diagram, EdgeId, UNIT};
use infinigram_core::routes::Anchor;
use infinigram_core::shapes::shape_of;
use infinigram_core::util::{clamp, lerp, smooth};
use infinigram_draw::{Pt, Rect, pt, rect};

use crate::slots::Slots;

/// The middle of the view, held in the units of one box (`f`), and pixels per unit there (`k`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The box whose units `x` and `y` are in.
    pub f: BoxId,
    /// The middle of the view, across.
    pub x: f64,
    /// The middle of the view, down.
    pub y: f64,
    /// Pixels per unit.
    pub k: f64,
}

/// The window or picture to fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Width.
    pub w: f64,
    /// Height.
    pub h: f64,
    /// Space taken on the left.
    pub inset: f64,
    /// Space taken at the bottom.
    pub foot: f64,
}

impl Frame {
    /// A window with nothing on top of it.
    pub fn plain(w: f64, h: f64) -> Frame {
        Frame {
            w,
            h,
            inset: 0.0,
            foot: 0.0,
        }
    }
}

/// Where the inside of a box starts on screen, and pixels per unit there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space {
    /// Left.
    pub x: f64,
    /// Top.
    pub y: f64,
    /// Pixels per unit.
    pub k: f64,
}

/// Positions on screen for one camera and window, each worked out once. The diagram given to each method has to be the
/// one given to the last [`Where::reset`], unchanged.
#[derive(Default)]
pub struct Where {
    w: f64,
    h: f64,
    memo: Slots<Space>,
    chain: Vec<BoxId>,
}

impl Where {
    /// Starts over for another camera, window or diagram.
    pub fn reset(&mut self, d: &Diagram, cam: Camera, w: f64, h: f64) {
        (self.w, self.h) = (w, h);
        self.memo.clear();
        let mut c = cam.f;
        let mut s = Space {
            x: w / 2.0 - cam.x * cam.k,
            y: h / 2.0 - cam.y * cam.k,
            k: cam.k,
        };
        self.memo.set(c, s);
        // The boxes around the camera's are worked out from it outwards.
        while let Some(p) = d.up(c) {
            let n = &d[c];
            let k = s.k / (n.w / UNIT);
            s = Space {
                k,
                x: s.x - n.x * k,
                y: s.y - n.y * k,
            };
            self.memo.set(p, s);
            c = p;
        }
    }

    /// Where the inside of `n` starts on screen, and pixels per unit there.
    pub fn space(&mut self, d: &Diagram, n: BoxId) -> Space {
        if let Some(s) = self.memo.get(n) {
            return s;
        }
        // Out to a box that is known, then back in.
        self.chain.clear();
        let mut q = n;
        let mut s = loop {
            self.chain.push(q);
            let Some(p) = d.up(q) else {
                break Space {
                    x: 0.0,
                    y: 0.0,
                    k: 1.0,
                };
            };
            if let Some(s) = self.memo.get(p) {
                break s;
            }
            q = p;
        };
        while let Some(q) = self.chain.pop() {
            let b = &d[q];
            s = Space {
                x: s.x + b.x * s.k,
                y: s.y + b.y * s.k,
                k: (s.k * b.w) / UNIT,
            };
            self.memo.set(q, s);
        }
        s
    }

    /// The rectangle of a box on screen.
    pub fn rect(&mut self, d: &Diagram, n: BoxId) -> Rect {
        let s = self.space(d, n);
        rect(s.x, s.y, UNIT * s.k, d[n].interior_h() * s.k)
    }

    /// 0 when a box is closed, 1 when its contents are fully shown. `r` is its rectangle.
    pub fn openness(&self, d: &Diagram, n: BoxId, r: Rect) -> f64 {
        openness(d, n, r)
    }

    /// Whether a rectangle fills the window.
    pub fn covers(&self, r: Rect) -> bool {
        r.x <= 0.0 && r.y <= 0.0 && r.x + r.w >= self.w && r.y + r.h >= self.h
    }

    /// An arrow end glides from a closed box to the part inside it as the box opens. `top` has to be around `n`.
    pub fn anchor(&mut self, d: &Diagram, n: BoxId, top: BoxId) -> Anchor {
        let flat = is_row(d[n].kind);
        // Most ends are directly in the box that holds both, and need no list.
        if d.up(n) == Some(top) {
            let r = self.rect(d, n);
            let shape = d[n].shape;
            let mid = shape_of(shape).mid && openness(d, n, r) < 1.0;
            return Anchor {
                rect: r,
                mid,
                shape: if mid { shape } else { None },
                flat,
            };
        }
        // From the box directly in `top` down to `n`.
        let mut path: Vec<BoxId> = d.ancestors(n).take_while(|&q| q != top).collect();
        path.reverse();
        let mut i = 0;
        let mut r = self.rect(d, path[0]);
        let mut mid = shape_of(d[path[0]].shape).mid;
        while i + 1 < path.len() {
            let at = self.rect(d, path[i]);
            let o = openness(d, path[i], at);
            if o == 0.0 {
                break;
            }
            let q = self.rect(d, path[i + 1]);
            r = rect(
                lerp(r.x, q.x, o),
                lerp(r.y, q.y, o),
                lerp(r.w, q.w, o),
                lerp(r.h, q.h, o),
            );
            if o == 1.0 {
                mid = shape_of(d[path[i + 1]].shape).mid;
            }
            i += 1;
        }
        let last = self.rect(d, path[i]);
        let mid = mid && openness(d, path[i], last) < 1.0;
        Anchor {
            rect: r,
            mid,
            shape: if mid { d[path[i]].shape } else { None },
            flat,
        }
    }

    /// The points that an arrow has to pass, on screen. `top` is the smallest box that holds both its ends.
    pub fn via(&mut self, d: &Diagram, e: EdgeId, top: BoxId) -> Vec<Pt> {
        let s = self.space(d, top);
        d[e].via.as_deref().map_or_else(Vec::new, |via| {
            via.iter()
                .map(|&[x, y]| pt(s.x + x * s.k, s.y + y * s.k))
                .collect()
        })
    }
}

/// 0 when a box is closed, 1 when its contents are fully shown.
pub(crate) fn openness(d: &Diagram, n: BoxId, r: Rect) -> f64 {
    if n == d.root() {
        return 1.0;
    }
    let kind = kind_of(d[n].kind);
    if kind.leaf.is_some() {
        return 0.0;
    }
    let (from, over, by_width) = kind.opens;
    let size = if by_width {
        r.w
    } else if kind.row {
        r.h * 2.1
    } else {
        r.w.min(r.h * 1.5)
    };
    smooth((size - from) / over)
}

// ---------- cameras ----------

/// The same view, held in the units of the box around the camera's. The camera's box must not be the outermost.
pub fn out_of(d: &Diagram, c: Camera) -> Camera {
    let n = &d[c.f];
    let s = n.w / UNIT;
    Camera {
        f: n.parent().unwrap_or(c.f),
        x: n.x + c.x * s,
        y: n.y + c.y * s,
        k: c.k / s,
    }
}

fn into(d: &Diagram, c: Camera, n: BoxId) -> Camera {
    let b = &d[n];
    let s = b.w / UNIT;
    Camera {
        f: n,
        x: (c.x - b.x) / s,
        y: (c.y - b.y) / s,
        k: c.k * s,
    }
}

/// The same view, held in the units of the deepest box that fills it. So the numbers stay small and zoom has no numeric
/// floor. It also stops people from getting lost outside the diagram.
pub fn settle(d: &Diagram, mut c: Camera, w: f64, h: f64) -> Camera {
    loop {
        let (hw, hh) = (w / 2.0 / c.k, h / 2.0 / c.k);
        let n = &d[c.f];
        if n.parent().is_some()
            && (c.x - hw < 0.0 || c.y - hh < 0.0 || c.x + hw > UNIT || c.y + hh > n.interior_h())
        {
            c = out_of(d, c);
        } else {
            break;
        }
    }
    loop {
        let (hw, hh) = (w / 2.0 / c.k, h / 2.0 / c.k);
        let found = d.kids(c.f).iter().copied().find(|&q| {
            let q = &d[q];
            !is_leaf(q.kind)
                && c.x - hw >= q.x
                && c.y - hh >= q.y
                && c.x + hw <= q.x + q.w
                && c.y + hh <= q.y + q.h
        });
        let Some(n) = found else { break };
        c = into(d, c, n);
    }
    if c.f == d.root() {
        let b = extent(d, c.f);
        c.k = c.k.max((w / b.w).min(h / b.h) * 0.3);
        c.x = clamp(c.x, b.x - b.w * 0.6, b.x + b.w * 1.6);
        c.y = clamp(c.y, b.y - b.h * 0.6, b.y + b.h * 1.6);
    }
    c
}

/// The room a box has inside, in its own units. The outermost canvas has no walls: its extent is wherever its boxes
/// are.
pub fn extent(d: &Diagram, n: BoxId) -> Rect {
    let b = &d[n];
    if n != d.root() {
        return rect(0.0, 0.0, UNIT, b.interior_h());
    }
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, UNIT, b.interior_h());
    for &k in b.kids() {
        let k = &d[k];
        x0 = x0.min(k.x - 40.0);
        y0 = y0.min(k.y - 40.0);
        x1 = x1.max(k.x + k.w + 40.0);
        y1 = y1.max(k.y + k.h + 40.0);
    }
    rect(x0, y0, x1 - x0, y1 - y0)
}

/// The camera that fits a box in a window.
pub fn fit(d: &Diagram, mut n: BoxId, frame: Frame) -> Camera {
    let Frame { w, h, inset, foot } = frame;
    if is_leaf(d[n].kind) {
        n = d.up(n).unwrap_or(n);
    }
    let top = 64.0;
    let bottom = 76.0 + foot;
    let b = extent(d, n);
    let m = if n == d.root() { 0.98 } else { 0.93 };
    // A very small window has no room left over, and a zoom of zero or less could never recover.
    let k = (((w - inset).max(40.0) * m) / b.w).min(((h - top - bottom).max(40.0) * m) / b.h);
    Camera {
        f: n,
        x: b.x + b.w / 2.0 - inset / 2.0 / k,
        y: b.y + b.h / 2.0 - (top - bottom) / 2.0 / k,
        k,
    }
}

/// The camera for a picture of one box, framed, `w` by `h`, whatever is on screen.
pub fn picture_camera(d: &Diagram, n: BoxId, w: f64, h: f64) -> Camera {
    settle(d, fit(d, n, Frame::plain(w, h)), w, h)
}
