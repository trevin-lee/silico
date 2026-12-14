//! M6.16: the `draft` type read, written in canonical form, and checked by the gate
//! (docs/ports/draft.md, sections 7.2 and 7.3). Every bound and word is from the port note:
//! the angle above OCCT's floor of 1e-4 radians (0.005729577° is 9.9999983e-5 radians,
//! 0.005729578° 1.0000000085e-4) and below 90°, in whole nanodegrees; at least one face, none
//! twice, each a stable face's name; the neutral plane an origin plane's word or a face's
//! name, never a feature's ID (Fable, 2026-12-13), and never one of the faces drafted.

use silico_core::document::json::shown;
use silico_core::document::{
    MAX_DRAFT_NDEG, MIN_DRAFT_NDEG, NeutralPlane, Operation, OriginPlane, PlaneReference, read,
    validate, write,
};
use silico_core::{Error, ErrorCode};

use super::drafts::{BOTTOM, TOP, block, draft, plane, side};
use super::pattern_docs::{document as doc, with};

/// The 10 mm cube and `draft` after it.
fn cube_and(draft: String) -> Vec<String> {
    with(block(10.0, "10"), &[draft])
}

/// A draft of the cube's top about xy, `angle` and `reversed` as given.
fn at(angle: &str, reversed: bool) -> Vec<String> {
    cube_and(draft(
        "d0000001",
        "p0000001",
        &[&side("na000002")],
        angle,
        "xy",
        reversed,
    ))
}

/// The gate's refusals of `features`.
#[track_caller]
fn gated(features: &[String]) -> Vec<Error> {
    let document = read(doc(features).as_bytes()).unwrap();
    validate(&document).unwrap_err().errors().to_vec()
}

#[track_caller]
fn passes(features: &[String]) {
    let document = read(doc(features).as_bytes()).unwrap();
    validate(&document).unwrap_or_else(|e| panic!("{:#?}", e.errors()));
}

/// The one refusal the gate gives `features`, at `parameter`.
#[track_caller]
fn refused(features: &[String], parameter: &str) -> Error {
    let errors = gated(features);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    let error = errors[0].clone();
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("d0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some(parameter), "{error:?}");
    error
}

#[test]
fn the_bounds_are_the_port_notes_in_whole_nanodegrees() {
    assert_eq!(MIN_DRAFT_NDEG, 5_729_578);
    assert_eq!(MAX_DRAFT_NDEG, 89_999_999_999);
    // 0.005729577° in radians is below 1e-4, 0.005729578° above it, by hand: x · π/180.
    assert!(0.005_729_577_f64.to_radians() < 1e-4);
    assert!(0.005_729_578_f64.to_radians() > 1e-4);
}

#[test]
fn an_angle_is_taken_above_occts_floor_and_below_a_right_angle_and_never_negative() {
    for angle in ["0.005729578", "5", "45", "89.999999999", "5e0"] {
        for reversed in [false, true] {
            passes(&at(angle, reversed));
        }
    }
    for (angle, shown) in [
        ("0.005729577", "0.005729577"),
        ("0", "0"),
        ("-5", "-5"),
        ("-0.005729578", "-0.005729578"),
        ("90", "90"),
        ("180", "180"),
        ("360", "360"),
    ] {
        for reversed in [false, true] {
            let error = refused(&at(angle, reversed), "angle");
            assert_eq!(
                error.message(),
                format!(
                    "draft angle must be above 1e-4 radians (0.005729578°) and below 90°, got {shown}"
                )
            );
            assert_eq!(
                error.suggestion(),
                Some(
                    "give the draft an angle between 0.005729578° and 90°; to lean the faces the other way, set reversed"
                )
            );
        }
    }
}

#[test]
fn a_draft_of_no_face_is_refused_and_a_face_twice_names_its_first_place() {
    let none = refused(
        &cube_and(draft("d0000001", "p0000001", &[], "5", "xy", false)),
        "faces",
    );
    assert_eq!(none.message(), "draft d0000001 drafts no face");
    assert_eq!(
        none.suggestion(),
        Some("name at least one face of p0000001's solid to draft, as query or elements gives it")
    );
    let right = side("na000002");
    let twice = refused(
        &cube_and(draft(
            "d0000001",
            "p0000001",
            &[&right, TOP, &right],
            "5",
            "xy",
            false,
        )),
        "faces.2",
    );
    assert_eq!(twice.message(), "faces.2 names the face faces.0 names");
}

#[test]
fn every_face_that_isnt_a_stable_faces_name_is_refused_at_its_place() {
    let faces = [
        TOP,                                                      // 0
        "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)",   // 1: an edge
        "p0000001.pad.Vertex(G s0000001.sketch.Vertex.pa000001)", // 2: a vertex
        "p0000001.pad.Face3",                                     // 3: by number
        "z0000009.pad.Face(G s0000001.sketch.Face1)",             // 4: unknown feature
        "p0000001.pad.Face(G s0000001",                           // 5: doesn't read
        "d0000001.draft.Face(G p0000001.pad.Face3)",              // 6: no name writes draft
    ];
    let errors = gated(&cube_and(draft(
        "d0000001", "p0000001", &faces, "5", "xy", false,
    )));
    let places: Vec<&str> = errors.iter().filter_map(|e| e.parameter()).collect();
    assert_eq!(
        places,
        [
            "faces.1", "faces.2", "faces.3", "faces.4", "faces.5", "faces.6"
        ],
        "{errors:#?}"
    );
    assert_eq!(
        errors[0].message(),
        format!(
            "faces.1, {}, names an edge, not a face",
            shown("p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)")
        )
    );
    assert_eq!(
        errors[0].suggestion(),
        Some(
            "write the face's name as Silico names it (feature.type.Face(...)), of a face of the base's solid to draft"
        )
    );
    for error in &errors {
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.feature(), Some("d0000001"));
    }
}

