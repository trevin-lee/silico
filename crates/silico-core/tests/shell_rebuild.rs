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
        "the shell removes every face of p0000001's solid (6), leaving none to make a wall of"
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
                "the shell can't make a wall 3 mm thick inside {left} (its offset lies 1.25 mm from it): the thickness passes the face's curvature"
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
            "the shell offsets no face of p0000001's solid: OCCT gave it back unchanged".to_owned(),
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

#[test]
fn a_kept_refusal_is_worded_true_for_the_shell_asking_now() {
    // The review's robustness finding (proved failing at 36fdd2ee): a shell's refusal is kept
    // with its step's result, by its key, which holds the base's naming key and not the
    // shell's own ID; a shell removed and added again under another ID takes the kept
    // refusal, so its words mustn't name the first one. They say "the shell", and the
    // error's feature names the one asking now.
    let faces = [
        TOP.to_owned(),
        "p0000001.pad.Face(M s0000001.sketch.Face1)".to_owned(),
        side("na000001"),
        side("na000002"),
        side("na000003"),
        side("na000004"),
    ];
    let faces: Vec<&str> = faces.iter().map(String::as_str).collect();
    let engine = engine();
    let first = published(&engine, &cube_shell(&faces, "2", "inside", "arc"));
    assert_eq!(failed(&first, "h0000001").feature(), Some("h0000001"));
    let again = with(
        block(20.0, "20"),
        &[shell("h0000002", "p0000001", &faces, "2", "inside", "arc")],
    );
    let error = failed(&published(&engine, &again), "h0000002");
    assert_eq!(error.feature(), Some("h0000002"));
    assert_eq!(
        error.message(),
        "the shell removes every face of p0000001's solid (6), leaving none to make a wall of"
    );
    // The kept refusal, not asked again: the kernel saw one thick solid.
    assert_eq!(thick_solids(engine.kernel()).len(), 1);
}

#[test]
fn an_outward_shells_offset_off_its_face_says_outside_and_suggests_inside() {
    // The side is the thickness's sign, read at the rebuild (the review's tests finding):
    // outward, the words say outside and suggest inside, the thickness unsigned.
    let left = side("na000004");
    let number = face_number(
        &published(&engine(), &cube_shell(&[TOP], "2", "inside", "arc")),
        "p0000001",
        &left,
    );
    let engine = engine();
    engine.kernel().refuse_as_worker(move |op| {
        matches!(op, Op::ThickSolid { .. }).then(|| {
            Failure::new(Refusal::OffsetsOff {
                offsets: vec![FaceOffset {
                    face: number,
                    distance: 0.5,
                }],
                thickness: 3.0,
            })
        })
    });
    let error = failed(
        &published(&engine, &cube_shell(&[TOP], "3", "outside", "arc")),
        "h0000001",
    );
    assert_eq!(
        error.message(),
        format!(
            "the shell can't make a wall 3 mm thick outside {left} (its offset lies 0.5 mm from it): the thickness passes the face's curvature"
        )
    );
    assert_eq!(
        error.suggestion(),
        Some(
            "make the wall thinner than the face's smallest radius of curvature on the side it's thickened to, or set direction to inside"
        )
    );
    assert_eq!(thick_solids(engine.kernel())[0].1, 3.0);
}

