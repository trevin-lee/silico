//! Break-it for M7.4, expressions in sketch dimensions (docs/design/m7.0-parameters.md,
//! sections 3.2, 4.1, 4.3, 5.3, 6.4, and 7): a dimension named by its place where its ID
//! repeats, in the gate, the writer, and the outline; sketches of many dimensions held out of
//! ID order; values at and past their ranges, rounded once and then judged; results that
//! aren't finite or don't fit; reference dimensions holding strings; `set_field` and
//! `sketch_add` given expressions where they may and may not go; the edits that carry a
//! dimension to another form (split, trim) or drop it; the solve's key across a parameter's
//! change; a drag's end; and the Modify box's reader (`read_typed`) given hostile text.
//!
//! Every expected value is worked by hand from the design's words and arithmetic: messages
//! in its words, values from its rounding (a length to whole nanometres, an angle to whole
//! nanodegrees, once, then the gate's ranges: a driving length above 0 and at most 1e6 mm, a
//! diameter at most 2e6 mm, an angle at most 360° either way).

use std::path::PathBuf;
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, ToWire, write as wire};
use silico_core::command::{
    CheckModel, DragGrab, ModelChoice, NewMembers, Revision, SessionId, Sessions, outline,
};
use silico_core::document::json::Node;
use silico_core::document::{
    self, Angle, Checked, Document, ElementId, FeatureId, Form, Length, NamingScheme, Operation,
    PROBLEMS_LISTED, Parameter, ParameterKind, ParameterValue, Reference, read, validate, write,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use silico_core::sketch_tools::{Message, Typed, TypedField, TypedValue, read_typed};
use silico_core::{Error, ErrorCode};
use tempfile::TempDir;

use crate::sessions::answer;

/// `w`, a length of 40.
const W: &str = r#"{"name": "w", "kind": "length", "value": 40}"#;

/// `t`, an angle of 90.
const T: &str = r#"{"name": "t", "kind": "angle", "value": 90}"#;

/// A document of `parameters` and the one feature `sketch`, on one line.
fn text(parameters: &[&str], sketch: &str) -> String {
    let parameters = if parameters.is_empty() {
        String::new()
    } else {
        format!(r#""parameters": [{}], "#, parameters.join(", "))
    };
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, {parameters}"features": [{sketch}]}}"#,
        NamingScheme::NUMBER,
    )
}

/// The sketch `s0000001` on XY with these lists, each as written.
fn sketch_of(points: &str, lines: &str, circles: &str, constraints: &str) -> String {
    format!(
        r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{points}], "lines": [{lines}], "circles": [{circles}], "arcs": [], "constraints": [{constraints}]}}"#
    )
}

/// The sketch `s0000001`: a line `na000001` from `pa000001` (0, 0) to `pa000002` (40, 0), a
/// circle `ca000001` about `pa000003` (0, 20) of radius 5, and `constraints`.
fn sketch(constraints: &str) -> String {
    sketch_of(
        r#"{"id": "pa000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000002", "x": 40, "y": 0, "construction": false}, {"id": "pa000003", "x": 0, "y": 20, "construction": false}"#,
        r#"{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}"#,
        r#"{"id": "ca000001", "center": "pa000003", "radius": 5, "construction": false}"#,
        constraints,
    )
}

fn length(id: &str, value: &str, driving: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "length", "line": "na000001", "value": {value}, "driving": {driving}}}"#
    )
}

fn radius(id: &str, value: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "radius", "curve": "ca000001", "value": {value}, "driving": true}}"#
    )
}

fn diameter(id: &str, value: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "diameter", "curve": "ca000001", "value": {value}, "driving": true}}"#
    )
}

fn distance_x(id: &str, value: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "distance_x", "a": "pa000001", "b": "pa000002", "value": {value}, "driving": true}}"#
    )
}

fn angle(id: &str, value: &str, driving: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "angle", "a": "na000001", "b": "x_axis", "value": {value}, "driving": {driving}}}"#
    )
}

fn document(parameters: &[&str], constraints: &str) -> Document {
    read(text(parameters, &sketch(constraints)).as_bytes()).unwrap()
}

/// The reader's refusal, or every one of the gate's, of `text`, all listed.
fn refused_text(text: &str) -> Vec<Error> {
    match read(text.as_bytes()) {
        Err(error) => vec![error],
        Ok(document) => {
            let invalid = validate(&document).unwrap_err();
            assert_eq!(invalid.total(), invalid.errors().len() as u64);
            invalid.errors().to_vec()
        }
    }
}

/// The one refusal of the document of `parameters` and `constraints`.
fn the_refusal(parameters: &[&str], constraints: &str) -> Error {
    let errors = refused_text(&text(parameters, &sketch(constraints)));
    assert_eq!(errors.len(), 1, "{errors:#?}");
    errors[0].clone()
}

/// The gate's document of `parameters` and `constraints`, which it must take.
fn gated(parameters: &[&str], constraints: &str) -> Checked {
    Checked::new(document(parameters, constraints))
        .unwrap_or_else(|e| panic!("{constraints}: {:#?}", e.errors()))
}

/// Where `needle`, found once in `text`, starts, as the reader says it.
fn at(text: &str, needle: &str) -> String {
    assert_eq!(text.matches(needle).count(), 1, "{needle}");
    format!(", at line 1, column {}", text.find(needle).unwrap() + 1)
}

fn said(error: &Error) -> (ErrorCode, &str, &str, &str, Option<&str>, Option<&str>) {
    (
        error.code(),
        error.feature().unwrap_or(""),
        error.parameter().unwrap_or(""),
        error.message(),
        error.cause(),
        error.suggestion(),
    )
}

/// The form of the constraint `id` in the gate's document (the first that holds it).
fn form_of(checked: &Checked, id: &str) -> Form {
    let Operation::Sketch(sketch) = &checked.document().features[0].operation else {
        panic!("not a sketch");
    };
    sketch
        .constraints
        .iter()
        .find(|c| c.id.as_str() == id)
        .unwrap_or_else(|| panic!("no constraint {id}"))
        .form
        .clone()
}

/// The length a dimension's form holds.
fn length_of(form: &Form) -> Length {
    match form {
        Form::Length { value, .. }
        | Form::Distance { value, .. }
        | Form::DistanceX { value, .. }
        | Form::DistanceY { value, .. }
        | Form::PointLineDistance { value, .. }
        | Form::Radius { value, .. }
        | Form::Diameter { value, .. } => *value,
        other => panic!("not a length dimension: {other:?}"),
    }
}

fn angle_of(form: &Form) -> Angle {
    match form {
        Form::Angle { value, .. } => *value,
        other => panic!("not an angle: {other:?}"),
    }
}

const MM: i64 = 1_000_000;
const DEGREE: i64 = 1_000_000_000;

// ------------------------------------------------- a dimension named by its place

