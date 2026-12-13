//! M6.L3 on the fake kernel: a loft's rebuild (docs/ports/loft.md, section 7). Its sections
//! read from their sketches on their planes as placed, each refusal the rebuild makes before
//! the kernel with its code, parameter, and elements, the loft it asks of the kernel, its fuse
//! or cut, and its names (section 3). The fake lofts each span as a frustum between its
//! sections' areas, exact for like sections square to their centres' line, so its volumes
//! are worked by hand.

use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{ElementKind, Op};
use silico_core::recompute::{Model, Recompute};
use silico_protocol::LoftSection;

use super::pattern_docs::{failure, map, names, summary, with};
use super::sweeps::{circles, polygon, rectangle};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// A construction plane `id` `distance` from xy.
fn offset(id: &str, distance: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "xy", "distance": {distance}}}, "reversed": false}}"#
    )
}

/// `sketch` (drawn on xy by the helpers) moved onto plane feature `plane`, its x along +x,
/// its normal reversed where `reversed`.
fn on(sketch: String, plane: &str, reversed: bool) -> String {
    sketch.replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{plane}", "x": "+x", "reversed": {reversed}}}"#),
    )
}

/// A square of side `side` centred on its sketch's origin.
fn square(id: &str, side: f64) -> String {
    rectangle(id, "xy", [-side / 2.0, -side / 2.0], side, side)
}

