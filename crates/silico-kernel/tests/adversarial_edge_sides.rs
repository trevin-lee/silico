//! break-it: hostile and degenerate inputs for an edge's two sides
//! (`silico_kernel::edge_sides`, `Op::EdgeSides`): edges past the shape's last and of an empty
//! compound, points not finite, at the bound, and at a circle's centre, garbage shapes, the
//! fake against a worker, a body a micrometre and a kilometre across and one far from the
//! origin, an edge OCCT leaves inside a face, a cusp, curves that stop dead, patches that
//! twist or close to a cusp at a point or whose sides are tangent at a corner, a smooth fillet
//! OCCT approximates, every edge of a real part against OCCT's own classifier, the same
//! request in fresh workers, and properties over wedges and cones placed anywhere. Every
//! expected value is by hand, named where it's used.

use super::brep_fixture::text;
use super::cube_elements::{cube, edge_at, edge_where, trouble};
use super::geometry::{apply, direction, norm, polygon, rotation, sub};
use super::kernel::kernel;
use super::oracle::freecad_text;
use crate::wait::WAIT;

use std::path::Path;

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{Kernel, KernelRequest};
use silico_core::pool::Outcome;
use silico_core::simulation::inside_angle;
use silico_core::worker::Worker;
use silico_kernel::{
    Primitive, Shape, boolean, classify, copies, describe_whole, edge_sides, extrude, fillet,
    from_text_brep, make, test_ops, to_brep, translate,
};
use silico_protocol::{
    Axis, Blob, BooleanOp, CopiesOp, EdgeCurve, EdgeSides, Generation, MAX_POINT_COORDINATE, Op,
    Placement, PointPlace, Profile, Reply, ShapeData, SidesTrouble, Surface,
};

const PI: f64 = std::f64::consts::PI;

fn data(shape: &Shape) -> ShapeData {
    ShapeData::checked(Blob::inline(to_brep(shape).unwrap()), true)
}

fn near(a: [f64; 3], b: [f64; 3], within: f64) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= within)
}

/// Whether `sides` has a side out along `normal` and in along `into`, to `within`.
fn has(sides: &EdgeSides, normal: [f64; 3], into: [f64; 3], within: f64) -> bool {
    sides
        .sides
        .iter()
        .any(|side| near(side.normal, normal, within) && near(side.into, into, within))
}

/// `edge`'s sides at `point`, asked of `worker` raw, past the core's own checks.
fn raw(
    worker: &mut Worker,
    shape: &ShapeData,
    edge: u32,
    point: [f64; 3],
) -> Result<EdgeSides, silico_core::Error> {
    let op = Op::EdgeSides {
        shape: shape.clone(),
        edge,
        point,
    };
    worker
        .call(Generation(1), op, WAIT)
        .map(|reply| match reply {
            Reply::EdgeSides(sides) => sides,
            other => panic!("{}", other.kind()),
        })
}

// ---- Edges the shape hasn't, points nowhere, garbage ----

#[test]
fn edges_past_the_shape_or_of_an_empty_compound_are_refused_counted_and_the_worker_goes_on() {
    let mut w = kernel();
    let cube = data(&cube(10.0));
    let empty = data(&test_ops::empty_shape().unwrap());
    for (shape, edge, message) in [
        (
            &cube,
            13,
            "edge, edge 13, doesn't exist: its shape has edges 1 to 12",
        ),
        (
            &cube,
            u32::MAX,
            "edge, edge 4294967295, doesn't exist: its shape has edges 1 to 12",
        ),
        (
            &empty,
            1,
            "edge, edge 1, doesn't exist: its shape has no edges",
        ),
    ] {
        let request = KernelRequest::edge_sides(shape, edge, [0.0; 3]).unwrap();
        let e = w.run(request).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
        assert_eq!(e.parameter(), Some("edge"));
        assert_eq!(e.message(), message);
        assert!(e.elements().is_empty());
        // The cube's last edge, along x at y = z = 10 (`adversarial_distance`), is answered.
        let request = KernelRequest::edge_sides(&cube, 12, [4.0, 10.0, 10.0]).unwrap();
        assert_eq!(inside_angle(&w.run(request).unwrap()), Some(90.0));
    }
}

#[test]
fn a_point_nowhere_is_refused_by_the_core_and_again_by_the_worker() {
    let path = Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker"));
    let mut w = Worker::spawn(path).unwrap();
    let shape = cube(10.0);
    let edge = edge_at(&shape, [5.0, 0.0, 0.0]);
    let shape = data(&shape);
    let past = f64::from_bits(MAX_POINT_COORDINATE.to_bits() + 1);
    for (edge, point, parameter) in [
        (0, [0.0; 3], "edge"),
        (0, [f64::NAN; 3], "edge"),
        (edge, [f64::NAN, 0.0, 0.0], "point"),
        (edge, [0.0, f64::INFINITY, 0.0], "point"),
        (edge, [0.0, 0.0, f64::NEG_INFINITY], "point"),
        (edge, [0.0, -past, 0.0], "point"),
        // An edge the shape hasn't, but the point's what's said: checked before it's read.
        (u32::MAX, [0.0, 0.0, past], "point"),
    ] {
        let Err(asked) = KernelRequest::edge_sides(&shape, edge, point) else {
            panic!("{edge} at {point:?} asked");
        };
        assert_eq!(asked.code(), ErrorCode::InvalidInput);
        assert_eq!(asked.parameter(), Some(parameter), "{point:?}");
        let answered = raw(&mut w, &shape, edge, point).unwrap_err();
        assert_eq!(answered.code(), ErrorCode::InvalidInput);
        assert_eq!(answered.message(), asked.message());
        assert_eq!(answered.parameter(), asked.parameter());
    }
    // It goes on.
    let sides = raw(&mut w, &shape, edge, [5.0, 0.0, 0.0]).unwrap();
    assert_eq!(inside_angle(&sides), Some(90.0));
}

