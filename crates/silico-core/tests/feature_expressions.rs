//! M7.3: expressions in features' fields (docs/design/m7.0-parameters.md, sections 3.2,
//! 4.1, 4.3, 5.1, 5.2, and 6.4): read beside the field, written back in its place, worked
//! out by the gate over the parameters and rounded once before the field's own checks, each
//! refusal naming the expression and the parameters it read; what an edit of a parameter
//! reaches; and the outline's values. Every expected value is worked by hand from the
//! design: messages in its words, values from its arithmetic.

use std::path::PathBuf;
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, ToWire, write as wire};
use silico_core::command::{CheckModel, Revision, SessionId, Sessions, outline};
use silico_core::document::json::{Node, Plain};
use silico_core::document::{
    self, Angle, Before, Checked, Document, FeatureId, Length, NamingScheme, Operation, PadExtent,
    PolarDistribution, net_reach, read, validate, write,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};
use tempfile::TempDir;

use crate::sessions::{answer, id};
use crate::sweeps::{one_side, pad, rectangle};

/// `d`, a length of 40, and `n`, a number of 3: the ruling's parameters (section 10).
const D: &str = r#"{"name": "d", "kind": "length", "value": 40}"#;
const N: &str = r#"{"name": "n", "kind": "number", "value": 3}"#;

/// A document of `parameters` (left out where there are none) and `features`, on one line.
fn text(parameters: &[&str], features: &[String]) -> String {
    let parameters = if parameters.is_empty() {
        String::new()
    } else {
        format!(r#""parameters": [{}], "#, parameters.join(", "))
    };
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, {parameters}"features": [{}]}}"#,
        NamingScheme::NUMBER,
        features.join(", ")
    )
}

/// A 10 × 10 square on XY, `s0000001`, and its pad `p0000001`, `length` long (as written).
fn padded(length: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 10.0, 10.0),
        pad("p0000001", None, "s0000001", &one_side(length)),
    ]
}

/// The box `b0000001` on the square's pad, and a polar pattern of it, `r0000001`, `count`
/// instances over an extent of `angle` about z (each as written).
fn ring(angle: &str, count: &str) -> Vec<String> {
    let mut features = padded("10");
    features.push(format!(
        r#"{{"id": "r0000001", "type": "polar_pattern", "v": 1, "name": "Ring", "base": "p0000001", "copies": {{"type": "solid"}}, "axis": "z", "reversed": false, "distribution": {{"type": "extent", "angle": {angle}}}, "count": {count}, "skip": []}}"#
    ));
    features
}

/// Every refusal the gate gives the document, all listed.
fn refused(parameters: &[&str], features: &[String]) -> Vec<Error> {
    let document = read(text(parameters, features).as_bytes()).unwrap();
    let invalid = validate(&document).unwrap_err();
    assert_eq!(invalid.total(), invalid.errors().len() as u64);
    invalid.errors().to_vec()
}

/// The gate's one refusal of the document.
fn the_refusal(parameters: &[&str], features: &[String]) -> Error {
    let errors = refused(parameters, features);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    errors[0].clone()
}

/// The document, as the gate passes it.
fn taken(parameters: &[&str], features: &[String]) -> Checked {
    let document = read(text(parameters, features).as_bytes()).unwrap();
    Checked::new(document).unwrap_or_else(|e| panic!("{:#?}", e.errors()))
}

/// The pad's length, as a document holds it.
fn pad_length(document: &Document) -> Length {
    match &document.features[1].operation {
        Operation::Pad {
            extent: PadExtent::OneSide { length, .. },
            ..
        } => *length,
        other => panic!("{other:?}"),
    }
}

/// The ring's angle and count, as a document holds them.
fn ring_of(document: &Document) -> (Angle, u32) {
    match &document.features[2].operation {
        Operation::PolarPattern {
            distribution: PolarDistribution::Extent { angle },
            count,
            ..
        } => (*angle, *count),
        other => panic!("{other:?}"),
    }
}

