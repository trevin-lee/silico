//! How thin a mesh is, and where (docs/design/simulation.md, sections 7.4 and 10.4).

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::vec3::{cross, dot, norm, normalize, sub};

use super::skin::{Outward, SIDES, sorted};
use super::{Mesh, Sound};

impl Mesh {
    /// The least and the greatest corner of the box about it.
    pub(super) fn bounds(&self) -> ([f64; 3], [f64; 3]) {
        let (mut least, mut most) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for at in &self.nodes {
            for axis in 0..3 {
                least[axis] = least[axis].min(at[axis]);
                most[axis] = most[axis].max(at[axis]);
            }
        }
        (least, most)
    }

    /// How many times as long as its thinnest element it is: the diagonal of the box about it
    /// over the least height any element's corners have.
    pub(super) fn long(&self) -> f64 {
        let (least, most) = self.bounds();
        let heights = self.elements.iter().map(|has| height(&self.corners(has)));
        norm(sub(most, least)) / heights.fold(f64::INFINITY, f64::min)
    }

    fn corners(&self, has: &[u32; 10]) -> [[f64; 3]; 4] {
        std::array::from_fn(|corner| self.nodes[has[corner] as usize])
    }
}

/// The least height of a tetrahedron with these corners: three times its volume over its
/// greatest face.
fn height(corners: &[[f64; 3]; 4]) -> f64 {
    let [a, b, c, d] = *corners;
    let [ab, ac, ad, bc, bd] = [sub(b, a), sub(c, a), sub(d, a), sub(c, b), sub(d, b)];
    let faces = [cross(ab, ac), cross(ab, ad), cross(ac, ad), cross(bc, bd)];
    // Worked as six of the one and two of the other.
    dot(ad, cross(ab, ac)).abs() / faces.map(norm).into_iter().fold(0.0, f64::max)
}

/// Where a mesh is thinnest.
#[derive(Debug, Clone, PartialEq)]
pub struct Thinnest {
    /// The least height of the element there, in millimetres.
    pub thick: f64,
    /// The middle of that element's corners.
    pub middle: [f64; 3],
    /// The body's faces it lies between, by their numbers, where it's a wall: one face where
    /// both its sides are of one, as a pin's are.
    pub wall: Option<BTreeSet<u32>>,
}

impl Sound {
    /// The body's thinnest wall, as it's meshed: the thinnest element that has the skin on both
    /// sides. Where none has, the thinnest element.
    pub fn thinnest(&self) -> Thinnest {
        let mesh = self.mesh();
        let skinned = Skinned::new(self);
        let mut thinnest = Thinnest {
            thick: f64::INFINITY,
            middle: [0.0; 3],
            wall: None,
        };
        for has in mesh.elements() {
            let corners = mesh.corners(has);
            let (thick, wall) = (height(&corners), skinned.wall(has));
            let thinner = match (&wall, &thinnest.wall) {
                (Some(_), None) => true,
                (None, Some(_)) => false,
                _ => thick < thinnest.thick,
            };
            if thinner {
                let [a, b, c, d] = corners;
                thinnest = Thinnest {
                    thick,
                    middle: std::array::from_fn(|axis| {
                        (a[axis] + b[axis] + c[axis] + d[axis]) / 4.0
                    }),
                    wall,
                };
            }
        }
        thinnest
    }
}

/// How far from parallel, by the cosine between their outward normals, two sides of a wall may
/// be: 60°. The sides of an element at a block's own corner are 90° from it.
const OPPOSITE: f64 = -0.5;

/// A mesh's facets, by their corners.
struct Skinned<'m> {
    mesh: &'m Mesh,
    facets: BTreeMap<[u32; 3], &'m Outward>,
    /// The facets that have each node for a corner.
    at: BTreeMap<u32, Vec<&'m Outward>>,
}

impl<'m> Skinned<'m> {
    fn new(sound: &'m Sound) -> Self {
        let (mut facets, mut at) = (BTreeMap::new(), BTreeMap::<_, Vec<_>>::new());
        for facet in &sound.outward {
            let corners = first_three(&facet.nodes);
            facets.insert(sorted(corners), facet);
            for corner in corners {
                at.entry(corner).or_default().push(facet);
            }
        }
        Self {
            mesh: sound.mesh(),
            facets,
            at,
        }
    }

    /// The faces the skin on both sides of an element is on, if both its large sides are on the
    /// skin, or one is and so is the corner across from it.
    fn wall(&self, has: &[u32; 10]) -> Option<BTreeSet<u32>> {
        let mut sides = SIDES.map(|side| first_three(&side.map(|node| has[node])));
        sides.sort_by(|one, other| norm(self.across(*other)).total_cmp(&norm(self.across(*one))));
        let on = |side: [u32; 3]| self.facets.get(&sorted(side)).copied();
        let (large, others) = match (on(sides[0]), on(sides[1])) {
            (Some(one), Some(other)) => (one, vec![other]),
            (Some(one), None) | (None, Some(one)) => {
                let corners = first_three(&one.nodes);
                let corner = has[..4].iter().find(|node| !corners.contains(node))?;
                (one, self.at.get(corner)?.clone())
            }
            (None, None) => return None,
        };
        let out = |facet: &Outward| normalize(self.across(first_three(&facet.nodes)));
        let apart = |other: &Outward| dot(out(large), out(other));
        let other = others
            .into_iter()
            .min_by(|one, other| apart(one).total_cmp(&apart(other)))?;
        (apart(other) <= OPPOSITE).then(|| BTreeSet::from([large.face, other.face]))
    }

    /// Square to a side with these corners, and twice as long as its area.
    fn across(&self, corners: [u32; 3]) -> [f64; 3] {
        let [a, b, c] = corners.map(|node| self.mesh.nodes[node as usize]);
        cross(sub(b, a), sub(c, a))
    }
}

/// The corners of a side: its middles come after them.
fn first_three(nodes: &[u32; 6]) -> [u32; 3] {
    [nodes[0], nodes[1], nodes[2]]
}
