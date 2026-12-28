//! QM.1's `materials` block, the part's `material`, and a feature's own
//! (docs/design/quantities-and-materials.md, sections 3 and 5): read exactly, written in
//! canonical form after `parameters` and before `features`, one material to a line in ID
//! order, and left out where there's none, so every document written before them keeps its
//! bytes; each refusal the reader gives, in the design's words and at its path
//! (`materials.<id>.<key>`, or `materials.<index>.<key>` for an ID malformed or repeated);
//! and an edit of them an undo step of its own, given back byte for byte. Expected values are
//! written out by hand: each number in whole millionths of its unit (billionths for a
//! Poisson's ratio), canonical text as text.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::ErrorCode;
use silico_core::cache::Cache;
use silico_core::command::{Revision, SessionId, Sessions};
use silico_core::document::undo::{
    After, CHUNK_BYTES, ENTRY_BYTES, LIST_BYTES, Prepared, UNDO_BYTES, UndoStack,
};
use silico_core::document::{
    Density, Expansion, Material, MaterialId, NamingScheme, Proportion, Stress, read, schema, write,
};
use silico_core::fake::FakeKernel;
use tempfile::TempDir;

use crate::sessions::answer;

/// S355J2 as section 3 gives it, less its note, as the canonical form writes it.
const STEEL: &str = r#"{"id": "s355j216", "name": "S355J2", "density": 7850, "elastic_modulus": 210000, "poisson_ratio": 0.3, "thermal_expansion": 12, "yield_strength": 355, "tensile_strength": 470}"#;

/// A material of an ID and a name alone.
const ABS: &str = r#"{"id": "abs00000", "name": "ABS"}"#;

/// The head of a document of `materials` (their lines, written as the canonical form writes
/// them) whose part's material is `part`, by hand from section 3's layout, up to the
/// features' array.
fn head(materials: &[&str], part: Option<&str>) -> String {
    let naming = NamingScheme::NUMBER;
    let mut head = format!(
        "{{\n  \"silico\": 1,\n  \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}},\n  \"naming\": {naming},\n"
    );
    if !materials.is_empty() {
        head.push_str("  \"materials\": [\n");
        let lines: Vec<String> = materials.iter().map(|m| format!("    {m}")).collect();
        head.push_str(&lines.join(",\n"));
        head.push_str("\n  ],\n");
    }
    if let Some(part) = part {
        head.push_str(&format!("  \"material\": \"{part}\",\n"));
    }
    head.push_str("  \"features\": ");
    head
}

/// A box `length` long, as the canonical form places it in the features' array.
fn block(length: u32) -> String {
    format!(
        "    {{\"id\": \"k7f2qx3m\", \"type\": \"box\", \"v\": 1, \"name\": \"Block\", \"position\": [0, 0, 0], \"length\": {length}, \"width\": 20, \"height\": 10}}"
    )
}

/// A document of `materials`, the part's `part`, and the box `length` long, in canonical
/// form, by hand.
fn canonical(materials: &[&str], part: Option<&str>, length: u32) -> String {
    format!("{}[\n{}\n  ]\n}}\n", head(materials, part), block(length))
}

/// A document on one line, `top` between its naming scheme and its features (`"materials":
/// [...], `), and `held` at the end of its box (`, "material": "s355j216"`).
fn one_line(top: &str, held: &str) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, {top}"features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10{held}}}]}}"#
    )
}

/// A document on one line of `materials`, the block's JSON.
fn with(materials: &str) -> String {
    one_line(&format!(r#""materials": {materials}, "#), "")
}

/// The reader's refusal of `text`.
fn refused(text: &str) -> silico_core::Error {
    read(text.as_bytes()).unwrap_err()
}

/// Where `what` first is in `text`, a document on one line, as a refusal's message ends with
/// it.
fn at(text: &str, what: &str) -> String {
    let column = text.find(what).unwrap() + 1;
    format!(", at line 1, column {column}")
}

/// Panics unless `error` is the reader's refusal at `path`, of the document's own (no
/// feature), saying `message` and suggesting `suggestion`.
#[track_caller]
fn says(error: &silico_core::Error, path: &str, message: &str, suggestion: &str) {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), None, "{error:?}");
    assert_eq!(error.parameter(), Some(path), "{error:?}");
    assert_eq!(error.message(), message, "{error:?}");
    assert_eq!(error.suggestion(), Some(suggestion), "{error:?}");
}

