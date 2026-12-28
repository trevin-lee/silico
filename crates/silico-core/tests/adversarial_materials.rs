//! Hostile inputs for QM.1's and QM.2's materials (docs/design/quantities-and-materials.md,
//! sections 3, 5, and 6): their reader, writer, and undo; their gate; `outline` and `diff`;
//! and the edits that set, remove, and move one. Each expected value comes from outside the
//! code under test: the design's ranges and its order of a diff, re-implemented here, and
//! decimals worked by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use silico_core::cache::Cache;
use silico_core::command::{Revision, SessionId, Sessions, outline};
use silico_core::document::chain::{self, MaterialMoved};
use silico_core::document::json::{self, MAX_DOCUMENT_LEN, Plain};
use silico_core::document::undo::{After, Prepared, UNDO_BYTES, UndoStack};
use silico_core::document::{
    Checked, Density, Document, Expansion, ItemId, Material, MaterialChange, MaterialId,
    Proportion, Stress, diff_materials, read, validate, write,
};
use silico_core::fake::FakeKernel;
use silico_core::{Error, ErrorCode};
use tempfile::TempDir;

use crate::sessions::{answer, id};
use crate::within::within;

/// A document on one line of `materials` and one box, `held` at its end.
fn document_with(materials: &[String], held: &str) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], "features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10{held}}}]}}"#,
        materials.join(", ")
    )
}

fn doc(materials: &[String]) -> Document {
    read(document_with(materials, "").as_bytes()).unwrap()
}

/// A steel holding `value` at `key`.
fn steel(key: &str, value: &str) -> String {
    format!(r#"{{"id": "s355j216", "name": "S355J2", "{key}": {value}}}"#)
}

fn bare(of: &str) -> Material {
    Material {
        id: MaterialId::new(of).unwrap(),
        name: "M".to_owned(),
        density: None,
        elastic_modulus: None,
        poisson_ratio: None,
        thermal_expansion: None,
        yield_strength: None,
        tensile_strength: None,
        shear_strength: None,
        source: None,
        library: None,
        note: None,
    }
}

fn config(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x3e11_7a2a),
        ..ProptestConfig::default()
    }
}

// ------------------------------------------------------------------ numbers as text

#[test]
fn a_number_a_megabyte_long_is_read_to_its_own_value_or_refused_at_forty_characters() {
    // 7850 with a million zeros after its point, and before its digits an exponent undoes.
    let zeros = "0".repeat(1_000_000);
    for text in [
        format!("7850.{zeros}"),
        format!("7850{zeros}e-1000000"),
        format!("0.{zeros}785e1000004"),
    ] {
        let document = doc(&[steel("density", &text)]);
        assert_eq!(
            document.materials[0].density,
            Some(Density::from_millionths(7_850_000_000))
        );
    }
    // A millionth of a millionth past it: too precise, said short.
    let error = read(document_with(&[steel("density", &format!("7850.{zeros}1"))], "").as_bytes())
        .unwrap_err();
    assert_eq!(error.parameter(), Some("materials.s355j216.density"));
    let message = error.message();
    assert!(
        message.starts_with(&format!(
            "materials.s355j216.density 7850.{}… has more than 6 decimals",
            "0".repeat(35)
        )),
        "{} bytes",
        message.len()
    );
    assert!(message.len() < 200);
}

