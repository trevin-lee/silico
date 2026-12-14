//! Break-it for the sweep's gate (`silico_core::path::gate_refusals`, the sweep arms of
//! `document::validate`, `chain`, and `suppression`): paths a confused agent or a corrupted
//! file writes. Every expected refusal is worked from the sketch's text by the test's own
//! reading of it (a breadth-first walk of the curves through the points they share), never
//! by the code under test.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::document::{chain, read, validate};

use super::sweeps::{checked_document, document, empty_sketch, id, sketch_of};
use super::within::within;

fn point(id: &str, x: f64, y: f64) -> String {
    format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
}

fn line(id: &str, from: &str, to: &str, construction: bool) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": {construction}}}"#)
}

fn arc(id: &str, center: &str, start: &str, end: &str) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
    )
}

fn sweep(id: &str, path: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sweep", "v": 1, "name": "Sweep", "sketch": "s0000001", "path": "{path}", "orientation": "follow"}}"#
    )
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
        &[line("na000001", "pa000001", "pa000001", false)],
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
            line("na000001", "pa000001", "pa000002", false),
            line("na000003", "pa000002", "pa000006", false),
            line("na000002", "pa000006", "pa000004", false),
        ],
        &[],
    );
    let problems = problems(&features);
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert_eq!(problems[0].feature(), Some("s0000002"));
    assert_eq!(problems[0].elements(), ["pa000002", "pa000006", "na000003"]);
}

// --- Listing past the cap ---------------------------------------------------------------

#[test]
fn a_hundred_and_fifty_branches_list_a_hundred_and_count_all_of_them() {
    // 150 stars, each three lines from a centre c_k to three tips: 150 branch points, 150
    // pieces of three ends each (450 ends).
    let (mut points, mut lines) = (Vec::new(), Vec::new());
    for k in 0..150 {
        let x = k as f64 * 10.0;
        let centre = nth('p', 4 * k);
        points.push(point(&centre, x, 5.0));
        for t in 1..=3 {
            let tip = nth('p', 4 * k + t);
            points.push(point(&tip, x + t as f64, 8.0));
            lines.push(line(&nth('n', 3 * k + t), &centre, &tip, false));
        }
    }
    let problems = problems(&along(&points, &lines, &[]));
    let path: Vec<_> = problems
        .iter()
        .filter(|e| e.parameter() == Some("path"))
        .collect();
    assert_eq!(path.len(), 2, "{path:#?}");
    let branches = path[0];
    assert_eq!(branches.elements().len(), 100);
    assert_eq!(branches.elements_total(), 150);
    assert_eq!(
        branches.elements()[0],
        format!("s0000002.sketch.Vertex.{}", nth('p', 0))
    );
    assert_eq!(
        branches.elements()[99],
        format!("s0000002.sketch.Vertex.{}", nth('p', 4 * 99))
    );
    assert!(
        branches
            .message()
            .ends_with("where three or more curves meet: a path is one chain of curves")
            && branches.message().contains(", and 50 more,"),
        "{}",
        branches.message()
    );
    let pieces = path[1];
    assert!(
        pieces.message().contains("is in 150 pieces"),
        "{}",
        pieces.message()
    );
    assert_eq!(pieces.elements().len(), 100);
    assert_eq!(pieces.elements_total(), 450);
}

// --- The gate's reading, against the test's own ------------------------------------------

