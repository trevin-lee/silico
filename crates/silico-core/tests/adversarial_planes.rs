//! Hostile inputs for construction planes in the document (break-it, PR #663, Planes 1;
//! docs/ports/construction-planes.md, sections 7.1, 7.2, 7.4, and 7.5): a proportion's text
//! at its edges (exponents, `-0`, ten decimals, `i64`'s ends, huge exponents); distances and
//! angles a resolution step either side of their bounds; plane references that are almost
//! IDs (eight characters with a capital, a letter the ID alphabet hasn't, a space, a dot, a
//! wide letter) as a plane's `from`, a mirror's `plane`, and a sketch's `plane.feature`; a
//! name one of whose sources is a plane's element; `three_points` with every count and
//! repeat, and with a hundred thousand names; several faults in one plane; chains of planes
//! two thousand deep and fans two thousand wide through the gate, suppression, removal,
//! moves, the timeline, and the rebuild, twice; a mirror about a plane whose base is
//! suppressed and a fuse after it; a hole drilled from a sketch on a plane; `set_field`,
//! `add_feature`, `move_feature`, `remove_feature`, `suppress_feature`, `timeline`,
//! `outline`, `sketch`, and `pattern` through a session on documents with planes; every form
//! against the document's JSON Schema; and `silico fmt`'s path written twice.
//!
//! Expected values: billionths, nanometres, and nanodegrees worked by hand from the text;
//! the note's rules (section 7.5's table, 7.4's "what uses a refused plane is blocked on
//! it"); suppression's rules as `document::suppression`'s module doc states them; and the
//! commands' contracts (an `internal` error is a bug's, never a document's).
//!
//! Since Planes 2 places planes in the rebuild, what these tests said was blocked on a plane
//! Planes 1 refused is built on it, with its frame, plane, and fingerprint worked by hand;
//! and each "blocked on a plane" case is kept with a plane that's refused in the rebuild
//! itself, 2 km from the origin, past a sketch plane's reach (`planed_out_of_reach`).

use super::commands::{engine, format_bytes};
use super::holes;
use super::model::{WAIT, promptly};
use super::sweeps::{
    TEN, box_at, checked, checked_document, document, id, pad, problem, rectangle, rectangles,
};
use super::within::{spending, within};

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use silico_core::ErrorCode;
use silico_core::cache::Cache;
use silico_core::command::{Call, Sessions, outline};
use silico_core::document::{
    Operation, PlaneMethod, chain, read, schema, suppression, validate, with_users, write,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::sketch::SketchSolver;
use silico_core::timeline::{Excepted, timeline};

/// The top of the pad, as M3.6's S4 names it (the note's example).
const TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";
/// The pad's top edge over the outline's front line.
const FRONT: &str = "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)";

/// The note's planes (section 7.1), one a line.
const LID: &str = r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "Lid plane", "method": {"type": "offset", "from": "xy", "distance": 20}, "reversed": false}"#;
const RAMP: &str = r#"{"id": "w0000002", "type": "plane", "v": 1, "name": "Ramp plane", "method": {"type": "angle", "from": "p0000001.pad.Face(G s0000001.sketch.Face1)", "hinge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "angle": 30}, "reversed": false}"#;
const SECTION: &str = r#"{"id": "w0000003", "type": "plane", "v": 1, "name": "Section", "method": {"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": 0.25}, "reversed": false}"#;
const CORNERS: &str = r#"{"id": "w0000004", "type": "plane", "v": 1, "name": "Corners", "method": {"type": "three_points", "points": ["p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000002)", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)"]}, "reversed": true}"#;

/// The 20 × 10 rectangle `s0000001` on xy and its pad `p0000001`, 10 high.
fn pad_of_rectangle() -> [String; 2] {
    [
        rectangles("s0000001", "xy", &[[0.0, 0.0, 20.0, 10.0]]),
        pad("p0000001", None, "s0000001", TEN),
    ]
}

/// A plane `id` offset `distance` from `from`.
fn offset(id: &str, from: &str, distance: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": false}}"#
    )
}

/// A plane `id` of `method`'s object.
fn plane(id: &str, method: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": false}}"#
    )
}

/// A plane feature's sketch plane object.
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

fn strs(features: &[String]) -> Vec<&str> {
    features.iter().map(String::as_str).collect()
}

/// The pad, the note's planes after it, a sketch on the lid plane, its pad, and a mirror of
/// the first pad about the lid plane.
fn planed() -> Vec<String> {
    let [sketch, padded] = pad_of_rectangle();
    vec![
        sketch,
        padded,
        LID.to_owned(),
        RAMP.to_owned(),
        SECTION.to_owned(),
        CORNERS.to_owned(),
        sketch_on("s0000002", &on_plane("w0000001", "+x", false)),
        pad("p0000002", None, "s0000002", TEN),
        mirror("m0000001", "p0000001", "w0000001"),
    ]
}