#[test]
fn a_point_at_the_bound_or_at_a_circles_centre_is_off_the_edge_by_how_far() {
    let shape = cube(10.0);
    let edge = edge_at(&shape, [5.0, 0.0, 0.0]);
    let most = MAX_POINT_COORDINATE;
    let off = |shape: &Shape, edge, point| match trouble(shape, edge, point) {
        SidesTrouble::Off { distance, .. } => distance,
        other => panic!("{other:?}"),
    };
    // Along the edge's line, 1e12 less its far end's 10; and back, all of it.
    assert_eq!(off(&shape, edge, [most, 0.0, 0.0]), 999_999_999_990.0);
    assert_eq!(off(&shape, edge, [-most, 0.0, 0.0]), most);
    // Every point of a rim is its radius from its centre.
    let shape = make(&Primitive::Cylinder {
        radius: 4.0,
        height: 10.0,
    })
    .unwrap();
    let edges = describe_whole(&shape).unwrap().edges;
    for (number, e) in (1..).zip(&edges) {
        if let EdgeCurve::Circle { axis, .. } = e.curve {
            let distance = off(&shape, number, axis.origin);
            assert!((distance - 4.0).abs() < 1e-12, "{distance}");
        }
    }
    // And from every edge of a real part and of two rods' meeting, splines among them: no
    // farther than its ends and its middle (doubles are 2.4e-4 apart at 1.7e12).
    let part = from_text_brep(&text("nist_ctc_01_asme1_ap242-e1.brep")).unwrap();
    for shape in [&part, &branched()] {
        for (number, e) in (1..).zip(&describe_whole(shape).unwrap().edges) {
            if e.curve == EdgeCurve::Degenerated {
                assert_eq!(trouble(shape, number, e.start), SidesTrouble::Degenerate);
                continue;
            }
            for from in [[most, -most, most], [1e4, -1e4, 1e4]] {
                let to = |p: [f64; 3]| norm(sub(from, p));
                let least = to(e.start).min(to(e.middle)).min(to(e.end));
                let distance = off(shape, number, from);
                assert!(
                    distance <= least + 1e-3,
                    "Edge{number}: {distance} from {from:?}, its own points within {least}"
                );
            }
        }
    }
}

#[test]
fn garbage_is_refused_and_the_worker_goes_on() {
    let mut w = kernel();
    let good = cube(10.0);
    let edge = edge_at(&good, [5.0, 0.0, 0.0]);
    let good = data(&good);
    let mut cut_short = good.brep().as_bytes().to_vec();
    cut_short.truncate(cut_short.len() / 2);
    let mut flipped = good.brep().as_bytes().to_vec();
    let middle = flipped.len() / 2;
    flipped[middle] ^= 0x40;
    for (what, bytes) in [
        ("garbage", b"not a brep at all".to_vec()),
        ("nothing", Vec::new()),
        ("cut short", cut_short),
        ("a bit flipped", flipped),
    ] {
        let bad = ShapeData::unchecked(Blob::inline(bytes));
        let request = KernelRequest::edge_sides(&bad, 1, [0.0; 3]).unwrap();
        let e = w.run(request).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{what}: {e}");
        let request = KernelRequest::edge_sides(&good, edge, [1.0, 0.0, 0.0]).unwrap();
        assert_eq!(inside_angle(&w.run(request).unwrap()), Some(90.0), "{what}");
    }
}

// ---- The fake ----

#[test]
fn the_fakes_refusals_read_as_a_workers() {
    let fake = FakeKernel::new(1).unwrap();
    let mut w = kernel();
    let on_fake = |request: KernelRequest<EdgeSides>| match fake
        .submit(fake.generation(), request)
        .wait_timeout(WAIT)
    {
        Ok(Outcome::Done(result)) => result,
        _ => panic!("no outcome within {WAIT:?}"),
    };
    let parts = |e: &silico_core::Error| {
        (
            e.code(),
            e.parameter().map(str::to_owned),
            e.message().to_owned(),
            e.cause().map(str::to_owned),
            e.suggestion().map(str::to_owned),
            e.elements().to_vec(),
        )
    };
    let boxed = Primitive::Box {
        dx: 1.0,
        dy: 2.0,
        dz: 3.0,
    };
    let made = fake
        .submit(fake.generation(), KernelRequest::make(boxed).unwrap())
        .wait_timeout(WAIT);
    let Ok(Outcome::Done(Ok(fakes))) = made else {
        panic!("not made");
    };
    let real = w.make(boxed).unwrap();
    // A box's Edge1 is its edge up z at the origin, and the fake's runs from (1, 0, 0) to
    // (1, 1, 0): each 5 from its point, by 3-4-5 and straight up.
    for (edge, on_the_fake, on_the_worker) in [
        (13, [0.0; 3], [0.0; 3]),
        (u32::MAX, [0.0; 3], [0.0; 3]),
        (1, [1.0, 0.5, 5.0], [-3.0, -4.0, 1.0]),
    ] {
        let f = on_fake(KernelRequest::edge_sides(&fakes, edge, on_the_fake).unwrap());
        let r = w.run(KernelRequest::edge_sides(&real, edge, on_the_worker).unwrap());
        assert_eq!(parts(&f.unwrap_err()), parts(&r.unwrap_err()), "{edge}");
    }
}

// ---- Sizes and places ----

#[test]
fn a_body_a_micrometre_or_a_kilometre_across_or_far_off_has_its_right_angles() {
    let far = translate(&cube(10.0), [9e5, -9e5, 9e5]).unwrap().shape;
    for (what, shape) in [
        ("a micrometre", cube(1e-3)),
        ("a kilometre", cube(1e6)),
        ("far off", far),
    ] {
        for (number, e) in (1..).zip(&describe_whole(&shape).unwrap().edges) {
            for at in [e.start, e.middle, e.end] {
                let sides = edge_sides(&shape, number, at).unwrap();
                assert_eq!(inside_angle(&sides), Some(90.0), "{what}: Edge{number}");
                assert!(near(sides.at, at, 1e-9), "{what}: {:?} of {at:?}", sides.at);
            }
        }
    }
    // A rod a micrometre in radius: 0.006 mm round, far wider than a point.
    let rod = Primitive::Cylinder {
        radius: 1e-3,
        height: 1e-3,
    };
    let rod = make(&rod).unwrap();
    let mut rims = 0;
    for (number, e) in (1..).zip(&describe_whole(&rod).unwrap().edges) {
        if matches!(e.curve, EdgeCurve::Circle { .. }) {
            let angle = inside_angle(&edge_sides(&rod, number, e.middle).unwrap()).unwrap();
            assert!((angle - 90.0).abs() < 1e-9, "Edge{number}: {angle}");
            rims += 1;
        }
    }
    assert_eq!(rims, 2);
}

// ---- Edges and curves OCCT allows and few parts have ----

