//! /break-it on Helix 3 (docs/ports/helix.md, sections 7.2, 7.4, 7.5): hostile profiles,
//! axes, and extents on the fake kernel, each expected outcome worked by hand from the
//! sketch's numbers. The geometry is the real kernel's (silico-kernel's
//! `adversarial_helix_documents.rs`); here only what the core refuses or sends is read.

use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::document::FeatureId;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::Op;
use silico_core::naming::{Maker, Name, OpCode};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

use super::helices::{Helix, fillet, spring};
use super::pattern_docs::{failure, mirror, of, polar, summary};
use super::sweeps::{circles, polygon, rectangle, sketch_of};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// How many helix requests `kernel` was sent.
fn helices_sent(kernel: &FakeKernel) -> usize {
    kernel
        .calls()
        .into_iter()
        .filter(|call| matches!(call.op, Op::HelixSweep { .. }))
        .count()
}

/// A point's JSON.
fn point(id: &str, x: f64, y: f64, construction: bool) -> String {
    format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": {construction}}}"#)
}

/// A line's JSON.
fn line(id: &str, from: &str, to: &str, construction: bool) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": {construction}}}"#)
}

/// An arc's JSON, counter-clockwise from `start` to `end` about `center`.
fn arc(id: &str, center: &str, start: &str, end: &str) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
    )
}

/// Whether `x0000001` was refused as `invalid_input` on `parameter`, before any kernel step,
/// naming itself.
#[track_caller]
fn assert_refused_on(features: &[String], parameter: &str) -> silico_core::Error {
    let rebuild = engine();
    let model = published(&rebuild, features);
    let error = failure(&model, "x0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("x0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some(parameter), "{error:?}");
    assert_eq!(helices_sent(rebuild.kernel()), 0, "{error:?}");
    error
}

/// Whether `x0000001` was sent to the kernel and built.
#[track_caller]
fn assert_sent(features: &[String]) {
    let rebuild = engine();
    let model = published(&rebuild, features);
    summary(&model, "x0000001");
    assert_eq!(helices_sent(rebuild.kernel()), 1);
}

/// The circular segment cut from the circle about (4.5, 0) of radius 5 (a 3-4-5 triangle's:
/// (0.5, ±3) are on it) by the line x = 0.5, on xz: `left` the arc from (0.5, 3)
/// counter-clockwise to (0.5, −3), which bulges to x = 4.5 − 5 = −0.5, across the sketch's
/// y axis; otherwise the arc the other way round, from (0.5, −3) to (0.5, 3) through x 9.5,
/// whose circle crosses the axis where the arc doesn't, so the profile is wholly at x ≥ 0.5.
fn segment(left: bool) -> String {
    let (start, end) = if left {
        ("pa000002", "pa000003")
    } else {
        ("pa000003", "pa000002")
    };
    sketch_of(
        "s0000001",
        "xz",
        &[
            point("pa000001", 4.5, 0.0, false),
            point("pa000002", 0.5, 3.0, false),
            point("pa000003", 0.5, -3.0, false),
        ],
        &[line("na000001", end, start, false)],
        &[],
        &[arc("aa000001", "pa000001", start, end)],
    )
}

#[test]
fn an_arcs_bulge_across_the_axis_is_refused_though_both_its_ends_are_off_it() {
    // The arc's ends are 0.5 from the axis, its leftmost point 0.5 past it: it crosses it,
    // and the line between its ends, 0.5 off, doesn't reach it. A pitch of 10 clears the
    // segment's 6 along the axis.
    let error = assert_refused_on(&[segment(true), spring("10", "20")], "axis");
    assert_eq!(error.elements(), ["aa000001"], "{error:?}");
    assert_eq!(
        error.message(),
        "helix x0000001's profile reaches its axis: arc aa000001 crosses it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid"
    );
    // The arc the other way round misses the axis by 0.5 (its circle's leftmost point isn't
    // on it), and sweeps; it spans the circle's top and bottom, 10 along the axis, so a
    // pitch of 11 clears it.
    assert_sent(&[segment(false), spring("11", "22")]);
}