/// [`planed`] with the lid plane 2 km above xy, offset 1 km from a plane `w0000006` 1 km
/// above it: past a sketch plane's reach (√3 km, `MAX_FRAME_ORIGIN`), so the lid is refused
/// and what uses it, the sketch on it, its pad, and the mirror, is blocked on it.
fn planed_out_of_reach() -> Vec<String> {
    let mut features = planed();
    let lid = features.iter().position(|f| f == LID).unwrap();
    features[lid] = LID.replace(
        r#""from": "xy", "distance": 20"#,
        r#""from": "w0000006", "distance": 1000000"#,
    );
    features.insert(lid, offset("w0000006", "xy", "1000000"));
    features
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

/// The reader's refusal of `features`' document.
#[track_caller]
fn read_refused(features: &[String]) -> silico_core::Error {
    read(document(&strs(features)).as_bytes())
        .err()
        .unwrap_or_else(|| panic!("read: {features:?}"))
}

/// Every error object in `value`, at any depth, whose code is `internal`: a bug's, never a
/// document's.
fn internal_codes(value: &Value) -> Vec<Value> {
    let mut found = Vec::new();
    let mut stack = vec![value];
    while let Some(v) = stack.pop() {
        match v {
            Value::Object(map) => {
                if map.get("code") == Some(&json!("internal")) {
                    found.push(v.clone());
                }
                stack.extend(map.values());
            }
            Value::Array(items) => stack.extend(items),
            _ => {}
        }
    }
    found
}

// ---------------------------------------------------------------------------------------
// Numbers.

#[test]
fn proportion_text_at_its_edges_is_read_exactly_or_refused_naming_method_at() {
    let at = |text: &str| {
        plane(
            "w0000001",
            &format!(r#"{{"type": "normal_to_edge", "edge": "b0000001.box.Edge1", "at": {text}}}"#),
        )
    };
    // Read, each its billionths by hand: an exponent is exact, zeros past the ninth decimal
    // say nothing, and a zero's exponent is still zero, however large.
    for (text, billionths) in [
        ("1e9", 1_000_000_000_000_000_000_i64),
        ("9223372036.854775807", i64::MAX),
        ("10e-10", 1),
        ("1.0000000000", 1_000_000_000),
        ("0E+0", 0),
        ("0e999999999999999999999", 0),
        ("2.5E-1", 250_000_000),
        ("-9223372036.854775807", -i64::MAX),
    ] {
        let document =
            read(document(&[&at(text)]).as_bytes()).unwrap_or_else(|e| panic!("{text}: {e:?}"));
        let Operation::Plane {
            method: PlaneMethod::NormalToEdge { at, .. },
            ..
        } = &document.features[0].operation
        else {
            panic!("{text}");
        };
        assert_eq!(at.billionths(), billionths, "{text}");
    }
    // Refused by the reader, naming method.at: a negative zero (any spelling), past i64
    // either way (i64::MIN too, which no file may write), a tenth decimal that isn't 0, and
    // an exponent past any number.
    for text in [
        "-0",
        "-0.0",
        "-0e5",
        "1e10",
        "9223372036.854775808",
        "-9223372036.854775808",
        "1e-10",
        "0.0000000005",
        "1e999999999999999999999",
        "-1e999999999999999999999",
    ] {
        let error = read_refused(&[at(text)]);
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}");
        assert_eq!(error.feature(), Some("w0000001"), "{text}");
        assert_eq!(error.parameter(), Some("method.at"), "{text}: {error:?}");
    }
    // The gate takes 0 and 1 and refuses the reader's largest, in the file's own words.
    let [sketch, padded] = pad_of_rectangle();
    let on_front = |text: &str| {
        vec![
            sketch.clone(),
            padded.clone(),
            plane(
                "w0000001",
                &format!(r#"{{"type": "normal_to_edge", "edge": "{FRONT}", "at": {text}}}"#),
            ),
        ]
    };
    for text in ["0e5", "1.000000000", "1e0", "100e-2"] {
        checked(&strs(&on_front(text))).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    }
    for (text, written) in [
        ("1e9", "1000000000"),
        ("9223372036.854775807", "9223372036.854775807"),
        ("-1e-9", "-0.000000001"),
    ] {
        let error = problem(&strs(&on_front(text)));
        assert_eq!(error.parameter(), Some("method.at"), "{text}");
        assert_eq!(
            error.message(),
            format!(
                "plane w0000001's method.at must be a proportion of the edge's length from 0 to 1, got {written}"
            )
        );
    }
}

#[test]
fn distances_and_angles_a_resolution_step_inside_and_outside_their_bounds() {
    let [sketch, padded] = pad_of_rectangle();
    let with = |method: String| vec![sketch.clone(), padded.clone(), plane("w0000001", &method)];
    let distance = |text: &str| {
        with(format!(
            r#"{{"type": "offset", "from": "xy", "distance": {text}}}"#
        ))
    };
    let angle = |text: &str| {
        with(format!(
            r#"{{"type": "angle", "from": "xy", "hinge": "x", "angle": {text}}}"#
        ))
    };
    // A kilometre either way, spelled every way the reader takes.
    for text in [
        "999999.999999",
        "1e6",
        "-1e6",
        "1000000.0000000",
        "-1000000.000000",
        "1E+6",
        "0.000001",
        "-0.000001",
    ] {
        checked(&strs(&distance(text))).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    }
    // One nanometre past: the gate's, in its words (1000000.000001 is how it writes it).
    for (text, written) in [
        ("1000000.000001", "1000000.000001"),
        ("1.000000000001e6", "1000000.000001"),
        ("-1000000.000001", "-1000000.000001"),
        ("1e12", "1000000000000"),
    ] {
        let error = problem(&strs(&distance(text)));
        assert_eq!(error.parameter(), Some("method.distance"), "{text}");
        assert_eq!(
            error.message(),
            format!(
                "plane w0000001's method.distance must be a length from -1000000 mm to 1000000 mm (a kilometre either way), got {written}"
            )
        );
    }
    // Above -180° and below 180°, one nanodegree in; 180° however written is refused.
    for text in [
        "1.79999999999e2",
        "-1.79999999999e2",
        "-179.9999999990",
        "0e0",
        "0.000000001",
    ] {
        checked(&strs(&angle(text))).unwrap_or_else(|e| panic!("{text}: {e:?}"));
    }
    for (text, written) in [
        ("1.8e2", "180"),
        ("180.0000000000", "180"),
        ("-180.000000000", "-180"),
        ("1e9", "1000000000"),
    ] {
        let error = problem(&strs(&angle(text)));
        assert_eq!(error.parameter(), Some("method.angle"), "{text}");
        assert_eq!(
            error.message(),
            format!(
                "plane w0000001's method.angle must be an angle above -180° and below 180°, got {written}°"
            )
        );
    }
    // A negative zero is the reader's, naming its field.
    for (features, parameter) in [
        (distance("-0"), "method.distance"),
        (angle("-0"), "method.angle"),
        (distance("1e-7"), "method.distance"),
        (angle("1e-10"), "method.angle"),
    ] {
        let error = read_refused(&features);
        assert_eq!(error.parameter(), Some(parameter), "{error:?}");
        assert_eq!(error.feature(), Some("w0000001"));
    }
}

#[test]
fn several_faults_in_one_plane_are_each_refused_in_one_round() {
    // The gate promises every problem: an angle of 180° about an axis square to its plane is
    // two, and a distance past the reach with a fingerprint is two.
    let [sketch, padded] = pad_of_rectangle();
    let both = plane(
        "w0000001",
        r#"{"type": "angle", "from": "xy", "hinge": "z", "angle": 180}"#,
    );
    let invalid = checked(&[sketch.as_str(), padded.as_str(), both.as_str()]).unwrap_err();
    let parameters: Vec<_> = invalid
        .errors()
        .iter()
        .map(|e| e.parameter().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(parameters, ["method.angle", "method.hinge"]);
    let far = offset("w0000001", "xy", "-1000000.000001").replace(
        r#""reversed": false}"#,
        r#""reversed": false, "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
    );
    let invalid = checked(&[far.as_str()]).unwrap_err();
    let parameters: Vec<_> = invalid
        .errors()
        .iter()
        .map(|e| e.parameter().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(parameters, ["method.distance", "fingerprint"]);
}

// ---------------------------------------------------------------------------------------
// References.

/// Texts that look like a plane's ID and aren't one: a capital, letters the ID alphabet
/// hasn't (i, l, o, u), seven and nine characters, spaces, a dot after, a wide letter, an
/// invisible character, an origin word in capitals or with a space.
const ALMOST_IDS: [&str; 16] = [
    "W0000001",
    "w000000i",
    "w000000l",
    "w000000o",
    "w000000u",
    "w00000 1",
    "w0000001 ",
    " w0000001",
    "w000001",
    "w00000001",
    "w0000001.",
    "\u{ff57}0000001",
    "w0000001\u{200b}",
    "XY",
    "Xy",
    "xy ",
];

#[test]
fn almost_ids_as_a_planes_from_or_a_mirrors_plane_are_refused_by_the_gate_naming_the_field() {
    let [sketch, padded] = pad_of_rectangle();
    for text in ALMOST_IDS {
        let escaped = serde_json::to_string(text).unwrap();
        let escaped = &escaped[1..escaped.len() - 1];
        // As a plane's from, after a plane w0000001 it might have meant.
        let features = vec![
            sketch.clone(),
            padded.clone(),
            LID.to_owned(),
            offset("w0000002", escaped, "1"),
        ];
        let invalid = validate(&read(document(&strs(&features)).as_bytes()).unwrap())
            .err()
            .unwrap_or_else(|| panic!("{text:?} as method.from was taken"));
        assert!(
            invalid
                .errors()
                .iter()
                .any(|e| e.code() == ErrorCode::InvalidInput
                    && e.feature() == Some("w0000002")
                    && e.parameter() == Some("method.from")),
            "{text:?}: {:?}",
            invalid.errors()
        );
        // As a mirror's plane.
        let features = vec![
            sketch.clone(),
            padded.clone(),
            LID.to_owned(),
            mirror("m0000001", "p0000001", escaped),
        ];
        let invalid = validate(&read(document(&strs(&features)).as_bytes()).unwrap())
            .err()
            .unwrap_or_else(|| panic!("{text:?} as a mirror's plane was taken"));
        assert!(
            invalid
                .errors()
                .iter()
                .any(|e| e.code() == ErrorCode::InvalidInput
                    && e.feature() == Some("m0000001")
                    && e.parameter() == Some("plane")),
            "{text:?}: {:?}",
            invalid.errors()
        );
        // As a sketch's plane.feature: the reader's, since it's an ID or nothing.
        let error = read_refused(&[
            LID.to_owned(),
            sketch_on("s0000002", &on_plane(escaped, "+x", false)),
        ]);
        assert_eq!(error.feature(), Some("s0000002"), "{text:?}");
        assert_eq!(
            error.parameter(),
            Some("plane.feature"),
            "{text:?}: {error:?}"
        );
    }
}

#[test]
fn a_planes_id_spelled_with_the_origin_words_letters_is_an_id_not_an_origin_plane() {
    // x, y, and z are in the ID alphabet: `xyxyxyxy` is an ID, eight characters with no dot.
    let features = vec![
        LID.replace("w0000001", "xyxyxyxy"),
        offset("yzyzyzyz", "xyxyxyxy", "5"),
        sketch_on("s0000002", &on_plane("yzyzyzyz", "-z", true)),
    ];
    let document = checked_document(&strs(&features));
    let Operation::Plane {
        method: PlaneMethod::Offset { from, .. },
        ..
    } = &document.document().features[1].operation
    else {
        panic!();
    };
    assert_eq!(from.feature(), Some(&id("xyxyxyxy")));
    assert_eq!(from.origin(), None);
    // And each is its user's parent.
    let suppressed = suppression::suppress(&document, &id("xyxyxyxy")).unwrap();
    assert_eq!(
        suppressed.suppressed,
        [id("xyxyxyxy"), id("yzyzyzyz"), id("s0000002")]
    );
}

#[test]
fn a_name_whose_source_is_a_planes_element_is_refused_as_naming_a_plane_not_as_a_missing_feature() {
    // A plane makes no elements (section 7.6), and the gate words a name that begins with a
    // plane's ID so ("names an element of w0000001, a plane, which has none"). A name whose
    // *source* is a plane's (`Maker::of` gives none for a plane, so `Name::parse` finds no
    // maker) is worded so too, never as "no feature w0000001 before this one", which would
    // send an agent looking for a feature that's there.
    let [sketch, padded] = pad_of_rectangle();
    let features = vec![
        sketch,
        padded,
        LID.to_owned(),
        r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "F", "base": "p0000001", "edges": ["p0000001.pad.Edge(G w0000001.plane.Edge1)"], "radius": 1}"#.to_owned(),
    ];
    let error = problem(&strs(&features));
    assert_eq!(error.feature(), Some("f0000001"));
    assert_eq!(error.parameter(), Some("edges.0"));
    assert!(
        !error
            .message()
            .contains("no feature w0000001 before this one"),
        "says w0000001 isn't there: {}",
        error.message()
    );
    assert!(
        error.message().contains("a plane"),
        "doesn't say w0000001 is a plane: {}",
        error.message()
    );
}

// ---------------------------------------------------------------------------------------
// Three points.

#[test]
fn three_points_with_every_count_and_repeat_is_refused_once_for_each_fault() {
    let [sketch, padded] = pad_of_rectangle();
    let vertex = |p: &str| format!("\"p0000001.pad.Vertex(G s0000001.sketch.Vertex.{p})\"");
    let with = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|p| vertex(p)).collect();
        vec![
            sketch.clone(),
            padded.clone(),
            plane(
                "w0000001",
                &format!(
                    r#"{{"type": "three_points", "points": [{}]}}"#,
                    names.join(", ")
                ),
            ),
        ]
    };
    let parameters = |features: Vec<String>| -> Vec<(String, String)> {
        checked(&strs(&features))
            .unwrap_err()
            .errors()
            .iter()
            .map(|e| {
                (
                    e.parameter().unwrap_or_default().to_owned(),
                    e.message().to_owned(),
                )
            })
            .collect()
    };
    let count = |n: usize| {
        (
            "method.points".to_owned(),
            format!("plane w0000001's method.points names {n} points: a plane is through three"),
        )
    };
    let repeat = |i: usize, j: usize| {
        (
            format!("method.points.{i}"),
            format!(
                "plane w0000001's method.points.{i} names the point method.points.{j} names: two of its three points are one, so no one plane passes through them"
            ),
        )
    };
    assert_eq!(parameters(with(&[])), [count(0)]);
    assert_eq!(
        parameters(with(&["pa000001", "pa000002", "pa000003", "pa000004"])),
        [count(4)]
    );
    // All three one point: each later one repeats the first.
    assert_eq!(
        parameters(with(&["pa000001", "pa000001", "pa000001"])),
        [repeat(1, 0), repeat(2, 0)]
    );
    // Four, two of them twice: the count, then each repeat at its first place.
    assert_eq!(
        parameters(with(&["pa000001", "pa000002", "pa000001", "pa000002"])),
        [count(4), repeat(2, 0), repeat(3, 1)]
    );
    // Three valid, distinct: taken.
    checked(&strs(&with(&["pa000001", "pa000002", "pa000004"]))).unwrap();
}

#[test]
fn three_points_naming_one_point_says_one_point() {
    // One point is "1 point", not "1 points".
    let [sketch, padded] = pad_of_rectangle();
    let features = vec![
        sketch,
        padded,
        plane(
            "w0000001",
            r#"{"type": "three_points", "points": ["p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)"]}"#,
        ),
    ];
    let error = problem(&strs(&features));
    assert_eq!(
        error.message(),
        "plane w0000001's method.points names 1 point: a plane is through three"
    );
}

/// The CPU time the gate takes on `text`'s document, its thread's alone (so a loaded
/// machine doesn't change it), failing if it hasn't finished within `hang` of wall time.
fn gate_spends(text: String, hang: Duration) -> Duration {
    let document = read(text.as_bytes()).unwrap();
    spending(hang, move || {
        let _ = validate(&document);
    })
    .1
}

#[test]
fn a_three_points_plane_naming_a_hundred_thousand_points_is_gated_as_a_fillet_naming_as_many_edges_promptly()
 {
    // `values_refused` must check the points for repeats once each, by a map, as a fillet's
    // edges are, not each among those before it (n²/2 comparisons: 5e9 for a hundred
    // thousand distinct names, 2.6 MB, well inside the 16 MB a document may be; catalog:
    // "Lists only the document's size bounds, checked for repeats by `list[..i].contains(x)`").
    // Each name costs the gate the same parse either way; only the repeat check differs.
    const N: usize = 100_000;
    let names = |kind: &str| -> String {
        (1..=N)
            .map(|i| format!("\"b0000001.box.{kind}{i}\""))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let block = box_at("b0000001", [0.0, 0.0, 0.0], 10.0, 10.0, 10.0);
    let fillet = format!(
        r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "F", "base": "b0000001", "edges": [{}], "radius": 1}}"#,
        names("Edge")
    );
    let points = plane(
        "w0000001",
        &format!(
            r#"{{"type": "three_points", "points": [{}]}}"#,
            names("Vertex")
        ),
    );
    let fillet_took = gate_spends(document(&[block.as_str(), fillet.as_str()]), WAIT);
    let limit = fillet_took * 5 + Duration::from_secs(2);
    let plane_took = gate_spends(document(&[block.as_str(), points.as_str()]), limit * 10);
    assert!(
        plane_took <= limit,
        "the fillet naming {N} edges was gated in {fillet_took:?} of CPU, the plane naming {N} points in {plane_took:?}, past {limit:?}"
    );
}