/// A loft's (or loft cut's) text.
fn loft(
    kind: &str,
    id: &str,
    base: Option<&str>,
    sections: &[&str],
    ruled: bool,
    closed: bool,
) -> String {
    let base = base.map_or(String::new(), |base| format!(r#""base": "{base}", "#));
    let sections: Vec<String> = sections.iter().map(|s| format!(r#""{s}""#)).collect();
    format!(
        r#"{{"id": "{id}", "type": "{kind}", "v": 1, "name": "Loft", {base}"sections": [{}], "ruled": {ruled}, "closed": {closed}}}"#,
        sections.join(", ")
    )
}

/// Square `s0000001` of side 10 on xy and `s0000002` of side 20 on a plane 30 above it.
fn two_squares() -> Vec<String> {
    vec![
        square("s0000001", 10.0),
        offset("w0000001", 30.0),
        on(square("s0000002", 20.0), "w0000001", false),
    ]
}

/// The lofts the kernel was sent: each section's kind (a face or a point), ruled, closed.
fn lofts(kernel: &FakeKernel) -> Vec<(Vec<bool>, bool, bool)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Loft {
                sections,
                ruled,
                closed,
            } => Some((
                sections.iter().map(LoftSection::is_point).collect(),
                ruled,
                closed,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn squares_10_and_20_30_apart_loft_to_7000_and_every_element_is_named_from_the_sketches() {
    // A frustum: 30/3 (100 + 400 + 200) = 7,000.
    let engine = engine();
    let features = with(
        two_squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        )],
    );
    let model = published(&engine, &features);
    let volume = summary(&model, "k0000001").volume;
    assert!((volume - 7000.0).abs() < 1e-9, "{volume}");
    assert_eq!(
        lofts(engine.kernel()),
        vec![(vec![false, false], true, false)]
    );
    let named = names(&map(&model, "k0000001"));
    // 6 faces, 12 edges, 8 vertices, every one named from the sketches, none by number.
    for (kind, count) in [
        (ElementKind::Face, 6),
        (ElementKind::Edge, 12),
        (ElementKind::Vertex, 8),
    ] {
        assert_eq!(
            named.iter().filter(|(k, _)| *k == kind).count(),
            count,
            "{kind:?}: {named:#?}"
        );
    }
    let lofted = map(&model, "k0000001");
    let unstable: Vec<String> = lofted
        .iter()
        .flat_map(|(_, names)| names.iter())
        .filter(|n| lofted.is_unstable(n))
        .map(ToString::to_string)
        .collect();
    assert!(unstable.is_empty(), "{unstable:#?}");
    // Each wall by its side on each square, as section 3's table has it: the squares' sides
    // are na000001..na000004, the first from the first corner.
    for side in 1..=4 {
        let wall = format!(
            "k0000001.loft.Face(G s0000001.sketch.Edge.na00000{side}, G s0000002.sketch.Edge.na00000{side})"
        );
        assert!(
            named.contains(&(ElementKind::Face, wall.clone())),
            "{wall}: {named:#?}"
        );
    }
    // Each side edge by its two corners, each vertex by its corner, the ends as a pad's.
    for corner in 1..=4 {
        let side = format!(
            "k0000001.loft.Edge(G s0000001.sketch.Vertex.pa00000{corner}, G s0000002.sketch.Vertex.pa00000{corner})"
        );
        assert!(
            named.contains(&(ElementKind::Edge, side.clone())),
            "{side}: {named:#?}"
        );
        for s in ["s0000001", "s0000002"] {
            let vertex = format!("k0000001.loft.Vertex(G {s}.sketch.Vertex.pa00000{corner})");
            assert!(
                named.contains(&(ElementKind::Vertex, vertex.clone())),
                "{vertex}: {named:#?}"
            );
        }
    }
    for face in [
        "k0000001.loft.Face(M s0000001.sketch.Face1)",
        "k0000001.loft.Face(G s0000002.sketch.Face1)",
    ] {
        assert!(
            named.contains(&(ElementKind::Face, face.to_owned())),
            "{face}: {named:#?}"
        );
    }
}

#[test]
fn a_point_section_between_two_others_is_refused_naming_it() {
    let engine = engine();
    let point = r#"{"id": "s0000003", "type": "sketch", "v": 1, "name": "Apex", "plane": "xy", "points": [{"id": "pp000001", "x": 0, "y": 0, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []}"#;
    let features = with(
        two_squares(),
        &[
            offset("w0000002", 15.0),
            on(point.to_owned(), "w0000002", false),
            loft(
                "loft",
                "k0000001",
                None,
                &["s0000001", "s0000003", "s0000002"],
                true,
                false,
            ),
        ],
    );
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.1"));
    assert_eq!(error.elements(), ["pp000001"]);
    assert!(
        error.message().contains("is one point, pp000001"),
        "{}",
        error.message()
    );
    assert!(lofts(engine.kernel()).is_empty());
}

#[test]
fn a_square_lofted_to_a_point_above_it_is_a_pyramid_its_apex_named_by_its_point() {
    // 10 × 10 to a point 15 above: 100 × 15 / 3 = 500.
    let engine = engine();
    let point = r#"{"id": "s0000003", "type": "sketch", "v": 1, "name": "Apex", "plane": "xy", "points": [{"id": "pp000001", "x": 0, "y": 0, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []}"#;
    let features = vec![
        square("s0000001", 10.0),
        offset("w0000002", 15.0),
        on(point.to_owned(), "w0000002", false),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000003"],
            true,
            false,
        ),
    ];
    let model = published(&engine, &features);
    let volume = summary(&model, "k0000001").volume;
    assert!((volume - 500.0).abs() < 1e-9, "{volume}");
    assert_eq!(
        lofts(engine.kernel()),
        vec![(vec![false, true], true, false)]
    );
    let named = names(&map(&model, "k0000001"));
    let apex = "k0000001.loft.Vertex(G s0000003.sketch.Vertex.pp000001)".to_owned();
    assert!(named.contains(&(ElementKind::Vertex, apex)), "{named:#?}");
}

#[test]
fn sections_that_double_back_are_refused_naming_the_section_they_turn_at() {
    // L18: squares at 0, 20, then 10: both of the second's neighbours lie below it.
    for (third, refused) in [(10.0, true), (19.5, true), (20.5, false)] {
        for ruled in [true, false] {
            let engine = engine();
            let features = vec![
                square("s0000001", 10.0),
                offset("w0000001", 20.0),
                on(square("s0000002", 10.0), "w0000001", false),
                offset("w0000002", third),
                on(square("s0000003", 10.0), "w0000002", false),
                loft(
                    "loft",
                    "k0000001",
                    None,
                    &["s0000001", "s0000002", "s0000003"],
                    ruled,
                    false,
                ),
            ];
            let model = published(&engine, &features);
            if refused {
                let error = failure(&model, "k0000001");
                assert_eq!(error.code(), ErrorCode::InvalidInput, "{third} {ruled}");
                assert_eq!(error.parameter(), Some("sections.1"), "{third} {ruled}");
                assert!(error.elements().is_empty());
                assert!(
                    error.message().contains("double back"),
                    "{}",
                    error.message()
                );
            } else {
                let volume = summary(&model, "k0000001").volume;
                assert!((volume - 2050.0).abs() < 1e-9, "{volume}");
            }
        }
    }
}

#[test]
fn two_consecutive_sections_on_one_plane_are_refused() {
    let engine = engine();
    let features = vec![
        square("s0000001", 10.0),
        rectangle("s0000002", "xy", [20.0, 20.0], 10.0, 10.0),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        ),
    ];
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.1"));
    assert!(
        error.message().contains("lie on one plane"),
        "{}",
        error.message()
    );
}

#[test]
fn sections_of_different_hole_counts_are_refused_with_the_counts() {
    let engine = engine();
    let ring = circles("s0000002", "xy", &[([0.0, 0.0], 10.0), ([0.0, 0.0], 3.0)]);
    let features = vec![
        square("s0000001", 10.0),
        offset("w0000001", 30.0),
        on(ring, "w0000001", false),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        ),
    ];
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.1"));
    assert_eq!(
        error.message(),
        "loft k0000001's sections don't match: s0000001 has none and s0000002 has 1 hole, and a loft joins each section's holes to the next's"
    );
}

#[test]
fn a_section_of_two_regions_or_none_is_refused_naming_it() {
    // Two squares apart: two regions.
    let first = engine();
    let two = super::sweeps::rectangles(
        "s0000002",
        "xy",
        &[[-5.0, -5.0, 0.0, 0.0], [2.0, 2.0, 6.0, 6.0]],
    );
    let features = vec![
        square("s0000001", 10.0),
        offset("w0000001", 30.0),
        on(two, "w0000001", false),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        ),
    ];
    let error = failure(&published(&first, &features), "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.1"));
    assert!(
        error.message().contains("makes 2 separate regions"),
        "{}",
        error.message()
    );
    assert_eq!(error.elements().len(), 8);
    // An open polyline: no profile, in the profile's words.
    let fresh = engine();
    let open = polygon("s0000002", "xy", &[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]]).replace(
        r#", {"id": "na000003", "from": "pa000003", "to": "pa000001", "construction": false}"#,
        "",
    );
    let features = vec![
        square("s0000001", 10.0),
        offset("w0000001", 30.0),
        on(open, "w0000001", false),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        ),
    ];
    let error = failure(&published(&fresh, &features), "k0000001");
    assert_eq!(error.parameter(), Some("sections.1"));
    assert!(
        error.message().starts_with(
            "loft k0000001 lofts sketch s0000002 as section 1, which makes no profile"
        ),
        "{}",
        error.message()
    );
}

