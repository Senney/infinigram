//! Works out what to draw for a diagram seen from somewhere: which boxes, how far open, the path of every arrow and the
//! place of every label. It draws nothing, and needs only a way to measure text. The painting reads the result, and
//! clicks, steering and pictures read the same one.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::mem;
use std::ops::Range;

use infinigram_core::lanes::Strand;
use infinigram_core::links::Way;
use infinigram_core::model::{BoxId, Diagram, EdgeId, UNIT};
use infinigram_core::propose::{Mark, Marks};
use infinigram_core::routes::{Anchor, Path as Route, Walls};
use infinigram_core::{lanes, links, routes, steer, util};
use infinigram_draw::{Face, Pt, Rect, Ruler, pt, rect};

use crate::grid::Grid;
use crate::places::{Camera, Positions};
use crate::slots::Slots;
use crate::{places, text};

/// All that decides what a picture looks like.
#[derive(Clone, Copy, Debug)]
pub struct Scene<'diagram> {
    /// The diagram.
    pub diagram: &'diagram Diagram,
    /// Where it is seen from, settled.
    pub camera: Camera,
    /// Width of the window.
    pub w: f64,
    /// Height of the window.
    pub h: f64,
    /// Space on the left that labels stay out of.
    pub inset: f64,
    /// The selected boxes.
    pub boxes: &'diagram [BoxId],
    /// The selected arrow.
    pub edge: Option<EdgeId>,
    /// Suggested changes to point out.
    pub marks: Option<&'diagram Marks>,
}

impl<'diagram> Scene<'diagram> {
    /// A scene with nothing selected or pointed out.
    pub fn new(diagram: &'diagram Diagram, camera: Camera, w: f64, h: f64) -> Self {
        Scene {
            diagram,
            camera,
            w,
            h,
            inset: 0.0,
            boxes: &[],
            edge: None,
            marks: None,
        }
    }

    /// The same view without selection or panel, as it is exported.
    #[must_use]
    pub fn for_export(self) -> Self {
        Scene {
            inset: 0.0,
            boxes: &[],
            edge: None,
            ..self
        }
    }
}

/// Where the points of one path are in a list of points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Points {
    start: u32,
    len: u32,
}

impl Points {
    fn range(self) -> Range<usize> {
        self.start as usize..(self.start + self.len) as usize
    }
}

/// A level piece or an upright one of an arrow, on screen.
#[derive(Clone, Copy, Debug)]
struct Piece {
    edge: EdgeId,
    from: Pt,
    to: Pt,
}

/// An arrow as it shows inside one box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrow {
    /// Which arrow.
    pub edge: EdgeId,
    points: Points,
    /// How big its line and ends are. 1 is full size.
    pub size: f64,
    /// How it runs for the selected boxes, if it touches them.
    pub way: Option<Way>,
    /// It stands out: it is selected, or touches a selected box.
    pub on: bool,
    /// What a suggestion does to it.
    pub note: Option<Mark>,
    /// It belongs to a box further out, and only shows inside this one.
    pub clipped: bool,
}

/// The place of a label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    /// Where the words go.
    pub rect: Rect,
    /// Reads from bottom to top.
    pub up: bool,
    /// The part of the line to blank out behind the text, if any.
    pub back: Option<Rect>,
}

/// A label of an arrow, placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Label {
    /// Which of [`Layout::arrows`] it belongs to.
    pub arrow: u32,
    /// Its text size.
    pub font_size: f64,
    /// Where it is.
    pub spot: Spot,
}

/// A box on screen, with what to draw in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// Which box.
    pub node: BoxId,
    /// Its rectangle on screen.
    pub rect: Rect,
    /// How strong it shows.
    pub alpha: f64,
    /// 0 when it is closed, 1 when its contents are fully shown.
    pub open: f64,
    /// What a suggestion does to it.
    pub note: Option<Mark>,
    /// How strong what is inside shows. At 0 there is nothing to see of the inside.
    pub inner: f64,
    /// Its [`Layout::arrows`].
    pub arrows: Range<u32>,
    /// Its [`Layout::labels`].
    pub labels: Range<u32>,
    /// One past the last box in it, in [`Layout::seen`].
    pub end: u32,
}

