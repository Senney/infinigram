//! Breaking cycles and ranking by network simplex: dagre's `acyclic` and `rank`.

use super::Adjacent;

/// Turns round the edges that close a cycle, found depth first. They move to the end of the list.
pub(super) fn acyclic(nodes: usize, edges: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let out = Adjacent::new(
        nodes,
        edges.iter().enumerate().map(|(i, &(v, _))| (v, i as u32)),
    );
    let mut entered = vec![false; nodes];
    for &(_, w) in edges {
        entered[w as usize] = true;
    }
    let sources = (0..nodes as u32).filter(|&v| !entered[v as usize]);

    let mut visited = vec![false; nodes];
    let mut on_path = vec![false; nodes];
    let mut back = Vec::new();
    let mut turned = vec![false; edges.len()];
    let mut path: Vec<(u32, usize)> = Vec::new();
    for start in sources.chain(0..nodes as u32) {
        if visited[start as usize] {
            continue;
        }
        visited[start as usize] = true;
        on_path[start as usize] = true;
        path.push((start, 0));
        while let Some((v, next)) = path.last_mut() {
            let v = *v;
            let Some(&e) = out.of(v).get(*next) else {
                on_path[v as usize] = false;
                path.pop();
                continue;
            };
            *next += 1;
            let w = edges[e as usize].1 as usize;
            if on_path[w] {
                back.push(e);
                turned[e as usize] = true;
            } else if !visited[w] {
                visited[w] = true;
                on_path[w] = true;
                path.push((w as u32, 0));
            }
        }
    }

    let mut all: Vec<(u32, u32)> = edges
        .iter()
        .zip(&turned)
        .filter(|&(_, &t)| !t)
        .map(|(&e, _)| e)
        .collect();
    all.extend(back.iter().map(|&e| {
        let (v, w) = edges[e as usize];
        (w, v)
    }));
    all
}

#[derive(Clone, Copy)]
struct Edge {
    v: u32,
    w: u32,
    minlen: i64,
    weight: i64,
}

const NONE: u32 = u32::MAX;

struct Simplex {
    edges: Vec<Edge>,
    /// The edges at each node, those coming in first.
    at: Adjacent,
    numbered: usize,
    rank: Vec<i64>,

    in_tree: Vec<bool>,
    /// The nodes of the tree, in the order JavaScript lists them.
    nodes: Vec<u32>,
    /// The edges of the tree, in the order they were added.
    tree: Vec<u32>,

    // The tree hung from its first node.
    parent: Vec<u32>,
    parent_edge: Vec<u32>,
    low: Vec<u32>,
    lim: Vec<u32>,
    cut: Vec<i64>,
    /// Parents before children.
    preorder: Vec<u32>,
    links: Vec<Vec<u32>>,
}

/// The rank of each node. They can start anywhere.
pub(super) fn ranks(nodes: usize, edges: &[(u32, u32)], numbered: usize) -> Vec<i64> {
    if nodes == 0 {
        return Vec::new();
    }
    // One more node points at all the others, which holds the graph together. Its edges weigh nothing.
    let root = nodes as u32;
    let all: Vec<Edge> = edges
        .iter()
        .map(|&(v, w)| Edge {
            v,
            w,
            minlen: 2,
            weight: 1,
        })
        .chain((0..root).map(|w| Edge {
            v: root,
            w,
            minlen: 1,
            weight: 0,
        }))
        .collect();
    let n = nodes + 1;
    let ids = || all.iter().enumerate().map(|(i, e)| (e, i as u32));
    let at = Adjacent::new(
        n,
        ids()
            .map(|(e, i)| (e.w, i))
            .chain(ids().map(|(e, i)| (e.v, i))),
    );
    let mut simplex = Simplex {
        edges: all,
        at,
        numbered,
        rank: vec![0; n],
        in_tree: vec![false; n],
        nodes: Vec::with_capacity(n),
        tree: Vec::with_capacity(n),
        parent: vec![NONE; n],
        parent_edge: vec![NONE; n],
        low: vec![0; n],
        lim: vec![0; n],
        cut: vec![0; n],
        preorder: Vec::with_capacity(n),
        links: vec![Vec::new(); n],
    };
    simplex.longest_path(root);
    simplex.feasible_tree();
    simplex.number();
    while let Some(leaving) = simplex
        .tree
        .iter()
        .position(|&e| simplex.cut[simplex.child(e) as usize] < 0)
    {
        let entering = simplex.enter_edge(simplex.tree[leaving]);
        simplex.tree.remove(leaving);
        simplex.tree.push(entering);
        simplex.number();
        simplex.update_ranks();
    }
    simplex.rank
}

impl Simplex {
    fn slack(&self, e: u32) -> i64 {
        let e = self.edges[e as usize];
        self.rank[e.w as usize] - self.rank[e.v as usize] - e.minlen
    }

    fn other(&self, e: u32, n: u32) -> u32 {
        let e = self.edges[e as usize];
        if e.v == n { e.w } else { e.v }
    }

    /// Ranks every node as low as it can go. Every node can be reached from `root`.
    fn longest_path(&mut self, root: u32) {
        let mut seen = vec![false; self.rank.len()];
        let mut path = vec![(root, 0usize)];
        seen[root as usize] = true;
        while let Some(&(v, next)) = path.last() {
            if let Some(&e) = self.at.of(v).get(next) {
                let top = path.len() - 1;
                path[top].1 += 1;
                let edge = self.edges[e as usize];
                if edge.v == v && !seen[edge.w as usize] {
                    seen[edge.w as usize] = true;
                    path.push((edge.w, 0));
                }
                continue;
            }
            self.rank[v as usize] = self
                .at
                .of(v)
                .iter()
                .map(|&e| self.edges[e as usize])
                .filter(|e| e.v == v)
                .map(|e| self.rank[e.w as usize] - e.minlen)
                .min()
                .unwrap_or(0);
            path.pop();
        }
    }

