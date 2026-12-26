//! The diagram: boxes and arrows in lists, looked up by small numbers or by their text ids.

use std::collections::HashSet;
use std::ops::{Deref, Index};
use std::sync::{Arc, OnceLock};

use foldhash::{HashMap, HashMapExt};
use infinigram_draw::{Pt, pt};

use super::UNIT;
use super::arena::{Arena, Handle};
use super::codes::{BoxCode, EdgeCode};
use super::data::{Assets, BoxData, EdgeData, Id, Kind, Tree};
use super::op::{LoadError, Op, OpError};
use super::patch::{BoxPatch, EdgeField, EdgePatch};

/// The number of a box. It stays the same through undo and redo, and a number kept after its box was deleted
/// finds nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoxId(Handle);

/// The number of an arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeId(Handle);

impl BoxId {
    /// The end of an arrow whose box is not there.
    const NONE: Self = Self(Handle {
        index: u32::MAX,
        generation: 0,
    });
}

/// A box in a diagram. Its fields can be read straight from it.
#[derive(Clone, Debug)]
pub struct Node {
    pub(crate) data: BoxData,
    pub(crate) parent: Option<BoxId>,
    pub(crate) kids: Vec<BoxId>,
    /// Goes up with every box added.
    age: u64,
}

impl Node {
    /// The box that holds this one. `None` for the outermost.
    #[must_use]
    pub fn parent(&self) -> Option<BoxId> {
        self.parent
    }

    /// The boxes in this one, bottom one first.
    #[must_use]
    pub fn kids(&self) -> &[BoxId] {
        &self.kids
    }
}

impl Deref for Node {
    type Target = BoxData;
    fn deref(&self) -> &BoxData {
        &self.data
    }
}

/// An arrow in a diagram. Its fields can be read straight from it.
#[derive(Clone, Debug)]
pub struct Edge {
    pub(crate) data: EdgeData,
    start: BoxId,
    end: BoxId,
    /// Sorts arrows the way the list has them, with room to put one between two others.
    rank: u64,
}

impl Edge {
    fn dangling(&self) -> bool {
        self.start == BoxId::NONE || self.end == BoxId::NONE
    }
}

impl Deref for Edge {
    type Target = EdgeData;
    fn deref(&self) -> &EdgeData {
        &self.data
    }
}

const GAP: u64 = 1 << 32;

/// For each box, the arrows drawn in it, in list order.
type EdgeIndex = HashMap<BoxId, Vec<EdgeId>>;

/// A diagram. Every change goes through `apply`, apart from the setters for dragging.
#[derive(Clone, Debug)]
pub struct Diagram {
    boxes: Arena<Node>,
    /// Shared by copies until one of them adds or removes something, as the arrows' ids and `index` are.
    ids: Arc<HashMap<Id, BoxId>>,
    root: BoxId,
    edges: Arena<Edge>,
    edge_order: Vec<EdgeId>,
    edge_ids: Arc<HashMap<Id, EdgeId>>,
    assets: Assets,
    rev: u64,
    age: u64,
    /// Arrows with an end that is not there, which can happen between a deletion and the removal of its arrows.
    dangling: usize,
    index: OnceLock<Arc<EdgeIndex>>,
}

/// Goes from a box to the outermost one.
#[derive(Debug)]
pub struct Ancestors<'diagram> {
    of: &'diagram Diagram,
    next: Option<BoxId>,
}

impl Iterator for Ancestors<'_> {
    type Item = BoxId;

    fn next(&mut self) -> Option<BoxId> {
        let box_id = self.next?;
        self.next = self.of.up(box_id);
        Some(box_id)
    }
}

/// A box and all that is in it, each box before those in it.
#[derive(Debug)]
pub struct Walk<'diagram> {
    of: &'diagram Diagram,
    stack: Vec<BoxId>,
}

impl Iterator for Walk<'_> {
    type Item = BoxId;

    fn next(&mut self) -> Option<BoxId> {
        let box_id = self.stack.pop()?;
        if let Some(node) = self.of.get(box_id) {
            self.stack.extend(node.kids.iter().rev());
        }
        Some(box_id)
    }
}

impl Index<BoxId> for Diagram {
    type Output = Node;
    /// Panics when the box is gone.
    fn index(&self, box_id: BoxId) -> &Node {
        self.get(box_id).expect("a box that is in the diagram")
    }
}

