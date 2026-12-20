//! The spike, driven headless (docs/design/gpui-port.md, section 7): GPUI's test platform,
//! its window drawn but shown nowhere, the core's sessions on the real kernel, and the
//! viewport's own device on lavapipe, which picks as the window's GPU would. Its expected
//! values are independent of what it tests: the features as plate-with-boss.silico lists
//! them, and each face's name by the naming rules (docs/design/m2.7-naming.md: a pad's top
//! generated from its sketch's face, a revolution's faces from the sketch's edges), at points
//! worked out by hand from the part's dimensions.
//!
//! Its clicks go through GPUI's own event dispatch to the viewport's handler, at the window
//! point where the face's point projects; what's selected is read from the shell's state and
//! from the elements drawn (`debug_selector`), since GPUI's test windows never build the
//! accessibility tree (the design's section 7).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AppContext as _, Entity, Modifiers, TestAppContext, TestDispatcher, VisualTestContext, Window,
    point, px,
};
use silico_app_gpui::{Adapter, Shell, Start};
use silico_core::cache::Cache;
use silico_core::command::Sessions;
use silico_core::pool::KernelPool;
use silico_core::views::NamedView;

/// How long anything here may take: the kernel's rebuild and the meshes on a loaded runner,
/// and lavapipe's frames.
const PATIENCE: Duration = Duration::from_secs(120);

/// The boss's top, the disc swept by the boss profile's top line `na000003` ((5, 14) to
/// (0, 14) on xz, turned about the sketch's y axis): at (0, 0, 14).
const BOSS_TOP: &str = "r0000001.revolve.Face(G s0000003.sketch.Edge.na000003)";
/// The plate's top, its pad's face from its sketch's one face, z = 8, which the holes at
/// (-15, 0) r3 and (15, 0) r4 and the boss r5 at the origin cut or join: (-25, 10, 8) is on it,
/// 14 from the nearer hole's centre and 5 inside its corner each way.
const PLATE_TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";

type Spike = Shell<KernelPool>;

#[test]
fn the_plate_opens_lists_its_timeline_and_picks_its_faces_by_name_and_survives_a_lost_device() {
    on_lavapipe(
        "the_plate_opens_lists_its_timeline_and_picks_its_faces_by_name_and_survives_a_lost_device",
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
        let shell = cx.new(|cx| Shell::new(Arc::clone(&sessions), start, cx));
        *keep.borrow_mut() = Some(shell.clone());
        gpui_core::Root::new(shell, window, cx)
    });
    let shell = made.borrow().clone().unwrap();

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
    assert_eq!(
        read(vcx, &shell, |s, _| s.viewport().selected().cloned()),
        None
    );

    // A click on the boss's top selects it by name; one on the plate's top, the plate's.
    click_at(vcx, &shell, [0.0, 0.0, 14.0]);
    until(vcx, &shell, "the boss's top is selected", |s, _| {
        s.viewport().selected().is_some()
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(BOSS_TOP));
    click_at(vcx, &shell, [-25.0, 10.0, 8.0]);
    until(vcx, &shell, "the plate's top is selected", |s, _| {
        s.viewport().selected().is_some_and(|x| x.name != BOSS_TOP)
    });
    assert_eq!(selected(vcx, &shell).as_deref(), Some(PLATE_TOP));
    // The status line says it.
    assert!(vcx.debug_bounds("status").is_some());

    // Past the part, nothing.
    click_at(vcx, &shell, [-29.0, 40.0, 8.0]);
    until(vcx, &shell, "the selection is cleared", |s, _| {
        s.viewport().selected().is_none()
    });

    // The viewport's device lost: the pane says so, and the rest of the window goes on.
    vcx.update(|_, cx| {
        shell.read(cx).viewport().gpu().unwrap().device().destroy();
    });
    until(vcx, &shell, "the lost device is said", |s, _| {
        s.viewport().fault().is_some()
    });
    let fault = read(vcx, &shell, |s, _| s.viewport().fault()).unwrap();
    assert!(fault.contains("was lost"), "{fault}");
    assert!(vcx.debug_bounds("viewport-fault").is_some());
    // A click on the lost viewport changes nothing and breaks nothing.
    click_at(vcx, &shell, [0.0, 0.0, 14.0]);
    for _ in 0..10 {
        step(vcx, &shell);
    }
    assert_eq!(
        read(vcx, &shell, |s, _| s.viewport().selected().cloned()),
        None
    );
    assert!(vcx.debug_bounds("timeline-p0000001").is_some());
    assert_eq!(
        read(vcx, &shell, |s, _| s.timeline().entries().len()),
        expected.len()
    );
}

/// GPUI's test app, with Linux's real text system (cosmic-text, the system's fonts left out,
/// the app's own added) so its text is measured as a window's is; elsewhere the platform's
/// test default.
fn test_app() -> TestAppContext {
    let dispatcher = TestDispatcher::new(0);
    #[cfg(target_os = "linux")]
    {
        let text = Arc::new(gpui_wgpu::CosmicTextSystem::new_without_system_fonts(
            silico_app_gpui::UI_FONT,
        ));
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
            return;
        }
        let (fault, problem) = read(vcx, shell, |s, _| {
            (s.viewport().fault(), s.problem().map(str::to_owned))
        });
        assert!(
            started.elapsed() < PATIENCE,
            "waited {PATIENCE:?} till {what}: the viewport says {fault:?}, the shell {problem:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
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

/// A click where `world` is seen in the viewport: projected by the camera the meshes were
/// read for, at the frame's size, and taken back to the window's points.
fn click_at(vcx: &mut VisualTestContext, shell: &Entity<Spike>, world: [f64; 3]) {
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
    vcx.simulate_click(at, Modifiers::none());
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
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([name, "--exact", "--nocapture"])
            .envs(vars)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(said.contains("1 passed"), "{name} didn't run: {said}");
        return;
    }
    test();
}