#[test]
fn an_exponent_past_any_integer_is_out_of_range_or_too_precise_never_wrapped() {
    const RANGE: &str = "must be above 0 and at most 10000000 MPa, got";
    const PRECISE: &str = "has more than 6 decimals";
    let path = "materials.s355j216.elastic_modulus";
    for (value, says) in [
        ("1e99999999999999999999999999", RANGE),
        ("1e9223372036854775807", RANGE),
        ("-1e9223372036854775807", RANGE),
        ("1e-9223372036854775808", PRECISE),
        ("1e-99999999999999999999999999", PRECISE),
        // The largest any quantity holds, and past it, in megapascals' millionths.
        ("9223372036854.775807", RANGE),
        ("9223372036854.775808", RANGE),
        ("-9223372036854.775808", RANGE),
    ] {
        let text = document_with(&[steel("elastic_modulus", value)], "");
        // The reader's, or the gate's of one a quantity holds: said alike.
        let error = match read(text.as_bytes()) {
            Err(error) => error,
            Ok(document) => {
                let invalid = validate(&document).unwrap_err();
                assert_eq!(invalid.total(), 1, "{value}");
                invalid.errors()[0].clone()
            }
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{value}");
        assert_eq!(error.parameter(), Some(path), "{value}");
        let want = if says == RANGE {
            format!("{path} {RANGE} {value}")
        } else {
            format!("{path} {value} {PRECISE}")
        };
        assert!(error.message().starts_with(&want), "{value}: {error:?}");
    }
    // A zero under any exponent is a zero, which an expansion may be.
    let document = doc(&[steel("thermal_expansion", "0e99999999999999999999")]);
    assert_eq!(
        document.materials[0].thermal_expansion,
        Some(Expansion::from_millionths(0))
    );
}

// ------------------------------------------------------------------ the text's shape

#[test]
fn a_key_a_block_or_the_parts_material_given_twice_is_refused_by_the_reader() {
    let twice = r#"{"id": "s355j216", "name": "S355J2", "density": 7850, "density": 7850}"#;
    for text in [
        document_with(&[twice.to_owned()], ""),
        document_with(&[], "").replace(r#""materials": []"#, r#""materials": [], "materials": []"#),
        document_with(&[], "").replace(
            r#""materials": []"#,
            r#""material": "s355j216", "material": "s355j216""#,
        ),
        document_with(&[], r#", "material": "s355j216", "material": "s355j216""#),
    ] {
        let error = read(text.as_bytes()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}");
        assert!(error.message().contains("material") || error.message().contains("density"));
        assert!(error.message().contains("twice"), "{error:?}");
    }
}

#[test]
fn a_material_named_past_every_limit_is_refused_in_a_short_message() {
    // A megabyte of name, in the two places a message shows one.
    let long = "n".repeat(1_000_000);
    let materials = [
        format!(r#"{{"id": "s355j216", "name": "{long}"}}"#),
        format!(r#"{{"id": "s355j216", "name": "{long}"}}"#),
    ];
    let text = document_with(&materials, r#", "material": "zzzzzzzz""#);
    let invalid = validate(&read(text.as_bytes()).unwrap()).unwrap_err();
    // Each name too long, the second's ID the first's, and the box's material no material's.
    assert_eq!(invalid.total(), 4);
    for error in invalid.errors() {
        assert!(error.message().len() < 200, "{}", error.message().len());
        assert!(error.suggestion().unwrap().len() < 200);
    }
}

// ------------------------------------------------------------------ many of them

#[test]
fn ten_thousand_materials_are_read_written_and_refused_for_their_count_alone() {
    let lines: Vec<String> = (0..10_000)
        .map(|n| format!(r#"{{"id": "m{n:07}", "name": "", "density": 0}}"#))
        .collect();
    let mut document = doc(&lines);
    assert_eq!(document.materials.len(), 10_000);
    let text = write(&document).unwrap();
    document.materials.reverse();
    assert_eq!(write(&document).unwrap(), text);
    let invalid = validate(&document).unwrap_err();
    assert_eq!(invalid.total(), 1);
    assert_eq!(invalid.errors()[0].parameter(), Some("materials"));
}

#[test]
fn a_long_chain_with_a_material_on_every_feature_is_refused_at_each_promptly() {
    // A box, then 20,000 fuses down one chain, each with a tool of its own and a material no
    // material has: two refusals a fuse, each naming the chain's start. Walked to from each,
    // that start would cost 200 million steps.
    let n = 20_000;
    let mut features = vec![
        r#"{"id": "a0000000", "type": "box", "v": 1, "name": "N", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}"#
            .to_owned(),
    ];
    let mut base = "a0000000".to_owned();
    for i in 0..n {
        features.push(format!(
            r#"{{"id": "t{i:07}", "type": "box", "v": 1, "name": "N", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}}"#
        ));
        features.push(format!(
            r#"{{"id": "f{i:07}", "type": "fuse", "v": 1, "name": "N", "base": "{base}", "tool": "t{i:07}", "material": "zzzzzzzz"}}"#
        ));
        base = format!("f{i:07}");
    }
    let materials: Vec<String> = (0..1000)
        .map(|n| format!(r#"{{"id": "m{n:07}", "name": "M"}}"#))
        .collect();
    let text = format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], "features": [{}]}}"#,
        materials.join(", "),
        features.join(", ")
    );
    let document = read(text.as_bytes()).unwrap();
    let invalid = within(Duration::from_secs(10), move || {
        validate(&document).unwrap_err()
    });
    assert_eq!(invalid.total(), 2 * n);
    assert!(invalid.errors()[0].message().contains("a0000000"));
}

#[test]
fn misplaced_materials_among_many_are_refused_promptly() {
    // A box holding the last of 200,000 materials, and 40,000 cuts of it, each with a material
    // of its own: looked for in the list from each, the box's would cost 8 billion comparisons.
    let (m, n) = (200_000, 40_000);
    let materials: Vec<String> = (0..m)
        .map(|i| format!(r#"{{"id": "m{i:07}", "name": "M"}}"#))
        .collect();
    let mut features = vec![format!(
        r#"{{"id": "a0000000", "type": "box", "v": 1, "name": "N", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1, "material": "m{:07}"}}"#,
        m - 1
    )];
    features.extend((0..n).map(|i| {
        format!(
            r#"{{"id": "f{i:07}", "type": "cut", "v": 1, "name": "N", "base": "a0000000", "tool": "zzzzzzzz", "material": "m0000000"}}"#
        )
    }));
    let text = format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], "features": [{}]}}"#,
        materials.join(", "),
        features.join(", ")
    );
    let document = read(text.as_bytes()).unwrap();
    let invalid = within(Duration::from_secs(10), move || {
        validate(&document).unwrap_err()
    });
    // The count of materials; then of the cuts, a tool nothing has (n), a base another cut has
    // used (n - 1), and a material misplaced (n).
    assert_eq!(invalid.total(), 3 * n);
    // Each misplaced one found the box's, by its name.
    let misplaced: Vec<&Error> = invalid
        .errors()
        .iter()
        .filter(|error| error.parameter() == Some("material"))
        .collect();
    assert!(misplaced.len() > 1);
    for error in misplaced {
        let suggestion = error.suggestion().unwrap();
        assert!(
            suggestion.ends_with(r#"which holds m0199999 "M""#),
            "{suggestion}"
        );
    }
}

#[test]
fn a_name_a_thousand_features_have_is_outlined_whole_once_and_cut_beside_each() {
    // A name of 65 bytes, one past the most, and one of 100,000, each beside a thousand boxes:
    // written whole at each, the second's outline would be 100 MB from a file of 250 kB, as
    // `git diff` would print it of a file the gate refuses.
    for bytes in [65, 100_000] {
        let long = "n".repeat(bytes);
        let mut document = doc(&[format!(r#"{{"id": "s355j216", "name": "{long}"}}"#)]);
        document.material = MaterialId::new("s355j216");
        document.features[0].material = MaterialId::new("s355j216");
        document.features = vec![document.features[0].clone(); 1000];
        let outlined = outline(&document);
        let lines: Vec<&str> = outlined.lines().collect();
        let cut = format!("material s355j216 \"{}\"…", "n".repeat(40));
        assert_eq!(lines[1], format!("  s355j216 \"{long}\""));
        assert_eq!(lines[2], cut);
        for line in &lines[3..1003] {
            assert!(line.ends_with(&format!("at (0, 0, 0), {cut}")), "{line}");
        }
        assert!(outlined.len() < bytes + 300_000, "{}", outlined.len());
    }
    // One of 64 is whole wherever it's shown.
    let most = "n".repeat(64);
    let mut document = doc(&[format!(r#"{{"id": "s355j216", "name": "{most}"}}"#)]);
    document.features[0].material = MaterialId::new("s355j216");
    let outlined = outline(&document);
    let line = outlined.lines().nth(2).unwrap();
    assert!(
        line.ends_with(&format!(", material s355j216 \"{most}\"")),
        "{line}"
    );
}

#[test]
fn a_document_whose_materials_take_it_to_the_limit_is_prepared_and_one_byte_more_is_refused() {
    let mut document = doc(&[steel("note", "\"\"")]);
    let empty = write(&document).unwrap().len();
    document.materials[0].note = Some("x".repeat(MAX_DOCUMENT_LEN - empty));
    let written = write(&document).unwrap();
    assert_eq!(written.len(), MAX_DOCUMENT_LEN);
    assert_eq!(Prepared::of(&document).unwrap().text(), written);
    document.materials[0].note = Some("x".repeat(MAX_DOCUMENT_LEN - empty + 1));
    assert_eq!(
        Prepared::of(&document).unwrap_err().message(),
        write(&document).unwrap_err().message(),
        "refused otherwise than write refuses it"
    );
}

// ---------------------------------------- any block: written, read back, gated, outlined

fn any_text() -> impl Strategy<Value = String> {
    prop_oneof![
        prop::collection::vec(any::<char>(), 0..12).prop_map(String::from_iter),
        prop::collection::vec(
            prop_oneof![
                Just('\n'),
                Just('\r'),
                Just('"'),
                Just('\\'),
                Just('\u{2028}'),
                Just('\u{202e}'),
                Just('\0'),
                Just('é'),
                Just(' '),
                Just(','),
            ],
            0..40
        )
        .prop_map(String::from_iter),
        prop_oneof![Just(63usize), Just(64), Just(65), Just(1000), Just(1001)]
            .prop_map(|n| "n".repeat(n)),
    ]
}

/// A number in units of its last decimal, drawn mostly at a range's ends: `edges`, one
/// either side of each, and any at all.
fn near(edges: [i64; 2]) -> impl Strategy<Value = Option<i64>> {
    prop_oneof![
        Just(None),
        (prop::sample::select(edges.to_vec()), -1i64..=1).prop_map(|(edge, by)| Some(edge + by)),
        (i64::MIN + 1..=i64::MAX).prop_map(Some),
    ]
}

/// One of a few IDs, so two often share one.
fn any_id() -> impl Strategy<Value = MaterialId> {
    prop::sample::select(vec!["00000000", "a6082t05", "s355j216", "zzzzzzzz"])
        .prop_map(|text| MaterialId::new(text).unwrap())
}

/// The design's ranges, in millionths (a Poisson's ratio's in billionths): each number's
/// least and greatest.
const DENSITY: [i64; 2] = [1, 100_000_000_000];
const MODULUS: [i64; 2] = [1, 10_000_000_000_000];
const RATIO: [i64; 2] = [-999_999_999, 499_999_999];
const EXPANSION: [i64; 2] = [-1_000_000_000, 1_000_000_000];
const STRENGTH: [i64; 2] = [1, 1_000_000_000_000];

fn any_material() -> impl Strategy<Value = Material> {
    (
        (any_id(), any_text()),
        (
            near(DENSITY),
            near(MODULUS),
            near(RATIO),
            near(EXPANSION),
            near(STRENGTH),
            near(STRENGTH),
            near(STRENGTH),
        ),
        (
            prop::option::of(any_text()),
            prop::option::of(any_text()),
            prop::option::of(any_text()),
        ),
    )
        .prop_map(
            |(
                (id, name),
                (density, modulus, ratio, expansion, yields, tensile, shear),
                (source, library, note),
            )| Material {
                id,
                name,
                density: density.map(Density::from_millionths),
                elastic_modulus: modulus.map(Stress::from_millionths),
                poisson_ratio: ratio.map(Proportion::from_billionths),
                thermal_expansion: expansion.map(Expansion::from_millionths),
                yield_strength: yields.map(Stress::from_millionths),
                tensile_strength: tensile.map(Stress::from_millionths),
                shear_strength: shear.map(Stress::from_millionths),
                source,
                library,
                note,
            },
        )
}

/// How many refusals section 5 gives `materials`: a number out of its range, a text empty or
/// too long, and an ID a material before has, each one.
fn expected_refusals(materials: &[Material]) -> u64 {
    let out = |value: Option<i64>, [least, greatest]: [i64; 2]| {
        value.is_some_and(|value| value < least || value > greatest)
    };
    let stress = |value: Option<Stress>, range| out(value.map(Stress::millionths), range);
    let text = |text: Option<&String>, most: usize| {
        text.is_some_and(|text| text.is_empty() || text.len() > most)
    };
    let mut seen = BTreeSet::new();
    materials
        .iter()
        .map(|m| {
            [
                !seen.insert(m.id.clone()),
                text(Some(&m.name), 64),
                out(m.density.map(Density::millionths), DENSITY),
                stress(m.elastic_modulus, MODULUS),
                out(m.poisson_ratio.map(Proportion::billionths), RATIO),
                out(m.thermal_expansion.map(Expansion::millionths), EXPANSION),
                stress(m.yield_strength, STRENGTH),
                stress(m.tensile_strength, STRENGTH),
                stress(m.shear_strength, STRENGTH),
                text(m.source.as_ref(), 1000),
                text(m.library.as_ref(), 1000),
                text(m.note.as_ref(), 1000),
            ]
            .into_iter()
            .map(u64::from)
            .sum::<u64>()
        })
        .sum()
}

proptest! {
    #![proptest_config(config(1500))]

    /// Any block and any part's, the gate's or not: written, read back as the same document,
    /// and written to the same bytes; prepared for undo as written; diffed against itself as
    /// nothing; outlined a line a material and one a text, so no text breaks a line; and
    /// refused by the gate for exactly what the design's ranges refuse.
    #[test]
    fn any_block_round_trips_outlines_and_is_refused_for_what_the_design_refuses(
        materials in prop::collection::vec(any_material(), 1..6),
        part in prop::option::of(any_id()),
    ) {
        let mut document = doc(&[]);
        document.materials = materials;
        document.material = part;
        let text = write(&document).unwrap();
        let back = read(text.as_bytes()).unwrap();
        prop_assert!(back.canonically_eq(&document), "{}", text);
        prop_assert_eq!(write(&back).unwrap(), text.clone());
        prop_assert_eq!(Prepared::of(&document).unwrap().text(), text.clone());
        prop_assert!(diff_materials(&document, &back).is_empty());
        let outlined = outline(&document);
        let block: Vec<&str> = outlined
            .lines()
            .take_while(|line| !line.starts_with("k7f2qx3m "))
            .collect();
        let texts: usize = document
            .materials
            .iter()
            .map(|m| [&m.source, &m.library, &m.note].into_iter().flatten().count())
            .sum();
        prop_assert_eq!(
            block.len(),
            1 + document.materials.len() + texts + usize::from(document.material.is_some()),
            "{}",
            outlined
        );
        let unknown = document
            .material
            .as_ref()
            .is_some_and(|part| document.materials.iter().all(|m| m.id != *part));
        let expected = expected_refusals(&document.materials) + u64::from(unknown);
        let refused = validate(&document).map_or_else(|invalid| invalid.total(), |()| 0);
        prop_assert_eq!(refused, expected, "{}", text);
        // Each names the material and the key, or the part's.
        if let Err(invalid) = validate(&document) {
            for error in invalid.errors() {
                let parameter = error.parameter().unwrap();
                prop_assert!(
                    parameter == "material" || parameter.matches('.').count() == 2,
                    "{}",
                    parameter
                );
                prop_assert!(error.suggestion().is_some());
            }
        }
    }
}

// --------------------------------------------------------- diff: the design's own order

/// The changes from `from` to `to`, each side a material's density and note by ID, as the
/// design has them: in the later side's ID order each added (its place there) or its keys
/// that changed; then each removed, in the earlier side's.
fn expected_diff(from: &Side, to: &Side) -> Vec<MaterialChange> {
    let place = |i: usize| Plain::Number(i.to_string());
    let change = |id: &str, field, before, after| MaterialChange {
        material: MaterialId::new(id),
        name: Some(Arc::from("M")),
        field,
        before,
        after,
    };
    let density =
        |value: Option<i64>| value.map_or(Plain::Null, |value| Plain::Number(value.to_string()));
    let note = |text: Option<&'static str>| {
        text.map_or(Plain::Null, |text| Plain::String(text.to_owned()))
    };
    let mut out = Vec::new();
    for (at, (id, &(is, says))) in to.iter().enumerate() {
        let Some(&(was, said)) = from.get(id) else {
            out.push(change(id, None, Plain::Null, place(at)));
            continue;
        };
        if was != is {
            out.push(change(id, Some("density"), density(was), density(is)));
        }
        if said != says {
            out.push(change(id, Some("note"), note(said), note(says)));
        }
    }
    for (at, id) in from.keys().enumerate() {
        if !to.contains_key(id) {
            out.push(change(id, None, place(at), Plain::Null));
        }
    }
    out
}

/// Each material's density, in whole kg/m³, and its note, by its ID, in ID order.
type Side = BTreeMap<String, (Option<i64>, Option<&'static str>)>;

fn side() -> impl Strategy<Value = Side> {
    prop::collection::btree_map(
        (0u8..8).prop_map(|n| format!("m000000{n}")),
        (
            prop::option::of(1i64..4),
            prop::option::of(prop_oneof![Just("x"), Just("y")]),
        ),
        0..8,
    )
}

/// `side`'s materials, held in the order `by` shuffles them into.
fn held(side: &Side, by: &[u16]) -> Vec<Material> {
    let mut list: Vec<(u16, Material)> = side
        .iter()
        .zip(by.iter().chain(std::iter::repeat(&0)))
        .map(|((id, &(density, note)), &order)| {
            (
                order,
                Material {
                    density: density.map(|d| Density::from_millionths(d * 1_000_000)),
                    note: note.map(str::to_owned),
                    ..bare(id)
                },
            )
        })
        .collect();
    list.sort_by_key(|(order, _)| *order);
    list.into_iter().map(|(_, material)| material).collect()
}

proptest! {
    #![proptest_config(config(2000))]

    #[test]
    fn diff_lists_each_materials_change_in_the_designs_order_whatever_order_theyre_held_in(
        from in side(),
        to in side(),
        first in prop::collection::vec(any::<u16>(), 8),
        second in prop::collection::vec(any::<u16>(), 8),
    ) {
        let mut a = doc(&[]);
        a.materials = held(&from, &first);
        let mut b = doc(&[]);
        b.materials = held(&to, &second);
        prop_assert_eq!(diff_materials(&a, &b), expected_diff(&from, &to));
    }
}

// ------------------------------------------------------------------ undo, any sequence

proptest! {
    #![proptest_config(config(300))]

    /// Any run of states, with and without a block and a part's material, each undone and
    /// redone byte for byte, the head shared or not.
    #[test]
    fn any_run_of_blocks_is_undone_and_redone_byte_for_byte(
        sides in prop::collection::vec((side(), prop::option::of(any_id())), 1..10),
    ) {
        let texts: Vec<String> = sides
            .into_iter()
            .map(|(side, part)| {
                let mut document = doc(&[]);
                document.materials = held(&side, &[]);
                document.material = part;
                write(&document).unwrap()
            })
            .collect();
        let mut stack: UndoStack<u64> =
            UndoStack::new(Arc::new(texts[0].as_bytes().to_vec()), 0, UNDO_BYTES);
        let mut revision = 0u64;
        for text in &texts[1..] {
            revision += 1;
            let prepared = Prepared::of(&read(text.as_bytes()).unwrap()).unwrap();
            stack.edit(After::Canonical(prepared), revision);
        }
        for back in (0..texts.len() - 1).rev() {
            revision += 1;
            let restored = stack.undo(None, revision).unwrap();
            prop_assert_eq!(
                String::from_utf8(restored.text.to_vec()).unwrap(),
                texts[back].clone()
            );
        }
        for text in &texts[1..] {
            revision += 1;
            let restored = stack.redo(None, revision).unwrap();
            prop_assert_eq!(
                String::from_utf8(restored.text.to_vec()).unwrap(),
                text.clone()
            );
        }
    }
}

// --------------------------------------------------- a session's edits keep the block

struct Fixture {
    dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
}

impl Fixture {
    fn open(text: &str) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret");
        let sessions =
            Sessions::with_cache_opener(Arc::new(FakeKernel::new(2).unwrap()), move |c| {
                Cache::with_secret(c, &secret)
            });
        let path: &Path = &dir.path().join("a.silico");
        std::fs::write(path, text).unwrap();
        let id = answer(sessions.open(path, false)).session.unwrap().id;
        Fixture { dir, sessions, id }
    }

    fn text(&self) -> (String, Revision) {
        let response = answer(self.sessions.text(&self.id, None));
        (
            response.result.unwrap().text,
            response.session.unwrap().revision,
        )
    }

    fn disk(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("a.silico")).unwrap()
    }
}

#[test]
fn a_features_suppression_undo_save_and_format_keep_every_material_byte_for_byte() {
    // Held out of order and spelled its own way; the box holds one of its own.
    let given = document_with(
        &[
            r#"{"note": "a \"q\"\u2028", "density": 7.85e3, "name": "S355J2", "id": "s355j216"}"#
                .to_owned(),
            r#"{"id": "a6082t05", "name": "EN AW-6082-T6", "thermal_expansion": 23.0}"#.to_owned(),
        ],
        r#", "material": "s355j216""#,
    )
    .replace(r#""features""#, r#""material": "a6082t05", "features""#);
    let document = read(given.as_bytes()).unwrap();
    let written = write(&document).unwrap();
    Checked::new(document).unwrap();
    let head = written[..written.find("\"features\"").unwrap()].to_owned();
    let f = Fixture::open(&written);
    let (_, revision) = f.text();
    answer(f.sessions.begin(&f.id)).result.unwrap();
    answer(
        f.sessions
            .suppress_feature(&f.id, revision, id("k7f2qx3m"), true),
    )
    .result
    .unwrap();
    // Suppressed, the box still says what its body is made of.
    let (suppressed, revision) = f.text();
    assert!(suppressed.starts_with(&head));
    assert!(suppressed.contains(r#""suppressed": true"#));
    assert!(suppressed.contains(r#""height": 10, "material": "s355j216"}"#));
    answer(f.sessions.undo(&f.id, revision, None))
        .result
        .unwrap();
    let (undone, revision) = f.text();
    assert_eq!(undone, written);
    answer(f.sessions.redo(&f.id, revision, None))
        .result
        .unwrap();
    assert_eq!(f.text().0, suppressed);
    answer(f.sessions.commit(&f.id)).result.unwrap();
    assert_eq!(f.disk(), suppressed);
    answer(f.sessions.format(&f.id, None, true)).result.unwrap();
    assert!(f.disk().starts_with(&head));
    // A text whose lists are in another order is formatted into ID order.
    let f = Fixture::open(&given);
    answer(f.sessions.format(&f.id, None, true)).result.unwrap();
    assert!(f.disk().starts_with(&head), "{}", f.disk());
}

// ------------------------------------------------------- edits of a material (QM.2)

impl Fixture {
    /// A session of `text`, inside a transaction.
    fn begun(text: &str) -> Fixture {
        let f = Fixture::open(text);
        answer(f.sessions.begin(&f.id)).result.unwrap();
        f
    }

    /// The first refusal of `field`, of the feature or material `item` or of the part, set to
    /// `to`: the one there is, and the document as it was.
    fn refusal(&self, item: Option<&str>, field: &str, to: &str) -> Error {
        let before = self.text();
        let set = self.sessions.set_field(
            &self.id,
            before.1,
            item.map(|item| ItemId::from(id(item))),
            field.to_owned(),
            json::read(to.as_bytes()).unwrap(),
        );
        let problems = answer(set).result.unwrap_err();
        assert_eq!(problems.total(), 1, "{:?}", problems.errors());
        assert_eq!(self.text(), before);
        problems.errors()[0].clone()
    }
}

/// `words` as a message may have them: on one line, with nothing a terminal acts on, and no
/// longer than a person reads.
#[track_caller]
fn readable(words: &str) {
    assert!(words.chars().count() <= 400, "{} characters", words.len());
    assert!(
        !words
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202e}')),
        "{words:?}"
    );
}

#[test]
fn a_path_that_names_no_field_of_a_material_or_the_part_is_refused_in_a_short_message() {
    let f = Fixture::begun(&document_with(&[steel("density", "7850")], ""));
    let megabyte = "density".repeat(150_000);
    let nested = "materials.s355j216.density.".repeat(5_000);
    for field in [
        ".",
        "..",
        "density.",
        ".density",
        " density",
        "Density",
        "density\0",
        "material.",
        "materials.",
        "materials..density",
        "materials.s355j216.",
        "materials.s355j216..density",
        "materials.S355J216.density",
        "materials.0.density",
        "features.k7f2qx3m.material",
        "\u{202e}\u{2028}\n\"",
        &megabyte,
        &nested,
    ] {
        for item in [Some("s355j216"), None] {
            let error = f.refusal(item, field, "1");
            assert_eq!(
                (error.code(), error.feature(), error.parameter()),
                (ErrorCode::InvalidInput, None, Some("field")),
                "{field:?}"
            );
            readable(error.message());
            readable(error.suggestion().unwrap());
        }
    }
    // One the gate itself names, but of a material the document hasn't: no call that would be
    // refused is offered.
    let error = f.refusal(None, "materials.a6082t05.density", "1");
    assert!(!error.suggestion().unwrap().contains("a6082t05"));
    // And one it has: the call offered is taken.
    let error = f.refusal(None, "materials.s355j216.density", "1");
    assert_eq!(
        error.suggestion(),
        Some(
            "give feature \"s355j216\" and field \"density\": a material's key is set by the material's ID"
        )
    );
    let set = f.sessions.set_field(
        &f.id,
        f.text().1,
        MaterialId::new("s355j216").unwrap(),
        "density".to_owned(),
        json::read(b"1").unwrap(),
    );
    assert!(answer(set).result.unwrap().changed);
}

#[test]
fn a_value_no_material_holds_is_refused_at_its_key_and_changes_nothing() {
    let f = Fixture::begun(&document_with(&[steel("density", "7850")], ""));
    let long = format!("\"{}\"", "n".repeat(1_000_000));
    let deep = format!("{}1{}", "[".repeat(60), "]".repeat(60));
    for (field, to) in [
        ("density", "-1"),
        ("density", "0.00000001"),
        ("density", "1e-400"),
        ("density", "\"=7850\""),
        ("density", &long),
        ("density", &deep),
        ("poisson_ratio", "-1"),
        ("poisson_ratio", "1e999"),
        ("name", "\"\""),
        ("name", &long),
        ("note", &long),
        ("source", "{\"name\": \"S\"}"),
        ("library", "true"),
    ] {
        let error = f.refusal(Some("s355j216"), field, to);
        let path = format!("materials.s355j216.{field}");
        assert_eq!(
            (error.code(), error.feature(), error.parameter()),
            (ErrorCode::InvalidInput, None, Some(path.as_str())),
            "{field}: {error:?}"
        );
        readable(error.message());
    }
}

#[test]
fn a_material_with_a_hostile_name_is_shown_on_one_line_in_every_refusal_that_names_it() {
    // 64 bytes: a newline, a quote, a backslash, a line separator, and an override.
    let name = "a\n\"\\\u{2028}\u{202e}";
    let name = format!("{name}{}", "n".repeat(64 - name.len()));
    assert_eq!(name.len(), 64);
    let written = serde_json::to_string(&name).unwrap();
    let hostile = format!(r#"{{"id": "s355j216", "name": {written}}}"#);
    let text = document_with(&[hostile], r#", "material": "s355j216""#);
    let end = text.strip_suffix("]}").unwrap();
    let ball = |held: &str| {
        format!(
            r#"{end}, {{"id": "b0000001", "type": "sphere", "v": 1, "name": "B", "position": [0, 0, 0], "radius": 1}}, {{"id": "f0000001", "type": "fuse", "v": 1, "name": "F", "base": "k7f2qx3m", "tool": "b0000001"{held}}}]}}"#
        )
    };
    let f = Fixture::begun(&ball(""));
    // In use, so not removed.
    let (before, revision) = f.text();
    let steel = MaterialId::new("s355j216").unwrap();
    let problems = answer(f.sessions.remove_feature(&f.id, revision, steel))
        .result
        .unwrap_err();
    readable(problems.errors()[0].message());
    assert!(
        problems.errors()[0]
            .message()
            .starts_with("k7f2qx3m's material is s355j216 \"a")
    );
    // On a feature with a base, whose start's it is.
    let error = f.refusal(Some("f0000001"), "material", "\"s355j216\"");
    readable(error.suggestion().unwrap());
    assert!(
        error
            .suggestion()
            .unwrap()
            .contains("set on k7f2qx3m, which holds s355j216 \"a")
    );
    assert_eq!(f.text().0, before);
    // The start's own an ID no material has: said by the ID, as there's no name to show.
    let unknown = ball(r#", "material": "s355j216""#).replacen(
        r#""height": 10, "material": "s355j216""#,
        r#""height": 10, "material": "zzzzzzzz""#,
        1,
    );
    let invalid = validate(&read(unknown.as_bytes()).unwrap()).unwrap_err();
    let misplaced = invalid
        .errors()
        .iter()
        .find(|e| e.feature() == Some("f0000001"))
        .unwrap();
    assert_eq!(
        misplaced.suggestion(),
        Some(
            "take f0000001's material out (set_field, null); the body's material is set on k7f2qx3m, which holds zzzzzzzz"
        )
    );
}

#[test]
fn a_material_at_the_foot_of_a_long_chain_goes_up_one_and_down_it_and_back() {
    // 3,000 pads of one sketch, each on the one before, the first holding the steel: its
    // removal gives it to the second, a move to the end to the second too, and the move back
    // to the first, the document then as it was.
    let n = 3_000;
    let pad = |i: usize| {
        let on = if i == 0 {
            String::new()
        } else {
            format!(r#""base": "p{:07}", "#, i - 1)
        };
        let held = if i == 0 {
            r#", "material": "s355j216""#
        } else {
            ""
        };
        format!(
            r#"{{"id": "p{i:07}", "type": "pad", "v": 1, "name": "P", {on}"sketch": "s0000001", "extent": {{"type": "one_side", "length": 5, "reversed": false}}{held}}}"#
        )
    };
    let pads: Vec<String> = (0..n).map(pad).collect();
    let text = format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], "features": [{{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}}, {}]}}"#,
        steel("density", "7850"),
        pads.join(", ")
    );
    let checked = Checked::new(read(text.as_bytes()).unwrap()).unwrap();
    let whole = write(checked.document()).unwrap();
    let steel = MaterialId::new("s355j216").unwrap();
    let holders = |document: &Document| -> Vec<String> {
        let held = document.features.iter().filter(|f| f.material.is_some());
        held.map(|f| f.id.to_string()).collect()
    };
    let moved_to = |from: &str, to: &str| {
        Some(MaterialMoved {
            material: steel.clone(),
            from: id(from),
            to: id(to),
        })
    };
    let removed = chain::remove(&checked, &id("p0000000")).unwrap();
    assert_eq!(removed.material_moved, moved_to("p0000000", "p0000001"));
    assert_eq!(holders(&removed.document), ["p0000001"]);
    let moved = chain::move_feature(&checked, &id("p0000000"), None).unwrap();
    assert_eq!(moved.material_moved, moved_to("p0000000", "p0000001"));
    assert_eq!(holders(&moved.document), ["p0000001"]);
    let there = Checked::new(moved.document).unwrap();
    let back = chain::move_feature(&there, &id("p0000000"), Some(&id("p0000001"))).unwrap();
    assert_eq!(back.material_moved, moved_to("p0000001", "p0000000"));
    assert_eq!(write(&back.document).unwrap(), whole);
}
