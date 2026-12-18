//! M6.L3 on the real kernel: lofts and loft cuts through the document (docs/ports/loft.md,
//! section 8's row), each volume worked by hand in closed form, or FreeCAD 1.1.3's where none
//! exists (section 2), and the names section 3 gives, written out by hand. Sketches are
//! solved as stored (no constraints), by the fake sketch solver; sections at a distance sit
//! on offset construction planes.

use super::sweeps::*;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::elements::{Geometry, elements};
use silico_core::fake::FakeSketches;
use silico_core::kernel::{EdgeDescription, ElementKind, Kernel};
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_protocol::vec3::{cross, dot, sub};

use super::pattern_docs::names;

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(120);

const PI: f64 = std::f64::consts::PI;
const SQRT2: f64 = std::f64::consts::SQRT_2;
const SQRT3: f64 = 1.732_050_807_568_877_2;

fn engine() -> Recompute<KernelPool> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    Recompute::new(pool).with_sketches(FakeSketches::new())
}

fn publish<K: Kernel + 'static>(engine: &Recompute<K>, features: &[String]) -> Arc<Model> {
    let features: Vec<&str> = features.iter().map(String::as_str).collect();
    match engine.start(checked_document(&features)).wait_timeout(HANG) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the rebuild didn't finish"),
    }
}

/// A built feature's volume, faces, edges, and vertices, and whether its solid is valid.
fn built(model: &Model, feature: &str) -> (f64, u32, u32, u32, bool) {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let summary = built.summary().unwrap();
            (
                summary.volume,
                summary.faces,
                summary.edges,
                summary.vertices,
                summary.valid,
            )
        }
        other => panic!("{feature}: {other:?}"),
    }
}

fn failure(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

/// `actual` within `relative` of `expected`.
fn near(what: &str, actual: f64, expected: f64, relative: f64) {
    assert!(
        (actual - expected).abs() <= relative * expected.abs(),
        "{what}: {actual} against {expected}"
    );
}

/// A construction plane `id` `distance` from xy.
fn offset(id: &str, distance: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "xy", "distance": {}}}, "reversed": false}}"#,
        distance
    )
}

/// `sketch`, drawn on xy, moved onto plane feature `plane`, its x along +x.
fn on(sketch: String, plane: &str, reversed: bool) -> String {
    sketch.replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{plane}", "x": "+x", "reversed": {reversed}}}"#),
    )
}

/// Sketch `id` at height `z`: on xy at 0, or on plane `w<id's digits>` `z` above.
fn at(sketch: String, id: &str, z: f64) -> Vec<String> {
    if z == 0.0 {
        return vec![sketch];
    }
    let plane = format!("w{}", &id[1..]);
    vec![offset(&plane, z), on(sketch, &plane, false)]
}

/// A square of side `side` centred at `centre`, turned `turn` degrees, its corners
/// pa000001.. counter-clockwise (or clockwise, `clockwise`), the first at `first`.
pub(super) fn square(
    id: &str,
    side: f64,
    centre: [f64; 2],
    turn: f64,
    first: usize,
    clockwise: bool,
) -> String {
    let h = side / 2.0;
    let mut corners: Vec<[f64; 2]> = [[-h, -h], [h, -h], [h, h], [-h, h]]
        .iter()
        .map(|&[x, y]| {
            let a = turn.to_radians();
            let (s, c) = (libm::sin(a), libm::cos(a));
            [nm(centre[0] + x * c - y * s), nm(centre[1] + x * s + y * c)]
        })
        .collect();
    corners.rotate_left(first);
    if clockwise {
        corners.reverse();
    }
    polygon(id, "xy", &corners)
}

/// `v` to the nanometre, as a document holds a coordinate: a turned corner moves by at most
/// half a nanometre, so a volume by under 1e-7 of itself (the turned cases' tolerance).
fn nm(v: f64) -> f64 {
    (v * 1e6).round() / 1e6 + 0.0
}

/// A regular polygon of `n` corners on a circle of radius `r` about the origin, the first
/// at `first` degrees.
fn regular(id: &str, n: usize, r: f64, first: f64) -> String {
    let corners: Vec<[f64; 2]> = (0..n)
        .map(|k| {
            let a = (first + 360.0 * k as f64 / n as f64).to_radians();
            [nm(r * libm::cos(a)), nm(r * libm::sin(a))]
        })
        .collect();
    polygon(id, "xy", &corners)
}

/// A sketch of one point, `pp000001`, at the origin.
fn point(id: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Point", "plane": "xy", "points": [{{"id": "pp000001", "x": 0, "y": 0, "construction": false}}], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#
    )
}

