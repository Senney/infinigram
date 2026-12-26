//! Places along each rank: dagre's `position/bk`.
//!
//! Which nodes line up does not depend on their sizes, so that is worked out once, as four alignments.

use std::collections::HashSet;

use foldhash::fast::FixedState;

use super::{Adjacent, Layered, sweep};

/// The gap beside a stand-in node.
const EDGE_SEP: f64 = 20.0;

/// One way of lining nodes up into blocks, and which block has to stay left of which.
pub(super) struct Alignment {
    /// The first node of each node's block.
    root: Vec<u32>,
    /// The blocks, each before all that are right of it.
    blocks: Vec<u32>,
    /// The links of block `b` are those of `after` from `start[b]` to `start[b + 1]`.
    start: Vec<u32>,
    after: Vec<Link>,
    right_to_left: bool,
}

/// Says that one block has to stay left of another, because two of their nodes are neighbours in a rank.
#[derive(Clone, Copy, Default)]
struct Link {
    /// The block on the right.
    block: u32,
    /// The node of the left block.
    left: u32,
    /// The node of the right block.
    right: u32,
}

/// Up-left, up-right, down-left and down-right.
pub(super) fn alignments(graph: &Layered, layers: &[Vec<u32>]) -> [Alignment; 4] {
    let conflicts = conflicts(graph, layers);
    [(false, false), (false, true), (true, false), (true, true)].map(|(down, right)| {
        let mut turned: Vec<Vec<u32>> = layers.to_vec();
        if down {
            turned.reverse();
        }
        if right {
            for layer in &mut turned {
                layer.reverse();
            }
        }
        let near = if down { &graph.succ } else { &graph.pred };
        align(graph, &turned, near, &conflicts, right)
    })
}

fn pair(a: u32, b: u32) -> (u32, u32) {
    (a.min(b), a.max(b))
}

/// The edges that cross an edge between two stand-ins, which is better kept straight.
fn conflicts(graph: &Layered, layers: &[Vec<u32>]) -> HashSet<(u32, u32), FixedState> {
    let mut place = vec![0; graph.len()];
    sweep::places(layers, &mut place);
    let mut found = HashSet::default();
    for two in layers.windows(2) {
        let (above, layer) = (&two[0], &two[1]);
        // The last place above that an inner segment came from, and how far this rank has been checked.
        let mut k0 = 0;
        let mut checked = 0;
        for (i, &v) in layer.iter().enumerate() {
            let inner = graph
                .is_dummy(v)
                .then(|| graph.pred.of(v).iter().find(|&&u| graph.is_dummy(u)))
                .flatten();
            if inner.is_none() && i != layer.len() - 1 {
                continue;
            }
            let k1 = inner.map_or(above.len() as u32, |&w| place[w as usize]);
            for &n in &layer[checked..=i] {
                for &u in graph.pred.of(n) {
                    let at = place[u as usize];
                    if (at < k0 || k1 < at) && !(graph.is_dummy(u) && graph.is_dummy(n)) {
                        found.insert(pair(u, n));
                    }
                }
            }
            checked = i + 1;
            k0 = k1;
        }
    }
    found
}

