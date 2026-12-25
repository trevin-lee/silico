//! Hostile inputs for `silico_core::extend` through the sketch worker, from break-it: a
//! line's end its constraints hold, a drag onto a neighbour's far end, a drag that grows a
//! circle or re-measures a reference dimension, and the worker after each refusal.
//! Expected values by hand: where PlaneGCS must put each point, or the gate's verdict.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::fixture::{arc, circle, document, fields, line, point};

use std::path::Path;

use silico_core::ErrorCode;
use silico_core::document::{
    Coordinate, Document, ElementId, Form, Length, Operation, Sketch, read, validate,
};
use silico_core::extend::{By, End, extend, next_crossing};
use silico_core::sketch::{SketchWorker, Translation};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-sketch-worker");

/// The solver meets each constraint to 1e-10; points land within this of where they must.
const CLOSE: f64 = 1e-8;

fn id(text: &str) -> ElementId {
    ElementId::new(text).unwrap()
}

fn doc(points: &[String], lines: &[String], circles: &str, constraints: &str) -> Document {
    doc_with_arcs(points, lines, circles, "", constraints)
}

fn doc_with_arcs(
    points: &[String],
    lines: &[String],
    circles: &str,
    arcs: &str,
    constraints: &str,
) -> Document {
    read(
        document(&fields(
            &points.join(", "),
            &lines.join(", "),
            circles,
            arcs,
            constraints,
        ))
        .as_bytes(),
    )
    .unwrap()
}

fn sketch_of(document: &Document) -> &Sketch {
    match &document.features[0].operation {
        Operation::Sketch(sketch) => sketch,
        other => panic!("{other:?}"),
    }
}

fn gate(document: &Document, sketch: &Sketch) -> Vec<(String, Vec<String>)> {
    let mut document = document.clone();
    document.features[0].operation = Operation::Sketch(sketch.clone());
    match validate(&document) {
        Ok(()) => Vec::new(),
        Err(invalid) => invalid
            .errors()
            .iter()
            .map(|e| (e.message().to_owned(), e.elements().to_vec()))
            .collect(),
    }
}

fn at(sketch: &Sketch, name: &str) -> [f64; 2] {
    let p = sketch
        .points
        .iter()
        .find(|p| p.id.as_str() == name)
        .unwrap();
    [p.x.mm(), p.y.mm()]
}

fn close(got: [f64; 2], want: [f64; 2]) {
    assert!(
        (got[0] - want[0]).abs() <= CLOSE && (got[1] - want[1]).abs() <= CLOSE,
        "{got:?} against {want:?}"
    );
}

fn mm(v: f64) -> By {
    By::Length(Length::rounded(v).unwrap())
}

fn worker() -> SketchWorker {
    SketchWorker::start_worker(Path::new(WORKER)).unwrap()
}

/// A free line a0 (0, 0)–(10, 0): the edit that shows the worker still works.
fn free_line() -> Document {
    doc(
        &[point("p0000000", 0.0, 0.0), point("p0000001", 10.0, 0.0)],
        &[line("a0000000", "p0000000", "p0000001")],
        "",
        "",
    )
}

#[track_caller]
fn still_works(worker: &mut SketchWorker) {
    let before = free_line();
    let edited = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(5.0),
        worker,
    )
    .unwrap();
    close(at(&edited.sketch, "p0000001"), [15.0, 0.0]);
    close(at(&edited.sketch, "p0000000"), [0.0, 0.0]);
}

#[test]
fn extend_a_line_whose_end_its_constraints_hold_is_refused_and_the_worker_goes_on() {
    // p1 held at (10, 0) by its x and y from the origin: the drag can't move it, and a solve
    // from (15, 0) brings it back. Refused as the module says, naming `by`, the line and its
    // end; the same worker then extends a free line to (15, 0).
    held(&pinned(), "a0000000", End::End, mm(5.0), "p0000001");
}

/// The line a0 from (0, 0) to p1, held at (10, 0) by its x and y from the origin.
fn pinned() -> Document {
    doc(
        &[point("p0000000", 0.0, 0.0), point("p0000001", 10.0, 0.0)],
        &[line("a0000000", "p0000000", "p0000001")],
        "",
        r#"{"id": "k0000000", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 10, "driving": true}, {"id": "k0000001", "type": "distance_y", "a": "origin", "b": "p0000001", "value": 0, "driving": true}"#,
    )
}

