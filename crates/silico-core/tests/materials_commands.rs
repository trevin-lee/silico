//! Materials through the commands (docs/design/quantities-and-materials.md, sections
//! 3.5 and 6): `outline` printing them after the parameters, a line each in ID order, then
//! the part's, and a body's own beside the feature it starts at; `diff`'s `materials`,
//! between `parameters` and `changes`, each material added or removed and each key changed,
//! never one moved, the part's last; `text` and `version`; the edits that reach a feature's
//! `material` (`add_feature`, `set_field`); and an edit of any of it asking the kernel for
//! nothing. And QM.2's (section 3.3): `set_field` on a material and on the part;
//! `remove_feature` of a material, refused while something names it; a body's material going
//! with its start as `remove_feature` and `move_feature` change it (`material_moved`); and
//! the bodies an edit gives another material without naming one (`materials`). Every edit
//! there is, on random documents, is held to the same in `material_edits.rs`. Expected values
//! are written out by hand, from the files' own values.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, Named, ToWire, snapshot_value, write};
use silico_core::command::{
    self, CheckModel, RemovedItem, Response, Revision, SessionId, Sessions, VERSION,
};
use silico_core::document::chain::MaterialMoved;
use silico_core::document::json::{Node, Plain};
use silico_core::document::{
    self, Document, FeatureId, MaterialChange, MaterialId, diff, diff_materials,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode, WarningCode};
use tempfile::TempDir;

use crate::sessions::{answer, id};

/// The golden model, `tests/golden/materials.silico`.
fn golden() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/materials.silico");
    std::fs::read_to_string(path).unwrap()
}

const STEEL: &str = r#"{"id": "s355j216", "name": "S355J2", "density": 7850}"#;
const ALUMINIUM: &str = r#"{"id": "a6082t05", "name": "EN AW-6082-T6", "density": 2700}"#;
const TITANIUM: &str = r#"{"id": "t6a4v005", "name": "Ti-6Al-4V", "density": 4430}"#;

/// A document on one line of `materials`, the part's `part`, and one box, `held` at its end
/// (`, "material": "s355j216"`), its fingerprint stored: 40 × 20 × 10 is 8000, and
/// 2(800 + 400 + 200) is 2800.
fn one_line(materials: &[&str], part: Option<&str>, held: &str) -> String {
    let part = part.map_or(String::new(), |p| format!(r#""material": "{p}", "#));
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], {part}"features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10{held}, "fingerprint": {{"volume": 8000, "area": 2800, "center": [20, 10, 5], "bbox": [0, 0, 0, 40, 20, 10], "faces": 6, "edges": 12, "vertices": 8}}}}]}}"#,
        materials.join(", ")
    )
}

fn doc(materials: &[&str], part: Option<&str>, held: &str) -> Document {
    document::read(one_line(materials, part, held).as_bytes()).unwrap()
}

// `outline`.

/// The golden model's outline, by hand from section 6's form: each material's numbers by key
/// as the file writes them, each of its texts on a line of its own.
const GOLDEN_OUTLINE: &str = r#"materials
  a6082t05 "EN AW-6082-T6" density 2700, elastic_modulus 70000, poisson_ratio 0.3, thermal_expansion 23, yield_strength 260, tensile_strength 310, shear_strength 186
    source "EN 755-2; EN 1999-1-1"
    library "EN AW-6082-T6, extrusion, over 5 to 15 mm"
    note "Shear strength taken as 0.6 of the tensile"
  abs00000 "ABS"
  f0am0001 "Foam \"Weiß\"" density 60.5, elastic_modulus 0.15, poisson_ratio -0.7
  g7972000 "Low-expansion glass" density 2210, elastic_modulus 67600, poisson_ratio 0.17, thermal_expansion 0
  s355j216 "S355J2" density 7850, elastic_modulus 210000, poisson_ratio 0.3, thermal_expansion 12, yield_strength 355, tensile_strength 470
    note "Certificate asked for"
  zrw20800 "Zirconium tungstate" thermal_expansion -8.7
material a6082t05 "EN AW-6082-T6"
b0000001 "Cover" box length 60, width 40, height 10, at (0, 0, 15) | volume 24000, area 6800, center (30, 20, 20), box (0, 0, 15) to (60, 40, 25), 6 faces, 12 edges, 8 vertices
b0000002 "Base" box length 60, width 40, height 15, at (0, 0, 0), material s355j216 "S355J2" | volume 36000, area 7800, center (30, 20, 7.5), box (0, 0, 0) to (60, 40, 15), 6 faces, 12 edges, 8 vertices
bodies b0000001, b0000002
"#;

#[test]
fn the_golden_models_outline_is_its_materials_the_parts_then_its_features_word_for_word() {
    let document = document::read(golden().as_bytes()).unwrap();
    assert_eq!(command::outline(&document), GOLDEN_OUTLINE);
    // Held back to front, it's outlined in ID order all the same.
    let mut reversed = document.clone();
    reversed.materials.reverse();
    assert_ne!(reversed.materials, document.materials);
    assert_eq!(command::outline(&reversed), GOLDEN_OUTLINE);
    // Through a session, as `silico show` and `git diff`'s textconv print it.
    let f = opened(&golden());
    let outline = answer(f.sessions.outline(&f.id)).result.unwrap().outline;
    assert_eq!(outline, GOLDEN_OUTLINE);
}

/// The box's line and the bodies', as the outline writes them, by hand, `held` after its
/// values.
fn box_lines(held: &str) -> String {
    format!(
        "k7f2qx3m \"Block\" box length 40, width 20, height 10, at (0, 0, 0){held} | volume 8000, area 2800, center (20, 10, 5), box (0, 0, 0) to (40, 20, 10), 6 faces, 12 edges, 8 vertices\nbodies k7f2qx3m\n"
    )
}

#[test]
fn a_document_without_materials_outlines_as_it_did() {
    assert_eq!(command::outline(&doc(&[], None, "")), box_lines(""));
    // Its parameters first, where it has any.
    let mut document = doc(&[STEEL], None, "");
    document.parameters = document::read(
        br#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "parameters": [{"name": "w", "kind": "length", "value": 40}], "features": []}"#,
    )
    .unwrap()
    .parameters;
    assert_eq!(
        command::outline(&document),
        format!(
            "parameters\n  w length 40\nmaterials\n  s355j216 \"S355J2\" density 7850\n{}",
            box_lines("")
        )
    );
}

#[test]
fn a_material_no_material_has_is_marked_and_two_with_one_id_are_both_shown() {
    // The part's, with no block, and a body's.
    let held = r#", "material": "yyyyyyyy""#;
    assert_eq!(
        command::outline(&doc(&[], Some("zzzzzzzz"), held)),
        format!(
            "material zzzzzzzz (?)\n{}",
            box_lines(", material yyyyyyyy (?)")
        )
    );
    // Two with one ID, which the gate refuses: each its line, in the order held, and what has
    // the ID named by the first.
    let twin = r#"{"id": "s355j216", "name": "Twin"}"#;
    assert_eq!(
        command::outline(&doc(&[STEEL, twin], Some("s355j216"), "")),
        format!(
            "materials\n  s355j216 \"S355J2\" density 7850\n  s355j216 \"Twin\"\nmaterial s355j216 \"S355J2\"\n{}",
            box_lines("")
        )
    );
    // A name that would break its line is quoted whole on it.
    let broken = r#"{"id": "s355j216", "name": "a\nb", "note": "c\u202ed"}"#;
    assert_eq!(
        command::outline(&doc(&[broken], None, "")),
        format!(
            "materials\n  s355j216 \"a\\u{{a}}b\"\n    note \"c\\u{{202e}}d\"\n{}",
            box_lines("")
        )
    );
}

// `diff`.

/// Each change to the materials from `from` to `to`, on one line as the API writes it.
fn lines(changes: &[MaterialChange]) -> Vec<String> {
    changes
        .iter()
        .map(|c| write(&c.to_wire(), Layout::OneLine).unwrap())
        .collect()
}

/// The changes from the materials and the part's of `from` to those of `to`.
fn diffed(from: (&[&str], Option<&str>), to: (&[&str], Option<&str>)) -> Vec<String> {
    lines(&diff_materials(
        &doc(from.0, from.1, ""),
        &doc(to.0, to.1, ""),
    ))
}

