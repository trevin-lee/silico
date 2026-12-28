//! What a body is made of, through every typed edit that can change it ([`Edit`])
//! (docs/design/quantities-and-materials.md, section 3.3): on random documents with materials
//! (`chain`'s, a material given to some of the features a body starts at and to the part), each
//! edit of a timeline, a feature, a material, the part, a sketch, and a parameter, in a session
//! on the fake kernel. Whatever an edit does to a `material`, its answer says:
//!
//! - **The text.** Every `material` the document held is still on its feature, unless the
//!   request named it (and the answer's `before` is it), the answer's `material_moved` carries
//!   it, or the answer holds the thing removed.
//! - **The bodies.** Every body whose last feature the document held keeps the material in
//!   force for it, unless the answer's `materials` lists it, from what it was to what it is, or
//!   the request named a `material` or a material's key.
//!
//! What's in force is worked out here from the two documents, by walking each `base` in the
//! text, apart from the core's own; a body is what the outline's `bodies` line lists.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use silico_core::cache::Cache;
use silico_core::command::{
    self, BodyMaterial, NewMembers, RemovedItem, Response, Revision, Running, SessionId, Sessions,
};
use silico_core::document::json::{self, Node, Plain};
use silico_core::document::{
    self, Document, Feature, FeatureId, ItemId, Material, Operation, Reference, read, validate,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;

use crate::chain::hostile::{config, generated};

const STEEL: &str = "s355j216";
const ALUMINIUM: &str = "a6082t05";
/// A material nothing names.
const SPARE: &str = "t6a4v005";

/// The three materials and a parameter, as a document holds them.
fn head() -> Document {
    read(
        br#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "parameters": [{"name": "w", "kind": "length", "value": 4}], "materials": [{"id": "a6082t05", "name": "EN AW-6082-T6", "density": 2700}, {"id": "s355j216", "name": "S355J2", "density": 7850}, {"id": "t6a4v005", "name": "Ti-6Al-4V", "density": 4430}], "features": []}"#,
    )
    .unwrap()
}

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

/// The reader's tree of `text`.
fn value(text: &str) -> Node {
    json::read(text.as_bytes()).unwrap()
}

fn input<'a>(feature: &'a Feature, field: &str) -> Option<&'a FeatureId> {
    let inputs = feature.operation.inputs();
    inputs
        .into_iter()
        .find(|(f, _)| *f == field)
        .map(|(_, i)| i)
}

fn feature<'a>(document: &'a Document, id: &str) -> Option<&'a Feature> {
    document.features.iter().find(|f| f.id.as_str() == id)
}

fn material_of(feature: &Feature) -> Option<String> {
    feature.material.as_ref().map(ToString::to_string)
}

fn parts(document: &Document) -> Option<String> {
    document.material.as_ref().map(ToString::to_string)
}

/// The material in force for the solid `of` makes: the one held where its body starts, down
/// each `base` as the text has it, or else the part's.
fn in_force(document: &Document, of: &Feature) -> Option<String> {
    let mut at = of;
    while let Some(base) = input(at, "base") {
        at = feature(document, base.as_str()).unwrap();
    }
    material_of(at).or_else(|| parts(document))
}

/// The bodies the outline lists.
fn bodies(document: &Document) -> Vec<String> {
    let outline = command::outline(document);
    let line = outline.lines().last().unwrap();
    let listed = line.strip_prefix("bodies ").unwrap();
    if listed == "none" {
        return Vec::new();
    }
    listed.split(", ").map(str::to_owned).collect()
}

/// `document` with [`head`]'s materials, its part's and its bodies' given by `picks` in turn:
/// none, the steel, or the aluminium.
fn made_of(mut document: Document, picks: &[u8]) -> Document {
    let head = head();
    let mut picks = picks.iter().cycle();
    let mut pick = || match picks.next().map(|p| p % 3) {
        Some(1) => Some(head.materials[1].id.clone()),
        Some(2) => Some(head.materials[0].id.clone()),
        _ => None,
    };
    document.material = pick();
    for feature in &mut document.features {
        if feature.operation.makes_solid() && input(feature, "base").is_none() {
            feature.material = pick();
        }
    }
    document.materials = head.materials.clone();
    document.parameters = head.parameters.clone();
    validate(&document).unwrap();
    document
}

