//! The editing commands. Each one is a single undo step.

use infinigram_core::model::{
    BoxData, BoxId, BoxPatch, Color, Diagram, EdgeData, EdgePatch, End, Kind, Op, Pt as Point, UNIT,
};
use infinigram_core::{kinds, library, links, tidy};
use infinigram_scene::{Camera, Space};

use crate::{Align, Editor, make};

/// A change of units, keeping the place on screen.
pub(crate) struct Fit {
    pub k: f64,
    /// Added to a place after scaling it.
    pub x: f64,
    pub y: f64,
}

impl Fit {
    pub fn x(&self, v: f64) -> f64 {
        self.x + v * self.k
    }

    pub fn y(&self, v: f64) -> f64 {
        self.y + v * self.k
    }

    /// A box's position and size in the new units.
    pub fn scaled(&self, b: &BoxData) -> BoxPatch {
        let mut v = BoxPatch::new()
            .x(self.x(b.x))
            .y(self.y(b.y))
            .w(b.w * self.k)
            .h(b.h * self.k);
        if let Some(fs) = b.fs.filter(|&fs| fs != 0.0) {
            v = v.fs(Some(fs * self.k));
        }
        if let Some(sw) = b.sw.filter(|&sw| sw != 0.0) {
            v = v.sw(Some(sw * self.k));
        }
        v
    }
}

/// The smallest rectangle around boxes of one level, in their units, by its edges.
struct Span {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

/// A new box that would hold some boxes, and the change of units into it.
struct Around {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fit: Fit,
}

/// Which end of the pile boxes go to.
#[derive(Clone, Copy)]
pub(crate) enum Stack {
    /// Drawn last.
    Front,
    /// Drawn first.
    Back,
}

fn span(d: &Diagram, ns: &[BoxId]) -> Span {
    let nothing = Span {
        x0: f64::INFINITY,
        y0: f64::INFINITY,
        x1: f64::NEG_INFINITY,
        y1: f64::NEG_INFINITY,
    };
    ns.iter().fold(nothing, |span, &n| {
        let b = &d[n];
        Span {
            x0: span.x0.min(b.x),
            y0: span.y0.min(b.y),
            x1: span.x1.max(b.x + b.w),
            y1: span.y1.max(b.y + b.h),
        }
    })
}

/// The box that would hold all of these with a margin and room for a title, and the change of units into it.
fn around(d: &Diagram, ns: &[BoxId]) -> Around {
    let Span { x0, y0, x1, y1 } = span(d, ns);
    let m = (x1 - x0) * 0.08;
    let w = x1 - x0 + 2.0 * m;
    let k = UNIT / w;
    let top = m + w * 0.06;
    let (x, y) = (x0 - m, y0 - top);
    let fit = Fit {
        k,
        x: -x * k,
        y: -y * k,
    };
    Around {
        x,
        y,
        w,
        h: y1 - y0 + m + top,
        fit,
    }
}

/// The first box that all of these are in, when it is the same for all.
fn level(d: &Diagram, ns: &[BoxId]) -> Option<BoxId> {
    let p = d.up(*ns.first()?)?;
    ns.iter().all(|&n| d.up(n) == Some(p)).then_some(p)
}

impl Editor {
    /// From the units of box `a` to those of box `b`, keeping the place on screen.
    pub(crate) fn between(&self, a: BoxId, b: BoxId) -> Fit {
        let d = self.store.diagram();
        let p: Space = self.view.space(d, a);
        let q: Space = self.view.space(d, b);
        Fit {
            k: p.k / q.k,
            x: (p.x - q.x) / q.k,
            y: (p.y - q.y) / q.k,
        }
    }

    /// The selected boxes, without those inside another selected box.
    pub(crate) fn roots(&self) -> Vec<BoxId> {
        let d = self.store.diagram();
        let selected = self.store.selected();
        selected
            .iter()
            .copied()
            .filter(|&n| !selected.iter().any(|&m| m != n && d.inside(n, m)))
            .collect()
    }

    /// The deepest box that fills most of the window: "where you are".
    pub(crate) fn here(&self) -> BoxId {
        self.view.here(self.store.diagram())
    }

