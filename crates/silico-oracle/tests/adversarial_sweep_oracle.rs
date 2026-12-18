//! break-it on the sweep oracle (M6.S4): hostile documents handed to the harness, each built
//! by Silico and by FreeCAD 1.1.3's PartDesign `AdditivePipe` or `SubtractivePipe` as the
//! harness translates it, and checked against values worked by hand here (Pappus, Cavalieri,
//! or a rigid turn about an arc's axis integrated in closed form), each held as each side
//! builds it; the one break found, a lone point in the path's sketch, is fixed and marked
//! "Broke".
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use serde_json::{Value, json};
use silico_oracle::Outcome;
use silico_oracle::compare::Measured;
use silico_oracle::features::{self, Cases, FeatureCase, Ours, PartDesignFeature};

/// A document of sweep cases holding `features` alone, loaded from a directory of its own.
fn loaded(features: Value) -> Cases {
    let document = json!({
        "silico": 1,
        "units": {"length": "mm", "resolution": "1nm"},
        "naming": 11,
        "features": features,
    });
    let temp = tempfile::Builder::new()
        .prefix("silico-sweep-break-")
        .tempdir()
        .unwrap();
    std::fs::write(
        temp.path().join(features::SWEEPS),
        serde_json::to_string_pretty(&document).unwrap(),
    )
    .unwrap();
    features::load_sweeps(temp.path()).unwrap().unwrap()
}

fn case<'a>(cases: &'a [FeatureCase], name: &str) -> &'a FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
}

/// Silico's measure of each case, by name.
fn ours(cases: &Cases) -> Vec<(String, Ours)> {
    let model = features::rebuilt(cases).unwrap();
    let found = features::silico(cases, &model).unwrap();
    cases
        .cases
        .iter()
        .map(|c| c.name.clone())
        .zip(found)
        .collect()
}

fn built<'a>(found: &'a [(String, Ours)], name: &str) -> &'a Measured {
    match found.iter().find(|(n, _)| n == name) {
        Some((_, Ours::Built(m))) => m,
        other => panic!("{name}: {other:?}"),
    }
}

/// FreeCAD's measure of `name`, as the harness builds it.
fn theirs(cases: &Cases, name: &str) -> Outcome {
    let described = features::described(cases).unwrap();
    let asked = case(&described, name).clone();
    features::freecad(std::slice::from_ref(&asked))
        .unwrap()
        .remove(0)
}

