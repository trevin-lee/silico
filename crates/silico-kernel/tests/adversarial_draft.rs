//! break-it: the kernel's draft (`Op::Draft`, docs/ports/draft.md, §7.1), end to end on the
//! real kernel: a solid with a void, a box mirrored in its geometry and one with an internal
//! or external face, a neutral plane a kilometre off, angles a hair inside a right angle and
//! just past OCCT's floor, a pull reversed or square to the plane's normal, a pointed cone's
//! apex, surfaces OCCT can't draft, the smallest and largest boxes, unit vectors at the
//! check's slack, the refusals' order, raw requests past the core's checks, and the input's
//! bytes across calls; and boxes drafted at random, each by hand or refused as it must be.
//! A face drafted by `angle` about the plane through its line on the neutral plane turns to
//! the normal cos(angle) n + sin(angle) D (n its outward normal, D the pull): a side x = 0 of
//! a box goes to x = (z − h) tan(angle) for a neutral plane z = h. Every volume and centre
//! below follows from that by hand; a refusal is a pass only as data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::FRAC_PI_2;
use std::path::Path;

use proptest::prelude::*;

use super::brep_fixture::{fixture, text};
use super::cube_elements::cube;
use super::drafting::{ALONG_X, ORIGIN, UP, block, integral, radians, t5};
use super::face_where::face_where;
use super::kernel::kernel;
use super::numbers::relative_error;
use crate::wait::WAIT;
use silico_core::ErrorCode;
use silico_core::kernel::{Blob, Generation, KernelWorker, Primitive, ShapeData, Surface};
use silico_core::worker::Worker;
use silico_kernel::{
    BooleanOp, Drafted, KernelError, KernelErrorKind, MAX_LENGTH, Shape, boolean, describe_whole,
    draft, fillet, from_brep, from_text_brep, make, summarize, to_brep, translate,
};
use silico_protocol::{
    DRAFT_ANGLE_FLOOR, DebugOp, ElementRef, LooseElements, Misbehavior, Op, Operation, Refusal,
    Reply,
};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");
const TEST_WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-test-worker");

/// The relative precision a volume by hand is held to: the summary integrates to 1e-9.
const PRECISE: f64 = 1e-8;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

/// A section `ax + s z` by `ay + s z` from z = `lo` to `hi`: its volume and its z moment.
fn section(ax: f64, ay: f64, s: f64, lo: f64, hi: f64) -> (f64, f64) {
    let area = [ax * ay, (ax + ay) * s, s * s];
    let moment = [0.0, area[0], area[1], area[2]];
    (integral(&area, lo, hi), integral(&moment, lo, hi))
}

/// A `dx` by `dy` by `dz` box from the origin, its four sides drafted by `angle` about
/// z = `h`, pulled up: each side moves in by (z − h) tan(angle), so the section is
/// (dx − 2 (z − h) t) by (dy − 2 (z − h) t). Its volume and centre.
fn drafted_box(dx: f64, dy: f64, dz: f64, angle: f64, h: f64) -> (f64, [f64; 3]) {
    let t = libm::tan(angle);
    let (volume, moment) = section(dx + 2.0 * h * t, dy + 2.0 * h * t, -2.0 * t, 0.0, dz);
    (volume, [dx / 2.0, dy / 2.0, moment / volume])
}

/// What's wrong with a draft that should be `volume` with its centre at `centre` by hand
/// (valid, one solid, its history consistent) or refused as data: `None` when it's either.
fn wrong(
    what: &str,
    made: Result<Drafted, KernelError>,
    volume: f64,
    centre: [f64; 3],
) -> Option<String> {
    match made {
        Ok(made) => off_by_hand(what, &made, volume, centre),
        Err(e) => unstructured(what, e.refusal()),
    }
}

/// What's wrong with a built draft that should be `volume` about `centre` by hand.
fn off_by_hand(what: &str, made: &Drafted, volume: f64, centre: [f64; 3]) -> Option<String> {
    let s = summarize(&made.built.shape).unwrap();
    if !s.valid {
        return Some(format!("{what}: built, and invalid"));
    }
    if relative_error(s.volume, volume) > PRECISE {
        return Some(format!(
            "{what}: volume {} where by hand it's {volume} ({} off)",
            s.volume,
            s.volume - volume
        ));
    }
    // OCCT's centre is integrated to the summary's precision of the solid's size.
    let scale = centre
        .iter()
        .fold(libm::cbrt(volume.abs()), |most, c| most.max(c.abs()))
        .max(1.0);
    let off = (0..3)
        .map(|i| (s.center[i] - centre[i]).abs())
        .fold(0.0, f64::max);
    if off > PRECISE * scale {
        return Some(format!(
            "{what}: centre {:?} where by hand it's {centre:?}",
            s.center
        ));
    }
    if made.built.history.result.solids != 1 {
        return Some(format!(
            "{what}: {} solids",
            made.built.history.result.solids
        ));
    }
    made.built
        .history
        .validate(1)
        .err()
        .map(|e| format!("{what}: history: {e}"))
}

