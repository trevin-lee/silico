//! Helix 3: a helix's names read back as written, its turns where docs/ports/helix.md,
//! section 7.5, puts them, and refused at their column where its grammar doesn't take them.
//! Every expected name and column is written by hand from the note's table and grammar.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use silico_core::document::FeatureId;
use silico_core::naming::{Maker, Name, OpCode, PrimitiveKind};

/// What each feature of a document like the spring's makes, for names read against it.
fn makers(id: &FeatureId) -> Option<Maker> {
    match id.as_str() {
        "x0000001" => Some(Maker::By(OpCode::Helix)),
        "y0000001" => Some(Maker::By(OpCode::HelixCut)),
        "s0000001" => Some(Maker::By(OpCode::Sketch)),
        "p0000001" => Some(Maker::By(OpCode::Pad)),
        "b0000001" => Some(Maker::Itself(PrimitiveKind::Box)),
        _ => None,
    }
}

#[test]
fn a_helixs_names_read_back_as_written_each_turn_where_the_note_puts_it() {
    // Section 7.5's table, row by row: a curve's side face and where its turn ends; a
    // point's side edge and where its turn ends; a circle's seam and its vertex, by the
    // circle's vertex; the start and end faces, edges, and vertices, which have no turn;
    // the cut's alike, at its most turns; and a helix's face as another's source.
    for text in [
        "x0000001.helix.Face(G turn4 s0000001.sketch.Edge.0a1b2c3d)",
        "x0000001.helix.Edge(G turn4 s0000001.sketch.Edge.0a1b2c3d)",
        "x0000001.helix.Edge(G turn1 s0000001.sketch.Vertex.0a1b2c3d)",
        "x0000001.helix.Vertex(G turn3 s0000001.sketch.Vertex.0a1b2c3d)",
        "x0000001.helix.Edge(G turn2 s0000001.sketch.Vertex(U s0000001.sketch.Edge.0a1b2c3d))",
        "x0000001.helix.Vertex(G turn2 s0000001.sketch.Vertex(U s0000001.sketch.Edge.0a1b2c3d))",
        "x0000001.helix.Face(M s0000001.sketch.Face1)",
        "x0000001.helix.Edge(M s0000001.sketch.Edge.0a1b2c3d)",
        "x0000001.helix.Vertex(M s0000001.sketch.Vertex.0a1b2c3d)",
        "x0000001.helix.Face(G s0000001.sketch.Face1)",
        "x0000001.helix.Edge(G s0000001.sketch.Edge.0a1b2c3d)",
        "x0000001.helix.Vertex(G s0000001.sketch.Vertex.0a1b2c3d)",
        "y0000001.helix_cut.Face(G turn100 s0000001.sketch.Edge.0a1b2c3d)",
        // The grammar holds no cap of turns (decision 9, as amended): the gate's 100 alone.
        "x0000001.helix.Face(G turn101 s0000001.sketch.Edge.0a1b2c3d)",
        "x0000001.helix.Face(G turn4294967295 s0000001.sketch.Edge.0a1b2c3d)",
        "x0000001.helix.Edge(G p0000001.pad.Face(G s0000001.sketch.Face1), G x0000001.helix.Face(G turn1 s0000001.sketch.Edge.0a1b2c3d))",
    ] {
        let name = Name::parse(text, &makers).unwrap_or_else(|e| panic!("{text}: {e}"));
        assert_eq!(name.to_string(), text);
    }
    // The turn is a name's part, so two turns of one curve are two names, and a turn's
    // element is the sketch's curve's kind.
    let four = Name::parse(
        "x0000001.helix.Face(G turn4 s0000001.sketch.Edge.0a1b2c3d)",
        &makers,
    )
    .unwrap();
    let five = Name::parse(
        "x0000001.helix.Face(G turn5 s0000001.sketch.Edge.0a1b2c3d)",
        &makers,
    )
    .unwrap();
    assert_ne!(four, five);
    assert!(four < five);
}

#[test]
fn a_turn_is_refused_at_its_column_where_the_grammar_doesnt_take_it() {
    // Under another type word; 0, or past 2^32 − 1; on what the helix didn't generate;
    // of an element that isn't a sketch's curve or point; a curve's turn under `Vertex`, a
    // point's under `Face`; and a side named without its turn.
    for (text, column, says) in [
        (
            "p0000001.pad.Face(G turn1 s0000001.sketch.Edge.0a1b2c3d)",
            21,
            "a turn is a helix's: a pad's sources have none",
        ),
        (
            "x0000001.helix.Face(G turn0 s0000001.sketch.Edge.0a1b2c3d)",
            27,
            "without a leading zero",
        ),
        (
            "x0000001.helix.Face(G turn4294967296 s0000001.sketch.Edge.0a1b2c3d)",
            27,
            "a number past 4294967295",
        ),
        (
            "x0000001.helix.Face(G turn04 s0000001.sketch.Edge.0a1b2c3d)",
            27,
            "without a leading zero",
        ),
        (
            "x0000001.helix.Edge(M turn1 s0000001.sketch.Edge.0a1b2c3d)",
            23,
            "a turn is of what a helix generated",
        ),
        (
            "x0000001.helix.Face(G turn1 b0000001.box.Face1)",
            29,
            "a turn is of a sketch's curve or point",
        ),
        (
            "x0000001.helix.Face(G turn1 s0000001.sketch.Face1)",
            29,
            "a turn is of a sketch's curve or point",
        ),
        (
            "x0000001.helix.Vertex(G turn1 s0000001.sketch.Edge.0a1b2c3d)",
            25,
            "a turn names no vertex here: a curve's turn names the face it swept or the edge where the turn ends",
        ),
        (
            "x0000001.helix.Face(G turn1 s0000001.sketch.Vertex.0a1b2c3d)",
            23,
            "a turn names no face here: a point's turn names the edge it swept or the vertex where the turn ends",
        ),
        (
            "x0000001.helix.Face(G s0000001.sketch.Edge.0a1b2c3d)",
            23,
            "a helix names what it swept by its turn",
        ),
        (
            "x0000001.helix.Edge(G s0000001.sketch.Vertex.0a1b2c3d)",
            23,
            "a helix names what it swept by its turn",
        ),
        (
            "x0000001.helix.Edge(G s0000001.sketch.Vertex(U s0000001.sketch.Edge.0a1b2c3d))",
            23,
            "a helix names what it swept by its turn",
        ),
    ] {
        let error = Name::parse(text, &makers).unwrap_err();
        assert_eq!(error.column, column, "{text}: {error}");
        assert!(error.why.contains(says), "{text}: {}", error.why);
    }
}

#[test]
fn a_helixs_code_in_freecads_form_is_a_pipes_its_turn_written_as_silicos() {
    // FreeCAD 1.1.3's AdditiveHelix keeps no element map (ElementMapSize 0, the
    // implementer's probe on FreeCAD 1.1.3), so its op code is its operation's, a pipe's.
    assert_eq!(OpCode::Helix.code(), "PIP");
    assert_eq!(OpCode::HelixCut.code(), "PIP");
    let name = Name::parse(
        "x0000001.helix.Face(G turn4 s0000001.sketch.Edge.0a1b2c3d)",
        &makers,
    )
    .unwrap();
    let freecads = silico_core::naming::freecad::text(&name);
    assert!(freecads.contains("turn4 "), "{freecads}");
}
