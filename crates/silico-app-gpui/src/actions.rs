//! The File menu's commands and Quit, each an action the menu bar and the keys run through
//! the same code: on the shell itself, wherever the keyboard is, since the window has one.

use gpui::{App, Entity, KeyBinding, Menu, MenuItem, WeakEntity, Window, actions};
use silico_core::kernel::Clients;

use crate::Shell;

actions!(
    silico_app_gpui,
    [
        /// A new, untitled part.
        New,
        /// Opens a document the file dialog picks.
        Open,
        /// Saves the document shown.
        Save,
        /// Saves the document shown to a file the file dialog names.
        SaveAs,
        /// Goes back to the saved file of the document shown.
        Revert,
        /// Closes the document shown.
        Close,
        /// Closes every document, then the window.
        Quit
    ]
);

/// Keys held with Cmd on macOS and Ctrl elsewhere, as `KeyBinding::new` reads them.
macro_rules! keys {
    ($rest:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $rest)
        } else {
            concat!("ctrl-", $rest)
        }
    };
}

/// The keys, the menu bar, and what each action does to `shell`. The keys are the egui app's:
/// Cmd on macOS, Ctrl elsewhere. And `window`, asked to close, asks the shell first.
pub fn install<P: Clients + 'static>(shell: &Entity<Shell<P>>, window: &Window, cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(keys!("n"), New, None),
        KeyBinding::new(keys!("o"), Open, None),
        KeyBinding::new(keys!("s"), Save, None),
        KeyBinding::new(keys!("shift-s"), SaveAs, None),
        KeyBinding::new(keys!("w"), Close, None),
        KeyBinding::new(keys!("q"), Quit, None),
    ]);
    cx.set_menus([
        Menu::new("Silico").items([MenuItem::action("Quit Silico", Quit)]),
        Menu::new("File").items([
            MenuItem::action("New", New),
            MenuItem::action("Open…", Open),
            MenuItem::separator(),
            MenuItem::action("Save", Save),
            MenuItem::action("Save As…", SaveAs),
            MenuItem::action("Revert to Saved", Revert),
            MenuItem::separator(),
            MenuItem::action("Close", Close),
        ]),
    ]);
    let shell = shell.downgrade();
    let closing = shell.clone();
    window.on_window_should_close(cx, move |_, cx| {
        closing
            .update(cx, |shell, cx| shell.may_close(cx))
            .unwrap_or(true)
    });
    on(&shell, cx, |_: &New, documents| documents.new_part());
    on(&shell, cx, |_: &Open, documents| documents.ask_open());
    on(&shell, cx, |_: &Save, documents| documents.save());
    on(&shell, cx, |_: &SaveAs, documents| documents.save_as());
    on(&shell, cx, |_: &Revert, documents| documents.revert());
    on(&shell, cx, |_: &Close, documents| documents.close());
    on(&shell, cx, |_: &Quit, documents| documents.ask_quit());
}

/// Action `A` does `f` to the shell's documents, unless the person is being asked something
/// ([`Shell::command`]).
fn on<P: Clients + 'static, A: gpui::Action>(
    shell: &WeakEntity<Shell<P>>,
    cx: &mut App,
    f: impl Fn(&A, &mut crate::documents::Documents<P>) + 'static,
) {
    let shell = shell.clone();
    cx.on_action(move |action: &A, cx| {
        let _ = shell.update(cx, |shell, cx| {
            shell.command(cx, |documents| f(action, documents));
        });
    });
}
