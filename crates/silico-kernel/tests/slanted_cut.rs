//! A slanted hole through a tube, OCCT's own bugs/modalg_7/bug24905 drawn as Silico draws it
//! (docs/ports/booleans.md, "Known wrong results"), through the kernel: right to its volume by
//! hand (`common/slanted.rs`) in each arrangement here, but for a tube whose bore was cut
//! through a disc, less a rod whose seam is on its side away from the tube's axis, where
//! OCCT's one known wrong answer is taken too.

use super::close::assert_close;
use super::slanted::{
    BORE, HALF_TUBE, LEAN, OUTSIDE, ROD, ROD_LENGTH, miss, right_and_wrong, rod_volume, tube_volume,
};

use silico_kernel::{
    BooleanOp, Curve, FaceRegions, Region, Shape, SketchPlane, boolean, make_faces, prism,
    summarize,
};
use silico_protocol::{FaceFrame, vec3};

const OPS: [BooleanOp; 3] = [BooleanOp::Cut, BooleanOp::Common, BooleanOp::Fuse];

fn circle(center: [f64; 2], radius: f64) -> Vec<Curve> {
    vec![Curve::Circle { center, radius }]
}

/// The region in `outer` and out of `holes`, on `plane`, swept `half` along `normal` each way.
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
    .unwrap()
    .shape;
    let start = normal.map(|c| -half * c);
    prism(&faces, start, normal.map(|c| 2.0 * half * c))
        .unwrap()
        .shape
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// The tube, a ring swept: its bore is drawn against its plane's normal, as a hole is, so it
/// runs the other way from the outside.
fn ring() -> Shape {
    let bore = circle([0.0, 0.0], BORE);
    let outside = circle([0.0, 0.0], OUTSIDE);
    swept(SketchPlane::Xy, outside, vec![bore], UP, HALF_TUBE)
}

/// The tube, a disc swept and its bore cut through it, so the bore runs as the outside does.
fn bored() -> Shape {
    let of = |radius: f64, half: f64| {
        let round = circle([0.0, 0.0], radius);
        swept(SketchPlane::Xy, round, Vec::new(), UP, half)
    };
    boolean(
        BooleanOp::Cut,
        &of(OUTSIDE, HALF_TUBE),
        &of(BORE, HALF_TUBE + 100.0),
    )
    .unwrap()
    .shape
}

/// The rod slid `along` the tube, drawn on a plane whose x follows `x`: its circle's one
/// vertex, and so its seam, is on that side of it.
fn rod(x: [f64; 3], along: f64) -> Shape {
    let lean = LEAN.to_radians();
    let normal = [libm::sin(lean), 0.0, libm::cos(lean)];
    let center = [0.0, ROD, along];
    let frame = FaceFrame::from_normal(center, normal, x).unwrap();
    let from = vec3::sub(center, frame.origin);
    let round = circle([vec3::dot(from, frame.x), vec3::dot(from, frame.y)], ROD);
    let plane = SketchPlane::Face(frame);
    swept(plane, round, Vec::new(), normal, ROD_LENGTH / 2.0)
}

/// The rod's seam on the side away from the tube's axis.
const AWAY: [f64; 3] = [0.0, 1.0, 0.0];
/// The sides its seam is tried on: up and down in the plane it leans in, and square to that,
/// away from the tube's axis and against the plane through it.
const SIDES: [[f64; 3]; 4] = [[1.0, 0.0, 0.0], AWAY, [-1.0, 0.0, 0.0], [0.0, -1.0, 0.0]];

/// What `ops` of `tube` and the rod, its seam on the side `x` and slid `along`, miss.
fn misses(tube: &Shape, ops: &[BooleanOp], x: [f64; 3], along: f64, known: bool) -> Vec<String> {
    let rod = rod(x, along);
    ops.iter()
        .filter_map(|&op| {
            let got = summarize(&boolean(op, tube, &rod).unwrap().shape).unwrap();
            let what = format!("{op:?}, the rod's seam towards {x:?}, slid {along}");
            miss(&what, &got, op, along, known)
        })
        .collect()
}

#[test]
fn the_slanted_holes_volumes_by_hand_are_as_the_tanh_sinh_rule_gives_them() {
    // The same areas summed as trapezia and integrated over y by the tanh-sinh rule, split
    // where the bore ends and where the rod's sides leave the tube's ends, in Python.
    for (along, shared, of_solid) in [
        (0.0, 857_818.141_121, 3_200_297.408_926),
        (2.5, 857_807.748_313, 3_200_287.016_118),
        (-27.5, 856_037.207_933, 3_198_516.475_74),
    ] {
        let what = format!("slid {along}");
        let [right, wrong] = right_and_wrong(BooleanOp::Common, along);
        assert_close(&what, right, shared, 1e-11);
        assert_close(&what, wrong, of_solid, 1e-11);
    }
}

#[test]
fn a_ring_and_a_slanted_rod_are_as_by_hand_wherever_the_rods_seam_is() {
    let tube = ring();
    let volume = summarize(&tube).unwrap().volume;
    assert_close("the ring", volume, tube_volume(), 1e-9);
    let volume = summarize(&rod(AWAY, 0.0)).unwrap().volume;
    assert_close("the rod", volume, rod_volume(), 1e-9);
    let missed: Vec<String> = SIDES
        .into_iter()
        .flat_map(|x| misses(&tube, &OPS, x, 0.0, false))
        .collect();
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

#[test]
fn a_bored_tube_and_a_slanted_rod_are_as_by_hand_or_are_occts_known_wrong_answer() {
    // Known wrong with the rod's seam away from the tube's axis, and right with it on the
    // other three sides.
    let tube = bored();
    let volume = summarize(&tube).unwrap().volume;
    assert_close("the bored tube", volume, tube_volume(), 1e-9);
    let missed: Vec<String> = SIDES
        .into_iter()
        .flat_map(|x| misses(&tube, &OPS, x, 0.0, x == AWAY))
        .collect();
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

#[test]
fn a_slanted_rod_slid_along_a_tube_cuts_it_as_by_hand_or_as_occts_known_wrong_answer() {
    // Of 25 places 2.5 apart, the ring comes out right at every one, and the bored tube at
    // −27.5 alone, by rounding: it's held right there so that a change in OCCT's last bits is
    // seen, and the known wrong answer there would be no new fault.
    let (ring, bored) = (ring(), bored());
    let mut missed = Vec::new();
    for along in [-30.0, -27.5, -12.5, 5.0, 27.5] {
        let cut = [BooleanOp::Cut];
        missed.extend(misses(&ring, &cut, AWAY, along, false));
        missed.extend(misses(&bored, &cut, AWAY, along, along != -27.5));
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}