#[test]
fn an_edge_left_inside_a_face_is_smooth_with_that_face_on_both_sides() {
    // The prism less a cube of `adversarial_describe`, whose cut leaves an INTERNAL edge in
    // the prism's bottom face, from (5, 0, 0) to (5, 0.5, 0): that face is out along −n.
    let n = direction(2.1511169518519266, PI);
    let prism = extrude(&polygon([5.0, 0.0, 0.0], n, 1.0, 3, 0.0), 0.5, None)
        .unwrap()
        .shape;
    let beside = translate(&cube(10.0), [5.0, 0.0, 0.0]).unwrap().shape;
    let cut = boolean(BooleanOp::Cut, &prism, &beside).unwrap().shape;
    let inside = edge_at(&cut, [5.0, 0.25, 0.0]);
    let sides = edge_sides(&cut, inside, [5.0, 0.1, 0.0]).unwrap();
    let [a, b] = &sides.sides;
    assert_eq!(a.face, b.face);
    // Square to n and to the edge, which runs along y.
    let across = [n[2], 0.0, -n[0]];
    let out = n.map(|c| -c);
    assert!(has(&sides, out, across, 1e-12), "{sides:?}");
    assert!(has(&sides, out, across.map(|c| -c), 1e-12), "{sides:?}");
    let angle = inside_angle(&sides).unwrap();
    assert!((angle - 180.0).abs() < 1e-10, "{angle}");
}

#[test]
fn a_cusp_has_sides_and_no_angle() {
    // Between a circle of radius 5 about (5, 0) and one of radius 10 about (10, 0), which
    // touch at the origin: a point with no angle in it, its two walls out along ±x and both
    // in along y.
    let brep = freecad_text(
        "a = Part.Arc(V(0, 0, 0), V(5 - 5 * math.sqrt(0.5), 5 * math.sqrt(0.5), 0), V(5, 5, 0))\n\
         b = Part.Arc(V(5, math.sqrt(75), 0), V(10 - math.sqrt(75), 5, 0), V(0, 0, 0))\n\
         line = Part.makeLine(V(5, 5, 0), V(5, math.sqrt(75), 0))\n\
         shape = Part.Face(Part.Wire([a.toShape(), line, b.toShape()])).extrude(V(0, 0, 4))",
    );
    let shape = from_text_brep(brep.as_bytes()).unwrap();
    let sides = edge_sides(&shape, edge_at(&shape, [0.0, 0.0, 2.0]), [0.0, 0.0, 1.0]).unwrap();
    let y = [0.0, 1.0, 0.0];
    assert!(has(&sides, [1.0, 0.0, 0.0], y, 1e-7), "{sides:?}");
    assert!(has(&sides, [-1.0, 0.0, 0.0], y, 1e-7), "{sides:?}");
    assert_eq!(inside_angle(&sides), None);
}

/// A triangular prism, 4 up z, on (0, 0), (10, 0), and (10, 10), whose side along y = 0 is a
/// Bézier curve on the x axis with its poles at `poles`.
fn on_bezier(poles: &[f64]) -> Shape {
    let brep = freecad_text(&format!(
        "side = Part.BezierCurve()\n\
         side.setPoles([V(x, 0, 0) for x in {poles:?}])\n\
         rest = [Part.makeLine(V(10, 0, 0), V(10, 10, 0)), Part.makeLine(V(10, 10, 0), V(0, 0, 0))]\n\
         shape = Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(0, 0, 4))"
    ));
    from_text_brep(brep.as_bytes()).unwrap()
}

/// The number of `on_bezier`'s curved edge at z = 0.
fn curved(shape: &Shape) -> u32 {
    edge_where(shape, |e| {
        matches!(e.curve, EdgeCurve::Bezier { .. }) && e.start[2] == 0.0
    })
}

#[test]
fn a_curve_that_stops_dead_has_its_way_on_and_its_wall_the_normal_it_tends_to() {
    // Two poles at one end: the curve's speed is nothing there. Four, and three derivatives
    // are; the second a nanometre back, and its speed there is back too, and nothing over the
    // whole of it; and the poles crossed, and it stops at its middle and goes on, its speed
    // 120 (t − ½)². Its wall's normal is nothing at each, and −y all along beside it. But where
    // four poles are one, it's some 40t³ mm along by t, and so near its end no farther than
    // poles 1e-5 mm out could have it go: its wall has none.
    for (poles, dead, told) in [
        (&[0.0, 0.0, 10.0][..], 0.0, true),
        (&[0.0, 10.0, 10.0], 10.0, true),
        (&[0.0, 0.0, 0.0, 0.0, 10.0], 0.0, false),
        (&[0.0, 10.0, 10.0, 10.0, 10.0], 10.0, false),
        (&[0.0, -1e-9, 10.0], 0.0, true),
        (&[0.0, 10.0, 0.0, 10.0], 5.0, true),
    ] {
        let shape = on_bezier(poles);
        let edge = curved(&shape);
        for x in [dead, 10.0 - dead, 2.5] {
            if x == dead && !told {
                let got = trouble(&shape, edge, [x, 0.0, 0.0]);
                assert!(matches!(got, SidesTrouble::NoNormal { .. }), "{got:?}");
                continue;
            }
            let sides = edge_sides(&shape, edge, [x, 0.0, 0.0]).unwrap();
            let (y, z) = ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
            let what = format!("{poles:?} at {x}: {sides:?}");
            assert!(has(&sides, y.map(|c| -c), z, 1e-9), "{what}");
            assert!(has(&sides, z.map(|c| -c), y, 1e-9), "{what}");
            assert!(near(sides.at, [x, 0.0, 0.0], 1e-7), "{what}");
        }
    }
}

#[test]
fn a_curve_that_starts_dead_and_bends_has_the_way_it_starts() {
    // Poles at (0, 0) twice, (10, −10), and (10, 0): 3t²(1 − t) (10, −10) + t³ (10, 0), so it
    // starts along (1, −1)/√2, and by its middle runs along (2, −1)/√5. The body is to its
    // left: its wall is out along (−1, −1)/√2 there, and the flat under it in the other way.
    let brep = freecad_text(
        "side = Part.BezierCurve()\n\
         side.setPoles([V(0, 0, 0), V(0, 0, 0), V(10, -10, 0), V(10, 0, 0)])\n\
         rest = [Part.makeLine(V(10, 0, 0), V(10, 10, 0)), Part.makeLine(V(10, 10, 0), V(0, 0, 0))]\n\
         shape = Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(0, 0, 4))",
    );
    let shape = from_text_brep(brep.as_bytes()).unwrap();
    let sides = edge_sides(&shape, curved(&shape), [0.0; 3]).unwrap();
    let d = 0.5f64.sqrt();
    let (out, up) = ([-d, -d, 0.0], [0.0, 0.0, 1.0]);
    assert!(has(&sides, out, up, 1e-9), "{sides:?}");
    let (down, back) = (up.map(|c| -c), out.map(|c| -c));
    assert!(has(&sides, down, back, 1e-9), "{sides:?}");
}