/// What the test expects of a path of `lines` (each `(from, to, construction)` by point
/// index) among `n` points: the branch points' IDs, then each piece's elements, by the
/// test's own walk.
fn expected(n: usize, lines: &[(usize, usize, bool)]) -> (Vec<String>, Vec<Vec<String>>) {
    let profile: Vec<(usize, usize, usize)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.2)
        .map(|(c, l)| (c, l.0, l.1))
        .collect();
    let mut degree = vec![0usize; n];
    for &(_, a, b) in &profile {
        degree[a] += 1;
        degree[b] += 1;
    }
    let branches: Vec<String> = (0..n)
        .filter(|&p| degree[p] >= 3)
        .map(|p| format!("s0000002.sketch.Vertex.{}", nth('p', p)))
        .collect();
    // Breadth first from each curve not yet seen, in ID order (the line's index is its ID's
    // order: n0000000, n0000001, ...).
    let mut seen = vec![false; lines.len()];
    let mut pieces = Vec::new();
    for &(c0, _, _) in &profile {
        if seen[c0] {
            continue;
        }
        let mut queue = vec![c0];
        seen[c0] = true;
        let mut curves = BTreeSet::new();
        let mut points = BTreeSet::new();
        while let Some(c) = queue.pop() {
            curves.insert(c);
            let (_, a, b) = profile.iter().find(|l| l.0 == c).copied().unwrap();
            for p in [a, b] {
                points.insert(p);
                for &(d, x, y) in &profile {
                    if !seen[d] && (x == p || y == p) {
                        seen[d] = true;
                        queue.push(d);
                    }
                }
            }
        }
        let ends: Vec<String> = points
            .iter()
            .filter(|&&p| degree[p] == 1)
            .map(|&p| format!("s0000002.sketch.Vertex.{}", nth('p', p)))
            .collect();
        pieces.push(if ends.is_empty() {
            vec![format!(
                "s0000002.sketch.Edge.{}",
                nth('n', *curves.iter().next().unwrap())
            )]
        } else {
            ends
        });
    }
    (branches, pieces)
}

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
    /// some construction, written in a random order: the gate's branches and pieces are the
    /// test's own walk's, element for element, whatever order the file writes them in.
    #[test]
    fn the_gates_branches_and_pieces_are_a_walks_of_the_same_text(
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
                line(&nth('n', c), &nth('p', a), &nth('p', b), construction)
            })
            .collect();
        let problems = problems(&along(&points, &written, &[]));
        let got: Vec<&silico_core::Error> =
            problems.iter().filter(|e| e.parameter() == Some("path")).collect();
        // Nothing but the path is refused (the sketch's own checks pass any such lines).
        prop_assert_eq!(got.len(), problems.len(), "{:#?}", problems);
        let (branches, pieces) = expected(n, &lines);
        let mut want: Vec<(String, Vec<String>)> = Vec::new();
        if lines.iter().all(|l| l.2) {
            want.push(("has no curve but construction".to_owned(), Vec::new()));
        } else {
            if !branches.is_empty() {
                want.push(("branches at point".to_owned(), branches));
            }
            if pieces.len() > 1 {
                want.push((
                    format!("is in {} pieces", pieces.len()),
                    pieces.into_iter().flatten().collect(),
                ));
            }
        }
        prop_assert_eq!(got.len(), want.len(), "{:#?} against {:#?}", got, want);
        for (e, (words, elements)) in got.iter().zip(&want) {
            prop_assert_eq!(e.code(), ErrorCode::InvalidInput);
            prop_assert_eq!(e.feature(), Some("e0000001"));
            prop_assert!(e.message().contains(words.as_str()), "{} against {}", e.message(), words);
            prop_assert_eq!(e.elements(), elements.as_slice());
            prop_assert_eq!(e.elements_total(), elements.len() as u64);
            prop_assert!(e.suggestion().is_some());
        }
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
        lines.push(line(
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

/// The least of three validations' times.
fn validating(doc: &silico_core::document::Document) -> Duration {
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let refused = validate(doc).unwrap_err();
            std::hint::black_box(refused);
            start.elapsed()
        })
        .min()
        .unwrap()
}

#[test]
fn a_path_of_many_pieces_is_checked_in_time_linear_in_its_curves() {
    // Break-it, M6.S4: the gate named each piece's ends by scanning every point of the path
    // for each piece, so a path of n pieces cost n × 2n steps, four times the lines taking
    // sixteen times as long (0.78 s for 4,000 and 12.3 s for 16,000 on the CI VM's debug
    // build). A 16 MB document holds some 80,000 such lines, and every edit and `check`
    // runs the gate. Linear (or n log n) work takes about 4 times as long for 4 times the
    // lines; the bound, 8, is halfway (by ratio) between that and the quadratic 16.
    let (small, large) = (scattered(4_000), scattered(16_000));
    let (t_small, t_large) = within(Duration::from_secs(300), move || {
        // Warm the allocator and the pages once.
        let _ = validate(&small);
        (validating(&small), validating(&large))
    });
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
            &[line("na000001", "pa000001", "pa000002", false)],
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
fn a_sweeps_path_naming_a_feature_twice_over_is_refused_once_per_problem() {
    // Two sweeps along the same branched path: each refused at its own `path`, the same
    // points named in each, none refused twice.
    let points = [
        point("pa000001", 0.0, 0.0),
        point("pa000002", 0.0, 10.0),
        point("pa000003", 5.0, 15.0),
        point("pa000004", -5.0, 15.0),
    ];
    let lines = [
        line("na000001", "pa000001", "pa000002", false),
        line("na000002", "pa000002", "pa000003", false),
        line("na000003", "pa000002", "pa000004", false),
    ];
    let mut features = along(&points, &lines, &[]);
    features.push(sweep("e0000002", "s0000002"));
    let problems = problems(&features);
    let by_feature: BTreeMap<_, Vec<_>> = problems.iter().fold(BTreeMap::new(), |mut by, e| {
        by.entry(e.feature().map(str::to_owned))
            .or_insert_with(Vec::new)
            .push(e.elements().to_vec());
        by
    });
    let branch = vec!["s0000002.sketch.Vertex.pa000002".to_owned()];
    assert_eq!(
        by_feature,
        BTreeMap::from([
            (Some("e0000001".to_owned()), vec![branch.clone()]),
            (Some("e0000002".to_owned()), vec![branch]),
        ])
    );
}
