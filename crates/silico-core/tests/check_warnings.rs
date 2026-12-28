//! `check`'s warnings (docs/design/m4.1-command-api.md, *Warnings*, decision 17; the
//! maintainer's `fingerprint_missing`, 2026-10-26), through a session on the fake kernel and
//! the fake sketch solver, which solves a sketch where it's drawn unless told otherwise.
//! Expected values are by hand, or FreeCAD 1.1.3's (the oracle's, run headless on
//! 2026-10-26):
//! - `ends_not_joined` holds to FreeCAD's rule for joining a sketch's wires: two ends join
//!   when `gp_Pnt::Distance`, the square root of dx² + dy², each step a rounded double, is
//!   strictly less than 1e-7 mm (`BRepLib_MakeWire::Add`, `l < tolerance`, each vertex's
//!   tolerance `Precision::Confusion()`). So: 4e-8 apart joins; 2e-7 doesn't; 1e-7 along
//!   an axis doesn't (1e-7 squared and rooted is 1e-7 exactly, not less); the double below
//!   1e-7 does (9.999999999999998e-8); 3e-8 by 4e-8 is 5e-8 exactly, and joins; 6e-8 by 8e-8
//!   is 1e-7 exactly, and doesn't; ends at 10 and 10.0000001 along x join, their difference
//!   as doubles being 9.99999993922529e-8 (docs/ports/profile.md measured FreeCAD joining
//!   ends "1e-7 apart along an axis" for that reason). Points that join, and so on through
//!   each other, are one cluster, as FreeCAD's wire join chains them (`BRepLib_MakeWire`
//!   grows the tolerance of the vertex it joins an end to; FreeCAD's `SketchAnalysis` groups
//!   only the ends near the first of a run sorted by position, each axis apart, without
//!   chaining), and one warning, as `SketchAnalysis` reports a group, not pairs
//!   (c036128aa0): its points alone, in ID order (what isn't joined, FreeCAD's vertex pair;
//!   the curves ending at them aren't named), the first 100 named and all counted; its
//!   suggestion to lengthen first a curve with both its ends in the cluster, as the
//!   profile's refusal says, then to make the curves that end at the points named end at
//!   one of them.
//! - FreeCAD's own tests, ported: `TestSketchValidateCoincidents.testSingleMissingCoincidentCase`
//!   (a rectangle closing 3.552713678800501e-15 mm short: FreeCAD finds 1 missing
//!   coincidence), and `TestSketcherSolver.testThreeLinesWithCoincidences_1`/`_2` (three
//!   ends at one place made coincident: none missing). Silico adds the same three ends not
//!   made coincident, with FreeCAD 1.1.3's count for them, run headless: 2 missing, k − 1
//!   for a cluster of k, which Silico says as one warning naming the three.
//! - `constraints_redundant` names the constraints the solver calls redundant, where each
//!   holds on the solution (decision 5); one that doesn't is a problem, and so is a
//!   conflict. Those it calls partially redundant are a warning of their own, under their
//!   own code (`constraints_partially_redundant`, approved at M4's close), which doesn't
//!   advise removing them: FreeCAD 1.1.3 calls the midpoint of the port review's sketch
//!   partially redundant (`solve()` 0, `RedundantConstraints` [], `PartiallyRedundantConstraints`
//!   [1], fully constrained), and removing it frees the point along the line.
//! - `fingerprint_missing` is once a feature that built with no fingerprint stored, none
//!   after `format` writes it, none for a feature that failed, was blocked, or couldn't be
//!   measured, none for a sketch, which holds none, and none for a feature an open
//!   transaction's edits reached, whose commit writes it (decision 28); but once a feature
//!   carried from a commit that couldn't write its record has built, outside a transaction,
//!   where `format` writes it. A published check of a model older than the session's
//!   document says what the file stores: none for a feature whose fingerprint a save since
//!   stored (one that wrote a sketch's solve, so didn't publish), and still one for a
//!   feature the file stores none for.
//! - `tool_material_dropped` is once a union or an intersection that built whose tool's body
//!   is of a material its base's isn't (docs/design/quantities-and-materials.md, section 3.4),
//!   each body's worked out here by hand: its own, where it starts, or else the part's.
//! - The first 100 are listed and all counted; the order is by timeline, then code
//!   (`ends_not_joined`, `constraints_redundant`, `fingerprint_missing`,
//!   `constraints_partially_redundant`, ..., `tool_material_dropped`), then, for ends, by
//!   cluster, by its least point ID.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use silico_core::cache::Cache;
use silico_core::command::logs::{LogLevel, LogQuery};
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::command::{CheckAnswer, CheckModel, ModelChoice, Revision, SessionId, Sessions};
use silico_core::document::json::{self, Node};
use silico_core::fake::{FakeKernel, FakeSketches, Hold};
use silico_core::kernel::{Op, Primitive};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode, WarningCode};
use silico_protocol::Tag;
use tempfile::TempDir;

use crate::sessions::{answer, id};

/// s1's revision, read with no side effect: neither a disk comparison, whose change found
/// the session would reload itself (M5.0's A3), nor a rebuild started.
fn at(f: &Fixture) -> Revision {
    f.sessions
        .read_logs(
            &s1(),
            &LogQuery {
                level: LogLevel::Error,
                feature: None,
                after: None,
                limit: 1,
            },
        )
        .session
        .unwrap()
        .revision
}

/// The cause of `ends_not_joined` for two points, with the distance as it's written.
fn apart(distance: &str) -> String {
    format!("the points are {distance} mm apart, closer than FreeCAD's joining distance of 1e-7 mm")
}

/// The cause of `ends_not_joined` for more than two points, with the largest distance.
fn at_most(distance: &str) -> String {
    format!(
        "the points are at most {distance} mm apart, each closer than FreeCAD's joining \
         distance of 1e-7 mm to another of them"
    )
}

/// `names` as owned strings.
fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

struct Fixture {
    dir: TempDir,
    kernel: Arc<FakeKernel>,
    sketches: FakeSketches,
    sessions: Sessions<Arc<FakeKernel>>,
}

/// Sessions on the fake kernel and solver, with `text` open as s1.
fn opened(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sketches = FakeSketches::new();
    let solver = sketches.clone();
    let sessions = Sessions::with_stand_ins(
        Arc::clone(&kernel),
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    );
    let f = Fixture {
        dir,
        kernel,
        sketches,
        sessions,
    };
    std::fs::write(f.path(), text).unwrap();
    let opened = answer(f.sessions.open(f.path(), false));
    assert_eq!(opened.session.unwrap().id, s1());
    f
}

fn s1() -> SessionId {
    SessionId::parse("s1").unwrap()
}

impl Fixture {
    fn path(&self) -> PathBuf {
        self.dir.path().join("part.silico")
    }

    /// The check of the current revision.
    fn check(&self) -> CheckAnswer {
        let checked = answer(
            self.sessions
                .check(&s1(), CheckModel::Current { fresh: false }),
        );
        // No kernel fault (a document the gate refuses has no model to have one).
        assert_eq!(checked.model.and_then(|model| model.fault), None);
        checked.result.unwrap()
    }
}

/// A warning as [`said`] gives it: its code, feature, elements, and cause.
type Said = (WarningCode, String, Vec<String>, Option<String>);

/// Each warning listed: its code, feature, elements, and cause.
fn said(answer: &CheckAnswer) -> Vec<Said> {
    answer
        .warnings
        .listed()
        .iter()
        .map(|w| {
            (
                w.code(),
                w.feature().unwrap().to_owned(),
                w.elements().to_vec(),
                w.cause().map(str::to_owned),
            )
        })
        .collect()
}

/// A document of `features`.
fn document(features: &[String]) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 5, "features": [{}]}}"#,
        features.join(", ")
    )
}

fn point(id: &str, x: f64, y: f64) -> String {
    format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
}

fn line(id: &str, from: &str, to: &str, construction: bool) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": {construction}}}"#)
}

/// A sketch `id` on xy of these lists, each the JSON inside its brackets.
fn sketch(
    id: &str,
    points: &[String],
    lines: &[String],
    arcs: &[String],
    constraints: &str,
) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{}], "lines": [{}], "circles": [], "arcs": [{}], "constraints": [{constraints}]}}"#,
        points.join(", "),
        lines.join(", "),
        arcs.join(", ")
    )
}

/// A box `id`, 4 by 2 by 1, at x `x`, with no fingerprint.
fn block(id: &str, x: u32) -> String {
    format!(
        r#"{{"id": "{id}", "type": "box", "v": 1, "name": "Block", "position": [{x}, 0, 0], "length": 4, "width": 2, "height": 1}}"#
    )
}

/// Line na000001 from (−10, 0) to (0, 0), and line nb000001 from `at` to (10, 5): the second
/// line's start is the one near the first's end.
fn two_lines(at: (f64, f64)) -> String {
    sketch(
        "s0000001",
        &[
            point("pa000001", -10.0, 0.0),
            point("pa000002", 0.0, 0.0),
            point("pa000003", at.0, at.1),
            point("pa000004", 10.0, 5.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("nb000001", "pa000003", "pa000004", false),
        ],
        &[],
        "",
    )
}

#[test]
fn ends_closer_than_freecads_joining_distance_warn_and_others_dont() {
    let next_below = f64::from_bits(1e-7_f64.to_bits() - 1);
    assert_eq!(next_below.to_string(), "0.00000009999999999999998");
    for (at, warns) in [
        ((4e-8, 0.0), Some("4e-8")),
        ((2e-7, 0.0), None),
        ((1e-7, 0.0), None),
        ((next_below, 0.0), Some("9.999999999999998e-8")),
        ((3e-8, 4e-8), Some("5e-8")),
        ((6e-8, 8e-8), None),
        ((-4e-8, 0.0), Some("4e-8")),
        ((0.0, -1e-7), None),
        ((0.0, 0.0), Some("0")),
    ] {
        let f = opened(&document(&[two_lines(at)]));
        let checked = f.check();
        assert!(
            checked.problems.is_empty(),
            "{at:?}: {:?}",
            checked.problems
        );
        match warns {
            Some(distance) => {
                assert_eq!(
                    said(&checked),
                    [(
                        WarningCode::EndsNotJoined,
                        "s0000001".to_owned(),
                        strings(&["pa000002", "pa000003"]),
                        Some(apart(distance)),
                    )],
                    "{at:?}"
                );
                assert_eq!(checked.warnings.total(), 1);
                assert_eq!(checked.warnings.listed()[0].elements_total(), 2, "{at:?}");
                assert!(!checked.warnings.is_empty(), "{at:?}");
            }
            None => assert!(checked.warnings.is_empty(), "{at:?}: {:?}", said(&checked)),
        }
    }
}

#[test]
fn ends_a_tenth_of_a_micron_apart_along_an_axis_away_from_the_origin_join_as_freecad_joins_them() {
    // 10.0000001 − 10 is 9.99999993922529e-8 as doubles: under 1e-7, so FreeCAD joins them.
    assert_eq!(10.0000001_f64 - 10.0, 9.99999993922529e-8);
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 10.0, 0.0),
            point("pa000003", 10.0000001, 0.0),
            point("pa000004", 20.0, 5.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("nb000001", "pa000003", "pa000004", false),
        ],
        &[],
        "",
    )]);
    let checked = opened(&text).check();
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000002", "pa000003"]),
            Some(apart("9.99999993922529e-8")),
        )]
    );
}

