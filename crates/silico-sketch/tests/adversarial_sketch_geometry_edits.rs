//! break-it for `sketch_split`, `sketch_trim`, and `sketch_merge` on PlaneGCS
//! (docs/design/m5.0-app.md, section 7, *The sketch edits*): through the sessions' own
//! command called by name, on the fake kernel, each sketch solved by this crate's worker.
//! What an edit writes must be what the sketch then solves to, so the file it saves reads
//! back with no drift: a merge whose kept point leaves a constraint of the other point's
//! line off by 4e-8 mm, which the solve then meets by moving a point; a split of an arc at a
//! position whose projection is irrational, its new point on the arc only to rounding.
//! Expected values by hand: a horizontal line is horizontal (both ends at one y), and a
//! sketch that solves to its file's values has no `drift` problem (M3.4).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use silico_core::cache::Cache;
use silico_core::command::{Answered, Call, Sessions};
use silico_core::fake::FakeKernel;
use silico_core::sketch::{SketchSolver, SketchWorker};
use tempfile::TempDir;

const WORKER: &str = env!("CARGO_BIN_EXE_silico-sketch-worker");

const HANG: Duration = Duration::from_secs(60);

struct Fixture {
    dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    /// The open session's ID, as `open` gave it.
    session: std::cell::RefCell<String>,
}

fn opened(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sessions = Sessions::with_stand_ins(
        kernel,
        |cache: &Path| Cache::unsealed(cache),
        || {
            SketchWorker::start_worker(Path::new(WORKER))
                .map(|worker| Box::new(worker) as Box<dyn SketchSolver>)
        },
    );
    let f = Fixture {
        dir,
        sessions,
        session: std::cell::RefCell::new(String::new()),
    };
    std::fs::write(f.path(), text).unwrap();
    f.open();
    f
}

fn document(features: &[&str]) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 5, "features": [{}]}}"#,
        features.join(", ")
    )
}

impl Fixture {
    fn path(&self) -> PathBuf {
        self.dir.path().join("part.silico")
    }

    fn open(&self) {
        let opened = self.call(
            "open",
            &json!({"path": self.path().to_str().unwrap(), "create": false}).to_string(),
        );
        assert_eq!(opened["ok"], true, "{opened}");
        *self.session.borrow_mut() = opened["result"]["session"]["id"]
            .as_str()
            .or_else(|| opened["session"]["id"].as_str())
            .unwrap()
            .to_owned();
    }

    /// `arguments` with the open session's ID for its `session`.
    fn with_session(&self, arguments: &str) -> String {
        let mut value: Value = serde_json::from_str(arguments).unwrap();
        if value.get("session").is_some() {
            value["session"] = json!(self.session.borrow().as_str());
        }
        value.to_string()
    }

    fn close(&self) {
        let closed = self.call("close", r#"{"session": "s1"}"#);
        assert_eq!(closed["ok"], true, "{closed}");
    }

    fn call(&self, name: &str, arguments: &str) -> Value {
        let arguments = &self.with_session(arguments);
        let answer: Answered = match self.sessions.call(name, arguments) {
            Call::Running(calling) => calling
                .wait_timeout(HANG)
                .unwrap_or_else(|_| panic!("{name} didn't answer in {HANG:?}")),
            Call::Unknown => panic!("no command {name}"),
        };
        let envelope: Value = serde_json::from_str(&answer.text).unwrap();
        assert_eq!(envelope["ok"], answer.ok, "{}", answer.text);
        envelope
    }

    fn ran(&self, name: &str, arguments: &str) -> Value {
        let envelope = self.call(name, arguments);
        assert_eq!(envelope["ok"], true, "{envelope}");
        envelope["result"].clone()
    }

    fn problems(&self) -> Value {
        self.ran(
            "check",
            r#"{"session": "s1", "model": "current", "fresh": false}"#,
        )["problems"]
            .clone()
    }

    /// The model's problems, and the codes of its warnings of redundant constraints.
    fn redundant(&self) -> (Value, Vec<String>) {
        let checked = self.ran(
            "check",
            r#"{"session": "s1", "model": "current", "fresh": false}"#,
        );
        let codes = checked["warnings"].as_array().unwrap().iter();
        let codes = codes.map(|w| w["code"].as_str().unwrap().to_owned());
        let redundant = codes.filter(|code| code.ends_with("redundant")).collect();
        (checked["problems"].clone(), redundant)
    }

    /// The sketch `s0000001` as the file on disk holds it.
    fn saved_sketch(&self) -> Value {
        let text = std::fs::read_to_string(self.path()).unwrap();
        let document: Value = serde_json::from_str(&text).unwrap();
        document["features"][0].clone()
    }
}

fn member<'a>(sketch: &'a Value, list: &str, id: &str) -> &'a Value {
    sketch[list]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {list}: {sketch}"))
}

