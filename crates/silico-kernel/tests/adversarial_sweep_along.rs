//! break-it for M6.S2, the sweep along a path (docs/ports/sweep.md, §7): hostile and
//! degenerate requests to the protocol's checks (`check_sweep`, `SweepPath::check`), the
//! kernel's `sweep_along`, and the core's reader of its reply (`KernelRequest::sweep_along`,
//! whose history check, `History::checked_path_sweep`, pairs OCCT's history and turns any
//! reply off the sweep's rule into a worker's protocol error). Every volume and area is
//! worked by hand (Pappus's theorems and Cavalieri's principle); a case the code may refuse
//! is held to a refusal as data, never a crash, a protocol error, or a message that
//! contradicts itself.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, PI};

use super::close::assert_close;
use super::kernel::kernel;
use silico_core::ErrorCode;
use silico_core::kernel::{BuiltData, KernelWorker, ShapeData};
use silico_kernel::{
    Built, Curve, FaceFrame, FaceRegions, Refusal, Region, Shape, SketchPlane, make_faces,
    summarize, sweep_along, to_brep, translate,
};
use silico_protocol::{
    MAX_SWEEP_PATH_CURVES, Operation, ShapeSummary, SweepOrientation, SweepPath, check_sweep,
};

use SweepOrientation::{Fixed, Follow};

/// The relative precision a summary's volume and area are integrated to.
const PRECISE: f64 = 1e-7;

fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

fn circle(center: [f64; 2], radius: f64) -> Curve {
    Curve::Circle { center, radius }
}

