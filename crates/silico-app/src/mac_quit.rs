//! The quits macOS asks for: Command+Q, the menu's Quit, the Dock's, a logout, and a restart.
//! winit answers none (its issue 4925, egui's 7115), so each would end the app without telling
//! it, every unsaved edit lost.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{Context, ViewportCommand, ViewportId};
use silico_surface::{QuitError, QuitRequests};

/// Has each quit end the app only while nothing is `unsaved` ([`crate::App::holds_unsaved`]).
/// Otherwise it's refused, and the window `ctx` draws is told to close, as its close button
/// tells it, so the app asks, brought forward. From the app's creation, once winit's delegate
/// is there.
pub fn ask_first(ctx: &Context, unsaved: Arc<AtomicBool>) -> Result<(), QuitError> {
    let ctx = ctx.clone();
    QuitRequests::catch_in(c"WinitApplicationDelegate")?.ask(move || {
        let unsaved = unsaved.load(Ordering::Relaxed);
        if unsaved {
            silico_surface::unhide();
            for told in [ViewportCommand::Close, ViewportCommand::Focus] {
                ctx.send_viewport_cmd_to(ViewportId::ROOT, told);
            }
        }
        !unsaved
    });
    Ok(())
}
