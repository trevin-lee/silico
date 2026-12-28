//! What each sketch edit does with an edge `tangent` of two curves, x and y, where the edit
//! leaves an end of x at a point that another curve's `tangent_on` already holds on y: found
//! by the split's and the trim's properties (#593, #556; adversarial_sketch_split.rs,
//! adversarial_sketch_trim.rs). The gate refuses the pair (#258: a curve ending on another is
//! tangent where it ends) and says what it takes, x's own `tangent_on` there, beside the
//! other curve's. So a split and a trim make it that, as they do a `midpoint`'s
//! (docs/ports/sketch-edit.md, §3 and §4): never a sketch the gate refuses. Beside an `on`
//! the two are one `tangent_on`, and the edit refuses in its own words (#498). And what a trim
//! makes of a cutter's constraints with the curve said more than once, and of two curves held
//! at one cut.
//!
//! Every place is worked by hand: curves touching at the origin, or on the line y = 0.

use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use silico_core::document::sketch_edit::{Edited, Split, Trim, join, merge, split, trim};
use silico_core::document::{
    Coordinate, Direction, Document, ElementId, Form, Operation, Reference, Sketch,
    SketchConstraint, SketchPoint, TangentSide, read, validate,
};
use silico_core::{Error, ErrorCode};

use crate::fixture::{
    arc, circle, document, fields, line, on, point, tangent, tangent_on,
    tangent_there_only_where_held, with_ids,
};

fn id(text: &str) -> ElementId {
    ElementId::new(text).unwrap()
}

fn ids(texts: &[&str]) -> Vec<ElementId> {
    texts.iter().map(|t| id(t)).collect()
}

fn element(text: &str) -> Reference {
    Reference::Element(id(text))
}

/// A document of one sketch, which the gate takes.
#[track_caller]
fn doc(
    points: &[String],
    lines: &[String],
    circles: &[String],
    arcs: &[String],
    constraints: &[String],
) -> Document {
    let document = read(
        document(&fields(
            &points.join(", "),
            &lines.join(", "),
            &circles.join(", "),
            &arcs.join(", "),
            &constraints.join(", "),
        ))
        .as_bytes(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"));
    if let Err(invalid) = validate(&document) {
        panic!("the input isn't gated: {:?}", invalid.errors());
    }
    document
}

fn sketch_of(document: &Document) -> &Sketch {
    match &document.features[0].operation {
        Operation::Sketch(sketch) => sketch,
        other => panic!("{other:?}"),
    }
}

/// `sketch` in place of the document's, which the gate must take.
#[track_caller]
fn gated(document: &Document, sketch: &Sketch) {
    let mut document = document.clone();
    document.features[0].operation = Operation::Sketch(sketch.clone());
    if let Err(invalid) = validate(&document) {
        panic!("the gate refuses the edit: {:?}", invalid.errors());
    }
}

#[track_caller]
fn form<'a>(sketch: &'a Sketch, name: &str) -> &'a Form {
    &sketch
        .constraints
        .iter()
        .find(|c| c.id == id(name))
        .unwrap_or_else(|| panic!("no constraint {name}"))
        .form
}

/// The refusal of an edge tangency, `[k0, a, b]`, that `edit` would leave where `hold`, an
/// `on`, holds an end of one on the other, all of it: naming only members of `before`.
#[track_caller]
fn refused(
    before: &Document,
    error: &Error,
    edit: &str,
    parameter: &str,
    [tangent, a, b]: [&str; 3],
    hold: &str,
) {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(
        error.message(),
        format!(
            "the {edit} would make constraint {tangent} an edge tangency of {a} and {b} where {hold} holds an end of one on the other: that's a tangent_on"
        )
    );
    assert_eq!(error.parameter(), Some(parameter));
    assert_eq!(error.elements(), [tangent, hold, a, b]);
    assert_eq!(
        error.suggestion(),
        Some(format!("remove the constraint first, or {edit} elsewhere").as_str())
    );
    let members: Vec<&ElementId> = sketch_of(before).elements().map(|(id, _)| id).collect();
    for named in error.elements() {
        assert!(
            members.iter().any(|m| m.as_str() == named),
            "{named} isn't the sketch's: {error:?}"
        );
    }
}

/// `a`'s `tangent_on` of its end `at` on `b`, a curve or an axis.
fn tangent_there(a: &str, at: &str, b: &str, direction: Direction) -> Form {
    Form::TangentOn {
        a: element(a),
        at: element(at),
        b: match b {
            "x_axis" => Reference::XAxis,
            "y_axis" => Reference::YAxis,
            b => element(b),
        },
        direction,
    }
}

/// The constraint `json` put in the document's sketch at `place` in its list.
fn insert(document: &mut Document, place: usize, json: &str) {
    // A constraint reads the same in any sketch, so it's read alone.
    let read = read(document_of_constraint(json).as_bytes()).unwrap();
    let Operation::Sketch(sketch) = &mut document.features[0].operation else {
        panic!("not a sketch");
    };
    let constraint = sketch_of(&read).constraints[0].clone();
    sketch.constraints.insert(place, constraint);
}

fn split_at(before: &Document, at: &[[f64; 2]], new: &[&str]) -> Result<Split, Error> {
    split(sketch_of(before), &id("a0000000"), at, &ids(new))
}

fn trim_at(before: &Document, pick: [f64; 2], new: &[&str]) -> Result<Trim, Error> {
    trim(sketch_of(before), &id("a0000000"), pick, &ids(new))
}

// ---- the exploration's shrunk inputs, as it drew them

#[test]
fn the_exploration_s_split_beside_another_curves_tangent_on_makes_the_tangency_an_ends() {
    // #593, seed 4202200934204962362: a, the circle of radius 25 about (0, 0); s0 (25, 0)
    // held on it; line m from s0 to the centre, tangent on circle c, about (50, 10), radius
    // 5, at s0 (k1); a and c edge tangent (k0). Nothing holds as drawn, which the gate
    // doesn't ask. Split at s0 and 1.0000001e-7 above it, a's arc from s0 counter-clockwise
    // to there keeps a, and the new arc, all but a whole turn, holds a's nearest point to c,
    // at 11.3°: k0 goes to it, and it ends at s0, which k1 holds on c, so k0 is its
    // tangent_on there. It leaves s0 clockwise, along (0, −1); c's own direction there, about
    // (50, 10), is that of (10, −25): their dot product is 25 > 0, same.
    let before = doc(
        &[
            point("e0000002", 0.0, 0.0),
            point("s0000000", 25.0, 0.0),
            point("g0000002", 50.0, 10.0),
        ],
        &[line("m0000000", "s0000000", "e0000002")],
        &[
            circle("a0000000", "e0000002", 25.0),
            circle("c0000009", "g0000002", 5.0),
        ],
        &[],
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "a0000000", "c0000009", "outside"),
            tangent_on("k0000001", "m0000000", "s0000000", "c0000009", "same"),
        ],
    );
    let done = split_at(
        &before,
        &[[25.0, 0.0], [25.0, 1.0000001e-7]],
        &["w0000000", "w0000001"],
    )
    .unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(done.pieces, [id("a0000000"), id("w0000001")]);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("w0000001", "s0000000", "c0000009", Direction::Same)
    );
    assert_eq!(
        form(&done.edited.sketch, "k0000001"),
        form(sketch_of(&before), "k0000001"),
    );
    assert_eq!(done.edited.removed, ids(&["h0000000"]));
}

#[test]
fn the_exploration_s_trims_beside_another_curves_tangent_on_make_the_tangency_an_ends() {
    // #556. Seed 17932005060812418622: line a from (0, 0) to (40, 0), touching circle c,
    // about (20, 5), radius 5, at (20, 0), the two edge tangent (k0); s0 (10, 0) held on a;
    // line m from s0 to (10, 30), tangent on c at s0 (k1). Picked at (5, 0), a starts at s0,
    // which k1 holds on c: k0 is a's tangent_on there. a leaves s0 along +x; c's own
    // direction there, about (20, 5), is that of (5, −10): 5 > 0, same.
    let before = doc(
        &[
            point("e0000002", 0.0, 0.0),
            point("e0000001", 40.0, 0.0),
            point("s0000000", 10.0, 0.0),
            point("g0000000", 10.0, 30.0),
            point("q0000000", 20.0, 5.0),
        ],
        &[
            line("a0000000", "e0000002", "e0000001"),
            line("m0000000", "s0000000", "g0000000"),
        ],
        &[circle("c0000000", "q0000000", 5.0)],
        &[],
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent_on("k0000001", "m0000000", "s0000000", "c0000000", "same"),
        ],
    );
    let done = trim_at(&before, [5.0, 0.0], &[]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("a0000000", "s0000000", "c0000000", Direction::Same)
    );
    assert_eq!(
        form(&done.edited.sketch, "k0000001"),
        form(sketch_of(&before), "k0000001"),
    );

    // Seed 7320541716841355028: the same with s0 (5, 0), beside s1 there held by nothing, the
    // circle 2e-7 mm short of a, and k1 the tangent_on of an arc r about (0, 0) that ends at
    // s0. Picked 5e-8 mm past s0, the pick is at s0's cut or beyond it, toward e1, where
    // nothing else cuts: a ends at s0, which it leaves back along −x. c's own direction
    // there is that of (5, −15): opposite.
    let before = doc(
        &[
            point("e0000002", 0.0, 0.0),
            point("e0000001", 40.0, 0.0),
            point("s0000000", 5.0, 0.0),
            point("s0000001", 5.0, 0.0),
            point("g0000000", 10.0, 30.0),
            point("g0000001", -10.0, -40.0),
            point("q0000000", 20.0, 5.0),
        ],
        &[
            line("a0000000", "e0000002", "e0000001"),
            line("m0000000", "s0000000", "g0000000"),
        ],
        &[circle("c0000000", "q0000000", 5.0 - 2e-7)],
        &[arc("r0000000", "e0000002", "g0000001", "s0000000")],
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent_on("k0000001", "r0000000", "s0000000", "c0000000", "same"),
        ],
    );
    let done = trim_at(&before, [5.00000005, 0.0], &[]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("a0000000", "s0000000", "c0000000", Direction::Opposite)
    );
    assert_eq!(
        form(&done.edited.sketch, "k0000001"),
        form(sketch_of(&before), "k0000001"),
    );
}

#[test]
fn the_exploration_s_trim_by_a_circle_twice_tangent_makes_both_end_tangencies() {
    // #556, seed 3170345739517674168: line a from (0, 0) to (30, 40); line m from s0 (3, 4),
    // on a and held by nothing, to g0 (10, 30); circle c about g0, radius 12.5, held edge
    // tangent to a twice over, once named each way round (k0, k1), though drawn crossing it.
    // g0 is 0.8 × 10 − 0.6 × 30 = −10 from a, its foot 0.6 × 10 + 0.8 × 30 = 30 along it, so
    // c crosses a √(12.5² − 10²) = 7.5 either side, 22.5 and 37.5 along: (13.5, 18) and
    // (22.5, 30). Picked at (6, 8), 10 along, a runs on to s0's place, 5 along, a new end on
    // m; the second piece starts at (13.5, 18), tangent on c there by both, and neither is
    // left edge to edge beside that. It leaves (13.5, 18) along (0.6, 0.8); c's own
    // direction there, about g0, is that of (12, 3.5): 0.6 × 12 + 0.8 × 3.5 = 10 > 0, same.
    let before = doc(
        &[
            point("e0000002", 0.0, 0.0),
            point("e0000001", 30.0, 40.0),
            point("s0000000", 3.0, 4.0),
            point("s0000001", 3.0, 4.0),
            point("g0000000", 10.0, 30.0),
        ],
        &[
            line("a0000000", "e0000002", "e0000001"),
            line("m0000000", "s0000000", "g0000000"),
        ],
        &[circle("c0000000", "g0000000", 12.5)],
        &[],
        &[
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent("k0000001", "a0000000", "c0000000", "left"),
        ],
    );
    // Two points along a, the piece, and the end's on: no copy of either tangency.
    let new = ["w0000000", "w0000001", "w0000002", "w0000003"];
    let done = trim_at(&before, [6.0, 8.0], &new).unwrap();
    let sketch = &done.edited.sketch;
    gated(&before, sketch);
    assert_eq!(done.pieces, ids(&["a0000000", "w0000002"]));
    assert!(done.copied.is_empty(), "{:?}", done.copied);
    assert_eq!(done.edited.added, ids(&new));
    for k in ["k0000000", "k0000001"] {
        assert_eq!(
            form(sketch, k),
            &tangent_there("w0000002", "w0000001", "c0000000", Direction::Same),
            "{k}"
        );
    }
    let start = sketch.points.iter().find(|p| p.id == id("w0000001"));
    let start = start.unwrap();
    assert!((start.x.mm() - 13.5).abs() < 1e-12 && (start.y.mm() - 18.0).abs() < 1e-12);
    assert_eq!(sketch.constraints.len(), 3, "{:?}", sketch.constraints);
}

// ---- each pair of curves

/// A curve through the origin, tangent to the x axis there.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Line,
    Arc,
    Circle,
}

/// The pairs that can be edge tangent: any but two lines.
const PAIRS: [(Kind, Kind); 8] = [
    (Kind::Line, Kind::Arc),
    (Kind::Line, Kind::Circle),
    (Kind::Arc, Kind::Line),
    (Kind::Arc, Kind::Arc),
    (Kind::Arc, Kind::Circle),
    (Kind::Circle, Kind::Line),
    (Kind::Circle, Kind::Arc),
    (Kind::Circle, Kind::Circle),
];

