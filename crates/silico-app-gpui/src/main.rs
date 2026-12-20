//! `silico-app-gpui [FILE]`: the GPUI spike's window (docs/design/gpui-port.md), the
//! document at FILE open in it. Its workers are found beside it, as the egui app's are.
//!
//! `SILICO_VIEWPORT_SCALE=1` draws the viewport at one pixel a point whatever the screen,
//! GPUI scaling the frame to it: how a 1x screen shows the frame, on a Retina one.

use std::io::Write as _;
use std::process::ExitCode;
use std::sync::Arc;

use gpui::{AppContext as _, Bounds, WindowBounds, WindowOptions, px, size};
use silico_app_gpui::{Adapter, Shell, Start};
use silico_core::command::Sessions;
use silico_core::views::NamedView;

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
        scale: std::env::var("SILICO_VIEWPORT_SCALE")
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|s| s.is_finite() && *s > 0.0 && *s <= 8.0),
    };
    gpui_platform::application().run(move |cx| {
        gpui_core::init(cx);
        if let Err(e) = cx.text_system().add_fonts(silico_app_gpui::fonts()) {
            tracing::warn!("the app's fonts couldn't be loaded: {e}");
        }
        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            let shell = cx.new(|cx| Shell::new(sessions, start, cx));
            cx.new(|cx| gpui_core::Root::new(shell, window, cx))
        });
        match opened {
            Ok(_) => cx.activate(true),
            Err(e) => {
                tracing::error!("the window couldn't be opened: {e}");
                cx.quit();
            }
        }
    });
    ExitCode::SUCCESS
}
