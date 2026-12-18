//! Break-it for D7, a construction plane's ID as a draft's `neutral` (docs/ports/draft.md,
//! section 7.4; docs/ports/construction-planes.md, section 7.2), on the fake kernel: planes
//! whose normals are made by chains of angled planes, so a unit only to their rounding, and a
//! mirror about the last of such a chain; a plane at the origin reversed, its zeros' signs; a plane suppressed in the file, and
//! suppressed and unsuppressed by the command; a plane not placed, and one placed past the
//! draft's reach, with a fuse after the draft; a plane on another body's face, that body
//! built and refused; the timeline's inputs and health; hostile `neutral`, `faces`, and
//! `base` values naming a plane; and a session's draft edited onto a plane, the plane moved,
//! removed, and reordered.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use silico_core::ErrorCode;
use silico_core::command::draft::read as draft_read;
use silico_core::command::{ModelChoice, Response, Revision, Running, SessionId, Sessions};
use silico_core::document::{Checked, FeatureId, json, read, suppression, validate, write};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{FaceDescription, Op, Surface};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::timeline::{Excepted, Health, timeline};
use silico_protocol::{FaceOrientation, Placement, Reply};

use super::drafts::{TOP, block, draft, plane, sides};
use super::pattern_docs::{document, with};
use super::sweeps::box_at;

const WAIT: Duration = Duration::from_secs(60);

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, WAIT)
}

fn built(model: &Model, feature: &str) -> bool {
    matches!(
        model.outcome(&id(feature)),
        Some(FeatureOutcome::Built { .. })
    )
}

/// Every draft the fake was sent: its point, normal, and pull.
fn drafts(kernel: &FakeKernel) -> Vec<([f64; 3], [f64; 3], [f64; 3])> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Draft {
                point,
                normal,
                pull,
                ..
            } => Some((point, normal, pull)),
            _ => None,
        })
        .collect()
}

/// A plane `id` at `angle` (as the file writes it) to `from`, hinged on the origin's x axis.
fn angled(id: &str, from: &str, angle: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "angle", "from": "{from}", "hinge": "x", "angle": {angle}}}, "reversed": false}}"#
    )
}

/// The plane IDs of a chain, `w0000001` on.
fn chain_id(k: usize) -> String {
    format!("w{k:07}")
}

/// Planes each at its angle in `angles` to the one before, the first to `from`, all hinged
/// on x: each normal turned about x from the last, never made a unit again.
fn chain(from: &str, angles: &[String]) -> Vec<String> {
    angles
        .iter()
        .enumerate()
        .map(|(k, angle)| {
            let on = if k == 0 { from.to_owned() } else { chain_id(k) };
            angled(&chain_id(k + 1), &on, angle)
        })
        .collect()
}

/// The 10 mm cube, `planes` after it, and its four sides drafted 5° by `d0000001` about
/// `neutral`.
fn about(planes: &[String], neutral: &str) -> Vec<String> {
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    let mut features = block(10.0, "10");
    features.extend_from_slice(planes);
    features.push(draft("d0000001", "p0000001", &refs, "5", neutral, false));
    features
}

/// The gate's refusal of `features`, its first error.
fn refused(features: &[String]) -> silico_core::Error {
    let document = read(document(features).as_bytes()).unwrap();
    let invalid = validate(&document).expect_err("the gate took it");
    invalid.errors()[0].clone()
}

