//! The shell's own state, driven headless as the spike is (`tests/spike.rs`), on the fake
//! kernel: a document that can't be opened said as the core says it, the scale the viewport
//! is given drawn at, and a refused mesh read asked again by the window's own timer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, Window, px, size};
use silico_app_gpui::gpu::frame_size;
use silico_app_gpui::{Adapter, Shell, Start};
use silico_core::cache::Cache;
use silico_core::command::Sessions;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{Clients, Op};
use silico_core::sketch::SketchSolver;
use silico_core::views::NamedView;
use silico_core::{Error, ErrorCode};

mod common;
use common::{close, on_lavapipe, test_app};

/// How long any one wait here may take.
const PATIENCE: Duration = Duration::from_secs(30);

/// A block, the M2.1 example's.
const BLOCK: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;

/// Sessions on the fake kernel, its meshing refused while `refusing` is set.
fn sessions(
    dir: &std::path::Path,
    refusing: &Arc<AtomicBool>,
) -> Arc<Sessions<impl Clients + use<>>> {
    let kernel = Arc::new(FakeKernel::new(1).unwrap());
    let refuses = Arc::clone(refusing);
    kernel.refuse(move |op| {
        (matches!(op, Op::Tessellate { .. }) && refuses.load(Ordering::SeqCst))
            .then(|| Error::new(ErrorCode::WorkerCrashed, "the worker crashed meshing"))
    });
    let secret = dir.join("secret");
    let solver = FakeSketches::new();
    Arc::new(Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    ))
}

/// A window of the shell on `sessions`, started as `start` says, 800 × 600 points.
fn window<'a, P: Clients + 'static>(
    cx: &'a mut TestAppContext,
    sessions: &Arc<Sessions<P>>,
    start: Start,
) -> (&'a mut VisualTestContext, Entity<Shell<P>>) {
    cx.executor().allow_parking();
    cx.update(gpui_core::init);
    cx.update(|cx| {
        cx.text_system()
            .add_fonts(silico_app_gpui::fonts())
            .unwrap()
    });
    let made: Rc<RefCell<Option<Entity<Shell<P>>>>> = Rc::default();
    let keep = Rc::clone(&made);
    let sessions = Arc::clone(sessions);
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(sessions, start, cx));
        *keep.borrow_mut() = Some(shell.clone());
        gpui_core::Root::new(shell, window, cx)
    });
    let shell = made.borrow().clone().unwrap();
    vcx.simulate_resize(size(px(800.0), px(600.0)));
    (vcx, shell)
}

/// One frame: the shell asked to draw, and the app's queue run.
fn step<P: Clients + 'static>(vcx: &mut VisualTestContext, shell: &Entity<Shell<P>>) {
    vcx.update(|_, cx| shell.update(cx, |_, cx| cx.notify()));
    vcx.run_until_parked();
}

fn read<P: Clients + 'static, T>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    f: impl FnOnce(&Shell<P>, &Window) -> T,
) -> T {
    vcx.update(|window, cx| f(shell.read(cx), window))
}

