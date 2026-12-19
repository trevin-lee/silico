//! M4.0: the document's header records the naming scheme its names were written under
//! (`naming`). The canonical writer always writes it, as the scheme Silico names by (11 since
//! the sweep); the reader takes 5, 6, 7, 8, 9, 10, and 11 (6 a strict superset of 5, N10, 7
//! of 6, N11, 8 of 7, N12, 9 of 8, N13, 10 of 9, N14, and 11 of 10, N15), reads a document
//! without it (saved before M4.0) as scheme 5, and refuses every other value, naming the
//! field. Inputs stay at 5, 6, 7, 8, 9, and 10 where they were; what Silico writes says 11. Expected texts, messages,
//! and places are written by hand (places counted with Python's `str.index` on the text, not
//! by this reader).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use silico_core::ErrorCode;
use silico_core::document::{Checked, NamingScheme, read, schema, write};
use silico_core::naming::{
    NAMING_SCHEME, NAMING_SCHEME_NUMBER, NAMING_SCHEMES_READ, UNRECORDED_NAMING_SCHEME,
};

/// The document saved under scheme 5 (protected, with the maintainer), by `silico fmt` on
/// the real kernel, fingerprints and all: names of each form scheme 5 writes, a hole's rim
/// the cut generated from the block's top and the pin's side, a kept primitive's edge, and
/// an edge a pad generated from a sketch's line. That every name finds its edge, and every
/// feature rebuilds to its fingerprint, is silico-cli's tests/golden.rs, on the real kernel:
/// the fake makes no section edges, so it can't build the rim.
fn fixture() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-5.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The document saved under scheme 6 (M6.4, protected, with the maintainer), by `silico
/// fmt` on the real kernel, fingerprints and all: a linear pattern with a skip, a grid, a
/// polar pattern, a mirror, a whole-solid mirror of a solid holding a pattern, and fillets on
/// a `C2` edge, a `C2,1` edge, a mirror's `C1` edge, and a whole-solid mirror's `S1` edge.
/// That every name finds its edge, and every feature rebuilds to its fingerprint, is
/// silico-cli's tests/golden.rs, on the real kernel.
fn fixture_6() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-6.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The document saved under scheme 7 (M6.10, protected, with the maintainer), by `silico
/// fmt` on the real kernel, fingerprints and all: a shell inward and a shell outward with
/// the arc join, a fillet on the inside's edge named from the two offset faces it joins, and
/// a mirror about the rim by the rim's name. That every name finds its element, and every
/// feature rebuilds to its fingerprint, is silico-cli's tests/golden.rs, on the real kernel.
fn fixture_7() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-7.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The document saved under scheme 8 (M6.12, protected, with the maintainer), by `silico
/// fmt` on the real kernel, fingerprints and all: two simple holes through, a counterbore
/// through, a countersink to a drill point's tip, a hole to a flat floor, a chamfer on that
/// hole's rim by its role, the simple holes patterned, and a chamfer on a copy's rim (`C1`). That every name finds its element, and every feature
/// rebuilds to its fingerprint, is silico-cli's tests/golden.rs, on the real kernel.
fn fixture_8() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-8.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The document saved under scheme 9 (Helix 3, protected, with the maintainer), by `silico
/// fmt` on the real kernel, fingerprints and all: a square coil of four whole turns, a
/// chamfer on its end face's edge and on its second turn's edge, a rod, a left-handed thread
/// of two and a half turns cut from it, and that thread patterned three times about the rod.
/// That every name finds its element, and every feature rebuilds to its fingerprint, is
/// silico-cli's tests/golden.rs, on the real kernel.
fn fixture_9() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-9.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The document saved under scheme 10 (M6.L3, protected, with the maintainer), by `silico
/// fmt` on the real kernel, fingerprints and all: a square lofted to a point; a closed ruled
/// ring of a circle and two squares drawn with the same point IDs, with a plane through three
/// of the circle's cut points, each named by its column's cause, the earlier square's corner;
/// and a ruled point, square, point, with a sketch on a lower wall by both the wall's ends;
/// then (LO-22) a cube with a sketch on a wall between two face sections and a chamfer of a
/// side edge by its two corners; a box of three squares, the top's side split, with a sketch
/// on each of the two alike walls below the split; a chamfer of the double pyramid's side
/// edge from its lower point, the apex first; and a cone, its degenerate edge at the apex.
/// That every name finds its element, in either ring order, and every feature rebuilds to
/// its fingerprint, is silico-cli's tests/golden.rs, on the real kernel.
fn fixture_10() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-10.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The document saved under scheme 11 (M6.S4, protected, with the maintainer), by `silico
/// fmt` on the real kernel, fingerprints and all: a square tube swept along a line, a quarter
/// arc, and a line, a fillet on its rail along the arc by the rail's two sources; a bore swept
/// `fixed` along a slanted line and cut from a block; and a ring, a circle swept round a
/// circle. That every name finds its element, and every feature rebuilds to its fingerprint,
/// is silico-cli's tests/golden.rs, on the real kernel.
fn fixture_11() -> String {
    let path = format!(
        "{}/tests/contract/naming-scheme-11.silico",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// One line: the header with `naming` written as `value`, and no features.
fn with_naming(value: &str) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {value}, "features": []}}"#
    )
}

