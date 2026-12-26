//! What a study's loads put on the nodes of its mesh (docs/design/simulation.md, sections 2.1
//! and 2.2).

use silico_protocol::vec3::{cross, dot, normalize, sub};
use silico_protocol::{FaceDescription, Surface};

use super::element::{self, outer};
use super::skin::{Skin, once};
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
    pub fn shares(&self, body: &[FaceDescription]) -> Result<Vec<(u32, [f64; 3])>, Error> {
        let faces = once(&self.faces);
        let mut whole = 0.0;
        for &face in &faces {
            whole += described(body, face)?.area;
        }
        if self.share == Share::Each && faces.len() < self.faces.len() {
            return Err(Error::bug(
                "a force that each face takes has one face twice",
            ));
        }
        if self.share == Share::Total && whole <= 0.0 {
            return Err(Error::bug(
                "a force is shared by the areas of faces that have none",
            ));
        }
        let share = |face: u32| {
            let size = match self.share {
                Share::Each => self.newtons,
                Share::Total => self.newtons * described(body, face)?.area / whole,
            };
            let (along, size) = match self.along {
                Along::Normal => (normal(body, face)?, -size),
                Along::Direction(along) => (along, size),
            };
            Ok((face, scaled(along, size, self.reversed)))
        };
        faces.into_iter().map(share).collect()
    }
}

/// What a study's loads come to on its mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    /// The force on each node, from every load.
    pub forces: Vec<[f64; 3]>,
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
            forces: vec![[0.0; 3]; nodes],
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
                        let mut whole = 0.0;
                        for part in parts.values() {
                            whole += part.area;
                        }
                        on.extend(parts.iter().map(|(&node, part)| {
                            (
                                node as usize,
                                share.map(|along| along * (part.area / whole)),
                            )
                        }));
                    }
                    ShownLoad::Force(skin.nodes(&force.faces)?)
                }
                Load::Pressure {
                    faces,
                    megapascals,
                    reversed,
                } => {
                    for face in once(faces) {
                        on.extend(skin.parts(face)?.iter().map(|(&node, part)| {
                            (node as usize, scaled(part.outward, -megapascals, *reversed))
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
                    let weight = scaled(*direction, kilograms * acceleration, *reversed);
                    on.extend(volumes.iter().enumerate().map(|(node, volume)| {
                        (node, weight.map(|along| along * (volume / *whole)))
                    }));
                    ShownLoad::Gravity
                }
            });
            let mut wrench = Wrench::default();
            for (node, force) in on {
                wrench.add(mesh.nodes()[node], force);
                for (sum, part) in loaded.forces[node].iter_mut().zip(force) {
                    *sum += part;
                }
            }
            loaded.loads.push(wrench);
        }
        Ok(loaded)
    }
}

fn scaled(along: [f64; 3], size: f64, reversed: bool) -> [f64; 3] {
    let size = if reversed { -size } else { size };
    // Less the sign of a zero, which would be read as one.
    along.map(|part| size * part + 0.0)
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
pub(super) fn volumes_of(mesh: &Mesh) -> (Vec<f64>, f64) {
    let mut volumes = vec![0.0; mesh.nodes().len()];
    let points = points().map(|(at, weight)| (element::shapes(at), element::slopes(at), weight));
    for has in mesh.elements() {
        let has = has.map(|node| node as usize);
        // From its own first corner, as a facet's are (`Skin::new`).
        let from = mesh.nodes()[has[0]];
        let places = has.map(|node| sub(mesh.nodes()[node], from));
        for (shapes, slopes, weight) in &points {
            let [x, y, z] = outer(&places, slopes);
            let volume = weight * dot(cross(x, y), z);
            for (node, shape) in has.iter().zip(shapes) {
                volumes[*node] += volume * shape;
            }
        }
    }
    let mut whole = 0.0;
    for volume in &volumes {
        whole += volume;
    }
    (volumes, whole)
}

/// The rule an element's volume is worked by: fourteen points, each a share of its four
/// corners, exact for any polynomial up to the fifth degree. ∫N dV is one, since N is of the
/// second and the Jacobian's determinant of the third. Four points give three corners one
/// share each and the fourth the rest, for two values of that share; and six give two corners
/// one share each and two the rest. Here is each share, with each of its points' weight of the
/// whole: the one solution near these that's exact on 1, L₁L₂, L₁L₂L₃, L₁²L₂², L₁L₂L₃L₄, and
/// L₁²L₂²L₃.
const LONE: [(f64, f64); 2] = [
    (0.310_885_919_263_300_6, 0.112_687_925_718_015_85),
    (0.092_735_250_310_891_22, 0.073_493_043_116_361_96),
];
const PAIRED: (f64, f64) = (0.045_503_704_125_649_65, 0.042_546_020_777_081_466);

/// The rule's points, with their weights in the element's own coordinates, where it has a
/// volume of a sixth.
fn points() -> [([f64; 4], f64); 14] {
    const PAIRS: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];
    std::array::from_fn(|point| match point.checked_sub(8) {
        None => {
            let (at, weight) = LONE[point / 4];
            let mut corners = [at; 4];
            corners[point % 4] = 1.0 - 3.0 * at;
            (corners, weight / 6.0)
        }
        Some(pair) => {
            let (at, weight) = PAIRED;
            let mut corners = [0.5 - at; 4];
            for corner in PAIRS[pair] {
                corners[corner] = at;
            }
            (corners, weight / 6.0)
        }
    })
}
