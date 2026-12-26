//! Vector arithmetic on points and normals, rotations by hand, and for the mesh tests a
//! mesh's triangles by face and round solids to mesh.

use silico_kernel::{BooleanOp, Mesh, Primitive, Shape, boolean, make, translate};

pub use silico_protocol::vec3::{cross, dot, norm, sub};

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

pub fn cone(radius1: f64, radius2: f64, height: f64) -> Shape {
    make(&Primitive::Cone {
        radius1,
        radius2,
        height,
    })
    .unwrap()
}

pub fn torus(major_radius: f64, minor_radius: f64) -> Shape {
    make(&Primitive::Torus {
        major_radius,
        minor_radius,
    })
    .unwrap()
}

pub fn cut(base: &Shape, tool: &Shape) -> Shape {
    boolean(BooleanOp::Cut, base, tool).unwrap().shape
}

pub fn moved(shape: &Shape, by: [f64; 3]) -> Shape {
    translate(shape, by).unwrap().shape
}
