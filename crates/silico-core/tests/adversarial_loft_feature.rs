//! M6.L3's break-it run on the fake kernel: the loft feature (docs/ports/loft.md, section
//! 7) fed what a confused agent or a corrupted file would give it. Its sections read from
//! sketches (point sections, regions, holes, one plane, the closing pair, the neighbour
//! rule over arcs on tilted planes), the gate and the chain's edits of its sections, its
//! names on many shapes at once, and patterns and mirrors of lofts.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{ElementKind, Op};
use silico_core::naming::ElementMap;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

use super::pattern_docs::{direction, failure, linear_as, map, mirror, names, of, summary, with};
use super::sweeps::{box_at, checked_document, circles, id, polygon, rectangle};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(120))
}

/// A construction plane `id` `distance` from `from` (an origin plane or a plane's ID).
fn offset_from(id: &str, from: &str, distance: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": false}}"#
    )
}

fn offset(id: &str, distance: f64) -> String {
    offset_from(id, "xy", distance)
}

/// A construction plane `id` through the x axis at `angle` degrees to xy.
fn tilted(id: &str, angle: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "angle", "from": "xy", "hinge": "x", "angle": {angle}}}, "reversed": false}}"#
    )
}

/// `sketch` (drawn on xy) moved onto plane feature `plane`, its x along +x.
fn on(sketch: String, plane: &str) -> String {
    sketch.replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{plane}", "x": "+x", "reversed": false}}"#),
    )
}

/// `sketch` at height `z`: on xy at 0, or on its own offset plane.
fn at(sketch: String, sketch_id: &str, z: f64) -> Vec<String> {
    if z == 0.0 {
        return vec![sketch];
    }
    let plane = format!("w{}", &sketch_id[1..]);
    vec![offset(&plane, z), on(sketch, &plane)]
}

fn square(id: &str, side: f64) -> String {
    rectangle(id, "xy", [-side / 2.0, -side / 2.0], side, side)
}

/// A sketch of `points` (each x, y, construction) and nothing else.
fn points(id: &str, points: &[([f64; 2], bool)]) -> String {
    let listed: Vec<String> = points
        .iter()
        .enumerate()
        .map(|(i, ([x, y], construction))| {
            format!(
                r#"{{"id": "pp00000{}", "x": {x}, "y": {y}, "construction": {construction}}}"#,
                i + 1
            )
        })
        .collect();
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Sketch", "plane": "xy", "points": [{}], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#,
        listed.join(", ")
    )
}

fn point(id: &str, at: [f64; 2]) -> String {
    points(id, &[(at, false)])
}

