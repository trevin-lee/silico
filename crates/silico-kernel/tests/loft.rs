//! M6.L2: the loft in the kernel (docs/ports/loft.md, §7 and §8). Its sections are made as
//! the core makes them, each one region by `make_faces`, its loops walked as the core matched
//! them, then lofted by `silico_kernel::loft`; checked against volumes by hand, counts by §2's
//! rule (`check-loft-hand.py`'s `hand_counts`), each section's history by where its elements
//! are, and every refusal as data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::close::assert_close;
use super::face_where::face_where;

use std::f64::consts::{PI, SQRT_2};

use silico_kernel::{
    Built, ElementKind, LoftPart, Refusal, Shape, describe, loft, make_box, make_faces, summarize,
};
use silico_protocol::{
    Curve, EdgeDescription, FaceFrame, FaceRegions, LoftStatus, Operation, Region, SketchPlane,
};

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> SketchPlane {
    SketchPlane::Face(FaceFrame { origin, x, y })
}

/// The plane z = `z`, its axes the model's.
fn level(z: f64) -> SketchPlane {
    frame([0.0, 0.0, z], X, Y)
}

/// One region on `plane`, made as the core sends a section: its outer loop, then its holes.
fn face(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> Shape {
    let regions = FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    };
    make_faces(&regions).unwrap().shape
}

/// The loop of lines through `points`, in order, closed.
fn polygon(points: &[[f64; 2]]) -> Vec<Curve> {
    (0..points.len())
        .map(|i| Curve::Line {
            start: points[i],
            end: points[(i + 1) % points.len()],
        })
        .collect()
}

/// The square of side `2 h` centred at `c`, counter-clockwise from its corner `c − (h, h)`.
fn square_points(c: [f64; 2], h: f64) -> Vec<[f64; 2]> {
    vec![
        [c[0] - h, c[1] - h],
        [c[0] + h, c[1] - h],
        [c[0] + h, c[1] + h],
        [c[0] - h, c[1] + h],
    ]
}

fn square(c: [f64; 2], h: f64) -> Vec<Curve> {
    polygon(&square_points(c, h))
}

/// The same square walked clockwise, as a hole.
fn square_hole(c: [f64; 2], h: f64) -> Vec<Curve> {
    let mut points = square_points(c, h);
    points.reverse();
    polygon(&points)
}

/// The point at `degrees` on the circle `r` about `c`.
fn on_circle(c: [f64; 2], r: f64, degrees: f64) -> [f64; 2] {
    // A turn on is the same point exactly, as the core's cuts give it.
    let a = degrees.rem_euclid(360.0).to_radians();
    [c[0] + r * libm::cos(a), c[1] + r * libm::sin(a)]
}

/// The circle `r` about `c` cut at `degrees` (rising, within a turn of the first), its arcs
/// counter-clockwise from the first cut.
fn arcs(c: [f64; 2], r: f64, degrees: &[f64]) -> Vec<Curve> {
    (0..degrees.len())
        .map(|i| {
            let a = degrees[i];
            let b = degrees.get(i + 1).copied().unwrap_or(degrees[0] + 360.0);
            Curve::Arc {
                center: c,
                start: on_circle(c, r, a),
                end: on_circle(c, r, b),
                radius: r,
                start_angle: a.to_radians(),
                end_angle: b.to_radians(),
            }
        })
        .collect()
}

fn circle(c: [f64; 2], r: f64) -> Vec<Curve> {
    vec![Curve::Circle {
        center: c,
        radius: r,
    }]
}

/// The loft of `sections`, its history, the worker's raw form, paired and checked by the
/// loft's rule as the core's reader checks every reply (`History::checked_loft`).
fn lofted(sections: &[LoftPart], ruled: bool, closed: bool) -> Built {
    let built = loft(sections, ruled, closed).unwrap();
    if let Err(fault) = built.history.checked_loft(ruled, closed) {
        panic!("the loft's history breaks the loft's rule: {fault}");
    }
    built
}

fn faces(shapes: &[Shape]) -> Vec<LoftPart<'_>> {
    shapes.iter().map(LoftPart::Face).collect()
}

/// `built`'s volume, to `tolerance` of `want`, and its faces, edges, and vertices; valid.
fn assert_loft(what: &str, built: &Built, want: f64, tolerance: f64, counts: (u32, u32, u32)) {
    let s = summarize(&built.shape).unwrap();
    assert_close(what, s.volume, want, tolerance);
    assert_eq!((s.faces, s.edges, s.vertices), counts, "{what}: counts");
    assert!(s.valid, "{what}: valid");
}

/// The volume of a ruled loft between two parallel sections `h` apart whose matched vertices
/// are joined by straight lines: each wall a bilinear patch, so the area at each height is
/// quadratic and Simpson's rule exact, (h / 6)(A₀ + 4 Aₘ + A₁), Aₘ the polygon through the
/// midpoints. For polygons only.
fn prismatoid(h: f64, bottom: &[[f64; 2]], top: &[[f64; 2]]) -> f64 {
    let area = |p: &[[f64; 2]]| {
        (0..p.len())
            .map(|i| {
                let (a, b) = (p[i], p[(i + 1) % p.len()]);
                a[0] * b[1] - b[0] * a[1]
            })
            .sum::<f64>()
            / 2.0
    };
    let middle: Vec<[f64; 2]> = bottom
        .iter()
        .zip(top)
        .map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0])
        .collect();
    h / 6.0 * (area(bottom) + 4.0 * area(&middle) + area(top))
}

#[test]
fn partfeaturestest_s_loft_is_its_prism() {
    // FreeCAD's PartFeaturesTest.testLoft: two 4 × 4 squares 2 apart, 32, area
    // 2 · 16 + 4 · 8 = 64, the box (0, 0, 0) to (4, 4, 2).
    let shapes = [
        face(level(0.0), square([2.0, 2.0], 2.0), vec![]),
        face(level(2.0), square([2.0, 2.0], 2.0), vec![]),
    ];
    for ruled in [true, false] {
        let built = lofted(&faces(&shapes), ruled, false);
        assert_loft("testLoft", &built, 32.0, 1e-12, (6, 12, 8));
        let s = summarize(&built.shape).unwrap();
        assert_close("area", s.area, 64.0, 1e-12);
        let bounds = s.bounds.unwrap();
        for (got, want) in bounds.iter().flatten().zip([0.0, 0.0, 0.0, 4.0, 4.0, 2.0]) {
            assert!((got - want).abs() < 1e-6, "box {:?}", s.bounds);
        }
    }
}

#[test]
fn squares_and_circles_loft_to_their_frusta() {
    // L3: squares 10 and 20, 30 apart: (h / 3)(A + B + √(AB)) = 10 (100 + 400 + 200).
    let squares = [
        face(level(0.0), square([0.0; 2], 5.0), vec![]),
        face(level(30.0), square([0.0; 2], 10.0), vec![]),
    ];
    // L4: circles r 5 and r 10, 30 apart: 10 (25 + 100 + 50) π.
    let circles = [
        face(level(0.0), circle([0.0; 2], 5.0), vec![]),
        face(level(30.0), circle([0.0; 2], 10.0), vec![]),
    ];
    for ruled in [true, false] {
        assert_loft(
            "L3",
            &lofted(&faces(&squares), ruled, false),
            7000.0,
            1e-12,
            (6, 12, 8),
        );
        assert_loft(
            "L4",
            &lofted(&faces(&circles), ruled, false),
            1750.0 * PI,
            1e-6,
            (3, 3, 2),
        );
    }
    // L16: two squares 10, the second 30 to the side and 20 up: 2,000 by Cavalieri.
    let sideways = [
        face(level(0.0), square([0.0; 2], 5.0), vec![]),
        face(level(20.0), square([30.0, 0.0], 5.0), vec![]),
    ];
    assert_loft(
        "L16",
        &lofted(&faces(&sideways), true, false),
        2000.0,
        1e-12,
        (6, 12, 8),
    );
}

