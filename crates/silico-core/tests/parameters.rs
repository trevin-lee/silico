//! M7.2's `parameters` block (docs/design/m7.0-parameters.md, sections 3.1, 3.3, 4, and 5.5):
//! read exactly, written in canonical form after `naming` and before `features`, one
//! parameter to a line, and left out when it's empty, so every document written before it
//! keeps its bytes; each refusal the reader gives, in the design's words and at its path
//! (`parameters.<name>.…`, or `parameters.<index>.…` for a name malformed or repeated); and a
//! parameter's edit an undo step of its own, given back byte for byte. Expected values are
//! written out by hand: lengths as nanometres, numbers as their plain decimals and f64 bits,
//! canonical text as text.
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
    Angle, Decimal, DecimalError, Length, MAX_NAME_BYTES, NamingScheme, Parameter, ParameterKind,
    ParameterValue, parameter_keys, read, schema, well_formed_name, write,
};
use silico_core::fake::FakeKernel;
use tempfile::TempDir;

use crate::sessions::answer;

/// The head of a document of `parameters` (their lines, written as the canonical form writes
/// them), by hand from M2.1's D7 and section 3.1's layout, up to the features' array.
fn head(parameters: &[&str]) -> String {
    let naming = NamingScheme::NUMBER;
    let mut head = format!(
        "{{\n  \"silico\": 1,\n  \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}},\n  \"naming\": {naming},\n"
    );
    if !parameters.is_empty() {
        head.push_str("  \"parameters\": [\n");
        let lines: Vec<String> = parameters.iter().map(|p| format!("    {p}")).collect();
        head.push_str(&lines.join(",\n"));
        head.push_str("\n  ],\n");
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

/// A document of `parameters` and the box `length` long, in canonical form, by hand.
fn canonical(parameters: &[&str], length: u32) -> String {
    format!("{}[\n{}\n  ]\n}}\n", head(parameters), block(length))
}

/// A document of one line, with `parameters` (the block's JSON) and the box 40 long.
fn one_line(parameters: &str) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "parameters": {parameters}, "features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}}]}}"#
    )
}

/// The reader's refusal of `text`.
fn refused(text: &str) -> silico_core::Error {
    read(text.as_bytes()).unwrap_err()
}

/// Where `what` first is in `text`, a document of one line, as a refusal's message ends
/// with it.
fn at(text: &str, what: &str) -> String {
    let column = text.find(what).unwrap() + 1;
    format!(", at line 1, column {column}")
}

/// Panics unless `error` is the reader's refusal at `path`, of the document's own (no
/// feature), saying `message` and suggesting `suggestion`.
fn says(error: &silico_core::Error, path: &str, message: &str, suggestion: Option<&str>) {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), None, "{error:?}");
    assert_eq!(error.parameter(), Some(path), "{error:?}");
    assert_eq!(error.message(), message, "{error:?}");
    assert_eq!(error.suggestion(), suggestion, "{error:?}");
}

// Section 3.1's example, read and written.

/// Section 3.1's example as the design gives it: the lines of its block, from
/// `"parameters": [` to its close, and the naming scheme it writes.
fn design_block() -> (String, String) {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/m7.0-parameters.md");
    let doc = std::fs::read_to_string(&path).unwrap();
    let section = &doc[doc.find("### 3.1 The `parameters` block").unwrap()..];
    let example = section
        .split("```json\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    let naming = example
        .lines()
        .find(|line| line.starts_with("  \"naming\": "))
        .unwrap()
        .to_owned();
    let start = example.find("  \"parameters\": [\n").unwrap();
    let end = example.find("  ],\n").unwrap() + "  ],\n".len();
    (example[start..end].to_owned(), naming)
}

/// Section 3.1's document, completed with one box, as it would be written in canonical form
/// at today's naming scheme.
fn design_document() -> String {
    let (block_lines, naming) = design_block();
    // The design's example writes today's naming scheme (Fable, 2026-12-19).
    assert_eq!(naming, format!("  \"naming\": {},", NamingScheme::NUMBER));
    format!(
        "{{\n  \"silico\": 1,\n  \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}},\n  \"naming\": {},\n{block_lines}  \"features\": [\n{}\n  ]\n}}\n",
        NamingScheme::NUMBER,
        block(40)
    )
}

fn length(name: &str, mm: i64, note: Option<&str>) -> Parameter {
    Parameter {
        name: name.to_owned(),
        kind: ParameterKind::Length,
        value: ParameterValue::Length(Length::from_nm(mm)),
        note: note.map(str::to_owned),
    }
}

#[test]
fn the_designs_block_reads_as_its_values_and_writes_back_byte_for_byte() {
    let text = design_document();
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        document.parameters,
        [
            length("thickness", 5_000_000, None),
            length("width", 40_000_000, Some("Along y")),
            length("pitch", 16_000_000, None),
            length("hole_d", 5_500_000, Some("M5 clearance, ISO 273 medium")),
            Parameter {
                name: "hole_y".to_owned(),
                kind: ParameterKind::Length,
                value: ParameterValue::Expression("=(width - pitch) / 2".to_owned()),
                note: None,
            },
            Parameter {
                name: "holes".to_owned(),
                kind: ParameterKind::Number,
                value: ParameterValue::Number(Decimal::parse("2").unwrap()),
                note: None,
            },
        ]
    );
    let ParameterValue::Number(holes) = &document.parameters[5].value else {
        panic!("holes is a number");
    };
    assert_eq!(
        (holes.plain(), holes.value().to_bits()),
        ("2", 2f64.to_bits())
    );
    assert_eq!(write(&document).unwrap(), text);
    // Read again, the same document.
    assert!(read(text.as_bytes()).unwrap().canonically_eq(&document));
}

