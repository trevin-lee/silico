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
use silico_app_gpui::missing::Missing;
use silico_app_gpui::{Adapter, Shell, Start, actions};
use silico_core::command::{SessionId, Sessions};
use silico_core::document::FeatureId;
use silico_core::fake::FakeKernel;
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_ui::pane_widths::{KeptLayout, Widths};

mod common;
use common::fake::{BLOCK, edit, sessions, sessions_on};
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

/// A window of the shell on `sessions`, started as `start` says, 1344 × 634 points: the canvas
/// 800 × 540 of them, past the browser (248), the properties (296), the top bar (30), the
/// timeline (40), and the status bar (24).
fn window<'a, P: Clients + 'static>(
    cx: &'a mut TestAppContext,
    sessions: &Arc<Sessions<P>>,
    start: Start,
) -> (&'a mut VisualTestContext, Entity<Shell<P>>) {
    window_of(cx, sessions, start, false)
}

/// Where [`Covered`]'s square is, in the window's points: over the viewport, clear of its
/// Home and its nav bar.
const COVER: [f32; 4] = [348.0, 130.0, 100.0, 100.0];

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
        actions::install(&shell, window, cx);
        *keep.borrow_mut() = Some(shell.clone());
        if covered {
            let covered = cx.new(|_| Covered { shell });
            gpui_core::Root::new(covered, window, cx)
        } else {
            gpui_core::Root::new(shell, window, cx)
        }
    });
    let shell = made.borrow().clone().unwrap();
    vcx.simulate_resize(size(px(1344.0), px(634.0)));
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
            // Its message, and what it suggests.
            let said = &said.errors()[0];
            let said = format!("{} ({})", said.message(), said.suggestion().unwrap());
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

/// The shell on no file, drawn by lavapipe.
fn untitled() -> Start {
    Start {
        path: None,
        view: NamedView::Top,
        adapter: Adapter::Software,
        scale: None,
    }
}

/// Where the element `selector` names was drawn: its left, its top, its width, its height.
fn drawn(vcx: &mut VisualTestContext, selector: &'static str) -> Option<[f32; 4]> {
    let bounds = vcx.debug_bounds(selector)?;
    Some([
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
    ])
}

/// A click on the element `selector` names.
fn press<P: Clients + 'static>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    selector: &'static str,
) {
    let at = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} isn't drawn"))
        .center();
    vcx.simulate_click(at, Modifiers::none());
    step(vcx, shell);
}

/// Whether what's drawn says `words` to a screen reader.
fn says(vcx: &mut VisualTestContext, words: &str) -> bool {
    let tree = vcx.update(|window, _| window.debug_a11y_tree_json());
    tree.is_some_and(|tree| tree.contains(words))
}