fn arc(center: [f64; 2], radius: f64, from: f64, to: f64, start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Arc {
        center,
        start,
        end,
        radius,
        start_angle: from,
        end_angle: to,
    }
}

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<Curve> {
    let p = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// A loop run the other way round: a hole's.
fn reversed(curves: Vec<Curve>) -> Vec<Curve> {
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

fn regions(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
    FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    }
}

fn face(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> Shape {
    make_faces(&regions(plane, outer, holes)).unwrap().shape
}

fn disc_regions(r: f64) -> FaceRegions {
    regions(SketchPlane::Xy, vec![circle([0.0, 0.0], r)], Vec::new())
}

fn path(plane: SketchPlane, curves: Vec<Curve>) -> SweepPath {
    SweepPath { plane, curves }
}

/// The quarter arc of radius `r` on XZ from the origin, rising and turning toward +x about
/// `(r, 0, 0)`, to `(r, 0, r)`.
fn quarter(r: f64) -> SweepPath {
    path(
        SketchPlane::Xz,
        vec![arc([r, 0.0], r, PI, FRAC_PI_2, [0.0, 0.0], [r, r])],
    )
}

fn up(h: f64) -> SweepPath {
    path(SketchPlane::Xz, vec![line([0.0, 0.0], [0.0, h])])
}

/// The same request through a fresh worker and the core's reader: the built shape and its
/// summary, or the core's error.
fn through_core(
    k: &mut KernelWorker,
    profile: &FaceRegions,
    along: &SweepPath,
    orientation: SweepOrientation,
    placement: f64,
) -> Result<(BuiltData, ShapeSummary), silico_core::Error> {
    let faces: ShapeData = k.make_faces(profile).unwrap().shape;
    let built = k.sweep_along(&faces, along, orientation, placement)?;
    let summary = k.summarize(&built.shape).unwrap();
    Ok((built, summary))
}

/// An error the core gives for a sweep: never a protocol error (which blames the worker and
/// says to start another, for an input any worker answers the same), always a message and a
/// suggestion.
fn assert_refused_as_data(what: &str, error: &silico_core::Error) {
    assert_ne!(
        error.code(),
        ErrorCode::ProtocolError,
        "{what}: a valid request's reply was called a broken worker: {} ({:?})",
        error.message(),
        error.cause()
    );
    assert!(error.suggestion().is_some(), "{what}: no suggestion");
}

fn assert_valid_volume(what: &str, s: &ShapeSummary, volume: f64) {
    assert!(s.valid, "{what}: the result isn't valid");
    assert_close(&format!("{what}: volume"), s.volume, volume, PRECISE);
}

// ---------------------------------------------------------------------------------------
// The placement refusal's words
// ---------------------------------------------------------------------------------------

/// The two places a `LoopMisplaced` message gives, as it writes them.
fn said_places(refusal: &Refusal) -> String {
    refusal.describe(None, &|e| e.to_string()).message
}

#[test]
fn a_loop_misplaced_by_less_than_half_a_nanometre_is_told_two_different_places() {
    // Broke (#673's break-it): the check refuses a placement more than 1e-7 mm (0.1 nm) from
    // OCCT's, and the message rounded both to the nanometre, so a miss between 1e-7 and 5e-7
    // read "0 mm along the path, not 0 mm". Now each is printed exactly.
    let message = said_places(&Refusal::LoopMisplaced {
        profile_loop: 0,
        abscissa: 0.0,
        expected: 3e-7,
    });
    assert!(
        !message.contains("0 mm along the path, not 0 mm"),
        "the refusal names the same place twice: {message}"
    );
    // End to end: an open path, where OCCT places the profile at the path's start, told
    // 3e-7 along it.
    let mut k = kernel();
    let error = through_core(&mut k, &disc_regions(1.0), &up(10.0), Follow, 3e-7)
        .expect_err("a loop 3e-7 off its place was swept");
    assert_eq!(error.parameter(), Some("path"));
    assert!(
        !error.message().contains("0 mm along the path, not 0 mm"),
        "{}",
        error.message()
    );
}

#[test]
fn a_loop_misplaced_at_a_huge_finite_distance_is_told_what_was_sent() {
    // Broke (#673's break-it): `check_sweep` takes any finite placement, and the message's
    // rounding, `(expected * 1e6).round() / 1e6`, overflowed past ~1.8e302 to "not inf mm".
    let message = said_places(&Refusal::LoopMisplaced {
        profile_loop: 0,
        abscissa: 0.0,
        expected: 1e303,
    });
    assert!(
        !message.contains("inf"),
        "a finite placement read back as infinite: {message}"
    );
    assert!(check_sweep(&up(10.0), 1e303).is_ok());
    let mut k = kernel();
    let error = through_core(&mut k, &disc_regions(1.0), &up(10.0), Follow, 1e303)
        .expect_err("a loop 1e303 along was swept");
    assert!(!error.message().contains("inf"), "{}", error.message());
}

// ---------------------------------------------------------------------------------------
// The request's own check, at its edges
// ---------------------------------------------------------------------------------------

#[test]
fn the_requests_check_takes_and_refuses_its_edge_values() {
    let ok = up(10.0);
    for bad in [
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -f64::MIN_POSITIVE,
        -5e-324,
        -1.0,
    ] {
        let error = check_sweep(&ok, bad).unwrap_err();
        assert_eq!(error.parameter, "placement", "{bad:?}");
    }
    for good in [-0.0, 0.0, 5e-324, f64::MAX] {
        assert!(check_sweep(&ok, good).is_ok(), "{good:?}");
    }
    // A path of a hundred curves is taken; one more is refused, naming the path (the sweep's
    // cap, MAX_SWEEP_PATH_CURVES, docs/ports/sweep.md, section 7, *The kernel's caps*).
    let chain = |n: usize| {
        path(
            SketchPlane::Xz,
            (0..n)
                .map(|i| line([0.0, i as f64], [0.0, (i + 1) as f64]))
                .collect(),
        )
    };
    assert_eq!(MAX_SWEEP_PATH_CURVES, 100);
    assert!(check_sweep(&chain(100), 0.0).is_ok());
    let error = check_sweep(&chain(101), 0.0).unwrap_err();
    assert_eq!(error.parameter, "path");
    assert_eq!(error.message, "a path may have at most 100 curves, got 101");
    // A joint an ulp apart is refused; one that differs only in a zero's sign is the same
    // point.
    let gap = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 10.0]),
            line([0.0, f64::from_bits(10.0f64.to_bits() + 1)], [0.0, 20.0]),
        ],
    );
    assert_eq!(check_sweep(&gap, 0.0).unwrap_err().parameter, "path");
    let signed = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [-0.0, 10.0]),
            line([0.0, 10.0], [0.0, 20.0]),
        ],
    );
    assert!(check_sweep(&signed, 0.0).is_ok());
    // A closed path whose last end is the first start with zeros of the other sign is
    // closed, and its points are each once.
    let closed = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [10.0, 0.0]),
            line([10.0, 0.0], [10.0, 10.0]),
            line([10.0, 10.0], [-0.0, -0.0]),
        ],
    );
    assert!(closed.is_closed());
    assert_eq!(closed.points().len(), 3);
    assert!(check_sweep(&closed, 0.0).is_ok());
    // A branch: an open path ending on its own middle, and one starting on it.
    let ends_on_middle = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 10.0]),
            line([0.0, 10.0], [10.0, 10.0]),
            line([10.0, 10.0], [0.0, 10.0]),
        ],
    );
    assert!(check_sweep(&ends_on_middle, 0.0).is_err());
    let through_start = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [10.0, 0.0]),
            line([10.0, 0.0], [10.0, 10.0]),
            line([10.0, 10.0], [0.0, 0.0]),
            line([0.0, 0.0], [-10.0, 0.0]),
        ],
    );
    assert!(check_sweep(&through_start, 0.0).is_err());
    // A circle with anything else, and an arc of a whole turn or none.
    let circle_and_line = path(
        SketchPlane::Xz,
        vec![circle([0.0, 0.0], 5.0), line([5.0, 0.0], [5.0, 10.0])],
    );
    assert!(check_sweep(&circle_and_line, 0.0).is_err());
    let whole = path(
        SketchPlane::Xz,
        vec![arc([0.0, 0.0], 5.0, 0.0, 2.0 * PI, [5.0, 0.0], [5.0, 0.0])],
    );
    assert!(check_sweep(&whole, 0.0).is_err());
}