#[test]
fn a_repeated_ids_dimension_is_judged_at_its_place_with_its_expressions_cause() {
    // Two constraints kb000001: the radius holds the ID, the length is `constraints.1`. Its
    // `=w - 40 mm` is 0 mm (w 40): the gate's range at `constraints.1.value`, its cause the
    // expression's; and the repeat at `constraints.1.id`. Nothing else: no "takes no
    // expression" for a place the reader and the gate count alike.
    let constraints = [
        radius("kb000001", "5"),
        length("kb000001", "\"=w - 40 mm\"", true),
    ]
    .join(", ");
    let mut errors = refused_text(&text(&[W], &sketch(&constraints)));
    errors.sort_by_key(|e| e.parameter().map(str::to_owned));
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(
        said(&errors[0]),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.1.id",
            "id kb000001 is already the ID of constraint kb000001 (constraints.kb000001)",
            None,
            Some("give this constraint an ID of its own"),
        )
    );
    assert_eq!(
        (
            errors[1].code(),
            errors[1].feature(),
            errors[1].parameter(),
            errors[1].message(),
            errors[1].cause(),
        ),
        (
            ErrorCode::InvalidInput,
            Some("s0000001"),
            Some("constraints.1.value"),
            "a length's value is 0 mm, but it must be above 0 and at most 1000000 mm",
            Some("\"=w - 40 mm\" is 0 mm, from w = 40 mm"),
        )
    );
}

#[test]
fn a_repeated_ids_expression_reading_no_parameter_is_refused_once_at_its_place() {
    // `=ww` gives no value: reference_broken at `constraints.1.value`, candidates `w` (one
    // deletion away); the reader's 0 there is never judged (section 5.1). With the repeat at
    // `constraints.1.id`: two in all.
    let constraints = [radius("kb000001", "5"), length("kb000001", "\"=ww\"", true)].join(", ");
    let mut errors = refused_text(&text(&[W], &sketch(&constraints)));
    errors.sort_by_key(|e| e.parameter().map(str::to_owned));
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(errors[0].parameter(), Some("constraints.1.id"));
    let broken = &errors[1];
    assert_eq!(
        (
            broken.code(),
            broken.feature(),
            broken.parameter(),
            broken.message(),
            broken.candidates(),
        ),
        (
            ErrorCode::ReferenceBroken,
            Some("s0000001"),
            Some("constraints.1.value"),
            "\"=ww\" reads ww, which no parameter is named",
            &["w".to_owned()][..],
        )
    );
}

#[test]
fn a_dimension_taking_a_points_id_is_named_by_its_place_and_its_expression_settles() {
    // The length takes the circle's centre's ID: it's `constraints.0`, and its `=w / 2` is
    // found there, 20 mm. The one refusal is the repeat; written and outlined, the expression
    // is at that constraint.
    let constraint = r#"{"id": "pa000003", "type": "length", "line": "na000001", "value": "=w / 2", "driving": true}"#;
    let error = the_refusal(&[W], constraint);
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.0.id",
            "id pa000003 is already the ID of point pa000003 (points.pa000003)",
            None,
            Some("give this constraint an ID of its own"),
        )
    );
    let held = document(&[W], constraint);
    let written = write(&held).unwrap();
    assert!(written.contains(constraint), "{written}");
    let outlined = outline(&held);
    assert!(
        outlined.contains(r#"  constraint {"id": "pa000003", "type": "length", "line": "na000001", "value": "=w / 2" (20), "driving": true}"#),
        "{outlined}"
    );
}

#[test]
fn the_writer_and_the_outline_put_a_repeated_ids_expression_at_its_own_dimension() {
    // Both orders: the expression at the second holder, then at the first. Each written and
    // outlined at its own constraint, the other's 5 left as it is.
    let radius_line = radius("kb000001", "5");
    let length_line = length("kb000001", "\"=w / 2\"", true);
    for constraints in [
        [radius_line.clone(), length_line.clone()],
        [length_line.clone(), radius_line.clone()],
    ] {
        let held = document(&[W], &constraints.join(", "));
        let written = write(&held).unwrap();
        for line in &constraints {
            assert!(written.contains(line.as_str()), "{line}\n{written}");
        }
        // Stable: the order held is the order written.
        assert!(
            written.find(constraints[0].as_str()).unwrap()
                < written.find(constraints[1].as_str()).unwrap(),
            "{written}"
        );
        let outlined = outline(&held);
        assert!(
            outlined.contains(r#"  constraint {"id": "kb000001", "type": "length", "line": "na000001", "value": "=w / 2" (20), "driving": true}"#),
            "{outlined}"
        );
        assert!(
            outlined.contains(r#"  constraint {"id": "kb000001", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}"#),
            "{outlined}"
        );
    }
}

// ------------------------------------------------- many dimensions

/// A sketch of `n` circles `ca{i}` about `pa{i}` at (20 i, 0), radius 5, and `constraints(i)`
/// for each, with the parameter `r`, 1 mm.
fn circles_text(n: usize, constraints: impl Fn(usize) -> Vec<String>) -> String {
    let points: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"id": "pa{i:06}", "x": {}, "y": 0, "construction": false}}"#,
                20 * i
            )
        })
        .collect();
    let circles: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"id": "ca{i:06}", "center": "pa{i:06}", "radius": 5, "construction": false}}"#
            )
        })
        .collect();
    let constraints: Vec<String> = (0..n).flat_map(constraints).collect();
    text(
        &[r#"{"name": "r", "kind": "length", "value": 1}"#],
        &sketch_of(
            &points.join(", "),
            "",
            &circles.join(", "),
            &constraints.join(", "),
        ),
    )
}

#[test]
fn many_dimensions_held_against_id_order_each_take_their_own_expression() {
    // 120 circles; circle i's radius `kb{119 - i}` is `=r + i mm`, (1 + i) mm, held in
    // descending ID order, each followed by a reference diameter `kd{i}` of 10, ascending.
    // Written in ID order (the radii reversed, then the diameters), each expression is back
    // at its own radius, and the gate works each out to its own value.
    const N: usize = 120;
    let source = circles_text(N, |i| {
        vec![
            format!(
                r#"{{"id": "kb{:06}", "type": "radius", "curve": "ca{i:06}", "value": "=r + {i} mm", "driving": true}}"#,
                N - 1 - i
            ),
            format!(
                r#"{{"id": "kd{i:06}", "type": "diameter", "curve": "ca{i:06}", "value": 10, "driving": false}}"#
            ),
        ]
    });
    let held = read(source.as_bytes()).unwrap();
    let checked = Checked::new(held.clone()).unwrap_or_else(|e| panic!("{:#?}", e.errors()));
    let written = write(checked.document()).unwrap();
    let outlined = outline(&held);
    for i in 0..N {
        let id = format!("kb{:06}", N - 1 - i);
        let want = i64::try_from(1 + i).unwrap() * MM;
        assert_eq!(
            length_of(&form_of(&checked, &id)),
            Length::from_nm(want),
            "{id}"
        );
        assert_eq!(
            length_of(&form_of(&checked, &format!("kd{i:06}"))),
            Length::from_nm(10 * MM)
        );
        let line = format!(
            r#"{{"id": "{id}", "type": "radius", "curve": "ca{i:06}", "value": "=r + {i} mm", "driving": true}}"#
        );
        assert!(written.contains(&line), "{line}");
        let shown = format!(
            r#"{{"id": "{id}", "type": "radius", "curve": "ca{i:06}", "value": "=r + {i} mm" ({}), "driving": true}}"#,
            1 + i
        );
        assert!(outlined.contains(&shown), "{shown}");
    }
    assert!(read(written.as_bytes()).unwrap().canonically_eq(&held));
}

