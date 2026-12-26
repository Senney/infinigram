//! The editing commands. Each one is a single undo step.

use std::sync::Arc;

use infinigram_core::model::{
    BoxData, BoxId, BoxPatch, Color, Diagram, EdgeData, EdgePatch, End, Kind, Op, UNIT,
};
use infinigram_core::tidy::Scope;
use infinigram_core::{library, links, tidy};
use infinigram_draw::Pt;
use infinigram_scene::{Camera, Space};

use crate::{Align, Editor, make};

/// A change of units, keeping the place on screen.
pub(crate) struct Fit {
    pub scale: f64,
    /// Added to a place after scaling it.
    pub x: f64,
    pub y: f64,
}

impl Fit {
    pub(crate) fn x(&self, value: f64) -> f64 {
        self.x + value * self.scale
    }

    pub(crate) fn y(&self, value: f64) -> f64 {
        self.y + value * self.scale
    }

    /// A box's position and size in the new units.
    pub(crate) fn scaled(&self, data: &BoxData) -> BoxPatch {
        let mut patch = BoxPatch::new()
            .x(self.x(data.x))
            .y(self.y(data.y))
            .w(data.w * self.scale)
            .h(data.h * self.scale);
        if let Some(fs) = data.font_size.filter(|&fs| fs != 0.0) {
            patch = patch.font_size(Some(fs * self.scale));
        }
        if let Some(sw) = data.stroke_width.filter(|&sw| sw != 0.0) {
            patch = patch.stroke_width(Some(sw * self.scale));
        }
        patch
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

fn span(diagram: &Diagram, nodes: &[BoxId]) -> Span {
    let nothing = Span {
        x0: f64::INFINITY,
        y0: f64::INFINITY,
        x1: f64::NEG_INFINITY,
        y1: f64::NEG_INFINITY,
    };
    nodes.iter().fold(nothing, |span, &node| {
        let b = &diagram[node];
        Span {
            x0: span.x0.min(b.x),
            y0: span.y0.min(b.y),
            x1: span.x1.max(b.x + b.w),
            y1: span.y1.max(b.y + b.h),
        }
    })
}

/// The box that would hold all of these with a margin and room for a title, and the change of units into it.
fn around(diagram: &Diagram, nodes: &[BoxId]) -> Around {
    let Span { x0, y0, x1, y1 } = span(diagram, nodes);
    let margin = (x1 - x0) * 0.08;
    let w = x1 - x0 + 2.0 * margin;
    let scale = UNIT / w;
    let top = margin + w * 0.06;
    let (x, y) = (x0 - margin, y0 - top);
    let fit = Fit {
        scale,
        x: -x * scale,
        y: -y * scale,
    };
    Around {
        x,
        y,
        w,
        h: y1 - y0 + margin + top,
        fit,
    }
}

/// The first box that all of these are in, when it is the same for all.
fn level(diagram: &Diagram, nodes: &[BoxId]) -> Option<BoxId> {
    let parent = diagram.up(*nodes.first()?)?;
    nodes
        .iter()
        .all(|&n| diagram.up(n) == Some(parent))
        .then_some(parent)
}

impl Editor {
    /// From the units of box `a` to those of box `b`, keeping the place on screen.
    pub(crate) fn between(&self, from: BoxId, to: BoxId) -> Fit {
        let diagram = self.store.diagram();
        let source: Space = self.view.space(diagram, from);
        let target: Space = self.view.space(diagram, to);
        Fit {
            scale: source.scale / target.scale,
            x: (source.x - target.x) / target.scale,
            y: (source.y - target.y) / target.scale,
        }
    }

    /// The selected boxes, without those inside another selected box.
    pub(crate) fn roots(&self) -> Vec<BoxId> {
        let diagram = self.store.diagram();
        let selected = self.store.selected();
        selected
            .iter()
            .copied()
            .filter(|&node| {
                !selected
                    .iter()
                    .any(|&m| m != node && diagram.inside(node, m))
            })
            .collect()
    }

    /// The deepest box that fills most of the window: "where you are".
    pub(crate) fn here(&self) -> BoxId {
        self.view.here(self.store.diagram())
    }

    pub(crate) fn remove(&mut self) {
        let diagram = self.store.diagram();
        if let Some(edge) = self.store.selected_edge() {
            let op = Op::delete_edge(Arc::clone(&diagram[edge].id));
            return self.change(vec![op], None);
        }
        let nodes = self.roots();
        if nodes.is_empty() {
            return;
        }
        let arrows = diagram.touching(&nodes);
        let ops = arrows
            .iter()
            .map(|&edge| Op::delete_edge(Arc::clone(&diagram[edge].id)))
            .chain(
                nodes
                    .iter()
                    .map(|&node| Op::delete(Arc::clone(&diagram[node].id))),
            )
            .collect();
        self.change(ops, None);
    }

    pub(crate) fn duplicate(&mut self) {
        let nodes = self.roots();
        if nodes.is_empty() {
            return;
        }
        let diagram = self.store.diagram();
        let loose = self.view.carried(diagram, &nodes);
        let (mut boxes, mut edges) = self.copies(&nodes);
        for (edge, copy) in &mut edges {
            if let Some(c) = loose.iter().find(|c| c.edge == *edge) {
                copy.via = Some(infinigram_scene::shifted(&c.via, 18.0, 18.0, c.scale).into());
            }
        }
        let mut ops = Vec::new();
        for (node, tree) in nodes.iter().zip(&mut boxes) {
            let Some(parent) = diagram.up(*node) else {
                continue;
            };
            let by = 18.0 / self.view.space(diagram, parent).scale;
            tree.x += by;
            tree.y += by;
            ops.push(Op::add(Arc::clone(&diagram[parent].id), tree.clone()));
        }
        ops.extend(edges.into_iter().map(|(_, edge)| Op::add_edge(edge)));
        let ids: Vec<_> = boxes.iter().map(|t| Arc::clone(&t.id)).collect();
        self.change(ops, None);
        self.select_ids(ids.iter().map(|id| &**id));
    }

    pub(crate) fn group(&mut self) {
        let nodes = self.roots();
        if nodes.is_empty() {
            return;
        }
        let diagram = self.store.diagram();
        let Some(parent) = level(diagram, &nodes) else {
            return self.notice("Pick boxes that sit in the same box to wrap them together.");
        };
        if let [one] = nodes[..]
            && !diagram.kids(one).is_empty()
            && diagram[one].kind.is_frame()
        {
            return self.ungroup(one);
        }
        let Around { x, y, w, h, fit } = around(diagram, &nodes);
        let mut new = make::tree(Kind::Group, x, y, w, h);
        new.name = "New boundary".into();
        let id = Arc::clone(&new.id);
        let mut ops = vec![Op::add(Arc::clone(&diagram[parent].id), new)];
        ops.extend(nodes.iter().map(|&node| {
            Op::move_into(
                Arc::clone(&diagram[node].id),
                Arc::clone(&id),
                None,
                fit.scaled(&diagram[node]),
            )
        }));
        self.change(ops, None);
        let Some(node) = self.store.diagram().find(&id) else {
            return;
        };
        self.select(&[node], None);
        self.rename(node);
    }

    fn ungroup(&mut self, node: BoxId) {
        let diagram = self.store.diagram();
        let Some(parent) = diagram.up(node) else {
            return;
        };
        let data = &diagram[node];
        let fit = Fit {
            scale: data.w / UNIT,
            x: data.x,
            y: data.y,
        };
        let kids = diagram.kids(node).to_vec();
        let mut ops: Vec<Op> = diagram
            .edges()
            .iter()
            .filter(|&&edge| diagram[edge].from == data.id || diagram[edge].to == data.id)
            .map(|&edge| Op::delete_edge(Arc::clone(&diagram[edge].id)))
            .collect();
        ops.extend(kids.iter().map(|&k| {
            Op::move_into(
                Arc::clone(&diagram[k].id),
                Arc::clone(&diagram[parent].id),
                None,
                fit.scaled(&diagram[k]),
            )
        }));
        ops.push(Op::delete(Arc::clone(&data.id)));
        let ids: Vec<_> = kids.iter().map(|&k| Arc::clone(&diagram[k].id)).collect();
        self.change(ops, None);
        self.select_ids(ids.iter().map(|id| &**id));
    }

    /// Puts the whole diagram into one box, so there is room to draw what surrounds it.
    pub(crate) fn level_above(&mut self) {
        let diagram = self.store.diagram();
        let root = diagram.root();
        let nodes = diagram.kids(root).to_vec();
        if nodes.is_empty() {
            return self.notice("Draw something first. Then a level can go above it.");
        }
        self.stop();
        let diagram = self.store.diagram();
        let Around { w, h, fit, .. } = around(diagram, &nodes);
        let tall = diagram[root].interior_h();
        let scale = (360.0 / w).min(tall * 0.5 / h);
        let mut new = make::tree(
            Kind::System,
            (UNIT - w * scale) / 2.0,
            (tall - h * scale) / 2.0,
            w * scale,
            h * scale,
        );
        new.name.clone_from(&diagram[root].name);
        new.description.clone_from(&diagram[root].description);
        let id = Arc::clone(&new.id);
        let (middle_x, middle_y) = (new.x + new.w / 2.0, new.y + new.h / 2.0);
        let (new_w, new_h) = (new.w, new.h);
        let mut ops = vec![Op::add(Arc::clone(&diagram[root].id), new)];
        ops.extend(nodes.iter().map(|&node| {
            Op::move_into(
                Arc::clone(&diagram[node].id),
                Arc::clone(&id),
                None,
                fit.scaled(&diagram[node]),
            )
        }));
        ops.push(Op::set(
            Arc::clone(&diagram[root].id),
            BoxPatch::new().name("Landscape").description(""),
        ));
        self.change(ops, None);
        let diagram = self.store.diagram();
        let Some(node) = diagram.find(&id) else {
            return;
        };
        self.select(&[node], None);
        // Start with the new box filling the window, then pull back to show the space around it.
        let diagram = self.store.diagram();
        let filling = (self.view.w / new_w).min(self.view.h / new_h);
        let scale = if filling > 0.0 {
            filling
        } else {
            self.view.w / infinigram_scene::extent(diagram, root).w
        };
        self.view.camera = Camera {
            box_id: root,
            x: middle_x,
            y: middle_y,
            scale,
        };
        self.view.rebase(diagram);
        self.takeoff(root);
    }

    /// Tidies the selected boxes, or everything on the level you are looking at.
    pub(crate) fn tidy(&mut self) {
        let diagram = self.store.diagram();
        let mut chosen = self.roots();
        chosen.retain(|&node| !diagram[node].kind.is_leaf());
        let some = chosen.len() > 1;
        let parent = if some {
            diagram.up(chosen[0])
        } else {
            match self.store.selected() {
                &[node] if self.view.openness(diagram, node) > 0.5 => Some(node),
                _ => Some(self.here()),
            }
        };
        let Some(parent) = parent else { return };
        if some && chosen.iter().any(|&node| diagram.up(node) != Some(parent)) {
            return self.notice("Pick boxes that sit in the same box to tidy them together.");
        }
        if !some {
            chosen = diagram.kids(parent).to_vec();
            chosen.retain(|&node| !diagram[node].kind.is_leaf());
        }
        let ops = tidy::tidy_ops(
            diagram,
            parent,
            &chosen,
            if some { Scope::Selection } else { Scope::Level },
        );
        if ops.is_empty() {
            return self.notice(
                "There is nothing to tidy here. Zoom into a box with something in it first.",
            );
        }
        let lines = ops
            .iter()
            .filter(|o| matches!(o, Op::SetEdge { .. }))
            .count();
        let blocked = self.store.suggesting();
        self.change(ops, None);
        if lines > 0 && !blocked {
            let word = library::plural("line", lines);
            self.notice(format!(
                "Tidied. {lines} steered {word} went back to an automatic path. Undo restores everything."
            ));
        }
    }

    pub(crate) fn align(&mut self, how: Align) {
        let nodes = self.roots();
        let diagram = self.store.diagram();
        if nodes.len() < 2 || level(diagram, &nodes).is_none() {
            return self.notice("Pick boxes that sit in the same box to line them up.");
        }
        let Span { x0, y0, x1, y1 } = span(diagram, &nodes);
        let set = |node: BoxId, patch| Op::set(Arc::clone(&diagram[node].id), patch);
        let ops = if matches!(how, Align::Across | Align::Down) {
            let across = how == Align::Across;
            let (from, to) = if across { (x0, x1) } else { (y0, y1) };
            let pos = |node: BoxId| {
                if across {
                    diagram[node].x
                } else {
                    diagram[node].y
                }
            };
            let size = |node: BoxId| {
                if across {
                    diagram[node].w
                } else {
                    diagram[node].h
                }
            };
            let mut list = nodes.clone();
            list.sort_by(|&a, &b| pos(a).total_cmp(&pos(b)));
            let gap = (to - from - nodes.iter().map(|&node| size(node)).sum::<f64>())
                / (nodes.len() - 1) as f64;
            let mut at = from;
            list.into_iter()
                .map(|node| {
                    let patch = if across {
                        BoxPatch::new().x(at)
                    } else {
                        BoxPatch::new().y(at)
                    };
                    at += size(node) + gap;
                    set(node, patch)
                })
                .collect()
        } else {
            nodes
                .iter()
                .map(|&node| {
                    let (data, patch) = (&diagram[node], BoxPatch::new());
                    set(
                        node,
                        match how {
                            Align::Left => patch.x(x0),
                            Align::Right => patch.x(x1 - data.w),
                            Align::Center => patch.x((x0 + x1 - data.w) / 2.0),
                            Align::Top => patch.y(y0),
                            Align::Bottom => patch.y(y1 - data.h),
                            _ => patch.y((y0 + y1 - data.h) / 2.0),
                        },
                    )
                })
                .collect()
        };
        self.change(ops, None);
    }

    pub(crate) fn stack(&mut self, to: Stack) {
        let mut nodes = self.roots();
        if matches!(to, Stack::Back) {
            nodes.reverse();
        }
        let diagram = self.store.diagram();
        let ops = nodes
            .iter()
            .filter_map(|&node| {
                let parent = diagram.up(node)?;
                let i = match to {
                    Stack::Front => diagram.kids(parent).len() - 1,
                    Stack::Back => 0,
                };
                Some(Op::move_into(
                    Arc::clone(&diagram[node].id),
                    Arc::clone(&diagram[parent].id),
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
        let diagram = self.store.diagram();
        let ops = self
            .store
            .selected()
            .iter()
            .map(|&node| Op::set(Arc::clone(&diagram[node].id), BoxPatch::new().color(color)))
            .collect();
        self.change(ops, None);
    }

    /// Changes a field of the one selected box, as typed in the panel.
    pub(crate) fn set_selected(&mut self, field: &str, patch: BoxPatch) {
        if let Some(node) = self.single_selected() {
            let tag = format!("{}{field}", self.store.diagram()[node].id);
            self.set_box(node, patch, Some(&tag));
        }
    }

    /// Changes the selected arrow. With a tag, changes to it undo as one step.
    pub(crate) fn set_arrow(&mut self, tag: Option<&str>, patch: EdgePatch) {
        let Some(edge) = self.store.selected_edge() else {
            return;
        };
        let id = Arc::clone(&self.store.diagram()[edge].id);
        let tag = tag.map(|t| format!("{id}{t}"));
        self.change(vec![Op::set_edge(id, patch)], tag.as_deref());
    }

    /// The ends of the selected arrow are set together, so that a file from version 0.1 becomes clear.
    pub(crate) fn set_ends(&mut self, tail: Option<End>, head: Option<End>) {
        let Some(edge) = self.store.selected_edge() else {
            return;
        };
        let links::Ends {
            tail: was_tail,
            head: was_head,
        } = (self.store.diagram()[edge]).ends();
        self.set_arrow(
            None,
            EdgePatch::new()
                .tail(Some(tail.unwrap_or(was_tail)))
                .head(Some(head.unwrap_or(was_head)))
                .heads(None),
        );
    }

    pub(crate) fn swap_direction(&mut self) {
        let Some(edge) = self.store.selected_edge() else {
            return;
        };
        let data: &EdgeData = &self.store.diagram()[edge];
        let links::Ends { tail, head } = data.ends();
        let via = data
            .via
            .as_deref()
            .map(|patch| patch.iter().rev().copied().collect::<Vec<Pt>>().into());
        let patch = EdgePatch::new()
            .from(Arc::clone(&data.to))
            .to(Arc::clone(&data.from))
            .tail(Some(tail))
            .head(Some(head))
            .heads(None)
            .via(via);
        self.set_arrow(None, patch);
    }

    pub(crate) fn add_point(&mut self, index: usize, at: Pt) {
        let Some(edge) = self.store.selected_edge() else {
            return;
        };
        let diagram = self.store.diagram();
        let mut via = diagram[edge].via.as_deref().map_or_default(<[Pt]>::to_vec);
        via.insert(index.min(via.len()), at);
        let op = infinigram_scene::set_via(diagram, edge, via);
        self.change(vec![op], None);
    }
}
