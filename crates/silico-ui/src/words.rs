//! Words the apps' messages and labels share.

use std::ffi::OsStr;
use std::path::Path;

use silico_core::command::Problems;
use silico_core::timeline::Health;

/// `names` as a list in words, joined by `conjunction` ("and" or "or"): "A", "A and B",
/// "A, B, and C", with the serial comma, as the core's and the kernel's lists have it.
pub fn listed<S: AsRef<str>>(names: &[S], conjunction: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_owned(),
        [one, two] => format!("{} {conjunction} {}", one.as_ref(), two.as_ref()),
        [rest @ .., last] => {
            let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
            format!("{}, {conjunction} {}", rest.join(", "), last.as_ref())
        }
    }
}

/// [`listed`], naming at most `most` of `names` and counting the rest: "A, B, and 3 others".
pub fn listed_at_most<S: AsRef<str>>(names: &[S], conjunction: &str, most: usize) -> String {
    match names.len().checked_sub(most) {
        Some(rest) if rest > 0 => {
            let mut shown: Vec<String> = names
                .iter()
                .take(most)
                .map(|name| name.as_ref().to_owned())
                .collect();
            shown.push(format!("{rest} other{}", if rest == 1 { "" } else { "s" }));
            listed(&shown, conjunction)
        }
        _ => listed(names, conjunction),
    }
}

/// `words` with its first character a capital (as Unicode capitalises it, which may be more
/// than one character), the rest as they are: `top front right` is "Top front right".
pub fn capitalised(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// A named view's words, as the ViewCube labels it and the view label names a face:
/// `top_front_right` is "Top front right", `front` "Front".
pub fn view_words(view: silico_core::views::NamedView) -> String {
    capitalised(&view.name().replace('_', " "))
}

/// The views' commands, as the menus, the navigation bar, the tooltips, and the command search
/// name them; and what Fit and Look At do, under their names in their tooltips.
pub const FIT: &str = "Fit";
pub const FIT_DOES: &str = "The whole model in view";
pub const HOME_VIEW: &str = "Home view";
pub const ISOMETRIC: &str = "Isometric";
pub const LOOK_AT: &str = "Look At";
pub const LOOK_AT_DOES: &str = "Turns the view square to the selected face or the sketch";

/// The navigation bar, and what its Look At's tooltip says under its name (app.js's
/// `renderCanvasUI`).
pub const NAVIGATION_BAR: &str = "Navigation bar";
pub const LOOK_AT_ON_THE_BAR: &str = "Square to the selected face";

/// Display settings: its button's tooltip's title (app.js's `displayMenu` button), and what a
/// screen reader finds the button and its menu by; and, under its menu's first head (interact.js's
/// `displayMenu`), the one visual style the renderer draws, the prototype's others left out until
/// it draws them.
pub const DISPLAY_SETTINGS: &str = "Display settings";
pub const VISUAL_STYLE: &str = "Visual style";
pub const SHADED_WITH_VISIBLE_EDGES: &str = "Shaded with visible edges";

/// What Look At says with no flat face to look at: nothing selected, several things, one that
/// isn't a face, or a face the core measured not planar. The prototype's words.
pub const LOOK_AT_NO_FACE: &str = "Look At: select a flat face first.";

/// What Look At says of the one face selected while the core's measures of it haven't come:
/// its `elements` read is out, or not asked yet.
pub const LOOK_AT_UNMEASURED: &str = "Look At: the face selected isn't measured yet.";

/// What Look At says of the one face selected when the core's measures of it failed: why is said
/// by the selection's own measures in the egui app, and logged by the GPUI app, which shows none
/// yet (docs/design/gpui-port.md, section 8, step 6).
pub const LOOK_AT_UNMEASURABLE: &str = "Look At: the face selected couldn't be measured.";

/// What lets go of everything selected, as the menus, the command search, and the selection's
/// measures name it.
pub const CLEAR_SELECTION: &str = "Clear selection";

/// The projections in words, as the view label, the ViewCube's menu, and Display settings say
/// them.
pub const ORTHOGRAPHIC: &str = "Orthographic";
pub const PERSPECTIVE: &str = "Perspective";

/// `projection` in words: [`ORTHOGRAPHIC`] or [`PERSPECTIVE`].
pub fn projection_words(projection: &silico_protocol::Projection) -> &'static str {
    match projection {
        silico_protocol::Projection::Orthographic { .. } => ORTHOGRAPHIC,
        silico_protocol::Projection::Perspective { .. } => PERSPECTIVE,
    }
}

/// The ViewCube, its body's name, which a drag turns the view by, and its menu's: its ▾'s
/// tooltip's title and what's under it (app.js's `cubeMenu` button), and what a screen reader
/// finds the ▾ and the menu by; and the menu's heads (interact.js's `cubeMenu`), *Camera* Display
/// settings' too.
pub const VIEW_CUBE: &str = "ViewCube";
pub const ORBIT_THE_VIEW: &str = "Orbit the view";
pub const CUBE_MENU: &str = "View cube options";
pub const CUBE_MENU_DOES: &str = "Orthographic or perspective";
pub const VIEWS: &str = "Views";
pub const CAMERA: &str = "Camera";

