//! The shell's own state, driven headless as the spike is (`tests/spike.rs`), on the fake
//! kernel: a document that can't be opened said as the core says it, the scale the viewport
//! is given drawn at, and a refused mesh read asked again by the window's own timer.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use gpui::{
    Action as _, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, OwnedMenuItem,
    ParentElement as _, Render, ScrollDelta, ScrollEvent, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px, size,
};
use silico_app_gpui::gpu::{Element, frame_size};
use silico_app_gpui::missing::Missing;
use silico_app_gpui::{Adapter, Shell, Start, actions};
use silico_core::command::{SessionId, Sessions};
use silico_core::document::FeatureId;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{Clients, Op};
use silico_core::views::NamedView;
use silico_core::{Error, ErrorCode};
use silico_protocol::{Camera, Projection, Reply, Surface};
use silico_ui::navigate::Navigation;
use silico_ui::pane_widths::{KeptLayout, Widths};
use tracing_subscriber::layer::{Layer, SubscriberExt as _};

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
/// ViewCube and its nav bar.
const COVER: [f32; 4] = [348.0, 130.0, 100.0, 100.0];

/// The shell under a square ([`COVER`]) that stops the mouse's moves, primary releases, and
/// secondary presses over it from reaching anything under it, as an element over the viewport may.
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
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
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
    // Opened at its size, as the app's window is, not resized once its first reads are out.
    let opened = cx.open_window(size(px(1344.0), px(634.0)), move |window, cx| {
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
    let vcx = VisualTestContext::from_window(opened.into(), cx).into_mut();
    vcx.run_until_parked();
    let shell = made.borrow().clone().unwrap();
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
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.choose(Navigation::Orbit, cx)));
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
            // The secondary button pressed on it, which it keeps too, ends nothing let go: the
            // drag goes on past the square.
            vcx.simulate_mouse_down(over, MouseButton::Right, Modifiers::none());
            vcx.simulate_mouse_up(over, MouseButton::Right, Modifiers::none());
            vcx.simulate_mouse_move(at(130.0, 65.0), MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            let turned = camera(vcx);
            assert_ne!(turned, orbited, "the secondary's release ended the drag");
            // Released over it, which keeps the release from what's under it: the drag ends
            // all the same, as a release anywhere ends one, and a move after it turns nothing.
            vcx.simulate_mouse_up(over, MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            vcx.simulate_mouse_move(at(140.0, 70.0), None, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(camera(vcx), turned, "the drag went on after its release");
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

/// Whether the button labelled `label` says it's the one selected; none if it says nothing of
/// it, or there's no such button.
fn selected(vcx: &mut VisualTestContext, label: &str) -> Option<bool> {
    node(vcx, "Button", label)?["aria"]["selected"].as_bool()
}

/// The accessibility tree of what's drawn, as a screen reader reads it.
fn tree(vcx: &mut VisualTestContext) -> serde_json::Value {
    let tree = vcx.update(|window, _| window.debug_a11y_tree_json());
    serde_json::from_str(&tree.unwrap()).unwrap()
}

/// The node of `role` labelled `label` in it, if there's one.
fn node(vcx: &mut VisualTestContext, role: &str, label: &str) -> Option<serde_json::Value> {
    let tree = tree(vcx);
    let mut nodes = tree["nodes"].as_object()?.values();
    let found = nodes.find(|n| {
        n["aria"]["role"].as_str() == Some(role) && n["aria"]["label"].as_str() == Some(label)
    });
    found.cloned()
}

/// The labels of what's in the node of `role`, the only one of it, in order.
fn labels_in(vcx: &mut VisualTestContext, role: &str) -> Vec<String> {
    let tree = tree(vcx);
    let nodes = tree["nodes"].as_object().unwrap();
    let mut of_it = nodes
        .values()
        .filter(|n| n["aria"]["role"].as_str() == Some(role));
    let (Some(found), None) = (of_it.next(), of_it.next()) else {
        panic!("not one {role}")
    };
    let inside = found["children"].as_array().unwrap().iter();
    inside
        .map(|key| nodes[key.as_str().unwrap()]["aria"]["label"].as_str())
        .map(|label| label.unwrap().to_owned())
        .collect()
}

/// The label of what has the keyboard, if what has it has one.
fn focused(vcx: &mut VisualTestContext) -> Option<String> {
    let tree = tree(vcx);
    let label = &tree["nodes"][tree["gpui_focus"].as_str()?]["aria"]["label"];
    label.as_str().map(str::to_owned)
}

/// Tab pressed till what's labelled `label` has the keyboard.
fn tab_to(vcx: &mut VisualTestContext, label: &str) {
    for _ in 0..40 {
        vcx.simulate_keystrokes("tab");
        if focused(vcx).as_deref() == Some(label) {
            return;
        }
    }
    panic!("Tab never came to {label}");
}

/// Enter pressed and let go.
fn enter(vcx: &mut VisualTestContext) {
    vcx.simulate_keystrokes("enter");
    vcx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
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
            let moved = vcx.update(|_, cx| {
                shell.update(cx, |s, _| {
                    let viewport = s.viewport_mut();
                    assert!(viewport.dragged(Navigation::Orbit, [30.0, 10.0], 540.0));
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
            // Each document's button says whether it's the one shown.
            let chosen = |vcx: &mut VisualTestContext| {
                ["part.silico", "two.silico"].map(|name| selected(vcx, name))
            };
            assert_eq!(chosen(vcx), [Some(true), Some(false)]);
            // What Look At says of the one isn't said of the other.
            command(vcx, "8");
            step(vcx, &shell);
            assert!(says(vcx, "Look At:"));
            press(vcx, &shell, "document-s2");
            assert!(!says(vcx, "Look At:"));
            assert_eq!(chosen(vcx), [Some(false), Some(true)]);
            assert_eq!(read(vcx, &shell, |s, _| s.kept_views()), 1);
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
            // The view of the one that's gone with it, and the other's in the viewport.
            assert_eq!(read(vcx, &shell, |s, _| s.kept_views()), 0);

            // Save As, by its button, asks for a file; cancelled, nothing is said.
            press(vcx, &shell, "file-save-as");
            assert!(vcx.did_prompt_for_new_path());
            vcx.simulate_new_path_selection(|_| None);
            step(vcx, &shell);
            assert_eq!(
                read(vcx, &shell, |s, _| s.problem().map(str::to_owned)),
                None
            );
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
fn a_window_with_nothing_open_may_close_at_once_and_isnt_closed_twice() {
    on_lavapipe(
        "a_window_with_nothing_open_may_close_at_once_and_isnt_closed_twice",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = window(&mut cx, &sessions, untitled());
            step(vcx, &shell);
            // Its close is let through, and the platform's to do: the shell doesn't close it
            // too. (GPUI's test platform only asks: a window still here is one the shell left.)
            assert!(vcx.simulate_close());
            step(vcx, &shell);
            assert_eq!(vcx.windows().len(), 1);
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

// ---- The view: Fit, Home, the named views, and Look At ----
//
// Each by hand on the block, 40 × 20 × 10 mm at the origin, in the canvas, 800 × 540 points: onto
// the block's centre, (20, 10, 5), from its diagonal, √2100 mm, away, and 1.1 times as high as the
// larger of its extent up the image and its extent across it times 540 / 800. From the front, 1.1 ·
// max(10, 27) = 29.7 mm; from the right, 1.1 · max(10, 13.5) = 14.85; from the top, 1.1 · max(20,
// 27) = 29.7; and from the top, front, and right, its extent across (40 + 20) / √2 and up (40 + 20
// + 2 · 10) / √6, 1.1 · 80 / √6.

const Z: [f64; 3] = [0.0, 0.0, 1.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];

/// The shell's window on the block, read, its view placed at the top.
fn viewing<'a, P: Clients + 'static>(
    cx: &'a mut TestAppContext,
    dir: &std::path::Path,
    sessions: &Arc<Sessions<P>>,
) -> (&'a mut VisualTestContext, Entity<Shell<P>>) {
    let path = dir.join("block.silico");
    std::fs::write(&path, BLOCK).unwrap();
    let start = Start {
        path: Some(path),
        ..untitled()
    };
    let (vcx, shell) = window(cx, sessions, start);
    vcx.simulate_accessibility_activation();
    until(vcx, &shell, "the block is read", |s, _| {
        s.viewport().ready() && s.viewport().bodies() == 1
    });
    looks(&camera(vcx, &shell), Z, Y, 29.7);
    (vcx, shell)
}

/// Whether GPUI is told to reduce motion: a view asked for is then there at once.
fn reduce_motion(vcx: &mut VisualTestContext, reduce: bool) {
    vcx.update(|_, cx| cx.set_reduce_motion(reduce));
    vcx.run_until_parked();
}

fn camera<P: Clients + 'static>(vcx: &mut VisualTestContext, shell: &Entity<Shell<P>>) -> Camera {
    read(vcx, shell, |s, _| s.viewport().camera().cloned()).unwrap()
}

/// `camera` onto the block's centre from `toward`, a unit vector, its diagonal away, `up` up the
/// image, `high` mm high.
#[track_caller]
fn looks(camera: &Camera, toward: [f64; 3], up: [f64; 3], high: f64) {
    let target = [20.0, 10.0, 5.0];
    let eye: [f64; 3] = std::array::from_fn(|k| target[k] + toward[k] * 2100f64.sqrt());
    for (a, b) in [(camera.target, target), (camera.eye, eye), (camera.up, up)] {
        assert!(
            (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9),
            "{camera:?} against {b:?}"
        );
    }
    let Projection::Orthographic { view_height } = camera.projection else {
        panic!("{camera:?} isn't orthographic")
    };
    assert!(
        (view_height - high).abs() < 1e-9,
        "{view_height} against {high}"
    );
}

/// The canvas's centre, in the window's points: (248 + 400, 30 + 270).
fn centre() -> gpui::Point<gpui::Pixels> {
    point(px(648.0), px(300.0))
}

/// The wheel turned by `points` over the canvas's centre.
fn scroll(vcx: &mut VisualTestContext, points: f32) {
    scroll_at(vcx, centre(), points);
}

/// The wheel turned by `points` with the pointer at `position`.
fn scroll_at(vcx: &mut VisualTestContext, position: gpui::Point<gpui::Pixels>, points: f32) {
    vcx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.0), px(points))),
        ..Default::default()
    });
}

/// `ms` later by GPUI's clock, the frame the window asked for drawn: it's to have asked for one.
#[track_caller]
fn later(vcx: &mut VisualTestContext, ms: u64) {
    vcx.executor().advance_clock(Duration::from_millis(ms));
    vcx.run_until_parked();
    assert!(next_frames(vcx) > 0, "the window asked for no frame");
    vcx.run_until_parked();
}

/// The frames the window asks for drawn, and no other, till it asks for none. Each waits for the
/// one before to be off the GPU: a frame put off for it would ask for another, whatever the
/// window asks.
fn rest<P: Clients + 'static>(vcx: &mut VisualTestContext, shell: &Entity<Shell<P>>) {
    let started = Instant::now();
    vcx.run_until_parked();
    loop {
        let busy = vcx.update(|_, cx| {
            shell.update(cx, |s, _| {
                s.viewport_mut().gpu_mut().is_some_and(|gpu| {
                    gpu.poll();
                    gpu.in_flight()
                })
            })
        });
        if !busy && next_frames(vcx) == 0 {
            return;
        }
        assert!(started.elapsed() < PATIENCE, "the window never rested");
        std::thread::sleep(Duration::from_millis(10));
        vcx.run_until_parked();
    }
}

#[test]
fn a_view_asked_for_is_drawn_with_nothing_else_asking_for_a_frame() {
    on_lavapipe(
        "a_view_asked_for_is_drawn_with_nothing_else_asking_for_a_frame",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            rest(vcx, &shell);
            let frames = read(vcx, &shell, |s, _| s.viewport().frames());
            // The key alone: a `step` would ask for a frame for it.
            command(vcx, "1");
            rest(vcx, &shell);
            looks(&camera(vcx, &shell), [0.0, -1.0, 0.0], Z, 29.7);
            assert!(read(vcx, &shell, |s, _| s.viewport().frames()) > frames);
            close(cx, shell);
        },
    );
}

#[test]
fn the_views_keys_and_menus_fit_the_block_from_each_side() {
    on_lavapipe(
        "the_views_keys_and_menus_fit_the_block_from_each_side",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            let (d, e) = (1.0 / 3f64.sqrt(), 1.0 / 6f64.sqrt());
            let isometric = ([d, -d, d], [-e, e, 2.0 * e], 1.1 * 80.0 * e);
            let views = [
                ("1", ([0.0, -1.0, 0.0], Z, 29.7)),
                ("2", ([0.0, 1.0, 0.0], Z, 29.7)),
                ("3", ([-1.0, 0.0, 0.0], Z, 14.85)),
                ("4", ([1.0, 0.0, 0.0], Z, 14.85)),
                ("5", (Z, Y, 29.7)),
                ("6", ([0.0, 0.0, -1.0], Y, 29.7)),
                ("7", isometric),
            ];
            for (key, (toward, up, high)) in views {
                command(vcx, key);
                step(vcx, &shell);
                looks(&camera(vcx, &shell), toward, up, high);
            }

            // Moved off and zoomed out, then fitted as it looks: by F6, by a middle double-click,
            // and by the right click's menu; and back to the top by Home and by the menu's.
            let (toward, up, high) = isometric;
            let middle = |vcx: &mut VisualTestContext, to: gpui::Point<gpui::Pixels>, clicks| {
                vcx.simulate_event(MouseDownEvent {
                    position: centre(),
                    button: MouseButton::Middle,
                    click_count: clicks,
                    ..Default::default()
                });
                vcx.simulate_mouse_move(to, MouseButton::Middle, Modifiers::none());
                vcx.simulate_event(MouseUpEvent {
                    position: to,
                    button: MouseButton::Middle,
                    click_count: clicks,
                    ..Default::default()
                });
                step(vcx, &shell);
            };
            let aside = |vcx: &mut VisualTestContext| {
                middle(vcx, centre() + point(px(90.0), px(-40.0)), 1);
                scroll(vcx, -100.0);
                step(vcx, &shell);
                assert_ne!(camera(vcx, &shell).target, [20.0, 10.0, 5.0]);
            };
            aside(vcx);
            vcx.simulate_keystrokes("f6");
            step(vcx, &shell);
            looks(&camera(vcx, &shell), toward, up, high);
            // A double-click that was dragged is a pan, and one click is nothing.
            middle(vcx, centre() + point(px(30.0), px(0.0)), 2);
            let panned = camera(vcx, &shell);
            assert_ne!(panned.target, [20.0, 10.0, 5.0]);
            middle(vcx, centre(), 1);
            assert_eq!(camera(vcx, &shell), panned);
            middle(vcx, centre(), 2);
            looks(&camera(vcx, &shell), toward, up, high);
            let menu = |vcx: &mut VisualTestContext, item: &'static str| {
                vcx.simulate_mouse_down(centre(), MouseButton::Right, Modifiers::none());
                vcx.simulate_mouse_up(centre(), MouseButton::Right, Modifiers::none());
                step(vcx, &shell);
                assert!(says(vcx, "Fit") && says(vcx, "Home view"));
                press(vcx, &shell, item);
                assert!(!read(vcx, &shell, |s, _| s.menu_open()));
                step(vcx, &shell);
            };
            aside(vcx);
            menu(vcx, "menu-item-fit");
            looks(&camera(vcx, &shell), toward, up, high);
            menu(vcx, "menu-item-home");
            looks(&camera(vcx, &shell), Z, Y, 29.7);
            command(vcx, "1");
            vcx.simulate_keystrokes("home");
            step(vcx, &shell);
            looks(&camera(vcx, &shell), Z, Y, 29.7);

            // The menu bar's, each by its name and the action it asks for, the keys' own above.
            let menus = vcx.update(|_, cx| cx.get_menus()).unwrap();
            let view = menus.iter().find(|menu| menu.name == "View").unwrap();
            let listed: Vec<(&str, &str)> = view
                .items
                .iter()
                .filter_map(|item| match item {
                    OwnedMenuItem::Action { name, action, .. } => {
                        Some((name.as_ref(), action.name()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                listed,
                [
                    ("Fit", actions::Fit.name()),
                    ("Home view", actions::HomeView.name()),
                    ("Front", actions::Front.name()),
                    ("Back", actions::Back.name()),
                    ("Left", actions::Left.name()),
                    ("Right", actions::Right.name()),
                    ("Top", actions::Top.name()),
                    ("Bottom", actions::Bottom.name()),
                    ("Isometric", actions::Isometric.name()),
                    ("Look At", actions::LookAt.name()),
                ]
            );
            vcx.dispatch_action(actions::Left);
            step(vcx, &shell);
            looks(&camera(vcx, &shell), [-1.0, 0.0, 0.0], Z, 14.85);

            // Not while the person is asked something, which comes first.
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            edit(&sessions, &id, 41);
            step(vcx, &shell);
            command(vcx, "w");
            step(vcx, &shell);
            assert!(drawn(vcx, "asking-cancel").is_some());
            let before = camera(vcx, &shell);
            command(vcx, "1");
            command(vcx, "8");
            step(vcx, &shell);
            assert_eq!(camera(vcx, &shell), before);
            assert!(!says(vcx, "Look At:"));
            press(vcx, &shell, "asking-cancel");
            assert_eq!(camera(vcx, &shell), before);
            command(vcx, "1");
            step(vcx, &shell);
            assert_ne!(camera(vcx, &shell), before);
            close(cx, shell);
        },
    );
}

#[test]
fn a_view_asked_for_eases_there_over_200_ms_and_a_press_or_the_wheel_ends_it_where_it_is() {
    on_lavapipe(
        "a_view_asked_for_eases_there_over_200_ms_and_a_press_or_the_wheel_ends_it_where_it_is",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            command(vcx, "1");
            step(vcx, &shell);
            let front = camera(vcx, &shell);
            looks(&front, [0.0, -1.0, 0.0], Z, 29.7);
            reduce_motion(vcx, false);

            // From the front to the right, a quarter turn, its height from 29.7 to 14.85 mm. It
            // starts where it is; 50 ms on, 2 · ¼² = ⅛ of the way; 100 ms on, half; and once its
            // 200 ms are up it's there, and the window at rest.
            let turned = |degrees: f64| {
                let a = degrees.to_radians();
                [libm::sin(a), -libm::cos(a), 0.0]
            };
            let frames = read(vcx, &shell, |s, _| s.viewport().frames());
            command(vcx, "4");
            step(vcx, &shell);
            assert_eq!(camera(vcx, &shell), front);
            later(vcx, 50);
            looks(&camera(vcx, &shell), turned(11.25), Z, 27.843_75);
            later(vcx, 50);
            looks(&camera(vcx, &shell), turned(45.0), Z, 22.275);
            later(vcx, 101);
            looks(&camera(vcx, &shell), [1.0, 0.0, 0.0], Z, 14.85);
            let started = Instant::now();
            while next_frames(vcx) > 0 {
                assert!(started.elapsed() < PATIENCE, "the window never rested");
                std::thread::sleep(Duration::from_millis(10));
                vcx.run_until_parked();
            }
            assert!(read(vcx, &shell, |s, _| s.viewport().frames()) > frames);

            // Pressed on halfway back to the front, it stays where it was drawn.
            command(vcx, "1");
            step(vcx, &shell);
            later(vcx, 100);
            let half = camera(vcx, &shell);
            looks(&half, turned(45.0), Z, 22.275);
            vcx.executor().advance_clock(Duration::from_millis(50));
            vcx.simulate_mouse_down(centre(), MouseButton::Left, Modifiers::none());
            for _ in 0..3 {
                vcx.executor().advance_clock(Duration::from_millis(100));
                step(vcx, &shell);
                assert_eq!(camera(vcx, &shell), half);
            }
            vcx.simulate_mouse_up(centre(), MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(camera(vcx, &shell), half);

            // Zoomed halfway on to the right, 67.5° round and 18.5625 mm high, it's twice as high
            // from there, and goes no farther.
            command(vcx, "4");
            step(vcx, &shell);
            later(vcx, 100);
            looks(&camera(vcx, &shell), turned(67.5), Z, 18.5625);
            scroll(vcx, -200.0);
            for _ in 0..3 {
                step(vcx, &shell);
                looks(&camera(vcx, &shell), turned(67.5), Z, 37.125);
                vcx.executor().advance_clock(Duration::from_millis(100));
            }
            close(cx, shell);
        },
    );
}

#[test]
fn look_at_turns_square_to_the_flat_face_selected_and_says_so_with_none() {
    on_lavapipe(
        "look_at_turns_square_to_the_flat_face_selected_and_says_so_with_none",
        || {
            // The fake kernel's faces, each described as a plane's with this normal: whichever is
            // clicked (they lie on one triangle), the view turns to it.
            const NORMAL: [f64; 3] = [0.6, -0.8, 0.0];
            let dir = tempfile::tempdir().unwrap();
            let kernel = Arc::new(FakeKernel::new(1).unwrap());
            kernel.answer_instead(|op| {
                let Op::DescribeAll { shape } = op else {
                    return None;
                };
                let mut description = FakeKernel::described(shape)?;
                for face in &mut description.faces {
                    face.surface = Surface::Plane {
                        normal: NORMAL,
                        location: [0.0; 3],
                    };
                }
                Some(Reply::DescribedAll(description))
            });
            let sessions = sessions_on(dir.path(), kernel);
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            let top = camera(vcx, &shell);
            command(vcx, "8");
            step(vcx, &shell);
            assert!(says(vcx, "Look At: select a flat face first."));
            assert_eq!(camera(vcx, &shell), top);
            // Another view asked for lets that go.
            command(vcx, "5");
            step(vcx, &shell);
            assert!(!says(vcx, "Look At:"));
            assert_eq!(camera(vcx, &shell), top);
            command(vcx, "8");
            step(vcx, &shell);
            assert!(says(vcx, "Look At: select a flat face first."));

            // A click on the faces' triangle, (0, 0), (40, 0), (0, 20) from the top, at (8, 10):
            // 12 mm left of the centre at 29.7 / 540 = 0.055 mm a point.
            let at = centre() - point(px(12.0 / 0.055), px(0.0));
            vcx.simulate_click(at, Modifiers::none());
            rest(vcx, &shell);
            let picked = read(vcx, &shell, |s, _| s.viewport().selected().cloned()).unwrap();
            assert!(matches!(picked.element, Element::Face(_)), "{picked:?}");
            // Its name said in place of what Look At did.
            assert!(says(vcx, &picked.name));
            assert!(!says(vcx, "Look At:"));
            // Till the core has measured it, that's what's said, or nothing, where its measure
            // came in the frame just drawn; then the view turns.
            let started = Instant::now();
            loop {
                command(vcx, "8");
                step(vcx, &shell);
                if camera(vcx, &shell) != top {
                    break;
                }
                assert!(
                    says(vcx, "Look At: the face selected isn't measured yet.")
                        || !says(vcx, "Look At:")
                );
                assert!(started.elapsed() < PATIENCE, "the face was never measured");
                std::thread::sleep(Duration::from_millis(10));
            }
            // Across, along (0.8, 0.6): 40 · 0.8 + 20 · 0.6 = 44 mm, 29.7 of the pane's height,
            // more than the 10 up.
            looks(&camera(vcx, &shell), NORMAL, Z, 1.1 * 29.7);
            assert!(!says(vcx, "Look At:"));
            assert_eq!(
                read(vcx, &shell, |s, _| s.viewport().selected().cloned()),
                Some(picked)
            );
            // The nav bar's button does as the key.
            command(vcx, "5");
            step(vcx, &shell);
            assert_eq!(camera(vcx, &shell), top);
            press(vcx, &shell, "nav-Look At");
            looks(&camera(vcx, &shell), NORMAL, Z, 1.1 * 29.7);
            // A click clear of the block, level with the nav bar but well to its left, selects
            // nothing, which is said with nothing else asking for a frame, and there's nothing to
            // look at again.
            let [_, top_of_bar, _, high_of_bar] = drawn(vcx, "viewport-nav").unwrap();
            let clear = point(px(268.0), px(top_of_bar + high_of_bar / 2.0));
            vcx.simulate_click(clear, Modifiers::none());
            rest(vcx, &shell);
            assert_eq!(
                read(vcx, &shell, |s, _| s.viewport().selected().cloned()),
                None
            );
            assert!(says(vcx, "Nothing selected"));
            command(vcx, "8");
            step(vcx, &shell);
            assert!(says(vcx, "Look At: select a flat face first."));
            looks(&camera(vcx, &shell), NORMAL, Z, 1.1 * 29.7);
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.clear_selection(cx)));
            step(vcx, &shell);
            assert!(!says(vcx, "Look At:"));
            close(cx, shell);
        },
    );
}

/// Each published read this thread asks for from here on, held before it begins till this is
/// dropped: a read's own thread first enters the span it was asked in, and waits there.
struct HeldReads {
    gate: Gate,
    _asked_in: tracing::span::EnteredSpan,
    _subscriber: tracing::subscriber::DefaultGuard,
}

/// Whether the reads are held, and what tells their threads they no longer are.
#[derive(Clone)]
struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl HeldReads {
    fn new() -> HeldReads {
        let gate = Gate(Arc::new((Mutex::new(true), Condvar::new())));
        let subscriber = tracing_subscriber::registry().with(gate.clone());
        let subscriber = tracing::subscriber::set_default(subscriber);
        HeldReads {
            gate,
            _asked_in: tracing::info_span!("held_reads").entered(),
            _subscriber: subscriber,
        }
    }
}

impl Drop for HeldReads {
    fn drop(&mut self) {
        let (held, let_go) = &*self.gate.0;
        *held.lock().unwrap() = false;
        let_go.notify_all();
    }
}

impl<S: tracing::Subscriber> Layer<S> for Gate {
    fn on_enter(&self, _: &tracing::span::Id, _: tracing_subscriber::layer::Context<'_, S>) {
        let thread = std::thread::current();
        // The core's name for a published read's thread: `session-s1-read`.
        if thread
            .name()
            .is_some_and(|name| name.starts_with("session-") && name.ends_with("-read"))
        {
            let (held, let_go) = &*self.0;
            drop(let_go.wait_while(held.lock().unwrap(), |held| *held));
        }
    }
}

#[test]
fn look_ats_words_of_a_face_not_measured_yet_go_with_its_answer_in_the_windows_own_frames() {
    on_lavapipe(
        "look_ats_words_of_a_face_not_measured_yet_go_with_its_answer_in_the_windows_own_frames",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            // A face selected (at the point `look_at_turns_square…` clicks), and its read held.
            let held = HeldReads::new();
            let at = centre() - point(px(12.0 / 0.055), px(0.0));
            vcx.simulate_click(at, Modifiers::none());
            until(vcx, &shell, "a face is selected", |s, _| {
                s.viewport().selected_face().is_some()
            });
            command(vcx, "8");
            step(vcx, &shell);
            rest(vcx, &shell);
            assert!(says(vcx, "Look At: the face selected isn't measured yet."));

            // Let go, it's answered, and the core's wake draws one frame. That frame's status bar
            // is laid out before the answer is taken in it, so the words go only at a frame the
            // window asks for itself: none is asked for here.
            drop(held);
            let started = Instant::now();
            while says(vcx, "Look At:") {
                assert!(
                    started.elapsed() < PATIENCE,
                    "still said, and no frame asked for"
                );
                std::thread::sleep(Duration::from_millis(10));
                rest(vcx, &shell);
            }
            // The answer had come: the fake kernel's faces are measured as of no plane.
            command(vcx, "8");
            step(vcx, &shell);
            assert!(says(vcx, "Look At: select a flat face first."));
            close(cx, shell);
        },
    );
}

#[test]
fn what_look_at_says_goes_once_the_face_is_read_again_and_what_a_save_says_stays() {
    on_lavapipe(
        "what_look_at_says_goes_once_the_face_is_read_again_and_what_a_save_says_stays",
        || {
            let dir = tempfile::tempdir().unwrap();
            let kernel = Arc::new(FakeKernel::new(1).unwrap());
            // The block is built, and its faces not described: the core can't measure one.
            kernel.refuse(|op| {
                matches!(op, Op::DescribeAll { .. })
                    .then(|| Error::new(ErrorCode::KernelFailed, "the block isn't described"))
            });
            let sessions = sessions_on(dir.path(), kernel);
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            // The point of the block's faces that `look_at_turns_square…` clicks.
            let at = centre() - point(px(12.0 / 0.055), px(0.0));
            vcx.simulate_click(at, Modifiers::none());
            until(vcx, &shell, "a face is selected", |s, _| {
                s.viewport().selected().is_some()
            });
            let picked = read(vcx, &shell, |s, _| s.viewport().selected().cloned());
            let started = Instant::now();
            while !says(vcx, "Look At: the face selected couldn't be measured.") {
                assert!(
                    started.elapsed() < PATIENCE,
                    "its measure was never refused"
                );
                std::thread::sleep(Duration::from_millis(10));
                command(vcx, "8");
                step(vcx, &shell);
            }

            // The block 41 long: the same face is still selected, and it's asked about again.
            edit(&sessions, &id, 41);
            let started = Instant::now();
            while says(vcx, "Look At:") {
                assert!(started.elapsed() < PATIENCE, "said of the model before");
                std::thread::sleep(Duration::from_millis(10));
                step(vcx, &shell);
            }
            assert_eq!(
                read(vcx, &shell, |s, _| s.viewport().selected().cloned()),
                picked
            );

            // What a save came to isn't Look At's: another view and a cleared selection leave it.
            command(vcx, "s");
            until_says(vcx, &shell, "Saved block.silico (revision ");
            command(vcx, "1");
            step(vcx, &shell);
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.clear_selection(cx)));
            step(vcx, &shell);
            assert!(says(vcx, "Nothing selected"));
            assert!(says(vcx, "Saved block.silico (revision "));
            close(cx, shell);
        },
    );
}

