//! How many of a sketch's equations repeat what the others fix, which an edit that writes
//! geometry is judged by (#843, docs/ports/sketch-edit.md, decision 10), counted on PlaneGCS for
//! small sketches worked by hand: the equations each constraint states, less the freedoms they
//! take from the geometry. A count, so it's the same whichever way the constraints' IDs sort,
//! where which of them PlaneGCS flags isn't.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::fixture::{arc, circle, document, fields, line, point};

use std::path::Path;

use silico_core::document::{Operation, Sketch, read};
use silico_core::sketch::{SketchWorker, Translation};
use silico_core::sketch_judge::{Judged, severity};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-sketch-worker");

/// A sketch as drawn, from its lists' JSON, not through the gate, which takes no `on` beside a
/// `tangent_on` of one point and curve.
fn sketch(points: &[String], lines: &str, circles: &str, arcs: &str, constraints: &str) -> Sketch {
    let text = document(&fields(
        &points.join(", "),
        lines,
        circles,
        arcs,
        constraints,
    ));
    let document = read(text.as_bytes()).unwrap();
    let Operation::Sketch(sketch) = &document.features[0].operation else {
        panic!("not a sketch")
    };
    sketch.clone()
}

/// The constraints `types`, each a type and its other fields as JSON, with IDs that sort in
/// their order, or, `turned`, the other way.
fn constraints(types: &[&str], turned: bool) -> String {
    let id = |i: usize| if turned { types.len() - i } else { i };
    let all = types.iter().enumerate();
    let all = all.map(|(i, c)| format!(r#"{{"id": "k{:07}", {c}}}"#, id(i)));
    all.collect::<Vec<_>>().join(", ")
}

/// The count of `sketch`'s solve, and its kind ([`severity`]).
fn counted(sketch: &Sketch, worker: &mut SketchWorker) -> (Option<i64>, u8) {
    let translation = Translation::new(sketch).unwrap();
    let answer = translation.solve(worker).unwrap();
    let judged = Judged::read(&translation, &answer, worker).unwrap();
    (judged.repeats, severity(&judged))
}

const LEVEL: &str = r#""type": "horizontal", "line": "a0000000""#;
const LEVEL_ENDS: &str = r#""type": "horizontal_points", "a": "p0000000", "b": "p0000001""#;
const TEN_LONG: &str = r#""type": "length", "line": "a0000000", "value": 10, "driving": true"#;
const TWELVE_LONG: &str = r#""type": "length", "line": "a0000000", "value": 12, "driving": true"#;
const MEASURED: &str = r#""type": "length", "line": "a0000000", "value": 10, "driving": false"#;
const START_ACROSS: &str =
    r#""type": "distance_x", "a": "origin", "b": "p0000000", "value": 2, "driving": true"#;
const START_UP: &str =
    r#""type": "distance_y", "a": "origin", "b": "p0000000", "value": 3, "driving": true"#;

#[test]
fn a_lines_repeats_are_the_equations_past_its_four_freedoms_or_past_what_they_fix() {
    // One line, 10 long and level, from (2, 3): four freedoms. Its length, its level, its
    // start's x, and its start's y are an equation each, and independent, so any of them once
    // repeats nothing; and a reference dimension states none.
    let mut worker = SketchWorker::start_worker(Path::new(WORKER)).unwrap();
    let points = [point("p0000000", 2.0, 3.0), point("p0000001", 12.0, 3.0)];
    let fixed = [LEVEL, TEN_LONG, START_ACROSS, START_UP];
    for (types, count, kind) in [
        (vec![], 0, 0),
        (vec![LEVEL], 0, 0),
        (vec![LEVEL, MEASURED, TEN_LONG], 0, 0),
        (fixed.to_vec(), 0, 0),
        // Level twice, and three times, said two ways.
        (vec![LEVEL, LEVEL_ENDS], 1, 0),
        (vec![LEVEL, LEVEL_ENDS, LEVEL], 2, 0),
        // All fixed, then every one of them again: 8 equations on 4 freedoms.
        ([fixed, fixed].concat(), 4, 0),
        // 10 long and 12 long can't both hold, and the second is no more freedom taken: one
        // equation over, the sketch in conflict (2), or, with nothing left free, over-constrained
        // (3).
        (vec![TEN_LONG, TWELVE_LONG], 1, 2),
        ([&fixed[..], &[TWELVE_LONG]].concat(), 1, 3),
    ] {
        for turned in [false, true] {
            let drawn = sketch(
                &points,
                &line("a0000000", "p0000000", "p0000001"),
                "",
                "",
                &constraints(&types, turned),
            );
            assert_eq!(
                counted(&drawn, &mut worker),
                (Some(count), kind),
                "{turned}: {types:?}"
            );
        }
    }
}

#[test]
fn two_arcs_of_one_circle_repeat_only_what_a_constraint_says_again() {
    // A circle about (20, 20), 5 across its radius, split at its sides: two arcs that share
    // their centre and both ends. Eight equations of PlaneGCS's own, each arc's ends on its
    // circle at its angles, and one follows from the rest: the second arc's radius is the
    // first's, by the ends they share. Nobody stated it, so it isn't counted; `equal` then says
    // it, and a second `radius` says the first again.
    let mut worker = SketchWorker::start_worker(Path::new(WORKER)).unwrap();
    let points = [
        point("p0000000", 25.0, 20.0),
        point("p0000001", 15.0, 20.0),
        point("q0000000", 20.0, 20.0),
        point("p0000002", 0.0, 0.0),
        point("p0000003", 40.0, 0.0),
    ];
    let arcs = [
        arc("r0000000", "q0000000", "p0000000", "p0000001"),
        arc("r0000001", "q0000000", "p0000001", "p0000000"),
    ]
    .join(", ");
    let radius =
        |arc: &str| format!(r#""type": "radius", "curve": "{arc}", "value": 5, "driving": true"#);
    let (first, second) = (radius("r0000000"), radius("r0000001"));
    let equal = r#""type": "equal", "a": "r0000000", "b": "r0000001""#;
    for (types, count) in [
        (vec![], 0),
        (vec![first.as_str()], 0),
        (vec![equal], 1),
        (vec![first.as_str(), second.as_str()], 1),
        (vec![first.as_str(), second.as_str(), equal], 2),
        // Beside a line level twice, that one alone.
        (vec![LEVEL, LEVEL], 1),
        (vec![LEVEL, LEVEL, equal], 2),
    ] {
        for turned in [false, true] {
            let drawn = sketch(
                &points,
                &line("a0000000", "p0000002", "p0000003"),
                "",
                &arcs,
                &constraints(&types, turned),
            );
            assert_eq!(
                counted(&drawn, &mut worker),
                (Some(count), 0),
                "{turned}: {types:?}"
            );
        }
    }
}

#[test]
fn a_point_two_tangencies_or_midpoints_hold_on_one_curve_is_counted_once_and_an_on_never() {
    // Line a from (0, 5) and arc r, a quarter turn about (15, 0), both end at p1, (15, 5), on the
    // circle c about (15, 10), radius 5, and tangent there: each `tangent_on` states that p1 is
    // on c and the direction its curve ends in, so two state four equations, three of them
    // different: p1 on c, a's direction, and r's. A file can't say the two tangencies without
    // the fourth, so it isn't counted. An `on` of p1 on c says that alone, and is.
    let mut worker = SketchWorker::start_worker(Path::new(WORKER)).unwrap();
    let points = [
        point("p0000000", 0.0, 5.0),
        point("p0000001", 15.0, 5.0),
        point("p0000002", 20.0, 0.0),
        point("q0000000", 15.0, 0.0),
        point("q0000001", 15.0, 10.0),
        point("p0000003", 25.0, 5.0),
        point("p0000005", 20.0, 10.0),
        point("p0000006", 20.0, 20.0),
    ];
    let lines = [
        line("a0000000", "p0000000", "p0000001"),
        // Up from the circle's right side, (20, 10).
        line("d0000000", "p0000005", "p0000006"),
        // p1 is its middle, from (5, 5) to (25, 5): b's own start is a's middle's place, free.
        line("b0000000", "p0000004", "p0000003"),
    ]
    .join(", ");
    let points = [&points[..], &[point("p0000004", 5.0, 5.0)]].concat();
    let line_on = r#""type": "tangent_on", "a": "a0000000", "at": "p0000001", "b": "c0000000", "direction": "opposite""#;
    let arc_on = r#""type": "tangent_on", "a": "r0000000", "at": "p0000001", "b": "c0000000", "direction": "same""#;
    let on = r#""type": "on", "point": "p0000001", "curve": "c0000000""#;
    let middle = r#""type": "midpoint", "point": "p0000001", "line": "b0000000""#;
    let arc_on_line = r#""type": "tangent_on", "a": "r0000000", "at": "p0000001", "b": "b0000000", "direction": "same""#;
    let on_line = r#""type": "on", "point": "p0000001", "curve": "b0000000""#;
    let d_on = r#""type": "tangent_on", "a": "d0000000", "at": "p0000005", "b": "c0000000", "direction": "same""#;
    for (types, count) in [
        (vec![line_on], 0),
        (vec![line_on, arc_on], 0),
        (vec![line_on, on], 1),
        (vec![line_on, arc_on, on], 1),
        // The same tangency twice: its place counted once, its direction said again.
        (vec![line_on, line_on], 1),
        // p1 the middle of line b is two equations, and on b among them; the arc's end tangent on
        // b states that again, and its own direction. The same middle twice is one more, less the
        // place.
        (vec![middle], 0),
        (vec![middle, arc_on_line], 0),
        (vec![middle, on_line], 1),
        (vec![middle, arc_on_line, on_line], 1),
        (vec![middle, middle], 1),
        // Tangent there three times over: six equations state three, the place said twice
        // more and a's direction again.
        (vec![line_on, arc_on, line_on], 1),
        // On two curves, each its own, or two points on one: nothing said twice, so an `on` is
        // one repeat still.
        (vec![line_on, middle], 0),
        (vec![line_on, middle, on], 1),
        (vec![line_on, d_on], 0),
        (vec![line_on, d_on, on], 1),
    ] {
        for turned in [false, true] {
            let drawn = sketch(
                &points,
                &lines,
                &circle("c0000000", "q0000001", 5.0),
                &arc("r0000000", "q0000000", "p0000002", "p0000001"),
                &constraints(&types, turned),
            );
            assert_eq!(
                counted(&drawn, &mut worker),
                (Some(count), 0),
                "{turned}: {types:?}"
            );
        }
    }
}

#[test]
fn a_symmetric_of_a_lines_ends_about_a_point_counts_as_its_midpoint_does() {
    // Line b from (-10, 0) to (10, 0), c the same line drawn back, m from b's middle, (0, 0), up
    // to (0, 15), and arc r, a quarter turn about (0, 5), starting at the middle, tangent on b.
    // The middle's place is two equations, and the tangency two, "it's on b" in both: rank 3 of
    // 4, counted once. Or b in two pieces, ending at (5, 0), on one line by the `tangent_at`
    // there: then the middle is on the first piece only through that, so it's counted.
    let mut worker = SketchWorker::start_worker(Path::new(WORKER)).unwrap();
    let points = [
        point("p0000000", -10.0, 0.0),
        point("p0000001", 10.0, 0.0),
        point("p0000002", 0.0, 0.0),
        point("p0000003", 5.0, 5.0),
        point("p0000004", 0.0, 15.0),
        point("p0000005", 5.0, 0.0),
        point("q0000000", 0.0, 5.0),
    ];
    let mirror = line("m0000000", "p0000002", "p0000004");
    let whole = [
        line("b0000000", "p0000000", "p0000001"),
        line("c0000000", "p0000001", "p0000000"),
        mirror.clone(),
    ]
    .join(", ");
    let pieces = [
        line("b0000000", "p0000000", "p0000005"),
        line("c0000000", "p0000005", "p0000001"),
        mirror,
    ]
    .join(", ");
    let about_middle =
        r#""type": "symmetric", "a": "p0000000", "b": "p0000001", "about": "p0000002""#;
    let turned_about =
        r#""type": "symmetric", "a": "p0000001", "b": "p0000000", "about": "p0000002""#;
    let about_line =
        r#""type": "symmetric", "a": "p0000000", "b": "p0000001", "about": "m0000000""#;
    let middle = r#""type": "midpoint", "point": "p0000002", "line": "b0000000""#;
    let middle_of_back = r#""type": "midpoint", "point": "p0000002", "line": "c0000000""#;
    let arc_on = r#""type": "tangent_on", "a": "r0000000", "at": "p0000002", "b": "b0000000", "direction": "same""#;
    let on = r#""type": "on", "point": "p0000002", "curve": "b0000000""#;
    let joined = r#""type": "tangent_at", "a": "b0000000", "b": "c0000000", "at": "p0000005", "direction": "same""#;
    for (lines, types, count) in [
        (&whole, vec![middle, arc_on], 0),
        (&whole, vec![about_middle, arc_on], 0),
        (&whole, vec![turned_about, arc_on], 0),
        // Of the line drawn back, whose two ends are b's.
        (&whole, vec![middle_of_back, arc_on], 0),
        // An `on` says the place alone.
        (&whole, vec![about_middle, on], 1),
        (&whole, vec![about_middle, arc_on, on], 1),
        // The middle said twice: its place counted once, how far along again.
        (&whole, vec![about_middle, middle], 1),
        (&whole, vec![about_middle, turned_about], 1),
        // The ends of two lines.
        (&pieces, vec![about_middle, arc_on, joined], 1),
        (&pieces, vec![about_middle, turned_about], 2),
        // About a line: m starts at the middle, so the pair's middle is on it, as `symmetric`
        // about it says too, beside the pair square to it.
        (&whole, vec![middle, about_line], 1),
        (&whole, vec![about_line, about_line], 2),
    ] {
        for turned in [false, true] {
            let drawn = sketch(
                &points,
                lines,
                "",
                &arc("r0000000", "q0000000", "p0000002", "p0000003"),
                &constraints(&types, turned),
            );
            assert_eq!(
                counted(&drawn, &mut worker),
                (Some(count), 0),
                "{turned}: {types:?}, {lines}"
            );
        }
    }
}

#[test]
fn a_line_touching_two_circles_at_an_arcs_end_repeats_twice_and_ending_there_once() {
    // Circle c above line a and d below it, each touching it at s, (20, 0), where arc r starts,
    // held on a and tangent on both circles. As drawn each edge tangency is a double root: s on
    // the circle and on the line say where the line is, as the tangency does, so both repeat.
    // Ending at s, a is tangent on both circles there as r is: eight equations, s on each circle
    // said twice, and of the four directions, a's and r's along c and along d, any one follows
    // from the other three.
    let mut worker = SketchWorker::start_worker(Path::new(WORKER)).unwrap();
    let points = [
        point("p0000000", 0.0, 0.0),
        point("p0000001", 40.0, 0.0),
        point("p0000002", 20.0, 0.0),
        point("p0000003", 17.0, -3.0),
        point("q0000000", 20.0, 5.0),
        point("q0000001", 20.0, -5.0),
        point("q0000002", 20.0, -3.0),
    ];
    let circles = [
        circle("c0000000", "q0000000", 5.0),
        circle("d0000000", "q0000001", 5.0),
    ]
    .join(", ");
    let tangent_on = |a: &str, b: &str, direction: &str| {
        format!(
            r#""type": "tangent_on", "a": "{a}", "at": "p0000002", "b": "{b}", "direction": "{direction}""#
        )
    };
    let tangent = |circle: &str, side: &str| {
        format!(r#""type": "tangent", "a": "{circle}", "b": "a0000000", "side": "{side}""#)
    };
    let arcs_own = [
        tangent_on("r0000000", "c0000000", "opposite"),
        tangent_on("r0000000", "d0000000", "same"),
    ];
    let on = r#""type": "on", "point": "p0000002", "curve": "a0000000""#.to_owned();
    let past = [
        on,
        tangent("c0000000", "left"),
        tangent("d0000000", "right"),
    ];
    let ending = [
        tangent_on("a0000000", "c0000000", "same"),
        tangent_on("a0000000", "d0000000", "opposite"),
    ];
    for (end, lines_own, count) in [("p0000001", &past[..], 2), ("p0000002", &ending[..], 1)] {
        let types: Vec<&str> = arcs_own
            .iter()
            .chain(lines_own)
            .map(String::as_str)
            .collect();
        for turned in [false, true] {
            let drawn = sketch(
                &points,
                &line("a0000000", "p0000000", end),
                &circles,
                &arc("r0000000", "q0000002", "p0000002", "p0000003"),
                &constraints(&types, turned),
            );
            assert_eq!(
                counted(&drawn, &mut worker),
                (Some(count), 0),
                "{turned}: {types:?}"
            );
        }
    }
}