/// `error` as (code, feature, parameter, message, cause, suggestion).
fn said(error: &Error) -> (ErrorCode, &str, &str, &str, Option<&str>, Option<&str>) {
    assert!(error.elements().is_empty(), "{error:?}");
    (
        error.code(),
        error.feature().unwrap_or(""),
        error.parameter().unwrap_or(""),
        error.message(),
        error.cause(),
        error.suggestion(),
    )
}

/// The `n`th JSON example (from 0) of the design's section from `start` to `end`, as it's
/// written there.
fn design_example(start: &str, end: &str, n: usize) -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/m7.0-parameters.md");
    let doc = std::fs::read_to_string(&path).unwrap();
    let section = &doc[doc.find(start).unwrap()..doc.find(end).unwrap()];
    section
        .split("```json\n")
        .nth(n + 1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap()
        .to_owned()
}

fn wired(error: &Error) -> String {
    wire(&error.to_wire(), Layout::Canonical).unwrap()
}

// The ruling's rows (section 10), with `d` a length of 40 and `n` a number of 3.

#[test]
fn a_pads_length_refuses_each_result_with_no_unit_in_the_rulings_words() {
    let no_unit = |expression: &str, cause: Option<&str>, suggested: &str| {
        let error = the_refusal(&[D, N], &padded(&format!("\"{expression}\"")));
        assert_eq!(
            said(&error),
            (
                ErrorCode::InvalidInput,
                "p0000001",
                "extent.length",
                format!("\"{expression}\" has no unit, and extent.length is a length").as_str(),
                cause,
                Some(
                    format!(
                        "give it a unit, as in \"{suggested}\"; a fixed value can be the number alone, which is millimetres"
                    )
                    .as_str()
                ),
            )
        );
    };
    // 40, read no parameter: no cause.
    no_unit("=40", None, "=(40) mm");
    // 3 × 2 = 6.
    no_unit("=n * 2", Some("\"=n * 2\" is 6, from n = 3"), "=(n * 2) mm");
    // (40 − 8) / 40 × 10 = 8, a length over a length: no unit.
    no_unit(
        "=(d - 8) / d * 10",
        Some("\"=(d - 8) / d * 10\" is 8, from d = 40 mm"),
        "=((d - 8) / d * 10) mm",
    );
}

#[test]
fn a_pads_length_takes_a_number_or_a_length_each_its_value_in_the_checked_document() {
    for (length, mm) in [
        ("40", 40),
        ("\"=40 mm\"", 40),
        // 3 × 2 mm.
        ("\"=n * 2 mm\"", 6),
        // (40 − 8) / 40 × 10 mm = 0.8 × 10 mm.
        ("\"=(d - 8) / d * 10 mm\"", 8),
    ] {
        let checked = taken(&[D, N], &padded(length));
        assert_eq!(
            pad_length(checked.document()),
            Length::from_nm(mm * 1_000_000),
            "{length}"
        );
    }
}

#[test]
fn a_polar_patterns_angle_refuses_a_number_and_takes_an_angle() {
    let error = the_refusal(&[D, N], &ring("\"=90\"", "4"));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "r0000001",
            "distribution.angle",
            "\"=90\" has no unit, and distribution.angle is an angle",
            None,
            Some(
                "give it a unit, as in \"=(90) deg\"; a fixed value can be the number alone, which is degrees"
            ),
        )
    );
    // 360 / 3 = 120, with no unit.
    let error = the_refusal(&[D, N], &ring("\"=360 / n\"", "4"));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "r0000001",
            "distribution.angle",
            "\"=360 / n\" has no unit, and distribution.angle is an angle",
            Some("\"=360 / n\" is 120, from n = 3"),
            Some(
                "give it a unit, as in \"=(360 / n) deg\"; a fixed value can be the number alone, which is degrees"
            ),
        )
    );
    // 360° / 3 = 120°.
    let checked = taken(&[D, N], &ring("\"=360 deg / n\"", "4"));
    assert_eq!(
        ring_of(checked.document()),
        (Angle::from_ndeg(120_000_000_000), 4)
    );
}

