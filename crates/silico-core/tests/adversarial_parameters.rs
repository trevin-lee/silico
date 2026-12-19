//! Hostile inputs for M7.2's `parameters` block (docs/design/m7.0-parameters.md, sections
//! 3.1, 4, 5.5, and 6.4): its reader, writer, and undo; its gate; and `outline` and `diff`.
//! Each expected value comes from outside the code under test: a plain Levenshtein
//! distance for the candidates, Rust's own IEEE arithmetic for the never-rounded values,
//! the design's rules re-implemented for `diff`'s order, and decimals worked by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::cache::Cache;
use silico_core::command::{Revision, SessionId, Sessions, outline};
use silico_core::document::json::Plain;
use silico_core::document::undo::{After, Prepared, UNDO_BYTES, UndoStack};
use silico_core::document::{
    Angle, Checked, Decimal, Document, FeatureId, Length, NamingScheme, Parameter, ParameterChange,
    ParameterField, ParameterKind, ParameterValue, diff_parameters, evaluate_parameters, read,
    validate, write,
};
use silico_core::expr::{Unit, is_reserved};
use silico_core::fake::FakeKernel;
use tempfile::TempDir;

use crate::sessions::answer;

/// A parameter's JSON: `value` as written (a number, or a string with its quotes).
fn p(name: &str, kind: &str, value: &str) -> String {
    format!(r#"{{"name": "{name}", "kind": "{kind}", "value": {value}}}"#)
}

/// A document of `parameters` and one box 40 long, on one line.
fn document_with(parameters: &[String]) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "parameters": [{}], "features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}}]}}"#,
        NamingScheme::NUMBER,
        parameters.join(", ")
    )
}

fn doc(parameters: &[String]) -> Document {
    read(document_with(parameters).as_bytes()).unwrap()
}

/// Each refusal of the gate, as (code, path).
fn refusals(parameters: &[String]) -> Vec<(ErrorCode, String, String)> {
    let invalid = validate(&doc(parameters)).unwrap_err();
    invalid
        .errors()
        .iter()
        .map(|e| {
            (
                e.code(),
                e.parameter().unwrap_or("").to_owned(),
                e.message().to_owned(),
            )
        })
        .collect()
}

fn config(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x7a2a_3e11),
        ..ProptestConfig::default()
    }
}

// ------------------------------------------------------------------ names the gate refuses

#[test]
fn a_parameter_reading_one_whose_name_is_one_byte_too_long_is_not_refused_again() {
    // A 65-byte name is refused for its length (section 4.2), but the expression language
    // reads a word of any length as a name, so `h` reads it. The gate's own rule (a reader
    // of a parameter that was refused, or whose name is, isn't refused again, so one cause
    // is reported once, parameter_gate.rs) says h is left alone, as it is for a reserved,
    // repeated, or case-twinned name.
    // Fixed: the gate keeps each name refused for its spelling, and a reader of one is left
    // alone; was: h refused as reference_broken, "reads www…w, which no parameter is
    // named", though parameter 0 is named exactly that, so an agent told so added a second
    // parameter of that name, refused for the same reason.
    let long = "w".repeat(65);
    let errors = refusals(&[
        p(&long, "length", "40"),
        p("h", "length", &format!("\"={long} * 2\"")),
    ]);
    let paths: Vec<(ErrorCode, &str)> = errors.iter().map(|(c, p, _)| (*c, p.as_str())).collect();
    assert_eq!(
        paths,
        [(ErrorCode::InvalidInput, "parameters.0.name")],
        "{errors:#?}"
    );
}

#[test]
fn a_name_exactly_sixty_four_bytes_long_is_taken_and_read() {
    let name = format!("_{}", "Z9".repeat(31)) + "x";
    assert_eq!(name.len(), 64);
    let document = doc(&[
        p(&name, "length", "1.5"),
        p("h", "length", &format!("\"={name} * 2\"")),
    ]);
    let checked = Checked::new(document).unwrap();
    let values: BTreeMap<&str, u64> = checked
        .parameters()
        .iter()
        .map(|(n, q)| (n.as_str(), q.value.to_bits()))
        .collect();
    assert_eq!(values["h"], 3.0f64.to_bits());
}