fn norm(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

// ---------------------------------------------------------------------------------------
// A plane's normal, a unit only to the rounding of the planes it's built on.
// ---------------------------------------------------------------------------------------

#[test]
fn a_draft_about_the_last_of_eleven_planes_each_40_degrees_from_the_one_before_is_drafted() {
    // Found by /break-it: an angled plane's normal is cos·n + sin·(h × n), a unit only to
    // its rounding, so a chain of them drifts from unit length by an ulp or so a plane.
    // Eleven planes 40° apart, hinged on x, end 4.5 ulps short (|n| − 1 = −4.5ε), past the
    // 4ε `check_draft` takes, and the draft about it was refused on `normal`, no field of a
    // draft. The plane's normal is now made a unit as it's placed, as a face's is (section
    // 7.1) and as FreeCAD's gp_Dir makes any plane's (FeatureDraft.cpp,
    // `gp_Pln(.., gp_Dir(n.x, n.y, n.z))`), so every user of the plane takes it a unit.
    let angles = vec!["40".to_owned(); 11];
    let features = about(&chain("xy", &angles), &chain_id(11));
    let engine = engine();
    let model = published(&engine, &features);
    let Some(FeatureOutcome::Plane(at)) = model.outcome(&id(&chain_id(11))) else {
        panic!("{:?}", model.outcome(&id(&chain_id(11))));
    };
    let off = (norm(at.normal) - 1.0) / f64::EPSILON;
    assert!(
        built(&model, "d0000001"),
        "the plane's normal is {:?}, {off} ulps off unit length; the draft: {:?}",
        at.normal,
        model.outcome(&id("d0000001"))
    );
    let asked = drafts(engine.kernel());
    assert_eq!(asked.len(), 1);
    assert!((norm(asked[0].1) - 1.0).abs() <= 4.0 * f64::EPSILON);
}

#[test]
fn a_draft_about_any_chain_of_angled_planes_is_drafted_or_refused_on_neutral() {
    // As above: chains of up to 24 planes at any angle a file can write, from xy or xz,
    // hinged on x, half of them one angle repeated (which drifts furthest): every one is a
    // plane, so every draft about it either drafts, or is refused naming `neutral`.
    let engine = engine();
    let mut runner = TestRunner::new(Config {
        cases: 1000,
        failure_persistence: None,
        ..Config::default()
    });
    let angle = prop_oneof![
        // Whole and half degrees, and any nanodegree, within (−180°, 180°).
        (-179i64..=179).prop_map(|d| d.to_string()),
        (-359i64..=359).prop_map(|h| format!("{}", h as f64 / 2.0)),
        (-179_999_999_999i64..=179_999_999_999).prop_map(|n| {
            let sign = if n < 0 { "-" } else { "" };
            let n = n.unsigned_abs();
            format!("{sign}{}.{:09}", n / 1_000_000_000, n % 1_000_000_000)
        }),
    ];
    let mixed = proptest::collection::vec(angle.clone(), 1..=24);
    let repeated = (angle, 1usize..=24).prop_map(|(angle, n)| vec![angle; n]);
    let strategy = (
        prop_oneof![Just("xy"), Just("xz")],
        prop_oneof![mixed, repeated],
    );
    let result = runner.run(&strategy, |(from, angles)| {
        let planes = chain(from, &angles);
        let last = chain_id(angles.len());
        let model = published(&engine, &about(&planes, &last));
        match model.outcome(&id("d0000001")) {
            Some(FeatureOutcome::Built { .. }) => {}
            Some(FeatureOutcome::Failed(error)) => {
                prop_assert_eq!(
                    error.parameter(),
                    Some("neutral"),
                    "{:?}: {:?}",
                    angles,
                    error
                );
            }
            other => prop_assert!(false, "{:?}: {:?}", angles, other),
        }
        Ok(())
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
}

/// The 10 mm cube, `planes` after it, and `m0000001`, a mirror of its whole solid about
/// `plane`.
fn mirrored(planes: &[String], plane: &str) -> Vec<String> {
    let mut features = block(10.0, "10");
    features.extend_from_slice(planes);
    features.push(format!(
        r#"{{"id": "m0000001", "type": "mirror", "v": 1, "name": "Mirror", "base": "p0000001", "copies": {{"type": "solid"}}, "plane": "{plane}"}}"#
    ));
    features
}

/// Every reflection the fake was asked to copy by: its plane's point and normal.
fn mirrors(kernel: &FakeKernel) -> Vec<([f64; 3], [f64; 3])> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Copies { placements, .. } => Some(placements),
            _ => None,
        })
        .flatten()
        .filter_map(|placement| match placement {
            Placement::Mirror { origin, normal } => Some((origin, normal)),
            _ => None,
        })
        .collect()
}

