//! M6.12's document: a hole read, written in canonical form, outlined, and checked by the
//! gate (docs/ports/hole.md, sections 7.1, 7.5), and its names read by the grammar's roles
//! (7.6). Every message is the design's example where it has one, its words otherwise.

use silico_core::ErrorCode;
use silico_core::command::outline;
use silico_core::document::{
    DepthTo, DrillPoint, FeatureId, HoleExtent, HoleHead, Length, Operation, read, validate, write,
};
use silico_core::naming::{Maker, Name, OpCode, PrimitiveKind};

use super::holes::{NONE, at, counterbore, countersink, flat, hole, pointed, through};
use super::sweeps::{assert_refused, document, pad, rectangle};

/// The plate's sketch and pad, the hole's sketch, and the hole: `p0000001` a plate 40 ×
/// 40 × 10 under xy, `s0000002` the points `at`, `h0000001` ⌀`diameter`.
fn plate_hole(points: &str, diameter: &str, head: &str, extent: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad(
            "p0000001",
            None,
            "s0000001",
            r#"{"type": "one_side", "length": 10, "reversed": true}"#,
        ),
        points.to_owned(),
        hole("h0000001", "p0000001", "s0000002", diameter, head, extent),
    ]
}

fn doc(features: &[String]) -> String {
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    document(&texts)
}

/// The one problem `features` have.
fn problem(features: &[String]) -> silico_core::Error {
    let invalid = validate(&read(doc(features).as_bytes()).unwrap()).unwrap_err();
    assert_eq!(invalid.total(), 1, "{:#?}", invalid.errors());
    invalid.errors()[0].clone()
}

fn one_point() -> String {
    at("s0000002", "xy", &[[0.0, 0.0]])
}

#[test]
fn the_designs_holes_read_as_their_values_and_pass_the_gate() {
    // Section 7.1's two examples: the plate's M5 counterbores, and the pin bore.
    let counterbores = plate_hole(
        &one_point(),
        "5.5",
        &counterbore("10", "5.4"),
        &through(false),
    );
    let document = read(doc(&counterbores).as_bytes()).unwrap();
    validate(&document).unwrap();
    let mm = |text| Length::parse(text).unwrap();
    assert_eq!(
        document.features[3].operation,
        Operation::Hole {
            base: FeatureId::new("p0000001").unwrap(),
            sketch: FeatureId::new("s0000002").unwrap(),
            diameter: mm("5.5"),
            head: HoleHead::Counterbore {
                diameter: mm("10"),
                depth: mm("5.4"),
            },
            extent: HoleExtent::ThroughAll { reversed: false },
        }
    );
    let bore = plate_hole(
        &one_point(),
        "6",
        NONE,
        &pointed("10", "118", "shoulder", false),
    );
    let document = read(doc(&bore).as_bytes()).unwrap();
    validate(&document).unwrap();
    let Operation::Hole { head, extent, .. } = &document.features[3].operation else {
        panic!("{:?}", document.features[3]);
    };
    assert_eq!(*head, HoleHead::None);
    assert_eq!(
        *extent,
        HoleExtent::Blind {
            depth: mm("10"),
            drill_point: DrillPoint::Angle {
                angle: silico_core::document::Angle::parse("118").unwrap(),
                depth_to: DepthTo::Shoulder,
            },
            reversed: false,
        }
    );
}

#[test]
fn a_hole_is_written_a_member_to_a_line_its_extent_too_as_it_holds_its_drill_point() {
    // D7: the feature holds objects, so a member to a line; its head holds none, so on one
    // line; its blind extent holds its drill point, so a member to a line, the drill point on
    // its own; a through-all extent holds none.
    let features = plate_hole(
        &one_point(),
        "6",
        &countersink("12.6", "90"),
        &pointed("10", "118", "tip", true),
    );
    let text = write(&read(doc(&features).as_bytes()).unwrap()).unwrap();
    let hole = &text[text
        .find(
            r#"    {
      "id": "h0000001""#,
        )
        .unwrap()..];
    assert_eq!(
        hole,
        r#"    {
      "id": "h0000001",
      "type": "hole",
      "v": 1,
      "name": "Hole",
      "base": "p0000001",
      "sketch": "s0000002",
      "diameter": 6,
      "head": {"type": "countersink", "diameter": 12.6, "angle": 90},
      "extent": {
        "type": "blind",
        "depth": 10,
        "drill_point": {"type": "angle", "angle": 118, "depth_to": "tip"},
        "reversed": true
      }
    }
  ]
}
"#
    );
    // What's written reads back as it was.
    assert_eq!(write(&read(text.as_bytes()).unwrap()).unwrap(), text);
    let through = plate_hole(&one_point(), "6", NONE, &super::holes::through(false));
    let text = write(&read(doc(&through).as_bytes()).unwrap()).unwrap();
    assert!(text.contains(
        "      \"head\": {\"type\": \"none\"},\n      \"extent\": {\"type\": \"through_all\", \"reversed\": false}\n"
    ));
}