/// Waited till `file` holds `text`.
fn kept_as(file: &std::path::Path, text: &str) {
    let started = Instant::now();
    while std::fs::read_to_string(file).unwrap() != text {
        assert!(started.elapsed() < PATIENCE, "never kept: {text}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The layout kept in `file`, read.
fn kept_in(file: &std::path::Path) -> KeptLayout {
    KeptLayout::at(file.to_path_buf())
}

#[test]
fn the_panes_are_laid_out_as_they_were_left_and_what_the_person_changes_is_kept() {
    on_lavapipe(
        "the_panes_are_laid_out_as_they_were_left_and_what_the_person_changes_is_kept",
        || {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("pane-widths");
            std::fs::write(&file, "silico pane-widths 1\nbrowser 260\nproperties 300\n").unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = window(&mut cx, &sessions, untitled());
            step(vcx, &shell);
            // The prototype's widths, till the file is read: 248 and 296 of 1344; under the
            // top bar's 30, over the timeline's 40 and the status bar's 24, 540 of 634.
            assert_eq!(
                drawn(vcx, "columns-pane-0"),
                Some([0.0, 30.0, 248.0, 540.0])
            );
            assert_eq!(
                drawn(vcx, "columns-pane-2"),
                Some([1048.0, 30.0, 296.0, 540.0])
            );
            assert_eq!(drawn(vcx, "viewport"), Some([248.0, 30.0, 800.0, 540.0]));
            assert_eq!(drawn(vcx, "rows-pane-1"), Some([0.0, 570.0, 1344.0, 40.0]));
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.keep_layout(kept_in(&file), cx)));
            until(vcx, &shell, "the widths are read", |s, _| {
                s.kept().widths.browser == 260.0
            });
            step(vcx, &shell);
            assert_eq!(drawn(vcx, "viewport"), Some([260.0, 30.0, 784.0, 540.0]));

            // The browser's border dragged 40 right, and past its least, 200, the other way.
            let drag = |vcx: &mut VisualTestContext, from: f32, to: f32| {
                let at = |x: f32| point(px(x), px(300.0));
                vcx.simulate_mouse_down(at(from), MouseButton::Left, Modifiers::none());
                step(vcx, &shell);
                vcx.simulate_mouse_move(at(to), MouseButton::Left, Modifiers::none());
                step(vcx, &shell);
                vcx.simulate_mouse_up(at(to), MouseButton::Left, Modifiers::none());
                step(vcx, &shell);
            };
            drag(vcx, 259.5, 299.5);
            assert_eq!(drawn(vcx, "viewport"), Some([300.0, 30.0, 744.0, 540.0]));
            // The properties' border, at 1044, dragged 20 left: 20 wider.
            drag(vcx, 1044.5, 1024.5);
            assert_eq!(drawn(vcx, "viewport"), Some([300.0, 30.0, 724.0, 540.0]));
            let widths = Widths {
                browser: 300.0,
                properties: 320.0,
            };
            assert_eq!(read(vcx, &shell, |s, _| s.kept().widths), widths);

            // Collapsed to its strip, 28, the canvas taking the rest; shown again as it was.
            press(vcx, &shell, "browser-collapse");
            assert_eq!(drawn(vcx, "viewport"), Some([28.0, 30.0, 996.0, 540.0]));
            press(vcx, &shell, "browser-show");
            assert_eq!(drawn(vcx, "viewport"), Some([300.0, 30.0, 724.0, 540.0]));
            press(vcx, &shell, "browser-collapse");

            // The next window opens so.
            kept_as(
                &file,
                "silico pane-widths 1\nbrowser 300\nproperties 320\nbrowser collapsed\n",
            );
            // Dragged past the browser's least, 200, it stops there; let go outside the window,
            // the drag ends all the same.
            press(vcx, &shell, "browser-show");
            drag(vcx, 299.5, 60.0);
            assert_eq!(drawn(vcx, "viewport"), Some([200.0, 30.0, 824.0, 540.0]));
            drag(vcx, 199.5, -50.0);
            vcx.simulate_mouse_move(point(px(400.0), px(300.0)), None, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(drawn(vcx, "viewport"), Some([200.0, 30.0, 824.0, 540.0]));
            // The window at its least, 772: the panes at theirs, 200 and 232, the canvas 340.
            vcx.simulate_resize(size(px(772.0), px(634.0)));
            step(vcx, &shell);
            step(vcx, &shell);
            assert_eq!(drawn(vcx, "viewport"), Some([200.0, 30.0, 340.0, 540.0]));
            vcx.simulate_resize(size(px(1344.0), px(634.0)));
            step(vcx, &shell);
            let widths = Widths {
                browser: 200.0,
                properties: 320.0,
            };
            assert_eq!(read(vcx, &shell, |s, _| s.kept().widths), widths);
            kept_as(&file, "silico pane-widths 1\nbrowser 200\nproperties 320\n");
            // A file read after the person has laid the panes out changes nothing.
            std::fs::write(&file, "silico pane-widths 1\nbrowser 260\nproperties 300\n").unwrap();
            let (answered, answer) = std::sync::mpsc::channel();
            let late = KeptLayout::reading(
                file.clone(),
                Box::new(move |file| {
                    let read = std::fs::read(file).ok();
                    answered.send(()).unwrap();
                    read
                }),
            );
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.keep_layout(late, cx)));
            answer.recv_timeout(PATIENCE).unwrap();
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(10));
                step(vcx, &shell);
            }
            assert_eq!(read(vcx, &shell, |s, _| s.kept().widths), widths);
            close(cx, shell);
        },
    );
}

