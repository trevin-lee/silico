//! Helix 2: the kernel's helix (docs/ports/helix.md, section 7.3), a profile's face swept
//! along FreeCAD 1.1.3's angle-0 helix about an axis in its plane. Section 7.8's values by
//! hand (Pappus's theorem for the volume, a screw motion's for the centre of mass), its
//! history checked element by element against the geometry, its refusals as data, and its
//! bytes the same on two workers and the pool.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::close;
use super::helix_profiles::{Z, disc, line, rectangle, xz};
use super::kernel::kernel;

use std::f64::consts::PI;
use std::path::Path;
use std::time::Duration;

use close::assert_close;
use silico_core::ErrorCode;
use silico_core::kernel::{KernelRequest, KernelWorker};
use silico_core::pool::{KernelPool, Outcome};
use silico_kernel::{
    Axis, BooleanOp, Built, Curve, ElementKind, ElementRef, FaceRegions, History, KernelErrorKind,
    Primitive, Refusal, Region, Shape, SketchPlane, boolean, describe_whole, helix, make,
    make_faces, summarize,
};
use silico_protocol::{
    DebugOp, EdgeDescription, Generation, Hand, MAX_HELIX_PROFILE_EDGES, MAX_HELIX_SIDES,
    MAX_HELIX_STEEPNESS, MAX_HELIX_TURNS, MIN_HELIX_PART, Misbehavior, Operation, helix_turns,
};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");
const TEST_WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-test-worker");

/// Pappus's volumes are held to this, relative, at scale 1 and above (section 7.8).
const VOLUME: f64 = 1e-5;

/// The half of the unit disc about (10, 0) away from the axis, counter-clockwise: an arc from
/// (10, −1) through (11, 0) to (10, 1), and the line back. A loop of two edges, each of its
/// vertices where the same two meet.
fn half_disc_loop() -> Vec<Curve> {
    vec![
        Curve::Arc {
            center: [10.0, 0.0],
            start: [10.0, -1.0],
            end: [10.0, 1.0],
            radius: 1.0,
            start_angle: -PI / 2.0,
            end_angle: PI / 2.0,
        },
        line([10.0, 1.0], [10.0, -1.0]),
    ]
}

/// `half_disc_loop` walked the other way, clockwise, as a hole runs.
fn half_disc_hole() -> Vec<Curve> {
    vec![
        line([10.0, -1.0], [10.0, 1.0]),
        Curve::Arc {
            center: [10.0, 0.0],
            start: [10.0, 1.0],
            end: [10.0, -1.0],
            radius: 1.0,
            start_angle: PI / 2.0,
            end_angle: -PI / 2.0,
        },
    ]
}

/// A regular polygon of `n` sides about `(x, 0)`, `r` to its corners, counter-clockwise.
fn polygon(n: u32, x: f64, r: f64) -> FaceRegions {
    let corner = |i: u32| {
        let a = 2.0 * PI * f64::from(i % n) / f64::from(n);
        [x + r * libm::cos(a), r * libm::sin(a)]
    };
    xz((0..n).map(|i| line(corner(i), corner(i + 1))).collect())
}

/// The spring's profile: a disc of radius 1, 10 from the axis.
fn spring() -> FaceRegions {
    disc(10.0, 0.0, 1.0)
}

/// The unit square 10 from the axis.
fn square() -> FaceRegions {
    rectangle(9.5, -0.5, 10.5, 0.5)
}

/// A helix and its faces, and its history paired as the core pairs the worker's raw form
/// (`History::checked_helix`), checked by the helix's rule.
struct Swept {
    faces: Built,
    built: Built,
    history: History,
}

fn sweep_about(
    regions: &FaceRegions,
    axis: Axis,
    pitch: f64,
    turns: (u32, f64),
    hand: Hand,
    reversed: bool,
) -> Swept {
    let faces = make_faces(regions).unwrap();
    let built = helix(&faces.shape, &axis, pitch, turns.0, turns.1, hand, reversed)
        .unwrap_or_else(|e| panic!("the helix wasn't built: {}", e.message()));
    let history = built
        .history
        .checked_helix(helix_turns(turns.0, turns.1))
        .unwrap_or_else(|fault| panic!("the helix's history, paired, breaks its rule: {fault}"));
    Swept {
        faces,
        built,
        history,
    }
}

fn sweep(regions: &FaceRegions, pitch: f64, turns: (u32, f64)) -> Swept {
    sweep_about(regions, Z, pitch, turns, Hand::Right, false)
}

fn diagonal([low, high]: [[f64; 3]; 2]) -> f64 {
    (0..3)
        .map(|k| (high[k] - low[k]) * (high[k] - low[k]))
        .sum::<f64>()
        .sqrt()
}

/// That `got` is `want` within 1e-5 of `scale` in each coordinate (section 7.8's bound for a
/// centre or a box, of the part's diagonal).
fn assert_near(what: &str, got: [f64; 3], want: [f64; 3], scale: f64) {
    for k in 0..3 {
        assert!(
            (got[k] - want[k]).abs() <= 1e-5 * scale,
            "{what}: {got:?}, by hand {want:?}, apart by more than 1e-5 of {scale}"
        );
    }
}

/// A helix's volume, centre, element counts, and validity, against the hand's.
fn assert_by_hand(
    what: &str,
    swept: &Swept,
    volume: f64,
    center: [f64; 3],
    counts: (u32, u32, u32),
) {
    let s = summarize(&swept.built.shape).unwrap();
    assert!(s.valid, "{what}: not valid");
    assert_eq!(swept.built.history.result.solids, 1, "{what}: solids");
    assert_close(what, s.volume, volume, VOLUME);
    let bounds = s.bounds.unwrap();
    assert_near(what, s.center, center, diagonal(bounds));
    assert_eq!((s.faces, s.edges, s.vertices), counts, "{what}: counts");
}

