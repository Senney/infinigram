//! What dagre is asked: first to rank and order a graph, then to place it.

use super::{Layered, layered, position, rank, sweep};

/// Ranks run left to right, or top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Dir {
    LeftRight,
    TopBottom,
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
    let graph = layered::normalize(nodes, &edges, &ranks, numbered);
    let layers = sweep::order(&graph);
    let alignments = position::alignments(&graph, &layers);
    Ordered {
        graph,
        layers,
        alignments,
    }
}

impl Ordered {
    /// Gives each node its place. `sizes` are the widths and heights of the nodes; `nodesep` and `ranksep`
    /// are the gaps between neighbours in a rank and between ranks.
    pub(crate) fn place(
        &self,
        sizes: &[(f64, f64)],
        dir: Dir,
        nodesep: f64,
        ranksep: f64,
    ) -> Placement {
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