#[test]
fn a_neutral_plane_is_an_origin_planes_word_or_a_faces_name_and_nothing_else() {
    let with_neutral = |neutral: &str| {
        cube_and(draft(
            "d0000001",
            "p0000001",
            &[&side("na000002")],
            "5",
            neutral,
            false,
        ))
    };
    for neutral in ["xy", "xz", "yz", BOTTOM, TOP] {
        passes(&with_neutral(neutral));
    }
    // An origin axis: the plane square to it is offered.
    for (axis, square) in [("x", "yz"), ("y", "xz"), ("z", "xy")] {
        let error = refused(&with_neutral(axis), "neutral");
        assert_eq!(
            error.message(),
            format!(
                "neutral, \"{axis}\", is an origin axis: a neutral plane is xy, xz, yz, a plane's ID, or a planar face by its name"
            )
        );
        assert_eq!(
            error.suggestion(),
            Some(format!("give the plane square to it, {square}, or name a planar face").as_str())
        );
    }
    // Neither a word nor a name.
    for word in ["XY_Plane", "XY", "x y"] {
        let error = refused(&with_neutral(word), "neutral");
        assert!(
            error.message().starts_with(&format!(
                "neutral, \"{word}\", is neither xy, xz, or yz nor an element's name: "
            )),
            "{word}: {}",
            error.message()
        );
        assert_eq!(
            error.suggestion(),
            Some(
                "give xy, xz, or yz (the origin's planes), a plane's ID, or name a planar face of the base's solid"
            )
        );
    }
    // An edge's name.
    let edge = "p0000001.pad.Edge(G s0000001.sketch.Vertex.pa000001)";
    let error = refused(&with_neutral(edge), "neutral");
    assert_eq!(
        error.message(),
        format!("neutral, {}, names an edge, not a face", shown(edge))
    );
    assert_eq!(
        error.suggestion(),
        Some(
            "name a planar face, as elements or query gives it, or give xy, xz, yz, or a plane's ID"
        )
    );
}

