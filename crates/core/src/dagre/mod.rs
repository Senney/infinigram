//! The parts of dagre 3.1.5 that `layout` uses: a layered layout of plain boxes and unlabelled arrows.
//! Ported under the MIT licence in `LICENSE`, beside this file.
//!
//! Nodes are numbers, in the order they were added. Where the original depends on the order of the keys of a
//! JavaScript object, that order is kept, because the result depends on it. JavaScript puts keys that are
//! whole numbers first, so the caller says how many such nodes it put at the front (`numbered`).
//!
//! Left out, as they cannot change where a node goes here: compound graphs (no node has children), edge labels
//! (no edge has a size, so no label gets a place), self edges (none are added), the other rankers, the line
//! drawn for each edge, and `removeEmptyRanks` (nothing is nested, so it removes nothing). Still here are the
//! halved rank gap and doubled edge length that dagre makes room for labels with.

mod order;
mod position;
mod rank;

/// Ranks run left to right, or top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dir {
    LeftRight,
    TopBottom,
}

/// The neighbours of each node, in the order their edges were added.
struct Adjacent {
    start: Vec<u32>,
    to: Vec<u32>,
}

impl Adjacent {
    /// `pairs` are a node and one neighbour of it.
    fn new(nodes: usize, pairs: impl Iterator<Item = (u32, u32)> + Clone) -> Self {
        let mut start = vec![0u32; nodes + 1];
        for (n, _) in pairs.clone() {
            start[n as usize + 1] += 1;
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let mut at = start.clone();
        let mut to = vec![0; start[nodes] as usize];
        for (n, other) in pairs {
            to[at[n as usize] as usize] = other;
            at[n as usize] += 1;
        }
        Adjacent { start, to }
    }

    fn of(&self, n: u32) -> &[u32] {
        &self.to[self.start[n as usize] as usize..self.start[n as usize + 1] as usize]
    }
}

/// The graph once every edge goes from one rank to the next. The nodes given come first, then the stand-ins
/// that long edges pass through.
struct Layered {
    real: usize,
    numbered: usize,
    rank: Vec<u32>,
    pred: Adjacent,
    succ: Adjacent,
}

impl Layered {
    fn len(&self) -> usize {
        self.rank.len()
    }

    fn is_dummy(&self, n: u32) -> bool {
        n as usize >= self.real
    }
}

/// A graph whose ranks and orders are settled. These do not depend on the sizes or the direction, so one of
/// these serves both directions.
pub(crate) struct Ordered {
    graph: Layered,
    layers: Vec<Vec<u32>>,
    alignments: [position::Alignment; 4],
}

/// Where the nodes go: their middles, and the size of the whole.
pub(crate) struct Placement {
    pub at: Vec<(f64, f64)>,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only the recorded calls of dagre are compared by it"
        )
    )]
    pub width: f64,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "only the recorded calls of dagre are compared by it"
        )
    )]
    pub height: f64,
}

/// Ranks the nodes and orders each rank. No edge may join a node to itself, and no two edges may join the same
/// pair of nodes, either way round.
pub(crate) fn order(nodes: usize, edges: &[(u32, u32)], numbered: usize) -> Ordered {
    let edges = rank::acyclic(nodes, edges);
    let ranks = rank::ranks(nodes, &edges, numbered);
    let graph = normalize(nodes, &edges, &ranks, numbered);
    let layers = order::order(&graph);
    let alignments = position::alignments(&graph, &layers);
    Ordered {
        graph,
        layers,
        alignments,
    }
}

/// Puts a stand-in node on every rank that an edge passes.
fn normalize(real: usize, edges: &[(u32, u32)], ranks: &[i64], numbered: usize) -> Layered {
    let low = ranks[..real].iter().copied().min().unwrap_or(0);
    let mut rank: Vec<u32> = ranks[..real].iter().map(|&r| (r - low) as u32).collect();
    // Edges that need no stand-in keep their place. The pieces of the others follow them.
    let mut short = Vec::new();
    let mut pieces = Vec::new();
    for &(mut v, w) in edges {
        let (from, to) = (rank[v as usize], rank[w as usize]);
        if to == from + 1 {
            short.push((v, w));
            continue;
        }
        for r in from + 1..to {
            let dummy = rank.len() as u32;
            rank.push(r);
            pieces.push((v, dummy));
            v = dummy;
        }
        pieces.push((v, w));
    }
    short.append(&mut pieces);
    let pred = Adjacent::new(rank.len(), short.iter().map(|&(v, w)| (w, v)));
    let succ = Adjacent::new(rank.len(), short.iter().copied());
    Layered {
        real,
        numbered,
        rank,
        pred,
        succ,
    }
}

impl Ordered {
    /// Gives each node its place. `sizes` are the widths and heights of the nodes; `nodesep` and `ranksep`
    /// are the gaps between neighbours in a rank and between ranks.
    pub fn place(&self, sizes: &[(f64, f64)], dir: Dir, nodesep: f64, ranksep: f64) -> Placement {
        let across = dir == Dir::LeftRight;
        // Across the ranks, and along them.
        let size = |n: usize| {
            let (w, h) = sizes.get(n).copied().unwrap_or((0.0, 0.0));
            if across { (h, w) } else { (w, h) }
        };
        let breadth: Vec<f64> = (0..self.graph.len()).map(|n| size(n).0).collect();
        let x = position::breadthwise(&self.graph, &self.alignments, &breadth, nodesep);
        let mut y = vec![0.0; self.graph.len()];
        let mut top = 0.0;
        for layer in &self.layers {
            let tall = layer
                .iter()
                .fold(0.0, |most: f64, &n| most.max(size(n as usize).1));
            for &n in layer {
                y[n as usize] = top + tall / 2.0;
            }
            top += tall + ranksep / 2.0;
        }

        let mut at: Vec<(f64, f64)> = (0..self.graph.real)
            .map(|n| if across { (y[n], x[n]) } else { (x[n], y[n]) })
            .collect();
        let (mut x0, mut x1) = (f64::INFINITY, 0.0f64);
        let (mut y0, mut y1) = (f64::INFINITY, 0.0f64);
        for (&(x, y), &(w, h)) in at.iter().zip(sizes) {
            x0 = x0.min(x - w / 2.0);
            x1 = x1.max(x + w / 2.0);
            y0 = y0.min(y - h / 2.0);
            y1 = y1.max(y + h / 2.0);
        }
        for p in &mut at {
            p.0 -= x0;
            p.1 -= y0;
        }
        Placement {
            at,
            width: x1 - x0,
            height: y1 - y0,
        }
    }
}

#[cfg(test)]
mod tests;
