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

use super::pattern_docs::{FIVE, direction, failure, linear_as, map, names, summary, with};
use super::sweeps::{circles, pad, polygon, rectangle};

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
    // Three walls by a side and the circle alone; the cut side's two by the causes of the
    // two columns each lies between too, walked counter-clockwise about the loft's
    // direction, +Z: from the corner (5, −5) to the circle's vertex, and from
    // the circle's vertex to the corner (5, 5).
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
        &format!(
            "k0000001.loft.Face(G s0000001.sketch.Vertex.pa000002, G {circle_vertex}, G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001)"
        ),
    );
    has(
        ElementKind::Face,
        &format!(
            "k0000001.loft.Face(G {circle_vertex}, G s0000001.sketch.Vertex.pa000003, G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001)"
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

/// The square on xz of side 10 centred on its sketch's origin, the model's origin.
fn upright(id: &str) -> String {
    rectangle(id, "xz", [-5.0, -5.0], 10.0, 10.0)
}

/// Loft `k0000001` of `sections`, ruled.
fn ruled(sections: &[&str], closed: bool) -> String {
    loft("loft", "k0000001", None, sections, true, closed)
}

/// The refusal of `features`'s loft, made before any loft reached the kernel: its code,
/// parameter, elements, and words.
fn refusal(features: Vec<String>) -> (ErrorCode, Option<String>, Vec<String>, String) {
    let engine = engine();
    let model = published(&engine, &features);
    assert!(lofts(engine.kernel()).is_empty());
    let error = failure(&model, "k0000001");
    (
        error.code(),
        error.parameter().map(str::to_owned),
        error.elements().to_vec(),
        error.message().to_owned(),
    )
}

#[test]
fn sections_centred_alike_or_whose_plane_holds_the_direction_are_refused_before_the_kernel() {
    // L11b: squares centred alike on xy and xz.
    assert_eq!(
        refusal(vec![
            square("s0000001", 10.0),
            upright("s0000002"),
            ruled(&["s0000001", "s0000002"], false),
        ]),
        (
            ErrorCode::InvalidInput,
            Some("sections.1".to_owned()),
            vec![],
            "loft k0000001: section 1 is centred where the section before it is".to_owned()
        )
    );
    // The square on xz 30 along X: the direction (30, 0, 0) lies in both planes.
    assert_eq!(
        refusal(vec![
            square("s0000001", 10.0),
            rectangle("s0000002", "xz", [25.0, -5.0], 10.0, 10.0),
            ruled(&["s0000001", "s0000002"], false),
        ]),
        (
            ErrorCode::InvalidInput,
            Some("sections.0".to_owned()),
            vec![],
            "loft k0000001: section 0's plane holds the loft's direction from the section beside it"
                .to_owned()
        )
    );
    // A closed ring whose last section, on xz, is centred where its first is.
    assert_eq!(
        refusal(vec![
            square("s0000001", 10.0),
            offset("w0000001", 20.0),
            on(square("s0000002", 10.0), "w0000001", false),
            upright("s0000003"),
            ruled(&["s0000001", "s0000002", "s0000003"], true),
        ]),
        (
            ErrorCode::InvalidInput,
            Some("sections.0".to_owned()),
            vec![],
            "loft k0000001's sections 2 and 0, sketches s0000003 and s0000001, are centred alike: a closed loft joins its last section to its first, and has no direction between them"
                .to_owned()
        )
    );
}

#[test]
fn a_closed_rings_last_and_first_holes_centred_alike_are_refused_before_the_kernel() {
    // Review, M6.L3: the closing pair's holes are judged as its outer loops are. A disc of
    // radius 10 centred (5, 0) in its sketch, with a bore of radius 1 at the sketch's
    // origin, on xz and on yz: their outer loops are centred at (5, 0, 0) and (0, 5, 0),
    // apart, but both bores at the model's origin. FreeCAD's guard is each wire's loft's,
    // its holes' too (#5855), which a closing span between them would meet.
    let disc = |id: &str, plane: &str| circles(id, plane, &[([5.0, 0.0], 10.0), ([0.0, 0.0], 1.0)]);
    assert_eq!(
        refusal(vec![
            disc("s0000001", "xz"),
            offset("w0000001", 30.0),
            on(
                circles("s0000002", "xy", &[([0.0, 0.0], 10.0), ([0.0, 0.0], 1.0)]),
                "w0000001",
                false
            ),
            disc("s0000003", "yz"),
            ruled(&["s0000001", "s0000002", "s0000003"], true),
        ]),
        (
            ErrorCode::InvalidInput,
            Some("sections.0".to_owned()),
            vec![],
            "loft k0000001's sections 2 and 0, sketches s0000003 and s0000001, have their holes centred alike: a closed loft joins its last section's hole to its first's, and has no direction between them"
                .to_owned()
        )
    );
}

#[test]
fn a_closed_ring_whose_holes_share_their_sketch_place_on_three_planes_is_lofted() {
    // Review, M6.L3: the closing pair's holes are judged where they're placed, each on its
    // own plane. Three spokes about z, at 0°, 120°, and −120° from xz, each a disc of radius
    // 5 with a bore of radius 1, both centred 20 out along the spoke (each sketch's
    // (20, 0)): the bores' centres are 20 apart around the ring, never alike.
    let spoke = |plane: &str, angle: f64, sketch: &str| {
        let x = if libm::cos(angle.to_radians()) > 0.0 {
            "+x"
        } else {
            "-x"
        };
        vec![
            format!(
                r#"{{"id": "{plane}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "angle", "from": "xz", "hinge": "z", "angle": {angle}}}, "reversed": false}}"#
            ),
            circles(sketch, "xy", &[([20.0, 0.0], 5.0), ([20.0, 0.0], 1.0)]).replace(
                r#""plane": "xy""#,
                &format!(r#""plane": {{"feature": "{plane}", "x": "{x}", "reversed": false}}"#),
            ),
        ]
    };
    let mut features = spoke("w0000001", 0.0, "s0000001");
    features.extend(spoke("w0000002", 120.0, "s0000002"));
    features.extend(spoke("w0000003", -120.0, "s0000003"));
    features.push(ruled(&["s0000001", "s0000002", "s0000003"], true));
    assert_eq!(lofts_sent_by(&features).len(), 1);
}

/// The lofts a fresh fake kernel is sent rebuilding `features`.
fn lofts_sent_by(features: &[String]) -> Vec<(Vec<bool>, bool, bool)> {
    let engine = engine();
    let _ = published(&engine, features);
    lofts(engine.kernel())
}

#[test]
fn a_section_of_two_holes_is_refused_naming_them() {
    let two = circles(
        "s0000002",
        "xy",
        &[([0.0, 0.0], 10.0), ([-4.0, 0.0], 2.0), ([4.0, 0.0], 2.0)],
    );
    let features = vec![
        square("s0000001", 10.0),
        offset("w0000001", 30.0),
        on(two, "w0000001", false),
        ruled(&["s0000001", "s0000002"], false),
    ];
    assert_eq!(
        refusal(features),
        (
            ErrorCode::InvalidInput,
            Some("sections.1".to_owned()),
            vec!["ca000002".to_owned(), "ca000003".to_owned()],
            "loft k0000001's section 1, sketch s0000002, has 2 holes, and a loft joins at most one hole through its sections"
                .to_owned()
        )
    );
}

/// A regular `n`-gon of circumradius 100 about its sketch's origin, its first corner at
/// `turn` of a step past +x, each coordinate to the nanometre.
fn ngon(id: &str, n: usize, turn: f64) -> String {
    let corners: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let a = (k as f64 + turn) * std::f64::consts::TAU / n as f64;
            [100.0 * libm::cos(a), 100.0 * libm::sin(a)].map(|c| (c * 1e6).round() / 1e6 + 0.0)
        })
        .collect();
    let points: Vec<String> = corners
        .iter()
        .enumerate()
        .map(|(i, [x, y])| {
            format!(
                r#"{{"id": "pa{:06}", "x": {x}, "y": {y}, "construction": false}}"#,
                i + 1
            )
        })
        .collect();
    let lines: Vec<String> = (0..n)
        .map(|i| {
            format!(
                r#"{{"id": "na{:06}", "from": "pa{:06}", "to": "pa{:06}", "construction": false}}"#,
                i + 1,
                i + 1,
                (i + 1) % n + 1
            )
        })
        .collect();
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Sketch", "plane": "xy", "points": [{}], "lines": [{}], "circles": [], "arcs": [], "constraints": []}}"#,
        points.join(", "),
        lines.join(", ")
    )
}