/// A loft's (or loft cut's) text.
fn loft(kind: &str, sections: &[&str], ruled: bool, closed: bool) -> String {
    let sections: Vec<String> = sections.iter().map(|s| format!(r#""{s}""#)).collect();
    format!(
        r#"{{"id": "k0000001", "type": "{kind}", "v": 1, "name": "Loft", "sections": [{}], "ruled": {ruled}, "closed": {closed}}}"#,
        sections.join(", ")
    )
}

/// Sketches, each at its height, then the loft of them in order.
pub(super) fn lofted(sketches: Vec<(String, &str, f64)>, ruled: bool) -> Vec<String> {
    let ids: Vec<&str> = sketches.iter().map(|(_, id, _)| *id).collect();
    let mut features: Vec<String> = Vec::new();
    for (sketch, id, z) in &sketches {
        features.extend(at(sketch.clone(), id, *z));
    }
    features.push(loft("loft", &ids, ruled, false));
    features
}

#[test]
fn like_sections_square_to_their_line_loft_to_their_frusta() {
    let engine = engine();
    for ruled in [true, false] {
        // L3: squares 10 and 20, 30 apart: (h/3)(A₀ + A₁ + √(A₀A₁)) = 7,000.
        let squares = lofted(
            vec![
                (
                    square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000001",
                    0.0,
                ),
                (
                    square("s0000002", 20.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000002",
                    30.0,
                ),
            ],
            ruled,
        );
        let (volume, f, e, v, valid) = built(&publish(&engine, &squares), "k0000001");
        near("L3", volume, 7000.0, 1e-9);
        assert_eq!((f, e, v, valid), (6, 12, 8, true));
        // L4: circles r 5 and r 10, 30 apart: (πh/3)(r₀² + r₀r₁ + r₁²) = 1,750π.
        let circled = lofted(
            vec![
                (
                    circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
                    "s0000001",
                    0.0,
                ),
                (
                    circles("s0000002", "xy", &[([0.0, 0.0], 10.0)]),
                    "s0000002",
                    30.0,
                ),
            ],
            ruled,
        );
        let (volume, f, e, v, valid) = built(&publish(&engine, &circled), "k0000001");
        near("L4", volume, 1750.0 * PI, 1e-9);
        assert_eq!((f, e, v, valid), (3, 3, 2, true));
        // L8: a circle r 5 to a point 15 above, a cone: 125π.
        let cone = lofted(
            vec![
                (
                    circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
                    "s0000001",
                    0.0,
                ),
                (point("s0000002"), "s0000002", 15.0),
            ],
            ruled,
        );
        let (volume, _, _, _, valid) = built(&publish(&engine, &cone), "k0000001");
        near("L8", volume, 125.0 * PI, 1e-9);
        assert!(valid);
        // L9: the annulus r 20 and 12.5 to r 7.5 and 4, 20 apart: 2,560π, its circles drawn
        // outer first or inner first (L9b, FreeCAD's 3,974.114707), the hole with the hole.
        for inner_first in [false, true] {
            let ring = |id: &str, outer: f64, inner: f64| {
                let drawn = if inner_first {
                    [([0.0, 0.0], inner), ([0.0, 0.0], outer)]
                } else {
                    [([0.0, 0.0], outer), ([0.0, 0.0], inner)]
                };
                circles(id, "xy", &drawn)
            };
            let annuli = lofted(
                vec![
                    (ring("s0000001", 20.0, 12.5), "s0000001", 0.0),
                    (ring("s0000002", 7.5, 4.0), "s0000002", 20.0),
                ],
                ruled,
            );
            let (volume, _, _, _, valid) = built(&publish(&engine, &annuli), "k0000001");
            near("L9", volume, 2560.0 * PI, 1e-9);
            assert!(valid);
        }
    }
}

#[test]
fn three_sections_ruled_are_two_frusta_and_smooth_is_freecads() {
    let engine = engine();
    let sections = || {
        vec![
            (
                circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
                "s0000001",
                0.0,
            ),
            (
                circles("s0000002", "xy", &[([0.0, 0.0], 10.0)]),
                "s0000002",
                10.0,
            ),
            (
                circles("s0000003", "xy", &[([0.0, 0.0], 5.0)]),
                "s0000003",
                20.0,
            ),
        ]
    };
    // L5: circles r 5, 10, 5 at 0, 10, 20, ruled: two frusta, 3,500π/3.
    let (volume, _, _, _, valid) = built(&publish(&engine, &lofted(sections(), true)), "k0000001");
    near("L5 ruled", volume, 3500.0 * PI / 3.0, 1e-9);
    assert!(valid);
    // Smooth: no closed form; FreeCAD 1.1.3's 4,502.949484 (M6.L2 measured 4,502.949470).
    let (volume, _, _, _, valid) = built(&publish(&engine, &lofted(sections(), false)), "k0000001");
    near("L5 smooth", volume, 4502.949484, 1e-8);
    assert!(valid);
    // L19: squares 10, 20, 10 at 0, 15, 30, ruled: two frusta, 2 × 3,500.
    let squares = lofted(
        vec![
            (
                square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000001",
                0.0,
            ),
            (
                square("s0000002", 20.0, [0.0, 0.0], 0.0, 0, false),
                "s0000002",
                15.0,
            ),
            (
                square("s0000003", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000003",
                30.0,
            ),
        ],
        true,
    );
    let (volume, f, e, v, valid) = built(&publish(&engine, &squares), "k0000001");
    near("L19", volume, 7000.0, 1e-9);
    assert_eq!((f, e, v, valid), (10, 20, 12, true));
}

#[test]
fn a_square_to_a_square_turned_45_degrees_twists_counter_clockwise_however_either_is_drawn() {
    // L7: (1,000/3)(4 + √2), each corner ruled to the corner 45° round, counter-clockwise
    // about the loft's direction: the side edge from (5, −5, 0) ends at (5√2, 0, 20).
    let engine = engine();
    let expected = 1000.0 / 3.0 * (4.0 + SQRT2);
    for first in 0..4 {
        for clockwise in [false, true] {
            let twisted = lofted(
                vec![
                    (
                        square("s0000001", 10.0, [0.0, 0.0], 0.0, first, clockwise),
                        "s0000001",
                        0.0,
                    ),
                    (
                        square("s0000002", 10.0, [0.0, 0.0], 45.0, 0, false),
                        "s0000002",
                        20.0,
                    ),
                ],
                true,
            );
            let model = publish(&engine, &twisted);
            let (volume, f, e, v, valid) = built(&model, "k0000001");
            near(
                &format!("L7 from {first} {clockwise}"),
                volume,
                expected,
                1e-7,
            );
            assert_eq!((f, e, v, valid), (6, 12, 8, true));
        }
    }
}

#[test]
fn sections_drawn_either_way_or_set_aside_loft_as_their_geometry_says() {
    let engine = engine();
    // L15: two squares 10, the second drawn clockwise, 20 apart: 2,000.
    let drawn = lofted(
        vec![
            (
                square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000001",
                0.0,
            ),
            (
                square("s0000002", 10.0, [0.0, 0.0], 0.0, 2, true),
                "s0000002",
                20.0,
            ),
        ],
        true,
    );
    near(
        "L15",
        built(&publish(&engine, &drawn), "k0000001").0,
        2000.0,
        1e-9,
    );
    // L16: the second 30 to the side: 2,000 by Cavalieri.
    let aside = lofted(
        vec![
            (
                square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000001",
                0.0,
            ),
            (
                square("s0000002", 10.0, [30.0, 0.0], 0.0, 0, false),
                "s0000002",
                20.0,
            ),
        ],
        true,
    );
    near(
        "L16",
        built(&publish(&engine, &aside), "k0000001").0,
        2000.0,
        1e-9,
    );
    // L17: a triangle to a hexagon, both of circumradius 5, 10 apart, ruled: 1,125√3/4.
    let shapes = lofted(
        vec![
            (regular("s0000001", 3, 5.0, 90.0), "s0000001", 0.0),
            (regular("s0000002", 6, 5.0, 90.0), "s0000002", 10.0),
        ],
        true,
    );
    let (volume, f, e, v, valid) = built(&publish(&engine, &shapes), "k0000001");
    near("L17", volume, 1125.0 * SQRT3 / 4.0, 1e-7);
    assert_eq!((f, e, v, valid), (8, 18, 12, true));
    // A square, the square turned 45° 20 above, and a point 10 above that, ruled: L7's
    // twist and a pyramid, (1,000/3)(4 + √2) + 1,000/3 = 2,138.071187.
    let pointed = lofted(
        vec![
            (
                square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000001",
                0.0,
            ),
            (
                square("s0000002", 10.0, [0.0, 0.0], 45.0, 0, false),
                "s0000002",
                20.0,
            ),
            (point("s0000003"), "s0000003", 30.0),
        ],
        true,
    );
    let (volume, f, e, v, valid) = built(&publish(&engine, &pointed), "k0000001");
    near(
        "pointed",
        volume,
        1000.0 / 3.0 * (4.0 + SQRT2) + 1000.0 / 3.0,
        1e-7,
    );
    assert_eq!((f, e, v, valid), (9, 16, 9, true));
}

#[test]
fn a_square_to_a_circle_cuts_the_circle_at_the_corners_and_the_side_at_its_vertex() {
    // L6: the square of side 10 to the circle r 5 20 above, ruled: five walls (the circle's
    // vertex at angle 0 cuts the side at x = 5), each piece ruled by parameter as FreeCAD's
    // four, so the prismatoid's (h/6)(A₀ + 4Aₘ + A₁) = (20/3)(100 + 25π + 200√2/π).
    let engine = engine();
    let features = lofted(
        vec![
            (
                square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000001",
                0.0,
            ),
            (
                circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
                "s0000002",
                20.0,
            ),
        ],
        true,
    );
    let model = publish(&engine, &features);
    let (volume, f, e, v, valid) = built(&model, "k0000001");
    near(
        "L6",
        volume,
        20.0 / 3.0 * (100.0 + 25.0 * PI + 200.0 * SQRT2 / PI),
        1e-9,
    );
    assert_eq!((f, e, v, valid), (7, 15, 10, true));
    let map = model.element_map(&id("k0000001")).unwrap();
    let named = names(map);
    let has = |kind: ElementKind, name: &str| {
        assert!(
            named.contains(&(kind, name.to_owned())),
            "{name}: {named:#?}"
        );
    };
    let circle_vertex = "s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";
    for side in ["na000001", "na000003", "na000004"] {
        has(
            ElementKind::Face,
            &format!(
                "k0000001.loft.Face(G s0000001.sketch.Edge.{side}, G s0000002.sketch.Edge.ca000001)"
            ),
        );
    }
    // The cut side's two walls by the two columns each lies between, walked
    // counter-clockwise about the loft's direction, +Z: the corner (5, −5), then the
    // circle's vertex; the circle's vertex, then the corner (5, 5).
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
    for corner in 1..=4 {
        has(
            ElementKind::Edge,
            &format!(
                "k0000001.loft.Edge(G s0000001.sketch.Vertex.pa00000{corner}, G s0000002.sketch.Edge.ca000001)"
            ),
        );
        has(
            ElementKind::Vertex,
            &format!(
                "k0000001.loft.Vertex(G s0000001.sketch.Vertex.pa00000{corner}, G s0000002.sketch.Edge.ca000001)"
            ),
        );
        has(
            ElementKind::Vertex,
            &format!("k0000001.loft.Vertex(G s0000001.sketch.Vertex.pa00000{corner})"),
        );
    }
    has(
        ElementKind::Edge,
        &format!("k0000001.loft.Edge(G {circle_vertex}, G s0000001.sketch.Edge.na000002)"),
    );
    has(
        ElementKind::Vertex,
        &format!("k0000001.loft.Vertex(G {circle_vertex}, G s0000001.sketch.Edge.na000002)"),
    );
    has(
        ElementKind::Vertex,
        &format!("k0000001.loft.Vertex(G {circle_vertex})"),
    );
    has(
        ElementKind::Face,
        "k0000001.loft.Face(M s0000001.sketch.Face1)",
    );
    has(
        ElementKind::Face,
        "k0000001.loft.Face(G s0000002.sketch.Face1)",
    );
    let unstable: Vec<String> = map
        .iter()
        .flat_map(|(_, names)| names.iter())
        .filter(|n| map.is_unstable(n))
        .map(ToString::to_string)
        .collect();
    assert!(unstable.is_empty(), "{unstable:#?}");
    // Rebuilt, the same names.
    let again = publish(&self::engine(), &features);
    assert_eq!(names(again.element_map(&id("k0000001")).unwrap()), named);
}

#[test]
fn a_fillet_on_a_side_edge_survives_the_top_section_resized() {
    // The squares 10 and 20 30 apart, a fillet r 1 on the side edge from corner pa000001;
    // the top square made 24: the same edge found by its name, the fillet built.
    let engine = engine();
    let edge =
        "k0000001.loft.Edge(G s0000001.sketch.Vertex.pa000001, G s0000002.sketch.Vertex.pa000001)";
    let fillet = format!(
        r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "k0000001", "edges": ["{edge}"], "radius": 1}}"#
    );
    for top in [20.0, 24.0] {
        let mut features = lofted(
            vec![
                (
                    square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000001",
                    0.0,
                ),
                (
                    square("s0000002", top, [0.0, 0.0], 0.0, 0, false),
                    "s0000002",
                    30.0,
                ),
            ],
            true,
        );
        features.push(fillet.clone());
        let model = publish(&engine, &features);
        let frustum = 10.0 * (100.0 + top * top + 10.0 * top);
        let (volume, f, _, _, valid) = built(&model, "f0000001");
        assert!(
            volume < frustum && volume > frustum - 30.0,
            "{top}: {volume}"
        );
        assert_eq!((f, valid), (7, true), "{top}");
    }
}

#[test]
fn sections_doubling_back_are_refused_on_the_real_kernel_too_and_just_past_is_built() {
    let engine = engine();
    for (third, refused, ruled) in [
        (10.0, true, true),
        (10.0, true, false),
        (19.5, true, true),
        (19.5, true, false),
        (20.5, false, true),
    ] {
        let features = lofted(
            vec![
                (
                    square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000001",
                    0.0,
                ),
                (
                    square("s0000002", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000002",
                    20.0,
                ),
                (
                    square("s0000003", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000003",
                    third,
                ),
            ],
            ruled,
        );
        let model = publish(&engine, &features);
        if refused {
            let error = failure(&model, "k0000001");
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{third}");
            assert_eq!(error.parameter(), Some("sections.1"), "{third}");
        } else {
            near("past", built(&model, "k0000001").0, 2050.0, 1e-9);
        }
    }
}

/// The element of built feature `feature` named `name` (its own name or an alias), as the
/// rebuild described it.
fn element(model: &Model, feature: &str, name: &str) -> Geometry {
    let map = model.element_map(&id(feature)).unwrap();
    let described = model.description(&id(feature)).unwrap().clone();
    elements(map, described)
        .unwrap()
        .into_iter()
        .find(|e| e.name.to_string() == name || e.aliases.iter().any(|a| a.to_string() == name))
        .unwrap_or_else(|| panic!("no {name} in {feature}"))
        .geometry
}

/// Every edge of built feature `feature`, as the rebuild described it.
fn edges(model: &Model, feature: &str) -> Vec<EdgeDescription> {
    model.description(&id(feature)).unwrap().edges.clone()
}

fn close(a: [f64; 3], b: [f64; 3], within: f64) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= within)
}

/// The far end of the edge with one end at `from`: its only edge to another height.
fn side_from(model: &Model, feature: &str, from: [f64; 3]) -> [f64; 3] {
    let ends: Vec<[f64; 3]> = edges(model, feature)
        .iter()
        .filter_map(|e| {
            if close(e.start, from, 1e-6) && (e.end[2] - from[2]).abs() > 1.0 {
                Some(e.end)
            } else if close(e.end, from, 1e-6) && (e.start[2] - from[2]).abs() > 1.0 {
                Some(e.start)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(ends.len(), 1, "{from:?}: {ends:?}");
    ends[0]
}

/// `corners` from corner `first`, counter-clockwise as given or clockwise.
fn drawn(corners: &[[f64; 2]], first: usize, clockwise: bool) -> Vec<[f64; 2]> {
    let mut corners = corners.to_vec();
    corners.rotate_left(first);
    if clockwise {
        corners.reverse();
    }
    corners
}

#[test]
fn l1_unit_squares_on_xy_and_xz_loft_to_one_however_either_was_drawn() {
    // TestLoft's unit squares: [0, 1]² on XY, and (0, 1) to (1, 2) on XZ (x +X, y +Z): each
    // point (x, y, 0) ruled to (x, 0, 1 + y), whose Jacobian 1 + y − t integrates to 1.
    let engine = engine();
    let low = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let high = [[0.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
    let mut ways = Vec::new();
    for first in 0..4 {
        for clockwise in [false, true] {
            ways.push((drawn(&low, first, clockwise), high.to_vec()));
            ways.push((low.to_vec(), drawn(&high, first, clockwise)));
        }
    }
    for (bottom, top) in ways {
        let features = vec![
            polygon("s0000001", "xy", &bottom),
            polygon("s0000002", "xz", &top),
            loft("loft", &["s0000001", "s0000002"], true, false),
        ];
        let (volume, f, e, v, valid) = built(&publish(&engine, &features), "k0000001");
        near(&format!("L1 {bottom:?} {top:?}"), volume, 1.0, 1e-7);
        assert_eq!((f, e, v, valid), (6, 12, 8, true), "{bottom:?} {top:?}");
    }
}

#[test]
fn a_reversed_sections_plane_lofts_corner_to_corner() {
    // Squares 10 and 20 30 apart, the second sketch's plane reversed: still the frustum,
    // 7,000, each corner to its own (a twist would lose volume).
    let engine = engine();
    for ruled in [true, false] {
        let features = vec![
            square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
            offset("w0000002", 30.0),
            on(
                square("s0000002", 20.0, [0.0, 0.0], 0.0, 0, false),
                "w0000002",
                true,
            ),
            loft("loft", &["s0000001", "s0000002"], ruled, false),
        ];
        let (volume, f, e, v, valid) = built(&publish(&engine, &features), "k0000001");
        near("reversed", volume, 7000.0, 1e-9);
        assert_eq!((f, e, v, valid), (6, 12, 8, true));
    }
}

#[test]
fn l7s_side_edge_from_5_minus_5_ends_at_5_root_2_0_20_however_drawn_or_reversed() {
    // The counter-clockwise twist: whichever corner and way the first square was drawn, and
    // with either section's plane reversed (each square symmetric, so the same solid).
    let engine = engine();
    let top = [5.0 * SQRT2, 0.0, 20.0];
    for first in 0..4 {
        for clockwise in [false, true] {
            for reversed in [None, Some(0), Some(1)] {
                let bottom = square("s0000001", 10.0, [0.0, 0.0], 0.0, first, clockwise);
                let turned = square("s0000002", 10.0, [0.0, 0.0], 45.0, 0, false);
                let mut features = vec![
                    offset("w0000001", 0.0),
                    on(bottom, "w0000001", reversed == Some(0)),
                    offset("w0000002", 20.0),
                    on(turned, "w0000002", reversed == Some(1)),
                ];
                features.push(loft("loft", &["s0000001", "s0000002"], true, false));
                let model = publish(&engine, &features);
                let what = format!("{first} {clockwise} {reversed:?}");
                near(
                    &what,
                    built(&model, "k0000001").0,
                    1000.0 / 3.0 * (4.0 + SQRT2),
                    1e-7,
                );
                let end = side_from(&model, "k0000001", [5.0, -5.0, 0.0]);
                assert!(close(end, top, 1e-6), "{what}: {end:?}");
            }
        }
    }
}

#[test]
fn a_square_a_millionth_of_a_radian_either_side_of_45_degrees_twists_to_its_nearer_walk() {
    // At 45° − 1e-6 rad the corner at (5, −5) goes counter-clockwise to the corner just
    // below +X; at 45° + 1e-6 rad, clockwise to the one just past −Y. No tie at 1e-9.
    let engine = engine();
    let r = 5.0 * SQRT2;
    for (sign, want) in [(-1.0, 0.0), (1.0, -90.0)] {
        let turn = 45.0 + sign * 1e-6f64.to_degrees();
        let features = lofted(
            vec![
                (
                    square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000001",
                    0.0,
                ),
                (
                    square("s0000002", 10.0, [0.0, 0.0], turn, 0, false),
                    "s0000002",
                    20.0,
                ),
            ],
            true,
        );
        let model = publish(&engine, &features);
        let a = (want + sign * 1e-6f64.to_degrees()).to_radians();
        let expected = [r * libm::cos(a), r * libm::sin(a), 20.0];
        let end = side_from(&model, "k0000001", [5.0, -5.0, 0.0]);
        assert!(
            close(end, expected, 1e-5),
            "{turn}: {end:?} against {expected:?}"
        );
    }
}

#[test]
fn l6s_halves_are_walked_along_the_lofts_direction_so_the_circle_moved_below_renames_them() {
    // The cut side's two halves, named by their two columns walked counter-clockwise about
    // the loft's direction (Fable, 2026-12-13, N14): with the circle 20 above the square,
    // about +Z, `(pa000002, V)` below the x axis and `(V, pa000003)` above; with it 20 below,
    // about −Z, `(V, pa000002)` below and `(pa000003, V)` above, and the old names gone (N14's
    // residual: a section moved to the other side of its neighbour renames them, loudly).
    // Each half the line (5, −5, 0) to (5, 0, 0) ruled by parameter to the arc from 315° to
    // 360° at z = ±20, at (4.764180082369, ∓2.178539016629, ±9.589395516715): the integral
    // in `a_square_hole_lofted_to_a_round_one…`'s comment, z_s = 0 and z_c = ±20.
    let engine = engine();
    let vertex = "G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";
    let curves = "G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001";
    let (p2, p3) = (corner_of("s0000001", 2), corner_of("s0000001", 3));
    let half = |from: &str, to: &str| loft_name("Face", &format!("{from}, {to}, {curves}"));
    let (x, y, h) = (
        4.764_180_082_369_026,
        2.178_539_016_628_914,
        9.589_395_516_714_966,
    );
    let mut seen: Vec<Vec<String>> = Vec::new();
    for (z, below, above) in [
        (20.0, half(&p2, vertex), half(vertex, &p3)),
        (-20.0, half(vertex, &p2), half(&p3, vertex)),
    ] {
        let features = lofted(
            vec![
                (
                    square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                    "s0000001",
                    0.0,
                ),
                (
                    circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
                    "s0000002",
                    z,
                ),
            ],
            true,
        );
        let model = publish(&engine, &features);
        near(
            &format!("L6 at {z}"),
            built(&model, "k0000001").0,
            20.0 / 3.0 * (100.0 + 25.0 * PI + 200.0 * SQRT2 / PI),
            1e-9,
        );
        let at = places(&model);
        let h = h * z / 20.0;
        for (name, hand) in [(&below, [x, -y, h]), (&above, [x, y, h])] {
            let found = at
                .get(name)
                .unwrap_or_else(|| panic!("{z}: no {name}: {at:#?}"));
            assert!(close(*found, hand, 1e-8), "{z}: {name}: {found:?}");
        }
        seen.push(vec![below, above]);
        if let [first, second] = seen.as_slice() {
            let names = all_names(&model);
            for old in first {
                assert!(!names.contains(old), "{old} kept");
                assert!(!second.contains(old), "{old}");
            }
        }
    }
}

#[test]
fn a_fillet_on_l6s_rim_arc_follows_the_cut_along_its_side_and_breaks_off_it() {
    // The top rim's arc over the wall from the circle's vertex to the corner (5, 5), named
    // from the top face and that wall; the circle's radius changed and the square turned 10° (its cut
    // moving along the side na000002, the arc now from 0° to 55°), the fillet found; the
    // square turned 60° (the circle's vertex now on side na000001), broken.
    let engine = engine();
    let wall = "k0000001.loft.Face(G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001), G s0000001.sketch.Vertex.pa000003, G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001)";
    let rim = "k0000001.loft.Edge(U k0000001.loft.Face(G s0000002.sketch.Face1), k0000001.loft.Face(G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001), G s0000001.sketch.Vertex.pa000003, G s0000001.sketch.Edge.na000002, G s0000002.sketch.Edge.ca000001))";
    let features = |radius: f64, turn: f64, fillet: bool| {
        let mut features = lofted(
            vec![
                (
                    square("s0000001", 10.0, [0.0, 0.0], turn, 0, false),
                    "s0000001",
                    0.0,
                ),
                (
                    circles("s0000002", "xy", &[([0.0, 0.0], radius)]),
                    "s0000002",
                    20.0,
                ),
            ],
            true,
        );
        if fillet {
            features.push(format!(
                r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "k0000001", "edges": ["{rim}"], "radius": 0.5}}"#
            ));
        }
        features
    };
    let first = publish(&engine, &features(5.0, 0.0, false));
    let named: Vec<String> = names(first.element_map(&id("k0000001")).unwrap())
        .into_iter()
        .filter(|(kind, name)| {
            *kind == ElementKind::Edge
                && name.contains(&wall["k0000001.loft.".len()..])
                && name.contains("Face(G s0000002.sketch.Face1)")
        })
        .map(|(_, name)| name)
        .collect();
    assert_eq!(named, [rim.to_owned()], "{wall}");
    let _ = built(&publish(&engine, &features(5.0, 0.0, true)), "f0000001");
    let moved = publish(&engine, &features(6.0, 10.0, true));
    let Geometry::Edge(arc) = element(&moved, "k0000001", rim) else {
        panic!("not an edge");
    };
    let at = |degrees: f64| {
        let a = degrees.to_radians();
        [6.0 * libm::cos(a), 6.0 * libm::sin(a), 20.0]
    };
    let ends = [arc.start, arc.end];
    for angle in [0.0, 55.0] {
        assert!(
            ends.iter().any(|&e| close(e, at(angle), 1e-6)),
            "{angle}: {ends:?}"
        );
    }
    let (_, _, _, _, valid) = built(&moved, "f0000001");
    assert!(valid);
    let broken = publish(&engine, &features(6.0, 60.0, true));
    match broken.outcome(&id("f0000001")) {
        Some(FeatureOutcome::Broken { errors, total: 1 }) => {
            assert_eq!(errors[0].code(), ErrorCode::ReferenceBroken);
            assert_eq!(errors[0].parameter(), Some("edges.0"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_fillet_on_a_smooth_side_edge_follows_its_corner_when_the_middle_square_turns() {
    // Smooth circle r 5, square 10, circle r 5 at 0, 10, 20: the side edge through the
    // square's corner pa000003 (at 45°) runs from circle to circle, named by that corner and
    // both circles; the square turned 60°, it passes through the corner at 105°.
    let engine = engine();
    let edge = "k0000001.loft.Edge(G s0000002.sketch.Vertex.pa000003, G s0000001.sketch.Edge.ca000001, G s0000003.sketch.Edge.ca000001)";
    for turn in [0.0, 60.0] {
        let mut features = lofted(
            vec![
                (
                    circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
                    "s0000001",
                    0.0,
                ),
                (
                    square("s0000002", 10.0, [0.0, 0.0], turn, 0, false),
                    "s0000002",
                    10.0,
                ),
                (
                    circles("s0000003", "xy", &[([0.0, 0.0], 5.0)]),
                    "s0000003",
                    20.0,
                ),
            ],
            false,
        );
        features.push(format!(
            r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "k0000001", "edges": ["{edge}"], "radius": 0.5}}"#
        ));
        let model = publish(&engine, &features);
        let Geometry::Edge(side) = element(&model, "k0000001", edge) else {
            panic!("{turn}");
        };
        let a = (45.0 + turn).to_radians();
        let corner = [5.0 * SQRT2 * libm::cos(a), 5.0 * SQRT2 * libm::sin(a), 10.0];
        assert!(
            close(side.middle, corner, 1e-6),
            "{turn}: {:?}",
            side.middle
        );
        let (_, _, _, _, valid) = built(&model, "f0000001");
        assert!(valid, "{turn}");
    }
}

/// Construction plane `id` through Z, at `angle` degrees from XZ (its normal (sin a, −cos a,
/// 0)), and `sketch` on it, its x +Z: so its y is (−cos a, −sin a, 0), and the radial
/// direction (cos a, sin a, 0) is its −y.
fn spoke(sketch: String, plane: &str, angle: f64) -> Vec<String> {
    vec![
        format!(
            r#"{{"id": "{plane}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "angle", "from": "xz", "hinge": "z", "angle": {angle}}}, "reversed": false}}"#
        ),
        sketch.replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "{plane}", "x": "+z", "reversed": false}}"#),
        ),
    ]
}

/// Each element of built feature `feature` that `place` places, by its name, at its place.
fn placed(
    model: &Model,
    feature: &str,
    place: fn(&Geometry) -> Option<[f64; 3]>,
) -> std::collections::BTreeMap<String, [f64; 3]> {
    let map = model.element_map(&id(feature)).unwrap();
    let described = model.description(&id(feature)).unwrap().clone();
    elements(map, described)
        .unwrap()
        .into_iter()
        .filter_map(|e| Some((e.name.to_string(), place(&e.geometry)?)))
        .collect()
}

/// Each face of built feature `feature` by its name, with its centroid.
fn faces(model: &Model, feature: &str) -> std::collections::BTreeMap<String, [f64; 3]> {
    placed(model, feature, |g| match g {
        Geometry::Face(face) => Some(face.centroid),
        _ => None,
    })
}

#[test]
fn a_closed_ruled_ring_of_three_squares_is_three_prisms_bent_round_z() {
    // Squares 10 centred 20 from Z on planes through it at 0°, 120°, and 240°, ruled and
    // closed: each span a frustum of a wedge, k R s² sin(360°/k) = 3,000√3 in all, either
    // way round the ring.
    let engine = engine();
    for order in [
        ["s0000001", "s0000002", "s0000003"],
        ["s0000001", "s0000003", "s0000002"],
    ] {
        let mut features = Vec::new();
        for (sketch, angle) in [("s0000001", 0.0), ("s0000002", 120.0), ("s0000003", -120.0)] {
            let plane = format!("w{}", &sketch[1..]);
            features.extend(spoke(
                square(sketch, 10.0, [0.0, -20.0], 0.0, 0, false),
                &plane,
                angle,
            ));
        }
        features.push(loft("loft", &order, true, true));
        let (volume, f, e, v, valid) = built(&publish(&engine, &features), "k0000001");
        near(&format!("{order:?}"), volume, 3000.0 * SQRT3, 1e-9);
        assert_eq!((f, e, v, valid), (12, 24, 12, true), "{order:?}");
    }
}

/// Each edge of built feature `feature` by its name, with its middle.
fn middles(model: &Model, feature: &str) -> std::collections::BTreeMap<String, [f64; 3]> {
    placed(model, feature, |g| match g {
        Geometry::Edge(edge) => Some(edge.middle),
        _ => None,
    })
}

#[test]
fn a_closed_ring_run_the_other_way_keeps_the_names_of_the_walls_on_its_first_section() {
    // A circle r 5 and two squares 10 turned alike, on the spokes at 0°, 120°, and 240°,
    // ruled and closed, then run the other way round (the squares' order swapped): each
    // wall joining the first section keeps its name, on the same wall, its cause the least
    // by ID (the circle's vertex, or the earlier-named square's corner); each wall between
    // the squares, whose sections swap their order in `sections`, is named otherwise, so a
    // reference to it breaks (no old name is taken by another wall). So are the edges whose
    // sources sit on both squares: the four side edges from corner to corner, the one
    // between the cut points in the circle's vertex's column, and the four pieces of the
    // squares' cut sides named from a wall between them; every other edge, and every
    // vertex, keeps its name and its place.
    let engine = engine();
    let build = |order: [&str; 3]| {
        let mut features = spoke(
            circles("s0000001", "xy", &[([0.0, -20.0], 5.0)]),
            "w0000001",
            0.0,
        );
        features.extend(spoke(
            square("s0000002", 10.0, [0.0, -20.0], 0.0, 0, false),
            "w0000002",
            120.0,
        ));
        features.extend(spoke(
            square("s0000003", 10.0, [0.0, -20.0], 0.0, 0, false),
            "w0000003",
            -120.0,
        ));
        features.push(loft("loft", &order, true, true));
        let model = publish(&engine, &features);
        assert!(built(&model, "k0000001").4, "{order:?}");
        (
            faces(&model, "k0000001"),
            middles(&model, "k0000001"),
            vertices(&model, "k0000001"),
        )
    };
    let (forward, forward_edges, forward_points) = build(["s0000001", "s0000002", "s0000003"]);
    let (back, back_edges, back_points) = build(["s0000001", "s0000003", "s0000002"]);
    let first = |name: &String| name.contains("G s0000001.sketch.Edge");
    let joining: Vec<&String> = forward.keys().filter(|n| first(n)).collect();
    // Five columns (four corners and the circle's vertex), two spans touching the circle.
    assert_eq!(joining.len(), 10, "{forward:#?}");
    for name in &joining {
        let there = back
            .get(*name)
            .unwrap_or_else(|| panic!("{name}: {back:#?}"));
        assert!(close(forward[*name], *there, 1e-6), "{name}");
    }
    let between: Vec<&String> = forward.keys().filter(|n| !first(n)).collect();
    assert_eq!(between.len(), 5, "{forward:#?}");
    for name in between {
        assert!(!back.contains_key(name), "{name} kept: {back:#?}");
    }
    assert_eq!(forward.len(), back.len());

    // Five columns on three sections: fifteen vertices, fifteen side edges, and each
    // section's loop cut into five, so thirty edges.
    assert_eq!((forward_points.len(), forward_edges.len()), (15, 30));
    assert_eq!(back_points.len(), 15);
    assert_eq!(back_edges.len(), 30);
    for (name, point) in &forward_points {
        let there = back_points
            .get(name)
            .unwrap_or_else(|| panic!("{name}: {back_points:#?}"));
        assert!(close(*point, *there, 1e-6), "{name}");
    }
    // Each edge renamed, as it's named forward and back, and its middle by hand. A square's
    // corner pa000001 is at height −5 and radius 25 on its spoke, pa000002 at 5 and 25,
    // pa000003 at 5 and 15, pa000004 at −5 and 15; its side na000002 runs from pa000002 to
    // pa000003, cut at radius 20 by the circle's vertex's column (the circle's point at
    // angle 0, at height 5 and radius 20). A straight edge between the spokes at ±120°
    // from radius r at height z has its middle at (−r/2, 0, z); a piece of a side on the
    // spoke at ±120° from radius r₁ to r₂, at (−r/4, ±(√3/4) r, 5), r = r₁ + r₂.
    let edge = |sources: String| format!("k0000001.loft.Edge({sources})");
    let wall = |sources: String| format!("k0000001.loft.Face({sources})");
    let corner = |s: &str, k: usize| format!("G {s}.sketch.Vertex.pa00000{k}");
    let side = |s: &str| format!("G {s}.sketch.Edge.na000002");
    let cause = "G s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001)";
    let circle = "G s0000001.sketch.Edge.ca000001";
    let (two, three) = ("s0000002", "s0000003");
    let mut renamed: Vec<(String, String, [f64; 3])> = Vec::new();
    for (k, radius, height) in [
        (1, 25.0, -5.0),
        (2, 25.0, 5.0),
        (3, 15.0, 5.0),
        (4, 15.0, -5.0),
    ] {
        renamed.push((
            edge(format!("{}, {}", corner(two, k), corner(three, k))),
            edge(format!("{}, {}", corner(three, k), corner(two, k))),
            [-radius / 2.0, 0.0, height],
        ));
    }
    renamed.push((
        edge(format!("{cause}, {}, {}", side(two), side(three))),
        edge(format!("{cause}, {}, {}", side(three), side(two))),
        [-10.0, 0.0, 5.0],
    ));
    // The piece from the circle's vertex's column (radius 20) to pa000003 (15) bounds the
    // walls from that column to pa000003's; the piece from pa000002 (25) to it, the walls
    // from pa000002's column to it: each wall's two causes walked counter-clockwise about
    // the loft's direction (Fable, 2026-12-13, N14). Forward, the ring runs about +Z, from
    // the circle at 0° to s0000002 at 120°; in a section's plane, about the way it runs
    // (θ), its height z then its radius r turn counter-clockwise (z × r = θ), so about the
    // loop's centre (r 20, z 0) the circle's vertex (z 5, r 20) is at 0°, pa000002 (5, 25)
    // at 45°, pa000001 (−5, 25) at 135°, pa000004 (−5, 15) at 225°, and pa000003 (5, 15) at
    // 315°: the walls `(pa000003, V)` and `(V, pa000002)`, a corner's cause the earlier
    // sketch's (the squares share their IDs). A wall's name writes its sections in their
    // order in `sections`, so the wall from the last section back to the first (the circle
    // to s0000003 forward, to s0000002 back) is walked the other way round; run back, the
    // ring runs about −Z. So the walls to the circle keep their names either way, `(pa3, V)`
    // and `(V, pa2)` on s0000002's side, `(V, pa3)` and `(pa2, V)` on s0000003's, and those
    // between the squares, `(pa3, V)` and `(V, pa2)` forward with (side2, side3), become
    // `(V, pa3)` and `(pa2, V)` back with (side3, side2).
    for (from, to, radius) in [
        (corner(two, 3), cause.to_string(), 35.0),
        (cause.to_string(), corner(two, 2), 45.0),
    ] {
        let forward_wall = wall(format!("{from}, {to}, {}, {}", side(two), side(three)));
        let back_wall = wall(format!("{to}, {from}, {}, {}", side(three), side(two)));
        for (s, sign, pair) in [
            (two, 1.0, format!("{from}, {to}")),
            (three, -1.0, format!("{to}, {from}")),
        ] {
            let to_circle = wall(format!("{pair}, {circle}, {}", side(s)));
            // The cut wall to the circle, on the first section, named so either way round,
            // at one place.
            let there = back
                .get(&to_circle)
                .unwrap_or_else(|| panic!("no {to_circle}: {back:#?}"));
            assert!(close(forward[&to_circle], *there, 1e-6), "{to_circle}");
            // Named from the two walls it bounds, in their names' order.
            let above = |a: &str, b: &str| {
                let mut walls = [a, b];
                walls.sort_unstable();
                edge(format!("U {}, {}", walls[0], walls[1]))
            };
            renamed.push((
                above(&to_circle, &forward_wall),
                above(&to_circle, &back_wall),
                [-radius / 4.0, sign * SQRT3 / 4.0 * radius, 5.0],
            ));
        }
        assert!(forward.contains_key(&forward_wall), "{forward_wall}");
        assert!(back.contains_key(&back_wall), "{back_wall}");
    }
    for (was, now, middle) in &renamed {
        let at = forward_edges
            .get(was)
            .unwrap_or_else(|| panic!("no {was}: {forward_edges:#?}"));
        assert!(close(*at, *middle, 1e-6), "{was}: {at:?}");
        assert!(!back_edges.contains_key(was), "{was} kept");
        let there = back_edges
            .get(now)
            .unwrap_or_else(|| panic!("no {now}: {back_edges:#?}"));
        assert!(close(*there, *middle, 1e-6), "{now}: {there:?}");
    }
    let kept: Vec<&String> = forward_edges
        .keys()
        .filter(|n| !renamed.iter().any(|(was, _, _)| was == *n))
        .collect();
    assert_eq!(kept.len(), 21, "{forward_edges:#?}");
    for name in kept {
        let there = back_edges
            .get(name)
            .unwrap_or_else(|| panic!("{name}: {back_edges:#?}"));
        assert!(close(forward_edges[name], *there, 1e-6), "{name}");
    }
}

#[test]
fn a_square_inserted_in_a_smooth_loft_keeps_every_walls_name_its_causes_on_the_earlier_square() {
    // Smooth circle r 5, square 10, circle r 5 at 0, 10, 30; then a second square, turned
    // alike, inserted after the first at 20, its point IDs sorting before the first's
    // (pa… against pb…), and again as a copy sharing the first's IDs in a sketch whose ID
    // sorts before: the walls are named by the two circles and each its column's cause, on
    // the earliest section with a point there, the first square, so every name is kept (a
    // least-ID rule would move the causes to the inserted square).
    let engine = engine();
    let earlier =
        || square("s0000005", 10.0, [0.0, 0.0], 0.0, 0, false).replace("pa00000", "pb00000");
    let ends = |inserted: Option<(String, &str)>| {
        let mut sketches = vec![
            (
                circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
                "s0000002",
                0.0,
            ),
            (earlier(), "s0000005", 10.0),
        ];
        if let Some((sketch, id)) = &inserted {
            sketches.push((sketch.clone(), id, 20.0));
        }
        sketches.push((
            circles("s0000009", "xy", &[([0.0, 0.0], 5.0)]),
            "s0000009",
            30.0,
        ));
        let sketches: Vec<(String, &str, f64)> = sketches
            .iter()
            .map(|(s, id, z)| (s.clone(), *id, *z))
            .collect();
        let model = publish(&engine, &lofted(sketches, false));
        assert!(built(&model, "k0000001").4);
        faces(&model, "k0000001")
    };
    let before = ends(None);
    let walls: Vec<&String> = before.keys().filter(|n| !n.contains("Face1")).collect();
    assert_eq!(walls.len(), 5, "{before:#?}");
    for corner in 1..=4 {
        assert!(
            walls
                .iter()
                .any(|n| n.contains(&format!("s0000005.sketch.Vertex.pb00000{corner}"))),
            "{walls:#?}"
        );
    }
    let inserted = square("s0000007", 10.0, [0.0, 0.0], 0.0, 0, false);
    let copied = earlier().replace("s0000005", "s0000003");
    for (sketch, id) in [(inserted, "s0000007"), (copied, "s0000003")] {
        let after = ends(Some((sketch, id)));
        let kept: Vec<&String> = after.keys().filter(|n| !n.contains("Face1")).collect();
        assert_eq!(kept, walls, "{id}");
        for name in &walls {
            // The same wall: its centroid in the same sector about Z.
            let (a, b) = (before[*name], after[*name]);
            let turn = libm::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
            assert!(turn.abs() < 0.2, "{id} {name}: {a:?} {b:?}");
        }
    }
}

#[test]
fn a_square_inserted_in_a_ruled_loft_of_squares_breaks_only_the_span_it_splits() {
    // Squares 10 at 0, 20, and 40, ruled (no cuts: every column a corner of each); a square
    // 10 inserted at 30: the walls of the first span keep their names, the second span's
    // are gone (each now two spans' walls, named by the inserted square).
    let engine = engine();
    let squares = |ids: &[(&'static str, f64)]| {
        let sketches = ids
            .iter()
            .map(|&(id, z)| (square(id, 10.0, [0.0, 0.0], 0.0, 0, false), id, z))
            .collect();
        let model = publish(&engine, &lofted(sketches, true));
        assert!(built(&model, "k0000001").4);
        faces(&model, "k0000001")
    };
    let before = squares(&[("s0000001", 0.0), ("s0000002", 20.0), ("s0000003", 40.0)]);
    let after = squares(&[
        ("s0000001", 0.0),
        ("s0000002", 20.0),
        ("s0000004", 30.0),
        ("s0000003", 40.0),
    ]);
    let span = |name: &String, a: &str, b: &str| {
        name.contains(&format!("{a}.sketch.Edge")) && name.contains(&format!("{b}.sketch.Edge"))
    };
    let mut first = 0;
    let mut second = 0;
    for (name, centroid) in &before {
        if span(name, "s0000001", "s0000002") {
            first += 1;
            assert!(close(after[name], *centroid, 1e-6), "{name}");
        } else if span(name, "s0000002", "s0000003") {
            second += 1;
            assert!(!after.contains_key(name), "{name}: {after:#?}");
        }
    }
    assert_eq!((first, second), (4, 4), "{before:#?}");
    assert_eq!(after.len(), 2 + 4 * 3, "{after:#?}");
}

/// Construction plane `id` through Z at `angle` degrees from XZ, and `sketch` on it, its x
/// radial (the global ±X projected onto it, whichever points out), so its y is +Z.
fn radial(sketch: String, plane: &str, angle: f64) -> Vec<String> {
    let x = if libm::cos(angle.to_radians()) > 0.0 {
        "+x"
    } else {
        "-x"
    };
    vec![
        format!(
            r#"{{"id": "{plane}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "angle", "from": "xz", "hinge": "z", "angle": {angle}}}, "reversed": false}}"#
        ),
        sketch.replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "{plane}", "x": "{x}", "reversed": false}}"#),
        ),
    ]
}

/// Each vertex of built feature `feature` by its name, with its point.
fn vertices(model: &Model, feature: &str) -> std::collections::BTreeMap<String, [f64; 3]> {
    placed(model, feature, |g| match g {
        Geometry::Vertex(point) => Some(*point),
        _ => None,
    })
}

#[test]
fn a_closed_rings_column_cause_is_the_least_by_id_then_sketch_whichever_way_it_runs() {
    // A square 10 (its corners at 45°), a circle r 5, and a diamond of circumradius 6 (a
    // corner at 0°), each centred 20 from Z on the plane through Z at 0°, 120°, and 240°,
    // its x radial: the circle's vertex at angle 0 and the diamond's corner pa000001 share
    // the column the square only cuts, at (25, 0, 0) on its side na000002. Ruled and closed,
    // run either way round, that cut point is named by the column's cause and the side, and
    // so is every wall that starts from it: the cause the least of the two by ID (a point
    // before a circle on equal IDs), then by sketch ID.
    let engine = engine();
    let cases = [
        // The circle's ID before the corner's: the circle's vertex.
        (
            "ca000001",
            "s0000002",
            "s0000003",
            "s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)",
        ),
        // After it: the corner.
        (
            "qa000001",
            "s0000002",
            "s0000003",
            "s0000003.sketch.Vertex.pa000001",
        ),
        // Equal, the circle's sketch first or last by ID: the corner both times.
        (
            "pa000001",
            "s0000002",
            "s0000003",
            "s0000003.sketch.Vertex.pa000001",
        ),
        (
            "pa000001",
            "s0000004",
            "s0000003",
            "s0000003.sketch.Vertex.pa000001",
        ),
    ];
    for (circle_id, circle, diamond, cause) in cases {
        let square = square("s0000001", 10.0, [20.0, 0.0], 0.0, 0, false);
        let round = circles(circle, "xy", &[([20.0, 0.0], 5.0)]).replace("ca000001", circle_id);
        let corners: Vec<[f64; 2]> = [[26.0, 0.0], [20.0, 6.0], [14.0, 0.0], [20.0, -6.0]].to_vec();
        let shape = polygon(diamond, "xy", &corners);
        let mut features = radial(square, "w0000001", 0.0);
        features.extend(radial(round, &format!("w{}", &circle[1..]), 120.0));
        features.extend(radial(shape, &format!("w{}", &diamond[1..]), -120.0));
        let ring = |order: [&str; 3]| {
            let mut features = features.clone();
            features.sort_by_key(|f| !f.contains(r#""type": "plane""#));
            features.push(loft("loft", &order, true, true));
            let model = publish(&engine, &features);
            assert!(built(&model, "k0000001").4, "{circle_id} {order:?}");
            (vertices(&model, "k0000001"), faces(&model, "k0000001"))
        };
        let what = format!("{circle_id} {circle}");
        let (points, walls) = ring(["s0000001", circle, diamond]);
        let (points_back, walls_back) = ring(["s0000001", diamond, circle]);
        let cut = format!("k0000001.loft.Vertex(G {cause}, G s0000001.sketch.Edge.na000002)");
        for (points, way) in [(&points, "forward"), (&points_back, "back")] {
            let at = points
                .get(&cut)
                .unwrap_or_else(|| panic!("{what} {way}: no {cut}: {points:#?}"));
            assert!(close(*at, [25.0, 0.0, 0.0], 1e-6), "{what} {way}: {at:?}");
        }
        // The wall from the square to the circle that starts from the column, named by its
        // cause, the square's side, and the circle, since all the square's walls to the
        // circle join the circle's one curve; and every wall on the square (eight columns,
        // the square's four corners and the diamond's, one shared, so eight walls to each
        // neighbour), kept with its name, either way round.
        let started: Vec<&String> = walls
            .keys()
            .filter(|n| {
                n.contains(&format!("Face(G {cause}, "))
                    && n.contains("G s0000001.sketch.Edge.na000002")
            })
            .collect();
        assert_eq!(started.len(), 1, "{what}: {walls:#?}");
        let on_square: Vec<&String> = walls
            .keys()
            .filter(|n| n.contains("G s0000001.sketch.Edge"))
            .collect();
        assert_eq!(on_square.len(), 16, "{what}: {walls:#?}");
        for name in on_square {
            let back = walls_back
                .get(name)
                .unwrap_or_else(|| panic!("{what}: {name}: {walls_back:#?}"));
            assert!(close(walls[name], *back, 1e-6), "{what}: {name}");
        }
    }
}

#[test]
fn a_reference_to_a_ring_wall_renamed_by_running_it_the_other_way_breaks_offering_that_wall() {
    // The ring of a_closed_ring_run_the_other_way...: the outer wall between the two squares
    // (each side na000001 at radius 25, so the wall is flat) carries a sketch. Run the other
    // way round, the squares swap their order in `sections`, so that wall's name lists their
    // sides the other way: the sketch's face is `reference_broken`, never re-pointed, the
    // same wall (its two curves swapped) offered first (docs/design/m2.7-naming.md, the
    // loft's residual).
    let engine = engine();
    let wall =
        "k0000001.loft.Face(G s0000002.sketch.Edge.na000001, G s0000003.sketch.Edge.na000001)";
    let swapped =
        "k0000001.loft.Face(G s0000003.sketch.Edge.na000001, G s0000002.sketch.Edge.na000001)";
    let build = |order: [&str; 3]| {
        let mut features = spoke(
            circles("s0000001", "xy", &[([0.0, -20.0], 5.0)]),
            "w0000001",
            0.0,
        );
        features.extend(spoke(
            square("s0000002", 10.0, [0.0, -20.0], 0.0, 0, false),
            "w0000002",
            120.0,
        ));
        features.extend(spoke(
            square("s0000003", 10.0, [0.0, -20.0], 0.0, 0, false),
            "w0000003",
            -120.0,
        ));
        features.push(loft("loft", &order, true, true));
        features.push(format!(
            r#"{{"id": "s0000009", "type": "sketch", "v": 1, "name": "On the wall", "plane": {{"face": "{wall}", "x": "+z", "reversed": false}}, "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#
        ));
        publish(&engine, &features)
    };
    let forward = build(["s0000001", "s0000002", "s0000003"]);
    assert!(
        matches!(
            forward.outcome(&id("s0000009")),
            Some(FeatureOutcome::Sketch(_))
        ),
        "{:?}",
        forward.outcome(&id("s0000009"))
    );
    let back = build(["s0000001", "s0000003", "s0000002"]);
    let errors = match back.outcome(&id("s0000009")) {
        Some(FeatureOutcome::Failed(error)) => vec![error.clone()],
        Some(FeatureOutcome::Broken { errors, .. }) => errors.clone(),
        other => panic!("{other:?}"),
    };
    let [error] = errors.as_slice() else {
        panic!("{errors:?}");
    };
    assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
    assert_eq!(
        error.candidates().first().map(String::as_str),
        Some(swapped),
        "{error:?}"
    );
}

#[test]
fn a_closed_rings_column_cause_is_its_corner_on_the_first_section_before_any_less_by_id() {
    // The ring of a_closed_rings_column_cause_is_the_least_by_id..., the circle's ID
    // ca000001: a square 10 (s0000001, at 0°), a circle r 5 (s0000002, at 120°), and a
    // diamond (s0000003, at 240°), each centred 20 from Z, its x radial. The column at angle
    // 0 holds the circle's vertex and the diamond's corner pa000001, and the square cuts it
    // at (25, 0, 0) on its side na000002, (25, −5) to (25, 5). Run from the diamond, either
    // way round, the column's cause is the diamond's corner, its corner on the first
    // section, though the circle's vertex is less by ID (ca000001 before pa000001), which
    // the least-by-ID rule would pick with no corner there on the first section.
    let (real, fake) = (engine(), fake_engine());
    let mut features = radial(
        square("s0000001", 10.0, [20.0, 0.0], 0.0, 0, false),
        "w0000001",
        0.0,
    );
    features.extend(radial(
        circles("s0000002", "xy", &[([20.0, 0.0], 5.0)]),
        "w0000002",
        120.0,
    ));
    features.extend(radial(
        polygon(
            "s0000003",
            "xy",
            &[[26.0, 0.0], [20.0, 6.0], [14.0, 0.0], [20.0, -6.0]],
        ),
        "w0000003",
        -120.0,
    ));
    features.sort_by_key(|f| !f.contains(r#""type": "plane""#));
    let side = side_of("s0000001", 2);
    let cut = loft_name("Vertex", &format!("{}, {side}", corner_of("s0000003", 1)));
    let by_id = loft_name("Vertex", &format!("{}, {side}", seam_of("s0000002").0));
    for order in [
        ["s0000003", "s0000001", "s0000002"],
        ["s0000003", "s0000002", "s0000001"],
    ] {
        let what = format!("{order:?}");
        let mut features = features.clone();
        features.push(loft("loft", &order, true, true));
        let (model, names) = named_alike(&real, &fake, &features, &what);
        let at = places(&model);
        let found = at
            .get(&cut)
            .unwrap_or_else(|| panic!("{what}: no {cut}: {names:#?}"));
        assert!(close(*found, [25.0, 0.0, 0.0], 1e-6), "{what}: {found:?}");
        assert!(!names.contains(&by_id), "{what}: {by_id}");
    }
}

#[test]
fn a_square_and_a_circle_lofted_to_a_point_name_the_apex_its_edges_and_the_cones_seam() {
    // A square 10 and a circle r 5 on XY, each ruled to a point 15 above its centre: a
    // pyramid, 10² · 15 / 3 = 500, 5 faces, 8 edges, and 5 vertices; and a cone, 125π, its
    // wall, its base, the base circle, the seam from the circle's vertex at angle 0, the
    // apex's degenerate edge, and two vertices. Every name is written out by hand from
    // docs/ports/loft.md, section 3: the apex `Vertex(G <point>)`, in every column and no
    // cause; a ruled wall by both ends of its span, the apex and its curve; a side edge by
    // its two ends, the corner (or the circle's vertex) and the apex; the cone's degenerate
    // edge at the apex by the apex and its one wall, `Edge(G <point>, G <wall>)`. The pyramid
    // has none: a flat wall meets the point at its corner alone. The real kernel names each
    // element so, each found where the hand puts it, and the fake kernel gives the same
    // names.
    let real = engine();
    let fake = Recompute::new(silico_core::fake::FakeKernel::new(2).unwrap())
        .with_sketches(FakeSketches::new());
    let apex = [0.0, 0.0, 15.0];
    let tip = "G s0000002.sketch.Vertex.pp000001";
    let name = |kind: &str, sources: &str| format!("k0000001.loft.{kind}({sources})");

    // The pyramid: its corners pa000001.. at (−5, −5), (5, −5), (5, 5), (−5, 5), its
    // sides na00000k from corner k to corner k + 1.
    let corners = [
        [-5.0, -5.0, 0.0],
        [5.0, -5.0, 0.0],
        [5.0, 5.0, 0.0],
        [-5.0, 5.0, 0.0],
    ];
    let pyramid = lofted(
        vec![
            (
                square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000001",
                0.0,
            ),
            (point("s0000002"), "s0000002", 15.0),
        ],
        true,
    );
    let model = publish(&real, &pyramid);
    let (volume, f, e, v, valid) = built(&model, "k0000001");
    near("pyramid", volume, 500.0, 1e-9);
    assert_eq!((f, e, v, valid), (5, 8, 5, true));
    let mut expected = vec![name("Face", "M s0000001.sketch.Face1"), name("Vertex", tip)];
    let Geometry::Vertex(at) = element(&model, "k0000001", &name("Vertex", tip)) else {
        panic!("the apex isn't a vertex");
    };
    assert!(close(at, apex, 1e-9), "{at:?}");
    for k in 0..4 {
        let (from, to) = (corners[k], corners[(k + 1) % 4]);
        let corner = format!("G s0000001.sketch.Vertex.pa00000{}", k + 1);
        let side = format!("G s0000001.sketch.Edge.na00000{}", k + 1);
        let Geometry::Vertex(at) = element(&model, "k0000001", &name("Vertex", &corner)) else {
            panic!("{corner} isn't a vertex");
        };
        assert!(close(at, from, 1e-9), "{corner}: {at:?}");
        let up = name("Edge", &format!("{tip}, {corner}"));
        let Geometry::Edge(edge) = element(&model, "k0000001", &up) else {
            panic!("{up} isn't an edge");
        };
        let ends = [edge.start, edge.end];
        assert!(
            ends.iter().any(|p| close(*p, from, 1e-9))
                && ends.iter().any(|p| close(*p, apex, 1e-9)),
            "{up}: {ends:?}"
        );
        // From a corner 5√2 off the axis to the apex 15 above: √(50 + 225).
        near(&up, edge.length, 275f64.sqrt(), 1e-9);
        let Geometry::Edge(edge) = element(&model, "k0000001", &name("Edge", &side)) else {
            panic!("{side} isn't an edge");
        };
        let ends = [edge.start, edge.end];
        assert!(
            ends.iter().any(|p| close(*p, from, 1e-9)) && ends.iter().any(|p| close(*p, to, 1e-9)),
            "{side}: {ends:?}"
        );
        // The wall over side k: its triangle's centroid, the mean of its corners.
        let wall = name("Face", &format!("{tip}, {side}"));
        let Geometry::Face(face) = element(&model, "k0000001", &wall) else {
            panic!("{wall} isn't a face");
        };
        let centroid = [0, 1, 2].map(|i| (from[i] + to[i] + apex[i]) / 3.0);
        assert!(close(face.centroid, centroid, 1e-9), "{side}: {face:?}");
        expected.extend([name("Vertex", &corner), up, name("Edge", &side), wall]);
    }
    expected.sort();
    let both = [(model.clone(), "real"), (publish(&fake, &pyramid), "fake")];
    for (model, kernel) in &both {
        let mut all: Vec<String> = names(model.element_map(&id("k0000001")).unwrap())
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        all.sort();
        assert_eq!(all, expected, "the pyramid on the {kernel} kernel");
    }

    // The cone: its circle ca000001 about pc000001 at the origin, its vertex at angle 0
    // at (5, 0, 0).
    let cone = lofted(
        vec![
            (
                circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
                "s0000001",
                0.0,
            ),
            (point("s0000002"), "s0000002", 15.0),
        ],
        true,
    );
    let model = publish(&real, &cone);
    let (volume, f, e, v, valid) = built(&model, "k0000001");
    near("cone", volume, 125.0 * PI, 1e-9);
    assert_eq!((f, e, v, valid), (2, 3, 2, true));
    let start = [5.0, 0.0, 0.0];
    let circle = "G s0000001.sketch.Edge.ca000001";
    let vertex = "G s0000001.sketch.Vertex(U s0000001.sketch.Edge.ca000001)";
    let wall = name("Face", &format!("{tip}, {circle}"));
    let seam = name("Edge", &format!("{tip}, {vertex}"));
    let degenerate = name("Edge", &format!("{tip}, G {wall}"));
    for (at, expected) in [(name("Vertex", vertex), start), (name("Vertex", tip), apex)] {
        let Geometry::Vertex(found) = element(&model, "k0000001", &at) else {
            panic!("{at} isn't a vertex");
        };
        assert!(close(found, expected, 1e-9), "{at}: {found:?}");
    }
    let Geometry::Edge(edge) = element(&model, "k0000001", &seam) else {
        panic!("{seam} isn't an edge");
    };
    let ends = [edge.start, edge.end];
    assert!(
        ends.iter().any(|p| close(*p, start, 1e-9)) && ends.iter().any(|p| close(*p, apex, 1e-9)),
        "{seam}: {ends:?}"
    );
    near(&seam, edge.length, 250f64.sqrt(), 1e-9);
    let Geometry::Edge(edge) = element(&model, "k0000001", &degenerate) else {
        panic!("{degenerate} isn't an edge");
    };
    assert!(
        close(edge.start, apex, 1e-9) && close(edge.end, apex, 1e-9),
        "{degenerate}: {edge:?}"
    );
    let Geometry::Edge(edge) = element(&model, "k0000001", &name("Edge", circle)) else {
        panic!("the base circle isn't an edge");
    };
    assert!(
        close(edge.start, start, 1e-9) && close(edge.end, start, 1e-9),
        "{edge:?}"
    );
    near("the base circle", edge.length, 10.0 * PI, 1e-9);
    // The wall's centroid a third of the way up the axis; the base's at the origin.
    let Geometry::Face(face) = element(&model, "k0000001", &wall) else {
        panic!("{wall} isn't a face");
    };
    assert!(close(face.centroid, [0.0, 0.0, 5.0], 1e-9), "{face:?}");
    let base = name("Face", "M s0000001.sketch.Face1");
    let Geometry::Face(face) = element(&model, "k0000001", &base) else {
        panic!("{base} isn't a face");
    };
    assert!(close(face.centroid, [0.0, 0.0, 0.0], 1e-9), "{face:?}");
    let mut expected = vec![
        name("Vertex", vertex),
        name("Vertex", tip),
        name("Edge", circle),
        seam,
        degenerate,
        wall,
        base,
    ];
    expected.sort();
    let both = [(model, "real"), (publish(&fake, &cone), "fake")];
    for (model, kernel) in &both {
        let mut all: Vec<String> = names(model.element_map(&id("k0000001")).unwrap())
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        all.sort();
        assert_eq!(all, expected, "the cone on the {kernel} kernel");
    }
}

/// A stadium on xy: its lines na000001 at x = 10 (pa000001 (10, −3) to pa000002 (10, 3))
/// and na000002 at x = −10 (pa000003 to pa000004), and its arcs of radius 10, aa000001 over
/// the top about (0, 3) and aa000002 under the bottom about (0, −3).
fn stadium(id: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Stadium", "plane": "xy", "points": [{{"id": "pa000001", "x": 10, "y": -3, "construction": false}}, {{"id": "pa000002", "x": 10, "y": 3, "construction": false}}, {{"id": "pa000003", "x": -10, "y": 3, "construction": false}}, {{"id": "pa000004", "x": -10, "y": -3, "construction": false}}, {{"id": "pc000001", "x": 0, "y": 3, "construction": false}}, {{"id": "pc000002", "x": 0, "y": -3, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false}}], "circles": [], "arcs": [{{"id": "aa000001", "center": "pc000001", "start": "pa000002", "end": "pa000003", "construction": false}}, {{"id": "aa000002", "center": "pc000002", "start": "pa000004", "end": "pa000001", "construction": false}}], "constraints": []}}"#
    )
}

/// A point section `id`'s point at `centre`, on xy (moved up by [`at`]).
fn point_at(id: &str, centre: [f64; 2]) -> String {
    point(id).replace(
        r#""x": 0, "y": 0"#,
        &format!(r#""x": {}, "y": {}"#, centre[0], centre[1]),
    )
}

/// Sketches each at its height, and the loft of them in `order`, `ruled` or smooth.
fn lofted_in(sketches: &[(String, &str, f64)], order: &[&str], ruled: bool) -> Vec<String> {
    let mut features: Vec<String> = Vec::new();
    for (sketch, id, z) in sketches {
        features.extend(at(sketch.clone(), id, *z));
    }
    features.push(loft("loft", order, ruled, false));
    features
}

/// Every name of loft `k0000001`, sorted, as `model`'s map holds them.
fn all_names(model: &Model) -> Vec<String> {
    let mut all: Vec<String> = names(model.element_map(&id("k0000001")).unwrap())
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    all.sort();
    all
}

/// Every element of loft `k0000001` by its name, at its place: a face's centroid, an
/// edge's middle, a vertex's point.
fn places(model: &Model) -> std::collections::BTreeMap<String, [f64; 3]> {
    placed(model, "k0000001", |g| match g {
        Geometry::Face(face) => Some(face.centroid),
        Geometry::Edge(edge) => Some(edge.middle),
        Geometry::Vertex(point) => Some(*point),
    })
}

/// The errors a feature that failed for its references gives.
fn errors_of(model: &Model, feature: &str) -> Vec<silico_core::Error> {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => vec![error.clone()],
        Some(FeatureOutcome::Broken { errors, .. }) => errors.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

/// Whether the edge named `edge` is among the edges of the face named `face`, in built
/// feature `feature`'s topology as its kernel reported it.
fn bounds(model: &Model, feature: &str, face: &str, edge: &str) -> bool {
    let map = model.element_map(&id(feature)).unwrap();
    let (face, edge) = (
        map.element(&parsed(model, face)).unwrap(),
        map.element(&parsed(model, edge)).unwrap(),
    );
    let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&id(feature)) else {
        panic!("{feature} isn't built");
    };
    let topology = &built.history.as_ref().unwrap().topology;
    topology.face_edges[face.index as usize - 1].contains(&edge.index)
}

/// Each degenerate edge's name among `names`, `Edge(G <apex>, G <wall>)`, with its wall's.
fn degenerate(names: &[String]) -> Vec<(String, String)> {
    names
        .iter()
        .filter_map(|name| {
            let at = name.find(", G k0000001.loft.Face(")?;
            let wall = name.get(at + 4..name.len() - 1)?;
            Some((name.clone(), wall.to_string()))
        })
        .collect()
}

/// `text` read back as a name, each feature's type from `model`'s document.
fn parsed(model: &Model, text: &str) -> silico_core::naming::Name {
    silico_core::naming::Name::parse(text, &|f| {
        model
            .document()
            .features
            .iter()
            .find(|x| &x.id == f)
            .and_then(|x| silico_core::naming::Maker::of(&x.operation))
    })
    .unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn loft_name(kind: &str, sources: &str) -> String {
    format!("k0000001.loft.{kind}({sources})")
}

fn tip(sketch: &str) -> String {
    format!("G {sketch}.sketch.Vertex.pp000001")
}

fn corner_of(sketch: &str, k: usize) -> String {
    format!("G {sketch}.sketch.Vertex.pa00000{k}")
}

fn side_of(sketch: &str, k: usize) -> String {
    format!("G {sketch}.sketch.Edge.na00000{k}")
}

/// A point, a square 10, and a point at heights 0, 10, and 20, all centred on Z, lofted in
/// `order`, ruled or smooth.
fn point_square_point(order: &[&str], ruled: bool) -> Vec<String> {
    lofted_in(
        &[
            (point("s0000001"), "s0000001", 0.0),
            (
                square("s0000002", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000002",
                10.0,
            ),
            (point("s0000003"), "s0000003", 20.0),
        ],
        order,
        ruled,
    )
}

/// The ruled point, circle r 5, square 10 (on xy planes at 0, 10, and 20): the column after
/// `cause`'s, counter-clockwise about +Z, the loft's direction, by its cause: the circle's
/// vertex at 0°, then the square's corners pa000003 (45°), pa000004 (135°), pa000001
/// (225°), and pa000002 (315°).
fn pcs_next(cause: &str) -> String {
    let order = [
        "G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)".to_string(),
        corner_of("s0000003", 3),
        corner_of("s0000003", 4),
        corner_of("s0000003", 1),
        corner_of("s0000003", 2),
    ];
    let at = order.iter().position(|c| c == cause).unwrap();
    order[(at + 1) % order.len()].clone()
}

/// The names of a point, a square 10, and a point (s0000001, s0000002, s0000003), written
/// by hand from N14: ruled, eight walls, each by its apex and the square's side, four rim
/// edges, and eight side edges each from a corner to an apex, ends ordered by section as
/// `forward` runs; smooth, four walls by their sides alone, two degenerate edges a wall,
/// one at each apex, and four side edges from apex to apex, each with its corner as cause.
fn point_square_point_names(ruled: bool, forward: bool) -> Vec<String> {
    let (low, high) = ("s0000001", "s0000003");
    let mut names = vec![
        loft_name("Vertex", &tip(low)),
        loft_name("Vertex", &tip(high)),
    ];
    for k in 1..=4 {
        let (corner, side) = (corner_of("s0000002", k), side_of("s0000002", k));
        if ruled {
            names.extend([
                loft_name("Face", &format!("{}, {side}", tip(low))),
                loft_name("Face", &format!("{}, {side}", tip(high))),
                loft_name("Edge", &side),
                loft_name("Vertex", &corner),
            ]);
            names.extend([
                loft_name("Edge", &format!("{}, {corner}", tip(low))),
                loft_name("Edge", &format!("{}, {corner}", tip(high))),
            ]);
        } else {
            let wall = loft_name("Face", &side);
            let (first, last) = if forward { (low, high) } else { (high, low) };
            names.extend([
                loft_name("Edge", &format!("{}, G {wall}", tip(low))),
                loft_name("Edge", &format!("{}, G {wall}", tip(high))),
                loft_name("Edge", &format!("{}, {}, {corner}", tip(first), tip(last))),
                wall,
            ]);
        }
    }
    names.sort();
    names
}

/// A point-ended case: what it is, its features, its faces, edges, and vertices, its volume
/// by hand where it has a closed form, and its names by hand.
type Case = (
    &'static str,
    Vec<String>,
    (u32, u32, u32),
    Option<f64>,
    Vec<String>,
);

/// A loft run both ways: what it is, its features each way, and each side edge's name each
/// way.
type Reversed = (
    &'static str,
    Vec<String>,
    Vec<String>,
    Vec<(String, String)>,
);

#[test]
fn point_ended_lofts_name_each_wall_by_both_its_ends_and_each_degenerate_edge_by_its_apex() {
    // Fable's ruling within scheme 10 (docs/design/m2.7-naming.md, N14): a ruled wall by both
    // ends of its span, a face section's curve or a point section's point; a smooth wall by
    // its curves alone; a degenerate edge (both ends at one apex) by the apex and its one
    // wall, never `U` and a place. Each case's names written out by hand, its counts as the
    // real kernel's rule has them (a degenerate edge only where a curved piece meets a
    // point: a flat wall meets it at its corner alone), and its volume by hand where it has
    // a closed form; the real kernel and the fake give the same names.
    let real = engine();
    let fake = Recompute::new(silico_core::fake::FakeKernel::new(2).unwrap())
        .with_sketches(FakeSketches::new());
    let order = ["s0000001", "s0000002", "s0000003"];
    let square_at = |id: &str, z: f64| {
        (
            square(id, 10.0, [0.0, 0.0], 0.0, 0, false),
            id.to_string(),
            z,
        )
    };
    // Ruled point, circle r 5, square 10 at 0, 10, 20: the square's corners' rays cut the
    // circle at 45°, 135°, 225°, and 315°, and the circle's vertex's at 0° cuts the square's
    // side na000002, so five columns: five walls in the first span, each a piece of the
    // circle to the apex, named alike but for its two columns' causes, walked
    // counter-clockwise about the loft's direction, +Z (`pcs_next`); each a cone's piece and
    // so with a degenerate edge at the apex.
    let pcs = {
        let mut names: Vec<String> = Vec::new();
        let circle = "G s0000002.sketch.Edge.ca000001";
        let vertex = "G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";
        let low = tip("s0000001");
        let mut causes = vec![vertex.to_string()];
        causes.extend((1..=4).map(|k| corner_of("s0000003", k)));
        for cause in &causes {
            let wall = loft_name(
                "Face",
                &format!("{low}, {cause}, {}, {circle}", pcs_next(cause)),
            );
            names.push(loft_name("Edge", &format!("{low}, G {wall}")));
            names.push(wall);
        }
        // The second span's walls on the square's uncut sides, named by their two curves.
        let upper = |k: usize| loft_name("Face", &format!("{circle}, {}", side_of("s0000003", k)));
        let cut_side = |start: &str| {
            loft_name(
                "Face",
                &format!(
                    "{start}, {}, {circle}, {}",
                    pcs_next(start),
                    side_of("s0000003", 2)
                ),
            )
        };
        let lower = |cause: &str| {
            loft_name(
                "Face",
                &format!("{low}, {cause}, {}, {circle}", pcs_next(cause)),
            )
        };
        names.extend([
            loft_name("Vertex", &low),
            loft_name("Vertex", vertex),
            loft_name("Vertex", &format!("{vertex}, {}", side_of("s0000003", 2))),
            loft_name("Edge", &format!("{low}, {vertex}")),
            loft_name("Edge", &format!("{vertex}, {}", side_of("s0000003", 2))),
            loft_name("Face", "G s0000003.sketch.Face1"),
            cut_side(vertex),
            cut_side(&corner_of("s0000003", 2)),
            loft_name(
                "Edge",
                &format!("U {}, {}", cut_side(vertex), lower(vertex)),
            ),
            loft_name(
                "Edge",
                &format!(
                    "U {}, {}",
                    cut_side(&corner_of("s0000003", 2)),
                    lower(&corner_of("s0000003", 2))
                ),
            ),
            loft_name(
                "Edge",
                &format!(
                    "U k0000001.loft.Face(G s0000003.sketch.Face1), {}",
                    cut_side(vertex)
                ),
            ),
            loft_name(
                "Edge",
                &format!(
                    "U k0000001.loft.Face(G s0000003.sketch.Face1), {}",
                    cut_side(&corner_of("s0000003", 2))
                ),
            ),
        ]);
        for k in 1..=4 {
            let corner = corner_of("s0000003", k);
            names.extend([
                loft_name("Vertex", &corner),
                loft_name("Vertex", &format!("{corner}, {circle}")),
                loft_name("Edge", &format!("{low}, {corner}, {circle}")),
                loft_name("Edge", &format!("{corner}, {circle}")),
            ]);
            if k != 2 {
                names.extend([
                    upper(k),
                    loft_name("Edge", &side_of("s0000003", k)),
                    loft_name("Edge", &format!("U {}, {}", upper(k), lower(&corner))),
                ]);
            }
        }
        names.sort();
        names
    };
    // A square 10 ruled to a point, either way: its walls name the point; smooth (two
    // sections, which OCCT rules however asked) they don't.
    let single = |point_first: bool, ruled: bool| {
        let (square_end, apex) = if point_first {
            ("G s0000002.sketch.Face1", tip("s0000001"))
        } else {
            ("M s0000002.sketch.Face1", tip("s0000003"))
        };
        let mut names = vec![loft_name("Face", square_end), loft_name("Vertex", &apex)];
        for c in 1..=4 {
            let (corner, side) = (corner_of("s0000002", c), side_of("s0000002", c));
            let wall = if ruled {
                format!("{apex}, {side}")
            } else {
                side.clone()
            };
            let up = format!("{apex}, {corner}");
            names.extend([
                loft_name("Face", &wall),
                loft_name("Edge", &side),
                loft_name("Edge", &up),
                loft_name("Vertex", &corner),
            ]);
        }
        names.sort();
        names
    };
    let cases: Vec<Case> = vec![
        (
            "ruled point, square, point",
            point_square_point(&order, true),
            (8, 12, 6),
            // Two pyramids of base 100 and height 10.
            Some(2000.0 / 3.0),
            point_square_point_names(true, true),
        ),
        (
            "smooth point, square, point",
            point_square_point(&order, false),
            (4, 12, 2),
            None,
            point_square_point_names(false, true),
        ),
        (
            "smooth point, circle, point",
            lofted_in(
                &[
                    (point("s0000001"), "s0000001", 0.0),
                    (
                        circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
                        "s0000002",
                        10.0,
                    ),
                    (point("s0000003"), "s0000003", 20.0),
                ],
                &order,
                false,
            ),
            (1, 3, 2),
            None,
            {
                let wall = loft_name("Face", "G s0000002.sketch.Edge.ca000001");
                let mut names = vec![
                    loft_name("Edge", &format!("{}, G {wall}", tip("s0000001"))),
                    loft_name("Edge", &format!("{}, G {wall}", tip("s0000003"))),
                    loft_name(
                        "Edge",
                        &format!(
                            "{}, {}, G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)",
                            tip("s0000001"),
                            tip("s0000003")
                        ),
                    ),
                    loft_name("Vertex", &tip("s0000001")),
                    loft_name("Vertex", &tip("s0000003")),
                    wall,
                ];
                names.sort();
                names
            },
        ),
        (
            "ruled square, point",
            lofted_in(
                &[
                    (square_at("s0000002", 10.0).0, "s0000002", 10.0),
                    (point("s0000003"), "s0000003", 20.0),
                ],
                &["s0000002", "s0000003"],
                true,
            ),
            (5, 8, 5),
            Some(1000.0 / 3.0),
            single(false, true),
        ),
        (
            "ruled point, square",
            lofted_in(
                &[
                    (point("s0000001"), "s0000001", 0.0),
                    (square_at("s0000002", 10.0).0, "s0000002", 10.0),
                ],
                &["s0000001", "s0000002"],
                true,
            ),
            (5, 8, 5),
            Some(1000.0 / 3.0),
            single(true, true),
        ),
        (
            "smooth square, point",
            lofted_in(
                &[
                    (square_at("s0000002", 10.0).0, "s0000002", 10.0),
                    (point("s0000003"), "s0000003", 20.0),
                ],
                &["s0000002", "s0000003"],
                false,
            ),
            (5, 8, 5),
            Some(1000.0 / 3.0),
            single(false, false),
        ),
        (
            "ruled point, circle, square",
            lofted_in(
                &[
                    (point("s0000001"), "s0000001", 0.0),
                    (
                        circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
                        "s0000002",
                        10.0,
                    ),
                    (square_at("s0000003", 20.0).0, "s0000003", 20.0),
                ],
                &order,
                true,
            ),
            (11, 25, 11),
            // A cone, 25π · 10 / 3, and L6's prismatoid 10 high, (h/6)(A₀ + 4Aₘ + A₁) =
            // (10/3)(100 + 25π + 200√2/π) (its middle section's area by hand, as L6's).
            Some(250.0 * PI / 3.0 + 10.0 / 3.0 * (100.0 + 25.0 * PI + 200.0 * SQRT2 / PI)),
            pcs,
        ),
        (
            "ruled point, stadium",
            lofted_in(
                &[
                    (point("s0000001"), "s0000001", 0.0),
                    (stadium("s0000002"), "s0000002", 10.0),
                ],
                &["s0000001", "s0000002"],
                true,
            ),
            // Four columns, the stadium's own corners: a flat triangle to each line, a
            // piece of an oblique cone to each arc (so two degenerate edges, at the apex),
            // four side edges, and four rim edges. A cone of the stadium, 20 x 6 + 100π,
            // 10 high.
            (5, 10, 5),
            Some((120.0 + 100.0 * PI) * 10.0 / 3.0),
            {
                let low = tip("s0000001");
                let mut names = vec![
                    loft_name("Vertex", &low),
                    loft_name("Face", "G s0000002.sketch.Face1"),
                ];
                for k in 1..=4 {
                    let corner = corner_of("s0000002", k);
                    names.extend([
                        loft_name("Vertex", &corner),
                        loft_name("Edge", &format!("{low}, {corner}")),
                    ]);
                }
                for curve in ["na000001", "na000002", "aa000001", "aa000002"] {
                    let curve = format!("G s0000002.sketch.Edge.{curve}");
                    let wall = loft_name("Face", &format!("{low}, {curve}"));
                    if curve.contains(".aa") {
                        names.push(loft_name("Edge", &format!("{low}, G {wall}")));
                    }
                    names.extend([wall, loft_name("Edge", &curve)]);
                }
                names.sort();
                names
            },
        ),
    ];
    for (what, features, counts, volume, expected) in &cases {
        let model = publish(&real, features);
        let (v, f, e, n, valid) = built(&model, "k0000001");
        assert_eq!(
            (f, e, n, valid),
            (counts.0, counts.1, counts.2, true),
            "{what}"
        );
        if let Some(volume) = volume {
            near(what, v, *volume, 1e-9);
        }
        assert_eq!(&all_names(&model), expected, "{what} on the real kernel");
        let faked = publish(&fake, features);
        assert_eq!(&all_names(&faked), expected, "{what} on the fake kernel");
        // Each degenerate edge is an edge of the wall its name gives, on either kernel: not
        // another wall at the same apex. A curved piece beside a point has one, a flat
        // triangle none: the smooth point, square, point's four walls two each, the smooth
        // circle's one wall two, the ruled point, circle, square's five cone pieces one each.
        let curved = match *what {
            "smooth point, square, point" => 8,
            "smooth point, circle, point" => 2,
            "ruled point, circle, square" => 5,
            "ruled point, stadium" => 2,
            _ => 0,
        };
        assert_eq!(degenerate(expected).len(), curved, "{what}");
        for (edge, wall) in degenerate(expected) {
            for (kernel, model) in [("real", &model), ("fake", &faked)] {
                assert!(
                    bounds(model, "k0000001", &wall, &edge),
                    "{what} on the {kernel} kernel: {edge} isn't an edge of {wall}"
                );
            }
        }
        // Every name reads back as itself and finds its element.
        let map = model.element_map(&id("k0000001")).unwrap();
        for text in expected {
            let name = parsed(&model, text);
            assert_eq!(&name.to_string(), text);
            assert!(map.element(&name).is_some(), "{what}: {text}");
        }
    }

    // Each wall and degenerate edge where the hand puts it: the ruled point, square, point's
    // walls below the square's plane (z = 10) name the low point, those above the high one;
    // every degenerate edge lies at the apex it names.
    for ruled in [true, false] {
        let model = publish(&real, &point_square_point(&order, ruled));
        let map = model.element_map(&id("k0000001")).unwrap();
        for (name, at) in places(&model) {
            assert!(!map.is_unstable(&parsed(&model, &name)), "{name}");
            assert!(
                !name.contains('~') && !name.contains('/') && !name.contains("(U"),
                "{name}"
            );
            if ruled && name.starts_with("k0000001.loft.Face(G s0000001") {
                assert!(at[2] < 10.0, "{name}: {at:?}");
            }
            if ruled && name.starts_with("k0000001.loft.Face(G s0000003") {
                assert!(at[2] > 10.0, "{name}: {at:?}");
            }
            if name.contains(", G k0000001.loft.Face(") {
                let z = if name.starts_with("k0000001.loft.Edge(G s0000001") {
                    0.0
                } else {
                    20.0
                };
                assert!(close(at, [0.0, 0.0, z], 1e-9), "{name}: {at:?}");
            }
        }
    }
    // The old forms find nothing: the smooth wall's degenerate edges by their place among
    // its edges.
    let model = publish(&real, &point_square_point(&order, false));
    let map = model.element_map(&id("k0000001")).unwrap();
    for place in ["1/2", "2/2"] {
        let old = format!(
            "k0000001.loft.Edge(U{place} k0000001.loft.Face(G s0000002.sketch.Edge.na000001))"
        );
        assert!(map.element(&parsed(&model, &old)).is_none(), "{old}");
    }
}

#[test]
fn a_square_put_in_place_of_a_point_section_keeps_the_names_of_the_walls_to_the_other_point() {
    // Squares 20 and 10 and a point at 0, 10, and 20, ruled, then the first square made a
    // point: the walls from the square 10 to the high point name the point and the square's
    // sides, whatever is at the first span's other end, so each keeps its name and place.
    let engine = engine();
    let ends = |first: String| {
        publish(
            &engine,
            &lofted_in(
                &[
                    (first, "s0000001", 0.0),
                    (
                        square("s0000002", 10.0, [0.0, 0.0], 0.0, 0, false),
                        "s0000002",
                        10.0,
                    ),
                    (point("s0000003"), "s0000003", 20.0),
                ],
                &["s0000001", "s0000002", "s0000003"],
                true,
            ),
        )
    };
    let before = places(&ends(square("s0000001", 20.0, [0.0, 0.0], 0.0, 0, false)));
    let after = places(&ends(point("s0000001")));
    for k in 1..=4 {
        let wall = loft_name(
            "Face",
            &format!("{}, {}", tip("s0000003"), side_of("s0000002", k)),
        );
        let (a, b) = (before.get(&wall), after.get(&wall));
        assert!(
            a.zip(b).is_some_and(|(a, b)| close(*a, *b, 1e-9)),
            "{wall}: {a:?} {b:?}"
        );
    }
}

#[test]
fn a_point_ended_loft_run_the_other_way_renames_only_what_lists_two_sources_of_a_role() {
    // Fable's order (2026-12-13, N14): a name's sources by role (a point section's point,
    // then any other vertex, a curve, a face), then section, then name. Run the other way
    // ([s3, s2, s1]), a name keeps itself unless it lists two sources of one role from two
    // sections, is an end face, or is made from a renamed name; each rename is loud, no
    // name it had naming any element after. By hand, on the real and the fake kernel:
    // - a ruled point, square, point keeps all 8/12/6 names and places (its walls and side
    //   edges each list one apex, then one corner or curve);
    // - a smooth point, square, point renames its 4 side edges, `Edge(G low, G high, G
    //   corner)` listing its two points the other way;
    // - a smooth point, circle, point renames its seam alike;
    // - a ruled point, circle, square keeps 5 faces, 18 edges, and 11 vertices, and renames
    //   6 faces and 7 edges: the 5 walls between the circle and the square (two curves, or
    //   two causes and two curves), the square's end face (G, the last section's, now M, the
    //   first's), the circle's 5 arcs named from those walls above, and the cut side's 2
    //   halves named from the end face and a wall.
    let engine = engine();
    let fake = Recompute::new(silico_core::fake::FakeKernel::new(2).unwrap())
        .with_sketches(FakeSketches::new());
    let forward = ["s0000001", "s0000002", "s0000003"];
    let back = ["s0000003", "s0000002", "s0000001"];
    let (low, high) = (tip("s0000001"), tip("s0000003"));
    let circle_between = |order: &[&str], last: String, ruled: bool| {
        lofted_in(
            &[
                (point("s0000001"), "s0000001", 0.0),
                (
                    circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
                    "s0000002",
                    10.0,
                ),
                (last, "s0000003", 20.0),
            ],
            order,
            ruled,
        )
    };
    let vertex = "G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";
    let circle = "G s0000002.sketch.Edge.ca000001";
    // Each case: its two ways, and each name it renames, as named forward and back.
    let mut cases: Vec<Reversed> = Vec::new();
    for ruled in [true, false] {
        let renamed = if ruled {
            Vec::new()
        } else {
            (1..=4)
                .map(|k| {
                    let corner = corner_of("s0000002", k);
                    (
                        loft_name("Edge", &format!("{low}, {high}, {corner}")),
                        loft_name("Edge", &format!("{high}, {low}, {corner}")),
                    )
                })
                .collect()
        };
        cases.push((
            if ruled {
                "ruled point, square, point"
            } else {
                "smooth point, square, point"
            },
            point_square_point(&forward, ruled),
            point_square_point(&back, ruled),
            renamed,
        ));
    }
    cases.push((
        "smooth point, circle, point",
        circle_between(&forward, point("s0000003"), false),
        circle_between(&back, point("s0000003"), false),
        vec![(
            loft_name("Edge", &format!("{low}, {high}, {vertex}")),
            loft_name("Edge", &format!("{high}, {low}, {vertex}")),
        )],
    ));
    // The ruled point, circle, square's renames: its upper walls' curves swap their order,
    // the end face is the first section's, and what's named from them follows.
    let square_last = square("s0000003", 10.0, [0.0, 0.0], 0.0, 0, false);
    let lower = |cause: &str| {
        loft_name(
            "Face",
            &format!("{low}, {cause}, {}, {circle}", pcs_next(cause)),
        )
    };
    let end = |modified: bool| {
        loft_name(
            "Face",
            if modified {
                "M s0000003.sketch.Face1"
            } else {
                "G s0000003.sketch.Face1"
            },
        )
    };
    let side2 = side_of("s0000003", 2);
    // The cut side's halves between the circle and the square, from `start`'s column to the
    // next: run back, about −Z, walked the other way round, their curves swapped too.
    let cut_side = |start: &str, run: bool| {
        let end = pcs_next(start);
        if run {
            loft_name("Face", &format!("{start}, {end}, {circle}, {side2}"))
        } else {
            loft_name("Face", &format!("{end}, {start}, {side2}, {circle}"))
        }
    };
    let upper = |k: usize, run: bool| {
        let side = side_of("s0000003", k);
        if run {
            loft_name("Face", &format!("{circle}, {side}"))
        } else {
            loft_name("Face", &format!("{side}, {circle}"))
        }
    };
    let mut renamed = vec![(end(false), end(true))];
    for start in [vertex.to_string(), corner_of("s0000003", 2)] {
        renamed.push((cut_side(&start, true), cut_side(&start, false)));
        renamed.push((
            loft_name(
                "Edge",
                &format!("U {}, {}", cut_side(&start, true), lower(&start)),
            ),
            loft_name(
                "Edge",
                &format!("U {}, {}", cut_side(&start, false), lower(&start)),
            ),
        ));
        renamed.push((
            loft_name(
                "Edge",
                &format!("U {}, {}", end(false), cut_side(&start, true)),
            ),
            loft_name(
                "Edge",
                &format!("U {}, {}", end(true), cut_side(&start, false)),
            ),
        ));
    }
    for k in [1, 3, 4] {
        let corner = corner_of("s0000003", k);
        renamed.push((upper(k, true), upper(k, false)));
        renamed.push((
            loft_name("Edge", &format!("U {}, {}", upper(k, true), lower(&corner))),
            loft_name(
                "Edge",
                &format!("U {}, {}", upper(k, false), lower(&corner)),
            ),
        ));
    }
    cases.push((
        "ruled point, circle, square",
        circle_between(&forward, square_last.clone(), true),
        circle_between(&back, square_last, true),
        renamed,
    ));
    for (what, there, back_again, renamed) in &cases {
        let faces = renamed
            .iter()
            .filter(|(was, _)| was.starts_with("k0000001.loft.Face("))
            .count();
        let edges = renamed
            .iter()
            .filter(|(was, _)| was.starts_with("k0000001.loft.Edge("))
            .count();
        let expected = match *what {
            "ruled point, square, point" => (0, 0),
            "smooth point, square, point" => (0, 4),
            "smooth point, circle, point" => (0, 1),
            _ => (6, 7),
        };
        assert_eq!((faces, edges), expected, "{what}");
        for (kernel, engine_names) in [
            (
                "real",
                (
                    all_names(&publish(&engine, there)),
                    all_names(&publish(&engine, back_again)),
                ),
            ),
            (
                "fake",
                (
                    all_names(&publish(&fake, there)),
                    all_names(&publish(&fake, back_again)),
                ),
            ),
        ] {
            let (a, b) = engine_names;
            let mut after: Vec<String> = a
                .iter()
                .map(|name| match renamed.iter().find(|(was, _)| was == name) {
                    Some((_, now)) => now.clone(),
                    None => name.clone(),
                })
                .collect();
            after.sort();
            assert_eq!(b, after, "{what} run the other way on the {kernel} kernel");
            for (was, now) in renamed {
                assert!(a.contains(was), "{what} on the {kernel} kernel: no {was}");
                assert!(
                    !b.contains(was),
                    "{what} on the {kernel} kernel: {was} kept"
                );
                assert!(b.contains(now), "{what} on the {kernel} kernel: no {now}");
            }
        }
        // Each name, kept or renamed, at its place on the real kernel.
        let (a, b) = (
            places(&publish(&engine, there)),
            places(&publish(&engine, back_again)),
        );
        assert_eq!(a.len(), b.len(), "{what}");
        for (name, at) in &a {
            let now = renamed
                .iter()
                .find(|(was, _)| was == name)
                .map_or(name, |(_, now)| now);
            let moved = b
                .get(now)
                .unwrap_or_else(|| panic!("{what}: no {now}: {b:#?}"));
            assert!(close(*at, *moved, 1e-9), "{what}: {now}");
        }
    }
    // The point, square, point's names each way, written by hand, on both kernels.
    for ruled in [true, false] {
        for (order, forward_names) in [(&forward, true), (&back, false)] {
            let features = point_square_point(order, ruled);
            let hand = point_square_point_names(ruled, forward_names);
            for (kernel, names) in [
                ("real", all_names(&publish(&engine, &features))),
                ("fake", all_names(&publish(&fake, &features))),
            ] {
                assert_eq!(names, hand, "ruled {ruled}, {order:?}, the {kernel} kernel");
            }
        }
    }
    // A chamfer of 0.5 on the ruled loft's side edge from the low point to corner pa000001,
    // (0, 0, 0) to (-5, -5, 10), `Edge(G <low point>, G <corner>)` either way: built both
    // ways, valid, and the same. It's the solid cut by the plane through the two lines, one
    // in each wall at the edge, parallel to it and 0.5 from it (normal -(1, 1, 1)/sqrt 3,
    // 0.316228 from the origin), cutting off the edge's two ends and leaving a hexagon: 9
    // faces, 17 edges, and 10 vertices, of volume 665.1940527945421 and centre of mass
    // (0.0053329047757306, 0.0053329047757306, 10.0106658095515), by half-spaces and
    // tetrahedra in Python, no Silico code (/tmp/loft10/py/chamfer.py). Every side edge's
    // chamfer leaves that volume, by the pyramids' symmetry; the centre, moved off the
    // chamfered corner, says which edge it was.
    let edge = loft_name(
        "Edge",
        &format!("{}, {}", tip("s0000001"), corner_of("s0000002", 1)),
    );
    let chamfer = format!(
        r#"{{"id": "c0000001", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "k0000001", "edges": ["{edge}"], "size": {{"distance": 0.5}}}}"#
    );
    for order in [&forward, &back] {
        let mut features = point_square_point(order, true);
        features.push(chamfer.clone());
        let model = publish(&engine, &features);
        let (volume, f, e, v, valid) = built(&model, "c0000001");
        assert_eq!((f, e, v, valid), (9, 17, 10, true), "{order:?}");
        near("the chamfer", volume, 665.1940527945421, 1e-9);
        let Some(FeatureOutcome::Built {
            built: chamfered, ..
        }) = model.outcome(&id("c0000001"))
        else {
            panic!("{order:?}: the chamfer isn't built");
        };
        let centre = chamfered.summary().unwrap().center;
        assert!(
            close(
                centre,
                [0.0053329047757306, 0.0053329047757306, 10.0106658095515],
                1e-9
            ),
            "{order:?}: {centre:?}"
        );
    }
}

#[test]
fn a_side_edge_between_two_squares_is_renamed_loudly_when_they_swap() {
    // Squares 10 at z 0 and 10, ruled, a box: the side edge from the first's corner
    // pa000001 to the second's lists two corners, sources of one role, by section, so with
    // the sections swapped it's named with its ends swapped (N14's residual), and a chamfer
    // of 0.5 on it, which removes a prism of a right triangle with legs 0.5 along the edge's
    // 10, 1,000 - 10 x 0.5^2 / 2 = 998.75 left (its centre of mass off the box's by the
    // prism's 1.25 at (-5 + 1/6, -5 + 1/6, 5): 1.25 x (29/6) / 998.75 = 0.0060492282 in x
    // and y, at z 5), breaks as `reference_broken`, never re-pointed, the swapped edge its
    // first candidate.
    let engine = engine();
    let sketches = [
        (
            square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
            "s0000001",
            0.0,
        ),
        (
            square("s0000002", 10.0, [0.0, 0.0], 0.0, 0, false),
            "s0000002",
            10.0,
        ),
    ];
    let edge = loft_name(
        "Edge",
        &format!("{}, {}", corner_of("s0000001", 1), corner_of("s0000002", 1)),
    );
    let swapped = loft_name(
        "Edge",
        &format!("{}, {}", corner_of("s0000002", 1), corner_of("s0000001", 1)),
    );
    let chamfer = format!(
        r#"{{"id": "c0000001", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "k0000001", "edges": ["{edge}"], "size": {{"distance": 0.5}}}}"#
    );
    let mut there = lofted_in(&sketches, &["s0000001", "s0000002"], true);
    there.push(chamfer.clone());
    let model = publish(&engine, &there);
    let (volume, f, e, v, valid) = built(&model, "c0000001");
    assert_eq!((f, e, v, valid), (7, 15, 10, true));
    near("the chamfer", volume, 998.75, 1e-9);
    let Some(FeatureOutcome::Built {
        built: chamfered, ..
    }) = model.outcome(&id("c0000001"))
    else {
        panic!("the chamfer isn't built");
    };
    let centre = chamfered.summary().unwrap().center;
    let off = 1.25 * (29.0 / 6.0) / 998.75;
    assert!(close(centre, [off, off, 5.0], 1e-9), "{centre:?}");
    let mut back_again = lofted_in(&sketches, &["s0000002", "s0000001"], true);
    back_again.push(chamfer);
    let model = publish(&engine, &back_again);
    assert!(all_names(&model).contains(&swapped), "{swapped}");
    let errors = errors_of(&model, "c0000001");
    let [error] = errors.as_slice() else {
        panic!("{errors:?}");
    };
    assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
    assert_eq!(
        error.candidates().first().map(String::as_str),
        Some(swapped.as_str()),
        "{error:?}"
    );
}

/// The double pyramid's wall below the square's side na000001, from the low point.
fn lower_wall(low: &str) -> String {
    loft_name("Face", &format!("{}, {}", tip(low), side_of("s0000002", 1)))
}

/// A point at `low` (z = 0), the square 10 at `z`, and a point at the origin of z = 20,
/// sketches `low`, s0000002, and s0000003, ruled in `order`, and `more` after.
fn double_pyramid(low: &str, at: [f64; 2], z: f64, order: &[&str], more: &[String]) -> Vec<String> {
    let mut features = lofted_in(
        &[
            (point_at(low, at), low, 0.0),
            (
                square("s0000002", 10.0, [0.0, 0.0], 0.0, 0, false),
                "s0000002",
                z,
            ),
            (point("s0000003"), "s0000003", 20.0),
        ],
        order,
        true,
    );
    features.extend(more.iter().cloned());
    features
}

#[test]
fn a_shell_a_sketch_and_a_mirror_on_a_point_lofts_lower_wall_survive_reversal_and_moves() {
    // The double pyramid (a point, a square 10 at 10, a point at 20, ruled) and its wall
    // below the square's side na000001, `Face(G s0000001…pp000001, G s0000002…na000001)`:
    // shelled away inside, a sketch on it, and the loft mirrored about it, as drawn, with
    // the sections run the other way, the square moved to 12, and the low point moved to
    // (1, 0): the wall keeps its name, and each feature is on that wall, by hand.
    // - The sketch's plane is the wall's: through the low point and the corners (±5, -5, z),
    //   so square to (0, z, 5) (the cross product of the corners less the point, by hand):
    //   (0, 2, 1)/√5 with the square at 10, whichever way and wherever the point is on the
    //   x axis, and (0, 12, 5)/13 at 12. The opposite wall's is (0, -2, 1)/√5.
    // - The mirror is the loft and its copy, twice the loft's volume, 2 · 2,000/3, the copy
    //   wholly on the wall's far side; its box by hand, each vertex p reflected as
    //   p - 2((p - a) · m / |m|²) m, m the wall's normal above and a the low point: at 10,
    //   the top point (0, 0, 20) goes to (0, -16, 12) and the far corners (±5, 5, 10) to
    //   (±5, -11, 2), the near ones staying, so the box is x -5 to 5, y -16 to 5, and z 0 to
    //   20; at 12, the top point goes to (0, -2,400/169, 20 - 1,000/169) and the far corners
    //   to (±5, 5 - 2,880/169, 12 - 1,200/169), y from -2,400/169.
    // - The shell finds its face, but OCCT can't hollow a solid whose walls meet at a point
    //   (each a ruled Bezier patch with one side shrunk to it), wall 1 joined by
    //   intersection or by arc, or 0.5 joined by intersection: its refusal is the kernel's,
    //   never the reference's, OCCT's solid back unchanged, or, with the point moved and
    //   joined by intersection, not valid. What a shell 1 would give by hand, 325.589905 as
    //   drawn, 320.649667 with the square at 12, and 325.878592 with the point moved (by
    //   half-spaces and the divergence theorem in Python), is recorded for when it can.
    // Then the low point's sketch replaced in the loft by another's: each reference is
    // `reference_broken`, never re-pointed, offering the two walls on the same side, tied,
    // by name: the one above, then the one from the new point.
    let engine = engine();
    let shell = |low: &str, thickness: &str, join: &str| {
        super::shells::shell(
            "h0000001",
            "k0000001",
            &[&lower_wall(low)],
            thickness,
            "inside",
            join,
        )
    };
    let on = |low: &str| {
        format!(
            r#"{{"id": "s0000009", "type": "sketch", "v": 1, "name": "On the wall", "plane": {{"face": "{}", "x": "+x", "reversed": false}}, "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#,
            lower_wall(low)
        )
    };
    let mirror = |low: &str| {
        super::pattern_docs::mirror(
            "m0000001",
            "k0000001",
            r#"{"type": "solid"}"#,
            &lower_wall(low),
        )
    };
    let forward = ["s0000001", "s0000002", "s0000003"];
    let back = ["s0000003", "s0000002", "s0000001"];
    let at_10 = (
        [0.0, 2.0 / 5f64.sqrt(), 1.0 / 5f64.sqrt()],
        [[-5.0, -16.0, 0.0], [5.0, 5.0, 20.0]],
    );
    let at_12 = (
        [0.0, 12.0 / 13.0, 5.0 / 13.0],
        [[-5.0, -2400.0 / 169.0, 0.0], [5.0, 5.0, 20.0]],
    );
    for (what, at, z, order, (normal, bounds), moved) in [
        ("as drawn", [0.0, 0.0], 10.0, forward, at_10, false),
        ("run the other way", [0.0, 0.0], 10.0, back, at_10, false),
        ("the square at 12", [0.0, 0.0], 12.0, forward, at_12, false),
        (
            "the low point at (1, 0)",
            [1.0, 0.0],
            10.0,
            forward,
            at_10,
            true,
        ),
    ] {
        for (thickness, join) in [("1", "intersection"), ("1", "arc"), ("0.5", "intersection")] {
            let model = publish(
                &engine,
                &double_pyramid(
                    "s0000001",
                    at,
                    z,
                    &order,
                    &[shell("s0000001", thickness, join)],
                ),
            );
            let error = failure(&model, "h0000001");
            let refused = if moved && join == "intersection" {
                ErrorCode::InvalidResult
            } else {
                ErrorCode::KernelFailed
            };
            assert_eq!(
                error.code(),
                refused,
                "{what}, {thickness} {join}: {error:?}"
            );
            assert!(error.candidates().is_empty(), "{what}: {error:?}");
        }
        let model = publish(
            &engine,
            &double_pyramid("s0000001", at, z, &order, &[on("s0000001")]),
        );
        assert!(
            matches!(
                model.outcome(&id("s0000009")),
                Some(FeatureOutcome::Sketch(_))
            ),
            "{what}: {:?}",
            model.outcome(&id("s0000009"))
        );
        let frame = model.frame(&id("s0000009")).unwrap();
        let square = cross(frame.x, frame.y);
        assert!(
            (dot(square, normal).abs() - 1.0).abs() <= 1e-9,
            "{what}: {frame:?}"
        );
        let low = [at[0], at[1], 0.0];
        assert!(
            dot(sub(frame.origin, low), normal).abs() <= 1e-9,
            "{what}: {frame:?}"
        );
        let model = publish(
            &engine,
            &double_pyramid("s0000001", at, z, &order, &[mirror("s0000001")]),
        );
        near(what, built(&model, "m0000001").0, 4000.0 / 3.0, 1e-9);
        let Some(FeatureOutcome::Built {
            built: mirrored, ..
        }) = model.outcome(&id("m0000001"))
        else {
            panic!("{what}: the mirror isn't built");
        };
        let [lowest, highest] = mirrored.summary().unwrap().bounds.unwrap();
        assert!(
            close(lowest, bounds[0], 1e-6) && close(highest, bounds[1], 1e-6),
            "{what}: {lowest:?} {highest:?}"
        );
    }
    // The low point's sketch replaced in the loft by s0000004's, at the same place, s0000001
    // still drawn after it (so each name still reads, and only its look-up fails).
    let replaced = ["s0000004", "s0000002", "s0000003"];
    let offered = lower_wall("s0000004");
    let upper = loft_name(
        "Face",
        &format!("{}, {}", tip("s0000003"), side_of("s0000002", 1)),
    );
    for (feature, more) in [
        ("h0000001", shell("s0000001", "1", "intersection")),
        ("s0000009", on("s0000001")),
        ("m0000001", mirror("s0000001")),
    ] {
        let model = publish(
            &engine,
            &double_pyramid(
                "s0000004",
                [0.0, 0.0],
                10.0,
                &replaced,
                &[point("s0000001"), more],
            ),
        );
        let errors = errors_of(&model, feature);
        let [error] = errors.as_slice() else {
            panic!("{feature}: {errors:?}");
        };
        assert_eq!(
            error.code(),
            ErrorCode::ReferenceBroken,
            "{feature}: {error:?}"
        );
        // The two walls on the same side, below from the new point and above from the top
        // one, each share the side and lack the old point, so they tie, and the ranking,
        // which has no place to go by, lists them by name: the wall above first, then the
        // one from the new point.
        assert_eq!(
            error.candidates(),
            [upper.as_str(), offered.as_str()],
            "{feature}: {error:?}"
        );
        // Tied, and seen to be: both share the side and lack the old point alike.
        let [first, second] = error.ranking() else {
            panic!("{feature}: {error:?}");
        };
        assert_eq!(first, second, "{feature}: {error:?}");
        // Each shares the side and lacks the old point.
        assert_eq!(
            (first.shared.as_slice(), first.unshared.as_slice()),
            (
                ["s0000002.sketch.Edge.na000001".to_string()].as_slice(),
                ["s0000001.sketch.Vertex.pp000001".to_string()].as_slice()
            ),
            "{feature}: {error:?}"
        );
    }
}

/// A fake kernel's rebuild, for the names the real kernel's must match.
fn fake_engine() -> Recompute<silico_core::fake::FakeKernel> {
    Recompute::new(silico_core::fake::FakeKernel::new(2).unwrap())
        .with_sketches(FakeSketches::new())
}

/// Sketch `id` on a plane `z` above xy (`w<id's digits>`), its x along `x`, its plane
/// `reversed` or not.
fn framed(sketch: String, id: &str, z: f64, x: &str, reversed: bool) -> Vec<String> {
    let plane = format!("w{}", &id[1..]);
    vec![
        offset(&plane, z),
        sketch.replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "{plane}", "x": "{x}", "reversed": {reversed}}}"#),
        ),
    ]
}

/// Loft `k0000001` of `features` built on the real kernel, valid, its names those the fake
/// kernel gives, none holding `/`.
fn named_alike<F: Kernel + 'static>(
    real: &Recompute<KernelPool>,
    fake: &Recompute<F>,
    features: &[String],
    what: &str,
) -> (Arc<Model>, Vec<String>) {
    let model = publish(real, features);
    assert!(built(&model, "k0000001").4, "{what}: not valid");
    let names = all_names(&model);
    assert_eq!(
        all_names(&publish(fake, features)),
        names,
        "{what}: the fake kernel's names"
    );
    for name in &names {
        assert!(!name.contains('/'), "{what}: {name}");
    }
    (model, names)
}

/// `before` and `after` name the same elements at the same places on the real kernel
/// (1e-9), but for `renamed`'s, each named as it says before and after, no old name of
/// which names anything after; on the fake kernel, the same names.
fn renames<F: Kernel + 'static>(
    real: &Recompute<KernelPool>,
    fake: &Recompute<F>,
    before: &[String],
    after: &[String],
    renamed: &[(String, String)],
    what: &str,
) {
    renames_where(real, fake, before, after, renamed, |at| at, what);
}

/// As [`renames`], but each place after `moved`'s of the place before.
fn renames_where<F: Kernel + 'static>(
    real: &Recompute<KernelPool>,
    fake: &Recompute<F>,
    before: &[String],
    after: &[String],
    renamed: &[(String, String)],
    moved: fn([f64; 3]) -> [f64; 3],
    what: &str,
) {
    let (there, there_names) = named_alike(real, fake, before, what);
    let (here, here_names) = named_alike(real, fake, after, what);
    let mut expected: Vec<String> = there_names
        .iter()
        .map(|name| match renamed.iter().find(|(was, _)| was == name) {
            Some((_, now)) => now.clone(),
            None => name.clone(),
        })
        .collect();
    expected.sort();
    assert_eq!(here_names, expected, "{what}");
    for (was, now) in renamed {
        assert!(there_names.contains(was), "{what}: no {was}");
        assert!(!here_names.contains(was), "{what}: {was} kept");
        assert_ne!(was, now, "{what}");
    }
    let (a, b) = (places(&there), places(&here));
    assert_eq!(a.len(), b.len(), "{what}");
    for (name, at) in &a {
        let now = renamed
            .iter()
            .find(|(was, _)| was == name)
            .map_or(name, |(_, now)| now);
        let found = b
            .get(now)
            .unwrap_or_else(|| panic!("{what}: no {now}: {b:#?}"));
        assert!(
            close(moved(*at), *found, 1e-9),
            "{what}: {now}: {at:?} {found:?}"
        );
    }
}

/// A ruled point at the origin, circle r 5 at z 10, and square 10 at z 20, lofted in
/// `order`, the circle's and the square's planes framed as given: each its x, and whether
/// it's reversed.
fn point_circle_square_framed(
    order: &[&str],
    circle: (&str, bool),
    square_frame: (&str, bool),
) -> Vec<String> {
    let mut features = vec![point("s0000001")];
    features.extend(framed(
        circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
        "s0000002",
        10.0,
        circle.0,
        circle.1,
    ));
    features.extend(framed(
        square("s0000003", 10.0, [0.0, 0.0], 0.0, 0, false),
        "s0000003",
        20.0,
        square_frame.0,
        square_frame.1,
    ));
    features.push(loft("loft", order, true, false));
    features
}

/// The plane framing that leaves a sketch as drawn (x +X, facing +Z), or mirrors it in y: a
/// plane that's `reversed` turns its x with its normal (docs/ports/attacher.md, F1: n and x
/// flipped, y kept, as FreeCAD's `ZReverse` and `XReverse`), so the plane whose normal is −Z
/// and whose x is +X, its sketch's y the world's −y, is the reversed plane with its x along
/// −x.
fn frame_of(mirrored: bool) -> (&'static str, bool) {
    if mirrored {
        ("-x", true)
    } else {
        ("+x", false)
    }
}

/// The point, circle, square, its sketches [`frame_of`] in y or not.
fn point_circle_square(
    order: &[&str],
    circle_mirrored: bool,
    square_mirrored: bool,
) -> Vec<String> {
    point_circle_square_framed(order, frame_of(circle_mirrored), frame_of(square_mirrored))
}

/// The circle's vertex, s0000002's, in the point, circle, square.
const PCS_VERTEX: &str = "G s0000002.sketch.Vertex(U s0000002.sketch.Edge.ca000001)";

/// The circle's curve in the point, circle, square.
const PCS_CIRCLE: &str = "G s0000002.sketch.Edge.ca000001";

/// The square's corners pa000001..pa000004 in the world's counter-clockwise turn about +Z,
/// from the first at or after 0°: drawn as `square` draws them (from (−5, −5)
/// counter-clockwise), pa000003 at 45°, pa000004 at 135°, pa000001 at 225°, pa000002 at
/// 315°; [`frame_of`] in y (pa000001 at (−5, 5)), pa000002, pa000001, pa000004, pa000003;
/// reversed alone, its x turned (pa000001 at (5, −5)), pa000004, pa000003, pa000002,
/// pa000001.
const PLAIN: [usize; 4] = [3, 4, 1, 2];
const MIRRORED: [usize; 4] = [2, 1, 4, 3];
const TURNED: [usize; 4] = [4, 3, 2, 1];

/// The point, circle, square's five columns counter-clockwise about +Z from the circle's
/// vertex at 0°, its square's corners in `corners`' order (at 45°, 135°, 225°, 315°).
fn pcs_columns(corners: [usize; 4]) -> [String; 5] {
    let c = |k: usize| corner_of("s0000003", corners[k]);
    [PCS_VERTEX.to_string(), c(0), c(1), c(2), c(3)]
}

/// The wall from the point to the circle between columns `from` and `to`, in that order.
fn pcs_lower(from: &str, to: &str) -> String {
    loft_name(
        "Face",
        &format!("{}, {from}, {to}, {PCS_CIRCLE}", tip("s0000001")),
    )
}

/// The centroid of the piece of the cone from the apex at the origin to the circle r 5 at
/// z 10 between angles `a` and `b` (degrees, counter-clockwise): a cone's area element
/// grows as its radius, so its centroid is two thirds of the way down, at z 20/3 and radius
/// 10/3 times the mean of (cos θ, sin θ) over the arc, (sin b − sin a, cos a − cos b)/(b −
/// a): from 0° to 45°, (20√2/(3π), (40/(3π))(1 − √2/2)) = (3.001054387, 1.243077429).
fn cone_piece(a: f64, b: f64) -> [f64; 3] {
    let (a, b) = (a.to_radians(), b.to_radians());
    let r = 10.0 / 3.0 / (b - a);
    [
        r * (libm::sin(b) - libm::sin(a)),
        r * (libm::cos(a) - libm::cos(b)),
        20.0 / 3.0,
    ]
}

/// The half wall of a square's side x = 5 cut at y = 0, from (5, −5, z_s) to (5, 0, z_s),
/// ruled by parameter to the arc of radius 5 from 315° to 360° at z_c: S(u, t) = (1 − t)(5,
/// −5 + 5u, z_s) + t(5 cos θ, 5 sin θ, z_c), θ = (u − 1)π/4, its centroid ∬ S |S_u × S_t| /
/// ∬ |S_u × S_t| over the unit square, by Gauss–Legendre quadrature of 400 points in each of
/// u and t, in Python (no Silico code): x and −y the same for z_s = 10, z_c = 20 as for
/// z_s = 20, z_c = 10, z 14.796… and 15.203… (30 less it, z being linear in t).
const HALF_X: f64 = 4.763_346_838_597_378;
const HALF_Y: f64 = 2.181_943_268_428_478;
const HALF_UP: f64 = 14.796_270_776_751_25;
const HALF_DOWN: f64 = 15.203_729_223_248_745;

#[test]
fn an_alike_walls_causes_are_walked_about_the_lofts_direction_from_its_first_end() {
    // Fable's ruling (2026-12-13, N14): two walls named alike each add the causes of the two
    // columns it lies between, the one it starts from and then the one it ends at, walked
    // counter-clockwise about the loft's direction, the loft taken to run from the first of
    // the wall's two ends, as its name writes them, to the other. A ruled point at the
    // origin, circle r 5 at z 10, and square 10 at z 20 on a plane facing −Z, its x +X (a
    // reversed plane, its x along −x: see `frame_of`), so its corners pa000002 at 45°,
    // pa000001 at 135°, pa000004 at 225°, pa000003 at 315°, the circle's vertex V at 0°: the
    // five walls from the point to the circle, each a piece of a cone (`cone_piece`), walked
    // V, pa000002, pa000001, pa000004, pa000003 about +Z. Run as [s3, s2, s1], the loft runs
    // about −Z, but each wall's name writes the apex first, its last section's, so its walk
    // is turned round: the same names at the same places, and each degenerate edge at the
    // apex.
    let (real, fake) = (engine(), fake_engine());
    let [v, p2, p1, p4, p3] = pcs_columns(MIRRORED);
    let walls = [
        (pcs_lower(&v, &p2), cone_piece(0.0, 45.0)),
        (pcs_lower(&p2, &p1), cone_piece(45.0, 135.0)),
        (pcs_lower(&p1, &p4), cone_piece(135.0, 225.0)),
        (pcs_lower(&p4, &p3), cone_piece(225.0, 315.0)),
        (pcs_lower(&p3, &v), cone_piece(315.0, 360.0)),
    ];
    let mut seen: Vec<std::collections::BTreeMap<String, [f64; 3]>> = Vec::new();
    for order in [
        ["s0000001", "s0000002", "s0000003"],
        ["s0000003", "s0000002", "s0000001"],
    ] {
        let what = format!("{order:?}");
        let (model, names) = named_alike(
            &real,
            &fake,
            &point_circle_square(&order, false, true),
            &what,
        );
        let at = places(&model);
        for (wall, hand) in &walls {
            let found = at
                .get(wall)
                .unwrap_or_else(|| panic!("{what}: no {wall}: {names:#?}"));
            assert!(close(*found, *hand, 1e-9), "{what}: {wall}: {found:?}");
        }
        let degenerate = degenerate(&names);
        assert_eq!(degenerate.len(), 5, "{what}: {degenerate:#?}");
        for (edge, wall) in &degenerate {
            assert!(walls.iter().any(|(w, _)| w == wall), "{what}: {edge}");
            assert!(close(at[edge], [0.0, 0.0, 0.0], 1e-9), "{what}: {edge}");
            assert!(bounds(&model, "k0000001", wall, edge), "{what}: {edge}");
        }
        let mut kept = std::collections::BTreeMap::new();
        for (wall, _) in &walls {
            kept.insert(wall.clone(), at[wall]);
        }
        for (edge, _) in &degenerate {
            kept.insert(edge.clone(), at[edge]);
        }
        seen.push(kept);
    }
    let [forward, back] = seen.as_slice() else {
        panic!("{seen:?}");
    };
    assert_eq!(
        forward.keys().collect::<Vec<_>>(),
        back.keys().collect::<Vec<_>>()
    );
    for (name, at) in forward {
        assert!(close(*at, back[name], 1e-9), "{name}");
    }
}

#[test]
fn mirroring_the_first_face_sections_plane_alone_renames_nothing() {
    // The point, circle, square of the test before (the square's sketch mirrored), then the
    // circle's mirrored too: its vertex stays at 0°, so no column moves, and the walk, about
    // the loft's direction, isn't the circle's sketch's to turn: every name stays, at its
    // place (`renames` with none renamed).
    let (real, fake) = (engine(), fake_engine());
    let order = ["s0000001", "s0000002", "s0000003"];
    renames(
        &real,
        &fake,
        &point_circle_square(&order, false, true),
        &point_circle_square(&order, true, true),
        &[],
        "the circle's sketch mirrored",
    );
}

#[test]
fn mirroring_a_squares_plane_lofted_to_a_circle_mirrors_the_solid_and_renames_its_halves() {
    // A square 10 at z 10 ruled to a circle r 5 at z 20, then the square's sketch mirrored
    // in y (`frame_of`): the same solid, every name made of the square's own elements
    // mirrored with it, each place after the place before with y negated. The cut side
    // na000002's halves, walked counter-clockwise about +Z, the loft's direction, are
    // `(pa000002, V)` below the x axis and `(V, pa000003)` above it before (the square's
    // corners at 225°, 315°, 45°, 135° from pa000001), and `(pa000003, V)` below and `(V,
    // pa000002)` above after (at 135°, 45°, 315°, 225°): the two halves rename, loudly, and
    // so do the four edges named from them (each rim from its end face and a half), each at
    // its old place mirrored. The halves at (`HALF_X`, ∓`HALF_Y`, `HALF_UP`).
    //
    // The square's plane reversed alone turns its x too (F1), mirroring its sketch in x
    // (pa000001 at 315°, pa000002 at 225°, pa000003 at 135°, pa000004 at 45°): the circle's
    // vertex at 0° now cuts its side na000004 (pa000004 to pa000001), whose halves are
    // `(pa000001, V)` below the x axis and `(V, pa000004)` above, at the same places.
    let (real, fake) = (engine(), fake_engine());
    let features = |x: &str, reversed: bool| {
        let mut features = framed(
            square("s0000001", 10.0, [0.0, 0.0], 0.0, 0, false),
            "s0000001",
            10.0,
            x,
            reversed,
        );
        features.extend(framed(
            circles("s0000002", "xy", &[([0.0, 0.0], 5.0)]),
            "s0000002",
            20.0,
            "+x",
            false,
        ));
        features.push(loft("loft", &["s0000001", "s0000002"], true, false));
        features
    };
    let (vertex, circle) = seam_of("s0000002");
    let half = |from: &str, to: &str, side: usize| {
        loft_name(
            "Face",
            &format!("{from}, {to}, {}, {circle}", side_of("s0000001", side)),
        )
    };
    let corner = |k: usize| corner_of("s0000001", k);
    let mut renamed: Vec<(String, String)> = Vec::new();
    for (was, now) in [
        (half(&corner(2), &vertex, 2), half(&vertex, &corner(2), 2)),
        (half(&vertex, &corner(3), 2), half(&corner(3), &vertex, 2)),
    ] {
        for end in ["M s0000001.sketch.Face1", "G s0000002.sketch.Face1"] {
            let end = loft_name("Face", end);
            renamed.push((
                loft_name("Edge", &format!("U {end}, {was}")),
                loft_name("Edge", &format!("U {end}, {now}")),
            ));
        }
        renamed.push((was, now));
    }
    renames_where(
        &real,
        &fake,
        &features("+x", false),
        &features("-x", true),
        &renamed,
        |[x, y, z]| [x, -y, z],
        "the square's sketch mirrored",
    );
    let (before, _) = named_alike(&real, &fake, &features("+x", false), "before");
    let at = places(&before);
    for (name, hand) in [
        (half(&corner(2), &vertex, 2), [HALF_X, -HALF_Y, HALF_UP]),
        (half(&vertex, &corner(3), 2), [HALF_X, HALF_Y, HALF_UP]),
    ] {
        assert!(close(at[&name], hand, 1e-8), "{name}: {:?}", at[&name]);
    }

    let (turned, turned_names) = named_alike(&real, &fake, &features("+x", true), "reversed");
    let at = places(&turned);
    for (name, hand) in [
        (half(&corner(1), &vertex, 4), [HALF_X, -HALF_Y, HALF_UP]),
        (half(&vertex, &corner(4), 4), [HALF_X, HALF_Y, HALF_UP]),
    ] {
        let found = at
            .get(&name)
            .unwrap_or_else(|| panic!("no {name}: {turned_names:#?}"));
        assert!(close(*found, hand, 1e-8), "{name}: {found:?}");
    }
    for (was, _) in &renamed {
        assert!(!turned_names.contains(was), "{was} kept");
    }
}

/// A circle's vertex in sketch `s`, and the circle.
fn seam_of(s: &str) -> (String, String) {
    (
        format!("G {s}.sketch.Vertex(U {s}.sketch.Edge.ca000001)"),
        format!("G {s}.sketch.Edge.ca000001"),
    )
}

#[test]
fn a_seam_moved_across_another_leaves_no_wall_its_old_name() {
    // Circles r 5 at z 10, 20, and 30, ruled, their planes' x along +x, +y, and −x, so
    // their vertices V1, V2, V3 at 0°, 90°, and 180° cut each loop into three; each wall
    // of the first span joins the same two circles, so named alike, by its two columns
    // walked counter-clockwise about the loft's direction, +Z. Each a piece of the
    // cylinder of radius 5 between angles a and b, its centroid at z = 15 and radius 5
    // times (sin b − sin a, cos a − cos b)/(b − a): (V1, V2) at (10/π, 10/π), (V2, V3) at
    // (−10/π, 10/π), (V3, V1) at (0, −10/π). The middle plane's x then along −y, V2 at
    // 270°, past V3: (V1, V3) at (0, 10/π), (V3, V2) at (−10/π, −10/π), (V2, V1) at (10/π,
    // −10/π), none of the first three names left.
    let (real, fake) = (engine(), fake_engine());
    let features = |middle: &str| {
        let mut features = Vec::new();
        for (s, z, x) in [
            ("s0000001", 10.0, "+x"),
            ("s0000002", 20.0, middle),
            ("s0000003", 30.0, "-x"),
        ] {
            features.extend(framed(
                circles(s, "xy", &[([0.0, 0.0], 5.0)]),
                s,
                z,
                x,
                false,
            ));
        }
        features.push(loft(
            "loft",
            &["s0000001", "s0000002", "s0000003"],
            true,
            false,
        ));
        features
    };
    let (v1, c1) = seam_of("s0000001");
    let (v2, c2) = seam_of("s0000002");
    let (v3, _) = seam_of("s0000003");
    let wall = |from: &str, to: &str| loft_name("Face", &format!("{from}, {to}, {c1}, {c2}"));
    let t = 10.0 / PI;
    let mut first = Vec::new();
    for (middle, walls) in [
        (
            "+y",
            [
                (wall(&v1, &v2), [t, t, 15.0]),
                (wall(&v2, &v3), [-t, t, 15.0]),
                (wall(&v3, &v1), [0.0, -t, 15.0]),
            ],
        ),
        (
            "-y",
            [
                (wall(&v1, &v3), [0.0, t, 15.0]),
                (wall(&v3, &v2), [-t, -t, 15.0]),
                (wall(&v2, &v1), [t, -t, 15.0]),
            ],
        ),
    ] {
        let (model, names) = named_alike(&real, &fake, &features(middle), middle);
        let at = places(&model);
        for (wall, hand) in &walls {
            let found = at
                .get(wall)
                .unwrap_or_else(|| panic!("{middle}: no {wall}: {names:#?}"));
            assert!(close(*found, *hand, 1e-9), "{middle}: {wall}: {found:?}");
        }
        if first.is_empty() {
            first = walls.iter().map(|(w, _)| w.clone()).collect();
        } else {
            for wall in &first {
                assert!(!names.contains(wall), "{wall} kept");
            }
        }
    }
}

#[test]
fn a_loop_of_two_columns_names_its_two_walls_alike_and_unstable() {
    // Circles r 5 at z 10 and 20, ruled, their planes' x along +x and +y: two columns, the
    // vertices at 0° and 90°, so two walls between the same two, told apart by the walk's
    // way alone, which no name shows: their causes by section, then name (the builder's
    // order), so one name and its `~1`, both unstable (N3), and the rim arcs named from
    // them too, so a fillet on one is refused; the side edges and the vertices stay stable.
    // So in either order, with either plane reversed.
    let (real, fake) = (engine(), fake_engine());
    let features = |order: [&str; 2], reversed: [bool; 2]| {
        let mut features = Vec::new();
        for (s, z, x, reversed) in [
            ("s0000001", 10.0, "+x", reversed[0]),
            ("s0000002", 20.0, "+y", reversed[1]),
        ] {
            features.extend(framed(
                circles(s, "xy", &[([0.0, 0.0], 5.0)]),
                s,
                z,
                x,
                reversed,
            ));
        }
        features.push(loft("loft", &order, true, false));
        features
    };
    for order in [["s0000001", "s0000002"], ["s0000002", "s0000001"]] {
        for reversed in [[false, false], [true, false], [false, true]] {
            let what = format!("{order:?}, reversed {reversed:?}");
            let features = features(order, reversed);
            let (model, names) = named_alike(&real, &fake, &features, &what);
            let (first_vertex, first_circle) = seam_of(order[0]);
            let (last_vertex, last_circle) = seam_of(order[1]);
            let wall = loft_name(
                "Face",
                &format!("{first_vertex}, {last_vertex}, {first_circle}, {last_circle}"),
            );
            let again = format!("{wall}~1");
            let ends = [
                loft_name("Face", &format!("M {}.sketch.Face1", order[0])),
                loft_name("Face", &format!("G {}.sketch.Face1", order[1])),
            ];
            let faces: Vec<&String> = names
                .iter()
                .filter(|n| n.starts_with("k0000001.loft.Face("))
                .collect();
            let mut expected = vec![&wall, &again, &ends[0], &ends[1]];
            expected.sort();
            assert_eq!(faces, expected, "{what}");
            let map = model.element_map(&id("k0000001")).unwrap();
            for name in &names {
                let from_a_wall = name.contains(&wall[..]);
                assert_eq!(
                    map.is_unstable(&parsed(&model, name)),
                    from_a_wall,
                    "{what}: {name}"
                );
            }
            // Two rim arcs on each end, each named from a wall: four.
            let rims: Vec<&String> = names
                .iter()
                .filter(|n| n.starts_with("k0000001.loft.Edge(") && n.contains(&wall[..]))
                .collect();
            assert_eq!(rims.len(), 4, "{what}: {rims:#?}");
            let rim = rims
                .iter()
                .find(|n| n.contains(&ends[1][..]))
                .unwrap_or_else(|| panic!("{what}: {rims:#?}"));
            let mut filleted = features.clone();
            filleted.push(format!(
                r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "k0000001", "edges": ["{rim}"], "radius": 0.5}}"#
            ));
            let errors = errors_of(&publish(&real, &filleted), "f0000001");
            let [error] = errors.as_slice() else {
                panic!("{what}: {errors:?}");
            };
            assert_eq!(
                error.code(),
                ErrorCode::ReferenceBroken,
                "{what}: {error:?}"
            );
            assert!(
                error.message().contains("whose name is unstable"),
                "{what}: {error:?}"
            );
        }
    }
}

/// Sketch `id` on xy: a square 40 about the origin (corners pa000001.. from (−20, −20)
/// counter-clockwise, sides na000001..), and inside it `hole`'s members.
fn square_with(id: &str, hole: (&str, &str, &str)) -> String {
    let (points, lines, circles) = hole;
    polygon(
        id,
        "xy",
        &[[-20.0, -20.0], [20.0, -20.0], [20.0, 20.0], [-20.0, 20.0]],
    )
    .replace(
        r#"}], "lines": ["#,
        &format!(r#"}}{points}], "lines": [{lines}"#),
    )
    .replace(r#""circles": []"#, &format!(r#""circles": [{circles}]"#))
}

#[test]
fn a_square_hole_lofted_to_a_round_one_walks_its_cut_sides_halves_as_the_outer_loop() {
    // A square 40 with a square hole 10 at z 10, ruled to a square 40 with a round hole r 5
    // at z 20: the hole's loop cut into five columns (its corners, and the circle's vertex
    // at 0°, which cuts the side na000006, (5, −5) to (5, 5)). The two halves of that side's
    // wall, named alike, each by its two columns walked counter-clockwise about the loft's
    // direction, as an outer loop is, though a hole is sent clockwise: forward, about +Z,
    // `(pa000006, V)` below the x axis and `(V, pa000007)` above; run the other way, about
    // −Z, `(pa000007, V)` above and `(V, pa000006)` below, its curves swapped too. Each half
    // at (`HALF_X`, ∓`HALF_Y`, `HALF_UP`), the integral `HALF_X`'s comment gives.
    let (real, fake) = (engine(), fake_engine());
    let square_hole = square_with(
        "s0000001",
        (
            r#", {"id": "pa000005", "x": -5, "y": -5, "construction": false}, {"id": "pa000006", "x": 5, "y": -5, "construction": false}, {"id": "pa000007", "x": 5, "y": 5, "construction": false}, {"id": "pa000008", "x": -5, "y": 5, "construction": false}"#,
            r#"{"id": "na000005", "from": "pa000005", "to": "pa000006", "construction": false}, {"id": "na000006", "from": "pa000006", "to": "pa000007", "construction": false}, {"id": "na000007", "from": "pa000007", "to": "pa000008", "construction": false}, {"id": "na000008", "from": "pa000008", "to": "pa000005", "construction": false}, "#,
            "",
        ),
    );
    let round_hole = square_with(
        "s0000002",
        (
            r#", {"id": "pc000001", "x": 0, "y": 0, "construction": false}"#,
            "",
            r#"{"id": "ca000001", "center": "pc000001", "radius": 5, "construction": false}"#,
        ),
    );
    let (vertex, circle) = seam_of("s0000002");
    let side = side_of("s0000001", 6);
    let (p6, p7) = (corner_of("s0000001", 6), corner_of("s0000001", 7));
    let (x, y, z) = (HALF_X, HALF_Y, HALF_UP);
    for (order, curves, [below, above]) in [
        (
            ["s0000001", "s0000002"],
            format!("{side}, {circle}"),
            [format!("{p6}, {vertex}"), format!("{vertex}, {p7}")],
        ),
        (
            ["s0000002", "s0000001"],
            format!("{circle}, {side}"),
            [format!("{vertex}, {p6}"), format!("{p7}, {vertex}")],
        ),
    ] {
        let what = format!("{order:?}");
        let mut features = framed(square_hole.clone(), "s0000001", 10.0, "+x", false);
        features.extend(framed(round_hole.clone(), "s0000002", 20.0, "+x", false));
        features.push(loft("loft", &order, true, false));
        let (model, names) = named_alike(&real, &fake, &features, &what);
        let at = places(&model);
        for (name, hand) in [
            (loft_name("Face", &format!("{below}, {curves}")), [x, -y, z]),
            (loft_name("Face", &format!("{above}, {curves}")), [x, y, z]),
        ] {
            let found = at
                .get(&name)
                .unwrap_or_else(|| panic!("{what}: no {name}: {names:#?}"));
            assert!(close(*found, hand, 1e-8), "{what}: {name}: {found:?}");
        }
    }
}

/// Sketch `id` on xy: a circle r 20 about the origin (ca000001), and inside it a square 10
/// about the origin (corners pa000001.. from (−5, −5) counter-clockwise, sides na000001..).
fn circle_with_square(id: &str) -> String {
    polygon(
        id,
        "xy",
        &[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]],
    )
    .replace(
        r#"}], "lines": ["#,
        r#"}, {"id": "pc000001", "x": 0, "y": 0, "construction": false}], "lines": ["#,
    )
    .replace(
        r#""circles": []"#,
        r#""circles": [{"id": "ca000001", "center": "pc000001", "radius": 20, "construction": false}]"#,
    )
}

#[test]
fn a_round_loop_with_a_square_hole_names_each_corner_by_its_own_point() {
    // A circle r 20 with a square hole 10 at z 10, ruled to the same at z 20: the outer loop
    // a whole circle, sent with no point (its one vertex its edge's), then the hole's four
    // corners, sent as points. Each vertex is named by its own point, at its place: each
    // circle's vertex at (20, 0) (its x +X), each corner at (±5, ±5), at its sketch's
    // height; and each side edge by its two ends, a straight line between them, its middle
    // at z 15. On both kernels.
    let (real, fake) = (engine(), fake_engine());
    let mut features = framed(
        circle_with_square("s0000001"),
        "s0000001",
        10.0,
        "+x",
        false,
    );
    features.extend(framed(
        circle_with_square("s0000002"),
        "s0000002",
        20.0,
        "+x",
        false,
    ));
    features.push(loft("loft", &["s0000001", "s0000002"], true, false));
    let what = "a round loop with a square hole";
    let (model, _) = named_alike(&real, &fake, &features, what);
    let corners = [[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let mut hand: Vec<(String, [f64; 3])> = Vec::new();
    for (s, z) in [("s0000001", 10.0), ("s0000002", 20.0)] {
        hand.push((loft_name("Vertex", &seam_of(s).0), [20.0, 0.0, z]));
        for (k, [x, y]) in corners.iter().enumerate() {
            hand.push((loft_name("Vertex", &corner_of(s, k + 1)), [*x, *y, z]));
        }
    }
    let named: std::collections::BTreeSet<String> =
        vertices(&model, "k0000001").into_keys().collect();
    let expected: std::collections::BTreeSet<String> =
        hand.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(named, expected, "{what}");
    hand.push((
        loft_name(
            "Edge",
            &format!("{}, {}", seam_of("s0000001").0, seam_of("s0000002").0),
        ),
        [20.0, 0.0, 15.0],
    ));
    for (k, [x, y]) in corners.iter().enumerate() {
        hand.push((
            loft_name(
                "Edge",
                &format!(
                    "{}, {}",
                    corner_of("s0000001", k + 1),
                    corner_of("s0000002", k + 1)
                ),
            ),
            [*x, *y, 15.0],
        ));
    }
    at_hand(&model, &hand, 1e-9, what);
}

/// Circles r 5 at z 10, 20, and 30 (s0000001..3), lofted ruled or smooth in that order,
/// each plane framed as given: its x, and whether it's reversed.
fn three_circles(frames: [(&str, bool); 3], ruled: bool) -> Vec<String> {
    let mut features = Vec::new();
    for (k, (x, reversed)) in frames.into_iter().enumerate() {
        let s = format!("s000000{}", k + 1);
        features.extend(framed(
            circles(&s, "xy", &[([0.0, 0.0], 5.0)]),
            &s,
            10.0 * (k + 1) as f64,
            x,
            reversed,
        ));
    }
    features.push(loft(
        "loft",
        &["s0000001", "s0000002", "s0000003"],
        ruled,
        false,
    ));
    features
}

/// The centroid of the piece of the cylinder r 5 about Z between angles `a` and `b`
/// (degrees, counter-clockwise) at height `z` (its middle): radius 5 times the mean of
/// (cos θ, sin θ) over the arc, (sin b − sin a, cos a − cos b)/(b − a); from 0° to 90°,
/// (10/π, 10/π).
fn cylinder_piece(a: f64, b: f64, z: f64) -> [f64; 3] {
    let (a, b) = (a.to_radians(), b.to_radians());
    let r = 5.0 / (b - a);
    [
        r * (libm::sin(b) - libm::sin(a)),
        r * (libm::cos(a) - libm::cos(b)),
        z,
    ]
}

/// The three circles' alike walls by hand: for each span, its two curves and its middle's
/// height, each wall from column `from` to `to` (by their circles, 1, 2, 3) between
/// angles `a` and `b`.
fn three_circles_walls(
    spans: &[([usize; 2], f64)],
    walls: &[(usize, usize, f64, f64)],
) -> Vec<(String, [f64; 3])> {
    let vertex = |k: usize| seam_of(&format!("s000000{k}")).0;
    let curve = |k: usize| seam_of(&format!("s000000{k}")).1;
    let mut hand = Vec::new();
    for ([c, d], z) in spans {
        for &(from, to, a, b) in walls {
            hand.push((
                loft_name(
                    "Face",
                    &format!(
                        "{}, {}, {}, {}",
                        vertex(from),
                        vertex(to),
                        curve(*c),
                        curve(*d)
                    ),
                ),
                cylinder_piece(a, b, *z),
            ));
        }
    }
    hand
}

/// Each of `hand`'s names in `model`'s loft, at its place to `within`.
fn at_hand(model: &Model, hand: &[(String, [f64; 3])], within: f64, what: &str) {
    let at = places(model);
    for (name, place) in hand {
        let found = at
            .get(name)
            .unwrap_or_else(|| panic!("{what}: no {name}: {:#?}", at.keys()));
        assert!(close(*found, *place, within), "{what}: {name}: {found:?}");
    }
}

#[test]
fn three_circles_framed_any_way_for_the_same_seams_name_their_walls_alike() {
    // Circles r 5 at z 10, 20, and 30, ruled, their vertices V1 at 0°, V2 at 90°, V3 at
    // 270°, each framed either of the two ways that put it there: x +X facing +Z, or x −X
    // reversed (F1: a reversed plane turns its x), and so on. All eight framings give one
    // set of names, each wall at the place `cylinder_piece` gives: the walk is about the
    // loft's direction, +Z, which no plane's framing changes, so (V1, V2) from 0° to 90°,
    // (V2, V3) from 90° to 270°, (V3, V1) from 270° to 360°, in each span.
    let (real, fake) = (engine(), fake_engine());
    let hand = three_circles_walls(
        &[([1, 2], 15.0), ([2, 3], 25.0)],
        &[(1, 2, 0.0, 90.0), (2, 3, 90.0, 270.0), (3, 1, 270.0, 360.0)],
    );
    let ways = [
        [("+x", false), ("-x", true)],
        [("+y", false), ("-y", true)],
        [("-y", false), ("+y", true)],
    ];
    let mut first: Option<Vec<String>> = None;
    for n in 0..8 {
        let frames = [0, 1, 2].map(|k| ways[k][(n >> k) & 1]);
        let what = format!("{frames:?}");
        let (model, names) = named_alike(&real, &fake, &three_circles(frames, true), &what);
        at_hand(&model, &hand, 1e-9, &what);
        match &first {
            Some(first) => assert_eq!(&names, first, "{what}"),
            None => first = Some(names),
        }
    }
}

#[test]
fn a_circles_plane_reversed_moves_its_seam_and_renames_the_walls_it_moved_loudly() {
    // The port review's critical (2026-12-13): circles r 5 at z 10, 20, 30, their x +X, +Y,
    // −Y (seams at 0°, 90°, 270°), then the first's plane reversed: its x turned (F1), its
    // vertex V1 at 180°. Walked about the loft's direction, +Z, the columns run V2 (90°), V1
    // (180°), V3 (270°): the walls (V2, V1), (V1, V3), (V3, V2) in each span, where
    // `cylinder_piece` puts them, so none of the six old wall names is left, nor a rim arc
    // named from one, and a fillet on the first circle's rim arc from V1 to V2 breaks,
    // loudly. The same with the first's x along −X unreversed, name for name and place for
    // place. Smooth, alike, a wall from the first circle to the last, its middle at z 20.
    let (real, fake) = (engine(), fake_engine());
    let before = [("+x", false), ("+y", false), ("-y", false)];
    let after = [("+x", true), ("+y", false), ("-y", false)];
    let unreversed = [("-x", false), ("+y", false), ("-y", false)];
    for ruled in [true, false] {
        let spans: &[([usize; 2], f64)] = if ruled {
            &[([1, 2], 15.0), ([2, 3], 25.0)]
        } else {
            &[([1, 3], 20.0)]
        };
        let old = three_circles_walls(
            spans,
            &[(1, 2, 0.0, 90.0), (2, 3, 90.0, 270.0), (3, 1, 270.0, 360.0)],
        );
        let new = three_circles_walls(
            spans,
            &[
                (2, 1, 90.0, 180.0),
                (1, 3, 180.0, 270.0),
                (3, 2, -90.0, 90.0),
            ],
        );
        let what = format!("ruled {ruled}");
        let (there, there_names) = named_alike(&real, &fake, &three_circles(before, ruled), &what);
        at_hand(&there, &old, if ruled { 1e-9 } else { 1e-8 }, &what);
        // A smooth wall is OCCT's B-spline through the circles, the cylinder to about 1e-9.
        let within = if ruled { 1e-9 } else { 1e-8 };
        let (here, here_names) = named_alike(&real, &fake, &three_circles(after, ruled), &what);
        at_hand(&here, &new, within, &what);
        for (wall, _) in &old {
            for name in &here_names {
                assert!(!name.contains(&wall[..]), "{what}: {name} kept");
            }
        }
        // The same as the first's x along −X, unreversed.
        let (plain, plain_names) =
            named_alike(&real, &fake, &three_circles(unreversed, ruled), &what);
        assert_eq!(plain_names, here_names, "{what}");
        let (a, b) = (places(&here), places(&plain));
        for (name, at) in &a {
            assert!(close(*at, b[name], 1e-9), "{what}: {name}");
        }
        // A fillet on the first circle's rim arc from V1 to V2, built before, broken after.
        let rim = there_names
            .iter()
            .find(|n| {
                n.starts_with("k0000001.loft.Edge(U k0000001.loft.Face(M s0000001.sketch.Face1)")
                    && n.contains(&old[0].0[..])
            })
            .unwrap_or_else(|| panic!("{what}: {there_names:#?}"))
            .clone();
        let fillet = format!(
            r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Fillet", "base": "k0000001", "edges": ["{rim}"], "radius": 0.5}}"#
        );
        let with = |frames: [(&str, bool); 3]| {
            let mut features = three_circles(frames, ruled);
            features.push(fillet.clone());
            publish(&real, &features)
        };
        assert!(built(&with(before), "f0000001").4, "{what}");
        let errors = errors_of(&with(after), "f0000001");
        let [error] = errors.as_slice() else {
            panic!("{what}: {errors:?}");
        };
        assert_eq!(
            error.code(),
            ErrorCode::ReferenceBroken,
            "{what}: {error:?}"
        );
    }

    // The middle circle's plane reversed instead: V2 lands on V3 at 270°, two columns, so
    // two walls between the same two in each span, alike and unstable (N3), and the fillet
    // on the old rim arc broken.
    let toggled = [("+x", false), ("+y", true), ("-y", false)];
    let (model, names) = named_alike(&real, &fake, &three_circles(toggled, true), "toggled");
    let map = model.element_map(&id("k0000001")).unwrap();
    let walls: Vec<&String> = names
        .iter()
        .filter(|n| n.starts_with("k0000001.loft.Face(G s0000001.sketch.Vertex"))
        .collect();
    assert_eq!(walls.len(), 4, "{walls:#?}");
    for wall in walls {
        assert!(map.is_unstable(&parsed(&model, wall)), "{wall}");
    }
    // And with the last circle's x along −X (seams at 0°, 90°, 180°), the middle reversed
    // puts V2 at 270°: (V1, V3), (V3, V2), (V2, V1), where the seam test's −Y puts them.
    let seams = [("+x", false), ("+y", true), ("-x", false)];
    let (model, _) = named_alike(&real, &fake, &three_circles(seams, true), "seams");
    at_hand(
        &model,
        &three_circles_walls(
            &[([1, 2], 15.0)],
            &[
                (1, 3, 0.0, 180.0),
                (3, 2, 180.0, 270.0),
                (2, 1, 270.0, 360.0),
            ],
        ),
        1e-9,
        "seams",
    );
}

/// A point, circle, square's framing: what it is, its circle's and its square's planes (x,
/// reversed), its square's corners in turn about +Z, its circle's vertex's angle, and the
/// side that vertex cuts.
type Framing = (
    String,
    (&'static str, bool),
    (&'static str, bool),
    [usize; 4],
    f64,
    usize,
);

#[test]
fn the_point_circle_square_names_its_alike_walls_by_where_their_columns_are_however_framed() {
    // A ruled point at the origin, circle r 5 at z 10, and square 10 at z 20, its sections
    // in either order, the circle's and the square's sketches each as drawn or mirrored in
    // y (`frame_of`), and each plane reversed alone (its x turned too, F1). Each row's
    // columns counter-clockwise about +Z by hand, each by its angle: the circle's vertex V
    // at 0° (180° reversed alone), the square's corners at 45°, 135°, 225°, 315° in the
    // order `PLAIN`, `MIRRORED`, or `TURNED` gives. The walls from the point, each between
    // two columns in that order, `(G <apex>, G <from>, G <to>, G <circle>)` at
    // `cone_piece`'s place in either order (run back, the walk about −Z is turned round for
    // a wall to a last point's apex); the cut side's halves, between the circle and the
    // square, `(G <from>, G <to>, G <circle>, G <side>)` forward and `(G <to>, G <from>, G
    // <side>, G <circle>)` back (about −Z, from the square to the circle), at (±`HALF_X`,
    // ∓`HALF_Y`, `HALF_DOWN`), the side cut at x = 5 (V at 0°) na000002 as drawn or
    // mirrored, na000004 turned; at x = −5 (V at 180°), na000004. Only the walk about the
    // loft's direction names every row so: each sketch's own frame, the first face
    // section's, the loft's direction never turned, or one fixed way each fail a row.
    let (real, fake) = (engine(), fake_engine());
    let plain = ("+x", false);
    let turned = ("+x", true);
    let forward = ["s0000001", "s0000002", "s0000003"];
    let back = ["s0000003", "s0000002", "s0000001"];
    // Each row: its name, circle and square framings, its square's corner order, V's
    // angle, and its cut side.
    let mut rows: Vec<Framing> = Vec::new();
    for circle in [false, true] {
        for square_mirrored in [false, true] {
            rows.push((
                format!("circle mirrored {circle}, square mirrored {square_mirrored}"),
                frame_of(circle),
                frame_of(square_mirrored),
                if square_mirrored { MIRRORED } else { PLAIN },
                0.0,
                2,
            ));
        }
    }
    rows.push(("the square reversed".into(), plain, turned, TURNED, 0.0, 4));
    rows.push(("the circle reversed".into(), turned, plain, PLAIN, 180.0, 4));
    for (what, circle, square_frame, corners, seam, side) in &rows {
        // The columns by angle, counter-clockwise from 0°.
        let mut columns: Vec<(f64, String)> = vec![(*seam, PCS_VERTEX.to_string())];
        for (k, angle) in [45.0, 135.0, 225.0, 315.0].into_iter().enumerate() {
            columns.push((angle, corner_of("s0000003", corners[k])));
        }
        columns.sort_by(|a, b| a.0.total_cmp(&b.0));
        let side = side_of("s0000003", *side);
        let n = columns.len();
        for (order, run) in [(forward, true), (back, false)] {
            let mut hand = Vec::new();
            for i in 0..n {
                let (a, from) = &columns[i];
                let (b, to) = &columns[(i + 1) % n];
                let b = if *b <= *a { b + 360.0 } else { *b };
                hand.push((pcs_lower(from, to), cone_piece(*a, b)));
                // The halves beside V: the one into it, and the one out of it, at V's
                // angle turned from 0°.
                let turn = |[x, y, z]: [f64; 3]| {
                    if *seam == 0.0 { [x, y, z] } else { [-x, -y, z] }
                };
                let half = |from: &str, to: &str| {
                    if run {
                        loft_name("Face", &format!("{from}, {to}, {PCS_CIRCLE}, {side}"))
                    } else {
                        loft_name("Face", &format!("{to}, {from}, {side}, {PCS_CIRCLE}"))
                    }
                };
                if to == PCS_VERTEX {
                    hand.push((half(from, to), turn([HALF_X, -HALF_Y, HALF_DOWN])));
                }
                if from == PCS_VERTEX {
                    hand.push((half(from, to), turn([HALF_X, HALF_Y, HALF_DOWN])));
                }
            }
            let what = format!("{what}, {order:?}");
            let features = point_circle_square_framed(&order, *circle, *square_frame);
            let (model, _) = named_alike(&real, &fake, &features, &what);
            let at = places(&model);
            for (name, place) in &hand {
                let found = at
                    .get(name)
                    .unwrap_or_else(|| panic!("{what}: no {name}: {:#?}", at.keys()));
                let within = if name.contains(&format!("{}, G", tip("s0000001"))) {
                    1e-9
                } else {
                    1e-8
                };
                assert!(close(*found, *place, within), "{what}: {name}: {found:?}");
            }
        }
    }
}

#[test]
fn a_plane_reversed_alone_in_the_point_circle_square_keeps_the_walls_whose_columns_stay() {
    // The point, circle, square as drawn, then each plane reversed alone (F1: its x turned).
    // The circle's: its vertex to 180°, so the walls (pa000003, pa000004) and (pa000001,
    // pa000002) between columns that didn't move keep their names at their places, and so
    // do the walls on the square's uncut sides na000001 and na000003; (V, pa000003),
    // (pa000004, pa000001), (pa000002, V), and the halves of na000002 are gone, renamed
    // loudly, and (pa000004, V), (V, pa000001), (pa000002, pa000003) and na000004's halves
    // come in, where the test before puts them. The square's: its corners mirrored in x,
    // every wall from the point between corners relabelled, so none of the five kept.
    let (real, fake) = (engine(), fake_engine());
    let order = ["s0000001", "s0000002", "s0000003"];
    let plain = ("+x", false);
    let (before, before_names) = named_alike(
        &real,
        &fake,
        &point_circle_square_framed(&order, plain, plain),
        "as drawn",
    );
    let (after, after_names) = named_alike(
        &real,
        &fake,
        &point_circle_square_framed(&order, ("+x", true), plain),
        "the circle reversed",
    );
    let c = |k: usize| corner_of("s0000003", k);
    let v = PCS_VERTEX;
    let upper = |k: usize| loft_name("Face", &format!("{PCS_CIRCLE}, {}", side_of("s0000003", k)));
    let half = |from: &str, to: &str, k: usize| {
        loft_name(
            "Face",
            &format!("{from}, {to}, {PCS_CIRCLE}, {}", side_of("s0000003", k)),
        )
    };
    let (a, b) = (places(&before), places(&after));
    for kept in [
        pcs_lower(&c(3), &c(4)),
        pcs_lower(&c(1), &c(2)),
        upper(1),
        upper(3),
    ] {
        let there = a.get(&kept).unwrap_or_else(|| panic!("no {kept}"));
        let here = b.get(&kept).unwrap_or_else(|| panic!("{kept} not kept"));
        assert!(close(*there, *here, 1e-9), "{kept}");
    }
    for gone in [
        pcs_lower(v, &c(3)),
        pcs_lower(&c(4), &c(1)),
        pcs_lower(&c(2), v),
        half(&c(2), v, 2),
        half(v, &c(3), 2),
    ] {
        assert!(before_names.contains(&gone), "no {gone}");
        assert!(!after_names.contains(&gone), "{gone} kept");
    }
    for new in [
        pcs_lower(&c(4), v),
        pcs_lower(v, &c(1)),
        pcs_lower(&c(2), &c(3)),
        half(&c(4), v, 4),
        half(v, &c(1), 4),
    ] {
        assert!(after_names.contains(&new), "no {new}");
    }

    let (_, turned_names) = named_alike(
        &real,
        &fake,
        &point_circle_square_framed(&order, plain, ("+x", true)),
        "the square reversed",
    );
    let [_, p3, p4, p1, p2] = pcs_columns(PLAIN);
    for (from, to) in [(v, &p3[..]), (&p3, &p4), (&p4, &p1), (&p1, &p2), (&p2, v)] {
        let gone = pcs_lower(from, to);
        assert!(!turned_names.contains(&gone), "{gone} kept");
    }
}