/// A helix of `turns` path edges of a profile of `e` edges and `v` vertices has these
/// faces, edges, and vertices.
fn counts(e: u32, v: u32, turns: u32) -> (u32, u32, u32) {
    (2 + e * turns, e * (turns + 1) + v * turns, v * (turns + 1))
}

/// Section 7.8's 2.5 turns' centre off the axis: r̄ for the volume (10.025, the disc's
/// second moment over its first, 10 + 1/40) times the mean of sin θ over 5π (2/(5π)).
const HALF_TURN_Y: f64 = 10.025 * 2.0 / (5.0 * PI);

#[test]
fn the_plans_spring_by_hand() {
    let s = sweep(&spring(), 5.0, (4, 0.0));
    // 80π², FreeCAD 789.568538846.
    assert_by_hand(
        "spring",
        &s,
        80.0 * PI * PI,
        [0.0, 0.0, 10.0],
        counts(1, 1, 4),
    );
    let summary = summarize(&s.built.shape).unwrap();
    let [low, high] = summary.bounds.unwrap();
    let scale = diagonal([low, high]);
    assert_near("spring's box low", low, [-11.0, -11.0, -1.0], scale);
    assert_near("spring's box high", high, [11.0, 11.0, 21.0], scale);
    assert_eq!(s.history.helix_fault(4), None);
}

#[test]
fn turns_hands_and_directions_by_hand() {
    // 2.5 turns, its centre off the axis by its absolute sense: right-handed, the half turn
    // past the last whole one sweeps from +x through +y.
    let right = sweep(&spring(), 5.0, (2, 0.5));
    assert_by_hand(
        "2.5 turns",
        &right,
        50.0 * PI * PI,
        [0.0, HALF_TURN_Y, 6.25],
        counts(1, 1, 3),
    );
    assert_close("the hand's y", HALF_TURN_Y, 1.276423, 1e-6);
    let left = sweep_about(&spring(), Z, 5.0, (2, 0.5), Hand::Left, false);
    assert_by_hand(
        "2.5 turns, left-handed",
        &left,
        50.0 * PI * PI,
        [0.0, -HALF_TURN_Y, 6.25],
        counts(1, 1, 3),
    );
    // Reversed, the helix runs down the axis, its hand kept: right-handed about −z.
    let down = sweep_about(&spring(), Z, 5.0, (2, 0.5), Hand::Right, true);
    assert_by_hand(
        "2.5 turns, reversed",
        &down,
        50.0 * PI * PI,
        [0.0, -HALF_TURN_Y, -6.25],
        counts(1, 1, 3),
    );
    let both = sweep_about(&spring(), Z, 5.0, (2, 0.5), Hand::Left, true);
    assert_by_hand(
        "2.5 turns, left-handed and reversed",
        &both,
        50.0 * PI * PI,
        [0.0, HALF_TURN_Y, -6.25],
        counts(1, 1, 3),
    );
    // A quarter: its centre at r̄ times the mean of (cos θ, sin θ) over a quarter, 2/π.
    let quarter = sweep(&spring(), 5.0, (0, 0.25));
    let mean = 10.025 * 2.0 / PI;
    assert_by_hand(
        "a quarter",
        &quarter,
        5.0 * PI * PI,
        [mean, mean, 0.625],
        counts(1, 1, 1),
    );
    assert_by_hand(
        "30 turns at pitch 3",
        &sweep(&spring(), 3.0, (30, 0.0)),
        600.0 * PI * PI,
        [0.0, 0.0, 45.0],
        counts(1, 1, 30),
    );
    assert_by_hand(
        "100 turns at pitch 1.5",
        &sweep(&disc(5.0, 0.0, 0.5), 1.5, (100, 0.0)),
        250.0 * PI * PI,
        [0.0, 0.0, 75.0],
        counts(1, 1, 100),
    );
}

#[test]
fn shapes_by_hand() {
    assert_by_hand(
        "the unit square at 10",
        &sweep(&square(), 5.0, (4, 0.0)),
        80.0 * PI,
        [0.0, 0.0, 10.0],
        counts(4, 4, 4),
    );
    // A half turn of a profile taller than its pitch: 8 × 2π·10 × ½, its centre at r̄ (10
    // plus 1/120, the rectangle's second moment over its first) times the mean of
    // (cos θ, sin θ) over a half turn, (0, 2/π).
    assert_by_hand(
        "a half turn under its height",
        &sweep(&rectangle(9.5, -4.0, 10.5, 4.0), 5.0, (0, 0.5)),
        80.0 * PI,
        [0.0, (10.0 + 1.0 / 120.0) * 2.0 / PI, 1.25],
        counts(4, 4, 1),
    );
    // A triangle: area 1/2, its centroid 31/3 from the axis; its centre's height its w
    // weighted by u over its area, ∫u·w / ∫u = (41/24) / (31/6) = 41/124, three pitches of
    // whole turns up halfway.
    let triangle = xz(vec![
        line([10.0, 0.0], [11.0, 0.0]),
        line([11.0, 0.0], [10.0, 1.0]),
        line([10.0, 1.0], [10.0, 0.0]),
    ]);
    assert_by_hand(
        "a triangle",
        &sweep(&triangle, 2.0, (3, 0.0)),
        0.5 * 2.0 * PI * (31.0 / 3.0) * 3.0,
        [0.0, 0.0, 3.0 + 41.0 / 124.0],
        counts(3, 3, 3),
    );
}

