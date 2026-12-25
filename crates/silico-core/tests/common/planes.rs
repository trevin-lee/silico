//! For the tests of construction planes and of sketches on faces: documents of them from
//! text, and what the fake kernel was asked for them.
#![allow(dead_code)]

use silico_core::fake::FakeKernel;
use silico_core::kernel::Op;
use silico_core::recompute::Recompute;
use silico_protocol::Placement;

use super::sweeps::{TEN, box_at, pad, rectangle, rectangles};

/// The top of [`pad_of_rectangle`]'s pad, as M3.6's S4 names it (the note's example).
pub const TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";
/// The pad's top edge over the outline's front line, `na000001`, from (0, 0) to (20, 0).
pub const FRONT: &str = "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)";

/// The 20 × 10 rectangle `s0000001` on xy and its pad `p0000001`, 10 high.
pub fn pad_of_rectangle() -> [String; 2] {
    [
        rectangles("s0000001", "xy", &[[0.0, 0.0, 20.0, 10.0]]),
        pad("p0000001", None, "s0000001", TEN),
    ]
}

/// The 10 mm box `b0000001` at the origin.
pub fn cube() -> String {
    box_at("b0000001", [0.0, 0.0, 0.0], 10.0, 10.0, 10.0)
}

/// A box `id` `length` long, 1 × 1, at the origin.
pub fn boxed(id: &str, length: f64) -> String {
    box_at(id, [0.0, 0.0, 0.0], length, 1.0, 1.0)
}

/// A plane `id` of `method`'s object, on one line.
pub fn plane(id: &str, method: &str) -> String {
    plane_as(id, method, false)
}

/// [`plane`], flipped if `reversed`.
fn plane_as(id: &str, method: &str, reversed: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": {reversed}}}"#
    )
}

/// A plane `id` offset `distance` (as the file writes it) from `from`, on one line.
pub fn offset(id: &str, from: &str, distance: &str) -> String {
    offset_as(id, from, distance, false)
}

/// [`offset`], flipped if `reversed`.
pub fn offset_as(id: &str, from: &str, distance: &str, reversed: bool) -> String {
    plane_as(
        id,
        &format!(r#"{{"type": "offset", "from": "{from}", "distance": {distance}}}"#),
        reversed,
    )
}

/// A plane `id` at `angle` (as the file writes it) to `from`, about `hinge`, on one line.
pub fn angled(id: &str, from: &str, hinge: &str, angle: &str) -> String {
    plane(
        id,
        &format!(r#"{{"type": "angle", "from": "{from}", "hinge": "{hinge}", "angle": {angle}}}"#),
    )
}

/// A sketch's plane on the plane feature `feature`, its object as the file writes it.
pub fn on_plane(feature: &str, x: &str, reversed: bool) -> String {
    format!(r#"{{"feature": "{feature}", "x": "{x}", "reversed": {reversed}}}"#)
}

/// A sketch's plane on the face `face`, its object as the file writes it.
pub fn on_face(face: &str, x: &str, reversed: bool) -> String {
    format!(r#"{{"face": "{face}", "x": "{x}", "reversed": {reversed}}}"#)
}

/// A 4 × 2 rectangle from (1, 1), sketch `id`, on `plane` (its text: [`on_plane`]'s or
/// [`on_face`]'s object, or an origin plane's word quoted).
pub fn sketch_on(id: &str, plane: &str) -> String {
    rectangle(id, "xy", [1.0, 1.0], 4.0, 2.0)
        .replace(r#""plane": "xy""#, &format!(r#""plane": {plane}"#))
}

/// A mirror `id` of the solid `base` about `plane`.
pub fn mirror(id: &str, base: &str, plane: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "mirror", "v": 1, "name": "Mirror", "base": "{base}", "copies": {{"type": "solid"}}, "plane": "{plane}"}}"#
    )
}

/// The `n`th ID with `prefix`: `prefix` then `n` in seven of the ID alphabet's digits.
pub fn nth_id(prefix: char, n: usize) -> String {
    const ALPHABET: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut digits = [b'0'; 7];
    let mut k = n;
    for digit in digits.iter_mut().rev() {
        *digit = ALPHABET[k % 32];
        k /= 32;
    }
    format!("{prefix}{}", std::str::from_utf8(&digits).unwrap())
}

/// Features' texts, as `sweeps::document` takes them.
pub fn strs(features: &[String]) -> Vec<&str> {
    features.iter().map(String::as_str).collect()
}

/// The calls the fake was asked to copy, each one's placements.
pub fn copies_asked(engine: &Recompute<FakeKernel>) -> Vec<Vec<Placement>> {
    engine
        .kernel()
        .asked()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Copies { placements, .. } => Some(placements),
            _ => None,
        })
        .collect()
}
