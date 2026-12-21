//! The shell's own state, driven headless as the spike is (`tests/spike.rs`), on the fake
//! kernel: a document that can't be opened said as the core says it, the scale the viewport
//! is given drawn at, and a refused mesh read asked again by the window's own timer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton,
    ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point,
    px, size,
};
use silico_app_gpui::gpu::{Element, frame_size};
use silico_app_gpui::{Adapter, Shell, Start};
use silico_core::command::Sessions;
use silico_core::document::FeatureId;
use silico_core::kernel::Clients;
use silico_core::views::NamedView;

mod common;
use common::fake::{BLOCK, sessions};
use common::{close, on_lavapipe, test_app};

/// How long any one wait here may take.
const PATIENCE: Duration = Duration::from_secs(30);

/// Two blocks apart: two bodies.
const TWO_BLOCKS: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10},
    {"id": "m3q8zz1a", "type": "box", "v": 1, "name": "Other block", "position": [100, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;

/// A window of the shell on `sessions`, started as `start` says, 800 × 600 points.
fn window<'a, P: Clients + 'static>(
    cx: &'a mut TestAppContext,
    sessions: &Arc<Sessions<P>>,
    start: Start,
) -> (&'a mut VisualTestContext, Entity<Shell<P>>) {
    window_of(cx, sessions, start, false)
}

/// Where [`Covered`]'s square is, in the window's points: over the viewport, clear of its
/// Home and its nav bar.
const COVER: [f32; 4] = [100.0, 100.0, 100.0, 100.0];

/// The shell under a square ([`COVER`]) that stops the mouse's moves and primary releases
/// over it from reaching anything under it, as an element over the viewport may.
struct Covered<P: Clients + 'static> {
    shell: Entity<Shell<P>>,
}

impl<P: Clients + 'static> Render for Covered<P> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let [x, y, width, height] = COVER;
        div()
            .relative()
            .size_full()
            .child(self.shell.clone())
            .child(
                div()
                    .id("cover")
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(width))
                    .h(px(height))
                    .on_mouse_move(|_, _, cx| cx.stop_propagation())
                    .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            )
    }
}

/// [`window`]'s, the shell under [`Covered`]'s square if `covered`.
fn window_of<'a, P: Clients + 'static>(
    cx: &'a mut TestAppContext,
    sessions: &Arc<Sessions<P>>,
    start: Start,
    covered: bool,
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
        if covered {
            let covered = cx.new(|_| Covered { shell });
            gpui_core::Root::new(covered, window, cx)
        } else {
            gpui_core::Root::new(shell, window, cx)
        }
    });
    let shell = made.borrow().clone().unwrap();
    vcx.simulate_resize(size(px(800.0), px(600.0)));
    (vcx, shell)
}

/// The window's next frame delivered: how many asked for it.
fn next_frames(vcx: &mut VisualTestContext) -> usize {
    vcx.update(|window, cx| window.simulate_next_frame(cx))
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
                scale: Some(3.0),
            },
        );
        until(vcx, &shell, "the viewport is laid out", |s, _| {
            s.viewport_bounds().is_some() && s.viewport().size() != [0, 0]
        });
        // GPUI's test window is 2 pixels a point: the scale given isn't the window's.
        assert_eq!(read(vcx, &shell, |_, window| window.scale_factor()), 2.0);
        assert_eq!(read(vcx, &shell, |s, window| s.scale(window)), 3.0);
        // Its frame three pixels a point, whatever the window's own scale.
        let (bounds, drawn) = read(vcx, &shell, |s, _| {
            (s.viewport_bounds().unwrap(), s.viewport().size())
        });
        let points = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
        assert_eq!(drawn, frame_size(points.map(|side| side * 3.0)));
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

/// The window's shell on `sessions`, its document at `path` opened, its meshes refused (by
/// `refusing`, set) till the device is ready and `ready` has run on the viewport's device,
/// then read once the refused read's delay is up: one body or more, drawn.
fn read_after<P: Clients + 'static>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    refusing: &AtomicBool,
    ready: impl FnOnce(&mut silico_app_gpui::gpu::Gpu),
) {
    until(vcx, shell, "the mesh read is refused", |s, _| {
        s.viewport().ready() && s.viewport().retry_at().is_some()
    });
    vcx.update(|_, cx| {
        shell.update(cx, |s, _| ready(s.viewport_mut().gpu_mut().unwrap()));
    });
    refusing.store(false, Ordering::SeqCst);
    let due = read(vcx, shell, |s, _| s.viewport().retry_at()).unwrap();
    std::thread::sleep(due.saturating_duration_since(Instant::now()));
    let started = Instant::now();
    while read(vcx, shell, |s, _| s.viewport().bodies()) == 0 {
        assert!(started.elapsed() < PATIENCE, "the meshes were never read");
        vcx.executor().advance_clock(Duration::from_secs(1));
        vcx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The bodies (numbered 1 to 16) the viewport's device holds.
fn held<P: Clients + 'static>(vcx: &mut VisualTestContext, shell: &Entity<Shell<P>>) -> Vec<u32> {
    read(vcx, shell, |s, _| {
        let gpu = s.viewport().gpu().unwrap();
        (1..=16).filter(|&body| gpu.holds(body)).collect()
    })
}

#[test]
fn a_body_the_model_no_longer_has_is_let_go_by_the_device() {
    on_lavapipe(
        "a_body_the_model_no_longer_has_is_let_go_by_the_device",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("blocks.silico");
            std::fs::write(&path, TWO_BLOCKS).unwrap();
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
                    scale: None,
                },
            );
            until(vcx, &shell, "both blocks are uploaded", |s, _| {
                s.viewport().bodies() == 2
                    && s.viewport()
                        .gpu()
                        .is_some_and(|gpu| (1..=16).filter(|&b| gpu.holds(b)).count() == 2)
            });
            let before = held(vcx, &shell);
            assert_eq!(before.len(), 2, "{before:?}");
            // The other block removed: its body is gone from the next read, and the device.
            let id = read(vcx, &shell, |s, _| s.session().cloned()).unwrap();
            let reads = read(vcx, &shell, |s, _| s.viewport().reads());
            let revision = sessions.status(&id).session.unwrap().revision;
            sessions
                .remove_feature(&id, revision, FeatureId::new("m3q8zz1a").unwrap())
                .wait()
                .result
                .unwrap();
            until(vcx, &shell, "the model is read again", |s, _| {
                s.viewport().reads() > reads
            });
            assert_eq!(read(vcx, &shell, |s, _| s.viewport().bodies()), 1);
            let after = held(vcx, &shell);
            assert_eq!(after.len(), 1, "{after:?}");
            assert!(before.contains(&after[0]), "{before:?} then {after:?}");
            close(cx, shell);
        },
    );
}