/// `before`'s line `curve`, its `end` extended by `by`, refused as changing nothing: naming
/// the line and `moving`, the end that stays where it is.
#[track_caller]
fn held(before: &Document, curve: &str, end: End, by: By, moving: &str) {
    assert!(gate(before, sketch_of(before)).is_empty());
    let mut worker = worker();
    let got = extend(sketch_of(before), &id(curve), end, by, &mut worker);
    // The worker first, so its state is checked whatever the edit said.
    still_works(&mut worker);
    match got {
        Ok(edited) => panic!(
            "Ok: {moving} drawn at {:?}, made at {:?}, modified {:?}",
            at(sketch_of(before), moving),
            at(&edited.sketch, moving),
            edited.modified
        ),
        Err(e) => {
            assert_eq!(e.code(), ErrorCode::InvalidResult, "{e}");
            assert_eq!(e.parameter(), Some("by"), "{e}");
            assert_eq!(e.elements(), [curve, moving], "{e}");
            assert!(
                e.message().ends_with(&format!(
                    "changes nothing: its end {moving} stays where it is, and its constraints don't keep it at the target"
                )),
                "{e}"
            );
        }
    }
}

// Three of the extend sweep's sketches, whole, as the sweep drew them: each a line's end its
// constraints hold where it's drawn, which the drag's solve leaves a few units in its last place
// away (2.2e-16 to 3.6e-15 mm, for increments of 5 to 23 mm). The first one's rectangle alone
// comes back bit for bit.

#[test]
fn a_corner_its_constraints_hold_is_refused_where_the_drag_leaves_it_a_rounding_off() {
    // extend_254_479 (the nightly sweep of 2026-12-24): n5 horizontal, 31.76 long, from p1 at
    // (-13.606, -6.552), so p2 is at (18.154, -6.552) and nowhere else; the upright n6 from it,
    // shortened there by 11.893.
    held(
        &doc(
            &[
                point("p0000001", -13.606, -6.552),
                point("p0000002", 18.154000000000003, -6.552),
                point("p0000003", 18.154000000000003, 14.552),
                point("p0000004", -13.606, 14.552),
                point("p0000014", 11.199, -7.749),
                point("p0000015", 11.199, 16.018),
                point("p0000018", 7.387, -3.8799999999999994),
                point("p0000021", 7.387, -1.2079999999999993),
                point("p0000022", 15.16, -1.2079999999999993),
                point("p0000025", -13.606, 14.552),
                point("p0000026", -21.434, 18.772),
            ],
            &[
                line("n0000005", "p0000001", "p0000002"),
                line("n0000006", "p0000002", "p0000003"),
                line("n0000007", "p0000003", "p0000004"),
                line("n0000008", "p0000004", "p0000001"),
                line("n0000016", "p0000014", "p0000015"),
                line("n0000023", "p0000021", "p0000022"),
                line("n0000027", "p0000025", "p0000026"),
            ],
            &circle("c0000019", "p0000018", 2.672),
            r#"{"id": "k0000009", "type": "horizontal", "line": "n0000005"}, {"id": "k0000010", "type": "vertical", "line": "n0000006"}, {"id": "k0000011", "type": "length", "line": "n0000005", "value": 31.76, "driving": true}, {"id": "k0000012", "type": "distance_x", "a": "origin", "b": "p0000001", "value": -13.606, "driving": true}, {"id": "k0000013", "type": "distance_y", "a": "origin", "b": "p0000001", "value": -6.552, "driving": true}, {"id": "k0000017", "type": "vertical", "line": "n0000016"}, {"id": "k0000020", "type": "tangent", "a": "n0000005", "b": "c0000019", "side": "left"}, {"id": "k0000024", "type": "tangent_on", "a": "n0000023", "at": "p0000021", "b": "c0000019", "direction": "opposite"}"#,
        ),
        "n0000006",
        End::Start,
        mm(-11.893),
        "p0000002",
    );
}

#[test]
fn a_corner_that_only_slides_across_is_refused_where_the_drag_leaves_it_a_rounding_off() {
    // extend_37_442: n5 horizontal from p1 at (-13.92, -2.341), so p2 slides along y -2.341
    // alone; the upright n6 from it, shortened there by 5.191, straight up.
    held(
        &doc(
            &[
                point("p0000001", -13.92, -2.341),
                point("p0000002", -2.3859999999999992, -2.341),
                point("p0000003", -2.3859999999999992, 24.894),
                point("p0000004", -13.92, 24.894),
                point("p0000015", -18.924, 5.475),
                point("p0000016", -0.9199999999999993, 5.475),
                point("p0000019", -12.317, -6.503),
                point("p0000020", 13.718, 19.532),
                point("p0000022", -10.494, -0.5360000000000003),
                point("p0000023", -10.494, -4.146),
                point("p0000025", -8.152999999999999, -2.341),
            ],
            &[
                line("n0000005", "p0000001", "p0000002"),
                line("n0000006", "p0000002", "p0000003"),
                line("n0000007", "p0000003", "p0000004"),
                line("n0000008", "p0000004", "p0000001"),
                line("n0000017", "p0000015", "p0000016"),
                line("n0000021", "p0000019", "p0000020"),
            ],
            "",
            r#"{"id": "k0000009", "type": "horizontal", "line": "n0000005"}, {"id": "k0000010", "type": "horizontal", "line": "n0000007"}, {"id": "k0000011", "type": "vertical", "line": "n0000008"}, {"id": "k0000012", "type": "length", "line": "n0000005", "value": 11.534, "driving": false}, {"id": "k0000013", "type": "distance_x", "a": "origin", "b": "p0000001", "value": -13.92, "driving": true}, {"id": "k0000014", "type": "distance_y", "a": "origin", "b": "p0000001", "value": -2.341, "driving": true}, {"id": "k0000018", "type": "horizontal", "line": "n0000017"}, {"id": "k0000024", "type": "symmetric", "a": "p0000022", "b": "p0000023", "about": "n0000005"}, {"id": "k0000026", "type": "midpoint", "point": "p0000025", "line": "n0000005"}"#,
        ),
        "n0000006",
        End::Start,
        mm(-5.191),
        "p0000002",
    );
}

