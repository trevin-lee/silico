//! Break-it on the slender-line refusal (`silico_core::sketch_feature::slender_line` in
//! `sketch_feature::check_axis`; docs/ports/sketch-features.md, *A line nearly along the axis*) on
//! the fake kernel: a slender line in a hole loop, one two regions share, arcs and circles
//! (never lines to OCCT's rule), the order of the axis's checks, the extent's other forms,
//! and the refusal's numbers on a kilometre line about a slanted axis. Every gap is worked
//! by hand: a side tapering by d over a along the axis is √(a² + d²) − a ≈ d²/2a longer
//! than its length along it. Sketches are solved as stored, by the fake sketch solver.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::fixture;
use super::model::WAIT;
use super::sweeps;

use std::sync::Arc;

use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::{Error, ErrorCode};
use sweeps::*;

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[&str]) -> Arc<Model> {
    match engine.start(checked_document(features)).wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish"),
    }
}

fn built(model: &Model, feature: &str) -> bool {
    matches!(
        model.outcome(&id(feature)),
        Some(FeatureOutcome::Built { .. })
    )
}

fn failed(model: &Model, feature: &str) -> Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

/// The points and sides of a closed polygon through `corners`: points p<letter>00000N,
/// sides n<letter>00000N from the N-th corner to the next.
fn loop_of(letter: char, corners: &[[f64; 2]]) -> (Vec<String>, Vec<String>) {
    let n = corners.len();
    let points = corners
        .iter()
        .enumerate()
        .map(|(i, [x, y])| fixture::point(&format!("p{letter}{:06}", i + 1), *x, *y))
        .collect();
    let lines = (0..n)
        .map(|i| {
            fixture::line(
                &format!("n{letter}{:06}", i + 1),
                &format!("p{letter}{:06}", i + 1),
                &format!("p{letter}{:06}", (i + 1) % n + 1),
            )
        })
        .collect();
    (points, lines)
}

/// A whole turn about `axis` of sketch ssssssss: a revolve with no base, or a groove of the
/// block k7f2qx3m.
fn turn(word: &str, axis: &str) -> String {
    let base = (word == "groove").then_some("k7f2qx3m");
    turned("rrrrrrrr", word, base, "ssssssss", axis, TURN)
}

