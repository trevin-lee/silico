//! The helix on the fake kernel: what its rebuild sends (docs/ports/helix.md, section 7.3),
//! each value by hand from the document's numbers: the axis placed by the sketch's plane,
//! the pitch, and the whole turns and the part of one worked out in nanometres; which edits
//! sweep again (the keys); and the rebuild's refusals in section 7.4's words. The geometry is
//! the real kernel's (silico-kernel's `helix_documents.rs`); the fake builds symbols, so only
//! requests and outcomes are read.

use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::Op;
use silico_core::recompute::{Model, Recompute};
use silico_protocol::Hand;

use super::helices::{Helix, spring};
use super::pattern_docs::{failure, summary};
use super::sweeps::{box_at, circles, rectangle, sketch_of};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// What one helix request held: its axis's point and direction, pitch, whole turns, part
/// turn, hand, and way.
type Sent = ([f64; 3], [f64; 3], f64, u32, f64, Hand, bool);

/// Every helix request sent, in order.
fn helices(kernel: &FakeKernel) -> Vec<Sent> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::HelixSweep {
                axis,
                pitch,
                whole,
                part,
                hand,
                reversed,
                ..
            } => Some((
                axis.origin,
                axis.direction,
                pitch,
                whole,
                part,
                hand,
                reversed,
            )),
            _ => None,
        })
        .collect()
}

/// The one helix request `features` sends, on a fresh rebuild.
fn sent(features: &[String]) -> Sent {
    let rebuild = engine();
    published(&rebuild, features);
    let sent = helices(rebuild.kernel());
    assert_eq!(sent.len(), 1, "{sent:?}");
    sent[0]
}

/// The plan's disc, r 1 at `[x, y]` on the xz sketch `s0000001`.
fn disc_at(at: [f64; 2]) -> String {
    circles("s0000001", "xz", &[(at, 1.0)])
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];

#[test]
fn a_helixs_request_holds_its_axis_placed_its_pitch_and_its_turns_in_integers() {
    // The spring: about the xz sketch's y axis, the model's +z through the origin; 20 at
    // pitch 5 is 4 whole turns and no part.
    assert_eq!(
        sent(&[disc_at([10.0, 0.0]), spring("5", "20")]),
        ([0.0; 3], UP, 5.0, 4, 0.0, Hand::Right, false)
    );
    // 22.5 at 5: 4 turns and a half.
    let (_, _, _, whole, part, ..) = sent(&[disc_at([10.0, 0.0]), spring("5", "22.5")]);
    assert_eq!((whole, part), (4, 0.5));
    // Section 7.8: 2.1 at 0.7 is 3 turns and no part (2.1/0.7 is 3.0000000000000004 in
    // floating point), and 0.3 at 0.1 is 3 and no part (2.9999999999999996).
    for (pitch, height, radius) in [("0.7", "2.1", 0.25), ("0.1", "0.3", 0.04)] {
        let (_, _, p, whole, part, ..) = sent(&[
            circles("s0000001", "xz", &[([5.0, 0.0], radius)]),
            spring(pitch, height),
        ]);
        assert_eq!((whole, part), (3, 0.0), "{height} at {pitch}");
        assert_eq!(p, if pitch == "0.7" { 0.7 } else { 0.1 });
    }
    // The least part a helix takes, 1e-5 of a turn: 50 nm of a 5 mm pitch.
    let (_, _, _, whole, part, ..) = sent(&[disc_at([10.0, 0.0]), spring("5", "20.00005")]);
    assert_eq!((whole, part), (4, 50.0 / 5_000_000.0));
    // A left hand, reversed: both sent as they are.
    let left = Helix {
        hand: "left",
        reversed: true,
        ..Helix::new("5", "20")
    };
    assert_eq!(
        sent(&[disc_at([10.0, 0.0]), left.text()]),
        ([0.0; 3], UP, 5.0, 4, 0.0, Hand::Left, true)
    );
    // The xz sketch's x axis: the model's +x.
    let along_x = Helix {
        axis: "x_axis",
        ..Helix::new("5", "20")
    };
    assert_eq!(
        sent(&[disc_at([0.0, 10.0]), along_x.text()]).1,
        [1.0, 0.0, 0.0]
    );
}

#[test]
fn a_line_of_the_sketch_is_an_axis_from_its_from_towards_its_to() {
    // On xy, a construction line from (0, 3) to (0, 5): the axis through (0, 3, 0) along
    // +y, its direction the line's divided by its length 2.
    let sketch = sketch_of(
        "s0000001",
        "xy",
        &[
            r#"{"id": "pc000001", "x": 10, "y": 0, "construction": false}"#.to_owned(),
            r#"{"id": "pa000001", "x": 0, "y": 3, "construction": true}"#.to_owned(),
            r#"{"id": "pa000002", "x": 0, "y": 5, "construction": true}"#.to_owned(),
        ],
        &[
            r#"{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true}"#
                .to_owned(),
        ],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    );
    let helix = Helix {
        axis: "na000001",
        ..Helix::new("5", "20")
    };
    assert_eq!(
        sent(&[sketch, helix.text()]),
        (
            [0.0, 3.0, 0.0],
            [0.0, 1.0, 0.0],
            5.0,
            4,
            0.0,
            Hand::Right,
            false
        )
    );
}

#[test]
fn a_cuts_base_changed_sweeps_nothing_again_and_a_hand_changed_does() {
    // The sweep's step is keyed by its faces, axis, pitch, turns, hand, and way, never its
    // base: a taller block cuts again with the helix it had.
    let thread = |height: f64, hand: &'static str| {
        vec![
            box_at("k0000001", [-15.0, -15.0, 0.0], 30.0, 30.0, height),
            rectangle("s0000001", "xz", [9.0, 1.0], 2.0, 1.0),
            Helix {
                hand,
                ..Helix::new("3", "6").cut("k0000001")
            }
            .text(),
        ]
    };
    let rebuild = engine();
    published(&rebuild, &thread(20.0, "right"));
    published(&rebuild, &thread(25.0, "right"));
    assert_eq!(helices(rebuild.kernel()).len(), 1);
    published(&rebuild, &thread(25.0, "left"));
    let sent = helices(rebuild.kernel());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].5, Hand::Left);
}

/// A disc r 1 at (10, 10) on xz and a construction line on it from (0, `x0`) to (0, `x0` +
/// 2) (along +z) or, `across`, from (`x0`, 0) to (`x0` + 2, 0) (along +x), helix
/// `x0000001`'s axis.
fn disc_and_line(x0: f64, across: bool) -> String {
    let (from, to) = if across {
        ([x0, 0.0], [x0 + 2.0, 0.0])
    } else {
        ([0.0, x0], [0.0, x0 + 2.0])
    };
    let point = |id: &str, [x, y]: [f64; 2], construction: bool| {
        format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": {construction}}}"#)
    };
    sketch_of(
        "s0000001",
        "xz",
        &[
            point("pc000001", [10.0, 10.0], false),
            point("pa000001", from, true),
            point("pa000002", to, true),
        ],
        &[
            r#"{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true}"#
                .to_owned(),
        ],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    )
}