/// Every difference `features::run` finds, as text.
fn differences(cases: &Cases) -> Vec<String> {
    features::run(cases)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn near(got: f64, want: f64, tol: f64) -> bool {
    (got - want).abs() <= tol * want.abs().max(1.0)
}

fn point(id: &str, x: f64, y: f64, construction: bool) -> Value {
    json!({"id": id, "x": x, "y": y, "construction": construction})
}

fn disc(id: &str, name: &str, plane: &str, x: f64, y: f64, r: f64) -> Value {
    json!({
        "id": id, "type": "sketch", "v": 1, "name": name, "plane": plane,
        "points": [point("pa000001", x, y, false)],
        "lines": [],
        "circles": [{"id": "ca000001", "center": "pa000001", "radius": r, "construction": false}],
        "arcs": [], "constraints": []
    })
}

/// The line from (0, 0) to (0, `up`) on xz: up global z from the origin.
fn up_line(id: &str, name: &str, up: f64) -> Value {
    json!({
        "id": id, "type": "sketch", "v": 1, "name": name, "plane": "xz",
        "points": [point("pa000001", 0.0, 0.0, false), point("pa000002", 0.0, up, false)],
        "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}],
        "circles": [], "arcs": [], "constraints": []
    })
}

// ---------------------------------------------------------------------------------------------
// The path sketch's other members, as the harness hands them to FreeCAD
// ---------------------------------------------------------------------------------------------

#[test]
fn path_sketch_with_a_lone_point_on_its_line() {
    // Broke (break-it, M6.S4b): the harness gave FreeCAD the path's whole sketch as the
    // Spine, and a sketch's shape holds each lone point that isn't construction as a vertex
    // (SketchObject::buildShape), which FeaturePipe.cpp's buildPipePath refuses ("Element in
    // spine is neither an edge nor a wire"; FreeCAD 1.1.3 said "pipe: A fatal error occurred
    // when making the pipe"). Silico's path is the sketch's non-construction curves
    // (`profile::chain`), so it sweeps the line and ignores the point, as it should: a point
    // on a path, for a dimension, is ordinary. The harness now gives FreeCAD the sketch's
    // edges as the Spine, the same curves.
    // S3's cylinder r 2 and 50 long, by hand: 200 pi, area 200 pi + 8 pi.
    let mut path = up_line("s0000002", "line_50_with_a_point", 50.0);
    path["points"]
        .as_array_mut()
        .unwrap()
        .push(point("pa000003", 0.0, 25.0, false));
    let cases = loaded(json!([
        disc("s0000001", "disc_r2", "xy", 0.0, 0.0, 2.0),
        path,
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "lone_point_on_path",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "S3 with a point on its path. Expected: volume {}; area {}; box -2 -2 0 2 2 50; center 0 0 25.",
                200.0 * PI,
                208.0 * PI
            )
        }
    ]));
    let found = ours(&cases);
    let ours = built(&found, "lone_point_on_path");
    assert!(near(ours.volume, 200.0 * PI, 1e-9), "{ours:?}");
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn path_sketch_with_a_lone_construction_point_and_a_construction_line() {
    // Construction is out of both programs' paths: FreeCAD's sketch leaves it out of its
    // shape, and Silico's chain reads non-construction curves alone. A construction line
    // crossing the path and a construction point beside it change nothing: S3's cylinder.
    let mut path = up_line("s0000002", "line_50_with_construction", 50.0);
    let points = path["points"].as_array_mut().unwrap();
    points.push(point("pa000003", 5.0, 25.0, true));
    points.push(point("pa000004", -5.0, 10.0, true));
    points.push(point("pa000005", 5.0, 10.0, true));
    path["lines"].as_array_mut().unwrap().push(
        json!({"id": "na000002", "from": "pa000004", "to": "pa000005", "construction": true}),
    );
    let cases = loaded(json!([
        disc("s0000001", "disc_r2", "xy", 0.0, 0.0, 2.0),
        path,
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "construction_on_path",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "S3 with construction in its path's sketch. Expected: volume {}; area {}; faces 3; box -2 -2 0 2 2 50; center 0 0 25.",
                200.0 * PI,
                208.0 * PI
            )
        }
    ]));
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn profile_sketch_with_a_lone_point_at_its_centre_and_beside_it() {
    // A profile's lone points: FreeCAD's pipe takes the profile's wires alone
    // (addWiresToWireSections), and Silico's profile is its curves. S3's cylinder.
    let mut profile = disc("s0000001", "disc_r2_with_points", "xy", 0.0, 0.0, 2.0);
    profile["points"]
        .as_array_mut()
        .unwrap()
        .push(point("pa000002", 0.5, 0.5, false));
    let cases = loaded(json!([
        profile,
        up_line("s0000002", "line_50", 50.0),
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "lone_point_in_profile",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "S3 with a point inside its profile. Expected: volume {}; area {}; box -2 -2 0 2 2 50; center 0 0 25.",
                200.0 * PI,
                208.0 * PI
            )
        }
    ]));
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// Chains the existing cases don't reach
// ---------------------------------------------------------------------------------------------

