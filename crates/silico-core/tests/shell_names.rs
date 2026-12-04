//! M6.10: a shell's names on the real kernel's histories (docs/ports/shell.md, §3), recorded
//! from OCCT 7.9.3 by silico-kernel's `tests/history_fixtures.rs`: a 20 mm cube, its top
//! (OCCT's Face6) removed, 2 inward and 2 outward with the arc join. Every name below is
//! written by hand from §3's rules: a kept element keeps its name (the shell bites its base,
//! N7); an offset face is generated from its face; the rim is the removed face, modified one
//! from one, so it keeps that face's name; a tube is generated from its edge and a ball from
//! its vertex; and an inside's edge no input element made is named by the faces it bounds
//! (from above, `U`).

use silico_core::document::FeatureId;
use silico_core::kernel::{ElementKind, History, Primitive};
use silico_core::naming::{ElementMap, OpCode};

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

/// The shell `hhhhhhhh`'s map of the 20 mm cube `aaaaaaaa`, from the recorded history `case`.
fn shelled(case: &str) -> ElementMap {
    let path = format!(
        "{}/tests/fixtures/histories/{case}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(json["op"], "ThickSolid");
    let history: History = serde_json::from_value(json["history"].clone()).unwrap();
    history.validate(1).unwrap();
    let cube = ElementMap::primitive(
        id("aaaaaaaa"),
        &Primitive::Box {
            dx: 20.0,
            dy: 20.0,
            dz: 20.0,
        },
    );
    ElementMap::operation(id("hhhhhhhh"), OpCode::Shell, &[&cube], &history)
}

/// Every name of `kind` the map holds, sorted.
fn named(map: &ElementMap, kind: ElementKind) -> Vec<String> {
    let mut names: Vec<String> = map
        .iter()
        .filter(|(element, _)| element.kind == kind)
        .flat_map(|(_, names)| names.iter().map(ToString::to_string))
        .collect();
    names.sort();
    names
}

/// The box's `kind` `n`: `aaaaaaaa.box.Face3`.
fn of_box(kind: &str, n: u32) -> String {
    format!("aaaaaaaa.box.{kind}{n}")
}

/// What the shell generated of the box's `kind` `n`, a `made`.
fn generated(made: &str, kind: &str, n: u32) -> String {
    format!("hhhhhhhh.shell.{made}(G {})", of_box(kind, n))
}

/// OCCT's box's top edges (z = 20, docs/ports/shell.md, §3) and top vertices, numbered as
/// `TopExp::MapShapes` finds them, the odd ones (the history's rim corners and its balls,
/// from the even ones, the bottom's, say so).
const TOP_EDGES: [u32; 4] = [2, 6, 10, 12];
const TOP_VERTICES: [u32; 4] = [1, 3, 5, 7];

#[test]
fn the_inward_cubes_faces_are_its_kept_faces_their_offsets_and_the_rim_named_as_the_top() {
    let map = shelled("shell-cube-inward");
    let mut want: Vec<String> = (1..=6).map(|n| of_box("Face", n)).collect();
    want.extend((1..=5).map(|n| generated("Face", "Face", n)));
    want.sort();
    // Eleven faces, each named once: the five kept, their five offsets, and the rim, which
    // is the top modified one from one, so its name is the top's.
    assert_eq!(named(&map, ElementKind::Face), want);
    assert_eq!(map.count(ElementKind::Face), 11);
    assert!(
        map.unstable().next().is_none(),
        "{:?}",
        map.unstable().collect::<Vec<_>>()
    );
}

#[test]
fn the_inward_cubes_edges_are_kept_generated_from_the_top_edges_or_named_by_their_faces() {
    let map = shelled("shell-cube-inward");
    let edges = named(&map, ElementKind::Edge);
    assert_eq!(map.count(ElementKind::Edge), 24);
    assert_eq!(edges.len(), 24);
    // The box's twelve, kept.
    for n in 1..=12 {
        assert!(edges.contains(&of_box("Edge", n)), "Edge{n}: {edges:?}");
    }
    // The rim's inner edges: each generated from a top edge.
    for n in TOP_EDGES {
        let rim = generated("Edge", "Edge", n);
        assert!(edges.contains(&rim), "{rim}: {edges:?}");
    }
    // The inside's vertical edges and its floor's edges, which no input element made: each
    // named by the two offset faces it bounds (N7's `U` form), so a fillet on one is named
    // from the faces whatever the thickness. The vertical edge at x = 18, y = 2 bounds the
    // offsets of the box's x = 20 side (Face2) and y = 0 side (Face3).
    let inside: Vec<&String> = edges
        .iter()
        .filter(|name| name.starts_with("hhhhhhhh.shell.Edge(U "))
        .collect();
    assert_eq!(inside.len(), 8, "{edges:?}");
    let corner = format!(
        "hhhhhhhh.shell.Edge(U {}, {})",
        generated("Face", "Face", 2),
        generated("Face", "Face", 3)
    );
    assert!(edges.contains(&corner), "{corner}: {edges:?}");
    let floor = format!(
        "hhhhhhhh.shell.Edge(U {}, {})",
        generated("Face", "Face", 3),
        generated("Face", "Face", 5)
    );
    assert!(edges.contains(&floor), "{floor}: {edges:?}");
    assert!(map.unstable().next().is_none());
}

#[test]
fn the_inward_cubes_vertices_are_kept_generated_from_the_top_corners_or_named_from_above() {
    let map = shelled("shell-cube-inward");
    let vertices = named(&map, ElementKind::Vertex);
    assert_eq!(map.count(ElementKind::Vertex), 16);
    assert_eq!(vertices.len(), 16);
    for n in 1..=8 {
        assert!(vertices.contains(&of_box("Vertex", n)), "Vertex{n}");
    }
    for n in TOP_VERTICES {
        let corner = generated("Vertex", "Vertex", n);
        assert!(vertices.contains(&corner), "{corner}: {vertices:?}");
    }
    // The floor's four inside corners, from the edges above them.
    let above = vertices
        .iter()
        .filter(|name| name.starts_with("hhhhhhhh.shell.Vertex(U "))
        .count();
    assert_eq!(above, 4, "{vertices:?}");
    assert!(map.unstable().next().is_none());
}

#[test]
fn the_outward_arc_cubes_tubes_and_balls_are_generated_from_their_edges_and_vertices() {
    // Outward with the arc join (§3): 23 faces, the five kept, their five offsets (now the
    // outside), eight quarter tubes from the eight edges that aren't the top's, four eighth
    // balls from the bottom corners, and the rim.
    let map = shelled("shell-cube-outward-arc");
    let faces = named(&map, ElementKind::Face);
    assert_eq!(map.count(ElementKind::Face), 23);
    let mut want: Vec<String> = (1..=6).map(|n| of_box("Face", n)).collect();
    want.extend((1..=5).map(|n| generated("Face", "Face", n)));
    want.extend(
        (1..=12)
            .filter(|n| !TOP_EDGES.contains(n))
            .map(|n| generated("Face", "Edge", n)),
    );
    want.extend(
        (1..=8)
            .filter(|n| !TOP_VERTICES.contains(n))
            .map(|n| generated("Face", "Vertex", n)),
    );
    want.sort();
    assert_eq!(faces, want);
    assert!(
        map.unstable().next().is_none(),
        "{:?}",
        map.unstable().collect::<Vec<_>>()
    );
}