/// A vertical line `na` from pa000001 (0, 0) to pa000002 (0, 10), its start locked at the
/// origin and its length 10; and a horizontal line `nb` from pb000001 (0, 10.00000004),
/// 4e-8 mm above pa000002, to pb000002 (20, 10.00000004): every constraint met exactly as
/// the file holds it, and the two ends one cluster ends_not_joined warns of.
fn touching_corner() -> String {
    let sketch = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Corner", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 0, "y": 10, "construction": false}, {"id": "pb000001", "x": 0, "y": 10.00000004, "construction": false}, {"id": "pb000002", "x": 20, "y": 10.00000004, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false}], "circles": [], "arcs": [], "constraints": [{"id": "ka000001", "type": "distance_x", "a": "origin", "b": "pa000001", "value": 0, "driving": true}, {"id": "ka000002", "type": "distance_y", "a": "origin", "b": "pa000001", "value": 0, "driving": true}, {"id": "ka000003", "type": "vertical", "line": "na000001"}, {"id": "ka000004", "type": "length", "line": "na000001", "value": 10, "driving": true}, {"id": "kb000001", "type": "horizontal", "line": "nb000001"}]}"#;
    document(&[sketch])
}

#[test]
fn a_merge_whose_kept_point_leaves_a_line_off_by_4e_8_saves_what_the_sketch_solves_to() {
    // Merged keeping pa000002 (0, 10): nb then runs from (0, 10) to (20, 10.00000004), off
    // horizontal by 4e-8 mm, so the solve moves pb000002 to y = 10. What the commit saves
    // must be that solve: reopened, the sketch has no drift, and nb is horizontal in the
    // file.
    let f = opened(&touching_corner());
    assert_eq!(f.problems(), json!([]));
    let merged = f.ran(
        "sketch_merge",
        &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "points": ["pa000002", "pb000001"]}).to_string(),
    );
    assert_eq!(merged["removed"], json!(["pb000001"]), "{merged}");
    assert_eq!(merged["commit"]["written"], true, "{merged}");
    assert_eq!(f.problems(), json!([]));
    f.close();
    f.open();
    assert_eq!(f.problems(), json!([]), "reopened");
    let saved = f.saved_sketch();
    assert_eq!(member(&saved, "points", "pa000002")["y"], json!(10));
    assert_eq!(
        member(&saved, "points", "pb000002")["y"],
        member(&saved, "points", "pa000002")["y"],
        "{saved}"
    );
}

#[test]
fn a_merge_inside_a_transaction_committed_saves_what_the_sketch_solves_to() {
    let f = opened(&touching_corner());
    f.ran("begin", r#"{"session": "s1"}"#);
    f.ran(
        "sketch_merge",
        &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "points": ["pa000002", "pb000001"]}).to_string(),
    );
    f.ran(
        "commit",
        r#"{"session": "s1", "path": null, "replace": false}"#,
    );
    f.close();
    f.open();
    assert_eq!(f.problems(), json!([]), "reopened");
}

/// An arc `aa000001` about pa000001 at the origin, from pa000002 (radius, 0) to pa000003
/// at `angle` radians, of `radius`, its end's coordinates rounded as f64 holds them: the
/// sketch is free, so it solves where it's drawn.
fn arc_sketch(radius: f64, angle: f64) -> String {
    let (x, y) = (radius * libm::cos(angle), radius * libm::sin(angle));
    let sketch = format!(
        r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "Arc", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": false}}, {{"id": "pa000002", "x": {radius:?}, "y": 0, "construction": false}}, {{"id": "pa000003", "x": {x:?}, "y": {y:?}, "construction": false}}], "lines": [], "circles": [], "arcs": [{{"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": false}}], "constraints": []}}"#
    );
    document(&[&sketch])
}

#[test]
fn an_arc_split_at_an_irrational_position_saves_what_the_sketch_solves_to() {
    // The new point is the position's projection onto the arc, on it to rounding; its join
    // constraints hold it there. Whatever the solve then does, the file saved is that solve:
    // reopened, no drift. Radii from a micron to a kilometre, angles that aren't round.
    for (radius, angle, at) in [
        (7.0, 1.0, 0.5_f64),
        (1234.5, 2.5, 1.1),
        (1e-3, 1.3, 0.7),
        (1e6, 0.3, 0.123_456_789),
    ] {
        let f = opened(&arc_sketch(radius, angle));
        assert_eq!(f.problems(), json!([]), "{radius} {angle}");
        let position = [radius * libm::cos(at), radius * libm::sin(at)];
        let split = f.call(
            "sketch_split",
            &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "aa000001", "at": [position], "ids": null}).to_string(),
        );
        assert_eq!(split["ok"], true, "{radius} {angle}: {split}");
        assert_eq!(f.problems(), json!([]), "{radius} {angle}: after the split");
        f.close();
        f.open();
        assert_eq!(f.problems(), json!([]), "{radius} {angle}: reopened");
    }
}

