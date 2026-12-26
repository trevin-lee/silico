//! What a mesh's movements do to it (docs/design/simulation.md, section 7.3): the strain and
//! the stress at each element's four points, the force the stress puts on each node, what
//! rounding can change that force by (section 7.4), and the stress carried to the nodes.

use super::{Fault, Lame, Mesh};

/// A symmetric tensor's six parts: xx, yy, zz, xy, yz, and zx.
pub type Tensor = [f64; 6];

type Square = [[f64; 3]; 3];

/// Where the four points an element is worked at are, as their share of the corner each is
/// nearest, (5 + 3√5) ÷ 20, and of the other three, (5 − √5) ÷ 20. `ccx` 2.24 integrates its
/// stiffness at the same ones.
pub(super) const NEAR: f64 = 0.585_410_196_624_968_4;
pub(super) const FAR: f64 = 0.138_196_601_125_010_5;

/// Each point's part of the integral over an element, as a share of the Jacobian's
/// determinant there: a quarter of the sixth its corners' box has.
const WEIGHT: f64 = 1.0 / 24.0;

/// What a corner takes of the stress at its own point, (1 + 3√5) ÷ 4, and of that at each of
/// the others, (1 − √5) ÷ 4: the one linear field through the four, read there.
const OWN: f64 = 1.927_050_983_124_842_4;
const OTHER: f64 = -0.309_016_994_374_947_45;

/// The corners each midnode lies between.
pub(super) const EDGES: [[usize; 2]; 6] = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]];

/// What a mesh's movements come to.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Worked {
    /// The force the stress puts on each node, which the load there balances.
    pub internal: Vec<[f64; 3]>,
    /// The size of what each of those forces is a difference of, as the movements bring it.
    /// A rounding of one part in 2⁵² in each movement can change the force by 2⁻⁵² of this.
    pub moving: Vec<[f64; 3]>,
    /// The same as the shape brings it: the Jacobian is a sum of its own, here and in `ccx`,
    /// and its last bits multiply the whole movement.
    pub shaping: Vec<[f64; 3]>,
    pub stress: Vec<NodeStress>,
    /// The greatest size of any of the stress's six parts, at any of the points.
    pub sharpest: f64,
}

/// The stress at a node, from every element that has it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeStress {
    /// The plain mean of theirs.
    pub mean: Tensor,
    /// The least and the greatest von Mises stress among them, which a mean hides.
    pub least: f64,
    pub greatest: f64,
    /// The element whose the greatest is, counted from 0: the first of two alike.
    // SEAM: SIM.10's, which judges a peak by how bent that element is (`Mesh::jacobian_ratio`).
    pub greatest_in: u32,
}

/// Works out what `movements`, one for each of `mesh`'s nodes, do to a part of `material`.
pub(super) fn work(mesh: &Mesh, material: Lame, movements: &[[f64; 3]]) -> Result<Worked, Fault> {
    let (nodes, elements) = (mesh.nodes.len(), mesh.elements.len());
    let _span = tracing::debug_span!("work_stress", nodes, elements).entered();
    let mut worked = Worked {
        internal: vec![[0.0; 3]; nodes],
        moving: vec![[0.0; 3]; nodes],
        shaping: vec![[0.0; 3]; nodes],
        stress: vec![
            NodeStress {
                mean: [0.0; 6],
                least: f64::INFINITY,
                greatest: f64::NEG_INFINITY,
                greatest_in: 0,
            };
            nodes
        ],
        sharpest: 0.0,
    };
    let mut having = vec![0_u32; nodes];
    let slopes = points().map(slopes);
    for (element, has) in mesh.elements.iter().enumerate() {
        let has = has.map(|node| node as usize);
        let places = has.map(|node| mesh.nodes[node]);
        let moved = has.map(|node| movements[node]);
        let mut stresses = [[0.0; 6]; 4];
        for (stress, slopes) in stresses.iter_mut().zip(&slopes) {
            let Some(at) = Point::new(&places, slopes) else {
                return Err(Fault::Folded { element });
            };
            let forces = at.forces(material, &places, &moved, slopes);
            *stress = forces.stress;
            for part in stress {
                worked.sharpest = worked.sharpest.max(part.abs());
            }
            for (k, &node) in has.iter().enumerate() {
                for axis in 0..3 {
                    worked.internal[node][axis] += forces.internal[k][axis];
                    worked.moving[node][axis] += forces.moving[k][axis];
                    worked.shaping[node][axis] += forces.shaping[k][axis];
                }
            }
        }
        for (node, stress) in has.into_iter().zip(to_nodes(&stresses)) {
            let size = von_mises(&stress);
            let all = &mut worked.stress[node];
            for (sum, part) in all.mean.iter_mut().zip(stress) {
                *sum += part;
            }
            all.least = all.least.min(size);
            if size > all.greatest {
                (all.greatest, all.greatest_in) = (size, element as u32);
            }
            having[node] += 1;
        }
    }
    for (stress, having) in worked.stress.iter_mut().zip(having) {
        stress.mean = stress.mean.map(|sum| sum / f64::from(having));
    }
    Ok(worked)
}