#[test]
fn a_slender_line_in_a_hole_loop_is_refused_naming_it() {
    // The square 1..9 by 0..8 with a hole (3, 1), (5, 1), (5.0009, 6), (3, 6): the hole's side
    // nb000002 tapers by 0.0009 over 5 along the y axis, √(25 + 8.1e-7) − 5 = 8.1e-8, within
    // 1e-7. OCCT sweeps a hole's edges as it sweeps the outer loop's: refused as a revolve and
    // as a groove, the hole's line named. A circle hole beside it (about (7, 4), r 1) is no
    // line and never named.
    let (mut points, mut lines) = loop_of('a', &[[1.0, 0.0], [9.0, 0.0], [9.0, 8.0], [1.0, 8.0]]);
    let (hole_points, hole_lines) =
        loop_of('b', &[[3.0, 1.0], [5.0, 1.0], [5.0009, 6.0], [3.0, 6.0]]);
    points.extend(hole_points);
    lines.extend(hole_lines);
    points.push(fixture::point("pc000001", 7.0, 4.0));
    let circles = [fixture::circle("ca000001", "pc000001", 1.0)];
    let sketch = sketch_of("ssssssss", "xy", &points, &lines, &circles, &[]);
    for word in ["revolve", "groove"] {
        let model = published(
            &engine(),
            &[&block("k7f2qx3m"), &sketch, &turn(word, "y_axis")],
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{word}");
        assert_eq!(error.parameter(), Some("axis"), "{word}");
        assert_eq!(error.elements(), ["nb000002"], "{word}: {error:?}");
        assert_eq!(error.elements_total(), 1, "{word}");
        assert!(
            error.message().contains("8.10e-8 mm more"),
            "{word}: {}",
            error.message()
        );
    }
}

#[test]
fn slender_lines_in_two_regions_of_a_groove_are_each_named() {
    // Two regions apart, either side of the y axis, as a groove takes them (design S6): the
    // right (1, 0), (5, 0), (5.0009, 5), (1, 5), its side na000002 8.1e-8; the left
    // (−9, 0), (−5, 0), (−5.0011, 5), (−9, 5), its side nb000002 1.21e-7 (built alone), and
    // the left again with (−5.0009, 5), 8.1e-8: refused for the right's alone, then for
    // both, by ID, the message the first's and "1 more". (A line two regions share is no
    // profile at all: three curve ends meet at its points.)
    let right = loop_of('a', &[[1.0, 0.0], [5.0, 0.0], [5.0009, 5.0], [1.0, 5.0]]);
    for (x, named) in [
        (-5.0011, vec!["na000002"]),
        (-5.0009, vec!["na000002", "nb000002"]),
    ] {
        let left = loop_of('b', &[[-9.0, 0.0], [-5.0, 0.0], [x, 5.0], [-9.0, 5.0]]);
        let points: Vec<String> = right.0.iter().chain(&left.0).cloned().collect();
        let lines: Vec<String> = right.1.iter().chain(&left.1).cloned().collect();
        let sketch = sketch_of("ssssssss", "xy", &points, &lines, &[], &[]);
        let model = published(
            &engine(),
            &[&block("k7f2qx3m"), &sketch, &turn("groove", "y_axis")],
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.parameter(), Some("axis"), "{x}: {error:?}");
        assert_eq!(error.elements(), named, "{x}");
        assert_eq!(error.elements_total(), named.len() as u64, "{x}");
        assert_eq!(
            error.message().ends_with(", as is 1 more line of it"),
            named.len() == 2,
            "{}",
            error.message()
        );
    }
}

#[test]
fn circles_and_arcs_near_the_axis_are_never_slender() {
    // A circle about (10, 0), r 2 (a torus); and a region whose right side is an arc nearly
    // along the axis, from (5, 0) to (5.0009, 5) about a centre 1e4 to its left (its chord
    // tapers as the refused line does, 8.1e-8, but an arc turned is a torus or a surface of
    // revolution to OCCT, never GetType's line case), closed by (0, 5) and (0, 0): both built.
    let circle = sketch_of(
        "ssssssss",
        "xy",
        &[fixture::point("pc000001", 10.0, 0.0)],
        &[],
        &[fixture::circle("ca000001", "pc000001", 2.0)],
        &[],
    );
    let model = published(&engine(), &[&circle, &turn("revolve", "y_axis")]);
    assert!(
        built(&model, "rrrrrrrr"),
        "{:?}",
        model.outcome(&id("rrrrrrrr"))
    );
    // The centre on the chord's perpendicular bisector, 1e4 to its left: the midpoint
    // (5.00045, 2.5) less 1e4 times the chord's unit normal (5, −0.0009)/|(0.0009, 5)|.
    let norm = (5.0f64 * 5.0 + 0.0009 * 0.0009).sqrt();
    let center = [5.00045 - 1e4 * 5.0 / norm, 2.5 + 1e4 * 0.0009 / norm];
    let points = [
        fixture::point("pa000001", center[0], center[1]),
        fixture::point("pa000002", 5.0, 0.0),
        fixture::point("pa000003", 5.0009, 5.0),
        fixture::point("pa000004", 0.0, 5.0),
        fixture::point("pa000005", 0.0, 0.0),
    ];
    let lines = [
        fixture::line("na000001", "pa000003", "pa000004"),
        fixture::line("na000002", "pa000004", "pa000005"),
        fixture::line("na000003", "pa000005", "pa000002"),
    ];
    let arcs = [fixture::arc("aa000001", "pa000001", "pa000002", "pa000003")];
    let arc = sketch_of("ssssssss", "xy", &points, &lines, &[], &arcs);
    let model = published(&engine(), &[&arc, &turn("revolve", "y_axis")]);
    assert!(
        built(&model, "rrrrrrrr"),
        "{:?}",
        model.outcome(&id("rrrrrrrr"))
    );
}

#[test]
fn a_profile_that_crosses_its_axis_is_refused_for_the_crossing_first() {
    // (−1, 0), (5, 0), (5.0009, 5), (−1, 5) about the y axis: it crosses the axis, and its
    // side na000002 is slender (8.1e-8). The crossing is checked first (design S6).
    let sketch = polygon(
        "ssssssss",
        "xy",
        &[[-1.0, 0.0], [5.0, 0.0], [5.0009, 5.0], [-1.0, 5.0]],
    );
    let model = published(&engine(), &[&sketch, &turn("revolve", "y_axis")]);
    let error = failed(&model, "rrrrrrrr");
    assert!(
        error.message().contains("crosses its profile"),
        "{}",
        error.message()
    );
}

#[test]
fn a_reversed_or_symmetric_turn_refuses_a_slender_line_alike() {
    // The frustum (0, 0), (5, 0), (5.0009, 5), (0, 5): which way it turns, and by how much,
    // changes nothing of its side's length along the axis.
    let sketch = polygon(
        "ssssssss",
        "xy",
        &[[0.0, 0.0], [5.0, 0.0], [5.0009, 5.0], [0.0, 5.0]],
    );
    for extent in [
        r#"{"type": "one_side", "angle": 90, "reversed": true}"#,
        r#"{"type": "symmetric", "angle": 270}"#,
        r#"{"type": "one_side", "angle": 1e-6, "reversed": false}"#,
    ] {
        let model = published(
            &engine(),
            &[
                &sketch,
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", extent),
            ],
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.parameter(), Some("axis"), "{extent}: {error:?}");
        assert_eq!(error.elements(), ["na000002"], "{extent}");
    }
}

#[test]
fn a_kilometre_slender_line_about_a_slanted_axis_never_reports_a_negative_gap() {
    // About the construction line nz000001 from (0, 0) to (10, 10), the side na000002 from
    // (5, 0) to (228187.07410628622, 228182.07410124125): 322,692 mm along the axis and
    // 3.567e-6 across it, so its length is (3.567e-6)²/(2·322692) ≈ 2e-17 more than its
    // length along it, by hand: within 1e-7, and refused. But a length is never less than
    // its projection, and the message's "its length is only … mm more" must not say a
    // negative number.
    // Break-it's, fixed: the axis's direction (0.7071067811865475 twice) isn't a unit to the
    // last bit, the projection came out 5.8e-11 longer than the line, and the message said
    // "its length is only -5.82e-11 mm more than its length along it".
    let e = [228187.07410628622, 228182.07410124125];
    let points = [
        fixture::point("pa000001", 0.0, 0.0),
        fixture::point("pa000002", 5.0, 0.0),
        fixture::point("pa000003", e[0], e[1]),
        fixture::point("pa000004", e[1], e[1]),
        r#"{"id": "pz000001", "x": 10, "y": 10, "construction": true}"#.to_owned(),
    ];
    let mut lines: Vec<String> = (1..=4)
        .map(|i| {
            fixture::line(
                &format!("na00000{i}"),
                &format!("pa00000{i}"),
                &format!("pa00000{}", i % 4 + 1),
            )
        })
        .collect();
    lines.push(fixture::line_as("nz000001", "pa000001", "pz000001", true));
    let sketch = sketch_of("ssssssss", "xy", &points, &lines, &[], &[]);
    let model = published(&engine(), &[&sketch, &turn("revolve", "nz000001")]);
    let error = failed(&model, "rrrrrrrr");
    assert_eq!(error.elements(), ["na000002"], "{error:?}");
    assert!(!error.message().contains("only -"), "{}", error.message());
    // Its gap shown as 0, and the advice for a line parallel as far as doubles tell: only a
    // shorter line will do (the review's round 2).
    assert!(
        error.message().contains("only 0 mm more"),
        "{}",
        error.message()
    );
    assert_eq!(
        error.suggestion(),
        Some(
            "line na000002 is parallel to the axis to the solve's precision, but over its length its ends lie 3.57e-6 mm apart across it: shorten it, so they lie within 1e-7 mm"
        )
    );
}
