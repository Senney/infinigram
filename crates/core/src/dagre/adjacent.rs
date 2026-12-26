//! Who is next to whom.

/// The neighbours of each node, in the order their edges were added.
pub(super) struct Adjacent {
    start: Vec<u32>,
    to: Vec<u32>,
}

impl Adjacent {
    /// `pairs` are a node and one neighbour of it.
    pub(super) fn new(nodes: usize, pairs: impl Iterator<Item = (u32, u32)> + Clone) -> Self {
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
        Self { start, to }
    }

    pub(super) fn of(&self, n: u32) -> &[u32] {
        &self.to[self.start[n as usize] as usize..self.start[n as usize + 1] as usize]
    }
}
