//! Break-it on M3.6's steps iv and v on the real kernel (docs/design/m3.6-sketch-features.md,
//! S3 to S7, S12): pads, pockets, revolves, and grooves at the edges of what the gate admits
//! (a nanometre, a kilometre, a turn short of a whole one by the tolerance, a whole turn
//! started half a turn back), onto bases of several solids, into bases they empty, through bases too large to go
//! through, onto coincident faces, and the advice a refused name gives, followed. Each
//! expected value is worked by hand from the sketch and the extent. Sketches are solved as
//! stored, by the fake sketch solver.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::advice::{LEVEL, advice};
use super::sweeps;

use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::document::{Checked, read};
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::{Error, ErrorCode};
use sweeps::*;

fn engine() -> Recompute<KernelPool> {
    Recompute::new(
        KernelPool::start_workers(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")), 2)
            .unwrap(),
    )
    .with_sketches(FakeSketches::new())
}

fn publish(engine: &Recompute<KernelPool>, features: &[&str]) -> Arc<Model> {
    let document = Checked::new(read(document(features).as_bytes()).unwrap()).unwrap();
    match engine
        .start(document)
        .wait_timeout(Duration::from_secs(120))
    {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("{other:?}"),
        Err(_) => panic!("the recompute took more than two minutes"),
    }
}

fn volume(model: &Model, feature: &str) -> f64 {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => built.summary().unwrap().volume,
        other => panic!("{feature}: {other:?}"),
    }
}

fn failed(model: &Model, feature: &str) -> Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

#[track_caller]
fn assert_close(got: f64, want: f64, relative: f64, what: &str) {
    assert!(
        (got - want).abs() <= relative * want.abs().max(1.0),
        "{what}: {got} against {want}"
    );
}

/// That every element of `feature`'s solid has names no other element has, its first one
/// stable, and none a sketch's own.
#[track_caller]
fn assert_named_apart(model: &Model, feature: &str) {
    let map = model.element_map(&id(feature)).unwrap();
    let mut seen = BTreeSet::new();
    for (element, names) in map.iter() {
        let first = names.first().unwrap();
        assert!(!map.is_unstable(first), "{feature}: {first} is unstable");
        for name in names {
            let text = name.to_string();
            assert!(
                !text.starts_with("ssssssss."),
                "{feature}: {text} is a sketch's"
            );
            assert!(
                seen.insert(text.clone()),
                "{feature}: {text} names two elements, one {element:?}"
            );
        }
    }
}

/// The 10 mm cube from (−1, −1, −10): its top is the XY plane.
fn cube_below() -> String {
    box_at("bbbbbbbb", [-1.0, -1.0, -10.0], 10.0, 10.0, 10.0)
}

/// The rectangle 4 by 2 from the origin on XY.
fn rect() -> String {
    rectangle("ssssssss", "xy", [0.0, 0.0], 4.0, 2.0)
}

fn fillet(base: &str, edge: &str) -> String {
    format!(
        r#"{{"id": "ffffffff", "type": "fillet", "v": 1, "name": "F", "base": "{base}", "edges": ["{edge}"], "radius": 0.2}}"#
    )
}

#[test]
fn a_pad_onto_one_of_a_bases_two_separate_solids_isnt_said_to_miss_its_base() {
    // M2's fuse of two boxes apart was two solids, and accepted; a pad from the first box's
    // top, which reaches it, was refused as "pad pppppppp doesn't reach its base f0000001".
    // Found by break-it, fixed by Fable's decision (design S5): D2 holds at M2's booleans
    // too, so the fuse is refused naming itself, and the pad is blocked on it.
    let engine = engine();
    let model = publish(
        &engine,
        &[
            &cube_below(),
            &box_at("b0000002", [100.0, 0.0, -10.0], 10.0, 10.0, 10.0),
            r#"{"id": "f0000001", "type": "fuse", "v": 1, "name": "Two", "base": "bbbbbbbb", "tool": "b0000002"}"#,
            &rect(),
            &pad("pppppppp", Some("f0000001"), "ssssssss", TEN),
        ],
    );
    let error = failed(&model, "f0000001");
    assert_eq!(error.code(), silico_core::ErrorCode::KernelFailed);
    assert_eq!(
        error.message(),
        "fuse f0000001 makes 2 solids of its base bbbbbbbb and tool b0000002, not one"
    );
    assert_eq!(
        model.outcome(&id("pppppppp")),
        Some(&FeatureOutcome::Blocked { on: id("f0000001") })
    );
}