#[test]
fn a_document_is_made_edited_saved_and_closed_by_the_keys_and_the_dialogs() {
    on_lavapipe(
        "a_document_is_made_edited_saved_and_closed_by_the_keys_and_the_dialogs",
        || {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join("two.silico"), TWO_BLOCKS).unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = window(&mut cx, &sessions, untitled());
            vcx.simulate_accessibility_activation();
            step(vcx, &shell);
            assert!(read(vcx, &shell, |s, _| s.session().is_none()));
            // Nothing to save or close, and nothing is.
            for key in ["s", "w", "shift-s"] {
                command(vcx, key);
            }
            step(vcx, &shell);
            assert!(!vcx.did_prompt_for_new_path());

            command(vcx, "n");
            until(vcx, &shell, "the part is made", |s, _| {
                s.session().is_some()
            });
            step(vcx, &shell);
            assert!(drawn(vcx, "document-s1").is_some());
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            edit(&sessions, &id, 41);
            until(vcx, &shell, "the block is listed", |s, _| {
                s.timeline().entries().len() == 1
            });
            step(vcx, &shell);
            assert!(says(vcx, "Untitled*"));

            // Saved where the dialog says.
            command(vcx, "s");
            step(vcx, &shell);
            assert!(vcx.did_prompt_for_new_path());
            let to = dir.path().join("part.silico");
            vcx.simulate_new_path_selection(|_| Some(to.clone()));
            let written = to.clone();
            until(vcx, &shell, "the part is saved", |_, _| written.exists());
            let started = Instant::now();
            while !says(vcx, "Saved part.silico (revision ") {
                assert!(started.elapsed() < PATIENCE, "the save was never said");
                std::thread::sleep(Duration::from_millis(10));
                step(vcx, &shell);
            }
            assert!(!says(vcx, "part.silico*"));

            // Another opened by its button, in place of it; the first again by its own.
            until(vcx, &shell, "the block is read", |s, _| {
                s.viewport().bodies() == 1
            });
            press(vcx, &shell, "file-open");
            assert!(vcx.did_prompt_for_paths());
            let two = dir.path().join("two.silico");
            vcx.simulate_path_prompt_response(|options| {
                assert!(options.files && !options.directories && !options.multiple);
                Some(vec![two])
            });
            until(vcx, &shell, "the two blocks are read", |s, _| {
                s.viewport().bodies() == 2 && s.timeline().entries().len() == 2
            });
            let moved =
                vcx.update(|_, cx| {
                    shell.update(cx, |s, _| {
                        let viewport = s.viewport_mut();
                        assert!(viewport.navigate(|camera| {
                            silico_render::navigate::orbit(camera, 30.0, 10.0)
                        }));
                        viewport.camera().cloned()
                    })
                });
            press(vcx, &shell, "document-s1");
            assert_eq!(read(vcx, &shell, |s, _| s.session().copied()), Some(id));
            until(vcx, &shell, "the block is read again", |s, _| {
                s.viewport().bodies() == 1 && s.timeline().entries().len() == 1
            });
            // Of the others' bodies the device holds none.
            until(vcx, &shell, "the block alone is held", |s, _| {
                s.viewport()
                    .gpu()
                    .is_some_and(|gpu| (1..=16).filter(|&b| gpu.holds(b)).count() == 1)
            });
            assert_ne!(
                read(vcx, &shell, |s, _| s.viewport().camera().cloned()),
                moved
            );
            press(vcx, &shell, "document-s2");
            assert_eq!(
                read(vcx, &shell, |s, _| s.viewport().camera().cloned()),
                moved
            );

            // Closed: nothing asked of the one with no edits, and the other shown.
            command(vcx, "w");
            until(vcx, &shell, "the two blocks are closed", |s, _| {
                s.session() == Some(&id)
            });
            step(vcx, &shell);
            assert!(drawn(vcx, "document-s2").is_none());
            close(cx, shell);
        },
    );
}

