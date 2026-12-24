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

// A feature with an expression that gave no value still says every refusal that doesn't
// read that field (Fable's ruling of 2026-12-19, section 5.1): only the field's own, and
// the two joint checks that would read its 0 with another field, are left unsaid.

/// `width`, a length of 40.
const WIDTH: &str = r#"{"name": "width", "kind": "length", "value": 40}"#;
/// `r`, a length whose expression reads a name no parameter has: refused, with no value.
const R_REFUSED: &str = r#"{"name": "r", "kind": "length", "value": "=zz"}"#;
/// `n`, a number of 5.
const N5: &str = r#"{"name": "n", "kind": "number", "value": 5}"#;

/// Each refusal as (code, feature, parameter, message, cause).
fn listed(errors: &[Error]) -> Vec<(ErrorCode, String, String, String, Option<String>)> {
    errors
        .iter()
        .map(|e| {
            (
                e.code(),
                e.feature().unwrap_or("").to_owned(),
                e.parameter().unwrap_or("").to_owned(),
                e.message().to_owned(),
                e.cause().map(str::to_owned),
            )
        })
        .collect()
}

/// The parameter `r`'s refusal, as the gate gives it.
fn r_refused(error: &Error) {
    assert_eq!(
        (error.code(), error.feature(), error.parameter()),
        (ErrorCode::ReferenceBroken, None, Some("parameters.r.value")),
        "{error:#?}"
    );
}

/// A box `b0000001` of the fields given (as written).
fn a_box(position: &str, length: &str, width: &str, height: &str) -> String {
    format!(
        r#"{{"id": "b0000001", "type": "box", "v": 1, "name": "B", "position": {position}, "length": {length}, "width": {width}, "height": {height}}}"#
    )
}

#[test]
fn a_box_whose_length_reads_no_parameter_still_says_its_widths_and_positions_refusals() {
    let errors = refused(&[WIDTH], &[a_box("[0, 0, 0]", "\"=widht\"", "0", "1")]);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(
        (errors[0].code(), errors[0].feature(), errors[0].parameter()),
        (ErrorCode::ReferenceBroken, Some("b0000001"), Some("length"))
    );
    assert_eq!(errors[0].candidates(), ["width"]);
    assert_eq!(
        listed(&errors[1..]),
        [(
            ErrorCode::InvalidInput,
            "b0000001".to_owned(),
            "width".to_owned(),
            "box width must be a length above 1e-7 mm and at most 1e6 mm (a kilometre), got 0"
                .to_owned(),
            None
        )]
    );
    // Placed past a kilometre too: a third refusal, at position.0.
    let errors = refused(
        &[WIDTH],
        &[a_box("[2000000, 0, 0]", "\"=widht\"", "0", "1")],
    );
    let at: Vec<_> = errors.iter().map(|e| e.parameter().unwrap_or("")).collect();
    assert_eq!(at, ["length", "position.0", "width"], "{errors:#?}");
}

#[test]
fn a_two_sided_pad_whose_length_reads_no_parameter_still_says_length2s_refusal_with_its_cause() {
    let features = vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 10.0, 10.0),
        pad(
            "p0000001",
            None,
            "s0000001",
            r#"{"type": "two_sides", "length": "=widht", "length2": "=width - 40"}"#,
        ),
    ];
    let errors = refused(&[WIDTH], &features);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(
        (errors[0].code(), errors[0].parameter()),
        (ErrorCode::ReferenceBroken, Some("extent.length"))
    );
    assert_eq!(
        (errors[1].code(), errors[1].parameter(), errors[1].cause()),
        (
            ErrorCode::InvalidInput,
            Some("extent.length2"),
            Some("\"=width - 40\" is 0 mm, from width = 40 mm")
        )
    );
    assert!(
        errors[1].message().ends_with("got 0"),
        "{}",
        errors[1].message()
    );
}

/// A cone `c0000001` of the fields given (as written).
fn a_cone(radius1: &str, radius2: &str, height: &str) -> String {
    format!(
        r#"{{"id": "c0000001", "type": "cone", "v": 1, "name": "C", "position": [0, 0, 0], "radius1": {radius1}, "radius2": {radius2}, "height": {height}}}"#
    )
}

