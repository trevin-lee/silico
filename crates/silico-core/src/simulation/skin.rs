//! A mesh's skin: which nodes each of the body's faces has, and how much of the face is each
//! one's (docs/design/simulation.md, sections 2.1 and 2.2), in pairs of doubles, as a study's
//! loads are worked.

use std::collections::{BTreeMap, BTreeSet};

use super::pairs::{Pair, cross, dot, each};
use super::unsound::{Unsound, nodes_said};
use super::{Mesh, Sound};
use crate::Error;

/// One of the skin's triangles: the number of the body's face it's on, and its three corners
/// and the middles of its three sides, in any order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facet {
    pub face: u32,
    pub nodes: [u32; 6],
}

/// A facet as the element it's a side of has it, seen from outside: its nodes are its corners,
/// and then the middles of the sides from each to the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Outward {
    pub face: u32,
    pub nodes: [u32; 6],
}

/// What a node has of a face, N being its shape function there.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Part {
    /// ∫N dA, in square millimetres. A corner's is 0 on a flat facet with straight sides, and
    /// under 0 on some others.
    pub area: Pair,
    /// ∫N n dA, where n is the unit normal out of the body.
    pub outward: [Pair; 3],
}

/// A mesh's skin: each face's nodes, by the face's number.
#[derive(Debug, Clone, PartialEq)]
pub struct Skin<'m> {
    pub(super) mesh: &'m Mesh,
    faces: BTreeMap<u32, BTreeMap<u32, Part>>,
}

impl<'m> Skin<'m> {
    /// The skin of `sound`, each facet taken as it curves.
    pub fn new(sound: &'m Sound) -> Self {
        let (mesh, facets) = (sound.mesh(), &sound.outward);
        let _span = tracing::debug_span!("measure_skin", facets = facets.len()).entered();
        let points = points().map(|(at, weight)| (shapes(at), slopes(at), weight));
        let mut faces: BTreeMap<u32, BTreeMap<u32, Part>> = BTreeMap::new();
        for &Outward { face, nodes } in facets {
            let places = from_the_first(mesh, nodes);
            let parts = faces.entry(face).or_default();
            for (shapes, slopes, weight) in &points {
                let [along, across] = tangents(&places, slopes);
                let normal = cross(along, across);
                let area = dot(normal, normal).sqrt();
                for (node, shape) in nodes.iter().zip(shapes) {
                    let part = parts.entry(*node).or_default();
                    let share = *weight * *shape;
                    part.area = part.area + share * area;
                    part.outward = each(|axis| part.outward[axis] + share * normal[axis]);
                }
            }
        }
        Self { mesh, faces }
    }