/// The unit square from (10, 0) on xz, swept about the line through the origin along
/// (1, 1) (a construction line from (0, 0) to (1, 1)) at `pitch`, `height`.
fn square_about_a_slanted_axis(pitch: &str, height: &str) -> Vec<String> {
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            point("pa000001", 10.0, 0.0, false),
            point("pa000002", 11.0, 0.0, false),
            point("pa000003", 11.0, 1.0, false),
            point("pa000004", 10.0, 1.0, false),
            point("pb000001", 0.0, 0.0, true),
            point("pb000002", 1.0, 1.0, true),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000002", "pa000003", false),
            line("na000003", "pa000003", "pa000004", false),
            line("na000004", "pa000004", "pa000001", false),
            line("nb000001", "pb000001", "pb000002", true),
        ],
        &[],
        &[],
    );
    let helix = Helix {
        axis: "nb000001",
        ..Helix::new(pitch, height)
    };
    vec![sketch, helix.text()]
}

#[test]
fn turns_about_a_slanted_axis_meet_by_the_profiles_extent_along_that_axis() {
    // The square's corners project on (1, 1)/√2 at 10/√2, 11/√2 (twice), and 12/√2: it is
    // √2 = 1.41421 tall along the axis (not 1, as along the sketch's y), and wholly to the
    // axis's right (y − x from −11 to −9). Its box's centre (10.5, 0.5) is 10/√2 = 7.07
    // from the axis, so neither pitch is too steep.
    let error = assert_refused_on(
        &square_about_a_slanted_axis("1.414", "5.656"),
        "extent.pitch",
    );
    assert!(
        error.message().contains("profile is 1.414") && error.message().contains("overlaps"),
        "{error:?}"
    );
    assert_sent(&square_about_a_slanted_axis("1.415", "5.66"));
}

/// A disc r 1 at the sketch's origin on xz, swept about the construction line x = `axis_x`
/// (from (axis_x, 0) to (axis_x, 1)), one turn at a pitch of 5.
fn disc_about_a_far_axis(axis_x: f64) -> Vec<String> {
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            point("pc000001", 0.0, 0.0, false),
            point("pb000001", axis_x, 0.0, true),
            point("pb000002", axis_x, 1.0, true),
        ],
        &[line("nb000001", "pb000001", "pb000002", true)],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    );
    let helix = Helix {
        axis: "nb000001",
        ..Helix::new("5", "5")
    };
    vec![sketch, helix.text()]
}

#[test]
fn a_profile_swept_about_an_axis_six_hundred_metres_away_is_held_to_a_kilometre() {
    // The reach check (section 7.2, "Reach") from the sketch's origin alone would see the
    // profile's farthest point, 1 mm, plus the height, 5: 6 mm. But the helix turns the
    // disc about the line x = −600000: half a turn on, it is at x = −1200000 ± 1, 1.2 km from
    // the model's origin. Every point the solid sweeps is at most |axis foot| + r_max from
    // the axis's foot in the plane of the turn, and the disc's far side half a turn on is
    // exactly that, so it's refused on `extent`.
    let error = assert_refused_on(&disc_about_a_far_axis(-600_000.0), "extent");
    assert!(error.message().contains("kilometre"), "{error:?}");
}

#[test]
fn a_profile_swept_about_an_axis_four_hundred_metres_away_stays_within_a_kilometre() {
    // The same disc about x = −400000 reaches 800001 at most: within, and sent.
    assert_sent(&disc_about_a_far_axis(-400_000.0));
}

#[test]
fn a_helix_cut_whose_profile_reaches_its_axis_blocks_what_uses_it_and_the_next_edit_builds() {
    // A refused helix cut fails, a fillet on its turn's edge is blocked on it, and the same
    // engine rebuilds the document once the profile moves off the axis (no stale step kept
    // from the refusal).
    let rod = r#"{"id": "a0000001", "type": "cylinder", "v": 1, "name": "Rod", "position": [0, 0, 0], "radius": 12, "height": 30}"#.to_owned();
    let doc = |at: f64| {
        vec![
            rod.clone(),
            rectangle("s0000001", "xz", [at, 1.0], 2.0, 1.0),
            Helix::new("3", "6").cut("a0000001").text(),
            fillet(
                "f0000001",
                "x0000001",
                &["x0000001.helix_cut.Edge(G s0000001.sketch.Edge.na000001)"],
                "0.1",
            ),
        ]
    };
    let rebuild = engine();
    let model = published(&rebuild, &doc(-1.0));
    let error = failure(&model, "x0000001");
    assert_eq!(error.parameter(), Some("axis"), "{error:?}");
    assert!(
        !matches!(
            model.outcome(&FeatureId::new("f0000001").unwrap()),
            Some(FeatureOutcome::Built { .. })
        ),
        "a fillet of a refused helix cut built"
    );
    let model = published(&rebuild, &doc(9.0));
    summary(&model, "x0000001");
}

