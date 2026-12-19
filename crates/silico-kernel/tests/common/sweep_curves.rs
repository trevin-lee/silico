//! For the sweep's kernel tests (sweep_along.rs, adversarial_sweep_along.rs; docs/ports/
//! sweep.md): a profile's curves and loops as the kernel takes them, its faces, and the paths
//! they're swept along.
#![allow(dead_code)]

use std::f64::consts::{FRAC_PI_2, PI};

use silico_kernel::{Curve, FaceRegions, Region, Shape, SketchPlane, make_faces};
use silico_protocol::SweepPath;

pub fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

pub fn circle(center: [f64; 2], radius: f64) -> Curve {
    Curve::Circle { center, radius }
}

/// The arc about `center` of `radius` from angle `from` to `to` (clockwise where `to` is the
/// smaller), its ends `start` and `end`, given exactly so a path's curves meet exactly.
pub fn arc(
    center: [f64; 2],
    radius: f64,
    from: f64,
    to: f64,
    start: [f64; 2],
    end: [f64; 2],
) -> Curve {
    Curve::Arc {
        center,
        start,
        end,
        radius,
        start_angle: from,
        end_angle: to,
    }
}

/// The `w` × `h` rectangle from `(x, y)`, counter-clockwise from its lowest corner.
pub fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<Curve> {
    let p = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// A loop run the other way round: a hole's, from an outer loop's.
pub fn reversed(curves: Vec<Curve>) -> Vec<Curve> {
    curves
        .into_iter()
        .rev()
        .map(|c| match c {
            Curve::Line { start, end } => line(end, start),
            Curve::Circle { center, radius } => circle(center, radius),
            Curve::Arc {
                center,
                start,
                end,
                radius,
                start_angle,
                end_angle,
            } => arc(center, radius, end_angle, start_angle, end, start),
        })
        .collect()
}

/// One region on `plane`, its `outer` loop and its `holes`.
pub fn regions(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
    FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    }
}

/// The face OCCT makes of one region on `plane`.
pub fn face(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> Shape {
    make_faces(&regions(plane, outer, holes)).unwrap().shape
}

pub fn path(plane: SketchPlane, curves: Vec<Curve>) -> SweepPath {
    SweepPath { plane, curves }
}

/// The quarter arc of radius `r` on XZ from the origin, rising and turning toward +x about
/// `(r, 0, 0)`, to `(r, 0, r)`.
pub fn quarter(r: f64) -> SweepPath {
    path(
        SketchPlane::Xz,
        vec![arc([r, 0.0], r, PI, FRAC_PI_2, [0.0, 0.0], [r, r])],
    )
}