// ---------------------------------------------------------------------------------------
// The history rule against what OCCT really builds
// ---------------------------------------------------------------------------------------

#[test]
fn a_disc_touching_an_arcs_axis_at_its_seam_vertex_builds_as_pappus_through_the_core() {
    // S12b (§8, M6.S3 "built (13.5π²)"): a disc r 3 at the origin along the quarter arc r 3
    // about (3, 0, 0): the disc touches the arc's axis at one point, (3, 0, 0), which is the
    // circle's own vertex (its parameter 0), so that vertex's rail is a point. By Pappus
    // 9π · 3 · π/2 = 13.5π²; its wall 6π · 3 · π/2 = 9π², its ends 18π.
    // Broke (#673's break-it): the degenerate rail's start and end are one vertex, which the
    // kernel reported as both the vertex's start and its end, so the core refused OCCT's
    // valid build as the worker's protocol error. Now the vertex is reported once, at the
    // first point it's at, and the rule walks each vertex's rails (`vertex_chain`).
    let profile = disc_regions(3.0);
    let built = sweep_along(
        &make_faces(&profile).unwrap().shape,
        &quarter(3.0),
        Follow,
        0.0,
    );
    let built = built.unwrap_or_else(|e| panic!("S12b refused: {:?}", e.refusal()));
    let s = summarize(&built.shape).unwrap();
    assert_valid_volume("S12b", &s, 13.5 * PI * PI);
    assert_close("S12b: area", s.area, 9.0 * PI * PI + 18.0 * PI, PRECISE);
    if let Err(fault) = built.history.checked_path_sweep(false) {
        panic!("S12b: OCCT's history isn't the sweep's rule: {fault}");
    }
    let mut k = kernel();
    match through_core(&mut k, &profile, &quarter(3.0), Follow, 0.0) {
        Ok((_, s)) => assert_valid_volume("S12b through the core", &s, 13.5 * PI * PI),
        Err(e) => {
            assert_refused_as_data("S12b through the core", &e);
            panic!("S12b refused: {}", e.message());
        }
    }
}

