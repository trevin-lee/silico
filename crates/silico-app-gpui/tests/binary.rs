//! The app's executable run alone, with no workers beside it: it ends with exit 2, naming each
//! worker it couldn't find. On Linux it has no screen, and ends at once. macOS always has one,
//! so there it says so in a window too, which this test has it close: run only where
//! `SILICO_METAL_WINDOW=1`, as tests/metal.rs is (the app's macOS lane,
//! .github/workflows/app-macos.yml), and elsewhere it opens no window and says it was left out.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long the app may take to end, its window opened and closed.
const PATIENCE: Duration = Duration::from_secs(60);

#[test]
fn the_app_without_its_workers_ends_with_exit_2_naming_each_one_missing() {
    let windowed = cfg!(target_os = "macos");
    if windowed && std::env::var_os("SILICO_METAL_WINDOW").is_none_or(|v| v != "1") {
        let _ = writeln!(
            std::io::stderr(),
            "left out: it opens a window, so it runs where SILICO_METAL_WINDOW=1"
        );
        return;
    }
    let alone = tempfile::tempdir().unwrap();
    let exe = alone.path().join("silico-app-gpui");
    std::fs::copy(env!("CARGO_BIN_EXE_silico-app-gpui"), &exe).unwrap();
    let mut run = Command::new(&exe);
    for env in [
        "SILICO_KERNEL_WORKER",
        "SILICO_SKETCH_WORKER",
        "SILICO_STEP_WORKER",
        "SILICO_RENDER_WORKER",
        "DISPLAY",
        "WAYLAND_DISPLAY",
    ] {
        run.env_remove(env);
    }
    let mut app = run
        .env("SILICO_MISSING_CLOSES", "1")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let started = Instant::now();
    while app.try_wait().unwrap().is_none() {
        if started.elapsed() > PATIENCE {
            let _ = app.kill();
            let ended = app.wait_with_output().unwrap();
            let said = String::from_utf8_lossy(&ended.stderr).into_owned();
            panic!("the app was still running after {PATIENCE:?}: {said}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let ended = app.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&ended.stderr);
    assert_eq!(ended.status.code(), Some(2), "{said}");
    for worker in ["kernel", "sketch", "STEP", "render"] {
        assert!(
            said.lines()
                .any(|line| line.starts_with("silico-app-gpui: there's no")
                    && line.contains(&format!("{worker} worker"))),
            "{worker}: {said}"
        );
    }
    // Its window opened where there's a screen, and only there.
    assert_eq!(
        said.contains("silico-app-gpui: closing the window"),
        windowed,
        "{said}"
    );
    let _ = writeln!(std::io::stderr(), "ended with exit 2, a window: {windowed}");
}
