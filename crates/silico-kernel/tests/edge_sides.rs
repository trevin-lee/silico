//! An edge's two sides at a point (`silico_kernel::edge_sides`, `Op::EdgeSides`,
//! docs/design/simulation.md, section 8): each face's outward normal, the way into it, and
//! the angle inside the body the core works out from them (`simulation::inside_angle`). Outer
//! and inner corners, wedges, a blade and a slit, a cylinder's and a hole's rims and seams,
//! fillets' smooth edges, cones, a cone's tip, a sphere's pole, a tip whose wall is tangent to
//! its axis, and a loft's point, a sphere cut by a plane, a body turned, moved, and mirrored,
//! and an edge OCCT only approximates; where a point is on an edge; and every refusal. Every
//! expected value is by hand.

use super::brep_fixture::{fixture, text};
use super::cube_elements::{cube, edge_at, edge_between, edge_where, trouble};
use super::geometry::{apply, rotation};
use super::kernel::kernel;

use silico_core::ErrorCode;
use silico_core::kernel::KernelRequest;
use silico_core::simulation::{inside_angle, sides_trouble};
use silico_kernel::{
    Curve, FaceRegions, LoftPart, Primitive, Region, Shape, SketchPlane, boolean, copies,
    describe_whole, edge_sides, extrude, fillet, from_brep, from_text_brep, loft, make, make_faces,
    revolution, revolve, test_ops, to_brep, translate,
};
use silico_protocol::{
    Axis, Blob, BooleanOp, CopiesOp, EdgeCurve, EdgeSide, EdgeSides, ElementKind, ElementRef,
    FaceOrientation, Placement, Profile, Refusal, ShapeData, SidesTrouble,
};

const PI: f64 = std::f64::consts::PI;
const SQRT_2: f64 = std::f64::consts::SQRT_2;
/// arccos 0.6, in degrees: the angle of a 3-4-5 triangle between its sides of 3 and 5.
const ACOS_3_5: f64 = 53.130_102_354_155_98;

/// The number of the one whole circle or arc at `height` in z.
fn rim_at(shape: &Shape, height: f64) -> u32 {
    edge_where(
        shape,
        |e| matches!(e.curve, EdgeCurve::Circle { axis, .. } if (axis.origin[2] - height).abs() < 1e-9),
    )
}

#[track_caller]
fn assert_point(what: &str, got: [f64; 3], want: [f64; 3], within: f64) {
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() <= within),
        "{what}: got {got:?}, want {want:?}"
    );
}

/// That `got` has the two sides `want`, each a normal and a way in, whichever face is first.
#[track_caller]
fn assert_sides(what: &str, got: &EdgeSides, want: [[[f64; 3]; 2]; 2], within: f64) {
    let off = |side: &EdgeSide, [normal, into]: [[f64; 3]; 2]| {
        (0..3)
            .map(|k| {
                f64::max(
                    (side.normal[k] - normal[k]).abs(),
                    (side.into[k] - into[k]).abs(),
                )
            })
            .fold(0.0, f64::max)
    };
    let [a, b] = &got.sides;
    let straight = off(a, want[0]).max(off(b, want[1]));
    let crossed = off(a, want[1]).max(off(b, want[0]));
    assert!(
        straight.min(crossed) <= within,
        "{what}: got {got:?}, want {want:?}"
    );
}

#[track_caller]
fn assert_angle(what: &str, got: &EdgeSides, want: f64, within: f64) {
    let angle = inside_angle(got).unwrap_or_else(|| panic!("{what}: no angle in {got:?}"));
    assert!(
        (angle - want).abs() <= within,
        "{what}: got {angle}°, want {want}°"
    );
}

/// The solid of `corners`, counterclockwise in the xy plane, `height` up z.
fn prism(corners: &[[f64; 2]], height: f64) -> Shape {
    let points = corners.iter().map(|&[x, y]| [x, y, 0.0]).collect();
    extrude(&Profile { points }, height, None).unwrap().shape
}

fn boxed(size: [f64; 3], at: [f64; 3]) -> Shape {
    let [dx, dy, dz] = size;
    let made = make(&Primitive::Box { dx, dy, dz }).unwrap();
    translate(&made, at).unwrap().shape
}

const ABOUT_Z: Axis = Axis {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
};

/// The one face on `plane` inside `outer`.
fn flat(plane: SketchPlane, outer: Vec<Curve>) -> Shape {
    let regions = vec![Region {
        outer,
        holes: vec![],
    }];
    make_faces(&FaceRegions { plane, regions }).unwrap().shape
}

fn unit(axis: usize, way: f64) -> [f64; 3] {
    let mut out = [0.0; 3];
    out[axis] = way;
    out
}

/// The two sides of the edge at `middle` of the box from `low` to `high`: of each of the two
/// planes it's on, the axis outward, and the axis away from the other plane.
fn boxs_sides(low: [f64; 3], high: [f64; 3], middle: [f64; 3]) -> [[[f64; 3]; 2]; 2] {
    let on: Vec<(usize, f64)> = (0..3)
        .filter_map(|k| match middle[k] {
            c if (c - low[k]).abs() < 1e-9 => Some((k, -1.0)),
            c if (c - high[k]).abs() < 1e-9 => Some((k, 1.0)),
            _ => None,
        })
        .collect();
    let [(a, out_a), (b, out_b)] = on[..] else {
        panic!("{middle:?} is on no edge of the box")
    };
    [
        [unit(a, out_a), unit(b, -out_b)],
        [unit(b, out_b), unit(a, -out_a)],
    ]
}

// ---- Corners ----

#[test]
fn every_edge_of_a_box_is_its_two_faces_out_and_a_right_angle_all_along_it() {
    let shape = cube(10.0);
    let edges = describe_whole(&shape).unwrap().edges;
    assert_eq!(edges.len(), 12);
    for (number, edge) in (1..).zip(&edges) {
        let [a, b] = boxs_sides([0.0; 3], [10.0; 3], edge.middle);
        // Face1 is x = 0, Face2 x = 10, Face3 y = 0, and so on: two an axis, the low one first.
        let face = |[normal, _]: [[f64; 3]; 2]| {
            let axis = (0..3).find(|&k| normal[k] != 0.0).unwrap();
            2 * axis as u32 + if normal[axis] > 0.0 { 2 } else { 1 }
        };
        // At an end, where a third face meets, the edge's own two are answered all the same.
        for at in [edge.middle, edge.start, edge.end] {
            let sides = edge_sides(&shape, number, at).unwrap();
            // A box's are exact, and the axis with the lower number has the lower faces.
            let want = EdgeSides {
                at,
                sides: [a, b].map(|side| EdgeSide {
                    face: face(side),
                    normal: side[0],
                    into: side[1],
                }),
            };
            assert_eq!(sides, want, "Edge{number} at {at:?}");
            assert_eq!(inside_angle(&sides), Some(90.0), "Edge{number} at {at:?}");
        }
    }
}