#[test]
fn a_loft_with_a_base_fuses_with_it_and_a_loft_cut_cuts_from_it() {
    // A 40 × 40 × 40 block from (−20, −20, −5), the frustum inside it: the fake's booleans
    // add and take volumes as they come, 64,000 ± 7,000.
    for (kind, op, volume) in [
        ("loft", silico_protocol::BooleanOp::Fuse, 71000.0),
        ("loft_cut", silico_protocol::BooleanOp::Cut, 57000.0),
    ] {
        let engine = engine();
        let features = with(
            vec![super::sweeps::box_at(
                "b0000001",
                [-20.0, -20.0, -5.0],
                40.0,
                40.0,
                40.0,
            )],
            &with(
                two_squares(),
                &[loft(
                    kind,
                    "k0000001",
                    Some("b0000001"),
                    &["s0000001", "s0000002"],
                    true,
                    false,
                )],
            ),
        );
        let model = published(&engine, &features);
        let built = summary(&model, "k0000001").volume;
        assert!((built - volume).abs() < 1e-6, "{kind}: {built}");
        let booleans: Vec<silico_protocol::BooleanOp> = engine
            .kernel()
            .calls()
            .into_iter()
            .filter_map(|call| match call.op {
                Op::Boolean { op, .. } => Some(op),
                _ => None,
            })
            .collect();
        assert_eq!(booleans, vec![op], "{kind}");
        // Its solid named from the base's and the loft's: the loft's walls keep their names.
        let named = names(&map(&model, "k0000001"));
        let word = kind;
        let wall = format!(
            "k0000001.{word}.Face(G s0000001.sketch.Edge.na000001, G s0000002.sketch.Edge.na000001)"
        );
        assert!(named.iter().any(|(_, n)| n == &wall), "{wall}: {named:#?}");
    }
}