/// A document, and what its helix request holds that the first's didn't.
type Edit = (Vec<String>, fn(&Sent) -> bool);

#[test]
fn each_value_a_helixs_sweep_is_keyed_by_sweeps_again_once_changed() {
    // Each edit changes one value the kernel's request holds from the first's, and sends
    // one more request with it.
    let helix = |line: f64, across: bool, pitch: &str, height: &str, hand, reversed| {
        vec![
            disc_and_line(line, across),
            Helix {
                axis: "na000001",
                hand,
                reversed,
                ..Helix::new(pitch, height)
            }
            .text(),
        ]
    };
    // Each edit on an engine of its own, after the first: an engine keeps its last two
    // models, so an edit after another would differ from both in more than its value.
    let first = helix(0.0, false, "5", "20", "right", false);
    let edits: [Edit; 7] = [
        // The axis's point: the line from (0, 1).
        (helix(1.0, false, "5", "20", "right", false), |s| {
            s.0 == [0.0, 0.0, 1.0]
        }),
        // Its direction alone: a line along +x from (0, 0).
        (helix(0.0, true, "5", "20", "right", false), |s| {
            s.0 == [0.0, 0.0, 0.0] && s.1 == [1.0, 0.0, 0.0]
        }),
        // The pitch alone: 4, for the same 4 turns.
        (helix(0.0, false, "4", "16", "right", false), |s| {
            s.2 == 4.0 && s.3 == 4 && s.4 == 0.0
        }),
        // The whole turns: 5 at 5.
        (helix(0.0, false, "5", "25", "right", false), |s| s.3 == 5),
        // The part: 4.5 turns.
        (helix(0.0, false, "5", "22.5", "right", false), |s| {
            s.3 == 4 && s.4 == 0.5
        }),
        // The hand.
        (helix(0.0, false, "5", "20", "left", false), |s| {
            s.5 == Hand::Left
        }),
        // The way.
        (helix(0.0, false, "5", "20", "right", true), |s| s.6),
    ];
    for (k, (features, holds)) in edits.iter().enumerate() {
        let rebuild = engine();
        published(&rebuild, &first);
        published(&rebuild, features);
        let sent = helices(rebuild.kernel());
        assert_eq!(sent.len(), 2, "edit {k}: {sent:?}");
        assert!(holds(&sent[1]), "edit {k}: {:?}", sent[1]);
    }
}

#[track_caller]
fn assert_refused(
    features: &[String],
    parameter: &str,
    message: &str,
    suggestion: &str,
    elements: &[&str],
) {
    let rebuild = engine();
    let model = published(&rebuild, features);
    let error = failure(&model, "x0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("x0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some(parameter), "{error:?}");
    assert_eq!(error.message(), message);
    assert_eq!(error.suggestion(), Some(suggestion));
    assert_eq!(error.elements(), elements, "{error:?}");
    assert_eq!(error.elements_total(), elements.len() as u64, "{error:?}");
    // Refused before the kernel sees it.
    assert!(helices(rebuild.kernel()).is_empty());
}

#[test]
fn a_profile_that_reaches_its_axis_is_refused_naming_each_curve_that_does() {
    // Decision 7: a disc centred on the axis crosses it (FreeCAD's H10), one touching it
    // touches it, and a rectangle with a side on it lies on it, its two sides from it
    // touching it.
    for (at, how) in [([0.0, 0.0], "crosses it"), ([1.0, 0.0], "touches it")] {
        assert_refused(
            &[disc_at(at), spring("5", "20")],
            "axis",
            &format!(
                "helix x0000001's profile reaches its axis: circle ca000001 {how}, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid"
            ),
            "move the profile off the axis, or revolve it instead",
            &["ca000001"],
        );
    }
    let rebuild = engine();
    let model = published(
        &rebuild,
        &[
            rectangle("s0000001", "xz", [0.0, 0.0], 5.0, 2.0),
            spring("5", "20"),
        ],
    );
    let error = failure(&model, "x0000001");
    assert_eq!(error.parameter(), Some("axis"));
    let mut elements = error.elements().to_vec();
    elements.sort();
    assert_eq!(elements, ["na000001", "na000003", "na000004"]);
    // The message names the first curve of the profile's loop that reaches the axis.
    assert_eq!(
        error.message(),
        "helix x0000001's profile reaches its axis: line na000001 touches it, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid"
    );
    // 1e-7 off it is on it; a nanometre off it is off it.
    let rebuild = engine();
    let model = published(
        &rebuild,
        &[
            rectangle("s0000001", "xz", [0.000001, 0.0], 5.0, 2.0),
            spring("5", "20"),
        ],
    );
    summary(&model, "x0000001");
}

#[test]
fn turns_that_meet_are_refused_and_half_a_turn_builds() {
    // Decision 6: a disc 2 tall at pitch 2 touches its next turn, at 1.5 overlaps it.
    // One whole turn is enough to meet.
    for (pitch, height, meets) in [
        ("2", "8", "touches"),
        ("1.5", "6", "overlaps"),
        ("2", "2", "touches"),
        ("1.5", "1.5", "overlaps"),
    ] {
        assert_refused(
            &[disc_at([10.0, 0.0]), spring(pitch, height)],
            "extent.pitch",
            &format!(
                "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is {pitch} mm, so each turn {meets} the next"
            ),
            "make the pitch more than 2 mm, or the profile shorter along the axis",
            &[],
        );
    }
    // Half a turn sweeps nothing twice, whatever the pitch; a nanometre over the profile's
    // height clears its next turn.
    for (pitch, height) in [("1.5", "0.75"), ("2.000001", "8.000004")] {
        let rebuild = engine();
        summary(
            &published(&rebuild, &[disc_at([10.0, 0.0]), spring(pitch, height)]),
            "x0000001",
        );
    }
}