#[test]
fn many_dimensions_reading_no_parameter_are_each_refused_once_and_all_counted() {
    // 120 radii, each `=rr{i}`, a name no parameter has: one reference_broken each, the
    // reader's 0 never judged as a radius's range (section 5.1), so 120 in all, the first
    // PROBLEMS_LISTED listed.
    const N: usize = 120;
    let source = circles_text(N, |i| {
        vec![format!(
            r#"{{"id": "kb{i:06}", "type": "radius", "curve": "ca{i:06}", "value": "=rr{i}", "driving": true}}"#
        )]
    });
    let invalid = validate(&read(source.as_bytes()).unwrap()).unwrap_err();
    assert_eq!(invalid.total(), N as u64, "{:#?}", invalid.errors());
    assert_eq!(invalid.errors().len(), PROBLEMS_LISTED);
    for (i, error) in invalid.errors().iter().enumerate() {
        assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
        assert_eq!(
            error.parameter(),
            Some(format!("constraints.kb{i:06}.value").as_str())
        );
    }
}

// ------------------------------------------------- values at and past their ranges

#[test]
fn a_dimensions_expression_is_rounded_once_then_held_to_its_range() {
    // Rounded to the nanometre or nanodegree, then judged (sections 2.7, 5.1); none of these
    // reads a parameter, so no cause.
    let taken: [(String, Option<i64>, Option<i64>); 7] = [
        // 1000 m is 1e6 mm, the most a length may be.
        (
            length("kb000001", "\"=1000 m\"", true),
            Some(1_000_000 * MM),
            None,
        ),
        // 6e-7 mm rounds to 1 nm.
        (length("kb000001", "\"=6e-7 mm\"", true), Some(1), None),
        // A diameter may be twice a length: 1500 m.
        (
            diameter("kb000001", "\"=1500 m\""),
            Some(1_500_000 * MM),
            None,
        ),
        // A distance_x is signed: -w is -40 mm.
        (distance_x("kb000001", "\"=-w\""), Some(-40 * MM), None),
        // 360° + 4e-10° rounds to 360°, the most.
        (
            angle("kb000001", "\"=360 deg + 4e-10 deg\"", true),
            None,
            Some(360 * DEGREE),
        ),
        (
            angle("kb000001", "\"=-360 deg\"", true),
            None,
            Some(-360 * DEGREE),
        ),
        // 6 rad is 6 × (180 / π) = 343.774677078493…°, 343774677078 nanodegrees.
        (
            angle("kb000001", "\"=6 rad\"", true),
            None,
            Some(343_774_677_078),
        ),
    ];
    for (constraint, nm, ndeg) in taken {
        let checked = gated(&[W], &constraint);
        let form = form_of(&checked, "kb000001");
        match (nm, ndeg) {
            (Some(nm), None) => assert_eq!(length_of(&form), Length::from_nm(nm), "{constraint}"),
            (None, Some(ndeg)) => {
                assert_eq!(angle_of(&form), Angle::from_ndeg(ndeg), "{constraint}");
            }
            _ => unreachable!(),
        }
    }
    let refused = [
        // 1e6 mm + 1 nm.
        (
            length("kb000001", "\"=1000 m + 1e-6 mm\"", true),
            "a length's value is 1000000.000001 mm, but it must be above 0 and at most 1000000 mm",
        ),
        // 4e-7 mm rounds to 0.
        (
            length("kb000001", "\"=4e-7 mm\"", true),
            "a length's value is 0 mm, but it must be above 0 and at most 1000000 mm",
        ),
        (
            radius("kb000001", "\"=1500 m\""),
            "a radius's value is 1500000 mm, but it must be above 0 and at most 1000000 mm",
        ),
        (
            distance_x("kb000001", "\"=-1001 m\""),
            "a distance_x's value is -1001000 mm, but it must be at most 1000000 mm either way",
        ),
        // 360° + 1e-9° is one nanodegree past.
        (
            angle("kb000001", "\"=360 deg + 1e-9 deg\"", true),
            "an angle's value is 360.000000001 degrees, but it must be at most 360 either way",
        ),
    ];
    for (constraint, message) in refused {
        let error = the_refusal(&[W], &constraint);
        assert_eq!(
            (
                error.code(),
                error.parameter(),
                error.message(),
                error.cause()
            ),
            (
                ErrorCode::InvalidInput,
                Some("constraints.kb000001.value"),
                message,
                None
            ),
            "{constraint}"
        );
    }
}

#[test]
fn a_dimensions_expression_that_isnt_finite_or_doesnt_fit_is_refused_at_its_operation() {
    // Section 4.3's rows, at the dimension's path, once: the reader's 0 left there is never
    // judged. Each quoted as the document keeps it, canonical (`1e31` printed plainly).
    let cases: [(&str, String, Option<&str>); 5] = [
        (
            "\"=1 mm / 0\"",
            "\"=1 mm / 0\" divides by 0 at column 6".to_owned(),
            None,
        ),
        (
            "\"=w / (w - 40 mm)\"",
            "\"=w / (w - 40 mm)\" divides by 0 at column 3".to_owned(),
            Some("\"=w / (w - 40 mm)\" reads w = 40 mm"),
        ),
        (
            "\"=10 ^ 400 * 1 mm\"",
            "\"=10 ^ 400 * 1 mm\" overflows at column 4".to_owned(),
            None,
        ),
        (
            "\"=1e31 mm\"",
            format!(
                "\"=1{} mm\" is 1e31 mm, beyond what constraints.kb000001.value can hold",
                "0".repeat(31)
            ),
            None,
        ),
        (
            "\"=1e32 mm\"",
            "\"=1e32 mm\" writes 1e32, whose plain decimal is longer than the 32 characters a number may be"
                .to_owned(),
            None,
        ),
    ];
    for (value, message, cause) in cases {
        let error = the_refusal(&[W], &length("kb000001", value, true));
        assert_eq!(
            (
                error.code(),
                error.feature(),
                error.parameter(),
                error.message(),
                error.cause()
            ),
            (
                ErrorCode::InvalidInput,
                Some("s0000001"),
                Some("constraints.kb000001.value"),
                message.as_str(),
                cause
            ),
            "{value}"
        );
    }
}