fn refused(text: &str) -> silico_core::Error {
    let err = read(text.as_bytes()).unwrap_err();
    assert_eq!(err.code(), ErrorCode::InvalidInput, "{err}");
    err
}

#[test]
fn the_schemes_number_is_the_one_its_bytes_hold() {
    assert_eq!(NAMING_SCHEME, b"silico naming 11\n");
    assert_eq!(NAMING_SCHEME_NUMBER, 11);
    // 11 reads 5's, 6's, 7's, 8's, 9's, and 10's names as they are (N10 to N15).
    assert_eq!(NAMING_SCHEMES_READ, [5, 6, 7, 8, 9, 10, 11]);
    assert_eq!(
        NAMING_SCHEME,
        format!("silico naming {NAMING_SCHEME_NUMBER}\n").as_bytes()
    );
    assert_eq!(NamingScheme::NUMBER, NAMING_SCHEME_NUMBER);
}

#[test]
fn a_document_that_records_no_scheme_is_read_as_scheme_5_forever() {
    // Only documents saved before M4.0 lack the field, and their names are scheme 5's:
    // this stays 5 when the scheme moves on.
    assert_eq!(UNRECORDED_NAMING_SCHEME, 5);
}

#[test]
fn the_fixture_reads_and_writes_back_differing_in_its_naming_line_alone() {
    // Saved under 5 and read under 11, which reads 5's names as they are: written back, the
    // save says 11, and no other byte moves.
    let text = fixture();
    assert_eq!(text.matches("\n  \"naming\": 5,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(document.naming, NamingScheme);
    assert_eq!(document.features.len(), 8);
    let written = write(&document).unwrap();
    assert_eq!(
        written,
        text.replacen("\n  \"naming\": 5,\n", "\n  \"naming\": 11,\n", 1)
    );
    // And the save reads back as the same document, written alike.
    let again = read(written.as_bytes()).unwrap();
    assert_eq!(again, document);
    assert_eq!(write(&again).unwrap(), written);
}

#[test]
fn the_fixtures_names_pass_the_gate() {
    // The gate parses every name under the document's scheme (M2.8): each is one scheme 5
    // writes.
    let document = Checked::new(read(fixture().as_bytes()).unwrap()).unwrap();
    assert_eq!(document.document().features.len(), 8);
}

#[test]
fn a_document_without_naming_is_read_as_scheme_5_and_written_as_11() {
    // Saved before M4.0: keys in another order, spaced otherwise, no `naming`.
    let old = r#"{"units": {"resolution": "1nm", "length": "mm"}, "silico": 1, "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}]}"#;
    let document = read(old.as_bytes()).unwrap();
    assert_eq!(document.naming, NamingScheme);
    let want = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;
    assert_eq!(write(&document).unwrap(), want);
    // And what's written reads back as the same document, and writes the same bytes.
    let again = read(want.as_bytes()).unwrap();
    assert_eq!(again, document);
    assert_eq!(write(&again).unwrap(), want);
}

#[test]
fn naming_is_read_wherever_the_header_writes_it_and_written_after_units() {
    let want = "{\n  \"silico\": 1,\n  \"units\": {\"length\": \"mm\", \"resolution\": \"1nm\"},\n  \"naming\": 11,\n  \"features\": []\n}\n";
    for scheme in ["5", "6", "7", "8", "9", "10", "11"] {
        let first = format!(
            r#"{{"naming": {scheme}, "features": [], "silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}}}"#
        );
        assert_eq!(
            write(&read(first.as_bytes()).unwrap()).unwrap(),
            want,
            "{scheme}"
        );
    }
}

#[test]
fn a_scheme_this_silico_doesnt_read_is_refused_naming_it() {
    for value in ["4", "12", "0", "99999999999999999999"] {
        let err = refused(&with_naming(value));
        assert_eq!(err.parameter(), Some("naming"), "{value}: {err}");
        assert_eq!(err.feature(), None, "{value}: {err}");
        assert_eq!(
            err.message(),
            format!(
                "the document's names were written under naming scheme {value}, which this \
                 Silico doesn't read, at line 1, column 73"
            ),
            "{value}"
        );
        assert_eq!(
            err.suggestion(),
            Some(
                "this Silico reads naming schemes 5, 6, 7, 8, 9, 10, and 11: open it in the Silico that wrote it"
            ),
            "{value}"
        );
    }
}

#[test]
fn a_scheme_of_enormous_digits_is_refused_its_digits_cut_short() {
    let digits = "9".repeat(100_000);
    let err = refused(&with_naming(&digits));
    assert_eq!(err.parameter(), Some("naming"), "{err}");
    // The first 40 digits, then an ellipsis.
    assert_eq!(
        err.message(),
        format!(
            "the document's names were written under naming scheme {}…, which this Silico \
             doesn't read, at line 1, column 73",
            "9".repeat(40)
        )
    );
}

#[test]
fn a_scheme_that_isnt_a_whole_number_is_refused_as_silico_would_be() {
    // Numbers that aren't plain non-negative digits, though some equal 5.
    for value in ["5.5", "-5", "5e0", "5.0", "-0", "5E0", "50e-1"] {
        let err = refused(&with_naming(value));
        assert_eq!(err.parameter(), Some("naming"), "{value}: {err}");
        assert_eq!(err.feature(), None, "{value}: {err}");
        assert_eq!(
            err.message(),
            format!("naming is {value}, not a whole number, at line 1, column 73"),
            "{value}"
        );
        assert_eq!(
            err.suggestion(),
            Some("write naming as a whole number, such as 11"),
            "{value}"
        );
    }
    // Values that aren't numbers.
    for (value, kind) in [
        ("\"5\"", "a string"),
        ("true", "true or false"),
        ("null", "null"),
        ("{}", "an object"),
        ("[]", "an array"),
        ("[5]", "an array"),
        ("{\"scheme\": 5}", "an object"),
    ] {
        let err = refused(&with_naming(value));
        assert_eq!(err.parameter(), Some("naming"), "{value}: {err}");
        assert_eq!(err.feature(), None, "{value}: {err}");
        assert_eq!(
            err.message(),
            format!("naming is {kind}, not a whole number, at line 1, column 73"),
            "{value}"
        );
        assert_eq!(
            err.suggestion(),
            Some("write naming as a whole number"),
            "{value}"
        );
    }
}

#[test]
fn the_schemes_this_silico_reads_are_read() {
    for scheme in ["5", "6", "7", "8", "9", "10"] {
        let document = read(with_naming(scheme).as_bytes()).unwrap();
        assert_eq!(document.naming, NamingScheme, "{scheme}");
        assert!(document.features.is_empty(), "{scheme}");
    }
}

#[test]
fn a_missing_format_version_or_units_is_still_refused_naming_it() {
    for (text, field) in [
        (
            r#"{"units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": []}"#,
            "silico",
        ),
        (r#"{"silico": 1, "naming": 5, "features": []}"#, "units"),
        (
            r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5}"#,
            "features",
        ),
    ] {
        let err = refused(text);
        assert_eq!(err.parameter(), Some(field), "{text}: {err}");
        assert_eq!(
            err.message(),
            format!("the document has no {field}, at line 1, column 1"),
            "{text}"
        );
        assert_eq!(
            err.suggestion(),
            Some(format!("add {field} to the document").as_str()),
            "{text}"
        );
    }
}

#[test]
fn a_bad_format_version_is_refused_before_the_scheme_is_read() {
    // The format's version says how the rest is read, the scheme among it.
    let text = r#"{"silico": 2, "units": {"length": "mm", "resolution": "1nm"}, "naming": 4, "features": []}"#;
    let err = refused(text);
    assert_eq!(err.parameter(), Some("silico"), "{err}");
}

#[test]
fn naming_written_twice_or_inside_units_is_refused() {
    let twice = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "naming": 5, "features": []}"#;
    let err = refused(twice);
    assert!(
        err.message()
            .contains("the key \"naming\" is written twice in one object"),
        "{err}"
    );
    let inside = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm", "naming": 5}, "features": []}"#;
    let err = refused(inside);
    assert_eq!(err.parameter(), Some("units.naming"), "{err}");
    assert!(
        err.message()
            .starts_with("units has a key it can't have: \"naming\""),
        "{err}"
    );
    // In a feature, it's a key a feature can't have.
    let in_feature = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "B", "naming": 5, "position": [0, 0, 0], "length": 1, "width": 1, "height": 1}]}"#;
    let err = refused(in_feature);
    assert_eq!(err.feature(), Some("k7f2qx3m"), "{err}");
    assert_eq!(err.parameter(), Some("naming"), "{err}");
}