/// `from`'s normal turned right-handed about +X by `degrees`, by the rotation matrix, not
/// by a chain of Rodrigues' turns: xy's +Z to (0, −sin A, cos A), xz's −Y to (0, −cos A,
/// −sin A).
fn turned_about_x(from: &str, degrees: f64) -> [f64; 3] {
    let (sin, cos) = degrees.to_radians().sin_cos();
    match from {
        "xy" => [0.0, -sin, cos],
        "xz" => [0.0, -cos, -sin],
        _ => panic!("{from}"),
    }
}

#[test]
fn a_mirror_about_the_last_of_eleven_planes_each_40_degrees_from_the_one_before_is_built() {
    // R8-H, the draft's case above for a mirror: the eleventh plane's normal came out 4.5
    // ulps short of unit length, past the 4ε a copy's mirror normal is checked to, and the
    // mirror was refused on `plane` ("the mirror plane's normal must be a unit vector"),
    // which FreeCAD builds (gp_Dir makes any plane's normal a unit). Eleven turns of 40°
    // about x from xy are 440°, so 80°: by hand, +Z turned right-handed about +X goes
    // toward −Y, (0, −sin 80°, cos 80°), sin 80° = 0.98480775301220805936 and cos 80° =
    // 0.17364817766693034885 (tables), through the origin, the hinge being the x axis.
    let angles = vec!["40".to_owned(); 11];
    let features = mirrored(&chain("xy", &angles), &chain_id(11));
    let engine = engine();
    let model = published(&engine, &features);
    assert!(
        built(&model, "m0000001"),
        "{:?}",
        model.outcome(&id("m0000001"))
    );
    let asked = mirrors(engine.kernel());
    assert_eq!(asked.len(), 1, "{asked:?}");
    let (origin, normal) = asked[0];
    assert_eq!(origin.map(f64::to_bits), [0u64; 3], "{origin:?}");
    let want = [0.0, -0.984_807_753_012_208_1, 0.173_648_177_666_930_35];
    for k in 0..3 {
        assert!((normal[k] - want[k]).abs() <= 1e-14, "{normal:?}");
    }
    assert!(
        (norm(normal) - 1.0).abs() <= 4.0 * f64::EPSILON,
        "{normal:?}"
    );
    // The plane itself, as every user of it takes it (the `plane` read, a sketch's frame,
    // the step key), a unit to the same 4ε.
    let Some(FeatureOutcome::Plane(at)) = model.outcome(&id(&chain_id(11))) else {
        panic!("{:?}", model.outcome(&id(&chain_id(11))));
    };
    assert!(
        (norm(at.normal) - 1.0).abs() <= 4.0 * f64::EPSILON,
        "{at:?}"
    );
}