/// A typed edit: every command that can change a `base`, a `tool`, or a `material`, or what a
/// parameter is, but `replace_text`, `undo`, `redo`, and `rollback`, which each put a whole state
/// in place; and of those that change a sketch alone, the two that take and give any member
/// (`sketch_add` and `sketch_remove`). Not made here: the sketch edits that reshape a curve
/// (`sketch_split`, `sketch_trim`, `sketch_unjoin`, `sketch_merge`, `sketch_extend`, and
/// `sketch_join`) and `drag_end`, which write members of one sketch as those two do, and
/// `format`, which writes solves and fingerprints.
#[derive(Debug, Clone)]
enum Edit {
    /// `add_feature` of this text, before this feature.
    Add(String, Option<String>),
    /// `set_field` of this feature's or material's, or the part's, field.
    Set(Option<String>, &'static str, String),
    Remove(String),
    Move(String, Option<String>),
    Suppress(String, bool),
    SketchAdd(String),
    SketchRemove(String, String),
    AddParameter,
    SetParameter,
    RenameParameter,
    RemoveParameter,
}

impl Edit {
    /// The command that makes it, as [`KINDS`] has it.
    fn kind(&self) -> &'static str {
        match self {
            Edit::Add(..) => "add_feature",
            Edit::Set(..) => "set_field",
            Edit::Remove(_) => "remove_feature",
            Edit::Move(..) => "move_feature",
            Edit::Suppress(..) => "suppress_feature",
            Edit::SketchAdd(_) => "sketch_add",
            Edit::SketchRemove(..) => "sketch_remove",
            Edit::AddParameter => "add_parameter",
            Edit::SetParameter => "set_parameter",
            Edit::RenameParameter => "rename_parameter",
            Edit::RemoveParameter => "remove_parameter",
        }
    }
}

/// Every [`Edit::kind`].
const KINDS: [&str; 11] = [
    "add_feature",
    "set_field",
    "remove_feature",
    "move_feature",
    "suppress_feature",
    "sketch_add",
    "sketch_remove",
    "add_parameter",
    "set_parameter",
    "rename_parameter",
    "remove_parameter",
];

/// What an edit's answer said of materials: each key it has, and none for one it hasn't.
#[derive(Debug, Default)]
struct Said {
    changed: bool,
    /// `set_field`'s.
    before: Option<Plain>,
    materials: Option<Vec<BodyMaterial>>,
    /// The material, and the features it moved from and to.
    moved: Option<(String, String, String)>,
    gone: Option<RemovedItem>,
}

