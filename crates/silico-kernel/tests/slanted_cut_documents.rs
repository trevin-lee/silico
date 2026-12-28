//! The slanted hole of `slanted_cut.rs`, drawn as a document: a ring sketched on xy padded
//! 500 each way, a plane turned 13° about y, a circle of radius 50 at (0, 50) on it, and the
//! hole made each way a document can: a symmetric pocket (long and just long enough), a
//! pocket through all from a plane clear of the tube, and a cut by a pad. The right volume is
//! that file's, integrated by no kernel, and held to its thousandth.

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