#[test]
fn sections_cut_past_ten_thousand_edges_in_all_are_refused_as_a_whole() {
    // Regular 500-, 499-, 498-, 497-, and 496-gons 10 apart, each with a corner at +x: like
    // loops of unlike counts are cut where each other's corners fall, so every section into
    // one edge for each direction any corner lies in (the union of the k/n turns, 2,482),
    // five times over: past 10,000. The matching stops counting at the first column past
    // the cap, so it reports 2,001 columns of five sections, 10,005. The first four alone,
    // under 2,000 directions four times over, are lofted.
    let directions = |counts: &[usize]| {
        let mut turns: Vec<(usize, usize)> = counts
            .iter()
            .flat_map(|&n| {
                (0..n).map(move |k| {
                    let g = gcd(k, n);
                    (k / g, n / g)
                })
            })
            .collect();
        turns.sort_unstable();
        turns.dedup();
        turns.len()
    };
    for (counts, refused) in [
        (&[500, 499, 498, 497, 496][..], true),
        (&[500, 499, 498, 497][..], false),
    ] {
        let mut features = Vec::new();
        let mut ids = Vec::new();
        for (k, &n) in counts.iter().enumerate() {
            let sketch = format!("s000000{}", k + 1);
            if k == 0 {
                features.push(ngon(&sketch, n, 0.0));
            } else {
                let plane = format!("w000000{}", k + 1);
                features.push(offset(&plane, 10.0 * k as f64));
                features.push(on(ngon(&sketch, n, 0.0), &plane, false));
            }
            ids.push(sketch);
        }
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        features.push(ruled(&ids, false));
        let edges = directions(counts) * counts.len();
        if refused {
            assert_eq!(edges, 12_410);
            assert_eq!(
                refusal(features),
                (
                    ErrorCode::InvalidInput,
                    Some("sections".to_owned()),
                    vec![],
                    "loft k0000001: the sections cut where each other's vertices fall would have at least 10005 edges in all; a loft takes at most 10000"
                        .to_owned()
                )
            );
        } else {
            assert!(edges < 10_000, "{edges}");
            assert_eq!(lofts_sent_by(&features), [(vec![false; 4], true, false)]);
        }
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[test]
fn an_open_lofts_first_and_last_sections_on_one_plane_are_lofted() {
    // Squares 10 on xy centred (−20, 0) and (20, 0), and between them a square on yz, its
    // sketch's (5, 5) to (15, 15), at (0, 5..15, 5..15): no two consecutive sections on one
    // plane, and the middle one's neighbours on either side of x = 0. Open, the last isn't
    // joined to the first, so their sharing xy refuses nothing.
    let features = vec![
        rectangle("s0000001", "xy", [-25.0, -5.0], 10.0, 10.0),
        rectangle("s0000002", "yz", [5.0, 5.0], 10.0, 10.0),
        rectangle("s0000003", "xy", [15.0, -5.0], 10.0, 10.0),
        ruled(&["s0000001", "s0000002", "s0000003"], false),
    ];
    assert_eq!(lofts_sent_by(&features), [(vec![false; 3], true, false)]);
}

#[test]
fn a_section_meeting_the_plane_before_it_along_one_side_is_lofted() {
    // A square 10 on xy centred (0, −20), then a square on xz from z 0 to 10: the second's
    // reach from xy is 0 at its lowest side and 10 at its highest, so it meets that plane
    // but doesn't lie on it.
    let features = vec![
        rectangle("s0000001", "xy", [-5.0, -25.0], 10.0, 10.0),
        rectangle("s0000002", "xz", [-5.0, 0.0], 10.0, 10.0),
        ruled(&["s0000001", "s0000002"], false),
    ];
    assert_eq!(lofts_sent_by(&features), [(vec![false; 2], true, false)]);
}

#[test]
fn a_neighbour_the_merge_distance_past_a_sections_plane_isnt_past_it_and_one_further_is() {
    // L18 at its bound: a square 10 on xy centred (0, −20) (s0000002) between a square on
    // xz from z d to 10 (s0000001; its reach from xy d, as xz places its sketch's y at z
    // exactly) and a square 20 above xy (s0000003); and below, mirrored, from z −10 to −d,
    // the other 20 below. A neighbour the merge distance, 1e-7, past the middle's plane at
    // its nearest isn't wholly past it, so the loft runs through; one the next f64
    // further is, and with the other neighbour on its side the loft is refused, naming the
    // middle section. Either way round.
    let bound: f64 = 1e-7;
    let past = f64::from_bits(bound.to_bits() + 1);
    for side in [1.0, -1.0] {
        for (d, refused) in [(bound, false), (past, true)] {
            let (low, high) = if side > 0.0 { (d, 10.0) } else { (-10.0, -d) };
            let features = vec![
                polygon(
                    "s0000001",
                    "xz",
                    &[[-5.0, low], [5.0, low], [5.0, high], [-5.0, high]],
                ),
                rectangle("s0000002", "xy", [-5.0, -25.0], 10.0, 10.0),
                offset("w0000003", 20.0 * side),
                on(
                    rectangle("s0000003", "xy", [-5.0, -25.0], 10.0, 10.0),
                    "w0000003",
                    false,
                ),
            ];
            for order in [
                ["s0000001", "s0000002", "s0000003"],
                ["s0000003", "s0000002", "s0000001"],
            ] {
                let what = format!("{side} {d:e} {order:?}");
                let mut features = features.clone();
                features.push(ruled(&order, false));
                if refused {
                    let (code, parameter, elements, message) = refusal(features);
                    assert_eq!(code, ErrorCode::InvalidInput, "{what}");
                    assert_eq!(parameter.as_deref(), Some("sections.1"), "{what}");
                    assert!(elements.is_empty(), "{what}");
                    assert!(message.contains("double back"), "{what}: {message}");
                } else {
                    assert_eq!(
                        lofts_sent_by(&features),
                        [(vec![false; 3], true, false)],
                        "{what}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_pattern_of_a_loft_and_a_pad_on_it_names_the_pads_copies_from_the_pads_own_steps() {
    // The frustum of squares 10 and 20 30 apart (k0000001), a square 10 (s0000003, corners
    // pa000001.. and sides na000001..) on its top padded 5 (p0000001), and both copied once
    // 50 along x. The pattern's steps take each original's in turn: the loft's two faces
    // steps and its loft, then the pad's faces and sweep. So the pad's copy is named from
    // the pad's own steps (N10): each element of it the base never meets, its top, its
    // sides, their edges, and the top's corners, the pad's name (the top and what's above
    // the sketch generated, G) wrapped once as copy 1, C1; and the loft's walls likewise.
    let copies = r#"{"type": "features", "features": ["k0000001", "p0000001"]}"#;
    let features = with(
        two_squares(),
        &[
            loft(
                "loft",
                "k0000001",
                None,
                &["s0000001", "s0000002"],
                true,
                false,
            ),
            on(square("s0000003", 10.0), "w0000001", false),
            pad("p0000001", Some("k0000001"), "s0000003", FIVE),
            linear_as(
                "t0000001",
                "p0000001",
                copies,
                &[direction("x", "spacing", "50", 2)],
                "[]",
            ),
        ],
    );
    let model = published(&engine(), &features);
    let named: std::collections::BTreeSet<String> = names(&map(&model, "t0000001"))
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    let copy = |kind: &str, of: &str| format!("t0000001.linear_pattern.{kind}(C1 {of})");
    let mut expected = vec![copy("Face", "p0000001.pad.Face(G s0000003.sketch.Face1)")];
    for k in 1..=4 {
        let side = format!("s0000003.sketch.Edge.na00000{k}");
        let corner = format!("s0000003.sketch.Vertex.pa00000{k}");
        expected.push(copy("Face", &format!("p0000001.pad.Face(G {side})")));
        expected.push(copy("Edge", &format!("p0000001.pad.Edge(G {side})")));
        expected.push(copy("Edge", &format!("p0000001.pad.Edge(G {corner})")));
        expected.push(copy("Vertex", &format!("p0000001.pad.Vertex(G {corner})")));
        expected.push(copy(
            "Face",
            &format!(
                "k0000001.loft.Face(G s0000001.sketch.Edge.na00000{k}, G s0000002.sketch.Edge.na00000{k})"
            ),
        ));
    }
    for name in &expected {
        assert!(named.contains(name), "no {name}: {named:#?}");
    }
    for name in named.iter().filter(|n| n.contains("(C1 p0000001.pad.")) {
        assert!(name.contains(" s0000003.sketch."), "{name}");
    }
}

/// A construction plane `id` `d` along x from yz.
fn offset_yz(id: &str, d: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "yz", "distance": {d}}}, "reversed": false}}"#
    )
}

/// A sketch `id` on xy of one point, `pp000001`, at `at`.
fn apex(id: &str, at: [f64; 2]) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Apex", "plane": "xy", "points": [{{"id": "pp000001", "x": {}, "y": {}, "construction": false}}], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#,
        at[0], at[1]
    )
}

