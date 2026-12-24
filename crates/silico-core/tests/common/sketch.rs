//! For tests of sketches in the document: a document of one sketch from its lists, a base
//! sketch to constrain, and what the gate finds.
#![allow(dead_code)]

use silico_core::Error;
use silico_core::document::{ElementId, Form, Operation, Sketch, read, validate};

/// The sketch feature's ID.
pub const FEATURE: &str = "k7f2qx3m";

/// A document of one sketch with these fields (the JSON after `"name": "S"`).
pub fn document(fields: &str) -> String {
    format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"features\": [{{\"id\": \"{FEATURE}\", \"type\": \"sketch\", \"v\": 1, \"name\": \"S\", {fields}}}]}}"
    )
}

/// A sketch's fields: plane xy, these lists (each the JSON inside its brackets).
pub fn fields(points: &str, lines: &str, circles: &str, arcs: &str, constraints: &str) -> String {
    format!(
        "\"plane\": \"xy\", \"points\": [{points}], \"lines\": [{lines}], \"circles\": [{circles}], \"arcs\": [{arcs}], \"constraints\": [{constraints}]"
    )
}

/// A point's JSON, its coordinates as `{x}` writes a float: the shortest decimal that reads
/// back exactly, without an exponent (`10`, `0.5`, `0.0000001`). The builders here are every
/// sketch test's, in every crate (included by `#[path]`), so a sketch's JSON is written one way.
pub fn point(id: &str, x: f64, y: f64) -> String {
    format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
}

/// A point's JSON, its coordinates as `{x:?}` writes a float: always with a point or an
/// exponent (`10.0`, `1e-7`, `5e-324`). The stored-coordinate tests write the values at the
/// edges of what a file holds this way.
pub fn point_debug(id: &str, x: f64, y: f64) -> String {
    format!(r#"{{"id": "{id}", "x": {x:?}, "y": {y:?}, "construction": false}}"#)
}

/// A line's JSON, from one point to another.
pub fn line(id: &str, from: &str, to: &str) -> String {
    line_as(id, from, to, false)
}

/// A line's JSON, a construction line (which a sketch's profile leaves out) or not.
pub fn line_as(id: &str, from: &str, to: &str, construction: bool) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": {construction}}}"#)
}

/// A circle's JSON, its radius written as [`point`]'s coordinates are.
pub fn circle(id: &str, center: &str, radius: f64) -> String {
    circle_as(id, center, radius, false)
}

/// A circle's JSON, a construction circle or not.
pub fn circle_as(id: &str, center: &str, radius: f64, construction: bool) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "radius": {radius}, "construction": {construction}}}"#
    )
}

/// An arc's JSON, counter-clockwise from `start` to `end` about `center`.
pub fn arc(id: &str, center: &str, start: &str, end: &str) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
    )
}

/// An `on`'s JSON: `point` held on `curve`.
pub fn on(id: &str, point: &str, curve: &str) -> String {
    format!(r#"{{"id": "{id}", "type": "on", "point": "{point}", "curve": "{curve}"}}"#)
}

/// An edge `tangent`'s JSON.
pub fn tangent(id: &str, a: &str, b: &str, side: &str) -> String {
    format!(r#"{{"id": "{id}", "type": "tangent", "a": "{a}", "b": "{b}", "side": "{side}"}}"#)
}

/// A `tangent_on`'s JSON: `a`'s end `at`, tangent on `b` there.
pub fn tangent_on(id: &str, a: &str, at: &str, b: &str, direction: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "tangent_on", "a": "{a}", "at": "{at}", "b": "{b}", "direction": "{direction}"}}"#
    )
}

/// The result of `edit`, a split or a trim, given as many new IDs as it says it needs, up to
/// 16: w0000000, w0000001, and so on.
pub fn with_ids<T>(edit: impl Fn(&[ElementId]) -> Result<T, Error>) -> Result<T, Error> {
    let ids: Vec<ElementId> = (0..=16)
        .map(|i| ElementId::new(&format!("w{i:07}")).unwrap())
        .collect();
    for n in 0..ids.len() {
        match edit(&ids[..n]) {
            Err(e) if e.parameter() == Some("ids") && e.message().contains(" needs ") => {}
            other => return other,
        }
    }
    panic!("the edit takes more than 16 new IDs")
}

