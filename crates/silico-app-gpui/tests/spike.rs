//! The spike, driven headless (docs/design/gpui-port.md, section 6): GPUI's test platform,
//! its window drawn but shown nowhere, the core's sessions on the real kernel, and the
//! viewport's own device on lavapipe, which picks as the window's GPU would. Its expected
//! values are independent of what it tests: the features as plate-with-boss.silico lists
//! them, and each face's name by the naming rules (docs/design/m2.7-naming.md: a pad's top
//! generated from its sketch's face, a revolution's faces from the sketch's edges), at points
//! worked out by hand from the part's dimensions.
//!
//! Its clicks, hovers, drags, and scrolls go through GPUI's own event dispatch to the
//! viewport's handlers, at the window point where the face's point projects, as a window's
//! mouse reaches them on macOS over the view GPUI shows; what's selected is read from the
//! shell's state, from the elements drawn (`debug_selector`), and from the accessibility tree
//! the test window builds once a screen reader is said to have connected, as egui_kittest's
//! tests read egui's (the design's section 6).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::io::Write as _;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Entity, Modifiers, MouseButton, ScrollDelta, ScrollEvent, TestAppContext,
    TestDispatcher, VisualTestContext, Window, point, px, size,
};
use silico_app_gpui::{Adapter, Shell, Start};
use silico_core::cache::Cache;
use silico_core::command::Sessions;
use silico_core::document::FeatureId;
use silico_core::document::json;
use silico_core::fake::never_waits;
use silico_core::pool::KernelPool;
use silico_core::views::NamedView;
use silico_protocol::{Camera, Projection};

/// How long any one wait here may take: the kernel's rebuild and the meshes on a loaded
/// runner, and lavapipe's frames.
const PATIENCE: Duration = Duration::from_secs(45);

/// How long the whole test may take in its run on lavapipe, before it's stopped and what it
/// said so far reported: under nextest's limit, so a hang says where it hung.
const WHOLE: Duration = Duration::from_secs(110);

/// The boss's top, the disc swept by the boss profile's top line `na000003` ((5, 14) to
/// (0, 14) on xz, turned about the sketch's y axis): at (0, 0, 14).
const BOSS_TOP: &str = "r0000001.revolve.Face(G s0000003.sketch.Edge.na000003)";
/// The plate's top, its pad's face from its sketch's one face, z = 8, which the holes at
/// (-15, 0) r3 and (15, 0) r4 and the boss r5 at the origin cut or join: (-25, 10, 8) is on it,
/// 14 from the nearer hole's centre and 5 inside its corner each way.
const PLATE_TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";
/// The plate's back top edge, its pad's edge from its sketch's line `na000003` ((30, 15) to
/// (-30, 15)) at z = 8: (-20, 15, 8) is on it, 10 from its end.
const BACK_EDGE: &str = "p0000001.pad.Edge(G s0000001.sketch.Edge.na000003)";
const BACK_EDGE_AT: [f64; 3] = [-20.0, 15.0, 8.0];

type Spike = Shell<KernelPool>;

#[test]
fn the_plate_opens_lists_its_timeline_picks_and_navigates_and_survives_a_lost_device() {
    on_lavapipe(
        "the_plate_opens_lists_its_timeline_picks_and_navigates_and_survives_a_lost_device",
        run,
    );
}

