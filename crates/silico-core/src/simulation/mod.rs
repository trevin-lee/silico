//! A static study, on the core's side (docs/design/simulation.md, sections 2 and 4 to 7): the
//! sizes a mesher is asked for, the checks of what it answers, and the straightening of its
//! folded elements; what the loads put on each node of a mesh and what the fixtures hold; the
//! deck written for `ccx`, CalculiX's solver; the movements read back from it, the stresses
//! worked out from them, and whether they balance the loads; and what the fixtures push with.
//! All of it is a function of its arguments. No worker is started here and no document read:
//! what the mesher answered, the body's faces as the kernel describes them, and the study's
//! own numbers are the caller's.
//!
//! `ccx` is asked for the movements alone. The arithmetic after them is written from the
//! design's formulas, and never from `ccx`'s source, whose licence isn't Silico's. All the
//! arithmetic here runs in one fixed order on addition, multiplication, division, and square
//! roots, and one cube root of `libm`'s, so the same numbers give the same bits on every
//! platform.
//!
//! Lengths are in millimetres, forces in newtons, moments in newton-millimetres, and stresses
//! in megapascals. The body's faces have their own numbers, from 1, as the kernel and the
//! element map have them. Nodes, elements, fixtures, and loads are counted from 0 here, and
//! from 1 in the deck and in what's said.

mod balance;
mod deck;
mod element;
mod fault;
mod holds;
mod known;
mod loads;
mod mend;
mod meshed;
mod missed;
mod number;
mod pairs;
mod place;
mod reactions;
mod results;
mod sizes;
mod skin;
mod solves;
#[cfg(test)]
mod tests;
mod thin;
mod unsound;
mod wrench;

use silico_protocol::vec3::{cross, normalize};

use crate::Error;
use crate::document::Proportion;

pub use balance::Balance;
pub use deck::{Deck, FixtureKind, ShownFixture, ShownLoad, Static};
pub use element::{NodeStress, Tensor, von_mises};
pub use fault::{Fault, Missed, Solve};
pub use holds::{Fixture, Freedom, Holds, Motion, MotionKind, Nearly, RollersFace};
pub use known::Strayed;
pub use loads::{Along, ForceLoad, Load, Loaded, Share};
pub use mend::Straightened;
pub use meshed::{Meshed, Piece, Sound};
pub use pairs::Pair;
pub use place::{Greatest, Place, Within};
pub use reactions::Reactions;
pub use results::{Answer, movements};
pub use sizes::{Sizes, automatic_size};
pub use skin::{Facet, Skin};
pub use solves::{Judged, SoFar};
pub use thin::Thinnest;
pub use unsound::Unsound;
pub use wrench::Wrench;

/// What a study's solves come to, once that's an answer to give.
#[derive(Debug, Clone, PartialEq)]
pub struct Solved {
    /// How far each node moves.
    pub movements: Vec<[f64; 3]>,
    /// The force the stress puts on each node. Less the load there, it's what the fixtures
    /// push with.
    pub internal: Vec<[f64; 3]>,
    pub stress: Vec<NodeStress>,
    pub balance: Balance,
    /// How many times the study was solved: 2 or 3, or 1 where its first answer missed nothing,
    /// or 0 where there was nothing to solve ([`still`](Self::still)). What's asked of the known
    /// answer isn't counted.
    // SEAM: SIM.9's result carries it, with `last_correction`, and its contract holds their
    // names.
    pub solves: u32,
    /// What the last of them changed, as a share of the greatest movement or of the greatest
    /// stress there, whichever is more. 0 of a first answer.
    pub last_correction: f64,
    /// How far the solver strayed from an answer that's known, where it was asked.
    pub strayed: Option<Strayed>,
}

impl Solved {
    /// What a mesh held every way at every node comes to, with no solve: nothing moves (section
    /// 7.2).
    pub fn still(mesh: &Mesh) -> Result<Self, Fault> {
        let movements = vec![[0.0; 3]; mesh.nodes.len()];
        // Of any material.
        let worked = element::work(mesh, Lame::new(1.0, 0.0), &movements)?;
        Ok(Self {
            movements,
            internal: worked.internal,
            stress: worked.stress,
            balance: Balance::default(),
            solves: 0,
            last_correction: 0.0,
            strayed: None,
        })
    }
}

