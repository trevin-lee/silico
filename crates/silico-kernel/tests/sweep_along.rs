//! M6.S2: the sweep along a path in the kernel (docs/ports/sweep.md, §7, *The kernel
//! request*; §8's M6.S2 row): a profile's face swept along a spine of lines and arcs, or one
//! circle, on the real kernel. Every volume, area, centre of mass, and tight box is worked out
//! by hand (Pappus's theorems, Cavalieri's principle, and the centroids of discs, squares, and
//! arcs), with §2's counts, so a profile placed or turned wrongly, which keeps its volume,
//! fails. The history of a square along a line, an arc, and a line is checked entry by entry
//! against where each element must be. The placement check is tested both ways, each loop
//! placed where the hand puts it built and elsewhere refused with OCCT's own abscissa; the
//! refusals come back as data; two of OCCT's wrong results are pinned as built; and the same
//! request gives the same bytes on any worker and through the pool.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::{FRAC_PI_2, PI, SQRT_2};
use std::time::Duration;

use super::close::assert_close;
use super::kernel::kernel;
use silico_core::ErrorCode;
use silico_core::kernel::{BuiltData, Generation, KernelRequest};
use silico_core::pool::{KernelPool, Outcome};
use silico_kernel::{
    Built, Curve, ElementKind, ElementRef, FaceFrame, FaceRegions, KernelErrorKind, Refusal,
    Region, Shape, SketchPlane, make_faces, point_distance, summarize, sweep_along,
};
use silico_protocol::{Operation, PipeStatus, SweepOrientation, SweepPath};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// The relative precision a summary's volume and area are integrated to.
const PRECISE: f64 = 1e-7;

/// How far a point worked out by hand may be from where OCCT puts it, in millimetres.
const NEAR: f64 = 1e-7;

/// How far a box's side may be from where the hand puts it: [`NEAR`], and the sweep's
/// tolerance, 1e-7 (FreeCAD's), by which OCCT's box grows its elements.
const BOX_NEAR: f64 = NEAR + 1e-7;

/// How far OCCT's placement may be from a hand value, in millimetres.
const PLACED: f64 = 1e-9;

use SweepOrientation::{Fixed, Follow};

fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

fn circle(center: [f64; 2], radius: f64) -> Curve {
    Curve::Circle { center, radius }
}

/// The arc about `center` of `radius` from angle `from` to `to` (clockwise where `to` is the
/// smaller), its ends `start` and `end`, given exactly so a path's curves meet exactly.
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

