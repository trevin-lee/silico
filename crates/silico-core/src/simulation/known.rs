//! An answer that's known (docs/design/simulation.md, section 7.4). A piece that hangs from the
//! rest of its body by a hair is held harder by rounding than by the hair, so no correction moves
//! it to where it should be, and two solves agree on the wrong place. Asked to move the whole part
//! as one piece, the solver leaves that piece behind, and what it's off by says so.

use silico_protocol::vec3::{cross, dot, norm, sub};

use super::balance::each_free;
use super::pairs::Pair;
use super::{Deck, Fault, within};

/// The `long` past which it's asked: that's where a mesh has a hair in it.
pub(super) const ASKED_PAST: f64 = 20_000.0;

/// The most the solver may be off by, as a share of the farthest movement.
pub(super) const MOST_OFF: f64 = 0.1;

/// A movement of the whole part as one piece, and the loads that would give it.
#[derive(Debug, Clone)]
pub(super) struct Known {
    pub movements: Vec<[f64; 3]>,
    /// How far its answer moves the farthest node, which the part is moved and turned by about.
    farthest: f64,
    pub loads: Vec<[Pair; 3]>,
}

impl Known {
    /// Of `deck`, whose study's answer so far is `movements`: every node moved by
    /// U (1, 1, 1) + U (1, 1, 1) × (x − c) ÷ h along what's free of it, U the farthest of those,
    /// c the middle of the box about the mesh, and h half its diagonal.
    pub fn new(deck: &Deck, movements: &[[f64; 3]]) -> Result<Self, Fault> {
        let farthest = movements.iter().map(|by| norm(*by)).fold(0.0, f64::max);
        let (least, most) = deck.mesh.bounds();
        let middle = std::array::from_fn(|axis| (least[axis] + most[axis]) / 2.0);
        let reach = norm(sub(most, least)) / 2.0;
        let mut movements = vec![[0.0; 3]; movements.len()];
        each_free(deck, |node, along| {
            let turned = cross([1.0; 3], sub(deck.mesh.nodes[node], middle));
            let whole = turned.map(|by| farthest * (1.0 + by / reach));
            let part = dot(along, whole);
            for (moved, along) in movements[node].iter_mut().zip(along) {
                *moved += part * along;
            }
        });
        Ok(Self {
            loads: deck.loads_of(&movements)?,
            movements,
            farthest,
        })
    }

    /// How far off `movements` is, the solver's answer to it, as a share of the farthest
    /// movement. Refused past [`MOST_OFF`].
    pub fn off(&self, movements: &[[f64; 3]]) -> Result<f64, Fault> {
        let pairs = movements
            .iter()
            .flatten()
            .zip(self.movements.iter().flatten());
        let off = pairs
            .map(|(by, asked)| (by - asked).abs())
            .fold(0.0, f64::max)
            / self.farthest;
        if within(off, MOST_OFF) {
            Ok(off)
        } else {
            Err(Fault::Strayed { off })
        }
    }
}
