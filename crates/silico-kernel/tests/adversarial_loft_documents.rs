//! M6.L3's break-it run on the real kernel: lofts through the document that a confused
//! agent or a corrupted file would give it (docs/ports/loft.md, section 7). A point lofted
//! to a section with a bore, closed rings with bores, a section on a face found in its
//! round or never found, patterns and mirrors of lofts, a loft whose base swallows it or a
//! cut that misses, a neighbour whose arcs dip past a section's plane on a tilted plane,
//! and the gate's thousand sections smoothed. Every volume is worked by hand.

use super::sweeps::*;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use silico_core::ErrorCode;
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};

use super::pattern_docs::{direction, linear_as, mirror, names, of, polar};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(240);

const PI: f64 = std::f64::consts::PI;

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

/// A built feature's volume, faces, edges, vertices, and validity.
fn built(model: &Model, feature: &str) -> (f64, u32, u32, u32, bool) {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let s = built.summary().unwrap();
            (s.volume, s.faces, s.edges, s.vertices, s.valid)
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

fn near(what: &str, actual: f64, expected: f64, relative: f64) {
    assert!(
        (actual - expected).abs() <= relative * expected.abs(),
        "{what}: {actual} against {expected}"
    );
}

fn offset_from(id: &str, from: &str, distance: f64) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "offset", "from": "{from}", "distance": {distance}}}, "reversed": false}}"#
    )
}

/// `sketch`, drawn on xy, moved onto plane feature `plane`, its x along `x`.
fn on_as(sketch: String, plane: &str, x: &str) -> String {
    sketch.replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{plane}", "x": "{x}", "reversed": false}}"#),
    )
}

/// Sketch `id` at height `z`: on xy at 0, or on plane `w<id's digits>` `z` above.
fn at(sketch: String, id: &str, z: f64) -> Vec<String> {
    if z == 0.0 {
        return vec![sketch];
    }
    let plane = format!("w{}", &id[1..]);
    vec![offset_from(&plane, "xy", z), on_as(sketch, &plane, "+x")]
}

/// A square of side `side` centred at `centre`.
fn square_at(id: &str, side: f64, centre: [f64; 2]) -> String {
    let h = side / 2.0;
    rectangle(id, "xy", [centre[0] - h, centre[1] - h], side, side)
}

fn point_at(id: &str, at: [f64; 2]) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Point", "plane": "xy", "points": [{{"id": "pp000001", "x": {}, "y": {}, "construction": false}}], "lines": [], "circles": [], "arcs": [], "constraints": []}}"#,
        at[0], at[1]
    )
}

/// A square of side `side` about `centre` with a square hole of side `hole` about it.
fn framed(id: &str, side: f64, hole: f64, centre: [f64; 2]) -> String {
    let [x, y] = centre;
    let (s, h) = (side / 2.0, hole / 2.0);
    rectangles(
        id,
        "xy",
        &[[x - s, y - s, x + s, y + s], [x - h, y - h, x + h, y + h]],
    )
}

