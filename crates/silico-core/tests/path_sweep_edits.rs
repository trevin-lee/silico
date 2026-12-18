//! A sweep's path sketch edited through a state that isn't one chain (docs/ports/sweep.md,
//! section 7, the gate's table): the edit is taken and the sweep fails at its rebuild,
//! naming the path's curves, while the rest of the document rebuilds, as a pad's profile
//! sketch edited open is, and as SolidWorks and FreeCAD keep the sketch edit and fail the
//! sweep. (Before M6.S4's review the gate refused such a path, so no edit could pass
//! through one, and a file holding one rebuilt nothing: the architecture review's proof.)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::sync::Arc;

use silico_core::ErrorCode;
use silico_core::cache::Cache;
use silico_core::command::{CheckModel, NewMembers, Revision, SessionId, Sessions};
use silico_core::document::json::read;
use silico_core::document::{FeatureId, Reference};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::FeatureOutcome;
use silico_core::sketch::SketchSolver;

use super::path_sweeps::{line, path_sweep, point};
use super::sessions::answer;
use super::sweeps::{box_at, rectangle, sketch_of};

fn s1() -> SessionId {
    SessionId::parse("s1").unwrap()
}

fn opened(text: &str) -> (tempfile::TempDir, Sessions<Arc<FakeKernel>>) {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let solver = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        kernel,
        move |cache: &Path| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("part.silico");
    std::fs::write(&path, text).unwrap();
    answer(sessions.open(&path, false)).session.unwrap();
    (dir, sessions)
}

/// A square profile on XY swept along sketch s0000002 on XZ, three lines up Z from the
/// origin, `nb000002` the middle one unless `gap`; and a block apart, b0000001.
fn part(gap: bool) -> String {
    let mut lines = vec![line("nb000001", "pb000001", "pb000002")];
    if !gap {
        lines.push(line("nb000002", "pb000002", "pb000003"));
    }
    lines.push(line("nb000003", "pb000003", "pb000004"));
    let path = sketch_of(
        "s0000002",
        "xz",
        &[
            point("pb000001", 0.0, 0.0),
            point("pb000002", 0.0, 10.0),
            point("pb000003", 0.0, 20.0),
            point("pb000004", 0.0, 30.0),
        ],
        &lines,
        &[],
        &[],
    );
    let features = [
        rectangle("s0000001", "xy", [-1.0, -1.0], 2.0, 2.0),
        path,
        path_sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
        box_at("b0000001", [50.0, 50.0, 0.0], 10.0, 10.0, 10.0),
    ];
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "features": [{}]}}"#,
        features.join(", ")
    )
}

/// The session's model checked: the sweep its one problem, refused at `path` for the path's
/// two pieces, each curve named in the path's sketch (worked from `part(true)`'s text: the
/// pieces nb000001 and nb000003, by their curves in ID order); the block built.
#[track_caller]
fn assert_the_sweep_fails_and_the_block_builds(sessions: &Sessions<Arc<FakeKernel>>) {
    assert_the_sweep_fails_in_pieces_and_the_block_builds(
        sessions,
        &[
            "s0000002.sketch.Edge.nb000001",
            "s0000002.sketch.Edge.nb000003",
        ],
        "the path is in 2 pieces (line nb000001; line nb000003)",
    );
}