/// Curves a and y touching at the origin, edge tangent there (k0, a named first if
/// `a_first`), a the curve edited: the line from (−20, 0) to (20, 0), or of the circle of
/// radius 10 about (0, −10), the whole or the half from (10, −10) over the origin to
/// (−10, −10). y the line from (−30, 0) to (30, 0), or of the circle of radius 5 about (0,
/// 5), the whole or the half from (−5, 5) under to (5, 5). s, the origin, held on a, starts
/// the arc m about (0, −3), radius 3, a quarter turn to (−3, −3), and `hold` holds it on y.
/// A line j from (0, −25) to (0, −15) crosses a's circle at (0, −20), and nothing else, so
/// the circle has the two cuts a trim of one needs. The gate takes it: s is no end of a or y.
/// `hold_first` lists the hold before the tangent, whose ID sorts first either way.
fn touching(a: Kind, y: Kind, a_first: bool, hold: Option<&str>, hold_first: bool) -> Document {
    let mut points = vec![
        point("s0000000", 0.0, 0.0),
        point("m0000001", 0.0, -3.0),
        point("m0000002", -3.0, -3.0),
        point("j0000001", 0.0, -25.0),
        point("j0000002", 0.0, -15.0),
    ];
    let mut lines = vec![line("j0000000", "j0000001", "j0000002")];
    let mut circles = Vec::new();
    let mut arcs = vec![arc("m0000000", "m0000001", "s0000000", "m0000002")];
    match a {
        Kind::Line => {
            points.extend([point("p0000001", -20.0, 0.0), point("p0000002", 20.0, 0.0)]);
            lines.push(line("a0000000", "p0000001", "p0000002"));
        }
        Kind::Arc => {
            points.extend([
                point("p0000000", 0.0, -10.0),
                point("p0000001", 10.0, -10.0),
                point("p0000002", -10.0, -10.0),
            ]);
            arcs.push(arc("a0000000", "p0000000", "p0000001", "p0000002"));
        }
        Kind::Circle => {
            points.push(point("p0000000", 0.0, -10.0));
            circles.push(circle("a0000000", "p0000000", 10.0));
        }
    }
    match y {
        Kind::Line => {
            points.extend([point("q0000001", -30.0, 0.0), point("q0000002", 30.0, 0.0)]);
            lines.push(line("y0000000", "q0000001", "q0000002"));
        }
        Kind::Arc => {
            points.extend([
                point("q0000000", 0.0, 5.0),
                point("q0000001", -5.0, 5.0),
                point("q0000002", 5.0, 5.0),
            ]);
            arcs.push(arc("y0000000", "q0000000", "q0000001", "q0000002"));
        }
        Kind::Circle => {
            points.push(point("q0000000", 0.0, 5.0));
            circles.push(circle("y0000000", "q0000000", 5.0));
        }
    }
    // Each line runs along +x: y's round is on a's left, and a's on y's right.
    let side = match (a, y) {
        (Kind::Line, _) => "left",
        (_, Kind::Line) => "right",
        _ => "outside",
    };
    let (first, second) = if a_first {
        ("a0000000", "y0000000")
    } else {
        ("y0000000", "a0000000")
    };
    let edge = tangent("k0000000", first, second, side);
    let mut constraints = vec![on("h0000000", "s0000000", "a0000000")];
    match hold {
        Some(hold) if hold_first => constraints.extend([hold.to_owned(), edge]),
        Some(hold) => constraints.extend([edge, hold.to_owned()]),
        None => constraints.push(edge),
    }
    doc(&points, &lines, &circles, &arcs, &constraints)
}

/// m's `tangent_on` at s on y: m leaves s along −x, y's own direction there +x.
fn held_by_m() -> String {
    tangent_on("k0000001", "m0000000", "s0000000", "y0000000", "opposite")
}

/// s held at the middle of y, a line.
const MIDPOINT: &str =
    r#"{"id": "k0000001", "type": "midpoint", "point": "s0000000", "line": "y0000000"}"#;

/// a split at s (a circle at (0, −20) too), and trimmed back to s from each side: each edit,
/// its parameter, how a's own piece leaves s against +x, and what the edit says.
///
/// The way it leaves s, by hand. The line runs along +x: split, or trimmed past s, a runs up
/// to s, so it leaves it back along −x; trimmed before s, it starts there, along +x. The arc
/// and the circle run counter-clockwise about (0, −10), so over s along −x: the arc split, or
/// trimmed past s, runs up to s and leaves it back along +x, and trimmed before s starts
/// there, along −x; the circle split starts at s, as its first position, along −x, and
/// trimmed on the right, before s, does too, and on the left ends there: +x.
fn cut_at_s(
    before: &Document,
    a: Kind,
) -> Vec<(&'static str, &'static str, Direction, Result<Edited, Error>)> {
    // Along a either side of s: on the line, and at (±6, −2), (±6, 8) from a's centre.
    let y = if a == Kind::Line { 0.0 } else { -2.0 };
    let x = if a == Kind::Line { 10.0 } else { 6.0 };
    let (at, split_ids, trim_ids): (&[[f64; 2]], &[&str], &[&str]) = match a {
        Kind::Line => (&[[0.0, 0.0]], &["w0000000", "w0000001"], &[]),
        Kind::Arc => (&[[0.0, 0.0]], &["w0000000"], &[]),
        // The circle's far cut, on j: a new point, on j.
        Kind::Circle => (
            &[[0.0, 0.0], [0.0, -20.0]],
            &["w0000000", "w0000001"],
            &["w0000000", "w0000001"],
        ),
    };
    let split = match a {
        Kind::Line | Kind::Circle => Direction::Opposite,
        Kind::Arc => Direction::Same,
    };
    vec![
        (
            "split",
            "at.0",
            split,
            split_at(before, at, split_ids).map(|s| s.edited),
        ),
        (
            "trim",
            "pick",
            Direction::Opposite,
            trim_at(before, [x, y], trim_ids).map(|t| t.edited),
        ),
        (
            "trim",
            "pick",
            Direction::Same,
            trim_at(before, [-x, y], trim_ids).map(|t| t.edited),
        ),
    ]
}

#[test]
fn a_curve_cut_at_a_point_held_on_its_tangent_is_tangent_there_for_each_pair() {
    // Every pair, the tangent's curves either way round, the tangent or the hold listed
    // first, a split, and a trim from either side: a's piece ends at s, which m's tangent_on
    // holds on y, or a midpoint at the middle of the line y, so a's edge tangency with y is
    // that piece's tangent_on there, keeping its ID, and the hold stays as it was. s's `on`
    // goes, s now a's own end. y's own direction at s is +x, whatever y is.
    for (a, y) in PAIRS {
        for hold in [held_by_m(), MIDPOINT.to_owned()] {
            if hold == MIDPOINT && y != Kind::Line {
                continue;
            }
            for (a_first, hold_first) in
                [(true, true), (true, false), (false, true), (false, false)]
            {
                let before = touching(a, y, a_first, Some(&hold), hold_first);
                for (edit, _, direction, result) in cut_at_s(&before, a) {
                    let case = format!("{a:?} with {y:?}, {edit}, {hold}");
                    let done = result.unwrap_or_else(|e| panic!("{case}: {e:?}"));
                    gated(&before, &done.sketch);
                    assert_eq!(
                        form(&done.sketch, "k0000000"),
                        &tangent_there("a0000000", "s0000000", "y0000000", direction),
                        "{case}"
                    );
                    assert_eq!(
                        form(&done.sketch, "k0000001"),
                        form(sketch_of(&before), "k0000001"),
                        "{case}"
                    );
                    assert!(done.modified.contains(&id("k0000000")), "{case}");
                    assert!(!done.modified.contains(&id("k0000001")), "{case}");
                    assert!(done.removed.contains(&id("h0000000")), "{case}");
                    let tangencies = |sketch: &Sketch| {
                        let edge = |f: &Form| matches!(f, Form::Tangent { .. });
                        let on = |f: &Form| matches!(f, Form::TangentOn { .. });
                        let count = |is: &dyn Fn(&Form) -> bool| {
                            sketch.constraints.iter().filter(|c| is(&c.form)).count()
                        };
                        (count(&edge), count(&on))
                    };
                    let (edges, ons) = tangencies(sketch_of(&before));
                    assert_eq!(tangencies(&done.sketch), (edges - 1, ons + 1), "{case}");
                }
            }
        }
    }
}

#[test]
fn a_curve_cut_where_an_on_holds_the_point_on_its_tangent_is_refused_for_each_pair() {
    // The same with an `on` holding s on y in place of m's tangent_on, whose refusal says
    // the two are one tangent_on (#498).
    for (a, y) in PAIRS {
        let held = on("k0000001", "s0000000", "y0000000");
        let before = touching(a, y, true, Some(&held), false);
        for (edit, parameter, _, result) in cut_at_s(&before, a) {
            refused(
                &before,
                &result.unwrap_err(),
                edit,
                parameter,
                ["k0000000", "a0000000", "y0000000"],
                "k0000001",
            );
        }
    }
    // An `on` beside m's tangent_on, or beside the midpoint, either listed first: the `on` is
    // still one with the tangency (beside a's own tangent_on the solve finds it redundant), so
    // refused, naming the `on`, without which the edit would go.
    for (a, y, hold) in [
        (Kind::Line, Kind::Circle, held_by_m()),
        (Kind::Arc, Kind::Line, MIDPOINT.to_owned()),
    ] {
        for on_first in [true, false] {
            let mut before = touching(a, y, true, Some(&hold), false);
            let extra = on("k0000002", "s0000000", "y0000000");
            let place = if on_first { 0 } else { 3 };
            insert(&mut before, place, &extra);
            gated(&before, sketch_of(&before));
            for (edit, parameter, _, result) in cut_at_s(&before, a) {
                refused(
                    &before,
                    &result.unwrap_err(),
                    edit,
                    parameter,
                    ["k0000000", "a0000000", "y0000000"],
                    "k0000002",
                );
            }
        }
    }
}

#[test]
fn a_circle_split_at_two_held_points_is_refused_at_the_one_thats_wrong() {
    // Circle a of radius 10 about (0, −10), split at (0, −20) and s, the origin, each a point
    // held on it; s held on the circle y, edge tangent to a, by an `on` as well. What's wrong
    // is at s: `at.1`, and split the other way round, `at.0`.
    let mut before = touching(
        Kind::Circle,
        Kind::Circle,
        true,
        Some(&on("k0000001", "s0000000", "y0000000")),
        false,
    );
    insert(&mut before, 0, &on("h0000001", "j0000003", "a0000000"));
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    let mut far = sketch.points[0].clone();
    far.id = id("j0000003");
    far.y = Coordinate::new(-20.0).unwrap();
    sketch.points.push(far);
    gated(&before, sketch_of(&before));
    let (s, far) = ([0.0, 0.0], [0.0, -20.0]);
    for (at, parameter) in [([far, s], "at.1"), ([s, far], "at.0")] {
        refused(
            &before,
            &split_at(&before, &at, &["w0000000"]).unwrap_err(),
            "split",
            parameter,
            ["k0000000", "a0000000", "y0000000"],
            "k0000001",
        );
    }
}

// ---- a held contact the solve left the end beside (#844)

/// s, and the points of the arcs that start there, m and [`any_of`]'s n.
const WITH_S: [&str; 5] = ["s0000000", "m0000001", "m0000002", "n0000001", "n0000002"];

/// `before` with s, and the arcs that start there whole, `d` mm along a: along the line, or
/// turned about (0, −10), the centre of a's round, clockwise. So s is on a, those arcs touch a
/// there and nowhere else, and y still touches it at the origin, as a solve leaves an end held
/// on both, about √(2r · 1e-10) mm along from where they touch.
fn slid(mut before: Document, a: Kind, d: f64) -> Document {
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    for p in &mut sketch.points {
        if WITH_S.contains(&p.id.as_str()) {
            let (x, y) = (p.x.mm(), p.y.mm());
            let (x, y) = if a == Kind::Line {
                (x + d, y)
            } else {
                let (sin, cos, up) = (libm::sin(d / 10.0), libm::cos(d / 10.0), y + 10.0);
                (x * cos + up * sin, up * cos - x * sin - 10.0)
            };
            (p.x, p.y) = (Coordinate::new(x).unwrap(), Coordinate::new(y).unwrap());
        }
    }
    gated(&before, sketch_of(&before));
    before
}

/// Fails unless every point of `before` still in `after` is where it was, bit for bit.
#[track_caller]
fn nothing_moved(before: &Document, after: &Sketch) {
    for was in &sketch_of(before).points {
        if let Some(now) = after.points.iter().find(|p| p.id == was.id) {
            let bits = |p: &SketchPoint| (p.x.mm().to_bits(), p.y.mm().to_bits());
            assert_eq!(bits(was), bits(now), "{} moved", was.id);
        }
    }
}

/// How far along a from where y touches it the held end is drawn, either way: past the
/// 1e-7 mm of one place, at a solve's most (3.2e-4 mm at a radius of 500), and as a file no
/// solve has met.
const ALONG: [f64; 6] = [3e-5, -3e-5, 3e-4, -3e-4, 0.5, -0.5];

#[test]
fn a_trim_back_to_a_held_contact_ends_at_the_held_end_from_either_side() {
    // y is held tangent to a, so the two touch at one place, and s, which m starts at, is held
    // on both, so s is that place, wherever it's drawn. A trim from either side ends a there,
    // and at no new point beside it: what it gives where s is drawn on the contact exactly.
    for (a, y) in PAIRS {
        for hold in [held_by_m(), MIDPOINT.to_owned()] {
            if hold == MIDPOINT && y != Kind::Line {
                continue;
            }
            for d in ALONG {
                let before = slid(touching(a, y, true, Some(&hold), false), a, d);
                for (_, _, direction, result) in cut_at_s(&before, a).into_iter().skip(1) {
                    let case = format!("{a:?} with {y:?}, {d} along, {direction:?}, {hold}");
                    let done = result.unwrap_or_else(|e| panic!("{case}: {e:?}"));
                    gated(&before, &done.sketch);
                    nothing_moved(&before, &done.sketch);
                    assert_eq!(
                        form(&done.sketch, "k0000000"),
                        &tangent_there("a0000000", "s0000000", "y0000000", direction),
                        "{case}"
                    );
                    assert_eq!(
                        form(&done.sketch, "k0000001"),
                        form(sketch_of(&before), "k0000001"),
                        "{case}"
                    );
                    assert!(done.removed.contains(&id("h0000000")), "{case}");
                    // The circle's other end is a new point, on j; a line and an arc have none.
                    let new = if a == Kind::Circle { 2 } else { 0 };
                    assert_eq!(done.added.len(), new, "{case}: {:?}", done.added);
                }
            }
        }
    }
}

#[test]
fn a_trim_back_to_a_contact_an_on_holds_the_end_at_is_refused_from_either_side() {
    // The same with an `on` holding s on y: from either side the piece ends at s, where that
    // `on` and the tangency are one tangent_on, in the words of the exact drawing.
    for (a, y) in PAIRS {
        let held = on("k0000001", "s0000000", "y0000000");
        for d in ALONG {
            let before = slid(touching(a, y, true, Some(&held), false), a, d);
            for (edit, parameter, _, result) in cut_at_s(&before, a).into_iter().skip(1) {
                refused(
                    &before,
                    &result.unwrap_err(),
                    edit,
                    parameter,
                    ["k0000000", "a0000000", "y0000000"],
                    "k0000001",
                );
            }
        }
    }
}

