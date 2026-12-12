//! Planes 2: the `plane` read (docs/ports/construction-planes.md, section 7.4 and decision
//! 7), held to the note's own text: its examples, each the note's block; its request read
//! and written back byte for byte; each result example held to the committed snapshot, and
//! broken ones refused by it; and every example made on the note's document, through the
//! session's own command, equal to it byte for byte. Then the read's values on the fake
//! kernel, by hand from section 7.3's table, and what it says of a plane the rebuild
//! didn't place, as `check` says it. The real kernel's are silico-kernel's
//! `construction_planes.rs`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use super::sweeps::*;

use silico_core::command::plane::PlaneRead;
use silico_core::command::wire::plane::PlaneRequest;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::command::{ModelChoice, Response, Running, SessionId, Sessions};
use silico_core::document::json::read;
use silico_core::fake::{FakeKernel, FakeSketches};

/// The note's text from the `plane` read's paragraph to section 7.5.
fn section() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/ports/construction-planes.md");
    let note = std::fs::read_to_string(&path).unwrap();
    let start = note.find("**The `plane` read** (decision 7)").unwrap();
    let end = start + note[start..].find("### 7.5 Refusals").unwrap();
    note[start..end].to_owned()
}

/// The JSON code blocks in `section`, in order.
fn blocks(section: &str) -> Vec<String> {
    section
        .split("```json\n")
        .skip(1)
        .map(|block| block.split("\n```").next().unwrap().to_owned())
        .collect()
}

fn contract(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/contract")
        .join(name)
}

