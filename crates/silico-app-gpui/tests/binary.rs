//! The app's executable run alone, with no workers beside it and no screen: it ends at once,
//! exit 2, naming each worker it couldn't find. (With a screen it says so in a window too,
//! `Missing`, and waits for it to close: so not on macOS, which always has one.)

#![cfg(not(target_os = "macos"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Command;

#[test]
fn the_app_without_its_workers_ends_with_exit_2_naming_each_one_missing() {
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
    let ended = run.output().unwrap();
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
}
