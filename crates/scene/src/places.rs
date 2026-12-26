//! Where the boxes of a diagram are when it is looked at from somewhere. Nothing here knows about a window or about
//! what is open in the app, so it works for a picture of another diagram, and in a test, just the same.

use infinigram_core::kinds::Opening;
use infinigram_core::model::{BoxId, Diagram, EdgeId, UNIT};
use infinigram_core::routes::Anchor;
use infinigram_core::{kinds, shapes, util};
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
    #[must_use]
    pub fn plain(w: f64, h: f64) -> Self {
        Self {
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
    pub(crate) w: f64,
    pub(crate) h: f64,
    memo: Slots<Space>,
    chain: Vec<BoxId>,
}

impl Where {
    /// Starts over for another camera, window or diagram.
    pub fn reset(&mut self, diagram: &Diagram, cam: Camera, w: f64, h: f64) {
        (self.w, self.h) = (w, h);
        self.memo.clear();
        let mut held = cam.f;
        let mut space = Space {
            x: w / 2.0 - cam.x * cam.k,
            y: h / 2.0 - cam.y * cam.k,
            k: cam.k,
        };
        self.memo.set(held, space);
        // The boxes around the camera's are worked out from it outwards.
        while let Some(parent) = diagram.up(held) {
            let node = &diagram[held];
            let scale = space.k / (node.w / UNIT);
            space = Space {
                k: scale,
                x: space.x - node.x * scale,
                y: space.y - node.y * scale,
            };
            self.memo.set(parent, space);
            held = parent;
        }
    }

    /// Where the inside of `n` starts on screen, and pixels per unit there.
    pub fn space(&mut self, diagram: &Diagram, id: BoxId) -> Space {
        if let Some(space) = self.memo.get(id) {
            return space;
        }
        // Out to a box that is known, then back in.
        self.chain.clear();
        let mut at = id;
        let mut space = loop {
            self.chain.push(at);
            let Some(parent) = diagram.up(at) else {
                break Space {
                    x: 0.0,
                    y: 0.0,
                    k: 1.0,
                };
            };
            if let Some(space) = self.memo.get(parent) {
                break space;
            }
            at = parent;
        };
        while let Some(at) = self.chain.pop() {
            let node = &diagram[at];
            space = Space {
                x: space.x + node.x * space.k,
                y: space.y + node.y * space.k,
                k: (space.k * node.w) / UNIT,
            };
            self.memo.set(at, space);
        }
        space
    }

    /// The rectangle of a box on screen.
    pub fn rect(&mut self, diagram: &Diagram, id: BoxId) -> Rect {
        let space = self.space(diagram, id);
        rect(
            space.x,
            space.y,
            UNIT * space.k,
            diagram[id].interior_h() * space.k,
        )
    }

    /// 0 when a box is closed, 1 when its contents are fully shown. `r` is its rectangle.
    pub fn openness(&self, diagram: &Diagram, id: BoxId, bounds: Rect) -> f64 {
        openness(diagram, id, bounds)
    }

    /// Whether a rectangle fills the window.
    #[must_use]
    pub fn covers(&self, bounds: Rect) -> bool {
        bounds.x <= 0.0
            && bounds.y <= 0.0
            && bounds.x + bounds.w >= self.w
            && bounds.y + bounds.h >= self.h
    }

    /// An arrow end glides from a closed box to the part inside it as the box opens. `top` has to be around `n`.
    ///
    /// # Panics
    ///
    /// When `n` is `top` itself.
    pub fn anchor(&mut self, diagram: &Diagram, id: BoxId, top: BoxId) -> Anchor {
        let flat = kinds::is_row(diagram[id].kind);
        // Most ends are directly in the box that holds both, and need no list.
        if diagram.up(id) == Some(top) {
            let bounds = self.rect(diagram, id);
            let shape = diagram[id].shape;
            let mid = shapes::shape_of(shape).mid && openness(diagram, id, bounds) < 1.0;
            return Anchor {
                rect: bounds,
                mid,
                shape: if mid { shape } else { None },
                flat,
            };
        }
        // From the box directly in `top` down to `n`.
        let mut path: Vec<BoxId> = diagram
            .ancestors(id)
            .take_while(|&inside| inside != top)
            .collect();
        path.reverse();
        let mut i = 0;
        let mut bounds = self.rect(diagram, path[0]);
        let mut mid = shapes::shape_of(diagram[path[0]].shape).mid;
        while i + 1 < path.len() {
            let at = self.rect(diagram, path[i]);
            let open = openness(diagram, path[i], at);
            if open == 0.0 {
                break;
            }
            let inside = self.rect(diagram, path[i + 1]);
            bounds = rect(
                util::lerp(bounds.x, inside.x, open),
                util::lerp(bounds.y, inside.y, open),
                util::lerp(bounds.w, inside.w, open),
                util::lerp(bounds.h, inside.h, open),
            );
            if open == 1.0 {
                mid = shapes::shape_of(diagram[path[i + 1]].shape).mid;
            }
            i += 1;
        }
        let last = self.rect(diagram, path[i]);
        let mid = mid && openness(diagram, path[i], last) < 1.0;
        Anchor {
            rect: bounds,
            mid,
            shape: if mid { diagram[path[i]].shape } else { None },
            flat,
        }
    }

    /// The points that an arrow has to pass, on screen. `top` is the smallest box that holds both its ends.
    pub fn via(&mut self, diagram: &Diagram, edge: EdgeId, top: BoxId) -> Vec<Pt> {
        let space = self.space(diagram, top);
        diagram[edge].via.as_deref().map_or_else(Vec::new, |via| {
            via.iter()
                .map(|p| pt(space.x + p.x * space.k, space.y + p.y * space.k))
                .collect()
        })
    }
}

/// 0 when a box is closed, 1 when its contents are fully shown.
pub(crate) fn openness(diagram: &Diagram, id: BoxId, bounds: Rect) -> f64 {
    if id == diagram.root() {
        return 1.0;
    }
    let kind = kinds::kind_of(diagram[id].kind);
    if kind.leaf.is_some() {
        return 0.0;
    }
    let Opening {
        from,
        over,
        by_width,
    } = kind.opens;
    let size = if by_width {
        bounds.w
    } else if kind.row {
        bounds.h * 2.1
    } else {
        bounds.w.min(bounds.h * 1.5)
    };
    util::smooth((size - from) / over)
}

// ---------- cameras ----------

/// The same view, held in the units of the box around the camera's. The camera's box must not be the outermost.
pub fn out_of(diagram: &Diagram, camera: Camera) -> Camera {
    let node = &diagram[camera.f];
    let scale = node.w / UNIT;
    Camera {
        f: node.parent().unwrap_or(camera.f),
        x: node.x + camera.x * scale,
        y: node.y + camera.y * scale,
        k: camera.k / scale,
    }
}

fn into(diagram: &Diagram, camera: Camera, id: BoxId) -> Camera {
    let node = &diagram[id];
    let scale = node.w / UNIT;
    Camera {
        f: id,
        x: (camera.x - node.x) / scale,
        y: (camera.y - node.y) / scale,
        k: camera.k * scale,
    }
}

/// The same view, held in the units of the deepest box that fills it. So the numbers stay small and zoom has no numeric
/// floor. It also stops people from getting lost outside the diagram.
pub fn settle(diagram: &Diagram, mut camera: Camera, w: f64, h: f64) -> Camera {
    loop {
        let (hw, hh) = (w / 2.0 / camera.k, h / 2.0 / camera.k);
        let node = &diagram[camera.f];
        if node.parent().is_some()
            && (camera.x - hw < 0.0
                || camera.y - hh < 0.0
                || camera.x + hw > UNIT
                || camera.y + hh > node.interior_h())
        {
            camera = out_of(diagram, camera);
        } else {
            break;
        }
    }
    loop {
        let (hw, hh) = (w / 2.0 / camera.k, h / 2.0 / camera.k);
        let found = diagram.kids(camera.f).iter().copied().find(|&child| {
            let child = &diagram[child];
            !kinds::is_leaf(child.kind)
                && camera.x - hw >= child.x
                && camera.y - hh >= child.y
                && camera.x + hw <= child.x + child.w
                && camera.y + hh <= child.y + child.h
        });
        let Some(node) = found else { break };
        camera = into(diagram, camera, node);
    }
    if camera.f == diagram.root() {
        let bounds = extent(diagram, camera.f);
        camera.k = camera.k.max((w / bounds.w).min(h / bounds.h) * 0.3);
        camera.x = util::clamp(
            camera.x,
            bounds.x - bounds.w * 0.6,
            bounds.x + bounds.w * 1.6,
        );
        camera.y = util::clamp(
            camera.y,
            bounds.y - bounds.h * 0.6,
            bounds.y + bounds.h * 1.6,
        );
    }
    camera
}

/// The room a box has inside, in its own units. The outermost canvas has no walls: its extent is wherever its boxes
/// are.
pub fn extent(diagram: &Diagram, id: BoxId) -> Rect {
    let node = &diagram[id];
    if id != diagram.root() {
        return rect(0.0, 0.0, UNIT, node.interior_h());
    }
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, UNIT, node.interior_h());
    for &kid in node.kids() {
        let kid = &diagram[kid];
        x0 = x0.min(kid.x - 40.0);
        y0 = y0.min(kid.y - 40.0);
        x1 = x1.max(kid.x + kid.w + 40.0);
        y1 = y1.max(kid.y + kid.h + 40.0);
    }
    rect(x0, y0, x1 - x0, y1 - y0)
}

/// The camera that fits a box in a window.
pub fn fit(diagram: &Diagram, mut id: BoxId, frame: Frame) -> Camera {
    let Frame { w, h, inset, foot } = frame;
    if kinds::is_leaf(diagram[id].kind) {
        id = diagram.up(id).unwrap_or(id);
    }
    let top = 64.0;
    let bottom = 76.0 + foot;
    let bounds = extent(diagram, id);
    let share = if id == diagram.root() { 0.98 } else { 0.93 };
    // A very small window has no room left over, and a zoom of zero or less could never recover.
    let scale = (((w - inset).max(40.0) * share) / bounds.w)
        .min(((h - top - bottom).max(40.0) * share) / bounds.h);
    Camera {
        f: id,
        x: bounds.x + bounds.w / 2.0 - inset / 2.0 / scale,
        y: bounds.y + bounds.h / 2.0 - (top - bottom) / 2.0 / scale,
        k: scale,
    }
}

/// The camera for a picture of one box, framed, `w` by `h`, whatever is on screen.
pub fn picture_camera(diagram: &Diagram, id: BoxId, w: f64, h: f64) -> Camera {
    settle(diagram, fit(diagram, id, Frame::plain(w, h)), w, h)
}