/// What's wrong with a refusal: OCCT's words for another operation.
fn unstructured(what: &str, refusal: &Refusal) -> Option<String> {
    match refusal {
        Refusal::Occt { operation, .. } if *operation != Operation::Draft => Some(format!(
            "{what}: refused for another operation: {refusal:?}"
        )),
        _ => None,
    }
}

/// What's wrong with a draft that must be refused, as data.
fn not_refused(what: &str, made: Result<Drafted, KernelError>) -> Option<String> {
    match made {
        Ok(made) => {
            let s = summarize(&made.built.shape).unwrap();
            Some(format!(
                "{what}: built, valid {}, volume {}, {} faces, drafted {:?}",
                s.valid, s.volume, s.faces, made.drafted
            ))
        }
        Err(e) => unstructured(what, e.refusal()),
    }
}

/// Fails listing every problem found, so one run says every case.
fn assert_none(problems: Vec<Option<String>>) {
    let problems: Vec<String> = problems.into_iter().flatten().collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// The one face of `shape` lying in the plane where coordinate `axis` is `at`.
fn face_at(shape: &Shape, axis: usize, at: f64) -> u32 {
    face_where(shape, move |p| (p[axis] - at).abs() < 1e-9)
}

// ---- Shapes that aren't a plain box ----

// A 20 cube with a 4 cube void at its middle (8 to 12): one solid, two shells. Drafted 5°
// about z = 0, an outer side lean in (the section 20 − 2zt across); a void's side, whose
// outward normal points into the void, turns the same way about its own line, so the void
// widens upward, 4 + 2zt across from z = 8 to 12. Each alone and all eight together.
#[test]
fn a_solid_with_a_void_has_its_outer_and_inner_sides_drafted_by_hand() {
    let t = t5();
    let void = translate(&cube(4.0), [8.0, 8.0, 8.0]).unwrap().shape;
    let hollow = boolean(BooleanOp::Cut, &cube(20.0), &void).unwrap().shape;
    let outer: Vec<u32> = [
        face_at(&hollow, 0, 0.0),
        face_at(&hollow, 0, 20.0),
        face_at(&hollow, 1, 0.0),
        face_at(&hollow, 1, 20.0),
    ]
    .into();
    let inner: Vec<u32> = [
        face_at(&hollow, 0, 8.0),
        face_at(&hollow, 0, 12.0),
        face_at(&hollow, 1, 8.0),
        face_at(&hollow, 1, 12.0),
    ]
    .into();
    let (frustum, frustum_z) = section(20.0, 20.0, -2.0 * t, 0.0, 20.0);
    let (cube_volume, cube_z) = (8000.0, 80_000.0);
    let (widened, widened_z) = section(4.0, 4.0, 2.0 * t, 8.0, 12.0);
    let (void_volume, void_z) = (64.0, 640.0);
    let all: Vec<u32> = outer.iter().chain(&inner).copied().collect();
    let mut problems = Vec::new();
    for (what, faces, volume, moment) in [
        (
            "the outer sides",
            &outer,
            frustum - void_volume,
            frustum_z - void_z,
        ),
        (
            "the void's sides",
            &inner,
            cube_volume - widened,
            cube_z - widened_z,
        ),
        ("all eight", &all, frustum - widened, frustum_z - widened_z),
    ] {
        problems.push(wrong(
            what,
            draft(&hollow, faces, radians(5.0), ORIGIN, UP, UP),
            volume,
            [10.0, 10.0, moment / volume],
        ));
    }
    assert_none(problems);
}

// FreeCAD's 10 × 20 × 30 box mirrored in x = 0 (x from −10 to 0), each plane's axes
// left-handed; and the 10 × 20 × 30 box whose face at x = 0 is INTERNAL, or EXTERNAL, in
// its shell. Each a box, so the mirrored box's sides drafted 5° about z = 0 are a box's by
// hand. The two with an odd face are invalid as they come (OCCT's check): a draft of either
// is refused or marked invalid, as every operation's of an invalid input is, never valid.
#[test]
fn a_mirrored_box_and_one_with_an_odd_faces_orientation_are_drafted_as_boxes() {
    let t = t5();
    let (volume, moment) = section(10.0, 20.0, -2.0 * t, 0.0, 30.0);
    let cz = moment / volume;
    let mut problems = Vec::new();
    let mirrored = from_text_brep(&text("mirrored_box.brep")).unwrap();
    let sides: Vec<u32> = [
        face_at(&mirrored, 0, -10.0),
        face_at(&mirrored, 0, 0.0),
        face_at(&mirrored, 1, 0.0),
        face_at(&mirrored, 1, 20.0),
    ]
    .into();
    problems.push(wrong(
        "the mirrored box",
        draft(&mirrored, &sides, radians(5.0), ORIGIN, UP, UP),
        volume,
        [-5.0, 10.0, cz],
    ));
    for name in ["box_internal_face1.bin", "box_external_face1.bin"] {
        let shape = from_brep(&fixture(name)).unwrap();
        let sides: Vec<u32> = describe_whole(&shape)
            .unwrap()
            .faces
            .iter()
            .zip(1u32..)
            .filter(|(f, _)| match f.surface {
                Surface::Plane { normal, .. } => normal[2].abs() < 1e-9,
                _ => false,
            })
            .map(|(_, n)| n)
            .collect();
        assert_eq!(sides.len(), 4, "{name}: four sides");
        assert!(
            !summarize(&shape).unwrap().valid,
            "{name} is invalid as it comes"
        );
        // Built, it's marked invalid, never valid; its volume isn't a box's (4,343.84, not
        // 3,913.36: OCCT drafts a shell that doesn't bound one solid), so it's left there.
        problems.push(match draft(&shape, &sides, radians(5.0), ORIGIN, UP, UP) {
            Ok(made) => made
                .built
                .shape
                .is_valid()
                .unwrap()
                .then(|| format!("{name}: an invalid input's draft called valid")),
            Err(e) => unstructured(name, e.refusal()),
        });
    }
    assert_none(problems);
}

// A pointed cone's side, a face that comes to a point at its tip (a degenerated edge).
// OCCT adds it, and its build then crashes, whatever the angle, as FreeCAD 1.1.3's Draft
// does (break-it found it: SIGSEGV at 5°, 26°, 30°, and −5°, apex up). It's refused before
// it's built, naming the side and the tip, which is the apex: an edge of no length there.
// Apex down, about its base at z = 10, OCCT's Add throws, refused as OCCT's failure to
// draft, or, if it ever adds it, as the tip. (About the apex itself, OCCT refuses the side at
// its Add: the neutral plane meets it in a point, not a line.)
//
// Broke, as break-it found it (fixed since): the kernel process killed by SIGSEGV in
// `BRepOffsetAPI_DraftAngle::Build`.
#[test]
fn a_pointed_cones_side_is_refused_naming_its_tip_never_crashing() {
    let up = make(&Primitive::Cone {
        radius1: 5.0,
        radius2: 0.0,
        height: 10.0,
    })
    .unwrap();
    let down = make(&Primitive::Cone {
        radius1: 0.0,
        radius2: 5.0,
        height: 10.0,
    })
    .unwrap();
    let side_of = |cone: &Shape| {
        describe_whole(cone)
            .unwrap()
            .faces
            .iter()
            .position(|f| matches!(f.surface, Surface::Cone { .. }))
            .map(|i| i as u32 + 1)
            .unwrap()
    };
    let down_side = side_of(&down);
    for degrees in [5.0, 26.0, 30.0, -5.0] {
        let e = draft(
            &down,
            &[down_side],
            radians(degrees),
            [0.0, 0.0, 10.0],
            UP,
            UP,
        )
        .err()
        .unwrap_or_else(|| panic!("apex down at {degrees}° was built"));
        assert!(
            match e.refusal() {
                Refusal::Occt { operation, .. } => *operation == Operation::Draft,
                Refusal::DraftFaceComesToAPoint { face, .. } => *face == down_side,
                _ => false,
            },
            "apex down at {degrees}°: {:?}",
            e.refusal()
        );
    }
    let side = side_of(&up);
    let edges = describe_whole(&up).unwrap().edges;
    for degrees in [5.0, 26.0, 30.0, -5.0] {
        let e = draft(&up, &[side], radians(degrees), ORIGIN, UP, UP)
            .err()
            .unwrap_or_else(|| panic!("apex up at {degrees}° was built"));
        let Refusal::DraftFaceComesToAPoint { face, tip } = e.refusal().clone() else {
            panic!("apex up at {degrees}°: {:?}", e.refusal());
        };
        assert_eq!(face, side, "{degrees}°");
        let edge = &edges[tip as usize - 1];
        assert_eq!(edge.length, 0.0, "the tip has no length");
        for end in [edge.start, edge.end] {
            let off = (0..3)
                .map(|i| (end[i] - [0.0, 0.0, 10.0][i]).abs())
                .fold(0.0, f64::max);
            assert!(off <= 1e-9, "the tip at {end:?}, not the apex");
        }
        assert_eq!(e.kind(), KernelErrorKind::Failed);
        assert_eq!(e.refusal().parameter(), Some("faces"));
    }
    // A pointed cone through the worker: its refusal is data, and the worker goes on.
    let mut k = kernel();
    let cone = k
        .make(Primitive::Cone {
            radius1: 5.0,
            radius2: 0.0,
            height: 10.0,
        })
        .unwrap();
    let e = k
        .draft(&cone, &[1], radians(5.0), ORIGIN, UP, UP)
        .unwrap_err();
    assert_eq!(e.code(), ErrorCode::KernelFailed, "{e:?}");
    assert_eq!(e.elements().first().map(String::as_str), Some("Face1"));
    let box_ = k
        .make(Primitive::Box {
            dx: 10.0,
            dy: 10.0,
            dz: 10.0,
        })
        .unwrap();
    assert!(
        k.draft(&box_, &[1, 2, 3, 4], radians(5.0), ORIGIN, UP, UP)
            .is_ok()
    );
}

// ---- The neutral plane and the pull ----

// The plane a kilometre above a 10 cube, 2e-4 radians: each side moves out by (1e6 − z) t,
// about 200, so the box is some 410 across; at 5°, some 175,000 across. A kilometre below,
// each side moves in by about 200 and the sides cross: no solid.
#[test]
fn a_neutral_plane_a_kilometre_off_is_by_hand_or_refused() {
    let c = cube(10.0);
    let sides = [1, 2, 3, 4];
    let mut problems = Vec::new();
    for angle in [2e-4, radians(5.0)] {
        let (volume, centre) = drafted_box(10.0, 10.0, 10.0, angle, MAX_LENGTH);
        problems.push(wrong(
            &format!("a kilometre above, {angle} rad"),
            draft(&c, &sides, angle, [0.0, 0.0, MAX_LENGTH], UP, UP),
            volume,
            centre,
        ));
        problems.push(not_refused(
            &format!("a kilometre below, {angle} rad"),
            draft(&c, &sides, angle, [0.0, 0.0, -MAX_LENGTH], UP, UP),
        ));
    }
    // A kilometre out along every axis is still a point on z = 1e6.
    let (volume, centre) = drafted_box(10.0, 10.0, 10.0, 2e-4, MAX_LENGTH);
    problems.push(wrong(
        "a kilometre out every way",
        draft(
            &c,
            &sides,
            2e-4,
            [MAX_LENGTH, -MAX_LENGTH, MAX_LENGTH],
            UP,
            UP,
        ),
        volume,
        centre,
    ));
    assert_none(problems);
    // Past a kilometre: refused, naming the point.
    let e = draft(&c, &sides, 2e-4, [0.0, 0.0, MAX_LENGTH.next_up()], UP, UP)
        .err()
        .unwrap();
    assert_eq!(e.kind(), KernelErrorKind::InvalidInput);
    assert_eq!(e.refusal().parameter(), Some("point"));
}

// A side drafted by an angle a hair inside a right angle, about the cube's bottom: leaning
// in, it lies almost flat and meets the opposite side at z = 5 / tan(angle), below the top
// (3e-16 at π/2 less an ulp, 0.087 at 89°): no solid. Leaning out, the box widens by
// 2z tan(angle): by hand, however wide (2e17 at z = 10 for π/2 less an ulp).
#[test]
fn an_angle_a_hair_inside_a_right_angle_is_by_hand_or_refused() {
    let c = cube(10.0);
    let sides = [1, 2, 3, 4];
    let mut problems = Vec::new();
    for angle in [FRAC_PI_2.next_down(), radians(89.0)] {
        problems.push(not_refused(
            &format!("{angle} rad, in"),
            draft(&c, &sides, angle, ORIGIN, UP, UP),
        ));
        let (volume, centre) = drafted_box(10.0, 10.0, 10.0, -angle, 0.0);
        problems.push(wrong(
            &format!("{angle} rad, out"),
            draft(&c, &sides, -angle, ORIGIN, UP, UP),
            volume,
            centre,
        ));
    }
    assert_none(problems);
}

// The plane's normal flipped is the same plane: A's solid. The pull flipped turns each side
// the other way (cos a n + sin a (−D) is the reversed angle's normal): A′'s solid; and both
// flipped with the angle reversed, A's again.
#[test]
fn a_flipped_normal_is_the_same_plane_and_a_flipped_pull_the_other_way() {
    let c = cube(10.0);
    let sides = [1, 2, 3, 4];
    let five = radians(5.0);
    let (a, a_centre) = drafted_box(10.0, 10.0, 10.0, five, 0.0);
    let (a_rev, a_rev_centre) = drafted_box(10.0, 10.0, 10.0, -five, 0.0);
    assert_none(vec![
        wrong(
            "the normal down",
            draft(&c, &sides, five, ORIGIN, DOWN, UP),
            a,
            a_centre,
        ),
        wrong(
            "the pull down",
            draft(&c, &sides, five, ORIGIN, UP, DOWN),
            a_rev,
            a_rev_centre,
        ),
        wrong(
            "both down, the angle reversed",
            draft(&c, &sides, -five, ORIGIN, DOWN, DOWN),
            a,
            a_centre,
        ),
    ]);
}

// A pull lying in the neutral plane: a side y = 0 meets z = 0 in a line along x, the pull;
// every plane through that line holds the pull, at 0° to it, never 5°; a side x = 0 is
// square to the pull, as a top is to an upward pull. Neither has a drafted plane: refused.
#[test]
fn a_pull_in_the_neutral_plane_is_refused() {
    let c = cube(10.0);
    assert_none(vec![
        not_refused(
            "the y sides",
            draft(&c, &[3, 4], radians(5.0), ORIGIN, UP, ALONG_X),
        ),
        not_refused(
            "the x sides",
            draft(&c, &[1, 2], radians(5.0), ORIGIN, UP, ALONG_X),
        ),
    ]);
}

// A box with a pointed cone on its top, the box's four sides drafted 5° about z = 0: the
// cone's side comes to a point, but the adds never reach it, so the draft builds: the
// drafted box by hand and the cone untouched, π 5² 10 / 3, its centroid at z = 12.5. (A
// bridge that stopped for any face that comes to a point, reached or not, fails here.)
#[test]
fn a_pointed_face_the_adds_dont_reach_doesnt_stop_the_draft() {
    let cone = make(&Primitive::Cone {
        radius1: 5.0,
        radius2: 0.0,
        height: 10.0,
    })
    .unwrap();
    let cone = translate(&cone, [10.0, 10.0, 10.0]).unwrap().shape;
    let shape = boolean(BooleanOp::Fuse, &block(20.0, 20.0, 10.0), &cone)
        .unwrap()
        .shape;
    let mut sides = vec![
        face_at(&shape, 0, 0.0),
        face_at(&shape, 0, 20.0),
        face_at(&shape, 1, 0.0),
        face_at(&shape, 1, 20.0),
    ];
    sides.sort_unstable();
    let five = radians(5.0);
    let (box_volume, box_centre) = drafted_box(20.0, 20.0, 10.0, five, 0.0);
    let cone_volume = std::f64::consts::PI * 25.0 * 10.0 / 3.0;
    let volume = box_volume + cone_volume;
    let cz = (box_centre[2] * box_volume + 12.5 * cone_volume) / volume;
    let made = draft(&shape, &sides, five, ORIGIN, UP, UP)
        .unwrap_or_else(|e| panic!("refused: {:?}", e.refusal()));
    assert_eq!(made.drafted, sides);
    assert_none(vec![off_by_hand(
        "the box under a cone",
        &made,
        volume,
        [10.0, 10.0, cz],
    )]);
}

// ---- Surfaces OCCT can't draft ----

// OCCT drafts planes, and cylinders and cones whose axis is the pull: a torus, and a
// cylinder pulled across its axis, are refused as data at the face, never built.
#[test]
fn a_torus_and_a_cylinder_pulled_across_are_refused_at_the_face() {
    let torus = make(&Primitive::Torus {
        major_radius: 10.0,
        minor_radius: 3.0,
    })
    .unwrap();
    let cylinder = make(&Primitive::Cylinder {
        radius: 5.0,
        height: 10.0,
    })
    .unwrap();
    for (what, shape, pull) in [("torus", &torus, UP), ("cylinder", &cylinder, ALONG_X)] {
        let e = draft(shape, &[1], radians(5.0), ORIGIN, pull, pull)
            .err()
            .unwrap_or_else(|| panic!("the {what} was built"));
        assert!(
            matches!(
                e.refusal(),
                Refusal::DraftAddRefused { face: 1, .. } | Refusal::DraftBuildRefused { .. }
            ),
            "the {what}: {:?}",
            e.refusal()
        );
        assert_eq!(e.kind(), KernelErrorKind::Failed, "the {what}");
        assert!(!e.elements().is_empty(), "the {what} names nothing");
    }
}

// ---- Sizes and values at the checks' edges ----

// A millimetre's thousandth, a hundred metres, and the angle an ulp past OCCT's floor:
// each a box by hand, the smallest drafted about its bottom, the largest about its middle.
// Just past the floor the sides move 1e-3 at the top: a volume 4e-4 short of 1,000, which
// the precision sees.
#[test]
fn the_smallest_and_largest_boxes_and_the_least_angle_are_by_hand() {
    let mut problems = Vec::new();
    for (what, side, angle, h) in [
        ("a micrometre cube", 1e-3, radians(5.0), 0.0),
        ("a 100 m cube", 1e5, radians(5.0), 5e4),
        (
            "just past the floor",
            10.0,
            DRAFT_ANGLE_FLOOR.next_up(),
            0.0,
        ),
        (
            "just past the floor, out",
            10.0,
            -DRAFT_ANGLE_FLOOR.next_up(),
            0.0,
        ),
    ] {
        let (volume, centre) = drafted_box(side, side, side, angle, h);
        problems.push(wrong(
            what,
            draft(&cube(side), &[1, 2, 3, 4], angle, [0.0, 0.0, h], UP, UP),
            volume,
            centre,
        ));
    }
    assert_none(problems);
}

// A normal and a pull a unit vector to `check_unit`'s slack, 4 ε, either side of 1, are
// taken (A's solid); the next value past each is refused, naming it.
#[test]
fn unit_vectors_at_the_checks_slack_are_taken_and_past_it_refused() {
    let c = cube(10.0);
    let sides = [1, 2, 3, 4];
    let five = radians(5.0);
    let (a, a_centre) = drafted_box(10.0, 10.0, 10.0, five, 0.0);
    let long = 1.0 + 4.0 * f64::EPSILON;
    let short = 1.0 - 4.0 * f64::EPSILON;
    let mut problems = Vec::new();
    for z in [long, short] {
        let v = [0.0, 0.0, z];
        problems.push(wrong(
            &format!("normal {z}"),
            draft(&c, &sides, five, ORIGIN, v, UP),
            a,
            a_centre,
        ));
        problems.push(wrong(
            &format!("pull {z}"),
            draft(&c, &sides, five, ORIGIN, UP, v),
            a,
            a_centre,
        ));
    }
    assert_none(problems);
    for z in [long.next_up(), short.next_down()] {
        let v = [0.0, 0.0, z];
        for (parameter, normal, pull) in [("normal", v, UP), ("pull", UP, v)] {
            let e = draft(&c, &sides, five, ORIGIN, normal, pull).err().unwrap();
            assert_eq!(
                (e.kind(), e.refusal().parameter()),
                (KernelErrorKind::InvalidInput, Some(parameter)),
                "{parameter} {z}"
            );
        }
    }
}

// The values are judged before the shape, and the shape before its faces: a bad angle on
// two solids names the angle; a face it hasn't on two solids, the solids. Faces 0 and
// u32::MAX are faces the cube hasn't.
#[test]
fn the_refusals_come_in_order_and_the_extreme_faces_are_missing() {
    let c = cube(10.0);
    let apart = translate(&c, [40.0, 0.0, 0.0]).unwrap().shape;
    let two = boolean(BooleanOp::Fuse, &c, &apart).unwrap().shape;
    let five = radians(5.0);
    assert_eq!(
        draft(&two, &[99], f64::NAN, ORIGIN, UP, UP)
            .err()
            .unwrap()
            .refusal()
            .parameter(),
        Some("angle")
    );
    assert_eq!(
        draft(&two, &[99], five, ORIGIN, UP, UP)
            .err()
            .unwrap()
            .refusal(),
        &Refusal::NotOneSolid {
            operation: Operation::Draft,
            solids: 2,
            loose: LooseElements::default(),
        }
    );
    for face in [0, u32::MAX] {
        assert_eq!(
            draft(&c, &[1, face], five, ORIGIN, UP, UP)
                .err()
                .unwrap()
                .refusal(),
            &Refusal::ElementMissing {
                parameter: "faces".to_owned(),
                element: ElementRef::face(face),
                count: 6,
            }
        );
    }
}

// ---- Bytes ----

// OCCT's makers can add curves to their input's edges: the input's bytes must be the same
// after a draft built or refused, and the same draft twice the same bytes, curved and
// tangent-chained ones included.
#[test]
fn the_input_is_untouched_and_a_second_draft_is_the_same_bytes() {
    let cylinder = make(&Primitive::Cylinder {
        radius: 5.0,
        height: 10.0,
    })
    .unwrap();
    let rounded_sides = fillet(&cube(10.0), &[1, 3, 5, 7], 2.0).unwrap().shape;
    let rounded_side = face_at(&rounded_sides, 0, 10.0);
    let rounded_top = fillet(&cube(10.0), &[2, 6, 10, 12], 2.0).unwrap().shape;
    let top_side = face_at(&rounded_top, 0, 10.0);
    let cases: [(&str, Shape, Vec<u32>); 4] = [
        ("the cylinder", cylinder, vec![1]),
        ("the rounded sides", rounded_sides, vec![rounded_side]),
        ("the rounded top, refused", rounded_top, vec![top_side]),
        ("the cube's top, refused", cube(10.0), vec![6]),
    ];
    let mut problems = Vec::new();
    for (what, shape, faces) in cases {
        let before = to_brep(&shape).unwrap();
        let first = draft(&shape, &faces, radians(5.0), ORIGIN, UP, UP);
        let second = draft(&shape, &faces, radians(5.0), ORIGIN, UP, UP);
        if to_brep(&shape).unwrap() != before {
            problems.push(format!("{what}: the input's bytes changed"));
        }
        match (first, second) {
            (Ok(a), Ok(b)) => {
                if to_brep(&a.built.shape).unwrap() != to_brep(&b.built.shape).unwrap()
                    || a.built.history != b.built.history
                    || a.drafted != b.drafted
                {
                    problems.push(format!("{what}: a second draft differs"));
                }
            }
            (Err(a), Err(b)) => {
                if a.refusal() != b.refusal() {
                    problems.push(format!(
                        "{what}: refused {:?}, then {:?}",
                        a.refusal(),
                        b.refusal()
                    ));
                }
            }
            (a, b) => problems.push(format!(
                "{what}: built {}, then built {}",
                a.is_ok(),
                b.is_ok()
            )),
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

// ---- Through the worker, past the core's checks ----

// Sent as raw operations, past `KernelRequest::draft`'s checks: the worker checks again and
// refuses each as invalid input naming the field, a shape that isn't OCCT's as the bytes
// they are; and it goes on working.
#[test]
fn every_value_the_check_refuses_the_worker_refuses_too_and_goes_on() {
    let mut k = kernel();
    let c = k
        .make(Primitive::Box {
            dx: 10.0,
            dy: 10.0,
            dz: 10.0,
        })
        .unwrap();
    let mut w = Worker::spawn(Path::new(WORKER)).unwrap();
    let five = radians(5.0);
    let op = |faces: Vec<u32>, angle: f64, point: [f64; 3], normal: [f64; 3], pull: [f64; 3]| {
        Op::Draft {
            shape: c.clone(),
            faces,
            angle,
            point,
            normal,
            pull,
        }
    };
    for (request, parameter) in [
        (op(vec![], five, ORIGIN, UP, UP), "faces"),
        (op(vec![2, 2], five, ORIGIN, UP, UP), "faces"),
        (op(vec![u32::MAX], five, ORIGIN, UP, UP), "faces"),
        (op(vec![1], f64::NAN, ORIGIN, UP, UP), "angle"),
        (op(vec![1], -FRAC_PI_2, ORIGIN, UP, UP), "angle"),
        (op(vec![1], DRAFT_ANGLE_FLOOR, ORIGIN, UP, UP), "angle"),
        (op(vec![1], five, [0.0, f64::NAN, 0.0], UP, UP), "point"),
        (op(vec![1], five, ORIGIN, [0.0; 3], UP), "normal"),
        (
            op(vec![1], five, ORIGIN, UP, [f64::INFINITY, 0.0, 0.0]),
            "pull",
        ),
        (op(vec![1], five, ORIGIN, UP, [1e300, 0.0, 1e300]), "pull"),
    ] {
        let e = w.call(Generation(0), request, WAIT).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{parameter}: {e:?}");
        assert_eq!(e.parameter(), Some(parameter), "{e:?}");
    }
    let junk = ShapeData::unchecked(Blob::inline(vec![1, 2, 3, 4, 5]));
    let e = w
        .call(
            Generation(0),
            Op::Draft {
                shape: junk,
                faces: vec![1],
                angle: five,
                point: ORIGIN,
                normal: UP,
                pull: UP,
            },
            WAIT,
        )
        .unwrap_err();
    assert_ne!(e.code(), ErrorCode::WorkerCrashed, "{e:?}");
    let good = op(vec![1, 2, 3, 4], five, ORIGIN, UP, UP);
    let Reply::Drafted(made) = w.call(Generation(0), good, WAIT).unwrap() else {
        panic!("not a draft's reply");
    };
    assert_eq!(made.drafted, [1, 2, 3, 4]);
    let (volume, _) = drafted_box(10.0, 10.0, 10.0, five, 0.0);
    let summary = k.summarize(&made.built.shape).unwrap();
    assert!(relative_error(summary.volume, volume) <= PRECISE);
}

// ---- Boxes at random ----

/// Sizes biased to the smallest and largest, and to ordinary ones.
fn size() -> impl Strategy<Value = f64> {
    prop_oneof![Just(1e-3), Just(1.0), Just(10.0), Just(1e5), 1e-2..1e3f64,]
}

/// Angles biased to OCCT's floor, a right angle, and the ordinary.
fn angle() -> impl Strategy<Value = f64> {
    let size = prop_oneof![
        Just(DRAFT_ANGLE_FLOOR.next_up()),
        Just(FRAC_PI_2.next_down()),
        Just(radians(45.0)),
        1e-3..1.5f64,
    ];
    (size, any::<bool>()).prop_map(|(a, out)| if out { -a } else { a })
}

/// Where the neutral plane is, as a fraction of the height: its bottom, middle, top, or
/// anywhere from two heights below to two above.
fn height() -> impl Strategy<Value = f64> {
    prop_oneof![Just(0.0), Just(0.5), Just(1.0), -2.0..3.0f64]
}

#[test]
fn a_worker_whose_draft_history_is_bad_is_refused_and_stopped() {
    // The test worker misnumbers a draft's history, or gives it none of its input: the core
    // refuses the draft as a protocol error and stops the worker, as it does a build's.
    for how in [Misbehavior::BadHistory, Misbehavior::HistoryForNoInputs] {
        let mut w = Worker::spawn(Path::new(TEST_WORKER)).unwrap();
        w.call(Generation(0), Op::Debug(DebugOp::Misbehave(how)), WAIT)
            .unwrap();
        let mut k = KernelWorker::from_worker(w);
        let c = k
            .make(Primitive::Box {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            })
            .unwrap();
        let e = k.draft(&c, &[1], radians(5.0), ORIGIN, UP, UP).unwrap_err();
        assert_eq!(e.code(), ErrorCode::ProtocolError, "{how:?}: {e:?}");
        let after = k.summarize(&c).unwrap_err();
        assert_eq!(after.code(), ErrorCode::WorkerCrashed, "{how:?}: {after}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    // A box's four sides drafted about z = h: its section is (dx − 2(z − h)t) by
    // (dy − 2(z − h)t). Where both stay above 1% of their size from bottom to top and within
    // a kilometre, OCCT must build it, by hand; where either reaches 0, the sides cross and
    // it must be refused; otherwise, either.
    #[test]
    fn a_boxs_sides_drafted_anyhow_are_by_hand_or_refused_as_they_must_be(
        dx in size(),
        dy in size(),
        dz in size(),
        angle in angle(),
        at in height(),
    ) {
        let h = at * dz;
        prop_assume!(h.abs() <= MAX_LENGTH);
        let t = libm::tan(angle);
        let ends = |d: f64| (d + 2.0 * h * t, d - 2.0 * (dz - h) * t);
        let least = |d: f64| {
            let (bottom, top) = ends(d);
            bottom.min(top)
        };
        let most = |d: f64| {
            let (bottom, top) = ends(d);
            bottom.max(top)
        };
        let (lx, ly) = (least(dx), least(dy));
        let within = most(dx).max(most(dy)) <= MAX_LENGTH;
        let made = draft(&block(dx, dy, dz), &[1, 2, 3, 4], angle, [0.0, 0.0, h], UP, UP);
        let (volume, centre) = drafted_box(dx, dy, dz, angle, h);
        let problem = if lx <= 0.0 || ly <= 0.0 {
            not_refused("crossed", made)
        } else if within && lx >= 0.01 * dx && ly >= 0.01 * dy {
            match made {
                Ok(made) => off_by_hand("clear", &made, volume, centre),
                Err(e) => Some(format!("clear, refused: {:?}", e.refusal())),
            }
        } else {
            wrong("close", made, volume, centre)
        };
        prop_assert!(problem.is_none(), "{}", problem.unwrap_or_default());
    }
}