/// The session's model checked: the sweep its one problem, refused at `path` for its
/// pieces, naming `elements` and its cause starting `cause`; the block built.
#[track_caller]
fn assert_the_sweep_fails_in_pieces_and_the_block_builds(
    sessions: &Sessions<Arc<FakeKernel>>,
    elements: &[&str],
    cause: &str,
) {
    let checked = answer(sessions.check(&s1(), CheckModel::Current { fresh: false }))
        .result
        .unwrap();
    let errors = checked.problems.errors();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let error = &errors[0];
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("e0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some("path"), "{error:?}");
    assert_eq!(
        error.message(),
        "sweep e0000001 follows sketch s0000002, which makes no path (1 refusal)"
    );
    assert_eq!(error.elements(), elements);
    assert!(
        error.cause().is_some_and(|said| said.starts_with(cause)),
        "{error:?}"
    );
    let published = sessions.published(&s1()).result.unwrap();
    assert!(
        matches!(
            published
                .model
                .outcome(&FeatureId::new("b0000001").unwrap()),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        published
            .model
            .outcome(&FeatureId::new("b0000001").unwrap())
    );
}

#[test]
fn removing_a_middle_curve_of_a_sweeps_path_is_taken_and_the_sweep_fails_at_its_rebuild() {
    let (_dir, sessions) = opened(&part(false));
    let removed = answer(sessions.sketch_remove(
        &s1(),
        Revision::OPENED,
        FeatureId::new("s0000002").unwrap(),
        vec![Reference::new("nb000002").unwrap()],
    ));
    assert!(removed.result.is_ok(), "{:?}", removed.result);
    assert_the_sweep_fails_and_the_block_builds(&sessions);
}

#[test]
fn a_line_drawn_apart_from_a_sweeps_path_is_taken() {
    // The line tool's first segment, before it's joined to the chain.
    let (_dir, sessions) = opened(&part(false));
    let added = answer(
        sessions.sketch_add(
            &s1(),
            Revision::OPENED,
            FeatureId::new("s0000002").unwrap(),
            NewMembers {
                points: read(
                    format!(
                        "[{}, {}]",
                        point("pc000001", 5.0, 0.0),
                        point("pc000002", 5.0, 5.0)
                    )
                    .as_bytes(),
                )
                .unwrap(),
                lines: read(format!("[{}]", line("nc000001", "pc000001", "pc000002")).as_bytes())
                    .unwrap(),
                circles: read(b"[]").unwrap(),
                arcs: read(b"[]").unwrap(),
                constraints: read(b"[]").unwrap(),
            },
        ),
    );
    assert!(added.result.is_ok(), "{:?}", added.result);
    // Two pieces: the chain's three lines, and the line apart.
    assert_the_sweep_fails_in_pieces_and_the_block_builds(
        &sessions,
        &[
            "s0000002.sketch.Edge.nb000001",
            "s0000002.sketch.Edge.nb000002",
            "s0000002.sketch.Edge.nb000003",
            "s0000002.sketch.Edge.nc000001",
        ],
        "the path is in 2 pieces (line nb000001, line nb000002, line nb000003; line nc000001)",
    );
}

#[test]
fn a_text_with_a_gap_in_a_sweeps_path_is_taken_and_the_rest_rebuilds() {
    // replace_text, as an agent or a merge writes it.
    let (_dir, sessions) = opened(&part(false));
    let replaced = answer(sessions.replace_text(&s1(), Revision::OPENED, part(true)));
    assert!(replaced.result.is_ok(), "{:?}", replaced.result);
    assert_the_sweep_fails_and_the_block_builds(&sessions);
}

#[test]
fn a_file_edited_by_hand_with_a_gap_in_a_sweeps_path_opens_and_the_rest_rebuilds() {
    let (_dir, sessions) = opened(&part(true));
    assert_the_sweep_fails_and_the_block_builds(&sessions);
}

// --- A path sketch with no curve but construction, or none (Fable's ruling FQ1b) -------------

/// S3 (docs/ports/sweep.md, section 2): the disc r 2 on XY, s0000001, swept up the line 50
/// on XZ, s0000002 (na000001, from pa000001 at the origin to pa000002): 4π · 50 = 200π.
fn s3() -> String {
    let features = [
        super::sweeps::circles("s0000001", "xy", &[([0.0, 0.0], 2.0)]),
        sketch_of(
            "s0000002",
            "xz",
            &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 50.0)],
            &[line("na000001", "pa000001", "pa000002")],
            &[],
            &[],
        ),
        path_sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
    ];
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "features": [{}]}}"#,
        features.join(", ")
    )
}

/// The session's revision now.
fn revision_now(sessions: &Sessions<Arc<FakeKernel>>) -> Revision {
    sessions.status(&s1()).session.unwrap().revision
}

/// The session's model checked: its errors.
fn errors_now(sessions: &Sessions<Arc<FakeKernel>>) -> Vec<silico_core::Error> {
    answer(sessions.check(&s1(), CheckModel::Current { fresh: false }))
        .result
        .unwrap()
        .problems
        .errors()
        .to_vec()
}

