//! M7.2's gate for the `parameters` block (docs/design/m7.0-parameters.md, sections 2.5 to
//! 2.7, 4.2, and 4.3's rows for a parameter's value): each name spelled as a name, never a
//! reserved word, once, and never alike another but for case; at most 1,000; every
//! expression read, reading neither itself nor round a cycle, and only names a parameter
//! has; each evaluated after those it reads to exactly its kind's unit, never rounded; and
//! every refusal listed at once, the parameters' before the features'. Every expected value
//! is written out by hand: messages from the design's words, values as their f64 bits.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, ToWire, write as wire};
use silico_core::command::{Revision, Sessions};
use silico_core::document::{
    Checked, MAX_PARAMETERS, NamingScheme, ParameterValue, read, validate,
};
use silico_core::expr::{Quantity, Unit};
use silico_core::fake::FakeKernel;
use silico_core::{Error, ErrorCode};

use crate::sessions::answer;

/// A parameter's JSON: `value` as written (a number, or a string with its quotes).
fn p(name: &str, kind: &str, value: &str) -> String {
    format!(r#"{{"name": "{name}", "kind": "{kind}", "value": {value}}}"#)
}

/// A document of `parameters` and one box `length` long, on one line.
fn document_with(parameters: &[String], length: &str) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "parameters": [{}], "features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": {length}, "width": 20, "height": 10}}]}}"#,
        NamingScheme::NUMBER,
        parameters.join(", ")
    )
}

/// The gate's refusals of a document of `parameters` and a good box: every one listed.
fn refused(parameters: &[String]) -> Vec<Error> {
    let document = read(document_with(parameters, "40").as_bytes()).unwrap();
    let invalid = validate(&document).unwrap_err();
    assert_eq!(invalid.total(), invalid.errors().len() as u64);
    invalid.errors().to_vec()
}

/// The values the gate evaluated for a document of `parameters` it takes.
fn taken(parameters: &[String]) -> Vec<(String, Quantity)> {
    let document = read(document_with(parameters, "40").as_bytes()).unwrap();
    let checked = Checked::new(document).unwrap_or_else(|e| panic!("{:#?}", e.errors()));
    checked.parameters().to_vec()
}

/// `error` as (code, parameter path, message, cause, suggestion), with `feature` null and
/// no elements.
fn said(error: &Error) -> (ErrorCode, String, String, Option<String>, Option<String>) {
    assert_eq!(error.feature(), None, "{error:?}");
    assert!(error.elements().is_empty(), "{error:?}");
    assert!(error.ranking().is_empty(), "{error:?}");
    (
        error.code(),
        error.parameter().unwrap_or("").to_owned(),
        error.message().to_owned(),
        error.cause().map(str::to_owned),
        error.suggestion().map(str::to_owned),
    )
}

/// What an `invalid_input` at `path` says, as [`said`] gives it.
fn invalid(
    path: &str,
    message: &str,
    cause: Option<&str>,
    suggestion: Option<&str>,
) -> (ErrorCode, String, String, Option<String>, Option<String>) {
    (
        ErrorCode::InvalidInput,
        path.to_owned(),
        message.to_owned(),
        cause.map(str::to_owned),
        suggestion.map(str::to_owned),
    )
}

/// The one refusal of a document of `parameters`, as [`said`] gives it.
fn the_one(parameters: &[String]) -> (ErrorCode, String, String, Option<String>, Option<String>) {
    let errors = refused(parameters);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    said(&errors[0])
}

/// `quantity`'s unit and its value's bits.
fn bits(quantity: Quantity) -> (Unit, u64) {
    (quantity.unit, quantity.value.to_bits())
}

// Section 4.2's cycle, and the roadmap's `a = b + 1`, `b = a`.

/// Section 4.2's example of a cycle, as the design writes it.
fn design_cycle_example() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/m7.0-parameters.md");
    let doc = std::fs::read_to_string(&path).unwrap();
    let section = &doc[doc.find("### 4.2 Parameters").unwrap()..doc.find("### 4.3").unwrap()];
    let example = section
        .split("```json\n")
        .nth(1)
        .unwrap()
        .split("\n```")
        .next()
        .unwrap();
    example.to_owned()
}

