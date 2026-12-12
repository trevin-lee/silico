//! break-it on Planes 2's `plane` read (docs/ports/construction-planes.md, section 7.4 and
//! decision 7), on the fake kernel: a plane the rebuild placed exactly at the reach it
//! admits, from a tilted face forged so its offset is the bound's own value; every kind of
//! wrong ID (none, a sketch, a box, a suppressed plane, a plane under a suppressed sketch);
//! a chain of planes past the reach, blocked at its root; a broken reference; a kernel fault
//! describing the face a plane is on, and a plane on that plane; −0 wherever an offset of 0
//! meets a flipped normal; each axis normal's default token, and the token `add_feature`
//! writes against the read's at the ties F1 breaks by a last bit; a plane placed in the same
//! look as the plane it's on; `published` before the first rebuild publishes, reads racing
//! edits, and reads after an undo and a reload; and odd arguments by name, as MCP sends them.
//!
//! Every expected value is worked by hand from the document's numbers and the forged
//! geometry (section 7.3: n and d of each method, the frame's origin n·d, x the token
//! projected, y = n × x), never through the code's own arithmetic.

use super::model::WAIT;
use super::sweeps::{box_at, checked_document, document, id, rectangle};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use silico_core::ErrorCode;
use silico_core::cache::Cache;
use silico_core::command::plane::read;
use silico_core::command::{Call, Sessions};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::Op;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::sketch::SketchSolver;
use silico_protocol::{Description, MAX_FRAME_ORIGIN, Reply, Surface};

// ---------------------------------------------------------------------------------------
// Documents.

fn plane(id: &str, method: &str, reversed: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": {reversed}}}"#
    )
}

fn offset(id: &str, from: &str, distance: &str, reversed: bool) -> String {
    plane(
        id,
        &format!(r#"{{"type": "offset", "from": "{from}", "distance": {distance}}}"#),
        reversed,
    )
}

fn angled(id: &str, from: &str, hinge: &str, angle: &str) -> String {
    plane(
        id,
        &format!(r#"{{"type": "angle", "from": "{from}", "hinge": "{hinge}", "angle": {angle}}}"#),
        false,
    )
}

/// A box `id` `length` long, 1 × 1, at the origin.
fn boxed(id: &str, length: f64) -> String {
    box_at(id, [0.0, 0.0, 0.0], length, 1.0, 1.0)
}

/// A 4 × 2 rectangle from (1, 1), sketch `id`, on the plane feature `plane` with `x`.
fn sketch_on(id: &str, plane: &str, x: &str) -> String {
    rectangle(id, "xy", [1.0, 1.0], 4.0, 2.0).replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{plane}", "x": "{x}", "reversed": false}}"#),
    )
}

fn strs(features: &[String]) -> Vec<&str> {
    features.iter().map(String::as_str).collect()
}

// ---------------------------------------------------------------------------------------
// The fake, a box's face forged.

/// The fake, box `length` long described as the fake describes it, its Face6 the plane of
/// normal `normal` through `location`.
fn forged_face(length: f64, normal: [f64; 3], location: [f64; 3]) -> FakeKernel {
    let kernel = FakeKernel::new(2).unwrap();
    kernel.answer_instead(move |op| {
        let Op::DescribeAll { shape } = op else {
            return None;
        };
        let made = FakeKernel::describe(shape)?;
        if !made.starts_with(&format!("box({length}, ")) {
            return None;
        }
        let mut description: Description = FakeKernel::described(shape)?;
        description.faces[5].surface = Surface::Plane { normal, location };
        Some(Reply::DescribedAll(description))
    });
    kernel
}

fn published(kernel: FakeKernel, features: &[String]) -> Arc<Model> {
    let engine = Recompute::new(kernel).with_sketches(FakeSketches::new());
    match engine
        .start(checked_document(&strs(features)))
        .wait_timeout(WAIT)
    {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish in {WAIT:?}"),
    }
}

// ---------------------------------------------------------------------------------------
// Through a session, by name, as MCP's server calls.

struct Opened {
    dir: tempfile::TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
}

fn opened(kernel: FakeKernel, features: &[String]) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::new(kernel),
        |cache: &std::path::Path| Cache::unsealed(cache),
        move || Ok(Box::new(sketches.clone()) as Box<dyn SketchSolver>),
    );
    let opened = Opened { dir, sessions };
    std::fs::write(opened.path(), document(&strs(features))).unwrap();
    let answer = opened.call(
        "open",
        &json!({"path": opened.path().to_str().unwrap(), "create": false}),
    );
    assert_eq!(answer["ok"], true, "{answer}");
    opened
}

impl Opened {
    fn path(&self) -> std::path::PathBuf {
        self.dir.path().join("planes.silico")
    }

