//! Words the apps' messages and labels share.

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
}
