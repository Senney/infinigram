//! Everything that can be done by pressing on the canvas and moving: what each does on every move and at the end, and
//! what it draws meanwhile. `input.rs` decides which one a press starts.
//!
//! A gesture can outlive what it works on (a key can delete it meanwhile), so each looks that it is still there.

use std::sync::Arc;

use infinigram_core::model::{
    BoxId, BoxPatch, Diagram, EdgeData, EdgeId, EdgePatch, Id, Kind, Op, Pt as Point, Tree, UNIT,
};
use infinigram_core::{kinds, model, shapes, util};
use infinigram_draw::{Pt, Rect, pt, rect};
use infinigram_scene::{Carried, Dot, Guide, Overlay, Pull, Stroking, Theme, View};

use crate::{Cursor, Editor, Effect, Tool, make};

/// Where the pointer is now.
#[derive(Clone, Copy)]
pub(crate) struct To<'a> {
    pub at: Pt,
    /// The places since the last move.
    pub trail: &'a [Pt],
    pub shift: bool,
    pub alt: bool,
}

/// A box as it was when it was picked up.
pub(crate) struct Was {
    n: BoxId,
    x: f64,
    y: f64,
    /// Pixels per unit where it is.
    k: f64,
}

pub(crate) struct Moving {
    from: Pt,
    ns: Vec<BoxId>,
    /// A closed box that becomes selected once it moves.
    pick: Option<BoxId>,
    was: Vec<Was>,
    along: Vec<Carried>,
    /// What is shown now.
    tweaks: Vec<Op>,
    /// The open box that they would drop into.
    into: Option<BoxId>,
    guides: Vec<Guide>,
}

pub(crate) struct Resizing {
    from: Pt,
    n: BoxId,
    w: f64,
    h: f64,
    fs: Option<f64>,
    k: f64,
    /// How far down its contents reach, for each unit of its width.
    need: f64,
    tweaks: Vec<Op>,
}

pub(crate) struct Steering {
    from: Pt,
    e: EdgeId,
    dot: Dot,
    via: Vec<Point>,
    tweaks: Vec<Op>,
    guides: Vec<Guide>,
}

pub(crate) enum Gesture {
    Panning { last: Pt },
    Framing { from: Pt, frame: Rect },
    Drawing { from: Pt, frame: Rect },
    Moving(Box<Moving>),
    Resizing(Resizing),
    Steering(Steering),
    Inking { p: BoxId, pts: Vec<Pt> },
    Linking { at: Pt, from: BoxId },
    Writing { at: Pt },
}

/// A new arrow with an empty label.
fn arrow(from: &str, to: &str) -> EdgeData {
    EdgeData::new(model::uid(), from, to).with_label("")
}

/// A point on screen as the diagram writes points.
fn point(p: Pt) -> Point {
    [p.x, p.y]
}

fn frame_between(a: Pt, b: Pt) -> Rect {
    rect(
        a.x.min(b.x),
        a.y.min(b.y),
        (b.x - a.x).abs(),
        (b.y - a.y).abs(),
    )
}

fn inside(b: Rect, r: Rect) -> bool {
    r.x >= b.x && r.y >= b.y && r.right() <= b.right() && r.bottom() <= b.bottom()
}

impl Gesture {
    pub fn panning(at: Pt) -> Gesture {
        Gesture::Panning { last: at }
    }

    /// Selects what is wholly inside a frame.
    pub fn framing(at: Pt) -> Gesture {
        Gesture::Framing {
            from: at,
            frame: rect(at.x, at.y, 0.0, 0.0),
        }
    }

    pub fn drawing(at: Pt) -> Gesture {
        Gesture::Drawing {
            from: at,
            frame: rect(at.x, at.y, 0.0, 0.0),
        }
    }

    /// Draws by hand in box `p`.
    pub fn inking(at: Pt, p: BoxId) -> Gesture {
        Gesture::Inking { p, pts: vec![at] }
    }

    pub fn moving(
        view: &View,
        d: &Diagram,
        at: Pt,
        ns: Vec<BoxId>,
        pick: Option<BoxId>,
    ) -> Gesture {
        let was = ns
            .iter()
            .filter_map(|&n| {
                Some(Was {
                    n,
                    x: d[n].x,
                    y: d[n].y,
                    k: view.space(d, d.up(n)?).k,
                })
            })
            .collect();
        Gesture::Moving(Box::new(Moving {
            from: at,
            along: infinigram_scene::carried(view, d, &ns),
            ns,
            pick,
            was,
            tweaks: Vec::new(),
            into: None,
            guides: Vec::new(),
        }))
    }