    fn raw(&self, name: &str, arguments: &str) -> Value {
        match self.sessions.call(name, arguments) {
            Call::Running(calling) => {
                let answered = calling
                    .wait_timeout(WAIT)
                    .unwrap_or_else(|_| panic!("{name} didn't answer in {WAIT:?}"));
                serde_json::from_str(&answered.text).unwrap()
            }
            Call::Unknown => panic!("no command {name}"),
        }
    }

    fn call(&self, name: &str, arguments: &Value) -> Value {
        self.raw(name, &arguments.to_string())
    }

    /// `plane` of `model` on `plane`, the envelope.
    fn plane(&self, model: &str, plane: &str) -> Value {
        self.call(
            "plane",
            &json!({"session": "s1", "model": model, "plane": plane}),
        )
    }

    /// `plane` of the current model, the envelope as its text, as MCP's server sends it.
    fn plane_text(&self, plane: &str) -> String {
        match self.sessions.call(
            "plane",
            &json!({"session": "s1", "model": "current", "plane": plane}).to_string(),
        ) {
            Call::Running(calling) => match calling.wait_timeout(WAIT) {
                Ok(answered) => answered.text,
                Err(_) => panic!("plane didn't answer in {WAIT:?}"),
            },
            Call::Unknown => panic!("no command plane"),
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

    #[track_caller]
    fn set(&self, feature: &str, field: &str, value: Value) {
        let revision = self.revision();
        let answer = self.call(
            "set_field",
            &json!({"session": "s1", "revision": revision, "feature": feature, "field": field, "value": value}),
        );
        assert_eq!(answer["ok"], true, "{field}: {answer}");
    }
}

/// The one error of a refused envelope.
#[track_caller]
fn refusal(envelope: &Value) -> &Value {
    assert_eq!(envelope["ok"], false, "{envelope}");
    assert_eq!(envelope["total"], 1, "{envelope}");
    &envelope["errors"][0]
}

// ---------------------------------------------------------------------------------------
// The reach.

/// A unit normal whose every multiple by √3 · 1e6 · (1 + 16ε) (`MAX_FRAME_ORIGIN`) is, by
/// `vec3::norm`, an ulp longer than that: found by a search in IEEE doubles, the normal as
/// given (its own `normalize` leaves it as it is), and a point on its plane, n · p computed
/// x, then y, then z, exactly `MAX_FRAME_ORIGIN` − 1e6.
const TILTED: [f64; 3] = [
    -0.729_467_661_258_305_9,
    0.494_860_133_196_819_5,
    -0.472_218_572_009_576_73,
];
const ON_IT: [f64; 3] = [
    -534_007.390_519_527_3,
    362_262.760_140_376_86,
    -345_687.986_988_635_5,
];

#[test]
fn a_plane_whose_origin_lands_an_ulp_past_the_reach_is_refused_by_the_rebuild_never_read_as_a_bug()
{
    // Broke before its fix: the rebuild's reach (`within_reach`: |d| at most
    // MAX_FRAME_ORIGIN) and the frame's (`FaceFrame::check`: |n · d| at most the same) were
    // two rules on one bound, and n's length is 1 only to rounding. A plane 1e6 from a face
    // whose n · p is MAX_FRAME_ORIGIN − 1e6 has d = MAX_FRAME_ORIGIN exactly (1732050.8075688833),
    // which the rebuild placed; its frame's origin n · d is 1732050.8075688835 long, an ulp
    // past, so the read refused it whole as `internal`, "the plane w0000001 is placed, but
    // its default frame can't be made", a bug in Silico, and a sketch on it failed "plane
    // w0000001's frame can't place a sketch" though the plane stood placed. The fix: the
    // rebuild measures the reach as the frame does, the length of n · d, so it refuses the
    // plane with its own words; the read gives that refusal as `plane_problem`, and the
    // sketch is blocked on the plane.
    let features = [
        boxed("b0000001", 7.0),
        offset("w0000001", "b0000001.box.Face6", "1000000", false),
        sketch_on("s0000001", "w0000001", "+x"),
    ];
    let model = published(forged_face(7.0, TILTED, ON_IT), &features);
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("w0000001")) else {
        panic!("{:?}", model.outcome(&id("w0000001")));
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("method"));
    // The reach said is n · d's length, an ulp past |d| = 1732050.8075688833.
    assert_eq!(
        error.message(),
        "plane w0000001 is 1732050.8075688835 mm from the model's origin: past √3 · 1e6 mm (a kilometre on each axis), as far as a sketch's plane may be"
    );
    let read = read(&model, &id("w0000001")).unwrap();
    assert_eq!(read.placed.unwrap_err(), *error);
    assert_eq!(
        model.outcome(&id("s0000001")),
        Some(&FeatureOutcome::Blocked { on: id("w0000001") })
    );
}

#[test]
fn a_plane_exactly_at_the_reach_is_placed_read_and_sketched_on() {
    // The reach is a bound a plane may be at: on an axis normal n · d is d exactly, so a
    // plane 1e6 from a face at z = MAX_FRAME_ORIGIN − 1e6 (exact in f64: the sum gives the
    // bound back) has its origin at the bound, which the frame's check takes (`>`), so the
    // rebuild must too, or it refuses a plane a sketch can be placed on. Its frame: origin
    // (0, 0, d), token +x, y = Z × X = +Y; and a sketch on it is placed on that frame.
    let at = MAX_FRAME_ORIGIN - 1_000_000.0;
    assert_eq!(at + 1_000_000.0, MAX_FRAME_ORIGIN);
    let features = [
        boxed("b0000001", 7.0),
        offset("w0000001", "b0000001.box.Face6", "1000000", false),
        sketch_on("s0000001", "w0000001", "+x"),
    ];
    let model = published(forged_face(7.0, [0.0, 0.0, 1.0], [0.0, 0.0, at]), &features);
    let placed = read(&model, &id("w0000001")).unwrap().placed.unwrap();
    assert_eq!(placed.at.offset, MAX_FRAME_ORIGIN);
    assert_eq!(placed.frame.origin, [0.0, 0.0, MAX_FRAME_ORIGIN]);
    assert_eq!(placed.frame.x, [1.0, 0.0, 0.0]);
    assert_eq!(placed.frame.y, [0.0, 1.0, 0.0]);
    assert_eq!(model.frame(&id("s0000001")), Some(&placed.frame));
}

#[test]
fn a_plane_a_nanometre_inside_the_reach_on_an_axis_is_read_exactly() {
    // On an axis normal n · d is d exactly, so the frame's reach is the offset's: 1e6 from a
    // plane 732050.807568 from `xy` is z = 1732050.807568 (√3 · 1e6 less 8.8e-7), placed and
    // read; its origin (0, 0, d), token +x, y = Z × X = +Y. The offset is the sum of the two
    // distances in f64 (section 7.8), so within 4ε of the sum of their sizes, 1732050.807568
    // · 4ε ≈ 1.5e-9 mm, of the exact one, and the origin's z is the offset itself.
    let features = [
        offset("w0000001", "xy", "732050.807568", false),
        offset("w0000002", "w0000001", "1000000", false),
    ];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let answer = o.plane("current", "w0000002");
    assert_eq!(answer["ok"], true, "{answer}");
    let placed = &answer["result"]["placed"];
    let d = placed["offset"].as_f64().unwrap();
    assert!(
        (d - 1_732_050.807_568).abs() <= 4.0 * f64::EPSILON * 1_732_050.807_568,
        "{answer}"
    );
    assert_eq!(placed["origin"], json!([0, 0, d]), "{answer}");
    assert_eq!(answer["result"]["plane_problem"], Value::Null, "{answer}");
    for (field, value) in [
        ("normal", json!([0, 0, 1])),
        ("default_x", json!("+x")),
        ("x", json!([1, 0, 0])),
        ("y", json!([0, 1, 0])),
    ] {
        assert_eq!(placed[field], value, "{field}: {answer}");
    }
}

// ---------------------------------------------------------------------------------------
// Every kind of wrong ID.

#[test]
fn every_kind_of_wrong_id_is_refused_naming_plane_and_a_plane_under_a_suppressed_sketch_reads() {
    // w0000001 placed, a sketch on it suppressed (its dependent), w0000002 suppressed, a box.
    let suppressed_sketch = sketch_on("s0000001", "w0000001", "+x").replacen(
        r#""v": 1, "#,
        r#""v": 1, "suppressed": true, "#,
        1,
    );
    let suppressed_plane = offset("w0000002", "xy", "5", false).replacen(
        r#""v": 1, "#,
        r#""v": 1, "suppressed": true, "#,
        1,
    );
    let features = [
        offset("w0000001", "xy", "3", false),
        suppressed_sketch,
        suppressed_plane,
        boxed("b0000001", 2.0),
    ];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let revision = o.revision();
    let text = o.text();
    let planes = json!(["w0000001", "w0000002"]);
    for (plane, message) in [
        ("zzzzzzzz", "the document has no feature zzzzzzzz"),
        ("s0000001", "s0000001 is a sketch, not a construction plane"),
        ("b0000001", "b0000001 is a box, not a construction plane"),
    ] {
        for model in ["current", "published"] {
            let answer = o.plane(model, plane);
            let error = refusal(&answer);
            assert_eq!(
                (
                    &error["code"],
                    &error["parameter"],
                    &error["message"],
                    &error["candidates"],
                    &error["feature"],
                ),
                (
                    &json!("invalid_input"),
                    &json!("plane"),
                    &json!(message),
                    &planes,
                    &Value::Null,
                ),
                "{plane}, {model}: {answer}"
            );
        }
    }
    let answer = o.plane("current", "w0000002");
    let error = refusal(&answer);
    assert_eq!(
        (&error["code"], &error["parameter"], &error["feature"]),
        (&json!("invalid_input"), &json!("plane"), &json!("w0000002")),
        "{answer}"
    );
    assert_eq!(
        error["message"],
        "w0000002 is suppressed, so it isn't placed"
    );
    // The plane whose dependent is suppressed is placed: z = 3, +Z.
    let answer = o.plane("current", "w0000001");
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(
        answer["result"]["placed"],
        json!({"normal": [0, 0, 1], "offset": 3, "origin": [0, 0, 3], "default_x": "+x", "x": [1, 0, 0], "y": [0, 1, 0]})
    );
    // Reads change nothing.
    assert_eq!(o.revision(), revision);
    assert_eq!(o.text(), text);
}

#[test]
fn candidates_are_the_first_five_planes_in_timeline_order_of_many() {
    // Twelve planes, none placed past the first five offered: CANDIDATES (5), the
    // timeline's first, whatever their IDs' order.
    let ids = [
        "wz000000", "wa000000", "wy000000", "wb000000", "wx000000", "wc000000", "ww000000",
        "wd000000", "wv000000", "we000000", "wt000000", "wf000000",
    ];
    let features: Vec<String> = ids
        .iter()
        .enumerate()
        .map(|(k, plane)| offset(plane, "xy", &k.to_string(), false))
        .collect();
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let answer = o.plane("current", "w0000001");
    let error = refusal(&answer);
    assert_eq!(
        error["candidates"],
        json!(["wz000000", "wa000000", "wy000000", "wb000000", "wx000000"])
    );
}

// ---------------------------------------------------------------------------------------
// Planes not placed.

#[test]
fn a_chain_past_the_reach_is_blocked_at_its_root_each_read_naming_the_root() {
    // w0000001 1e6 from xy; w0000002 1e6 from it, z = 2e6, past √3 · 1e6: refused at the
    // rebuild. w0000003 and w0000004 on it in turn, each blocked on w0000002 (M2.4's root),
    // read as a read of a blocked feature's solid words it, naming the root to mend.
    let features = [
        offset("w0000001", "xy", "1000000", false),
        offset("w0000002", "w0000001", "1000000", false),
        offset("w0000003", "w0000002", "-1000000", false),
        offset("w0000004", "w0000003", "-1000000", false),
    ];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let root = o.plane("current", "w0000002");
    assert_eq!(root["ok"], true, "{root}");
    assert_eq!(root["result"]["placed"], Value::Null);
    let problem = &root["result"]["plane_problem"];
    assert_eq!(
        (&problem["code"], &problem["feature"], &problem["parameter"]),
        (
            &json!("invalid_input"),
            &json!("w0000002"),
            &json!("method")
        ),
        "{root}"
    );
    for plane in ["w0000003", "w0000004"] {
        let answer = o.plane("current", plane);
        assert_eq!(answer["ok"], true, "{answer}");
        assert_eq!(answer["result"]["placed"], Value::Null, "{answer}");
        let problem = &answer["result"]["plane_problem"];
        assert_eq!(problem["code"], "invalid_input", "{answer}");
        assert_eq!(problem["feature"], plane, "{answer}");
        assert_eq!(
            problem["message"],
            format!("{plane} didn't build, since it uses w0000002, which failed"),
            "{answer}"
        );
        assert_eq!(
            problem["suggestion"], "mend w0000002 first: `check` says why it failed",
            "{answer}"
        );
    }
}

#[test]
fn a_broken_reference_is_the_reads_problem_with_its_candidates() {
    // The box has six faces: Face9 names none. The plane's reference_broken, on method.from,
    // offering the box's faces.
    let features = [
        boxed("b0000001", 2.0),
        offset("w0000001", "b0000001.box.Face9", "1", false),
    ];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let answer = o.plane("current", "w0000001");
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["result"]["placed"], Value::Null);
    let problem = &answer["result"]["plane_problem"];
    assert_eq!(problem["code"], "reference_broken", "{answer}");
    assert_eq!(problem["feature"], "w0000001", "{answer}");
    assert_eq!(problem["parameter"], "method.from", "{answer}");
    let candidates = problem["candidates"].as_array().unwrap();
    assert!(!candidates.is_empty(), "{answer}");
    for candidate in candidates {
        assert!(
            candidate.as_str().unwrap().starts_with("b0000001.box.Face"),
            "{answer}"
        );
    }
    // And `check` says the same of it.
    let check = o.call(
        "check",
        &json!({"session": "s1", "model": "current", "fresh": false}),
    );
    assert_eq!(check["result"]["problems"][0], *problem, "{check}");
}