#[test]
fn a_byte_order_mark_before_a_scheme_5_document_is_refused() {
    let text = format!("\u{feff}{}", with_naming("5"));
    let err = refused(&text);
    assert!(err.message().contains("byte-order mark"), "{err}");
}

#[test]
fn the_schema_requires_naming_and_takes_5_6_7_8_9_or_10() {
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    assert_eq!(
        schema["required"],
        serde_json::json!(["silico", "units", "naming", "features"])
    );
    assert_eq!(
        schema["properties"]["naming"],
        serde_json::json!({
            "$ref": "#/$defs/NamingScheme",
            "description": "The naming scheme the document's element names were written under."
        })
    );
    assert_eq!(
        schema["$defs"]["NamingScheme"],
        serde_json::json!({
            "enum": [5, 6, 7, 8, 9, 10, 11],
            "description": "The naming scheme the document's element names were written under: 5, 6, 7, 8, 9, 10, or 11, and every save writes 11. A document without it was saved before Silico recorded it, and is read as scheme 5."
        })
    );
    let validator = jsonschema::validator_for(&schema).unwrap();
    let valid = |text: &str| validator.is_valid(&serde_json::from_str(text).unwrap());
    assert!(valid(&with_naming("5")));
    assert!(valid(&with_naming("6")));
    assert!(valid(&with_naming("7")));
    assert!(valid(&with_naming("8")));
    assert!(valid(&with_naming("9")));
    assert!(valid(&with_naming("10")));
    assert!(valid(&with_naming("11")));
    assert!(valid(&fixture()));
    assert!(valid(&fixture_6()));
    assert!(valid(&fixture_8()));
    assert!(valid(&fixture_9()));
    assert!(valid(&fixture_10()));
    assert!(valid(&fixture_11()));
    for value in [
        "4", "12", "\"5\"", "\"6\"", "\"7\"", "\"8\"", "\"9\"", "\"10\"", "\"11\"", "5.5", "null",
    ] {
        assert!(!valid(&with_naming(value)), "{value}");
    }
    // The schema asks new documents to say their scheme; the reader still reads one saved
    // before the field (the migration), which the schema alone refuses.
    let old = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": []}"#;
    assert!(!valid(old));
    assert!(read(old.as_bytes()).is_ok());
}