#[test]
fn loops_of_two_edges_by_hand() {
    // The half disc: area π/2, its centroid 4/(3π) out from its line, at 10.
    let half = sweep(&xz(half_disc_loop()), 5.0, (4, 0.0));
    let x_half = 10.0 + 4.0 / (3.0 * PI);
    assert_by_hand(
        "the half disc",
        &half,
        PI / 2.0 * 2.0 * PI * x_half * 4.0,
        [0.0, 0.0, 10.0],
        counts(2, 2, 4),
    );
    assert_history_by_hand("the half disc", &half, 5.0, 4);
    // A square 9 to 12 by −1.5 to 1.5 with the half disc as its hole: area 9 − π/2, its first
    // moment about the axis 9 · 10.5 less the half disc's, π/2 · x_half.
    let holed = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: rectangle(9.0, -1.5, 12.0, 1.5).regions[0].outer.clone(),
            holes: vec![half_disc_hole()],
        }],
    };
    let swept = sweep(&holed, 5.0, (3, 0.0));
    assert_by_hand(
        "the square with a half-disc hole",
        &swept,
        (9.0 * 10.5 - PI / 2.0 * x_half) * 2.0 * PI * 3.0,
        [0.0, 0.0, 7.5],
        counts(6, 6, 3),
    );
    assert_history_by_hand("the square with a half-disc hole", &swept, 5.0, 3);
}

#[test]
fn loops_of_two_edges_short_of_whole_turns_by_hand() {
    // Short of a whole turn, ShapeFix_Solid replaces the pipe's faces, and the edges of those
    // it replaced are found through the replacement: each loop of two edges, its history
    // whole, its volume Pappus's, at part turns, either hand, either way.
    let x_half = 10.0 + 4.0 / (3.0 * PI);
    let holed = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: rectangle(9.0, -1.5, 12.0, 1.5).regions[0].outer.clone(),
            holes: vec![half_disc_hole()],
        }],
    };
    // The unit disc about (10, 0) as two arcs, over the top and back under.
    let two_arcs = xz(vec![
        Curve::Arc {
            center: [10.0, 0.0],
            start: [11.0, 0.0],
            end: [9.0, 0.0],
            radius: 1.0,
            start_angle: 0.0,
            end_angle: PI,
        },
        Curve::Arc {
            center: [10.0, 0.0],
            start: [9.0, 0.0],
            end: [11.0, 0.0],
            radius: 1.0,
            start_angle: PI,
            end_angle: 2.0 * PI,
        },
    ]);
    // The half disc's volume errs by 1.14e-5 of Pappus's at a quarter turn, either hand,
    // either way, and FreeCAD 1.1.3's PartDesign Helix by the same, to 1e-14 (left and
    // reversed, 25.721501323018465 against 25.721208553919993; −7.2e-6 at half a turn on both):
    // OCCT's sweep of its line, not the history, which the others, within 1e-5, share. So its
    // bound is 2e-5, and that case is pinned to FreeCAD's.
    for (what, regions, moment, (e, v), bound) in [
        (
            "the half disc",
            xz(half_disc_loop()),
            PI / 2.0 * x_half,
            (2, 2),
            2e-5,
        ),
        (
            "the square with a half-disc hole",
            holed,
            9.0 * 10.5 - PI / 2.0 * x_half,
            (6, 6),
            VOLUME,
        ),
        ("the disc as two arcs", two_arcs, PI * 10.0, (2, 2), VOLUME),
    ] {
        for (whole, part, hand, reversed) in [
            (0, 0.5, Hand::Right, false),
            (0, 0.25, Hand::Left, true),
            (2, 0.5, Hand::Left, false),
        ] {
            let name = format!("{what}, {whole} and {part} turns, {hand:?}, reversed {reversed}");
            let swept = sweep_about(&regions, Z, 5.0, (whole, part), hand, reversed);
            let turns = helix_turns(whole, part);
            assert_eq!(swept.history.helix_fault(turns), None, "{name}");
            let s = summarize(&swept.built.shape).unwrap();
            assert!(s.valid, "{name}");
            if what == "the half disc" && (whole, hand) == (0, Hand::Left) {
                assert_close(&name, s.volume, 25.721_501_323_018_465, 1e-9);
            }
            assert_close(
                &name,
                s.volume,
                moment * 2.0 * PI * (f64::from(whole) + part),
                bound,
            );
            assert_eq!(
                (s.faces, s.edges, s.vertices),
                counts(e, v, turns),
                "{name}"
            );
        }
    }
}

