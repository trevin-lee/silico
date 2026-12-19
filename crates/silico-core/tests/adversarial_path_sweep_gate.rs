//! Break-it for the sweep's gate (the sweep arms of `document::validate`, `chain`, and
//! `suppression`): paths a confused agent or a corrupted file writes. The gate reads no
//! chain (a branch, pieces: the rebuild's, M6.S4's review), nor whether a path has a curve
//! that isn't construction (the rebuild's too, Fable's ruling FQ1b), so every expectation
//! here is that it takes them.

use std::time::Duration;

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::document::{chain, read, validate};

use super::path_sweeps::{arc, line_as, path_sweep, point};
use super::sweeps::{checked_document, document, empty_sketch, id, sketch_of};
use super::within::spending;

fn sweep(id: &str, path: &str) -> String {
    path_sweep(id, "sweep", None, "s0000001", path, "follow")
}

/// The profile s0000001 (empty: the gate reads none of it), the path s0000002 on XZ of
/// these elements, and the sweep e0000001 along it.
fn along(points: &[String], lines: &[String], arcs: &[String]) -> Vec<String> {
    vec![
        empty_sketch("s0000001", "Profile", "xy"),
        sketch_of("s0000002", "xz", points, lines, &[], arcs),
        sweep("e0000001", "s0000002"),
    ]
}

/// Every problem the gate finds in these features.
fn problems(features: &[String]) -> Vec<silico_core::Error> {
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let doc = read(document(&texts).as_bytes()).unwrap();
    match validate(&doc) {
        Ok(()) => Vec::new(),
        Err(invalid) => invalid.errors().to_vec(),
    }
}

/// The ID of the `n`th of a kind: `p0000012`, all digits, as Crockford's base32 allows.
fn nth(prefix: char, n: usize) -> String {
    format!("{prefix}{n:07}")
}

// --- Degenerate curves the sketch's text allows ----------------------------------------

#[test]
fn a_path_line_from_a_point_to_itself_is_refused_naming_the_line() {
    // One line na000001 from pa000001 to pa000001: a curve whose two ends are one point.
    // Read by the gate's count, its point is two curve ends of one curve (no branch, no
    // end), so the path is one closed piece. It's no path at all: something must refuse it,
    // at the gate or in the sketch's own checks, naming the line.
    let features = along(
        &[point("pa000001", 0.0, 0.0)],
        &[line_as("na000001", "pa000001", "pa000001", false)],
        &[],
    );
    let problems = problems(&features);
    assert!(
        problems.iter().any(|e| e.code() == ErrorCode::InvalidInput
            && e.elements().iter().any(|el| el.contains("na000001"))),
        "a zero-length line from a point to itself was let through as a closed path: {problems:#?}"
    );
}

#[test]
fn a_path_arc_whose_start_is_its_end_is_refused_naming_the_arc() {
    // An arc from pa000002 back to pa000002 about pa000001: a closed loop of one curve by
    // its text, of no sweep (or of a whole turn) by its numbers.
    let features = along(
        &[point("pa000001", -10.0, 0.0), point("pa000002", 0.0, 0.0)],
        &[],
        &[arc("aa000001", "pa000001", "pa000002", "pa000002")],
    );
    let problems = problems(&features);
    assert!(
        problems.iter().any(|e| e.code() == ErrorCode::InvalidInput
            && e.elements().iter().any(|el| el.contains("aa000001"))),
        "an arc from a point back to itself was let through as a closed path: {problems:#?}"
    );
}

#[test]
fn a_path_line_of_no_length_between_two_points_is_refused_by_its_sketch() {
    // Up 20, then na000003 from pa000002 to pa000006, both at (0, 20), then on up 20: a
    // chain by its text, one curve of it of no length. The sketch's own check refuses the
    // line, naming it and its two points.
    let features = along(
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000006", 0.0, 20.0),
            point("pa000004", 0.0, 40.0),
        ],
        &[
            line_as("na000001", "pa000001", "pa000002", false),
            line_as("na000003", "pa000002", "pa000006", false),
            line_as("na000002", "pa000006", "pa000004", false),
        ],
        &[],
    );
    let problems = problems(&features);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert_eq!(problems[0].feature(), Some("s0000002"));
    assert_eq!(problems[0].elements(), ["pa000002", "pa000006", "na000003"]);
}

// --- What the gate reads of a path: its curves, construction or not -----------------