#[test]
fn ends_not_joined_is_the_designs_example_word_for_word() {
    // The design's sketch s0000002: curves pb000003 and pb000007, ending at points pa000002
    // and pa000004, 4e-8 apart.
    let text = document(&[sketch(
        "s0000002",
        &[
            point("pa000001", -5.0, 0.0),
            point("pa000002", 0.0, 0.0),
            point("pa000004", 4e-8, 0.0),
            point("pa000005", 5.0, 5.0),
        ],
        &[
            line("pb000003", "pa000001", "pa000002", false),
            line("pb000007", "pa000004", "pa000005", false),
        ],
        &[],
        "",
    )]);
    let checked = opened(&text).check();
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    let written = write(&warning.to_wire(), Layout::Canonical).unwrap() + "\n";
    let example = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/contract/commands/examples/warning/ends-not-joined.json"),
    )
    .unwrap();
    assert_eq!(written, example);
    // And the check's whole result, warning and all, holds to check's snapshot.
    let schema: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/contract/commands/check.json"),
        )
        .unwrap(),
    )
    .unwrap();
    // A warning is described by a definition of its own, its codes warning-codes.txt's,
    // listed in the schema (an agent can't read the file), and its advice always null.
    assert_eq!(
        schema["result"]["properties"]["warnings"]["items"]["$ref"],
        "#/$defs/Warning"
    );
    let warning = &schema["result"]["$defs"]["Warning"];
    let listed: Vec<serde_json::Value> = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/contract/warning-codes.txt"),
    )
    .unwrap()
    .lines()
    .filter(|l| !l.starts_with('#') && !l.is_empty())
    .map(serde_json::Value::from)
    .collect();
    assert_eq!(
        warning["properties"]["code"]["enum"],
        serde_json::Value::Array(listed),
        "{warning}"
    );
    assert_eq!(warning["properties"]["advice"]["type"], "null", "{warning}");
    assert!(
        warning["properties"]["advice"].get("enum").is_none(),
        "{warning}"
    );
    let result = write(&checked.to_wire(), Layout::Canonical).unwrap();
    let value: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert!(
        jsonschema::validator_for(&schema["result"])
            .unwrap()
            .is_valid(&value),
        "{result}"
    );
    assert_eq!(value["warnings_total"], 1);
    assert_eq!(value["warnings"][0]["code"], "ends_not_joined");
}

#[test]
fn only_profile_curves_ends_that_arent_one_point_warn() {
    // A construction line's end 4e-8 from a profile line's doesn't warn; nor do two profile
    // lines that share their points.
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", -10.0, 0.0),
            point("pa000002", 0.0, 0.0),
            point("pa000003", 4e-8, 0.0),
            point("pa000004", 0.0, 10.0),
            point("pa000005", 5.0, 5.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000003", "pa000004", true),
            line("na000003", "pa000004", "pa000005", false),
            line("na000004", "pa000005", "pa000004", false),
        ],
        &[],
        "",
    )]);
    let checked = opened(&text).check();
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));

    // An arc's end near a line's: the arc about (5, 5) from (5, 0) counter-clockwise to
    // (10, 5), and a line from 4e-8 above (5, 0) out to (0, -5).
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 5.0, 5.0),
            point("pa000002", 5.0, 0.0),
            point("pa000003", 10.0, 5.0),
            point("pa000004", 5.0, 4e-8),
            point("pa000005", 0.0, -5.0),
        ],
        &[line("nb000001", "pa000004", "pa000005", false)],
        &[r#"{"id": "aa000001", "center": "pa000001", "start": "pa000002", "end": "pa000003", "construction": false}"#.to_owned()],
        "",
    )]);
    let checked = opened(&text).check();
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000002", "pa000004"]),
            Some(apart("4e-8")),
        )]
    );
}

/// Line na000001 from (0, 0) to (10, `rise`), held horizontal three times (k0000001,
/// k0000002, k0000003): tags 1, 2, and 3, in ID order.
fn held_three_times(rise: f64) -> String {
    let horizontal =
        |k: &str| format!(r#"{{"id": "{k}", "type": "horizontal", "line": "na000001"}}"#);
    sketch(
        "s0000001",
        &[point("pa000001", 0.0, 0.0), point("pa000002", 10.0, rise)],
        &[line("na000001", "pa000001", "pa000002", false)],
        &[],
        &[
            horizontal("k0000001"),
            horizontal("k0000002"),
            horizontal("k0000003"),
        ]
        .join(", "),
    )
}

#[test]
fn agreeing_redundant_constraints_warn_naming_each_and_disagreeing_or_conflicting_ones_are_problems()
 {
    // The solver calls the second and third horizontals redundant; the line is horizontal,
    // so each holds: one warning, naming both.
    let f = opened(&document(&[held_three_times(0.0)]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.redundant = vec![Tag(2), Tag(3)];
        Ok(solved)
    });
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(warning.code(), WarningCode::ConstraintsRedundant);
    assert_eq!(warning.code().as_str(), "constraints_redundant");
    assert_eq!(warning.feature(), Some("s0000001"));
    assert_eq!(warning.elements(), ["k0000002", "k0000003"]);
    assert_eq!(warning.elements_total(), 2);
    assert_eq!(
        warning.message(),
        "2 constraints of the sketch are redundant: they repeat what its other constraints \
         already fix, and agree with them"
    );
    assert_eq!(warning.parameter(), None);
    assert_eq!(
        warning.suggestion(),
        Some(
            "remove the constraints named, or make a dimension among them a reference \
             (`driving: false`), keeping the sketch as constrained as it is"
        )
    );

    // One alone is said in the singular.
    let f = opened(&document(&[held_three_times(0.0)]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.redundant = vec![Tag(3)];
        Ok(solved)
    });
    let checked = f.check();
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(warning.elements(), ["k0000003"]);
    assert_eq!(
        warning.message(),
        "a constraint of the sketch is redundant: it repeats what its other constraints \
         already fix, and agrees with them"
    );

    // Partially redundant is a warning of its own, after the redundant one, under its own
    // code, the list's fourth, with no advice to remove them: FreeCAD shows them apart, and
    // removing one frees what only it fixes, so an agent switching on the code isn't told
    // to remove them.
    let f = opened(&document(&[held_three_times(0.0)]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.redundant = vec![Tag(2)];
        solved.partially_redundant = vec![Tag(1), Tag(3)];
        Ok(solved)
    });
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [full, partly] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(full.elements(), ["k0000002"]);
    assert!(
        full.message()
            .starts_with("a constraint of the sketch is redundant")
    );
    assert_eq!(full.code(), WarningCode::ConstraintsRedundant);
    assert_eq!(partly.code(), WarningCode::ConstraintsPartiallyRedundant);
    assert_eq!(partly.code().as_str(), "constraints_partially_redundant");
    assert_eq!(partly.feature(), Some("s0000001"));
    assert_eq!(partly.elements(), ["k0000001", "k0000003"]);
    assert_eq!(partly.elements_total(), 2);
    assert_eq!(
        partly.message(),
        "2 constraints of the sketch are partly redundant: only part of what each fixes is \
         repeated by its other constraints, and that part agrees with them"
    );
    assert_eq!(
        partly.cause(),
        Some(
            "the solver solved the sketch without the equations of theirs that repeat others, \
             and each holds on the solution"
        )
    );
    assert_eq!(
        partly.suggestion(),
        Some(
            "review the constraints named: each also fixes what no other constraint does, so \
             removing one would loosen the sketch"
        )
    );
    assert_eq!(checked.warnings.total(), 2);

    // The line rising 1 in 10: the redundant horizontal is 1 mm off on the solution, so it
    // disagrees: a problem, over_constrained, and no warning.
    let f = opened(&document(&[held_three_times(1.0)]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.redundant = vec![Tag(3)];
        Ok(solved)
    });
    let checked = f.check();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(
        checked.problems.errors()[0].code(),
        ErrorCode::OverConstrained
    );
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));

    // A conflict: a problem, and no warning.
    let f = opened(&document(&[held_three_times(0.0)]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.conflicting = vec![Tag(1), Tag(2)];
        solved.dofs = -1;
        Ok(solved)
    });
    let checked = f.check();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(
        checked.problems.errors()[0].code(),
        ErrorCode::OverConstrained
    );
    assert_eq!(
        checked.problems.errors()[0].elements(),
        ["k0000001", "k0000002"]
    );
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
}

#[test]
fn a_feature_built_with_no_fingerprint_warns_once_until_format_stores_it() {
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(checked.warnings.total(), 1);
    assert_eq!(warning.code(), WarningCode::FingerprintMissing);
    assert_eq!(warning.code().as_str(), "fingerprint_missing");
    assert_eq!(
        warning.message(),
        "k7f2qx3m built, but its file stores no fingerprint, so a change in what it builds \
         isn't caught as drift"
    );
    assert_eq!(warning.feature(), Some("k7f2qx3m"));
    assert_eq!(warning.elements(), [] as [&str; 0]);
    assert_eq!(warning.parameter(), Some("fingerprint"));
    assert_eq!(warning.cause(), None);
    assert_eq!(
        warning.suggestion(),
        Some("format the document to store it")
    );
    // The published model says the same.
    let published = answer(f.sessions.check(&s1(), CheckModel::Published));
    assert_eq!(published.result.unwrap().warnings, checked.warnings);
    // Formatted, the fingerprint is in the file, and nothing warns.
    let formatted = answer(f.sessions.format(&s1(), None, true)).result.unwrap();
    assert_eq!(formatted.refingerprinted, [id("k7f2qx3m")]);
    assert!(
        std::fs::read_to_string(f.path())
            .unwrap()
            .contains("\"fingerprint\"")
    );
    let checked = f.check();
    assert!(checked.problems.is_empty() && checked.warnings.is_empty());
    let published = answer(f.sessions.check(&s1(), CheckModel::Published));
    assert!(published.result.unwrap().warnings.is_empty());
}