#[test]
fn a_holes_fields_are_each_read_strictly_by_their_paths() {
    // Every value written (D6): a field missing, a form unknown, a member a form hasn't,
    // each refused naming its path.
    let read_error = |head: &str, extent: &str| {
        read(doc(&plate_hole(&one_point(), "6", head, extent)).as_bytes()).unwrap_err()
    };
    let blind_flat = flat("10", false);
    for (head, extent, parameter) in [
        (
            r#"{"type": "counterbore", "diameter": 8}"#.to_owned(),
            blind_flat.clone(),
            "head.depth",
        ),
        (
            r#"{"type": "counterbore", "diameter": 8, "depth": 2, "angle": 90}"#.to_owned(),
            blind_flat.clone(),
            "head.angle",
        ),
        (
            r#"{"type": "counterdrill"}"#.to_owned(),
            blind_flat.clone(),
            "head.type",
        ),
        (
            NONE.to_owned(),
            r#"{"type": "blind", "depth": 10, "reversed": false}"#.to_owned(),
            "extent.drill_point",
        ),
        (
            NONE.to_owned(),
            r#"{"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118}, "reversed": false}"#.to_owned(),
            "extent.drill_point.depth_to",
        ),
        (
            NONE.to_owned(),
            r#"{"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118, "depth_to": "apex"}, "reversed": false}"#.to_owned(),
            "extent.drill_point.depth_to",
        ),
        (
            NONE.to_owned(),
            r#"{"type": "blind", "depth": 10, "drill_point": {"type": "flat", "angle": 118}, "reversed": false}"#.to_owned(),
            "extent.drill_point.angle",
        ),
        (
            NONE.to_owned(),
            r#"{"type": "through_all", "depth": 10, "reversed": false}"#.to_owned(),
            "extent.depth",
        ),
        (
            NONE.to_owned(),
            r#"{"type": "up_to_face", "reversed": false}"#.to_owned(),
            "extent.type",
        ),
    ] {
        let error = read_error(&head, &extent);
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{head} {extent}");
        assert_eq!(error.feature(), Some("h0000001"), "{head} {extent}");
        assert_eq!(error.parameter(), Some(parameter), "{head} {extent}");
    }
}

#[test]
fn a_sketch_with_no_hole_point_or_none_at_all_is_taken_by_the_gate() {
    // Fable's ruling FQ1b: what a sketch lacks for a later feature is the rebuild's to say
    // (hole_rebuild.rs has the hole's refusal, in section 7.5's words). A construction
    // rectangle, its corners construction too; and a sketch with no point.
    let construction = r#"{"id": "s0000004", "type": "sketch", "v": 1, "name": "Layout", "plane": "xy", "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": true}, {"id": "pa000002", "x": 10, "y": 0, "construction": true}, {"id": "pa000003", "x": 10, "y": 10, "construction": true}, {"id": "pa000004", "x": 0, "y": 10, "construction": true}], "lines": [{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true}, {"id": "na000002", "from": "pa000002", "to": "pa000003", "construction": true}, {"id": "na000003", "from": "pa000003", "to": "pa000004", "construction": true}, {"id": "na000004", "from": "pa000004", "to": "pa000001", "construction": true}], "circles": [], "arcs": [], "constraints": []}"#;
    let empty = r#"{"id": "s0000004", "type": "sketch", "v": 1, "name": "Layout", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}"#;
    for sketch in [construction, empty] {
        let mut features = plate_hole(sketch, "6", NONE, &through(false));
        features[3] = hole(
            "h0000002",
            "p0000001",
            "s0000004",
            "6",
            NONE,
            &through(false),
        );
        validate(&read(doc(&features).as_bytes()).unwrap()).unwrap();
    }
}