#[test]
fn a_dimensions_expression_of_another_unit_is_refused_in_its_fields_words() {
    // Section 4.3: `"={t}" is {unit}, and {field} is a length` (an angle), no suggestion; the
    // cause names what it read.
    let error = the_refusal(&[W], &length("kb000001", "\"=30 deg\"", true));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000001.value",
            "\"=30 deg\" is an angle, and constraints.kb000001.value is a length",
            None,
            None,
        )
    );
    let error = the_refusal(&[W], &angle("kb000001", "\"=w\"", true));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000001.value",
            "\"=w\" is a length, and constraints.kb000001.value is an angle",
            Some("\"=w\" is 40 mm, from w = 40 mm"),
            None,
        )
    );
    let error = the_refusal(&[W], &radius("kb000001", "\"=2 mm * 3 mm\""));
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("constraints.kb000001.value"),
            "\"=2 mm * 3 mm\" is a quantity in mm^2, and constraints.kb000001.value is a length",
            None,
        )
    );
}

#[test]
fn a_dimensions_expression_is_kept_in_its_canonical_spelling_and_found_whatever_its_keys_order() {
    // Section 3.3: `=( w/2 )` is written `=(w / 2)`. And `driving` written before `value`:
    // a driving dimension's expression is still kept, 20 mm; a reference's still refused.
    let checked = gated(&[W], &length("kb000001", "\"=( w/2 )\"", true));
    assert_eq!(
        length_of(&form_of(&checked, "kb000001")),
        Length::from_nm(20 * MM)
    );
    let written = write(checked.document()).unwrap();
    assert!(written.contains(r#""value": "=(w / 2)""#), "{written}");
    let first = r#"{"id": "kb000001", "type": "length", "line": "na000001", "driving": true, "value": "=w / 2"}"#;
    let checked =
        Checked::new(document(&[W], first)).unwrap_or_else(|e| panic!("{:#?}", e.errors()));
    assert_eq!(
        length_of(&form_of(&checked, "kb000001")),
        Length::from_nm(20 * MM)
    );
    let reference = r#"{"id": "kb000001", "type": "length", "line": "na000001", "driving": false, "value": "=w / 2"}"#;
    let source = text(&[W], &sketch(reference));
    let error = the_refusal(&[W], reference);
    assert_eq!(
        error.message(),
        format!(
            "constraints.kb000001.value takes no expression: a reference dimension's value is the solve's{}",
            at(&source, "\"=w / 2\"")
        )
    );
}

// ------------------------------------------------- reference dimensions holding strings

#[test]
fn a_reference_dimensions_string_is_the_wrong_kind_or_takes_no_expression() {
    // Section 4.1's second row: a string not starting with `=` is the wrong kind, as today,
    // with no words of expressions; `"=…"`, even `=` alone, takes no expression.
    let cases = [
        (
            length("kb000001", "\"abc\"", false),
            "\"abc\"",
            "constraints.kb000001.value is a string, not a length in millimetres",
            "write constraints.kb000001.value as a number, such as 10.5",
        ),
        (
            angle("kb000001", "\"45 deg\"", false),
            "\"45 deg\"",
            "constraints.kb000001.value is a string, not an angle in degrees",
            "write constraints.kb000001.value as a number, such as 45",
        ),
        (
            angle("kb000001", "\"=t\"", false),
            "\"=t\"",
            "constraints.kb000001.value takes no expression: a reference dimension's value is the solve's",
            "write constraints.kb000001.value as a number",
        ),
        (
            length("kb000001", "\"=\"", false),
            "\"=\"",
            "constraints.kb000001.value takes no expression: a reference dimension's value is the solve's",
            "write constraints.kb000001.value as a number",
        ),
    ];
    for (constraint, needle, message, suggestion) in cases {
        let source = text(&[W, T], &sketch(&constraint));
        let error = the_refusal(&[W, T], &constraint);
        assert_eq!(
            said(&error),
            (
                ErrorCode::InvalidInput,
                "s0000001",
                "constraints.kb000001.value",
                format!("{message}{}", at(&source, needle)).as_str(),
                None,
                Some(suggestion),
            ),
            "{constraint}"
        );
    }
}

#[test]
fn a_dimensions_driving_missing_or_not_a_boolean_is_refused_as_itself_before_its_expression() {
    // `dimension_value` reads `driving` first: neither case is called an expression's.
    let missing = r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": "=w"}"#;
    let error = the_refusal(&[W], missing);
    assert_eq!(
        (error.code(), error.parameter()),
        (
            ErrorCode::InvalidInput,
            Some("constraints.kb000001.driving")
        ),
        "{error:?}"
    );
    assert!(!error.message().contains("expression"), "{error:?}");
    let string = r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": "=w", "driving": "yes"}"#;
    let error = the_refusal(&[W], string);
    assert_eq!(
        error.parameter(),
        Some("constraints.kb000001.driving"),
        "{error:?}"
    );
    assert!(
        error
            .message()
            .starts_with("constraints.kb000001.driving is a string, not true or false"),
        "{error:?}"
    );
}

// ------------------------------------------------- over the commands

struct Opened {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    sketches: FakeSketches,
    id: SessionId,
    path: PathBuf,
}

/// A session of the sketch with `constraints`, `w` 40 and `t` 90, the model rebuilt.
fn opened(constraints: &str) -> Opened {
    opened_text(&text(&[W, T], &sketch(constraints)))
}

/// A session of the document `text`, the model rebuilt.
fn opened_text(text: &str) -> Opened {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let kernel = Arc::new(FakeKernel::new(2).unwrap());
    let sketches = FakeSketches::new();
    let solver = sketches.clone();
    let sessions = Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    );
    let path = dir.path().join("a.silico");
    std::fs::write(&path, text).unwrap();
    let id = answer(sessions.open(&path, false)).session.unwrap().id;
    answer(sessions.check(&id, CheckModel::Current { fresh: false }));
    Opened {
        _dir: dir,
        sessions,
        sketches,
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

    fn read(&self) -> String {
        answer(
            self.sessions
                .check(&self.id, CheckModel::Current { fresh: false }),
        );
        let read = answer(self.sessions.sketch(&self.id, ModelChoice::Current, s1()))
            .result
            .unwrap();
        wire(&read.to_wire(), Layout::Canonical).unwrap()
    }

    fn set(&self, field: &str, value: &str) -> Result<(), Vec<Error>> {
        answer(self.sessions.set_field(
            &self.id,
            self.revision(),
            s1(),
            field.to_owned(),
            json(value),
        ))
        .result
        .map(|_| ())
        .map_err(|problems| problems.errors().to_vec())
    }

    /// `sketch_add` of `points` and `constraints` (each a JSON list's items).
    fn add(&self, points: &str, constraints: &str) -> Result<(), Vec<Error>> {
        let empty = || json("[]");
        answer(self.sessions.sketch_add(
            &self.id,
            self.revision(),
            s1(),
            NewMembers {
                points: json(&format!("[{points}]")),
                lines: empty(),
                circles: empty(),
                arcs: empty(),
                constraints: json(&format!("[{constraints}]")),
            },
        ))
        .result
        .map(|_| ())
        .map_err(|problems| problems.errors().to_vec())
    }
}

fn s1() -> FeatureId {
    FeatureId::new("s0000001").unwrap()
}

fn element(id: &str) -> ElementId {
    ElementId::new(id).unwrap()
}

fn json(text: &str) -> Node {
    document::json::read(text.as_bytes()).unwrap()
}

#[test]
fn set_field_puts_an_expression_on_a_driving_dimension_and_refuses_one_on_a_reference() {
    // Section 6.3: an expression replaces a number; section 4.1: a reference's value takes
    // none, in the reader's words at the request's field, with no place.
    let f = opened(&[length("kb000001", "40", false), radius("kb000002", "5")].join(", "));
    f.set("constraints.kb000002.value", "\"=w / 4\"").unwrap();
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000002", "type": "radius", "curve": "ca000001", "value": "=w / 4", "driving": true}"#),
        "{file}"
    );
    // 40 / 4 = 10.
    let read = f.read();
    assert!(
        read.contains(r#""value": 10, "driving": true, "expression": "=w / 4""#),
        "{read}"
    );
    let errors = f.set("constraints.kb000001.value", "\"=w\"").unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        said(&errors[0]),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000001.value",
            "constraints.kb000001.value takes no expression: a reference dimension's value is the solve's",
            None,
            Some("write constraints.kb000001.value as a number"),
        )
    );
    assert_eq!(f.file(), file);
}

