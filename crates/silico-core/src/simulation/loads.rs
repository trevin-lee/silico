//! What a study's loads put on the nodes of its mesh (docs/design/simulation.md, sections 2.1
//! and 2.2), in pairs of doubles: what a solve misses of them can be no nearer than they are.

use silico_protocol::vec3::normalize;
use silico_protocol::{FaceDescription, Surface};

use super::element::EDGES;
use super::missed::slopes;
use super::pairs::{Pair, cross, dot};
use super::skin::{Skin, from_the_first, once, tangents};
use super::{Mesh, ShownLoad, Wrench};
use crate::Error;

/// A load as its study says it, on faces of the body, each by its number. The document will
/// have quantities of its own for a force, a pressure, and an acceleration
/// (docs/design/quantities-and-materials.md, 1), and these are what they come to in this
/// module's units. The mass is the body's as `mass_properties` has it, its volume by its
/// material's density, but in kilograms, where `mass_properties` gives grams.
#[derive(Debug, Clone, PartialEq)]
pub enum Load {
    Force(ForceLoad),
    /// `megapascals` into each face at every point of it, or, where it's `reversed`, out.
    Pressure {
        faces: Vec<u32>,
        megapascals: f64,
        reversed: bool,
    },
    /// The body's weight, of `kilograms`, under `acceleration` in metres a second squared
    /// along `direction`, a unit, or, where it's `reversed`, against it.
    Gravity {
        kilograms: f64,
        acceleration: f64,
        direction: [f64; 3],
        reversed: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForceLoad {
    pub faces: Vec<u32>,
    pub newtons: f64,
    pub share: Share,
    pub along: Along,
    pub reversed: bool,
}

/// What each of a force's faces takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    /// The whole force.
    Each,
    /// Its part of the force by its area.
    Total,
}

/// Which way a force acts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Along {
    /// Into each face, square to it. Each has to be flat.
    Normal,
    /// One direction for every face, a unit.
    Direction([f64; 3]),
}

impl ForceLoad {
    /// The force on each face that takes one, in newtons, in the study's order. It's known
    /// before any mesh: `body` is the body's faces as the kernel describes them. A face listed
    /// twice takes one share. Under [`Share::Each`] that has two readings and is the study's
    /// own error, so here it's a bug of the caller's; and so is [`Along::Normal`] on a face
    /// that isn't flat.
    pub fn shares(&self, body: &[FaceDescription]) -> Result<Vec<(u32, [Pair; 3])>, Error> {
        let faces = once(&self.faces);
        let mut whole = Pair::default();
        for &face in &faces {
            whole = whole + Pair::from(described(body, face)?.area);
        }
        if self.share == Share::Each && faces.len() < self.faces.len() {
            return Err(Error::bug(
                "a force that each face takes has one face twice",
            ));
        }
        if self.share == Share::Total && whole.nearest() <= 0.0 {
            return Err(Error::bug(
                "a force is shared by the areas of faces that have none",
            ));
        }
        let share = |face: u32| {
            let size = match self.share {
                Share::Each => Pair::from(self.newtons),
                Share::Total => Pair::from(self.newtons) * described(body, face)?.area / whole,
            };
            let (along, into) = match self.along {
                Along::Normal => (normal(body, face)?, true),
                Along::Direction(along) => (along, false),
            };
            Ok((face, scaled(along, size, self.reversed != into)))
        };
        faces.into_iter().map(share).collect()
    }
}

/// What a study's loads come to on its mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The force on each node, from every load.
    pub forces: Vec<[Pair; 3]>,
    /// What each load comes to, in the study's order.
    pub loads: Vec<Wrench>,
    /// The loads as the deck shows them.
    pub shown: Vec<ShownLoad>,
}

impl Loaded {
    /// `loads` on the mesh `skin` is of, of a body whose faces are `body`.
    pub fn new(skin: &Skin<'_>, body: &[FaceDescription], loads: &[Load]) -> Result<Self, Error> {
        let mesh = skin.mesh;
        let nodes = mesh.nodes().len();
        let _span = tracing::debug_span!("put_loads", nodes, loads = loads.len()).entered();
        let mut loaded = Self {
            forces: vec![[Pair::default(); 3]; nodes],
            loads: Vec::with_capacity(loads.len()),
            shown: Vec::with_capacity(loads.len()),
        };
        // What each node has of the body's volume, worked once however many gravities there are.
        let mut volumes = None;
        for load in loads {
            let mut on = Vec::new();
            loaded.shown.push(match load {
                Load::Force(force) => {
                    for (face, share) in force.shares(body)? {
                        let parts = skin.parts(face)?;
                        let mut whole = Pair::default();
                        for part in parts.values() {
                            whole = whole + part.area;
                        }
                        on.extend(parts.iter().map(|(&node, part)| {
                            let of = part.area / whole;
                            (node as usize, share.map(|along| along * of))
                        }));
                    }
                    ShownLoad::Force(skin.nodes(&force.faces)?)
                }
                Load::Pressure {
                    faces,
                    megapascals,
                    reversed,
                } => {
                    let out = if *reversed {
                        *megapascals
                    } else {
                        -megapascals
                    };
                    for face in once(faces) {
                        on.extend(skin.parts(face)?.iter().map(|(&node, part)| {
                            (node as usize, part.outward.map(|along| along * out))
                        }));
                    }
                    ShownLoad::Pressure(skin.nodes(faces)?)
                }
                Load::Gravity {
                    kilograms,
                    acceleration,
                    direction,
                    reversed,
                } => {
                    let (volumes, whole) = volumes.get_or_insert_with(|| volumes_of(mesh));
                    let size = Pair::from(*kilograms) * *acceleration;
                    let weight = scaled(*direction, size, *reversed);
                    on.extend(volumes.iter().enumerate().map(|(node, volume)| {
                        let of = *volume / *whole;
                        (node, weight.map(|along| along * of))
                    }));
                    ShownLoad::Gravity
                }
            });
            let mut wrench = Wrench::default();
            for (node, force) in on {
                wrench.add(mesh.nodes()[node], force.map(Pair::nearest));
                for (sum, part) in loaded.forces[node].iter_mut().zip(force) {
                    *sum = *sum + part;
                }
            }
            loaded.loads.push(wrench);
        }
        Ok(loaded)
    }
}

