//! Copy, cut and paste, in the formats of the TypeScript app: copying between the two works. Sizes on the clipboard
//! are screen pixels, so a paste looks the same size at any depth.

use std::collections::HashMap;

use infinigram_core::model;
use infinigram_core::model::{Assets, BoxId, Clip, EdgeData, EdgeId, Id, Op, Tree};

use crate::{Editor, Effect};

/// How much of a long text becomes a text box, counted as the TypeScript app counts it.
const PASTED_TEXT: usize = 5000;

fn start_of(text: &str) -> &str {
    let mut units = 0;
    for (i, c) in text.char_indices() {
        units += c.len_utf16();
        if units > PASTED_TEXT {
            return &text[..i];
        }
    }
    text
}

/// Gives a box and all in it new ids, noting what they were.
fn renew(tree: &mut Tree, ids: &mut HashMap<Id, Id>, of: &mut HashMap<Id, usize>, root: usize) {
    // A list of what is left rather than recursion, so that depth has no limit.
    let mut left = vec![tree];
    while let Some(tree) = left.pop() {
        let id: Id = model::uid().into();
        of.insert(tree.id.clone(), root);
        ids.insert(std::mem::replace(&mut tree.data.id, id.clone()), id);
        left.extend(tree.kids.iter_mut());
    }
}

impl Editor {
    /// Copies of these boxes with new ids, and of the arrows between what is in them, each with the arrow it is of.
    pub(crate) fn copies(&self, ns: &[BoxId]) -> (Vec<Tree>, Vec<(EdgeId, EdgeData)>) {
        let d = self.store.diagram();
        let mut ids = HashMap::new();
        let mut of = HashMap::new();
        let boxes: Vec<Tree> = ns
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                let mut tree = d.tree(n);
                renew(&mut tree, &mut ids, &mut of, i);
                tree
            })
            .collect();
        let edges = d
            .edges()
            .iter()
            .filter_map(|&e| {
                let data: &EdgeData = &d[e];
                let (from, to) = (ids.get(&data.from)?, ids.get(&data.to)?);
                let mut copy = data.clone();
                (copy.id, copy.from, copy.to) = (model::uid().into(), from.clone(), to.clone());
                Some((e, copy))
            })
            .collect();
        (boxes, edges)
    }

    /// The selection as text for the clipboard. `None` with no box selected.
    pub fn clip_text(&self) -> Option<String> {
        let ns = self.roots();
        if ns.is_empty() {
            return None;
        }
        let d = self.store.diagram();
        let b = self.view.bounds_of(d, &ns);
        let (middle_x, middle_y) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
        let bent = infinigram_scene::carried(&self.view, d, &ns);
        let (mut boxes, edges) = self.copies(&ns);
        let edges = edges
            .into_iter()
            .map(|(e, mut copy)| {
                if bent.iter().any(|c| c.e == e) {
                    let via: Vec<[f64; 2]> = infinigram_scene::via_of(&self.view, d, e)
                        .into_iter()
                        .map(|p| [p.x - middle_x, p.y - middle_y])
                        .collect();
                    copy.via = Some(via.into());
                }
                copy
            })
            .collect();
        for (&n, tree) in ns.iter().zip(&mut boxes) {
            let r = self.view.rect(d, n);
            let k = self.view.space(d, d.up(n)?).k;
            (tree.x, tree.y) = (r.x - middle_x, r.y - middle_y);
            (tree.w, tree.h) = (tree.w * k, tree.h * k);
            tree.fs = tree.fs.map(|v| if v != 0.0 { v * k } else { v });
            tree.sw = tree.sw.map(|v| if v != 0.0 { v * k } else { v });
        }
        let mut assets = Assets::default();
        let mut left: Vec<&Tree> = boxes.iter().rev().collect();
        while let Some(tree) = left.pop() {
            if let Some(img) = &tree.img
                && let Some(asset) = d.assets().get(img)
            {
                assets.insert(img.clone(), asset.clone());
            }
            left.extend(tree.kids.iter().rev());
        }
        let clip = Clip {
            boxes,
            edges,
            assets,
        };
        Some(clip.to_json())
    }

    /// Asks the window to copy the selected boxes. False when there is nothing to copy.
    pub(crate) fn copy(&mut self) -> bool {
        let Some(text) = self.clip_text() else {
            return false;
        };
        self.effect(Effect::CopyText(text));
        true
    }

    /// Puts what was on the clipboard where the pointer is: boxes copied from this app or the TypeScript one, or
    /// other text as a new text box.
    pub fn paste_text(&mut self, text: &str) {
        if text.is_empty() || self.field.is_some() || self.dialog {
            return;
        }
        if text.starts_with("{\"zoomDiagramClip\"") {
            match Clip::from_json(text) {
                Ok(clip) => self.paste_clip(clip),
                Err(_) => self.notice("That copied content could not be pasted."),
            }
            return;
        }
        let d = self.store.diagram();
        let at = self.pointer;
        let p = self.view.room(d, at.x, at.y, |_| false);
        let s = self.view.space(d, p);
        let p = d[p].id.clone();
        // Line ends as they are inside the app, whatever the system's clipboard uses.
        let text = text.replace("\r\n", "\n");
        let n = self.text_box(
            start_of(&text),
            (at.x - s.x) / s.k,
            (at.y - s.y) / s.k,
            18.0 / s.k,
        );
        let id = n.id.clone();
        self.change(vec![Op::add(p, n)], None);
        self.select_ids([&*id]);
    }

    fn paste_clip(&mut self, clip: Clip) {
        let d = self.store.diagram();
        let at = self.pointer;
        let p = self.view.room(d, at.x, at.y, |_| false);
        let s = self.view.space(d, p);
        let mut ids = HashMap::new();
        // Which of the copied boxes each one is in.
        let mut of = HashMap::new();
        let mut boxes = clip.boxes;
        for (i, tree) in boxes.iter_mut().enumerate() {
            renew(tree, &mut ids, &mut of, i);
            let k = 1.0 / s.k;
            (tree.x, tree.y) = ((at.x + tree.x - s.x) / s.k, (at.y + tree.y - s.y) / s.k);
            (tree.w, tree.h) = (tree.w * k, tree.h * k);
            tree.fs = tree.fs.map(|v| if v != 0.0 { v * k } else { v });
            tree.sw = tree.sw.map(|v| if v != 0.0 { v * k } else { v });
        }
        let mut ops: Vec<Op> = clip
            .assets
            .iter()
            .filter(|(id, _)| d.assets().get(id).is_none())
            .map(|(id, asset)| Op::asset(id, Some(asset.clone())))
            .collect();
        let into = d[p].id.clone();
        let added: Vec<Id> = boxes.iter().map(|t| t.id.clone()).collect();
        ops.extend(boxes.into_iter().map(|t| Op::add(into.clone(), t)));
        for mut e in clip.edges {
            let (Some(from), Some(to)) = (ids.get(&e.from), ids.get(&e.to)) else {
                continue;
            };
            // Points between two copied boxes are screen pixels too. Those inside one are in its own units.
            if of.get(&e.from) != of.get(&e.to)
                && let Some(via) = &e.via
            {
                let via: Vec<[f64; 2]> = via
                    .iter()
                    .map(|&[a, b]| [(at.x + a - s.x) / s.k, (at.y + b - s.y) / s.k])
                    .collect();
                e.via = Some(via.into());
            }
            (e.from, e.to, e.id) = (from.clone(), to.clone(), model::uid().into());
            ops.push(Op::eadd(e));
        }
        self.change(ops, None);
        self.select_ids(added.iter().map(|id| &**id));
    }
}