#[test]
fn a_profile_with_a_hole_sweeps_the_gates_most_turns() {
    // A square [10, 20] × [0, 10] with a circular hole r 1 at (15, 5): 5 curves, 100 turns
    // (the gate's most) at pitch 11, which clears the square's 10: 500 side faces, sent.
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            point("pa000001", 10.0, 0.0, false),
            point("pa000002", 20.0, 0.0, false),
            point("pa000003", 20.0, 10.0, false),
            point("pa000004", 10.0, 10.0, false),
            point("pc000001", 15.0, 5.0, false),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000002", "pa000003", false),
            line("na000003", "pa000003", "pa000004", false),
            line("na000004", "pa000004", "pa000001", false),
        ],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    );
    assert_sent(&[sketch, spring("11", "1100")]);
}

#[test]
fn a_pitch_at_exactly_a_hundred_times_a_slanted_axis_radius_sends_and_a_nanometre_more_is_refused()
{
    // The 3-4-5 diamond about the slanted axis through (0, 0) along (3, 4)/5 (a construction
    // line to (3, 4)): the diamond's box is [10, 12] × [0, 2], its centre (11, 1), whose
    // distance from the axis is |3·1 − 4·11|/5 = 41/5 = 8.2. So a pitch of 820 sends and
    // 820.000001 is refused; the diamond, 2 across each way, is at most
    // 6.6 to 8.2 along the axis, 1.6 tall, well under either.
    let diamond = |pitch: &str| {
        let sketch = sketch_of(
            "s0000001",
            "xz",
            &[
                point("pa000001", 11.0, 0.0, false),
                point("pa000002", 12.0, 1.0, false),
                point("pa000003", 11.0, 2.0, false),
                point("pa000004", 10.0, 1.0, false),
                point("pb000001", 0.0, 0.0, true),
                point("pb000002", 3.0, 4.0, true),
            ],
            &[
                line("na000001", "pa000001", "pa000002", false),
                line("na000002", "pa000002", "pa000003", false),
                line("na000003", "pa000003", "pa000004", false),
                line("na000004", "pa000004", "pa000001", false),
                line("nb000001", "pb000001", "pb000002", true),
            ],
            &[],
            &[],
        );
        let helix = Helix {
            axis: "nb000001",
            ..Helix::new(pitch, pitch)
        };
        vec![sketch, helix.text()]
    };
    assert_sent(&diamond("820"));
    let error = assert_refused_on(&diamond("820.000001"), "extent.pitch");
    // The radius, 41/5 in floating point, is 8.200000000000001: the refusal shows it as the
    // document's millimetres can say it, 8.2, and suggests the most pitch a document can
    // hold at most 100 times it, 820, not 820.0000000000001, which the reader refuses.
    let suggestion = error.suggestion().unwrap_or_default().to_owned();
    let most = suggestion
        .strip_prefix("make the pitch at most ")
        .and_then(|rest| rest.split(" mm").next())
        .unwrap_or_else(|| panic!("{suggestion}"))
        .to_owned();
    let text = super::pattern_docs::document(&diamond(&most));
    assert!(
        silico_core::document::read(text.as_bytes()).is_ok(),
        "the suggested pitch, {most}, isn't one a document can hold: {:?}",
        silico_core::document::read(text.as_bytes()).err()
    );
    assert!(error.message().contains("radius, 8.2 mm"), "{error:?}");
}