#[test]
fn the_block_goes_after_naming_and_before_features_one_parameter_to_a_line() {
    let text = one_line(
        r#"[{"note": "Along y", "value": 40, "kind": "length", "name": "width"}, {"name": "a", "kind": "angle", "value": 30.5}]"#,
    );
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        write(&document).unwrap(),
        canonical(
            &[
                r#"{"name": "width", "kind": "length", "value": 40, "note": "Along y"}"#,
                r#"{"name": "a", "kind": "angle", "value": 30.5}"#,
            ],
            40
        )
    );
    assert_eq!(
        document.parameters[1].value,
        ParameterValue::Angle(Angle::from_ndeg(30_500_000_000))
    );
}

#[test]
fn an_empty_block_and_none_are_both_left_out() {
    let without = canonical(&[], 40);
    assert!(!without.contains("parameters"));
    for text in [one_line("[]"), without.clone()] {
        let document = read(text.as_bytes()).unwrap();
        assert!(document.parameters.is_empty());
        assert_eq!(write(&document).unwrap(), without);
    }
}

#[test]
fn every_golden_model_reads_with_no_parameters_and_writes_back_unchanged() {
    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut models: Vec<PathBuf> = std::fs::read_dir(&golden)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "silico"))
        .collect();
    models.sort();
    assert!(models.len() >= 6, "{models:?}");
    for path in models {
        let text = std::fs::read_to_string(&path).unwrap();
        let document = read(text.as_bytes()).unwrap();
        assert_eq!(write(&document).unwrap(), text, "{}", path.display());
        // A model written before the block has none, and gains no key.
        if !text.contains("\"parameters\"") {
            assert!(document.parameters.is_empty(), "{}", path.display());
        }
    }
}

// Numbers.