#[test]
fn a_mirror_about_any_chain_of_angled_planes_is_built_about_the_planes_turned_normal() {
    // As the draft's chains: up to 24 planes at any angle a file can write, from xy or xz,
    // hinged on x, half of them one angle repeated, any of them reversed. The whole cube
    // mirrored about the last is always built (the fake judges no overlap), about a normal
    // a unit to 4ε and, to 1e-12, the first plane's normal turned by the angles' sum, by
    // the rotation matrix, and negated once for each plane reversed (a turn of −n is the
    // turn of n negated, so the flips commute with the turns).
    let engine = engine();
    let mut runner = TestRunner::new(Config {
        cases: 1000,
        failure_persistence: None,
        ..Config::default()
    });
    let angle = prop_oneof![
        (-179i64..=179).prop_map(|d| d.to_string()),
        (-359i64..=359).prop_map(|h| format!("{}", h as f64 / 2.0)),
        (-179_999_999_999i64..=179_999_999_999).prop_map(|n| {
            let sign = if n < 0 { "-" } else { "" };
            let n = n.unsigned_abs();
            format!("{sign}{}.{:09}", n / 1_000_000_000, n % 1_000_000_000)
        }),
    ];
    let mixed = proptest::collection::vec(angle.clone(), 1..=24);
    let repeated = (angle, 1usize..=24).prop_map(|(angle, n)| vec![angle; n]);
    let strategy = (
        prop_oneof![Just("xy"), Just("xz")],
        prop_oneof![mixed, repeated],
        proptest::collection::vec(any::<bool>(), 24),
    );
    let result = runner.run(&strategy, |(from, angles, flips)| {
        let planes: Vec<String> = chain(from, &angles)
            .into_iter()
            .zip(&flips)
            .map(|(plane, &flip)| {
                plane.replace(r#""reversed": false"#, &format!(r#""reversed": {flip}"#))
            })
            .collect();
        let flipped = flips.iter().take(angles.len()).filter(|&&f| f).count();
        let sign = if flipped % 2 == 0 { 1.0 } else { -1.0 };
        let before = mirrors(engine.kernel()).len();
        let model = published(&engine, &mirrored(&planes, &chain_id(angles.len())));
        prop_assert!(
            built(&model, "m0000001"),
            "{:?}: {:?}",
            angles,
            model.outcome(&id("m0000001"))
        );
        let asked = mirrors(engine.kernel());
        // A document rebuilt before is its cache's: nothing asked again.
        if let Some(&(_, normal)) = asked.get(before) {
            prop_assert!(
                (norm(normal) - 1.0).abs() <= 4.0 * f64::EPSILON,
                "{:?}: {:?}",
                angles,
                normal
            );
            let sum: f64 = angles.iter().map(|a| a.parse::<f64>().unwrap()).sum();
            let want = turned_about_x(from, sum).map(|c| c * sign);
            for k in 0..3 {
                prop_assert!(
                    (normal[k] - want[k]).abs() <= 1e-12,
                    "{:?} {:?}: {:?} against {:?}",
                    angles,
                    flips,
                    normal,
                    want
                );
            }
        }
        Ok(())
    });
    if let Err(failure) = result {
        panic!("{failure}");
    }
}

// ---------------------------------------------------------------------------------------
// Zeros, and the same document twice.
// ---------------------------------------------------------------------------------------

#[test]
fn a_reversed_plane_at_the_origin_sends_no_negative_zero_and_two_runs_ask_the_same_bits() {
    // A plane offset 0 from xy and reversed is n −Z, d −0 before its zeros are made +0;
    // its point n·d is (−0·−0, …) and must reach the kernel and the read as +0 on every
    // axis. From yz reversed, n −X. Two fresh engines ask the same bits.
    for (from, normal) in [("xy", [0.0, 0.0, -1.0]), ("yz", [-1.0, 0.0, 0.0])] {
        let features = about(&[plane("w0000001", from, "0", true)], "w0000001");
        let mut sent = Vec::new();
        for _ in 0..2 {
            let engine = engine();
            let model = published(&engine, &features);
            assert!(built(&model, "d0000001"), "{from}");
            let asked = drafts(engine.kernel());
            assert_eq!(asked.len(), 1, "{from}");
            let (point, n, pull) = asked[0];
            assert_eq!(point.map(f64::to_bits), [0u64; 3], "{from}: {point:?}");
            assert_eq!(n.map(f64::to_bits), normal.map(f64::to_bits), "{from}");
            assert_eq!(pull.map(f64::to_bits), normal.map(f64::to_bits), "{from}");
            let read = draft_read(&model, &id("d0000001")).unwrap();
            let neutral = read.neutral.unwrap();
            assert_eq!(neutral.point.map(|c| c.nm()), [0, 0, 0], "{from}");
            assert_eq!(
                neutral.normal.map(f64::to_bits),
                normal.map(f64::to_bits),
                "{from}"
            );
            sent.push(asked[0]);
        }
        let bits =
            |s: &([f64; 3], [f64; 3], [f64; 3])| [s.0, s.1, s.2].map(|v| v.map(f64::to_bits));
        assert_eq!(bits(&sent[0]), bits(&sent[1]), "{from}");
    }
}

// ---------------------------------------------------------------------------------------
// Suppression.
// ---------------------------------------------------------------------------------------

/// The fuse `f0000001` of the draft and a box beside the cube.
fn fused() -> [String; 2] {
    [
        box_at("b0000001", [20.0, 0.0, 0.0], 5.0, 5.0, 5.0),
        r#"{"id": "f0000001", "type": "fuse", "v": 1, "name": "Both", "base": "d0000001", "tool": "b0000001"}"#.to_owned(),
    ]
}

#[test]
fn a_plane_suppressed_under_an_unsuppressed_draft_is_refused_and_the_commands_suppress_both() {
    let lid = plane("w0000001", "xy", "5", false);
    let suppressed_lid = lid.replacen(
        r#""name": "Plane", "#,
        r#""name": "Plane", "suppressed": true, "#,
        1,
    );
    let error = refused(&with(about(&[suppressed_lid], "w0000001"), &fused()));
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.feature(), Some("d0000001"));
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(
        error.message(),
        "d0000001 isn't suppressed, but its neutral w0000001 is suppressed: a feature that depends on a suppressed one is suppressed with it"
    );
    // By the command: the plane suppressed takes the draft with it, the fuse stays and builds
    // on the pad, the draft's base passed through.
    let features = with(about(&[lid], "w0000001"), &fused());
    let checked = Checked::new(read(document(&features).as_bytes()).unwrap()).unwrap();
    let by_plane = suppression::suppress(&checked, &id("w0000001")).unwrap();
    assert_eq!(by_plane.suppressed, [id("w0000001"), id("d0000001")]);
    validate(&by_plane.document).unwrap();
    let text = write(&by_plane.document).unwrap();
    let engine = engine();
    let again = Checked::new(read(text.as_bytes()).unwrap()).unwrap();
    let Ok(Ok(RunOutcome::Published(model))) = engine.start(again).wait_timeout(WAIT) else {
        panic!("not published");
    };
    assert!(
        built(&model, "f0000001"),
        "{:?}",
        model.outcome(&id("f0000001"))
    );
    assert!(matches!(
        model.outcome(&id("d0000001")),
        Some(FeatureOutcome::Suppressed)
    ));
    assert!(drafts(engine.kernel()).is_empty());
    // Unsuppressing the draft brings its plane back.
    let suppressed = Checked::new(by_plane.document).unwrap();
    let back = suppression::unsuppress(&suppressed, &id("d0000001")).unwrap();
    assert_eq!(back.unsuppressed, [id("w0000001"), id("d0000001")]);
    validate(&back.document).unwrap();
}

