//! The File menu's commands and Quit, each an action the menu bar and the keys run through
//! the same code: on the shell itself, wherever the keyboard is, since the window has one.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext, BackgroundExecutor, Entity, KeyBinding, Menu, MenuItem,
    WeakEntity, Window, actions,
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
                    // GPUI runs this once it's free. Were it not, the app is never borrowed by
                    // force: a panic here would end it, its edits lost.
                    let executor = cx.background_executor().clone();
                    let may = ask_till_free(&closed, &executor, || ask_to_end(&shell, window, cx));
                    let may = may.await;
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

/// `ask`'s answer once it gives one: asked now, and again each [`BUSY_WAIT`] it can't be. False if
/// the window is `closed` first: nothing is left to ask, and the app is ending.
async fn ask_till_free(
    closed: &Cell<bool>,
    executor: &BackgroundExecutor,
    mut ask: impl FnMut() -> gpui::Result<bool>,
) -> bool {
    while !closed.get() {
        match ask() {
            Ok(may) => return may,
            Err(_) => executor.timer(BUSY_WAIT).await,
        }
    }
    false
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    /// How many times `answers` are asked for at first and after each [`BUSY_WAIT`] since, an
    /// error once they've run out, and what it comes to; the window closed after `closes` waits.
    fn asked(
        answers: &'static [Option<bool>],
        closes: Option<usize>,
    ) -> (Vec<usize>, Option<bool>) {
        let cx = TestAppContext::single();
        let closed = Rc::new(Cell::new(closes == Some(0)));
        let asks = Rc::new(Cell::new(0));
        let ended = Rc::new(Cell::new(None));
        let executor = cx.executor();
        let (closing, asking, ending) = (Rc::clone(&closed), Rc::clone(&asks), Rc::clone(&ended));
        cx.foreground_executor()
            .spawn(async move {
                let may = ask_till_free(&closing, &executor, || {
                    let answer = answers.get(asking.get()).copied().flatten();
                    asking.set(asking.get() + 1);
                    answer.ok_or_else(|| std::io::Error::other("the app is busy").into())
                });
                ending.set(Some(may.await));
            })
            .detach();
        let mut counts = Vec::new();
        for waited in 1..=4 {
            cx.run_until_parked();
            counts.push(asks.get());
            // Just short of the wait, nothing's asked again.
            cx.executor()
                .advance_clock(BUSY_WAIT - Duration::from_millis(1));
            cx.run_until_parked();
            assert_eq!(asks.get(), counts[waited - 1]);
            if closes == Some(waited) {
                closed.set(true);
            }
            cx.executor().advance_clock(Duration::from_millis(1));
        }
        cx.quit();
        (counts, ended.get())
    }

    #[test]
    fn a_quit_is_asked_about_till_the_app_is_free_or_its_window_closed() {
        assert_eq!(asked(&[Some(true)], None), (vec![1, 1, 1, 1], Some(true)));
        assert_eq!(
            asked(&[None, None, Some(true)], None),
            (vec![1, 2, 3, 3], Some(true))
        );
        assert_eq!(
            asked(&[None, None, Some(false)], None),
            (vec![1, 2, 3, 3], Some(false))
        );
        // Busy throughout, it's still being asked; closed, it's asked no more.
        assert_eq!(asked(&[], None), (vec![1, 2, 3, 4], None));
        assert_eq!(asked(&[], Some(2)), (vec![1, 2, 2, 2], Some(false)));
        assert_eq!(asked(&[], Some(0)), (vec![0, 0, 0, 0], Some(false)));
    }
}
