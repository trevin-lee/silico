//! Hostile and degenerate inputs to the loft oracle (docs/ports/loft.md, section 5, M6.L3):
//! lofts the committed case file doesn't hold, built by the harness as it builds the file's,
//! each checked against values worked by hand here and against FreeCAD. Needs the FreeCAD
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
        "naming": 10,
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

/// The cone to an apex 15 above the circle's centre whose sketch holds the apex point and
/// construction curves through it, added by `construction`: Silico lofts to the point
/// (`point_section`), and FreeCAD, whose sketch leaves construction out of its shape, must be
/// handed the point as a point of its own, or its loft fails where Silico's builds the cone,
/// a false difference the oracle would report as Silico's.
fn cone_to_held_apex(construction: impl FnOnce(&mut Value)) {
    let mut apex = sketch(
        "s0000002",
        "cone_apex_on_axis",
        on("w0000001"),
        json!([
            {"id": "pa000001", "x": 0, "y": 0, "construction": false},
            {"id": "pa000002", "x": 5, "y": 0, "construction": true},
            {"id": "pa000003", "x": 0, "y": 5, "construction": true},
        ]),
        json!([]),
        json!([]),
    );
    construction(&mut apex);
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
    let points: Vec<[f64; 2]> = handed
        .iter()
        .filter_map(|g| match g {
            SketchGeometry::Point {
                at,
                construction: false,
                ..
            } => Some(*at),
            _ => None,
        })
        .collect();
    assert_eq!(
        points,
        [[0.0, 0.0]],
        "the apex reaches FreeCAD as {handed:?}"
    );
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn a_point_section_held_by_a_construction_line_reaches_freecad_as_a_point() {
    // A centreline from the apex.
    cone_to_held_apex(|apex| {
        apex["lines"] = json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true},
        ]);
    });
}

#[test]
fn a_point_section_held_by_a_construction_circle_reaches_freecad_as_a_point() {
    // A construction circle about the apex, its centre.
    cone_to_held_apex(|apex| {
        apex["circles"] = json!([
            {"id": "ca000001", "center": "pa000001", "radius": 5, "construction": true},
        ]);
    });
}

