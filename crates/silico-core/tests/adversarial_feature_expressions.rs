//! Break-it for M7.3, expressions in features' fields (docs/design/m7.0-parameters.md,
//! sections 3.2, 4.1, 4.3, 5.1, 5.2, 6.4): every field section 3.2 lists, in every feature
//! type and every form that holds it, given an expression; each read, written back in its
//! place, outlined, and worked out by the gate to exactly what the literal it stands for
//! gives; each given a name no parameter has, or a parameter with no value, refused once at
//! its field and nowhere else; expressions in forms that haven't the field; hostile text;
//! counts, units, and angles at their edges; and the edits that set them.
//!
//! Expected values are the literals each expression spells (`"=10 mm"` is the document's
//! `10`), worked by hand where a unit converts (1 in = 25.4 mm, π rad = 180°, 1/3 to
//! billionths is 333333333).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use silico_core::cache::Cache;
use silico_core::command::{Revision, SessionId, Sessions, outline};
use silico_core::document::json::Node;
use silico_core::document::{
    self, Angle, Before, Checked, Document, Length, NamingScheme, Operation, PlaneMethod,
    PolarDistribution, Proportion, net_reach, read, validate, write,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};
use tempfile::TempDir;

use crate::holes::{at as points_at, counterbore, countersink, flat, hole, pointed};
use crate::sessions::{answer, id};
use crate::sweeps::{PROFILE, TEN, block, empty_sketch, pad, rectangle, turned};
use crate::within::within;

/// A document of `parameters` and `features`, on one line, its naming the current scheme.
fn text(parameters: &[&str], features: &[String]) -> String {
    let parameters = if parameters.is_empty() {
        String::new()
    } else {
        format!(r#""parameters": [{}], "#, parameters.join(", "))
    };
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, {parameters}"features": [{}]}}"#,
        NamingScheme::NUMBER,
        features.join(", ")
    )
}

/// What a field holds: a length, an angle, a proportion, or a count.
#[derive(Clone, Copy, Debug)]
enum Kind {
    L,
    A,
    P,
    C,
}

/// One feature whose fields take expressions, `t0000001`, among the features it needs:
/// each a template whose `$path$` is the field at `path`, its literal there as given.
struct Case {
    what: &'static str,
    features: Vec<String>,
    fields: Vec<(&'static str, &'static str, Kind)>,
}

impl Case {
    /// Its features, each field at its literal but those `with` gives.
    fn render(&self, with: &[(&str, String)]) -> Vec<String> {
        self.features
            .iter()
            .map(|template| {
                let mut out = template.clone();
                for (path, literal, _) in &self.fields {
                    let value = with
                        .iter()
                        .find(|(p, _)| p == path)
                        .map_or_else(|| (*literal).to_owned(), |(_, v)| v.clone());
                    out = out.replace(&format!("${path}$"), &value);
                }
                assert!(!out.contains('$'), "{}: {out}", self.what);
                out
            })
            .collect()
    }
}

/// The expression that spells `literal` in a field of `kind`, as JSON text.
fn spelled(literal: &str, kind: Kind) -> String {
    match kind {
        Kind::L => format!("\"={literal} mm\""),
        Kind::A => format!("\"={literal} deg\""),
        Kind::P | Kind::C => format!("\"={literal}\""),
    }
}

const T: &str = r#""id": "t0000001", "v": 1, "name": "T""#;

fn rect(id: &str) -> String {
    rectangle(id, "xy", [0.0, 0.0], 10.0, 10.0)
}

fn pad10() -> String {
    pad("p0000001", None, "s0000001", TEN)
}

const FACE: &str = "p0000001.pad.Face(G s0000001.sketch.Edge.na000001)";

