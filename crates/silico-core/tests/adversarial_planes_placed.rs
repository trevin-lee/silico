//! break-it on Planes 2, construction planes placed by the rebuild
//! (docs/ports/construction-planes.md, sections 7.3, 7.4, 7.5, and 7.8), on the fake kernel
//! with its descriptions forged (`answer_instead`), so each reference's geometry sits exactly
//! where a test needs it: a hinge a hair either side of the crossing sine (1e-7); three
//! points a hair either side of coincidence and of the least height (1e-7 mm); a plane
//! square to a line at its ends, and to a whole circle, a circle running clockwise, a
//! quarter arc, and an arc whose ends are within 1e-7 mm; a sketch's x a hair off a tilted
//! plane's normal; a sketch on a plane offset 0 from a tilted face against a sketch on the
//! face; a mirror about a plane on a tilted face; a tower of planes on planes on faces
//! rebuilt with its solids described in either order; a chain of element-naming planes
//! each on a plane that names none, placed in the same look; a plane whose
//! face is in a box that failed; and, through a session, a mirror's plane moved by
//! `set_field`, flipped, and moved inside a transaction rolled back, and a sketch added
//! without its x on a plane `set_field` turned inside a transaction.
//!
//! Every expected value is worked by hand from the forged geometry (section 7.3's formulas:
//! n and d of each method, the frame's origin n·d, x the token projected, y = n × x), written
//! as literals or closed forms (√3), never through the code's own arithmetic. A unit
//! vector's components are held within 4ε, an offset or an origin's component within 4ε
//! times the sum of the absolute terms it's computed from (section 7.8).

use super::model::{WAIT, promptly};
use super::sweeps::{TEN, box_at, checked_document, document, id, pad, rectangle, rectangles};

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use silico_core::ErrorCode;
use silico_core::cache::Cache;
use silico_core::command::{Call, Sessions};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{Op, Primitive};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::sketch::SketchSolver;
use silico_protocol::{Axis, Description, EdgeCurve, EdgeDescription, Placement, Reply, Surface};

const EPS4: f64 = 4.0 * f64::EPSILON;
const SQRT3: f64 = 1.732_050_807_568_877_2;
/// sin and cos of 22.5°.
const SIN: f64 = 0.382_683_432_365_089_8;
const COS: f64 = 0.923_879_532_511_286_7;

// ---------------------------------------------------------------------------------------
// The fake, its boxes' descriptions forged.

type Forge = Box<dyn Fn(&mut Description) + Send + Sync>;
type Matcher = Box<dyn Fn(&Op) -> bool + Send + Sync>;

/// Whether `op` describes a box `length` long (placed or not): the fake writes a box as
/// `box(length, width, height)`, and a placed one as `translate(box(...), x, y, z)`.
fn describes_box(op: &Op, length: f64) -> bool {
    let Op::DescribeAll { shape } = op else {
        return false;
    };
    FakeKernel::describe(shape).is_some_and(|made| {
        let bare = format!("box({length}, ");
        made.starts_with(&bare) || made.starts_with(&format!("translate({bare}"))
    })
}

/// Whether `op` describes a pad's solid made on its own: the fake writes it `prism(...)`.
fn describes_prism(op: &Op) -> bool {
    let Op::DescribeAll { shape } = op else {
        return false;
    };
    FakeKernel::describe(shape).is_some_and(|made| made.starts_with("prism("))
}

/// The fake, each shape a rule matches described as the fake describes it and then as the
/// rule's forge changes it; every other shape as the fake's own.
fn forging(rules: Vec<(Matcher, Forge)>) -> FakeKernel {
    let kernel = FakeKernel::new(2).unwrap();
    kernel.answer_instead(move |op| {
        let Op::DescribeAll { shape } = op else {
            return None;
        };
        let (_, forge) = rules.iter().find(|(matches, _)| matches(op))?;
        let mut description = FakeKernel::described(shape)?;
        forge(&mut description);
        Some(Reply::DescribedAll(description))
    });
    kernel
}

/// A forging rule: boxes `length` long, changed by `forge`.
fn rule(length: f64, forge: impl Fn(&mut Description) + Send + Sync + 'static) -> (Matcher, Forge) {
    (
        Box::new(move |op: &Op| describes_box(op, length)),
        Box::new(forge),
    )
}

/// A forging rule: every pad's solid made on its own, changed by `forge`.
fn prisms(forge: impl Fn(&mut Description) + Send + Sync + 'static) -> (Matcher, Forge) {
    (Box::new(describes_prism), Box::new(forge))
}

fn line(start: [f64; 3], end: [f64; 3], length: f64) -> EdgeDescription {
    EdgeDescription {
        curve: EdgeCurve::Line,
        length,
        start,
        end,
        middle: [0, 1, 2].map(|k| (start[k] + end[k]) / 2.0),
    }
}

fn circle(
    centre: [f64; 3],
    normal: [f64; 3],
    radius: f64,
    start: [f64; 3],
    end: [f64; 3],
    length: f64,
) -> EdgeDescription {
    EdgeDescription {
        curve: EdgeCurve::Circle {
            axis: Axis {
                origin: centre,
                direction: normal,
            },
            radius,
        },
        length,
        start,
        end,
        middle: start,
    }
}

fn planar(description: &mut Description, face: usize, normal: [f64; 3], location: [f64; 3]) {
    description.faces[face - 1].surface = Surface::Plane { normal, location };
}

fn engine(kernel: FakeKernel) -> Recompute<FakeKernel> {
    Recompute::new(kernel).with_sketches(FakeSketches::new())
}

fn strs(features: &[String]) -> Vec<&str> {
    features.iter().map(String::as_str).collect()
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    match engine
        .start(checked_document(&strs(features)))
        .wait_timeout(WAIT)
    {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish in {WAIT:?}"),
    }
}

// ---------------------------------------------------------------------------------------
// Documents.

/// A box `id` `length` long, 1 × 1, at the origin.
fn boxed(id: &str, length: f64) -> String {
    box_at(id, [0.0, 0.0, 0.0], length, 1.0, 1.0)
}

/// A plane `id` of `method`'s object, flipped if `reversed`.
fn plane(id: &str, method: &str, reversed: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": {reversed}}}"#
    )
}