/// The `w` × `h` rectangle from `(x, y)`, counter-clockwise from its lowest corner.
fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<Curve> {
    let p = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// A loop run the other way round: a hole's, from an outer loop's.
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

/// The face OCCT makes of one region on `plane`.
fn face(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> Shape {
    make_faces(&FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    })
    .unwrap()
    .shape
}

/// A disc of radius `r` at `(x, y)` on XY.
fn disc(x: f64, y: f64, r: f64) -> Shape {
    face(SketchPlane::Xy, vec![circle([x, y], r)], Vec::new())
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

/// A straight path on XZ from `(x, 0, 0)` up to `(x, 0, h)`.
fn up(x: f64, h: f64) -> SweepPath {
    path(SketchPlane::Xz, vec![line([x, 0.0], [x, h])])
}

fn swept(faces: &Shape, along: &SweepPath, orientation: SweepOrientation, at: f64) -> Built {
    sweep_along(faces, along, orientation, at).unwrap()
}

fn refusal(faces: &Shape, along: &SweepPath, orientation: SweepOrientation, at: f64) -> Refusal {
    match sweep_along(faces, along, orientation, at) {
        Ok(_) => panic!("swept"),
        Err(e) => e.refusal().clone(),
    }
}

/// What a sweep must measure, by hand.
struct Want {
    volume: f64,
    area: f64,
    center: [f64; 3],
    bounds: [[f64; 3]; 2],
    counts: Option<[u32; 3]>,
}

/// The volume, area, centre of mass, tight box, and counts of a valid result, and its
/// history the sweep's rule.
fn assert_swept(what: &str, built: &Built, closed: bool, want: Want) {
    let s = summarize(&built.shape).unwrap();
    assert!(s.valid, "{what}: the result isn't valid");
    assert_close(&format!("{what}: volume"), s.volume, want.volume, PRECISE);
    assert_close(&format!("{what}: area"), s.area, want.area, PRECISE);
    let scale = libm::cbrt(want.volume);
    for k in 0..3 {
        assert!(
            (s.center[k] - want.center[k]).abs() <= PRECISE * scale,
            "{what}: centre of mass {:?}, want {:?}",
            s.center,
            want.center
        );
    }
    let [low, high] = s.bounds.unwrap();
    for k in 0..3 {
        assert!(
            (low[k] - want.bounds[0][k]).abs() <= BOX_NEAR
                && (high[k] - want.bounds[1][k]).abs() <= BOX_NEAR,
            "{what}: box {:?}, want {:?}",
            [low, high],
            want.bounds
        );
    }
    if let Some(counts) = want.counts {
        assert_eq!([s.faces, s.edges, s.vertices], counts, "{what}: the counts");
    }
    assert_eq!(built.history.result.solids, 1, "{what}: one solid");
    built.history.validate(2).unwrap();
    // OCCT's history, paired as the core pairs it, keeps the sweep's rule.
    if let Err(fault) = built.history.checked_path_sweep(closed) {
        panic!("{what}: the history: {fault}");
    }
}

/// The centre of mass of a disc or square's sweep along an arc of angle `theta` about
/// `center` (on XZ), from angle `from`, by Pappus: the profile's `∫ρ dA` and `∫ρ² dA` about
/// the arc's axis put its centroid `∫ρ² / ∫ρ` from the axis, along the arc's mean direction.
fn arc_centroid(center: [f64; 2], from: f64, to: f64, moment1: f64, moment2: f64) -> [f64; 3] {
    let radial = moment2 / moment1;
    let span = to - from;
    let (cx, cz) = (
        (libm::sin(to) - libm::sin(from)) / span,
        (libm::cos(from) - libm::cos(to)) / span,
    );
    [center[0] + radial * cx, 0.0, center[1] + radial * cz]
}

#[test]
fn testpipe_and_a_straight_path_build_as_cylinders() {
    // S1, FreeCAD's TestPipe: a circle r 1 along a line 1: π, area 2π + 2π, 3/3/2.
    let s1 = swept(&disc(0.0, 0.0, 1.0), &up(0.0, 1.0), Follow, 0.0);
    assert_swept(
        "S1",
        &s1,
        false,
        Want {
            volume: PI,
            area: 4.0 * PI,
            center: [0.0, 0.0, 0.5],
            bounds: [[-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]],
            counts: Some([3, 3, 2]),
        },
    );
    // S3: a circle r 2 along a line 50: 200π; area 4π·50 + 8π.
    let s3 = swept(&disc(0.0, 0.0, 2.0), &up(0.0, 50.0), Follow, 0.0);
    assert_swept(
        "S3",
        &s3,
        false,
        Want {
            volume: 200.0 * PI,
            area: 208.0 * PI,
            center: [0.0, 0.0, 25.0],
            bounds: [[-2.0, -2.0, 0.0], [2.0, 2.0, 50.0]],
            counts: Some([3, 3, 2]),
        },
    );
    // S7c: the path beside the profile, x = 10, from its plane: the profile keeps its offset,
    // and the solid is where the profile is: 80π, area 80π + 8π.
    let s7c = swept(&disc(0.0, 0.0, 2.0), &up(10.0, 20.0), Follow, 0.0);
    assert_swept(
        "S7c",
        &s7c,
        false,
        Want {
            volume: 80.0 * PI,
            area: 88.0 * PI,
            center: [0.0, 0.0, 10.0],
            bounds: [[-2.0, -2.0, 0.0], [2.0, 2.0, 20.0]],
            counts: Some([3, 3, 2]),
        },
    );
    // S11: an annulus r 2 and r 1 along a line 10: a tube, 30π; its walls 60π and its ends
    // 2 · 3π; 4/6/4.
    let annulus = face(
        SketchPlane::Xy,
        vec![circle([0.0, 0.0], 2.0)],
        vec![reversed(vec![circle([0.0, 0.0], 1.0)])],
    );
    let s11 = swept(&annulus, &up(0.0, 10.0), Follow, 0.0);
    assert_swept(
        "S11",
        &s11,
        false,
        Want {
            volume: 30.0 * PI,
            area: 66.0 * PI,
            center: [0.0, 0.0, 5.0],
            bounds: [[-2.0, -2.0, 0.0], [2.0, 2.0, 10.0]],
            counts: Some([4, 6, 4]),
        },
    );
}

#[test]
fn an_oblique_path_keeps_the_profile_at_its_angle() {
    // S9: the path at 45° to the profile's plane, 10√2 long: the disc kept level, its
    // height 10, so 40π by Cavalieri. Its wall is the perimeter of its square section (an
    // ellipse of semi-axes 2 and 2 cos 45°) times its length, and its ends 2 · 4π.
    let s9 = swept(
        &disc(0.0, 0.0, 2.0),
        &path(SketchPlane::Xz, vec![line([0.0, 0.0], [10.0, 10.0])]),
        Follow,
        0.0,
    );
    let (a, b) = (2.0, SQRT_2);
    // The ellipse's perimeter by the trapezoid rule on its smooth periodic integrand,
    // exact to rounding with this many points.
    let n = 4096;
    let perimeter: f64 = (0..n)
        .map(|i| {
            let t = 2.0 * PI * f64::from(i) / f64::from(n);
            (a * a * libm::sin(t) * libm::sin(t) + b * b * libm::cos(t) * libm::cos(t)).sqrt()
        })
        .sum::<f64>()
        * 2.0
        * PI
        / f64::from(n);
    assert_swept(
        "S9",
        &s9,
        false,
        Want {
            volume: 40.0 * PI,
            area: perimeter * 10.0 * SQRT_2 + 8.0 * PI,
            center: [5.0, 0.0, 5.0],
            bounds: [[-2.0, -2.0, 0.0], [12.0, 2.0, 10.0]],
            counts: Some([3, 3, 2]),
        },
    );
}

#[test]
fn along_arcs_the_solids_are_pappus_and_the_profile_turns_with_the_path() {
    // S4: a circle r 2 along the quarter arc r 20: 4π · 10π = 40π²; its wall 4π · 10π and
    // its ends 8π. The disc's centroid ∫ρ² / ∫ρ = (400 + 1) / 20 from the axis.
    let disc2 = disc(0.0, 0.0, 2.0);
    let s4 = swept(&disc2, &quarter(20.0), Follow, 0.0);
    let a = 4.0 * PI;
    assert_swept(
        "S4",
        &s4,
        false,
        Want {
            volume: 40.0 * PI * PI,
            area: 40.0 * PI * PI + 8.0 * PI,
            center: arc_centroid([20.0, 0.0], FRAC_PI_2, PI, 20.0 * a, 401.0 * a),
            bounds: [[-2.0, -2.0, 0.0], [20.0, 2.0, 22.0]],
            counts: Some([3, 3, 2]),
        },
    );
    // S4b: the same arc drawn from its other end is another path (it starts at (20, 0, 20));
    // its own solid is the same tube, from there.
    // S10: a rectangle 4 × 2 along it: 8 × 10π; its wall 12 × 10π and ends 16; 6/12/8.
    // About the axis, ρ = 20 − x: ∫ρ dA = 160, ∫ρ² dA = 3200 + 32/3.
    let s10 = swept(
        &face(SketchPlane::Xy, rectangle(-2.0, -1.0, 4.0, 2.0), Vec::new()),
        &quarter(20.0),
        Follow,
        0.0,
    );
    assert_swept(
        "S10",
        &s10,
        false,
        Want {
            volume: 80.0 * PI,
            area: 120.0 * PI + 16.0,
            center: arc_centroid([20.0, 0.0], FRAC_PI_2, PI, 160.0, 3200.0 + 32.0 / 3.0),
            bounds: [[-2.0, -1.0, 0.0], [20.0, 1.0, 22.0]],
            counts: Some([6, 12, 8]),
        },
    );
    // S13: a square 4 from x 3 to 7, beside the path, along the same arc (the path starts on
    // the profile's plane outside the profile): ρ from 13 to 17, 16 · 15 · π/2 = 120π; its
    // wall 16 · 15 · π/2 and ends 32; ∫ρ dA = 240, ∫ρ² dA = 4 (17³ − 13³) / 3 = 10864/3.
    let square = face(SketchPlane::Xy, rectangle(3.0, -2.0, 4.0, 4.0), Vec::new());
    let s13 = swept(&square, &quarter(20.0), Follow, 0.0);
    assert_swept(
        "S13",
        &s13,
        false,
        Want {
            volume: 120.0 * PI,
            area: 120.0 * PI + 32.0,
            center: arc_centroid([20.0, 0.0], FRAC_PI_2, PI, 240.0, 10864.0 / 3.0),
            bounds: [[3.0, -2.0, 0.0], [20.0, 2.0, 17.0]],
            counts: Some([6, 12, 8]),
        },
    );
    // S13 fixed: the square translated, never turned, rising 20: 16 · 20 = 320. Its sides
    // along x sweep planes of 4 · 20 each, those along y cylinders of 4 · 10π each, its ends
    // 32. Its centre: x = 5 + the mean over z of 20 − √(400 − z²), 20 − 5π; z = 10.
    let fixed = swept(&square, &quarter(20.0), Fixed, 0.0);
    assert_swept(
        "S13 fixed",
        &fixed,
        false,
        Want {
            volume: 320.0,
            area: 192.0 + 80.0 * PI,
            center: [25.0 - 5.0 * PI, 0.0, 10.0],
            bounds: [[3.0, -2.0, 0.0], [27.0, 2.0, 20.0]],
            counts: None,
        },
    );
}

#[test]
fn a_line_an_arc_and_a_line_and_an_s_curve_build_as_their_pieces() {
    // S5: line 30, tangent quarter arc r 10, line 20: 4π(50 + 5π); 5/7/4.
    let s5 = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 30.0]),
            arc([10.0, 30.0], 10.0, PI, FRAC_PI_2, [0.0, 30.0], [10.0, 40.0]),
            line([10.0, 40.0], [30.0, 40.0]),
        ],
    );
    let a = 4.0 * PI;
    let pieces = [
        (a * 30.0, [0.0, 0.0, 15.0]),
        (
            a * 5.0 * PI,
            arc_centroid([10.0, 30.0], FRAC_PI_2, PI, 10.0 * a, 101.0 * a),
        ),
        (a * 20.0, [20.0, 0.0, 40.0]),
    ];
    let volume: f64 = pieces.iter().map(|p| p.0).sum();
    let center = [0, 1, 2].map(|k| pieces.iter().map(|p| p.0 * p.1[k]).sum::<f64>() / volume);
    let built = swept(&disc(0.0, 0.0, 2.0), &s5, Follow, 0.0);
    assert_swept(
        "S5",
        &built,
        false,
        Want {
            volume: 4.0 * PI * (50.0 + 5.0 * PI),
            area: 4.0 * PI * (50.0 + 5.0 * PI) + 8.0 * PI,
            center,
            bounds: [[-2.0, -2.0, 0.0], [30.0, 2.0, 42.0]],
            counts: Some([5, 7, 4]),
        },
    );
    // S14: an S-curve, two tangent 30° arcs r 20 curving opposite ways, a square 2 from x 1
    // to 3: inside the first arc's turn (ρ 17 to 19) and outside the second's (21 to 23), no
    // flip at the inflection: 4 · 18 · π/6 + 4 · 22 · π/6 = 80π/3.
    let h = 10.0 * 3f64.sqrt();
    let joint = [20.0 - h, 10.0];
    let second = [20.0 - 2.0 * h, 20.0];
    let s14 = path(
        SketchPlane::Xz,
        vec![
            arc([20.0, 0.0], 20.0, PI, 5.0 * PI / 6.0, [0.0, 0.0], joint),
            arc(second, 20.0, -PI / 6.0, 0.0, joint, [40.0 - 2.0 * h, 20.0]),
        ],
    );
    let first_piece = (
        12.0 * PI,
        arc_centroid([20.0, 0.0], 5.0 * PI / 6.0, PI, 72.0, 3892.0 / 3.0),
    );
    let second_piece = (
        44.0 * PI / 3.0,
        arc_centroid(second, -PI / 6.0, 0.0, 88.0, 5812.0 / 3.0),
    );
    let volume = first_piece.0 + second_piece.0;
    let center = [0, 1, 2]
        .map(|k| (first_piece.0 * first_piece.1[k] + second_piece.0 * second_piece.1[k]) / volume);
    let built = swept(
        &face(SketchPlane::Xy, rectangle(1.0, -1.0, 2.0, 2.0), Vec::new()),
        &s14,
        Follow,
        0.0,
    );
    assert_swept(
        "S14",
        &built,
        false,
        Want {
            volume: 80.0 * PI / 3.0,
            area: 8.0 * 40.0 * PI / 6.0 + 8.0,
            center,
            bounds: [[1.0, -1.0, 0.0], [43.0 - 2.0 * h, 1.0, 20.0]],
            counts: None,
        },
    );
}