    pub fn resizing(view: &View, d: &Diagram, at: Pt, n: BoxId) -> Gesture {
        let b = &d[n];
        let need = d
            .kids(n)
            .iter()
            .fold(0f64, |most, &q| most.max(d[q].y + d[q].h))
            / UNIT;
        Gesture::Resizing(Resizing {
            from: at,
            n,
            w: b.w,
            h: b.h,
            fs: b.fs.filter(|&fs| fs != 0.0),
            k: view.space(d, d.up(n).unwrap_or(n)).k,
            need,
            tweaks: Vec::new(),
        })
    }

    /// Pulls an arrow to somewhere it has to pass.
    pub fn steering(at: Pt, d: &Diagram, e: EdgeId, dot: Dot) -> Gesture {
        Gesture::Steering(Steering {
            from: at,
            e,
            dot,
            via: d[e]
                .via
                .as_deref()
                .map(<[Point]>::to_vec)
                .unwrap_or_default(),
            tweaks: Vec::new(),
            guides: Vec::new(),
        })
    }

    /// The pointer's shape while moving, if it changes.
    pub fn cursor(&self) -> Option<Cursor> {
        match self {
            Gesture::Panning { .. } => Some(Cursor::Grabbing),
            Gesture::Steering(_) => Some(Cursor::Move),
            _ => None,
        }
    }

    /// The selected arrow keeps its dots meanwhile.
    pub fn keeps_dots(&self) -> bool {
        matches!(self, Gesture::Panning { .. } | Gesture::Steering(_))
    }

    /// Whether what it works on is still there.
    fn alive(&self, d: &Diagram) -> bool {
        match self {
            Gesture::Moving(m) => m.ns.iter().all(|&n| d.contains(n)),
            Gesture::Resizing(r) => d.contains(r.n),
            Gesture::Steering(s) => d.edge(s.e).is_some(),
            Gesture::Inking { p, .. } => d.contains(*p),
            Gesture::Linking { from, .. } => d.contains(*from),
            _ => true,
        }
    }

    /// Adds what it shows to what is drawn over the diagram.
    pub fn draw(&self, view: &View, d: &Diagram, theme: Theme, over: &mut Overlay) {
        if !self.alive(d) {
            return;
        }
        match self {
            Gesture::Framing { frame, .. } | Gesture::Drawing { frame, .. } => {
                over.frame = Some(*frame);
            }
            Gesture::Moving(m) => {
                over.guides.clone_from(&m.guides);
                over.drop = m.into.filter(|&n| d.contains(n)).map(|n| view.rect(d, n));
            }
            Gesture::Steering(s) => over.guides.clone_from(&s.guides),
            Gesture::Inking { p, pts } => {
                over.ink = Some(Stroking {
                    pts: pts.clone(),
                    color: infinigram_scene::look(theme, d, *p).ink,
                });
            }
            Gesture::Linking { at, from } => {
                let to = view.hit(d, at.x, at.y);
                over.link = Some(Pull {
                    from: view.rect(d, *from),
                    to: *at,
                    target: view
                        .can_link(d, Some(*from), Some(to))
                        .then(|| view.rect(d, to)),
                });
            }
            Gesture::Panning { .. } | Gesture::Resizing(_) | Gesture::Writing { .. } => {}
        }
    }
}

/// Lines up edges and middles with the neighbours in `p`. Returns how far to shift, and the guide lines to show.
fn snap(view: &View, d: &Diagram, b: Rect, skip: &[BoxId], p: BoxId) -> (Pt, Vec<Guide>) {
    let mut shift = pt(0.0, 0.0);
    let mut guides: [Option<Guide>; 2] = [None, None];
    if d.kids(p).len() > 400 {
        return (shift, Vec::new());
    }
    let (mut bx, mut by) = (6.0, 6.0);
    for &q in d.kids(p) {
        if skip.contains(&q) || kinds::is_ink(d[q].kind) {
            continue;
        }
        let r = view.rect(d, q);
        if r.x > view.w || r.y > view.h || r.right() < 0.0 || r.bottom() < 0.0 {
            continue;
        }
        for (a, c) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0), (0.5, 0.5)] {
            let dx = r.x + r.w * c - (b.x + b.w * a);
            let dy = r.y + r.h * c - (b.y + b.h * a);
            if dx.abs() < bx {
                bx = dx.abs();
                shift.x = dx;
                let x = r.x + r.w * c;
                guides[0] = Some([x, r.y.min(b.y), x, r.bottom().max(b.bottom())]);
            }
            if dy.abs() < by {
                by = dy.abs();
                shift.y = dy;
                let y = r.y + r.h * c;
                guides[1] = Some([r.x.min(b.x), y, r.right().max(b.right()), y]);
            }
        }
    }
    (shift, guides.into_iter().flatten().collect())
}