#[test]
fn two_half_circles_joined_on_an_arcs_axis_build_as_the_disc_does() {
    // S12b again (§8): the disc as two half circles joined at (3, 0) and (−3, 0), the first
    // on the arc's axis: a profile vertex on the axis whose rail is a point.
    // Broke (#673's break-it) as S12b did.
    let halves = regions(
        SketchPlane::Xy,
        vec![
            arc([0.0, 0.0], 3.0, 0.0, PI, [3.0, 0.0], [-3.0, 0.0]),
            arc([0.0, 0.0], 3.0, PI, 2.0 * PI, [-3.0, 0.0], [3.0, 0.0]),
        ],
        Vec::new(),
    );
    let mut k = kernel();
    match through_core(&mut k, &halves, &quarter(3.0), Follow, 0.0) {
        Ok((built, s)) => {
            assert_valid_volume("two halves", &s, 13.5 * PI * PI);
            if let Err(fault) = built.history.checked_path_sweep(false) {
                panic!("off the sweep's rule: {fault}");
            }
        }
        Err(e) => {
            assert_refused_as_data("two halves", &e);
            panic!("two halves refused: {}", e.message());
        }
    }
}

#[test]
fn an_annulus_along_a_quarter_arc_is_a_bent_tube_by_pappus() {
    // An annulus r 2 and r 1 at the origin along the quarter arc r 20: 3π · 20 · π/2 =
    // 30π²; its walls 4π · 10π and 2π · 10π, its ends 2 · 3π.
    let annulus = regions(
        SketchPlane::Xy,
        vec![circle([0.0, 0.0], 2.0)],
        vec![reversed(vec![circle([0.0, 0.0], 1.0)])],
    );
    let mut k = kernel();
    let (built, s) = through_core(&mut k, &annulus, &quarter(20.0), Follow, 0.0)
        .unwrap_or_else(|e| panic!("{}: {:?}", e.message(), e.cause()));
    assert_valid_volume("bent tube", &s, 30.0 * PI * PI);
    assert_close(
        "bent tube: area",
        s.area,
        60.0 * PI * PI + 6.0 * PI,
        PRECISE,
    );
    assert_eq!(built.history.result.solids, 1);
}

#[test]
fn a_square_with_a_square_hole_along_a_line_an_arc_and_a_line_is_pappus() {
    // A 4 × 4 square with a 2 × 2 hole, both about the origin, along a line 10, a quarter
    // arc r 10, and a line 10: its section's centroid and its outline's both ride the path,
    // so 12 · (20 + 5π), its walls 24 · (20 + 5π), its ends 2 · 12. E = V = 8, C = 3:
    // 2 + 24 faces.
    let holed = regions(
        SketchPlane::Xy,
        rectangle(-2.0, -2.0, 4.0, 4.0),
        vec![reversed(rectangle(-1.0, -1.0, 2.0, 2.0))],
    );
    let lal = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 10.0]),
            arc([10.0, 10.0], 10.0, PI, FRAC_PI_2, [0.0, 10.0], [10.0, 20.0]),
            line([10.0, 20.0], [20.0, 20.0]),
        ],
    );
    let length = 20.0 + 5.0 * PI;
    let mut k = kernel();
    let (built, s) = through_core(&mut k, &holed, &lal, Follow, 0.0)
        .unwrap_or_else(|e| panic!("{}: {:?}", e.message(), e.cause()));
    assert_valid_volume("holed square", &s, 12.0 * length);
    assert_close("holed square: area", s.area, 24.0 * length + 24.0, PRECISE);
    assert_eq!(built.history.result.faces, 26);
}

#[test]
fn collinear_lines_in_a_path_build_one_straight_prism() {
    // A 2 × 2 square along two lines straight on: 4 · 20 = 80; its walls 8 · 20, its ends 8.
    let square = regions(SketchPlane::Xy, rectangle(-1.0, -1.0, 2.0, 2.0), Vec::new());
    let straight = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 10.0]),
            line([0.0, 10.0], [0.0, 20.0]),
        ],
    );
    let mut k = kernel();
    let (_, s) = through_core(&mut k, &square, &straight, Follow, 0.0)
        .unwrap_or_else(|e| panic!("{}: {:?}", e.message(), e.cause()));
    assert_valid_volume("collinear", &s, 80.0);
    assert_close("collinear: area", s.area, 168.0, PRECISE);
}

