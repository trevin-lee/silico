//! Break-it for M6.16's draft on the fake kernel (docs/ports/draft.md, sections 7.3 and
//! 7.4): the gate's angle bounds held against the kernel's own check for every angle a file
//! can write, near both bounds and far past them, either sense; a neutral face whose plane
//! lies past the kilometre the kernel's request takes; a neutral face of another body; and a
//! session's draft edited with nonsense, each refused, then edited validly, its read and the
//! kernel's request the valid edit's.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::command::draft::FaceState;
use silico_core::command::{ModelChoice, Response, Revision, Running, SessionId, Sessions};
use silico_core::document::json;
use silico_core::document::{
    Angle, FeatureId, MAX_DRAFT_NDEG, MIN_DRAFT_NDEG, Made, Operation, read, validate,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{Description, ElementKind, FaceDescription, Op, Surface};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::{FaceOrientation, Reply};

use super::drafts::{TOP, block, draft, side, sides};
use super::pattern_docs::{document, map, up, with};
use super::sweeps::{pad, rectangle};

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

fn failed(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        Some(FeatureOutcome::Broken { errors, .. }) => errors[0].clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

/// Every draft request the fake was sent: its angle, point, and normal.
fn drafts(kernel: &FakeKernel) -> Vec<(f64, [f64; 3], [f64; 3])> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Draft {
                angle,
                point,
                normal,
                ..
            } => Some((angle, point, normal)),
            _ => None,
        })
        .collect()
}

/// The number of face `name` in `feature`'s solid.
fn face_number(model: &Model, feature: &str, name: &str) -> u32 {
    map(model, feature)
        .iter()
        .find(|(element, names)| {
            element.kind == ElementKind::Face && names.iter().any(|n| n.to_string() == name)
        })
        .map(|(element, _)| element.index)
        .unwrap_or_else(|| panic!("no {name} in {feature}"))
}

// ---------------------------------------------------------------------------------------
// The gate's bounds and the kernel's check, for every angle a file writes.
// ---------------------------------------------------------------------------------------

/// The cube, its right side drafted by `ndeg` nanodegrees about xy, `reversed` as given.
fn cube_features(ndeg: i64, reversed: bool) -> Vec<String> {
    with(
        block(10.0, "10"),
        &[draft(
            "d0000001",
            "p0000001",
            &[&side("na000002")],
            &Angle::from_ndeg(ndeg).to_string(),
            "xy",
            reversed,
        )],
    )
}

/// The same, as a document's text.
fn cube_at(ndeg: i64, reversed: bool) -> String {
    document(&cube_features(ndeg, reversed))
}

