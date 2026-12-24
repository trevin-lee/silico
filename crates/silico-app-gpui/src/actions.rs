//! The File menu's commands and Quit, each an action the menu bar and the keys run through
//! the same code: on the shell itself, wherever the keyboard is, since the window has one.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext, Entity, KeyBinding, Menu, MenuItem, WeakEntity, Window,
    actions,
};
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

/// How long GPUI is left before a quit it was too busy for is asked about again.
const BUSY_WAIT: Duration = Duration::from_millis(50);

/// Whether the app may end now, asked by what isn't a window's close or an action: the quits
/// macOS asks for (the Dock's, a logout, a restart). As `window`'s close ([`Shell::may_close`]),
/// it asks the person first if a document holds edits, and the window closes, ending the app,
/// once they're answered for: each time it's asked, its question brought in front of every app's
/// windows, since the person asked from elsewhere. Asked while GPUI is in the middle of
/// something, when nothing can be asked, it may not; it's then asked again as soon as GPUI is
/// free, and the app ends if it may. Once the window has closed, it may.
pub fn may_end<P: Clients + 'static>(
    shell: &Entity<Shell<P>>,
    window: &Window,
    cx: &App,
) -> impl Fn() -> bool + use<P> {
    let (shell, window) = (shell.downgrade(), window.window_handle());
    let closed = Rc::new(Cell::new(false));
    let closes = Rc::clone(&closed);
    let watching = cx.on_window_closed(move |_, id| {
        if id == window.window_id() {
            closes.set(true);
        }
    });
    let later = Rc::new(Cell::new(false));
    let cx = cx.to_async();
    move || {
        // Watched for as long as this is asked.
        let _ = &watching;
        if closed.get() {
            return true;
        }
        ask_to_end(&shell, window, &mut cx.clone()).unwrap_or_else(|e| {
            if !later.replace(true) {
                tracing::info!("a quit is asked about once the app is free: {e:#}");
                let (shell, closed, later) = (shell.clone(), Rc::clone(&closed), Rc::clone(&later));
                cx.spawn(async move |cx| {
                    // GPUI runs this once it's free. Were it not, it's asked again, never
                    // borrowed by force: a panic here would end the app, its edits lost. With the
                    // window gone, nothing is left to ask, and the app is ending.
                    let may = loop {
                        if closed.get() {
                            break false;
                        }
                        match ask_to_end(&shell, window, cx) {
                            Ok(may) => break may,
                            Err(_) => cx.background_executor().timer(BUSY_WAIT).await,
                        }
                    };
                    later.set(false);
                    if may {
                        cx.update(|cx| cx.quit());
                    }
                })
                .detach();
            }
            false
        })
    }
}

/// The shell in `window` asked whether the app may end, its window brought forward if not (a
/// question, a file dialog, or a save still running holds it); true with the shell gone, as
/// nothing is open. An error if GPUI can't reach the window now, or it's gone.
fn ask_to_end<P: Clients + 'static>(
    shell: &WeakEntity<Shell<P>>,
    window: AnyWindowHandle,
    cx: &mut impl AppContext,
) -> gpui::Result<bool> {
    window.update(cx, |_, window, cx| {
        let Some(shell) = shell.upgrade() else {
            return true;
        };
        let may = shell.update(cx, |shell, cx| shell.may_close(cx));
        if !may {
            cx.activate(true);
            window.activate_window();
        }
        may
    })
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