#[test]
fn each_kind_of_change_is_its_own_entry_in_the_designs_order() {
    // The aluminium's density, the steel added, the titanium removed, and the part's changed:
    // the ruling's example, by hand.
    let denser = ALUMINIUM.replace("2700", "2710");
    assert_eq!(
        diffed(
            (&[ALUMINIUM, TITANIUM], Some("a6082t05")),
            (&[&denser, STEEL], Some("s355j216"))
        ),
        [
            r#"{"material": "a6082t05", "name": "EN AW-6082-T6", "field": "density", "before": 2700, "after": 2710}"#,
            r#"{"material": "s355j216", "name": "S355J2", "field": null, "before": null, "after": 1}"#,
            r#"{"material": "t6a4v005", "name": "Ti-6Al-4V", "field": null, "before": 1, "after": null}"#,
            r#"{"material": null, "name": null, "field": "material", "before": "a6082t05", "after": "s355j216"}"#,
        ]
    );
    // The part's given, and taken away.
    assert_eq!(
        diffed((&[STEEL], None), (&[STEEL], Some("s355j216"))),
        [
            r#"{"material": null, "name": null, "field": "material", "before": null, "after": "s355j216"}"#
        ]
    );
    assert_eq!(
        diffed((&[STEEL], Some("s355j216")), (&[STEEL], None)),
        [
            r#"{"material": null, "name": null, "field": "material", "before": "s355j216", "after": null}"#
        ]
    );
    // An ID changed is a removal and an addition: it's what a material is known by.
    let renumbered = STEEL.replace("s355j216", "a355j216");
    assert_eq!(
        diffed((&[STEEL], None), (&[&renumbered], None)),
        [
            r#"{"material": "a355j216", "name": "S355J2", "field": null, "before": null, "after": 0}"#,
            r#"{"material": "s355j216", "name": "S355J2", "field": null, "before": 0, "after": null}"#,
        ]
    );
}

#[test]
fn every_key_that_changed_is_an_entry_in_the_order_the_document_writes_them() {
    let before = r#"{"id": "s355j216", "name": "S355J2", "density": 7850, "poisson_ratio": 0.3, "yield_strength": 355, "source": "A", "note": "N"}"#;
    let after = r#"{"id": "s355j216", "name": "S355K2", "elastic_modulus": 210000, "poisson_ratio": 0.28, "thermal_expansion": -12.5, "yield_strength": 355, "tensile_strength": 470, "shear_strength": 0.5, "source": "B", "library": "L"}"#;
    // Named as the later document names it, in each; its yield strength, the same, in none.
    assert_eq!(
        diffed((&[before], None), (&[after], None)),
        [
            r#"{"material": "s355j216", "name": "S355K2", "field": "name", "before": "S355J2", "after": "S355K2"}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "density", "before": 7850, "after": null}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "elastic_modulus", "before": null, "after": 210000}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "poisson_ratio", "before": 0.3, "after": 0.28}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "thermal_expansion", "before": null, "after": -12.5}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "tensile_strength", "before": null, "after": 470}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "shear_strength", "before": null, "after": 0.5}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "source", "before": "A", "after": "B"}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "library", "before": null, "after": "L"}"#,
            r#"{"material": "s355j216", "name": "S355K2", "field": "note", "before": "N", "after": null}"#,
        ]
    );
}

