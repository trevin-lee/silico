//! For the tests of the helix (M6, docs/ports/helix.md): documents of helices from text, on
//! the fake kernel and the real one.
#![allow(dead_code)]

/// A helix feature as text: `x0000001`, `helix`, with no base, sweeping `s0000001`'s
/// profile about its `y_axis`, right-handed, unreversed, until a field is changed.
#[derive(Clone, Copy)]
pub struct Helix<'a> {
    pub id: &'a str,
    pub type_name: &'a str,
    pub base: Option<&'a str>,
    pub sketch: &'a str,
    pub axis: &'a str,
    /// The extent's form: `pitch_height`, `pitch_turns`, or `height_turns`, each writing
    /// two of `pitch`, `height`, and `turns`.
    pub form: &'a str,
    pub pitch: &'a str,
    pub height: &'a str,
    pub turns: &'a str,
    pub reversed: bool,
    pub hand: &'a str,
}

impl<'a> Helix<'a> {
    /// The spring's form at `pitch` and `height`.
    pub fn new(pitch: &'a str, height: &'a str) -> Self {
        Self {
            id: "x0000001",
            type_name: "helix",
            base: None,
            sketch: "s0000001",
            axis: "y_axis",
            form: "pitch_height",
            pitch,
            height,
            turns: "",
            reversed: false,
            hand: "right",
        }
    }

    /// The spring's form at `pitch` and `turns`.
    pub fn pitch_turns(pitch: &'a str, turns: &'a str) -> Self {
        Self {
            form: "pitch_turns",
            turns,
            ..Self::new(pitch, "")
        }
    }

    /// The spring's form at `height` and `turns`.
    pub fn height_turns(height: &'a str, turns: &'a str) -> Self {
        Self {
            form: "height_turns",
            turns,
            ..Self::new("", height)
        }
    }

    /// The same, a `helix_cut` of `base`.
    pub fn cut(self, base: &'a str) -> Self {
        Self {
            type_name: "helix_cut",
            base: Some(base),
            ..self
        }
    }

    /// The feature's text.
    pub fn text(&self) -> String {
        let Self {
            id,
            type_name,
            sketch,
            axis,
            form,
            pitch,
            height,
            turns,
            reversed,
            hand,
            ..
        } = self;
        let given = match *form {
            "pitch_turns" => format!(r#""pitch": {pitch}, "turns": {turns}"#),
            "height_turns" => format!(r#""height": {height}, "turns": {turns}"#),
            _ => format!(r#""pitch": {pitch}, "height": {height}"#),
        };
        let base = self
            .base
            .map_or(String::new(), |b| format!(r#""base": "{b}", "#));
        format!(
            r#"{{"id": "{id}", "type": "{type_name}", "v": 1, "name": "Helix", {base}"sketch": "{sketch}", "axis": "{axis}", "extent": {{"type": "{form}", {given}, "reversed": {reversed}}}, "hand": "{hand}"}}"#
        )
    }
}

/// A right-handed helix `x0000001` of sketch `s0000001` about its `y_axis`, with no base.
pub fn spring(pitch: &str, height: &str) -> String {
    Helix::new(pitch, height).text()
}

/// A chamfer `id` of `distance` on `base`'s `edges`, by name.
pub fn chamfer(id: &str, base: &str, edges: &[&str], distance: &str) -> String {
    let edges: Vec<String> = edges.iter().map(|e| format!("\"{e}\"")).collect();
    format!(
        r#"{{"id": "{id}", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "{base}", "edges": [{}], "size": {{"distance": {distance}}}}}"#,
        edges.join(", ")
    )
}

/// A fillet `id` of `radius` on `base`'s `edges`, by name.
pub fn fillet(id: &str, base: &str, edges: &[&str], radius: &str) -> String {
    let edges: Vec<String> = edges.iter().map(|e| format!("\"{e}\"")).collect();
    format!(
        r#"{{"id": "{id}", "type": "fillet", "v": 1, "name": "Round", "base": "{base}", "edges": [{}], "radius": {radius}}}"#,
        edges.join(", ")
    )
}

/// A cylinder `id` about the model's z axis, from z 0 up `height`.
pub fn rod(id: &str, radius: &str, height: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "cylinder", "v": 1, "name": "Rod", "position": [0, 0, 0], "radius": {radius}, "height": {height}}}"#
    )
}
