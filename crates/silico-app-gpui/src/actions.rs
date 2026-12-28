//! The File menu's commands, the View menu's (Fit, Home, the named views, and Look At), and Quit,
//! each an action the menu bar and the keys run through the same code: on the shell itself,
//! wherever the keyboard is, since the window has one.

use gpui::{App, Context, Entity, KeyBinding, Menu, MenuItem, WeakEntity, Window, actions};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_ui::navigate::ISOMETRIC;
use silico_ui::view_camera::ViewAsk;
use silico_ui::words::{self, view_words};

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
        Quit,
        /// Fits the view to all it shows, looking as it looks.
        Fit,
        /// The document's named view, fitted to all it shows.
        HomeView,
        /// The view from the front.
        Front,
        /// The view from the back.
        Back,
        /// The view from the left.
        Left,
        /// The view from the right.
        Right,
        /// The view from the top.
        Top,
        /// The view from the bottom.
        Bottom,
        /// The view from the top, front, and right.
        Isometric,
        /// The view square to the flat face selected.
        LookAt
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
        KeyBinding::new("f6", Fit, None),
        KeyBinding::new("home", HomeView, None),
        KeyBinding::new(keys!("1"), Front, None),
        KeyBinding::new(keys!("2"), Back, None),
        KeyBinding::new(keys!("3"), Left, None),
        KeyBinding::new(keys!("4"), Right, None),
        KeyBinding::new(keys!("5"), Top, None),
        KeyBinding::new(keys!("6"), Bottom, None),
        KeyBinding::new(keys!("7"), Isometric, None),
        KeyBinding::new(keys!("8"), LookAt, None),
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
        Menu::new("View").items([
            MenuItem::action(words::FIT, Fit),
            MenuItem::action(words::HOME_VIEW, HomeView),
            MenuItem::separator(),
            MenuItem::action(view_words(NamedView::Front), Front),
            MenuItem::action(view_words(NamedView::Back), Back),
            MenuItem::action(view_words(NamedView::Left), Left),
            MenuItem::action(view_words(NamedView::Right), Right),
            MenuItem::action(view_words(NamedView::Top), Top),
            MenuItem::action(view_words(NamedView::Bottom), Bottom),
            MenuItem::action(words::ISOMETRIC, Isometric),
            MenuItem::separator(),
            MenuItem::action(words::LOOK_AT, LookAt),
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
    on_view(&shell, cx, |_: &Fit, shell, cx| {
        shell.look(ViewAsk::Fit, cx)
    });
    on_view(&shell, cx, |_: &HomeView, shell, cx| shell.home(cx));
    named::<P, Front>(&shell, cx, NamedView::Front);
    named::<P, Back>(&shell, cx, NamedView::Back);
    named::<P, Left>(&shell, cx, NamedView::Left);
    named::<P, Right>(&shell, cx, NamedView::Right);
    named::<P, Top>(&shell, cx, NamedView::Top);
    named::<P, Bottom>(&shell, cx, NamedView::Bottom);
    named::<P, Isometric>(&shell, cx, ISOMETRIC);
    on_view(&shell, cx, |_: &LookAt, shell, cx| shell.look_at(cx));
}

/// Action `A` asks the view for the named `view`.
fn named<P: Clients + 'static, A: gpui::Action>(
    shell: &WeakEntity<Shell<P>>,
    cx: &mut App,
    view: NamedView,
) {
    on_view(shell, cx, move |_: &A, shell, cx| {
        shell.look(ViewAsk::Named(view), cx);
    });
}

/// Action `A` does `f` to the shell, for its view.
fn on_view<P: Clients + 'static, A: gpui::Action>(
    shell: &WeakEntity<Shell<P>>,
    cx: &mut App,
    f: impl Fn(&A, &mut Shell<P>, &mut Context<Shell<P>>) + 'static,
) {
    let shell = shell.clone();
    cx.on_action(move |action: &A, cx| {
        let _ = shell.update(cx, |shell, cx| f(action, shell, cx));
    });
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
