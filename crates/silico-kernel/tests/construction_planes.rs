//! Planes 2 on the real kernel: construction planes placed by the rebuild from the faces,
//! edges, and vertices `describe` gives, what's built on them, and their references found
//! again or broken (docs/ports/construction-planes.md, sections 7.3, 7.4, and 7.8).
//!
//! Every expected value is the note's, worked by hand in closed forms (√3), never
//! through the code's own trigonometry: the pad is the 20 × 20 square
//! `s0000001` on xy padded 10, 4000 mm³; its top, z = 10, is
//! `p0000001.pad.Face(G s0000001.sketch.Face1)`, and its front top edge, over the square's
//! bottom side `na000001`, runs from (0, 0, 10) to (20, 0, 10). Sketches are solved as
//! stored (no constraints), by the fake sketch solver.

use super::sweeps::*;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_protocol::{EdgeCurve, SketchPlane};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(120);

/// The pad's top face and its front top edge (M3.6's names).
const TOP: &str = "p0000001.pad.Face(G s0000001.sketch.Face1)";
const FRONT: &str = "p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)";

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

/// The 20 × 20 square on xy, `s0000001`, padded `length`, `p0000001`.
fn pad_of_square(length: &str) -> [String; 2] {
    [
        rectangles("s0000001", "xy", &[[0.0, 0.0, 20.0, 20.0]]),
        pad("p0000001", None, "s0000001", &one_side(length)),
    ]
}

/// A plane `id` of `method`'s object, flipped if `reversed`.
fn plane(id: &str, method: &str, reversed: bool) -> String {
    format!(
        r#"{{"id": "{id}", "type": "plane", "v": 1, "name": "Plane", "method": {method}, "reversed": {reversed}}}"#
    )
}

/// A `w` × `h` rectangle from `at`, sketch `id`, on the plane feature `on`, its x `x`.
fn on_plane(id: &str, on: &str, x: &str, reversed: bool, at: [f64; 2], w: f64, h: f64) -> String {
    rectangle(id, "xy", at, w, h).replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"feature": "{on}", "x": "{x}", "reversed": {reversed}}}"#),
    )
}

/// A mirror `id` of the solid `base` about `about`.
fn mirror(id: &str, base: &str, about: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "mirror", "v": 1, "name": "Mirror", "base": "{base}", "copies": {{"type": "solid"}}, "plane": "{about}"}}"#
    )
}