#[test]
fn an_ls_inner_corner_has_270_degrees_inside_it_and_its_others_90() {
    // An L of legs 20 and thickness 5: its inner corner at (5, 5), the leg along x below it
    // (its top out along +y, running on in +x) and the leg along y beside it.
    let shape = prism(
        &[
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 5.0],
            [5.0, 5.0],
            [5.0, 20.0],
            [0.0, 20.0],
        ],
        30.0,
    );
    let inner = edge_at(&shape, [5.0, 5.0, 15.0]);
    let sides = edge_sides(&shape, inner, [5.0, 5.0, 7.0]).unwrap();
    let (x, y) = (unit(0, 1.0), unit(1, 1.0));
    assert_sides("inner", &sides, [[y, x], [x, y]], 0.0);
    assert_eq!(sides.at, [5.0, 5.0, 7.0]);
    assert_eq!(inside_angle(&sides), Some(270.0));
    for corner in [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 5.0],
        [5.0, 20.0],
        [0.0, 20.0],
    ] {
        let at = [corner[0], corner[1], 15.0];
        let sides = edge_sides(&shape, edge_at(&shape, at), at).unwrap();
        assert_eq!(inside_angle(&sides), Some(90.0), "{corner:?}");
    }
}

#[test]
fn a_wedges_edge_has_the_wedges_angle() {
    // A triangle with sides of 10 either side of an angle at the origin: at 30°, its third
    // corner (5√3, 5) and its other two angles 75°; at 120°, (−5, 5√3) and 30°.
    let root = 3f64.sqrt();
    for (third, at_origin, others) in [
        ([5.0 * root, 5.0], 30.0, 75.0),
        ([-5.0, 5.0 * root], 120.0, 30.0),
    ] {
        let shape = prism(&[[0.0, 0.0], [10.0, 0.0], third], 4.0);
        for (corner, want) in [
            ([0.0, 0.0], at_origin),
            ([10.0, 0.0], others),
            (third, others),
        ] {
            let at = [corner[0], corner[1], 2.0];
            let sides = edge_sides(&shape, edge_at(&shape, at), at).unwrap();
            assert_angle(&format!("{at_origin}° at {corner:?}"), &sides, want, 1e-12);
        }
        // The face along y = 0 is out along −y and runs in along +x, from the origin.
        let sides = edge_sides(&shape, edge_at(&shape, [0.0, 0.0, 2.0]), [0.0; 3]).unwrap();
        let c = [third[0] / 10.0, third[1] / 10.0, 0.0];
        let want = [
            [unit(1, -1.0), unit(0, 1.0)],
            // The slant: out to the left of its way out from the origin.
            [[-c[1], c[0], 0.0], c],
        ];
        assert_sides(&format!("{at_origin}°"), &sides, want, 1e-14);
    }
}

#[test]
fn a_blades_edge_and_a_slits_are_told_apart() {
    // A blade 10 long and 0.03 thick at its back: arctan(3/1000), by its series (x − x³/3 +
    // x⁵/5), is 0.0029999910000486 rad, 0.17188682°. A block with that blade cut out of it,
    // its tip at (10, 10), has the rest of a turn there.
    let thin = 0.002_999_991_000_048_6 * 180.0 / PI;
    let blade = prism(&[[0.0, 0.0], [10.0, 0.0], [10.0, 0.03]], 5.0);
    let sides = edge_sides(&blade, edge_at(&blade, [0.0, 0.0, 2.5]), [0.0, 0.0, 2.5]).unwrap();
    assert_angle("the blade", &sides, thin, 1e-11);
    let slit = prism(
        &[
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 10.0],
            [10.0, 10.0],
            [20.0, 10.03],
            [20.0, 20.0],
            [0.0, 20.0],
        ],
        5.0,
    );
    let tip = [10.0, 10.0, 2.5];
    let sides = edge_sides(&slit, edge_at(&slit, tip), tip).unwrap();
    assert_angle("the slit", &sides, 360.0 - thin, 1e-11);
}

// ---- Round edges, seams, and smooth ones ----

/// Points round a circle whose cosines and sines are exact, a 3-4-5 triangle's.
const ROUND: [[f64; 2]; 6] = [
    [1.0, 0.0],
    [0.6, 0.8],
    [-0.6, 0.8],
    [-0.8, -0.6],
    [0.0, -1.0],
    [0.96, -0.28],
];

/// The orientation OCCT gives the wall in `sides`, the face that's out sideways, not up or down.
fn wall_of(shape: &Shape, sides: &EdgeSides) -> FaceOrientation {
    let upright: Vec<&EdgeSide> = sides
        .sides
        .iter()
        .filter(|side| side.normal[2].abs() < 0.5)
        .collect();
    let [wall] = upright[..] else {
        panic!("{upright:?}")
    };
    describe_whole(shape).unwrap().faces[wall.face as usize - 1].orientation
}

#[test]
fn a_cylinders_rims_are_right_angles_all_round_and_its_wall_a_reversed_face() {
    // Radius 4, height 10: at a rim, the flat end out along z and in toward the axis, the
    // wall out from the axis and in along z.
    let shape = make(&Primitive::Cylinder {
        radius: 4.0,
        height: 10.0,
    })
    .unwrap();
    for (height, out) in [(0.0, -1.0), (10.0, 1.0)] {
        let rim = rim_at(&shape, height);
        for [c, s] in ROUND {
            let at = [4.0 * c, 4.0 * s, height];
            let sides = edge_sides(&shape, rim, at).unwrap();
            let want = [[unit(2, out), [-c, -s, 0.0]], [[c, s, 0.0], unit(2, -out)]];
            assert_sides(&format!("{at:?}"), &sides, want, 1e-14);
            assert_point("at", sides.at, at, 1e-14);
            assert_angle(&format!("{at:?}"), &sides, 90.0, 1e-13);
            // OCCT makes the wall's surface facing the axis, and reverses the face.
            assert_eq!(wall_of(&shape, &sides), FaceOrientation::Reversed);
        }
    }
}