#[test]
fn three_circles_ruled_are_two_frusta_and_smoothed_are_freecads() {
    // L5: circles r 5, 10, 5 at 0, 10, 20. Ruled, two frusta, (10/3)(25 + 100 + 50) π each:
    // 4/5/3. Smoothed, one B-spline wall: FreeCAD 1.1.3's 4,502.949484, 3/3/2, to the 1e-6
    // a curved wall's measure is held to (from `make_faces`'s circles, 4,502.949470).
    let shapes = [
        face(level(0.0), circle([0.0; 2], 5.0), vec![]),
        face(level(10.0), circle([0.0; 2], 10.0), vec![]),
        face(level(20.0), circle([0.0; 2], 5.0), vec![]),
    ];
    assert_loft(
        "L5 ruled",
        &lofted(&faces(&shapes), true, false),
        3500.0 * PI / 3.0,
        1e-6,
        (4, 5, 3),
    );
    assert_loft(
        "L5 smooth",
        &lofted(&faces(&shapes), false, false),
        4502.949484,
        1e-6,
        (3, 3, 2),
    );
}

#[test]
fn a_square_to_a_circle_cut_at_its_corners_and_vertex() {
    // L6: the square 10 to the circle r 5, 20 apart, as the core cuts them: the square's
    // side x = 5 at (5, 0), where the circle's vertex's ray meets it, and the circle at its
    // vertex and the corners' angles. Each side ruled to its arc by parameter, the cut at the
    // arc's middle, so the walls are those of the four uncut sides:
    // (20/3)(100 + 25π + 200√2/π), five walls, 7/15/10, ruled or smoothed (two sections).
    let square_cut = polygon(&[
        [5.0, 0.0],
        [5.0, 5.0],
        [-5.0, 5.0],
        [-5.0, -5.0],
        [5.0, -5.0],
    ]);
    let shapes = [
        face(level(0.0), square_cut, vec![]),
        face(
            level(20.0),
            arcs([0.0; 2], 5.0, &[0.0, 45.0, 135.0, 225.0, 315.0]),
            vec![],
        ),
    ];
    let want = (20.0 / 3.0) * (100.0 + 25.0 * PI + 200.0 * SQRT_2 / PI);
    for ruled in [true, false] {
        assert_loft(
            "L6",
            &lofted(&faces(&shapes), ruled, false),
            want,
            1e-6,
            (7, 15, 10),
        );
    }
}

#[test]
fn a_triangle_cut_to_a_hexagons_columns() {
    // L17: a triangle and a hexagon, each of circumradius 5, 10 apart: the triangle's corners
    // at 90°, 210°, 330°, its sides cut at their middles (30°, 150°, 270°, 2.5 out) where the
    // hexagon's corners' rays meet them. 1,125√3/4, six walls, 8/18/12.
    let mut triangle = Vec::new();
    let mut hexagon = Vec::new();
    for k in 0..6 {
        let degrees = 30.0 + 60.0 * f64::from(k);
        let r = if k % 2 == 0 { 2.5 } else { 5.0 };
        triangle.push(on_circle([0.0; 2], r, degrees));
        hexagon.push(on_circle([0.0; 2], 5.0, degrees));
    }
    let shapes = [
        face(level(0.0), polygon(&triangle), vec![]),
        face(level(10.0), polygon(&hexagon), vec![]),
    ];
    let want = 1125.0 * 3f64.sqrt() / 4.0;
    assert_close(
        "Simpson",
        prismatoid(10.0, &triangle, &hexagon),
        want,
        1e-12,
    );
    assert_loft(
        "L17",
        &lofted(&faces(&shapes), true, false),
        want,
        1e-9,
        (8, 18, 12),
    );
}

#[test]
fn the_walk_sent_is_the_twist_built() {
    // L7: the square 10 to the same square turned 45°, 20 apart, its corner (−5, −5) matched
    // to (0, −5√2): (1,000/3)(4 + √2). The same top walked from the next corner on, (5√2, 0),
    // twists 135°: (20/6)(200 + 400 cos² 67.5°). The kernel lofts the walks it's sent.
    let bottom = square_points([0.0; 2], 5.0);
    let turned: Vec<[f64; 2]> = (0..4)
        .map(|k| on_circle([0.0; 2], 5.0 * SQRT_2, 270.0 + 90.0 * f64::from(k)))
        .collect();
    let mut later = turned.clone();
    later.rotate_left(1);
    let first = face(level(0.0), polygon(&bottom), vec![]);
    for (top, want) in [
        (&turned, (1000.0 / 3.0) * (4.0 + SQRT_2)),
        (
            &later,
            (20.0 / 6.0)
                * (200.0
                    + 400.0 * libm::cos(67.5f64.to_radians()) * libm::cos(67.5f64.to_radians())),
        ),
    ] {
        assert_close("Simpson", prismatoid(20.0, &bottom, top), want, 1e-12);
        let second = face(level(20.0), polygon(top), vec![]);
        assert_loft(
            "L7",
            &lofted(
                &[LoftPart::Face(&first), LoftPart::Face(&second)],
                true,
                false,
            ),
            want,
            1e-9,
            (6, 12, 8),
        );
    }
}

#[test]
fn testlofts_unit_squares_matched_are_one() {
    // L1: TestLoft's unit squares, one on XY from (0, 0), one on XZ from (0, 1) to (1, 2) in
    // its sketch, each corner (x, y) of the first matched to (x, 1 + y) in the second, as
    // decision 3 carries it: each (x, y, 0) ruled to (x, 0, 1 + y), the Jacobian 1 + y − t,
    // whose integral is 1, ruled or smoothed.
    let shapes = [
        face(SketchPlane::Xy, square([0.5, 0.5], 0.5), vec![]),
        face(SketchPlane::Xz, square([0.5, 1.5], 0.5), vec![]),
    ];
    for ruled in [true, false] {
        assert_loft(
            "L1",
            &lofted(&faces(&shapes), ruled, false),
            1.0,
            1e-12,
            (6, 12, 8),
        );
    }
}