#[test]
fn a_turn_short_of_whole_whose_end_comes_within_1e_7_of_its_start_is_refused() {
    // Less than a turn sweeps nothing twice, but its end face is its start face turned
    // 2π(1 − f) back and raised H. A strip x 1.75 to 2.25, 151 tall, at pitch 150 and height
    // 149.999999: its end lies beside its start's top millimetre, the chord at the nearest
    // radius 2 · 1.75 · sin(π/150000000) = 7.3e-8 from it, within 1e-7: refused, overlapping.
    assert_refused(
        &[
            rectangle("s0000001", "xz", [1.75, 0.0], 0.5, 151.0),
            spring("150", "149.999999"),
        ],
        "extent.height",
        "helix x0000001's turns meet: its height, 149.999999 mm, is all but 1e-6 mm of a turn of its pitch, 150 mm, so the last of its turn comes within 1e-7 mm of its start, and its profile is 151 mm tall along the axis, so its end overlaps its start",
        "make the height smaller, or move the profile farther from the axis, so the last of its turn stays clear of its start",
        &[],
    );
    // A strip as tall as the height: its end starts level with its start's top, touching.
    assert_refused(
        &[
            rectangle("s0000001", "xz", [1.75, 0.0], 0.5, 150.0),
            spring("150.000001", "150"),
        ],
        "extent.height",
        "helix x0000001's turns meet: its height, 150 mm, is all but 1e-6 mm of a turn of its pitch, 150.000001 mm, so the last of its turn comes within 1e-7 mm of its start, and its profile is 150 mm tall along the axis, so its end touches its start",
        "make the height smaller, or move the profile farther from the axis, so the last of its turn stays clear of its start",
        &[],
    );
    // The gap is the chord at the profile's nearest point to the axis: a strip from 1.75 to
    // 4, either side of the axis, at 1.75 is 7.3e-8 from its start, though at its centre,
    // 2.875, it would be 1.2e-7, and at 4, 1.7e-7. Refused.
    for at in [1.75, -4.0] {
        let rebuild = engine();
        let model = published(
            &rebuild,
            &[
                rectangle("s0000001", "xz", [at, 0.0], 2.25, 151.0),
                spring("150", "149.999999"),
            ],
        );
        let error = failure(&model, "x0000001");
        assert_eq!(error.parameter(), Some("extent.height"), "{at}: {error:?}");
        assert!(
            error
                .message()
                .starts_with("helix x0000001's turns meet: its height"),
            "{at}: {error:?}"
        );
        assert!(helices(rebuild.kernel()).is_empty(), "{at}");
    }
    // The turn's side passes nearer the start than its end does: a strip from 0.01 to 2,
    // 99.9999 tall, at pitch 100 and height 99.99999 ends 9e-5 above the start's top, but a
    // millionth of a turn back from the start (2π · 1e-6) its bottom passes the start's top,
    // 6.3e-8 from it at 0.01 (FreeCAD 1.1.3 builds it valid, its boolean check finding it
    // self-intersecting). Refused, as turns that meet, its side named: half a turn of it
    // builds.
    let rebuild = engine();
    let model = published(
        &rebuild,
        &[
            rectangle("s0000001", "xz", [0.01, 0.0], 1.99, 99.9999),
            spring("100", "99.99999"),
        ],
    );
    let error = failure(&model, "x0000001");
    assert_eq!(error.parameter(), Some("extent.height"), "{error:?}");
    assert!(
        error
            .message()
            .ends_with("so its side passes its start just before its end"),
        "{error:?}"
    );
    assert!(helices(rebuild.kernel()).is_empty());
    let rebuild = engine();
    summary(
        &published(
            &rebuild,
            &[
                rectangle("s0000001", "xz", [0.01, 0.0], 1.99, 99.9999),
                spring("100", "50"),
            ],
        ),
        "x0000001",
    );
    // Past the rule's 1e-7, each passes it, as section 7.2 has it: a strip from 1 to 2,
    // 99.99999 tall, at height 99.999999, 6.3e-7 from its start at 1 (FreeCAD builds it
    // invalid, which the result check refuses). And a turn of at most a half has nothing to
    // pass: a strip from 1e-6 to 3, 1 tall, at height 1, its end face 2 · 1e-6 · sin(0.99π)
    // = 6.3e-8 from its start face, the body's own thickness there, joined to it through
    // it; a strip from 1.75 to 2.25, 2 tall, at height 30, 0.3 of a turn.
    for (at, width, tall, height) in [
        (1.0, 1.0, 99.99999, "99.999999"),
        (0.000001, 2.999999, 1.0, "1"),
        (1.75, 0.5, 2.0, "30"),
    ] {
        let rebuild = engine();
        summary(
            &published(
                &rebuild,
                &[
                    rectangle("s0000001", "xz", [at, 0.0], width, tall),
                    spring("100", height),
                ],
            ),
            "x0000001",
        );
    }
    // A micrometre under the height, its end starts a micrometre above its start's top, and
    // a tenth of a millimetre short of the pitch, 7.3e-3 beside it: each builds.
    for (tall, pitch, height) in [(149.999, "150.000001", "150"), (151.0, "150", "149.9")] {
        let rebuild = engine();
        summary(
            &published(
                &rebuild,
                &[
                    rectangle("s0000001", "xz", [1.75, 0.0], 0.5, tall),
                    spring(pitch, height),
                ],
            ),
            "x0000001",
        );
    }
}

#[test]
fn a_pitch_past_a_hundred_times_the_profiles_radius_is_refused() {
    // A disc r 0.25 at 1: its box's centre is 1 from the axis, so a pitch of 100 builds and
    // 100.000001 is refused. At its height of 100.000001, a pitch of 100 is a turn and a
    // nanometre, a sliver, so the largest pitch the gate takes is named instead:
    // 100000001 · 100000 / 100001 = 99999001.0 nm, a turn and 1000 nm, 1000 · 100000 ≥
    // 99999001.
    let disc = || circles("s0000001", "xz", &[([1.0, 0.0], 0.25)]);
    let rebuild = engine();
    summary(
        &published(&rebuild, &[disc(), spring("100", "100")]),
        "x0000001",
    );
    assert_refused(
        &[disc(), spring("100.000001", "100.000001")],
        "extent.pitch",
        "helix x0000001's pitch, 100.000001 mm, is more than 100 times its profile's radius, 1 mm (its box's centre's distance from the axis): OCCT's sweep of a helix that steep can fail or crash",
        "make the pitch at most 99.999001 mm, or move the profile farther from the axis",
        &[],
    );
}

/// A sketch `s0000001` on xz of one polygon of `corners` corners: the bottom from (10, 0)
/// along x in steps of 0.002, then up to (x, 1) above its last point, and back.
fn comb(corners: usize) -> String {
    let bottom = corners - 1;
    let x = |i: usize| format!("{}.{:03}", 10 + (2 * i) / 1000, (2 * i) % 1000);
    let mut points: Vec<String> = (0..bottom)
        .map(|i| {
            format!(
                r#"{{"id": "p{:07}", "x": {}, "y": 0, "construction": false}}"#,
                i + 1,
                x(i)
            )
        })
        .collect();
    points.push(format!(
        r#"{{"id": "p{corners:07}", "x": {}, "y": 1, "construction": false}}"#,
        x(bottom - 1)
    ));
    let lines: Vec<String> = (0..corners)
        .map(|i| {
            format!(
                r#"{{"id": "n{:07}", "from": "p{:07}", "to": "p{:07}", "construction": false}}"#,
                i + 1,
                i + 1,
                (i + 1) % corners + 1
            )
        })
        .collect();
    sketch_of("s0000001", "xz", &points, &lines, &[], &[])
}

