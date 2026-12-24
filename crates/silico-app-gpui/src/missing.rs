//! What the app shows when it can't start: each worker it's missing and where it looked
//! (`silico_core::workers::find`), in a window of its own that needs no worker, so a person
//! who started the app from the Finder or the Dock, with no terminal to read, sees why.

use gpui::{
    Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_core::{Button, ButtonVariants as _};

use crate::UI_FONT;
use crate::theme::{self, rgba};

/// The window listing why the app can't start.
pub struct Missing {
    lines: Vec<SharedString>,
}

impl Missing {
    /// A window saying `lines`, each a missing worker's.
    pub fn new(lines: impl IntoIterator<Item = String>) -> Self {
        Missing {
            lines: lines.into_iter().map(SharedString::from).collect(),
        }
    }
}

impl Render for Missing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .p(px(12.0))
            .bg(rgba(theme::PANEL_BG))
            .font_family(UI_FONT)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(12.0))
            .text_color(rgba(theme::TEXT_DEFAULT))
            .child(
                div()
                    .text_size(px(16.0))
                    .text_color(rgba(theme::TEXT_STRONG))
                    .child("Silico can't start: its install is missing workers"),
            )
            .children(self.lines.iter().enumerate().map(|(k, line)| {
                div()
                    .id(("missing-worker", k))
                    .role(Role::Alert)
                    .aria_label(line.clone())
                    .text_color(rgba(theme::ERROR_TEXT))
                    .child(line.clone())
            }))
            .child("Install Silico again, or build its workers beside it.")
            .child(
                Button::new("missing-quit")
                    .outline()
                    .label("Quit")
                    .on_click(|_, _, cx| cx.quit()),
            )
    }
}