fn run() {
    let temp = tempfile::Builder::new()
        .prefix("silico-gpui-")
        .tempdir()
        .unwrap();
    let dir = std::fs::canonicalize(temp.path()).unwrap();
    let path = dir.join("plate-with-boss.silico");
    std::fs::copy(golden("plate-with-boss.silico"), &path).unwrap();
    let secret = dir.join("secret");
    let sessions = Arc::new(Sessions::with_cache_opener(
        KernelPool::start(),
        move |cache| Cache::with_secret(cache, &secret),
    ));

    let edits = Arc::clone(&sessions);
    let mut cx = test_app();
    cx.executor().allow_parking();
    cx.update(gpui_core::init);
    cx.update(|cx| {
        cx.text_system()
            .add_fonts(silico_app_gpui::fonts())
            .unwrap()
    });
    let made: Rc<RefCell<Option<Entity<Spike>>>> = Rc::default();
    let keep = Rc::clone(&made);
    let start = Start {
        path: Some(path),
        view: NamedView::Top,
        adapter: Adapter::Software,
        scale: None,
    };
    let (_, vcx) = cx.add_window_view(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(Arc::clone(&edits), start, cx));
        *keep.borrow_mut() = Some(shell.clone());
        gpui_core::Root::new(shell, window, cx)
    });
    let shell = made.borrow().clone().unwrap();
    // The window's thread, which GPUI's test platform runs the app on, never waits on a
    // command: each wait called on it from here is counted (M5.0's section 3).
    let marked = never_waits::marked();
    // A window of a laptop's size, not the test platform's 1920 × 1080, so lavapipe draws a
    // fraction of the pixels.
    vcx.simulate_resize(size(px(800.0), px(600.0)));
    // A screen reader connected, so each frame builds the accessibility tree.
    vcx.simulate_accessibility_activation();

    // The timeline, as the file lists its features.
    until(vcx, &shell, "the timeline is read", |s, _| {
        !s.timeline().entries().is_empty()
    });
    let listed: Vec<(String, String)> = read(vcx, &shell, |s, _| {
        s.timeline()
            .entries()
            .iter()
            .map(|e| {
                (
                    e.id.as_str().to_owned(),
                    silico_app_gpui::timeline::label(e),
                )
            })
            .collect()
    });
    let expected = [
        ("s0000001", "Plate outline, Sketch, Healthy"),
        ("p0000001", "Plate, Pad, Healthy"),
        ("s0000002", "Holes, Sketch, Healthy"),
        ("q0000001", "Holes, Pocket, Healthy"),
        ("s0000003", "Boss profile, Sketch, Healthy"),
        ("r0000001", "Boss, Revolve, Healthy"),
        ("f0000001", "Front edge round, Fillet, Healthy"),
    ];
    assert_eq!(
        listed,
        expected
            .iter()
            .map(|(id, label)| ((*id).to_owned(), (*label).to_owned()))
            .collect::<Vec<_>>()
    );
    // Each drawn in the bar, left to right.
    let mut left = None;
    for (id, _) in expected {
        let selector: &'static str = Box::leak(format!("timeline-{id}").into_boxed_str());
        let bounds = vcx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{id}'s item isn't drawn"));
        assert!(
            left.is_none_or(|l| bounds.origin.x > l),
            "{id} is out of order"
        );
        left = Some(bounds.origin.x);
    }

    // The same as a screen reader reads it: the timeline's items in order, by their labels;
    // and the viewport's controls.
    let tree = a11y(vcx);
    assert_eq!(
        children(&tree, "List", "Timeline"),
        expected
            .iter()
            .map(|(_, label)| (*label).to_owned())
            .collect::<Vec<_>>()
    );
    for (role, label) in [
        ("Canvas", "Viewport"),
        ("Button", "Home"),
        ("Button", "Orbit"),
    ] {
        assert!(
            node(&tree, role, label).is_some(),
            "no {role} {label:?} in the tree"
        );
    }

    // The model's one body, meshed and on the viewport's device.
    until(
        vcx,
        &shell,
        "the body is read and the device ready",
        |s, _| {
            s.viewport().ready() && s.viewport().bodies() == 1 && s.viewport().camera().is_some()
        },
    );
    assert_eq!(read(vcx, &shell, |s, _| s.viewport().fault()), None);
    assert_eq!(selected(vcx, &shell), None);

    // The shown sketches' lines, each in its state's colour: the file's points placed on
    // their planes (xy as it is, xz's (x, y) at (x, 0, y)), the circles from their rightmost
    // point, 72 chords round. None is constrained, so each is under-defined, the
    // prototype's blue (`--sk-under`, #7a95ff).
    until(vcx, &shell, "the three sketches are read", |s, _| {
        s.viewport().sketch_lines().len() == 3
    });
    let shown = read(vcx, &shell, |s, _| s.viewport().sketch_lines());
    let ids: Vec<&str> = shown.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, ["s0000001", "s0000002", "s0000003"]);
    let under = [0x7a, 0x95, 0xff, 0xff];
    let lines = |corners: [[f64; 3]; 4]| -> Vec<Vec<[f64; 3]>> {
        (0..4)
            .map(|k| vec![corners[k], corners[(k + 1) % 4]])
            .collect()
    };
    assert_eq!(shown[0].1.colour, under);
    assert_eq!(
        shown[0].1.strips,
        lines([
            [-30.0, -15.0, 0.0],
            [30.0, -15.0, 0.0],
            [30.0, 15.0, 0.0],
            [-30.0, 15.0, 0.0],
        ])
    );
    assert_eq!(shown[1].1.colour, under);
    let circles = &shown[1].1.strips;
    assert_eq!(circles.len(), 2);
    for (circle, centre, radius) in [(&circles[0], -15.0, 3.0), (&circles[1], 15.0, 4.0)] {
        assert_eq!(circle.len(), 73);
        assert_eq!(circle[0], [centre + radius, 0.0, 0.0]);
        for p in circle {
            let off = libm::hypot(p[0] - centre, p[1]);
            assert!((off - radius).abs() < 1e-9 && p[2] == 0.0, "{p:?}");
        }
    }
    assert_eq!(shown[2].1.colour, under);
    assert_eq!(
        shown[2].1.strips,
        lines([
            [0.0, 0.0, 8.0],
            [5.0, 0.0, 8.0],
            [5.0, 0.0, 14.0],
            [0.0, 0.0, 14.0],
        ])
    );

    // Idle: once what it was asked is done, the viewport asks for no more frames, and a
    // repaint of the window (another pane's, say) draws none of its.
    idle(vcx, &shell);
    let drawn = read(vcx, &shell, |s, _| s.viewport().frames());
    for _ in 0..3 {
        step(vcx, &shell);
        assert_eq!(next_frames(vcx), 0, "an idle viewport asked for a frame");
    }
    assert_eq!(read(vcx, &shell, |s, _| s.viewport().frames()), drawn);

    // A click on the boss's top selects it by name; one on the plate's top, the plate's.
    click_at(vcx, &shell, [0.0, 0.0, 14.0]);
    until(vcx, &shell, "the boss's top is selected", |s, _| {
        s.viewport().selected().is_some()
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(BOSS_TOP));
    // The status line says it, to a screen reader too.
    step(vcx, &shell);
    assert!(node(&a11y(vcx), "Status", BOSS_TOP).is_some());
    click_at(vcx, &shell, [-25.0, 10.0, 8.0]);
    until(vcx, &shell, "the plate's top is selected", |s, _| {
        s.viewport().selected().is_some_and(|x| x.name != BOSS_TOP)
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(PLATE_TOP));
    // The status line says it.
    assert!(vcx.debug_bounds("status").is_some());

    // A click on the plate's back top edge selects the edge, within a few pixels of it,
    // over the face beside it.
    click_at(vcx, &shell, BACK_EDGE_AT);
    until(vcx, &shell, "the back edge is selected", |s, _| {
        s.viewport().selected().is_some_and(|x| x.name != PLATE_TOP)
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(BACK_EDGE));

    // Past the part, nothing.
    click_at(vcx, &shell, [-29.0, 40.0, 8.0]);
    until(vcx, &shell, "the selection is cleared", |s, _| {
        s.viewport().selected().is_none()
    });

    // The pointer resting on the boss's top pre-selects it, selecting nothing.
    hover_at(vcx, &shell, [0.0, 0.0, 14.0]);
    until(vcx, &shell, "the boss's top is hovered", |s, _| {
        s.viewport().hovered().is_some()
    });
    assert_eq!(hovered(vcx, &shell).as_deref(), Some(BOSS_TOP));
    assert_eq!(selected(vcx, &shell), None);
    // The pointer leaving the pane (onto the timeline) lets the hover go.
    let away = vcx
        .debug_bounds("timeline")
        .expect("the timeline isn't drawn")
        .center();
    vcx.simulate_mouse_move(away, None, Modifiers::none());
    until(vcx, &shell, "the hover is let go", |s, _| {
        s.viewport().hovered().is_none()
    });

    // The plate's top selected for what follows, each of which must leave it so.
    click_at(vcx, &shell, [-25.0, 10.0, 8.0]);
    until(vcx, &shell, "the plate's top is selected again", |s, _| {
        s.viewport().selected().is_some()
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(PLATE_TOP));

    // A primary drag past the click's slop, the nav bar's Orbit off, is no click: from the
    // boss's top it selects nothing, and moves nothing.
    let read_camera = camera(vcx, &shell);
    let from = seen_at(vcx, &shell, [0.0, 0.0, 14.0]);
    let past = from + point(px(10.0), px(0.0));
    vcx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(past, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_up(past, MouseButton::Left, Modifiers::none());
    settle(vcx, &shell);
    assert_eq!(selected(vcx, &shell).as_deref(), Some(PLATE_TOP));
    assert_eq!(camera(vcx, &shell), read_camera);

    // A click on Home, which lies over the view, is Home's alone: nothing is picked.
    let home = vcx.debug_bounds("viewport-home").expect("Home isn't drawn");
    vcx.simulate_click(home.center(), Modifiers::none());
    settle(vcx, &shell);
    assert_eq!(selected(vcx, &shell).as_deref(), Some(PLATE_TOP));
    assert_eq!(camera(vcx, &shell), read_camera);

    // 200 points of scroll at the view's centre halve its height (2^(−200 / 200)), the point
    // under the pointer, the target, kept.
    let centre = read(vcx, &shell, |s, _| s.viewport_bounds().unwrap().center());
    vcx.simulate_event(ScrollEvent {
        position: centre,
        delta: ScrollDelta::Pixels(point(px(0.0), px(200.0))),
        ..Default::default()
    });
    step(vcx, &shell);
    let zoomed = camera(vcx, &shell);
    assert_eq!(
        zoomed.projection,
        Projection::Orthographic {
            view_height: height(&read_camera) / 2.0
        }
    );
    assert_eq!(zoomed.target, read_camera.target);

    // Shift and the middle button dragged 180 points right orbit a quarter turn about z (half
    // a degree a point): the view's up from the top view's +y to +x.
    let to = centre + point(px(180.0), px(0.0));
    vcx.simulate_mouse_down(centre, MouseButton::Middle, Modifiers::shift());
    vcx.simulate_mouse_move(to, MouseButton::Middle, Modifiers::shift());
    vcx.simulate_mouse_up(to, MouseButton::Middle, Modifiers::shift());
    step(vcx, &shell);
    let up = camera(vcx, &shell).frame().unwrap().up;
    assert!(
        (up[0] - 1.0).abs() < 1e-9 && up[1].abs() < 1e-9 && up[2].abs() < 1e-9,
        "{up:?}"
    );
    // The middle button alone pans: 40 points right moves the target left, along the view's
    // right (+x now), by 40 points' worth at the view's scale.
    let before = camera(vcx, &shell);
    let points_high = f64::from(f32::from(
        read(vcx, &shell, |s, _| s.viewport_bounds().unwrap())
            .size
            .height,
    ));
    let pan_to = centre + point(px(40.0), px(0.0));
    vcx.simulate_mouse_down(centre, MouseButton::Middle, Modifiers::none());
    vcx.simulate_mouse_move(pan_to, MouseButton::Middle, Modifiers::none());
    vcx.simulate_mouse_up(pan_to, MouseButton::Middle, Modifiers::none());
    step(vcx, &shell);
    let panned = camera(vcx, &shell);
    let moved = panned.target[0] - before.target[0];
    let expected_move = -40.0 * height(&before) / points_high;
    assert!(
        (moved - expected_move).abs() < 1e-9,
        "{moved} {expected_move}"
    );

    // The nav bar's Orbit: a primary drag orbits.
    let orbit = vcx
        .debug_bounds("viewport-orbit")
        .expect("Orbit isn't drawn");
    vcx.simulate_click(orbit.center(), Modifiers::none());
    step(vcx, &shell);
    assert!(read(vcx, &shell, |s, _| s.orbiting()));
    let before = camera(vcx, &shell);
    vcx.simulate_mouse_down(centre, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    vcx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    step(vcx, &shell);
    assert_ne!(camera(vcx, &shell).up, before.up);
    vcx.simulate_click(orbit.center(), Modifiers::none());
    step(vcx, &shell);
    assert!(!read(vcx, &shell, |s, _| s.orbiting()));
    // None of the scroll, the drags, or the clicks on the nav bar picked anything.
    settle(vcx, &shell);
    assert_eq!(selected(vcx, &shell).as_deref(), Some(PLATE_TOP));

    // Home: the named view again, exactly as it was read.
    vcx.simulate_click(home.center(), Modifiers::none());
    step(vcx, &shell);
    assert_eq!(camera(vcx, &shell), read_camera);

    // A right click opens the menu, over the view; its Clear Selection clears a selection.
    vcx.simulate_mouse_down(centre, MouseButton::Right, Modifiers::none());
    vcx.simulate_mouse_up(centre, MouseButton::Right, Modifiers::none());
    step(vcx, &shell);
    assert!(read(vcx, &shell, |s, _| s.menu_open()));
    let clear = vcx
        .debug_bounds("viewport-menu-clear")
        .expect("the menu's Clear Selection isn't drawn");
    vcx.simulate_click(clear.center(), Modifiers::none());
    step(vcx, &shell);
    assert!(!read(vcx, &shell, |s, _| s.menu_open()));
    assert_eq!(selected(vcx, &shell), None);

    // The model changed by another client (the pad renamed, as an agent might): read again,
    // the view kept where it was moved to, the selection found again by its name, and the
    // timeline saying the new name.
    click_at(vcx, &shell, BACK_EDGE_AT);
    until(vcx, &shell, "the back edge is selected again", |s, _| {
        s.viewport().selected().is_some()
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(BACK_EDGE));
    vcx.simulate_event(ScrollEvent {
        position: centre,
        delta: ScrollDelta::Pixels(point(px(0.0), px(100.0))),
        ..Default::default()
    });
    step(vcx, &shell);
    let moved_to = camera(vcx, &shell);
    assert_ne!(moved_to, read_camera);
    let reads = read(vcx, &shell, |s, _| s.viewport().reads());
    let id = read(vcx, &shell, |s, _| s.session().cloned()).unwrap();
    // The test's own wait, for the edit, not the window's: the thread unmarked meanwhile.
    drop(marked);
    let revision = sessions.status(&id).session.unwrap().revision;
    sessions
        .set_field(
            &id,
            revision,
            FeatureId::new("p0000001").unwrap(),
            "name".to_owned(),
            json::read(b"\"Base plate\"").unwrap(),
        )
        .wait()
        .result
        .unwrap();
    let marked = never_waits::marked();
    until(vcx, &shell, "the model is read again", |s, _| {
        s.viewport().reads() > reads
            && s.timeline()
                .entries()
                .iter()
                .any(|e| silico_app_gpui::timeline::label(e) == "Base plate, Pad, Healthy")
    });
    assert_eq!(camera(vcx, &shell), moved_to);
    assert_eq!(selected(vcx, &shell).as_deref(), Some(BACK_EDGE));
    let found = read(vcx, &shell, |s, _| {
        let x = s.viewport().selected().cloned().unwrap();
        s.viewport().name_of(x.body, x.element).cloned()
    });
    assert_eq!(found.as_deref(), Some(BACK_EDGE));

    // The viewport's device lost: the pane says so, and the rest of the window goes on.
    vcx.update(|_, cx| shell.update(cx, |s, cx| s.lose_device(cx)));
    until(vcx, &shell, "the lost device is said", |s, _| {
        s.viewport().fault().is_some()
    });
    let fault = read(vcx, &shell, |s, _| s.viewport().fault()).unwrap();
    assert!(fault.contains("was lost"), "{fault}");
    assert!(vcx.debug_bounds("viewport-fault").is_some());
    // A click on the lost viewport changes nothing and breaks nothing: the selection stays.
    click_at(vcx, &shell, [0.0, 0.0, 14.0]);
    settle(vcx, &shell);
    assert_eq!(selected(vcx, &shell).as_deref(), Some(BACK_EDGE));
    assert!(vcx.debug_bounds("timeline-p0000001").is_some());
    assert_eq!(
        read(vcx, &shell, |s, _| s.timeline().entries().len()),
        expected.len()
    );

    // And never, on the window's thread, a wait on a command.
    drop(marked);
    assert_eq!(never_waits::waits(), 0);
}

/// GPUI's test app, with Linux's real text system (cosmic-text, the system's fonts left out,
/// the app's own added) so its text is measured as a window's is; elsewhere the platform's
/// test default.
fn test_app() -> TestAppContext {
    let dispatcher = TestDispatcher::new(0);
    #[cfg(target_os = "linux")]
    {
        let text = Arc::new(
            gpui_renderer_wgpu::CosmicTextSystem::new_without_system_fonts(
                silico_app_gpui::UI_FONT,
            ),
        );
        TestAppContext::build_with_text_system(dispatcher, Some("spike"), text)
    }
    #[cfg(not(target_os = "linux"))]
    TestAppContext::build(dispatcher, Some("spike"))
}

/// One frame: the shell asked to draw, and the app's queue run.
fn step(vcx: &mut VisualTestContext, shell: &Entity<Spike>) {
    vcx.update(|_, cx| shell.update(cx, |_, cx| cx.notify()));
    vcx.run_until_parked();
}

/// Frames drawn till `done`, a few milliseconds apart (the core's commands and the device
/// work on threads of their own), or the test failed naming `what`.
fn until(
    vcx: &mut VisualTestContext,
    shell: &Entity<Spike>,
    what: &str,
    done: impl Fn(&Spike, &Window) -> bool,
) {
    let started = Instant::now();
    loop {
        step(vcx, shell);
        if read(vcx, shell, &done) {
            // Where a run that hangs got to, in what it said ([`on_lavapipe`]).
            let _ = writeln!(
                std::io::stderr(),
                "spike: {what}, after {:?}",
                started.elapsed()
            );
            return;
        }
        let state = read(vcx, shell, |s, _| {
            format!(
                "the session {:?}, the timeline's {} features, the device ready {}, {} bodies, \
                 a camera {}, the frame {:?}, a picking awaited for {:?} frames, the viewport's \
                 fault {:?}, the shell's problem {:?}",
                s.session(),
                s.timeline().entries().len(),
                s.viewport().ready(),
                s.viewport().bodies(),
                s.viewport().camera().is_some(),
                s.viewport().size(),
                s.viewport().picking(),
                s.viewport().fault(),
                s.problem(),
            )
        });
        assert!(
            started.elapsed() < PATIENCE,
            "waited {PATIENCE:?} till {what}: {state}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Frames drawn till nothing is awaited (a picking, a submission, an upload), so what the
/// last input did, if anything, is done.
fn settle(vcx: &mut VisualTestContext, shell: &Entity<Spike>) {
    for _ in 0..10 {
        step(vcx, shell);
    }
    idle(vcx, shell);
}

/// Frames delivered till the viewport asks for none, within [`PATIENCE`].
fn idle(vcx: &mut VisualTestContext, shell: &Entity<Spike>) {
    let started = Instant::now();
    loop {
        vcx.run_until_parked();
        if next_frames(vcx) == 0 {
            return;
        }
        let picking = read(vcx, shell, |s, _| s.viewport().picking());
        assert!(
            started.elapsed() < PATIENCE,
            "the viewport kept asking for frames for {PATIENCE:?}, a picking awaited for \
             {picking:?} frames"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The window's next frame delivered: how many asked for it.
fn next_frames(vcx: &mut VisualTestContext) -> usize {
    vcx.update(|window, cx| window.simulate_next_frame(cx))
}

fn hovered(vcx: &mut VisualTestContext, shell: &Entity<Spike>) -> Option<String> {
    read(vcx, shell, |s, _| {
        s.viewport().hovered().map(|x| x.name.clone())
    })
}

fn read<T>(
    vcx: &mut VisualTestContext,
    shell: &Entity<Spike>,
    f: impl FnOnce(&Spike, &Window) -> T,
) -> T {
    vcx.update(|window, cx| f(shell.read(cx), window))
}

fn selected(vcx: &mut VisualTestContext, shell: &Entity<Spike>) -> Option<String> {
    read(vcx, shell, |s, _| {
        s.viewport().selected().map(|x| x.name.clone())
    })
}

fn camera(vcx: &mut VisualTestContext, shell: &Entity<Spike>) -> Camera {
    read(vcx, shell, |s, _| s.viewport().camera().cloned().unwrap())
}

/// An orthographic camera's view height.
fn height(camera: &Camera) -> f64 {
    match camera.projection {
        Projection::Orthographic { view_height } => view_height,
        Projection::Perspective { .. } => panic!("the spike's view is orthographic"),
    }
}

/// A click where `world` is seen in the viewport.
fn click_at(vcx: &mut VisualTestContext, shell: &Entity<Spike>, world: [f64; 3]) {
    let at = seen_at(vcx, shell, world);
    vcx.simulate_click(at, Modifiers::none());
}

/// The pointer moved, no button held, to where `world` is seen in the viewport.
fn hover_at(vcx: &mut VisualTestContext, shell: &Entity<Spike>, world: [f64; 3]) {
    let at = seen_at(vcx, shell, world);
    vcx.simulate_mouse_move(at, None, Modifiers::none());
}

/// Where `world` is seen in the viewport: projected by the pane's camera at the frame's
/// size, and taken back to the window's points.
fn seen_at(
    vcx: &mut VisualTestContext,
    shell: &Entity<Spike>,
    world: [f64; 3],
) -> gpui::Point<gpui::Pixels> {
    let (camera, size, bounds, scale) = read(vcx, shell, |s, window| {
        (
            s.viewport().camera().cloned().unwrap(),
            s.viewport().size(),
            s.viewport_bounds().unwrap(),
            s.scale(window),
        )
    });
    let [x, y] = silico_render::render::project(&camera, size, world).unwrap();
    let at = bounds.origin + point(px(x as f32 / scale), px(y as f32 / scale));
    assert!(bounds.contains(&at), "{world:?} is outside the viewport");
    at
}

/// The accessibility tree the window's last frame built.
fn a11y(vcx: &mut VisualTestContext) -> serde_json::Value {
    let json = vcx
        .update(|window, _| window.debug_a11y_tree_json())
        .expect("the window built no accessibility tree");
    serde_json::from_str(&json).unwrap()
}

/// The node of `role` labelled `label`, if the tree has one.
fn node<'a>(tree: &'a serde_json::Value, role: &str, label: &str) -> Option<&'a serde_json::Value> {
    tree["nodes"].as_object()?.values().find(|n| {
        n["aria"]["role"].as_str() == Some(role) && n["aria"]["label"].as_str() == Some(label)
    })
}

/// The labels of the children of the node of `role` labelled `label`, in order.
fn children(tree: &serde_json::Value, role: &str, label: &str) -> Vec<String> {
    let parent = node(tree, role, label).unwrap_or_else(|| panic!("no {role} {label:?}"));
    parent["children"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|key| tree["nodes"][key.as_str()?]["aria"]["label"].as_str())
        .map(str::to_owned)
        .collect()
}

/// A file of `tests/golden`, read only.
fn golden(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden")
        .join(name)
}

/// `test` run where lavapipe is this process's Vulkan driver, as the egui app's tests run
/// theirs (`tests/common/ui.rs`): in a run of this test alone with lavapipe's variables, if
/// this process hasn't them (a loader's path can't be set once the process runs).
fn on_lavapipe(name: &str, test: impl FnOnce()) {
    if let Some(vars) = silico_render::lavapipe::environment()
        && vars
            .iter()
            .any(|(k, v)| std::env::var(k).map_or(true, |have| have != *v))
    {
        // Its output to files, read whether it ends or is stopped.
        let logs = tempfile::tempdir().unwrap();
        let (out_path, err_path) = (logs.path().join("out"), logs.path().join("err"));
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--nocapture"])
            .envs(vars)
            .stdout(std::fs::File::create(&out_path).unwrap())
            .stderr(std::fs::File::create(&err_path).unwrap())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break Some(status);
            }
            if started.elapsed() > WHOLE {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            std::thread::sleep(Duration::from_millis(100));
        };
        let said = std::fs::read_to_string(&out_path).unwrap_or_default();
        let err = std::fs::read_to_string(&err_path).unwrap_or_default();
        let Some(status) = status else {
            panic!("{name} ran past {WHOLE:?} on lavapipe and was stopped:\n{said}{err}");
        };
        assert!(status.success(), "{said}{err}");
        assert!(said.contains("1 passed"), "{name} didn't run: {said}");
        return;
    }
    test();
}