#[test]
fn an_end_that_only_turns_is_refused_where_the_drag_leaves_it_a_rounding_off() {
    // extend_137_246: n5 23.156 long from p1 at (-11.838, -1.059), so p2 turns on a circle
    // about it, and is drawn at the circle's nearest place to the target, straight out along
    // n5 by 23.178. Made, its end came back to within 1.3e-5 mm and its neighbours swung mm.
    let turning = doc_with_arcs(
        &[
            point("p0000001", -11.838, -1.059),
            point("p0000002", 11.318, -1.059),
            point("p0000003", 11.318, 26.686),
            point("p0000004", -11.838, 26.686),
            point("p0000013", 21.889, -1.059),
            point("p0000015", 21.889, 4.5969999999999995),
            point("p0000016", 27.544999999999998, 4.5969999999999995),
            point("p0000020", -5.841, -2.9210000000000003),
            point("p0000021", -5.841, 27.705),
            point("p0000024", -13.655, 7.431),
            point("p0000025", 13.779, 7.431),
            point("p0000028", 0.713, 5.282),
            point("p0000032", -8.133, -1.059),
            point("p0000034", -11.838, 26.686),
            point("p0000035", -19.523, 33.839),
        ],
        &[
            line("n0000005", "p0000001", "p0000002"),
            line("n0000006", "p0000002", "p0000003"),
            line("n0000007", "p0000003", "p0000004"),
            line("n0000008", "p0000004", "p0000001"),
            line("n0000014", "p0000002", "p0000013"),
            line("n0000022", "p0000020", "p0000021"),
            line("n0000026", "p0000024", "p0000025"),
            line("n0000036", "p0000034", "p0000035"),
        ],
        &circle("c0000029", "p0000028", 6.341),
        &arc("a0000017", "p0000015", "p0000013", "p0000016"),
        r#"{"id": "k0000009", "type": "vertical", "line": "n0000006"}, {"id": "k0000010", "type": "length", "line": "n0000005", "value": 23.156, "driving": true}, {"id": "k0000011", "type": "distance_x", "a": "origin", "b": "p0000001", "value": -11.838, "driving": true}, {"id": "k0000012", "type": "distance_y", "a": "origin", "b": "p0000001", "value": -1.059, "driving": true}, {"id": "k0000018", "type": "tangent_at", "a": "n0000014", "b": "a0000017", "at": "p0000013", "direction": "same"}, {"id": "k0000019", "type": "radius", "curve": "a0000017", "value": 5.656, "driving": true}, {"id": "k0000023", "type": "perpendicular", "a": "n0000005", "b": "n0000022"}, {"id": "k0000027", "type": "horizontal", "line": "n0000026"}, {"id": "k0000030", "type": "tangent", "a": "n0000005", "b": "c0000029", "side": "left"}, {"id": "k0000031", "type": "radius", "curve": "c0000029", "value": 6.341, "driving": true}, {"id": "k0000033", "type": "on", "point": "p0000032", "curve": "n0000005"}"#,
    );
    held(&turning, "n0000005", End::End, mm(23.178), "p0000002");
}

#[test]
fn a_line_whose_end_its_constraints_hold_is_refused_500_m_out() {
    // The first sketch's rectangle 500 m out, p1 at (400000.123, 300000.457): p2 is at
    // (400031.883, 300000.457) and nowhere else. Numbers there are 5.8e-11 mm apart, which is
    // how far the drag leaves p2 off, whatever the increment.
    for by in [-11.893, 5.191, 1e-6, 900.0] {
        held(
            &doc(
                &[
                    point("p0000001", 400_000.123, 300_000.457),
                    point("p0000002", 400_031.883, 300_000.457),
                    point("p0000003", 400_031.883, 300_021.561),
                    point("p0000004", 400_000.123, 300_021.561),
                ],
                &[
                    line("n0000005", "p0000001", "p0000002"),
                    line("n0000006", "p0000002", "p0000003"),
                    line("n0000007", "p0000003", "p0000004"),
                    line("n0000008", "p0000004", "p0000001"),
                ],
                "",
                r#"{"id": "k0000009", "type": "horizontal", "line": "n0000005"}, {"id": "k0000010", "type": "vertical", "line": "n0000006"}, {"id": "k0000011", "type": "length", "line": "n0000005", "value": 31.76, "driving": true}, {"id": "k0000012", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 400000.123, "driving": true}, {"id": "k0000013", "type": "distance_y", "a": "origin", "b": "p0000001", "value": 300000.457, "driving": true}"#,
            ),
            "n0000006",
            End::Start,
            mm(by),
            "p0000002",
        );
    }
}