/// Every feature type, and every form, holding a field section 3.2 lists.
fn cases() -> Vec<Case> {
    use Kind::{A, C, L, P};
    let position = |rest: &str| {
        format!(r#"{{{T}, "position": [$position.0$, $position.1$, $position.2$], {rest}}}"#)
    };
    let at3 = [
        ("position.0", "1", L),
        ("position.1", "-2", L),
        ("position.2", "3.5", L),
    ];
    let with_at = |more: &[(&'static str, &'static str, Kind)]| {
        let mut fields = at3.to_vec();
        fields.extend_from_slice(more);
        fields
    };
    let helix = |type_name: &str, base: &str, extent: &str| {
        format!(
            r#"{{{T}, "type": "{type_name}", {base}"sketch": "s0000001", "axis": "y_axis", "extent": {extent}, "hand": "right"}}"#
        )
    };
    vec![
        Case {
            what: "box",
            features: vec![position(
                r#""type": "box", "length": $length$, "width": $width$, "height": $height$"#,
            )],
            fields: with_at(&[("length", "10", L), ("width", "20", L), ("height", "30", L)]),
        },
        Case {
            what: "cylinder",
            features: vec![position(
                r#""type": "cylinder", "radius": $radius$, "height": $height$"#,
            )],
            fields: with_at(&[("radius", "2", L), ("height", "5", L)]),
        },
        Case {
            what: "sphere",
            features: vec![position(r#""type": "sphere", "radius": $radius$"#)],
            fields: with_at(&[("radius", "4", L)]),
        },
        Case {
            what: "cone",
            features: vec![position(
                r#""type": "cone", "radius1": $radius1$, "radius2": $radius2$, "height": $height$"#,
            )],
            fields: with_at(&[("radius1", "3", L), ("radius2", "1", L), ("height", "5", L)]),
        },
        Case {
            what: "torus",
            features: vec![position(
                r#""type": "torus", "radius1": $radius1$, "radius2": $radius2$"#,
            )],
            fields: with_at(&[("radius1", "5", L), ("radius2", "1", L)]),
        },
        Case {
            what: "fillet",
            features: vec![
                block("k7f2qx3m"),
                format!(
                    r#"{{{T}, "type": "fillet", "base": "k7f2qx3m", "edges": ["k7f2qx3m.box.Edge1"], "radius": $radius$}}"#
                ),
            ],
            fields: vec![("radius", "0.1", L)],
        },
        Case {
            what: "chamfer",
            features: vec![
                block("k7f2qx3m"),
                format!(
                    r#"{{{T}, "type": "chamfer", "base": "k7f2qx3m", "edges": ["k7f2qx3m.box.Edge1"], "size": {{"distance": $size.distance$}}}}"#
                ),
            ],
            fields: vec![("size.distance", "0.1", L)],
        },
        Case {
            what: "pad one_side",
            features: vec![
                rect("s0000001"),
                pad(
                    "t0000001",
                    None,
                    "s0000001",
                    r#"{"type": "one_side", "length": $extent.length$, "reversed": false}"#,
                ),
            ],
            fields: vec![("extent.length", "10", L)],
        },
        Case {
            what: "pad symmetric",
            features: vec![
                rect("s0000001"),
                pad(
                    "t0000001",
                    None,
                    "s0000001",
                    r#"{"type": "symmetric", "length": $extent.length$}"#,
                ),
            ],
            fields: vec![("extent.length", "10", L)],
        },
        Case {
            what: "pad two_sides",
            features: vec![
                rect("s0000001"),
                pad(
                    "t0000001",
                    None,
                    "s0000001",
                    r#"{"type": "two_sides", "length": $extent.length$, "length2": $extent.length2$}"#,
                ),
            ],
            fields: vec![("extent.length", "10", L), ("extent.length2", "5", L)],
        },
        Case {
            what: "pocket one_side",
            features: vec![
                rect("s0000001"),
                pad10(),
                rectangle("s0000002", "xy", [2.0, 2.0], 3.0, 3.0),
                format!(
                    r#"{{{T}, "type": "pocket", "base": "p0000001", "sketch": "s0000002", "extent": {{"type": "one_side", "length": $extent.length$, "reversed": true}}}}"#
                ),
            ],
            fields: vec![("extent.length", "5", L)],
        },
        Case {
            what: "pocket two_sides",
            features: vec![
                rect("s0000001"),
                pad10(),
                rectangle("s0000002", "xy", [2.0, 2.0], 3.0, 3.0),
                format!(
                    r#"{{{T}, "type": "pocket", "base": "p0000001", "sketch": "s0000002", "extent": {{"type": "two_sides", "length": $extent.length$, "length2": $extent.length2$}}}}"#
                ),
            ],
            fields: vec![("extent.length", "5", L), ("extent.length2", "1", L)],
        },
        Case {
            what: "revolve one_side",
            features: vec![
                PROFILE.to_owned(),
                turned(
                    "t0000001",
                    "revolve",
                    None,
                    "s0000003",
                    "na000000",
                    r#"{"type": "one_side", "angle": $extent.angle$, "reversed": false}"#,
                ),
            ],
            fields: vec![("extent.angle", "90", A)],
        },
        Case {
            what: "groove symmetric",
            features: vec![
                block("k7f2qx3m"),
                PROFILE.to_owned(),
                turned(
                    "t0000001",
                    "groove",
                    Some("k7f2qx3m"),
                    "s0000003",
                    "na000000",
                    r#"{"type": "symmetric", "angle": $extent.angle$}"#,
                ),
            ],
            fields: vec![("extent.angle", "90", A)],
        },
        Case {
            what: "linear_pattern",
            features: vec![
                rect("s0000001"),
                pad10(),
                format!(
                    r#"{{{T}, "type": "linear_pattern", "base": "p0000001", "copies": {{"type": "solid"}}, "directions": [{{"along": "x", "reversed": false, "distribution": {{"type": "spacing", "length": $directions.0.distribution.length$}}, "count": $directions.0.count$}}, {{"along": "y", "reversed": false, "distribution": {{"type": "extent", "length": $directions.1.distribution.length$}}, "count": $directions.1.count$}}], "skip": []}}"#
                ),
            ],
            fields: vec![
                ("directions.0.distribution.length", "20", L),
                ("directions.0.count", "2", C),
                ("directions.1.distribution.length", "30", L),
                ("directions.1.count", "3", C),
            ],
        },
        Case {
            what: "polar_pattern",
            features: vec![
                rect("s0000001"),
                pad10(),
                format!(
                    r#"{{{T}, "type": "polar_pattern", "base": "p0000001", "copies": {{"type": "solid"}}, "axis": "z", "reversed": false, "distribution": {{"type": "spacing", "angle": $distribution.angle$}}, "count": $count$, "skip": []}}"#
                ),
            ],
            fields: vec![("distribution.angle", "45", A), ("count", "4", C)],
        },
        Case {
            what: "shell",
            features: vec![
                rect("s0000001"),
                pad10(),
                format!(
                    r#"{{{T}, "type": "shell", "base": "p0000001", "faces": ["{FACE}"], "thickness": $thickness$, "direction": "inside", "join": "arc"}}"#
                ),
            ],
            fields: vec![("thickness", "1", L)],
        },
        Case {
            what: "draft",
            features: vec![
                rect("s0000001"),
                pad10(),
                format!(
                    r#"{{{T}, "type": "draft", "base": "p0000001", "faces": ["{FACE}"], "angle": $angle$, "neutral": "xy", "reversed": false}}"#
                ),
            ],
            fields: vec![("angle", "5", A)],
        },
        Case {
            what: "hole counterbore pointed",
            features: vec![
                rect("s0000001"),
                pad10(),
                points_at("s0000002", "xy", &[[5.0, 5.0]]),
                hole(
                    "t0000001",
                    "p0000001",
                    "s0000002",
                    "$diameter$",
                    &counterbore("$head.diameter$", "$head.depth$"),
                    &pointed(
                        "$extent.depth$",
                        "$extent.drill_point.angle$",
                        "shoulder",
                        false,
                    ),
                ),
            ],
            fields: vec![
                ("diameter", "2", L),
                ("head.diameter", "4", L),
                ("head.depth", "1", L),
                ("extent.depth", "5", L),
                ("extent.drill_point.angle", "118", A),
            ],
        },
        Case {
            what: "hole countersink flat",
            features: vec![
                rect("s0000001"),
                pad10(),
                points_at("s0000002", "xy", &[[5.0, 5.0]]),
                hole(
                    "t0000001",
                    "p0000001",
                    "s0000002",
                    "$diameter$",
                    &countersink("$head.diameter$", "$head.angle$"),
                    &flat("$extent.depth$", false),
                ),
            ],
            fields: vec![
                ("diameter", "2", L),
                ("head.diameter", "4", L),
                ("head.angle", "90", A),
                ("extent.depth", "5", L),
            ],
        },
        Case {
            what: "plane offset",
            features: vec![format!(
                r#"{{{T}, "type": "plane", "method": {{"type": "offset", "from": "xy", "distance": $method.distance$}}, "reversed": false}}"#
            )],
            fields: vec![("method.distance", "-5", L)],
        },
        Case {
            what: "plane angle",
            features: vec![format!(
                r#"{{{T}, "type": "plane", "method": {{"type": "angle", "from": "xy", "hinge": "x", "angle": $method.angle$}}, "reversed": false}}"#
            )],
            fields: vec![("method.angle", "30", A)],
        },
        Case {
            what: "plane normal_to_edge",
            features: vec![
                rect("s0000001"),
                pad10(),
                format!(
                    r#"{{{T}, "type": "plane", "method": {{"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": $method.at$}}, "reversed": false}}"#
                ),
            ],
            fields: vec![("method.at", "0.25", P)],
        },
        Case {
            what: "helix pitch_height",
            features: vec![
                empty_sketch("s0000001", "S", "xz"),
                helix(
                    "helix",
                    "",
                    r#"{"type": "pitch_height", "pitch": $extent.pitch$, "height": $extent.height$, "reversed": false}"#,
                ),
            ],
            fields: vec![("extent.pitch", "5", L), ("extent.height", "20", L)],
        },
        Case {
            what: "helix pitch_turns",
            features: vec![
                empty_sketch("s0000001", "S", "xz"),
                helix(
                    "helix",
                    "",
                    r#"{"type": "pitch_turns", "pitch": $extent.pitch$, "turns": $extent.turns$, "reversed": false}"#,
                ),
            ],
            fields: vec![("extent.pitch", "5", L), ("extent.turns", "4.5", P)],
        },
        Case {
            what: "helix_cut height_turns",
            features: vec![
                empty_sketch("s0000001", "S", "xz"),
                block("k7f2qx3m"),
                helix(
                    "helix_cut",
                    r#""base": "k7f2qx3m", "#,
                    r#"{"type": "height_turns", "height": $extent.height$, "turns": $extent.turns$, "reversed": false}"#,
                ),
            ],
            fields: vec![("extent.height", "20", L), ("extent.turns", "4", P)],
        },
    ]
}

fn doc(parameters: &[&str], features: &[String]) -> Document {
    let text = text(parameters, features);
    read(text.as_bytes()).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

fn checked(parameters: &[&str], features: &[String], what: &str) -> Checked {
    Checked::new(doc(parameters, features)).unwrap_or_else(|e| panic!("{what}: {:#?}", e.errors()))
}

/// Every refusal of a document, all of them listed.
fn refusals(parameters: &[&str], features: &[String]) -> Vec<Error> {
    let invalid = validate(&doc(parameters, features)).unwrap_err();
    assert_eq!(invalid.total(), invalid.errors().len() as u64);
    invalid.errors().to_vec()
}

fn at(error: &Error) -> (ErrorCode, Option<&str>, Option<&str>) {
    (error.code(), error.feature(), error.parameter())
}

/// Each literal document the cases build passes the gate: the ground the rest stands on.
#[test]
fn every_cases_literal_document_passes_the_gate() {
    for case in cases() {
        checked(&[], &case.render(&[]), case.what);
    }
}

/// Each field given the expression that spells its literal is read, kept at its path, and
/// worked out by the gate to the very value the literal gives; written back as the same
/// text, before and after the gate; and outlined with its value.
#[test]
fn every_field_given_its_literal_as_an_expression_is_worked_out_to_the_literals_value() {
    for case in cases() {
        let literal = checked(&[], &case.render(&[]), case.what);
        for &(path, value, kind) in &case.fields {
            let expression = spelled(value, kind);
            let features = case.render(&[(path, expression.clone())]);
            let read_doc = doc(&[], &features);
            let target = read_doc
                .features
                .iter()
                .find(|f| f.id.as_str() == "t0000001")
                .unwrap();
            let held: Vec<&str> = target.expressions.keys().map(String::as_str).collect();
            assert_eq!(held, [path], "{}", case.what);
            let passed = checked(&[], &features, case.what);
            for (got, want) in passed
                .document()
                .features
                .iter()
                .zip(&literal.document().features)
            {
                assert_eq!(got.operation, want.operation, "{} {path}", case.what);
            }
            // Written in its field's place, the same text before and after the gate, and
            // read back alike.
            let written = write(&read_doc).unwrap();
            assert!(
                written.contains(&expression),
                "{} {path}: {expression} not in {written}",
                case.what
            );
            assert_eq!(
                write(passed.document()).unwrap(),
                written,
                "{} {path}",
                case.what
            );
            assert_eq!(read(written.as_bytes()).unwrap(), read_doc, "{}", case.what);
            // Outlined with its value, never a `?` nor the reader's 0.
            let outlined = outline(&read_doc);
            assert!(
                outlined.contains(&format!("{expression} (")),
                "{} {path}: {outlined}",
                case.what
            );
            assert!(
                !outlined.contains("(?)"),
                "{} {path}: {outlined}",
                case.what
            );
        }
    }
}

/// Every field of a feature an expression at once, each reading a parameter: the same
/// model as the literals, and as many expressions written as fields.
#[test]
fn every_field_of_a_feature_at_once_reading_parameters_is_the_literals_model() {
    let parameters = [
        r#"{"name": "one_mm", "kind": "length", "value": 1}"#,
        r#"{"name": "one_deg", "kind": "angle", "value": 1}"#,
        r#"{"name": "one", "kind": "number", "value": "=one_mm / 1 mm"}"#,
    ];
    for case in cases() {
        let literal = checked(&[], &case.render(&[]), case.what);
        let all: Vec<(&str, String)> = case
            .fields
            .iter()
            .map(|&(path, value, kind)| {
                let unit = match kind {
                    Kind::L => "one_mm",
                    Kind::A => "one_deg",
                    Kind::P | Kind::C => "one",
                };
                (path, format!("\"=({value}) * {unit}\""))
            })
            .collect();
        let features = case.render(&all);
        let passed = checked(&parameters, &features, case.what);
        for (got, want) in passed
            .document()
            .features
            .iter()
            .zip(&literal.document().features)
        {
            assert_eq!(got.operation, want.operation, "{}", case.what);
        }
        let written = write(passed.document()).unwrap();
        assert_eq!(
            written.matches("\"=(").count(),
            case.fields.len(),
            "{}: {written}",
            case.what
        );
        assert_eq!(
            read(written.as_bytes()).unwrap(),
            doc(&parameters, &features)
        );
    }
}

/// A field reading a name no parameter has is refused once, at its feature and field, as
/// `reference_broken`; the 0 the reader leaves in it until the gate works it out is never
/// refused, at that field or anywhere else.
#[test]
fn every_field_reading_no_parameter_is_refused_once_at_its_field_and_its_0_nowhere() {
    for case in cases() {
        for &(path, _, _) in &case.fields {
            let errors = refusals(&[], &case.render(&[(path, "\"=zz\"".to_owned())]));
            let said: Vec<_> = errors.iter().map(at).collect();
            assert_eq!(
                said,
                [(ErrorCode::ReferenceBroken, Some("t0000001"), Some(path))],
                "{} {path}: {errors:#?}",
                case.what
            );
        }
    }
}

/// A field reading a parameter that has no value says nothing: the parameter's own refusal
/// is the document's one, for every field.
#[test]
fn every_field_reading_a_refused_parameter_leaves_the_parameters_refusal_alone() {
    let bad = r#"{"name": "bad", "kind": "length", "value": "=nothere"}"#;
    for case in cases() {
        for &(path, _, _) in &case.fields {
            let errors = refusals(&[bad], &case.render(&[(path, "\"=bad\"".to_owned())]));
            let said: Vec<_> = errors.iter().map(at).collect();
            assert_eq!(
                said,
                [(
                    ErrorCode::ReferenceBroken,
                    None,
                    Some("parameters.bad.value")
                )],
                "{} {path}: {errors:#?}",
                case.what
            );
        }
    }
}

/// An expression where the form has no such field (a through-all pocket's `length`, a
/// plain head's `diameter`, a flat drill point's `angle`, three points' `distance`, a pitch
/// and height's `turns`) is refused by the reader at that path, as a number there is:
/// never kept to be dropped by the writer.
#[test]
fn an_expression_in_a_form_without_its_field_is_refused_as_a_number_there_is() {
    let k = r#"{"name": "k", "kind": "length", "value": 3}"#;
    let cases: [(String, String, &str); 5] = [
        (
            format!(
                r#"{{{T}, "type": "pocket", "base": "p0000001", "sketch": "s0000001", "extent": {{"type": "through_all", "reversed": false, "length": "=k"}}}}"#
            ),
            "\"length\": \"=k\"".to_owned(),
            "extent.length",
        ),
        (
            hole(
                "t0000001",
                "p0000001",
                "s0000002",
                "2",
                r#"{"type": "none", "diameter": "=k"}"#,
                &flat("5", false),
            ),
            "\"diameter\": \"=k\"".to_owned(),
            "head.diameter",
        ),
        (
            hole(
                "t0000001",
                "p0000001",
                "s0000002",
                "2",
                r#"{"type": "none"}"#,
                r#"{"type": "blind", "depth": 5, "drill_point": {"type": "flat", "angle": "=k"}, "reversed": false}"#,
            ),
            "\"angle\": \"=k\"".to_owned(),
            "extent.drill_point.angle",
        ),
        (
            format!(
                r#"{{{T}, "type": "plane", "method": {{"type": "three_points", "points": ["p0000001.pad.Vertex1", "p0000001.pad.Vertex2", "p0000001.pad.Vertex3"], "distance": "=k"}}, "reversed": false}}"#
            ),
            "\"distance\": \"=k\"".to_owned(),
            "method.distance",
        ),
        (
            format!(
                r#"{{{T}, "type": "helix", "sketch": "s0000001", "axis": "y_axis", "extent": {{"type": "pitch_height", "pitch": 5, "height": 20, "turns": "=k", "reversed": false}}, "hand": "right"}}"#
            ),
            "\"turns\": \"=k\"".to_owned(),
            "extent.turns",
        ),
    ];
    for (feature, needle, path) in cases {
        // The same with a number in the expression's place, for the reader's own words.
        let numbered = feature.replace(&needle, &needle.replace("\"=k\"", "1"));
        let base = [rect("s0000001"), pad10()];
        let with = |feature: &str| {
            let mut features = base.to_vec();
            features.push(feature.to_owned());
            text(&[k], &features)
        };
        let by_expression = read(with(&feature).as_bytes());
        let by_number = read(with(&numbered).as_bytes());
        let (Err(expression), Err(number)) = (&by_expression, &by_number) else {
            panic!("{path}: {by_expression:?} / {by_number:?}");
        };
        assert_eq!(
            (
                expression.code(),
                expression.feature(),
                expression.parameter()
            ),
            (number.code(), number.feature(), number.parameter()),
            "{path}"
        );
        assert_eq!(expression.parameter(), Some(path), "{expression:?}");
    }
}

/// An expression that doesn't read, holding quotes, backslashes, a newline, a NUL, and a
/// right-to-left override, is kept as given, written back as JSON that reads to it again,
/// refused at its field, and outlined on its feature's one line, escaped.
#[test]
fn an_unreadable_expression_of_hostile_characters_is_kept_written_and_outlined_escaped() {
    for raw in [
        r#""=\"""#,
        r#""=k \\ 2""#,
        r#""=k\n+ 1 mm""#,
        r#""=k\u0000""#,
        "\"=k\\u202e mm\"",
        "\"=\\ud83d\\ude00\"",
    ] {
        let features = vec![format!(
            r#"{{{T}, "type": "box", "position": [0, 0, 0], "length": {raw}, "width": 1, "height": 1}}"#
        )];
        let k = r#"{"name": "k", "kind": "length", "value": 3}"#;
        let document = doc(&[k], &features);
        let written = write(&document).unwrap();
        assert_eq!(read(written.as_bytes()).unwrap(), document, "{raw}");
        let errors = refusals(&[k], &features);
        assert_eq!(errors.len(), 1, "{raw}: {errors:#?}");
        assert_eq!(errors[0].parameter(), Some("length"), "{raw}");
        let outlined = outline(&document);
        let line = outlined
            .lines()
            .find(|line| line.starts_with("t0000001 "))
            .unwrap_or_else(|| panic!("{raw}: {outlined}"));
        assert!(line.contains("height 1"), "{raw}: {outlined}");
        assert!(
            !outlined.contains('\0') && !outlined.contains('\u{202e}'),
            "{raw}: {outlined:?}"
        );
    }
}

/// An expression of a megabyte of parentheses: read, refused by its length, and neither
/// overflowing a stack nor taking long, at the reader, the gate, the writer, or the
/// outline, on a thread of a quarter of a megabyte's stack. (It took 0.2 s of the thread's
/// CPU in a debug build on talos; CI's runners took three times as long for another of these
/// tests, and a cost quadratic in its length would take hours.)
#[test]
fn a_megabyte_of_open_parentheses_is_refused_by_its_length_promptly() {
    let huge = format!("\"={}1 mm\"", "(".repeat(1 << 20));
    let features = vec![format!(
        r#"{{{T}, "type": "box", "position": [0, 0, 0], "length": {huge}, "width": 1, "height": 1}}"#
    )];
    let thread = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || {
            let start = cpu_time::ThreadTime::now();
            let document = doc(&[], &features);
            let errors = refusals(&[], &features);
            let written = write(&document).unwrap();
            let outlined = outline(&document);
            (errors, written.len(), outlined.len(), start.elapsed())
        })
        .unwrap();
    let (errors, written, outlined, spent) = thread.join().unwrap();
    assert!(spent <= Duration::from_secs(3), "took {spent:?} of CPU");
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].parameter(), Some("length"));
    assert!(
        errors[0]
            .message()
            .contains("more than the 1000 an expression may be"),
        "{}",
        &errors[0].message()[errors[0].message().len().saturating_sub(200)..]
    );
    assert!(written > 1 << 20 && outlined > 1 << 20);
}

/// The parameters box `i`'s field `j` reads, over `n`: `p{(7i + j) % n}`, its value, and
/// three more each added and taken away.
fn reads(i: usize, j: usize, n: usize) -> [usize; 4] {
    let a = (i * 7 + j) % n;
    [a, (a + 101) % n, (a + 202) % n, (a + 303) % n]
}

/// 2,000 boxes whose six fields each read `p{a} + p{b} - p{b} + p{c} - p{c} + p{d} - p{d}`
/// ([`reads`]), over `n` length parameters `p0`, `p1`, … valued 1, 2, …; and the same with
/// `p3` edited to 44.
fn boxes_over(n: usize) -> (Document, Document) {
    let parameters: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"name": "p{i}", "kind": "length", "value": {}}}"#,
                i + 1
            )
        })
        .collect();
    let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
    let features: Vec<String> = (0..2000)
        .map(|i| {
            let p = |j: usize| {
                let [a, b, c, d] = reads(i, j, n);
                format!("\"=p{a} + p{b} - p{b} + p{c} - p{c} + p{d} - p{d}\"")
            };
            format!(
                r#"{{"id": "b{i:07}", "type": "box", "v": 1, "name": "B", "position": [{}, {}, {}], "length": {}, "width": {}, "height": {}}}"#,
                p(0),
                p(1),
                p(2),
                p(3),
                p(4),
                p(5)
            )
        })
        .collect();
    let before = doc(&parameters, &features);
    let mut edited = parameters.clone();
    edited[3] = r#"{"name": "p3", "kind": "length", "value": 44}"#;
    let after = doc(&edited, &features);
    (before, after)
}

