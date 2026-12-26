//! Which pieces are in one set.

/// Which pieces are in one set, as a forest.
pub(super) struct Sets {
    pub(super) parent: Vec<u32>,
    /// Set for a root when its set grew in this round.
    pub(super) grew: Vec<bool>,
    pub(super) joined: bool,
}

impl Sets {
    pub(super) fn new(n: usize) -> Self {
        Self {
            parent: (0..n as u32).collect(),
            grew: vec![false; n],
            joined: false,
        }
    }

    pub(super) fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] as usize != i {
            self.parent[i] = self.parent[self.parent[i] as usize];
            i = self.parent[i] as usize;
        }
        i
    }

    pub(super) fn join(&mut self, i: usize, j: usize) {
        let (p, q) = (self.find(i), self.find(j));
        if p != q {
            self.parent[p] = q as u32;
            self.grew[q] = true;
            self.joined = true;
        }
    }
}

/// A piece in the order of one round, with what the search needs beside it.
#[derive(Clone, Copy, Default)]
pub(super) struct Item {
    /// Where it is across.
    pub(super) across: f64,
    pub(super) lo: f64,
    pub(super) hi: f64,
    pub(super) strand: u32,
    pub(super) piece: u32,
}