#[test]
fn set_field_of_an_expression_out_of_range_or_unreadable_changes_nothing() {
    let f = opened(&length("kb000001", "40", true));
    let before = f.file();
    // w - 40 mm = 0 mm: the length's range, its cause the expression's.
    let errors = f
        .set("constraints.kb000001.value", "\"=w - 40 mm\"")
        .unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        (
            errors[0].parameter(),
            errors[0].message(),
            errors[0].cause()
        ),
        (
            Some("constraints.kb000001.value"),
            "a length's value is 0 mm, but it must be above 0 and at most 1000000 mm",
            Some("\"=w - 40 mm\" is 0 mm, from w = 40 mm"),
        )
    );
    // `=` alone: nothing after it (section 4.1).
    let errors = f.set("constraints.kb000001.value", "\"=\"").unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        (
            errors[0].code(),
            errors[0].feature(),
            errors[0].parameter(),
            errors[0].message()
        ),
        (
            ErrorCode::InvalidInput,
            Some("s0000001"),
            Some("constraints.kb000001.value"),
            "\"=\" can't be read at column 1: nothing after ="
        )
    );
    assert_eq!(f.file(), before);
    // Nothing left broken: the next edit is taken.
    f.set("constraints.kb000001.value", "\"=w\"").unwrap();
    assert!(f.file().contains(r#""value": "=w""#));
}

#[test]
fn set_field_renaming_a_dimensions_id_carries_its_expression_with_it() {
    let f = opened(&length("kb000001", "\"=w\"", true));
    f.set("constraints.kb000001.id", "\"kb000099\"").unwrap();
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000099", "type": "length", "line": "na000001", "value": "=w", "driving": true}"#),
        "{file}"
    );
    assert!(!file.contains("kb000001"), "{file}");
    let read = f.read();
    assert!(
        read.contains(r#""id": "kb000099", "type": "length", "line": "na000001", "value": 40, "driving": true, "expression": "=w""#),
        "{read}"
    );
}

#[test]
fn set_field_switches_a_numbered_dimension_beside_an_expression_and_refuses_the_expressions_own() {
    // The refusal is the dimension's own: a numbered radius beside `=w` becomes a reference;
    // then `=w`'s own switch is refused in section 4.3's words.
    let f = opened(&[length("kb000001", "\"=w\"", true), radius("kb000002", "5")].join(", "));
    f.set("constraints.kb000002.driving", "false").unwrap();
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000002", "type": "radius", "curve": "ca000001", "value": 5, "driving": false}"#),
        "{file}"
    );
    assert!(file.contains(r#""value": "=w", "driving": true"#), "{file}");
    let errors = f.set("constraints.kb000001.driving", "false").unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        (errors[0].parameter(), errors[0].message()),
        (
            Some("constraints.kb000001.driving"),
            "constraints.kb000001 is driven by \"=w\": write its value as a number before making it a reference"
        )
    );
    assert_eq!(f.file(), file);
    // The whole member set at once, past the `.driving` path: a reference holding `=w` is
    // still refused (section 4.1's words), never its expression dropped silently; with a
    // number, the switch is taken and no expression is left behind for it.
    let errors = f
        .set(
            "constraints.kb000001",
            r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": "=w", "driving": false}"#,
        )
        .unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        (errors[0].parameter(), errors[0].message()),
        (
            Some("constraints.kb000001.value"),
            "constraints.kb000001.value takes no expression: a reference dimension's value is the solve's"
        )
    );
    assert_eq!(f.file(), file);
    f.set(
        "constraints.kb000001",
        r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": 40, "driving": false}"#,
    )
    .unwrap();
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": 40, "driving": false}"#),
        "{file}"
    );
    assert!(!file.contains("\"=w\""), "{file}");
}

#[test]
fn sketch_add_refuses_an_expression_on_a_relation_as_it_refuses_a_number_there() {
    // A horizontal has no `value`: an expression there is refused where a number is, in the
    // same words, never taken as a dimension's.
    let f = opened(&length("kb000001", "\"=w\"", true));
    let before = f.file();
    let relation = |value: &str| {
        format!(
            r#"{{"id": "kb000002", "type": "horizontal", "line": "na000001", "value": {value}}}"#
        )
    };
    let with_expression = f.add("", &relation("\"=w\"")).unwrap_err();
    let with_number = f.add("", &relation("5")).unwrap_err();
    assert_eq!(with_expression.len(), 1, "{with_expression:#?}");
    let shown = |e: &Error| {
        (
            e.code(),
            e.parameter().map(str::to_owned),
            e.message().to_owned(),
        )
    };
    assert_eq!(shown(&with_expression[0]), shown(&with_number[0]));
    assert_eq!(
        with_expression[0].parameter(),
        Some("constraints.kb000002.value")
    );
    assert_eq!(f.file(), before);
}

