//! The menu bar on macOS: the app menu alone, as winit's own has it, but for its Quit.
//! winit's, with its Command+Q, is AppKit's `terminate:`, which ends the app without telling
//! it, every unsaved edit lost (winit's issue 4925, egui's 7115). This one closes the window,
//! as its close button does, so the app asks about unsaved edits first.
//!
//! The Dock's Quit, a logout, and a restart come from no menu: they're `terminate:` still.

use eframe::egui::{Context, ViewportCommand, ViewportId};
use muda::accelerator::{Accelerator, CMD_OR_CTRL, Code};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

/// Puts the menu bar up, in place of winit's, for the rest of the run: once, from the app's
/// creation, when winit's is there. Its Quit closes the window `ctx` draws.
pub fn show(ctx: &Context) -> Result<(), muda::Error> {
    let quit = MenuItem::new(
        "Quit Silico",
        true,
        Some(Accelerator::new(CMD_OR_CTRL, Code::KeyQ)),
    );
    let app = Submenu::with_items(
        "Silico",
        true,
        &[
            &PredefinedMenuItem::about(Some("About Silico"), None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::hide(Some("Hide Silico")),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &quit,
        ],
    )?;
    let menu = Menu::with_items(&[&app])?;
    let (ctx, quit) = (ctx.clone(), quit.id().clone());
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id == quit {
            ctx.send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
        }
    }));
    menu.init_for_nsapp();
    // Dropped, it would take the menu bar down.
    std::mem::forget(menu);
    Ok(())
}