// ------------------------------------------------------- a number past the exponent's cap

#[test]
fn a_numbers_long_mantissa_and_large_negative_exponent_are_read_to_its_own_value() {
    // 1 and 1,048,581 zeros, times 10^-1,048,586: 10^-5, 0.00001, a plain decimal of seven
    // characters, well inside a literal's bounds (section 2.1). The file allows it: 1 MB of
    // a 16 MB document. An expression's 1,000 bytes can't reach the cap; a `number`
    // parameter's JSON number can.
    // Fixed: the exponent's cap (lex.rs EXPONENT_CAP) is 2^40, past any text's length; was:
    // 2^20, and "past it, every literal's plain decimal is longer than 32 characters
    // whatever its digits" is false once the mantissa itself is longer than the cap, so it
    // read 10^1,048,581 * 10^-1,048,576: 100000, ten billion times the value written, and
    // the document was taken and saved as 100000.
    let text = format!("1{}e-1048586", "0".repeat(1_048_581));
    assert_eq!(
        Decimal::parse(&text).map(|d| d.plain().to_owned()),
        Ok("0.00001".to_owned())
    );
}

#[test]
fn a_numbers_long_fraction_and_large_exponent_are_read_to_its_own_value() {
    // 0.(1,048,580 zeros)1 times 10^1,048,582: 10, by hand.
    // Fixed with the cap above; was: read as 0.(…)1 times 10^1,048,576, 0.00001.
    let text = format!("0.{}1e1048582", "0".repeat(1_048_580));
    assert_eq!(
        Decimal::parse(&text).map(|d| d.plain().to_owned()),
        Ok("10".to_owned())
    );
}

#[test]
fn a_number_near_the_documents_own_size_is_read_to_its_own_value() {
    // 1 and 16,700,000 zeros, times 10^-16,700,005: 10^-5, by hand. A document may be
    // 16,777,216 bytes, and this one, its number with the few hundred bytes about it, is
    // within them: the exponent's cap must lie past every mantissa a document holds, not
    // only past a megabyte's.
    let text = format!("1{}e-16700005", "0".repeat(16_700_000));
    assert_eq!(
        Decimal::parse(&text).map(|d| d.plain().to_owned()),
        Ok("0.00001".to_owned())
    );
    let document = doc(&[p("n", "number", &text)]);
    assert_eq!(
        document.parameters[0].value.written(),
        Plain::Number("0.00001".to_owned())
    );
}

#[test]
fn a_number_parameter_written_with_a_megabyte_mantissa_is_read_by_the_document_to_its_value() {
    // The same through the reader: the document must hold 0.00001, or refuse it; never
    // 100000.
    // Fixed with the cap above; was: read took it and held 100000, so `silico fmt` wrote
    // "value": 100000.
    let text = format!("1{}e-1048586", "0".repeat(1_048_581));
    let document = doc(&[p("n", "number", &text)]);
    assert_eq!(
        document.parameters[0].value.written(),
        Plain::Number("0.00001".to_owned())
    );
}

#[test]
fn a_length_parameter_with_a_megabyte_mantissa_is_read_exactly() {
    // A length's reader holds its exponent to 2^40, which no file reaches: 0.00001 mm is
    // 10 nm.
    let text = format!("1{}e-1048586", "0".repeat(1_048_581));
    let document = doc(&[p("w", "length", &text)]);
    assert_eq!(
        document.parameters[0].value,
        ParameterValue::Length(Length::from_nm(10))
    );
}

