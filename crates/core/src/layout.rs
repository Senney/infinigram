//! Automatic layout.

use std::cmp::Ordering;
use std::collections::HashSet;

use foldhash::fast::FixedState;
use infinigram_draw::Size;

use crate::dagre::{self, Dir};

/// The top left corner of one item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
}

/// Two items that an arrow joins, by their places in the list of sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// The one it starts at.
    pub from: usize,
    /// The one it ends at.
    pub to: usize,
}

/// Where everything goes. The top left corner of the whole is at 0, 0.
#[derive(Debug, Clone)]
pub struct Plan {
    /// In the order of the sizes given.
    pub at: Vec<Placed>,
    /// Width of the whole.
    pub w: f64,
    /// Height of the whole.
    pub h: f64,
}

/// Places for some of the items, and the size they take.
struct Part {
    at: Vec<Placed>,
    w: f64,
    h: f64,
}

/// One of the arrangements to choose from: a flow, and the rows under it.
struct Try {
    flow: usize,
    under: Vec<Placed>,
    down: f64,
    w: f64,
    h: f64,
}

/// Which way linked items flow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    /// Left to right.
    Across,
    /// Left to right or top to bottom, whichever suits the shape asked for.
    ByShape,
}

/// Places linked items in the direction of their arrows, and the rest in rows underneath.
///
/// `links` join the items of `sizes` by their place in that list; a link to a place that is not there is ignored.
/// `aspect` is width over height, usually 1.4.
#[must_use]
pub fn arrange(sizes: &[Size], links: &[Link], aspect: f64, direction: Direction) -> Plan {
    arrange_numbered(sizes, links, aspect, direction, &[])
}

/// `arrange`, for items whose ids are whole numbers: `numbers` has the number of each, or nothing. The
/// TypeScript app hands those to dagre in the order of their numbers, ahead of the others, which can change
/// the result. An empty list means no item has one.
pub(crate) fn arrange_numbered(
    sizes: &[Size],
    links: &[Link],
    aspect: f64,
    direction: Direction,
    numbers: &[Option<u32>],
) -> Plan {
    let n = sizes.len();
    if n == 0 {
        return Plan {
            at: Vec::new(),
            w: 0.0,
            h: 0.0,
        };
    }
    let gap = sizes.iter().fold(0.0, |s, &Size { w, h }| s + w.min(h)) / n as f64 * 0.45;
    let real: Vec<Link> = links
        .iter()
        .copied()
        .filter(|&Link { from: a, to: b }| a != b && a < n && b < n)
        .collect();
    let mut linked = vec![false; n];
    for &Link { from: a, to: b } in &real {
        linked[a] = true;
        linked[b] = true;
    }
    let (joined, loose): (Vec<usize>, Vec<usize>) = (0..n).partition(|&i| linked[i]);
    let pick = |list: &[usize]| list.iter().map(|&i| sizes[i]).collect::<Vec<_>>();
    let (joined_sizes, loose_sizes) = (pick(&joined), pick(&loose));
    // Smaller means it fits the space at a larger size.
    let spare = |w: f64, h: f64| w.max(h * aspect);

    let mut flows = Vec::new();
    if joined.is_empty() {
        flows.push(Part {
            at: Vec::new(),
            w: 0.0,
            h: 0.0,
        });
    } else {
        let graph = Flow::new(n, &joined, &real, numbers);
        let wide = graph.place(&joined_sizes, Dir::LeftRight, gap);
        let down = (direction == Direction::ByShape)
            .then(|| graph.place(&joined_sizes, Dir::TopBottom, gap));
        let folds: Vec<Part> = if wide.w > wide.h * aspect * 1.6 {
            [2, 3]
                .iter()
                .filter_map(|&bands| fold(&joined_sizes, &wide, bands, gap))
                .collect()
        } else {
            Vec::new()
        };
        flows.push(wide);
        flows.extend(down);
        flows.extend(folds);
    }

    let area = sizes
        .iter()
        .fold(0.0, |s, &Size { w, h }| s + (w + gap) * (h + gap));
    let mut tries = Vec::new();
    for (flow, top) in flows.iter().enumerate() {
        if loose.is_empty() {
            tries.push(Try {
                flow,
                under: Vec::new(),
                down: 0.0,
                w: top.w,
                h: top.h,
            });
            continue;
        }
        let side = (area * aspect).sqrt();
        for width in [top.w.max(side), side * 1.3, side * 0.8] {
            let under = rows(&loose_sizes, width.max(top.w), gap);
            let down = if joined.is_empty() {
                0.0
            } else {
                top.h + gap * 1.2
            };
            tries.push(Try {
                flow,
                under: under.at,
                down,
                w: top.w.max(under.w),
                h: down + under.h,
            });
        }
    }
    let Some(best) = tries.into_iter().reduce(|a, b| {
        if spare(b.w, b.h) < spare(a.w, a.h) * 0.9 {
            b
        } else {
            a
        }
    }) else {
        unreachable!("there is a flow, and each gives a try");
    };

    let mut at = vec![Placed { x: 0.0, y: 0.0 }; n];
    for (&i, &p) in joined.iter().zip(&flows[best.flow].at) {
        at[i] = p;
    }
    for (&i, &p) in loose.iter().zip(&best.under) {
        at[i] = Placed {
            x: p.x,
            y: p.y + best.down,
        };
    }
    Plan {
        at,
        w: best.w,
        h: best.h,
    }
}

