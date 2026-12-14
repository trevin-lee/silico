//! For the kernel's helix tests (docs/ports/helix.md, section 7.3): profiles as the kernel
//! takes them, on the XZ plane, whose sketch x is model x and sketch y model z, so the Z axis
//! lies in it, and a profile at positive x is where a helix about it starts.
#![allow(dead_code)]

use silico_kernel::{Axis, Curve, FaceRegions, Region, SketchPlane};

/// The model's Z axis, through the origin.
pub const Z: Axis = Axis {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
};

pub fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

/// One region on `plane`, its `outer` loop and its `holes`.
pub fn on(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
    FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    }
}

/// One region on the XZ plane, with no holes.
pub fn xz(outer: Vec<Curve>) -> FaceRegions {
    on(SketchPlane::Xz, outer, vec![])
}

/// The closed loop of lines through `points`, in order, the last back to the first.
pub fn closed(points: &[[f64; 2]]) -> Vec<Curve> {
    (0..points.len())
        .map(|i| line(points[i], points[(i + 1) % points.len()]))
        .collect()
}

/// A disc of radius `r` at `(x, z)`.
pub fn disc(x: f64, z: f64, r: f64) -> FaceRegions {
    xz(vec![Curve::Circle {
        center: [x, z],
        radius: r,
    }])
}

/// The rectangle from `x0` to `x1` and `z0` to `z1`, counter-clockwise from its lowest
/// corner.
pub fn rectangle(x0: f64, z0: f64, x1: f64, z1: f64) -> FaceRegions {
    xz(closed(&[[x0, z0], [x1, z0], [x1, z1], [x0, z1]]))
}
