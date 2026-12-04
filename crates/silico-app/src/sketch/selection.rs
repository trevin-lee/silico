//! Sketch mode's selection (docs/design/m5.0-app.md, section 9, *Selection*, in sketch mode;
//! the constraint tools' C9, docs/study/constraint-tools.md): what's picked, in the order it
//! was picked, the members of the sketch and the origin and its axes alike. The constraint
//! tools read that order (C1's survivor, C4's mirror, C8's first). It's the person's own
//! input, so it's as deterministic as the clicks that made it. A click changes it by open
//! item 24's rules ([`SketchSelection::click`]).
//!
//! C9 also orders what joins together, as a box's does: in ID order (the members by ID,
//! then the origin and the axes), after what's already selected ([`SketchSelection::boxed`],
//! `super::boxing`).

use std::collections::BTreeSet;

use silico_core::command::sketch::SketchRead;
use silico_core::document::{ElementId, ElementKind, Reference, Sketch};

use super::hit::{Hit, SketchPick};
use crate::selection::How;

/// What's selected in sketch mode, in pick order, each once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SketchSelection {
    picked: Vec<SketchPick>,
}

impl SketchSelection {
    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.picked.is_empty()
    }

    /// Whether `picked` is selected.
    pub fn contains(&self, picked: &SketchPick) -> bool {
        self.picked.contains(picked)
    }

    /// Nothing selected.
    pub fn clear(&mut self) {
        self.picked.clear();
    }

    /// A click on `picked` (none: empty space), with Ctrl or not: open item 24's rules, as
    /// SolidWorks' selection. A plain click selects only what it's on; a Ctrl-click takes it
    /// away if it's selected, and else adds it at the end, so one toggled back in comes
    /// last; a click on nothing clears the selection (as Esc does, the tab's).
    pub fn click(&mut self, picked: Option<SketchPick>, ctrl: bool) {
        match (picked, ctrl) {
            (None, _) => self.picked.clear(),
            (Some(picked), false) => {
                self.picked.clear();
                self.picked.push(picked);
            }
            (Some(picked), true) => {
                let before = self.picked.len();
                self.picked.retain(|held| *held != picked);
                if self.picked.len() == before {
                    self.picked.push(picked);
                }
            }
        }
    }

    /// What a box took, `taken`, joined as `how` says (SolidWorks' Box Selection): a plain
    /// box replaces the selection with it; Shift adds what of it isn't selected; Ctrl
    /// inverts it, taking away what of it is selected and adding what isn't. What's
    /// outside the box stays either way, in its order, and what joins comes after it in ID
    /// order (C9), as `taken` holds it.
    pub fn boxed(&mut self, taken: BTreeSet<SketchPick>, how: How) {
        match how {
            How::Replace => self.picked = taken.into_iter().collect(),
            How::Add => {
                let joining: Vec<SketchPick> = taken
                    .into_iter()
                    .filter(|pick| !self.picked.contains(pick))
                    .collect();
                self.picked.extend(joining);
            }
            How::Toggle => {
                // What of the box was selected is taken away; the rest of it joins.
                let joining: Vec<SketchPick> = taken
                    .iter()
                    .filter(|pick| !self.picked.contains(pick))
                    .cloned()
                    .collect();
                self.picked.retain(|held| !taken.contains(held));
                self.picked.extend(joining);
            }
        }
    }

    /// The members selected, in pick order: the origin and the axes left out.
    pub fn members(&self) -> impl Iterator<Item = &Hit> {
        self.picked.iter().filter_map(SketchPick::member)
    }

    /// What's selected as the constraint tools take it, in pick order: each member by its
    /// ID, and the origin and the axes as themselves.
    pub fn references(&self) -> Vec<Reference> {
        self.picked.iter().map(SketchPick::reference).collect()
    }

    /// What `read` doesn't hold let go ([`SketchPick::held_by`]), the rest kept in their
    /// order: what a new read does to it. The origin and the axes, every sketch's, stay.
    pub fn retain_held(&mut self, read: &SketchRead) {
        let held: BTreeSet<&ElementId> = read.members.elements().map(|(id, _)| id).collect();
        self.picked
            .retain(|picked| picked.held_by(|id| held.contains(id)));
    }
}

/// What Construction (its button, or X) does to the curves and points selected (the
/// approved prototype's "Toggles the selected curves between profile and construction", and
/// points with them, since a hole goes at every point that isn't construction,
/// docs/ports/hole.md, decision 2): the value they all take, and each field to set to it
/// (`lines.<id>.construction`, and the circles', arcs', and points' the same), for those
/// that don't hold it already, and for the points of curves picked that follow them, in
/// [`construction_switch`]'s order: `first`, then `rest`. There's always one, since the
/// value is the one something selected doesn't hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstructionSwitch {
    pub construction: bool,
    pub first: String,
    pub rest: Vec<String>,
}

