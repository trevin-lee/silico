//! A sketch as a recorded session's agent writes it (the plate's, M6.5's, and the two
//! plates'): a rectangle, fully defined from the origin, and the pair of distances that
//! place a point. Their text is part of what the recordings hold, so it changes only with
//! them.
#![allow(dead_code)]

/// A rectangle sketch `id` on `plane` (JSON), its points and lines lettered `l`, from
/// `(x, y)` `w` by `h`: four horizontal and vertical constraints, its two lengths, and its
/// first corner placed from the origin (each distance written from the lesser coordinate to
/// the greater, so every value is a length above or at 0).
pub fn rectangle(
    id: &str,
    name: &str,
    plane: &str,
    l: char,
    (x, y): (i32, i32),
    (w, h): (i32, i32),
) -> String {
    let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    let points: Vec<String> = corners
        .iter()
        .zip(1..)
        .map(|((x, y), n)| {
            format!(r#"{{"id": "p{l}00000{n}", "x": {x}, "y": {y}, "construction": false}}"#)
        })
        .collect();
    let lines: Vec<String> = (1..=4)
        .map(|n| {
            format!(
                r#"{{"id": "n{l}00000{n}", "from": "p{l}00000{n}", "to": "p{l}00000{}", "construction": false}}"#,
                n % 4 + 1
            )
        })
        .collect();
    let mut constraints: Vec<String> = (1..=4)
        .map(|n| {
            let kind = if n % 2 == 1 { "horizontal" } else { "vertical" };
            format!(r#"{{"id": "k{l}00000{n}", "type": "{kind}", "line": "n{l}00000{n}"}}"#)
        })
        .collect();
    constraints.push(format!(
        r#"{{"id": "k{l}000005", "type": "length", "line": "n{l}000001", "value": {w}, "driving": true}}"#
    ));
    constraints.push(format!(
        r#"{{"id": "k{l}000006", "type": "length", "line": "n{l}000002", "value": {h}, "driving": true}}"#
    ));
    constraints.extend(placed(l, 7, (x, y)));
    format!(
        r#"{{"id": "{id}", "type": "sketch", "name": "{name}", "plane": {plane}, "points": [{}], "lines": [{}], "circles": [], "arcs": [], "constraints": [{}]}}"#,
        points.join(", "),
        lines.join(", "),
        constraints.join(", ")
    )
}

/// The constraints `k{l}00000{n}` and the next placing the point `p{l}000001` at `(x, y)`
/// from the origin: `distance_x` and `distance_y`, each from the lesser coordinate to the
/// greater.
pub fn placed(l: char, n: u32, (x, y): (i32, i32)) -> [String; 2] {
    let point = format!("p{l}000001");
    let along = |axis: &str, at: i32, k: u32| {
        let (a, b) = if at < 0 {
            (point.as_str(), "origin")
        } else {
            ("origin", point.as_str())
        };
        format!(
            r#"{{"id": "k{l}00000{k}", "type": "distance_{axis}", "a": "{a}", "b": "{b}", "value": {}, "driving": true}}"#,
            at.abs()
        )
    };
    [along("x", x, n), along("y", y, n + 1)]
}
