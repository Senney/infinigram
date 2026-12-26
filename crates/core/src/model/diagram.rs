//! The diagram: boxes and arrows in lists, looked up by small numbers or by their text ids.

use std::collections::HashSet;
use std::ops::{Deref, Index};
use std::sync::{Arc, OnceLock};

use foldhash::{HashMap, HashMapExt};

use super::UNIT;
use super::arena::Arena;
use super::data::{Assets, BoxData, EdgeData, Id, Pt, Tree};
use super::fields::{BoxPatch, EdgeField, EdgePatch, box_code, edge_code};
use super::op::{LoadError, Op, OpError};

/// The number of a box. It stays the same through undo and redo, and a number kept after its box was deleted
/// finds nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BoxId {
    index: u32,
    generation: u32,
}

/// The number of an arrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeId {
    index: u32,
    generation: u32,
}

impl BoxId {
    /// The end of an arrow whose box is not there.
    const NONE: BoxId = BoxId {
        index: u32::MAX,
        generation: 0,
    };

    fn key(self) -> (u32, u32) {
        (self.index, self.generation)
    }

    fn from((index, generation): (u32, u32)) -> Self {
        BoxId { index, generation }
    }
}

impl EdgeId {
    fn key(self) -> (u32, u32) {
        (self.index, self.generation)
    }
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
    pub fn parent(&self) -> Option<BoxId> {
        self.parent
    }

    /// The boxes in this one, bottom one first.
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
    a: BoxId,
    b: BoxId,
    /// Sorts arrows the way the list has them, with room to put one between two others.
    rank: u64,
}

impl Edge {
    fn dangling(&self) -> bool {
        self.a == BoxId::NONE || self.b == BoxId::NONE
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
pub struct Ancestors<'a> {
    of: &'a Diagram,
    next: Option<BoxId>,
}

impl Iterator for Ancestors<'_> {
    type Item = BoxId;

    fn next(&mut self) -> Option<BoxId> {
        let n = self.next?;
        self.next = self.of.up(n);
        Some(n)
    }
}

/// A box and all that is in it, each box before those in it.
pub struct Walk<'a> {
    of: &'a Diagram,
    stack: Vec<BoxId>,
}

impl Iterator for Walk<'_> {
    type Item = BoxId;

    fn next(&mut self) -> Option<BoxId> {
        let n = self.stack.pop()?;
        if let Some(node) = self.of.get(n) {
            self.stack.extend(node.kids.iter().rev());
        }
        Some(n)
    }
}

impl Index<BoxId> for Diagram {
    type Output = Node;
    /// Panics when the box is gone.
    fn index(&self, n: BoxId) -> &Node {
        self.get(n).expect("a box that is in the diagram")
    }
}

impl Index<EdgeId> for Diagram {
    type Output = Edge;
    /// Panics when the arrow is gone.
    fn index(&self, e: EdgeId) -> &Edge {
        self.edge(e).expect("an arrow that is in the diagram")
    }
}

