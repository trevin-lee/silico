//! QM.1's gate for a document's materials (docs/design/quantities-and-materials.md, sections
//! 3.2, 3.3, and 5): each one's ID its own, unlike every feature's too; its numbers in their
//! ranges and its texts as long as they may be; at most 1,000; and each `material`, the
//! part's and a body's, the ID of one of them, a body's only where a body starts; every
//! refusal in the design's words, listed at once, after the parameters' and before the
//! features'. Every expected value is written out by hand from the design's tables.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use silico_core::document::{
    Checked, FEATURE_TYPES, MAX_MATERIAL_NAME_BYTES, MAX_MATERIAL_TEXT_BYTES, MAX_MATERIALS, read,
    validate,
};
use silico_core::{Error, ErrorCode};

/// Two materials, as section 5's rows name them.
const ALUMINIUM: &str = r#"{"id": "a6082t05", "name": "EN AW-6082-T6"}"#;
const STEEL: &str = r#"{"id": "s355j216", "name": "S355J2"}"#;

/// A document on one line of `top` (its members between its naming scheme and its features,
/// each with its comma) and `features`.
fn document(top: &str, features: &[String]) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, {top}"features": [{}]}}"#,
        features.join(", ")
    )
}

/// `materials`' members of a document's top, the part's `part`.
fn block(materials: &[&str], part: Option<&str>) -> String {
    let mut top = format!(r#""materials": [{}], "#, materials.join(", "));
    if let Some(part) = part {
        top.push_str(&format!(r#""material": "{part}", "#));
    }
    top
}

/// A feature `id` of `rest` (its type and its fields), and of `material`, if it has one.
fn feature(id: &str, rest: &str, material: Option<&str>) -> String {
    let material = material.map_or(String::new(), |m| format!(r#", "material": "{m}""#));
    format!(r#"{{"id": "{id}", "v": 1, "name": "N", {rest}{material}}}"#)
}

/// A box's type and fields, `at` along x.
fn cube(at: u32) -> String {
    format!(r#""type": "box", "position": [{at}, 0, 0], "length": 10, "width": 10, "height": 10"#)
}

/// A fuse's type and fields.
fn fuse(base: &str, tool: &str) -> String {
    format!(r#""type": "fuse", "base": "{base}", "tool": "{tool}""#)
}

/// A triangle's sketch, off its x axis, so a revolve about it takes its profile.
const TRIANGLE: &str = r#""type": "sketch", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 10, "construction": false}, {"id": "pa000002", "x": 10, "y": 10, "construction": false}, {"id": "pa000003", "x": 0, "y": 20, "construction": false}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": false}, {"id": "na000003", "from": "pa000003", "to": "pa000001", "construction": false}], "circles": [], "arcs": [], "constraints": []"#;

/// Every refusal of `text`, in order.
fn refused(text: &str) -> Vec<Error> {
    let document = read(text.as_bytes()).unwrap();
    let invalid = validate(&document).unwrap_err();
    assert_eq!(invalid.total(), invalid.errors().len() as u64);
    invalid.errors().to_vec()
}

#[track_caller]
fn taken(text: &str) {
    let document = read(text.as_bytes()).unwrap();
    if let Err(invalid) = Checked::new(document) {
        panic!("{:#?}", invalid.errors());
    }
}

/// What a refusal says: its feature, its parameter, its message, and its suggestion.
type Said = (Option<String>, String, String, String);

/// `error`, an `invalid_input` with no elements and no candidates.
#[track_caller]
fn said(error: &Error) -> Said {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert!(error.elements().is_empty(), "{error:?}");
    assert!(error.candidates().is_empty(), "{error:?}");
    assert_eq!(error.cause(), None, "{error:?}");
    (
        error.feature().map(str::to_owned),
        error.parameter().unwrap().to_owned(),
        error.message().to_owned(),
        error.suggestion().unwrap().to_owned(),
    )
}

/// What an `invalid_input` of `feature` (none for the document's own) at `path` says.
fn says(feature: Option<&str>, path: &str, message: &str, suggestion: &str) -> Said {
    (
        feature.map(str::to_owned),
        path.to_owned(),
        message.to_owned(),
        suggestion.to_owned(),
    )
}

/// A document of one steel holding `value` at `key`, and no features.
fn holding(key: &str, value: &str) -> String {
    let material = if key == "name" {
        format!(r#"{{"id": "s355j216", "name": {value}}}"#)
    } else {
        format!(r#"{{"id": "s355j216", "name": "S355J2", "{key}": {value}}}"#)
    };
    document(&block(&[&material], None), &[])
}

// Section 3.2's table: each number's range.

#[test]
fn each_number_is_taken_to_the_ends_of_its_range_and_refused_one_step_past_them() {
    const STEEL_DENSITY: &str = "write it in kilograms per cubic metre, such as 7850";
    const MODULUS: &str = "write it in megapascals, such as 210000 for 210 GPa";
    const STRENGTH: &str = "write it in megapascals, such as 355";
    const RATIO: &str = "write a ratio, such as 0.3";
    const EXPANSION: &str = "write it in millionths per kelvin, such as 12 for 0.000012 per kelvin";
    let strength = (
        ["0.000001", "1000000"],
        ["0", "-355", "1000000.000001"],
        "above 0 and at most 1000000 MPa",
        STRENGTH,
    );
    let rows = [
        (
            "density",
            (
                ["0.000001", "100000"],
                ["0", "-7850", "100000.000001"],
                "above 0 and at most 100000 kg/m³",
                STEEL_DENSITY,
            ),
        ),
        (
            "elastic_modulus",
            (
                ["0.000001", "10000000"],
                ["0", "-210000", "10000000.000001"],
                "above 0 and at most 10000000 MPa",
                MODULUS,
            ),
        ),
        (
            "poisson_ratio",
            (
                ["-0.999999999", "0.499999999"],
                ["-1", "0.5", "30"],
                "above -1 and below 0.5",
                RATIO,
            ),
        ),
        (
            "thermal_expansion",
            (
                ["-1000", "1000"],
                ["-1000.000001", "1000.000001", "1200"],
                "from -1000 to 1000 millionths per kelvin",
                EXPANSION,
            ),
        ),
        ("yield_strength", strength),
        ("tensile_strength", strength),
        ("shear_strength", strength),
    ];
    for (key, (ends, past, range, write)) in rows {
        for value in ends {
            taken(&holding(key, value));
        }
        let path = format!("materials.s355j216.{key}");
        for value in past {
            let errors = refused(&holding(key, value));
            assert_eq!(errors.len(), 1, "{key} {value}: {errors:#?}");
            assert_eq!(
                said(&errors[0]),
                says(
                    None,
                    &path,
                    &format!("{path} must be {range}, got {value}"),
                    write
                )
            );
        }
    }
    // Zero is one of the values an expansion and a ratio may have.
    taken(&holding("thermal_expansion", "0"));
    taken(&holding("poisson_ratio", "0"));
}

#[test]
fn a_number_is_said_as_the_document_writes_it_however_the_text_spelled_it() {
    let errors = refused(&holding("density", "-7.85e3"));
    assert_eq!(
        errors[0].message(),
        "materials.s355j216.density must be above 0 and at most 100000 kg/m³, got -7850"
    );
}

// Its texts.

#[test]
fn a_name_is_at_most_64_bytes_and_its_other_texts_1000_none_of_them_empty() {
    assert_eq!(
        (MAX_MATERIAL_NAME_BYTES, MAX_MATERIAL_TEXT_BYTES),
        (64, 1000)
    );
    for (key, most, empty) in [
        ("name", 64, "give the material a name"),
        (
            "source",
            1000,
            "leave source out, or write where the numbers are from",
        ),
        (
            "library",
            1000,
            "leave library out: only a material copied from the library has one",
        ),
        ("note", 1000, "leave note out, or write one"),
    ] {
        let path = format!("materials.s355j216.{key}");
        let text = |t: String| format!("\"{t}\"");
        taken(&holding(key, &text("a".repeat(most))));
        // Counted in bytes: é is two.
        taken(&holding(key, &text("é".repeat(most / 2))));
        for (value, bytes) in [
            ("a".repeat(most + 1), most + 1),
            ("é".repeat(most / 2 + 1), most + 2),
        ] {
            let errors = refused(&holding(key, &text(value)));
            assert_eq!(errors.len(), 1, "{errors:#?}");
            assert_eq!(
                said(&errors[0]),
                says(
                    None,
                    &path,
                    &format!(
                        "{path} is {bytes} bytes, more than the {most} a material's {key} may be"
                    ),
                    &format!("shorten it to at most {most} bytes")
                )
            );
        }
        let errors = refused(&holding(key, "\"\""));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert_eq!(
            said(&errors[0]),
            says(None, &path, &format!("{path} is empty"), empty)
        );
    }
}

// Its ID.

#[test]
fn an_id_two_materials_share_is_refused_at_each_after_the_first_by_its_place() {
    let other = r#"{"id": "s355j216", "name": "S355J2", "density": -1}"#;
    let errors = refused(&document(
        &block(&[STEEL, ALUMINIUM, other, STEEL], None),
        &[],
    ));
    let message = "id s355j216 is already the ID of materials.0 (\"S355J2\")";
    let suggestion = "give this material an ID of its own";
    assert_eq!(
        errors.iter().map(said).collect::<Vec<_>>(),
        [
            says(None, "materials.2.id", message, suggestion),
            // Its own density, not the first's: named by its place, as its ID names the first.
            says(
                None,
                "materials.2.density",
                "materials.2.density must be above 0 and at most 100000 kg/m³, got -1",
                "write it in kilograms per cubic metre, such as 7850"
            ),
            says(None, "materials.3.id", message, suggestion),
        ]
    );
    // Two may share a name.
    let twin = r#"{"id": "s355j217", "name": "S355J2"}"#;
    taken(&document(&block(&[STEEL, twin], None), &[]));
}

#[test]
fn a_feature_with_a_materials_id_is_refused_at_its_id_and_a_later_one_told_of_the_feature() {
    let boxes = [
        feature("s355j216", &cube(0), None),
        feature("s355j216", &cube(20), None),
    ];
    let errors = refused(&document(&block(&[ALUMINIUM, STEEL], None), &boxes[..1]));
    assert_eq!(
        errors.iter().map(said).collect::<Vec<_>>(),
        [says(
            Some("s355j216"),
            "id",
            "id s355j216 is already the ID of materials.1 (\"S355J2\")",
            "give this feature an ID of its own"
        )]
    );
    let errors = refused(&document(&block(&[ALUMINIUM, STEEL], None), &boxes));
    assert_eq!(
        errors.iter().map(said).collect::<Vec<_>>(),
        [
            says(
                Some("features[0]"),
                "id",
                "id s355j216 is already the ID of materials.1 (\"S355J2\")",
                "give this feature an ID of its own"
            ),
            says(
                Some("features[1]"),
                "id",
                "id s355j216 is already the ID of features[0] (\"N\")",
                "give this feature an ID of its own"
            ),
        ]
    );
}

// How many.

#[test]
fn a_thousand_materials_are_taken_and_past_them_the_count_alone_is_said() {
    let materials = |count: usize| -> Vec<String> {
        (0..count)
            .map(|n| format!(r#"{{"id": "m{n:07}", "name": "M", "density": 1}}"#))
            .collect()
    };
    assert_eq!(MAX_MATERIALS, 1000);
    let list = materials(1000);
    let refs: Vec<&str> = list.iter().map(String::as_str).collect();
    taken(&document(&block(&refs, Some("m0000999")), &[]));
    // One past it, whose last has a density of 0: the rest go unchecked, but what names one
    // of them is still looked up.
    let mut list = materials(1000);
    list.push(r#"{"id": "m0001000", "name": "M", "density": 0}"#.to_owned());
    let refs: Vec<&str> = list.iter().map(String::as_str).collect();
    let errors = refused(&document(
        &block(&refs, Some("m0001000")),
        &[feature("b0000001", &cube(0), Some("zzzzzzzz"))],
    ));
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(
        said(&errors[0]),
        says(
            None,
            "materials",
            "the document has 1001 materials, more than the 1000 it may have",
            "remove materials until there are at most 1000"
        )
    );
    assert_eq!(errors[1].code(), ErrorCode::ReferenceBroken);
    assert_eq!(errors[1].feature(), Some("b0000001"));
}

// A `material` that names none.

/// `error`, a `reference_broken` at `material` of `feature`: its message, its suggestion, and
/// its candidates.
#[track_caller]
fn broken(error: &Error, feature: Option<&str>) -> (String, String, Vec<String>) {
    assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
    assert_eq!(error.parameter(), Some("material"), "{error:?}");
    assert_eq!(error.feature(), feature, "{error:?}");
    assert!(error.elements().is_empty(), "{error:?}");
    assert!(error.ranking().is_empty(), "{error:?}");
    (
        error.message().to_owned(),
        error.suggestion().unwrap().to_owned(),
        error.candidates().to_vec(),
    )
}

#[test]
fn a_material_no_material_has_is_a_broken_reference_naming_those_there_are() {
    let named = |n: u32| format!(r#"{{"id": "m{n:07}", "name": "M{n}"}}"#);
    // Twelve, held back to front: their first five by ID.
    let twelve: Vec<String> = (0..12).rev().map(named).collect();
    let twelve: Vec<&str> = twelve.iter().map(String::as_str).collect();
    // A name with a quote, cut at 40 characters as a message shows any text.
    let long = format!(r#"{{"id": "a0000000", "name": "\"{}"}}"#, "n".repeat(50));
    let shown_long = format!(r#"a0000000 "\"{}"…"#, "n".repeat(39));
    for (materials, suggestion, candidates) in [
        (
            vec![],
            "the document has no materials: add one to its materials (replace_text), or take material out".to_owned(),
            vec![],
        ),
        (
            vec![ALUMINIUM],
            "the document has one material, a6082t05 \"EN AW-6082-T6\"".to_owned(),
            vec!["a6082t05"],
        ),
        (
            vec![STEEL, ALUMINIUM],
            "the document's materials are a6082t05 \"EN AW-6082-T6\" and s355j216 \"S355J2\""
                .to_owned(),
            vec!["a6082t05", "s355j216"],
        ),
        (
            vec![long.as_str()],
            format!("the document has one material, {shown_long}"),
            vec!["a0000000"],
        ),
        (
            twelve,
            "the document's first 5 materials of 12, by ID, are m0000000 \"M0\", m0000001 \"M1\", m0000002 \"M2\", m0000003 \"M3\", and m0000004 \"M4\""
                .to_owned(),
            vec!["m0000000", "m0000001", "m0000002", "m0000003", "m0000004"],
        ),
    ] {
        let want = (
            "material zzzzzzzz isn't the ID of any material".to_owned(),
            suggestion,
            candidates.iter().map(|&c| c.to_owned()).collect::<Vec<_>>(),
        );
        // The part's, and a body's.
        let errors = refused(&document(&block(&materials, Some("zzzzzzzz")), &[]));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert_eq!(broken(&errors[0], None), want);
        let errors = refused(&document(
            &block(&materials, None),
            &[feature("b0000001", &cube(0), Some("zzzzzzzz"))],
        ));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert_eq!(broken(&errors[0], Some("b0000001")), want);
    }
    // Exactly five are listed as all there are.
    let five: Vec<String> = (0..5).map(named).collect();
    let five: Vec<&str> = five.iter().map(String::as_str).collect();
    let errors = refused(&document(&block(&five, Some("zzzzzzzz")), &[]));
    assert_eq!(
        errors[0].suggestion(),
        Some(
            "the document's materials are m0000000 \"M0\", m0000001 \"M1\", m0000002 \"M2\", m0000003 \"M3\", and m0000004 \"M4\""
        )
    );
}

// Where a body's `material` may be set (section 3.3).

#[test]
fn a_feature_that_starts_a_body_may_have_a_material_suppressed_or_not() {
    let sketches = [
        feature("s0000001", TRIANGLE, None),
        feature("s0000002", TRIANGLE, None),
    ];
    let starts = [
        cube(0),
        r#""type": "cylinder", "position": [0, 0, 0], "radius": 1, "height": 1"#.to_owned(),
        r#""type": "sphere", "position": [0, 0, 0], "radius": 1"#.to_owned(),
        r#""type": "cone", "position": [0, 0, 0], "radius1": 2, "radius2": 1, "height": 1"#.to_owned(),
        r#""type": "torus", "position": [0, 0, 0], "radius1": 2, "radius2": 1"#.to_owned(),
        r#""type": "pad", "sketch": "s0000001", "extent": {"type": "one_side", "length": 6, "reversed": false}"#.to_owned(),
        r#""type": "revolve", "sketch": "s0000001", "axis": "x_axis", "extent": {"type": "one_side", "angle": 90, "reversed": false}"#.to_owned(),
        r#""type": "helix", "sketch": "s0000001", "axis": "x_axis", "extent": {"type": "pitch_height", "pitch": 40, "height": 80, "reversed": false}, "hand": "right""#.to_owned(),
        r#""type": "loft", "sections": ["s0000001", "s0000002"], "ruled": false, "closed": false"#.to_owned(),
        r#""type": "sweep", "sketch": "s0000001", "path": "s0000002", "orientation": "follow""#.to_owned(),
    ];
    for rest in starts {
        for suppressed in ["", r#", "suppressed": true"#] {
            taken(&document(
                &block(&[ALUMINIUM, STEEL], Some("a6082t05")),
                &[
                    sketches[0].clone(),
                    sketches[1].clone(),
                    feature("b0000001", &format!("{rest}{suppressed}"), Some("s355j216")),
                ],
            ));
        }
    }
    // Without the part's, too.
    taken(&document(
        &block(&[STEEL], None),
        &[feature("b0000001", &cube(0), Some("s355j216"))],
    ));
}

#[test]
fn a_material_on_a_feature_that_makes_no_solid_is_refused_saying_what_it_is() {
    for (id, rest, what) in [
        ("s0000001", TRIANGLE, "a sketch"),
        (
            "w0000001",
            r#""type": "plane", "method": {"type": "offset", "from": "xy", "distance": 30}, "reversed": false"#,
            "a plane",
        ),
    ] {
        let errors = refused(&document(
            &block(&[STEEL], None),
            &[feature(id, rest, Some("s355j216"))],
        ));
        assert_eq!(
            errors.iter().map(said).collect::<Vec<_>>(),
            [says(
                Some(id),
                "material",
                &format!("{id} is {what}, which has no body to give a material"),
                &format!(
                    "take {id}'s material out (set_field, null), and set it on the feature a body starts at"
                )
            )]
        );
    }
}

#[test]
fn a_material_on_a_feature_with_a_base_is_refused_naming_where_its_body_starts() {
    let steel = Some("s355j216");
    // b0000002 the start, fused with b0000001, then with b0000003.
    let boxes = [
        feature("b0000002", &cube(0), None),
        feature("b0000001", &cube(5), None),
        feature("b0000003", &cube(8), None),
    ];
    let with = |first: Option<&str>, second: Option<&str>| {
        let mut features = boxes.to_vec();
        features.push(feature("f0000002", &fuse("b0000002", "b0000001"), first));
        features.push(feature("h0000001", &fuse("f0000002", "b0000003"), second));
        document(&block(&[STEEL], None), &features)
    };
    taken(&with(None, None));
    let errors = refused(&with(steel, steel));
    assert_eq!(
        errors.iter().map(said).collect::<Vec<_>>(),
        [
            // Its base is the start itself: one ID, said once.
            says(
                Some("f0000002"),
                "material",
                "f0000002 builds on b0000002, where its body starts, and a body's material is set there",
                "take f0000002's material out (set_field, null); the body's material is set on b0000002, which holds none"
            ),
            says(
                Some("h0000001"),
                "material",
                "h0000001 builds on f0000002, in a body that starts at b0000002, whose material is the body's",
                "take h0000001's material out (set_field, null); the body's material is set on b0000002, which holds none"
            ),
        ]
    );
    // A pad with a base, which it may do without.
    let pad = r#""type": "pad", "base": "b0000002", "sketch": "s0000001", "extent": {"type": "one_side", "length": 6, "reversed": false}"#;
    let errors = refused(&document(
        &block(&[STEEL], None),
        &[
            boxes[0].clone(),
            feature("s0000001", TRIANGLE, None),
            feature("p0000001", pad, steel),
        ],
    ));
    assert_eq!(
        errors.iter().map(said).collect::<Vec<_>>(),
        [says(
            Some("p0000001"),
            "material",
            "p0000001 builds on b0000002, where its body starts, and a body's material is set there",
            "take p0000001's material out (set_field, null); the body's material is set on b0000002, which holds none"
        )]
    );
}

#[test]
fn a_material_on_a_feature_of_any_type_with_a_base_is_refused() {
    // Every type that takes a base, on the box: whatever else the gate says of it, its
    // material is refused once, naming the box.
    let sketch = r#""sketch": "s0000001""#;
    let one_side =
        r#""axis": "x_axis", "extent": {"type": "one_side", "angle": 90, "reversed": false}"#;
    let turns = r#""axis": "x_axis", "extent": {"type": "pitch_height", "pitch": 40, "height": 80, "reversed": false}, "hand": "right""#;
    let copies = r#""copies": {"type": "features", "features": ["b0000001"]}"#;
    let types = [
        ("fuse", r#""tool": "b0000002""#.to_owned()),
        ("cut", r#""tool": "b0000002""#.to_owned()),
        ("common", r#""tool": "b0000002""#.to_owned()),
        ("fillet", r#""edges": ["b0000001.box.Edge1"], "radius": 1"#.to_owned()),
        ("chamfer", r#""edges": ["b0000001.box.Edge1"], "size": {"distance": 1}"#.to_owned()),
        ("pad", format!(r#"{sketch}, "extent": {{"type": "one_side", "length": 6, "reversed": false}}"#)),
        ("pocket", format!(r#"{sketch}, "extent": {{"type": "through_all", "reversed": false}}"#)),
        ("revolve", format!("{sketch}, {one_side}")),
        ("groove", format!("{sketch}, {one_side}")),
        ("linear_pattern", format!(r#"{copies}, "directions": [{{"along": "x", "reversed": false, "distribution": {{"type": "extent", "length": 80}}, "count": 3}}], "skip": []"#)),
        ("polar_pattern", format!(r#"{copies}, "axis": "z", "reversed": false, "distribution": {{"type": "spacing", "angle": 30}}, "count": 4, "skip": []"#)),
        ("mirror", format!(r#"{copies}, "plane": "yz""#)),
        ("shell", r#""faces": ["b0000001.box.Face6"], "thickness": 1, "direction": "inside", "join": "arc""#.to_owned()),
        ("draft", r#""faces": ["b0000001.box.Face1"], "angle": 5, "neutral": "xy", "reversed": false"#.to_owned()),
        ("hole", format!(r#"{sketch}, "diameter": 6, "head": {{"type": "none"}}, "extent": {{"type": "through_all", "reversed": false}}"#)),
        ("loft", r#""sections": ["s0000001", "s0000002"], "ruled": false, "closed": false"#.to_owned()),
        ("loft_cut", r#""sections": ["s0000001", "s0000002"], "ruled": false, "closed": false"#.to_owned()),
        ("helix", format!("{sketch}, {turns}")),
        ("helix_cut", format!("{sketch}, {turns}")),
        ("sweep", format!(r#"{sketch}, "path": "s0000002", "orientation": "follow""#)),
        ("sweep_cut", format!(r#"{sketch}, "path": "s0000002", "orientation": "follow""#)),
    ];
    // All of them: each type but the primitives, which take no base, a sketch, and a plane.
    assert_eq!(types.len() + 5 + 2, FEATURE_TYPES.len());
    for (of, rest) in types {
        let errors = refused(&document(
            &block(&[STEEL], None),
            &[
                feature("b0000001", &cube(0), None),
                feature("b0000002", &cube(5), None),
                feature("s0000001", TRIANGLE, None),
                feature("s0000002", TRIANGLE, None),
                feature(
                    "f0000001",
                    &format!(r#""type": "{of}", "base": "b0000001", {rest}"#),
                    Some("s355j216"),
                ),
            ],
        ));
        let about: Vec<Said> = errors
            .iter()
            .filter(|e| e.parameter() == Some("material"))
            .map(said)
            .collect();
        assert_eq!(
            about,
            [says(
                Some("f0000001"),
                "material",
                "f0000001 builds on b0000001, where its body starts, and a body's material is set there",
                "take f0000001's material out (set_field, null); the body's material is set on b0000001, which holds none"
            )],
            "{of}"
        );
    }
}

#[test]
fn a_material_on_a_chain_that_reaches_no_start_names_no_feature_to_set_it_on() {
    let suggestion = |id: &str| {
        format!(
            "take {id}'s material out (set_field, null), and set it on the feature its body starts at"
        )
    };
    let about = |errors: &[Error], id: &str| -> Vec<Said> {
        errors
            .iter()
            .filter(|e| e.feature() == Some(id) && e.parameter() == Some("material"))
            .map(said)
            .collect()
    };
    // A base no feature is, and one after it: each refused on its own, and the material too.
    for base in ["zzzzzzzz", "b0000009"] {
        let errors = refused(&document(
            &block(&[STEEL], None),
            &[
                feature("b0000001", &cube(0), None),
                feature("f0000001", &fuse(base, "b0000001"), Some("s355j216")),
                feature("b0000009", &cube(30), None),
            ],
        ));
        assert_eq!(
            about(&errors, "f0000001"),
            [says(
                Some("f0000001"),
                "material",
                &format!(
                    "f0000001 builds on {base}, and a body's material is set where the body starts"
                ),
                &suggestion("f0000001")
            )],
            "{errors:#?}"
        );
        assert!(
            errors
                .iter()
                .any(|e| e.parameter() == Some("base") && e.feature() == Some("f0000001")),
            "{errors:#?}"
        );
    }
    // A base that makes no solid: a sketch starts no body.
    let errors = refused(&document(
        &block(&[STEEL], None),
        &[
            feature("s0000001", TRIANGLE, None),
            feature("b0000001", &cube(0), None),
            feature("f0000001", &fuse("s0000001", "b0000001"), Some("s355j216")),
        ],
    ));
    assert_eq!(
        about(&errors, "f0000001"),
        [says(
            Some("f0000001"),
            "material",
            "f0000001 builds on s0000001, and a body's material is set where the body starts",
            &suggestion("f0000001")
        )],
        "{errors:#?}"
    );
}

#[test]
fn a_material_misplaced_and_unknown_is_refused_for_both_its_place_first() {
    let errors = refused(&document(
        &block(&[ALUMINIUM, STEEL], None),
        &[feature("s0000001", TRIANGLE, Some("zzzzzzzz"))],
    ));
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert_eq!(
        said(&errors[0]),
        says(
            Some("s0000001"),
            "material",
            "s0000001 is a sketch, which has no body to give a material",
            "take s0000001's material out (set_field, null), and set it on the feature a body starts at"
        )
    );
    assert_eq!(
        broken(&errors[1], Some("s0000001")).0,
        "material zzzzzzzz isn't the ID of any material"
    );
}

// All at once.

#[test]
fn every_refusal_is_listed_at_once_the_parameters_the_materials_the_parts_then_the_features() {
    let bad = r#"{"id": "s355j216", "name": "", "density": 0, "poisson_ratio": 0.5, "note": ""}"#;
    let top = format!(
        r#""parameters": [{{"name": "w", "kind": "length", "value": "=nope"}}], {}"#,
        block(
            &[
                bad,
                r#"{"id": "a6082t05", "name": "A", "shear_strength": 0}"#
            ],
            Some("zzzzzzzz")
        )
    );
    let errors = refused(&document(
        &top,
        &[
            feature("s0000001", TRIANGLE, Some("s355j216")),
            feature(
                "b0000001",
                r#""type": "box", "position": [0, 0, 0], "length": 0, "width": 1, "height": 1"#,
                Some("yyyyyyyy"),
            ),
        ],
    ));
    let at: Vec<(Option<&str>, &str)> = errors
        .iter()
        .map(|e| (e.feature(), e.parameter().unwrap()))
        .collect();
    assert_eq!(
        at,
        [
            (None, "parameters.w.value"),
            // Each in the order the document writes its keys, in list order.
            (None, "materials.s355j216.name"),
            (None, "materials.s355j216.density"),
            (None, "materials.s355j216.poisson_ratio"),
            (None, "materials.s355j216.note"),
            (None, "materials.a6082t05.shear_strength"),
            (None, "material"),
            (Some("s0000001"), "material"),
            (Some("b0000001"), "length"),
            (Some("b0000001"), "material"),
        ]
    );
}