#[test]
fn a_seam_is_one_face_on_both_sides_and_smooth() {
    // The cylinder's wall closes at x = 4: one face twice, out along x, in along ±y; and
    // first the side it has where the edge runs along its own curve.
    let shape = make(&Primitive::Cylinder {
        radius: 4.0,
        height: 10.0,
    })
    .unwrap();
    let described = describe_whole(&shape).unwrap();
    let seam = edge_at(&shape, [4.0, 0.0, 5.0]);
    let edge = &described.edges[seam as usize - 1];
    let up = (edge.end[2] - edge.start[2]).signum();
    for z in [0.0, 5.0, 10.0] {
        let sides = edge_sides(&shape, seam, [4.0, 0.0, z]).unwrap();
        let [first, second] = &sides.sides;
        assert_eq!(first.face, second.face);
        // Its surface's own normal is along x, or against it if the face is reversed; crossed
        // with the edge up z, x × z = −y, that's the way in to the left of the edge.
        let facing = match described.faces[first.face as usize - 1].orientation {
            FaceOrientation::Forward => 1.0,
            FaceOrientation::Reversed => -1.0,
            other => panic!("{other:?}"),
        };
        let left = -up * facing;
        let want = [
            [unit(0, 1.0), unit(1, left)],
            [unit(0, 1.0), unit(1, -left)],
        ];
        for (side, [normal, into]) in [first, second].into_iter().zip(want) {
            assert_point("out", side.normal, normal, 1e-15);
            assert_point("in", side.into, into, 1e-15);
        }
        assert_angle("the seam", &sides, 180.0, 1e-13);
    }
}

#[test]
fn a_holes_rim_is_a_right_angle_and_its_wall_a_forward_face_out_toward_the_axis() {
    // A 40 × 40 × 5 plate with a hole of radius 4 through (20, 20).
    let plate = boxed([40.0, 40.0, 5.0], [0.0; 3]);
    let drill = make(&Primitive::Cylinder {
        radius: 4.0,
        height: 7.0,
    })
    .unwrap();
    let drill = translate(&drill, [20.0, 20.0, -1.0]).unwrap().shape;
    let shape = boolean(BooleanOp::Cut, &plate, &drill).unwrap().shape;
    for (height, out) in [(0.0, -1.0), (5.0, 1.0)] {
        let rim = rim_at(&shape, height);
        for [c, s] in ROUND {
            let at = [20.0 + 4.0 * c, 20.0 + 4.0 * s, height];
            let sides = edge_sides(&shape, rim, at).unwrap();
            // The plate's face runs on away from the hole; the wall is out into the hole.
            let want = [[unit(2, out), [c, s, 0.0]], [[-c, -s, 0.0], unit(2, -out)]];
            assert_sides(&format!("{at:?}"), &sides, want, 1e-14);
            assert_angle(&format!("{at:?}"), &sides, 90.0, 1e-12);
            // The drill's wall, turned over: its surface faces the axis, and so out.
            assert_eq!(wall_of(&shape, &sides), FaceOrientation::Forward);
        }
    }
    // Its seam: out toward the axis on both sides.
    let seam = edge_at(&shape, [24.0, 20.0, 2.5]);
    let sides = edge_sides(&shape, seam, [24.0, 20.0, 1.0]).unwrap();
    let toward = unit(0, -1.0);
    let want = [[toward, unit(1, 1.0)], [toward, unit(1, -1.0)]];
    assert_sides("the hole's seam", &sides, want, 1e-14);
    assert_angle("the hole's seam", &sides, 180.0, 1e-12);
}

#[test]
fn where_a_fillet_runs_out_the_body_is_smooth_outside_and_in() {
    // The L's outer corner at the origin and its inner one at (5, 5), each rounded by 2: the
    // outer's two edges at (2, 0) and (0, 2), out along −y and −x; the inner's at (7, 5) and
    // (5, 7), out along +y and +x.
    let corners = [
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 5.0],
        [5.0, 5.0],
        [5.0, 20.0],
        [0.0, 20.0],
    ];
    let bracket = prism(&corners, 30.0);
    let rounded = [
        edge_at(&bracket, [0.0, 0.0, 15.0]),
        edge_at(&bracket, [5.0, 5.0, 15.0]),
    ];
    let shape = fillet(&bracket, &rounded, 2.0).unwrap().shape;
    for (at, normal) in [
        ([2.0, 0.0], unit(1, -1.0)),
        ([0.0, 2.0], unit(0, -1.0)),
        ([7.0, 5.0], unit(1, 1.0)),
        ([5.0, 7.0], unit(0, 1.0)),
    ] {
        let edge = edge_at(&shape, [at[0], at[1], 15.0]);
        let sides = edge_sides(&shape, edge, [at[0], at[1], 4.0]).unwrap();
        // Along the flat, one way and the other.
        let along = if normal[0] == 0.0 { 0 } else { 1 };
        let want = [[normal, unit(along, 1.0)], [normal, unit(along, -1.0)]];
        assert_sides(&format!("{at:?}"), &sides, want, 1e-9);
        assert_ne!(sides.sides[0].face, sides.sides[1].face);
        assert_angle(&format!("{at:?}"), &sides, 180.0, 1e-7);
    }
}

// ---- Cones, spheres, and what else comes to a point ----

/// A quarter turn about z of the triangle of the axis up to `height`, `radius` out along x at
/// its foot, and its tip at `x`: on the axis at 0, short of it over 0, and past it under.
fn quarter_cone(radius: f64, height: f64, x: f64) -> Shape {
    let points = vec![[0.0; 3], [radius, 0.0, 0.0], [x, 0.0, height]];
    revolve(&Profile { points }, &ABOUT_Z, 90.0).unwrap().shape
}

#[test]
fn a_cones_rims_are_its_slope_and_the_rest_of_a_half_turn() {
    // Radius 10 to 4 over 6: a side falling at 45°, so 45° inside at the wide rim and 135° at
    // the narrow one. Its side is out along (1, 0, 1)/√2 at angle 0.
    let shape = make(&Primitive::Cone {
        radius1: 10.0,
        radius2: 4.0,
        height: 6.0,
    })
    .unwrap();
    let d = 1.0 / SQRT_2;
    for (radius, height, out, want) in [(10.0, 0.0, -1.0, 45.0), (4.0, 6.0, 1.0, 135.0)] {
        let rim = rim_at(&shape, height);
        for [c, s] in ROUND {
            let at = [radius * c, radius * s, height];
            let sides = edge_sides(&shape, rim, at).unwrap();
            let side = [c * d, s * d, d];
            // Up the side from the wide rim, down it from the narrow one.
            let into = [out * c * d, out * s * d, -out * d];
            let sides_by_hand = [[unit(2, out), [-c, -s, 0.0]], [side, into]];
            assert_sides(&format!("{at:?}"), &sides, sides_by_hand, 1e-14);
            assert_angle(&format!("{at:?}"), &sides, want, 1e-12);
        }
    }
}