#[test]
fn the_window_closes_once_the_person_has_answered_for_its_unsaved_edits() {
    on_lavapipe(
        "the_window_closes_once_the_person_has_answered_for_its_unsaved_edits",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            std::fs::write(&path, BLOCK).unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let start = Start {
                path: Some(path.clone()),
                ..untitled()
            };
            let (vcx, shell) = window(&mut cx, &sessions, start);
            vcx.simulate_accessibility_activation();
            until(vcx, &shell, "it's open", |s, _| s.session().is_some());
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            edit(&sessions, &id, 41);
            step(vcx, &shell);

            // Each question in its words, and Escape or Cancel leaving all as it was.
            for (keys, title, said) in [
                (
                    "q",
                    "Save changes before quitting?",
                    "Unsaved: block.silico. Quitting without saving drops their edits.",
                ),
                (
                    "w",
                    "Save changes to block.silico before closing?",
                    "It has unsaved edits. Closing without saving drops them.",
                ),
            ] {
                command(vcx, keys);
                step(vcx, &shell);
                assert!(drawn(vcx, "gpui-core-dialog").is_some(), "{keys}");
                assert!(says(vcx, title) && says(vcx, said), "{keys}");
                // Asked, nothing else is done.
                command(vcx, "n");
                vcx.simulate_keystrokes("escape");
                step(vcx, &shell);
                assert!(!says(vcx, title), "{keys}");
                assert!(!says(vcx, "Untitled"));
            }
            press(vcx, &shell, "file-revert");
            assert!(says(vcx, "Revert block.silico to saved?"));
            press(vcx, &shell, "asking-cancel");
            assert!(!says(vcx, "Revert block.silico to saved?"));

            // The window's own close asks too, and it closes once the edits are saved.
            assert!(!vcx.simulate_close());
            step(vcx, &shell);
            assert!(says(vcx, "Save changes before quitting?"));
            let save = vcx.debug_bounds("asking-save").unwrap().center();
            vcx.simulate_click(save, Modifiers::none());
            let started = Instant::now();
            while !vcx.windows().is_empty() {
                assert!(started.elapsed() < PATIENCE, "the window never closed");
                std::thread::sleep(Duration::from_millis(10));
                shell.update(vcx, |_, cx| cx.notify());
                vcx.run_until_parked();
            }
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains("\"length\": 41"), "{text}");
            close(cx, shell);
        },
    );
}

#[test]
fn a_window_says_each_worker_missing() {
    let mut cx = test_app();
    cx.update(|cx| {
        gpui_core::init(cx);
        cx.text_system()
            .add_fonts(silico_app_gpui::fonts())
            .unwrap();
    });
    let (_, vcx) = cx.add_window_view(|_, _| {
        Missing::new([
            "there's no kernel worker".to_owned(),
            "nor a STEP one".to_owned(),
        ])
    });
    vcx.simulate_accessibility_activation();
    vcx.update(|window, _| window.refresh());
    vcx.run_until_parked();
    assert!(says(vcx, "there's no kernel worker") && says(vcx, "nor a STEP one"));
    assert!(vcx.debug_bounds("missing-quit").is_some());
    cx.quit();
}

/// `key` pressed with Cmd on macOS, or Ctrl elsewhere.
fn command(vcx: &mut VisualTestContext, key: &str) {
    let held = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    vcx.simulate_keystrokes(&format!("{held}-{key}"));
}