#[test]
fn a_patterned_and_a_mirrored_helix_send_one_helix_and_name_each_copys_turns() {
    // A spring (no base) patterned 3 about z and mirrored across yz: one sweep, reused by
    // every copy (its key the same), each copy's turn named under its own C.
    for (pattern, copy) in [
        (
            polar("t0000001", "x0000001", &of("x0000001"), "z", "360", 3),
            "C2",
        ),
        (mirror("t0000001", "x0000001", &of("x0000001"), "yz"), "C1"),
    ] {
        let rebuild = engine();
        let model = published(
            &rebuild,
            &[
                circles("s0000001", "xz", &[([10.0, 0.0], 1.0)]),
                spring("5", "20"),
                pattern,
            ],
        );
        summary(&model, "t0000001");
        assert_eq!(helices_sent(rebuild.kernel()), 1);
        let map = super::pattern_docs::map(&model, "t0000001");
        let names: Vec<String> = super::pattern_docs::names(&map)
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        let want = "x0000001.helix.Face(G turn4 s0000001.sketch.Edge.ca000001)";
        assert!(
            names.iter().any(|n| n.contains(copy) && n.contains(want)),
            "no {copy} of {want} among {names:?}"
        );
    }
}

/// What each feature of a document like the spring's makes, for names read against it.
fn makers(id: &FeatureId) -> Option<Maker> {
    match id.as_str() {
        "x0000001" => Some(Maker::By(OpCode::Helix)),
        "s0000001" => Some(Maker::By(OpCode::Sketch)),
        "t0000001" => Some(Maker::By(OpCode::PolarPattern)),
        "h0000001" => Some(Maker::By(OpCode::Hole)),
        _ => None,
    }
}

#[test]
fn hostile_turns_in_names_are_refused_with_a_column_never_a_panic() {
    for (text, says) in [
        // An `I` source: a helix's own boolean bites its sweep, so no `I`, and no turn there.
        (
            "x0000001.helix.Face(I turn1 s0000001.sketch.Edge.0a1b2c3d)",
            "a turn is of what a helix generated",
        ),
        // A count past u32.
        (
            "x0000001.helix.Face(G turn4294967296 s0000001.sketch.Edge.0a1b2c3d)",
            "past 4294967295",
        ),
        // Two turns.
        (
            "x0000001.helix.Face(G turn1 turn2 s0000001.sketch.Edge.0a1b2c3d)",
            "",
        ),
        // A turn with no space after its count.
        (
            "x0000001.helix.Face(G turn1s0000001.sketch.Edge.0a1b2c3d)",
            "",
        ),
        // A turn and a hole's role.
        (
            "x0000001.helix.Face(G turn1 wall s0000001.sketch.Vertex.0a1b2c3d)",
            "",
        ),
        // A turn under a hole.
        (
            "h0000001.hole.Face(G turn1 wall s0000001.sketch.Vertex.0a1b2c3d)",
            "a turn is a helix's",
        ),
        // A turn at the end of the text.
        ("x0000001.helix.Face(G turn1", ""),
        ("x0000001.helix.Face(G turn", ""),
    ] {
        let error = Name::parse(text, &makers).unwrap_err();
        assert!(
            error.column >= 1 && error.column <= text.len() + 1,
            "{text}: {error}"
        );
        assert!(error.why.contains(says), "{text}: {}", error.why);
    }
    // A turn inside a pattern's copy reads back as written.
    let text = "t0000001.polar_pattern.Face(C2 x0000001.helix.Face(G turn100 s0000001.sketch.Edge.0a1b2c3d))";
    let name = Name::parse(text, &makers).unwrap_or_else(|e| panic!("{text}: {e}"));
    assert_eq!(name.to_string(), text);
}

#[test]
fn a_fillet_on_a_turn_past_the_helixs_last_is_reference_broken_with_candidates() {
    // The spring makes 4 turns; turn 5 names nothing in it, and turn 100 (the grammar's
    // most) nothing either: each fillet fails loudly, naming the turn's edge, never re-pointed.
    for turn in [5, 100] {
        let rebuild = engine();
        let model = published(
            &rebuild,
            &[
                circles("s0000001", "xz", &[([10.0, 0.0], 1.0)]),
                spring("5", "20"),
                fillet(
                    "f0000001",
                    "x0000001",
                    &[&format!(
                        "x0000001.helix.Edge(G turn{turn} s0000001.sketch.Edge.ca000001)"
                    )],
                    "0.1",
                ),
            ],
        );
        let Some(FeatureOutcome::Broken { errors, total }) =
            model.outcome(&FeatureId::new("f0000001").unwrap())
        else {
            panic!(
                "turn {turn}: {:?}",
                model.outcome(&FeatureId::new("f0000001").unwrap())
            );
        };
        assert_eq!(*total, 1);
        assert_eq!(errors[0].code(), ErrorCode::ReferenceBroken, "{errors:?}");
        assert!(!errors[0].candidates().is_empty(), "{errors:?}");
    }
}