#[test]
fn arcs_whose_angles_are_a_turn_or_two_off_sweep_the_same_quarter() {
    // The quarter arc r 20, its angles from π to π/2, given a turn up, a turn down, and two
    // turns down (all within the check's 4π): the same arc, the same 40π².
    let mut k = kernel();
    for (what, from, to) in [
        ("as drawn", PI, FRAC_PI_2),
        ("a turn up", 3.0 * PI, 2.5 * PI),
        ("a turn down", -PI, -1.5 * PI),
        ("two turns down", -3.0 * PI, -3.5 * PI),
    ] {
        let along = path(
            SketchPlane::Xz,
            vec![arc([20.0, 0.0], 20.0, from, to, [0.0, 0.0], [20.0, 20.0])],
        );
        match through_core(&mut k, &disc_regions(2.0), &along, Follow, 0.0) {
            Ok((_, s)) => assert_valid_volume(what, &s, 40.0 * PI * PI),
            Err(e) => {
                assert_refused_as_data(what, &e);
                panic!("{what}: refused: {}", e.message());
            }
        }
    }
}

#[test]
fn an_arc_just_short_of_a_whole_turn_sweeps_an_open_ring() {
    // A disc r 2 at the origin along an arc r 20 about (20, 0) on XZ from angle π round to
    // 1e-5 short of a turn: an open ring whose end face is 2e-4 short of its start. By
    // Pappus 4π · 20 · (2π − 1e-5).
    let theta = 2.0 * PI - 1e-5;
    let to = PI - theta;
    let end = [20.0 + 20.0 * libm::cos(to), 20.0 * libm::sin(to)];
    let along = path(
        SketchPlane::Xz,
        vec![arc([20.0, 0.0], 20.0, PI, to, [0.0, 0.0], end)],
    );
    assert!(check_sweep(&along, 0.0).is_ok());
    let mut k = kernel();
    match through_core(&mut k, &disc_regions(2.0), &along, Follow, 0.0) {
        Ok((built, s)) => {
            assert_valid_volume("open ring", &s, 80.0 * PI * theta);
            if let Err(fault) = built.history.checked_path_sweep(false) {
                panic!("off the sweep's rule: {fault}");
            }
        }
        Err(e) => {
            assert_refused_as_data("open ring", &e);
            panic!("open ring refused: {}", e.message());
        }
    }
}

/// The 40 × 40 rounded rectangle on XZ (corners r 10) open at its start: its first line
/// starting `gap` along from where its last arc ends, `(−10, −20)`.
fn nearly_closed(gap: f64) -> SweepPath {
    path(
        SketchPlane::Xz,
        vec![
            line([-10.0 + gap, -20.0], [10.0, -20.0]),
            arc(
                [10.0, -10.0],
                10.0,
                -FRAC_PI_2,
                0.0,
                [10.0, -20.0],
                [20.0, -10.0],
            ),
            line([20.0, -10.0], [20.0, 10.0]),
            arc(
                [10.0, 10.0],
                10.0,
                0.0,
                FRAC_PI_2,
                [20.0, 10.0],
                [10.0, 20.0],
            ),
            line([10.0, 20.0], [-10.0, 20.0]),
            arc(
                [-10.0, 10.0],
                10.0,
                FRAC_PI_2,
                PI,
                [-10.0, 20.0],
                [-20.0, 10.0],
            ),
            line([-20.0, 10.0], [-20.0, -10.0]),
            arc(
                [-10.0, -10.0],
                10.0,
                PI,
                1.5 * PI,
                [-20.0, -10.0],
                [-10.0, -20.0],
            ),
        ],
    )
}