/// The sweep's volume in the session's published model: the fake measures a sweep as its
/// profile's area times its path's length.
fn swept_volume(sessions: &Sessions<Arc<FakeKernel>>) -> f64 {
    let published = sessions.published(&s1()).result.unwrap();
    match published
        .model
        .outcome(&FeatureId::new("e0000001").unwrap())
    {
        Some(FeatureOutcome::Built { built, .. }) => built.summary().unwrap().volume,
        other => panic!("{other:?}"),
    }
}

/// The sweep its one error, failed at its rebuild for a path sketch with no curve to follow.
#[track_caller]
fn assert_the_sweep_has_no_path(sessions: &Sessions<Arc<FakeKernel>>) {
    let errors = errors_now(sessions);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let error = &errors[0];
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("e0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some("path"), "{error:?}");
    assert!(error.elements().is_empty(), "{error:?}");
    assert_eq!(
        error.message(),
        "sweep e0000001 follows sketch s0000002, which makes no path (1 refusal)"
    );
    assert_eq!(
        error.cause(),
        Some(
            "the sketch has no curves to make a path of (draw a chain of lines and arcs, or a circle, that aren't construction geometry)"
        )
    );
}

#[track_caller]
fn assert_200_pi_with_no_error(sessions: &Sessions<Arc<FakeKernel>>) {
    let errors = errors_now(sessions);
    assert!(errors.is_empty(), "{errors:#?}");
    let volume = swept_volume(sessions);
    let want = 200.0 * std::f64::consts::PI;
    assert!(
        (volume - want).abs() <= 1e-9 * want,
        "{volume} against {want}"
    );
}

#[test]
fn a_paths_only_line_made_construction_is_taken_and_made_profile_again_sweeps_200_pi() {
    let (_dir, sessions) = opened(&s3());
    // Its fingerprints written first, so a drift would be an error.
    let formatted = answer(sessions.format(&s1(), None, true));
    assert!(formatted.result.is_ok(), "{:?}", formatted.result);
    assert_200_pi_with_no_error(&sessions);
    let field = "lines.na000001.construction".to_owned();
    let set = answer(sessions.set_field(
        &s1(),
        revision_now(&sessions),
        FeatureId::new("s0000002").unwrap(),
        field.clone(),
        read(b"true").unwrap(),
    ));
    assert!(set.result.is_ok(), "{:?}", set.result);
    assert_the_sweep_has_no_path(&sessions);
    let back = answer(sessions.set_field(
        &s1(),
        revision_now(&sessions),
        FeatureId::new("s0000002").unwrap(),
        field,
        read(b"false").unwrap(),
    ));
    assert!(back.result.is_ok(), "{:?}", back.result);
    // 200π again, and no drift.
    assert_200_pi_with_no_error(&sessions);
}

#[test]
fn a_paths_only_line_removed_then_a_new_one_drawn_are_each_taken() {
    let (_dir, sessions) = opened(&s3());
    let removed = answer(sessions.sketch_remove(
        &s1(),
        revision_now(&sessions),
        FeatureId::new("s0000002").unwrap(),
        vec![Reference::new("na000001").unwrap()],
    ));
    assert!(removed.result.is_ok(), "{:?}", removed.result);
    assert_the_sweep_has_no_path(&sessions);
    // A new line up 50 from (0, 0), drawn again: the sweep is 200π once more.
    let added = answer(
        sessions.sketch_add(
            &s1(),
            revision_now(&sessions),
            FeatureId::new("s0000002").unwrap(),
            NewMembers {
                points: read(
                    format!(
                        "[{}, {}]",
                        point("pc000001", 0.0, 0.0),
                        point("pc000002", 0.0, 50.0)
                    )
                    .as_bytes(),
                )
                .unwrap(),
                lines: read(format!("[{}]", line("nc000001", "pc000001", "pc000002")).as_bytes())
                    .unwrap(),
                circles: read(b"[]").unwrap(),
                arcs: read(b"[]").unwrap(),
                constraints: read(b"[]").unwrap(),
            },
        ),
    );
    assert!(added.result.is_ok(), "{:?}", added.result);
    assert_200_pi_with_no_error(&sessions);
}