/// The shell's window on the block in `dir`'s `block.silico`, open and edited to be 41 long.
fn edited_block<'a, P: Clients + 'static>(
    cx: &'a mut TestAppContext,
    dir: &std::path::Path,
    sessions: &Arc<Sessions<P>>,
) -> (&'a mut VisualTestContext, Entity<Shell<P>>, SessionId) {
    let path = dir.join("block.silico");
    std::fs::write(&path, BLOCK).unwrap();
    let start = Start {
        path: Some(path),
        ..untitled()
    };
    let (vcx, shell) = window(cx, sessions, start);
    vcx.simulate_accessibility_activation();
    until(vcx, &shell, "it's open", |s, _| s.session().is_some());
    let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
    edit(sessions, &id, 41);
    step(vcx, &shell);
    (vcx, shell, id)
}

/// Frames drawn till what's drawn says `words`.
fn until_says<P: Clients + 'static>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    words: &str,
) {
    let started = Instant::now();
    while !says(vcx, words) {
        assert!(started.elapsed() < PATIENCE, "never said: {words}");
        std::thread::sleep(Duration::from_millis(10));
        step(vcx, shell);
    }
}

#[test]
fn each_questions_buttons_do_what_they_say_and_shift_s_asks_for_a_file() {
    on_lavapipe(
        "each_questions_buttons_do_what_they_say_and_shift_s_asks_for_a_file",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell, id) = edited_block(&mut cx, dir.path(), &sessions);
            let length = |name: &str| {
                let text = std::fs::read_to_string(dir.path().join(name)).unwrap();
                [40, 41, 42]
                    .into_iter()
                    .find(|n| text.contains(&format!("\"length\": {n}")))
            };
            // Reverted: the edits gone, and nothing to save or revert.
            press(vcx, &shell, "file-revert");
            press(vcx, &shell, "asking-go");
            until(vcx, &shell, "it's reverted", |_, _| {
                sessions.status(&id).result.unwrap().transaction.is_none()
            });
            step(vcx, &shell);
            let started = Instant::now();
            while says(vcx, "block.silico*") {
                assert!(started.elapsed() < PATIENCE, "its edits are still shown");
                std::thread::sleep(Duration::from_millis(10));
                step(vcx, &shell);
            }
            press(vcx, &shell, "file-revert");
            assert!(!says(vcx, "Revert block.silico to saved?"));

            // Saved as a file that's there: asked about, and replaced.
            edit(&sessions, &id, 42);
            step(vcx, &shell);
            std::fs::write(dir.path().join("taken.silico"), BLOCK).unwrap();
            command(vcx, "shift-s");
            assert!(vcx.did_prompt_for_new_path());
            let taken = dir.path().join("taken");
            vcx.simulate_new_path_selection(|_| Some(taken));
            until_says(vcx, &shell, "Replace the file?");
            assert_eq!(length("taken.silico"), Some(40));
            press(vcx, &shell, "asking-go");
            until_says(vcx, &shell, "Saved taken.silico (revision ");
            assert_eq!(length("taken.silico"), Some(42));

            // Closed without saving.
            edit(&sessions, &id, 41);
            step(vcx, &shell);
            command(vcx, "w");
            step(vcx, &shell);
            press(vcx, &shell, "asking-go");
            until(vcx, &shell, "it's closed", |s, _| s.session().is_none());
            assert_eq!(length("taken.silico"), Some(42));
            assert!(sessions.status(&id).result.is_err());
            close(cx, shell);
        },
    );
}

#[test]
fn what_a_command_asks_brings_the_window_forward() {
    on_lavapipe("what_a_command_asks_brings_the_window_forward", || {
        let dir = tempfile::tempdir().unwrap();
        let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
        let mut cx = test_app();
        let (vcx, shell, _) = edited_block(&mut cx, dir.path(), &sessions);
        let active =
            |vcx: &mut VisualTestContext| read(vcx, &shell, |_, window| window.is_window_active());
        vcx.deactivate_window();
        step(vcx, &shell);
        assert!(!active(vcx));
        // Quit from the menu bar, with another window in front.
        command(vcx, "q");
        step(vcx, &shell);
        assert!(says(vcx, "Save changes before quitting?"));
        assert!(active(vcx));
        // Asked already, it stays where it's then put.
        vcx.deactivate_window();
        step(vcx, &shell);
        assert!(!active(vcx));
        close(cx, shell);
    });
}