#[test]
fn with_no_document_the_views_keys_do_nothing_and_an_empty_part_has_a_view_of_its_own() {
    on_lavapipe(
        "with_no_document_the_views_keys_do_nothing_and_an_empty_part_has_a_view_of_its_own",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = window(&mut cx, &sessions, untitled());
            vcx.simulate_accessibility_activation();
            reduce_motion(vcx, true);
            until(vcx, &shell, "the device is ready", |s, _| {
                s.viewport().ready()
            });
            let keys = |vcx: &mut VisualTestContext| {
                for key in ["1", "7"] {
                    command(vcx, key);
                }
                vcx.simulate_keystrokes("f6 home");
                command(vcx, "8");
                step(vcx, &shell);
            };
            keys(vcx);
            assert_eq!(
                read(vcx, &shell, |s, _| s.viewport().camera().cloned()),
                None
            );
            assert!(!says(vcx, "Look At:"));
            // Nor is there anything over the pane to press that would do nothing: no ViewCube, no
            // view label, no nav bar, and at a right click no menu.
            for over in ["view-cube", "view-cube-home", "view-label", "viewport-nav"] {
                assert_eq!(drawn(vcx, over), None, "{over}");
            }
            vcx.simulate_mouse_down(centre(), MouseButton::Right, Modifiers::none());
            vcx.simulate_mouse_up(centre(), MouseButton::Right, Modifiers::none());
            step(vcx, &shell);
            assert!(!read(vcx, &shell, |s, _| s.menu_open()));

            // A new part, with nothing in it: nothing is said of the view it has none of its own
            // to fit, and Home is the top of a 100 mm cube about the origin: 110 mm high.
            command(vcx, "n");
            until(vcx, &shell, "the empty part is read", |s, _| {
                s.viewport().reads() > 0
            });
            assert_eq!(read(vcx, &shell, |s, _| s.viewport().fault()), None);
            keys(vcx);
            let home = camera(vcx, &shell);
            assert_eq!((home.target, home.up), ([0.0; 3], Y));
            let Projection::Orthographic { view_height } = home.projection else {
                panic!("{home:?} isn't orthographic")
            };
            assert!((view_height - 110.0).abs() < 1e-9, "{view_height}");
            assert!(says(vcx, "Look At: select a flat face first."));
            close(cx, shell);
        },
    );
}

