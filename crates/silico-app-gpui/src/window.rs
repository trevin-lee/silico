//! The window's parts around the viewport: the bar along its top, the panes at its sides, the
//! status bar, and the question asked over it all. Fusion's layout: the browser at the left,
//! the canvas, the properties at the right, and the timeline under them.
//!
//! The top bar holds the File commands and the open documents until the app bar and its menus
//! are ported (docs/design/gpui-port.md, section 8, step 9). A switch between workspaces, once
//! there's more than Design's, goes in it, before the documents.

use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};
use gpui_core::{
    AlertDialog, Button, ButtonVariants as _, Disableable as _, IconName, Selectable as _,
    Sizable as _,
};
use silico_core::kernel::Clients;
use silico_ui::pane_widths::{
    BROWSER_MIN_W, BROWSER_STRIP_W, PROPERTIES_MIN_W, PROPERTIES_W, Widths,
};

use crate::documents::{Answer, Asking, Documents};
use crate::split::{Pane, Split};
use crate::theme::{self, rgba};
use crate::{MONO_FONT, Shell};

/// The question asked, in words: its title, what follows from it, and its buttons past Cancel,
/// each its ID, its words, its answer, and whether it drops something.
struct Question {
    title: String,
    description: String,
    buttons: Vec<(&'static str, &'static str, Answer, bool)>,
}

/// What `documents` asks the person, in the egui app's words.
fn question<P: Clients + 'static>(documents: &Documents<P>) -> Option<Question> {
    Some(match documents.asking()? {
        Asking::Close(id) => Question {
            title: format!("Save changes to {} before closing?", documents.name(id)),
            description: "It has unsaved edits. Closing without saving drops them.".to_owned(),
            buttons: vec![
                ("asking-go", "Don't save", Answer::Go, true),
                ("asking-save", "Save", Answer::Save, false),
            ],
        },
        Asking::Quit => Question {
            title: "Save changes before quitting?".to_owned(),
            description: format!(
                "Unsaved: {}. Quitting without saving drops their edits.",
                documents.unsaved().join(", ")
            ),
            buttons: vec![
                ("asking-go", "Don't save", Answer::Go, true),
                ("asking-save", "Save all", Answer::Save, false),
            ],
        },
        Asking::Revert(id) => Question {
            title: format!("Revert {} to saved?", documents.name(id)),
            description: "It has unsaved edits. Reverting to the saved file drops them.".to_owned(),
            buttons: vec![("asking-go", "Revert, discard my edits", Answer::Go, true)],
        },
        Asking::Replace { path, .. } => Question {
            title: "Replace the file?".to_owned(),
            description: format!("{path} already exists. Replace it?"),
            buttons: vec![("asking-go", "Replace", Answer::Go, true)],
        },
    })
}