/// p1 on the circle c0 about z0, diameter 20, z0 held at the origin.
const HELD_CIRCLE: &str = r#"{"id": "k0000000", "type": "on", "point": "p0000001", "curve": "c0000000"}, {"id": "k0000001", "type": "distance_x", "a": "origin", "b": "z0000000", "value": 0, "driving": true}, {"id": "k0000002", "type": "distance_y", "a": "origin", "b": "z0000000", "value": 0, "driving": true}, {"id": "k0000003", "type": "diameter", "curve": "c0000000", "value": 20, "driving": true}"#;

/// The line a0 from `from` to p1, `to`, p1 on the circle c0 about the origin, diameter 20,
/// its centre held; and the constraints `more`, each after a comma.
fn on_a_held_circle(from: [f64; 2], to: [f64; 2], more: &str) -> Document {
    doc(
        &[
            point("p0000000", from[0], from[1]),
            point("p0000001", to[0], to[1]),
            point("z0000000", 0.0, 0.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        &circle("c0000000", "z0000000", 10.0),
        &format!("{HELD_CIRCLE}{more}"),
    )
}

#[test]
fn a_line_whose_drag_stalls_where_it_starts_extends_to_the_circles_far_side() {
    // Every constraint allows the circle's far side, but the drag's pull toward it has no
    // slope along what the end may move along: through the centre it's square to the circle,
    // and a line level at y = 3 from a held end has nowhere to slide. The far crossings by
    // hand; an end drawn a solve's residue off the circle (PlaneGCS stops at 1e-10) comes back
    // from the drag that much moved, one drawn on it bit for bit.
    let level = r#", {"id": "k0000004", "type": "horizontal", "line": "a0000000"}, {"id": "k0000005", "type": "distance_x", "a": "origin", "b": "p0000000", "value": -20, "driving": true}, {"id": "k0000006", "type": "distance_y", "a": "origin", "b": "p0000000", "value": 3, "driving": true}"#;
    let (diagonal, chord) = (libm::sqrt(50.0), libm::sqrt(91.0));
    for (from, to, more, want) in [
        ([-20.0, 0.0], [-10.0, 0.0], "", [10.0, 0.0]),
        ([-12.0, -16.0], [-6.0, -8.0], "", [6.0, 8.0]),
        ([-20.0, 0.0], [-9.999_999_999_99, 0.0], "", [10.0, 0.0]),
        (
            [-14.0, -14.0],
            [-7.071_067_811_865, -7.071_067_811_865],
            "",
            [diagonal, diagonal],
        ),
        ([-20.0, 3.0], [-9.539_392_014_169, 3.0], level, [chord, 3.0]),
    ] {
        let before = on_a_held_circle(from, to, more);
        assert!(gate(&before, sketch_of(&before)).is_empty(), "{to:?}");
        let a = id("a0000000");
        let next = next_crossing(sketch_of(&before), &a, End::End)
            .unwrap()
            .unwrap();
        assert_eq!(next.curve, id("c0000000"), "{to:?}");
        let mut worker = worker();
        let edited = extend(
            sketch_of(&before),
            &a,
            End::End,
            By::To(next.at),
            &mut worker,
        )
        .unwrap_or_else(|e| panic!("{to:?}: {e}"));
        assert_eq!(
            at(&edited.sketch, "p0000001"),
            next.at.map(|c| c.mm()),
            "{to:?}"
        );
        assert!(edited.modified.contains(&id("p0000001")), "{to:?}");
        let solved = Translation::new(&edited.sketch)
            .unwrap()
            .solve(&mut worker)
            .unwrap()
            .into_outcome()
            .unwrap();
        close(solved.point(&id("p0000001")).unwrap(), want);
    }
}

#[test]
fn a_line_whose_drag_stalls_short_of_a_place_its_constraints_refuse_changes_nothing() {
    // Through the centre from (−20, 0) to (−10, 0), on by 15: (5, 0) is 5 mm inside the
    // circle. The drag leaves the end where it is, and a solve from there puts it on the
    // circle, at the far side, 20 mm on: not what was asked for.
    held(
        &on_a_held_circle([-20.0, 0.0], [-10.0, 0.0], ""),
        "a0000000",
        End::End,
        mm(15.0),
        "p0000001",
    );
}

#[test]
fn extend_a_line_onto_its_neighbours_far_end_names_the_neighbour() {
    // Lines a0 (0, 0)–(10, 0) and b0 (10, 0)–(12, 0) sharing p1, nothing else: a0 on by 2
    // drags p1 onto p2, so b0 would have no length. Either the edit refuses naming b0, or
    // its sketch is one the gate refuses naming b0; either way the worker goes on.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 10.0, 0.0),
            point("p0000002", 12.0, 0.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("b0000000", "p0000001", "p0000002"),
        ],
        "",
        "",
    );
    let mut worker = worker();
    let got = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(2.0),
        &mut worker,
    );
    still_works(&mut worker);
    // Refused, never a result the gate refuses: the worker withholds the frame as one that
    // can't be built, and the edit names b0, which would collapse, by the end at its target.
    let e = got.unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidResult, "{e}");
    assert_eq!(e.parameter(), Some("by"), "{e}");
    assert!(e.elements().iter().any(|x| x == "b0000000"), "{e}");
    assert_eq!(e.elements()[..2], ["a0000000", "p0000001"], "{e}");
}