/// The 40 × 40 rectangle on XZ about the origin with corners rounded r 10, closed,
/// counter-clockwise from `(−10, −20)`: its bottom, then each corner and side in turn. Its
/// right side crosses the XY plane at `(20, 0, 0)` after 20 + 5π + 10.
fn rounded() -> Vec<Curve> {
    vec![
        line([-10.0, -20.0], [10.0, -20.0]),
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
    ]
}

/// The circle r 20 on XZ about the origin: its vertex at `(20, 0, 0)`.
fn ring() -> SweepPath {
    path(SketchPlane::Xz, vec![circle([0.0, 0.0], 20.0)])
}

#[test]
fn closed_paths_build_as_tori_and_tubes_with_each_loop_where_the_core_says() {
    // S8: a disc r 2 at (20, 0, 0) round the ring: a torus, 160π², its area 4π · 40π; 1/2/1,
    // placed at the ring's vertex, 0 along it.
    let ring_box = [[-22.0, -2.0, -22.0], [22.0, 2.0, 22.0]];
    let s8 = swept(&disc(20.0, 0.0, 2.0), &ring(), Follow, 0.0);
    assert_swept(
        "S8",
        &s8,
        true,
        Want {
            volume: 160.0 * PI * PI,
            area: 160.0 * PI * PI,
            center: [0.0; 3],
            bounds: ring_box,
            counts: Some([1, 2, 1]),
        },
    );
    // S8c: at (−20, 0, 0), half way round: the same torus, placed at 20π.
    let s8c = swept(&disc(-20.0, 0.0, 2.0), &ring(), Follow, 20.0 * PI);
    assert_swept(
        "S8c",
        &s8c,
        true,
        Want {
            volume: 160.0 * PI * PI,
            area: 160.0 * PI * PI,
            center: [0.0; 3],
            bounds: ring_box,
            counts: Some([1, 2, 1]),
        },
    );
    // S8 with an annulus r 2 and r 1: the tube FreeCAD 1.1.3 fills (§2, §4), each loop placed
    // where it lies: 120π² by Pappus, its walls 4π · 40π and 2π · 40π.
    let annulus = face(
        SketchPlane::Xy,
        vec![circle([20.0, 0.0], 2.0)],
        vec![reversed(vec![circle([20.0, 0.0], 1.0)])],
    );
    let tube = swept(&annulus, &ring(), Follow, 0.0);
    assert_swept(
        "S8 annulus",
        &tube,
        true,
        Want {
            volume: 120.0 * PI * PI,
            area: 240.0 * PI * PI,
            center: [0.0; 3],
            bounds: ring_box,
            counts: None,
        },
    );
    // S8b: a disc round the rounded rectangle, its crossing on the path's third curve: placed
    // at 20 + 5π + 10, the true abscissa (a fresh law unmeasured says 65.707963); 4π(80 +
    // 20π); 8/16/8.
    let s8b = path(SketchPlane::Xz, rounded());
    let at = 30.0 + 5.0 * PI;
    let built = swept(&disc(20.0, 0.0, 2.0), &s8b, Follow, at);
    let square_box = [[-22.0, -2.0, -22.0], [22.0, 2.0, 22.0]];
    assert_swept(
        "S8b",
        &built,
        true,
        Want {
            volume: 4.0 * PI * (80.0 + 20.0 * PI),
            area: 4.0 * PI * (80.0 + 20.0 * PI),
            center: [0.0; 3],
            bounds: square_box,
            counts: Some([8, 16, 8]),
        },
    );
    // The same chain started at (10, 0, 20), its third curve the left side: the disc at
    // (−20, 0, 0) is placed there, 20 + 5π + 10 along.
    let mut turned = rounded();
    turned.rotate_left(4);
    let built = swept(
        &disc(-20.0, 0.0, 2.0),
        &path(SketchPlane::Xz, turned),
        Follow,
        at,
    );
    assert_swept(
        "S8b from the top",
        &built,
        true,
        Want {
            volume: 4.0 * PI * (80.0 + 20.0 * PI),
            area: 4.0 * PI * (80.0 + 20.0 * PI),
            center: [0.0; 3],
            bounds: square_box,
            counts: Some([8, 16, 8]),
        },
    );
}

/// That the sweep is refused, before anything is swept, as `loop` placed `abscissa` along
/// the path by OCCT, not `expected`.
fn assert_misplaced(what: &str, refused: Refusal, want_loop: u32, abscissa: f64, expected: f64) {
    match refused {
        Refusal::LoopMisplaced {
            profile_loop,
            abscissa: got,
            expected: sent,
        } => {
            assert_eq!(profile_loop, want_loop, "{what}: the loop");
            assert!(
                (got - abscissa).abs() <= PLACED,
                "{what}: OCCT's abscissa {got}, want {abscissa}"
            );
            assert_eq!(sent, expected, "{what}: the core's");
        }
        other => panic!("{what}: {other:?}"),
    }
}

