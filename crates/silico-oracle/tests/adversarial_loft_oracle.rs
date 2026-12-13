//! Hostile and degenerate inputs to the loft oracle (docs/ports/loft.md, section 5, M6.L3):
//! lofts the committed case file doesn't hold, built by the harness as it builds the file's,
//! each checked against values worked by hand here and against FreeCAD. Tests marked
//! `BREAKS:` fail on the harness as it stands, each saying what goes wrong. Needs the FreeCAD
//! oracle (`pixi install -e oracle`) and the workers built, as loft_oracle.rs does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use serde_json::{Value, json};
use silico_oracle::Outcome;
use silico_oracle::features::{
    self, Cases, FeatureCase, Loft, Ours, PartDesignFeature, SketchGeometry, against_expected,
    compare,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

// ---- building documents ----

/// A document of `features`, as the loft file's header has it, loaded as the loft file.
fn load(features: Vec<Value>) -> Result<Option<Cases>, String> {
    let document = json!({
        "silico": 1,
        "units": {"length": "mm", "resolution": "1nm"},
        "naming": 8,
        "features": features,
    });
    let temp = tempfile::Builder::new()
        .prefix("silico-adversarial-loft-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(
        temp.path().join(features::LOFTS),
        serde_json::to_string_pretty(&document).unwrap(),
    )
    .unwrap();
    features::load_lofts(temp.path())
}

fn loaded(features: Vec<Value>) -> Cases {
    load(features).unwrap().unwrap()
}

fn sketch(
    id: &str,
    name: &str,
    plane: Value,
    points: Value,
    lines: Value,
    circles: Value,
) -> Value {
    json!({
        "id": id, "type": "sketch", "v": 1, "name": name, "plane": plane,
        "points": points, "lines": lines, "circles": circles, "arcs": [], "constraints": [],
    })
}

/// A sketch on the construction plane `plane`, its frame the plane's own.
fn on(plane: &str) -> Value {
    json!({"feature": plane, "x": "+x", "reversed": false})
}

const ON_DATUM: &str = "FreeCAD: offset 0 0 0; axis 0 0 1; angle 0; reversed false.";

/// A square from `(x0, y0)` to `(x1, y1)`, drawn as TestSketcherApp draws one: from its top
/// left corner, clockwise.
fn square(id: &str, name: &str, plane: Value, [x0, y0, x1, y1]: [f64; 4]) -> Value {
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": x0, "y": y1, "construction": false},
            {"id": "pa000002", "x": x1, "y": y1, "construction": false},
            {"id": "pa000003", "x": x1, "y": y0, "construction": false},
            {"id": "pa000004", "x": x0, "y": y0, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
            {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false},
            {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false},
            {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false},
        ]),
        json!([]),
    );
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

