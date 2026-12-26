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
    node: BoxId,
    x: f64,
    y: f64,
    /// Pixels per unit where it is.
    scale: f64,
}

pub(crate) struct Moving {
    from: Pt,
    nodes: Vec<BoxId>,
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
    node: BoxId,
    w: f64,
    h: f64,
    font_size: Option<f64>,
    scale: f64,
    /// How far down its contents reach, for each unit of its width.
    need: f64,
    tweaks: Vec<Op>,
}

pub(crate) struct Steering {
    from: Pt,
    edge: EdgeId,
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
    Inking { parent: BoxId, points: Vec<Pt> },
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

fn inside(outer: Rect, area: Rect) -> bool {
    area.x >= outer.x
        && area.y >= outer.y
        && area.right() <= outer.right()
        && area.bottom() <= outer.bottom()
}

impl Gesture {
    pub(crate) fn panning(at: Pt) -> Self {
        Self::Panning { last: at }
    }

    /// Selects what is wholly inside a frame.
    pub(crate) fn framing(at: Pt) -> Self {
        Self::Framing {
            from: at,
            frame: rect(at.x, at.y, 0.0, 0.0),
        }
    }

    pub(crate) fn drawing(at: Pt) -> Self {
        Self::Drawing {
            from: at,
            frame: rect(at.x, at.y, 0.0, 0.0),
        }
    }

    /// Draws by hand in box `p`.
    pub(crate) fn inking(at: Pt, parent: BoxId) -> Self {
        Self::Inking {
            parent,
            points: vec![at],
        }
    }

    pub(crate) fn moving(
        view: &View,
        diagram: &Diagram,
        at: Pt,
        nodes: Vec<BoxId>,
        pick: Option<BoxId>,
    ) -> Self {
        let was = nodes
            .iter()
            .filter_map(|&node| {
                Some(Was {
                    node,
                    x: diagram[node].x,
                    y: diagram[node].y,
                    scale: view.space(diagram, diagram.up(node)?).k,
                })
            })
            .collect();
        Self::Moving(Box::new(Moving {
            from: at,
            along: infinigram_scene::carried(view, diagram, &nodes),
            nodes,
            pick,
            was,
            tweaks: Vec::new(),
            into: None,
            guides: Vec::new(),
        }))
    }

    pub(crate) fn resizing(view: &View, diagram: &Diagram, at: Pt, node: BoxId) -> Self {
        let data = &diagram[node];
        let need = diagram
            .kids(node)
            .iter()
            .fold(0f64, |most, &q| most.max(diagram[q].y + diagram[q].h))
            / UNIT;
        Self::Resizing(Resizing {
            from: at,
            node,
            w: data.w,
            h: data.h,
            font_size: data.font_size.filter(|&fs| fs != 0.0),
            scale: view.space(diagram, diagram.up(node).unwrap_or(node)).k,
            need,
            tweaks: Vec::new(),
        })
    }

    /// Pulls an arrow to somewhere it has to pass.
    pub(crate) fn steering(at: Pt, diagram: &Diagram, edge: EdgeId, dot: Dot) -> Self {
        Self::Steering(Steering {
            from: at,
            edge,
            dot,
            via: diagram[edge]
                .via
                .as_deref()
                .map_or_default(<[Point]>::to_vec),
            tweaks: Vec::new(),
            guides: Vec::new(),
        })
    }

    /// The pointer's shape while moving, if it changes.
    pub(crate) fn cursor(&self) -> Option<Cursor> {
        match self {
            Self::Panning { .. } => Some(Cursor::Grabbing),
            Self::Steering(_) => Some(Cursor::Move),
            _ => None,
        }
    }

    /// The selected arrow keeps its dots meanwhile.
    pub(crate) fn keeps_dots(&self) -> bool {
        matches!(self, Self::Panning { .. } | Self::Steering(_))
    }

    /// Whether what it works on is still there.
    fn alive(&self, diagram: &Diagram) -> bool {
        match self {
            Self::Moving(moving) => moving.nodes.iter().all(|&node| diagram.contains(node)),
            Self::Resizing(resizing) => diagram.contains(resizing.node),
            Self::Steering(steering) => diagram.edge(steering.edge).is_some(),
            Self::Inking { parent, .. } => diagram.contains(*parent),
            Self::Linking { from, .. } => diagram.contains(*from),
            _ => true,
        }
    }

