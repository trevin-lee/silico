//! M6.10 on the fake kernel: a shell's step (docs/ports/shell.md, §7). What it asks of the
//! kernel (its faces found by name, numbered in its base's solid, its thickness signed by its
//! side, its join), its key (the side and the join each another step, the faces' order
//! none), its broken references, the kernel's refusals worded as the shell's, its faces named
//! by the base's map, and a hang kept for the session, as a pattern's copies step keeps one.
//! The fake's thick solid keeps each face and offsets it, so its names are §3's shape; the
//! real kernel's are pinned on its recorded histories (naming_scheme.rs) and in
//! silico-kernel's tests.

use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::document::FeatureId;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{ElementKind, Op, ThickJoin};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_protocol::{FaceOffset, Failure, OffsetStatus, Refusal};

use super::pattern_docs::{checked, map, names, with};
use super::shells::{TOP, block, shell, side};

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// Every thick solid the kernel was sent, in order: its faces, thickness, and join.
fn thick_solids(kernel: &FakeKernel) -> Vec<(Vec<u32>, f64, ThickJoin)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::ThickSolid {
                faces,
                thickness,
                join,
                ..
            } => Some((faces, thickness, join)),
            _ => None,
        })
        .collect()
}

/// The 20 mm cube padded from a square, shelled by `h0000001` as `faces`, `thickness`,
/// `direction`, `join` say.
fn cube_shell(faces: &[&str], thickness: &str, direction: &str, join: &str) -> Vec<String> {
    with(
        block(20.0, "20"),
        &[shell(
            "h0000001", "p0000001", faces, thickness, direction, join,
        )],
    )
}

/// The number of `name`'s face in feature `feature`'s solid.
fn face_number(model: &Model, feature: &str, name: &str) -> u32 {
    let map = map(model, feature);
    map.iter()
        .find(|(element, names)| {
            element.kind == ElementKind::Face && names.iter().any(|n| n.to_string() == name)
        })
        .map(|(element, _)| element.index)
        .unwrap_or_else(|| panic!("no {name} in {feature}"))
}