#[test]
fn a_pocket_that_removes_its_whole_base_fails_naming_itself() {
    // A through-all pocket whose profile, 20 by 20, covers the whole 10 mm cube's top:
    // nothing is left. Refused, `kernel_failed`, naming the pocket, saying it leaves
    // nothing; and the engine goes on to build the same document mended.
    let engine = engine();
    let all = r#"{"type": "through_all", "reversed": false}"#;
    let wide = rectangle("ssssssss", "xy", [-5.0, -5.0], 20.0, 20.0);
    let model = publish(
        &engine,
        &[
            &cube_below(),
            &wide,
            &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", all),
        ],
    );
    let error = failed(&model, "qqqqqqqq");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.feature(), Some("qqqqqqqq"));
    assert!(error.suggestion().is_some(), "{error:?}");
    let model = publish(
        &engine,
        &[
            &cube_below(),
            &rect(),
            &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", all),
        ],
    );
    // 1000 less the rectangle's 8 through the cube's 10.
    assert_close(
        volume(&model, "qqqqqqqq"),
        1000.0 - 80.0,
        1e-9,
        "the pocket",
    );
}

#[test]
fn the_advice_for_a_sketchs_edge_named_whole_resolves_on_a_symmetric_pocket() {
    // S12: a fillet naming `ssssssss.sketch.Edge.na000003` whole is refused. A symmetric
    // pocket 4 deep starts 2 above the cube's top, outside it, so its start edges are cut
    // away with the rest of the prism outside the cube: the rim at z = 0 is a section edge,
    // and `qqqqqqqq.pocket.Edge(M ssssssss.sketch.Edge.na000003)` names nothing.
    // Found by break-it, fixed: the gate advised that `M` name whatever the extent; it now
    // offers it only where the sweep starts at the sketch's plane (one side, through all),
    // and here only the form the pocket's own edges take, naming no edge that may not be.
    let symmetric = r#"{"type": "symmetric", "length": 4}"#;
    let features = |edge: &str| {
        vec![
            cube_below(),
            rect(),
            pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", symmetric),
            fillet("qqqqqqqq", edge),
        ]
    };
    let whole = features("ssssssss.sketch.Edge.na000003");
    let refs: Vec<&str> = whole.iter().map(String::as_str).collect();
    let invalid = checked(&refs).unwrap_err();
    let message = invalid.errors()[0].message().to_owned();
    assert!(!message.contains("Edge(M "), "{message}");
    assert!(message.contains("qqqqqqqq.pocket.Edge(...)"), "{message}");
    // The name it would have offered does name nothing: a broken reference, never another
    // edge.
    let engine = engine();
    let followed = features("qqqqqqqq.pocket.Edge(M ssssssss.sketch.Edge.na000003)");
    let refs: Vec<&str> = followed.iter().map(String::as_str).collect();
    let model = publish(&engine, &refs);
    assert!(
        matches!(
            model.outcome(&id("ffffffff")),
            Some(FeatureOutcome::Broken { .. })
        ),
        "{:?}",
        model.outcome(&id("ffffffff"))
    );
    // One side, the sweep starts at the sketch's plane, the cube's top: the rim is the
    // start edge, the `M` name is offered, and it resolves.
    let one_sided = |edge: &str| {
        vec![
            cube_below(),
            rect(),
            pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", &one_side("3")),
            fillet("qqqqqqqq", edge),
        ]
    };
    let whole = one_sided("ssssssss.sketch.Edge.na000003");
    let refs: Vec<&str> = whole.iter().map(String::as_str).collect();
    let message = checked(&refs).unwrap_err().errors()[0].message().to_owned();
    let advice = "qqqqqqqq.pocket.Edge(M ssssssss.sketch.Edge.na000003)";
    assert!(message.contains(advice), "{message}");
    let followed = one_sided(advice);
    let refs: Vec<&str> = followed.iter().map(String::as_str).collect();
    let model = publish(&engine, &refs);
    assert!(
        matches!(
            model.outcome(&id("ffffffff")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("ffffffff"))
    );
}

#[test]
fn a_revolve_short_of_a_turn_by_the_tolerance_is_refused_and_a_nanodegree_more_is_valid() {
    // The rectangle x 2..4, y 0..2 on XY about the y axis: a whole turn is π(4² − 2²)·2 =
    // 24π. 360° less k nanodegrees leaves a slit of r · k · 1e-9 · π/180 mm at a point r
    // from the axis, narrowest at the near side, 2: within 1e-7 mm for
    // k <= 1e-7 · 180 / (2π · 1e-9) = 9000/π = 2864.79. A nanodegree short (3.5e-11 mm,
    // which OCCT builds as an open ring whose ends are one place), 1433 short (past the
    // band at the far side, 4: 1432.39) and 2864 short are refused before the kernel is
    // asked; 2865 short is a partial turn, valid, its volume 24π(360 − 2.865e-6)/360 to
    // 1e-9, and every element named apart.
    let ring = rectangle("ssssssss", "xy", [2.0, 0.0], 2.0, 2.0);
    let turn = |degrees: &str| {
        turned(
            "rrrrrrrr",
            "revolve",
            None,
            "ssssssss",
            "y_axis",
            &angle(degrees),
        )
    };
    let engine = engine();
    for degrees in ["359.999999999", "359.999998567", "359.999997136"] {
        let model = publish(&engine, &[&ring, &turn(degrees)]);
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{degrees}");
        assert_eq!(error.parameter(), Some("extent.angle"), "{degrees}");
        assert!(
            error
                .message()
                .ends_with("at its profile's point 2 mm from the axis: within 1e-7 mm, its ends would be one place"),
            "{degrees}: {error}"
        );
    }
    let model = publish(&engine, &[&ring, &turn("359.999997135")]);
    let want = 24.0 * PI * (360.0 - 2.865e-6) / 360.0;
    assert_close(volume(&model, "rrrrrrrr"), want, 1e-9, "the near turn");
    assert_named_apart(&model, "rrrrrrrr");
}

#[test]
fn a_torus_short_of_a_turn_is_measured_at_its_circles_nearest_point() {
    // A circle of radius 2.5 about (2, 7.5) on XY, about the x axis: nearest the axis at
    // its point (2, 5), 7.5 − 2.5 = 5 away, no curve end. Its band is 3600/π = 1145.92
    // nanodegrees short: 1145 short is refused before the kernel is asked; 1146 short
    // builds the open torus, its volume by Pappus the circle's area π · 2.5² times its
    // centre's path, 7.5 · θ, θ = (360 − 1.146e-6)° in radians, to 1e-9.
    let torus = circles("ssssssss", "xy", &[([2.0, 7.5], 2.5)]);
    let turn = |degrees: &str| {
        turned(
            "rrrrrrrr",
            "revolve",
            None,
            "ssssssss",
            "x_axis",
            &angle(degrees),
        )
    };
    let engine = engine();
    let model = publish(&engine, &[&torus, &turn("359.999998855")]);
    let error = failed(&model, "rrrrrrrr");
    assert_eq!(error.parameter(), Some("extent.angle"), "{error}");
    assert!(
        error.message().ends_with(
            "at its profile's point 5 mm from the axis: within 1e-7 mm, its ends would be one place"
        ),
        "{error}"
    );
    let model = publish(&engine, &[&torus, &turn("359.999998854")]);
    let theta = (360.0 - 1.146e-6) * PI / 180.0;
    let want = PI * 2.5 * 2.5 * 7.5 * theta;
    assert_close(volume(&model, "rrrrrrrr"), want, 1e-9, "the open torus");
}

#[test]
fn a_symmetric_whole_turn_is_the_whole_turn_named_as_one_side_names_it() {
    // A symmetric 360° starts half a turn back (−π) and sweeps 2π: the same ring as one
    // side's, 24π, a whole turn by `SweepKind::of_turn`. Its names are the same set as the
    // one-sided turn's: a whole turn has no ends, so where it starts is no name's business.
    let ring = rectangle("ssssssss", "xy", [2.0, 0.0], 2.0, 2.0);
    let names = |extent: &str| {
        let engine = engine();
        let model = publish(
            &engine,
            &[
                &ring,
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", extent),
            ],
        );
        assert_close(volume(&model, "rrrrrrrr"), 24.0 * PI, 1e-9, extent);
        assert_named_apart(&model, "rrrrrrrr");
        let map = model.element_map(&id("rrrrrrrr")).unwrap();
        map.iter()
            .map(|(_, names)| names[0].to_string())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(names(r#"{"type": "symmetric", "angle": 360}"#), names(TURN));
}

#[test]
fn a_pad_thinner_than_the_fuzzy_value_onto_a_cube_is_refused_and_a_thicker_one_built() {
    // Pads onto the cube's top, the 4 × 2 rectangle. Their fuse runs with FreeCAD 1.1.3's
    // fuzzy value, 1e-6 of the diagonal of the box round both, about √300 mm: 1.73e-5. A pad
    // of 1e-6 (the shortest the gate admits) or 1e-5, under it, can't be built, and is
    // refused as the kernel's failure, naming the pad, as FreeCAD 1.1.3's Pad of each goes
    // Invalid. A pad of 2e-5, above it, adds its 8 × 2e-5 = 1.6e-4 mm³, as FreeCAD 1.1.3's
    // Pad does: 1000.00016 to the measure's precision.
    for (length, built) in [("0.000001", false), ("0.00001", false), ("0.00002", true)] {
        let engine = engine();
        let model = publish(
            &engine,
            &[
                &cube_below(),
                &rect(),
                &pad("pppppppp", Some("bbbbbbbb"), "ssssssss", &one_side(length)),
            ],
        );
        if built {
            assert_close(volume(&model, "pppppppp"), 1000.00016, 1e-9, length);
            assert_named_apart(&model, "pppppppp");
        } else {
            let e = failed(&model, "pppppppp");
            assert_eq!(e.code(), ErrorCode::KernelFailed, "{length}: {e:?}");
            assert_eq!(e.feature(), Some("pppppppp"), "{e:?}");
            // Its two faces are nearly level with each other: "set them further apart".
            assert_eq!(
                e.message(),
                "pad pppppppp couldn't be built with its base bbbbbbbb"
            );
            assert_eq!(
                e.suggestion(),
                Some(&*format!("two nearly level faces can {LEVEL}")),
                "{length}"
            );
            assert!(e.cause().is_some(), "OCCT's words: {e:?}");
        }
    }
}

#[test]
fn a_kilometre_pad_and_a_kilometre_of_two_sides_are_the_prism_they_say() {
    // The longest the gate admits: one side 1 km, and two sides of 600 m and 400 m (their
    // sum the kilometre): the rectangle's 8 mm² times 1e6 mm.
    for extent in [
        one_side("1000000"),
        r#"{"type": "two_sides", "length": 600000, "length2": 400000}"#.to_owned(),
    ] {
        let engine = engine();
        let model = publish(
            &engine,
            &[&rect(), &pad("pppppppp", None, "ssssssss", &extent)],
        );
        assert_close(volume(&model, "pppppppp"), 8e6, 1e-9, &extent);
    }
}

#[test]
fn a_through_all_pocket_of_a_base_too_large_to_go_through_says_so_naming_the_pocket() {
    // Design S3: through all is 2.02 × the diagonal of the box around the base and the
    // profile, refused past a kilometre. A cube 300 m on a side has a diagonal of 519.6 m,
    // so the prism would be 1.05 km: refused, naming the pocket, with advice.
    let all = r#"{"type": "through_all", "reversed": false}"#;
    let engine = engine();
    let model = publish(
        &engine,
        &[
            &box_at(
                "bbbbbbbb",
                [-1.0, -1.0, -300000.0],
                300000.0,
                300000.0,
                300000.0,
            ),
            &rect(),
            &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", all),
        ],
    );
    let error = failed(&model, "qqqqqqqq");
    assert_eq!(error.feature(), Some("qqqqqqqq"), "{error:?}");
    assert!(error.suggestion().is_some(), "{error:?}");
}

#[test]
fn a_hole_through_a_large_block_is_built_or_refused_in_words_that_are_true() {
    // A 4 by 2 hole through all of a cube 200 m on a side (the prism 700 m, inside the
    // kilometre) removes 8 × 200000 = 1.6e6 mm³: a litre and a half, real material. S7
    // refuses a change of at most 1e-9 × the base's volume (8e15 → 8e6 mm³), so this
    // hole is refused by design (S11 accepts "a pad under 1e-9 of its base", loudly, "the
    // message saying why"). Whatever the rule, the refusal's words must be true: the
    // result's volume isn't the base's (it's 1.6e6 less), and the advice (reverse it, move
    // it, or thicken a thin wall) fits none of it.
    let all = r#"{"type": "through_all", "reversed": false}"#;
    let side = 200000.0f64;
    let engine = engine();
    let model = publish(
        &engine,
        &[
            &box_at("bbbbbbbb", [-1.0, -1.0, -side], side, side, side),
            &rect(),
            &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", all),
        ],
    );
    match model.outcome(&id("qqqqqqqq")) {
        Some(FeatureOutcome::Built { built, .. }) => assert_close(
            built.summary().unwrap().volume,
            side * side * side - 8.0 * side,
            1e-9,
            "the 200 m cube pocketed",
        ),
        Some(FeatureOutcome::Failed(error)) => {
            // Found by break-it, fixed: "pocket qqqqqqqq removes nothing from its base
            // bbbbbbbb: the result's volume is the base's, 7.999999998400001e15 mm³", 1.6e6
            // under the base's, and advice (reverse, move, thicken) that can't help. Now it
            // says the change and the limit it's under, and to make the feature larger or
            // the part smaller.
            assert!(
                !error
                    .message()
                    .contains("the result's volume is the base's"),
                "{} ({:?})",
                error.message(),
                error.suggestion()
            );
            assert!(
                error.message().contains("is no more than the"),
                "{}",
                error.message()
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_revolve_onto_a_pad_of_its_own_sketch_meeting_it_face_to_face_names_every_element_apart() {
    // S2: the pad (z 0..10) and a quarter turn of the same rectangle about its own left
    // side, na000004 (from (0, 2) down to (0, 0): about −y, right-handed, x goes to +z,
    // into the pad, which adds nothing and is refused, S7). Reversed, about +y, x goes to
    // −z: the turn starts in the pad's bottom face and sweeps below it, meeting the pad
    // face to face. The fuse is the pad's 80 and the quarter cylinder's π·4²·2/4 = 8π,
    // and every element is named apart, though both inputs bite the face they share.
    let engine = engine();
    let features = |reversed: bool| {
        vec![
            rect(),
            pad("pppppppp", None, "ssssssss", TEN),
            turned(
                "rrrrrrrr",
                "revolve",
                Some("pppppppp"),
                "ssssssss",
                "na000004",
                &format!(r#"{{"type": "one_side", "angle": 90, "reversed": {reversed}}}"#),
            ),
        ]
    };
    let into = features(false);
    let model = publish(
        &engine,
        &into.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    let error = failed(&model, "rrrrrrrr");
    assert!(
        error.message().starts_with(
            "revolve rrrrrrrr adds nothing to its base pppppppp that its volume can tell: "
        ),
        "{}",
        error.message()
    );
    let below = features(true);
    let model = publish(
        &engine,
        &below.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert_close(
        volume(&model, "rrrrrrrr"),
        80.0 + 8.0 * PI,
        1e-9,
        "pad and turn",
    );
    assert_named_apart(&model, "rrrrrrrr");
}

#[test]
fn a_revolve_whose_side_is_a_nanometre_from_its_axis_builds_or_fails_naming_itself() {
    // S6: a side exactly 1e-7 from the axis makes OCCT fail, but a document holds whole
    // nanometres, so the nearest a stored point comes is 1 nm (1e-6), ten times the
    // tolerance. The rectangle x 1e-6..4, y 0..2 about the y axis: built, never a panic,
    // and a refusal names the revolve with advice. The engine then builds the same profile
    // moved off the axis.
    let engine = engine();
    let near = polygon(
        "ssssssss",
        "xy",
        &[[1e-6, 0.0], [4.0, 0.0], [4.0, 2.0], [1e-6, 2.0]],
    );
    let model = publish(
        &engine,
        &[
            &near,
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    match model.outcome(&id("rrrrrrrr")) {
        Some(FeatureOutcome::Built { built, .. }) => {
            // π(4² − 1e-12)·2.
            assert_close(built.summary().unwrap().volume, 32.0 * PI, 1e-9, "built");
        }
        Some(FeatureOutcome::Failed(error)) => {
            assert_eq!(error.feature(), Some("rrrrrrrr"), "{error:?}");
            assert!(error.suggestion().is_some(), "{error:?}");
        }
        other => panic!("{other:?}"),
    }
    let off = rectangle("ssssssss", "xy", [1.0, 0.0], 3.0, 2.0);
    let model = publish(
        &engine,
        &[
            &off,
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    assert_close(volume(&model, "rrrrrrrr"), 30.0 * PI, 1e-9, "the ring");
}

#[test]
fn a_profile_line_occt_would_build_as_a_cylinder_is_refused_and_one_past_the_rule_is_its_cone() {
    // docs/ports/sketch-features.md, *A line nearly along the axis*: OCCT takes a turned line
    // whose length is within 1e-7 of its length along the axis for a cylinder through one
    // end, valid and wrong (the frustum below at 5.0009, 392.72265 mm³ built, as FreeCAD
    // 1.1.3 builds it, for 392.769772 by hand). The frustum (0, 0), (5, 0), (r, 5), (0, 5)
    // about the y axis, π·5·(25 + 5r + r²)/3: at r = 5.0009 (8.1e-8 apart) and 5.001
    // (9.99999994e-8) refused, as a revolve and as a groove of a cylinder r 10 by 10 (1000π);
    // at 5.0011 (1.21e-7) built, to 1e-9 of its hand volume, and the groove 1000π less it.
    let frustum = |r: f64| {
        polygon(
            "ssssssss",
            "xy",
            &[[0.0, 0.0], [5.0, 0.0], [r, 5.0], [0.0, 5.0]],
        )
    };
    let by_hand = |r: f64| PI * 5.0 * (25.0 + 5.0 * r + r * r) / 3.0;
    let cylinder = rectangle("bbbbbbbb", "xy", [0.0, 0.0], 10.0, 10.0);
    let base = turned("cccccccc", "revolve", None, "bbbbbbbb", "y_axis", TURN);
    let engine = engine();
    for r in [5.0009, 5.001] {
        let model = publish(
            &engine,
            &[
                &frustum(r),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
            ],
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{r}");
        assert_eq!(error.parameter(), Some("axis"), "{r}");
        assert_eq!(error.elements(), ["na000002"], "{r}");
        let model = publish(
            &engine,
            &[
                &cylinder,
                &base,
                &frustum(r),
                &turned(
                    "rrrrrrrr",
                    "groove",
                    Some("cccccccc"),
                    "ssssssss",
                    "y_axis",
                    TURN,
                ),
            ],
        );
        assert_close(
            volume(&model, "cccccccc"),
            1000.0 * PI,
            1e-9,
            "the cylinder",
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.parameter(), Some("axis"), "groove {r}");
        assert_eq!(error.elements(), ["na000002"], "groove {r}");
    }
    let model = publish(
        &engine,
        &[
            &frustum(5.0011),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    assert_close(
        volume(&model, "rrrrrrrr"),
        by_hand(5.0011),
        1e-9,
        "the frustum",
    );
    let model = publish(
        &engine,
        &[
            &cylinder,
            &base,
            &frustum(5.0011),
            &turned(
                "rrrrrrrr",
                "groove",
                Some("cccccccc"),
                "ssssssss",
                "y_axis",
                TURN,
            ),
        ],
    );
    assert_close(
        volume(&model, "rrrrrrrr"),
        1000.0 * PI - by_hand(5.0011),
        1e-9,
        "the grooved cylinder",
    );
    // A needle 0.001 across and 10 long (5e-8 apart), drawn from its foot and from its head,
    // refused either way; 0.0015 across (1.125e-7) built, π·0.0015²·10/3.
    for corners in [
        [[0.0, 0.0], [0.001, 0.0], [0.0, 10.0]],
        [[0.0, 0.0], [0.0, 10.0], [0.001, 10.0]],
    ] {
        let model = publish(
            &engine,
            &[
                &polygon("ssssssss", "xy", &corners),
                &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
            ],
        );
        let error = failed(&model, "rrrrrrrr");
        assert_eq!(error.parameter(), Some("axis"), "{corners:?}");
    }
    let model = publish(
        &engine,
        &[
            &polygon("ssssssss", "xy", &[[0.0, 0.0], [0.0015, 0.0], [0.0, 10.0]]),
            &turned("rrrrrrrr", "revolve", None, "ssssssss", "y_axis", TURN),
        ],
    );
    // Relative to the needle's own volume, with no floor (this file's assert_close has one
    // of 1, which would pass anything this small).
    super::close::assert_close(
        "the needle",
        volume(&model, "rrrrrrrr"),
        PI * 0.0015 * 0.0015 * 10.0 / 3.0,
        1e-9,
    );
}

#[test]
fn a_revolve_by_one_nanodegree_from_the_axis_is_a_valid_wedge_or_refused() {
    // The smallest angle the gate admits, 1e-9° (1.745e-11 rad, above OCCT's angular
    // precision of 1e-12), on a rectangle from the axis out to 10 m, 1 mm tall: its far
    // side moves 1.745e-7 mm, past S6's 1e-7, so recompute sends it. A wedge of volume
    // θ·h·R²/2 = 1.745e-11 × 1 × 1e8 / 2 = 8.73e-4 mm³, or a refusal naming the revolve;
    // never a solid OCCT calls valid with another volume.
    let wide = rectangle("ssssssss", "xy", [0.0, 0.0], 10000.0, 1.0);
    let engine = engine();
    let model = publish(
        &engine,
        &[
            &wide,
            &turned(
                "rrrrrrrr",
                "revolve",
                None,
                "ssssssss",
                "y_axis",
                &angle("0.000000001"),
            ),
        ],
    );
    let theta = 1e-9 * PI / 180.0;
    match model.outcome(&id("rrrrrrrr")) {
        Some(FeatureOutcome::Built { built, .. }) => assert_close(
            built.summary().unwrap().volume,
            theta * 1e8 / 2.0,
            1e-6,
            "the wedge",
        ),
        Some(FeatureOutcome::Failed(error)) => {
            assert_eq!(error.feature(), Some("rrrrrrrr"), "{error:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_pocket_of_three_hundred_and_forty_one_holes_is_cut_in_reasonable_time() {
    // The profile's bound: at most 341 loops (design S9's break-it note). 341 circles of
    // radius 0.3 on a 1 mm grid (19 by 18, less one), pocketed through a 20 by 20 by 2
    // plate from its top: 800 − 341 × π × 0.09 × 2 mm³, within two minutes.
    let mut points = Vec::new();
    let mut curves = Vec::new();
    for k in 0..341 {
        let (i, j) = (k % 19, k / 19);
        let (x, y) = (1.0 + i as f64, 1.0 + j as f64);
        points.push(format!(
            r#"{{"id": "pc{k:06}", "x": {x}, "y": {y}, "construction": false}}"#
        ));
        curves.push(format!(
            r#"{{"id": "ca{k:06}", "center": "pc{k:06}", "radius": 0.3, "construction": false}}"#
        ));
    }
    let sketch = format!(
        r#"{{"id": "ssssssss", "type": "sketch", "v": 1, "name": "Holes", "plane": "xy", "points": [{}], "lines": [], "circles": [{}], "arcs": [], "constraints": []}}"#,
        points.join(", "),
        curves.join(", ")
    );
    let plate = box_at("bbbbbbbb", [0.0, 0.0, -2.0], 20.0, 20.0, 2.0);
    let all = r#"{"type": "through_all", "reversed": false}"#;
    let engine = engine();
    // Its wall time over how much slower than a quiet machine this one ran it (`Share`),
    // which load doesn't move.
    let share = crate::share::Share::start();
    let started = std::time::Instant::now();
    let model = publish(
        &engine,
        &[
            &plate,
            &sketch,
            &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", all),
        ],
    );
    let took = started.elapsed().div_f64(share.finish().slowdown);
    assert_close(
        volume(&model, "qqqqqqqq"),
        800.0 - 341.0 * PI * 0.09 * 2.0,
        1e-9,
        "the perforated plate",
    );
    assert!(took < Duration::from_secs(120), "{took:?}");
    assert_named_apart(&model, "qqqqqqqq");
}

#[test]
fn the_gates_advice_for_a_sketchs_edge_named_whole_resolves_on_a_through_pocket_and_a_revolve() {
    // Council round 1: the advice round trip for the other extents that start at the
    // sketch's plane. Each fillet names the sketch's curve whole, is refused advising the
    // `M` name, and, that name followed, builds. A through-all pocket of the rectangle from
    // the cube's top; a quarter turn, reversed (away from the cube, toward −y), of the
    // rectangle x 2..4, z −4..−2 on XZ, in the cube's front face (y = 0), about the sketch's
    // y axis: its start edges are the rims where it meets that face.
    let all = r#"{"type": "through_all", "reversed": false}"#;
    let front = box_at("bbbbbbbb", [-1.0, 0.0, -10.0], 10.0, 10.0, 10.0);
    let quarter = r#"{"type": "one_side", "angle": 90, "reversed": true}"#;
    let cases: [(Vec<String>, &str, &str); 2] = [
        (
            vec![
                cube_below(),
                rect(),
                pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", all),
            ],
            "qqqqqqqq",
            "pocket",
        ),
        (
            vec![
                front,
                rectangle("ssssssss", "xz", [2.0, -4.0], 2.0, 2.0),
                turned(
                    "qqqqqqqq",
                    "revolve",
                    Some("bbbbbbbb"),
                    "ssssssss",
                    "y_axis",
                    quarter,
                ),
            ],
            "qqqqqqqq",
            "revolve",
        ),
    ];
    let engine = engine();
    for (features, feature, word) in cases {
        let with = |edge: &str| {
            let mut all = features.clone();
            all.push(fillet(feature, edge));
            all
        };
        let whole = with("ssssssss.sketch.Edge.na000003");
        let refs: Vec<&str> = whole.iter().map(String::as_str).collect();
        let message = checked(&refs).unwrap_err().errors()[0].message().to_owned();
        let advice = format!("{feature}.{word}.Edge(M ssssssss.sketch.Edge.na000003)");
        assert!(message.contains(&advice), "{word}: {message}");
        let followed = with(&advice);
        let refs: Vec<&str> = followed.iter().map(String::as_str).collect();
        let model = publish(&engine, &refs);
        assert!(
            matches!(
                model.outcome(&id("ffffffff")),
                Some(FeatureOutcome::Built { .. })
            ),
            "{word}: {:?}",
            model.outcome(&id("ffffffff"))
        );
    }
}

/// An M2 boolean `id` of `kind` (`fuse`, `cut`, `common`) on `base` and `tool`.
fn m2(id: &str, kind: &str, base: &str, tool: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "{kind}", "v": 1, "name": "B", "base": "{base}", "tool": "{tool}"}}"#
    )
}

#[test]
fn an_m2_boolean_that_changes_nothing_is_refused_naming_it_and_one_that_does_is_built() {
    // S7's rule, for M2's fuse, cut, and common too (SolidWorks refuses a feature that
    // changes nothing): each refused as kernel_failed, naming the feature, in S7's words,
    // with its own advice, word for word.
    let cut_advice = advice(
        "if its tool misses its base, move it so they overlap, or remove or suppress the cut",
    );
    let fuse_advice = advice(
        "if its tool lies inside its base, move it so it reaches out of it, or remove or suppress the fuse",
    );
    let common_advice = advice(
        "if its tool holds all of its base, the common is its base: move or shrink the tool, or remove or suppress the common",
    );
    let engine = engine();
    let refused = |features: &[&str], said: &str, tried: &str| {
        let model = publish(&engine, features);
        let e = failed(&model, "kkkkkkkk");
        assert_eq!(e.code(), ErrorCode::KernelFailed, "{e:?}");
        assert_eq!(e.feature(), Some("kkkkkkkk"), "{e:?}");
        assert!(e.message().starts_with(said), "{e:?}");
        assert_eq!(e.suggestion(), Some(tried), "{e:?}");
    };
    let unchanged = ": the result's volume is the base's";
    // A 1e-5 cube centred on a 1e5 cube's corner: under the fuzzy value (0.173 mm), OCCT
    // takes it for nothing, and the cut is the big cube (FreeCAD 1.1.3's Part::Cut too).
    refused(
        &[
            &box_at("bbbbbbbb", [0.0; 3], 1e5, 1e5, 1e5),
            &box_at("tttttttt", [-5e-6; 3], 1e-5, 1e-5, 1e-5),
            &m2("kkkkkkkk", "cut", "bbbbbbbb", "tttttttt"),
        ],
        &format!("cut kkkkkkkk leaves its base bbbbbbbb no smaller{unchanged}"),
        &cut_advice,
    );
    // A cut whose tool misses its base.
    refused(
        &[
            &box_at("bbbbbbbb", [0.0; 3], 10.0, 10.0, 10.0),
            &box_at("tttttttt", [20.0, 0.0, 0.0], 5.0, 5.0, 5.0),
            &m2("kkkkkkkk", "cut", "bbbbbbbb", "tttttttt"),
        ],
        &format!("cut kkkkkkkk leaves its base bbbbbbbb no smaller{unchanged}"),
        &cut_advice,
    );
    // A fuse whose tool lies inside its base.
    refused(
        &[
            &box_at("bbbbbbbb", [0.0; 3], 10.0, 10.0, 10.0),
            &box_at("tttttttt", [2.0, 2.0, 2.0], 5.0, 5.0, 5.0),
            &m2("kkkkkkkk", "fuse", "bbbbbbbb", "tttttttt"),
        ],
        &format!("fuse kkkkkkkk leaves its base bbbbbbbb no larger{unchanged}"),
        &fuse_advice,
    );
    // A common whose tool holds all of its base.
    refused(
        &[
            &box_at("bbbbbbbb", [2.0, 2.0, 2.0], 5.0, 5.0, 5.0),
            &box_at("tttttttt", [0.0; 3], 10.0, 10.0, 10.0),
            &m2("kkkkkkkk", "common", "bbbbbbbb", "tttttttt"),
        ],
        &format!("common kkkkkkkk leaves its base bbbbbbbb no smaller{unchanged}"),
        &common_advice,
    );
    // A real cut, fuse, and common still build: 1000 less, plus, and in common with the
    // 5 mm cube half out of it, 62.5 mm³ (5 × 5 × 2.5).
    for (kind, want) in [
        ("cut", 1000.0 - 62.5),
        ("fuse", 1000.0 + 62.5),
        ("common", 62.5),
    ] {
        let model = publish(
            &engine,
            &[
                &box_at("bbbbbbbb", [0.0; 3], 10.0, 10.0, 10.0),
                &box_at("tttttttt", [7.5, 2.0, 2.0], 5.0, 5.0, 5.0),
                &m2("kkkkkkkk", kind, "bbbbbbbb", "tttttttt"),
            ],
        );
        assert_close(volume(&model, "kkkkkkkk"), want, 1e-9, kind);
    }
}

#[test]
fn an_m2_cut_on_a_metre_cube_is_refused_under_its_limit_and_built_over_it() {
    // S7's limit, 1e-9 of the base's volume, for M2 booleans (Fable's decision, 2026-11-04):
    // on a 1000 mm cube, 1e9 mm³, 1 mm³ by hand. A cube in its corner, 0.9 mm: 0.729 mm³
    // removed, no more than the limit: refused, the message naming the change and the
    // limit, with the boolean's advice. A 1.1 mm cube: 1.331 mm³, over it: built, valid,
    // 1e9 − 1.331 = 999999998.669 mm³; the cube's 6 faces and the notch's 3, 9; the cube's
    // 12 edges (the three at the corner shortened), 2 more on each notched face, and the 3
    // where the notch's faces meet, 21; the cube's 7 other corners, one where each shortened
    // edge now ends, one at each notched face's inner corner, and the notch's own, 14. Both
    // tools are hundreds
    // of times the fuzzy value (1e-6 × √3 × 1000 = 1.73e-3 mm), so OCCT builds both right.
    // The equality case (1 mm³) isn't pinned: 1e9 isn't exact in a sum of face integrals.
    let engine = engine();
    let corner = |size: f64| {
        publish(
            &engine,
            &[
                &box_at("bbbbbbbb", [0.0; 3], 1000.0, 1000.0, 1000.0),
                &box_at("tttttttt", [0.0; 3], size, size, size),
                &m2("kkkkkkkk", "cut", "bbbbbbbb", "tttttttt"),
            ],
        )
    };
    let model = corner(0.9);
    let e = failed(&model, "kkkkkkkk");
    assert_eq!(e.code(), ErrorCode::KernelFailed, "{e:?}");
    assert_eq!(e.feature(), Some("kkkkkkkk"), "{e:?}");
    assert!(
        e.message().starts_with(
            "cut kkkkkkkk removes nothing from its base bbbbbbbb that its volume can tell: the 0.729"
        ),
        "{e:?}"
    );
    assert!(
        e.message()
            .contains(" mm³ it removes is no more than the 1 mm³ (1e-9 of the base's volume)"),
        "{e:?}"
    );
    assert_eq!(
        e.suggestion(),
        Some(&*advice(
            "if it really removes so little, make the tool larger, or the cut on a smaller part"
        )),
        "{e:?}"
    );
    let model = corner(1.1);
    let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&id("kkkkkkkk")) else {
        panic!("{:?}", model.outcome(&id("kkkkkkkk")));
    };
    let summary = built.summary().unwrap();
    assert!(
        (summary.volume - 999_999_998.669).abs() < 1e-6,
        "{}",
        summary.volume
    );
    assert_eq!(
        (summary.faces, summary.edges, summary.vertices),
        (9, 21, 14),
        "{summary:?}"
    );
    assert!(summary.valid, "{summary:?}");
}
