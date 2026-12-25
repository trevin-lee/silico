//! For the tests of distances (`silico_kernel::distance` and `point_distance`) and of an
//! edge's sides (`edge_sides`): a cube at the origin, a shape's edges and vertices found by
//! where they are, and why an edge's sides were refused.

use silico_kernel::{Primitive, Shape, describe_whole, edge_sides, make};
use silico_protocol::{EdgeDescription, ElementKind, ElementRef, Refusal, SidesTrouble};

/// A cube of `side` at the origin: Face1 x = 0, Face2 x = side, Face3 y = 0, Face4 y = side,
/// Face5 z = 0, Face6 z = side.
pub fn cube(side: f64) -> Shape {
    make(&Primitive::Box {
        dx: side,
        dy: side,
        dz: side,
    })
    .unwrap()
}

/// The number of `shape`'s edge from `a` to `b`, either way along it.
pub fn edge_between(shape: &Shape, a: [f64; 3], b: [f64; 3]) -> ElementRef {
    let d = describe_whole(shape).unwrap();
    let i = d
        .edges
        .iter()
        .position(|e| (e.start == a && e.end == b) || (e.start == b && e.end == a))
        .unwrap();
    ElementRef::edge(u32::try_from(i + 1).unwrap())
}

/// The number of `shape`'s vertex at `at`.
pub fn vertex_at(shape: &Shape, at: [f64; 3]) -> ElementRef {
    let d = describe_whole(shape).unwrap();
    let i = d.vertices.iter().position(|v| *v == at).unwrap();
    ElementRef {
        kind: ElementKind::Vertex,
        index: u32::try_from(i + 1).unwrap(),
    }
}

/// The number of the one edge of `shape` that `is` picks.
pub fn edge_where(shape: &Shape, is: impl Fn(&EdgeDescription) -> bool) -> u32 {
    let edges = describe_whole(shape).unwrap().edges;
    let found: Vec<u32> = (1..)
        .zip(&edges)
        .filter(|(_, e)| is(e))
        .map(|(n, _)| n)
        .collect();
    assert_eq!(found.len(), 1, "{found:?} of {edges:?}");
    found[0]
}

/// The number of the one edge of `shape` whose middle is `at`.
pub fn edge_at(shape: &Shape, at: [f64; 3]) -> u32 {
    edge_where(shape, |e| {
        (0..3).all(|k| (e.middle[k] - at[k]).abs() < 1e-6)
    })
}

/// Why `edge` of `shape` has no sides at `point`, the refusal naming it.
#[track_caller]
pub fn trouble(shape: &Shape, edge: u32, point: [f64; 3]) -> SidesTrouble {
    let refused = edge_sides(shape, edge, point).unwrap_err();
    match *refused.refusal() {
        Refusal::EdgeSidesRefused {
            edge: named,
            trouble,
        } => {
            assert_eq!(named, edge);
            trouble
        }
        _ => panic!("{refused:?}"),
    }
}