#[test]
fn a_line_trimmed_back_to_its_own_middle_held_on_its_tangent_ends_there() {
    // s at the middle of a, the line trimmed, by a midpoint, and held on y by m. The midpoint
    // holds s on a as an `on` does, so s is where y touches a. It goes with the end trimmed
    // away, as a midpoint does (`f0d30cb570`).
    for d in ALONG {
        let mut before = touching(Kind::Line, Kind::Circle, true, Some(&held_by_m()), false);
        let Operation::Sketch(sketch) = &mut before.features[0].operation else {
            panic!("not a sketch");
        };
        sketch.constraints.retain(|c| c.id != id("h0000000"));
        let middle = MIDPOINT
            .replace("k0000001", "h0000000")
            .replace("y0000000", "a0000000");
        insert(&mut before, 0, &middle);
        let before = slid(before, Kind::Line, d);
        for (_, _, direction, result) in cut_at_s(&before, Kind::Line).into_iter().skip(1) {
            let done = result.unwrap_or_else(|e| panic!("{d} along: {e:?}"));
            gated(&before, &done.sketch);
            nothing_moved(&before, &done.sketch);
            assert_eq!(
                form(&done.sketch, "k0000000"),
                &tangent_there("a0000000", "s0000000", "y0000000", direction),
                "{d} along"
            );
            assert!(done.removed.contains(&id("h0000000")), "{d} along");
            assert!(done.added.is_empty(), "{d} along: {:?}", done.added);
        }
    }
}

#[test]
fn a_circle_whose_one_cut_is_a_held_contact_is_removed_whole() {
    // Circle a touches y at one place, where m starts, held on both: one cut, so a goes whole
    // (`testTrimCircleEnd`), and isn't left as the arc between the end and the contact.
    for y in [Kind::Line, Kind::Arc, Kind::Circle] {
        for d in ALONG {
            let mut before = touching(Kind::Circle, y, true, Some(&held_by_m()), false);
            let Operation::Sketch(sketch) = &mut before.features[0].operation else {
                panic!("not a sketch");
            };
            sketch.lines.retain(|l| l.id != id("j0000000"));
            let before = slid(before, Kind::Circle, d);
            let done = trim_at(&before, [0.0, -20.0], &[]).unwrap();
            assert!(
                done.pieces.is_empty(),
                "{y:?}, {d} along: {:?}",
                done.pieces
            );
            assert!(
                done.edited
                    .sketch
                    .circles
                    .iter()
                    .all(|c| c.id != id("a0000000"))
            );
            gated(&before, &done.edited.sketch);
        }
    }
}

/// `before` trimmed back to y from the side of a where the contact, the origin, is nearer the
/// pick than s, `d` along: the new end's place, which is the one new point, and the edited
/// sketch, in which that end is a's, tangent on y.
#[track_caller]
fn ends_at_the_contact(before: &Document, a: Kind, d: f64) -> ([f64; 2], Sketch) {
    let y = if a == Kind::Line { 0.0 } else { -2.0 };
    let x = if a == Kind::Line { 10.0 } else { 6.0 };
    let done = trim_at(before, [-x * d.signum(), y], &["w0000000"]).unwrap();
    let sketch = done.edited.sketch;
    gated(before, &sketch);
    nothing_moved(before, &sketch);
    let Form::TangentOn {
        a: piece, at, b, ..
    } = form(&sketch, "k0000000")
    else {
        panic!("{:?}", form(&sketch, "k0000000"));
    };
    assert_eq!(
        (piece, at, b),
        (
            &element("a0000000"),
            &element("w0000000"),
            &element("y0000000")
        )
    );
    let new = sketch
        .points
        .iter()
        .find(|p| p.id == id("w0000000"))
        .unwrap();
    ([new.x.mm(), new.y.mm()], sketch.clone())
}

#[test]
fn a_point_no_curve_ends_at_or_an_end_held_on_one_curve_alone_ends_no_piece_at_the_contact() {
    // Without all three, that s ends a curve, is held on a, and is held on y, nothing says s is
    // where the two touch: the trim ends at the contact, the origin, at a new point, tangent on
    // y there, and s is as it was.
    let held = on("k0000001", "s0000000", "y0000000");
    for (a, y) in [
        (Kind::Line, Kind::Circle),
        (Kind::Arc, Kind::Line),
        (Kind::Arc, Kind::Circle),
    ] {
        for d in ALONG {
            for case in ["no curve ends there", "not on y", "not on a"] {
                let hold = (case != "not on y").then_some(held.as_str());
                let mut before = touching(a, y, true, hold, false);
                let Operation::Sketch(sketch) = &mut before.features[0].operation else {
                    panic!("not a sketch");
                };
                match case {
                    "no curve ends there" => sketch.arcs.retain(|c| c.id != id("m0000000")),
                    "not on a" => sketch.constraints.retain(|c| c.id != id("h0000000")),
                    _ => {}
                }
                let before = slid(before, a, d);
                let (at, after) = ends_at_the_contact(&before, a, d);
                assert!(
                    libm::hypot(at[0], at[1]) < 1e-12,
                    "{a:?} with {y:?}, {d} along, {case}: {at:?}"
                );
                for k in ["h0000000", "k0000001"] {
                    let was = sketch_of(&before)
                        .constraints
                        .iter()
                        .find(|c| c.id == id(k));
                    let now = after.constraints.iter().find(|c| c.id == id(k));
                    assert_eq!(was, now, "{a:?} with {y:?}, {d} along, {case}");
                }
            }
        }
    }
}

#[test]
fn an_end_held_on_both_but_drawn_off_the_trimmed_curve_leaves_the_contacts_cut() {
    // s is drawn 2e-7 mm off the line, past the 1e-7 mm of an end's cut, so it's no cut as
    // drawn: ending a there would draw the piece elsewhere. The contact's cut stands.
    for d in ALONG {
        let mut before = slid(
            touching(Kind::Line, Kind::Circle, true, Some(&held_by_m()), false),
            Kind::Line,
            d,
        );
        let Operation::Sketch(sketch) = &mut before.features[0].operation else {
            panic!("not a sketch");
        };
        for p in &mut sketch.points {
            if WITH_S.contains(&p.id.as_str()) {
                p.y = Coordinate::new(p.y.mm() - 2e-7).unwrap();
            }
        }
        let (at, _) = ends_at_the_contact(&before, Kind::Line, d);
        assert_eq!(at, [0.0, 0.0], "{d} along");
    }
}

#[test]
fn an_end_held_on_both_but_drawn_past_the_trimmed_lines_end_leaves_the_contacts_cut() {
    // s is drawn at (25, 0), 5 mm past the line's end: no cut as drawn, so not where the two
    // touch, and the contact, the origin, is the cut.
    let before = slid(
        touching(Kind::Line, Kind::Circle, true, Some(&held_by_m()), false),
        Kind::Line,
        25.0,
    );
    let (at, _) = ends_at_the_contact(&before, Kind::Line, 25.0);
    assert_eq!(at, [0.0, 0.0]);
}

#[test]
fn an_end_of_an_arc_with_no_sweep_doesnt_take_the_contacts_cut_away() {
    // Arc b about (0, −3) from s, the origin, to (0, 2): both ends straight up from its centre,
    // so it has no circle, and cuts nothing. s is held on the line and on y all the same. The
    // line still ends where y touches it, at the origin, and isn't removed whole, whether the
    // two are held tangent or only drawn touching.
    let holds = [
        on("k0000001", "s0000000", "a0000000"),
        on("k0000002", "s0000000", "y0000000"),
    ];
    let edge = tangent("k0000000", "y0000000", "a0000000", "left");
    for constraints in [holds.to_vec(), [vec![edge], holds.to_vec()].concat()] {
        let before = doc(
            &[
                point("p0000001", -20.0, 0.0),
                point("p0000002", 20.0, 0.0),
                point("q0000000", 0.0, 5.0),
                point("s0000000", 0.0, 0.0),
                point("b0000001", 0.0, -3.0),
                point("b0000002", 0.0, 2.0),
            ],
            &[line("a0000000", "p0000001", "p0000002")],
            &[circle("y0000000", "q0000000", 5.0)],
            &[arc("b0000000", "b0000001", "s0000000", "b0000002")],
            &constraints,
        );
        for (pick, end) in [([10.0, 0.0], 1), ([-10.0, 0.0], 0)] {
            let left = left_of(&before, "a0000000", pick);
            assert_eq!(left.len(), 2, "gone whole: {pick:?}, {constraints:?}");
            assert_eq!(left[end].1, [0.0, 0.0], "{pick:?}, {constraints:?}");
        }
    }
}

/// Where the circle of radius 5 about (0, 5) is, `x` along from its lowest point, the origin.
fn on_circle(x: f64) -> [f64; 2] {
    [x, 5.0 - libm::sqrt(25.0 - x * x)]
}

#[test]
fn a_held_tangent_arcs_own_end_drawn_on_the_line_gives_way_to_the_held_end() {
    // y, an arc held tangent to the line, ends 2e-4 mm past the contact, 4e-9 mm off the line,
    // nothing holding it there; s, held on both, is at 3e-4. The trim ends at s, not where y
    // ends.
    let mut before = touching(Kind::Line, Kind::Arc, true, Some(&held_by_m()), false);
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    let end = on_circle(2e-4);
    let last = sketch.points.iter_mut().find(|p| p.id == id("q0000002"));
    let last = last.unwrap();
    (last.x, last.y) = (
        Coordinate::new(end[0]).unwrap(),
        Coordinate::new(end[1]).unwrap(),
    );
    let before = slid(before, Kind::Line, 3e-4);
    assert_eq!(left_of(&before, "a0000000", [-10.0, 0.0])[0].0, "s0000000");
}

/// Line a from (0, 0) to (40, 0), touched from above by the circle c about (10, 5), radius 5,
/// at (10, 0) (`k0000000`), and from below by the circle e about (30, −4), radius 4, at (30, 0)
/// (`k0000001`). m, an arc a quarter turn from s, (`s` , 0), about (`s`, −3), is tangent on c
/// at s; n, one from t, (`t`, 0), about (`t`, 3), is tangent on e at t; s and t are held on a.
fn two_contacts(s: f64, t: f64) -> Document {
    doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 40.0, 0.0),
            point("q0000000", 10.0, 5.0),
            point("q0000001", 30.0, -4.0),
            point("s0000000", s, 0.0),
            point("m0000001", s, -3.0),
            point("m0000002", s - 3.0, -3.0),
            point("t0000000", t, 0.0),
            point("n0000001", t, 3.0),
            point("n0000002", t + 3.0, 3.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        &[
            circle("c0000000", "q0000000", 5.0),
            circle("e0000000", "q0000001", 4.0),
        ],
        &[
            arc("m0000000", "m0000001", "s0000000", "m0000002"),
            arc("n0000000", "n0000001", "t0000000", "n0000002"),
        ],
        &[
            on("h0000000", "s0000000", "a0000000"),
            on("h0000001", "t0000000", "a0000000"),
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent("k0000001", "a0000000", "e0000000", "right"),
            tangent_on("k0000002", "m0000000", "s0000000", "c0000000", "opposite"),
            tangent_on("k0000003", "n0000000", "t0000000", "e0000000", "opposite"),
        ],
    )
}

#[test]
fn each_of_two_tangent_cutters_gives_way_to_its_own_held_end_alone() {
    // Picked at (20, 0), a is cut back to s on one side and t on the other. c runs along +x at
    // s, where a's first piece leaves it back along −x: opposite; e runs along −x at t (it's
    // about a centre below), where the second piece leaves t along +x: opposite too.
    for (s, t) in [
        (10.00003, 29.99997),
        (9.9997, 30.0003),
        (10.5, 29.5),
        (9.5, 30.5),
    ] {
        let before = two_contacts(s, t);
        let done = trim_at(&before, [20.0, 0.0], &["w0000000"]).unwrap();
        let sketch = &done.edited.sketch;
        gated(&before, sketch);
        nothing_moved(&before, sketch);
        assert_eq!(done.pieces, ids(&["a0000000", "w0000000"]), "{s}, {t}");
        for (k, piece, at, b) in [
            ("k0000000", "a0000000", "s0000000", "c0000000"),
            ("k0000001", "w0000000", "t0000000", "e0000000"),
        ] {
            assert_eq!(
                form(sketch, k),
                &tangent_there(piece, at, b, Direction::Opposite),
                "{s}, {t}"
            );
        }
        // Without t on e, e gives way to nothing: its contact, (30, 0), is its cut, where that's
        // nearer the pick than t; and c still gives way to s.
        if t > 30.0 {
            let mut before = before;
            let Operation::Sketch(sketch) = &mut before.features[0].operation else {
                panic!("not a sketch");
            };
            sketch.constraints.retain(|c| c.id != id("k0000003"));
            let done = trim_at(&before, [20.0, 0.0], &["w0000000", "w0000001"]).unwrap();
            let sketch = &done.edited.sketch;
            gated(&before, sketch);
            assert_eq!(
                form(sketch, "k0000000"),
                &tangent_there("a0000000", "s0000000", "c0000000", Direction::Opposite),
                "{s}, {t}"
            );
            assert_eq!(
                form(sketch, "k0000001"),
                &tangent_there("w0000001", "w0000000", "e0000000", Direction::Opposite),
                "{s}, {t}"
            );
            let new = sketch
                .points
                .iter()
                .find(|p| p.id == id("w0000000"))
                .unwrap();
            assert_eq!((new.x.mm(), new.y.mm()), (30.0, 0.0), "{s}, {t}");
        }
    }
}

#[test]
fn of_two_ends_held_on_both_the_nearer_the_pick_is_the_end() {
    // s and t both held on a and on c, tangent there: each is a cut, the contact between them
    // none. A trim from the left ends at s, one from the right at t, and one between, on either
    // side of the contact, takes a's part between them out. (e, which would cut a at (30, 0), goes.)
    let mut before = two_contacts(9.99997, 10.00003);
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    sketch
        .constraints
        .retain(|c| !["k0000001", "k0000003"].contains(&c.id.as_str()));
    sketch.circles.retain(|c| c.id != id("e0000000"));
    insert(
        &mut before,
        3,
        &tangent_on("k0000003", "n0000000", "t0000000", "c0000000", "same"),
    );
    gated(&before, sketch_of(&before));
    for (pick, ends) in [
        (5.0, vec![("s0000000", "p0000001")]),
        (20.0, vec![("p0000000", "t0000000")]),
        (
            9.99999,
            vec![("p0000000", "s0000000"), ("t0000000", "p0000001")],
        ),
        (
            10.00001,
            vec![("p0000000", "s0000000"), ("t0000000", "p0000001")],
        ),
    ] {
        let new: &[&str] = if ends.len() == 2 { &["w0000000"] } else { &[] };
        let done = trim_at(&before, [pick, 0.0], new).unwrap();
        let sketch = &done.edited.sketch;
        gated(&before, sketch);
        nothing_moved(&before, sketch);
        for (piece, (from, to)) in done.pieces.iter().zip(&ends) {
            let line = sketch.lines.iter().find(|l| &l.id == piece).unwrap();
            assert_eq!(
                (line.from.as_str(), line.to.as_str()),
                (*from, *to),
                "{pick}"
            );
        }
        assert_eq!(done.pieces.len(), ends.len(), "{pick}");
    }
}