// ---- Over the view: the ViewCube, its menu, and the view label ----
//
// By hand, in the canvas from (248, 30) to (1048, 570): the cube's square, 92 points a side, is 16
// in from its right and top, so from (940, 46), its middle at (986, 92); and a half side of the
// cube seen square on is 92 / 3.5 = 26.286 points, one along an axis seen from between two faces
// 18.587, and seen from the top front right corner 18.587 across and 10.731 up or down.

/// The ViewCube's middle, in the window's points.
const CUBE: [f32; 2] = [986.0, 92.0];

/// The point (`x`, `y`) of the window.
fn spot([x, y]: [f32; 2]) -> gpui::Point<gpui::Pixels> {
    point(px(x), px(y))
}

/// The element `selector` names is drawn at `at`, its left, its top, its width, and its height,
/// each as GPUI lays it out: rounded to the nearest whole pixel, a half toward zero, before the
/// layout and after it ("Pixel snapping", in its `taffy.rs`). The test's window has two pixels to
/// a point, and what `at` is measured from is on whole ones, so that's each to the half point.
#[track_caller]
fn is_drawn_at(vcx: &mut VisualTestContext, selector: &'static str, at: [f32; 4]) {
    let found = drawn(vcx, selector).unwrap_or_else(|| panic!("{selector} isn't drawn"));
    let snapped = at.map(|points| (points * 2.0 - 0.5).ceil() / 2.0);
    assert_eq!(found, snapped, "{selector}, worked by hand at {at:?}");
}