fn id(text: &str) -> MaterialId {
    MaterialId::new(text).unwrap()
}

/// A material of an ID and a name alone.
fn bare(of: &str, name: &str) -> Material {
    Material {
        id: id(of),
        name: name.to_owned(),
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

/// Whole units (kg/m³, MPa, or millionths per kelvin), in the millionths a document holds.
const fn whole(units: i64) -> i64 {
    units * 1_000_000
}

// Section 3's example, and the golden model, read and written.

/// Section 3's document, as the design gives it.
fn design_document() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design/quantities-and-materials.md");
    let doc = std::fs::read_to_string(&path).unwrap();
    let section = &doc[doc.find("## 3. Materials in the document").unwrap()..];
    let example = section.split("```json\n").nth(1).unwrap();
    example.split("\n```").next().unwrap().to_owned()
}

/// Section 3.2's two materials, by hand: a density of 2700 kg/m³ is 2,700,000,000 millionths,
/// and a Poisson's ratio of 0.3 is 300,000,000 billionths.
fn aluminium() -> Material {
    Material {
        density: Some(Density::from_millionths(whole(2700))),
        elastic_modulus: Some(Stress::from_millionths(whole(70_000))),
        poisson_ratio: Some(Proportion::from_billionths(300_000_000)),
        thermal_expansion: Some(Expansion::from_millionths(whole(23))),
        yield_strength: Some(Stress::from_millionths(whole(260))),
        tensile_strength: Some(Stress::from_millionths(whole(310))),
        source: Some("EN 755-2; EN 1999-1-1".to_owned()),
        library: Some("EN AW-6082-T6, extrusion, over 5 to 15 mm".to_owned()),
        ..bare("a6082t05", "EN AW-6082-T6")
    }
}

fn steel() -> Material {
    Material {
        density: Some(Density::from_millionths(whole(7850))),
        elastic_modulus: Some(Stress::from_millionths(whole(210_000))),
        poisson_ratio: Some(Proportion::from_billionths(300_000_000)),
        thermal_expansion: Some(Expansion::from_millionths(whole(12))),
        yield_strength: Some(Stress::from_millionths(whole(355))),
        tensile_strength: Some(Stress::from_millionths(whole(470))),
        note: Some("Certificate asked for".to_owned()),
        ..bare("s355j216", "S355J2")
    }
}

#[test]
fn the_designs_document_reads_as_its_values_and_writes_its_block_back_byte_for_byte() {
    let text = design_document();
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(document.materials, [aluminium(), steel()]);
    assert_eq!(document.material, Some(id("a6082t05")));
    // The cover has none of its own; the base has S355J2.
    let own: Vec<Option<MaterialId>> = document
        .features
        .iter()
        .map(|feature| feature.material.clone())
        .collect();
    assert_eq!(own, [None, Some(id("s355j216"))]);
    // The design's example is the canonical form: its header, block, and the part's material
    // a line each, and each feature, with no fingerprint, on one line.
    assert_eq!(write(&document).unwrap(), format!("{text}\n"));
    silico_core::document::Checked::new(document).unwrap();
}

/// The golden models, by file name, each with its text.
fn goldens() -> Vec<(String, String)> {
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut models: Vec<PathBuf> = std::fs::read_dir(&golden)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "silico"))
        .collect();
    models.sort();
    models
        .into_iter()
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect()
}

