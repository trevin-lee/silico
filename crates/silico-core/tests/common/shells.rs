//! For the tests of the shell (M6.10), on the fake kernel and the real one: documents of it
//! from text.
#![allow(dead_code)]

use super::pattern_docs::up;
use super::sweeps::{pad, rectangle};

/// The top face of pad `p0000001` of sketch `s0000001`: what the pad generated from its
/// profile's only region (docs/design/m3.6-sketch-features.md, S4).
pub const TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";

/// Pad `p0000001`'s side generated from line `line` of sketch `s0000001`.
pub fn side(line: &str) -> String {
    format!("p0000001.pad.Face(G s0000001.sketch.Edge.{line})")
}

/// Shell `id` of `base`, removing `faces` (each a name), `thickness` thick (as the file
/// writes it), on side `direction`, joined as `join` says.
pub fn shell(
    id: &str,
    base: &str,
    faces: &[&str],
    thickness: &str,
    direction: &str,
    join: &str,
) -> String {
    let faces: Vec<String> = faces.iter().map(|f| format!("\"{f}\"")).collect();
    format!(
        r#"{{"id": "{id}", "type": "shell", "v": 1, "name": "Shell", "base": "{base}", "faces": [{}], "thickness": {thickness}, "direction": "{direction}", "join": "{join}"}}"#,
        faces.join(", ")
    )
}

/// A `side` mm square from the origin on xy, `s0000001` (its sides na000001, the bottom at
/// y = 0, to na000004, the left at x = 0), padded `length` up as `p0000001`.
pub fn block(side: f64, length: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], side, side),
        pad("p0000001", None, "s0000001", &up(length)),
    ]
}