/// A feature's type in words, as the prototype says it (`FEATURE_KIND` in `js/app.js`) for
/// the types it lists (the primitives a file holds among them), and as the toolbar's
/// commands name the rest (Revolve, Groove, and Union, Subtract, and Intersect for the
/// booleans); the type as written for one neither names.
pub fn kind_words(kind: &str) -> &str {
    match kind {
        "sketch" => "Sketch",
        "pad" => "Pad",
        "pocket" => "Pocket",
        "fillet" => "Fillet",
        "chamfer" => "Chamfer",
        "revolve" => "Revolve",
        "groove" => "Groove",
        "box" => "Box",
        "cylinder" => "Cylinder",
        "sphere" => "Sphere",
        "cone" => "Cone",
        "torus" => "Torus",
        "fuse" => "Union",
        "cut" => "Subtract",
        "common" => "Intersect",
        other => other,
    }
}

/// A feature's health in words, as its timeline item says it once no rebuild is running
/// (`crate::timeline::Step::words`): a feature not built is "Not built".
pub fn health_words(health: Health) -> &'static str {
    match health {
        Health::Healthy => "Healthy",
        Health::Warning => "Warning",
        Health::Error => "Error",
        Health::Suppressed => "Suppressed",
        Health::Unknown => "Not built",
    }
}

/// What Save says of a document that matches its file, `name` (the prototype's `save`).
pub fn nothing_to_save_words(name: &str) -> String {
    format!("Nothing to save: {name} matches the file.")
}

/// What a save says once it has written `name`, the session at `revision` after it, if its
/// answer says (the prototype's `save`, with its check icon).
pub fn saved_words(name: &str, revision: Option<u64>) -> String {
    match revision {
        Some(revision) => format!("Saved {name} (revision {revision})"),
        None => format!("Saved {name}"),
    }
}

/// What a refusal says to the person: its first error's message and suggestion.
pub fn said(problems: &Problems) -> String {
    problems.errors().first().map_or_else(
        || "refused".to_owned(),
        |error| match error.suggestion() {
            Some(suggestion) => format!("{} ({suggestion})", error.message()),
            None => error.message().to_owned(),
        },
    )
}

/// The name the run's `number`th untitled part goes by: "Untitled", then "Untitled 2", and
/// so on.
pub fn untitled_name(number: u64) -> String {
    match number {
        1 => "Untitled".to_owned(),
        n => format!("Untitled {n}"),
    }
}

/// What a quit that stopped says: `name`, which was to close, didn't.
pub fn quit_stopped_words(name: &str) -> String {
    format!("Quit stopped: {name} wasn't closed")
}

/// What's said of a path that can't be used because it isn't UTF-8 (an Open's pick, a drop).
pub fn not_utf8_words(path: &OsStr) -> String {
    format!(
        "{} can't be used: its path isn't UTF-8",
        Path::new(path).display()
    )
}

/// What's said of a second file dialog, asked for while one is open.
pub const DIALOG_OPEN: &str = "A file dialog is already open";

/// What the window that says which workers are missing says over them, and under them.
pub const CANT_START: &str = "Silico can't start: its install is missing workers";
pub const INSTALL_AGAIN: &str = "Install Silico again, or build its workers beside it.";

/// A question asked before edits are dropped or a file replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    /// What follows from it.
    pub body: String,
    /// The button that drops the edits, or replaces the file.
    pub go: &'static str,
    /// The button that saves first, if it has one.
    pub save: Option<&'static str>,
}

/// Close's, of the document `name`, which has unsaved edits.
pub fn close_question(name: &str) -> Question {
    Question {
        title: format!("Save changes to {name} before closing?"),
        body: "It has unsaved edits. Closing without saving drops them.".to_owned(),
        go: "Don't save",
        save: Some("Save"),
    }
}

/// Quit's, of the documents `names`, which have unsaved edits.
pub fn quit_question(names: &[&str]) -> Question {
    Question {
        title: "Save changes before quitting?".to_owned(),
        body: format!(
            "Unsaved: {}. Quitting without saving drops their edits.",
            names.join(", ")
        ),
        go: "Don't save",
        save: Some("Save all"),
    }
}

/// Revert to saved's, of the document `name`, its button in Reload's words.
pub fn revert_question(name: &str) -> Question {
    Question {
        title: format!("Revert {name} to saved?"),
        body: "It has unsaved edits. Reverting to the saved file drops them.".to_owned(),
        go: "Revert, discard my edits",
        save: None,
    }
}

