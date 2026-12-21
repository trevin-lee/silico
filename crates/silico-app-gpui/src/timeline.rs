//! The timeline pane (docs/design/gpui-port.md, section 6): the session's features in
//! timeline order, as `timeline` reads them, each with its health, along the bar at the
//! window's foot as Fusion's timeline runs. The spike's one real pane: it reads, lists, and
//! marks; its edits (insert, move, remove) and its hover linking come with the port.
//!
//! Each feature is an item of a list in the accessibility tree, labelled with its name, its
//! type, and its health, as the egui app's items are, so a test (or a screen reader) finds
//! it by its words.

use gpui::{
    AnyElement, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px, rgb,
};
use silico_core::command::{Running, TimelineAnswer};
use silico_core::document::FeatureId;
use silico_core::timeline::{Entry, Health};

use crate::theme;

/// What the pane holds: the newest listing, and a read running.
#[derive(Default)]
pub struct Timeline {
    reading: Option<Running<TimelineAnswer>>,
    entries: Vec<Entry>,
    /// Why there's no listing, if the read said why.
    problem: Option<String>,
}

impl Timeline {
    /// A read of the timeline running, its answer taken at a later paint.
    pub fn reading(&mut self, running: Running<TimelineAnswer>) {
        self.reading = Some(running);
    }

    /// Whether a read is running.
    pub fn busy(&self) -> bool {
        self.reading.is_some()
    }

    /// The read's answer taken, if it's come: whether it has (the pane changed).
    pub fn poll(&mut self) -> bool {
        let Some(running) = self.reading.take() else {
            return false;
        };
        match running.try_take() {
            Ok(response) => {
                match response.result {
                    Ok(answer) => {
                        self.problem = answer
                            .features
                            .is_none()
                            .then(|| "The document doesn't read as a document.".to_owned());
                        self.entries = answer.features.unwrap_or_default();
                    }
                    Err(problems) => {
                        self.problem = Some(problems.errors().first().map_or_else(
                            || "The timeline can't be read.".to_owned(),
                            |e| e.message().to_owned(),
                        ));
                    }
                }
                true
            }
            Err(running) => {
                self.reading = Some(running);
                false
            }
        }
    }

    /// The features listed, in timeline order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The sketches listed, unsuppressed: the ones the viewport shows.
    pub fn sketches(&self) -> Vec<FeatureId> {
        self.entries
            .iter()
            .filter(|e| e.kind == "sketch" && !e.suppressed)
            .map(|e| e.id.clone())
            .collect()
    }

    /// The bar, drawn.
    pub fn element(&self) -> AnyElement {
        let mut list = div()
            .id("timeline")
            .role(Role::List)
            .aria_label("Timeline")
            .debug_selector(|| "timeline".to_owned())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.0))
            .px(px(8.0))
            .h(px(36.0))
            .w_full()
            .bg(rgb(theme::BOTTOM_BAR_BG))
            .border_t_1()
            .border_color(rgb(theme::PANEL_BORDER));
        if let Some(problem) = &self.problem {
            list = list.child(
                div()
                    .text_color(rgb(theme::ERROR_TEXT))
                    .child(SharedString::from(problem.clone())),
            );
        }
        for (k, entry) in self.entries.iter().enumerate() {
            list = list.child(item(k, entry));
        }
        list.into_any_element()
    }
}

/// One feature's item.
fn item(k: usize, entry: &Entry) -> impl IntoElement {
    let label = label(entry);
    let id = entry.id.as_str().to_owned();
    let colour = match entry.health {
        Health::Error => theme::ERROR_TEXT,
        Health::Warning => theme::WARNING,
        Health::Suppressed | Health::Unknown => theme::TEXT_DISABLED,
        Health::Healthy => theme::TEXT_ROW,
    };
    let mut chip = div()
        .id(("timeline-item", k))
        .role(Role::ListItem)
        .aria_label(SharedString::from(label))
        .debug_selector(move || format!("timeline-{id}"))
        .px(px(6.0))
        .py(px(2.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(rgb(theme::PANEL_BORDER))
        .text_size(px(12.0))
        .text_color(rgb(colour))
        .child(SharedString::from(entry.name.clone()));
    if matches!(entry.health, Health::Error | Health::Warning) {
        chip = chip.border_b_2().border_color(rgb(colour));
    }
    if entry.suppressed {
        chip = chip.line_through();
    }
    chip
}

/// An item's words for the accessibility tree: its name, its type, and its health, as the
/// egui app's items say them.
pub fn label(entry: &Entry) -> String {
    format!(
        "{}, {}, {}",
        entry.name,
        kind_words(entry.kind),
        health_words(entry.health)
    )
}

/// A feature's type in words: the egui app's `timeline::kind_words`.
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

/// A health in words: the egui app's `Step::words` for a settled feature.
pub fn health_words(health: Health) -> &'static str {
    match health {
        Health::Healthy => "Healthy",
        Health::Warning => "Warning",
        Health::Error => "Error",
        Health::Suppressed => "Suppressed",
        Health::Unknown => "Not built",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use crate::testing::opened;
    use silico_core::command::ModelChoice;

    fn entry(name: &str, kind: &'static str, health: Health) -> Entry {
        entry_of("p0000001", name, kind, health)
    }

    fn entry_of(id: &str, name: &str, kind: &'static str, health: Health) -> Entry {
        Entry {
            id: FeatureId::new(id).unwrap(),
            kind,
            name: name.to_owned(),
            suppressed: health == Health::Suppressed,
            inputs: Vec::new(),
            health,
            problems: 0,
            warnings: 0,
        }
    }

    #[test]
    fn an_item_says_its_name_type_and_health() {
        assert_eq!(
            label(&entry("Plate", "pad", Health::Healthy)),
            "Plate, Pad, Healthy"
        );
        assert_eq!(
            label(&entry("Edge", "fillet", Health::Error)),
            "Edge, Fillet, Error"
        );
        assert_eq!(
            label(&entry("Bore", "hole", Health::Unknown)),
            "Bore, hole, Not built"
        );
    }

    #[test]
    fn the_viewport_shows_the_sketches_listed_and_not_suppressed() {
        let timeline = Timeline {
            entries: vec![
                entry_of("s0000001", "Outline", "sketch", Health::Healthy),
                entry_of("p0000001", "Plate", "pad", Health::Healthy),
                entry_of("s0000002", "Holes", "sketch", Health::Suppressed),
                entry_of("s0000003", "Boss", "sketch", Health::Error),
            ],
            ..Timeline::default()
        };
        let ids: Vec<String> = timeline
            .sketches()
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect();
        assert_eq!(ids, ["s0000001", "s0000003"]);
    }

    #[test]
    fn a_read_running_is_busy_till_its_listing_is_taken() {
        let refusing = Arc::new(AtomicBool::new(false));
        let (_dir, sessions, session) = opened(&refusing);
        let mut timeline = Timeline::default();
        assert!(!timeline.busy());
        timeline.reading(sessions.timeline(&session, ModelChoice::Current));
        assert!(timeline.busy());
        let deadline = Instant::now() + Duration::from_secs(10);
        while !timeline.poll() {
            assert!(timeline.busy());
            assert!(Instant::now() < deadline, "the timeline was never read");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!timeline.busy());
        assert_eq!(timeline.entries().len(), 1);
        assert_eq!(timeline.entries()[0].name, "Block");
    }
}