#[test]
fn extend_a_line_whose_end_is_on_a_free_circle_lists_the_grown_circle() {
    // a0's end p1 on circle c0 (about z0, held at (5, 0) by its x and y; radius 5, free):
    // the drag to (15, 0) takes p1 there and the circle with it, radius 10, as PlaneGCS's
    // least move does (the circle's centre is held). FreeCAD's extend moves its circle too.
    // BREAKS: `modified` names the points moved alone, [p1]: c0, whose radius the edit
    // changed from 5 to 10, isn't listed.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 10.0, 0.0),
            point("z0000000", 5.0, 0.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        &circle("c0000000", "z0000000", 5.0),
        r#"{"id": "k0000000", "type": "on", "point": "p0000001", "curve": "c0000000"}, {"id": "k0000001", "type": "distance_x", "a": "origin", "b": "z0000000", "value": 5, "driving": true}, {"id": "k0000002", "type": "distance_y", "a": "origin", "b": "z0000000", "value": 0, "driving": true}"#,
    );
    assert!(gate(&before, sketch_of(&before)).is_empty());
    let mut worker = worker();
    let edited = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(5.0),
        &mut worker,
    )
    .unwrap();
    close(at(&edited.sketch, "p0000001"), [15.0, 0.0]);
    let radius = edited.sketch.circles[0].radius.mm();
    assert!((radius - 10.0).abs() <= CLOSE, "{radius}");
    // By kind, as `Edited` lists them: the point, then the circle.
    assert_eq!(edited.modified, [id("p0000001"), id("c0000000")]);
}

#[test]
fn extend_a_line_with_a_reference_length_lists_the_dimension_re_measured() {
    // a0 with a reference (not driving) length of 10, on by 5 at its end: the drag takes
    // p1 to (15, 0), and the edited sketch's dimension reads 15, as a save writes it.
    // BREAKS: `modified` is [p1]: k0, whose value the edit changed in place, isn't listed.
    let before = doc(
        &[point("p0000000", 0.0, 0.0), point("p0000001", 10.0, 0.0)],
        &[line("a0000000", "p0000000", "p0000001")],
        "",
        r#"{"id": "k0000000", "type": "length", "line": "a0000000", "value": 10, "driving": false}"#,
    );
    let mut worker = worker();
    let edited = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(5.0),
        &mut worker,
    )
    .unwrap();
    close(at(&edited.sketch, "p0000001"), [15.0, 0.0]);
    let value = match &edited.sketch.constraints[0].form {
        Form::Length { value, .. } => *value,
        other => panic!("{other:?}"),
    };
    // Re-measured at 15, as the dragged line now is, and listed, by kind as `Edited` lists
    // them: the point, then the constraint.
    assert!((value.mm() - 15.0).abs() <= CLOSE, "k0 now {value}");
    assert_eq!(edited.modified, [id("p0000001"), id("k0000000")]);
}

#[test]
fn extend_through_fresh_workers_is_bit_for_bit_the_same() {
    // A rectangle with horizontals, verticals and a driving width: its bottom's end on by 3.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 10.0, 0.0),
            point("p0000002", 10.0, 5.0),
            point("p0000003", 0.0, 5.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("a0000001", "p0000001", "p0000002"),
            line("a0000002", "p0000002", "p0000003"),
            line("a0000003", "p0000003", "p0000000"),
        ],
        "",
        r#"{"id": "k0000000", "type": "horizontal", "line": "a0000000"}, {"id": "k0000001", "type": "vertical", "line": "a0000001"}, {"id": "k0000002", "type": "horizontal", "line": "a0000002"}, {"id": "k0000003", "type": "vertical", "line": "a0000003"}"#,
    );
    let run = || {
        let mut worker = worker();
        extend(
            sketch_of(&before),
            &id("a0000000"),
            End::End,
            mm(3.0),
            &mut worker,
        )
        .unwrap()
    };
    let (one, two) = (run(), run());
    assert_eq!(one, two);
    assert!(gate(&before, &one.sketch).is_empty());
    // The bottom's end goes to (13, 0), the right side with it (its vertical), the top's end
    // follows by its horizontal: a 13 × 5 rectangle, p0 and p3 where they were.
    close(at(&one.sketch, "p0000001"), [13.0, 0.0]);
    close(at(&one.sketch, "p0000002"), [13.0, 5.0]);
    close(at(&one.sketch, "p0000000"), [0.0, 0.0]);
    close(at(&one.sketch, "p0000003"), [0.0, 5.0]);
    // The two points moved, by ID.
    assert_eq!(one.modified, [id("p0000001"), id("p0000002")]);
}