#[test]
fn a_plane_features_id_as_the_neutral_plane_is_taken_and_any_other_id_refused_as_a_mirrors() {
    // D7 (Fable, 2026-12-13): a plane before the draft passes, read as the plane's ID; an ID
    // that's no feature's, a solid's or a sketch's, or a plane's after the draft is refused
    // in the plane reference's words, as a mirror's plane is.
    let on = |target: &str, planes: &[String], after: &[String]| -> Vec<String> {
        let mut features = block(10.0, "10");
        features.extend_from_slice(planes);
        features.push(draft("d0000001", "p0000001", &[TOP], "5", target, false));
        features.extend_from_slice(after);
        features
    };
    let before = plane("w0000001", "xy", "5", true);
    passes(&on("w0000001", std::slice::from_ref(&before), &[]));
    // A plane on a face of the base, and one on that plane, pass too.
    passes(&on(
        "w0000002",
        &[
            plane("w0000001", BOTTOM, "2", false),
            plane("w0000002", "w0000001", "1", false),
        ],
        &[],
    ));
    for (target, message, suggestion) in [
        (
            "w0000009",
            r#"neutral, "w0000009", isn't the ID of any feature"#,
            "use the ID of a plane before this feature, as the outline lists it",
        ),
        (
            "d0000001",
            r#"neutral, "d0000001", is this feature: a feature can't use itself"#,
            "use the ID of a plane before this feature",
        ),
        (
            "p0000001",
            r#"neutral, "p0000001", is p0000001 ("Pad"), a pad, not a plane: only a plane feature is named by its ID here"#,
            "use the ID of a plane before this feature, or name a planar face of its solid by its stable name",
        ),
        (
            "s0000001",
            r#"neutral, "s0000001", is s0000001 ("Sketch"), a sketch, not a plane: only a plane feature is named by its ID here"#,
            "use the ID of a plane before this feature, or name a planar face of its solid by its stable name",
        ),
    ] {
        let error = refused(&on(target, &[], &[]), "neutral");
        assert_eq!(error.message(), message, "{target}");
        assert_eq!(error.suggestion(), Some(suggestion), "{target}");
    }
    let after = plane("w0000001", "xy", "5", false);
    let error = refused(&on("w0000001", &[], &[after]), "neutral");
    assert_eq!(
        error.message(),
        r#"neutral, "w0000001", is w0000001 ("Plane"), a plane after this one: a feature may use only features before it"#
    );
    assert_eq!(
        error.suggestion(),
        Some("move w0000001 before this draft, or use another plane")
    );
}

#[test]
fn a_neutral_face_among_the_faces_drafted_is_refused() {
    let right = side("na000002");
    let error = refused(
        &cube_and(draft(
            "d0000001",
            "p0000001",
            &[TOP, &right],
            "5",
            &right,
            false,
        )),
        "neutral",
    );
    assert_eq!(
        error.message(),
        format!(
            "neutral, {}, is faces.1, a face the draft drafts: a face can't turn about its own plane",
            shown(&right)
        )
    );
}

#[test]
fn a_base_that_cant_be_drafted_is_refused_at_the_gate() {
    // A sketch, itself, and no feature.
    for base in ["s0000001", "d0000001", "z0000009"] {
        let errors = gated(&cube_and(draft("d0000001", base, &[TOP], "5", "xy", false)));
        assert!(
            errors
                .iter()
                .any(|e| e.parameter() == Some("base") && e.feature() == Some("d0000001")),
            "{base}: {errors:#?}"
        );
    }
    // Two drafts of one base: the second's base is consumed.
    let errors = gated(&with(
        block(10.0, "10"),
        &[
            draft("d0000001", "p0000001", &[TOP], "5", "xy", false),
            draft("d0000002", "p0000001", &[TOP], "5", "xy", false),
        ],
    ));
    assert!(
        errors
            .iter()
            .any(|e| e.parameter() == Some("base") && e.feature() == Some("d0000002")),
        "{errors:#?}"
    );
}

