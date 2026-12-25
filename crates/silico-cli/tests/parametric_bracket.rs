//! The parametric bracket, M7.6's done test (docs/roadmap/m7-parameters.md, *Exit tests*):
//! a scripted MCP client starts the real `silico serve` in a temporary workspace and replays
//! `tests/parametric_bracket/session.jsonl`, a recorded agent session that designs the
//! bracket of `tests/parametric_bracket/spec.md`, M4.9's with every length an expression over
//! its parameters, saves it, then builds three variants of it, each by one `set_parameter`,
//! measures and exports each, and rolls each back.
//!
//! **Compared byte for byte,** as the bracket's session is (`bracket.rs`): every reply's
//! `structuredContent` with the recording's, each held to its tool's `outputSchema`.
//!
//! **Checked by hand,** never read from the recording: each variant's volume from the
//! roadmap's formula, written out here, its area, centre, and box (`common/hand.rs`), the
//! corner its fillet's edge is found at, and its 3MF's mesh; and by FreeCAD 1.1.3 (the
//! oracle), which reads each 3MF back as a valid solid and each STEP as one of the volume,
//! box, and counts by hand.
//!
//! **Recording.** With `SILICO_PARAMETRIC_BRACKET_RECORD=1` set, the session is first driven
//! live by [`record`], which plays the agent (each request built from the replies before it),
//! and `session.jsonl` is written from the real replies; the replay and every check below then
//! run on what was written. Build the workers first, then record:
//!
//! ```text
//! pixi run cargo build --workspace --bins
//! SILICO_PARAMETRIC_BRACKET_RECORD=1 pixi run cargo nextest run -p silico-cli -E 'test(parametric_bracket)'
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
#[path = "common/threemf.rs"]
mod threemf;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use hand::{AS_SPECIFIED, Dims, PI, assert_mesh_as_by_hand, centred, measured};
use replay::{Recorder, Serve, compared_initialize, replay};

/// The export's tolerance (FreeCAD's default).
const TOLERANCE: f64 = 0.1;

fn session_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/parametric_bracket/session.jsonl")
}

