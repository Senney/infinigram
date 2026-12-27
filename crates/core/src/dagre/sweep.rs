//! The order of the nodes in each rank, to cross few edges: dagre's `order`.

use std::mem;

use super::{Adjacent, Layered};

/// The nodes of each rank, from the first place to the last.
pub(super) fn order(graph: &Layered) -> Vec<Vec<u32>> {
    let ranks = graph.rank.iter().max().map_or(0, |&r| r as usize + 1);
    // The nodes of each rank in the order they were added.
    let mut added: Vec<Vec<u32>> = vec![Vec::new(); ranks];
    for n in 0..graph.len() as u32 {
        added[graph.rank[n as usize] as usize].push(n);
    }
    let mut place = vec![0u32; graph.len()];
    let mut layers = first_order(graph, &added);
    places(&layers, &mut place);

    let mut best = layers.clone();
    let mut least = u64::MAX;
    let mut sweep = Sweep::default();
    let mut without_better = 0;
    let mut i = 0;
    while without_better < 4 {
        let down = i % 2 == 1;
        let bias_right = i % 4 >= 2;
        for k in 0..ranks.saturating_sub(usize::from(down)) {
            let r = if down { k + 1 } else { ranks - 1 - k };
            let near = if down { &graph.pred } else { &graph.succ };
            sweep.sort(&added[r], near, &mut place, bias_right);
        }
        for (layer, nodes) in layers.iter_mut().zip(&added) {
            for &n in nodes {
                layer[place[n as usize] as usize] = n;
            }
        }
        let crossings = sweep.crossings(graph, &layers, &place);
        if crossings < least {
            without_better = 0;
            least = crossings;
        }
        if crossings == least {
            best.clone_from(&layers);
        }
        i += 1;
        without_better += 1;
    }
    best
}

/// Writes down where in its rank each node is.
pub(super) fn places(layers: &[Vec<u32>], place: &mut [u32]) {
    for layer in layers {
        for (i, &n) in layer.iter().enumerate() {
            place[n as usize] = i as u32;
        }
    }
}

/// Nodes in the order a walk down the edges first reaches them, starting from the lowest ranks.
fn first_order(graph: &Layered, added: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let mut layers: Vec<Vec<u32>> = added.iter().map(|l| Vec::with_capacity(l.len())).collect();
    let mut visited = vec![false; graph.len()];
    let mut stack = Vec::new();
    let mut next = Vec::new();
    for &start in added.iter().flatten() {
        stack.push(start);
        while let Some(v) = stack.pop() {
            if mem::replace(&mut visited[v as usize], true) {
                continue;
            }
            layers[graph.rank[v as usize] as usize].push(v);
            next.clear();
            next.extend_from_slice(graph.succ.of(v));
            if graph.numbered > 0 {
                next.sort_by_key(|&n| (n as usize).min(graph.numbered));
            }
            stack.extend(next.iter().rev());
        }
    }
    layers
}

/// A node whose neighbours say where it goes.
struct Pulled {
    /// The mean place of its neighbours.
    mean: f64,
    /// Its place in the rank as added, which settles ties.
    added: u32,
    node: u32,
}

/// A node with no neighbours, which keeps the place it was added at.
struct Loose {
    added: u32,
    node: u32,
}

/// Room that is used again for every rank.
#[derive(Default)]
struct Sweep {
    pulled: Vec<Pulled>,
    loose: Vec<Loose>,
    south: Vec<u32>,
    sums: Vec<u64>,
}

impl Sweep {
    /// Orders one rank by where the neighbours in the rank before are. Nodes with none keep their number.
    fn sort(&mut self, nodes: &[u32], near: &Adjacent, place: &mut [u32], bias_right: bool) {
        self.pulled.clear();
        self.loose.clear();
        for (i, &n) in nodes.iter().enumerate() {
            let near = near.of(n);
            if near.is_empty() {
                self.loose.push(Loose {
                    added: i as u32,
                    node: n,
                });
            } else {
                let sum: u64 = near.iter().map(|&u| u64::from(place[u as usize])).sum();
                self.pulled.push(Pulled {
                    mean: sum as f64 / near.len() as f64,
                    added: i as u32,
                    node: n,
                });
            }
        }
        self.pulled.sort_unstable_by(|a, b| {
            let tie = if bias_right {
                b.added.cmp(&a.added)
            } else {
                a.added.cmp(&b.added)
            };
            a.mean.total_cmp(&b.mean).then(tie)
        });

        let mut loose = self.loose.iter().peekable();
        let mut at = 0;
        let mut fill = |at: &mut u32, place: &mut [u32]| {
            while let Some(next) = loose.next_if(|next| next.added <= *at) {
                place[next.node as usize] = *at;
                *at += 1;
            }
        };
        fill(&mut at, place);
        for next in &self.pulled {
            place[next.node as usize] = at;
            at += 1;
            fill(&mut at, place);
        }
    }

    /// How many pairs of edges cross.
    fn crossings(&mut self, graph: &Layered, layers: &[Vec<u32>], place: &[u32]) -> u64 {
        let mut total = 0;
        for pair in layers.windows(2) {
            let first = pair[1].len().next_power_of_two();
            self.sums.clear();
            self.sums.resize(2 * first - 1, 0);
            for &v in &pair[0] {
                self.south.clear();
                self.south
                    .extend(graph.succ.of(v).iter().map(|&w| place[w as usize]));
                self.south.sort_unstable();
                for &at in &self.south {
                    let mut i = at as usize + first - 1;
                    self.sums[i] += 1;
                    while i > 0 {
                        if i % 2 == 1 {
                            total += self.sums[i + 1];
                        }
                        i = (i - 1) / 2;
                        self.sums[i] += 1;
                    }
                }
            }
        }
        total
    }
}