/// The linked items as dagre gets them.
struct Flow {
    graph: dagre::Ordered,
    /// The node that each linked item is, in the order of the items.
    node: Vec<usize>,
}

impl Flow {
    fn new(items: usize, joined: &[usize], links: &[Link], numbers: &[Option<u32>]) -> Self {
        // Nodes are added in the order of the items, except that numbered ones come first.
        let number = |i: usize| numbers.get(i).copied().flatten();
        let mut order: Vec<usize> = (0..joined.len()).collect();
        let numbered = joined.iter().filter(|&&i| number(i).is_some()).count();
        if numbered > 0 {
            order.sort_by_key(|&k| number(joined[k]).map_or((true, 0), |v| (false, v)));
        }
        let mut node = vec![0; joined.len()];
        let mut of_item = vec![0; items];
        for (at, &k) in order.iter().enumerate() {
            node[k] = at;
            of_item[joined[k]] = at as u32;
        }
        // One edge for each pair, pointing the way the first link between them does.
        let mut seen = HashSet::with_capacity_and_hasher(links.len(), FixedState::default());
        let edges: Vec<(u32, u32)> = links
            .iter()
            .map(|&Link { from, to }| (of_item[from], of_item[to]))
            .filter(|&(a, b)| seen.insert((a.min(b), a.max(b))))
            .collect();
        Self {
            graph: dagre::order(joined.len(), &edges, numbered),
            node,
        }
    }

    fn place(&self, sizes: &[Size], dir: Dir, gap: f64) -> Part {
        let mut by_node = vec![(0.0, 0.0); sizes.len()];
        for (&size, &node) in sizes.iter().zip(&self.node) {
            by_node[node] = (size.w, size.h);
        }
        let placed = self.graph.place(&by_node, dir, gap * 0.7, gap * 1.2);
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut at: Vec<Placed> = sizes
            .iter()
            .zip(&self.node)
            .map(|(&Size { w, h }, &node)| {
                let (cx, cy) = placed.at[node];
                let p = Placed {
                    x: cx - w / 2.0,
                    y: cy - h / 2.0,
                };
                x0 = x0.min(p.x);
                y0 = y0.min(p.y);
                x1 = x1.max(p.x + w);
                y1 = y1.max(p.y + h);
                p
            })
            .collect();
        for p in &mut at {
            p.x -= x0;
            p.y -= y0;
        }
        Part {
            at,
            w: x1 - x0,
            h: y1 - y0,
        }
    }
}

/// Folds a long left-to-right layout into bands that run back and forth, so it fills the space instead of a
/// thin strip.
fn fold(sizes: &[Size], flat: &Part, bands: usize, gap: f64) -> Option<Part> {
    let middle = |i: usize| flat.at[i].x + sizes[i].w / 2.0;
    let mut sorted: Vec<usize> = (0..sizes.len()).collect();
    sorted.sort_by(|&a, &b| middle(a).partial_cmp(&middle(b)).unwrap_or(Ordering::Equal));
    // Where each column begins in `sorted`, and the end.
    let mut columns: Vec<usize> = Vec::new();
    for (k, &i) in sorted.iter().enumerate() {
        if columns
            .last()
            .is_none_or(|&first| (middle(sorted[first]) - middle(i)).abs() >= 1.0)
        {
            columns.push(k);
        }
    }
    let count = columns.len();
    if count < bands * 2 {
        return None;
    }
    columns.push(sorted.len());
    let per = count.div_ceil(bands);
    let wide = sizes.iter().fold(f64::NEG_INFINITY, |m, s| m.max(s.w)) + gap * 1.2;
    let mut at = vec![Placed { x: 0.0, y: 0.0 }; sizes.len()];
    let mut y = 0.0;
    for b in 0..bands {
        let first = b * per;
        let last = ((b + 1) * per).min(count);
        if first >= last {
            break;
        }
        let band = &sorted[columns[first]..columns[last]];
        let top = band.iter().fold(f64::INFINITY, |m, &i| m.min(flat.at[i].y));
        let bottom = band
            .iter()
            .fold(f64::NEG_INFINITY, |m, &i| m.max(flat.at[i].y + sizes[i].h));
        for c in 0..last - first {
            let slot = if b % 2 == 1 { per - 1 - c } else { c };
            for &i in &sorted[columns[first + c]..columns[first + c + 1]] {
                at[i] = Placed {
                    x: slot as f64 * wide + (wide - gap * 1.2 - sizes[i].w) / 2.0,
                    y: y + flat.at[i].y - top,
                };
            }
        }
        y += bottom - top + gap * 1.2;
    }
    let left = at.iter().fold(f64::INFINITY, |m, p| m.min(p.x));
    for p in &mut at {
        p.x -= left;
    }
    let w = at
        .iter()
        .zip(sizes)
        .fold(f64::NEG_INFINITY, |m, (p, s)| m.max(p.x + s.w));
    Some(Part {
        at,
        w,
        h: y - gap * 1.2,
    })
}

/// Rows of items, filled left to right up to a width.
fn rows(sizes: &[Size], width: f64, gap: f64) -> Part {
    let (mut x, mut y, mut tall, mut wide) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let at = sizes
        .iter()
        .map(|&Size { w, h }| {
            if x > 0.0 && x + w > width {
                x = 0.0;
                y += tall + gap;
                tall = 0.0;
            }
            let p = Placed { x, y };
            x += w + gap;
            tall = tall.max(h);
            wide = wide.max(x - gap);
            p
        })
        .collect();
    Part {
        at,
        w: wide,
        h: y + tall,
    }
}