#[test]
fn a_click_on_the_cubes_face_edge_or_corner_gives_its_view_and_so_does_a_key() {
    on_lavapipe(
        "a_click_on_the_cubes_face_edge_or_corner_gives_its_view_and_so_does_a_key",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            rest(vcx, &shell);
            // From the top, x right and y up: the top face's square 0.3 of 92 a side, and about
            // it its edges' and its corners', 12 a side.
            is_drawn_at(vcx, "view-cube", [940.0, 46.0, 92.0, 92.0]);
            is_drawn_at(vcx, "view-cube-home", [914.0, 46.0, 22.0, 22.0]);
            is_drawn_at(vcx, "view-cube-options", [914.0, 70.0, 22.0, 22.0]);
            is_drawn_at(vcx, "view-cube-top", [972.2, 78.2, 27.6, 27.6]);
            is_drawn_at(vcx, "view-cube-top_right", [1006.286, 86.0, 12.0, 12.0]);
            is_drawn_at(
                vcx,
                "view-cube-top_front_left",
                [953.714, 112.286, 12.0, 12.0],
            );
            let nine = [
                "Top",
                "Top front",
                "Top back",
                "Top left",
                "Top right",
                "Top front left",
                "Top front right",
                "Top back left",
                "Top back right",
            ];
            for label in nine {
                assert!(node(vcx, "Button", label).is_some(), "no {label}");
            }
            assert!(node(vcx, "Button", "Front").is_none());

            // Each click where the part is seen from the view before.
            let r = 0.5f64.sqrt();
            let (d, e) = (1.0 / 3f64.sqrt(), 1.0 / 6f64.sqrt());
            for (at, toward, up, high) in [
                // The top right edge, right of the top's middle: 40 + 10 along the view's up.
                ([1012.3, 92.0], [r, 0.0, r], [-r, 0.0, r], 1.1 * 50.0 * r),
                // The right face, under it.
                ([986.0, 110.6], [1.0, 0.0, 0.0], Z, 14.85),
                // The top front right corner, up from there and left, y right.
                ([959.7, 65.7], [d, -d, d], [-e, e, 2.0 * e], 1.1 * 80.0 * e),
                // The front face, left and under.
                ([967.4, 102.7], [0.0, -1.0, 0.0], Z, 29.7),
                // The bottom front edge, under it; and the bottom face, under that.
                ([986.0, 118.3], [0.0, -r, -r], [0.0, -r, r], 29.7),
                ([986.0, 110.6], [0.0, 0.0, -1.0], Y, 29.7),
            ] {
                vcx.simulate_click(spot(at), Modifiers::none());
                // The window's own frames, which lay the parts out again where they've turned to.
                rest(vcx, &shell);
                looks(&camera(vcx, &shell), toward, up, high);
            }
            assert_eq!(
                read(vcx, &shell, |s, _| s.viewport().selected().cloned()),
                None
            );

            // By the keyboard: Home view, then a part, which keeps the keyboard as it turns.
            tab_to(vcx, "Home view");
            enter(vcx);
            rest(vcx, &shell);
            looks(&camera(vcx, &shell), Z, Y, 29.7);
            tab_to(vcx, "Top right");
            enter(vcx);
            rest(vcx, &shell);
            looks(
                &camera(vcx, &shell),
                [r, 0.0, r],
                [-r, 0.0, r],
                1.1 * 50.0 * r,
            );
            assert_eq!(focused(vcx).as_deref(), Some("Top right"));
            is_drawn_at(vcx, "view-cube-top_right", [980.0, 86.0, 12.0, 12.0]);
            // From the front it's out of sight: the keyboard is the cube's, and Tab goes on from
            // there, to the front face, or back to the arrow.
            command(vcx, "1");
            rest(vcx, &shell);
            assert!(node(vcx, "Button", "Top right").is_none());
            assert_eq!(focused(vcx).as_deref(), Some("Orbit the view"));
            vcx.simulate_keystrokes("shift-tab");
            assert_eq!(focused(vcx).as_deref(), Some("View cube options"));
            vcx.simulate_keystrokes("tab");
            assert_eq!(focused(vcx).as_deref(), Some("Front"));

            // A menu gives the keyboard back to what had it. Where that's gone as the menu goes,
            // its document closed for the block, seen from the front, Tab goes on from the
            // window's first button.
            let block = read(vcx, &shell, |s, _| s.session().copied());
            command(vcx, "n");
            until(vcx, &shell, "the empty part is read", |s, _| {
                s.session().copied() != block && s.viewport().camera().is_some()
            });
            tab_to(vcx, "Top");
            vcx.simulate_mouse_down(spot(CUBE), MouseButton::Right, Modifiers::none());
            vcx.simulate_mouse_up(spot(CUBE), MouseButton::Right, Modifiers::none());
            step(vcx, &shell);
            assert!(read(vcx, &shell, |s, _| s.menu_open()));
            command(vcx, "w");
            until(vcx, &shell, "the block is shown again", |s, _| {
                s.session().copied() == block
            });
            assert!(node(vcx, "Button", "Top").is_none());
            vcx.simulate_keystrokes("tab");
            assert_eq!(focused(vcx).as_deref(), Some("New"));
            close(cx, shell);
        },
    );
}