/// A feature's failure.
fn failed(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

#[test]
fn a_shell_asks_the_kernel_for_its_faces_by_number_its_thickness_signed_by_its_side_and_its_join() {
    for (direction, join, signed, thick) in [
        ("inside", "arc", -2.0, ThickJoin::Arc),
        ("outside", "intersection", 2.0, ThickJoin::Intersection),
        ("inside", "intersection", -2.0, ThickJoin::Intersection),
        ("outside", "arc", 2.0, ThickJoin::Arc),
    ] {
        let engine = engine();
        let model = published(&engine, &cube_shell(&[TOP], "2", direction, join));
        assert!(
            matches!(
                model.outcome(&id("h0000001")),
                Some(FeatureOutcome::Built { .. })
            ),
            "{direction} {join}: {:?}",
            model.outcome(&id("h0000001"))
        );
        let top = face_number(&model, "p0000001", TOP);
        assert_eq!(
            thick_solids(engine.kernel()),
            [(vec![top], signed, thick)],
            "{direction} {join}"
        );
    }
}

#[test]
fn faces_written_in_either_order_ask_the_same_request_and_name_alike() {
    // The kernel takes the faces in increasing order, so the order written changes no
    // request and no name (docs/ports/shell.md, §7).
    let (one, two) = (TOP.to_owned(), side("na000001"));
    let engine_a = engine();
    let a = published(&engine_a, &cube_shell(&[&one, &two], "2", "inside", "arc"));
    let engine_b = engine();
    let b = published(&engine_b, &cube_shell(&[&two, &one], "2", "inside", "arc"));
    let (asked_a, asked_b) = (
        thick_solids(engine_a.kernel()),
        thick_solids(engine_b.kernel()),
    );
    assert_eq!(asked_a, asked_b);
    assert_eq!(asked_a.len(), 1);
    let faces = &asked_a[0].0;
    assert_eq!(faces.len(), 2);
    assert!(faces.windows(2).all(|w| w[0] < w[1]), "{faces:?}");
    assert_eq!(names(&map(&a, "h0000001")), names(&map(&b, "h0000001")));
}

#[test]
fn a_shells_names_keep_its_bases_and_name_each_offset_from_its_face() {
    // §3: the shell bites its base, so a kept face keeps its name; the removed top is
    // modified one from one into the rim, which keeps the top's name (N7); each other face
    // generates its offset, named from it under the shell's type word.
    let model = published(&engine(), &cube_shell(&[TOP], "2", "inside", "arc"));
    let shelled: Vec<String> = names(&map(&model, "h0000001"))
        .into_iter()
        .filter(|(kind, _)| *kind == ElementKind::Face)
        .map(|(_, name)| name)
        .collect();
    let pad: Vec<String> = names(&map(&model, "p0000001"))
        .into_iter()
        .filter(|(kind, _)| *kind == ElementKind::Face)
        .map(|(_, name)| name)
        .collect();
    assert_eq!(pad.len(), 6);
    for face in &pad {
        assert!(shelled.contains(face), "{face} kept: {shelled:?}");
        if face != TOP {
            let offset = format!("h0000001.shell.Face(G {face})");
            assert!(shelled.contains(&offset), "{offset}: {shelled:?}");
        }
    }
    // The top's offset is none: it's removed.
    assert!(!shelled.contains(&format!("h0000001.shell.Face(G {TOP})")));
    assert_eq!(shelled.len(), 11);
}

#[test]
fn the_side_and_the_join_each_make_another_step_and_the_thickness_another_kernel_request() {
    // One engine, four documents differing in one value each: each is a step of its own,
    // asked of the kernel once, never the one before's result taken for it; the last again
    // is its own step, kept.
    let engine = engine();
    for (thickness, direction, join) in [
        ("2", "inside", "arc"),
        ("2", "outside", "arc"),
        ("2", "inside", "intersection"),
        ("3", "inside", "arc"),
        ("3", "inside", "arc"),
    ] {
        published(&engine, &cube_shell(&[TOP], thickness, direction, join));
    }
    let asked = thick_solids(engine.kernel());
    assert_eq!(
        asked.iter().map(|(_, t, j)| (*t, *j)).collect::<Vec<_>>(),
        [
            (-2.0, ThickJoin::Arc),
            (2.0, ThickJoin::Arc),
            (-2.0, ThickJoin::Intersection),
            (-3.0, ThickJoin::Arc),
        ],
        "the last, asked again, is its step, kept"
    );
}

#[test]
fn a_face_the_base_hasnt_is_reference_broken_with_candidates_and_the_kernel_isnt_asked() {
    // A face generated from two of the square's sides, which no face is, and a side the
    // square never had (na000009): every broken face at once, each at its field's path. The
    // first's candidates are the pad's faces made from either side; the second shares
    // nothing with any face, so it has none. Never one taken for it.
    let gone =
        "p0000001.pad.Face(G s0000001.sketch.Edge.na000001, G s0000001.sketch.Edge.na000002)";
    let also = side("na000009");
    let engine = engine();
    let model = published(
        &engine,
        &cube_shell(&[TOP, gone, &also], "2", "inside", "arc"),
    );
    let Some(FeatureOutcome::Broken { errors, total }) = model.outcome(&id("h0000001")) else {
        panic!("{:?}", model.outcome(&id("h0000001")));
    };
    assert_eq!(*total, 2);
    assert_eq!(errors.len(), 2);
    for (error, (parameter, name)) in errors
        .iter()
        .zip([("faces.1", gone), ("faces.2", also.as_str())])
    {
        assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
        assert_eq!(error.feature(), Some("h0000001"));
        assert_eq!(error.parameter(), Some(parameter));
        assert_eq!(error.elements(), [name]);
    }
    assert_eq!(
        errors[0].candidates(),
        [side("na000001"), side("na000002")],
        "{:?}",
        errors[0]
    );
    assert!(errors[1].candidates().is_empty(), "{:?}", errors[1]);
    assert!(thick_solids(engine.kernel()).is_empty());
}

#[test]
fn an_edges_name_where_a_face_goes_is_refused_at_the_gate() {
    // The gate reads each face's name, and an edge's isn't one: refused before any rebuild.
    let edge = "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)";
    let text = super::pattern_docs::document(&cube_shell(&[edge], "2", "inside", "arc"));
    let invalid =
        silico_core::document::validate(&silico_core::document::read(text.as_bytes()).unwrap())
            .unwrap_err();
    assert_eq!(invalid.total(), 1);
    let error = &invalid.errors()[0];
    assert_eq!(error.parameter(), Some("faces.0"));
    // The name as written, cut short at 40 characters, as every error shows one.
    assert_eq!(
        error.message(),
        "faces.0, \"p0000001.pad.Edge(G s0000001.sketch.Vert\"…, names an edge, not a face"
    );
}

#[test]
fn every_face_removed_is_the_shells_refusal_with_its_words() {
    // The fake refuses as the kernel does before OCCT (`thick_solid_refusal`): the shell
    // words it.
    let faces = [
        TOP.to_owned(),
        "p0000001.pad.Face(M s0000001.sketch.Face1)".to_owned(),
        side("na000001"),
        side("na000002"),
        side("na000003"),
        side("na000004"),
    ];
    let faces: Vec<&str> = faces.iter().map(String::as_str).collect();
    let model = published(&engine(), &cube_shell(&faces, "2", "inside", "arc"));
    let error = failed(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(
        error.message(),
        "shell h0000001 removes every face of p0000001's solid (6), leaving none to make a wall of"
    );
    assert_eq!(error.parameter(), Some("faces"));
    assert_eq!(
        error.suggestion(),
        Some("keep at least one face of the solid")
    );
}

#[test]
fn the_kernels_refusals_are_worded_as_the_shells_its_faces_named_by_the_bases_map() {
    // The kernel's refusals as a worker says them, through the fake: an offset off its face
    // named by the face's name in the pad's solid, not its number; OCCT's offset stopped;
    // and no face offset.
    let names = published(&engine(), &cube_shell(&[TOP], "2", "inside", "arc"));
    let left = side("na000004");
    let number = face_number(&names, "p0000001", &left);
    for (refusal, code, message, parameter, elements) in [
        (
            Refusal::OffsetsOff {
                offsets: vec![FaceOffset {
                    face: number,
                    distance: 1.25,
                }],
                thickness: 3.0,
            },
            ErrorCode::KernelFailed,
            format!(
                "shell h0000001 can't make a wall 3 mm thick inside {left} (its offset lies 1.25 mm from it): the thickness passes the face's curvature"
            ),
            Some("thickness"),
            vec![left.clone()],
        ),
        (
            Refusal::OffsetNotDone {
                status: OffsetStatus::UnknownError,
            },
            ErrorCode::KernelFailed,
            "the kernel couldn't shell p0000001's solid: OCCT's offset stopped (UnknownError)"
                .to_owned(),
            None,
            Vec::new(),
        ),
        (
            Refusal::NothingOffset,
            ErrorCode::KernelFailed,
            "shell h0000001 offsets no face of p0000001's solid: OCCT gave it back unchanged"
                .to_owned(),
            None,
            Vec::new(),
        ),
    ] {
        let engine = engine();
        let said = refusal.clone();
        engine.kernel().refuse_as_worker(move |op| {
            matches!(op, Op::ThickSolid { .. }).then(|| Failure::new(said.clone()))
        });
        let model = published(&engine, &cube_shell(&[TOP], "3", "inside", "arc"));
        let error = failed(&model, "h0000001");
        assert_eq!(error.code(), code, "{error:?}");
        assert_eq!(error.message(), message);
        assert_eq!(error.feature(), Some("h0000001"));
        assert_eq!(error.parameter(), parameter, "{error:?}");
        assert_eq!(error.elements(), elements, "{error:?}");
    }
}

#[test]
fn a_shell_step_that_hangs_is_kept_for_the_session_until_check_with_fresh() {
    // OCCT's intersection join at exactly a fillet's radius never returns (docs/ports/
    // shell.md, §2): the worker's time limit ends it, and the session keeps the hang, as a
    // pattern's copies step keeps one, rather than wait again at every rebuild.
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::ThickSolid { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let features = cube_shell(&[TOP], "3", "inside", "intersection");
    for _ in 0..2 {
        let model = published(&engine, &features);
        let error = failed(&model, "h0000001");
        assert_eq!(error.code(), ErrorCode::WorkerTimeout);
        assert_eq!(
            error.suggestion(),
            Some(
                "check with fresh (silico check --fresh) to ask the kernel again; if the shell hangs again, try the arc join, or a thickness other than a fillet's radius"
            )
        );
    }
    // Asked once: the second rebuild took the hang kept.
    assert_eq!(thick_solids(engine.kernel()).len(), 1);
    // `check` with `fresh` asks again.
    let fresh = match engine
        .start_fresh(checked(&features))
        .wait_timeout(Duration::from_secs(60))
    {
        Ok(Ok(RunOutcome::Published(model))) => model,
        _ => panic!("not published"),
    };
    assert_eq!(failed(&fresh, "h0000001").code(), ErrorCode::WorkerTimeout);
    assert_eq!(thick_solids(engine.kernel()).len(), 2);
}

#[test]
fn a_shell_step_that_fails_otherwise_isnt_kept_as_a_hang() {
    // A crash is asked again at the next rebuild: only a hang is kept for the session.
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::ThickSolid { .. })
            .then(|| silico_core::Error::new(ErrorCode::WorkerCrashed, "the kernel worker crashed"))
    });
    let features = cube_shell(&[TOP], "3", "inside", "intersection");
    for _ in 0..2 {
        let model = published(&engine, &features);
        assert_eq!(failed(&model, "h0000001").code(), ErrorCode::WorkerCrashed);
    }
    assert_eq!(thick_solids(engine.kernel()).len(), 2);
}

