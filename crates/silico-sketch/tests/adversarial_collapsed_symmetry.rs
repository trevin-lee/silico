//! /break-it on M3.3's collapsed symmetry, through the real sketch worker: a `symmetric`
//! whose two points a solution puts at one place is an invalid result naming it, and one
//! place is within OCCT's 1e-7 mm, not only to the bit (the sketch-edit sweep's
//! `edit_230_466`). Before, a pair left a few ulps apart was solved with every other
//! constraint of its sketch read redundant, some of them, or none, by where rounding left
//! the pair: PlaneGCS scales the symmetry's perpendicular row by one over the line between
//! the two points.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::fixture;

use fixture::point_debug;
use std::path::Path;

use silico_core::ErrorCode;
use silico_core::document::{Checked, ElementId, FeatureId, read};
use silico_core::sketch::{SketchWorker, solve};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-sketch-worker");
const FEATURE: &str = "k7f2qx3m";

fn document(points: &[String], lines: &[&str], arcs: &[&str], constraints: &[&str]) -> Checked {
    let text = format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"features\": [{{\"id\": \"{FEATURE}\", \"type\": \"sketch\", \"v\": 1, \"name\": \"S\", \"plane\": \"xy\", \"points\": [{}], \"lines\": [{}], \"circles\": [], \"arcs\": [{}], \"constraints\": [{}]}}]}}",
        points.join(", "),
        lines.join(", "),
        arcs.join(", "),
        constraints.join(", ")
    );
    Checked::new(read(text.as_bytes()).unwrap())
        .unwrap_or_else(|e| panic!("the gate refused: {:?}", e.errors()))
}

fn worker() -> SketchWorker {
    SketchWorker::start_worker(Path::new(WORKER)).unwrap()
}

/// `edit_230_466` merged and solved, as Silico's solve leaves it, but for p0000030, the
/// symmetric k0000032's `a`, put `offset` from p0000031, its `b`, which lies on the axis
/// n0000005 (y = -10.11) at the end of n0000014, held parallel to it from its end p0000002.
/// By hand, the solve must bring p0000030 onto p0000031: a point on the axis is its own
/// mirror. The two circles of the case, apart from the rest, are left out.
fn merged(offset: [f64; 2]) -> Checked {
    let b = [-4.684998105151869, -10.11];
    document(
        &[
            point_debug("p0000001", -27.649, -10.11),
            point_debug("p0000002", -12.896395499385173, -10.11),
            point_debug("p0000016", -2.1563586117447286, -5.407776769188676),
            point_debug("p0000017", 3.144520384455057, -4.770907184699072),
            point_debug("p0000030", b[0] + offset[0], b[1] + offset[1]),
            point_debug("p0000031", b[0], b[1]),
        ],
        &[
            r#"{"id": "n0000005", "from": "p0000001", "to": "p0000002", "construction": false}"#,
            r#"{"id": "n0000014", "from": "p0000002", "to": "p0000031", "construction": false}"#,
        ],
        &[
            r#"{"id": "a0000018", "center": "p0000016", "start": "p0000031", "end": "p0000017", "construction": false}"#,
        ],
        &[
            r#"{"id": "k0000009", "type": "horizontal", "line": "n0000005"}"#,
            r#"{"id": "k0000011", "type": "distance_x", "a": "origin", "b": "p0000001", "value": -27.649, "driving": true}"#,
            r#"{"id": "k0000012", "type": "distance_y", "a": "origin", "b": "p0000001", "value": -10.11, "driving": true}"#,
            r#"{"id": "k0000015", "type": "parallel", "a": "n0000005", "b": "n0000014"}"#,
            r#"{"id": "k0000019", "type": "radius", "curve": "a0000018", "value": 5.339, "driving": true}"#,
            r#"{"id": "k0000032", "type": "symmetric", "a": "p0000030", "b": "p0000031", "about": "n0000005"}"#,
        ],
    )
}

#[test]
fn a_symmetry_the_solve_brings_together_is_refused_alike_from_any_distance_apart() {
    // From a few ulps to a millimetre apart, across the axis and along it: the solve brings
    // the pair together whatever the start, so each is the collapsed symmetry, named. Before,
    // on main, a stored pair 1e-15 apart across the axis solved with every constraint
    // redundant, 1e-13 apart with some, 1e-11 apart clean, and 1e-7 apart was refused, as
    // the solve happened to land the pair on one place to the bit or not.
    let mut w = worker();
    let feature = FeatureId::new(FEATURE).unwrap();
    for d in [
        1e-15, 3.6e-15, 1e-13, 1e-12, 1e-11, 1e-10, 1e-9, 1e-8, 5e-8, 1e-7, 2e-7, 1e-6, 1e-3, 1.0,
    ] {
        for offset in [[0.0, d], [0.0, -d], [d, 0.0], [-d, 0.0]] {
            let e = match solve(&merged(offset), &feature, &mut w) {
                Ok(s) => panic!("{offset:?}: solved, redundant {:?}", s.redundant),
                Err(e) => e,
            };
            // A pair drawn a few ulps apart along the axis is the drawing's to refuse: its
            // diagnosis, before any solve, already reads the symmetry conflicting, as a pair
            // drawn at one place to the bit is `invalid_input` (the solve can't start from
            // either); from 1e-13 apart on, and across the axis from any distance, the solve
            // runs and its result is the collapse.
            if offset[1] == 0.0 && d < 1e-14 {
                assert_eq!(
                    (e.code(), e.message()),
                    (
                        ErrorCode::OverConstrained,
                        "the sketch's constraints conflict: the ones named can't all hold"
                    ),
                    "{offset:?}"
                );
                assert_eq!(e.elements(), ["k0000032"], "{offset:?}: {e}");
                continue;
            }
            assert_eq!(e.code(), ErrorCode::InvalidResult, "{offset:?}: {e}");
            assert_eq!(e.elements(), ["k0000032"], "{offset:?}: {e}");
            assert_eq!(
                e.message(),
                "the solution puts a symmetry's two points at one place, where the next solve can't measure it",
                "{offset:?}"
            );
        }
    }
}

