//! What forces come to together (docs/design/simulation.md, section 7.5).

use silico_protocol::vec3::{cross, sub};

/// The sum of some forces, and what they turn by about any point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Wrench {
    /// In newtons.
    pub force: [f64; 3],
    /// About the origin, in newton-millimetres.
    turning: [f64; 3],
}

impl Wrench {
    /// The forces' moment about the point `about`, in newton-millimetres. Every wrench's about
    /// one point add as their forces do.
    pub fn moment(&self, about: [f64; 3]) -> [f64; 3] {
        sub(self.turning, cross(about, self.force))
    }

    /// Adds `force`, acting `at` a point.
    pub(super) fn add(&mut self, at: [f64; 3], force: [f64; 3]) {
        self.join(&Self {
            force,
            turning: cross(at, force),
        });
    }

    /// Adds all that `other` sums.
    pub(super) fn join(&mut self, other: &Self) {
        for axis in 0..3 {
            self.force[axis] += other.force[axis];
            self.turning[axis] += other.turning[axis];
        }
    }
}