impl<P: Clients + 'static> Shell<P> {
    /// The bar along the window's top: the File commands, each off while it does nothing, and
    /// the open documents, an asterisk after one with unsaved edits.
    pub(crate) fn top_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = self.documents.shown();
        let (can_save, can_revert) =
            shown.map_or((false, false), |d| (d.can_save(), d.can_revert()));
        let open = shown.is_some_and(|d| !d.closing());
        let commands = [
            self.file_command("file-new", "New", true, Documents::new_part, cx),
            self.file_command("file-open", "Open", true, Documents::ask_open, cx),
            self.file_command("file-save", "Save", can_save, Documents::save, cx),
            self.file_command("file-save-as", "Save As", open, Documents::save_as, cx),
            self.file_command("file-revert", "Revert", can_revert, Documents::revert, cx),
            self.file_command("file-close", "Close", open, Documents::close, cx),
        ];
        let current = shown.map(|d| *d.id());
        let documents = self.documents.list().iter().map(|document| {
            let id = *document.id();
            let name = document.name();
            let label = if document.unsaved() {
                format!("{name}*")
            } else {
                name.to_owned()
            };
            Button::new(SharedString::from(format!("document-{id}")))
                .ghost()
                .xsmall()
                .focus_on_press(false)
                .selected(Some(id) == current)
                .label(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.command(cx, |documents| documents.show(&id));
                }))
        });
        div()
            .id("top-bar")
            .debug_selector(|| "top-bar".to_owned())
            .flex_none()
            .h(px(theme::TOP_BAR_HEIGHT))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .overflow_hidden()
            .bg(rgba(theme::BOTTOM_BAR_BG))
            .border_b_1()
            .border_color(rgba(theme::PANEL_BORDER))
            .children(commands)
            .child(div().w(px(12.0)).flex_none())
            .children(documents)
            .into_any_element()
    }

    fn file_command(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        f: impl Fn(&mut Documents<P>) + 'static,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .ghost()
            .xsmall()
            .focus_on_press(false)
            .label(label)
            .disabled(!on)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.command(cx, &f)))
    }

    /// The browser, the canvas, and the properties side by side, over the timeline.
    pub(crate) fn panes(&self, canvas: AnyElement, cx: &mut Context<Self>) -> Split {
        let kept = self.kept;
        let border = rgba(theme::PANEL_BORDER);
        let browser = pane("Browser", {
            chevron(
                "browser-collapse",
                "Collapse browser",
                IconName::ChevronLeft,
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.collapse_browser(true, cx);
            }))
            .into_any_element()
        });
        let strip = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(2.0))
            .bg(rgba(theme::PANEL_BG))
            .child(
                chevron("browser-show", "Show browser", IconName::ChevronRight).on_click(
                    cx.listener(|this, _: &ClickEvent, _, cx| this.collapse_browser(false, cx)),
                ),
            );
        let resized = cx.listener(|this, sizes: &[gpui::Pixels], _, cx| {
            if let [browser, properties] = *sizes {
                this.kept.widths = Widths {
                    browser: f32::from(browser),
                    properties: f32::from(properties),
                };
                this.keep(cx);
            }
        });
        let columns = Split::horizontal("columns")
            .border(border)
            .sizes([px(kept.widths.browser), px(kept.widths.properties)])
            .on_resize(resized)
            .pane(
                Pane::new(browser)
                    .min(px(BROWSER_MIN_W))
                    .collapsed(kept.browser_collapsed)
                    .strip(px(BROWSER_STRIP_W), strip)
                    .accessibility_label("Browser"),
            )
            .pane(Pane::new(canvas).fill().min(px(theme::CANVAS_MIN_WIDTH)))
            .pane(
                Pane::new(pane("Properties", div().into_any_element()))
                    .size(px(PROPERTIES_W))
                    .min(px(PROPERTIES_MIN_W))
                    .accessibility_label("Properties"),
            );
        Split::vertical("rows")
            .border(border)
            .pane(Pane::new(columns).fill())
            .pane(
                Pane::new(self.timeline.element())
                    .fixed()
                    .size(px(theme::TIMELINE_HEIGHT)),
            )
    }

    /// The bar along the window's foot: what's selected, and what the last command came to.
    pub(crate) fn status_bar(&self) -> AnyElement {
        let selected = SharedString::from(
            self.viewport
                .selected()
                .map_or_else(|| "Nothing selected".to_owned(), |s| s.name.clone()),
        );
        let note = self
            .documents
            .note()
            .map(|n| SharedString::from(n.to_owned()));
        div()
            .flex_none()
            .h(px(theme::STATUS_BAR_HEIGHT))
            .px(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .bg(rgba(theme::BOTTOM_BAR_BG))
            .border_t_1()
            .border_color(rgba(theme::PANEL_BORDER))
            .text_size(px(12.0))
            .text_color(rgba(theme::TEXT_SUBDUED))
            .child(
                div()
                    .id("status")
                    .role(Role::Status)
                    .aria_label(selected.clone())
                    .debug_selector(|| "status".to_owned())
                    .min_w_0()
                    .truncate()
                    .font_family(MONO_FONT)
                    .child(selected),
            )
            .when_some(note, |bar, note| {
                bar.child(
                    div()
                        .id("note")
                        .role(Role::Status)
                        .aria_label(note.clone())
                        .debug_selector(|| "note".to_owned())
                        .flex_none()
                        .child(note),
                )
            })
            .into_any_element()
    }

    /// The question asked over the window, if one is: Escape is its Cancel.
    pub(crate) fn asking(&self, cx: &mut Context<Self>) -> AlertDialog {
        // Drawn closed too, so the keyboard goes back to what had it.
        let dialog = AlertDialog::new("asking");
        let Some(question) = question(&self.documents) else {
            return dialog.open(false);
        };
        let dismiss = cx.entity().downgrade();
        let mut dialog = dialog
            .open(true)
            .title(question.title)
            .description(question.description)
            .on_dismiss(move |_, _, cx: &mut App| {
                let _ = dismiss.update(cx, |this, cx| this.answer(Answer::Cancel, cx));
            })
            .cancel(
                Button::new("asking-cancel")
                    .outline()
                    .label("Cancel")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.answer(Answer::Cancel, cx);
                    })),
            );
        for (id, label, gives, drops) in question.buttons {
            let button = Button::new(id)
                .label(label)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.answer(gives, cx)));
            dialog = dialog.action(if drops {
                button.destructive()
            } else {
                button.primary()
            });
        }
        dialog
    }
}

/// A side pane: its title row, `beside` at the row's right, and room for what's ported to it.
fn pane(title: &'static str, beside: AnyElement) -> impl IntoElement {
    div().size_full().bg(rgba(theme::PANEL_BG)).child(
        div()
            .h(px(theme::TITLE_BAR_HEIGHT))
            .pl(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .text_size(px(theme::HEADER_SIZE))
            .text_color(rgba(theme::TEXT_SUBDUED))
            .child(title.to_uppercase())
            .child(beside),
    )
}

/// A button that's a chevron alone, called `label`.
fn chevron(id: &'static str, label: &'static str, icon: IconName) -> Button {
    Button::new(id)
        .ghost()
        .xsmall()
        .focus_on_press(false)
        .icon(icon)
        .accessibility_label(label)
}
