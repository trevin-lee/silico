//! `hole_sizes`'s head cuts, attacked (break-it): every row, at every fit and drill its size
//! has, filled into a hole as the dialog fills one and put through the gate; the answer's
//! numbers read back exactly; the answer the same bytes from many threads at once; and
//! requests that aren't an empty object refused, naming the field, with no session.

use std::sync::Arc;

use silico_core::command::wire::hole_sizes::HoleSizes;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::document::{Length, read, validate};
use silico_core::hole_sizes::{CLEARANCE, COUNTERBORE, COUNTERSINK, COUNTERSINK_ANGLE, TAP_DRILL};

use super::calls::{envelope, fixture};
use super::holes::{at, counterbore, countersink, flat, hole, through};
use super::sweeps::{document, pad, rectangle};

/// A 200 × 200 × 100 plate, wide and deep enough for M36's counterbore, with one hole at its
/// centre of `diameter`, `head`, and `extent`.
fn plate_with(diameter: Length, head: &str, extent: &str) -> String {
    let features = [
        rectangle("s0000001", "xy", [-100.0, -100.0], 200.0, 200.0),
        pad(
            "p0000001",
            None,
            "s0000001",
            r#"{"type": "one_side", "length": 100, "reversed": true}"#,
        ),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            &diameter.to_string(),
            head,
            extent,
        ),
    ];
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    document(&texts)
}

/// Every diameter the dialog fills a hole of `size` with: each clearance fit, and the tap
/// drill.
fn drills(size: &str) -> Vec<Length> {
    let mut drills = Vec::new();
    if let Some(row) = CLEARANCE.iter().find(|row| row.size == size) {
        drills.extend([row.fine, row.medium, row.coarse]);
    }
    if let Some(row) = TAP_DRILL.iter().find(|row| row.size == size) {
        drills.push(row.tap_drill);
    }
    drills
}

/// Panics, naming `what`, unless the gate takes `text`.
fn taken(text: &str, what: &str) {
    let document = read(text.as_bytes()).unwrap_or_else(|e| panic!("{what}: {e:?}"));
    if let Err(invalid) = validate(&document) {
        panic!("{what}: {:#?}", invalid.errors());
    }
}

#[test]
fn every_counterbore_at_every_fit_and_drill_of_its_size_makes_a_hole_the_gate_takes() {
    for row in &COUNTERBORE {
        let drills = drills(row.size);
        // Every counterbore's size has a clearance hole to sit over.
        assert!(drills.len() >= 3, "{}", row.size);
        let head = counterbore(&row.diameter.to_string(), &row.depth.to_string());
        for drill in drills {
            // A head wider than every hole its size is drilled with.
            assert!(row.diameter > drill, "{} over {drill}", row.size);
            let blind = Length::from_nm(row.depth.nm() + row.thread.nm());
            for extent in [flat(&blind.to_string(), false), through(false)] {
                taken(
                    &plate_with(drill, &head, &extent),
                    &format!("{} counterbore over {drill}, {extent}", row.size),
                );
            }
        }
    }
}

#[test]
fn every_countersink_at_every_fit_and_drill_of_its_size_makes_a_hole_the_gate_takes() {
    let angle = COUNTERSINK_ANGLE.to_string();
    assert_eq!(angle, "90");
    for row in &COUNTERSINK {
        let drills = drills(row.size);
        assert!(drills.len() >= 3, "{}", row.size);
        let head = countersink(&row.diameter.to_string(), &angle);
        for drill in drills {
            assert!(row.diameter > drill, "{} over {drill}", row.size);
            // A 90° cone is half as deep as it narrows; the hole goes a diameter deep.
            for extent in [flat(&row.diameter.to_string(), false), through(false)] {
                taken(
                    &plate_with(drill, &head, &extent),
                    &format!("{} countersink over {drill}, {extent}", row.size),
                );
            }
        }
    }
}

#[test]
fn every_number_in_the_answer_reads_back_as_its_tables_exactly() {
    let written = write(&HoleSizes.to_wire(), Layout::Canonical).unwrap();
    // Each number goes through serde_json's f64 and back to its shortest decimal, which is
    // what was written, then through Silico's length reader: the table's nanometres exactly.
    let value: serde_json::Value = serde_json::from_str(&written).unwrap();
    let length = |v: &serde_json::Value| Length::parse(&v.to_string()).unwrap();
    let rows = value["counterbore"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), COUNTERBORE.len());
    for (got, row) in rows.iter().zip(&COUNTERBORE) {
        assert_eq!(got["size"], row.size);
        assert_eq!(length(&got["thread"]), row.thread);
        assert_eq!(length(&got["diameter"]), row.diameter);
        assert_eq!(length(&got["depth"]), row.depth);
    }
    let rows = value["countersink"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), COUNTERSINK.len());
    for (got, row) in rows.iter().zip(&COUNTERSINK) {
        assert_eq!(got["size"], row.size);
        assert_eq!(length(&got["thread"]), row.thread);
        assert_eq!(length(&got["diameter"]), row.diameter);
    }
    // Every string is printable ASCII: a URL, a file, a title, a screw.
    for table in ["counterbore", "countersink"] {
        for (key, field) in value[table].as_object().unwrap() {
            if let Some(text) = field.as_str() {
                assert!(
                    text.chars().all(|c| c == ' ' || c.is_ascii_graphic()),
                    "{table}.{key}: {text}"
                );
            }
        }
    }
}

#[test]
fn the_answer_is_the_same_bytes_from_many_threads_at_once() {
    let f = Arc::new(fixture());
    let first = f.call("hole_sizes", "{}").text;
    let threads: Vec<_> = (0..16)
        .map(|_| {
            let f = Arc::clone(&f);
            std::thread::spawn(move || {
                (0..8)
                    .map(|_| f.call("hole_sizes", "{}").text)
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    for thread in threads {
        for text in thread.join().unwrap() {
            assert_eq!(text, first);
        }
    }
}

#[test]
fn a_request_naming_a_table_or_a_size_is_refused_naming_it_with_no_session() {
    let f = fixture();
    for (request, parameter) in [
        (r#"{"counterbore": {}}"#, "counterbore"),
        (r#"{"fills": "head"}"#, "fills"),
        (r#"{"size": "M3", "head": "counterbore"}"#, "size"),
        (r#"{"countersink": null}"#, "countersink"),
    ] {
        let answer = f.call("hole_sizes", request);
        assert!(!answer.ok, "{request}");
        let got = envelope(&answer);
        assert_eq!(got["session"], serde_json::Value::Null, "{request}");
        assert_eq!(got["errors"][0]["code"], "invalid_input", "{request}");
        assert_eq!(got["errors"][0]["parameter"], parameter, "{request}");
        assert_eq!(got["result"], serde_json::Value::Null, "{request}");
    }
    for request in ["[]", "null", "\"counterbore\"", "0"] {
        let answer = f.call("hole_sizes", request);
        assert!(!answer.ok, "{request}");
        let got = envelope(&answer);
        assert_eq!(got["errors"][0]["code"], "invalid_input", "{request}");
    }
    // And after each, the next request is answered as ever.
    assert!(f.call("hole_sizes", "{}").ok);
}