#[test]
fn an_edge_to_a_cones_tip_has_the_normal_the_cone_tends_to_there() {
    // A quarter of a cone, radius 5 and height 6: a right triangle turned 90° about z. On its
    // flat at y = 0 its slant runs from (5, 0, 0) to the tip (0, 0, 6), where the cone's
    // surface has no normal; along the slant it's (6, 0, 5)/√61 all the way.
    let shape = quarter_cone(5.0, 6.0, 0.0);
    let (n, d) = (61f64.sqrt(), 1.0 / 61f64.sqrt());
    assert!((n * d - 1.0).abs() < 1e-15);
    let slope = [6.0 * d, 0.0, 5.0 * d];
    let slant = edge_at(&shape, [2.5, 0.0, 3.0]);
    for at in [[5.0, 0.0, 0.0], [2.5, 0.0, 3.0], [0.0, 0.0, 6.0]] {
        let sides = edge_sides(&shape, slant, at).unwrap();
        let want = [[slope, unit(1, 1.0)], [unit(1, -1.0), slope.map(|c| -c)]];
        assert_sides(&format!("{at:?}"), &sides, want, 1e-12);
        assert_angle(&format!("{at:?}"), &sides, 90.0, 1e-10);
    }
    // The other flat, x = 0, turned from the first: the limit from its own slant.
    let other = edge_at(&shape, [0.0, 2.5, 3.0]);
    let sides = edge_sides(&shape, other, [0.0, 0.0, 6.0]).unwrap();
    let slope = [0.0, 6.0 * d, 5.0 * d];
    let want = [[slope, unit(0, 1.0)], [unit(0, -1.0), slope.map(|c| -c)]];
    assert_sides("the other slant's tip", &sides, want, 1e-12);
    // And the edge the two flats share ends at the tip too.
    let axis = edge_at(&shape, [0.0, 0.0, 3.0]);
    let sides = edge_sides(&shape, axis, [0.0, 0.0, 6.0]).unwrap();
    assert_angle("the axis at the tip", &sides, 90.0, 1e-12);
}

#[test]
fn a_tip_has_the_normal_the_cone_tends_to_whatever_its_radius_there_rounds_to() {
    // At a cone's tip OCCT's radius is what rounding leaves of nothing, of either sign: below
    // it, the surface's own normal there is of the cone's other half, into the body. A right
    // angle either way, the slant out along (h, 0, r)/√(r² + h²).
    for radius in 1..=12 {
        for height in 1..=12 {
            let (r, h) = (f64::from(radius), f64::from(height));
            let shape = quarter_cone(r, h, 0.0);
            let slant = edge_at(&shape, [r / 2.0, 0.0, h / 2.0]);
            let sides = edge_sides(&shape, slant, [0.0, 0.0, h]).unwrap();
            let long = (r * r + h * h).sqrt();
            let out = [h / long, 0.0, r / long];
            let want = [[out, unit(1, 1.0)], [unit(1, -1.0), out.map(|c| -c)]];
            assert_sides(&format!("{r} by {h}"), &sides, want, 1e-12);
            assert_angle(&format!("{r} by {h}"), &sides, 90.0, 1e-10);
        }
    }
}

#[test]
fn a_tip_drawn_a_hair_off_its_axis_has_the_normal_the_cone_tends_to() {
    // OCCT takes a point within 1e-7 mm of the axis for being on it, to either side. Past it
    // (x under 0) the cone's surface at the tip is its other half's, inside out. (OCCT won't
    // revolve a tip drawn at −7e-8.) The slant's normal is (6, 0, 5)/√61 to a hair.
    let d = 1.0 / 61f64.sqrt();
    let out = [6.0 * d, 0.0, 5.0 * d];
    let want = [[out, unit(1, 1.0)], [unit(1, -1.0), out.map(|c| -c)]];
    for x in [-5e-8, -3e-8, -1e-8, 1e-8, 3e-8, 1e-7] {
        let shape = quarter_cone(5.0, 6.0, x);
        let slant = edge_at(&shape, [2.5, 0.0, 3.0]);
        for at in [[5.0, 0.0, 0.0], [2.5 + x / 2.0, 0.0, 3.0], [x, 0.0, 6.0]] {
            let sides = edge_sides(&shape, slant, at).unwrap();
            assert_sides(&format!("{x} at {at:?}"), &sides, want, 1e-7);
            assert_angle(&format!("{x} at {at:?}"), &sides, 90.0, 1e-9);
        }
    }
}

#[test]
fn a_tip_where_an_arc_is_tangent_to_its_axis_has_the_normal_its_wall_tends_to() {
    // The half disc left of x = 3 in the circle about (3, 0) of radius 3, its arc split where
    // it touches the axis, turned a quarter. The wall is square to the flat all along, the tip
    // among it, where it's out along −x; but it opens there as the square of the way from it,
    // so that its rate says nothing. Then the circle a hair nearer the axis, and split a hair
    // to either side of the point it touches, as a solve leaves one; and a whole turn, smooth
    // along its seam, of a circle a hair farther off, a torus to OCCT (which can't build less
    // than a whole turn of that one). At the tip it's told from places from a 128th of the arc on,
    // 0.0123 of a radian round it, of which a parabola leaves 8/6 of the cube, 2.5e-6.
    let r: f64 = 3.0;
    let (quarter, whole) = ((PI / 2.0, 90.0), (2.0 * PI, 180.0));
    for ((turn, inside), off, past) in [
        (quarter, 0.0, 0.0),
        (quarter, -1e-12, 0.0),
        (quarter, -1e-9, 0.0),
        (quarter, -5e-8, 0.0),
        (quarter, 0.0, 1e-10),
        (quarter, 0.0, 1e-7),
        (quarter, 0.0, -1e-7),
        (whole, 0.0, 0.0),
        (whole, 1e-12, 0.0),
        (whole, 1e-9, 0.0),
        (whole, 5e-8, 0.0),
        (whole, 1e-7, 0.0),
    ] {
        let center = [r + off, 0.0];
        let split = PI + past;
        let on = |angle: f64| {
            [
                center[0] + r * libm::cos(angle),
                center[1] + r * libm::sin(angle),
            ]
        };
        let (top, tip, foot) = (on(PI / 2.0), on(split), on(1.5 * PI));
        let arc = |start, end, start_angle, end_angle| Curve::Arc {
            center,
            start,
            end,
            radius: r,
            start_angle,
            end_angle,
        };
        let outer = vec![
            arc(top, tip, PI / 2.0, split),
            arc(tip, foot, split, 1.5 * PI),
            Curve::Line {
                start: foot,
                end: top,
            },
        ];
        let face = flat(SketchPlane::Xz, outer);
        let shape = revolution(&face, &ABOUT_Z, 0.0, turn).unwrap().shape;
        for up in [1.0, -1.0] {
            let middle = on(PI - up * PI / 4.0 + past / 2.0);
            let arc = edge_at(&shape, [middle[0], 0.0, middle[1]]);
            for at in [middle, tip] {
                let place = [at[0], 0.0, at[1]];
                let what = format!("{turn} {off} {past} {up} at {at:?}");
                let sides = edge_sides(&shape, arc, place).unwrap();
                let near = if at == tip { 5e-6 } else { 1e-9 };
                // Out of the disc, away from its centre.
                let out = [(at[0] - center[0]) / r, 0.0, (at[1] - center[1]) / r];
                let other = match inside {
                    180.0 => [out, unit(1, -1.0)],
                    _ => [unit(1, -1.0), out.map(|c| -c)],
                };
                assert_sides(&what, &sides, [[out, unit(1, 1.0)], other], near);
                assert_angle(&what, &sides, inside, near * 100.0);
            }
        }
    }
}