/// The variants, each one parameter's edit of the bracket as specified: the parameter, its
/// value, the stem its exports are named by, its dimensions, and its volume from the
/// roadmap's formula, V = (60t + (50 − t)t)W − 4π(d/2)²t + W · 5²(1 − π/4), as the exit test
/// writes it out.
fn variants() -> [(&'static str, &'static str, &'static str, Dims, f64); 3] {
    [
        (
            "thickness",
            "6",
            "thickness-6",
            Dims {
                thickness: 6.0,
                ..AS_SPECIFIED
            },
            25_960.0 - 431.5 * PI,
        ),
        (
            "width",
            "50",
            "width-50",
            Dims {
                width: 50.0,
                ..AS_SPECIFIED
            },
            27_500.0 - 463.75 * PI,
        ),
        (
            "hole_d",
            "6.5",
            "hole_d-6.5",
            Dims {
                hole_d: 6.5,
                ..AS_SPECIFIED
            },
            22_000.0 - 461.25 * PI,
        ),
    ]
}

/// The volume as specified, 22,000 − 401.25π: M4.9's bracket's.
fn specified() -> f64 {
    22_000.0 - 401.25 * PI
}

// --- The session's requests, as the agent wrote them -------------------------------------

/// The parameters, in the order the spec names them: each a length, its value as the
/// document writes it, and its note. The holes lie 8 either side of the middle: beside a
/// length, that 8 is millimetres (docs/design/m7.0-parameters.md, section 2.3).
const PARAMETERS: [(&str, &str, &str); 9] = [
    ("length", "60", "The base leg, along x"),
    ("height", "50", "The upright leg, along z"),
    ("thickness", "5", "Both legs"),
    ("width", "40", "Along y"),
    ("hole_d", "5.5", "M5 clearance, ISO 273 medium"),
    ("hole_x", "40", "The base's holes, from the upright's back"),
    (
        "hole_z",
        "35",
        "The upright's holes, from the base's underside",
    ),
    (
        "hole_y",
        r#""=width / 2 - 8""#,
        "The first of each pair, 8 from the middle",
    ),
    ("fillet_r", "5", "The inside corner"),
];

/// The L-profile on the XZ plane, as M4.9's bracket draws it, its four lengths expressions.
const PROFILE: &str = r#"{"id": "s0000001", "type": "sketch", "name": "Bracket profile", "plane": "xz", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 60, "y": 0, "construction": false}, {"id": "pa000003", "x": 60, "y": 5, "construction": false}, {"id": "pa000004", "x": 5, "y": 5, "construction": false}, {"id": "pa000005", "x": 5, "y": 50, "construction": false}, {"id": "pa000006", "x": 0, "y": 50, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": false}, {"id": "na000004", "from": "pa000004", "to": "pa000005", "construction": false}, {"id": "na000005", "from": "pa000005", "to": "pa000006", "construction": false}, {"id": "na000006", "from": "pa000006", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": [{"id": "ka000001", "type": "horizontal", "line": "na000001"}, {"id": "ka000002", "type": "vertical", "line": "na000002"}, {"id": "ka000003", "type": "horizontal", "line": "na000003"}, {"id": "ka000004", "type": "vertical", "line": "na000004"}, {"id": "ka000005", "type": "horizontal", "line": "na000005"}, {"id": "ka000006", "type": "vertical", "line": "na000006"}, {"id": "ka000007", "type": "distance_x", "a": "origin", "b": "pa000001", "value": 0, "driving": true}, {"id": "ka000008", "type": "distance_y", "a": "origin", "b": "pa000001", "value": 0, "driving": true}, {"id": "ka000009", "type": "length", "line": "na000001", "value": "=length", "driving": true}, {"id": "ka00000a", "type": "length", "line": "na000002", "value": "=thickness", "driving": true}, {"id": "ka00000b", "type": "length", "line": "na000005", "value": "=thickness", "driving": true}, {"id": "ka00000c", "type": "length", "line": "na000006", "value": "=height", "driving": true}]}"#;

/// The pad of the profile along +Y (the XZ plane's normal is −Y, so `reversed`), as wide as
/// the bracket.
const PAD: &str = r#"{"id": "p0000001", "type": "pad", "name": "Legs", "sketch": "s0000001", "extent": {"type": "one_side", "length": "=width", "reversed": true}}"#;

/// Two holes' circles, `hole_d` across, `across` the axis of the sketch the width lies along
/// (`x` or `y`): the first's centre `hole_y` along it, the second's as far from the other
/// edge, `width - 2 * hole_y` on, and both `out` along the other axis, `at` as drawn.
fn holes(id: &str, name: &str, plane: &str, across: &str, (out, at): (&str, u32)) -> String {
    let (first, second, along, aligned) = match across {
        "x" => ((12, at), (28, at), "y", "horizontal_points"),
        _ => ((at, 12), (at, 28), "x", "vertical_points"),
    };
    format!(
        r#"{{"id": "{id}", "type": "sketch", "name": "{name}", "plane": "{plane}", "points": [{{"id": "pb000001", "x": {}, "y": {}, "construction": false}}, {{"id": "pb000002", "x": {}, "y": {}, "construction": false}}], "lines": [], "circles": [{{"id": "cb000001", "center": "pb000001", "radius": 2.75, "construction": false}}, {{"id": "cb000002", "center": "pb000002", "radius": 2.75, "construction": false}}], "arcs": [], "constraints": [{{"id": "kb000001", "type": "diameter", "curve": "cb000001", "value": "=hole_d", "driving": true}}, {{"id": "kb000002", "type": "equal", "a": "cb000001", "b": "cb000002"}}, {{"id": "kb000003", "type": "distance_{along}", "a": "origin", "b": "pb000001", "value": "={out}", "driving": true}}, {{"id": "kb000004", "type": "distance_{across}", "a": "origin", "b": "pb000001", "value": "=hole_y", "driving": true}}, {{"id": "kb000005", "type": "{aligned}", "a": "pb000001", "b": "pb000002"}}, {{"id": "kb000006", "type": "distance_{across}", "a": "pb000001", "b": "pb000002", "value": "=width - 2 * hole_y", "driving": true}}]}}"#,
        first.0, first.1, second.0, second.1
    )
}

/// A pocket through everything of `base`, up from its sketch (`reversed`: a pocket goes
/// against its sketch's normal).
fn pocket(id: &str, name: &str, base: &str, sketch: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "pocket", "name": "{name}", "base": "{base}", "sketch": "{sketch}", "extent": {{"type": "through_all", "reversed": true}}}}"#
    )
}

