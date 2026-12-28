//! /break-it on M2.4 recompute: hostile documents, kernels, and timing. Expected values come
//! from hand calculation or from a naive sequential evaluator written here (each feature in
//! timeline order, each step asked of a separate fake kernel one at a time), never from the
//! recompute under test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::cpu_work;
use super::example;
use super::lateness;
use super::model;
use super::outcomes::changed_nothing;
use super::recompute;
use super::share;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use example::EXAMPLE;
use lateness::{Lateness, allowance};
use model::{WAIT, checked, described, id, made, published};
use proptest::prelude::*;
use recompute::{calls_since, engine};
use share::Share;
use silico_core::document::{Checked, FeatureId, read};
use silico_core::fake::FakeKernel;
use silico_core::kernel::{BooleanOp, Generation, Kernel, KernelRequest, Op, Primitive, ShapeData};
use silico_core::pool::Pending;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::{Error, ErrorCode};

/// A document of these features, each a JSON object's text.
fn document(features: &[String]) -> Checked {
    let features: Vec<&str> = features.iter().map(String::as_str).collect();
    recompute::document(&features)
}

fn fid(i: usize) -> String {
    format!("f{i:07}")
}

fn boxed(i: &str, position: [f64; 3], size: [f64; 3]) -> String {
    format!(
        r#"{{"id": "{i}", "type": "box", "v": 1, "name": "B", "position": [{}, {}, {}], "length": {}, "width": {}, "height": {}}}"#,
        position[0], position[1], position[2], size[0], size[1], size[2]
    )
}

fn sphere(i: &str, position: [f64; 3], radius: f64) -> String {
    format!(
        r#"{{"id": "{i}", "type": "sphere", "v": 1, "name": "S", "position": [{}, {}, {}], "radius": {radius}}}"#,
        position[0], position[1], position[2]
    )
}

fn cylinder(i: &str, position: [f64; 3], radius: f64, height: f64) -> String {
    format!(
        r#"{{"id": "{i}", "type": "cylinder", "v": 1, "name": "C", "position": [{}, {}, {}], "radius": {radius}, "height": {height}}}"#,
        position[0], position[1], position[2]
    )
}

fn boolean(i: &str, kind: &str, base: &str, tool: &str) -> String {
    format!(
        r#"{{"id": "{i}", "type": "{kind}", "v": 1, "name": "X", "base": "{base}", "tool": "{tool}"}}"#
    )
}

fn refuse_spheres_of(engine: &Recompute<FakeKernel>, radius: f64, code: ErrorCode) {
    engine.kernel().refuse(move |op| {
        matches!(op, Op::MakePrimitive(Primitive::Sphere { radius: r }) if *r == radius)
            .then(|| Error::new(code, "MakeSphere failed"))
    });
}

// ---------------------------------------------------------------------------------------
// Generations at their end.

#[test]
fn a_kernel_at_the_last_generation_doesnt_panic_when_a_recompute_starts() {
    // Once: `Recompute::start` computes the next generation as `max(..) + 1`, which
    // overflows when the kernel's generation is u64::MAX: a panic in the caller's thread
    // (debug), or in release a wrap to generation 0, whose every request the kernel
    // supersedes, so the recompute is Superseded forever and nothing says why.
    let kernel = FakeKernel::new(1).unwrap();
    kernel.advance(Generation(u64::MAX));
    let engine = Recompute::new(kernel);
    let started = std::panic::catch_unwind(AssertUnwindSafe(|| engine.start(checked(EXAMPLE))));
    let run = started.expect("start panicked");
    match run.wait_timeout(WAIT).ok() {
        Some(Ok(RunOutcome::Published(_))) => {}
        Some(Err(error)) => assert_ne!(error.code(), ErrorCode::Internal, "{error}"),
        other => panic!("neither built nor refused with a reason: {other:?}"),
    }
}

#[test]
fn cancelling_at_the_last_generation_still_supersedes_the_running_recompute() {
    // Once: `cancel` saturates at u64::MAX, so the generation doesn't change, the kernel
    // isn't advanced, and the "cancelled" recompute runs on and publishes.
    let kernel = FakeKernel::new(1).unwrap();
    kernel.advance(Generation(u64::MAX - 1));
    let engine = Recompute::new(kernel);
    let first = engine.published();
    let hold = engine.kernel().hold(|_| true);
    let run = engine.start(checked(EXAMPLE));
    assert!(engine.kernel().wait_running(1, WAIT));
    engine.cancel();
    hold.release();
    match run.wait_timeout(WAIT).ok() {
        Some(Ok(RunOutcome::Superseded)) => {}
        other => panic!("a cancelled recompute came to {other:?}"),
    }
    assert_eq!(engine.published(), first);
}

// ---------------------------------------------------------------------------------------
// A kernel that panics.

/// A kernel whose submit panics on spheres: a bug anywhere under a recompute's step.
struct Panicky(FakeKernel);

impl Kernel for Panicky {
    fn identity(&self) -> &str {
        self.0.identity()
    }

    fn generation(&self) -> Generation {
        self.0.generation()
    }

    fn advance(&self, generation: Generation) {
        self.0.advance(generation);
    }

    fn submit<T: Send + 'static>(
        &self,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        if request.name() == "MakeSphere" {
            panic!("a bug under a recompute step");
        }
        if request.name() == "MakeCylinder" {
            // A formatted message: a `String` payload, not a `&str`.
            let n = 2;
            panic!("bug number {n} under a recompute step");
        }
        self.0.submit(generation, request)
    }
}

#[test]
fn a_panic_under_one_step_ends_the_recompute_with_an_error_not_a_hang() {
    // Once: the panicking step's thread had counted itself running and never uncounts,
    // so every other thread of the recompute waits for it forever (`ready` empty,
    // `running` 1), `thread::scope` never returns, and `Run::wait` hangs: the handling of a
    // dead recompute thread (`stopped()`) is never reached. Up to 64 threads leak per panic.
    let engine = Recompute::new(Panicky(FakeKernel::new(2).unwrap()));
    let run = engine.start(document(&[
        boxed("aaaaaaaa", [0.0; 3], [1.0, 1.0, 1.0]),
        sphere("bbbbbbbb", [0.0; 3], 1.0),
    ]));
    match run.wait_timeout(WAIT) {
        Ok(Err(error)) => {
            assert_eq!(error.code(), ErrorCode::Internal, "{error}");
            // Which feature's step, and the panic's own words.
            assert_eq!(error.feature(), Some("bbbbbbbb"));
            assert_eq!(error.cause(), Some("a bug under a recompute step"));
        }
        Ok(Ok(outcome)) => panic!("a panicking step came to {outcome:?}"),
        Err(_) => panic!("the recompute hung after a step panicked"),
    }
}

#[test]
fn a_panic_with_a_formatted_message_is_named_with_it() {
    let engine = Recompute::new(Panicky(FakeKernel::new(2).unwrap()));
    let run = engine.start(document(&[
        r#"{"id": "cccccccc", "type": "cylinder", "v": 1, "name": "C", "position": [0, 0, 0], "radius": 1, "height": 1}"#.to_owned(),
    ]));
    let error = run.wait_timeout(WAIT).ok().expect("hung").unwrap_err();
    assert_eq!(error.code(), ErrorCode::Internal);
    assert_eq!(error.feature(), Some("cccccccc"));
    assert_eq!(error.cause(), Some("bug number 2 under a recompute step"));
}

