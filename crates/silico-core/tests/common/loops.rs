//! For the loft matching's tests (docs/ports/loft.md, decision 3), on the fake kernel and
//! the real one: sections' loops as the matching takes them, and the planes they lie on.
#![allow(dead_code)]

use silico_core::document::ElementId;
use silico_core::loft::LoopCurve;
use silico_protocol::{Curve, FaceFrame, SketchPlane};

pub fn id(prefix: char, n: usize) -> ElementId {
    ElementId::new(&format!("{prefix}{n:07}")).unwrap()
}

pub fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> SketchPlane {
    SketchPlane::Face(FaceFrame { origin, x, y })
}

/// The plane parallel to xy at height `z`.
pub fn level(z: f64) -> SketchPlane {
    SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, z],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    })
}

/// The loop of lines through `points` in order, its points and lines numbered from `first`.
pub fn polygon(points: &[[f64; 2]], first: usize) -> Vec<LoopCurve> {
    let m = points.len();
    (0..m)
        .map(|i| LoopCurve {
            id: id('n', first + i),
            ends: Some([id('p', first + i), id('p', first + (i + 1) % m)]),
            sent: Curve::Line {
                start: points[i],
                end: points[(i + 1) % m],
            },
        })
        .collect()
}

pub fn circle(center: [f64; 2], radius: f64, n: usize) -> Vec<LoopCurve> {
    vec![LoopCurve {
        id: id('c', n),
        ends: None,
        sent: Curve::Circle { center, radius },
    }]
}