#[test]
fn freecads_test_helix_cases_by_hand() {
    // TestHelix's testCircleQ1: a disc r 1 at 2, pitch 3, 2 turns, 8π².
    assert_by_hand(
        "testCircleQ1",
        &sweep(&disc(2.0, 0.0, 1.0), 3.0, (2, 0.0)),
        8.0 * PI * PI,
        [0.0, 0.0, 3.0],
        counts(1, 1, 2),
    );
    // testRectangle, moved off the axis (decision 7): 5 by 5 from 1 to 6, pitch 50, 3 turns,
    // π(6² − 1²)·5·3 = 525π.
    assert_by_hand(
        "testRectangle, moved off the axis",
        &sweep(&rectangle(1.0, 0.0, 6.0, 5.0), 50.0, (3, 0.0)),
        525.0 * PI,
        [0.0, 0.0, 2.5 + 75.0],
        counts(4, 4, 3),
    );
    // testHelicalTubeCase: the annulus r 7.5 and 10 at −40 (the path's turned branch), pitch
    // 35 and height 100, 100/35 turns: 43.75π · 2π · 40 · 100/35 = 10000π². Its centre: the
    // screw motion's mean of (cos, sin) from θ = π over Θ = 2π · 100/35, times r̄₂, the
    // annulus's second moment about the axis over its first, (1600 A + π(10⁴ − 7.5⁴)/4) /
    // (40 A); halfway up its height, 50.
    let tube = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: vec![Curve::Circle {
                center: [-40.0, 0.0],
                radius: 10.0,
            }],
            holes: vec![vec![Curve::Circle {
                center: [-40.0, 0.0],
                radius: 7.5,
            }]],
        }],
    };
    let turns = 100.0 / 35.0;
    let area = PI * (100.0 - 56.25);
    let r2 = (1600.0 * area + PI * (10000.0 - 3164.0625) / 4.0) / (40.0 * area);
    let angle = 2.0 * PI * turns;
    assert_by_hand(
        "testHelicalTubeCase",
        &sweep(&tube, 35.0, (2, turns - 2.0)),
        10_000.0 * PI * PI,
        [
            -r2 * libm::sin(angle) / angle,
            r2 * (libm::cos(angle) - 1.0) / angle,
            50.0,
        ],
        counts(2, 2, 3),
    );
    // testGiantHelix and its cylinders, e = 10^k for k from −1 to 4: the rectangle from 10e to
    // 11e and 0 to e, pitch 2e: 2 turns alone, 42πe³; 2.5 turns fused to a cylinder r 10e h 8e,
    // 800πe³ + 52.5πe³; and cut from one r 11e h 8e, 968πe³ − 52.5πe³.
    for e in [0.1, 1.0, 10.0, 100.0, 1000.0, 10000.0] {
        let profile = faces_of(&rectangle(10.0 * e, 0.0, 11.0 * e, e));
        let what = format!("testGiantHelix at e = {e}");
        let alone = helix(&profile, &Z, 2.0 * e, 2, 0.0, Hand::Right, false).unwrap();
        let s = summarize(&alone.shape).unwrap();
        assert!(s.valid, "{what}");
        assert_close(&what, s.volume, 42.0 * PI * e * e * e, VOLUME);
        assert_near(
            &what,
            s.center,
            [0.0, 0.0, 2.5 * e],
            diagonal(s.bounds.unwrap()),
        );
        let thread = helix(&profile, &Z, 2.0 * e, 2, 0.5, Hand::Right, false).unwrap();
        for (op, radius, volume) in [
            (BooleanOp::Fuse, 10.0, 852.5),
            (BooleanOp::Cut, 11.0, 915.5),
        ] {
            let cylinder = make(&Primitive::Cylinder {
                radius: radius * e,
                height: 8.0 * e,
            })
            .unwrap();
            let result = boolean(op, &cylinder, &thread.shape).unwrap();
            let s = summarize(&result.shape).unwrap();
            let what = format!("{what}, {op:?} with the cylinder");
            assert!(s.valid, "{what}");
            assert_close(&what, s.volume, volume * PI * e * e * e, VOLUME);
        }
    }
}

#[test]
fn far_along_the_axis_the_axis_point_moves_to_the_profile() {
    // H1's disc 1000 up the axis: FreeCAD's start offset, 10⁷ out, costs it digits
    // (−1.36e-4); Silico's is 0.
    let far = sweep(&disc(10.0, 1000.0, 1.0), 5.0, (4, 0.0));
    assert_by_hand(
        "1000 up",
        &far,
        80.0 * PI * PI,
        [0.0, 0.0, 1010.0],
        counts(1, 1, 4),
    );
    // The axis's point anywhere along the axis gives the same solid, byte for byte.
    let moved = sweep_about(
        &disc(10.0, 1000.0, 1.0),
        Axis {
            origin: [0.0, 0.0, -250.0],
            direction: [0.0, 0.0, 1.0],
        },
        5.0,
        (4, 0.0),
        Hand::Right,
        false,
    );
    assert_eq!(
        silico_kernel::to_brep(&moved.built.shape).unwrap(),
        silico_kernel::to_brep(&far.built.shape).unwrap()
    );
}

#[test]
fn the_most_turns_build() {
    let most = sweep(&spring(), 5.0, (MAX_HELIX_TURNS, 0.0));
    let turns = f64::from(MAX_HELIX_TURNS);
    assert_by_hand(
        "the most turns",
        &most,
        20.0 * PI * PI * turns,
        [0.0, 0.0, 2.5 * turns],
        counts(1, 1, MAX_HELIX_TURNS),
    );
}

// --- The history, by hand ------------------------------------------------------------------

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The result's elements of `kind` that input element `element` became at each turn
/// (position), by relation: its one start (`modified`), and its `generated` of `of`.
fn by_turn(swept: &Swept, element: ElementRef, of: ElementKind) -> Vec<(u32, u32)> {
    let fate = swept.history.fate(0, element).unwrap();
    let mut list: Vec<(u32, u32)> = fate
        .generated
        .iter()
        .filter(|r| r.element.kind == of)
        .map(|r| (r.position, r.element.index))
        .collect();
    list.sort_unstable();
    list
}

fn start(swept: &Swept, element: ElementRef) -> u32 {
    let fate = swept.history.fate(0, element).unwrap();
    assert_eq!(fate.kept, None, "{element} kept");
    assert_eq!(fate.modified.len(), 1, "{element}'s starts");
    assert_eq!(fate.modified[0].position, 1);
    fate.modified[0].element.index
}