#[test]
fn two_names_of_one_face_remove_it_once() {
    // A fuse whose history keeps the tool's Face1 as the base's Face1 (one face, two names,
    // as `adversarial_selection.rs` forges it): a shell naming both asks the kernel for the
    // face once, so OCCT isn't refused a face listed twice (the review's tests finding).
    let kept = |n: u32| silico_protocol::ElementFate {
        kept: Some(n),
        ..silico_protocol::ElementFate::default()
    };
    let mut tool_faces = vec![silico_protocol::ElementFate::default(); 6];
    tool_faces[0] = kept(1);
    let history = silico_protocol::History {
        inputs: vec![
            silico_protocol::InputHistory {
                faces: (1..=6).map(kept).collect(),
                edges: (1..=12).map(kept).collect(),
                vertices: (1..=8).map(kept).collect(),
            },
            silico_protocol::InputHistory {
                faces: tool_faces,
                edges: vec![silico_protocol::ElementFate::default(); 12],
                vertices: vec![silico_protocol::ElementFate::default(); 8],
            },
        ],
        result: silico_protocol::ElementCounts {
            faces: 6,
            edges: 12,
            vertices: 8,
            solids: 1,
        },
        ends: Default::default(),
        topology: silico_protocol::Topology {
            face_edges: vec![vec![]; 6],
            outer_edges: vec![vec![]; 6],
            edge_vertices: vec![vec![]; 12],
            solid_faces: vec![(1..=6).collect()],
        },
        cells: Vec::new(),
    };
    history.validate(2).unwrap();
    let engine = engine();
    engine.kernel().answer_instead(move |op| match op {
        Op::Boolean {
            op: silico_protocol::BooleanOp::Fuse,
            base,
            ..
        } => {
            let shape = FakeKernel::resized(base, 1.0)?;
            Some(silico_protocol::Reply::Built(silico_protocol::BuiltData {
                shape,
                history: history.clone(),
            }))
        }
        _ => None,
    });
    let features = vec![
        super::sweeps::box_at("aaaaaaaa", [0.0, 0.0, 0.0], 10.0, 10.0, 10.0),
        super::sweeps::box_at("bbbbbbbb", [5.0, 0.0, 0.0], 10.0, 10.0, 10.0),
        r#"{"id": "f0000001", "type": "fuse", "v": 1, "name": "Fuse", "base": "aaaaaaaa", "tool": "bbbbbbbb"}"#.to_owned(),
        shell(
            "h0000001",
            "f0000001",
            &["aaaaaaaa.box.Face1", "bbbbbbbb.box.Face1"],
            "1",
            "inside",
            "arc",
        ),
    ];
    let model = published(&engine, &features);
    assert!(
        matches!(
            model.outcome(&id("h0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("h0000001"))
    );
    assert_eq!(
        thick_solids(engine.kernel()),
        [(vec![1], -1.0, ThickJoin::Arc)]
    );
}

#[test]
fn a_shells_base_is_rewired_when_a_feature_before_it_comes_or_goes() {
    // A shell's `base` is its chain's link (the review's tests finding): a fillet between
    // the pad and the shell removed, the shell takes the pad; a pocket inserted before the
    // shell, the shell takes the pocket. Each rewiring listed.
    let fillet = r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "p0000001", "edges": ["p0000001.pad.Edge(M s0000001.sketch.Edge.na000001)"], "radius": 1}"#;
    let features = with(
        block(20.0, "20"),
        &[
            fillet.to_owned(),
            shell("h0000001", "f0000001", &[TOP], "2", "inside", "arc"),
        ],
    );
    let checked = checked(&features);
    let removed = silico_core::document::chain::remove(&checked, &id("f0000001")).unwrap();
    let shell_of = |document: &silico_core::document::Document| {
        document
            .features
            .iter()
            .find(|f| f.id == id("h0000001"))
            .unwrap()
            .operation
            .base()
            .cloned()
    };
    assert_eq!(shell_of(&removed.document), Some(id("p0000001")));
    assert_eq!(removed.rewired.len(), 1);
    let rewired = &removed.rewired[0];
    assert_eq!(
        (rewired.feature.as_str(), rewired.field),
        ("h0000001", "base")
    );
    assert_eq!(
        (rewired.from.as_ref(), rewired.to.as_ref()),
        (Some(&id("f0000001")), Some(&id("p0000001")))
    );
    // A pocket inserted before the shell, on the fillet: the shell builds on the pocket.
    let pocket = silico_core::document::read(
        super::pattern_docs::document(&[
            super::sweeps::circles("s0000002", "xy", &[([10.0, 10.0], 2.0)]),
            super::sweeps::pocket(
                "q0000001",
                "f0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 1, "reversed": true}"#,
            ),
        ])
        .as_bytes(),
    )
    .unwrap()
    .features;
    let with_sketch =
        silico_core::document::chain::insert(&checked, pocket[0].clone(), Some(&id("h0000001")))
            .unwrap();
    let inserted = silico_core::document::chain::insert(
        &silico_core::document::Checked::new(with_sketch.document).unwrap(),
        pocket[1].clone(),
        Some(&id("h0000001")),
    )
    .unwrap();
    assert_eq!(shell_of(&inserted.document), Some(id("q0000001")));
    assert_eq!(inserted.rewired.len(), 1);
    assert_eq!(inserted.rewired[0].feature, id("h0000001"));
}

#[test]
fn removing_a_feature_a_shell_names_suggests_its_faces() {
    // A shell storing a name of a feature before its base is that feature's child by its
    // names: removing that feature is refused, and what to do names the shell's `faces`,
    // not a fillet's `edges` (the review's robustness finding).
    let features = with(
        block(20.0, "20"),
        &[
            super::sweeps::circles("s0000002", "xy", &[([10.0, 10.0], 2.0)]),
            super::sweeps::pocket(
                "q0000001",
                "p0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 1, "reversed": true}"#,
            ),
            shell("h0000001", "q0000001", &[TOP], "2", "inside", "arc"),
        ],
    );
    let checked = checked(&features);
    let refused = silico_core::document::chain::remove(&checked, &id("p0000001")).unwrap_err();
    assert!(
        refused.suggestion().is_some_and(|s| s.contains("h0000001")
            && s.contains("set its faces to names of other features' elements")),
        "{refused:?}"
    );
}

#[test]
fn the_outline_writes_a_shells_values_and_a_line_for_each_face() {
    // `silico show` and `git diff`'s textconv (the review's tests finding): the shell's
    // values in the file's words, then each face it removes, quoted, in order.
    let features = cube_shell(&[TOP, &side("na000001")], "2.5", "outside", "intersection");
    let outline = silico_core::command::outline(checked(&features).document());
    let lines: Vec<&str> = outline
        .lines()
        .skip_while(|line| !line.starts_with("h0000001"))
        .take(3)
        .collect();
    assert_eq!(
        lines,
        [
            r#"h0000001 "Shell" shell base p0000001, thickness 2.5, direction outside, join intersection"#,
            r#"  face "p0000001.pad.Face(G s0000001.sketch.Face1)""#,
            r#"  face "p0000001.pad.Face(G s0000001.sketch.Edge.na000001)""#,
        ]
    );
}

#[test]
fn a_face_name_that_doesnt_read_is_refused_saying_how_to_name_a_face_to_remove() {
    // The gate's advice for a shell's face (`faces.N`) that isn't a name: a face's, of the
    // base's solid, never an edge's or a sketch's plane face's (the mutants run's miss).
    let text =
        super::pattern_docs::document(&cube_shell(&["p0000001.pad.Face("], "2", "inside", "arc"));
    let invalid =
        silico_core::document::validate(&silico_core::document::read(text.as_bytes()).unwrap())
            .unwrap_err();
    assert_eq!(invalid.total(), 1);
    let error = &invalid.errors()[0];
    assert_eq!(error.parameter(), Some("faces.0"));
    assert_eq!(
        error.suggestion(),
        Some(
            "write the face's name as Silico names it (feature.type.Face(...)), of the face of the base's solid to remove"
        )
    );
}