#[test]
fn a_kernel_fault_describing_the_face_is_the_reads_problem_and_a_plane_on_it_gives_the_same() {
    // The box's description crashes its worker (each time): the plane on its face can't be
    // placed, its problem the fault kept; the plane on that plane is blocked on it, its
    // problem the same fault (a read of a blocked feature gives the fault it met). Each read
    // answers, never `internal`.
    // The box's Face6 forged the plane z = 1, +Z, for when the kernel is well again.
    let kernel = forged_face(2.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
    let crashing = Arc::new(AtomicBool::new(true));
    let crashes = Arc::clone(&crashing);
    kernel.refuse(move |op| {
        (crashes.load(Ordering::SeqCst) && matches!(op, Op::DescribeAll { .. }))
            .then(|| silico_core::Error::new(ErrorCode::WorkerCrashed, "the kernel worker crashed"))
    });
    let features = [
        boxed("b0000001", 2.0),
        offset("w0000001", "b0000001.box.Face6", "1", false),
        offset("w0000002", "w0000001", "1", false),
    ];
    let o = opened(kernel, &features);
    let first = o.plane("current", "w0000001");
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["result"]["placed"], Value::Null, "{first}");
    let fault = &first["result"]["plane_problem"];
    assert_eq!(fault["code"], "worker_crashed", "{first}");
    let second = o.plane("current", "w0000002");
    assert_eq!(second["ok"], true, "{second}");
    assert_eq!(second["result"]["placed"], Value::Null, "{second}");
    assert_eq!(second["result"]["plane_problem"], *fault, "{second}");
    // The kernel well again: a fresh check places both.
    crashing.store(false, Ordering::SeqCst);
    let check = o.call(
        "check",
        &json!({"session": "s1", "model": "current", "fresh": true}),
    );
    assert_eq!(check["ok"], true, "{check}");
    let again = o.plane("current", "w0000002");
    assert_eq!(again["ok"], true, "{again}");
    assert_eq!(again["result"]["plane_problem"], Value::Null, "{again}");
    // Face6 is z = 1, +Z; 1 above, and 1 above that: z = 3.
    assert_eq!(
        again["result"]["placed"]["normal"],
        json!([0, 0, 1]),
        "{again}"
    );
    assert_eq!(again["result"]["placed"]["offset"], 3, "{again}");
}

