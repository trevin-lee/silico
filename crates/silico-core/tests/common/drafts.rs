//! For the tests of the draft (M6.16, docs/ports/draft.md), on the fake kernel and the real
//! one: documents of it from text.
#![allow(dead_code)]

pub use super::shells::{TOP, block, side};

/// Pad `p0000001`'s bottom: its profile's own face, modified (docs/design/m3.6-sketch-features.md,
/// S4), at z = 0 for a pad up from xy.
pub const BOTTOM: &str = "p0000001.pad.Face(M s0000001.sketch.Face1)";

/// Pad `p0000001`'s four sides, as `block` makes them: y = 0, x = its side, y = its side, and
/// x = 0.
pub fn sides() -> [String; 4] {
    ["na000001", "na000002", "na000003", "na000004"].map(side)
}

/// Draft `id` of `base`, drafting `faces` (each a name) by `angle` (as the file writes it)
/// about `neutral` (an origin plane's word, a plane feature's ID, or a face's name),
/// `reversed` as given.
pub fn draft(
    id: &str,
    base: &str,
    faces: &[&str],
    angle: &str,
    neutral: &str,
    reversed: bool,
) -> String {
    let faces: Vec<String> = faces.iter().map(|f| format!("\"{f}\"")).collect();
    format!(
        r#"{{"id": "{id}", "type": "draft", "v": 1, "name": "Draft", "base": "{base}", "faces": [{}], "angle": {angle}, "neutral": "{neutral}", "reversed": {reversed}}}"#,
        faces.join(", ")
    )
}

/// A plane `id` offset `distance` (as the file writes it) from `from`, `reversed` as given,
/// on one line.
pub fn plane(id: &str, from: &str, distance: &str, reversed: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": {reversed}}}"#
    )
}