#[test]
fn a_trim_of_a_circle_between_two_lines_saves_what_the_sketch_solves_to() {
    // A circle of radius 5 about the origin, crossed by the x axis' line from (-10, 0) to
    // (10, 0); picked at its top, the upper half goes, the lower arc kept, its ends where
    // the line cuts it, held on the line. Reopened: no drift.
    let sketch = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Cut circle", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": -10, "y": 0, "construction": false}, {"id": "pa000003", "x": 10, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000002", "to": "pa000003", "construction": false}], "circles": [{"id": "ca000001", "center": "pa000001", "radius": 5, "construction": false}], "arcs": [], "constraints": []}"#;
    let f = opened(&document(&[sketch]));
    let trimmed = f.call(
        "sketch_trim",
        &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "ca000001", "pick": [0, 5], "ids": null}).to_string(),
    );
    assert_eq!(trimmed["ok"], true, "{trimmed}");
    assert_eq!(f.problems(), json!([]), "after the trim");
    f.close();
    f.open();
    assert_eq!(f.problems(), json!([]), "reopened");
}

#[test]
fn a_merge_in_a_sketch_already_redundant_elsewhere_is_no_worse_and_is_made() {
    // The touching corner with na000001's vertical given twice (ka000003 and ka000005):
    // the solve before the merge flags one of the two redundant. Merging the corner's ends
    // adds nothing the solve finds redundant or in conflict (by hand: pb000001's two
    // unknowns go, and the shared point is fixed by na's lock, vertical, and length as
    // before; nb's horizontal then fixes pb000002's y), so FreeCAD's rollback keeps it:
    // the same redundancy after as before.
    let text = touching_corner().replacen(
        r#"{"id": "kb000001", "type": "horizontal", "line": "nb000001"}"#,
        r#"{"id": "kb000001", "type": "horizontal", "line": "nb000001"}, {"id": "ka000005", "type": "vertical", "line": "na000001"}"#,
        1,
    );
    let f = opened(&text);
    let checked = f.ran(
        "check",
        r#"{"session": "s1", "model": "current", "fresh": false}"#,
    );
    let redundant: Vec<&Value> = checked["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["code"] == "constraints_redundant")
        .collect();
    assert_eq!(redundant.len(), 1, "{checked}");
    let merged = f.call(
        "sketch_merge",
        &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "points": ["pa000002", "pb000001"]}).to_string(),
    );
    assert_eq!(merged["ok"], true, "before: {}; {merged}", redundant[0]);
}

/// Line `na000001` from (0, 0) to (40, 0) and circle `ca000001` about (20, 5), radius 5, edge
/// tangent (`kt000001`, the circle on the line's left); ps000001 at `s`, the contact as drawn,
/// held on the line (`kh000001`), and starting the arc `ma000001` about (20, -3), a quarter
/// turn to (17, -3), tangent on the circle there (`km000001`): it leaves (20, 0) along -x, the
/// circle's own direction there +x.
fn tangent_line_and_an_arc_from_the_contact(s: [f64; 2]) -> String {
    let [x, y] = s;
    let sketch = format!(
        r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "Contact", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": false}}, {{"id": "pa000002", "x": 40, "y": 0, "construction": false}}, {{"id": "pc000001", "x": 20, "y": 5, "construction": false}}, {{"id": "pm000001", "x": 20, "y": -3, "construction": false}}, {{"id": "pm000002", "x": 17, "y": -3, "construction": false}}, {{"id": "ps000001", "x": {x:?}, "y": {y:?}, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}], "circles": [{{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": false}}], "arcs": [{{"id": "ma000001", "center": "pm000001", "start": "ps000001", "end": "pm000002", "construction": false}}], "constraints": [{{"id": "km000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "ca000001", "direction": "opposite"}}, {{"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}}, {{"id": "kt000001", "type": "tangent", "a": "ca000001", "b": "na000001", "side": "left"}}]}}"#
    );
    document(&[&sketch])
}