/// Fails unless each edge `tangent` of `before` that a split or a trim made a `tangent_on` in
/// `after` is one of the same two curves, at a point `before` holds on the one it's tangent
/// on, by a `tangent_on` or a `midpoint`; or, `at_new_ends`, at a point the edit made (a
/// trim's, where its cutter cuts, which the trim's own property holds to that cutter).
/// Elsewhere the two curves needn't touch, and the cut would drag them together.
#[track_caller]
pub fn tangent_there_only_where_held(before: &Sketch, after: &Sketch, at_new_ends: bool) {
    for was in &before.constraints {
        let now = after.constraints.iter().find(|c| c.id == was.id);
        let (Form::Tangent { a: x, b: y, .. }, Some(Form::TangentOn { at, b, .. })) =
            (&was.form, now.map(|c| &c.form))
        else {
            continue;
        };
        assert!(b == x || b == y, "{was:?} became {now:?}, another curve's");
        let made = at_new_ends && !before.points.iter().any(|p| Some(&p.id) == at.element());
        let held = before.constraints.iter().any(|c| match &c.form {
            Form::TangentOn {
                at: point,
                b: curve,
                ..
            }
            | Form::Midpoint { point, line: curve } => point == at && curve == b,
            _ => false,
        });
        assert!(
            made || held,
            "{was:?} became {now:?}, held there by nothing"
        );
    }
}

/// pa (0, 0), pb (10, 0), pc (0, 10); line na from pa to pb; circle ca about pa, radius 5;
/// arc aa about pa from pb to pc: the base sketch the gate's tests constrain.
pub const POINTS: &str = r#"{"id": "pa000000", "x": 0, "y": 0, "construction": false}, {"id": "pb000000", "x": 10, "y": 0, "construction": false}, {"id": "pc000000", "x": 0, "y": 10, "construction": false}"#;
pub const LINE: &str =
    r#"{"id": "na000000", "from": "pa000000", "to": "pb000000", "construction": false}"#;
pub const CIRCLE: &str =
    r#"{"id": "ca000000", "center": "pa000000", "radius": 5, "construction": false}"#;
pub const ARC: &str = r#"{"id": "aa000000", "center": "pa000000", "start": "pb000000", "end": "pc000000", "construction": false}"#;

/// The base sketch with these constraints.
pub fn constrained(constraints: &str) -> String {
    document(&fields(POINTS, LINE, CIRCLE, ARC, constraints))
}

/// The gate's problems with `text`, which reads; and, failing the test if not, each
/// refusal of a constraint naming its ID.
#[track_caller]
pub fn problems(text: &str) -> Vec<Error> {
    let document = read(text.as_bytes()).unwrap();
    let errors = match validate(&document) {
        Ok(()) => Vec::new(),
        Err(invalid) => invalid.errors().to_vec(),
    };
    // A constraint's refusal names it by its ID in its elements too, whether its field
    // names it by its ID (`constraints.k0000000.value`) or, its ID an earlier element's, by
    // its place in the list, which `fmt` reorders (the M3 audit). Every refusal of one, in
    // every test.
    for error in &errors {
        let member = error
            .parameter()
            .and_then(|p| p.strip_prefix("constraints."))
            .and_then(|rest| rest.split('.').next());
        let sketch = document.features.iter().find_map(|f| match &f.operation {
            Operation::Sketch(s) if Some(f.id.as_str()) == error.feature() => Some(s),
            _ => None,
        });
        if let (Some(member), Some(sketch)) = (member, sketch) {
            // An ID is 8 characters; a place, in any sketch here, fewer.
            let id = if member.len() == 8 {
                assert!(
                    sketch.constraints.iter().any(|c| c.id.as_str() == member),
                    "{member} is no constraint's ID: {error:?}"
                );
                member
            } else {
                sketch.constraints[member.parse::<usize>().unwrap()]
                    .id
                    .as_str()
            };
            assert!(
                error.elements().iter().any(|e| e == id),
                "{id} unnamed: {error:?}"
            );
        }
    }
    errors
}
