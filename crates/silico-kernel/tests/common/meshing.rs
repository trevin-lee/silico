//! For the mesh worker's tests: a solid meshed through the worker and checked, as the core does
//! with a study's body, and what's measured of its mesh by hand or by OCCT, never by Gmsh.

use std::collections::BTreeMap;

use super::exported::data;
use super::kernel::mesher;

use silico_core::document::Length;
use silico_core::mesh_worker::{Mesher as _, Meshing, NoMesh};
use silico_core::simulation::{Mesh, Meshed, Sizes, Sound};
use silico_kernel::{Shape, point_distance, translate};
use silico_protocol::ElementRef;

/// The study every mesh here is for.
pub const STUDY: Meshing<'static> = Meshing {
    id: "y0000001",
    name: "Bracket under load",
};

/// Elements of `size` mm, down to `least`, 12 round a turn.
pub fn sizes(size: f64, least: f64) -> Sizes {
    let length = |mm| Length::rounded(mm).unwrap();
    Sizes {
        size: length(size),
        least: length(least),
        ..Sizes::new(length(size))
    }
}

/// What a new worker answers for `shape`.
pub fn made(shape: &Shape, sizes: Sizes) -> Result<Meshed, NoMesh> {
    mesher().mesh(&data(shape), sizes, STUDY, &|_| ())
}

/// `made`, of `shape`, checked as the core checks a study's mesh.
pub fn checked(shape: &Shape, made: Meshed) -> Result<Sound, NoMesh> {
    // A move keeps every element's number, and says which edges each face has.
    let moved = translate(shape, [0.0; 3]).unwrap();
    made.check(&moved.history.topology.face_edges)
        .map_err(NoMesh::Unsound)
}

/// `shape` meshed by a new worker, and checked.
pub fn meshed(shape: &Shape, sizes: Sizes) -> Result<Sound, NoMesh> {
    checked(shape, made(shape, sizes)?)
}

/// How many pieces each edge that has any is in, by its number.
pub fn pieces(sound: &Sound) -> BTreeMap<u32, usize> {
    let mut pieces = BTreeMap::new();
    for piece in sound.pieces() {
        *pieces.entry(piece.edge).or_insert(0) += 1;
    }
    pieces
}

/// The volume of a mesh's elements, curved as their middles curve them. An element's place is a
/// quadratic of its three coordinates, so the volume it takes for each is a cubic, which Keast's
/// five points integrate exactly.
pub fn volume(mesh: &Mesh) -> f64 {
    const CENTRE: [f64; 4] = [0.25; 4];
    let points = [(CENTRE, -2.0 / 15.0)].into_iter().chain((0..4).map(|i| {
        let mut at = [1.0 / 6.0; 4];
        at[i] = 0.5;
        (at, 3.0 / 40.0)
    }));
    let points: Vec<_> = points.collect();
    let mut volume = 0.0;
    for element in mesh.elements() {
        let nodes = element.map(|node| mesh.nodes()[node as usize]);
        for (at, weight) in &points {
            volume += weight * stretch(&nodes, at);
        }
    }
    volume
}

/// How much an element with these nodes stretches space at `at`, its four coordinates there:
/// the determinant of its place by the last three.
fn stretch(nodes: &[[f64; 3]; 10], at: &[f64; 4]) -> f64 {
    /// The corners each middle is between, in CalculiX's order.
    const BETWEEN: [[usize; 2]; 6] = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]];
    // Each coordinate's slope along the last three, the first being 1 less them.
    const SLOPE: [[f64; 3]; 4] = [
        [-1.0, -1.0, -1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let mut along = [[0.0; 3]; 3];
    for (node, place) in nodes.iter().enumerate() {
        for (k, along) in along.iter_mut().enumerate() {
            let slope = if node < 4 {
                (4.0 * at[node] - 1.0) * SLOPE[node][k]
            } else {
                let [a, b] = BETWEEN[node - 4];
                4.0 * (at[a] * SLOPE[b][k] + at[b] * SLOPE[a][k])
            };
            for (sum, x) in along.iter_mut().zip(place) {
                *sum += slope * x;
            }
        }
    }
    let [u, v, w] = along;
    u[0] * (v[1] * w[2] - v[2] * w[1]) - u[1] * (v[0] * w[2] - v[2] * w[0])
        + u[2] * (v[0] * w[1] - v[1] * w[0])
}

/// How far a node may be from the face or edge the worker says it's on, in millimetres: OCCT's
/// own tolerance, within which two of its points are one.
const ON: f64 = 1e-7;

/// Fails unless every facet's six nodes are on the face the worker says, and every piece's three
/// on its edge, by OCCT's distance from each: every `nth` facet and piece of each.
pub fn assert_on_their_own(what: &str, shape: &Shape, made: &Meshed, nth: usize) {
    let mut on = BTreeMap::<ElementRef, Vec<&[u32]>>::new();
    for (_, facet) in &made.facets {
        let face = ElementRef::face(facet.face);
        on.entry(face).or_default().push(&facet.nodes);
    }
    for piece in &made.pieces {
        let edge = ElementRef::edge(piece.edge);
        on.entry(edge).or_default().push(&piece.nodes);
    }
    for (element, all) in on {
        for &node in all.into_iter().step_by(nth).flatten() {
            let at = made.nodes[node as usize];
            let off = point_distance(shape, element, at).unwrap().distance;
            assert!(off <= ON, "{what}: {at:?} is {off} mm from {element:?}");
        }
    }
}