/// Each element of a helix of `turns` turns at `pitch` up Z, by its history, where the hand
/// puts it: the face's start where the profile is and its end `turns` pitches up; each edge
/// where turn b ends, the profile's edge b pitches up; each vertex's likewise; each edge's
/// side in turn t a band whose centre is on the axis, at the edge's middle's height plus
/// (t − ½) pitches; and each vertex's side in turn t an edge from the vertex t − 1 pitches up
/// to t.
fn assert_history_by_hand(what: &str, swept: &Swept, pitch: f64, turns: u32) {
    assert_eq!(swept.history.helix_fault(turns), None, "{what}");
    let profile = describe_whole(&swept.faces.shape).unwrap();
    let result = describe_whole(&swept.built.shape).unwrap();
    let scale = diagonal(summarize(&swept.built.shape).unwrap().bounds.unwrap());
    let up = |b: u32| [0.0, 0.0, pitch * f64::from(b)];
    let face = ElementRef::face(1);
    let centroid = |n: u32| result.faces[n as usize - 1].centroid;
    let at = profile.faces[0].centroid;
    assert_near(
        &format!("{what}: start face"),
        centroid(start(swept, face)),
        at,
        scale,
    );
    let ends = by_turn(swept, face, ElementKind::Face);
    assert_eq!(ends.len(), 1, "{what}: the face's ends");
    assert_eq!(ends[0].0, turns, "{what}: the face's end's turn");
    assert_near(
        &format!("{what}: end face"),
        centroid(ends[0].1),
        add(at, up(turns)),
        scale,
    );
    let edge = |n: u32| -> &EdgeDescription { &result.edges[n as usize - 1] };
    for (i, profile_edge) in (1u32..).zip(&profile.edges) {
        let e = ElementRef::edge(i);
        let middle = profile_edge.middle;
        assert_near(
            &format!("{what}: Edge{i}'s start"),
            edge(start(swept, e)).middle,
            middle,
            scale,
        );
        let bounds = by_turn(swept, e, ElementKind::Edge);
        assert_eq!(
            bounds.iter().map(|b| b.0).collect::<Vec<_>>(),
            (1..=turns).collect::<Vec<_>>()
        );
        for (b, n) in bounds {
            assert_near(
                &format!("{what}: Edge{i} where turn {b} ends"),
                edge(n).middle,
                add(middle, up(b)),
                scale,
            );
        }
        let sides = by_turn(swept, e, ElementKind::Face);
        assert_eq!(sides.len(), turns as usize, "{what}: Edge{i}'s sides");
        for (t, n) in sides {
            let height = middle[2] + pitch * (f64::from(t) - 0.5);
            assert_near(
                &format!("{what}: Edge{i}'s side in turn {t}"),
                centroid(n),
                [0.0, 0.0, height],
                scale,
            );
        }
    }
    for (j, &point) in (1u32..).zip(&profile.vertices) {
        let v = ElementRef {
            kind: ElementKind::Vertex,
            index: j,
        };
        let vertex = |n: u32| result.vertices[n as usize - 1];
        assert_near(
            &format!("{what}: Vertex{j}'s start"),
            vertex(start(swept, v)),
            point,
            scale,
        );
        for (b, n) in by_turn(swept, v, ElementKind::Vertex) {
            assert_near(
                &format!("{what}: Vertex{j} where turn {b} ends"),
                vertex(n),
                add(point, up(b)),
                scale,
            );
        }
        let sides = by_turn(swept, v, ElementKind::Edge);
        assert_eq!(sides.len(), turns as usize, "{what}: Vertex{j}'s sides");
        for (t, n) in sides {
            let (from, to) = (add(point, up(t - 1)), add(point, up(t)));
            let side = edge(n);
            let near =
                |a: [f64; 3], b: [f64; 3]| (0..3).all(|k| (a[k] - b[k]).abs() <= 1e-5 * scale);
            assert!(
                near(side.start, from) && near(side.end, to)
                    || near(side.start, to) && near(side.end, from),
                "{what}: Vertex{j}'s side in turn {t} runs from {:?} to {:?}, not {from:?} to {to:?}",
                side.start,
                side.end
            );
        }
    }
}

#[test]
fn the_history_by_turn_on_the_spring_and_the_square() {
    assert_history_by_hand("the spring", &sweep(&spring(), 5.0, (4, 0.0)), 5.0, 4);
    assert_history_by_hand("the square", &sweep(&square(), 5.0, (4, 0.0)), 5.0, 4);
    assert_history_by_hand(
        "one turn of the square",
        &sweep(&square(), 5.0, (1, 0.0)),
        5.0,
        1,
    );
}

/// That `swept`'s history, as the worker reports it, is its raw form (#707): the face's
/// first face, last face, and solid, as the pipe gives them; each edge its side face in each
/// turn and nothing else; each vertex its start alone; the rest the core's to pair.
fn assert_raw(what: &str, swept: &Swept, turns: u32) {
    let [input] = swept.built.history.inputs.as_slice() else {
        panic!("{what}: not one input");
    };
    assert_eq!(input.faces[0], swept.history.inputs[0].faces[0], "{what}");
    for (i, fate) in (1u32..).zip(&input.edges) {
        assert_eq!(
            (fate.kept, fate.modified.len()),
            (None, 0),
            "{what}: Edge{i}"
        );
        let mut turned: Vec<u32> = fate
            .generated
            .iter()
            .inspect(|r| assert_eq!(r.element.kind, ElementKind::Face, "{what}: Edge{i}"))
            .map(|r| r.position)
            .collect();
        turned.sort_unstable();
        assert_eq!(turned, (1..=turns).collect::<Vec<_>>(), "{what}: Edge{i}");
        let paired = &swept.history.inputs[0].edges[i as usize - 1];
        let sides: Vec<_> = paired
            .generated
            .iter()
            .filter(|r| r.element.kind == ElementKind::Face)
            .copied()
            .collect();
        assert_eq!(fate.generated, sides, "{what}: Edge{i}'s sides");
    }
    for (j, fate) in (1u32..).zip(&input.vertices) {
        assert_eq!(fate.kept, None, "{what}: Vertex{j}");
        assert!(fate.generated.is_empty(), "{what}: Vertex{j}");
        assert_eq!(
            fate.modified,
            swept.history.inputs[0].vertices[j as usize - 1].modified,
            "{what}: Vertex{j}'s start"
        );
    }
}