#[test]
fn a_revolved_curve_that_starts_dead_has_the_normal_its_wall_tends_to() {
    // A quarter of a rod of radius 5 about z, its side a Bézier curve with two poles at z = 0:
    // along it, not round it, is where its surface goes nowhere there. Out along x all the
    // way up, and beside it the flat, out along −y.
    // Or the second a nanometre below the first, so that it starts down.
    for low in ["0", "-1e-9"] {
        let brep = freecad_text(&format!(
            "side = Part.BezierCurve()\n\
             side.setPoles([V(5, 0, 0), V(5, 0, {low}), V(5, 0, 10)])\n\
             rest = [Part.makeLine(V(5, 0, 10), V(0, 0, 10)), Part.makeLine(V(0, 0, 10), V(0, 0, 0)), Part.makeLine(V(0, 0, 0), V(5, 0, 0))]\n\
             shape = Part.Face(Part.Wire([side.toShape()] + rest)).revolve(V(0, 0, 0), V(0, 0, 1), 90)",
        ));
        let shape = from_text_brep(brep.as_bytes()).unwrap();
        let edge = edge_where(&shape, |e| {
            matches!(e.curve, EdgeCurve::Bezier { .. }) && e.middle[1].abs() < 1e-9
        });
        let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        for z in [0.0, 2.5, 10.0] {
            let sides = edge_sides(&shape, edge, [5.0, 0.0, z]).unwrap();
            assert!(has(&sides, x, y, 1e-9), "{low} at {z}: {sides:?}");
            let back = [x, y].map(|v| v.map(|c| -c));
            assert!(
                has(&sides, back[1], back[0], 1e-9),
                "{low} at {z}: {sides:?}"
            );
        }
    }
}

#[test]
fn a_curve_that_starts_dead_has_its_way_on_whatever_its_parameter_runs_over() {
    // The wall over the poles 0, −1e-9, and 10, over 0 to 0.001 rather than 0 to 1: it starts
    // back at 2e-6 a unit, which is 2e-9 over all of it, and nothing.
    let brep = freecad_text(
        "side = Part.BSplineCurve()\n\
         side.buildFromPolesMultsKnots([V(0, 0, 0), V(-1e-9, 0, 0), V(10, 0, 0)], [3, 3], [0, 0.001], False, 2)\n\
         rest = [Part.makeLine(V(10, 0, 0), V(10, 10, 0)), Part.makeLine(V(10, 10, 0), V(0, 0, 0))]\n\
         shape = Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(0, 0, 4))",
    );
    let shape = from_text_brep(brep.as_bytes()).unwrap();
    let edge = edge_where(&shape, |e| {
        matches!(e.curve, EdgeCurve::Bspline { .. }) && e.start[2] == 0.0
    });
    let sides = edge_sides(&shape, edge, [0.0; 3]).unwrap();
    let (y, z) = ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert!(has(&sides, y.map(|c| -c), z, 1e-9), "{sides:?}");
    assert!(has(&sides, z.map(|c| -c), y, 1e-9), "{sides:?}");
}

/// The solid 4 up z on the face of the Bézier patch of `poles`, a row for each pole along u.
fn on_patch(poles: &[&[[f64; 3]]]) -> Shape {
    swept_patch(poles, [0.0, 0.0, 4.0])
}

/// The face of the Bézier patch of `poles`, a row for each pole along u, swept by `way`.
fn swept_patch(poles: &[&[[f64; 3]]], way: [f64; 3]) -> Shape {
    let brep = freecad_text(&format!(
        "poles = {poles:?}\n\
         patch = Part.BezierSurface()\n\
         patch.increase(len(poles) - 1, len(poles[0]) - 1)\n\
         for i, row in enumerate(poles):\n\
         \x20   for j, pole in enumerate(row):\n\
         \x20       patch.setPole(i + 1, j + 1, V(*pole))\n\
         shape = patch.toShape().extrude(V(*{way:?}))"
    ));
    from_text_brep(brep.as_bytes()).unwrap()
}

