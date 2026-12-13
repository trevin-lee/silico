//! break-it on the `plane` tool: odd arguments (each field wrong, the arguments not an
//! object, a megabyte ID), a feature that isn't a plane, and a plane read, each answered
//! through MCP as the core's envelope: a structured refusal naming its field, never a
//! JSON-RPC error, a hang, or an echo of the megabyte; and a placed plane by hand. (A
//! field of the wrong type, `"plane": 7`, is refused with no suggestion, as every request's
//! shared reader refuses one: not the tool's own.)

use serde_json::json;

use crate::client::Client;

const PLANES: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [{"id": "w0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "offset", "from": "yz", "distance": 20}, "reversed": true}, {"id": "b0000001", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}]}"#;

#[test]
fn the_plane_tool_answers_a_plane_and_refuses_odd_arguments_naming_each_field() {
    let mut c = Client::initialized();
    c.file("part.silico", PLANES);
    c.open(1, "part.silico");
    // P10r: x = 20 flipped: n −X, d −20, origin (20, 0, 0), token −y, x −Y, y = (−X) × (−Y)
    // = +Z (section 7.3's table).
    let result = c.call(
        2,
        "plane",
        r#"{"session": "s1", "model": "current", "plane": "w0000001"}"#,
    );
    assert_eq!(result["isError"], false, "{result}");
    assert_eq!(
        result["structuredContent"]["result"],
        json!({
            "plane": "w0000001",
            "placed": {"normal": [-1, 0, 0], "offset": -20, "origin": [20, 0, 0], "default_x": "-y", "x": [0, -1, 0], "y": [0, 0, 1]},
            "plane_problem": null
        }),
        "{result}"
    );
    let huge = "w".repeat(1 << 20);
    let calls = [
        (
            r#"{"session": "s1", "model": "current", "plane": "b0000001"}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": 7}"#.to_owned(),
            "plane",
        ),
        (
            format!(r#"{{"session": "s1", "model": "current", "plane": "{huge}"}}"#),
            "plane",
        ),
        (
            r#"{"session": "s1", "model": "latest", "plane": "w0000001"}"#.to_owned(),
            "model",
        ),
        (
            r#"{"session": "s1", "model": "current"}"#.to_owned(),
            "plane",
        ),
        (
            r#"{"session": "s7", "model": "current", "plane": "w0000001"}"#.to_owned(),
            "session",
        ),
        (
            r#"{"session": "s1", "model": "current", "plane": "w0000001", "x": "+y"}"#.to_owned(),
            "x",
        ),
    ];
    for (n, (arguments, field)) in calls.iter().enumerate() {
        let result = c.call(10 + n as u64, "plane", arguments);
        assert_eq!(result["isError"], true, "{arguments:.200}: {result:.400}");
        let errors = result["structuredContent"]["errors"].as_array().unwrap();
        assert!(
            errors.iter().any(|e| e["parameter"] == *field),
            "{arguments:.200}: {result:.400}"
        );
        assert!(
            result.to_string().len() < 8192,
            "{arguments:.200}: {} bytes",
            result.to_string().len()
        );
    }
    // Arguments that aren't an object: an answer, never silence.
    for (n, arguments) in ["[]", "null", "\"w0000001\"", "7"].into_iter().enumerate() {
        c.send_call(40 + n as u64, "plane", arguments);
        let (line, _) = c.reply_line(&(40 + n as u64).to_string());
        let reply: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert!(
            reply.get("result").is_some() || reply.get("error").is_some(),
            "{arguments}: {line}"
        );
    }
}
