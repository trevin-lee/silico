//! `hole_sizes` (docs/ports/hole.md, section 7.8, decision 4): the standard tables a hole is
//! filled from, each row against hole.md's own tables (section 3), written from FreeCAD
//! 1.1.3's and cross-checked against a published reproduction of each standard; and the
//! command's answer, its example as the code writes it.

use std::path::PathBuf;

use silico_core::command::wire::hole_sizes::HoleSizes;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::hole_sizes::{CLEARANCE, TAP_DRILL};

use crate::calls::{answered, envelope, fixture};

/// ISO 273's rows, M1 to M64, as docs/ports/hole.md's section 3.1 has them (its rows
/// marked †, which the reproduction doesn't list, left out): size, fine, medium, coarse.
const ISO_273: [(&str, f64, f64, f64); 33] = [
    ("M1", 1.1, 1.2, 1.3),
    ("M1.2", 1.3, 1.4, 1.5),
    ("M1.4", 1.5, 1.6, 1.8),
    ("M1.6", 1.7, 1.8, 2.0),
    ("M2", 2.2, 2.4, 2.6),
    ("M2.5", 2.7, 2.9, 3.1),
    ("M3", 3.2, 3.4, 3.6),
    ("M3.5", 3.7, 3.9, 4.2),
    ("M4", 4.3, 4.5, 4.8),
    ("M5", 5.3, 5.5, 5.8),
    ("M6", 6.4, 6.6, 7.0),
    ("M7", 7.4, 7.6, 8.0),
    ("M8", 8.4, 9.0, 10.0),
    ("M10", 10.5, 11.0, 12.0),
    ("M12", 13.0, 13.5, 14.5),
    ("M14", 15.0, 15.5, 16.5),
    ("M16", 17.0, 17.5, 18.5),
    ("M18", 19.0, 20.0, 21.0),
    ("M20", 21.0, 22.0, 24.0),
    ("M22", 23.0, 24.0, 26.0),
    ("M24", 25.0, 26.0, 28.0),
    ("M27", 28.0, 30.0, 32.0),
    ("M30", 31.0, 33.0, 35.0),
    ("M33", 34.0, 36.0, 38.0),
    ("M36", 37.0, 39.0, 42.0),
    ("M39", 40.0, 42.0, 45.0),
    ("M42", 43.0, 45.0, 48.0),
    ("M45", 46.0, 48.0, 52.0),
    ("M48", 50.0, 52.0, 56.0),
    ("M52", 54.0, 56.0, 62.0),
    ("M56", 58.0, 62.0, 66.0),
    ("M60", 62.0, 66.0, 70.0),
    ("M64", 66.0, 70.0, 74.0),
];

/// ISO 2306's rows, M1 to M30, as hole.md's section 3.2 has them (its rows past M30,
/// marked †, left out): size, pitch, tap drill.
const ISO_2306: [(&str, f64, f64); 29] = [
    ("M1", 0.25, 0.75),
    ("M1.1", 0.25, 0.85),
    ("M1.2", 0.25, 0.95),
    ("M1.4", 0.3, 1.1),
    ("M1.6", 0.35, 1.25),
    ("M1.8", 0.35, 1.45),
    ("M2", 0.4, 1.6),
    ("M2.2", 0.45, 1.75),
    ("M2.5", 0.45, 2.05),
    ("M3", 0.5, 2.5),
    ("M3.5", 0.6, 2.9),
    ("M4", 0.7, 3.3),
    ("M4.5", 0.75, 3.7),
    ("M5", 0.8, 4.2),
    ("M6", 1.0, 5.0),
    ("M7", 1.0, 6.0),
    ("M8", 1.25, 6.8),
    ("M9", 1.25, 7.8),
    ("M10", 1.5, 8.5),
    ("M11", 1.5, 9.5),
    ("M12", 1.75, 10.2),
    ("M14", 2.0, 12.0),
    ("M16", 2.0, 14.0),
    ("M18", 2.5, 15.5),
    ("M20", 2.5, 17.5),
    ("M22", 2.5, 19.5),
    ("M24", 3.0, 21.0),
    ("M27", 3.0, 24.0),
    ("M30", 3.5, 26.5),
];

/// The protected contract file `name`.
fn contract(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/contract")
        .join(name)
}