/// Construction's switch of the curves and points among `picks`, each a line, circle, arc,
/// or point of `members`, once: all made construction, unless every one is already, when
/// all are made profile, as SolidWorks' *For construction* and Fusion's Construction set a
/// mixed selection one way. Then each end or centre point of a curve picked follows its
/// curves, so a curve switched is as one drawn that way (a hole goes at every point that
/// isn't construction, docs/ports/hole.md, decision 2): made construction, a point is
/// construction once every curve that uses it is, and one shared with a profile curve is
/// left as it is; made profile, every such point is profile. A point on its own changes
/// only when it's picked. Constraints, the origin, and the axes among `picks` are left out,
/// and so is what `members` doesn't hold. The fields are the picks' that change, in pick
/// order, then their points', curve by curve in pick order and each curve's points in
/// their order (a line's `from`, `to`; a circle's `center`; an arc's `center`, `start`,
/// `end`), each once. None when no curve or point is picked: then the palette's setting is
/// what Construction turns.
pub fn construction_switch(members: &Sketch, picks: &[Reference]) -> Option<ConstructionSwitch> {
    let switchable = |id: &ElementId| -> Option<(ElementKind, bool)> {
        let line = members.lines.iter().find(|line| &line.id == id);
        let circle = members.circles.iter().find(|circle| &circle.id == id);
        let arc = members.arcs.iter().find(|arc| &arc.id == id);
        let point = members.points.iter().find(|point| &point.id == id);
        line.map(|line| (ElementKind::Line, line.construction))
            .or_else(|| circle.map(|circle| (ElementKind::Circle, circle.construction)))
            .or_else(|| arc.map(|arc| (ElementKind::Arc, arc.construction)))
            .or_else(|| point.map(|point| (ElementKind::Point, point.construction)))
    };
    let mut seen = BTreeSet::new();
    let switched: Vec<(&ElementId, ElementKind, bool)> = picks
        .iter()
        .filter_map(|pick| match pick {
            Reference::Element(id) => Some(id),
            Reference::Origin | Reference::XAxis | Reference::YAxis => None,
        })
        .filter(|id| seen.insert(*id))
        .filter_map(|id| switchable(id).map(|(kind, construction)| (id, kind, construction)))
        .collect();
    if switched.is_empty() {
        return None;
    }
    let construction = !switched.iter().all(|&(_, _, construction)| construction);
    let picked: BTreeSet<&ElementId> = switched.iter().map(|&(id, _, _)| id).collect();
    // Each curve's points, and whether it's construction once the switch is made.
    let curves: Vec<(&ElementId, Vec<&ElementId>, bool)> = members
        .lines
        .iter()
        .map(|l| (&l.id, vec![&l.from, &l.to], l.construction))
        .chain(
            members
                .circles
                .iter()
                .map(|c| (&c.id, vec![&c.center], c.construction)),
        )
        .chain(
            members
                .arcs
                .iter()
                .map(|a| (&a.id, vec![&a.center, &a.start, &a.end], a.construction)),
        )
        .map(|(id, points, held)| {
            let after = if picked.contains(id) {
                construction
            } else {
                held
            };
            (id, points, after)
        })
        .collect();
    // A point follows its curves: made construction once every curve using it is, made
    // profile once any is; only toward the value switched to, so a point shared with a
    // profile curve is left as it is.
    let follows = |point: &ElementId| {
        let mut using = curves
            .iter()
            .filter(|(_, points, _)| points.contains(&point))
            .map(|&(_, _, after)| after);
        if construction {
            using.all(|after| after)
        } else {
            using.any(|after| !after)
        }
    };
    let held = |point: &ElementId| {
        members
            .points
            .iter()
            .find(|p| &p.id == point)
            .map(|p| p.construction)
    };
    let mut listed: BTreeSet<&ElementId> = BTreeSet::new();
    let mut fields: Vec<String> = Vec::new();
    for &(id, kind, held) in &switched {
        if held != construction {
            listed.insert(id);
            fields.push(format!("{}.{id}.construction", kind.list()));
        }
    }
    for &(id, kind, _) in &switched {
        if kind == ElementKind::Point {
            continue;
        }
        let Some((_, points, _)) = curves.iter().find(|(curve, _, _)| *curve == id) else {
            continue;
        };
        for &point in points {
            if held(point).is_some_and(|held| held != construction)
                && follows(point)
                && listed.insert(point)
            {
                fields.push(format!(
                    "{}.{point}.construction",
                    ElementKind::Point.list()
                ));
            }
        }
    }
    let mut fields = fields.into_iter();
    let first = fields.next()?;
    Some(ConstructionSwitch {
        construction,
        first,
        rest: fields.collect(),
    })
}
