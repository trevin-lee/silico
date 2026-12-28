//! The council's round-1 finding (proven): a feature's result check belonged to a step's
//! key, so a step shared by features alike (its key holds no ID), or had from memory or the
//! cache, was checked for the wrong feature or not at all. Each check is now the feature's,
//! decided when its outcome is, from its solid's stored measures and its base's. Its two
//! proofs, then each path (fresh, warm in memory, the disk cache) for a sketch feature's
//! no-op refusal: the same refusal, in the feature's own words, once.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::fake_rebuild::engine;
use super::model::WAIT;
use super::sweeps;

use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::{Error, ErrorCode};
use silico_protocol::{
    BooleanOp, BuiltData, ElementCounts, ElementFate, History, InputHistory, Op, Reply, Topology,
};
use sweeps::*;

fn published(engine: &Recompute<FakeKernel>, features: &[&str]) -> Arc<Model> {
    let document = checked_document(features);
    match engine.start(document).wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish"),
    }
}

const REVERSED: &str = r#"{"type": "one_side", "length": 10, "reversed": true}"#;

fn cut(id: &str, base: &str, tool: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "cut", "v": 1, "name": "C", "base": "{base}", "tool": "{tool}"}}"#
    )
}

/// The same document's pocket is refused by a fresh engine, and by one that ran an M2 cut
/// of the same step first and built it: the check runs on a result already kept, in the
/// pocket's own words, naming it. The earlier cut built because its measure failed then (a
/// worker that crashed, which isn't kept: the next rebuild measures it again), so its change
/// went unjudged (`checked`), as an M2 boolean's does unmeasured.
#[test]
fn a_pockets_check_holds_whatever_ran_before() {
    let cube_above = box_at("bbbbbbbb", [-1.0, -1.0, 1.0], 10.0, 10.0, 10.0);
    let sketch = rectangle("ssssssss", "xy", [0.0, 0.0], 4.0, 2.0);
    let pocket_doc = [
        cube_above.as_str(),
        sketch.as_str(),
        &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", TEN),
    ];
    let fresh = engine();
    let model = published(&fresh, &pocket_doc);
    let fresh_outcome = model.outcome(&id("qqqqqqqq")).cloned();
    pocket_refused(&model);

    let kernel = FakeKernel::new(2).unwrap();
    let crashing = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let crashes = Arc::clone(&crashing);
    kernel.refuse(move |op| match op {
        silico_protocol::Op::Summarize { .. }
            if crashes.load(std::sync::atomic::Ordering::SeqCst) =>
        {
            Some(silico_core::Error::new(
                silico_core::ErrorCode::WorkerCrashed,
                "the worker crashed measuring it",
            ))
        }
        _ => None,
    });
    let warm = Recompute::new(kernel).with_sketches(FakeSketches::new());
    let first = published(
        &warm,
        &[
            &cube_above,
            &sketch,
            &pad("pppppppp", None, "ssssssss", REVERSED),
            &cut("cccccccc", "bbbbbbbb", "pppppppp"),
        ],
    );
    assert!(
        matches!(
            first.outcome(&id("cccccccc")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        first.features()
    );
    crashing.store(false, std::sync::atomic::Ordering::SeqCst);
    let model = published(&warm, &pocket_doc);
    let warm_outcome = model.outcome(&id("qqqqqqqq")).cloned();
    assert_eq!(
        warm_outcome, fresh_outcome,
        "same document, fresh engine and warm"
    );
    pocket_refused(&model);
}

/// That `model`'s pocket `qqqqqqqq` is refused, removing nothing from its cube, naming
/// itself.
fn pocket_refused(model: &Model) {
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("qqqqqqqq")) else {
        panic!("{:?}", model.outcome(&id("qqqqqqqq")));
    };
    assert_eq!(error.feature(), Some("qqqqqqqq"), "{error:?}");
    assert!(
        error
            .message()
            .starts_with("pocket qqqqqqqq leaves its base bbbbbbbb no smaller"),
        "{error:?}"
    );
}

/// An M2 cut whose measure fails builds, its change unjudged, whatever a pocket elsewhere in
/// the document sharing its step comes to: the pocket fails in its own name, unmeasured.
#[test]
fn an_m2_cut_isnt_refused_by_an_unrelated_pockets_check() {
    let kernel = FakeKernel::new(2).unwrap();
    kernel.refuse(|op| match op {
        silico_protocol::Op::Summarize { shape } => {
            let made = FakeKernel::describe(shape)?;
            (made.starts_with("cut(") && made.matches("cut(").count() == 1).then(|| {
                silico_core::Error::new(
                    silico_core::ErrorCode::KernelFailed,
                    "the cut couldn't be measured",
                )
            })
        }
        _ => None,
    });
    let engine = Recompute::new(kernel).with_sketches(FakeSketches::new());
    let cube_above = box_at("bbbbbbbb", [-1.0, -1.0, 1.0], 10.0, 10.0, 10.0);
    let cube_twin = box_at("dddddddd", [-1.0, -1.0, 1.0], 10.0, 10.0, 10.0);
    let sketch = rectangle("ssssssss", "xy", [0.0, 0.0], 4.0, 2.0);
    let with_pocket = published(
        &engine,
        &[
            &cube_above,
            &cube_twin,
            &sketch,
            &pad("pppppppp", None, "ssssssss", REVERSED),
            &cut("cccccccc", "bbbbbbbb", "pppppppp"),
            &pocket("qqqqqqqq", "dddddddd", "ssssssss", TEN),
        ],
    );
    let outcome = with_pocket.outcome(&id("cccccccc")).cloned();
    assert!(
        matches!(outcome, Some(FeatureOutcome::Built { .. })),
        "{outcome:?}"
    );
    let Some(FeatureOutcome::Failed(error)) = with_pocket.outcome(&id("qqqqqqqq")) else {
        panic!("{:?}", with_pocket.outcome(&id("qqqqqqqq")));
    };
    assert_eq!(error.feature(), Some("qqqqqqqq"), "{error:?}");
    assert!(
        error.message().contains("the cut couldn't be measured"),
        "{error:?}"
    );
}

/// That the M2 cut of the proofs, removing nothing, is refused in a cut's words, naming
/// itself, never a pocket's.
fn cut_refused_in_its_own_words(model: &Model) {
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("cccccccc")) else {
        panic!("{:?}", model.outcome(&id("cccccccc")));
    };
    assert_eq!(error.feature(), Some("cccccccc"), "{error:?}");
    assert!(
        error
            .message()
            .starts_with("cut cccccccc leaves its base bbbbbbbb no smaller"),
        "{error:?}"
    );
}

