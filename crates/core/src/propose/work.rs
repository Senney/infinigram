//! The diagram that changes are tried on, and what has been noted about them.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use super::refusal::Refusal;
use super::{Mark, Marks, Stop};
use crate::model::{BoxId, Diagram, EdgeId, Id, Kind, Op, Shape};
use crate::{ask, kinds, model, shapes};
use infinigram_draw::{Rect, rect};

/// A set that keeps the order things were added in.
pub(super) struct Ordered<T> {
    pub(super) list: Vec<T>,
    pub(super) has: HashSet<T>,
}

impl<T: Clone + Eq + Hash> Ordered<T> {
    pub(super) fn new() -> Self {
        Ordered {
            list: Vec::new(),
            has: HashSet::new(),
        }
    }

    pub(super) fn add(&mut self, v: T) {
        if self.has.insert(v.clone()) {
            self.list.push(v);
        }
    }
}

/// The way an arrow was asked to take, kept until every box has its place.
pub(super) struct PendingPath {
    /// The id of the arrow.
    pub(super) edge: Id,
    pub(super) stops: Vec<Stop>,
    /// Which change asked for it, counting from 0.
    pub(super) change: usize,
}

/// A box that needs a position.
pub(super) struct Newcomer {
    pub(super) id: BoxId,
    /// The box it should be next to.
    pub(super) near: Option<BoxId>,
}

/// The boxes in one box that need a position.
pub(super) struct Loose {
    pub(super) home: BoxId,
    pub(super) newcomers: Vec<Newcomer>,
}

pub(super) struct Work<'ids> {
    pub(super) diagram: Diagram,
    pub(super) ops: Vec<Op>,
    pub(super) marks: Marks,
    pub(super) lines: Vec<String>,
    pub(super) keys: HashMap<String, BoxId>,
    pub(super) gone: Ordered<BoxId>,
    pub(super) gone_arrows: Ordered<Id>,
    /// Boxes that need a position, by the box they are in.
    pub(super) loose: Vec<Loose>,
    pub(super) tidied: Ordered<BoxId>,
    pub(super) places: Ordered<Id>,
    /// Paths wait until every box has its place.
    pub(super) paths: Vec<PendingPath>,
    pub(super) ids: &'ids mut Vec<String>,
    pub(super) made: usize,
    /// The change being worked on.
    pub(super) change: usize,
}