    pub(crate) fn remove(&mut self) {
        let d = self.store.diagram();
        if let Some(e) = self.store.selected_edge() {
            let op = Op::edel(d[e].id.clone());
            return self.change(vec![op], None);
        }
        let ns = self.roots();
        if ns.is_empty() {
            return;
        }
        let arrows = d.touching(&ns);
        let ops = arrows
            .iter()
            .map(|&e| Op::edel(d[e].id.clone()))
            .chain(ns.iter().map(|&n| Op::del(d[n].id.clone())))
            .collect();
        self.change(ops, None);
    }

    pub(crate) fn duplicate(&mut self) {
        let ns = self.roots();
        if ns.is_empty() {
            return;
        }
        let d = self.store.diagram();
        let loose = infinigram_scene::carried(&self.view, d, &ns);
        let (mut boxes, mut edges) = self.copies(&ns);
        for (e, copy) in &mut edges {
            if let Some(c) = loose.iter().find(|c| c.e == *e) {
                copy.via = Some(infinigram_scene::shifted(&c.via, 18.0, 18.0, c.k).into());
            }
        }
        let mut ops = Vec::new();
        for (n, tree) in ns.iter().zip(&mut boxes) {
            let Some(p) = d.up(*n) else { continue };
            let by = 18.0 / self.view.space(d, p).k;
            tree.x += by;
            tree.y += by;
            ops.push(Op::add(d[p].id.clone(), tree.clone()));
        }
        ops.extend(edges.into_iter().map(|(_, e)| Op::eadd(e)));
        let ids: Vec<_> = boxes.iter().map(|t| t.id.clone()).collect();
        self.change(ops, None);
        self.select_ids(ids.iter().map(|id| &**id));
    }

    pub(crate) fn group(&mut self) {
        let ns = self.roots();
        if ns.is_empty() {
            return;
        }
        let d = self.store.diagram();
        let Some(p) = level(d, &ns) else {
            return self.notice("Pick boxes that sit in the same box to wrap them together.");
        };
        if let [one] = ns[..]
            && !d.kids(one).is_empty()
            && kinds::is_frame(d[one].kind)
        {
            return self.ungroup(one);
        }
        let Around { x, y, w, h, fit } = around(d, &ns);
        let mut new = make::tree(Kind::Group, x, y, w, h);
        new.name = "New boundary".into();
        let id = new.id.clone();
        let mut ops = vec![Op::add(d[p].id.clone(), new)];
        ops.extend(
            ns.iter()
                .map(|&n| Op::mv(d[n].id.clone(), id.clone(), None, fit.scaled(&d[n]))),
        );
        self.change(ops, None);
        let Some(n) = self.store.diagram().find(&id) else {
            return;
        };
        self.select(&[n], None);
        self.rename(n);
    }

    fn ungroup(&mut self, n: BoxId) {
        let d = self.store.diagram();
        let Some(p) = d.up(n) else { return };
        let b = &d[n];
        let fit = Fit {
            k: b.w / UNIT,
            x: b.x,
            y: b.y,
        };
        let kids = d.kids(n).to_vec();
        let mut ops: Vec<Op> = d
            .edges()
            .iter()
            .filter(|&&e| d[e].from == b.id || d[e].to == b.id)
            .map(|&e| Op::edel(d[e].id.clone()))
            .collect();
        ops.extend(
            kids.iter()
                .map(|&k| Op::mv(d[k].id.clone(), d[p].id.clone(), None, fit.scaled(&d[k]))),
        );
        ops.push(Op::del(b.id.clone()));
        let ids: Vec<_> = kids.iter().map(|&k| d[k].id.clone()).collect();
        self.change(ops, None);
        self.select_ids(ids.iter().map(|id| &**id));
    }