#[test]
fn a_lofts_walls_have_their_angle_all_the_way_to_its_point() {
    // A square of side 10 to a point 5 over its middle: walls out along (1, 0, 1)/√2 and
    // (0, 1, 1)/√2, which share a half, so 60° between them and 120° inside along each slant.
    let corners = [[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let square = (0..4)
        .map(|i| Curve::Line {
            start: corners[i],
            end: corners[(i + 1) % 4],
        })
        .collect();
    let tip = [0.0, 0.0, 5.0];
    let to_the_tip = |face: &Shape| {
        let sections = [LoftPart::Face(face), LoftPart::Point(tip)];
        loft(&sections, true, false).unwrap().shape
    };
    let shape = to_the_tip(&flat(SketchPlane::Xy, square));
    for [x, y] in corners {
        let slant = edge_at(&shape, [x / 2.0, y / 2.0, 2.5]);
        for at in [[x, y, 0.0], [x / 2.0, y / 2.0, 2.5], tip] {
            let sides = edge_sides(&shape, slant, at).unwrap();
            assert_angle(&format!("{at:?} from {x}, {y}"), &sides, 120.0, 1e-9);
        }
    }
    // A circle of radius 5 to it: one wall round it, at 45°, smooth along its seam to the tip.
    let circle = vec![Curve::Circle {
        center: [0.0; 2],
        radius: 5.0,
    }];
    let shape = to_the_tip(&flat(SketchPlane::Xy, circle));
    let seam = edge_at(&shape, [2.5, 0.0, 2.5]);
    let out = [1.0 / SQRT_2, 0.0, 1.0 / SQRT_2];
    for at in [[5.0, 0.0, 0.0], [2.5, 0.0, 2.5], tip] {
        let sides = edge_sides(&shape, seam, at).unwrap();
        let want = [[out, unit(1, 1.0)], [out, unit(1, -1.0)]];
        assert_sides(&format!("{at:?}"), &sides, want, 1e-9);
        assert_angle(&format!("{at:?}"), &sides, 180.0, 1e-7);
    }
}

#[test]
fn a_whole_cones_seam_is_smooth_to_its_tip_and_a_balls_to_its_poles() {
    // Out along the slant's normal at x > 0, (6, 0, 5)/√61, and the ball's along z.
    let cone = make(&Primitive::Cone {
        radius1: 5.0,
        radius2: 0.0,
        height: 6.0,
    })
    .unwrap();
    let d = 1.0 / 61f64.sqrt();
    let seam = edge_at(&cone, [2.5, 0.0, 3.0]);
    let ball = make(&Primitive::Sphere { radius: 10.0 }).unwrap();
    let round = edge_at(&ball, [10.0, 0.0, 0.0]);
    for (shape, edge, at, out, near) in [
        (&cone, seam, [0.0, 0.0, 6.0], [6.0 * d, 0.0, 5.0 * d], 1e-9),
        (&cone, seam, [5.0, 0.0, 0.0], [6.0 * d, 0.0, 5.0 * d], 1e-12),
        (&ball, round, [0.0, 0.0, 10.0], unit(2, 1.0), 1e-9),
        (&ball, round, [0.0, 0.0, -10.0], unit(2, -1.0), 1e-9),
        (&ball, round, [6.0, 0.0, 8.0], [0.6, 0.0, 0.8], 1e-12),
    ] {
        let sides = edge_sides(shape, edge, at).unwrap();
        let want = [[out, unit(1, 1.0)], [out, unit(1, -1.0)]];
        assert_sides(&format!("{at:?}"), &sides, want, near);
        assert_angle(&format!("{at:?}"), &sides, 180.0, 100.0 * near);
    }
}

#[test]
fn an_edge_over_a_spheres_poles_has_the_spheres_normal_there() {
    // A quarter of a ball of radius 10, x and y over 0: a half circle from pole to pole on
    // each flat, square to the ball all along, the poles among them.
    let ball = make(&Primitive::Sphere { radius: 10.0 }).unwrap();
    let quarter = boxed([20.0, 20.0, 40.0], [0.0, 0.0, -20.0]);
    let shape = boolean(BooleanOp::Common, &ball, &quarter).unwrap().shape;
    for (axis, middle) in [(1, [10.0, 0.0, 0.0]), (0, [0.0, 10.0, 0.0])] {
        let arc = edge_at(&shape, middle);
        for out in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [0.6, 0.0, 0.8],
            [0.8, 0.0, -0.6],
        ] {
            // Round the flat's own plane: x on the first, y on the second.
            let out = match axis {
                1 => out,
                _ => [0.0, out[0], out[2]],
            };
            let at = out.map(|c| 10.0 * c);
            let sides = edge_sides(&shape, arc, at).unwrap();
            let want = [[out, unit(axis, 1.0)], [unit(axis, -1.0), out.map(|c| -c)]];
            assert_sides(&format!("{at:?}"), &sides, want, 1e-9);
            assert_angle(&format!("{at:?}"), &sides, 90.0, 1e-7);
        }
    }
}

#[test]
fn a_ball_cut_flat_has_the_angle_its_cut_is_at() {
    // Radius 10 cut at z = 6: a rim of radius 8, the ball out along (0.8, 0, 0.6) there. The
    // cap over it has arccos 0.6 inside, and the rest of the ball what's left of 180°.
    let ball = make(&Primitive::Sphere { radius: 10.0 }).unwrap();
    let over = boxed([40.0, 40.0, 20.0], [-20.0, -20.0, 6.0]);
    for (op, up, want) in [
        (BooleanOp::Common, 1.0, ACOS_3_5),
        (BooleanOp::Cut, -1.0, 180.0 - ACOS_3_5),
    ] {
        let shape = boolean(op, &ball, &over).unwrap().shape;
        let rim = rim_at(&shape, 6.0);
        for [c, s] in ROUND {
            let at = [8.0 * c, 8.0 * s, 6.0];
            let sides = edge_sides(&shape, rim, at).unwrap();
            let by_hand = [
                [unit(2, -up), [-c, -s, 0.0]],
                [
                    [0.8 * c, 0.8 * s, 0.6],
                    [-0.6 * up * c, -0.6 * up * s, 0.8 * up],
                ],
            ];
            assert_sides(&format!("{up} {at:?}"), &sides, by_hand, 1e-12);
            assert_angle(&format!("{up} {at:?}"), &sides, want, 1e-10);
        }
    }
}

// ---- Bodies turned, moved, and mirrored ----

#[test]
fn a_body_turned_and_moved_has_its_sides_turned_with_it() {
    // A 30° wedge turned 40° about (1, 2, 2) and moved, beside a box so far off it touches
    // nothing: each of its nine edges' sides are the wedge's own, turned.
    let wedge = prism(&[[0.0, 0.0], [10.0, 0.0], [5.0 * 3f64.sqrt(), 5.0]], 4.0);
    let (axis, offset) = ([1.0, 2.0, 2.0], [50.0, -20.0, 30.0]);
    let placement = Placement::TurnedAndMoved {
        axis: Axis {
            origin: [0.0; 3],
            direction: axis.map(|c| c / 3.0),
        },
        angle: 40.0 * PI / 180.0,
        offset,
    };
    let far = boxed([1.0; 3], [-200.0, 0.0, 0.0]);
    let both = copies(CopiesOp::Fuse, &far, &wedge, &[placement], false)
        .unwrap()
        .shape;
    let turn = rotation(axis, 40.0);
    let edges = describe_whole(&wedge).unwrap().edges;
    assert_eq!(edges.len(), 9);
    for (number, edge) in (1..).zip(&edges) {
        let here = edge_sides(&wedge, number, edge.middle).unwrap();
        let there = apply(&turn, edge.middle, offset);
        let moved = edge_sides(&both, edge_at(&both, there), there).unwrap();
        let turned = here
            .sides
            .map(|side| [side.normal, side.into].map(|v| apply(&turn, v, [0.0; 3])));
        assert_sides(&format!("Edge{number}"), &moved, turned, 1e-14);
        assert_point("at", moved.at, there, 1e-13);
        let angle = inside_angle(&here).unwrap();
        assert_angle(&format!("Edge{number}"), &moved, angle, 1e-12);
    }
}

#[test]
fn a_mirrored_body_is_out_the_mirrors_way() {
    // The box mirrored in x = 0 in its geometry, its planes' axes left-handed: from (−10, 0,
    // 0) to (0, 20, 30), each face still out.
    let shape = from_text_brep(&text("mirrored_box.brep")).unwrap();
    let (low, high) = ([-10.0, 0.0, 0.0], [0.0, 20.0, 30.0]);
    for (number, edge) in (1..).zip(&describe_whole(&shape).unwrap().edges) {
        let sides = edge_sides(&shape, number, edge.middle).unwrap();
        let want = boxs_sides(low, high, edge.middle);
        assert_sides(&format!("Edge{number}"), &sides, want, 1e-15);
        assert_eq!(inside_angle(&sides), Some(90.0), "Edge{number}");
    }
}

// ---- The kernel's own error ----

#[test]
fn an_edge_occt_approximates_is_within_a_millionth_of_a_degree() {
    // A rod of radius 5 along z with a bore of radius 3 along x: where they meet, at (x, y, z)
    // with x² + y² = 25 and y² + z² = 9, OCCT's edge is a spline to its own tolerance. The rod
    // is out along (x, y, 0)/5 and the bore's wall along −(0, y, z)/3, so the cosine of the
    // angle inside is less their dot, y²/15: 90° at (5, 0, ±3), and arccos 0.6 at (4, ±3, 0).
    let rod = make(&Primitive::Cylinder {
        radius: 5.0,
        height: 20.0,
    })
    .unwrap();
    let rod = translate(&rod, [0.0, 0.0, -10.0]).unwrap().shape;
    let bit = make(&Primitive::Cylinder {
        radius: 3.0,
        height: 20.0,
    })
    .unwrap();
    // Turned from z to x, and centred: copied into place, and cut.
    let placement = Placement::TurnedAndMoved {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 1.0, 0.0],
        },
        angle: PI / 2.0,
        offset: [-10.0, 0.0, 0.0],
    };
    let shape = copies(CopiesOp::Cut, &rod, &bit, &[placement], false)
        .unwrap()
        .shape;
    let edges = describe_whole(&shape).unwrap().edges;
    let mut asked = 0;
    let mut worst: f64 = 0.0;
    for turn in 0..48 {
        let a = 2.0 * PI * f64::from(turn) / 48.0;
        let (y, z) = (3.0 * libm::cos(a), 3.0 * libm::sin(a));
        for side in [1.0, -1.0] {
            let at = [side * libm::sqrt(25.0 - y * y), y, z];
            // Whichever of the pieces OCCT left the point is on; the others are off it.
            let answers: Vec<EdgeSides> = (1..)
                .zip(&edges)
                .filter(|(_, e)| !matches!(e.curve, EdgeCurve::Circle { .. } | EdgeCurve::Line))
                .filter_map(|(number, _)| edge_sides(&shape, number, at).ok())
                .collect();
            assert!(!answers.is_empty(), "no edge has {at:?}");
            for sides in answers {
                let want = libm::acos(y * y / 15.0) * 180.0 / PI;
                let angle = inside_angle(&sides).unwrap();
                worst = worst.max((angle - want).abs());
                asked += 1;
            }
        }
    }
    assert!(asked >= 96, "{asked}");
    assert!(worst < 1e-6, "off by {worst}°");
}