/// Frames drawn till `done`, or the test failed naming `what`.
fn until<P: Clients + 'static>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    what: &str,
    done: impl Fn(&Shell<P>, &Window) -> bool,
) {
    let started = Instant::now();
    loop {
        step(vcx, shell);
        if read(vcx, shell, &done) {
            return;
        }
        assert!(
            started.elapsed() < PATIENCE,
            "waited {PATIENCE:?} till {what}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_document_that_cant_be_opened_is_the_shells_problem_in_the_cores_words() {
    on_lavapipe(
        "a_document_that_cant_be_opened_is_the_shells_problem_in_the_cores_words",
        || {
            let dir = tempfile::tempdir().unwrap();
            let refusing = Arc::new(AtomicBool::new(false));
            let sessions = sessions(dir.path(), &refusing);
            let missing = dir.path().join("missing.silico");
            // What the core says of it, asked apart.
            let said = sessions.open(&missing, false).wait().result.err().unwrap();
            let said = said.errors()[0].message().to_owned();
            assert!(!said.is_empty());
            let mut cx = test_app();
            let (vcx, shell) = window(
                &mut cx,
                &sessions,
                Start {
                    path: Some(missing),
                    view: NamedView::Top,
                    adapter: Adapter::Software,
                    scale: None,
                },
            );
            until(vcx, &shell, "the open is refused", |s, _| {
                s.problem().is_some()
            });
            assert_eq!(
                read(vcx, &shell, |s, _| s.problem().map(str::to_owned)),
                Some(said)
            );
            assert!(read(vcx, &shell, |s, _| s.timeline().entries().is_empty()));
            close(cx, shell);
        },
    );
}

#[test]
fn the_viewport_draws_at_the_scale_it_is_given() {
    on_lavapipe("the_viewport_draws_at_the_scale_it_is_given", || {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("block.silico");
        std::fs::write(&path, BLOCK).unwrap();
        let refusing = Arc::new(AtomicBool::new(false));
        let sessions = sessions(dir.path(), &refusing);
        let mut cx = test_app();
        let (vcx, shell) = window(
            &mut cx,
            &sessions,
            Start {
                path: Some(path),
                view: NamedView::Top,
                adapter: Adapter::Software,
                scale: Some(2.0),
            },
        );
        until(vcx, &shell, "the viewport is laid out", |s, _| {
            s.viewport_bounds().is_some() && s.viewport().size() != [0, 0]
        });
        assert_eq!(read(vcx, &shell, |s, window| s.scale(window)), 2.0);
        // Its frame two pixels a point, whatever the window's own scale.
        let (bounds, drawn) = read(vcx, &shell, |s, _| {
            (s.viewport_bounds().unwrap(), s.viewport().size())
        });
        let points = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        assert_eq!(drawn, frame_size(points.map(|side| side * 2.0)));
        close(cx, shell);
    });
}

#[test]
fn a_refused_mesh_read_is_asked_again_when_its_delay_is_up_with_no_frame_asked_for() {
    on_lavapipe(
        "a_refused_mesh_read_is_asked_again_when_its_delay_is_up_with_no_frame_asked_for",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            std::fs::write(&path, BLOCK).unwrap();
            let refusing = Arc::new(AtomicBool::new(true));
            let sessions = sessions(dir.path(), &refusing);
            let mut cx = test_app();
            let (vcx, shell) = window(
                &mut cx,
                &sessions,
                Start {
                    path: Some(path),
                    view: NamedView::Top,
                    adapter: Adapter::Software,
                    scale: None,
                },
            );
            until(vcx, &shell, "the mesh read is refused", |s, _| {
                s.viewport().ready() && s.viewport().retry_at().is_some()
            });
            let fault = read(vcx, &shell, |s, _| s.viewport().fault()).unwrap();
            assert!(fault.contains("the worker crashed meshing"), "{fault}");
            assert_eq!(read(vcx, &shell, |s, _| s.viewport().bodies()), 0);
            // Meshed from now on. No frame is asked for here: only the window's own timer,
            // set for the retry, wakes it once the delay is up (by the clock the viewport
            // reads, and by the test's, which GPUI's timers keep).
            refusing.store(false, Ordering::SeqCst);
            let due = read(vcx, &shell, |s, _| s.viewport().retry_at()).unwrap();
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            let started = Instant::now();
            while read(vcx, &shell, |s, _| s.viewport().bodies()) == 0 {
                assert!(
                    started.elapsed() < PATIENCE,
                    "the refused read was never asked again"
                );
                vcx.executor().advance_clock(Duration::from_secs(1));
                vcx.run_until_parked();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(read(vcx, &shell, |s, _| s.viewport().fault()), None);
            close(cx, shell);
        },
    );
}