/// `+v.toFixed(2)`, which rounds a number that is exactly half way away from zero.
fn hundredths(v: f64) -> f64 {
    let eighths = v * 8.0;
    if eighths == eighths.trunc() && (eighths as i64) % 2 != 0 {
        return ((v.abs() * 100.0 + 0.5).floor() / 100.0).copysign(v);
    }
    format!("{v:.2}").parse().unwrap_or(v)
}

impl Editor {
    /// The pointer went somewhere.
    pub(crate) fn move_gesture(&mut self, gesture: &mut Gesture, to: To) {
        if !gesture.alive(self.store.diagram()) {
            self.take_back();
            return;
        }
        match gesture {
            Gesture::Panning { last } => {
                self.view
                    .pan(self.store.diagram(), to.at.x - last.x, to.at.y - last.y);
                *last = to.at;
            }
            Gesture::Framing { from, frame } | Gesture::Drawing { from, frame } => {
                *frame = frame_between(*from, to.at);
            }
            Gesture::Moving(m) => self.move_boxes(m, to),
            Gesture::Resizing(r) => self.resize_box(r, to),
            Gesture::Steering(s) => self.steer(s, to),
            Gesture::Inking { pts, .. } => {
                for &q in to.trail {
                    let l = pts[pts.len() - 1];
                    if (q.x - l.x).hypot(q.y - l.y) > 1.5 {
                        pts.push(q);
                    }
                }
            }
            Gesture::Linking { at, .. } => *at = to.at,
            Gesture::Writing { .. } => {}
        }
    }

    /// Let go, after moving.
    pub(crate) fn drop_gesture(&mut self, gesture: Gesture) {
        if !gesture.alive(self.store.diagram()) {
            self.take_back();
            return;
        }
        match gesture {
            Gesture::Panning { .. } => {}
            Gesture::Framing { frame, .. } => {
                let d = self.store.diagram();
                let room = self.view.room(d, frame.x, frame.y, |_| false);
                let inside: Vec<BoxId> = d
                    .kids(room)
                    .iter()
                    .copied()
                    .filter(|&k| inside(frame, self.view.rect(d, k)))
                    .collect();
                self.select(&inside, None);
            }
            Gesture::Drawing { frame, .. } => self.drawn(frame),
            Gesture::Moving(m) => self.drop_boxes(*m),
            Gesture::Resizing(r) => self.keep(r.tweaks),
            Gesture::Steering(s) => self.keep(s.tweaks),
            Gesture::Inking { p, pts } => self.inked(p, &pts),
            Gesture::Linking { at, from } => self.linked(from, at),
            Gesture::Writing { at } => self.start_text(at),
        }
    }

    /// Makes what was shown, or something in its place, one step to undo.
    fn keep(&mut self, ops: Vec<Op>) {
        self.take_back();
        self.change(ops, None);
    }

    fn move_boxes(&mut self, m: &mut Moving, to: To) {
        if let Some(n) = m.pick.take() {
            self.select(&[n], None);
        }
        let (dx, dy) = (to.at.x - m.from.x, to.at.y - m.from.y);
        self.shift_boxes(m, dx, dy);
        let d = self.store.diagram();
        let dest = self.view.room(d, to.at.x, to.at.y, |k| m.ns.contains(&k));
        m.into = m.ns.iter().all(|&n| d.up(n) != Some(dest)).then_some(dest);
        m.guides.clear();
        if to.alt || m.into.is_some() {
            return;
        }
        let Some(p) = m.ns.first().and_then(|&n| d.up(n)) else {
            return;
        };
        let bounds = self.view.bounds_of(d, &m.ns);
        let (by, lines) = snap(&self.view, d, bounds, &m.ns, p);
        self.shift_boxes(m, dx + by.x, dy + by.y);
        m.guides = lines;
    }