#[test]
fn a_cone_with_a_radius_of_no_value_isnt_refused_for_both_radii_zero_but_its_height_is() {
    // radius2 has no value: the both-zero fault, named at radius1, reads it, so isn't run.
    let errors = refused(&[R_REFUSED], &[a_cone("0", "\"=r\"", "10")]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    r_refused(&errors[0]);
    let errors = refused(&[R_REFUSED], &[a_cone("0", "\"=r\"", "0")]);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    r_refused(&errors[0]);
    assert_eq!(
        listed(&errors[1..]),
        [(
            ErrorCode::InvalidInput,
            "c0000001".to_owned(),
            "height".to_owned(),
            "cone height must be a length above 1e-7 mm and at most 1e6 mm (a kilometre), got 0"
                .to_owned(),
            None
        )]
    );
    // Mirrored: the fault is at radius1, which has no value itself.
    let errors = refused(&[R_REFUSED], &[a_cone("\"=r\"", "0", "10")]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    r_refused(&errors[0]);
}

/// A 10 × 10 square padded 10, a sketch of one point at (5, 5), and a hole there through
/// all, `diameter` and `head` as written.
fn drilled(diameter: &str, head: &str, extent: &str) -> Vec<String> {
    let mut features = padded("10");
    features.push(crate::holes::at("s0000002", "xy", &[[5.0, 5.0]]));
    features.push(crate::holes::hole(
        "h0000001", "p0000001", "s0000002", diameter, head, extent,
    ));
    features
}

#[test]
fn a_hole_whose_diameter_has_no_value_says_its_heads_own_refusals_but_not_its_width() {
    let through = crate::holes::through(false);
    let errors = refused(
        &[R_REFUSED],
        &drilled("\"=r\"", &crate::holes::counterbore("8", "0"), &through),
    );
    assert_eq!(errors.len(), 2, "{errors:#?}");
    r_refused(&errors[0]);
    assert_eq!(
        (errors[1].feature(), errors[1].parameter()),
        (Some("h0000001"), Some("head.depth"))
    );
    assert!(
        errors[1].message().ends_with("got 0"),
        "{}",
        errors[1].message()
    );
    // A counterbore 0 across is held to the hole's diameter, which has no value: unsaid.
    let errors = refused(
        &[R_REFUSED],
        &drilled("\"=r\"", &crate::holes::counterbore("0", "3"), &through),
    );
    assert_eq!(errors.len(), 1, "{errors:#?}");
    r_refused(&errors[0]);
    // So is a countersink 0 across (the tests review's proof, #749, round 2).
    let errors = refused(
        &[R_REFUSED],
        &drilled("\"=r\"", &crate::holes::countersink("0", "90"), &through),
    );
    assert_eq!(errors.len(), 1, "{errors:#?}");
    r_refused(&errors[0]);
}

#[test]
fn a_polar_patterns_count_not_whole_still_says_its_angles_refusal() {
    let errors = refused(&[N5], &ring("400", "\"=n / 2\""));
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(errors[0].parameter(), Some("count"));
    assert!(
        errors[0]
            .message()
            .contains("is 2.5, and count is a count: a whole number"),
        "{}",
        errors[0].message()
    );
    assert_eq!(errors[1].parameter(), Some("distribution.angle"));
    assert!(
        errors[1].message().ends_with("got 400°"),
        "{}",
        errors[1].message()
    );
}

/// A linear pattern `l0000001` of the pad, its directions as written.
fn lined(directions: &str) -> Vec<String> {
    let mut features = padded("10");
    features.push(format!(
        r#"{{"id": "e0000001", "type": "linear_pattern", "v": 1, "name": "Row", "base": "p0000001", "copies": {{"type": "solid"}}, "directions": [{directions}], "skip": []}}"#
    ));
    features
}

/// One direction along `along`, spaced `length`, `count` instances (each as written).
fn spaced(along: &str, length: &str, count: &str) -> String {
    format!(
        r#"{{"along": "{along}", "reversed": false, "distribution": {{"type": "spacing", "length": {length}}}, "count": {count}}}"#
    )
}

#[test]
fn a_linear_patterns_count_not_whole_still_says_its_lengths_refusal_and_nothing_of_its_reach() {
    let errors = refused(&[N5], &lined(&spaced("x", "-5", "\"=n / 2\"")));
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(errors[0].parameter(), Some("directions.0.count"));
    assert_eq!(
        errors[1].parameter(),
        Some("directions.0.distribution.length")
    );
    assert!(
        errors[1].message().ends_with("got -5"),
        "{}",
        errors[1].message()
    );
}

#[test]
fn checks_that_read_a_field_of_no_value_with_another_say_nothing() {
    // Each joint check whose fields are each valid but the one with no value: only the
    // parameter's refusal is said.
    let alone = |features: Vec<String>| {
        let errors = refused(&[R_REFUSED, N5], &features);
        assert_eq!(errors.len(), 1, "{errors:#?}");
        r_refused(&errors[0]);
    };
    // A torus's tube against its ring.
    alone(vec![
        r#"{"id": "t0000001", "type": "torus", "v": 1, "name": "T", "position": [0, 0, 0], "radius1": "=r", "radius2": 5}"#
            .to_owned(),
    ]);
    // A two-sided pad's whole length.
    alone(vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 10.0, 10.0),
        pad(
            "p0000001",
            None,
            "s0000001",
            r#"{"type": "two_sides", "length": "=r", "length2": 999999}"#,
        ),
    ]);
    // A linear pattern's instances, counts multiplied.
    alone(lined(&format!(
        "{}, {}",
        spaced("x", "1", "\"=r / 1 mm\""),
        spaced("y", "1", "2000")
    )));
    // A polar pattern's angle against its count.
    alone(ring("\"=r / 1 mm * 1 deg\"", "500"));
    // A helix's turns, from its pitch.
    alone(vec![
        crate::sweeps::empty_sketch("s0000001", "S", "xz"),
        r#"{"id": "x0000001", "type": "helix", "v": 1, "name": "X", "sketch": "s0000001", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": "=r", "height": 20, "reversed": false}, "hand": "right"}"#.to_owned(),
    ]);
    // A blind hole's section, with a counterbore.
    alone(drilled(
        "2",
        &crate::holes::counterbore("4", "1"),
        &crate::holes::flat("\"=r\"", false),
    ));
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
    // The same value another way reaches nothing (section 5.2): the parameter's, the field's
    // expression's, or the number in its place, and back.
    assert!(reached(&before, &three(r#""=5 mm * 2""#, "5", "1", r#""=w""#)).is_empty());
    assert!(reached(&before, &three("10", "5", "1", r#""=w + 0 mm""#)).is_empty());
    let plain = three("10", "5", "1", "10");
    assert!(reached(&before, &plain).is_empty());
    assert!(reached(&plain, &before).is_empty());
    // A number, or an expression, of another value reaches it.
    for other in ["11", r#""=w + 1""#] {
        assert_eq!(
            reached(&before, &three("10", "5", "1", other)),
            [id("a0000001")]
        );
    }
    // A parameter that stops reading: its reader's value is gone, so it's reached.
    assert_eq!(
        reached(&before, &three(r#""=zz""#, "5", "1", r#""=w""#)),
        [id("a0000001")]
    );
    // Though the value was 0, which a field with no value holds too.
    let at = |x: &str| {
        let moved = format!(
            r#"{{"id": "a0000001", "type": "box", "v": 1, "name": "Box", "position": [{x}, 0, 0], "length": 1, "width": 1, "height": 1}}"#
        );
        read(
            text(
                &[r#"{"name": "x", "kind": "length", "value": 0}"#],
                &[moved],
            )
            .as_bytes(),
        )
        .unwrap()
    };
    assert_eq!(reached(&at(r#""=x""#), &at(r#""=zz""#)), [id("a0000001")]);
    // With a value on neither side, its text decides.
    let broken = three("10", "5", "1", r#""=zz""#);
    assert!(reached(&broken, &three("10", "5", "1", r#""=zz""#)).is_empty());
    assert_eq!(
        reached(&broken, &three("10", "5", "1", r#""=yy""#)),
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
fn a_fields_expression_is_undone_and_redone_byte_for_byte_and_worked_out_at_each_state() {
    // FreeCAD's testIssue4649, a binding kept through undo and redo (src/Mod/Test/
    // Document.py:1765), at a feature's field: an expression set, then replaced by a
    // number, each state given back exactly, and `=w` worked out to w's 40 mm again.
    let f = opened(BLOCK_W);
    answer(f.sessions.begin(&f.id)).result.unwrap();
    let text = |f: &Opened| {
        let response = answer(f.sessions.text(&f.id, None));
        (
            response.result.unwrap().text,
            response.session.unwrap().revision,
        )
    };
    let (first, _) = text(&f);
    let mut after_each = Vec::new();
    for (field, value) in [("width", r#""=w / 2""#), ("length", "41")] {
        answer(f.sessions.set_field(
            &f.id,
            f.revision(),
            id("k7f2qx3m"),
            field.to_owned(),
            node(value),
        ))
        .result
        .unwrap();
        after_each.push(text(&f).0);
    }
    let (middle, last) = (after_each[0].clone(), after_each[1].clone());
    assert!(middle.contains(r#""length": "=w","#), "{middle}");
    assert!(middle.contains(r#""width": "=w / 2","#), "{middle}");
    assert!(last.contains(r#""length": 41,"#), "{last}");
    assert!(last.contains(r#""width": "=w / 2","#), "{last}");
    let (_, mut revision) = text(&f);
    // The box's length and width as the gate works them out.
    let sizes = |text: &str| match &taken_text(text).document().features[0].operation {
        Operation::Box { length, width, .. } => (length.to_string(), width.to_string()),
        other => panic!("{other:?}"),
    };
    let states = [
        (first.clone(), ("40".to_owned(), "20".to_owned())),
        (middle.clone(), ("40".to_owned(), "20".to_owned())),
        (last.clone(), ("41".to_owned(), "20".to_owned())),
    ];
    for back in [1, 0] {
        answer(f.sessions.undo(&f.id, revision, None))
            .result
            .unwrap();
        let (now, after) = text(&f);
        assert_eq!(now, states[back].0, "undone to {back}");
        assert_eq!(sizes(&now), states[back].1, "undone to {back}");
        assert!(after > revision);
        revision = after;
    }
    for forward in [1, 2] {
        answer(f.sessions.redo(&f.id, revision, None))
            .result
            .unwrap();
        let (now, after) = text(&f);
        assert_eq!(now, states[forward].0, "redone to {forward}");
        assert_eq!(sizes(&now), states[forward].1, "redone to {forward}");
        assert!(after > revision);
        revision = after;
    }
}

/// `text`, as the gate passes it.
fn taken_text(text: &str) -> Checked {
    Checked::new(read(text.as_bytes()).unwrap()).unwrap_or_else(|e| panic!("{:#?}", e.errors()))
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

/// The tests review's proof (#749, round 1): `replace_text` compares the session's checked
/// document, its fields holding their values, with the same text read again, its fields
/// holding 0, so every kind of field is compared as written, not by its value. The same
/// text holding an angle, a count, and a proportion as expressions is no change: no new
/// revision and nothing committed.
#[test]
fn replace_text_of_the_same_text_holding_an_angle_a_count_and_a_proportion_changes_nothing() {
    let mut features = ring(r#""=360 deg / n""#, r#""=n + 1""#);
    features.push(r#"{"id": "e0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "normal_to_edge", "edge": "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)", "at": "=1 / 2"}, "reversed": false}"#.to_owned());
    let original = text(&[N], &features);
    let f = opened(&original);
    let before = f.revision().number();
    let same = answer(
        f.sessions
            .replace_text(&f.id, f.revision(), original.clone()),
    );
    assert_eq!(same.session.unwrap().revision.number(), before);
    let same = same.result.unwrap();
    assert!(!same.changed);
    assert_eq!(same.commit, None);
}

/// The tests review's proof (#749, round 1): a field with no value silences only the
/// refusals at that field, never one at a field that takes no expression. A pad whose
/// length reads no parameter and whose sketch is no feature is refused at both.
#[test]
fn a_pads_other_refusal_is_said_beside_its_length_of_no_value() {
    let mut features = padded("\"=zz\"");
    features[1] = features[1].replace(r#""sketch": "s0000001""#, r#""sketch": "s9999999""#);
    let errors = refused(&[], &features);
    let at: Vec<_> = errors
        .iter()
        .map(|e| (e.feature().unwrap_or(""), e.parameter().unwrap_or("")))
        .collect();
    assert_eq!(at, [("p0000001", "extent.length"), ("p0000001", "sketch")]);
}

// A refusal with a cause of its own keeps it, the expression's after it and `; ` (section
// 4.3, Fable's ruling of 2026-12-19). The words are Fable's, worked by hand from the format
// strings.

#[test]
fn a_counts_cap_keeps_its_own_cause_and_the_expressions_follows_it_as_the_designs_example() {
    let one = r#"{"name": "one", "kind": "number", "value": 1}"#;
    let row = |count: &str| -> Vec<String> {
        lined(&spaced("x", "15", count))
            .into_iter()
            .map(|f| f.replace("e0000001", "t0000001"))
            .collect()
    };
    let error = the_refusal(&[one], &row("\"=1000 + one\""));
    let example = design_example("### 4.3 Evaluation", "## 5. Rebuild", 2);
    assert_eq!(wired(&error), example);
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "t0000001",
            "directions.0.count",
            "linear_pattern t0000001 has 1001 instances in all, more than the 1000 a pattern may have",
            Some(
                "the cap is fixed in the format, counting the original and every instance skipped, so a document means the same on every machine; \"=1000 + one\" is 1001, from one = 1"
            ),
            Some("lower a count so the counts multiply to 1000 or fewer"),
        )
    );
    // An expression that reads no parameter has no cause of its own: the cap's stands alone.
    let error = the_refusal(&[], &row("\"=1000 + 1\""));
    assert_eq!(
        error.cause(),
        Some(
            "the cap is fixed in the format, counting the original and every instance skipped, so a document means the same on every machine"
        )
    );
}

#[test]
fn a_countersinks_own_cause_is_kept_and_its_diameters_expression_follows_it() {
    // The numbers of hole/tests.rs's countersink meeting the wall: ⌀9 1 deep, ⌀12 × 90°.
    let d = r#"{"name": "d", "kind": "length", "value": 9}"#;
    let features: Vec<String> = drilled(
        "9",
        &crate::holes::countersink("\"=d + 3 mm\"", "90"),
        &crate::holes::flat("1", false),
    )
    .into_iter()
    .map(|f| f.replace("h0000001", "h0000002"))
    .collect();
    let error = the_refusal(&[d], &features);
    assert_eq!(error.parameter(), Some("head.diameter"));
    assert_eq!(
        error.message(),
        "hole h0000002's countersink, 12 mm across at 90°, meets the hole's wall 1.5 mm down, below the hole's 1 mm depth"
    );
    assert_eq!(
        error.cause(),
        Some(
            "a countersink's cone runs from its diameter down to the hole's at its angle, so its depth is (12 − 9) / 2 / tan 45° = 1.5 mm; \"=d + 3 mm\" is 12 mm, from d = 9 mm"
        )
    );
}

#[test]
fn a_drill_points_own_cause_is_kept_and_its_depths_expression_follows_it() {
    // ⌀6, 118°, to the tip 1.8 down: the cone is 1.802582 tall (hole/tests.rs).
    let plate = r#"{"name": "plate", "kind": "length", "value": 9}"#;
    let features = drilled(
        "6",
        crate::holes::NONE,
        &crate::holes::pointed("\"=plate / 5\"", "118", "tip", false),
    );
    let error = the_refusal(&[plate], &features);
    assert_eq!(
        (error.feature(), error.parameter()),
        (Some("h0000001"), Some("extent.depth"))
    );
    assert_eq!(
        error.cause(),
        Some(
            "a drill point's height is the hole's radius over tan of half its angle: 3 / tan 59° = 1.802582 mm; \"=plate / 5\" is 1.8 mm, from plate = 9 mm"
        )
    );
}

#[test]
fn a_documents_refusals_past_the_listed_are_counted_when_a_field_has_no_value() {
    // A box whose length reads a name no parameter has (its length the reader's 0, so its
    // own refusal dropped), then 150 boxes 0 long, each refused: every refusal counted,
    // the first PROBLEMS_LISTED listed, as a document with no such field lists them.
    let mut features = vec![
        r#"{"id": "a0000000", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0], "length": "=zz", "width": 1, "height": 1}"#.to_owned(),
    ];
    features.extend((1..=150).map(|i| {
        format!(
            r#"{{"id": "b{i:07}", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0], "length": 0, "width": 1, "height": 1}}"#
        )
    }));
    let document = read(text(&[D], &features).as_bytes()).unwrap();
    let invalid = validate(&document).unwrap_err();
    assert_eq!(invalid.total(), 151);
    assert_eq!(invalid.errors().len(), document::PROBLEMS_LISTED);
    assert!(
        invalid
            .errors()
            .iter()
            .any(|e| e.code() == ErrorCode::ReferenceBroken)
    );
}

#[test]
fn a_cause_names_its_parameters_where_every_feature_holds_an_expression() {
    // One feature, which holds an expression: `=d - 40 mm` at d 40 is 0 mm, a box's length
    // refused at 0, its cause the expression's with d's value.
    let error = the_refusal(
        &[D],
        &[r#"{"id": "b0000001", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0], "length": "=d - 40 mm", "width": 1, "height": 1}"#.to_owned()],
    );
    assert_eq!(error.parameter(), Some("length"));
    assert_eq!(
        error.cause(),
        Some("\"=d - 40 mm\" is 0 mm, from d = 40 mm")
    );
}