#[test]
fn n_times_2_gives_6_as_a_number_parameter_and_as_a_count() {
    let k = r#"{"name": "k", "kind": "number", "value": "=n * 2"}"#;
    let checked = taken(&[D, N, k], &ring("360", "\"=n * 2\""));
    assert_eq!(ring_of(checked.document()).1, 6);
    let k = checked.parameters().iter().find(|(name, _)| name == "k");
    assert_eq!(
        k.map(|(_, value)| value.value.to_bits()),
        Some(6f64.to_bits())
    );
}

// Section 4's examples, byte for byte.

#[test]
fn a_length_given_a_unitless_result_is_refused_as_the_designs_example_byte_for_byte() {
    let error = the_refusal(&[D, N], &padded("\"=n * 2\""));
    let example = design_example("### 4.3 Evaluation", "## 5. Rebuild", 0);
    assert_eq!(wired(&error), example);
    assert_eq!(
        example,
        r#"{"code": "invalid_input", "message": "\"=n * 2\" has no unit, and extent.length is a length", "feature": "p0000001", "elements": [], "elements_total": 0, "parameter": "extent.length", "cause": "\"=n * 2\" is 6, from n = 3", "suggestion": "give it a unit, as in \"=(n * 2) mm\"; a fixed value can be the number alone, which is millimetres", "candidates": [], "ranking": [], "advice": null}"#
    );
}

#[test]
fn a_range_refused_after_evaluation_names_the_field_the_parameter_and_0_as_the_designs_example() {
    // The roadmap's: `=width - 40` on a pad's length, at 40.
    let width = r#"{"name": "width", "kind": "length", "value": 40}"#;
    let error = the_refusal(&[width], &padded("\"=width - 40\""));
    let example = design_example("### 4.3 Evaluation", "## 5. Rebuild", 1);
    assert_eq!(wired(&error), example);
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "p0000001",
            "extent.length",
            "pad extent.length must be a length above 0 mm and at most 1000000 mm (a kilometre), got 0",
            Some("\"=width - 40\" is 0 mm, from width = 40 mm"),
            Some("give the pad a valid extent.length"),
        )
    );
}

#[test]
fn an_expression_that_doesnt_read_is_refused_at_its_field_as_the_designs_example_byte_for_byte() {
    let width = r#"{"name": "width", "kind": "length", "value": 40}"#;
    let error = the_refusal(&[width], &padded("\"=(width - 8\""));
    let example = design_example("### 4.1 Reading", "### 4.2", 0);
    assert_eq!(wired(&error), example);
    assert_eq!(
        example,
        r#"{"code": "invalid_input", "message": "\"=(width - 8\" can't be read at column 1: an unclosed parenthesis", "feature": "p0000001", "elements": [], "elements_total": 0, "parameter": "extent.length", "cause": null, "suggestion": "close the parenthesis at column 1", "candidates": [], "ranking": [], "advice": null}"#
    );
    // Kept as given, so written back as given.
    let document = read(text(&[width], &padded("\"=(width - 8\"")).as_bytes()).unwrap();
    assert!(
        write(&document)
            .unwrap()
            .contains(r#""length": "=(width - 8""#)
    );
}

// Counts (decision 1, section 2.7).

#[test]
fn a_count_of_n_over_2_at_5_is_refused_as_not_whole() {
    let n = r#"{"name": "n", "kind": "number", "value": 5}"#;
    let error = the_refusal(&[n], &ring("360", "\"=n / 2\""));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "r0000001",
            "count",
            "\"=n / 2\" is 2.5, and count is a count: a whole number",
            Some("\"=n / 2\" is 2.5, from n = 5"),
            Some("round it, as in \"=round(n / 2)\""),
        )
    );
}