#[test]
fn sketch_add_refuses_an_expression_on_a_new_reference_dimension() {
    let f = opened(&length("kb000001", "\"=w\"", true));
    let before = f.file();
    let errors = f.add("", &length("kb000002", "\"=w\"", false)).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert_eq!(
        said(&errors[0]),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000002.value",
            "constraints.kb000002.value takes no expression: a reference dimension's value is the solve's",
            None,
            Some("write constraints.kb000002.value as a number"),
        )
    );
    assert_eq!(f.file(), before);
}

#[test]
fn sketch_add_of_a_dimension_reusing_an_id_moves_no_expression() {
    // An add's member named by its place (its ID repeated in the batch, or a new point's)
    // keeps its expression by that place in the batch, which is another constraint's place in
    // the sketch: each is refused whole, the sketch's `=w` where it was.
    let f = opened(&length("kb000001", "\"=w\"", true));
    let before = f.file();
    // The sketch's own ID.
    assert!(f.add("", &radius("kb000001", "\"=w / 8\"")).is_err());
    // A new point's ID.
    assert!(
        f.add(
            r#"{"id": "kb000002", "x": 1, "y": 1, "construction": false}"#,
            &radius("kb000002", "\"=w / 8\"")
        )
        .is_err()
    );
    // Repeated in the batch, the second by its place.
    assert!(
        f.add(
            "",
            &[radius("kb000003", "7"), radius("kb000003", "\"=w / 8\"")].join(", ")
        )
        .is_err()
    );
    assert_eq!(f.file(), before);
    // And then one of its own is taken, both expressions where they belong.
    f.add("", &radius("kb000002", "\"=w / 8\"")).unwrap();
    let file = f.file();
    assert!(file.contains(&length("kb000001", "\"=w\"", true)), "{file}");
    assert!(file.contains(&radius("kb000002", "\"=w / 8\"")), "{file}");
}

#[test]
fn sketch_add_of_dimensions_out_of_id_order_each_keeps_its_expression() {
    // One add, held kb000009, kb000002, kb000005: each expression at its own dimension, and
    // the read works each out: 40 / 8 = 5, 40 / 2 = 20, 360° / 8 = 45°.
    let f = opened("");
    let added = [
        radius("kb000009", "\"=w / 8\""),
        length("kb000002", "\"=w / 2\"", true),
        angle("kb000005", "\"=360 deg / 8\"", true),
    ];
    f.add("", &added.join(", ")).unwrap();
    let file = f.file();
    for line in &added {
        assert!(file.contains(line.as_str()), "{line}\n{file}");
    }
    let read = f.read();
    for shown in [
        r#""value": 5, "driving": true, "expression": "=w / 8""#,
        r#""value": 20, "driving": true, "expression": "=w / 2""#,
        r#""value": 45, "driving": true, "expression": "=360 deg / 8""#,
    ] {
        assert!(read.contains(shown), "{shown}\n{read}");
    }
}