const INITIALIZE: &str = r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "parametric-agent", "version": "1"}}}"#;
const INITIALIZED: &str = r#"{"jsonrpc": "2.0", "method": "notifications/initialized"}"#;
const MASS: &str = r#"{"session": "s1", "model": "current", "feature": null}"#;
const CHECK: &str = r#"{"session": "s1", "model": "current", "fresh": false}"#;
const SESSION: &str = r#"{"session": "s1"}"#;
/// The straight edges 40 to 50 long of the solid the fillet rounds, the drilled legs: those
/// along y among them, at any of the widths tried.
const CORNERS: &str = r#"{"session": "s1", "model": "current", "feature": "h0000002", "kind": "edge", "type": "line", "stable": true, "facing": null, "measures": [{"measure": "length", "at_least": 40, "at_most": 50}], "order": null, "limit": 20}"#;

/// The edge of `corners` (a `query`'s answer) on the inside corner of legs `t` thick, by the
/// spec: the line along y at x = t, z = t.
fn inside_corner(corners: &Value, t: f64) -> &Value {
    let at = |p: &Value| (p[0].as_f64().unwrap(), p[2].as_f64().unwrap());
    let found: Vec<&Value> = corners["result"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| at(&e["start"]) == (t, t) && at(&e["end"]) == (t, t))
        .collect();
    assert_eq!(found.len(), 1, "{corners}");
    found[0]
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
        "open: a new document for the bracket",
        "open",
        r#"{"path": "bracket.silico", "create": true}"#,
    );
    r.call("begin a transaction", "begin", SESSION);
    for (name, value, note) in PARAMETERS {
        let arguments = format!(
            r#"{{"session": "s1", "revision": {}, "parameter": {{"name": "{name}", "kind": "length", "value": {value}, "note": "{note}"}}, "before": null}}"#,
            r.revision
        );
        r.call(
            &format!("name what drives it: {name}"),
            "add_parameter",
            &arguments,
        );
    }
    r.add("the L-profile, on the XZ plane", PROFILE);
    r.add("the legs, padded the width", PAD);
    r.add(
        "the base's holes, on the XY plane",
        &holes("s0000002", "Base holes", "xy", "y", ("hole_x", 40)),
    );
    r.add(
        "pocket them up through the base",
        &pocket("h0000001", "Base holes", "p0000001", "s0000002"),
    );
    r.add(
        "the upright's holes, on the YZ plane",
        &holes("s0000003", "Upright holes", "yz", "x", ("hole_z", 35)),
    );
    r.add(
        "pocket them through the upright",
        &pocket("h0000002", "Upright holes", "h0000001", "s0000003"),
    );
    let corners = r.call(
        "find the edges along the width: the inside corner's is at x = 5, z = 5",
        "query",
        CORNERS,
    );
    let corner = inside_corner(&corners, AS_SPECIFIED.thickness)["name"].clone();
    r.add(
        "fillet the inside corner",
        &format!(
            r#"{{"id": "f0000001", "type": "fillet", "name": "Inside corner", "base": "h0000002", "edges": [{corner}], "radius": "=fillet_r"}}"#
        ),
    );
    r.call("check the model", "check", CHECK);
    r.call(
        "measure it: 22,000 − 401.25π mm³, as the spec's by hand",
        "mass_properties",
        MASS,
    );
    r.call(
        "read the parameters: each value, and what reads it",
        "parameters",
        r#"{"session": "s1", "model": "current"}"#,
    );
    r.call(
        "commit: the file is saved",
        "commit",
        r#"{"session": "s1", "path": null, "replace": false}"#,
    );
    exports(&mut r, "as-specified");
    for (name, value, stem, ..) in variants() {
        r.call(&format!("try {name} {value}"), "begin", SESSION);
        let arguments = format!(
            r#"{{"session": "s1", "revision": {}, "parameter": "{name}", "field": "value", "value": {value}}}"#,
            r.revision
        );
        r.call(
            "one parameter set: every feature that reads it rebuilds",
            "set_parameter",
            &arguments,
        );
        r.call("check it", "check", CHECK);
        r.call("measure it", "mass_properties", MASS);
        r.call(
            "the corner the fillet rounds, found again by its name",
            "query",
            CORNERS,
        );
        exports(&mut r, stem);
        r.call("none of it saved", "rollback", SESSION);
    }
    r.call("measure it again: as saved", "mass_properties", MASS);
    r.call("close the session", "close", SESSION);
    r.serve.end();
    r.lines
}