#[test]
fn sweep_cut_whose_base_is_a_sweep() {
    // The disc r 2 swept up 50, then the disc r 1 swept along the same path cut from it: a
    // tube, two pipes in one body. By hand: 50 pi (4 - 1) = 150 pi; walls 200 pi + 100 pi,
    // ends 2 (4 pi - pi): 306 pi.
    let cases = loaded(json!([
        disc("s0000001", "disc_r2", "xy", 0.0, 0.0, 2.0),
        up_line("s0000002", "line_50", 50.0),
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "rod",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "S3. Expected: volume {}; area {}; box -2 -2 0 2 2 50; center 0 0 25.",
                200.0 * PI,
                208.0 * PI
            )
        },
        disc("s0000003", "disc_r1", "xy", 0.0, 0.0, 1.0),
        {
            "id": "e0000002", "type": "sweep_cut", "v": 1, "name": "bore",
            "base": "e0000001", "sketch": "s0000003", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "The rod bored r 1 along its whole length. Expected: volume {}; area {}; faces 4; box -2 -2 0 2 2 50; center 0 0 25.",
                150.0 * PI,
                306.0 * PI
            )
        }
    ]));
    let bore = case(&cases.cases, "bore");
    let pipes = bore
        .model
        .iter()
        .filter(|f| matches!(f, PartDesignFeature::Pipe(_)))
        .count();
    assert_eq!(pipes, 2, "{:?}", bore.model);
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn additive_sweep_onto_a_pad_through_its_floor() {
    // The square 10 padded 1, and the disc r 2 at its centre swept 20 up from its floor,
    // fused: the pad, and the rod's 19 above it. By hand: 100 + 4 pi 19 = 100 + 76 pi; area
    // 240 - 4 pi (the disc taken from the top) + 76 pi (the rod's wall) + 4 pi (its end);
    // centre z (100 x 0.5 + 76 pi x 10.5) / (100 + 76 pi).
    let volume = 100.0 + 76.0 * PI;
    let z = (50.0 + 76.0 * PI * 10.5) / volume;
    let cases = loaded(json!([
        {
            "id": "s0000003", "type": "sketch", "v": 1, "name": "square_10", "plane": "xy",
            "points": [
                point("pa000001", -5.0, -5.0, false), point("pa000002", 5.0, -5.0, false),
                point("pa000003", 5.0, 5.0, false), point("pa000004", -5.0, 5.0, false)
            ],
            "lines": [
                {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
                {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false},
                {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false},
                {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}
            ],
            "circles": [], "arcs": [], "constraints": []
        },
        {
            "id": "p0000001", "type": "pad", "v": 1, "name": "plate",
            "sketch": "s0000003", "extent": {"type": "one_side", "length": 1, "reversed": false},
            "note": "The square 10 padded 1. Expected: volume 100; area 240; faces 6; edges 12; vertices 8; box -5 -5 0 5 5 1; center 0 0 0.5."
        },
        disc("s0000001", "disc_r2", "xy", 0.0, 0.0, 2.0),
        up_line("s0000002", "line_20", 20.0),
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "rod_on_plate",
            "base": "p0000001", "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "The rod r 2 fused through the plate. Expected: volume {volume}; area {}; box -5 -5 0 5 5 20; center 0 0 {z}.",
                240.0 + 76.0 * PI
            )
        }
    ]));
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn path_on_a_construction_plane_beside_the_profile() {
    // S7c with its path on a construction plane: the plane 10 off xz (its normal -Y, so the
    // plane y = -10), the path up z from (0, -10, 0). The profile keeps its offset, so the
    // cylinder stands at the origin whichever side the plane is: 80 pi, area 80 pi + 8 pi.
    // The chain has to give FreeCAD the path sketch's datum.
    let cases = loaded(json!([
        disc("s0000001", "disc_r2", "xy", 0.0, 0.0, 2.0),
        {
            "id": "w0000001", "type": "plane", "v": 1, "name": "xz_off_10",
            "method": {"type": "offset", "from": "xz", "distance": 10}, "reversed": false,
            "note": "The plane y = -10. FreeCAD: offset 0 0 10; axis 0 0 1; angle 0; reversed false."
        },
        {
            "id": "s0000002", "type": "sketch", "v": 1, "name": "line_20_on_plane",
            "plane": {"feature": "w0000001", "x": "+x", "reversed": false},
            "points": [point("pa000001", 0.0, 0.0, false), point("pa000002", 0.0, 20.0, false)],
            "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}],
            "circles": [], "arcs": [], "constraints": [],
            "note": "Silico's frame: origin (0, -10, 0), x +X, y +Z; FreeCAD's sketch FlatFace on the datum, the same. FreeCAD: offset 0 0 0; axis 0 0 1; angle 0; reversed false."
        },
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "beside_on_plane",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "S7c along a path on a plane. Expected: volume {}; area {}; faces 3; box -2 -2 0 2 2 20; center 0 0 10.",
                80.0 * PI,
                88.0 * PI
            )
        }
    ]));
    let beside = case(&cases.cases, "beside_on_plane");
    assert!(
        beside
            .model
            .iter()
            .any(|f| matches!(f, PartDesignFeature::Datum(_))),
        "the path's plane isn't in the chain: {:?}",
        beside.model
    );
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