impl Index<EdgeId> for Diagram {
    type Output = Edge;
    /// Panics when the arrow is gone.
    fn index(&self, edge_id: EdgeId) -> &Edge {
        self.edge(edge_id).expect("an arrow that is in the diagram")
    }
}

/// Builds a tree from its boxes, listed each before those in it. `open` gives a box and how many are directly in it.
fn gather(all: Vec<BoxId>, mut open: impl FnMut(BoxId) -> (BoxData, usize)) -> Tree {
    // From the last: what is in a box is then ready before the box, with its first on top.
    let mut done: Vec<Tree> = Vec::new();
    for box_id in all.into_iter().rev() {
        let (data, count) = open(box_id);
        let kids = done
            .split_off(done.len() - count)
            .into_iter()
            .rev()
            .collect();
        done.push(Tree { data, kids });
    }
    done.pop().expect("a tree has at least its own box")
}

/// Puts a diagram together from boxes in any order of reading, then checks it.
pub(crate) struct Builder {
    boxes: Arena<Node>,
}

impl Builder {
    pub(super) fn new() -> Self {
        Self {
            boxes: Arena::default(),
        }
    }

    pub(super) fn with_capacity(boxes: usize) -> Self {
        Self {
            boxes: Arena::with_capacity(boxes),
        }
    }

    pub(super) fn add(&mut self, data: BoxData, parent: Option<BoxId>) -> BoxId {
        let id = BoxId(self.boxes.push(Node {
            data,
            parent,
            kids: Vec::new(),
            age: 0,
        }));
        if let Some(p) = parent {
            self.node(p).kids.push(id);
        }
        id
    }

    pub(super) fn node(&mut self, box_id: BoxId) -> &mut Node {
        self.boxes.get_mut(box_id.0).expect("a box being built")
    }

    /// Puts a box that has no parent into another.
    pub(super) fn adopt(&mut self, parent: BoxId, box_id: BoxId) {
        self.node(box_id).parent = Some(parent);
        self.node(parent).kids.push(box_id);
    }

    fn add_tree(&mut self, tree: Tree) -> BoxId {
        let mut root = None;
        // A list of what is left rather than recursion, so that depth has no limit.
        let mut stack = vec![(tree, None)];
        while let Some((tree, parent)) = stack.pop() {
            let box_id = self.add(tree.data, parent);
            root.get_or_insert(box_id);
            stack.extend(tree.kids.into_iter().rev().map(|k| (k, Some(box_id))));
        }
        root.expect("a tree has at least its own box")
    }

    /// Indexes the boxes under `root`, refusing what the file format does not allow, and adds the arrows.
    pub(super) fn finish(
        self,
        root: BoxId,
        edges: Vec<EdgeData>,
        assets: Assets,
    ) -> Result<Diagram, LoadError> {
        let mut boxes = self.boxes;
        let mut ids: HashMap<Id, BoxId> = HashMap::with_capacity(boxes.len());
        let mut age = 0;
        let mut stack = vec![root];
        while let Some(box_id) = stack.pop() {
            let node = boxes.get_mut(box_id.0).expect("a box being built");
            node.data.defaults();
            node.age = age;
            age += 1;
            if box_id != root {
                usable(&node.data)?;
            }
            if ids.insert(Arc::clone(&node.data.id), box_id).is_some() {
                return Err(shared_id(&node.data));
            }
            stack.extend(node.kids.iter().rev());
        }
        // Boxes that a repeated key left behind.
        if boxes.len() > ids.len() {
            let kept: HashSet<BoxId> = ids.values().copied().collect();
            for index in 0..boxes.slot_count() {
                let key = boxes.at(index).map(|(key, _)| key);
                if let Some(key) = key.filter(|&k| !kept.contains(&BoxId(k))) {
                    boxes.remove(key, None);
                }
            }
        }
        let mut diagram = Diagram {
            boxes,
            ids: Arc::new(ids),
            root,
            edges: Arena::default(),
            edge_order: Vec::with_capacity(edges.len()),
            edge_ids: Arc::new(HashMap::with_capacity(edges.len())),
            assets,
            rev: 0,
            age,
            dangling: 0,
            index: OnceLock::new(),
        };
        for mut data in edges {
            let (Some(&a), Some(&b)) = (diagram.ids.get(&data.from), diagram.ids.get(&data.to))
            else {
                continue;
            };
            let named = data.order.has(EdgeCode::From) && data.order.has(EdgeCode::To);
            if data.from == data.to || !named {
                continue;
            }
            data.check_via();
            data.from = Arc::clone(&diagram[a].data.id);
            data.to = Arc::clone(&diagram[b].data.id);
            let rank = (diagram.edge_order.len() as u64 + 1) * GAP;
            let id = Arc::clone(&data.id);
            let edge_id = EdgeId(diagram.edges.push(Edge {
                data,
                start: a,
                end: b,
                rank,
            }));
            diagram.edge_order.push(edge_id);
            Arc::make_mut(&mut diagram.edge_ids).insert(id, edge_id);
        }
        Ok(diagram)
    }
}

