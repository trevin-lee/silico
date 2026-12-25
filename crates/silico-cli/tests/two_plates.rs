//! Two plates in one part, touching and staying two bodies, drilled together from one
//! sketch (docs/roadmap/import-and-bodies.md, B1): a scripted MCP client starts the real
//! `silico serve` in a temporary workspace and replays `tests/two_plates/session.jsonl`, a
//! recorded agent session that designs the plates of `tests/two_plates/spec.md`, drills
//! both, reads each hole's wall in each body, tries six edits and rolls each back, and
//! exports both bodies, sending each line only after the reply to the one before.
//!
//! **Compared byte for byte:** every reply's `structuredContent` with the recording's, as
//! the bracket's are (`common/replay.rs`), each held to its tool's `outputSchema`.
//!
//! **Checked by hand,** never read from the recording: each body's volume, area, centre, and
//! box from the spec's dimensions (prisms, cylinders, and the drill points' cones), every hole
//! wall's name, axis, and radius, where the plates meet, and what each edit does to them.
//! The 3MF holds a printable object for each body, and FreeCAD 1.1.3 (the oracle) reads the
//! STEP back as two valid solids of the plates' volumes and boxes.
//!
//! **Recording.** With `SILICO_TWO_PLATES_RECORD=1` set, the session is first driven live by
//! [`record`], which plays the agent (each request built from the replies before it), and
//! `session.jsonl` is written from the real replies; the replay and every check below then
//! run on what was written. Build the workers first, then record:
//!
//! ```text
//! pixi run cargo build --workspace --bins
//! SILICO_TWO_PLATES_RECORD=1 pixi run cargo nextest run -p silico-cli -E 'test(two_plates)'
//! ```
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/hand.rs"]
mod hand;
#[path = "common/replay.rs"]
mod replay;
#[path = "common/run.rs"]
mod run;
#[path = "common/serve.rs"]
mod serve;
#[path = "common/sketches.rs"]
mod sketches;
#[path = "common/threemf.rs"]
mod threemf;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use hand::{PI, Sum, centred, measured};
use replay::{Recorder, Serve, compared_initialize, replay};
use sketches::rectangle;

/// The export's tolerance (FreeCAD's default).
const TOLERANCE: f64 = 0.1;

fn session_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/two_plates/session.jsonl")
}

// --- By hand ---------------------------------------------------------------------------------

/// The lower plate's thickness, and so where the plates meet.
const JOINT: f64 = 15.0;
/// The holes' radii: clear of an M8 screw in the upper plate, its tap drill in the lower.
const CLEAR: f64 = 4.5;
const TAP: f64 = 3.4;

/// The upper plate `thick`, less two holes r 4.5 through it, centred on (30, 20) as the
/// points are.
fn upper(thick: f64) -> Sum {
    let mut sum = Sum::default();
    sum.cuboid([0.0, 0.0, JOINT], [60.0, 40.0, JOINT + thick]);
    let hole = PI * CLEAR * CLEAR * thick;
    sum.add(-2.0 * hole, [30.0, 20.0, JOINT + thick / 2.0]);
    sum
}

/// The lower plate, less two holes r 3.4, each 12 deep from the joint to its shoulder at z =
/// 3, and its drill point, a cone of 118° whose centroid is a quarter of its height below.
fn lower() -> Sum {
    let mut sum = Sum::default();
    sum.cuboid([0.0; 3], [60.0, 40.0, JOINT]);
    let section = PI * TAP * TAP;
    sum.add(-2.0 * section * 12.0, [30.0, 20.0, JOINT - 6.0]);
    let point = TAP / libm::tan(59.0 * PI / 180.0);
    let centroid = JOINT - 12.0 - point / 4.0;
    sum.add(-2.0 * section * point / 3.0, [30.0, 20.0, centroid]);
    sum
}

/// The drilled upper plate's area: its 60 by 40 by `thick` box's, less each hole's two
/// circles, and each hole's wall.
fn upper_area(thick: f64) -> f64 {
    4_800.0 + 200.0 * thick + 2.0 * (2.0 * PI * CLEAR * thick - 2.0 * PI * CLEAR * CLEAR)
}