#[test]
fn a_fingerprint_stored_before_centres_were_warns_incomplete_not_drift_until_format_stores_it() {
    // Fable's decision of 2026-11-09. The box 4 by 2 by 1 at the origin, its fingerprint as
    // Silico wrote one before #389: every measure but its centre (by hand: volume 8, area
    // 2(8 + 4 + 2) = 28, box (0, 0, 0) to (4, 2, 1), 6 faces, 12 edges, 8 vertices). Its
    // rebuild's centre, (2, 1, 0.5), isn't drift on a centre the file never recorded: a
    // warning of its own code, until `format` writes the centre in (refingerprinted, no
    // drift accepted); then nothing warns.
    let fingerprinted = |fingerprint: &str| {
        let block = block("k7f2qx3m", 0);
        let open = &block[..block.len() - 1];
        document(&[format!(r#"{open}, "fingerprint": {fingerprint}}}"#)])
    };
    let f = opened(&fingerprinted(
        r#"{"volume": 8, "area": 28, "bbox": [0, 0, 0, 4, 2, 1], "faces": 6, "edges": 12, "vertices": 8}"#,
    ));
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(checked.warnings.total(), 1);
    assert_eq!(warning.code(), WarningCode::FingerprintIncomplete);
    assert_eq!(warning.code().as_str(), "fingerprint_incomplete");
    assert_eq!(
        warning.message(),
        "k7f2qx3m built, but its stored fingerprint doesn't record its center, so a change \
         there isn't caught as drift"
    );
    assert_eq!(warning.feature(), Some("k7f2qx3m"));
    assert_eq!(warning.elements(), [] as [&str; 0]);
    assert_eq!(warning.parameter(), Some("fingerprint.center"));
    assert_eq!(warning.cause(), None);
    assert_eq!(
        warning.suggestion(),
        Some("format the document to store it")
    );
    let formatted = answer(f.sessions.format(&s1(), None, true)).result.unwrap();
    assert_eq!(formatted.refingerprinted, [id("k7f2qx3m")]);
    assert!(formatted.accepted.is_empty(), "{:?}", formatted.accepted);
    assert!(
        std::fs::read_to_string(f.path())
            .unwrap()
            .contains(r#""center": [2, 1, 0.5]"#)
    );
    let checked = f.check();
    assert!(checked.problems.is_empty() && checked.warnings.is_empty());

    // Its other measures are compared still: a volume stored as 7.5 drifts, alone, the centre
    // unnamed; and it warns of the centre beside the drift.
    let f = opened(&fingerprinted(
        r#"{"volume": 7.5, "area": 28, "bbox": [0, 0, 0, 4, 2, 1], "faces": 6, "edges": 12, "vertices": 8}"#,
    ));
    let checked = f.check();
    let [drift] = checked.problems.errors() else {
        panic!("{:?}", checked.problems);
    };
    assert_eq!(
        drift.message(),
        "feature k7f2qx3m rebuilt to other measures than its fingerprint: volume 7.5 → 8"
    );
    assert_eq!(
        checked
            .warnings
            .listed()
            .iter()
            .map(|warning| warning.code())
            .collect::<Vec<_>>(),
        [WarningCode::FingerprintIncomplete]
    );

    // Once recorded, the centre is compared as any measure: stored mirrored, it drifts.
    let f = opened(&fingerprinted(
        r#"{"volume": 8, "area": 28, "center": [-2, 1, 0.5], "bbox": [0, 0, 0, 4, 2, 1], "faces": 6, "edges": 12, "vertices": 8}"#,
    ));
    let checked = f.check();
    let [drift] = checked.problems.errors() else {
        panic!("{:?}", checked.problems);
    };
    assert_eq!(
        drift.message(),
        "feature k7f2qx3m rebuilt to other measures than its fingerprint: center [-2, 1, 0.5] → \
         [2, 1, 0.5]"
    );
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
}

/// Box `id` 4 by 2 by 1 at (`x`, 0, 0), its fingerprint as Silico wrote one before #389:
/// every measure but its centre, by hand (volume 8, area 2(8 + 4 + 2) = 28, its box from
/// (x, 0, 0) to (x + 4, 2, 1), 6 faces, 12 edges, 8 vertices).
fn before_centres(id: &str, x: u32) -> String {
    let block = block(id, x);
    let open = &block[..block.len() - 1];
    let end = x + 4;
    format!(
        r#"{open}, "fingerprint": {{"volume": 8, "area": 28, "bbox": [{x}, 0, 0, {end}, 2, 1], "faces": 6, "edges": 12, "vertices": 8}}}}"#
    )
}

/// The `fingerprint_incomplete` warning of `id`, as [`said`] gives it.
fn incomplete(id: &str) -> Said {
    (
        WarningCode::FingerprintIncomplete,
        id.to_owned(),
        vec![],
        None,
    )
}

#[test]
fn fingerprint_incomplete_on_the_wire_names_its_field() {
    let checked = opened(&document(&[before_centres("k7f2qx3m", 0)])).check();
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(
        write(&warning.to_wire(), Layout::Canonical).unwrap(),
        "{\"code\": \"fingerprint_incomplete\", \"message\": \"k7f2qx3m built, but its stored \
         fingerprint doesn't record its center, so a change there isn't caught as drift\", \
         \"feature\": \"k7f2qx3m\", \"elements\": [], \"elements_total\": 0, \"parameter\": \
         \"fingerprint.center\", \"cause\": null, \"suggestion\": \"format the document to \
         store it\", \"candidates\": [], \"ranking\": [], \"advice\": null}"
    );
}

#[test]
fn a_fingerprint_recording_an_empty_solid_where_one_builds_drifts_and_isnt_incomplete() {
    // A centre and box left out together record a solid with nothing in it (#389), not a
    // fingerprint written before centres were: the 4 by 2 by 1 box drifts on every measure
    // the record holds, its centre and box among them, and nothing warns.
    let block = block("k7f2qx3m", 0);
    let open = &block[..block.len() - 1];
    let f = opened(&document(&[format!(
        r#"{open}, "fingerprint": {{"volume": 0, "area": 0, "faces": 0, "edges": 0, "vertices": 0}}}}"#
    )]));
    let checked = f.check();
    let [drift] = checked.problems.errors() else {
        panic!("{:?}", checked.problems);
    };
    assert_eq!(drift.code(), ErrorCode::Drift);
    assert_eq!(
        drift.message(),
        "feature k7f2qx3m rebuilt to other measures than its fingerprint: volume 0 → 8, area 0 \
         → 28, center none → [2, 1, 0.5], bbox none → [0, 0, 0, 4, 2, 1], faces 0 → 6, edges 0 \
         → 12, vertices 0 → 8"
    );
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
}

#[test]
fn a_commit_writes_the_centre_of_a_feature_its_edits_reached_and_leaves_one_they_didnt_incomplete()
{
    // Two boxes saved before #389, k7f2qx3m at x 0 and m0000002 at x 10. In a transaction,
    // m0000002's length becomes 5: its commit writes its fingerprint (decision 28), so it
    // isn't warned of there; k7f2qx3m, which no edit reached, keeps its record without a
    // centre and warns, before the commit and after it. The commit writes m0000002's centre,
    // by hand (10 + 5 / 2, 2 / 2, 1 / 2) = (12.5, 1, 0.5).
    let f = opened(&document(&[
        before_centres("k7f2qx3m", 0),
        before_centres("m0000002", 10),
    ]));
    assert_eq!(
        said(&f.check()),
        [incomplete("k7f2qx3m"), incomplete("m0000002")]
    );
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let five: Node = silico_core::document::json::read(b"5").unwrap();
    answer(
        f.sessions
            .set_field(&s1(), revision, id("m0000002"), "length".to_owned(), five),
    )
    .result
    .unwrap();
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(said(&checked), [incomplete("k7f2qx3m")]);
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert_eq!(committed.refingerprinted, [id("m0000002")]);
    let file = std::fs::read_to_string(f.path()).unwrap();
    assert!(file.contains(r#""center": [12.5, 1, 0.5]"#), "{file}");
    // k7f2qx3m's record is as it was: its box, and no centre.
    assert_eq!(file.matches(r#""center""#).count(), 1, "{file}");
    assert!(file.contains(r#""bbox": [0, 0, 0, 4, 2, 1]"#), "{file}");
    assert_eq!(said(&f.check()), [incomplete("k7f2qx3m")]);
}

#[test]
fn a_failed_or_blocked_feature_and_a_sketch_never_warn_of_a_fingerprint() {
    // The kernel refuses the box 3 long: it fails, the fuse using it is blocked, and the
    // sketch holds no fingerprint: none of them warns.
    let fuse = r#"{"id": "f0000003", "type": "fuse", "v": 1, "name": "Both", "base": "k7f2qx3m", "tool": "m0000002"}"#;
    let f = opened(&document(&[
        block("k7f2qx3m", 0).replace(r#""length": 4"#, r#""length": 3"#),
        block("m0000002", 10),
        fuse.to_owned(),
        sketch("s0000004", &[], &[], &[], ""),
    ]));
    f.kernel.refuse(|op| match op {
        Op::MakePrimitive(Primitive::Box { dx, .. }) if *dx == 3.0 => {
            Some(Error::new(ErrorCode::KernelFailed, "refused"))
        }
        _ => None,
    });
    let checked = f.check();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(checked.problems.errors()[0].feature(), Some("k7f2qx3m"));
    // The other box built, with no fingerprint: it alone warns.
    assert_eq!(
        said(&checked),
        [(
            WarningCode::FingerprintMissing,
            "m0000002".to_owned(),
            vec![],
            None
        )]
    );
}

#[test]
fn warnings_past_the_hundredth_are_counted_not_listed() {
    // 101 boxes without fingerprints: the first hundred listed, in timeline order, all 101
    // counted.
    let ids: Vec<String> = (0..101).map(|i| format!("b{i:07}")).collect();
    let boxes: Vec<String> = ids
        .iter()
        .zip(0..)
        .map(|(id, i)| block(id, i * 10))
        .collect();
    let checked = opened(&document(&boxes)).check();
    assert_eq!(checked.warnings.total(), 101);
    let listed: Vec<&str> = checked
        .warnings
        .listed()
        .iter()
        .map(|w| w.feature().unwrap())
        .collect();
    assert_eq!(listed, ids[..100]);
}

#[test]
fn clusters_past_the_hundredth_are_counted_and_the_hundred_listed_are_the_first_by_point_id() {
    // 105 clusters of two points 4e-8 apart, cluster i at x = 2000 − 10i: their x falls as
    // their IDs rise, so the sweep, which goes by x, meets them last first. Listed: the
    // clusters of the least IDs, 0 to 99, in that order; all 105 counted. The points are
    // written in reverse, so the file's order isn't the IDs' either.
    let mut points = Vec::new();
    let mut lines = Vec::new();
    for i in (0..105).rev() {
        let x = 2000.0 - 10.0 * i as f64;
        points.push(point(&format!("pa{i:06}"), x, 0.0));
        points.push(point(&format!("pb{i:06}"), x + 4e-8, 0.0));
        points.push(point(&format!("py{i:06}"), x, -5.0));
        points.push(point(&format!("pz{i:06}"), x, 5.0));
        lines.push(line(
            &format!("na{i:06}"),
            &format!("pa{i:06}"),
            &format!("pz{i:06}"),
            false,
        ));
        lines.push(line(
            &format!("nb{i:06}"),
            &format!("pb{i:06}"),
            &format!("py{i:06}"),
            false,
        ));
    }
    let checked = opened(&document(&[sketch("s0000001", &points, &lines, &[], "")])).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(checked.warnings.total(), 105);
    let listed: Vec<Vec<String>> = checked
        .warnings
        .listed()
        .iter()
        .map(|w| w.elements().to_vec())
        .collect();
    let expected: Vec<Vec<String>> = (0..100)
        .map(|i| vec![format!("pa{i:06}"), format!("pb{i:06}")])
        .collect();
    assert_eq!(listed, expected);
}

#[test]
fn a_clusters_elements_are_its_points_alone_in_id_order() {
    // Points pa000001 and pa000002, 4e-8 apart: the lesser point ends the curve of the
    // greater ID (nz000009), the greater the lesser (na000001), and a third curve
    // (nm000005) runs between them both's far ends, no part of it. Named: the points in ID
    // order, which are what isn't joined, and none of the curves ending at them (the
    // suggestion says them as the curves that end at the points named): 2 in all.
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 4e-8, 0.0),
            point("pz000001", 0.0, 10.0),
            point("pz000002", 10.0, 0.0),
        ],
        &[
            line("nz000009", "pz000001", "pa000001", false),
            line("na000001", "pa000002", "pz000002", false),
            line("nm000005", "pz000001", "pz000002", false),
        ],
        &[],
        "",
    )]);
    let checked = opened(&text).check();
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000001", "pa000002"]),
            Some(apart("4e-8")),
        )]
    );
    let warning = &checked.warnings.listed()[0];
    assert_eq!(warning.elements_total(), 2);
    assert_eq!(
        warning.message(),
        "2 points that end curves are at one place but aren't one point, so the profile is \
         open there"
    );
    assert_eq!(
        warning.suggestion(),
        Some("share one point: make the curves that end at the points named end at one of them")
    );
}

#[test]
fn ends_joined_through_each_other_are_one_cluster_its_cause_their_farthest() {
    // pa000001 at 0, pa000002 at 6e-8, pa000003 at 1.2e-7 along x: 1 joins 2 and 2 joins 3,
    // though 1 and 3 are 1.2e-7 apart: one cluster of three, as FreeCAD's wire join chains
    // them (FreeCAD 1.1.3, run headless on these ends: one vertex at 6e-8 with a tolerance
    // grown to 1.6e-7, 6 vertices, not 7; its `SketchAnalysis` doesn't chain, and at 1e-7
    // groups 0 and 6e-8 alone), its cause their largest distance, 1.2e-7 as doubles'
    // differences: 1.2e-7 − 0 is 1.2e-7 exactly. A fourth point, pa000004, 2e-7 past
    // pa000003 (3.2e-7), joins none, as FreeCAD keeps it apart.
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 6e-8, 0.0),
            point("pa000003", 1.2e-7, 0.0),
            point("pa000004", 3.2e-7, 0.0),
            point("pz000001", -5.0, 5.0),
            point("pz000002", 0.0, 5.0),
            point("pz000003", 5.0, 5.0),
            point("pz000004", 5.0, -5.0),
        ],
        &[
            line("na000001", "pa000001", "pz000001", false),
            line("na000002", "pa000002", "pz000002", false),
            line("na000003", "pa000003", "pz000003", false),
            line("na000004", "pa000004", "pz000004", false),
        ],
        &[],
        "",
    )]);
    let checked = opened(&text).check();
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000001", "pa000002", "pa000003"]),
            Some(at_most("1.2e-7")),
        )]
    );
    assert_eq!(checked.warnings.listed()[0].elements_total(), 3);
    assert_eq!(
        checked.warnings.listed()[0].message(),
        "3 points that end curves are at one place but aren't one point, so the profile is \
         open there"
    );
}