#[test]
fn the_worker_reports_the_raw_history_and_the_core_pairs_it_by_turn() {
    for (what, regions, turns) in [
        ("the spring", spring(), (4, 0.0)),
        ("the square", square(), (4, 0.5)),
        ("the half disc", xz(half_disc_loop()), (2, 0.0)),
    ] {
        let swept = sweep(&regions, 5.0, turns);
        assert_raw(what, &swept, helix_turns(turns.0, turns.1));
        assert_ne!(
            swept.built.history, swept.history,
            "{what}: raw is its pairs"
        );
    }
}

#[test]
fn a_part_turn_is_the_last_turns_edge() {
    // 4.5 turns: five path edges, the fifth's sides the half turn's, its end 4.5 pitches up
    // and turned half round.
    let swept = sweep(&spring(), 5.0, (4, 0.5));
    let turns = helix_turns(4, 0.5);
    assert_eq!(turns, 5);
    assert_eq!(swept.history.helix_fault(turns), None);
    let profile = describe_whole(&swept.faces.shape).unwrap();
    let result = describe_whole(&swept.built.shape).unwrap();
    let ends = by_turn(&swept, ElementRef::face(1), ElementKind::Face);
    let at = profile.faces[0].centroid;
    assert_near(
        "the end, half round",
        result.faces[ends[0].1 as usize - 1].centroid,
        [-at[0], -at[1], at[2] + 22.5],
        diagonal(summarize(&swept.built.shape).unwrap().bounds.unwrap()),
    );
}

// --- Refusals ------------------------------------------------------------------------------

fn faces_of(regions: &FaceRegions) -> Shape {
    make_faces(regions).unwrap().shape
}

/// What `helix` refuses of `faces` with these values: its kind and parameter.
fn refusal(
    faces: &Shape,
    axis: Axis,
    pitch: f64,
    turns: (u32, f64),
) -> (KernelErrorKind, Option<String>) {
    match helix(faces, &axis, pitch, turns.0, turns.1, Hand::Right, false) {
        Ok(_) => panic!("built a helix at pitch {pitch}, {turns:?} turns, about {axis:?}"),
        Err(e) => (e.kind(), parameter(e.refusal())),
    }
}

/// The parameter a refusal names, if it's a value refused.
fn parameter(refusal: &Refusal) -> Option<String> {
    match refusal {
        Refusal::InvalidParameter { parameter, .. } => Some(parameter.clone()),
        _ => None,
    }
}

fn invalid(parameter: &str) -> (KernelErrorKind, Option<String>) {
    (KernelErrorKind::InvalidInput, Some(parameter.to_owned()))
}