    /// Puts the whole diagram into one box, so there is room to draw what surrounds it.
    pub(crate) fn level_above(&mut self) {
        let d = self.store.diagram();
        let root = d.root();
        let ns = d.kids(root).to_vec();
        if ns.is_empty() {
            return self.notice("Draw something first. Then a level can go above it.");
        }
        self.stop();
        let d = self.store.diagram();
        let Around { w, h, fit, .. } = around(d, &ns);
        let tall = d[root].interior_h();
        let k = (360.0 / w).min(tall * 0.5 / h);
        let mut new = make::tree(
            Kind::System,
            (UNIT - w * k) / 2.0,
            (tall - h * k) / 2.0,
            w * k,
            h * k,
        );
        new.name = d[root].name.clone();
        new.desc = d[root].desc.clone();
        let id = new.id.clone();
        let (middle_x, middle_y) = (new.x + new.w / 2.0, new.y + new.h / 2.0);
        let (new_w, new_h) = (new.w, new.h);
        let mut ops = vec![Op::add(d[root].id.clone(), new)];
        ops.extend(
            ns.iter()
                .map(|&n| Op::mv(d[n].id.clone(), id.clone(), None, fit.scaled(&d[n]))),
        );
        ops.push(Op::set(
            d[root].id.clone(),
            BoxPatch::new().name("Landscape").desc(""),
        ));
        self.change(ops, None);
        let d = self.store.diagram();
        let Some(n) = d.find(&id) else { return };
        self.select(&[n], None);
        // Start with the new box filling the window, then pull back to show the space around it.
        let d = self.store.diagram();
        let filling = (self.view.w / new_w).min(self.view.h / new_h);
        let k = if filling > 0.0 {
            filling
        } else {
            self.view.w / infinigram_scene::extent(d, root).w
        };
        self.view.cam = Camera {
            f: root,
            x: middle_x,
            y: middle_y,
            k,
        };
        self.view.rebase(d);
        self.takeoff(root);
    }

    /// Tidies the selected boxes, or everything on the level you are looking at.
    pub(crate) fn tidy(&mut self) {
        let d = self.store.diagram();
        let mut chosen = self.roots();
        chosen.retain(|&n| !kinds::is_leaf(d[n].kind));
        let some = chosen.len() > 1;
        let p = if some {
            d.up(chosen[0])
        } else {
            match self.store.selected() {
                &[n] if self.view.openness(d, n) > 0.5 => Some(n),
                _ => Some(self.here()),
            }
        };
        let Some(p) = p else { return };
        if some && chosen.iter().any(|&n| d.up(n) != Some(p)) {
            return self.notice("Pick boxes that sit in the same box to tidy them together.");
        }
        if !some {
            chosen = d.kids(p).to_vec();
            chosen.retain(|&n| !kinds::is_leaf(d[n].kind));
        }
        let ops = tidy::tidy_ops(d, p, &chosen, some);
        if ops.is_empty() {
            return self.notice(
                "There is nothing to tidy here. Zoom into a box with something in it first.",
            );
        }
        let lines = ops.iter().filter(|o| matches!(o, Op::Eset { .. })).count();
        let blocked = self.store.suggesting();
        self.change(ops, None);
        if lines > 0 && !blocked {
            let s = library::plural("line", lines);
            self.notice(format!(
                "Tidied. {lines} steered {s} went back to an automatic path. Undo restores everything."
            ));
        }
    }

    pub(crate) fn align(&mut self, how: Align) {
        let ns = self.roots();
        let d = self.store.diagram();
        if ns.len() < 2 || level(d, &ns).is_none() {
            return self.notice("Pick boxes that sit in the same box to line them up.");
        }
        let Span { x0, y0, x1, y1 } = span(d, &ns);
        let set = |n: BoxId, v| Op::set(d[n].id.clone(), v);
        let ops = if matches!(how, Align::Across | Align::Down) {
            let across = how == Align::Across;
            let (from, to) = if across { (x0, x1) } else { (y0, y1) };
            let pos = |n: BoxId| if across { d[n].x } else { d[n].y };
            let size = |n: BoxId| if across { d[n].w } else { d[n].h };
            let mut list = ns.clone();
            list.sort_by(|&a, &b| pos(a).total_cmp(&pos(b)));
            let gap =
                (to - from - ns.iter().map(|&n| size(n)).sum::<f64>()) / (ns.len() - 1) as f64;
            let mut at = from;
            list.into_iter()
                .map(|n| {
                    let v = if across {
                        BoxPatch::new().x(at)
                    } else {
                        BoxPatch::new().y(at)
                    };
                    at += size(n) + gap;
                    set(n, v)
                })
                .collect()
        } else {
            ns.iter()
                .map(|&n| {
                    let (b, v) = (&d[n], BoxPatch::new());
                    set(
                        n,
                        match how {
                            Align::Left => v.x(x0),
                            Align::Right => v.x(x1 - b.w),
                            Align::Center => v.x((x0 + x1 - b.w) / 2.0),
                            Align::Top => v.y(y0),
                            Align::Bottom => v.y(y1 - b.h),
                            _ => v.y((y0 + y1 - b.h) / 2.0),
                        },
                    )
                })
                .collect()
        };
        self.change(ops, None);
    }