#[test]
fn the_scheme_6_fixture_reads_and_writes_back_differing_in_its_naming_line_alone() {
    // Saved under 6 and read under 11, which reads 6's names as they are (N11 to N15):
    // written back, the save says 10, and no other byte moves; it passes the gate and the schema.
    // Its four copy names, as
    // N10 writes them (written here by hand), each parse under the gate (a copy of a pad's
    // tool `C`, a grid's instance `C2,1`, a whole solid's `S` around a pattern's `C`), and
    // the schema takes it.
    let text = fixture_6();
    assert_eq!(text.matches("\n  \"naming\": 6,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(document.features.len(), 30);
    assert_eq!(
        write(&document).unwrap(),
        text.replacen("\n  \"naming\": 6,\n", "\n  \"naming\": 11,\n", 1)
    );
    for name in [
        "t0000001.linear_pattern.Edge(C2 p0000002.pad.Edge(G s0000002.sketch.Edge.na000002))",
        "t0000002.linear_pattern.Edge(C2,1 p0000004.pad.Edge(G s0000004.sketch.Edge.na000002))",
        "m0000001.mirror.Edge(C1 p0000008.pad.Edge(G s0000008.sketch.Edge.na000002))",
        "m0000002.mirror.Edge(S1 t0000004.linear_pattern.Edge(C1 p0000010.pad.Edge(G s0000010.sketch.Edge.na000002)))",
    ] {
        assert_eq!(
            text.matches(&format!("\n        \"{name}\"\n")).count(),
            1,
            "{name}"
        );
    }
    for (kind, count) in [
        ("linear_pattern", 3),
        ("polar_pattern", 1),
        ("mirror", 2),
        ("fillet", 4),
    ] {
        assert_eq!(
            document
                .features
                .iter()
                .filter(|f| f.operation.type_name() == kind)
                .count(),
            count,
            "{kind}"
        );
    }
    assert!(text.contains("\"skip\": [\n        [1]\n      ],"));
    assert!(text.contains("\"copies\": {\"type\": \"solid\"},"));
    Checked::new(document).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::from_str(&text).unwrap()));
}

