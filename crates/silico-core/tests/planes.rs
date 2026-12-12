//! Planes 1: construction planes in the document (docs/ports/construction-planes.md, sections
//! 7.1, 7.2, 7.4, and 7.5): each method read exactly and written back byte for byte, a sketch
//! on a plane and a mirror about one alike; the reader's and the gate's refusals, each with
//! its parameter and its words; the timeline's edits and suppression, a sketch, a plane, or a
//! mirror naming a plane a child of it; and the rebuild, which refuses a plane, naming it,
//! until planes are placed (Planes 2), and blocks what names it on it. The canonical text and
//! every message are written out by hand from the note and the format's rules
//! (docs/design/m2.1-document-format.md, D7).

use super::model::WAIT;
use super::sweeps;

use silico_core::ErrorCode;
use silico_core::command::outline;
use silico_core::document::{
    Angle, AxisToken, ElementName, FeaturePlane, Length, Operation, OriginOrName, OriginPlane,
    Plane, PlaneMethod, PlaneReference, Proportion, chain, read, suppression, write, write_feature,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::timeline::{Excepted, timeline};
use sweeps::*;

/// The top of the pad, as M3.6's S4 names it (the note's example).
const TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";
/// The pad's top edge over the outline's front line, `na000001`, from (0, 0) to (20, 0).
const FRONT: &str = "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)";

/// The note's three planes (section 7.1), as it writes them.
const LID: &str = r#"{
  "id": "w0000001",
  "type": "plane",
  "v": 1,
  "name": "Lid plane",
  "method": {"type": "offset", "from": "xy", "distance": 20},
  "reversed": false
}"#;

const RAMP: &str = r#"{
  "id": "w0000002",
  "type": "plane",
  "v": 1,
  "name": "Ramp plane",
  "method": {"type": "angle", "from": "p0000001.pad.Face(G s0000001.sketch.Face1)", "hinge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "angle": 30},
  "reversed": false
}"#;

const SECTION: &str = r#"{
  "id": "w0000003",
  "type": "plane",
  "v": 1,
  "name": "Section",
  "method": {"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": 0.25},
  "reversed": false
}"#;

/// A plane through three of the pad's top corners, reversed, its names a list a line each
/// (D7's `NAME_LISTS` don't hold it: it's on the method's one line, as it holds no object).
const CORNERS: &str = r#"{
  "id": "w0000004",
  "type": "plane",
  "v": 1,
  "name": "Corners",
  "method": {"type": "three_points", "points": ["p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000002)", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)"]},
  "reversed": true
}"#;

/// The 20 × 10 rectangle `s0000001` on xy and its pad `p0000001`, 10 high.
fn pad_of_rectangle() -> [String; 2] {
    [
        rectangles("s0000001", "xy", &[[0.0, 0.0, 20.0, 10.0]]),
        pad("p0000001", None, "s0000001", TEN),
    ]
}

/// A feature's text on one line, as `sweeps::document` takes it.
fn flat(feature: &str) -> String {
    feature.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

/// A plane `id` offset `distance` from `from`, on one line.
fn offset(id: &str, from: &str, distance: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": false}}"#
    )
}

/// A plane `id` of `method`'s object, on one line.
fn plane(id: &str, method: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": false}}"#
    )
}

/// A plane feature's sketch plane object, as the file writes it.
fn on_plane(feature: &str, x: &str, reversed: bool) -> String {
    format!(r#"{{"feature": "{feature}", "x": "{x}", "reversed": {reversed}}}"#)
}

/// A 4 × 2 rectangle sketch `id` on the plane object `plane`.
fn sketch_on(id: &str, plane: &str) -> String {
    rectangle(id, "xy", [1.0, 1.0], 4.0, 2.0)
        .replace(r#""plane": "xy""#, &format!(r#""plane": {plane}"#))
}

/// A mirror `id` of the solid `base` about `plane`.
fn mirror(id: &str, base: &str, plane: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "mirror", "v": 1, "name": "Mirror", "base": "{base}", "copies": {{"type": "solid"}}, "plane": "{plane}"}}"#
    )
}

/// `text` with `from` replaced by `to`, where `from` is written exactly once.
fn edited(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from} in {text}");
    text.replacen(from, to, 1)
}

fn strs(features: &[String]) -> Vec<&str> {
    features.iter().map(String::as_str).collect()
}

/// The pad, the note's planes after it, a sketch on the lid plane, a pad of that sketch, and
/// a mirror of the pad about the lid plane.
fn planed() -> Vec<String> {
    let [sketch, padded] = pad_of_rectangle();
    vec![
        sketch,
        padded,
        flat(LID),
        flat(RAMP),
        flat(SECTION),
        flat(CORNERS),
        sketch_on("s0000002", &on_plane("w0000001", "+x", false)),
        pad("p0000002", None, "s0000002", TEN),
        mirror("m0000001", "p0000001", "w0000001"),
    ]
}