#[test]
fn nothing_over_the_view_reaches_the_part_under_it_and_a_drag_on_the_cube_orbits() {
    on_lavapipe(
        "nothing_over_the_view_reaches_the_part_under_it_and_a_drag_on_the_cube_orbits",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            // The block brought under the cube by the middle button, 556 points right and 281 up
            // at 0.055 mm a point: (8, 6) of its faces' triangle, (0, 0), (40, 0), (0, 20), is
            // under the cube's middle, and the cube, its buttons, and most of its menu over it.
            vcx.simulate_mouse_down(spot([400.0, 380.0]), MouseButton::Middle, Modifiers::none());
            let to = spot([956.0, 99.0]);
            vcx.simulate_mouse_move(to, MouseButton::Middle, Modifiers::none());
            vcx.simulate_mouse_up(to, MouseButton::Middle, Modifiers::none());
            rest(vcx, &shell);
            let panned = camera(vcx, &shell);
            let target = [20.0 - 556.0 * 0.055, 10.0 - 281.0 * 0.055, 5.0];
            assert!((0..3).all(|k| (panned.target[k] - target[k]).abs() < 1e-9));

            let hovered = |vcx: &mut VisualTestContext| {
                rest(vcx, &shell);
                read(vcx, &shell, |s, _| s.viewport().hovered().is_some())
            };
            let picked = |vcx: &mut VisualTestContext| {
                rest(vcx, &shell);
                read(vcx, &shell, |s, _| s.viewport().selected().is_some())
            };
            let hover = |vcx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>| {
                vcx.simulate_mouse_move(at, None, Modifiers::none());
            };
            // Beside the cube and under its buttons, the part is there to hover and to pick.
            let beside = spot([930.0, 130.0]);
            hover(vcx, beside);
            assert!(hovered(vcx));
            vcx.simulate_click(beside, Modifiers::none());
            assert!(picked(vcx));
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.clear_selection(cx)));
            assert!(!picked(vcx));

            // Over the cube, where a part of it is and where none is, its buttons, and its menu,
            // on a head in it, nothing's hovered; nor does the wheel zoom, nor, with the nav bar's
            // Orbit on, a drag from there orbit, but from the cube; nor is anything picked.
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.choose(Navigation::Orbit, cx)));
            let still = |vcx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>| {
                hover(vcx, beside);
                assert!(hovered(vcx));
                hover(vcx, at);
                assert!(!hovered(vcx), "{at:?}");
                scroll_at(vcx, at, 100.0);
                assert!(!picked(vcx), "{at:?}");
                assert_eq!(camera(vcx, &shell), panned, "{at:?}");
            };
            let square = spot([1030.0, 134.0]);
            still(vcx, spot(CUBE));
            still(vcx, square);
            // No part of the cube is there: a click does nothing.
            vcx.simulate_click(square, Modifiers::none());
            assert!(!picked(vcx));
            assert_eq!(camera(vcx, &shell), panned);
            let still_dragged = |vcx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>| {
                still(vcx, at);
                let to = at + point(px(-70.0), px(60.0));
                vcx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
                vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
                vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
                assert!(!picked(vcx), "{at:?}");
                assert_eq!(camera(vcx, &shell), panned, "{at:?}");
            };
            for button in ["view-cube-home", "view-cube-options"] {
                let at = vcx.debug_bounds(button).unwrap().center();
                still_dragged(vcx, at);
            }
            let [left, top, ..] = drawn(vcx, "viewport-nav").unwrap();
            let bar = spot([left + 3.0, top + 3.0]);
            scroll_at(vcx, bar, 100.0);
            vcx.simulate_mouse_down(bar, MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(centre(), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_up(centre(), MouseButton::Left, Modifiers::none());
            assert!(!picked(vcx));
            assert_eq!(camera(vcx, &shell), panned);
            vcx.simulate_mouse_down(square, MouseButton::Right, Modifiers::none());
            vcx.simulate_mouse_up(square, MouseButton::Right, Modifiers::none());
            step(vcx, &shell);
            let head = vcx.debug_bounds("menu-heading-VIEWS").unwrap().center();
            still_dragged(vcx, head);
            assert!(read(vcx, &shell, |s, _| s.menu_open()));
            vcx.simulate_keystrokes("escape");
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.choose(Navigation::Orbit, cx)));
            step(vcx, &shell);

            // Dragged from its middle 90 points left, over the view, the first 2 of them no drag
            // yet: an eighth of a turn about z, the view's up from y to between it and -x.
            let r = 0.5f64.sqrt();
            let from = spot(CUBE);
            let by = |x: f32| from + point(px(x), px(0.0));
            vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(by(-2.0), MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(camera(vcx, &shell), panned);
            vcx.simulate_mouse_move(by(-90.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_up(by(-90.0), MouseButton::Left, Modifiers::none());
            assert!(!picked(vcx));
            let turned = camera(vcx, &shell);
            assert!((0..3).all(|k| (turned.up[k] - [-r, r, 0.0][k]).abs() < 1e-9));
            assert_eq!(turned.target, panned.target);
            assert_eq!(turned.projection, panned.projection);
            // A right press meanwhile is no click, on the cube, on the view, or on another pane,
            // and ends nothing.
            for (button, from) in [
                (MouseButton::Left, from),
                (MouseButton::Middle, spot([400.0, 380.0])),
            ] {
                vcx.simulate_mouse_down(from, button, Modifiers::none());
                for at in [CUBE, [400.0, 380.0], [100.0, 300.0]].map(spot) {
                    vcx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
                    vcx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
                    assert!(!read(vcx, &shell, |s, _| s.menu_open()));
                }
                let before = camera(vcx, &shell);
                let to = from + point(px(40.0), px(0.0));
                vcx.simulate_mouse_move(to, button, Modifiers::none());
                assert_ne!(camera(vcx, &shell), before, "{button:?}");
                vcx.simulate_mouse_move(from, button, Modifiers::none());
                vcx.simulate_mouse_up(from, button, Modifiers::none());
                rest(vcx, &shell);
            }
            assert!(!picked(vcx));
            // Let go, it's over: as the secondary too, which macOS makes of a primary button let
            // go with Ctrl held, its press the primary's if Ctrl came after it. So it is after a
            // click with Ctrl let go first: the secondary's press and the primary's release.
            for clicked in [false, true] {
                if clicked {
                    let on_the_view = spot([400.0, 380.0]);
                    vcx.simulate_mouse_down(on_the_view, MouseButton::Right, Modifiers::none());
                    vcx.simulate_mouse_up(on_the_view, MouseButton::Left, Modifiers::none());
                    vcx.simulate_keystrokes("escape");
                }
                let before = camera(vcx, &shell);
                vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
                vcx.simulate_mouse_move(by(-90.0), MouseButton::Left, Modifiers::none());
                vcx.simulate_mouse_up(by(-90.0), MouseButton::Right, Modifiers::none());
                let let_go = camera(vcx, &shell);
                assert_ne!(let_go, before);
                hover(vcx, by(-120.0));
                step(vcx, &shell);
                assert_eq!(camera(vcx, &shell), let_go);
            }
            let turned = camera(vcx, &shell);
            // Dragged round and back to where it was pressed, on the top: no click on it.
            vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            for x in [-90.0, 0.0] {
                vcx.simulate_mouse_move(by(x), MouseButton::Left, Modifiers::none());
            }
            vcx.simulate_mouse_up(from, MouseButton::Left, Modifiers::none());
            rest(vcx, &shell);
            let back = camera(vcx, &shell);
            assert_eq!(back.target, turned.target);
            assert!((0..3).all(|k| (back.up[k] - turned.up[k]).abs() < 1e-9));
            // Enter on it is a click all the same, whatever the last press did; and so is a press
            // moved no more than a click may be.
            tab_to(vcx, "Top");
            enter(vcx);
            rest(vcx, &shell);
            looks(&camera(vcx, &shell), Z, Y, 29.7);
            scroll(vcx, 100.0);
            rest(vcx, &shell);
            assert_ne!(camera(vcx, &shell).projection, panned.projection);
            vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(by(-2.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_up(by(-2.0), MouseButton::Left, Modifiers::none());
            rest(vcx, &shell);
            looks(&camera(vcx, &shell), Z, Y, 29.7);
            close(cx, shell);
        },
    );
}

#[test]
fn the_cubes_menu_gives_its_views_and_the_projection_by_the_pointer_and_the_keyboard() {
    on_lavapipe(
        "the_cubes_menu_gives_its_views_and_the_projection_by_the_pointer_and_the_keyboard",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            let open = |vcx: &mut VisualTestContext| read(vcx, &shell, |s, _| s.menu_open());
            // Where it is: its left, its top, and its width.
            let place = |vcx: &mut VisualTestContext| {
                drawn(vcx, "gpui-core-popover").map(|[left, top, width, _]| [left, top, width])
            };

            // Under the arrow, 150 left of it and 2 down, as the prototype's; the arrow again
            // closes it.
            press(vcx, &shell, "view-cube-options");
            assert_eq!(place(vcx), Some([764.0, 94.0, 200.0]));
            assert!(node(vcx, "Group", "View cube options").is_some());
            let items = [
                "Home view",
                "Front",
                "Back",
                "Left",
                "Right",
                "Top",
                "Bottom",
                "Isometric",
                "Orthographic",
                "Perspective",
            ];
            assert_eq!(labels_in(vcx, "Menu"), items);
            let expanded = |vcx: &mut VisualTestContext| {
                let arrow = node(vcx, "Button", "View cube options").unwrap();
                arrow["aria"]["expanded"].as_bool()
            };
            assert_eq!(expanded(vcx), Some(true));
            press(vcx, &shell, "view-cube-options");
            assert!(!open(vcx));
            assert_eq!(place(vcx), None);
            assert_eq!(expanded(vcx), Some(false));
            // Closed by Escape with the pointer still on the arrow; by a press on another pane;
            // and by one on the cube, before it's a click or a drag.
            press(vcx, &shell, "view-cube-options");
            assert!(open(vcx));
            vcx.simulate_keystrokes("escape");
            assert!(!open(vcx));
            press(vcx, &shell, "view-cube-options");
            assert!(open(vcx));
            vcx.simulate_click(spot([100.0, 300.0]), Modifiers::none());
            assert!(!open(vcx));
            press(vcx, &shell, "view-cube-options");
            assert!(open(vcx));
            vcx.simulate_mouse_down(spot(CUBE), MouseButton::Left, Modifiers::none());
            assert!(!open(vcx));
            vcx.simulate_mouse_up(spot(CUBE), MouseButton::Left, Modifiers::none());
            step(vcx, &shell);

            let (d, e) = (1.0 / 3f64.sqrt(), 1.0 / 6f64.sqrt());
            let views = [
                (
                    "menu-item-top_front_right",
                    ([d, -d, d], [-e, e, 2.0 * e], 1.1 * 80.0 * e),
                ),
                ("menu-item-bottom", ([0.0, 0.0, -1.0], Y, 29.7)),
                ("menu-item-home", (Z, Y, 29.7)),
            ];
            for (item, (toward, up, high)) in views {
                press(vcx, &shell, "view-cube-options");
                press(vcx, &shell, item);
                assert!(!open(vcx), "{item}");
                looks(&camera(vcx, &shell), toward, up, high);
            }

            // The projection, the view's checked: a perspective 30 degrees high shows as much at
            // the target from half its height over tan 15, which is 2 less the root of 3; so it's
            // half its height times 2 and that root. A named view after it is one too.
            let checked = |vcx: &mut VisualTestContext| {
                ["Orthographic", "Perspective"].map(|label| {
                    let item = node(vcx, "MenuItemCheckBox", label).unwrap();
                    item["aria"]["toggled"].as_str().unwrap().to_owned()
                })
            };
            let seen_from = |vcx: &mut VisualTestContext, toward: [f64; 3], high: f64| {
                let camera = camera(vcx, &shell);
                let away = high / 2.0 * (2.0 + 3f64.sqrt());
                let target = [20.0, 10.0, 5.0];
                assert!(
                    (0..3).all(|k| (camera.eye[k] - target[k] - toward[k] * away).abs() < 1e-9),
                    "{camera:?}, not {away} away"
                );
                let Projection::Perspective { field_of_view } = camera.projection else {
                    panic!("{camera:?} isn't perspective")
                };
                assert_eq!(field_of_view, 30.0);
            };
            press(vcx, &shell, "view-cube-options");
            assert_eq!(checked(vcx), ["True", "False"]);
            press(vcx, &shell, "menu-item-perspective");
            assert!(!open(vcx));
            seen_from(vcx, Z, 29.7);
            press(vcx, &shell, "view-cube-options");
            assert_eq!(checked(vcx), ["False", "True"]);
            press(vcx, &shell, "menu-item-right");
            seen_from(vcx, [1.0, 0.0, 0.0], 14.85);
            step(vcx, &shell);
            assert!(node(vcx, "Label", "Perspective · Right").is_some());
            press(vcx, &shell, "view-cube-options");
            press(vcx, &shell, "menu-item-orthographic");
            let flat = camera(vcx, &shell).projection;
            let Projection::Orthographic { view_height } = flat else {
                panic!("{flat:?} isn't orthographic")
            };
            assert!((view_height - 14.85).abs() < 1e-9, "{view_height}");

            // By the keyboard: opened, let go by Escape, and an item chosen, the keyboard back on
            // the arrow after each.
            tab_to(vcx, "View cube options");
            enter(vcx);
            assert!(open(vcx));
            vcx.simulate_keystrokes("escape");
            assert!(!open(vcx));
            assert_eq!(focused(vcx).as_deref(), Some("View cube options"));
            enter(vcx);
            // A right click on the arrow leaves it in the menu.
            let arrow = vcx.debug_bounds("view-cube-options").unwrap().center();
            right_click(vcx, &shell, arrow);
            vcx.simulate_keystrokes("down down down");
            enter(vcx);
            step(vcx, &shell);
            assert!(!open(vcx));
            looks(&camera(vcx, &shell), [0.0, 1.0, 0.0], Z, 29.7);
            assert_eq!(focused(vcx).as_deref(), Some("View cube options"));

            // At a right click on the cube, 160 left of it: on its middle, then on its corner
            // above that, which takes the menu there, the keyboard still in it.
            let right = |vcx: &mut VisualTestContext, at: [f32; 2]| {
                vcx.simulate_mouse_down(spot(at), MouseButton::Right, Modifiers::none());
                vcx.simulate_mouse_up(spot(at), MouseButton::Right, Modifiers::none());
                step(vcx, &shell);
            };
            right(vcx, CUBE);
            assert_eq!(place(vcx), Some([826.0, 92.0, 200.0]));
            right(vcx, [1012.0, 66.0]);
            assert_eq!(place(vcx), Some([852.0, 66.0, 200.0]));
            assert!(node(vcx, "Group", "View cube options").is_some());
            vcx.simulate_keystrokes("escape");
            assert!(!open(vcx));
            // And closed by a press on the view, which the canvas's own is at a right click on.
            right(vcx, CUBE);
            right(vcx, [300.0, 200.0]);
            assert_eq!(place(vcx), Some([300.0, 200.0, 200.0]));
            assert!(node(vcx, "Group", "Viewport menu").is_some());
            assert_eq!(
                labels_in(vcx, "Menu"),
                ["Fit", "Home view", "Clear selection"]
            );
            vcx.simulate_click(spot([300.0, 500.0]), Modifiers::none());
            assert!(!open(vcx));

            // The canvas's open, a press on the arrow closes it, and its click opens the cube's.
            right(vcx, [300.0, 200.0]);
            let arrow = vcx.debug_bounds("view-cube-options").unwrap().center();
            vcx.simulate_mouse_down(arrow, MouseButton::Left, Modifiers::none());
            assert!(!open(vcx));
            vcx.simulate_mouse_up(arrow, MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            assert!(node(vcx, "Group", "View cube options").is_some());
            vcx.simulate_keystrokes("escape");

            // In the shortest window, 336 high, the menu is longer than the room for it: the arrow
            // keys keep what they're on in sight, its first item and then its last.
            vcx.simulate_resize(size(px(1344.0), px(336.0)));
            rest(vcx, &shell);
            press(vcx, &shell, "view-cube-options");
            let in_sight = |vcx: &mut VisualTestContext, item: &'static str| {
                step(vcx, &shell);
                step(vcx, &shell);
                let [_, top, _, height] = drawn(vcx, item).unwrap();
                let [_, menu_top, _, menu_height] = drawn(vcx, "gpui-core-popover").unwrap();
                assert!(menu_top + menu_height <= 336.0);
                top >= menu_top && top + height <= menu_top + menu_height
            };
            vcx.simulate_keystrokes("down");
            assert!(in_sight(vcx, "menu-item-home"));
            assert!(!in_sight(vcx, "menu-item-perspective"));
            vcx.simulate_keystrokes("down down down down down down down down down");
            assert!(in_sight(vcx, "menu-item-perspective"));
            assert!(!in_sight(vcx, "menu-item-home"));
            close(cx, shell);
        },
    );
}

#[test]
fn what_is_over_the_view_says_what_it_is_and_the_label_names_the_view_once_its_there() {
    on_lavapipe(
        "what_is_over_the_view_says_what_it_is_and_the_label_names_the_view_once_its_there",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            rest(vcx, &shell);
            for (role, label) in [
                ("Group", "ViewCube"),
                ("Canvas", "Orbit the view"),
                ("Button", "Home view"),
                ("Button", "View cube options"),
                ("Button", "Top"),
            ] {
                assert!(node(vcx, role, label).is_some(), "no {role} {label}");
            }
            // The prototype's 82 in from the canvas's left and 12 up from its bottom, 16 high.
            let [left, top, _, height] = drawn(vcx, "view-label").unwrap();
            assert_eq!([left, top, height], [330.0, 542.0, 16.0]);

            // The view's name till it has eased to another, and then that one's.
            let labelled = |vcx: &mut VisualTestContext, label: &str| {
                assert!(
                    node(vcx, "Label", label).is_some(),
                    "it doesn't say {label}"
                );
            };
            labelled(vcx, "Orthographic · Top");
            let top = camera(vcx, &shell);
            command(vcx, "1");
            step(vcx, &shell);
            for _ in 0..2 {
                later(vcx, 60);
                let turning = camera(vcx, &shell);
                assert_ne!(turning, top);
                labelled(vcx, "Orthographic · Top");
                // The cube's parts turn with it, laid out at the next frame: turned a from the
                // top toward the front, the front face's middle is 26.286 cos a under the cube's,
                // cos a how far up the eye is.
                step(vcx, &shell);
                assert_eq!(camera(vcx, &shell), turning);
                let toward: [f64; 3] = std::array::from_fn(|k| turning.eye[k] - turning.target[k]);
                let up = toward[2] / toward.iter().map(|c| c * c).sum::<f64>().sqrt();
                let middle = 92.0 + 26.286 * up as f32;
                is_drawn_at(vcx, "view-cube-front", [972.2, middle - 13.8, 27.6, 27.6]);
            }
            later(vcx, 101);
            rest(vcx, &shell);
            labelled(vcx, "Orthographic · Front");
            // Turned 5 degrees off it, no name.
            let from = spot(CUBE);
            let to = from + point(px(10.0), px(0.0));
            vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
            rest(vcx, &shell);
            labelled(vcx, "Orthographic");

            // Each with its tooltip, once the pointer has rested there half a second.
            for (at, tip) in [
                ("view-cube-home", "tip-Home view"),
                ("view-cube-options", "tip-View cube options"),
                ("view-cube-front", "tip-Front"),
            ] {
                let at = vcx.debug_bounds(at).unwrap().center();
                vcx.simulate_mouse_move(at, None, Modifiers::none());
                for (ms, shown) in [(400, false), (150, true)] {
                    vcx.executor().advance_clock(Duration::from_millis(ms));
                    vcx.run_until_parked();
                    assert_eq!(drawn(vcx, tip).is_some(), shown, "{tip}");
                }
            }
            close(cx, shell);
        },
    );
}