    /// Adds what it shows to what is drawn over the diagram.
    pub(crate) fn draw(&self, view: &View, diagram: &Diagram, theme: Theme, over: &mut Overlay) {
        if !self.alive(diagram) {
            return;
        }
        match self {
            Self::Framing { frame, .. } | Self::Drawing { frame, .. } => {
                over.frame = Some(*frame);
            }
            Self::Moving(moving) => {
                over.guides.clone_from(&moving.guides);
                over.drop = moving
                    .into
                    .filter(|&node| diagram.contains(node))
                    .map(|node| view.rect(diagram, node));
            }
            Self::Steering(steering) => over.guides.clone_from(&steering.guides),
            Self::Inking { parent, points } => {
                over.ink = Some(Stroking {
                    pts: points.clone(),
                    color: infinigram_scene::look(theme, diagram, *parent).ink,
                });
            }
            Self::Linking { at, from } => {
                let to = view.hit(diagram, at.x, at.y);
                over.link = Some(Pull {
                    from: view.rect(diagram, *from),
                    to: *at,
                    target: view
                        .can_link(diagram, Some(*from), Some(to))
                        .then(|| view.rect(diagram, to)),
                });
            }
            Self::Panning { .. } | Self::Resizing(_) | Self::Writing { .. } => {}
        }
    }
}

/// Lines up edges and middles with the neighbours in `p`. Returns how far to shift, and the guide lines to show.
fn snap(
    view: &View,
    diagram: &Diagram,
    bounds: Rect,
    skip: &[BoxId],
    parent: BoxId,
) -> (Pt, Vec<Guide>) {
    let mut shift = pt(0.0, 0.0);
    let mut guides: [Option<Guide>; 2] = [None, None];
    if diagram.kids(parent).len() > 400 {
        return (shift, Vec::new());
    }
    let (mut best_x, mut best_y) = (6.0, 6.0);
    for &other in diagram.kids(parent) {
        if skip.contains(&other) || kinds::is_ink(diagram[other].kind) {
            continue;
        }
        let other = view.rect(diagram, other);
        if other.x > view.w || other.y > view.h || other.right() < 0.0 || other.bottom() < 0.0 {
            continue;
        }
        for (own, theirs) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0), (0.5, 0.5)] {
            let dx = other.x + other.w * theirs - (bounds.x + bounds.w * own);
            let dy = other.y + other.h * theirs - (bounds.y + bounds.h * own);
            if dx.abs() < best_x {
                best_x = dx.abs();
                shift.x = dx;
                let x = other.x + other.w * theirs;
                guides[0] = Some([
                    x,
                    other.y.min(bounds.y),
                    x,
                    other.bottom().max(bounds.bottom()),
                ]);
            }
            if dy.abs() < best_y {
                best_y = dy.abs();
                shift.y = dy;
                let y = other.y + other.h * theirs;
                guides[1] = Some([
                    other.x.min(bounds.x),
                    y,
                    other.right().max(bounds.right()),
                    y,
                ]);
            }
        }
    }
    (shift, guides.into_iter().flatten().collect())
}

/// `+v.toFixed(2)`, which rounds a number that is exactly half way away from zero.
fn hundredths(value: f64) -> f64 {
    let eighths = value * 8.0;
    if eighths == eighths.trunc() && (eighths as i64) % 2 != 0 {
        return ((value.abs() * 100.0 + 0.5).floor() / 100.0).copysign(value);
    }
    format!("{value:.2}").parse().unwrap_or(value)
}