    fn add_node(&mut self, n: u32) {
        self.in_tree[n as usize] = true;
        if (n as usize) < self.numbered {
            let numbered = self.numbered as u32;
            let at = self.nodes.partition_point(|&m| m < numbered && m < n);
            self.nodes.insert(at, n);
        } else {
            self.nodes.push(n);
        }
    }

    /// Takes in every node that edges without slack reach.
    fn tighten(&mut self) {
        let mut path: Vec<(u32, usize)> = Vec::new();
        for start in self.nodes.clone() {
            path.push((start, 0));
            while let Some(&(v, next)) = path.last() {
                let Some(&e) = self.at.of(v).get(next) else {
                    path.pop();
                    continue;
                };
                let top = path.len() - 1;
                path[top].1 += 1;
                let w = self.other(e, v);
                if !self.in_tree[w as usize] && self.slack(e) == 0 {
                    self.add_node(w);
                    self.tree.push(e);
                    path.push((w, 0));
                }
            }
        }
    }

    /// Moves ranks until edges without slack join every node.
    fn feasible_tree(&mut self) {
        self.add_node(0);
        loop {
            self.tighten();
            if self.nodes.len() == self.rank.len() {
                break;
            }
            let mut best: Option<(i64, u32)> = None;
            for (i, e) in self.edges.iter().enumerate() {
                if self.in_tree[e.v as usize] != self.in_tree[e.w as usize] {
                    let slack = self.slack(i as u32);
                    if best.is_none_or(|(least, _)| slack < least) {
                        best = Some((slack, i as u32));
                    }
                }
            }
            let Some((slack, e)) = best else {
                break;
            };
            let delta = if self.in_tree[self.edges[e as usize].v as usize] {
                slack
            } else {
                -slack
            };
            for &n in &self.nodes {
                self.rank[n as usize] += delta;
            }
        }
    }

    /// The end of a tree edge that hangs from the other.
    fn child(&self, e: u32) -> u32 {
        let edge = self.edges[e as usize];
        if self.parent_edge[edge.v as usize] == e {
            edge.v
        } else {
            edge.w
        }
    }

    /// Hangs the tree from its first node, numbers it, and works out the cut values.
    fn number(&mut self) {
        for list in &mut self.links {
            list.clear();
        }
        for &e in &self.tree {
            let edge = self.edges[e as usize];
            self.links[edge.v as usize].push(e);
            self.links[edge.w as usize].push(e);
        }
        let root = self.nodes[0];
        self.preorder.clear();
        self.preorder.push(root);
        self.parent[root as usize] = NONE;
        self.parent_edge[root as usize] = NONE;
        let mut postorder = Vec::with_capacity(self.nodes.len());
        let mut counter = 1;
        self.low[root as usize] = counter;
        let mut path = vec![(root, 0usize)];
        while let Some(&(v, next)) = path.last() {
            if let Some(&e) = self.links[v as usize].get(next) {
                let top = path.len() - 1;
                path[top].1 += 1;
                if e == self.parent_edge[v as usize] {
                    continue;
                }
                let w = self.other(e, v);
                self.parent[w as usize] = v;
                self.parent_edge[w as usize] = e;
                self.low[w as usize] = counter;
                self.preorder.push(w);
                path.push((w, 0));
            } else {
                self.lim[v as usize] = counter;
                counter += 1;
                postorder.push(v);
                path.pop();
            }
        }
        // The root comes last and has no edge above it.
        postorder.pop();
        for child in postorder {
            self.cut[child as usize] = self.cut_value(child);
        }
    }

    fn cut_value(&self, child: u32) -> i64 {
        let parent = self.parent[child as usize];
        let above = self.edges[self.parent_edge[child as usize] as usize];
        let child_is_tail = above.v == child;
        let mut value = above.weight;
        for &e in self.at.of(child) {
            let edge = self.edges[e as usize];
            let other = self.other(e, child);
            if other == parent {
                continue;
            }
            let points_to_head = (edge.v == child) == child_is_tail;
            let sign = if points_to_head { 1 } else { -1 };
            value += sign * edge.weight;
            if self.parent_edge[other as usize] == e && self.parent[other as usize] == child {
                value -= sign * self.cut[other as usize];
            }
        }
        value
    }

    /// The edge with the least slack that can take the place of a tree edge.
    fn enter_edge(&self, leaving: u32) -> u32 {
        let Edge { v, w, .. } = self.edges[leaving as usize];
        let (tail, flip) = if self.lim[v as usize] > self.lim[w as usize] {
            (w, true)
        } else {
            (v, false)
        };
        let (low, lim) = (self.low[tail as usize], self.lim[tail as usize]);
        let below = |n: u32| (low..=lim).contains(&self.lim[n as usize]);
        let mut best: Option<(i64, u32)> = None;
        for (i, e) in self.edges.iter().enumerate() {
            if flip == below(e.v) && flip != below(e.w) {
                let slack = self.slack(i as u32);
                if best.is_none_or(|(least, _)| slack < least) {
                    best = Some((slack, i as u32));
                }
            }
        }
        // There is one while the cut value is below zero.
        best.map_or(leaving, |(_, e)| e)
    }

    fn update_ranks(&mut self) {
        for i in 1..self.preorder.len() {
            let v = self.preorder[i] as usize;
            let edge = self.edges[self.parent_edge[v] as usize];
            let base = self.rank[self.parent[v] as usize];
            self.rank[v] = if edge.v as usize == v {
                base - edge.minlen
            } else {
                base + edge.minlen
            };
        }
    }
}