/// The boxes over `n` parameters gated, outlined, and reached, and the least of three
/// runs' CPU time.
fn gated_outlined_and_reached(n: usize) -> ((Checked, String, usize), Duration) {
    let (before, after) = boxes_over(n);
    let mut least = None;
    let mut out = None;
    for _ in 0..3 {
        let (before, after) = (before.clone(), after.clone());
        let (done, spent) = crate::within::spending(Duration::from_secs(120), move || {
            let checked =
                Checked::new(before.clone()).unwrap_or_else(|e| panic!("{:#?}", e.errors()));
            let outlined = outline(&before);
            let reached = net_reach(Before::Read(&before), &Default::default(), &after).len();
            (checked, outlined, reached)
        });
        least = Some(least.map_or(spent, |l: Duration| l.min(spent)));
        out = Some(done);
    }
    (out.unwrap(), least.unwrap())
}

/// Thousands of features each reading the parameters through every field: the gate, the
/// outline, and an edit's reach each find a name an expression reads among the parameters
/// by its name, not by a walk of the list, so a thousand parameters cost them little more
/// than ten. The least of three runs' CPU time over a thousand was 1.1 to 1.25 times that
/// over ten on talos, and 12 times with each name found by a walk (the scope's `value` and
/// the gate's check of a name both walking the list), so the bound is 3: a ratio of one
/// machine's two times, which holds whatever the machine's speed.
#[test]
fn two_thousand_boxes_reading_a_thousand_parameters_are_gated_outlined_and_reached_promptly() {
    let (_, ten) = gated_outlined_and_reached(10);
    let ((checked, outlined, reached), thousand) = gated_outlined_and_reached(1000);
    assert!(
        thousand <= ten * 3,
        "over 1,000 parameters {thousand:?}, over 10 {ten:?}"
    );
    let want = (0..2000usize)
        .filter(|&i| (0..6).any(|j| reads(i, j, 1000)[0] == 3))
        .count();
    assert_eq!(reached, want);
    assert_eq!(checked.document().features.len(), 2000);
    assert!(!outlined.contains("(?)"));
}