/// An M2 cut that removes nothing is refused in its own words, alone and where a pocket
/// elsewhere in the document shares its step and is refused in its.
#[test]
fn an_m2_cut_sharing_a_pockets_step_is_refused_in_its_own_words() {
    let cube_above = box_at("bbbbbbbb", [-1.0, -1.0, 1.0], 10.0, 10.0, 10.0);
    let cube_twin = box_at("dddddddd", [-1.0, -1.0, 1.0], 10.0, 10.0, 10.0);
    let sketch = rectangle("ssssssss", "xy", [0.0, 0.0], 4.0, 2.0);
    let alone = published(
        &engine(),
        &[
            &cube_above,
            &sketch,
            &pad("pppppppp", None, "ssssssss", REVERSED),
            &cut("cccccccc", "bbbbbbbb", "pppppppp"),
        ],
    );
    cut_refused_in_its_own_words(&alone);
    let with_pocket = published(
        &engine(),
        &[
            &cube_above,
            &cube_twin,
            &sketch,
            &pad("pppppppp", None, "ssssssss", REVERSED),
            &cut("cccccccc", "bbbbbbbb", "pppppppp"),
            &pocket("qqqqqqqq", "dddddddd", "ssssssss", TEN),
        ],
    );
    cut_refused_in_its_own_words(&with_pocket);
    // The pocket sharing the cut's step is refused in its own words, removing nothing.
    let Some(FeatureOutcome::Failed(error)) = with_pocket.outcome(&id("qqqqqqqq")) else {
        panic!("{:?}", with_pocket.outcome(&id("qqqqqqqq")));
    };
    assert!(
        error
            .message()
            .starts_with("pocket qqqqqqqq leaves its base dddddddd no smaller"),
        "{error:?}"
    );
}

/// The pocket of the proofs, missing its cube: refused, its error said once, naming it.
fn refused_once(model: &Model) -> String {
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("qqqqqqqq")) else {
        panic!("{:?}", model.outcome(&id("qqqqqqqq")));
    };
    assert_eq!(error.feature(), Some("qqqqqqqq"));
    assert!(
        error
            .message()
            .starts_with("pocket qqqqqqqq leaves its base bbbbbbbb no smaller"),
        "{}",
        error.message()
    );
    assert_eq!(
        model.errors().count(),
        1,
        "{:?}",
        model.errors().collect::<Vec<_>>()
    );
    error.message().to_owned()
}