#[test]
fn a_dimension_removed_takes_its_expression_and_its_id_added_again_holds_its_own_number() {
    let f = opened(
        &[
            length("kb000001", "\"=w\"", true),
            radius("kb000002", "\"=w / 8\""),
        ]
        .join(", "),
    );
    answer(f.sessions.sketch_remove(
        &f.id,
        f.revision(),
        s1(),
        vec![Reference::new("kb000002").unwrap()],
    ))
    .result
    .unwrap();
    let file = f.file();
    assert!(!file.contains("=w / 8"), "{file}");
    assert!(file.contains(r#""value": "=w""#), "{file}");
    // The ID again, with a number: never the old expression.
    f.add("", &radius("kb000002", "7")).unwrap();
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000002", "type": "radius", "curve": "ca000001", "value": 7, "driving": true}"#),
        "{file}"
    );
    let read = f.read();
    assert!(
        read.contains(r#""value": 7, "driving": true, "expression": null"#),
        "{read}"
    );
}

#[test]
fn a_split_carries_each_dimension_with_its_expression() {
    // docs/ports/sketch-edit.md §3: a split line's length becomes the distance of its outer
    // ends, pa000001 and pa000002, keeping its ID and so its `=w`; a split circle's radius
    // stays on the start-side arc, which keeps the circle's ID, with its `=w / 8`.
    let f = opened(
        &[
            length("kb000001", "\"=w\"", true),
            radius("kb000002", "\"=w / 8\""),
        ]
        .join(", "),
    );
    answer(f.sessions.sketch_split(
        &f.id,
        f.revision(),
        s1(),
        element("na000001"),
        vec![[15.0, 0.0]],
        None,
    ))
    .result
    .unwrap();
    answer(f.sessions.sketch_split(
        &f.id,
        f.revision(),
        s1(),
        element("ca000001"),
        vec![[5.0, 20.0], [-5.0, 20.0]],
        None,
    ))
    .result
    .unwrap();
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000001", "type": "distance", "a": "pa000001", "b": "pa000002", "value": "=w", "driving": true}"#),
        "{file}"
    );
    assert!(file.contains(&radius("kb000002", "\"=w / 8\"")), "{file}");
    let read = f.read();
    assert!(
        read.contains(r#""value": 40, "driving": true, "expression": "=w""#),
        "{read}"
    );
    assert!(
        read.contains(r#""value": 5, "driving": true, "expression": "=w / 8""#),
        "{read}"
    );
}

/// The trim fixture: the line na000001, (0, 0) to (40, 0), crossed by vertical cutters
/// na000002 at x 10 and na000003 at x 30, with `constraints`, `w` 40 and `t` 90.
fn trim_fixture(constraints: &str) -> Opened {
    let point = |id: &str, x: i32, y: i32| {
        format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
    };
    let line = |id: &str, from: &str, to: &str| {
        format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": false}}"#)
    };
    let points = [
        point("pa000001", 0, 0),
        point("pa000002", 40, 0),
        point("pa000003", 10, -10),
        point("pa000004", 10, 10),
        point("pa000005", 30, -10),
        point("pa000006", 30, 10),
    ]
    .join(", ");
    let lines = [
        line("na000001", "pa000001", "pa000002"),
        line("na000002", "pa000003", "pa000004"),
        line("na000003", "pa000005", "pa000006"),
    ]
    .join(", ");
    opened_text(&text(&[W, T], &sketch_of(&points, &lines, "", constraints)))
}

#[test]
fn a_trim_keeping_both_ends_makes_the_length_their_distance_with_its_expression() {
    // §4's table (`2779f0b29f`): two pieces left, the length is the outer ends' distance,
    // its ID and its `=w` kept; the angle `=t` to a cutter goes to both pieces.
    let f = trim_fixture(
        r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": "=w", "driving": true}, {"id": "kb000002", "type": "angle", "a": "na000001", "b": "na000002", "value": "=t", "driving": true}"#,
    );
    let cut = answer(f.sessions.sketch_trim(
        &f.id,
        f.revision(),
        s1(),
        element("na000001"),
        [20.0, 0.0],
        None,
    ))
    .result
    .unwrap();
    assert_eq!(cut.pieces.len(), 2, "{cut:?}");
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "kb000001", "type": "distance", "a": "pa000001", "b": "pa000002", "value": "=w", "driving": true}"#),
        "{file}"
    );
    assert_eq!(file.matches(r#""value": "=t""#).count(), 2, "{file}");
}

#[test]
fn a_trim_leaving_one_piece_drops_the_length_and_its_expression() {
    // Trimmed at (5, 0), between the start and the cutter at 10: one piece, an end gone, so
    // the length is dropped (`2779f0b29f`), and its `=w` with it, never left for a value the
    // sketch no longer has.
    let f = trim_fixture(
        r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": "=w", "driving": true}"#,
    );
    answer(f.sessions.sketch_trim(
        &f.id,
        f.revision(),
        s1(),
        element("na000001"),
        [5.0, 0.0],
        None,
    ))
    .result
    .unwrap();
    let file = f.file();
    assert!(!file.contains("kb000001"), "{file}");
    assert!(!file.contains("\"=w\""), "{file}");
    // Still a sketch the gate takes: the read is answered.
    let read = f.read();
    assert!(!read.contains("\"expression\": \"=w\""), "{read}");
}

#[test]
fn the_solve_is_asked_again_when_a_parameter_changes_and_never_for_another_text_of_its_value() {
    // Section 5.3: the solve's key is the sketch with each expression replaced by its rounded
    // value, so `=w / 2` at w 40 and the plain 20 send the same system, and w 50 another.
    let with = |w: &str, value: &str| {
        let parameter = format!(r#"{{"name": "w", "kind": "length", "value": {w}}}"#);
        text(
            &[parameter.as_str()],
            &sketch(&length("kb000001", value, true)),
        )
    };
    let f = opened_text(&with("40", "\"=w / 2\""));
    let first = f.sketches.requests();
    assert!(!first.is_empty());
    let system = first.last().unwrap().clone();
    answer(
        f.sessions
            .replace_text(&f.id, f.revision(), with("40", "20")),
    )
    .result
    .unwrap();
    answer(
        f.sessions
            .check(&f.id, CheckModel::Current { fresh: false }),
    );
    for request in &f.sketches.requests()[first.len()..] {
        assert_eq!(*request, system, "the plain 20 sent another system");
    }
    let asked = f.sketches.requests().len();
    answer(
        f.sessions
            .replace_text(&f.id, f.revision(), with("50", "\"=w / 2\"")),
    )
    .result
    .unwrap();
    answer(
        f.sessions
            .check(&f.id, CheckModel::Current { fresh: false }),
    );
    let after = f.sketches.requests();
    assert!(after.len() > asked, "w 50 wasn't solved");
    assert_ne!(*after.last().unwrap(), system);
    // 50 / 2 = 25, the expression as written.
    let read = f.read();
    assert!(
        read.contains(r#""value": 25, "driving": true, "expression": "=w / 2""#),
        "{read}"
    );
}

#[test]
fn a_drags_end_keeps_a_length_and_an_angle_driven_by_expressions() {
    // Section 7: the drag's end writes stored coordinates alone. The fake puts the dragged
    // line end at the cursor, nudged by a thousandth of where it began: (30 + 40 / 1000,
    // 5 + 0 / 1000).
    let constraints = [
        length("kb000001", "\"=w\"", true),
        angle("kb000002", "\"=t\"", true),
    ]
    .join(", ");
    let f = opened(&constraints);
    answer(
        f.sessions
            .drag_begin(&f.id, s1(), DragGrab::Point(element("pa000002"))),
    )
    .result
    .unwrap();
    answer(f.sessions.drag_move(&f.id, [30.0, 5.0]))
        .result
        .unwrap();
    let ended = answer(f.sessions.drag_end(&f.id, Some([30.0, 5.0])))
        .result
        .unwrap();
    assert!(ended.changed);
    let file = f.file();
    assert!(
        file.contains(r#"{"id": "pa000002", "x": 30.04, "y": 5, "construction": false}"#),
        "{file}"
    );
    assert!(file.contains(&length("kb000001", "\"=w\"", true)), "{file}");
    assert!(file.contains(&angle("kb000002", "\"=t\"", true)), "{file}");
}

// ------------------------------------------------- the Modify box's reader

fn w_parameter() -> Parameter {
    Parameter {
        name: "w".to_owned(),
        kind: ParameterKind::Length,
        value: ParameterValue::Length(Length::from_nm(40 * MM)),
        note: None,
    }
}

fn t_parameter() -> Parameter {
    Parameter {
        name: "t".to_owned(),
        kind: ParameterKind::Angle,
        value: ParameterValue::Angle(Angle::from_ndeg(90 * DEGREE)),
        note: None,
    }
}

fn line_ref(id: &str) -> Reference {
    Reference::new(id).unwrap()
}

/// A driving length dimension, as Smart Dimension measures one.
fn length_form(driving: bool) -> Form {
    Form::Length {
        line: line_ref("na000001"),
        value: Length::from_nm(10 * MM),
        driving,
    }
}

fn angle_form() -> Form {
    Form::Angle {
        a: line_ref("na000001"),
        b: line_ref("na000002"),
        reversed: false,
        value: Angle::from_ndeg(30 * DEGREE),
        driving: true,
    }
}

/// What `text` typed in the box of the dimension `form` at `path` gives, over `w` and `t`.
fn typed(form: &Form, path: &str, text: &str) -> Result<Typed, Message> {
    let sketch = s1();
    let parameters = [w_parameter(), t_parameter()];
    let field = TypedField::dimension(&sketch, path, form, None, &parameters).unwrap();
    read_typed(&field, text)
}

/// The box's refusal, as a value refused.
fn refusal(read: Result<Typed, Message>) -> Error {
    match read {
        Err(Message::ValueRefused(error)) => error,
        other => panic!("not refused as a value: {other:?}"),
    }
}

const AT: &str = "constraints.kb000004.value";

#[test]
fn the_box_refuses_an_equals_sign_alone_or_doubled_in_the_languages_words() {
    // Section 4.1: `=` alone has nothing after it, its outer spaces trimmed; a second `=` is
    // a character the language hasn't (section 7), at column 1, with no suggestion.
    for text in ["=", "   =   "] {
        let error = refusal(typed(&length_form(true), AT, text));
        assert_eq!(
            said(&error),
            (
                ErrorCode::InvalidInput,
                "s0000001",
                AT,
                "\"=\" can't be read at column 1: nothing after =",
                None,
                None,
            ),
            "{text:?}"
        );
    }
    let error = refusal(typed(&length_form(true), AT, "=="));
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some(AT),
            "\"==\" has = (U+003D) at column 1, which no expression may hold",
            None
        )
    );
}

#[test]
fn the_box_names_a_typographic_operator_by_its_code_point_and_the_ascii_to_write() {
    // Section 4.1's character row: × at column 3 of `w × 2`, suggesting `*`. Without the `=`
    // it's no number and no expression: the string refusal.
    let error = refusal(typed(&length_form(true), AT, "=w \u{d7} 2"));
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some(AT),
            "\"=w \u{d7} 2\" has \u{d7} (U+00D7) at column 3, which no expression may hold",
            Some("write * (U+002A)")
        )
    );
    let error = refusal(typed(&length_form(true), AT, "5 \u{d7} 2"));
    assert_eq!(
        (error.parameter(), error.message()),
        (
            Some(AT),
            "constraints.kb000004.value is a string, not a length in millimetres or an expression"
        )
    );
}

#[test]
fn the_box_reads_an_expression_nested_64_deep_and_refuses_65() {
    // Section 2.6: each parenthesis a level. 64 read, sent as written (its canonical text);
    // 65 refused naming 65.
    let nested = |depth: usize| format!("={}5{} mm", "(".repeat(depth), ")".repeat(depth));
    assert_eq!(
        typed(&length_form(true), AT, &nested(64)).unwrap(),
        Typed::Expression(nested(64))
    );
    let error = refusal(typed(&length_form(true), AT, &nested(65)));
    assert_eq!(
        (error.parameter(), error.message().to_owned()),
        (
            Some(AT),
            format!(
                "\"{}\" nests 65 deep, more than the 64 an expression may",
                nested(65)
            )
        )
    );
}

#[test]
fn the_box_refuses_a_text_past_1000_bytes_quoting_its_first_40_characters() {
    // 1001 bytes after the `=`: section 2.6, quoted to its first 40 characters.
    let text = format!("={}1", "1+".repeat(500));
    assert_eq!(text.len() - 1, 1001);
    let error = refusal(typed(&length_form(true), AT, &text));
    assert_eq!(
        (error.parameter(), error.message().to_owned()),
        (
            Some(AT),
            format!(
                "\"={}\"… is 1001 bytes, more than the 1000 an expression may be",
                &text[1..40]
            )
        )
    );
}

#[test]
fn the_box_reads_a_unit_word_of_its_kind_and_refuses_one_of_another() {
    // Section 7: a number and one unit word of the field's kind is the number it evaluates
    // to, rounded as the kind is written; another kind's refused in section 4.3's words,
    // quoted as typed (trimmed), with no `=` and no suggestion.
    assert_eq!(
        typed(&length_form(true), AT, "1 ft").unwrap(),
        Typed::Value(TypedValue::Length(Length::from_nm(304_800_000)))
    );
    // 6 × (180 / π) = 343.774677078493…°.
    assert_eq!(
        typed(&angle_form(), "constraints.kb000007.value", " 6 rad ").unwrap(),
        Typed::Value(TypedValue::Angle(Angle::from_ndeg(343_774_677_078)))
    );
    // -0 mm evaluates to 0; the gate judges it, not the box.
    assert_eq!(
        typed(&length_form(true), AT, "-0 mm").unwrap(),
        Typed::Value(TypedValue::Length(Length::from_nm(0)))
    );
    let error = refusal(typed(&length_form(true), AT, "1 rad"));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            AT,
            "\"1 rad\" is an angle, and constraints.kb000004.value is a length",
            None,
            None,
        )
    );
    let error = refusal(typed(
        &angle_form(),
        "constraints.kb000007.value",
        "  -2 in ",
    ));
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("constraints.kb000007.value"),
            "\"-2 in\" is a length, and constraints.kb000007.value is an angle",
            None
        )
    );
    // A parameter of the other kind, as an expression: section 4.3's row.
    let error = refusal(typed(&length_form(true), AT, "=t"));
    assert_eq!(
        (error.code(), error.parameter(), error.message()),
        (
            ErrorCode::InvalidInput,
            Some(AT),
            "\"=t\" is an angle, and constraints.kb000004.value is a length"
        )
    );
}

