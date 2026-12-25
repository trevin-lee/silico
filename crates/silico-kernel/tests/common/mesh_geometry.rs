//! Vector arithmetic on points and normals, directions, polygons, and rotations by hand, and
//! for the mesh tests a mesh's triangles by face and a cylinder to mesh.

use std::f64::consts::PI;

use silico_kernel::{Mesh, Primitive, Shape, make};
use silico_protocol::Profile;

pub use silico_protocol::vec3::{cross, dot, norm, sub};

/// A unit vector from two angles.
pub fn direction(polar: f64, azimuth: f64) -> [f64; 3] {
    let (sp, cp) = (libm::sin(polar), libm::cos(polar));
    [sp * libm::cos(azimuth), sp * libm::sin(azimuth), cp]
}

/// A convex polygon of `n` corners on a circle of radius `r` about `origin`, in the plane
/// of normal `n̂`, counterclockwise seen from its tip.
pub fn polygon(origin: [f64; 3], normal: [f64; 3], r: f64, corners: usize, turn: f64) -> Profile {
    let helper = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = cross(normal, helper);
    let u = u.map(|x| x / norm(u));
    let v = cross(normal, u);
    let points = (0..corners)
        .map(|i| {
            let a = turn + 2.0 * PI * i as f64 / corners as f64;
            let (c, s) = (r * libm::cos(a), r * libm::sin(a));
            [0, 1, 2].map(|k| origin[k] + c * u[k] + s * v[k])
        })
        .collect();
    Profile { points }
}

/// Rodrigues: the rotation by `degrees` about `axis` (not unit), as a matrix.
pub fn rotation(axis: [f64; 3], degrees: f64) -> [[f64; 3]; 3] {
    let n = norm(axis);
    let [x, y, z] = axis.map(|a| a / n);
    let (s, c) = (
        libm::sin(degrees.to_radians()),
        libm::cos(degrees.to_radians()),
    );
    let t = 1.0 - c;
    [
        [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
        [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
        [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
    ]
}

/// `p` turned by `r`, then moved by `t`.
pub fn apply(r: &[[f64; 3]; 3], p: [f64; 3], t: [f64; 3]) -> [f64; 3] {
    let mut out = t;
    for (i, row) in r.iter().enumerate() {
        out[i] += dot(*row, p);
    }
    out
}

/// A normal, widened for arithmetic.
pub fn wide(n: [f32; 3]) -> [f64; 3] {
    n.map(f64::from)
}

/// The distance between two directions.
pub fn apart(a: [f64; 3], b: [f64; 3]) -> f64 {
    norm(sub(a, b))
}

/// The triangles of each face, as vertex indices.
pub fn faces(mesh: &Mesh) -> Vec<Vec<[u32; 3]>> {
    let mut faces = vec![Vec::new(); mesh.face_triangles.len()];
    for (t, face) in mesh.triangles.iter().zip(mesh.triangle_faces()) {
        faces[face as usize].push(*t);
    }
    faces
}

pub fn cylinder(radius: f64, height: f64) -> Shape {
    make(&Primitive::Cylinder { radius, height }).unwrap()
}