#[test]
fn extend_a_line_whose_neighbour_follows_past_the_reach_names_by_and_the_line() {
    // p2 held 600,000 mm right of p1: a0 on by 200,000 puts p1 at (500,000, 0), within reach,
    // and p2 at (1,100,000, 0), past it. The worker refuses the frame; the edit says so as
    // its own, naming the line, its end, and `by`, the increment to change.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 300_000.0, 0.0),
            point("p0000002", 900_000.0, 0.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        "",
        r#"{"id": "k0000000", "type": "distance_x", "a": "p0000001", "b": "p0000002", "value": 600000, "driving": true}, {"id": "k0000001", "type": "distance_y", "a": "p0000001", "b": "p0000002", "value": 0, "driving": true}"#,
    );
    assert!(gate(&before, sketch_of(&before)).is_empty());
    let mut worker = worker();
    let e = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(200_000.0),
        &mut worker,
    )
    .unwrap_err();
    still_works(&mut worker);
    assert_eq!(e.code(), ErrorCode::KernelFailed, "{e}");
    assert_eq!(e.parameter(), Some("by"), "{e}");
    assert_eq!(e.elements(), ["a0000000", "p0000001"], "{e}");
    assert_eq!(
        e.suggestion(),
        Some("extend it by less, or change what moves with its end")
    );
}

#[test]
fn extend_a_line_whose_constraints_conflict_is_refused_naming_them() {
    // p1 at x = 10 and at x = 12 from the origin: the worker's begin finds both in conflict,
    // and the move isn't made.
    let before = doc(
        &[point("p0000000", 0.0, 0.0), point("p0000001", 10.0, 0.0)],
        &[line("a0000000", "p0000000", "p0000001")],
        "",
        r#"{"id": "k0000000", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 10, "driving": true}, {"id": "k0000001", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 12, "driving": true}"#,
    );
    assert!(gate(&before, sketch_of(&before)).is_empty());
    let mut worker = worker();
    let e = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(5.0),
        &mut worker,
    )
    .unwrap_err();
    assert_eq!(e.code(), ErrorCode::OverConstrained, "{e}");
    assert_eq!(e.elements(), ["k0000000", "k0000001"]);
    still_works(&mut worker);
}

#[test]
fn a_free_line_far_out_extends_its_end_exactly_by_a_nanometre_or_by_500_m() {
    // break-it (#631): PlaneGCS's slop where coordinates are ten thousand times the sweep's,
    // and increments of one nanometre and of 500 m. A free line has nothing to hold its end,
    // so every one is made, its end at the target, by hand.
    for (from, to, by, want) in [
        // Horizontal, 999 m out, on by 5: (999,995, 0).
        ([999_000.0, 0.0], [999_990.0, 0.0], 5.0, [999_995.0, 0.0]),
        // Vertical, on by a nanometre.
        ([3.0, 1.0], [3.0, 11.0], 1e-6, [3.0, 11.000001]),
        // A 3-4-5 line from (−600, −800), on by 500 m along it: (3 × 1e5, 4 × 1e5).
        (
            [-600.0, -800.0],
            [0.0, 0.0],
            500_000.0,
            [300_000.0, 400_000.0],
        ),
    ] {
        let before = doc(
            &[
                point("p0000000", from[0], from[1]),
                point("p0000001", to[0], to[1]),
            ],
            &[line("a0000000", "p0000000", "p0000001")],
            "",
            "",
        );
        let mut worker = worker();
        let edited = extend(
            sketch_of(&before),
            &id("a0000000"),
            End::End,
            mm(by),
            &mut worker,
        )
        .unwrap_or_else(|e| panic!("{from:?}–{to:?} by {by}: {e}"));
        let end = at(&edited.sketch, "p0000001");
        assert!(
            (end[0] - want[0]).abs() <= 1e-9 * want[0].abs().max(1.0)
                && (end[1] - want[1]).abs() <= 1e-9 * want[1].abs().max(1.0),
            "{from:?}–{to:?} by {by}: {end:?} against {want:?}"
        );
        assert!(gate(&before, &edited.sketch).is_empty());
    }
}