#[test]
fn a_triangle_off_a_slanted_axis_is_held_to_its_box_centres_radius() {
    // A spec pin, not a break: the steepness's radius is the profile's box's centre's
    // distance from the axis (FreeCAD's getProfileCenterPoint, section 7.2), not its
    // centroid's. The triangle (−10, −9.9), (10, 10.1), (−10, 10.1) lies wholly left of the
    // line y = x (y − x from 0.1 to 20.1), its centroid (−3.33, 3.43) 4.79 from it, but its
    // box's centre (0, 0.1) only 0.1/√2 = 0.0707: so a pitch of 40 (1 turn; 28.3 tall along the
    // axis) is refused, past 7.07, and the refusal says the radius it used.
    let sketch = |pitch: &str| {
        let s = polygon(
            "s0000001",
            "xz",
            &[[-10.0, -9.9], [10.0, 10.1], [-10.0, 10.1]],
        );
        let s = s.replace(
            r#"], "lines": ["#,
            r#", {"id": "pb000001", "x": 0, "y": 0, "construction": true}, {"id": "pb000002", "x": 1, "y": 1, "construction": true}], "lines": [{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": true}, "#,
        );
        let helix = Helix {
            axis: "nb000001",
            ..Helix::new(pitch, pitch)
        };
        vec![s, helix.text()]
    };
    let error = assert_refused_on(&sketch("40"), "extent.pitch");
    assert!(error.message().contains("radius, 0.0707"), "{error:?}");
}

#[test]
fn an_edge_lying_on_the_axis_is_told_apart_from_one_touching_it() {
    // A 10 by 5 rectangle on xz with a side on the sketch's y axis (x = 0), at x ≤ 0. Its
    // sides on the axis's side: the one along it lies on it (both ends 0 from it), the two
    // across it touch it (one end 0, the other 10 off), and the far one, 10 off, doesn't
    // reach it. The message tells of the first that reaches it, and the elements are all
    // three, in the order the profile's loop takes them (na000001, then back round through
    // na000004).
    let on_first = polygon(
        "s0000001",
        "xz",
        &[[0.0, 5.0], [0.0, 0.0], [-10.0, 0.0], [-10.0, 5.0]],
    );
    let error = assert_refused_on(&[on_first, spring("10", "20")], "axis");
    assert_eq!(
        error.message(),
        "helix x0000001's profile reaches its axis: line na000001 lies on it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid",
        "{error:?}"
    );
    assert_eq!(
        error.elements(),
        ["na000001", "na000004", "na000002"],
        "{error:?}"
    );
    assert_eq!(error.elements_total(), 3, "{error:?}");
    let touching_first = polygon(
        "s0000001",
        "xz",
        &[[0.0, 0.0], [-10.0, 0.0], [-10.0, 5.0], [0.0, 5.0]],
    );
    let error = assert_refused_on(&[touching_first, spring("10", "20")], "axis");
    assert_eq!(
        error.message(),
        "helix x0000001's profile reaches its axis: line na000001 touches it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid",
        "{error:?}"
    );
    assert_eq!(
        error.elements(),
        ["na000001", "na000004", "na000003"],
        "{error:?}"
    );
}

#[test]
fn a_slanted_axis_off_the_origin_reaches_from_its_foot() {
    // The axis: the construction line from (400060, −299920) 5 along (0.6, 0.8). The point of
    // it nearest the sketch's origin, its foot, is (400000, −300000) (100 back along it; the
    // foot · (0.6, 0.8) = 240000 − 240000 = 0), 500000 from the origin. The disc r 1 at the
    // foot plus 100 along (0.8, −0.6), (400080, −300060), is 101 at most from the foot, so
    // the profile reaches 500101 as it turns; 499900 up (100 turns of 4999) is past a
    // kilometre by 1. Measured from the origin itself, or from the axis's first point, it
    // would read otherwise: |(400080, −300060)| + 1 = 500101.01, and 101 + 100.
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            point("pc000001", 400_080.0, -300_060.0, false),
            point("pb000001", 400_060.0, -299_920.0, true),
            point("pb000002", 400_063.0, -299_916.0, true),
        ],
        &[line("nb000001", "pb000001", "pb000002", true)],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    );
    let helix = Helix {
        axis: "nb000001",
        ..Helix::new("4999", "499900")
    };
    let error = assert_refused_on(&[sketch, helix.text()], "extent");
    let reach: f64 = error
        .message()
        .strip_prefix("helix x0000001's profile reaches up to ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{error:?}"));
    assert!((reach - 500_101.0).abs() < 1e-6, "{reach}: {error:?}");
    assert!(
        error
            .message()
            .ends_with("and its height is 499900 mm: together past the 1000000 mm (a kilometre) a model may reach"),
        "{error:?}"
    );
}