#[test]
fn a_loop_placed_elsewhere_than_the_core_says_is_refused_naming_it() {
    // S8 told 1 along, and S8c told 0: OCCT places them at 0 and 20π.
    assert_misplaced(
        "S8 at 1",
        refusal(&disc(20.0, 0.0, 2.0), &ring(), Follow, 1.0),
        0,
        0.0,
        1.0,
    );
    assert_misplaced(
        "S8c at 0",
        refusal(&disc(-20.0, 0.0, 2.0), &ring(), Follow, 0.0),
        0,
        20.0 * PI,
        0.0,
    );
    // Round a closed path either way: S8 told the ring's whole length is placed.
    assert!(sweep_along(&disc(20.0, 0.0, 2.0), &ring(), Follow, 40.0 * PI).is_ok());
    // A hole nearer the path's other crossing than the one inside the outer loop: a thin
    // rectangle from x −10 to 25 round the ring's crossing at (20, 0, 0), its hole a circle
    // r 1 at (−5, 0), 15 from the crossing at (−20, 0, 0) and 25 from this one. OCCT places
    // each loop at the crossing nearest its centre: the outer loop's (7.5, 0) at 0, the
    // hole at 20π.
    let holed = face(
        SketchPlane::Xy,
        rectangle(-10.0, -3.0, 35.0, 6.0),
        vec![reversed(vec![circle([-5.0, 0.0], 1.0)])],
    );
    assert_misplaced(
        "the hole",
        refusal(&holed, &ring(), Follow, 0.0),
        1,
        20.0 * PI,
        0.0,
    );
    // A stadium crossing a thin 40 × 2 rectangle inside at (18, 0, 0) and outside at
    // (0, 3, 0), nearer its centre: on the vertical plane through the two, its sides square
    // to the XY plane through each, its caps arcs. From its start at the outside side's
    // foot, the outside crossing is 5 along, the inside one 5 + 5 + πL/2 + 5.
    let across = [-18.0, 3.0, 0.0];
    let l = (18.0f64 * 18.0 + 9.0).sqrt();
    let frame = FaceFrame {
        origin: [18.0, 0.0, 0.0],
        x: across.map(|c| c / l),
        y: [0.0, 0.0, 1.0],
    };
    let stadium = path(
        SketchPlane::Face(frame),
        vec![
            line([l, -5.0], [l, 5.0]),
            arc([l / 2.0, 5.0], l / 2.0, 0.0, PI, [l, 5.0], [0.0, 5.0]),
            line([0.0, 5.0], [0.0, -5.0]),
            arc(
                [l / 2.0, -5.0],
                l / 2.0,
                PI,
                2.0 * PI,
                [0.0, -5.0],
                [l, -5.0],
            ),
        ],
    );
    let thin = face(
        SketchPlane::Xy,
        rectangle(-20.0, -1.0, 40.0, 2.0),
        Vec::new(),
    );
    let inside = 15.0 + PI * l / 2.0;
    assert_misplaced(
        "the stadium",
        refusal(&thin, &stadium, Follow, inside),
        0,
        5.0,
        inside,
    );
}

/// The 40 × 40 rounded rectangle on XZ clockwise from `(−10, 0, 20)`: its top, then the
/// corner about `(10, 0, 10)` to the joint at `(20, 0, 10)`, 20 + 5π along, then down its
/// right side.
pub(super) fn clockwise() -> SweepPath {
    path(
        SketchPlane::Xz,
        vec![
            line([-10.0, 20.0], [10.0, 20.0]),
            arc(
                [10.0, 10.0],
                10.0,
                FRAC_PI_2,
                0.0,
                [10.0, 20.0],
                [20.0, 10.0],
            ),
            line([20.0, 10.0], [20.0, -10.0]),
            arc(
                [10.0, -10.0],
                10.0,
                0.0,
                -FRAC_PI_2,
                [20.0, -10.0],
                [10.0, -20.0],
            ),
            line([10.0, -20.0], [-10.0, -20.0]),
            arc(
                [-10.0, -10.0],
                10.0,
                -FRAC_PI_2,
                -PI,
                [-10.0, -20.0],
                [-20.0, -10.0],
            ),
            line([-20.0, -10.0], [-20.0, 10.0]),
            arc(
                [-10.0, 10.0],
                10.0,
                -PI,
                -1.5 * PI,
                [-20.0, 10.0],
                [-10.0, 20.0],
            ),
        ],
    )
}

#[test]
fn a_joint_within_occts_tolerance_of_the_plane_is_taken_only_where_no_farther_than_the_crossing() {
    // The joint's snap (§7): OCCT weighs a curve's end within 1e-5 of the profile's plane,
    // and takes the crossing only where it's strictly nearer the loop's centre. A circle r 2
    // on a plane near the joint at (20, 0, 10), 20 + 5π along: on one side of it the path
    // crosses on the right side, after the joint; on the other, on the corner's arc, before
    // it.
    let joint = 20.0 + 5.0 * PI;
    let around = |origin: [f64; 3], x: [f64; 3], center: f64| {
        let frame = FaceFrame {
            origin,
            x,
            y: [0.0, 1.0, 0.0],
        };
        face(
            SketchPlane::Face(frame),
            vec![circle([center, 0.0], 2.0)],
            Vec::new(),
        )
    };
    let level = [1.0, 0.0, 0.0];
    // Square to the path, centred on its crossing: 5e-6 after the joint, on the right side,
    // at the crossing; 5e-6 before it, on the arc, at the crossing (its arc length 5e-6 to
    // 1e-18).
    let after = around([20.0, 0.0, 10.0 - 5e-6], level, 0.0);
    let before_joint = around([20.0 - 1.25e-12, 0.0, 10.0 + 5e-6], level, 0.0);
    // Turned 30° about y, a distance d from the joint (d < 0 on the arc's side): the
    // crossing |d| / cos 30° along the path from the joint, on the side of the plane's x
    // (cos 30°, 0, −sin 30°) from the joint's foot after the joint and against it before;
    // the frame's origin the foot.
    let (sin, cos) = (0.5, 0.75f64.sqrt());
    let x = [cos, 0.0, -sin];
    let n = [sin, 0.0, cos];
    let foot = |d: f64| [20.0 - d * n[0], 0.0, 10.0 - d * n[2]];
    let past = |d: f64| joint + d / cos;
    let before = |d: f64| joint - d / cos;
    let cases: Vec<(&str, Shape, f64)> = vec![
        ("square, after", after, joint + 5e-6),
        ("square, before", before_joint, joint - 5e-6),
        (
            "turned 5e-6 after, past the foot",
            around(foot(5e-6), x, -1.0),
            joint,
        ),
        (
            "turned 5e-6 after, the crossing's side",
            around(foot(5e-6), x, 1.0),
            past(5e-6),
        ),
        (
            "turned 5e-6 before, past the foot",
            around(foot(-5e-6), x, 1.0),
            joint,
        ),
        (
            "turned 5e-6 before, the crossing's side",
            around(foot(-5e-6), x, -1.0),
            before(5e-6),
        ),
        ("turned 9.9e-6 after", around(foot(9.9e-6), x, -1.0), joint),
        (
            "turned 0.999e-5 after",
            around(foot(0.999e-5), x, -1.0),
            joint,
        ),
        (
            "turned 1.001e-5 after",
            around(foot(1.001e-5), x, -1.0),
            past(1.001e-5),
        ),
        (
            "turned 1.2e-5 after",
            around(foot(1.2e-5), x, -1.0),
            past(1.2e-5),
        ),
    ];
    // OCCT's own, as the port and tests reviews probed them (§8).
    for (what, value) in [
        ("square, after", 35.707968268),
        ("square, before", 35.707958268),
        ("turned 5e-6 after, the crossing's side", 35.707969041),
        ("turned 5e-6 before, the crossing's side", 35.707957494),
        ("turned 1.001e-5 after", 35.707974827),
        ("turned 1.2e-5 after", 35.707977124),
    ] {
        let (_, _, hand) = cases.iter().find(|c| c.0 == what).unwrap();
        assert!(
            (hand - value).abs() < 1e-9,
            "{what}: {hand} by hand, {value} probed"
        );
    }
    for (what, profile, at) in &cases {
        let built = sweep_along(profile, &clockwise(), Follow, *at)
            .unwrap_or_else(|e| panic!("{what}: {:?}", e.refusal()));
        assert!(summarize(&built.shape).unwrap().valid, "{what}");
        // Placed anywhere else, by more than the tolerance, it's refused with OCCT's place.
        let wrong = if (at - joint).abs() < 1e-12 {
            joint + 2e-6
        } else {
            joint
        };
        assert_misplaced(
            what,
            refusal(profile, &clockwise(), Follow, wrong),
            0,
            *at,
            wrong,
        );
    }
}