// ---------------------------------------------------------------------------------------
// Chains and fans.

/// A chain of `n` planes, each offset 1 from the one before, the first from xy; then a
/// sketch on the last and its pad. With the planes' IDs.
fn chain_of(n: usize) -> (Vec<String>, Vec<String>) {
    let ids: Vec<String> = (1..=n).map(|k| nth_id('w', k)).collect();
    let mut features = Vec::with_capacity(n + 2);
    for (i, plane_id) in ids.iter().enumerate() {
        let from = if i == 0 { "xy" } else { ids[i - 1].as_str() };
        features.push(offset(plane_id, from, "1"));
    }
    features.push(sketch_on(
        "s0000001",
        &on_plane(ids.last().unwrap(), "+x", false),
    ));
    features.push(pad("p0000001", None, "s0000001", TEN));
    (features, ids)
}

/// Each feature's outcome, as a recompute on the fake publishes it.
fn rebuilt(features: &[String]) -> Arc<Model> {
    let engine = Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new());
    let checked = checked_document(&strs(features));
    match engine.start(checked).wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish in {WAIT:?}"),
    }
}

fn outcomes(model: &Model, features: &[String]) -> Vec<String> {
    let document = read(document(&strs(features)).as_bytes()).unwrap();
    document
        .features
        .iter()
        .map(|f| format!("{:?}", model.outcome(&f.id)))
        .collect()
}