#[test]
fn more_curves_or_side_faces_than_a_helix_makes_are_refused() {
    // 501 curves are refused whatever the turns; 500 sweep.
    assert_refused(
        &[comb(501), spring("5", "5")],
        "sketch",
        "helix x0000001's profile has 501 curves, more than the 500 a helix sweeps",
        "draw the profile with at most 500 curves",
        &[],
    );
    let rebuild = engine();
    summary(
        &published(&rebuild, &[comb(500), spring("5", "5")]),
        "x0000001",
    );
    // 23 curves: 86 turns make 1978 side faces and build; 87, or 86 and a half (a part turn
    // is a turn of faces), make 2001, past 2000.
    let rebuild = engine();
    summary(
        &published(&rebuild, &[comb(23), spring("5", "430")]),
        "x0000001",
    );
    for height in ["435", "432.5"] {
        assert_refused(
            &[comb(23), spring("5", height)],
            "extent",
            "helix x0000001 would make 2001 side faces, its profile's 23 curves in each of its 87 turns, more than the 2000 a helix makes",
            "make fewer turns, or draw the profile with fewer curves",
            &[],
        );
    }
}

#[test]
fn exactly_the_side_faces_a_helix_makes_build() {
    // 40 curves: 50 whole turns, or 49 and a half (a part turn is a turn of faces), make
    // 2000 side faces, the most a helix makes: built, not refused.
    for height in ["250", "247.5"] {
        let rebuild = engine();
        summary(
            &published(&rebuild, &[comb(40), spring("5", height)]),
            "x0000001",
        );
    }
}

#[test]
fn a_profile_whose_reach_and_height_pass_a_kilometre_is_refused() {
    // A disc r 1 at 999990 reaches 999991 from the origin; 20 up is past 1000000, and 9 up
    // is at it.
    let far = || disc_at([999_990.0, 0.0]);
    assert_refused(
        &[far(), spring("5", "20")],
        "extent",
        "helix x0000001's profile reaches up to 999991 mm from its sketch's origin as it turns about its axis, and its height is 20 mm: together past the 1000000 mm (a kilometre) a model may reach",
        "make the height smaller, or move the profile and its axis nearer the origin",
        &[],
    );
    let rebuild = engine();
    summary(
        &published(&rebuild, &[far(), spring("4.5", "9")]),
        "x0000001",
    );
}

#[test]
fn several_regions_are_refused_in_a_helixs_words() {
    assert_refused(
        &[
            circles("s0000001", "xz", &[([10.0, 0.0], 1.0), ([20.0, 0.0], 1.0)]),
            spring("5", "20"),
        ],
        "sketch",
        "sketch s0000001 makes 2 separate regions (inside loops ca000001 and ca000002), and helix x0000001 makes one solid of one region",
        "sweep each region in a helix of its own sketch, or join them into one region",
        &["ca000001", "ca000002"],
    );
    // A helix cut's too, in its own words.
    assert_refused(
        &[
            box_at("k0000001", [-30.0, -30.0, -5.0], 60.0, 60.0, 30.0),
            circles("s0000001", "xz", &[([10.0, 0.0], 1.0), ([20.0, 0.0], 1.0)]),
            Helix::new("5", "20").cut("k0000001").text(),
        ],
        "sketch",
        "sketch s0000001 makes 2 separate regions (inside loops ca000001 and ca000002), and helix_cut x0000001 makes one solid of one region",
        "sweep each region in a helix_cut of its own sketch, or join them into one region",
        &["ca000001", "ca000002"],
    );
}