#[test]
fn a_curve_with_both_ends_in_a_cluster_is_named_in_the_suggestion_to_lengthen_it_first() {
    // Line na000001 from pa000001 at 0 to pa000002 at 1.5e-7 along x (longer than 1e-7, so
    // the gate takes it); line na000002 from pa000003 at 7.5e-8, 7.5e-8 from each (1.5e-7
    // halved, exactly, so both differences are 7.5e-8 exactly), to pz000001. One cluster of
    // the three, its cause 1.5e-7 (1.5e-7 − 0): its 3 points named, not the curves.
    // Sharing one point would shrink na000001 to nothing, so the suggestion is first the
    // profile's for those ends, "lengthen line na000001", then to share one point.
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 1.5e-7, 0.0),
            point("pa000003", 7.5e-8, 0.0),
            point("pz000001", 0.0, 10.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000003", "pz000001", false),
        ],
        &[],
        "",
    )]);
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000001", "pa000002", "pa000003"]),
            Some(at_most("1.5e-7")),
        )]
    );
    let warning = &checked.warnings.listed()[0];
    assert_eq!(warning.elements_total(), 3);
    assert_eq!(
        warning.suggestion(),
        Some(
            "lengthen line na000001; then share one point: make the curves that end at the \
             points named end at one of them"
        )
    );
}

#[test]
fn every_curve_with_both_ends_in_a_cluster_is_to_be_lengthened_in_id_order() {
    // Two short lines across one cluster, their IDs against their points' order: nz000002
    // from pa000001 at 0 to pa000003 at 1.5e-7, na000009 from pa000002 at 7.5e-8 to
    // pa000004 at 2.25e-7 (each 1.5e-7 long; pa000002 and pa000003, 7.5e-8 apart, chain
    // them), and an arc nm000005 from pa000004 round to pz000001, whose end, not both, is in
    // the cluster. Named lengthened: both lines, by ID, with their nouns.
    let arc = r#"{"id": "nm000005", "center": "pz000002", "start": "pa000004", "end": "pz000001", "construction": false}"#;
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 7.5e-8, 0.0),
            point("pa000003", 1.5e-7, 0.0),
            point("pa000004", 2.25e-7, 0.0),
            point("pz000001", 10.000000225, 10.0),
            point("pz000002", 10.000000225, 0.0),
        ],
        &[
            line("nz000002", "pa000001", "pa000003", false),
            line("na000009", "pa000002", "pa000004", false),
        ],
        &[arc.to_owned()],
        "",
    )]);
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(
        warning.elements(),
        strings(&["pa000001", "pa000002", "pa000003", "pa000004"])
    );
    assert_eq!(warning.elements_total(), 4);
    assert_eq!(
        warning.suggestion(),
        Some(
            "lengthen line na000009 and line nz000002; then share one point: make the curves \
             that end at the points named end at one of them"
        )
    );
}

#[test]
fn a_near_full_arc_with_both_ends_in_a_cluster_is_given_the_gates_advice_for_an_arc() {
    // Arc na000001 of radius 10 about pz000002 (0, 0), counter-clockwise from pa000002
    // (10, 1.5e-7) round to pa000001 (10, 0): a near-full arc whose ends are 1.5e-7 apart
    // (the gate refuses only 1e-7 or less). Line na000002 from pa000003 (10, 7.5e-8), 7.5e-8
    // from each end, to pz000001 (20, 10). One cluster of the three; the arc has both its
    // ends in it, so sharing one point would close it into a circle, and lengthening it
    // would make it overlap itself (the port review, #189): the advice is the sketch gate's
    // for an arc whose ends are one place, "draw a circle instead, or open the arc"
    // (sketch_gate.rs), naming the arc, then to share one point.
    let arc = r#"{"id": "na000001", "center": "pz000002", "start": "pa000002", "end": "pa000001", "construction": false}"#;
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 10.0, 0.0),
            point("pa000002", 10.0, 1.5e-7),
            point("pa000003", 10.0, 7.5e-8),
            point("pz000001", 20.0, 10.0),
            point("pz000002", 0.0, 0.0),
        ],
        &[line("na000002", "pa000003", "pz000001", false)],
        &[arc.to_owned()],
        "",
    )]);
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000001", "pa000002", "pa000003"]),
            Some(at_most("1.5e-7")),
        )]
    );
    assert_eq!(
        checked.warnings.listed()[0].suggestion(),
        Some(
            "for arc na000001, draw a circle instead, or open the arc; then share one point: \
             make the curves that end at the points named end at one of them"
        )
    );
}

#[test]
fn a_tiny_arc_short_of_a_half_turn_with_both_ends_in_a_cluster_is_to_be_lengthened() {
    // Arc na000001 about pz000002 (0, 0), counter-clockwise from pa000001 (7.5e-8, 1e-6)
    // to pa000002 (−7.5e-8, 1e-6): a radius of about 1e-6 and a sweep of 2·atan(0.075),
    // about 8.6°, its ends 1.5e-7 apart (doubling 7.5e-8 is exact). Line na000002 from
    // pa000003 (0, 1e-6), 7.5e-8 from each end, to pz000001 (5, −5). One cluster of the
    // three, both the arc's ends in it; the arc is short of a half turn (the cross product
    // of its ends from its centre, 7.5e-8 · 1e-6 + 1e-6 · 7.5e-8, is positive), so
    // lengthening it moves its ends apart: "lengthen arc na000001", as for a line, not the
    // gate's advice for an arc whose ends are one place (the port review, #189).
    //
    // By hand: the radius r is √(7.5e-8² + 1e-6²) = 1e-6 · √1.005625 ≈ 1.0028e-6, the half
    // sweep θ/2 is atan(7.5e-8 / 1e-6) = atan(0.075) ≈ 4.29°, so θ ≈ 8.58°, far short of
    // 180°: the start at atan2(1e-6, 7.5e-8) ≈ 85.71°, the end at ≈ 94.29°, counter-clockwise.
    // The chord, 2r · sin(θ/2) = 2r · (7.5e-8 / r) = 1.5e-7, is more than 1e-7, so the gate
    // builds the arc and its ends don't join each other; each is 7.5e-8 from pa000003,
    // less than 1e-7, so they join through it, a cluster of 3 points, the 3 named.
    let arc = r#"{"id": "na000001", "center": "pz000002", "start": "pa000001", "end": "pa000002", "construction": false}"#;
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 7.5e-8, 1e-6),
            point("pa000002", -7.5e-8, 1e-6),
            point("pa000003", 0.0, 1e-6),
            point("pz000001", 5.0, -5.0),
            point("pz000002", 0.0, 0.0),
        ],
        &[line("na000002", "pa000003", "pz000001", false)],
        &[arc.to_owned()],
        "",
    )]);
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000001", "pa000002", "pa000003"]),
            Some(at_most("1.5e-7")),
        )]
    );
    assert_eq!(
        checked.warnings.listed()[0].suggestion(),
        Some(
            "lengthen arc na000001; then share one point: make the curves that end at the \
             points named end at one of them"
        )
    );
    // The whole warning, as the wire writes it, in the shape docs/design/m4.1-command-api.md
    // gives `ends_not_joined` (*Warnings*): its message counting the cluster's 3 points.
    assert_eq!(
        write(&checked.warnings.listed()[0].to_wire(), Layout::Canonical).unwrap(),
        "{\"code\": \"ends_not_joined\", \"message\": \"3 points that end curves are at one \
         place but aren't one point, so the profile is open there\", \"feature\": \"s0000001\", \
         \"elements\": [\"pa000001\", \"pa000002\", \"pa000003\"], \"elements_total\": 3, \
         \"parameter\": null, \"cause\": \"the points are at most 1.5e-7 mm apart, each closer \
         than FreeCAD's joining distance of 1e-7 mm to another of them\", \"suggestion\": \
         \"lengthen arc na000001; then share one point: make the curves that end at the points \
         named end at one of them\", \"candidates\": [], \"ranking\": [], \"advice\": null}"
    );
}

#[test]
fn a_cluster_with_a_line_and_an_arc_both_collapsing_gives_each_its_advice_lines_first() {
    // The arc above, its ends pa000001 (10, 0) and pa000002 (10, 1.5e-7), now na000009; line
    // na000001 from pa000003 (10, 7.5e-8) to pa000004 (10.00000015, 7.5e-8), 1.5e-7 long,
    // both its ends in the cluster (pa000004 is 7.5e-8 from pa000005); line na000002 from
    // pa000005 (10.000000075, 7.5e-8), 7.5e-8 from each of na000001's ends, to pz000001.
    // Sharing one point would collapse both the arc and na000001: na000001 is to be
    // lengthened, then the arc is given the gate's advice, and then, those done, the ends
    // are to share one point.
    let arc = r#"{"id": "na000009", "center": "pz000002", "start": "pa000002", "end": "pa000001", "construction": false}"#;
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", 10.0, 0.0),
            point("pa000002", 10.0, 1.5e-7),
            point("pa000003", 10.0, 7.5e-8),
            point("pa000004", 10.00000015, 7.5e-8),
            point("pa000005", 10.000000075, 7.5e-8),
            point("pz000001", 20.0, 10.0),
            point("pz000002", 0.0, 0.0),
        ],
        &[
            line("na000001", "pa000003", "pa000004", false),
            line("na000002", "pa000005", "pz000001", false),
        ],
        &[arc.to_owned()],
        "",
    )]);
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(
        warning.elements(),
        strings(&["pa000001", "pa000002", "pa000003", "pa000004", "pa000005"])
    );
    assert_eq!(warning.elements_total(), 5);
    assert_eq!(
        warning.suggestion(),
        Some(
            "lengthen line na000001; for arc na000009, draw a circle instead, or open the arc; \
             then share one point: make the curves that end at the points named end at one of \
             them"
        )
    );
}

/// FreeCAD's `CreateThreeLinesWithCommonPoint` (TestSketcherSolver.py): three lines, the
/// first two ending and the third starting at (−55.600571, −9.387639); `shared`, at one
/// point, pa000002; otherwise each at its own point there, pa000002, pa000004, pa000005.
fn three_lines(shared: bool) -> String {
    let (b, c) = if shared {
        ("pa000002", "pa000002")
    } else {
        ("pa000004", "pa000005")
    };
    let mut points = vec![
        point("pa000001", -55.965607, -9.864289),
        point("pa000002", -55.600571, -9.387639),
        point("pa000003", -55.735817, -9.067246),
        point("pa000006", -55.058266, -9.677831),
    ];
    if !shared {
        points.push(point("pa000004", -55.600571, -9.387639));
        points.push(point("pa000005", -55.600571, -9.387639));
    }
    document(&[sketch(
        "s0000001",
        &points,
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000003", b, false),
            line("na000003", c, "pa000006", false),
        ],
        &[],
        "",
    )])
}

#[test]
fn freecads_three_lines_with_coincidences_warn_of_nothing_and_without_them_once() {
    // testThreeLinesWithCoincidences_1 and _2: the three ends made coincident, FreeCAD finds
    // no missing coincidence (detectMissingPointOnPointConstraints 0); here, one point the
    // three curves share: no warning.
    let checked = opened(&three_lines(true)).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
    // Silico's own case, not FreeCAD's tests': the same ends without the coincidences, for
    // which FreeCAD 1.1.3, run headless, finds 2 missing (k − 1 for k = 3); here the three
    // points at one place are one cluster: one warning naming them, and not the curves.
    let checked = opened(&three_lines(false)).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000002", "pa000004", "pa000005"]),
            Some(at_most("0")),
        )]
    );
    assert_eq!(checked.warnings.listed()[0].elements_total(), 3);
}