/// Every edit of `document` tried: enough of each command's to reach every feature, every
/// place, and every pair a `base` or a `tool` can make.
fn edits(document: &Document) -> Vec<Edit> {
    let mut edits = vec![
        Edit::AddParameter,
        Edit::SetParameter,
        Edit::RenameParameter,
        Edit::RemoveParameter,
    ];
    let ids: Vec<String> = document.features.iter().map(|f| f.id.to_string()).collect();
    let solids: Vec<&Feature> = document
        .features
        .iter()
        .filter(|f| f.operation.makes_solid())
        .collect();
    let quoted = |id: &str| format!(r#""{id}""#);
    let materials = || {
        [STEEL, ALUMINIUM]
            .map(|m| format!(r#""{m}""#))
            .into_iter()
            .chain(["null".to_owned()])
    };
    for to in materials() {
        edits.push(Edit::Set(None, "material", to));
    }
    for material in [STEEL, ALUMINIUM, SPARE] {
        edits.push(Edit::Remove(material.to_owned()));
        edits.push(Edit::Set(
            Some(material.to_owned()),
            "density",
            "1000".to_owned(),
        ));
        edits.push(Edit::Set(
            Some(material.to_owned()),
            "note",
            r#""N""#.to_owned(),
        ));
    }
    let ball = |held: &str| {
        format!(
            r#"{{"id": "zzzzzzz1", "type": "sphere", "name": "Ball", "position": [0, 0, 0], "radius": 1{held}}}"#
        )
    };
    for held in ["", r#", "material": "s355j216""#] {
        edits.push(Edit::Add(ball(held), None));
        edits.push(Edit::Add(ball(held), ids.first().cloned()));
    }
    for solid in &solids {
        let of = solid.id.as_str();
        // A pocket on it, at the end and before whatever consumes it; and it as the tool of a
        // fuse with, and of a cut of, each other solid, there: the inserts that start a body
        // elsewhere.
        let consumer = document
            .features
            .iter()
            .find(|f| f.operation.inputs().iter().any(|(_, i)| **i == solid.id))
            .map(|f| f.id.to_string());
        edits.push(Edit::Add(
            format!(
                r#"{{"id": "zzzzzzz2", "type": "pocket", "name": "New", "base": "{of}", "sketch": "s0000001", "extent": {{"type": "through_all", "reversed": true}}}}"#
            ),
            consumer.clone(),
        ));
        for other in solids.iter().filter(|other| other.id != solid.id) {
            for boolean in ["fuse", "cut"] {
                edits.push(Edit::Add(
                    format!(
                        r#"{{"id": "zzzzzzz3", "type": "{boolean}", "name": "Both", "base": "{}", "tool": "{of}"}}"#,
                        other.id
                    ),
                    consumer.clone(),
                ));
            }
            for field in ["base", "tool"] {
                if field == "base" || input(solid, "tool").is_some() {
                    edits.push(Edit::Set(
                        Some(of.to_owned()),
                        field,
                        quoted(other.id.as_str()),
                    ));
                }
            }
        }
        edits.push(Edit::Set(Some(of.to_owned()), "base", "null".to_owned()));
        for to in materials() {
            edits.push(Edit::Set(Some(of.to_owned()), "material", to));
        }
        edits.push(Edit::Suppress(of.to_owned(), !solid.suppressed));
        edits.push(Edit::Set(
            Some(of.to_owned()),
            "suppressed",
            (!solid.suppressed).to_string(),
        ));
    }
    for this in &ids {
        edits.push(Edit::Remove(this.clone()));
        edits.push(Edit::Set(
            Some(this.clone()),
            "name",
            r#""Other""#.to_owned(),
        ));
        for before in ids.iter().map(Some).chain([None]) {
            edits.push(Edit::Move(this.clone(), before.cloned()));
        }
    }
    for sketch in &document.features {
        if let Operation::Sketch(drawn) = &sketch.operation {
            edits.push(Edit::SketchAdd(sketch.id.to_string()));
            if let Some(constraint) = drawn.constraints.first() {
                edits.push(Edit::SketchRemove(
                    sketch.id.to_string(),
                    constraint.id.to_string(),
                ));
            }
        }
    }
    edits
}

struct Fixture {
    _dir: tempfile::TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    session: SessionId,
}

fn answer<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("the command hung"))
}

impl Fixture {
    /// A session of an empty document, inside a transaction.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret");
        let sketches = FakeSketches::new();
        let sessions = Sessions::with_stand_ins(
            Arc::new(FakeKernel::new(1).unwrap()),
            move |cache| Cache::with_secret(cache, &secret),
            move || Ok(Box::new(sketches.clone()) as Box<dyn SketchSolver>),
        );
        let path = dir.path().join("a.silico");
        std::fs::write(&path, document::write(&head()).unwrap()).unwrap();
        let session = answer(sessions.open(&path, false)).session.unwrap().id;
        answer(sessions.begin(&session)).result.unwrap();
        Fixture {
            _dir: dir,
            sessions,
            session,
        }
    }

    fn revision(&self) -> Revision {
        self.sessions
            .status(&self.session)
            .session
            .unwrap()
            .revision
    }

    fn document(&self) -> Document {
        let text = answer(self.sessions.text(&self.session, None))
            .result
            .unwrap()
            .text;
        read(text.as_bytes()).unwrap()
    }

    fn undo(&self) {
        answer(self.sessions.undo(&self.session, self.revision(), None))
            .result
            .unwrap();
    }

    /// `edit` made; none where it's refused.
    fn made(&self, edit: &Edit) -> Option<Said> {
        let (s, at) = (&self.session, self.revision());
        let sessions = &self.sessions;
        let bare = |changed: bool| Said {
            changed,
            ..Said::default()
        };
        Some(match edit.clone() {
            Edit::Add(feature, before) => {
                let before = before.as_deref().map(id);
                let added = answer(sessions.add_feature(s, at, before, value(&feature)));
                let added = added.result.ok()?;
                Said {
                    materials: Some(added.materials),
                    ..bare(added.changed)
                }
            }
            Edit::Set(item, field, to) => {
                let item = item.as_deref().map(|item| ItemId::from(id(item)));
                let set = sessions.set_field(s, at, item, field.to_owned(), value(&to));
                let set = answer(set).result.ok()?;
                Said {
                    before: Some(set.before),
                    materials: Some(set.materials),
                    ..bare(set.changed)
                }
            }
            Edit::Remove(item) => {
                let removed = answer(sessions.remove_feature(s, at, id(&item)))
                    .result
                    .ok()?;
                Said {
                    moved: removed
                        .material_moved
                        .map(|m| (m.material.to_string(), m.from.to_string(), m.to.to_string())),
                    gone: Some(removed.item),
                    ..bare(removed.changed)
                }
            }
            Edit::Move(this, before) => {
                let before = before.as_deref().map(id);
                let moved = answer(sessions.move_feature(s, at, id(&this), before))
                    .result
                    .ok()?;
                Said {
                    moved: moved
                        .material_moved
                        .map(|m| (m.material.to_string(), m.from.to_string(), m.to.to_string())),
                    ..bare(moved.changed)
                }
            }
            Edit::Suppress(this, to) => bare(
                answer(sessions.suppress_feature(s, at, id(&this), to))
                    .result
                    .ok()?
                    .changed,
            ),
            Edit::SketchAdd(sketch) => {
                let members = NewMembers {
                    points: value(
                        r#"[{"id": "pz000001", "x": 90, "y": 90, "construction": true}]"#,
                    ),
                    lines: value("[]"),
                    circles: value("[]"),
                    arcs: value("[]"),
                    constraints: value("[]"),
                };
                bare(
                    answer(sessions.sketch_add(s, at, id(&sketch), members))
                        .result
                        .ok()?
                        .changed,
                )
            }
            Edit::SketchRemove(sketch, member) => {
                let members = vec![Reference::new(&member).unwrap()];
                let removed = answer(sessions.sketch_remove(s, at, id(&sketch), members));
                bare(removed.result.ok()?.changed)
            }
            Edit::AddParameter => {
                let new = value(r#"{"name": "h", "kind": "length", "value": 9}"#);
                bare(
                    answer(sessions.add_parameter(s, at, new, None))
                        .result
                        .ok()?
                        .changed,
                )
            }
            Edit::SetParameter => {
                let (name, field) = ("w".to_owned(), "value".to_owned());
                let set = answer(sessions.set_parameter(s, at, name, field, value("5")));
                bare(set.result.ok()?.changed)
            }
            Edit::RenameParameter => {
                let renamed = sessions.rename_parameter(s, at, "w".to_owned(), "v".to_owned());
                bare(answer(renamed).result.ok()?.changed)
            }
            Edit::RemoveParameter => bare(
                answer(sessions.remove_parameter(s, at, "w".to_owned()))
                    .result
                    .ok()?
                    .changed,
            ),
        })
    }
}

/// How many edits were seen to do each thing, so that none of what's held is held of nothing.
type Seen = RefCell<BTreeMap<&'static str, u32>>;

fn saw(seen: &Seen, what: &'static str) {
    *seen.borrow_mut().entry(what).or_default() += 1;
}

/// The two properties, of `edit`, which took `was` to `is` and answered `said`.
fn nothing_is_lost_unsaid(was: &Document, is: &Document, edit: &Edit, said: &Said, seen: &Seen) {
    let plain = |material: &Option<String>| {
        material
            .as_ref()
            .map_or(Plain::Null, |m| Plain::String(m.clone()))
    };
    // Whether the request named this holder's `material`, `None` the part, and its `before` is
    // what the holder held.
    let named = |holder: Option<&str>, held: &Option<String>| {
        matches!(edit, Edit::Set(item, "material", _) if item.as_deref() == holder)
            && said.before == Some(plain(held))
    };
    // The text: each `material` where it was, or said to have gone.
    for feature in &was.features {
        let (this, held) = (feature.id.as_str(), material_of(feature));
        let now = self::feature(is, this);
        if now.is_some_and(|now| material_of(now) == held) {
            continue;
        }
        let Some(material) = &held else {
            // It held none, and holds one now, or it's gone with none.
            let given = now.and_then(material_of);
            assert!(
                now.is_none()
                    || named(Some(this), &held)
                    || said
                        .moved
                        .as_ref()
                        .is_some_and(|(m, _, to)| to == this && Some(m) == given.as_ref()),
                "{this} was given {given:?} unsaid"
            );
            continue;
        };
        let moved = said.moved.as_ref().is_some_and(|(m, from, to)| {
            m == material
                && from == this
                && self::feature(is, to).and_then(material_of).as_ref() == Some(m)
                && self::feature(was, to).is_some_and(|to| to.material.is_none())
        });
        let gone = now.is_none()
            && said
                .gone
                .as_ref()
                .and_then(RemovedItem::feature)
                .is_some_and(|gone| gone.id.as_str() == this && material_of(gone) == held);
        assert!(
            moved || gone || named(Some(this), &held),
            "{this}'s {material} went unsaid"
        );
        // A material that goes with the feature removed goes with its body: nothing it built on
        // is left without it.
        if gone && !moved {
            let base = |f: &Feature| input(f, "base").is_some_and(|b| b.as_str() == this);
            assert!(
                !was.features.iter().any(base),
                "{this}'s body was left without {material}"
            );
        }
    }
    if parts(is) != parts(was) {
        assert!(named(None, &parts(was)), "the part's material went unsaid");
    }
    if let Some((_, from, to)) = &said.moved {
        saw(
            seen,
            if matches!(edit, Edit::Remove(_)) {
                "moved by a removal"
            } else {
                "moved by a move"
            },
        );
        assert_ne!(from, to);
    }
    // The materials themselves, by ID.
    let by_id = |document: &Document| -> BTreeMap<String, Material> {
        let all = document.materials.iter();
        all.map(|m| (m.id.to_string(), m.clone())).collect()
    };
    let (had, has) = (by_id(was), by_id(is));
    for (id, material) in &had {
        match has.get(id) {
            Some(now) if now == material => {}
            Some(_) => assert!(matches!(edit, Edit::Set(Some(item), ..) if item == id)),
            None => {
                saw(seen, "a material removed");
                assert!(
                    matches!(&said.gone, Some(RemovedItem::Material(gone)) if **gone == *material)
                );
            }
        }
    }
    assert!(has.keys().all(|id| had.contains_key(id)));

    // The bodies: each the document held, of what it was, or listed.
    let changed: Vec<BodyMaterial> = bodies(is)
        .iter()
        .filter_map(|body| {
            let from = in_force(was, feature(was, body)?);
            let to = in_force(is, feature(is, body).unwrap());
            let id = |material: Option<String>| {
                let held = is.materials.iter().map(|m| &m.id);
                material.map(|m| held.clone().find(|id| id.as_str() == m).unwrap().clone())
            };
            (from != to).then(|| BodyMaterial {
                feature: self::id(body),
                from: id(from),
                to: id(to),
            })
        })
        .collect();
    let names_one = matches!(edit, Edit::Set(_, "material", _))
        || matches!(edit, Edit::Set(Some(item), ..) if had.contains_key(item));
    match &said.materials {
        Some(listed) if names_one => assert_eq!(listed, &[], "an edit that names a material"),
        Some(listed) => {
            assert_eq!(listed, &changed);
            if !listed.is_empty() {
                let by = match edit {
                    Edit::Add(..) => "listed by an insert",
                    _ => "listed by a base set",
                };
                saw(seen, by);
            }
        }
        None => assert_eq!(changed, [], "an answer with no `materials`"),
    }
    // A removal and a move change no feature's that stays, a body's last or not.
    if matches!(edit, Edit::Remove(_) | Edit::Move(..)) {
        for feature in is.features.iter().filter(|f| f.operation.makes_solid()) {
            let before = self::feature(was, feature.id.as_str()).unwrap();
            assert_eq!(
                in_force(was, before),
                in_force(is, feature),
                "{}'s",
                feature.id
            );
        }
    }
}

#[test]
fn no_edit_takes_a_material_or_changes_a_bodys_without_saying_so() {
    let f = Fixture::new();
    let seen = Seen::default();
    // Three in four a pad (`generated`'s kinds 1, alone, and 2, on a body), and the rest of any
    // kind: a body's start is taken from under it, or moved past what it carries, only where
    // that is a feature that can do without a base.
    let kind = prop_oneof![any::<u8>(), Just(1_u8), Just(2), Just(2)];
    let documents = (
        proptest::collection::vec((kind, any::<u8>(), any::<u8>()), 3..8),
        proptest::collection::vec(any::<u8>(), 1..6),
        any::<u8>(),
    );
    let runner = &mut TestRunner::new(config(40));
    let held = runner.run(&documents, |(choices, picks, suppress)| {
        let made = made_of(generated(&choices), &picks);
        let text = document::write(&made).unwrap();
        answer(f.sessions.replace_text(&f.session, f.revision(), text))
            .result
            .unwrap();
        // One in two with a feature suppressed, and what depends on it.
        if suppress % 2 == 0 {
            let which = usize::from(suppress / 2) % made.features.len();
            let which = made.features[which].id.to_string();
            f.made(&Edit::Suppress(which, true));
        }
        let was = f.document();
        for edit in edits(&was) {
            let at = f.revision();
            let Some(said) = f.made(&edit) else {
                // Refused whole: the session where it was.
                assert_eq!(f.revision(), at, "{edit:?}");
                saw(&seen, "refused");
                continue;
            };
            let is = f.document();
            assert_eq!(said.changed, f.revision() != at, "{edit:?}");
            if said.changed {
                saw(&seen, edit.kind());
            }
            let holds = std::panic::AssertUnwindSafe(|| {
                nothing_is_lost_unsaid(&was, &is, &edit, &said, &seen);
            });
            // What didn't hold is said by its own panic; this says of what.
            assert!(
                std::panic::catch_unwind(holds).is_ok(),
                "{edit:?} on\n{}answered {said:?}",
                document::write(&was).unwrap()
            );
            if said.changed {
                f.undo();
            }
        }
        // Each edit undone: the document it was.
        prop_assert!(f.document().canonically_eq(&was));
        Ok(())
    });
    held.unwrap();
    let seen = seen.borrow();
    for what in [
        "refused",
        "moved by a removal",
        "moved by a move",
        "a material removed",
        "listed by an insert",
        "listed by a base set",
    ]
    .into_iter()
    .chain(KINDS)
    {
        assert!(seen.get(what).is_some_and(|n| *n > 5), "{what}: {seen:?}");
    }
}
