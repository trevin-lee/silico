//! What the GPUI tests share: a test app with Linux's real text system, and a test run where
//! lavapipe is the process's Vulkan driver.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{Entity, TestAppContext, TestDispatcher};
use silico_core::cache::Cache;
use silico_core::command::Sessions;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{Clients, Op};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};

/// A block, the M2.1 example's.
pub const BLOCK: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;

/// Sessions on the fake kernel, its meshing refused while `refusing` is set.
pub fn sessions(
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

/// How long the whole test may take in its run on lavapipe, before it's stopped and what it
/// said so far reported: under nextest's limit, so a hang says where it hung.
const WHOLE: Duration = Duration::from_secs(110);

/// GPUI's test app, with Linux's real text system (cosmic-text, the system's fonts left out,
/// the app's own added) so its text is measured as a window's is; elsewhere the platform's
/// test default.
pub fn test_app() -> TestAppContext {
    let dispatcher = TestDispatcher::new(0);
    #[cfg(target_os = "linux")]
    {
        let text = std::sync::Arc::new(
            gpui_renderer_wgpu::CosmicTextSystem::new_without_system_fonts(
                silico_app_gpui::UI_FONT,
            ),
        );
        TestAppContext::build_with_text_system(dispatcher, Some("spike"), text)
    }
    #[cfg(not(target_os = "linux"))]
    TestAppContext::build(dispatcher, Some("spike"))
}

/// The test's app shut down, `view` let go first, so its windows, and the viewport's device
/// on lavapipe with them, are dropped while the test runs, not left to the process's exit,
/// where lavapipe's threads met glibc's teardown (`malloc(): mismatching next->prev_size`).
pub fn close<T: 'static>(cx: TestAppContext, view: Entity<T>) {
    drop(view);
    cx.quit();
}

/// `test` run where lavapipe is this process's Vulkan driver, as the egui app's tests run
/// theirs (`tests/common/ui.rs`): in a run of this test alone with lavapipe's variables, if
/// this process hasn't them (a loader's path can't be set once the process runs).
pub fn on_lavapipe(name: &str, test: impl FnOnce()) {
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
