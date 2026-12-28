//! The File menu's commands, the View menu's (Fit, Home, the named views, and Look At), and Quit,
//! each an action the menu bar and the keys run through the same code: on the shell itself,
//! wherever the keyboard is, since the window has one. And Escape's, back to selecting from the
//! navigation bar's tool, by its key alone.

use gpui::{
    Action, App, Context, Entity, KeyBinding, Keymap, Menu, MenuItem, Modifiers, WeakEntity,
    Window, actions,
};
use silico_core::kernel::Clients;
use silico_core::views::NamedView;
use silico_ui::navigate::ISOMETRIC;
use silico_ui::navigation_bar::Gesture;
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
        LookAt,
        /// Lets go of the navigation bar's tool: a primary drag selects again.
        Select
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

/// The app's keys, the egui app's: Cmd on macOS, Ctrl elsewhere.
pub(crate) fn keys() -> [KeyBinding; 17] {
    [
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
        // Before a menu's or a dialog's own Escape, since it's for any context: given on where
        // there's no menu to close and no tool to let go (`install`).
        KeyBinding::new("escape", Select, None),
    ]
}

/// The action that asks for the named `view`, for one that has an action.
pub(crate) fn action_of(view: NamedView) -> Option<Box<dyn Action>> {
    Some(match view {
        NamedView::Front => Front.boxed_clone(),
        NamedView::Back => Back.boxed_clone(),
        NamedView::Left => Left.boxed_clone(),
        NamedView::Right => Right.boxed_clone(),
        NamedView::Top => Top.boxed_clone(),
        NamedView::Bottom => Bottom.boxed_clone(),
        ISOMETRIC => Isometric.boxed_clone(),
        _ => return None,
    })
}

/// The key bound to `action` in `keymap`, as a menu shows it, its caps as one text: `Ctrl+Shift+S`,
/// and on macOS `⌘⇧S`; none for one bound to none.
pub(crate) fn key_of(action: &dyn Action, keymap: &Keymap) -> Option<String> {
    let between = if cfg!(target_os = "macos") { "" } else { "+" };
    Some(caps_of(action, keymap)?.join(between))
}

/// The caps of the key bound to `action` in `keymap`, as a tooltip shows it; none for one bound to
/// none.
pub(crate) fn caps_of(action: &dyn Action, keymap: &Keymap) -> Option<Vec<String>> {
    let binding = keymap.bindings_for_action(action).next_back()?;
    let [key] = binding.keystrokes() else {
        return None;
    };
    let key = key.inner();
    Some(caps(key.modifiers, words::capitalised(&key.key)))
}

/// `gesture`'s caps, as a tooltip shows them: as a key's are.
pub(crate) fn gesture_caps(gesture: Gesture) -> Vec<String> {
    let held = Modifiers {
        shift: gesture.shift,
        ..Modifiers::default()
    };
    caps(held, gesture.pointer.to_owned())
}

/// The caps of `last`, a key or a gesture, with `held` held, as the egui app names them: one for
/// each key held, then its own.
fn caps(held: Modifiers, last: String) -> Vec<String> {
    let mac = cfg!(target_os = "macos");
    [
        (held.control, "Ctrl", "⌃"),
        (held.platform, "Super", "⌘"),
        (held.alt, "Alt", "⌥"),
        (held.shift, "Shift", "⇧"),
    ]
    .into_iter()
    .filter(|(held, ..)| *held)
    .map(|(_, elsewhere, on_mac)| if mac { on_mac } else { elsewhere }.to_owned())
    .chain([last])
    .collect()
}