#[test]
fn the_golden_model_holds_a_material_of_every_kind_and_every_model_before_it_none() {
    let mut seen = 0;
    for (name, text) in goldens() {
        let document = read(text.as_bytes()).unwrap();
        assert_eq!(write(&document).unwrap(), text, "{name}");
        if name != "materials.silico" {
            // Written before the block: it has none, and gains no key.
            assert!(document.materials.is_empty(), "{name}");
            assert_eq!(document.material, None, "{name}");
            assert!(
                document.features.iter().all(|f| f.material.is_none()),
                "{name}"
            );
            assert!(!text.contains("material"), "{name}");
            continue;
        }
        seen += 1;
        // By hand, from the file: every key, an ID and a name alone, a Poisson's ratio below
        // 0, an expansion of 0, one below 0, and a name with quotes and a letter past ASCII.
        assert_eq!(
            document.materials,
            [
                Material {
                    shear_strength: Some(Stress::from_millionths(whole(186))),
                    note: Some("Shear strength taken as 0.6 of the tensile".to_owned()),
                    ..aluminium()
                },
                bare("abs00000", "ABS"),
                Material {
                    density: Some(Density::from_millionths(60_500_000)),
                    elastic_modulus: Some(Stress::from_millionths(150_000)),
                    poisson_ratio: Some(Proportion::from_billionths(-700_000_000)),
                    ..bare("f0am0001", "Foam \"Weiß\"")
                },
                Material {
                    density: Some(Density::from_millionths(whole(2210))),
                    elastic_modulus: Some(Stress::from_millionths(whole(67_600))),
                    poisson_ratio: Some(Proportion::from_billionths(170_000_000)),
                    thermal_expansion: Some(Expansion::from_millionths(0)),
                    ..bare("g7972000", "Low-expansion glass")
                },
                steel(),
                Material {
                    thermal_expansion: Some(Expansion::from_millionths(-8_700_000)),
                    ..bare("zrw20800", "Zirconium tungstate")
                },
            ]
        );
        assert_eq!(document.material, Some(id("a6082t05")));
        assert_eq!(document.features[0].material, None);
        assert_eq!(document.features[1].material, Some(id("s355j216")));
        silico_core::document::Checked::new(document).unwrap();
    }
    assert_eq!(seen, 1);
}

#[test]
fn any_order_is_read_and_one_is_written() {
    // The block after the features, the steel before the ABS, each key back to front.
    let text = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [{"material": "abs00000", "height": 10, "width": 20, "length": 40, "position": [0, 0, 0], "note": "N", "name": "Block", "v": 1, "type": "box", "id": "k7f2qx3m"}], "material": "s355j216", "materials": [{"tensile_strength": 470, "yield_strength": 355, "thermal_expansion": 12, "poisson_ratio": 0.3, "elastic_modulus": 210000, "density": 7850, "name": "S355J2", "id": "s355j216"}, {"name": "ABS", "id": "abs00000"}]}"#;
    let document = read(text.as_bytes()).unwrap();
    // Held as read.
    let held: Vec<&str> = document.materials.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(held, ["s355j216", "abs00000"]);
    let written = write(&document).unwrap();
    // Written in ID order, a feature's `material` after its fields and before its note.
    let feature = block(40).replace(
        r#""height": 10}"#,
        r#""height": 10, "material": "abs00000", "note": "N"}"#,
    );
    assert_eq!(
        written,
        format!(
            "{}[\n{feature}\n  ]\n}}\n",
            head(&[ABS, STEEL], Some("s355j216"))
        )
    );
    let again = read(written.as_bytes()).unwrap();
    assert_eq!(write(&again).unwrap(), written);
    // The two hold their lists in other orders, and are the same document as the file has it.
    assert_ne!(again, document);
    assert!(again.canonically_eq(&document) && document.canonically_eq(&again));
    // Not where a value, the part's, or a feature's differs.
    let mut other = again.clone();
    other.materials[0].name = "ABS+".to_owned();
    assert!(!other.canonically_eq(&again));
    let mut other = again.clone();
    other.material = None;
    assert!(!other.canonically_eq(&again));
    let mut other = again.clone();
    other.features[0].material = None;
    assert!(!other.canonically_eq(&again));
}

#[test]
fn the_materials_are_written_after_the_parameters_and_before_the_parts_and_the_features() {
    // Read with the header back to front.
    let text = r#"{"features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}], "material": "abs00000", "materials": [{"id": "abs00000", "name": "ABS"}], "parameters": [{"name": "wall", "kind": "length", "value": 5}], "naming": 11, "units": {"length": "mm", "resolution": "1nm"}, "silico": 1}"#;
    let written = write(&read(text.as_bytes()).unwrap()).unwrap();
    let want = canonical(&[ABS], Some("abs00000"), 40).replace(
        "  \"materials\": [\n",
        "  \"parameters\": [\n    {\"name\": \"wall\", \"kind\": \"length\", \"value\": 5}\n  ],\n  \"materials\": [\n",
    );
    assert_eq!(written, want);
}