/// The path of an arrow as it was last worked out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path<'layout> {
    /// Its points.
    pub points: &'layout [Pt],
    /// Where its label is.
    pub spot: Option<Spot>,
}

/// What a path was found for, this frame.
#[derive(Clone, Copy, Default, Debug)]
struct Found {
    points: Points,
    top: Option<BoxId>,
    wide: f64,
    spot: Option<Spot>,
}

/// A straight piece of an arrow that a click can find.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The arrow it is a piece of.
    pub edge: EdgeId,
    /// Where it starts.
    pub from: Pt,
    /// Where it ends.
    pub to: Pt,
}

/// What [`Layouter::layout`] worked out.
#[derive(Default, Debug)]
pub struct Layout {
    /// The boxes to draw, each before those in it. The first fills the picture, with all else in it.
    pub seen: Vec<Seen>,
    /// The arrows of the boxes, in drawing order.
    pub arrows: Vec<Arrow>,
    /// Their labels, in drawing order.
    pub labels: Vec<Label>,
    /// The arrow pieces that a click can find.
    pub hits: Vec<Hit>,
    points: Vec<Pt>,
    found: Slots<Found>,
}

impl Layout {
    /// The box that the drawing begins at.
    #[must_use]
    pub fn start(&self) -> Option<BoxId> {
        self.seen.first().map(|s| s.node)
    }

    /// The path of an arrow that was needed, unless it has none.
    #[must_use]
    pub fn path(&self, edge: EdgeId) -> Option<Path<'_>> {
        let found = self.found.get(edge).filter(|found| found.points.len > 0)?;
        Some(Path {
            points: &self.points[found.points.range()],
            spot: found.spot,
        })
    }

    /// The points of an arrow of [`Layout::arrows`].
    ///
    /// # Panics
    ///
    /// For an arrow of another layout, when this one has fewer points.
    #[must_use]
    pub fn points(&self, arrow: &Arrow) -> &[Pt] {
        &self.points[arrow.points.range()]
    }
}

/// How far apart arrows that share a way are drawn. It grows as you zoom in, up to room for a label on each.
const LANE: f64 = 24.0;
/// Paths are cut this far outside the window. Every piece is level or upright, so this is safe.
const FAR: f64 = 4000.0;
/// The gap a path keeps from a box when no other is given.
const GAP: f64 = 12.0;

