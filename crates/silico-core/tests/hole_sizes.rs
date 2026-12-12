//! `hole_sizes` (docs/ports/hole.md, section 7.8, decision 4): the standard tables a hole is
//! filled from, each row against hole.md's own tables (sections 3.1 and 3.2), written from
//! FreeCAD 1.1.3's and cross-checked against a published reproduction of each standard, and
//! the head cuts' (section 3.3) against FreeCAD's files and the reproductions, each
//! transcribed here on its own; and the command's answer, its example as the code writes it,
//! and its shape as its schema has it.

use std::path::PathBuf;

use silico_core::command::wire::hole_sizes::HoleSizes;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::hole_sizes::{
    CLEARANCE, COUNTERBORE, COUNTERBORE_SOURCE, COUNTERSINK, COUNTERSINK_ANGLE, COUNTERSINK_SOURCE,
    Fills, TAP_DRILL,
};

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

/// FreeCAD 1.1.3's `src/Mod/PartDesign/Resources/Hole/iso4762.json`, every row: thread,
/// diameter, depth.
const FREECAD_ISO_4762: [(&str, f64, f64); 24] = [
    ("M1.6", 3.5, 1.7),
    ("M2", 4.3, 2.1),
    ("M2.5", 5.0, 3.0),
    ("M3", 6.0, 3.4),
    ("M3.5", 6.5, 3.9),
    ("M4", 8.0, 4.4),
    ("M5", 10.0, 5.4),
    ("M6", 11.0, 6.4),
    ("M8", 15.0, 8.6),
    ("M10", 18.0, 10.6),
    ("M12", 20.0, 12.6),
    ("M14", 24.0, 14.6),
    ("M16", 26.0, 16.6),
    ("M18", 30.0, 18.6),
    ("M20", 33.0, 20.6),
    ("M22", 36.0, 22.8),
    ("M24", 40.0, 24.8),
    ("M30", 50.0, 31.0),
    ("M33", 54.0, 34.0),
    ("M36", 58.0, 37.0),
    ("M42", 69.0, 43.0),
    ("M48", 78.0, 49.0),
    ("M56", 90.0, 57.0),
    ("M64", 103.0, 65.0),
];

/// DIN 974-1:2008-02's table 1, series 1 (screws to ISO 4762 and others, with no washer),
/// every row, as DIN Media's table book of screws reproduces it: the thread's nominal
/// diameter, the counterbore's diameter.
const DIN_974_1_SERIES_1: [(f64, f64); 33] = [
    (1.0, 2.2),
    (1.2, 2.5),
    (1.4, 3.0),
    (1.6, 3.5),
    (1.8, 3.8),
    (2.0, 4.4),
    (2.5, 5.5),
    (3.0, 6.5),
    (3.5, 6.5),
    (4.0, 8.0),
    (5.0, 10.0),
    (6.0, 11.0),
    (8.0, 15.0),
    (10.0, 18.0),
    (12.0, 20.0),
    (14.0, 24.0),
    (16.0, 26.0),
    (18.0, 30.0),
    (20.0, 33.0),
    (22.0, 36.0),
    (24.0, 40.0),
    (27.0, 46.0),
    (30.0, 50.0),
    (33.0, 54.0),
    (36.0, 58.0),
    (42.0, 69.0),
    (48.0, 78.0),
    (56.0, 93.0),
    (64.0, 107.0),
    (72.0, 118.0),
    (80.0, 132.0),
    (90.0, 145.0),
    (100.0, 160.0),
];

/// The counterbores for ISO 4762 (DIN 912) as Schraube & Mutter's DIN 974 table publishes
/// them, every size it gives: size, diameter, depth.
const SCHRAUBE_UND_MUTTER_ISO_4762: [(&str, f64, f64); 20] = [
    ("M2", 4.3, 2.1),
    ("M2.5", 5.0, 3.0),
    ("M3", 6.0, 3.4),
    ("M3.5", 6.5, 3.9),
    ("M4", 8.0, 4.4),
    ("M5", 10.0, 5.4),
    ("M6", 11.0, 6.4),
    ("M8", 15.0, 8.6),
    ("M10", 18.0, 10.6),
    ("M12", 20.0, 12.6),
    ("M14", 24.0, 14.6),
    ("M16", 26.0, 16.6),
    ("M18", 30.0, 18.6),
    ("M20", 33.0, 20.6),
    ("M22", 36.0, 22.8),
    ("M24", 40.0, 24.8),
    ("M27", 46.0, 31.0),
    ("M30", 50.0, 34.0),
    ("M33", 54.0, 36.0),
    ("M36", 58.0, 37.0),
];