#[test]
fn a_number_at_the_exponent_edges_is_read_or_refused_by_its_plain_decimal() {
    let plain = |text: &str| Decimal::parse(text).map(|d| d.plain().to_owned());
    // A zero of any exponent is 0; a minus zero refused however written.
    assert_eq!(plain("0e-99999999999999999999999"), Ok("0".to_owned()));
    assert_eq!(plain("0.000e99999999999999999999"), Ok("0".to_owned()));
    assert_eq!(
        plain("-0e5"),
        Err(silico_core::document::DecimalError::NegativeZero)
    );
    assert_eq!(
        plain("-0.0E-0"),
        Err(silico_core::document::DecimalError::NegativeZero)
    );
    // An exponent's leading zeros change nothing.
    assert_eq!(plain("1e+000000000000000000000000001"), Ok("10".to_owned()));
    // The bounds: 1e31 is 32 characters, 1e32 is 33; 1e-30 is 32, 1.5e-30 is 33.
    assert_eq!(plain("1e31").map(|p| p.len()), Ok(32));
    assert_eq!(
        plain("1e32"),
        Err(silico_core::document::DecimalError::Plain)
    );
    assert_eq!(plain("1e-30").map(|p| p.len()), Ok(32));
    assert_eq!(
        plain("1.5e-30"),
        Err(silico_core::document::DecimalError::Plain)
    );
    // 17 significant digits, however many zeros round them; a leading zero isn't JSON.
    assert_eq!(
        plain("012"),
        Err(silico_core::document::DecimalError::Malformed)
    );
    assert_eq!(
        plain("12345678901234567.000e0"),
        Ok("12345678901234567".to_owned())
    );
    assert_eq!(
        plain("1.2345678901234567e-10"),
        Ok("0.00000000012345678901234567".to_owned())
    );
    assert_eq!(
        plain("1.23456789012345678"),
        Err(silico_core::document::DecimalError::Digits)
    );
}

// ------------------------------------------------------------------ reader shapes

#[test]
fn a_parameters_key_written_twice_or_the_block_twice_is_refused_by_the_reader() {
    for text in [
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "a", "name": "b", "kind": "length", "value": 1}], "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "a", "kind": "length", "value": 1, "value": 2}], "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [], "parameters": [{"name": "a", "kind": "length", "value": 1}], "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": null, "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "a", "kind": "length", "value": 1, "note": null}], "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "a", "kind": "Length", "value": 1}], "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "a", "kind": "number", "value": [1]}], "features": []}"#,
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "a", "kind": "number", "value": true}], "features": []}"#,
    ] {
        let error = read(text.as_bytes()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}: {error:?}");
        assert_eq!(error.feature(), None, "{text}: {error:?}");
        assert!(error.suggestion().is_some(), "{text}: {error:?}");
        assert!(error.message().contains("line 1"), "{text}: {error:?}");
    }
}

#[test]
fn a_block_after_the_features_is_read_and_written_before_them() {
    let text = r#"{"features": [], "parameters": [{"note": "n", "value": 2, "kind": "number", "name": "a"}], "naming": 11, "units": {"length": "mm", "resolution": "1nm"}, "silico": 1}"#;
    let document = read(text.as_bytes()).unwrap();
    let written = write(&document).unwrap();
    assert!(
        written.find("\"parameters\"").unwrap() < written.find("\"features\"").unwrap(),
        "{written}"
    );
    assert!(
        written.contains(r#"{"name": "a", "kind": "number", "value": 2, "note": "n"}"#),
        "{written}"
    );
    assert_eq!(read(written.as_bytes()).unwrap(), document);
}

// ----------------------------------------------------------------- the gate at scale

#[test]
fn a_cycle_of_a_thousand_parameters_is_refused_once_quickly() {
    let parameters: Vec<String> = (0..1000)
        .map(|i| {
            p(
                &format!("p{i:04}"),
                "length",
                &format!("\"=p{:04} + 1 mm\"", (i + 1) % 1000),
            )
        })
        .collect();
    let started = Instant::now();
    let errors = refusals(&parameters);
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(errors.len(), 1, "{:#?}", &errors[..errors.len().min(3)]);
    let (code, path, message) = &errors[0];
    assert_eq!(*code, ErrorCode::InvalidInput);
    assert_eq!(path, "parameters.p0000.value");
    // Round it once from p0000, each member named.
    assert!(
        message.starts_with("parameters p0000, p0001, p0002"),
        "{}",
        &message[..80]
    );
    assert!(
        message.ends_with(r#"p0999 = "=p0000 + 1 mm""#),
        "{}",
        &message[message.len() - 80..]
    );
}

#[test]
fn a_thousand_parameters_each_reading_a_hundred_and_forty_and_each_refused_stay_quick() {
    // 140 lengths, then 860 numbers each reading all 140 (a length: refused, each refusal's
    // cause naming all 140 with their values, made at once, not only for those listed).
    let mut parameters: Vec<String> = (0..140)
        .map(|i| p(&format!("a{i:03}"), "length", &format!("{}", i + 1)))
        .collect();
    let sum: Vec<String> = (0..140).map(|i| format!("a{i:03}")).collect();
    let sum = sum.join(" + ");
    assert!(sum.len() < 1000);
    for i in 0..860 {
        parameters.push(p(&format!("n{i:03}"), "number", &format!("\"={sum}\"")));
    }
    let document = doc(&parameters);
    let started = Instant::now();
    let invalid = validate(&document).unwrap_err();
    let values = evaluate_parameters(&document.parameters);
    let elapsed = started.elapsed();
    assert_eq!(invalid.total(), 860);
    assert!(values[..140].iter().all(Option::is_some));
    assert!(values[140..].iter().all(Option::is_none));
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
}

// -------------------------------------------------------- candidates: a plain Levenshtein

/// The edits from `a` to `b`: insertions, deletions, substitutions, by bytes.
fn levenshtein(a: &[u8], b: &[u8]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut next = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            let substitute = row[j] + usize::from(x != y);
            next.push(substitute.min(row[j + 1] + 1).min(next[j] + 1));
        }
        row = next;
    }
    row[b.len()]
}