#[test]
fn values_a_helix_cant_take_are_refused_before_occt() {
    let s = faces_of(&spring());
    assert_eq!(refusal(&s, Z, 0.0, (4, 0.0)), invalid("pitch"));
    assert_eq!(refusal(&s, Z, f64::NAN, (4, 0.0)), invalid("pitch"));
    assert_eq!(refusal(&s, Z, f64::INFINITY, (4, 0.0)), invalid("pitch"));
    assert_eq!(refusal(&s, Z, 5.0, (0, 0.0)), invalid("turns"));
    assert_eq!(
        refusal(&s, Z, 5.0, (MAX_HELIX_TURNS + 1, 0.0)),
        invalid("turns")
    );
    assert_eq!(refusal(&s, Z, 5.0, (4, 1.0)), invalid("part"));
    let nowhere = Axis {
        origin: [f64::NAN, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    assert_eq!(refusal(&s, nowhere, 5.0, (4, 0.0)), invalid("axis"));
    let at_infinity = Axis {
        origin: [0.0, 0.0, f64::INFINITY],
        direction: [0.0, 0.0, 1.0],
    };
    assert_eq!(refusal(&s, at_infinity, 5.0, (4, 0.0)), invalid("axis"));
    // Not one face: two, or a solid.
    let two = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![
            spring().regions[0].clone(),
            disc(20.0, 0.0, 1.0).regions[0].clone(),
        ],
    };
    assert_eq!(refusal(&faces_of(&two), Z, 5.0, (4, 0.0)), invalid("faces"));
    let cube = make(&Primitive::Box {
        dx: 1.0,
        dy: 1.0,
        dz: 1.0,
    })
    .unwrap();
    assert_eq!(refusal(&cube, Z, 5.0, (4, 0.0)), invalid("faces"));
}

#[test]
fn an_axis_out_of_the_profiles_plane_is_refused_past_occts_angular_tolerance() {
    let s = faces_of(&spring());
    let leaning = |lean: f64| {
        let size = (1.0 + lean * lean).sqrt();
        Axis {
            origin: [0.0; 3],
            direction: [0.0, lean / size, 1.0 / size],
        }
    };
    assert_eq!(refusal(&s, leaning(1e-9), 5.0, (4, 0.0)), invalid("axis"));
    assert_eq!(refusal(&s, leaning(1.0), 5.0, (4, 0.0)), invalid("axis"));
    // Along the normal: a twisted extrusion, out (decision 5).
    let normal = Axis {
        origin: [0.0; 3],
        direction: [0.0, 1.0, 0.0],
    };
    assert_eq!(refusal(&s, normal, 5.0, (4, 0.0)), invalid("axis"));
    // Rounding's lean builds.
    let built = helix(&s, &leaning(1e-15), 5.0, 4, 0.0, Hand::Right, false).unwrap();
    assert_close(
        "leaning 1e-15",
        summarize(&built.shape).unwrap().volume,
        80.0 * PI * PI,
        VOLUME,
    );
}

#[test]
fn a_helix_steeper_than_occt_can_sweep_is_refused() {
    // 1 from the axis: at most 150 a turn. OCCT crashed at 628 a turn and 100 turns.
    let near = faces_of(&disc(1.0, 0.0, 0.25));
    assert_eq!(MAX_HELIX_STEEPNESS, 150.0);
    assert_eq!(refusal(&near, Z, 150.001, (4, 0.0)), invalid("pitch"));
    assert_eq!(refusal(&near, Z, 628.0, (100, 0.0)), invalid("pitch"));
    let steep = helix(&near, &Z, 150.0, 100, 0.0, Hand::Right, false).unwrap();
    assert_close(
        "the steepest",
        summarize(&steep.shape).unwrap().volume,
        PI / 16.0 * 2.0 * PI * 100.0,
        VOLUME,
    );
    // Centred on the axis.
    let centred = faces_of(&rectangle(-1.0, 0.0, 1.0, 1.0));
    assert_eq!(refusal(&centred, Z, 5.0, (4, 0.0)), invalid("axis"));
}

#[test]
fn what_occt_builds_invalid_is_refused_as_data() {
    // A sliver of a last turn (5e-7 of one), and a profile too small for the pipe's
    // tolerances: OCCT builds both, invalid (FreeCAD's too).
    let refused = |faces: &Shape, pitch: f64, whole: u32, part: f64| {
        let error = helix(faces, &Z, pitch, whole, part, Hand::Right, false)
            .err()
            .unwrap_or_else(|| panic!("built {whole} and {part} turns at pitch {pitch}"));
        // OCCT's failure (a sliver turn's face it can't hand back) or an invalid result, the
        // helix's either way.
        assert!(
            matches!(
                error.refusal(),
                Refusal::Occt {
                    operation: Operation::Helix,
                    ..
                } | Refusal::ResultInvalid {
                    operation: Operation::Helix,
                    ..
                }
            ),
            "{:?}: {}",
            error.refusal(),
            error.message()
        );
        assert!(
            error.suggestion().is_some_and(|s| s.contains("helix")),
            "the suggestion is the helix's: {:?}",
            error.suggestion()
        );
    };
    refused(&faces_of(&disc(10.0, 0.0, 1e-5)), 3e-5, 3, 0.0);
}

#[test]
fn the_least_part_turn_builds_right_and_a_sliver_is_refused() {
    // OCCT builds a part of 5e-7 invalid and one of 1e-7 valid but too large: the least part
    // taken builds right, on a circle and on lines.
    for (what, regions, area_moment) in [
        ("the spring", spring(), PI * 10.0),
        ("the square", square(), 10.0),
    ] {
        let swept = sweep(&regions, 5.0, (4, MIN_HELIX_PART));
        assert_close(
            what,
            summarize(&swept.built.shape).unwrap().volume,
            area_moment * 2.0 * PI * (4.0 + MIN_HELIX_PART),
            // The helix's own error is 2.4e-7 (section 2); a part built as twice itself would
            // be 2.5e-6 off.
            1e-6,
        );
        assert_eq!(swept.history.helix_fault(5), None, "{what}");
    }
    for part in [5e-7, 1e-7] {
        assert_eq!(
            refusal(&faces_of(&spring()), Z, 5.0, (4, part)),
            invalid("part"),
            "a part of {part}"
        );
    }
}

#[test]
fn the_least_part_turn_alone_errs_from_pappus_by_under_1e_4() {
    // The half disc swept 1e-5 of a turn and no whole turn, pitch 5: its area π/2 times the
    // path of its centroid, 10 + 4/(3π) from the axis, through 2π · 1e-5, is
    // π² (10 + 4/(3π)) · 1e-5 = (10π² + 4π/3) · 1e-5 = 1.0288483421567998e-3. OCCT's thin
    // sliver errs from it by about 7.5e-5, and FreeCAD 1.1.3's PartDesign Helix alike
    // (section 7.3, *Slivers*: accepted, Fable's ruling of 2026-12-19); a sliver built as
    // twice itself would be far past 1e-4.
    let swept = sweep(&xz(half_disc_loop()), 5.0, (0, MIN_HELIX_PART));
    let s = summarize(&swept.built.shape).unwrap();
    assert!(s.valid, "the half disc's sliver");
    assert_eq!(swept.history.helix_fault(1), None, "the half disc's sliver");
    let x_half = 10.0 + 4.0 / (3.0 * PI);
    let pappus = PI / 2.0 * 2.0 * PI * x_half * MIN_HELIX_PART;
    assert_close("the hand value", pappus, 1.028_848_342_156_799_8e-3, 1e-15);
    assert_close("the half disc's sliver", s.volume, pappus, 1e-4);
}

#[test]
fn the_most_side_faces_build_and_one_more_turn_is_refused() {
    assert_eq!(MAX_HELIX_SIDES, 2000);
    // A 40-gon: 50 turns build, 50 and a part are refused before OCCT.
    let forty = polygon(40, 10.0, 0.4);
    let swept = sweep(&forty, 5.0, (50, 0.0));
    assert_eq!(swept.history.helix_fault(50), None);
    let s = summarize(&swept.built.shape).unwrap();
    assert!(s.valid);
    assert_eq!((s.faces, s.edges, s.vertices), counts(40, 40, 50));
    assert_eq!(
        refusal(&faces_of(&forty), Z, 5.0, (50, 0.5)),
        invalid("turns")
    );
    assert_eq!(
        refusal(&faces_of(&forty), Z, 5.0, (51, 0.0)),
        invalid("turns")
    );
}

#[test]
fn the_most_profile_edges_build_at_the_most_side_faces_within_the_workers_minute() {
    // The slowest helix the caps take (section 7.3, *Side faces*): a 500-gon swept 4 turns,
    // 2000 side faces, through a worker within its minute, as a rebuild asks it, and timed by
    // the gate on each runner it runs on, its time nextest's for the test (held to a wall
    // clock, so tests/mutants.sh leaves it out; the caps' refusals are the next test's).
    assert_eq!(MAX_HELIX_PROFILE_EDGES, 500);
    let most = polygon(500, 10.0, 0.4);
    let mut k = kernel();
    let faces = k.make_faces(&most).unwrap();
    let built = k
        .run(KernelRequest::helix(&faces.shape, Z, 5.0, 4, 0.0, Hand::Right, false).unwrap())
        .unwrap_or_else(|e| panic!("{:?}: {}", e.code(), e.message()));
    assert_eq!(built.history.checked_helix(4).map(|_| ()), Ok(()));
    let s = k.summarize(&built.shape).unwrap();
    assert!(s.valid);
    assert_eq!((s.faces, s.edges, s.vertices), counts(500, 500, 4));
}

#[test]
fn one_more_profile_edge_or_turn_than_the_caps_is_refused_before_occt() {
    assert_eq!(MAX_HELIX_PROFILE_EDGES, 500);
    let most = polygon(500, 10.0, 0.4);
    assert_eq!(
        refusal(&faces_of(&most), Z, 5.0, (5, 0.0)),
        invalid("turns")
    );
    assert_eq!(
        refusal(&faces_of(&most), Z, 5.0, (4, 0.5)),
        invalid("turns")
    );
    assert_eq!(
        refusal(&faces_of(&polygon(501, 10.0, 0.4)), Z, 5.0, (1, 0.0)),
        invalid("faces")
    );
}

// --- Through the worker --------------------------------------------------------------------

#[test]
fn through_the_worker_the_bytes_are_the_same_everywhere() {
    let mut k = kernel();
    let faces = k.make_faces(&square()).unwrap();
    let request = || KernelRequest::helix(&faces.shape, Z, 5.0, 2, 0.5, Hand::Left, true).unwrap();
    let first = k.run(request()).unwrap();
    let again = k.run(request()).unwrap();
    let elsewhere = kernel().run(request()).unwrap();
    let pool = KernelPool::start_workers(Path::new(WORKER), 1).unwrap();
    let pooled = match pool
        .submit(Generation(0), request())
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
        "2.5 turns of the square",
        k.summarize(&first.shape).unwrap().volume,
        50.0 * PI,
        VOLUME,
    );
    // A refusal is data, and the worker is still there.
    let near = k.make_faces(&disc(1.0, 0.0, 0.25)).unwrap();
    let error = k
        .run(KernelRequest::helix(&near.shape, Z, 200.0, 4, 0.0, Hand::Right, false).unwrap())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("pitch"));
    assert!(k.run(request()).is_ok());
}