#[test]
fn an_arcs_bulge_counts_in_a_helixs_reach() {
    // A line from (999981, 3) to (999981, −3) and the arc about (999985, 0), r 5, back
    // through (999990, 0): the profile reaches 999990 at the arc's bulge, its ends alone
    // 999981; 15 up passes a kilometre, refused, where 9 up (at a pitch of 11, above its
    // height of 10) is within it.
    let profile = || {
        let point = |id: &str, x: f64, y: f64| {
            format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
        };
        sketch_of(
            "s0000001",
            "xz",
            &[
                point("pa000001", 999_985.0, 0.0),
                point("pa000002", 999_981.0, 3.0),
                point("pa000003", 999_981.0, -3.0),
            ],
            &[
                r#"{"id": "na000001", "from": "pa000002", "to": "pa000003", "construction": false}"#
                    .to_owned(),
            ],
            &[],
            &[r#"{"id": "aa000001", "center": "pa000001", "start": "pa000003", "end": "pa000002", "construction": false}"#.to_owned()],
        )
    };
    assert_refused(
        &[profile(), spring("15", "15")],
        "extent",
        "helix x0000001's profile reaches up to 999990 mm from its sketch's origin as it turns about its axis, and its height is 15 mm: together past the 1000000 mm (a kilometre) a model may reach",
        "make the height smaller, or move the profile and its axis nearer the origin",
        &[],
    );
    let rebuild = engine();
    summary(
        &published(&rebuild, &[profile(), spring("11", "9")]),
        "x0000001",
    );
}

#[test]
fn the_outline_says_a_helixs_and_a_helix_cuts_fields() {
    // `silico show` and `git diff`'s text: each value the feature holds, its hand among them.
    let text = super::pattern_docs::document(&[
        box_at("k0000001", [-30.0, -30.0, -5.0], 60.0, 60.0, 30.0),
        disc_at([10.0, 0.0]),
        Helix {
            hand: "left",
            ..Helix::new("5", "20")
        }
        .text(),
        circles("s0000002", "xz", &[([31.0, 0.0], 1.0)]),
        Helix {
            id: "x0000002",
            sketch: "s0000002",
            axis: "x_axis",
            reversed: true,
            ..Helix::new("3", "7.5").cut("k0000001")
        }
        .text(),
    ]);
    let document = silico_core::document::read(text.as_bytes()).unwrap();
    let outline = silico_core::command::outline(&document);
    let line = |id: &str| {
        outline
            .lines()
            .find(|l| l.starts_with(id))
            .unwrap_or_else(|| panic!("{outline}"))
            .to_owned()
    };
    assert_eq!(
        line("x0000001"),
        "x0000001 \"Helix\" helix sketch s0000001, axis y_axis, extent pitch_height, extent.pitch 5, extent.height 20, extent.reversed false, hand left"
    );
    assert_eq!(
        line("x0000002"),
        "x0000002 \"Helix\" helix_cut base k0000001, sketch s0000002, axis x_axis, extent pitch_height, extent.pitch 3, extent.height 7.5, extent.reversed true, hand right"
    );
}

#[test]
fn the_outline_says_a_turn_forms_turns_as_the_document_writes_them() {
    // The turns as the file holds them, 4.5, never their billionths; and the third value,
    // derived, isn't said.
    for (helix, says) in [
        (
            Helix::pitch_turns("5", "4.5"),
            "x0000001 \"Helix\" helix sketch s0000001, axis y_axis, extent pitch_turns, extent.pitch 5, extent.turns 4.5, extent.reversed false, hand right",
        ),
        (
            Helix::height_turns("22.5", "4.5"),
            "x0000001 \"Helix\" helix sketch s0000001, axis y_axis, extent height_turns, extent.height 22.5, extent.turns 4.5, extent.reversed false, hand right",
        ),
    ] {
        let text = super::pattern_docs::document(&[disc_at([10.0, 0.0]), helix.text()]);
        let document = silico_core::document::read(text.as_bytes()).unwrap();
        let outline = silico_core::command::outline(&document);
        let line = outline
            .lines()
            .find(|l| l.starts_with("x0000001"))
            .unwrap_or_else(|| panic!("{outline}"));
        assert_eq!(line, says);
    }
}

#[test]
fn the_three_forms_of_one_helix_send_the_same_request() {
    // Section 7.1: the third value derived in integers, so P 5 and H 20, P 5 and T 4, and
    // H 20 and T 4 are one helix, 4 turns at 5; with a half turn, 4 and 0.5 (2500000 of
    // 5000000 nm, 500000000 of 10^9 billionths, each 0.5 exactly); and 2.1 at 0.7, 3 turns
    // (2100000 = 3 · 700000), where floating point's 2.1/0.7 is 3.0000000000000004.
    for (pitch, height, turns) in [("5", "20", "4"), ("5", "22.5", "4.5"), ("0.7", "2.1", "3")] {
        let disc = circles("s0000001", "xz", &[([5.0, 0.0], 0.25)]);
        let given = sent(&[disc.clone(), spring(pitch, height)]);
        assert_eq!(
            sent(&[disc.clone(), Helix::pitch_turns(pitch, turns).text()]),
            given,
            "pitch {pitch}, turns {turns}"
        );
        assert_eq!(
            sent(&[disc, Helix::height_turns(height, turns).text()]),
            given,
            "height {height}, turns {turns}"
        );
    }
    let (_, _, pitch, whole, part, ..) =
        sent(&[disc_at([10.0, 0.0]), Helix::pitch_turns("5", "4.5").text()]);
    assert_eq!((pitch, whole, part), (5.0, 4, 0.5));
    // Reversed, each form is sent reversed, the same request as `pitch_height`'s; and
    // reversed is not the same request as not.
    let reversed = sent(&[
        disc_at([10.0, 0.0]),
        Helix {
            reversed: true,
            ..Helix::new("5", "20")
        }
        .text(),
    ]);
    assert!(reversed.6);
    assert_ne!(
        reversed,
        sent(&[disc_at([10.0, 0.0]), Helix::new("5", "20").text()])
    );
    for helix in [Helix::pitch_turns("5", "4"), Helix::height_turns("20", "4")] {
        let form = helix.form;
        let text = Helix {
            reversed: true,
            ..helix
        }
        .text();
        assert_eq!(sent(&[disc_at([10.0, 0.0]), text]), reversed, "{form}");
    }
    // A pitch that isn't whole nanometres: 10 in 3 turns, 3333333 1/3 nm.
    let (_, _, pitch, whole, part, ..) =
        sent(&[disc_at([10.0, 0.0]), Helix::height_turns("10", "3").text()]);
    assert_eq!((whole, part), (3, 0.0));
    assert!((pitch - 10.0 / 3.0).abs() <= 1e-15, "{pitch}");
}

#[test]
fn the_turn_forms_are_refused_in_their_own_words() {
    // Steepness: 2000 at a radius of 10 is past 100 times it; `pitch_turns` names its pitch,
    // the steepest 1000 (any pitch keeps the gate's turns).
    assert_refused(
        &[disc_at([10.0, 0.0]), Helix::pitch_turns("2000", "1").text()],
        "extent.pitch",
        "helix x0000001's pitch, 2000 mm, is more than 100 times its profile's radius, 10 mm (its box's centre's distance from the axis): OCCT's sweep of a helix that steep can fail or crash",
        "make the pitch at most 1000 mm, or move the profile farther from the axis",
        &[],
    );
    // The reach: the disc reaches 11 from the origin, and 999990 more is past a kilometre;
    // `height_turns` is told its height, which is its own.
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::height_turns("999990", "1").text(),
        ],
        "extent",
        "helix x0000001's profile reaches up to 11 mm from its sketch's origin as it turns about its axis, and its height is 999990 mm: together past the 1000000 mm (a kilometre) a model may reach",
        "make the height smaller, or move the profile and its axis nearer the origin",
        &[],
    );
    // Turns that meet where no pitch or turns the gate takes would part them, so only the
    // profile is offered. A strip 10001 tall from 100 to 101 out, at 9949.98 in 100 turns
    // (994998 high): a pitch past 10001 in 100 turns rises past a kilometre. And a nanometre
    // in 1 turn against the disc's 2: fewer turns, so the pitch is past 2, are under
    // 0.0000005 of one, slivers.
    assert_refused(
        &[
            rectangle("s0000001", "xz", [100.0, -5000.5], 1.0, 10001.0),
            Helix::pitch_turns("9949.98", "100").text(),
        ],
        "extent.pitch",
        "helix x0000001's turns meet: its profile is 10001 mm tall along the axis, and its pitch is 9949.98 mm, so each turn overlaps the next",
        "make the profile shorter along the axis",
        &[],
    );
    // A part turn counts: 99.995 turns at a pitch past 10001 rise past a kilometre, though
    // 99 whole turns wouldn't.
    assert_refused(
        &[
            rectangle("s0000001", "xz", [100.0, -5000.5], 1.0, 10001.0),
            Helix::pitch_turns("9949.98", "99.995").text(),
        ],
        "extent.pitch",
        "helix x0000001's turns meet: its profile is 10001 mm tall along the axis, and its pitch is 9949.98 mm, so each turn overlaps the next",
        "make the profile shorter along the axis",
        &[],
    );
    // The offer counts the reach too: a strip 10000 tall 100000 out reaches 100125.9 from
    // the origin, so a pitch past 10000 in 90 turns, rising past 900000, is past a
    // kilometre with it, though its height alone isn't. In 89 turns it isn't, and the pitch
    // offered, 10000.001, builds: 890000.089 high, 990126.0 with the reach.
    let strip = || rectangle("s0000001", "xz", [100000.0, -5000.0], 1.0, 10000.0);
    assert_refused(
        &[strip(), Helix::pitch_turns("9000", "90").text()],
        "extent.pitch",
        "helix x0000001's turns meet: its profile is 10000 mm tall along the axis, and its pitch is 9000 mm, so each turn overlaps the next",
        "make the profile shorter along the axis",
        &[],
    );
    assert_refused(
        &[strip(), Helix::pitch_turns("9000", "89").text()],
        "extent.pitch",
        "helix x0000001's turns meet: its profile is 10000 mm tall along the axis, and its pitch is 9000 mm, so each turn overlaps the next",
        "make the pitch more than 10000 mm, or the profile shorter along the axis",
        &[],
    );
    let rebuild = engine();
    summary(
        &published(
            &rebuild,
            &[strip(), Helix::pitch_turns("10000.001", "89").text()],
        ),
        "x0000001",
    );
    // At the nanometre: a disc r 5000 at 104999.99999 reaches 109999.99999, and 89 turns
    // of the least pitch past its 10000, 10000.000001, rise 890000.000089, 1000000.000079
    // with the reach, so no pitch is offered, though 89 of 10000 and the tolerance alone
    // would fit.
    assert_refused(
        &[
            circles("s0000001", "xz", &[([104999.99999, 0.0], 5000.0)]),
            Helix::pitch_turns("9000", "89").text(),
        ],
        "extent.pitch",
        "helix x0000001's turns meet: its profile is 10000 mm tall along the axis, and its pitch is 9000 mm, so each turn overlaps the next",
        "make the profile shorter along the axis",
        &[],
    );
    // And height_turns' fewer turns, followed, build: 0.000021 in 0.00001 of a turn is a
    // pitch of 2.1 against the disc's 2.
    let rebuild = engine();
    summary(
        &published(
            &rebuild,
            &[
                disc_at([10.0, 0.0]),
                Helix::height_turns("0.000021", "0.00001").text(),
            ],
        ),
        "x0000001",
    );
    // At the boundary: 0.00002 against the disc's 2 is 0.00001 of a turn's pitch exactly,
    // the fewest turns the gate takes, and that pitch is 2, touching, so no fewer turns part
    // them. 0.000021 can: 0.000010499 of a turn is a pitch of 2.0002.
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::height_turns("0.00002", "1").text(),
        ],
        "extent.turns",
        "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is 0.00002 mm, so each turn overlaps the next",
        "make the profile shorter along the axis",
        &[],
    );
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::height_turns("0.000021", "1").text(),
        ],
        "extent.turns",
        "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is 0.000021 mm, so each turn overlaps the next",
        "make the turns fewer, so the pitch is more than 2 mm, or the profile shorter along the axis",
        &[],
    );
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::height_turns("0.000001", "1").text(),
        ],
        "extent.turns",
        "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is 0.000001 mm, so each turn overlaps the next",
        "make the profile shorter along the axis",
        &[],
    );
    // Turns that meet: 6 in 4 turns is a pitch of 1.5 against the disc's 2.
    assert_refused(
        &[disc_at([10.0, 0.0]), Helix::height_turns("6", "4").text()],
        "extent.turns",
        "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is 1.5 mm, so each turn overlaps the next",
        "make the turns fewer, so the pitch is more than 2 mm, or the profile shorter along the axis",
        &[],
    );
    assert_refused(
        &[disc_at([10.0, 0.0]), Helix::pitch_turns("1.5", "4").text()],
        "extent.pitch",
        "helix x0000001's turns meet: its profile is 2 mm tall along the axis, and its pitch is 1.5 mm, so each turn overlaps the next",
        "make the pitch more than 2 mm, or the profile shorter along the axis",
        &[],
    );
    // Short of whole by a billionth of a turn (section 7.8): its end face 2 · 9 ·
    // sin(π · 10^-9) = 5.7e-8 from its start, overlapping it in height (1.4999999985 of 2).
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::pitch_turns("1.5", "0.999999999").text(),
        ],
        "extent.turns",
        "helix x0000001's turns meet: its turns, 0.999999999, are all but 0.000000001 of one, at a pitch of 1.5 mm, so the last of its turn comes within 1e-7 mm of its start, and its profile is 2 mm tall along the axis, so its end overlaps its start",
        "make the turns fewer, or move the profile farther from the axis, so the last of its turn stays clear of its start",
        &[],
    );
    // The same of a height: its pitch 1.5 / 0.999999999, 1500000.0015 nm, as the kernel
    // takes it.
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::height_turns("1.5", "0.999999999").text(),
        ],
        "extent.turns",
        "helix x0000001's turns meet: its turns, 0.999999999, are all but 0.000000001 of one, at a pitch of 1.5000000015 mm, so the last of its turn comes within 1e-7 mm of its start, and its profile is 2 mm tall along the axis, so its end overlaps its start",
        "make the turns fewer, or move the profile farther from the axis, so the last of its turn stays clear of its start",
        &[],
    );
    // Section 7.8: a tenth of a turn short builds, and so does a billionth short at pitch
    // 3, above the disc's 2.
    for (pitch, turns) in [("1.5", "0.9"), ("3", "0.999999999")] {
        let rebuild = engine();
        summary(
            &published(
                &rebuild,
                &[
                    disc_at([10.0, 0.0]),
                    Helix::pitch_turns(pitch, turns).text(),
                ],
            ),
            "x0000001",
        );
    }
    // Steepness: the disc's radius is 10, so its pitch at most 1000 mm; 2000 in one turn is
    // twice that, and 2000 · 10^9 / 10^9 billionths, 2 turns, the fewest that keep it.
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::height_turns("2000", "1").text(),
        ],
        "extent.turns",
        "helix x0000001's pitch, 2000 mm, is more than 100 times its profile's radius, 10 mm (its box's centre's distance from the axis): OCCT's sweep of a helix that steep can fail or crash",
        "make the turns at least 2, or move the profile farther from the axis",
        &[],
    );
    assert_eq!(
        sent(&[
            disc_at([10.0, 0.0]),
            Helix::height_turns("2000", "2").text()
        ])
        .2,
        1000.0
    );
    // Reach: a kilometre of pitch in a turn and a part, past a kilometre with the disc's 11.
    assert_refused(
        &[
            disc_at([10.0, 0.0]),
            Helix::pitch_turns("999990", "1.00001").text(),
        ],
        "extent",
        "helix x0000001's profile reaches up to 11 mm from its sketch's origin as it turns about its axis, and its height is 999999.9999 mm: together past the 1000000 mm (a kilometre) a model may reach",
        "make the turns fewer, or the pitch smaller, or move the profile and its axis nearer the origin",
        &[],
    );
}

