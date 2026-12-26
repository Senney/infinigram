//! Copy, cut and paste, in the formats of the TypeScript app: copying between the two works. Sizes on the clipboard
//! are screen pixels, so a paste looks the same size at any depth.

use std::collections::HashMap;
use std::sync::Arc;

use infinigram_core::model;
use infinigram_core::model::{Assets, BoxId, Clip, EdgeData, EdgeId, Id, Op, Tree};
use infinigram_draw::{Pt, pt};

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
        of.insert(Arc::clone(&tree.id), root);
        ids.insert(std::mem::replace(&mut tree.data.id, Arc::clone(&id)), id);
        left.extend(tree.kids.iter_mut());
    }
}

impl Editor {
    /// Copies of these boxes with new ids, and of the arrows between what is in them, each with the arrow it is of.
    pub(crate) fn copies(&self, nodes: &[BoxId]) -> (Vec<Tree>, Vec<(EdgeId, EdgeData)>) {
        let diagram = self.store.diagram();
        let mut ids = HashMap::new();
        let mut of = HashMap::new();
        let boxes: Vec<Tree> = nodes
            .iter()
            .enumerate()
            .map(|(i, &node)| {
                let mut tree = diagram.tree(node);
                renew(&mut tree, &mut ids, &mut of, i);
                tree
            })
            .collect();
        let edges = diagram
            .edges()
            .iter()
            .filter_map(|&edge| {
                let data: &EdgeData = &diagram[edge];
                let (from, to) = (ids.get(&data.from)?, ids.get(&data.to)?);
                let mut copy = data.clone();
                (copy.id, copy.from, copy.to) =
                    (model::uid().into(), Arc::clone(from), Arc::clone(to));
                Some((edge, copy))
            })
            .collect();
        (boxes, edges)
    }

    /// The selection as text for the clipboard. `None` with no box selected.
    pub fn clip_text(&self) -> Option<String> {
        let nodes = self.roots();
        if nodes.is_empty() {
            return None;
        }
        let diagram = self.store.diagram();
        let bounds = self.view.bounds_of(diagram, &nodes);
        let (middle_x, middle_y) = (bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
        let bent = self.view.carried(diagram, &nodes);
        let (mut boxes, edges) = self.copies(&nodes);
        let edges = edges
            .into_iter()
            .map(|(edge, mut copy)| {
                if bent.iter().any(|c| c.edge == edge) {
                    let via: Vec<Pt> = self
                        .view
                        .via_of(diagram, edge)
                        .into_iter()
                        .map(|p| pt(p.x - middle_x, p.y - middle_y))
                        .collect();
                    copy.via = Some(via.into());
                }
                copy
            })
            .collect();
        for (&node, tree) in nodes.iter().zip(&mut boxes) {
            let area = self.view.rect(diagram, node);
            let scale = self.view.space(diagram, diagram.up(node)?).scale;
            (tree.x, tree.y) = (area.x - middle_x, area.y - middle_y);
            (tree.w, tree.h) = (tree.w * scale, tree.h * scale);
            tree.font_size = tree.font_size.map(|v| if v == 0.0 { v } else { v * scale });
            tree.stroke_width = tree
                .stroke_width
                .map(|v| if v == 0.0 { v } else { v * scale });
        }
        let mut assets = Assets::default();
        let mut left: Vec<&Tree> = boxes.iter().rev().collect();
        while let Some(tree) = left.pop() {
            if let Some(img) = &tree.image
                && let Some(asset) = diagram.assets().get(img)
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
        let diagram = self.store.diagram();
        let at = self.pointer;
        let parent = self.view.room(diagram, at.x, at.y, |_| false);
        let space = self.view.space(diagram, parent);
        let parent = Arc::clone(&diagram[parent].id);
        // Line ends as they are inside the app, whatever the system's clipboard uses.
        let text = text.replace("\r\n", "\n");
        let node = self.text_box(
            start_of(&text),
            (at.x - space.x) / space.scale,
            (at.y - space.y) / space.scale,
            18.0 / space.scale,
        );
        let id = Arc::clone(&node.id);
        self.change(vec![Op::add(parent, node)], None);
        self.select_ids([&*id]);
    }

    fn paste_clip(&mut self, clip: Clip) {
        let diagram = self.store.diagram();
        let at = self.pointer;
        let parent = self.view.room(diagram, at.x, at.y, |_| false);
        let space = self.view.space(diagram, parent);
        let mut ids = HashMap::new();
        // Which of the copied boxes each one is in.
        let mut of = HashMap::new();
        let mut boxes = clip.boxes;
        for (i, tree) in boxes.iter_mut().enumerate() {
            renew(tree, &mut ids, &mut of, i);
            let scale = 1.0 / space.scale;
            (tree.x, tree.y) = (
                (at.x + tree.x - space.x) / space.scale,
                (at.y + tree.y - space.y) / space.scale,
            );
            (tree.w, tree.h) = (tree.w * scale, tree.h * scale);
            tree.font_size = tree.font_size.map(|v| if v == 0.0 { v } else { v * scale });
            tree.stroke_width = tree
                .stroke_width
                .map(|v| if v == 0.0 { v } else { v * scale });
        }
        let mut ops: Vec<Op> = clip
            .assets
            .iter()
            .filter(|(id, _)| diagram.assets().get(id).is_none())
            .map(|(id, asset)| Op::asset(id, Some(asset.clone())))
            .collect();
        let into = Arc::clone(&diagram[parent].id);
        let added: Vec<Id> = boxes.iter().map(|t| Arc::clone(&t.id)).collect();
        ops.extend(boxes.into_iter().map(|t| Op::add(Arc::clone(&into), t)));
        for mut edge in clip.edges {
            let (Some(from), Some(to)) = (ids.get(&edge.from), ids.get(&edge.to)) else {
                continue;
            };
            // Points between two copied boxes are screen pixels too. Those inside one are in its own units.
            if of.get(&edge.from) != of.get(&edge.to)
                && let Some(via) = &edge.via
            {
                let via: Vec<Pt> = via
                    .iter()
                    .map(|p| {
                        pt(
                            (at.x + p.x - space.x) / space.scale,
                            (at.y + p.y - space.y) / space.scale,
                        )
                    })
                    .collect();
                edge.via = Some(via.into());
            }
            (edge.from, edge.to, edge.id) = (Arc::clone(from), Arc::clone(to), model::uid().into());
            ops.push(Op::add_edge(edge));
        }
        self.change(ops, None);
        self.select_ids(added.iter().map(|id| &**id));
    }
}