/// The drilled lower plate's area: its box's, less each hole's circle in its top, each
/// hole's wall, and its drill point's cone, whose slant is r/sin 59°.
fn lower_area() -> f64 {
    let circle = PI * TAP * TAP;
    let cone = circle / libm::sin(59.0 * PI / 180.0);
    4_800.0 + 200.0 * JOINT + 2.0 * (2.0 * PI * TAP * 12.0 - circle + cone)
}

/// The plates joined and then drilled r 4.5 once at each point, through both.
fn drilled_once() -> f64 {
    60.0 * 40.0 * 25.0 - 2.0 * PI * CLEAR * CLEAR * 25.0
}

// --- The session's requests, as the agent wrote them -----------------------------------------

const INITIALIZE: &str = r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "two-plates-agent", "version": "1"}}}"#;
const INITIALIZED: &str = r#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#;
const SESSION: &str = r#"{"session": "s1"}"#;
const MASS: &str = r#"{"session": "s1", "model": "current", "feature": null}"#;
const CHECK: &str = r#"{"session": "s1", "model": "current", "fresh": false}"#;
const TIMELINE: &str = r#"{"session": "s1", "model": "current"}"#;
const TEXT: &str = r#"{"session": "s1", "feature": null, "revision": null}"#;
const COMMIT: &str = r#"{"session": "s1", "path": null, "replace": false}"#;
/// Every hole's wall in every body: the cylinders.
const WALLS: &str = r#"{"session": "s1", "model": "current", "feature": null, "kind": "face", "type": "cylinder", "stable": true, "facing": null, "measures": [], "order": null, "limit": 20}"#;

const LOWER: &str = r#"{"id": "p0000001", "type": "pad", "name": "Lower plate", "sketch": "s0000001", "extent": {"type": "one_side", "length": 15, "reversed": false}}"#;
const UPPER: &str = r#"{"id": "p0000002", "type": "pad", "name": "Upper plate", "sketch": "s0000002", "extent": {"type": "one_side", "length": "=top_t", "reversed": false}}"#;
const CLEARANCE: &str = r#"{"id": "h0000001", "type": "hole", "name": "Clearance holes", "base": "p0000002", "sketch": "s0000003", "diameter": 9, "head": {"type": "none"}, "extent": {"type": "through_all", "reversed": false}}"#;
const JOINED: &str = r#"{"id": "f0000001", "type": "fuse", "name": "Plates joined", "base": "h0000001", "tool": "h0000002"}"#;
const JOINED_FIRST: &str = r#"{"id": "f0000001", "type": "fuse", "name": "Plates joined", "base": "p0000002", "tool": "p0000001"}"#;
const SLOT: &str = r#"{"id": "q0000001", "type": "pocket", "name": "Slot", "base": "h0000001", "sketch": "s0000004", "extent": {"type": "through_all", "reversed": false}}"#;
const LUG: &str = r#"{"id": "p0000003", "type": "pad", "name": "Lug", "base": "h0000002", "sketch": "s0000005", "extent": {"type": "one_side", "length": 15, "reversed": false}}"#;

/// The tapped holes: `depth` from the points' sketch, on the upper plate's top.
fn tapped(depth: &str) -> String {
    format!(
        r#"{{"id": "h0000002", "type": "hole", "name": "Tap drills", "base": "p0000001", "sketch": "s0000003", "diameter": 6.8, "head": {{"type": "none"}}, "extent": {{"type": "blind", "depth": "{depth}", "drill_point": {{"type": "angle", "angle": 118, "depth_to": "shoulder"}}, "reversed": false}}}}"#
    )
}