#[test]
fn fixed_square_on_yz_along_an_arc_on_xy() {
    // S13 fixed, its planes swapped: the square 2 about the origin on yz (y and z from -1 to
    // 1) carried, never turned, along the quarter arc r 20 about (0, 20, 0) on xy, from the
    // origin heading +x to (20, 20, 0). FreeCAD's Fixed is a global trihedron (Z, X), which
    // a profile on yz tests where S13's on xy didn't. By Cavalieri along x: each slice the
    // square moved by the arc's y there, 20 - sqrt(400 - x^2): volume 4 x 20 = 80; centre
    // x 10, y 20 - (1/20)(100 pi) = 20 - 5 pi, z 0; its faces z = +-1 40 each, its sides
    // y-ward 2 x 10 pi each, its ends 4 each: 88 + 40 pi.
    let cases = loaded(json!([
        {
            "id": "s0000001", "type": "sketch", "v": 1, "name": "square_2_on_yz", "plane": "yz",
            "points": [
                point("pa000001", -1.0, -1.0, false), point("pa000002", 1.0, -1.0, false),
                point("pa000003", 1.0, 1.0, false), point("pa000004", -1.0, 1.0, false)
            ],
            "lines": [
                {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
                {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false},
                {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false},
                {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}
            ],
            "circles": [], "arcs": [], "constraints": []
        },
        {
            "id": "s0000002", "type": "sketch", "v": 1, "name": "quarter_arc_on_xy", "plane": "xy",
            "points": [
                point("pa000001", 0.0, 20.0, false), point("pa000002", 0.0, 0.0, false),
                point("pa000003", 20.0, 20.0, false)
            ],
            "lines": [], "circles": [],
            "arcs": [{"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": false}],
            "constraints": []
        },
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "fixed_yz_square",
            "sketch": "s0000001", "path": "s0000002", "orientation": "fixed",
            "note": format!(
                "S13 fixed on yz. Expected: volume 80; area {}; faces 6; edges 12; vertices 8; box 0 -1 -1 20 21 1; center 10 {} 0.",
                88.0 + 40.0 * PI,
                20.0 - 5.0 * PI
            )
        },
        {
            "id": "e0000002", "type": "sweep", "v": 1, "name": "follow_yz_square",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "The same square following the arc: a quarter of the ring about (0, 20, 0), its walls at 19 and 21, by Pappus 4 x 20 x pi/2 = 40 pi; walls 2 x (19 + 21) pi/2 = 40 pi, its top and bottom (pi/4)(21^2 - 19^2) = 20 pi each, ends 4 each. Expected: volume {}; area {}; faces 6; edges 12; vertices 8; box 0 -1 -1 21 20 1.",
                40.0 * PI,
                80.0 * PI + 8.0
            )
        }
    ]));
    let differ = differences(&cases);
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// Where the profile is placed: an open path that meets the profile's plane again
// ---------------------------------------------------------------------------------------------