/// `size` along `along`, or, where it's `reversed`, against it.
fn scaled(along: [f64; 3], size: Pair, reversed: bool) -> [Pair; 3] {
    along.map(|part| size * if reversed { -part } else { part })
}

fn described(body: &[FaceDescription], face: u32) -> Result<&FaceDescription, Error> {
    let at = face.checked_sub(1).map(|at| at as usize);
    at.and_then(|at| body.get(at)).ok_or_else(|| {
        Error::bug(format!(
            "a study names face {face} of its body, which has {}",
            body.len()
        ))
    })
}

/// The unit normal out of the body of its face `face`, which has to be flat and a side of it.
pub(super) fn normal(body: &[FaceDescription], face: u32) -> Result<[f64; 3], Error> {
    let described = described(body, face)?;
    match described.surface {
        Surface::Plane { normal, .. } if described.orientation.has_outside() => {
            Ok(normalize(normal))
        }
        _ => Err(Error::bug(format!(
            "a study takes the normal of face {face} of its body, which has none"
        ))),
    }
}

/// ∫N dV over `mesh`, N being each node's shape function, in cubic millimetres; and their sum.
pub(super) fn volumes_of(mesh: &Mesh) -> (Vec<Pair>, Pair) {
    let mut volumes = vec![Pair::default(); mesh.nodes().len()];
    let points = points().map(|(at, weight)| (shapes(at), slopes(at), weight));
    for has in mesh.elements() {
        let places = from_the_first(mesh, *has);
        for (shapes, slopes, weight) in &points {
            let [x, y, z] = tangents(&places, slopes);
            let volume = *weight * dot(cross(x, y), z);
            for (node, shape) in has.iter().zip(shapes) {
                let sum = &mut volumes[*node as usize];
                *sum = *sum + volume * *shape;
            }
        }
    }
    let mut whole = Pair::default();
    for volume in &volumes {
        whole = whole + *volume;
    }
    (volumes, whole)
}

/// The ten nodes' shape functions, `at` a point's shares L of the corners: a corner's is
/// L(2L − 1), and a midnode's 4 times its two corners' shares.
fn shapes(at: [Pair; 4]) -> [Pair; 10] {
    std::array::from_fn(|node| match node.checked_sub(4) {
        None => at[node] * (at[node] * 2.0 - Pair::from(1.0)),
        Some(edge) => {
            let [a, b] = EDGES[edge];
            at[a] * at[b] * 4.0
        }
    })
}

/// The rule an element's volume is worked by: fourteen points, each a share of its four
/// corners, exact for any polynomial up to the fifth degree. ∫N dV is one, since N is of the
/// second and the Jacobian's determinant of the third. Four points give three corners one
/// share each and the fourth the rest, for two values of that share; and six give two corners
/// one share each and two the rest. Here is each share, with each of its points' weight of the
/// whole: the one solution near these that's exact on 1, L₁L₂, L₁L₂L₃, L₁²L₂², L₁L₂L₃L₄, and
/// L₁²L₂²L₃.
const LONE: [(Pair, Pair); 2] = [
    (
        Pair {
            high: 0.310_885_919_263_300_6,
            low: -4.304_207_076_334_47e-18,
        },
        Pair {
            high: 0.112_687_925_718_015_85,
            low: 1.346_949_697_646_956_5e-18,
        },
    ),
    (
        Pair {
            high: 0.092_735_250_310_891_22,
            low: 5.675_962_474_617_53e-18,
        },
        Pair {
            high: 0.073_493_043_116_361_96,
            low: -6.202_930_227_576_239e-18,
        },
    ),
];
const PAIRED: (Pair, Pair) = (
    Pair {
        high: 0.045_503_704_125_649_65,
        low: 9.948_721_185_056_643e-20,
    },
    Pair {
        high: 0.042_546_020_777_081_466,
        low: 9.243_557_186_504_455e-19,
    },
);

/// The rule's points, with their weights in the element's own coordinates, where it has a
/// volume of a sixth.
pub(super) fn points() -> [([Pair; 4], Pair); 14] {
    const PAIRS: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];
    std::array::from_fn(|point| match point.checked_sub(8) {
        None => {
            let (at, weight) = LONE[point / 4];
            let mut corners = [at; 4];
            corners[point % 4] = Pair::from(1.0) - at * 3.0;
            (corners, weight / Pair::from(6.0))
        }
        Some(pair) => {
            let (at, weight) = PAIRED;
            let mut corners = [Pair::from(0.5) - at; 4];
            for corner in PAIRS[pair] {
                corners[corner] = at;
            }
            (corners, weight / Pair::from(6.0))
        }
    })
}