#[test]
fn a_profile_exactly_occts_tolerance_from_its_axis_reaches_it_and_a_tenth_of_a_nanometre_more_clears_it()
 {
    // About the sketch's y axis on xz, a point's signed distance is −x, exactly; the file's
    // 0.0000001 reads as the same f64 as OCCT's 1e-7. A 10 by 5 rectangle whose near side
    // is at x = −0.0000001 is 1e-7 off the axis: within the tolerance, it reaches it, its
    // near side lying on it and the two sides across touching it; at x = −0.0000002 it
    // clears it, and is sent. The same on the axis's other side, at x = 0.0000001 and
    // 0.0000002.
    let near = |x: f64, far: f64| {
        polygon(
            "s0000001",
            "xz",
            &[[x, 5.0], [x, 0.0], [far, 0.0], [far, 5.0]],
        )
    };
    for (x, far) in [(-0.0000001, -10.0), (0.0000001, 10.0)] {
        let error = assert_refused_on(&[near(x, far), spring("10", "20")], "axis");
        assert_eq!(
            error.message(),
            "helix x0000001's profile reaches its axis: line na000001 lies on it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid",
            "x {x}: {error:?}"
        );
        assert_eq!(error.elements_total(), 3, "x {x}: {error:?}");
    }
    for (x, far) in [(-0.0000002, -10.0), (0.0000002, 10.0)] {
        assert_sent(&[near(x, far), spring("10", "20")]);
    }
}

#[test]
fn an_edge_past_its_axis_by_exactly_occts_tolerance_touches_it_and_never_crosses_it() {
    // A side from x = 0.0000001 (−1e-7 from the y axis, exactly) to x = −10 (10 from it)
    // runs past the axis by the tolerance alone: it touches it. So does a side from
    // x = −0.0000001 (1e-7) to x = 5 (−5), reaching over the axis by the tolerance alone.
    // Each is the rectangle's first side, which the message tells of.
    for (x, far) in [(0.0000001, -10.0), (-0.0000001, 5.0)] {
        let profile = polygon(
            "s0000001",
            "xz",
            &[[x, 0.0], [far, 0.0], [far, 5.0], [x, 5.0]],
        );
        let error = assert_refused_on(&[profile, spring("10", "20")], "axis");
        assert!(
            error.message().starts_with(
                "helix x0000001's profile reaches its axis: line na000001 touches it,"
            ),
            "x {x}: {error:?}"
        );
    }
}

/// A rectangle on xz from x = −`near` to −(`near` + `wide`) and y = 0 to `tall`: on the
/// positive side of the sketch's y axis (a point's signed distance from it is −x, exactly),
/// `near` from it at its nearest, `tall` along it exactly (its extent along the axis is its
/// top's y less 0).
fn bar(near: f64, wide: f64, tall: f64) -> String {
    polygon(
        "s0000001",
        "xz",
        &[
            [-near, 0.0],
            [-near - wide, 0.0],
            [-near - wide, tall],
            [-near, tall],
        ],
    )
}

#[test]
fn a_pitch_exactly_occts_tolerance_under_the_profile_touches_the_next_turn() {
    // The profile is 5.0000001 tall, and 5.0000001 − 1e-7 is 5 exactly in f64: a pitch of 5
    // is within the tolerance of the profile, so each turn touches the next, not overlaps it.
    let error = assert_refused_on(
        &[bar(10.0, 1.0, 5.0000001), spring("5", "10")],
        "extent.pitch",
    );
    assert!(
        error.message().ends_with("so each turn touches the next"),
        "{error:?}"
    );
}