#[test]
fn a_closed_rings_last_and_first_on_one_plane_are_refused_as_one_plane() {
    // A closed ring of four squares 10: on xy at the origin, upright on planes 20 and 40
    // along x (their sketches' x along +y, so each spans y −5 to 5 and z 15 to 25), and on
    // xy again centred (60, 0). Every pair but the closing one lies across space; the last
    // and the first both lie on xy, so the ring is refused at its first section, naming
    // the two, before the kernel (docs/ports/loft.md, section 7's table).
    let engine = engine();
    let upright = |id: &str, plane: &str| {
        rectangle(id, "xy", [-5.0, 15.0], 10.0, 10.0).replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "{plane}", "x": "+y", "reversed": false}}"#),
        )
    };
    let features = vec![
        square("s0000001", 10.0),
        offset_yz("w0000001", 20.0),
        upright("s0000002", "w0000001"),
        offset_yz("w0000002", 40.0),
        upright("s0000003", "w0000002"),
        rectangle("s0000004", "xy", [55.0, -5.0], 10.0, 10.0),
        loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002", "s0000003", "s0000004"],
            true,
            true,
        ),
    ];
    let error = failure(&published(&engine, &features), "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.0"));
    assert!(error.elements().is_empty(), "{error:?}");
    assert_eq!(
        error.message(),
        "loft k0000001's sections 3 and 0, sketches s0000004 and s0000001, lie on one plane: a loft joins sections across the space between them"
    );
    assert!(lofts(engine.kernel()).is_empty());
}