#[test]
fn a_point_ends_a_cone_or_a_pyramid() {
    // L8: the circle r 5 to a point 15 above, a cone, 125π: 2/3/2, its apex a degenerate edge.
    let base = face(level(0.0), circle([0.0; 2], 5.0), vec![]);
    for ruled in [true, false] {
        let cone = lofted(
            &[LoftPart::Face(&base), LoftPart::Point([0.0, 0.0, 15.0])],
            ruled,
            false,
        );
        assert_loft("L8", &cone, 125.0 * PI, 1e-6, (2, 3, 2));
    }
    // P1: a point, then the square 10 15 above it: a pyramid, 500, 5/8/5.
    let top = face(level(15.0), square([0.0; 2], 5.0), vec![]);
    let pyramid = lofted(
        &[LoftPart::Point([0.0; 3]), LoftPart::Face(&top)],
        true,
        false,
    );
    assert_loft("P1", &pyramid, 500.0, 1e-12, (5, 8, 5));
    // P2: the square, the square turned 45° 20 above, and a point 10 above that, ruled: L7
    // and a pyramid of the turned square, (1,000/3)(4 + √2) + 1,000/3, 9/16/9.
    let turned: Vec<[f64; 2]> = (0..4)
        .map(|k| on_circle([0.0; 2], 5.0 * SQRT_2, 270.0 + 90.0 * f64::from(k)))
        .collect();
    let bottom = face(level(0.0), square([0.0; 2], 5.0), vec![]);
    let middle = face(level(20.0), polygon(&turned), vec![]);
    let p2 = lofted(
        &[
            LoftPart::Face(&bottom),
            LoftPart::Face(&middle),
            LoftPart::Point([0.0, 0.0, 30.0]),
        ],
        true,
        false,
    );
    assert_loft(
        "P2",
        &p2,
        (1000.0 / 3.0) * (4.0 + SQRT_2) + 1000.0 / 3.0,
        1e-12,
        (9, 16, 9),
    );
}

#[test]
fn a_hole_is_lofted_to_the_next_sections_hole() {
    // L9: TestLoft's cones, the annulus r 20 and 12.5 to r 7.5 and 4, 20 apart:
    // (20/3)(400 + 56.25 + 150 − 156.25 − 16 − 50) π = 2,560π, 4/6/4.
    let annuli = [
        face(
            level(0.0),
            circle([0.0; 2], 20.0),
            vec![circle([0.0; 2], 12.5)],
        ),
        face(
            level(20.0),
            circle([0.0; 2], 7.5),
            vec![circle([0.0; 2], 4.0)],
        ),
    ];
    for ruled in [true, false] {
        assert_loft(
            "L9",
            &lofted(&faces(&annuli), ruled, false),
            2560.0 * PI,
            1e-6,
            (4, 6, 4),
        );
    }
    // H1: the square 20 with a square hole 10, to the square 10 with a hole 4, 30 apart:
    // 7,000 less the hole's frustum, 10 (100 + 16 + 40): 5,440, 10/24/16.
    let squares = [
        face(
            level(0.0),
            square([0.0; 2], 10.0),
            vec![square_hole([0.0; 2], 5.0)],
        ),
        face(
            level(30.0),
            square([0.0; 2], 5.0),
            vec![square_hole([0.0; 2], 2.0)],
        ),
    ];
    assert_loft(
        "H1",
        &lofted(&faces(&squares), true, false),
        5440.0,
        1e-12,
        (10, 24, 16),
    );
    // H2: three squares 20 at 0, 20, 40, each with the bore r 2 at (5, 0): a prism less a
    // cylinder, 16,000 − 160π, 12/25/15.
    let bored: Vec<Shape> = [0.0, 20.0, 40.0]
        .into_iter()
        .map(|z| {
            face(
                level(z),
                square([0.0; 2], 10.0),
                vec![circle([5.0, 0.0], 2.0)],
            )
        })
        .collect();
    assert_loft(
        "H2",
        &lofted(&faces(&bored), true, false),
        16000.0 - 160.0 * PI,
        1e-6,
        (12, 25, 15),
    );
}

/// A ring of four squares of side 10 (with square holes of side `hole`, if any), centred 20
/// from z on the vertical planes at 0°, 90°, 180°, 270°, each walked counter-clockwise about
/// the way round the ring (its x up z, its y outward).
fn ring(hole: Option<f64>) -> Vec<Shape> {
    [X, Y, X.map(|c| -c), Y.map(|c| -c)]
        .into_iter()
        .map(|out| {
            let plane = frame(out.map(|c| 20.0 * c), Z, out);
            let holes = hole
                .map(|h| square_hole([0.0; 2], h / 2.0))
                .into_iter()
                .collect();
            face(plane, square([0.0; 2], 5.0), holes)
        })
        .collect()
}

#[test]
fn a_closed_ruled_ring_is_k_r_s_squared_sin() {
    // R4r: each span's section at each height the band between the chords of radius 15 and
    // 25, of area R s sin 90°, so the ring is k R s² sin(360°/k) = 4 · 20 · 100 = 8,000,
    // 16/32/16, no end faces. R4h: with holes 5, k R (s² − h²) sin 90° = 6,000, 32/64/32.
    assert_loft(
        "R4r",
        &lofted(&faces(&ring(None)), true, true),
        8000.0,
        1e-12,
        (16, 32, 16),
    );
    assert_loft(
        "R4h",
        &lofted(&faces(&ring(Some(5.0))), true, true),
        6000.0,
        1e-12,
        (32, 64, 32),
    );
}

#[test]
fn sections_out_of_order_are_built_as_occt_builds_them() {
    // L18: squares at 0, 20, then 10, ruled: OCCT's valid 1,000, the loft doubling back over
    // 10 to 20 (2,000 − 1,000). The core refuses it before the kernel (M6.L3's neighbour rule);
    // the kernel builds what it's sent.
    let shapes: Vec<Shape> = [0.0, 20.0, 10.0]
        .into_iter()
        .map(|z| face(level(z), square([0.0; 2], 5.0), vec![]))
        .collect();
    assert_loft(
        "L18",
        &lofted(&faces(&shapes), true, false),
        1000.0,
        1e-12,
        (10, 20, 12),
    );
}

fn refusal(sections: &[LoftPart], ruled: bool, closed: bool) -> Refusal {
    match loft(sections, ruled, closed) {
        Ok(_) => panic!("built"),
        Err(e) => e.refusal().clone(),
    }
}

fn invalid(message: &str) -> Refusal {
    Refusal::InvalidParameter {
        parameter: "sections".to_owned(),
        message: message.to_owned(),
    }
}

#[test]
fn each_value_the_request_refuses_is_refused_before_occt() {
    let shapes: Vec<Shape> = [0.0, 10.0, 20.0]
        .into_iter()
        .map(|z| face(level(z), square([0.0; 2], 5.0), vec![]))
        .collect();
    let [a, b, c] = [0, 1, 2].map(|k| LoftPart::Face(&shapes[k]));
    let p = |z: f64| LoftPart::Point([0.0, 0.0, z]);
    let said = |r: Refusal| match r {
        Refusal::InvalidParameter { parameter, message } => (parameter, message),
        other => panic!("{other:?}"),
    };
    let cases: [(Vec<LoftPart>, bool, bool, &str, &str); 6] = [
        (
            vec![a],
            true,
            false,
            "sections",
            "a loft takes two sections or more",
        ),
        (
            vec![a, b],
            true,
            true,
            "closed",
            "a closed loft takes three sections or more",
        ),
        (
            vec![a, b, c],
            false,
            true,
            "ruled",
            "a closed loft must be ruled",
        ),
        (
            vec![a, p(5.0), b],
            true,
            false,
            "sections",
            "section 1 is a point between two others",
        ),
        (
            vec![p(-5.0), a, b],
            true,
            true,
            "sections",
            "section 0 is a point in a closed loft",
        ),
        (
            vec![p(0.0), p(1.0)],
            true,
            false,
            "sections",
            "every section is a point",
        ),
    ];
    for (sections, ruled, closed, parameter, message) in cases {
        let (got_parameter, got_message) = said(refusal(&sections, ruled, closed));
        assert_eq!(
            (got_parameter.as_str(), got_message.as_str()),
            (parameter, message)
        );
    }
    // A coordinate not finite hangs OCCT's loft (M6.L1's break-it probe): refused first, as
    // is one past a kilometre.
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e7] {
        let (parameter, message) = said(refusal(
            &[a, LoftPart::Point([0.0, bad, 10.0])],
            true,
            false,
        ));
        assert_eq!(parameter, "sections");
        assert!(message.starts_with("section 1's point"), "{message}");
    }
}