/// The note's JSON code blocks in section 7.1, in order.
fn the_notes_planes() -> Vec<String> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/ports/construction-planes.md");
    let note = std::fs::read_to_string(&path).unwrap();
    let start = note.find("### 7.1 The document").unwrap();
    let end = start + note[start..].find("### 7.2").unwrap();
    note[start..end]
        .split("```json\n")
        .skip(1)
        .map(|block| block.split("\n```").next().unwrap().to_owned())
        .collect()
}

#[test]
fn the_three_planes_here_are_the_notes_as_it_writes_them() {
    assert_eq!(the_notes_planes(), [LID, RAMP, SECTION]);
}

#[test]
fn each_method_of_the_note_reads_as_its_values_and_writes_back_byte_for_byte() {
    let features = planed();
    let document = checked_document(&strs(&features));
    let planes = &document.document().features[2..6];
    let mm = |nm: i64| Length::from_nm(nm);
    let name = |text: &str| ElementName::new(text).unwrap();
    let expected = [
        (
            PlaneMethod::Offset {
                from: PlaneReference::Origin(OriginPlane::Xy),
                distance: mm(20_000_000),
            },
            false,
        ),
        (
            PlaneMethod::Angle {
                from: PlaneReference::Face(name(TOP)),
                hinge: OriginOrName::Name(name(FRONT)),
                angle: Angle::from_ndeg(30_000_000_000),
            },
            false,
        ),
        (
            PlaneMethod::NormalToEdge {
                edge: name(FRONT),
                at: Proportion::from_billionths(250_000_000),
            },
            false,
        ),
        (
            PlaneMethod::ThreePoints {
                points: ["pa000001", "pa000002", "pa000004"]
                    .map(|p| {
                        name(&format!(
                            "p0000001.pad.Vertex(G s0000001.sketch.Vertex.{p})"
                        ))
                    })
                    .to_vec(),
            },
            true,
        ),
    ];
    for ((feature, (method, reversed)), text) in planes
        .iter()
        .zip(expected)
        .zip([LID, RAMP, SECTION, CORNERS])
    {
        assert_eq!(
            feature.operation,
            Operation::Plane { method, reversed },
            "{text}"
        );
        assert_eq!(write_feature(feature).unwrap(), text);
    }
    // The whole document writes back as itself, read again.
    let written = write(document.document()).unwrap();
    assert_eq!(write(&read(written.as_bytes()).unwrap()).unwrap(), written);
    // A method's keys in another order read the same, and write back in the format's.
    let shuffled = edited(
        &flat(SECTION),
        r#"{"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": 0.25}"#,
        r#"{"at": 0.25, "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "type": "normal_to_edge"}"#,
    );
    let again = read(document_of(&[&shuffled]).as_bytes()).unwrap();
    assert_eq!(write_feature(&again.features[0]).unwrap(), SECTION);
}

/// A document of these features, each a JSON object's text.
fn document_of(features: &[&str]) -> String {
    sweeps::document(features)
}