#[test]
fn a_cutter_held_tangent_but_drawn_crossing_gives_way_to_the_held_end_too() {
    // y's centre drawn at (0, 4.9), so it crosses the line at (±0.995, 0), as a file no solve has
    // met can; s is drawn between them, at (0.5, 0). The file says the two touch, at s.
    let mut before = touching(Kind::Line, Kind::Circle, true, Some(&held_by_m()), false);
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    let centre = sketch
        .points
        .iter_mut()
        .find(|p| p.id == id("q0000000"))
        .unwrap();
    centre.y = Coordinate::new(4.9).unwrap();
    let before = slid(before, Kind::Line, 0.5);
    assert_eq!(left_of(&before, "a0000000", [-10.0, 0.0])[0].0, "s0000000");
    assert_eq!(left_of(&before, "a0000000", [10.0, 0.0])[1].0, "s0000000");
}

#[test]
fn an_arc_trimmed_in_two_beside_an_on_is_refused_though_its_second_piece_starts_at_the_held_end() {
    // Line d up x = 8 crosses a at (8, −4). Picked between it and s, at x = 4, a's second piece
    // starts at s, which an `on` holds on y: that and the tangency are one tangent_on.
    for d in ALONG {
        let held = on("k0000001", "s0000000", "y0000000");
        let mut before = touching(Kind::Arc, Kind::Circle, true, Some(&held), false);
        let upright = doc(
            &[point("d0000001", 8.0, -6.0), point("d0000002", 8.0, 4.0)],
            &[line("d0000000", "d0000001", "d0000002")],
            &[],
            &[],
            &[],
        );
        let upright = sketch_of(&upright).clone();
        let Operation::Sketch(sketch) = &mut before.features[0].operation else {
            panic!("not a sketch");
        };
        sketch.points.extend(upright.points);
        sketch.lines.extend(upright.lines);
        let before = slid(before, Kind::Arc, d);
        let pick = [4.0, libm::sqrt(84.0) - 10.0];
        let error =
            with_ids(|ids| trim(sketch_of(&before), &id("a0000000"), pick, ids)).unwrap_err();
        refused(
            &before,
            &error,
            "trim",
            "pick",
            ["k0000000", "a0000000", "y0000000"],
            "k0000001",
        );
    }
}

#[test]
fn a_trim_back_to_a_held_end_that_removes_another_tangencys_contact_is_refused() {
    // Arc a, the half of the circle of radius 10 about (0, −10); m starts at s, the origin, held
    // on a. t, along (0.8, −0.6) from (14, −8), touches a's circle at (6, −2), short of its own
    // start. Picked at (8, −4), a keeps s to (−10, −10), which t doesn't touch.
    let before = doc(
        &[
            point("s0000000", 0.0, 0.0),
            point("m0000001", 0.0, -3.0),
            point("m0000002", -3.0, -3.0),
            point("p0000000", 0.0, -10.0),
            point("p0000001", 10.0, -10.0),
            point("p0000002", -10.0, -10.0),
            point("t0000001", 14.0, -8.0),
            point("t0000002", 22.0, -14.0),
        ],
        &[line("t0000000", "t0000001", "t0000002")],
        &[],
        &[
            arc("m0000000", "m0000001", "s0000000", "m0000002"),
            arc("a0000000", "p0000000", "p0000001", "p0000002"),
        ],
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "a0000000", "t0000000", "right"),
        ],
    );
    assert_eq!(
        trim_at(&before, [8.0, -4.0], &[]).unwrap_err().message(),
        "trimming arc a0000000 there would leave constraint k0000000, an edge tangency with t0000000, on no piece of it"
    );
}

#[test]
fn rounds_drawn_on_one_circle_touch_at_no_one_place_so_the_cutters_ends_still_cut() {
    // Arc a, the half of the circle of radius 10 about (0, −10) over the origin, and arc y, of
    // the same circle about the same centre, from (10 sin θ, 10 cos θ − 10) at θ = −0.3 round to
    // (−10, −10), said to be tangent. s, held on both, is on the circle anywhere, so it isn't
    // where they touch, and y's end on a cuts it, as an overlap's does.
    let end = [-10.0 * libm::sin(0.3), 10.0 * libm::cos(0.3) - 10.0];
    let mut before = touching(Kind::Arc, Kind::Arc, true, Some(&held_by_m()), false);
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    for (p, at) in [
        ("q0000000", [0.0, -10.0]),
        ("q0000001", end),
        ("q0000002", [-10.0, -10.0]),
    ] {
        let p = sketch.points.iter_mut().find(|q| q.id == id(p)).unwrap();
        (p.x, p.y) = (
            Coordinate::new(at[0]).unwrap(),
            Coordinate::new(at[1]).unwrap(),
        );
    }
    // Picked between y's end and (−10, −10): a runs up to y's end, not on to s.
    let at = [-10.0 * libm::sin(0.8), 10.0 * libm::cos(0.8) - 10.0];
    let done = with_ids(|ids| trim(sketch_of(&before), &id("a0000000"), at, ids)).unwrap();
    let a = done
        .edited
        .sketch
        .arcs
        .iter()
        .find(|c| c.id == id("a0000000"))
        .unwrap();
    assert_ne!(a.end, id("s0000000"));
    let new = done
        .edited
        .sketch
        .points
        .iter()
        .find(|p| p.id == a.end)
        .unwrap();
    assert!(
        libm::hypot(new.x.mm() - end[0], new.y.mm() - end[1]) < 1e-12,
        "{new:?}"
    );
}

// ---- an end held on the other curve, drawn touching it beside their contact

/// Line a from (−20, 0) to (20, 0), and arc m about `centre` from `start` to `end`,
/// counter-clockwise, s one of its two ends, held on a by `hold`, if it is.
fn arc_at_a_line(
    centre: [f64; 2],
    start: &str,
    end: &str,
    at: [[f64; 2]; 2],
    hold: Option<&str>,
) -> Document {
    doc(
        &[
            point("p0000001", -20.0, 0.0),
            point("p0000002", 20.0, 0.0),
            point("m0000001", centre[0], centre[1]),
            point(start, at[0][0], at[0][1]),
            point(end, at[1][0], at[1][1]),
        ],
        &[line("a0000000", "p0000001", "p0000002")],
        &[],
        &[arc("m0000000", "m0000001", start, end)],
        &hold.map(str::to_owned).into_iter().collect::<Vec<_>>(),
    )
}

/// The ends of `curve`, a line's or an arc's, and where each is; none if it's gone.
fn ends_of(sketch: &Sketch, curve: &str) -> Vec<(String, [f64; 2])> {
    let lines = sketch.lines.iter().map(|c| (&c.id, &c.from, &c.to));
    let arcs = sketch.arcs.iter().map(|c| (&c.id, &c.start, &c.end));
    let Some((_, first, second)) = lines.chain(arcs).find(|(c, ..)| **c == id(curve)) else {
        return Vec::new();
    };
    [first, second]
        .map(|end| {
            let p = sketch.points.iter().find(|p| p.id == *end).unwrap();
            (end.as_str().to_owned(), [p.x.mm(), p.y.mm()])
        })
        .to_vec()
}

/// `curve` of `before` trimmed at `pick`, what's left of it gated and nothing moved: its ends.
#[track_caller]
fn left_of(before: &Document, curve: &str, pick: [f64; 2]) -> Vec<(String, [f64; 2])> {
    let done = with_ids(|ids| trim(sketch_of(before), &id(curve), pick, ids))
        .unwrap_or_else(|e| panic!("{curve} at {pick:?}: {e:?}"));
    gated(before, &done.edited.sketch);
    nothing_moved(before, &done.edited.sketch);
    ends_of(&done.edited.sketch, curve)
}

/// Fails unless `end` is a point the trim added, at `at` to a 1e-9 mm.
#[track_caller]
fn new_at(end: &(String, [f64; 2]), at: [f64; 2]) {
    assert!(
        !["s0000000", "p0000001", "p0000002"].contains(&end.0.as_str()),
        "{end:?}"
    );
    assert!(
        libm::hypot(end.1[0] - at[0], end.1[1] - at[1]) < 1e-9,
        "{end:?} isn't {at:?}"
    );
}

#[test]
fn a_cutter_held_on_the_line_at_its_end_and_drawn_touching_it_cuts_at_that_end_alone() {
    // m, about (−0.001, −9.99999995), radius √(0.001² + 9.99999995²) = 10, starts at s, the
    // origin, and rises 5e-8 mm over the line to its top at (−0.001, 0), within the 1e-7 mm of
    // a touch. Said to be on the line, s is where they touch, so a trim from either side ends
    // at s. Unsaid, the touch at (−0.001, 0) and s are two cuts, 1e-3 mm apart.
    let drawn = |hold: Option<&str>| {
        let c = [-0.001, -9.999_999_95];
        arc_at_a_line(
            c,
            "s0000000",
            "m0000002",
            [[0.0, 0.0], [-10.001, c[1]]],
            hold,
        )
    };
    for hold in [
        on("k0000001", "s0000000", "a0000000"),
        tangent_on("k0000001", "m0000000", "s0000000", "a0000000", "opposite"),
        MIDPOINT.replace("y0000000", "a0000000"),
    ] {
        let before = drawn(Some(&hold));
        assert_eq!(
            left_of(&before, "a0000000", [-5.0, 0.0])[0].0,
            "s0000000",
            "{hold}"
        );
        assert_eq!(
            left_of(&before, "a0000000", [5.0, 0.0])[1].0,
            "s0000000",
            "{hold}"
        );
    }
    let before = drawn(None);
    new_at(&left_of(&before, "a0000000", [-5.0, 0.0])[0], [-0.001, 0.0]);
    new_at(&left_of(&before, "a0000000", [5.0, 0.0])[1], [0.0, 0.0]);
}

#[test]
fn a_cutter_that_crosses_the_line_again_past_its_held_end_cuts_there_too() {
    // About (−0.002, −9.9999998), radius 10, m rises 2e-7 mm over the line, more than a touch,
    // and comes down through it at (−0.004, 0): a crossing the drawing shows, and a cut.
    let c = [-0.002, -9.999_999_8];
    let hold = on("k0000001", "s0000000", "a0000000");
    let at = [[0.0, 0.0], [-10.002, c[1]]];
    let before = arc_at_a_line(c, "s0000000", "m0000002", at, Some(&hold));
    new_at(&left_of(&before, "a0000000", [-5.0, 0.0])[0], [-0.004, 0.0]);
    assert_eq!(left_of(&before, "a0000000", [5.0, 0.0])[1].0, "s0000000");
}

#[test]
fn a_cutters_end_said_to_be_on_the_line_and_drawn_off_it_leaves_the_touch_a_cut() {
    // m, about (0, −10), radius 10, from (10, −10) over the origin, where it touches the line,
    // to s at x = −0.003, so √(100 − 9e-6) − 10 = −4.5e-7 mm up: off the line as drawn.
    let end = [-0.003, libm::sqrt(100.0 - 9e-6) - 10.0];
    let hold = on("k0000001", "s0000000", "a0000000");
    let at = [[10.0, -10.0], end];
    let before = arc_at_a_line([0.0, -10.0], "m0000002", "s0000000", at, Some(&hold));
    new_at(&left_of(&before, "a0000000", [-5.0, 0.0])[0], [0.0, 0.0]);
    new_at(&left_of(&before, "a0000000", [5.0, 0.0])[1], [0.0, 0.0]);
}

/// #844's drawing: line a from (−20, 0) to (20, 0), touched at the origin by circle y about
/// (0, 5), radius 5; and arc m, radius 8.25, ending at s, (`d`, 0), `tangent_on` y there: about
/// the point 8.25 mm past s on the ray from (0, 5), so leaning by `d` / 5, from its right.
/// `hold` holds s on a. m is over a from s to 2 · 8.25 · `d` / √(25 + `d`²) past it.
fn leaning_arc(d: f64, hold: &str) -> Document {
    let away = 8.25 / libm::hypot(d, 5.0);
    let centre = [d + away * d, -5.0 * away];
    doc(
        &[
            point("p0000001", -20.0, 0.0),
            point("p0000002", 20.0, 0.0),
            point("q0000000", 0.0, 5.0),
            point("m0000001", centre[0], centre[1]),
            point("m0000002", centre[0] + 8.25, centre[1]),
            point("s0000000", d, 0.0),
        ],
        &[line("a0000000", "p0000001", "p0000002")],
        &[circle("y0000000", "q0000000", 5.0)],
        &[arc("m0000000", "m0000001", "m0000002", "s0000000")],
        &[
            hold.to_owned(),
            tangent("k0000000", "y0000000", "a0000000", "left"),
            tangent_on("k0000002", "m0000000", "s0000000", "y0000000", "same"),
        ],
    )
}

/// Where that arc is picked to be trimmed: an eighth of a turn from its start.
fn an_eighth_on(before: &Document) -> [f64; 2] {
    let sketch = sketch_of(before);
    let centre = sketch.points.iter().find(|p| p.id == id("m0000001"));
    let along = 8.25 * libm::sqrt(0.5);
    [
        centre.unwrap().x.mm() + along,
        centre.unwrap().y.mm() + along,
    ]
}

/// Each way #844's s can be held on the line: by an `on`, or at its middle.
fn held_on_the_line() -> [String; 2] {
    [
        on("k0000001", "s0000000", "a0000000"),
        MIDPOINT.replace("y0000000", "a0000000"),
    ]
}