/// A sketch's plane on `face`, a name as the core gave it, its x the model's.
fn on(face: &Value) -> String {
    format!(r#"{{"face": {face}, "x": "+x", "reversed": false}}"#)
}

/// The points to drill, on `face`: the first at (15, 20) from the origin, the second 30
/// along x from it and 20 from the origin along y.
fn points(face: &Value) -> String {
    let plane = on(face);
    format!(
        r#"{{"id": "s0000003", "type": "sketch", "name": "Hole points", "plane": {plane}, "points": [{{"id": "e0000001", "x": 15, "y": 20, "construction": false}}, {{"id": "e0000002", "x": 45, "y": 20, "construction": false}}], "lines": [], "circles": [], "arcs": [], "constraints": [{{"id": "kc000001", "type": "distance_x", "a": "origin", "b": "e0000001", "value": 15, "driving": true}}, {{"id": "kc000002", "type": "distance_y", "a": "origin", "b": "e0000001", "value": 20, "driving": true}}, {{"id": "kc000003", "type": "distance_x", "a": "e0000001", "b": "e0000002", "value": 30, "driving": true}}, {{"id": "kc000004", "type": "distance_y", "a": "origin", "b": "e0000002", "value": 20, "driving": true}}]}}"#
    )
}

/// The largest planar face of `feature`'s solid facing `z` (1 up, -1 down).
fn facing(r: &mut Recorder, note: &str, feature: &str, z: i32) -> Value {
    let found = r.call(
        note,
        "query",
        &format!(
            r#"{{"session": "s1", "model": "current", "feature": "{feature}", "kind": "face", "type": "plane", "stable": true, "facing": {{"direction": [0, 0, {z}], "within": 0}}, "measures": [], "order": {{"by": "area", "descending": true}}, "limit": 1}}"#
        ),
    );
    found["result"]["elements"][0]["name"].clone()
}

/// The whole document replaced by `edit` of its text, read first.
fn rewrite(r: &mut Recorder, note: &str, edit: impl Fn(&str) -> String) {
    let read = r.call("read the document's text", "text", TEXT);
    let text = read["result"]["text"].as_str().unwrap();
    let edited = edit(text);
    assert_ne!(edited, text, "{note}");
    let edited = serde_json::to_string(&edited).unwrap();
    let revision = r.revision;
    r.call(
        note,
        "replace_text",
        &format!(r#"{{"session": "s1", "revision": {revision}, "text": {edited}}}"#),
    );
}

fn set(r: &mut Recorder, note: &str, feature: &str, field: &str, value: &str) {
    let revision = r.revision;
    r.call(
        note,
        "set_field",
        &format!(
            r#"{{"session": "s1", "revision": {revision}, "feature": "{feature}", "field": "{field}", "value": {value}}}"#
        ),
    );
}

/// `undo` or `redo` (`tool`) to the revision `to`.
fn step_to(r: &mut Recorder, note: &str, tool: &str, to: u64) {
    let revision = r.revision;
    r.call(
        note,
        tool,
        &format!(r#"{{"session": "s1", "revision": {revision}, "to": {to}}}"#),
    );
}

/// The agent's session, live, as `session.jsonl`'s lines.
fn record() -> Vec<String> {
    let mut r = Recorder {
        serve: Serve::start(),
        id: 0,
        lines: Vec::new(),
        revision: 0,
    };
    let reply = r.serve.send(INITIALIZE).unwrap();
    let expect = compared_initialize(&reply, &r.serve.work);
    r.push("initialize", INITIALIZE, Some(&expect));
    assert!(r.serve.send(INITIALIZED).is_none());
    r.push("initialized", INITIALIZED, None);
    r.call(
        "open: a new document for the plates",
        "open",
        r#"{"path": "plates.silico", "create": true}"#,
    );

    // The plates, drilled nowhere, saved.
    r.call("begin: the two plates", "begin", SESSION);
    rewrite(
        &mut r,
        "a parameter: the upper plate's thickness, 10",
        |text| {
            text.replace(
                r#""features""#,
                r#""parameters": [{"name": "top_t", "kind": "length", "value": 10}], "features""#,
            )
        },
    );
    r.add(
        "the lower plate's outline, 60 by 40 from the origin",
        &rectangle(
            "s0000001",
            "Lower outline",
            r#""xy""#,
            'a',
            (0, 0),
            (60, 40),
        ),
    );
    r.add("the lower plate, padded 15", LOWER);
    let joint = facing(
        &mut r,
        "find the lower plate's top, where the upper one stands",
        "p0000001",
        1,
    );
    r.add(
        "the upper plate's outline, on the lower plate's top",
        &rectangle(
            "s0000002",
            "Upper outline",
            &on(&joint),
            'b',
            (0, 0),
            (60, 40),
        ),
    );
    r.add(
        "the upper plate, padded top_t up, with no base: a body of its own",
        UPPER,
    );
    r.call("measure them: two bodies", "mass_properties", MASS);
    r.call("commit: the plates are saved", "commit", COMMIT);
    r.call("read what's saved", "text", TEXT);

    // Both holes or neither.
    let top = facing(&mut r, "find the upper plate's top", "p0000002", 1);
    r.call("begin: drill both plates, or neither", "begin", SESSION);
    r.add(
        "the points to drill, on the upper plate's top",
        &points(&top),
    );
    r.add("the upper plate's holes, 9 through it", CLEARANCE);
    let wrong = r.adding(None, &tapped("=top + 12"));
    r.refused(
        "the lower plate's, by a parameter there isn't: refused",
        "add_feature",
        &wrong,
    );
    r.call(
        "roll it back: neither plate is drilled",
        "rollback",
        SESSION,
    );
    r.call("read it: as it was saved", "text", TEXT);
    r.call("begin again: drill both", "begin", SESSION);
    r.add(
        "the points to drill, on the upper plate's top",
        &points(&top),
    );
    let before = r.revision;
    r.add("the upper plate's holes, 9 through it", CLEARANCE);
    r.add(
        "the lower plate's, 6.8, 12 deep below the joint",
        &tapped("=top_t + 12"),
    );
    let after = r.revision;
    step_to(&mut r, "undo both holes at once", "undo", before);
    r.call("measure them: neither is drilled", "mass_properties", MASS);
    step_to(&mut r, "redo them", "redo", after);
    r.call("commit: both holes are saved", "commit", COMMIT);
    r.call("check the saved model", "check", CHECK);
    r.call("find the holes' walls, in both bodies", "query", WALLS);
    r.call("measure each plate", "mass_properties", MASS);
    let under = facing(&mut r, "find the upper plate's underside", "h0000001", -1);
    let apart = format!(
        r#"{{"session": "s1", "model": "current", "elements": [{under}, {joint}], "feature": null}}"#
    );
    r.call(
        "measure from it to the lower plate's top",
        "distance",
        &apart,
    );

    // The upper plate 12 thick: it stays on the lower, and the tapped holes 12 deep.
    r.call("begin: try the upper plate 12 thick", "begin", SESSION);
    rewrite(&mut r, "top_t 12, not 10", |text| {
        text.replace(
            r#""kind": "length", "value": 10"#,
            r#""kind": "length", "value": 12"#,
        )
    });
    r.call("check it", "check", CHECK);
    r.call("measure them", "mass_properties", MASS);
    r.call("measure between the plates", "distance", &apart);
    r.call("roll it back", "rollback", SESSION);

    // The points moved: both plates' holes with them.
    r.call("begin: try the holes 5 along x", "begin", SESSION);
    set(
        &mut r,
        "the first point at x = 20",
        "s0000003",
        "constraints.kc000001.value",
        "20",
    );
    r.call("check it", "check", CHECK);
    r.call("find the walls again", "query", WALLS);
    r.call("measure them", "mass_properties", MASS);
    r.call("roll it back", "rollback", SESSION);

    // The drilled plates joined.
    r.call("begin: try the drilled plates as one", "begin", SESSION);
    r.add("join them", JOINED);
    r.call("check it", "check", CHECK);
    r.call("find the walls again", "query", WALLS);
    r.call("measure it: one body", "mass_properties", MASS);
    r.call("roll it back", "rollback", SESSION);

    // The plates joined first, and drilled once.
    r.call("begin: try joining first, then one drill", "begin", SESSION);
    let revision = r.revision;
    r.call(
        "without the lower plate's holes",
        "remove_feature",
        &format!(r#"{{"session": "s1", "revision": {revision}, "feature": "h0000002"}}"#),
    );
    let first = r.adding(Some("h0000001"), JOINED_FIRST);
    r.call(
        "join the plates before the holes that are left",
        "add_feature",
        &first,
    );
    r.call("check it", "check", CHECK);
    r.call("find the walls: one a point", "query", WALLS);
    r.call("measure it: one body", "mass_properties", MASS);
    r.call("roll it back", "rollback", SESSION);

    // One feature makes one solid.
    r.call("begin: try a slot across, and a lug", "begin", SESSION);
    r.add(
        "the slot's outline, right across the upper plate",
        &rectangle(
            "s0000004",
            "Slot outline",
            &on(&top),
            'd',
            (28, -5),
            (4, 50),
        ),
    );
    r.add("the slot, through the upper plate", SLOT);
    r.add(
        "the lug's outline, 40 clear of the lower plate",
        &rectangle(
            "s0000005",
            "Lug outline",
            r#""xy""#,
            'e',
            (100, 0),
            (10, 10),
        ),
    );
    r.add("the lug, on the lower plate", LUG);
    r.call("check it: each would be two solids", "check", CHECK);
    r.call("roll it back", "rollback", SESSION);

    // The face the points are on, gone.
    r.call(
        "begin: try another outline for the upper plate",
        "begin",
        SESSION,
    );
    let redrawn = r.adding(
        Some("p0000002"),
        &rectangle(
            "s0000006",
            "Upper outline, again",
            &on(&joint),
            'f',
            (0, 0),
            (60, 40),
        ),
    );
    r.call(
        "the upper plate's outline, drawn again",
        "add_feature",
        &redrawn,
    );
    set(
        &mut r,
        "pad the new one",
        "p0000002",
        "sketch",
        r#""s0000006""#,
    );
    r.call(
        "check it: the face the points are on is gone",
        "check",
        CHECK,
    );
    r.call("see what's blocked", "timeline", TIMELINE);
    r.call("roll it back", "rollback", SESSION);

    r.call(
        "export both bodies for printing",
        "export",
        &format!(
            r#"{{"session": "s1", "format": "3mf", "path": "plates.3mf", "replace": false, "features": null, "tolerance": {TOLERANCE}}}"#
        ),
    );
    r.call(
        "export both as STEP",
        "export",
        r#"{"session": "s1", "format": "step", "path": "plates.step", "replace": false, "features": null, "tolerance": null}"#,
    );
    r.call("close the session", "close", SESSION);
    r.serve.end();
    r.lines
}

// --- The answers ---------------------------------------------------------------------------

/// Each of `answer`'s bodies: its feature, against the volume and centre, and the area,
/// worked by hand.
fn bodies(what: &str, answer: &Value, hand: &[(&str, Sum, f64)]) {
    let bodies = answer["result"]["bodies"].as_array().unwrap();
    let features: Vec<&str> = bodies
        .iter()
        .map(|b| b["feature"].as_str().unwrap())
        .collect();
    let expected: Vec<&str> = hand.iter().map(|(feature, ..)| *feature).collect();
    assert_eq!(features, expected, "{what}: {answer}");
    for (body, (feature, sum, area)) in bodies.iter().zip(hand) {
        measured(&format!("{what}: {feature}"), &body["volume"], sum.volume);
        measured(&format!("{what}: {feature}"), &body["area"], *area);
        centred(
            &format!("{what}: {feature}"),
            &body["center_of_mass"],
            sum.centre(),
        );
    }
}

/// The holes' walls in `answer`, by name: each a cylinder along z, at its axis's x and y
/// and of its radius.
fn walls(answer: &Value) -> Vec<(String, [f64; 2], f64)> {
    let mut walls: Vec<(String, [f64; 2], f64)> = answer["result"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let axis = &e["axis"];
            assert_eq!(axis["direction"][0], 0, "{e}");
            assert_eq!(axis["direction"][1], 0, "{e}");
            let at = |i: usize| axis["point"][i].as_f64().unwrap();
            let radius = e["radius"].as_f64().unwrap();
            (
                e["name"].as_str().unwrap().to_owned(),
                [at(0), at(1)],
                radius,
            )
        })
        .collect();
    walls.sort_by(|a, b| a.0.cmp(&b.0));
    walls
}

/// The wall of the hole `hole` at the point `point`, by name.
fn wall(hole: &str, point: &str) -> String {
    format!("{hole}.hole.Face(G wall s0000003.sketch.Vertex.{point})")
}

/// Both plates' walls by hand, the first point at `x` and the second 30 along: r 4.5 in the
/// upper, r 3.4 in the lower.
fn both_plates_walls(x: f64) -> Vec<(String, [f64; 2], f64)> {
    [("h0000001", CLEAR), ("h0000002", TAP)]
        .into_iter()
        .flat_map(|(hole, r)| {
            [("e0000001", x), ("e0000002", x + 30.0)]
                .map(|(point, x)| (wall(hole, point), [x, 20.0], r))
        })
        .collect()
}

/// What FreeCAD 1.1.3 reads of the STEP at `path`: each solid's validity, volume, and box.
fn freecad_reads_step(path: &Path) -> Value {
    silico_oracle::freecad::script(&format!(
        r#"
import json, Part
def read(s):
    b = s.BoundBox
    return {{"valid": s.isValid(), "volume": s.Volume,
             "box": [b.XMin, b.YMin, b.ZMin, b.XMax, b.YMax, b.ZMax]}}
print("SILICO_ORACLE " + json.dumps([read(s) for s in Part.read({path:?}).Solids]))
"#,
        path = path.to_str().unwrap()
    ))
    .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_two_plates_session_replays_drills_both_bodies_and_measures_as_by_hand() {
    if std::env::var_os("SILICO_TWO_PLATES_RECORD").is_some() {
        let mut text = record().join("\n");
        text.push('\n');
        std::fs::write(session_file(), text).unwrap();
    }
    let run = replay(&session_file());

    // The hand's own figures, as the spec works them.
    let whole = [upper(10.0).volume, lower().volume];
    for (got, want) in [
        (whole[0], 24_000.0 - 405.0 * PI),
        (whole[0], 22_727.654_975),
        (whole[1], 35_078.934_827),
        (upper(12.0).volume, 27_273.185_970),
        (whole[0] + whole[1], 57_806.589_802),
        (drilled_once(), 56_819.137_438),
        (upper_area(10.0), 6_800.0 + 99.0 * PI),
        (upper_area(12.0), 7_200.0 + 135.0 * PI),
        (lower_area(), 8_324.811_108),
    ] {
        assert!((got - want).abs() < 1e-6, "{got} against {want}");
    }

    // Two bodies that touch, before any hole; then each drilled; the edits; each joined once.
    let masses = run.answers("mass_properties");
    assert_eq!(masses.len(), 7);
    let undrilled = || {
        let mut plates = [Sum::default(), Sum::default()];
        plates[0].cuboid([0.0; 3], [60.0, 40.0, 15.0]);
        plates[1].cuboid([0.0, 0.0, 15.0], [60.0, 40.0, 25.0]);
        let [lower, upper] = plates;
        [("p0000001", lower, 7_800.0), ("p0000002", upper, 6_800.0)]
    };
    let drilled = |thick: f64| {
        [
            ("h0000001", upper(thick), upper_area(thick)),
            ("h0000002", lower(), lower_area()),
        ]
    };
    bodies("the plates", masses[0], &undrilled());
    bodies("both holes undone", masses[1], &undrilled());
    bodies("drilled", masses[2], &drilled(10.0));
    bodies("12 thick", masses[3], &drilled(12.0));
    // The holes 5 along x: each volume the same, its centre pushed back by what they moved.
    let moved = drilled(10.0).map(|(feature, mut sum, area)| {
        let plate = if feature == "h0000001" {
            24_000.0
        } else {
            36_000.0
        };
        sum.moment[0] += (sum.volume - plate) * 5.0;
        (feature, sum, area)
    });
    bodies("the points moved", masses[4], &moved);
    let mut joined = upper(10.0);
    let under = lower();
    joined.add(under.volume, under.centre());
    // One body: the joint's face, the upper plate's underside, is inside it from either side.
    let joint = 2_400.0 - 2.0 * PI * CLEAR * CLEAR;
    let area = upper_area(10.0) + lower_area() - 2.0 * joint;
    bodies("joined", masses[5], &[("f0000001", joined, area)]);
    let mut once = Sum::default();
    once.add(drilled_once(), [30.0, 20.0, 12.5]);
    // The 60 by 40 by 25 box's area, less four circles, and two walls 25 long.
    let area = 9_800.0 + 369.0 * PI;
    bodies(
        "joined, then drilled",
        masses[6],
        &[("h0000001", once, area)],
    );

    // Both holes or neither: the misspelt parameter refused, with the one there is offered,
    // and rolled back to what was saved.
    let refused: Vec<&(String, Value, Value)> = run
        .calls
        .iter()
        .filter(|(_, _, answer)| answer["ok"] == false)
        .collect();
    let [(tool, _, refused)] = refused[..] else {
        panic!("{} refusals", refused.len());
    };
    assert_eq!(tool, "add_feature");
    let error = &refused["errors"][0];
    assert_eq!(error["code"], "reference_broken", "{error}");
    assert_eq!(error["feature"], "h0000002", "{error}");
    assert_eq!(error["parameter"], "extent.depth", "{error}");
    assert_eq!(error["candidates"], json!(["top_t"]), "{error}");
    let texts = run.answers("text");
    assert_eq!(texts.len(), 4);
    assert_eq!(texts[2]["result"], texts[1]["result"]);
    assert!(!texts[2].to_string().contains("s0000003"), "{}", texts[2]);

    // Every wall in both bodies, by its hole and its point.
    let queries: Vec<&Value> = run
        .calls
        .iter()
        .filter(|(tool, arguments, _)| tool == "query" && arguments["type"] == "cylinder")
        .map(|(_, _, answer)| answer)
        .collect();
    assert_eq!(queries.len(), 4);
    assert_eq!(walls(queries[0]), both_plates_walls(15.0));
    assert_eq!(walls(queries[1]), both_plates_walls(20.0), "moved");
    assert_eq!(walls(queries[2]), both_plates_walls(15.0), "joined");
    assert_eq!(
        walls(queries[3]),
        [
            (wall("h0000001", "e0000001"), [15.0, 20.0], CLEAR),
            (wall("h0000001", "e0000002"), [45.0, 20.0], CLEAR)
        ],
        "joined, then drilled"
    );

    // The plates touch, whatever the upper one's thickness.
    let distances = run.answers("distance");
    assert_eq!(distances.len(), 2);
    for apart in distances {
        assert_eq!(apart["result"]["distance"], 0, "{apart}");
        assert_eq!(apart["result"]["normal_distance"], 0, "{apart}");
        assert_eq!(apart["result"]["from"][2], 15, "{apart}");
    }

    let checks = run.answers("check");
    assert_eq!(checks.len(), 7);
    for check in &checks[..5] {
        assert_eq!(check["result"]["problems_total"], 0, "{check}");
    }
    assert_eq!(checks[0]["result"]["warnings_total"], 0, "{}", checks[0]);

    // A slot that leaves the upper plate in two, and a lug that misses the lower.
    let two = &checks[5]["result"];
    assert_eq!(two["problems_total"], 2, "{two}");
    for (problem, feature) in two["problems"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["q0000001", "p0000003"])
    {
        assert_eq!(problem["code"], "kernel_failed", "{problem}");
        assert_eq!(problem["feature"], feature, "{problem}");
        assert!(
            problem.to_string().contains("the result is 2 solids"),
            "{problem}"
        );
    }

    // The points' face gone: said, by its name, and both plates' holes blocked.
    let gone = &checks[6]["result"];
    assert_eq!(gone["problems_total"], 1, "{gone}");
    let problem = &gone["problems"][0];
    assert_eq!(problem["code"], "reference_broken", "{problem}");
    assert_eq!(problem["feature"], "s0000003", "{problem}");
    assert_eq!(problem["parameter"], "plane.face", "{problem}");
    assert_eq!(
        problem["elements"],
        json!(["p0000002.pad.Face(G s0000002.sketch.Face1)"])
    );
    // Candidates share something the broken name is made from, and nothing made from the old
    // outline is left.
    assert_eq!(problem["candidates"], json!([]), "{problem}");
    let timeline = &run.answers("timeline")[0]["result"];
    // Neither hole has a problem of its own: each waits on the sketch, and its plate is left
    // undrilled.
    for hole in ["h0000001", "h0000002"] {
        let feature = timeline["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["id"] == hole)
            .unwrap();
        assert_eq!(feature["health"], "error", "{timeline}");
        assert_eq!(feature["problems"], 0, "{timeline}");
    }
    assert_eq!(timeline["bodies"], json!(["p0000001", "p0000002"]));

    // The file on disk: the plates as committed, no edit after it having been saved.
    let saved: Value =
        serde_json::from_str(&std::fs::read_to_string(run.work.join("plates.silico")).unwrap())
            .unwrap();
    assert_eq!(saved["parameters"][0]["value"], 10);
    let features = saved["features"].as_array().unwrap();
    let ids: Vec<&str> = features.iter().map(|f| f["id"].as_str().unwrap()).collect();
    assert_eq!(
        ids,
        [
            "s0000001", "p0000001", "s0000002", "p0000002", "s0000003", "h0000001", "h0000002"
        ]
    );
    let boxes = [
        ("h0000001", json!([0, 0, 15, 60, 40, 25]), whole[0]),
        ("h0000002", json!([0, 0, 0, 60, 40, 15]), whole[1]),
    ];
    // A box's 6 faces, 12 edges, and 8 vertices, and for each hole a wall, its two rims and
    // seam, and the seam's two ends; a drill point adds a cone, its seam and the edge of no
    // length at its tip, and the tip.
    let counts = [[8, 18, 12], [10, 22, 14]];
    for (feature, (id, bbox, volume)) in features[5..].iter().zip(&boxes) {
        assert_eq!(feature["id"], *id);
        assert_eq!(feature["fingerprint"]["bbox"], *bbox, "{feature}");
        measured(id, &feature["fingerprint"]["volume"], *volume);
    }
    for (feature, counts) in features[5..].iter().zip(counts) {
        let print = &feature["fingerprint"];
        let got = ["faces", "edges", "vertices"].map(|kind| print[kind].as_u64().unwrap());
        assert_eq!(got, counts, "{feature}");
    }

    // The 3MF: an object a body, each printable as M4.8 promises, in its body's box. A hole's
    // wall meshed on chords leaves its metal a little over, never short: about 0.5 mm³ here,
    // where one drill point is 24.7.
    let archive = std::fs::read(run.work.join("plates.3mf")).unwrap();
    let meshes = threemf::model(&archive);
    assert_eq!(meshes.len(), 2);
    for (mesh, (id, bbox, volume)) in meshes.iter().zip(&boxes) {
        let enclosed = threemf::printable(mesh);
        assert!(
            enclosed > *volume && enclosed - volume < 1.0,
            "{id}: {enclosed} against {volume}"
        );
        for axis in 0..3 {
            let along = mesh.vertices.iter().map(|v| v[axis]);
            let ends = [
                along.clone().fold(f64::INFINITY, f64::min),
                along.fold(f64::NEG_INFINITY, f64::max),
            ];
            let want = [axis, axis + 3].map(|i| bbox[i].as_f64().unwrap());
            assert_eq!(ends, want, "{id}, axis {axis}");
        }
    }
    // The STEP: a product a body, each a valid solid of its volume and box, as FreeCAD reads
    // them.
    let read = freecad_reads_step(&run.work.join("plates.step"));
    let solids = read.as_array().unwrap();
    assert_eq!(solids.len(), 2, "{read}");
    for (solid, (id, bbox, by_hand)) in solids.iter().zip(&boxes) {
        assert_eq!(solid["valid"], true, "{read}");
        let volume = solid["volume"].as_f64().unwrap();
        assert!(
            (volume - by_hand).abs() < 1e-6 * by_hand,
            "{id}: FreeCAD's {volume}, by hand {by_hand}"
        );
        for i in 0..6 {
            let (got, want) = (solid["box"][i].as_f64(), bbox[i].as_f64());
            assert!((got.unwrap() - want.unwrap()).abs() < 1e-6, "{id}: {read}");
        }
    }
    let step = std::fs::read_to_string(run.work.join("plates.step")).unwrap();
    for product in ["'h0000001','Clearance holes'", "'h0000002','Tap drills'"] {
        assert!(step.contains(&format!("PRODUCT({product}")), "{product}");
    }
}