/// A mesh of ten-node tetrahedra: each element's corners, then the midnodes of its edges 1–2,
/// 2–3, 3–1, 1–4, 2–4, and 3–4, which is `ccx`'s order for a `C3D10`.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    nodes: Vec<[f64; 3]>,
    elements: Vec<[u32; 10]>,
}

impl Mesh {
    /// The mesh of `nodes` and `elements`, which counts every node from 0. Refused where it has
    /// no element, a node that isn't finite, one no element has, or an element with a node
    /// that isn't there. What else a mesh must be is checked of a mesher's by
    /// [`Meshed::check`].
    pub fn new(nodes: Vec<[f64; 3]>, elements: Vec<[u32; 10]>) -> Result<Self, Error> {
        if elements.is_empty() {
            return Err(Error::bug("a study's mesh has no element"));
        }
        if let Some(node) = nodes.iter().position(|at| !finite(at)) {
            return Err(Error::bug(format!(
                "node {} of a study's mesh isn't at a finite place",
                node + 1
            )));
        }
        let mut used = vec![false; nodes.len()];
        for (element, has) in elements.iter().enumerate() {
            for &node in has {
                match used.get_mut(node as usize) {
                    Some(used) => *used = true,
                    None => {
                        return Err(Error::bug(format!(
                            "element {} of a study's mesh has node {}, and the mesh has {}",
                            element + 1,
                            u64::from(node) + 1,
                            nodes.len()
                        )));
                    }
                }
            }
        }
        if let Some(node) = used.iter().position(|used| !used) {
            return Err(Error::bug(format!(
                "node {} of a study's mesh is in no element",
                node + 1
            )));
        }
        Ok(Self { nodes, elements })
    }

    /// Where each node is.
    pub fn nodes(&self) -> &[[f64; 3]] {
        &self.nodes
    }

    /// Each element's ten nodes.
    pub fn elements(&self) -> &[[u32; 10]] {
        &self.elements
    }
}

/// An elastic material that's the same every way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elastic {
    /// Its modulus, in whole pascals, a megapascal's six decimals. The document's `Stress`
    /// will hold the same, and takes its place (docs/design/quantities-and-materials.md, 1).
    pub pascals: i64,
    pub poisson: Proportion,
}

/// What holds a node: the directions it can't move along, square to each other and each a
/// unit (section 2.3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Held {
    One([f64; 3]),
    Two([[f64; 3]; 2]),
    /// Every way.
    All,
}

/// Lamé's two numbers of a material, which its stress is worked out with: λ and μ.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lame {
    lambda: f64,
    mu: f64,
}

impl Lame {
    /// Of a modulus and a Poisson's ratio: λ = Eν ÷ ((1 + ν)(1 − 2ν)) and μ = E ÷ (2(1 + ν)).
    fn new(modulus: f64, poisson: f64) -> Self {
        Self {
            lambda: modulus * poisson / ((1.0 + poisson) * (1.0 - 2.0 * poisson)),
            mu: modulus / (2.0 * (1.0 + poisson)),
        }
    }
}

/// The directions left free at a node by what's held there, square to each other and each a
/// unit: the axes where nothing is; two square to one; the one square to two.
fn free(held: &[[f64; 3]]) -> Vec<[f64; 3]> {
    match held {
        [] => vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [one] => {
            let one = normalize(*one);
            let axis = least(one);
            let mut across = one.map(|c| -one[axis] * c);
            across[axis] += 1.0;
            let across = normalize(across);
            vec![across, cross(one, across)]
        }
        [one, other] => vec![normalize(cross(*one, *other))],
        _ => Vec::new(),
    }
}

/// The component of `a` of the greatest size, the first of two alike.
fn greatest(a: [f64; 3]) -> usize {
    let mut at = 0;
    for axis in 1..3 {
        if a[axis].abs() > a[at].abs() {
            at = axis;
        }
    }
    at
}

/// The component of `a` of the least size, the first of two alike.
fn least(a: [f64; 3]) -> usize {
    let mut at = 0;
    for axis in 1..3 {
        if a[axis].abs() < a[at].abs() {
            at = axis;
        }
    }
    at
}

fn finite(a: &[f64; 3]) -> bool {
    a.iter().all(|c| c.is_finite())
}

/// Whether `size` is within `bound`. A size that isn't a number is within none.
fn within(size: f64, bound: f64) -> bool {
    size <= bound
}
