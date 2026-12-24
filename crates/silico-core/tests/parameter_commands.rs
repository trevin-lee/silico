//! M7.5: the parameter commands (docs/design/m7.0-parameters.md, sections 6.1 to 6.3), called
//! by name as a transport calls them, on the fakes: each example of theirs answered byte for
//! byte and held to its snapshot; every refusal in the design's words, where it's said to be;
//! what a rename rewrites and what it leaves; a removal's every reader; and a field's
//! expression set and replaced. Every expected value is worked by hand from the design and
//! from the document below.

use std::path::PathBuf;
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::parameters::{
    AddParameterRequest, ParametersRequest, RemoveParameterRequest, RenameParameterRequest,
    SetParameterRequest,
};
use silico_core::command::wire::{Json, Layout, ToWire, write as wire};
use silico_core::command::{CheckModel, Problems, RebuildState, SessionId, Sessions};
use silico_core::document::json::{self, Node, Value};
use silico_core::document::{MAX_PARAMETERS, NamingScheme, read, write};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use tempfile::TempDir;

use crate::calls;
use crate::example::committed;
use crate::sessions::answer;

/// Section 3.1's parameters.
const PARAMETERS: [&str; 6] = [
    r#"{"name": "thickness", "kind": "length", "value": 5}"#,
    r#"{"name": "width", "kind": "length", "value": 40, "note": "Along y"}"#,
    r#"{"name": "pitch", "kind": "length", "value": 16}"#,
    r#"{"name": "hole_d", "kind": "length", "value": 5.5, "note": "M5 clearance, ISO 273 medium"}"#,
    r#"{"name": "hole_y", "kind": "length", "value": "=(width - pitch) / 2"}"#,
    r#"{"name": "holes", "kind": "number", "value": 2}"#,
];

/// A 60 × 5 rectangle on XZ, padded by `=width`; and the sketch of two holes, 48 along x, the
/// first `=hole_y` up and `=hole_d` across, the second `=pitch` above it.
const FEATURES: &str = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Profile", "plane": "xz", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 60, "y": 0, "construction": false}, {"id": "pa000003", "x": 60, "y": 5, "construction": false}, {"id": "pa000004", "x": 0, "y": 5, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []}, {"id": "p0000001", "type": "pad", "v": 1, "name": "Plate", "sketch": "s0000001", "extent": {"type": "one_side", "length": "=width", "reversed": true}}, {"id": "s0000002", "type": "sketch", "v": 1, "name": "Holes", "plane": "xy", "points": [{"id": "pb000001", "x": 48, "y": 12, "construction": false}, {"id": "pb000002", "x": 48, "y": 28, "construction": false}], "lines": [], "circles": [{"id": "cb000001", "center": "pb000001", "radius": 2.75, "construction": false}, {"id": "cb000002", "center": "pb000002", "radius": 2.75, "construction": false}], "arcs": [], "constraints": [{"id": "kb000001", "type": "diameter", "curve": "cb000001", "value": "=hole_d", "driving": true}, {"id": "kb000002", "type": "equal", "a": "cb000001", "b": "cb000002"}, {"id": "kb000003", "type": "distance_x", "a": "origin", "b": "pb000001", "value": 48, "driving": true}, {"id": "kb000004", "type": "distance_y", "a": "origin", "b": "pb000001", "value": "=hole_y", "driving": true}, {"id": "kb000005", "type": "distance_x", "a": "origin", "b": "pb000002", "value": 48, "driving": true}, {"id": "kb000006", "type": "distance_y", "a": "pb000001", "b": "pb000002", "value": "=pitch", "driving": true}]}"#;

/// A document of `parameters` and `features`, each as written.
fn text(parameters: &[&str], features: &str) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "parameters": [{}], "features": [{features}]}}"#,
        NamingScheme::NUMBER,
        parameters.join(", ")
    )
}

/// A length parameter `name` of `value`, as JSON writes it.
fn length(name: &str, value: &str) -> String {
    format!(r#"{{"name": "{name}", "kind": "length", "value": {value}}}"#)
}

fn number(name: &str, value: &str) -> String {
    format!(r#"{{"name": "{name}", "kind": "number", "value": {value}}}"#)
}

struct Opened {
    _dir: TempDir,
    kernel: Arc<FakeKernel>,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
    path: PathBuf,
}

/// The document of the examples, open as `s1`.
fn plate() -> Opened {
    opened(&text(&PARAMETERS, FEATURES))
}

fn opened(text: &str) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let solver = FakeSketches::new();
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sessions = Sessions::with_stand_ins(
        Arc::clone(&kernel),
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("a.silico");
    // As a save writes it, so an edit's text can be compared with it; one that doesn't read,
    // as given.
    let text = read(text.as_bytes())
        .map(|document| write(&document).unwrap())
        .unwrap_or_else(|_| text.to_owned());
    std::fs::write(&path, text).unwrap();
    let id = answer(sessions.open(&path, false)).session.unwrap().id;
    assert_eq!(id.to_string(), "s1");
    Opened {
        _dir: dir,
        kernel,
        sessions,
        id,
        path,
    }
}

/// `node`'s member `key`.
fn member<'a>(node: &'a Node, key: &str) -> &'a Node {
    let Value::Object(members) = &node.value else {
        panic!("not an object: {node:?}");
    };
    &members
        .iter()
        .find(|m| m.key == key)
        .unwrap_or_else(|| panic!("no {key}"))
        .value
}

/// `node` as a committed file writes it, its keys in the order they came.
fn canonical(node: &Node) -> String {
    wire(&Json::node(node), Layout::Canonical).unwrap() + "\n"
}

/// The refusals of an answer: how many, and the listed ones, each as an example writes it.
struct Refused {
    total: u64,
    errors: Vec<String>,
}

