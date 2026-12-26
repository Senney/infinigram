//! The graph with stand-in nodes for long edges.

use super::Adjacent;

/// The graph once every edge goes from one rank to the next. The nodes given come first, then the stand-ins
/// that long edges pass through.
pub(super) struct Layered {
    pub real: usize,
    pub numbered: usize,
    pub rank: Vec<u32>,
    pub pred: Adjacent,
    pub succ: Adjacent,
}

impl Layered {
    pub(super) fn len(&self) -> usize {
        self.rank.len()
    }

    pub(super) fn is_dummy(&self, n: u32) -> bool {
        n as usize >= self.real
    }
}

/// Puts a stand-in node on every rank that an edge passes.
pub(super) fn normalize(
    real: usize,
    edges: &[(u32, u32)],
    ranks: &[i64],
    numbered: usize,
) -> Layered {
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