#[test]
fn after_a_step_panics_the_next_recompute_still_publishes() {
    let engine = Recompute::new(Panicky(FakeKernel::new(2).unwrap()));
    let _hung = engine.start(document(&[
        boxed("aaaaaaaa", [0.0; 3], [1.0, 1.0, 1.0]),
        sphere("bbbbbbbb", [0.0; 3], 1.0),
    ]));
    std::thread::sleep(Duration::from_millis(200));
    let model = published(
        &engine,
        document(&[boxed("aaaaaaaa", [0.0; 3], [2.0, 1.0, 1.0])]),
    );
    assert_eq!(described(&model, "aaaaaaaa"), "box(2, 1, 1)");
}

/// A kernel whose submit panics on spheres, but only once a held request is running on
/// the fake, and says when the thread that panicked has ended (its recompute thread, which
/// ends after it has marked the recompute broken).
struct PanicsWhileHeld {
    fake: FakeKernel,
    ended: std::sync::Mutex<std::sync::mpsc::Sender<()>>,
}

/// Sends once the thread holding it ends.
struct OnEnd(std::sync::mpsc::Sender<()>);

impl Drop for OnEnd {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

thread_local! {
    static ON_END: std::cell::RefCell<Option<OnEnd>> = const { std::cell::RefCell::new(None) };
}

impl Kernel for PanicsWhileHeld {
    fn identity(&self) -> &str {
        self.fake.identity()
    }

    fn generation(&self) -> Generation {
        self.fake.generation()
    }

    fn advance(&self, generation: Generation) {
        self.fake.advance(generation);
    }

    fn submit<T: Send + 'static>(
        &self,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        if request.name() == "MakeSphere" {
            assert!(self.fake.wait_running(1, WAIT));
            let ended = self.ended.lock().unwrap().clone();
            ON_END.with(|on_end| *on_end.borrow_mut() = Some(OnEnd(ended)));
            panic!("a bug under a recompute step");
        }
        self.fake.submit(generation, request)
    }
}

#[test]
fn once_a_step_panics_no_thread_takes_another_step() {
    // Found by the milestone's mutation run: a thread kept taking steps after another's
    // panicked (the check was `superseded && broken`), which passed every test. A broken
    // recompute ends with the panic's error, and nothing more is asked of the kernel: here
    // a box's make is held until the thread whose sphere panicked has ended; then the
    // box's move, ready once its make is done, is never sent.
    let (ended, end) = std::sync::mpsc::channel();
    let engine = Recompute::new(PanicsWhileHeld {
        fake: FakeKernel::new(4).unwrap(),
        ended: std::sync::Mutex::new(ended),
    });
    let hold = engine
        .kernel()
        .fake
        .hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { .. })));
    let run = engine.start(document(&[
        boxed("aaaaaaaa", [1.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        sphere("bbbbbbbb", [0.0; 3], 1.0),
    ]));
    assert!(
        end.recv_timeout(WAIT).is_ok(),
        "the sphere's step never panicked"
    );
    hold.release();
    match run.wait_timeout(WAIT) {
        Ok(Err(error)) => {
            assert_eq!(error.code(), ErrorCode::Internal, "{error}");
            assert_eq!(error.feature(), Some("bbbbbbbb"));
        }
        Ok(Ok(outcome)) => panic!("a panicking step came to {outcome:?}"),
        Err(_) => panic!("the recompute hung after a step panicked"),
    }
    let calls: Vec<&str> = engine
        .kernel()
        .fake
        .calls()
        .iter()
        .map(|call| call.op.name())
        .collect();
    assert_eq!(calls, ["MakeBox"]);
}

// ---------------------------------------------------------------------------------------
// Waiting.

#[test]
fn waiting_forever_with_a_timeout_of_duration_max_works() {
    let engine = engine(2);
    let run = engine.start(checked(EXAMPLE));
    assert!(matches!(
        run.wait_timeout(Duration::MAX),
        Ok(Ok(RunOutcome::Published(_)))
    ));
}

#[test]
fn polling_a_run_until_it_finishes_gives_the_same_model_as_waiting() {
    let engine = engine(2);
    let mut run = engine.start(checked(EXAMPLE));
    let deadline = Instant::now() + WAIT;
    let outcome = loop {
        match run.try_take() {
            Ok(outcome) => break outcome.unwrap(),
            Err(again) => run = again,
        }
        assert!(Instant::now() < deadline, "never finished");
        std::thread::yield_now();
    };
    let RunOutcome::Published(model) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(engine.published(), Some(model));
}

#[test]
fn dropping_the_engine_mid_recompute_returns_at_once_and_the_run_is_superseded() {
    // A step is held, and let go only after the drop returns: so a drop that waited for the
    // run (or its kernel's work) before superseding it would never return. It's dropped on
    // another thread, under a hang guard; and it must return within a second and the
    // machine's lateness, so a drop that waits a while after superseding fails too.
    let engine = engine(2);
    let hold = engine.kernel().hold(|_| true);
    let run = engine.start(checked(EXAMPLE));
    assert!(engine.kernel().wait_running(1, WAIT));
    let lateness = Lateness::start();
    let (dropped, returned) = std::sync::mpsc::channel();
    let at = Instant::now();
    std::thread::spawn(move || {
        drop(engine);
        let _ = dropped.send(());
    });
    assert!(
        returned.recv_timeout(HANG).is_ok(),
        "dropping the engine waited for its run"
    );
    let took = at.elapsed();
    // And at once: a drop only supersedes the run, which takes microseconds; a second for
    // a thread to start and finish on a quiet machine, and ten times the machine's
    // lateness on a loaded one.
    let most = allowance(Duration::from_secs(1), lateness.most());
    assert!(
        took < most,
        "dropping the engine took {took:?}, past {most:?}"
    );
    match run.wait_timeout(WAIT).ok() {
        Some(Ok(RunOutcome::Superseded)) => {}
        other => panic!("{other:?}"),
    }
    drop(hold);
}

#[test]
fn a_dropped_run_still_publishes() {
    let engine = engine(2);
    drop(engine.start(checked(EXAMPLE)));
    let deadline = Instant::now() + WAIT;
    while engine.published().is_none() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        described(&engine.published().unwrap(), "m3tq8v0z"),
        "cut(box(40, 20, 10), translate(cylinder(2.5, 12), 20, 10, -1))"
    );
}

// ---------------------------------------------------------------------------------------
// Supersession storms and concurrent callers.