/// A name of `a`, `b`, `_`, `0`, `1`, short or long: no reserved word is spelled so.
fn lower_name() -> impl Strategy<Value = String> {
    prop_oneof![
        proptest::string::string_regex("[ab_][ab_01]{0,6}").unwrap(),
        proptest::string::string_regex("[ab_][ab_01]{50,63}").unwrap(),
    ]
}

/// An edit to a name: at a place (taken modulo its length), insert, delete, or substitute.
fn edit() -> impl Strategy<Value = (u8, usize, char)> {
    (
        0u8..3,
        0usize..64,
        prop_oneof![
            Just('a'),
            Just('b'),
            Just('A'),
            Just('B'),
            Just('_'),
            Just('1')
        ],
    )
}

fn edited(name: &str, edits: &[(u8, usize, char)]) -> String {
    let mut chars: Vec<char> = name.chars().collect();
    for &(op, at, c) in edits {
        match op {
            0 => {
                let at = at % (chars.len() + 1);
                chars.insert(at, c);
            }
            1 if !chars.is_empty() => {
                let at = at % chars.len();
                chars.remove(at);
            }
            _ if !chars.is_empty() => {
                let at = at % chars.len();
                chars[at] = c;
            }
            _ => chars.push(c),
        }
    }
    chars.into_iter().collect()
}

proptest! {
    #![proptest_config(config(1500))]

    /// A name no parameter has is `reference_broken`, its candidates every parameter within
    /// two edits of it after lower-casing, nearest first, ties in list order, at most five
    /// (section 4.3), as a plain Levenshtein distance finds them: the gate's banded table
    /// must agree with the full one on every pair.
    #[test]
    fn an_unknown_names_candidates_are_those_a_full_edit_distance_finds(
        names in prop::collection::btree_set(lower_name(), 1..14),
        pick in any::<prop::sample::Index>(),
        edits in prop::collection::vec(edit(), 0..4),
        shuffle in any::<u64>(),
    ) {
        let mut names: Vec<String> = names.into_iter().collect();
        // A list order of its own, from `shuffle`.
        names.sort_by_key(|n| {
            let mut h = shuffle;
            for b in n.bytes() {
                h = h.wrapping_mul(0x100_0000_01b3).wrapping_add(u64::from(b));
            }
            h
        });
        let unknown = edited(&names[pick.index(names.len())], &edits);
        prop_assume!(silico_core::document::well_formed_name(&unknown));
        prop_assume!(!is_reserved(&unknown));
        prop_assume!(!names.contains(&unknown) && unknown != "zq");
        let mut parameters: Vec<String> =
            names.iter().map(|n| p(n, "number", "1")).collect();
        parameters.push(p("zq", "number", &format!("\"={unknown}\"")));
        let mut all = names.clone();
        all.push("zq".to_owned());
        let wanted = unknown.to_ascii_lowercase();
        let mut near: Vec<(usize, usize, &str)> = all
            .iter()
            .enumerate()
            .filter_map(|(at, n)| {
                let d = levenshtein(wanted.as_bytes(), n.to_ascii_lowercase().as_bytes());
                (d <= 2).then_some((d, at, n.as_str()))
            })
            .collect();
        near.sort_by_key(|&(d, at, _)| (d, at));
        let expected: Vec<String> =
            near.into_iter().take(5).map(|(_, _, n)| n.to_owned()).collect();

        let invalid = validate(&doc(&parameters)).unwrap_err();
        prop_assert_eq!(invalid.errors().len(), 1, "{:#?}", invalid.errors());
        let error = &invalid.errors()[0];
        prop_assert_eq!(error.code(), ErrorCode::ReferenceBroken);
        prop_assert_eq!(error.parameter(), Some("parameters.zq.value"));
        prop_assert_eq!(error.candidates(), expected.as_slice());
    }
}

