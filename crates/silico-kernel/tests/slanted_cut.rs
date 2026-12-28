//! A slanted hole through a tube, OCCT's own bugs/modalg_7/bug24905 drawn as Silico draws it:
//! a tube of radii 65 and 75, 1000 long about z, and a rod of radius 50 and 4000 long, its
//! axis leaning 13° from the tube's in the xz plane and 50 from it along y. The rod's side
//! touches the plane y = 0, which holds the tube's axis and both its walls' seams (at +x,
//! where a circle's one vertex is).
//!
//! The right volumes are integrated, by no kernel. At each y the rod's section is the strip
//! |x cos 13° − z sin 13°| < √(50² − (y − 50)²), the tube's is √(65² − y²) < |x| <
//! √(75² − y²) with |z| < 500, and the area they share is a sum of trapezia; that's
//! integrated over y from 0 to 75 by the tanh-sinh rule, split where the inner wall ends (65)
//! and where the rod leaves the tube's ends (26.3694735 and 34.2009395). The same volume in
//! the tube's own cylindrical coordinates, by the midpoint rule, converges on it (857,820.5
//! and 857,818.45 on two finer grids).
//!
//! Each is held to a thousandth: a boolean's result is within its fuzzy value (4.05e-3) times
//! its area of the exact one (docs/ports/booleans.md, "What the fuzzy value merges"), 795 mm³
//! for the common's 196,255 mm² and 3,007 for the cut's 742,474.

use super::logs::warnings_of;

use std::f64::consts::PI;

use silico_kernel::{
    BooleanOp, Curve, FaceRegions, Region, Shape, SketchPlane, boolean, make_faces, prism,
    summarize,
};
use silico_protocol::FaceFrame;

/// What the tube and the rod share, integrated as above.
const COMMON: f64 = 857_818.141_121;
/// The tube: π(75² − 65²) · 1000.
const TUBE: f64 = 1_400_000.0 * PI;
/// The rod: π · 50² · 4000.
const ROD: f64 = 10_000_000.0 * PI;

fn circle(center: [f64; 2], radius: f64) -> Vec<Curve> {
    vec![Curve::Circle { center, radius }]
}

fn swept(
    plane: SketchPlane,
    outer: Vec<Curve>,
    holes: Vec<Vec<Curve>>,
    normal: [f64; 3],
    half: f64,
) -> Shape {
    let faces = make_faces(&FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    })
    .unwrap();
    prism(
        &faces.shape,
        normal.map(|c| -half * c),
        normal.map(|c| 2.0 * half * c),
    )
    .unwrap()
    .shape
}

fn tube() -> Shape {
    let (outer, inner) = (circle([0.0, 0.0], 75.0), circle([0.0, 0.0], 65.0));
    swept(SketchPlane::Xy, outer, vec![inner], [0.0, 0.0, 1.0], 500.0)
}

fn rod() -> Shape {
    let lean = 13f64.to_radians();
    let normal = [libm::sin(lean), 0.0, libm::cos(lean)];
    let frame = FaceFrame::from_normal([0.0; 3], normal, [1.0, 0.0, 0.0]).unwrap();
    swept(
        SketchPlane::Face(frame),
        circle([0.0, 50.0], 50.0),
        Vec::new(),
        normal,
        2000.0,
    )
}

/// That `op` of the tube and the rod is one valid solid within a thousandth of `want`.
#[track_caller]
fn assert_right(op: BooleanOp, want: f64) {
    let (tube, rod) = (tube(), rod());
    assert!((summarize(&tube).unwrap().volume / TUBE - 1.0).abs() < 1e-9);
    assert!((summarize(&rod).unwrap().volume / ROD - 1.0).abs() < 1e-9);
    let (built, warnings) = warnings_of(|| boolean(op, &tube, &rod).unwrap());
    let s = summarize(&built.shape).unwrap();
    println!("P kernel {op:?}: {s:?} for {want}; warnings: {warnings}");
    assert!(s.valid, "{op:?}: {s:?}");
    assert!(
        (s.volume / want - 1.0).abs() < 1e-3,
        "{op:?}: {} for {want}, valid: {s:?}",
        s.volume
    );
}

#[test]
fn what_a_tube_and_a_slanted_rod_share_is_as_integrated() {
    assert_right(BooleanOp::Common, COMMON);
}

#[test]
fn a_tube_cut_by_a_slanted_rod_is_as_integrated() {
    assert_right(BooleanOp::Cut, TUBE - COMMON);
}

#[test]
fn a_tube_fused_with_a_slanted_rod_is_as_integrated() {
    assert_right(BooleanOp::Fuse, TUBE + ROD - COMMON);
}