/// The model exported as `stem`'s 3MF, for printing, and STEP.
fn exports(r: &mut Recorder, stem: &str) {
    for (note, format, tolerance) in [
        ("export it for printing", "3mf", "0.1"),
        ("export it as a STEP file", "step", "null"),
    ] {
        r.call(
            note,
            "export",
            &format!(
                r#"{{"session": "s1", "format": "{format}", "path": "{stem}.{format}", "replace": false, "features": null, "tolerance": {tolerance}}}"#
            ),
        );
    }
}

// --- The checks ------------------------------------------------------------------------------

fn mass(answer: &Value) -> &Value {
    let bodies = answer["result"]["bodies"].as_array().unwrap();
    assert_eq!(bodies.len(), 1, "{answer}");
    &bodies[0]
}

/// What FreeCAD 1.1.3 reads of each stem's 3MF and STEP in `work`, in one run: of the 3MF
/// what bracket.rs reads (the mesh's own checks, and the solid made of it), and of the STEP
/// what silico-app's slice.rs does.
fn freecad_reads(work: &Path, stems: &[&str]) -> Value {
    silico_oracle::freecad::script(&format!(
        r#"
import json, Mesh, Part
read = {{}}
for stem in {stems}:
    m = Mesh.Mesh({work} + "/" + stem + ".3mf")
    shape = Part.Shape()
    shape.makeShapeFromMesh(m.Topology, 0.01)
    solid = Part.makeSolid(shape)
    s = Part.read({work} + "/" + stem + ".step")
    b = s.optimalBoundingBox(False, False)
    read[stem] = {{
        "mesh": {{
            "solid": m.isSolid(),
            "non_manifold": m.hasNonManifolds(),
            "misoriented": m.countNonUniformOrientedFacets(),
            "points": m.CountPoints,
            "facets": m.CountFacets,
            "type": solid.ShapeType,
            "valid": solid.isValid(),
            "closed": solid.isClosed(),
            "volume": solid.Volume,
        }},
        "step": {{
            "solids": len(s.Solids),
            "valid": s.isValid(),
            "faces": len(s.Faces),
            "edges": len(s.Edges),
            "vertices": len(s.Vertexes),
            "volume": s.Volume,
            "area": s.Area,
            "center": list(s.CenterOfGravity),
            "box": [b.XMin, b.YMin, b.ZMin, b.XMax, b.YMax, b.ZMax],
        }},
    }}
print("SILICO_ORACLE " + json.dumps(read))
"#,
        stems = serde_json::to_string(stems).unwrap(),
        work = serde_json::to_string(work.to_str().unwrap()).unwrap(),
    ))
    .unwrap_or_else(|e| panic!("{e}"))
}

