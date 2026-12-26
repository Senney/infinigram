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
use infinigram_core::{kinds, lanes, links, routes, steer, util};
use infinigram_draw::{Face, Pt, Rect, Ruler, pt, rect};

use crate::grid::Grid;
use crate::places::{Camera, Where};
use crate::slots::Slots;
use crate::{places, text};

/// All that decides what a picture looks like.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    /// The diagram.
    pub d: &'a Diagram,
    /// Where it is seen from, settled.
    pub cam: Camera,
    /// Width of the window.
    pub w: f64,
    /// Height of the window.
    pub h: f64,
    /// Space on the left that labels stay out of.
    pub inset: f64,
    /// The selected boxes.
    pub boxes: &'a [BoxId],
    /// The selected arrow.
    pub edge: Option<EdgeId>,
    /// Suggested changes to point out.
    pub marks: Option<&'a Marks>,
}

impl<'a> Scene<'a> {
    /// A scene with nothing selected or pointed out.
    pub fn new(d: &'a Diagram, cam: Camera, w: f64, h: f64) -> Scene<'a> {
        Scene {
            d,
            cam,
            w,
            h,
            inset: 0.0,
            boxes: &[],
            edge: None,
            marks: None,
        }
    }

    /// The same view without selection or panel, as it is exported.
    pub fn for_export(self) -> Scene<'a> {
        Scene {
            inset: 0.0,
            boxes: &[],
            edge: None,
            ..self
        }
    }
}

/// Where the points of one path are in a list of points.
#[derive(Clone, Copy, Debug, Default)]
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
#[derive(Clone, Copy)]
struct Piece {
    edge: EdgeId,
    from: Pt,
    to: Pt,
}

/// An arrow as it shows inside one box.
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    /// Which arrow.
    pub e: EdgeId,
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
#[derive(Clone, Copy, Debug)]
pub struct Label {
    /// Which of [`Layout::arrows`] it belongs to.
    pub arrow: u32,
    /// Its text size.
    pub px: f64,
    /// Where it is.
    pub spot: Spot,
}

/// A box on screen, with what to draw in it.
#[derive(Clone, Debug)]
pub struct Seen {
    /// Which box.
    pub n: BoxId,
    /// Its rectangle on screen.
    pub r: Rect,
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
#[derive(Clone, Copy, Debug)]
pub struct Path<'a> {
    /// Its points.
    pub pts: &'a [Pt],
    /// Where its label is.
    pub spot: Option<Spot>,
}

/// What a path was found for, this frame.
#[derive(Clone, Copy, Default)]
struct Found {
    points: Points,
    top: Option<BoxId>,
    wide: f64,
    spot: Option<Spot>,
}

/// What [`Layouter::layout`] worked out.
#[derive(Default)]
pub struct Layout {
    /// The boxes to draw, each before those in it. The first fills the picture, with all else in it.
    pub seen: Vec<Seen>,
    /// The arrows of the boxes, in drawing order.
    pub arrows: Vec<Arrow>,
    /// Their labels, in drawing order.
    pub labels: Vec<Label>,
    /// The arrow pieces that a click can find.
    pub hits: Vec<(EdgeId, Pt, Pt)>,
    points: Vec<Pt>,
    found: Slots<Found>,
}

impl Layout {
    /// The box that the drawing begins at.
    pub fn start(&self) -> Option<BoxId> {
        self.seen.first().map(|s| s.n)
    }