// ---- The navigation bar ----
//
// By hand, in the canvas from (248, 30) to (1048, 570): the bar is 193 points wide and 32 high,
// about the canvas's middle and 12 over its foot, so from (551.5, 526). Inside its border, 1, and
// its padding, 3, are its seven items, 1 apart: five buttons 26 wide; the separator, 1 with 3 at
// each side; and Display settings', 42: two icons of 14, 4 between them, and 5 at each side.

/// Which of the bar's tools says it's chosen, each of the others saying it isn't.
fn chosen(vcx: &mut VisualTestContext) -> Vec<&'static str> {
    let mut tools = vec!["Orbit", "Pan", "Zoom"];
    tools.retain(
        |tool| match node(vcx, "Button", tool).unwrap()["aria"]["toggled"].as_str() {
            Some("True") => true,
            Some("False") => false,
            said => panic!("{tool} says {said:?}"),
        },
    );
    tools
}

/// `button` pressed over the window at `from` with `held` held, moved by `by` in two moves, and
/// let go there: the view then.
fn drag<P: Clients + 'static>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    (button, held): (MouseButton, Modifiers),
    from: gpui::Point<gpui::Pixels>,
    by: [f32; 2],
) -> Camera {
    let to = from + spot(by);
    vcx.simulate_mouse_down(from, button, held);
    vcx.simulate_mouse_move(from + spot(by.map(|points| points / 2.0)), button, held);
    vcx.simulate_mouse_move(to, button, held);
    vcx.simulate_mouse_up(to, button, held);
    rest(vcx, shell);
    camera(vcx, shell)
}

/// `button` alone, as [`drag`] takes it.
fn alone(button: MouseButton) -> (MouseButton, Modifiers) {
    (button, Modifiers::none())
}

/// A right click at `at`, in the window's points.
fn right_click<P: Clients + 'static>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Shell<P>>,
    at: gpui::Point<gpui::Pixels>,
) {
    vcx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    vcx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    step(vcx, shell);
}

/// `camera` onto `target`, `up` up the image, `high` mm high.
#[track_caller]
fn stands(camera: &Camera, target: [f64; 3], up: [f64; 3], high: f64) {
    let Projection::Orthographic { view_height } = camera.projection else {
        panic!("{camera:?} isn't orthographic")
    };
    let found = [camera.target, camera.up, [view_height, 0.0, 0.0]];
    let wanted = [target, up, [high, 0.0, 0.0]];
    let mut pairs = found.as_flattened().iter().zip(wanted.as_flattened());
    assert!(
        pairs.all(|(a, b)| (a - b).abs() < 1e-9),
        "{found:?} against {wanted:?}"
    );
}