#[test]
fn what_occt_cant_sweep_is_refused_as_data() {
    // S12c: a square 10 from x 1 to 11 along the quarter arc r 5 about (5, 0, 0), reaching 6
    // past its axis: OCCT's solid is invalid.
    let s12c = refusal(
        &face(
            SketchPlane::Xy,
            rectangle(1.0, -5.0, 10.0, 10.0),
            Vec::new(),
        ),
        &quarter(5.0),
        Follow,
        0.0,
    );
    assert_eq!(
        s12c,
        Refusal::ResultInvalid {
            operation: Operation::Sweep,
            edges: Vec::new(),
        }
    );
    // A rectangle whose edge lies on the arc's axis: x from −1 to 3 along the quarter arc r 3
    // about (3, 0, 0): OCCT can't sweep it.
    let Err(on_axis) = sweep_along(
        &face(SketchPlane::Xy, rectangle(-1.0, -2.0, 4.0, 4.0), Vec::new()),
        &quarter(3.0),
        Follow,
        0.0,
    ) else {
        panic!("the edge on the axis was swept");
    };
    assert_eq!(
        on_axis.kind(),
        KernelErrorKind::Failed,
        "{:?}",
        on_axis.refusal()
    );
    assert_eq!(
        *on_axis.refusal(),
        Refusal::SweepNotDone {
            profile_loop: 0,
            status: PipeStatus::NotDone,
        }
    );
    // A disc r 2 swept fixed along an arc r 10 on XZ about (10, 0, 0) from the origin up and
    // over, past three quarters of a turn, to (4, 0, −8): the path comes back down through
    // the profile's plane, and OCCT builds a solid valid to its check whose volume is
    // negative (−100.53, the tests review's probe): inside out, refused.
    let over = path(
        SketchPlane::Xz,
        vec![arc(
            [10.0, 0.0],
            10.0,
            PI,
            -PI + libm::atan2(8.0, 6.0),
            [0.0, 0.0],
            [4.0, -8.0],
        )],
    );
    assert_eq!(
        refusal(&disc(0.0, 0.0, 2.0), &over, Fixed, 0.0),
        Refusal::ResultInvalid {
            operation: Operation::Sweep,
            edges: Vec::new(),
        }
    );
    // S8 swept fixed: the disc carried round and back has no volume.
    assert_eq!(
        refusal(&disc(20.0, 0.0, 2.0), &ring(), Fixed, 0.0),
        Refusal::ResultInvalid {
            operation: Operation::Sweep,
            edges: Vec::new(),
        }
    );
    // Faces that aren't one face.
    let two = make_faces(&FaceRegions {
        plane: SketchPlane::Xy,
        regions: vec![
            Region {
                outer: vec![circle([0.0, 0.0], 1.0)],
                holes: Vec::new(),
            },
            Region {
                outer: vec![circle([5.0, 0.0], 1.0)],
                holes: Vec::new(),
            },
        ],
    })
    .unwrap()
    .shape;
    match refusal(&two, &up(0.0, 1.0), Follow, 0.0) {
        Refusal::InvalidParameter { parameter, .. } => assert_eq!(parameter, "faces"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn two_of_occts_wrong_results_are_built_as_it_builds_them() {
    // S12: a circle r 5 along the quarter arc r 3, reaching past its axis: OCCT's solid is
    // valid and crosses itself (+370.110165, by Pappus 37.5π² were it not to); the core's
    // to refuse first (M6.S3).
    let s12 = swept(&disc(0.0, 0.0, 5.0), &quarter(3.0), Follow, 0.0);
    let s = summarize(&s12.shape).unwrap();
    assert!(s.valid);
    assert_close("S12", s.volume, 370.110165, 1e-8);
    // S23: a line 20, an arc r 10 through 270°, a line 9 ending 1 from the first: the path
    // comes back past its start, and the overlap is counted twice, 4π(29 + 15π).
    let s23 = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 20.0]),
            arc(
                [10.0, 20.0],
                10.0,
                PI,
                -FRAC_PI_2,
                [0.0, 20.0],
                [10.0, 10.0],
            ),
            line([10.0, 10.0], [1.0, 10.0]),
        ],
    );
    let built = swept(&disc(0.0, 0.0, 2.0), &s23, Follow, 0.0);
    let s = summarize(&built.shape).unwrap();
    assert!(s.valid);
    assert_close("S23", s.volume, 4.0 * PI * (29.0 + 15.0 * PI), PRECISE);
}

/// The profile's point `(x, y)` on XY carried to the path at `along` of the line (0, 0, 0)
/// to (0, 0, 10), the quarter arc r 10 about (10, 0, 10) to (10, 0, 20), and the line to
/// (20, 0, 20): up the first, turned about y with the arc (z toward x), and along the last.
fn carried(x: f64, y: f64, along: f64) -> [f64; 3] {
    let arc_length = 5.0 * PI;
    if along <= 10.0 {
        return [x, y, along];
    }
    if along <= 10.0 + arc_length {
        let t = (along - 10.0) / 10.0;
        let (sin, cos) = (libm::sin(t), libm::cos(t));
        // The path's point, and the offset turned by t about y: x ↦ (x cos t, −x sin t).
        return [10.0 - 10.0 * cos + x * cos, y, 10.0 + 10.0 * sin - x * sin];
    }
    let s = along - 10.0 - arc_length;
    [10.0 + s, y, 20.0 - x]
}