#[test]
fn a_count_past_what_it_holds_or_below_1_is_refused_with_its_expression() {
    // 3 × 2000000000 = 6000000000, past 4294967295, the most a count holds.
    let error = the_refusal(&[N], &ring("360", "\"=n * 2000000000\""));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "r0000001",
            "count",
            "\"=n * 2000000000\" is 6000000000, beyond what count can hold",
            Some("\"=n * 2000000000\" is 6000000000, from n = 3"),
            None,
        )
    );
    // 3 − 5 = −2: the count's own refusal, as of 0, its value the expression's.
    let error = the_refusal(&[N], &ring("360", "\"=n - 5\""));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "r0000001",
            "count",
            "polar_pattern count must be at least 1, got -2",
            Some("\"=n - 5\" is -2, from n = 3"),
            Some(
                "give the polar_pattern a count of 1 or more: the count includes the original, so 1 places no copy"
            ),
        )
    );
    // 3 − 3 = 0: the same refusal, by the field's own check.
    let error = the_refusal(&[N], &ring("360", "\"=n - 3\""));
    assert_eq!(
        (error.message(), error.cause()),
        (
            "polar_pattern count must be at least 1, got 0",
            Some("\"=n - 3\" is 0, from n = 3")
        )
    );
}

// What an expression reads.

#[test]
fn a_name_no_parameter_has_is_reference_broken_at_the_field_with_its_candidates() {
    let width = r#"{"name": "width", "kind": "length", "value": 40}"#;
    let error = the_refusal(&[width], &padded("\"=widht\""));
    assert_eq!(error.code(), ErrorCode::ReferenceBroken);
    assert_eq!(
        (error.feature(), error.parameter(), error.message()),
        (
            Some("p0000001"),
            Some("extent.length"),
            "\"=widht\" reads widht, which no parameter is named"
        )
    );
    assert_eq!(error.candidates(), ["width"]);
}

#[test]
fn a_field_reading_a_refused_parameter_says_nothing_of_its_own_nor_of_its_features_0() {
    // `d` reads a name no parameter has: refused at the parameter, and the pad's length,
    // which reads `d`, has no value, so neither it nor the pad's range (0 is no length a
    // pad may have) is said.
    let d = r#"{"name": "d", "kind": "length", "value": "=zz"}"#;
    let errors = refused(&[d], &padded("\"=d\""));
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        (errors[0].feature(), errors[0].parameter()),
        (None, Some("parameters.d.value"))
    );
    // A field whose expression is refused is said once, at the field, and its 0 not at all;
    // another feature's problem still is.
    let mut features = padded("\"=n * 2\"");
    features.push(r#"{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 0, "width": 1, "height": 1}"#.to_owned());
    let errors = refused(&[N], &features);
    let at: Vec<_> = errors
        .iter()
        .map(|e| (e.feature().unwrap_or(""), e.parameter().unwrap_or("")))
        .collect();
    assert_eq!(at, [("p0000001", "extent.length"), ("k7f2qx3m", "length")]);
}

// The reader's refusals of strings (section 4.1).

/// The reader's refusal of `text`.
fn unread(text: &str) -> Error {
    match read(text.as_bytes()) {
        Err(error) => error,
        Ok(document) => panic!("read: {document:?}"),
    }
}

/// Where `needle`, which `text` holds once, starts in it, as the reader places a value: `at
/// line 1, column N`.
fn at(text: &str, needle: &str) -> String {
    assert_eq!(text.matches(needle).count(), 1, "{needle}");
    format!(", at line 1, column {}", text.find(needle).unwrap() + 1)
}

