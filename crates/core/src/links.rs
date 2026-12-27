//! Which way arrows run, seen from a box: into it, out of it, or both.

use std::collections::HashSet;
use std::hash::BuildHasher;

use crate::model::{BoxId, Diagram, EdgeData, EdgeId, End, Heads};

/// How an arrow runs, seen from a box or a set of boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Into them.
    In,
    /// Out of them.
    Out,
    /// Both ways.
    Both,
}

impl Way {
    /// `"in"`, `"out"` or `"both"`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
            Self::Both => "both",
        }
    }
}

/// What is drawn at each end of an arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ends {
    /// Where it starts.
    pub tail: End,
    /// Where it ends.
    pub head: End,
}

impl EdgeData {
    /// What is drawn at each end of an arrow, with what an arrow that does not say gets.
    #[must_use]
    pub fn ends(&self) -> Ends {
        let tail = self.tail.unwrap_or_else(|| {
            if self.heads == Some(Heads::Both) {
                End::Arrow
            } else {
                End::Nothing
            }
        });
        let head = self.head.unwrap_or_else(|| {
            if self.heads == Some(Heads::Neither) {
                End::Nothing
            } else {
                End::Arrow
            }
        });
        Ends { tail, head }
    }
}

fn points(end: End) -> bool {
    matches!(end, End::Arrow | End::Open | End::Triangle)
}

/// What the arrow shows is what counts, so one with only its tail pointing runs backwards.
fn flow(edge: &EdgeData) -> Way {
    let Ends { tail, head } = edge.ends();
    match (points(tail), points(head)) {
        (true, true) => Way::Both,
        (true, false) => Way::In,
        _ if tail == End::Nothing && head == End::Nothing => Way::Both,
        _ => Way::Out,
    }
}

fn way(diagram: &Diagram, edge: EdgeId, held: impl Fn(BoxId) -> bool) -> Option<Way> {
    // The innermost of the boxes that holds an end.
    let (a, b) = diagram.ends(edge)?;
    let a = diagram.ancestors(a).find(|&id| held(id));
    let b = diagram.ancestors(b).find(|&id| held(id));
    if a == b {
        return None; // it touches none of them, or stays inside one
    }
    if a.is_some() && b.is_some() {
        return Some(Way::Both);
    }
    // `flow` says how it runs seen from where it starts.
    Some(match (flow(&diagram[edge]), a.is_some()) {
        (Way::Both, _) => Way::Both,
        (Way::Out, true) | (Way::In, false) => Way::Out,
        _ => Way::In,
    })
}

/// How an arrow runs for these boxes and all that is in them. `None` when it does not cross into or out of any.
pub fn way_of<S: BuildHasher>(
    diagram: &Diagram,
    edge: EdgeId,
    boxes: &HashSet<BoxId, S>,
) -> Option<Way> {
    if boxes.is_empty() {
        return None;
    }
    way(diagram, edge, |id| boxes.contains(&id))
}

/// One arrow that runs into or out of a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// The arrow.
    pub edge: EdgeId,
    /// Which way it runs.
    pub way: Way,
    /// The box at the other end.
    pub other: BoxId,
    /// The end on this side: the box itself, or something in it.
    pub own: BoxId,
}

/// The arrows that run into or out of a box, those of everything inside it included.
pub fn links_of(diagram: &Diagram, id: BoxId) -> Vec<Link> {
    // Every arrow that leaves a box is drawn in the box around it, so there is no need to go through them all.
    let Some(parent) = diagram.up(id) else {
        return Vec::new();
    };
    diagram
        .edges_in(parent)
        .iter()
        .filter_map(|&edge| {
            let way = way(diagram, edge, |held_box| held_box == id)?;
            let (a, b) = diagram.ends(edge)?;
            let (own, other) = if diagram.inside(a, id) {
                (a, b)
            } else {
                (b, a)
            };
            Some(Link {
                edge,
                way,
                other,
                own,
            })
        })
        .collect()
}
