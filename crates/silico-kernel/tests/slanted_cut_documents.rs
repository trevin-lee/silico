//! The slanted hole of `slanted_cut.rs`, drawn as a document: a ring sketched on xy padded
//! 500 each way, a plane turned 13° about y, a circle of radius 50 at (0, 50) on it, and the
//! hole made each way a document can: a symmetric pocket (long and just long enough), a
//! pocket through all from a plane clear of the tube, and a cut by a pad; then each of them,
//! and a hole through all, from a sketch whose x is each of the four axes it can be drawn
//! along. The right volume is that file's, integrated by no kernel, and held to its
//! thousandth.

use super::holes::{NONE, at, hole};
use super::pattern_docs::summary;
use super::rebuilt::built;
use super::sweeps::{circles, pad, pocket};

use std::f64::consts::PI;

use silico_core::recompute::{FeatureOutcome, Model};

/// The tube, π(75² − 65²) · 1000, less what the rod takes of it (`slanted_cut.rs`).
const CUT: f64 = 1_400_000.0 * PI - 857_818.141_121;

fn symmetric(length: &str) -> String {
    format!(r#"{{"type": "symmetric", "length": {length}}}"#)
}

const THROUGH: &str = r#"{"type": "through_all", "reversed": false}"#;

/// A circle of radius `r` at (0, `off`) on the plane feature `on`, sketch `s0000002`.
fn hole_on(on: &str, off: f64, r: f64) -> String {
    circles("s0000002", "xy", &[([0.0, off], r)]).replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{on}", "x": "+x", "reversed": false}}"#),
    )
}

/// The tube (`p0000001`), the plane leaning 13° (`w0000001`), and one 700 along its normal
/// (`w0000002`).
fn tube() -> Vec<String> {
    let plane = |id: &str, method: &str| {
        format!(
            r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": false}}"#
        )
    };
    vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 75.0), ([0.0, 0.0], 65.0)]),
        pad("p0000001", None, "s0000001", &symmetric("1000")),
        plane(
            "w0000001",
            r#"{"type": "angle", "from": "xy", "hinge": "y", "angle": 13}"#,
        ),
        plane(
            "w0000002",
            r#"{"type": "offset", "from": "w0000001", "distance": 700}"#,
        ),
    ]
}

fn say(what: &str, model: &Model, feature: &str) {
    match model.outcome(&super::rebuilt::id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => {
            println!("P document {what}: {:?} for {CUT}", built.summary());
        }
        other => println!("P document {what}: {other:?}"),
    }
}

#[track_caller]
fn assert_cut(what: &str, tail: Vec<String>, feature: &str) {
    let model = built(&[tube(), tail].concat());
    say(what, &model, feature);
    let s = summary(&model, feature);
    assert!(s.valid, "{what}: {s:?}");
    assert!(
        (s.volume / CUT - 1.0).abs() < 1e-3,
        "{what}: {} for {CUT}, valid: {s:?}",
        s.volume
    );
}

#[test]
fn a_slanted_pocket_four_metres_long_cuts_the_tube_as_integrated() {
    assert_cut(
        "a symmetric pocket 4000 long",
        vec![
            hole_on("w0000001", 50.0, 50.0),
            pocket("k0000001", "p0000001", "s0000002", &symmetric("4000")),
        ],
        "k0000001",
    );
}

#[test]
fn a_slanted_pocket_just_long_enough_cuts_the_tube_as_integrated() {
    assert_cut(
        "a symmetric pocket 1200 long",
        vec![
            hole_on("w0000001", 50.0, 50.0),
            pocket("k0000001", "p0000001", "s0000002", &symmetric("1200")),
        ],
        "k0000001",
    );
}

#[test]
fn a_slanted_pocket_through_all_cuts_the_tube_as_integrated() {
    assert_cut(
        "a pocket through all",
        vec![
            hole_on("w0000002", 50.0, 50.0),
            pocket("k0000001", "p0000001", "s0000002", THROUGH),
        ],
        "k0000001",
    );
}

#[test]
fn a_tube_cut_by_a_slanted_pad_is_as_integrated() {
    assert_cut(
        "a cut by a pad",
        vec![
            hole_on("w0000001", 50.0, 50.0),
            pad("p0000002", None, "s0000002", &symmetric("4000")),
            r#"{"id": "k0000001", "type": "cut", "v": 1, "name": "Hole", "base": "p0000001", "tool": "p0000002"}"#
                .to_owned(),
        ],
        "k0000001",
    );
}

/// How the tube is made: a ring padded, or a disc padded and its bore cut by a pocket or a
/// hole.
#[derive(Clone, Copy, Debug)]
enum Made {
    Ring,
    Pocketed,
    Drilled,
}

/// The tube made as `made` says, `p0000001`, and the planes the hole is drawn on.
fn tube_made(made: Made) -> Vec<String> {
    let mut ring = tube();
    if matches!(made, Made::Ring) {
        return ring;
    }
    // The ring's sketch and pad give way to a disc's, and the bore's cut takes its ID.
    let planes = ring.split_off(2);
    let mut features = vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 75.0)]),
        pad("p0000003", None, "s0000001", &symmetric("1000")),
    ];
    if matches!(made, Made::Pocketed) {
        features.push(circles("s0000003", "xy", &[([0.0, 0.0], 65.0)]));
        features.push(pocket(
            "p0000001",
            "p0000003",
            "s0000003",
            &symmetric("1200"),
        ));
    } else {
        features.push(
            r#"{"id": "w0000003", "type": "plane", "v": 1, "name": "Above", "method": {"type": "offset", "from": "xy", "distance": 700}, "reversed": false}"#
                .to_owned(),
        );
        features.push(at("s0000003", "xy", &[[0.0, 0.0]]).replace(
            r#""plane": "xy""#,
            r#""plane": {"feature": "w0000003", "x": "+x", "reversed": false}"#,
        ));
        features.push(hole(
            "p0000001", "p0000003", "s0000003", "130", NONE, THROUGH,
        ));
    }
    features.extend(planes);
    features
}

