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

pub(super) struct Work<'a> {
    pub(super) d: Diagram,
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
    pub(super) ids: &'a mut Vec<String>,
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
            self.d.apply(list).map_err(Refusal::NotApplied)?;
        }
        Ok(())
    }

    pub(super) fn get(&self, reference: &str) -> Result<BoxId, Refusal> {
        let trimmed = ask::js_trim(reference);
        let key = trimmed.strip_prefix('#').unwrap_or(trimmed);
        let n = match self.keys.get(key) {
            Some(&n) => n,
            None => ask::locate(&self.d, reference).map_err(Refusal::Lookup)?,
        };
        if self.d.ancestors(n).any(|p| self.gone.has.contains(&p)) {
            return Err(Refusal::BeingDeleted(ask::tag(&self.d, n)));
        }
        Ok(n)
    }

    pub(super) fn home(&self, reference: &str) -> Result<BoxId, Refusal> {
        let p = self.get(reference)?;
        let n = &self.d[p];
        if kinds::is_leaf(n.kind) {
            return Err(Refusal::CannotHold {
                name: ask::tag(&self.d, p),
                type_label: ask::type_label(n).to_lowercase(),
            });
        }
        Ok(p)
    }

    pub(super) fn mark(&mut self, id: Id, m: Mark) {
        if self.marks.get(&id).is_none() {
            self.marks.set(id, m);
        }
    }

    pub(super) fn visit(&mut self, mut p: BoxId) {
        // New boxes are seen from the place they were added to.
        while self.marks.get(&self.d[p].id) == Some(Mark::Add) {
            let Some(up) = self.d.up(p) else { break };
            p = up;
        }
        self.places.add(self.d[p].id.clone());
    }

    pub(super) fn not_beside(&self, beside: String, p: BoxId) -> Refusal {
        Refusal::NotBeside {
            beside,
            home: ask::tag(&self.d, p),
        }
    }

    /// The box that `near` names, which has to be in `p`, and not be the box itself.
    pub(super) fn beside(
        &self,
        p: BoxId,
        n: Option<BoxId>,
        near: Option<&str>,
    ) -> Result<Option<BoxId>, Refusal> {
        let Some(near) = near.filter(|s| !s.is_empty()) else {
            return Ok(None);
        };
        let beside = self.get(near)?;
        if self.d.up(beside) != Some(p) || Some(beside) == n {
            return Err(self.not_beside(ask::tag(&self.d, beside), p));
        }
        Ok(Some(beside))
    }

    pub(super) fn settle(&mut self, p: BoxId, n: BoxId, beside: Option<BoxId>) {
        let at = match self.loose.iter().position(|loose| loose.home == p) {
            Some(at) => at,
            None => {
                self.loose.push(Loose {
                    home: p,
                    newcomers: Vec::new(),
                });
                self.loose.len() - 1
            }
        };
        let newcomers = &mut self.loose[at].newcomers;
        match newcomers.iter_mut().find(|newcomer| newcomer.id == n) {
            Some(found) => found.near = beside,
            None => newcomers.push(Newcomer {
                id: n,
                near: beside,
            }),
        }
    }

    /// How wide a new box should be, going by the ones around it.
    pub(super) fn width(&self, p: BoxId, kind: Kind, shape: Option<Shape>) -> f64 {
        if kinds::is_row(kind) {
            return 920.0;
        }
        let fresh: HashSet<BoxId> = self
            .loose
            .iter()
            .find(|loose| loose.home == p)
            .map(|loose| loose.newcomers.iter().map(|newcomer| newcomer.id).collect())
            .unwrap_or_default();
        let mut ws: Vec<f64> = self
            .d
            .kids(p)
            .iter()
            .filter(|&&k| {
                let n = &self.d[k];
                let solid = !kinds::is_leaf(n.kind) && n.kind != Kind::Group;
                !fresh.contains(&k)
                    && solid
                    && !kinds::is_row(n.kind)
                    && !shapes::shape_of(n.shape).bare
            })
            .map(|&k| self.d[k].w)
            .collect();
        ws.sort_by(f64::total_cmp);
        let w = ws.get(ws.len() / 2).copied().unwrap_or(240.0);
        let scale = kinds::kind_of(kind)
            .scale
            .or(shapes::shape_of(shape).scale)
            .unwrap_or(1.0);
        f64::min(w * scale, 600.0)
    }

    /// Rows keep their order from top to bottom, so a new one starts below the others, or below the one it goes next
    /// to. Gives where it goes.
    pub(super) fn row_in(&self, p: BoxId, near: Option<&str>) -> Result<Rect, Refusal> {
        let rows: Vec<BoxId> = self
            .d
            .kids(p)
            .iter()
            .copied()
            .filter(|&k| kinds::is_row(self.d[k].kind))
            .collect();
        let beside = match near.filter(|s| !s.is_empty()) {
            Some(near) => Some(self.get(near)?),
            None => None,
        };
        let mut hs: Vec<f64> = rows.iter().map(|&k| self.d[k].h).collect();
        hs.sort_by(f64::total_cmp);
        let h = hs.get(hs.len() / 2).copied().unwrap_or(72.0);
        let y = match beside {
            Some(b) => self.d[b].y + self.d[b].h / 2.0,
            None => rows
                .iter()
                .map(|&k| self.d[k].y + self.d[k].h)
                .reduce(f64::max)
                .unwrap_or(0.0),
        };
        Ok(rect(40.0, y, 920.0, h))
    }

    pub(super) fn ends(&self, a: EdgeId) -> Result<(BoxId, BoxId), Refusal> {
        self.d.ends(a).ok_or(Refusal::ArrowLostAnEnd)
    }
}
