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
use silico_core::fake::FakeSketches;
use silico_core::kernel::ElementKind;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};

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

fn publish(engine: &Recompute<KernelPool>, features: &[String]) -> Arc<Model> {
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
fn square(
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
fn lofted(sketches: Vec<(String, &str, f64)>, ruled: bool) -> Vec<String> {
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
    for (third, refused) in [(10.0, true), (19.5, true), (20.5, false)] {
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
            true,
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