// ---------------------------------------------------------------------------------------
// −0, and the default tokens.

#[test]
fn offsets_of_zero_from_flipped_planes_are_written_with_no_negative_zero() {
    // Each plane through the origin, so its d is 0 however it's flipped, and each x and y
    // with zeros of either sign worked out: none written −0.
    //   xy reversed: n −Z, token +x, x +X, y = (−Z) × X = −Y.
    //   xz (n −Y) reversed: n +Y, token −x, x −X, y = Y × (−X) = +Z. (A distance written
    //   "-0" isn't read: "zero written with a minus sign", write 0.)
    //   yz (n +X) reversed: n −X, token −y, x −Y, y = (−X) × (−Y) = +Z.
    //   on xy reversed, 0 further and reversed again: n +Z, d 0.
    //   −90° from xy about x: n = cos(−90°) Z + sin(−90°) (X × Z) = (0, 1, 6.1e-17), d = 0.
    let features = [
        offset("w0000001", "xy", "0", true),
        offset("w0000002", "xz", "0", true),
        offset("w0000003", "yz", "0", true),
        offset("w0000004", "w0000001", "0", true),
        angled("w0000005", "xy", "x", "-90"),
    ];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    for (plane, placed) in [
        (
            "w0000001",
            json!({"normal": [0, 0, -1], "offset": 0, "origin": [0, 0, 0], "default_x": "+x", "x": [1, 0, 0], "y": [0, -1, 0]}),
        ),
        (
            "w0000002",
            json!({"normal": [0, 1, 0], "offset": 0, "origin": [0, 0, 0], "default_x": "-x", "x": [-1, 0, 0], "y": [0, 0, 1]}),
        ),
        (
            "w0000003",
            json!({"normal": [-1, 0, 0], "offset": 0, "origin": [0, 0, 0], "default_x": "-y", "x": [0, -1, 0], "y": [0, 0, 1]}),
        ),
        (
            "w0000004",
            json!({"normal": [0, 0, 1], "offset": 0, "origin": [0, 0, 0], "default_x": "+x", "x": [1, 0, 0], "y": [0, 1, 0]}),
        ),
    ] {
        let text = o.plane_text(plane);
        assert!(
            !text.contains("-0,") && !text.contains("-0]") && !text.contains(": -0"),
            "{text}"
        );
        let answer: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(answer["result"]["placed"], placed, "{plane}: {text}");
    }
    let text = o.plane_text("w0000005");
    let answer: Value = serde_json::from_str(&text).unwrap();
    let placed = &answer["result"]["placed"];
    assert_eq!(placed["offset"], 0, "{text}");
    assert_eq!(placed["origin"], json!([0, 0, 0]), "{text}");
    assert!(
        !text.contains("-0,") && !text.contains("-0]") && !text.contains(": -0"),
        "{text}"
    );
}