#[test]
fn a_chain_of_two_thousand_planes_is_gated_suppressed_edited_and_rebuilt_promptly_and_alike() {
    const N: usize = 2000;
    promptly("a chain of planes", || {
        let (features, ids) = chain_of(N);
        checked(&strs(&features)).unwrap();
        let document = checked_document(&strs(&features));
        let first = id(&ids[0]);
        // Suppressing the first suppresses every plane after it, the sketch, and the pad.
        let suppressed = suppression::suppress(&document, &first).unwrap();
        let mut all: Vec<_> = ids.iter().map(|w| id(w)).collect();
        all.extend([id("s0000001"), id("p0000001")]);
        assert_eq!(suppressed.suppressed, all);
        // Removing the first is refused for its one child, the second.
        let refusals = chain::removal_refusals(&document, &first, 5);
        assert_eq!(refusals.total, 1);
        assert_eq!(
            refusals.errors[0].suggestion(),
            Some(
                format!(
                    "remove {} first, or set its method.from to another plane",
                    ids[1]
                )
                .as_str()
            )
        );
        // The last moved before the first: a cycle.
        let e = chain::move_feature(&document, &id(&ids[N - 1]), Some(&first)).unwrap_err();
        assert!(e.message().contains("which it uses as a plane"), "{e:?}");
        // Each plane's input is the one before; an edit of the first reaches everything.
        let drawn = timeline(document.document(), None, &Excepted::default());
        for (i, entry) in drawn.features.iter().take(N).enumerate().skip(1) {
            assert_eq!(entry.inputs, [id(&ids[i - 1])], "{i}");
        }
        assert_eq!(
            with_users(document.document(), &BTreeSet::from([first.clone()])).len(),
            N + 2
        );
        // Rebuilt: the kth plane k above xy, +Z, the sketch on the last at z = 2000, and its
        // pad built; and the same twice.
        let model = rebuilt(&features);
        for (k, plane_id) in ids.iter().enumerate() {
            let at = model.plane(&id(plane_id)).copied();
            assert_eq!(
                at.map(|at| (at.normal, at.offset)),
                Some(([0.0, 0.0, 1.0], (k + 1) as f64)),
                "{plane_id}"
            );
        }
        let frame = model.frame(&id("s0000001")).copied().unwrap();
        assert_eq!(frame.origin, [0.0, 0.0, 2000.0]);
        assert!(matches!(
            model.outcome(&id("p0000001")),
            Some(FeatureOutcome::Built { .. })
        ));
        assert_eq!(
            outcomes(&model, &features),
            outcomes(&rebuilt(&features), &features)
        );
        // Each 1000 mm above the one before: the 1732nd, 1 732 000 mm up, is within
        // √3 · 1e6 mm (1 732 050.8) and placed; the 1733rd, 1 733 000 mm up, is past it,
        // refused naming itself; every plane after it, the sketch, and the pad blocked on it.
        let far: Vec<String> = features
            .iter()
            .map(|f| f.replace(r#""distance": 1}"#, r#""distance": 1000}"#))
            .collect();
        let model = rebuilt(&far);
        let last_placed = id(&ids[1731]);
        assert_eq!(
            model.plane(&last_placed).map(|at| at.offset),
            Some(1_732_000.0)
        );
        let refused = id(&ids[1732]);
        let Some(FeatureOutcome::Failed(error)) = model.outcome(&refused) else {
            panic!("{:?}", model.outcome(&refused));
        };
        assert_eq!(error.feature(), Some(ids[1732].as_str()));
        assert_eq!(
            error.message(),
            format!(
                "plane {} is 1733000 mm from the model's origin: past √3 · 1e6 mm (a kilometre on each axis), as far as a sketch's plane may be",
                ids[1732]
            )
        );
        for user in ids
            .iter()
            .skip(1733)
            .map(String::as_str)
            .chain(["s0000001", "p0000001"])
        {
            match model.outcome(&id(user)) {
                Some(FeatureOutcome::Blocked { on }) => assert_eq!(on, &refused, "{user}"),
                other => panic!("{user}: {other:?}"),
            }
        }
        assert_eq!(outcomes(&model, &far), outcomes(&rebuilt(&far), &far));
    });
}

#[test]
fn a_fan_of_two_thousand_planes_on_one_is_refused_its_removal_with_a_count_and_suppressed_whole() {
    const N: usize = 2000;
    promptly("a fan of planes", || {
        let ids: Vec<String> = (1..=N).map(|k| nth_id('w', k)).collect();
        let features: Vec<String> = ids
            .iter()
            .enumerate()
            .map(|(i, w)| {
                if i == 0 {
                    offset(w, "xy", "0")
                } else {
                    offset(w, &ids[0], &format!("{i}"))
                }
            })
            .collect();
        let document = checked_document(&strs(&features));
        let first = id(&ids[0]);
        let refusals = chain::removal_refusals(&document, &first, 5);
        assert_eq!(refusals.total, N - 1);
        assert_eq!(refusals.errors.len(), 5);
        for (k, error) in refusals.errors.iter().enumerate() {
            assert_eq!(
                error.message(),
                format!(
                    "{} uses {} as its method.from, so {} can't be removed",
                    ids[k + 1],
                    ids[0],
                    ids[0]
                )
            );
        }
        let suppressed = suppression::suppress(&document, &first).unwrap();
        assert_eq!(suppressed.suppressed.len(), N);
        // One of the fan unsuppressed brings back the first, and no other.
        let flagged = checked_document(&strs(
            &features
                .iter()
                .map(|f| {
                    f.replacen(
                        r#""name": "Plane", "#,
                        r#""name": "Plane", "suppressed": true, "#,
                        1,
                    )
                })
                .collect::<Vec<_>>(),
        ));
        let back = suppression::unsuppress(&flagged, &id(&ids[N - 1])).unwrap();
        assert_eq!(back.unsuppressed, [first.clone(), id(&ids[N - 1])]);
        // Rebuilt: the first on xy, and the ith of the fan i above it, +Z.
        let model = rebuilt(&features);
        for (i, w) in ids.iter().enumerate() {
            assert_eq!(
                model.plane(&id(w)).map(|at| (at.normal, at.offset)),
                Some(([0.0, 0.0, 1.0], i as f64)),
                "{w}"
            );
        }
    });
}

// ---------------------------------------------------------------------------------------
// Suppression and the rebuild.

#[test]
fn a_mirror_about_a_plane_its_base_suppressed_or_its_plane_suppressed_leaves_the_fuse_after_it_whole()
 {
    let [sketch, padded] = pad_of_rectangle();
    let features = vec![
        sketch,
        padded,
        LID.to_owned(),
        mirror("m0000001", "p0000001", "w0000001"),
        box_at("b0000001", [100.0, 0.0, 0.0], 5.0, 5.0, 5.0),
        r#"{"id": "f0000001", "type": "fuse", "v": 1, "name": "Both", "base": "m0000001", "tool": "b0000001"}"#.to_owned(),
    ];
    let document = checked_document(&strs(&features));
    // The plane suppressed: the mirror about it with it, and the fuse builds on the mirror's
    // base, passed through (suppression's module doc: a feature's base suppressed, it builds
    // on the nearest unsuppressed feature up the chain).
    let by_plane = suppression::suppress(&document, &id("w0000001")).unwrap();
    assert_eq!(by_plane.suppressed, [id("w0000001"), id("m0000001")]);
    validate(&by_plane.document).unwrap();
    // The pad suppressed: the mirror needs a base and has none left, and so does the fuse;
    // the plane, built from xy, stays.
    let by_base = suppression::suppress(&document, &id("p0000001")).unwrap();
    assert_eq!(
        by_base.suppressed,
        [id("p0000001"), id("m0000001"), id("f0000001")]
    );
    validate(&by_base.document).unwrap();
    // Rebuilt as written: the mirror about the lid and the fuse after it are built.
    let model = rebuilt(&features);
    for built in ["m0000001", "f0000001"] {
        assert!(
            matches!(
                model.outcome(&id(built)),
                Some(FeatureOutcome::Built { .. })
            ),
            "{built}: {:?}",
            model.outcome(&id(built))
        );
    }
    // With the lid past a sketch plane's reach, refused: the fuse is blocked on it, through
    // the mirror.
    let lid = features.iter().position(|f| f == LID).unwrap();
    let mut far = features.clone();
    far[lid] = LID.replace(
        r#""from": "xy", "distance": 20"#,
        r#""from": "w0000006", "distance": 1000000"#,
    );
    far.insert(lid, offset("w0000006", "xy", "1000000"));
    let model = rebuilt(&far);
    for user in ["m0000001", "f0000001"] {
        assert!(
            matches!(model.outcome(&id(user)), Some(FeatureOutcome::Blocked { on }) if on == &id("w0000001")),
            "{user}: {:?}",
            model.outcome(&id(user))
        );
    }
    // With the plane suppressed: the fuse builds on the pad.
    let text = write(&by_plane.document).unwrap();
    let engine = Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new());
    let checked = silico_core::document::Checked::new(read(text.as_bytes()).unwrap()).unwrap();
    let Ok(Ok(RunOutcome::Published(model))) = engine.start(checked).wait_timeout(WAIT) else {
        panic!("not published");
    };
    assert!(
        matches!(
            model.outcome(&id("f0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("f0000001"))
    );
    assert!(matches!(
        model.outcome(&id("m0000001")),
        Some(FeatureOutcome::Suppressed)
    ));
}

#[test]
fn a_plane_on_a_suppressed_plane_is_refused_and_unsuppressing_it_brings_its_plane_back() {
    let suppressed = LID.replacen(
        r#""name": "Lid plane", "#,
        r#""name": "Lid plane", "suppressed": true, "#,
        1,
    );
    let on = offset("w0000002", "w0000001", "5");
    let error = problem(&[suppressed.as_str(), on.as_str()]);
    assert_eq!(error.feature(), Some("w0000002"));
    assert_eq!(error.parameter(), Some("method.from"));
    assert_eq!(
        error.message(),
        "w0000002 isn't suppressed, but its method.from w0000001 is suppressed: a feature that depends on a suppressed one is suppressed with it"
    );
    let on_suppressed = on.replacen(
        r#""name": "Plane", "#,
        r#""name": "Plane", "suppressed": true, "#,
        1,
    );
    let both = checked_document(&[suppressed.as_str(), on_suppressed.as_str()]);
    let back = suppression::unsuppress(&both, &id("w0000002")).unwrap();
    assert_eq!(back.unsuppressed, [id("w0000001"), id("w0000002")]);
    validate(&back.document).unwrap();
}

#[test]
fn a_hole_drilled_from_a_sketch_on_a_plane_is_drilled_from_its_frame_or_blocked_on_the_plane() {
    // On the lid, 20 above xy: the sketch's frame is (0, 0, 20), +X, +Y, and the hole is
    // built. With the lid past a sketch plane's reach, refused: the sketch and the hole are
    // blocked on it, and the pad before them is built.
    let [sketch, padded] = pad_of_rectangle();
    let points = holes::at("s0000002", "xy", &[[5.0, 5.0]]).replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {}"#, on_plane("w0000001", "+x", false)),
    );
    let features = vec![
        sketch,
        padded,
        LID.to_owned(),
        points,
        holes::hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "6",
            holes::NONE,
            r#"{"type": "through_all", "reversed": false}"#,
        ),
    ];
    checked(&strs(&features)).unwrap();
    let model = rebuilt(&features);
    let frame = model.frame(&id("s0000002")).copied().unwrap();
    assert_eq!(
        (frame.origin, frame.x, frame.y),
        ([0.0, 0.0, 20.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
    );
    assert!(
        matches!(
            model.outcome(&id("h0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("h0000001"))
    );
    let mut far = features.clone();
    far[2] = LID.replace(
        r#""from": "xy", "distance": 20"#,
        r#""from": "w0000006", "distance": 1000000"#,
    );
    far.insert(2, offset("w0000006", "xy", "1000000"));
    checked(&strs(&far)).unwrap();
    let model = rebuilt(&far);
    for user in ["s0000002", "h0000001"] {
        assert!(
            matches!(model.outcome(&id(user)), Some(FeatureOutcome::Blocked { on }) if on == &id("w0000001")),
            "{user}: {:?}",
            model.outcome(&id(user))
        );
    }
    assert!(matches!(
        model.outcome(&id("p0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
}

// ---------------------------------------------------------------------------------------
// The schema, the canonical form, and `silico fmt`'s path.

#[test]
fn every_plane_form_is_valid_by_the_documents_schema_and_its_malformed_forms_are_not() {
    let schema: Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let errors = |text: &str| -> Vec<String> {
        let value = serde_json::from_str::<Value>(text).unwrap();
        validator
            .iter_errors(&value)
            .map(|e| format!("{e} at {}", e.instance_path()))
            .collect()
    };
    let mut every = planed();
    every.extend([
        offset("w0000005", "w0000001", "-2.5"),
        offset("w0000006", TOP, "0"),
        plane(
            "w0000007",
            r#"{"type": "angle", "from": "w0000001", "hinge": "y", "angle": -179.999999999}"#,
        ),
        sketch_on("s0000003", &on_plane("w0000005", "-z", true)),
        mirror("m0000002", "m0000001", "xz"),
        mirror("m0000003", "m0000002", TOP),
    ]);
    // The canonical text, its naming header written: what a save writes, and the gate takes.
    let canonical = write(&read(document(&strs(&every)).as_bytes()).unwrap()).unwrap();
    checked(&strs(&every)).unwrap();
    assert_eq!(errors(&canonical), Vec::<String>::new());
    // A key too many, a key missing, a fourth point, a proportion as a string, and a sketch
    // plane with both a face and a feature: the schema refuses each, as the reader or the gate does.
    for (from, to) in [
        (r#""distance": 20}"#, r#""distance": 20, "angle": 1}"#),
        (r#", "at": 0.25"#, ""),
        (
            r#""p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)""#,
            r#""p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000004)", "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000003)""#,
        ),
        (r#""at": 0.25"#, r#""at": "0.25""#),
        (
            r#"{"feature": "w0000001", "x""#,
            r#"{"feature": "w0000001", "face": "p0000001.pad.Face(G s0000001.sketch.Face1)", "x""#,
        ),
    ] {
        assert_eq!(canonical.matches(from).count(), 1, "{from}");
        let broken = canonical.replacen(from, to, 1);
        // The reader refuses each, or, for a count of points, the gate.
        assert!(
            read(broken.as_bytes()).map_or(true, |d| validate(&d).is_err()),
            "{to}"
        );
        assert!(!errors(&broken).is_empty(), "{to}");
    }
}

#[test]
fn a_document_of_planes_is_formatted_as_silico_fmt_writes_it_and_again_to_the_same_bytes() {
    let engine = engine();
    let mut features = planed();
    features.push(offset("w0000005", "w0000001", "-0.000001"));
    let text = document(&strs(&features));
    let formatted = format_bytes(&engine, text.as_bytes())
        .unwrap()
        .unwrap_or_else(|p| panic!("{p:?}"));
    let input = read(text.as_bytes()).unwrap();
    let output = read(formatted.text.as_bytes()).unwrap();
    // Every plane and the sketch on one come back as they were: no fingerprint added to
    // what made no solid, nothing re-pointed.
    for i in [2, 3, 4, 5, 6, 9] {
        assert_eq!(output.features[i], input.features[i], "{i}");
    }
    // The mirror of the 20 × 10 × 10 pad about z = 20, and the pad, as one solid: twice
    // its 2000 mm³, centred on the plane at (10, 5, 20); its fingerprint added, nothing else.
    let mut mirrored = output.features[8].clone();
    let fingerprint = mirrored.fingerprint.take().unwrap();
    assert_eq!(mirrored, input.features[8]);
    assert_eq!(fingerprint.volume.millionths(), 4_000_000_000);
    assert_eq!(
        fingerprint.center.map(|c| c.map(|l| l.nm())),
        Some([10_000_000, 5_000_000, 20_000_000])
    );
    assert_eq!(write(&output).unwrap(), formatted.text);
    let again = format_bytes(&engine, formatted.text.as_bytes())
        .unwrap()
        .unwrap();
    assert_eq!(again.text, formatted.text);
    // What the text can't fix: each refused plane's refusal among them, and no placed
    // plane's.
    for placed in ["w0000001", "w0000005"] {
        assert!(
            !formatted
                .problems
                .errors()
                .iter()
                .any(|e| e.feature() == Some(placed)),
            "{placed}: {:?}",
            formatted.problems
        );
    }
    for plane in ["w0000002", "w0000003", "w0000004"] {
        assert!(
            formatted
                .problems
                .errors()
                .iter()
                .any(|e| e.feature() == Some(plane)),
            "{plane}: {:?}",
            formatted.problems
        );
    }
}

// ---------------------------------------------------------------------------------------
// Through a session.

struct Opened {
    _dir: tempfile::TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
}

fn opened(features: &[String]) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::new(FakeKernel::new(2).unwrap()),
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

    fn set(&self, feature: &str, field: &str, value: Value) -> Value {
        let revision = self.revision();
        self.call(
            "set_field",
            &json!({"session": "s1", "revision": revision, "feature": feature, "field": field, "value": value}),
        )
    }

    fn edit(&self, command: &str, mut arguments: Value) -> Value {
        arguments["session"] = json!("s1");
        arguments["revision"] = json!(self.revision());
        self.call(command, &arguments)
    }

    /// That `answer` is refused, with no `internal` error, the text and revision as before.
    #[track_caller]
    fn refused(&self, answer: &Value, revision: u64, text: &str) {
        assert_eq!(answer["ok"], false, "{answer}");
        assert!(internal_codes(answer).is_empty(), "{answer}");
        assert_eq!(self.revision(), revision, "the edit was made: {answer}");
        assert_eq!(self.text(), text, "the edit was made: {answer}");
    }
}

#[test]
fn the_sketch_read_of_a_sketch_on_a_plane_gives_its_frame_or_says_the_plane_holds_it_back() {
    // On the lid, 20 above xy: the read gives the sketch's plane in 3D, (0, 0, 20), +X, +Y,
    // +Z, and no problem.
    let f = opened(&planed());
    let answer = f.call(
        "sketch",
        &json!({"session": "s1", "model": "current", "sketch": "s0000002"}),
    );
    assert!(internal_codes(&answer).is_empty(), "{answer}");
    assert_eq!(
        answer["result"]["plane"],
        json!({"origin": [0, 0, 20], "x": [1, 0, 0], "y": [0, 1, 0], "normal": [0, 0, 1]}),
        "{answer}"
    );
    assert_eq!(answer["result"]["plane_problem"], Value::Null, "{answer}");
    // A sketch on a plane that didn't place is solved all the same, as one on a face is
    // before it's placed: the read gives its 2D, and its plane is the rebuild's error for
    // it, the plane it's blocked on, never Silico's bug's "the model holds no solve of its
    // sketch".
    let f = opened(&planed_out_of_reach());
    let answer = f.call(
        "sketch",
        &json!({"session": "s1", "model": "current", "sketch": "s0000002"}),
    );
    assert!(internal_codes(&answer).is_empty(), "{answer}");
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["result"]["plane"], Value::Null, "{answer}");
    assert!(
        answer["result"]["plane_problem"]
            .to_string()
            .contains("w0000001"),
        "{answer}"
    );
    // Its four lines, as drawn, solved.
    assert_eq!(
        answer["result"]["lines"].as_array().map(Vec::len),
        Some(4),
        "{answer}"
    );
}

#[test]
fn the_pattern_read_of_a_mirror_about_a_plane_gives_the_plane_or_says_why_it_has_none() {
    // About the lid: the plane through (0, 0, 20), +Z.
    let f = opened(&planed());
    let answer = f.call(
        "pattern",
        &json!({"session": "s1", "model": "current", "pattern": "m0000001"}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(internal_codes(&answer).is_empty(), "{answer}");
    assert_eq!(
        answer["result"]["plane"],
        json!({"origin": [0, 0, 20], "normal": [0, 0, 1]}),
        "{answer}"
    );
    // About a lid that didn't place: no plane, and a problem naming the lid.
    let f = opened(&planed_out_of_reach());
    let answer = f.call(
        "pattern",
        &json!({"session": "s1", "model": "current", "pattern": "m0000001"}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(internal_codes(&answer).is_empty(), "{answer}");
    assert_eq!(answer["result"]["plane"], Value::Null, "{answer}");
    let problems = answer["result"]["problems"].as_array().unwrap();
    assert!(
        problems.iter().any(|p| p["message"]
            .as_str()
            .unwrap_or_default()
            .contains("w0000001")),
        "{answer}"
    );
}

#[test]
fn set_field_and_add_feature_of_planes_past_their_rules_are_refused_and_change_nothing() {
    let f = opened(&planed());
    let (revision, text) = (f.revision(), f.text());
    for (feature, field, value) in [
        ("w0000001", "method.distance", json!(1000000.000001)),
        ("w0000001", "method.distance", json!("20")),
        ("w0000001", "method.distance", json!(-0.0)),
        ("w0000001", "method.from", json!("w0000001")),
        ("w0000001", "method.from", json!("w0000002")),
        ("w0000001", "method.from", json!("W0000001")),
        ("w0000001", "method.type", json!("angle")),
        ("w0000001", "method.type", json!("parallel")),
        ("w0000001", "method", json!(null)),
        ("w0000001", "reversed", json!("true")),
        (
            "w0000001",
            "fingerprint",
            json!({"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}),
        ),
        ("w0000002", "method.angle", json!(180)),
        ("w0000003", "method.at", json!(1.000000001)),
        ("w0000003", "method.at", json!("0.5")),
        (
            "w0000004",
            "method.points.2",
            json!("p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)"),
        ),
        (
            "s0000002",
            "plane",
            json!({"feature": "w0000001", "reversed": false}),
        ),
        (
            "s0000002",
            "plane",
            json!({"feature": "w0000001", "x": null, "reversed": false}),
        ),
        ("s0000002", "plane.feature", json!("p0000001")),
        ("s0000002", "plane.feature", json!("m0000001")),
        ("s0000002", "plane.face", json!(TOP)),
        ("m0000001", "plane", json!("s0000002")),
        ("m0000001", "plane", json!("w0000001.plane.Face1")),
    ] {
        let answer = f.set(feature, field, value.clone());
        assert!(
            answer["ok"] == false,
            "{feature} {field} = {value} was taken: {answer}"
        );
        f.refused(&answer, revision, &text);
    }
    // Planes added before what they name, or naming a plane after them: refused.
    for (before, feature) in [
        (
            Some("w0000001"),
            json!({"id": "w0000009", "type": "plane", "v": 1, "name": "Early", "method": {"type": "offset", "from": "w0000001", "distance": 1}, "reversed": false}),
        ),
        (
            Some("p0000001"),
            json!({"id": "w0000009", "type": "plane", "v": 1, "name": "Early", "method": {"type": "offset", "from": TOP, "distance": 1}, "reversed": false}),
        ),
    ] {
        let answer = f.edit("add_feature", json!({"before": before, "feature": feature}));
        f.refused(&answer, revision, &text);
    }
    // And the edits within the rules are made, written as the file writes them.
    let answer = f.set("w0000001", "method.distance", json!(25));
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(
        f.text()
            .contains(r#""method": {"type": "offset", "from": "xy", "distance": 25},"#),
        "{}",
        f.text()
    );
    let answer = f.set(
        "w0000001",
        "method",
        json!({"type": "angle", "from": "xy", "hinge": "x", "angle": -45}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(
        f.text()
            .contains(r#""method": {"type": "angle", "from": "xy", "hinge": "x", "angle": -45},"#),
        "{}",
        f.text()
    );
    let answer = f.set("s0000002", "plane.feature", json!("w0000003"));
    assert_eq!(answer["ok"], true, "{answer}");
    assert!(
        f.text()
            .contains(r#""plane": {"feature": "w0000003", "x": "+x", "reversed": false},"#),
        "{}",
        f.text()
    );
}

#[test]
fn timeline_edits_of_planes_through_a_session_are_refused_whole_or_made_whole() {
    let f = opened(&planed());
    let (revision, text) = (f.revision(), f.text());
    // The ramp plane before the sketch whose pad's face it's built on; the pad after the
    // planes naming its elements; the lid plane after the sketch on it: each refused.
    for (feature, before) in [
        ("w0000002", Some("s0000001")),
        ("p0000001", Some("w0000003")),
        ("w0000001", None),
        ("m0000001", Some("w0000001")),
    ] {
        let answer = f.edit(
            "move_feature",
            json!({"feature": feature, "before": before}),
        );
        f.refused(&answer, revision, &text);
    }
    // Removing the lid plane: refused for each of its users, in timeline order.
    let answer = f.edit("remove_feature", json!({"feature": "w0000001"}));
    f.refused(&answer, revision, &text);
    let messages: Vec<&str> = answer["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        messages,
        [
            "s0000002 uses w0000001 as its plane.feature, so w0000001 can't be removed",
            "m0000001 uses w0000001 as its plane, so w0000001 can't be removed",
        ]
    );
    // The pad whose elements three planes name: refused, the first of them named first.
    let answer = f.edit("remove_feature", json!({"feature": "p0000001"}));
    f.refused(&answer, revision, &text);
    // A plane nothing uses is moved and removed.
    let answer = f.edit(
        "move_feature",
        json!({"feature": "w0000004", "before": "w0000002"}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    let answer = f.edit("remove_feature", json!({"feature": "w0000004"}));
    assert_eq!(answer["ok"], true, "{answer}");
    // Suppressing the lid plane suppresses the sketch on it, its pad, and the mirror.
    let answer = f.edit(
        "suppress_feature",
        json!({"feature": "w0000001", "suppressed": true}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(
        answer["result"]["suppressed"],
        json!(["w0000001", "s0000002", "p0000002", "m0000001"])
    );
    let drawn = f.call("timeline", &json!({"session": "s1", "model": "current"}));
    assert_eq!(drawn["ok"], true, "{drawn}");
    let health: Vec<(String, String)> = drawn["result"]["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["id"].as_str().unwrap().to_owned(),
                e["health"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    for (feature, want) in [
        ("w0000001", "suppressed"),
        ("s0000002", "suppressed"),
        ("p0000002", "suppressed"),
        ("m0000001", "suppressed"),
        ("w0000002", "error"),
        ("w0000003", "error"),
    ] {
        assert!(
            health.iter().any(|(i, h)| i == feature && h == want),
            "{feature} not {want}: {health:?}"
        );
    }
    // Unsuppressing the sketch brings back its plane, not the mirror.
    let answer = f.edit(
        "suppress_feature",
        json!({"feature": "s0000002", "suppressed": false}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(
        answer["result"]["unsuppressed"],
        json!(["w0000001", "s0000002"])
    );
    // The outline says the lid plane as the file has it.
    let listed = f.call("outline", &json!({"session": "s1"}));
    let outline_text = listed["result"]["outline"].as_str().unwrap();
    assert!(
        outline_text.lines().any(|l| l
            == r#"w0000001 "Lid plane" plane method offset, method.from xy, method.distance 20, reversed false"#),
        "{outline_text}"
    );
    // And the session's outline is the document's.
    let document = read(f.text().as_bytes()).unwrap();
    assert_eq!(outline(&document), outline_text);
}

#[test]
fn what_a_plane_of_many_points_reaches_is_found_in_less_than_quadratic_time_promptly() {
    // A plane's uses list each feature its names come from once, where its first name is:
    // a hundred thousand points of as many features (2.6 MB, inside the 16 MB a document
    // may be) are as many uses, found once each, not each among those before it (n²/2
    // comparisons, 34 s here before). The gate refuses the plane, but a session still
    // reaches through its text. Named in descending ID order, so the uses' order is the
    // names', not the IDs'.
    let document = |n: usize| {
        let points = (1..=n)
            .rev()
            .map(|i| format!("\"{}.box.Vertex1\"", nth_id('b', i)))
            .collect::<Vec<_>>()
            .join(", ");
        let p = plane(
            "w0000001",
            &format!(r#"{{"type": "three_points", "points": [{points}]}}"#),
        );
        read(super::sweeps::document(&[p.as_str()]).as_bytes()).unwrap()
    };
    let seed: BTreeSet<_> = [id("w0000001")].into();
    let big = Arc::new(document(100_000));
    let reached = {
        let (big, seed) = (Arc::clone(&big), seed.clone());
        within(Duration::from_secs(5), move || with_users(&big, &seed))
    };
    assert_eq!(reached, seed);
    let uses: Vec<_> = big.features[0].operation.uses().collect();
    assert_eq!(uses.len(), 100_000);
    assert_eq!(uses[0], id(&nth_id('b', 100_000)));
    assert_eq!(uses[99_999], id(&nth_id('b', 1)));
    // Repeats keep each feature's first place: b3, b1, b3, b2, b1 is b3, b1, b2.
    let small = plane(
        "w0000001",
        &format!(
            r#"{{"type": "three_points", "points": [{}]}}"#,
            [3, 1, 3, 2, 1]
                .map(|i| format!("\"{}.box.Vertex{i}\"", nth_id('b', i)))
                .join(", ")
        ),
    );
    let small = read(super::sweeps::document(&[small.as_str()]).as_bytes()).unwrap();
    assert_eq!(
        small.features[0].operation.uses().collect::<Vec<_>>(),
        [3, 1, 2].map(|i| id(&nth_id('b', i)))
    );
}

#[test]
fn the_rebuilds_status_says_a_planes_users_built_on_it_or_blocked_on_it_at_the_end() {
    use silico_core::recompute::StepState::{self, Blocked, Built, Failed};
    let ended = |features: &[String]| -> Vec<(String, StepState)> {
        let engine = Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new());
        let run = engine.start(checked_document(&strs(features)));
        let progress = run.progress();
        let Ok(Ok(RunOutcome::Published(_))) = run.wait_timeout(WAIT) else {
            panic!("not published");
        };
        let now = progress.now();
        assert!(now.ended);
        now.features
            .iter()
            .map(|(id, state)| (id.to_string(), state))
            .collect()
    };
    let said = |states: &[(&str, StepState)]| -> Vec<(String, StepState)> {
        states.iter().map(|(i, s)| ((*i).to_owned(), *s)).collect()
    };
    // The lid placed; the ramp's face not planar on the fake, the section's edge no curve,
    // and the corners on one line, each failed; what uses the lid built.
    assert_eq!(
        ended(&planed()),
        said(&[
            ("s0000001", Built),
            ("p0000001", Built),
            ("w0000001", Built),
            ("w0000002", Failed),
            ("w0000003", Failed),
            ("w0000004", Failed),
            ("s0000002", Built),
            ("p0000002", Built),
            ("m0000001", Built),
        ])
    );
    // The lid past reach: what uses it blocked.
    assert_eq!(
        ended(&planed_out_of_reach()),
        said(&[
            ("s0000001", Built),
            ("p0000001", Built),
            ("w0000006", Built),
            ("w0000001", Failed),
            ("w0000002", Failed),
            ("w0000003", Failed),
            ("w0000004", Failed),
            ("s0000002", Blocked),
            ("p0000002", Blocked),
            ("m0000001", Blocked),
        ])
    );
}

/// The fake kernel, holding every sphere's request until `open` is set.
struct HoldsSpheres(FakeKernel, Arc<std::sync::atomic::AtomicBool>);

impl silico_core::kernel::Kernel for HoldsSpheres {
    fn identity(&self) -> &str {
        self.0.identity()
    }
    fn generation(&self) -> silico_core::kernel::Generation {
        self.0.generation()
    }
    fn advance(&self, generation: silico_core::kernel::Generation) {
        self.0.advance(generation);
    }
    fn submit<T: Send + 'static>(
        &self,
        generation: silico_core::kernel::Generation,
        request: silico_core::kernel::KernelRequest<T>,
    ) -> silico_core::pool::Pending<T> {
        if request.name() == "MakeSphere" {
            while !self.1.load(std::sync::atomic::Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
        self.0.submit(generation, request)
    }
}

#[test]
fn while_the_rebuild_runs_a_sketch_on_a_plane_and_its_users_are_said_blocked_never_built() {
    // A sketch on a plane is solved, but never said built while its plane fails (the lid
    // past reach, `planed_out_of_reach`): mid-run,
    // with a sphere held so the rebuild hasn't ended, the sketch, its pad, and the mirror
    // about the plane are blocked, as they end (the count's own state, not the model's).
    use silico_core::recompute::StepState;
    let open = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let engine = Recompute::new(HoldsSpheres(FakeKernel::new(2).unwrap(), Arc::clone(&open)))
        .with_sketches(FakeSketches::new());
    let mut features = planed_out_of_reach();
    features.push(
        r#"{"id": "q0000001", "type": "sphere", "v": 1, "name": "Ball", "position": [90, 0, 0], "radius": 5}"#
            .to_owned(),
    );
    let run = engine.start(checked_document(&strs(&features)));
    let progress = run.progress();
    let states = || -> Vec<(String, StepState)> {
        progress
            .now()
            .features
            .iter()
            .map(|(id, state)| (id.to_string(), state))
            .collect()
    };
    let state = |states: &[(String, StepState)], id: &str| {
        states.iter().find(|(f, _)| f == id).map(|(_, s)| *s)
    };
    let deadline = Instant::now() + WAIT;
    let mid = loop {
        let now = states();
        let settled = state(&now, "p0000001") == Some(StepState::Built)
            && state(&now, "w0000001") == Some(StepState::Failed)
            && !matches!(
                state(&now, "s0000002"),
                Some(StepState::Queued | StepState::Running)
            );
        if settled || Instant::now() > deadline {
            break now;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let ended = progress.now().ended;
    open.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = run.wait_timeout(WAIT);
    assert!(
        !ended,
        "the sphere was held, so the rebuild hadn't ended: {mid:?}"
    );
    for user in ["s0000002", "p0000002", "m0000001"] {
        assert_eq!(
            state(&mid, user),
            Some(StepState::Blocked),
            "{user}: {mid:?}"
        );
    }
}