#[test]
fn each_rebuild_of_a_loft_names_it_alike() {
    let features = with(
        two_squares(),
        &[loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            false,
            false,
        )],
    );
    let first = names(&map(&published(&engine(), &features), "k0000001"));
    let second = names(&map(&published(&engine(), &features), "k0000001"));
    assert_eq!(first, second);
}

#[test]
fn a_square_lofted_to_a_circle_names_its_five_walls_by_the_curves_they_join_and_the_two_alike_by_their_causes()
 {
    // L6: the square of side 10 on xy (its corners pa000001 (−5, −5) to pa000004 (−5, 5)
    // counter-clockwise, its side na000002 at x = 5), the circle r 5 20 above. The circle's
    // vertex at angle 0 cuts the square's side na000002 at (5, 0); the square's corners cut
    // the circle at 45°, 135°, 225°, and 315°: five columns, five walls.
    let engine = engine();
    let features = vec![
        square("s0000001", 10.0),
        offset("w0000001", 20.0),
        on(
            circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
            "w0000001",
            false,
        ),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        ),
    ];
    let model = published(&engine, &features);
    let lofted = map(&model, "k0000001");
    let named = names(&lofted);
    let has = |kind: ElementKind, name: &str| {
        assert!(
            named.contains(&(kind, name.to_owned())),
            "{name}: {named:#?}"
        );
    };
    let circle_vertex = "s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";
    // Three walls by a side and the circle alone; the cut side's two by their causes too:
    // the one from the corner (5, −5), and the one from the circle's vertex.
    for side in ["na000001", "na000003", "na000004"] {
        has(
            ElementKind::Face,
            &format!(
                "k0000001.loft.Face(G s0000001.sketch.Edge.{side}, G s0000002.sketch.Edge.ca000001)"
            ),
        );
    }
    has(
        ElementKind::Face,
        "k0000001.loft.Face(G s0000001.sketch.Vertex.pa000002, G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001)",
    );
    has(
        ElementKind::Face,
        &format!(
            "k0000001.loft.Face(G {circle_vertex}, G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001)"
        ),
    );
    // Each corner's side edge to the circle, and the circle's vertex's to the cut side.
    for corner in 1..=4 {
        has(
            ElementKind::Edge,
            &format!(
                "k0000001.loft.Edge(G s0000001.sketch.Vertex.pa00000{corner}, G s0000002.sketch.Edge.ca000001)"
            ),
        );
        // The circle cut where the corner's ray meets it.
        has(
            ElementKind::Vertex,
            &format!(
                "k0000001.loft.Vertex(G s0000001.sketch.Vertex.pa00000{corner}, G s0000002.sketch.Edge.ca000001)"
            ),
        );
    }
    has(
        ElementKind::Edge,
        &format!("k0000001.loft.Edge(G {circle_vertex}, G s0000001.sketch.Edge.na000002)"),
    );
    // The square cut at (5, 0), and the circle's own vertex.
    has(
        ElementKind::Vertex,
        &format!("k0000001.loft.Vertex(G {circle_vertex}, G s0000001.sketch.Edge.na000002)"),
    );
    has(
        ElementKind::Vertex,
        &format!("k0000001.loft.Vertex(G {circle_vertex})"),
    );
    // 7 faces, 15 edges, 10 vertices, each named once, none by its number.
    for (kind, count) in [
        (ElementKind::Face, 7),
        (ElementKind::Edge, 15),
        (ElementKind::Vertex, 10),
    ] {
        assert_eq!(
            named.iter().filter(|(k, _)| *k == kind).count(),
            count,
            "{kind:?}: {named:#?}"
        );
    }
    let unstable: Vec<String> = lofted
        .iter()
        .flat_map(|(_, names)| names.iter())
        .filter(|n| lofted.is_unstable(n))
        .map(ToString::to_string)
        .collect();
    assert!(unstable.is_empty(), "{unstable:#?}");
}