#[test]
fn a_point_first_on_the_next_sections_plane_or_within_1e7_of_it_is_refused_as_one_plane() {
    // A point section first is judged against the section after it, as a point last is
    // against the one before it: the apex at (1, 1) on xy, the square's own plane; and on a
    // plane tilted 0.001° about x at its sketch's (1, 0.001), 0.001 sin 0.001° = 1.745e-8
    // above xy, off it but within 1e-7. Refused at the square, before the kernel.
    let tilted = r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "angle", "from": "xy", "hinge": "x", "angle": 0.001}, "reversed": false}"#;
    for (what, point) in [
        ("on xy", vec![apex("s0000001", [1.0, 1.0])]),
        (
            "1.745e-8 above",
            vec![
                tilted.to_owned(),
                on(apex("s0000001", [1.0, 0.001]), "w0000001", false),
            ],
        ),
    ] {
        let engine = engine();
        let mut features = point;
        features.push(square("s0000002", 10.0));
        features.push(loft(
            "loft",
            "k0000001",
            None,
            &["s0000001", "s0000002"],
            true,
            false,
        ));
        let error = failure(&published(&engine, &features), "k0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{what}");
        assert_eq!(error.parameter(), Some("sections.1"), "{what}");
        assert_eq!(
            error.message(),
            "loft k0000001's sections 0 and 1, sketches s0000001 and s0000002, lie on one plane: a loft joins sections across the space between them",
            "{what}"
        );
        assert!(lofts(engine.kernel()).is_empty(), "{what}");
    }
}
