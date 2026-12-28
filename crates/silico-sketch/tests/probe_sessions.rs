//! Temporary, on a branch that's never merged (probe/sketch-edit-ids): #843's trim with its
//! IDs in either order, and #844's trim after a dimension moved the contact, through the
//! sessions' own commands on the real sketch worker. Asserts nothing: prints what each says.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, dead_code)]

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


fn trimmed(f: &Fixture, revision: u64, pick: [f64; 2]) -> Value {
    f.call("sketch_trim", &json!({"session": "s1", "revision": revision, "sketch": "s0000001", "curve": "na000001", "pick": pick, "ids": null}).to_string())
}

fn said(done: &Value) -> String {
    if done["ok"] == true {
        return "made".to_owned();
    }
    let e = &done["errors"][0];
    format!("{} {} : {}", e["code"], e["elements"], e["message"])
}

#[test]
fn p843_the_same_trim_with_its_ids_in_either_order() {
    for starts in [false, true] {
        for (hold, tangent) in [("kh000001", "kt000001"), ("kz000001", "kt000001"), ("kh000001", "ka000001")] {
            let file = tangent_arc_and_a_lines_middle_at_the_contact([20.0, 0.0], starts)
                .replace("kh000001", hold)
                .replace("kt000001", tangent);
            for pick in [[24.0, 2.0], [16.0, 2.0]] {
                let f = opened(&file);
                let (problems, redundant) = f.redundant();
                let before = f.ran("check", r#"{"session": "s1", "model": "current", "fresh": false}"#)["warnings"].clone();
                println!("P843 curve ends there {starts}, on {hold}, tangent {tangent}, pick {pick:?}: {} | before: {problems} {redundant:?} {}",
                    said(&trimmed(&f, 1, pick)), before[0]["elements"]);
            }
        }
    }
}

#[test]
fn p843_the_same_file_and_request_tried_again() {
    let line = tangent_line_and_an_arc_from_the_contact([20.0, 0.0]);
    let two = line
        .replace(r#"{"id": "pm000001""#, r#"{"id": "pd000001", "x": 20, "y": -5, "construction": false}, {"id": "pm000001""#)
        .replace(r#""circles": ["#, r#""circles": [{"id": "cb000001", "center": "pd000001", "radius": 5, "construction": false}, "#)
        .replace(r#""constraints": ["#, r#""constraints": [{"id": "kn000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "cb000001", "direction": "same"}, {"id": "kv000001", "type": "tangent", "a": "cb000001", "b": "na000001", "side": "right"}, "#);
    // A line held level by a horizontal, a parallel, and one more, crossed by two uprights, a
    // trim of whose middle copies each: the copies' IDs are drawn.
    let twice = |third: &str| document(&[&format!(r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "Twice", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": false}}, {{"id": "pa000002", "x": 40, "y": 0, "construction": false}}, {{"id": "pb000001", "x": 0, "y": 9, "construction": false}}, {{"id": "pb000002", "x": 40, "y": 9, "construction": false}}, {{"id": "pc000001", "x": 10, "y": -3, "construction": false}}, {{"id": "pc000002", "x": 10, "y": 3, "construction": false}}, {{"id": "pd000001", "x": 30, "y": -3, "construction": false}}, {{"id": "pd000002", "x": 30, "y": 3, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": false}}, {{"id": "nc000001", "from": "pc000001", "to": "pc000002", "construction": false}}, {{"id": "nd000001", "from": "pd000001", "to": "pd000002", "construction": false}}], "circles": [], "arcs": [], "constraints": [{{"id": "ka000001", "type": "horizontal", "line": "na000001"}}, {{"id": "kb000001", "type": "horizontal", "line": "nb000001"}}{third}, {{"id": "kp000001", "type": "parallel", "a": "na000001", "b": "nb000001"}}]}}"#)]);
    for (name, file, pick) in [
        ("two circles at the contact", two, [30.0, 0.0]),
        ("held level twice, the middle", twice(""), [20.0, 0.0]),
        ("held level twice, an end", twice(""), [5.0, 0.0]),
        ("held level three times, the middle", twice(r#", {"id": "kc000001", "type": "horizontal", "line": "na000001"}"#), [20.0, 0.0]),
    ] {
        let mut answers = std::collections::BTreeMap::new();
        for _ in 0..24 {
            let f = opened(&file);
            let done = trimmed(&f, 1, pick);
            *answers.entry(if done["ok"] == true { "made".to_owned() } else { done["errors"][0]["code"].to_string() }).or_insert(0) += 1;
        }
        println!("P843 again, {name}: {answers:?}");
    }
}

fn place(sketch: &Value, id: &str) -> [f64; 2] {
    let p = sketch["points"].as_array().unwrap().iter().find(|p| p["id"] == id).unwrap();
    [p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()]
}

#[test]
fn p844_a_dimension_moves_the_contact_then_the_line_is_trimmed_back_to_it_and_padded() {
    // The line from (0, 0) to (60, 0) touches a construction circle, whose centre's distance
    // from the origin is a dimension; an arc ends at the contact, tangent on the circle and
    // held on the line, and a line closes the profile from the arc back to (0, 0). Trimmed
    // back to the contact from the right, the profile is closed as anyone sees it.
    for to in [23.0, 26.5, 31.0, 35.7, 17.2, 14.9, 42.0, 20.001] {
        let sketch = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Contact", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 60, "y": 0, "construction": false}, {"id": "pc000001", "x": 20, "y": 5, "construction": true}, {"id": "pm000001", "x": 20, "y": -3, "construction": false}, {"id": "pm000002", "x": 23, "y": -3, "construction": false}, {"id": "ps000001", "x": 20, "y": 0, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "nb000001", "from": "pm000002", "to": "pa000001", "construction": false}], "circles": [{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": true}], "arcs": [{"id": "ma000001", "center": "pm000001", "start": "pm000002", "end": "ps000001", "construction": false}], "constraints": [{"id": "kd000001", "type": "distance_x", "a": "origin", "b": "pc000001", "value": 20, "driving": true}, {"id": "kg000001", "type": "horizontal", "line": "na000001"}, {"id": "kh000001", "type": "on", "point": "ps000001", "curve": "na000001"}, {"id": "km000001", "type": "tangent_on", "a": "ma000001", "at": "ps000001", "b": "ca000001", "direction": "opposite"}, {"id": "kr000001", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}, {"id": "kt000001", "type": "tangent", "a": "ca000001", "b": "na000001", "side": "left"}, {"id": "kx000001", "type": "on", "point": "pa000001", "curve": "x_axis"}]}"#;
        let pad = r#"{"id": "p0000001", "type": "pad", "v": 1, "name": "Pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 5, "reversed": false}}"#;
        let f = opened(&document(&[sketch]));
        let set = f.call("set_field", &json!({"session": "s1", "revision": 1, "feature": "s0000001", "field": "constraints.kd000001.value", "value": to}).to_string());
        if set["ok"] != true {
            println!("P844 to {to}: the dimension: {set}");
            continue;
        }
        let saved = f.saved_sketch();
        let (c, held) = (place(&saved, "pc000001"), place(&saved, "ps000001"));
        println!("P844 to {to}: the held end is {:e} mm along from the contact, {:e} off the line", held[0] - c[0], held[1]);
        for pick in [c[0] + 12.0, c[0] - 6.0] {
            f.close();
            let mut file: Value = serde_json::from_str(&document(&[sketch])).unwrap();
            file["features"][0] = saved.clone();
            std::fs::write(f.path(), file.to_string()).unwrap();
            f.open();
            let done = trimmed(&f, 1, [pick, 0.0]);
            let after = f.saved_sketch();
            let line = after["lines"].as_array().unwrap().iter().find(|l| l["id"] == "na000001").cloned().unwrap_or(Value::Null);
            let shared = line["from"] == "ps000001" || line["to"] == "ps000001";
            let end = if pick > c[0] { &line["to"] } else { &line["from"] };
            let gap = end.as_str().map(|e| { let e = place(&after, e); (e[0] - held[0]).hypot(e[1] - held[1]) });
            let checked = f.ran("check", r#"{"session": "s1", "model": "current", "fresh": false}"#);
            let codes: Vec<&Value> = checked["warnings"].as_array().unwrap().iter().map(|w| &w["code"]).collect();
            println!("P844   pick {pick}: {} | shares the held end {shared}, gap {gap:?} mm, warnings {codes:?}, the trim's answer {}",
                said(&done), done["result"]);
            // And a pad of what's left.
            if pick > c[0] {
                f.close();
                let mut file: Value = serde_json::from_str(&document(&[sketch, pad])).unwrap();
                file["features"][0] = after.clone();
                std::fs::write(f.path(), file.to_string()).unwrap();
                f.open();
                let checked = f.ran("check", r#"{"session": "s1", "model": "current", "fresh": false}"#);
                println!("P844     padded: {} | warnings {}", checked["problems"], checked["warnings"]);
            }
        }
    }
}
