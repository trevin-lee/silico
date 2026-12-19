//! For the tests of the sweep along a path (M6.S4, docs/ports/sweep.md): its sketches'
//! members, the feature, and the note's annulus and tube path, as text.
#![allow(dead_code)]

use super::sweeps::sketch_of;

/// A sketch's point at (`x`, `y`), not construction.
pub fn point(id: &str, x: f64, y: f64) -> String {
    format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
}

/// A line from point `from` to point `to`, construction if `construction` says.
pub fn line_as(id: &str, from: &str, to: &str, construction: bool) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": {construction}}}"#)
}

/// A line from point `from` to point `to`, not construction.
pub fn line(id: &str, from: &str, to: &str) -> String {
    line_as(id, from, to, false)
}

/// A construction line from point `from` to point `to`.
pub fn construction_line(id: &str, from: &str, to: &str) -> String {
    line_as(id, from, to, true)
}

/// An arc about point `center`, counterclockwise from point `start` to point `end`, not
/// construction.
pub fn arc(id: &str, center: &str, start: &str, end: &str) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
    )
}

/// A circle about point `center` of `radius`, construction if `construction` says.
pub fn circle(id: &str, center: &str, radius: f64, construction: bool) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "radius": {radius}, "construction": {construction}}}"#
    )
}

/// Feature `id`, a `type_name` (`sweep` or `sweep_cut`) on `base` if any, named "Sweep",
/// sweeping sketch `sketch`'s profile along sketch `path` as `orientation` says.
pub fn path_sweep(
    id: &str,
    type_name: &str,
    base: Option<&str>,
    sketch: &str,
    path: &str,
    orientation: &str,
) -> String {
    let base = base.map_or(String::new(), |b| format!(r#""base": "{b}", "#));
    format!(
        r#"{{"id": "{id}", "type": "{type_name}", "v": 1, "name": "Sweep", {base}"sketch": "{sketch}", "path": "{path}", "orientation": "{orientation}"}}"#
    )
}

/// S11's annulus, sketch s0000001 on XY: circles ca000001 r 2 and ca000002 r 1 about
/// pc000001 at the origin, its area 3π.
pub fn annulus() -> String {
    sketch_of(
        "s0000001",
        "xy",
        &[point("pc000001", 0.0, 0.0)],
        &[],
        &[
            circle("ca000001", "pc000001", 2.0, false),
            circle("ca000002", "pc000001", 1.0, false),
        ],
        &[],
    )
}

/// The note's tube path (section 8, M6.S4), sketch s0000002 on XZ: up from the origin
/// `first` (na000001, pa000001 to pa000002), a quarter arc r `radius` about
/// (−`radius`, `first`) turning toward −x (aa000001, centre pa000003, to pa000004), and on
/// along −x `last` (na000002, to pa000005). `first` + `last` + π`radius`/2 long: 50 + 5π
/// at 20, 10, and 30.
pub fn tube_path(first: f64, radius: f64, last: f64) -> String {
    sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, first),
            point("pa000003", -radius, first),
            point("pa000004", -radius, first + radius),
            point("pa000005", -radius - last, first + radius),
        ],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
        ],
        &[],
        &[arc("aa000001", "pa000003", "pa000002", "pa000004")],
    )
}

/// The ID of the `n`th of a kind: `p0000012`, all digits, as Crockford's base32 allows.
pub fn nth(prefix: char, n: usize) -> String {
    format!("{prefix}{n:07}")
}