#[test]
fn an_arc_ending_at_a_held_contact_and_leaning_over_the_line_cuts_it_at_that_end_alone() {
    // The arc that ends at s is a cutter too, and drawn leaning it touches the line again,
    // 8.25 · d / 5 past s: 4.95e-5 mm for d = 3e-5, 1.5e-10 mm deep, and ten times that, 1.5e-8
    // deep, for 3e-4. The trim ends at s from both sides, as where s is drawn on the contact.
    for hold in held_on_the_line() {
        for d in [0.0, 3e-5, 3e-4] {
            let before = leaning_arc(d, &hold);
            let case = format!("{d}, {hold}");
            assert_eq!(
                left_of(&before, "a0000000", [-10.0, 0.0])[0].0,
                "s0000000",
                "{case}"
            );
            assert_eq!(
                left_of(&before, "a0000000", [10.0, 0.0])[1].0,
                "s0000000",
                "{case}"
            );
        }
        // Half a millimetre along, m is 0.041 mm over the line, which it crosses again
        // 2 · 8.25 · 0.5 / √25.25 = 1.6418113638 mm past s: a cut the drawing shows.
        let before = leaning_arc(0.5, &hold);
        assert_eq!(
            left_of(&before, "a0000000", [-10.0, 0.0])[0].0,
            "s0000000",
            "{hold}"
        );
        new_at(
            &left_of(&before, "a0000000", [10.0, 0.0])[1],
            [2.141_811_363_8, 0.0],
        );
    }
}

#[test]
fn an_arc_ending_at_a_held_contact_and_leaning_over_the_line_is_trimmed_whole() {
    // The same arc trimmed, picked an eighth of a turn from its start: the line and the circle
    // meet it at its own end alone, so nothing cuts it, and it goes whole. From half a
    // millimetre along, the line crosses it before its end, and the part past that is left.
    for hold in held_on_the_line() {
        for d in [0.0, 3e-5, 3e-4] {
            let before = leaning_arc(d, &hold);
            assert_eq!(
                left_of(&before, "m0000000", an_eighth_on(&before)),
                [],
                "{d}, {hold}"
            );
        }
        let before = leaning_arc(0.5, &hold);
        let left = left_of(&before, "m0000000", an_eighth_on(&before));
        new_at(&left[0], [2.141_811_363_8, 0.0]);
        assert_eq!(left[1].0, "s0000000", "{hold}");
    }
}

#[test]
fn an_arcs_end_held_on_other_curves_alone_leaves_its_contact_with_the_line_a_cut() {
    // #844's arc, its end s held on the circle and on the x axis, along which the line's drawn,
    // but not on the line: nothing says s is where the two touch, so the line ends at the arc's
    // contact, 8.25 · d / 5 = 4.95e-4 mm past s, and at the circle's from the other side. The arc
    // trimmed keeps its part from there to s.
    let before = leaning_arc(3e-4, &on("k0000001", "s0000000", "x_axis"));
    new_at(&left_of(&before, "a0000000", [-10.0, 0.0])[0], [0.0, 0.0]);
    new_at(
        &left_of(&before, "a0000000", [10.0, 0.0])[1],
        [7.95e-4, 0.0],
    );
    let left = left_of(&before, "m0000000", an_eighth_on(&before));
    new_at(&left[0], [7.95e-4, 1.485e-8]);
    assert_eq!(left[1].0, "s0000000");
}

#[test]
fn an_arc_with_both_ends_on_the_line_and_one_held_cuts_it_at_both() {
    // m, about (0, −10), from (1e-3, 0) over its contact with the line to s, (−1e-3, 0), held on
    // the line. Both ends cut it, the contact between them no more: from the right the line ends
    // at a new point where m starts, which nothing holds on it.
    let at = [[1e-3, 0.0], [-1e-3, 0.0]];
    let hold = on("k0000001", "s0000000", "a0000000");
    let before = arc_at_a_line([0.0, -10.0], "m0000002", "s0000000", at, Some(&hold));
    assert_eq!(left_of(&before, "a0000000", [-5.0, 0.0])[0].0, "s0000000");
    new_at(&left_of(&before, "a0000000", [5.0, 0.0])[1], [1e-3, 0.0]);
}

#[test]
fn a_line_that_ends_on_a_circle_it_touches_beside_that_end_is_trimmed_whole() {
    // a from s, the origin, to (20, 0), and circle y about (0.0005, 5), radius
    // √(0.0005² + 5²): through s, and 2.5e-8 mm under the line at (0.0005, 0), a touch. With s
    // said to be on y, that's where they touch, so a trim of a takes it whole; unsaid, the 5e-4
    // mm from s to the touch is left. And said, but drawn off y (about (0.002, 5), radius 5, 4e-7
    // mm from s), the touch at (0.002, 0) is a cut.
    let drawn = |x: f64, r: f64, holds: &[String]| {
        doc(
            &[
                point("s0000000", 0.0, 0.0),
                point("p0000002", 20.0, 0.0),
                point("q0000000", x, 5.0),
            ],
            &[line("a0000000", "s0000000", "p0000002")],
            &[circle("y0000000", "q0000000", r)],
            &[],
            holds,
        )
    };
    let through = libm::hypot(0.0005, 5.0);
    for hold in [
        on("k0000001", "s0000000", "y0000000"),
        tangent_on("k0000001", "a0000000", "s0000000", "y0000000", "same"),
    ] {
        let before = drawn(0.0005, through, std::slice::from_ref(&hold));
        assert_eq!(left_of(&before, "a0000000", [10.0, 0.0]), [], "{hold}");
        let left = left_of(&drawn(0.002, 5.0, &[hold]), "a0000000", [10.0, 0.0]);
        assert_eq!(left[0].0, "s0000000");
        new_at(&left[1], [0.002, 0.0]);
    }
    let left = left_of(&drawn(0.0005, through, &[]), "a0000000", [10.0, 0.0]);
    assert_eq!(left[0].0, "s0000000");
    new_at(&left[1], [0.0005, 0.0]);
}

#[test]
fn two_curves_that_share_an_end_where_they_touch_are_each_trimmed_whole() {
    // Line a from s, the origin, to (20, 0), and arc m, radius 10, about (0.001, −9.99999995)
    // from its right round to s too: what a trim of a line back to m's end leaves, its `on`
    // gone as implied. m rises 5e-8 mm over the line, a touch, at (0.001, 0), 1e-3 mm past the
    // end they share, which is where they touch: a goes whole, and so does m, picked an eighth
    // of a turn from its start. About (0.002, −9.9999998) it rises 2e-7 mm, and comes down
    // through the line at (0.004, 0): a crossing, so a is left from s to there.
    let drawn = |x: f64, y: f64| {
        doc(
            &[
                point("s0000000", 0.0, 0.0),
                point("p0000002", 20.0, 0.0),
                point("m0000001", x, y),
                point("m0000002", x + 10.0, y),
            ],
            &[line("a0000000", "s0000000", "p0000002")],
            &[],
            &[arc("m0000000", "m0000001", "m0000002", "s0000000")],
            &[],
        )
    };
    let before = drawn(0.001, -9.999_999_95);
    assert_eq!(left_of(&before, "a0000000", [10.0, 0.0]), []);
    let an_eighth = [7.072_067_8, -2.928_932_2];
    assert_eq!(left_of(&before, "m0000000", an_eighth), []);
    let left = left_of(&drawn(0.002, -9.999_999_8), "a0000000", [10.0, 0.0]);
    assert_eq!(left[0].0, "s0000000");
    new_at(&left[1], [0.004, 0.0]);
}

/// Line a from (−20, 0) to (20, 0), drawn touched at the origin by circle y about (0, 5),
/// radius 5, no `tangent` said; and line b from s, (`x`, 0), to 8 mm under it, with `holds`.
fn a_line_ending_at_a_drawn_touch(x: f64, holds: &[String]) -> Document {
    doc(
        &[
            point("p0000001", -20.0, 0.0),
            point("p0000002", 20.0, 0.0),
            point("q0000000", 0.0, 5.0),
            point("s0000000", x, 0.0),
            point("n0000002", x, -8.0),
        ],
        &[
            line("a0000000", "p0000001", "p0000002"),
            line("b0000000", "s0000000", "n0000002"),
        ],
        &[circle("y0000000", "q0000000", 5.0)],
        &[],
        holds,
    )
}

#[test]
fn a_third_curves_end_held_on_two_drawn_touching_is_where_they_touch() {
    // s, 3e-5 mm along from the touch and 9e-11 mm off y, or 3e-4 and 9e-9: said to be on the
    // line and on y, it's where they touch, so a trim from either side ends at s. Drawn 0.002
    // along it's 4e-7 mm off y, which the drawing then doesn't show it on; and with nothing
    // holding it on y it ends the trim from its own side alone. The touch is then a cut.
    let on_a = || on("k0000001", "s0000000", "a0000000");
    let on_y = || on("k0000002", "s0000000", "y0000000");
    for x in [3e-5, 3e-4] {
        let before = a_line_ending_at_a_drawn_touch(x, &[on_a(), on_y()]);
        let left = left_of(&before, "a0000000", [-10.0, 0.0]);
        assert_eq!(left[0].0, "s0000000", "{x}");
        let left = left_of(&before, "a0000000", [10.0, 0.0]);
        assert_eq!(left[1].0, "s0000000", "{x}");
    }
    for (x, holds) in [(0.002, vec![on_a(), on_y()]), (3e-5, vec![on_a()])] {
        let before = a_line_ending_at_a_drawn_touch(x, &holds);
        let left = left_of(&before, "a0000000", [-10.0, 0.0]);
        new_at(&left[0], [0.0, 0.0]);
        let left = left_of(&before, "a0000000", [10.0, 0.0]);
        assert_eq!(left[1].0, "s0000000", "{x}");
    }
}

#[test]
fn an_end_on_a_touching_arcs_circle_past_the_arcs_end_isnt_where_they_touch() {
    // y, an arc about (0, 5), from (−5, 5) under to 2e-4 mm past its touch with the line. s, at
    // 3e-4, is said to be on both, and is on y's circle, 9e-9 mm off, but past y's end: the
    // touch is still a cut.
    let end = on_circle(2e-4);
    let before = doc(
        &[
            point("p0000001", -20.0, 0.0),
            point("p0000002", 20.0, 0.0),
            point("q0000000", 0.0, 5.0),
            point("q0000001", -5.0, 5.0),
            point("q0000002", end[0], end[1]),
            point("s0000000", 3e-4, 0.0),
            point("n0000002", 3e-4, -8.0),
        ],
        &[
            line("a0000000", "p0000001", "p0000002"),
            line("b0000000", "s0000000", "n0000002"),
        ],
        &[],
        &[arc("y0000000", "q0000000", "q0000001", "q0000002")],
        &[
            on("k0000001", "s0000000", "a0000000"),
            on("k0000002", "s0000000", "y0000000"),
        ],
    );
    new_at(&left_of(&before, "a0000000", [-10.0, 0.0])[0], [0.0, 0.0]);
}

#[test]
fn of_two_ends_on_both_of_a_line_and_an_arc_drawn_touching_the_nearer_the_pick_is_the_end() {
    // m, radius 10 about (0.001, −9.99999995), ends at s, the origin, held on the line, which
    // it rises 5e-8 mm over; and line j starts at t, (0.0005, 0), held on the line and on m,
    // 3.75e-8 mm inside it. Each is an end the file has on both, so each cuts the line, and the
    // touch at (0.001, 0) doesn't.
    let c = [0.001, -9.999_999_95];
    let before = doc(
        &[
            point("p0000001", -20.0, 0.0),
            point("p0000002", 20.0, 0.0),
            point("m0000001", c[0], c[1]),
            point("m0000002", c[0] + 10.0, c[1]),
            point("s0000000", 0.0, 0.0),
            point("t0000000", 0.0005, 0.0),
            point("t0000002", 0.0005, 8.0),
        ],
        &[
            line("a0000000", "p0000001", "p0000002"),
            line("j0000000", "t0000000", "t0000002"),
        ],
        &[],
        &[arc("m0000000", "m0000001", "m0000002", "s0000000")],
        &[
            on("k0000001", "s0000000", "a0000000"),
            on("k0000002", "t0000000", "a0000000"),
            on("k0000003", "t0000000", "m0000000"),
        ],
    );
    assert_eq!(left_of(&before, "a0000000", [-5.0, 0.0])[0].0, "s0000000");
    assert_eq!(left_of(&before, "a0000000", [5.0, 0.0])[1].0, "t0000000");
}

#[test]
fn an_end_on_both_drawn_at_the_trimmed_lines_own_end_leaves_no_cut_beside_it() {
    // Line a from the origin to (20, 0), tangent to circle y about (3e-5, 5), radius 5; and
    // line b from s, a point of its own where a starts, held on a and on y. s is where the two
    // touch, and a's own end, so nothing cuts a, and it goes whole: not left 3e-5 mm long, from
    // its start to the contact as drawn.
    let before = doc(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 20.0, 0.0),
            point("q0000000", 3e-5, 5.0),
            point("s0000000", 0.0, 0.0),
            point("n0000002", 0.0, -8.0),
        ],
        &[
            line("a0000000", "p0000001", "p0000002"),
            line("b0000000", "s0000000", "n0000002"),
        ],
        &[circle("y0000000", "q0000000", 5.0)],
        &[],
        &[
            tangent("k0000000", "y0000000", "a0000000", "left"),
            on("k0000001", "s0000000", "a0000000"),
            on("k0000002", "s0000000", "y0000000"),
        ],
    );
    assert_eq!(left_of(&before, "a0000000", [10.0, 0.0]), []);
}

#[test]
fn a_circle_whose_cutters_both_touch_it_at_one_held_end_is_trimmed_whole() {
    // Circle a about (0, 5), radius 5, touched by line y at the origin; and arc m, radius 3,
    // about (d, −3), from s, (d, 0), tangent on y there, a quarter turn on. s is held on a. m
    // touches a on the line of their centres, d · 3 / 8 from s: 1.125e-5 mm for d = 3e-5. All of
    // it is one cut, at s, so the circle goes whole, as where s is drawn on the contact.
    for d in [0.0, 3e-5, 3e-4] {
        let before = doc(
            &[
                point("q0000001", -20.0, 0.0),
                point("q0000002", 20.0, 0.0),
                point("p0000000", 0.0, 5.0),
                point("m0000001", d, -3.0),
                point("m0000002", d - 3.0, -3.0),
                point("s0000000", d, 0.0),
            ],
            &[line("y0000000", "q0000001", "q0000002")],
            &[circle("a0000000", "p0000000", 5.0)],
            &[arc("m0000000", "m0000001", "s0000000", "m0000002")],
            &[
                on("h0000000", "s0000000", "a0000000"),
                tangent("k0000000", "a0000000", "y0000000", "left"),
                held_by_m(),
            ],
        );
        let done = trim_at(&before, [0.0, 10.0], &[]).unwrap();
        gated(&before, &done.edited.sketch);
        assert!(done.edited.sketch.circles.is_empty(), "{d}");
        assert!(done.pieces.is_empty(), "{d}: {:?}", done.pieces);
    }
}