#[test]
fn each_axis_normal_reads_its_default_token_and_frame_by_hand() {
    // F1: |n| largest along X gives ±y (by n's sign), along Y ∓x, along Z +x; so −Z's is +x
    // too, and no plane's default is +z or −z. y = n × x.
    let features = [
        offset("w0000001", "yz", "2", false),
        offset("w0000002", "yz", "2", true),
        offset("w0000003", "xz", "2", true),
        offset("w0000004", "xz", "2", false),
        offset("w0000005", "xy", "2", false),
        offset("w0000006", "xy", "2", true),
    ];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    for (plane, n, d, origin, token, x, y) in [
        // +X, x = 2.
        (
            "w0000001",
            [1, 0, 0],
            2,
            [2, 0, 0],
            "+y",
            [0, 1, 0],
            [0, 0, 1],
        ),
        // −X: x = 2 still.
        (
            "w0000002",
            [-1, 0, 0],
            -2,
            [2, 0, 0],
            "-y",
            [0, -1, 0],
            [0, 0, 1],
        ),
        // xz's n is −Y; 2 along it is y = −2; flipped, +Y, d −2.
        (
            "w0000003",
            [0, 1, 0],
            -2,
            [0, -2, 0],
            "-x",
            [-1, 0, 0],
            [0, 0, 1],
        ),
        (
            "w0000004",
            [0, -1, 0],
            2,
            [0, -2, 0],
            "+x",
            [1, 0, 0],
            [0, 0, 1],
        ),
        (
            "w0000005",
            [0, 0, 1],
            2,
            [0, 0, 2],
            "+x",
            [1, 0, 0],
            [0, 1, 0],
        ),
        (
            "w0000006",
            [0, 0, -1],
            -2,
            [0, 0, 2],
            "+x",
            [1, 0, 0],
            [0, -1, 0],
        ),
    ] {
        let answer = o.plane("current", plane);
        assert_eq!(
            answer["result"]["placed"],
            json!({"normal": n, "offset": d, "origin": origin, "default_x": token, "x": x, "y": y}),
            "{plane}: {answer}"
        );
    }
}