impl Editor {
    /// The pointer went somewhere.
    pub(crate) fn move_gesture(&mut self, gesture: &mut Gesture, to: To<'_>) {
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
            Gesture::Moving(moving) => self.move_boxes(moving, to),
            Gesture::Resizing(resizing) => self.resize_box(resizing, to),
            Gesture::Steering(steering) => self.steer(steering, to),
            Gesture::Inking { points, .. } => {
                for &q in to.trail {
                    let last = points[points.len() - 1];
                    if (q.x - last.x).hypot(q.y - last.y) > 1.5 {
                        points.push(q);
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
                let diagram = self.store.diagram();
                let room = self.view.room(diagram, frame.x, frame.y, |_| false);
                let inside: Vec<BoxId> = diagram
                    .kids(room)
                    .iter()
                    .copied()
                    .filter(|&k| inside(frame, self.view.rect(diagram, k)))
                    .collect();
                self.select(&inside, None);
            }
            Gesture::Drawing { frame, .. } => self.drawn(frame),
            Gesture::Moving(moving) => self.drop_boxes(*moving),
            Gesture::Resizing(resizing) => self.keep(resizing.tweaks),
            Gesture::Steering(steering) => self.keep(steering.tweaks),
            Gesture::Inking { parent, points } => self.inked(parent, &points),
            Gesture::Linking { at, from } => self.linked(from, at),
            Gesture::Writing { at } => self.start_text(at),
        }
    }

    /// Makes what was shown, or something in its place, one step to undo.
    fn keep(&mut self, ops: Vec<Op>) {
        self.take_back();
        self.change(ops, None);
    }

    fn move_boxes(&mut self, moving: &mut Moving, to: To<'_>) {
        if let Some(node) = moving.pick.take() {
            self.select(&[node], None);
        }
        let (dx, dy) = (to.at.x - moving.from.x, to.at.y - moving.from.y);
        self.shift_boxes(moving, dx, dy);
        let diagram = self.store.diagram();
        let dest = self
            .view
            .room(diagram, to.at.x, to.at.y, |k| moving.nodes.contains(&k));
        moving.into = moving
            .nodes
            .iter()
            .all(|&node| diagram.up(node) != Some(dest))
            .then_some(dest);
        moving.guides.clear();
        if to.alt || moving.into.is_some() {
            return;
        }
        let Some(parent) = moving.nodes.first().and_then(|&node| diagram.up(node)) else {
            return;
        };
        let bounds = self.view.bounds_of(diagram, &moving.nodes);
        let (by, lines) = snap(&self.view, diagram, bounds, &moving.nodes, parent);
        self.shift_boxes(moving, dx + by.x, dy + by.y);
        moving.guides = lines;
    }

    /// Shows the boxes this far from where they were.
    fn shift_boxes(&mut self, moving: &mut Moving, dx: f64, dy: f64) {
        self.take_back();
        let diagram = self.store.diagram();
        let along = moving.along.iter().filter_map(|c| {
            let via: Arc<[Point]> = infinigram_scene::shifted(&c.via, dx, dy, c.k).into();
            let id = Arc::clone(&diagram.edge(c.e)?.id);
            Some(Op::eset(id, EdgePatch::new().via(Some(via))))
        });
        let boxes = moving.was.iter().filter_map(|was| {
            let id = Arc::clone(&diagram.get(was.node)?.id);
            let patch = BoxPatch::new()
                .x(was.x + dx / was.scale)
                .y(was.y + dy / was.scale);
            Some(Op::set(id, patch))
        });
        moving.tweaks = along.chain(boxes).collect();
        self.show_preview(moving.tweaks.clone());
    }

    fn drop_boxes(&mut self, moving: Moving) {
        let diagram = self.store.diagram();
        let Some(into) = moving.into.filter(|&node| diagram.contains(node)) else {
            return self.keep(moving.tweaks);
        };
        // Worked out while the boxes are still where they were dragged to.
        let mut ops: Vec<Op> = moving
            .tweaks
            .into_iter()
            .filter(|o| matches!(o, Op::Eset { .. }))
            .collect();
        for &node in &moving.nodes {
            let Some(parent) = diagram.up(node) else {
                continue;
            };
            let patch = self.between(parent, into).scaled(&diagram[node]);
            ops.push(Op::mv(
                Arc::clone(&diagram[node].id),
                Arc::clone(&diagram[into].id),
                None,
                patch,
            ));
        }
        self.keep(ops);
    }

    fn resize_box(&mut self, resizing: &mut Resizing, to: To<'_>) {
        let diagram = self.store.diagram();
        let data = &diagram[resizing.node];
        let wide =
            (resizing.w + (to.at.x - resizing.from.x) / resizing.scale).max(12.0 / resizing.scale);
        let patch = if to.shift || kinds::is_words(data.kind) || shapes::shape_of(data.shape).bare {
            let patch = BoxPatch::new().w(wide).h(resizing.h * wide / resizing.w);
            match resizing.font_size {
                Some(fs) => patch.font_size(Some(fs * wide / resizing.w)),
                None => patch,
            }
        } else {
            let tall = (resizing.h + (to.at.y - resizing.from.y) / resizing.scale)
                .max(12.0 / resizing.scale)
                .max(resizing.need * wide);
            BoxPatch::new().w(wide).h(tall)
        };
        resizing.tweaks = vec![Op::set(Arc::clone(&data.id), patch)];
        self.show_preview(resizing.tweaks.clone());
    }

    /// Shows the arrow passing this point.
    fn put_dot(&mut self, steering: &mut Steering, at: Pt) {
        let diagram = self.store.diagram();
        let mut via = steering.via.clone();
        let units = infinigram_scene::to_units(&self.view, diagram, steering.edge, at);
        let i = steering.dot.i.min(via.len());
        if steering.dot.solid && i < via.len() {
            via[i] = units;
        } else {
            via.insert(i, units);
        }
        let Some(id) = diagram.edge(steering.edge).map(|e| Arc::clone(&e.id)) else {
            return;
        };
        steering.tweaks = vec![Op::eset(id, EdgePatch::new().via(Some(via.into())))];
        self.show_preview(steering.tweaks.clone());
    }

    fn steer(&mut self, steering: &mut Steering, to: To<'_>) {
        let at = pt(
            steering.dot.at.x + to.at.x - steering.from.x,
            steering.dot.at.y + to.at.y - steering.from.y,
        );
        self.put_dot(steering, at);
        let (line, guides) = infinigram_scene::straighten(
            &self.view,
            self.store.diagram(),
            self.painter.layout(),
            steering.edge,
            steering.dot.i,
            at,
        );
        steering.guides = if to.alt { Vec::new() } else { guides };
        if !to.alt {
            self.put_dot(steering, line);
        }
    }

    /// A dot was double-clicked.
    pub(crate) fn remove_tapped(&mut self, steering: &Steering) {
        if steering.dot.solid && self.store.diagram().edge(steering.edge).is_some() {
            self.remove_point(steering.edge, steering.dot.i);
        }
    }

    pub(crate) fn remove_point(&mut self, edge: EdgeId, i: usize) {
        if let Some(op) = infinigram_scene::remove_dot(self.store.diagram(), edge, i) {
            self.change(vec![op], None);
        }
    }

    // ---------- making something new ----------

    fn drawn(&mut self, frame: Rect) {
        if frame.w <= 8.0 || frame.h <= 8.0 {
            return;
        }
        let diagram = self.store.diagram();
        let middle = frame.center();
        let mut parent = self.view.room(diagram, middle.x, middle.y, |_| false);
        while let Some(up) = diagram.up(parent) {
            if inside(self.view.rect(diagram, parent), frame) {
                break;
            }
            parent = up;
        }
        let space = self.view.space(diagram, parent);
        let like = if parent == diagram.root() {
            diagram
                .kids(parent)
                .iter()
                .find(|&&k| kinds::kind_of(diagram[k].kind).spreads)
        } else {
            None
        };
        let kind = like.map_or_else(
            || kinds::next_in(diagram[parent].kind),
            |&k| diagram[k].kind,
        );
        let mut node = make::tree(
            kind,
            (frame.x - space.x) / space.k,
            (frame.y - space.y) / space.k,
            frame.w / space.k,
            frame.h / space.k,
        );
        node.name = format!("New {}", kinds::label_of(kind).to_lowercase());
        let parent = Arc::clone(&diagram[parent].id);
        self.add_and_name(parent, node, Vec::new());
    }

    /// Adds a box that was just made by hand, and lets the person name it.
    fn add_and_name(&mut self, parent: Id, node: Tree, more: Vec<Op>) {
        let id = Arc::clone(&node.id);
        let mut ops = vec![Op::add(parent, node)];
        ops.extend(more);
        self.change(ops, None);
        self.set_tool(Tool::Move);
        let Some(node) = self.store.diagram().find(&id) else {
            return;
        };
        self.select(&[node], None);
        self.rename(node);
    }

    fn inked(&mut self, parent: BoxId, points: &[Pt]) {
        if points.len() < 2 {
            return;
        }
        let diagram = self.store.diagram();
        let space = self.view.space(diagram, parent);
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for q in points {
            (x0, y0) = (x0.min(q.x), y0.min(q.y));
            (x1, y1) = (x1.max(q.x), y1.max(q.y));
        }
        let w = (x1 - x0).max(4.0);
        let h = (y1 - y0).max(4.0);
        let mut node = make::tree(
            Kind::Ink,
            (x0 - space.x) / space.k,
            (y0 - space.y) / space.k,
            w / space.k,
            h / space.k,
        );
        node.stroke_width = Some(2.5 / space.k);
        let flat: Vec<f64> = points
            .iter()
            .flat_map(|q| point(pt((q.x - x0) / w * UNIT, (q.y - y0) / w * UNIT)))
            .map(hundredths)
            .collect();
        node.points = Some(flat.into());
        let op = Op::add(Arc::clone(&diagram[parent].id), node);
        self.change(vec![op], None);
    }

    fn linked(&mut self, from: BoxId, at: Pt) {
        let to = self.box_at(at);
        let diagram = self.store.diagram();
        if self.view.can_link(diagram, Some(from), Some(to)) {
            let edge = arrow(&diagram[from].id, &diagram[to].id);
            let id = Arc::clone(&edge.id);
            self.change(vec![Op::eadd(edge)], None);
            self.set_tool(Tool::Move);
            if let Some(edge) = self.store.diagram().find_edge(&id) {
                self.select(&[], Some(edge));
                self.effect(Effect::FocusArrowLabel);
            }
            return;
        }
        // Let go over empty space: make another box like the first one there, already joined.
        let Some(parent) = diagram.up(from) else {
            return;
        };
        let first = &diagram[from];
        if self.view.room(diagram, at.x, at.y, |_| false) != parent || kinds::is_leaf(first.kind) {
            return;
        }
        let space = self.view.space(diagram, parent);
        let mut node = make::tree(
            first.kind,
            (at.x - space.x) / space.k - first.w / 2.0,
            (at.y - space.y) / space.k - first.h / 2.0,
            first.w,
            first.h,
        );
        node.name = format!("New {}", kinds::label_of(first.kind).to_lowercase());
        node.shape = first.shape;
        if shapes::shape_of(first.shape).bare {
            node.icon.clone_from(&first.icon);
            node.image.clone_from(&first.image);
        }
        if parent != diagram.root() {
            node.x = util::clamp(node.x, 0.0, (UNIT - node.w).max(0.0));
            node.y = util::clamp(
                node.y,
                0.0,
                (UNIT * diagram[parent].h / diagram[parent].w - node.h).max(0.0),
            );
        }
        // Straighten it when it is nearly level with, or below, the first box.
        if (node.y - first.y).abs() < first.h * 0.35 {
            node.y = first.y;
        } else if (node.x - first.x).abs() < first.w * 0.35 {
            node.x = first.x;
        }
        // Too close: they would overlap.
        if node.x < first.x + first.w
            && first.x < node.x + node.w
            && node.y < first.y + first.h
            && first.y < node.y + node.h
        {
            return;
        }
        let edge = arrow(&first.id, &node.id);
        let parent = Arc::clone(&diagram[parent].id);
        self.add_and_name(parent, node, vec![Op::eadd(edge)]);
    }

    /// Words go where was clicked: into the text there, or as a new one.
    pub(crate) fn start_text(&mut self, at: Pt) {
        self.set_tool(Tool::Move);
        let node = self.box_at(at);
        let diagram = self.store.diagram();
        if kinds::is_words(diagram[node].kind) {
            self.select(&[node], None);
            self.rename(node);
        } else {
            let parent = self.view.room(diagram, at.x, at.y, |_| false);
            self.type_at(parent, at);
        }
    }
}