/// The centre of the disc r 1 centred `(u0, v0)` from an arc's axis (parallel to y, the disc
/// in the plane through it normal to z, so each point's z offset from the axis is v0),
/// turned clockwise about the axis (looking along -y: x right, z up) by every angle from `a`
/// to `b`: each point weighed by its speed out of the disc's plane, u, over the turn, in
/// closed form. Returns (volume, centre relative to the axis, as x and z).
fn turned_disc(u0: f64, v0: f64, a: f64, b: f64) -> (f64, [f64; 2]) {
    // Over the unit disc: the integral of u is pi u0, of u^2 is pi (u0^2 + 1/4), of u v is
    // pi u0 v0 (v is v0 throughout).
    let (iu, iuu, iuv) = (PI * u0, PI * (u0 * u0 + 0.25), PI * u0 * v0);
    let (c, s) = (libm::sin(b) - libm::sin(a), libm::cos(a) - libm::cos(b));
    // A point (u, v) turned clockwise by phi: (u cos phi + v sin phi, -u sin phi + v cos phi).
    let volume = (b - a) * iu;
    let x = (iuu * c + iuv * s) / volume;
    let z = (iuv * c - iuu * s) / volume;
    (volume, [x, z])
}

#[test]
fn one_arc_from_the_profiles_plane_back_down_through_the_profile() {
    // The disc r 1 at the origin on xy, and one arc r 5 about (-4, 0, -3) on xz, from
    // (-8, 0, 0) on the profile's plane, up over the top, down through the origin (the
    // disc's centre), to (1, 0, -3). The disc never meets the arc's axis (each of its points
    // is at least sqrt 18 from it), and a rigid turn of it about the axis through the arc's
    // 143.13 degrees is an embedded solid (in each slice y = const the disc is a segment at
    // height 3 over the axis, one point at each radius). Silico refuses it, structured,
    // naming the arc ("reaches 5 mm past the arc's axis, where it would move backward
    // through its own plane": the disc reaches x 1, the axis is at x −4, and the disc,
    // beyond the axis's x, moves down, against the way the path leaves the plane: Fable's
    // ruling FQ1a, a recorded parity gap). FreeCAD places
    // the disc where the path meets the plane nearest its centre, the origin, and builds the
    // turn from -106.26 to 36.87 degrees: 4 pi theta, its centre by hand. Held as each does.
    let theta = PI - libm::atan(0.75);
    let at_origin = theta - libm::atan(0.75);
    let (volume, [fx, fz]) = turned_disc(4.0, 3.0, -at_origin, theta - at_origin);
    assert!((volume - 4.0 * PI * theta).abs() < 1e-12);
    let centre = [-4.0 + fx, 0.0, -3.0 + fz];
    let cases = loaded(json!([
        disc("s0000001", "disc_r1", "xy", 0.0, 0.0, 1.0),
        {
            "id": "s0000002", "type": "sketch", "v": 1, "name": "arc_back_through_profile", "plane": "xz",
            "points": [
                point("pa000001", -4.0, -3.0, false), point("pa000002", 1.0, -3.0, false),
                point("pa000003", -8.0, 0.0, false)
            ],
            "lines": [], "circles": [],
            "arcs": [{"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": false}],
            "constraints": []
        },
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "back_through_profile",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "FreeCAD's placement, at the origin. Expected: volume {volume}; center {} 0 {}.",
                centre[0], centre[2]
            )
        }
    ]));
    let found = ours(&cases);
    match found.iter().find(|(n, _)| n == "back_through_profile") {
        Some((_, Ours::Failed(e))) => {
            assert_eq!(e.code(), silico_core::ErrorCode::InvalidInput, "{e:?}");
            let text = format!("{e:?}");
            assert!(
                text.contains("aa000001")
                    && text.contains(
                        "reaches 5 mm past the arc's axis, where it would move backward through its own plane"
                    ),
                "{text}"
            );
        }
        other => panic!("{other:?}"),
    }
    let Outcome::Built(freecad) = theirs(&cases, "back_through_profile") else {
        panic!("FreeCAD didn't build it");
    };
    assert!(freecad.valid, "{freecad:?}");
    assert!(
        near(freecad.volume, volume, 1e-6),
        "{freecad:?} against {volume}"
    );
    let f = freecad.center.unwrap();
    for k in [0, 2] {
        assert!(
            (f[k] - centre[k]).abs() < 1e-5,
            "FreeCAD's centre {f:?} against the turn's {centre:?}"
        );
    }
}