/// testSingleMissingCoincidentCase's rectangle, closing one ulp short where it started.
fn rectangle_short_of_closing() -> String {
    let horizontal =
        |k: &str, l: &str| format!(r#"{{"id": "{k}", "type": "horizontal", "line": "{l}"}}"#);
    let vertical =
        |k: &str, l: &str| format!(r#"{{"id": "{k}", "type": "vertical", "line": "{l}"}}"#);
    document(&[sketch(
        "s0000001",
        &[
            point("pa000001", -47.680691, 18.824165000000004),
            point("pa000002", -47.680691, -27.346279),
            point("pa000003", 51.132679, -27.346279),
            point("pa000004", 51.132679, 18.824165),
            point("pa000005", -47.680691, 18.824165),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000002", "pa000003", false),
            line("na000003", "pa000003", "pa000004", false),
            line("na000004", "pa000004", "pa000005", false),
        ],
        &[],
        &[
            vertical("k0000001", "na000001"),
            vertical("k0000002", "na000003"),
            horizontal("k0000003", "na000002"),
            horizontal("k0000004", "na000004"),
        ]
        .join(", "),
    )])
}

#[test]
fn freecads_single_missing_coincidence_is_one_warning() {
    // TestSketchValidateCoincidents.testSingleMissingCoincidentCase: a rectangle drawn from
    // (−47.680691, 18.824165000000004) down, across, and up to (51.132679, 18.824165), then
    // back along y = 18.824165 to (−47.680691, 18.824165), one ulp of 2^-48 short of where
    // it started (FreeCAD's coincidence of the third line's end and the fourth's start is a
    // point they share here, pa000004). FreeCAD 1.1.3 finds 1 missing coincidence, the
    // points 3.552713678800501e-15 apart.
    // 2^-48, a double's spacing between 16 and 32.
    let ulp = 1.0 / 281_474_976_710_656.0_f64;
    assert_eq!(18.824165000000004_f64 - 18.824165, ulp);
    assert_eq!(ulp, 3.552713678800501e-15);
    let text = rectangle_short_of_closing();
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000001", "pa000005"]),
            Some(apart("3.552713678800501e-15")),
        )]
    );
}

/// `text`'s sketch with `points` merged by the sketch edit (`sketch_edit::merge`), as a save
/// writes it.
fn merged(text: &str, points: &[&str]) -> String {
    use silico_core::document::{ElementId, Operation, read, sketch_edit};
    let mut document = read(text.as_bytes()).unwrap();
    let Operation::Sketch(sketch) = &document.features[0].operation else {
        panic!("{:?}", document.features[0].operation)
    };
    let points: Vec<ElementId> = points.iter().map(|p| ElementId::new(p).unwrap()).collect();
    let edited = sketch_edit::merge(sketch, &points).unwrap();
    document.features[0].operation = Operation::Sketch(edited.sketch);
    silico_core::document::write(&document).unwrap()
}

#[test]
fn merging_each_cluster_freecad_finds_leaves_no_warning() {
    // docs/ports/sketch-edit.md §9: the clusters of FreeCAD's cases above, merged, warn of
    // nothing. The three ends, merged, are the sketch with the coincidences, word for word.
    let three = merged(&three_lines(false), &["pa000002", "pa000004", "pa000005"]);
    let shared = silico_core::document::write(
        &silico_core::document::read(three_lines(true).as_bytes()).unwrap(),
    )
    .unwrap();
    assert_eq!(three, shared);
    let checked = opened(&three).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
    let rectangle = merged(&rectangle_short_of_closing(), &["pa000001", "pa000005"]);
    let checked = opened(&rectangle).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
}

#[test]
fn ends_held_by_other_constraints_warn_and_merged_dont() {
    // docs/ports/sketch-edit.md §9 (c036128aa0): ends 4e-8 apart carrying a
    // horizontal_points to another point, an on to another line (nd000001, up x = 0), and a
    // lock from the origin still warn (FreeCAD 1.1.3 counts them missing), and merged, keep
    // every constraint and warn of nothing.
    let text = document(&[sketch(
        "s0000001",
        &[
            point("pa000001", -10.0, 0.0),
            point("pa000002", 0.0, 0.0),
            point("pa000003", 0.0, 4e-8),
            point("pa000004", 10.0, 5.0),
            point("pa000005", 0.0, 10.0),
            point("pa000006", 0.0, -10.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("nb000001", "pa000003", "pa000004", false),
            line("nd000001", "pa000005", "pa000006", false),
        ],
        &[],
        r#"{"id": "k0000001", "type": "horizontal_points", "a": "pa000003", "b": "pa000001"}, {"id": "k0000002", "type": "distance_x", "a": "origin", "b": "pa000002", "value": 0, "driving": true}, {"id": "k0000003", "type": "distance_y", "a": "origin", "b": "pa000002", "value": 0, "driving": true}, {"id": "k0000004", "type": "on", "point": "pa000003", "curve": "nd000001"}"#,
    )]);
    let checked = opened(&text).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [(
            WarningCode::EndsNotJoined,
            "s0000001".to_owned(),
            strings(&["pa000002", "pa000003"]),
            Some(apart("4e-8")),
        )]
    );
    let merged = merged(&text, &["pa000002", "pa000003"]);
    assert_eq!(merged.matches(r#""id": "k000000"#).count(), 4, "{merged}");
    let checked = opened(&merged).check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
}

#[test]
fn warnings_are_in_timeline_order_then_by_code_then_by_cluster() {
    // Sketch s0000001: two clusters of two points (a: pa000001 near pa000004, b: pa000002
    // near pa000003; by their least IDs, b (2) comes after a (1)), drawn with b's at the
    // lesser x, and two horizontals of one line, the solver calling the second redundant
    // and the first partially redundant (as a fake: each holds on the line, so both warn);
    // then a box with no fingerprint; then sketch s0000003 with one cluster. Within
    // s0000001, by code in warning-codes.txt's order: its ends, then the redundant, then
    // the partially redundant (the list's fourth code).
    let first = sketch(
        "s0000001",
        &[
            point("pa000001", 5.0, 0.0),
            point("pa000002", -5.0, 0.0),
            point("pa000003", -5.0, 3e-8),
            point("pa000004", 5.0, -6e-8),
            point("pa000005", 0.0, 9.0),
        ],
        &[
            line("na000001", "pa000002", "pa000001", false),
            line("na000002", "pa000003", "pa000005", false),
            line("na000003", "pa000004", "pa000005", false),
        ],
        &[],
        r#"{"id": "k0000001", "type": "horizontal", "line": "na000001"}, {"id": "k0000002", "type": "horizontal", "line": "na000001"}"#,
    );
    let third = sketch(
        "s0000003",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 1.0, 0.0),
            point("pa000003", 1.0, 2e-8),
            point("pa000004", 1.0, 1.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000003", "pa000004", false),
        ],
        &[],
        "",
    );
    let f = opened(&document(&[first, block("k7f2qx3m", 0), third]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        if !system.constraints.is_empty() {
            solved.redundant = vec![Tag(2)];
            solved.partially_redundant = vec![Tag(1)];
        }
        Ok(solved)
    });
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(
        said(&checked),
        [
            (
                WarningCode::EndsNotJoined,
                "s0000001".to_owned(),
                strings(&["pa000001", "pa000004"]),
                Some(apart("6e-8")),
            ),
            (
                WarningCode::EndsNotJoined,
                "s0000001".to_owned(),
                strings(&["pa000002", "pa000003"]),
                Some(apart("3e-8")),
            ),
            (
                WarningCode::ConstraintsRedundant,
                "s0000001".to_owned(),
                strings(&["k0000002"]),
                Some(
                    "the solver solved the sketch without the equations they repeat, and each \
                     holds on the solution"
                        .to_owned()
                ),
            ),
            (
                WarningCode::ConstraintsPartiallyRedundant,
                "s0000001".to_owned(),
                strings(&["k0000001"]),
                Some(
                    "the solver solved the sketch without the equations of theirs that repeat \
                     others, and each holds on the solution"
                        .to_owned()
                ),
            ),
            (
                WarningCode::FingerprintMissing,
                "k7f2qx3m".to_owned(),
                vec![],
                None
            ),
            (
                WarningCode::EndsNotJoined,
                "s0000003".to_owned(),
                strings(&["pa000002", "pa000003"]),
                Some(apart("2e-8")),
            ),
        ]
    );
}

#[test]
fn a_document_the_gate_refuses_has_its_problems_and_no_warnings() {
    // A box of no length: refused by the gate, so there's no model to warn of.
    let text = document(&[block("k7f2qx3m", 0).replace(r#""length": 4"#, r#""length": 0"#)]);
    let checked = opened(&text).check();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert!(checked.warnings.is_empty());
}

/// The port review's sketch: line na000001 from (−5, 0) to (5, 0), its ends held by
/// distances from the origin (k0000004 to k0000007), and point pa000003 at (0, 0), held at
/// the line's midpoint (k0000001), at y 0 (k0000002), and on the line (k0000003). The
/// midpoint's own equation along y repeats the other two; its equation along the line
/// doesn't.
fn midpoint_held_twice() -> String {
    let constraints = [
        r#"{"id": "k0000001", "type": "midpoint", "point": "pa000003", "line": "na000001"}"#,
        r#"{"id": "k0000002", "type": "distance_y", "a": "origin", "b": "pa000003", "value": 0, "driving": true}"#,
        r#"{"id": "k0000003", "type": "on", "point": "pa000003", "curve": "na000001"}"#,
        r#"{"id": "k0000004", "type": "distance_x", "a": "origin", "b": "pa000001", "value": -5, "driving": true}"#,
        r#"{"id": "k0000005", "type": "distance_y", "a": "origin", "b": "pa000001", "value": 0, "driving": true}"#,
        r#"{"id": "k0000006", "type": "distance_x", "a": "origin", "b": "pa000002", "value": 5, "driving": true}"#,
        r#"{"id": "k0000007", "type": "distance_y", "a": "origin", "b": "pa000002", "value": 0, "driving": true}"#,
    ];
    sketch(
        "s0000001",
        &[
            point("pa000001", -5.0, 0.0),
            point("pa000002", 5.0, 0.0),
            point("pa000003", 0.0, 0.0),
        ],
        &[line("na000001", "pa000001", "pa000002", false)],
        &[],
        &constraints.join(", "),
    )
}

#[test]
fn freecads_partially_redundant_midpoint_is_warned_of_without_advice_to_remove_it() {
    // FreeCAD 1.1.3, the same sketch (its constraints in the same order): solve() 0,
    // RedundantConstraints [], PartiallyRedundantConstraints [1] (the midpoint), fully
    // constrained. The fake solver answers as PlaneGCS does (silico-sketch's document tests
    // solve it through the worker): the midpoint, tag 1, partially redundant; nothing
    // redundant; no freedom left. One warning: the partial one, naming the midpoint.
    let f = opened(&document(&[midpoint_held_twice()]));
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.partially_redundant = vec![Tag(1)];
        solved.dofs = 0;
        solved.free = Vec::new();
        Ok(solved)
    });
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(warning.code(), WarningCode::ConstraintsPartiallyRedundant);
    assert_eq!(warning.code().as_str(), "constraints_partially_redundant");
    assert_eq!(warning.elements(), ["k0000001"]);
    assert_eq!(
        warning.message(),
        "a constraint of the sketch is partly redundant: only part of what it fixes is \
         repeated by its other constraints, and that part agrees with them"
    );
    assert!(
        !warning.suggestion().unwrap().contains("remove the"),
        "{warning}"
    );
    assert_eq!(checked.warnings.total(), 1);
}

#[test]
fn a_feature_a_transactions_edits_reached_isnt_warned_of_for_its_fingerprint_its_commit_writes() {
    // k7f2qx3m, saved with no fingerprint, warns. In a transaction, box m0000002 is added:
    // the commit writes its fingerprint (decision 28), so it doesn't warn, now or after;
    // k7f2qx3m, which no edit reached, warns until format.
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    let only_k7 = [(
        WarningCode::FingerprintMissing,
        "k7f2qx3m".to_owned(),
        vec![],
        None,
    )];
    assert_eq!(said(&f.check()), only_k7);
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let added: Node = silico_core::document::json::read(block("m0000002", 10).as_bytes()).unwrap();
    answer(f.sessions.add_feature(&s1(), revision, None, added))
        .result
        .unwrap();
    let added_at = at(&f);
    assert_ne!(added_at, revision);
    let checked = f.check();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    assert_eq!(said(&checked), only_k7);
    // The published model is the edit's revision's too (the check above waited for its
    // rebuild): a published check spares m0000002 as well.
    assert_eq!(said(&published_check(&f, added_at)), only_k7);
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert_eq!(committed.refingerprinted, [id("m0000002")]);
    assert_eq!(said(&f.check()), only_k7);
    answer(f.sessions.format(&s1(), None, true)).result.unwrap();
    assert!(f.check().warnings.is_empty());
}

/// A feature carried from a commit that couldn't fingerprint it, built since: in a
/// transaction, box m0000002 (7 long) is added while the kernel refuses it, so its commit
/// writes the file with no fingerprint for it, which stays carried (decision 28); then the
/// kernel makes it, and a fresh check builds it, warning of k7f2qx3m and m0000002. Gives the
/// fixture and those two warnings.
fn carried_and_built() -> (Fixture, [Said; 2]) {
    let refusing = Arc::new(AtomicBool::new(true));
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    let refuses = Arc::clone(&refusing);
    f.kernel.refuse(move |op| {
        (refuses.load(Ordering::SeqCst)
            && matches!(op, Op::MakePrimitive(Primitive::Box { dx, .. }) if *dx == 7.0))
        .then(|| Error::new(ErrorCode::KernelFailed, "the box can't be made"))
    });
    let k7 = (
        WarningCode::FingerprintMissing,
        "k7f2qx3m".to_owned(),
        vec![],
        None,
    );
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let added = r#"{"id": "m0000002", "type": "box", "v": 1, "name": "Block", "position": [10, 0, 0], "length": 7, "width": 2, "height": 1}"#;
    let added: Node = silico_core::document::json::read(added.as_bytes()).unwrap();
    answer(f.sessions.add_feature(&s1(), revision, None, added))
        .result
        .unwrap();
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert!(committed.written);
    assert!(committed.refingerprinted.is_empty(), "{committed:?}");
    let checked = f.check();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(checked.problems.errors()[0].feature(), Some("m0000002"));
    assert_eq!(said(&checked), std::slice::from_ref(&k7));
    refusing.store(false, Ordering::SeqCst);
    let fresh = CheckModel::Current { fresh: true };
    let checked = answer(f.sessions.check(&s1(), fresh)).result.unwrap();
    assert!(checked.problems.is_empty(), "{:?}", checked.problems);
    let m2 = (
        WarningCode::FingerprintMissing,
        "m0000002".to_owned(),
        vec![],
        None,
    );
    assert_eq!(said(&checked), [k7.clone(), m2.clone()]);
    (f, [k7, m2])
}

/// The published check of s1, its model's revision asserted to be `revision`.
fn published_check(f: &Fixture, revision: Revision) -> CheckAnswer {
    let published = answer(f.sessions.check(&s1(), CheckModel::Published));
    assert_eq!(published.model.unwrap().revision, revision);
    published.result.unwrap()
}

#[test]
fn a_feature_carried_from_a_commit_that_couldnt_fingerprint_it_warns_once_it_builds_outside_a_transaction()
 {
    // Outside a transaction nothing writes the carried feature's fingerprint until the next
    // save, and format can, so it warns, in the current model's check and the published
    // one's; format stores it, and none warns.
    let (f, [k7, m2]) = carried_and_built();
    let published = answer(f.sessions.check(&s1(), CheckModel::Published));
    assert_eq!(said(&published.result.unwrap()), [k7, m2]);
    answer(f.sessions.format(&s1(), None, true)).result.unwrap();
    assert!(f.check().warnings.is_empty());
}

#[test]
fn a_carried_feature_isnt_warned_of_in_a_published_check_once_a_transaction_begins() {
    // Found by the review (A3-1): right after begin, the published model is the one rebuilt
    // outside the transaction. Whether a commit writes the carried feature's record is the
    // session's now: one is open, and the commit writes it, so neither check warns of
    // m0000002 (the published one did, advising format).
    let (f, [k7, _]) = carried_and_built();
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    assert_eq!(
        said(&published_check(&f, revision)),
        std::slice::from_ref(&k7)
    );
}

#[test]
fn a_carried_feature_isnt_warned_of_in_a_published_check_of_an_older_model_while_a_transaction_is_open()
 {
    // Found by the review (round 5, L1): after begin, box m0000003 is added, and a published
    // check reads right away, never waiting: its model is the one rebuilt before begin,
    // older than the session's revision, and its own revision no transaction's. One is open
    // now, so the commit writes the carried feature's record: the check spares m0000002 as
    // the current one does.
    let (f, [k7, _]) = carried_and_built();
    let before = at(&f);
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let added: Node = silico_core::document::json::read(block("m0000003", 20).as_bytes()).unwrap();
    answer(f.sessions.add_feature(&s1(), revision, None, added))
        .result
        .unwrap();
    let session = f.sessions.status(&s1()).session.unwrap();
    assert!(session.transaction);
    assert_ne!(session.revision, before);
    assert_eq!(
        said(&published_check(&f, before)),
        std::slice::from_ref(&k7)
    );
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
}

#[test]
fn a_carried_feature_is_warned_of_in_a_published_check_of_an_older_model_with_no_transaction() {
    // After the carried feature builds, the file is changed on disk, box m0000003 (9 long)
    // added, and reloaded at a new revision while the kernel holds the new box, so a
    // published check reads the model rebuilt before: older than the session's
    // revision, and its own revision no transaction's. None is open now either, so no
    // commit writes the carried feature's record and format can: the check warns of
    // m0000002, as the model's own check did (decision 28; `Reached::committing`).
    let (f, both) = carried_and_built();
    let before = at(&f);
    let _hold = f
        .kernel
        .hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { dx, .. }) if *dx == 9.0));
    let m2 = r#"{"id": "m0000002", "type": "box", "v": 1, "name": "Block", "position": [10, 0, 0], "length": 7, "width": 2, "height": 1}"#;
    let m3 = r#"{"id": "m0000003", "type": "box", "v": 1, "name": "Block", "position": [20, 0, 0], "length": 9, "width": 2, "height": 1}"#;
    let text = document(&[block("k7f2qx3m", 0), m2.to_owned(), m3.to_owned()]);
    std::fs::write(f.path(), text).unwrap();
    // `text` reads the file, reloading it, and waits for no model.
    let read = answer(f.sessions.text(&s1(), None));
    let session = read.session.unwrap();
    assert!(session.reloaded);
    assert!(!session.transaction);
    assert_ne!(session.revision, before);
    assert_eq!(said(&published_check(&f, before)), both);
}