#[test]
fn a_path_whose_ends_are_within_occts_tolerance_but_not_joined_is_swept_open_or_refused() {
    // Its two ends 5e-8 apart (inside OCCT's 1e-7, so their vertices overlap) and 2e-7: an
    // open path by the request's rule. A disc r 2 square to its first line at its start:
    // 4π · (80 + 20π − gap) by Pappus, or a refusal as data; never a reply the core calls a
    // broken worker.
    for gap in [5e-8, 2e-7] {
        let along = nearly_closed(gap);
        assert!(!along.is_closed());
        assert!(check_sweep(&along, 0.0).is_ok());
        let frame = FaceFrame {
            origin: [-10.0 + gap, 0.0, -20.0],
            x: [0.0, 1.0, 0.0],
            y: [0.0, 0.0, 1.0],
        };
        let profile = regions(
            SketchPlane::Face(frame),
            vec![circle([0.0, 0.0], 2.0)],
            Vec::new(),
        );
        let mut k = kernel();
        match through_core(&mut k, &profile, &along, Follow, 0.0) {
            Ok((_, s)) => assert_valid_volume(
                &format!("gap {gap}"),
                &s,
                4.0 * PI * (80.0 + 20.0 * PI - gap),
            ),
            Err(e) => assert_refused_as_data(&format!("gap {gap}"), &e),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Nonsense the kernel must not build
// ---------------------------------------------------------------------------------------

#[test]
fn a_path_in_the_profiles_own_plane_is_not_built_flat() {
    // A disc r 1 on XY along a line on XY through its centre: the profile slides within its
    // own plane, a sheet of no thickness. Refused, follow or fixed, never a solid.
    let along = path(SketchPlane::Xy, vec![line([0.0, 0.0], [10.0, 0.0])]);
    let disc = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 1.0)], Vec::new());
    for orientation in [Follow, Fixed] {
        match sweep_along(&disc, &along, orientation, 0.0) {
            Ok(built) => {
                let s = summarize(&built.shape).unwrap();
                panic!(
                    "{orientation:?}: swept flat into a solid of volume {}",
                    s.volume
                );
            }
            Err(e) => assert_eq!(
                *e.refusal(),
                Refusal::ResultInvalid {
                    operation: Operation::Sweep,
                    edges: Vec::new(),
                },
                "{orientation:?}: {}",
                e.message()
            ),
        }
    }
}

#[test]
fn a_closed_path_that_goes_there_and_back_is_not_a_solid() {
    // A line up 10 and the same line back down: closed, its two points distinct, so the
    // request's check takes it (a corner is the core's to refuse). The tube is swept over
    // itself one way and back: no solid.
    let there_and_back = path(
        SketchPlane::Xz,
        vec![line([0.0, 0.0], [0.0, 10.0]), line([0.0, 10.0], [0.0, 0.0])],
    );
    assert!(there_and_back.is_closed());
    let disc = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 1.0)], Vec::new());
    for orientation in [Follow, Fixed] {
        if let Ok(built) = sweep_along(&disc, &there_and_back, orientation, 0.0) {
            let s = summarize(&built.shape).unwrap();
            panic!(
                "{orientation:?}: there and back built, volume {}, valid {}",
                s.volume, s.valid
            );
        }
    }
}

#[test]
fn a_moved_face_is_refused_naming_the_faces_or_swept_where_it_is() {
    // A disc moved 5 up (the face carries a location): the kernel's own `translate`'s result
    // given as the profile. Either swept where it lies (10π up a line from z 5 to 15) or
    // refused naming `faces`; not an OCCT failure whose advice is about the path's arcs.
    let disc = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 1.0)], Vec::new());
    let moved = translate(&disc, [0.0, 0.0, 5.0]).unwrap().shape;
    let along = path(SketchPlane::Xz, vec![line([0.0, 5.0], [0.0, 15.0])]);
    match sweep_along(&moved, &along, Follow, 0.0) {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            assert_valid_volume("moved", &s, 10.0 * PI);
        }
        Err(e) => {
            // Broke (#673's break-it): sweep.h threw "the profile's face is reversed or
            // moved", which came back as OCCT's failure with the sweep's advice, naming no
            // parameter. Now the bridge says so first, and it's refused naming `faces`.
            assert!(
                matches!(e.refusal(), Refusal::InvalidParameter { parameter, .. } if parameter == "faces"),
                "a moved face: {:?}, {} ({:?})",
                e.refusal(),
                e.message(),
                e.suggestion()
            );
        }
    }
}