// ---- Where a point is on an edge ----

#[test]
fn a_point_on_an_edge_to_its_tolerance_is_projected_onto_it_and_one_past_is_refused() {
    let shape = cube(10.0);
    let ElementRef { index: edge, .. } = edge_between(&shape, [0.0; 3], [10.0, 0.0, 0.0]);
    // A tenth of a millionth of a millimetre is OCCT's tolerance for a box's edge.
    for (point, at) in [
        ([5.0, 5e-8, 0.0], [5.0, 0.0, 0.0]),
        ([5.0, 0.0, 1e-7], [5.0, 0.0, 0.0]),
        ([5.0, -6e-8, 7e-8], [5.0, 0.0, 0.0]),
        // Past its end: its end.
        ([-5e-8, 0.0, 0.0], [0.0; 3]),
        ([10.000_000_05, 0.0, 0.0], [10.0, 0.0, 0.0]),
    ] {
        let sides = edge_sides(&shape, edge, point).unwrap();
        assert_eq!(sides.at, at, "{point:?}");
        assert_eq!(inside_angle(&sides), Some(90.0));
    }
    for (point, off) in [
        ([5.0, 2e-7, 0.0], 2e-7),
        ([5.0, 0.0, -1.000_001e-7], 1.000_001e-7),
        // Inside the body, over its face, and past the edge's end by 3 and 4 off it.
        ([5.0, 3.0, 4.0], 5.0),
        ([5.0, 0.0, 5.0], 5.0),
        ([-3.0, 4.0, 0.0], 5.0),
    ] {
        let SidesTrouble::Off {
            distance,
            tolerance,
            vertex_tolerance,
        } = trouble(&shape, edge, point)
        else {
            panic!("another trouble at {point:?}");
        };
        assert_eq!((tolerance, vertex_tolerance), (1e-7, 1e-7));
        assert!((distance - off).abs() <= 1e-15 * off.max(1.0), "{distance}");
    }
}