#[test]
fn values_the_core_can_judge_are_refused_before_sending() {
    let mut k = kernel();
    let faces = k.make_faces(&spring()).unwrap();
    let sent = k.requests_sent();
    for (pitch, whole, part, parameter) in [
        (0.0, 4, 0.0, "pitch"),
        (5.0, 0, 0.0, "turns"),
        (5.0, MAX_HELIX_TURNS + 1, 0.0, "turns"),
        (5.0, 4, 1.0, "part"),
        (1e5, 11, 0.0, "pitch"),
    ] {
        let Err(error) =
            KernelRequest::helix(&faces.shape, Z, pitch, whole, part, Hand::Right, false)
        else {
            panic!("pitch {pitch}, {whole} and {part} turns was sent");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some(parameter));
    }
    assert_eq!(k.requests_sent(), sent);
}

#[test]
fn the_rule_refuses_a_history_read_as_another_number_of_turns() {
    // The square's history read as a helix of a turn more, or less: its counts don't match.
    let swept = sweep(&square(), 5.0, (4, 0.0));
    assert!(swept.history.helix_fault(5).is_some());
    assert!(swept.history.helix_fault(3).is_some());
    assert!(swept.built.history.checked_helix(5).is_err());
    assert!(swept.built.history.checked_helix(3).is_err());
}

#[test]
fn a_reply_that_breaks_the_helixs_rule_is_the_workers_fault() {
    // A worker whose reply keeps the profile's face: 100 turns of the spring make 102 faces,
    // so face 99 is in range and the history's own checks pass; only the helix's rule, which
    // never keeps an element, refuses it.
    let mut k = KernelWorker::start_worker(Path::new(TEST_WORKER)).unwrap();
    let faces = k.make_faces(&spring()).unwrap();
    k.run(KernelRequest::debug(DebugOp::Misbehave(
        Misbehavior::BadHistory,
    )))
    .unwrap();
    let error = k
        .run(KernelRequest::helix(&faces.shape, Z, 5.0, 100, 0.0, Hand::Right, false).unwrap())
        .unwrap_err();
    assert_eq!(
        error.code(),
        ErrorCode::ProtocolError,
        "{}",
        error.message()
    );
    assert!(
        error.message().contains("breaks the helix's rule"),
        "{}",
        error.message()
    );
}