#[test]
fn the_scheme_7_fixture_reads_and_writes_back_differing_in_its_naming_line_alone() {
    // Saved under 7 and read under 11, which reads 7's names as they are (N12 to N15):
    // written back, the save says 10, and no other byte moves. Its names of scheme 7's
    // word, as N11 writes them (written here by hand): the inside's edge from the two offset
    // faces it joins, and the rim, which keeps the top's name, as the mirror's plane.
    let text = fixture_7();
    assert_eq!(text.matches("\n  \"naming\": 7,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        write(&document).unwrap(),
        text.replacen("\n  \"naming\": 7,\n", "\n  \"naming\": 11,\n", 1)
    );
    let corner = "h0000001.shell.Edge(U h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Edge.na000001)), h0000001.shell.Face(G p0000001.pad.Face(G s0000001.sketch.Edge.na000002)))";
    assert_eq!(
        text.matches(&format!("\n        \"{corner}\"\n")).count(),
        1
    );
    assert!(text.contains("\"plane\": \"p0000001.pad.Face(G s0000001.sketch.Face1)\","));
    for (kind, count) in [("shell", 2), ("fillet", 1), ("mirror", 1)] {
        assert_eq!(
            document
                .features
                .iter()
                .filter(|f| f.operation.type_name() == kind)
                .count(),
            count,
            "{kind}"
        );
    }
    assert!(text.contains("\"direction\": \"inside\","));
    assert!(text.contains("\"direction\": \"outside\","));
    Checked::new(document).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::from_str(&text).unwrap()));
}