#[test]
fn a_square_wholly_past_its_arcs_axis_s12d() {
    // S12d (the M6 milestone review's port case, Fable's ruling FQ1a): the square x 25 to 29,
    // y −2 to 2 on xy, along the quarter arc r 20 on xz about (20, 0, 0) from the origin up
    // to (20, 0, 20). The square lies wholly past the arc's axis (x 20), so turned rigidly
    // about it every point moves down, backward through its plane, and the turn sweeps the
    // quarter annulus r 5 to 9 below the plane. Silico refuses it, naming the arc ("reaches
    // 9 mm past the arc's axis", 29 − 20); FreeCAD builds it valid: a recorded parity gap
    // (docs/ports/sweep.md, section 2). By hand: Pappus, 16 · 7 · π/2 = 56π; the quarter
    // annulus's centroid 4/(3 · π/2) · (9³ − 5³)/(9² − 5²) = 302/(21π) from the axis along
    // +x and down −z; the box [20, −2, −9] to [29, 2, 0].
    let volume = 56.0 * PI;
    let off = 302.0 / (21.0 * PI);
    let centre = [20.0 + off, 0.0, -off];
    let corners = [(25.0, -2.0), (29.0, -2.0), (29.0, 2.0), (25.0, 2.0)];
    let cases = loaded(json!([
        {
            "id": "s0000001", "type": "sketch", "v": 1, "name": "square_past_axis", "plane": "xy",
            "points": corners
                .iter()
                .enumerate()
                .map(|(i, &(x, y))| point(&format!("pa00000{}", i + 1), x, y, false))
                .collect::<Vec<_>>(),
            "lines": (0..4)
                .map(|i| json!({
                    "id": format!("na00000{}", i + 1),
                    "from": format!("pa00000{}", i + 1),
                    "to": format!("pa00000{}", (i + 1) % 4 + 1),
                    "construction": false
                }))
                .collect::<Vec<_>>(),
            "circles": [], "arcs": [], "constraints": []
        },
        {
            "id": "s0000002", "type": "sketch", "v": 1, "name": "quarter_r20", "plane": "xz",
            "points": [
                point("pa000001", 20.0, 0.0, false), point("pa000002", 20.0, 20.0, false),
                point("pa000003", 0.0, 0.0, false)
            ],
            "lines": [], "circles": [],
            "arcs": [{"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": false}],
            "constraints": []
        },
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "wholly_past_axis",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "Refused by Silico: a recorded parity gap. Expected: volume {volume}; center {} 0 {}.",
                centre[0], centre[2]
            )
        }
    ]));
    let found = ours(&cases);
    match found.iter().find(|(n, _)| n == "wholly_past_axis") {
        Some((_, Ours::Failed(e))) => {
            assert_eq!(e.code(), silico_core::ErrorCode::InvalidInput, "{e:?}");
            assert_eq!(e.parameter(), Some("path"), "{e:?}");
            assert_eq!(e.elements(), ["s0000002.sketch.Edge.aa000001"], "{e:?}");
            assert!(
                e.message().contains(
                    "(radius 20 mm), reaches 9 mm past the arc's axis, where it would move backward through its own plane"
                ),
                "{e:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    let Outcome::Built(freecad) = theirs(&cases, "wholly_past_axis") else {
        panic!("FreeCAD didn't build it");
    };
    assert!(freecad.valid, "{freecad:?}");
    assert!(
        near(freecad.volume, volume, 1e-6),
        "{freecad:?} against {volume}"
    );
    let f = freecad.center.unwrap();
    for k in 0..3 {
        assert!(
            (f[k] - centre[k]).abs() < 1e-5,
            "FreeCAD's centre {f:?} against the turn's {centre:?}"
        );
    }
    let [low, high] = freecad.bounds.unwrap();
    for (got, want) in low
        .iter()
        .chain(&high)
        .zip([20.0, -2.0, -9.0, 29.0, 2.0, 0.0])
    {
        assert!((got - want).abs() < 1e-6, "FreeCAD's box {low:?} {high:?}");
    }
}

#[test]
fn open_path_meeting_the_profiles_plane_again_nearer_the_profile() {
    // S7d, a recorded divergence (docs/ports/sweep.md, section 2), held as each side builds
    // it. The disc r 1 at (-6, 0, 0) on xy, and on xz
    // a path from the origin: up 10 to (0, 10); a right turn of 270 degrees, r 20 about
    // (20, 0, 10), to (20, 0, -10) heading -x; a line to (1, 0, -10); a right turn of 90
    // degrees, r 4 about (1, 0, -6), to (-3, 0, -6) heading up; and up 16 to (-3, 0, 10). Its
    // one end on the profile's plane is the origin, 6 from the disc's centre, and the
    // profile is outside both turns. Silico (decision 3(b), SolidWorks' "the start point of
    // the path must lie on the plane of the profile") starts there, the disc 6 to the left
    // of the path all along: by Pappus pi (10 + 26 (3 pi / 2) + 19 + 10 (pi / 2) + 16) =
    // pi (45 + 44 pi). FreeCAD's Pipe adds the profile with no vertex, so OCCT's
    // GeomFill_SectionPlacement takes the point of the path nearest the profile's centre on
    // its plane, (-3, 0, 0) on the last line, 3 away, and carries the disc 3 to the left:
    // pi (45 + 23 (3 pi / 2) + 7 (pi / 2)) = pi (45 + 38 pi). The tubes clear themselves
    // either way (the first and last legs' tubes 3 apart). They differ by 6 pi^2, so the
    // oracle's open paths meet the profile's plane only at their start (features.rs).
    let silico = PI * (45.0 + 44.0 * PI);
    let freecad = PI * (45.0 + 38.0 * PI);
    let cases = loaded(json!([
        disc("s0000001", "disc_r1_at_minus_6", "xy", -6.0, 0.0, 1.0),
        {
            "id": "s0000002", "type": "sketch", "v": 1, "name": "path_back_near_profile", "plane": "xz",
            "points": [
                point("pa000001", 0.0, 0.0, false), point("pa000002", 0.0, 10.0, false),
                point("pa000003", 20.0, 10.0, false), point("pa000004", 20.0, -10.0, false),
                point("pa000005", 1.0, -10.0, false), point("pa000006", 1.0, -6.0, false),
                point("pa000007", -3.0, -6.0, false), point("pa000008", -3.0, 10.0, false)
            ],
            "lines": [
                {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
                {"id": "na000002", "from": "pa000004", "to": "pa000005", "construction": false},
                {"id": "na000003", "from": "pa000007", "to": "pa000008", "construction": false}
            ],
            "circles": [],
            "arcs": [
                {"id": "aa000001", "center": "pa000003", "start": "pa000004", "end": "pa000002", "construction": false},
                {"id": "aa000002", "center": "pa000006", "start": "pa000007", "end": "pa000005", "construction": false}
            ],
            "constraints": []
        },
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "back_near_profile",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!("Silico's placement, decision 3(b). Expected: volume {silico}.")
        }
    ]));
    let found = ours(&cases);
    let ours = built(&found, "back_near_profile");
    assert!(ours.valid, "{ours:?}");
    assert!(
        near(ours.volume, silico, 1e-6),
        "Silico's {ours:?} against {silico}"
    );
    let Outcome::Built(theirs) = theirs(&cases, "back_near_profile") else {
        panic!("FreeCAD didn't build it");
    };
    assert!(theirs.valid, "{theirs:?}");
    assert!(
        near(theirs.volume, freecad, 1e-6),
        "FreeCAD's {theirs:?} against {freecad}"
    );
    // The harness reports it, loudly.
    assert!(!differences(&cases).is_empty());
}
