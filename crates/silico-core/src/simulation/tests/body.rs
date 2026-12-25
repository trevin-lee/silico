//! A block's faces for the tests: which facets of its mesh are on each, and each as the
//! kernel would describe it.

use silico_protocol::Axis;
use silico_protocol::describe::{FaceDescription, FaceOrientation, Surface};

use super::super::*;
use super::block::block;

/// A flat face with this unit normal out of the body.
pub(super) fn flat(normal: [f64; 3], area: f64) -> FaceDescription {
    FaceDescription {
        surface: Surface::Plane {
            normal,
            location: [0.0; 3],
        },
        area,
        centroid: [0.0; 3],
        orientation: FaceOrientation::Forward,
    }
}

/// A cylinder's side about Z. Nothing here reads more of it than its area.
pub(super) fn round(radius: f64, area: f64) -> FaceDescription {
    FaceDescription {
        surface: Surface::Cylinder {
            axis: Axis {
                origin: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            },
            radius,
        },
        ..flat([0.0, 0.0, 1.0], area)
    }
}

/// The skin of [`block`]'s mesh of `cells`, whatever place it's in: each facet on the block's
/// face least along x (0) or greatest (1), least along y (2) or greatest (3), or least along z
/// (4) or greatest (5). Its nodes are in no one order seen from outside.
pub(super) fn facets(cells: [usize; 3]) -> Vec<Facet> {
    let straight = block(cells, |at| at);
    let mut facets = Vec::new();
    for has in straight.elements() {
        for side in [
            [0, 1, 2, 4, 5, 6],
            [0, 1, 3, 4, 8, 7],
            [1, 2, 3, 5, 9, 8],
            [0, 2, 3, 6, 9, 7],
        ] {
            let nodes = side.map(|node| has[node]);
            for face in 0..6 {
                let (axis, reach) = ((face / 2) as usize, f64::from(face % 2));
                let on = |node: &u32| straight.nodes()[*node as usize][axis] == reach;
                if nodes.iter().all(on) {
                    facets.push(Facet { face, nodes });
                }
            }
        }
    }
    facets
}

/// A block's six faces, in that order: its three sides' normals along its own axes, which
/// `set` turns, and its lengths along them.
pub(super) fn sides(
    [x, y, z]: [f64; 3],
    set: impl Fn([f64; 3]) -> [f64; 3],
) -> Vec<FaceDescription> {
    let mut faces = Vec::new();
    for (axis, area) in [(0, y * z), (1, z * x), (2, x * y)] {
        for out in [-1.0, 1.0] {
            let mut normal = [0.0; 3];
            normal[axis] = out;
            faces.push(flat(set(normal), area));
        }
    }
    faces
}

/// Whether each component is within `most` of what it was worked to be.
#[track_caller]
pub(super) fn near(got: [f64; 3], by_hand: [f64; 3], most: f64) {
    let close = got.iter().zip(by_hand).all(|(a, b)| (a - b).abs() <= most);
    assert!(close, "{got:?} and not {by_hand:?}");
}