/// `stem`'s two exports as M4.8 promises them: the 3MF one printable mesh as by hand, which
/// FreeCAD reads as a valid solid of its volume; the STEP one valid solid, its measures and
/// counts by hand (to the file's digits, 1e-10 relative, past the measure's own bound).
fn exported(work: &Path, stem: &str, dims: &Dims, answers: [&Value; 2], read: &Value) {
    let archive = std::fs::read(work.join(format!("{stem}.3mf"))).unwrap();
    let meshes = threemf::model(&archive);
    assert_eq!(meshes.len(), 1, "{stem}");
    let mesh = &meshes[0];
    assert_eq!(mesh.name, "Inside corner", "{stem}");
    let mesh_volume = assert_mesh_as_by_hand(mesh, TOLERANCE, dims);
    // The answers say what's in the files.
    let step_bytes = std::fs::read(work.join(format!("{stem}.step"))).unwrap();
    let [answer, step_answer] = answers.map(|a| &a["result"]);
    assert_eq!(answer["bytes"], archive.len(), "{stem}");
    assert_eq!(step_answer["bytes"], step_bytes.len(), "{stem}");
    let object = &answer["objects"][0];
    assert_eq!(object["feature"], "f0000001", "{stem}");
    assert_eq!(object["triangles"], mesh.triangles.len(), "{stem}");
    assert_eq!(object["vertices"], mesh.vertices.len(), "{stem}");
    measured(
        &format!("{stem}'s export's volume"),
        &object["volume"],
        mesh_volume,
    );
    let theirs = &read["mesh"];
    assert_eq!(theirs["solid"], true, "{stem}: {theirs}");
    assert_eq!(theirs["non_manifold"], false, "{stem}: {theirs}");
    assert_eq!(theirs["misoriented"], 0, "{stem}: {theirs}");
    assert_eq!(theirs["points"], mesh.vertices.len(), "{stem}: {theirs}");
    assert_eq!(theirs["facets"], mesh.triangles.len(), "{stem}: {theirs}");
    assert_eq!(theirs["type"], "Solid", "{stem}: {theirs}");
    assert_eq!(theirs["valid"], true, "{stem}: {theirs}");
    assert_eq!(theirs["closed"], true, "{stem}: {theirs}");
    let volume = theirs["volume"].as_f64().unwrap();
    assert!(
        (volume - mesh_volume).abs() <= 1e-9 * mesh_volume,
        "{stem}: FreeCAD's solid {volume} mm³, the mesh {mesh_volume}"
    );

    let hand = dims.solid();
    let step = &read["step"];
    assert_eq!(step["solids"], 1, "{stem}: {step}");
    assert_eq!(step["valid"], true, "{stem}: {step}");
    assert_eq!(
        [&step["faces"], &step["edges"], &step["vertices"]],
        hand.counts.map(Value::from).each_ref(),
        "{stem}: {step}"
    );
    let within = |what: &str, got: &Value, hand: f64| {
        let got = got.as_f64().unwrap();
        let bound = 1.1e-9 * hand.abs() + 5e-7;
        assert!(
            (got - hand).abs() <= bound,
            "{stem}'s STEP's {what}: {got}, by hand {hand}"
        );
    };
    within("volume", &step["volume"], hand.sum.volume);
    within("area", &step["area"], hand.area);
    let high = [60.0, dims.width, 50.0];
    let diagonal = high.iter().map(|h| h * h).sum::<f64>().sqrt();
    for (i, h) in hand.sum.centre().into_iter().enumerate() {
        let got = step["center"][i].as_f64().unwrap();
        assert!(
            (got - h).abs() <= 1e-9 * diagonal + 2e-9 * h.abs(),
            "{stem}: {step}"
        );
    }
    let box_: [f64; 6] = serde_json::from_value(step["box"].clone()).unwrap();
    for (got, want) in box_.into_iter().zip([[0.0; 3], high].concat()) {
        assert!((got - want).abs() <= 1e-9 * diagonal, "{stem}: {step}");
    }
}