#[test]
fn a_squares_history_along_a_line_an_arc_and_a_line_is_each_element_where_it_must_be() {
    // A 2 × 2 square about the origin: E = V = 4, C = 3, J = 2. Each element reported is
    // found where the hand carries its sources: a wall face through its edge's middle at its
    // curve's middle, a rail through its vertex there, a section edge through its edge's
    // middle at its joint, a vertex at its vertex there, and the start and end rims at the
    // path's ends. Each reported once with its sources, by the sweep's rule.
    let square = face(SketchPlane::Xy, rectangle(-1.0, -1.0, 2.0, 2.0), Vec::new());
    let lal = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 10.0]),
            arc([10.0, 10.0], 10.0, PI, FRAC_PI_2, [0.0, 10.0], [10.0, 20.0]),
            line([10.0, 20.0], [20.0, 20.0]),
        ],
    );
    let built = swept(&square, &lal, Follow, 0.0);
    assert_eq!(
        [
            built.history.result.faces,
            built.history.result.edges,
            built.history.result.vertices
        ],
        [14, 28, 16]
    );
    // OCCT's history as the worker reports it, paired as the core pairs it.
    let history = built.history.checked_path_sweep(false).unwrap();
    let length = 20.0 + 5.0 * PI;
    let curve_middle = [5.0, 10.0 + 2.5 * PI, 15.0 + 5.0 * PI];
    let points = [0.0, 10.0, 10.0 + 5.0 * PI, length];
    // The square's edges and corners in make_faces's order: edge i from corner i to i + 1.
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let middle = |i: usize| {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
    };
    let on = |element: ElementRef, at: [f64; 3], what: &str| {
        let d = point_distance(&built.shape, element, at).unwrap().distance;
        assert!(d <= NEAR, "{what}: {element:?} is {d} from {at:?}");
    };
    let profile = &history.inputs[0];
    let spine = &history.inputs[1];
    for (i, fate) in profile.edges.iter().enumerate() {
        let [mx, my] = middle(i);
        // Its start edge (modified), its walls by curve, its section edges by joint, its
        // end edge.
        assert_eq!(fate.modified.len(), 1);
        on(
            fate.modified[0].element,
            carried(mx, my, 0.0),
            "a start edge",
        );
        for r in &fate.generated {
            let element = r.element;
            match element.kind {
                ElementKind::Face => {
                    let c = r.position as usize;
                    on(element, carried(mx, my, curve_middle[c - 1]), "a wall");
                    // The curve reports it too, at the edge's number.
                    let by_curve = &spine.edges[c - 1].generated;
                    assert!(
                        by_curve
                            .iter()
                            .any(|q| q.element == element && q.position as usize == i + 1),
                        "wall {element:?} of edge {} not reported by curve {c}",
                        i + 1
                    );
                }
                ElementKind::Edge => {
                    // A joint's at its number along the path; the end edge at 1.
                    let k = r.position as usize;
                    let joint_here =
                        point_distance(&built.shape, element, carried(mx, my, points[k]))
                            .unwrap()
                            .distance
                            <= NEAR;
                    let end_here = point_distance(&built.shape, element, carried(mx, my, length))
                        .unwrap()
                        .distance
                        <= NEAR;
                    assert!(joint_here || (k == 1 && end_here), "a section edge {r:?}");
                    if joint_here && !(k == 1 && end_here) {
                        assert!(
                            spine.vertices[k]
                                .generated
                                .iter()
                                .any(|q| q.element == element && q.position as usize == i + 1),
                            "section {element:?} not reported by point {}",
                            k + 1
                        );
                    }
                }
                other => panic!("edge {} generated a {other:?}", i + 1),
            }
        }
        assert_eq!(fate.generated.len(), 3 + 2 + 1);
    }
    for (j, fate) in profile.vertices.iter().enumerate() {
        let [vx, vy] = corners[j];
        assert_eq!(fate.modified.len(), 1);
        on(
            fate.modified[0].element,
            carried(vx, vy, 0.0),
            "a start vertex",
        );
        for r in &fate.generated {
            match r.element.kind {
                ElementKind::Edge => {
                    let c = r.position as usize;
                    on(r.element, carried(vx, vy, curve_middle[c - 1]), "a rail");
                    assert!(
                        spine.edges[c - 1]
                            .generated
                            .iter()
                            .any(|q| q.element == r.element && q.position as usize == j + 1),
                        "rail {r:?} not reported by curve {c}"
                    );
                }
                ElementKind::Vertex => {
                    let k = r.position as usize;
                    let d = |at: f64| {
                        point_distance(&built.shape, r.element, carried(vx, vy, at))
                            .unwrap()
                            .distance
                    };
                    assert!(
                        d(points[k]) <= NEAR || (k == 1 && d(length) <= NEAR),
                        "{r:?}"
                    );
                }
                other => panic!("vertex {} generated a {other:?}", j + 1),
            }
        }
        assert_eq!(fate.generated.len(), 3 + 2 + 1);
    }
    // The face: its start and end rims, and its solid.
    let face_fate = &profile.faces[0];
    on(
        face_fate.modified[0].element,
        carried(0.0, 0.0, 0.0),
        "the start",
    );
    let end = face_fate
        .generated
        .iter()
        .find(|r| r.element.kind == ElementKind::Face)
        .unwrap();
    on(end.element, carried(0.0, 0.0, length), "the end");
    // The path's ends report nothing.
    assert!(spine.vertices[0].generated.is_empty());
    assert!(spine.vertices[3].generated.is_empty());
}

fn request(faces: &silico_core::kernel::ShapeData) -> KernelRequest<BuiltData> {
    KernelRequest::sweep_along(faces, &quarter(20.0), Follow, 0.0).unwrap()
}

#[test]
fn through_the_worker_a_refusal_is_data_and_the_bytes_are_the_same_everywhere() {
    let mut k = kernel();
    let disc2 = k
        .make_faces(&FaceRegions {
            plane: SketchPlane::Xy,
            regions: vec![Region {
                outer: vec![circle([0.0, 0.0], 2.0)],
                holes: Vec::new(),
            }],
        })
        .unwrap()
        .shape;
    let first = k.run(request(&disc2)).unwrap();
    let again = k.run(request(&disc2)).unwrap();
    let mut other = kernel();
    let elsewhere = other.run(request(&disc2)).unwrap();
    let pool = KernelPool::start_workers(std::path::Path::new(WORKER), 1).unwrap();
    let pooled = match pool
        .submit(Generation(0), request(&disc2))
        .wait_timeout(Duration::from_secs(60))
    {
        Ok(Outcome::Done(result)) => result.unwrap(),
        Ok(Outcome::Superseded) => panic!("superseded"),
        Err(_) => panic!("no outcome within a minute"),
    };
    for (what, made) in [
        ("again", &again),
        ("on another worker", &elsewhere),
        ("in the pool", &pooled),
    ] {
        assert_eq!(made.shape, first.shape, "{what}: the B-rep");
        assert_eq!(made.history, first.history, "{what}: the history");
    }
    assert_close(
        "volume",
        k.summarize(&first.shape).unwrap().volume,
        40.0 * PI * PI,
        PRECISE,
    );
    // A loop OCCT places elsewhere, refused by the worker as data: the core's error names
    // the loop and says where OCCT would put it.
    let error = k
        .sweep_along(&disc2, &quarter(20.0), Follow, 3.0)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("path"));
    assert!(
        error.message().contains("the profile's outer loop"),
        "{}",
        error.message()
    );
    // Values the core can judge are refused before sending.
    let sent = k.requests_sent();
    for placement in [-1.0, f64::NAN, f64::INFINITY] {
        let Err(error) = KernelRequest::sweep_along(&disc2, &quarter(20.0), Follow, placement)
        else {
            panic!("{placement:?} was sent");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some("placement"));
    }
    let Err(error) =
        KernelRequest::sweep_along(&disc2, &path(SketchPlane::Xz, vec![]), Follow, 0.0)
    else {
        panic!("no curve was sent");
    };
    assert_eq!(error.parameter(), Some("path"));
    assert_eq!(k.requests_sent(), sent);
    // The worker is still there.
    assert!(k.sweep_along(&disc2, &quarter(20.0), Follow, 0.0).is_ok());
}