#[test]
fn a_string_not_an_expression_is_refused_by_its_fields_kind() {
    let length = text(&[], &padded(r#""10""#));
    let error = unread(&length);
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "p0000001",
            "extent.length",
            format!(
                "extent.length is a string, not a length in millimetres or an expression{}",
                at(&length, r#""10""#)
            )
            .as_str(),
            None,
            Some(
                "write a number, such as 10.5, or an expression starting with =, such as \"=width / 2\""
            ),
        )
    );
    let angle = text(&[], &ring(r#""45""#, "4"));
    let error = unread(&angle);
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("distribution.angle"),
            format!(
                "distribution.angle is a string, not an angle in degrees or an expression{}",
                at(&angle, r#""45""#)
            )
            .as_str(),
            Some(
                "write a number, such as 45, or an expression starting with =, such as \"=360 deg / n\""
            ),
        )
    );
    let count = text(&[], &ring("360", r#""4""#));
    let error = unread(&count);
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("count"),
            format!(
                "count is a string, not a count or an expression{}",
                at(&count, r#""4""#)
            )
            .as_str(),
            Some(
                "write a whole number, such as 4, or an expression starting with =, such as \"=n * 2\""
            ),
        )
    );
    let mut features = padded("10");
    features.push(r#"{"id": "e0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": "0.5"}, "reversed": false}"#.to_owned());
    let proportion = text(&[], &features);
    let error = unread(&proportion);
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("method.at"),
            format!(
                "method.at is a string, not a proportion or an expression{}",
                at(&proportion, r#""0.5""#)
            )
            .as_str(),
            Some(
                "write a number, such as 0.25, or an expression starting with =, such as \"=1 / n\""
            ),
        )
    );
}

#[test]
fn an_expression_in_a_skip_or_a_fingerprint_is_refused_as_one_that_takes_none() {
    let skip = text(&[N], &ring("360", "4")).replace(r#""skip": []"#, r#""skip": [["=n"]]"#);
    let error = unread(&skip);
    assert_eq!(
        (error.parameter(), error.message()),
        (
            Some("skip.0.0"),
            format!(
                "skip.0.0 takes no expression: a skip names an instance by its offsets{}",
                at(&skip, r#""=n""#)
            )
            .as_str(),
        )
    );
    let fingerprinted = text(
        &[N],
        &[r#"{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1, "fingerprint": {"volume": "=n", "area": 6, "center": [0.5, 0.5, 0.5], "bbox": [0, 0, 0, 1, 1, 1], "faces": 6, "edges": 12, "vertices": 8}}"#.to_owned()],
    );
    let error = unread(&fingerprinted);
    assert_eq!(
        (error.parameter(), error.message()),
        (
            Some("fingerprint.volume"),
            format!(
                "fingerprint.volume takes no expression: a fingerprint is what the rebuild measured{}",
                at(&fingerprinted, r#""=n""#)
            )
            .as_str(),
        )
    );
    // A centre's value, and a count, alike; a string that isn't one is the wrong kind, and
    // says nothing of expressions.
    for (from, to, path) in [
        (
            r#""center": [0.5, 0.5, 0.5]"#,
            r#""center": [0.5, "=n", 0.5]"#,
            "fingerprint.center.1",
        ),
        (r#""faces": 6"#, r#""faces": "=n""#, "fingerprint.faces"),
    ] {
        let edited = fingerprinted
            .replace(r#""volume": "=n""#, r#""volume": 1"#)
            .replace(from, to);
        let error = unread(&edited);
        assert_eq!(error.parameter(), Some(path));
        assert!(
            error.message().starts_with(&format!(
                "{path} takes no expression: a fingerprint is what the rebuild measured"
            )),
            "{}",
            error.message()
        );
    }
    let worded = fingerprinted
        .replace(r#""volume": "=n""#, r#""volume": 1"#)
        .replace(
            r#""center": [0.5, 0.5, 0.5]"#,
            r#""center": [0.5, "x", 0.5]"#,
        );
    let error = unread(&worded);
    assert_eq!(
        error.suggestion(),
        Some("write fingerprint.center.1 as a number, such as 10.5")
    );
}

// Written back, and outlined.

#[test]
fn an_expression_is_written_canonical_in_its_fields_place_and_reads_back_alike() {
    let original = text(&[D], &padded(r#""=( d-8 )/2""#));
    let document = read(original.as_bytes()).unwrap();
    let written = write(&document).unwrap();
    assert!(written.contains(r#""length": "=(d - 8) / 2""#), "{written}");
    assert_eq!(read(written.as_bytes()).unwrap(), document);
    // Passed by the gate, its field holds (40 − 8) / 2 = 16 mm, and it writes the same text,
    // and is the same document as written.
    let checked = Checked::new(document.clone()).unwrap();
    assert_eq!(pad_length(checked.document()), Length::from_nm(16_000_000));
    assert_eq!(pad_length(&document), Length::from_nm(0));
    assert_eq!(write(checked.document()).unwrap(), written);
    assert!(checked.document().canonically_eq(&document));
}

#[test]
fn the_outline_gives_each_expression_its_value_or_a_question_mark() {
    let document = read(text(&[D], &padded(r#""=d / 2""#)).as_bytes()).unwrap();
    assert!(
        outline(&document).contains(
            "p0000001 \"Pad\" pad sketch s0000001, extent one_side, extent.length \"=d / 2\" (20), extent.reversed false\n"
        ),
        "{}",
        outline(&document)
    );
    let document = read(text(&[D], &padded(r#""=zz""#)).as_bytes()).unwrap();
    assert!(
        outline(&document).contains("extent.length \"=zz\" (?)"),
        "{}",
        outline(&document)
    );
    // A count and an angle alike.
    let document = read(text(&[N], &ring(r#""=360 deg / n""#, r#""=n + 1""#)).as_bytes()).unwrap();
    let outlined = outline(&document);
    assert!(
        outlined.contains("distribution.angle \"=360 deg / n\" (120), count \"=n + 1\" (4)"),
        "{outlined}"
    );
}

// What an edit reaches (section 5.2).

/// Three boxes apart: `a0000001` `=w` long, `b0000001` `=h` wide, and `c0000001`, which
/// reads nothing; and their parameters, `w` 10 and `h` 5, then `u`, read by none.
fn three(w: &str, h: &str, u: &str, a_length: &str) -> Document {
    let boxed = |id: &str, length: &str, width: &str| {
        format!(
            r#"{{"id": "{id}", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0], "length": {length}, "width": {width}, "height": 1}}"#
        )
    };
    read(
        text(
            &[
                &format!(r#"{{"name": "w", "kind": "length", "value": {w}}}"#),
                &format!(r#"{{"name": "h", "kind": "length", "value": {h}}}"#),
                &format!(r#"{{"name": "u", "kind": "length", "value": {u}}}"#),
            ],
            &[
                boxed("a0000001", a_length, "1"),
                boxed("b0000001", "1", r#""=h""#),
                boxed("c0000001", "1", "1"),
            ],
        )
        .as_bytes(),
    )
    .unwrap()
}

fn reached(before: &Document, after: &Document) -> Vec<FeatureId> {
    net_reach(Before::Read(before), &Default::default(), after)
        .into_iter()
        .collect()
}

#[test]
fn a_parameters_edit_reaches_its_readers_alone_and_one_read_by_none_reaches_nothing() {
    let before = three("10", "5", "1", r#""=w""#);
    assert_eq!(
        reached(&before, &three("12", "5", "1", r#""=w""#)),
        [id("a0000001")]
    );
    assert_eq!(
        reached(&before, &three("10", "6", "1", r#""=w""#)),
        [id("b0000001")]
    );
    assert!(reached(&before, &three("10", "5", "2", r#""=w""#)).is_empty());
    // The same value another way reaches nothing; an expression rewritten to the same value
    // reaches its feature by its text.
    assert!(reached(&before, &three(r#""=5 mm * 2""#, "5", "1", r#""=w""#)).is_empty());
    assert_eq!(
        reached(&before, &three("10", "5", "1", r#""=w + 0 mm""#)),
        [id("a0000001")]
    );
    assert_eq!(
        reached(&before, &three("10", "5", "1", "10")),
        [id("a0000001")]
    );
    // A parameter that stops reading: its reader's value is gone, so it's reached.
    assert_eq!(
        reached(&before, &three(r#""=zz""#, "5", "1", r#""=w""#)),
        [id("a0000001")]
    );
}

// Over the commands: a field set to an expression, and a parameter's edit saved.

/// A block `=w` long, w 40, 20 × 10, its fingerprint stored as the fake measures it
/// (volume 8000, area 2(800 + 400 + 200) = 2800), on one line.
const BLOCK_W: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "parameters": [{"name": "w", "kind": "length", "value": 40}], "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": "=w", "width": 20, "height": 10, "fingerprint": {"volume": 8000, "area": 2800, "center": [20, 10, 5], "bbox": [0, 0, 0, 40, 20, 10], "faces": 6, "edges": 12, "vertices": 8}}]}"#;

struct Opened {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
    path: PathBuf,
}

fn opened(text: &str) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let solver = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("a.silico");
    std::fs::write(&path, text).unwrap();
    let id = answer(sessions.open(&path, false)).session.unwrap().id;
    Opened {
        _dir: dir,
        sessions,
        id,
        path,
    }
}

impl Opened {
    fn revision(&self) -> Revision {
        self.sessions.status(&self.id).session.unwrap().revision
    }

    fn file(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap()
    }
}

fn plain(value: &Plain) -> String {
    match value {
        Plain::Number(text) => text.clone(),
        Plain::String(text) => format!("\"{text}\""),
        other => format!("{other:?}"),
    }
}

fn node(text: &str) -> Node {
    document::json::read(text.as_bytes()).unwrap()
}

#[test]
fn set_field_takes_an_expression_and_a_number_each_given_back_as_written() {
    let f = opened(BLOCK_W);
    let set = answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        id("k7f2qx3m"),
        "width".to_owned(),
        node(r#""=w / 2""#),
    ))
    .result
    .unwrap();
    assert_eq!(
        (plain(&set.before), plain(&set.after)),
        ("20".into(), "\"=w / 2\"".into())
    );
    assert!(f.file().contains(r#""width": "=w / 2""#), "{}", f.file());
    let set = answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        id("k7f2qx3m"),
        "length".to_owned(),
        node("41"),
    ))
    .result
    .unwrap();
    assert_eq!(
        (plain(&set.before), plain(&set.after)),
        ("\"=w\"".into(), "41".into())
    );
    // A string not starting with = is refused in the length's words, at the field.
    let refused = answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        id("k7f2qx3m"),
        "length".to_owned(),
        node(r#""6 mm""#),
    ));
    let problems = refused.result.unwrap_err();
    assert_eq!(problems.total(), 1);
    assert_eq!(
        (
            problems.errors()[0].parameter(),
            problems.errors()[0].message(),
        ),
        (
            Some("length"),
            "length is a string, not a length in millimetres or an expression"
        )
    );
}

#[test]
fn a_parameters_edit_saved_writes_its_readers_fingerprint_and_check_finds_no_drift() {
    let f = opened(BLOCK_W);
    let replaced = answer(f.sessions.replace_text(
        &f.id,
        Revision::OPENED,
        BLOCK_W.replace(r#""value": 40"#, r#""value": 41"#),
    ))
    .result
    .unwrap();
    let commit = replaced.commit.unwrap();
    assert!(commit.written);
    assert_eq!(commit.refingerprinted, [id("k7f2qx3m")]);
    assert!(commit.problems.is_empty(), "{:?}", commit.problems);
    // 41 × 20 × 10 = 8200, area 2(820 + 410 + 200) = 2860; the length still `=w`.
    let file = f.file();
    assert!(file.contains(r#""length": "=w","#), "{file}");
    assert!(
        file.contains(r#""fingerprint": {"volume": 8200, "area": 2860, "center": [20.5, 10, 5], "bbox": [0, 0, 0, 41, 20, 10]"#),
        "{file}"
    );
    let check = answer(
        f.sessions
            .check(&f.id, CheckModel::Current { fresh: false }),
    );
    assert!(check.result.unwrap().problems.is_empty());
}
