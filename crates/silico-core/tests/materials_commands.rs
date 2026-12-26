//! QM.1's materials through the commands (docs/design/quantities-and-materials.md, sections
//! 3.5 and 6): `outline` printing them after the parameters, a line each in ID order, then
//! the part's, and a body's own beside the feature it starts at; `diff`'s `materials`,
//! between `parameters` and `changes`, each material added or removed and each key changed,
//! never one moved, the part's last; `text` and `version`; the edits that reach a feature's
//! `material` (`add_feature`, `set_field`), and `remove_feature` and `move_feature`, which
//! refuse to take one off its body until QM.2 moves it; and an edit of any of it asking the
//! kernel for nothing. Expected
//! values are written out by hand, from the files' own values.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, Named, ToWire, snapshot_value, write};
use silico_core::command::{self, CheckModel, Response, Revision, SessionId, Sessions, VERSION};
use silico_core::document::json::Node;
use silico_core::document::{self, Document, FeatureId, MaterialChange, diff, diff_materials};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};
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
    _dir: TempDir,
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
        _dir: dir,
        kernel,
        sessions,
        id,
    }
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

// `remove_feature` and `move_feature` (until QM.2).

#[test]
fn removing_the_feature_that_holds_a_bodys_material_is_refused_and_its_advice_is_taken() {
    // Whether or not the part has one, the same one too: what the text says of the body would
    // go.
    for part in [None, Some("a6082t05"), Some("s355j216")] {
        let f = opened(&padded(part, r#", "material": "s355j216""#));
        f.begin();
        let (before, revision) = (f.text(), f.revision());
        let error = refused(&f.remove("k7f2qx3m"));
        assert_eq!(
            (
                error.code(),
                error.feature(),
                error.parameter(),
                error.message(),
                error.suggestion()
            ),
            (
                ErrorCode::InvalidInput,
                Some("k7f2qx3m"),
                Some("feature"),
                "k7f2qx3m holds its body's material, s355j216 \"S355J2\", and without k7f2qx3m the body starts at h0000002, which has none, so removing k7f2qx3m would drop it",
                Some(
                    "take k7f2qx3m's material out (set_field, null), then remove k7f2qx3m; to keep the material, set h0000002's material to s355j216 after"
                )
            )
        );
        assert!(error.elements().is_empty() && error.candidates().is_empty());
        assert_eq!((f.text(), f.revision()), (before, revision));
        // Its advice, each step taken: the document without the box, the pad starting the
        // body and holding its material.
        f.set("k7f2qx3m", "material", "null").result.unwrap();
        let removed = f.remove("k7f2qx3m").result.unwrap();
        assert_eq!(removed.feature.material, None);
        f.set("h0000002", "material", r#""s355j216""#)
            .result
            .unwrap();
        let pad = PADDED.replace(r#""base": "k7f2qx3m", "#, "").replace(
            r#""reversed": false}}"#,
            r#""reversed": false}, "material": "s355j216"}"#,
        );
        let part = part.map_or(String::new(), |p| format!(r#""material": "{p}", "#));
        let want = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{STEEL}, {ALUMINIUM}], {part}"features": [{pad}]}}"#
        );
        let want = document::read(want.as_bytes()).unwrap();
        assert_eq!(f.text(), document::write(&want).unwrap());
    }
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
fn a_move_that_starts_a_body_at_another_feature_is_refused_and_its_advice_is_taken() {
    // Three pads in one chain, the first holding its body's steel.
    let chain = pads(&[
        ("h0000001", None, true),
        ("h0000002", Some("h0000001"), false),
        ("h0000003", Some("h0000002"), false),
    ]);
    // The holder moved to the end, the second starting the body; and the third moved before
    // the holder, starting it. Each move's own chain after it, by hand.
    for (moving, before, start, want) in [
        (
            "h0000001",
            None,
            "h0000002",
            pads(&[
                ("h0000002", None, true),
                ("h0000003", Some("h0000002"), false),
                ("h0000001", Some("h0000003"), false),
            ]),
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
        ),
    ] {
        let f = opened(&chain);
        f.begin();
        let (text, revision) = (f.text(), f.revision());
        let error = refused(&f.shift(moving, before));
        assert_eq!(
            (error.code(), error.feature(), error.parameter()),
            (ErrorCode::InvalidInput, Some(moving), Some("before"))
        );
        assert_eq!(
            error.message(),
            format!(
                "h0000001 holds its body's material, s355j216 \"S355J2\", and once {moving} moves there the body starts at {start}, where its material goes"
            )
        );
        assert_eq!(
            error.suggestion(),
            Some(
                format!(
                    "take h0000001's material out (set_field, null), then move {moving}; to keep the material, set {start}'s material to s355j216 after"
                )
                .as_str()
            )
        );
        assert_eq!((f.text(), f.revision()), (text, revision));
        // Its advice, each step taken.
        f.set("h0000001", "material", "null").result.unwrap();
        assert!(f.shift(moving, before).result.unwrap().changed);
        f.set(start, "material", r#""s355j216""#).result.unwrap();
        assert_eq!(f.text(), canonical(&want));
    }
}

#[test]
fn a_move_the_gate_refuses_for_more_than_its_material_is_refused_for_that_first() {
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
    assert!(
        f.shift("h0000003", Some("h0000002"))
            .result
            .unwrap()
            .changed
    );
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
    assert!(f.shift("h0000001", None).result.unwrap().changed);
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
    assert_eq!(
        removed.feature.material.as_ref().map(ToString::to_string),
        Some("s355j216".to_owned())
    );
    assert!(removed.rewired.is_empty());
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
}
