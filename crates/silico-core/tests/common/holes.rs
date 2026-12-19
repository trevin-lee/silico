//! For the tests of the hole (M6.12, docs/ports/hole.md): documents of holes from text, on
//! the fake kernel and the real one.
#![allow(dead_code)]

use silico_core::Warning;
use silico_core::recompute::Model;

use super::sweeps::{pad, rectangle};

/// A number as a document writes it.
fn number(v: f64) -> String {
    format!("{v}")
}

/// A sketch `id` on `plane` of lone points, each its ID, place, and whether it's
/// construction: no curves, no constraints, so its stored coordinates are its solve.
pub fn points(id: &str, plane: &str, points: &[(&str, [f64; 2], bool)]) -> String {
    let points: Vec<String> = points
        .iter()
        .map(|(pid, [x, y], construction)| {
            format!(
                r#"{{"id": "{pid}", "x": {}, "y": {}, "construction": {construction}}}"#,
                number(*x),
                number(*y)
            )
        })
        .collect();
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Points", "plane": "{plane}", "points": [{}], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#,
        points.join(", ")
    )
}

/// A sketch `id` on `plane` of lone points `pa000001`, `pa000002`, ... at `at`, none
/// construction.
pub fn at(id: &str, plane: &str, at: &[[f64; 2]]) -> String {
    let ids: Vec<String> = (1..=at.len()).map(|i| format!("pa{i:06}")).collect();
    let listed: Vec<(&str, [f64; 2], bool)> = ids
        .iter()
        .zip(at)
        .map(|(id, p)| (id.as_str(), *p, false))
        .collect();
    points(id, plane, &listed)
}

/// Hole `id` on `base` at `sketch`'s points, `diameter` across, its head and extent their
/// JSON.
pub fn hole(
    id: &str,
    base: &str,
    sketch: &str,
    diameter: &str,
    head: &str,
    extent: &str,
) -> String {
    format!(
        r#"{{"id": "{id}", "type": "hole", "v": 1, "name": "Hole", "base": "{base}", "sketch": "{sketch}", "diameter": {diameter}, "head": {head}, "extent": {extent}}}"#
    )
}

/// No head cut.
pub const NONE: &str = r#"{"type": "none"}"#;

/// A counterbore `diameter` across and `depth` deep.
pub fn counterbore(diameter: &str, depth: &str) -> String {
    format!(r#"{{"type": "counterbore", "diameter": {diameter}, "depth": {depth}}}"#)
}

/// A countersink `diameter` across at `angle`.
pub fn countersink(diameter: &str, angle: &str) -> String {
    format!(r#"{{"type": "countersink", "diameter": {diameter}, "angle": {angle}}}"#)
}

/// `depth` deep, flat, against the sketch's normal or, `reversed`, along it.
pub fn flat(depth: &str, reversed: bool) -> String {
    format!(
        r#"{{"type": "blind", "depth": {depth}, "drill_point": {{"type": "flat"}}, "reversed": {reversed}}}"#
    )
}

/// `depth` deep to the drill point's `depth_to` (`shoulder` or `tip`), its angle `angle`.
pub fn pointed(depth: &str, angle: &str, depth_to: &str, reversed: bool) -> String {
    format!(
        r#"{{"type": "blind", "depth": {depth}, "drill_point": {{"type": "angle", "angle": {angle}, "depth_to": "{depth_to}"}}, "reversed": {reversed}}}"#
    )
}

/// Through all of the base.
pub fn through(reversed: bool) -> String {
    format!(r#"{{"type": "through_all", "reversed": {reversed}}}"#)
}

/// A 40 × 40 plate centred on the origin, 10 thick, its top the xy plane: `p0000001`.
pub fn plate() -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        // 10 mm down from xy.
        pad(
            "p0000001",
            None,
            "s0000001",
            r#"{"type": "one_side", "length": 10, "reversed": true}"#,
        ),
    ]
}

/// The warnings `model`'s features give, none spared.
pub fn warnings(model: &Model) -> Vec<Warning> {
    let spared = model
        .document()
        .features
        .iter()
        .map(|f| f.id.clone())
        .collect();
    silico_core::warnings::of(model, &spared).listed().to_vec()
}