#[test]
fn a_sketch_of_more_than_a_thousand_hole_points_is_refused_by_the_gate() {
    // The cap stays the gate's (section 7.5). A sketch's own cap, 1,024 unknowns, two for each
    // point, comes first: 512 points are taken; 1,001 are refused for both, the hole's
    // refusal its own, at `sketch`.
    let grid = |n: usize| -> Vec<[f64; 2]> {
        (0..n)
            .map(|i| [(i % 40) as f64 - 19.5, (i / 40) as f64 * 0.5 - 15.0])
            .collect()
    };
    let features = |n: usize| {
        plate_hole(
            &at("s0000002", "xy", &grid(n)),
            "0.1",
            NONE,
            &through(false),
        )
    };
    validate(&read(doc(&features(512)).as_bytes()).unwrap()).unwrap();
    let invalid = validate(&read(doc(&features(1001)).as_bytes()).unwrap()).unwrap_err();
    let holes: Vec<&silico_core::Error> = invalid
        .errors()
        .iter()
        .filter(|e| e.feature() == Some("h0000001"))
        .collect();
    assert_eq!(holes.len(), 1, "{:#?}", invalid.errors());
    assert_refused(
        holes[0],
        "h0000001",
        "sketch",
        "sketch s0000002 has 1001 points a hole goes at, past the 1000 holes one hole feature cuts",
        "split the holes between hole features, or make some of the points construction",
    );
}

#[test]
fn a_counterbore_as_deep_as_its_hole_and_a_countersink_past_it_are_refused_in_the_designs_words() {
    // Section 7.5's first two examples, through the gate.
    let error = problem(&{
        let mut f = plate_hole(
            &one_point(),
            "6",
            &counterbore("8", "10"),
            &flat("10", false),
        );
        f[3] = hole(
            "h0000002",
            "p0000001",
            "s0000002",
            "6",
            &counterbore("8", "10"),
            &flat("10", false),
        );
        f
    });
    assert_refused(
        &error,
        "h0000002",
        "head.depth",
        "hole h0000002's counterbore is 10 mm deep, as deep as the hole's 10 mm: the counterbore must end above the hole's shoulder",
        "make the counterbore shallower than the hole, or the hole deeper",
    );
    let error = problem(&{
        let mut f = plate_hole(&one_point(), "9", NONE, &flat("1", false));
        f[3] = hole(
            "h0000002",
            "p0000001",
            "s0000002",
            "9",
            &countersink("12", "90"),
            &flat("1", false),
        );
        f
    });
    assert_eq!(error.parameter(), Some("head.diameter"));
    assert_eq!(
        error.message(),
        "hole h0000002's countersink, 12 mm across at 90°, meets the hole's wall 1.5 mm down, below the hole's 1 mm depth"
    );
    assert_eq!(
        error.cause(),
        Some(
            "a countersink's cone runs from its diameter down to the hole's at its angle, so its depth is (12 − 9) / 2 / tan 45° = 1.5 mm"
        )
    );
}