/// Whether anything's selected, once the window rests.
fn picked<P: Clients + 'static>(vcx: &mut VisualTestContext, shell: &Entity<Shell<P>>) -> bool {
    rest(vcx, shell);
    read(vcx, shell, |s, _| s.viewport().selected().is_some())
}

#[test]
fn the_nav_bar_is_laid_out_as_the_prototypes_and_says_what_each_button_is() {
    on_lavapipe(
        "the_nav_bar_is_laid_out_as_the_prototypes_and_says_what_each_button_is",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            rest(vcx, &shell);
            is_drawn_at(vcx, "viewport-nav", [551.5, 526.0, 193.0, 32.0]);
            for (button, left, width) in [
                ("nav-Orbit", 555.5, 26.0),
                ("nav-Pan", 582.5, 26.0),
                ("nav-Zoom", 609.5, 26.0),
                ("nav-Fit", 636.5, 26.0),
                ("nav-Look At", 663.5, 26.0),
                ("nav-Display settings", 698.5, 42.0),
            ] {
                is_drawn_at(vcx, button, [left, 530.0, width, 24.0]);
            }
            assert!(node(vcx, "Toolbar", "Navigation bar").is_some());
            let buttons = ["Orbit", "Pan", "Zoom", "Fit", "Look At", "Display settings"];
            assert_eq!(labels_in(vcx, "Toolbar"), buttons);
            assert!(chosen(vcx).is_empty());

            // Each with its tooltip, once the pointer has rested there half a second: the caps of
            // its gesture or of its key, 2 apart, each 16 high and no narrower, and a second line
            // on those that want one, the prototype's words, 2 under the first, as high.
            let (shift, held) = if cfg!(target_os = "macos") {
                ("cap-⇧", "cap-⌘")
            } else {
                ("cap-Shift", "cap-Ctrl")
            };
            let orbit = "Or click here, then drag with the left button. Esc returns to Select.";
            let zoom = "The wheel zooms toward the pointer";
            let look_at = "Square to the selected face";
            let display = "Visual style, camera";
            for (button, tip, caps, does) in [
                (
                    "nav-Orbit",
                    "tip-Orbit",
                    vec![shift, "cap-Middle-drag"],
                    Some(orbit),
                ),
                ("nav-Pan", "tip-Pan", vec!["cap-Middle-drag"], None),
                ("nav-Zoom", "tip-Zoom", vec!["cap-Wheel"], Some(zoom)),
                ("nav-Fit", "tip-Fit", vec!["cap-F6"], None),
                (
                    "nav-Look At",
                    "tip-Look At",
                    vec![held, "cap-8"],
                    Some(look_at),
                ),
                (
                    "nav-Display settings",
                    "tip-Display settings",
                    vec![],
                    Some(display),
                ),
            ] {
                let at = vcx.debug_bounds(button).unwrap().center();
                vcx.simulate_mouse_move(at, None, Modifiers::none());
                for (ms, shown) in [(400, false), (150, true)] {
                    vcx.executor().advance_clock(Duration::from_millis(ms));
                    vcx.run_until_parked();
                    assert_eq!(drawn(vcx, tip).is_some(), shown, "{tip}");
                }
                // Its border, 1, and its padding, 6, over and under its lines of 16.
                let [.., high] = drawn(vcx, tip).unwrap();
                assert_eq!(high, if does.is_some() { 48.0 } else { 30.0 }, "{tip}");
                if let Some(does) = does {
                    assert!(drawn(vcx, does).is_some(), "{does}");
                }
                let all = [
                    shift,
                    held,
                    "cap-Middle-drag",
                    "cap-Wheel",
                    "cap-F6",
                    "cap-8",
                ];
                let shown = all.into_iter().filter(|&cap| drawn(vcx, cap).is_some());
                assert_eq!(shown.count(), caps.len(), "{tip}");
                let caps: Vec<_> = caps.iter().map(|&cap| drawn(vcx, cap).unwrap()).collect();
                assert!(
                    caps.iter()
                        .all(|&[_, _, wide, high]| wide >= 16.0 && high == 16.0)
                );
                for two in caps.windows(2) {
                    let between = two[1][0] - (two[0][0] + two[0][2]);
                    assert!((between - 2.0).abs() <= 0.5, "{tip}: {between}");
                }
            }
            close(cx, shell);
        },
    );
}

#[test]
fn a_tool_of_the_nav_bars_is_a_primary_drags_in_its_document_till_its_let_go() {
    on_lavapipe(
        "a_tool_of_the_nav_bars_is_a_primary_drags_in_its_document_till_its_let_go",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            let primary = |vcx: &mut VisualTestContext, by: [f32; 2]| {
                drag(vcx, &shell, alone(MouseButton::Left), centre(), by)
            };
            let top = camera(vcx, &shell);
            assert_eq!(primary(vcx, [80.0, -40.0]), top);

            // At 0.055 mm a point, the block goes 4.4 mm right and 2.2 up with the pointer.
            press(vcx, &shell, "nav-Pan");
            assert_eq!(chosen(vcx), ["Pan"]);
            stands(&primary(vcx, [80.0, -40.0]), [15.6, 7.8, 5.0], Y, 29.7);
            // Zoom's in its place: 200 points up is twice as near, about the view's centre, and
            // 200 down is back.
            press(vcx, &shell, "nav-Zoom");
            assert_eq!(chosen(vcx), ["Zoom"]);
            stands(&primary(vcx, [60.0, -200.0]), [15.6, 7.8, 5.0], Y, 14.85);
            stands(&primary(vcx, [0.0, 200.0]), [15.6, 7.8, 5.0], Y, 29.7);
            // Orbit's, by the keyboard: 90 left is an eighth of a turn about z.
            tab_to(vcx, "Orbit");
            enter(vcx);
            assert_eq!(chosen(vcx), ["Orbit"]);
            assert_eq!(focused(vcx).as_deref(), Some("Orbit"));
            let r = 0.5f64.sqrt();
            let orbited = primary(vcx, [-90.0, 0.0]);
            stands(&orbited, [15.6, 7.8, 5.0], [-r, r, 0.0], 29.7);
            // The middle button's drags are what they were: with Shift an orbit, here back; and a
            // pan, back over the block's middle.
            let middle = MouseButton::Middle;
            let back = drag(
                vcx,
                &shell,
                (middle, Modifiers::shift()),
                centre(),
                [90.0, 0.0],
            );
            stands(&back, [15.6, 7.8, 5.0], Y, 29.7);
            let back = drag(vcx, &shell, alone(middle), centre(), [-80.0, 40.0]);
            stands(&back, [20.0, 10.0, 5.0], Y, 29.7);
            assert_eq!(chosen(vcx), ["Orbit"]);

            // A press that doesn't move selects nothing with a tool chosen. Let go, by its button
            // again, a primary press selects, and its drag is nothing.
            command(vcx, "5");
            rest(vcx, &shell);
            let top = camera(vcx, &shell);
            looks(&top, Z, Y, 29.7);
            let on_the_block = centre() - point(px(12.0 / 0.055), px(0.0));
            vcx.simulate_click(on_the_block, Modifiers::none());
            assert!(!picked(vcx, &shell));
            tab_to(vcx, "Orbit");
            enter(vcx);
            assert!(chosen(vcx).is_empty());
            assert_eq!(primary(vcx, [80.0, -40.0]), top);
            vcx.simulate_click(on_the_block, Modifiers::none());
            assert!(picked(vcx, &shell));

            // Each document has its own.
            press(vcx, &shell, "nav-Pan");
            let block = read(vcx, &shell, |s, _| s.session().copied());
            command(vcx, "n");
            until(vcx, &shell, "the empty part is read", |s, _| {
                s.session().copied() != block && s.viewport().camera().is_some()
            });
            assert!(chosen(vcx).is_empty());
            press(vcx, &shell, "nav-Zoom");
            press(vcx, &shell, "document-s1");
            assert_eq!(chosen(vcx), ["Pan"]);
            press(vcx, &shell, "document-s2");
            assert_eq!(chosen(vcx), ["Zoom"]);
            command(vcx, "w");
            until(vcx, &shell, "the block is shown", |s, _| {
                s.session().copied() == block
            });
            assert_eq!(chosen(vcx), ["Pan"]);
            close(cx, shell);
        },
    );
}