/// The half circle `na000001` about (20, 5), radius 5, counter-clockwise from (15, 5) under to
/// (25, 5), edge tangent (`kt000001`) to the line `nb000001` from (10, 0) to (30, 0); ps000001
/// at `s`, the contact as drawn, held on the arc (`kh000001`) and at the line's middle
/// (`km000001`), and, `an_arc_starts_there`, starting the arc `ma000001` about (20, -3), a
/// quarter turn to (17, -3), so a trim back to ps000001 ends at it, a curve's end.
fn tangent_arc_and_a_lines_middle_at_the_contact(s: [f64; 2], an_arc_starts_there: bool) -> String {
    let [x, y] = s;
    let (points, arc) = if an_arc_starts_there {
        (
            r#"{"id": "pm000001", "x": 20, "y": -3, "construction": false}, {"id": "pm000002", "x": 17, "y": -3, "construction": false}, "#,
            r#"{"id": "ma000001", "center": "pm000001", "start": "ps000001", "end": "pm000002", "construction": false}, "#,
        )
    } else {
        ("", "")
    };
    let sketch = format!(
        r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "Middle", "plane": "xy", "points": [{{"id": "pa000001", "x": 15, "y": 5, "construction": false}}, {{"id": "pa000002", "x": 25, "y": 5, "construction": false}}, {{"id": "pb000001", "x": 10, "y": 0, "construction": false}}, {{"id": "pb000002", "x": 30, "y": 0, "construction": false}}, {{"id": "pc000001", "x": 20, "y": 5, "construction": false}}, {points}{{"id": "ps000001", "x": {x:?}, "y": {y:?}, "construction": false}}], "lines": [{{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false}}], "circles": [], "arcs": [{arc}{{"id": "na000001", "center": "pc000001", "start": "pa000001", "end": "pa000002", "construction": false}}], "constraints": [{{"id": "km000001", "type": "midpoint", "point": "ps000001", "line": "nb000001"}}, {{"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}}, {{"id": "kt000001", "type": "tangent", "a": "na000001", "b": "nb000001", "side": "left"}}]}}"#
    );
    document(&[&sketch])
}

#[test]
fn a_curve_cut_at_a_point_held_on_its_tangent_is_tangent_there_and_solves_no_worse() {
    // docs/ports/sketch-edit.md, §3 and §4 (#593, #556): split at the contact, or trimmed back
    // to it from either side, the curve's piece ends at ps000001, which another constraint
    // holds on the tangent curve, so the edge tangency becomes that piece's tangent_on there.
    // The edit's own solve judges it: it must find nothing wholly redundant or in conflict that
    // the solve before didn't, and one constraint redundant in part, since the tangent_on and
    // what holds the point both say it's on the curve; and the file must hold what the sketch
    // solves to. By hand: the tangent curve runs along +x at the contact, and a piece that ends
    // there leaves it back along -x (opposite), one that starts there along +x (same). As
    // drawn, and with the point 1e-9 mm along and 1e-10 mm off, a solve's rounding.
    let documents: [fn([f64; 2]) -> String; 2] = [tangent_line_and_an_arc_from_the_contact, |s| {
        tangent_arc_and_a_lines_middle_at_the_contact(s, true)
    }];
    for (held, drawn) in documents.into_iter().enumerate() {
        // On the curve either side: on the line, or 53.13° either side of straight down.
        let sides = [[[10.0, 0.0], [30.0, 0.0]], [[16.0, 2.0], [24.0, 2.0]]][held];
        for s in [[20.0, 0.0], [20.000000001, 1e-10]] {
            for (edit, place, direction) in [
                ("sketch_split", json!({"at": [s]}), "opposite"),
                ("sketch_trim", json!({"pick": sides[1]}), "opposite"),
                ("sketch_trim", json!({"pick": sides[0]}), "same"),
            ] {
                let case = format!("{held}, {s:?}, {edit} {place}");
                let f = opened(&drawn(s));
                if s == [20.0, 0.0] {
                    assert_eq!(f.problems(), json!([]), "{case}");
                }
                let mut request = json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "na000001", "ids": null});
                for (key, value) in place.as_object().unwrap() {
                    request[key] = value.clone();
                }
                let done = f.call(edit, &request.to_string());
                assert_eq!(done["ok"], true, "{case}: {done}");
                let (problems, redundant) = f.redundant();
                assert_eq!(problems, json!([]), "{case}");
                assert_eq!(redundant, ["constraints_partially_redundant"], "{case}");
                f.close();
                f.open();
                assert_eq!(f.problems(), json!([]), "{case}: reopened");
                let saved = f.saved_sketch();
                let tangent = member(&saved, "constraints", "kt000001");
                let other = ["ca000001", "nb000001"][held];
                for (key, value) in [
                    ("type", "tangent_on"),
                    ("a", "na000001"),
                    ("at", "ps000001"),
                    ("b", other),
                    ("direction", direction),
                ] {
                    assert_eq!(tangent[key], value, "{case}: {saved}");
                }
            }
        }
    }
}

#[test]
fn an_on_left_beside_the_tangent_on_a_cut_would_make_is_wholly_redundant() {
    // Why a cut at a point an `on` holds on the tangent curve is refused, not converted
    // (docs/ports/sketch-edit.md, section 3): the line up to the contact, tangent on the circle
    // there, with the `on` that held its end left in. The tangent_on puts the end on the
    // circle, so the `on` says nothing more: wholly redundant, not in part.
    let sketch = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Contact", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pc000001", "x": 20, "y": 5, "construction": false}, {"id": "ps000001", "x": 20, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "ps000001", "construction": false}], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": false}], "arcs": [], "constraints": [{"id": "kh000001", "type": "on", "point": "ps000001", "curve": "ca000001"}, {"id": "kt000001", "type": "tangent_on", "a": "na000001", "at": "ps000001", "b": "ca000001", "direction": "opposite"}]}"#;
    let f = opened(&document(&[sketch]));
    let (problems, redundant) = f.redundant();
    assert_eq!(problems, json!([]));
    assert_eq!(redundant, ["constraints_redundant"]);
}