/// Save As's, of the file it found at `path`.
pub fn replace_question(path: &str) -> Question {
    Question {
        title: "Replace the file?".to_owned(),
        body: format!("{path} already exists. Replace it?"),
        go: "Replace",
        save: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_core::views::NamedView;

    #[test]
    fn a_named_views_words_are_its_name_in_words_its_first_a_capital() {
        assert_eq!(view_words(NamedView::TopFrontRight), "Top front right");
        assert_eq!(view_words(NamedView::Front), "Front");
    }

    #[test]
    fn a_list_in_words_has_its_conjunction_and_the_serial_comma() {
        let none: [&str; 0] = [];
        assert_eq!(listed(&none, "and"), "");
        assert_eq!(listed(&["A"], "and"), "A");
        assert_eq!(listed(&["A", "B"], "and"), "A and B");
        assert_eq!(listed(&["A", "B", "C"], "and"), "A, B, and C");
        assert_eq!(listed(&["A", "B", "C", "D"], "or"), "A, B, C, or D");
        assert_eq!(listed(&["A", "B"], "or"), "A or B");
    }

    #[test]
    fn a_list_past_its_most_names_that_many_and_counts_the_rest() {
        let seven = ["A", "B", "C", "D", "E", "F", "G"];
        assert_eq!(
            listed_at_most(&seven, "or", 5),
            "A, B, C, D, E, or 2 others"
        );
        assert_eq!(
            listed_at_most(&seven[..6], "and", 5),
            "A, B, C, D, E, and 1 other"
        );
        assert_eq!(listed_at_most(&seven[..5], "and", 5), "A, B, C, D, and E");
        assert_eq!(listed_at_most(&seven[..2], "and", 1), "A and 1 other");
    }

    #[test]
    fn a_features_type_is_said_as_the_prototype_says_it() {
        // `FEATURE_KIND` in js/app.js (the primitives among them); the toolbar's names for
        // the rest.
        for (kind, words) in [
            ("sketch", "Sketch"),
            ("pad", "Pad"),
            ("pocket", "Pocket"),
            ("fillet", "Fillet"),
            ("chamfer", "Chamfer"),
            ("revolve", "Revolve"),
            ("groove", "Groove"),
            ("box", "Box"),
            ("cylinder", "Cylinder"),
            ("sphere", "Sphere"),
            ("cone", "Cone"),
            ("torus", "Torus"),
            ("fuse", "Union"),
            ("cut", "Subtract"),
            ("common", "Intersect"),
            ("helix", "helix"),
        ] {
            assert_eq!(kind_words(kind), words, "{kind}");
        }
    }

    #[test]
    fn a_health_is_said_as_the_timelines_items_say_it() {
        for (health, words) in [
            (Health::Healthy, "Healthy"),
            (Health::Warning, "Warning"),
            (Health::Error, "Error"),
            (Health::Suppressed, "Suppressed"),
            (Health::Unknown, "Not built"),
        ] {
            assert_eq!(health_words(health), words, "{health:?}");
        }
    }

    #[test]
    fn a_save_says_what_it_wrote_or_that_nothing_needed_writing() {
        // The prototype's `save`: "Saved bracket.silico (revision 7)".
        assert_eq!(
            saved_words("bracket.silico", Some(7)),
            "Saved bracket.silico (revision 7)"
        );
        assert_eq!(saved_words("bracket.silico", None), "Saved bracket.silico");
        assert_eq!(
            nothing_to_save_words("bracket.silico"),
            "Nothing to save: bracket.silico matches the file."
        );
    }

    #[test]
    fn a_refusal_is_said_with_its_suggestion() {
        use silico_core::{Error, ErrorCode};
        let bare = Error::new(ErrorCode::WorkerCrashed, "the worker crashed");
        assert_eq!(said(&Problems::from(bare.clone())), "the worker crashed");
        assert_eq!(
            said(&Problems::from(bare.with_suggestion("try again"))),
            "the worker crashed (try again)"
        );
    }

    #[test]
    fn an_untitled_part_is_numbered_from_the_second() {
        assert_eq!(untitled_name(1), "Untitled");
        assert_eq!(untitled_name(2), "Untitled 2");
        assert_eq!(untitled_name(10), "Untitled 10");
    }

    #[test]
    fn each_question_says_what_it_would_drop() {
        // The prototype's modals.
        let words = |q: Question| (q.title, q.body, q.go, q.save);
        assert_eq!(
            words(close_question("a.silico")),
            (
                "Save changes to a.silico before closing?".to_owned(),
                "It has unsaved edits. Closing without saving drops them.".to_owned(),
                "Don't save",
                Some("Save")
            )
        );
        assert_eq!(
            words(quit_question(&["a.silico", "Untitled"])),
            (
                "Save changes before quitting?".to_owned(),
                "Unsaved: a.silico, Untitled. Quitting without saving drops their edits."
                    .to_owned(),
                "Don't save",
                Some("Save all")
            )
        );
        assert_eq!(
            words(revert_question("a.silico")),
            (
                "Revert a.silico to saved?".to_owned(),
                "It has unsaved edits. Reverting to the saved file drops them.".to_owned(),
                "Revert, discard my edits",
                None
            )
        );
        assert_eq!(
            words(replace_question("/work/a.silico")),
            (
                "Replace the file?".to_owned(),
                "/work/a.silico already exists. Replace it?".to_owned(),
                "Replace",
                None
            )
        );
        assert_eq!(
            quit_stopped_words("a.silico"),
            "Quit stopped: a.silico wasn't closed"
        );
        assert_eq!(
            not_utf8_words(OsStr::new("/work/a.silico")),
            "/work/a.silico can't be used: its path isn't UTF-8"
        );
    }
}