fn usable(data: &BoxData) -> Result<(), LoadError> {
    if data.w > 0.0
        && data.h > 0.0
        && data.x.is_finite()
        && data.y.is_finite()
        && data.order.has(BoxCode::X)
        && data.order.has(BoxCode::Y)
    {
        Ok(())
    } else {
        Err(LoadError::NoSize(data.name.clone()))
    }
}

fn shared_id(data: &BoxData) -> LoadError {
    LoadError::SharedId(if data.order.has(BoxCode::Id) {
        data.id.to_string()
    } else {
        "undefined".into()
    })
}

impl Diagram {
    /// A diagram from its parts. Arrows that lead nowhere, or from a box to itself, are left out.
    ///
    /// # Errors
    ///
    /// [`LoadError::NoSize`] for a box without a usable size or place, and [`LoadError::SharedId`] for two boxes with
    /// one id.
    pub fn new(root: Tree, edges: Vec<EdgeData>, assets: Assets) -> Result<Self, LoadError> {
        let mut b = Builder::new();
        let root = b.add_tree(root);
        b.finish(root, edges, assets)
    }

    /// A new, empty diagram.
    ///
    /// # Panics
    ///
    /// Never: the one box it makes is valid.
    #[must_use]
    pub fn blank() -> Self {
        let mut root = Tree::new("root", Kind::System, 0.0, 0.0, 1000.0, 640.0);
        root.name = "Untitled".into();
        Self::new(root.kids_last(), Vec::new(), Assets::default())
            .expect("a blank diagram is valid")
    }

    /// The outermost box.
    pub fn root(&self) -> BoxId {
        self.root
    }

    /// Goes up by one with every change.
    pub fn rev(&self) -> u64 {
        self.rev
    }

    /// Number of boxes, the outermost one included.
    pub fn len(&self) -> usize {
        self.boxes.len()
    }

    /// Never true: there is always the outermost box.
    pub fn is_empty(&self) -> bool {
        self.boxes.len() == 0
    }

    /// The box with this number, if it is still there.
    pub fn get(&self, box_id: BoxId) -> Option<&Node> {
        self.boxes.get(box_id.0)
    }

    /// Whether the box is still there.
    pub fn contains(&self, box_id: BoxId) -> bool {
        self.get(box_id).is_some()
    }

    /// The box with this text id.
    pub fn find(&self, id: &str) -> Option<BoxId> {
        self.ids.get(id).copied()
    }

    /// The arrows, in the order of the file, which is the order they are drawn in.
    pub fn edges(&self) -> &[EdgeId] {
        &self.edge_order
    }

    /// The arrow with this number, if it is still there.
    pub fn edge(&self, edge_id: EdgeId) -> Option<&Edge> {
        self.edges.get(edge_id.0)
    }

    /// The arrow with this text id.
    pub fn find_edge(&self, id: &str) -> Option<EdgeId> {
        self.edge_ids.get(id).copied()
    }

    /// The imported pictures.
    pub fn assets(&self) -> &Assets {
        &self.assets
    }

    /// The box that holds this one. `None` for the outermost box, or one that is gone.
    pub fn up(&self, box_id: BoxId) -> Option<BoxId> {
        self.get(box_id)?.parent
    }

    /// The boxes in a box. Empty when it is gone.
    pub fn kids(&self, box_id: BoxId) -> &[BoxId] {
        self.get(box_id).map_or(&[], |box_id| &box_id.kids)
    }