    /// Shows the boxes this far from where they were.
    fn shift_boxes(&mut self, m: &mut Moving, dx: f64, dy: f64) {
        self.take_back();
        let d = self.store.diagram();
        let along = m.along.iter().filter_map(|c| {
            let via: Arc<[Point]> = infinigram_scene::shifted(&c.via, dx, dy, c.k).into();
            let id = d.edge(c.e)?.id.clone();
            Some(Op::eset(id, EdgePatch::new().via(Some(via))))
        });
        let boxes = m.was.iter().filter_map(|w| {
            let id = d.get(w.n)?.id.clone();
            let v = BoxPatch::new().x(w.x + dx / w.k).y(w.y + dy / w.k);
            Some(Op::set(id, v))
        });
        m.tweaks = along.chain(boxes).collect();
        self.show_preview(m.tweaks.clone());
    }

    fn drop_boxes(&mut self, m: Moving) {
        let d = self.store.diagram();
        let Some(into) = m.into.filter(|&n| d.contains(n)) else {
            return self.keep(m.tweaks);
        };
        // Worked out while the boxes are still where they were dragged to.
        let mut ops: Vec<Op> = m
            .tweaks
            .into_iter()
            .filter(|o| matches!(o, Op::Eset { .. }))
            .collect();
        for &n in &m.ns {
            let Some(p) = d.up(n) else { continue };
            let v = self.between(p, into).scaled(&d[n]);
            ops.push(Op::mv(d[n].id.clone(), d[into].id.clone(), None, v));
        }
        self.keep(ops);
    }

    fn resize_box(&mut self, r: &mut Resizing, to: To) {
        let d = self.store.diagram();
        let b = &d[r.n];
        let wide = (r.w + (to.at.x - r.from.x) / r.k).max(12.0 / r.k);
        let v = if to.shift || kinds::is_words(b.kind) || shapes::shape_of(b.shape).bare {
            let v = BoxPatch::new().w(wide).h(r.h * wide / r.w);
            match r.fs {
                Some(fs) => v.fs(Some(fs * wide / r.w)),
                None => v,
            }
        } else {
            let tall = (r.h + (to.at.y - r.from.y) / r.k)
                .max(12.0 / r.k)
                .max(r.need * wide);
            BoxPatch::new().w(wide).h(tall)
        };
        r.tweaks = vec![Op::set(b.id.clone(), v)];
        self.show_preview(r.tweaks.clone());
    }

    /// Shows the arrow passing this point.
    fn put_dot(&mut self, s: &mut Steering, at: Pt) {
        let d = self.store.diagram();
        let mut via = s.via.clone();
        let units = infinigram_scene::to_units(&self.view, d, s.e, at);
        let i = s.dot.i.min(via.len());
        if s.dot.solid && i < via.len() {
            via[i] = units;
        } else {
            via.insert(i, units);
        }
        let Some(id) = d.edge(s.e).map(|e| e.id.clone()) else {
            return;
        };
        s.tweaks = vec![Op::eset(id, EdgePatch::new().via(Some(via.into())))];
        self.show_preview(s.tweaks.clone());
    }

    fn steer(&mut self, s: &mut Steering, to: To) {
        let at = pt(
            s.dot.at.x + to.at.x - s.from.x,
            s.dot.at.y + to.at.y - s.from.y,
        );
        self.put_dot(s, at);
        let (line, guides) = infinigram_scene::straighten(
            &self.view,
            self.store.diagram(),
            self.painter.layout(),
            s.e,
            s.dot.i,
            at,
        );
        s.guides = if to.alt { Vec::new() } else { guides };
        if !to.alt {
            self.put_dot(s, line);
        }
    }

    /// A dot was double-clicked.
    pub(crate) fn remove_tapped(&mut self, s: &Steering) {
        if s.dot.solid && self.store.diagram().edge(s.e).is_some() {
            self.remove_point(s.e, s.dot.i);
        }
    }

    pub(crate) fn remove_point(&mut self, e: EdgeId, i: usize) {
        if let Some(op) = infinigram_scene::remove_dot(self.store.diagram(), e, i) {
            self.change(vec![op], None);
        }
    }

    // ---------- making something new ----------

    fn drawn(&mut self, b: Rect) {
        if b.w <= 8.0 || b.h <= 8.0 {
            return;
        }
        let d = self.store.diagram();
        let middle = b.center();
        let mut p = self.view.room(d, middle.x, middle.y, |_| false);
        while let Some(up) = d.up(p) {
            if inside(self.view.rect(d, p), b) {
                break;
            }
            p = up;
        }
        let s = self.view.space(d, p);
        let like = if p == d.root() {
            d.kids(p)
                .iter()
                .find(|&&k| kinds::kind_of(d[k].kind).spreads)
        } else {
            None
        };
        let kind = like.map_or_else(|| kinds::next_in(d[p].kind), |&k| d[k].kind);
        let mut n = make::tree(
            kind,
            (b.x - s.x) / s.k,
            (b.y - s.y) / s.k,
            b.w / s.k,
            b.h / s.k,
        );
        n.name = format!("New {}", kinds::label_of(kind).to_lowercase());
        let p = d[p].id.clone();
        self.add_and_name(p, n, Vec::new());
    }