/// The keys, the menu bar, and what each action does to `shell`. And `window`, asked to close,
/// asks the shell first; and when what has the keyboard goes from it (a part of the ViewCube
/// turned out of sight, say), the nearest thing round it that's still there takes the keyboard,
/// so Tab goes on from there: with nothing focused, GPUI gives a key to no view.
pub fn install<P: Clients + 'static>(shell: &Entity<Shell<P>>, window: &mut Window, cx: &mut App) {
    cx.bind_keys(keys());
    shell.update(cx, |_, cx| {
        cx.on_focus_lost(window, |_, window, cx| {
            let nearest = window.focus_lost_restore_target(cx);
            // Once this frame is drawn: before that, a change asks for no other frame, and the
            // accessibility tree has gone out without it. A menu or a dialog that closed has
            // given the keyboard back by then, so only where that's gone too.
            window.defer(cx, move |window, cx| {
                let there = window
                    .focused(cx)
                    .is_some_and(|focused| focused.is_rendered(window));
                if let Some(nearest) = nearest.filter(|_| !there) {
                    window.focus(&nearest, cx);
                }
            });
        })
        .detach();
    });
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
    cx.on_action(move |_: &Select, cx| {
        let taken = shell.update(cx, |shell, cx| shell.escape(cx));
        if !taken.unwrap_or(false) {
            cx.propagate();
        }
    });
}

/// Action `A` asks the view for the named `view`.
fn named<P: Clients + 'static, A: Action>(
    shell: &WeakEntity<Shell<P>>,
    cx: &mut App,
    view: NamedView,
) {
    on_view(shell, cx, move |_: &A, shell, cx| {
        shell.look(ViewAsk::Named(view), cx);
    });
}

/// Action `A` does `f` to the shell, for its view.
fn on_view<P: Clients + 'static, A: Action>(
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
fn on<P: Clients + 'static, A: Action>(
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
    use silico_ui::navigation_bar::{ORBIT, PAN, ZOOM};

    use super::*;

    #[test]
    fn a_key_is_shown_as_it_is_bound_in_the_platforms_way() {
        let keymap = Keymap::new(keys().into());
        let key = |action: &dyn Action| key_of(action, &keymap);
        let (held, save_as) = if cfg!(target_os = "macos") {
            ("⌘", "⌘⇧S")
        } else {
            ("Ctrl+", "Ctrl+Shift+S")
        };
        assert_eq!(key(&Fit).as_deref(), Some("F6"));
        assert_eq!(key(&HomeView).as_deref(), Some("Home"));
        assert_eq!(key(&SaveAs).as_deref(), Some(save_as));
        assert_eq!(key(&Revert), None);
        // The named views', the egui app's.
        for (view, digit) in [
            (NamedView::Front, 1),
            (NamedView::Back, 2),
            (NamedView::Left, 3),
            (NamedView::Right, 4),
            (NamedView::Top, 5),
            (NamedView::Bottom, 6),
            (NamedView::TopFrontRight, 7),
        ] {
            let action = action_of(view).unwrap();
            assert_eq!(key(&*action), Some(format!("{held}{digit}")), "{view:?}");
        }
        assert!(action_of(NamedView::TopFront).is_none());
        // A tooltip's caps, one for each key, and a gesture's.
        let shift = if cfg!(target_os = "macos") {
            "⇧"
        } else {
            "Shift"
        };
        let on_cap = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        assert_eq!(caps_of(&SaveAs, &keymap).unwrap(), [on_cap, shift, "S"]);
        assert_eq!(caps_of(&Revert, &keymap), None);
        assert_eq!(gesture_caps(ORBIT.gesture), [shift, "Middle-drag"]);
        assert_eq!(gesture_caps(PAN.gesture), ["Middle-drag"]);
        assert_eq!(gesture_caps(ZOOM.gesture), ["Wheel"]);
        // The last bound to it is the one shown.
        let mut again = Keymap::new(keys().into());
        again.add_bindings([KeyBinding::new("alt-f7", Fit, None)]);
        let shown = if cfg!(target_os = "macos") {
            "⌥F7"
        } else {
            "Alt+F7"
        };
        assert_eq!(key_of(&Fit, &again).as_deref(), Some(shown));
    }
}