#[test]
fn two_hundred_starts_in_a_row_publish_only_the_last() {
    let engine = engine(4);
    let hold = engine.kernel().hold(|_| true);
    let runs: Vec<_> = (1..=200)
        .map(|n| {
            engine.start(document(&[
                boxed("aaaaaaaa", [1.0, 0.0, 0.0], [f64::from(n), 1.0, 1.0]),
                sphere("bbbbbbbb", [0.0; 3], 1.0),
                boolean("cccccccc", "fuse", "aaaaaaaa", "bbbbbbbb"),
            ]))
        })
        .collect();
    hold.release();
    let outcomes: Vec<_> = runs
        .into_iter()
        .map(|run| run.wait_timeout(WAIT).ok().expect("hung").unwrap())
        .collect();
    let (last, older) = outcomes.split_last().unwrap();
    for outcome in older {
        assert_eq!(outcome, &RunOutcome::Superseded);
    }
    let RunOutcome::Published(model) = last else {
        panic!("{last:?}")
    };
    assert_eq!(
        described(model, "cccccccc"),
        "fuse(translate(box(200, 1, 1), 1, 0, 0), sphere(1))"
    );
    assert_eq!(engine.published().as_ref(), Some(model));
}

#[test]
fn starts_from_many_threads_at_once_publish_the_newest_and_never_mix_documents() {
    let engine = Arc::new(engine(4));
    let threads = 8;
    let each = 25;
    let barrier = Arc::new(Barrier::new(threads));
    let handles: Vec<_> = (0..threads)
        .map(|t| {
            let engine = Arc::clone(&engine);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                let runs: Vec<(f64, _)> = (0..each)
                    .map(|n| {
                        let length = (t * each + n + 1) as f64;
                        let run = engine.start(document(&[
                            boxed("aaaaaaaa", [0.0, 0.0, 1.0], [length, 1.0, 1.0]),
                            cylinder("bbbbbbbb", [0.0; 3], 1.0, length),
                            boolean("cccccccc", "cut", "aaaaaaaa", "bbbbbbbb"),
                        ]));
                        (length, run)
                    })
                    .collect();
                runs.into_iter()
                    .map(|(length, run)| {
                        (length, run.wait_timeout(WAIT).ok().expect("hung").unwrap())
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    let mut newest: Option<Arc<Model>> = None;
    for handle in handles {
        for (length, outcome) in handle.join().unwrap() {
            if let RunOutcome::Published(model) = outcome {
                // A published model is its own document's, whole.
                assert_eq!(
                    described(&model, "cccccccc"),
                    format!("cut(translate(box({length}, 1, 1), 0, 0, 1), cylinder(1, {length}))")
                );
                if newest
                    .as_ref()
                    .is_none_or(|n| n.generation() < model.generation())
                {
                    newest = Some(model);
                }
            }
        }
    }
    // The newest recompute can't be superseded, so it published, and its model stands.
    let newest = newest.expect("nothing published");
    assert_eq!(engine.published(), Some(newest));
}

#[test]
fn an_edit_that_shares_a_step_the_superseded_run_had_in_flight_runs_it_again() {
    let engine = engine(2);
    let hold = engine.kernel().hold(|_| true);
    let older = engine.start(checked(EXAMPLE));
    assert!(engine.kernel().wait_running(1, WAIT));
    let renamed = EXAMPLE.replace("\"Pin\"", "\"Dowel\"");
    let newer = engine.start(checked(&renamed));
    hold.release();
    assert_eq!(older.wait().unwrap(), RunOutcome::Superseded);
    let RunOutcome::Published(model) = newer.wait().unwrap() else {
        panic!()
    };
    assert_eq!(
        described(&model, "m3tq8v0z"),
        "cut(box(40, 20, 10), translate(cylinder(2.5, 12), 20, 10, -1))"
    );
    let newest = engine.kernel().generation();
    let newer_calls: Vec<_> = engine
        .kernel()
        .calls()
        .into_iter()
        .filter(|c| c.generation == newest)
        .collect();
    let mut ran = made(&newer_calls);
    ran.sort_unstable();
    // Nothing of the older run finished, so the newer one runs every step.
    assert_eq!(ran, ["Cut", "MakeBox", "MakeCylinder", "Translate"]);
}

#[test]
fn steps_a_cancelled_recompute_finished_arent_run_again() {
    // docs/ports/recompute.md, open question 3: kept by key.
    let engine = engine(2);
    kept_after_a_cancel(&engine, engine.kernel());
}

#[test]
fn steps_a_cancelled_recompute_finished_arent_run_again_when_the_cylinder_starts_late() {
    // The same, with the cylinder's request sent only once the box and its Summarize are
    // done and nothing runs: the ordering a loaded runner made (CI run 40138730974), where
    // a wait on any two calls ended before the cylinder had started.
    let engine = Recompute::new(LateCylinder(FakeKernel::new(2).unwrap()));
    kept_after_a_cancel(&engine, &engine.kernel().0);
}

/// The fake kernel, but the cylinder's request is sent only once the box's Summarize has
/// run and nothing is running, and 100 ms after: well after a box and its Summarize alone.
struct LateCylinder(FakeKernel);

impl Kernel for LateCylinder {
    fn identity(&self) -> &str {
        self.0.identity()
    }

    fn generation(&self) -> Generation {
        self.0.generation()
    }

    fn advance(&self, generation: Generation) {
        self.0.advance(generation);
    }

    fn submit<T: Send + 'static>(
        &self,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        if request.name() == "MakeCylinder" {
            let deadline = Instant::now() + WAIT;
            while !(self.0.calls().iter().any(|c| c.op.name() == "Summarize")
                && !self.0.wait_running(1, Duration::ZERO))
            {
                assert!(Instant::now() < deadline, "the box's Summarize never ran");
                std::thread::sleep(Duration::from_millis(1));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        self.0.submit(generation, request)
    }
}

/// EXAMPLE recomputed on `engine` (whose fake kernel is `fake`) and cancelled once the box
/// is made and the cylinder held, then again: only the steps the cancelled run didn't
/// finish are run.
fn kept_after_a_cancel<K: Kernel + 'static>(engine: &Recompute<K>, fake: &FakeKernel) {
    let hold = fake.hold(|op| matches!(op, Op::MakePrimitive(Primitive::Cylinder { .. })));
    let run = engine.start(checked(EXAMPLE));
    // Both started, and only the held cylinder still running: the box was made. Waited on
    // the makers themselves: the box's Summarize is a call too, so two calls (the box and its
    // Summarize) with neither running can come before the cylinder has started.
    let deadline = Instant::now() + WAIT;
    let makers = || {
        let mut made = made(&fake.calls());
        made.sort_unstable();
        made
    };
    while makers() != ["MakeBox", "MakeCylinder"] || fake.wait_running(2, Duration::from_millis(1))
    {
        assert!(
            Instant::now() < deadline,
            "the box and the cylinder never both started, the box done: {:?}",
            makers()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    engine.cancel();
    assert_eq!(run.wait().unwrap(), RunOutcome::Superseded);
    drop(hold);
    let before = fake.calls().len();
    published(engine, checked(EXAMPLE));
    assert_eq!(
        made(&fake.calls()[before..]),
        ["MakeCylinder", "Translate", "Cut"]
    );
}

// ---------------------------------------------------------------------------------------
// Failures: which are kept, and who is blamed.

#[test]
fn only_refusals_that_follow_from_the_values_are_kept() {
    let all = [
        (ErrorCode::InvalidInput, true),
        (ErrorCode::KernelFailed, true),
        (ErrorCode::InvalidResult, true),
        (ErrorCode::WorkerCrashed, false),
        (ErrorCode::WorkerTimeout, false),
        (ErrorCode::ProtocolError, false),
        (ErrorCode::Internal, false),
        (ErrorCode::ResourceExhausted, false),
    ];
    for (code, kept) in all {
        let engine = engine(2);
        engine.kernel().refuse(move |op| {
            matches!(op, Op::MakePrimitive(Primitive::Cylinder { .. }))
                .then(|| Error::new(code, "no"))
        });
        let model = published(&engine, checked(EXAMPLE));
        match model.outcome(&id("a91cw0de")) {
            Some(FeatureOutcome::Failed(e)) => {
                assert_eq!(e.code(), code);
                assert_eq!(e.feature(), Some("a91cw0de"));
            }
            other => panic!("{code}: {other:?}"),
        }
        assert_eq!(
            model.outcome(&id("m3tq8v0z")),
            Some(&FeatureOutcome::Blocked { on: id("a91cw0de") }),
            "{code}"
        );
        let before = engine.kernel().calls().len();
        published(&engine, checked(EXAMPLE));
        let again = calls_since(&engine, before);
        if kept {
            assert!(again.is_empty(), "{code}: {again:?}");
        } else {
            assert_eq!(again, ["MakeCylinder"], "{code}");
        }
    }
}

#[test]
fn a_crash_that_doesnt_happen_again_builds_the_whole_model_next_time() {
    let engine = engine(2);
    let crashing = Arc::new(AtomicBool::new(true));
    let flag = Arc::clone(&crashing);
    engine.kernel().refuse(move |op| {
        (flag.load(Ordering::SeqCst) && matches!(op, Op::MakePrimitive(Primitive::Cylinder { .. })))
            .then(|| Error::new(ErrorCode::WorkerCrashed, "crashed"))
    });
    published(&engine, checked(EXAMPLE));
    crashing.store(false, Ordering::SeqCst);
    let model = published(&engine, checked(EXAMPLE));
    assert_eq!(model.errors().count(), 0);
    assert_eq!(
        described(&model, "m3tq8v0z"),
        "cut(box(40, 20, 10), translate(cylinder(2.5, 12), 20, 10, -1))"
    );
}

#[test]
fn blocked_on_a_blocked_base_and_a_failed_tool_names_the_base_root() {
    let engine = engine(4);
    refuse_spheres_of(&engine, 2.0, ErrorCode::KernelFailed);
    let model = published(
        &engine,
        document(&[
            sphere("s0000001", [0.0; 3], 2.0),
            boxed("b0000001", [0.0; 3], [1.0, 1.0, 1.0]),
            boolean("c0000001", "cut", "b0000001", "s0000001"),
            sphere("s0000002", [1.0, 0.0, 0.0], 2.0),
            boolean("f0000001", "fuse", "c0000001", "s0000002"),
            // The tool blocked, the base failed.
            sphere("s0000003", [2.0, 0.0, 0.0], 2.0),
            boxed("b0000002", [0.0; 3], [2.0, 1.0, 1.0]),
            sphere("s0000004", [3.0, 0.0, 0.0], 2.0),
            boolean("c0000002", "common", "b0000002", "s0000004"),
            boolean("f0000002", "fuse", "s0000003", "c0000002"),
        ]),
    );
    assert_eq!(
        model.outcome(&id("f0000001")),
        Some(&FeatureOutcome::Blocked { on: id("s0000001") })
    );
    assert_eq!(
        model.outcome(&id("f0000002")),
        Some(&FeatureOutcome::Blocked { on: id("s0000003") })
    );
    let failed: Vec<_> = model.errors().map(|e| e.feature().unwrap()).collect();
    assert_eq!(failed, ["s0000001", "s0000002", "s0000003", "s0000004"]);
    assert_eq!(model.bodies(), [id("b0000001"), id("b0000002")]);
}

#[test]
fn a_refused_move_fails_its_feature_and_the_make_is_kept_for_a_move_to_the_origin() {
    let engine = engine(2);
    engine.kernel().refuse(|op| {
        matches!(op, Op::Translate { .. })
            .then(|| Error::new(ErrorCode::KernelFailed, "Translate failed").with_cause("gp_Trsf"))
    });
    let doc = |at: [f64; 3]| {
        document(&[
            boxed("aaaaaaaa", at, [1.0, 1.0, 1.0]),
            sphere("bbbbbbbb", [0.0; 3], 1.0),
            boolean("cccccccc", "cut", "aaaaaaaa", "bbbbbbbb"),
        ])
    };
    let model = published(&engine, doc([5.0, 0.0, 0.0]));
    match model.outcome(&id("aaaaaaaa")) {
        Some(FeatureOutcome::Failed(e)) => {
            assert_eq!(e.code(), ErrorCode::KernelFailed);
            assert_eq!(e.feature(), Some("aaaaaaaa"));
            assert_eq!(e.cause(), Some("gp_Trsf"));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        model.outcome(&id("cccccccc")),
        Some(&FeatureOutcome::Blocked { on: id("aaaaaaaa") })
    );
    assert_eq!(model.bodies(), [id("bbbbbbbb")]);
    let before = engine.kernel().calls().len();
    let model = published(&engine, doc([0.0; 3]));
    assert_eq!(calls_since(&engine, before), ["Cut"]);
    assert_eq!(
        described(&model, "cccccccc"),
        "cut(box(1, 1, 1), sphere(1))"
    );
    // Back to the document before, one publish later: its results, the move's refusal too,
    // are kept (undo runs nothing)...
    let before = engine.kernel().calls().len();
    published(&engine, doc([5.0, 0.0, 0.0]));
    assert!(calls_since(&engine, before).is_empty());
    // ...until two other documents have been published since: then asked again.
    published(&engine, doc([0.0; 3]));
    published(&engine, doc([0.0, 0.0, 7.0]));
    let before = engine.kernel().calls().len();
    published(&engine, doc([5.0, 0.0, 0.0]));
    assert_eq!(calls_since(&engine, before), ["Translate"]);
}

#[test]
fn two_identical_features_refused_are_two_errors_each_naming_its_own_feature() {
    let engine = engine(2);
    refuse_spheres_of(&engine, 2.0, ErrorCode::KernelFailed);
    let model = published(
        &engine,
        document(&[
            sphere("aaaaaaaa", [0.0; 3], 2.0),
            sphere("bbbbbbbb", [0.0; 3], 2.0),
        ]),
    );
    let failed: Vec<_> = model.errors().map(|e| e.feature().unwrap()).collect();
    assert_eq!(failed, ["aaaaaaaa", "bbbbbbbb"]);
    assert_eq!(calls_since(&engine, 0), ["MakeSphere"]);
    assert!(model.bodies().is_empty());
}

// ---------------------------------------------------------------------------------------
// Shapes of the graph.

#[test]
fn a_boolean_of_two_identical_solids_waits_for_both_inputs_once() {
    for size in [1, 2, 8] {
        let engine = engine(size);
        let hold = engine
            .kernel()
            .hold(|op| matches!(op, Op::MakePrimitive(_)));
        let run = engine.start(document(&[
            boxed("aaaaaaaa", [1.0, 2.0, 3.0], [1.0, 1.0, 1.0]),
            boxed("bbbbbbbb", [1.0, 2.0, 3.0], [1.0, 1.0, 1.0]),
            boolean("cccccccc", "cut", "aaaaaaaa", "bbbbbbbb"),
        ]));
        assert!(engine.kernel().wait_running(1, WAIT));
        hold.release();
        let RunOutcome::Published(model) = run.wait_timeout(WAIT).ok().expect("hung").unwrap()
        else {
            panic!()
        };
        assert_eq!(
            described(&model, "cccccccc"),
            "cut(translate(box(1, 1, 1), 1, 2, 3), translate(box(1, 1, 1), 1, 2, 3))"
        );
        assert_eq!(calls_since(&engine, 0), ["MakeBox", "Translate", "Cut"]);
        assert_eq!(model.bodies(), [id("cccccccc")]);
    }
}

#[test]
fn a_document_of_no_features_publishes_an_empty_model() {
    let Ok(document) =
        read(br#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": []}"#)
    else {
        return;
    };
    let engine = engine(1);
    let model = published(&engine, Checked::new(document).unwrap());
    assert!(model.features().is_empty());
    assert!(model.bodies().is_empty());
    assert!(engine.kernel().calls().is_empty());
}

#[test]
fn a_primitive_placed_at_a_kilometre_builds() {
    let engine = engine(1);
    let model = published(
        &engine,
        document(&[boxed("aaaaaaaa", [1e6, -1e6, 0.000001], [1.0, 1.0, 1.0])]),
    );
    assert_eq!(
        described(&model, "aaaaaaaa"),
        "translate(box(1, 1, 1), 1000000, -1000000, 0.000001)"
    );
}

#[test]
fn a_position_one_nanometre_from_the_origin_is_moved_and_keyed_apart() {
    let engine = engine(1);
    let model = published(
        &engine,
        document(&[
            boxed("aaaaaaaa", [0.0; 3], [1.0, 1.0, 1.0]),
            boxed("bbbbbbbb", [0.0, 0.0, 0.000001], [1.0, 1.0, 1.0]),
            boxed("cccccccc", [0.0, 0.0, -0.000001], [1.0, 1.0, 1.0]),
        ]),
    );
    let key = |f: &str| match model.outcome(&id(f)) {
        Some(FeatureOutcome::Built { key, .. }) => *key,
        other => panic!("{other:?}"),
    };
    assert_ne!(key("aaaaaaaa"), key("bbbbbbbb"));
    assert_ne!(key("bbbbbbbb"), key("cccccccc"));
    assert_eq!(
        calls_since(&engine, 0),
        ["MakeBox", "Translate", "Translate"]
    );
}

#[test]
fn keys_are_the_same_on_another_engine_and_another_kernel_size() {
    let doc = || checked(EXAMPLE);
    let a = published(&engine(1), doc());
    let b = published(&engine(8), doc());
    let keys = |m: &Model| -> Vec<String> {
        m.features()
            .iter()
            .map(|(_, o)| match o {
                FeatureOutcome::Built { key, .. } => key.to_string(),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    assert_eq!(keys(&a), keys(&b));
    for key in keys(&a) {
        assert_eq!(key.len(), 64);
        assert!(
            key.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }
}

/// How long a wait here may take before it's taken as hung: far past what any takes,
/// however loaded the machine.
const HANG: Duration = Duration::from_secs(60);

/// How long [`published_costing`] waits before it takes a recompute as hung: past any bound
/// it scales for load (`wall` and `work` times a slowdown of fifty or more), and under
/// nextest's limit for a test in the mutants runs (5 times 60 s), so a starved shard's
/// recompute is measured against its bound rather than killed.
const COSTING_HANG: Duration = Duration::from_secs(280);

/// Recomputes `document` and gives the model it published, and the CPU time this process
/// spent meanwhile: every thread's, the engine's and the fake kernel's, which is what the
/// recompute costs, where a loaded machine's wall clock measures the machine. (Nextest
/// runs each test in its own process; the probes' own CPU is taken out.) CPU time doesn't
/// see a recompute that waits instead of working, so it must also finish within `wall`, what
/// it takes a quiet machine with room to spare, plus what load adds: its `work` (about twice
/// what it computes on a quiet machine) slowed as much as the machine slowed work handed
/// from thread to thread meanwhile ([`Share`]), and ten times how late the machine woke
/// threads ([`allowance`]). Only the work is scaled, so on a quiet machine the bound is
/// `wall`'s, and a recompute that waits between its steps still misses it under load by
/// what it waits. Fails if it wasn't published, or took longer.
fn published_costing(
    engine: &Recompute<FakeKernel>,
    document: Checked,
    wall: Duration,
    work: Duration,
) -> (Arc<Model>, Duration) {
    let lateness = Lateness::start();
    let share = Share::start();
    let start = cpu_time::ProcessTime::now();
    let at = Instant::now();
    let model = match engine.start(document).wait_timeout(COSTING_HANG) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish in {COSTING_HANG:?}"),
    };
    let took = at.elapsed();
    let measured = share.finish();
    let cost = start.elapsed().saturating_sub(measured.cost);
    let most = allowance(
        wall + work.mul_f64(measured.slowdown - 1.0),
        lateness.most(),
    );
    // Kept by nextest when the test fails or is retried, so a bound's reading is seen.
    let _ = writeln!(
        std::io::stderr(),
        "the recompute took {took:?} of {most:?}, the machine running handed-on work {:.2} \
         times slower than a quiet one",
        measured.slowdown
    );
    assert!(
        took < most,
        "the recompute took {took:?}, past {most:?} (the machine ran handed-on work {:.2} \
         times slower than a quiet one)",
        measured.slowdown
    );
    (model, cost)
}

#[test]
fn a_chain_of_four_hundred_booleans_finishes_promptly() {
    // The fake's own shapes grow with the chain (a thousand take it 3 s alone, in sequence),
    // so the chain is kept short enough that only recompute's overhead could slow it.
    // Bounded by the CPU it costs, and the wall clock only as loosely as `published_costing`
    // says.
    let n = 400;
    let mut features = vec![boxed(&fid(0), [0.0; 3], [1.0, 1.0, 1.0])];
    let mut last = fid(0);
    for i in 1..n {
        let p = fid(2 * i);
        let b = fid(2 * i + 1);
        features.push(sphere(&p, [0.0; 3], i as f64));
        features.push(boolean(&b, "fuse", &last, &p));
        last = b;
    }
    let engine = engine(8);
    let before = cpu_work::cost();
    let (model, took) = published_costing(
        &engine,
        document(&features),
        Duration::from_secs(5),
        Duration::from_secs(1),
    );
    assert_eq!(model.bodies(), [id(&last)]);
    assert_eq!(made(&engine.kernel().calls()).len(), 1 + 2 * (n - 1));
    // Once the engine is told to stop, so its threads wind down rather than work beside the
    // probe.
    drop(engine);
    let after = cpu_work::cost();
    // Its CPU over what a fixed piece of the same kind of work costs this machine now, the
    // slower of before and after (cpu_work): a raw bound failed loaded runners (5.6 s of
    // CPU against 5), and the slowdown `Share` measures is waiting, which costs no CPU. It
    // read 7.6 to 8.7 on the Mac, quiet and loaded, and 8.6 to 11.3 on the Linux gate
    // runners (ten runs, slowdown 1.1 to 1.7); re-keying the whole plan at each step makes it
    // 35 to 37 on the Mac and 39 to 43 on Linux (slowdown up to 4.8): bounded at 20, near the
    // middle of the worst honest reading and the best quadratic one, 1.8 times from each.
    let probe = before.max(after);
    let ratio = took.as_secs_f64() / probe.as_secs_f64();
    let _ = writeln!(
        std::io::stderr(),
        "the chain took {took:?} of CPU, {ratio:.2} times the probe's {probe:?} \
         (before {before:?}, after {after:?})"
    );
    assert!(
        ratio < 20.0,
        "the chain took {took:?} of CPU, {ratio:.2} times the probe's {probe:?}, past 20"
    );
}

#[test]
fn five_thousand_independent_features_finish_promptly() {
    // Bounded by the CPU it costs, and the wall clock only as loosely as `published_costing`
    // says.
    let n = 5000;
    let features: Vec<String> = (0..n)
        .map(|i| boxed(&fid(i), [0.0; 3], [(i + 1) as f64, 1.0, 1.0]))
        .collect();
    let engine = engine(8);
    let (model, took) = published_costing(
        &engine,
        document(&features),
        Duration::from_secs(5),
        Duration::from_secs(1),
    );
    assert_eq!(model.bodies().len(), n);
    assert!(engine.kernel().most_running() <= 8);
    assert!(took < Duration::from_secs(5), "took {took:?} of CPU");
    // And again, unchanged: nothing runs, and it's quick.
    let (_, again) = published_costing(
        &engine,
        document(&features),
        Duration::from_secs(2),
        Duration::from_millis(200),
    );
    assert_eq!(made(&engine.kernel().calls()).len(), n);
    assert!(
        again < Duration::from_secs(2),
        "took {again:?} of CPU again"
    );
}

// ---------------------------------------------------------------------------------------
// Property: recompute agrees with a naive sequential evaluator, edit after edit.

#[derive(Debug, Clone)]
enum Shape {
    Box([u8; 3]),
    Sphere(u8),
    Cylinder(u8, u8),
}

#[derive(Debug, Clone)]
struct Values {
    shape: Shape,
    position: [u8; 3],
    op: u8,
}

#[derive(Debug, Clone)]
enum Kind {
    Primitive,
    Boolean { base: usize, tool: usize },
}

fn values() -> impl Strategy<Value = Values> {
    let small = 1u8..=2;
    let shape = prop_oneof![
        prop::array::uniform3(small.clone()).prop_map(Shape::Box),
        small.clone().prop_map(Shape::Sphere),
        (small.clone(), small).prop_map(|(r, h)| Shape::Cylinder(r, h)),
    ];
    let coordinate = prop_oneof![3 => Just(0u8), 1 => Just(1u8)];
    (shape, prop::array::uniform3(coordinate), 0u8..3).prop_map(|(shape, position, op)| Values {
        shape,
        position,
        op,
    })
}

/// A timeline's structure: which features are booleans of which earlier solids, each used
/// once.
fn structure(choices: &[(bool, usize, usize)]) -> Vec<Kind> {
    let mut free: Vec<usize> = Vec::new();
    let mut kinds = Vec::new();
    for (i, &(boolean, x, y)) in choices.iter().enumerate() {
        if boolean && free.len() >= 2 {
            let base = free.remove(x % free.len());
            let tool = free.remove(y % free.len());
            kinds.push(Kind::Boolean { base, tool });
        } else {
            kinds.push(Kind::Primitive);
        }
        free.push(i);
    }
    kinds
}

fn op_of(n: u8) -> (BooleanOp, &'static str) {
    match n % 3 {
        0 => (BooleanOp::Fuse, "fuse"),
        1 => (BooleanOp::Cut, "cut"),
        _ => (BooleanOp::Common, "common"),
    }
}

fn primitive_of(shape: &Shape) -> Primitive {
    match *shape {
        Shape::Box([a, b, c]) => Primitive::Box {
            dx: f64::from(a),
            dy: f64::from(b),
            dz: f64::from(c),
        },
        Shape::Sphere(r) => Primitive::Sphere {
            radius: f64::from(r),
        },
        Shape::Cylinder(r, h) => Primitive::Cylinder {
            radius: f64::from(r),
            height: f64::from(h),
        },
    }
}

fn text_of(kinds: &[Kind], values: &[Values]) -> Checked {
    let features: Vec<String> = kinds
        .iter()
        .zip(values)
        .enumerate()
        .map(|(i, (kind, v))| match kind {
            Kind::Boolean { base, tool } => {
                boolean(&fid(i), op_of(v.op).1, &fid(*base), &fid(*tool))
            }
            Kind::Primitive => {
                let p = v.position.map(f64::from);
                match v.shape {
                    Shape::Box(s) => boxed(&fid(i), p, s.map(f64::from)),
                    Shape::Sphere(r) => sphere(&fid(i), p, f64::from(r)),
                    Shape::Cylinder(r, h) => cylinder(&fid(i), p, f64::from(r), f64::from(h)),
                }
            }
        })
        .collect();
    document(&features)
}

/// The rules both kernels refuse by: a sphere of radius 2, a move by (1, 1, 1), and every
/// common fail as the kernel would (kept); a cylinder of radius 2 and height 1 crashes its
/// worker (not kept).
fn refusals(kernel: &FakeKernel) {
    kernel.refuse(|op| match op {
        Op::MakePrimitive(Primitive::Sphere { radius }) if *radius == 2.0 => {
            Some(Error::new(ErrorCode::KernelFailed, "sphere"))
        }
        Op::MakePrimitive(Primitive::Cylinder { radius, height })
            if *radius == 2.0 && *height == 1.0 =>
        {
            Some(Error::new(ErrorCode::WorkerCrashed, "crash"))
        }
        Op::Translate { offset, .. } if *offset == [1.0, 1.0, 1.0] => {
            Some(Error::new(ErrorCode::KernelFailed, "move"))
        }
        Op::Boolean {
            op: BooleanOp::Common,
            ..
        } => Some(Error::new(ErrorCode::KernelFailed, "common")),
        _ => None,
    });
}

#[derive(Debug, Clone, PartialEq)]
enum Expected {
    Built {
        step: String,
        shape: ShapeData,
    },
    /// Its step built, but its check refused it (S7's rule, for an M2 boolean that changes
    /// nothing): `kernel_failed`, its result there for what's made from it to start on
    /// before the verdict lands.
    Refused {
        shape: ShapeData,
        why: Unfit,
    },
    Failed(ErrorCode),
    Blocked(usize),
}

/// Why a boolean's result is refused for its change to its base (`refusal`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Unfit {
    /// The base's volume, or the result's, is one no solid has.
    NoSolidsVolume,
    /// It changes nothing.
    NoChange,
}

impl Unfit {
    /// Whether `message` is the refusal's.
    fn says(self, message: &str) -> bool {
        match self {
            Unfit::NoSolidsVolume => message.contains("which no solid has"),
            Unfit::NoChange => changed_nothing(message),
        }
    }
}

/// Whether a step runs: its inputs all built and none refused (it does, unless kept); its
/// inputs all made but one refused, or made only so (it may, if it starts before the
/// verdict lands: a feature's users start as soon as its step is made, beside its measure);
/// or not.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Runs {
    Yes,
    Maybe,
    No,
}

/// A step, whether it runs, and its error's code.
type Evaluated = (RefStep, Runs, Option<ErrorCode>);

struct Reference {
    kernel: FakeKernel,
    results: BTreeMap<String, Result<ShapeData, ErrorCode>>,
}

/// One step, as a step's identity and its operation's name.
struct RefStep {
    identity: String,
    name: &'static str,
}

impl Reference {
    fn new() -> Self {
        let kernel = FakeKernel::new(1).unwrap();
        refusals(&kernel);
        Self {
            kernel,
            results: BTreeMap::new(),
        }
    }

    fn result(
        &mut self,
        identity: &str,
        ask: impl FnOnce(&FakeKernel) -> Result<ShapeData, Error>,
    ) -> Result<ShapeData, ErrorCode> {
        if let Some(result) = self.results.get(identity) {
            return result.clone();
        }
        let result = ask(&self.kernel).map_err(|e| e.code());
        self.results.insert(identity.to_owned(), result.clone());
        result
    }

    /// Why `op`'s `result` is refused for its change to `base`, by S7's rule, worked from the
    /// reference kernel's own measures, if it is: a volume no solid has (the base's at or
    /// below 0, the result's below 0), or a fuse that adds no more than 1e-9 of the base's
    /// volume to it, a cut or common that takes no more than that (design S7;
    /// docs/ports/booleans.md).
    fn refusal(&self, op: BooleanOp, base: &ShapeData, result: &ShapeData) -> Option<Unfit> {
        let volume = |shape: &ShapeData| {
            self.kernel
                .submit(Generation(0), KernelRequest::summarize(shape))
                .wait()
                .done()
                .unwrap()
                .unwrap()
                .volume
        };
        let (before, after) = (volume(base), volume(result));
        if !(before.is_finite() && before > 0.0 && after.is_finite() && after >= 0.0) {
            return Some(Unfit::NoSolidsVolume);
        }
        let change = match op {
            BooleanOp::Fuse => after - before,
            _ => before - after,
        };
        (change <= 1e-9 * before).then_some(Unfit::NoChange)
    }

    /// Each feature's outcome, and every step the document has, with whether it runs and
    /// its own result's code.
    fn evaluate(
        &mut self,
        kinds: &[Kind],
        values: &[Values],
        known: &BTreeSet<String>,
    ) -> (Vec<Expected>, Vec<Evaluated>) {
        let g = Generation(0);
        let mut outcomes: Vec<Expected> = Vec::new();
        let mut steps: Vec<Evaluated> = Vec::new();
        let mut last: Vec<String> = Vec::new();
        // The results of features blocked on a refused one whose step may be made all the
        // same, before the verdict lands.
        let mut maybe: BTreeMap<usize, ShapeData> = BTreeMap::new();
        for (kind, v) in kinds.iter().zip(values) {
            match kind {
                Kind::Primitive => {
                    let primitive = primitive_of(&v.shape);
                    let make = format!("{primitive:?}");
                    let made = self.result(&make, |k| {
                        k.submit(g, KernelRequest::make(primitive).unwrap())
                            .wait()
                            .done()
                            .unwrap()
                    });
                    steps.push((
                        RefStep {
                            identity: make.clone(),
                            name: Op::MakePrimitive(primitive).name(),
                        },
                        Runs::Yes,
                        made.as_ref().err().copied(),
                    ));
                    let mut identity = make.clone();
                    let mut outcome = made.clone();
                    if v.position != [0, 0, 0] {
                        let offset = v.position.map(f64::from);
                        let moved = format!("T[{make}]{offset:?}");
                        let ran = made.is_ok();
                        let result = match &made {
                            Ok(shape) => {
                                let shape = shape.clone();
                                Some(self.result(&moved, |k| {
                                    k.submit(g, KernelRequest::translate(&shape, offset).unwrap())
                                        .wait()
                                        .done()
                                        .unwrap()
                                        .map(|b| b.shape)
                                }))
                            }
                            Err(_) => None,
                        };
                        steps.push((
                            RefStep {
                                identity: moved.clone(),
                                name: "Translate",
                            },
                            if ran { Runs::Yes } else { Runs::No },
                            result.as_ref().and_then(|r| r.as_ref().err().copied()),
                        ));
                        if let Some(result) = result {
                            outcome = result;
                        }
                        identity = moved;
                    }
                    outcomes.push(match outcome {
                        Ok(shape) => Expected::Built {
                            step: identity.clone(),
                            shape,
                        },
                        Err(code) => Expected::Failed(code),
                    });
                    last.push(identity);
                }
                Kind::Boolean { base, tool } => {
                    let (op, _) = op_of(v.op);
                    let identity = format!("{op:?}[{}][{}]", last[*base], last[*tool]);
                    let root = |u: usize| match &outcomes[u] {
                        Expected::Failed(_) | Expected::Refused { .. } => Some(u),
                        Expected::Blocked(on) => Some(*on),
                        Expected::Built { .. } => None,
                    };
                    let blocked = root(*base).or_else(|| root(*tool));
                    // Each input's result, if it has one: built, or made but refused (or made
                    // only before a verdict, `maybe`).
                    let made = |u: usize| match &outcomes[u] {
                        Expected::Built { shape, .. } => Some((shape.clone(), false)),
                        Expected::Refused { shape, .. } => Some((shape.clone(), true)),
                        Expected::Blocked(_) => maybe.get(&u).map(|s| (s.clone(), true)),
                        Expected::Failed(_) => None,
                    };
                    // Whether an input's result is there for this step to start on: built, or
                    // made but its refusal not yet known (its refused feature's step not kept
                    // from an earlier rebuild, whose verdict the plan reads before anything
                    // starts).
                    let startable = |u: usize| match &outcomes[u] {
                        Expected::Built { .. } => Some(false),
                        Expected::Refused { .. } => (!known.contains(&last[u])).then_some(true),
                        Expected::Blocked(on) => {
                            (maybe.contains_key(&u) && !known.contains(&last[*on])).then_some(true)
                        }
                        Expected::Failed(_) => None,
                    };
                    let runs = match (startable(*base), startable(*tool)) {
                        (Some(false), Some(false)) => Runs::Yes,
                        (Some(_), Some(_)) => Runs::Maybe,
                        _ => Runs::No,
                    };
                    let mut code = None;
                    let outcome = match (made(*base), made(*tool)) {
                        (Some((a, _)), Some((b, _))) => {
                            let result = self.result(&identity, |k| {
                                k.submit(g, KernelRequest::boolean(op, &a, &b))
                                    .wait()
                                    .done()
                                    .unwrap()
                                    .map(|b| b.shape)
                            });
                            match (result, blocked) {
                                (Ok(shape), Some(on)) => {
                                    maybe.insert(outcomes.len(), shape);
                                    Expected::Blocked(on)
                                }
                                (Ok(shape), None) => match self.refusal(op, &a, &shape) {
                                    None => Expected::Built {
                                        step: identity.clone(),
                                        shape,
                                    },
                                    Some(why) => Expected::Refused { shape, why },
                                },
                                (Err(c), Some(on)) => {
                                    code = Some(c);
                                    Expected::Blocked(on)
                                }
                                (Err(c), None) => {
                                    code = Some(c);
                                    Expected::Failed(c)
                                }
                            }
                        }
                        _ => Expected::Blocked(blocked.expect("an input that isn't built")),
                    };
                    steps.push((
                        RefStep {
                            identity: identity.clone(),
                            name: op.name(),
                        },
                        runs,
                        code,
                    ));
                    outcomes.push(outcome);
                    last.push(identity);
                }
            }
        }
        (outcomes, steps)
    }
}

fn kept_code(code: Option<ErrorCode>) -> bool {
    match code {
        None => true,
        Some(c) => matches!(
            c,
            ErrorCode::InvalidInput | ErrorCode::KernelFailed | ErrorCode::InvalidResult
        ),
    }
}

fn check_model(model: &Model, kinds: &[Kind], expected: &[Expected]) -> Result<(), TestCaseError> {
    prop_assert_eq!(model.features().len(), expected.len());
    for (i, ((fid_, outcome), want)) in model.features().iter().zip(expected).enumerate() {
        prop_assert_eq!(fid_, &id(&fid(i)));
        match (outcome, want) {
            (FeatureOutcome::Built { built, .. }, Expected::Built { shape, .. }) => {
                prop_assert_eq!(&built.shape, shape, "feature {}", i);
            }
            (FeatureOutcome::Failed(e), Expected::Failed(code)) => {
                prop_assert_eq!(e.code(), *code, "feature {}", i);
                let named = fid(i);
                prop_assert_eq!(e.feature(), Some(named.as_str()));
            }
            (FeatureOutcome::Failed(e), Expected::Refused { why, .. }) => {
                prop_assert_eq!(e.code(), ErrorCode::KernelFailed, "feature {}", i);
                let named = fid(i);
                prop_assert_eq!(e.feature(), Some(named.as_str()));
                prop_assert!(why.says(e.message()), "feature {}: {:?}", i, e);
            }
            (FeatureOutcome::Blocked { on }, Expected::Blocked(root)) => {
                prop_assert_eq!(on, &id(&fid(*root)), "feature {}", i);
            }
            (got, want) => prop_assert!(false, "feature {}: got {:?}, want {:?}", i, got, want),
        }
    }
    // Keys match exactly when the work does.
    let built: Vec<(usize, silico_core::recompute::Key, &String)> = model
        .features()
        .iter()
        .zip(expected)
        .enumerate()
        .filter_map(|(i, ((_, o), w))| match (o, w) {
            (FeatureOutcome::Built { key, .. }, Expected::Built { step, .. }) => {
                Some((i, *key, step))
            }
            _ => None,
        })
        .collect();
    for a in &built {
        for b in &built {
            prop_assert_eq!(a.1 == b.1, a.2 == b.2, "features {} and {}", a.0, b.0);
        }
    }
    // Bodies: built, and not consumed by a built boolean.
    let mut consumed = vec![false; kinds.len()];
    for (kind, want) in kinds.iter().zip(expected) {
        if let (Kind::Boolean { base, tool }, Expected::Built { .. }) = (kind, want) {
            consumed[*base] = true;
            consumed[*tool] = true;
        }
    }
    let bodies: Vec<FeatureId> = expected
        .iter()
        .enumerate()
        .filter(|(i, w)| matches!(w, Expected::Built { .. }) && !consumed[*i])
        .map(|(i, _)| id(&fid(i)))
        .collect();
    prop_assert_eq!(model.bodies(), bodies.as_slice());
    let failures = expected
        .iter()
        .filter(|w| matches!(w, Expected::Failed(_) | Expected::Refused { .. }))
        .count();
    prop_assert_eq!(model.errors().count(), failures);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    #[test]
    fn recompute_matches_a_sequential_evaluator_and_runs_exactly_the_new_steps(
        choices in prop::collection::vec((prop::bool::weighted(0.45), 0usize..16, 0usize..16), 1..12),
        edits in prop::collection::vec(prop::collection::vec(values(), 12), 3),
        size in prop_oneof![Just(1usize), Just(2), Just(8)],
    ) {
        let kinds = structure(&choices);
        let engine = engine(size);
        refusals(engine.kernel());
        let mut reference = Reference::new();
        // The steps with a result kept after the last publish: those kept since, while the
        // last two published plans use them.
        let mut known: BTreeSet<String> = BTreeSet::new();
        let mut previous_plan: BTreeSet<String> = BTreeSet::new();
        for values in &edits {
            let values = &values[..kinds.len()];
            let (expected, steps) = reference.evaluate(&kinds, values, &known);
            let before = engine.kernel().calls().len();
            let model = published(&engine, text_of(&kinds, values));
            check_model(&model, &kinds, &expected)?;
            // The calls: each step that runs and has no result kept, once; and of the steps
            // that may run (made from a refused feature's result before its verdict lands),
            // any, once.
            let mut want: Vec<&str> = Vec::new();
            let mut may: Vec<&str> = Vec::new();
            let mut seen = BTreeSet::new();
            for (step, runs, _) in &steps {
                if *runs != Runs::No
                    && !known.contains(&step.identity)
                    && seen.insert(step.identity.clone())
                {
                    if *runs == Runs::Yes {
                        want.push(step.name);
                    } else {
                        may.push(step.name);
                    }
                }
            }
            let mut got = calls_since(&engine, before);
            for name in &want {
                let at = got.iter().position(|g| g == name);
                prop_assert!(at.is_some(), "calls: {:?} didn't run among {:?}", name, got);
                if let Some(at) = at {
                    got.remove(at);
                }
            }
            for name in got {
                let at = may.iter().position(|m| *m == name);
                prop_assert!(at.is_some(), "calls: {:?} ran, which nothing needs", name);
                if let Some(at) = at {
                    may.remove(at);
                }
            }
            let plan: BTreeSet<String> = steps.iter().map(|(s, _, _)| s.identity.clone()).collect();
            known.extend(
                steps
                    .iter()
                    .filter(|(_, runs, code)| *runs == Runs::Yes && kept_code(*code))
                    .map(|(s, _, _)| s.identity.clone()),
            );
            known.retain(|identity| plan.contains(identity) || previous_plan.contains(identity));
            previous_plan = plan;
        }
    }
}
