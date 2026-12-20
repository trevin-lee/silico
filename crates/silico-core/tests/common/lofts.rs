//! For the loft's tests (docs/ports/loft.md), on the fake kernel and the real one: the
//! construction planes sections are sketched on, and sections from text.
#![allow(dead_code)]

use super::sweeps::rectangle;

/// A construction plane `id` `distance` from xy.
pub fn offset(id: &str, distance: f64) -> String {
    offset_from(id, "xy", distance)
}

/// A construction plane `id` `distance` from origin plane `from`.
pub fn offset_from(id: &str, from: &str, distance: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": false}}"#
    )
}

/// A square of side `side` centred on its sketch's origin.
pub fn square(id: &str, side: f64) -> String {
    rectangle(id, "xy", [-side / 2.0, -side / 2.0], side, side)
}

/// A stadium on xy: its lines na000001 at x = 10 (pa000001 (10, −3) to pa000002 (10, 3))
/// and na000002 at x = −10 (pa000003 to pa000004), and its arcs of radius 10, aa000001 over
/// the top about (0, 3) and aa000002 under the bottom about (0, −3).
pub fn stadium(id: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Stadium", "plane": "xy", "points": [{{"id": "pa000001", "x": 10, "y": -3, "construction": false}}, {{"id": "pa000002", "x": 10, "y": 3, "construction": false}}, {{"id": "pa000003", "x": -10, "y": 3, "construction": false}}, {{"id": "pa000004", "x": -10, "y": -3, "construction": false}}, {{"id": "pc000001", "x": 0, "y": 3, "construction": false}}, {{"id": "pc000002", "x": 0, "y": -3, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false}}], "circles": [], "arcs": [{{"id": "aa000001", "center": "pc000001", "start": "pa000002", "end": "pa000003", "construction": false}}, {{"id": "aa000002", "center": "pc000002", "start": "pa000004", "end": "pa000001", "construction": false}}], "constraints": []}}"#
    )
}