#[test]
fn a_document_closes_while_its_rebuild_is_still_running() {
    on_lavapipe(
        "a_document_closes_while_its_rebuild_is_still_running",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            std::fs::write(&path, BLOCK).unwrap();
            let kernel = Arc::new(FakeKernel::new(1).unwrap());
            let held = kernel.hold(|_| true);
            let sessions = sessions_on(dir.path(), kernel);
            let mut cx = test_app();
            let start = Start {
                path: Some(path),
                ..untitled()
            };
            let (vcx, shell) = window(&mut cx, &sessions, start);
            until(vcx, &shell, "its timeline is being read", |s, _| {
                s.session().is_some() && s.timeline().busy()
            });
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            // Its panes wait on the rebuild, which waits on the kernel: the close on neither.
            command(vcx, "w");
            until(vcx, &shell, "it's closed", |s, _| s.session().is_none());
            assert!(sessions.status(&id).result.is_err());
            drop(held);
            close(cx, shell);
        },
    );
}

#[test]
fn the_documents_are_looked_after_with_no_window_drawn() {
    on_lavapipe(
        "the_documents_are_looked_after_with_no_window_drawn",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            std::fs::write(&path, BLOCK).unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            cx.executor().allow_parking();
            let start = Start {
                path: Some(path),
                ..untitled()
            };
            // In no window, so nothing draws it: only the core's wakes have it take its answers.
            let shell = cx.new(|cx| Shell::new(Arc::clone(&sessions), start, cx));
            let started = Instant::now();
            while cx.read(|cx| shell.read(cx).session().is_none()) {
                assert!(started.elapsed() < PATIENCE, "the open was never taken");
                std::thread::sleep(Duration::from_millis(10));
                cx.run_until_parked();
            }
            close(cx, shell);
        },
    );
}

#[test]
fn a_quit_macos_asks_for_is_refused_till_the_person_has_answered_for_their_edits() {
    on_lavapipe(
        "a_quit_macos_asks_for_is_refused_till_the_person_has_answered_for_their_edits",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell, _) = edited_block(&mut cx, dir.path(), &sessions);
            let may_end = vcx.update(|window, cx| actions::may_end(&shell, window, cx));
            // Asked while GPUI is in the middle of something, it's refused, and asked about as
            // soon as GPUI is free, the window brought forward: one alone, and one after it.
            for _ in 0..2 {
                vcx.deactivate_window();
                vcx.update(|_, _| assert!(!may_end()));
                step(vcx, &shell);
                assert!(says(vcx, "Save changes before quitting?"));
                assert!(read(vcx, &shell, |s, _| s.is_asking()));
                assert!(read(vcx, &shell, |_, window| window.is_window_active()));
                press(vcx, &shell, "asking-cancel");
                step(vcx, &shell);
                assert!(!read(vcx, &shell, |s, _| s.is_asking()));
            }
            // Nothing the core has to say is on its way: its wake would find the app borrowed too.
            until(vcx, &shell, "the device is ready, and nothing's read", |s, _| {
                s.viewport().ready() && !s.viewport().busy() && !s.timeline().busy()
            });
            // Still busy when what's queued is run, it's asked about after a while, not dropped.
            let executor = vcx.executor();
            vcx.update(|_, _| {
                assert!(!may_end());
                executor.run_until_parked();
            });
            step(vcx, &shell);
            assert!(!read(vcx, &shell, |s, _| s.is_asking()));
            executor.advance_clock(Duration::from_millis(50));
            step(vcx, &shell);
            assert!(says(vcx, "Save changes before quitting?"));
            press(vcx, &shell, "asking-cancel");
            step(vcx, &shell);
            // Refused, and asked as Silico's own Quit asks; asked again, the question stays, one.
            // Each time the window is brought forward to ask it, wherever it was put meanwhile.
            for _ in 0..2 {
                vcx.deactivate_window();
                assert!(!may_end());
                step(vcx, &shell);
                assert!(says(vcx, "Save changes before quitting?"));
                assert!(read(vcx, &shell, |_, window| window.is_window_active()));
            }
            press(vcx, &shell, "asking-cancel");
            assert!(!read(vcx, &shell, |s, _| s.is_asking()));
            assert_eq!(vcx.windows().len(), 1);
            // Quit without saving: the window closes, and then the app may end.
            assert!(!may_end());
            step(vcx, &shell);
            let go = vcx.debug_bounds("asking-go").unwrap().center();
            vcx.simulate_click(go, Modifiers::none());
            let started = Instant::now();
            while !vcx.windows().is_empty() {
                assert!(started.elapsed() < PATIENCE, "the window never closed");
                std::thread::sleep(Duration::from_millis(10));
                shell.update(vcx, |_, cx| cx.notify());
                vcx.run_until_parked();
            }
            assert!(may_end());
            let text = std::fs::read_to_string(dir.path().join("block.silico")).unwrap();
            assert_eq!(text, BLOCK);
            close(cx, shell);
        },
    );
}