// --------------------------------------------- values: never rounded, in any list order

/// A parameter of a generated DAG: a leaf's text, or an operation on two earlier ones.
#[derive(Debug, Clone)]
enum Made {
    Length(i64),
    Number(String),
    Op(u8, usize, usize),
}

fn made() -> impl Strategy<Value = Made> {
    prop_oneof![
        (-1_000_000_000i64..=1_000_000_000).prop_map(Made::Length),
        proptest::string::string_regex("[1-9][0-9]{0,4}(\\.[0-9]{1,5})?")
            .unwrap()
            .prop_map(Made::Number),
        (0u8..4, any::<usize>(), any::<usize>()).prop_map(|(o, a, b)| Made::Op(o, a, b)),
        (0u8..4, any::<usize>(), any::<usize>()).prop_map(|(o, a, b)| Made::Op(o, a, b)),
    ]
}

/// The parameters `made` gives, each `p<i>`, as (kind, value's JSON, expected value), the
/// expected value worked out by Rust's own IEEE arithmetic; none if one isn't finite or
/// divides by zero.
fn worked(made: &[Made]) -> Option<Vec<(bool, String, f64)>> {
    // (is a length, value's JSON, value)
    let mut out: Vec<(bool, String, f64)> = Vec::new();
    for (i, m) in made.iter().enumerate() {
        let entry = match m {
            Made::Length(nm) => {
                let text = Length::from_nm(*nm).to_string();
                let value: f64 = text.parse().unwrap();
                (true, text, value)
            }
            Made::Number(text) => (false, text.clone(), text.parse().unwrap()),
            Made::Op(op, a, b) => {
                if i == 0 {
                    (true, "1".to_owned(), 1.0)
                } else {
                    let (a, b) = (a % i, b % i);
                    let (la, _, x) = out[a].clone();
                    let (lb, _, y) = out[b].clone();
                    // Each operation the units allow: + and - of one kind, a length times
                    // or over a number, a number times or over a number, a length over a
                    // length; anything else, *.
                    let op = match (op, la, lb) {
                        (0 | 1, l, m) if l == m => *op,
                        (3, true, true) | (3, _, false) => 3,
                        _ if !(la && lb) => 2,
                        _ => 3,
                    };
                    let (length, symbol, value) = match op {
                        0 => (la, "+", x + y),
                        1 => (la, "-", x - y),
                        2 => (la || lb, "*", x * y),
                        _ => {
                            if y == 0.0 {
                                return None;
                            }
                            (la && !lb, "/", x / y)
                        }
                    };
                    if !value.is_finite() {
                        return None;
                    }
                    (length, format!("\"=p{a} {symbol} p{b}\""), value)
                }
            }
        };
        out.push(entry);
    }
    Some(out)
}