/// Builds a tree from its boxes, listed each before those in it. `open` gives a box and how many are directly in it.
fn gather(all: Vec<BoxId>, mut open: impl FnMut(BoxId) -> (BoxData, usize)) -> Tree {
    // From the last: what is in a box is then ready before the box, with its first on top.
    let mut done: Vec<Tree> = Vec::new();
    for n in all.into_iter().rev() {
        let (data, count) = open(n);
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
    pub fn new() -> Self {
        Builder {
            boxes: Arena::default(),
        }
    }

    pub fn with_capacity(boxes: usize) -> Self {
        Builder {
            boxes: Arena::with_capacity(boxes),
        }
    }

    pub fn add(&mut self, data: BoxData, parent: Option<BoxId>) -> BoxId {
        let id = BoxId::from(self.boxes.push(Node {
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

    pub fn node(&mut self, n: BoxId) -> &mut Node {
        self.boxes.get_mut(n.key()).expect("a box being built")
    }

    /// Puts a box that has no parent into another.
    pub fn adopt(&mut self, parent: BoxId, n: BoxId) {
        self.node(n).parent = Some(parent);
        self.node(parent).kids.push(n);
    }

    fn add_tree(&mut self, tree: Tree) -> BoxId {
        let mut root = None;
        // A list of what is left rather than recursion, so that depth has no limit.
        let mut stack = vec![(tree, None)];
        while let Some((tree, parent)) = stack.pop() {
            let n = self.add(tree.data, parent);
            root.get_or_insert(n);
            stack.extend(tree.kids.into_iter().rev().map(|k| (k, Some(n))));
        }
        root.expect("a tree has at least its own box")
    }

    /// Indexes the boxes under `root`, refusing what the file format does not allow, and adds the arrows.
    pub fn finish(
        self,
        root: BoxId,
        edges: Vec<EdgeData>,
        assets: Assets,
    ) -> Result<Diagram, LoadError> {
        let mut boxes = self.boxes;
        let mut ids: HashMap<Id, BoxId> = HashMap::with_capacity(boxes.len());
        let mut age = 0;
        let mut stack = vec![root];
        while let Some(n) = stack.pop() {
            let node = boxes.get_mut(n.key()).expect("a box being built");
            node.data.defaults();
            node.age = age;
            age += 1;
            if n != root {
                usable(&node.data)?;
            }
            if ids.insert(node.data.id.clone(), n).is_some() {
                return Err(shared_id(&node.data));
            }
            stack.extend(node.kids.iter().rev());
        }
        // Boxes that a repeated key left behind.
        if boxes.len() > ids.len() {
            let kept: HashSet<BoxId> = ids.values().copied().collect();
            for index in 0..boxes.slot_count() {
                let key = boxes.at(index).map(|(key, _)| key);
                if let Some(key) = key.filter(|&k| !kept.contains(&BoxId::from(k))) {
                    boxes.remove(key, None);
                }
            }
        }
        let mut d = Diagram {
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
            let (Some(&a), Some(&b)) = (d.ids.get(&data.from), d.ids.get(&data.to)) else {
                continue;
            };
            let named = data.order.has(edge_code::FROM) && data.order.has(edge_code::TO);
            if data.from == data.to || !named {
                continue;
            }
            data.check_via();
            data.from = d[a].data.id.clone();
            data.to = d[b].data.id.clone();
            let rank = (d.edge_order.len() as u64 + 1) * GAP;
            let id = data.id.clone();
            let (index, generation) = d.edges.push(Edge { data, a, b, rank });
            let e = EdgeId { index, generation };
            d.edge_order.push(e);
            Arc::make_mut(&mut d.edge_ids).insert(id, e);
        }
        Ok(d)
    }
}

fn usable(n: &BoxData) -> Result<(), LoadError> {
    if n.w > 0.0
        && n.h > 0.0
        && n.x.is_finite()
        && n.y.is_finite()
        && n.order.has(box_code::X)
        && n.order.has(box_code::Y)
    {
        Ok(())
    } else {
        Err(LoadError::NoSize(n.name.clone()))
    }
}

fn shared_id(n: &BoxData) -> LoadError {
    LoadError::SharedId(if n.order.has(box_code::ID) {
        n.id.to_string()
    } else {
        "undefined".into()
    })
}

impl Diagram {
    /// A diagram from its parts. Arrows that lead nowhere, or from a box to itself, are left out.
    pub fn new(root: Tree, edges: Vec<EdgeData>, assets: Assets) -> Result<Diagram, LoadError> {
        let mut b = Builder::new();
        let root = b.add_tree(root);
        b.finish(root, edges, assets)
    }

    /// A new, empty diagram.
    pub fn blank() -> Diagram {
        let mut root = Tree::new("root", super::Kind::System, 0.0, 0.0, 1000.0, 640.0);
        root.name = "Untitled".into();
        Diagram::new(root.kids_last(), Vec::new(), Assets::default())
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
    pub fn get(&self, n: BoxId) -> Option<&Node> {
        self.boxes.get(n.key())
    }

    /// Whether the box is still there.
    pub fn contains(&self, n: BoxId) -> bool {
        self.get(n).is_some()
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
    pub fn edge(&self, e: EdgeId) -> Option<&Edge> {
        self.edges.get(e.key())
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
    pub fn up(&self, n: BoxId) -> Option<BoxId> {
        self.get(n)?.parent
    }

    /// The boxes in a box. Empty when it is gone.
    pub fn kids(&self, n: BoxId) -> &[BoxId] {
        self.get(n).map_or(&[], |n| &n.kids)
    }

    /// The box itself, then each box around it, out to the outermost.
    pub fn ancestors(&self, n: BoxId) -> Ancestors<'_> {
        Ancestors {
            of: self,
            next: Some(n),
        }
    }

    /// How many boxes are around this one. The outermost has 0.
    pub fn depth(&self, n: BoxId) -> usize {
        self.ancestors(n).count() - 1
    }

    /// From the outermost box down to `n`. Allocates; `ancestors` does not.
    pub fn path(&self, n: BoxId) -> Vec<BoxId> {
        let mut p: Vec<BoxId> = self.ancestors(n).collect();
        p.reverse();
        p
    }

    /// Whether `n` is `outer` or somewhere in it.
    pub fn inside(&self, n: BoxId, outer: BoxId) -> bool {
        self.ancestors(n).any(|q| q == outer)
    }

    /// The smallest box that holds both. Both have to be in the diagram.
    pub fn shared(&self, a: BoxId, b: BoxId) -> BoxId {
        let (mut a, mut b) = (a, b);
        let (mut da, mut db) = (self.depth(a), self.depth(b));
        while da > db {
            a = self.up(a).unwrap_or(self.root);
            da -= 1;
        }
        while db > da {
            b = self.up(b).unwrap_or(self.root);
            db -= 1;
        }
        while a != b {
            a = self.up(a).unwrap_or(self.root);
            b = self.up(b).unwrap_or(self.root);
        }
        a
    }

    /// The box directly in `top` that holds `n`, or is `n`. `None` when `n` is not somewhere in `top`.
    pub fn child_toward(&self, top: BoxId, n: BoxId) -> Option<BoxId> {
        self.ancestors(n).find(|&q| self.up(q) == Some(top))
    }

    /// The boxes an arrow starts and ends at. `None` while one of them is deleted.
    pub fn ends(&self, e: EdgeId) -> Option<(BoxId, BoxId)> {
        let e = self.edge(e)?;
        (!e.dangling()).then_some((e.a, e.b))
    }

    /// The smallest box that holds both ends of an arrow. Its `via` points are in this box's units.
    pub fn edge_top(&self, e: EdgeId) -> Option<BoxId> {
        self.ends(e).map(|(a, b)| self.shared(a, b))
    }

    /// Calls `f` with each box an arrow is drawn in: the box shared by its ends, and each box it passes into.
    fn drawn_in(&self, e: &Edge, mut f: impl FnMut(BoxId)) {
        if e.dangling() {
            return;
        }
        let top = self.shared(e.a, e.b);
        if e.a == top || e.b == top {
            return;
        }
        f(top);
        for end in [e.a, e.b] {
            let mut q = self.up(end);
            while let Some(n) = q.filter(|&n| n != top) {
                f(n);
                q = self.up(n);
            }
        }
    }

    fn build_index(&self) -> EdgeIndex {
        let mut index = EdgeIndex::new();
        for &id in &self.edge_order {
            self.drawn_in(&self[id], |n| index.entry(n).or_default().push(id));
        }
        index
    }

    /// Arrows to draw inside a box: those that join two of its boxes, and those that pass through its wall.
    /// In list order.
    pub fn edges_in(&self, n: BoxId) -> &[EdgeId] {
        self.index
            .get_or_init(|| Arc::new(self.build_index()))
            .get(&n)
            .map_or(&[], Vec::as_slice)
    }

    fn index_add(&mut self, id: EdgeId) {
        let Some(mut index) = self.index.take() else {
            return;
        };
        let rank = self[id].rank;
        let held = Arc::make_mut(&mut index);
        self.drawn_in(&self[id], |n| {
            let list = held.entry(n).or_default();
            let at = list.partition_point(|&e| self[e].rank < rank);
            list.insert(at, id);
        });
        let _ = self.index.set(index);
    }

    fn index_remove(&mut self, id: EdgeId) {
        let Some(mut index) = self.index.take() else {
            return;
        };
        let held = Arc::make_mut(&mut index);
        self.drawn_in(&self[id], |n| {
            if let Some(list) = held.get_mut(&n) {
                list.retain(|&e| e != id);
                if list.is_empty() {
                    held.remove(&n);
                }
            }
        });
        let _ = self.index.set(index);
    }

    /// Arrows with an end in, or on, any of these boxes. In list order.
    pub fn touching(&self, boxes: &[BoxId]) -> Vec<EdgeId> {
        let set: HashSet<BoxId> = boxes.iter().copied().collect();
        let held = |n: BoxId| n != BoxId::NONE && self.ancestors(n).any(|q| set.contains(&q));
        self.edge_order
            .iter()
            .copied()
            .filter(|&e| held(self[e].a) || held(self[e].b))
            .collect()
    }

    /// The arrows between the direct children of a box, each raised to the child it starts or ends in.
    pub fn links_between_kids(&self, n: BoxId) -> Vec<(BoxId, BoxId)> {
        self.edges_in(n)
            .iter()
            .filter_map(|&e| {
                let (a, b) = self.ends(e)?;
                if self.shared(a, b) != n {
                    return None;
                }
                Some((self.child_toward(n, a)?, self.child_toward(n, b)?))
            })
            .collect()
    }

    /// A point in the units of one box, in the units of another. Both boxes have to be in the diagram.
    pub fn convert(&self, [mut x, mut y]: Pt, from: BoxId, to: BoxId) -> Pt {
        let top = self.shared(from, to);
        let mut n = from;
        while n != top {
            let b = &self[n];
            (x, y) = (b.x + (x * b.w) / UNIT, b.y + (y * b.w) / UNIT);
            n = b.parent.unwrap_or(top);
        }
        for n in self
            .ancestors(to)
            .take_while(|&n| n != top)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            let b = &self[n];
            (x, y) = (((x - b.x) * UNIT) / b.w, ((y - b.y) * UNIT) / b.w);
        }
        [x, y]
    }

    /// A box and all that is in it, each box before those in it, in the order of the file.
    pub fn walk(&self, n: BoxId) -> Walk<'_> {
        Walk {
            of: self,
            stack: vec![n],
        }
    }

    /// Every box, in the order it was added: first the order of the file, then newer ones.
    pub fn by_age(&self) -> Vec<BoxId> {
        let mut all: Vec<(u64, BoxId)> = (0..self.boxes.slot_count())
            .filter_map(|i| self.boxes.at(i))
            .map(|(key, n)| (n.age, BoxId::from(key)))
            .collect();
        all.sort_unstable();
        all.into_iter().map(|(_, n)| n).collect()
    }

    /// A copy of a box and all that is in it, on its own.
    pub fn tree(&self, n: BoxId) -> Tree {
        let all: Vec<BoxId> = self.walk(n).collect();
        gather(all, |n| (self[n].data.clone(), self[n].kids.len()))
    }

    // ---------- changes ----------

    /// Applies all the changes or none of them. Returns the changes that undo them.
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
            Op::Mv { id, .. } => self.bent(id)?,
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
        let n = self.need(id)?;
        Ok(self
            .edge_order
            .iter()
            .filter_map(|&e| {
                self[e].via.as_ref()?;
                let (a, b) = self.ends(e)?;
                (self.inside(a, n) || self.inside(b, n)).then(|| (e, self.shared(a, b)))
            })
            .collect())
    }

    /// After a move, keeps those points in the same place when they are now measured in another box.
    fn keep_bends(
        &mut self,
        bent: Vec<(EdgeId, BoxId)>,
        back: &mut Vec<Op>,
    ) -> Result<(), OpError> {
        for (e, was) in bent {
            let Some(now) = self.edge_top(e) else {
                continue;
            };
            if now == was {
                continue;
            }
            let edge = &self[e];
            let Some(via) = &edge.via else { continue };
            let via: Arc<[Pt]> = via.iter().map(|&p| self.convert(p, was, now)).collect();
            let op = Op::Eset {
                id: edge.id.clone(),
                v: EdgePatch(vec![EdgeField::Via(Some(via))]),
            };
            back.push(self.one(op)?);
        }
        Ok(())
    }

    fn need(&self, id: &Id) -> Result<BoxId, OpError> {
        self.find(id).ok_or_else(|| OpError::NoBox(id.clone()))
    }

    fn need_edge(&self, id: &Id) -> Result<EdgeId, OpError> {
        self.find_edge(id)
            .ok_or_else(|| OpError::NoArrow(id.clone()))
    }

    fn node_mut(&mut self, n: BoxId) -> &mut Node {
        self.boxes
            .get_mut(n.key())
            .expect("a box that is in the diagram")
    }

    fn edge_mut(&mut self, e: EdgeId) -> &mut Edge {
        self.edges
            .get_mut(e.key())
            .expect("an arrow that is in the diagram")
    }

    /// One change, which either happens completely or not at all.
    fn one(&mut self, op: Op) -> Result<Op, OpError> {
        Ok(match op {
            Op::Add { p, i, n } => {
                let parent = self.need(&p)?;
                self.check_new(&n).map_err(OpError::Box)?;
                let id = n.id.clone();
                let child = self.insert(*n, parent);
                let kids = &mut self.node_mut(parent).kids;
                kids.insert(i.map_or(kids.len(), |i| i.min(kids.len())), child);
                if self.dangling > 0 {
                    self.reconnect();
                }
                Op::Del { id }
            }
            Op::Del { id } => {
                let n = self.need(&id)?;
                let Some(parent) = self.up(n) else {
                    return Err(OpError::DeleteRoot);
                };
                self.disconnect(n);
                let kids = &mut self.node_mut(parent).kids;
                let i = kids.iter().position(|&k| k == n).unwrap_or(kids.len());
                kids.remove(i);
                Op::Add {
                    p: self[parent].id.clone(),
                    i: Some(i),
                    n: Box::new(self.take(n)),
                }
            }
            Op::Set { id, v } => {
                let n = self.need(&id)?;
                let v = self.node_mut(n).data.swap(v);
                Op::Set { id, v }
            }
            Op::Mv { id, p, i, v } => {
                let n = self.need(&id)?;
                let from = self.up(n);
                let to = self.need(&p)?;
                let Some(from) = from.filter(|_| !self.inside(to, n)) else {
                    return Err(OpError::IntoItself);
                };
                let moved = if from == to {
                    Vec::new()
                } else {
                    self.touching(&[n])
                };
                for &e in &moved {
                    self.index_remove(e);
                }
                let kids = &mut self.node_mut(from).kids;
                let was = kids.iter().position(|&k| k == n).unwrap_or(0);
                kids.remove(was);
                let kids = &mut self.node_mut(to).kids;
                kids.insert(i.map_or(kids.len(), |i| i.min(kids.len())), n);
                self.node_mut(n).parent = Some(to);
                for &e in &moved {
                    self.index_add(e);
                }
                let v: BoxPatch = self.node_mut(n).data.swap(v);
                Op::Mv {
                    id,
                    p: self[from].id.clone(),
                    i: Some(was),
                    v,
                }
            }
            Op::Eadd { e: data, i } => {
                let a = self.need(&data.from)?;
                let b = self.need(&data.to)?;
                if self.edge_ids.contains_key(&data.id) {
                    return Err(OpError::SharedArrow(data.id.clone()));
                }
                let id = data.id.clone();
                let i = i.map_or(self.edge_order.len(), |i| i.min(self.edge_order.len()));
                let rank = self.rank_at(i);
                let (index, generation) = self.edges.insert(
                    &id,
                    Edge {
                        data: *data,
                        a,
                        b,
                        rank,
                    },
                );
                let e = EdgeId { index, generation };
                self.edge_order.insert(i, e);
                Arc::make_mut(&mut self.edge_ids).insert(id.clone(), e);
                self.index_add(e);
                Op::Edel { id }
            }
            Op::Edel { id } => {
                let e = self.need_edge(&id)?;
                self.index_remove(e);
                let rank = self[e].rank;
                let i = self.edge_order.partition_point(|&o| self[o].rank < rank);
                self.edge_order.remove(i);
                Arc::make_mut(&mut self.edge_ids).remove(&id);
                let edge = self
                    .edges
                    .remove(e.key(), Some(id))
                    .expect("an arrow that is in the diagram");
                self.dangling -= usize::from(edge.dangling());
                Op::Eadd {
                    e: Box::new(edge.data),
                    i: Some(i),
                }
            }
            Op::Eset { id, v } => {
                let e = self.need_edge(&id)?;
                let rejoins = v.0.iter().any(|f| matches!(f.key(), "from" | "to"));
                if rejoins {
                    self.index_remove(e);
                }
                let v = self.edge_mut(e).data.swap(v);
                if rejoins {
                    self.resolve(e);
                    self.index_add(e);
                }
                Op::Eset { id, v }
            }
            Op::Asset { id, v } => {
                let was = match v {
                    Some(v) => self.assets.insert(&*id, *v),
                    None => self.assets.remove(&id),
                };
                Op::Asset {
                    id,
                    v: was.map(Box::new),
                }
            }
        })
    }

    /// A rank between the arrows at `i - 1` and `i`.
    fn rank_at(&mut self, i: usize) -> u64 {
        let below = |d: &Diagram| i.checked_sub(1).map_or(0, |j| d[d.edge_order[j]].rank);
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
            let id = tree.data.id.clone();
            let n = BoxId::from(self.boxes.insert(
                &id,
                Node {
                    data: tree.data,
                    parent: Some(parent),
                    kids: Vec::with_capacity(tree.kids.len()),
                    age: self.age,
                },
            ));
            self.age += 1;
            Arc::make_mut(&mut self.ids).insert(id, n);
            match top {
                None => top = Some(n),
                Some(_) => self.node_mut(parent).kids.push(n),
            }
            stack.extend(tree.kids.into_iter().rev().map(|k| (k, n)));
        }
        top.expect("a tree has at least its own box")
    }

    /// Takes a box that is no longer anywhere out of the lists.
    fn take(&mut self, n: BoxId) -> Tree {
        let all: Vec<BoxId> = self.walk(n).collect();
        gather(all, |n| {
            let id = self[n].data.id.clone();
            Arc::make_mut(&mut self.ids).remove(&id);
            let node = self
                .boxes
                .remove(n.key(), Some(id))
                .expect("a box that is in the diagram");
            (node.data, node.kids.len())
        })
    }

    /// Lets go of the arrows that end in a box that is about to be deleted.
    fn disconnect(&mut self, n: BoxId) {
        for e in self.touching(&[n]) {
            self.index_remove(e);
            let edge = &self[e];
            let was = edge.dangling();
            let (a, b) = (edge.a, edge.b);
            let gone = |end: BoxId| end == BoxId::NONE || self.inside(end, n);
            let (lose_a, lose_b) = (gone(a), gone(b));
            let edge = self.edge_mut(e);
            if lose_a {
                edge.a = BoxId::NONE;
            }
            if lose_b {
                edge.b = BoxId::NONE;
            }
            self.dangling += usize::from(!was);
        }
    }

    /// Looks up the ends of one arrow again.
    fn resolve(&mut self, e: EdgeId) {
        let edge = &self[e];
        let was = edge.dangling();
        let a = self.find(&edge.from).unwrap_or(BoxId::NONE);
        let b = self.find(&edge.to).unwrap_or(BoxId::NONE);
        let edge = self.edge_mut(e);
        (edge.a, edge.b) = (a, b);
        let now = edge.dangling();
        self.dangling = self.dangling + usize::from(now) - usize::from(was);
    }

    /// Joins arrows to boxes that have come back.
    fn reconnect(&mut self) {
        for i in 0..self.edge_order.len() {
            let e = self.edge_order[i];
            if self[e].dangling() {
                self.resolve(e);
                self.index_add(e);
            }
        }
    }

    // ---------- dragging ----------

    /// Puts a box somewhere else without an undo step, as happens all through a drag.
    /// Make the change again with `apply` when the drag ends.
    pub fn set_geometry_direct(&mut self, n: BoxId, x: f64, y: f64, w: f64, h: f64) {
        let Some(node) = self.boxes.get_mut(n.key()) else {
            return;
        };
        let data = &mut node.data;
        (data.x, data.y, data.w, data.h) = (x, y, w, h);
        if data.extra.is_some() {
            for key in ["x", "y", "w", "h"] {
                data.forget(key);
            }
        }
        for code in [box_code::X, box_code::Y, box_code::W, box_code::H] {
            data.order.push(code);
        }
        self.rev += 1;
    }

    /// Changes a text size without an undo step.
    pub fn set_font_size_direct(&mut self, n: BoxId, fs: Option<f64>) {
        if let Some(node) = self.boxes.get_mut(n.key()) {
            node.data.swap(BoxPatch::new().fs(fs));
            self.rev += 1;
        }
    }

    /// Changes the points of an arrow without an undo step.
    pub fn set_via_direct(&mut self, e: EdgeId, via: Option<Arc<[Pt]>>) {
        if let Some(edge) = self.edges.get_mut(e.key()) {
            edge.data.swap(EdgePatch::new().via(via));
            self.rev += 1;
        }
    }
}