#[test]
fn sections_that_dont_match_are_refused_by_what_the_bridge_measured() {
    let square_at = |z: f64| face(level(z), square([0.0; 2], 5.0), vec![]);
    let (s0, s1) = (square_at(0.0), square_at(10.0));
    let triangle = face(
        level(10.0),
        polygon(&[[-5.0, -5.0], [5.0, -5.0], [0.0, 5.0]]),
        vec![],
    );
    let holed = face(
        level(10.0),
        square([0.0; 2], 5.0),
        vec![square_hole([0.0; 2], 2.0)],
    );
    let two_holes = face(
        level(0.0),
        square([0.0; 2], 5.0),
        vec![circle([-2.5, 0.0], 1.0), circle([2.5, 0.0], 1.0)],
    );
    let two_regions = make_faces(&FaceRegions {
        plane: level(10.0),
        regions: vec![
            Region {
                outer: square([0.0; 2], 2.0),
                holes: vec![],
            },
            Region {
                outer: square([10.0, 0.0], 2.0),
                holes: vec![],
            },
        ],
    })
    .unwrap()
    .shape;
    let solid = make_box(10.0, 10.0, 10.0).unwrap();
    let f = LoftPart::Face;
    let cases = [
        (
            vec![f(&s0), f(&triangle)],
            "section 1's outer loop has 3 edges, not 4",
        ),
        (vec![f(&s0), f(&holed)], "section 1 has 1 holes, not 0"),
        (vec![f(&holed), f(&s0)], "section 1 has 0 holes, not 1"),
        (
            vec![f(&two_holes), f(&s1)],
            "section 0 has 2 holes; a loft takes at most one",
        ),
        (vec![f(&s0), f(&two_regions)], "section 1 isn't one face"),
        (vec![f(&solid), f(&s1)], "section 0 isn't one face"),
        (
            vec![f(&holed), LoftPart::Point([0.0, 0.0, 30.0])],
            "a point section with sections that have a hole",
        ),
    ];
    for (sections, message) in cases {
        assert_eq!(refusal(&sections, true, false), invalid(message));
    }
}

#[test]
fn what_occt_fails_comes_back_as_data() {
    // The stress test's D1 and D2: a point on the square's corner, and the square twice, each
    // not done, OCCT's flag cleared after its own caught error (status Done).
    let s0 = face(level(0.0), square([0.0; 2], 5.0), vec![]);
    let again = face(level(0.0), square([0.0; 2], 5.0), vec![]);
    let not_done = Refusal::LoftNotDone {
        chain: 0,
        status: LoftStatus::Done,
    };
    assert_eq!(
        refusal(
            &[LoftPart::Face(&s0), LoftPart::Point([5.0, -5.0, 0.0])],
            true,
            false
        ),
        not_done
    );
    assert_eq!(
        refusal(&[LoftPart::Face(&s0), LoftPart::Face(&again)], true, false),
        not_done
    );
    // Two sections on one plane, the square 10 inside the square 20: valid, of no volume,
    // refused as invalid.
    let wider = face(level(0.0), square([0.0; 2], 10.0), vec![]);
    assert_eq!(
        refusal(&[LoftPart::Face(&s0), LoftPart::Face(&wider)], true, false),
        Refusal::ResultInvalid {
            operation: Operation::Loft,
            edges: Vec::new(),
        }
    );
}

/// A saddle: FreeCAD 1.1.3's `Part.BezierSurface()` of degree 1 by 1, its poles (5, −5, 0),
/// (5, 5, 2), (−5, 5, 0), and (−5, −5, 2), `toShape()`, written by `exportBrepToString()`. Its
/// one face's loop is four lines through those corners, which lie on no plane: the last is
/// 20 / (3√3), about 3.85, off the plane through the other three.
const SADDLE: &str = r"
CASCADE Topology V1, (c) Matra-Datavision
Locations 0
Curve2ds 4
1 0 0 0 1
1 0 0 1 0
1 1 0 0 1
1 0 1 1 0
Curves 4
6 0 1 5 -5 0  -5 -5 2
6 0 1 5 -5 0  5 5 2
6 0 1 5 5 2  -5 5 0
6 0 1 -5 -5 2  -5 5 0
Polygon3D 0
PolygonOnTriangulations 0
Surfaces 1
8 0 0 1 1 5 -5 0  -5 -5 2
5 5 2  -5 5 0

Triangulations 0

TShapes 10
Ve
1e-07
5 -5 0
0 0

0101101
*
Ve
1e-07
-5 -5 2
0 0

0101101
*
Ed
 1e-07 1 1 0
1  1 0 0 1
2  1 1 0 0 1
0

0101000
+10 0 -9 0 *
Ve
1e-07
5 5 2
0 0

0101101
*
Ed
 1e-07 1 1 0
1  2 0 0 1
2  2 1 0 0 1
0

0101000
+10 0 -7 0 *
Ve
1e-07
-5 5 0
0 0

0101101
*
Ed
 1e-07 1 1 0
1  3 0 0 1
2  3 1 0 0 1
0

0101000
+7 0 -5 0 *
Ed
 1e-07 1 1 0
1  4 0 0 1
2  4 1 0 0 1
0

0101000
+9 0 -5 0 *
Wi

0101100
-8 0 +6 0 +4 0 -3 0 *
Fa
0  1e-07 1 0

1101000
+2 0 *

+1 0
";

#[test]
fn an_end_whose_loop_lies_on_no_plane_is_left_without_its_face_and_refused_as_data() {
    // OCCT faces each end on a plane through its loop or else on a surface all its edges lie
    // on. The saddle's loop lies on no plane, and with its edges' curves on the saddle taken
    // out of its text (each edge's `2` line), its edges share no surface either: four lines in
    // space, the stress test's E1. So OCCT can't face that end of the loft, the first
    // section's or the last's, of the outer loops' chain.
    let lines: Vec<&str> = SADDLE
        .lines()
        .filter(|line| !line.starts_with("2  "))
        .collect();
    assert_eq!(lines.len(), SADDLE.lines().count() - 4);
    let saddle = silico_kernel::from_text_brep(lines.join("\n").as_bytes()).unwrap();
    let below = face(level(-10.0), square([0.0; 2], 5.0), vec![]);
    let above = face(level(10.0), square([0.0; 2], 5.0), vec![]);
    assert_eq!(
        refusal(
            &[LoftPart::Face(&saddle), LoftPart::Face(&above)],
            true,
            false
        ),
        Refusal::LoftNoEndFace { chain: 0 }
    );
    assert_eq!(
        refusal(
            &[LoftPart::Face(&below), LoftPart::Face(&saddle)],
            true,
            false
        ),
        Refusal::LoftNoEndFace { chain: 0 }
    );
    // With those curves, OCCT faces the end on the saddle itself, and the loft is built.
    let whole = silico_kernel::from_text_brep(SADDLE.as_bytes()).unwrap();
    assert!(
        loft(
            &[LoftPart::Face(&whole), LoftPart::Face(&above)],
            true,
            false
        )
        .is_ok()
    );
}