#[test]
fn a_proportion_is_read_exactly_to_nine_decimals_and_written_as_a_plain_decimal() {
    // Exponents read exactly; nine decimals are the most; written back plain.
    for (given, billionths, written) in [
        ("0", 0, "0"),
        ("1", 1_000_000_000, "1"),
        ("0.5", 500_000_000, "0.5"),
        ("0.000000001", 1, "0.000000001"),
        ("0.999999999", 999_999_999, "0.999999999"),
        ("25e-2", 250_000_000, "0.25"),
        ("1E-9", 1, "0.000000001"),
    ] {
        let text = document_of(&[&plane(
            "w0000001",
            &format!(
                r#"{{"type": "normal_to_edge", "edge": "b0000001.box.Edge1", "at": {given}}}"#
            ),
        )]);
        let document = read(text.as_bytes()).unwrap();
        let Operation::Plane {
            method: PlaneMethod::NormalToEdge { at, .. },
            ..
        } = &document.features[0].operation
        else {
            panic!("{text}");
        };
        assert_eq!(at.billionths(), billionths, "{given}");
        assert!(
            write_feature(&document.features[0])
                .unwrap()
                .contains(&format!(r#""at": {written}}}"#)),
            "{given}"
        );
    }
    // A tenth decimal is refused by the reader, naming method.at.
    let text = document_of(&[&plane(
        "w0000001",
        r#"{"type": "normal_to_edge", "edge": "b0000001.box.Edge1", "at": 0.0000000001}"#,
    )]);
    let error = read(text.as_bytes()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.feature(), Some("w0000001"));
    assert_eq!(error.parameter(), Some("method.at"));
}

#[test]
fn a_sketch_on_a_plane_and_a_mirror_about_one_read_as_the_planes_id_and_write_back() {
    let features = planed();
    let document = checked_document(&strs(&features));
    let all = &document.document().features;
    let Operation::Sketch(sketch) = &all[6].operation else {
        panic!("{:?}", all[6]);
    };
    assert_eq!(
        sketch.plane,
        Plane::Feature(FeaturePlane {
            feature: id("w0000001"),
            x: AxisToken::PlusX,
            reversed: false,
        })
    );
    assert_eq!(
        sketch.plane.feature().map(|p| &p.feature),
        Some(&id("w0000001"))
    );
    assert!(sketch.plane.origin().is_none() && sketch.plane.face().is_none());
    let written = write_feature(&all[6]).unwrap();
    assert!(
        written.contains(
            "\n  \"plane\": {\"feature\": \"w0000001\", \"x\": \"+x\", \"reversed\": false},\n"
        ),
        "{written}"
    );
    let Operation::Mirror { plane, .. } = &all[8].operation else {
        panic!("{:?}", all[8]);
    };
    assert_eq!(plane, &PlaneReference::Feature(id("w0000001")));
    assert_eq!(
        write_feature(&all[8]).unwrap(),
        "{\n  \"id\": \"m0000001\",\n  \"type\": \"mirror\",\n  \"v\": 1,\n  \"name\": \"Mirror\",\n  \"base\": \"p0000001\",\n  \"copies\": {\"type\": \"solid\"},\n  \"plane\": \"w0000001\"\n}"
    );
    // Every token reads back as itself, and `true` is written too.
    for token in AxisToken::ALL {
        let text = document_of(&[
            &flat(LID),
            &sketch_on("s0000002", &on_plane("w0000001", token.word(), true)),
        ]);
        let document = read(text.as_bytes()).unwrap();
        assert!(
            write_feature(&document.features[1])
                .unwrap()
                .contains(&format!(
                    r#""plane": {{"feature": "w0000001", "x": "{}", "reversed": true}}"#,
                    token.word()
                )),
            "{token}"
        );
    }
}

#[test]
fn each_malformed_plane_is_refused_by_the_reader_naming_its_parameter() {
    let cases: [(&str, &str, &str); 11] = [
        (
            r#"{"from": "xy", "distance": 1}"#,
            "method.type",
            "method has no type",
        ),
        (
            r#"{"type": "parallel", "from": "xy", "distance": 1}"#,
            "method.type",
            "method.type \"parallel\"",
        ),
        (
            r#"{"type": "offset", "from": "xy"}"#,
            "method.distance",
            "method has no distance",
        ),
        (
            r#"{"type": "offset", "from": "xy", "distance": 1, "angle": 2}"#,
            "method.angle",
            "method has a key it can't have: \"angle\"",
        ),
        (
            r#"{"type": "offset", "from": "", "distance": 1}"#,
            "method.from",
            "method.from is empty",
        ),
        (
            r#"{"type": "offset", "from": 7, "distance": 1}"#,
            "method.from",
            "method.from is a number",
        ),
        (
            r#"{"type": "angle", "from": "xy", "hinge": "x", "angle": "30"}"#,
            "method.angle",
            "method.angle is a string",
        ),
        (
            r#"{"type": "three_points", "points": "b0000001.box.Vertex1"}"#,
            "method.points",
            "method.points is a string",
        ),
        (
            r#"{"type": "normal_to_edge", "edge": "b0000001.box.Edge1", "at": "0.5"}"#,
            "method.at",
            "method.at is a string",
        ),
        (
            r#"{"type": "normal_to_edge", "edge": "b0000001.box.Edge1"}"#,
            "method.at",
            "method has no at",
        ),
        (r#""offset""#, "method", "method is a string"),
    ];
    for (method, parameter, message) in cases {
        let text = document_of(&[&plane("w0000001", method)]);
        let error = read(text.as_bytes())
            .err()
            .unwrap_or_else(|| panic!("{method} read"));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{method}");
        assert_eq!(error.feature(), Some("w0000001"), "{method}");
        assert_eq!(error.parameter(), Some(parameter), "{method}: {error:?}");
        assert!(
            error.message().starts_with(message),
            "{method}: {}",
            error.message()
        );
    }
    // A plane's `reversed` is required, and a boolean.
    let without = edited(&flat(LID), r#", "reversed": false"#, "");
    let error = read(document_of(&[&without]).as_bytes()).unwrap_err();
    assert_eq!(error.parameter(), Some("reversed"));
    // A sketch's plane object on a plane feature needs its x: the reader never defaults it.
    let no_x = sketch_on("s0000002", r#"{"feature": "w0000001", "reversed": false}"#);
    let error = read(document_of(&[&flat(LID), &no_x]).as_bytes()).unwrap_err();
    assert_eq!(error.feature(), Some("s0000002"));
    assert_eq!(error.parameter(), Some("plane.x"));
    // A face and a feature both: read as a face plane, which has no `feature`.
    let both = sketch_on(
        "s0000002",
        r#"{"face": "b0000001.box.Face6", "feature": "w0000001", "x": "+x", "reversed": false}"#,
    );
    let error = read(document_of(&[&flat(LID), &both]).as_bytes()).unwrap_err();
    assert_eq!(error.parameter(), Some("plane.feature"));
    // A plane's ID written as the sketch's plane string is no sketch plane, and says how.
    let bare = rectangle("s0000002", "w0000001", [1.0, 1.0], 4.0, 2.0);
    let error = read(document_of(&[&flat(LID), &bare]).as_bytes()).unwrap_err();
    assert_eq!(error.parameter(), Some("plane"));
    assert!(
        error.suggestion().unwrap().ends_with(
            r#"or a plane feature's: {"feature": "<its ID>", "x": "+x", "reversed": false}"#
        ),
        "{error:?}"
    );
}

/// The one problem of `features`, refused as `assert_refused` checks.
#[track_caller]
fn refused_as(
    features: &[String],
    feature: &str,
    parameter: &str,
    message: &str,
    suggestion: &str,
) {
    let error = problem(&strs(features));
    assert_refused(&error, feature, parameter, message, suggestion);
}

#[test]
fn the_gate_refuses_a_plane_reference_that_isnt_a_plane_before_its_user() {
    let [sketch, padded] = pad_of_rectangle();
    let base = || vec![sketch.clone(), padded.clone()];
    // No feature by that ID.
    let mut features = base();
    features.push(offset("w0000001", "w0000009", "5"));
    refused_as(
        &features,
        "w0000001",
        "method.from",
        r#"method.from, "w0000009", isn't the ID of any feature"#,
        "use the ID of a plane before this feature, as the outline lists it",
    );
    // Itself.
    let mut features = base();
    features.push(offset("w0000001", "w0000001", "5"));
    refused_as(
        &features,
        "w0000001",
        "method.from",
        r#"method.from, "w0000001", is this feature: a feature can't use itself"#,
        "use the ID of a plane before this feature",
    );
    // A solid's feature: a whole solid makes no plane (FreeCAD's TestAllModesBoundaries).
    let mut features = base();
    features.push(offset("w0000001", "p0000001", "5"));
    refused_as(
        &features,
        "w0000001",
        "method.from",
        r#"method.from, "p0000001", is p0000001 ("Pad"), a pad, not a plane: only a plane feature is named by its ID here"#,
        "use the ID of a plane before this feature, or name a planar face of its solid by its stable name",
    );
    // A plane after it.
    let mut features = base();
    features.push(offset("w0000001", "w0000002", "5"));
    features.push(offset("w0000002", "xy", "5"));
    refused_as(
        &features,
        "w0000001",
        "method.from",
        r#"method.from, "w0000002", is w0000002 ("Plane"), a plane after this one: a feature may use only features before it"#,
        "move w0000002 before this plane, or use another plane",
    );
    // A sketch on a plane after it, and a mirror about a box: the same rules, their fields.
    let mut features = base();
    features.push(sketch_on("s0000002", &on_plane("w0000001", "+x", false)));
    features.push(offset("w0000001", "xy", "5"));
    refused_as(
        &features,
        "s0000002",
        "plane.feature",
        r#"plane.feature, "w0000001", is w0000001 ("Plane"), a plane after this one: a feature may use only features before it"#,
        "move w0000001 before this sketch, or use another plane",
    );
    let mut features = base();
    features.push(mirror("m0000001", "p0000001", "s0000001"));
    refused_as(
        &features,
        "m0000001",
        "plane",
        r#"plane, "s0000001", is s0000001 ("Sketch"), a sketch, not a plane: only a plane feature is named by its ID here"#,
        "use the ID of a plane before this feature, or name a planar face of its solid by its stable name",
    );
    // A plane on a plane on a face, to any depth, passes.
    let mut features = base();
    features.push(offset("w0000001", TOP, "5"));
    features.push(offset("w0000002", "w0000001", "-2.5"));
    features.push(offset("w0000003", "w0000002", "0"));
    checked(&strs(&features)).unwrap();
}

#[test]
fn the_gate_refuses_a_planes_values_out_of_their_ranges_and_takes_their_ends() {
    let [sketch, padded] = pad_of_rectangle();
    let with = |method: &str| vec![sketch.clone(), padded.clone(), plane("w0000001", method)];
    // A kilometre either way, and no further.
    for distance in ["1000000", "-1000000", "0"] {
        checked(&strs(&with(&format!(
            r#"{{"type": "offset", "from": "xy", "distance": {distance}}}"#
        ))))
        .unwrap();
    }
    for distance in ["1000000.000001", "-1000000.000001"] {
        refused_as(
            &with(&format!(
                r#"{{"type": "offset", "from": "xy", "distance": {distance}}}"#
            )),
            "w0000001",
            "method.distance",
            &format!(
                "plane w0000001's method.distance must be a length from -1000000 mm to 1000000 mm (a kilometre either way), got {distance}"
            ),
            "give the plane a distance within a kilometre of the plane it's built from",
        );
    }
    // Above -180° and below 180°: 180° is 0° reversed.
    for angle in ["179.999999999", "-179.999999999", "0"] {
        checked(&strs(&with(&format!(
            r#"{{"type": "angle", "from": "xy", "hinge": "x", "angle": {angle}}}"#
        ))))
        .unwrap();
    }
    for angle in ["180", "-180", "270"] {
        refused_as(
            &with(&format!(
                r#"{{"type": "angle", "from": "xy", "hinge": "x", "angle": {angle}}}"#
            )),
            "w0000001",
            "method.angle",
            &format!(
                "plane w0000001's method.angle must be an angle above -180° and below 180°, got {angle}°"
            ),
            "give an angle above -180° and below 180°: a plane at 180° is the one at 0° with reversed true",
        );
    }
    // An origin axis square to an origin plane: known without building.
    for (from, hinge, others) in [
        ("xy", "z", "x or y"),
        ("xz", "y", "x or z"),
        ("yz", "x", "y or z"),
    ] {
        refused_as(
            &with(&format!(
                r#"{{"type": "angle", "from": "{from}", "hinge": "{hinge}", "angle": 30}}"#
            )),
            "w0000001",
            "method.hinge",
            &format!(
                "plane w0000001's hinge {hinge} crosses its plane {from} at 90°: a hinge must lie in the plane it's measured from or run parallel to it"
            ),
            &format!(
                "give an axis in {from}, {others}, or name an edge; for a plane square to an edge, use normal_to_edge"
            ),
        );
    }
    // From 0 to 1 along the edge.
    for at in ["0", "1", "0.5"] {
        checked(&strs(&with(&format!(
            r#"{{"type": "normal_to_edge", "edge": "{FRONT}", "at": {at}}}"#
        ))))
        .unwrap();
    }
    for at in ["1.000000001", "-0.000000001"] {
        refused_as(
            &with(&format!(
                r#"{{"type": "normal_to_edge", "edge": "{FRONT}", "at": {at}}}"#
            )),
            "w0000001",
            "method.at",
            &format!(
                "plane w0000001's method.at must be a proportion of the edge's length from 0 to 1, got {at}"
            ),
            "give at from 0, the edge's start, to 1, its end",
        );
    }
    // Three points, each once.
    let vertex = |p: &str| format!("\"p0000001.pad.Vertex(G s0000001.sketch.Vertex.{p})\"");
    let points = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|p| vertex(p)).collect();
        format!(
            r#"{{"type": "three_points", "points": [{}]}}"#,
            names.join(", ")
        )
    };
    refused_as(
        &with(&points(&["pa000001", "pa000002"])),
        "w0000001",
        "method.points",
        "plane w0000001's method.points names 2 points: a plane is through three",
        "name three vertices, each once, by their stable names",
    );
    refused_as(
        &with(&points(&["pa000001", "pa000002", "pa000001"])),
        "w0000001",
        "method.points.2",
        "plane w0000001's method.points.2 names the point method.points.0 names: two of its three points are one, so no one plane passes through them",
        "name three different vertices",
    );
    // A plane has no fingerprint: it makes no solid.
    let fingerprinted = edited(
        &flat(LID),
        r#""reversed": false }"#,
        r#""reversed": false, "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
    );
    refused_as(
        &[fingerprinted],
        "w0000001",
        "fingerprint",
        "a plane has a fingerprint, but it makes no solid to measure",
        "remove the plane's fingerprint",
    );
}

#[test]
fn the_gate_refuses_a_planes_names_of_the_wrong_kind_and_any_name_of_a_planes_elements() {
    let [sketch, padded] = pad_of_rectangle();
    let with = |method: &str| vec![sketch.clone(), padded.clone(), plane("w0000001", method)];
    // An edge as `from`, a face as `hinge` and as `edge`, a face among `points`: each refused
    // by M2.8's kinds, naming its field; a point and a square-to edge each with its own
    // advice.
    for (method, parameter, advice) in [
        (
            format!(r#"{{"type": "offset", "from": "{FRONT}", "distance": 1}}"#),
            "method.from",
            None,
        ),
        (
            format!(r#"{{"type": "angle", "from": "xy", "hinge": "{TOP}", "angle": 30}}"#),
            "method.hinge",
            None,
        ),
        (
            format!(r#"{{"type": "normal_to_edge", "edge": "{TOP}", "at": 0.5}}"#),
            "method.edge",
            Some(
                "name a straight or circular edge as Silico names it (feature.type.Edge(...)), of a feature before this plane, as elements or query gives it",
            ),
        ),
        (
            format!(
                r#"{{"type": "three_points", "points": ["p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)", "{TOP}", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)"]}}"#
            ),
            "method.points.1",
            Some(
                "write the vertex's name as Silico names it (feature.type.Vertex(...)), of a feature before this plane, as elements or query gives it",
            ),
        ),
    ] {
        let error = problem(&strs(&with(&method)));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{method}");
        assert_eq!(error.feature(), Some("w0000001"), "{method}");
        assert_eq!(error.parameter(), Some(parameter), "{method}: {error:?}");
        if let Some(advice) = advice {
            assert_eq!(error.suggestion(), Some(advice), "{method}");
        }
    }
    // A plane naming an element of itself: no feature before it makes one, so the name is
    // refused as a name of nothing before it, not as a plane's element (that refusal is for
    // a plane before it).
    let own = with(
        r#"{"type": "three_points", "points": ["w0000001.plane.Vertex1", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000002)", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)"]}"#,
    );
    let error = problem(&strs(&own));
    assert_eq!(error.parameter(), Some("method.points.0"), "{error:?}");
    assert!(
        !error.message().contains("which has none"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.message(),
        r#"method.points.0, "w0000001.plane.Vertex1", isn't a vertex's name: no feature w0000001 before this one, at column 1"#
    );
    // An origin axis as `from`, an origin plane as `hinge`: each its kind's words.
    refused_as(
        &with(r#"{"type": "offset", "from": "z", "distance": 1}"#),
        "w0000001",
        "method.from",
        r#"method.from, "z", is an origin axis: a plane is built from xy, xz, yz, a plane's ID, or a planar face by its name"#,
        "give the plane square to it, xy, or name a planar face",
    );
    refused_as(
        &with(r#"{"type": "angle", "from": "xy", "hinge": "xz", "angle": 30}"#),
        "w0000001",
        "method.hinge",
        r#"method.hinge, "xz", is an origin plane: a hinge is x, y, or z, or a straight edge by its name"#,
        "give x, y, or z, an axis lying in the plane the angle is measured from, or name a straight edge",
    );
    // A name whose maker comes after the plane: a cycle.
    let late = vec![
        sketch.clone(),
        plane(
            "w0000001",
            &format!(r#"{{"type": "normal_to_edge", "edge": "{FRONT}", "at": 0.5}}"#),
        ),
        padded.clone(),
    ];
    let error = problem(&strs(&late));
    assert_eq!(error.parameter(), Some("method.edge"));
    assert!(
        error
            .message()
            .contains("no feature p0000001 before this one"),
        "{}",
        error.message()
    );
    // A plane has no elements: a name of one is refused, saying to use its ID.
    let mut features = with(r#"{"type": "offset", "from": "xy", "distance": 1}"#);
    features.push(offset("w0000002", "w0000001.plane.Face1", "1"));
    refused_as(
        &features,
        "w0000002",
        "method.from",
        r#"method.from, "w0000001.plane.Face1", names an element of w0000001, a plane, which has none: a plane is named by its ID"#,
        "write w0000001 alone to use the plane",
    );
    let mut features = with(r#"{"type": "offset", "from": "xy", "distance": 1}"#);
    features.push(r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "F", "base": "p0000001", "edges": ["w0000001.plane.Edge1"], "radius": 1}"#.to_owned());
    refused_as(
        &features,
        "f0000001",
        "edges.0",
        r#"edges.0, "w0000001.plane.Edge1", names an element of w0000001, a plane, which has none: a plane is named by its ID"#,
        "name an element of a solid; w0000001 is used by its ID alone",
    );
}

#[test]
fn removing_or_moving_a_plane_its_users_name_is_refused_naming_them() {
    let features = planed();
    let document = checked_document(&strs(&features));
    // The sketch on it is its first child, in timeline order.
    let e = chain::remove(&document, &id("w0000001")).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert_eq!(e.feature(), Some("w0000001"));
    assert_eq!(e.parameter(), Some("feature"));
    assert_eq!(
        e.suggestion(),
        Some("remove s0000002 first, or set its plane.feature to another plane")
    );
    assert!(
        e.message()
            .contains("s0000002 uses w0000001 as its plane.feature"),
        "{}",
        e.message()
    );
    // A plane built on a plane, and a mirror about one, alike.
    let stacked = checked_document(&[&flat(LID), &offset("w0000002", "w0000001", "5")]);
    let e = chain::remove(&stacked, &id("w0000001")).unwrap_err();
    assert_eq!(
        e.suggestion(),
        Some("remove w0000002 first, or set its method.from to another plane")
    );
    let [sketch, padded] = pad_of_rectangle();
    let mirrored = checked_document(&[
        &sketch,
        &padded,
        &flat(LID),
        &mirror("m0000001", "p0000001", "w0000001"),
    ]);
    let e = chain::remove(&mirrored, &id("w0000001")).unwrap_err();
    assert_eq!(
        e.suggestion(),
        Some("remove m0000001 first, or set its plane to another plane")
    );
    // The sketch moved before its plane: refused, as a cycle.
    let e = chain::move_feature(&document, &id("s0000002"), Some(&id("w0000001"))).unwrap_err();
    assert_eq!(e.feature(), Some("s0000002"));
    assert!(
        e.message().contains("which it uses as a plane"),
        "{}",
        e.message()
    );
    // The plane moved after its sketch: the same.
    let e = chain::move_feature(&document, &id("w0000001"), Some(&id("p0000002"))).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    // A plane with no users is removed.
    let alone = checked_document(&[&flat(LID)]);
    let removed = chain::remove(&alone, &id("w0000001")).unwrap();
    assert!(removed.document.features.is_empty());
}

#[test]
fn suppressing_a_plane_suppresses_what_names_it_and_unsuppressing_a_user_brings_it_back() {
    let features = planed();
    let document = checked_document(&strs(&features));
    let suppressed = suppression::suppress(&document, &id("w0000001")).unwrap();
    assert_eq!(
        suppressed.suppressed,
        [
            id("w0000001"),
            id("s0000002"),
            id("p0000002"),
            id("m0000001")
        ]
    );
    // The plane alone suppressed: the sketch is a dependent left on.
    let mut flagged = features.clone();
    flagged[2] = edited(
        &flagged[2],
        r#""name": "Lid plane", "#,
        r#""name": "Lid plane", "suppressed": true, "#,
    );
    let invalid = checked(&strs(&flagged)).unwrap_err();
    let e = &invalid.errors()[0];
    assert_eq!(e.feature(), Some("s0000002"));
    assert_eq!(e.parameter(), Some("plane.feature"));
    assert_eq!(
        e.message(),
        "s0000002 isn't suppressed, but its plane.feature w0000001 is suppressed: a feature that depends on a suppressed one is suppressed with it"
    );
    // Unsuppressing the sketch unsuppresses its plane.
    let both = checked_document(&[
        &edited(
            &flat(LID),
            r#""name": "Lid plane", "#,
            r#""name": "Lid plane", "suppressed": true, "#,
        ),
        &edited(
            &sketch_on("s0000002", &on_plane("w0000001", "+x", false)),
            r#""name": "Sketch", "#,
            r#""name": "Sketch", "suppressed": true, "#,
        ),
    ]);
    let back = suppression::unsuppress(&both, &id("s0000002")).unwrap();
    assert_eq!(back.unsuppressed, [id("w0000001"), id("s0000002")]);
}

#[test]
fn the_timeline_gives_each_user_of_a_plane_the_plane_as_its_input() {
    let features = planed();
    let document = checked_document(&strs(&features));
    let drawn = timeline(document.document(), None, &Excepted::default());
    let inputs: Vec<Vec<String>> = drawn
        .features
        .iter()
        .map(|e| e.inputs.iter().map(|i| i.to_string()).collect())
        .collect();
    let ids = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(
        inputs,
        [
            ids(&[]),
            ids(&["s0000001"]),
            // An origin plane names no feature; a face's and an edge's names their maker.
            ids(&[]),
            ids(&["p0000001"]),
            ids(&["p0000001"]),
            ids(&["p0000001"]),
            ids(&["w0000001"]),
            ids(&["s0000002"]),
            ids(&["p0000001", "w0000001"]),
        ]
    );
    // An edit of the plane reaches the sketch on it, its pad, and the mirror.
    let reached = silico_core::document::with_users(document.document(), &[id("w0000001")].into());
    assert_eq!(
        reached,
        [
            id("w0000001"),
            id("s0000002"),
            id("p0000002"),
            id("m0000001")
        ]
        .into()
    );
}

#[test]
fn the_outline_says_each_planes_method_and_values_and_its_names_a_line_each() {
    let features = planed();
    let document = read(document_of(&strs(&features)).as_bytes()).unwrap();
    let text = outline(&document);
    for line in [
        r#"w0000001 "Lid plane" plane method offset, method.from xy, method.distance 20, reversed false"#,
        r#"w0000002 "Ramp plane" plane method angle, method.angle 30, reversed false"#,
        r#"  method.from "p0000001.pad.Face(G s0000001.sketch.Face1)""#,
        r#"  method.hinge "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)""#,
        r#"w0000003 "Section" plane method normal_to_edge, method.at 0.25, reversed false"#,
        r#"  method.edge "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)""#,
        r#"w0000004 "Corners" plane method three_points, reversed true"#,
        r#"  method.points.2 "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)""#,
        r#"s0000002 "Sketch" sketch plane.feature w0000001, plane.x +x, plane.reversed false"#,
        r#"m0000001 "Mirror" mirror base p0000001, copies solid, plane w0000001"#,
    ] {
        assert!(text.lines().any(|l| l == line), "no {line:?} in\n{text}");
    }
    // An origin hinge is among the values; a face's name as `from` is a line of its own.
    let hinged = plane(
        "w0000005",
        r#"{"type": "angle", "from": "xz", "hinge": "x", "angle": -45}"#,
    );
    let on_top = offset("w0000006", TOP, "-2.5");
    let document = read(document_of(&[&hinged, &on_top]).as_bytes()).unwrap();
    assert_eq!(
        outline(&document).lines().collect::<Vec<_>>(),
        [
            r#"w0000005 "Plane" plane method angle, method.from xz, method.hinge x, method.angle -45, reversed false"#,
            r#"w0000006 "Plane" plane method offset, method.distance -2.5, reversed false"#,
            r#"  method.from "p0000001.pad.Face(G s0000001.sketch.Face1)""#,
            "bodies none",
        ]
    );
}

fn published(engine: &Recompute<FakeKernel>, features: &[&str]) -> std::sync::Arc<Model> {
    match engine.start(checked_document(features)).wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish"),
    }
}

#[test]
fn a_planes_rebuild_is_refused_naming_it_and_what_names_it_is_blocked_on_it() {
    let engine = Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new());
    let mut features = planed();
    // A box on its own, which builds whatever the planes do.
    features.push(box_at("b0000001", [50.0, 0.0, 0.0], 1.0, 1.0, 1.0));
    let model = published(&engine, &strs(&features));
    let blocked_on = |feature: &str| match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Blocked { on }) => Some(on.to_string()),
        _ => None,
    };
    for plane in ["w0000001", "w0000002", "w0000003", "w0000004"] {
        let Some(FeatureOutcome::Failed(error)) = model.outcome(&id(plane)) else {
            panic!("{plane}: {:?}", model.outcome(&id(plane)));
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.feature(), Some(plane));
        assert_eq!(error.parameter(), Some("method"));
        assert_eq!(
            error.message(),
            format!(
                "plane {plane} isn't placed: this version of Silico reads and checks construction planes but doesn't place them yet"
            )
        );
        assert_eq!(
            error.suggestion(),
            Some(
                "sketch on an origin plane or a planar face, or mirror about one, until planes are placed"
            )
        );
    }
    for user in ["s0000002", "p0000002", "m0000001"] {
        assert_eq!(blocked_on(user).as_deref(), Some("w0000001"), "{user}");
    }
    for built in ["p0000001", "b0000001"] {
        assert!(
            matches!(
                model.outcome(&id(built)),
                Some(FeatureOutcome::Built { .. })
            ),
            "{built}: {:?}",
            model.outcome(&id(built))
        );
    }
    assert!(matches!(
        model.outcome(&id("s0000001")),
        Some(FeatureOutcome::Sketch(_))
    ));
    // The pad's solid is a body still: the mirror that would consume it never built.
    let drawn = timeline(
        checked_document(&strs(&features)).document(),
        Some(&model),
        &Excepted::default(),
    );
    assert_eq!(drawn.features.len(), features.len());
    assert_eq!(drawn.bodies, [id("p0000001"), id("b0000001")]);
}

#[test]
fn the_schemas_plane_descriptions_keep_their_old_words_and_name_a_plane_feature() {
    // A protected description may gain sentences, its old text a byte-for-byte prefix
    // (Fable's ruling for the maintainer, 2026-12-12).
    let schema: serde_json::Value =
        serde_json::from_str(&silico_core::document::schema().unwrap()).unwrap();
    let described = |name: &str| {
        schema["$defs"][name]["description"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let plane = described("Plane");
    assert_eq!(
        plane,
        "The plane a sketch is drawn on: one of the origin's, by its word (D6), or a planar face\nof the model, by its name, with the axis the sketch's x follows and whether it's flipped\n(docs/ports/attacher.md, F1 and F2; M5.9). Or a plane feature, by its ID, with the same\naxis and flip (docs/ports/construction-planes.md, section 7.2)."
    );
    assert!(plane.starts_with("The plane a sketch is drawn on: one of the origin's, by its word (D6), or a planar face\nof the model, by its name, with the axis the sketch's x follows and whether it's flipped\n(docs/ports/attacher.md, F1 and F2; M5.9)."));
    assert_eq!(
        described("MirrorPlane"),
        "A mirror's plane: xy, xz, or yz, the origin's planes, or a planar face of the base's solid by its stable name. Or a plane feature by its ID, of a plane before the mirror."
    );
}
