//! M7.4: expressions in a sketch's driving dimensions (docs/design/m7.0-parameters.md,
//! sections 3.2, 4.1, 4.3, 5.3, and 6.4): kept beside the sketch by the dimension's path,
//! written back in its place, worked out by the gate and rounded once, a reference
//! dimension's value and a stored coordinate refused one; the outline's and the `sketch`
//! read's values; and the sketch edits that keep, drop, or refuse them. Every expected value
//! is worked by hand from the design: messages in its words, values from its arithmetic.

use std::path::PathBuf;
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, ToWire, write as wire};
use silico_core::command::{
    CheckModel, DragGrab, ModelChoice, NewMembers, Revision, SessionId, Sessions, outline,
};
use silico_core::document::json::Node;
use silico_core::document::{
    self, Angle, Checked, Document, FeatureId, Form, Length, NamingScheme, Operation, Reference,
    read, validate, write,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};
use tempfile::TempDir;

use crate::sessions::answer;

/// `w`, a length of 40.
const W: &str = r#"{"name": "w", "kind": "length", "value": 40}"#;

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

/// The sketch `s0000001` on XY: a line `na000001` from (0, 0) to (40, 0), a circle
/// `ca000001` about (0, 20) of radius 5, and `constraints` (each as written).
fn sketch(constraints: &str) -> String {
    format!(
        r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": false}}, {{"id": "pa000002", "x": 40, "y": 0, "construction": false}}, {{"id": "pa000003", "x": 0, "y": 20, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}], "circles": [{{"id": "ca000001", "center": "pa000003", "radius": 5, "construction": false}}], "arcs": [], "constraints": [{constraints}]}}"#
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

fn angle(id: &str, value: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "angle", "a": "na000001", "b": "x_axis", "value": {value}, "driving": true}}"#
    )
}

fn document(parameters: &[&str], constraints: &str) -> Document {
    read(text(parameters, &sketch(constraints)).as_bytes()).unwrap()
}

/// The reader's or the gate's refusals of the document, all listed.
fn refused(parameters: &[&str], constraints: &str) -> Vec<Error> {
    match read(text(parameters, &sketch(constraints)).as_bytes()) {
        Err(error) => vec![error],
        Ok(document) => {
            let invalid = validate(&document).unwrap_err();
            assert_eq!(invalid.total(), invalid.errors().len() as u64);
            invalid.errors().to_vec()
        }
    }
}

fn the_refusal(parameters: &[&str], constraints: &str) -> Error {
    let errors = refused(parameters, constraints);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    errors[0].clone()
}