/// The `number` parameter `n`'s value as `value` writes it, read.
fn number(value: &str) -> Decimal {
    let text = one_line(&format!(
        r#"[{{"name": "n", "kind": "number", "value": {value}}}]"#
    ));
    match read(text.as_bytes()).unwrap().parameters.remove(0).value {
        ParameterValue::Number(n) => n,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_number_is_held_as_its_plain_decimal_and_its_nearest_f64() {
    // Each plain decimal from its digits (section 3.3), and its f64 the nearest to it.
    for (written, plain, value) in [
        ("1e3", "1000", 1000f64),
        ("1E3", "1000", 1000f64),
        ("2.50", "2.5", 2.5),
        ("-1.5e-3", "-0.0015", -0.0015),
        ("0", "0", 0.0),
        ("0.0", "0", 0.0),
        ("12e-1", "1.2", 1.2),
        // 17 significant digits, the most: the f64 0.1 + 0.2 is.
        ("0.30000000000000004", "0.30000000000000004", 0.1 + 0.2),
        (
            "12345678901234567",
            "12345678901234567",
            12_345_678_901_234_568.0,
        ),
        // Plain decimals of 32 characters, the longest.
        ("1e31", "10000000000000000000000000000000", 1e31),
        ("1e-30", "0.000000000000000000000000000001", 1e-30),
    ] {
        let n = number(written);
        assert_eq!(n.plain(), plain, "{written}");
        assert_eq!(n.value().to_bits(), value.to_bits(), "{written}");
        assert!(plain.len() <= 32, "{written}");
        let text = one_line(&format!(
            r#"[{{"name": "n", "kind": "number", "value": {written}}}]"#
        ));
        assert_eq!(
            write(&read(text.as_bytes()).unwrap()).unwrap(),
            canonical(
                &[&format!(
                    r#"{{"name": "n", "kind": "number", "value": {plain}}}"#
                )],
                40
            ),
            "{written}"
        );
    }
    // Two spellings of one number are one value.
    assert_eq!(number("1e3"), number("1000.000"));
    assert_ne!(number("1000"), number("1000.5"));
}

#[test]
fn a_number_past_a_literals_bounds_is_refused_in_a_literals_words() {
    for (written, message) in [
        (
            "1e400",
            "parameters.n.value writes 1e400, whose plain decimal is longer than the 32 characters a number may be",
        ),
        (
            "1e32",
            "parameters.n.value writes 1e32, whose plain decimal is longer than the 32 characters a number may be",
        ),
        (
            "1e-31",
            "parameters.n.value writes 1e-31, whose plain decimal is longer than the 32 characters a number may be",
        ),
        (
            "1e-400",
            "parameters.n.value writes 1e-400, whose plain decimal is longer than the 32 characters a number may be",
        ),
        (
            "123456789012345678",
            "parameters.n.value writes 123456789012345678, with more than the 17 significant digits a number may have",
        ),
        (
            "-0.123456789012345678",
            "parameters.n.value writes -0.123456789012345678, with more than the 17 significant digits a number may have",
        ),
    ] {
        let text = one_line(&format!(
            r#"[{{"name": "n", "kind": "number", "value": {written}}}]"#
        ));
        let error = refused(&text);
        says(
            &error,
            "parameters.n.value",
            &format!("{message}{}", at(&text, written)),
            None,
        );
    }
    // Zero has one spelling, as a length's has.
    let text = one_line(r#"[{"name": "n", "kind": "number", "value": -0.0}]"#);
    says(
        &refused(&text),
        "parameters.n.value",
        &format!(
            "parameters.n.value -0.0 is zero written with a minus sign{}",
            at(&text, "-0.0")
        ),
        Some("write 0"),
    );
}

#[test]
fn a_decimal_is_read_from_a_json_numbers_text_alone() {
    assert_eq!(Decimal::parse("1e400"), Err(DecimalError::Plain));
    assert_eq!(
        Decimal::parse("123456789012345678"),
        Err(DecimalError::Digits)
    );
    assert_eq!(Decimal::parse("-0"), Err(DecimalError::NegativeZero));
    for malformed in [
        "", "-", ".5", "5.", "01", "1e", "1e+", "+1", "1.2.3", "e5", "1 ", "--1", "0x10", "inf",
        "NaN",
    ] {
        assert_eq!(
            Decimal::parse(malformed),
            Err(DecimalError::Malformed),
            "{malformed}"
        );
    }
    let n = Decimal::parse("-25e-1").unwrap();
    assert_eq!(
        (n.plain(), n.value().to_bits()),
        ("-2.5", (-2.5f64).to_bits())
    );
    assert_eq!(n.to_string(), "-2.5");
}

// Lengths and angles, spelled as their fields are.

#[test]
fn a_length_or_angle_is_spelled_and_refused_as_a_field_of_its_kind_is() {
    let text = one_line(r#"[{"name": "w", "kind": "length", "value": 1.0000001}]"#);
    says(
        &refused(&text),
        "parameters.w.value",
        &format!(
            "parameters.w.value 1.0000001 has more than 6 decimals{}",
            at(&text, "1.0000001")
        ),
        Some("round it to 6 decimals: lengths are whole nanometres"),
    );
    let text = one_line(r#"[{"name": "a", "kind": "angle", "value": 1.0000000001}]"#);
    says(
        &refused(&text),
        "parameters.a.value",
        &format!(
            "parameters.a.value 1.0000000001 has more than 9 decimals{}",
            at(&text, "1.0000000001")
        ),
        Some("round it to 9 decimals: angles are whole nanodegrees"),
    );
    // A length's nanometres and an angle's nanodegrees, exactly.
    let text = one_line(
        r#"[{"name": "w", "kind": "length", "value": 1.000001}, {"name": "a", "kind": "angle", "value": -0.000000001}]"#,
    );
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        document.parameters[0].value,
        ParameterValue::Length(Length::from_nm(1_000_001))
    );
    assert_eq!(
        document.parameters[1].value,
        ParameterValue::Angle(Angle::from_ndeg(-1))
    );
}

// Strings.

#[test]
fn a_string_not_starting_with_equals_is_refused_in_its_kinds_words() {
    for (kind, message, suggestion) in [
        (
            "length",
            "parameters.p.value is a string, not a length in millimetres or an expression",
            r#"write a number, such as 10.5, or an expression starting with =, such as "=width / 2""#,
        ),
        (
            "angle",
            "parameters.p.value is a string, not an angle in degrees or an expression",
            r#"write a number, such as 45, or an expression starting with =, such as "=360 deg / n""#,
        ),
        (
            "number",
            "parameters.p.value is a string, not a number or an expression",
            r#"write a number, such as 2.5, or an expression starting with =, such as "=n * 2""#,
        ),
    ] {
        for value in [r#""40""#, r#""6 mm""#, r#""""#, r#"" =width""#] {
            let text = one_line(&format!(
                r#"[{{"name": "p", "kind": "{kind}", "value": {value}}}]"#
            ));
            says(
                &refused(&text),
                "parameters.p.value",
                &format!("{message}{}", at(&text, value)),
                Some(suggestion),
            );
        }
    }
}

#[test]
fn an_expression_is_held_in_its_canonical_text_or_as_given_if_it_doesnt_read() {
    let text = one_line(
        r#"[{"name": "width", "kind": "length", "value": 40}, {"name": "half", "kind": "length", "value": "=( width-8 )/2"}, {"name": "n", "kind": "number", "value": "= 1e3"}, {"name": "bad", "kind": "angle", "value": "=(width"}, {"name": "bare", "kind": "length", "value": "=40"}]"#,
    );
    let document = read(text.as_bytes()).unwrap();
    let values: Vec<&ParameterValue> = document.parameters.iter().map(|p| &p.value).collect();
    assert_eq!(
        values,
        [
            &ParameterValue::Length(Length::from_nm(40_000_000)),
            &ParameterValue::Expression("=(width - 8) / 2".to_owned()),
            &ParameterValue::Expression("=1000".to_owned()),
            // The gate's to refuse: held as given.
            &ParameterValue::Expression("=(width".to_owned()),
            // A length's unitless expression is the gate's to refuse too (section 3.1).
            &ParameterValue::Expression("=40".to_owned()),
        ]
    );
    let written = write(&document).unwrap();
    assert_eq!(
        written,
        canonical(
            &[
                r#"{"name": "width", "kind": "length", "value": 40}"#,
                r#"{"name": "half", "kind": "length", "value": "=(width - 8) / 2"}"#,
                r#"{"name": "n", "kind": "number", "value": "=1000"}"#,
                r#"{"name": "bad", "kind": "angle", "value": "=(width"}"#,
                r#"{"name": "bare", "kind": "length", "value": "=40"}"#,
            ],
            40
        )
    );
    // Read, written, and read again: the same document, and the same text.
    let again = read(written.as_bytes()).unwrap();
    assert_eq!(again, document);
    assert_eq!(write(&again).unwrap(), written);
}

// The block's own shape.

#[test]
fn the_block_and_each_parameter_are_refused_as_the_reader_refuses_any_shape() {
    let text = one_line(r#"{"width": 40}"#);
    says(
        &refused(&text),
        "parameters",
        &format!(
            "parameters is an object, not an array of parameters{}",
            at(&text, r#"{"width"#)
        ),
        Some("write parameters as an array of parameters"),
    );
    let text = one_line("[40]");
    says(
        &refused(&text),
        "parameters.0",
        &format!("parameter 0 is a number, not an object{}", at(&text, "40]")),
        Some("write parameter 0 as an object"),
    );
    let text = one_line(r#"[{"kind": "length", "value": 40}]"#);
    says(
        &refused(&text),
        "parameters.0.name",
        &format!("parameter 0 has no name{}", at(&text, r#"{"kind"#)),
        Some("add name to parameter 0"),
    );
    let text = one_line(r#"[{"name": 7, "kind": "length", "value": 40}]"#);
    says(
        &refused(&text),
        "parameters.0.name",
        &format!(
            "parameters.0.name is a number, not a string{}",
            at(&text, "7,")
        ),
        Some("write parameters.0.name as a string"),
    );
    let text = one_line(r#"[{"name": "width", "value": 40}]"#);
    says(
        &refused(&text),
        "parameters.width.kind",
        &format!("parameter width has no kind{}", at(&text, r#"{"name"#)),
        Some("add kind to parameter width"),
    );
    let text = one_line(r#"[{"name": "width", "kind": "Length", "value": 40}]"#);
    says(
        &refused(&text),
        "parameters.width.kind",
        &format!(
            "parameters.width.kind \"Length\" isn't one of length, angle, number{}",
            at(&text, r#""Length""#)
        ),
        Some("write parameters.width.kind as one of length, angle, number"),
    );
    let text = one_line(r#"[{"name": "width", "kind": "length"}]"#);
    says(
        &refused(&text),
        "parameters.width.value",
        &format!("parameter width has no value{}", at(&text, r#"{"name"#)),
        Some("add value to parameter width"),
    );
    let text = one_line(r#"[{"name": "width", "kind": "length", "value": true}]"#);
    says(
        &refused(&text),
        "parameters.width.value",
        &format!(
            "parameters.width.value is true or false, not a length in millimetres or an expression{}",
            at(&text, "true")
        ),
        Some("write parameters.width.value as a length in millimetres or an expression"),
    );
    let text = one_line(r#"[{"name": "n", "kind": "number", "value": [2]}]"#);
    says(
        &refused(&text),
        "parameters.n.value",
        &format!(
            "parameters.n.value is an array, not a number or an expression{}",
            at(&text, "[2]")
        ),
        Some("write parameters.n.value as a number or an expression"),
    );
    let text = one_line(r#"[{"name": "width", "kind": "length", "value": 40, "note": null}]"#);
    says(
        &refused(&text),
        "parameters.width.note",
        &format!(
            "parameters.width.note is null, not a string{}",
            at(&text, "null")
        ),
        Some("write parameters.width.note as a string"),
    );
    let text = one_line(r#"[{"name": "width", "kind": "length", "value": 40, "unit": "mm"}]"#);
    says(
        &refused(&text),
        "parameters.width.unit",
        &format!(
            "parameter width has a key it can't have: \"unit\"{}",
            at(&text, r#""unit""#)
        ),
        Some("remove \"unit\" (or check its spelling)"),
    );
}

// Paths.

#[test]
fn a_malformed_or_repeated_name_is_named_by_its_index_and_any_other_by_its_name() {
    let bad = r#""kind": "length", "value": "40""#;
    let good = r#""kind": "length", "value": 40"#;
    let long = "w".repeat(MAX_NAME_BYTES);
    let longer = "w".repeat(MAX_NAME_BYTES + 1);
    let long_path = format!("parameters.{long}.value");
    for (block, path) in [
        // The design's example (section 10): two named width, each with a bad value, at
        // distinct paths; the reader stops at the first.
        (
            format!(r#"[{{"name": "width", {bad}}}, {{"name": "width", {bad}}}]"#),
            "parameters.width.value",
        ),
        (
            format!(r#"[{{"name": "width", {good}}}, {{"name": "width", {bad}}}]"#),
            "parameters.1.value",
        ),
        // Case twins keep their names.
        (
            format!(r#"[{{"name": "width", {good}}}, {{"name": "Width", {bad}}}]"#),
            "parameters.Width.value",
        ),
        // Malformed: by the index, from 0.
        (
            format!(r#"[{{"name": "2nd", {bad}}}]"#),
            "parameters.0.value",
        ),
        (
            format!(r#"[{{"name": "a", {good}}}, {{"name": "", {bad}}}]"#),
            "parameters.1.value",
        ),
        (
            format!(r#"[{{"name": "a b", {bad}}}]"#),
            "parameters.0.value",
        ),
        (
            format!(r#"[{{"name": "width.value", {bad}}}]"#),
            "parameters.0.value",
        ),
        (
            format!(r#"[{{"name": "wídth", {bad}}}]"#),
            "parameters.0.value",
        ),
        (
            format!(r#"[{{"name": "{longer}", {bad}}}]"#),
            "parameters.0.value",
        ),
        // Well formed: by the name, a reserved word among them (the gate refuses it by its
        // name, section 4.2), and one of exactly 64 bytes.
        (format!(r#"[{{"name": "_", {bad}}}]"#), "parameters._.value"),
        (
            format!(r#"[{{"name": "PI", {bad}}}]"#),
            "parameters.PI.value",
        ),
        (
            format!(r#"[{{"name": "{long}", {bad}}}]"#),
            long_path.as_str(),
        ),
        // An index name holds no place in the names: the third is its name's first holder.
        (
            format!(
                r#"[{{"name": "9", {good}}}, {{"name": "9", {good}}}, {{"name": "x9", {bad}}}]"#
            ),
            "parameters.x9.value",
        ),
    ] {
        let error = refused(&one_line(&block));
        assert_eq!(error.parameter(), Some(path), "{block}: {error:?}");
        assert!(
            error.message().starts_with(&format!(
                "{path} is a string, not a length in millimetres or an expression"
            )),
            "{block}: {error:?}"
        );
    }
    // A missing kind is named alike, and the object by its key.
    let text =
        one_line(r#"[{"name": "w", "kind": "length", "value": 1}, {"name": "w", "value": 1}]"#);
    let error = refused(&text);
    assert_eq!(error.parameter(), Some("parameters.1.kind"));
    assert!(
        error.message().starts_with("parameter 1 has no kind"),
        "{error:?}"
    );
}

#[test]
fn each_parameters_key_is_its_name_once_well_formed_and_its_index_otherwise() {
    let text = one_line(
        r#"[{"name": "w", "kind": "length", "value": 1}, {"name": "w", "kind": "length", "value": 1}, {"name": "W", "kind": "length", "value": 1}, {"name": "1w", "kind": "length", "value": 1}, {"name": "w", "kind": "length", "value": 1}, {"name": "h", "kind": "length", "value": 1}]"#,
    );
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        parameter_keys(&document.parameters),
        ["w", "1", "W", "3", "4", "h"]
    );
    assert!(parameter_keys(&[]).is_empty());
    for (name, formed) in [
        ("w", true),
        ("_", true),
        ("_9", true),
        ("Width_2", true),
        ("9", false),
        ("", false),
        ("a-b", false),
        ("a b", false),
        ("é", false),
        ("w\u{0}", false),
    ] {
        assert_eq!(well_formed_name(name), formed, "{name:?}");
    }
    assert!(well_formed_name(&"a".repeat(MAX_NAME_BYTES)));
    assert!(!well_formed_name(&"a".repeat(MAX_NAME_BYTES + 1)));
}

// The schema.

#[test]
fn the_schema_takes_the_block_and_refuses_a_value_that_is_neither_a_number_nor_an_expression() {
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    assert!(
        !schema["required"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("parameters"))
    );
    let validator = jsonschema::validator_for(&schema).unwrap();
    let valid = |text: &str| validator.is_valid(&serde_json::from_str(text).unwrap());
    assert!(valid(&design_document()));
    assert!(valid(&canonical(&[], 40)));
    assert!(valid(&one_line(
        r#"[{"name": "n", "kind": "number", "value": "=2 * pi"}]"#
    )));
    for block in [
        r#"[{"name": "w", "kind": "length", "value": "40"}]"#,
        r#"[{"name": "w", "kind": "inches", "value": 40}]"#,
        r#"[{"name": "w", "kind": "length"}]"#,
        r#"[{"name": "w", "kind": "length", "value": 40, "unit": "mm"}]"#,
        r#"[{"name": "w", "kind": "length", "value": 40, "note": null}]"#,
        r#"[{"name": "2w", "kind": "length", "value": 40}]"#,
        r#"{"w": 40}"#,
    ] {
        assert!(!valid(&one_line(block)), "{block}");
    }
}

// Undo: each state holds its head.

/// A stack begun on `bytes`, its states as the session's are.
fn begun(bytes: &str) -> UndoStack<u64> {
    UndoStack::new(Arc::new(bytes.as_bytes().to_vec()), 10, UNDO_BYTES)
}

/// `text`'s document's state, as an edit pushes it.
fn prepared(text: &str) -> After {
    let prepared = Prepared::of(&read(text.as_bytes()).unwrap()).unwrap();
    assert_eq!(prepared.text(), text);
    After::Canonical(prepared)
}

#[test]
fn a_parameters_edit_is_a_state_of_its_own_its_head_shared_while_its_the_same_and_counted_once() {
    let w40 = r#"{"name": "width", "kind": "length", "value": 40}"#;
    let w50 = r#"{"name": "width", "kind": "length", "value": 50}"#;
    // The block's length, the box's, its width, and the box's again.
    let texts = [
        canonical(&[w40], 40),
        canonical(&[w40], 41),
        canonical(&[w40], 42),
        canonical(&[w50], 42),
        canonical(&[w50], 43),
    ];
    let mut stack = begun(&texts[0]);
    let begin = texts[0].len();
    assert_eq!(stack.bytes(), begin);
    stack.edit(prepared(&texts[1]), 11);
    assert_eq!(stack.bytes(), begin);
    // The state at 11 held from now: its list of a head and a chunk, its head, and its chunk.
    let list = LIST_BYTES + 2 * ENTRY_BYTES;
    let head40 = head(&[w40]).len() + CHUNK_BYTES;
    let head50 = head(&[w50]).len() + CHUNK_BYTES;
    let line = block(41).len() + CHUNK_BYTES;
    assert_eq!(head40, 173 + CHUNK_BYTES);
    assert_eq!(line, 126 + CHUNK_BYTES);
    stack.edit(prepared(&texts[2]), 12);
    let first = begin + list + head40 + line;
    assert_eq!(stack.bytes(), first);
    // The state at 12 shares 11's head: its list and its chunk alone.
    stack.edit(prepared(&texts[3]), 13);
    let second = first + list + line;
    assert_eq!(stack.bytes(), second);
    // The state at 13 has a head of its own, and shares 12's chunk.
    stack.edit(prepared(&texts[4]), 14);
    assert_eq!(stack.bytes(), second + list + head50);
    // Each state given back byte for byte, back and forth.
    for (revision, back) in (15..).zip((0..4).rev()) {
        let restored = stack.undo(None, revision).unwrap();
        assert_eq!(
            String::from_utf8(restored.text.to_vec()).unwrap(),
            texts[back]
        );
    }
    for (revision, forward) in (19..).zip(1..5) {
        let restored = stack.redo(None, revision).unwrap();
        assert_eq!(
            String::from_utf8(restored.text.to_vec()).unwrap(),
            texts[forward]
        );
    }
}

#[test]
fn a_head_released_by_undo_redo_and_a_new_edit_is_counted_back_out() {
    // Each head and line a length of its own, so the count tells which are held.
    let w40 = r#"{"name": "width", "kind": "length", "value": 40}"#;
    let w50 = r#"{"name": "width", "kind": "length", "value": 500}"#;
    let w60 = r#"{"name": "width", "kind": "length", "value": 60}"#;
    let texts = [
        canonical(&[w40], 40),
        canonical(&[w40], 41),
        canonical(&[w40], 42),
        canonical(&[w50], 42),
        canonical(&[w50], 1043),
    ];
    let mut stack = begun(&texts[0]);
    let begin = texts[0].len();
    for (revision, text) in (11..).zip(&texts[1..]) {
        stack.edit(prepared(text), revision);
    }
    let list = LIST_BYTES + 2 * ENTRY_BYTES;
    let head40 = head(&[w40]).len() + CHUNK_BYTES;
    let head50 = head(&[w50]).len() + CHUNK_BYTES;
    let line = |width: u32| block(width).len() + CHUNK_BYTES;
    // States 11 to 13 held, by hand: three lists, both heads, lines 41 and 42.
    let top = begin + 3 * list + head40 + head50 + line(41) + line(42);
    assert_eq!(stack.bytes(), top);
    assert_ne!(head40, head50);
    assert_ne!(line(42), line(1043));
    // Back to the beginning: states 11 to 14 held, four lists, both heads, lines 41, 42,
    // and 1043.
    for revision in 15..19 {
        stack.undo(None, revision).unwrap();
    }
    assert_eq!(
        stack.bytes(),
        begin + 4 * list + head40 + head50 + line(41) + line(42) + line(1043)
    );
    // Forward again, as it was.
    for revision in 19..23 {
        stack.redo(None, revision).unwrap();
    }
    assert_eq!(stack.bytes(), top);
    // Back two, to state 12, then a new edit: 13 and 14, which alone held w50's head and
    // line 1043, are dropped, and 12 held again: two lists, w40's head, lines 41 and 42.
    stack.undo(None, 23).unwrap();
    stack.undo(None, 24).unwrap();
    stack.edit(prepared(&canonical(&[w60], 42)), 25);
    assert_eq!(
        stack.bytes(),
        begin + 2 * list + head40 + line(41) + line(42)
    );
}

#[test]
fn a_document_without_parameters_holds_no_head_of_its_own() {
    // As before the block: a state's list counts its chunks alone.
    let texts = [canonical(&[], 40), canonical(&[], 41), canonical(&[], 42)];
    let mut stack = begun(&texts[0]);
    stack.edit(prepared(&texts[1]), 11);
    stack.edit(prepared(&texts[2]), 12);
    assert_eq!(
        stack.bytes(),
        texts[0].len() + LIST_BYTES + ENTRY_BYTES + block(41).len() + CHUNK_BYTES
    );
    // A block added, then taken away, each a state of its own.
    let w = r#"{"name": "w", "kind": "number", "value": 1e3}"#;
    let with = canonical(&[r#"{"name": "w", "kind": "number", "value": 1000}"#], 42);
    let read_with = read(canonical(&[w], 42).as_bytes()).unwrap();
    assert_eq!(write(&read_with).unwrap(), with);
    stack.edit(prepared(&with), 13);
    stack.edit(prepared(&texts[2]), 14);
    for (revision, back) in (15..).zip([
        with.as_str(),
        texts[2].as_str(),
        texts[1].as_str(),
        texts[0].as_str(),
    ]) {
        let restored = stack.undo(None, revision).unwrap();
        assert_eq!(String::from_utf8(restored.text.to_vec()).unwrap(), back);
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
fn a_parameter_changed_through_replace_text_is_undone_and_redone_byte_for_byte_at_new_revisions() {
    // FreeCAD's testIssue4649, a binding kept through undo and redo (src/Mod/Test/
    // Document.py:1765).
    let w40 = r#"{"name": "width", "kind": "length", "value": 40}"#;
    let begin = canonical(&[w40], 40);
    let f = opened(&begin);
    answer(f.sessions.begin(&f.id)).result.unwrap();
    // The value, then a note, each a state: given as one line, held in canonical form.
    f.replace(&one_line(
        r#"[{"name": "width", "kind": "length", "value": 5e1}]"#,
    ));
    f.replace(&one_line(
        r#"[{"name": "width", "kind": "length", "value": 50, "note": "Along y"}]"#,
    ));
    let texts = [
        begin.clone(),
        canonical(&[r#"{"name": "width", "kind": "length", "value": 50}"#], 40),
        canonical(
            &[r#"{"name": "width", "kind": "length", "value": 50, "note": "Along y"}"#],
            40,
        ),
    ];
    let (now, mut revision) = f.text();
    assert_eq!(now, texts[2]);
    for back in [1, 0] {
        let response = answer(f.sessions.undo(&f.id, revision, None));
        response.result.unwrap();
        let (text, after) = f.text();
        assert_eq!(text, texts[back], "undone to {back}");
        assert!(after > revision, "{after:?} after {revision:?}");
        revision = after;
    }
    for forward in [1, 2] {
        let response = answer(f.sessions.redo(&f.id, revision, None));
        response.result.unwrap();
        let (text, after) = f.text();
        assert_eq!(text, texts[forward], "redone to {forward}");
        assert!(after > revision, "{after:?} after {revision:?}");
        revision = after;
    }
}

// Hostile blocks.

#[test]
fn a_note_or_expression_of_any_characters_is_written_escaped_and_read_back_as_itself() {
    // A line break, a tab, a bidirectional control, a line separator, and a quote: each
    // escaped as D7 escapes a string, so the parameter keeps one line.
    let text = one_line(
        r#"[{"name": "w", "kind": "length", "value": "=w\u0007\u202e", "note": "a\nb\t\u202e\u2028\"c\""}]"#,
    );
    let document = read(text.as_bytes()).unwrap();
    let parameter = &document.parameters[0];
    assert_eq!(
        parameter.value,
        ParameterValue::Expression("=w\u{7}\u{202e}".to_owned())
    );
    assert_eq!(
        parameter.note.as_deref(),
        Some("a\nb\t\u{202e}\u{2028}\"c\"")
    );
    let written = write(&document).unwrap();
    assert_eq!(
        written,
        canonical(
            &[
                r#"{"name": "w", "kind": "length", "value": "=w\u0007\u202e", "note": "a\nb\t\u202e\u2028\"c\""}"#
            ],
            40
        )
    );
    assert_eq!(read(written.as_bytes()).unwrap(), document);
}

#[test]
fn an_expression_far_past_the_languages_limit_is_held_as_given_for_the_gate() {
    // The reader keeps it; the gate refuses it (section 2.6).
    let long = format!("={}", "1+".repeat(100_000) + "1");
    let text = one_line(&format!(
        r#"[{{"name": "n", "kind": "number", "value": "{long}"}}]"#
    ));
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        document.parameters[0].value,
        ParameterValue::Expression(long.clone())
    );
    assert_eq!(
        read(write(&document).unwrap().as_bytes()).unwrap(),
        document
    );
}

#[test]
fn ten_thousand_parameters_are_read_written_and_held_by_undo_in_order() {
    // The reader holds no count: more than the 1000 a document may have is the gate's to
    // refuse (section 4.2).
    let lines: Vec<String> = (0..10_000)
        .map(|i| format!(r#"{{"name": "p{i}", "kind": "number", "value": {i}}}"#))
        .collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let text = canonical(&refs, 40);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(document.parameters.len(), 10_000);
    assert_eq!(document.parameters[9_999].name, "p9999");
    assert_eq!(write(&document).unwrap(), text);
    let keys = parameter_keys(&document.parameters);
    assert_eq!(keys[1234], "p1234");
    let mut stack = begun(&text);
    stack.edit(prepared(&text), 11);
    let fewer = canonical(&refs[..9_999], 40);
    stack.edit(prepared(&fewer), 12);
    let restored = stack.undo(None, 13).unwrap();
    assert_eq!(String::from_utf8(restored.text.to_vec()).unwrap(), text);
}

#[test]
fn a_document_whose_parameters_take_it_to_the_limit_is_prepared_and_one_byte_more_is_refused() {
    use silico_core::document::json::MAX_DOCUMENT_LEN;
    let mut document = read(
        canonical(
            &[r#"{"name": "w", "kind": "length", "value": 40, "note": ""}"#],
            40,
        )
        .as_bytes(),
    )
    .unwrap();
    let empty = write(&document).unwrap().len();
    document.parameters[0].note = Some("x".repeat(MAX_DOCUMENT_LEN - empty));
    let written = write(&document).unwrap();
    assert_eq!(written.len(), MAX_DOCUMENT_LEN);
    assert_eq!(Prepared::of(&document).unwrap().text(), written);
    // With no features, the head alone.
    let mut bare = document.clone();
    bare.features.clear();
    assert_eq!(Prepared::of(&bare).unwrap().text(), write(&bare).unwrap());
    document.parameters[0].note = Some("x".repeat(MAX_DOCUMENT_LEN - empty + 1));
    let refused = Prepared::of(&document).unwrap_err();
    assert_eq!(
        refused.message(),
        write(&document).unwrap_err().message(),
        "refused otherwise than write refuses it"
    );
    // The head alone past the limit, refused alike.
    document.features.clear();
    document.parameters[0].note = Some("x".repeat(MAX_DOCUMENT_LEN));
    assert_eq!(
        Prepared::of(&document).unwrap_err().message(),
        write(&document).unwrap_err().message()
    );
}
