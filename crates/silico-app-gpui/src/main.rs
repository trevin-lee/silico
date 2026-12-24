//! `silico-app-gpui [FILE]`: the GPUI app's window (docs/design/gpui-port.md), the
//! document at FILE open in it. Its workers are found beside it, as the egui app's are.
//!
//! `SILICO_VIEWPORT_SCALE=1` draws the viewport at one pixel a point whatever the screen, its
//! layer scaling the frame to the window: how a 1x screen shows the frame, on a Retina one.
//! Ctrl+Alt+Shift+L destroys the viewport's device, as a GPU reset would lose it: the spike's
//! proof that the rest of the window goes on. `SILICO_MISSING_CLOSES=1` has the window that says
//! which workers are missing close itself after a second, as a person would close it: for the
//! test that runs this where windows open (tests/binary.rs).

use std::ffi::OsStr;
use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, Entity, KeyBinding, Pixels, QuitMode, Size, TaskExt as _,
    TitlebarOptions, Window, WindowBounds, WindowOptions, actions, px, size,
};
use silico_app_gpui::missing::Missing;
use silico_app_gpui::{Adapter, Shell, Start, actions};
use silico_core::command::Sessions;
use silico_core::views::NamedView;
use silico_ui::pane_widths::{BROWSER_MIN_W, KeptLayout, PROPERTIES_MIN_W};
use silico_ui::theme::CANVAS_MIN_WIDTH;

actions!(silico_app_gpui, [LoseViewportDevice]);

/// The window's size when it opens, centred on the main screen.
const WINDOW: Size<Pixels> = size(px(1280.0), px(800.0));

/// The most pixels per point `SILICO_VIEWPORT_SCALE` may ask for.
const MOST_SCALE: f32 = 8.0;

/// The viewport's pixels per point that `SILICO_VIEWPORT_SCALE`'s value, `var`, asks for: a
/// number above 0 and at most [`MOST_SCALE`], or none (the window's own) for anything else.
fn viewport_scale(var: Option<&str>) -> Option<f32> {
    var.and_then(|s| s.parse::<f32>().ok())
        .filter(|s| s.is_finite() && *s > 0.0 && *s <= MOST_SCALE)
}

/// The least the window's made: the side panes at their leasts with the canvas's between them,
/// and the egui app's least height, which leaves the toolbar still to be ported its room.
const LEAST: Size<Pixels> = size(
    px(BROWSER_MIN_W + PROPERTIES_MIN_W + CANVAS_MIN_WIDTH),
    px(336.0),
);