/// Where `needle`, found once in the document of `parameters` and `constraints`, starts,
/// as the reader says it.
fn at(parameters: &[&str], constraints: &str, needle: &str) -> String {
    let text = text(parameters, &sketch(constraints));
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

/// The constraint `id`'s form in the gate's document.
fn form_of(checked: &Checked, id: &str) -> Form {
    let Operation::Sketch(sketch) = &checked.document().features[0].operation else {
        panic!("not a sketch");
    };
    sketch
        .constraints
        .iter()
        .find(|c| c.id.as_str() == id)
        .unwrap()
        .form
        .clone()
}

#[test]
fn a_driving_dimensions_expression_is_worked_out_into_its_value_and_written_back_in_place() {
    // w / 2 = 20 mm; 2.5 mm × 2 = 5 mm; 360 deg / 8 = 45°.
    let constraints = [
        length("kb000001", "\"=w / 2\"", true),
        radius("kb000002", "\"=2.5 mm * 2\""),
        angle("kb000003", "\"=360 deg / 8\""),
    ]
    .join(", ");
    let document = document(&[W], &constraints);
    let checked = Checked::new(document.clone()).unwrap_or_else(|e| panic!("{:#?}", e.errors()));
    assert!(matches!(
        form_of(&checked, "kb000001"),
        Form::Length { value, .. } if value == Length::parse("20").unwrap()
    ));
    assert!(matches!(
        form_of(&checked, "kb000002"),
        Form::Radius { value, .. } if value == Length::parse("5").unwrap()
    ));
    assert!(matches!(
        form_of(&checked, "kb000003"),
        Form::Angle { value, .. } if value == Angle::parse("45").unwrap()
    ));
    // Written back in place, by the checked document and by the one read alike.
    let written = write(checked.document()).unwrap();
    assert_eq!(written, write(&document).unwrap());
    for line in [
        r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": "=w / 2", "driving": true}"#,
        r#"{"id": "kb000002", "type": "radius", "curve": "ca000001", "value": "=2.5 mm * 2", "driving": true}"#,
        r#"{"id": "kb000003", "type": "angle", "a": "na000001", "b": "x_axis", "value": "=360 deg / 8", "driving": true}"#,
    ] {
        assert!(written.contains(line), "{line}\n{written}");
    }
    // And it reads back to the same document.
    let again = read(written.as_bytes()).unwrap();
    assert!(again.canonically_eq(&document));
}

/// Each of the eight dimension forms, `kb000001` on the sketch's members, its `value` the
/// expression given, in canonical order, and the value that works out to with `w` 40, by
/// hand: the line's length 40; (0, 0) to (0, 20), 20 apart, and their x's and y's; (0, 20)
/// 20 left of the line; the circle's radius 5 and diameter 10; and 360° / 8 = 45°.
fn every_form() -> [(String, &'static str, Option<Length>, Option<Angle>); 8] {
    let mm = |v: &str| Some(Length::parse(v).unwrap());
    let dimension = |fields: &str, value: &str, rest: &str| {
        format!(r#"{{"id": "kb000001", {fields}, "value": "{value}", {rest}"driving": true}}"#)
    };
    [
        (
            dimension(r#""type": "length", "line": "na000001""#, "=w", ""),
            "=w",
            mm("40"),
            None,
        ),
        (
            dimension(
                r#""type": "distance", "a": "pa000001", "b": "pa000003""#,
                "=w / 2",
                "",
            ),
            "=w / 2",
            mm("20"),
            None,
        ),
        (
            dimension(
                r#""type": "distance_x", "a": "pa000001", "b": "pa000002""#,
                "=w",
                "",
            ),
            "=w",
            mm("40"),
            None,
        ),
        (
            dimension(
                r#""type": "distance_y", "a": "pa000001", "b": "pa000003""#,
                "=w / 2",
                "",
            ),
            "=w / 2",
            mm("20"),
            None,
        ),
        (
            dimension(
                r#""type": "point_line_distance", "point": "pa000003", "line": "na000001""#,
                "=w / 2",
                r#""side": "left", "#,
            ),
            "=w / 2",
            mm("20"),
            None,
        ),
        (
            dimension(r#""type": "radius", "curve": "ca000001""#, "=w / 8", ""),
            "=w / 8",
            mm("5"),
            None,
        ),
        (
            dimension(r#""type": "diameter", "curve": "ca000001""#, "=w / 4", ""),
            "=w / 4",
            mm("10"),
            None,
        ),
        (
            dimension(
                r#""type": "angle", "a": "na000001", "b": "x_axis""#,
                "=360 deg / 8",
                "",
            ),
            "=360 deg / 8",
            None,
            Some(Angle::parse("45").unwrap()),
        ),
    ]
}

/// The value `form` holds, a length or an angle.
fn value_of(form: &Form) -> (Option<Length>, Option<Angle>) {
    match form {
        Form::Angle { value, .. } => (None, Some(*value)),
        Form::Length { value, .. }
        | Form::Distance { value, .. }
        | Form::DistanceX { value, .. }
        | Form::DistanceY { value, .. }
        | Form::PointLineDistance { value, .. }
        | Form::Radius { value, .. }
        | Form::Diameter { value, .. } => (Some(*value), None),
        other => panic!("not a dimension: {other:?}"),
    }
}

#[test]
fn every_dimension_form_takes_an_expression_worked_out_and_written_back_in_place() {
    for (written_as, expression, length, angle) in every_form() {
        let document = document(&[W], &written_as);
        let checked = Checked::new(document.clone())
            .unwrap_or_else(|e| panic!("{written_as}: {:#?}", e.errors()));
        assert_eq!(
            value_of(&form_of(&checked, "kb000001")),
            (length, angle),
            "{written_as}"
        );
        let written = write(checked.document()).unwrap();
        assert!(written.contains(&written_as), "{written_as}\n{written}");
        assert!(
            written.contains(&format!(r#""value": "{expression}""#)),
            "{written}"
        );
        assert!(
            read(written.as_bytes()).unwrap().canonically_eq(&document),
            "{written_as}"
        );
    }
}

#[test]
fn every_dimension_form_added_with_an_expression_keeps_it_and_the_read_works_it_out() {
    for (added, expression, length, angle) in every_form() {
        let f = opened("");
        let empty = || json("[]");
        answer(f.sessions.sketch_add(
            &f.id,
            f.revision(),
            FeatureId::new("s0000001").unwrap(),
            NewMembers {
                points: empty(),
                lines: empty(),
                circles: empty(),
                arcs: empty(),
                constraints: json(&format!("[{added}]")),
            },
        ))
        .result
        .unwrap_or_else(|e| panic!("{added}: {e:?}"));
        let file = f.file();
        assert!(file.contains(&added), "{added}\n{file}");
        let value = match (length, angle) {
            (Some(length), None) => length.to_string(),
            (None, Some(angle)) => angle.to_string(),
            _ => unreachable!(),
        };
        // The read writes `side` between a point-line distance's value and `driving`.
        let read = f.read();
        let side = if added.contains("\"side\"") {
            r#""side": "left", "#
        } else {
            ""
        };
        assert!(
            read.contains(&format!(
                r#""value": {value}, {side}"driving": true, "expression": "{expression}""#
            )),
            "{added}\n{read}"
        );
    }
}

#[test]
fn constraints_written_in_id_order_put_each_expression_back_at_its_own_dimension() {
    // Read in the order kb000009, kb000001; written kb000001 first.
    let constraints = [length("kb000009", "\"=w\"", true), radius("kb000001", "5")].join(", ");
    let written = write(&document(&[W], &constraints)).unwrap();
    assert!(
        written.contains(r#""id": "kb000001", "type": "radius", "curve": "ca000001", "value": 5,"#),
        "{written}"
    );
    assert!(
        written
            .contains(r#""id": "kb000009", "type": "length", "line": "na000001", "value": "=w","#),
        "{written}"
    );
    // Three, held kb000003, kb000001, kb000002: not a swap, so the place a constraint is
    // written at and the one it's held at are told apart (held 0 is written 2, written 0 was
    // held 1).
    let constraints = [
        length("kb000003", "\"=w\"", true),
        radius("kb000001", "5"),
        angle("kb000002", "45"),
    ]
    .join(", ");
    let written = write(&document(&[W], &constraints)).unwrap();
    for line in [
        r#""id": "kb000001", "type": "radius", "curve": "ca000001", "value": 5,"#,
        r#""id": "kb000002", "type": "angle", "a": "na000001", "b": "x_axis", "value": 45,"#,
        r#""id": "kb000003", "type": "length", "line": "na000001", "value": "=w","#,
    ] {
        assert!(written.contains(line), "{line}\n{written}");
    }
    let order: Vec<usize> = ["kb000001", "kb000002", "kb000003"]
        .iter()
        .map(|id| written.find(&format!(r#""id": "{id}""#)).unwrap())
        .collect();
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{written}");
}

#[test]
fn the_outline_shows_a_dimensions_expression_and_its_value() {
    let constraints = [
        length("kb000001", "\"=w / 2\"", true),
        radius("kb000002", "5"),
    ]
    .join(", ");
    let outlined = outline(&document(&[W], &constraints));
    assert!(
        outlined.contains(r#"  constraint {"id": "kb000001", "type": "length", "line": "na000001", "value": "=w / 2" (20), "driving": true}"#),
        "{outlined}"
    );
    assert!(
        outlined.contains(r#"  constraint {"id": "kb000002", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}"#),
        "{outlined}"
    );
    // Read out of ID order, kb000009 first: each expression shown at its own dimension, not
    // at the one in its place once sorted.
    let constraints = [length("kb000009", "\"=w\"", true), radius("kb000001", "5")].join(", ");
    let outlined = outline(&document(&[W], &constraints));
    assert!(
        outlined.contains(r#"  constraint {"id": "kb000009", "type": "length", "line": "na000001", "value": "=w" (40), "driving": true}"#),
        "{outlined}"
    );
    assert!(
        outlined.contains(r#"  constraint {"id": "kb000001", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}"#),
        "{outlined}"
    );
    // Three, held kb000003, kb000001, kb000002, not a swap: each expression still at its own.
    let constraints = [
        length("kb000003", "\"=w\"", true),
        radius("kb000001", "5"),
        angle("kb000002", "45"),
    ]
    .join(", ");
    let outlined = outline(&document(&[W], &constraints));
    for line in [
        r#"  constraint {"id": "kb000001", "type": "radius", "curve": "ca000001", "value": 5, "driving": true}"#,
        r#"  constraint {"id": "kb000002", "type": "angle", "a": "na000001", "b": "x_axis", "value": 45, "driving": true}"#,
        r#"  constraint {"id": "kb000003", "type": "length", "line": "na000001", "value": "=w" (40), "driving": true}"#,
    ] {
        assert!(outlined.contains(line), "{line}\n{outlined}");
    }
    // A name no parameter has: no value.
    let outlined = outline(&document(&[], &length("kb000001", "\"=w / 2\"", true)));
    assert!(outlined.contains(r#""value": "=w / 2" (?)"#), "{outlined}");
}

#[test]
fn a_reference_dimensions_expression_and_a_stored_coordinates_are_refused_as_the_solves() {
    let constraint = length("kb000001", "\"=w\"", false);
    let error = the_refusal(&[W], &constraint);
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000001.value",
            format!(
                "constraints.kb000001.value takes no expression: a reference dimension's value is the solve's{}",
                at(&[W], &constraint, "\"=w\"")
            )
            .as_str(),
            None,
            Some("write constraints.kb000001.value as a number"),
        )
    );
    let text = text(&[W], &sketch("")).replace(r#""x": 40"#, r#""x": "=w""#);
    let error = read(text.as_bytes()).unwrap_err();
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "points.pa000002.x",
            format!(
                "points.pa000002.x takes no expression: a stored coordinate is the solve's, written back at save, at line 1, column {}",
                text.find(r#""=w""#).unwrap() + 1
            )
            .as_str(),
            None,
            Some("write points.pa000002.x as a number"),
        )
    );
}

#[test]
fn a_dimensions_string_is_refused_in_its_kinds_words_a_references_as_the_wrong_kind() {
    let constraint = length("kb000001", "\"6 mm\"", true);
    let error = the_refusal(&[], &constraint);
    assert_eq!(
        (error.message(), error.suggestion()),
        (
            format!(
                "constraints.kb000001.value is a string, not a length in millimetres or an expression{}",
                at(&[], &constraint, "\"6 mm\"")
            )
            .as_str(),
            Some(
                "write a number, such as 10.5, or an expression starting with =, such as \"=width / 2\""
            )
        )
    );
    let constraint = angle("kb000001", "\"90 deg\"");
    let error = the_refusal(&[], &constraint);
    assert_eq!(
        (error.message(), error.suggestion()),
        (
            format!(
                "constraints.kb000001.value is a string, not an angle in degrees or an expression{}",
                at(&[], &constraint, "\"90 deg\"")
            )
            .as_str(),
            Some(
                "write a number, such as 45, or an expression starting with =, such as \"=360 deg / n\""
            )
        )
    );
    // A reference dimension's string: the wrong kind, with no words of expressions.
    let error = the_refusal(&[], &length("kb000001", "\"6 mm\"", false));
    assert_eq!(error.parameter(), Some("constraints.kb000001.value"));
    assert!(
        !error.suggestion().unwrap_or("").contains("reserved"),
        "{error:?}"
    );
    assert!(!error.message().contains("expression"), "{error:?}");
}

#[test]
fn a_dimensions_expression_is_held_to_its_kind_and_its_range_with_its_cause() {
    // A unitless result at an angle: section 4.3's row, in the angle's words.
    let error = the_refusal(&[], &angle("kb000001", "\"=90\""));
    assert_eq!(
        said(&error),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000001.value",
            "\"=90\" has no unit, and constraints.kb000001.value is an angle",
            None,
            Some(
                "give it a unit, as in \"=(90) deg\"; a fixed value can be the number alone, which is degrees"
            ),
        )
    );
    // w − 40 = 0 mm: the length's own range, its cause the expression's.
    let error = the_refusal(&[W], &length("kb000001", "\"=w - 40 mm\"", true));
    assert_eq!(error.parameter(), Some("constraints.kb000001.value"));
    assert_eq!(
        error.message(),
        "a length's value is 0 mm, but it must be above 0 and at most 1000000 mm"
    );
    assert_eq!(
        error.cause(),
        Some("\"=w - 40 mm\" is 0 mm, from w = 40 mm")
    );
    // A name no parameter has: reference_broken at the dimension's value.
    let error = the_refusal(&[W], &length("kb000001", "\"=ww\"", true));
    assert_eq!(
        (error.code(), error.parameter()),
        (
            ErrorCode::ReferenceBroken,
            Some("constraints.kb000001.value")
        )
    );
}

// Over the commands: the `sketch` read, a switch to a reference, and the edits that keep or
// drop a dimension's expression.

struct Opened {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
    path: PathBuf,
}

/// A session of the sketch with `constraints`, `w` 40, the model rebuilt.
fn opened(constraints: &str) -> Opened {
    opened_text(&text(&[W], &sketch(constraints)))
}

/// A session of the document `text`, the model rebuilt.
fn opened_text(text: &str) -> Opened {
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
    answer(sessions.check(&id, CheckModel::Current { fresh: false }));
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

    fn read(&self) -> String {
        let read = answer(self.sessions.sketch(
            &self.id,
            ModelChoice::Current,
            FeatureId::new("s0000001").unwrap(),
        ))
        .result
        .unwrap();
        wire(&read.to_wire(), Layout::Canonical).unwrap()
    }
}

fn json(text: &str) -> Node {
    document::json::read(text.as_bytes()).unwrap()
}

#[test]
fn the_sketch_read_gives_each_dimension_its_rounded_value_and_its_expression_or_null() {
    // Section 6.4: `value` the number the solve used, `expression` its text or null; a
    // relation that's no dimension has neither.
    let constraints = [
        length("kb000001", "\"=w / 3\"", true),
        radius("kb000002", "5"),
        r#"{"id": "kb000003", "type": "horizontal", "line": "na000001"}"#.to_owned(),
    ]
    .join(", ");
    let read = opened(&constraints).read();
    // 40 / 3 = 13.333… mm, rounded once to the nanometre: 13.333333.
    assert!(
        read.contains(r#"{"id": "kb000001", "type": "length", "line": "na000001", "value": 13.333333, "driving": true, "expression": "=w / 3", "state": "satisfied"}"#),
        "{read}"
    );
    assert!(
        read.contains(r#"{"id": "kb000002", "type": "radius", "curve": "ca000001", "value": 5, "driving": true, "expression": null, "state": "satisfied"}"#),
        "{read}"
    );
    let horizontal = &read[read.find(r#""id": "kb000003""#).unwrap()..];
    let horizontal = &horizontal[..horizontal.find('}').unwrap()];
    assert!(!horizontal.contains("expression"), "{horizontal}");
}

#[test]
fn a_driven_dimension_is_refused_a_switch_to_a_reference_until_its_value_is_a_number() {
    let f = opened(&length("kb000001", "\"=w\"", true));
    let before = f.file();
    let refused = answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        FeatureId::new("s0000001").unwrap(),
        "constraints.kb000001.driving".to_owned(),
        json("false"),
    ));
    let problems = refused.result.unwrap_err();
    assert_eq!(problems.total(), 1);
    assert_eq!(
        said(&problems.errors()[0]),
        (
            ErrorCode::InvalidInput,
            "s0000001",
            "constraints.kb000001.driving",
            "constraints.kb000001 is driven by \"=w\": write its value as a number before making it a reference",
            None,
            None,
        )
    );
    assert_eq!(f.file(), before);
    // Its value a number, the switch is taken.
    answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        FeatureId::new("s0000001").unwrap(),
        "constraints.kb000001.value".to_owned(),
        json("40"),
    ))
    .result
    .unwrap();
    answer(f.sessions.set_field(
        &f.id,
        f.revision(),
        FeatureId::new("s0000001").unwrap(),
        "constraints.kb000001.driving".to_owned(),
        json("false"),
    ))
    .result
    .unwrap();
    assert!(
        f.file().contains(r#""id": "kb000001", "type": "length", "line": "na000001", "value": 40, "driving": false}"#),
        "{}",
        f.file()
    );
}

#[test]
fn a_dimension_added_with_an_expression_keeps_it_and_a_removed_one_takes_its_away() {
    let f = opened(&length("kb000001", "\"=w\"", true));
    let empty = || json("[]");
    answer(f.sessions.sketch_add(
        &f.id,
        f.revision(),
        FeatureId::new("s0000001").unwrap(),
        NewMembers {
            points: empty(),
            lines: empty(),
            circles: empty(),
            arcs: empty(),
            constraints: json(&format!("[{}]", radius("kb000002", "\"=w / 8\""))),
        },
    ))
    .result
    .unwrap();
    let file = f.file();
    assert!(file.contains(r#""id": "kb000001", "type": "length", "line": "na000001", "value": "=w", "driving": true}"#), "{file}");
    assert!(file.contains(r#""id": "kb000002", "type": "radius", "curve": "ca000001", "value": "=w / 8", "driving": true}"#), "{file}");
    // The read works it out: 40 / 8 = 5.
    assert!(
        f.read()
            .contains(r#""value": 5, "driving": true, "expression": "=w / 8""#)
    );
    // Removing the line removes its length, and the expression with it; the radius's stays.
    answer(f.sessions.sketch_remove(
        &f.id,
        f.revision(),
        FeatureId::new("s0000001").unwrap(),
        vec![Reference::new("na000001").unwrap()],
    ))
    .result
    .unwrap();
    let file = f.file();
    assert!(!file.contains("kb000001"), "{file}");
    assert!(!file.contains("\"=w\""), "{file}");
    assert!(file.contains(r#""value": "=w / 8""#), "{file}");
    let read = f.read();
    assert!(!read.contains("kb000001"), "{read}");
}

#[test]
fn a_dimension_added_with_an_expression_is_judged_by_its_expressions_value_alone() {
    // The add's own check of the batch knows no expressions: the gate judges the value the
    // expression gives, with its cause, and a name no parameter has as reference_broken,
    // each refusing the add whole.
    let f = opened(&length("kb000001", "\"=w\"", true));
    let before = f.file();
    let add = |value: &str| {
        let empty = || json("[]");
        answer(f.sessions.sketch_add(
            &f.id,
            f.revision(),
            FeatureId::new("s0000001").unwrap(),
            NewMembers {
                points: empty(),
                lines: empty(),
                circles: empty(),
                arcs: empty(),
                constraints: json(&format!("[{}]", radius("kb000002", value))),
            },
        ))
        .result
        .unwrap_err()
    };
    // w − 40 mm = 0 mm: the radius's own range, as the gate words it, its cause the
    // expression's.
    let refused = add("\"=w - 40 mm\"");
    assert_eq!(refused.total(), 1, "{refused:?}");
    let error = &refused.errors()[0];
    assert_eq!(
        (
            error.code(),
            error.parameter(),
            error.message(),
            error.cause()
        ),
        (
            ErrorCode::InvalidInput,
            Some("constraints.kb000002.value"),
            "a radius's value is 0 mm, but it must be above 0 and at most 1000000 mm",
            Some("\"=w - 40 mm\" is 0 mm, from w = 40 mm"),
        )
    );
    // A name no parameter has.
    let refused = add("\"=ww / 8\"");
    assert_eq!(refused.total(), 1, "{refused:?}");
    let error = &refused.errors()[0];
    assert_eq!(
        (error.code(), error.parameter()),
        (
            ErrorCode::ReferenceBroken,
            Some("constraints.kb000002.value")
        ),
        "{error:?}"
    );
    assert_eq!(f.file(), before);
}

#[test]
fn a_trims_angle_copied_to_its_second_piece_keeps_its_expression() {
    // FreeCAD 1.1.3's trim (`3a6c095194`, "Fix loss of expression on trim"): every
    // constraint derived for a piece takes its original's expression, and an angle goes to
    // every piece (`deriveConstraintsForPieces`, `transferToAll`). The line na000001, (0, 0)
    // to (40, 0), crossed by the vertical cutters na000002 at x 10 and na000003 at x 30, at
    // the angle "=t" (t 90°) to na000002, trimmed at (20, 0): two pieces, the first keeping
    // na000001 (`7d8a8b7cc8`), (0, 0) to (10, 0), the second new, (30, 0) to (40, 0); the
    // angle kept on the first, and copied to the second under a new ID, both "=t".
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
    let sketch = format!(
        r#"{{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{points}], "lines": [{lines}], "circles": [], "arcs": [], "constraints": [{{"id": "kb000001", "type": "angle", "a": "na000001", "b": "na000002", "value": "=t", "driving": true}}]}}"#
    );
    let f = opened_text(&text(
        &[r#"{"name": "t", "kind": "angle", "value": 90}"#],
        &sketch,
    ));
    let cut = answer(f.sessions.sketch_trim(
        &f.id,
        f.revision(),
        FeatureId::new("s0000001").unwrap(),
        document::ElementId::new("na000001").unwrap(),
        [20.0, 0.0],
        None,
    ))
    .result
    .unwrap();
    assert_eq!(cut.pieces.len(), 2, "{cut:?}");
    assert_eq!(cut.pieces[0].as_str(), "na000001");
    let second = cut.pieces[1].as_str();
    let file = f.file();
    assert_eq!(file.matches(r#""type": "angle""#).count(), 2, "{file}");
    assert!(
        file.contains(r#"{"id": "kb000001", "type": "angle", "a": "na000001", "b": "na000002", "value": "=t", "driving": true}"#),
        "{file}"
    );
    let copy = format!(
        r#", "type": "angle", "a": "{second}", "b": "na000002", "value": "=t", "driving": true}}"#
    );
    assert!(file.contains(&copy), "{file}");
    // The read gives both at 90, from "=t".
    let read = f.read();
    assert_eq!(
        read.matches(r#""value": 90, "driving": true, "expression": "=t""#)
            .count(),
        2,
        "{read}"
    );
}

#[test]
fn a_drags_end_writes_stored_coordinates_and_keeps_each_dimensions_expression() {
    // Section 7: the drag holds `=w` at its rounded 40, and its end writes the moved
    // circle's centre, never the length's value.
    let constraints = [
        length("kb000001", "\"=w\"", true),
        radius("kb000002", "\"=w / 8\""),
    ]
    .join(", ");
    let f = opened(&constraints);
    answer(f.sessions.drag_begin(
        &f.id,
        FeatureId::new("s0000001").unwrap(),
        DragGrab::Point(document::ElementId::new("pa000003").unwrap()),
    ))
    .result
    .unwrap();
    answer(f.sessions.drag_move(&f.id, [5.0, 25.0]))
        .result
        .unwrap();
    let ended = answer(f.sessions.drag_end(&f.id, Some([5.0, 25.0])))
        .result
        .unwrap();
    assert!(ended.changed);
    let file = f.file();
    // The fake's drag puts the point at the cursor, nudged by a thousandth of where it
    // began (`FakeSketches::dragged`): (5 + 0 / 1000, 25 + 20 / 1000).
    assert!(
        file.contains(r#"{"id": "pa000003", "x": 5, "y": 25.02, "construction": false}"#),
        "{file}"
    );
    assert!(file.contains(r#""id": "kb000001", "type": "length", "line": "na000001", "value": "=w", "driving": true}"#), "{file}");
    assert!(file.contains(r#""id": "kb000002", "type": "radius", "curve": "ca000001", "value": "=w / 8", "driving": true}"#), "{file}");
}