#[test]
fn a_closed_path_and_a_fixed_sweep_go_through_the_core() {
    // Through the core's request and reader, not the library alone: a closed path's history
    // read by the closed path's rule, and `fixed` sent as fixed (the tests review's probe:
    // either dropped passes every other test).
    let mut k = kernel();
    let mut faces = |outer: Vec<Curve>| {
        k.make_faces(&FaceRegions {
            plane: SketchPlane::Xy,
            regions: vec![Region {
                outer,
                holes: Vec::new(),
            }],
        })
        .unwrap()
        .shape
    };
    let disc = faces(vec![circle([20.0, 0.0], 2.0)]);
    let square = faces(rectangle(3.0, -2.0, 4.0, 4.0));
    // S8: the disc r 2 round the ring r 20, 2π · 20 · 4π = 160π².
    let s8 = k
        .sweep_along(&disc, &ring(), Follow, 0.0)
        .unwrap_or_else(|e| panic!("S8 through the core: {} ({:?})", e.message(), e.cause()));
    assert_close(
        "S8 through the core",
        k.summarize(&s8.shape).unwrap().volume,
        160.0 * PI * PI,
        PRECISE,
    );
    // S13 fixed: 320, where following the arc gives 120π.
    let fixed = k
        .sweep_along(&square, &quarter(20.0), Fixed, 0.0)
        .unwrap_or_else(|e| panic!("S13 fixed through the core: {}", e.message()));
    assert_close(
        "S13 fixed through the core",
        k.summarize(&fixed.shape).unwrap().volume,
        320.0,
        PRECISE,
    );
}

#[test]
fn a_vertex_on_an_arcs_axis_stays_where_it_is_and_is_reported_once() {
    // A disc r 3 at the origin: its one vertex, (3, 0, 0), is on the axis of a quarter arc
    // r 3 about (3, 0, 0) (its rail there a point). Along a line 5 up, then such an arc: the
    // vertex rises to its joint and stays, so the result has 2 vertices, not 3; along the arc
    // first, then a line 10: it stays at its start through the joint. By Pappus, 9π · 5 +
    // 9π · 3 · π/2, and 13.5π² + 9π · 10.
    let disc3 = disc(0.0, 0.0, 3.0);
    let line_arc = path(
        SketchPlane::Xz,
        vec![
            line([0.0, 0.0], [0.0, 5.0]),
            arc([3.0, 5.0], 3.0, PI, FRAC_PI_2, [0.0, 5.0], [3.0, 8.0]),
        ],
    );
    let arc_line = path(
        SketchPlane::Xz,
        vec![
            arc([3.0, 0.0], 3.0, PI, FRAC_PI_2, [0.0, 0.0], [3.0, 3.0]),
            line([3.0, 3.0], [13.0, 3.0]),
        ],
    );
    for (what, along, volume) in [
        ("line, arc", &line_arc, 45.0 * PI + 13.5 * PI * PI),
        ("arc, line", &arc_line, 13.5 * PI * PI + 90.0 * PI),
    ] {
        let built = swept(&disc3, along, Follow, 0.0);
        let s = summarize(&built.shape).unwrap();
        assert!(s.valid, "{what}");
        assert_close(&format!("{what}: volume"), s.volume, volume, PRECISE);
        assert_eq!(s.vertices, 2, "{what}: the vertices");
        // OCCT's history, paired as the core pairs it: the vertex once, where it's first.
        let paired = built
            .history
            .checked_path_sweep(false)
            .unwrap_or_else(|fault| panic!("{what}: {fault}"));
        // The profile's vertex reports its start and one other vertex, never one twice.
        let vertex = &paired.inputs[0].vertices[0];
        let others: Vec<_> = vertex
            .generated
            .iter()
            .filter(|r| r.element.kind == ElementKind::Vertex)
            .collect();
        assert_eq!(others.len(), 1, "{what}: {vertex:?}");
        assert_ne!(others[0].element, vertex.modified[0].element, "{what}");
        // The rule bites: the vertex reported again where its rail is a point, or the rail
        // made a curve, is a fault.
        let mut twice = paired.clone();
        let start = twice.inputs[0].vertices[0].modified[0];
        let joint_or_end = ElementRef {
            kind: ElementKind::Vertex,
            index: start.element.index,
        };
        twice.inputs[0].vertices[0]
            .generated
            .push(silico_kernel::Reported {
                element: joint_or_end,
                position: 2,
            });
        assert!(
            twice.path_sweep_fault(false).is_some(),
            "{what}: reported twice"
        );
        let mut curved = paired.clone();
        for ends in &mut curved.topology.edge_vertices {
            if ends.len() == 1 {
                ends.push(ends[0] % 2 + 1);
            }
        }
        assert!(
            curved.path_sweep_fault(false).is_some(),
            "{what}: a rail made a curve"
        );
    }
}

// --- The kernel's caps (docs/ports/sweep.md, section 7, *The kernel's caps*) ---------------

/// The regular `n`-gon of circumradius `r` about the origin, its first corner on +x.
fn polygon(n: usize, r: f64) -> Vec<Curve> {
    let at = |k: usize| {
        let a = 2.0 * PI * (k % n) as f64 / n as f64;
        [r * libm::cos(a), r * libm::sin(a)]
    };
    (0..n).map(|k| line(at(k), at(k + 1))).collect()
}

/// `m` collinear lines of 1 mm on XZ up from the origin.
fn lines_up(m: usize) -> SweepPath {
    path(
        SketchPlane::Xz,
        (0..m)
            .map(|i| line([0.0, i as f64], [0.0, (i + 1) as f64]))
            .collect(),
    )
}

/// `m` quarter arcs of radius 20 on XZ from the origin, turning one way then the other: the
/// first about (20, 0, 0) to (20, 0, 20), the second about (20, 0, 40) to (40, 0, 40), and so
/// on, each pair 40 along x and z, smooth at every joint, rising at its start and its end.
fn s_chain(m: usize) -> SweepPath {
    let r = 20.0;
    let curves = (0..m)
        .map(|i| {
            let o = (i / 2) as f64 * 2.0 * r;
            if i % 2 == 0 {
                arc([o + r, o], r, PI, FRAC_PI_2, [o, o], [o + r, o + r])
            } else {
                arc(
                    [o + r, o + 2.0 * r],
                    r,
                    -FRAC_PI_2,
                    0.0,
                    [o + r, o + r],
                    [o + 2.0 * r, o + 2.0 * r],
                )
            }
        })
        .collect();
    path(SketchPlane::Xz, curves)
}