#[test]
fn faces_past_a_frames_budget_are_made_over_the_frames_after() {
    on_lavapipe(
        "faces_past_a_frames_budget_are_made_over_the_frames_after",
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
            // One face a frame (a budget of 1 makes one face, and no more). No frame was drawn
            // before the block was read: there was no camera to draw with.
            read_after(vcx, &shell, &refusing, |gpu| gpu.set_upload_budget(1));
            let faces = read(vcx, &shell, |s, _| {
                let body = (1..=16)
                    .find(|&b| s.viewport().gpu().unwrap().holds(b))
                    .unwrap();
                (1..)
                    .take_while(|&n| s.viewport().name_of(body, Element::Face(n)).is_some())
                    .count() as u64
            });
            assert!(faces > 1, "a block of {faces} faces");
            let uploading = |vcx: &mut VisualTestContext| {
                read(vcx, &shell, |s, _| s.viewport().gpu().unwrap().uploading())
            };
            // From here only the frames the window asks for: each draws, and makes one face,
            // while faces are left, and the viewport keeps asking for them till none is.
            let started = Instant::now();
            loop {
                vcx.run_until_parked();
                if !uploading(vcx) {
                    break;
                }
                assert!(
                    next_frames(vcx) > 0,
                    "faces are left to make, and the viewport asked for no frame"
                );
                assert!(
                    started.elapsed() < PATIENCE,
                    "the faces were never all made"
                );
            }
            // A face a frame: as many frames as the block has faces.
            assert_eq!(read(vcx, &shell, |s, _| s.viewport().frames()), faces);
            close(cx, shell);
        },
    );
}

#[test]
fn a_move_an_element_over_the_viewport_keeps_doesnt_turn_it_and_a_release_there_ends_the_drag() {
    on_lavapipe(
        "a_move_an_element_over_the_viewport_keeps_doesnt_turn_it_and_a_release_there_ends_the_drag",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            std::fs::write(&path, BLOCK).unwrap();
            let refusing = Arc::new(AtomicBool::new(false));
            let sessions = sessions(dir.path(), &refusing);
            let mut cx = test_app();
            let (vcx, shell) = window_of(
                &mut cx,
                &sessions,
                Start {
                    path: Some(path),
                    view: NamedView::Top,
                    adapter: Adapter::Software,
                    scale: None,
                },
                true,
            );
            until(vcx, &shell, "the block is read", |s, _| {
                s.viewport().bodies() == 1 && s.viewport().camera().is_some()
            });
            let bounds = read(vcx, &shell, |s, _| s.viewport_bounds()).unwrap();
            let [x, y, width, height] = COVER;
            let (right, bottom) = (x + width, y + height);
            assert!(
                f32::from(bounds.origin.x) < x
                    && f32::from(bounds.origin.y) < y
                    && right + 300.0 < f32::from(bounds.origin.x + bounds.size.width)
                    && bottom < f32::from(bounds.origin.y + bounds.size.height),
                "the square isn't over the viewport: {bounds:?}"
            );
            let camera = |vcx: &mut VisualTestContext| {
                read(vcx, &shell, |s, _| s.viewport().camera().cloned()).unwrap()
            };
            let at = |dx: f32, dy: f32| point(px(right + dx), px(y + dy));
            // A primary drag orbits, with Orbit on.
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.toggle_orbit(cx)));
            step(vcx, &shell);
            let before = camera(vcx);
            vcx.simulate_mouse_down(at(100.0, 50.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(at(120.0, 60.0), MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            let orbited = camera(vcx);
            assert_ne!(
                orbited, before,
                "the drag past the square didn't turn the view"
            );
            // Over the square, which keeps the move: the view doesn't turn.
            let over = point(px(x + width / 2.0), px(y + height / 2.0));
            vcx.simulate_mouse_move(over, MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(
                camera(vcx),
                orbited,
                "a move the square kept turned the view"
            );
            // Released over it, which keeps the release from what's under it: the drag ends
            // all the same, as a release anywhere ends one, and a move after it turns nothing.
            vcx.simulate_mouse_up(over, MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            vcx.simulate_mouse_move(at(140.0, 70.0), None, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(camera(vcx), orbited, "the drag went on after its release");
            close(cx, shell);
        },
    );
}