#[test]
fn a_and_b_reading_each_other_are_one_cycle_refused_as_the_designs_example_byte_for_byte() {
    // FreeCAD's testCyclicDependencyOnPlacement (src/Mod/Test/Document.py:1808) and
    // TestSketchExpression.testConstraintWithExpression's two-cycle (src/Mod/Sketcher/
    // SketcherTests/TestSketchExpression.py:38), as parameters.
    let errors = refused(&[
        p("a", "length", r#""=b + 1 mm""#),
        p("b", "length", r#""=a""#),
    ]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let written = wire(&errors[0].to_wire(), Layout::Canonical).unwrap();
    assert_eq!(written, design_cycle_example());
    assert_eq!(
        written,
        r#"{"code": "invalid_input", "message": "parameters a and b read each other: a = \"=b + 1 mm\", b = \"=a\"", "feature": null, "elements": [], "elements_total": 0, "parameter": "parameters.a.value", "cause": null, "suggestion": "give one of them a value that reads neither", "candidates": [], "ranking": [], "advice": null}"#
    );
    // As numbers, and listed b first: named from b, first in list order, round it once;
    // written in canonical text.
    assert_eq!(
        the_one(&[p("b", "number", r#""=a""#), p("a", "number", r#""=b+1""#)]),
        invalid(
            "parameters.b.value",
            r#"parameters b and a read each other: b = "=a", a = "=b + 1""#,
            None,
            Some("give one of them a value that reads neither"),
        )
    );
}

#[test]
fn a_cycle_of_three_is_named_whole_round_it_once_from_its_member_first_in_list_order() {
    // x first, outside the cycle; then a reads c, c reads b, and b reads a: round from a.
    let errors = refused(&[
        p("x", "number", "1"),
        p("a", "number", r#""=c + x""#),
        p("b", "number", r#""=a""#),
        p("c", "number", r#""=b * 2""#),
        // Reading the cycle: not refused again.
        p("d", "number", r#""=b""#),
    ]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        said(&errors[0]),
        invalid(
            "parameters.a.value",
            r#"parameters a, c, and b read each other: a = "=c + x", c = "=b * 2", b = "=a""#,
            None,
            Some("give one of them a value that reads none of the others"),
        )
    );
    // Two cycles, each named once, in list order of their first members.
    let errors = refused(&[
        p("q", "number", r#""=r""#),
        p("a", "number", r#""=b""#),
        p("r", "number", r#""=q""#),
        p("b", "number", r#""=a""#),
    ]);
    let messages: Vec<&str> = errors.iter().map(Error::message).collect();
    assert_eq!(
        messages,
        [
            r#"parameters q and r read each other: q = "=r", r = "=q""#,
            r#"parameters a and b read each other: a = "=b", b = "=a""#,
        ]
    );
    // Not a simple cycle: a reads b and c, each of which reads a. Named whole, in the
    // order a search from a reaches each, by the order a reads them.
    assert_eq!(
        the_one(&[
            p("c", "number", r#""=a""#),
            p("a", "number", r#""=b + c""#),
            p("b", "number", r#""=a""#),
        ])
        .2,
        r#"parameters c, a, and b read each other: c = "=a", a = "=b + c", b = "=a""#
    );
}

#[test]
fn a_parameter_reading_itself_is_refused_on_its_own() {
    // FreeCAD's TestSketchExpression.testConstraintWithExpression's self-cycle
    // (src/Mod/Sketcher/SketcherTests/TestSketchExpression.py:38), as a parameter.
    assert_eq!(
        the_one(&[p("a", "length", r#""=a + 1 mm""#)]),
        invalid(
            "parameters.a.value",
            r#"parameter a reads itself: a = "=a + 1 mm""#,
            None,
            Some("give it a value that doesn't read it"),
        )
    );
    // Its reader, and its reader's reader, not refused again.
    assert_eq!(
        refused(&[
            p("w", "length", r#""=h""#),
            p("a", "length", r#""=a * 2""#),
            p("h", "length", r#""=a""#),
        ])
        .len(),
        1
    );
}

// Names.

#[test]
fn a_reserved_name_in_any_case_is_refused_saying_what_it_is() {
    // FreeCAD's testSetInvalidAlias2, a unit as an alias (src/Mod/Spreadsheet/
    // TestSpreadsheet.py:1160).
    for (name, what) in [
        ("mm", "a unit"),
        ("PI", "the constant pi"),
        ("Sin", "a function"),
        ("tau", "not a constant"),
        ("M", "a unit"),
        ("Mod", "kept for later"),
        ("Log10", "a function"),
    ] {
        assert_eq!(
            the_one(&[p(name, "number", "1")]),
            invalid(
                &format!("parameters.{name}.name"),
                &format!("\"{name}\" is reserved ({what}), and can't name a parameter"),
                None,
                Some("give it another name"),
            ),
            "{name}"
        );
    }
    // Section 4.2's two examples, byte for byte.
    assert_eq!(
        the_one(&[p("e", "number", "1")]).2,
        "\"e\" is reserved (not a constant), and can't name a parameter"
    );
    assert_eq!(
        the_one(&[p("log", "number", "1")]).2,
        "\"log\" is reserved (not a function), and can't name a parameter"
    );
    // Near a reserved word, but none.
    taken(&[
        p("mm2", "number", "1"),
        p("pi_", "number", "1"),
        p("sine", "number", "1"),
        p("E1", "number", "1"),
    ]);
}

#[test]
fn a_malformed_name_is_refused_by_its_index() {
    // The empty name is FreeCAD's testClearAlias, an empty alias that once crashed
    // (src/Mod/Spreadsheet/TestSpreadsheet.py:1143).
    for (name, shown) in [
        ("2x", "\"2x\""),
        ("", "\"\""),
        ("a-b", "\"a-b\""),
        ("wídth", "\"wídth\""),
        ("a b", "\"a b\""),
        // A control character escaped as command::quoted escapes it.
        ("a\\u0007", "\"a\\u{7}\""),
    ] {
        assert_eq!(
            the_one(&[p("ok", "number", "1"), p(name, "number", "1")]),
            invalid(
                "parameters.1.name",
                &format!(
                    "parameter 1's name {shown} isn't a name: a letter or _, then letters, digits, or _, at most 64 bytes"
                ),
                None,
                Some("give it another name"),
            ),
            "{name}"
        );
    }
    // 64 bytes is a name; 65 isn't.
    let long = "a".repeat(64);
    taken(&[p(&long, "number", "1"), p("_", "number", "1")]);
    let longer = "a".repeat(65);
    assert_eq!(the_one(&[p(&longer, "number", "1")]).1, "parameters.0.name");
}

#[test]
fn a_long_malformed_name_is_cut_short_in_its_refusal() {
    // A megabyte of name is shown by its first 40 characters and `…`, as the reader shows a
    // document's strings; never repeated whole.
    let name = "w".repeat(1 << 20);
    assert_eq!(
        the_one(&[p(&name, "number", "1")]),
        invalid(
            "parameters.0.name",
            &format!(
                "parameter 0's name \"{}\"… isn't a name: a letter or _, then letters, digits, or _, at most 64 bytes",
                "w".repeat(40)
            ),
            None,
            Some("give it another name"),
        )
    );
}

#[test]
fn two_named_width_refuse_the_later_by_its_index_and_width_beside_width_refuses_each_by_name() {
    // FreeCAD's testAmbiguousAlias, bug #2402 (src/Mod/Spreadsheet/TestSpreadsheet.py:1133).
    assert_eq!(
        the_one(&[p("width", "length", "40"), p("width", "length", "50")]),
        invalid(
            "parameters.1.name",
            r#"two parameters are named "width""#,
            None,
            Some("give one of them another name"),
        )
    );
    let twins = |a: &str, b: &str| {
        format!(r#"two parameters are named "{a}" and "{b}", which differ only in case"#)
    };
    let errors = refused(&[p("width", "length", "40"), p("Width", "length", "50")]);
    let said: Vec<_> = errors.iter().map(said).collect();
    assert_eq!(
        said,
        [
            invalid(
                "parameters.width.name",
                &twins("width", "Width"),
                None,
                Some("give one of them another name"),
            ),
            invalid(
                "parameters.Width.name",
                &twins("width", "Width"),
                None,
                Some("give one of them another name"),
            ),
        ]
    );
    // Three alike but for case, a repeat among them: each name's first holder against the
    // first of its case (the first against the second), the repeat by its index.
    let errors = refused(&[
        p("WIDTH", "length", "1"),
        p("width", "length", "2"),
        p("WIDTH", "length", "3"),
        p("wIdth", "length", "4"),
    ]);
    let said: Vec<(String, String)> = errors
        .iter()
        .map(|e| (e.parameter().unwrap().to_owned(), e.message().to_owned()))
        .collect();
    assert_eq!(
        said,
        [
            ("parameters.WIDTH.name".to_owned(), twins("WIDTH", "width")),
            ("parameters.width.name".to_owned(), twins("WIDTH", "width")),
            (
                "parameters.2.name".to_owned(),
                r#"two parameters are named "WIDTH""#.to_owned()
            ),
            ("parameters.wIdth.name".to_owned(), twins("WIDTH", "wIdth")),
        ]
    );
}

#[test]
fn two_named_width_each_with_a_bad_value_are_refused_at_distinct_paths() {
    // Section 12's ruling (section 10): parameters.width.value and parameters.1.value.
    let errors = refused(&[
        p("width", "length", r#""=10 deg""#),
        p("width", "length", r#""=5""#),
    ]);
    let said: Vec<_> = errors.iter().map(said).collect();
    assert_eq!(
        said,
        [
            invalid(
                "parameters.width.value",
                r#""=10 deg" is an angle, and parameters.width.value is a length"#,
                None,
                None,
            ),
            invalid(
                "parameters.1.name",
                r#"two parameters are named "width""#,
                None,
                Some("give one of them another name"),
            ),
            invalid(
                "parameters.1.value",
                r#""=5" has no unit, and parameters.1.value is a length"#,
                None,
                Some(
                    r#"give it a unit, as in "=(5) mm"; a fixed value can be the number alone, which is millimetres"#
                ),
            ),
        ]
    );
}

#[test]
fn a_parameter_reading_a_refused_one_is_not_refused_again() {
    // Each root cause once: a value of the wrong kind, a repeated name, case twins, and an
    // expression that doesn't read; their readers, and readers of those, evaluate nothing
    // (dd and tt, numbers reading lengths, would be refused if they did).
    let errors = refused(&[
        p("w", "length", r#""=10 deg""#),
        p("h", "length", r#""=w * 2""#),
        p("hh", "length", r#""=h + w""#),
        p("d", "length", "1"),
        p("d", "length", "2"),
        p("dd", "number", r#""=d""#),
        p("t", "length", "1"),
        p("T", "length", "2"),
        p("tt", "number", r#""=t + T""#),
        p("u", "length", r#""=(1 mm""#),
        p("uu", "length", r#""=u""#),
    ]);
    let paths: Vec<&str> = errors.iter().map(|e| e.parameter().unwrap()).collect();
    assert_eq!(
        paths,
        [
            "parameters.w.value",
            "parameters.4.name",
            "parameters.t.name",
            "parameters.T.name",
            "parameters.u.value",
        ]
    );
    // The first holder of a repeated name isn't refused, but its readers wait on the
    // name's being one parameter's.
    assert_eq!(said(&errors[1]).2, r#"two parameters are named "d""#);
}

#[test]
fn an_expression_that_doesnt_read_is_refused_in_section_4_1s_words_at_its_value() {
    assert_eq!(
        the_one(&[
            p("width", "length", "40"),
            p("x", "length", r#""=(width - 8""#),
        ]),
        invalid(
            "parameters.x.value",
            r#""=(width - 8" can't be read at column 1: an unclosed parenthesis"#,
            None,
            Some("close the parenthesis at column 1"),
        )
    );
    // A reserved word in an expression, as section 4.1 words it.
    assert_eq!(
        the_one(&[p("x", "number", r#""=2 * e""#)]),
        invalid(
            "parameters.x.value",
            r#""=2 * e" reads e at column 5, which is reserved (not a constant)"#,
            None,
            Some("write exp(1)"),
        )
    );
    // Past the 1000 bytes an expression may be (section 2.6), as given: quoted to its
    // first 40 characters and an ellipsis, as M7.1 quotes a text before its length is known.
    let long = format!("={}", "1+".repeat(500) + "1");
    assert_eq!(
        the_one(&[p("x", "number", &format!("\"{long}\""))]).2,
        format!(
            "\"{}\"… is 1001 bytes, more than the 1000 an expression may be",
            &long[..40]
        )
    );
}

// Kinds and evaluation.

#[test]
fn width_of_10_deg_where_width_is_a_length_is_refused_as_another_unit() {
    assert_eq!(
        the_one(&[p("width", "length", r#""=10 deg""#)]),
        invalid(
            "parameters.width.value",
            r#""=10 deg" is an angle, and parameters.width.value is a length"#,
            None,
            None,
        )
    );
    // Section 4.3's other rows of a result's kind, at a parameter, each with its cause.
    assert_eq!(
        the_one(&[p("n", "number", "3"), p("w", "length", r#""=n * 2""#)]),
        invalid(
            "parameters.w.value",
            r#""=n * 2" has no unit, and parameters.w.value is a length"#,
            Some(r#""=n * 2" is 6, from n = 3"#),
            Some(
                r#"give it a unit, as in "=(n * 2) mm"; a fixed value can be the number alone, which is millimetres"#
            ),
        )
    );
    assert_eq!(
        the_one(&[p("a", "angle", r#""=90""#)]),
        invalid(
            "parameters.a.value",
            r#""=90" has no unit, and parameters.a.value is an angle"#,
            None,
            Some(
                r#"give it a unit, as in "=(90) deg"; a fixed value can be the number alone, which is degrees"#
            ),
        )
    );
    assert_eq!(
        the_one(&[p("d", "length", "40"), p("a", "angle", r#""=d * d""#)]),
        invalid(
            "parameters.a.value",
            r#""=d * d" is a quantity in mm^2, and parameters.a.value is an angle"#,
            Some(r#""=d * d" is 1600 mm^2, from d = 40 mm"#),
            None,
        )
    );
    assert_eq!(
        the_one(&[p("holes", "number", r#""=6 mm""#)]),
        invalid(
            "parameters.holes.value",
            r#""=6 mm" is a length, and parameters.holes.value is a number with no unit"#,
            None,
            None,
        )
    );
    // "=40" stays an expression, refused in a length (section 3.1); 40 is taken.
    assert_eq!(
        the_one(&[p("w", "length", r#""=40""#)]).2,
        r#""=40" has no unit, and parameters.w.value is a length"#
    );
}

#[test]
fn an_evaluation_refusal_names_the_parameters_it_read_with_their_values() {
    assert_eq!(
        the_one(&[
            p("z", "number", "0"),
            p("k", "number", "2"),
            p("q", "number", r#""=k / z""#),
        ]),
        invalid(
            "parameters.q.value",
            r#""=k / z" divides by 0 at column 3"#,
            Some(r#""=k / z" reads z = 0, k = 2"#),
            None,
        )
    );
    assert_eq!(
        the_one(&[
            p("w", "length", "8"),
            p("a", "angle", "30"),
            p("x", "length", r#""=w + a""#),
        ]),
        invalid(
            "parameters.x.value",
            r#""=w + a" adds an angle to a length at column 3"#,
            Some(r#""=w + a" reads w = 8 mm, a = 30°"#),
            None,
        )
    );
}

#[test]
fn a_name_no_parameter_has_is_reference_broken_with_the_nearest_five_ties_in_list_order() {
    // Six within two edits after lower-casing: three at one (widths, Widt, wodth) and three
    // at two (wid, xidtx, wiDth_x); the nearest first, ties in list order, five of them.
    let errors = refused(&[
        p("wid", "length", "1"),
        p("widths", "length", "1"),
        p("xidtx", "length", "1"),
        p("Widt", "length", "1"),
        p("wodth", "length", "1"),
        p("wiDth_x", "length", "1"),
        p("height", "length", "1"),
        p("p", "length", r#""=width + 1 mm""#),
        p("q", "length", r#""=wodth + width""#),
    ]);
    assert_eq!(errors.len(), 2, "{errors:#?}");
    let suggestion = "write the name of one of the document's parameters, or add one named width";
    assert_eq!(
        said(&errors[0]),
        (
            ErrorCode::ReferenceBroken,
            "parameters.p.value".to_owned(),
            r#""=width + 1 mm" reads width, which no parameter is named"#.to_owned(),
            None,
            Some(suggestion.to_owned()),
        )
    );
    let five = ["widths", "Widt", "wodth", "wid", "xidtx"];
    assert_eq!(errors[0].candidates(), five);
    // With a parameter it read that has a value, that's its cause.
    assert_eq!(
        said(&errors[1]),
        (
            ErrorCode::ReferenceBroken,
            "parameters.q.value".to_owned(),
            r#""=wodth + width" reads width, which no parameter is named"#.to_owned(),
            Some(r#""=wodth + width" reads wodth = 1 mm"#.to_owned()),
            Some(suggestion.to_owned()),
        )
    );
    assert_eq!(errors[1].candidates(), five);
}

#[test]
fn a_name_too_long_for_a_parameter_is_not_suggested_as_one_to_add() {
    // 64 bytes could name a parameter, so adding one is offered; 65 can't, so it isn't: an
    // agent told to add it would be refused for its length.
    for (bytes, expected) in [
        (
            64,
            format!(
                "write the name of one of the document's parameters, or add one named {}",
                "w".repeat(64)
            ),
        ),
        (
            65,
            "write the name of one of the document's parameters".to_owned(),
        ),
    ] {
        let name = "w".repeat(bytes);
        let error = &refused(&[p("h", "length", &format!("\"={name} * 2\""))])[0];
        assert_eq!(
            (error.code(), error.suggestion()),
            (ErrorCode::ReferenceBroken, Some(expected.as_str())),
            "{bytes}"
        );
    }
}

#[test]
fn a_name_a_parameters_matches_but_for_case_is_not_suggested_as_one_to_add() {
    // `width` beside `Width` would be refused as its case twin, so the suggestion is to write
    // a parameter's name alone, `Width` its candidate.
    let errors = refused(&[
        p("Width", "length", "40"),
        p("h", "length", r#""=width * 2""#),
    ]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        (errors[0].code(), errors[0].suggestion()),
        (
            ErrorCode::ReferenceBroken,
            Some("write the name of one of the document's parameters")
        )
    );
    assert_eq!(errors[0].candidates(), ["Width"]);
}

#[test]
fn a_name_no_parameter_has_is_told_even_beside_a_cycle_or_a_refused_parameter() {
    let errors = refused(&[
        p("a", "number", r#""=b + zz""#),
        p("b", "number", r#""=a""#),
        p("w", "number", r#""=1 mm""#),
        p("v", "number", r#""=w + yy""#),
    ]);
    let said: Vec<(ErrorCode, &str, &str)> = errors
        .iter()
        .map(|e| (e.code(), e.parameter().unwrap(), e.message()))
        .collect();
    assert_eq!(
        said,
        [
            (
                ErrorCode::InvalidInput,
                "parameters.a.value",
                r#"parameters a and b read each other: a = "=b + zz", b = "=a""#
            ),
            (
                ErrorCode::ReferenceBroken,
                "parameters.a.value",
                r#""=b + zz" reads zz, which no parameter is named"#
            ),
            (
                ErrorCode::InvalidInput,
                "parameters.w.value",
                r#""=1 mm" is a length, and parameters.w.value is a number with no unit"#
            ),
            (
                ErrorCode::ReferenceBroken,
                "parameters.v.value",
                r#""=w + yy" reads yy, which no parameter is named"#
            ),
        ]
    );
}

#[test]
fn a_parameter_reading_one_listed_after_it_is_taken_and_evaluated_after_it() {
    // Section 3.1's block, hole_y moved first: (40 - 16) / 2 = 12 mm.
    let values = taken(&[
        p("hole_y", "length", r#""=(width - pitch) / 2""#),
        p("thickness", "length", "5"),
        p("width", "length", "40"),
        p("pitch", "length", r#""=half * 2""#),
        p("half", "length", "8"),
        p("holes", "number", "2"),
    ]);
    let names: Vec<&str> = values.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        ["hole_y", "thickness", "width", "pitch", "half", "holes"]
    );
    let got: Vec<(Unit, u64)> = values.iter().map(|&(_, q)| bits(q)).collect();
    assert_eq!(
        got,
        [
            (Unit::LENGTH, 0x4028_0000_0000_0000), // 12
            (Unit::LENGTH, 0x4014_0000_0000_0000), // 5
            (Unit::LENGTH, 0x4044_0000_0000_0000), // 40
            (Unit::LENGTH, 0x4030_0000_0000_0000), // 16
            (Unit::LENGTH, 0x4020_0000_0000_0000), // 8
            (Unit::NONE, 0x4000_0000_0000_0000),   // 2
        ]
    );
    // A chain of a thousand, each reading the one after it.
    let chain: Vec<String> = (0..MAX_PARAMETERS)
        .map(|i| {
            if i + 1 == MAX_PARAMETERS {
                p(&format!("p{i}"), "number", "1")
            } else {
                p(&format!("p{i}"), "number", &format!(r#""=p{} + 1""#, i + 1))
            }
        })
        .collect();
    let values = taken(&chain);
    assert_eq!(values[0].1, Quantity::number(1000.0));
    assert_eq!(values[999].1, Quantity::number(1.0));
}

#[test]
fn the_evaluated_values_are_never_rounded_each_the_f64_its_decimal_or_expression_gives() {
    let values = taken(&[
        // 0.1 mm, its nearest f64; 0.1 + 0.2 is 0.30000000000000004, not the 0.3 mm a
        // field would round it to.
        p("a", "length", "0.1"),
        p("b", "length", r#""=a + 0.2 mm""#),
        p("third", "number", r#""=1 / 3""#),
        p("n", "number", "1e3"),
        p("t", "angle", "30"),
        // Past 2^53 nanometres, the nearest f64 of the decimal, where the nanometres
        // divided in f64 round twice (to 9007199254.740992): worked in exact rationals.
        p("far", "length", "9007199254.740993"),
        // And of nanodegrees: 9007199.254740994's f64, not 9007199.254740996's.
        p("turned", "angle", "9007199.254740995"),
        p("r", "angle", r#""=1 rad""#),
    ]);
    let got: Vec<(&str, Unit, u64)> = values
        .iter()
        .map(|(n, q)| (n.as_str(), q.unit, q.value.to_bits()))
        .collect();
    assert_eq!(
        got,
        [
            ("a", Unit::LENGTH, 0x3fb9_9999_9999_999a),
            ("b", Unit::LENGTH, 0x3fd3_3333_3333_3334),
            ("third", Unit::NONE, 0x3fd5_5555_5555_5555),
            ("n", Unit::NONE, 0x408f_4000_0000_0000),
            ("t", Unit::ANGLE, 0x403e_0000_0000_0000),
            ("far", Unit::LENGTH, 0x4200_c6f7_a0b5_ed8e),
            ("turned", Unit::ANGLE, 0x4161_2e0b_e826_d696),
            // 180 / pi, as f64: 57.29577951308232.
            ("r", Unit::ANGLE, 0x404c_a5dc_1a63_c1f8),
        ]
    );
}

#[test]
fn an_expression_with_spaces_round_it_is_read_as_its_canonical_text_and_evaluated() {
    let text = document_with(
        &[
            p("width", "length", "40"),
            p("w", "length", r#""= width ""#),
        ],
        "40",
    );
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        document.parameters[1].value,
        ParameterValue::Expression("=width".to_owned())
    );
    let checked = Checked::new(document).unwrap();
    assert_eq!(checked.parameters()[1].1, Quantity::length(40.0));
}

// The limit.

#[test]
fn a_thousand_parameters_are_taken_and_a_thousand_and_one_refused() {
    let many = |n: usize| -> Vec<String> {
        (0..n)
            .map(|i| p(&format!("p{i}"), "number", &i.to_string()))
            .collect()
    };
    let values = taken(&many(1000));
    assert_eq!(values.len(), 1000);
    assert_eq!(values[999], ("p999".to_owned(), Quantity::number(999.0)));
    assert_eq!(
        the_one(&many(1001)),
        invalid(
            "parameters",
            "the document has 1001 parameters, more than the 1000 it may have",
            None,
            Some("remove parameters until there are at most 1000"),
        )
    );
    // Past it, nothing else about them is told: a bad name among them is not.
    let mut bad = many(1001);
    bad[3] = p("mm", "number", "1");
    assert_eq!(refused(&bad).len(), 1);
}

// Every refusal at once.

#[test]
fn every_refusal_is_listed_at_once_the_parameters_in_list_order_before_the_features() {
    let parameters = [
        p("a", "length", r#""=b""#),
        p("pi", "number", "1"),
        p("b", "length", r#""=a""#),
        p("2x", "number", "1"),
        p("w", "length", r#""=10 deg""#),
        p("u", "length", r#""=nope""#),
    ];
    let document = read(document_with(&parameters, "0").as_bytes()).unwrap();
    let invalid = validate(&document).unwrap_err();
    let listed: Vec<(Option<&str>, Option<&str>)> = invalid
        .errors()
        .iter()
        .map(|e| (e.feature(), e.parameter()))
        .collect();
    assert_eq!(
        listed,
        [
            (None, Some("parameters.a.value")),
            (None, Some("parameters.pi.name")),
            (None, Some("parameters.3.name")),
            (None, Some("parameters.w.value")),
            (None, Some("parameters.u.value")),
            (Some("k7f2qx3m"), Some("length")),
        ]
    );
    assert_eq!(invalid.total(), 6);
}

#[test]
fn replace_text_with_a_refused_block_gives_every_error_and_keeps_the_document() {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let sessions = Sessions::with_cache_opener(Arc::new(FakeKernel::new(2).unwrap()), move |c| {
        Cache::with_secret(c, &secret)
    });
    let path: &Path = &dir.path().join("a.silico");
    let good = document_with(&[p("width", "length", "40")], "40");
    std::fs::write(path, &good).unwrap();
    let id = answer(sessions.open(path, false)).session.unwrap().id;
    let before = answer(sessions.text(&id, None)).result.unwrap().text;
    let refused_text = document_with(
        &[
            p("a", "length", r#""=b + 1 mm""#),
            p("b", "length", r#""=a""#),
            p("Sin", "number", "1"),
            p("width", "length", r#""=10 deg""#),
        ],
        "40",
    );
    let response = answer(sessions.replace_text(&id, Revision::OPENED, refused_text));
    let problems = response.result.unwrap_err();
    let messages: Vec<&str> = problems.errors().iter().map(Error::message).collect();
    assert_eq!(
        messages,
        [
            r#"parameters a and b read each other: a = "=b + 1 mm", b = "=a""#,
            r#""Sin" is reserved (a function), and can't name a parameter"#,
            r#""=10 deg" is an angle, and parameters.width.value is a length"#,
        ]
    );
    assert_eq!(problems.total(), 3);
    assert_eq!(
        answer(sessions.text(&id, None)).result.unwrap().text,
        before
    );
}

#[test]
fn a_checked_documents_values_are_equal_exactly_when_its_document_is() {
    let one = |value: &str| {
        Checked::new(read(document_with(&[p("w", "length", value)], "40").as_bytes()).unwrap())
            .unwrap()
    };
    assert_eq!(one("40"), one("40"));
    assert_ne!(one("40"), one("41"));
    assert_eq!(one(r#""=0.1 mm + 0.2 mm""#), one(r#""=0.1 mm + 0.2 mm""#));
}

#[test]
fn a_thousand_long_names_each_read_one_edit_off_are_each_refused_with_their_nearest() {
    // Each of 64 bytes, read with its first a a b: one edit from its own name, and two from
    // each name differing from it in one digit. All 1000 counted, the first 100 listed.
    let name = |i: usize| format!("{}{i:04}", "a".repeat(60));
    let parameters: Vec<String> = (0..1000)
        .map(|i| p(&name(i), "number", &format!("\"=b{}\"", &name(i)[1..])))
        .collect();
    let document = read(document_with(&parameters, "40").as_bytes()).unwrap();
    let invalid = validate(&document).unwrap_err();
    assert_eq!(invalid.total(), 1000);
    assert_eq!(
        invalid.errors().len(),
        silico_core::document::PROBLEMS_LISTED
    );
    let first = &invalid.errors()[0];
    assert_eq!(first.code(), ErrorCode::ReferenceBroken);
    assert_eq!(
        first.candidates(),
        [name(0), name(1), name(2), name(3), name(4)]
    );
    // 0042's: itself, then 0002, 0012, 0022, and 0032, one digit off, in list order.
    let at = &invalid.errors()[42];
    assert_eq!(
        at.parameter(),
        Some(format!("parameters.{}.value", name(42)).as_str())
    );
    assert_eq!(
        at.candidates(),
        [name(42), name(2), name(12), name(22), name(32)]
    );
}