// ---------------------------------------------------------------------------------------
// A plane not placed, or placed past the draft's reach, with a fuse after the draft.
// ---------------------------------------------------------------------------------------

#[test]
fn a_plane_not_placed_blocks_the_draft_and_the_fuse_after_it_and_each_reads_one_problem() {
    // Offset 1e6 from a plane 1e6 out: 2e6 from the origin, past √3 · 1e6, so the plane
    // isn't placed. The draft is blocked on it, and the fuse through the draft, its root the
    // plane. The draft's read: no plane, one problem, never a bug.
    let planes = [
        plane("w0000001", "xy", "1000000", false),
        plane("w0000002", "w0000001", "1000000", false),
    ];
    let features = with(about(&planes, "w0000002"), &fused());
    let engine = engine();
    let model = published(&engine, &features);
    assert!(
        matches!(
            model.outcome(&id("w0000002")),
            Some(FeatureOutcome::Failed(_) | FeatureOutcome::Broken { .. })
        ),
        "{:?}",
        model.outcome(&id("w0000002"))
    );
    for user in ["d0000001", "f0000001"] {
        assert_eq!(
            model.outcome(&id(user)),
            Some(&FeatureOutcome::Blocked { on: id("w0000002") }),
            "{user}"
        );
    }
    assert!(drafts(engine.kernel()).is_empty());
    let read = draft_read(&model, &id("d0000001")).unwrap();
    assert_eq!(read.neutral, None);
    assert_eq!(read.problems_total, 1, "{:?}", read.problems);
    assert_ne!(
        read.problems[0].code(),
        ErrorCode::Internal,
        "{:?}",
        read.problems
    );
    // The timeline: the draft's inputs are its base and its plane, and it's marked an error
    // as the plane is; the pad is healthy.
    let line = timeline(model.document(), Some(&model), &Excepted::default());
    let entry = |feature: &str| {
        line.features
            .iter()
            .find(|entry| entry.id == id(feature))
            .unwrap()
            .clone()
    };
    assert_eq!(entry("d0000001").inputs, [id("p0000001"), id("w0000002")]);
    assert_eq!(entry("d0000001").health, Health::Error);
    assert_eq!(entry("w0000002").health, Health::Error);
    assert_ne!(entry("p0000001").health, Health::Error);
    assert_eq!(entry("f0000001").inputs, [id("d0000001"), id("b0000001")]);
}