/// The example `plane/name`, as committed.
fn example(name: &str) -> String {
    let path = contract(&format!("commands/examples/plane/{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// `value` as the API writes it, and a newline, as each example file holds it.
fn written<T: ToWire>(value: &T) -> String {
    write(&value.to_wire(), Layout::Canonical).unwrap() + "\n"
}

/// The committed snapshot's `part` (`request` or `result`).
fn schema(part: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(contract("commands/plane.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap()[part].clone()
}

fn valid(schema: &serde_json::Value, text: &str) -> Result<(), Vec<String>> {
    let validator = jsonschema::validator_for(schema).unwrap();
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

const NAMES: [&str; 5] = [
    "request",
    "result",
    "result-unplaced",
    "refused-not-a-plane",
    "refused-suppressed",
];

#[test]
fn the_plane_examples_are_the_notes_own_text() {
    let blocks = blocks(&section());
    assert_eq!(blocks.len(), NAMES.len());
    for (block, name) in blocks.iter().zip(NAMES) {
        assert_eq!(format!("{block}\n"), example(name), "{name}");
    }
}

#[test]
fn a_plane_request_is_read_written_back_and_holds_to_its_schema() {
    let text = example("request");
    let request = PlaneRequest::read(&read(text.as_bytes()).unwrap()).unwrap();
    assert_eq!(
        request,
        PlaneRequest {
            session: SessionId::parse("s1").unwrap(),
            model: ModelChoice::Current,
            plane: id("w0000001"),
        }
    );
    assert_eq!(written(&request), text);
    let schema = schema("request");
    assert_eq!(valid(&schema, &text), Ok(()));
    let published = r#"{"session": "s4", "model": "published", "plane": "w0000002"}"#;
    assert_eq!(
        PlaneRequest::read(&read(published.as_bytes()).unwrap()).unwrap(),
        PlaneRequest {
            session: SessionId::parse("s4").unwrap(),
            model: ModelChoice::Published,
            plane: id("w0000002"),
        }
    );
    // Every field is given, and no other: each refused by the reader, naming the field, and
    // by the schema.
    for (text, field) in [
        (r#"{"session": "s1", "model": "current"}"#, "plane"),
        (r#"{"session": "s1", "plane": "w0000001"}"#, "model"),
        (
            r#"{"session": "s1", "model": "current", "plane": "w0000001", "feature": "w0000001"}"#,
            "feature",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": "W0000001"}"#,
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": "xy"}"#,
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "latest", "plane": "w0000001"}"#,
            "model",
        ),
    ] {
        let problems = PlaneRequest::read(&read(text.as_bytes()).unwrap()).unwrap_err();
        let parameters: Vec<Option<&str>> =
            problems.errors().iter().map(|e| e.parameter()).collect();
        assert_eq!(parameters, [Some(field)], "{text}");
        assert!(valid(&schema, text).is_err(), "{text}");
    }
}

#[test]
fn each_result_example_holds_to_its_schema_and_a_broken_one_doesnt() {
    let schema = schema("result");
    for name in ["result", "result-unplaced"] {
        assert_eq!(valid(&schema, &example(name)), Ok(()), "{name}");
    }
    let placed = example("result");
    let unplaced = example("result-unplaced");
    for (text, from, to, what) in [
        (
            &placed,
            r#""default_x": "-y""#,
            r#""default_x": "y""#,
            "a token not an axis token",
        ),
        (
            &placed,
            r#""normal": [-1, 0, 0]"#,
            r#""normal": [-1, 0]"#,
            "a normal of two components",
        ),
        (
            &placed,
            r#""offset": -20"#,
            r#""offset": "-20""#,
            "an offset as text",
        ),
        (
            &placed,
            r#", "y": [0, 0, 1]"#,
            "",
            "a placed plane with no y",
        ),
        (
            &placed,
            r#""y": [0, 0, 1]}"#,
            r#""y": [0, 0, 1], "d": -20}"#,
            "a placed plane with a field it hasn't",
        ),
        (
            &placed,
            "  \"plane_problem\": null\n",
            "",
            "no plane_problem",
        ),
        (
            &unplaced,
            r#""placed": null"#,
            r#""placed": {}"#,
            "an empty placement",
        ),
        (
            &unplaced,
            r#""plane": "w0000003""#,
            r#""plane": "xy""#,
            "an origin plane's word for the ID",
        ),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{what}");
        let broken = text.replacen(from, to, 1);
        // A key dropped leaves the comma before it.
        let broken = broken.replace(",\n}", "\n}");
        assert!(valid(&schema, &broken).is_err(), "{what} held: {broken}");
    }
}

// --- On the note's document, through the session's own command --------------------------

/// The note's document: a sketch; P10r; a plane 1000000 from `xy` and one 1000000 from that,
/// past the reach; and a suppressed plane 5 from `xy`.
fn note_document() -> String {
    let plane = |id: &str, from: &str, distance: &str, reversed: bool, suppressed: bool| {
        let suppressed = if suppressed {
            r#""suppressed": true, "#
        } else {
            ""
        };
        format!(
            r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", {suppressed}"method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": {reversed}}}"#
        )
    };
    let features = [
        rectangle("s0000001", "xy", [1.0, 2.0], 4.0, 3.0),
        plane("w0000001", "yz", "20", true, false),
        plane("w0000002", "xy", "1000000", false, false),
        plane("w0000003", "w0000002", "1000000", false, false),
        plane("w0000004", "xy", "5", false, true),
    ];
    document(&features.iter().map(String::as_str).collect::<Vec<_>>())
}

/// What a command answered, within a minute.
fn answered<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no answer"))
}

/// The fakes' sessions, `text` open from a file in `dir`: the sessions and the session.
fn opened(dir: &std::path::Path, text: &str) -> (Sessions<Arc<FakeKernel>>, SessionId) {
    let secret = dir.join("secret");
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::new(FakeKernel::new(2).unwrap()),
        move |cache| silico_core::cache::Cache::with_secret(cache, &secret),
        move || Ok(Box::new(sketches.clone()) as Box<dyn silico_core::sketch::SketchSolver>),
    );
    let path = dir.join("planes.silico");
    std::fs::write(&path, text).unwrap();
    let session = answered(sessions.open(&path, false)).session.unwrap();
    (sessions, session.id)
}

/// The one refusal of `response`, written as an example file writes it.
fn refusal<T: std::fmt::Debug>(response: Response<T>) -> String {
    let problems = response.result.unwrap_err();
    assert_eq!(problems.total(), 1, "{:?}", problems.errors());
    written(&problems.errors()[0])
}

/// `plane` of the session's current model, answered.
fn plane_read(
    sessions: &Sessions<Arc<FakeKernel>>,
    session: &SessionId,
    plane: &str,
) -> Response<PlaneRead> {
    answered(sessions.plane(session, ModelChoice::Current, id(plane)))
}

#[test]
fn each_example_is_what_the_read_answers_on_the_notes_document() {
    let dir = tempfile::tempdir().unwrap();
    let (sessions, session) = opened(dir.path(), &note_document());
    // P10r: x = 20, flipped: n −X, d −20, its origin (20, 0, 0), and F1's token for −X
    // `-y`, so x −Y and y = n × x = +Z (section 7.3's table).
    let placed = plane_read(&sessions, &session, "w0000001");
    assert_eq!(written(&placed.result.unwrap()), example("result"));
    // 2000000 from the origin, past √3 · 1e6: placed null, the rebuild's refusal beside.
    let unplaced = plane_read(&sessions, &session, "w0000003");
    assert_eq!(
        written(&unplaced.result.unwrap()),
        example("result-unplaced")
    );
    // A sketch, and a feature the document hasn't: the document's planes the candidates, in
    // timeline order, the suppressed one among them.
    let sketch = plane_read(&sessions, &session, "s0000001");
    assert_eq!(refusal(sketch), example("refused-not-a-plane"));
    let none = refusal(plane_read(&sessions, &session, "zzzzzzzz"));
    assert_eq!(
        none,
        example("refused-not-a-plane").replace(
            "s0000001 is a sketch, not a construction plane",
            "the document has no feature zzzzzzzz"
        )
    );
    let suppressed = plane_read(&sessions, &session, "w0000004");
    assert_eq!(refusal(suppressed), example("refused-suppressed"));
}

#[test]
fn a_document_with_no_plane_says_so_in_its_refusal() {
    let dir = tempfile::tempdir().unwrap();
    let sketch = rectangle("s0000001", "xy", [1.0, 2.0], 4.0, 3.0);
    let (sessions, session) = opened(dir.path(), &document(&[sketch.as_str()]));
    let refused = plane_read(&sessions, &session, "s0000001");
    let problems = refused.result.unwrap_err();
    let error = &problems.errors()[0];
    assert_eq!(error.parameter(), Some("plane"));
    assert!(error.candidates().is_empty());
    assert_eq!(
        error.suggestion(),
        Some("the document has no construction plane: add a plane, and read it by its ID")
    );
}

#[test]
fn each_row_of_the_notes_table_on_origin_planes_reads_as_the_note_writes_it() {
    // Section 7.3's table, the rows on origin planes, exact: n, d, origin, the default
    // token, x, and y. And a plane on a plane (section 7.8): offset 10 from a plane offset
    // 20 from `xy` is z = 30; with the first reversed, the second is n −Z, d −10.
    let dir = tempfile::tempdir().unwrap();
    let offset = |id: &str, from: &str, distance: &str, reversed: bool| {
        format!(
            r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": {reversed}}}"#
        )
    };
    let features = [
        offset("w0000001", "yz", "20", false),
        offset("w0000002", "xy", "20", false),
        offset("w0000003", "w0000002", "10", false),
        offset("w0000004", "xy", "20", true),
        offset("w0000005", "w0000004", "10", false),
        offset("w0000006", "xz", "-7.5", false),
    ];
    let (sessions, session) = opened(
        dir.path(),
        &document(&features.iter().map(String::as_str).collect::<Vec<_>>()),
    );
    type Row = ([f64; 3], f64, [f64; 3], &'static str, [f64; 3], [f64; 3]);
    let rows: [(&str, Row); 6] = [
        // P10: +X, 20; (20, 0, 0); +Y; +Z.
        (
            "w0000001",
            (
                [1.0, 0.0, 0.0],
                20.0,
                [20.0, 0.0, 0.0],
                "+y",
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ),
        ),
        (
            "w0000002",
            (
                [0.0, 0.0, 1.0],
                20.0,
                [0.0, 0.0, 20.0],
                "+x",
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
            ),
        ),
        (
            "w0000003",
            (
                [0.0, 0.0, 1.0],
                30.0,
                [0.0, 0.0, 30.0],
                "+x",
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
            ),
        ),
        // Reversed: n −Z, d −20, the plane z = 20 still; F1's token for −Z is `+x`, and
        // y = (−Z) × (+X) = −Y.
        (
            "w0000004",
            (
                [0.0, 0.0, -1.0],
                -20.0,
                [0.0, 0.0, 20.0],
                "+x",
                [1.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
            ),
        ),
        // 10 along the reversed plane's normal: z = 10.
        (
            "w0000005",
            (
                [0.0, 0.0, -1.0],
                -10.0,
                [0.0, 0.0, 10.0],
                "+x",
                [1.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
            ),
        ),
        // `xz`'s normal is −Y (D6): −7.5 along it is the plane y = 7.5, n −Y, d −7.5; F1's
        // token for −Y is `+x`, and y = (−Y) × (+X) = +Z.
        (
            "w0000006",
            (
                [0.0, -1.0, 0.0],
                -7.5,
                [0.0, 7.5, 0.0],
                "+x",
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            ),
        ),
    ];
    for (plane, (normal, offset, origin, default_x, x, y)) in rows {
        let read = plane_read(&sessions, &session, plane).result.unwrap();
        let placed = read.placed.unwrap();
        let frame = placed.sketch_plane();
        assert_eq!(placed.at.normal, normal, "{plane}");
        assert_eq!(placed.at.offset, offset, "{plane}");
        assert_eq!(frame.origin(), origin, "{plane}");
        assert_eq!(placed.default_x.word(), default_x, "{plane}");
        assert_eq!(frame.x_axis(), x, "{plane}");
        assert_eq!(frame.y_axis(), y, "{plane}");
        assert_eq!(frame.normal(), normal, "{plane}");
    }
}

#[test]
fn a_reversed_plane_through_the_origin_writes_its_offset_0_not_minus_0() {
    // `yz` offset 0, reversed: n −X, d = −(0) = −0, which a coordinate would write `-0`.
    // The rebuild adds 0 to each plane it places, so the model keeps 0 and the read writes
    // it 0, as a direction's components are written.
    let dir = tempfile::tempdir().unwrap();
    let plane = r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "offset", "from": "yz", "distance": 0}, "reversed": true}"#;
    let (sessions, session) = opened(dir.path(), &document(&[plane]));
    let read = plane_read(&sessions, &session, "w0000001").result.unwrap();
    let placed = read.placed.as_ref().unwrap();
    assert!(placed.at.offset == 0.0 && placed.at.offset.is_sign_positive());
    let text = written(&read);
    assert!(text.contains(r#""offset": 0,"#), "{text}");
    assert!(!text.contains("-0"), "{text}");
}

#[test]
fn an_angled_plane_reads_as_section_7_3_works_it() {
    // 30° from `xy` about the origin axis `x`, which lies in it: n = cos 30° · Z + sin 30° ·
    // (X × Z) = (0, −1/2, √3/2), d = 0 (the hinge holds the origin). n is nearest Z, so the
    // token is `+x`, x = +X (in the plane), and y = n × x = (0, √3/2, 1/2). Within 4ε of
    // the closed forms, which `libm`'s cos and sin meet.
    let dir = tempfile::tempdir().unwrap();
    let angled = r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "angle", "from": "xy", "hinge": "x", "angle": 30}, "reversed": false}"#;
    let (sessions, session) = opened(dir.path(), &document(&[angled]));
    let read = plane_read(&sessions, &session, "w0000001").result.unwrap();
    let placed = read.placed.unwrap();
    let frame = placed.sketch_plane();
    let half_root3 = 3.0_f64.sqrt() / 2.0;
    let near = |got: [f64; 3], want: [f64; 3], what: &str| {
        for (g, w) in got.iter().zip(want) {
            assert!(
                (g - w).abs() <= 4.0 * f64::EPSILON,
                "{what}: {got:?} against {want:?}"
            );
        }
    };
    near(placed.at.normal, [0.0, -0.5, half_root3], "normal");
    assert!(
        placed.at.offset.abs() <= 4.0 * f64::EPSILON,
        "{}",
        placed.at.offset
    );
    near(frame.origin(), [0.0; 3], "origin");
    assert_eq!(placed.default_x.word(), "+x");
    near(frame.x_axis(), [1.0, 0.0, 0.0], "x");
    near(frame.y_axis(), [0.0, half_root3, 0.5], "y");
}