fn circle(id: &str, name: &str, plane: Value, radius: f64) -> Value {
    let mut s = sketch(
        id,
        name,
        plane,
        json!([{"id": "pa000001", "x": 0, "y": 0, "construction": false}]),
        json!([]),
        json!([{"id": "ca000001", "center": "pa000001", "radius": radius, "construction": false}]),
    );
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

/// A sketch of one point that isn't construction: a point section (decision 5).
fn point(id: &str, name: &str, plane: Value, [x, y]: [f64; 2]) -> Value {
    let mut s = sketch(
        id,
        name,
        plane,
        json!([{"id": "pa000001", "x": x, "y": y, "construction": false}]),
        json!([]),
        json!([]),
    );
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

/// A plane `distance` up from XY, as FreeCAD's datum on XY_Plane moved along z.
fn datum(id: &str, name: &str, distance: f64) -> Value {
    json!({
        "id": id, "type": "plane", "v": 1, "name": name,
        "method": {"type": "offset", "from": "xy", "distance": distance},
        "reversed": false,
        "note": format!("FreeCAD: offset 0 0 {distance}; axis 0 0 1; angle 0; reversed false."),
    })
}

fn loft(id: &str, name: &str, sections: &[&str], ruled: bool, expected: &str) -> Value {
    json!({
        "id": id, "type": "loft", "v": 1, "name": name, "sections": sections,
        "ruled": ruled, "closed": false,
        "note": format!("By hand. Expected: {expected}."),
    })
}

fn report(found: &[String]) -> String {
    format!("{} differences:\n{}", found.len(), found.join("\n"))
}

/// Every difference the oracle finds in `cases`: Silico's rebuild against FreeCAD's and
/// against the expected values.
fn differences(cases: &Cases) -> Vec<String> {
    features::run(cases)
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .clone()
}

fn loft_of(case: &mut FeatureCase) -> &mut Loft {
    match case.model.last_mut() {
        Some(PartDesignFeature::Loft(loft)) => loft,
        other => panic!("{}'s model ends with {other:?}", case.name),
    }
}

/// The geometry the harness hands FreeCAD for the sketch `id` of `case`.
fn geometry(case: &FeatureCase, id: &str) -> Vec<SketchGeometry> {
    case.model
        .iter()
        .find_map(|f| match f {
            PartDesignFeature::Sketch {
                id: i, geometry, ..
            }
            | PartDesignFeature::SketchOnDatum {
                id: i, geometry, ..
            } if i == id => Some(geometry.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{} has no sketch {id}", case.name))
}

// The values worked by hand for the cases below.

/// L8: a circle r 5 lofted to a point 15 above its centre, a cone: 125 pi; its area the disc's
/// 25 pi and the cone's pi r l, l = sqrt(25 + 225); its center a quarter of the way up.
const CONE: &str =
    "volume 392.6990816987241; area 326.9045229846474; box -5 -5 0 5 5 15; center 0 0 3.75";
/// The same cone lofted from its apex down onto the circle at z 0: the same solid.
const CONE_FROM_APEX: &str = CONE;

// ---- point sections (decision 5): none is in the committed file ----

#[test]
fn a_cone_lofted_to_a_point_on_a_datum_matches_freecad_and_125_pi() {
    // L8: no case of the committed file has a point section, though the port note makes
    // them a decision (5) and FreeCAD's history fixes them (4483c7afd1, 088f51632b).
    let cases = loaded(vec![
        circle("s0000001", "cone_base", json!("xy"), 5.0),
        datum("w0000001", "apex_plane", 15.0),
        point("s0000002", "cone_apex", on("w0000001"), [0.0, 0.0]),
        loft(
            "k0000001",
            "cone_to_apex",
            &["s0000001", "s0000002"],
            false,
            CONE,
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn a_cone_lofted_from_a_point_matches_freecad_and_125_pi() {
    // The apex first, then the circle: OCCT takes a vertex first or last alike.
    let cases = loaded(vec![
        circle("s0000001", "cone_base", json!("xy"), 5.0),
        datum("w0000001", "apex_plane", 15.0),
        point("s0000002", "cone_apex", on("w0000001"), [0.0, 0.0]),
        loft(
            "k0000001",
            "cone_from_apex",
            &["s0000002", "s0000001"],
            false,
            CONE_FROM_APEX,
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn a_cone_lofted_to_a_point_sketched_on_a_plane_holding_the_loft_matches_freecad() {
    // The apex on XZ at (0, 15), (0, 0, 15): its plane holds the loft's direction, which a
    // face section's may not (decision 3), but a point has no plane of its own to judge.
    let cases = loaded(vec![
        circle("s0000001", "cone_base", json!("xy"), 5.0),
        point("s0000002", "cone_apex", json!("xz"), [0.0, 15.0]),
        loft(
            "k0000001",
            "cone_to_xz_apex",
            &["s0000001", "s0000002"],
            false,
            CONE,
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn a_point_section_held_by_a_construction_line_reaches_freecad_as_a_point() {
    // BREAKS: the apex is a point that isn't construction, and every curve of its sketch is
    // construction (a centreline from it), so Silico lofts to it (`point_section`). But the
    // harness hands FreeCAD a sketch's lone points only where no curve holds them (`held`
    // counts construction curves too), so FreeCAD's sketch is the construction line alone,
    // its shape empty, and FreeCAD's loft fails where Silico's builds the cone: a false
    // difference the oracle reports as Silico's.
    let mut apex = sketch(
        "s0000002",
        "cone_apex_on_axis",
        on("w0000001"),
        json!([
            {"id": "pa000001", "x": 0, "y": 0, "construction": false},
            {"id": "pa000002", "x": 5, "y": 0, "construction": true},
        ]),
        json!([{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true}]),
        json!([]),
    );
    apex["note"] = json!(ON_DATUM);
    let cases = loaded(vec![
        circle("s0000001", "cone_base", json!("xy"), 5.0),
        datum("w0000001", "apex_plane", 15.0),
        apex,
        loft(
            "k0000001",
            "cone_to_held_apex",
            &["s0000001", "s0000002"],
            false,
            CONE,
        ),
    ]);
    let cone = case(&cases.cases, "cone_to_held_apex");
    let handed = geometry(&cone, "s0000002");
    let found = differences(&cases);
    assert!(
        handed.iter().any(|g| matches!(
            g,
            SketchGeometry::Point {
                construction: false,
                ..
            }
        )) && found.is_empty(),
        "the apex reaches FreeCAD as {handed:?}, and {}",
        report(&found)
    );
}

#[test]
fn a_profile_with_a_stray_point_lofts_as_without_it() {
    // The stray point in the profile, not a later section: FreeCAD's front face is the
    // profile's verified face (getTopoShapeVerifiedFace), which the vertex reaches too.
    let mut profile = square("s0000001", "tnp_profile", json!("xy"), [0.0, 0.0, 1.0, 1.0]);
    profile["points"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "pa000005", "x": 5, "y": 5, "construction": false}));
    let cases = loaded(vec![
        profile,
        datum("w0000001", "tnp_plane", 3.0),
        square(
            "s0000002",
            "tnp_section",
            on("w0000001"),
            [0.0, 0.0, 2.0, 2.0],
        ),
        loft(
            "k0000001",
            "tnp_profile_with_a_stray_point",
            &["s0000001", "s0000002"],
            false,
            "volume 7; area 23.486832980505138; box 0 0 0 2 2 3; center 0.8035714285714286 0.8035714285714286 1.8214285714285714",
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

// ---- face sections FreeCAD reads otherwise than Silico's profile ----

#[test]
fn a_section_with_a_stray_point_lofts_as_without_it() {
    // A lone point beside a section's square isn't construction: Silico's profile takes the
    // square alone; the harness hands FreeCAD the point too, and FreeCAD's section takes its
    // wires and ignores the vertex (FeatureLoft.cpp's getSectionShape). TNP's loft, 7.
    let mut section = square(
        "s0000002",
        "tnp_section",
        on("w0000001"),
        [0.0, 0.0, 2.0, 2.0],
    );
    section["points"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "pa000005", "x": 5, "y": 5, "construction": false}));
    let cases = loaded(vec![
        square("s0000001", "tnp_profile", json!("xy"), [0.0, 0.0, 1.0, 1.0]),
        datum("w0000001", "tnp_plane", 3.0),
        section,
        loft(
            "k0000001",
            "tnp_with_a_stray_point",
            &["s0000001", "s0000002"],
            false,
            "volume 7; area 23.486832980505138; box 0 0 0 2 2 3; center 0.8035714285714286 0.8035714285714286 1.8214285714285714",
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

// ---- bases: a loft onto a solid, and a loft cut from a loft ----

#[test]
fn a_loft_onto_a_box_fuses_as_freecad_fuses_it() {
    // No committed loft has a base: L1's loft on a unit cube below it, fused: 1 + 1; its
    // area the cube's five open faces and L1's 7.236068 less its bottom; its center the two
    // centers' mean.
    let mut simple = loft(
        "k0000001",
        "loft_on_a_cube",
        &["s0000001", "s0000002"],
        false,
        "volume 2; area 11.23606797749979; box 0 0 -1 1 1 2; center 0.5 0.4166666666666667 0.08333333333333333",
    );
    simple["base"] = json!("b0000001");
    let cases = loaded(vec![
        json!({
            "id": "b0000001", "type": "box", "v": 1, "name": "cube_below",
            "position": [0, 0, -1], "length": 1, "width": 1, "height": 1,
        }),
        square(
            "s0000001",
            "simple_profile",
            json!("xy"),
            [0.0, 0.0, 1.0, 1.0],
        ),
        square(
            "s0000002",
            "simple_section",
            json!("xz"),
            [0.0, 1.0, 1.0, 2.0],
        ),
        simple,
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn a_loft_cut_from_a_loft_builds_both_in_one_body() {
    // TNP's loft, 7, less a loft through it from [0.25, 0.75] square at z 0 to [0.5, 1.5]
    // square at z 3: each slice a square of side 0.5 + z / 6, 1.75 by the prismatoid
    // (h / 6)(0.25 + 4 (0.5625) + 1); 5.25 left, and since the cut is the base scaled by a
    // half about the line its corners share, its center is the base's.
    let mut cut = loft(
        "k0000002",
        "loft_cut_of_a_loft",
        &["s0000003", "s0000004"],
        false,
        "volume 5.25; box 0 0 0 2 2 3; center 0.8035714285714286 0.8035714285714286 1.8214285714285714",
    );
    cut["type"] = json!("loft_cut");
    cut["base"] = json!("k0000001");
    let cases = loaded(vec![
        square("s0000001", "tnp_profile", json!("xy"), [0.0, 0.0, 1.0, 1.0]),
        datum("w0000001", "tnp_plane", 3.0),
        square(
            "s0000002",
            "tnp_section",
            on("w0000001"),
            [0.0, 0.0, 2.0, 2.0],
        ),
        loft(
            "k0000001",
            "tnp_loft",
            &["s0000001", "s0000002"],
            false,
            "volume 7; area 23.486832980505138; box 0 0 0 2 2 3; center 0.8035714285714286 0.8035714285714286 1.8214285714285714",
        ),
        square(
            "s0000003",
            "cut_profile",
            json!("xy"),
            [0.25, 0.25, 0.75, 0.75],
        ),
        square(
            "s0000004",
            "cut_section",
            on("w0000001"),
            [0.5, 0.5, 1.5, 1.5],
        ),
        cut,
    ]);
    let model = &case(&cases.cases, "loft_cut_of_a_loft").model;
    let lofts = model
        .iter()
        .filter(|f| matches!(f, PartDesignFeature::Loft(_)))
        .count();
    assert_eq!(lofts, 2, "{model:?}");
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

// ---- three sections and more, open: none is in the committed file ----

/// Squares centred on Z: side 2 at z 0, 1 at z 1, 2 at z 3.
fn three_squares(ruled: bool, expected: &str) -> Vec<Value> {
    vec![
        square("s0000001", "bottom", json!("xy"), [-1.0, -1.0, 1.0, 1.0]),
        datum("w0000001", "waist_plane", 1.0),
        square("s0000002", "waist", on("w0000001"), [-0.5, -0.5, 0.5, 0.5]),
        datum("w0000002", "top_plane", 3.0),
        square("s0000003", "top", on("w0000002"), [-1.0, -1.0, 1.0, 1.0]),
        loft(
            "k0000001",
            "three_squares",
            &["s0000001", "s0000002", "s0000003"],
            ruled,
            expected,
        ),
    ]
}

/// Ruled, two frustums of squares: 7/3 + 14/3 = 7; its center at 45/28 by their moments
/// (11/12 and 197/12 over 7); its area the ends' 8 and the trapezoids' 4 (1.5)(sqrt 1.25)
/// and 4 (1.5)(sqrt 4.25); 2 ends and 8 walls, the 3 squares' 12 edges and 8 side edges,
/// 12 corners.
const THREE_RULED: &str = "volume 7; area 27.07752080935235; faces 10; edges 20; vertices 12; box -1 -1 0 1 1 3; center 0 0 1.6071428571428572";

#[test]
fn three_squares_ruled_on_two_datums_match_freecad_and_by_hand() {
    let cases = loaded(three_squares(true, THREE_RULED));
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn three_squares_smoothed_agree_with_freecad() {
    // Smoothed through three sections, the one place the kernel's `SetMaxDegree(5)` and
    // FreeCAD's own approximation could part: no hand value, so FreeCAD's against Silico's
    // alone, to the case's tolerance.
    let cases = loaded(three_squares(false, THREE_RULED));
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let theirs = features::freecad(&cases.cases).unwrap();
    let Ours::Built(built) = &ours[0] else {
        panic!("{:?}", ours[0]);
    };
    let how = compare(&cases.cases[0], &Outcome::Built(built.clone()), &theirs[0]);
    assert!(
        how.is_empty(),
        "{how:?}: ours {built:?}, FreeCAD's {:?}",
        theirs[0]
    );
}

#[test]
fn the_oracle_catches_sections_handed_to_freecad_out_of_order() {
    // A harness that hands FreeCAD the Sections after the Profile in reverse (or sorted by
    // timeline, as `chain` sorts the sketches) is wrong. On three squares of different
    // heights, FreeCAD's loft then doubles back, and the expected values say so.
    let cases = loaded(three_squares(true, THREE_RULED));
    let mut spoiled = cases.cases[0].clone();
    loft_of(&mut spoiled).sections[1..].reverse();
    let theirs = features::freecad(std::slice::from_ref(&spoiled)).unwrap();
    assert!(
        !against_expected(&spoiled, &theirs[0]).is_empty(),
        "out of order passes: {:?}",
        theirs[0]
    );
}

#[test]
fn the_committed_cases_catch_sections_handed_to_freecad_out_of_order() {
    // BREAKS: every committed loft but the closed ring has two sections, so reversing the
    // Sections after the Profile changes nothing, and the ring run the other way round is
    // the same ring. A harness (oracle.py's `o.Sections = ...`) that reverses or otherwise
    // reorders a loft's Sections passes every committed case: the oracle can't see it. A
    // three-section open loft (three_squares above) would.
    let described =
        features::described(&features::load_lofts(Path::new(CASES)).unwrap().unwrap()).unwrap();
    let spoiled: Vec<FeatureCase> = described
        .iter()
        .filter(|c| matches!(c.model.last(), Some(PartDesignFeature::Loft(_))))
        .cloned()
        .map(|mut c| {
            loft_of(&mut c).sections[1..].reverse();
            c
        })
        .collect();
    let theirs = features::freecad(&spoiled).unwrap();
    let caught = spoiled
        .iter()
        .zip(&theirs)
        .filter(|(c, o)| !against_expected(c, o).is_empty())
        .count();
    let names: Vec<&str> = spoiled.iter().map(|c| c.name.as_str()).collect();
    assert!(
        caught > 0,
        "no committed loft case catches its Sections reordered: {names:?}, FreeCAD's {theirs:?}"
    );
}

// ---- a square to a circle: where the matching cuts ----

#[test]
fn a_square_lofted_to_a_circle_ruled_matches_freecad_and_by_hand() {
    // L6 ruled: square 10 on XY to circle r 5 20 above. No committed case has sections of
    // different edge counts, where Silico's matching cuts (decision 3) and FreeCAD's polar
    // method cuts. Each corner ruled to the circle at its angle, the side at x = 5 cut by the
    // ray through the circle's vertex: A(t) = 100 (1 - t)^2 + 2 B t (1 - t) + 25 pi t^2, B =
    // 200 sqrt 2 / pi, so (20/3)(100 + 25 pi + B), its center 20 (100/12 + B/6 + 25 pi/4) /
    // ((100 + B + 25 pi)/3) up; 2 ends and 5 walls, 15 edges, 10 vertices (loft.md, L6).
    let cases = loaded(vec![
        square("s0000001", "square", json!("xy"), [-5.0, -5.0, 5.0, 5.0]),
        datum("w0000001", "circle_plane", 20.0),
        circle("s0000002", "circle", on("w0000001"), 5.0),
        loft(
            "k0000001",
            "square_to_circle",
            &["s0000001", "s0000002"],
            true,
            "volume 1790.476319703036; faces 7; edges 15; vertices 10; box -5 -5 0 5 5 20; center 0 0 9.600475333032898",
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

// ---- the case file's own rules ----

#[test]
fn a_loft_on_a_datum_whose_note_gives_no_center_is_refused() {
    // A section on a construction plane lands where the plane's frame does, which only the
    // center pins: the harness refuses the case, naming it.
    let refused = load(vec![
        square("s0000001", "tnp_profile", json!("xy"), [0.0, 0.0, 1.0, 1.0]),
        datum("w0000001", "tnp_plane", 3.0),
        square(
            "s0000002",
            "tnp_section",
            on("w0000001"),
            [0.0, 0.0, 2.0, 2.0],
        ),
        loft(
            "k0000001",
            "tnp_loft",
            &["s0000001", "s0000002"],
            false,
            "volume 7",
        ),
    ])
    .unwrap_err();
    assert!(
        refused.contains("tnp_loft") && refused.contains("center"),
        "{refused}"
    );
}

#[test]
fn a_loft_whose_note_gives_no_expected_values_is_refused() {
    let mut simple = loft(
        "k0000001",
        "no_values",
        &["s0000001", "s0000002"],
        false,
        "volume 1",
    );
    simple["note"] = json!("TestLoft's L1, its values left out.");
    let refused = load(vec![
        square(
            "s0000001",
            "simple_profile",
            json!("xy"),
            [0.0, 0.0, 1.0, 1.0],
        ),
        square(
            "s0000002",
            "simple_section",
            json!("xz"),
            [0.0, 1.0, 1.0, 2.0],
        ),
        simple,
    ])
    .unwrap_err();
    assert!(
        refused.contains("no_values") && refused.contains("Expected: "),
        "{refused}"
    );
}

#[test]
fn a_loft_sections_order_reaches_freecad_as_the_document_has_it_not_the_timelines() {
    // The sketches drawn in one order, lofted in another: FreeCAD's body builds them in the
    // timeline's order, and its Profile and Sections are the loft's, never sorted.
    let cases = loaded(vec![
        square("s0000001", "top", json!("xz"), [0.0, 1.0, 1.0, 2.0]),
        square("s0000002", "bottom", json!("xy"), [0.0, 0.0, 1.0, 1.0]),
        loft(
            "k0000001",
            "drawn_top_first",
            &["s0000002", "s0000001"],
            false,
            "volume 1; area 7.23606797749979; box 0 0 0 1 1 2; center 0.5 0.3333333333333333 0.6666666666666666",
        ),
    ]);
    let mut drawn = case(&cases.cases, "drawn_top_first");
    assert_eq!(loft_of(&mut drawn).sections, ["s0000002", "s0000001"]);
    let theirs = features::freecad(std::slice::from_ref(&drawn)).unwrap();
    assert!(
        against_expected(&drawn, &theirs[0]).is_empty(),
        "{:?}",
        theirs[0]
    );
}