#[test]
fn a_plane_placed_past_the_drafts_reach_fails_the_draft_alone_and_blocks_the_fuse_on_it() {
    // z = 1000001 is placed (within √3 · 1e6), and refused as the draft's neutral plane:
    // the draft fails, on `neutral`, and the fuse after it is blocked on the draft, not on
    // the plane, which is healthy.
    let planes = [
        plane("w0000001", "xy", "1000000", false),
        plane("w0000002", "w0000001", "1", false),
    ];
    let features = with(about(&planes, "w0000002"), &fused());
    let model = published(&engine(), &features);
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("d0000001")) else {
        panic!("{:?}", model.outcome(&id("d0000001")));
    };
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(
        model.outcome(&id("f0000001")),
        Some(&FeatureOutcome::Blocked { on: id("d0000001") })
    );
    let line = timeline(model.document(), Some(&model), &Excepted::default());
    let health = |feature: &str| {
        line.features
            .iter()
            .find(|entry| entry.id == id(feature))
            .map(|entry| (entry.health, entry.problems))
            .unwrap()
    };
    assert_eq!(health("w0000002"), (Health::Healthy, 0));
    assert_eq!(health("d0000001"), (Health::Error, 1));
}

// ---------------------------------------------------------------------------------------
// A plane on another body's face.
// ---------------------------------------------------------------------------------------

/// A plane face's description.
fn plane_face(normal: [f64; 3], location: [f64; 3]) -> FaceDescription {
    FaceDescription {
        surface: Surface::Plane { normal, location },
        area: 25.0,
        centroid: location,
        orientation: FaceOrientation::Forward,
    }
}

/// An engine whose fake describes face 6 of any six-faced solid as the plane z = 5, facing
/// up: the box's top.
fn top_at_five() -> Recompute<FakeKernel> {
    let engine = engine();
    engine.kernel().answer_instead(|op| {
        let Op::DescribeAll { shape } = op else {
            return None;
        };
        let mut description = FakeKernel::described(shape)?;
        if description.faces.len() != 6 {
            return None;
        }
        *description.faces.get_mut(5)? = plane_face([0.0, 0.0, 1.0], [20.0, 0.0, 5.0]);
        Some(Reply::DescribedAll(description))
    });
    engine
}