#[test]
fn another_order_or_spelling_is_no_change_and_places_are_the_written_lists() {
    // Held in another order, a number spelled otherwise: the same list as the file has it.
    let spelled = STEEL.replace("7850", "7.85e3");
    assert!(diffed((&[STEEL, ALUMINIUM], None), (&[ALUMINIUM, &spelled], None)).is_empty());
    assert!(diffed((&[], None), (&[], None)).is_empty());
    // One added before another in ID order moves none, wherever it's held.
    assert_eq!(
        diffed((&[STEEL], None), (&[STEEL, ALUMINIUM], None)),
        [
            r#"{"material": "a6082t05", "name": "EN AW-6082-T6", "field": null, "before": null, "after": 0}"#
        ]
    );
    // Two with one ID, which the gate refuses: the first with the first, the second alone.
    let twin = r#"{"id": "s355j216", "name": "Twin"}"#;
    assert_eq!(
        diffed((&[STEEL], None), (&[STEEL, twin], None)),
        [r#"{"material": "s355j216", "name": "Twin", "field": null, "before": null, "after": 1}"#]
    );
}

#[test]
fn a_bodys_own_material_is_a_change_of_its_feature() {
    // Beside its features' other fields, as any field of one: given, changed, and taken away.
    let steel = r#", "material": "s355j216""#;
    let aluminium = r#", "material": "a6082t05""#;
    for (from, to, before, after) in [
        ("", steel, "null", r#""s355j216""#),
        (steel, aluminium, r#""s355j216""#, r#""a6082t05""#),
        (aluminium, "", r#""a6082t05""#, "null"),
    ] {
        let (from, to) = (
            doc(&[STEEL, ALUMINIUM], None, from),
            doc(&[STEEL, ALUMINIUM], None, to),
        );
        assert!(diff_materials(&from, &to).is_empty());
        let changes: Vec<String> = diff(&from, &to)
            .unwrap()
            .iter()
            .map(|c| write(&c.to_wire(), Layout::OneLine).unwrap())
            .collect();
        assert_eq!(
            changes,
            [format!(
                r#"{{"feature": "k7f2qx3m", "name": "Block", "field": "material", "before": {before}, "after": {after}}}"#
            )]
        );
    }
}

// Through a session.

struct Fixture {
    dir: TempDir,
    kernel: Arc<FakeKernel>,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
}

/// Sessions on a fake kernel, their sketches solved by a fake, with `text` open.
fn opened(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::clone(&kernel),
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(sketches.clone()) as Box<dyn SketchSolver>),
    );
    let path: &Path = &dir.path().join("a.silico");
    std::fs::write(path, text).unwrap();
    let id = answer(sessions.open(path, false)).session.unwrap().id;
    Fixture {
        dir,
        kernel,
        sessions,
        id,
    }
}

/// `value` as the wire writes it.
fn json(value: &Plain) -> String {
    write(&command::wire::Json::plain(value), Layout::OneLine).unwrap()
}

/// The reader's tree of `text`, as a request's value is.
fn value(text: &str) -> Node {
    document::json::read(text.as_bytes()).unwrap()
}

/// The one error `response` is refused with.
#[track_caller]
fn refused<T: std::fmt::Debug>(response: &Response<T>) -> Error {
    let problems = response.result.as_ref().unwrap_err();
    assert_eq!(problems.total(), 1, "{problems:?}");
    problems.errors()[0].clone()
}

impl Fixture {
    fn revision(&self) -> Revision {
        self.sessions.status(&self.id).session.unwrap().revision
    }

    fn begin(&self) -> Revision {
        answer(self.sessions.begin(&self.id)).result.unwrap().base
    }

    fn text(&self) -> String {
        answer(self.sessions.text(&self.id, None))
            .result
            .unwrap()
            .text
    }

    fn replace(&self, text: &str) -> Response<command::Replaced> {
        answer(
            self.sessions
                .replace_text(&self.id, self.revision(), text.to_owned()),
        )
    }

    fn set(&self, feature: &str, field: &str, to: &str) -> Response<command::FieldSet> {
        answer(self.sessions.set_field(
            &self.id,
            self.revision(),
            id(feature),
            field.to_owned(),
            value(to),
        ))
    }

    /// The part's `field` set: `set_field` with `feature` null.
    fn set_part(&self, field: &str, to: &str) -> Response<command::FieldSet> {
        answer(self.sessions.set_field(
            &self.id,
            self.revision(),
            None,
            field.to_owned(),
            value(to),
        ))
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("a.silico")
    }

    fn add_before(&self, feature: &str, before: &str) -> Response<command::Added> {
        answer(self.sessions.add_feature(
            &self.id,
            self.revision(),
            Some(id(before)),
            value(feature),
        ))
    }

    fn add(&self, feature: &str) -> Response<command::Added> {
        answer(
            self.sessions
                .add_feature(&self.id, self.revision(), None, value(feature)),
        )
    }

    fn remove(&self, feature: &str) -> Response<command::Removed> {
        answer(
            self.sessions
                .remove_feature(&self.id, self.revision(), id(feature)),
        )
    }

    fn shift(&self, feature: &str, before: Option<&str>) -> Response<command::Moved> {
        answer(
            self.sessions
                .move_feature(&self.id, self.revision(), id(feature), before.map(id)),
        )
    }
}

#[test]
fn diff_answers_a_materials_change_between_the_parameters_and_the_features() {
    let f = opened(&one_line(&[STEEL], None, ""));
    let base = f.begin();
    f.replace(&one_line(
        &[&STEEL.replace("7850", "7860")],
        Some("s355j216"),
        r#", "material": "s355j216""#,
    ))
    .result
    .unwrap();
    let diffed = answer(f.sessions.diff(&f.id, Some(Named::Revision(base)), None))
        .result
        .unwrap();
    let Named::Revision(now) = diffed.to else {
        panic!("a revision");
    };
    assert_eq!(
        write(&diffed.to_wire(), Layout::OneLine).unwrap(),
        format!(
            r#"{{"from": {}, "to": {}, "parameters": [], "materials": [{{"material": "s355j216", "name": "S355J2", "field": "density", "before": 7850, "after": 7860}}, {{"material": null, "name": null, "field": "material", "before": null, "after": "s355j216"}}], "changes": [{{"feature": "k7f2qx3m", "name": "Block", "field": "material", "before": null, "after": "s355j216"}}]}}"#,
            base.number(),
            now.number()
        )
    );
}

#[test]
fn a_diff_of_materials_holds_to_the_schema_an_agent_is_given() {
    let schema = snapshot_value("diff").unwrap();
    let validator = jsonschema::validator_for(&schema["result"]).unwrap();
    let f = opened(&one_line(&[ALUMINIUM, TITANIUM], Some("a6082t05"), ""));
    let base = f.begin();
    let noted = ALUMINIUM.replace(
        r#""density": 2700"#,
        r#""density": 2710, "poisson_ratio": 0.33, "source": "EN 1999-1-1""#,
    );
    f.replace(&one_line(&[&noted, STEEL], Some("s355j216"), ""))
        .result
        .unwrap();
    // One way, keys given, a material added and one removed, and the part's; and back, the
    // keys taken away.
    for (from, to) in [
        (Some(Named::Revision(base)), None),
        (None, Some(Named::Revision(base))),
    ] {
        let diffed = answer(f.sessions.diff(&f.id, from, to)).result.unwrap();
        // Three keys, one added, one removed, and the part's.
        assert_eq!(diffed.materials.len(), 6);
        let written: serde_json::Value =
            serde_json::from_str(&write(&diffed.to_wire(), Layout::OneLine).unwrap()).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&written)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{errors:?}: {written}");
        // And the schema says something: a key no material has, and a name that's a number,
        // are refused.
        for (key, wrong) in [
            ("field", serde_json::json!("colour")),
            ("name", serde_json::json!(7)),
        ] {
            let mut broken = written.clone();
            broken["materials"][0][key] = wrong;
            assert!(!validator.is_valid(&broken), "{key}");
        }
    }
}

#[test]
fn version_gives_the_most_materials_a_document_may_have() {
    assert_eq!(
        (VERSION.limits.materials, document::MAX_MATERIALS),
        (1000, 1000)
    );
}

#[test]
fn what_a_part_is_made_of_asks_the_kernel_for_nothing_and_writes_no_fingerprint() {
    let f = opened(&one_line(&[STEEL, ALUMINIUM], None, ""));
    let check = || {
        let answered = answer(
            f.sessions
                .check(&f.id, CheckModel::Current { fresh: false }),
        )
        .result
        .unwrap();
        assert_eq!(answered.problems.total(), 0, "{:?}", answered.problems);
    };
    check();
    let built = f.kernel.calls().len();
    assert!(built > 0);
    // Each saved as a transaction of its own: a density, the part's, the body's own, and a
    // material taken out.
    let steel = r#", "material": "s355j216""#;
    let denser = STEEL.replace("7850", "7860");
    for text in [
        one_line(&[&denser, ALUMINIUM], None, ""),
        one_line(&[&denser, ALUMINIUM], Some("a6082t05"), ""),
        one_line(&[&denser, ALUMINIUM], Some("a6082t05"), steel),
        one_line(&[&denser], None, steel),
    ] {
        let replaced = f.replace(&text).result.unwrap();
        assert!(replaced.changed);
        let commit = replaced.commit.unwrap();
        assert!(commit.written && commit.refingerprinted.is_empty());
        assert_eq!(commit.problems.total(), 0);
        check();
        assert_eq!(f.kernel.calls().len(), built, "{text}");
    }
    let set = f.set("k7f2qx3m", "material", "null").result.unwrap();
    assert!(set.commit.unwrap().refingerprinted.is_empty());
    check();
    assert_eq!(f.kernel.calls().len(), built);
    // And the count tells: the box longer is built.
    f.set("k7f2qx3m", "length", "41").result.unwrap();
    assert!(f.kernel.calls().len() > built);
}

#[test]
fn a_bodys_material_set_writes_over_no_drift() {
    // The box 40 × 20 × 10 = 8000, its stored volume a millionth over: drift, which only
    // `format` accepts, and which a material, reaching no feature, can't hide (section 3.5).
    let drifted =
        one_line(&[STEEL], None, "").replace(r#""volume": 8000,"#, r#""volume": 8000.000001,"#);
    let f = opened(&drifted);
    // Outside a transaction: committed as it's made.
    let set = f
        .set("k7f2qx3m", "material", r#""s355j216""#)
        .result
        .unwrap();
    let commit = set.commit.unwrap();
    assert!(commit.refingerprinted.is_empty());
    assert_eq!(commit.problems.total(), 1, "{:?}", commit.problems);
    assert_eq!(commit.problems.errors()[0].code(), ErrorCode::Drift);
    assert!(f.text().contains(r#""volume": 8000.000001,"#));
    // Another length does reach it: 41 × 20 × 10 = 8200.
    let set = f.set("k7f2qx3m", "length", "41").result.unwrap();
    assert_eq!(set.commit.unwrap().refingerprinted, [id("k7f2qx3m")]);
    assert!(f.text().contains(r#""volume": 8200,"#));
}

// `add_feature` and `set_field`.

#[test]
fn a_feature_is_added_with_its_bodys_material_and_null_is_none() {
    let f = opened(&one_line(&[STEEL], None, ""));
    f.begin();
    let with = |id: &str, material: &str| {
        format!(
            r#"{{"id": "{id}", "type": "sphere", "name": "Ball", "position": [0, 0, 50], "radius": 5, "material": {material}, "note": "N"}}"#
        )
    };
    let added = f.add(&with("b0000001", r#""s355j216""#)).result.unwrap();
    assert_eq!(
        document::write_feature(&added.feature).unwrap(),
        r#"{"id": "b0000001", "type": "sphere", "v": 1, "name": "Ball", "position": [0, 0, 50], "radius": 5, "material": "s355j216", "note": "N"}"#
    );
    let added = f.add(&with("b0000002", "null")).result.unwrap();
    assert_eq!(added.feature.material, None);
    // One no material has, and one that isn't an ID, each refused as the document's is, and a
    // name for an ID.
    let before = f.text();
    let error = refused(&f.add(&with("b0000003", r#""zzzzzzzz""#)));
    assert_eq!(
        (error.code(), error.message(), error.candidates()),
        (
            ErrorCode::ReferenceBroken,
            "material zzzzzzzz isn't the ID of any material",
            &["s355j216".to_owned()][..]
        )
    );
    let error = refused(&f.add(&with("b0000003", r#""S355J2""#)));
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert!(
        error
            .message()
            .contains(r#"material "S355J2" isn't a material ID"#),
        "{error:?}"
    );
    assert_eq!(f.text(), before);
}

#[test]
fn a_new_features_id_may_be_no_materials() {
    let f = opened(&one_line(&[STEEL], None, ""));
    f.begin();
    let before = f.text();
    let error = refused(&f.add(
        r#"{"id": "s355j216", "type": "sphere", "name": "Ball", "position": [0, 0, 50], "radius": 5}"#,
    ));
    assert_eq!(
        (
            error.code(),
            error.message(),
            error.parameter(),
            error.elements(),
            error.suggestion()
        ),
        (
            ErrorCode::InvalidInput,
            "id s355j216 is already the ID of material s355j216 (\"S355J2\")",
            Some("feature.id"),
            &["s355j216".to_owned()][..],
            Some("give the feature an ID the document doesn't hold, or leave id out for a new one")
        )
    );
    assert_eq!(f.text(), before);
}

/// A sketch of a triangle, and a pad of it on the box.
const PADDED: &str = r#"{"id": "s0000001", "type": "sketch", "v": 1, "name": "Profile", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 10, "y": 0, "construction": false}, {"id": "pa000003", "x": 0, "y": 10, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []}, {"id": "h0000002", "type": "pad", "v": 1, "name": "Rib", "base": "k7f2qx3m", "sketch": "s0000001", "extent": {"type": "one_side", "length": 15, "reversed": false}}"#;

/// The box, `held` at its end, then [`PADDED`], with the materials and the part's `part`.
fn padded(part: Option<&str>, held: &str) -> String {
    let text = one_line(&[STEEL, ALUMINIUM], part, held);
    let end = text.strip_suffix("]}").unwrap();
    format!("{end}, {PADDED}]}}")
}

#[test]
fn set_field_gives_and_takes_a_bodys_material_and_offers_it_only_where_a_body_starts() {
    let f = opened(&padded(None, ""));
    f.begin();
    let held = |f: &Fixture| {
        document::read(f.text().as_bytes()).unwrap().features[0]
            .material
            .as_ref()
            .map(ToString::to_string)
    };
    let set = f
        .set("k7f2qx3m", "material", r#""s355j216""#)
        .result
        .unwrap();
    assert!(set.changed);
    assert_eq!(held(&f).as_deref(), Some("s355j216"));
    let set = f.set("k7f2qx3m", "material", "null").result.unwrap();
    assert!(set.changed);
    assert_eq!(held(&f), None);
    // On the pad, whose body starts at the box: refused, naming the box.
    let error = refused(&f.set("h0000002", "material", r#""s355j216""#));
    assert_eq!(
        (error.message(), error.feature(), error.parameter()),
        (
            "h0000002 builds on k7f2qx3m, where its body starts, and a body's material is set there",
            Some("h0000002"),
            Some("material")
        )
    );
    // So it's offered on the box, and on neither the pad nor the sketch.
    let offered = |feature: &str| {
        refused(&f.set(feature, "nope", "1"))
            .candidates()
            .contains(&"material".to_owned())
    };
    assert_eq!(
        (
            offered("k7f2qx3m"),
            offered("h0000002"),
            offered("s0000001")
        ),
        (true, false, false)
    );
    // The pad without its base starts a body, so there it's offered, and taken.
    f.set("h0000002", "base", "null").result.unwrap();
    assert!(offered("h0000002"));
    f.set("h0000002", "material", r#""a6082t05""#)
        .result
        .unwrap();
    // And its base given back is refused while it holds one.
    let error = refused(&f.set("h0000002", "base", r#""k7f2qx3m""#));
    assert_eq!(error.parameter(), Some("material"));
}

// `set_field` on a material and on the part.

/// What a refusal says: its message, feature, parameter, suggestion, and candidates.
fn told(error: &Error) -> (&str, Option<&str>, Option<&str>, Option<&str>, Vec<&str>) {
    (
        error.message(),
        error.feature(),
        error.parameter(),
        error.suggestion(),
        error.candidates().iter().map(String::as_str).collect(),
    )
}

/// `answer` on one line, as the wire gives it.
fn wired<T: ToWire>(answer: &T) -> String {
    write(&answer.to_wire(), Layout::OneLine).unwrap()
}

#[test]
fn a_materials_key_is_set_by_the_materials_id_and_null_takes_it_out() {
    let f = opened(&one_line(&[STEEL, ALUMINIUM], Some("s355j216"), ""));
    f.begin();
    let set = f.set("s355j216", "density", "7.86e3").result.unwrap();
    // As the document writes the number, not as the request did.
    assert_eq!(
        wired(&set),
        r#"{"feature": "s355j216", "field": "density", "before": 7850, "after": 7860, "materials": [], "changed": true, "commit": null}"#
    );
    let set = f
        .set("s355j216", "source", r#""EN 10025-2""#)
        .result
        .unwrap();
    assert_eq!(
        wired(&set),
        r#"{"feature": "s355j216", "field": "source", "before": null, "after": "EN 10025-2", "materials": [], "changed": true, "commit": null}"#
    );
    let set = f.set("s355j216", "density", "null").result.unwrap();
    assert_eq!(
        wired(&set),
        r#"{"feature": "s355j216", "field": "density", "before": 7860, "after": null, "materials": [], "changed": true, "commit": null}"#
    );
    f.set("s355j216", "name", r#""S355J2+N""#).result.unwrap();
    let steel = r#"{"id": "s355j216", "name": "S355J2+N", "source": "EN 10025-2"}"#;
    assert_eq!(
        f.text(),
        canonical(&one_line(&[steel, ALUMINIUM], Some("s355j216"), ""))
    );
    // The value it has, spelled otherwise, and a key it hasn't taken out: nothing changes.
    let revision = f.revision();
    for (material, field, to) in [
        ("a6082t05", "density", "2.7e3"),
        ("a6082t05", "note", "null"),
    ] {
        let set = f.set(material, field, to).result.unwrap();
        assert!(!set.changed, "{field}");
        assert_eq!(set.before, set.after);
        assert_eq!(f.revision(), revision);
    }
}

#[test]
fn a_materials_field_that_cant_be_set_is_refused_with_the_keys_it_has() {
    let f = opened(&one_line(&[STEEL], None, ""));
    f.begin();
    let (text, revision) = (f.text(), f.revision());
    let keys = vec![
        "name",
        "density",
        "elastic_modulus",
        "poisson_ratio",
        "thermal_expansion",
        "yield_strength",
        "tensile_strength",
        "shear_strength",
        "source",
        "library",
        "note",
    ];
    for field in [
        "densty",
        "density.0",
        "",
        "material",
        "materials.s355j216.density",
    ] {
        let error = refused(&f.set("s355j216", field, "1"));
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(
            told(&error),
            (
                format!(
                    "a material has no field {}",
                    // A key is shown as it's written; anything else quoted.
                    if field.is_empty() { "\"\"" } else { field }
                )
                .as_str(),
                None,
                Some("field"),
                Some("name one of the material's fields"),
                keys.clone()
            )
        );
    }
    for field in ["id", "id.0"] {
        assert_eq!(
            told(&refused(&f.set("s355j216", field, r#""s355j217""#))),
            (
                "a material's id can't be set",
                None,
                Some("field"),
                Some("add a material with the ID you want, and remove this one"),
                vec![]
            )
        );
    }
    // A value the document refuses is refused in its words, by the material's ID.
    for (field, to, parameter) in [
        ("name", "null", "materials.s355j216.name"),
        ("density", "0", "materials.s355j216.density"),
        ("density", "1e999", "materials.s355j216.density"),
        ("density", r#""heavy""#, "materials.s355j216.density"),
        ("poisson_ratio", "0.5", "materials.s355j216.poisson_ratio"),
        ("note", "[]", "materials.s355j216.note"),
    ] {
        let error = refused(&f.set("s355j216", field, to));
        assert_eq!(
            (error.code(), error.parameter(), error.feature()),
            (ErrorCode::InvalidInput, Some(parameter), None),
            "{field} {to}: {error:?}"
        );
    }
    // An ID nothing has.
    assert_eq!(
        told(&refused(&f.set("zzzzzzzz", "density", "1"))),
        (
            "the document has no feature or material zzzzzzzz",
            None,
            Some("feature"),
            Some("name a feature or a material by its ID, as the document holds it"),
            vec![]
        )
    );
    assert_eq!((f.text(), f.revision()), (text, revision));
}

#[test]
fn a_feature_of_null_sets_the_parts_material_alone() {
    let f = opened(&one_line(&[STEEL, ALUMINIUM], None, ""));
    f.begin();
    let set = f.set_part("material", r#""s355j216""#).result.unwrap();
    assert_eq!(
        wired(&set),
        r#"{"feature": null, "field": "material", "before": null, "after": "s355j216", "materials": [], "changed": true, "commit": null}"#
    );
    assert_eq!(
        f.text(),
        canonical(&one_line(&[STEEL, ALUMINIUM], Some("s355j216"), ""))
    );
    assert!(
        !f.set_part("material", r#""s355j216""#)
            .result
            .unwrap()
            .changed
    );
    let set = f.set_part("material", "null").result.unwrap();
    assert_eq!(
        (json(&set.before), json(&set.after)),
        (r#""s355j216""#.into(), "null".into())
    );
    let (text, revision) = (f.text(), f.revision());
    assert_eq!(text, canonical(&one_line(&[STEEL, ALUMINIUM], None, "")));

    // An ID none has, and a value that's no ID, in the document's own words.
    let error = refused(&f.set_part("material", r#""zzzzzzzz""#));
    assert_eq!(
        (error.code(), error.parameter(), error.feature()),
        (ErrorCode::ReferenceBroken, Some("material"), None)
    );
    for not in ["7", r#""S355J2""#, "[]"] {
        let error = refused(&f.set_part("material", not));
        assert_eq!(
            (error.code(), error.parameter(), error.feature()),
            (ErrorCode::InvalidInput, Some("material"), None),
            "{not}"
        );
    }
    // Every other field: what does set it.
    let parameters =
        "use add_parameter, set_parameter, rename_parameter, or remove_parameter, or replace_text";
    let features =
        "give feature the ID of the feature whose field you mean, or add one with add_feature";
    let materials =
        "give feature the ID of the material whose key you mean, or add one with replace_text";
    let whole = "replace_text sets it, with the document's whole text";
    for (field, suggestion) in [
        (
            "materials.s355j216.density",
            r#"give feature "s355j216" and field "density": a material's key is set by the material's ID"#,
        ),
        ("materials", materials),
        ("materials.zzzzzzzz.density", materials),
        ("materials.s355j216.densty", materials),
        ("materials.s355j216.density.0", materials),
        ("parameters", parameters),
        ("parameters.w.value", parameters),
        ("features", features),
        ("features.0.length", features),
        ("silico", whole),
        ("units.length", whole),
        ("naming", whole),
    ] {
        assert_eq!(
            told(&refused(&f.set_part(field, "1"))),
            (
                format!("{field} isn't set with set_field").as_str(),
                None,
                Some("field"),
                Some(suggestion),
                vec![]
            )
        );
    }
    for field in ["extent.length", "density", "material.0"] {
        assert_eq!(
            told(&refused(&f.set_part(field, "1"))),
            (
                format!("the document has no field {field} of its own").as_str(),
                None,
                Some("field"),
                Some(
                    "give feature the ID of the feature or material whose field it is: null is for the part's material alone"
                ),
                vec!["material"]
            )
        );
    }
    assert_eq!((f.text(), f.revision()), (text, revision));
}

#[test]
fn a_material_set_outside_a_transaction_is_saved_and_answered_as_saved() {
    let f = opened(&one_line(&[STEEL], None, ""));
    let set = f.set("s355j216", "density", "7860").result.unwrap();
    assert_eq!(
        (json(&set.before), json(&set.after)),
        ("7850".into(), "7860".into())
    );
    let commit = set.commit.unwrap();
    assert!(commit.written && commit.refingerprinted.is_empty());
    let set = f.set_part("material", r#""s355j216""#).result.unwrap();
    assert_eq!(
        (json(&set.before), json(&set.after)),
        ("null".into(), r#""s355j216""#.into())
    );
    let commit = set.commit.unwrap();
    assert!(commit.written && commit.refingerprinted.is_empty());
    let denser = STEEL.replace("7850", "7860");
    let want = canonical(&one_line(&[&denser], Some("s355j216"), ""));
    assert_eq!(f.text(), want);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), want);
    // A material nothing names, taken out and saved.
    f.set_part("material", "null").result.unwrap();
    let removed = f.remove("s355j216").result.unwrap();
    assert!(removed.commit.unwrap().written);
    assert_eq!(
        std::fs::read_to_string(f.path()).unwrap(),
        canonical(&one_line(&[], None, "").replace(r#""materials": [], "#, ""))
    );
}

// `remove_feature` of a material.

#[test]
fn a_material_in_use_isnt_removed_naming_the_part_then_each_feature_that_holds_it() {
    let ball = |id: &str, held: &str| {
        format!(
            r#"{{"id": "{id}", "type": "sphere", "v": 1, "name": "Ball", "position": [0, 0, 50], "radius": 5{held}}}"#
        )
    };
    let steel = r#", "material": "s355j216""#;
    let balls = |part: Option<&str>| {
        let text = one_line(&[STEEL, ALUMINIUM], part, steel);
        let end = text.strip_suffix("]}").unwrap();
        format!(
            "{end}, {}, {}]}}",
            ball("b0000009", steel),
            ball("b0000001", r#", "material": "a6082t05""#)
        )
    };
    let f = opened(&balls(Some("s355j216")));
    f.begin();
    let (text, revision) = (f.text(), f.revision());
    let response = f.remove("s355j216");
    let problems = response.result.as_ref().unwrap_err();
    assert_eq!(problems.total(), 3);
    assert_eq!(
        problems.errors().iter().map(told).collect::<Vec<_>>(),
        [
            (
                "the part's material is s355j216 \"S355J2\", so s355j216 can't be removed",
                None,
                Some("material"),
                Some("set the part's material to another, or null for none"),
                vec![]
            ),
            (
                "k7f2qx3m's material is s355j216 \"S355J2\", so s355j216 can't be removed",
                Some("k7f2qx3m"),
                Some("material"),
                Some("give k7f2qx3m another material, or null for the part's"),
                vec![]
            ),
            (
                "b0000009's material is s355j216 \"S355J2\", so s355j216 can't be removed",
                Some("b0000009"),
                Some("material"),
                Some("give b0000009 another material, or null for the part's"),
                vec![]
            ),
        ]
    );
    assert_eq!((f.text(), f.revision()), (text, revision));
    // The part without one: null is for none.
    let f = opened(&balls(None));
    f.begin();
    assert_eq!(
        told(&refused(&f.remove("a6082t05"))),
        (
            "b0000001's material is a6082t05 \"EN AW-6082-T6\", so a6082t05 can't be removed",
            Some("b0000001"),
            Some("material"),
            Some("give b0000001 another material, or null for none"),
            vec![]
        )
    );
    // Each error's feature, parameter, and null are an edit the session takes, and then the
    // material goes, answered with every key it had, at its place in ID order.
    f.set("b0000001", "material", "null").result.unwrap();
    let removed = f.remove("a6082t05").result.unwrap();
    assert_eq!(
        wired(&removed),
        format!(
            r#"{{"feature": null, "material": {ALUMINIUM}, "index": 0, "rewired": [], "material_moved": null, "changed": true, "commit": null}}"#
        )
    );
    assert!(f.text().contains(STEEL) && !f.text().contains("a6082t05"));
    // An ID nothing has now.
    assert_eq!(
        told(&refused(&f.remove("a6082t05"))).0,
        "the document has no feature or material a6082t05"
    );
}

#[test]
fn more_users_than_an_answer_lists_are_counted_whole() {
    let ball = |n: usize| {
        format!(
            r#"{{"id": "b{n:07}", "type": "sphere", "v": 1, "name": "Ball", "position": [0, 0, 50], "radius": 5, "material": "s355j216"}}"#
        )
    };
    let text = one_line(&[STEEL], Some("s355j216"), "");
    let end = text.strip_suffix("]}").unwrap();
    let balls: Vec<String> = (0..150).map(ball).collect();
    let f = opened(&format!("{end}, {}]}}", balls.join(", ")));
    f.begin();
    let response = f.remove("s355j216");
    let problems = response.result.as_ref().unwrap_err();
    // The part and 150 balls; the first hundred listed, the part's first.
    assert_eq!((problems.total(), problems.errors().len()), (151, 100));
    assert_eq!(problems.errors()[0].feature(), None);
    assert_eq!(problems.errors()[99].feature(), Some("b0000098"));
}

#[test]
fn a_removed_materials_place_is_its_place_in_id_order_whatever_the_files() {
    // Written back to front: the file's order is by ID all the same (section 3.2).
    let f = opened(&one_line(&[TITANIUM, STEEL, ALUMINIUM], None, ""));
    f.begin();
    for (id, index) in [("t6a4v005", 2), ("a6082t05", 0), ("s355j216", 0)] {
        let removed = f.remove(id).result.unwrap();
        assert_eq!(removed.index, index, "{id}");
        let RemovedItem::Material(material) = removed.item else {
            panic!("a feature");
        };
        assert_eq!(material.id.as_str(), id);
    }
}

#[test]
fn the_only_material_removed_undone_and_redone_is_the_document_byte_for_byte() {
    // With no parameters and no material of the part's, the head goes from more than bare to
    // bare, and back.
    let f = opened(&one_line(&[STEEL], None, ""));
    f.begin();
    let with = f.text();
    f.remove("s355j216").result.unwrap();
    let without = f.text();
    assert_eq!(
        without,
        canonical(&one_line(&[], None, "").replace(r#""materials": [], "#, ""))
    );
    answer(f.sessions.undo(&f.id, f.revision(), None))
        .result
        .unwrap();
    assert_eq!(f.text(), with);
    answer(f.sessions.redo(&f.id, f.revision(), None))
        .result
        .unwrap();
    assert_eq!(f.text(), without);
}

#[test]
fn a_material_has_no_place_in_the_timeline_to_move_suppress_or_add_before() {
    let f = opened(&padded(None, ""));
    f.begin();
    let (text, revision) = (f.text(), f.revision());
    let says = "s355j216 is a material, which has no place in the timeline";
    let error = refused(&f.shift("s355j216", None));
    assert_eq!(
        told(&error),
        (
            says,
            None,
            Some("feature"),
            Some("name a feature by its ID, as the document holds it"),
            vec![]
        )
    );
    let error = refused(&f.shift("h0000002", Some("s355j216")));
    assert_eq!(
        told(&error),
        (
            says,
            None,
            Some("before"),
            Some("name a feature by its ID, or give null to move it to the end"),
            vec![]
        )
    );
    for suppressed in [true, false] {
        let suppress = f
            .sessions
            .suppress_feature(&f.id, revision, id("s355j216"), suppressed);
        assert_eq!(told(&refused(&answer(suppress))).0, says);
    }
    let ball = r#"{"type": "sphere", "name": "Ball", "position": [0, 0, 50], "radius": 5}"#;
    let error = refused(&f.add_before(ball, "s355j216"));
    assert_eq!(
        told(&error),
        (
            says,
            None,
            Some("before"),
            Some("name a feature by its ID, or give null to add at the end"),
            vec![]
        )
    );
    assert_eq!((f.text(), f.revision()), (text, revision));
}

// `remove_feature` and `move_feature`: a body's material goes with the body's start.

/// The box and the pad, the pad as `pad` writes it, or without its base where it has none.
fn pad_alone(part: Option<&str>, held: &str) -> String {
    let pad = PADDED.replace(r#""base": "k7f2qx3m", "#, "").replace(
        r#""reversed": false}}"#,
        &format!(r#""reversed": false}}{held}}}"#),
    );
    let part = part.map_or(String::new(), |p| format!(r#""material": "{p}", "#));
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{STEEL}, {ALUMINIUM}], {part}"features": [{pad}]}}"#
    )
}

/// The box as the document holds it in [`padded`], holding the steel, on one line.
fn held_box() -> String {
    let held = document::read(padded(None, r#", "material": "s355j216""#).as_bytes()).unwrap();
    let held = command::wire::Json::feature(&held.features[0]);
    write(&held, Layout::OneLine).unwrap()
}

#[test]
fn a_material_goes_to_the_feature_its_body_starts_at_once_its_start_is_removed() {
    // Whether or not the part has one, the same one too: the body's own stays the body's.
    for part in [None, Some("a6082t05"), Some("s355j216")] {
        let steel = r#", "material": "s355j216""#;
        let f = opened(&padded(part, steel));
        let base = f.begin();
        let before = canonical(&padded(part, steel));
        let removed = f.remove("k7f2qx3m").result.unwrap();
        assert_eq!(
            wired(&removed),
            format!(
                r#"{{"feature": {}, "material": null, "index": 0, "rewired": [{{"feature": "h0000002", "field": "base", "from": "k7f2qx3m", "to": null}}], "material_moved": {{"material": "s355j216", "from": "k7f2qx3m", "to": "h0000002"}}, "changed": true, "commit": null}}"#,
                held_box()
            )
        );
        assert_eq!(f.text(), canonical(&pad_alone(part, steel)));
        // A reviewer sees it as the pad's field given.
        let diffed = answer(f.sessions.diff(&f.id, Some(Named::Revision(base)), None))
            .result
            .unwrap();
        assert!(diffed.materials.is_empty());
        let changes: Vec<String> = diffed.changes.iter().map(wired).collect();
        assert!(
            changes.contains(
                &r#"{"feature": "h0000002", "name": "Rib", "field": "material", "before": null, "after": "s355j216"}"#
                    .to_owned()
            ),
            "{changes:?}"
        );

        // The way back the answer's words give, a step at a time, byte for byte: the box
        // without its fingerprint, before the sketch; the pad's material taken off; and its
        // base set.
        let gone = removed.item.feature().unwrap().clone();
        let bare = document::write_feature(&document::Feature {
            fingerprint: None,
            ..gone
        })
        .unwrap();
        let added = f.add_before(&bare, "s0000001").result.unwrap();
        assert!(added.rewired.is_empty() && added.materials.is_empty());
        // The pad can't take its base back while it holds the material.
        let error = refused(&f.set("h0000002", "base", r#""k7f2qx3m""#));
        assert_eq!(error.parameter(), Some("material"));
        f.set("h0000002", "material", "null").result.unwrap();
        f.set("h0000002", "base", r#""k7f2qx3m""#).result.unwrap();
        assert_eq!(f.text(), before);
        // Or undone, in one step.
        f.remove("k7f2qx3m").result.unwrap();
        answer(f.sessions.undo(&f.id, f.revision(), None))
            .result
            .unwrap();
        assert_eq!(f.text(), before);
    }
}

#[test]
fn a_removal_that_moves_a_material_asks_the_kernel_for_nothing_the_removal_didnt() {
    // The pad alone, of the steel or not, is one build: the moved material's no reach.
    let calls = |held: &str, went: Option<MaterialMoved>| {
        let f = opened(&padded(None, held));
        let removed = f.remove("k7f2qx3m").result.unwrap();
        assert_eq!(removed.material_moved, went);
        let commit = removed.commit.unwrap();
        assert!(commit.written);
        // By hand: the one solid left, its base gone, is measured again.
        assert_eq!(commit.refingerprinted, [id("h0000002")]);
        // The file: the sketch, and the pad with the material and its new fingerprint.
        let mut saved = document::read(&std::fs::read(f.path()).unwrap()).unwrap();
        assert!(saved.features[1].fingerprint.take().is_some());
        assert_eq!(
            document::write(&saved).unwrap(),
            canonical(&pad_alone(None, held))
        );
        f.kernel.calls().len()
    };
    let steel = MaterialMoved {
        material: MaterialId::new("s355j216").unwrap(),
        from: id("k7f2qx3m"),
        to: id("h0000002"),
    };
    assert_eq!(
        calls(r#", "material": "s355j216""#, Some(steel)),
        calls("", None)
    );
}

#[test]
fn a_removed_feature_that_starts_no_body_moves_no_material() {
    // The middle one of three pads: the third takes its base, and the steel stays on the first.
    let f = opened(&pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
        ("h0000003", Some("h0000002"), false),
    ]));
    f.begin();
    let removed = f.remove("h0000002").result.unwrap();
    assert_eq!((removed.rewired.len(), removed.material_moved), (1, None));
    assert_eq!(
        f.text(),
        canonical(&pads(&[
            ("h0000001", None, true),
            ("h0000003", Some("h0000001"), false),
        ]))
    );
}

/// A document of the triangle's sketch, then `pads` of it, each an ID, its base, and whether
/// it holds the steel.
fn pads(pads: &[(&str, Option<&str>, bool)]) -> String {
    let (sketch, _) = PADDED.split_once(r#", {"id": "h0000002""#).unwrap();
    let pads: Vec<String> = pads
        .iter()
        .map(|(id, base, held)| {
            let base = base.map_or(String::new(), |b| format!(r#""base": "{b}", "#));
            let held = if *held { r#", "material": "s355j216""# } else { "" };
            format!(
                r#"{{"id": "{id}", "type": "pad", "v": 1, "name": "P", {base}"sketch": "s0000001", "extent": {{"type": "one_side", "length": 5, "reversed": false}}{held}}}"#
            )
        })
        .collect();
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{STEEL}], "features": [{sketch}, {}]}}"#,
        pads.join(", ")
    )
}

/// `text` as the document writes it.
fn canonical(text: &str) -> String {
    document::write(&document::read(text.as_bytes()).unwrap()).unwrap()
}

#[test]
fn a_material_goes_to_the_feature_its_body_starts_at_after_a_move_and_comes_back() {
    // Three pads in one chain, the first holding its body's steel.
    let chain = pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
        ("h0000003", Some("h0000002"), false),
    ]);
    // The holder moved to the end, the second starting the body; and the third moved before
    // the holder, starting it. Each move's own chain after it, by hand, and the move back.
    for (moving, before, start, want, back) in [
        (
            "h0000001",
            None,
            "h0000002",
            pads(&[
                ("h0000002", None, true),
                ("h0000003", Some("h0000002"), false),
                ("h0000001", Some("h0000003"), false),
            ]),
            Some("h0000002"),
        ),
        (
            "h0000003",
            Some("h0000001"),
            "h0000003",
            pads(&[
                ("h0000003", None, true),
                ("h0000001", Some("h0000003"), false),
                ("h0000002", Some("h0000001"), false),
            ]),
            None,
        ),
    ] {
        let f = opened(&chain);
        f.begin();
        let moved = f.shift(moving, before).result.unwrap();
        let goes = |from: &str, to: &str| {
            Some(MaterialMoved {
                material: document::read(chain.as_bytes()).unwrap().materials[0]
                    .id
                    .clone(),
                from: id(from),
                to: id(to),
            })
        };
        assert_eq!(moved.material_moved, goes("h0000001", start));
        assert_eq!(f.text(), canonical(&want));
        let moved = f.shift(moving, back).result.unwrap();
        assert_eq!(moved.material_moved, goes(start, "h0000001"));
        assert_eq!(f.text(), canonical(&chain));
    }
    // On the wire, after what was rewired.
    let f = opened(&pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
    ]));
    f.begin();
    assert_eq!(
        wired(&f.shift("h0000001", None).result.unwrap()),
        r#"{"feature": "h0000001", "from": 1, "to": 2, "rewired": [{"feature": "h0000002", "field": "base", "from": "h0000001", "to": null}, {"feature": "h0000001", "field": "base", "from": null, "to": "h0000002"}], "material_moved": {"material": "s355j216", "from": "h0000001", "to": "h0000002"}, "changed": true, "commit": null}"#
    );
}

#[test]
fn a_move_the_gate_refuses_moves_no_material() {
    // The second pad suppressed, a pocket on it: the first moved to the end leaves nothing
    // unsuppressed under the pocket, material or none.
    let chain = pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
    ]);
    let head = chain.strip_suffix("}]}").unwrap();
    let f = opened(&format!(
        r#"{head}, "suppressed": true}}, {{"id": "q0000001", "type": "pocket", "v": 1, "name": "Q", "base": "h0000002", "sketch": "s0000001", "extent": {{"type": "through_all", "reversed": false}}}}]}}"#
    ));
    f.begin();
    let before = (f.text(), f.revision());
    let error = refused(&f.shift("h0000001", None));
    assert_eq!(
        (error.feature(), error.parameter()),
        (Some("q0000001"), Some("base"))
    );
    assert_eq!((f.text(), f.revision()), before);
}

#[test]
fn a_move_that_leaves_a_bodys_start_where_it_was_keeps_its_material() {
    let f = opened(&pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
        ("h0000003", Some("h0000002"), false),
    ]));
    f.begin();
    let moved = f.shift("h0000003", Some("h0000002")).result.unwrap();
    assert!(moved.changed);
    assert_eq!(moved.material_moved, None);
    let want = pads(&[
        ("h0000001", None, true),
        ("h0000003", Some("h0000001"), false),
        ("h0000002", Some("h0000003"), false),
    ]);
    assert_eq!(f.text(), canonical(&want));
    // And one whose start holds none moves as before.
    let f = opened(&pads(&[
        ("h0000001", None, false),
        ("h0000002", Some("h0000001"), false),
    ]));
    f.begin();
    let moved = f.shift("h0000001", None).result.unwrap();
    assert!(moved.changed);
    assert_eq!(moved.material_moved, None);
    let want = pads(&[
        ("h0000002", None, false),
        ("h0000001", Some("h0000002"), false),
    ]);
    assert_eq!(f.text(), canonical(&want));
}

#[test]
fn a_feature_holding_a_material_nothing_builds_on_is_removed_with_it_in_the_answer() {
    let f = opened(&one_line(&[STEEL], None, r#", "material": "s355j216""#));
    f.begin();
    let removed = f.remove("k7f2qx3m").result.unwrap();
    let gone = removed.item.feature().unwrap();
    assert_eq!(
        gone.material.as_ref().map(ToString::to_string),
        Some("s355j216".to_owned())
    );
    assert!(removed.rewired.is_empty());
    assert_eq!(removed.material_moved, None);
    let left = document::read(f.text().as_bytes()).unwrap();
    // Its material stays in the document, named by nothing.
    assert_eq!((left.features.len(), left.materials.len()), (0, 1));
    // And one that holds none is removed from under the pad as before, the pad's body then of
    // the part's.
    let f = opened(&padded(Some("a6082t05"), ""));
    f.begin();
    let removed = f.remove("k7f2qx3m").result.unwrap();
    let rewired: Vec<(&FeatureId, &str, Option<&FeatureId>)> = removed
        .rewired
        .iter()
        .map(|r| (&r.feature, r.field, r.to.as_ref()))
        .collect();
    assert_eq!(rewired, [(&id("h0000002"), "base", None)]);
    assert_eq!(removed.material_moved, None);
    assert_eq!(f.text(), canonical(&pad_alone(Some("a6082t05"), "")));
}

// `materials`: the bodies an edit changed without naming a material.

/// Two pads, `b0000001` holding `first` and `p0000001` holding `second`, in a part of `part`:
/// each of a body of its own, or the second on the first where `on`.
fn two(part: Option<&str>, first: Option<&str>, second: Option<&str>, on: bool) -> String {
    let (sketch, _) = PADDED.split_once(r#", {"id": "h0000002""#).unwrap();
    let pad = |id: &str, name: &str, base: &str, held: Option<&str>| {
        let held = held.map_or(String::new(), |m| format!(r#", "material": "{m}""#));
        format!(
            r#"{{"id": "{id}", "type": "pad", "v": 1, "name": "{name}", {base}"sketch": "s0000001", "extent": {{"type": "one_side", "length": 5, "reversed": false}}{held}}}"#
        )
    };
    let base = if on { r#""base": "b0000001", "# } else { "" };
    let part = part.map_or(String::new(), |p| format!(r#""material": "{p}", "#));
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{STEEL}, {ALUMINIUM}], {part}"features": [{sketch}, {}, {}]}}"#,
        pad("b0000001", "Plate", "", first),
        pad("p0000001", "Post", base, second)
    )
}

/// The case the coordinator asked of (Fable, 2026-12-25): the post holds the steel, and is
/// given the plate as its `base`, whose body holds `plate`, in a part of `part`. Refused, the
/// document as it was; then its advice, a step at a time, each answer saying what went.
#[track_caller]
fn joined(part: Option<&str>, plate: Option<&str>, holds: &str, listed: &str) {
    let f = opened(&two(part, plate, Some("s355j216"), false));
    f.begin();
    let (text, revision) = (f.text(), f.revision());
    let error = refused(&f.set("p0000001", "base", r#""b0000001""#));
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(
        told(&error),
        (
            "p0000001 builds on b0000001, where its body starts, and a body's material is set there",
            Some("p0000001"),
            Some("material"),
            Some(
                format!(
                    "take p0000001's material out (set_field, null); the body's material is set on b0000001, which holds {holds}"
                )
                .as_str()
            ),
            vec![]
        )
    );
    assert_eq!((f.text(), f.revision()), (text, revision));
    let out = f.set("p0000001", "material", "null").result.unwrap();
    assert_eq!(
        wired(&out),
        r#"{"feature": "p0000001", "field": "material", "before": "s355j216", "after": null, "materials": [], "changed": true, "commit": null}"#
    );
    assert_eq!(f.text(), canonical(&two(part, plate, None, false)));
    let on = f.set("p0000001", "base", r#""b0000001""#).result.unwrap();
    assert_eq!(
        wired(&on),
        format!(
            r#"{{"feature": "p0000001", "field": "base", "before": null, "after": "b0000001", "materials": [{listed}], "changed": true, "commit": null}}"#
        )
    );
    assert_eq!(f.text(), canonical(&two(part, plate, None, true)));
}

#[test]
fn a_body_joined_to_another_loses_its_own_material_only_as_an_answer_says() {
    // Joined to one of aluminium: from none, its own just taken out, to the aluminium.
    joined(
        None,
        Some("a6082t05"),
        r#"a6082t05 "EN AW-6082-T6""#,
        r#"{"feature": "p0000001", "from": null, "to": "a6082t05"}"#,
    );
    // To one that holds none, in a part of aluminium: the part's before and after.
    joined(Some("a6082t05"), None, "none", "");
    // And where nothing but the post had any.
    joined(None, None, "none", "");
    // The part's before, and the plate's own after.
    joined(
        Some("s355j216"),
        Some("a6082t05"),
        r#"a6082t05 "EN AW-6082-T6""#,
        r#"{"feature": "p0000001", "from": "s355j216", "to": "a6082t05"}"#,
    );
}

#[test]
fn a_body_cut_loose_from_its_start_is_listed_with_the_material_it_has_now() {
    for (part, listed) in [
        (
            None,
            r#"{"feature": "p0000001", "from": "s355j216", "to": null}"#,
        ),
        (
            Some("a6082t05"),
            r#"{"feature": "p0000001", "from": "s355j216", "to": "a6082t05"}"#,
        ),
        // The part's is the same: nothing changed.
        (Some("s355j216"), ""),
    ] {
        let f = opened(&two(part, Some("s355j216"), None, true));
        f.begin();
        let set = f.set("p0000001", "base", "null").result.unwrap();
        assert_eq!(
            wired(&set),
            format!(
                r#"{{"feature": "p0000001", "field": "base", "before": "b0000001", "after": null, "materials": [{listed}], "changed": true, "commit": null}}"#
            )
        );
    }
}

#[test]
fn each_answer_that_says_something_of_a_material_holds_to_the_schema_an_agent_is_given() {
    let holds = |command: &str, text: &str| {
        let schema = snapshot_value(command).unwrap();
        let validator = jsonschema::validator_for(&schema["result"]).unwrap();
        let value: serde_json::Value = serde_json::from_str(text).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&value)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{command}: {errors:?} of {text}");
        // And to it alone: with a key it hasn't, it's refused.
        let extra = text.replacen('{', r#"{"extra": null, "#, 1);
        let extra: serde_json::Value = serde_json::from_str(&extra).unwrap();
        assert!(!validator.is_valid(&extra), "{command}");
    };
    // The post on the plate, whose body holds the steel, in a part of aluminium: cut loose,
    // it's listed; the part set to none; the plate, a start with nothing on it, taken out
    // with its steel; and a material nothing names, the values it held in the answer.
    let f = opened(&two(Some("a6082t05"), Some("s355j216"), None, true));
    f.begin();
    let set = f.set("p0000001", "base", "null").result.unwrap();
    assert_eq!(set.materials.len(), 1);
    holds("set_field", &wired(&set));
    let set = f.set_part("material", "null").result.unwrap();
    assert_eq!(set.of, command::FieldOf::Part);
    holds("set_field", &wired(&set));
    holds(
        "set_field",
        &wired(&f.set("s355j216", "density", "1").result.unwrap()),
    );
    let removed = f.remove("b0000001").result.unwrap();
    assert!(removed.item.feature().is_some());
    holds("remove_feature", &wired(&removed));
    let removed = f.remove("s355j216").result.unwrap();
    assert!(removed.item.feature().is_none());
    holds("remove_feature", &wired(&removed));
    // A start moved past its consumer, and one removed from under it: each says where its
    // material went.
    let chain = pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
    ]);
    let f = opened(&chain);
    f.begin();
    let moved = f.shift("h0000001", None).result.unwrap();
    assert!(moved.material_moved.is_some());
    holds("move_feature", &wired(&moved));
    let removed = f.remove("h0000002").result.unwrap();
    assert!(removed.material_moved.is_some());
    holds("remove_feature", &wired(&removed));
}

#[test]
fn a_boolean_inserted_on_another_body_lists_the_body_it_starts_elsewhere() {
    // The post on the plate of aluminium, and a block of steel before them: a union of the
    // block and the plate, or a cut of the block with it, inserted before the post, starts the
    // post's body at the block.
    let text = two(None, Some("a6082t05"), None, true);
    let (head, rest) = text.split_once(r#""features": ["#).unwrap();
    let block = r#"{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10, "material": "s355j216"}"#;
    let f = opened(&format!(r#"{head}"features": [{block}, {rest}"#));
    f.begin();
    let boolean = |of: &str, base: &str, tool: &str| {
        format!(
            r#"{{"id": "w0000001", "type": "{of}", "name": "Both", "base": "{base}", "tool": "{tool}"}}"#
        )
    };
    let schema = snapshot_value("add_feature").unwrap();
    let validator = jsonschema::validator_for(&schema["result"]).unwrap();
    // The union drops the plate's aluminium, which `check` warns of too; the cut keeps none of
    // the plate, so its answer is all there is to say what the post's body is of now.
    for (of, dropped) in [("fuse", 1), ("cut", 0)] {
        let added = f
            .add_before(&boolean(of, "k7f2qx3m", "b0000001"), "p0000001")
            .result
            .unwrap();
        assert_eq!(
            wired(&added),
            format!(
                r#"{{"feature": {{"id": "w0000001", "type": "{of}", "v": 1, "name": "Both", "base": "k7f2qx3m", "tool": "b0000001"}}, "index": 3, "rewired": [{{"feature": "p0000001", "field": "base", "from": "b0000001", "to": "w0000001"}}], "materials": [{{"feature": "p0000001", "from": "a6082t05", "to": "s355j216"}}], "changed": true, "commit": null}}"#
            )
        );
        assert!(validator.is_valid(&serde_json::from_str(&wired(&added)).unwrap()));
        let checked = answer(
            f.sessions
                .check(&f.id, CheckModel::Current { fresh: false }),
        )
        .result
        .unwrap();
        assert_eq!(checked.problems.total(), 0, "{:?}", checked.problems);
        let warnings = checked.warnings.listed().iter();
        assert_eq!(
            warnings
                .filter(|w| w.code() == WarningCode::ToolMaterialDropped)
                .count(),
            dropped,
            "{of}"
        );
        answer(f.sessions.undo(&f.id, f.revision(), None))
            .result
            .unwrap();
    }
    // The other way round the plate still starts it, and what's left at the end lists none: a
    // new body, of its base's.
    let union = |base: &str, tool: &str| boolean("fuse", base, tool);
    let added = f
        .add_before(&union("b0000001", "k7f2qx3m"), "p0000001")
        .result
        .unwrap();
    assert!(!added.rewired.is_empty() && added.materials.is_empty());
    answer(f.sessions.undo(&f.id, f.revision(), None))
        .result
        .unwrap();
    let added = f.add(&union("k7f2qx3m", "p0000001")).result.unwrap();
    assert!(added.rewired.is_empty() && added.materials.is_empty());
    // Its base set to the body it already takes as its tool is refused, as ever.
    let set = f.set("w0000001", "base", r#""p0000001""#);
    assert_eq!(refused(&set).parameter(), Some("tool"));
}