#[test]
fn paths_at_the_extremes_of_length_sweep_their_volume_or_refuse() {
    // A disc r 1 along a line 2e-7 long (twice OCCT's tolerance): π · 2e-7, or a refusal.
    let disc1 = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 1.0)], Vec::new());
    match sweep_along(&disc1, &up(2e-7), Follow, 0.0) {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            assert!(s.valid, "a 2e-7 sweep isn't valid");
            assert_close("2e-7 long", s.volume, PI * 2e-7, 1e-6);
        }
        Err(e) => assert!(!e.message().is_empty()),
    }
    // A disc r 1e-3 along a line a kilometre long: π · 1e-6 · 1e6 = π.
    let thin = face(SketchPlane::Xy, vec![circle([0.0, 0.0], 1e-3)], Vec::new());
    match sweep_along(&thin, &up(1e6), Follow, 0.0) {
        Ok(built) => {
            let s = summarize(&built.shape).unwrap();
            assert!(s.valid, "a kilometre-long needle isn't valid");
            assert_close("needle", s.volume, PI, 1e-6);
        }
        Err(e) => assert!(!e.message().is_empty()),
    }
}

// ---------------------------------------------------------------------------------------
// Determinism and the input left alone
// ---------------------------------------------------------------------------------------

#[test]
fn sweeping_one_face_twice_in_a_process_gives_the_same_bytes_and_leaves_it_as_it_was() {
    let profile = face(SketchPlane::Xy, rectangle(-1.0, -1.0, 2.0, 2.0), Vec::new());
    let before = to_brep(&profile).unwrap();
    let lal = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 10.0]),
            arc([10.0, 10.0], 10.0, PI, FRAC_PI_2, [0.0, 10.0], [10.0, 20.0]),
            line([10.0, 20.0], [20.0, 20.0]),
        ],
    );
    let first: Built = sweep_along(&profile, &lal, Follow, 0.0).unwrap();
    assert_eq!(
        to_brep(&profile).unwrap(),
        before,
        "the profile's bytes changed"
    );
    let again: Built = sweep_along(&profile, &lal, Follow, 0.0).unwrap();
    assert_eq!(
        to_brep(&first.shape).unwrap(),
        to_brep(&again.shape).unwrap(),
        "the same sweep twice gave other bytes"
    );
    assert_eq!(first.history, again.history);
    // A refusal in between leaves the next sweep as it was.
    assert!(sweep_along(&profile, &lal, Follow, 1.0).is_err());
    let after: Built = sweep_along(&profile, &lal, Follow, 0.0).unwrap();
    assert_eq!(
        to_brep(&first.shape).unwrap(),
        to_brep(&after.shape).unwrap()
    );
}

#[test]
fn a_square_whose_corner_is_the_paths_start_builds_through_the_core() {
    // FreeCAD's testPartDesignElementMapPipe: a unit square swept along a unit line from its
    // corner at the origin (the profile's vertex on the path, its rail the path itself):
    // volume 1, area 6, 6/12/8.
    let square = regions(SketchPlane::Xy, rectangle(0.0, 0.0, 1.0, 1.0), Vec::new());
    let mut k = kernel();
    let (built, s) = through_core(&mut k, &square, &up(1.0), Follow, 0.0)
        .unwrap_or_else(|e| panic!("{}: {:?}", e.message(), e.cause()));
    assert_valid_volume("unit square", &s, 1.0);
    assert_close("unit square: area", s.area, 6.0, PRECISE);
    assert_eq!([s.faces, s.edges, s.vertices], [6, 12, 8]);
    // Where it stands: the unit cube from the origin (a square placed or turned wrongly
    // keeps the volume, area, and counts). OCCT's tight box grows by the shape's
    // tolerance, 1e-7.
    let [low, high] = s.bounds.unwrap();
    for k in 0..3 {
        assert!(
            low[k].abs() <= 2e-7 && (high[k] - 1.0).abs() <= 2e-7,
            "unit square: box {low:?} to {high:?}"
        );
    }
    if let Err(fault) = built.history.checked_path_sweep(false) {
        panic!("off the sweep's rule: {fault}");
    }
}

