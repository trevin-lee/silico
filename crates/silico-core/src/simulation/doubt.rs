//! Whether an answer may be far from the one its deck asks for, though it balances
//! (docs/design/simulation.md, section 7.4). A doubt refuses nothing: the study is solved
//! again for what its answer misses.

use silico_protocol::vec3::{cross, dot, norm, sub};

use super::balance::{ROUNDING, each_free, sizes};
use super::element::Worked;
use super::{Deck, Mesh, within};

/// The most of a movement that rounding may be worth with no doubt of it.
pub(super) const MOST_FAR: f64 = 1e-5;

/// The most times as long as its thinnest element a mesh may be with no doubt.
pub(super) const MOST_LONG: f64 = 1500.0;

/// What raised a doubt of a study's first answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Doubt {
    /// Rounding may be worth too much of its movements ([`Balance::far`]).
    ///
    /// [`Balance::far`]: super::Balance::far
    pub far: bool,
    /// The mesh is long for its thinnest element ([`Balance::long`]).
    ///
    /// [`Balance::long`]: super::Balance::long
    pub long: bool,
    /// A force misses its load by more than an answer that's given may.
    pub balance: bool,
}

impl Doubt {
    pub(super) fn new(far: f64, long: f64, unbalanced: bool) -> Self {
        Self {
            far: !within(far, MOST_FAR),
            long: !within(long, MOST_LONG),
            balance: unbalanced,
        }
    }

    pub fn is_raised(self) -> bool {
        self.far || self.long || self.balance
    }

    /// Whether nothing about the part accounts for it. No sound body measured has come to it,
    /// so whoever runs the study is told.
    pub fn is_the_balances_alone(self) -> bool {
        self.balance && !self.far && !self.long
    }
}

/// How much of an answer's movement rounding may be worth: what one part in 2⁵² of each of
/// its forces, as those add up, would do of what the loads do. Each counts by how far its
/// node moves, as a share of the farthest: a force that's off moves the farthest node by about
/// that much, in a limb that ends there, and by next to nothing where it's in a stout part
/// beside the limb. It isn't a number where the forces are past what a double holds.
pub(super) fn far(deck: &Deck, movements: &[[f64; 3]], worked: &Worked) -> f64 {
    let farthest = movements
        .iter()
        .map(|moved| norm(*moved))
        .fold(0.0, f64::max);
    let (mut squares, mut work) = (0.0, 0.0);
    each_free(deck, |node, along| {
        let moved = movements[node];
        let counts = dot(along, moved) * (norm(moved) / farthest);
        let rough = dot(sizes(along), worked.moving[node]) * counts;
        squares += rough * rough;
        work += dot(along, deck.forces[node]) * counts;
    });
    // With nothing moved there's nothing to be off.
    if farthest == 0.0 {
        return 0.0;
    }
    ROUNDING * f64::sqrt(squares) / f64::abs(work)
}

/// How many times as long as its thinnest element a mesh is: the diagonal of the box about it
/// over the least height any element's corners have. Rounding bends a foil that its loads
/// don't, and nothing its loads do shows it.
pub(super) fn long(mesh: &Mesh) -> f64 {
    let (mut least, mut most) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for at in &mesh.nodes {
        for axis in 0..3 {
            least[axis] = least[axis].min(at[axis]);
            most[axis] = most[axis].max(at[axis]);
        }
    }
    let heights = mesh.elements.iter().map(|has| {
        let [a, b, c, d] = std::array::from_fn(|corner| mesh.nodes[has[corner] as usize]);
        let [ab, ac, ad, bc, bd] = [sub(b, a), sub(c, a), sub(d, a), sub(c, b), sub(d, b)];
        let faces = [cross(ab, ac), cross(ab, ad), cross(ac, ad), cross(bc, bd)];
        // Three times the volume over the greatest face, worked as six of the one and two of
        // the other.
        dot(ad, cross(ab, ac)).abs() / faces.map(norm).into_iter().fold(0.0, f64::max)
    });
    norm(sub(most, least)) / heights.fold(f64::INFINITY, f64::min)
}