    /// What each node on `face` has of it.
    pub(super) fn parts(&self, face: u32) -> Result<&BTreeMap<u32, Part>, Error> {
        self.faces.get(&face).ok_or_else(|| {
            Error::bug(format!(
                "a study's mesh has no facet on face {face} of its body"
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

/// Where each of `nodes` is from the first of them, to the bit, so what's summed of these is the
/// same wherever they stand. A double has the last bit of how far from the origin that is:
/// enough to bend a thin part, and no correction would see it, since it's asked for the same
/// loads.
pub(super) fn from_the_first<const N: usize>(mesh: &Mesh, nodes: [u32; N]) -> [[Pair; 3]; N] {
    let places = nodes.map(|node| mesh.nodes()[node as usize].map(Pair::from));
    places.map(|place| each(|axis| place[axis] - places[0][axis]))
}

/// How a side or an element with nodes at `places` runs along each of its own axes, where its
/// shape functions change by `slopes`.
pub(super) fn tangents<const N: usize, const AXES: usize>(
    places: &[[Pair; 3]; N],
    slopes: &[[Pair; AXES]; N],
) -> [[Pair; 3]; AXES] {
    std::array::from_fn(|axis| {
        let mut sum = [Pair::default(); 3];
        for (place, slope) in places.iter().zip(slopes) {
            sum = each(|along| sum[along] + place[along] * slope[axis]);
        }
        sum
    })
}

/// `facets` from outside, in the order of their nodes' numbers. Each has to be given once, and
/// be a side of one element alone, which is what says where outside is: the order of its nodes
/// says nothing.
pub(super) fn outward(mesh: &Mesh, facets: &[Facet]) -> Result<Vec<Outward>, Unsound> {
    let mut sides = BTreeMap::new();
    for &facet in facets {
        let nodes = sorted(facet.nodes);
        if sides.insert(nodes, (facet.face, None)).is_some() {
            return Err(stray(facet, "is given twice"));
        }
    }
    for has in mesh.elements() {
        for side in SIDES {
            let nodes = side.map(|node| has[node]);
            if let Some((face, outward)) = sides.get_mut(&sorted(nodes))
                && outward.replace(nodes).is_some()
            {
                let facet = Facet { face: *face, nodes };
                return Err(stray(facet, "is inside it, between two elements"));
            }
        }
    }
    let sides = sides.into_iter().map(|(nodes, (face, outward))| {
        let nodes = outward.ok_or_else(|| stray(Facet { face, nodes }, "is no element's side"))?;
        Ok(Outward { face, nodes })
    });
    sides.collect()
}

/// Why `facet` can't be one of a skin's.
pub(super) fn stray(facet: Facet, what: &str) -> Unsound {
    Unsound {
        cause: format!(
            "a facet of a study's mesh, of nodes {}, {what}",
            nodes_said(&facet.nodes)
        ),
        faces: vec![facet.face],
    }
}

/// The faces that have any of `nodes`, by number, each once.
pub(super) fn faces_of_nodes(nodes: &BTreeSet<u32>, facets: &[Facet]) -> Vec<u32> {
    let on = |facet: &&Facet| facet.nodes.iter().any(|node| nodes.contains(node));
    let faces: BTreeSet<_> = facets.iter().filter(on).map(|facet| facet.face).collect();
    faces.into_iter().collect()
}

/// The faces that have a node of any of `elements`.
pub(super) fn faces_of_elements(mesh: &Mesh, elements: &[usize], facets: &[Facet]) -> Vec<u32> {
    let nodes = elements.iter().flat_map(|&element| mesh.elements[element]);
    faces_of_nodes(&nodes.collect(), facets)
}

/// `faces`, each once, where it first is: two names can find one face (section 2.1).
pub(super) fn once(faces: &[u32]) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    let first = |face: &u32| seen.insert(*face);
    faces.iter().copied().filter(first).collect()
}

pub(super) fn sorted<const N: usize>(mut nodes: [u32; N]) -> [u32; N] {
    nodes.sort_unstable();
    nodes
}

/// An element's four sides, by the places of their nodes among its ten: corners
/// anticlockwise from outside, then the middles of the sides from each to the next.
pub(super) const SIDES: [[usize; 6]; 4] = [
    [0, 2, 1, 6, 5, 4],
    [0, 1, 3, 4, 8, 7],
    [1, 2, 3, 5, 9, 8],
    [2, 0, 3, 6, 7, 9],
];

/// The rule a facet is worked by: six points, each a share of the three corners, exact for
/// any polynomial up to the fourth degree. ∫N n dA is one, since a facet's n dA is of the
/// second degree. Three points give two corners one share each and the third the rest, for two
/// values of that share. Here is each, with each of its points' weight of the whole: the one
/// solution near these that's exact on 1, L₁L₂, L₁L₂L₃, and L₁²L₂². That's
/// (8 − √10 ± √(38 − 44√(2/5))) ÷ 18 and (620 ± √(213,125 − 53,320√10)) ÷ 3,720.
const RULE: [(Pair, Pair); 2] = [
    (
        Pair {
            high: 0.445_948_490_915_964_9,
            low: -3.894_945_175_814_724_5e-18,
        },
        Pair {
            high: 0.223_381_589_678_011_47,
            low: -6.116_196_128_461_497e-18,
        },
    ),
    (
        Pair {
            high: 0.091_576_213_509_770_74,
            low: 4.220_079_293_852_477_5e-19,
        },
        Pair {
            high: 0.109_951_743_655_321_87,
            low: -3.135_662_410_081_474_8e-18,
        },
    ),
];

/// The rule's six points, with their weights in the facet's own two coordinates, where it has
/// an area of a half.
pub(super) fn points() -> [([Pair; 3], Pair); 6] {
    std::array::from_fn(|point| {
        let (at, weight) = RULE[point / 3];
        let mut corners = [at; 3];
        corners[point % 3] = Pair::from(1.0) - at * 2.0;
        (corners, weight * 0.5)
    })
}

/// The corners each middle lies between.
const EDGES: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];

/// How each corner's share changes along the facet's own axes, which run from its first
/// corner to its second and to its third.
const CORNERS: [[f64; 2]; 3] = [[-1.0, -1.0], [1.0, 0.0], [0.0, 1.0]];

/// The six nodes' shape functions, `at` a point's shares L of the corners: a corner's is
/// L(2L − 1), and a middle's 4 times its two corners' shares.
fn shapes(at: [Pair; 3]) -> [Pair; 6] {
    std::array::from_fn(|node| match node.checked_sub(3) {
        None => at[node] * (at[node] * 2.0 - Pair::from(1.0)),
        Some(edge) => {
            let [a, b] = EDGES[edge];
            at[a] * at[b] * 4.0
        }
    })
}

/// How each of them changes along the facet's own axes there.
fn slopes(at: [Pair; 3]) -> [[Pair; 2]; 6] {
    std::array::from_fn(|node| {
        std::array::from_fn(|axis| match node.checked_sub(3) {
            None => (at[node] * 4.0 - Pair::from(1.0)) * CORNERS[node][axis],
            Some(edge) => {
                let [a, b] = EDGES[edge];
                (at[a] * CORNERS[b][axis] + at[b] * CORNERS[a][axis]) * 4.0
            }
        })
    })
}