#[test]
fn a_twisted_patch_closed_to_a_point_has_the_normal_it_has_there_and_no_other_places() {
    // x = 10v, y = 10uv, z = 10uv²: a point at v = 0, and z = xy/10 beside it, so along its
    // side on the x axis it's down along (0, x/10, −1), over √(1 + x²/100). It stands with the
    // wall y = 0: 90° less arctan(x/10) inside, 90° at the tip, 45° at x = 10, and between
    // them arctan 2 (63.43494882292201°).
    let shape = on_patch(&[
        &[[0.0; 3], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
        &[[0.0; 3], [5.0, 5.0, 0.0], [10.0, 10.0, 10.0]],
    ]);
    let side = edge_at(&shape, [5.0, 0.0, 0.0]);
    for (x, want) in [(0.0, 90.0), (5.0, 63.434_948_822_922_01), (10.0, 45.0)] {
        let sides = edge_sides(&shape, side, [x, 0.0, 0.0]).unwrap();
        let slope: f64 = x / 10.0;
        let long = (1.0 + slope * slope).sqrt();
        let (out, into) = (
            [0.0, slope / long, -1.0 / long],
            [0.0, 1.0 / long, slope / long],
        );
        assert!(has(&sides, out, into, 1e-9), "{x}: {sides:?}");
        assert!(
            has(&sides, [0.0, -1.0, 0.0], [0.0, 0.0, 1.0], 1e-9),
            "{x}: {sides:?}"
        );
        let angle = inside_angle(&sides).unwrap();
        assert!((angle - want).abs() < 1e-7, "{x}: {angle}");
    }
}

#[test]
fn a_patch_that_closes_to_a_cusp_has_the_normal_beside_it() {
    // A flat leaf, x = v (10 + u) and y = v² (10 + u): a point at v = 0, which its two long
    // sides, y = x²/10 and y = x²/11, leave together along x. Du × Dv is v² (10 + u) up z,
    // everywhere but there. A right angle all along both, the tip among it.
    let row = |w: f64| [[0.0; 3], [w / 2.0, 0.0, 0.0], [w, w, 0.0]];
    let shape = on_patch(&[&row(10.0), &row(11.0)]);
    for (width, out) in [(10.0, 1.0), (11.0, -1.0)] {
        let middle = [width / 2.0, width / 4.0, 0.0];
        let side = edge_at(&shape, middle);
        for at in [middle, [0.0; 3]] {
            let sides = edge_sides(&shape, side, at).unwrap();
            let angle = inside_angle(&sides).unwrap();
            assert!((angle - 90.0).abs() < 1e-7, "{width} at {at:?}: {angle}");
        }
        // At the tip, the wall over the upper side, y = x²/10, is out along +y, and the other −y.
        let sides = edge_sides(&shape, side, [0.0; 3]).unwrap();
        let (y, z) = ([0.0, out, 0.0], [0.0, 0.0, 1.0]);
        assert!(has(&sides, y, z, 1e-6), "{width}: {sides:?}");
        assert!(
            has(&sides, z.map(|c| -c), y.map(|c| -c), 1e-6),
            "{width}: {sides:?}"
        );
    }
}

#[test]
fn a_cusp_turned_and_far_from_the_origin_has_its_right_angle_too() {
    // The leaf between y = x²/10 and y = x²/20, x = vw and y = v²w, turned about (1, 2, 3),
    // 100 mm and a metre from the origin, swept 4 along its own normal. A coordinate rounds by
    // 1e-14 and 1e-13 mm there, and beside the tip its width is the square of how far it is.
    for (place, within) in [([60.0, 64.0, 48.0], 1e-4), ([600.0, 640.0, 480.0], 1e-3)] {
        for turn in (1..9).map(|k| 20.0 * f64::from(k)) {
            let turned = rotation([1.0, 2.0, 3.0], turn);
            let put = |p: [f64; 3]| apply(&turned, p, place);
            let row = |w: f64| [[0.0; 3], [w / 2.0, 0.0, 0.0], [w, w, 0.0]].map(put);
            let up = apply(&turned, [0.0, 0.0, 4.0], [0.0; 3]);
            let shape = swept_patch(&[&row(10.0), &row(20.0)], up);
            for width in [10.0, 20.0] {
                let side = edge_at(&shape, put([width / 2.0, width / 4.0, 0.0]));
                let sides = edge_sides(&shape, side, place).unwrap();
                let angle = inside_angle(&sides).unwrap();
                assert!(
                    (angle - 90.0).abs() < within,
                    "{width} at {place:?}, {turn}°: {angle}"
                );
            }
        }
    }
}

#[test]
fn a_wall_that_leans_a_thousand_to_one_along_its_own_edge_has_its_normal() {
    // A triangle swept 1 up z and 1000 along x, the way its curved side runs: along that wall
    // its two directions are a thousandth of a radian apart, and it's still out along −y.
    let brep = freecad_text(
        "side = Part.BezierCurve()\n\
         side.setPoles([V(0, 0, 0), V(4, 0, 0), V(10, 0, 0)])\n\
         rest = [Part.makeLine(V(10, 0, 0), V(10, 10, 0)), Part.makeLine(V(10, 10, 0), V(0, 0, 0))]\n\
         shape = Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(1000, 0, 1))",
    );
    let shape = from_text_brep(brep.as_bytes()).unwrap();
    let sides = edge_sides(&shape, curved(&shape), [10.0, 0.0, 0.0]).unwrap();
    let (y, z) = ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert!(has(&sides, y.map(|c| -c), z, 1e-9), "{sides:?}");
    assert!(has(&sides, z.map(|c| -c), y, 1e-9), "{sides:?}");
}

#[test]
fn a_patchs_corner_where_its_two_sides_are_tangent_has_the_normal_beside_it() {
    // A flat leaf, x = 10 (u + v) and y = 10 (v² − u²), its sides (10u, −10u²) and (10v, 10v²)
    // both along x where they meet at the origin: Du × Dv is 200 (u + v) up z, nothing at that
    // corner alone. Up 4: along its lower side the wall there is out along −y, and the leaf
    // down, so a right angle.
    let row = |x: f64, y: f64| [[x, y, 0.0], [x + 5.0, y, 0.0], [x + 10.0, y + 10.0, 0.0]];
    let shape = on_patch(&[&row(0.0, 0.0), &row(5.0, 0.0), &row(10.0, -10.0)]);
    // Its middle, u = ½, is at (5, −2.5).
    let side = edge_at(&shape, [5.0, -2.5, 0.0]);
    let sides = edge_sides(&shape, side, [0.0; 3]).unwrap();
    let (y, z) = ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert!(has(&sides, y.map(|c| -c), z, 1e-6), "{sides:?}");
    assert!(has(&sides, z.map(|c| -c), y, 1e-6), "{sides:?}");
    let angle = inside_angle(&sides).unwrap();
    assert!((angle - 90.0).abs() < 1e-6, "{angle}");
}

#[test]
fn a_turned_patchs_corner_where_its_two_sides_are_tangent_has_the_normal_beside_it() {
    // A flat leaf, 10u + 6v along t = (2, 3, 6)/7 and 10 (v² − u²) along m = (3, −6, 2)/7: both
    // its sides leave the corner along t, by 10 and by 6, so that rounding is all that's left
    // of Du × Dv there. Beside it it's out along t × m = (6, 2, −3)/7, down. On its lower side
    // it's in along m, and the wall up z is out along (−3, 2, 0)/√13 and in along
    // (−12, −18, 13)/(7√13): 2/√13 between the two ways in, so arctan 3/2 inside.
    let pole = |i: u8, j: u8| {
        let t = f64::from(5 * i + 3 * j);
        let m = 10.0 * (f64::from(j / 2) - f64::from(i / 2));
        [2.0 * t + 3.0 * m, 3.0 * t - 6.0 * m, 6.0 * t + 2.0 * m].map(|c| c / 7.0)
    };
    let rows = [0, 1, 2].map(|i| [0, 1, 2].map(|j| pole(i, j)));
    let shape = on_patch(&[&rows[0], &rows[1], &rows[2]]);
    // The side's middle, u = ½, is at 5t − 2.5m.
    let side = edge_at(&shape, [2.5, 30.0, 25.0].map(|c| c / 7.0));
    let sides = edge_sides(&shape, side, [0.0; 3]).unwrap();
    let root = 13f64.sqrt();
    let leaf = [[6.0, 2.0, -3.0], [3.0, -6.0, 2.0]].map(|v| v.map(|c| c / 7.0));
    assert!(has(&sides, leaf[0], leaf[1], 1e-6), "{sides:?}");
    let out = [-3.0 / root, 2.0 / root, 0.0];
    let into = [-12.0, -18.0, 13.0].map(|c| c / (7.0 * root));
    assert!(has(&sides, out, into, 1e-6), "{sides:?}");
    let angle = inside_angle(&sides).unwrap();
    assert!((angle - 56.309_932_474_020_21).abs() < 1e-4, "{angle}");
}

#[test]
fn a_face_that_closes_on_itself_at_a_corner_has_the_corners_angle() {
    // A loop of one Bézier curve, (0, 0) out toward (10, −10) and back from (10, 10), up 4:
    // one wall, which meets itself at x = y = 0 square, by its two ways there, (1, −1)/√2
    // and (1, 1)/√2. Out of the body to each side of the corner, and in along each way.
    let brep = freecad_text(
        "side = Part.BezierCurve()\n\
         side.setPoles([V(0, 0, 0), V(10, -10, 0), V(10, 10, 0), V(0, 0, 0)])\n\
         shape = Part.Face(Part.Wire([side.toShape()])).extrude(V(0, 0, 4))",
    );
    let shape = from_text_brep(brep.as_bytes()).unwrap();
    let corner = edge_at(&shape, [0.0, 0.0, 2.0]);
    let sides = edge_sides(&shape, corner, [0.0, 0.0, 1.0]).unwrap();
    assert_eq!(sides.sides[0].face, sides.sides[1].face);
    let d = 0.5f64.sqrt();
    assert!(has(&sides, [-d, -d, 0.0], [d, -d, 0.0], 1e-9), "{sides:?}");
    assert!(has(&sides, [-d, d, 0.0], [d, d, 0.0], 1e-9), "{sides:?}");
    let angle = inside_angle(&sides).unwrap();
    assert!((angle - 90.0).abs() < 1e-7, "{angle}");
    // The loop at z = 0 is one closed edge, and both its ends are at that corner, as near: it's
    // read where it starts, along (1, −1)/√2 with the body to its left. A nanometre back along
    // its other end it's read there, where it comes in along (−1, −1)/√2.
    for (back, out, into, within) in [
        (0.0, [-d, -d], [d, d], 1e-9),
        (1e-6, [-d, d], [d, -d], 1e-6),
    ] {
        let at = [back * d, back * d, 0.0];
        let sides = edge_sides(&shape, curved(&shape), at).unwrap();
        let ([a, b], [c, e]) = (out, into);
        assert!(
            has(&sides, [a, b, 0.0], [0.0, 0.0, 1.0], within),
            "{back}: {sides:?}"
        );
        assert!(
            has(&sides, [0.0, 0.0, -1.0], [c, e, 0.0], within),
            "{back}: {sides:?}"
        );
    }
}

#[test]
fn a_face_with_no_normal_all_along_an_edge_is_refused_naming_it() {
    // The wall over a curve that starts dead: its surface runs only up z all along the upright
    // edge there, so it has no normal anywhere on it, nor any it tends to along it.
    for poles in [&[0.0, 0.0, 10.0][..], &[0.0, 0.0, 0.0, 0.0, 10.0]] {
        let shape = on_bezier(poles);
        let upright = edge_at(&shape, [0.0, 0.0, 2.0]);
        let faces = describe_whole(&shape).unwrap().faces;
        let SidesTrouble::NoNormal { face } = trouble(&shape, upright, [0.0, 0.0, 1.0]) else {
            panic!("answered");
        };
        assert!(
            !matches!(faces[face as usize - 1].surface, Surface::Plane { .. }),
            "Face{face}"
        );
    }
}

#[test]
fn an_edge_whose_direction_cant_be_told_is_refused_and_no_point() {
    // A triangle swept 4 up z, its short side a Bézier curve 1e-5 mm long. At the origin its
    // direction is as good as any's, but its wall is no wider than its poles could be out in a
    // file; at (6e5, 6.4e5, 4.8e5) a coordinate is kept to 1.2e-10 mm, which turns it by up to
    // 1.2e-5 of a radian, and rounding may more in working it out. One ten times as long has
    // both at the origin, and one a hundred times as long there too.
    let far = [6e5, 6.4e5, 4.8e5];
    for (long, place, wants) in [
        (1e-4, [0.0; 3], "both"),
        (1e-5, [0.0; 3], "a normal"),
        (1e-5, far, "a direction"),
        (1e-3, far, "both"),
    ] {
        let brep = freecad_text(&format!(
            "at = lambda x, y: V(*{place:?}) + V(x, y, 0)\n\
             side = Part.BezierCurve()\n\
             side.setPoles([at(0, 0), at({long:?} / 2, 0), at({long:?}, 0)])\n\
             rest = [Part.makeLine(at({long:?}, 0), at({long:?}, 10)), Part.makeLine(at({long:?}, 10), at(0, 0))]\n\
             shape = Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(0, 0, 4))",
        ));
        let shape = from_text_brep(brep.as_bytes()).unwrap();
        let edge = edge_where(&shape, |e| {
            matches!(e.curve, EdgeCurve::Bezier { .. }) && e.start[2] == place[2]
        });
        if wants == "both" {
            let sides = edge_sides(&shape, edge, place).unwrap();
            let angle = inside_angle(&sides).unwrap();
            assert!((angle - 90.0).abs() < 0.02, "{long} at {place:?}: {angle}");
        } else {
            let got = trouble(&shape, edge, place);
            let refused = match got {
                SidesTrouble::NoNormal { .. } => "a normal",
                SidesTrouble::NoDirection => "a direction",
                _ => "neither",
            };
            assert_eq!(refused, wants, "{long} at {place:?}: {got:?}");
        }
    }
    // And one that starts dead and sets off along (1, −1), but has turned along x by 1e-12 mm on:
    // 3t² (1e-3, −1e-3) + 1000t³ (1, 0), nearly. It turns too fast there to tell, and nowhere
    // else on it.
    let brep = freecad_text(
        "side = Part.BezierCurve()\n\
         side.setPoles([V(0, 0, 0), V(0, 0, 0), V(1e-3, -1e-3, 0), V(1000, 0, 0)])\n\
         rest = [Part.makeLine(V(1000, 0, 0), V(1000, 10, 0)), Part.makeLine(V(1000, 10, 0), V(0, 0, 0))]\n\
         shape = Part.Face(Part.Wire([side.toShape()] + rest)).extrude(V(0, 0, 4))",
    );
    let shape = from_text_brep(brep.as_bytes()).unwrap();
    let edge = curved(&shape);
    assert_eq!(trouble(&shape, edge, [0.0; 3]), SidesTrouble::NoDirection);
    let sides = edge_sides(&shape, edge, [1000.0, 0.0, 0.0]).unwrap();
    assert!((inside_angle(&sides).unwrap() - 90.0).abs() < 1e-7);
}

// ---- What OCCT approximates ----

/// A rod of radius 5 along z with a branch of radius 3 along +x fused to it.
fn branched() -> Shape {
    let along_z = |radius, height| make(&Primitive::Cylinder { radius, height }).unwrap();
    let rod = translate(&along_z(5.0, 20.0), [0.0, 0.0, -10.0])
        .unwrap()
        .shape;
    let turned = Placement::Rotation {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 1.0, 0.0],
        },
        angle: PI / 2.0,
    };
    copies(CopiesOp::Fuse, &rod, &along_z(3.0, 15.0), &[turned], false)
        .unwrap()
        .shape
}