#[test]
fn a_draft_about_a_plane_on_another_bodys_face_waits_for_it_and_is_blocked_when_it_fails() {
    // The box beside the cube, its top z = 5; a plane offset 1 from it, z = 6: placed in a
    // later round, once the box is built, and the draft asked about it then.
    let features = {
        let mut features = block(10.0, "10");
        features.push(box_at("b0000001", [20.0, 0.0, 0.0], 5.0, 5.0, 5.0));
        let on_box = plane("w0000001", "b0000001.box.Face6", "1", false);
        let four = sides();
        let refs: Vec<&str> = four.iter().map(String::as_str).collect();
        features.push(on_box);
        features.push(draft("d0000001", "p0000001", &refs, "5", "w0000001", false));
        features
    };
    let engine = top_at_five();
    let model = published(&engine, &features);
    assert!(
        built(&model, "d0000001"),
        "{:?} {:?}",
        model.outcome(&id("w0000001")),
        model.outcome(&id("d0000001"))
    );
    let asked = drafts(engine.kernel());
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].0, [0.0, 0.0, 6.0]);
    assert_eq!(asked[0].1, [0.0, 0.0, 1.0]);
    // The box refused by the kernel: the plane is blocked on it, and the draft too, never
    // asked; its read says so once, and isn't a bug.
    let engine = top_at_five();
    engine.kernel().refuse(|op| {
        matches!(op, Op::MakePrimitive(_))
            .then(|| silico_core::Error::new(ErrorCode::KernelFailed, "no box today"))
    });
    let model = published(&engine, &features);
    assert!(
        matches!(
            model.outcome(&id("d0000001")),
            Some(FeatureOutcome::Blocked { .. })
        ),
        "{:?}",
        model.outcome(&id("d0000001"))
    );
    assert!(drafts(engine.kernel()).is_empty());
    let read = draft_read(&model, &id("d0000001")).unwrap();
    assert_eq!(read.neutral, None);
    assert_eq!(read.problems_total, 1, "{:?}", read.problems);
    assert_ne!(
        read.problems[0].code(),
        ErrorCode::Internal,
        "{:?}",
        read.problems
    );
}

// ---------------------------------------------------------------------------------------
// Hostile values naming a plane.
// ---------------------------------------------------------------------------------------

#[test]
fn a_planes_element_its_id_as_a_face_or_as_the_base_are_refused_on_their_fields() {
    let lid = plane("w0000001", "xy", "5", false);
    let cube = |faces: &[&str], neutral: &str, base: &str| {
        let mut features = block(10.0, "10");
        features.push(lid.clone());
        features.push(draft("d0000001", base, faces, "5", neutral, false));
        features
    };
    for (features, parameter) in [
        // An element of a plane, which has none.
        (cube(&[TOP], "w0000001.plane.Face1", "p0000001"), "neutral"),
        // A near miss of an ID: upper case, seven characters, nine.
        (cube(&[TOP], "W0000001", "p0000001"), "neutral"),
        (cube(&[TOP], "w000001", "p0000001"), "neutral"),
        (cube(&[TOP], "w00000001", "p0000001"), "neutral"),
        // The plane's ID with spaces round it.
        (cube(&[TOP], " w0000001", "p0000001"), "neutral"),
        // The plane as a face to draft.
        (cube(&["w0000001"], "xy", "p0000001"), "faces.0"),
        // The plane as the base, a plane having no solid.
        (cube(&[TOP], "w0000001", "w0000001"), "base"),
    ] {
        let error = refused(&features);
        assert_eq!(error.parameter(), Some(parameter), "{:?}", features.last());
        assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
        assert!(error.suggestion().is_some(), "{error:?}");
    }
}

// ---------------------------------------------------------------------------------------
// A session's draft edited onto a plane, and the plane edited under it.
// ---------------------------------------------------------------------------------------

fn answered<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(WAIT)
        .unwrap_or_else(|_| panic!("no answer"))
}