#[test]
fn a_quit_macos_asks_for_goes_ahead_at_once_with_nothing_unsaved() {
    on_lavapipe(
        "a_quit_macos_asks_for_goes_ahead_at_once_with_nothing_unsaved",
        || {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("block.silico");
            std::fs::write(&path, BLOCK).unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let start = Start {
                path: Some(path),
                ..untitled()
            };
            let (vcx, shell) = window(&mut cx, &sessions, start);
            until(vcx, &shell, "it's open", |s, _| s.session().is_some());
            let may_end = vcx.update(|window, cx| actions::may_end(&shell, window, cx));
            assert!(may_end());
            close(cx, shell);
        },
    );
}

#[test]
fn a_quit_asked_for_again_while_a_file_dialog_holds_it_brings_the_window_forward() {
    on_lavapipe(
        "a_quit_asked_for_again_while_a_file_dialog_holds_it_brings_the_window_forward",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = window(&mut cx, &sessions, untitled());
            vcx.simulate_accessibility_activation();
            command(vcx, "n");
            until(vcx, &shell, "the part is made", |s, _| {
                s.session().is_some()
            });
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            edit(&sessions, &id, 41);
            step(vcx, &shell);
            let may_end = vcx.update(|window, cx| actions::may_end(&shell, window, cx));
            assert!(!may_end());
            step(vcx, &shell);
            // Saved first: the part has no file, so its dialog asks for one.
            press(vcx, &shell, "asking-save");
            assert!(vcx.did_prompt_for_new_path());
            vcx.deactivate_window();
            step(vcx, &shell);
            assert!(!read(vcx, &shell, |_, window| window.is_window_active()));
            assert!(!may_end());
            step(vcx, &shell);
            assert!(!read(vcx, &shell, |s, _| s.is_asking()));
            assert!(read(vcx, &shell, |_, window| window.is_window_active()));
            vcx.simulate_new_path_selection(|_| None);
            close(cx, shell);
        },
    );
}

#[test]
fn a_quit_refused_while_gpui_is_busy_is_let_be_once_the_window_is_gone() {
    on_lavapipe(
        "a_quit_refused_while_gpui_is_busy_is_let_be_once_the_window_is_gone",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell, _) = edited_block(&mut cx, dir.path(), &sessions);
            let may_end = vcx.update(|window, cx| actions::may_end(&shell, window, cx));
            // The window goes before what's queued is run.
            vcx.update(|window, _| {
                assert!(!may_end());
                window.remove_window();
            });
            vcx.run_until_parked();
            assert!(vcx.windows().is_empty());
            assert!(!shell.read_with(vcx, |s, _| s.is_asking()));
            assert!(may_end());
            close(cx, shell);
        },
    );
}