#[test]
fn a_cut_keeps_the_side_the_file_gives_where_the_drawing_shows_the_other() {
    // The circle on the line's right, and the arc leaving the contact as the circle runs there
    // (same), but still drawn on its left, as a file edited by hand is before its next save
    // (docs/ports/sketch-edit.md, decision 8). Split at the contact, or trimmed back to it, the
    // piece is tangent on that side: on the right the circle runs against the line, so the
    // piece that ends there, leaving it back, leaves it as the circle runs (same). The solve
    // takes it, so what's saved is drawn on the right: the circle's centre is a radius from
    // the line, clockwise of it.
    let file = tangent_line_and_an_arc_from_the_contact([20.0, 0.0])
        .replace(r#""side": "left""#, r#""side": "right""#)
        .replace(r#""direction": "opposite""#, r#""direction": "same""#);
    for (edit, place) in [
        ("sketch_split", json!({"at": [[20.0, 0.0]]})),
        ("sketch_trim", json!({"pick": [30.0, 0.0]})),
    ] {
        let f = opened(&file);
        let mut request = json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "na000001", "ids": null});
        for (key, value) in place.as_object().unwrap() {
            request[key] = value.clone();
        }
        let done = f.call(edit, &request.to_string());
        assert_eq!(done["ok"], true, "{edit}: {done}");
        assert_eq!(f.problems(), json!([]), "{edit}");
        let saved = f.saved_sketch();
        let tangent = member(&saved, "constraints", "kt000001");
        assert_eq!(tangent["direction"], "same", "{edit}: {saved}");
        let xy = |id: &str| {
            let p = member(&saved, "points", id);
            [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()]
        };
        let line = member(&saved, "lines", "na000001");
        let (from, to) = (line["from"].as_str().unwrap(), line["to"].as_str().unwrap());
        assert_eq!(to, "ps000001", "{edit}: {saved}");
        let (from, to, centre) = (xy(from), xy(to), xy("pc000001"));
        let radius = member(&saved, "circles", "ca000001")["radius"]
            .as_f64()
            .unwrap();
        let along = [to[0] - from[0], to[1] - from[1]];
        let out = [centre[0] - from[0], centre[1] - from[1]];
        let left = (along[0] * out[1] - along[1] * out[0]) / libm::hypot(along[0], along[1]);
        assert!(
            (left + radius).abs() < 1e-6,
            "{edit}: {left} of {radius}: {saved}"
        );
    }
}

#[test]
fn a_split_at_a_held_contact_then_joined_there_solves_as_the_sketch_before_it() {
    // The half circle on the line, split at the line's middle, where the two touch, and
    // joined there again: the arc is whole, edge tangent to the line on its left as it was,
    // and the point is gone with what held it (docs/ports/sketch-edit.md, section 3, *Join*).
    // Drawn exactly as it solves, so nothing moves.
    let f = opened(&tangent_arc_and_a_lines_middle_at_the_contact(
        [20.0, 0.0],
        false,
    ));
    let before = f.saved_sketch();
    let split = f.ran(
        "sketch_split",
        &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "na000001", "at": [[20.0, 0.0]], "ids": null}).to_string(),
    );
    assert_eq!(split["commit"]["written"], true, "{split}");
    let joined = f.ran(
        "sketch_join",
        &json!({"session": "s1", "revision": 2, "sketch": "s0000001", "point": "ps000001"})
            .to_string(),
    );
    assert_eq!(
        joined["modified"],
        json!(["na000001", "kt000001"]),
        "{joined}"
    );
    assert_eq!(f.redundant(), (json!([]), Vec::new()));
    let saved = f.saved_sketch();
    let mut whole = before.clone();
    for (list, gone) in [("points", "ps000001"), ("constraints", "k")] {
        let members = whole[list].as_array_mut().unwrap();
        members.retain(|m| m["id"] == "kt000001" || !m["id"].as_str().unwrap().starts_with(gone));
    }
    for list in ["points", "lines", "circles", "arcs", "constraints"] {
        assert_eq!(saved[list], whole[list], "{list}");
    }
}

#[test]
fn a_trim_back_to_a_contact_beside_a_point_no_curve_ends_at_is_refused_naming_its_on() {
    // The same half circle, but ps000001 is no curve's end, only a point held on it and at the
    // line's middle. A trim shares a cutter's end and nothing else (docs/ports/sketch-edit.md,
    // section 4), so the piece would end at a point of its own beside ps000001, tangent on the
    // line there. Then the line touches the arc's circle at that end, and ps000001, on the
    // line, can be on the circle nowhere else: its `on` repeats, wholly, as it didn't before.
    let file = tangent_arc_and_a_lines_middle_at_the_contact([20.0, 0.0], false);
    let f = opened(&file);
    let before = f.saved_sketch();
    for pick in [[24.0, 2.0], [16.0, 2.0]] {
        let done = f.call(
            "sketch_trim",
            &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "na000001", "pick": pick, "ids": null}).to_string(),
        );
        assert_eq!(done["ok"], false, "{pick:?}: {done}");
        assert_eq!(
            done["errors"][0]["code"], "over_constrained",
            "{pick:?}: {done}"
        );
        assert_eq!(
            done["errors"][0]["elements"],
            json!(["kh000001"]),
            "{pick:?}: {done}"
        );
        assert_eq!(f.saved_sketch(), before, "{pick:?}");
    }
}