impl Work<'_> {
    pub(super) fn id(&mut self) -> String {
        if self.made == self.ids.len() {
            self.ids.push(model::uid());
        }
        self.made += 1;
        self.ids[self.made - 1].clone()
    }

    pub(super) fn run(&mut self, list: Vec<Op>) -> Result<(), Refusal> {
        if !list.is_empty() {
            self.ops.extend(list.iter().cloned());
            self.diagram.apply(list).map_err(Refusal::NotApplied)?;
        }
        Ok(())
    }

    pub(super) fn get(&self, reference: &str) -> Result<BoxId, Refusal> {
        let trimmed = ask::js_trim(reference);
        let key = trimmed.strip_prefix('#').unwrap_or(trimmed);
        let node = match self.keys.get(key) {
            Some(&node) => node,
            None => ask::locate(&self.diagram, reference).map_err(Refusal::Lookup)?,
        };
        if self
            .diagram
            .ancestors(node)
            .any(|p| self.gone.has.contains(&p))
        {
            return Err(Refusal::BeingDeleted(ask::tag(&self.diagram, node)));
        }
        Ok(node)
    }

    pub(super) fn home(&self, reference: &str) -> Result<BoxId, Refusal> {
        let home = self.get(reference)?;
        let node = &self.diagram[home];
        if kinds::is_leaf(node.kind) {
            return Err(Refusal::CannotHold {
                name: ask::tag(&self.diagram, home),
                type_label: ask::type_label(node).to_lowercase(),
            });
        }
        Ok(home)
    }

    pub(super) fn mark(&mut self, id: Id, mark: Mark) {
        if self.marks.get(&id).is_none() {
            self.marks.set(id, mark);
        }
    }

    pub(super) fn visit(&mut self, mut seen: BoxId) {
        // New boxes are seen from the place they were added to.
        while self.marks.get(&self.diagram[seen].id) == Some(Mark::Add) {
            let Some(up) = self.diagram.up(seen) else {
                break;
            };
            seen = up;
        }
        self.places.add(self.diagram[seen].id.clone());
    }

    pub(super) fn not_beside(&self, beside: String, home: BoxId) -> Refusal {
        Refusal::NotBeside {
            beside,
            home: ask::tag(&self.diagram, home),
        }
    }

    /// The box that `near` names, which has to be in `p`, and not be the box itself.
    pub(super) fn beside(
        &self,
        home: BoxId,
        node: Option<BoxId>,
        near: Option<&str>,
    ) -> Result<Option<BoxId>, Refusal> {
        let Some(near) = near.filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let beside = self.get(near)?;
        if self.diagram.up(beside) != Some(home) || Some(beside) == node {
            return Err(self.not_beside(ask::tag(&self.diagram, beside), home));
        }
        Ok(Some(beside))
    }

    pub(super) fn settle(&mut self, home: BoxId, node: BoxId, beside: Option<BoxId>) {
        let at = match self.loose.iter().position(|loose| loose.home == home) {
            Some(at) => at,
            None => {
                self.loose.push(Loose {
                    home,
                    newcomers: Vec::new(),
                });
                self.loose.len() - 1
            }
        };
        let newcomers = &mut self.loose[at].newcomers;
        match newcomers.iter_mut().find(|newcomer| newcomer.id == node) {
            Some(found) => found.near = beside,
            None => newcomers.push(Newcomer {
                id: node,
                near: beside,
            }),
        }
    }

    /// How wide a new box should be, going by the ones around it.
    pub(super) fn width(&self, home: BoxId, kind: Kind, shape: Option<Shape>) -> f64 {
        if kinds::is_row(kind) {
            return 920.0;
        }
        let fresh: HashSet<BoxId> = self
            .loose
            .iter()
            .find(|loose| loose.home == home)
            .map(|loose| loose.newcomers.iter().map(|newcomer| newcomer.id).collect())
            .unwrap_or_default();
        let mut widths: Vec<f64> = self
            .diagram
            .kids(home)
            .iter()
            .filter(|&&k| {
                let other = &self.diagram[k];
                let solid = !kinds::is_leaf(other.kind) && other.kind != Kind::Group;
                !fresh.contains(&k)
                    && solid
                    && !kinds::is_row(other.kind)
                    && !shapes::shape_of(other.shape).bare
            })
            .map(|&k| self.diagram[k].w)
            .collect();
        widths.sort_by(f64::total_cmp);
        let w = widths.get(widths.len() / 2).copied().unwrap_or(240.0);
        let scale = kinds::kind_of(kind)
            .scale
            .or(shapes::shape_of(shape).scale)
            .unwrap_or(1.0);
        f64::min(w * scale, 600.0)
    }

    /// Rows keep their order from top to bottom, so a new one starts below the others, or below the one it goes next
    /// to. Gives where it goes.
    pub(super) fn row_in(&self, home: BoxId, near: Option<&str>) -> Result<Rect, Refusal> {
        let rows: Vec<BoxId> = self
            .diagram
            .kids(home)
            .iter()
            .copied()
            .filter(|&k| kinds::is_row(self.diagram[k].kind))
            .collect();
        let beside = match near.filter(|s| !s.is_empty()) {
            Some(near) => Some(self.get(near)?),
            None => None,
        };
        let mut heights: Vec<f64> = rows.iter().map(|&k| self.diagram[k].h).collect();
        heights.sort_by(f64::total_cmp);
        let h = heights.get(heights.len() / 2).copied().unwrap_or(72.0);
        let y = match beside {
            Some(other) => self.diagram[other].y + self.diagram[other].h / 2.0,
            None => rows
                .iter()
                .map(|&k| self.diagram[k].y + self.diagram[k].h)
                .reduce(f64::max)
                .unwrap_or(0.0),
        };
        Ok(rect(40.0, y, 920.0, h))
    }

    pub(super) fn ends(&self, arrow: EdgeId) -> Result<(BoxId, BoxId), Refusal> {
        self.diagram.ends(arrow).ok_or(Refusal::ArrowLostAnEnd)
    }
}