#[test]
fn a_line_whose_drag_stalls_short_of_its_circles_centre_changes_nothing() {
    // On by 10, to the centre itself, where the solver has no line to measure the circle's
    // hold on the end by: refused as the extend's, not as a sketch drawn wrong.
    held(
        &on_a_held_circle([-20.0, 0.0], [-10.0, 0.0], ""),
        "a0000000",
        End::End,
        mm(10.0),
        "p0000001",
    );
}

#[test]
fn a_line_whose_drag_stalls_is_refused_where_a_neighbour_left_behind_pulls_its_end_away() {
    // The limit docs/ports/sketch-edit.md records (#se-a-line-s-end-that-stays). b0 runs 5 mm
    // on from the end, at 45°, its far end free: every constraint allows a0's end at (10, 0),
    // b0 following whole. But the drag stalls, leaving b0's far end 20 mm behind, and the
    // solve closes b0's length from both its ends, sliding a0's round the circle.
    let far = 5.0 * libm::sqrt(0.5);
    let before = doc(
        &[
            point("p0000000", -20.0, 0.0),
            point("p0000001", -10.0, 0.0),
            point("p0000002", far - 10.0, far),
            point("z0000000", 0.0, 0.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("b0000000", "p0000001", "p0000002"),
        ],
        &circle("c0000000", "z0000000", 10.0),
        &format!(
            r#"{HELD_CIRCLE}, {{"id": "k0000004", "type": "length", "line": "b0000000", "value": 5, "driving": true}}"#
        ),
    );
    held(&before, "a0000000", End::End, mm(20.0), "p0000001");
}

#[test]
fn a_free_line_500_m_out_extends_its_end_by_a_nanometre() {
    // Numbers there are 5.8e-11 mm apart, how far the drag leaves a held end off
    // (a_line_whose_end_its_constraints_hold_is_refused_500_m_out). A free one's least
    // increment lands exactly there, by hand.
    let before = doc(
        &[
            point("p0000000", 400_000.0, 300_000.0),
            point("p0000001", 400_000.0, 300_010.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        "",
        "",
    );
    let edited = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(1e-6),
        &mut worker(),
    )
    .unwrap();
    assert_eq!(at(&edited.sketch, "p0000001"), [400_000.0, 300_010.000_001]);
}

#[test]
fn a_point_a_hair_past_the_end_is_where_a_free_end_goes_and_a_held_one_doesnt() {
    // 1e-8 mm on, within the gate's 1e-7 mm. The free line's end lands on it bit for bit, and
    // its solve keeps it there; the held one's solve, from there, brings it back.
    let to = || {
        By::To([
            Coordinate::new(10.000_000_01).unwrap(),
            Coordinate::new(0.0).unwrap(),
        ])
    };
    let mut worker = worker();
    let edited = extend(
        sketch_of(&free_line()),
        &id("a0000000"),
        End::End,
        to(),
        &mut worker,
    )
    .unwrap();
    assert_eq!(at(&edited.sketch, "p0000001"), [10.000_000_01, 0.0]);
    let solved = Translation::new(&edited.sketch)
        .unwrap()
        .solve(&mut worker)
        .unwrap()
        .into_outcome()
        .unwrap();
    assert_eq!(solved.point(&id("p0000001")), Some([10.000_000_01, 0.0]));
    held(&pinned(), "a0000000", End::End, to(), "p0000001");
}

#[test]
fn an_end_held_on_the_x_axis_a_hair_off_its_line_is_written_at_the_target_whatever_the_gap() {
    // a0 from (0, −1e-4) to (10, 0), its end held on the x axis, extended by `by`: the target
    // is off the axis by by × 1e-4 / |a0| (similar triangles), 3e-8, 3e-7, and 3e-6 mm, by
    // hand, and the drag stops at its foot on the axis, that far short. Each is made, the
    // end written at the target, off the axis by that much: the edit's solve settles it
    // (#se-extend-built: no distance from the drag's frame says the constraints forbid a
    // target, so none refuses).
    let length = libm::hypot(10.0, 1e-4);
    for by in [0.003, 0.03, 0.3] {
        let before = doc(
            &[point("p0000000", 0.0, -1e-4), point("p0000001", 10.0, 0.0)],
            &[line("a0000000", "p0000000", "p0000001")],
            "",
            r#"{"id": "k0000000", "type": "on", "point": "p0000001", "curve": "x_axis"}"#,
        );
        assert!(gate(&before, sketch_of(&before)).is_empty());
        let mut worker = worker();
        let edited = extend(
            sketch_of(&before),
            &id("a0000000"),
            End::End,
            mm(by),
            &mut worker,
        )
        .unwrap_or_else(|e| panic!("by {by}: {e}"));
        let end = at(&edited.sketch, "p0000001");
        let off = by * 1e-4 / length;
        assert!((end[1] - off).abs() <= 1e-15, "by {by}: {end:?}");
        still_works(&mut worker);
    }
}

#[test]
fn a_line_on_a_fixed_circle_extended_to_its_far_crossing_lands_there_exactly() {
    // #631's robustness review: a0 from (−20, 3) to p1 at (−√91, 3), p1 on c0, the circle
    // about the origin of diameter 20, its centre held. The line's line, y = 3, meets c0 at
    // x = ±√91 (x² + 9 = 100, by hand): the next curve past p1 is c0's far side, (√91, 3).
    // PlaneGCS's drag stalls at p1's antipode, 20 mm from it, a place no constraint holds
    // it; the end is written at the crossing, which every constraint allows, so the edit's
    // solve leaves it there exactly.
    let near = -libm::sqrt(91.0);
    let before = doc(
        &[
            point("p0000000", -20.0, 3.0),
            point("p0000001", near, 3.0),
            point("z0000000", 0.0, 0.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        &circle("c0000000", "z0000000", 10.0),
        r#"{"id": "k0000000", "type": "on", "point": "p0000001", "curve": "c0000000"}, {"id": "k0000001", "type": "distance_x", "a": "origin", "b": "z0000000", "value": 0, "driving": true}, {"id": "k0000002", "type": "distance_y", "a": "origin", "b": "z0000000", "value": 0, "driving": true}, {"id": "k0000003", "type": "diameter", "curve": "c0000000", "value": 20, "driving": true}"#,
    );
    assert!(gate(&before, sketch_of(&before)).is_empty());
    let a = id("a0000000");
    let far = [libm::sqrt(91.0), 3.0];
    let crossing = next_crossing(sketch_of(&before), &a, End::End)
        .unwrap()
        .unwrap();
    assert_eq!(crossing.curve, id("c0000000"));
    assert_eq!(crossing.at.map(|c| c.mm()), far);
    let mut worker = worker();
    let edited = extend(
        sketch_of(&before),
        &a,
        End::End,
        By::To(crossing.at),
        &mut worker,
    )
    .unwrap();
    assert_eq!(at(&edited.sketch, "p0000001"), far);
    assert!(gate(&before, &edited.sketch).is_empty());
    let solved = Translation::new(&edited.sketch)
        .unwrap()
        .solve(&mut worker)
        .unwrap()
        .into_outcome()
        .unwrap();
    assert_eq!(solved.point(&id("p0000001")), Some(far));
}

#[test]
fn a_line_on_a_circle_of_free_radius_500_m_out_extended_by_300_is_made() {
    // #631's port review: p1 on c0, its centre held at (500021.434, 499986.126), its radius
    // free, so every place p1 can go is allowed. PlaneGCS's drag stops 2.4252e-4 mm short of
    // the target (FreeCAD 1.1.3's the same): slop, not a hold. The extend is made, its end
    // at the target, 300 mm on along a0 from p1: (500297.851, 500068.127) to the
    // millimetre's thousandth (the reviewer's figures, by hand).
    let (cx, cy) = (500021.434, 499986.126);
    let before = doc(
        &[
            point("p0000000", 499963.9119140498, 499964.58591927943),
            point("p0000001", 500011.3089351837, 499979.28184647934),
            point("z0000000", cx, cy),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        &circle("c0000000", "z0000000", 12.221267321694537),
        &format!(
            r#"{{"id": "k0000000", "type": "on", "point": "p0000001", "curve": "c0000000"}}, {{"id": "k0000001", "type": "distance_x", "a": "origin", "b": "z0000000", "value": {cx}, "driving": true}}, {{"id": "k0000002", "type": "distance_y", "a": "origin", "b": "z0000000", "value": {cy}, "driving": true}}"#
        ),
    );
    assert!(gate(&before, sketch_of(&before)).is_empty());
    let mut worker = worker();
    let edited = extend(
        sketch_of(&before),
        &id("a0000000"),
        End::End,
        mm(300.0),
        &mut worker,
    )
    .unwrap();
    // The target, 300 mm on from p1 along a0: within a micrometre of the reviewer's figures,
    // and the end written there exactly, not the drag's frame 2.4e-4 mm short of it.
    let (p0, p1) = (
        [499963.9119140498, 499964.58591927943],
        [500011.3089351837, 499979.28184647934],
    );
    let along = 300.0 / libm::hypot(p1[0] - p0[0], p1[1] - p0[1]);
    let target = [
        p1[0] + (p1[0] - p0[0]) * along,
        p1[1] + (p1[1] - p0[1]) * along,
    ];
    assert!(
        libm::hypot(target[0] - 500297.851, target[1] - 500068.127) < 1e-3,
        "{target:?}"
    );
    assert_eq!(at(&edited.sketch, "p0000001"), target);
    assert!(gate(&before, &edited.sketch).is_empty());
}