#[test]
fn a_cut_tangent_to_two_curves_at_once_repeats_a_tangency_and_is_refused_naming_it() {
    // The line touching the circle above it and one below it at one point, where the arc's end
    // is tangent on both (core's a_cut_at_a_point_held_on_two_tangent_curves_…). Cut there, the
    // piece is tangent on both too, and then any one of the four tangencies follows from the
    // other three: the piece runs as the arc does, by the one circle, so the arc is tangent to
    // the other where the piece is. Before, the line was tangent somewhere along it. So the
    // solve finds one wholly repeated that it didn't before (which is the solver's pick), and
    // the edit is refused naming it, the file as it was.
    let file = tangent_line_and_an_arc_from_the_contact([20.0, 0.0])
        .replace(
            r#"{"id": "pm000001""#,
            r#"{"id": "pd000001", "x": 20, "y": -5, "construction": false}, {"id": "pm000001""#,
        )
        .replace(
            r#""circles": ["#,
            r#""circles": [{"id": "cb000001", "center": "pd000001", "radius": 5, "construction": false}, "#,
        )
        .replace(
            r#""constraints": ["#,
            r#""constraints": [{"id": "kn000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "cb000001", "direction": "same"}, {"id": "kv000001", "type": "tangent", "a": "cb000001", "b": "na000001", "side": "right"}, "#,
        );
    let f = opened(&file);
    assert_eq!(f.problems(), json!([]));
    let before = f.saved_sketch();
    for (edit, place) in [
        ("sketch_split", json!({"at": [[20.0, 0.0]]})),
        ("sketch_trim", json!({"pick": [30.0, 0.0]})),
        ("sketch_trim", json!({"pick": [10.0, 0.0]})),
    ] {
        let mut request = json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": "na000001", "ids": null});
        for (key, value) in place.as_object().unwrap() {
            request[key] = value.clone();
        }
        let done = f.call(edit, &request.to_string());
        assert_eq!(done["ok"], false, "{edit} {place}: {done}");
        assert_eq!(
            done["errors"][0]["code"], "over_constrained",
            "{edit} {place}: {done}"
        );
        let named = done["errors"][0]["elements"].as_array().unwrap();
        let tangencies = ["kt000001", "kv000001", "km000001", "kn000001"];
        assert!(
            !named.is_empty()
                && named
                    .iter()
                    .all(|k| tangencies.contains(&k.as_str().unwrap())),
            "{edit} {place}: {done}"
        );
        assert_eq!(f.saved_sketch(), before, "{edit} {place}");
    }
}

/// The line `na000001` from (0, 0) to (60, 0), level and on the x axis, touched from above by
/// the construction circle `ca000001`, radius 5, whose centre is `kd000001`, 20 mm, from the
/// origin along x. ps000001, the contact as drawn, (20, 0), is held on the line (`kh000001`)
/// and ends the arc `ma000001`, a quarter turn about (20, -3) from (23, -3), tangent on the
/// circle there (`km000001`); and the line `nb000001` runs from the arc's start back to (0, 0).
/// So the line's part to the contact, the arc, and that line close a profile.
const A_PROFILE_CLOSED_AT_A_CONTACT: &str = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Contact", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 60, "y": 0, "construction": false}, {"id": "pc000001", "x": 20, "y": 5, "construction": true}, {"id": "pm000001", "x": 20, "y": -3, "construction": false}, {"id": "pm000002", "x": 23, "y": -3, "construction": false}, {"id": "ps000001", "x": 20, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "nb000001", "from": "pm000002", "to": "pa000001", "construction": false}], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": true}], "arcs": [{"id": "ma000001", "center": "pm000001", "start": "pm000002", "end": "ps000001", "construction": false}], "constraints": [{"id": "kd000001", "type": "distance_x", "a": "origin", "b": "pc000001", "value": 20, "driving": true}, {"id": "kg000001", "type": "horizontal", "line": "na000001"}, {"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}, {"id": "km000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "ca000001", "direction": "opposite"}, {"id": "kr000001", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}, {"id": "kt000001", "type": "tangent", "a": "ca000001", "b": "na000001", "side": "left"}, {"id": "kx000001", "type": "on", "point": "pa000001", "curve": "x_axis"}]}"#;