/// The stiffness's own block at each of `mesh`'s nodes: the force a movement of that node by
/// itself brings on it is the block times the movement, in newtons a millimetre.
pub(super) fn stiffness(mesh: &Mesh, material: Lame) -> Result<Vec<Tensor>, Fault> {
    let (nodes, elements) = (mesh.nodes.len(), mesh.elements.len());
    let _span = tracing::debug_span!("work_stiffness", nodes, elements).entered();
    let mut blocks = vec![[0.0; 6]; nodes];
    let slopes = points().map(slopes);
    for (element, has) in mesh.elements.iter().enumerate() {
        let has = has.map(|node| node as usize);
        let places = has.map(|node| mesh.nodes[node]);
        for slopes in &slopes {
            let at = Point::new(&places, slopes).ok_or(Fault::Folded { element })?;
            for (node, [x, y, z]) in has.into_iter().zip(at.gradients) {
                // (λ + μ) g ⊗ g + μ |g|² I, for a node whose shape function's gradient is g.
                let across = at.volume * (material.lambda + material.mu);
                let all = at.volume * material.mu * (x * x + y * y + z * z);
                let block = &mut blocks[node];
                for (sum, by) in block
                    .iter_mut()
                    .zip([x * x, y * y, z * z, x * y, y * z, z * x])
                {
                    *sum += across * by;
                }
                for sum in &mut block[..3] {
                    *sum += all;
                }
            }
        }
    }
    Ok(blocks)
}

/// The von Mises stress of `stress`.
pub fn von_mises(stress: &Tensor) -> f64 {
    let [x, y, z, xy, yz, zx] = *stress;
    let apart = (x - y) * (x - y) + (y - z) * (y - z) + (z - x) * (z - x);
    (apart / 2.0 + 3.0 * (xy * xy + yz * yz + zx * zx)).sqrt()
}

/// Where the four points are: each a share of each corner.
fn points() -> [[f64; 4]; 4] {
    let mut points = [[FAR; 4]; 4];
    for (at, point) in points.iter_mut().enumerate() {
        point[at] = NEAR;
    }
    points
}

/// Where an element is judged ([`folded`]): at its ten nodes, and at the four points it's
/// worked at. How its shape functions change is given for each.
pub(super) fn judged() -> [[[f64; 3]; 10]; 14] {
    let worked = points();
    std::array::from_fn(|point| {
        slopes(match point {
            0..4 => share(&[point], 1.0),
            4..10 => share(&EDGES[point - 4], 0.5),
            _ => worked[point - 10],
        })
    })
}

/// The point that's `each` of these corners, and none of the others.
fn share(corners: &[usize], each: f64) -> [f64; 4] {
    std::array::from_fn(|corner| if corners.contains(&corner) { each } else { 0.0 })
}

/// Whether an element with nodes at `places` turns inside out, or has no volume, at any of the
/// points it's [`judged`] at.
pub(super) fn folded(places: &[[f64; 3]; 10], judged: &[[[f64; 3]; 10]; 14]) -> bool {
    let mut at = judged.iter().map(|slopes| outer(places, slopes));
    at.any(|jacobian| determinant(&jacobian).is_none())
}