/// The counterbores for ISO 4762 as neue-physik.de's DIN 974-1 table publishes them, every
/// size it gives: size, diameter, depth.
const NEUE_PHYSIK_ISO_4762: [(&str, f64, f64); 12] = [
    ("M3", 6.5, 3.4),
    ("M4", 8.0, 4.4),
    ("M5", 10.0, 5.4),
    ("M6", 11.0, 6.4),
    ("M8", 15.0, 8.6),
    ("M10", 18.0, 10.6),
    ("M12", 20.0, 12.6),
    ("M16", 26.0, 16.6),
    ("M20", 33.0, 20.6),
    ("M24", 40.0, 24.8),
    ("M30", 50.0, 34.0),
    ("M36", 58.0, 37.0),
];

/// FreeCAD 1.1.3's `src/Mod/PartDesign/Resources/Hole/iso10642.json`, every row: thread,
/// diameter (its `angle` 90).
const FREECAD_ISO_10642: [(&str, f64); 12] = [
    ("M2", 4.7),
    ("M2.5", 5.9),
    ("M3", 6.7),
    ("M4", 9.0),
    ("M5", 11.2),
    ("M6", 13.4),
    ("M8", 17.9),
    ("M10", 22.4),
    ("M12", 26.9),
    ("M14", 30.8),
    ("M16", 33.6),
    ("M20", 40.3),
];

