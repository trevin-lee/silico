//! Things numbered from 0 joined into groups, two at a time: a union-find over their numbers.

/// Which group each is in.
pub(crate) struct Joined {
    parent: Vec<u32>,
}

impl Joined {
    /// `count` things, each alone.
    pub(crate) fn new(count: usize) -> Self {
        Self {
            parent: (0..count as u32).collect(),
        }
    }

    /// The least of the group `n` is in.
    pub(crate) fn find(&mut self, mut n: u32) -> u32 {
        while self.parent[n as usize] != n {
            let up = self.parent[self.parent[n as usize] as usize];
            self.parent[n as usize] = up;
            n = up;
        }
        n
    }

    /// Joins `a`'s group and `b`'s, the lower root the root, so each group's root is its least
    /// and the result doesn't depend on the order joined.
    pub(crate) fn union(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        let (low, high) = (a.min(b), a.max(b));
        self.parent[high as usize] = low;
    }
}