fn loft(kind: &str, base: Option<&str>, sections: &[&str], ruled: bool, closed: bool) -> String {
    let base = base.map_or(String::new(), |base| format!(r#""base": "{base}", "#));
    let sections: Vec<String> = sections.iter().map(|s| format!(r#""{s}""#)).collect();
    format!(
        r#"{{"id": "k0000001", "type": "{kind}", "v": 1, "name": "Loft", {base}"sections": [{}], "ruled": {ruled}, "closed": {closed}}}"#,
        sections.join(", ")
    )
}

/// A plane through Z at `angle` to xz, and `sketch` on it, its x along +z.
fn spoke(sketch: String, plane: &str, angle: f64) -> Vec<String> {
    vec![
        format!(
            r#"{{"id": "{plane}", "type": "plane", "v": 1, "name": "Plane", "method": {{"type": "angle", "from": "xz", "hinge": "z", "angle": {angle}}}, "reversed": false}}"#
        ),
        on_as(sketch, plane, "+z"),
    ]
}

/// Every element of `feature`'s map named, none unstable, no name on two elements.
fn named_once(model: &Model, feature: &str) {
    let map = model.element_map(&id(feature)).unwrap();
    let mut seen = std::collections::BTreeMap::<String, usize>::new();
    for (_, names) in map.iter() {
        for name in names {
            assert!(!map.is_unstable(name), "{feature}: {name} unstable");
            *seen.entry(name.to_string()).or_default() += 1;
        }
    }
    let twice: Vec<_> = seen.iter().filter(|(_, n)| **n > 1).collect();
    assert!(twice.is_empty(), "{feature}: {twice:#?}");
}

#[test]
fn a_point_lofted_to_a_section_with_a_bore_is_two_cones_or_refused_by_name() {
    // A circle r 10 with a bore r 5, 20 above an apex: the outer cone less the bore's cone,
    // (π/3) 20 (100 − 25) = 500π, either way round. Section 7 lets a point join a section
    // with a hole (only face sections must agree in holes); FreeCAD refuses it ("the same
    // amount of wires or vertices"). Either is fine if it is exact: a valid 500π solid, or
    // a refusal naming the section, never OCCT's failure or an invalid solid.
    for apex_first in [true, false] {
        let engine = engine();
        let ring = circles("s0000002", "xy", &[([0.0, 0.0], 10.0), ([0.0, 0.0], 5.0)]);
        let mut features = Vec::new();
        let order = if apex_first {
            features.push(point_at("s0000001", [0.0, 0.0]));
            features.extend(at(ring, "s0000002", 20.0));
            ["s0000001", "s0000002"]
        } else {
            features.push(ring);
            features.extend(at(point_at("s0000001", [0.0, 0.0]), "s0000001", 20.0));
            ["s0000002", "s0000001"]
        };
        features.push(loft("loft", None, &order, true, false));
        let model = publish(&engine, &features);
        match model.outcome(&id("k0000001")) {
            Some(FeatureOutcome::Built { .. }) => {
                let (volume, _, _, _, valid) = built(&model, "k0000001");
                assert!(valid, "{apex_first}");
                near(&format!("{apex_first}"), volume, 500.0 * PI, 1e-6);
                named_once(&model, "k0000001");
            }
            Some(FeatureOutcome::Failed(error)) => {
                // BREAKS: the core sends the loft, and the kernel's own check refuses it
                // ("a point section with sections that have a hole", parameter `sections`,
                // suggestion "change the value the message names"): no rule of section 7's
                // refuses it before the kernel, so the refusal names neither the loft's
                // section nor its sketch, unlike every other refusal of the rebuild's.
                assert_eq!(
                    error.code(),
                    ErrorCode::InvalidInput,
                    "{apex_first}: {error:?}"
                );
                assert!(
                    error
                        .parameter()
                        .is_some_and(|p| p.starts_with("sections.")),
                    "{apex_first}: {error:?}"
                );
                assert!(
                    error.message().starts_with("loft k0000001"),
                    "{apex_first}: {error:?}"
                );
            }
            other => panic!("{apex_first}: {other:?}"),
        }
    }
}

#[test]
fn a_closed_ruled_ring_of_framed_squares_is_its_wedges_less_its_bores() {
    // Squares 10 with square bores 4, centred 20 from Z on the spokes at 0°, 120°, and
    // 240°: each span sweeps every point of the section on a chord, sin 120° × 20 × (100 −
    // 16) a span, 3 × 20 × 84 × sin 120° = 4,364.768 in all (section 7's R3h), valid, and
    // every element named once.
    let engine = engine();
    let mut features = Vec::new();
    for (sketch, angle) in [("s0000001", 0.0), ("s0000002", 120.0), ("s0000003", -120.0)] {
        let plane = format!("w{}", &sketch[1..]);
        features.extend(spoke(
            framed(sketch, 10.0, 4.0, [0.0, -20.0]),
            &plane,
            angle,
        ));
    }
    features.push(loft(
        "loft",
        None,
        &["s0000001", "s0000002", "s0000003"],
        true,
        true,
    ));
    let model = publish(&engine, &features);
    let (volume, _, _, _, valid) = built(&model, "k0000001");
    assert!(valid);
    near(
        "framed ring",
        volume,
        3.0 * 20.0 * 84.0 * libm::sin(120f64.to_radians()),
        1e-9,
    );
    named_once(&model, "k0000001");
}

#[test]
fn a_closed_ruled_ring_of_three_circles_names_each_span_once() {
    // Circles r 5 centred 20 from Z on the three spokes: three walls, none named alike, and
    // the volume the chords sweep, 3 × 20 × 25π × sin 120°.
    let engine = engine();
    let mut features = Vec::new();
    for (sketch, angle) in [("s0000001", 0.0), ("s0000002", 120.0), ("s0000003", -120.0)] {
        let plane = format!("w{}", &sketch[1..]);
        features.extend(spoke(
            circles(sketch, "xy", &[([0.0, -20.0], 5.0)]),
            &plane,
            angle,
        ));
    }
    features.push(loft(
        "loft",
        None,
        &["s0000001", "s0000002", "s0000003"],
        true,
        true,
    ));
    let model = publish(&engine, &features);
    let (volume, _, _, _, valid) = built(&model, "k0000001");
    assert!(valid);
    near(
        "ring of circles",
        volume,
        3.0 * 20.0 * 25.0 * PI * libm::sin(120f64.to_radians()),
        1e-6,
    );
    named_once(&model, "k0000001");
}

#[test]
fn a_section_on_a_face_of_the_base_lofts_in_its_round_and_one_on_no_face_fails_promptly() {
    // A block 20 × 20 × 10 under xy (its top, Face6, at z 0), a square 10 on its top face,
    // a square 20 30 above, lofted from the block: 4,000 + 7,000.
    let block = box_at("b0000001", [-10.0, -10.0, -10.0], 20.0, 20.0, 10.0);
    let on_face = |face: &str| {
        rectangle("s0000001", "xy", [-5.0, -5.0], 10.0, 10.0).replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"face": "b0000001.box.{face}", "x": "+x", "reversed": false}}"#),
        )
    };
    let build = |face: &str| {
        let mut features = vec![block.clone(), on_face(face)];
        features.extend(at(
            rectangle("s0000002", "xy", [-10.0, -10.0], 20.0, 20.0),
            "s0000002",
            30.0,
        ));
        features.push(loft(
            "loft",
            Some("b0000001"),
            &["s0000001", "s0000002"],
            true,
            false,
        ));
        features
    };
    let engine = engine();
    let model = publish(&engine, &build("Face6"));
    let (volume, _, _, _, valid) = built(&model, "k0000001");
    assert!(valid);
    near("on the top face", volume, 11_000.0, 1e-9);
    // A face the block hasn't: the sketch fails as a broken reference, and the loft with it,
    // well inside the wait, never waiting on a round that can't come.
    let started = Instant::now();
    let model = publish(&engine, &build("Face99"));
    assert!(started.elapsed() < Duration::from_secs(60));
    match model.outcome(&id("k0000001")) {
        Some(FeatureOutcome::Blocked { on }) => assert_eq!(on.as_str(), "s0000001"),
        Some(FeatureOutcome::Failed(error)) => {
            assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
        }
        other => panic!("{other:?}"),
    }
}

/// The frustum of squares 10 and 20, 30 apart, centred at x `x`, and its loft (with `base`
/// if given, of `kind`).
fn frustum(kind: &str, base: Option<&str>, x: f64) -> Vec<String> {
    let mut features = vec![square_at("s0000001", 10.0, [x, 0.0])];
    features.extend(at(square_at("s0000002", 20.0, [x, 0.0]), "s0000002", 30.0));
    features.push(loft(kind, base, &["s0000001", "s0000002"], true, false));
    features
}

#[test]
fn patterns_and_mirrors_of_a_loft_copy_it_at_its_volume_and_name_every_copy_once() {
    let engine = engine();
    // Three along x 50 apart on a slab 140 × 40 × 5 under them (a pattern's copies must
    // meet its base): 28,000 + 3 × 7,000.
    let mut features = vec![box_at("b0000001", [-20.0, -20.0, -5.0], 140.0, 40.0, 5.0)];
    features.extend(frustum("loft", Some("b0000001"), 0.0));
    features.push(linear_as(
        "t0000001",
        "k0000001",
        &of("k0000001"),
        &[direction("x", "spacing", "50", 3)],
        "[]",
    ));
    let model = publish(&engine, &features);
    let (volume, _, _, _, valid) = built(&model, "t0000001");
    assert!(valid);
    near("linear", volume, 49_000.0, 1e-9);
    named_once(&model, "t0000001");
    // Four about Z on a slab 120 × 120 × 5, the frustum 40 out: 72,000 + 4 × 7,000.
    let mut features = vec![box_at("b0000001", [-60.0, -60.0, -5.0], 120.0, 120.0, 5.0)];
    features.extend(frustum("loft", Some("b0000001"), 40.0));
    features.push(polar(
        "t0000001",
        "k0000001",
        &of("k0000001"),
        "z",
        "360",
        4,
    ));
    let model = publish(&engine, &features);
    let (volume, _, _, _, valid) = built(&model, "t0000001");
    assert!(valid);
    near("polar", volume, 100_000.0, 1e-9);
    named_once(&model, "t0000001");
    // A block 100 × 40 × 40 from (−50, −20, −5), the frustum at x 20 cut from it and
    // mirrored in yz: 160,000 − 2 × 7,000.
    let mut features = vec![box_at("b0000001", [-50.0, -20.0, -5.0], 100.0, 40.0, 40.0)];
    features.extend(frustum("loft_cut", Some("b0000001"), 20.0));
    features.push(mirror("m0000001", "k0000001", &of("k0000001"), "yz"));
    let model = publish(&engine, &features);
    let (volume, _, _, _, valid) = built(&model, "m0000001");
    assert!(valid);
    near("mirrored cut", volume, 146_000.0, 1e-9);
    named_once(&model, "m0000001");
    // The cut's wall and its mirror's are both named, the copy's from the original's.
    let named = names(model.element_map(&id("m0000001")).unwrap());
    let wall =
        "k0000001.loft_cut.Face(G s0000001.sketch.Edge.na000001, G s0000002.sketch.Edge.na000001)";
    let walls: Vec<&String> = named
        .iter()
        .map(|(_, n)| n)
        .filter(|n| n.contains(wall))
        .collect();
    assert_eq!(walls.len(), 2, "{named:#?}");
}

#[test]
fn a_loft_inside_its_base_or_a_cut_that_misses_it_is_refused_in_the_lofts_words() {
    let engine = engine();
    // The frustum wholly inside a block 100 on a side: the fuse changes nothing.
    let mut features = vec![box_at(
        "b0000001",
        [-50.0, -50.0, -20.0],
        100.0,
        100.0,
        100.0,
    )];
    features.extend(frustum("loft", Some("b0000001"), 0.0));
    let error = failure(&publish(&engine, &features), "k0000001");
    assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
    assert!(error.message().contains("loft"), "{}", error.message());
    assert!(
        error.suggestion().is_some_and(|s| s.contains("loft")),
        "{error:?}"
    );
    // The cut 200 to the side of a block: it misses.
    let mut features = vec![box_at("b0000001", [190.0, -10.0, 0.0], 20.0, 20.0, 20.0)];
    features.extend(frustum("loft_cut", Some("b0000001"), 0.0));
    let error = failure(&publish(&engine, &features), "k0000001");
    assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
    assert!(
        error.suggestion().is_some_and(|s| s.contains("loft cut")),
        "{error:?}"
    );
    // The cut through a thin bar's middle: it leaves two pieces.
    let mut features = vec![box_at("b0000001", [-50.0, -2.0, 10.0], 100.0, 4.0, 4.0)];
    features.extend(frustum("loft_cut", Some("b0000001"), 0.0));
    let error = failure(&publish(&engine, &features), "k0000001");
    assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
    assert!(
        error.suggestion().is_some_and(|s| s.contains("one piece")),
        "{error:?}"
    );
}

/// A stadium on its sketch's origin: sides at x = ±10 from y = −3 to 3, a semicircle of
/// r 10 on each end, so its lowest and highest points, at y = ∓13, lie inside its arcs.
fn stadium(id: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "sketch", "v": 1, "name": "Stadium", "plane": "xy", "points": [{{"id": "pa000001", "x": 10, "y": -3, "construction": false}}, {{"id": "pa000002", "x": 10, "y": 3, "construction": false}}, {{"id": "pa000003", "x": -10, "y": 3, "construction": false}}, {{"id": "pa000004", "x": -10, "y": -3, "construction": false}}, {{"id": "pc000001", "x": 0, "y": 3, "construction": false}}, {{"id": "pc000002", "x": 0, "y": -3, "construction": false}}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}, {{"id": "na000002", "from": "pa000003", "to": "pa000004", "construction": false}}], "circles": [], "arcs": [{{"id": "aa000001", "center": "pc000001", "start": "pa000002", "end": "pa000003", "construction": false}}, {{"id": "aa000002", "center": "pc000002", "start": "pa000004", "end": "pa000001", "construction": false}}], "constraints": []}}"#
    )
}