#[test]
fn an_empty_block_and_none_are_both_left_out() {
    let without = canonical(&[], None, 40);
    assert!(!without.contains("material"));
    for text in [with("[]"), without.clone()] {
        let document = read(text.as_bytes()).unwrap();
        assert!(document.materials.is_empty());
        assert_eq!(document.material, None);
        assert_eq!(write(&document).unwrap(), without);
    }
    // The part's `material` is written whether or not there's a block (the gate refuses one
    // that names no material).
    let text = one_line(r#""material": "s355j216", "#, "");
    assert_eq!(
        write(&read(text.as_bytes()).unwrap()).unwrap(),
        canonical(&[], Some("s355j216"), 40)
    );
}

// Numbers.

#[test]
fn a_number_is_read_exactly_however_its_spelled_and_written_as_its_plain_decimal() {
    for (key, written, plain) in [
        ("density", "7.85e3", "7850"),
        ("density", "7850.0", "7850"),
        ("density", "7850.000001", "7850.000001"),
        ("density", "0.000001", "0.000001"),
        ("density", "1e5", "100000"),
        ("elastic_modulus", "2.1E+5", "210000"),
        ("elastic_modulus", "15e-2", "0.15"),
        ("poisson_ratio", "0.300", "0.3"),
        ("poisson_ratio", "-0.999999999", "-0.999999999"),
        ("poisson_ratio", "0", "0"),
        ("thermal_expansion", "-8.7", "-8.7"),
        ("thermal_expansion", "0.0", "0"),
        ("yield_strength", "355", "355"),
        ("tensile_strength", "4.7e2", "470"),
        ("shear_strength", "282.5", "282.5"),
    ] {
        let line = |value: &str| format!(r#"{{"id": "s355j216", "name": "S", "{key}": {value}}}"#);
        let document = read(with(&format!("[{}]", line(written))).as_bytes()).unwrap();
        assert_eq!(
            write(&document).unwrap(),
            canonical(&[&line(plain)], None, 40),
            "{key} {written}"
        );
        silico_core::document::Checked::new(document)
            .unwrap_or_else(|e| panic!("{key} {written}: {:?}", e.errors()));
    }
}

/// A block of one steel holding `value` at `key`.
fn holding(key: &str, value: &str) -> String {
    with(&format!(
        r#"[{{"id": "s355j216", "name": "S355J2", "{key}": {value}}}]"#
    ))
}

/// Each number's key, its range as the gate says it, what it is, one, and what to write for
/// one out of range: section 5's table, by hand.
const NUMBERS: [(&str, &str, &str, &str, &str); 7] = [
    (
        "density",
        "above 0 and at most 100000 kg/m³",
        "a density in kilograms per cubic metre",
        "7850",
        "write it in kilograms per cubic metre, such as 7850",
    ),
    (
        "elastic_modulus",
        "above 0 and at most 10000000 MPa",
        "a stress in megapascals",
        "210000",
        "write it in megapascals, such as 210000 for 210 GPa",
    ),
    (
        "poisson_ratio",
        "above -1 and below 0.5",
        "a ratio",
        "0.3",
        "write a ratio, such as 0.3",
    ),
    (
        "thermal_expansion",
        "from -1000 to 1000 millionths per kelvin",
        "a thermal expansion in millionths per kelvin",
        "12",
        "write it in millionths per kelvin, such as 12 for 0.000012 per kelvin",
    ),
    (
        "yield_strength",
        "above 0 and at most 1000000 MPa",
        "a stress in megapascals",
        "355",
        "write it in megapascals, such as 355",
    ),
    (
        "tensile_strength",
        "above 0 and at most 1000000 MPa",
        "a stress in megapascals",
        "355",
        "write it in megapascals, such as 355",
    ),
    (
        "shear_strength",
        "above 0 and at most 1000000 MPa",
        "a stress in megapascals",
        "355",
        "write it in megapascals, such as 355",
    ),
];

#[test]
fn a_string_an_expression_and_anything_but_a_number_is_refused_saying_what_to_write() {
    for (key, _, what, example, _) in NUMBERS {
        let path = format!("materials.s355j216.{key}");
        for value in [r#""7850""#, r#""7850 kg/m^3""#, r#""""#] {
            let text = holding(key, value);
            says(
                &refused(&text),
                &path,
                &format!("{path} is a string, not {what}{}", at(&text, value)),
                &format!("write a number, such as {example}"),
            );
        }
        for value in [r#""=rho""#, r#""=7850""#, r#""=""#] {
            let text = holding(key, value);
            says(
                &refused(&text),
                &path,
                &format!(
                    "{path} takes no expression: a material's values are facts, written as numbers{}",
                    at(&text, value)
                ),
                &format!("write a number, such as {example}"),
            );
        }
        for (value, kind) in [
            ("null", "null"),
            ("true", "true or false"),
            ("[7850]", "an array"),
            (r#"{"value": 7850}"#, "an object"),
        ] {
            let text = holding(key, value);
            says(
                &refused(&text),
                &path,
                &format!("{path} is {kind}, not {what}{}", at(&text, value)),
                &format!("write {path} as {what}"),
            );
        }
    }
}

#[test]
fn a_number_no_quantity_holds_is_refused_in_its_keys_range_words() {
    for (key, range, _, _, write) in NUMBERS {
        let path = format!("materials.s355j216.{key}");
        // Past the 9.2e12 of any quantity a document holds, either way, however far; one
        // longer than a message shows is cut at 40 characters.
        let digits = "9".repeat(50);
        let cut = format!("{}…", "9".repeat(40));
        for (value, got) in [
            ("1e30", "1e30"),
            ("-1e30", "-1e30"),
            ("1e400", "1e400"),
            (digits.as_str(), cut.as_str()),
        ] {
            let text = holding(key, value);
            says(
                &refused(&text),
                &path,
                &format!("{path} must be {range}, got {got}{}", at(&text, value)),
                write,
            );
        }
        // More decimals than it holds: 9 for a Poisson's ratio, 6 for every other.
        let decimals: usize = if key == "poisson_ratio" { 9 } else { 6 };
        let value = format!("0.{}1", "0".repeat(decimals));
        let text = holding(key, &value);
        says(
            &refused(&text),
            &path,
            &format!(
                "{path} {value} has more than {decimals} decimals{}",
                at(&text, &value)
            ),
            &format!("round it to {decimals} decimals"),
        );
    }
}

#[test]
fn a_zero_written_with_a_minus_sign_is_out_of_range_where_zero_is_and_misspelled_where_it_isnt() {
    for (key, range, _, _, write) in NUMBERS {
        let path = format!("materials.s355j216.{key}");
        for value in ["-0", "-0.0", "-0e5"] {
            let text = holding(key, value);
            let (message, suggestion) = if matches!(key, "poisson_ratio" | "thermal_expansion") {
                (
                    format!("{path} {value} is zero written with a minus sign"),
                    "write 0",
                )
            } else {
                (format!("{path} must be {range}, got {value}"), write)
            };
            says(
                &refused(&text),
                &path,
                &format!("{message}{}", at(&text, value)),
                suggestion,
            );
        }
    }
}

// IDs.

const FORM: &str = "8 characters of digits and lower-case letters but i, l, o, and u";

#[test]
fn a_malformed_id_is_refused_at_the_materials_place() {
    let text = with(&format!(r#"[{STEEL}, {{"id": "S355", "name": "S355J2"}}]"#));
    says(
        &refused(&text),
        "materials.1.id",
        &format!(
            "materials.1.id \"S355\" isn't a material ID{}",
            at(&text, r#""S355""#)
        ),
        &format!("an ID is {FORM}"),
    );
    let text = with(r#"[{"id": 355, "name": "S355J2"}]"#);
    says(
        &refused(&text),
        "materials.0.id",
        &format!(
            "materials.0.id is a number, not a string{}",
            at(&text, "355,")
        ),
        "write materials.0.id as a string",
    );
}

#[test]
fn a_name_where_a_reference_goes_is_refused_asking_for_the_id() {
    let suggestion =
        format!("write the ID of one of the document's materials, not its name: {FORM}");
    // The part's.
    let text = one_line(
        &format!(r#""materials": [{ABS}], "material": "S355J2", "#),
        "",
    );
    says(
        &refused(&text),
        "material",
        &format!(
            "material \"S355J2\" isn't a material ID{}",
            at(&text, r#""S355J2""#)
        ),
        &suggestion,
    );
    // A feature's.
    let text = one_line(
        &format!(r#""materials": [{ABS}], "#),
        r#", "material": "S355J2""#,
    );
    let error = refused(&text);
    assert_eq!(error.feature(), Some("k7f2qx3m"));
    assert_eq!(error.parameter(), Some("material"));
    assert_eq!(
        error.message(),
        format!(
            "material \"S355J2\" isn't a material ID{}",
            at(&text, r#""S355J2""#)
        )
    );
    assert_eq!(error.suggestion(), Some(suggestion.as_str()));
    // Null is no way to leave one out of a file.
    let text = one_line(r#""material": null, "#, "");
    says(
        &refused(&text),
        "material",
        &format!("material is null, not a string{}", at(&text, "null")),
        "write material as a string",
    );
    let text = one_line("", r#", "material": null"#);
    let error = refused(&text);
    assert_eq!(
        (error.feature(), error.parameter(), error.message()),
        (
            Some("k7f2qx3m"),
            Some("material"),
            format!("material is null, not a string{}", at(&text, "null")).as_str()
        )
    );
}

#[test]
fn a_second_material_with_an_id_is_named_by_its_index_and_any_other_by_its_id() {
    let good = r#""name": "S", "density": 1"#;
    let bad = r#""name": "S", "density": "1""#;
    for (block, path) in [
        (
            format!(r#"[{{"id": "s355j216", {bad}}}]"#),
            "materials.s355j216.density",
        ),
        // The second with an ID: `materials.s355j216.density` would name either.
        (
            format!(r#"[{{"id": "s355j216", {good}}}, {{"id": "s355j216", {bad}}}]"#),
            "materials.1.density",
        ),
        // One after it, with an ID of its own.
        (
            format!(
                r#"[{{"id": "s355j216", {good}}}, {{"id": "s355j216", {good}}}, {{"id": "a6082t05", {bad}}}]"#
            ),
            "materials.a6082t05.density",
        ),
    ] {
        assert_eq!(refused(&with(&block)).parameter(), Some(path), "{block}");
    }
}

// The block's own shape.

#[test]
fn the_block_and_each_material_are_refused_as_the_reader_refuses_any_shape() {
    let text = with(r#"{"s355j216": 1}"#);
    says(
        &refused(&text),
        "materials",
        &format!(
            "materials is an object, not an array of materials{}",
            at(&text, r#"{"s355j216""#)
        ),
        "write materials as an array of materials",
    );
    let text = with("null");
    says(
        &refused(&text),
        "materials",
        &format!(
            "materials is null, not an array of materials{}",
            at(&text, "null")
        ),
        "write materials as an array of materials",
    );
    let text = with(r#"["S355J2"]"#);
    says(
        &refused(&text),
        "materials.0",
        &format!(
            "material 0 is a string, not an object{}",
            at(&text, r#""S355J2""#)
        ),
        "write material 0 as an object",
    );
    let text = with(r#"[{"name": "S355J2"}]"#);
    says(
        &refused(&text),
        "materials.0.id",
        &format!("material 0 has no id{}", at(&text, r#"{"name": "S355J2""#)),
        "add id to material 0",
    );
    let text = with(r#"[{"id": "s355j216", "density": 7850}]"#);
    says(
        &refused(&text),
        "materials.s355j216.name",
        &format!(
            "material s355j216 has no name{}",
            at(&text, r#"{"id": "s355j216""#)
        ),
        "add name to material s355j216",
    );
    // A key it hasn't: section 3.2 leaves the shear modulus out.
    let text = with(r#"[{"id": "s355j216", "name": "S355J2", "shear_modulus": 81000}]"#);
    says(
        &refused(&text),
        "materials.s355j216.shear_modulus",
        &format!(
            "material s355j216 has a key it can't have: \"shear_modulus\"{}",
            at(&text, r#""shear_modulus""#)
        ),
        "remove \"shear_modulus\" (or check its spelling)",
    );
    for key in ["name", "source", "library", "note"] {
        let name = if key == "name" {
            ""
        } else {
            r#""name": "S", "#
        };
        for (value, kind) in [("null", "null"), ("7", "a number")] {
            let text = with(&format!(
                r#"[{{"id": "s355j216", {name}"{key}": {value}}}]"#
            ));
            let path = format!("materials.s355j216.{key}");
            says(
                &refused(&text),
                &path,
                &format!(
                    "{path} is {kind}, not a string{}",
                    at(&text, &format!("{value}}}"))
                ),
                &format!("write {path} as a string"),
            );
        }
    }
}

// The schema.

#[test]
fn the_schema_takes_the_block_and_refuses_what_the_reader_does() {
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let required = schema["required"].as_array().unwrap();
    for key in ["materials", "material"] {
        assert!(!required.contains(&serde_json::json!(key)), "{key}");
    }
    let material = &schema["$defs"]["Material"];
    assert_eq!(material["required"], serde_json::json!(["id", "name"]));
    let validator = jsonschema::validator_for(&schema).unwrap();
    let valid = |text: &str| validator.is_valid(&serde_json::from_str(text).unwrap());
    assert!(valid(&design_document()));
    for (name, text) in goldens() {
        assert!(valid(&text), "{name}");
    }
    assert!(valid(&canonical(&[ABS], None, 40)));
    let long = "n".repeat(1001);
    for block in [
        r#"[{"id": "s355j216"}]"#.to_owned(),
        r#"[{"name": "S355J2"}]"#.to_owned(),
        r#"[{"id": "S355", "name": "S355J2"}]"#.to_owned(),
        r#"[{"id": "s355j216", "name": ""}]"#.to_owned(),
        r#"[{"id": "s355j216", "name": "S355J2", "density": "7850"}]"#.to_owned(),
        r#"[{"id": "s355j216", "name": "S355J2", "density": null}]"#.to_owned(),
        r#"[{"id": "s355j216", "name": "S355J2", "note": null}]"#.to_owned(),
        r#"[{"id": "s355j216", "name": "S355J2", "note": ""}]"#.to_owned(),
        r#"[{"id": "s355j216", "name": "S355J2", "shear_modulus": 81000}]"#.to_owned(),
        format!(r#"[{{"id": "s355j216", "name": "S355J2", "note": "{long}"}}]"#),
        r#"{"s355j216": 1}"#.to_owned(),
    ] {
        assert!(!valid(&with(&block)), "{block}");
        // The reader refuses each too, or the gate (an empty text, and a long one).
        let taken = read(with(&block).as_bytes())
            .is_ok_and(|document| silico_core::document::Checked::new(document).is_ok());
        assert!(!taken, "{block}");
    }
    assert!(!valid(&one_line(r#""material": "S355J2", "#, "")));
    assert!(!valid(&one_line("", r#", "material": null"#)));
}

// Undo: each state holds its head.

/// `text`'s document's state, as an edit pushes it.
fn prepared(text: &str) -> After {
    let prepared = Prepared::of(&read(text.as_bytes()).unwrap()).unwrap();
    assert_eq!(prepared.text(), text);
    After::Canonical(prepared)
}

#[test]
fn a_document_with_a_material_or_the_parts_alone_keeps_a_head_of_its_own_and_one_without_none() {
    // No parameters in any: the materials, and the part's alone (which the gate refuses, and
    // an undo gives back all the same), each make a head of its own.
    let texts = [
        canonical(&[], None, 40),
        canonical(&[STEEL], None, 40),
        canonical(&[STEEL], Some("s355j216"), 40),
        canonical(&[], Some("s355j216"), 40),
        canonical(&[], None, 40),
        canonical(&[ABS], None, 40),
    ];
    let mut stack: UndoStack<u64> =
        UndoStack::new(Arc::new(texts[0].as_bytes().to_vec()), 10, UNDO_BYTES);
    for (revision, text) in (11..).zip(&texts[1..]) {
        stack.edit(prepared(text), revision);
    }
    // By hand: the begin text; the states at 11 to 14 held, the box's line shared by all four,
    // each its list, of a head and a chunk for the first three, of a chunk alone for the last;
    // and the three heads.
    let heads = head(&[STEEL], None).len()
        + head(&[STEEL], Some("s355j216")).len()
        + head(&[], Some("s355j216")).len()
        + 3 * CHUNK_BYTES;
    let lists = 3 * (LIST_BYTES + 2 * ENTRY_BYTES) + (LIST_BYTES + ENTRY_BYTES);
    assert_eq!(
        stack.bytes(),
        texts[0].len() + heads + lists + block(40).len() + CHUNK_BYTES
    );
    for (revision, back) in (16..).zip((0..5).rev()) {
        let restored = stack.undo(None, revision).unwrap();
        let text = String::from_utf8(restored.text.to_vec()).unwrap();
        assert_eq!(text, texts[back], "undone to {back}");
    }
    for (revision, forward) in (21..).zip(1..6) {
        let restored = stack.redo(None, revision).unwrap();
        let text = String::from_utf8(restored.text.to_vec()).unwrap();
        assert_eq!(text, texts[forward], "redone to {forward}");
    }
}

// Undo through a session: `replace_text`, `undo`, and `redo`.

struct Fixture {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
}

fn opened(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let sessions = Sessions::with_cache_opener(Arc::new(FakeKernel::new(2).unwrap()), move |c| {
        Cache::with_secret(c, &secret)
    });
    let path: &Path = &dir.path().join("a.silico");
    std::fs::write(path, text).unwrap();
    let id = answer(sessions.open(path, false)).session.unwrap().id;
    Fixture {
        _dir: dir,
        sessions,
        id,
    }
}

impl Fixture {
    /// The session's text and its revision.
    fn text(&self) -> (String, Revision) {
        let response = answer(self.sessions.text(&self.id, None));
        (
            response.result.unwrap().text,
            response.session.unwrap().revision,
        )
    }

    fn replace(&self, text: &str) {
        let (_, revision) = self.text();
        let response = answer(
            self.sessions
                .replace_text(&self.id, revision, text.to_owned()),
        );
        assert!(response.result.unwrap().changed);
    }
}

#[test]
fn a_material_changed_through_replace_text_is_undone_and_redone_byte_for_byte_at_new_revisions() {
    let begin = canonical(&[STEEL], None, 40);
    let f = opened(&begin);
    answer(f.sessions.begin(&f.id)).result.unwrap();
    let denser = STEEL.replace("7850", "7860");
    // Its density, then the part's, each a state: given on one line, held in canonical form.
    f.replace(&with(&format!("[{}]", STEEL.replace("7850", "7.86e3"))));
    f.replace(&one_line(
        &format!(r#""materials": [{denser}], "material": "s355j216", "#),
        "",
    ));
    let texts = [
        begin.clone(),
        canonical(&[&denser], None, 40),
        canonical(&[&denser], Some("s355j216"), 40),
    ];
    let (now, mut revision) = f.text();
    assert_eq!(now, texts[2]);
    for back in [1, 0] {
        answer(f.sessions.undo(&f.id, revision, None))
            .result
            .unwrap();
        let (text, after) = f.text();
        assert_eq!(text, texts[back], "undone to {back}");
        assert!(after > revision, "{after:?} after {revision:?}");
        revision = after;
    }
    for forward in [1, 2] {
        answer(f.sessions.redo(&f.id, revision, None))
            .result
            .unwrap();
        let (text, after) = f.text();
        assert_eq!(text, texts[forward], "redone to {forward}");
        assert!(after > revision, "{after:?} after {revision:?}");
        revision = after;
    }
}

#[test]
fn a_text_of_any_characters_is_written_escaped_and_read_back_as_itself() {
    // A line break, a tab, a bidirectional control, a line separator, a quote, and a letter
    // past ASCII: escaped as D7 escapes a string, so the material keeps its line.
    let text = with(
        r#"[{"id": "s355j216", "name": "a\nb\u202e\"c\"é", "source": "d\te\u2028", "library": "\u0007", "note": "\\"}]"#,
    );
    let document = read(text.as_bytes()).unwrap();
    let material = &document.materials[0];
    assert_eq!(material.name, "a\nb\u{202e}\"c\"é");
    assert_eq!(material.source.as_deref(), Some("d\te\u{2028}"));
    assert_eq!(material.library.as_deref(), Some("\u{7}"));
    assert_eq!(material.note.as_deref(), Some("\\"));
    let written = write(&document).unwrap();
    assert_eq!(
        written,
        canonical(
            &[
                r#"{"id": "s355j216", "name": "a\nb\u202e\"c\"é", "source": "d\te\u2028", "library": "\u0007", "note": "\\"}"#
            ],
            None,
            40
        )
    );
    assert_eq!(read(written.as_bytes()).unwrap(), document);
}