/// The part cut each of five ways from sketches whose x follows `x`, the circle's centre at
/// `center` on them, and what each gave that isn't the volume integrated.
#[track_caller]
fn assert_cut_from(made: Made, x: &str, center: [f64; 2]) {
    let turned = |sketch: String, on: &str| {
        sketch.replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "{on}", "x": "{x}", "reversed": false}}"#),
        )
    };
    let round = |on: &str| turned(circles("s0000002", "xy", &[(center, 50.0)]), on);
    let mid = "w0000001";
    let ways: [(&str, Vec<String>); 5] = [
        (
            "a symmetric pocket 4000 long",
            vec![
                round(mid),
                pocket("k0000001", "p0000001", "s0000002", &symmetric("4000")),
            ],
        ),
        (
            "a symmetric pocket 1200 long",
            vec![
                round(mid),
                pocket("k0000001", "p0000001", "s0000002", &symmetric("1200")),
            ],
        ),
        (
            "a pocket through all",
            vec![
                round("w0000002"),
                pocket("k0000001", "p0000001", "s0000002", THROUGH),
            ],
        ),
        (
            "a cut by a pad",
            vec![
                round(mid),
                pad("p0000002", None, "s0000002", &symmetric("4000")),
                r#"{"id": "k0000001", "type": "cut", "v": 1, "name": "Hole", "base": "p0000001", "tool": "p0000002"}"#
                    .to_owned(),
            ],
        ),
        (
            "a hole through all",
            vec![
                turned(at("s0000002", "xy", &[center]), "w0000002"),
                hole("k0000001", "p0000001", "s0000002", "100", NONE, THROUGH),
            ],
        ),
    ];
    let mut wrong = Vec::new();
    for (what, tail) in ways {
        let model = built(&[tube_made(made), tail].concat());
        say(&format!("{made:?}, x {x}, {what}"), &model, "k0000001");
        let right = match model.outcome(&super::rebuilt::id("k0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => built
                .summary()
                .is_some_and(|s| s.valid && (s.volume / CUT - 1.0).abs() < 1e-3),
            _ => false,
        };
        if !right {
            wrong.push(what);
        }
    }
    assert!(wrong.is_empty(), "{made:?}, x {x}: {wrong:?}");
}

#[test]
fn a_slanted_hole_drawn_along_x_cuts_a_ring_as_integrated() {
    assert_cut_from(Made::Ring, "+x", [0.0, 50.0]);
}

#[test]
fn a_slanted_hole_drawn_along_y_cuts_a_ring_as_integrated() {
    assert_cut_from(Made::Ring, "+y", [50.0, 0.0]);
}

#[test]
fn a_slanted_hole_drawn_against_x_cuts_a_ring_as_integrated() {
    assert_cut_from(Made::Ring, "-x", [0.0, -50.0]);
}

#[test]
fn a_slanted_hole_drawn_against_y_cuts_a_ring_as_integrated() {
    assert_cut_from(Made::Ring, "-y", [-50.0, 0.0]);
}

#[test]
fn a_slanted_hole_drawn_along_x_cuts_a_tube_bored_by_a_pocket_as_integrated() {
    assert_cut_from(Made::Pocketed, "+x", [0.0, 50.0]);
}

#[test]
fn a_slanted_hole_drawn_along_y_cuts_a_tube_bored_by_a_pocket_as_integrated() {
    assert_cut_from(Made::Pocketed, "+y", [50.0, 0.0]);
}

#[test]
fn a_slanted_hole_drawn_against_x_cuts_a_tube_bored_by_a_pocket_as_integrated() {
    assert_cut_from(Made::Pocketed, "-x", [0.0, -50.0]);
}

#[test]
fn a_slanted_hole_drawn_against_y_cuts_a_tube_bored_by_a_pocket_as_integrated() {
    assert_cut_from(Made::Pocketed, "-y", [-50.0, 0.0]);
}

#[test]
fn a_slanted_hole_drawn_along_x_cuts_a_tube_bored_by_a_hole_as_integrated() {
    assert_cut_from(Made::Drilled, "+x", [0.0, 50.0]);
}

#[test]
fn a_slanted_hole_drawn_along_y_cuts_a_tube_bored_by_a_hole_as_integrated() {
    assert_cut_from(Made::Drilled, "+y", [50.0, 0.0]);
}

#[test]
fn a_slanted_hole_drawn_against_x_cuts_a_tube_bored_by_a_hole_as_integrated() {
    assert_cut_from(Made::Drilled, "-x", [0.0, -50.0]);
}

#[test]
fn a_slanted_hole_drawn_against_y_cuts_a_tube_bored_by_a_hole_as_integrated() {
    assert_cut_from(Made::Drilled, "-y", [-50.0, 0.0]);
}