#[test]
fn a_point_within_an_edges_or_its_vertexs_own_tolerance_is_on_it() {
    // The mirrored box's edge up z at the origin, (0, 0, 0) to (0, 0, 30), with its tolerance
    // or its top vertex's raised to 0.01 mm, as a boolean leaves one it met roughly.
    let brep = String::from_utf8(text("mirrored_box.brep")).unwrap();
    let raised = |from: &str, to: &str| {
        assert!(brep.contains(from));
        from_text_brep(brep.replacen(from, to, 1).as_bytes()).unwrap()
    };
    let rough_edge = raised(
        "Ed\n 1e-07 1 1 0\n1  1 0 0 30",
        "Ed\n 0.01 1 1 0\n1  1 0 0 30",
    );
    let rough_top = raised("Ve\n1e-07\n0 0 30\n", "Ve\n0.01\n0 0 30\n");
    let rough_foot = raised("Ve\n1e-07\n0 0 0\n", "Ve\n0.01\n0 0 0\n");
    let edge = edge_at(&rough_edge, [0.0, 0.0, 15.0]);
    for shape in [&rough_top, &rough_foot] {
        assert_eq!(edge_at(shape, [0.0, 0.0, 15.0]), edge);
    }
    // Where on the edge the point's taken to be, or the tolerances it's off it by.
    let on = |shape: &Shape, point| match edge_sides(shape, edge, point) {
        Ok(sides) => {
            assert_eq!(inside_angle(&sides), Some(90.0), "{point:?}");
            Ok(sides.at)
        }
        Err(_) => match trouble(shape, edge, point) {
            SidesTrouble::Off {
                tolerance,
                vertex_tolerance,
                ..
            } => Err((tolerance, vertex_tolerance)),
            other => panic!("{other:?}"),
        },
    };
    // The edge's own: all along it, to 0.01 and not past.
    assert_eq!(on(&rough_edge, [0.009, 0.0, 15.0]), Ok([0.0, 0.0, 15.0]));
    assert_eq!(on(&rough_edge, [0.0, 0.011, 15.0]), Err((0.01, 1e-7)));
    // A vertex's: at that end alone, and off it to either side.
    for (shape, rough, smooth, inward) in
        [(&rough_top, 30.0, 0.0, -1.0), (&rough_foot, 0.0, 30.0, 1.0)]
    {
        assert_eq!(on(shape, [0.009, 0.0, rough]), Ok([0.0, 0.0, rough]));
        let beside = rough + 0.006 * inward;
        assert_eq!(on(shape, [0.006, 0.0, beside]), Ok([0.0, 0.0, beside]));
        let past = rough - 0.011 * inward;
        assert_eq!(on(shape, [0.0, 0.0, past]), Err((1e-7, 0.01)));
        assert_eq!(
            on(shape, [0.009, 0.0, rough + 1.0 * inward]),
            Err((1e-7, 0.01))
        );
        assert_eq!(on(shape, [0.009, 0.0, smooth]), Err((1e-7, 1e-7)));
    }
}

// ---- Edges that haven't two sides ----

#[test]
fn a_pole_and_a_tip_have_no_sides() {
    let ball = make(&Primitive::Sphere { radius: 10.0 }).unwrap();
    let cone = make(&Primitive::Cone {
        radius1: 5.0,
        radius2: 0.0,
        height: 6.0,
    })
    .unwrap();
    for (shape, point, how_many) in [(&ball, [0.0, 0.0, 10.0], 2), (&cone, [0.0, 0.0, 6.0], 1)] {
        let edges = describe_whole(shape).unwrap().edges;
        let points: Vec<u32> = (1..)
            .zip(&edges)
            .filter(|(_, e)| e.curve == EdgeCurve::Degenerated)
            .map(|(n, _)| n)
            .collect();
        assert_eq!(points.len(), how_many);
        for edge in points {
            assert_eq!(trouble(shape, edge, point), SidesTrouble::Degenerate);
        }
    }
}

#[test]
fn a_curve_that_gets_nowhere_is_a_point_and_one_that_isnt_there_is_occts_to_refuse() {
    // The mirrored box's edge up z at the origin, on a curve of its own: a Bézier curve from
    // (0, 0, 5) to itself, which is a point, though nothing marks it one; and no curve at all.
    let whole = String::from_utf8(text("mirrored_box.brep")).unwrap();
    let edge = edge_at(&from_text_brep(whole.as_bytes()).unwrap(), [0.0, 0.0, 15.0]);
    let (line, on_it) = ("\n1 0 0 0 -0 -0 1 \n", "Ed\n 1e-07 1 1 0\n1  1 0 0 30\n");
    for part in [line, on_it] {
        assert_eq!(whole.matches(part).count(), 1);
    }
    let still = whole.replacen(line, "\n6 0 1 0 0 5 0 0 5 \n", 1).replacen(
        on_it,
        "Ed\n 1e-07 1 1 0\n1  1 0 0 1\n",
        1,
    );
    let still = from_text_brep(still.as_bytes()).unwrap();
    assert_eq!(
        trouble(&still, edge, [0.0, 0.0, 5.0]),
        SidesTrouble::Degenerate
    );
    // The same edge, all 30 mm of it, only marked a point: it's one because the shape says so.
    let marked = whole.replacen(on_it, "Ed\n 1e-07 1 1 1\n1  1 0 0 30\n", 1);
    let marked = from_text_brep(marked.as_bytes()).unwrap();
    assert_eq!(
        trouble(&marked, edge, [0.0, 0.0, 15.0]),
        SidesTrouble::Degenerate
    );
    let bare = whole.replacen(on_it, "Ed\n 1e-07 1 1 0\n", 1);
    let bare = from_text_brep(bare.as_bytes()).unwrap();
    let e = edge_sides(&bare, edge, [0.0, 0.0, 15.0]).unwrap_err();
    assert!(matches!(e.refusal(), Refusal::Occt { .. }), "{e:?}");
    assert_eq!(e.refusal().elements(), [ElementRef::edge(edge)]);
}