#[test]
fn each_value_out_of_range_is_refused_at_its_field() {
    // Section 7.5's gate table, row by row: each refused alone, at its parameter.
    for (diameter, head, extent, parameter) in [
        ("0", NONE.to_owned(), flat("10", false), "diameter"),
        (
            "1000000.000001",
            NONE.to_owned(),
            through(false),
            "diameter",
        ),
        (
            "6",
            counterbore("6", "2"),
            flat("10", false),
            "head.diameter",
        ),
        (
            "6",
            countersink("5", "90"),
            flat("10", false),
            "head.diameter",
        ),
        ("6", counterbore("8", "0"), flat("10", false), "head.depth"),
        ("6", countersink("8", "0"), flat("10", false), "head.angle"),
        (
            "6",
            countersink("8", "180"),
            flat("10", false),
            "head.angle",
        ),
        ("6", NONE.to_owned(), flat("0", false), "extent.depth"),
        (
            "6",
            NONE.to_owned(),
            flat("1000000.000001", false),
            "extent.depth",
        ),
        (
            "6",
            NONE.to_owned(),
            pointed("10", "180", "shoulder", false),
            "extent.drill_point.angle",
        ),
        (
            "6",
            NONE.to_owned(),
            pointed("1", "118", "tip", false),
            "extent.depth",
        ),
    ] {
        let error = problem(&plate_hole(&one_point(), diameter, &head, &extent));
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(
            error.feature(),
            Some("h0000001"),
            "{diameter} {head} {extent}"
        );
        assert_eq!(
            error.parameter(),
            Some(parameter),
            "{diameter} {head} {extent}: {}",
            error.message()
        );
    }
}

#[test]
fn a_holes_base_and_sketch_follow_a_pockets_rules() {
    // S1: its base a feature before it that makes a solid, consumed; its sketch a sketch
    // before it, used and not consumed (two holes may drill one sketch).
    let mut features = plate_hole(&one_point(), "6", NONE, &through(false));
    features[3] = hole(
        "h0000001",
        "s0000002",
        "s0000002",
        "6",
        NONE,
        &through(false),
    );
    assert_eq!(problem(&features).parameter(), Some("base"));
    features[3] = hole(
        "h0000001",
        "p0000001",
        "p0000001",
        "6",
        NONE,
        &through(false),
    );
    let error = problem(&features);
    assert_eq!(error.parameter(), Some("sketch"));
    assert!(
        error.message().contains("a pad, not a sketch"),
        "{}",
        error.message()
    );
    let mut features = plate_hole(&one_point(), "6", NONE, &through(false));
    features.push(hole(
        "h0000002",
        "h0000001",
        "s0000002",
        "4",
        NONE,
        &through(false),
    ));
    validate(&read(doc(&features).as_bytes()).unwrap()).unwrap();
    features.push(hole(
        "h0000003",
        "h0000001",
        "s0000002",
        "4",
        NONE,
        &through(false),
    ));
    assert!(
        problem(&features)
            .message()
            .contains("was already consumed by h0000002")
    );
}

#[test]
fn a_holes_outline_says_every_value_by_its_path() {
    let features = plate_hole(
        &one_point(),
        "6",
        &counterbore("11", "6.4"),
        &pointed("10", "118", "tip", true),
    );
    let outlined = outline(&read(doc(&features).as_bytes()).unwrap());
    let line = outlined
        .lines()
        .find(|line| line.starts_with("h0000001"))
        .unwrap();
    assert_eq!(
        line,
        r#"h0000001 "Hole" hole base p0000001, sketch s0000002, diameter 6, head counterbore, head.diameter 11, head.depth 6.4, extent blind, extent.depth 10, extent.drill_point angle, extent.drill_point.angle 118, extent.drill_point.depth_to tip, extent.reversed true"#
    );
}

/// What each feature of a document like the hole's makes, for names read against it.
fn makers(id: &FeatureId) -> Option<Maker> {
    match id.as_str() {
        "h0000001" => Some(Maker::By(OpCode::Hole)),
        "s0000001" | "s0000003" => Some(Maker::By(OpCode::Sketch)),
        "p0000001" => Some(Maker::By(OpCode::Pad)),
        "c0000001" => Some(Maker::By(OpCode::Cut)),
        "b0000001" => Some(Maker::Itself(PrimitiveKind::Box)),
        _ => None,
    }
}

#[test]
fn a_holes_names_read_back_as_written_each_role_under_its_kind() {
    // Section 7.6's table: each form, read and written back byte for byte.
    for text in [
        "h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Face(G tip s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Edge(G shoulder s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Edge(G rim s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Edge(M wall s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Edge(G apex s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Vertex(M tip_shoulder s0000003.sketch.Vertex.0a1b2c3d)",
        "h0000001.hole.Edge(M1/2 h0000001.hole.Edge(G sink_rim s0000003.sketch.Vertex.0a1b2c3d))",
        "h0000001.hole.Edge(G p0000001.pad.Face(G s0000001.sketch.Face1), G h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d))",
    ] {
        let name = Name::parse(text, &makers).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(name.to_string(), text);
    }
}