/// A loft's (or loft cut's) text, `k0000001`.
fn loft(kind: &str, base: Option<&str>, sections: &[&str], ruled: bool, closed: bool) -> String {
    let base = base.map_or(String::new(), |base| format!(r#""base": "{base}", "#));
    let sections: Vec<String> = sections.iter().map(|s| format!(r#""{s}""#)).collect();
    format!(
        r#"{{"id": "k0000001", "type": "{kind}", "v": 1, "name": "Loft", {base}"sections": [{}], "ruled": {ruled}, "closed": {closed}}}"#,
        sections.join(", ")
    )
}

/// The lofts the kernel was sent.
fn lofts_sent(kernel: &FakeKernel) -> usize {
    kernel
        .calls()
        .into_iter()
        .filter(|call| matches!(call.op, Op::Loft { .. }))
        .count()
}

/// Every element of `map` named, none unstable, and no name on two elements.
fn named_once(what: &str, map: &ElementMap) {
    let mut owners: BTreeMap<String, usize> = BTreeMap::new();
    for (_, names) in map.iter() {
        for name in names {
            assert!(!map.is_unstable(name), "{what}: {name} is unstable");
            *owners.entry(name.to_string()).or_default() += 1;
        }
    }
    let twice: Vec<&String> = owners
        .iter()
        .filter(|(_, n)| **n > 1)
        .map(|(name, _)| name)
        .collect();
    assert!(
        twice.is_empty(),
        "{what}: names on two elements: {twice:#?}"
    );
}

// ---- Point sections ----

#[test]
fn a_loft_of_two_point_sections_is_refused_in_the_lofts_own_words_before_the_kernel() {
    // Two points 10 apart: no face to loft. Every other refusal of the rebuild's names the
    // loft and its sections ("loft k0000001's ..."), as section 7's table words them.
    let engine = engine();
    let mut features = vec![point("s0000001", [0.0, 0.0])];
    features.extend(at(point("s0000002", [0.0, 0.0]), "s0000002", 10.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(lofts_sent(engine.kernel()), 0);
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
    assert!(
        error.parameter().is_some_and(|p| p.starts_with("sections")),
        "{error:?}"
    );
    // Was a break (break-it, M6.L3): the kernel request's own check refused it, naming
    // neither the loft nor its sketches; the rebuild now refuses it in the loft's words.
    assert!(
        error.message().starts_with("loft k0000001"),
        "{}",
        error.message()
    );
}

#[test]
fn a_point_section_in_a_closed_loft_is_refused_naming_its_point() {
    // A ring of a point and two squares: the gate passes it (closed, ruled, three), the
    // rebuild refuses the point by name.
    let engine = engine();
    let mut features = vec![square("s0000001", 10.0)];
    features.extend(at(square("s0000002", 10.0), "s0000002", 20.0));
    features.push(r#"{"id": "s0000003", "type": "sketch", "v": 1, "name": "Apex", "plane": "xz", "points": [{"id": "pp000001", "x": 30, "y": 10, "construction": false}], "lines": [], "circles": [], "arcs": [], "constraints": []}"#.to_owned());
    features.push(loft(
        "loft",
        None,
        &["s0000001", "s0000002", "s0000003"],
        true,
        true,
    ));
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.2"));
    assert_eq!(error.elements(), ["pp000001"]);
    assert!(
        error.message().contains("can't be in a closed loft"),
        "{}",
        error.message()
    );
    assert_eq!(lofts_sent(engine.kernel()), 0);
}

#[test]
fn a_point_on_its_neighbours_plane_or_within_the_merge_distance_of_it_is_refused_as_one_plane() {
    // The apex off the square's centre (so the centre rule doesn't see it first): on xy; on
    // xz at its sketch's (1, 0), the world's (1, 0, 0); and on a plane tilted 0.001° about
    // x at its sketch's (1, 0.001), 0.001 sin 0.001° = 1.7e-8 above xy, within 1e-7.
    let tilted_point = point("s0000002", [1.0, 0.001]);
    for (what, apex) in [
        ("on xy", vec![point("s0000002", [1.0, 1.0])]),
        (
            "on xz",
            vec![point("s0000002", [1.0, 0.0]).replace(r#""plane": "xy""#, r#""plane": "xz""#)],
        ),
        (
            "1.7e-8 above",
            vec![tilted("w0000002", 0.001), on(tilted_point, "w0000002")],
        ),
    ] {
        let engine = engine();
        let mut features = vec![square("s0000001", 10.0)];
        features.extend(apex);
        features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
        let model = published(&engine, &features);
        let error = failure(&model, "k0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{what}");
        assert_eq!(error.parameter(), Some("sections.1"), "{what}");
        assert!(
            error.message().contains("lie on one plane"),
            "{what}: {}",
            error.message()
        );
        assert_eq!(lofts_sent(engine.kernel()), 0, "{what}");
    }
    // Past it: on a plane tilted 0.01°, 0.001 sin 0.01° = 1.745e-7 above xy, the point is
    // across space from the square and lofted.
    let engine = engine();
    let features = vec![
        square("s0000001", 10.0),
        tilted("w0000002", 0.01),
        on(point("s0000002", [1.0, 0.001]), "w0000002"),
        loft("loft", None, &["s0000001", "s0000002"], true, false),
    ];
    let model = published(&engine, &features);
    assert!(
        matches!(
            model.outcome(&id("k0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("k0000001"))
    );
    assert_eq!(lofts_sent(engine.kernel()), 1);
}

#[test]
fn a_sketch_whose_one_point_isnt_construction_beside_construction_curves_is_a_point_section() {
    // A construction circle round the apex: still one point that isn't construction, so a
    // point section (decision 5), a pyramid 100 × 15 / 3 = 500.
    let engine = engine();
    let apex = r#"{"id": "s0000002", "type": "sketch", "v": 1, "name": "Apex", "plane": "xy", "points": [{"id": "pp000001", "x": 0, "y": 0, "construction": false}, {"id": "pp000002", "x": 3, "y": 0, "construction": true}], "lines": [], "circles": [{"id": "ca000001", "center": "pp000002", "radius": 2, "construction": true}], "arcs": [], "constraints": []}"#;
    let mut features = vec![square("s0000001", 10.0)];
    features.extend(at(apex.to_owned(), "s0000002", 15.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine, &features);
    let volume = summary(&model, "k0000001").volume;
    assert!((volume - 500.0).abs() < 1e-9, "{volume}");
}

#[test]
fn a_sketch_of_two_free_points_or_of_nothing_is_no_section_and_says_so_at_its_place() {
    for (sketch, what) in [
        (
            points("s0000002", &[([0.0, 0.0], false), ([1.0, 0.0], false)]),
            "two points",
        ),
        (
            points("s0000002", &[([0.0, 0.0], true)]),
            "construction only",
        ),
        (points("s0000002", &[]), "empty"),
    ] {
        let engine = engine();
        let mut features = vec![square("s0000001", 10.0)];
        features.extend(at(sketch, "s0000002", 15.0));
        features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
        let model = published(&engine, &features);
        let error = failure(&model, "k0000001");
        assert_ne!(error.code(), ErrorCode::Internal, "{what}: {error:?}");
        assert_eq!(error.feature(), Some("k0000001"), "{what}: {error:?}");
        assert_eq!(error.parameter(), Some("sections.1"), "{what}: {error:?}");
        assert!(
            error.message().contains("s0000002"),
            "{what}: {}",
            error.message()
        );
        assert_eq!(lofts_sent(engine.kernel()), 0, "{what}");
    }
}

// ---- Where sections lie ----

#[test]
fn a_closed_loft_of_parallel_squares_along_one_line_is_refused_as_doubling_back() {
    // Squares at 0, 10, 20, closed: the first's neighbours (the last, 20, and the second,
    // 10) both lie above it, so the ring doubles back through it (section 7's rule); OCCT
    // would build it of no volume (M6.L1's break-it probe).
    let engine = engine();
    let mut features = vec![square("s0000001", 10.0)];
    features.extend(at(square("s0000002", 10.0), "s0000002", 10.0));
    features.extend(at(square("s0000003", 10.0), "s0000003", 20.0));
    features.push(loft(
        "loft",
        None,
        &["s0000001", "s0000002", "s0000003"],
        true,
        true,
    ));
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections.0"));
    assert!(
        error.message().contains("double back"),
        "{}",
        error.message()
    );
    assert_eq!(lofts_sent(engine.kernel()), 0);
}

/// A stadium on its sketch's origin: sides at x = ±10 from y = −3 to 3, a semicircle of
/// r 10 on each end (about (0, ±3)), so its lowest and highest points, at y = ∓13, lie
/// inside its arcs, not at any curve's end.
fn stadium(id: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Stadium", "plane": "xy", "points": [{{"id": "pa000001", "x": 10, "y": -3, "construction": false}}, {{"id": "pa000002", "x": 10, "y": 3, "construction": false}}, {{"id": "pa000003", "x": -10, "y": 3, "construction": false}}, {{"id": "pa000004", "x": -10, "y": -3, "construction": false}}, {{"id": "pc000001", "x": 0, "y": 3, "construction": false}}, {{"id": "pc000002", "x": 0, "y": -3, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false}}], "circles": [], "arcs": [{{"id": "aa000001", "center": "pc000001", "start": "pa000002", "end": "pa000003", "construction": false}}, {{"id": "aa000002", "center": "pc000002", "start": "pa000004", "end": "pa000001", "construction": false}}], "constraints": []}}"#
    )
}

#[test]
fn a_neighbour_on_a_tilted_plane_judged_by_its_arcs_lowest_point_not_its_ends() {
    // Squares 10 at z 40 and z 20, then the stadium on a plane tilted 30° about x, offset
    // along its normal so its centre is at height h. On that plane height is h ± v sin 30°
    // (v the sketch's y, whichever way the tilt turns), so the stadium reaches h − 6.5 at
    // its arcs' lowest point and h − 1.5 at its lowest curve end. The middle square's
    // neighbours: the square at 40, wholly above it; the stadium, wholly above it only if
    // h − 6.5 > 20. At h = 26.4 the arc dips to 19.9: the loft doesn't double back past
    // the middle square, though every curve end of the stadium is above it (24.9). At
    // h = 26.6 it does.
    let cos30 = libm::cos(30f64.to_radians());
    for (h, doubles_back) in [(26.4, false), (26.6, true)] {
        let engine = engine();
        let d = libm::round(h / cos30 * 1e6) / 1e6;
        let mut features = vec![];
        features.extend(at(square("s0000001", 10.0), "s0000001", 40.0));
        features.extend(at(square("s0000002", 10.0), "s0000002", 20.0));
        features.push(tilted("w0000003", 30.0));
        features.push(offset_from("w0000004", "w0000003", d));
        features.push(on(stadium("s0000003"), "w0000004"));
        features.push(loft(
            "loft",
            None,
            &["s0000001", "s0000002", "s0000003"],
            true,
            false,
        ));
        let model = published(&engine, &features);
        match model.outcome(&id("k0000001")) {
            Some(FeatureOutcome::Failed(error)) if doubles_back => {
                assert_eq!(error.parameter(), Some("sections.1"), "{h}: {error:?}");
                assert!(
                    error.message().contains("double back"),
                    "{h}: {}",
                    error.message()
                );
            }
            Some(FeatureOutcome::Failed(error)) => {
                assert!(
                    !error.message().contains("double back"),
                    "{h}: refused as doubling back though its arc dips below: {}",
                    error.message()
                );
            }
            other => assert!(!doubles_back, "{h}: {other:?}"),
        }
    }
}

// ---- Names ----

/// One section of the property's lofts.
#[derive(Debug, Clone)]
enum Shape {
    Square { side: f64, turn: u32 },
    Circle { r: f64 },
    Ngon { n: usize, r: f64, turn: u32 },
    Point,
}

/// `shape`'s sketch `id`, with a hole of r 1 at its centre where `hole`.
fn shaped(id: &str, shape: &Shape, hole: bool) -> String {
    let corners = |n: usize, r: f64, turn: u32| -> Vec<[f64; 2]> {
        (0..n)
            .map(|k| {
                let a = (f64::from(turn) + 360.0 * k as f64 / n as f64).to_radians();
                [r * libm::cos(a), r * libm::sin(a)].map(|c| (c * 1e6).round() / 1e6 + 0.0)
            })
            .collect()
    };
    let drawn = match *shape {
        Shape::Square { side, turn } => polygon(
            id,
            "xy",
            &corners(4, side / std::f64::consts::SQRT_2, 45 + turn),
        ),
        Shape::Ngon { n, r, turn } => polygon(id, "xy", &corners(n, r, turn)),
        Shape::Circle { r } => circles(id, "xy", &[([0.0, 0.0], r)]),
        Shape::Point => return point(id, [0.0, 0.0]),
    };
    if !hole {
        return drawn;
    }
    // The hole: a circle r 1 about the origin, its centre and circle IDs past the shape's.
    let centre = r#"{"id": "ph000001", "x": 0, "y": 0, "construction": false}"#;
    let circle = r#"{"id": "ch000001", "center": "ph000001", "radius": 1, "construction": false}"#;
    let drawn = drawn.replacen(r#""points": ["#, &format!(r#""points": [{centre}, "#), 1);
    if drawn.contains(r#""circles": []"#) {
        drawn.replacen(r#""circles": []"#, &format!(r#""circles": [{circle}]"#), 1)
    } else {
        drawn.replacen(r#""circles": ["#, &format!(r#""circles": [{circle}, "#), 1)
    }
}

fn shape_strategy() -> impl Strategy<Value = Shape> {
    prop_oneof![
        (prop_oneof![Just(4.0), Just(10.0), Just(20.0)], 0u32..90)
            .prop_map(|(side, turn)| Shape::Square { side, turn }),
        prop_oneof![Just(3.0), Just(5.0), Just(9.0)].prop_map(|r| Shape::Circle { r }),
        (3usize..=7, prop_oneof![Just(4.0), Just(8.0)], 0u32..120)
            .prop_map(|(n, r, turn)| Shape::Ngon { n, r, turn }),
    ]
}

/// Two to four sections 10 apart, each a face (an apex allowed first or last), every face
/// with the hole or none, ruled or smooth.
fn loft_strategy() -> impl Strategy<Value = (Vec<Shape>, bool, bool, bool, bool)> {
    (
        prop::collection::vec(shape_strategy(), 2..=4),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    )
}

/// What the loft of `shapes` came to: its map if built, else its refusal (never an
/// internal error or a refusal without the loft named).
fn rebuilt(shapes: &[Shape], hole: bool, ruled: bool) -> Result<ElementMap, silico_core::Error> {
    let engine = engine();
    let mut features = Vec::new();
    let mut ids = Vec::new();
    for (k, shape) in shapes.iter().enumerate() {
        let sketch = format!("s000000{}", k + 1);
        features.extend(at(shaped(&sketch, shape, hole), &sketch, 10.0 * k as f64));
        ids.push(sketch);
    }
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    features.push(loft("loft", None, &ids, ruled, false));
    let model = published(&engine, &features);
    match model.outcome(&id("k0000001")) {
        Some(FeatureOutcome::Built { .. }) => Ok(map(&model, "k0000001")),
        Some(FeatureOutcome::Failed(error)) => Err(error.clone()),
        other => panic!("{shapes:?}: {other:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, ..ProptestConfig::default() })]

    #[test]
    fn every_built_loft_names_each_element_once_and_none_unstable(
        (mut shapes, hole, ruled, apex_first, apex_last) in loft_strategy()
    ) {
        if apex_first {
            shapes.insert(0, Shape::Point);
        }
        if apex_last {
            shapes.push(Shape::Point);
        }
        let hole = hole && shapes.iter().any(|s| !matches!(s, Shape::Point));
        match rebuilt(&shapes, hole, ruled) {
            Ok(lofted) => {
                named_once(&format!("{shapes:?} hole {hole} ruled {ruled}"), &lofted);
                // Each kind of element is named, not one left out.
                for kind in [ElementKind::Face, ElementKind::Edge, ElementKind::Vertex] {
                    prop_assert!(
                        names(&lofted).iter().any(|(k, _)| *k == kind),
                        "{:?}: no {:?} named", shapes, kind
                    );
                }
            }
            Err(error) => {
                prop_assert_ne!(error.code(), ErrorCode::Internal, "{:?}: {:?}", shapes, error);
                prop_assert_eq!(error.feature(), Some("k0000001"));
            }
        }
    }
}

#[test]
fn an_annulus_of_two_whole_circles_names_its_outer_and_bore_walls_apart() {
    // Circles r 10 with a bore r 5, to r 5 with a bore r 2, 20 apart: no cut on either
    // chain, so each wall by its two circles, its bore's apart from its outside's, each
    // section's two circles' vertices named from their circles.
    let engine = engine();
    let mut features = vec![circles(
        "s0000001",
        "xy",
        &[([0.0, 0.0], 10.0), ([0.0, 0.0], 5.0)],
    )];
    features.extend(at(
        circles("s0000002", "xy", &[([0.0, 0.0], 5.0), ([0.0, 0.0], 2.0)]),
        "s0000002",
        20.0,
    ));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine, &features);
    let lofted = map(&model, "k0000001");
    named_once("annulus", &lofted);
    let named = names(&lofted);
    for circle in ["ca000001", "ca000002"] {
        let wall = format!(
            "k0000001.loft.Face(G s0000001.sketch.Edge.{circle}, G s0000002.sketch.Edge.{circle})"
        );
        assert!(
            named.contains(&(ElementKind::Face, wall.clone())),
            "{wall}: {named:#?}"
        );
    }
}

// ---- The gate and the chain ----

#[test]
fn a_section_moved_after_its_loft_is_refused_by_the_move_in_its_own_words() {
    use silico_core::document::chain;
    // A sketch moved past the pad that sweeps it is refused by the move ("p would come
    // after ..., which uses s as its sketch"); a loft's section is its child the same way.
    let mut features = vec![square("s0000001", 10.0)];
    features.extend(at(square("s0000002", 20.0), "s0000002", 30.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let checked = checked_document(&texts);
    // Was a break (break-it, M6.L3): move_feature's children check took a sweep's sketch,
    // a plane, and copies, not a loft's sections, so only the gate refused the move.
    let refused = chain::move_feature(&checked, &id("s0000001"), None)
        .map(|moved| format!("moved: {:?}", moved.document.features.len()))
        .unwrap_err();
    assert_eq!(refused.code(), ErrorCode::InvalidInput);
    assert_eq!(refused.feature(), Some("s0000001"), "{refused:?}");
    assert_eq!(refused.parameter(), Some("before"), "{refused:?}");
    assert_eq!(
        refused.message(),
        "s0000001 would come after k0000001, which lofts s0000001 as a section"
    );
}

#[test]
fn a_loft_whose_sections_are_malformed_is_refused_by_the_reader_naming_the_field() {
    use silico_core::document::read;
    let base = |sections: &str, extra: &str| {
        format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 8, "features": [{}, {{"id": "k0000001", "type": "loft", "v": 1, "name": "Loft", {extra}"sections": {sections}, "ruled": true, "closed": false}}]}}"#,
            square("s0000001", 10.0)
        )
    };
    for (text, parameter) in [
        (base(r#""s0000001""#, ""), "sections"),
        (base("null", ""), "sections"),
        (base(r#"{"0": "s0000001"}"#, ""), "sections"),
        (base(r#"["s0000001", 7]"#, ""), "sections.1"),
        (base(r#"["s0000001", null]"#, ""), "sections.1"),
        (base(r#"["s0000001", "not an id"]"#, ""), "sections.1"),
        (base(r#"["s0000001", ["s0000001"]]"#, ""), "sections.1"),
        (
            base(r#"["s0000001", "s0000001"]"#, r#""base": null, "#),
            "base",
        ),
    ] {
        let error = read(text.as_bytes()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}: {error:?}");
        assert_eq!(error.feature(), Some("k0000001"), "{text}: {error:?}");
        assert_eq!(error.parameter(), Some(parameter), "{text}: {error:?}");
    }
}

#[test]
fn a_loft_cut_whose_base_is_a_sketch_or_a_later_feature_is_refused_at_base() {
    use silico_core::document::{read, validate};
    let mut features = vec![square("s0000001", 10.0)];
    features.extend(at(square("s0000002", 20.0), "s0000002", 30.0));
    for (base, later) in [("s0000001", false), ("b0000009", true)] {
        let mut features = features.clone();
        features.push(loft(
            "loft_cut",
            Some(base),
            &["s0000001", "s0000002"],
            true,
            false,
        ));
        if later {
            features.push(box_at("b0000009", [0.0, 0.0, 0.0], 1.0, 1.0, 1.0));
        }
        let text = super::pattern_docs::document(&features);
        let invalid = validate(&read(text.as_bytes()).unwrap()).unwrap_err();
        let errors = invalid.errors();
        assert!(
            errors
                .iter()
                .any(|e| e.feature() == Some("k0000001") && e.parameter() == Some("base")),
            "{base}: {errors:#?}"
        );
    }
}

// ---- Patterns and mirrors ----

/// The frustum of squares 10 and 20 30 apart, `k0000001`, centred at x `x`.
fn frustum_at(x: f64) -> Vec<String> {
    let mut features = vec![rectangle("s0000001", "xy", [x - 5.0, -5.0], 10.0, 10.0)];
    features.extend(at(
        rectangle("s0000002", "xy", [x - 10.0, -10.0], 20.0, 20.0),
        "s0000002",
        30.0,
    ));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    features
}

#[test]
fn a_linear_pattern_of_a_loft_copies_it_and_names_every_copy_once() {
    // Three frusta 50 apart: 3 × 7,000.
    let engine = engine();
    let features = with(
        frustum_at(0.0),
        &[linear_as(
            "t0000001",
            "k0000001",
            &of("k0000001"),
            &[direction("x", "spacing", "50", 3)],
            "[]",
        )],
    );
    let model = published(&engine, &features);
    let volume = summary(&model, "t0000001").volume;
    assert!((volume - 21000.0).abs() < 1e-6, "{volume}");
    let copied = map(&model, "t0000001");
    named_once("pattern", &copied);
    // The original's wall keeps its name, and each copy's is its copy.
    let named = names(&copied);
    let wall =
        "k0000001.loft.Face(G s0000001.sketch.Edge.na000001, G s0000002.sketch.Edge.na000001)";
    assert!(named.iter().any(|(_, n)| n == wall), "{wall}: {named:#?}");
    let walls = named
        .iter()
        .filter(|(k, n)| *k == ElementKind::Face && n.contains("s0000001.sketch.Edge.na000001"))
        .count();
    assert_eq!(walls, 3, "{named:#?}");
}

#[test]
fn a_pattern_of_a_pyramid_and_a_mirror_of_a_loft_cut_build_and_name_once() {
    // A square 10 to an apex 15 above, at x 20, copied twice 40 apart: 2 × 500.
    let engine = engine();
    let mut features = vec![rectangle("s0000001", "xy", [15.0, -5.0], 10.0, 10.0)];
    features.extend(at(point("s0000002", [20.0, 0.0]), "s0000002", 15.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    features.push(linear_as(
        "t0000001",
        "k0000001",
        &of("k0000001"),
        &[direction("x", "spacing", "40", 2)],
        "[]",
    ));
    let model = published(&engine, &features);
    let volume = summary(&model, "t0000001").volume;
    assert!((volume - 1000.0).abs() < 1e-6, "{volume}");
    named_once("pyramids", &map(&model, "t0000001"));
    // Was a break (break-it, M6.L3, the fake kernel): a pattern's copies step cut a copy
    // only of a sweep's tool, so a loft cut's mirror added its copy, 160,000.
    let engine = self::engine();
    // A block 100 × 40 × 40 from (−50, −20, −5), the frustum at x 20 cut from it and
    // mirrored in yz: 160,000 − 2 × 7,000.
    let mut features = vec![box_at("b0000001", [-50.0, -20.0, -5.0], 100.0, 40.0, 40.0)];
    features.push(rectangle("s0000001", "xy", [15.0, -5.0], 10.0, 10.0));
    features.extend(at(
        rectangle("s0000002", "xy", [10.0, -10.0], 20.0, 20.0),
        "s0000002",
        30.0,
    ));
    features.push(loft(
        "loft_cut",
        Some("b0000001"),
        &["s0000001", "s0000002"],
        true,
        false,
    ));
    features.push(mirror("m0000001", "k0000001", &of("k0000001"), "yz"));
    let model = published(&engine, &features);
    let volume = summary(&model, "m0000001").volume;
    assert!((volume - 146_000.0).abs() < 1e-6, "{volume}");
    named_once("mirrored cut", &map(&model, "m0000001"));
}

// ---- Scale ----

#[test]
fn a_thousand_sections_rebuild_and_name_promptly() {
    // The gate's cap: a thousand squares 1 apart, ruled and smooth, each built and named in
    // well under a minute on the fake: 999 frusta of 100 each.
    for ruled in [true, false] {
        let engine = engine();
        let mut features = Vec::new();
        let mut ids = Vec::new();
        for k in 0..1000 {
            let sketch = format!("s{:07}", k + 1);
            features.extend(at(square(&sketch, 10.0), &sketch, k as f64));
            ids.push(sketch);
        }
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        features.push(loft("loft", None, &ids, ruled, false));
        let started = Instant::now();
        let model = published(&engine, &features);
        let took = started.elapsed();
        let volume = summary(&model, "k0000001").volume;
        assert!((volume - 99_900.0).abs() < 1e-6, "{ruled}: {volume}");
        named_once("a thousand", &map(&model, "k0000001"));
        assert!(took < Duration::from_secs(60), "{ruled}: {took:?}");
    }
}

#[test]
fn a_point_section_placed_past_a_kilometre_is_refused_naming_its_section_before_the_kernel() {
    // Review, M6.L3: a point sketch has no profile, so the face plane's reach check never
    // saw it, and the kernel request refused a coordinate the document never wrote. A
    // plane 900,000 mm off one turned 45° about x, the point 900,000 mm up it: placed at
    // about (0, 0, 1,272,792), past the kilometre.
    let engine = engine();
    let features = vec![
        square("s0000001", 10.0),
        tilted("w0000001", 45.0),
        offset_from("w0000002", "w0000001", 900_000.0),
        on(point("s0000002", [0.0, 900_000.0]), "w0000002"),
        loft("loft", None, &["s0000001", "s0000002"], true, false),
    ];
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(lofts_sent(engine.kernel()), 0, "{error:?}");
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.parameter(), Some("sections.1"));
    assert_eq!(error.elements(), ["pp000001"]);
    assert!(
        error.message().starts_with(
            "loft k0000001's section 1, sketch s0000002, is one point, pp000001, placed on its sketch's plane at ["
        ) && error.message().ends_with(
            "]: past 1e6 mm (a kilometre) of the model's origin, as far as a sketch's points may be"
        ),
        "{error:?}"
    );
    assert_eq!(
        error.suggestion(),
        Some(
            "draw the point nearer its plane's origin, or put its sketch on a plane nearer the model's origin"
        )
    );
    // A point at the origin of a plane 700,000 mm off the turned one: within reach, lofted.
    let near = vec![
        square("s0000001", 10.0),
        tilted("w0000001", 45.0),
        offset_from("w0000002", "w0000001", 700_000.0),
        on(point("s0000002", [0.0, 0.0]), "w0000002"),
        loft("loft", None, &["s0000001", "s0000002"], true, false),
    ];
    let model = published(&engine, &near);
    assert!(
        matches!(
            model.outcome(&id("k0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("k0000001"))
    );
}

#[test]
fn a_fuse_moved_past_a_fillet_naming_its_loft_tools_edge_is_refused_by_the_lineage_rule() {
    // Review, M6.L3: a loft's sections are its users' lineage too, so a fillet naming the
    // loft's edge holds the fuse that brings the loft in where it is.
    use silico_core::document::chain;
    let block = r#"{"id": "b0000001", "type": "box", "v": 1, "name": "Block", "position": [-50, -50, -10], "length": 100, "width": 100, "height": 10}"#;
    let fuse = r#"{"id": "j0000001", "type": "fuse", "v": 1, "name": "Fuse", "base": "b0000001", "tool": "k0000001"}"#;
    let fillet = r#"{"id": "r0000001", "type": "fillet", "v": 1, "name": "Round", "base": "j0000001", "edges": ["k0000001.loft.Edge(G s0000001.sketch.Vertex.pa000001, G s0000002.sketch.Vertex.pa000001)"], "radius": 0.5}"#;
    let mut features = vec![block.to_owned(), square("s0000001", 10.0)];
    features.extend(at(square("s0000002", 20.0), "s0000002", 30.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    features.push(fuse.to_owned());
    features.push(fillet.to_owned());
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let error = chain::move_feature(&checked_document(&texts), &id("j0000001"), None).unwrap_err();
    assert_eq!(
        error.message(),
        "r0000001 names elements of k0000001, which its base would no longer be built from once j0000001 moves there"
    );
}

#[test]
fn unsuppressing_a_loft_brings_back_its_suppressed_section() {
    // Review, M6.L3: a section suppressed suppresses its loft, and the loft unsuppressed
    // brings the section back, or the gate would refuse what's left.
    use silico_core::document::{Checked, suppression};
    let mut features = vec![square("s0000001", 10.0)];
    features.extend(at(square("s0000002", 20.0), "s0000002", 30.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let suppressed = suppression::suppress(&checked_document(&texts), &id("s0000002")).unwrap();
    assert_eq!(suppressed.suppressed, [id("s0000002"), id("k0000001")]);
    let checked = Checked::new(suppressed.document).unwrap();
    let back = suppression::unsuppress(&checked, &id("k0000001")).unwrap();
    assert_eq!(back.unsuppressed, [id("s0000002"), id("k0000001")]);
    Checked::new(back.document).unwrap();
}

#[test]
fn a_loft_blocked_by_a_failed_section_is_an_error_in_the_timeline() {
    // Review, M6.L3: a loft blocked on a section that failed is the document's error,
    // marked as such, not a kernel fault of unknown cause.
    use silico_core::timeline::{Excepted, Health, timeline};
    let s1 = square("s0000001", 4.0).replace(
        r#""plane": "xy""#,
        r#""plane": {"face": "b0000001.box.Face6", "x": "+x", "reversed": false}"#,
    );
    let mut features = vec![box_at("b0000001", [-5.0, -5.0, 0.0], 10.0, 10.0, 10.0), s1];
    features.extend(at(square("s0000002", 20.0), "s0000002", 30.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine(), &features);
    assert_eq!(
        model.outcome(&id("k0000001")),
        Some(&FeatureOutcome::Blocked { on: id("s0000001") })
    );
    let entry = timeline(model.document(), Some(&model), &Excepted::default())
        .features
        .into_iter()
        .find(|e| e.id.as_str() == "k0000001")
        .unwrap();
    assert_eq!((entry.health, entry.problems), (Health::Error, 0));
}

#[test]
fn a_loft_blocked_by_a_failed_later_section_is_an_error_in_the_timeline() {
    // As the first section's failure is: a loft blocked on its last section, which failed
    // (on a box's face by an unstable name), is the document's error, never a fault.
    use silico_core::timeline::{Excepted, Health, timeline};
    let s2 = square("s0000002", 4.0).replace(
        r#""plane": "xy""#,
        r#""plane": {"face": "b0000001.box.Face6", "x": "+x", "reversed": false}"#,
    );
    let features = vec![
        box_at("b0000001", [-5.0, -5.0, 0.0], 10.0, 10.0, 10.0),
        square("s0000001", 20.0),
        s2,
        loft("loft", None, &["s0000001", "s0000002"], true, false),
    ];
    let model = published(&engine(), &features);
    assert_eq!(
        model.outcome(&id("k0000001")),
        Some(&FeatureOutcome::Blocked { on: id("s0000002") })
    );
    let entry = timeline(model.document(), Some(&model), &Excepted::default())
        .features
        .into_iter()
        .find(|e| e.id.as_str() == "k0000001")
        .unwrap();
    assert_eq!((entry.health, entry.problems), (Health::Error, 0));
}

#[test]
fn a_point_section_within_a_kilometre_on_every_axis_is_lofted_however_far_it_lies() {
    // Review, M6.L3: the reach is each axis's, as the kernel's request takes it, never the
    // distance: (999,000, −999,000, 999,000) lies 1,730,320 mm off the origin, and is lofted.
    let engine = engine();
    let features = vec![
        square("s0000001", 10.0),
        offset_from("w0000001", "xy", 999_000.0),
        on(point("s0000002", [999_000.0, -999_000.0]), "w0000001"),
        loft("loft", None, &["s0000001", "s0000002"], true, false),
    ];
    let model = published(&engine, &features);
    assert!(
        matches!(
            model.outcome(&id("k0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("k0000001"))
    );
    assert_eq!(lofts_sent(engine.kernel()), 1);
}

#[test]
fn a_circle_section_cut_past_a_kilometre_is_refused_naming_its_section_and_curve() {
    // Review, M6.L3: a circle centred (999,000, 0), radius 1,500, is within the sketch's
    // reach (its centre and radius are), but lofted to a square the matching cuts it at
    // its vertex at angle 0, (1,000,500, 0): a point the document never wrote, past the
    // kilometre, refused in the loft's words before the faces request's own check.
    let engine = engine();
    let mut features = vec![circles("s0000001", "xy", &[([999_000.0, 0.0], 1_500.0)])];
    features.extend(at(
        rectangle("s0000002", "xy", [998_000.0, -1_000.0], 2_000.0, 2_000.0),
        "s0000002",
        30.0,
    ));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(lofts_sent(engine.kernel()), 0, "{error:?}");
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.parameter(), Some("sections.0"), "{error:?}");
    assert_eq!(error.elements(), ["ca000001"], "{error:?}");
    assert_eq!(
        error.message(),
        "loft k0000001's section 0, sketch s0000001, would be sent with a point of its curve ca000001 at [1000500.0, 0.0] in its sketch, [1000500.0, 0.0, 0.0] in the model, where the loft cuts it or it ends: past 1e6 mm (a kilometre) of the origin on an axis, as far as a section's points may be"
    );
    assert_eq!(
        error.suggestion(),
        Some(
            "draw the sketch within a kilometre of its plane's origin and the model's, or loft between other sections"
        )
    );
    // Off the axis, lofted the sketch's way (never flipped): the point as sent and as drawn
    // alike, (1,000,500, 3,000), its y kept (review round 4).
    let mut off_axis = vec![circles(
        "s0000001",
        "xy",
        &[([999_000.0, 3_000.0], 1_500.0)],
    )];
    off_axis.extend(at(
        rectangle("s0000002", "xy", [998_000.0, 2_000.0], 2_000.0, 2_000.0),
        "s0000002",
        30.0,
    ));
    off_axis.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let error = failure(&published(&engine, &off_axis), "k0000001");
    assert_eq!(
        error.message(),
        "loft k0000001's section 0, sketch s0000001, would be sent with a point of its curve ca000001 at [1000500.0, 3000.0] in its sketch, [1000500.0, 3000.0, 0.0] in the model, where the loft cuts it or it ends: past 1e6 mm (a kilometre) of the origin on an axis, as far as a section's points may be"
    );
    // The same circle radius 1,000, reaching (1,000,000, 0) at its vertex: within, lofted.
    let mut within = vec![circles("s0000001", "xy", &[([999_000.0, 0.0], 1_000.0)])];
    within.extend(at(
        rectangle("s0000002", "xy", [998_000.0, -1_000.0], 2_000.0, 2_000.0),
        "s0000002",
        30.0,
    ));
    within.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine, &within);
    assert!(
        matches!(
            model.outcome(&id("k0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("k0000001"))
    );
}

/// A stadium `id` on xy: lines at x = ±1000 from y − 300 to y + 300, closed by arcs
/// aa000001 (above, centred (0, y + 300)) and aa000002 (below), each of radius 1000.
fn far_stadium(id: &str, y: f64) -> String {
    let (lo, hi) = (y - 300.0, y + 300.0);
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Stadium", "plane": "xy", "points": [{{"id": "pa000001", "x": 1000, "y": {lo}, "construction": false}}, {{"id": "pa000002", "x": 1000, "y": {hi}, "construction": false}}, {{"id": "pa000003", "x": -1000, "y": {hi}, "construction": false}}, {{"id": "pa000004", "x": -1000, "y": {lo}, "construction": false}}, {{"id": "pc000001", "x": 0, "y": {hi}, "construction": false}}, {{"id": "pc000002", "x": 0, "y": {lo}, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false}}], "circles": [], "arcs": [{{"id": "aa000001", "center": "pc000001", "start": "pa000002", "end": "pa000003", "construction": false}}, {{"id": "aa000002", "center": "pc000002", "start": "pa000004", "end": "pa000001", "construction": false}}], "constraints": []}}"#
    )
}

/// A triangle `id` on xy about (0, y), its vertex 500 out toward the stadium's bulging arc
/// (up for y > 0, down for y < 0).
fn far_triangle(id: &str, y: f64) -> String {
    let s = y.signum();
    polygon(
        id,
        "xy",
        &[
            [0.0, y + s * 500.0],
            [433.0, y - s * 250.0],
            [-433.0, y - s * 250.0],
        ],
    )
}

#[test]
fn an_arc_cut_past_a_kilometre_is_refused_naming_its_own_section_and_curve() {
    // Review round 3, M6.L3: the stadium's arc toward the far side, cut where the
    // triangle's vertex falls (y ± 1300 past ±999,000), is named, whichever section the
    // stadium is, and never the loop's first curve.
    for (y, arc) in [(999_000.0, "aa000001"), (-999_000.0, "aa000002")] {
        for triangle_first in [false, true] {
            let engine = engine();
            let mut features = vec![];
            let (a, b) = if triangle_first {
                (far_triangle("s0000001", y), far_stadium("s0000002", y))
            } else {
                (far_stadium("s0000001", y), far_triangle("s0000002", y))
            };
            features.push(a);
            features.extend(at(b, "s0000002", 30.0));
            features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
            let model = published(&engine, &features);
            let error = failure(&model, "k0000001");
            let k = usize::from(triangle_first);
            assert_eq!(lofts_sent(engine.kernel()), 0, "{error:?}");
            assert_eq!(
                error.parameter(),
                Some(format!("sections.{k}").as_str()),
                "{error:?}"
            );
            assert_eq!(error.elements(), [arc], "{error:?}");
            assert!(
                error
                    .message()
                    .contains(&format!("section {k}, sketch s000000{}", k + 1)),
                "{error:?}"
            );
        }
    }
}

#[test]
fn a_circle_within_reach_on_its_plane_but_placed_past_it_in_the_model_is_refused() {
    // Review round 3, M6.L3: the faces request judges a section on its plane alone, so
    // the model's reach is the loft's own check. Planes 999,000 and 999,030 below one
    // turned 45° about x, the circle at (400,000, 3,000), radius 20,000, in a sketch whose x
    // runs along +y: its vertex (420,000, 3,000) is within reach in the sketch, at about
    // (−3,000, 1,003,384, −409,415) in the model.
    let engine = engine();
    let x_y = |s: String, plane: &str| {
        s.replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "{plane}", "x": "+y", "reversed": false}}"#),
        )
    };
    // And the same below the sketch's x axis, y −3,000, said as −3,000, never 3,000: a flip
    // written as the size of y alone would say both alike.
    for y in [3_000.0, -3_000.0] {
        let features = vec![
            tilted("w0000001", 45.0),
            offset_from("w0000002", "w0000001", -999_000.0),
            offset_from("w0000003", "w0000001", -999_030.0),
            x_y(
                circles("s0000001", "xy", &[([400_000.0, y], 20_000.0)]),
                "w0000002",
            ),
            x_y(
                rectangle("s0000002", "xy", [399_000.0, y - 1_000.0], 2_000.0, 2_000.0),
                "w0000003",
            ),
            loft("loft", None, &["s0000001", "s0000002"], true, false),
        ];
        let model = published(&engine, &features);
        let error = failure(&model, "k0000001");
        assert_eq!(lofts_sent(engine.kernel()), 0, "{error:?}");
        assert_eq!(error.parameter(), Some("sections.0"), "{error:?}");
        assert_eq!(error.elements(), ["ca000001"], "{error:?}");
        // The section runs against its sketch's normal, so it's sent flipped, its y
        // reversed: the point is said as the sketch has it, never with its y turned
        // (review round 4).
        assert!(
            error.message().starts_with(&format!(
                "loft k0000001's section 0, sketch s0000001, would be sent with a point of its curve ca000001 at [420000.0, {y:?}] in its sketch, ["
            )),
            "{y}: {error:?}"
        );
    }
}

#[test]
fn a_hole_cut_past_a_kilometre_is_refused_naming_the_hole() {
    // Review round 3, M6.L3: the hole is cut where the triangle hole's vertex falls,
    // (0, 1,000,300), its outer loop all within reach.
    let engine = engine();
    let first = circles(
        "s0000001",
        "xy",
        &[([0.0, 999_000.0], 1_500.0), ([0.0, 999_800.0], 500.0)],
    );
    let second = polygon(
        "s0000002",
        "xy",
        &[[0.0, 999_950.0], [-130.0, 999_725.0], [130.0, 999_725.0]],
    )
    .replace(
        r#""points": ["#,
        r#""points": [{"id": "pc000001", "x": 0, "y": 999000, "construction": false}, "#,
    )
    .replace(
        r#""circles": []"#,
        r#""circles": [{"id": "ca000001", "center": "pc000001", "radius": 1500, "construction": false}]"#,
    );
    let mut features = vec![first];
    features.extend(at(second, "s0000002", 30.0));
    features.push(loft("loft", None, &["s0000001", "s0000002"], true, false));
    let model = published(&engine, &features);
    let error = failure(&model, "k0000001");
    assert_eq!(lofts_sent(engine.kernel()), 0, "{error:?}");
    assert_eq!(error.parameter(), Some("sections.0"), "{error:?}");
    assert_eq!(error.elements(), ["ca000002"], "{error:?}");
}