#[test]
fn a_pockets_no_op_refusal_is_the_same_fresh_warm_and_from_the_cache() {
    let cube_above = box_at("bbbbbbbb", [-1.0, -1.0, 1.0], 10.0, 10.0, 10.0);
    let sketch = rectangle("ssssssss", "xy", [0.0, 0.0], 4.0, 2.0);
    let document = [
        cube_above.as_str(),
        sketch.as_str(),
        &pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", TEN),
    ];
    // The cache and its secret beside it (not in it, as a user's is), removed however the
    // test ends.
    let temp = tempfile::Builder::new()
        .prefix("silico-shared-checks-")
        .tempdir()
        .unwrap();
    let dir = temp.path().join("cache");
    let secret = temp.path().join("secret");
    let session = || {
        Recompute::with_cache(
            FakeKernel::new(2).unwrap(),
            Cache::with_secret(&dir, &secret),
        )
        .with_sketches(FakeSketches::new())
    };
    // Fresh: everything made.
    let first = session();
    let fresh = refused_once(&published(&first, &document));
    // Warm: every step kept in memory, nothing asked again.
    let calls = first.kernel().calls().len();
    assert_eq!(refused_once(&published(&first, &document)), fresh);
    assert_eq!(first.kernel().calls().len(), calls);
    drop(first);
    // From the disk cache: a new session, every step read back, no kernel call.
    let second = session();
    assert_eq!(refused_once(&published(&second, &document)), fresh);
    assert_eq!(second.kernel().calls(), []);
}

/// A 10 mm cube cut by a box, as OCCT gets two bored rings wrong (docs/ports/booleans.md,
/// Known wrong results): 0.003 mm³ less than the cube, the cube's own faces and none of the
/// box's.
fn no_face_of_the_tool(op: &Op) -> Option<Reply> {
    let Op::Boolean {
        op: BooleanOp::Cut,
        base,
        ..
    } = op
    else {
        return None;
    };
    let kept = |count: u32| -> Vec<ElementFate> {
        let fate = |n| ElementFate {
            kept: Some(n),
            ..ElementFate::default()
        };
        (1..=count).map(fate).collect()
    };
    let gone = |count| vec![ElementFate::default(); count];
    let history = History {
        inputs: vec![
            InputHistory {
                faces: kept(6),
                edges: kept(12),
                vertices: kept(8),
            },
            InputHistory {
                faces: gone(6),
                edges: gone(12),
                vertices: gone(8),
            },
        ],
        result: ElementCounts {
            faces: 6,
            edges: 12,
            vertices: 8,
            solids: 1,
        },
        topology: Topology {
            face_edges: vec![vec![]; 6],
            outer_edges: vec![vec![]; 6],
            edge_vertices: vec![vec![]; 12],
            solid_faces: vec![(1..=6).collect()],
        },
        ..History::default()
    };
    Some(Reply::Built(BuiltData {
        shape: FakeKernel::resized(base, -0.003)?,
        history,
    }))
}

/// A fillet of the cube's Edge1 on `base`, `ffffffff`.
fn fillet_on(base: &str) -> String {
    format!(
        r#"{{"id": "ffffffff", "type": "fillet", "v": 1, "name": "F", "base": "{base}", "edges": ["bbbbbbbb.box.Edge1"], "radius": 0.1}}"#
    )
}

#[test]
fn a_pocket_that_leaves_no_face_of_its_own_is_refused_and_its_fillet_never_asked_for() {
    // As an M2 cut below, by the rule for a sketch's cuts: a pocket down from the cube's top.
    let kernel = FakeKernel::new(2).unwrap();
    kernel.answer_instead(no_face_of_the_tool);
    let engine = Recompute::new(kernel).with_sketches(FakeSketches::new());
    let cube = box_at("bbbbbbbb", [0.0, 0.0, -10.0], 10.0, 10.0, 10.0);
    let sketch = rectangle("ssssssss", "xy", [4.0, 4.0], 2.0, 2.0);
    let pocket = pocket("qqqqqqqq", "bbbbbbbb", "ssssssss", TEN);
    let fillet = fillet_on("qqqqqqqq");
    let document: [&str; 4] = [&cube, &sketch, &pocket, &fillet];
    // Without the fillet first, so the pocket's verdict is known when the fillet is planned.
    published(&engine, &document[..3]);
    let asked = engine.kernel().asked();
    let model = published(&engine, &document);
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("qqqqqqqq")) else {
        panic!("{:?}", model.outcome(&id("qqqqqqqq")));
    };
    assert_eq!(
        error.message(),
        "pocket qqqqqqqq takes 0.003 mm³ from its base bbbbbbbb, and none of the result's faces is the pocket's"
    );
    let blocked = FeatureOutcome::Blocked { on: id("qqqqqqqq") };
    assert_eq!(model.outcome(&id("ffffffff")), Some(&blocked));
    assert_eq!(engine.kernel().asked(), asked);
}