#[test]
fn a_shell_is_a_child_of_its_base_in_suppression_and_removal() {
    // docs/ports/shell.md, §7: a shell is its base's child, as a fillet is. Suppressing the
    // pad suppresses the shell built on it (its base, and the maker of every face it
    // names); removing the shell links what was built on it to the pad.
    let features = with(
        cube_shell(&[TOP], "2", "inside", "arc"),
        &[
            super::sweeps::circles("s0000002", "xy", &[([10.0, 10.0], 2.0)]),
            super::sweeps::pocket(
                "q0000001",
                "h0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 1, "reversed": true}"#,
            ),
        ],
    );
    let checked = checked(&features);
    let suppressed =
        silico_core::document::suppression::suppress(&checked, &id("p0000001")).unwrap();
    let ids: Vec<&str> = suppressed
        .suppressed
        .iter()
        .map(FeatureId::as_str)
        .collect();
    assert_eq!(ids, ["p0000001", "h0000001", "q0000001"]);
    let removed = silico_core::document::chain::remove(&checked, &id("h0000001")).unwrap();
    let pocket = removed
        .document
        .features
        .iter()
        .find(|f| f.id == id("q0000001"))
        .unwrap();
    assert_eq!(pocket.operation.base(), Some(&id("p0000001")));
    assert_eq!(removed.rewired.len(), 1, "{:?}", removed.rewired);
}