impl Mesh {
    /// The least of an element's Jacobian determinants over the greatest, of those at the
    /// points it's [`judged`] at: 1 with straight sides, and the nearer 0 the nearer it is to
    /// folding, down to 0 where it has. None of an element that isn't there.
    // SEAM: SIM.10's, of the element a peak is in (`NodeStress::greatest_in`): in one that all
    // but folds, the peak is the mesh's and not the body's.
    pub fn jacobian_ratio(&self, element: u32) -> Option<f64> {
        let has = self.elements.get(element as usize)?;
        let places = has.map(|node| self.nodes[node as usize]);
        let (mut least, mut greatest) = (f64::INFINITY, 0.0_f64);
        for slopes in &judged() {
            let there = determinant(&outer(&places, slopes)).map_or(0.0, |(_, there)| there);
            least = least.min(there);
            greatest = greatest.max(there);
        }
        Some(if greatest > 0.0 {
            least / greatest
        } else {
            0.0
        })
    }
}

/// How each corner's share changes along the element's own three axes, which run from its
/// first corner to the others.
pub(super) const CORNERS: [[f64; 3]; 4] = [
    [-1.0, -1.0, -1.0],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
];

/// The ten nodes' shape functions, `at` a point's shares L of the corners: a corner's is
/// L(2L − 1), and a midnode's 4 times its two corners' shares.
pub(super) fn shapes(at: [f64; 4]) -> [f64; 10] {
    std::array::from_fn(|node| match node.checked_sub(4) {
        None => at[node] * (2.0 * at[node] - 1.0),
        Some(edge) => {
            let [a, b] = EDGES[edge];
            4.0 * at[a] * at[b]
        }
    })
}

/// How each of them changes along the element's axes there.
pub(super) fn slopes(at: [f64; 4]) -> [[f64; 3]; 10] {
    std::array::from_fn(|node| {
        std::array::from_fn(|axis| match node.checked_sub(4) {
            None => (4.0 * at[node] - 1.0) * CORNERS[node][axis],
            Some(edge) => {
                let [a, b] = EDGES[edge];
                4.0 * (at[a] * CORNERS[b][axis] + at[b] * CORNERS[a][axis])
            }
        })
    })
}

/// One of an element's points: the volume that's worked at it, the inverse of its Jacobian,
/// and how the ten shape functions change along x, y, and z there.
struct Point {
    volume: f64,
    inverse: Square,
    gradients: [[f64; 3]; 10],
}

/// What a point adds for each of its element's ten nodes, as [`Worked`] has it, and its
/// stress.
struct Forces {
    stress: Tensor,
    internal: [[f64; 3]; 10],
    moving: [[f64; 3]; 10],
    shaping: [[f64; 3]; 10],
}

impl Point {
    /// None where the element turns inside out there, or has no volume.
    fn new(places: &[[f64; 3]; 10], slopes: &[[f64; 3]; 10]) -> Option<Self> {
        let j = outer(places, slopes);
        let (first, determinant) = determinant(&j)?;
        let inverse = [
            [
                first[0] / determinant,
                (j[0][2] * j[2][1] - j[0][1] * j[2][2]) / determinant,
                (j[0][1] * j[1][2] - j[0][2] * j[1][1]) / determinant,
            ],
            [
                first[1] / determinant,
                (j[0][0] * j[2][2] - j[0][2] * j[2][0]) / determinant,
                (j[0][2] * j[1][0] - j[0][0] * j[1][2]) / determinant,
            ],
            [
                first[2] / determinant,
                (j[0][1] * j[2][0] - j[0][0] * j[2][1]) / determinant,
                (j[0][0] * j[1][1] - j[0][1] * j[1][0]) / determinant,
            ],
        ];
        Some(Self {
            volume: WEIGHT * determinant,
            gradients: slopes.map(|slope| by_row(slope, &inverse)),
            inverse,
        })
    }

