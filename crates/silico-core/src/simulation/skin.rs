//! A mesh's skin: which nodes each of the body's faces has, and how much of the face is each
//! one's (docs/design/simulation.md, sections 2.1 and 2.2).

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::vec3::{cross, norm};

use super::Mesh;
use crate::Error;

/// One of the skin's triangles: the body's face it's on, counted from 0 as the body's
/// description lists them, and its three corners and the middles of its three sides, in any
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facet {
    pub face: u32,
    pub nodes: [u32; 6],
}

/// What a node has of a face, N being its shape function there.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Part {
    /// ∫N dA, in square millimetres. A corner's is 0 on a flat facet with straight sides, and
    /// under 0 on some others.
    pub area: f64,
    /// ∫N n dA, where n is the unit normal out of the body.
    pub outward: [f64; 3],
}

/// Each face's nodes, by the face.
#[derive(Debug, Clone, PartialEq)]
pub struct Skin {
    faces: BTreeMap<u32, BTreeMap<u32, Part>>,
}

impl Skin {
    /// The skin `mesh` has where `facets` say, each taken as it curves. Which side of one is
    /// out comes from the element it's a side of, so the order of its nodes says nothing.
    /// Refused, as a bug of the caller's, where a facet is given twice, or isn't a side of one
    /// element alone.
    pub fn new(mesh: &Mesh, facets: &[Facet]) -> Result<Self, Error> {
        let _span = tracing::debug_span!("measure_skin", facets = facets.len()).entered();
        let bug = |[a, b, c, d, e, f]: [u32; 6], what: &str| {
            let nodes = [a, b, c, d, e, f].map(|node| (u64::from(node) + 1).to_string());
            let nodes = nodes.join(", ");
            Err(Error::bug(format!(
                "a facet of a study's mesh, of nodes {nodes}, {what}"
            )))
        };
        let mut sides = BTreeMap::new();
        for facet in facets {
            if sides
                .insert(sorted(facet.nodes), (facet.face, None))
                .is_some()
            {
                return bug(facet.nodes, "is given twice");
            }
        }
        for has in mesh.elements() {
            for side in SIDES {
                let side = side.map(|node| has[node]);
                if let Some((_, outward)) = sides.get_mut(&sorted(side))
                    && outward.replace(side).is_some()
                {
                    return bug(side, "is inside it, between two elements");
                }
            }
        }
        let shapes = points().map(|(at, weight)| (shares(at), slopes(at), weight));
        let mut faces: BTreeMap<u32, BTreeMap<u32, Part>> = BTreeMap::new();
        for (nodes, (face, outward)) in sides {
            let Some(outward) = outward else {
                return bug(nodes, "is no element's side");
            };
            let places = outward.map(|node| mesh.nodes()[node as usize]);
            let parts = faces.entry(face).or_default();
            for (shares, slopes, weight) in &shapes {
                let [along, across] = [0, 1].map(|axis| {
                    let mut sum = [0.0; 3];
                    for (place, slope) in places.iter().zip(slopes) {
                        for (sum, part) in sum.iter_mut().zip(place) {
                            *sum += part * slope[axis];
                        }
                    }
                    sum
                });
                let normal = cross(along, across);
                let area = norm(normal);
                for (node, share) in outward.iter().zip(shares) {
                    let part = parts.entry(*node).or_default();
                    part.area += weight * share * area;
                    for (sum, component) in part.outward.iter_mut().zip(normal) {
                        *sum += weight * share * component;
                    }
                }
            }
        }
        Ok(Self { faces })
    }

    /// What each node on `face` has of it.
    pub(super) fn parts(&self, face: u32) -> Result<&BTreeMap<u32, Part>, Error> {
        self.faces.get(&face).ok_or_else(|| {
            Error::bug(format!(
                "a study's mesh has no facet on face {} of its body",
                u64::from(face) + 1
            ))
        })
    }

    /// The nodes on any of `faces`.
    pub(super) fn nodes(&self, faces: &[u32]) -> Result<BTreeSet<u32>, Error> {
        let mut nodes = BTreeSet::new();
        for &face in faces {
            nodes.extend(self.parts(face)?.keys());
        }
        Ok(nodes)
    }
}

/// `faces`, each once, where it first is: two names can find one face (section 2.1).
pub(super) fn once(faces: &[u32]) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    let first = |face: &u32| seen.insert(*face);
    faces.iter().copied().filter(first).collect()
}

fn sorted(mut nodes: [u32; 6]) -> [u32; 6] {
    nodes.sort_unstable();
    nodes
}

/// An element's four sides, by the places of their nodes among its ten: corners
/// anticlockwise from outside, then the middles of the sides from each to the next.
const SIDES: [[usize; 6]; 4] = [
    [0, 2, 1, 6, 5, 4],
    [0, 1, 3, 4, 8, 7],
    [1, 2, 3, 5, 9, 8],
    [2, 0, 3, 6, 7, 9],
];

/// The rule a facet is worked by: six points, each a share of the three corners, exact for
/// any polynomial up to the fourth degree. ∫N n dA is one, since a facet's n dA is of the
/// second degree. Three points give two corners one share each and the third the rest, for two
/// values of that share. Here is each, with each of its points' weight of the whole: the one
/// solution near these that's exact on 1, L₁L₂, L₁L₂L₃, and L₁²L₂².
const RULE: [(f64, f64); 2] = [
    (0.445_948_490_915_964_9, 0.223_381_589_678_011_47),
    (0.091_576_213_509_770_74, 0.109_951_743_655_321_87),
];

/// The rule's six points, with their weights in the facet's own two coordinates, where it has
/// an area of a half.
fn points() -> [([f64; 3], f64); 6] {
    std::array::from_fn(|point| {
        let (at, weight) = RULE[point / 3];
        let mut corners = [at; 3];
        corners[point % 3] = 1.0 - 2.0 * at;
        (corners, weight / 2.0)
    })
}

/// The corners each middle lies between.
const EDGES: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];

/// How each corner's share changes along the facet's own axes, which run from its first
/// corner to its second and to its third.
const CORNERS: [[f64; 2]; 3] = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];

/// The six nodes' shape functions, `at` a point's shares L of the corners: a corner's is
/// L(2L − 1), and a middle's 4 times its two corners' shares.
fn shares(at: [f64; 3]) -> [f64; 6] {
    std::array::from_fn(|node| match node.checked_sub(3) {
        None => at[node] * (2.0 * at[node] - 1.0),
        Some(edge) => {
            let [a, b] = EDGES[edge];
            4.0 * at[a] * at[b]
        }
    })
}

/// How each of them changes along the facet's own axes there.
fn slopes(at: [f64; 3]) -> [[f64; 2]; 6] {
    std::array::from_fn(|node| {
        std::array::from_fn(|axis| match node.checked_sub(3) {
            None => (4.0 * at[node] - 1.0) * CORNERS[node][axis],
            Some(edge) => {
                let [a, b] = EDGES[edge];
                4.0 * (at[a] * CORNERS[b][axis] + at[b] * CORNERS[a][axis])
            }
        })
    })
}