#[test]
fn a_role_is_refused_at_its_column_where_the_grammar_doesnt_take_it() {
    // Under another type word, on a source that isn't a sketch's point, a point's role
    // under `Face` or a curve's under `Vertex`, a role no element carries (`axis`,
    // `center`, `bottom`), and an unknown one; and a hole's sketch-point source without its
    // role.
    for (text, column, says) in [
        (
            "c0000001.cut.Face(G wall s0000003.sketch.Vertex.0a1b2c3d)",
            21,
            "a role (`wall`) is a hole's",
        ),
        (
            "h0000001.hole.Face(G wall b0000001.box.Face1)",
            27,
            "the name after it is a sketch's point",
        ),
        (
            "h0000001.hole.Face(G wall s0000003.sketch.Edge.0a1b2c3d)",
            27,
            "the name after it is a sketch's point",
        ),
        (
            "h0000001.hole.Face(G rim s0000003.sketch.Vertex.0a1b2c3d)",
            22,
            "`rim` names no face",
        ),
        (
            "h0000001.hole.Vertex(M wall s0000003.sketch.Vertex.0a1b2c3d)",
            24,
            "`wall` names no vertex",
        ),
        (
            "h0000001.hole.Edge(M axis s0000003.sketch.Vertex.0a1b2c3d)",
            22,
            "`axis` isn't a role a hole's name writes",
        ),
        (
            "h0000001.hole.Vertex(M center s0000003.sketch.Vertex.0a1b2c3d)",
            24,
            "`center` isn't a role",
        ),
        (
            "h0000001.hole.Vertex(M bottom s0000003.sketch.Vertex.0a1b2c3d)",
            24,
            "`bottom` isn't a role",
        ),
        (
            "h0000001.hole.Face(G centre s0000003.sketch.Vertex.0a1b2c3d)",
            22,
            "`centre` isn't a role",
        ),
        (
            "h0000001.hole.Face(G s0000003.sketch.Vertex.0a1b2c3d)",
            22,
            "by the profile's role",
        ),
    ] {
        let error = Name::parse(text, &makers).unwrap_err();
        assert_eq!(error.column, column, "{text}: {error}");
        assert!(error.why.contains(says), "{text}: {}", error.why);
    }
}

#[test]
fn a_holes_code_in_freecads_form_is_a_revolves() {
    assert_eq!(OpCode::Hole.code(), "RVL");
    assert_eq!(OpCode::Hole.code(), OpCode::Revolve.code());
}

#[test]
fn a_fillet_naming_a_hole_sketchs_edge_whole_is_offered_no_sweeps_edge() {
    // A sketch's curve whole is refused (its elements are in no solid); a sweep's base is
    // offered the edge it made of it, but a hole names nothing of its sketch's curves, so
    // nothing is offered.
    let mut features = plate_hole(
        &super::sweeps::rectangle("s0000002", "xy", [-5.0, -5.0], 10.0, 10.0),
        "2",
        NONE,
        &through(false),
    );
    features.push(
        r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "h0000001", "edges": ["s0000002.sketch.Edge.na000001"], "radius": 0.5}"#
            .to_owned(),
    );
    let error = problem(&features);
    assert_eq!(error.parameter(), Some("edges.0"));
    assert!(
        error
            .message()
            .ends_with("name what a feature made of it, at column 1"),
        "{}",
        error.message()
    );
}

#[test]
fn a_roles_refusal_under_the_wrong_kind_says_what_a_curves_or_a_points_role_names() {
    // Section 7.6: a curve's role names a face it sweeps, or its seam (an edge); a point's,
    // the circle it sweeps (an edge), or itself (a vertex). Each refusal says which.
    for (text, why) in [
        (
            "h0000001.hole.Vertex(M wall s0000003.sketch.Vertex.0a1b2c3d)",
            "`wall` names no vertex: a curve's role names a face it sweeps, or its seam (an edge)",
        ),
        (
            "h0000001.hole.Face(G rim s0000003.sketch.Vertex.0a1b2c3d)",
            "`rim` names no face: a point's role names the circle it sweeps (an edge), or itself (a vertex)",
        ),
    ] {
        let error = Name::parse(text, &makers).unwrap_err();
        assert_eq!(error.why, why, "{text}");
    }
}