// ---- the direction is the side's

/// The line a from (−20, 0) to (20, 0), or the half a of the circle of radius 10 about
/// (0, −10) from (10, −10) over the origin to (−10, −10); the circle y of radius 5 about
/// `centre`, edge tangent to a on `side`, whatever that draws; and s, the origin, held on a,
/// starting m, an arc about (0, −3), tangent on y there.
fn on_its_side(a: Kind, centre: [f64; 2], side: &str) -> Document {
    let mut points = vec![
        point("q0000000", centre[0], centre[1]),
        point("s0000000", 0.0, 0.0),
        point("m0000001", 0.0, -3.0),
        point("m0000002", -3.0, -3.0),
    ];
    let mut lines = Vec::new();
    let mut arcs = vec![arc("m0000000", "m0000001", "s0000000", "m0000002")];
    if a == Kind::Line {
        points.extend([point("p0000001", -20.0, 0.0), point("p0000002", 20.0, 0.0)]);
        lines.push(line("a0000000", "p0000001", "p0000002"));
    } else {
        points.extend([
            point("p0000000", 0.0, -10.0),
            point("p0000001", 10.0, -10.0),
            point("p0000002", -10.0, -10.0),
        ]);
        arcs.push(arc("a0000000", "p0000000", "p0000001", "p0000002"));
    }
    doc(
        &points,
        &lines,
        &[circle("y0000000", "q0000000", 5.0)],
        &arcs,
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "a0000000", "y0000000", side),
            held_by_m(),
        ],
    )
}

#[test]
fn a_tangency_made_an_ends_keeps_the_side_the_file_gives_whatever_is_drawn() {
    // A side added or changed since the coordinates were written isn't drawn yet, and it's
    // what the file says (docs/ports/sketch-edit.md, decision 8). The side fixes how the two
    // curves run where they touch: a round on a line's left, counter-clockwise, runs as the
    // line does, and on its right the other way; of two rounds, one inside the other runs as
    // it does, and one outside the other way. So a piece that starts at the point, leaving it
    // as it runs, leaves it as y runs (same) on the left or inside, and one that ends there,
    // leaving it back, does on the right or outside. The circle y drawn above s, below it, or
    // about s itself, where it runs no way: the same each time.
    let turned = |starts: bool, alike: bool| {
        if starts == alike {
            Direction::Same
        } else {
            Direction::Opposite
        }
    };
    for (a, sides) in [
        (Kind::Line, [("left", true), ("right", false)]),
        (Kind::Arc, [("inside", true), ("outside", false)]),
    ] {
        for (side, alike) in sides {
            for centre in [[0.0, 5.0], [0.0, -5.0], [0.0, 0.0]] {
                let before = on_its_side(a, centre, side);
                // Split, and trimmed past s, the line runs up to s; the arc runs up to it
                // split, and trimmed on the left. y's other cuts of a, where it's drawn
                // crossing it, are none of these: each is s's, held.
                let mut cuts = cut_at_s(&before, a);
                if centre != [0.0, 5.0] {
                    // A trim would meet y's own cuts first, or as well.
                    cuts.truncate(1);
                }
                let starts = match a {
                    Kind::Line => [false, false, true],
                    _ => [false, true, false],
                };
                for ((edit, _, _, result), starts) in cuts.into_iter().zip(starts) {
                    let case = format!("{a:?}, {side}, y about {centre:?}, {edit}");
                    let done = result.unwrap_or_else(|e| panic!("{case}: {e:?}"));
                    gated(&before, &done.sketch);
                    assert_eq!(
                        form(&done.sketch, "k0000000"),
                        &tangent_there("a0000000", "s0000000", "y0000000", turned(starts, alike)),
                        "{case}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_trims_tangency_with_its_cutter_keeps_the_side_the_file_gives_whatever_is_drawn() {
    // Line a from (0, 0) to (40, 0) and the circle c about (20, 5), radius 5, touching it at
    // (20, 0) from the left; an upright d at x = 8. Picked at (14, 0), a ends on d, and the
    // second piece starts at c's contact, a new point: on the side the file gives, the same
    // way as c runs for the left, and the other way for the right, though c is drawn on the
    // left. Said both ways round and once on each side, each keeps its own, so that the solve
    // still finds they contradict.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 40.0, 0.0),
            point("q0000000", 20.0, 5.0),
            point("d0000001", 8.0, -10.0),
            point("d0000002", 8.0, 10.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("d0000000", "d0000001", "d0000002"),
        ],
        &[circle("c0000000", "q0000000", 5.0)],
        &[],
        &[
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent("k0000001", "a0000000", "c0000000", "right"),
        ],
    );
    let new = ["w0000000", "w0000001", "w0000002", "w0000003"];
    let done = trim_at(&before, [14.0, 0.0], &new).unwrap();
    gated(&before, &done.edited.sketch);
    for (k, direction) in [
        ("k0000000", Direction::Same),
        ("k0000001", Direction::Opposite),
    ] {
        assert_eq!(
            form(&done.edited.sketch, k),
            &tangent_there("w0000002", "w0000001", "c0000000", direction),
            "{k}"
        );
    }
}

// ---- said twice, tangent to an axis, and the held point second

#[test]
fn a_tangency_said_twice_is_the_pieces_twice_where_its_end_is_held() {
    // Edge tangent twice over, once named each way round (k0, k2): each is a's piece's
    // tangent_on at s, as at a new cut, and neither is left edge to edge for the gate.
    for (a, y) in PAIRS {
        let mut before = touching(a, y, true, Some(&held_by_m()), false);
        let again = touching(a, y, false, None, false);
        let mut again = sketch_of(&again).constraints[1].clone();
        assert!(matches!(again.form, Form::Tangent { .. }));
        again.id = id("k0000002");
        let Operation::Sketch(sketch) = &mut before.features[0].operation else {
            panic!("not a sketch");
        };
        sketch.constraints.push(again);
        gated(&before, sketch_of(&before));
        for (edit, _, direction, result) in cut_at_s(&before, a) {
            let done = result.unwrap_or_else(|e| panic!("{a:?} with {y:?}, {edit}: {e:?}"));
            gated(&before, &done.sketch);
            for k in ["k0000000", "k0000002"] {
                assert_eq!(
                    form(&done.sketch, k),
                    &tangent_there("a0000000", "s0000000", "y0000000", direction),
                    "{a:?} with {y:?}, {edit}, {k}"
                );
            }
        }
    }
}

#[test]
fn an_arc_cut_at_a_point_held_on_the_axis_its_tangent_to_is_tangent_there() {
    // The arc a of radius 10 about (0, −10), over the origin along −x, on the x axis's right;
    // and one about (−10, 0), over the origin along +y, on the y axis's left (facing +y, −x is
    // to the left). Split at s, the origin, a runs up to s and leaves it back: along +x, as the
    // x axis runs, same; and along −y, against the y axis, opposite.
    let before = |axis: &str, side: &str, ends: [[f64; 2]; 3], m: [[f64; 2]; 2], way: &str| {
        let at = |id: &str, [x, y]: [f64; 2]| point(id, x, y);
        doc(
            &[
                at("p0000000", ends[0]),
                at("p0000001", ends[1]),
                at("p0000002", ends[2]),
                point("s0000000", 0.0, 0.0),
                at("m0000001", m[0]),
                at("m0000002", m[1]),
            ],
            &[],
            &[],
            &[
                arc("a0000000", "p0000000", "p0000001", "p0000002"),
                arc("m0000000", "m0000001", "s0000000", "m0000002"),
            ],
            &[
                on("h0000000", "s0000000", "a0000000"),
                tangent("k0000000", "a0000000", axis, side),
                tangent_on("k0000001", "m0000000", "s0000000", axis, way),
            ],
        )
    };
    let x = before(
        "x_axis",
        "right",
        [[0.0, -10.0], [10.0, -10.0], [-10.0, -10.0]],
        [[0.0, -3.0], [-3.0, -3.0]],
        "opposite",
    );
    for (edit, _, direction, result) in cut_at_s(&x, Kind::Arc) {
        let done = result.unwrap_or_else(|e| panic!("{edit}: {e:?}"));
        gated(&x, &done.sketch);
        assert_eq!(
            form(&done.sketch, "k0000000"),
            &tangent_there("a0000000", "s0000000", "x_axis", direction),
            "{edit}"
        );
    }
    let y = before(
        "y_axis",
        "left",
        [[-10.0, 0.0], [-10.0, -10.0], [-10.0, 10.0]],
        [[-3.0, 0.0], [-3.0, 3.0]],
        "same",
    );
    let done = split_at(&y, &[[0.0, 0.0]], &["w0000000"]).unwrap();
    gated(&y, &done.edited.sketch);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("a0000000", "s0000000", "y_axis", Direction::Opposite)
    );
}

#[test]
fn a_circle_split_second_at_a_point_held_on_its_tangent_is_tangent_there() {
    // Split at (0, −20), then s: a runs counter-clockwise from (0, −20) up to s, over it along
    // −x, so it leaves s back along +x, as y runs: same (split at s first, it starts there).
    for y in [Kind::Line, Kind::Arc, Kind::Circle] {
        let before = touching(Kind::Circle, y, true, Some(&held_by_m()), false);
        let at = [[0.0, -20.0], [0.0, 0.0]];
        let done = split_at(&before, &at, &["w0000000", "w0000001"]).unwrap();
        gated(&before, &done.edited.sketch);
        assert_eq!(
            form(&done.edited.sketch, "k0000000"),
            &tangent_there("a0000000", "s0000000", "y0000000", Direction::Same),
            "{y:?}"
        );
    }
}

#[test]
fn a_tangency_stays_edge_to_edge_where_its_curve_is_held_at_another_point() {
    // Circle c about (20, 5), radius 5, rests on line a at (20, 0), on its left. Arc m starts
    // at t, c's top (20, 10), tangent on c there: it leaves along +x, c runs along −x. s
    // (8, 0), line n's end, is held on a and on nothing else, and that's where a is cut: the
    // contact is still inside the piece from s to a's end, and c touches it there, not at s.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 40.0, 0.0),
            point("q0000000", 20.0, 5.0),
            point("s0000000", 8.0, 0.0),
            point("n0000001", 8.0, -10.0),
            point("t0000000", 20.0, 10.0),
            point("m0000001", 20.0, 13.0),
            point("m0000002", 23.0, 13.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("n0000000", "s0000000", "n0000001"),
        ],
        &[circle("c0000000", "q0000000", 5.0)],
        &[arc("m0000000", "m0000001", "t0000000", "m0000002")],
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent_on("k0000001", "m0000000", "t0000000", "c0000000", "opposite"),
        ],
    );
    let edge = |b: &str| Form::Tangent {
        a: element("c0000000"),
        b: element(b),
        side: TangentSide::Left,
    };
    let done = split_at(&before, &[[8.0, 0.0]], &["w0000000", "w0000001"]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(form(&done.edited.sketch, "k0000000"), &edge("w0000000"));
    let done = trim_at(&before, [4.0, 0.0], &[]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(form(&done.edited.sketch, "k0000000"), &edge("a0000000"));
}

#[test]
fn only_the_tangency_with_the_curve_the_point_is_held_on_becomes_an_ends() {
    // Line a touches circle y at s, which m holds on y, and circle c, about (10, −5), radius
    // 5, at (10, 0), on its right. Cut at s, y's is an end's: opposite where a's piece ends
    // there, leaving it along −x against y, and same where it starts. c's stays edge to edge,
    // on the piece past s, or goes with it.
    let mut before = touching(Kind::Line, Kind::Circle, true, Some(&held_by_m()), false);
    insert(
        &mut before,
        3,
        &tangent("k0000002", "a0000000", "c0000000", "right"),
    );
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    let mut centre = sketch.points[0].clone();
    centre.id = id("r0000000");
    centre.x = Coordinate::new(10.0).unwrap();
    centre.y = Coordinate::new(-5.0).unwrap();
    sketch.points.push(centre);
    // y's radius is 5 too.
    let mut c = sketch.circles[0].clone();
    c.id = id("c0000000");
    c.center = id("r0000000");
    sketch.circles.push(c);
    gated(&before, sketch_of(&before));
    let edge = |a: &str| Form::Tangent {
        a: element(a),
        b: element("c0000000"),
        side: TangentSide::Right,
    };
    let done = split_at(&before, &[[0.0, 0.0]], &["w0000000", "w0000001"]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("a0000000", "s0000000", "y0000000", Direction::Opposite)
    );
    assert_eq!(form(&done.edited.sketch, "k0000002"), &edge("w0000000"));
    let done = trim_at(&before, [-5.0, 0.0], &[]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("a0000000", "s0000000", "y0000000", Direction::Same)
    );
    assert_eq!(form(&done.edited.sketch, "k0000002"), &edge("a0000000"));
}

#[test]
fn a_cut_at_a_point_held_on_two_tangent_curves_is_tangent_to_each_there() {
    // Line a touches y, about (0, 5), on its left, and c, about (0, −5), on its right, both at
    // s, which m holds on each. There y runs along +x and c along −x. Split, a leaves s back
    // along −x: opposite y, same as c. Trimmed before s, along +x: same as y, opposite c.
    let mut before = touching(Kind::Line, Kind::Circle, true, Some(&held_by_m()), false);
    let on_c = tangent_on("k0000003", "m0000000", "s0000000", "c0000000", "same");
    insert(&mut before, 3, &on_c);
    let below = tangent("k0000002", "a0000000", "c0000000", "right");
    insert(&mut before, 3, &below);
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    let mut centre = sketch.points[0].clone();
    centre.id = id("r0000000");
    centre.y = Coordinate::new(-5.0).unwrap();
    sketch.points.push(centre);
    let mut c = sketch.circles[0].clone();
    c.id = id("c0000000");
    c.center = id("r0000000");
    sketch.circles.push(c);
    gated(&before, sketch_of(&before));
    let split = split_at(&before, &[[0.0, 0.0]], &["w0000000", "w0000001"]).unwrap();
    let trim = trim_at(&before, [-5.0, 0.0], &[]).unwrap();
    for (done, to_y, to_c) in [
        (split.edited, Direction::Opposite, Direction::Same),
        (trim.edited, Direction::Same, Direction::Opposite),
    ] {
        gated(&before, &done.sketch);
        for (k, curve, direction) in [
            ("k0000000", "y0000000", to_y),
            ("k0000002", "c0000000", to_c),
        ] {
            assert_eq!(
                form(&done.sketch, k),
                &tangent_there("a0000000", "s0000000", curve, direction),
                "{k}"
            );
        }
    }
}

#[test]
fn a_circle_split_at_two_held_points_is_tangent_at_the_one_its_tangent_is_held_at() {
    // Split at j3, (0, −20), held on circle a alone, and at s, which m holds on line y too. a
    // runs up to s and leaves it back along +x, as y runs: same, at s, not at j3.
    let mut before = touching(Kind::Circle, Kind::Line, true, Some(&held_by_m()), false);
    insert(&mut before, 0, &on("h0000001", "j0000003", "a0000000"));
    let Operation::Sketch(sketch) = &mut before.features[0].operation else {
        panic!("not a sketch");
    };
    let mut far = sketch.points[0].clone();
    far.id = id("j0000003");
    far.y = Coordinate::new(-20.0).unwrap();
    sketch.points.push(far);
    gated(&before, sketch_of(&before));
    let done = split_at(&before, &[[0.0, -20.0], [0.0, 0.0]], &["w0000000"]).unwrap();
    gated(&before, &done.edited.sketch);
    assert_eq!(
        form(&done.edited.sketch, "k0000000"),
        &tangent_there("a0000000", "s0000000", "y0000000", Direction::Same)
    );
}

#[test]
fn a_split_at_a_point_held_on_thousands_of_lines_it_is_tangent_to_is_prompt() {
    // The most a file may hold, all at one point: circle a, and s on it, at the middle of
    // each of 4,900 lines a is edge tangent to. A pass over the holds for each tangency is
    // 5e7 steps; one that looked up each held line too would be 1e11, minutes, before any
    // solve a cancel could stop.
    let ends = 150;
    let mut points = vec![point("e0000000", 0.0, 0.0), point("s0000000", 25.0, 0.0)];
    points.extend((0..ends).map(|i| point(&format!("p{i:07}"), f64::from(i), 100.0)));
    let lines: Vec<String> = (0..ends)
        .flat_map(|i| (i + 1..ends).map(move |j| (i, j)))
        .take(4900)
        .enumerate()
        .map(|(n, (i, j))| {
            line(
                &format!("n{n:07}"),
                &format!("p{i:07}"),
                &format!("p{j:07}"),
            )
        })
        .collect();
    let mut constraints = vec![on("h0000000", "s0000000", "a0000000")];
    for n in 0..lines.len() {
        constraints.push(format!(
            r#"{{"id": "m{n:07}", "type": "midpoint", "point": "s0000000", "line": "n{n:07}"}}"#
        ));
        constraints.push(tangent(
            &format!("k{n:07}"),
            "a0000000",
            &format!("n{n:07}"),
            "left",
        ));
    }
    let a = [circle("a0000000", "e0000000", 25.0)];
    let before = doc(&points, &lines, &a, &[], &constraints);
    let started = std::time::Instant::now();
    let at = [[25.0, 0.0], [-25.0, 0.0]];
    let done = split_at(&before, &at, &["w0000000", "w0000001"]).unwrap();
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(60), "took {took:?}");
    let made = |c: &&SketchConstraint| matches!(c.form, Form::TangentOn { .. });
    assert_eq!(
        done.edited.sketch.constraints.iter().filter(made).count(),
        4900
    );
}

// ---- what a refusal advises

#[test]
fn what_the_refusal_advises_makes_the_edit_for_each_pair() {
    // "Remove the constraint first": without k0, each edit goes, a's piece ends at s, and
    // the `on` holding it on y stays as it was. And with nothing holding s on y, the edge
    // tangency stays on the piece that touches y at s, edge to edge.
    for (a, y) in PAIRS {
        let held = on("k0000001", "s0000000", "y0000000");
        let mut before = touching(a, y, true, Some(&held), false);
        let Operation::Sketch(sketch) = &mut before.features[0].operation else {
            panic!("not a sketch");
        };
        sketch.constraints.retain(|c| c.id != id("k0000000"));
        let held = form(sketch, "k0000001").clone();
        for (edit, _, _, result) in cut_at_s(&before, a) {
            let sketch = result
                .unwrap_or_else(|e| panic!("{a:?} with {y:?}, {edit}: {e:?}"))
                .sketch;
            gated(&before, &sketch);
            assert_eq!(form(&sketch, "k0000001"), &held, "{a:?} with {y:?}, {edit}");
            assert!(
                !sketch.constraints.iter().any(|c| c.id == id("h0000000")),
                "s is a's own end now, its on implied: {a:?} with {y:?}, {edit}"
            );
        }

        let before = touching(a, y, true, None, false);
        let held = form(sketch_of(&before), "k0000000").clone();
        for (edit, _, _, result) in cut_at_s(&before, a) {
            let sketch = result
                .unwrap_or_else(|e| panic!("{a:?} with {y:?}, {edit}: {e:?}"))
                .sketch;
            gated(&before, &sketch);
            assert_eq!(form(&sketch, "k0000000"), &held, "{a:?} with {y:?}, {edit}");
        }
    }
}

#[test]
fn a_merge_and_a_join_that_leave_the_pair_are_refused_in_the_gates_words() {
    // The other edits that give a curve another end. Line a from (−20, 0) to (−10, 0) and b
    // on from there to the origin, joined smooth at c (−10, 0) (j0); a edge tangent (k0) to
    // the circle y about (0, 5), radius 5, which its carrier touches at the origin; arc m
    // from s, the origin, a quarter turn about (0, −3), tangent on y at s (k1).
    let sketch = |b_end: &str| {
        doc(
            &[
                point("p0000001", -20.0, 0.0),
                point("c0000000", -10.0, 0.0),
                point("p0000002", 0.0, 0.0),
                point("s0000000", 0.0, 0.0),
                point("m0000001", 0.0, -3.0),
                point("m0000002", -3.0, -3.0),
                point("q0000000", 0.0, 5.0),
            ],
            &[
                line("a0000000", "p0000001", "c0000000"),
                line("b0000000", "c0000000", b_end),
            ],
            &[circle("y0000000", "q0000000", 5.0)],
            &[arc("m0000000", "m0000001", "s0000000", "m0000002")],
            &[
                r#"{"id": "j0000000", "type": "tangent_at", "a": "a0000000", "b": "b0000000", "at": "c0000000", "direction": "same"}"#
                    .to_owned(),
                tangent("k0000000", "a0000000", "y0000000", "left"),
                tangent_on("k0000001", "m0000000", "s0000000", "y0000000", "opposite"),
            ],
        )
    };
    // b ends at s: joined at c, a runs to s.
    let before = sketch("s0000000");
    let error = join(sketch_of(&before), &id("c0000000")).unwrap_err();
    assert_eq!(
        (error.message(), error.parameter()),
        (
            "the join would leave a sketch the gate refuses: a tangent_on puts point s0000000, where a0000000 ends, on y0000000, which constraint k0000000 makes a0000000 edge tangent to: a curve ending on another is tangent where it ends",
            Some("point")
        )
    );
    // b ends at p2, drawn at s: joined at c, a runs to p2 with nothing amiss; then p2 and s
    // merged, a ends at s.
    let before = sketch("p0000002");
    let joined = join(sketch_of(&before), &id("c0000000")).unwrap();
    gated(&before, &joined.edited.sketch);
    let error = merge(&joined.edited.sketch, &ids(&["s0000000", "p0000002"])).unwrap_err();
    assert_eq!(
        (error.message(), error.parameter()),
        (
            "merging them would leave a sketch the gate refuses: a tangent_on puts point s0000000, where a0000000 ends, on y0000000, which constraint k0000000 makes a0000000 edge tangent to: a curve ending on another is tangent where it ends",
            Some("points")
        )
    );
}

// ---- what a refusal names

/// Line a from (0, 0) to (40, 0), circle c about (20, 5), radius 5, touching it at (20, 0),
/// the two edge tangent (k0); s (20, 0), held on a, starts the arc m a quarter turn about
/// (20, −3) and is held on c by `hold`; and a line d at x = 8 from y = −10 to 10, crossing a.
fn line_cut_at_a_contact(hold: &str) -> Document {
    doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 40.0, 0.0),
            point("q0000000", 20.0, 5.0),
            point("s0000000", 20.0, 0.0),
            point("m0000001", 20.0, -3.0),
            point("m0000002", 17.0, -3.0),
            point("d0000001", 8.0, -10.0),
            point("d0000002", 8.0, 10.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("d0000000", "d0000001", "d0000002"),
        ],
        &[circle("c0000000", "q0000000", 5.0)],
        &[arc("m0000000", "m0000001", "s0000000", "m0000002")],
        &[
            on("h0000000", "s0000000", "a0000000"),
            tangent("k0000000", "c0000000", "a0000000", "left"),
            hold.to_owned(),
        ],
    )
}