#[test]
fn a_trim_back_to_a_contact_a_solve_left_the_end_beside_ends_at_the_end_from_either_side() {
    // #844: the circle's distance changed, the solve leaves ps000001, held on the line and on
    // the circle, up to sqrt(2 * 5 * 1e-10) = 3.2e-5 mm along from where they touch, and more
    // where the solve stops short of that: past the 1e-7 mm of one place. The line trimmed back
    // to it ends at it from either side, tangent on the circle there, and no point is added
    // beside it; reopened, no drift. From the right, what's left closes the profile, which a
    // pad then takes.
    let pad = r#"{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 5, "reversed": false}}"#;
    for to in [26.5, 31.0, 42.0] {
        for (side, end, direction) in [(1.0, "to", "opposite"), (-1.0, "from", "same")] {
            let case = format!("{to}, {side}");
            let f = opened(&document(&[A_PROFILE_CLOSED_AT_A_CONTACT]));
            f.ran(
                "set_field",
                &json!({"session": "s1", "revision": 1, "feature": "s0000001", "field": "constraints.kd000001.value", "value": to}).to_string(),
            );
            let solved = f.saved_sketch();
            let x = |sketch: &Value, id: &str| member(sketch, "points", id)["x"].as_f64().unwrap();
            let beside = (x(&solved, "ps000001") - x(&solved, "pc000001")).abs();
            assert!(
                beside > 1e-6,
                "{case}: {beside} mm along, so nothing to tell apart"
            );
            let trimmed = f.ran(
                "sketch_trim",
                &json!({"session": "s1", "revision": 2, "sketch": "s0000001", "curve": "na000001", "pick": [to + side * 10.0, 0], "ids": null}).to_string(),
            );
            assert_eq!(trimmed["added"], json!([]), "{case}: {trimmed}");
            assert_eq!(f.problems(), json!([]), "{case}");
            f.close();
            f.open();
            assert_eq!(f.problems(), json!([]), "{case}: reopened");
            let saved = f.saved_sketch();
            assert_eq!(
                member(&saved, "lines", "na000001")[end],
                "ps000001",
                "{case}: {saved}"
            );
            let tangent = member(&saved, "constraints", "kt000001");
            for (key, value) in [
                ("type", "tangent_on"),
                ("a", "na000001"),
                ("at", "ps000001"),
                ("b", "ca000001"),
                ("direction", direction),
            ] {
                assert_eq!(tangent[key], value, "{case}: {saved}");
            }
            // The solve then draws the end on the contact: no farther than it was from it.
            for point in saved["points"].as_array().unwrap() {
                let id = point["id"].as_str().unwrap();
                let (was, now) = (member(&solved, "points", id), point);
                for axis in ["x", "y"] {
                    let moved = (was[axis].as_f64().unwrap() - now[axis].as_f64().unwrap()).abs();
                    assert!(moved < 2.0 * beside, "{case}: {id} moved {moved} mm");
                }
            }
            if side > 0.0 {
                f.close();
                let mut padded: Value = serde_json::from_str(&document(&["{}", pad])).unwrap();
                padded["features"][0] = saved;
                std::fs::write(f.path(), padded.to_string()).unwrap();
                f.open();
                assert_eq!(f.problems(), json!([]), "{case}: padded");
            }
        }
    }
}