/// The numbers of the edges of `shape` that are neither lines nor circles.
fn free_curves(shape: &Shape) -> Vec<u32> {
    (1..)
        .zip(&describe_whole(shape).unwrap().edges)
        .filter(|(_, e)| !matches!(e.curve, EdgeCurve::Line | EdgeCurve::Circle { .. }))
        .map(|(number, _)| number)
        .collect()
}

#[test]
fn an_inner_edge_occt_approximates_and_the_fillet_on_it_are_within_a_millionth_of_a_degree() {
    // Where the branch meets the rod, at (√(25 − y²), y, z) with y² + z² = 9, the rod is out
    // along (x, y, 0)/5 and the branch along (0, y, z)/3, an inner corner: a whole turn less
    // the angle whose cosine is less their dot, −y²/15. 270° at (5, 0, 3).
    let shape = branched();
    let meeting = free_curves(&shape);
    let mut asked = 0;
    for turn in 0..48 {
        let a = 2.0 * PI * f64::from(turn) / 48.0;
        let (y, z) = (3.0 * libm::cos(a), 3.0 * libm::sin(a));
        let at = [libm::sqrt(25.0 - y * y), y, z];
        for &edge in &meeting {
            let Ok(sides) = edge_sides(&shape, edge, at) else {
                continue;
            };
            let want = 360.0 - libm::acos(-y * y / 15.0) * 180.0 / PI;
            let angle = inside_angle(&sides).unwrap();
            assert!((angle - want).abs() < 1e-6, "{at:?}: {angle}°, not {want}°");
            asked += 1;
        }
    }
    assert!(asked >= 48, "{asked}");
    // Filleted by 1, every edge of the fillet's own faces is smooth: 180°, though OCCT finds
    // it by marching along the two.
    let rounded = fillet(&shape, &meeting, 1.0).unwrap().shape;
    let faces = describe_whole(&rounded).unwrap().faces;
    let mut smooth = 0;
    for (number, e) in (1..).zip(&describe_whole(&rounded).unwrap().edges) {
        if e.curve == EdgeCurve::Degenerated {
            continue;
        }
        for at in [e.start, e.middle, e.end] {
            let sides = edge_sides(&rounded, number, at).unwrap();
            let of_the_fillet = sides.sides.iter().any(|side| {
                !matches!(
                    faces[side.face as usize - 1].surface,
                    Surface::Plane { .. } | Surface::Cylinder { .. }
                )
            });
            if of_the_fillet {
                let angle = inside_angle(&sides).unwrap();
                assert!(
                    (angle - 180.0).abs() < 1e-6,
                    "Edge{number} at {at:?}: {angle}°"
                );
                smooth += 1;
            }
        }
    }
    assert!(smooth >= 6, "{smooth}");
}