/// An angle in nanodegrees, biased to both bounds (each side of them, at them, and a few
/// nanodegrees off), zero, negatives, a right angle and past it, and the format's extremes.
fn ndeg() -> impl Strategy<Value = i64> {
    prop_oneof![
        (-3_i64..=3).prop_map(|d| MIN_DRAFT_NDEG + d),
        (-3_i64..=3).prop_map(|d| MAX_DRAFT_NDEG + d),
        (-3_i64..=3).prop_map(|d| -MIN_DRAFT_NDEG + d),
        (-3_i64..=3).prop_map(|d| -MAX_DRAFT_NDEG + d),
        (-3_i64..=3),
        (-3_i64..=3).prop_map(|d| 180_000_000_000 + d),
        (-3_i64..=3).prop_map(|d| 360_000_000_000 + d),
        MIN_DRAFT_NDEG..=MAX_DRAFT_NDEG,
        -MAX_DRAFT_NDEG..=MAX_DRAFT_NDEG * 3,
        Just(i64::MAX),
        Just(i64::MIN + 1),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    /// Section 7.3: the gate takes an angle exactly when the kernel's own check
    /// (`check_draft`) takes the angle the rebuild sends for it, either sense; and the angle
    /// sent is the written one in radians, negated where reversed, to the last bit of one
    /// rounding (ndeg / 1e9 · π / 180).
    #[test]
    fn the_gate_takes_an_angle_exactly_when_the_kernels_check_takes_the_one_sent(
        ndeg in ndeg(),
        reversed in any::<bool>(),
    ) {
        let text = cube_at(ndeg, reversed);
        let Ok(document) = read(text.as_bytes()) else {
            // The reader refuses only what the format can't hold.
            prop_assert!(ndeg == i64::MIN + 1 || ndeg == i64::MAX, "{ndeg} unread");
            return Ok(());
        };
        let gate = validate(&document).is_ok();
        let feature = document.features.last().unwrap();
        let is_draft = matches!(feature.operation, Operation::Draft { .. });
        prop_assert!(is_draft);
        let Made::Draft { angle } = feature.operation.made() else {
            panic!("a draft isn't made as one");
        };
        let kernel = silico_protocol::check_draft(
            &[2],
            angle,
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        )
        .is_ok();
        // The sense: reversed negates, an unreversed positive angle stays positive.
        let by_hand = (ndeg as f64 / 1e9) * std::f64::consts::PI / 180.0;
        let want = if reversed { -by_hand } else { by_hand };
        prop_assert!(
            (angle - want).abs() <= 2.0 * f64::EPSILON * want.abs(),
            "{ndeg} nd: sent {angle}, by hand {want}"
        );
        if gate {
            prop_assert!(kernel, "{ndeg} nd, reversed {reversed}: the gate took {angle} rad, which the kernel refuses");
            prop_assert!((MIN_DRAFT_NDEG..=MAX_DRAFT_NDEG).contains(&ndeg));
        } else {
            prop_assert!(!(MIN_DRAFT_NDEG..=MAX_DRAFT_NDEG).contains(&ndeg), "{ndeg} nd refused");
        }
    }
}

#[test]
fn both_bounds_and_their_neighbours_rebuild_or_are_refused_at_the_gate_either_sense() {
    // End to end on the fake: the least and greatest angles built, the kernel sent exactly
    // their radians; a nanodegree past either refused at the gate, naming `angle`.
    for reversed in [false, true] {
        for (ndeg, takes) in [
            (MIN_DRAFT_NDEG - 1, false),
            (MIN_DRAFT_NDEG, true),
            (MAX_DRAFT_NDEG, true),
            (MAX_DRAFT_NDEG + 1, false),
        ] {
            let text = cube_at(ndeg, reversed);
            let document = read(text.as_bytes()).unwrap();
            match validate(&document) {
                Ok(()) => {
                    assert!(takes, "{ndeg} nd taken");
                    let engine = engine();
                    let model = published(&engine, &cube_features(ndeg, reversed));
                    assert!(
                        matches!(
                            model.outcome(&id("d0000001")),
                            Some(FeatureOutcome::Built { .. })
                        ),
                        "{ndeg} nd, reversed {reversed}: {:?}",
                        model.outcome(&id("d0000001"))
                    );
                    let sent = drafts(engine.kernel());
                    assert_eq!(sent.len(), 1);
                    let magnitude = (ndeg as f64 / 1e9).to_radians();
                    assert_eq!(sent[0].0, if reversed { -magnitude } else { magnitude });
                }
                Err(invalid) => {
                    assert!(!takes, "{ndeg} nd refused: {:?}", invalid.errors());
                    assert!(
                        invalid
                            .errors()
                            .iter()
                            .any(|e| e.parameter() == Some("angle")
                                && e.code() == ErrorCode::InvalidInput
                                && e.feature() == Some("d0000001")),
                        "{:?}",
                        invalid.errors()
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// The neutral face.
// ---------------------------------------------------------------------------------------

/// Has the fake describe face `number` of any six-faced shape, one face at a time, as
/// `description`.
fn describe_face(engine: &Recompute<FakeKernel>, number: u32, description: FaceDescription) {
    engine.kernel().answer_instead(move |op| match op {
        Op::Describe {
            shape,
            kind: ElementKind::Face,
            first,
            count: 1,
        } if *first == number && FakeKernel::counts(shape).is_some_and(|c| c.faces == 6) => {
            Some(Reply::Described {
                total: 6,
                description: Description {
                    faces: vec![description.clone()],
                    edges: Vec::new(),
                    vertices: Vec::new(),
                },
            })
        }
        _ => None,
    });
}

#[test]
fn a_neutral_face_whose_plane_lies_past_a_kilometre_is_refused_as_the_drafts_naming_neutral() {
    // Found by break-it, and fixed: a part may reach past a kilometre (a box placed at z = 999,995 with height 10
    // has its top at z = 1,000,005: the gate bounds a placement, not a far face), and a face
    // there is a valid neutral plane. The step sends the face's plane point as it is, the
    // kernel request's own check refuses any point past 1e6 mm, and the step hands back
    // that check's words unworded: `invalid_input` with parameter `point` (no draft field)
    // and the suggestion "give the draft a valid point", which no agent can act on. Expected:
    // the draft built, or refused naming `neutral` and the face (section 7.4's table: every
    // refusal names the draft's field). silico-kernel's adversarial_draft_documents.rs
    // reaches it on the real kernel.
    let engine = engine();
    let probe = published(&engine, &block(10.0, "10"));
    let top = face_number(&probe, "p0000001", TOP);
    describe_face(
        &engine,
        top,
        FaceDescription {
            surface: Surface::Plane {
                normal: [0.0, 0.0, 1.0],
                location: [0.0, 0.0, 1_000_005.0],
            },
            area: 100.0,
            centroid: [5.0, 5.0, 1_000_005.0],
            orientation: FaceOrientation::Forward,
        },
    );
    let four = sides();
    let faces: Vec<&str> = four.iter().map(String::as_str).collect();
    let model = published(
        &engine,
        &with(
            block(10.0, "10"),
            &[draft("d0000001", "p0000001", &faces, "5", TOP, false)],
        ),
    );
    // Refused as the draft's, naming `neutral` and the face, and the kernel never asked.
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("d0000001")) else {
        panic!("{:?}", model.outcome(&id("d0000001")));
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(
        error.message(),
        format!(
            "neutral, {}, lies past a kilometre from the origin (its plane's point at [0.0, 0.0, 1000005.0]): the kernel drafts about a plane through a point within 1e6 mm of it on each axis",
            silico_core::document::json::shown(TOP)
        )
    );
    assert_eq!(error.feature(), Some("d0000001"));
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(error.elements(), [TOP]);
    assert!(
        drafts(engine.kernel()).is_empty(),
        "the kernel was asked to draft"
    );
}

#[test]
fn a_neutral_faces_point_at_a_kilometre_on_an_axis_is_drafted_and_the_next_value_past_refused() {
    // The step's bound is the kernel request's (`check_draft`: within MAX_LENGTH, 1e6 mm, on
    // each axis, the bound itself taken), on each axis and either side: at it, drafted about
    // the face's point as described; the next value past it, refused naming `neutral` and
    // never asked of the kernel.
    let past = f64::from_bits(1e6f64.to_bits() + 1);
    assert!(past > 1e6);
    let four = sides();
    let faces: Vec<&str> = four.iter().map(String::as_str).collect();
    for axis in 0..3 {
        for sign in [1.0, -1.0] {
            for (reach, drafted) in [(1e6, true), (past, false)] {
                let mut location = [0.0; 3];
                location[axis] = sign * reach;
                let engine = engine();
                let probe = published(&engine, &block(10.0, "10"));
                let top = face_number(&probe, "p0000001", TOP);
                describe_face(
                    &engine,
                    top,
                    FaceDescription {
                        surface: Surface::Plane {
                            normal: [0.0, 0.0, 1.0],
                            location,
                        },
                        area: 100.0,
                        centroid: location,
                        orientation: FaceOrientation::Forward,
                    },
                );
                let model = published(
                    &engine,
                    &with(
                        block(10.0, "10"),
                        &[draft("d0000001", "p0000001", &faces, "5", TOP, false)],
                    ),
                );
                let asked = drafts(engine.kernel());
                if drafted {
                    assert!(
                        matches!(
                            model.outcome(&id("d0000001")),
                            Some(FeatureOutcome::Built { .. })
                        ),
                        "{location:?}: {:?}",
                        model.outcome(&id("d0000001"))
                    );
                    assert_eq!(asked.len(), 1, "{location:?}");
                    assert_eq!(asked[0].1, location, "{location:?}");
                } else {
                    let error = failed(&model, "d0000001");
                    assert_eq!(
                        error.code(),
                        ErrorCode::InvalidInput,
                        "{location:?}: {error:?}"
                    );
                    assert_eq!(error.parameter(), Some("neutral"), "{location:?}");
                    assert!(
                        asked.is_empty(),
                        "{location:?}: the kernel was asked to draft"
                    );
                }
            }
        }
    }
}

#[test]
fn a_neutral_face_of_another_body_is_reference_broken_naming_neutral_and_the_kernel_isnt_asked() {
    // Two bodies: the cube, and a second pad beside it that nothing consumes. A draft of the
    // cube about the other body's top names a face of a feature before it, so the gate takes
    // it, but the face isn't the base's solid's: `reference_broken` at `neutral`, the draft
    // never sent.
    let other_top = "p0000002.pad.Face(G s0000002.sketch.Face1)";
    let mut features = block(10.0, "10");
    features.push(rectangle("s0000002", "xy", [20.0, 0.0], 10.0, 10.0));
    features.push(pad("p0000002", None, "s0000002", &up("10")));
    features.push(draft(
        "d0000001",
        "p0000001",
        &[&side("na000002")],
        "5",
        other_top,
        false,
    ));
    let engine = engine();
    let model = published(&engine, &features);
    let error = failed(&model, "d0000001");
    assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
    assert_eq!(error.feature(), Some("d0000001"));
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(error.elements(), [other_top]);
    assert!(drafts(engine.kernel()).is_empty());
    // The other body built untouched.
    assert!(matches!(
        model.outcome(&id("p0000002")),
        Some(FeatureOutcome::Built { .. })
    ));
}

// ---------------------------------------------------------------------------------------
// A session's draft edited with nonsense, then validly.
// ---------------------------------------------------------------------------------------

fn answered<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no answer"))
}

fn opened(dir: &Path, text: &str) -> (Sessions<Arc<FakeKernel>>, SessionId, Revision) {
    let secret = dir.join("secret");
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::new(FakeKernel::new(2).unwrap()),
        move |cache| silico_core::cache::Cache::with_secret(cache, &secret),
        move || Ok(Box::new(sketches.clone()) as Box<dyn silico_core::sketch::SketchSolver>),
    );
    let path = dir.join("part.silico");
    std::fs::write(&path, text).unwrap();
    let session = answered(sessions.open(&path, false)).session.unwrap();
    (sessions, session.id, session.revision)
}

#[test]
fn a_drafts_fields_set_to_nonsense_are_each_refused_and_leave_the_session_editable() {
    let dir = tempfile::tempdir().unwrap();
    let right = side("na000002");
    let text = document(&with(
        block(10.0, "10"),
        &[draft("d0000001", "p0000001", &[&right], "5", "xy", false)],
    ));
    let (sessions, session, revision) = opened(dir.path(), &text);
    let before = std::fs::read(dir.path().join("part.silico")).unwrap();
    for (field, value, parameter) in [
        ("angle", "0", "angle"),
        ("angle", "-5", "angle"),
        ("angle", "90", "angle"),
        ("angle", "1e400", "angle"),
        ("angle", "\"5\"", "angle"),
        ("faces", "[]", "faces"),
        ("faces", "[1]", "faces"),
        ("faces", "\"xy\"", "faces"),
        ("neutral", "5", "neutral"),
        ("neutral", "null", "neutral"),
        ("neutral", "[\"xy\"]", "neutral"),
        ("neutral", "\"z\"", "neutral"),
        ("neutral", "\"\"", "neutral"),
        ("neutral", "\"d0000001\"", "neutral"),
        ("reversed", "1", "reversed"),
        ("reversed", "\"true\"", "reversed"),
        ("base", "\"d0000001\"", "base"),
        ("base", "\"s0000001\"", "base"),
    ] {
        let Ok(node) = json::read(value.as_bytes()) else {
            // A number the JSON reader can't hold is refused before the command.
            continue;
        };
        let set = answered(sessions.set_field(
            &session,
            revision,
            id("d0000001"),
            field.to_owned(),
            node,
        ));
        let problems = set
            .result
            .expect_err(&format!("{field} = {value} was taken"));
        assert!(
            problems.errors().iter().any(|e| e
                .parameter()
                .is_some_and(|p| p == parameter || p.starts_with(&format!("{parameter}.")))),
            "{field}: {:?}",
            problems.errors()
        );
        for error in problems.errors() {
            assert_ne!(error.code(), ErrorCode::Internal, "{field}: {error:?}");
        }
        // Nothing changed: the file, and the revision.
        assert_eq!(
            std::fs::read(dir.path().join("part.silico")).unwrap(),
            before,
            "{field}"
        );
    }
    // The neutral face among the faces drafted, by `set_field`.
    let set = answered(sessions.set_field(
        &session,
        revision,
        id("d0000001"),
        "neutral".to_owned(),
        json::read(format!("\"{right}\"").as_bytes()).unwrap(),
    ));
    let problems = set.result.unwrap_err();
    assert_eq!(problems.errors()[0].parameter(), Some("neutral"));
    // Then a valid edit: taken, rebuilt, and read as set.
    let set = answered(sessions.set_field(
        &session,
        revision,
        id("d0000001"),
        "angle".to_owned(),
        json::read(b"7.5").unwrap(),
    ));
    let after = set.session.unwrap().revision;
    assert_ne!(after, revision);
    let read = answered(sessions.draft(&session, ModelChoice::Current, id("d0000001")))
        .result
        .unwrap();
    assert_eq!(read.angle, Angle::from_ndeg(7_500_000_000));
    assert!(read.problems.is_empty(), "{:?}", read.problems);
    assert_eq!(read.faces.len(), 1);
    assert_eq!(read.faces[0].name.as_str(), right);
    assert_eq!(read.faces[0].state, Some(FaceState::Named));
}

// ---------------------------------------------------------------------------------------
// A draft superseded or cancelled mid-step.
// ---------------------------------------------------------------------------------------

const WAIT: Duration = Duration::from_secs(60);

/// Waits until the fake has been asked a request `picks` takes.
fn wait_for(kernel: &FakeKernel, picks: impl Fn(&Op) -> bool) {
    let deadline = std::time::Instant::now() + WAIT;
    while !kernel.calls().iter().any(|call| picks(&call.op)) {
        assert!(std::time::Instant::now() < deadline, "never asked");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn one_face_described(op: &Op) -> bool {
    matches!(
        op,
        Op::Describe {
            kind: ElementKind::Face,
            count: 1,
            ..
        }
    )
}

fn drafting(op: &Op) -> bool {
    matches!(op, Op::Draft { .. })
}

/// The cube's four sides drafted `angle` about its bottom, by name.
fn about_bottom(angle: &str) -> Vec<String> {
    let four = sides();
    let faces: Vec<&str> = four.iter().map(String::as_str).collect();
    with(
        block(10.0, "10"),
        &[draft(
            "d0000001",
            "p0000001",
            &faces,
            angle,
            super::drafts::BOTTOM,
            false,
        )],
    )
}

/// An engine whose fake describes the cube's bottom as the plane z = 0, facing down.
fn bottom_engine() -> Recompute<FakeKernel> {
    let engine = engine();
    let probe = published(&engine, &block(10.0, "10"));
    let bottom = face_number(&probe, "p0000001", super::drafts::BOTTOM);
    describe_face(
        &engine,
        bottom,
        FaceDescription {
            surface: Surface::Plane {
                normal: [0.0, 0.0, -1.0],
                location: [0.0; 3],
            },
            area: 100.0,
            centroid: [5.0, 5.0, 0.0],
            orientation: FaceOrientation::Reversed,
        },
    );
    engine
}

#[test]
fn a_draft_superseded_while_its_neutral_face_or_its_draft_is_asked_leaves_the_next_run_whole() {
    use silico_core::recompute::RunOutcome;
    for picks in [one_face_described as fn(&Op) -> bool, drafting] {
        let engine = bottom_engine();
        let hold = engine.kernel().hold(picks);
        let run = engine.start(super::pattern_docs::checked(&about_bottom("5")));
        wait_for(engine.kernel(), picks);
        let newer = engine.start(super::pattern_docs::checked(&about_bottom("7")));
        hold.release();
        assert!(
            matches!(run.wait_timeout(WAIT), Ok(Ok(RunOutcome::Superseded))),
            "the older run wasn't superseded"
        );
        let Ok(Ok(RunOutcome::Published(model))) = newer.wait_timeout(WAIT) else {
            panic!("the newer run wasn't published");
        };
        assert!(
            matches!(
                model.outcome(&id("d0000001")),
                Some(FeatureOutcome::Built { .. })
            ),
            "{:?}",
            model.outcome(&id("d0000001"))
        );
        let last = *drafts(engine.kernel()).last().unwrap();
        assert_eq!(last.0, 7.0_f64.to_radians());
        assert_eq!(last.2, [0.0, 0.0, -1.0], "the bottom's outward normal");
        // The fake describes the bottom as a plane only one face at a time, so the read
        // (which reads the base's whole description) isn't asked here: the step's kept
        // drafted faces are.
        assert_eq!(model.drafted(&id("d0000001")).map(<[u32]>::len), Some(4));
    }
}

#[test]
fn a_draft_cancelled_mid_draft_publishes_nothing_and_the_same_document_then_builds() {
    use silico_core::recompute::RunOutcome;
    let engine = bottom_engine();
    let hold = engine.kernel().hold(drafting);
    let run = engine.start(super::pattern_docs::checked(&about_bottom("5")));
    wait_for(engine.kernel(), drafting);
    engine.cancel();
    assert!(matches!(
        run.wait_timeout(WAIT),
        Ok(Ok(RunOutcome::Superseded))
    ));
    hold.release();
    let model = published(&engine, &about_bottom("5"));
    assert!(
        matches!(
            model.outcome(&id("d0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("d0000001"))
    );
    assert_eq!(model.drafted(&id("d0000001")).map(<[u32]>::len), Some(4));
}
