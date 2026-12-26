//! A suggestion: how it is worked out, and what comes of it.

use std::collections::HashMap;
use std::sync::Arc;

use super::refusal::{self, Refusal};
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
///
/// # Errors
///
/// When there are no changes, or one of them does not work. Then nothing is suggested.
pub fn propose(truth: &Diagram, edits: &[Edit], ids: &mut Vec<String>) -> Result<Proposal, String> {
    if edits.is_empty() {
        return Err(Refusal::NoChanges.to_string());
    }
    // A fresh copy, so that boxes are found in the order they are in.
    let arrows = truth
        .edges()
        .iter()
        .map(|&edit| truth[edit].data.clone())
        .collect();
    let diagram = Diagram::new(truth.tree(truth.root()), arrows, truth.assets().clone())
        .map_err(|edit| Refusal::NotCopied(edit).to_string())?;
    let mut work = Work {
        diagram,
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
        change: 0,
    };
    for (i, edit) in edits.iter().enumerate() {
        work.change = i;
        work.one(edit)
            .map_err(|why| refusal::refused(i, edit.action(), &why))?;
    }
    work.place_boxes().map_err(|why| why.to_string())?;
    let notes = work.route_lines(edits)?;

    // Deletions come last, and are left out of the diagram so that the person can see what would go.
    let diagram = &work.diagram;
    let top: Vec<BoxId> = work
        .gone
        .list
        .iter()
        .copied()
        .filter(|&n| {
            !diagram
                .up(n)
                .is_some_and(|up| diagram.ancestors(up).any(|q| work.gone.has.contains(&q)))
        })
        .collect();
    for edit in diagram.touching(&top) {
        work.gone_arrows.add(Arc::clone(&diagram[edit].id));
    }
    for a in work.gone_arrows.list {
        work.marks.set(Arc::clone(&a), Mark::Delete);
        work.ops.push(Op::edel(a));
    }
    for n in top {
        let id = Arc::clone(&work.diagram[n].id);
        work.marks.set(Arc::clone(&id), Mark::Delete);
        work.ops.push(Op::del(id));
    }
    Ok(Proposal {
        ops: work.ops,
        diagram: work.diagram,
        marks: work.marks,
        places: work.places.list,
        lines: work.lines,
        notes,
    })
}