/// How many edges of `shape` are inner, outer, smooth, and points, each other one asked about
/// at its middle: a hundredth of a millimetre along the line halfway through the angle inside,
/// from one face's way in, is in the body by OCCT's classifier, which knows nothing of the
/// sides, and as far the other way is out of it. And the angles of the inner ones.
fn halfway(shape: &Shape) -> ([u32; 4], Vec<f64>) {
    let (mut counts, mut angles) = ([0; 4], Vec::new());
    for (number, e) in (1..).zip(&describe_whole(shape).unwrap().edges) {
        if e.curve == EdgeCurve::Degenerated {
            assert_eq!(trouble(shape, number, e.middle), SidesTrouble::Degenerate);
            counts[3] += 1;
            continue;
        }
        let sides = edge_sides(shape, number, e.middle)
            .unwrap_or_else(|e| panic!("Edge{number}: {e} ({:?})", e.refusal()));
        let angle = inside_angle(&sides).unwrap();
        // Turned from the first's way in through the body, away from its outward normal.
        let half = angle * PI / 360.0;
        let [first, _] = &sides.sides;
        let along =
            [0, 1, 2].map(|k| libm::cos(half) * first.into[k] - libm::sin(half) * first.normal[k]);
        let step = |by: f64| [0, 1, 2].map(|k| sides.at[k] + by * along[k]);
        let place = |by| classify(shape, step(by)).unwrap();
        assert_eq!(place(0.01), PointPlace::Inside, "Edge{number}: {angle}°");
        assert_eq!(place(-0.01), PointPlace::Outside, "Edge{number}: {angle}°");
        if angle > 181.0 {
            counts[0] += 1;
            angles.push(angle);
        } else if angle < 179.0 {
            counts[1] += 1;
        } else {
            counts[2] += 1;
        }
    }
    (counts, angles)
}

