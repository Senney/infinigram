//! A suggestion: how it is worked out, and what comes of it.

use std::collections::HashMap;

use super::work::{Ordered, Work};
use super::{Edit, Mark, Marks};
use crate::model::{BoxId, Diagram, Id, Op};

/// A suggestion, worked out.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// What accepting it does.
    pub ops: Vec<Op>,
    /// The diagram as it would be, except that what would be deleted is still there, marked.
    pub diagram: Diagram,
    /// By the id of a box or an arrow.
    pub marks: Marks,
    /// Ids of boxes to look inside to see all the changes.
    pub places: Vec<Id>,
    /// One line for each change.
    pub lines: Vec<String>,
    /// Things worth knowing about the result, for the model.
    pub notes: Vec<String>,
}

/// Works out a suggestion on a copy of the diagram. `ids` keeps the ids of new boxes and arrows the same when a
/// suggestion is worked out again: they are taken from it in order, and more are added to it as needed.
pub fn propose(truth: &Diagram, edits: &[Edit], ids: &mut Vec<String>) -> Result<Proposal, String> {
    if edits.is_empty() {
        return Err("There are no changes in that.".to_owned());
    }
    // A fresh copy, so that boxes are found in the order they are in.
    let arrows = truth
        .edges()
        .iter()
        .map(|&e| truth[e].data.clone())
        .collect();
    let d = Diagram::new(truth.tree(truth.root()), arrows, truth.assets().clone())
        .map_err(|e| e.to_string())?;
    let mut work = Work {
        d,
        ops: Vec::new(),
        marks: Marks::default(),
        lines: Vec::new(),
        keys: HashMap::new(),
        gone: Ordered::new(),
        gone_arrows: Ordered::new(),
        loose: Vec::new(),
        tidied: Ordered::new(),
        places: Ordered::new(),
        paths: Vec::new(),
        ids,
        made: 0,
        at: 0,
    };
    for (i, e) in edits.iter().enumerate() {
        work.at = i;
        work.one(e).map_err(|why| refused(i, e.action(), &why))?;
    }
    work.place_boxes()?;
    let notes = work.route_lines(edits)?;

    // Deletions come last, and are left out of the diagram so that the person can see what would go.
    let d = &work.d;
    let top: Vec<BoxId> = work
        .gone
        .list
        .iter()
        .copied()
        .filter(|&n| {
            !d.up(n)
                .is_some_and(|up| d.ancestors(up).any(|q| work.gone.has.contains(&q)))
        })
        .collect();
    for e in d.touching(&top) {
        work.gone_arrows.add(d[e].id.clone());
    }
    for a in work.gone_arrows.list {
        work.marks.set(a.clone(), Mark::Delete);
        work.ops.push(Op::edel(a));
    }
    for n in top {
        let id = work.d[n].id.clone();
        work.marks.set(id.clone(), Mark::Delete);
        work.ops.push(Op::del(id));
    }
    Ok(Proposal {
        ops: work.ops,
        diagram: work.d,
        marks: work.marks,
        places: work.places.list,
        lines: work.lines,
        notes,
    })
}

pub(super) fn refused(i: usize, action: &str, why: &str) -> String {
    format!(
        "Change {} ({action}) does not work, so nothing was suggested. {why}",
        i + 1
    )
}