/// ISO 10642's theoretical greatest head diameter, dk, in hundredths of a millimetre, every
/// size, as Westfield Fasteners' table of ISO 10642 gives it.
const ISO_10642_DK_THEORETICAL_MAX: [(&str, i64); 12] = [
    ("M2", 470),
    ("M2.5", 588),
    ("M3", 672),
    ("M4", 896),
    ("M5", 1120),
    ("M6", 1344),
    ("M8", 1792),
    ("M10", 2240),
    ("M12", 2688),
    ("M14", 3080),
    ("M16", 3360),
    ("M20", 4032),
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
        COUNTERBORE.iter().map(|row| row.thread.nm()).collect(),
        COUNTERSINK.iter().map(|row| row.thread.nm()).collect(),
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
    // The head cuts, after: each fills a `head`, names its screw, and a countersink its
    // angle, before its rows.
    let tables: Vec<&String> = value.as_object().unwrap().keys().collect();
    assert_eq!(
        tables,
        ["clearance", "tap_drill", "counterbore", "countersink"]
    );
    let counterbore = &value["counterbore"];
    let keys: Vec<&String> = counterbore.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "fills",
            "standard",
            "title",
            "taken_from",
            "checked_against",
            "screw",
            "rows"
        ]
    );
    assert_eq!(counterbore["fills"], "head");
    assert_eq!(counterbore["standard"], "DIN 974-1:2008-02");
    assert_eq!(
        counterbore["screw"],
        "ISO 4762, hexagon socket head cap screws"
    );
    let rows = counterbore["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 15);
    assert_eq!(
        rows[0],
        serde_json::json!({"size": "M3", "thread": 3, "diameter": 6.5, "depth": 3.4})
    );
    let m6 = rows.iter().find(|row| row["size"] == "M6").unwrap();
    assert_eq!(
        *m6,
        serde_json::json!({"size": "M6", "thread": 6, "diameter": 11, "depth": 6.4})
    );
    let countersink = &value["countersink"];
    let keys: Vec<&String> = countersink.as_object().unwrap().keys().collect();
    assert_eq!(
        keys,
        [
            "fills",
            "standard",
            "title",
            "taken_from",
            "checked_against",
            "screw",
            "angle",
            "rows"
        ]
    );
    assert_eq!(countersink["fills"], "head");
    assert_eq!(countersink["standard"], "ISO 10642");
    assert_eq!(countersink["angle"], 90);
    let rows = countersink["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 12);
    assert_eq!(
        rows[5],
        serde_json::json!({"size": "M6", "thread": 6, "diameter": 13.4})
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

/// DIN 974-1's series 1 diameter for the thread `size`, as its publisher prints it.
fn din_974_1(size: &str) -> Option<f64> {
    DIN_974_1_SERIES_1
        .iter()
        .find(|&&(thread, _)| thread == nominal(size))
        .map(|&(_, d1)| d1)
}

#[test]
fn the_counterbore_table_is_din_974_1s_diameters_and_freecads_published_depths() {
    // Fable's rule (2026-12-12): the diameter is DIN 974-1's series 1, and FreeCAD's depth
    // ships where a published table prints it beside that diameter; the rest is left out.
    let published = |size: &str, diameter: f64, depth: f64| {
        SCHRAUBE_UND_MUTTER_ISO_4762
            .iter()
            .chain(&NEUE_PHYSIK_ISO_4762)
            .any(|&row| row == (size, diameter, depth))
    };
    let agreed: Vec<(&str, f64, f64)> = FREECAD_ISO_4762
        .iter()
        .filter_map(|&(size, _, depth)| {
            let diameter = din_974_1(size)?;
            published(size, diameter, depth).then_some((size, diameter, depth))
        })
        .collect();
    let shipped: Vec<(&str, f64, f64)> = COUNTERBORE
        .iter()
        .map(|row| {
            assert_eq!(row.thread.mm(), nominal(row.size), "{}", row.size);
            assert_eq!(Some(row.diameter.mm()), din_974_1(row.size), "{}", row.size);
            (row.size, row.diameter.mm(), row.depth.mm())
        })
        .collect();
    assert_eq!(shipped, agreed);
    assert_eq!(shipped.len(), 15);
    // What's left out, as hole.md section 3.3 lists it: M1.6, M42, and M48, no depth
    // published; M2, M2.5, M56, and M64, none beside DIN 974-1's diameter; M30 and M33,
    // the published depth not FreeCAD's.
    let left_out: Vec<&str> = FREECAD_ISO_4762
        .iter()
        .map(|&(size, _, _)| size)
        .filter(|size| !COUNTERBORE.iter().any(|row| row.size == *size))
        .collect();
    assert_eq!(
        left_out,
        [
            "M1.6", "M2", "M2.5", "M30", "M33", "M42", "M48", "M56", "M64"
        ]
    );
    // M3 is DIN 974-1's 6.5 across, not FreeCAD's 6, and FreeCAD's 3.4 deep.
    let m3 = COUNTERBORE.iter().find(|row| row.size == "M3").unwrap();
    assert_eq!((m3.diameter.nm(), m3.depth.nm()), (6_500_000, 3_400_000));
    // hole.md's hand value (section 7.10): an M6 socket head's counterbore is 11 by 6.4.
    let m6 = COUNTERBORE.iter().find(|row| row.size == "M6").unwrap();
    assert_eq!((m6.diameter.mm(), m6.depth.mm()), (11.0, 6.4));
}

#[test]
fn each_counterbores_depth_is_the_heads_height_and_din_974_1s_allowance() {
    // ISO 4762's head is as high as the thread's diameter at most; DIN 974-1 adds 0.4 mm
    // through 6 mm and 0.6 mm over 6 to 20 mm, so the head sits below the face. Past 20,
    // where no reproduction gives the allowance, the head is still below.
    for row in &COUNTERBORE {
        let (thread, depth) = (row.thread.nm(), row.depth.nm());
        if thread <= 6_000_000 {
            assert_eq!(depth - thread, 400_000, "{}", row.size);
        } else if thread <= 20_000_000 {
            assert_eq!(depth - thread, 600_000, "{}", row.size);
        } else {
            assert!(
                depth > thread && depth - thread <= 1_000_000,
                "{}",
                row.size
            );
        }
        // A counterbore is wider than the medium clearance hole it sits over.
        if let Some(hole) = CLEARANCE.iter().find(|hole| hole.size == row.size) {
            assert!(row.diameter > hole.medium, "{}", row.size);
        }
    }
}

#[test]
fn the_countersink_table_is_freecads_each_iso_10642s_head_to_a_tenth() {
    assert_eq!(COUNTERSINK.len(), FREECAD_ISO_10642.len());
    assert_eq!(COUNTERSINK.len(), ISO_10642_DK_THEORETICAL_MAX.len());
    for ((row, &(size, diameter)), &(dk_size, dk)) in COUNTERSINK
        .iter()
        .zip(&FREECAD_ISO_10642)
        .zip(&ISO_10642_DK_THEORETICAL_MAX)
    {
        assert_eq!((row.size, dk_size), (size, size));
        assert_eq!(row.thread.mm(), nominal(size), "{size}");
        assert_eq!(row.diameter.mm(), diameter, "{size}");
        // dk rounded to the nearest tenth (none falls on a half): 5.88 is 5.9, 26.88 26.9.
        let tenths = (dk + 5) / 10;
        assert_eq!(row.diameter.nm(), tenths * 100_000, "{size}");
    }
    // FreeCAD's M5 was 12.2 until 22a107b775; ISO 10642's head is 11.20.
    let m5 = COUNTERSINK.iter().find(|row| row.size == "M5").unwrap();
    assert_eq!(m5.diameter.mm(), 11.2);
    // hole.md's hand value (section 7.10): an M6 countersink is 13.4 across, at 90°.
    let m6 = COUNTERSINK.iter().find(|row| row.size == "M6").unwrap();
    assert_eq!(m6.diameter.mm(), 13.4);
    assert_eq!(COUNTERSINK_ANGLE.degrees(), 90.0);
}

#[test]
fn the_head_cut_tables_fill_a_head_and_cite_their_sources() {
    for source in [&COUNTERBORE_SOURCE, &COUNTERSINK_SOURCE] {
        assert_eq!(source.fills, Fills::Head);
        assert_eq!(source.fills.word(), "head");
        assert!(source.taken_from.starts_with("FreeCAD 1.1.3, "));
        assert!(source.checked_against.starts_with("https://"));
        assert!(source.checked_against.ends_with("read 2026-12-12"));
    }
    assert_eq!(COUNTERBORE_SOURCE.standard, "DIN 974-1:2008-02");
    assert!(
        COUNTERBORE_SOURCE
            .taken_from
            .ends_with("/iso4762.json; M3's diameter is DIN 974-1's 6.5, where FreeCAD's is 6")
    );
    for cited in [
        "https://api.pageplace.de/",
        "https://schraube-mutter.de/",
        "https://neue-physik.de/",
    ] {
        assert!(
            COUNTERBORE_SOURCE.checked_against.contains(cited),
            "{cited}"
        );
    }
    assert_eq!(COUNTERSINK_SOURCE.standard, "ISO 10642");
    assert!(COUNTERSINK_SOURCE.taken_from.ends_with("/iso10642.json"));
    assert_eq!(Fills::ALL.map(Fills::word), ["diameter", "head"]);
}

/// `hole_sizes`'s result schema, from its committed snapshot.
fn result_schema() -> jsonschema::Validator {
    let snapshot: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(contract("commands/hole_sizes.json")).unwrap(),
    )
    .unwrap();
    jsonschema::validator_for(&snapshot["result"]).unwrap()
}

#[test]
fn the_answer_holds_to_its_schema_and_a_head_table_out_of_shape_doesnt() {
    let schema = result_schema();
    let written = write(&HoleSizes.to_wire(), Layout::Canonical).unwrap();
    let answer: serde_json::Value = serde_json::from_str(&written).unwrap();
    let errors: Vec<String> = schema.iter_errors(&answer).map(|e| e.to_string()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let broken = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut value = answer.clone();
        change(&mut value);
        value
    };
    for (what, value) in [
        (
            "a counterbore row with no depth",
            broken(&|v| {
                v["counterbore"]["rows"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("depth");
            }),
        ),
        (
            "a countersink row with a depth",
            broken(&|v| v["countersink"]["rows"][0]["depth"] = serde_json::json!(3)),
        ),
        (
            "a countersink with no angle",
            broken(&|v| {
                v["countersink"].as_object_mut().unwrap().remove("angle");
            }),
        ),
        (
            "a head table filling a word it doesn't have",
            broken(&|v| v["counterbore"]["fills"] = serde_json::json!("depth")),
        ),
        (
            "a counterbore with no screw",
            broken(&|v| {
                v["counterbore"].as_object_mut().unwrap().remove("screw");
            }),
        ),
        (
            "an answer with no countersink table",
            broken(&|v| {
                v.as_object_mut().unwrap().remove("countersink");
            }),
        ),
        (
            "a counterbore's diameter as text",
            broken(&|v| v["counterbore"]["rows"][0]["diameter"] = serde_json::json!("6.5")),
        ),
    ] {
        assert!(!schema.is_valid(&value), "{what} held");
    }
}