/// #844's sketch as the real worker solved it, from a drawing a little off: the line `na000001`
/// from the origin to (80, 0); the construction circle `ca000001`, radius 2, tangent to it, its
/// centre 26.003 mm along; and the arc `ma000001`, radius 3.295 mm, about (26.00299, 3.29496),
/// from (28.57008, 1.22933) round to ps000001, on the line and tangent on the circle there. The
/// solve left ps000001 1.40e-5 mm along from under the circle's centre, and the arc touches the
/// line 2.31e-5 mm back from it, under its own.
const AN_ARC_A_SOLVE_LEFT_LEANING: &str = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Leaning", "plane": "xy", "points": [{"id": "pa000001", "x": 4.83721436356091e-21, "y": 0, "construction": false}, {"id": "pa000002", "x": 80, "y": 0, "construction": false}, {"id": "pc000001", "x": 26.003, "y": 2, "construction": true}, {"id": "pm000001", "x": 26.002990928292583, "y": 3.294961447366903, "construction": false}, {"id": "pm000002", "x": 28.57008085652202, "y": 1.2293331555348046, "construction": false}, {"id": "ps000001", "x": 26.00301401077605, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 2, "construction": true}], "arcs": [{"id": "ma000001", "center": "pm000001", "start": "pm000002", "end": "ps000001", "construction": false}], "constraints": [{"id": "k1000001", "type": "horizontal", "line": "na000001"}, {"id": "k2000001", "type": "on", "point": "pa000001", "curve": "x_axis"}, {"id": "k3000001", "type": "radius", "curve": "ca000001", "value": 2, "driving": true}, {"id": "k4000001", "type": "distance_x", "a": "origin", "b": "pc000001", "value": 26.003, "driving": true}, {"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}, {"id": "km000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "ca000001", "direction": "opposite"}, {"id": "kt000001", "type": "tangent", "a": "ca000001", "b": "na000001", "side": "left"}]}"#;

#[test]
fn a_trim_by_an_arc_a_solve_left_leaning_over_its_held_end_adds_no_point_beside_it() {
    // The line back to the arc's end from either side ends there; the arc, picked near its
    // middle, 115.6 degrees round, goes whole, cut by nothing but at its own end.
    for (curve, pick, end) in [
        ("na000001", [50.0, 0.0], Some("to")),
        ("na000001", [10.0, 0.0], Some("from")),
        ("ma000001", [24.579_849, 6.266_735], None),
    ] {
        let f = opened(&document(&[AN_ARC_A_SOLVE_LEFT_LEANING]));
        assert_eq!(f.problems(), json!([]));
        let trimmed = f.ran(
            "sketch_trim",
            &json!({"session": "s1", "revision": 1, "sketch": "s0000001", "curve": curve, "pick": pick, "ids": null}).to_string(),
        );
        assert_eq!(
            trimmed["added"],
            json!([]),
            "{curve} at {pick:?}: {trimmed}"
        );
        assert_eq!(f.problems(), json!([]), "{curve} at {pick:?}");
        let saved = f.saved_sketch();
        match end {
            Some(end) => assert_eq!(
                member(&saved, "lines", curve)[end],
                "ps000001",
                "{pick:?}: {saved}"
            ),
            None => assert_eq!(saved["arcs"], json!([]), "{saved}"),
        }
    }
}

#[test]
fn a_second_trim_before_the_first_is_committed_leaves_nothing_beside_the_end_they_share() {
    // The line trimmed back to the arc's end shares it, and its `on` goes as implied. Inside a
    // transaction the file's coordinates stay as they were, so the arc still touches the line
    // 2.31e-5 mm from that end; what's left of the line goes whole, and so does the arc.
    for (curve, list, pick) in [
        ("na000001", "lines", [10.0, 0.0]),
        ("ma000001", "arcs", [24.579_849, 6.266_735]),
    ] {
        let f = opened(&document(&[AN_ARC_A_SOLVE_LEFT_LEANING]));
        f.ran("begin", r#"{"session": "s1"}"#);
        for (revision, curve, pick) in [(1, "na000001", [50.0, 0.0]), (2, curve, pick)] {
            let trimmed = f.ran(
                "sketch_trim",
                &json!({"session": "s1", "revision": revision, "sketch": "s0000001", "curve": curve, "pick": pick, "ids": null}).to_string(),
            );
            assert_eq!(
                trimmed["added"],
                json!([]),
                "{curve} at {pick:?}: {trimmed}"
            );
        }
        f.ran(
            "commit",
            r#"{"session": "s1", "path": null, "replace": false}"#,
        );
        assert_eq!(f.problems(), json!([]), "{curve}");
        assert_eq!(f.saved_sketch()[list], json!([]), "{curve}");
    }
}

/// The line `na000001` along the x axis from the origin to (80, 0); the construction circle
/// `ca000001`, radius 5, that a dimension puts 5 from it, no `tangent` said; and the line
/// `nb000001`, starting at ps000001, held on both, where they touch.
const A_LINE_ENDING_WHERE_DIMENSIONS_MAKE_A_TOUCH: &str = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Dimensions", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 80, "y": 0, "construction": false}, {"id": "pb000001", "x": 20, "y": -5, "construction": false}, {"id": "pc000001", "x": 20, "y": 5, "construction": true}, {"id": "ps000001", "x": 20, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "nb000001", "from": "ps000001", "to": "pb000001", "construction": false}], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": true}], "arcs": [], "constraints": [{"id": "kd000001", "type": "distance_x", "a": "origin", "b": "pc000001", "value": 20, "driving": true}, {"id": "kg000001", "type": "horizontal", "line": "na000001"}, {"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}, {"id": "km000001", "type": "on", "point": "ps000001", "curve": "ca000001"}, {"id": "kp000001", "type": "point_line_distance", "point": "pc000001", "line": "na000001", "value": 5, "side": "left", "driving": true}, {"id": "kr000001", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}, {"id": "kx000001", "type": "on", "point": "pa000001", "curve": "x_axis"}]}"#;

#[test]
fn a_trim_back_to_a_touch_dimensions_make_ends_at_the_end_held_on_both_from_either_side() {
    // The circle's distance changed, the solve leaves ps000001 beside the touch as drawn, as it
    // does beside a tangency's. The trim ends there from either side, adding nothing; reopened,
    // no drift.
    for to in [26.5, 31.0, 42.0] {
        for (side, end) in [(1.0, "to"), (-1.0, "from")] {
            let case = format!("{to}, {side}");
            let f = opened(&document(&[A_LINE_ENDING_WHERE_DIMENSIONS_MAKE_A_TOUCH]));
            f.ran(
                "set_field",
                &json!({"session": "s1", "revision": 1, "feature": "s0000001", "field": "constraints.kd000001.value", "value": to}).to_string(),
            );
            let solved = f.saved_sketch();
            let x = |id: &str| member(&solved, "points", id)["x"].as_f64().unwrap();
            let beside = (x("ps000001") - x("pc000001")).abs();
            assert!(
                beside > 1e-6,
                "{case}: {beside} mm along, so nothing to tell apart"
            );
            let trimmed = f.ran(
                "sketch_trim",
                &json!({"session": "s1", "revision": 2, "sketch": "s0000001", "curve": "na000001", "pick": [to + side * 10.0, 0], "ids": null}).to_string(),
            );
            assert_eq!(trimmed["added"], json!([]), "{case}: {trimmed}");
            assert_eq!(f.problems(), json!([]), "{case}");
            let saved = f.saved_sketch();
            assert_eq!(
                member(&saved, "lines", "na000001")[end],
                "ps000001",
                "{case}: {saved}"
            );
            f.close();
            f.open();
            assert_eq!(f.problems(), json!([]), "{case}: reopened");
        }
    }
}