#[test]
fn a_part_turns_height_exactly_occts_tolerance_under_the_profile_touches_its_start() {
    // 4.999999 of a pitch of 5, one nanometre short of a turn, its end 2π · 2e-7 back from
    // its start; the profile 0.05 from the axis, so the end comes within
    // 2 · 0.05 · sin(π · 2e-7) = 6.3e-8 of the start: refused. The profile is 4.9999991
    // tall, and 4.9999991 − 1e-7 is 4.999999 exactly in f64: the end touches the start.
    let error = assert_refused_on(
        &[bar(0.05, 1.0, 4.9999991), spring("5", "4.999999")],
        "extent.height",
    );
    assert!(
        error.message().ends_with("so its end touches its start"),
        "{error:?}"
    );
}

#[test]
fn a_turn_and_more_is_never_held_to_a_part_turns_gap() {
    // 1.990001 at a pitch of 1.000001: a whole turn and 0.99 of another, the profile a
    // micrometre from the axis. Were the last part turn's gap asked of it, its end, 0.01 of
    // a turn short of the next whole, comes within 2 · 0.000001 · sin(π · 0.0100009) = 6.3e-8
    // of the turn before's start; but that start is a pitch below, past the profile's 1 tall:
    // only a turn short of whole has a gap to bound. Sent.
    assert_sent(&[bar(0.000001, 10.0, 1.0), spring("1.000001", "1.990001")]);
}

#[test]
fn a_part_turn_on_the_axiss_positive_side_measures_its_gap_from_its_nearest_point() {
    // A disc r 1 at x = −10, 9 to 11 on the y axis's positive side, 0.999 of a turn of 1.5:
    // its end 2π · 0.001 back from its start, 2 · 9 · sin(π · 0.001) = 0.0565 from it. Built.
    assert_sent(&[
        circles("s0000001", "xz", &[([-10.0, 0.0], 1.0)]),
        spring("1.5", "1.4985"),
    ]);
}

#[test]
fn a_part_turns_side_passing_its_start_is_bounded_from_the_nearest_angle_between() {
    // A turn a nanometre short of whole at a pitch of 1000, the profile a little shorter than
    // its height, so the end starts above the start's top and the turn's side, just before
    // the end, passes beside the start (docs/ports/helix.md, section 7.2). The bound is the
    // least distance from the origin of the segment (slope · φ, rise · (level − φ)), φ from
    // the end's angle to the level where the side's bottom passes the start's top, its least
    // at φ = rise² · level / (slope² + rise²), between them. Worked in f64 as the code
    // works it (rise = 1000/2π, slope = the chord's at the level over the level, about the
    // nearest point's distance):
    // - 999.9999989 tall, 14.5 from the axis: level 2π · 1.1e-9, the bound 9.9803e-8, within
    //   1e-7: refused. Taken at either end of φ's range, or with another rise, it's past
    //   1e-7 by 0.11% or more.
    // - 999.9999961 tall, 7.8 from the axis (6 wide, so its box's centre is 10.8 from it,
    //   steep enough for a pitch of 1000): the bound 1.9091e-7, past 1e-7: built. With a
    //   rise of 1000 mod 2π, it's under 1e-7.
    let error = assert_refused_on(
        &[bar(14.5, 1.0, 999.9999989), spring("1000", "999.999999")],
        "extent.height",
    );
    assert!(
        error
            .message()
            .starts_with("helix x0000001's turns meet: its height, 999.999999 mm, is all but 1e-6 mm of a turn of its pitch, 1000 mm"),
        "{error:?}"
    );
    assert_sent(&[bar(7.8, 6.0, 999.9999961), spring("1000", "999.999999")]);
}