    fn forces(
        &self,
        material: Lame,
        places: &[[f64; 3]; 10],
        moved: &[[f64; 3]; 10],
        slopes: &[[f64; 3]; 10],
    ) -> Forces {
        let gradient = outer(moved, &self.gradients);
        let stress = strained(material.lambda, material.mu, &gradient);
        // The rest is on sizes: H of the movement's gradient, H of |g| · P, |σ|, and t.
        let sizes = |ten: &[[f64; 3]; 10]| ten.map(|row| row.map(f64::abs));
        let sizes_of = |of: &Square| of.map(|row| row.map(f64::abs));
        let (lambda, mu) = (material.lambda.abs(), material.mu);
        let gradients = sizes(&self.gradients);
        let inverse = sizes_of(&self.inverse);
        let by_moving = strained(lambda, mu, &outer(&sizes(moved), &gradients));
        // How far the Jacobian can be out, E, and P, that carried to a gradient.
        let out = outer(&sizes(places), &sizes(slopes));
        let carried = out.map(|row| by_row(row, &inverse));
        let trace = carried[0][0] + carried[1][1] + carried[2][2];
        let by_shape = strained(
            lambda,
            mu,
            &sizes_of(&gradient).map(|row| by_row(row, &carried)),
        );
        let stressed = stress.map(f64::abs);
        let worth = |force: [f64; 3]| force.map(|part| self.volume * part);
        Forces {
            stress,
            internal: self.gradients.map(|g| worth(pushed(&stress, g))),
            moving: gradients.map(|g| worth(pushed(&by_moving, g))),
            shaping: gradients.map(|g| {
                let of_strain = pushed(&by_shape, g);
                let of_gradient = pushed(&stressed, by_row(g, &carried));
                let of_volume = pushed(&stressed, g);
                worth(std::array::from_fn(|axis| {
                    of_strain[axis] + of_gradient[axis] + trace * of_volume[axis]
                }))
            }),
        }
    }
}

/// The cofactors of a Jacobian's first row, and so its determinant. None where the element
/// turns inside out there, or has no volume.
fn determinant(j: &Square) -> Option<([f64; 3], f64)> {
    let first = [
        j[1][1] * j[2][2] - j[1][2] * j[2][1],
        j[1][2] * j[2][0] - j[1][0] * j[2][2],
        j[1][0] * j[2][1] - j[1][1] * j[2][0],
    ];
    let determinant = j[0][0] * first[0] + j[0][1] * first[1] + j[0][2] * first[2];
    (determinant.is_finite() && determinant > 0.0).then_some((first, determinant))
}

/// Σ a ⊗ b over ten nodes.
pub(super) fn outer(a: &[[f64; 3]; 10], b: &[[f64; 3]; 10]) -> Square {
    let mut sum = [[0.0; 3]; 3];
    for (a, b) in a.iter().zip(b) {
        for (row, part) in sum.iter_mut().zip(a) {
            for (sum, by) in row.iter_mut().zip(b) {
                *sum += part * by;
            }
        }
    }
    sum
}

/// The row `a` times the matrix `m`.
fn by_row(a: [f64; 3], m: &Square) -> [f64; 3] {
    std::array::from_fn(|axis| a[0] * m[0][axis] + a[1] * m[1][axis] + a[2] * m[2][axis])
}

/// λ tr(a) I + μ(a + aᵀ): a gradient's stress.
fn strained(lambda: f64, mu: f64, a: &Square) -> Tensor {
    let all = lambda * (a[0][0] + a[1][1] + a[2][2]);
    [
        all + 2.0 * mu * a[0][0],
        all + 2.0 * mu * a[1][1],
        all + 2.0 * mu * a[2][2],
        mu * (a[0][1] + a[1][0]),
        mu * (a[1][2] + a[2][1]),
        mu * (a[2][0] + a[0][2]),
    ]
}

/// `stress`, or any tensor like it, times the vector `g`.
pub(super) fn pushed(stress: &Tensor, g: [f64; 3]) -> [f64; 3] {
    let [x, y, z, xy, yz, zx] = *stress;
    [
        x * g[0] + xy * g[1] + zx * g[2],
        xy * g[0] + y * g[1] + yz * g[2],
        zx * g[0] + yz * g[1] + z * g[2],
    ]
}

/// The stress at an element's ten nodes, from that at its four points.
fn to_nodes(points: &[Tensor; 4]) -> [Tensor; 10] {
    let corner = |own: usize| -> Tensor {
        std::array::from_fn(|part| {
            let mut others = 0.0;
            for (at, point) in points.iter().enumerate() {
                if at != own {
                    others += point[part];
                }
            }
            OWN * points[own][part] + OTHER * others
        })
    };
    let corners: [Tensor; 4] = std::array::from_fn(corner);
    std::array::from_fn(|node| match node.checked_sub(4) {
        None => corners[node],
        Some(edge) => {
            let [a, b] = EDGES[edge];
            std::array::from_fn(|part| (corners[a][part] + corners[b][part]) / 2.0)
        }
    })
}