/// The robustness review's proof (#749, round 1): 2,000 boxes whose every field reads a
/// name none of a thousand parameters has, each name as long as theirs. Each refusal's
/// candidates are found among every name only where it's listed, and reach and the
/// outline, which list none, never find them: before, every such name was measured
/// against every parameter's on each gate, outline, and reach (in round 1's larger proof,
/// 8.8 s to gate 18,000 of them in a release build, against 0.11 s for known names). This
/// document's 12,000 took 1.7 s of the thread's CPU in a debug build on talos; CI's runners
/// took three times as long for another of these tests.
#[test]
fn two_thousand_boxes_reading_names_no_parameter_has_are_gated_outlined_and_reached_promptly() {
    let pad = "x".repeat(56);
    let parameters: Vec<String> = (0..1000)
        .map(|i| {
            format!(
                r#"{{"name": "q{pad}{i:07}", "kind": "length", "value": {}}}"#,
                i + 1
            )
        })
        .collect();
    let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
    let features: Vec<String> = (0..2000)
        .map(|i| {
            let z = |j: usize| format!("\"=z{pad}{:07}\"", (i * 7 + j) % 1000);
            format!(
                r#"{{"id": "b{i:07}", "type": "box", "v": 1, "name": "B", "position": [{}, {}, {}], "length": {}, "width": {}, "height": {}}}"#,
                z(0),
                z(1),
                z(2),
                z(3),
                z(4),
                z(5)
            )
        })
        .collect();
    let before = doc(&parameters, &features);
    let mut edited = parameters.clone();
    let renamed = format!(r#"{{"name": "q{pad}0000003", "kind": "length", "value": 44}}"#);
    edited[3] = &renamed;
    let after = doc(&edited, &features);
    let (refused, outlined, reached) = within(Duration::from_secs(10), move || {
        let refused = validate(&before).unwrap_err();
        let outlined = outline(&before);
        let reached = net_reach(Before::Read(&before), &Default::default(), &after);
        (refused, outlined, reached)
    });
    // Every field refused, the first listed with its candidates; nothing has a value, so
    // nothing is reached and every value is unknown.
    assert_eq!(refused.total(), 12_000);
    assert_eq!(refused.errors()[0].code(), ErrorCode::ReferenceBroken);
    assert!(reached.is_empty(), "{reached:?}");
    assert_eq!(outlined.matches("(?)").count(), 12_000);
}

// Counts, units, and angles at their edges.

fn ring(angle: &str, count: &str) -> Vec<String> {
    vec![
        rect("s0000001"),
        pad10(),
        format!(
            r#"{{{T}, "type": "polar_pattern", "base": "p0000001", "copies": {{"type": "solid"}}, "axis": "z", "reversed": false, "distribution": {{"type": "extent", "angle": {angle}}}, "count": {count}, "skip": []}}"#
        ),
    ]
}

fn ring_of(checked: &Checked) -> (Angle, u32) {
    match &checked.document().features[2].operation {
        Operation::PolarPattern {
            distribution: PolarDistribution::Extent { angle },
            count,
            ..
        } => (*angle, *count),
        other => panic!("{other:?}"),
    }
}

/// 0.1 × 3 × 10 is 3.0000000000000004 in f64: no whole count, and never rounded to one
/// (section 2.7: `round` is the user's to write); 0.5 + 0.5 is 1 exactly.
#[test]
fn a_count_a_hair_off_whole_is_refused_and_one_exactly_whole_taken() {
    let errors = refusals(&[], &ring("360", "\"=0.1 * 3 * 10\""));
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(at(&errors[0]).2, Some("count"));
    assert!(
        errors[0].message().contains("is a count: a whole number"),
        "{}",
        errors[0].message()
    );
    let taken = checked(&[], &ring("360", "\"=0.5 + 0.5\""), "1");
    assert_eq!(ring_of(&taken).1, 1);
}

/// A count past the pattern's cap, and one past what a count holds, each refused once at
/// the count with the expression's cause, after the cap's own where the cap refuses it
/// (section 4.3, Fable's ruling of 2026-12-19); and the count 2^32 - 1 exactly, at the
/// cap's.
#[test]
fn a_count_past_the_cap_or_the_integer_is_refused_once_with_its_cause() {
    let one = r#"{"name": "one", "kind": "number", "value": 1}"#;
    let cap = "the cap is fixed in the format, counting the original and every instance skipped, so a document means the same on every machine";
    for (count, cause) in [
        (
            "\"=1000 + one\"",
            Some(format!("{cap}; \"=1000 + one\" is 1001, from one = 1")),
        ),
        (
            "\"=2 ^ 32 - one\"",
            Some(format!(
                "{cap}; \"=2 ^ 32 - one\" is 4294967295, from one = 1"
            )),
        ),
        ("\"=2 ^ 32 * one\"", None),
        ("\"=2 ^ 70 * one\"", None),
    ] {
        let errors = refusals(&[one], &ring("360", count));
        assert_eq!(errors.len(), 1, "{count}: {errors:#?}");
        assert_eq!(
            (errors[0].feature(), errors[0].parameter()),
            (Some("t0000001"), Some("count")),
            "{count}"
        );
        let said = errors[0].cause().unwrap_or_default();
        match cause {
            Some(cause) => assert_eq!(said, cause, "{count}"),
            // Past what a count holds: the expression's refusal, its cause the expression's
            // alone.
            None => assert!(
                said.starts_with(&format!("{count} is ")) && said.ends_with(", from one = 1"),
                "{count}: {said}"
            ),
        }
    }
}

/// A length's units convert exactly to nanometres: 1 in is 25.4 mm, 2.5 cm 25 mm, 0.001 m
/// 1 mm; and an angle given in radians, π rad, is 180° to the nanodegree.
#[test]
fn units_convert_to_the_fields_exact_value() {
    for (expression, nm) in [
        ("\"=1 in\"", 25_400_000),
        ("\"=2.5 cm\"", 25_000_000),
        ("\"=0.001 m\"", 1_000_000),
    ] {
        let features = vec![
            rect("s0000001"),
            pad(
                "t0000001",
                None,
                "s0000001",
                &format!(r#"{{"type": "one_side", "length": {expression}, "reversed": false}}"#),
            ),
        ];
        let passed = checked(&[], &features, expression);
        let Operation::Pad { extent, .. } = &passed.document().features[1].operation else {
            panic!();
        };
        assert_eq!(
            format!("{extent:?}"),
            format!(
                "{:?}",
                silico_core::document::PadExtent::OneSide {
                    length: Length::from_nm(nm),
                    reversed: false
                }
            ),
            "{expression}"
        );
    }
    let taken = checked(&[], &ring("\"=pi * 1 rad\"", "3"), "pi rad");
    assert_eq!(ring_of(&taken).0, Angle::from_ndeg(180_000_000_000));
}

/// A proportion of a third rounds to billionths, 0.333333333; one past 1 is refused at its
/// field with the expression's cause.
#[test]
fn a_proportion_of_a_third_rounds_to_billionths_and_one_past_1_is_refused_with_its_cause() {
    let plane = |at: &str| {
        vec![
            rect("s0000001"),
            pad10(),
            format!(
                r#"{{{T}, "type": "plane", "method": {{"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": {at}}}, "reversed": false}}"#
            ),
        ]
    };
    let passed = checked(&[], &plane("\"=1 / 3\""), "1/3");
    let Operation::Plane {
        method: PlaneMethod::NormalToEdge { at, .. },
        ..
    } = &passed.document().features[2].operation
    else {
        panic!();
    };
    assert_eq!(*at, Proportion::from_billionths(333_333_333));
    let errors = refusals(&[], &plane("\"=1 + 1 / 1000000000\""));
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(errors[0].parameter(), Some("method.at"));
    // It reads no parameter: no cause (section 4.3), its value in the range's `got`.
    assert_eq!(errors[0].cause(), None);
    assert!(
        errors[0].message().contains("1.000000001"),
        "{}",
        errors[0].message()
    );
}

/// A length past what a field's nanometres can hold (about 9.2e12 mm) is refused as beyond
/// what the field can hold, before its range, both ways.
#[test]
fn a_length_past_the_fields_integer_is_beyond_what_it_can_hold_both_ways() {
    for expression in ["\"=1e13 mm\"", "\"=-1e13 mm\"", "\"=10 ^ 300 * 1 mm\""] {
        let features = vec![format!(
            r#"{{{T}, "type": "box", "position": [{expression}, 0, 0], "length": 1, "width": 1, "height": 1}}"#
        )];
        let errors = refusals(&[], &features);
        assert_eq!(errors.len(), 1, "{expression}: {errors:#?}");
        assert_eq!(errors[0].parameter(), Some("position.0"));
        assert!(
            errors[0]
                .message()
                .ends_with("beyond what position.0 can hold"),
            "{expression}: {}",
            errors[0].message()
        );
    }
}

// What an edit reaches, with features moved and IDs repeated.

/// A parameter's edit reaches a reader moved to another place in the same edit, and the
/// first of two features sharing an ID is compared with the first: never another's
/// values.
#[test]
fn a_parameters_edit_reaches_a_reader_moved_in_the_same_edit() {
    let w = |v: &str| format!(r#"{{"name": "w", "kind": "length", "value": {v}}}"#);
    let boxed = |id: &str, length: &str| {
        format!(
            r#"{{"id": "{id}", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": {length}, "width": 1, "height": 1}}"#
        )
    };
    let before = doc(
        &[&w("10")],
        &[boxed("a0000001", "\"=w\""), boxed("b0000001", "10")],
    );
    // Swapped, and w 10 → 11: a reads w; b, still 10, is reached by nothing.
    let after = doc(
        &[&w("11")],
        &[boxed("b0000001", "10"), boxed("a0000001", "\"=w\"")],
    );
    let reached: Vec<_> = net_reach(Before::Read(&before), &Default::default(), &after)
        .into_iter()
        .collect();
    assert_eq!(reached, [id("a0000001")]);
    // Swapped alone, w the same: b is now where a was, but no value of either changed.
    let after = doc(
        &[&w("10")],
        &[boxed("b0000001", "10"), boxed("a0000001", "\"=w\"")],
    );
    let reached: Vec<_> = net_reach(Before::Read(&before), &Default::default(), &after)
        .into_iter()
        .collect();
    assert!(reached.is_empty(), "{reached:?}");
}

// Over the commands.

/// A block `=w` long, w 40, 20 × 10, on one line.
const BLOCK_W: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "w", "kind": "length", "value": 40}], "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": "=w", "width": 20, "height": 10}]}"#;