#[test]
fn the_token_a_sketch_added_without_x_takes_is_the_reads_default_at_f1s_ties() {
    // At 45° and its odd multiples n's two largest components tie but for the last bit of
    // libm's cos and sin, so F1's token is decided by rounding: whatever it is, the read's
    // `default_x` is the token `add_feature` writes for a sketch whose x is left out, and
    // the read's x is that token's axis projected onto the plane (x · n = 0, |x| = 1).
    let angles = ["45", "135", "-45", "-135", "30", "60"];
    let mut features: Vec<String> = Vec::new();
    for (k, angle) in angles.iter().enumerate() {
        features.push(angled(&format!("w000000{k}"), "xy", "x", angle));
        features.push(angled(&format!("w00000a{k}"), "xz", "z", angle));
    }
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let mut n = 0;
    for (k, _) in angles.iter().enumerate() {
        for plane in [format!("w000000{k}"), format!("w00000a{k}")] {
            let answer = o.plane("current", &plane);
            assert_eq!(answer["ok"], true, "{answer}");
            let placed = &answer["result"]["placed"];
            let token = placed["default_x"].as_str().unwrap().to_owned();
            let normal: Vec<f64> = serde_json::from_value(placed["normal"].clone()).unwrap();
            let x: Vec<f64> = serde_json::from_value(placed["x"].clone()).unwrap();
            let along: f64 = normal.iter().zip(&x).map(|(a, b)| a * b).sum();
            let length: f64 = x.iter().map(|c| c * c).sum::<f64>().sqrt();
            assert!(along.abs() <= 4.0 * f64::EPSILON, "{plane}: {answer}");
            assert!(
                (length - 1.0).abs() <= 4.0 * f64::EPSILON,
                "{plane}: {answer}"
            );
            let mut sketch: Value = serde_json::from_str(&rectangle(
                &format!("s00000{n:02}"),
                "xy",
                [1.0, 1.0],
                4.0,
                2.0,
            ))
            .unwrap();
            sketch["plane"] = json!({"feature": plane, "reversed": false});
            n += 1;
            let revision = o.revision();
            let added = o.call(
                "add_feature",
                &json!({"session": "s1", "revision": revision, "before": null, "feature": sketch}),
            );
            assert_eq!(added["ok"], true, "{plane}: {added}");
            let written =
                format!(r#""plane": {{"feature": "{plane}", "x": "{token}", "reversed": false}}"#);
            assert!(
                o.text().contains(&written),
                "{plane}: {written} not in the file"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// In the rounds.

#[test]
fn a_plane_on_a_plane_placed_in_the_same_look_reads_its_own_place() {
    // The box's Face6 forged the plane x = 7, +X. w0000001 2 from it: x = 9, placed in the
    // rounds. w0000002 3 from w0000001, naming no element, placed in the same look: x = 12,
    // +X, origin (12, 0, 0), +y, x +Y, y = X × Y = +Z. w0000003 the same reversed: −X, d −12,
    // −y, x −Y, y = (−X) × (−Y) = +Z.
    let features = [
        boxed("b0000001", 7.0),
        offset("w0000001", "b0000001.box.Face6", "2", false),
        offset("w0000002", "w0000001", "3", false),
        offset("w0000003", "w0000001", "3", true),
    ];
    let o = opened(
        forged_face(7.0, [1.0, 0.0, 0.0], [7.0, 0.5, 0.5]),
        &features,
    );
    for (plane, placed) in [
        (
            "w0000001",
            json!({"normal": [1, 0, 0], "offset": 9, "origin": [9, 0, 0], "default_x": "+y", "x": [0, 1, 0], "y": [0, 0, 1]}),
        ),
        (
            "w0000002",
            json!({"normal": [1, 0, 0], "offset": 12, "origin": [12, 0, 0], "default_x": "+y", "x": [0, 1, 0], "y": [0, 0, 1]}),
        ),
        (
            "w0000003",
            json!({"normal": [-1, 0, 0], "offset": -12, "origin": [12, 0, 0], "default_x": "-y", "x": [0, -1, 0], "y": [0, 0, 1]}),
        ),
    ] {
        for model in ["current", "published"] {
            let answer = o.plane(model, plane);
            assert_eq!(answer["ok"], true, "{answer}");
            assert_eq!(
                answer["result"]["placed"], placed,
                "{plane}, {model}: {answer}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// Models: published before the first rebuild, races, undo, reload.

#[test]
fn published_before_the_first_rebuild_publishes_answers_promptly_and_never_as_a_bug() {
    // The box's build held: nothing is published. A published read neither hangs nor calls
    // itself Silico's bug; once let go, it reads the plane on the box's face.
    let kernel = forged_face(2.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]);
    let hold = kernel.hold(|op| matches!(op, Op::MakePrimitive(_)));
    let features = [
        boxed("b0000001", 2.0),
        offset("w0000001", "b0000001.box.Face6", "4", false),
    ];
    let o = opened(kernel, &features);
    let calling = match o.sessions.call(
        "plane",
        r#"{"session": "s1", "model": "published", "plane": "w0000001"}"#,
    ) {
        Call::Running(calling) => calling,
        Call::Unknown => panic!("no command plane"),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(calling.wait_timeout(WAIT).map(|a| a.text).ok());
    });
    let early = rx.recv_timeout(Duration::from_secs(10));
    hold.release();
    let answered_held = early.is_ok();
    let early = match early {
        Ok(text) => text,
        Err(_) => rx.recv_timeout(WAIT).unwrap(),
    };
    let early: Value = serde_json::from_str(&early.expect("no answer")).unwrap();
    if early["ok"] == false {
        assert_ne!(early["errors"][0]["code"], "internal", "{early}");
    } else {
        assert_eq!(early["result"]["placed"]["offset"], 5, "{early}");
    }
    assert!(
        answered_held,
        "a published read before any model waited on the held rebuild: {early}"
    );
    let current = o.plane("current", "w0000001");
    assert_eq!(current["result"]["placed"]["offset"], 5, "{current}");
    let published = o.plane("published", "w0000001");
    assert_eq!(published["result"]["placed"]["offset"], 5, "{published}");
}

#[test]
fn reads_racing_edits_each_answer_their_own_models_offset() {
    // An editor sets w0000001's distance to k at revision k + 1; readers read the current
    // and the published model meanwhile. Each answer's offset is its model's distance: the
    // model's revision less 1, never another revision's.
    let features = [offset("w0000001", "xy", "0", false)];
    let o = Arc::new(opened(FakeKernel::new(2).unwrap(), &features));
    let done = Arc::new(AtomicBool::new(false));
    let readers: Vec<_> = ["current", "published"]
        .into_iter()
        .map(|model| {
            let o = Arc::clone(&o);
            let done = Arc::clone(&done);
            std::thread::spawn(move || {
                let mut read = 0;
                while !done.load(Ordering::SeqCst) || read < 5 {
                    let answer = o.plane(model, "w0000001");
                    // Published before the first rebuild has published: refused so, naming
                    // `model`, and read again.
                    if model == "published"
                        && answer["errors"][0]["message"] == "session s1 has published no model yet"
                    {
                        assert_eq!(answer["errors"][0]["parameter"], "model", "{answer}");
                        continue;
                    }
                    assert_eq!(answer["ok"], true, "{answer}");
                    let revision = answer["model"]["revision"].as_u64().unwrap();
                    assert_eq!(
                        answer["result"]["placed"]["offset"],
                        json!(revision - 1),
                        "{model}: {answer}"
                    );
                    read += 1;
                }
                read
            })
        })
        .collect();
    for k in 1..=30 {
        o.set("w0000001", "method.distance", json!(k));
    }
    done.store(true, Ordering::SeqCst);
    for reader in readers {
        assert!(reader.join().unwrap() >= 5);
    }
}

#[test]
fn a_read_after_an_undo_and_after_a_reload_is_the_documents_plane_then() {
    let features = [offset("w0000001", "xy", "2", false)];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    assert_eq!(o.call("begin", &json!({"session": "s1"}))["ok"], true);
    o.set("w0000001", "method.distance", json!(9));
    o.set("w0000001", "reversed", json!(true));
    // z = 9, flipped: −Z, d −9.
    let flipped = o.plane("current", "w0000001");
    assert_eq!(flipped["result"]["placed"]["normal"], json!([0, 0, -1]));
    assert_eq!(flipped["result"]["placed"]["offset"], -9);
    let revision = o.revision();
    let undone = o.call(
        "undo",
        &json!({"session": "s1", "revision": revision, "to": null}),
    );
    assert_eq!(undone["ok"], true, "{undone}");
    let back = o.plane("current", "w0000001");
    assert_eq!(
        back["result"]["placed"]["normal"],
        json!([0, 0, 1]),
        "{back}"
    );
    assert_eq!(back["result"]["placed"]["offset"], 9, "{back}");
    assert_eq!(o.call("rollback", &json!({"session": "s1"}))["ok"], true);
    let rolled = o.plane("current", "w0000001");
    assert_eq!(rolled["result"]["placed"]["offset"], 2, "{rolled}");
    // Another program writes the plane 4 from yz, flipped: −X, d −4; the read's own reread
    // reloads it.
    std::fs::write(
        o.path(),
        document(&[offset("w0000001", "yz", "4", true).as_str()]),
    )
    .unwrap();
    let reloaded = o.plane("current", "w0000001");
    assert_eq!(reloaded["session"]["reloaded"], true, "{reloaded}");
    assert_eq!(
        reloaded["result"]["placed"],
        json!({"normal": [-1, 0, 0], "offset": -4, "origin": [4, 0, 0], "default_x": "-y", "x": [0, -1, 0], "y": [0, 0, 1]}),
        "{reloaded}"
    );
    // Written as not a plane: the same ID a box now, refused naming no candidates.
    std::fs::write(o.path(), document(&[boxed("w0000001", 1.0).as_str()])).unwrap();
    let boxed_now = o.plane("current", "w0000001");
    let error = refusal(&boxed_now);
    assert_eq!(
        error["message"],
        "w0000001 is a box, not a construction plane"
    );
    assert_eq!(error["candidates"], json!([]));
}

// ---------------------------------------------------------------------------------------
// Odd arguments, by name.

#[test]
fn odd_arguments_by_name_are_each_refused_naming_their_field_and_briefly() {
    let features = [offset("w0000001", "xy", "2", false)];
    let o = opened(FakeKernel::new(2).unwrap(), &features);
    let huge = "w".repeat(1 << 20);
    for (arguments, field) in [
        (
            r#"{"session": "s1", "model": "current", "plane": null}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": 5}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": ""}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": " w0000001"}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": ["w0000001"]}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": {"id": "w0000001"}}"#.to_owned(),
            "plane",
        ),
        (
            format!(r#"{{"session": "s1", "model": "current", "plane": "{huge}"}}"#),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "Published", "plane": "w0000001"}"#.to_owned(),
            "model",
        ),
        (
            r#"{"session": "s1", "model": null, "plane": "w0000001"}"#.to_owned(),
            "model",
        ),
        (
            r#"{"session": "s1", "plane": "w0000001"}"#.to_owned(),
            "model",
        ),
        (
            r#"{"session": 1, "model": "current", "plane": "w0000001"}"#.to_owned(),
            "session",
        ),
        (
            r#"{"model": "current", "plane": "w0000001"}"#.to_owned(),
            "session",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": "w0000001", "pattern": "w0000001"}"#
                .to_owned(),
            "pattern",
        ),
    ] {
        let answer = o.raw("plane", &arguments);
        assert_eq!(answer["ok"], false, "{arguments:.200}: {answer:.400}");
        let fields: Vec<&Value> = answer["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| &e["parameter"])
            .collect();
        assert!(
            fields.contains(&&json!(field)),
            "{arguments:.200}: {answer:.400}"
        );
        assert!(
            answer.to_string().len() < 4096,
            "{arguments:.200}: {:.400}",
            answer.to_string()
        );
    }
    // An escaped ID is the same ID: read.
    let escaped = o.raw(
        "plane",
        r#"{"session": "s1", "model": "current", "plane": "\u00770000001"}"#,
    );
    assert_eq!(escaped["ok"], true, "{escaped}");
    assert_eq!(escaped["result"]["plane"], "w0000001", "{escaped}");
    // A session not open: refused, naming it.
    let closed = o.raw(
        "plane",
        r#"{"session": "s9", "model": "current", "plane": "w0000001"}"#,
    );
    assert_eq!(refusal(&closed)["parameter"], "session", "{closed}");
    // Not an object at all.
    for arguments in ["[]", "null", "\"plane\"", "{"] {
        let answer = o.raw("plane", arguments);
        assert_eq!(answer["ok"], false, "{arguments}: {answer}");
    }
}