fn opened(
    dir: &Path,
    text: &str,
) -> (
    Sessions<Arc<FakeKernel>>,
    Arc<FakeKernel>,
    SessionId,
    Revision,
) {
    let secret = dir.join("secret");
    let sketches = FakeSketches::new();
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sessions = Sessions::with_stand_ins(
        Arc::clone(&kernel),
        move |cache| silico_core::cache::Cache::with_secret(cache, &secret),
        move || Ok(Box::new(sketches.clone()) as Box<dyn silico_core::sketch::SketchSolver>),
    );
    let path = dir.join("part.silico");
    std::fs::write(&path, text).unwrap();
    let session = answered(sessions.open(&path, false)).session.unwrap();
    (sessions, kernel, session.id, session.revision)
}

#[test]
fn a_sessions_draft_set_onto_a_plane_follows_the_plane_and_the_plane_cant_leave_it() {
    let dir = tempfile::tempdir().unwrap();
    let features = about(&[plane("w0000001", "xy", "5", false)], "xy");
    let (sessions, kernel, session, revision) = opened(dir.path(), &document(&features));
    let file = dir.path().join("part.silico");
    let set = |revision: Revision, feature: &str, field: &str, value: &str| {
        answered(sessions.set_field(
            &session,
            revision,
            id(feature),
            field.to_owned(),
            json::read(value.as_bytes()).unwrap(),
        ))
    };
    let point = || {
        let read = answered(sessions.draft(&session, ModelChoice::Current, id("d0000001")))
            .result
            .unwrap();
        assert!(read.problems.is_empty(), "{:?}", read.problems);
        read.neutral.unwrap().point.map(|c| c.nm())
    };
    // Onto the plane: drafted about z = 5.
    let on = set(revision, "d0000001", "neutral", "\"w0000001\"");
    let revision = on.session.unwrap().revision;
    on.result.unwrap();
    assert_eq!(point(), [0, 0, 5_000_000]);
    // The plane moved to 7: the draft follows.
    let moved = set(
        revision,
        "w0000001",
        "method",
        r#"{"type": "offset", "from": "xy", "distance": 7}"#,
    );
    let revision = moved.session.unwrap().revision;
    moved.result.unwrap();
    assert_eq!(point(), [0, 0, 7_000_000]);
    assert_eq!(drafts(&kernel).last().unwrap().0, [0.0, 0.0, 7.0]);
    let before = std::fs::read(&file).unwrap();
    // Nonsense: none taken, the file as it was, no internal error.
    for (feature, field, value, parameter) in [
        ("d0000001", "neutral", "\"w0000009\"", "neutral"),
        ("d0000001", "neutral", "\"p0000001\"", "neutral"),
        ("d0000001", "neutral", "\"d0000001\"", "neutral"),
        // The plane made from the draft's own result: after it.
        (
            "w0000001",
            "method",
            r#"{"type": "offset", "from": "d0000001.draft.Face1", "distance": 1}"#,
            "method.from",
        ),
    ] {
        let response = set(revision, feature, field, value);
        let problems = response
            .result
            .expect_err(&format!("{feature}.{field} = {value} was taken"));
        assert!(
            problems.errors().iter().any(|e| e
                .parameter()
                .is_some_and(|p| p == parameter || p.starts_with(&format!("{parameter}.")))),
            "{field} = {value}: {:?}",
            problems.errors()
        );
        for error in problems.errors() {
            assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
        }
        assert_eq!(std::fs::read(&file).unwrap(), before, "{field} = {value}");
    }
    // The plane removed, or moved after the draft: refused, the file as it was.
    let removed = answered(sessions.remove_feature(&session, revision, id("w0000001")));
    let problems = removed
        .result
        .expect_err("the plane was removed under its draft");
    assert!(
        problems
            .errors()
            .iter()
            .all(|e| e.code() != ErrorCode::Internal),
        "{:?}",
        problems.errors()
    );
    let moved = answered(sessions.move_feature(&session, revision, id("w0000001"), None));
    moved
        .result
        .expect_err("the plane was moved after its draft");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // Still editable: back onto xy, drafted through the origin.
    let back = set(revision, "d0000001", "neutral", "\"xy\"");
    assert!(back.session.is_some());
    back.result.unwrap();
    assert_eq!(point(), [0, 0, 0]);
}
