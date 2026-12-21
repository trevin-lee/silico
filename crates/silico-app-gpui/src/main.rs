//! `silico-app-gpui [FILE]`: the GPUI spike's window (docs/design/gpui-port.md), the
//! document at FILE open in it. Its workers are found beside it, as the egui app's are.
//!
//! `SILICO_VIEWPORT_SCALE=1` draws the viewport at one pixel a point whatever the screen, its
//! layer scaling the frame to the window: how a 1x screen shows the frame, on a Retina one.
//! Ctrl+Alt+Shift+L destroys the viewport's device, as a GPU reset would lose it: the spike's
//! proof that the rest of the window goes on.

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

use gpui::{
    AppContext as _, Bounds, KeyBinding, Pixels, QuitMode, Size, TaskExt as _, WindowBounds,
    WindowOptions, actions, px, size,
};
use silico_app_gpui::{Adapter, Shell, Start};
use silico_core::command::Sessions;
use silico_core::views::NamedView;

actions!(silico_app_gpui, [LoseViewportDevice, Quit]);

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

/// The window opened at `bounds`, windowed.
fn window_options(bounds: Bounds<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        ..Default::default()
    }
}

fn main() -> ExitCode {
    silico_core::logging::init();
    let workers = match silico_core::workers::find() {
        Ok(workers) => workers,
        Err(missing) => {
            let mut stderr = std::io::stderr().lock();
            for why in &missing {
                let _ = writeln!(stderr, "silico-app-gpui: {why}");
            }
            return ExitCode::from(2);
        }
    };
    let sessions = Arc::new(Sessions::new(workers.kernel).rendering(workers.renderer));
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
    gpui_platform::application().run(move |cx| {
        gpui_core::init(cx);
        if let Err(e) = cx.text_system().add_fonts(silico_app_gpui::fonts()) {
            tracing::warn!("the app's fonts couldn't be loaded: {e}");
        }
        let options = window_options(Bounds::centered(None, WINDOW, cx));
        // Closing the window quits, as the egui app's does, and so does Cmd+Q. GPUI ends the
        // process without dropping the sessions; each worker ends once its socket closes
        // with the process, after the request it's running, if any.
        cx.set_quit_mode(QuitMode::LastWindowClosed);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("ctrl-alt-shift-l", LoseViewportDevice, None),
            KeyBinding::new("cmd-q", Quit, None),
        ]);
        let opening = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| Shell::new(sessions, start, cx));
            let lose = shell.clone();
            cx.on_action(move |_: &LoseViewportDevice, cx| {
                lose.update(cx, |shell, cx| shell.lose_device(cx));
            });
            cx.new(|cx| gpui_core::Root::new(shell, window, cx))
        });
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
    ExitCode::SUCCESS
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
    }
}