/// Box m0000003, 9 long at x 20, which a test's kernel holds while a reload of the file
/// that adds it rebuilds, so a published check reads the model built before.
const HELD_BOX: &str = r#"{"id": "m0000003", "type": "box", "v": 1, "name": "Block", "position": [20, 0, 0], "length": 9, "width": 2, "height": 1}"#;

/// Writes `features` to the fixture's file and reads it, reloading it at a new revision,
/// as the kernel holds box m0000003; gives the hold.
fn reloaded_holding_the_new_box(f: &Fixture, features: &[String], before: Revision) -> Hold {
    let hold = f
        .kernel
        .hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { dx, .. }) if *dx == 9.0));
    std::fs::write(f.path(), document(features)).unwrap();
    let read = answer(f.sessions.text(&s1(), None));
    let session = read.session.unwrap();
    assert!(session.reloaded);
    assert!(!session.transaction);
    assert_ne!(session.revision, before);
    hold
}

#[test]
fn an_incomplete_fingerprint_the_file_still_holds_is_warned_of_in_a_published_check_of_an_older_model()
 {
    // k7f2qx3m's fingerprint was written before #389, in the file and in the document of
    // the model built from it. Box m0000003 is added on disk and the file reloaded while the
    // kernel holds the box: a published check reads the model built before, and the file
    // still lacks k7f2qx3m's centre, so it says so, as the file is judged (decision 28).
    let f = opened(&document(&[before_centres("k7f2qx3m", 0)]));
    assert_eq!(said(&f.check()), [incomplete("k7f2qx3m")]);
    let before = at(&f);
    let _hold = reloaded_holding_the_new_box(
        &f,
        &[before_centres("k7f2qx3m", 0), HELD_BOX.to_owned()],
        before,
    );
    assert_eq!(said(&published_check(&f, before)), [incomplete("k7f2qx3m")]);
}

#[test]
fn a_feature_the_file_now_stores_an_incomplete_fingerprint_for_isnt_said_to_miss_one_by_an_older_model()
 {
    // k7f2qx3m was built with no fingerprint stored. The file on disk now stores one written
    // before #389, and adds box m0000003, reloaded while the kernel holds it: a published
    // check reads the model built before, whose document stores none. The file isn't
    // missing k7f2qx3m's fingerprint, so it isn't said to be; that the file's lacks its
    // centre is said once the reloaded revision's model is published (the model of an older
    // revision only spares).
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    assert_eq!(
        said(&f.check()),
        [(
            WarningCode::FingerprintMissing,
            "k7f2qx3m".to_owned(),
            vec![],
            None
        )]
    );
    let before = at(&f);
    let hold = reloaded_holding_the_new_box(
        &f,
        &[before_centres("k7f2qx3m", 0), HELD_BOX.to_owned()],
        before,
    );
    let published = published_check(&f, before);
    assert!(published.warnings.is_empty(), "{:?}", said(&published));
    drop(hold);
    assert_eq!(
        said(&f.check()),
        [
            incomplete("k7f2qx3m"),
            (
                WarningCode::FingerprintMissing,
                "m0000003".to_owned(),
                vec![],
                None
            )
        ]
    );
}

#[test]
fn a_feature_whose_fingerprint_the_file_no_longer_stores_isnt_said_to_be_incomplete_by_an_older_model()
 {
    // k7f2qx3m was built with a fingerprint written before #389. The file on disk now
    // stores none for it (taken out by hand), and adds box m0000003, reloaded while the
    // kernel holds it: a published check reads the model built before, whose document
    // stored the incomplete record. The file stores no fingerprint, so neither "incomplete"
    // (untrue of the file) nor "missing" (the model stored one) is said by that model; the
    // reloaded revision's check says it's missing.
    let f = opened(&document(&[before_centres("k7f2qx3m", 0)]));
    assert_eq!(said(&f.check()), [incomplete("k7f2qx3m")]);
    let before = at(&f);
    let hold =
        reloaded_holding_the_new_box(&f, &[block("k7f2qx3m", 0), HELD_BOX.to_owned()], before);
    let published = published_check(&f, before);
    assert!(published.warnings.is_empty(), "{:?}", said(&published));
    drop(hold);
    let missing = |id: &str| (WarningCode::FingerprintMissing, id.to_owned(), vec![], None);
    assert_eq!(said(&f.check()), [missing("k7f2qx3m"), missing("m0000003")]);
}

#[test]
fn a_carried_feature_is_warned_of_in_a_published_check_after_a_commit_that_writes_nothing() {
    // Found by the review (A3-1): in a transaction, box m0000003 is added and checked, then
    // removed and checked, so the published model is the transaction's; its commit writes
    // nothing. Outside the transaction now, format writes the carried feature's record, so
    // both checks warn of m0000002 (the published one didn't).
    let (f, [k7, m2]) = carried_and_built();
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let added: Node = silico_core::document::json::read(block("m0000003", 20).as_bytes()).unwrap();
    answer(f.sessions.add_feature(&s1(), revision, None, added))
        .result
        .unwrap();
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    let revision = at(&f);
    answer(f.sessions.remove_feature(&s1(), revision, id("m0000003")))
        .result
        .unwrap();
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert!(!committed.written, "{committed:?}");
    let revision = at(&f);
    let both = [k7, m2];
    assert_eq!(said(&f.check()), both);
    assert_eq!(said(&published_check(&f, revision)), both);
}