fn touch(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// The paths of all the arrows on a level, where they were on screen when they were found. Until the scale or the
/// diagram changes they are only moved along with the level.
///
/// Where two routes are exactly as good as each other, the last bits of the numbers decide between them, so paths worked
/// out afresh after a slide may take the other one. Kept paths hold on to the first.
#[derive(Debug)]
struct Level {
    rev: u64,
    scale: f64,
    /// Where the level started on screen.
    at: Pt,
    /// Tells a box of a newly loaded diagram from one of the last.
    loaded: usize,
    edges: Vec<(EdgeId, Points)>,
    pts: Vec<Pt>,
    used: u64,
}

/// An arrow whose label still needs a place.
#[derive(Debug)]
struct Waiting {
    arrow: u32,
    pieces: Range<u32>,
    must: bool,
}

/// A piece of a label's own arrow, cut to where a label can be.
#[derive(Clone, Copy, Debug)]
struct Room {
    x: f64,
    y: f64,
    len: f64,
    flat: bool,
}

/// Lists that are filled again for every frame.
#[derive(Default, Debug)]
struct Scratch {
    chosen: HashSet<BoxId>,
    /// All arrow pieces so far that are on screen.
    pieces: Vec<Piece>,
    /// How many of them are in the grid.
    indexed: usize,
    piece_grid: Grid,
    /// The places taken by labels.
    taken: Vec<Rect>,
    taken_grid: Grid,
    /// The solid boxes near the labels of one level.
    near: Vec<Rect>,
    near_grid: Grid,
    waiting: Vec<Waiting>,
    mine: Vec<Room>,
}

/// Works out layouts, and keeps what can be used again: the arrow paths of a level stay as long as only the camera
/// slides.
#[derive(Default, Debug)]
pub struct Layouter {
    positions: Positions,
    result: Layout,
    levels: HashMap<BoxId, Level>,
    scratch: Scratch,
    frame: u64,
}

impl Layouter {
    /// Forgets the kept arrow paths. Call this when another diagram is opened or shown, and after a change that does
    /// not go through `Diagram::apply`, such as the direct setters used while dragging: they leave `rev` as it was.
    pub fn forget(&mut self) {
        self.levels.clear();
    }

    /// The last layout worked out.
    #[must_use]
    pub fn last(&self) -> &Layout {
        &self.result
    }

    /// The positions of the last layout. Ask only about the diagram it was made from, unchanged.
    pub fn positions(&mut self) -> &mut Positions {
        &mut self.positions
    }

    /// Works out what a scene shows.
    pub fn layout<R: Ruler + ?Sized>(&mut self, scene: &Scene<'_>, ruler: &mut R) -> &Layout {
        let diagram = scene.diagram;
        self.frame += 1;
        self.positions
            .reset(diagram, scene.camera, scene.w, scene.h);
        let result = &mut self.result;
        result.seen.clear();
        result.arrows.clear();
        result.labels.clear();
        result.hits.clear();
        result.points.clear();
        result.found.clear();
        let scratch = &mut self.scratch;
        scratch.chosen.clear();
        scratch.chosen.extend(scene.boxes.iter().copied());
        scratch.pieces.clear();
        scratch.indexed = 0;
        scratch.taken.clear();
        scratch.piece_grid.clear(scene.w, scene.h);
        scratch.taken_grid.clear(scene.w, scene.h);

        let mut start = scene.camera.box_id;
        while let Some(parent) = diagram.up(start) {
            let bounds = self.positions.rect(diagram, start);
            if self.positions.covers(bounds)
                && places::openness(diagram, start, bounds) == 1.0
                && !self.is_under(diagram, start)
            {
                break;
            }
            start = parent;
        }
        Pass {
            scene,
            layouter: self,
            ruler,
        }
        .see(start, 1.0);
        // Levels that were not looked at for a while are dropped.
        if self.levels.len() > 64 {
            let old = self.frame.saturating_sub(8);
            self.levels.retain(|_, l| l.used >= old);
        }
        &self.result
    }
}

impl Layouter {
    /// Whether something in the window lies on top of a box: one that comes after it, or after a box around it. Things
    /// put on a box from outside stay there when it fills the window.
    fn is_under(&mut self, diagram: &Diagram, mut id: BoxId) -> bool {
        let (w, h) = (self.positions.w, self.positions.h);
        while let Some(parent) = diagram.up(id) {
            let space = self.positions.space(diagram, parent);
            // The window, in the units of the box around.
            let (x0, y0) = (-space.x / space.scale, -space.y / space.scale);
            let (x1, y1) = ((w - space.x) / space.scale, (h - space.y) / space.scale);
            let over = diagram
                .kids(parent)
                .iter()
                .rev()
                .take_while(|&&q| q != id)
                .any(|&q| {
                    let q = &diagram[q];
                    q.x < x1 && q.y < y1 && q.x + q.w > x0 && q.y + q.h > y0
                });
            if over {
                return true;
            }
            id = parent;
        }
        false
    }
}

/// One run of the layout.
struct Pass<'diagram, 'run, R: Ruler + ?Sized> {
    scene: &'run Scene<'diagram>,
    layouter: &'run mut Layouter,
    ruler: &'run mut R,
}

impl<R: Ruler + ?Sized> Pass<'_, '_, R> {
    /// What to point out about a box. Something new is marked once, not again on everything in it.
    fn note_on(&self, id: BoxId) -> Option<Mark> {
        let (diagram, marks) = (self.scene.diagram, self.scene.marks?);
        let mark = marks.get(&diagram[id].id)?;
        let parent = diagram.up(id)?;
        (mark != Mark::Add || marks.get(&diagram[parent].id) != Some(Mark::Add)).then_some(mark)
    }

    fn note_on_edge(&self, edge: EdgeId) -> Option<Mark> {
        let (diagram, marks) = (self.scene.diagram, self.scene.marks?);
        let mark = marks.get(&diagram[edge].id)?;
        if mark != Mark::Add {
            return Some(mark);
        }
        let top = diagram.edge_top(edge)?;
        let in_new = diagram
            .ancestors(top)
            .any(|around| marks.get(&diagram[around].id) == Some(Mark::Add));
        (!in_new).then_some(mark)
    }

    fn see(&mut self, id: BoxId, mut alpha: f64) {
        let diagram = self.scene.diagram;
        let (w, h) = (self.scene.w, self.scene.h);
        let bounds = self.layouter.positions.rect(diagram, id);
        let root = id == diagram.root();
        // The outermost canvas has no walls, so its own rectangle says nothing about where its boxes are.
        if !root
            && (bounds.x > w
                || bounds.y > h
                || bounds.x + bounds.w < 0.0
                || bounds.y + bounds.h < 0.0
                || (bounds.w < 2.0 && bounds.h < 2.0))
        {
            return;
        }
        let note = self.note_on(id);
        if note == Some(Mark::Delete) {
            alpha *= 0.4;
        }
        let open = places::openness(diagram, id, bounds);
        let inner = if open > 0.5 {
            alpha * (2.0 * open - 1.0)
        } else {
            0.0
        };
        let i = self.layouter.result.seen.len();
        let (arrows, labels) = (
            self.layouter.result.arrows.len() as u32,
            self.layouter.result.labels.len() as u32,
        );
        self.layouter.result.seen.push(Seen {
            node: id,
            rect: bounds,
            alpha,
            open,
            note,
            inner,
            arrows: arrows..arrows,
            labels: labels..labels,
            end: i as u32 + 1,
        });
        if open <= 0.5 {
            return;
        }
        if inner >= 0.02 {
            self.arrows_in(id, bounds, (!root).then_some(bounds));
            let (arrow_count, label_count) = (
                self.layouter.result.arrows.len() as u32,
                self.layouter.result.labels.len() as u32,
            );
            self.layouter.result.seen[i].arrows.end = arrow_count;
            self.layouter.result.seen[i].labels.end = label_count;
        }
        for &child in diagram.kids(id) {
            self.see(child, inner);
        }
        self.layouter.result.seen[i].end = self.layouter.result.seen.len() as u32;
    }

    /// The path of an arrow on screen, finding those of its level when they are not known yet.
    fn path_of(&mut self, edge: EdgeId) -> Option<Found> {
        let found = if let Some(found) = self.layouter.result.found.get(edge) {
            Some(found)
        } else {
            let top = self.scene.diagram.edge_top(edge)?;
            self.find(top);
            self.layouter.result.found.get(edge)
        };
        found.filter(|found| found.points.len > 0)
    }

    /// The paths of all the arrows on a level, from those kept or worked out together, so that none hides another.
    fn find(&mut self, top: BoxId) {
        let diagram = self.scene.diagram;
        let (w, h) = (self.scene.w, self.scene.h);
        let origin = self.layouter.positions.space(diagram, top);
        let loaded = diagram[top].id.as_ptr() as usize;
        let rev = diagram.rev();
        let number = self.layouter.frame;
        let level = self.layouter.levels.entry(top).or_insert_with(|| Level {
            rev,
            scale: f64::NAN,
            at: pt(0.0, 0.0),
            loaded,
            edges: Vec::new(),
            pts: Vec::new(),
            used: number,
        });
        level.used = number;
        let kept = level.rev == rev
            && level.loaded == loaded
            && (origin.scale / level.scale - 1.0).abs() <= 1e-12;
        if !kept {
            (level.rev, level.scale, level.loaded) = (rev, origin.scale, loaded);
            level.at = pt(origin.x, origin.y);
            level.edges.clear();
            level.pts.clear();
            route_level(diagram, &mut self.layouter.positions, top, level);
        }
        let result = &mut self.layouter.result;
        let wide = UNIT * origin.scale;
        // Exactly zero for paths just found, which are then used to the last bit.
        let (dx, dy) = (origin.x - level.at.x, origin.y - level.at.y);
        for &(edge, path) in &level.edges {
            let at = result.points.len() as u32;
            let pts = &level.pts[path.range()];
            result.points.extend(pts.iter().map(|point| {
                pt(
                    util::clamp(point.x + dx, -FAR, w + FAR),
                    util::clamp(point.y + dy, -FAR, h + FAR),
                )
            }));
            result.found.set(
                edge,
                Found {
                    points: Points {
                        start: at,
                        len: path.len,
                    },
                    top: Some(top),
                    wide,
                    spot: None,
                },
            );
        }
    }

    /// The arrows in a box, and then their labels, so that no arrow runs through the text of another.
    fn arrows_in(&mut self, id: BoxId, bounds: Rect, clip: Option<Rect>) {
        let (scene, diagram) = (self.scene, self.scene.diagram);
        let (w, h) = (scene.w, scene.h);
        self.layouter.scratch.waiting.clear();
        for &edge in diagram.edges_in(id) {
            let Some(found) = self.path_of(edge) else {
                continue;
            };
            let result = &mut self.layouter.result;
            let pts = &result.points[found.points.range()];
            let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
            let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            for p in pts {
                x0 = x0.min(p.x);
                y0 = y0.min(p.y);
                x1 = x1.max(p.x);
                y1 = y1.max(p.y);
            }
            if x1 < 0.0 || x0 > w || y1 < 0.0 || y0 > h {
                continue;
            }
            let way = links::way_of(diagram, edge, &self.layouter.scratch.chosen);
            let top = found.top == Some(id);
            let note = self.note_on_edge(edge);
            let result = &mut self.layouter.result;
            let scratch = &mut self.layouter.scratch;
            let arrow = result.arrows.len() as u32;
            result.arrows.push(Arrow {
                edge,
                points: found.points,
                size: util::clamp((if top { bounds.w } else { found.wide }) / 900.0, 0.25, 1.0),
                way,
                on: scene.edge == Some(edge) || way.is_some(),
                note,
                clipped: !top && clip.is_some(),
            });
            let first = scratch.pieces.len() as u32;
            let Points { start, len } = found.points;
            for i in (start + 1)..(start + len) {
                let (p, q) = (result.points[i as usize - 1], result.points[i as usize]);
                if p.x.max(q.x) < 0.0 || p.x.min(q.x) > w || p.y.max(q.y) < 0.0 || p.y.min(q.y) > h
                {
                    continue;
                }
                if top || found.spot.is_none() {
                    result.hits.push(Hit {
                        edge,
                        from: p,
                        to: q,
                    });
                }
                scratch.pieces.push(Piece {
                    edge,
                    from: p,
                    to: q,
                });
            }
            let connection = &diagram[edge];
            let labelled = connection
                .label
                .as_deref()
                .is_some_and(|text| !text.is_empty());
            let last = scratch.pieces.len() as u32;
            if labelled && last > first && found.spot.is_none() {
                // Labels of arrows that join something deeper inside the selection still wait for room.
                let must = scene.edge == Some(edge)
                    || scene.boxes.iter().any(|&selected| {
                        diagram.get(selected).is_some_and(|selected| {
                            selected.id == connection.from || selected.id == connection.to
                        })
                    });
                scratch.waiting.push(Waiting {
                    arrow,
                    pieces: first..last,
                    must,
                });
            }
        }
        if !self.layouter.scratch.waiting.is_empty() {
            self.labels_in(id, clip);
        }
    }

    fn labels_in(&mut self, id: BoxId, clip: Option<Rect>) {
        let (scene, diagram) = (self.scene, self.scene.diagram);
        let (w, h) = (scene.w, scene.h);
        let scratch = &mut self.layouter.scratch;
        scratch.near.clear();
        scratch.near_grid.clear(w, h);
        for &kid in diagram.kids(id) {
            if !diagram[kid].kind.is_solid() {
                continue;
            }
            let obstacle = self.layouter.positions.rect(diagram, kid);
            if obstacle.x < w
                && obstacle.y < h
                && obstacle.x + obstacle.w > 0.0
                && obstacle.y + obstacle.h > 0.0
            {
                scratch
                    .near_grid
                    .insert(obstacle, scratch.near.len() as u32);
                scratch.near.push(obstacle);
            }
        }
        // What is selected gets the first pick.
        let mut waiting = mem::take(&mut scratch.waiting);
        let arrows = &self.layouter.result.arrows;
        waiting.sort_by_key(|next| (!next.must, !arrows[next.arrow as usize].on));
        for next in &waiting {
            let arrow = self.layouter.result.arrows[next.arrow as usize];
            let Some(found) = self.layouter.result.found.get(arrow.edge) else {
                continue;
            };
            let font_size = util::clamp(found.wide * 0.0135, 0.0, 14.0);
            if font_size <= 6.0 || found.spot.is_some() {
                continue;
            }
            let label = diagram[arrow.edge].label.as_deref().unwrap_or_default();
            // The font is set with one decimal, so it is measured that way too.
            let wide = self
                .ruler
                .width(label, Face::SansMedium, text::round1(font_size))
                + font_size * 0.9;
            let clip = if arrow.clipped { clip } else { None };
            let Some(spot) = place(
                scene,
                &mut self.layouter.scratch,
                arrow.edge,
                next,
                wide,
                font_size,
                clip,
            ) else {
                continue;
            };
            self.layouter.result.found.set(
                arrow.edge,
                Found {
                    spot: Some(spot),
                    ..found
                },
            );
            let scratch = &mut self.layouter.scratch;
            scratch
                .taken_grid
                .insert(spot.rect, scratch.taken.len() as u32);
            scratch.taken.push(spot.rect);
            self.layouter.result.labels.push(Label {
                arrow: next.arrow,
                font_size,
                spot,
            });
        }
        self.layouter.scratch.waiting = waiting;
    }
}

/// Boxes an arrow should go around are the solid ones on its level, unless there are too many to steer between.
const MOST_WALLS: usize = 60;
/// Detours keep clear of the other arrows, on levels with this many at most.
const MOST_NEIGHBOURS: usize = 80;

/// Finds the paths of the arrows on a level and keeps them in `level`.
fn route_level(diagram: &Diagram, positions: &mut Positions, top: BoxId, level: &mut Level) {
    let wide = UNIT * positions.space(diagram, top).scale;
    let mut solid: Vec<BoxId> = diagram
        .kids(top)
        .iter()
        .copied()
        .filter(|&kid| diagram[kid].kind.is_solid())
        .collect();
    if solid.len() > MOST_WALLS {
        solid.clear();
    }
    let rects: Vec<Rect> = solid
        .iter()
        .map(|&kid| positions.rect(diagram, kid))
        .collect();
    let walls = Walls::new(&rects);
    let all = diagram.edges_in(top);
    let positions = RefCell::new(positions);

    // The ends of the arrows that are of this level, and the box directly in it that holds each.
    let own = |edge: EdgeId| {
        let (a, b) = diagram.ends(edge)?;
        let (holder_a, holder_b) = (diagram.child_toward(top, a)?, diagram.child_toward(top, b)?);
        (holder_a != holder_b).then_some((a, b, holder_a, holder_b))
    };
    let anchors = |a: BoxId, b: BoxId| -> (Anchor, Anchor) {
        let mut positions = positions.borrow_mut();
        (
            positions.anchor(diagram, a, top),
            positions.anchor(diagram, b, top),
        )
    };
    let via_of = |edge: EdgeId| positions.borrow_mut().via(diagram, edge, top);
    let none = Walls::default();
    let steered = |edge: EdgeId, a: &Anchor, b: &Anchor, walls: &Walls, skip| {
        diagram[edge].via.as_ref()?;
        steer::steer(a, b, &via_of(edge), walls, skip, wide * 0.026)
    };

    // The plain paths of the arrows, for detours to keep clear of. Worked out only when a detour is made.
    let neighbours: OnceCell<Vec<(EdgeId, Route)>> = OnceCell::new();
    let plain = || {
        let mut list = Vec::new();
        if all.len() <= MOST_NEIGHBOURS {
            for &edge in all {
                let Some((a, b, ..)) = own(edge) else {
                    continue;
                };
                let (a, b) = anchors(a, b);
                let path = steered(edge, &a, &b, &none, [None, None])
                    .or_else(|| routes::route(&a, &b, &none, [None, None], GAP, None));
                if let Some(path) = path {
                    list.push((edge, path));
                }
            }
        }
        list
    };

    let mut edges: Vec<EdgeId> = Vec::with_capacity(all.len());
    let mut strands: Vec<Strand> = Vec::with_capacity(all.len());
    for &edge in all {
        let Some((a, b, holder_a, holder_b)) = own(edge) else {
            continue;
        };
        let (a, b) = anchors(a, b);
        let skip = if solid.is_empty() {
            [None, None]
        } else {
            [holder_a, holder_b].map(|kid| solid.iter().position(|&s| s == kid))
        };
        let given = steered(edge, &a, &b, &walls, skip);
        let is_given = given.is_some();
        let others = || {
            neighbours
                .get_or_init(plain)
                .iter()
                .filter(|(o, _)| *o != edge)
                .map(|(_, p)| p.clone())
                .collect()
        };
        let pts =
            given.or_else(|| routes::route(&a, &b, &walls, skip, wide * 0.026, Some(&others)));
        match pts {
            Some(pts) => {
                edges.push(edge);
                strands.push(Strand {
                    points: pts,
                    start: a,
                    end: b,
                    via: if is_given { via_of(edge) } else { Vec::new() },
                });
            }
            None => level.edges.push((edge, Points::default())),
        }
    }
    if strands.is_empty() {
        return;
    }
    let apart = lanes::separate(strands, &walls, (wide * 0.011).min(LANE), wide * 1e-5);
    for (edge, pts) in edges.into_iter().zip(apart) {
        let start = level.pts.len() as u32;
        level.pts.extend_from_slice(&pts);
        let len = pts.len() as u32;
        level.edges.push((edge, Points { start, len }));
    }
}

/// Finds a clear place for a label on its own arrow, on the longest piece that has one. Without one the label waits
/// until you zoom in further, unless it must be shown.
#[expect(
    clippy::manual_midpoint,
    reason = "the recorded numbers are these, to the last bit"
)]
fn place(
    scene: &Scene<'_>,
    scratch: &mut Scratch,
    edge: EdgeId,
    label: &Waiting,
    w: f64,
    font_size: f64,
    clip: Option<Rect>,
) -> Option<Spot> {
    let h = font_size * 1.15;
    let left = scene.inset.max(clip.map_or(f64::NEG_INFINITY, |c| c.x));
    let right = scene.w.min(clip.map_or(f64::INFINITY, |c| c.x + c.w));
    let top = 60f64.max(clip.map_or(f64::NEG_INFINITY, |c| c.y));
    let bottom = (scene.h - 70.0).min(clip.map_or(f64::INFINITY, |c| c.y + c.h));

    // Only now are the pieces put in the grid, so that a picture without labels pays nothing for it.
    while scratch.indexed < scratch.pieces.len() {
        let Piece { from: p, to: q, .. } = scratch.pieces[scratch.indexed];
        let bounds = rect(
            p.x.min(q.x),
            p.y.min(q.y),
            (p.x - q.x).abs(),
            (p.y - q.y).abs(),
        );
        scratch.piece_grid.insert(bounds, scratch.indexed as u32);
        scratch.indexed += 1;
    }

    scratch.mine.clear();
    for &Piece { from: p, to: q, .. } in
        &scratch.pieces[label.pieces.start as usize..label.pieces.end as usize]
    {
        let (far_x, far_y) = (left.max(right), top.max(bottom));
        let x0 = util::clamp(p.x.min(q.x), left, far_x);
        let x1 = util::clamp(p.x.max(q.x), left, far_x);
        let y0 = util::clamp(p.y.min(q.y), top, far_y);
        let y1 = util::clamp(p.y.max(q.y), top, far_y);
        let flat = (p.x - q.x).abs() > (p.y - q.y).abs();
        scratch.mine.push(Room {
            x: (x0 + x1) / 2.0,
            y: (y0 + y1) / 2.0,
            len: if flat { x1 - x0 } else { y1 - y0 },
            flat,
        });
    }
    // Pieces as long as each other stay in order, however the last bits of their places fall.
    let size = |room: &Room| (room.len * 1e6).round();
    scratch.mine.sort_by(|a, b| size(b).total_cmp(&size(a)));

    // The label with its middle at a point.
    let at = |x: f64, mut y: f64, up: bool, flat: bool, len: f64| {
        let (width, height) = if up { (h, w) } else { (w, h) };
        if flat && len < w + font_size * 2.0 {
            y -= font_size * 1.1; // too short to break the line: sit above it
        }
        let bounds = rect(x - width / 2.0, y - height / 2.0, width, height);
        Spot {
            rect: bounds,
            up,
            back: (!flat || len >= w + font_size * 2.0).then_some(bounds),
        }
    };
    let mut second = None;
    for &Room { x, y, len, flat } in &scratch.mine {
        if len <= 0.0 && !label.must {
            continue;
        }
        if flat && len < w * 0.8 {
            continue;
        }
        let ways: &[bool] = if flat { &[false] } else { &[false, true] };
        for &up in ways {
            let size = if flat || up { w } else { h };
            if !flat && len < size {
                continue;
            }
            let spare = (len - size) / 2.0;
            // The middle first, then further and further to either side.
            let steps: &[f64] = if spare > size * 0.3 {
                &[0.0, 0.3, -0.3, 0.6, -0.6, 0.9, -0.9]
            } else {
                &[0.0]
            };
            for &t in steps {
                let spot = at(
                    x + if flat { t * spare } else { 0.0 },
                    y + if flat { 0.0 } else { t * spare },
                    up,
                    flat,
                    len,
                );
                let area = spot.rect;
                // A little may slip under the boxes at either end of a short arrow.
                let margin = if flat { w * 0.12 } else { 0.0 };
                let core = rect(area.x + margin, area.y, area.w - 2.0 * margin, area.h);
                if scratch
                    .near_grid
                    .any(core, |i| touch(scratch.near[i as usize], core))
                    || scratch
                        .taken_grid
                        .any(area, |i| touch(scratch.taken[i as usize], area))
                {
                    continue;
                }
                let mut crossed = false;
                // It would sit on an arrow beside this one, and look like that one's label.
                let covers = scratch.piece_grid.any(area, |i| {
                    let Piece {
                        edge: other,
                        from: p,
                        to: q,
                    } = scratch.pieces[i as usize];
                    if other == edge
                        || p.x.max(q.x) <= area.x
                        || p.x.min(q.x) >= area.x + area.w
                        || p.y.max(q.y) <= area.y
                        || p.y.min(q.y) >= area.y + area.h
                    {
                        return false;
                    }
                    if ((p.x - q.x).abs() > (p.y - q.y).abs()) == flat {
                        return true;
                    }
                    crossed = true;
                    false
                });
                if covers {
                    continue;
                }
                if !crossed {
                    return Some(spot);
                }
                second.get_or_insert(spot);
            }
        }
    }
    if second.is_some() || !label.must {
        return second;
    }
    let first = *scratch.mine.first()?;
    Some(at(first.x, first.y, false, first.flat, first.len))
}
