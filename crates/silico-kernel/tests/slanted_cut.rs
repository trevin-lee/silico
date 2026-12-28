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

/// The same tube made of a disc and a bore cut through it. A ring's inner circle is drawn
/// against its plane's normal, being a hole, so the ring's bore runs the other way from its
/// outside; this one, a circle of its own, runs the same way.
fn bored() -> Shape {
    let up = [0.0, 0.0, 1.0];
    let disc = swept(
        SketchPlane::Xy,
        circle([0.0, 0.0], 75.0),
        Vec::new(),
        up,
        500.0,
    );
    let bore = swept(
        SketchPlane::Xy,
        circle([0.0, 0.0], 65.0),
        Vec::new(),
        up,
        600.0,
    );
    boolean(BooleanOp::Cut, &disc, &bore).unwrap().shape
}

/// The rod drawn on a plane whose x follows `axis`, on which its centre is at `center`, and
/// slid `along` the tube. Its seam is on its +x side, so `axis` says where that is.
fn rod(axis: [f64; 3], center: [f64; 2], along: f64) -> Shape {
    let lean = 13f64.to_radians();
    let normal = [libm::sin(lean), 0.0, libm::cos(lean)];
    // On the plane through (0, 0, along), its origin the foot of the normal from the global
    // origin, so the centre is set off by (0, 0, along)'s own place on it.
    let frame = FaceFrame::from_normal([0.0, 0.0, along], normal, axis).unwrap();
    let from = [-frame.origin[0], -frame.origin[1], along - frame.origin[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let center = [
        center[0] + dot(from, frame.x),
        center[1] + dot(from, frame.y),
    ];
    swept(
        SketchPlane::Face(frame),
        circle(center, 50.0),
        Vec::new(),
        normal,
        2000.0,
    )
}

/// The rod's four seams, each its plane's x and its centre on that plane: in the plane it
/// leans in, or square to it, towards the tube's axis or away.
const SEAMS: [([f64; 3], [f64; 2]); 4] = [
    ([1.0, 0.0, 0.0], [0.0, 50.0]),
    ([0.0, 1.0, 0.0], [50.0, 0.0]),
    ([-1.0, 0.0, 0.0], [0.0, -50.0]),
    ([0.0, -1.0, 0.0], [-50.0, 0.0]),
];

/// That `op` of the tube and the rod is one valid solid within a thousandth of `want`.
#[track_caller]
fn assert_right(op: BooleanOp, want: f64) {
    assert_right_from(&tube(), 0, op, want);
}

/// The same of `tube`, with the rod's seam `SEAMS[seam]`.
#[track_caller]
fn assert_right_from(tube: &Shape, seam: usize, op: BooleanOp, want: f64) {
    let (axis, center) = SEAMS[seam];
    let rod = rod(axis, center, 0.0);
    assert!((summarize(tube).unwrap().volume / TUBE - 1.0).abs() < 1e-9);
    assert!((summarize(&rod).unwrap().volume / ROD - 1.0).abs() < 1e-9);
    let (built, warnings) = warnings_of(|| boolean(op, tube, &rod).unwrap());
    let s = summarize(&built.shape).unwrap();
    println!("P kernel {op:?}, x {axis:?}: {s:?} for {want}; warnings: {warnings}");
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

// The rod drawn on the same plane with its x along +y instead, so its seam is on the side
// away from the tube's axis. The same solids, and the same volumes.

#[test]
fn what_a_tube_and_a_slanted_rod_drawn_along_y_share_is_as_integrated() {
    assert_right_from(&tube(), 1, BooleanOp::Common, COMMON);
}

#[test]
fn a_tube_cut_by_a_slanted_rod_drawn_along_y_is_as_integrated() {
    assert_right_from(&tube(), 1, BooleanOp::Cut, TUBE - COMMON);
}

#[test]
fn a_tube_fused_with_a_slanted_rod_drawn_along_y_is_as_integrated() {
    assert_right_from(&tube(), 1, BooleanOp::Fuse, TUBE + ROD - COMMON);
}

#[test]
fn what_a_bored_tube_and_a_slanted_rod_drawn_along_y_share_is_as_integrated() {
    assert_right_from(&bored(), 1, BooleanOp::Common, COMMON);
}

#[test]
fn a_bored_tube_cut_by_a_slanted_rod_drawn_along_y_is_as_integrated() {
    assert_right_from(&bored(), 1, BooleanOp::Cut, TUBE - COMMON);
}

#[test]
fn a_bored_tube_fused_with_a_slanted_rod_drawn_along_y_is_as_integrated() {
    assert_right_from(&bored(), 1, BooleanOp::Fuse, TUBE + ROD - COMMON);
}

/// What the tube and the rod share with the rod slid 0, 2.5, 5, ..., 30 along the tube, either
/// way: integrated as `COMMON` is.
const SLID: [f64; 13] = [
    857_818.141_121,
    857_807.748_313,
    857_777.924_238,
    857_724.516_332,
    857_643.352_759,
    857_530.849_992,
    857_383.825_566,
    857_199.394_409,
    856_974.904_08,
    856_707.891_042,
    856_396.049_449,
    856_037.207_933,
    855_629.311_778,
];

#[test]
fn a_tube_cut_by_the_rod_slid_along_it_is_as_integrated_wherever_its_seam_is() {
    assert_slid_right("ring", &tube());
}

#[test]
fn a_bored_tube_cut_by_the_rod_slid_along_it_is_as_integrated_wherever_its_seam_is() {
    assert_slid_right("bored", &bored());
}

#[track_caller]
fn assert_slid_right(made: &str, tube: &Shape) {
    let mut wrong = Vec::new();
    for (axis, center) in SEAMS {
        let mut of_seam = 0;
        for k in -12_i32..=12 {
            let along = 2.5 * f64::from(k);
            let want = TUBE - SLID[k.unsigned_abs() as usize];
            let said = match boolean(BooleanOp::Cut, tube, &rod(axis, center, along)) {
                Ok(built) => {
                    let s = summarize(&built.shape).unwrap();
                    if (s.volume / want - 1.0).abs() < 1e-3 {
                        continue;
                    }
                    format!("{} of {want}, valid {}", s.volume, s.valid)
                }
                Err(refused) => format!("{refused:?}"),
            };
            of_seam += 1;
            println!("P slid {made} x {axis:?} along {along}: {said}");
            wrong.push((axis, along));
        }
        println!("P slid {made} x {axis:?}: {of_seam} of 25 wrong");
    }
    assert!(wrong.is_empty(), "{} of 100: {wrong:?}", wrong.len());
}