    /// The box itself, then each box around it, out to the outermost.
    pub fn ancestors(&self, box_id: BoxId) -> Ancestors<'_> {
        Ancestors {
            of: self,
            next: Some(box_id),
        }
    }

    /// How many boxes are around this one. The outermost has 0.
    pub fn depth(&self, box_id: BoxId) -> usize {
        self.ancestors(box_id).count() - 1
    }

    /// From the outermost box down to `n`. Allocates; `ancestors` does not.
    pub fn path(&self, box_id: BoxId) -> Vec<BoxId> {
        let mut p: Vec<BoxId> = self.ancestors(box_id).collect();
        p.reverse();
        p
    }

    /// Whether `n` is `outer` or somewhere in it.
    pub fn inside(&self, box_id: BoxId, outer: BoxId) -> bool {
        self.ancestors(box_id).any(|around| around == outer)
    }

    /// The smallest box that holds both. Both have to be in the diagram.
    pub fn shared(&self, a: BoxId, b: BoxId) -> BoxId {
        let (mut a, mut b) = (a, b);
        let (mut depth_a, mut depth_b) = (self.depth(a), self.depth(b));
        while depth_a > depth_b {
            a = self.up(a).unwrap_or(self.root);
            depth_a -= 1;
        }
        while depth_b > depth_a {
            b = self.up(b).unwrap_or(self.root);
            depth_b -= 1;
        }
        while a != b {
            a = self.up(a).unwrap_or(self.root);
            b = self.up(b).unwrap_or(self.root);
        }
        a
    }

    /// The box directly in `top` that holds `n`, or is `n`. `None` when `n` is not somewhere in `top`.
    pub fn child_toward(&self, top: BoxId, box_id: BoxId) -> Option<BoxId> {
        self.ancestors(box_id)
            .find(|&around| self.up(around) == Some(top))
    }

    /// The boxes an arrow starts and ends at. `None` while one of them is deleted.
    pub fn ends(&self, edge_id: EdgeId) -> Option<(BoxId, BoxId)> {
        let edge = self.edge(edge_id)?;
        (!edge.dangling()).then_some((edge.start, edge.end))
    }

    /// The smallest box that holds both ends of an arrow. Its `via` points are in this box's units.
    pub fn edge_top(&self, edge_id: EdgeId) -> Option<BoxId> {
        self.ends(edge_id).map(|(a, b)| self.shared(a, b))
    }

    /// Calls `f` with each box an arrow is drawn in: the box shared by its ends, and each box it passes into.
    fn drawn_in(&self, edge: &Edge, mut f: impl FnMut(BoxId)) {
        if edge.dangling() {
            return;
        }
        let top = self.shared(edge.start, edge.end);
        if edge.start == top || edge.end == top {
            return;
        }
        f(top);
        for end in [edge.start, edge.end] {
            let mut around = self.up(end);
            while let Some(box_id) = around.filter(|&box_id| box_id != top) {
                f(box_id);
                around = self.up(box_id);
            }
        }
    }

    fn build_index(&self) -> EdgeIndex {
        let mut index = EdgeIndex::new();
        for &id in &self.edge_order {
            self.drawn_in(&self[id], |box_id| {
                index.entry(box_id).or_default().push(id);
            });
        }
        index
    }

    /// Arrows to draw inside a box: those that join two of its boxes, and those that pass through its wall.
    /// In list order.
    pub fn edges_in(&self, box_id: BoxId) -> &[EdgeId] {
        self.index
            .get_or_init(|| Arc::new(self.build_index()))
            .get(&box_id)
            .map_or(&[], Vec::as_slice)
    }

    fn index_add(&mut self, id: EdgeId) {
        let Some(mut index) = self.index.take() else {
            return;
        };
        let rank = self[id].rank;
        let held = Arc::make_mut(&mut index);
        self.drawn_in(&self[id], |box_id| {
            let list = held.entry(box_id).or_default();
            let at = list.partition_point(|&edge_id| self[edge_id].rank < rank);
            list.insert(at, id);
        });
        let _ = self.index.set(index);
    }

    fn index_remove(&mut self, id: EdgeId) {
        let Some(mut index) = self.index.take() else {
            return;
        };
        let held = Arc::make_mut(&mut index);
        self.drawn_in(&self[id], |box_id| {
            if let Some(list) = held.get_mut(&box_id) {
                list.retain(|&edge_id| edge_id != id);
                if list.is_empty() {
                    held.remove(&box_id);
                }
            }
        });
        let _ = self.index.set(index);
    }

    /// Arrows with an end in, or on, any of these boxes. In list order.
    pub fn touching(&self, boxes: &[BoxId]) -> Vec<EdgeId> {
        let set: HashSet<BoxId> = boxes.iter().copied().collect();
        let held = |box_id: BoxId| {
            box_id != BoxId::NONE && self.ancestors(box_id).any(|around| set.contains(&around))
        };
        self.edge_order
            .iter()
            .copied()
            .filter(|&edge_id| held(self[edge_id].start) || held(self[edge_id].end))
            .collect()
    }

    /// The arrows between the direct children of a box, each raised to the child it starts or ends in.
    pub fn links_between_kids(&self, box_id: BoxId) -> Vec<(BoxId, BoxId)> {
        self.edges_in(box_id)
            .iter()
            .filter_map(|&edge_id| {
                let (a, b) = self.ends(edge_id)?;
                if self.shared(a, b) != box_id {
                    return None;
                }
                Some((self.child_toward(box_id, a)?, self.child_toward(box_id, b)?))
            })
            .collect()
    }

    /// A point in the units of one box, in the units of another. Both boxes have to be in the diagram.
    pub fn convert(&self, Pt { mut x, mut y }: Pt, from: BoxId, to: BoxId) -> Pt {
        let top = self.shared(from, to);
        let mut box_id = from;
        while box_id != top {
            let b = &self[box_id];
            (x, y) = (b.x + (x * b.w) / UNIT, b.y + (y * b.w) / UNIT);
            box_id = b.parent.unwrap_or(top);
        }
        for box_id in self
            .ancestors(to)
            .take_while(|&box_id| box_id != top)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            let b = &self[box_id];
            (x, y) = (((x - b.x) * UNIT) / b.w, ((y - b.y) * UNIT) / b.w);
        }
        pt(x, y)
    }

    /// A box and all that is in it, each box before those in it, in the order of the file.
    pub fn walk(&self, box_id: BoxId) -> Walk<'_> {
        Walk {
            of: self,
            stack: vec![box_id],
        }
    }

    /// Every box, in the order it was added: first the order of the file, then newer ones.
    pub fn by_age(&self) -> Vec<BoxId> {
        let mut all: Vec<(u64, BoxId)> = (0..self.boxes.slot_count())
            .filter_map(|i| self.boxes.at(i))
            .map(|(key, box_id)| (box_id.age, BoxId(key)))
            .collect();
        all.sort_unstable();
        all.into_iter().map(|(_, box_id)| box_id).collect()
    }

    /// A copy of a box and all that is in it, on its own.
    pub fn tree(&self, box_id: BoxId) -> Tree {
        let all: Vec<BoxId> = self.walk(box_id).collect();
        gather(all, |box_id| {
            (self[box_id].data.clone(), self[box_id].kids.len())
        })
    }

    // ---------- changes ----------

    /// Applies all the changes or none of them. Returns the changes that undo them.
    ///
    /// # Errors
    ///
    /// Why the first change that does not fit was refused. The diagram is then as it was.
    pub fn apply(&mut self, ops: Vec<Op>) -> Result<Vec<Op>, OpError> {
        // Built backwards: the last change is undone first.
        let mut back: Vec<Op> = Vec::with_capacity(ops.len());
        for op in ops {
            match self.step(op, &mut back) {
                Ok(()) => {}
                Err(err) => {
                    for op in back.into_iter().rev() {
                        let undone = self.one(op);
                        debug_assert!(undone.is_ok(), "undoing a change cannot fail");
                    }
                    return Err(err);
                }
            }
        }
        back.reverse();
        self.rev += 1;
        Ok(back)
    }

    fn step(&mut self, op: Op, back: &mut Vec<Op>) -> Result<(), OpError> {
        let bent = match &op {
            Op::Move { id, .. } => self.bent(id)?,
            _ => Vec::new(),
        };
        let inverse = self.one(op)?;
        // These come after the move when it is undone, so the points return to exactly where they were.
        let at = back.len();
        let kept = self.keep_bends(bent, back);
        back[at..].reverse();
        back.push(inverse);
        kept
    }

    /// Arrows with points on the way, with an end in this box, and the box that those points are measured in.
    fn bent(&self, id: &Id) -> Result<Vec<(EdgeId, BoxId)>, OpError> {
        let box_id = self.need(id)?;
        Ok(self
            .edge_order
            .iter()
            .filter_map(|&edge_id| {
                self[edge_id].via.as_ref()?;
                let (a, b) = self.ends(edge_id)?;
                (self.inside(a, box_id) || self.inside(b, box_id))
                    .then(|| (edge_id, self.shared(a, b)))
            })
            .collect())
    }

    /// After a move, keeps those points in the same place when they are now measured in another box.
    fn keep_bends(
        &mut self,
        bent: Vec<(EdgeId, BoxId)>,
        back: &mut Vec<Op>,
    ) -> Result<(), OpError> {
        for (edge_id, was) in bent {
            let Some(now) = self.edge_top(edge_id) else {
                continue;
            };
            if now == was {
                continue;
            }
            let edge = &self[edge_id];
            let Some(via) = &edge.via else { continue };
            let via: Arc<[Pt]> = via.iter().map(|&p| self.convert(p, was, now)).collect();
            let op = Op::SetEdge {
                id: Arc::clone(&edge.id),
                patch: EdgePatch(vec![EdgeField::Via(Some(via))]),
            };
            back.push(self.one(op)?);
        }
        Ok(())
    }

    fn need(&self, id: &Id) -> Result<BoxId, OpError> {
        self.find(id).ok_or_else(|| OpError::NoBox(Arc::clone(id)))
    }

    fn need_edge(&self, id: &Id) -> Result<EdgeId, OpError> {
        self.find_edge(id)
            .ok_or_else(|| OpError::NoArrow(Arc::clone(id)))
    }

    fn node_mut(&mut self, box_id: BoxId) -> &mut Node {
        self.boxes
            .get_mut(box_id.0)
            .expect("a box that is in the diagram")
    }

    fn edge_mut(&mut self, edge_id: EdgeId) -> &mut Edge {
        self.edges
            .get_mut(edge_id.0)
            .expect("an arrow that is in the diagram")
    }

    /// One change, which either happens completely or not at all.
    fn one(&mut self, op: Op) -> Result<Op, OpError> {
        Ok(match op {
            Op::Add {
                parent: into,
                index,
                tree,
            } => {
                let parent = self.need(&into)?;
                self.check_new(&tree).map_err(OpError::Box)?;
                let id = Arc::clone(&tree.id);
                let child = self.insert(*tree, parent);
                let kids = &mut self.node_mut(parent).kids;
                kids.insert(index.map_or(kids.len(), |i| i.min(kids.len())), child);
                if self.dangling > 0 {
                    self.reconnect();
                }
                Op::Delete { id }
            }
            Op::Delete { id } => {
                let box_id = self.need(&id)?;
                let Some(parent) = self.up(box_id) else {
                    return Err(OpError::DeleteRoot);
                };
                self.disconnect(box_id);
                let kids = &mut self.node_mut(parent).kids;
                let i = kids.iter().position(|&k| k == box_id).unwrap_or(kids.len());
                kids.remove(i);
                Op::Add {
                    parent: Arc::clone(&self[parent].id),
                    index: Some(i),
                    tree: Box::new(self.take(box_id)),
                }
            }
            Op::Set { id, patch } => {
                let box_id = self.need(&id)?;
                let patch = self.node_mut(box_id).data.swap(patch);
                Op::Set { id, patch }
            }
            Op::Move {
                id,
                parent,
                index,
                patch,
            } => {
                let box_id = self.need(&id)?;
                let from = self.up(box_id);
                let to = self.need(&parent)?;
                let Some(from) = from.filter(|_| !self.inside(to, box_id)) else {
                    return Err(OpError::IntoItself);
                };
                let moved = if from == to {
                    Vec::new()
                } else {
                    self.touching(&[box_id])
                };
                for &edge_id in &moved {
                    self.index_remove(edge_id);
                }
                let kids = &mut self.node_mut(from).kids;
                let was = kids.iter().position(|&k| k == box_id).unwrap_or(0);
                kids.remove(was);
                let kids = &mut self.node_mut(to).kids;
                kids.insert(index.map_or(kids.len(), |i| i.min(kids.len())), box_id);
                self.node_mut(box_id).parent = Some(to);
                for &edge_id in &moved {
                    self.index_add(edge_id);
                }
                let patch: BoxPatch = self.node_mut(box_id).data.swap(patch);
                Op::Move {
                    id,
                    parent: Arc::clone(&self[from].id),
                    index: Some(was),
                    patch,
                }
            }
            Op::AddEdge { edge: data, index } => {
                let a = self.need(&data.from)?;
                let b = self.need(&data.to)?;
                if self.edge_ids.contains_key(&data.id) {
                    return Err(OpError::SharedArrow(Arc::clone(&data.id)));
                }
                let id = Arc::clone(&data.id);
                let i = index.map_or(self.edge_order.len(), |i| i.min(self.edge_order.len()));
                let rank = self.rank_at(i);
                let edge = Edge {
                    data: *data,
                    start: a,
                    end: b,
                    rank,
                };
                let edge_id = EdgeId(self.edges.insert(&id, edge));
                self.edge_order.insert(i, edge_id);
                Arc::make_mut(&mut self.edge_ids).insert(Arc::clone(&id), edge_id);
                self.index_add(edge_id);
                Op::DeleteEdge { id }
            }
            Op::DeleteEdge { id } => {
                let edge_id = self.need_edge(&id)?;
                self.index_remove(edge_id);
                let rank = self[edge_id].rank;
                let i = self.edge_order.partition_point(|&o| self[o].rank < rank);
                self.edge_order.remove(i);
                Arc::make_mut(&mut self.edge_ids).remove(&id);
                let edge = self
                    .edges
                    .remove(edge_id.0, Some(id))
                    .expect("an arrow that is in the diagram");
                self.dangling -= usize::from(edge.dangling());
                Op::AddEdge {
                    edge: Box::new(edge.data),
                    index: Some(i),
                }
            }
            Op::SetEdge { id, patch } => {
                let edge_id = self.need_edge(&id)?;
                let rejoins = patch.0.iter().any(|f| matches!(f.key(), "from" | "to"));
                if rejoins {
                    self.index_remove(edge_id);
                }
                let patch = self.edge_mut(edge_id).data.swap(patch);
                if rejoins {
                    self.resolve(edge_id);
                    self.index_add(edge_id);
                }
                Op::SetEdge { id, patch }
            }
            Op::Asset { id, asset } => {
                let was = match asset {
                    Some(asset) => self.assets.insert(&*id, *asset),
                    None => self.assets.remove(&id),
                };
                Op::Asset {
                    id,
                    asset: was.map(Box::new),
                }
            }
        })
    }

    /// A rank between the arrows at `i - 1` and `i`.
    fn rank_at(&mut self, i: usize) -> u64 {
        let below = |diagram: &Self| {
            i.checked_sub(1)
                .map_or(0, |j| diagram[diagram.edge_order[j]].rank)
        };
        if i == self.edge_order.len() {
            return below(self) + GAP;
        }
        let above = self[self.edge_order[i]].rank;
        let low = below(self);
        if above - low >= 2 {
            return low + (above - low) / 2;
        }
        // No room left between them, so all are spread out again. Their order stays.
        for j in 0..self.edge_order.len() {
            self.edge_mut(self.edge_order[j]).rank = (j as u64 + 1) * GAP;
        }
        below(self) + GAP / 2
    }

    /// Whether a tree can go in: sizes, and ids that no box has yet.
    fn check_new(&self, tree: &Tree) -> Result<(), LoadError> {
        let mut seen: HashSet<&str> = HashSet::new();
        let alone = tree.kids.is_empty();
        let mut stack = vec![tree];
        while let Some(t) = stack.pop() {
            usable(t)?;
            if self.ids.contains_key(&t.id) || !alone && !seen.insert(&t.id) {
                return Err(shared_id(t));
            }
            stack.extend(t.kids.iter().rev());
        }
        Ok(())
    }

    /// Puts a tree in the lists. The caller places its top box among the boxes of `parent`.
    fn insert(&mut self, tree: Tree, parent: BoxId) -> BoxId {
        let mut top = None;
        let mut stack = vec![(tree, parent)];
        while let Some((mut tree, parent)) = stack.pop() {
            tree.data.defaults();
            let id = Arc::clone(&tree.data.id);
            let box_id = BoxId(self.boxes.insert(
                &id,
                Node {
                    data: tree.data,
                    parent: Some(parent),
                    kids: Vec::with_capacity(tree.kids.len()),
                    age: self.age,
                },
            ));
            self.age += 1;
            Arc::make_mut(&mut self.ids).insert(id, box_id);
            match top {
                None => top = Some(box_id),
                Some(_) => self.node_mut(parent).kids.push(box_id),
            }
            stack.extend(tree.kids.into_iter().rev().map(|k| (k, box_id)));
        }
        top.expect("a tree has at least its own box")
    }

    /// Takes a box that is no longer anywhere out of the lists.
    fn take(&mut self, box_id: BoxId) -> Tree {
        let all: Vec<BoxId> = self.walk(box_id).collect();
        gather(all, |box_id| {
            let id = Arc::clone(&self[box_id].data.id);
            Arc::make_mut(&mut self.ids).remove(&id);
            let node = self
                .boxes
                .remove(box_id.0, Some(id))
                .expect("a box that is in the diagram");
            (node.data, node.kids.len())
        })
    }

    /// Lets go of the arrows that end in a box that is about to be deleted.
    fn disconnect(&mut self, box_id: BoxId) {
        for edge_id in self.touching(&[box_id]) {
            self.index_remove(edge_id);
            let edge = &self[edge_id];
            let was = edge.dangling();
            let (a, b) = (edge.start, edge.end);
            let gone = |end: BoxId| end == BoxId::NONE || self.inside(end, box_id);
            let (lose_a, lose_b) = (gone(a), gone(b));
            let edge = self.edge_mut(edge_id);
            if lose_a {
                edge.start = BoxId::NONE;
            }
            if lose_b {
                edge.end = BoxId::NONE;
            }
            self.dangling += usize::from(!was);
        }
    }

    /// Looks up the ends of one arrow again.
    fn resolve(&mut self, edge_id: EdgeId) {
        let edge = &self[edge_id];
        let was = edge.dangling();
        let a = self.find(&edge.from).unwrap_or(BoxId::NONE);
        let b = self.find(&edge.to).unwrap_or(BoxId::NONE);
        let edge = self.edge_mut(edge_id);
        (edge.start, edge.end) = (a, b);
        let now = edge.dangling();
        self.dangling = self.dangling + usize::from(now) - usize::from(was);
    }

    /// Joins arrows to boxes that have come back.
    fn reconnect(&mut self) {
        for i in 0..self.edge_order.len() {
            let edge_id = self.edge_order[i];
            if self[edge_id].dangling() {
                self.resolve(edge_id);
                self.index_add(edge_id);
            }
        }
    }

    // ---------- dragging ----------

    /// Puts a box somewhere else without an undo step, as happens all through a drag.
    /// Make the change again with `apply` when the drag ends.
    pub fn set_geometry_direct(&mut self, box_id: BoxId, x: f64, y: f64, w: f64, h: f64) {
        let Some(node) = self.boxes.get_mut(box_id.0) else {
            return;
        };
        let data = &mut node.data;
        (data.x, data.y, data.w, data.h) = (x, y, w, h);
        if data.extra.is_some() {
            for key in ["x", "y", "w", "h"] {
                data.forget(key);
            }
        }
        for code in [BoxCode::X, BoxCode::Y, BoxCode::W, BoxCode::H] {
            data.order.push(code);
        }
        self.rev += 1;
    }

    /// Changes a text size without an undo step.
    pub fn set_font_size_direct(&mut self, box_id: BoxId, font_size: Option<f64>) {
        if let Some(node) = self.boxes.get_mut(box_id.0) {
            node.data.swap(BoxPatch::new().font_size(font_size));
            self.rev += 1;
        }
    }

    /// Changes the points of an arrow without an undo step.
    pub fn set_via_direct(&mut self, edge_id: EdgeId, via: Option<Arc<[Pt]>>) {
        if let Some(edge) = self.edges.get_mut(edge_id.0) {
            edge.data.swap(EdgePatch::new().via(via));
            self.rev += 1;
        }
    }
}