fn edges_of(shape: &Shape) -> Vec<EdgeDescription> {
    describe(shape, ElementKind::Edge, 1, u32::MAX)
        .unwrap()
        .1
        .edges
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() < 1e-7)
}

/// Whether `edge` runs between `a` and `b`, either way.
fn joins(edge: &EdgeDescription, a: [f64; 3], b: [f64; 3]) -> bool {
    (near(edge.start, a) && near(edge.end, b)) || (near(edge.start, b) && near(edge.end, a))
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The face of `shape` on the plane through `a`, `b`, and `c`.
fn face_on(shape: &Shape, a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> u32 {
    let n = cross(sub(b, a), sub(c, a));
    let n = n.map(|v| v / dot(n, n).sqrt());
    face_where(shape, |p| dot(sub(p, a), n).abs() < 1e-6)
}

/// The generated elements of `kind` in a fate, by number.
fn generated(fate: &silico_kernel::ElementFate, kind: ElementKind) -> Vec<u32> {
    fate.generated
        .iter()
        .filter(|r| r.element.kind == kind)
        .map(|r| r.element.index)
        .collect()
}

#[test]
fn a_ruled_lofts_sections_name_the_walls_they_bound() {
    // Squares 10, 20, 10 at 0, 15, 30 (L19), ruled, as the core pairs the worker's history:
    // each section's edge generates the walls it bounds, one for an end section's, two for
    // the middle's (not the whole column, which OCCT's Generated gives); each vertex the side
    // edges from it; each section's edge kept, shared with its walls; the first face modified
    // into the first end face, and the last generating the last.
    let halves = [5.0, 10.0, 5.0];
    let heights = [0.0, 15.0, 30.0];
    let shapes: Vec<Shape> = (0..3)
        .map(|k| face(level(heights[k]), square([0.0; 2], halves[k]), vec![]))
        .collect();
    let built = lofted(&faces(&shapes), true, false);
    assert_loft("L19", &built, 7000.0, 1e-12, (10, 20, 12));
    let history = built.history.checked_loft(true, false).unwrap();
    let corner = |k: usize, i: usize| {
        let p = square_points([0.0; 2], halves[k])[i];
        [p[0], p[1], heights[k]]
    };
    let result_edges = edges_of(&built.shape);
    // The wall of side i (from corner i to i + 1) between sections k and k + 1.
    let wall = |k: usize, i: usize| {
        face_on(
            &built.shape,
            corner(k, i),
            corner(k, (i + 1) % 4),
            corner(k + 1, i),
        )
    };
    for (k, input) in history.inputs.iter().enumerate() {
        let section_edges = edges_of(&shapes[k]);
        assert_eq!(input.edges.len(), 4);
        for (e, fate) in input.edges.iter().enumerate() {
            let side = (0..4)
                .find(|&i| joins(&section_edges[e], corner(k, i), corner(k, (i + 1) % 4)))
                .unwrap();
            let kept = fate.kept.expect("a ruled section's edge is kept") as usize;
            assert!(joins(
                &result_edges[kept - 1],
                corner(k, side),
                corner(k, (side + 1) % 4)
            ));
            let mut want: Vec<u32> = [k.checked_sub(1), (k < 2).then_some(k)]
                .into_iter()
                .flatten()
                .map(|span| wall(span, side))
                .collect();
            want.sort_unstable();
            assert_eq!(
                generated(fate, ElementKind::Face),
                want,
                "section {k} edge {e}"
            );
        }
        let section_vertices = describe(&shapes[k], ElementKind::Vertex, 1, u32::MAX)
            .unwrap()
            .1
            .vertices;
        for (v, fate) in input.vertices.iter().enumerate() {
            let i = (0..4)
                .find(|&i| near(section_vertices[v], corner(k, i)))
                .unwrap();
            let mut ends: Vec<[f64; 3]> = generated(fate, ElementKind::Edge)
                .iter()
                .map(|&e| {
                    let edge = &result_edges[e as usize - 1];
                    if near(edge.start, corner(k, i)) {
                        edge.end
                    } else {
                        edge.start
                    }
                })
                .collect();
            ends.sort_by(|a, b| a[2].total_cmp(&b[2]));
            let want: Vec<[f64; 3]> = [k.checked_sub(1), (k < 2).then_some(k + 1)]
                .into_iter()
                .flatten()
                .map(|j| corner(j, i))
                .collect();
            assert_eq!(ends.len(), want.len(), "section {k} vertex {v}");
            assert!(
                ends.iter().zip(&want).all(|(a, b)| near(*a, *b)),
                "{ends:?} {want:?}"
            );
        }
        let face_fate = &input.faces[0];
        let bottom = face_where(&built.shape, |p| p[2].abs() < 1e-9);
        let top = face_where(&built.shape, |p| (p[2] - 30.0).abs() < 1e-9);
        let modified: Vec<u32> = face_fate.modified.iter().map(|r| r.element.index).collect();
        match k {
            0 => assert_eq!(
                (modified, generated(face_fate, ElementKind::Face)),
                (vec![bottom], vec![])
            ),
            1 => assert_eq!(
                (modified, generated(face_fate, ElementKind::Face)),
                (vec![], vec![])
            ),
            _ => assert_eq!(
                (modified, generated(face_fate, ElementKind::Face)),
                (vec![], vec![top])
            ),
        }
    }
}

#[test]
fn a_ruled_lofts_worker_reports_what_its_sections_keep_and_no_more() {
    // The worker reports facts only (ARCHITECTURE.md, Process model): built ruled, asked so or
    // of two sections however asked, every section edge and vertex is kept, and generates
    // nothing, the walls and side edges each bounds being the core's to read from the
    // result's topology; the faces report their end faces. L19's squares ruled, two of them
    // asked smoothed, a point above two squares, and a closed ring.
    let halves = [5.0, 10.0, 5.0];
    let shapes: Vec<Shape> = (0..3)
        .map(|k| {
            face(
                level([0.0, 15.0, 30.0][k]),
                square([0.0; 2], halves[k]),
                vec![],
            )
        })
        .collect();
    let ring = ring(Some(5.0));
    let cases: Vec<(&str, Vec<LoftPart>, bool, bool)> = vec![
        ("L19", faces(&shapes), true, false),
        ("two asked smoothed", faces(&shapes[..2]), false, false),
        (
            "to a point",
            vec![
                LoftPart::Face(&shapes[0]),
                LoftPart::Face(&shapes[1]),
                LoftPart::Point([0.0, 0.0, 30.0]),
            ],
            true,
            false,
        ),
        ("R4h", faces(&ring), true, true),
    ];
    for (what, parts, ruled, closed) in cases {
        let built = lofted(&parts, ruled, closed);
        for (k, input) in built.history.inputs.iter().enumerate() {
            for fate in input.edges.iter().chain(&input.vertices) {
                assert!(fate.kept.is_some(), "{what}: section {k} keeps its element");
                assert!(
                    fate.modified.is_empty() && fate.generated.is_empty(),
                    "{what}: section {k} reports {fate:?}"
                );
            }
        }
    }
}

#[test]
fn a_smoothed_lofts_end_sections_name_its_one_wall() {
    // L5 smoothed: one B-spline wall through three circles. Every circle generates it and their vertices the one side edge; the first face is modified into the
    // first end face and the last generates the last.
    let shapes: Vec<Shape> = [(0.0, 5.0), (10.0, 10.0), (20.0, 5.0)]
        .into_iter()
        .map(|(z, r)| face(level(z), circle([0.0; 2], r), vec![]))
        .collect();
    let built = lofted(&faces(&shapes), false, false);
    let bottom = face_where(&built.shape, |p| p[2].abs() < 1e-9);
    let top = face_where(&built.shape, |p| (p[2] - 20.0).abs() < 1e-9);
    // Three faces: the wall is the one that's neither end.
    let wall = 1 + 2 + 3 - bottom - top;
    let seam = edges_of(&built.shape)
        .iter()
        .position(|e| joins(e, [5.0, 0.0, 0.0], [5.0, 0.0, 20.0]))
        .map(|i| i as u32 + 1)
        .unwrap();
    for k in [0, 2] {
        let input = &built.history.inputs[k];
        assert_eq!(
            generated(&input.edges[0], ElementKind::Face),
            vec![wall],
            "section {k}"
        );
        assert_eq!(
            generated(&input.vertices[0], ElementKind::Edge),
            vec![seam],
            "section {k}"
        );
    }
    // The middle circle is no element of the result, but OCCT's Generated has it generate
    // the wall and its vertex the side edge, as the ends' do.
    let middle = &built.history.inputs[1];
    assert_eq!(generated(&middle.edges[0], ElementKind::Face), vec![wall]);
    assert_eq!(
        generated(&middle.vertices[0], ElementKind::Edge),
        vec![seam]
    );
    assert!(middle.faces[0].modified.is_empty() && middle.faces[0].generated.is_empty());
    let first = &built.history.inputs[0].faces[0];
    let last = &built.history.inputs[2].faces[0];
    let modified: Vec<u32> = first.modified.iter().map(|r| r.element.index).collect();
    assert_eq!(modified, vec![bottom]);
    assert_eq!(generated(last, ElementKind::Face), vec![top]);
}

/// The core's request for the faces of `outer` and `holes` on `plane`.
fn faces_request(
    plane: SketchPlane,
    outer: Vec<Curve>,
    holes: Vec<Vec<Curve>>,
) -> silico_core::kernel::KernelRequest<silico_core::kernel::BuiltData> {
    silico_core::kernel::KernelRequest::make_faces(&FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    })
    .unwrap()
}

#[test]
fn through_the_worker_the_bytes_are_the_same_everywhere_and_refusals_are_data() {
    use silico_core::ErrorCode;
    use silico_core::kernel::{KernelRequest, LoftSection};
    use silico_core::pool::{KernelPool, Outcome};
    use silico_protocol::Generation;
    use std::time::Duration;
    let mut k = super::kernel::kernel();
    // H2's bored squares at 0, 20, and 40, smoothed and ruled, and L8's cone.
    let bored: Vec<LoftSection> = [0.0, 20.0, 40.0]
        .into_iter()
        .map(|z| {
            let made = k
                .run(faces_request(
                    level(z),
                    square([0.0; 2], 10.0),
                    vec![circle([5.0, 0.0], 2.0)],
                ))
                .unwrap();
            LoftSection::Face(made.shape)
        })
        .collect();
    let base = k
        .run(faces_request(level(0.0), circle([0.0; 2], 5.0), vec![]))
        .unwrap();
    let cone = vec![
        LoftSection::Face(base.shape.clone()),
        LoftSection::Point([0.0, 0.0, 15.0]),
    ];
    let pool = KernelPool::start_workers(
        std::path::Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")),
        1,
    )
    .unwrap();
    let mut other = super::kernel::kernel();
    for (sections, ruled) in [(&bored, false), (&bored, true), (&cone, true)] {
        let request = || KernelRequest::loft(sections, ruled, false).unwrap();
        let first = k.run(request()).unwrap();
        let again = k.run(request()).unwrap();
        let elsewhere = other.run(request()).unwrap();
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
        assert_eq!(first.history.inputs.len(), sections.len());
    }
    // The core refuses what the request's rules refuse of its values before sending.
    let sent = k.requests_sent();
    let three = [bored[0].clone(), bored[1].clone(), bored[2].clone()];
    for (sections, ruled, closed, parameter) in [
        (&three[..1], true, false, "sections"),
        (&three[..], false, true, "ruled"),
        (&three[..2], true, true, "closed"),
    ] {
        let Err(error) = KernelRequest::loft(sections, ruled, closed) else {
            panic!("sent");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some(parameter));
    }
    for bad in [f64::NAN, f64::INFINITY] {
        let sections = [cone[0].clone(), LoftSection::Point([0.0, 0.0, bad])];
        let Err(error) = KernelRequest::loft(&sections, true, false) else {
            panic!("sent");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
    }
    assert_eq!(k.requests_sent(), sent);
    // What the worker refuses of the sections comes back as data, and the worker stays.
    let error = k
        .loft(&[cone[0].clone(), bored[0].clone()], true, false)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections"));
    assert!(
        error
            .message()
            .contains("section 1's outer loop has 4 edges, not 1"),
        "{}",
        error.message()
    );
    assert!(k.loft(&cone, true, false).is_ok());
}

// Through the core's matching (decision 3(a), `silico_core::loft`): sections as the profile
// gives them, matched and cut by the core, made into faces, and lofted.

use silico_core::document::ElementId;
use silico_core::loft::{LoopCurve, Matched, Section, match_sections};

fn element(prefix: char, n: usize) -> ElementId {
    ElementId::new(&format!("{prefix}{n:07}")).unwrap()
}

/// The profile's loop of lines through `points`, counter-clockwise, its points numbered from
/// `first` in order and walked from the one at `start`.
fn drawn(points: &[[f64; 2]], first: usize, start: usize) -> Vec<LoopCurve> {
    let m = points.len();
    let mut curves: Vec<LoopCurve> = (0..m)
        .map(|i| LoopCurve {
            id: element('n', first + i),
            ends: Some([element('p', first + i), element('p', first + (i + 1) % m)]),
            sent: Curve::Line {
                start: points[i],
                end: points[(i + 1) % m],
            },
        })
        .collect();
    curves.rotate_left(start);
    curves
}

fn drawn_circle(center: [f64; 2], radius: f64, n: usize) -> Vec<LoopCurve> {
    vec![LoopCurve {
        id: element('c', n),
        ends: None,
        sent: Curve::Circle { center, radius },
    }]
}

fn on(plane: SketchPlane, outer: Vec<LoopCurve>) -> Section {
    Section::Face {
        plane,
        outer,
        hole: None,
    }
}

/// The square of side 10 turned `turn` radians, a corner at `turn` + 45°.
fn turned_square(turn: f64) -> Vec<[f64; 2]> {
    (0..4)
        .map(|k| {
            let a = turn + PI / 4.0 + PI / 2.0 * f64::from(k);
            [5.0 * SQRT_2 * libm::cos(a), 5.0 * SQRT_2 * libm::sin(a)]
        })
        .collect()
}

/// `sections` matched by the core, made, and lofted.
fn matched_loft(sections: &[Section], ruled: bool, closed: bool) -> Built {
    let matched = match_sections(sections).unwrap();
    let shapes: Vec<Option<Shape>> = matched
        .iter()
        .map(|m| match m {
            Matched::Face { regions, .. } => Some(make_faces(regions).unwrap().shape),
            Matched::Point(_) => None,
        })
        .collect();
    let parts: Vec<LoftPart> = matched
        .iter()
        .zip(&shapes)
        .map(|(m, shape)| match (m, shape) {
            (_, Some(shape)) => LoftPart::Face(shape),
            (Matched::Point(p), None) => LoftPart::Point(*p),
            _ => unreachable!(),
        })
        .collect();
    lofted(&parts, ruled, closed)
}

#[test]
fn a_square_to_a_circle_is_cut_by_the_cores_matching_from_every_start() {
    // L6, the square 10 turned and the circle r 5 20 above (or the circle first), from each
    // start of the square: the circle cut at its vertex and the corners' angles, the side its
    // vertex's ray meets cut there. Five walls, 7/15/10, at the values docs/ports/loft.md §2
    // and §8 have by Simpson's rule (exact for ruled sections): 1,790.307137 at 10°,
    // 1,789.500746 at 30°, 1,789.676352 at 39°, and 1,789.759034 at 40°. At 45° the vertex's
    // ray meets a corner: four walls, (20/3)(100 + 25π + 200√2/π), 6/12/8; and so to within
    // 1.5e-8 rad of 45°, the columns' points 7.5e-8 apart on the circle, while at 3e-8 and
    // 1e-7 rad short of it there are five again.
    let four = (20.0 / 3.0) * (100.0 + 25.0 * PI + 200.0 * SQRT_2 / PI);
    let cases = [
        (10f64.to_radians(), 1790.307137, (7, 15, 10)),
        (30f64.to_radians(), 1789.500746, (7, 15, 10)),
        (39f64.to_radians(), 1789.676352, (7, 15, 10)),
        (40f64.to_radians(), 1789.759034, (7, 15, 10)),
        (PI / 4.0, four, (6, 12, 8)),
        (PI / 4.0 - 1e-9, four, (6, 12, 8)),
        (PI / 4.0 - 1.5e-8, four, (6, 12, 8)),
        (PI / 4.0 - 3e-8, four, (7, 15, 10)),
        (PI / 4.0 - 1e-7, four, (7, 15, 10)),
    ];
    for (turn, want, counts) in cases {
        for start in 0..4 {
            let square_loop = drawn(&turned_square(turn), 1, start);
            let circle_loop = drawn_circle([0.0; 2], 5.0, 9);
            for circle_first in [false, true] {
                let (a, b) = if circle_first {
                    (circle_loop.clone(), square_loop.clone())
                } else {
                    (square_loop.clone(), circle_loop.clone())
                };
                let built = matched_loft(&[on(level(0.0), a), on(level(20.0), b)], true, false);
                let what = format!(
                    "{} at start {start}, circle first {circle_first}",
                    turn.to_degrees()
                );
                // Five walls a hair from four, short of 45°, have about its volume.
                assert_loft(&what, &built, want, 1e-9, counts);
            }
        }
    }
}

#[test]
fn the_cores_matching_builds_the_rest_of_its_hand_values() {
    // L1: TestLoft's unit squares on XY and XZ, each from every start: 1 every time.
    let unit = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let upright = [[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
    for a in 0..4 {
        for b in 0..4 {
            let sections = [
                on(SketchPlane::Xy, drawn(&unit, 1, a)),
                on(SketchPlane::Xz, drawn(&upright, 5, b)),
            ];
            for ruled in [true, false] {
                let built = matched_loft(&sections, ruled, false);
                assert_loft(
                    &format!("L1 from {a} and {b}"),
                    &built,
                    1.0,
                    1e-12,
                    (6, 12, 8),
                );
            }
        }
    }
    // P2: the square, the square turned 45° 20 above, and a point 10 above that, ruled: its
    // squares matched as L7 alone, (1,000/3)(4 + √2) + 1,000/3, 9/16/9.
    let sections = [
        on(level(0.0), drawn(&turned_square(0.0), 1, 0)),
        on(level(20.0), drawn(&turned_square(PI / 4.0), 5, 0)),
        Section::Point([0.0, 0.0, 30.0]),
    ];
    let p2 = matched_loft(&sections, true, false);
    assert_loft(
        "P2",
        &p2,
        (1000.0 / 3.0) * (4.0 + SQRT_2) + 1000.0 / 3.0,
        1e-12,
        (9, 16, 9),
    );
    // L7's twist, counter-clockwise about the loft: the side edge from (5, −5, 0) ends at
    // (5√2, 0, 20), however the top square is drawn.
    for start in 0..4 {
        let built = matched_loft(
            &[
                on(level(0.0), drawn(&turned_square(0.0), 1, 0)),
                on(level(20.0), drawn(&turned_square(PI / 4.0), 5, start)),
            ],
            true,
            false,
        );
        assert_loft(
            "L7",
            &built,
            (1000.0 / 3.0) * (4.0 + SQRT_2),
            1e-12,
            (6, 12, 8),
        );
        assert!(
            edges_of(&built.shape).iter().any(|e| joins(
                e,
                [5.0, -5.0, 0.0],
                [5.0 * SQRT_2, 0.0, 20.0]
            )),
            "L7 from {start}"
        );
    }
    // Circle r 5, the square turned 10°, circle r 5, at 0, 10, 20, ruled: two L6 halves 10
    // high, 1,790.307137 (the two cuts' columns through every section), 12/25/15.
    let built = matched_loft(
        &[
            on(level(0.0), drawn_circle([0.0; 2], 5.0, 1)),
            on(level(10.0), drawn(&turned_square(10f64.to_radians()), 2, 0)),
            on(level(20.0), drawn_circle([0.0; 2], 5.0, 9)),
        ],
        true,
        false,
    );
    assert_loft(
        "circle, square, circle",
        &built,
        1790.307137,
        1e-9,
        (12, 25, 15),
    );
    // L17: the triangle and the hexagon, circumradius 5, 10 apart, the triangle cut by the
    // hexagon's corners' rays: 1,125√3/4, 8/18/12.
    let corners = |n: u32, first: f64| -> Vec<[f64; 2]> {
        (0..n)
            .map(|k| {
                let a = (first + 360.0 / f64::from(n) * f64::from(k)).to_radians();
                [5.0 * libm::cos(a), 5.0 * libm::sin(a)]
            })
            .collect()
    };
    let built = matched_loft(
        &[
            on(level(0.0), drawn(&corners(3, 90.0), 1, 0)),
            on(level(10.0), drawn(&corners(6, 30.0), 4, 0)),
        ],
        true,
        false,
    );
    assert_loft("L17", &built, 1125.0 * 3f64.sqrt() / 4.0, 1e-9, (8, 18, 12));
    // L10 ruled: TestLoft's four circles r 10, 40 from z, on XZ and YZ as FreeCAD's sketches
    // lie, closed: each cut outward and inward, 16,000π (FreeCAD 50,265.482521), 8/16/8.
    let ring: Vec<Section> = [
        (SketchPlane::Xz, [40.0, 0.0]),
        (SketchPlane::Yz, [40.0, 0.0]),
        (SketchPlane::Xz, [-40.0, 0.0]),
        (SketchPlane::Yz, [-40.0, 0.0]),
    ]
    .into_iter()
    .enumerate()
    .map(|(k, (plane, center))| on(plane, drawn_circle(center, 10.0, k + 1)))
    .collect();
    let built = matched_loft(&ring, true, true);
    assert_loft("L10 ruled", &built, 16000.0 * PI, 1e-6, (8, 16, 8));
    let s = summarize(&built.shape).unwrap();
    assert_close("L10 ruled, FreeCAD's", s.volume, 50265.482521, 1e-9);
}

#[test]
fn holes_and_reversed_planes_through_the_cores_matching() {
    let holed = |plane: SketchPlane, h: f64, hole: Vec<LoopCurve>| Section::Face {
        plane,
        outer: drawn(
            &turned_square(0.0)
                .iter()
                .map(|p| p.map(|c| c * h / 5.0))
                .collect::<Vec<_>>(),
            1,
            0,
        ),
        hole: Some(hole),
    };
    // H2: squares 20 at 0, 20, 40, each with the bore r 2 at (5, 0) (a hole as the profile
    // gives one: clockwise, here a circle): 16,000 − 160π, 12/25/15.
    let sections: Vec<Section> = [0.0, 20.0, 40.0]
        .into_iter()
        .enumerate()
        .map(|(k, z)| holed(level(z), 10.0, drawn_circle([5.0, 0.0], 2.0, 10 + k)))
        .collect();
    let built = matched_loft(&sections, true, false);
    assert_loft("H2", &built, 16000.0 - 160.0 * PI, 1e-6, (12, 25, 15));
    // L9: the annulus r 20 and 12.5 to r 7.5 and 4, 20 apart: 2,560π, 4/6/4.
    let annulus = |z: f64, r: f64, hole: f64, n: usize| Section::Face {
        plane: level(z),
        outer: drawn_circle([0.0; 2], r, n),
        hole: Some(drawn_circle([0.0; 2], hole, n + 1)),
    };
    let built = matched_loft(
        &[annulus(0.0, 20.0, 12.5, 1), annulus(20.0, 7.5, 4.0, 3)],
        true,
        false,
    );
    assert_loft("L9", &built, 2560.0 * PI, 1e-6, (4, 6, 4));
    // L3 with the second sketch's plane reversed (its x reversed, its normal down): sent on a
    // frame along the loft, 7,000, corner to corner, each side edge from (±5, ±5, 0) to
    // (±10, ±10, 30).
    let down = frame([0.0, 0.0, 30.0], X.map(|c| -c), Y);
    let built = matched_loft(
        &[
            on(level(0.0), drawn(&turned_square(0.0), 1, 0)),
            on(
                down,
                drawn(
                    &turned_square(0.0)
                        .iter()
                        .map(|p| p.map(|c| 2.0 * c))
                        .collect::<Vec<_>>(),
                    5,
                    2,
                ),
            ),
        ],
        true,
        false,
    );
    assert_loft("L3 reversed", &built, 7000.0, 1e-12, (6, 12, 8));
    let edges = edges_of(&built.shape);
    for (x, y) in [(5.0, 5.0), (-5.0, 5.0), (-5.0, -5.0), (5.0, -5.0)] {
        assert!(
            edges
                .iter()
                .any(|e| joins(e, [x, y, 0.0], [2.0 * x, 2.0 * y, 30.0])),
            "from ({x}, {y})"
        );
    }
}

#[test]
fn square_holes_drawn_from_another_corner_loft_to_a_prism() {
    // A square 20 with a square hole of side 4, to the same 20 above, its hole drawn from
    // each corner in turn (both clockwise): matched corner to corner, the prism 20 (400 − 16)
    // = 7,680, 10/24/16. Sent as drawn, the hole twists a quarter turn, its volume
    // (20/6)(16 + 4 · 8 + 16) = 213.33 for 320, the solid 7,786.67.
    let hole = [[2.0, 2.0], [2.0, -2.0], [-2.0, -2.0], [-2.0, 2.0]];
    let outer = [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
    for j in 0..4 {
        let sections = [
            Section::Face {
                plane: level(0.0),
                outer: drawn(&outer, 1, 0),
                hole: Some(drawn(&hole, 11, 0)),
            },
            Section::Face {
                plane: level(20.0),
                outer: drawn(&outer, 21, 0),
                hole: Some(drawn(&hole, 31, j)),
            },
        ];
        let built = matched_loft(&sections, true, false);
        assert_loft(
            &format!("hole from {j}"),
            &built,
            7680.0,
            1e-9,
            (10, 24, 16),
        );
    }
}

#[test]
fn a_shell_logs_each_offset_face_measured_past_its_surfaces_end_and_no_other() {
    // P15-H: the barrel (L5 smoothed, circles r 5, 10, 5), its top removed and shelled 4
    // inside, has its wall's offset carried past the patch's end to the top's plane, so its
    // wall is logged, at debug, as measured past its surface's end; a box's planes have no
    // ends, so its shell logs no face.
    const PAST: &str = "an offset face's points measured past its face's surface's end";
    let shapes: Vec<Shape> = [(0.0, 5.0), (10.0, 10.0), (20.0, 5.0)]
        .into_iter()
        .map(|(z, r)| face(level(z), circle([0.0; 2], r), vec![]))
        .collect();
    let barrel = lofted(&faces(&shapes), false, false).shape;
    let top = face_where(&barrel, |p| (p[2] - 20.0).abs() < 1e-9);
    let bottom = face_where(&barrel, |p| p[2].abs() < 1e-9);
    let wall = 1 + 2 + 3 - bottom - top;
    let (built, logged) = super::logs::logged_of(tracing::Level::DEBUG, || {
        silico_kernel::thick_solid(&barrel, &[top], -4.0, silico_protocol::ThickJoin::Arc)
    });
    assert!(built.is_ok(), "{:?}", built.err());
    let lines: Vec<&str> = logged.lines().filter(|l| l.contains(PAST)).collect();
    assert_eq!(lines.len(), 1, "{logged}");
    assert!(lines[0].contains(&format!("face={wall} ")), "{logged}");
    // Not every point: the wall's middle, at the middle of its UV bounds, has its nearest
    // point on the barrel's patch inside it, so only the samples carried past the patch's
    // end are counted past it (a test that every point lies on an end would count them all).
    // By hand: the offset wall is sampled at its middle and at each of its four edges' ends
    // and middle (its bottom circle, its top circle, and its seam twice), 1 + 4 · 3 = 13;
    // past the patch's end, at z = 20, are the top circle's three and each seam's top end,
    // 3 + 2 = 5 (its bottom, at the bottom's offset z = 4, lies inside the patch).
    let field = |name: &str| -> u32 {
        let at = lines[0].find(&format!("{name}=")).unwrap() + name.len() + 1;
        lines[0][at..]
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap()
            .parse()
            .unwrap()
    };
    let (past_end, samples) = (field("past_end"), field("samples"));
    assert!(past_end < samples, "{logged}");
    assert_eq!((past_end, samples), (5, 13), "{logged}");
    let cube = make_box(20.0, 20.0, 20.0).unwrap();
    let (built, logged) = super::logs::logged_of(tracing::Level::DEBUG, || {
        silico_kernel::thick_solid(&cube, &[6], -1.0, silico_protocol::ThickJoin::Arc)
    });
    assert!(built.is_ok(), "{:?}", built.err());
    assert!(!logged.contains(PAST), "{logged}");
}
