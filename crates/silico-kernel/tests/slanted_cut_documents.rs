//! The slanted hole of `slanted_cut.rs` as documents make it (docs/ports/booleans.md, "Known
//! wrong results"): the tube padded from a ring, or a disc padded and bored by a pocket or a
//! hole, and the slanted hole drawn on a plane turned 13° about y, its sketch's x along each of
//! the four axes it can follow. Each is right to its volume by hand (`common/slanted.rs`), but
//! for the tube bored by a pocket and the sketch along +y, where OCCT's one known wrong answer
//! is taken too.

use super::holes::{NONE, at, hole, through};
use super::pattern_docs::{published, summary};
use super::plane_docs::{angled, offset, on_plane};
use super::rebuilt::{HANG, engine};
use super::slanted::miss;
use super::sweeps::{circles, pad, pocket};

use silico_kernel::BooleanOp;

fn symmetric(length: &str) -> String {
    format!(r#"{{"type": "symmetric", "length": {length}}}"#)
}

/// `sketch`, drawn on xy, moved onto the plane feature `on`, its x following `x`.
fn on(sketch: &str, on: &str, x: &str) -> String {
    let plane = format!(r#""plane": {}"#, on_plane(on, x, false));
    let moved = sketch.replace(r#""plane": "xy""#, &plane);
    assert_ne!(moved, sketch, "a sketch on xy");
    moved
}

/// The tube padded from a ring: `p0000001`.
fn ring() -> Vec<String> {
    let walls = [([0.0, 0.0], 75.0), ([0.0, 0.0], 65.0)];
    vec![
        circles("s0000001", "xy", &walls),
        pad("p0000001", None, "s0000001", &symmetric("1000")),
    ]
}

/// The disc the other two tubes are bored through: `p0000003`.
fn disc() -> Vec<String> {
    vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 75.0)]),
        pad("p0000003", None, "s0000001", &symmetric("1000")),
    ]
}

/// The tube bored by a pocket: `p0000001`.
fn pocketed() -> Vec<String> {
    let mut features = disc();
    features.push(circles("s0000003", "xy", &[([0.0, 0.0], 65.0)]));
    let extent = symmetric("1200");
    features.push(pocket("p0000001", "p0000003", "s0000003", &extent));
    features
}

/// The tube bored by a hole from above it: `p0000001`.
fn drilled() -> Vec<String> {
    let mut features = disc();
    features.push(offset("w0000003", "xy", "700"));
    let point = at("s0000003", "xy", &[[0.0, 0.0]]);
    features.push(on(&point, "w0000003", "+x"));
    let all = through(false);
    features.push(hole("p0000001", "p0000003", "s0000003", "130", NONE, &all));
    features
}

/// The slanted hole `k0000001` through `p0000001`, its sketch's x along `x` and its centre at
/// `center`, made each way a document can: from the leaning plane `w0000001` through the tube's
/// middle, or from `w0000002`, 700 up its normal and clear of the tube.
fn ways(x: &str, center: [f64; 2]) -> [(&'static str, Vec<String>); 5] {
    let round = circles("s0000002", "xy", &[(center, 50.0)]);
    let middle = on(&round, "w0000001", x);
    let above = on(&round, "w0000002", x);
    let point = on(&at("s0000002", "xy", &[center]), "w0000002", x);
    let pocket = |extent: &str| pocket("k0000001", "p0000001", "s0000002", extent);
    let all = through(false);
    [
        (
            "a hole through all",
            vec![
                point,
                hole("k0000001", "p0000001", "s0000002", "100", NONE, &all),
            ],
        ),
        (
            "a symmetric pocket 4000 long",
            vec![middle.clone(), pocket(&symmetric("4000"))],
        ),
        (
            "a symmetric pocket 1200 long",
            vec![middle.clone(), pocket(&symmetric("1200"))],
        ),
        ("a pocket through all", vec![above, pocket(&all)]),
        (
            "a cut by a pad",
            vec![
                middle,
                pad("p0000002", None, "s0000002", &symmetric("4000")),
                r#"{"id": "k0000001", "type": "cut", "v": 1, "name": "Hole", "base": "p0000001", "tool": "p0000002"}"#
                    .to_owned(),
            ],
        ),
    ]
}

/// The axes the hole's sketch can follow, and the hole's centre on it, at (0, 50, 0).
const AXES: [(&str, [f64; 2]); 4] = [
    ("+x", [0.0, 50.0]),
    ("+y", [50.0, 0.0]),
    ("-x", [0.0, -50.0]),
    ("-y", [-50.0, 0.0]),
];

/// What `tube` less the slanted hole, its sketch along `x`, misses, made each of the first
/// `count` [`ways`].
fn misses(
    tube: &[String],
    (x, center): (&str, [f64; 2]),
    count: usize,
    known: bool,
) -> Vec<String> {
    let planes = [
        angled("w0000001", "xy", "y", "13"),
        offset("w0000002", "w0000001", "700"),
    ];
    let engine = engine();
    ways(x, center)
        .into_iter()
        .take(count)
        .filter_map(|(way, tail)| {
            let model = published(&engine, &[tube, &planes[..], &tail[..]].concat(), HANG);
            let what = format!("{way}, x along {x}");
            miss(
                &what,
                &summary(&model, "k0000001"),
                BooleanOp::Cut,
                0.0,
                known,
            )
        })
        .collect()
}

#[test]
fn a_slanted_hole_cuts_a_padded_ring_as_by_hand_whichever_axis_its_sketch_follows() {
    let missed: Vec<String> = AXES
        .into_iter()
        .flat_map(|axis| misses(&ring(), axis, 2, false))
        .collect();
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

#[test]
fn a_slanted_hole_cuts_a_tube_bored_by_a_hole_as_by_hand_whichever_axis_its_sketch_follows() {
    let missed: Vec<String> = AXES
        .into_iter()
        .flat_map(|axis| misses(&drilled(), axis, 2, false))
        .collect();
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

#[test]
fn a_slanted_hole_cuts_a_tube_bored_by_a_pocket_as_by_hand_or_as_occts_known_wrong_answer() {
    // Known wrong with the sketch along +y, made each way, and right along the other three.
    let missed: Vec<String> = AXES
        .into_iter()
        .flat_map(|axis| misses(&pocketed(), axis, 5, axis.0 == "+y"))
        .collect();
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}