/// Lines each node up with a middle neighbour in the rank before, where that crosses no earlier choice.
fn align(
    graph: &Layered,
    layers: &[Vec<u32>],
    near: &Adjacent,
    conflicts: &HashSet<(u32, u32), FixedState>,
    right_to_left: bool,
) -> Alignment {
    let n = graph.len();
    let mut root: Vec<u32> = (0..n as u32).collect();
    let mut aligned = root.clone();
    let mut place = vec![0; n];
    sweep::places(layers, &mut place);
    let mut middle: Vec<(u32, u32)> = Vec::new();
    for layer in layers {
        let mut previous = None;
        for &v in layer {
            middle.clear();
            middle.extend(near.of(v).iter().map(|&w| (place[w as usize], w)));
            if middle.is_empty() {
                continue;
            }
            middle.sort_unstable();
            for &(at, w) in &middle[(middle.len() - 1) / 2..=middle.len() / 2] {
                if aligned[v as usize] == v
                    && previous.is_none_or(|p| p < at)
                    && !conflicts.contains(&pair(v, w))
                {
                    aligned[w as usize] = v;
                    root[v as usize] = root[w as usize];
                    aligned[v as usize] = root[v as usize];
                    previous = Some(at);
                }
            }
        }
    }

    let neighbours = || {
        layers.iter().flat_map(|layer| {
            layer.windows(2).map(|two| {
                let link = Link {
                    block: root[two[1] as usize],
                    left: two[0],
                    right: two[1],
                };
                (root[two[0] as usize], link)
            })
        })
    };
    let mut start = vec![0u32; n + 1];
    let mut waiting = vec![0u32; n];
    for (from, link) in neighbours() {
        start[from as usize + 1] += 1;
        waiting[link.block as usize] += 1;
    }
    for i in 1..start.len() {
        start[i] += start[i - 1];
    }
    let mut at = start.clone();
    let mut after = vec![Link::default(); start[n] as usize];
    for (from, link) in neighbours() {
        after[at[from as usize] as usize] = link;
        at[from as usize] += 1;
    }
    let mut blocks: Vec<u32> = (0..n as u32)
        .filter(|&v| root[v as usize] == v && waiting[v as usize] == 0)
        .collect();
    let mut i = 0;
    while let Some(&b) = blocks.get(i) {
        i += 1;
        for link in &after[start[b as usize] as usize..start[b as usize + 1] as usize] {
            waiting[link.block as usize] -= 1;
            if waiting[link.block as usize] == 0 {
                blocks.push(link.block);
            }
        }
    }

    Alignment {
        root,
        blocks,
        start,
        after,
        right_to_left,
    }
}

/// Packs the blocks as far left as they go, then moves those with room to the right.
fn compact(graph: &Layered, a: &Alignment, breadth: &[f64], node_sep: f64) -> Vec<f64> {
    let gap = |n: u32| {
        if graph.is_dummy(n) {
            EDGE_SEP
        } else {
            node_sep
        }
    };
    // From the middle of `left` to the middle of `right`.
    let apart = |left: u32, right: u32| {
        breadth[right as usize] / 2.0
            + gap(right) / 2.0
            + gap(left) / 2.0
            + breadth[left as usize] / 2.0
    };
    let after = |b: u32| &a.after[a.start[b as usize] as usize..a.start[b as usize + 1] as usize];
    let mut x = vec![0.0f64; graph.len()];
    for &b in &a.blocks {
        for &Link { block, left, right } in after(b) {
            x[block as usize] = x[block as usize].max(x[b as usize] + apart(left, right));
        }
    }
    for &b in a.blocks.iter().rev() {
        let room = after(b).iter().fold(f64::INFINITY, |least, link| {
            least.min(x[link.block as usize] - apart(link.left, link.right))
        });
        if room != f64::INFINITY {
            x[b as usize] = x[b as usize].max(room);
        }
    }
    let sign = if a.right_to_left { -1.0 } else { 1.0 };
    a.root.iter().map(|&r| sign * x[r as usize]).collect()
}

fn range(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
        (low.min(v), high.max(v))
    })
}

/// The place of each node along its rank: the four alignments, shifted onto the narrowest, and for each node
/// the mean of its two middle places.
#[expect(
    clippy::manual_midpoint,
    reason = "midpoint rounds differently at the ends of the range"
)]
pub(super) fn breadthwise(
    graph: &Layered,
    alignments: &[Alignment; 4],
    breadth: &[f64],
    node_sep: f64,
) -> Vec<f64> {
    let mut all = alignments
        .each_ref()
        .map(|a| compact(graph, a, breadth, node_sep));
    let mut narrowest = 0;
    let mut width = f64::INFINITY;
    for (i, xs) in all.iter().enumerate() {
        let (low, _) = range(xs.iter().zip(breadth).map(|(x, w)| x - w / 2.0));
        let (_, high) = range(xs.iter().zip(breadth).map(|(x, w)| x + w / 2.0));
        if high - low < width {
            width = high - low;
            narrowest = i;
        }
    }
    let (low, high) = range(all[narrowest].iter().copied());
    for (i, xs) in all.iter_mut().enumerate() {
        if i == narrowest {
            continue;
        }
        let (own_low, own_high) = range(xs.iter().copied());
        let delta = if alignments[i].right_to_left {
            high - own_high
        } else {
            low - own_low
        };
        if delta != 0.0 {
            for x in xs {
                *x += delta;
            }
        }
    }
    (0..graph.len())
        .map(|n| {
            let mut four = all.each_ref().map(|xs| xs[n]);
            four.sort_unstable_by(f64::total_cmp);
            (four[1] + four[2]) / 2.0
        })
        .collect()
}