#[test]
fn a_trims_second_piece_is_tangent_where_it_starts_held() {
    // Picked at (14, 0), a ends at a new point on d and a second piece starts at s, which
    // m's tangent_on holds on c: a's edge tangency is that piece's there, and no other piece
    // has one. It leaves s along +x, c's own direction there, about (20, 5): same.
    let hold = tangent_on("k0000001", "m0000000", "s0000000", "c0000000", "opposite");
    let before = line_cut_at_a_contact(&hold);
    // The new end, the piece, and the new end's on: no copy.
    let new = ["w0000000", "w0000001", "w0000002"];
    let done = trim_at(&before, [14.0, 0.0], &new).unwrap();
    let sketch = &done.edited.sketch;
    gated(&before, sketch);
    assert_eq!(done.pieces, ids(&["a0000000", "w0000001"]));
    assert!(done.copied.is_empty(), "{:?}", done.copied);
    assert_eq!(done.edited.added, ids(&new));
    assert_eq!(
        form(sketch, "k0000000"),
        &tangent_there("w0000001", "s0000000", "c0000000", Direction::Same)
    );
    assert_eq!(sketch.constraints.len(), 3, "{:?}", sketch.constraints);
}

#[test]
fn a_refused_copy_and_a_refused_second_piece_are_named_as_the_sketch_has_them() {
    // The same trim with an `on` holding s on c. The edge tangency goes to both pieces, a
    // copy on the second, which is the one that starts at s: the refusal names k0, which was
    // copied, and a, not the copy's or the piece's new IDs, which no sketch will ever hold.
    let before = line_cut_at_a_contact(&on("k0000001", "s0000000", "c0000000"));
    // The new end, the piece, k0's copy, and the new end's on.
    let error = trim_at(
        &before,
        [14.0, 0.0],
        &["w0000000", "w0000001", "w0000002", "w0000003"],
    )
    .unwrap_err();
    refused(
        &before,
        &error,
        "trim",
        "pick",
        ["k0000000", "c0000000", "a0000000"],
        "k0000001",
    );
    // And a constraint that would hold the second piece's own start on it, a reference
    // distance of s from a, is named so too: a's, not the piece's.
    let distance = r#"{"id": "k0000001", "type": "point_line_distance", "point": "s0000000", "line": "a0000000", "value": 0, "side": "left", "driving": false}"#;
    let before = line_cut_at_a_contact(distance);
    let error = with_ids(|ids| trim(sketch_of(&before), &id("a0000000"), [14.0, 0.0], ids));
    let error = error.unwrap_err();
    assert_eq!(
        (error.message(), error.parameter(), error.elements()),
        (
            "the trim would make constraint k0000001 hold s0000000, a point of a0000000, on a0000000 itself",
            Some("pick"),
            &["k0000001", "s0000000", "a0000000"].map(str::to_owned)[..],
        )
    );
    // A split whose edge tangency goes to the new piece: a split at t (10, 0), held on a and
    // drawn off c but held on it by k1. The contact, (20, 0), is on the second piece, from t.
    let before = doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 40.0, 0.0),
            point("q0000000", 20.0, 5.0),
            point("t0000000", 10.0, 0.0),
        ],
        &[line("a0000000", "p0000000", "p0000001")],
        &[circle("c0000000", "q0000000", 5.0)],
        &[],
        &[
            on("h0000000", "t0000000", "a0000000"),
            tangent("k0000000", "c0000000", "a0000000", "left"),
            on("k0000001", "t0000000", "c0000000"),
        ],
    );
    let error = split_at(&before, &[[10.0, 0.0]], &["w0000000", "w0000001"]).unwrap_err();
    refused(
        &before,
        &error,
        "split",
        "at.0",
        ["k0000000", "c0000000", "a0000000"],
        "k0000001",
    );
}

// ---- a cutter's constraints, said twice; two curves held at one cut