#[test]
fn a_cut_that_leaves_no_face_of_its_tool_but_couldnt_be_measured_is_built_and_so_is_its_fillet() {
    // What it took isn't known, so there's nothing to say of it: as any M2 boolean unmeasured.
    let kernel = FakeKernel::new(2).unwrap();
    kernel.answer_instead(no_face_of_the_tool);
    kernel.refuse(|op| match op {
        Op::Summarize { shape } if FakeKernel::describe(shape)?.starts_with("box(999.997") => Some(
            Error::new(ErrorCode::KernelFailed, "the cut couldn't be measured"),
        ),
        _ => None,
    });
    let engine = Recompute::new(kernel).with_sketches(FakeSketches::new());
    let cube = box_at("bbbbbbbb", [0.0; 3], 10.0, 10.0, 10.0);
    let tool = box_at("tttttttt", [4.0, 4.0, -1.0], 2.0, 2.0, 12.0);
    let cut = cut("kkkkkkkk", "bbbbbbbb", "tttttttt");
    let fillet = fillet_on("kkkkkkkk");
    let model = published(&engine, &[&cube, &tool, &cut, &fillet]);
    for feature in ["kkkkkkkk", "ffffffff"] {
        let outcome = model.outcome(&id(feature));
        let built = matches!(outcome, Some(FeatureOutcome::Built { .. }));
        assert!(built, "{feature}: {outcome:?}");
    }
    let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&id("kkkkkkkk")) else {
        unreachable!();
    };
    assert_eq!(built.summary(), None);
}

#[test]
fn a_cut_that_leaves_no_face_of_its_tool_is_refused_the_same_fresh_warm_and_from_the_cache() {
    // The scheduler and the model agree on it: once the cut's measured, a fillet on it is
    // blocked, and never asked of the kernel, warm or from the cache.
    let document = [
        &*box_at("bbbbbbbb", [0.0; 3], 10.0, 10.0, 10.0),
        &*box_at("tttttttt", [4.0, 4.0, -1.0], 2.0, 2.0, 12.0),
        &*cut("kkkkkkkk", "bbbbbbbb", "tttttttt"),
        &*fillet_on("kkkkkkkk"),
    ];
    let temp = tempfile::Builder::new()
        .prefix("silico-no-face-left-")
        .tempdir()
        .unwrap();
    let session = || {
        let kernel = FakeKernel::new(2).unwrap();
        kernel.answer_instead(no_face_of_the_tool);
        let cache = Cache::with_secret(temp.path().join("cache"), &temp.path().join("secret"));
        Recompute::with_cache(kernel, cache).with_sketches(FakeSketches::new())
    };
    // The document's first `count` features rebuilt: the cut's refusal, and the fillet blocked.
    let refused = |engine: &Recompute<FakeKernel>, count: usize| {
        let model = published(engine, &document[..count]);
        let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("kkkkkkkk")) else {
            panic!("{:?}", model.outcome(&id("kkkkkkkk")));
        };
        assert_eq!(error.code(), ErrorCode::KernelFailed);
        assert_eq!(error.feature(), Some("kkkkkkkk"));
        assert_eq!(
            error.message(),
            "cut kkkkkkkk takes 0.003 mm³ from its base bbbbbbbb, and none of the result's faces is the cut's"
        );
        let blocked = FeatureOutcome::Blocked { on: id("kkkkkkkk") };
        let fillet = (count == 4).then_some(&blocked);
        assert_eq!(model.outcome(&id("ffffffff")), fillet);
        error.clone()
    };
    let first = session();
    let fresh = refused(&first, 3);
    let asked = first.kernel().asked();
    assert_eq!(refused(&first, 4), fresh);
    assert_eq!(first.kernel().asked(), asked);
    drop(first);
    let second = session();
    assert_eq!(refused(&second, 4), fresh);
    assert_eq!(second.kernel().asked(), []);
}