/// The hole's wall at its point: the builder's name of three levels (the derived name, the
/// role, the sketch's point) and three names written out, a role being a name of its own
/// (`Name::Role`, which the builder counts as it counts any name made of another).
const WALL: &str = "h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d)";

#[test]
fn a_role_is_a_level_of_a_name_as_the_builder_counts_it() {
    // A name at most 256 deep, as a map holds (naming/build.rs's MOST_DEPTH): the wall is 3
    // deep, and each `~2` a level more, so with 253 it's 256, read; with 254, 257, refused.
    let read = |tildes: usize| Name::parse(&format!("{WALL}{}", "~2".repeat(tildes)), &makers);
    assert!(read(253).is_ok(), "{:?}", read(253).err());
    let error = read(254).unwrap_err();
    assert!(
        error.why.contains("a name nested more than 256 deep"),
        "{}",
        error.why
    );
}

#[test]
fn a_role_is_a_name_written_out_as_the_builder_counts_it() {
    // At most 4,096 names written out, as a map holds (naming/build.rs's MOST_WEIGHT): a cut
    // of five sources at each level is 1, 6, 31, 156, 781, 3,906 names deep 0 to 5; the
    // hole's face of three such cuts and the wall's role at its point is 1 + 3,906 + 156 +
    // 31 + 2 = 4,096 names, read; with the third cut repeated (`~2`, a name more), 4,097,
    // refused. In both the last name counted is the role's.
    fn wide(level: u32) -> String {
        if level == 0 {
            return "b0000001.box.Face1".to_owned();
        }
        let inner = wide(level - 1);
        let sources: Vec<String> = (0..5).map(|_| format!("G {inner}")).collect();
        format!("c0000001.cut.Face({})", sources.join(", "))
    }
    let face = |third: &str| {
        format!(
            "h0000001.hole.Face(G {}, G {}, G {third}, G wall s0000003.sketch.Vertex.0a1b2c3d)",
            wide(5),
            wide(3)
        )
    };
    let most = face(&wide(2));
    let name = Name::parse(&most, &makers).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(name.to_string(), most);
    let error = Name::parse(&face(&format!("{}~2", wide(2))), &makers).unwrap_err();
    assert!(
        error
            .why
            .contains("a name of more than 4096 names written out"),
        "{}",
        error.why
    );
}

#[test]
fn a_fillet_naming_a_pads_sketch_edge_whole_is_offered_the_pads_edge_as_m36_words_it() {
    // Beside the hole's case above (offered nothing), the sweep's, which the same words
    // serve: docs/design/m3.6-sketch-features.md's "s0000001 is a sketch: its elements are in
    // no solid; name what a feature made of it (p0000001.pad.Edge(M s0000001.sketch.Edge.
    // ...))", the start edge a one-sided pad made of the curve (S4). A symmetric pad starts
    // off the sketch's plane, so it's offered only the form its own edges take.
    let features = |extent: &str| {
        vec![
            rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
            pad("p0000001", None, "s0000001", extent),
            r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "p0000001", "edges": ["s0000001.sketch.Edge.na000001"], "radius": 0.5}"#
                .to_owned(),
        ]
    };
    let error = problem(&features(
        r#"{"type": "one_side", "length": 10, "reversed": false}"#,
    ));
    assert_eq!(error.parameter(), Some("edges.0"));
    assert!(
        error.message().ends_with(
            "s0000001 is a sketch: its elements are in no solid; name what a feature made of it (p0000001.pad.Edge(M s0000001.sketch.Edge.na000001)), at column 1"
        ),
        "{}",
        error.message()
    );
    let error = problem(&features(r#"{"type": "symmetric", "length": 10}"#));
    assert!(
        error.message().ends_with(
            "name what a feature made of it (an edge p0000001 made, as it names it: p0000001.pad.Edge(...); its extent, symmetric, doesn't start at the sketch's plane, so no edge of it is the curve's own), at column 1"
        ),
        "{}",
        error.message()
    );
}