fn summary(model: &Model, feature: &str) -> silico_protocol::ShapeSummary {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => built.summary().unwrap().clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

#[track_caller]
fn assert_near(got: f64, want: f64, tolerance: f64, what: &str) {
    assert!(
        (got - want).abs() <= tolerance,
        "{what}: {got} against {want}"
    );
}

#[track_caller]
fn assert_near3(got: [f64; 3], want: [f64; 3], tolerance: f64, what: &str) {
    for k in 0..3 {
        assert_near(got[k], want[k], tolerance, &format!("{what} [{k}]"));
    }
}

/// That `feature`'s solid is valid, measures `volume` (to 1e-9 of it), its centre of mass
/// at `center` (to 1e-9), and spans `low` to `high` (to 1e-7, OCCT's own tolerance, the
/// bounds being of its geometry).
#[track_caller]
fn assert_solid(
    model: &Model,
    feature: &str,
    volume: f64,
    center: [f64; 3],
    low: [f64; 3],
    high: [f64; 3],
) {
    let s = summary(model, feature);
    assert!(s.valid, "{feature} isn't valid");
    assert_near(
        s.volume,
        volume,
        1e-9 * volume,
        &format!("{feature}'s volume"),
    );
    assert_near3(s.center, center, 1e-9, &format!("{feature}'s centre"));
    let [l, h] = s.bounds.unwrap();
    assert_near3(l, low, 1e-7, &format!("{feature}'s low corner"));
    assert_near3(h, high, 1e-7, &format!("{feature}'s high corner"));
}

/// The plane `plane`'s normal and offset.
#[track_caller]
fn placed(model: &Model, plane: &str) -> ([f64; 3], f64) {
    let at = model
        .plane(&id(plane))
        .unwrap_or_else(|| panic!("{plane}: {:?}", model.outcome(&id(plane))));
    (at.normal, at.offset)
}

/// The sketch `sketch`'s frame: origin, x, y, and normal.
#[track_caller]
fn frame(model: &Model, sketch: &str) -> [[f64; 3]; 4] {
    let f = *model
        .frame(&id(sketch))
        .unwrap_or_else(|| panic!("{sketch}: {:?}", model.outcome(&id(sketch))));
    let plane = SketchPlane::Face(f);
    [
        plane.origin(),
        plane.x_axis(),
        plane.y_axis(),
        plane.normal(),
    ]
}

#[test]
fn the_pads_front_top_edge_runs_along_x_as_the_hand_values_take_it() {
    // What every angle and normal_to_edge case below rests on: the edge `describe` gives
    // for FRONT runs from (0, 0, 10) to (20, 0, 10), a line, 20 long. Its plane, normal to
    // it at 0.25: (5, 0, 10), n +X, d 5; its frame (5, 0, 0), +Y, +Z (F1's table for +X).
    let engine = engine();
    let [sketch, padded] = pad_of_square("10");
    let section = plane(
        "w0000001",
        &format!(r#"{{"type": "normal_to_edge", "edge": "{FRONT}", "at": 0.25}}"#),
        false,
    );
    let on = on_plane("s0000002", "w0000001", "+y", false, [0.0, 0.0], 1.0, 1.0);
    let model = publish(&engine, &[sketch, padded, section, on]);
    assert_eq!(placed(&model, "w0000001"), ([1.0, 0.0, 0.0], 5.0));
    assert_eq!(
        frame(&model, "s0000002"),
        [
            [5.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0]
        ]
    );
}

#[test]
fn a_rectangle_on_a_plane_at_30_degrees_to_the_top_is_padded_where_the_note_has_it() {
    // P13: the top turned 30° about the front top edge: n = cos 30° · Z + sin 30° · (X × Z)
    // = (0, −1/2, √3/2), and d = n · (0, 0, 10) = 5√3. The frame: o = n d =
    // (0, −5√3/2, 15/2), x +X, y = n × x = (0, √3/2, 1/2). A rectangle (0, 0) to (10, 4)
    // padded 5: 200 mm³, its centre o + 5x + 2y + 2.5n = (5, −3√3/2 − 5/4, 17/2 + 5√3/4),
    // its box the least and most of the eight corners o + {0, 10}x + {0, 4}y + {0, 5}n:
    // (0, −5√3/2 − 5/2, 15/2) to (10, −√3/2, 15/2 + 2 + 5√3/2).
    let engine = engine();
    let [sketch, padded] = pad_of_square("10");
    let angled = |reversed: bool| {
        plane(
            "w0000001",
            &format!(r#"{{"type": "angle", "from": "{TOP}", "hinge": "{FRONT}", "angle": 30}}"#),
            reversed,
        )
    };
    let on = on_plane("s0000002", "w0000001", "+x", false, [0.0, 0.0], 10.0, 4.0);
    let pad_on = pad("p0000002", None, "s0000002", &one_side("5"));
    let model = publish(
        &engine,
        &[
            sketch.clone(),
            padded.clone(),
            angled(false),
            on.clone(),
            pad_on.clone(),
        ],
    );
    let (n, d) = placed(&model, "w0000001");
    // Each unit vector's components within 4ε relative, d within 4ε · Σ|nⱼqⱼ| (the note's
    // 7.8), Σ|nⱼqⱼ| = 5√3 here.
    let eps = 4.0 * f64::EPSILON;
    assert_near3(n, [0.0, -0.5, SQRT3 / 2.0], eps, "n");
    assert_near(d, 5.0 * SQRT3, eps * 5.0 * SQRT3, "d");
    let [o, x, y, normal] = frame(&model, "s0000002");
    assert_near3(o, [0.0, -5.0 * SQRT3 / 2.0, 7.5], 1e-12, "origin");
    assert_eq!(x, [1.0, 0.0, 0.0]);
    assert_near3(y, [0.0, SQRT3 / 2.0, 0.5], eps, "y");
    assert_near3(normal, [0.0, -0.5, SQRT3 / 2.0], eps, "normal");
    assert_solid(
        &model,
        "p0000002",
        200.0,
        [5.0, -1.5 * SQRT3 - 1.25, 8.5 + 1.25 * SQRT3],
        [0.0, -2.5 * SQRT3 - 2.5, 7.5],
        [10.0, -SQRT3 / 2.0, 9.5 + 2.5 * SQRT3],
    );
    // As numbers: (5, −3.848076, 10.665064), (0, −6.830127, 7.5) to (10, −0.866025,
    // 13.830127).
    assert_near(summary(&model, "p0000002").center[1], -3.848_076, 1e-6, "y");
    // The `plane` read: the placement, and the frame of a sketch on it with `x` left out,
    // `+x` (n nearest Z), so s0000002's, stored `+x`, bit for bit.
    let read_matches = |model: &Model| {
        let read = silico_core::command::plane::read(model, &id("w0000001")).unwrap();
        let placed_read = read.placed.unwrap();
        assert_eq!(
            (placed_read.at.normal, placed_read.at.offset),
            placed(model, "w0000001")
        );
        assert_eq!(placed_read.default_x.word(), "+x");
        let drawn = placed_read.sketch_plane();
        let [o, x, y, normal] = frame(model, "s0000002");
        assert_eq!(
            (
                drawn.origin(),
                drawn.x_axis(),
                drawn.y_axis(),
                drawn.normal()
            ),
            (o, x, y, normal)
        );
    };
    read_matches(&model);
    // The plane reversed: n (0, 1/2, −√3/2), d −5√3, the same origin; the sketch's x +X as
    // stored, so its y = n × x = (0, −√3/2, −1/2), and the pad runs 5 along the flipped n:
    // its centre o + 5x + 2y + 2.5n = (5, −7√3/2 + 5/4, 13/2 − 5√3/4), its box (0,
    // −9√3/2, 15/2 − 2 − 5√3/2) to (10, −5√3/2 + 5/2, 15/2) — the note's (5, −4.812178,
    // 4.334936), (0, −7.794229, 1.169873) to (10, −1.830127, 7.5).
    let model = publish(&engine, &[sketch, padded, angled(true), on, pad_on]);
    let (n, d) = placed(&model, "w0000001");
    assert_near3(n, [0.0, 0.5, -SQRT3 / 2.0], eps, "n reversed");
    assert_near(d, -5.0 * SQRT3, eps * 5.0 * SQRT3, "d reversed");
    let [o, x, y, _] = frame(&model, "s0000002");
    assert_near3(o, [0.0, -5.0 * SQRT3 / 2.0, 7.5], 1e-12, "origin reversed");
    assert_eq!(x, [1.0, 0.0, 0.0]);
    assert_near3(y, [0.0, -SQRT3 / 2.0, -0.5], eps, "y reversed");
    assert_solid(
        &model,
        "p0000002",
        200.0,
        [5.0, -3.5 * SQRT3 + 1.25, 6.5 - 1.25 * SQRT3],
        [0.0, -4.5 * SQRT3, 5.5 - 2.5 * SQRT3],
        [10.0, -2.5 * SQRT3 + 2.5, 7.5],
    );
    assert_near(summary(&model, "p0000002").center[2], 4.334_936, 1e-6, "z");
    read_matches(&model);
}

#[test]
fn a_pad_mirrored_about_a_plane_is_whole_moves_with_the_plane_and_has_no_side() {
    // The 4000 pad mirrored whole about x = 20: the copy from x = 20 to 40 touches it, one
    // solid, 8000, centred (20, 10, 5). About x = 19: the copy from 18 to 38 overlaps the
    // pad by 2 · 20 · 10, 7600, centred (19, 10, 5) by symmetry. About x = 20 reversed:
    // 8000 and (20, 10, 5) again, a mirror having no side.
    let engine = engine();
    let [sketch, padded] = pad_of_square("10");
    let about = |distance: &str, reversed: bool| {
        plane(
            "w0000001",
            &format!(r#"{{"type": "offset", "from": "yz", "distance": {distance}}}"#),
            reversed,
        )
    };
    let mirrored = mirror("m0000001", "p0000001", "w0000001");
    let cases = [
        (
            "20",
            false,
            8000.0,
            20.0,
            [0.0, 0.0, 0.0],
            [40.0, 20.0, 10.0],
        ),
        (
            "19",
            false,
            7600.0,
            19.0,
            [0.0, 0.0, 0.0],
            [38.0, 20.0, 10.0],
        ),
        (
            "20",
            true,
            8000.0,
            20.0,
            [0.0, 0.0, 0.0],
            [40.0, 20.0, 10.0],
        ),
    ];
    for (distance, reversed, volume, x, low, high) in cases {
        let model = publish(
            &engine,
            &[
                sketch.clone(),
                padded.clone(),
                about(distance, reversed),
                mirrored.clone(),
            ],
        );
        // Built is one solid: copies off their base are refused (m6.0-patterns.md).
        assert_solid(&model, "m0000001", volume, [x, 10.0, 5.0], low, high);
    }
}

#[test]
fn a_pad_on_the_last_of_eleven_planes_40_degrees_apart_mirrored_about_it_is_whole() {
    // R8-H on the real kernel: planes w0000001 to w0000011, each at 40° about x to the one
    // before, the first to xy: 440°, so the last is xy turned 80° about x, its normal +Z
    // turned toward −Y, n = (0, −s, c), s = sin 80° and c = cos 80° (tables), through the
    // origin, d = 0. Its normal came out 4.5 ulps short of a unit, and the mirror about it
    // was refused, which FreeCAD builds. A sketch on it, x +X, has y = n × x = (0, c, s);
    // the rectangle (2, 1) to (8, 4) padded 5 along n, mirrored about the plane it's sketched
    // on: the copy padded 5 along −n, touching it, one solid, the rectangle 10 thick through
    // the plane, 6 · 3 · 10 = 180 mm³, centred at 5x + 2.5y = (5, 2.5c, 2.5s); its box the
    // least and most of the corners ux + vy + tn, u 2 to 8, v 1 to 4, t −5 to 5: y = vc − ts
    // from c − 5s to 4c + 5s, and z = vs + tc from s − 5c to 4s + 5c. Its area the two ends,
    // 2 · 18, and the sides, 18 · 10: 216. Unrefined, each side is the pad's and the copy's,
    // split at the plane: 8 sides and 2 ends, 10 faces; 4 edges round each end and round the
    // plane, and each corner's edge in two, 20 edges; 4 vertices at each end and at the
    // plane, 12.
    const S: f64 = 0.984_807_753_012_208_1;
    const C: f64 = 0.173_648_177_666_930_35;
    let mut features: Vec<String> = (1..=11)
        .map(|k| {
            let from = if k == 1 {
                "xy".to_owned()
            } else {
                format!("w{:07}", k - 1)
            };
            plane(
                &format!("w{k:07}"),
                &format!(r#"{{"type": "angle", "from": "{from}", "hinge": "x", "angle": 40}}"#),
                false,
            )
        })
        .collect();
    features.push(on_plane(
        "s0000002",
        "w0000011",
        "+x",
        false,
        [2.0, 1.0],
        6.0,
        3.0,
    ));
    features.push(pad("p0000002", None, "s0000002", &one_side("5")));
    features.push(mirror("m0000001", "p0000002", "w0000011"));
    let model = publish(&engine(), &features);
    assert_solid(
        &model,
        "m0000001",
        180.0,
        [5.0, 2.5 * C, 2.5 * S],
        [2.0, C - 5.0 * S, S - 5.0 * C],
        [8.0, 4.0 * C + 5.0 * S, 4.0 * S + 5.0 * C],
    );
    let whole = summary(&model, "m0000001");
    assert_near(whole.area, 216.0, 1e-9 * 216.0, "area");
    assert_eq!((whole.faces, whole.edges, whole.vertices), (10, 20, 12));
    let (n, d) = placed(&model, "w0000011");
    assert_near3(n, [0.0, -S, C], 1e-14, "n");
    assert_near(
        (n[1] * n[1] + n[2] * n[2]).sqrt(),
        1.0,
        4.0 * f64::EPSILON,
        "|n|",
    );
    assert_eq!(d, 0.0);
}

#[test]
fn a_plane_offset_from_the_pads_top_is_found_again_when_the_pad_grows_and_broken_when_its_face_goes()
 {
    // Offset 5 from the top: z = 15 on the pad 10 high, z = 17 on the pad 12 high; a 4 × 2
    // rectangle on it from (1, 1), padded 3, spans z 15 to 18, then 17 to 20.
    let engine = engine();
    let lid = plane(
        "w0000001",
        &format!(r#"{{"type": "offset", "from": "{TOP}", "distance": 5}}"#),
        false,
    );
    let on = on_plane("s0000002", "w0000001", "+x", false, [1.0, 1.0], 4.0, 2.0);
    let pad_on = pad("p0000002", None, "s0000002", &one_side("3"));
    for (length, z) in [("10", 15.0), ("12", 17.0)] {
        let [sketch, padded] = pad_of_square(length);
        let model = publish(
            &engine,
            &[sketch, padded, lid.clone(), on.clone(), pad_on.clone()],
        );
        assert_eq!(placed(&model, "w0000001"), ([0.0, 0.0, 1.0], z), "{length}");
        assert_solid(
            &model,
            "p0000002",
            24.0,
            [3.0, 2.0, z + 1.5],
            [1.0, 1.0, z],
            [5.0, 3.0, z + 3.0],
        );
    }
    // Offset 1 from the pad's right side, over the square's side na000002: x = 21. That
    // side deleted and another drawn in its place, na000005, the side face is
    // `reference_broken`, nothing taken for it, and the sketch on the plane and its pad are
    // blocked on the plane. It has no candidates, as a fillet's edge named by a deleted line
    // hasn't (M2.8): the new side's name shares no source with the old, and only an
    // element numbered by its kind, Face3, has a nearest.
    let side = "p0000001.pad.Face(G s0000001.sketch.Edge.na000002)";
    let beside = plane(
        "w0000001",
        &format!(r#"{{"type": "offset", "from": "{side}", "distance": 1}}"#),
        false,
    );
    let on = on_plane("s0000002", "w0000001", "+y", false, [1.0, 1.0], 4.0, 2.0);
    let [sketch, padded] = pad_of_square("10");
    let model = publish(
        &engine,
        &[
            sketch.clone(),
            padded.clone(),
            beside.clone(),
            on.clone(),
            pad_on.clone(),
        ],
    );
    assert_eq!(placed(&model, "w0000001"), ([1.0, 0.0, 0.0], 21.0));
    let redrawn = sketch.replace(r#""id": "na000002""#, r#""id": "na000005""#);
    let redrawn = {
        // na000005 last, as the document writes lines sorted by ID.
        let start = redrawn.find(r#"{"id": "na000005""#).unwrap();
        let end = start + redrawn[start..].find('}').unwrap() + 1;
        let line = redrawn[start..end].to_owned();
        let without = format!("{}{}", &redrawn[..start], &redrawn[end + 2..]);
        let close = without.find(r#"], "circles""#).unwrap();
        format!("{}, {line}{}", &without[..close], &without[close..])
    };
    let model = publish(&engine, &[redrawn, padded, beside, on, pad_on]);
    let Some(FeatureOutcome::Broken { errors, total: 1 }) = model.outcome(&id("w0000001")) else {
        panic!("{:?}", model.outcome(&id("w0000001")));
    };
    assert_eq!(errors[0].code(), ErrorCode::ReferenceBroken);
    assert_eq!(errors[0].parameter(), Some("method.from"));
    assert_eq!(errors[0].elements(), [side]);
    assert!(errors[0].candidates().is_empty(), "{:?}", errors[0]);
    assert_eq!(
        errors[0].message(),
        "method.from, \"p0000001.pad.Face(G s0000001.sketch.Edge\"…, names no face of the solids live at the plane's place: it isn't one of the faces they're made from, or an edit before this plane removed or remade it"
    );
    for user in ["s0000002", "p0000002"] {
        assert!(
            matches!(model.outcome(&id(user)), Some(FeatureOutcome::Blocked { on }) if on == &id("w0000001")),
            "{user}: {:?}",
            model.outcome(&id(user))
        );
    }
}

#[test]
fn a_plane_normal_to_a_cylinders_circle_at_a_quarter_is_square_to_it_there() {
    // A cylinder of radius 10 about +Z from the origin: its bottom circle starts at
    // (10, 0, 0) (OCCT's seam). A quarter of its length on, turned right-handed about the
    // circle's own normal a as `describe` gives it: a = +Z puts the point at (0, 10, 0),
    // where the tangent a × (p − c) is −X, so n −X and d = n · p = 0; a = −Z puts it at
    // (0, −10, 0), the tangent −X again ((−Z) × (−Y) = −X), so the same plane.
    let engine = engine();
    let cylinder = r#"{"id": "c0000001", "type": "cylinder", "v": 1, "name": "Pin", "position": [0, 0, 0], "radius": 10, "height": 5}"#;
    let probe = publish(&engine, &[cylinder.to_owned()]);
    let description = probe.description(&id("c0000001")).unwrap();
    let (index, axis) = description
        .edges
        .iter()
        .enumerate()
        .find_map(|(i, e)| match &e.curve {
            EdgeCurve::Circle { axis, .. } if axis.origin[2] == 0.0 => Some((i, axis.direction)),
            _ => None,
        })
        .unwrap();
    // At OCCT's 2π, so its y is sin 2π's rounding, −2.4e-15.
    let bottom = &description.edges[index];
    assert_near3(bottom.start, [10.0, 0.0, 0.0], 1e-14, "the circle's start");
    let section = plane(
        "w0000001",
        &format!(
            r#"{{"type": "normal_to_edge", "edge": "c0000001.cylinder.Edge{}", "at": 0.25}}"#,
            index + 1
        ),
        false,
    );
    let model = publish(&engine, &[cylinder.to_owned(), section]);
    let (n, d) = placed(&model, "w0000001");
    assert_near3(
        n,
        [-1.0, 0.0, 0.0],
        4.0 * f64::EPSILON,
        &format!("n, a {axis:?}"),
    );
    assert_near(d, 0.0, 1e-12, "d");
}

/// A pad on a box's top, a plane 2 above the pad's top, a plane 3 above that, and a sketch
/// on the second plane padded alone: a plane on a plane on a face of a pad of a sketch on a
/// face.
fn tower() -> Vec<String> {
    vec![
        box_at("b0000001", [0.0, 0.0, 0.0], 10.0, 10.0, 10.0),
        rectangle("s0000001", "xy", [1.0, 1.0], 4.0, 2.0).replace(
            r#""plane": "xy""#,
            r#""plane": {"face": "b0000001.box.Face6", "x": "+x", "reversed": false}"#,
        ),
        pad("p0000001", Some("b0000001"), "s0000001", &one_side("3")),
        plane(
            "w0000001",
            &format!(r#"{{"type": "offset", "from": "{TOP}", "distance": 2}}"#),
            false,
        ),
        plane(
            "w0000002",
            r#"{"type": "offset", "from": "w0000001", "distance": 3}"#,
            false,
        ),
        on_plane("s0000002", "w0000002", "+x", false, [2.0, 1.5], 1.0, 1.0),
        pad("p0000002", None, "s0000002", &one_side("1")),
    ]
}

/// What a rebuild of [`tower`] must give alike: the planes' and the sketches' bits, and
/// each pad's solid's bytes.
fn tower_bits(model: &Model) -> (Vec<u64>, Vec<Vec<u8>>) {
    let mut bits = Vec::new();
    for plane in ["w0000001", "w0000002"] {
        let (n, d) = placed(model, plane);
        bits.extend(n.iter().chain([&d]).map(|c| c.to_bits()));
    }
    for sketch in ["s0000001", "s0000002"] {
        bits.extend(frame(model, sketch).iter().flatten().map(|c| c.to_bits()));
    }
    let shapes = ["p0000001", "p0000002"]
        .iter()
        .map(|feature| match model.outcome(&id(feature)) {
            Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
            other => panic!("{feature}: {other:?}"),
        })
        .collect();
    (bits, shapes)
}

#[test]
fn a_plane_on_a_plane_on_a_face_of_a_pad_on_a_face_rebuilds_in_rounds_to_the_same_bytes() {
    // The box's top at z = 10; the pad on it 3 high, its top z = 13; the planes at 15 and
    // 18; the 1 × 1 square from (2, 1.5) on the second, padded 1: 1 mm³ from z = 18 to 19.
    // On one worker and on four, twice each, whichever finishes first: the same bits.
    let rebuild = |workers: usize| {
        let pool = KernelPool::start_workers(Path::new(WORKER), workers).unwrap();
        let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
        publish(&engine, &tower())
    };
    let first = rebuild(1);
    assert_eq!(placed(&first, "w0000001"), ([0.0, 0.0, 1.0], 15.0));
    assert_eq!(placed(&first, "w0000002"), ([0.0, 0.0, 1.0], 18.0));
    assert_solid(
        &first,
        "p0000002",
        1.0,
        [2.5, 2.0, 18.5],
        [2.0, 1.5, 18.0],
        [3.0, 2.5, 19.0],
    );
    let want = tower_bits(&first);
    for workers in [4, 1, 4] {
        assert_eq!(tower_bits(&rebuild(workers)), want, "{workers} workers");
    }
}

#[test]
fn a_sketch_on_a_plane_offset_0_from_xy_pads_to_the_solid_on_xy_byte_for_byte() {
    // Adapted from FreeCAD's TestPad.testSketchOnDatumPlane (section 7.8), a rectangle for
    // its slot plate (whose 6 faces a rectangle's match): a plane offset 0 from xy is
    // n +Z, d 0, and a sketch on it with x +X takes xy's frame, (0, 0, 0), +X, +Y; so a
    // 20 × 7 rectangle from (1, 2) padded 10 is the same solid as on xy, byte for byte:
    // 1400 mm³, 6 faces, from (1, 2, 0) to (21, 9, 10).
    let engine = engine();
    let pad_on = pad("p0000001", None, "s0000001", &one_side("10"));
    let on_xy = publish(
        &engine,
        &[
            rectangle("s0000001", "xy", [1.0, 2.0], 20.0, 7.0),
            pad_on.clone(),
        ],
    );
    let datum = plane(
        "w0000001",
        r#"{"type": "offset", "from": "xy", "distance": 0}"#,
        false,
    );
    let on_datum = publish(
        &engine,
        &[
            datum,
            on_plane("s0000001", "w0000001", "+x", false, [1.0, 2.0], 20.0, 7.0),
            pad_on,
        ],
    );
    assert_eq!(placed(&on_datum, "w0000001"), ([0.0, 0.0, 1.0], 0.0));
    assert_eq!(
        frame(&on_datum, "s0000001"),
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0]
        ]
    );
    let bytes = |model: &Model| match model.outcome(&id("p0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => built.shape.brep().as_bytes().to_vec(),
        other => panic!("{other:?}"),
    };
    assert_solid(
        &on_xy,
        "p0000001",
        1400.0,
        [11.0, 5.5, 5.0],
        [1.0, 2.0, 0.0],
        [21.0, 9.0, 10.0],
    );
    assert_eq!(summary(&on_datum, "p0000001").faces, 6);
    assert_eq!(bytes(&on_xy), bytes(&on_datum));
}