proptest! {
    #![proptest_config(config(1000))]

    /// Every parameter is evaluated after those it reads, to exactly the f64 its operations
    /// give, never rounded (section 2.7), whatever order the list is in: Rust's IEEE
    /// arithmetic on the same decimals gives the expected bits, and `evaluate_parameters`
    /// (outline's) agrees with the gate.
    #[test]
    fn each_value_is_its_ieee_arithmetic_in_any_list_order(
        made in prop::collection::vec(made(), 1..30),
        order in Just((0..30usize).collect::<Vec<_>>()).prop_shuffle(),
    ) {
        let Some(worked) = worked(&made) else {
            return Ok(());
        };
        let n = worked.len();
        let order: Vec<usize> = order.into_iter().filter(|&i| i < n).collect();
        let parameters: Vec<String> = order
            .iter()
            .map(|&i| {
                let (length, value, _) = &worked[i];
                p(&format!("p{i}"), if *length { "length" } else { "number" }, value)
            })
            .collect();
        let document = doc(&parameters);
        let checked = Checked::new(document.clone())
            .unwrap_or_else(|e| panic!("{parameters:#?}: {:#?}", e.errors()));
        let got: BTreeMap<String, (Unit, u64)> = checked
            .parameters()
            .iter()
            .map(|(name, q)| (name.clone(), (q.unit, q.value.to_bits())))
            .collect();
        prop_assert_eq!(got.len(), n);
        for (i, (length, _, value)) in worked.iter().enumerate() {
            let unit = if *length { Unit::LENGTH } else { Unit::NONE };
            prop_assert_eq!(
                got[&format!("p{i}")],
                (unit, value.to_bits()),
                "p{} of {:?}", i, parameters
            );
        }
        // In list order, as the gate's.
        let names: Vec<&str> = checked.parameters().iter().map(|(n, _)| n.as_str()).collect();
        let listed: Vec<String> = order.iter().map(|i| format!("p{i}")).collect();
        prop_assert_eq!(names, listed.iter().map(String::as_str).collect::<Vec<_>>());
        let best: Vec<Option<u64>> = evaluate_parameters(&document.parameters)
            .into_iter()
            .map(|q| q.map(|q| q.value.to_bits()))
            .collect();
        let gated: Vec<Option<u64>> =
            checked.parameters().iter().map(|(_, q)| Some(q.value.to_bits())).collect();
        prop_assert_eq!(best, gated);
    }
}

// ---------------------------------------------- any block: written, read back, outlined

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
                Just('a'),
                Just(' '),
                Just('='),
            ],
            0..12
        )
        .prop_map(String::from_iter),
        proptest::string::string_regex("[A-Za-z_][A-Za-z0-9_]{0,8}").unwrap(),
    ]
}

fn any_value() -> impl Strategy<Value = (ParameterKind, ParameterValue)> {
    prop_oneof![
        (i64::MIN + 1..=i64::MAX).prop_map(|nm| (
            ParameterKind::Length,
            ParameterValue::Length(Length::from_nm(nm))
        )),
        (i64::MIN + 1..=i64::MAX).prop_map(|nd| (
            ParameterKind::Angle,
            ParameterValue::Angle(Angle::from_ndeg(nd))
        )),
        proptest::string::string_regex("-?[1-9][0-9]{0,16}(\\.[0-9]{1,3})?(e-?[0-9]{1,2})?")
            .unwrap()
            .prop_filter_map("a literal", |text| Decimal::parse(&text).ok())
            .prop_map(|d| (ParameterKind::Number, ParameterValue::Number(d))),
        (
            prop_oneof![
                Just(ParameterKind::Length),
                Just(ParameterKind::Angle),
                Just(ParameterKind::Number)
            ],
            any_text()
        )
            .prop_map(|(kind, text)| (kind, ParameterValue::expression(&format!("={text}")))),
        (
            prop_oneof![Just(ParameterKind::Length), Just(ParameterKind::Number)],
            prop_oneof![
                Just("=(w - 8) / 2"),
                Just("=w  *2"),
                Just("= 1e3 mm"),
                Just("=max( w , 2 mm )"),
                Just("=-2 ^ 2")
            ]
        )
            .prop_map(|(kind, text)| (kind, ParameterValue::expression(text))),
    ]
}