/// The fake kernel's answer to `request`.
fn on_the_fake<T: Send + std::fmt::Debug + 'static>(
    request: silico_core::kernel::KernelRequest<T>,
) -> Result<T, silico_core::Error> {
    use silico_core::kernel::Kernel;
    let fake = silico_core::fake::FakeKernel::new(1).unwrap();
    match fake.submit(fake.generation(), request).wait() {
        silico_core::pool::Outcome::Done(result) => result,
        silico_core::pool::Outcome::Superseded => panic!("superseded"),
    }
}

#[test]
fn the_fake_refuses_what_the_kernel_refuses_of_a_path_in_the_profiles_plane() {
    // The kernel refuses a disc on XY swept along a line on XY through it, follow or fixed
    // (a_path_in_the_profiles_own_plane_is_not_built_flat); the fake, standing in for it in
    // the core's tests, must not build a solid of it.
    // Broke (#673's break-it), follow: the fake's measure was A · L whatever the path's
    // direction, so it built a solid of volume 10π the kernel never would.
    let along = path(SketchPlane::Xy, vec![line([0.0, 0.0], [10.0, 0.0])]);
    for orientation in [Follow, Fixed] {
        let faces = on_the_fake(
            silico_core::kernel::KernelRequest::make_faces(&disc_regions(1.0)).unwrap(),
        )
        .unwrap()
        .shape;
        let made = on_the_fake(
            silico_core::kernel::KernelRequest::sweep_along(&faces, &along, orientation, 0.0)
                .unwrap(),
        );
        let Err(fake) = made else {
            panic!("{orientation:?}: the fake swept a profile along its own plane");
        };
        // As the kernel refuses it, through the core: the same code and parameter.
        let mut k = kernel();
        let real = through_core(&mut k, &disc_regions(1.0), &along, orientation, 0.0)
            .expect_err("the kernel swept a profile along its own plane");
        assert_eq!(
            (fake.code(), fake.parameter()),
            (real.code(), real.parameter()),
            "{orientation:?}: the fake's {} against the kernel's {}",
            fake.message(),
            real.message()
        );
    }
}

#[test]
fn the_fake_refuses_what_the_kernel_refuses_past_the_sweeps_caps() {
    // The core's tests rebuild sweeps on the fake: past the kernel's caps it must refuse as
    // the kernel does, the same code, parameter, and words (docs/ports/sweep.md, section 7,
    // *The kernel's caps*): a 101-gon along 10 lines, 1010 side faces, and a 501-gon along
    // one.
    let gon = |n: usize| {
        let at = |k: usize| {
            let a = 2.0 * PI * (k % n) as f64 / n as f64;
            [5.0 * libm::cos(a), 5.0 * libm::sin(a)]
        };
        regions(
            SketchPlane::Xy,
            (0..n).map(|k| line(at(k), at(k + 1))).collect(),
            Vec::new(),
        )
    };
    let up_by = |m: usize| {
        path(
            SketchPlane::Xz,
            (0..m)
                .map(|i| line([0.0, i as f64], [0.0, (i + 1) as f64]))
                .collect(),
        )
    };
    for (n, m, parameter) in [(101, 10, "path"), (501, 1, "faces")] {
        let faces = on_the_fake(silico_core::kernel::KernelRequest::make_faces(&gon(n)).unwrap())
            .unwrap()
            .shape;
        let Err(fake) = on_the_fake(
            silico_core::kernel::KernelRequest::sweep_along(&faces, &up_by(m), Follow, 0.0)
                .unwrap(),
        ) else {
            panic!("{n} × {m}: the fake swept past the caps");
        };
        let mut k = kernel();
        let real = through_core(&mut k, &gon(n), &up_by(m), Follow, 0.0)
            .expect_err("the kernel swept past the caps");
        assert_eq!(real.code(), ErrorCode::InvalidInput, "{n} × {m}");
        assert_eq!(real.parameter(), Some(parameter), "{n} × {m}");
        assert_eq!(
            (fake.code(), fake.parameter(), fake.message()),
            (real.code(), real.parameter(), real.message()),
            "{n} × {m}"
        );
    }
}