#[test]
fn a_feature_a_transaction_added_isnt_warned_of_in_a_published_check_after_a_commit_that_wrote_it_without_publishing()
 {
    // Found by the review (A4-1): in a transaction, a sketch whose solve moves pa000001 from
    // (0, 0) to (0.25, 0) and box m0000002 are added, and checked (the transaction's model
    // published). The commit writes the file, with m0000002's fingerprint and the sketch's
    // solve, so it doesn't publish its own model: the published model is still the
    // transaction's. No transaction is open, but the file stores m0000002's fingerprint,
    // so its published check spares it, as the current check of the committed revision does.
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    // Values 0 to 5 are the origin's and the axes' ends; 6 is pa000001's x.
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.values[6] = 0.25;
        Ok(solved)
    });
    let only_k7 = [(
        WarningCode::FingerprintMissing,
        "k7f2qx3m".to_owned(),
        vec![],
        None,
    )];
    answer(f.sessions.begin(&s1())).result.unwrap();
    let drawn = sketch(
        "s0000002",
        &[point("pa000001", 0.0, 0.0), point("pb000001", 10.0, 0.0)],
        &[line("na000001", "pa000001", "pb000001", false)],
        &[],
        "",
    );
    for added in [drawn, block("m0000002", 10)] {
        let revision = at(&f);
        let added: Node = silico_core::document::json::read(added.as_bytes()).unwrap();
        answer(f.sessions.add_feature(&s1(), revision, None, added))
            .result
            .unwrap();
    }
    let transactions = at(&f);
    assert_eq!(said(&f.check()), only_k7);
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert!(committed.written, "{committed:?}");
    assert_eq!(committed.resolved, [id("s0000002")]);
    assert_eq!(committed.refingerprinted, [id("m0000002")]);
    let session = f.sessions.status(&s1()).session.unwrap();
    assert!(!session.transaction);
    assert_ne!(session.revision, transactions);
    // Before any current check, which would wait for the committed revision's model and
    // publish it.
    assert_eq!(said(&published_check(&f, transactions)), only_k7);
    assert_eq!(said(&f.check()), only_k7);
}

/// Sketch s0000002 on xy, line na000001 from pa000001 at (0, 0) to pb000001 at (10, 0),
/// for a solver that moves pa000001 ([`moving_pa000001`]).
fn drawn() -> String {
    sketch(
        "s0000002",
        &[point("pa000001", 0.0, 0.0), point("pb000001", 10.0, 0.0)],
        &[line("na000001", "pa000001", "pb000001", false)],
        &[],
        "",
    )
}

/// The fake solver answers every sketch with pa000001's x 0.25: values 0 to 5 are the
/// origin's and the axes' ends, and 6 is pa000001's x. So a save of [`drawn`] writes its
/// solve, and doesn't publish its own model (the saved document's rebuild solves from it).
fn moving_pa000001(f: &Fixture) {
    f.sketches.answer(|system| {
        let mut solved = FakeSketches::as_sent(system);
        solved.values[6] = 0.25;
        Ok(solved)
    });
}

#[test]
fn a_feature_format_fingerprinted_isnt_warned_of_in_a_published_check_after_a_format_that_doesnt_publish()
 {
    // Found by #189's architecture review (L3): k7f2qx3m, saved with no fingerprint, beside
    // a sketch whose solve moves pa000001 to (0.25, 0). A check publishes the opened
    // revision's model, warning of k7f2qx3m. format writes its fingerprint and the sketch's
    // solve, so it doesn't publish its own model: the published model is still the opened
    // revision's, whose document stores no fingerprint for k7f2qx3m. No transaction is open
    // or was, but the file stores k7f2qx3m's fingerprint now, so the published check, which
    // says what the file stores, doesn't warn of it, as the current check doesn't.
    let f = opened(&document(&[block("k7f2qx3m", 0), drawn()]));
    moving_pa000001(&f);
    let opened_at = at(&f);
    let only_k7 = [(
        WarningCode::FingerprintMissing,
        "k7f2qx3m".to_owned(),
        vec![],
        None,
    )];
    let checked = f.check();
    // The sketch solves away from what its file holds: drift (M3.4), a problem.
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(checked.problems.errors()[0].code(), ErrorCode::Drift);
    assert_eq!(checked.problems.errors()[0].feature(), Some("s0000002"));
    assert_eq!(said(&checked), only_k7);
    assert_eq!(said(&published_check(&f, opened_at)), only_k7);
    let formatted = answer(f.sessions.format(&s1(), None, true)).result.unwrap();
    assert!(formatted.written, "{formatted:?}");
    assert_eq!(formatted.resolved, [id("s0000002")]);
    assert_eq!(formatted.refingerprinted, [id("k7f2qx3m")]);
    let session = f.sessions.status(&s1()).session.unwrap();
    assert_ne!(session.revision, opened_at);
    // Before any current check, which would wait for the formatted revision's model and
    // publish it.
    let published = published_check(&f, opened_at);
    assert!(published.warnings.is_empty(), "{:?}", said(&published));
    // The published model's own problems, as before: what's spared is only the warning.
    assert_eq!(published.problems, checked.problems);
    let checked = f.check();
    assert!(
        checked.problems.is_empty() && checked.warnings.is_empty(),
        "{:?} {:?}",
        checked.problems,
        said(&checked)
    );
    assert!(published_check(&f, session.revision).warnings.is_empty());
}

#[test]
fn a_carried_feature_an_edits_commit_fingerprinted_isnt_warned_of_in_a_published_check_but_one_still_missing_is()
 {
    // Found by #189's architecture review (L3), for an edit's commit: m0000002 is carried
    // and built ([`carried_and_built`]), and the published model, the fresh check's, warns
    // of it and of k7f2qx3m. Outside a transaction, sketch s0000002 is added, whose solve
    // moves pa000001: its commit reaches the sketch and what's carried (decision 28), so it
    // writes the sketch's solve and m0000002's fingerprint, and doesn't publish its own
    // model. The published model is still the fresh check's. The file stores m0000002's
    // fingerprint now, so the published check spares it; k7f2qx3m, which the edit didn't
    // reach, still has none in the file, and is warned of, as the current check says.
    let (f, [k7, m2]) = carried_and_built();
    let before = at(&f);
    assert_eq!(said(&published_check(&f, before)), [k7.clone(), m2]);
    moving_pa000001(&f);
    let added: Node = silico_core::document::json::read(drawn().as_bytes()).unwrap();
    let added = answer(f.sessions.add_feature(&s1(), before, None, added))
        .result
        .unwrap();
    let committed = added.commit.unwrap();
    assert!(committed.written, "{committed:?}");
    assert_eq!(committed.resolved, [id("s0000002")]);
    assert_eq!(committed.refingerprinted, [id("m0000002")]);
    let session = f.sessions.status(&s1()).session.unwrap();
    assert!(!session.transaction);
    assert_ne!(session.revision, before);
    // Before any current check, which would publish the edit's revision's model.
    assert_eq!(
        said(&published_check(&f, before)),
        std::slice::from_ref(&k7)
    );
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    assert_eq!(
        said(&published_check(&f, session.revision)),
        std::slice::from_ref(&k7)
    );
}

#[test]
fn a_feature_whose_solid_couldnt_be_measured_isnt_warned_of_for_its_fingerprint() {
    // The kernel refuses every Summarize: the box built, but couldn't be measured (a
    // problem), so a save has no fingerprint to store: no warning.
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    f.kernel.refuse(|op| {
        matches!(op, Op::Summarize { .. })
            .then(|| Error::new(ErrorCode::KernelFailed, "Summarize failed"))
    });
    let checked = answer(f.sessions.check(&s1(), CheckModel::Current { fresh: true }))
        .result
        .unwrap();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(checked.problems.errors()[0].feature(), Some("k7f2qx3m"));
    assert!(checked.warnings.is_empty(), "{:?}", said(&checked));
}

#[test]
fn fingerprint_missing_on_the_wire_names_its_parameter() {
    let checked = opened(&document(&[block("k7f2qx3m", 0)])).check();
    let [warning] = checked.warnings.listed() else {
        panic!("{:?}", said(&checked));
    };
    assert_eq!(
        write(&warning.to_wire(), Layout::Canonical).unwrap(),
        "{\"code\": \"fingerprint_missing\", \"message\": \"k7f2qx3m built, but its file \
         stores no fingerprint, so a change in what it builds isn't caught as drift\", \
         \"feature\": \"k7f2qx3m\", \"elements\": [], \"elements_total\": 0, \"parameter\": \
         \"fingerprint\", \"cause\": null, \"suggestion\": \"format the document to store \
         it\", \"candidates\": [], \"ranking\": [], \"advice\": null}"
    );
}

#[test]
fn a_refused_document_that_stores_a_fingerprint_still_spares_it_in_a_published_check() {
    // The rule (docs/design/m4.1-warnings-addendum.md): the warning says what the file
    // stores, and a document the gate refuses still reads, so its fingerprints count. Here
    // the file comes to store k7f2qx3m's fingerprint beside a box of no length the gate
    // refuses (so the reloaded revision's model never publishes): the published check of the
    // older model, whose own document stores none, warns of nothing.
    // The text k7f2qx3m's fingerprint is stored in, from a session of its own that formats it.
    let g = opened(&document(&[block("k7f2qx3m", 0)]));
    answer(g.sessions.format(&s1(), None, true)).result.unwrap();
    let formatted = std::fs::read_to_string(g.path()).unwrap();
    assert!(formatted.contains("fingerprint"), "{formatted}");
    let f = opened(&document(&[block("k7f2qx3m", 0)]));
    let before = at(&f);
    let only_k7 = [(
        WarningCode::FingerprintMissing,
        "k7f2qx3m".to_owned(),
        vec![],
        None,
    )];
    assert_eq!(said(&f.check()), only_k7);
    let zero = block("m0000009", 20).replace(r#""length": 4"#, r#""length": 0"#);
    let text = formatted.replacen(r#""features": ["#, &format!(r#""features": [{zero}, "#), 1);
    assert_ne!(text, formatted);
    std::fs::write(f.path(), text).unwrap();
    let read = answer(f.sessions.text(&s1(), None));
    let session = read.session.unwrap();
    assert!(session.reloaded);
    assert_ne!(session.revision, before);
    let published = published_check(&f, before);
    assert!(published.warnings.is_empty(), "{:?}", said(&published));
}

#[test]
fn after_a_commit_that_wrote_nothing_and_a_reload_a_carried_feature_is_warned_of_in_a_published_check()
 {
    // m0000002 is carried with no fingerprint (`carried_and_built`). A transaction adds
    // m0000003 and removes it again, so its commit writes nothing and keeps the revision: its
    // model was a transaction's. The file then changes on disk, m0000002 still with no
    // fingerprint, and is reloaded: the published model is that older one, and by the rule
    // (what the file stores) both k7f2qx3m and m0000002 are missing fingerprints, though the
    // model's revision was a transaction's.
    let (f, [k7, m2]) = carried_and_built();
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let added: Node = silico_core::document::json::read(block("m0000003", 20).as_bytes()).unwrap();
    answer(f.sessions.add_feature(&s1(), revision, None, added))
        .result
        .unwrap();
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    let revision = at(&f);
    answer(f.sessions.remove_feature(&s1(), revision, id("m0000003")))
        .result
        .unwrap();
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert!(!committed.written, "{committed:?}");
    let kept = at(&f);
    let m2t = r#"{"id": "m0000002", "type": "box", "v": 1, "name": "Block", "position": [10, 0, 0], "length": 7, "width": 2, "height": 1}"#;
    let m3 = r#"{"id": "m0000003", "type": "box", "v": 1, "name": "Block", "position": [20, 0, 0], "length": 9, "width": 2, "height": 1}"#;
    let text = document(&[block("k7f2qx3m", 0), m2t.to_owned(), m3.to_owned()]);
    std::fs::write(f.path(), text).unwrap();
    let read = answer(f.sessions.text(&s1(), None));
    let session = read.session.unwrap();
    assert!(session.reloaded);
    assert!(!session.transaction);
    assert_ne!(session.revision, kept);
    assert_eq!(said(&published_check(&f, kept)), [k7, m2]);
}

#[test]
fn after_a_commit_that_wrote_nothing_and_a_reload_of_a_file_that_doesnt_read_a_published_check_spares_the_transactions_reach()
 {
    // As the reload test above, but the file reloaded doesn't read, so it says nothing of
    // what's stored: the rule falls back to A4-1's (docs/design/m4.1-warnings-addendum.md),
    // and the older model, a transaction's, spares what that transaction reached. So only
    // k7f2qx3m, which no edit reached, is warned of; m0000002 is spared.
    let (f, [k7, _]) = carried_and_built();
    answer(f.sessions.begin(&s1())).result.unwrap();
    let revision = at(&f);
    let added: Node = silico_core::document::json::read(block("m0000003", 20).as_bytes()).unwrap();
    answer(f.sessions.add_feature(&s1(), revision, None, added))
        .result
        .unwrap();
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    let revision = at(&f);
    answer(f.sessions.remove_feature(&s1(), revision, id("m0000003")))
        .result
        .unwrap();
    assert_eq!(said(&f.check()), std::slice::from_ref(&k7));
    let committed = answer(f.sessions.commit(&s1())).result.unwrap();
    assert!(!committed.written, "{committed:?}");
    let kept = at(&f);
    std::fs::write(f.path(), "{\"silico\": 1,").unwrap();
    let read = answer(f.sessions.text(&s1(), None));
    let session = read.session.unwrap();
    assert!(session.reloaded);
    assert!(!session.transaction);
    assert_ne!(session.revision, kept);
    assert_eq!(said(&published_check(&f, kept)), std::slice::from_ref(&k7));
}

// `tool_material_dropped`: two bodies of two materials made one.

/// A document of `features` with the aluminium and the steel, its part of `part`.
fn of_materials(part: Option<&str>, features: &[String]) -> String {
    let part = part.map_or(String::new(), |p| format!(r#""material": "{p}", "#));
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{{"id": "a6082t05", "name": "EN AW-6082-T6"}}, {{"id": "s355j216", "name": "S355J2"}}], {part}"features": [{}]}}"#,
        features.join(", ")
    )
}