fn any_parameter() -> impl Strategy<Value = Parameter> {
    (any_text(), any_value(), prop::option::of(any_text())).prop_map(
        |(name, (kind, value), note)| Parameter {
            name,
            kind,
            value,
            note,
        },
    )
}

proptest! {
    #![proptest_config(config(1500))]

    /// Any block, the gate's or not: written, read back as itself, and written to the same
    /// bytes; prepared for undo as written; diffed against itself as nothing; and outlined a
    /// line `parameters`, then a line each, and a line for each note (section 6.4), so no
    /// name, value, or note breaks a line.
    #[test]
    fn any_block_round_trips_and_outlines_a_line_a_parameter(
        parameters in prop::collection::vec(any_parameter(), 1..8),
    ) {
        let mut document = doc(&[]);
        document.parameters = parameters;
        let text = write(&document).unwrap();
        let back = read(text.as_bytes()).unwrap();
        prop_assert_eq!(&back, &document);
        prop_assert_eq!(write(&back).unwrap(), text.clone());
        prop_assert_eq!(Prepared::of(&document).unwrap().text(), text);
        prop_assert!(diff_parameters(&document, &back).is_empty());
        let outlined = outline(&document);
        let block: Vec<&str> = outlined
            .lines()
            .take_while(|line| !line.starts_with("k7f2qx3m "))
            .collect();
        let notes = document.parameters.iter().filter(|p| p.note.is_some()).count();
        prop_assert_eq!(block.len(), 1 + document.parameters.len() + notes, "{}", outlined);
        prop_assert_eq!(block[0], "parameters");
        // Gated or not, the gate answers without a panic, and evaluate gives a value or
        // none for each.
        let _ = validate(&document);
        prop_assert_eq!(evaluate_parameters(&document.parameters).len(), document.parameters.len());
    }
}

// --------------------------------------------------------- diff: the design's own order

/// The changes from `from` to `to`, each list of unique names, as section 6.4 and
/// `diff`'s rule give them: in `to`'s order each added (place null to its index) or moved
/// (its rank among the names both hold changed) and then its fields, kind, value, note,
/// that changed; then each removed in `from`'s order.
fn expected_diff(from: &[Parameter], to: &[Parameter]) -> Vec<ParameterChange> {
    let in_from: BTreeMap<&str, usize> = from
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.as_str(), i))
        .collect();
    let in_to: BTreeMap<&str, usize> = to
        .iter()
        .enumerate()
        .map(|(i, p)| (p.name.as_str(), i))
        .collect();
    let common_from: Vec<&str> = from
        .iter()
        .map(|p| p.name.as_str())
        .filter(|n| in_to.contains_key(n))
        .collect();
    let common_to: Vec<&str> = to
        .iter()
        .map(|p| p.name.as_str())
        .filter(|n| in_from.contains_key(n))
        .collect();
    let place = |i: usize| Plain::Number(i.to_string());
    let note = |p: &Parameter| p.note.clone().map_or(Plain::Null, Plain::String);
    let mut out = Vec::new();
    for (at, after) in to.iter().enumerate() {
        let name = after.name.as_str();
        let Some(&was) = in_from.get(name) else {
            out.push(ParameterChange {
                parameter: name.to_owned(),
                field: None,
                before: Plain::Null,
                after: place(at),
            });
            continue;
        };
        let rank = |list: &[&str]| list.iter().position(|n| *n == name);
        if rank(&common_from) != rank(&common_to) {
            out.push(ParameterChange {
                parameter: name.to_owned(),
                field: None,
                before: place(was),
                after: place(at),
            });
        }
        let before = &from[was];
        for (field, a, b) in [
            (
                ParameterField::Kind,
                Plain::String(before.kind.as_str().to_owned()),
                Plain::String(after.kind.as_str().to_owned()),
            ),
            (
                ParameterField::Value,
                before.value.written(),
                after.value.written(),
            ),
            (ParameterField::Note, note(before), note(after)),
        ] {
            if a != b {
                out.push(ParameterChange {
                    parameter: name.to_owned(),
                    field: Some(field),
                    before: a,
                    after: b,
                });
            }
        }
    }
    for (at, before) in from.iter().enumerate() {
        if !in_to.contains_key(before.name.as_str()) {
            out.push(ParameterChange {
                parameter: before.name.clone(),
                field: None,
                before: place(at),
                after: Plain::Null,
            });
        }
    }
    out
}