fn graphs() -> impl Strategy<Value = (usize, Vec<(usize, usize, bool)>, Vec<usize>)> {
    (2usize..10).prop_flat_map(|n| {
        let edge = (0..n, 0..n, prop::bool::weighted(0.2))
            .prop_filter("distinct ends", |(a, b, _)| a != b);
        prop::collection::vec(edge, 1..14).prop_flat_map(move |lines| {
            let order: Vec<usize> = (0..lines.len()).collect();
            (Just(n), Just(lines), Just(order).prop_shuffle())
        })
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    /// Lines between random points of a circle (no two at one place, none of zero length),
    /// some construction, written in a random order, branching and in pieces as they fall:
    /// the gate takes every one, those of construction alone too.
    #[test]
    fn the_gate_refuses_a_path_for_nothing_of_its_chain_nor_for_having_no_curve(
        (n, lines, order) in graphs()
    ) {
        let points: Vec<String> = (0..n)
            .map(|p| {
                let t = p as f64 * std::f64::consts::TAU / n as f64;
                point(&nth('p', p), 10.0 * libm::cos(t), 10.0 + 10.0 * libm::sin(t))
            })
            .collect();
        let written: Vec<String> = order
            .iter()
            .map(|&c| {
                let (a, b, construction) = lines[c];
                line_as(&nth('n', c), &nth('p', a), &nth('p', b), construction)
            })
            .collect();
        let problems = problems(&along(&points, &written, &[]));
        prop_assert!(problems.is_empty(), "{:#?}", problems);
    }
}

// --- Cost --------------------------------------------------------------------------------

/// A path of `n` lines that share no point: `n` pieces of two ends each.
fn scattered(n: usize) -> silico_core::document::Document {
    let (mut points, mut lines) = (Vec::with_capacity(2 * n), Vec::with_capacity(n));
    for k in 0..n {
        let x = k as f64;
        points.push(point(&nth('p', 2 * k), x, 1.0));
        points.push(point(&nth('p', 2 * k + 1), x, 2.0));
        lines.push(line_as(
            &nth('n', k),
            &nth('p', 2 * k),
            &nth('p', 2 * k + 1),
            false,
        ));
    }
    let features = along(&points, &lines, &[]);
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    read(document(&texts).as_bytes()).unwrap()
}

/// The least of three validations' CPU times on their thread, each taking the path.
fn validating(doc: silico_core::document::Document) -> Duration {
    spending(Duration::from_secs(600), move || {
        (0..3)
            .map(|_| {
                let start = cpu_time::ThreadTime::now();
                // Refused for its unknowns, past the sketch solver's 1,024, but read whole.
                assert!(validate(&doc).is_err());
                start.elapsed()
            })
            .min()
            .unwrap()
    })
    .0
}

#[test]
fn a_path_of_many_pieces_is_checked_promptly() {
    // Break-it, M6.S4: the gate named each piece's ends by scanning every point of the path
    // for each piece, so a path of n pieces cost n × 2n steps, four times the lines taking
    // sixteen times as long (0.78 s for 4,000 and 12.3 s for 16,000 on the CI VM's debug
    // build). The gate reads no chain now (the review moved it to the rebuild), but every
    // edit and `check` still reads the path's sketch, all of it, even one past the sketch
    // solver's 1,024 unknowns, which it refuses for them: linear (or n log n) work takes about
    // 4 times as long for 4 times the lines; the bound, 8, is halfway (by ratio) between
    // that and the quadratic 16. Measured in the thread's CPU time, which a loaded machine
    // doesn't change.
    let t_small = validating(scattered(4_000));
    let t_large = validating(scattered(16_000));
    let ratio = t_large.as_secs_f64() / t_small.as_secs_f64().max(1e-9);
    assert!(
        ratio < 8.0,
        "4 × the pieces took {ratio:.1} × as long ({t_small:?} then {t_large:?})"
    );
}

// --- Moves ---------------------------------------------------------------------------------

#[test]
fn the_path_moved_after_its_sweep_is_refused_naming_the_sweep() {
    // The profile, the path (one line up z from the origin), another sketch, and the sweep.
    let features = [
        empty_sketch("s0000001", "Profile", "xy"),
        sketch_of(
            "s0000002",
            "xz",
            &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 20.0)],
            &[line_as("na000001", "pa000001", "pa000002", false)],
            &[],
            &[],
        ),
        sweep("e0000001", "s0000002"),
        empty_sketch("s0000003", "Other", "yz"),
    ];
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let checked = checked_document(&texts);
    // To the end, past its sweep.
    let refused = chain::move_feature(&checked, &id("s0000002"), None).unwrap_err();
    assert_eq!(refused.code(), ErrorCode::InvalidInput, "{refused:?}");
    assert!(
        refused.message().contains("e0000001"),
        "the move names its sweep: {refused:?}"
    );
    // Before the profile: still before its sweep, so it moves.
    let moved = chain::move_feature(&checked, &id("s0000002"), Some(&id("s0000001"))).unwrap();
    assert_eq!((moved.from, moved.to), (1, 0));
    // The sweep to the end, after the other sketch: still after its path.
    let moved = chain::move_feature(&checked, &id("e0000001"), None).unwrap();
    assert_eq!((moved.from, moved.to), (2, 3));
}

#[test]
fn a_fuse_moved_past_a_fillet_naming_its_sweeps_edge_is_refused_by_the_lineage_rule() {
    // A sweep's path is its users' lineage too, as a loft's sections are: a fillet naming the
    // sweep's edge by its profile's vertex and its path's arc holds the fuse that brings the
    // sweep in where it is (as naming-scheme-11.silico names the edge).
    let block = r#"{"id": "b0000001", "type": "box", "v": 1, "name": "Block", "position": [-50, -50, -10], "length": 100, "width": 100, "height": 10}"#;
    let fuse = r#"{"id": "j0000001", "type": "fuse", "v": 1, "name": "Fuse", "base": "b0000001", "tool": "e0000001"}"#;
    let fillet = r#"{"id": "r0000001", "type": "fillet", "v": 1, "name": "Round", "base": "j0000001", "edges": ["e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.ab000001)"], "radius": 0.25}"#;
    let features = [
        block.to_owned(),
        empty_sketch("s0000001", "Profile", "xy"),
        empty_sketch("s0000002", "Path", "xz"),
        sweep("e0000001", "s0000002"),
        fuse.to_owned(),
        fillet.to_owned(),
    ];
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let error = chain::move_feature(&checked_document(&texts), &id("j0000001"), None).unwrap_err();
    assert_eq!(
        error.message(),
        "r0000001 names elements of e0000001, which its base would no longer be built from once j0000001 moves there"
    );
}