fn offset(id: &str, from: &str, distance: &str) -> String {
    plane(
        id,
        &format!(r#"{{"type": "offset", "from": "{from}", "distance": {distance}}}"#),
        false,
    )
}

fn angled(id: &str, from: &str, hinge: &str, angle: &str) -> String {
    plane(
        id,
        &format!(r#"{{"type": "angle", "from": "{from}", "hinge": "{hinge}", "angle": {angle}}}"#),
        false,
    )
}

fn square_to(id: &str, edge: &str, at: &str) -> String {
    plane(
        id,
        &format!(r#"{{"type": "normal_to_edge", "edge": "{edge}", "at": {at}}}"#),
        false,
    )
}

fn three(id: &str, points: [&str; 3]) -> String {
    plane(
        id,
        &format!(
            r#"{{"type": "three_points", "points": ["{}", "{}", "{}"]}}"#,
            points[0], points[1], points[2]
        ),
        false,
    )
}

/// A 4 × 2 rectangle from (1, 1), sketch `id`, on the plane object `plane` (its text).
fn sketch_on(id: &str, plane: &str) -> String {
    rectangle(id, "xy", [1.0, 1.0], 4.0, 2.0)
        .replace(r#""plane": "xy""#, &format!(r#""plane": {plane}"#))
}

fn on_plane(feature: &str, x: &str, reversed: bool) -> String {
    format!(r#"{{"feature": "{feature}", "x": "{x}", "reversed": {reversed}}}"#)
}

fn on_face(face: &str, x: &str, reversed: bool) -> String {
    format!(r#"{{"face": "{face}", "x": "{x}", "reversed": {reversed}}}"#)
}

fn mirror(id: &str, base: &str, about: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "mirror", "v": 1, "name": "Mirror", "base": "{base}", "copies": {{"type": "solid"}}, "plane": "{about}"}}"#
    )
}

/// The `n`th ID with `prefix`: `prefix` then `n` in seven of the ID alphabet's digits.
fn nth_id(prefix: char, n: usize) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut digits = [b'0'; 7];
    let mut k = n;
    for digit in digits.iter_mut().rev() {
        *digit = ALPHABET[k % 32];
        k /= 32;
    }
    format!("{prefix}{}", std::str::from_utf8(&digits).unwrap())
}

// ---------------------------------------------------------------------------------------
// Checks.

#[track_caller]
fn near(got: f64, want: f64, tolerance: f64, what: &str) {
    assert!(
        (got - want).abs() <= tolerance,
        "{what}: {got:e} against {want:e} (off {:e}, past {tolerance:e})",
        (got - want).abs()
    );
}

#[track_caller]
fn near3(got: [f64; 3], want: [f64; 3], tolerance: f64, what: &str) {
    for k in 0..3 {
        near(got[k], want[k], tolerance, &format!("{what}[{k}]"));
    }
}

/// The plane `plane`'s normal and offset, as the model placed it.
#[track_caller]
fn placed(model: &Model, plane: &str) -> ([f64; 3], f64) {
    let at = model
        .plane(&id(plane))
        .unwrap_or_else(|| panic!("{plane}: {:?}", model.outcome(&id(plane))));
    (at.normal, at.offset)
}

/// The sketch `sketch`'s frame: origin, x, y.
#[track_caller]
fn frame(model: &Model, sketch: &str) -> [[f64; 3]; 3] {
    let f = model
        .frame(&id(sketch))
        .unwrap_or_else(|| panic!("{sketch}: {:?}", model.outcome(&id(sketch))));
    [f.origin, f.x, f.y]
}

#[track_caller]
fn failed(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

#[track_caller]
fn assert_built(model: &Model, feature: &str) {
    assert!(
        matches!(
            model.outcome(&id(feature)),
            Some(FeatureOutcome::Built { .. })
        ),
        "{feature}: {:?}",
        model.outcome(&id(feature))
    );
}

#[track_caller]
fn assert_blocked_on(model: &Model, feature: &str, on: &str) {
    assert_eq!(
        model.outcome(&id(feature)),
        Some(&FeatureOutcome::Blocked { on: id(on) }),
        "{feature}"
    );
}

// ---------------------------------------------------------------------------------------
// The angle method: the hinge's crossing sine at its tolerance.

#[test]
fn a_hinge_a_hair_inside_the_crossing_sine_turns_and_a_hair_outside_is_refused() {
    // The box's Edge1 forged a line from (0, 2, 0) to (10, 2, rise) (its start on xy, so the
    // rise is exactly the double given): its sine across xy is rise / √(100 + rise²), so a
    // rise of 9.99999e-7 crosses by 9.99999e-8 (in), 1e-6 by 1e-7 · (1 − 5e-15) (in: the
    // analytic sine is under 1e-7), 1.00001e-6 by 1.00001e-7 (out). Each one in is squared
    // to +X exactly (h − Z(Z·h) = (10, 0, 0) / len), so the plane is the same whatever the
    // rise: n = cos 30° Z + sin 30° (X × Z) = (0, −1/2, √3/2), d = n · (0, 2, 0) = −1; a
    // sketch's frame on it with x +x: origin n·d = (0, 1/2, −√3/2), x +X, y = n × X =
    // (0, √3/2, 1/2). One out is refused on
    // method.hinge, naming the edge, at asin(1.00001e-7) = 5.7296e-6°, said to a millionth
    // of a degree, 6e-6°; the sketch on it and its pad blocked on it.
    let mut first: Option<([f64; 3], f64)> = None;
    for (rise, crosses) in [
        (0.0, false),
        (9.99999e-7, false),
        (-9.99999e-7, false),
        (1e-6, false),
        (1.00001e-6, true),
        (-1.00001e-6, true),
    ] {
        let kernel = forging(vec![rule(7.0, move |d: &mut Description| {
            d.edges[0] = line([0.0, 2.0, 0.0], [10.0, 2.0, rise], 10.0);
        })]);
        let engine = engine(kernel);
        let features = [
            boxed("b0000001", 7.0),
            angled("w0000001", "xy", "b0000001.box.Edge1", "30"),
            sketch_on("s0000001", &on_plane("w0000001", "+x", false)),
            pad("p0000001", None, "s0000001", TEN),
        ];
        let model = published(&engine, &features);
        if crosses {
            let error = failed(&model, "w0000001");
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{rise}");
            assert_eq!(error.feature(), Some("w0000001"));
            assert_eq!(error.parameter(), Some("method.hinge"));
            assert_eq!(error.elements(), ["b0000001.box.Edge1"]);
            assert_eq!(
                error.message(),
                "plane w0000001's hinge crosses its plane at 6e-6°: a hinge must lie in the plane it's measured from or run parallel to it"
            );
            assert_blocked_on(&model, "s0000001", "w0000001");
            assert_blocked_on(&model, "p0000001", "w0000001");
            continue;
        }
        let (n, d) = placed(&model, "w0000001");
        near3(n, [0.0, -0.5, SQRT3 / 2.0], EPS4, &format!("n at {rise}"));
        near(d, -1.0, EPS4 * 1.0, &format!("d at {rise}"));
        // The same bits whatever the rise: the hinge squared is +X exactly.
        match first {
            None => first = Some((n, d)),
            Some(was) => assert_eq!((n, d), was, "{rise}"),
        }
        let [o, x, y] = frame(&model, "s0000001");
        near3(o, [0.0, 0.5, -SQRT3 / 2.0], EPS4 * 1.0, "origin");
        near3(x, [1.0, 0.0, 0.0], EPS4, "x");
        near3(y, [0.0, SQRT3 / 2.0, 0.5], EPS4, "y");
        assert_built(&model, "p0000001");
    }
}

#[test]
fn a_hinge_parallel_to_its_plane_a_hair_above_it_moves_the_plane_to_the_hinges_line() {
    // A hinge 3 off along y and 1e-6 above xy, parallel to it: the plane holds the hinge's
    // line (SolidWorks' "moves to the parallel line"), so d = n · (0, 3, 1e-6) =
    // −3/2 + 1e-6 · √3/2 at 30°; at 0° it's the plane through the hinge parallel to xy,
    // z = 1e-6.
    let kernel = forging(vec![rule(7.0, |d: &mut Description| {
        d.edges[0] = line([0.0, 3.0, 1e-6], [10.0, 3.0, 1e-6], 10.0);
    })]);
    let engine = engine(kernel);
    let features = [
        boxed("b0000001", 7.0),
        angled("w0000001", "xy", "b0000001.box.Edge1", "30"),
        angled("w0000002", "xy", "b0000001.box.Edge1", "0"),
    ];
    let model = published(&engine, &features);
    let (n, d) = placed(&model, "w0000001");
    near3(n, [0.0, -0.5, SQRT3 / 2.0], EPS4, "n");
    near(d, -1.5 + 1e-6 * SQRT3 / 2.0, EPS4 * 1.5, "d");
    assert_eq!(placed(&model, "w0000002"), ([0.0, 0.0, 1.0], 1e-6));
}

// ---------------------------------------------------------------------------------------
// Three points: coincidence and the least height at their tolerance.

/// The box's Vertex1 to Vertex3 forged at `points`.
fn three_vertices(points: [[f64; 3]; 3]) -> FakeKernel {
    forging(vec![rule(7.0, move |d: &mut Description| {
        d.vertices[..3].copy_from_slice(&points);
    })])
}

const V: [&str; 3] = [
    "b0000001.box.Vertex1",
    "b0000001.box.Vertex2",
    "b0000001.box.Vertex3",
];

#[test]
fn three_points_a_hair_either_side_of_the_least_height_are_placed_or_refused() {
    // (0, 0, 0), (10, 0, 0), (20, y, 0): twice the area 10y over the longest side
    // √(400 + y²) ≈ 20, a least height of y / 2. y = 2.0000004e-7 is 1.0000002e-7 high,
    // taken: n = (10, 0, 0) × (20, y, 0) = (0, 0, 10y), +Z, d 0, exactly. y = 1.9999996e-7
    // is 9.999998e-8 high, refused on method.points naming all three.
    for (y, taken) in [
        (2.0000004e-7, true),
        (1.9999996e-7, false),
        (-1.9999996e-7, false),
    ] {
        let engine = engine(three_vertices([
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [20.0, y, 0.0],
        ]));
        let model = published(&engine, &[boxed("b0000001", 7.0), three("w0000001", V)]);
        if taken {
            assert_eq!(placed(&model, "w0000001"), ([0.0, 0.0, 1.0], 0.0), "{y}");
            continue;
        }
        let error = failed(&model, "w0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{y}");
        assert_eq!(error.parameter(), Some("method.points"));
        assert_eq!(error.elements(), V);
        assert!(
            error.message().starts_with(
                "plane w0000001's three points lie on one line: the triangle they make is "
            ),
            "{}",
            error.message()
        );
    }
}

#[test]
fn two_points_exactly_the_tolerance_apart_are_one_place_and_a_hair_more_make_a_plane() {
    // (0, 0, 0), (a, 0, 0), (0, 5, 0): a = 1e-7 is within the tolerance (at most 1e-7),
    // refused as one place naming the first two; a = 1.0000002e-7 isn't, and its least
    // height, 5a / √(25 + a²) = a · (1 − 2e-16), is past 1e-7 too: the plane z = 0, +Z.
    // Coincidence is checked first: (0, 0, 0), (1e-7, 0, 0), (2e-7, 0, 0) is refused as
    // one place, not as one line.
    for (a, third, taken) in [
        (1e-7, [0.0, 5.0, 0.0], false),
        (1.0000002e-7, [0.0, 5.0, 0.0], true),
        (1e-7, [2e-7, 0.0, 0.0], false),
    ] {
        let engine = engine(three_vertices([[0.0, 0.0, 0.0], [a, 0.0, 0.0], third]));
        let model = published(&engine, &[boxed("b0000001", 7.0), three("w0000001", V)]);
        if taken {
            assert_eq!(placed(&model, "w0000001"), ([0.0, 0.0, 1.0], 0.0), "{a}");
            continue;
        }
        let error = failed(&model, "w0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some("method.points"));
        assert_eq!(error.elements(), &V[..2]);
        assert_eq!(
            error.message(),
            "plane w0000001's points method.points.0 and method.points.1 are 1e-7 mm apart, within 1e-7 mm: three points make one plane only where no two are at one place"
        );
    }
}

// ---------------------------------------------------------------------------------------
// normal_to_edge: a line's ends, circles and arcs.

#[test]
fn a_plane_square_to_a_line_at_zero_and_one_is_through_its_ends_exactly() {
    // Edge1 from (1, 2, 3) to (1, 2, 13), Edge2 the other way: square to Edge1 at t is
    // n +Z, d = 3 + 10t: 3 and 13 exactly at the ends, 8 at a half; at 1e-9, 3 + 1e-8; at
    // 0.999999999, 13 − 1e-8. Square to Edge2 at 0.25: n −Z through (1, 2, 10.5), d −10.5.
    // A sketch on the plane at 1: its origin (0, 0, 13).
    let kernel = forging(vec![rule(7.0, |d: &mut Description| {
        d.edges[0] = line([1.0, 2.0, 3.0], [1.0, 2.0, 13.0], 10.0);
        d.edges[1] = line([1.0, 2.0, 13.0], [1.0, 2.0, 3.0], 10.0);
    })]);
    let engine = engine(kernel);
    let e1 = "b0000001.box.Edge1";
    let features = [
        boxed("b0000001", 7.0),
        square_to("w0000001", e1, "0"),
        square_to("w0000002", e1, "1"),
        square_to("w0000003", e1, "0.5"),
        square_to("w0000004", e1, "0.000000001"),
        square_to("w0000005", e1, "0.999999999"),
        square_to("w0000006", "b0000001.box.Edge2", "0.25"),
        sketch_on("s0000001", &on_plane("w0000002", "+x", false)),
    ];
    let model = published(&engine, &features);
    let z = [0.0, 0.0, 1.0];
    assert_eq!(placed(&model, "w0000001"), (z, 3.0));
    assert_eq!(placed(&model, "w0000002"), (z, 13.0));
    assert_eq!(placed(&model, "w0000003"), (z, 8.0));
    let (n, d) = placed(&model, "w0000004");
    assert_eq!(n, z);
    near(d, 3.00000001, EPS4 * 3.0, "d at 1e-9");
    let (n, d) = placed(&model, "w0000005");
    assert_eq!(n, z);
    near(d, 12.99999999, EPS4 * 13.0, "d at 0.999999999");
    assert_eq!(placed(&model, "w0000006"), ([0.0, 0.0, -1.0], -10.5));
    assert_eq!(frame(&model, "s0000001")[0], [0.0, 0.0, 13.0]);
}

#[test]
fn a_plane_square_to_whole_circles_and_a_quarter_arc_turns_right_handed_about_each_axis() {
    // Edge1: a whole circle of radius 10 about +Z at the origin, from (10, 0, 0) back to it:
    // at 0.25 the point (0, 10, 0), its tangent Z × (0, 10, 0) = −X, so n −X, d 0; at 0.5
    // the point (−10, 0, 0), tangent −Y, d 0; at 1, back at the start, tangent +Y.
    // Edge2: the same circle about −Z (running clockwise seen from +Z): at 0.25 the point
    // (0, −10, 0), tangent (−Z) × (0, −10, 0) = −X, n −X, d 0.
    // Edge3: a quarter arc centred (30, 0, 0) about +Z from (40, 0, 0) to (30, 10, 0), 5π
    // long: at 0.25 the point (30 + 10 cos 22.5°, 10 sin 22.5°, 0), tangent
    // (−sin 22.5°, cos 22.5°, 0), d = −30 sin 22.5° (the note's row).
    let tau = 2.0 * std::f64::consts::PI;
    let kernel = forging(vec![rule(7.0, move |d: &mut Description| {
        let start = [10.0, 0.0, 0.0];
        d.edges[0] = circle([0.0; 3], [0.0, 0.0, 1.0], 10.0, start, start, 10.0 * tau);
        d.edges[1] = circle([0.0; 3], [0.0, 0.0, -1.0], 10.0, start, start, 10.0 * tau);
        d.edges[2] = circle(
            [30.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            10.0,
            [40.0, 0.0, 0.0],
            [30.0, 10.0, 0.0],
            5.0 * std::f64::consts::PI,
        );
    })]);
    let engine = engine(kernel);
    let features = [
        boxed("b0000001", 7.0),
        square_to("w0000001", "b0000001.box.Edge1", "0.25"),
        square_to("w0000002", "b0000001.box.Edge1", "0.5"),
        square_to("w0000003", "b0000001.box.Edge1", "1"),
        square_to("w0000004", "b0000001.box.Edge2", "0.25"),
        square_to("w0000005", "b0000001.box.Edge3", "0.25"),
    ];
    let model = published(&engine, &features);
    let check = |plane: &str, n: [f64; 3], d: f64, scale: f64| {
        let (got_n, got_d) = placed(&model, plane);
        near3(got_n, n, EPS4, &format!("{plane}'s n"));
        near(got_d, d, EPS4 * scale, &format!("{plane}'s d"));
    };
    check("w0000001", [-1.0, 0.0, 0.0], 0.0, 10.0);
    check("w0000002", [0.0, -1.0, 0.0], 0.0, 10.0);
    check("w0000003", [0.0, 1.0, 0.0], 0.0, 10.0);
    check("w0000004", [-1.0, 0.0, 0.0], 0.0, 10.0);
    check(
        "w0000005",
        [-SIN, COS, 0.0],
        -30.0 * SIN,
        (30.0 + 10.0 * COS) * SIN + 10.0 * SIN * COS,
    );
}

#[test]
fn a_plane_square_to_an_arc_whose_ends_are_within_the_tolerance_is_square_to_the_arc() {
    // Broke before its fix: an arc whose ends are within 1e-7 mm was taken for a whole
    // circle (sweep 2π) whatever its length; now a whole turn is one whose ends meet and
    // whose length is more than half a turn, and any other arc's sweep is length / radius.
    // An arc of radius 1 about
    // +Z from (1, 0, 0), 5e-8 long, its end (cos 5e-8, sin 5e-8, 0). A quarter of it on, the
    // point is (cos 1.25e-8, sin 1.25e-8, 0) ≈ (1, 1.25e-8, 0), its tangent
    // (−sin 1.25e-8, cos 1.25e-8, 0) ≈ +Y: the plane y ≈ 0 (through the centre), n ≈ +Y.
    // Taken as a whole circle, the quarter is (0, 1, 0), and the plane x = 0, n −X: square
    // to the wrong place on the circle, a quarter turn from the arc. (Reached only from an
    // edge `describe` gives shorter than OCCT's tolerance.)
    let delta = 5e-8_f64;
    let kernel = forging(vec![rule(7.0, move |d: &mut Description| {
        d.edges[0] = circle(
            [0.0; 3],
            [0.0, 0.0, 1.0],
            1.0,
            [1.0, 0.0, 0.0],
            [delta.cos(), delta.sin(), 0.0],
            delta,
        );
    })]);
    let engine = engine(kernel);
    let features = [
        boxed("b0000001", 7.0),
        square_to("w0000001", "b0000001.box.Edge1", "0.25"),
    ];
    let model = published(&engine, &features);
    let (n, d) = placed(&model, "w0000001");
    near3(n, [-1.25e-8, 1.0, 0.0], 1e-15, "n");
    near(d, 0.0, 1e-15, "d");
}

// ---------------------------------------------------------------------------------------
// A sketch's x on a tilted plane.

#[test]
fn a_sketchs_x_a_hair_off_a_tilted_planes_normal_is_broken_under_1e_12_and_framed_above() {
    // Three points (0, 0, 0), (1, 0, 0), (0, 1, h): n = (0, −h, 1) (its length √(1 + h²)
    // rounds to 1), d 0. A sketch's x +z projected onto it leaves (0, h, 0), h long: at
    // h = 1e-13, under the 1e-12 a sketch's x needs, `reference_broken` on plane.x, the
    // candidates the four tokens that leave it a unit (±x, ±y); at h = 1e-11, a frame: x
    // the projection of (0, 1, 0) onto the plane, (0, 1, h) made a unit, y = n × x =
    // (−1 − h², 0, 0) made a unit, −X.
    for (h, frames) in [(1e-13, false), (1e-11, true)] {
        let engine = engine(three_vertices([
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, h],
        ]));
        let features = [
            boxed("b0000001", 7.0),
            three("w0000001", V),
            sketch_on("s0000001", &on_plane("w0000001", "+z", false)),
            pad("p0000001", None, "s0000001", TEN),
        ];
        let model = published(&engine, &features);
        let (n, d) = placed(&model, "w0000001");
        assert_eq!((n, d), ([0.0, -h, 1.0], 0.0), "{h}");
        if frames {
            let [o, x, y] = frame(&model, "s0000001");
            assert_eq!(o, [0.0; 3]);
            near3(x, [0.0, 1.0, h], EPS4, "x");
            near3(y, [-1.0, 0.0, 0.0], EPS4, "y");
            assert_built(&model, "p0000001");
            continue;
        }
        let Some(FeatureOutcome::Broken { errors, .. }) = model.outcome(&id("s0000001")) else {
            panic!("{h}: {:?}", model.outcome(&id("s0000001")));
        };
        assert_eq!(errors[0].code(), ErrorCode::ReferenceBroken);
        assert_eq!(errors[0].feature(), Some("s0000001"));
        assert_eq!(errors[0].parameter(), Some("plane.x"));
        assert_eq!(errors[0].candidates(), ["+x", "-x", "+y", "-y"]);
        assert_blocked_on(&model, "p0000001", "s0000001");
    }
}

// ---------------------------------------------------------------------------------------
// A plane offset 0 from a face, against the face.

#[test]
fn a_sketch_on_a_plane_offset_0_from_a_tilted_face_sits_exactly_where_one_on_the_face_does() {
    // Section 7.3: "a sketch on a plane offset 0 from a face sits exactly where a sketch on
    // that face does". The box's Face6 forged a plane of normal (0, 3, 4) / 5 made a hair
    // long (1 + 5e-7, within `describe`'s tolerance, so made a unit), through (2, 0, 10):
    // d = 8. Each sketch, plain and flipped, on the face and on the plane offset 0 from it,
    // takes the same frame bit for bit; and the frame is the one worked by hand: origin
    // n·d = (0, 24/5, 32/5), x +X, y = n × X = (0, 4/5, −3/5) (flipped: x −X, y the same).
    let long = 1.0 + 5e-7;
    let kernel = forging(vec![rule(7.0, move |d: &mut Description| {
        planar(d, 6, [0.0, 0.6 * long, 0.8 * long], [2.0, 0.0, 10.0]);
    })]);
    let engine = engine(kernel);
    let face = "b0000001.box.Face6";
    let features = [
        boxed("b0000001", 7.0),
        sketch_on("s0000001", &on_face(face, "+x", false)),
        sketch_on("s0000002", &on_face(face, "+x", true)),
        offset("w0000001", face, "0"),
        sketch_on("s0000003", &on_plane("w0000001", "+x", false)),
        sketch_on("s0000004", &on_plane("w0000001", "+x", true)),
    ];
    let model = published(&engine, &features);
    let (n, d) = placed(&model, "w0000001");
    near3(n, [0.0, 0.6, 0.8], EPS4, "n");
    near(d, 8.0, EPS4 * 8.0, "d");
    let [o, x, y] = frame(&model, "s0000001");
    near3(o, [0.0, 4.8, 6.4], EPS4 * 8.0, "origin");
    near3(x, [1.0, 0.0, 0.0], EPS4, "x");
    near3(y, [0.0, 0.8, -0.6], EPS4, "y");
    assert_eq!(frame(&model, "s0000003"), [o, x, y], "plain");
    assert_eq!(
        frame(&model, "s0000004"),
        frame(&model, "s0000002"),
        "flipped"
    );
    let [_, x, y] = frame(&model, "s0000002");
    near3(x, [-1.0, 0.0, 0.0], EPS4, "flipped x");
    near3(y, [0.0, 0.8, -0.6], EPS4, "flipped y");
}

// ---------------------------------------------------------------------------------------
// A mirror about a plane on a tilted face.

fn copies_asked(engine: &Recompute<FakeKernel>) -> Vec<Vec<Placement>> {
    engine
        .kernel()
        .asked()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Copies { placements, .. } => Some(placements),
            _ => None,
        })
        .collect()
}

#[test]
fn a_mirror_about_a_plane_on_a_tilted_face_reflects_in_the_planes_own_place() {
    // The box's Face6 forged a plane of normal (0, 3/5, 4/5) through (0, 0, 10): d = 8.
    // The plane 2 from it is d = 10, so the mirror (of a second box) about it reflects in
    // the plane through n·d = (0, 6, 8), normal (0, 3/5, 4/5); flipped, the same plane,
    // through the same point, its normal the other way.
    for reversed in [false, true] {
        let kernel = forging(vec![rule(7.0, |d: &mut Description| {
            planar(d, 6, [0.0, 0.6, 0.8], [0.0, 0.0, 10.0]);
        })]);
        let engine = engine(kernel);
        let lifted = offset("w0000001", "b0000001.box.Face6", "2").replace(
            r#""reversed": false"#,
            &format!(r#""reversed": {reversed}"#),
        );
        let features = [
            boxed("b0000001", 7.0),
            lifted,
            boxed("b0000002", 9.0),
            mirror("m0000001", "b0000002", "w0000001"),
        ];
        let model = published(&engine, &features);
        let sign = if reversed { -1.0 } else { 1.0 };
        let (n, d) = placed(&model, "w0000001");
        near3(n, [0.0, 0.6 * sign, 0.8 * sign], EPS4, "n");
        near(d, 10.0 * sign, EPS4 * 10.0, "d");
        let asked = copies_asked(&engine);
        assert_eq!(asked.len(), 1, "{asked:?}");
        let [Placement::Mirror { origin, normal }] = asked[0].as_slice() else {
            panic!("{asked:?}");
        };
        near3(*origin, [0.0, 6.0, 8.0], EPS4 * 10.0, "origin");
        near3(*normal, [0.0, 0.6 * sign, 0.8 * sign], EPS4, "normal");
    }
}

#[test]
fn a_mirror_of_features_about_a_plane_placed_in_the_rounds_moves_its_key_with_the_plane_alone() {
    // A pad fused onto a 40 × 20 × 10 block, its copies mirrored (`copies: features`)
    // about a plane offset from the forged Face6 of a box 7 long, the plane x = 30 (+X,
    // through (30, 0, 0)): the copies step reflects in x = 30, +X. The plane offset 1 more:
    // x = 31, a new key, asked again. The same document again: its key kept, nothing asked.
    // Flipped: the same reflection, −X, a new key.
    let kernel = forging(vec![rule(7.0, |d: &mut Description| {
        planar(d, 6, [1.0, 0.0, 0.0], [30.0, 5.0, 5.0]);
    })]);
    let engine = engine(kernel);
    let document = |distance: &str, reversed: bool| {
        vec![
            box_at("b0000001", [0.0, 0.0, 0.0], 40.0, 20.0, 10.0),
            rectangle("s0000001", "xy", [1.0, 1.0], 4.0, 2.0),
            pad("p0000001", Some("b0000001"), "s0000001", TEN),
            boxed("b0000002", 7.0),
            offset("w0000001", "b0000002.box.Face6", distance).replace(
                r#""reversed": false"#,
                &format!(r#""reversed": {reversed}"#),
            ),
            r#"{"id": "m0000001", "type": "mirror", "v": 1, "name": "Mirror", "base": "p0000001", "copies": {"type": "features", "features": ["p0000001"]}, "plane": "w0000001"}"#.to_owned(),
        ]
    };
    let mirrors = |engine: &Recompute<FakeKernel>| -> Vec<([f64; 3], [f64; 3])> {
        copies_asked(engine)
            .into_iter()
            .flatten()
            .filter_map(|p| match p {
                Placement::Mirror { origin, normal } => Some((origin, normal)),
                _ => None,
            })
            .collect()
    };
    let model = published(&engine, &document("0", false));
    assert_eq!(placed(&model, "w0000001"), ([1.0, 0.0, 0.0], 30.0));
    assert_eq!(mirrors(&engine), [([30.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    published(&engine, &document("1", false));
    assert_eq!(mirrors(&engine)[1..], [([31.0, 0.0, 0.0], [1.0, 0.0, 0.0])]);
    published(&engine, &document("1", false));
    assert_eq!(mirrors(&engine).len(), 2);
    published(&engine, &document("1", true));
    assert_eq!(
        mirrors(&engine)[2..],
        [([31.0, 0.0, 0.0], [-1.0, 0.0, 0.0])]
    );
}

// ---------------------------------------------------------------------------------------
// Rounds: a tower of planes on planes on faces, in either order of its solids.

/// Box b0000001 (7 long) with its Face6 the plane z = 10 through (2, 3, 10); box b0000002 (9
/// long) with its Edge1 the line from (0, 0, 17) to (10, 0, 17).
fn tower_kernel() -> FakeKernel {
    forging(vec![
        rule(7.0, |d: &mut Description| {
            planar(d, 6, [0.0, 0.0, 1.0], [2.0, 3.0, 10.0]);
        }),
        rule(9.0, |d: &mut Description| {
            d.edges[0] = line([0.0, 0.0, 17.0], [10.0, 0.0, 17.0], 10.0);
        }),
        // Every face of a pad made on its own the plane z = 50 (only p1's top is named).
        prisms(|d: &mut Description| {
            for face in 1..=d.faces.len() {
                planar(d, face, [0.0, 0.0, 1.0], [0.0, 0.0, 50.0]);
            }
        }),
    ])
}

/// w1 5 from b1's top (z = 15), w2 2 from w1 (z = 17), w3 at 60° to w2 about b2's Edge1,
/// which lies in w2, w4 1.5 from w3, and a sketch on w4, padded; w5 1 from that pad's top
/// (forged z = 50), a sketch on w5, padded; and b2 mirrored about w4.
fn tower() -> Vec<String> {
    vec![
        boxed("b0000001", 7.0),
        offset("w0000001", "b0000001.box.Face6", "5"),
        offset("w0000002", "w0000001", "2"),
        boxed("b0000002", 9.0),
        angled("w0000003", "w0000002", "b0000002.box.Edge1", "60"),
        offset("w0000004", "w0000003", "1.5"),
        sketch_on("s0000001", &on_plane("w0000004", "+x", false)),
        pad("p0000001", None, "s0000001", TEN),
        offset(
            "w0000005",
            "p0000001.pad.Face(G s0000001.sketch.Face1)",
            "1",
        ),
        sketch_on("s0000002", &on_plane("w0000005", "+x", false)),
        pad("p0000002", None, "s0000002", TEN),
        mirror("m0000001", "b0000002", "w0000004"),
    ]
}

/// What two rebuilds of the tower must give alike: each plane's bits, the frame's, and
/// every outcome.
fn tower_bits(model: &Model) -> (Vec<u64>, String) {
    let mut bits = Vec::new();
    for plane in ["w0000001", "w0000002", "w0000003", "w0000004", "w0000005"] {
        let (n, d) = placed(model, plane);
        bits.extend(n.iter().chain([&d]).map(|c| c.to_bits()));
    }
    for sketch in ["s0000001", "s0000002"] {
        for v in frame(model, sketch) {
            bits.extend(v.iter().map(|c| c.to_bits()));
        }
    }
    let outcomes = tower()
        .iter()
        .map(|f| {
            let feature: Value = serde_json::from_str(f).unwrap();
            format!("{:?}", model.outcome(&id(feature["id"].as_str().unwrap())))
        })
        .collect::<Vec<_>>()
        .join("\n");
    (bits, outcomes)
}

#[test]
fn a_tower_of_planes_on_planes_on_faces_is_placed_alike_whichever_solid_is_described_first() {
    // w1: +Z, 15; w2: +Z, 17; w3: cos 60° Z + sin 60° (X × Z) = (0, −√3/2, 1/2), d =
    // n · (0, 0, 17) = 17/2; w4: d = 10. The sketch's frame: origin n·10 = (0, −5√3, 5), x
    // +X, y = n × X = (0, 1/2, √3/2). w5: +Z, 51, the sketch on it at (0, 0, 51), +X, +Y.
    // The mirror of b2 reflects in w4: through n·d = (0, −5√3, 5), normal (0, −√3/2, 1/2).
    // Each box's description held, then let go in each order, and with none held: the same
    // bits and outcomes every time.
    let mut runs = Vec::new();
    for order in [None, Some((7.0, 9.0)), Some((9.0, 7.0))] {
        let engine = engine(tower_kernel());
        let holds = order.map(|(first, second)| {
            (
                engine.kernel().hold(move |op| describes_box(op, first)),
                engine.kernel().hold(move |op| describes_box(op, second)),
            )
        });
        let running = engine.start(checked_document(&strs(&tower())));
        if let Some((first, second)) = &holds {
            std::thread::sleep(Duration::from_millis(50));
            first.release();
            std::thread::sleep(Duration::from_millis(50));
            second.release();
        }
        let model = match running.wait_timeout(WAIT) {
            Ok(Ok(RunOutcome::Published(model))) => model,
            Ok(other) => panic!("{order:?}: not published: {other:?}"),
            Err(_) => panic!("{order:?}: the recompute didn't finish in {WAIT:?}"),
        };
        assert_eq!(placed(&model, "w0000001"), ([0.0, 0.0, 1.0], 15.0));
        assert_eq!(placed(&model, "w0000002"), ([0.0, 0.0, 1.0], 17.0));
        let (n, d) = placed(&model, "w0000003");
        near3(n, [0.0, -SQRT3 / 2.0, 0.5], EPS4, "w3's n");
        near(d, 8.5, EPS4 * 8.5, "w3's d");
        let (n3, d4) = placed(&model, "w0000004");
        assert_eq!(n3, n);
        near(d4, 10.0, EPS4 * 10.0, "w4's d");
        let [o, x, y] = frame(&model, "s0000001");
        near3(o, [0.0, -5.0 * SQRT3, 5.0], EPS4 * 20.0, "origin");
        near3(x, [1.0, 0.0, 0.0], EPS4, "x");
        near3(y, [0.0, 0.5, SQRT3 / 2.0], EPS4, "y");
        assert_built(&model, "p0000001");
        assert_eq!(placed(&model, "w0000005"), ([0.0, 0.0, 1.0], 51.0));
        assert_eq!(
            frame(&model, "s0000002"),
            [[0.0, 0.0, 51.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
        );
        assert_built(&model, "p0000002");
        let asked = copies_asked(&engine);
        assert_eq!(asked.len(), 1, "{asked:?}");
        let [Placement::Mirror { origin, normal }] = asked[0].as_slice() else {
            panic!("{asked:?}");
        };
        near3(
            *origin,
            [0.0, -5.0 * SQRT3, 5.0],
            EPS4 * 20.0,
            "mirror's origin",
        );
        near3(*normal, [0.0, -SQRT3 / 2.0, 0.5], EPS4, "mirror's normal");
        runs.push(tower_bits(&model));
    }
    assert_eq!(runs[0], runs[1], "held 7 then 9");
    assert_eq!(runs[0], runs[2], "held 9 then 7");
}

// ---------------------------------------------------------------------------------------
// A chain of element-naming planes, each on a plane placed only as a round plans it.

/// `pairs` pairs of planes over box b0000001, whose Edge1 is forged the x axis's unit
/// segment: P_k at 0° to Q_{k−1} (xy for the first) about Edge1, which names an element and
/// so waits for the rounds; Q_k 1 from P_k, which names none, so it's placed as the round
/// after P_k plans it. Then a sketch on the last Q, padded. With the planes' IDs in order.
fn alternating(pairs: usize) -> (Vec<String>, Vec<String>) {
    let ids: Vec<String> = (1..=2 * pairs).map(|k| nth_id('w', k)).collect();
    let mut features = vec![boxed("b0000001", 7.0)];
    for k in 0..pairs {
        let from = if k == 0 {
            "xy"
        } else {
            ids[2 * k - 1].as_str()
        };
        features.push(angled(&ids[2 * k], from, "b0000001.box.Edge1", "0"));
        features.push(offset(&ids[2 * k + 1], &ids[2 * k], "1"));
    }
    features.push(sketch_on(
        "s0000001",
        &on_plane(ids.last().unwrap(), "+x", false),
    ));
    features.push(pad("p0000001", None, "s0000001", TEN));
    (features, ids)
}

fn edge_on_x() -> FakeKernel {
    forging(vec![rule(7.0, |d: &mut Description| {
        d.edges[0] = line([0.0; 3], [1.0, 0.0, 0.0], 1.0);
    })])
}

#[test]
fn a_chain_of_planes_waiting_a_round_a_link_is_placed_and_rebuilt_promptly() {
    // Each P_k is the plane through the x axis parallel to Q_{k−1}, z = 1: z = 0, n +Z
    // exactly (cos 0 · Z + sin 0 · (X × Z)), d = n · (0, 0, 0) = 0; each Q_k z = 1. The
    // sketch on the last at (0, 0, 1). 2000 planes wait 1000 rounds, timed beside 500 (250
    // rounds): 4 times as long for a linear cost, 16 for a quadratic, 64 for a cubic.
    let timed = |pairs: usize| {
        promptly("a chain of planes in rounds", move || {
            let (features, ids) = alternating(pairs);
            let engine = engine(edge_on_x());
            let started = Instant::now();
            let model = published(&engine, &features);
            let took = started.elapsed();
            for (k, plane) in ids.iter().enumerate() {
                let d = if k % 2 == 0 { 0.0 } else { 1.0 };
                assert_eq!(placed(&model, plane), ([0.0, 0.0, 1.0], d), "{plane}");
            }
            assert_eq!(frame(&model, "s0000001")[0], [0.0, 0.0, 1.0]);
            assert_built(&model, "p0000001");
            took
        })
    };
    let small = timed(250);
    let large = timed(1000);
    eprintln!("250 rounds: {small:?}; 1000 rounds: {large:?}");
    assert!(
        large <= Duration::from_secs(20),
        "1000 rounds of planes took {large:?} (250 took {small:?})"
    );
}

/// `n` planes over box b0000001 (its Edge1 the x axis's unit segment), each at 0° to the one
/// before (xy for the first) about Edge1: every one names an element, so the rounds place
/// them, each on the one before placed earlier in the same look. Then a sketch on the last,
/// padded. With the planes' IDs.
fn naming_chain(n: usize) -> (Vec<String>, Vec<String>) {
    let ids: Vec<String> = (1..=n).map(|k| nth_id('w', k)).collect();
    let mut features = vec![boxed("b0000001", 7.0)];
    for k in 0..n {
        let from = if k == 0 { "xy" } else { ids[k - 1].as_str() };
        features.push(angled(&ids[k], from, "b0000001.box.Edge1", "0"));
    }
    features.push(sketch_on(
        "s0000001",
        &on_plane(ids.last().unwrap(), "+x", false),
    ));
    features.push(pad("p0000001", None, "s0000001", TEN));
    (features, ids)
}

#[test]
fn a_plane_naming_nothing_on_a_plane_placed_in_a_look_is_placed_in_the_same_look() {
    // Broke before its fix: section 7.4 places a plane on one the rounds place "in the same
    // look, since placing it needs no kernel", but a plane that names no element (an offset
    // of a plane) was left out of the look (`faces_at` skipped a feature with no names), and
    // placed only as the next round planned it; an element-naming plane on it waited on it
    // to that round. So a chain alternating the two kinds took a round a link, each round
    // replanning and remodelling the whole document: quadratic in the chain. 2000 planes all naming an
    // element are placed in one look; 2000 alternating take 1000 rounds. Both place the
    // same kind of plane by the same arithmetic, so a look-per-link cost should keep them
    // within a few times of each other; measured before the fix, the alternating chain took
    // 59 times as long (5.59 s against 94 ms, debug, on the CI VM).
    let direct = promptly("a chain of element-naming planes", || {
        let (features, ids) = naming_chain(2000);
        let engine = engine(edge_on_x());
        let started = Instant::now();
        let model = published(&engine, &features);
        let took = started.elapsed();
        for plane in &ids {
            assert_eq!(placed(&model, plane), ([0.0, 0.0, 1.0], 0.0), "{plane}");
        }
        assert_eq!(frame(&model, "s0000001")[0], [0.0; 3]);
        assert_built(&model, "p0000001");
        took
    });
    let alternate = promptly("a chain of planes alternating", || {
        let (features, _) = alternating(1000);
        let engine = engine(edge_on_x());
        let started = Instant::now();
        let model = published(&engine, &features);
        let took = started.elapsed();
        assert_built(&model, "p0000001");
        took
    });
    eprintln!("2000 naming planes: {direct:?}; 2000 alternating: {alternate:?}");
    assert!(
        alternate <= direct * 5 + Duration::from_millis(500),
        "2000 planes alternating took {alternate:?}, 2000 all naming an element {direct:?}"
    );
}

// ---------------------------------------------------------------------------------------
// A plane whose face is in a box that failed.

/// The fake, refusing box `length` long as a kernel refuses values, with box 7's Face6 the
/// plane z = 1.
fn failing_box(length: f64) -> FakeKernel {
    let kernel = forging(vec![rule(7.0, |d: &mut Description| {
        planar(d, 6, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
    })]);
    kernel.refuse(move |op| {
        matches!(op, Op::MakePrimitive(Primitive::Box { dx, .. }) if *dx == length)
            .then(|| silico_core::Error::new(ErrorCode::KernelFailed, "the box couldn't be made"))
    });
    kernel
}

#[test]
fn a_plane_on_a_face_of_a_box_that_failed_and_everything_on_it_is_blocked_on_the_box() {
    // M2.4: what waits on a failure is blocked on the failure at the root. The plane on the
    // failed box's top, a plane on that one, a sketch on the second, its pad, and a mirror
    // of another box about the first: each blocked on the box. The other box builds.
    let engine = engine(failing_box(7.0));
    let features = [
        boxed("b0000001", 7.0),
        offset("w0000001", "b0000001.box.Face6", "5"),
        offset("w0000002", "w0000001", "1"),
        sketch_on("s0000001", &on_plane("w0000002", "+x", false)),
        pad("p0000001", None, "s0000001", TEN),
        boxed("b0000002", 9.0),
        mirror("m0000001", "b0000002", "w0000001"),
    ];
    let model = published(&engine, &features);
    for user in ["w0000001", "w0000002", "s0000001", "p0000001", "m0000001"] {
        assert_blocked_on(&model, user, "b0000001");
    }
    // The other box, unconsumed, stands; nothing was mirrored.
    assert_built(&model, "b0000002");
    assert!(copies_asked(&engine).is_empty());
}

// ---------------------------------------------------------------------------------------
// Through a session.

struct Opened {
    _dir: tempfile::TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
}

fn opened(kernel: FakeKernel, features: &[String]) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::new(kernel),
        |cache: &std::path::Path| Cache::unsealed(cache),
        move || Ok(Box::new(sketches.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("part.silico");
    std::fs::write(&path, document(&strs(features))).unwrap();
    let opened = Opened {
        _dir: dir,
        sessions,
    };
    let answer = opened.call(
        "open",
        &json!({"path": path.to_str().unwrap(), "create": false}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    opened
}

impl Opened {
    fn call(&self, name: &str, arguments: &Value) -> Value {
        match self.sessions.call(name, &arguments.to_string()) {
            Call::Running(calling) => {
                let answered = calling
                    .wait_timeout(WAIT)
                    .unwrap_or_else(|_| panic!("{name} didn't answer in {WAIT:?}"));
                serde_json::from_str(&answered.text).unwrap()
            }
            Call::Unknown => panic!("no command {name}"),
        }
    }

    fn revision(&self) -> u64 {
        let status = self.call("status", &json!({"session": "s1"}));
        status["session"]["revision"].as_u64().unwrap()
    }

    fn text(&self) -> String {
        let text = self.call(
            "text",
            &json!({"session": "s1", "feature": null, "revision": null}),
        );
        text["result"]["text"].as_str().unwrap().to_owned()
    }

    #[track_caller]
    fn set(&self, feature: &str, field: &str, value: Value) {
        let revision = self.revision();
        let answer = self.call(
            "set_field",
            &json!({"session": "s1", "revision": revision, "feature": feature, "field": field, "value": value}),
        );
        assert_eq!(answer["ok"], true, "{field}: {answer}");
    }

    fn add(&self, feature: &Value) -> Value {
        let revision = self.revision();
        self.call(
            "add_feature",
            &json!({"session": "s1", "revision": revision, "before": null, "feature": feature}),
        )
    }

    /// The mirror's plane as the `pattern` read gives it, of the current model.
    fn mirrored_about(&self) -> Value {
        let answer = self.call(
            "pattern",
            &json!({"session": "s1", "model": "current", "pattern": "m0000001"}),
        );
        assert_eq!(answer["ok"], true, "{answer}");
        answer["result"]["plane"].clone()
    }
}

#[test]
fn a_mirrors_plane_moved_flipped_and_moved_in_a_transaction_rolled_back_is_mirrored_about_each_time()
 {
    // The pad mirrored about a plane 20 from yz: about x = 20, +X. Its distance set to 19:
    // x = 19. Flipped: x = 19 still, −X (n −X, d −19, the origin n·d = (19, 0, 0)). In a
    // transaction, the distance set to −5: x = −5, −X; rolled back, x = 19 again, −X.
    let features = vec![
        rectangles("s0000001", "xy", &[[0.0, 0.0, 20.0, 10.0]]),
        pad("p0000001", None, "s0000001", TEN),
        offset("w0000001", "yz", "20"),
        mirror("m0000001", "p0000001", "w0000001"),
    ];
    let f = opened(FakeKernel::new(2).unwrap(), &features);
    assert_eq!(
        f.mirrored_about(),
        json!({"origin": [20, 0, 0], "normal": [1, 0, 0]})
    );
    f.set("w0000001", "method.distance", json!(19));
    assert_eq!(
        f.mirrored_about(),
        json!({"origin": [19, 0, 0], "normal": [1, 0, 0]})
    );
    f.set("w0000001", "reversed", json!(true));
    assert_eq!(
        f.mirrored_about(),
        json!({"origin": [19, 0, 0], "normal": [-1, 0, 0]})
    );
    assert_eq!(f.call("begin", &json!({"session": "s1"}))["ok"], true);
    f.set("w0000001", "method.distance", json!(-5));
    assert_eq!(
        f.mirrored_about(),
        json!({"origin": [-5, 0, 0], "normal": [-1, 0, 0]})
    );
    assert_eq!(f.call("rollback", &json!({"session": "s1"}))["ok"], true);
    assert_eq!(
        f.mirrored_about(),
        json!({"origin": [19, 0, 0], "normal": [-1, 0, 0]})
    );
}

/// A 4 × 2 rectangle sketch `id` on the plane feature `plane`, its x left out.
fn without_x(id: &str, plane: &str) -> Value {
    let mut sketch: Value =
        serde_json::from_str(&rectangle(id, "xy", [1.0, 1.0], 4.0, 2.0)).unwrap();
    sketch["plane"] = json!({"feature": plane, "reversed": false});
    sketch
}

#[test]
fn a_sketch_added_without_x_on_a_plane_turned_inside_a_transaction_takes_its_new_default() {
    // A plane 20 from xy: n +Z, so F1's +x. Inside a transaction its from set to yz: n +X,
    // so +y, read from the transaction's model, not the published one.
    let f = opened(
        FakeKernel::new(2).unwrap(),
        &[offset("w0000001", "xy", "20")],
    );
    assert_eq!(f.call("begin", &json!({"session": "s1"}))["ok"], true);
    f.set("w0000001", "method.from", json!("yz"));
    let answer = f.add(&without_x("s0000001", "w0000001"));
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(
        f.text()
            .contains(r#""plane": {"feature": "w0000001", "x": "+y", "reversed": false},"#),
        "{}",
        f.text()
    );
    let committed = f.call(
        "commit",
        &json!({"session": "s1", "path": null, "replace": false}),
    );
    assert_eq!(committed["ok"], true, "{committed}");
    assert!(
        f.text()
            .contains(r#""plane": {"feature": "w0000001", "x": "+y", "reversed": false},"#),
        "{}",
        f.text()
    );
}

#[test]
fn a_sketch_added_without_x_on_a_plane_blocked_on_a_failed_box_is_refused_naming_the_box() {
    // The plane's face is in a box the kernel refused: the plane is blocked on the box, so
    // its default x isn't known; the edit isn't made, and the refusal sends the agent to the
    // box (M2.4's root), not to the plane, which has nothing of its own to mend.
    let f = opened(
        failing_box(7.0),
        &[
            boxed("b0000001", 7.0),
            offset("w0000001", "b0000001.box.Face6", "5"),
            offset("w0000002", "w0000001", "1"),
        ],
    );
    let (revision, text) = (f.revision(), f.text());
    for plane in ["w0000001", "w0000002"] {
        let answer = f.add(&without_x("s0000001", plane));
        assert_eq!(answer["ok"], false, "{answer}");
        let error = &answer["errors"][0];
        assert_eq!(error["code"], "invalid_input", "{answer}");
        assert_eq!(error["feature"], "s0000001", "{answer}");
        assert_eq!(error["parameter"], "plane.feature", "{answer}");
        assert_eq!(
            error["message"],
            format!(
                "plane.feature, {plane}, is blocked on b0000001, so the plane's default x isn't known"
            ),
            "{answer}"
        );
        assert_eq!(
            error["suggestion"],
            "mend b0000001 first (`check` says why it failed), or give plane.x to add the sketch all the same",
            "{answer}"
        );
        assert_eq!(f.revision(), revision);
        assert_eq!(f.text(), text);
    }
}

#[test]
fn a_sketch_added_without_x_on_a_plane_the_rounds_place_takes_the_planes_default() {
    // The box's Face6 forged the plane x = 7, +X: the plane 2 from it is +X, x = 9, so F1's
    // +y; the same flipped is −X, so -y (section 7.3's P10 and P10r), whatever the sketch's
    // own flip. Each plane names a face, so it's placed only in the rounds.
    let kernel = forging(vec![rule(7.0, |d: &mut Description| {
        planar(d, 6, [1.0, 0.0, 0.0], [7.0, 0.5, 0.5]);
    })]);
    let flipped = offset("w0000002", "b0000001.box.Face6", "2")
        .replace(r#""reversed": false"#, r#""reversed": true"#);
    let f = opened(
        kernel,
        &[
            boxed("b0000001", 7.0),
            offset("w0000001", "b0000001.box.Face6", "2"),
            flipped,
        ],
    );
    for (n, (plane, x, own)) in [
        ("w0000001", "+y", false),
        ("w0000002", "-y", false),
        ("w0000002", "-y", true),
    ]
    .into_iter()
    .enumerate()
    {
        let mut sketch = without_x(&format!("s000000{}", n + 1), plane);
        sketch["plane"]["reversed"] = json!(own);
        let answer = f.add(&sketch);
        assert_eq!(answer["ok"], true, "{plane}: {answer}");
        let written =
            format!(r#""plane": {{"feature": "{plane}", "x": "{x}", "reversed": {own}}},"#);
        assert!(f.text().contains(&written), "{written}: {}", f.text());
    }
}