fn small_side() -> impl Strategy<Value = Vec<Parameter>> {
    prop::collection::btree_map(
        0u8..8,
        (
            prop_oneof![Just(ParameterKind::Length), Just(ParameterKind::Number)],
            0i64..3,
            prop::option::of(prop_oneof![Just("x"), Just("y")]),
            any::<u16>(),
        ),
        0..8,
    )
    .prop_map(|map| {
        let mut list: Vec<(u16, Parameter)> = map
            .into_iter()
            .map(|(name, (kind, value, note, order))| {
                let value = match kind {
                    ParameterKind::Number => {
                        ParameterValue::Number(Decimal::parse(&value.to_string()).unwrap())
                    }
                    _ => ParameterValue::Length(Length::from_nm(value * 1_000_000)),
                };
                (
                    order,
                    Parameter {
                        name: format!("q{name}"),
                        kind,
                        value,
                        note: note.map(str::to_owned),
                    },
                )
            })
            .collect();
        list.sort_by_key(|(order, p)| (*order, p.name.clone()));
        list.into_iter().map(|(_, p)| p).collect()
    })
}

proptest! {
    #![proptest_config(config(2000))]

    #[test]
    fn diff_lists_each_parameters_change_in_the_designs_order(
        from in small_side(),
        to in small_side(),
    ) {
        let mut a = doc(&[]);
        a.parameters = from.clone();
        let mut b = doc(&[]);
        b.parameters = to.clone();
        prop_assert_eq!(diff_parameters(&a, &b), expected_diff(&from, &to));
    }
}

// ------------------------------------------------------------------ undo, any sequence

proptest! {
    #![proptest_config(config(300))]

    /// Any run of states, with and without a block, each undone and redone byte for byte,
    /// the head shared or not.
    #[test]
    fn any_run_of_blocks_is_undone_and_redone_byte_for_byte(
        sides in prop::collection::vec(small_side(), 1..10),
    ) {
        let texts: Vec<String> = sides
            .into_iter()
            .map(|parameters| {
                let mut document = doc(&[]);
                document.parameters = parameters;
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

/// The text before the features' array.
fn head_of(text: &str) -> &str {
    &text[..text.find("\"features\"").unwrap()]
}

#[test]
fn a_features_suppression_undo_and_save_keep_the_block_byte_for_byte() {
    let written = write(&doc(&[
        p("w", "length", r#""=( h-8 )/2""#),
        p("h", "length", "40"),
        r#"{"name": "note_d", "kind": "number", "value": 1e3, "note": "a \"q\"\u2028"}"#.to_owned(),
    ]))
    .unwrap();
    validate(&read(written.as_bytes()).unwrap()).unwrap();
    let f = Fixture::open(&written);
    let (opened, revision) = f.text();
    assert_eq!(opened, written);
    answer(f.sessions.begin(&f.id)).result.unwrap();
    let response = answer(f.sessions.suppress_feature(
        &f.id,
        revision,
        FeatureId::new("k7f2qx3m").unwrap(),
        true,
    ));
    response.result.unwrap();
    let (suppressed, revision) = f.text();
    assert_ne!(suppressed, written);
    assert_eq!(head_of(&suppressed), head_of(&written));
    answer(f.sessions.undo(&f.id, revision, None))
        .result
        .unwrap();
    let (undone, revision) = f.text();
    assert_eq!(undone, written);
    answer(f.sessions.redo(&f.id, revision, None))
        .result
        .unwrap();
    let (redone, _) = f.text();
    assert_eq!(redone, suppressed);
    answer(f.sessions.commit(&f.id)).result.unwrap();
    assert_eq!(f.disk(), suppressed);
    // A format writes the block as it is.
    answer(f.sessions.format(&f.id, None, true)).result.unwrap();
    assert_eq!(head_of(&f.disk()), head_of(&written));
}