/// The box `id` at x `x` ([`block`]), of `material`.
fn block_of(id: &str, x: u32, material: Option<&str>) -> String {
    let held = material.map_or(String::new(), |m| format!(r#", "material": "{m}""#));
    let block = block(id, x);
    format!("{}{held}}}", block.strip_suffix('}').unwrap())
}

/// The boolean `id` of `base` and `tool`, a `of`.
fn boolean(id: &str, of: &str, base: &str, tool: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "{of}", "v": 1, "name": "B", "base": "{base}", "tool": "{tool}"}}"#
    )
}

/// Each `tool_material_dropped` of `answer`, written: its message's and its suggestion's words.
fn dropped(answer: &CheckAnswer) -> Vec<(String, String)> {
    answer
        .warnings
        .listed()
        .iter()
        .filter(|w| w.code() == WarningCode::ToolMaterialDropped)
        .map(|w| (w.message().to_owned(), w.suggestion().unwrap().to_owned()))
        .collect()
}

const ALUMINIUM: Option<&str> = Some("a6082t05");
const STEEL: Option<&str> = Some("s355j216");

#[test]
fn a_union_of_two_materials_warns_of_its_tools_word_for_word() {
    // An aluminium box joined to a steel one: the design's example.
    let checked = opened(&of_materials(
        None,
        &[
            block_of("b0000001", 0, ALUMINIUM),
            block_of("b0000002", 2, STEEL),
            boolean("f0000003", "fuse", "b0000001", "b0000002"),
        ],
    ))
    .check();
    assert_eq!(checked.problems.total(), 0, "{:?}", checked.problems);
    let warning = checked
        .warnings
        .listed()
        .iter()
        .find(|w| w.code() == WarningCode::ToolMaterialDropped)
        .unwrap();
    let example = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/contract/commands/examples/warning/tool-material-dropped.json"),
    )
    .unwrap();
    assert_eq!(
        format!(
            "{}\n",
            write(&warning.to_wire(), Layout::Canonical).unwrap()
        ),
        example
    );
    // Once, and last of the fuse's: after its `fingerprint_missing`.
    let of_the_fuse: Vec<WarningCode> = checked
        .warnings
        .listed()
        .iter()
        .filter(|w| w.feature() == Some("f0000003"))
        .map(|w| w.code())
        .collect();
    assert_eq!(
        of_the_fuse,
        [
            WarningCode::FingerprintMissing,
            WarningCode::ToolMaterialDropped
        ]
    );
}

#[test]
fn the_timeline_counts_a_dropped_material_as_check_does() {
    let f = opened(&of_materials(
        None,
        &[
            block_of("b0000001", 0, ALUMINIUM),
            block_of("b0000002", 2, STEEL),
            boolean("f0000003", "fuse", "b0000001", "b0000002"),
        ],
    ));
    let read = answer(f.sessions.timeline(&s1(), ModelChoice::Current))
        .result
        .unwrap();
    let features = read.features.unwrap();
    let counted: Vec<(&str, u64)> = features
        .iter()
        .map(|entry| (entry.id.as_str(), entry.warnings))
        .collect();
    // By hand: none has a fingerprint, and the union drops the steel too.
    assert_eq!(counted, [("b0000001", 1), ("b0000002", 1), ("f0000003", 2)]);
}

#[test]
fn a_boolean_warns_only_where_its_tools_body_has_a_material_its_bases_hasnt() {
    let aluminium = r#"a6082t05 "EN AW-6082-T6""#;
    let steel = r#"s355j216 "S355J2""#;
    // The part's, the base's own, the tool's own, the boolean; and what's kept and dropped, by
    // hand, or nothing.
    for (part, base, tool, of, want) in [
        (None, ALUMINIUM, STEEL, "fuse", Some((aluminium, steel))),
        (None, STEEL, ALUMINIUM, "common", Some((steel, aluminium))),
        // The part's against one of its own, each way round.
        (STEEL, ALUMINIUM, None, "fuse", Some((aluminium, steel))),
        (STEEL, None, ALUMINIUM, "fuse", Some((steel, aluminium))),
        (None, None, STEEL, "fuse", Some(("none", steel))),
        // One material, both ways it can be given, and the tool with none to drop.
        (None, STEEL, STEEL, "fuse", None),
        (STEEL, None, STEEL, "fuse", None),
        (STEEL, STEEL, None, "common", None),
        (STEEL, None, None, "fuse", None),
        (None, STEEL, None, "fuse", None),
        (None, None, None, "fuse", None),
        // What a cut leaves is its base's.
        (None, ALUMINIUM, STEEL, "cut", None),
        (None, None, STEEL, "cut", None),
    ] {
        let checked = opened(&of_materials(
            part,
            &[
                block_of("b0000001", 0, base),
                block_of("b0000002", 2, tool),
                boolean("f0000003", of, "b0000001", "b0000002"),
            ],
        ))
        .check();
        assert_eq!(checked.problems.total(), 0, "{:?}", checked.problems);
        let want: Vec<(String, String)> = want
            .into_iter()
            .map(|(kept, dropped)| {
                let kept = if kept == "none" {
                    "and its base has none".to_owned()
                } else {
                    kept.to_owned()
                };
                (
                    format!(
                        "f0000003's body takes its base's material, {kept}, so its tool's, {dropped}, is dropped"
                    ),
                    "give both one material, set where each body starts (b0000001 and b0000002) or on the part; or, if it's made of two, leave them two bodies".to_owned(),
                )
            })
            .collect();
        assert_eq!(dropped(&checked), want, "{part:?} {base:?} {tool:?} {of}");
    }
}

#[test]
fn a_boolean_up_two_chains_names_where_each_of_its_bodies_starts() {
    // Aluminium, cut by steel (which drops nothing); steel, joined to more of it; then the
    // first body joined to the second: what's said of are the two starts, the first and third
    // boxes, two features away from the union.
    let checked = opened(&of_materials(
        STEEL,
        &[
            block_of("b0000001", 0, ALUMINIUM),
            block_of("b0000002", 2, STEEL),
            block_of("b0000003", 1, None),
            block_of("b0000004", 3, STEEL),
            boolean("c0000001", "cut", "b0000001", "b0000002"),
            boolean("f0000001", "fuse", "b0000003", "b0000004"),
            boolean("f0000002", "fuse", "c0000001", "f0000001"),
        ],
    ))
    .check();
    assert_eq!(checked.problems.total(), 0, "{:?}", checked.problems);
    assert_eq!(
        dropped(&checked),
        [(
            "f0000002's body takes its base's material, a6082t05 \"EN AW-6082-T6\", so its tool's, s355j216 \"S355J2\", is dropped".to_owned(),
            "give both one material, set where each body starts (b0000001 and b0000003) or on the part; or, if it's made of two, leave them two bodies".to_owned()
        )]
    );
}

#[test]
fn a_boolean_that_didnt_build_warns_of_no_dropped_material() {
    let features = |state: &str| {
        let fuse = boolean("f0000003", "fuse", "b0000001", "b0000002");
        [
            block_of("b0000001", 0, ALUMINIUM),
            block_of("b0000002", 2, STEEL),
            format!("{}{state}}}", fuse.strip_suffix('}').unwrap()),
        ]
    };
    // Suppressed: two bodies, each of its own.
    let checked = opened(&of_materials(None, &features(r#", "suppressed": true"#))).check();
    assert_eq!(checked.problems.total(), 0, "{:?}", checked.problems);
    assert_eq!(dropped(&checked), []);
    // Failed: the kernel refuses it.
    let f = opened(&of_materials(None, &features("")));
    f.kernel.refuse(|op| match op {
        Op::Boolean { .. } => Some(Error::new(ErrorCode::KernelFailed, "refused")),
        _ => None,
    });
    let checked = f.check();
    assert_eq!(checked.problems.total(), 1, "{:?}", checked.problems);
    assert_eq!(checked.problems.errors()[0].feature(), Some("f0000003"));
    assert_eq!(dropped(&checked), []);
}

#[test]
fn a_tools_material_set_to_its_bases_ends_the_warning_and_asks_the_kernel_for_nothing() {
    let f = opened(&of_materials(
        None,
        &[
            block_of("b0000001", 0, ALUMINIUM),
            block_of("b0000002", 2, STEEL),
            boolean("f0000003", "fuse", "b0000001", "b0000002"),
        ],
    ));
    assert_eq!(dropped(&f.check()).len(), 1);
    let asked = f.kernel.calls().len();
    assert!(asked > 0);
    // Inside a transaction too, the warning is said, no commit mending it, and then not.
    answer(f.sessions.begin(&s1())).result.unwrap();
    assert_eq!(dropped(&f.check()).len(), 1);
    let set = |to: &str| {
        answer(f.sessions.set_field(
            &s1(),
            at(&f),
            id("b0000002"),
            "material".to_owned(),
            json::read(to.as_bytes()).unwrap(),
        ))
        .result
        .unwrap()
    };
    set(r#""a6082t05""#);
    let checked = f.check();
    assert_eq!(checked.problems.total(), 0, "{:?}", checked.problems);
    assert_eq!(dropped(&checked), []);
    set(r#""s355j216""#);
    assert_eq!(dropped(&f.check()).len(), 1);
    assert_eq!(f.kernel.calls().len(), asked);
}