#[test]
fn an_edge_with_no_curve_on_a_curved_wall_is_occts_to_refuse() {
    // The fixture's wall, swept 2 mm up z from a cubic whose first poles are (0, 4) and (1, 5),
    // so it starts at 45° to the chord y = 4 that closes it: that's the angle at (0, 4, z). (Its
    // surface is read a hair inside its end, 2^-30 of it, in which it turns by some 1e-9.)
    let whole = String::from_utf8(text("extruded_bspline.brep")).unwrap();
    let shape = from_text_brep(whole.as_bytes()).unwrap();
    let edge = edge_at(&shape, [0.0, 4.0, 1.0]);
    let sides = edge_sides(&shape, edge, [0.0, 4.0, 1.0]).unwrap();
    assert_angle("where the cubic starts", &sides, 45.0, 1e-6);
    // The same less that edge's curve on the wall's surface, by which alone its normal there is
    // found: refused, naming the edge, and never the normal of some other place.
    // And the same less its curve in space, whose direction is its own.
    for curve in ["2  1 1 0 0 2\n", "1  1 0 0 2\n"] {
        assert_eq!(whole.matches(curve).count(), 1);
        let bare = from_text_brep(whole.replacen(curve, "", 1).as_bytes()).unwrap();
        let e = edge_sides(&bare, edge, [0.0, 4.0, 1.0]).unwrap_err();
        assert!(
            matches!(e.refusal(), Refusal::Occt { .. }),
            "{curve}: {e:?}"
        );
        assert_eq!(e.refusal().elements(), [ElementRef::edge(edge)]);
    }
}

#[test]
fn an_edge_faces_dont_lie_on_two_sides_of_is_refused_saying_how_many() {
    let counted = |shape: &Shape| {
        let edges = describe_whole(shape).unwrap().edges;
        (1..)
            .zip(&edges)
            .map(|(number, e)| match edge_sides(shape, number, e.middle) {
                Ok(sides) => {
                    assert_angle(&format!("Edge{number}"), &sides, 90.0, 1e-12);
                    2
                }
                Err(e) => match *e.refusal() {
                    Refusal::EdgeSidesRefused {
                        trouble: SidesTrouble::NotTwo { sides },
                        ..
                    } => sides,
                    _ => panic!("{e:?}"),
                },
            })
            .fold([0; 5], |mut by, count| {
                by[count as usize] += 1;
                by
            })
    };
    // A box less a face: four edges open. One with an edge on no face beside it.
    assert_eq!(counted(&test_ops::open_box().unwrap()), [0, 4, 8, 0, 0]);
    assert_eq!(
        counted(&test_ops::box_with_loose_edge().unwrap()),
        [1, 0, 12, 0, 0]
    );
    // Two cubes that touch along (10, 10, z): two faces of each lie on that edge.
    let touching = boxed([10.0; 3], [10.0, 10.0, 0.0]);
    let two = boolean(BooleanOp::Fuse, &cube(10.0), &touching)
        .unwrap()
        .shape;
    assert_eq!(counted(&two), [0, 0, 22, 0, 1]);
    assert_eq!(
        trouble(&two, edge_at(&two, [10.0, 10.0, 5.0]), [10.0, 10.0, 5.0]),
        SidesTrouble::NotTwo { sides: 4 }
    );
    // Asked 5 mm off it, by 3-4-5, as of a mesh's piece numbered for the wrong edge.
    let far = trouble(&two, edge_at(&two, [10.0, 10.0, 5.0]), [13.0, 6.0, 5.0]);
    assert!(
        matches!(far, SidesTrouble::Off { distance, .. } if (distance - 5.0).abs() < 1e-12),
        "{far:?}"
    );
    // A face that's internal or external in its shell bounds nothing: no side is its.
    for name in ["box_internal_face1.bin", "box_external_face1.bin"] {
        let shape = from_brep(&fixture(name)).unwrap();
        assert_eq!(counted(&shape), [0, 4, 8, 0, 0], "{name}");
    }
}

#[test]
fn a_face_inside_out_against_its_neighbours_is_refused() {
    // The mirrored box with one face of its shell turned over: along that face's four edges
    // two faces run the same way, and nothing read from their normals would be true.
    let brep = String::from_utf8(text("mirrored_box.brep")).unwrap();
    let shell = "+25 0 -15 0 +11 0 -7 0 +5 0 -3 0 *";
    assert!(brep.contains(shell));
    let turned = brep.replacen(shell, "-25 0 -15 0 +11 0 -7 0 +5 0 -3 0 *", 1);
    let shape = from_text_brep(turned.as_bytes()).unwrap();
    let mut refused = 0;
    for (number, edge) in (1..).zip(&describe_whole(&shape).unwrap().edges) {
        match edge_sides(&shape, number, edge.middle) {
            Ok(sides) => assert_angle(&format!("Edge{number}"), &sides, 90.0, 1e-12),
            Err(e) => {
                let Refusal::DescriptionImpossible {
                    kind,
                    number: named,
                    problem,
                } = e.refusal()
                else {
                    panic!("{e:?}");
                };
                assert_eq!((*kind, *named), (ElementKind::Edge, number));
                assert!(problem.ends_with("one may be inside out"), "{problem}");
                refused += 1;
            }
        }
    }
    assert_eq!(refused, 4);
}

// ---- Through a worker ----

#[test]
fn through_a_worker_the_sides_are_the_bridges_and_a_refusal_is_data() {
    let mut worker = kernel();
    let shape = cube(10.0);
    let data = ShapeData::checked(Blob::inline(to_brep(&shape).unwrap()), true);
    let edge = edge_at(&shape, [5.0, 0.0, 10.0]);
    let request = KernelRequest::edge_sides(&data, edge, [2.0, 0.0, 10.0]).unwrap();
    let through = worker.run(request).unwrap();
    assert_eq!(through, edge_sides(&shape, edge, [2.0, 0.0, 10.0]).unwrap());
    assert_eq!(through.at, [2.0, 0.0, 10.0]);

    let request = KernelRequest::edge_sides(&data, edge, [2.0, 3.0, 14.0]).unwrap();
    let e = worker.run(request).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert_eq!(e.parameter(), Some("point"));
    assert_eq!(e.elements(), [format!("Edge{edge}")]);
    assert_eq!(
        e.message(),
        format!("the point is 5 mm from Edge{edge}, and a point is on it within 1e-7 mm")
    );
    assert_eq!(e.suggestion(), Some("ask at a point on the edge"));
    assert_eq!(
        sides_trouble(&e),
        Some(SidesTrouble::Off {
            distance: 5.0,
            tolerance: 1e-7,
            vertex_tolerance: 1e-7
        })
    );

    let request = KernelRequest::edge_sides(&data, 13, [0.0; 3]).unwrap();
    let e = worker.run(request).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert_eq!(e.parameter(), Some("edge"));
    assert_eq!(
        e.message(),
        "edge, edge 13, doesn't exist: its shape has edges 1 to 12"
    );
    assert_eq!(sides_trouble(&e), None);
}