#[test]
fn turns_that_meet_offer_a_value_only_where_it_clears_the_tolerance_and_is_taken() {
    // A pitch or turns is offered only where it parts the turns past the profile's extent
    // and OCCT's 1e-7 both, the refusal's own margin, and the gate and the steepness check
    // take it: a pitch at most a kilometre and 100 times the profile's radius. The first
    // cases lie where the extent alone would offer one.
    let refused = |features: &[String], parameter: &str, suggestion: &str| {
        let rebuild = engine();
        let error = failure(&published(&rebuild, features), "x0000001");
        assert_eq!(error.parameter(), Some(parameter), "{error:?}");
        assert!(
            error.message().starts_with("helix x0000001's turns meet:"),
            "{error:?}"
        );
        assert_eq!(error.suggestion(), Some(suggestion), "{error:?}");
    };
    // `height_turns`: a strip 99999.99999995 tall, 1000.5 from the axis at its box's centre
    // (so a pitch up to 100050 is steep enough), at H 1 in a turn. Fewer turns part them
    // where their pitch, 1 / T, is past 100000.00000005, so T under 9.9999999999995e-6, a
    // sliver: none offered. Past the extent alone, T 0.00001 (a pitch of 100000) would be.
    refused(
        &[
            rectangle("s0000001", "xz", [1000.0, 0.0], 1.0, 99999.99999995),
            Helix::height_turns("1", "1").text(),
        ],
        "extent.turns",
        "make the profile shorter along the axis",
    );
    // `pitch_turns`: a strip 1.99999995 tall whose far corner is 999799.99995 out, at P 1
    // in 100 turns. The least pitch a document can say past 2.00000005 is 2.000001, whose
    // 100 turns rise 200.0001, and with the strip's reach, 999799.999952, pass a kilometre
    // by 0.000052: none offered. Past the extent alone, 2 would be, its 200 within it.
    refused(
        &[
            rectangle("s0000001", "xz", [999790.0, 0.0], 9.99995, 1.99999995),
            Helix::pitch_turns("1", "100").text(),
        ],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    // A nanometre's more reach room, and the pitch is offered: the far corner at
    // 999799.9998, reaching 999799.999802, and 200.0001 more is within a kilometre.
    refused(
        &[
            rectangle("s0000001", "xz", [999790.0, 0.0], 9.9998, 1.99999995),
            Helix::pitch_turns("1", "100").text(),
        ],
        "extent.pitch",
        // The extent to the nanometre, as the message gives it.
        "make the pitch more than 2 mm, or the profile shorter along the axis",
    );
    // A strip 1.5e-7 short of 100000 is 100000 to the nanometre, as the message gives it:
    // T 0.00001 makes a pitch of exactly 100000, not more, so none is offered either.
    refused(
        &[
            rectangle("s0000001", "xz", [1000.0, 0.0], 1.0, 99999.99999985),
            Helix::height_turns("1", "1").text(),
        ],
        "extent.turns",
        "make the profile shorter along the axis",
    );
    // And one 6e-7 short, 99999.999999 to the nanometre: T 0.00001, a pitch of 100000,
    // parts them, so fewer turns are offered.
    let shorter = || rectangle("s0000001", "xz", [1000.0, 0.0], 1.0, 99999.9999994);
    refused(
        &[shorter(), Helix::height_turns("1", "1").text()],
        "extent.turns",
        "make the turns fewer, so the pitch is more than 99999.999999 mm, or the profile shorter along the axis",
    );
    // The same 10 from the axis: a pitch past 99999.999999 is more than 100 times its
    // radius of 10.5, which the steepness check refuses, so no fewer turns are offered.
    refused(
        &[
            rectangle("s0000001", "xz", [10.0, 0.0], 1.0, 99999.9999994),
            Helix::height_turns("1", "1").text(),
        ],
        "extent.turns",
        "make the profile shorter along the axis",
    );
    // Where the tolerance alone decides: a strip 999.99000005 tall at H 1000 in 2 turns.
    // The most turns whose pitch is past 999.99000015 (the extent and 1e-7) are
    // 1.000009999, a sliver, so 1: a pitch of 1000. Past the extent alone, 1.00001 would
    // do, a pitch of 999.9900001, which still touches the next turn. 9.99996 from the axis
    // (the strip from 9.49996) the steepest pitch is 999.996, under 1000: none offered.
    // 10.00001 from it, the steepest is 1000.001, and fewer turns are offered.
    refused(
        &[
            rectangle("s0000001", "xz", [9.49996, 0.0], 1.0, 999.99000005),
            Helix::height_turns("1000", "2").text(),
        ],
        "extent.turns",
        "make the profile shorter along the axis",
    );
    refused(
        &[
            rectangle("s0000001", "xz", [9.50001, 0.0], 1.0, 999.99000005),
            Helix::height_turns("1000", "2").text(),
        ],
        "extent.turns",
        "make the turns fewer, so the pitch is more than 999.99 mm, or the profile shorter along the axis",
    );
    // A strip 1000002 tall, every point within a kilometre of the origin (its corner at
    // (10000, -500001), 10000.5 from the axis): any pitch past it is past the kilometre a
    // pitch may be. `pitch_height` at P 1 and H 100 is offered no pitch, and `height_turns`
    // at H 100 in a turn no fewer turns (its most below the extent, 0.000099999, make a
    // pitch of 1000010.0001).
    let tall = || rectangle("s0000001", "xz", [10000.0, -500001.0], 1.0, 1000002.0);
    refused(
        &[tall(), spring("1", "100")],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    refused(
        &[tall(), Helix::height_turns("100", "1").text()],
        "extent.turns",
        "make the profile shorter along the axis",
    );
    // `pitch_height`: a strip 300 tall, 10.5 from the axis (a pitch up to 1050 steep
    // enough), at P 0.001 and H 0.003. Its height stays, so a pitch past 300.0000001 makes
    // its 0.003 a part turn, at least 1e-5 of the pitch only where the pitch is at most 300:
    // no pitch the gate takes parts them, and none is offered.
    let strip = || rectangle("s0000001", "xz", [10.0, 0.0], 1.0, 300.0);
    refused(
        &[strip(), spring("0.001", "0.003")],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    // At H 0.003001 the least pitch past it, 300.000001, makes 0.003001 a part turn of
    // 1.00033e-5 of it, which the gate takes: the pitch is offered.
    refused(
        &[strip(), spring("0.001", "0.003001")],
        "extent.pitch",
        "make the pitch more than 300 mm, or the profile shorter along the axis",
    );
    // And followed, it builds.
    let rebuild = engine();
    summary(
        &published(&rebuild, &[strip(), spring("300.000001", "0.003001")]),
        "x0000001",
    );
    // The same strip 1.5 from the axis: a pitch past 300 is more than 100 times its radius,
    // so none is offered, by its height or by its turns.
    let near = || rectangle("s0000001", "xz", [1.0, 0.0], 1.0, 300.0);
    refused(
        &[near(), spring("0.001", "0.003001")],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    refused(
        &[near(), Helix::pitch_turns("10", "2").text()],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    // A strip 299.9999998 tall, 3 from the axis, so the steepest pitch is 300: the message
    // gives its extent as 300, and no pitch more than that is steep enough, though 300
    // itself is past the extent and the tolerance. None is offered, by its height or its
    // turns.
    let tight = || rectangle("s0000001", "xz", [2.5, 0.0], 1.0, 299.9999998);
    // At H 600 a pitch of 300 is two whole turns, which the gate takes, so only the window
    // withholds it.
    refused(
        &[tight(), spring("10", "600")],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    // At H 600.001 a pitch of 300 would leave a sliver besides: the largest the gate takes
    // up to 300 is 299.9985.
    refused(
        &[tight(), spring("10", "600.001")],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    refused(
        &[tight(), Helix::pitch_turns("10", "2").text()],
        "extent.pitch",
        "make the profile shorter along the axis",
    );
    // Where the largest pitch the gate takes is exactly the least past the extent: the strip
    // 3.000000015 from the axis (from 2.500000015), so the steepest pitch is
    // floor(100 · 3.000000015 · 10^6) = floor(300000001.5) = 300000001 nm. Its extent and
    // the tolerance, 299999999.90000004 nm, and the extent rounded, 300000000, make the
    // least 300000001.0; and at H 600 a pitch of 300000001 nm is a turn and 299999999 nm of
    // another, which the gate takes, so the largest is 300000001 as well. In f64 the two are
    // 300000001.0 and 300000001.0, bit for bit: the pitch is offered.
    let edge = || rectangle("s0000001", "xz", [2.500000015, 0.0], 1.0, 299.9999998);
    refused(
        &[edge(), spring("10", "600")],
        "extent.pitch",
        "make the pitch more than 300 mm, or the profile shorter along the axis",
    );
    // And followed, it builds: 300.000001 is within 100 times the radius, 300.0000015.
    let rebuild = engine();
    summary(
        &published(&rebuild, &[edge(), spring("300.000001", "600")]),
        "x0000001",
    );
    // A nanometre farther out than `tight`, the steepest pitch is 300.0001, and the pitch is
    // offered, by its turns and by its height (300.0001 makes 600 a turn and 0.9999997 of
    // another).
    let looser = || rectangle("s0000001", "xz", [2.500001, 0.0], 1.0, 299.9999998);
    refused(
        &[looser(), Helix::pitch_turns("10", "2").text()],
        "extent.pitch",
        "make the pitch more than 300 mm, or the profile shorter along the axis",
    );
    refused(
        &[looser(), spring("10", "600")],
        "extent.pitch",
        "make the pitch more than 300 mm, or the profile shorter along the axis",
    );
}

#[test]
fn a_helix_that_moves_nothing_or_a_sliver_of_a_last_turn_is_refused() {
    // Section 7.2's two checks the turn forms can reach: a disc r 0.0001 at 0.0005 from the
    // axis, its farthest point 0.0006 out, at a pitch of a nanometre. In 0.00001 of a turn
    // it travels √((2π · 0.0006 · 0.00001)² + (0.000001 · 0.00001)²) = 3.8e-8 mm.
    let tiny = || circles("s0000001", "xz", &[([0.0005, 0.0], 0.0001)]);
    let rebuild = engine();
    let model = published(
        &rebuild,
        &[tiny(), Helix::pitch_turns("0.000001", "0.00001").text()],
    );
    let error = failure(&model, "x0000001");
    assert_eq!(error.parameter(), Some("extent"), "{error:?}");
    assert!(
        error
            .message()
            .starts_with("helix x0000001 moves nothing: its farthest point travels 3.7"),
        "{error:?}"
    );
    assert_eq!(
        error.suggestion(),
        Some("make the turns more, or move the profile farther from the axis")
    );
    assert!(helices(rebuild.kernel()).is_empty());
    // A turn and that part: the whole helix moves 3.8e-3, its last part 3.8e-8.
    let rebuild = engine();
    let model = published(
        &rebuild,
        &[tiny(), Helix::pitch_turns("0.000001", "1.00001").text()],
    );
    let error = failure(&model, "x0000001");
    assert_eq!(error.parameter(), Some("extent"), "{error:?}");
    assert!(
        error.message().starts_with(
            "helix x0000001's last part turn, 0.00001 of a turn, moves its farthest point 3.7"
        ),
        "{error:?}"
    );
    assert_eq!(
        error.suggestion(),
        Some("make the turns whole, or their last part larger")
    );
    assert!(helices(rebuild.kernel()).is_empty());
    // At 0.002 out, 2π · 0.002 · 0.00001 = 1.26e-7: it moves, and builds.
    let rebuild = engine();
    summary(
        &published(
            &rebuild,
            &[
                circles("s0000001", "xz", &[([0.0019, 0.0], 0.0001)]),
                Helix::pitch_turns("0.000001", "0.00001").text(),
            ],
        ),
        "x0000001",
    );
}

#[test]
fn a_helix_whose_sweep_hangs_is_kept_for_the_session_until_check_with_fresh() {
    // Section 7.3, *A hang kept*: a helix's sweep that hangs is kept for the session, as a
    // pattern's copies step and a shell's are, rather than wait on the kernel's time limit
    // at every rebuild; `check` with `fresh` asks again.
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::HelixSweep { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let features = [disc_at([10.0, 0.0]), spring("5", "20")];
    for _ in 0..2 {
        let error = failure(&published(&engine, &features), "x0000001");
        assert_eq!(error.code(), ErrorCode::WorkerTimeout);
        assert_eq!(
            error.suggestion(),
            Some(
                "check with fresh (silico check --fresh) to ask the kernel again; if the helix hangs again, give it fewer turns or a smaller pitch"
            )
        );
    }
    // Asked once: the second rebuild took the hang kept.
    assert_eq!(helices(engine.kernel()).len(), 1);
    let fresh = match engine
        .start_fresh(super::pattern_docs::checked(&features))
        .wait_timeout(Duration::from_secs(60))
    {
        Ok(Ok(silico_core::recompute::RunOutcome::Published(model))) => model,
        _ => panic!("not published"),
    };
    assert_eq!(failure(&fresh, "x0000001").code(), ErrorCode::WorkerTimeout);
    assert_eq!(helices(engine.kernel()).len(), 2);
}

#[test]
fn a_helix_whose_sweep_fails_otherwise_isnt_kept_as_a_hang() {
    // A crash is asked again at the next rebuild: only a hang is kept for the session.
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::HelixSweep { .. })
            .then(|| silico_core::Error::new(ErrorCode::WorkerCrashed, "the kernel worker crashed"))
    });
    let features = [disc_at([10.0, 0.0]), spring("5", "20")];
    for _ in 0..2 {
        let error = failure(&published(&engine, &features), "x0000001");
        assert_eq!(error.code(), ErrorCode::WorkerCrashed);
    }
    assert_eq!(helices(engine.kernel()).len(), 2);
}