#[test]
fn halfway_between_a_bodys_faces_is_inside_it_and_the_other_way_outside() {
    // NIST's CTC 01, 322 edges, each counted from the file's own planes, cylinders, cones, and
    // curves, without OCCT. Its only inner ones are where two drilled holes, each in halves,
    // meet their 118° points: 59° off the axis, so 180 − 59 = 121° in the hole, and 239° in
    // the body. Each half's tip is a point.
    let part = from_text_brep(&text("nist_ctc_01_asme1_ap242-e1.brep")).unwrap();
    let (counts, angles) = halfway(&part);
    assert_eq!(counts, [4, 216, 98, 4]);
    for angle in angles {
        assert!((angle - 239.0).abs() < 1e-6, "{angle}");
    }
    // An L's 18 edges, one of them inner.
    let corners = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 5.0],
        [5.0, 5.0],
        [5.0, 20.0],
        [0.0, 20.0],
    ];
    let points = corners.iter().map(|&[x, y]| [x, y, 0.0]).collect();
    let bracket = extrude(&Profile { points }, 30.0, None).unwrap().shape;
    assert_eq!(halfway(&bracket), ([1, 17, 0, 0], vec![270.0]));
    // Two rods' meeting is inner all along, its angle from 233.13° (360 − arccos −0.6) where
    // they're level to 270° at the top, on an edge OCCT approximates.
    let joined = branched();
    let (counts, angles) = halfway(&joined);
    assert_eq!(counts[0] as usize, free_curves(&joined).len());
    for angle in angles {
        assert!((233.13..=270.0 + 1e-6).contains(&angle), "{angle}");
    }
}

// ---- The same request again ----

#[test]
fn the_same_request_gives_the_same_bits_here_and_in_fresh_workers() {
    let part = from_text_brep(&text("nist_ctc_01_asme1_ap242-e1.brep")).unwrap();
    let joined = branched();
    let bits = |sides: &EdgeSides| {
        let mut all = sides.at.to_vec();
        for side in &sides.sides {
            all.extend(side.normal);
            all.extend(side.into);
        }
        let faces = sides.sides.map(|side| side.face);
        (faces, all.iter().map(|c| c.to_bits()).collect::<Vec<_>>())
    };
    let mut workers = [kernel(), kernel()];
    let some: Vec<u32> = (1..=322).step_by(23).collect();
    for (what, shape, edges) in [
        ("CTC 01", &part, some),
        ("joined", &joined, free_curves(&joined)),
    ] {
        let described = describe_whole(shape).unwrap().edges;
        for edge in edges {
            let at = described[edge as usize - 1].middle;
            let here = bits(&edge_sides(shape, edge, at).unwrap());
            assert_eq!(bits(&edge_sides(shape, edge, at).unwrap()), here, "{what}");
            for worker in &mut workers {
                let request = KernelRequest::edge_sides(&data(shape), edge, at).unwrap();
                let through = worker.run(request).unwrap();
                assert_eq!(bits(&through), here, "{what}: Edge{edge}");
            }
        }
    }
}

// ---- Properties: a wedge of any angle, and a cone of any slope, placed anywhere ----

/// An angle inside a body, near nothing, a half turn, and a whole one among them.
fn turn() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(0.2),
        Just(1.0),
        Just(90.0),
        Just(91.0),
        Just(179.99),
        Just(180.01),
        Just(181.0),
        Just(270.0),
        Just(359.8),
        1.0..359.0f64,
    ]
}

/// A way to turn a body, and how far to move it.
fn placed() -> impl Strategy<Value = ([[f64; 3]; 3], [f64; 3])> {
    let axis = (0.0..PI, 0.0..2.0 * PI).prop_map(|(p, a)| direction(p, a));
    let offset = prop_oneof![
        Just([0.0; 3]),
        [-100.0..100.0f64, -100.0..100.0f64, -100.0..100.0f64],
        Just([1e5, -1e5, 1e5]),
    ];
    (axis, 0.0..360.0f64, offset).prop_map(|(axis, by, offset)| (rotation(axis, by), offset))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn a_wedge_of_any_angle_placed_anywhere_has_its_sides_and_its_angle(
        angle in turn(),
        (turned, offset) in placed(),
        along in prop_oneof![Just(0.0), Just(1.0), 0.0..1.0f64],
    ) {
        // A slice of a round of radius 10, `angle` wide, its straight sides from the middle
        // at 0° and `angle`, between them corners no more than 60° apart.
        let at = |degrees: f64| {
            let a = degrees * PI / 180.0;
            [libm::cos(a), libm::sin(a), 0.0]
        };
        let steps = (angle / 60.0).ceil();
        let mut corners = vec![[0.0; 3]];
        for k in 0..=steps as u32 {
            corners.push(at(angle * f64::from(k) / steps).map(|c| 10.0 * c));
        }
        let points = corners.iter().map(|&p| apply(&turned, p, offset)).collect();
        let shape = extrude(&Profile { points }, 4.0, None).unwrap().shape;
        let edge = edge_at(&shape, apply(&turned, [0.0, 0.0, 2.0], offset));
        let point = apply(&turned, [0.0, 0.0, 4.0 * along], offset);
        let sides = edge_sides(&shape, edge, point).unwrap();
        let got = inside_angle(&sides).unwrap();
        // Coordinates to 1e5 are to 1.5e-11, over sides of 10: 1e-10 degrees or so.
        prop_assert!((got - angle).abs() < 1e-8, "{got}°, not {angle}°");
        let turn = |v| apply(&turned, v, [0.0; 3]);
        let [c, s, _] = at(angle);
        // And at 0.2° the wedge is 0.035 across, so its own plane is off by 1e-9 there.
        prop_assert!(has(&sides, turn([0.0, -1.0, 0.0]), turn([1.0, 0.0, 0.0]), 1e-8));
        prop_assert!(has(&sides, turn([-s, c, 0.0]), turn([c, s, 0.0]), 1e-8));
    }

    #[test]
    fn a_cone_of_any_slope_has_it_at_its_rims_all_round(
        radius1 in 0.5..50.0f64,
        radius2 in 0.5..50.0f64,
        height in 0.5..50.0f64,
        round in 0.0..2.0 * PI,
    ) {
        prop_assume!((radius1 - radius2).abs() > 1e-3);
        let shape = make(&Primitive::Cone { radius1, radius2, height }).unwrap();
        let edges = describe_whole(&shape).unwrap().edges;
        // The side leans in by the two radii's difference over the height.
        let slope = libm::atan2(height, radius1 - radius2) * 180.0 / PI;
        for (z, radius, want) in [(0.0, radius1, slope), (height, radius2, 180.0 - slope)] {
            let rim = edges
                .iter()
                .position(|e| matches!(
                    e.curve,
                    EdgeCurve::Circle { axis, .. } if (axis.origin[2] - z).abs() < 1e-9
                ))
                .unwrap() as u32 + 1;
            let point = [radius * libm::cos(round), radius * libm::sin(round), z];
            let sides = edge_sides(&shape, rim, point).unwrap();
            let got = inside_angle(&sides).unwrap();
            prop_assert!((got - want).abs() < 1e-9, "{got}°, not {want}° at z = {z}");
        }
    }
}