#[test]
fn a_draft_reads_as_its_fields_and_is_written_canonically_its_faces_as_written() {
    let shuffled = r#"{"reversed": true, "neutral": "p0000001.pad.Face(M s0000001.sketch.Face1)", "angle": 1.5, "faces": ["p0000001.pad.Face(G s0000001.sketch.Edge.na000002)", "p0000001.pad.Face(G s0000001.sketch.Edge.na000001)"], "base": "p0000001", "name": "D", "v": 1, "type": "draft", "id": "d0000001"}"#;
    let text = doc(&cube_and(shuffled.to_owned()));
    let document = read(text.as_bytes()).unwrap();
    let Some(Operation::Draft {
        base,
        faces,
        angle,
        neutral,
        reversed,
    }) = document.features.last().map(|f| &f.operation)
    else {
        panic!("{document:?}");
    };
    assert_eq!(base.as_str(), "p0000001");
    assert_eq!(faces.len(), 2);
    assert_eq!(angle.ndeg(), 1_500_000_000);
    assert_eq!(neutral.as_str(), BOTTOM);
    assert!(matches!(neutral, PlaneReference::Face(_)));
    assert!(*reversed);
    let written = write(&document).unwrap();
    let block = r#"    {
      "id": "d0000001",
      "type": "draft",
      "v": 1,
      "name": "D",
      "base": "p0000001",
      "faces": [
        "p0000001.pad.Face(G s0000001.sketch.Edge.na000002)",
        "p0000001.pad.Face(G s0000001.sketch.Edge.na000001)"
      ],
      "angle": 1.5,
      "neutral": "p0000001.pad.Face(M s0000001.sketch.Face1)",
      "reversed": true
    }"#;
    assert!(written.contains(block), "{written}");
    let again = read(written.as_bytes()).unwrap();
    assert_eq!(again, document);
    assert_eq!(write(&again).unwrap(), written);
    // An origin plane reads as its word.
    let origin = read(doc(&at("5", false)).as_bytes()).unwrap();
    let Some(Operation::Draft { neutral, .. }) = origin.features.last().map(|f| &f.operation)
    else {
        panic!()
    };
    let xy: NeutralPlane = PlaneReference::Origin(OriginPlane::Xy);
    assert_eq!(neutral, &xy);
    // A plane feature reads as its ID, and writes back as it, byte for byte.
    let features = with(
        super::drafts::block(10.0, "10"),
        &[
            plane("w0000001", "xy", "5", true),
            draft("d0000001", "p0000001", &[TOP], "5", "w0000001", false),
        ],
    );
    let planed = read(doc(&features).as_bytes()).unwrap();
    let Some(Operation::Draft { neutral, .. }) = planed.features.last().map(|f| &f.operation)
    else {
        panic!()
    };
    assert_eq!(
        neutral,
        &PlaneReference::Feature(silico_core::document::FeatureId::new("w0000001").unwrap())
    );
    let written = write(&planed).unwrap();
    assert!(
        written.contains("      \"neutral\": \"w0000001\",\n      \"reversed\": false\n    }"),
        "{written}"
    );
    let again = read(written.as_bytes()).unwrap();
    assert_eq!(again, planed);
    assert_eq!(write(&again).unwrap(), written);
}

#[test]
fn a_draft_missing_a_field_or_with_one_of_the_wrong_kind_is_refused_by_the_reader() {
    let full = draft("d0000001", "p0000001", &[TOP], "5", "xy", false);
    for (field, value) in [
        ("angle", None),
        ("neutral", None),
        ("reversed", None),
        ("faces", None),
        ("angle", Some("\"5\"")),
        ("neutral", Some("\"\"")),
        ("neutral", Some("3")),
        ("reversed", Some("\"true\"")),
        ("faces", Some("\"x\"")),
        ("angle", Some("0.0000000001")),
    ] {
        let at = full.find(&format!("\"{field}\": ")).unwrap();
        let value_at = at + field.len() + 4;
        let end = if full[value_at..].starts_with('[') {
            value_at + full[value_at..].find(']').unwrap() + 1
        } else {
            value_at + full[value_at..].find([',', '}']).unwrap()
        };
        let text = match value {
            // The member and its comma gone.
            None if full[end..].starts_with(", ") => {
                format!("{}{}", &full[..at], &full[end + 2..])
            }
            // The last member: the comma before it goes.
            None => format!("{}{}", full[..at].trim_end_matches(", "), &full[end..]),
            Some(value) => format!("{}{value}{}", &full[..value_at], &full[end..]),
        };
        let error = read(doc(&cube_and(text.clone())).as_bytes()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}");
        assert_eq!(error.feature(), Some("d0000001"), "{text}: {error:?}");
        assert_eq!(error.parameter(), Some(field), "{text}: {error:?}");
    }
}