/// The committed example `name` of `hole_sizes`, or, with `SILICO_CONTRACT_RECORD` set,
/// `text`, what the code gives, written to it first (the maintainer approved the file, by
/// addition).
fn example(name: &str, text: &str) -> String {
    let path = contract(&format!("commands/examples/hole_sizes/{name}.json"));
    if std::env::var_os("SILICO_CONTRACT_RECORD").is_some() {
        std::fs::write(&path, text).unwrap();
    }
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The nominal diameter a size names: `M6` is 6.
fn nominal(size: &str) -> f64 {
    size.strip_prefix('M').unwrap().parse().unwrap()
}

#[test]
fn the_clearance_table_is_iso_273s_row_for_row() {
    assert_eq!(CLEARANCE.len(), ISO_273.len());
    for (row, &(size, fine, medium, coarse)) in CLEARANCE.iter().zip(&ISO_273) {
        assert_eq!(row.size, size);
        assert_eq!(row.thread.mm(), nominal(size), "{size}");
        assert_eq!(
            (row.fine.mm(), row.medium.mm(), row.coarse.mm()),
            (fine, medium, coarse),
            "{size}"
        );
        // Each series looser than the last, every hole wider than its screw.
        assert!(row.thread < row.fine && row.fine < row.medium && row.medium < row.coarse);
    }
    // M6.13's done test: an M6 screw's normal (medium) clearance is 6.6.
    let m6 = CLEARANCE.iter().find(|row| row.size == "M6").unwrap();
    assert_eq!(m6.medium.mm(), 6.6);
    // Neither row the reproduction doesn't list.
    assert!(
        !CLEARANCE
            .iter()
            .any(|row| row.size == "M1.8" || row.size == "M4.5")
    );
}

#[test]
fn the_tap_drill_table_is_iso_2306s_row_for_row() {
    assert_eq!(TAP_DRILL.len(), ISO_2306.len());
    for (row, &(size, pitch, drill)) in TAP_DRILL.iter().zip(&ISO_2306) {
        assert_eq!(row.size, size);
        assert_eq!(row.thread.mm(), nominal(size), "{size}");
        assert_eq!(
            (row.pitch.mm(), row.tap_drill.mm()),
            (pitch, drill),
            "{size}"
        );
        // A tap drill leaves the thread's depth: narrower than the thread, wider than the
        // thread less two pitches.
        let (drill, thread, pitch) = (row.tap_drill.nm(), row.thread.nm(), row.pitch.nm());
        assert!(drill < thread && drill > thread - 2 * pitch);
    }
    // FreeCAD's rows past M30 aren't cross-checked, and aren't given.
    assert_eq!(TAP_DRILL.last().unwrap().size, "M30");
    let m6 = TAP_DRILL.iter().find(|row| row.size == "M6").unwrap();
    assert_eq!((m6.pitch.mm(), m6.tap_drill.mm()), (1.0, 5.0));
}

#[test]
fn every_tables_sizes_rise_once_each() {
    for sizes in [
        CLEARANCE
            .iter()
            .map(|row| row.thread.nm())
            .collect::<Vec<_>>(),
        TAP_DRILL.iter().map(|row| row.thread.nm()).collect(),
    ] {
        assert!(sizes.windows(2).all(|pair| pair[0] < pair[1]), "{sizes:?}");
    }
}

#[test]
fn the_answer_is_every_table_with_what_it_fills_and_its_source() {
    let written = write(&HoleSizes.to_wire(), Layout::Canonical).unwrap() + "\n";
    assert_eq!(example("result", &written), written);
    let value: serde_json::Value = serde_json::from_str(&written).unwrap();
    let clearance = &value["clearance"];
    assert_eq!(clearance["fills"], "diameter");
    assert_eq!(clearance["standard"], "ISO 273:1979");
    assert!(
        clearance["checked_against"]
            .as_str()
            .unwrap()
            .starts_with("https://engineeringhardware.com/")
    );
    let rows = clearance["rows"].as_array().unwrap();
    assert_eq!(rows.len(), ISO_273.len());
    let m6 = rows.iter().find(|row| row["size"] == "M6").unwrap();
    assert_eq!(
        *m6,
        serde_json::json!({"size": "M6", "thread": 6, "fine": 6.4, "medium": 6.6, "coarse": 7})
    );
    let taps = &value["tap_drill"];
    assert_eq!(taps["fills"], "diameter");
    assert_eq!(taps["standard"], "ISO 2306:1972");
    let rows = taps["rows"].as_array().unwrap();
    assert_eq!(rows.len(), ISO_2306.len());
    assert_eq!(
        rows[0],
        serde_json::json!({"size": "M1", "thread": 1, "pitch": 0.25, "tap_drill": 0.75})
    );
}

#[test]
fn hole_sizes_takes_no_session_and_answers_at_once_as_its_example_has_it() {
    let f = fixture();
    let request = example("request", "{}\n");
    assert_eq!(request, "{}\n");
    let calling = f.calling("hole_sizes", &request);
    assert!(calling.waits_on_nothing());
    let answer = answered(calling);
    assert!(answer.ok, "{}", answer.text);
    let got = envelope(&answer);
    assert_eq!(got["session"], serde_json::Value::Null);
    let written = write(&HoleSizes.to_wire(), Layout::Canonical).unwrap();
    let result: serde_json::Value = serde_json::from_str(&written).unwrap();
    assert_eq!(got["result"], result);
    // A field it doesn't take is refused, naming it, as every request's.
    let answer = answered(f.calling("hole_sizes", r#"{"size": "M6"}"#));
    assert!(!answer.ok);
    assert_eq!(envelope(&answer)["errors"][0]["parameter"], "size");
}