    /// The path of an arrow that was needed, unless it has none.
    pub fn path(&self, e: EdgeId) -> Option<Path<'_>> {
        let f = self.found.get(e).filter(|f| f.points.len > 0)?;
        Some(Path {
            pts: &self.points[f.points.range()],
            spot: f.spot,
        })
    }

    /// The points of an arrow of [`Layout::arrows`].
    pub fn points(&self, a: &Arrow) -> &[Pt] {
        &self.points[a.points.range()]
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
struct Level {
    rev: u64,
    k: f64,
    /// Where the level started on screen.
    at: Pt,
    /// Tells a box of a newly loaded diagram from one of the last.
    of: usize,
    edges: Vec<(EdgeId, Points)>,
    pts: Vec<Pt>,
    used: u64,
}

/// An arrow whose label still needs a place.
struct Waiting {
    arrow: u32,
    pieces: Range<u32>,
    must: bool,
}

/// A piece of a label's own arrow, cut to where a label can be.
#[derive(Clone, Copy)]
struct Room {
    x: f64,
    y: f64,
    len: f64,
    flat: bool,
}

/// Lists that are filled again for every frame.
#[derive(Default)]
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
#[derive(Default)]
pub struct Layouter {
    at: Where,
    out: Layout,
    levels: HashMap<BoxId, Level>,
    tmp: Scratch,
    frame: u64,
}

impl Layouter {
    /// Forgets the kept arrow paths. Call this when another diagram is opened or shown, and after a change that does
    /// not go through `Diagram::apply`, such as the direct setters used while dragging: they leave `rev` as it was.
    pub fn forget(&mut self) {
        self.levels.clear();
    }

    /// The last layout worked out.
    pub fn last(&self) -> &Layout {
        &self.out
    }

    /// The positions of the last layout. Ask only about the diagram it was made from, unchanged.
    pub fn places(&mut self) -> &mut Where {
        &mut self.at
    }

    /// Works out what a scene shows.
    pub fn layout<R: Ruler + ?Sized>(&mut self, scene: &Scene, ruler: &mut R) -> &Layout {
        let d = scene.d;
        self.frame += 1;
        self.at.reset(d, scene.cam, scene.w, scene.h);
        let out = &mut self.out;
        out.seen.clear();
        out.arrows.clear();
        out.labels.clear();
        out.hits.clear();
        out.points.clear();
        out.found.clear();
        let tmp = &mut self.tmp;
        tmp.chosen.clear();
        tmp.chosen.extend(scene.boxes.iter().copied());
        tmp.pieces.clear();
        tmp.indexed = 0;
        tmp.taken.clear();
        tmp.piece_grid.clear(scene.w, scene.h);
        tmp.taken_grid.clear(scene.w, scene.h);

        let mut start = scene.cam.f;
        while let Some(p) = d.up(start) {
            let r = self.at.rect(d, start);
            if self.at.covers(r) && places::openness(d, start, r) == 1.0 && !self.is_under(d, start)
            {
                break;
            }
            start = p;
        }
        Pass {
            scene,
            l: self,
            ruler,
        }
        .see(start, 1.0);
        // Levels that were not looked at for a while are dropped.
        if self.levels.len() > 64 {
            let old = self.frame.saturating_sub(8);
            self.levels.retain(|_, l| l.used >= old);
        }
        &self.out
    }
}

impl Layouter {
    /// Whether something in the window lies on top of a box: one that comes after it, or after a box around it. Things
    /// put on a box from outside stay there when it fills the window.
    fn is_under(&mut self, d: &Diagram, mut n: BoxId) -> bool {
        let (w, h) = (self.at.w, self.at.h);
        while let Some(p) = d.up(n) {
            let s = self.at.space(d, p);
            // The window, in the units of the box around.
            let (x0, y0) = (-s.x / s.k, -s.y / s.k);
            let (x1, y1) = ((w - s.x) / s.k, (h - s.y) / s.k);
            let over = d.kids(p).iter().rev().take_while(|&&q| q != n).any(|&q| {
                let q = &d[q];
                q.x < x1 && q.y < y1 && q.x + q.w > x0 && q.y + q.h > y0
            });
            if over {
                return true;
            }
            n = p;
        }
        false
    }
}

/// One run of the layout.
struct Pass<'s, 'a, R: Ruler + ?Sized> {
    scene: &'s Scene<'a>,
    l: &'s mut Layouter,
    ruler: &'s mut R,
}

impl<R: Ruler + ?Sized> Pass<'_, '_, R> {
    /// What to point out about a box. Something new is marked once, not again on everything in it.
    fn note_on(&self, n: BoxId) -> Option<Mark> {
        let (d, marks) = (self.scene.d, self.scene.marks?);
        let m = marks.get(&d[n].id)?;
        let p = d.up(n)?;
        (m != Mark::Add || marks.get(&d[p].id) != Some(Mark::Add)).then_some(m)
    }

    fn note_on_edge(&self, e: EdgeId) -> Option<Mark> {
        let (d, marks) = (self.scene.d, self.scene.marks?);
        let m = marks.get(&d[e].id)?;
        if m != Mark::Add {
            return Some(m);
        }
        let top = d.edge_top(e)?;
        let in_new = d
            .ancestors(top)
            .any(|n| marks.get(&d[n].id) == Some(Mark::Add));
        (!in_new).then_some(m)
    }

    fn see(&mut self, n: BoxId, mut alpha: f64) {
        let d = self.scene.d;
        let (w, h) = (self.scene.w, self.scene.h);
        let r = self.l.at.rect(d, n);
        let root = n == d.root();
        // The outermost canvas has no walls, so its own rectangle says nothing about where its boxes are.
        if !root
            && (r.x > w
                || r.y > h
                || r.x + r.w < 0.0
                || r.y + r.h < 0.0
                || (r.w < 2.0 && r.h < 2.0))
        {
            return;
        }
        let note = self.note_on(n);
        if note == Some(Mark::Delete) {
            alpha *= 0.4;
        }
        let open = places::openness(d, n, r);
        let inner = if open > 0.5 {
            alpha * (2.0 * open - 1.0)
        } else {
            0.0
        };
        let i = self.l.out.seen.len();
        let (arrows, labels) = (
            self.l.out.arrows.len() as u32,
            self.l.out.labels.len() as u32,
        );
        self.l.out.seen.push(Seen {
            n,
            r,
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
            self.arrows_in(n, r, (!root).then_some(r));
            let (a, b) = (
                self.l.out.arrows.len() as u32,
                self.l.out.labels.len() as u32,
            );
            self.l.out.seen[i].arrows.end = a;
            self.l.out.seen[i].labels.end = b;
        }
        for &q in d.kids(n) {
            self.see(q, inner);
        }
        self.l.out.seen[i].end = self.l.out.seen.len() as u32;
    }

    /// The path of an arrow on screen, finding those of its level when they are not known yet.
    fn path_of(&mut self, e: EdgeId) -> Option<Found> {
        let found = match self.l.out.found.get(e) {
            Some(f) => Some(f),
            None => {
                let top = self.scene.d.edge_top(e)?;
                self.find(top);
                self.l.out.found.get(e)
            }
        };
        found.filter(|f| f.points.len > 0)
    }

    /// The paths of all the arrows on a level, from those kept or worked out together, so that none hides another.
    fn find(&mut self, top: BoxId) {
        let d = self.scene.d;
        let (w, h) = (self.scene.w, self.scene.h);
        let origin = self.l.at.space(d, top);
        let of = d[top].id.as_ptr() as usize;
        let rev = d.rev();
        let frame = self.l.frame;
        let level = self.l.levels.entry(top).or_insert_with(|| Level {
            rev,
            k: f64::NAN,
            at: pt(0.0, 0.0),
            of,
            edges: Vec::new(),
            pts: Vec::new(),
            used: frame,
        });
        level.used = frame;
        let kept = level.rev == rev && level.of == of && (origin.k / level.k - 1.0).abs() <= 1e-12;
        if !kept {
            (level.rev, level.k, level.of) = (rev, origin.k, of);
            level.at = pt(origin.x, origin.y);
            level.edges.clear();
            level.pts.clear();
            route_level(d, &mut self.l.at, top, level);
        }
        let out = &mut self.l.out;
        let wide = UNIT * origin.k;
        // Exactly zero for paths just found, which are then used to the last bit.
        let (dx, dy) = (origin.x - level.at.x, origin.y - level.at.y);
        for &(e, kept) in &level.edges {
            let at = out.points.len() as u32;
            let pts = &level.pts[kept.range()];
            out.points.extend(pts.iter().map(|p| {
                pt(
                    util::clamp(p.x + dx, -FAR, w + FAR),
                    util::clamp(p.y + dy, -FAR, h + FAR),
                )
            }));
            out.found.set(
                e,
                Found {
                    points: Points {
                        start: at,
                        len: kept.len,
                    },
                    top: Some(top),
                    wide,
                    spot: None,
                },
            );
        }
    }

    /// The arrows in a box, and then their labels, so that no arrow runs through the text of another.
    fn arrows_in(&mut self, n: BoxId, r: Rect, clip: Option<Rect>) {
        let (scene, d) = (self.scene, self.scene.d);
        let (w, h) = (scene.w, scene.h);
        self.l.tmp.waiting.clear();
        for &e in d.edges_in(n) {
            let Some(f) = self.path_of(e) else { continue };
            let out = &mut self.l.out;
            let pts = &out.points[f.points.range()];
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
            let way = links::way_of(d, e, &self.l.tmp.chosen);
            let top = f.top == Some(n);
            let note = self.note_on_edge(e);
            let out = &mut self.l.out;
            let tmp = &mut self.l.tmp;
            let arrow = out.arrows.len() as u32;
            out.arrows.push(Arrow {
                e,
                points: f.points,
                size: util::clamp((if top { r.w } else { f.wide }) / 900.0, 0.25, 1.0),
                way,
                on: scene.edge == Some(e) || way.is_some(),
                note,
                clipped: !top && clip.is_some(),
            });
            let first = tmp.pieces.len() as u32;
            let Points { start, len } = f.points;
            for i in (start + 1)..(start + len) {
                let (p, q) = (out.points[i as usize - 1], out.points[i as usize]);
                if p.x.max(q.x) < 0.0 || p.x.min(q.x) > w || p.y.max(q.y) < 0.0 || p.y.min(q.y) > h
                {
                    continue;
                }
                if top || f.spot.is_none() {
                    out.hits.push((e, p, q));
                }
                tmp.pieces.push(Piece {
                    edge: e,
                    from: p,
                    to: q,
                });
            }
            let edge = &d[e];
            let labelled = edge.label.as_deref().is_some_and(|l| !l.is_empty());
            let last = tmp.pieces.len() as u32;
            if labelled && last > first && f.spot.is_none() {
                // Labels of arrows that join something deeper inside the selection still wait for room.
                let must = scene.edge == Some(e)
                    || scene.boxes.iter().any(|&q| {
                        d.get(q)
                            .is_some_and(|q| q.id == edge.from || q.id == edge.to)
                    });
                tmp.waiting.push(Waiting {
                    arrow,
                    pieces: first..last,
                    must,
                });
            }
        }
        if !self.l.tmp.waiting.is_empty() {
            self.labels_in(n, clip);
        }
    }

    fn labels_in(&mut self, n: BoxId, clip: Option<Rect>) {
        let (scene, d) = (self.scene, self.scene.d);
        let (w, h) = (scene.w, scene.h);
        let tmp = &mut self.l.tmp;
        tmp.near.clear();
        tmp.near_grid.clear(w, h);
        for &k in d.kids(n) {
            if !kinds::is_solid(d[k].kind) {
                continue;
            }
            let b = self.l.at.rect(d, k);
            if b.x < w && b.y < h && b.x + b.w > 0.0 && b.y + b.h > 0.0 {
                tmp.near_grid.insert(b, tmp.near.len() as u32);
                tmp.near.push(b);
            }
        }
        // What is selected gets the first pick.
        let mut waiting = mem::take(&mut tmp.waiting);
        let arrows = &self.l.out.arrows;
        waiting.sort_by_key(|q| (!q.must, !arrows[q.arrow as usize].on));
        for q in &waiting {
            let arrow = self.l.out.arrows[q.arrow as usize];
            let Some(f) = self.l.out.found.get(arrow.e) else {
                continue;
            };
            let px = util::clamp(f.wide * 0.0135, 0.0, 14.0);
            if px <= 6.0 || f.spot.is_some() {
                continue;
            }
            let label = d[arrow.e].label.as_deref().unwrap_or_default();
            // The font is set with one decimal, so it is measured that way too.
            let wide = self.ruler.width(label, Face::SansMedium, text::round1(px)) + px * 0.9;
            let clip = if arrow.clipped { clip } else { None };
            let Some(spot) = place(scene, &mut self.l.tmp, arrow.e, q, wide, px, clip) else {
                continue;
            };
            self.l.out.found.set(
                arrow.e,
                Found {
                    spot: Some(spot),
                    ..f
                },
            );
            let tmp = &mut self.l.tmp;
            tmp.taken_grid.insert(spot.rect, tmp.taken.len() as u32);
            tmp.taken.push(spot.rect);
            self.l.out.labels.push(Label {
                arrow: q.arrow,
                px,
                spot,
            });
        }
        self.l.tmp.waiting = waiting;
    }
}

/// Boxes an arrow should go around are the solid ones on its level, unless there are too many to steer between.
const MOST_WALLS: usize = 60;
/// Detours keep clear of the other arrows, on levels with this many at most.
const MOST_NEIGHBOURS: usize = 80;

/// Finds the paths of the arrows on a level and keeps them in `level`.
fn route_level(d: &Diagram, at: &mut Where, top: BoxId, level: &mut Level) {
    let wide = UNIT * at.space(d, top).k;
    let mut solid: Vec<BoxId> = d
        .kids(top)
        .iter()
        .copied()
        .filter(|&k| kinds::is_solid(d[k].kind))
        .collect();
    if solid.len() > MOST_WALLS {
        solid.clear();
    }
    let rects: Vec<Rect> = solid.iter().map(|&k| at.rect(d, k)).collect();
    let walls = Walls::new(&rects);
    let all = d.edges_in(top);
    let at = RefCell::new(at);

    // The ends of the arrows that are of this level, and the box directly in it that holds each.
    let own = |e: EdgeId| {
        let (a, b) = d.ends(e)?;
        let (ka, kb) = (d.child_toward(top, a)?, d.child_toward(top, b)?);
        (ka != kb).then_some((a, b, ka, kb))
    };
    let anchors = |a: BoxId, b: BoxId| -> (Anchor, Anchor) {
        let at = &mut *at.borrow_mut();
        (at.anchor(d, a, top), at.anchor(d, b, top))
    };
    let via_of = |e: EdgeId| at.borrow_mut().via(d, e, top);
    let none = Walls::default();
    let steered = |e: EdgeId, a: &Anchor, b: &Anchor, walls: &Walls, skip| {
        d[e].via.as_ref()?;
        steer::steer(a, b, &via_of(e), walls, skip, wide * 0.026)
    };

    // The plain paths of the arrows, for detours to keep clear of. Worked out only when a detour is made.
    let neighbours: OnceCell<Vec<(EdgeId, Route)>> = OnceCell::new();
    let plain = || {
        let mut list = Vec::new();
        if all.len() <= MOST_NEIGHBOURS {
            for &e in all {
                let Some((a, b, ..)) = own(e) else { continue };
                let (a, b) = anchors(a, b);
                let path = steered(e, &a, &b, &none, [None, None])
                    .or_else(|| routes::route(&a, &b, &none, [None, None], GAP, None));
                if let Some(path) = path {
                    list.push((e, path));
                }
            }
        }
        list
    };

    let mut edges: Vec<EdgeId> = Vec::with_capacity(all.len());
    let mut strands: Vec<Strand> = Vec::with_capacity(all.len());
    for &e in all {
        let Some((a, b, ka, kb)) = own(e) else {
            continue;
        };
        let (a, b) = anchors(a, b);
        let skip = if solid.is_empty() {
            [None, None]
        } else {
            [ka, kb].map(|k| solid.iter().position(|&s| s == k))
        };
        let given = steered(e, &a, &b, &walls, skip);
        let is_given = given.is_some();
        let others = || {
            neighbours
                .get_or_init(plain)
                .iter()
                .filter(|(o, _)| *o != e)
                .map(|(_, p)| p.clone())
                .collect()
        };
        let pts =
            given.or_else(|| routes::route(&a, &b, &walls, skip, wide * 0.026, Some(&others)));
        match pts {
            Some(pts) => {
                edges.push(e);
                strands.push(Strand {
                    pts,
                    a,
                    b,
                    via: if is_given { via_of(e) } else { Vec::new() },
                });
            }
            None => level.edges.push((e, Points::default())),
        }
    }
    if strands.is_empty() {
        return;
    }
    let apart = lanes::separate(strands, &walls, (wide * 0.011).min(LANE), wide * 1e-5);
    for (e, pts) in edges.into_iter().zip(apart) {
        let start = level.pts.len() as u32;
        level.pts.extend_from_slice(&pts);
        let len = pts.len() as u32;
        level.edges.push((e, Points { start, len }));
    }
}

/// Finds a clear place for a label on its own arrow, on the longest piece that has one. Without one the label waits
/// until you zoom in further, unless it must be shown.
fn place(
    scene: &Scene,
    tmp: &mut Scratch,
    e: EdgeId,
    of: &Waiting,
    w: f64,
    px: f64,
    clip: Option<Rect>,
) -> Option<Spot> {
    let h = px * 1.15;
    let left = scene.inset.max(clip.map_or(f64::NEG_INFINITY, |c| c.x));
    let right = scene.w.min(clip.map_or(f64::INFINITY, |c| c.x + c.w));
    let top = 60f64.max(clip.map_or(f64::NEG_INFINITY, |c| c.y));
    let bottom = (scene.h - 70.0).min(clip.map_or(f64::INFINITY, |c| c.y + c.h));

    // Only now are the pieces put in the grid, so that a picture without labels pays nothing for it.
    while tmp.indexed < tmp.pieces.len() {
        let Piece { from: p, to: q, .. } = tmp.pieces[tmp.indexed];
        let r = rect(
            p.x.min(q.x),
            p.y.min(q.y),
            (p.x - q.x).abs(),
            (p.y - q.y).abs(),
        );
        tmp.piece_grid.insert(r, tmp.indexed as u32);
        tmp.indexed += 1;
    }

    tmp.mine.clear();
    for &Piece { from: p, to: q, .. } in
        &tmp.pieces[of.pieces.start as usize..of.pieces.end as usize]
    {
        let (far_x, far_y) = (left.max(right), top.max(bottom));
        let x0 = util::clamp(p.x.min(q.x), left, far_x);
        let x1 = util::clamp(p.x.max(q.x), left, far_x);
        let y0 = util::clamp(p.y.min(q.y), top, far_y);
        let y1 = util::clamp(p.y.max(q.y), top, far_y);
        let flat = (p.x - q.x).abs() > (p.y - q.y).abs();
        tmp.mine.push(Room {
            x: (x0 + x1) / 2.0,
            y: (y0 + y1) / 2.0,
            len: if flat { x1 - x0 } else { y1 - y0 },
            flat,
        });
    }
    // Pieces as long as each other stay in order, however the last bits of their places fall.
    let size = |r: &Room| (r.len * 1e6).round();
    tmp.mine.sort_by(|a, b| size(b).total_cmp(&size(a)));

    // The label with its middle at a point.
    let at = |x: f64, mut y: f64, up: bool, flat: bool, len: f64| {
        let (bw, bh) = if up { (h, w) } else { (w, h) };
        if flat && len < w + px * 2.0 {
            y -= px * 1.1; // too short to break the line: sit above it
        }
        let r = rect(x - bw / 2.0, y - bh / 2.0, bw, bh);
        Spot {
            rect: r,
            up,
            back: (!flat || len >= w + px * 2.0).then_some(r),
        }
    };
    let mut second = None;
    for &Room { x, y, len, flat } in &tmp.mine {
        if len <= 0.0 && !of.must {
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
                let s = spot.rect;
                // A little may slip under the boxes at either end of a short arrow.
                let m = if flat { w * 0.12 } else { 0.0 };
                let core = rect(s.x + m, s.y, s.w - 2.0 * m, s.h);
                if tmp
                    .near_grid
                    .any(core, |i| touch(tmp.near[i as usize], core))
                    || tmp.taken_grid.any(s, |i| touch(tmp.taken[i as usize], s))
                {
                    continue;
                }
                let mut crossed = false;
                // It would sit on an arrow beside this one, and look like that one's label.
                let covers = tmp.piece_grid.any(s, |i| {
                    let Piece {
                        edge: o,
                        from: p,
                        to: q,
                    } = tmp.pieces[i as usize];
                    if o == e
                        || p.x.max(q.x) <= s.x
                        || p.x.min(q.x) >= s.x + s.w
                        || p.y.max(q.y) <= s.y
                        || p.y.min(q.y) >= s.y + s.h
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
    if second.is_some() || !of.must {
        return second;
    }
    let first = *tmp.mine.first()?;
    Some(at(first.x, first.y, false, first.flat, first.len))
}