#[test]
fn the_scheme_8_fixture_reads_and_writes_back_differing_in_its_naming_line_alone() {
    // Saved under 8 and read under 11, which reads 8's names as they are (N13, N14, N15): written
    // back, the save says 10, and no other byte moves. Its name of scheme 8's form, as N12 writes
    // it (written here by hand): the flat hole's rim by its role at its sketch's point, as
    // the chamfer's edge.
    let text = fixture_8();
    assert_eq!(text.matches("\n  \"naming\": 8,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        write(&document).unwrap(),
        text.replacen("\n  \"naming\": 8,\n", "\n  \"naming\": 11,\n", 1)
    );
    let rim = "h0000004.hole.Edge(G rim s0000005.sketch.Vertex.pe000001)";
    assert_eq!(text.matches(&format!("\n        \"{rim}\"\n")).count(), 1);
    let copied = "t0000001.linear_pattern.Edge(C1 h0000001.hole.Edge(G rim s0000002.sketch.Vertex.pb000002))";
    assert_eq!(
        text.matches(&format!("\n        \"{copied}\"\n")).count(),
        1
    );
    for (kind, count) in [("hole", 4), ("chamfer", 2), ("linear_pattern", 1)] {
        assert_eq!(
            document
                .features
                .iter()
                .filter(|f| f.operation.type_name() == kind)
                .count(),
            count,
            "{kind}"
        );
    }
    for head in ["none", "counterbore", "countersink"] {
        assert!(
            text.contains(&format!("\"head\": {{\"type\": \"{head}\"")),
            "{head}"
        );
    }
    assert!(
        text.contains(
            "\"drill_point\": {\"type\": \"angle\", \"angle\": 118, \"depth_to\": \"tip\"}"
        )
    );
    assert!(text.contains("\"drill_point\": {\"type\": \"flat\"}"));
    assert!(text.contains("\"extent\": {\"type\": \"through_all\", \"reversed\": false}"));
    Checked::new(document).unwrap();
}

#[test]
fn the_scheme_9_fixture_reads_and_writes_back_differing_in_its_naming_line_alone() {
    // Saved under 9 and read under 11, which reads 9's names as they are (N14, N15): written
    // back, the save says 11, and no other byte moves. Its names of scheme 9's form, as N13
    // writes them (written here by hand): an end face's edge, which carries no turn, and the
    // second turn's edge from a corner of the profile.
    let text = fixture_9();
    assert_eq!(text.matches("\n  \"naming\": 9,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        write(&document).unwrap(),
        text.replacen("\n  \"naming\": 9,\n", "\n  \"naming\": 11,\n", 1)
    );
    for name in [
        "x0000001.helix.Edge(G s0000001.sketch.Edge.na000002)",
        "x0000001.helix.Edge(G turn2 s0000001.sketch.Vertex.pa000003)",
    ] {
        assert_eq!(
            text.matches(&format!("\n        \"{name}\"")).count(),
            1,
            "{name}"
        );
    }
    for (kind, count) in [
        ("helix", 1),
        ("helix_cut", 1),
        ("chamfer", 1),
        ("polar_pattern", 1),
    ] {
        assert_eq!(
            document
                .features
                .iter()
                .filter(|f| f.operation.type_name() == kind)
                .count(),
            count,
            "{kind}"
        );
    }
    assert!(text.contains("\"copies\": {\"type\": \"features\", \"features\": [\"y0000001\"]}"));
    assert!(text.contains("\"hand\": \"left\""));
    assert!(text.contains("\"hand\": \"right\""));
    Checked::new(document).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::from_str(&text).unwrap()));
}