/// The window opened at `bounds`, windowed.
fn window_options(bounds: Bounds<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(LEAST),
        titlebar: Some(TitlebarOptions {
            title: Some("Silico".into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Whether there's a screen to show a window on: always but on Linux with neither X11 nor
/// Wayland, where GPUI opens windows nobody sees.
fn has_screen(display: Option<&OsStr>, wayland: Option<&OsStr>) -> bool {
    !cfg!(target_os = "linux")
        || [display, wayland]
            .into_iter()
            .flatten()
            .any(|v| !v.is_empty())
}

fn main() -> ExitCode {
    silico_core::logging::init();
    let workers = match silico_core::workers::find() {
        Ok(workers) => workers,
        Err(missing) => return cant_start(missing),
    };
    let sessions = Arc::new(Sessions::new(workers.kernel).rendering(workers.renderer));
    // Warmed off the UI thread: a person's first rebuild needn't wait for a process.
    let warming = Arc::clone(&sessions);
    let warmed = std::thread::Builder::new()
        .name("silico-warm".to_owned())
        .spawn(move || {
            let (kernel, sketches) = warming.warm(1, 1);
            tracing::info!(kernel, sketches, "warmed the workers");
        });
    if let Err(e) = warmed {
        tracing::warn!("the workers can't be warmed ahead of the first rebuild: {e}");
    }
    // Read off the UI thread, from the platform's app-data folder.
    let layout = KeptLayout::default_file().map_or_else(KeptLayout::unkept, KeptLayout::at);
    let start = Start {
        path: std::env::args_os().nth(1).map(Into::into),
        view: NamedView::TopFrontRight,
        adapter: if cfg!(target_os = "macos") {
            Adapter::Metal
        } else {
            Adapter::Software
        },
        scale: viewport_scale(std::env::var("SILICO_VIEWPORT_SCALE").ok().as_deref()),
    };
    // Before the app runs, which gives AppKit its delegate.
    #[cfg(target_os = "macos")]
    let quits = silico_surface::QuitRequests::catch(c"GPUIApplicationDelegate")
        .inspect_err(|e| tracing::error!("the Dock's Quit and a logout won't ask first: {e}"));
    show(move |window, cx| {
        let shell = cx.new(|cx| Shell::new(sessions, start, cx));
        shell.update(cx, |shell, cx| shell.keep_layout(layout, cx));
        actions::install(&shell, window, cx);
        #[cfg(target_os = "macos")]
        if let Ok(quits) = &quits {
            quits.ask(actions::may_end(&shell, window, cx));
        }
        cx.bind_keys([KeyBinding::new(
            "ctrl-alt-shift-l",
            LoseViewportDevice,
            None,
        )]);
        let lose = shell.clone();
        cx.on_action(move |_: &LoseViewportDevice, cx| {
            lose.update(cx, |shell, cx| shell.lose_device(cx));
        });
        cx.new(|cx| gpui_core::Root::new(shell, window, cx))
    });
    ExitCode::SUCCESS
}

/// The app's end where its workers are `missing`: each said to the terminal, and in a window
/// where there's a screen for one, till it's closed; then exit 2.
fn cant_start(missing: Vec<String>) -> ExitCode {
    {
        let mut stderr = std::io::stderr().lock();
        for why in &missing {
            let _ = writeln!(stderr, "silico-app-gpui: {why}");
        }
    }
    let env = |name| std::env::var_os(name);
    if has_screen(env("DISPLAY").as_deref(), env("WAYLAND_DISPLAY").as_deref()) {
        show(move |window, cx| {
            // macOS ends the process itself as the app quits, with a code of its own.
            cx.on_app_quit(|_| async { std::process::exit(2) }).detach();
            if std::env::var_os("SILICO_MISSING_CLOSES").is_some_and(|v| v == "1") {
                window
                    .spawn(cx, async move |cx| {
                        cx.background_executor().timer(Duration::from_secs(1)).await;
                        let _ = writeln!(
                            std::io::stderr().lock(),
                            "silico-app-gpui: closing the window"
                        );
                        let _ = cx.update(|window, _| window.remove_window());
                    })
                    .detach();
            }
            let missing = cx.new(|_| Missing::new(missing));
            cx.new(|cx| gpui_core::Root::new(missing, window, cx))
        });
    }
    ExitCode::from(2)
}

/// The app run with one window, `root` in it, till it's closed.
fn show(root: impl FnOnce(&mut Window, &mut App) -> Entity<gpui_core::Root> + 'static) {
    gpui_platform::application()
        .with_assets(gpui_core::Icons)
        .run(move |cx| {
            gpui_core::init(cx);
            if let Err(e) = cx.text_system().add_fonts(silico_app_gpui::fonts()) {
                tracing::warn!("the app's fonts couldn't be loaded: {e}");
            }
            let options = window_options(Bounds::centered(None, WINDOW, cx));
            // GPUI ends the process without dropping the sessions; each worker ends once its
            // socket closes with the process, after the request it's running, if any.
            cx.set_quit_mode(QuitMode::LastWindowClosed);
            let opening = cx.open_window(options, root);
            // The window opens a tick later, off this closure.
            cx.spawn(async move |cx| match opening.await {
                Ok(_) => {
                    cx.update(|cx| cx.activate(true));
                    Ok(())
                }
                Err(e) => {
                    tracing::error!("the window couldn't be opened: {e}");
                    cx.update(|cx| cx.quit());
                    Err(e)
                }
            })
            .detach_and_log_err(cx);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn the_viewport_scale_is_a_number_above_0_and_at_most_8() {
        assert_eq!(viewport_scale(None), None);
        assert_eq!(viewport_scale(Some("1")), Some(1.0));
        assert_eq!(viewport_scale(Some("2.5")), Some(2.5));
        assert_eq!(viewport_scale(Some("8")), Some(8.0));
        assert_eq!(viewport_scale(Some("0.001")), Some(0.001));
        // Just over 8: the next f32 above it.
        let over = f32::from_bits(8.0f32.to_bits() + 1);
        assert_eq!(viewport_scale(Some(&over.to_string())), None);
        assert_eq!(viewport_scale(Some("8.5")), None);
        for refused in [
            "0", "-0", "-1", "-8", "NaN", "nan", "inf", "-inf", "infinity", "", "two",
        ] {
            assert_eq!(viewport_scale(Some(refused)), None, "{refused:?}");
        }
    }

    #[test]
    fn the_window_opens_windowed_at_its_bounds() {
        let bounds = Bounds::new(point(px(10.0), px(20.0)), WINDOW);
        let options = window_options(bounds);
        assert_eq!(options.window_bounds, Some(WindowBounds::Windowed(bounds)));
        // 200 and 232 beside the canvas's 340.
        assert_eq!(options.window_min_size, Some(size(px(772.0), px(336.0))));
    }

    #[test]
    fn linux_has_a_screen_where_x11_or_wayland_says_so() {
        let some = Some(OsStr::new(":0"));
        let empty = Some(OsStr::new(""));
        assert!(has_screen(some, None) && has_screen(None, some) && has_screen(empty, some));
        let elsewhere = !cfg!(target_os = "linux");
        assert_eq!(has_screen(None, None), elsewhere);
        assert_eq!(has_screen(empty, empty), elsewhere);
    }
}