#[test]
fn a_point_section_held_by_a_construction_arc_reaches_freecad_as_a_point() {
    // A construction arc about the apex, its centre.
    cone_to_held_apex(|apex| {
        apex["arcs"] = json!([
            {"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": true},
        ]);
    });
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

/// A section centred on the origin: a circle r `circle` and a square of side `side`, each
/// curve drawn as the case file would hold it, the square's lines before the circle.
fn circle_and_square(id: &str, name: &str, plane: Value, circle: f64, side: f64) -> Value {
    let h = side / 2.0;
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": 0, "y": 0, "construction": false},
            {"id": "pa000002", "x": -h, "y": h, "construction": false},
            {"id": "pa000003", "x": h, "y": h, "construction": false},
            {"id": "pa000004", "x": h, "y": -h, "construction": false},
            {"id": "pa000005", "x": -h, "y": -h, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000002", "to": "pa000003", "construction": false},
            {"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false},
            {"id": "na000003", "from": "pa000004", "to": "pa000005", "construction": false},
            {"id": "na000004", "from": "pa000005", "to": "pa000002", "construction": false},
        ]),
        json!([{"id": "ca000001", "center": "pa000001", "radius": circle, "construction": false}]),
    );
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

#[test]
fn a_section_whose_hole_is_another_kind_of_curve_reaches_freecad_outer_loop_first() {
    // FreeCAD 1.1.3 pairs a loft's loops by their order in each section's shape (it sorts them
    // by nesting only after 1.1.3, fceab772d2), and a sketch's shape gives them in the order
    // their curves come. A circle r 10 round a square hole of side 4, lofted ruled to a square
    // of side 20 round a circle hole r 2, 10 above: handed over as drawn (lines, then
    // circles), the first section's hole would come first and the second's outer loop, and
    // FreeCAD would loft them crosswise (354.81, its centre outside its own box), where
    // Silico pairs outer with outer (decision 4). The harness hands each section's outer
    // loop first. No hand value: FreeCAD's against Silico's, to the case's tolerance.
    let cases = loaded(vec![
        circle_and_square("s0000001", "round_outside", json!("xy"), 10.0, 4.0),
        datum("w0000001", "top_plane", 10.0),
        circle_and_square("s0000002", "square_outside", on("w0000001"), 2.0, 20.0),
        loft(
            "k0000001",
            "hole_of_another_kind",
            &["s0000001", "s0000002"],
            true,
            // Not compared: the note must give a center for a case on a plane.
            "volume 1; center 0 0 5",
        ),
    ]);
    let crossed = case(&cases.cases, "hole_of_another_kind");
    let first = |id: &str| match geometry(&crossed, id).first() {
        Some(SketchGeometry::Circle { .. }) => "circle",
        Some(SketchGeometry::Line { .. }) => "line",
        other => panic!("{id} begins with {other:?}"),
    };
    assert_eq!((first("s0000001"), first("s0000002")), ("circle", "line"));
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

// ---- three sections: the committed three squares, smoothed, and out of order ----

/// The committed loft file with the feature named `name` changed by `edit`, loaded from a
/// directory of its own.
fn committed_editing(name: &str, edit: impl FnOnce(&mut Value)) -> Cases {
    let text = std::fs::read_to_string(Path::new(CASES).join(features::LOFTS)).unwrap();
    let mut document: Value = serde_json::from_str(&text).unwrap();
    let found = document["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == name)
        .unwrap();
    edit(found);
    let temp = tempfile::Builder::new()
        .prefix("silico-adversarial-loft-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(
        temp.path().join(features::LOFTS),
        serde_json::to_string_pretty(&document).unwrap(),
    )
    .unwrap();
    features::load_lofts(temp.path()).unwrap().unwrap()
}

#[test]
fn three_squares_smoothed_agree_with_freecad() {
    // The committed three squares smoothed through their sections, the one place the
    // kernel's `SetMaxDegree(5)` and FreeCAD's own approximation could part: no hand value
    // (the note's is the ruled loft's, which the smoothed one doesn't meet), so FreeCAD's
    // against Silico's alone, to the case's tolerance.
    // Its fingerprint is the ruled loft's, so it goes, as a new feature's would be missing.
    let cases = committed_editing("loft_three_squares", |loft| {
        loft["ruled"] = json!(false);
        loft.as_object_mut().unwrap().remove("fingerprint");
    });
    let at = cases
        .cases
        .iter()
        .position(|c| c.name == "loft_three_squares")
        .unwrap();
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let theirs = features::freecad(std::slice::from_ref(&cases.cases[at])).unwrap();
    let Ours::Built(built) = &ours[at] else {
        panic!("{:?}", ours[at]);
    };
    let how = compare(&cases.cases[at], &Outcome::Built(built.clone()), &theirs[0]);
    assert!(
        how.is_empty(),
        "{how:?}: ours {built:?}, FreeCAD's {:?}",
        theirs[0]
    );
}

#[test]
fn the_committed_cases_catch_sections_handed_to_freecad_out_of_order() {
    // A harness (oracle.py's `o.Sections = ...`) that hands FreeCAD the Sections after the
    // Profile in reverse, or sorted by timeline as `chain` sorts the sketches, is wrong. Two
    // sections reversed after the first are the same two, and the closed ring run the other
    // way round is the same ring; the committed three squares, reversed after the first,
    // double back, and their expected values say so.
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
    let caught: Vec<&str> = spoiled
        .iter()
        .zip(&theirs)
        .filter(|(c, o)| !against_expected(c, o).is_empty())
        .map(|(c, _)| c.name.as_str())
        .collect();
    assert_eq!(caught, ["loft_three_squares"], "FreeCAD's {theirs:?}");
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

// ---- loops reaching FreeCAD outer first, whatever their curves ----

/// A square of side 10 round a shallow D: a line from (-2, 0) to (2, 0) closed by an arc of
/// radius 6 about (0, -sqrt 32), bulging 0.34 above it; the arc's whole circle (12 across)
/// reaches past the square, its sweep doesn't.
fn square_round_shallow_d(id: &str, name: &str, plane: Value) -> Value {
    let c = -(32.0_f64).sqrt();
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": -5, "y": 5, "construction": false},
            {"id": "pa000002", "x": 5, "y": 5, "construction": false},
            {"id": "pa000003", "x": 5, "y": -5, "construction": false},
            {"id": "pa000004", "x": -5, "y": -5, "construction": false},
            {"id": "pa000005", "x": 2, "y": 0, "construction": false},
            {"id": "pa000006", "x": -2, "y": 0, "construction": false},
            {"id": "pa000007", "x": 0, "y": c, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
            {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false},
            {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false},
            {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false},
            {"id": "na000005", "from": "pa000006", "to": "pa000005", "construction": false},
        ]),
        json!([]),
    );
    s["arcs"] = json!([
        {"id": "aa000001", "center": "pa000007", "start": "pa000005", "end": "pa000006", "construction": false},
    ]);
    s
}

#[test]
fn a_hole_bounded_by_a_shallow_arc_reaches_freecad_after_its_outer_loop() {
    // The D's arc boxed by its whole circle would rank the hole first, and FreeCAD would loft
    // it to the next section's outer square, crosswise, an invalid 738.23; by its sweep, the
    // D lies inside the square, and the square goes first, so FreeCAD lofts hole to hole and
    // builds a valid solid. Not compared with Silico's, a recorded divergence (docs/ports/
    // loft.md, section 2 and decision 3): the D (a line and an arc) lofted to a circle is cut
    // by the core at every loop's vertex rays, merged only within 1e-7, so the circle's
    // vertex ray and the D's two vertices make three hole walls, 9 faces, 977.30; OCCT's 10%
    // snap makes two, 8 faces, 977.01. No hand value settles it, so it isn't in lofts.silico;
    // both counts are pinned here.
    let cases = loaded(vec![
        square_round_shallow_d("s0000001", "square_round_d", json!("xy")),
        datum("w0000001", "top_plane", 10.0),
        circle_and_square("s0000002", "square_round_circle", on("w0000001"), 1.0, 10.0),
        loft(
            "k0000001",
            "shallow_d",
            &["s0000001", "s0000002"],
            true,
            // Not compared: the note must give a center for a case on a plane.
            "volume 1; center 0 0 5",
        ),
    ]);
    let d = case(&cases.cases, "shallow_d");
    let handed = geometry(&d, "s0000001");
    assert!(
        matches!(handed.first(), Some(SketchGeometry::Line { id, .. }) if id != "na000005"),
        "the first section begins with {:?}",
        handed.first()
    );
    let theirs = features::freecad(&cases.cases).unwrap();
    let Outcome::Built(built) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!(built.valid && built.volume > 950.0, "{built:?}");
    assert_eq!(built.faces, 8, "FreeCAD's snap: {built:?}");
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let Ours::Built(silico) = &ours[0] else {
        panic!("{:?}", ours[0]);
    };
    assert_eq!(silico.faces, 9, "the core's three hole columns: {silico:?}");
    assert!((silico.volume - 977.30).abs() < 5e-3, "{silico:?}");
}

#[test]
fn a_lens_hole_inside_a_square_is_handed_after_the_square() {
    // A lens of two arcs r 13 meeting at (12, 0) and (-12, 0), 24 by 16 inside a square of
    // side 28: its arcs' whole circles' box (26 by 36) is wider than the square's, its
    // sweeps' isn't.
    let lens = |id: &str, name: &str, plane: Value| {
        let mut s = sketch(
            id,
            name,
            plane,
            json!([
                {"id": "pa000001", "x": -14, "y": 14, "construction": false},
                {"id": "pa000002", "x": 14, "y": 14, "construction": false},
                {"id": "pa000003", "x": 14, "y": -14, "construction": false},
                {"id": "pa000004", "x": -14, "y": -14, "construction": false},
                {"id": "pa000005", "x": -12, "y": 0, "construction": false},
                {"id": "pa000006", "x": 12, "y": 0, "construction": false},
                {"id": "pa000007", "x": 0, "y": -5, "construction": false},
                {"id": "pa000008", "x": 0, "y": 5, "construction": false},
            ]),
            json!([
                {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
                {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false},
                {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false},
                {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false},
            ]),
            json!([]),
        );
        s["arcs"] = json!([
            {"id": "aa000001", "center": "pa000007", "start": "pa000006", "end": "pa000005", "construction": false},
            {"id": "aa000002", "center": "pa000008", "start": "pa000005", "end": "pa000006", "construction": false},
        ]);
        if s["plane"].is_object() {
            s["note"] = json!(ON_DATUM);
        }
        s
    };
    let cases = loaded(vec![
        lens("s0000001", "bottom", json!("xy")),
        datum("w0000001", "top_plane", 10.0),
        lens("s0000002", "top", on("w0000001")),
        loft(
            "k0000001",
            "lens",
            &["s0000001", "s0000002"],
            true,
            "volume 1; center 0 0 5",
        ),
    ]);
    let handed = geometry(&case(&cases.cases, "lens"), "s0000001");
    assert!(
        matches!(handed.first(), Some(SketchGeometry::Line { .. })),
        "the hole is handed first: {handed:?}"
    );
}

#[test]
fn an_outer_loop_of_short_lines_reaches_freecad_before_a_wider_hole_curve() {
    // A square of side 20 as eight lines of 10 round a circle r 6: each line alone reaches
    // less far than the circle, the loop they make farther. Loops are ranked whole.
    let corners = [
        [-10.0, 10.0],
        [0.0, 10.0],
        [10.0, 10.0],
        [10.0, 0.0],
        [10.0, -10.0],
        [0.0, -10.0],
        [-10.0, -10.0],
        [-10.0, 0.0],
    ];
    let mut points = vec![json!({"id": "pa000009", "x": 0, "y": 0, "construction": false})];
    let mut lines = Vec::new();
    for (k, [x, y]) in corners.iter().enumerate() {
        points.push(
            json!({"id": format!("pa00000{}", k + 1), "x": x, "y": y, "construction": false}),
        );
        lines.push(json!({
            "id": format!("na00000{}", k + 1),
            "from": format!("pa00000{}", k + 1),
            "to": format!("pa00000{}", (k + 1) % 8 + 1),
            "construction": false,
        }));
    }
    let eight = sketch(
        "s0000001",
        "eight_round_six",
        json!("xy"),
        Value::Array(points),
        Value::Array(lines),
        json!([{"id": "ca000001", "center": "pa000009", "radius": 6, "construction": false}]),
    );
    let cases = loaded(vec![
        eight,
        datum("w0000001", "top_plane", 10.0),
        circle_and_square("s0000002", "square_outside", on("w0000001"), 2.0, 20.0),
        loft(
            "k0000001",
            "short_lines_outside",
            &["s0000001", "s0000002"],
            true,
            "volume 1; center 0 0 5",
        ),
    ]);
    let c = case(&cases.cases, "short_lines_outside");
    let first = |id: &str| match geometry(&c, id).first() {
        Some(SketchGeometry::Circle { .. }) => "circle",
        Some(SketchGeometry::Line { .. }) => "line",
        other => panic!("{id} begins with {other:?}"),
    };
    assert_eq!((first("s0000001"), first("s0000002")), ("line", "line"));
}

/// The first section of the case `name`, a loft of `build`'s sketch on XY to the same sketch
/// 10 up, as the harness hands it to FreeCAD.
fn handed_first_section(
    name: &str,
    build: &dyn Fn(&str, &str, Value) -> Value,
    expected: &str,
) -> (Cases, Vec<SketchGeometry>) {
    let cases = loaded(vec![
        build("s0000001", "bottom", json!("xy")),
        datum("w0000001", "top_plane", 10.0),
        build("s0000002", "top", on("w0000001")),
        loft("k0000001", name, &["s0000001", "s0000002"], true, expected),
    ]);
    let handed = geometry(&case(&cases.cases, name), "s0000001");
    (cases, handed)
}

/// A pac-man round a circle r 4 at (-5, 0): an arc r 10 about the origin, counter-clockwise
/// from (sqrt 99, 1) to (sqrt 99, -1), 348.5 degrees, closed by two lines to the centre. Its
/// sweep passes +y, -x, and -y but not +x: its box is 19.95 by 20 (399), the hole's 64; from
/// its ends alone, or with its sweep taken the other way, under 40.
fn pacman(id: &str, name: &str, plane: Value) -> Value {
    let y = 99.0_f64.sqrt();
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": 0, "y": 0, "construction": false},
            {"id": "pa000002", "x": y, "y": 1, "construction": false},
            {"id": "pa000003", "x": y, "y": -1, "construction": false},
            {"id": "pa000004", "x": -5, "y": 0, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
            {"id": "na000002", "from": "pa000003", "to": "pa000001", "construction": false},
        ]),
        json!([{"id": "ca000001", "center": "pa000004", "radius": 4, "construction": false}]),
    );
    s["arcs"] = json!([
        {"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": false},
    ]);
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

#[test]
fn a_pacman_outer_loop_reaches_freecad_before_its_hole() {
    // An arc of more than half a turn, the outer loop's: the hole goes first if its sweep is
    // read the other way round or its box taken from its ends.
    let (_, handed) = handed_first_section("pacman", &pacman, "volume 1; center 0 0 5");
    assert!(
        matches!(handed.first(), Some(SketchGeometry::Line { .. })),
        "the hole is handed first: {handed:?}"
    );
}

/// A stadium round a circle r 4.2: lines y = 5 and y = -5 from x -1 to 1, closed by half
/// circles r 5 about (1, 0) and (-1, 0). Its box is 12 by 10 (120), the hole's 8.4 by 8.4
/// (70.56); from its ends alone 2 by 10 (20), and with either half circle's reach along x
/// taken to the wrong side, 7 by 10 (70).
fn stadium(id: &str, name: &str, plane: Value) -> Value {
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": -1, "y": 5, "construction": false},
            {"id": "pa000002", "x": 1, "y": 5, "construction": false},
            {"id": "pa000003", "x": 1, "y": -5, "construction": false},
            {"id": "pa000004", "x": -1, "y": -5, "construction": false},
            {"id": "pa000005", "x": 1, "y": 0, "construction": false},
            {"id": "pa000006", "x": -1, "y": 0, "construction": false},
            {"id": "pa000007", "x": 0, "y": 0, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
            {"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false},
        ]),
        json!([{"id": "ca000001", "center": "pa000007", "radius": 4.2, "construction": false}]),
    );
    s["arcs"] = json!([
        {"id": "aa000001", "center": "pa000005", "start": "pa000003", "end": "pa000002", "construction": false},
        {"id": "aa000002", "center": "pa000006", "start": "pa000001", "end": "pa000004", "construction": false},
    ]);
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

#[test]
fn a_stadium_round_a_hole_lofts_to_itself_as_a_prism_by_hand() {
    // An outer loop of arcs, handed to FreeCAD before its hole, and lofted to itself 10 up,
    // ruled: a prism of the stadium less the hole. Volume 10 (20 + 25 pi - 17.64 pi) =
    // 200 + 73.6 pi; area its caps 2 (20 + 7.36 pi), its sides 10 (4 + 10 pi), and the
    // hole's 10 (8.4 pi): 80 + 198.72 pi; its centre the section's, 5 up.
    let (cases, handed) = handed_first_section(
        "stadium",
        &stadium,
        "volume 431.2212193042087; area 704.2972921213637; box -6 -5 0 6 5 10; center 0 0 5",
    );
    assert!(
        matches!(handed.first(), Some(SketchGeometry::Line { .. })),
        "the hole is handed first: {handed:?}"
    );
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

/// The stadium turned a quarter turn round a circle r 4.2: lines x = 5 and x = -5 from y -1
/// to 1, closed by half circles r 5 about (0, 1) and (0, -1). Its box is 10 by 12 (120); with
/// either half circle's reach along y dropped or taken to the wrong side, 10 by 7 (70), under
/// the hole's 70.56.
fn upright_stadium(id: &str, name: &str, plane: Value) -> Value {
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": 5, "y": -1, "construction": false},
            {"id": "pa000002", "x": 5, "y": 1, "construction": false},
            {"id": "pa000003", "x": -5, "y": 1, "construction": false},
            {"id": "pa000004", "x": -5, "y": -1, "construction": false},
            {"id": "pa000005", "x": 0, "y": 1, "construction": false},
            {"id": "pa000006", "x": 0, "y": -1, "construction": false},
            {"id": "pa000007", "x": 0, "y": 0, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
            {"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false},
        ]),
        json!([{"id": "ca000001", "center": "pa000007", "radius": 4.2, "construction": false}]),
    );
    s["arcs"] = json!([
        {"id": "aa000001", "center": "pa000005", "start": "pa000002", "end": "pa000003", "construction": false},
        {"id": "aa000002", "center": "pa000006", "start": "pa000004", "end": "pa000001", "construction": false},
    ]);
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

#[test]
fn an_upright_stadium_reaches_freecad_before_its_hole() {
    let (_, handed) = handed_first_section(
        "upright_stadium",
        &upright_stadium,
        "volume 1; center 0 0 5",
    );
    assert!(
        matches!(handed.first(), Some(SketchGeometry::Line { .. })),
        "the hole is handed first: {handed:?}"
    );
}

/// A rectangle from (-5.5, 8.5) to (5.5, 10.5) round a segment: an arc r 10 about the origin
/// from 60 to 120 degrees, closed by its chord. The segment's box is 10 by 1.34 (13.4), the
/// rectangle's 22; with its circle's reach along x, 20 by 1.34 (26.8).
fn rectangle_round_segment(id: &str, name: &str, plane: Value) -> Value {
    let h = 75.0_f64.sqrt();
    let mut s = sketch(
        id,
        name,
        plane,
        json!([
            {"id": "pa000001", "x": -5.5, "y": 10.5, "construction": false},
            {"id": "pa000002", "x": 5.5, "y": 10.5, "construction": false},
            {"id": "pa000003", "x": 5.5, "y": 8.5, "construction": false},
            {"id": "pa000004", "x": -5.5, "y": 8.5, "construction": false},
            {"id": "pa000005", "x": 5, "y": h, "construction": false},
            {"id": "pa000006", "x": -5, "y": h, "construction": false},
            {"id": "pa000007", "x": 0, "y": 0, "construction": false},
        ]),
        json!([
            {"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false},
            {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false},
            {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false},
            {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false},
            {"id": "na000005", "from": "pa000006", "to": "pa000005", "construction": false},
        ]),
        json!([]),
    );
    s["arcs"] = json!([
        {"id": "aa000001", "center": "pa000007", "start": "pa000005", "end": "pa000006", "construction": false},
    ]);
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

#[test]
fn a_segment_hole_is_handed_after_its_rectangle() {
    let (_, handed) = handed_first_section(
        "segment",
        &rectangle_round_segment,
        "volume 1; center 0 0 9.5",
    );
    assert!(
        matches!(handed.first(), Some(SketchGeometry::Line { id, .. }) if id != "na000005"),
        "the hole is handed first: {handed:?}"
    );
}

/// A ring centred on the origin: circles of radius `first` and `second`, drawn in that order.
fn ring(id: &str, name: &str, plane: Value, first: f64, second: f64) -> Value {
    let mut s = sketch(
        id,
        name,
        plane,
        json!([{"id": "pa000001", "x": 0, "y": 0, "construction": false}]),
        json!([]),
        json!([
            {"id": "ca000001", "center": "pa000001", "radius": first, "construction": false},
            {"id": "ca000002", "center": "pa000001", "radius": second, "construction": false},
        ]),
    );
    if s["plane"].is_object() {
        s["note"] = json!(ON_DATUM);
    }
    s
}

#[test]
fn rings_drawn_inner_first_and_outer_first_loft_as_the_cones_by_hand() {
    // L9b: the cones' rings, the bottom drawn inner circle first and the top outer circle
    // first. FreeCAD 1.1.3 handed them as drawn pairs the bottom's inner with the top's outer
    // (3,974.11); outer first in both, it lofts the cones, 2,560 pi, as Silico does.
    let cases = loaded(vec![
        ring("s0000001", "bottom_inner_first", json!("xy"), 12.5, 20.0),
        datum("w0000001", "top_plane", 20.0),
        ring("s0000002", "top_outer_first", on("w0000001"), 7.5, 4.0),
        loft(
            "k0000001",
            "rings_drawn_apart",
            &["s0000001", "s0000002"],
            false,
            "volume 8042.47719318987; area 4056.276404758122; box -20 -20 0 20 20 20; center 0 0 7.350260416666666",
        ),
    ]);
    let found = differences(&cases);
    assert!(found.is_empty(), "{}", report(&found));
}

#[test]
fn a_point_section_off_the_origin_reaches_freecad_where_it_is() {
    // The apex at (3, 4) of the plane 15 up, held by a construction line: handed over where
    // it is, not swapped or at the origin. An oblique cone, 125 pi; ruled, its side the cone
    // through the circle and the apex.
    let mut apex = sketch(
        "s0000002",
        "cone_apex_off_axis",
        on("w0000001"),
        json!([
            {"id": "pa000001", "x": 3, "y": 4, "construction": false},
            {"id": "pa000002", "x": 8, "y": 4, "construction": true},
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
            "cone_to_off_axis_apex",
            &["s0000001", "s0000002"],
            true,
            // An oblique cone's centre is a quarter of the way from its base's centre to its
            // apex.
            "volume 392.6990816987241; box -5 -5 0 5 5 15; center 0.75 1 3.75",
        ),
    ]);
    let cone = case(&cases.cases, "cone_to_off_axis_apex");
    let handed = geometry(&cone, "s0000002");
    let points: Vec<[f64; 2]> = handed
        .iter()
        .filter_map(|g| match g {
            SketchGeometry::Point {
                at,
                construction: false,
                ..
            } => Some(*at),
            _ => None,
        })
        .collect();
    assert_eq!(
        points,
        [[3.0, 4.0]],
        "the apex reaches FreeCAD as {handed:?}"
    );
    // FreeCAD's cone is where the hand puts it, so the apex reached it where it is: 125 pi,
    // its centre a quarter of the way up to (3, 4). OCCT measures this oblique cone's centre
    // 2.8e-6 off in x on both sides (FreeCAD's and Silico's, 0.7500028), past the case's
    // tolerance, so the centre is held to 1e-5 here, and Silico's to FreeCAD's.
    let theirs = features::freecad(std::slice::from_ref(&cone)).unwrap();
    let Outcome::Built(measured) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let [x, y, z] = measured.center.unwrap();
    assert!(
        (measured.volume - 125.0 * std::f64::consts::PI).abs() < 1e-6
            && (x - 0.75).abs() < 1e-5
            && (y - 1.0).abs() < 1e-5
            && (z - 3.75).abs() < 1e-5,
        "{measured:?}"
    );
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let Ours::Built(built) = &ours[0] else {
        panic!("{:?}", ours[0]);
    };
    let how = compare(&cone, &Outcome::Built(built.clone()), &theirs[0]);
    assert!(how.is_empty(), "{how:?}");
}