    pub(crate) fn stack(&mut self, to: Stack) {
        let mut ns = self.roots();
        if matches!(to, Stack::Back) {
            ns.reverse();
        }
        let d = self.store.diagram();
        let ops = ns
            .iter()
            .filter_map(|&n| {
                let p = d.up(n)?;
                let i = match to {
                    Stack::Front => d.kids(p).len() - 1,
                    Stack::Back => 0,
                };
                Some(Op::mv(
                    d[n].id.clone(),
                    d[p].id.clone(),
                    Some(i),
                    BoxPatch::new(),
                ))
            })
            .collect();
        self.change(ops, None);
    }

    pub(crate) fn paint_with(&mut self, color: Option<Color>) {
        if self.store.selected_edge().is_some() {
            return self.set_arrow(None, EdgePatch::new().color(color));
        }
        let d = self.store.diagram();
        let ops = self
            .store
            .selected()
            .iter()
            .map(|&n| Op::set(d[n].id.clone(), BoxPatch::new().color(color)))
            .collect();
        self.change(ops, None);
    }

    /// Changes a field of the one selected box, as typed in the panel.
    pub(crate) fn set_selected(&mut self, field: &str, v: BoxPatch) {
        if let Some(n) = self.single_selected() {
            let tag = format!("{}{field}", self.store.diagram()[n].id);
            self.set_box(n, v, Some(&tag));
        }
    }

    /// Changes the selected arrow. With a tag, changes to it undo as one step.
    pub(crate) fn set_arrow(&mut self, tag: Option<&str>, v: EdgePatch) {
        let Some(e) = self.store.selected_edge() else {
            return;
        };
        let id = self.store.diagram()[e].id.clone();
        let tag = tag.map(|t| format!("{id}{t}"));
        self.change(vec![Op::eset(id, v)], tag.as_deref());
    }

    /// The ends of the selected arrow are set together, so that a file from version 0.1 becomes clear.
    pub(crate) fn set_ends(&mut self, tail: Option<End>, head: Option<End>) {
        let Some(e) = self.store.selected_edge() else {
            return;
        };
        let (was_tail, was_head) = links::ends_of(&self.store.diagram()[e]);
        self.set_arrow(
            None,
            EdgePatch::new()
                .tail(Some(tail.unwrap_or(was_tail)))
                .head(Some(head.unwrap_or(was_head)))
                .heads(None),
        );
    }

    pub(crate) fn swap_direction(&mut self) {
        let Some(e) = self.store.selected_edge() else {
            return;
        };
        let data: &EdgeData = &self.store.diagram()[e];
        let (tail, head) = links::ends_of(data);
        let via = data
            .via
            .as_deref()
            .map(|v| v.iter().rev().copied().collect::<Vec<Point>>().into());
        let v = EdgePatch::new()
            .from(data.to.clone())
            .to(data.from.clone())
            .tail(Some(tail))
            .head(Some(head))
            .heads(None)
            .via(via);
        self.set_arrow(None, v);
    }

    pub(crate) fn add_point(&mut self, i: usize, at: Point) {
        let Some(e) = self.store.selected_edge() else {
            return;
        };
        let d = self.store.diagram();
        let mut via = d[e]
            .via
            .as_deref()
            .map(<[Point]>::to_vec)
            .unwrap_or_default();
        via.insert(i.min(via.len()), at);
        let op = infinigram_scene::set_via(d, e, via);
        self.change(vec![op], None);
    }
}