#[test]
fn the_box_refuses_a_number_past_what_a_length_holds_with_or_without_its_unit() {
    // A plain number as the document reads one (SD9): -0 is zero with a minus sign, and
    // 1e400 too large. With a unit word: 1e31 mm is past i64::MAX nanometres, section 2.7's
    // `beyond what {field} can hold`, its value as its shortest round trip (`1e31 mm`).
    let error = refusal(typed(&length_form(true), AT, "-0"));
    assert!(
        error
            .message()
            .contains("is zero written with a minus sign"),
        "{error:?}"
    );
    let error = refusal(typed(&length_form(true), AT, "1e400"));
    assert!(error.message().contains("1e400 is too large"), "{error:?}");
    let error = refusal(typed(&length_form(true), AT, "1e31 mm"));
    assert_eq!(
        (error.parameter(), error.message()),
        (
            Some(AT),
            "\"1e31 mm\" is 1e31 mm, beyond what constraints.kb000004.value can hold"
        )
    );
}

#[test]
fn the_box_offers_no_new_parameter_for_a_name_differing_from_one_only_by_case() {
    // Broke before the fix: `read_typed` offered `Typed::NewParameter("W")` beside `w`, a
    // parameter `add_parameter` refuses (two that differ only in case, section 4.2). Section
    // 4.3 keeps "add one named" from such a name; the box answers as the gate would:
    // reference_broken, no offer, its candidates section 4.3's nearest: `w` (no edits once
    // lower-cased), then `t` (one).
    for text in ["=W", "W"] {
        let error = refusal(typed(&length_form(true), AT, text));
        assert_eq!(
            (
                error.code(),
                error.parameter(),
                error.message(),
                error.candidates(),
                error.suggestion()
            ),
            (
                ErrorCode::ReferenceBroken,
                Some(AT),
                "\"=W\" reads W, which no parameter is named",
                &["w".to_owned(), "t".to_owned()][..],
                Some("write the name of one of the document's parameters"),
            ),
            "{text:?}"
        );
    }
}

#[test]
fn the_box_offers_no_new_parameter_for_a_name_past_64_bytes() {
    // Broke before the fix: `=` and 65 letters is a word the language reads but no parameter
    // can be named (section 2.5: at most 64 bytes); `read_typed` offered to make it, which
    // `add_parameter` refuses. As the gate answers it: reference_broken, without "or add one
    // named".
    let text = format!("={}", "a".repeat(65));
    let error = refusal(typed(&length_form(true), AT, &text));
    assert_eq!(
        (error.code(), error.parameter(), error.suggestion()),
        (
            ErrorCode::ReferenceBroken,
            Some(AT),
            Some("write the name of one of the document's parameters"),
        )
    );
}