#[test]
fn escape_lets_go_of_the_nav_bars_tool_after_a_menu_and_a_question() {
    on_lavapipe(
        "escape_lets_go_of_the_nav_bars_tool_after_a_menu_and_a_question",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            let escape = |vcx: &mut VisualTestContext| {
                vcx.simulate_keystrokes("escape");
                step(vcx, &shell);
            };
            // The menu's first, then the tool's; and with neither, nothing.
            press(vcx, &shell, "nav-Orbit");
            right_click(vcx, &shell, centre());
            assert!(read(vcx, &shell, |s, _| s.menu_open()));
            escape(vcx);
            assert!(!read(vcx, &shell, |s, _| s.menu_open()));
            assert_eq!(chosen(vcx), ["Orbit"]);
            // So it is where Tab has taken the keyboard out of the menu, which leaves it open.
            press(vcx, &shell, "nav-Display settings");
            vcx.simulate_keystrokes("tab");
            let gone_to = focused(vcx).unwrap();
            assert_ne!(gone_to, "Display settings");
            assert!(read(vcx, &shell, |s, _| s.menu_open()));
            escape(vcx);
            assert!(!read(vcx, &shell, |s, _| s.menu_open()));
            assert_eq!(focused(vcx), Some(gone_to));
            assert_eq!(chosen(vcx), ["Orbit"]);
            escape(vcx);
            assert!(chosen(vcx).is_empty());
            escape(vcx);
            assert!(chosen(vcx).is_empty());

            // In the middle of a drag, the rest of it moves nothing, and its end is no click.
            press(vcx, &shell, "nav-Pan");
            let to = |x: f32| centre() + point(px(x), px(0.0));
            vcx.simulate_mouse_down(to(0.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(to(-40.0), MouseButton::Left, Modifiers::none());
            let panned = camera(vcx, &shell);
            stands(&panned, [22.2, 10.0, 5.0], Y, 29.7);
            escape(vcx);
            vcx.simulate_mouse_move(to(-120.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_up(to(-120.0), MouseButton::Left, Modifiers::none());
            assert!(!picked(vcx, &shell));
            assert_eq!(camera(vcx, &shell), panned);
            vcx.simulate_click(to(-240.0), Modifiers::none());
            assert!(picked(vcx, &shell));

            // The question's first too; and it ends the drag that's held as it's asked.
            press(vcx, &shell, "nav-Zoom");
            let id = read(vcx, &shell, |s, _| s.session().copied()).unwrap();
            edit(&sessions, &id, 41);
            step(vcx, &shell);
            let up = |y: f32| centre() - point(px(0.0), px(y));
            vcx.simulate_mouse_down(up(0.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_move(up(40.0), MouseButton::Left, Modifiers::none());
            let zoomed = camera(vcx, &shell);
            assert_ne!(zoomed, panned);
            command(vcx, "w");
            step(vcx, &shell);
            assert!(drawn(vcx, "asking-cancel").is_some());
            vcx.simulate_mouse_move(up(80.0), MouseButton::Left, Modifiers::none());
            vcx.simulate_mouse_up(up(80.0), MouseButton::Left, Modifiers::none());
            step(vcx, &shell);
            assert_eq!(camera(vcx, &shell), zoomed);
            escape(vcx);
            assert_eq!(drawn(vcx, "asking-cancel"), None);
            assert_eq!(chosen(vcx), ["Zoom"]);
            escape(vcx);
            assert!(chosen(vcx).is_empty());
            close(cx, shell);
        },
    );
}

#[test]
fn display_settings_opens_over_its_button_and_gives_the_projection() {
    on_lavapipe(
        "display_settings_opens_over_its_button_and_gives_the_projection",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            let open = |vcx: &mut VisualTestContext| {
                let button = node(vcx, "Button", "Display settings").unwrap();
                let open = read(vcx, &shell, |s, _| s.menu_open());
                assert_eq!(button["aria"]["expanded"].as_bool(), Some(open));
                open
            };
            let items = ["Shaded with visible edges", "Orthographic", "Perspective"];
            let checked = |vcx: &mut VisualTestContext| {
                items.map(|item| {
                    node(vcx, "MenuItemCheckBox", item).unwrap()["aria"]["toggled"] == "True"
                })
            };
            assert!(!open(vcx));
            press(vcx, &shell, "nav-Display settings");
            assert!(open(vcx));
            // From the button's left, to the point, and 4 over it.
            let place = |vcx: &mut VisualTestContext| {
                let [left, top, _, height] = drawn(vcx, "gpui-core-popover").unwrap();
                [left, top + height]
            };
            assert_eq!(place(vcx), [699.0, 526.0]);
            assert!(node(vcx, "Group", "Display settings").is_some());
            assert_eq!(labels_in(vcx, "Menu"), items);
            assert!(drawn(vcx, "menu-heading-VISUAL STYLE").is_some());
            assert!(drawn(vcx, "menu-heading-CAMERA").is_some());
            assert_eq!(checked(vcx), [true, true, false]);
            // It goes with the button in a window resized at once, by the frames the window asks
            // for alone: 60 less down; then 100 less across, half of it left of the bar's middle.
            for (wide, high, at) in [
                (1344.0, 574.0, [699.0, 466.0]),
                (1244.0, 634.0, [649.0, 526.0]),
                (1344.0, 634.0, [699.0, 526.0]),
            ] {
                vcx.simulate_resize(size(px(wide), px(high)));
                rest(vcx, &shell);
                assert_eq!(place(vcx), at, "{wide} by {high}");
            }
            // And as the browser is collapsed, by the keyboard, which leaves the menu open: from
            // 248 wide to its strip's 28, so half of that to the left.
            tab_to(vcx, "Collapse browser");
            enter(vcx);
            rest(vcx, &shell);
            assert_eq!(place(vcx), [589.0, 526.0]);
            // The button again closes it; and so do Escape, a press on another pane, and one on
            // another of the bar's buttons, whose click is its own.
            press(vcx, &shell, "nav-Display settings");
            assert!(!open(vcx));
            for closed in ["escape", "properties", "nav-Orbit"] {
                press(vcx, &shell, "nav-Display settings");
                assert!(open(vcx));
                match closed {
                    "escape" => vcx.simulate_keystrokes("escape"),
                    "properties" => vcx.simulate_click(spot([1200.0, 300.0]), Modifiers::none()),
                    button => press(vcx, &shell, button),
                }
                step(vcx, &shell);
                assert!(!open(vcx), "{closed}");
            }
            assert_eq!(chosen(vcx), ["Orbit"]);

            // The one style there is changes nothing. A perspective 30 degrees high shows as much
            // at the target from half the height there over tan 15.
            let top = camera(vcx, &shell);
            press(vcx, &shell, "nav-Display settings");
            press(vcx, &shell, "menu-item-shaded");
            assert!(!open(vcx));
            assert_eq!(camera(vcx, &shell), top);
            press(vcx, &shell, "nav-Display settings");
            press(vcx, &shell, "menu-item-perspective");
            assert!(!open(vcx));
            let seen = camera(vcx, &shell);
            let away = 29.7 / 2.0 * (2.0 + 3f64.sqrt());
            assert_eq!(
                seen.projection,
                Projection::Perspective {
                    field_of_view: 30.0
                }
            );
            assert!((seen.eye[2] - 5.0 - away).abs() < 1e-9, "{seen:?}");

            // By the keyboard, which a right click on the button leaves in its menu, and which
            // comes back to the button after. The eye stays as far off as the perspective had it.
            tab_to(vcx, "Display settings");
            enter(vcx);
            step(vcx, &shell);
            assert_eq!(checked(vcx), [true, false, true]);
            let button = vcx.debug_bounds("nav-Display settings").unwrap().center();
            right_click(vcx, &shell, button);
            assert!(open(vcx));
            vcx.simulate_keystrokes("down down");
            enter(vcx);
            step(vcx, &shell);
            assert!(!open(vcx));
            let flat = camera(vcx, &shell);
            stands(&flat, [20.0, 10.0, 5.0], Y, 29.7);
            let eye = [20.0, 10.0, 5.0 + away];
            assert!(
                (0..3).all(|k| (flat.eye[k] - eye[k]).abs() < 1e-9),
                "{flat:?} against {eye:?}"
            );
            assert_eq!(focused(vcx).as_deref(), Some("Display settings"));
            close(cx, shell);
        },
    );
}

#[test]
fn nothing_on_the_nav_bar_reaches_the_part_under_it_and_fit_and_look_at_do_as_their_keys() {
    on_lavapipe(
        "nothing_on_the_nav_bar_reaches_the_part_under_it_and_fit_and_look_at_do_as_their_keys",
        || {
            let dir = tempfile::tempdir().unwrap();
            let sessions = sessions(dir.path(), &Arc::new(AtomicBool::new(false)));
            let mut cx = test_app();
            let (vcx, shell) = viewing(&mut cx, dir.path(), &sessions);
            reduce_motion(vcx, true);
            // The block brought under the bar: at 0.055 mm a point, (8.01, 5.985) of its faces'
            // triangle, (0, 0), (40, 0), (0, 20), is under the bar's middle, and the triangle is
            // under all of it, 5.3 mm to each side and 0.9 over and under that.
            let middle = alone(MouseButton::Middle);
            let panned = drag(vcx, &shell, middle, centre(), [218.0, 169.0]);
            stands(&panned, [8.01, 19.295, 5.0], Y, 29.7);
            let hovered = |vcx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>| {
                vcx.simulate_mouse_move(at, None, Modifiers::none());
                rest(vcx, &shell);
                read(vcx, &shell, |s, _| s.viewport().hovered().is_some())
            };
            let over = spot([648.0, 505.0]);
            vcx.simulate_click(over, Modifiers::none());
            assert!(picked(vcx, &shell));
            vcx.update(|_, cx| shell.update(cx, |s, cx| s.clear_selection(cx)));

            // On its padding, between two of its buttons, on its separator, and on each button: no
            // hover, no wheel, no menu, and, with Orbit chosen, no drag from there. Each press
            // moved off a button is no click on it.
            press(vcx, &shell, "nav-Orbit");
            let buttons = [568.5, 595.5, 622.5, 649.5, 676.5, 719.5].map(|x| [x, 542.0]);
            let between = [[553.5, 528.0], [582.0, 542.0], [694.0, 542.0]];
            for at in between.into_iter().chain(buttons).map(spot) {
                assert!(hovered(vcx, over));
                assert!(!hovered(vcx, at), "{at:?}");
                scroll_at(vcx, at, 100.0);
                for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
                    let moved = drag(vcx, &shell, alone(button), at, [-60.0, -90.0]);
                    assert_eq!(moved, panned, "{button:?} at {at:?}");
                    assert!(!read(vcx, &shell, |s, _| s.menu_open()), "{at:?}");
                }
                assert!(!picked(vcx, &shell), "{at:?}");
                assert_eq!(chosen(vcx), ["Orbit"], "{at:?}");
            }

            // Look At, with no face selected, says so, as its key does.
            press(vcx, &shell, "nav-Look At");
            assert!(says(vcx, "Look At: select a flat face first."));
            assert_eq!(camera(vcx, &shell), panned);
            // Fit, from an eighth of a turn about z, keeps the way the view looks, where Home
            // wouldn't: 40 by 20, seen so, is 60 sin 45 up the image, and as much across it.
            let left = alone(MouseButton::Left);
            drag(vcx, &shell, left, over, [-90.0, 0.0]);
            press(vcx, &shell, "nav-Fit");
            rest(vcx, &shell);
            let r = 0.5f64.sqrt();
            looks(&camera(vcx, &shell), Z, [-r, r, 0.0], 1.1 * 60.0 * r);
            command(vcx, "5");
            rest(vcx, &shell);
            looks(&camera(vcx, &shell), Z, Y, 29.7);
            // A drag from the view goes on over the bar, and let go on Orbit it's no click there.
            let from = spot([658.5, 542.0 - 60.0]);
            let orbited = drag(vcx, &shell, left, from, [-90.0, 60.0]);
            assert_ne!(orbited.up, Y);
            assert_eq!(chosen(vcx), ["Orbit"]);
            close(cx, shell);
        },
    );
}