impl Refused {
    /// Each error's feature, path, and message.
    fn said(&self) -> Vec<(Option<String>, String, String)> {
        self.errors
            .iter()
            .map(|error| {
                let e: serde_json::Value = serde_json::from_str(error).unwrap();
                (
                    e["feature"].as_str().map(str::to_owned),
                    e["parameter"].as_str().unwrap_or("").to_owned(),
                    e["message"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    /// The one error, as an example writes it.
    fn one(self) -> String {
        assert_eq!(self.total, 1, "{:?}", self.errors);
        self.errors.into_iter().next().unwrap()
    }
}

impl Opened {
    /// The command `name` called on `request`: its result, as an example writes it, or its
    /// refusals.
    fn call(&self, name: &str, request: &str) -> Result<String, Refused> {
        let answered = calls::call(&self.sessions, name, request);
        let envelope = json::read(answered.text.as_bytes()).unwrap();
        if answered.ok {
            return Ok(canonical(member(&envelope, "result")));
        }
        let Value::Array(errors) = &member(&envelope, "errors").value else {
            panic!("{}", answered.text);
        };
        let Value::Number(total) = &member(&envelope, "total").value else {
            panic!("{}", answered.text);
        };
        Err(Refused {
            total: total.parse().unwrap(),
            errors: errors.iter().map(canonical).collect(),
        })
    }

    fn ok(&self, name: &str, request: &str) -> String {
        self.call(name, request)
            .unwrap_or_else(|refused| panic!("{name}: {:?}", refused.errors))
    }

    fn refused(&self, name: &str, request: &str) -> Refused {
        match self.call(name, request) {
            Ok(result) => panic!("{name} ran: {result}"),
            Err(refused) => refused,
        }
    }

    fn begin(&self) {
        self.ok("begin", r#"{"session": "s1"}"#);
    }

    fn revision(&self) -> u64 {
        self.sessions
            .status(&self.id)
            .session
            .unwrap()
            .revision
            .number()
    }

    /// The edit `name`, `fields` (each `"key": value`) its request's after the session and
    /// the revision, which is the session's now.
    fn edit(&self, name: &str, fields: &str) -> Result<String, Refused> {
        self.call(
            name,
            &format!(
                r#"{{"session": "s1", "revision": {}, {fields}}}"#,
                self.revision()
            ),
        )
    }

    fn edited(&self, name: &str, fields: &str) -> serde_json::Value {
        let result = self
            .edit(name, fields)
            .unwrap_or_else(|refused| panic!("{name} {fields}: {:?}", refused.errors));
        serde_json::from_str(&result).unwrap()
    }

    fn edit_refused(&self, name: &str, fields: &str) -> Refused {
        match self.edit(name, fields) {
            Ok(result) => panic!("{name} {fields} ran: {result}"),
            Err(refused) => refused,
        }
    }

    /// The document as the session holds it.
    fn text(&self) -> String {
        answer(self.sessions.text(&self.id, None))
            .result
            .unwrap()
            .text
    }

    /// `parameters` of the current model, each by name.
    fn parameters(&self) -> serde_json::Value {
        let read = self.ok("parameters", r#"{"session": "s1", "model": "current"}"#);
        serde_json::from_str::<serde_json::Value>(&read).unwrap()["parameters"].clone()
    }

    fn parameter(&self, name: &str) -> serde_json::Value {
        self.parameters()
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .unwrap_or_else(|| panic!("no parameter {name}"))
            .clone()
    }

    fn outline(&self) -> String {
        answer(self.sessions.outline(&self.id))
            .result
            .unwrap()
            .outline
    }

    fn file(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap()
    }
}

fn example(name: &str) -> String {
    committed(&format!("commands/examples/{name}.json"))
}

/// Panics unless `text` holds to `part` of the snapshot of `command`.
fn holds(command: &str, part: &str, text: &str) {
    let snapshot: serde_json::Value =
        serde_json::from_str(&committed(&format!("commands/{command}.json"))).unwrap();
    let validator = jsonschema::validator_for(&snapshot[part]).unwrap();
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{command} {part}: {errors:?}: {text}");
}

fn readers(value: &serde_json::Value) -> Vec<(Option<&str>, &str)> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["feature"].as_str(), r["field"].as_str().unwrap()))
        .collect()
}

// The examples.

#[test]
fn each_request_example_is_read_and_written_back_byte_for_byte_and_holds_to_its_schema() {
    fn back<T: ToWire>(name: &str, read: fn(&Node) -> Result<T, Problems>) {
        let text = example(&format!("{name}/request"));
        let request = read(&json::read(text.as_bytes()).unwrap()).unwrap();
        assert_eq!(
            wire(&request.to_wire(), Layout::Canonical).unwrap() + "\n",
            text
        );
        holds(name, "request", &text);
    }
    back("parameters", ParametersRequest::read);
    back("add_parameter", AddParameterRequest::read);
    back("set_parameter", SetParameterRequest::read);
    back("rename_parameter", RenameParameterRequest::read);
    back("remove_parameter", RemoveParameterRequest::read);
}

#[test]
fn a_request_missing_a_field_or_with_one_more_is_refused_naming_it() {
    let f = plate();
    for (name, whole) in [
        ("parameters", r#"{"session": "s1", "model": "current"}"#),
        (
            "add_parameter",
            r#"{"session": "s1", "revision": 1, "parameter": {}, "before": null}"#,
        ),
        (
            "set_parameter",
            r#"{"session": "s1", "revision": 1, "parameter": "width", "field": "value", "value": 1}"#,
        ),
        (
            "rename_parameter",
            r#"{"session": "s1", "revision": 1, "parameter": "width", "to": "w"}"#,
        ),
        (
            "remove_parameter",
            r#"{"session": "s1", "revision": 1, "parameter": "holes"}"#,
        ),
    ] {
        let whole: serde_json::Value = serde_json::from_str(whole).unwrap();
        for key in whole.as_object().unwrap().keys() {
            let mut less = whole.clone();
            less.as_object_mut().unwrap().remove(key);
            let refused = f.refused(name, &less.to_string());
            assert_eq!(refused.said()[0].1, *key, "{name}");
            assert_eq!(refused.total, 1, "{name} {key}");
            let mut wrong = whole.clone();
            wrong[key] = serde_json::json!([true]);
            // Any JSON is a value to be read as the parameter's.
            if key != "value" {
                assert_eq!(f.refused(name, &wrong.to_string()).said()[0].1, *key);
            }
        }
        let mut more = whole.clone();
        more["wait"] = serde_json::json!(true);
        assert_eq!(f.refused(name, &more.to_string()).said()[0].1, "wait");
    }
    assert_eq!(f.revision(), 1);
}

#[test]
fn each_commands_example_is_answered_byte_for_byte() {
    for (name, request, result) in [
        ("parameters", "request", "result"),
        ("add_parameter", "request", "result"),
        ("set_parameter", "request", "result"),
        ("rename_parameter", "request", "result"),
        ("remove_parameter", "request", "result"),
    ] {
        // Each on the document as opened, at revision 1, inside a transaction.
        let f = plate();
        f.begin();
        let answered = f.ok(name, &example(&format!("{name}/{request}")));
        assert_eq!(answered, example(&format!("{name}/{result}")), "{name}");
        holds(name, "result", &answered);
    }
}

#[test]
fn the_designs_entries_are_the_examples_own() {
    // Section 6.1's block: `width` and `hole_y` as the example has them.
    let design = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/m7.0-parameters.md"),
    )
    .unwrap();
    let section = design.split("### 6.1 `parameters`").nth(1).unwrap();
    let block = section.split("```json\n").nth(1).unwrap();
    let block = block.split("```").next().unwrap();
    let result = example("parameters/result");
    let shown: serde_json::Value = serde_json::from_str(block).unwrap();
    assert_eq!(shown["parameters"].as_array().unwrap().len(), 2);
    let entries = block
        .strip_prefix("{\n  \"parameters\": [\n")
        .unwrap()
        .strip_suffix("\n  ]\n}\n")
        .unwrap();
    for entry in entries.split_inclusive("\n    }") {
        let entry = entry.trim_start_matches(",\n");
        assert!(result.contains(entry), "{entry}");
    }
}

#[test]
fn each_refusals_example_is_the_commands_own_and_changes_nothing() {
    let f = plate();
    f.begin();
    let before = f.text();
    for (name, fields, example_name) in [
        (
            "add_parameter",
            r#""parameter": {"name": "Width", "kind": "length", "value": 1}, "before": null"#,
            "refused-case-twin",
        ),
        (
            "set_parameter",
            r#""parameter": "width", "field": "kind", "value": "angle""#,
            "refused-kind",
        ),
        (
            "set_parameter",
            r#""parameter": "widht", "field": "value", "value": 1"#,
            "refused-no-parameter",
        ),
        (
            "rename_parameter",
            r#""parameter": "pitch", "to": "width""#,
            "refused-taken",
        ),
        (
            "rename_parameter",
            r#""parameter": "pitch", "to": "e""#,
            "refused-reserved",
        ),
    ] {
        let refused = f.edit_refused(name, fields).one();
        assert_eq!(refused, example(&format!("{name}/{example_name}")));
    }
    // A removal in use: the lead, then each reader.
    let refused = f.edit_refused("remove_parameter", r#""parameter": "pitch""#);
    assert_eq!(refused.total, 3);
    assert_eq!(
        refused.errors,
        [
            "refused-in-use",
            "refused-in-use-parameter",
            "refused-in-use-field"
        ]
        .map(|name| example(&format!("remove_parameter/{name}")))
    );
    assert_eq!((f.text(), f.revision()), (before, 1));
}

// `parameters`.

#[test]
fn a_document_the_gate_refuses_is_answered_each_parameters_own_problem_beside_it() {
    // `hole_y` reads a name no parameter has; `margin` reads only `hole_y`, so it has no
    // value and no problem of its own.
    let parameters = [
        length("width", "40"),
        length("pitch", "16"),
        length("hole_y", r#""=(widht - pitch) / 2""#),
        length("margin", r#""=hole_y - 2.75""#),
    ];
    let f = opened(&text(&parameters.each_ref().map(String::as_str), ""));
    for model in ["current", "published"] {
        let read = f.ok(
            "parameters",
            &format!(r#"{{"session": "s1", "model": "{model}"}}"#),
        );
        assert_eq!(read, example("parameters/result-refused-document"));
        holds("parameters", "result", &read);
    }
    // An edit of it is refused, as every typed edit of such a document is: `replace_text`
    // mends it.
    let refused = f.edit_refused(
        "set_parameter",
        r#""parameter": "hole_y", "field": "value", "value": 12"#,
    );
    assert_eq!(
        refused.said()[0].2,
        "session s1's document is one the gate refuses, so only replace_text edits it"
    );
    // Text that doesn't read as a document is refused in the reader's words.
    let unread = opened("{");
    let refused = unread.refused("parameters", r#"{"session": "s1", "model": "current"}"#);
    assert!(refused.one().contains("the document isn't valid JSON"));
}

#[test]
fn an_expression_no_expression_may_be_is_read_as_held_and_holds_to_the_schema() {
    // One past the most bytes (200 · 8 + 5 = 1,605 after its `=`), and one that ends too soon:
    // the document reads, the gate refuses both, and the read that mends them gives them.
    let long = format!("={}width", "width + ".repeat(200));
    let parameters = [
        length("width", "40"),
        length("long", &format!("\"{long}\"")),
        length("short", r#""=(""#),
    ];
    let f = opened(&text(&parameters.each_ref().map(String::as_str), ""));
    let read = f.ok("parameters", r#"{"session": "s1", "model": "current"}"#);
    holds("parameters", "result", &read);
    let read = f.parameters();
    assert_eq!(read[1]["expression"], long);
    assert_eq!(read[2]["expression"], "=(");
    for (at, path) in [(1, "parameters.long.value"), (2, "parameters.short.value")] {
        assert_eq!(read[at]["value"], serde_json::Value::Null);
        assert_eq!(read[at]["problem"]["parameter"], path);
    }
}

#[test]
fn each_problem_is_the_parameters_first_and_a_cycle_is_told_once() {
    let parameters = [
        // Two problems: a reserved name, and an expression that doesn't read.
        length("e", r#""=(""#),
        length("a", r#""=b""#),
        length("b", r#""=a""#),
        length("after", r#""=a + 1""#),
        length("twice", "1"),
        length("twice", "2"),
        length("reads", r#""=twice""#),
    ];
    let f = opened(&text(&parameters.each_ref().map(String::as_str), ""));
    let read = f.parameters();
    let said: Vec<(&str, Option<f64>, Option<&str>)> = read
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["name"].as_str().unwrap(),
                p["value"].as_f64(),
                p["problem"]["parameter"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        said,
        [
            ("e", None, Some("parameters.e.name")),
            ("a", None, Some("parameters.a.value")),
            ("b", None, None),
            ("after", None, None),
            ("twice", Some(1.0), None),
            ("twice", Some(2.0), Some("parameters.5.name")),
            ("reads", None, None),
        ]
    );
    // A name two have is read as the first's, once.
    assert_eq!(
        readers(&read[4]["readers"]),
        [(None, "parameters.reads.value")]
    );
    assert_eq!(readers(&read[5]["readers"]), []);
    assert_eq!(
        read[1]["problem"]["message"],
        r#"parameters a and b read each other: a = "=b", b = "=a""#
    );
}

#[test]
fn past_the_most_parameters_each_is_listed_with_no_value_and_no_problem() {
    let many: Vec<String> = (0..=MAX_PARAMETERS)
        .map(|i| length(&format!("p{i}"), "1"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let f = opened(&text(&many, ""));
    let read = f.parameters();
    let read = read.as_array().unwrap();
    assert_eq!(read.len(), MAX_PARAMETERS + 1);
    assert!(
        read.iter()
            .all(|p| p["value"].is_null() && p["problem"].is_null())
    );
    // None's readers are listed there, and all are counted.
    let mut reading = many.clone();
    let both = length("p1000", r#""=p0 + p1""#);
    reading[MAX_PARAMETERS] = &both;
    let counted = opened(&text(&reading, "")).parameters();
    for (at, total) in [(0, 1), (1, 1), (2, 0)] {
        assert_eq!(counted[at]["readers"], serde_json::json!([]));
        assert_eq!(counted[at]["readers_total"], total);
    }
    // One fewer, and each has its value; one more can't be added, at the block.
    let f = opened(&text(&many[1..], ""));
    let read = f.parameters();
    assert!(read.as_array().unwrap().iter().all(|p| p["value"] == 1));
    let refused = f.edit_refused(
        "add_parameter",
        r#""parameter": {"name": "more", "kind": "length", "value": 1}, "before": null"#,
    );
    assert_eq!(
        refused.said(),
        [(
            None,
            "parameters".to_owned(),
            "the document has 1001 parameters, more than the 1000 it may have".to_owned()
        )]
    );
}

#[test]
fn a_value_is_rounded_as_its_kind_is_written_and_a_number_never() {
    let parameters = [
        length("third", r#""=1 mm / 3""#),
        r#"{"name": "turn", "kind": "angle", "value": "=360 deg / 7"}"#.to_owned(),
        number("ratio", r#""=1 / 3""#),
        number("tiny", "0.00000001"),
        // The most a length holds, exactly: past what an f64 of millimetres tells apart.
        length("far", "9007199254.740993"),
    ];
    let f = opened(&text(&parameters.each_ref().map(String::as_str), ""));
    let read = f.ok("parameters", r#"{"session": "s1", "model": "current"}"#);
    // 1/3 to 6 decimals; 360/7 = 51.428571428571… to 9; 1/3's shortest round trip.
    for value in [
        r#""value": 0.333333,"#,
        r#""value": 51.428571429,"#,
        r#""value": 0.3333333333333333,"#,
        r#""value": 1e-8,"#,
        r#""value": 9007199254.740993,"#,
    ] {
        assert_eq!(read.matches(value).count(), 1, "{value}: {read}");
    }
    holds("parameters", "result", &read);
}

#[test]
fn readers_are_the_parameters_in_list_order_then_the_fields_as_the_document_writes_them() {
    // A box's fields, position first though `height` sorts before it; a pattern's directions
    // by place, 10 after 9, each one's length before its count.
    let axis = |along: &str, first: bool| {
        format!(
            r#"{{"along": "{along}", "reversed": false, "distribution": {{"type": "spacing", "length": "{}"}}, "count": "=n"}}"#,
            if first { "=w + 10" } else { "=2 * w" }
        )
    };
    let features = format!(
        r#"{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, "=w", "=w"], "length": "=w", "width": 20, "height": "=w"}}, {{"id": "t0000001", "type": "linear_pattern", "v": 1, "name": "Row", "base": "k7f2qx3m", "copies": {{"type": "solid"}}, "directions": [{}, {}], "skip": []}}"#,
        axis("x", true),
        axis("y", false)
    );
    let parameters = [
        length("late", r#""=w""#),
        length("w", "10"),
        length("through", r#""=late * 2""#),
        number("n", "2"),
    ];
    let f = opened(&text(&parameters.each_ref().map(String::as_str), &features));
    let written = f.text();
    let w = f.parameter("w");
    let fields = readers(&w["readers"]);
    assert_eq!(
        fields,
        [
            (None, "parameters.late.value"),
            (Some("k7f2qx3m"), "position.1"),
            (Some("k7f2qx3m"), "position.2"),
            (Some("k7f2qx3m"), "length"),
            (Some("k7f2qx3m"), "height"),
            (Some("t0000001"), "directions.0.distribution.length"),
            (Some("t0000001"), "directions.1.distribution.length"),
        ]
    );
    // What reads it through `late` is `late`'s.
    assert_eq!(
        readers(&f.parameter("late")["readers"]),
        [(None, "parameters.through.value")]
    );
    assert_eq!(
        readers(&f.parameter("n")["readers"]),
        [
            (Some("t0000001"), "directions.0.count"),
            (Some("t0000001"), "directions.1.count"),
        ]
    );
    // And that's the text's own order.
    let at = |needle: &str| written.find(needle).unwrap_or_else(|| panic!("{needle}"));
    assert!(at(r#""position": [0, "=w", "=w"]"#) < at(r#""length": "=w""#));
    assert!(at(r#""length": "=w""#) < at(r#""height": "=w""#));
}

#[test]
fn every_types_readers_come_in_the_order_its_text_writes_its_fields() {
    // Each field its own expression, `=w + 1` on, numbered as the text writes them, so a
    // field out of its place is out of order. References and units needn't hold: the gate
    // refuses the document, and it's read all the same.
    let n = std::cell::Cell::new(0);
    let e = || {
        n.set(n.get() + 1);
        format!(r#""=w + {}""#, n.get())
    };
    let head =
        |id: &str, r#type: &str| format!(r#""id": "{id}", "type": "{type}", "v": 1, "name": "N""#);
    let mut features = vec![
        format!(
            r#"{{{}, "position": [{}, {}, {}], "radius1": {}, "radius2": {}, "height": {}}}"#,
            head("c0000001", "cone"),
            e(),
            e(),
            e(),
            e(),
            e(),
            e()
        ),
        format!(
            r#"{{{}, "position": [{}, {}, {}], "radius1": {}, "radius2": {}}}"#,
            head("c0000002", "torus"),
            e(),
            e(),
            e(),
            e(),
            e()
        ),
        format!(
            r#"{{{}, "sketch": "s0000009", "extent": {{"type": "two_sides", "length": {}, "length2": {}}}}}"#,
            head("p0000001", "pad"),
            e(),
            e()
        ),
    ];
    features.push(format!(
        r#"{{{}, "base": "c0000001", "sketch": "s0000009", "diameter": {}, "head": {{"type": "counterbore", "diameter": {}, "depth": {}}}, "extent": {{"type": "blind", "depth": {}, "drill_point": {{"type": "angle", "angle": {}, "depth_to": "tip"}}, "reversed": false}}}}"#,
        head("h0000001", "hole"), e(), e(), e(), e(), e()
    ));
    features.push(format!(
        r#"{{{}, "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": [{{"id": "k0000001", "type": "distance_x", "a": "origin", "b": "pa000001", "value": {}, "driving": true}}, {{"id": "k0000002", "type": "distance_y", "a": "origin", "b": "pa000001", "value": {}, "driving": true}}]}}"#,
        head("s0000001", "sketch"), e(), e()
    ));
    features.push(format!(
        r#"{{{}, "base": "c0000001", "sketch": "s0000009", "diameter": {}, "head": {{"type": "countersink", "diameter": {}, "angle": {}}}, "extent": {{"type": "through_all", "reversed": false}}}}"#,
        head("h0000002", "hole"), e(), e(), e()
    ));
    features.push(format!(
        r#"{{{}, "base": "c0000001", "copies": {{"type": "solid"}}, "axis": "z", "reversed": false, "distribution": {{"type": "extent", "angle": {}}}, "count": {}, "skip": []}}"#,
        head("t0000001", "polar_pattern"), e(), e()
    ));
    for (id, extent, [first, second]) in [
        ("x0000001", "pitch_height", ["pitch", "height"]),
        ("x0000002", "pitch_turns", ["pitch", "turns"]),
        ("x0000003", "height_turns", ["height", "turns"]),
    ] {
        features.push(format!(
            r#"{{{}, "sketch": "s0000009", "axis": "y_axis", "extent": {{"type": "{extent}", "{first}": {}, "{second}": {}, "reversed": false}}, "hand": "right"}}"#,
            head(id, "helix"), e(), e()
        ));
    }
    let f = opened(&text(&[&length("w", "1")], &features.join(", ")));
    let written = f.text();
    let w = f.parameter("w");
    assert_eq!(w["readers_total"], n.get());
    // Where the text holds each reader's expression, by its field's number.
    let places: Vec<usize> = (1..=n.get())
        .map(|i| written.find(&format!(r#""=w + {i}""#)).unwrap())
        .collect();
    assert!(places.is_sorted(), "{written}");
    let fields: Vec<&str> = readers(&w["readers"])
        .into_iter()
        .map(|(_, field)| field)
        .collect();
    assert_eq!(
        fields,
        [
            "position.0",
            "position.1",
            "position.2",
            "radius1",
            "radius2",
            "height",
            "position.0",
            "position.1",
            "position.2",
            "radius1",
            "radius2",
            "extent.length",
            "extent.length2",
            "diameter",
            "head.diameter",
            "head.depth",
            "extent.depth",
            "extent.drill_point.angle",
            "constraints.k0000001.value",
            "constraints.k0000002.value",
            "diameter",
            "head.diameter",
            "head.angle",
            "distribution.angle",
            "count",
            "extent.pitch",
            "extent.height",
            "extent.pitch",
            "extent.turns",
            "extent.height",
            "extent.turns",
        ]
    );
}

#[test]
fn a_read_of_the_current_document_waits_for_no_rebuild_and_starts_none() {
    // The document alone answers it (section 6.1), in its turn behind the edit before it.
    let f = plate();
    f.begin();
    f.edited(
        "set_parameter",
        r#""parameter": "width", "field": "value", "value": 50"#,
    );
    let hold = f.kernel.hold(|_| true);
    let answered = calls::call(
        &f.sessions,
        "parameters",
        r#"{"session": "s1", "model": "current"}"#,
    );
    let envelope: serde_json::Value = serde_json::from_str(&answered.text).unwrap();
    assert_eq!(envelope["model"], serde_json::Value::Null);
    assert_eq!(envelope["result"]["parameters"][1]["value"], 50);
    // An edit in a transaction starts no rebuild, and nor did the read.
    let rebuilt = f.sessions.status(&f.id).result.unwrap().rebuild;
    assert_eq!(
        (rebuilt.revision.number(), rebuilt.state),
        (2, RebuildState::Idle)
    );
    drop(hold);
}

#[test]
fn a_published_read_gives_its_own_models_parameters_until_the_edit_is_rebuilt() {
    let f = plate();
    answer(
        f.sessions
            .check(&f.id, CheckModel::Current { fresh: false }),
    );
    f.begin();
    f.edited(
        "set_parameter",
        r#""parameter": "width", "field": "value", "value": 50"#,
    );
    // An edit in a transaction starts no rebuild: the newest model published is the one
    // before it.
    let published = f.ok("parameters", r#"{"session": "s1", "model": "published"}"#);
    assert!(published.contains(r#""value": 40"#), "{published}");
    // The current model is the edit's: 50, and (50 − 16) / 2 = 17.
    assert_eq!(f.parameter("width")["value"], 50);
    assert_eq!(f.parameter("hole_y")["value"], 17);
    // Rebuilt, the edit's model is the one published.
    answer(
        f.sessions
            .check(&f.id, CheckModel::Current { fresh: false }),
    );
    let published = f.ok("parameters", r#"{"session": "s1", "model": "published"}"#);
    assert!(published.contains(r#""value": 50"#), "{published}");
    assert!(published.contains(r#""value": 17"#), "{published}");
}

// `add_parameter`.

#[test]
fn a_parameter_is_added_at_its_place_a_null_note_left_out_and_read_by_a_field_then() {
    let f = plate();
    f.begin();
    let added = f.edited(
        "add_parameter",
        r#""parameter": {"value": "=2*thickness", "kind": "length", "name": "rim", "note": null}, "before": "thickness""#,
    );
    assert_eq!(added["index"], 0);
    // Given back as the document holds it.
    assert_eq!(
        added["parameter"],
        serde_json::json!({"name": "rim", "kind": "length", "value": "=2 * thickness"})
    );
    let last = f.edited(
        "add_parameter",
        r#""parameter": {"name": "lean", "kind": "angle", "value": 3.5}, "before": null"#,
    );
    assert_eq!(last["index"], 7);
    let text = f.text();
    // Canonical: its keys in order, its expression spaced, no note; before `thickness`,
    // which it reads.
    assert!(
        text.contains(
            r#"  "parameters": [
    {"name": "rim", "kind": "length", "value": "=2 * thickness"},
    {"name": "thickness", "kind": "length", "value": 5},"#
        ),
        "{text}"
    );
    assert!(
        text.contains(
            r#"    {"name": "holes", "kind": "number", "value": 2},
    {"name": "lean", "kind": "angle", "value": 3.5}
  ],"#
        ),
        "{text}"
    );
    f.edited(
        "set_field",
        r#""feature": "p0000001", "field": "extent.length", "value": "=rim""#,
    );
    assert!(
        f.outline().contains(r#"extent.length "=rim" (10)"#),
        "{}",
        f.outline()
    );
}

#[test]
fn an_added_name_is_refused_at_the_requests_own_field_and_the_rest_where_the_gate_says() {
    let f = plate();
    f.begin();
    let add = |parameter: &str, before: &str| {
        f.edit_refused(
            "add_parameter",
            &format!(r#""parameter": {parameter}, "before": {before}"#),
        )
        .said()
        .into_iter()
        .map(|(feature, parameter, message)| {
            assert_eq!(feature, None);
            (parameter, message)
        })
        .collect::<Vec<_>>()
    };
    let one = |path: &str, message: &str| vec![(path.to_owned(), message.to_owned())];
    let long = "n".repeat(65);
    for (name, message) in [
        (
            "2x",
            r#""2x" isn't a name: a letter or _, then letters, digits, or _, at most 64 bytes"#
                .to_owned(),
        ),
        (
            "",
            r#""" isn't a name: a letter or _, then letters, digits, or _, at most 64 bytes"#
                .to_owned(),
        ),
        (
            &long,
            format!(
                r#""{}"… isn't a name: a letter or _, then letters, digits, or _, at most 64 bytes"#,
                "n".repeat(40)
            ),
        ),
        (
            "Sin",
            r#""Sin" is reserved (a function), and can't name a parameter"#.to_owned(),
        ),
        (
            "width",
            r#"a parameter is already named "width""#.to_owned(),
        ),
    ] {
        // Alone, though its value doesn't read either.
        assert_eq!(
            add(
                &format!(r#"{{"name": "{name}", "kind": "length", "value": "=("}}"#),
                "null"
            ),
            one("parameter.name", &message),
        );
    }
    // With a `before` no parameter is, both.
    let nowhere = r#"the document has no parameter "none" to add this one before"#;
    assert_eq!(
        add(
            r#"{"name": "width", "kind": "length", "value": 1}"#,
            r#""none""#
        ),
        [
            one("parameter.name", r#"a parameter is already named "width""#),
            one("before", nowhere)
        ]
        .concat()
    );
    assert_eq!(
        add(
            r#"{"name": "new", "kind": "length", "value": 1}"#,
            r#""none""#
        ),
        one("before", nowhere)
    );
    // `before`'s own suggestion, and the names near the one given.
    let near = f.edit_refused(
        "add_parameter",
        r#""parameter": {"name": "new", "kind": "length", "value": 1}, "before": "pich""#,
    );
    let near: serde_json::Value = serde_json::from_str(&near.one()).unwrap();
    assert_eq!(near["candidates"], serde_json::json!(["pitch"]));
    assert_eq!(
        near["suggestion"],
        "name a parameter by its name, or give null to add at the end"
    );
    // No name, or one that's no string, at the request's field; the rest at the parameter's.
    for (parameter, path, message) in [
        (
            r#"{"kind": "length", "value": 1}"#,
            "parameter.name",
            "the parameter has no name",
        ),
        (
            r#"{"name": 3, "kind": "length", "value": 1}"#,
            "parameter.name",
            "parameter.name is a number, not a string",
        ),
        (
            r#"{"name": "new", "value": 1}"#,
            "parameters.new.kind",
            "parameter new has no kind",
        ),
        (
            r#"{"name": "new", "kind": "area", "value": 1}"#,
            "parameters.new.kind",
            r#"parameters.new.kind "area" isn't one of length, angle, number"#,
        ),
        (
            r#"{"name": "new", "kind": "length", "value": 1, "unit": "mm"}"#,
            "parameters.new.unit",
            r#"parameter new has a key it can't have: "unit""#,
        ),
        (
            r#"{"name": "new", "kind": "length", "value": "6 mm"}"#,
            "parameters.new.value",
            "parameters.new.value is a string, not a length in millimetres or an expression",
        ),
        (
            r#"{"name": "new", "kind": "length", "value": "=nothing"}"#,
            "parameters.new.value",
            r#""=nothing" reads nothing, which no parameter is named"#,
        ),
        (
            r#"{"name": "new", "kind": "length", "value": "=new"}"#,
            "parameters.new.value",
            r#"parameter new reads itself: new = "=new""#,
        ),
    ] {
        assert_eq!(add(parameter, "null"), one(path, message));
    }
    assert_eq!(f.revision(), 1);
}

// `set_parameter`.

#[test]
fn a_value_set_is_as_given_and_every_reader_follows() {
    let f = plate();
    // Outside a transaction: saved at once, as its own.
    let set = f.edited(
        "set_parameter",
        r#""parameter": "width", "field": "value", "value": "=2*pitch+20""#,
    );
    assert_eq!(set["before"], 40);
    assert_eq!(set["after"], "=2 * pitch + 20");
    assert_eq!(set["changed"], true);
    assert_eq!(set["commit"]["written"], true);
    assert!(f.file().contains(r#""value": "=2 * pitch + 20""#));
    // 2 · 16 + 20 = 52; (52 − 16) / 2 = 18.
    assert_eq!(f.parameter("width")["value"], 52);
    assert_eq!(f.parameter("hole_y")["value"], 18);
    assert!(
        f.outline().contains(r#"length "=width" (52)"#),
        "{}",
        f.outline()
    );
    // A number replaces it; the same again changes nothing.
    f.edited(
        "set_parameter",
        r#""parameter": "width", "field": "value", "value": 30.0"#,
    );
    let (at, file) = (f.revision(), f.file());
    let same = f.edited(
        "set_parameter",
        r#""parameter": "width", "field": "value", "value": 30"#,
    );
    assert_eq!(
        (&same["before"], &same["after"], &same["changed"]),
        (&30.into(), &30.into(), &false.into())
    );
    assert_eq!(same["commit"], serde_json::Value::Null);
    assert_eq!(readers(&same["readers"]).len(), 2);
    assert_eq!((f.revision(), f.file()), (at, file));
}

#[test]
fn a_note_is_set_and_null_removes_it() {
    let f = plate();
    f.begin();
    let note = |value: &str| {
        f.edited(
            "set_parameter",
            &format!(r#""parameter": "width", "field": "note", "value": {value}"#),
        )
    };
    let set = note(r#""Across""#);
    assert_eq!(
        (&set["before"], &set["after"]),
        (&"Along y".into(), &"Across".into())
    );
    assert_eq!(readers(&set["readers"]).len(), 2);
    let removed = note("null");
    assert_eq!(removed["after"], serde_json::Value::Null);
    assert!(
        f.text()
            .contains(r#"{"name": "width", "kind": "length", "value": 40},"#)
    );
    assert_eq!(note("null")["changed"], false);
    // An empty note is a note.
    assert_eq!(note(r#""""#)["changed"], true);
    let refused = f.edit_refused(
        "set_parameter",
        r#""parameter": "width", "field": "note", "value": 3"#,
    );
    assert_eq!(
        refused.said(),
        [(
            None,
            "parameters.width.note".to_owned(),
            "parameters.width.note is a number, not a string".to_owned()
        )]
    );
}

#[test]
fn a_value_its_parameter_or_a_reader_cant_take_is_refused_whole_where_it_is() {
    let f = plate();
    f.begin();
    let refused = |fields: &str| f.edit_refused("set_parameter", fields).said();
    let value = |value: &str| {
        refused(&format!(
            r#""parameter": "width", "field": "value", "value": {value}"#
        ))
    };
    let at = |path: &str, message: &str| (None, path.to_owned(), message.to_owned());
    assert_eq!(
        value("null"),
        [at(
            "parameters.width.value",
            "parameters.width.value is null, not a length in millimetres or an expression"
        )]
    );
    assert_eq!(
        value(r#""=holes""#),
        [at(
            "parameters.width.value",
            r#""=holes" has no unit, and parameters.width.value is a length"#
        )]
    );
    // A cycle through its reader, told at the first of the two in the list.
    assert_eq!(
        value(r#""=hole_y""#),
        [at(
            "parameters.width.value",
            r#"parameters width and hole_y read each other: width = "=hole_y", hole_y = "=(width - pitch) / 2""#
        )]
    );
    // −40 mm: the pad's own refusal, at the pad, its cause the parameter, and no other:
    // (−40 − 16) / 2 is −28, which a distance along y may be.
    let negative = f.edit_refused(
        "set_parameter",
        r#""parameter": "width", "field": "value", "value": -40"#,
    );
    let said = negative.said();
    assert_eq!(negative.total, 1);
    assert_eq!(
        said[0],
        (
            Some("p0000001".to_owned()),
            "extent.length".to_owned(),
            "pad extent.length must be a length above 0 mm and at most 1000000 mm (a kilometre), got -40"
                .to_owned()
        )
    );
    assert!(
        negative.errors[0].contains(r#""cause": "\"=width\" is -40 mm, from width = -40 mm""#),
        "{}",
        negative.errors[0]
    );
    for (field, message, suggestion) in [
        (
            "name",
            "a parameter's name can't be set: rename_parameter changes it",
            "rename it with rename_parameter, which rewrites each expression that reads it",
        ),
        (
            "unit",
            "a parameter has no field unit",
            "name one of the parameter's fields",
        ),
        (
            "Value ",
            r#"a parameter has no field "Value ""#,
            "name one of the parameter's fields",
        ),
    ] {
        let one = f
            .edit_refused(
                "set_parameter",
                &format!(r#""parameter": "width", "field": "{field}", "value": 1"#),
            )
            .one();
        let one: serde_json::Value = serde_json::from_str(&one).unwrap();
        assert_eq!(one["parameter"], "field");
        assert_eq!(one["message"], message);
        assert_eq!(one["suggestion"], suggestion);
        let candidates = if field == "name" {
            serde_json::json!([])
        } else {
            serde_json::json!(["value", "note"])
        };
        assert_eq!(one["candidates"], candidates);
    }
    assert_eq!(f.revision(), 1);
}

#[test]
fn a_value_two_readers_cant_take_names_both() {
    let block = |id: &str| {
        format!(
            r#"{{"id": "{id}", "type": "box", "v": 1, "name": "B", "position": [0, 0, 0], "length": "=w", "width": 20, "height": 10}}"#
        )
    };
    let f = opened(&text(
        &[&length("w", "40")],
        &[block("k0000001"), block("k0000002")].join(", "),
    ));
    let refused = f.edit_refused(
        "set_parameter",
        r#""parameter": "w", "field": "value", "value": 0"#,
    );
    assert_eq!(refused.total, 2);
    let at: Vec<_> = refused
        .said()
        .into_iter()
        .map(|(feature, path, _)| (feature.unwrap(), path))
        .collect();
    assert_eq!(
        at,
        ["k0000001", "k0000002"].map(|id| (id.to_owned(), "length".to_owned()))
    );
}

#[test]
fn each_edit_outside_a_transaction_says_its_commit_and_is_in_the_file() {
    for (name, fields, there, gone) in [
        (
            "add_parameter",
            r#""parameter": {"name": "rim", "kind": "length", "value": 3}, "before": null"#,
            r#"{"name": "rim", "kind": "length", "value": 3}"#,
            None,
        ),
        (
            "set_parameter",
            r#""parameter": "width", "field": "value", "value": 50"#,
            r#""value": 50"#,
            None,
        ),
        (
            "rename_parameter",
            r#""parameter": "pitch", "to": "spacing""#,
            r#""value": "=(width - spacing) / 2""#,
            Some("pitch"),
        ),
        (
            "remove_parameter",
            r#""parameter": "holes""#,
            r#""name": "hole_y""#,
            Some(r#""name": "holes""#),
        ),
    ] {
        let f = plate();
        let answered = f
            .edit(name, fields)
            .unwrap_or_else(|refused| panic!("{name}: {:?}", refused.errors));
        holds(name, "result", &answered);
        let answered: serde_json::Value = serde_json::from_str(&answered).unwrap();
        assert_eq!(answered["commit"]["written"], true, "{name}");
        assert!(f.file().contains(there), "{name}: {}", f.file());
        assert!(gone.is_none_or(|gone| !f.file().contains(gone)), "{name}");
    }
}

#[test]
fn no_edit_is_made_of_a_document_the_gate_refuses() {
    let f = opened(&text(&[&length("a", r#""=nothing""#)], ""));
    for (name, fields) in [
        (
            "add_parameter",
            r#""parameter": {"name": "nothing", "kind": "length", "value": 1}, "before": null"#,
        ),
        (
            "set_parameter",
            r#""parameter": "a", "field": "value", "value": 1"#,
        ),
        ("rename_parameter", r#""parameter": "a", "to": "b""#),
        ("remove_parameter", r#""parameter": "a""#),
    ] {
        let said = f.edit_refused(name, fields).said();
        assert_eq!(
            said[0].2,
            "session s1's document is one the gate refuses, so only replace_text edits it",
            "{name}"
        );
    }
}

// `rename_parameter`.

#[test]
fn a_rename_changes_no_value_so_it_writes_over_no_readers_drift() {
    // The box 40 × 20 × 10 = 8000, its stored volume 1e-6 over: drift, which only `format`
    // accepts (docs/design/m4.1-command-api.md, decision 28; m7.0, section 5.2).
    let features = r#"{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": "=w", "width": 20, "height": 10, "fingerprint": {"volume": 8000.000001, "area": 2800, "center": [20, 10, 5], "bbox": [0, 0, 0, 40, 20, 10], "faces": 6, "edges": 12, "vertices": 8}}"#;
    let f = opened(&text(&[&length("w", "40")], features));
    // Outside a transaction: committed as it's made.
    let renamed = f.edited("rename_parameter", r#""parameter": "w", "to": "depth""#);
    let commit = &renamed["commit"];
    assert_eq!(commit["refingerprinted"], serde_json::json!([]));
    assert_eq!(commit["problems_total"], 1, "{commit}");
    assert_eq!(commit["problems"][0]["code"], "drift");
    assert!(f.file().contains(r#""length": "=depth""#));
    assert!(f.file().contains(r#""volume": 8000.000001"#));
    // Another value does reach it: 50 × 20 × 10 = 10000.
    let set = f.edited(
        "set_parameter",
        r#""parameter": "depth", "field": "value", "value": 50"#,
    );
    assert_eq!(
        set["commit"]["refingerprinted"],
        serde_json::json!(["k7f2qx3m"])
    );
    assert!(f.file().contains(r#""volume": 10000,"#), "{}", f.file());
}

#[test]
fn a_rename_undone_is_redone_with_every_reader() {
    // FreeCAD's RenameProperty.redoRenameProperty (2bf376cffb), its readers added.
    let f = plate();
    f.begin();
    let before = f.text();
    f.edited("rename_parameter", r#""parameter": "width", "to": "depth""#);
    let renamed = f.text();
    assert_ne!(renamed, before);
    f.edited("undo", r#""to": null"#);
    assert_eq!(f.text(), before);
    f.edited("redo", r#""to": null"#);
    assert_eq!(f.text(), renamed);
    assert_eq!(readers(&f.parameter("depth")["readers"]).len(), 2);
}

#[test]
fn a_rename_rewrites_that_word_and_no_other_everywhere_in_one_step() {
    // `w` read alone, twice in one expression, beside words that hold it (`wide`, `w2`), and
    // in a field; a unit and a function keep theirs.
    let parameters = [
        length("w", "40"),
        length("wide", r#""=max(w, 2 * w) + 1 mm""#),
        length("w2", r#""=(wide - w) / 2 - -w""#),
        number("n", r#""=wide / w2""#),
    ];
    let features = r#"{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "w", "position": [0, 0, 0], "length": "=w", "width": "=wide", "height": 10, "note": "=w"}"#;
    let f = opened(&text(&parameters.each_ref().map(String::as_str), features));
    f.begin();
    let before = f.text();
    let values = |f: &Opened| -> Vec<serde_json::Value> {
        f.parameters()
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["value"].clone())
            .collect()
    };
    // 40; 80 + 1 = 81; (81 − 40) / 2 + 40 = 60.5; 81 / 60.5, unrounded.
    let was = values(&f);
    assert_eq!(
        serde_json::Value::from(was[..3].to_vec()),
        serde_json::json!([40, 81, 60.5])
    );
    let renamed = f.edited("rename_parameter", r#""parameter": "w", "to": "depth""#);
    assert_eq!(
        readers(&renamed["rewritten"]),
        [
            (None, "parameters.wide.value"),
            (None, "parameters.w2.value"),
            (Some("k7f2qx3m"), "length"),
        ]
    );
    let after = before
        .replace(r#"{"name": "w","#, r#"{"name": "depth","#)
        .replace("=max(w, 2 * w) + 1 mm", "=max(depth, 2 * depth) + 1 mm")
        .replace("=(wide - w) / 2 - -w", "=(wide - depth) / 2 - -depth")
        .replace(r#""length": "=w""#, r#""length": "=depth""#);
    assert_eq!(f.text(), after);
    assert_eq!(values(&f), was);
    // One undo step gives the text back byte for byte.
    f.edited("undo", r#""to": null"#);
    assert_eq!(f.text(), before);
}

#[test]
fn a_rename_to_its_own_name_changes_nothing_and_to_its_own_case_twin_is_one() {
    let f = plate();
    f.begin();
    let same = f.edited("rename_parameter", r#""parameter": "width", "to": "width""#);
    assert_eq!(
        (&same["changed"], &same["rewritten"], &same["commit"]),
        (
            &false.into(),
            &serde_json::json!([]),
            &serde_json::Value::Null
        )
    );
    assert_eq!(f.revision(), 1);
    let twin = f.edited("rename_parameter", r#""parameter": "width", "to": "Width""#);
    assert_eq!(twin["changed"], true);
    assert_eq!(readers(&twin["rewritten"]).len(), 2);
    assert_eq!(f.parameter("hole_y")["expression"], "=(Width - pitch) / 2");
    // Names are exact: the old spelling is no parameter now, the new one its nearest.
    let refused = f.edit_refused("remove_parameter", r#""parameter": "width""#);
    let refused: serde_json::Value = serde_json::from_str(&refused.one()).unwrap();
    assert_eq!(
        refused["message"],
        r#"the document has no parameter "width""#
    );
    assert_eq!(refused["candidates"], serde_json::json!(["Width"]));
    // Another's case twin isn't its own.
    let refused = f.edit_refused("rename_parameter", r#""parameter": "pitch", "to": "WIDTH""#);
    assert_eq!(
        refused.said(),
        [(
            None,
            "to".to_owned(),
            r#"a parameter is already named "Width", which differs from "WIDTH" only in case"#
                .to_owned()
        )]
    );
}

#[test]
fn a_rename_that_makes_an_expression_too_long_is_refused_at_its_reader_whole() {
    // `=x + x + … + x`, 251 of them: 251 + 250 · 3 = 1,001 bytes would be one too many, so
    // 250: 997 bytes. Named with 2 letters, 1,247.
    let sum = vec!["x"; 250].join(" + ");
    let parameters = [length("x", "1"), length("sum", &format!("\"={sum}\""))];
    let f = opened(&text(&parameters.each_ref().map(String::as_str), ""));
    f.begin();
    let before = f.text();
    let refused = f.edit_refused("rename_parameter", r#""parameter": "x", "to": "xx""#);
    let said = refused.said();
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].1, "parameters.sum.value");
    assert!(said[0].2.contains("1247 bytes"), "{}", said[0].2);
    assert_eq!(f.text(), before);
}

// `remove_parameter`.

#[test]
fn a_parameter_nothing_reads_is_removed_and_its_answer_puts_it_back() {
    let f = plate();
    f.begin();
    let before = f.text();
    // `hole_d`, once its reader holds a number.
    f.edited(
        "set_field",
        r#""feature": "s0000002", "field": "constraints.kb000001.value", "value": 5.5"#,
    );
    let without = f.text();
    let removed = f.edited("remove_parameter", r#""parameter": "hole_d""#);
    assert_eq!(removed["index"], 3);
    assert!(!f.text().contains("hole_d"));
    f.edited(
        "add_parameter",
        &format!(
            r#""parameter": {}, "before": "hole_y""#,
            removed["parameter"]
        ),
    );
    assert_eq!(f.text(), without);
    f.edited(
        "set_field",
        r#""feature": "s0000002", "field": "constraints.kb000001.value", "value": "=hole_d""#,
    );
    assert_eq!(f.text(), before);
}

#[test]
fn a_removals_readers_are_all_counted_and_the_first_99_named_after_it() {
    // `one` read by one; `w` by 120 others.
    let mut parameters = vec![
        length("w", "40"),
        length("one", "1"),
        length("alone", r#""=one + one""#),
    ];
    parameters.extend((0..120).map(|i| length(&format!("r{i:03}"), r#""=w""#)));
    let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
    let f = opened(&text(&parameters, ""));
    let refused = f.edit_refused("remove_parameter", r#""parameter": "w""#);
    assert_eq!((refused.total, refused.errors.len()), (121, 100));
    let said = refused.said();
    assert_eq!(said[0].2, "w is read by 120 fields, so it can't be removed");
    assert_eq!(said[1].1, "parameters.r000.value");
    assert_eq!(said[99].1, "parameters.r098.value");
    let refused = f.edit_refused("remove_parameter", r#""parameter": "one""#);
    assert_eq!(refused.total, 2);
    assert_eq!(
        refused.said()[0].2,
        "one is read by 1 field, so it can't be removed"
    );
}

// The session's rules hold for them.

#[test]
fn an_edit_against_another_revision_is_a_conflict_and_changes_nothing() {
    let f = plate();
    let file = f.file();
    for (name, fields) in [
        (
            "add_parameter",
            r#""parameter": {"name": "n", "kind": "number", "value": 1}, "before": null"#,
        ),
        (
            "set_parameter",
            r#""parameter": "width", "field": "value", "value": 50"#,
        ),
        ("rename_parameter", r#""parameter": "width", "to": "w""#),
        ("remove_parameter", r#""parameter": "holes""#),
    ] {
        let refused = f
            .refused(
                name,
                &format!(r#"{{"session": "s1", "revision": 2, {fields}}}"#),
            )
            .one();
        assert!(refused.contains(r#""code": "conflict""#), "{refused}");
    }
    assert_eq!((f.file(), f.revision()), (file, 1));
}

#[test]
fn a_new_parameters_schema_is_the_documents_with_a_note_that_may_be_null() {
    let snapshot: serde_json::Value =
        serde_json::from_str(&committed("commands/add_parameter.json")).unwrap();
    let document: serde_json::Value =
        serde_json::from_str(&committed("document-schema.json")).unwrap();
    let mut new = snapshot["request"]["$defs"]["NewParameter"].clone();
    let own = &document["$defs"]["Parameter"];
    assert_eq!(
        new["properties"]["note"]["anyOf"],
        serde_json::json!([{"type": "string"}, {"type": "null"}])
    );
    new["properties"]["note"] = own["properties"]["note"].clone();
    new["description"] = own["description"].clone();
    assert_eq!(new, *own);
    for (request, held) in [
        (r#"{"name": "a", "kind": "length", "value": 1}"#, true),
        (
            r#"{"name": "a", "kind": "length", "value": 1, "note": null}"#,
            true,
        ),
        (r#"{"name": "a", "kind": "length"}"#, false),
        (
            r#"{"name": "a", "kind": "length", "value": 1, "unit": "mm"}"#,
            false,
        ),
    ] {
        let request: serde_json::Value = serde_json::from_str(&format!(
            r#"{{"session": "s1", "revision": 1, "parameter": {request}, "before": null}}"#
        ))
        .unwrap();
        let validator = jsonschema::validator_for(&snapshot["request"]).unwrap();
        assert_eq!(validator.is_valid(&request), held, "{request}");
    }
}

// Section 6.3: a field's expression.

#[test]
fn set_field_takes_an_expression_and_a_number_replaces_it() {
    let f = plate();
    f.begin();
    let set = |value: &str| {
        f.edited(
            "set_field",
            &format!(r#""feature": "p0000001", "field": "extent.length", "value": {value}"#),
        )
    };
    let first = set(r#""=width/2""#);
    assert_eq!(
        (&first["before"], &first["after"]),
        (&"=width".into(), &"=width / 2".into())
    );
    assert!(f.outline().contains(r#"extent.length "=width / 2" (20)"#));
    let second = set("5");
    assert_eq!(
        (&second["before"], &second["after"]),
        (&"=width / 2".into(), &5.into())
    );
    // The number alone is held: `width` no longer reaches it.
    assert_eq!(
        readers(&f.parameter("width")["readers"]),
        [(None, "parameters.hole_y.value")]
    );
}