#[test]
fn the_slowest_sweep_the_caps_take_builds_and_measures_through_a_worker_within_its_minute() {
    // The slowest sweep the caps take, as measured on the CI VM (section 7, *The kernel's
    // caps*: 15 s there, most of it the measure of its tori): the 80 × 80 square from
    // (160, −40) with 496 holes r 0.4 (16 columns at x 162 to 192, 31 rows at y −30 to 30),
    // 500 edges, along two eighth-turn arcs r 300 about (500, 0, 0), 1000 side faces, swept
    // and measured through a worker within its minute, as a rebuild asks it (held to a wall
    // clock, so tests/mutants.sh leaves it out; the caps' refusals are the next test's).
    // By hand (Pappus, about the arcs' axis, y through (500, 0, 0), a quarter turn in all):
    // the volume is π/2 times the profile's first moment of distance ρ = 500 − x from the
    // axis, its walls' area π/2 times its loops' first moment of length, with the ends' two
    // faces; its centre from the second moment (`arc_centroid`), y 0 by symmetry; its box
    // from x 160 (the left side at the start, ρ 340) to 500 (the end, square to x), z to
    // 340; 4 + 496 vertices, each a rail along each arc and at each of 3 points.
    let (a, holes_at) = (0.4, |i: usize, j: usize| {
        [162.0 + 2.0 * i as f64, 2.0 * j as f64 - 30.0]
    });
    let holes: Vec<Vec<Curve>> = (0..16)
        .flat_map(|i| (0..31).map(move |j| (i, j)))
        .map(|(i, j)| vec![circle(holes_at(i, j), a)])
        .collect();
    assert_eq!(holes.len(), 496);
    let hole_area = PI * a * a;
    // ρ's first and second moments: the square's, ∫∫ (500 − x) and (500 − x)², less each
    // hole's, πa²·d and πa²(d² + a²/4) at its centre's distance d.
    let distances: Vec<f64> = (0..16)
        .flat_map(|i| (0..31).map(move |j| 500.0 - holes_at(i, j)[0]))
        .collect();
    let moment1 = 6400.0 * 300.0 - distances.iter().map(|d| hole_area * d).sum::<f64>();
    let moment2 = 80.0 * (340.0 * 340.0 * 340.0 - 260.0 * 260.0 * 260.0) / 3.0
        - distances
            .iter()
            .map(|d| hole_area * (d * d + a * a / 4.0))
            .sum::<f64>();
    // The loops' first moments of length: the square's sides (x 160, x 240, and two along
    // x from 160 to 240, about 300), and each hole's circle, 2πa · d.
    let walls = 80.0 * 340.0
        + 80.0 * 260.0
        + 2.0 * 80.0 * 300.0
        + distances.iter().map(|d| 2.0 * PI * a * d).sum::<f64>();
    let ends = 2.0 * (6400.0 - 496.0 * hole_area);
    let r = 300.0;
    let eighth = [
        200.0 + r * (1.0 - libm::cos(PI / 4.0)),
        r * libm::sin(PI / 4.0),
    ];
    let along = path(
        SketchPlane::Xz,
        vec![
            arc([500.0, 0.0], r, PI, 3.0 * PI / 4.0, [200.0, 0.0], eighth),
            arc(
                [500.0, 0.0],
                r,
                3.0 * PI / 4.0,
                FRAC_PI_2,
                eighth,
                [500.0, 300.0],
            ),
        ],
    );
    let mut k = kernel();
    let faces = k
        .make_faces(&FaceRegions {
            plane: SketchPlane::Xy,
            regions: vec![Region {
                outer: rectangle(160.0, -40.0, 80.0, 80.0),
                holes: holes.into_iter().map(reversed).collect(),
            }],
        })
        .unwrap()
        .shape;
    let built = k
        .sweep_along(&faces, &along, Follow, 0.0)
        .unwrap_or_else(|e| panic!("{:?}: {}", e.code(), e.message()));
    let s = k
        .summarize(&built.shape)
        .unwrap_or_else(|e| panic!("{:?}: {}", e.code(), e.message()));
    assert!(s.valid);
    assert_eq!(
        [s.faces, s.edges, s.vertices],
        [500 * 2 + 2, 500 * 2 + 500 * 3, 500 * 3]
    );
    assert_close("volume", s.volume, FRAC_PI_2 * moment1, PRECISE);
    assert_close("area", s.area, FRAC_PI_2 * walls + ends, PRECISE);
    let centre = arc_centroid([500.0, 0.0], PI, FRAC_PI_2, moment1, moment2);
    for k in 0..3 {
        assert!(
            (s.center[k] - centre[k]).abs() <= PRECISE * 1e2,
            "centre {:?}, by hand {centre:?}",
            s.center
        );
    }
    let [low, high] = s.bounds.unwrap();
    for (got, want) in low
        .into_iter()
        .chain(high)
        .zip([160.0, -40.0, 0.0, 500.0, 40.0, 340.0])
    {
        assert!((got - want).abs() <= BOX_NEAR, "box {:?}", [low, high]);
    }
    if let Err(fault) = built.history.checked_path_sweep(false) {
        panic!("the history: {fault}");
    }
}

#[test]
fn one_more_profile_edge_path_curve_or_side_face_than_the_caps_is_refused_before_occt() {
    // Each refused before OCCT is asked, in the kernel's words: at the caps OCCT sweeps and
    // measures in seconds; past them it takes past the worker's minute or crashes the worker
    // (section 7, *The kernel's caps*). The milestone review's sweep, 250 lines along 250
    // collinear lines, crashed the worker after 33 s, on every rebuild.
    let invalid = |parameter: &str, message: &str| Refusal::InvalidParameter {
        parameter: parameter.to_owned(),
        message: message.to_owned(),
    };
    let polygon_face = |n: usize| face(SketchPlane::Xy, polygon(n, 5.0), Vec::new());
    assert_eq!(
        refusal(&polygon_face(250), &lines_up(250), Follow, 0.0),
        invalid("path", "a path may have at most 100 curves, got 250")
    );
    assert_eq!(
        refusal(&polygon_face(101), &s_chain(10), Follow, 0.0),
        invalid(
            "path",
            "the sweep's profile of 101 edges along a path of 10 curves makes 1010 side faces, and the kernel builds at most 1000: use a path of fewer curves or a simpler profile"
        )
    );
    assert_eq!(
        refusal(&polygon_face(500), &lines_up(3), Fixed, 0.0),
        invalid(
            "path",
            "the sweep's profile of 500 edges along a path of 3 curves makes 1500 side faces, and the kernel builds at most 1000: use a path of fewer curves or a simpler profile"
        )
    );
    let too_many_edges = invalid(
        "faces",
        "the sweep's profile has 501 edges, and the kernel sweeps at most 500: use a simpler profile",
    );
    assert_eq!(
        refusal(&polygon_face(501), &lines_up(1), Follow, 0.0),
        too_many_edges
    );
    // A profile's every loop counts: a square with a 497-gon hole is 501 edges.
    let holed = face(
        SketchPlane::Xy,
        rectangle(-10.0, -10.0, 20.0, 20.0),
        vec![reversed(polygon(497, 5.0))],
    );
    assert_eq!(refusal(&holed, &lines_up(1), Follow, 0.0), too_many_edges);
    // At the caps, a profile of 500 edges along 2 lines, and a disc along a path of 100
    // curves, are each taken (the slowest the caps take is the previous test's).
    let at_edges = swept(&polygon_face(500), &lines_up(2), Follow, 0.0);
    assert_eq!(summarize(&at_edges.shape).unwrap().faces, 1002);
    let at_curves = swept(&disc(0.0, 0.0, 2.0), &s_chain(100), Follow, 0.0);
    let s = summarize(&at_curves.shape).unwrap();
    assert!(s.valid);
    assert_close("volume", s.volume, 4.0 * PI * 100.0 * 10.0 * PI, PRECISE);
}

#[test]
fn through_the_worker_a_sweep_past_the_caps_is_refused_as_data_and_the_worker_lives() {
    let mut k = kernel();
    let faces = k
        .make_faces(&FaceRegions {
            plane: SketchPlane::Xy,
            regions: vec![Region {
                outer: polygon(250, 5.0),
                holes: Vec::new(),
            }],
        })
        .unwrap()
        .shape;
    let error = k
        .sweep_along(&faces, &lines_up(5), Follow, 0.0)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("path"));
    assert!(
        error.message().contains("makes 1250 side faces"),
        "{}",
        error.message()
    );
    // A path past its own cap the core's request refuses before sending.
    let sent = k.requests_sent();
    let Err(error) = KernelRequest::sweep_along(&faces, &lines_up(101), Follow, 0.0) else {
        panic!("a path of 101 curves was sent");
    };
    assert_eq!(error.parameter(), Some("path"));
    assert_eq!(k.requests_sent(), sent);
    let built = k.sweep_along(&faces, &lines_up(4), Follow, 0.0).unwrap();
    assert_eq!(k.summarize(&built.shape).unwrap().faces, 250 * 4 + 2);
}
