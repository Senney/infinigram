//! Which way arrows run, seen from a box: into it, out of it, or both.

use std::collections::HashSet;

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
    pub fn as_str(self) -> &'static str {
        match self {
            Way::In => "in",
            Way::Out => "out",
            Way::Both => "both",
        }
    }
}

/// What is drawn at each end of an arrow, `(tail, head)`.
pub fn ends_of(e: &EdgeData) -> (End, End) {
    let tail = e.tail.unwrap_or(if e.heads == Some(Heads::Both) {
        End::Arrow
    } else {
        End::Nothing
    });
    let head = e.head.unwrap_or(if e.heads == Some(Heads::Neither) {
        End::Nothing
    } else {
        End::Arrow
    });
    (tail, head)
}

fn points(end: End) -> bool {
    matches!(end, End::Arrow | End::Open | End::Triangle)
}

/// What the arrow shows is what counts, so one with only its tail pointing runs backwards.
fn flow(e: &EdgeData) -> Way {
    let (tail, head) = ends_of(e);
    match (points(tail), points(head)) {
        (true, true) => Way::Both,
        (true, false) => Way::In,
        _ if tail == End::Nothing && head == End::Nothing => Way::Both,
        _ => Way::Out,
    }
}

fn way(d: &Diagram, e: EdgeId, held: impl Fn(BoxId) -> bool) -> Option<Way> {
    // The innermost of the boxes that holds an end.
    let (a, b) = d.ends(e)?;
    let a = d.ancestors(a).find(|&n| held(n));
    let b = d.ancestors(b).find(|&n| held(n));
    if a == b {
        return None; // it touches none of them, or stays inside one
    }
    if a.is_some() && b.is_some() {
        return Some(Way::Both);
    }
    // `flow` says how it runs seen from where it starts.
    Some(match (flow(&d[e]), a.is_some()) {
        (Way::Both, _) => Way::Both,
        (Way::Out, true) | (Way::In, false) => Way::Out,
        _ => Way::In,
    })
}

/// How an arrow runs for these boxes and all that is in them. `None` when it does not cross into or out of any.
pub fn way_of(d: &Diagram, e: EdgeId, boxes: &HashSet<BoxId>) -> Option<Way> {
    if boxes.is_empty() {
        return None;
    }
    way(d, e, |n| boxes.contains(&n))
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
pub fn links_of(d: &Diagram, n: BoxId) -> Vec<Link> {
    // Every arrow that leaves a box is drawn in the box around it, so there is no need to go through them all.
    let Some(parent) = d.up(n) else {
        return Vec::new();
    };
    d.edges_in(parent)
        .iter()
        .filter_map(|&edge| {
            let way = way(d, edge, |q| q == n)?;
            let (a, b) = d.ends(edge)?;
            let (own, other) = if d.inside(a, n) { (a, b) } else { (b, a) };
            Some(Link {
                edge,
                way,
                other,
                own,
            })
        })
        .collect()
}