#[test]
fn the_parametric_bracket_s_variants_measure_as_by_hand_and_read_back_in_the_oracle() {
    if std::env::var_os("SILICO_PARAMETRIC_BRACKET_RECORD").is_some() {
        let mut text = record().join("\n");
        text.push('\n');
        std::fs::write(session_file(), text).unwrap();
    }
    let run = replay(&session_file());

    // As specified, then each variant, then as saved again.
    let masses = run.answers("mass_properties");
    let mut hands = vec![("as-specified", AS_SPECIFIED, specified())];
    hands.extend(variants().map(|(_, _, stem, dims, volume)| (stem, dims, volume)));
    hands.push(("as saved", AS_SPECIFIED, specified()));
    assert_eq!(masses.len(), hands.len());
    for (answer, (stem, dims, volume)) in masses.iter().zip(&hands) {
        let hand = dims.solid();
        // The formula and the parts' sum, two derivations of one volume.
        assert!(
            (hand.sum.volume - volume).abs() < 1e-9 * volume,
            "{stem}: {} and {volume}",
            hand.sum.volume
        );
        let got = mass(answer);
        measured(&format!("{stem}'s volume"), &got["volume"], *volume);
        measured(&format!("{stem}'s area"), &got["area"], hand.area);
        centred(
            &format!("{stem}'s centre"),
            &got["center_of_mass"],
            hand.sum.centre(),
        );
    }
    // The roadmap's own figures, to its six decimals.
    let figures = [20_739.435948, 24_604.402770, 26_043.086407, 20_550.940389];
    for ((stem, _, volume), figure) in hands.iter().zip(figures) {
        assert!((volume - figure).abs() < 1e-6, "{stem}: {volume}");
    }

    // Nothing wrong with any of them: every reference by name found, the fillet's among them.
    let checks = run.answers("check");
    assert_eq!(checks.len(), 1 + variants().len());
    for check in checks {
        assert_eq!(check["result"]["problems_total"], 0, "{check}");
        assert_eq!(check["result"]["warnings_total"], 0, "{check}");
    }
    // The fillet's edge, by the name the agent stored: in each variant the same name is the
    // inside corner's, wherever that is now, the bracket's whole width long.
    let added = run.arguments("add_feature");
    let fillet = &added.last().unwrap()["feature"];
    assert_eq!(fillet["type"], "fillet");
    let queries = run.answers("query");
    assert_eq!(queries.len(), 1 + variants().len());
    for (query, (stem, dims, _)) in queries.into_iter().zip(&hands) {
        let corner = inside_corner(query, dims.thickness);
        assert_eq!(corner["name"], fillet["edges"][0], "{stem}");
        let mut ys = [&corner["start"][1], &corner["end"][1]].map(|y| y.as_f64().unwrap());
        ys.sort_by(f64::total_cmp);
        assert_eq!(ys, [0.0, dims.width], "{stem}: {corner}");
    }

    // Every length of the document an expression, or a value of the parameters' own, but the
    // corner's place at the origin, 0: the sketches' twelve dimensions, the pad's length, and
    // the fillet's radius.
    let text = std::fs::read_to_string(run.work.join("bracket.silico")).unwrap();
    let saved: Value = serde_json::from_str(&text).unwrap();
    let features = saved["features"].as_array().unwrap();
    let mut lengths: Vec<&Value> = Vec::new();
    for feature in features {
        for constraint in feature["constraints"].as_array().into_iter().flatten() {
            lengths.extend(constraint.get("value").filter(|v| **v != 0));
        }
        lengths.extend(feature.get("radius"));
        lengths.extend(feature.get("extent").and_then(|e| e.get("length")));
    }
    assert_eq!(
        lengths,
        [
            "=length",
            "=thickness",
            "=thickness",
            "=height",
            "=width",
            "=hole_d",
            "=hole_x",
            "=hole_y",
            "=width - 2 * hole_y",
            "=hole_d",
            "=hole_z",
            "=hole_y",
            "=width - 2 * hole_y",
            "=fillet_r",
        ]
    );
    // Rolled back each time: the file holds the bracket as committed, its last fingerprint
    // the spec's, by hand.
    let commit = run.answers("commit");
    assert_eq!(commit.len(), 1);
    assert_eq!(commit[0]["result"]["written"], true);
    let kept: Vec<Value> = PARAMETERS
        .iter()
        .map(|(name, value, note)| {
            let value: Value = serde_json::from_str(value).unwrap();
            json!({"name": name, "kind": "length", "value": value, "note": note})
        })
        .collect();
    assert_eq!(saved["parameters"], json!(kept));
    let hand = AS_SPECIFIED.solid();
    let fingerprint = &features.last().unwrap()["fingerprint"];
    measured("the saved volume", &fingerprint["volume"], specified());
    assert_eq!(fingerprint["bbox"], json!([0, 0, 0, 60, 40, 50]));
    assert_eq!(
        [
            &fingerprint["faces"],
            &fingerprint["edges"],
            &fingerprint["vertices"]
        ],
        hand.counts.map(Value::from).each_ref()
    );

    // The parameters read: the agent's, in its order, the holes' place worked out, 40 / 2 − 8
    // = 12; and the width read by it, by the pad, and by each pair's spacing.
    let read = run.answers("parameters")[0]["result"]["parameters"]
        .as_array()
        .unwrap();
    let names: Vec<&str> = read.iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, PARAMETERS.map(|(name, ..)| name));
    let of = |name: &str| read.iter().find(|p| p["name"] == name).unwrap();
    assert_eq!(of("hole_y")["value"], 12);
    assert_eq!(of("hole_y")["expression"], "=width / 2 - 8");
    assert_eq!(
        of("width")["readers"],
        json!([
            {"feature": null, "field": "parameters.hole_y.value"},
            {"feature": "p0000001", "field": "extent.length"},
            {"feature": "s0000002", "field": "constraints.kb000006.value"},
            {"feature": "s0000003", "field": "constraints.kb000006.value"},
        ])
    );
    // Each variant one parameter's edit, and nothing else.
    let sets = run.arguments("set_parameter");
    assert_eq!(sets.len(), variants().len());
    for (set, (name, value, ..)) in sets.into_iter().zip(variants()) {
        assert_eq!(set["parameter"], name);
        assert_eq!(set["value"], serde_json::from_str::<Value>(value).unwrap());
    }

    // The exports: as specified, then each variant's.
    let stems: Vec<&str> = hands[..4].iter().map(|(stem, ..)| *stem).collect();
    let read = freecad_reads(&run.work, &stems);
    let exports = run.answers("export");
    assert_eq!(exports.len(), 2 * stems.len());
    for ((stem, dims, _), answers) in hands.iter().zip(exports.chunks(2)) {
        let answers = [answers[0], answers[1]];
        exported(&run.work, stem, dims, answers, &read[*stem]);
    }
}