#[test]
fn the_scheme_10_fixture_reads_and_writes_back_differing_in_its_naming_line_alone() {
    // Saved under 10 and read under 11, which reads 10's names as they are (N15): written
    // back, the save says 11, and no other byte moves. Its names of scheme 10's form, as N14 writes them (written here by hand): three of the ring's cut
    // points on its circle, each by its column's cause, the earlier square's corner (the two
    // squares share their point IDs, so the least sketch ID decides), and the circle it cuts,
    // vertices before edges.
    let text = fixture_10();
    assert_eq!(text.matches("\n  \"naming\": 10,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(
        write(&document).unwrap(),
        text.replacen("\n  \"naming\": 10,\n", "\n  \"naming\": 11,\n", 1)
    );
    let points = [
        "k0000002.loft.Vertex(G s0000004.sketch.Vertex.pa000001, G s0000003.sketch.Edge.ca000001)",
        "k0000002.loft.Vertex(G s0000004.sketch.Vertex.pa000002, G s0000003.sketch.Edge.ca000001)",
        "k0000002.loft.Vertex(G s0000004.sketch.Vertex.pa000003, G s0000003.sketch.Edge.ca000001)",
    ];
    assert_eq!(
        text.matches(&format!(
            "\"method\": {{\"type\": \"three_points\", \"points\": [\"{}\", \"{}\", \"{}\"]}}",
            points[0], points[1], points[2]
        ))
        .count(),
        1
    );
    for (kind, count) in [("loft", 6), ("sketch", 19), ("plane", 11), ("chamfer", 2)] {
        assert_eq!(
            document
                .features
                .iter()
                .filter(|f| f.operation.type_name() == kind)
                .count(),
            count,
            "{kind}"
        );
    }
    assert_eq!(document.features.len(), 38);
    // The pyramid, open, to a point section; the ring, closed and ruled, its two squares
    // drawn alike.
    assert!(text.contains("\"sections\": [\"s0000001\", \"s0000002\"],\n      \"ruled\": true,\n      \"closed\": false"));
    assert!(text.contains("\"sections\": [\"s0000003\", \"s0000004\", \"s0000005\"],\n      \"ruled\": true,\n      \"closed\": true"));
    // The double pyramid, ruled, a point at each end, and a sketch on its lower wall by both
    // the wall's ends: the point below and the square's side (Fable, 2026-12-13, N14).
    assert!(text.contains("\"sections\": [\"s0000006\", \"s0000007\", \"s0000008\"],\n      \"ruled\": true,\n      \"closed\": false"));
    assert_eq!(
        text.matches("\"plane\": {\"face\": \"k0000003.loft.Face(G s0000006.sketch.Vertex.pp000001, G s0000007.sketch.Edge.na000001)\", \"x\": \"+x\", \"reversed\": false}")
            .count(),
        1
    );
    Checked::new(document).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::from_str(&text).unwrap()));
}

#[test]
fn the_scheme_11_fixture_reads_and_writes_back_byte_for_byte_and_is_valid_by_the_schema() {
    // Saved under 11, the scheme written: read and written back, not a byte moves. Its name
    // of scheme 11's form, as N15 writes it (written here by hand): the tube's rail along the
    // arc, by the profile's corner it sweeps and the path's arc it follows.
    let text = fixture_11();
    assert_eq!(text.matches("\n  \"naming\": 11,\n").count(), 1);
    let document = read(text.as_bytes()).unwrap();
    assert_eq!(write(&document).unwrap(), text);
    assert_eq!(
        text.matches(
            "\n        \"e0000001.sweep.Edge(G s0000001.sketch.Vertex.pa000003, G s0000002.sketch.Edge.ab000001)\"\n"
        )
        .count(),
        1
    );
    for (kind, count) in [("sweep", 2), ("sweep_cut", 1), ("sketch", 6), ("fillet", 1)] {
        assert_eq!(
            document
                .features
                .iter()
                .filter(|f| f.operation.type_name() == kind)
                .count(),
            count,
            "{kind}"
        );
    }
    assert_eq!(document.features.len(), 11);
    assert!(text.contains("\"orientation\": \"fixed\""));
    assert!(text.contains("\"orientation\": \"follow\""));
    Checked::new(document).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema().unwrap()).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&serde_json::from_str(&text).unwrap()));
}