#[test]
fn turns_about_a_slanted_axis_meet_by_the_profiles_extent_along_that_axis_not_across_it() {
    // The axis: the line from (10, 20) 5 along (0.6, 0.8). The rectangle 10 across it and 5
    // along it, its corners (14, 17), (22, 11), (25, 15), (17, 21): 5 to 15 off the axis, and
    // 0 to 5 along it (each corner less (10, 20), dotted with (0.6, 0.8)). A pitch of 5
    // touches the next turn. Along (−0.6, 0.8), square to it, the rectangle is 11.
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            point("pa000001", 14.0, 17.0, false),
            point("pa000002", 22.0, 11.0, false),
            point("pa000003", 25.0, 15.0, false),
            point("pa000004", 17.0, 21.0, false),
            point("pb000001", 10.0, 20.0, true),
            point("pb000002", 13.0, 24.0, true),
        ],
        &[
            line("na000001", "pa000001", "pa000002", false),
            line("na000002", "pa000002", "pa000003", false),
            line("na000003", "pa000003", "pa000004", false),
            line("na000004", "pa000004", "pa000001", false),
            line("nb000001", "pb000001", "pb000002", true),
        ],
        &[],
        &[],
    );
    let helix = Helix {
        axis: "nb000001",
        ..Helix::new("5", "10")
    };
    let error = assert_refused_on(&[sketch, helix.text()], "extent.pitch");
    assert_eq!(
        error.message(),
        "helix x0000001's turns meet: its profile is 5 mm tall along the axis, and its pitch is 5 mm, so each turn touches the next",
        "{error:?}"
    );
}

#[test]
fn a_profiles_radius_is_its_box_centres_distance_from_an_axis_off_the_origin() {
    // The axis: the line from (10, 20) 5 along (0.6, 0.8). The disc r 1 at (18, 14), its
    // box's centre: (18, 14) − (10, 20) = (8, −6), 10 across the axis (0.6 · −6 − 0.8 · 8 =
    // −10), none along it. So a pitch of 1000.000001 is past 100 times its radius, and
    // 999.999 within it. Measured from the origin, or with the centre mirrored through it,
    // the radius would be 14, 26, or 2.
    let profile = || {
        sketch_of(
            "s0000001",
            "xz",
            &[
                point("pc000001", 18.0, 14.0, false),
                point("pb000001", 10.0, 20.0, true),
                point("pb000002", 13.0, 24.0, true),
            ],
            &[line("nb000001", "pb000001", "pb000002", true)],
            &[
                r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                    .to_owned(),
            ],
            &[],
        )
    };
    let about = |pitch| {
        Helix {
            axis: "nb000001",
            ..Helix::new(pitch, pitch)
        }
        .text()
    };
    let error = assert_refused_on(&[profile(), about("1000.000001")], "extent.pitch");
    assert!(
        error
            .message()
            .starts_with("helix x0000001's pitch, 1000.000001 mm, is more than 100 times its profile's radius, 10 mm (its box's centre's distance from the axis)"),
        "{error:?}"
    );
    assert_sent(&[profile(), about("999.999")]);
}

#[test]
fn an_arcs_bulge_counts_in_a_helixs_reach_from_a_foot_off_the_origin() {
    // The axis: the line from (−400, 300) 5 along (0.6, 0.8); its foot is (−400, 300) itself
    // ((−400, 300) · (0.6, 0.8) = 0), 500 from the origin. The arc about
    // (798800, −599100) = the foot + 999000 · (0.8, −0.6), r 5, counter-clockwise from the
    // centre − (3, 4) to the centre + (3, 4) through the centre + (4, −3), closed by its
    // chord: its farthest point from the foot is that bulge, 999005 from it. So the profile
    // reaches 500 + 999005 = 999505 as it turns, and 600 up is past a kilometre.
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            point("pa000001", 798_800.0, -599_100.0, false),
            point("pa000002", 798_797.0, -599_104.0, false),
            point("pa000003", 798_803.0, -599_096.0, false),
            point("pb000001", -400.0, 300.0, true),
            point("pb000002", -397.0, 304.0, true),
        ],
        &[
            line("na000001", "pa000003", "pa000002", false),
            line("nb000001", "pb000001", "pb000002", true),
        ],
        &[],
        &[arc("aa000001", "pa000001", "pa000002", "pa000003")],
    );
    let helix = Helix {
        axis: "nb000001",
        ..Helix::new("600", "600")
    };
    let error = assert_refused_on(&[sketch, helix.text()], "extent");
    let reach: f64 = error
        .message()
        .strip_prefix("helix x0000001's profile reaches up to ")
        .and_then(|rest| rest.split(' ').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or_else(|| panic!("{error:?}"));
    assert!((reach - 999_505.0).abs() < 1e-6, "{reach}: {error:?}");
}