/// Line a from (0, 0) to (40, 0); circle c about (20, 5), radius 5, touching it at (20, 0),
/// edge tangent to it twice over, named each way round (k0, k1); and an upright d from
/// (x, −10) to (x, 10), perpendicular to it twice over, named each way round (k2, k3).
fn twice_over(x: f64) -> Document {
    let perpendicular = |name: &str, a: &str, b: &str| {
        format!(r#"{{"id": "{name}", "type": "perpendicular", "a": "{a}", "b": "{b}"}}"#)
    };
    doc(
        &[
            point("p0000000", 0.0, 0.0),
            point("p0000001", 40.0, 0.0),
            point("q0000000", 20.0, 5.0),
            point("d0000001", x, -10.0),
            point("d0000002", x, 10.0),
        ],
        &[
            line("a0000000", "p0000000", "p0000001"),
            line("d0000000", "d0000001", "d0000002"),
        ],
        &[circle("c0000000", "q0000000", 5.0)],
        &[],
        &[
            tangent("k0000000", "c0000000", "a0000000", "left"),
            tangent("k0000001", "a0000000", "c0000000", "left"),
            perpendicular("k0000002", "d0000000", "a0000000"),
            perpendicular("k0000003", "a0000000", "d0000000"),
        ],
    )
}

#[test]
fn every_tangency_and_perpendicular_with_a_cutter_goes_to_its_cut_alone() {
    // As FreeCAD 1.1.3's trim does with each (run headless on this drawing, trimmed between
    // the upright and the contact: both Tangents end-to-edge at the contact, both
    // Perpendiculars at the upright, and none on the other piece). Two new points, the
    // piece, and the upright's on; nothing copied.
    let new = ["w0000000", "w0000001", "w0000002", "w0000003"];
    let perpendicular = |a: &str, b: &str| Form::Perpendicular {
        a: element(a),
        b: element(b),
    };
    // The upright at x = 8, picked at 14: a ends at (8, 0), the new piece starts at (20, 0),
    // leaving it along +x, c's own direction there: same. At x = 30, picked at 25: a ends at
    // (20, 0), leaving it back along −x, opposite, and the new piece starts at (30, 0).
    for (x, pick, tangent_piece, tangent_end, direction, square) in [
        (
            8.0,
            14.0,
            "w0000002",
            "w0000001",
            Direction::Same,
            "a0000000",
        ),
        (
            30.0,
            25.0,
            "a0000000",
            "w0000000",
            Direction::Opposite,
            "w0000002",
        ),
    ] {
        let before = twice_over(x);
        let done = trim_at(&before, [pick, 0.0], &new).unwrap();
        let sketch = &done.edited.sketch;
        gated(&before, sketch);
        assert_eq!(done.edited.added, ids(&new), "x = {x}");
        assert!(done.copied.is_empty(), "x = {x}: {:?}", done.copied);
        for k in ["k0000000", "k0000001"] {
            assert_eq!(
                form(sketch, k),
                &tangent_there(tangent_piece, tangent_end, "c0000000", direction),
                "{k}, x = {x}"
            );
        }
        assert_eq!(form(sketch, "k0000002"), &perpendicular("d0000000", square));
        assert_eq!(form(sketch, "k0000003"), &perpendicular(square, "d0000000"));
        assert_eq!(sketch.constraints.len(), 5, "{:?}", sketch.constraints);
    }
}

#[test]
fn every_curve_held_tangent_at_the_shared_end_becomes_tangent_there() {
    // Line a from (0, 0) to (40, 0); s (10, 0), where arc r0, about (10, 5), starts toward
    // (15, 5) and arc r1, about (10, −5), ends from (15, −5), each tangent on a at s (k0,
    // k1): r0 leaves s along +x, a's own direction, and r1, which reaches s going −x, leaves
    // it back along +x: same, both. Trimmed or split at s, a's piece and both arcs meet
    // there, where a tangency is a tangent_at, for the curve that cuts and the other alike
    // (a split's, docs/ports/sketch-edit.md §3's table). From a up to s, a path along either
    // arc into s, going −x, runs on back along a, −x: same. From s on, it would turn back:
    // opposite. Either arc's ID first.
    for (above, below) in [("r0000000", "r0000001"), ("r0000001", "r0000000")] {
        let before = doc(
            &[
                point("p0000000", 0.0, 0.0),
                point("p0000001", 40.0, 0.0),
                point("s0000000", 10.0, 0.0),
                point("q0000000", 10.0, 5.0),
                point("q0000001", 15.0, 5.0),
                point("q0000002", 10.0, -5.0),
                point("q0000003", 15.0, -5.0),
            ],
            &[line("a0000000", "p0000000", "p0000001")],
            &[],
            &[
                arc(above, "q0000000", "s0000000", "q0000001"),
                arc(below, "q0000002", "q0000003", "s0000000"),
            ],
            &[
                tangent_on("k0000000", above, "s0000000", "a0000000", "same"),
                tangent_on("k0000001", below, "s0000000", "a0000000", "same"),
            ],
        );
        for (edit, result, direction) in [
            (
                "trimmed past s",
                trim_at(&before, [30.0, 0.0], &[]).map(|t| t.edited.sketch),
                Direction::Same,
            ),
            (
                "trimmed before s",
                trim_at(&before, [5.0, 0.0], &[]).map(|t| t.edited.sketch),
                Direction::Opposite,
            ),
            (
                "split",
                split_at(&before, &[[10.0, 0.0]], &["w0000000", "w0000001"])
                    .map(|s| s.edited.sketch),
                Direction::Same,
            ),
        ] {
            let sketch = result.unwrap_or_else(|e| panic!("{edit}: {e:?}"));
            gated(&before, &sketch);
            for (k, r) in [("k0000000", above), ("k0000001", below)] {
                assert_eq!(
                    form(&sketch, k),
                    &Form::TangentAt {
                        a: element(r),
                        b: element("a0000000"),
                        at: element("s0000000"),
                        direction,
                    },
                    "{edit}, {k}"
                );
            }
        }
    }
}

// ---- any of them together, in any order

/// One constraint of a random sketch about the contact: which, and two choices.
type Pick = (u8, bool, bool);

/// The constraint `pick` says, named `name`, over [`touching`]'s curves, an arc n from s about
/// (0, 2), a quarter turn to (2, 2), and a line d from (8, −6) to (8, 4), which crosses a at
/// (8, 0) or (8, −4).
fn constraint(name: &str, (which, first, second): Pick) -> String {
    let (a, b) = if first {
        ("a0000000", "y0000000")
    } else {
        ("y0000000", "a0000000")
    };
    let arm = if first { "m0000000" } else { "n0000000" };
    let direction = if second { "same" } else { "opposite" };
    match which {
        // The side the pair takes: the gate refuses the others, which are left out.
        0 => tangent(name, a, b, if second { "left" } else { "right" }),
        1 => tangent(name, a, b, if second { "outside" } else { "inside" }),
        2 => on(name, "s0000000", "y0000000"),
        3 => tangent_on(name, arm, "s0000000", "y0000000", direction),
        4 => tangent_on(name, arm, "s0000000", "a0000000", direction),
        5 => {
            format!(r#"{{"id": "{name}", "type": "midpoint", "point": "s0000000", "line": "{a}"}}"#)
        }
        6 => format!(
            r#"{{"id": "{name}", "type": "tangent_at", "a": "m0000000", "b": "n0000000", "at": "s0000000", "direction": "{direction}"}}"#
        ),
        7 => {
            let (a, b) = if first {
                ("a0000000", "d0000000")
            } else {
                ("d0000000", "a0000000")
            };
            format!(r#"{{"id": "{name}", "type": "perpendicular", "a": "{a}", "b": "{b}"}}"#)
        }
        8 => format!(
            r#"{{"id": "{name}", "type": "point_line_distance", "point": "s0000000", "line": "{a}", "value": 0, "side": "left", "driving": false}}"#
        ),
        _ => tangent(name, a, arm, if second { "outside" } else { "inside" }),
    }
}

/// [`touching`]'s curves with n and d beside them, and each of `picks` the gate takes beside
/// those before it.
fn any_of(a: Kind, y: Kind, held: bool, picks: &[Pick]) -> Document {
    let mut document = touching(a, y, true, None, false);
    let extra = doc(
        &[
            point("s0000000", 0.0, 0.0),
            point("n0000001", 0.0, 2.0),
            point("n0000002", 2.0, 2.0),
            point("d0000001", 8.0, -6.0),
            point("d0000002", 8.0, 4.0),
        ],
        &[line("d0000000", "d0000001", "d0000002")],
        &[],
        &[arc("n0000000", "n0000001", "s0000000", "n0000002")],
        &[],
    );
    let extra = sketch_of(&extra).clone();
    let Operation::Sketch(sketch) = &mut document.features[0].operation else {
        panic!("not a sketch");
    };
    sketch.points.extend(extra.points.into_iter().skip(1));
    sketch.lines.extend(extra.lines);
    sketch.arcs.extend(extra.arcs);
    sketch
        .constraints
        .retain(|c| held && c.id == id("h0000000"));
    let mut kept = document;
    for (i, pick) in picks.iter().enumerate() {
        let one = constraint(&format!("k{i:07}"), *pick);
        let mut trial = kept.clone();
        let last = sketch_of(&trial).constraints.len();
        insert(&mut trial, last, &one);
        if validate(&trial).is_ok() {
            kept = trial;
        }
    }
    kept
}

/// A document of no geometry and this constraint, which reads, though the gate refuses it.
fn document_of_constraint(constraint: &str) -> String {
    document(&fields("", "", "", "", constraint))
}

/// `sketch` with its constraints in ID order, as a save writes them.
fn sorted(mut sketch: Sketch) -> Sketch {
    sketch.constraints.sort_by(|a, b| a.id.cmp(&b.id));
    sketch
}

/// An edit of a at `parameter`, of `before`: refused in the edit's words, naming only
/// members of `before` and saying what to do, and an edge tangency only where an `on` holds the
/// end; or its sketch, which the gate takes.
fn refused_or_gated(
    before: &Document,
    edit: &str,
    parameter: &str,
    result: Result<Sketch, Error>,
) -> Result<Option<Sketch>, TestCaseError> {
    match result {
        Err(e) => {
            prop_assert_eq!(e.code(), ErrorCode::InvalidInput, "{:?}", e);
            prop_assert_eq!(e.parameter(), Some(parameter), "{:?}", e);
            let ours = format!("the {edit} would make constraint ");
            prop_assert!(
                e.message().starts_with(&ours) || e.message().ends_with("on no piece of it"),
                "{:?}",
                e
            );
            prop_assert!(e.suggestion().is_some(), "{:?}", e);
            for named in e.elements() {
                let ours = sketch_of(before)
                    .elements()
                    .any(|(id, _)| id.as_str() == named);
                prop_assert!(ours, "{} isn't the sketch's: {:?}", named, e);
            }
            if e.message().contains(" holds an end of one ") {
                let hold = form(sketch_of(before), &e.elements()[1]);
                prop_assert!(matches!(hold, Form::On { .. }), "{:?} by {:?}", e, hold);
            }
            Ok(None)
        }
        Ok(sketch) => {
            let mut after = before.clone();
            after.features[0].operation = Operation::Sketch(sketch.clone());
            if let Err(invalid) = validate(&after) {
                return Err(TestCaseError::fail(format!(
                    "the gate refuses the {edit}: {:?}\n{sketch:?}",
                    invalid.errors()
                )));
            }
            tangent_there_only_where_held(sketch_of(before), &sketch, edit == "trim");
            Ok(Some(sorted(sketch)))
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2000,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x7a6e),
        ..ProptestConfig::default()
    })]

    /// Curves touching at s, any constraints the gate takes among the curves there, said any
    /// number of times: a split at s (a circle's, first or second) and a trim back to it, or
    /// to d, from either side is
    /// refused in its own words, naming the sketch's own members, or gives a sketch the gate
    /// takes; and either way the constraints' order in the list changes nothing (the port
    /// note: "Nothing depends on constraint order").
    #[test]
    fn any_cut_at_a_contact_is_refused_or_gated_whatever_the_lists_order(
        pair in 0..PAIRS.len(),
        held in any::<bool>(),
        picks in prop::collection::vec((0u8..10, any::<bool>(), any::<bool>()), 0..=8),
        order in prop::collection::vec(any::<u16>(), 9),
        s_first in any::<bool>(),
    ) {
        let (a, y) = PAIRS[pair];
        let before = any_of(a, y, held, &picks);
        let mut shuffled = before.clone();
        let Operation::Sketch(sketch) = &mut shuffled.features[0].operation else {
            panic!("not a sketch");
        };
        let mut keyed: Vec<_> = order.iter().zip(sketch.constraints.drain(..)).collect();
        keyed.sort_by_key(|(key, _)| **key);
        sketch.constraints = keyed.into_iter().map(|(_, c)| c).collect();
        let curve = id("a0000000");
        // Along a either side of s, and past d.
        let y_at = |x: f64| if a == Kind::Line { 0.0 } else { libm::sqrt(100.0 - x * x) - 10.0 };
        for x in [-6.0, 4.0, 9.0] {
            let pick = [x, y_at(x)];
            let [one, other] = [&before, &shuffled].map(|document| {
                let result = with_ids(|ids| trim(sketch_of(document), &curve, pick, ids));
                refused_or_gated(document, "trim", "pick", result.map(|t| t.edited.sketch))
            });
            prop_assert_eq!(one?, other?, "trimmed at {}", x);
        }
        let (at, parameter): (&[[f64; 2]], &str) = match a {
            Kind::Circle if s_first => (&[[0.0, 0.0], [0.0, -20.0]], "at.0"),
            Kind::Circle => (&[[0.0, -20.0], [0.0, 0.0]], "at.1"),
            _ => (&[[0.0, 0.0]], "at.0"),
        };
        let [one, other] = [&before, &shuffled].map(|document| {
            let result = with_ids(|ids| split(sketch_of(document), &curve, at, ids));
            refused_or_gated(document, "split", parameter, result.map(|s| s.edited.sketch))
        });
        prop_assert_eq!(one?, other?, "split");
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x844),
        ..ProptestConfig::default()
    })]

    /// The same constraints, with s drawn along a from where y touches it (#844): a trim back
    /// to it from either side is refused in its own words or gives a sketch the gate takes, and
    /// where s is held on a and on y, and the two are held tangent, a piece ends at s.
    #[test]
    fn any_trim_back_to_a_held_contact_is_refused_or_ends_at_the_held_end(
        pair in 0..PAIRS.len(),
        held in any::<bool>(),
        picks in prop::collection::vec((0u8..10, any::<bool>(), any::<bool>()), 0..=8),
        along in 0..ALONG.len(),
    ) {
        let (a, y) = PAIRS[pair];
        let before = slid(any_of(a, y, held, &picks), a, ALONG[along]);
        let constraints = &sketch_of(&before).constraints;
        let held_on = |curve: &str| constraints.iter().any(|c| match &c.form {
            Form::On { point, curve: on }
            | Form::Midpoint { point, line: on }
            | Form::TangentOn { at: point, b: on, .. } => {
                *point == element("s0000000") && *on == element(curve)
            }
            _ => false,
        });
        let tangent = constraints.iter().any(|c| match &c.form {
            Form::Tangent { a: x, b: z, .. } => {
                let pair = [element("a0000000"), element("y0000000")];
                pair.contains(x) && pair.contains(z)
            }
            _ => false,
        });
        let ends_there = tangent && held_on("a0000000") && held_on("y0000000");
        let y_at = |x: f64| if a == Kind::Line { 0.0 } else { libm::sqrt(100.0 - x * x) - 10.0 };
        for x in [-6.0, 4.0] {
            let result = with_ids(|ids| {
                trim(sketch_of(&before), &id("a0000000"), [x, y_at(x)], ids)
            });
            let pieces = result.as_ref().map(|t| t.pieces.clone()).unwrap_or_default();
            let after = refused_or_gated(&before, "trim", "pick", result.map(|t| t.edited.sketch))?;
            let Some(after) = after.filter(|_| ends_there) else {
                continue;
            };
            let s = id("s0000000");
            let ends = after
                .lines
                .iter()
                .map(|l| (&l.id, [&l.from, &l.to]))
                .chain(after.arcs.iter().map(|c| (&c.id, [&c.start, &c.end])));
            prop_assert!(
                ends.into_iter().any(|(c, ends)| pieces.contains(c) && ends.contains(&&s)),
                "trimmed at {}: {:?}",
                x,
                after
            );
        }
    }
}