struct Opened {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
    path: PathBuf,
}

fn opened(text: &str) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let solver = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("a.silico");
    std::fs::write(&path, text).unwrap();
    let id = answer(sessions.open(&path, false)).session.unwrap().id;
    Opened {
        _dir: dir,
        sessions,
        id,
        path,
    }
}

impl Opened {
    fn revision(&self) -> Revision {
        self.sessions.status(&self.id).session.unwrap().revision
    }

    fn file(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap()
    }
}

fn node(text: &str) -> Node {
    document::json::read(text.as_bytes()).unwrap()
}

/// `set_field` of a position's one item, and of the position whole, to expressions: each
/// written in place; an expression that doesn't read refused at its field with nothing
/// written; and the next edit taken as if it hadn't been tried.
#[test]
fn set_field_of_a_positions_item_and_whole_takes_expressions_and_survives_a_refusal() {
    let f = opened(BLOCK_W);
    answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        id("k7f2qx3m"),
        "position.1".to_owned(),
        node(r#""=w / 4""#),
    ))
    .result
    .unwrap();
    assert!(
        f.file().contains(r#""position": [0, "=w / 4", 0]"#),
        "{}",
        f.file()
    );
    answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        id("k7f2qx3m"),
        "position".to_owned(),
        node(r#"["=-w", 1, "=w*2"]"#),
    ))
    .result
    .unwrap();
    assert!(
        f.file().contains(r#""position": ["=-w", 1, "=w * 2"]"#),
        "{}",
        f.file()
    );
    let saved = f.file();
    let revision = f.revision();
    for bad in [r#""=""#, r#""=w +""#, r#""=widht""#, r#""=w * w""#] {
        let refused = answer(f.sessions.set_field(
            &f.id,
            f.revision(),
            id("k7f2qx3m"),
            "height".to_owned(),
            node(bad),
        ));
        let problems = refused.result.unwrap_err();
        assert_eq!(problems.total(), 1, "{bad}: {:#?}", problems.errors());
        assert_eq!(problems.errors()[0].parameter(), Some("height"), "{bad}");
        assert_eq!(f.file(), saved, "{bad}");
        assert_eq!(f.revision(), revision, "{bad}");
    }
    answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        id("k7f2qx3m"),
        "height".to_owned(),
        node(r#""=w / 8""#),
    ))
    .result
    .unwrap();
    assert!(f.file().contains(r#""height": "=w / 8""#), "{}", f.file());
}

/// `add_feature` of a feature whose fields are expressions: added, written as given in
/// canonical form, and its fields refused where an expression has the wrong kind.
#[test]
fn add_feature_takes_expressions_and_refuses_one_of_the_wrong_kind_at_its_field() {
    let f = opened(BLOCK_W);
    answer(f.sessions.add_feature(
        &f.id,
        f.revision(),
        None,
        node(
            r#"{"id": "c0000001", "type": "cylinder", "v": 1, "name": "Pin", "position": ["=w+1mm", 0, 0], "radius": "=w/8", "height": "=w"}"#,
        ),
    ))
    .result
    .unwrap();
    let file = f.file();
    for written in [
        r#""position": ["=w + 1 mm", 0, 0],"#,
        r#""radius": "=w / 8","#,
        r#""height": "=w","#,
        // Its fingerprint as measured from the values: a cylinder 5 mm in radius and 40
        // mm high, centred 41 mm along x.
        r#""center": [41, 0, 20], "bbox": [36, -5, 0, 46, 5, 40]"#,
    ] {
        assert!(file.contains(written), "{written}: {file}");
    }
    let refused = answer(f.sessions.add_feature(
        &f.id,
        f.revision(),
        None,
        node(
            r#"{"id": "c0000002", "type": "cylinder", "v": 1, "name": "Pin", "position": [0, 0, 0], "radius": "=30 deg", "height": "=w"}"#,
        ),
    ));
    let problems = refused.result.unwrap_err();
    assert_eq!(problems.total(), 1, "{:#?}", problems.errors());
    assert_eq!(
        (
            problems.errors()[0].feature(),
            problems.errors()[0].parameter()
        ),
        (Some("c0000002"), Some("radius"))
    );
    assert_eq!(f.file(), file);
}

/// An expression where the document takes none and section 3.2 lists none (a feature's
/// `v`, a sketch's stored coordinate) is refused by the reader at that member, never read
/// as 0 nor kept.
#[test]
fn an_expression_where_no_field_takes_one_is_refused_at_its_member() {
    let k = r#"{"name": "k", "kind": "length", "value": 3}"#;
    let sketch = rect("s0000001");
    let point = r#"{"id": "pa000001", "x": 0,"#;
    assert!(sketch.contains(point), "{sketch}");
    for (features, member) in [
        (
            vec![block("k7f2qx3m").replace(r#""v": 1"#, r#""v": "=k""#)],
            "v",
        ),
        (
            vec![sketch.replace(point, r#"{"id": "pa000001", "x": "=k","#)],
            "x",
        ),
    ] {
        let text = text(&[k], &features);
        let error = match read(text.as_bytes()) {
            Err(error) => error,
            Ok(document) => panic!("{member}: {document:?}"),
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert!(
            error.parameter().is_some_and(|p| p.ends_with(member)),
            "{member}: {error:?}"
        );
    }
}