    /// Adds a box that was just made by hand, and lets the person name it.
    fn add_and_name(&mut self, p: Id, n: Tree, more: Vec<Op>) {
        let id = n.id.clone();
        let mut ops = vec![Op::add(p, n)];
        ops.extend(more);
        self.change(ops, None);
        self.set_tool(Tool::Move);
        let Some(n) = self.store.diagram().find(&id) else {
            return;
        };
        self.select(&[n], None);
        self.rename(n);
    }

    fn inked(&mut self, p: BoxId, pts: &[Pt]) {
        if pts.len() < 2 {
            return;
        }
        let d = self.store.diagram();
        let s = self.view.space(d, p);
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for q in pts {
            (x0, y0) = (x0.min(q.x), y0.min(q.y));
            (x1, y1) = (x1.max(q.x), y1.max(q.y));
        }
        let w = (x1 - x0).max(4.0);
        let h = (y1 - y0).max(4.0);
        let mut n = make::tree(
            Kind::Ink,
            (x0 - s.x) / s.k,
            (y0 - s.y) / s.k,
            w / s.k,
            h / s.k,
        );
        n.sw = Some(2.5 / s.k);
        let flat: Vec<f64> = pts
            .iter()
            .flat_map(|q| point(pt((q.x - x0) / w * UNIT, (q.y - y0) / w * UNIT)))
            .map(hundredths)
            .collect();
        n.pts = Some(flat.into());
        let op = Op::add(d[p].id.clone(), n);
        self.change(vec![op], None);
    }

    fn linked(&mut self, from: BoxId, at: Pt) {
        let to = self.box_at(at);
        let d = self.store.diagram();
        if self.view.can_link(d, Some(from), Some(to)) {
            let e = arrow(&d[from].id, &d[to].id);
            let id = e.id.clone();
            self.change(vec![Op::eadd(e)], None);
            self.set_tool(Tool::Move);
            if let Some(e) = self.store.diagram().find_edge(&id) {
                self.select(&[], Some(e));
                self.effect(Effect::FocusArrowLabel);
            }
            return;
        }
        // Let go over empty space: make another box like the first one there, already joined.
        let Some(p) = d.up(from) else { return };
        let first = &d[from];
        if self.view.room(d, at.x, at.y, |_| false) != p || kinds::is_leaf(first.kind) {
            return;
        }
        let s = self.view.space(d, p);
        let mut n = make::tree(
            first.kind,
            (at.x - s.x) / s.k - first.w / 2.0,
            (at.y - s.y) / s.k - first.h / 2.0,
            first.w,
            first.h,
        );
        n.name = format!("New {}", kinds::label_of(first.kind).to_lowercase());
        n.shape = first.shape;
        if shapes::shape_of(first.shape).bare {
            n.icon.clone_from(&first.icon);
            n.img.clone_from(&first.img);
        }
        if p != d.root() {
            n.x = util::clamp(n.x, 0.0, (UNIT - n.w).max(0.0));
            n.y = util::clamp(n.y, 0.0, (UNIT * d[p].h / d[p].w - n.h).max(0.0));
        }
        // Straighten it when it is nearly level with, or below, the first box.
        if (n.y - first.y).abs() < first.h * 0.35 {
            n.y = first.y;
        } else if (n.x - first.x).abs() < first.w * 0.35 {
            n.x = first.x;
        }
        // Too close: they would overlap.
        if n.x < first.x + first.w
            && first.x < n.x + n.w
            && n.y < first.y + first.h
            && first.y < n.y + n.h
        {
            return;
        }
        let e = arrow(&first.id, &n.id);
        let p = d[p].id.clone();
        self.add_and_name(p, n, vec![Op::eadd(e)]);
    }

    /// Words go where was clicked: into the text there, or as a new one.
    pub(crate) fn start_text(&mut self, at: Pt) {
        self.set_tool(Tool::Move);
        let n = self.box_at(at);
        let d = self.store.diagram();
        if kinds::is_words(d[n].kind) {
            self.select(&[n], None);
            self.rename(n);
        } else {
            let p = self.view.room(d, at.x, at.y, |_| false);
            self.type_at(p, at);
        }
    }
}