/// A fixed axis along x from the origin to (10, 0), p0000003 drawn at `a`, held at (5,
/// `held`) where that's some (a dimension: whole nanometres) and free otherwise, and
/// p0000004, drawn at `b`, its mirror about the axis.
fn mirrored_off_a_fixed_axis(held: Option<f64>, a: [f64; 2], b: [f64; 2]) -> Checked {
    let mut constraints = vec![
        r#"{"id": "k0000001", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 0, "driving": true}"#.to_owned(),
        r#"{"id": "k0000002", "type": "distance_y", "a": "origin", "b": "p0000001", "value": 0, "driving": true}"#.to_owned(),
        r#"{"id": "k0000003", "type": "horizontal", "line": "n0000001"}"#.to_owned(),
        r#"{"id": "k0000004", "type": "length", "line": "n0000001", "value": 10, "driving": true}"#.to_owned(),
        r#"{"id": "k0000005", "type": "symmetric", "a": "p0000003", "b": "p0000004", "about": "n0000001"}"#.to_owned(),
    ];
    if let Some(y) = held {
        constraints.push(r#"{"id": "k0000006", "type": "distance_x", "a": "origin", "b": "p0000003", "value": 5, "driving": true}"#.to_owned());
        constraints.push(format!(
            r#"{{"id": "k0000007", "type": "distance_y", "a": "origin", "b": "p0000003", "value": {y:?}, "driving": true}}"#
        ));
    }
    let constraints: Vec<&str> = constraints.iter().map(String::as_str).collect();
    document(
        &[
            point_debug("p0000001", 0.0, 0.0),
            point_debug("p0000002", 10.0, 0.0),
            point_debug("p0000003", a[0], a[1]),
            point_debug("p0000004", b[0], b[1]),
        ],
        &[r#"{"id": "n0000001", "from": "p0000001", "to": "p0000002", "construction": false}"#],
        &[],
        &constraints,
    )
}

fn id(s: &str) -> ElementId {
    ElementId::new(s).unwrap()
}

#[test]
fn a_pair_left_just_past_the_tolerance_apart_solves_and_one_within_it_is_refused() {
    // A dimension is whole nanometres, so only a drawing can put a pair within 1e-7 mm and
    // apart. By hand: p0000003 free, drawn at (5, y), its mirror about y = 0 drawn at (5, -y),
    // so every constraint already holds and the solve leaves them there, 2y apart. At y =
    // 6e-8 they're 1.2e-7 apart, past OCCT's 1e-7: the sketch solves, p0000003's 2 values
    // free (8 unknowns: the axis's 4 by its lock, horizontal, and length; p0000004's 2 by the
    // symmetry), the mirror where it's drawn. At y = 4e-8 they're 8e-8 apart, one place:
    // refused, naming the symmetry. And at 5e-8 exactly, 2 × 5e-8 apart, which is the double
    // nearest 1e-7 (doubling is exact): one place, refused.
    let mut w = worker();
    let feature = FeatureId::new(FEATURE).unwrap();
    let apart = mirrored_off_a_fixed_axis(None, [5.0, 6e-8], [5.0, -6e-8]);
    let solution = solve(&apart, &feature, &mut w).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(solution.dofs, 2);
    assert!(solution.redundant.is_empty(), "{solution:?}");
    assert_eq!(solution.point(&id("p0000004")).unwrap(), [5.0, -6e-8]);
    assert_eq!(5e-8 + 5e-8, 1e-7);
    for y in [4e-8, 5e-8] {
        let together = mirrored_off_a_fixed_axis(None, [5.0, y], [5.0, -y]);
        let e = solve(&together, &feature, &mut w).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidResult, "{y}: {e}");
        assert_eq!(e.elements(), ["k0000005"], "{y}: {e}");
    }
}

#[test]
fn a_pair_drawn_within_the_tolerance_that_the_solve_parts_is_kept() {
    // The rule reads the solution, not the drawing: p0000003 drawn 5e-8 above the axis and
    // its mirror 5e-8 below (1e-7 apart, one place), but held at (5, 3), so the solve takes
    // the two to (5, 3) and (5, -3), 6 apart, and the sketch solves. A pair drawn at one
    // place to the bit is the drawing's refusal, before any solve (`invalid_input`), as it
    // was.
    let mut w = worker();
    let feature = FeatureId::new(FEATURE).unwrap();
    let near = mirrored_off_a_fixed_axis(Some(3.0), [5.0, 5e-8], [5.0, -5e-8]);
    let solution = solve(&near, &feature, &mut w).unwrap_or_else(|e| panic!("{e}"));
    let (a, b) = (
        solution.point(&id("p0000003")).unwrap(),
        solution.point(&id("p0000004")).unwrap(),
    );
    assert!(
        (a[1] - 3.0).abs() <= 1e-10 && (b[1] + 3.0).abs() <= 1e-10,
        "{a:?} {b:?}"
    );
    let same = mirrored_off_a_fixed_axis(Some(3.0), [5.0, 3.0], [5.0, 3.0]);
    let e = solve(&same, &feature, &mut w).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
}