#[test]
fn a_square_lofted_to_a_stadium_on_a_tilted_plane_is_valid() {
    // A square 20 on xy to the stadium on a plane tilted 30° about x and offset 30 along
    // its normal: no rule refuses it, and the real kernel builds it valid, of positive
    // volume, each element named once.
    let engine = engine();
    let mut features = vec![square_at("s0000001", 20.0, [0.0, 0.0])];
    features.push(r#"{"id": "w0000003", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "angle", "from": "xy", "hinge": "x", "angle": 30}, "reversed": false}"#.to_owned());
    features.push(offset_from("w0000004", "w0000003", 30.0));
    features.push(on_as(stadium("s0000002"), "w0000004", "+x"));
    for ruled in [true, false] {
        let mut features = features.clone();
        features.push(loft("loft", None, &["s0000001", "s0000002"], ruled, false));
        let model = publish(&engine, &features);
        let (volume, _, _, _, valid) = built(&model, "k0000001");
        assert!(valid && volume > 0.0, "{ruled}: {volume}");
        named_once(&model, "k0000001");
    }
}

#[test]
fn the_gates_thousand_sections_smoothed_build_or_are_refused_well_inside_the_wait() {
    // The gate passes a thousand sections (the kernel's cap); smoothed, OCCT approximates
    // one surface through them all. Squares 10, 1 apart: a prism 10 × 10 × 999.
    let engine = engine();
    let mut features = Vec::new();
    let mut ids = Vec::new();
    for k in 0..1000 {
        let sketch = format!("s{:07}", k + 1);
        features.extend(at(square_at(&sketch, 10.0, [0.0, 0.0]), &sketch, k as f64));
        ids.push(sketch);
    }
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    features.push(loft("loft", None, &ids, false, false));
    let started = Instant::now();
    let model = publish(&engine, &features);
    let took = started.elapsed();
    match model.outcome(&id("k0000001")) {
        Some(FeatureOutcome::Built { .. }) => {
            let (volume, _, _, _, valid) = built(&model, "k0000001");
            assert!(valid);
            near("a thousand", volume, 99_900.0, 1e-6);
        }
        Some(FeatureOutcome::Failed(error)) => {
            assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
            assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
        }
        other => panic!("{other:?}"),
    }
    assert!(took < Duration::from_secs(60), "{took:?}");
}

#[test]
fn a_loft_from_a_lofts_top_face_stacks_on_it() {
    // The frustum of squares 10 and 20, 30 apart; a square 20 sketched on its top face (the
    // last section's face, named as a pad's end) lofted to a square 10 30 above that, fused:
    // 7,000 twice. TestLoft's pad on a loft, a loft on a loft.
    let engine = engine();
    let mut features = frustum("loft", None, 0.0);
    features.push(
        square_at("s0000003", 20.0, [0.0, 0.0]).replace(
            r#""plane": "xy""#,
            r#""plane": {"face": "k0000001.loft.Face(G s0000002.sketch.Face1)", "x": "+x", "reversed": false}"#,
        ),
    );
    features.extend(at(
        square_at("s0000004", 10.0, [0.0, 0.0]),
        "s0000004",
        60.0,
    ));
    features.push(
        loft(
            "loft",
            Some("k0000001"),
            &["s0000003", "s0000004"],
            true,
            false,
        )
        .replacen(r#""id": "k0000001""#, r#""id": "k0000002""#, 1),
    );
    let model = publish(&engine, &features);
    let (volume, _, _, _, valid) = built(&model, "k0000002");
    assert!(valid);
    near("stacked", volume, 14_000.0, 1e-9);
    named_once(&model, "k0000002");
}

#[test]
fn a_thousand_smoothed_sections_that_swell_and_shrink_build_or_are_refused_well_inside_the_wait() {
    // Squares 10 and 14 by turns, 1 apart, smoothed: OCCT's one surface through a thousand
    // sections that never agree. Built valid of a volume between the two prisms', or refused
    // by name, in well under the kernel's minute.
    let engine = engine();
    let mut features = Vec::new();
    let mut ids = Vec::new();
    for k in 0..1000 {
        let sketch = format!("s{:07}", k + 1);
        let side = if k % 2 == 0 { 10.0 } else { 14.0 };
        features.extend(at(square_at(&sketch, side, [0.0, 0.0]), &sketch, k as f64));
        ids.push(sketch);
    }
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    features.push(loft("loft", None, &ids, false, false));
    let started = Instant::now();
    let model = publish(&engine, &features);
    let took = started.elapsed();
    match model.outcome(&id("k0000001")) {
        Some(FeatureOutcome::Built { .. }) => {
            let (volume, _, _, _, valid) = built(&model, "k0000001");
            assert!(valid);
            assert!(volume > 999.0 * 100.0 && volume < 999.0 * 196.0, "{volume}");
        }
        Some(FeatureOutcome::Failed(error)) => {
            assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
            assert_eq!(error.feature(), Some("k0000001"), "{error:?}");
        }
        other => panic!("{other:?}"),
    }
    assert!(took < Duration::from_secs(60), "{took:?}");
}
