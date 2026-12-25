//! break-it on a two-sided pad's and pocket's sweep, on the real kernel: the kernel sweeps
//! it back, from `length`'s end to `length2`'s, as FreeCAD 1.1.3 does, and the core names
//! `length2`'s end `M` and `length`'s `G` whichever end that is
//! (docs/design/m3.6-sketch-features.md, S3 and S4). Random outlines on every plane, a
//! nanometre against a kilometre, an extent changed from form to form on a warm engine, a
//! pocket of two regions, a tilted plane turned over, and an end that leaves the base.
//!
//! Every place is worked by hand: a feature's direction `d` is its sketch's normal for a pad
//! and against it for a pocket, so its `G` end is `length` along `d` and its `M` end
//! `length2` against it. Sketches are solved as stored, by the fake sketch solver.

use super::rebuilt::{HANG, engine};
use super::sweeps::*;

use std::sync::Arc;

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::kernel::ElementKind;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_protocol::{EdgeDescription, FaceDescription, Surface};

fn publish(engine: &Recompute<KernelPool>, features: &[String]) -> Arc<Model> {
    let features: Vec<&str> = features.iter().map(String::as_str).collect();
    match engine.start(checked_document(&features)).wait_timeout(HANG) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the rebuild didn't finish in {HANG:?}"),
    }
}

/// `nm` nanometres as the document writes them, in millimetres.
fn millimetres(nm: u64) -> String {
    let text = format!("{}.{:06}", nm / 1_000_000, nm % 1_000_000);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn two_sides(length: &str, length2: &str) -> String {
    format!(r#"{{"type": "two_sides", "length": {length}, "length2": {length2}}}"#)
}

fn symmetric(length: &str) -> String {
    format!(r#"{{"type": "symmetric", "length": {length}}}"#)
}

/// The element of `feature`'s solid called `name`: its number among its kind, from 0.
#[track_caller]
fn numbered(model: &Model, feature: &str, kind: ElementKind, name: &str) -> usize {
    let map = model
        .element_map(&id(feature))
        .unwrap_or_else(|| panic!("{feature}: {:?}", model.outcome(&id(feature))));
    let Some((element, _)) = map
        .iter()
        .find(|(_, names)| names.iter().any(|n| n.to_string() == name))
    else {
        panic!("no {name} in {feature}'s solid");
    };
    assert_eq!(element.kind, kind, "{name}");
    element.index as usize - 1
}

#[track_caller]
fn vertex(model: &Model, feature: &str, name: &str) -> [f64; 3] {
    let n = numbered(model, feature, ElementKind::Vertex, name);
    model.description(&id(feature)).unwrap().vertices[n]
}

#[track_caller]
fn edge(model: &Model, feature: &str, name: &str) -> EdgeDescription {
    let n = numbered(model, feature, ElementKind::Edge, name);
    model.description(&id(feature)).unwrap().edges[n].clone()
}

#[track_caller]
fn face(model: &Model, feature: &str, name: &str) -> FaceDescription {
    let n = numbered(model, feature, ElementKind::Face, name);
    model.description(&id(feature)).unwrap().faces[n].clone()
}

#[track_caller]
fn volume(model: &Model, feature: &str) -> f64 {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let s = built.summary().unwrap();
            assert!(s.valid, "{feature}: {s:?}");
            s.volume
        }
        other => panic!("{feature}: {other:?}"),
    }
}

fn near(a: [f64; 3], b: [f64; 3], within: f64) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= within)
}

/// Where the place `t` along a plane's normal from its point (`u`, `v`) is, by the plane's x,
/// y, and normal, its origin the model's.
fn placed([x, y, n]: [[f64; 3]; 3], [u, v]: [f64; 2], t: f64) -> [f64; 3] {
    std::array::from_fn(|k| u * x[k] + v * y[k] + t * n[k])
}

/// An origin plane's x, y, and normal: +X and +Y about +Z, +X and +Z about −Y, and +Y and +Z
/// about +X (docs/ports/profile.md).
fn axes(plane: &str) -> [[f64; 3]; 3] {
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    match plane {
        "xy" => [x, y, z],
        "xz" => [x, z, [0.0, -1.0, 0.0]],
        "yz" => [y, z, x],
        other => panic!("{other}"),
    }
}

/// That `feature`, a `kind` of the polygon `corners`, whole in its base or on none, has each
/// end where its extent puts it: its `G` end `length` along `d` and its `M` end `length2`
/// against it, `d` the normal times `sign`; every face, edge, and vertex by its name; and
/// each side edge running from `length`'s end.
fn ends_are_where_the_extent_puts_them(
    model: &Model,
    (feature, kind): (&str, &str),
    axes: [[f64; 3]; 3],
    corners: &[[f64; 2]],
    [length, length2]: [f64; 2],
    sign: f64,
) -> Result<(), TestCaseError> {
    let by = |shape: &str, letter: &str, source: String| {
        format!("{feature}.{kind}.{shape}({letter} s0000001.sketch.{source})")
    };
    for (letter, t, out) in [("G", sign * length, sign), ("M", -sign * length2, -sign)] {
        // A pad's end faces out of it; a pocket's end is a floor, facing back into it.
        let out = if kind == "pad" { out } else { -out };
        let end = face(model, feature, &by("Face", letter, "Face1".to_owned()));
        let Surface::Plane { normal, location } = end.surface else {
            return Err(TestCaseError::fail(format!("{letter}: {end:?}")));
        };
        let along = |p: [f64; 3]| (0..3).map(|k| p[k] * axes[2][k]).sum::<f64>();
        prop_assert!(
            (along(location) - t).abs() <= 1e-9,
            "{letter}: {end:?}, {t}"
        );
        prop_assert!(
            near(normal, axes[2].map(|c| out * c), 1e-12),
            "{letter}: {end:?}"
        );
        for (i, corner) in corners.iter().enumerate() {
            let next = corners[(i + 1) % corners.len()];
            let (here, there) = (placed(axes, *corner, t), placed(axes, next, t));
            let at = vertex(
                model,
                feature,
                &by("Vertex", letter, format!("Vertex.pa00000{}", i + 1)),
            );
            prop_assert!(near(at, here, 1e-9), "{letter} {i}: {at:?}, {here:?}");
            let side = edge(
                model,
                feature,
                &by("Edge", letter, format!("Edge.na00000{}", i + 1)),
            );
            prop_assert!(
                (near(side.start, here, 1e-9) && near(side.end, there, 1e-9))
                    || (near(side.start, there, 1e-9) && near(side.end, here, 1e-9)),
                "{letter} {i}: {side:?}, {here:?} to {there:?}"
            );
        }
    }
    for (i, corner) in corners.iter().enumerate() {
        let rail = edge(
            model,
            feature,
            &by("Edge", "G", format!("Vertex.pa00000{}", i + 1)),
        );
        prop_assert!(
            near(rail.start, placed(axes, *corner, sign * length), 1e-9)
                && near(rail.end, placed(axes, *corner, -sign * length2), 1e-9),
            "{i}: {rail:?}"
        );
    }
    Ok(())
}

/// A polygon's corners, as many as `reach`, each `reach` from a centre at equal turns, drawn
/// counter-clockwise or clockwise.
fn outline(centre: [i32; 2], reach: &[u8], clockwise: bool) -> Vec<[f64; 2]> {
    // Whole hundredths, so the stored coordinates are short decimals, and never −0.
    let hundredths = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
    let n = reach.len() as f64;
    let mut corners: Vec<[f64; 2]> = reach
        .iter()
        .enumerate()
        .map(|(i, &r)| {
            let turn = std::f64::consts::TAU * i as f64 / n;
            [
                hundredths(f64::from(centre[0]) + f64::from(r) * libm::cos(turn)),
                hundredths(f64::from(centre[1]) + f64::from(r) * libm::sin(turn)),
            ]
        })
        .collect();
    if clockwise {
        corners.reverse();
    }
    corners
}

/// The area the corners enclose, by the shoelace formula.
fn area(corners: &[[f64; 2]]) -> f64 {
    let n = corners.len();
    let twice: f64 = (0..n)
        .map(|i| {
            let ([x0, y0], [x1, y1]) = (corners[i], corners[(i + 1) % n]);
            x0 * y1 - x1 * y0
        })
        .sum();
    twice.abs() / 2.0
}

#[test]
fn random_two_sided_pads_and_pockets_have_each_end_where_its_length_puts_it() {
    // An outline of 3 to 6 corners on any origin plane, drawn either way round, padded on
    // nothing or pocketed as a void inside a cube 100 on a side: every element of each end by
    // its name, at its place by hand, and the volume the outline's area by both lengths. A
    // pad's lengths are from a nanometre up; a pocket's are far above its boolean's fuzzy
    // value, 1e-6 of the cube's diagonal, 1.7e-4.
    let pads: Vec<u64> = vec![
        1,
        2,
        100,
        333_333,
        300_000,
        700_000,
        12_345_678,
        1_000_000_000,
    ];
    let pockets: Vec<u64> = vec![100_000, 200_000, 333_333, 700_000, 7_000_000, 39_999_999];
    let engine = engine();
    let config = ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        // Fixed, so a red run is red every time.
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x0002_51de),
        ..ProptestConfig::default()
    };
    proptest!(config, |(
        plane in prop::sample::select(vec!["xy", "xz", "yz"]),
        centre in [-3..=3_i32, -3..=3_i32],
        reach in prop::collection::vec(2_u8..=8, 3..=6),
        clockwise in any::<bool>(),
        (padded, length, length2) in prop_oneof![
            (Just(true), prop::sample::select(pads.clone()), prop::sample::select(pads)),
            (Just(false), prop::sample::select(pockets.clone()), prop::sample::select(pockets)),
        ],
    )| {
        let corners = outline(centre, &reach, clockwise);
        let extent = two_sides(&millimetres(length), &millimetres(length2));
        let sketch = polygon("s0000001", plane, &corners);
        let mm = [length, length2].map(|nm| nm as f64 / 1e6);
        let removed = area(&corners) * (length + length2) as f64 / 1e6;
        let (features, made, sign, want) = if padded {
            let pad = pad("p0000001", None, "s0000001", &extent);
            (vec![sketch, pad], ("p0000001", "pad"), 1.0, removed)
        } else {
            let cube = box_at("b0000001", [-50.0; 3], 100.0, 100.0, 100.0);
            let pocket = pocket("q0000001", "b0000001", "s0000001", &extent);
            (vec![cube, sketch, pocket], ("q0000001", "pocket"), -1.0, 1e6 - removed)
        };
        let model = publish(&engine, &features);
        let got = volume(&model, made.0);
        prop_assert!((got - want).abs() <= 1e-8 * want, "{got}, not {want}");
        ends_are_where_the_extent_puts_them(&model, made, axes(plane), &corners, mm, sign)?;
    });
}

#[test]
fn a_nanometre_beside_a_kilometre_keeps_each_end_at_its_own_length() {
    // The longest sum the gate admits, a kilometre, split as unevenly as it can be each way,
    // the shortest pad it admits, a nanometre each side, and two tenths whose sum rounds in
    // binary (0.1 + 0.2): the far end is where the sweep's start and vector add up to, to the
    // last bits of a kilometre (1.2e-10).
    let corners = [[1.0, 2.0], [5.0, 2.0], [5.0, 5.0], [1.0, 5.0]];
    let engine = engine();
    for (length, length2, total) in [
        ("0.000001", "999999.999999", 1e6),
        ("999999.999999", "0.000001", 1e6),
        ("0.000001", "0.000001", 2e-6),
        ("0.1", "0.2", 0.3),
    ] {
        let model = publish(
            &engine,
            &[
                polygon("s0000001", "xy", &corners),
                pad("p0000001", None, "s0000001", &two_sides(length, length2)),
            ],
        );
        let got = volume(&model, "p0000001");
        assert!(
            (got - 12.0 * total).abs() <= 1e-8 * 12.0 * total,
            "{length} and {length2}: {got}"
        );
        let mm = [length, length2].map(|text| text.parse().unwrap());
        ends_are_where_the_extent_puts_them(
            &model,
            ("p0000001", "pad"),
            axes("xy"),
            &corners,
            mm,
            1.0,
        )
        .unwrap();
    }
}

#[test]
fn an_extent_changed_from_form_to_form_keeps_the_fillet_on_its_end() {
    // One warm engine, its steps kept from edit to edit: the 4 × 3 rectangle padded, its `G`
    // edge over the bottom side, y = 2, filleted by 0.5. The `G` end is up at `length` in
    // every form but a reversed one, and `two_sides` 10 and 10 and `symmetric` 20 are one
    // solid swept each its own way. The round's axis is 0.5 in from the end and the side.
    let engine = engine();
    let gone = (1.0 - std::f64::consts::FRAC_PI_4) * 0.25 * 4.0;
    let down = r#"{"type": "one_side", "length": 10, "reversed": true}"#;
    let steps = [
        (one_side("10"), 10.0, 9.5),
        (two_sides("10", "5"), 15.0, 9.5),
        (symmetric("20"), 20.0, 9.5),
        (two_sides("10", "10"), 20.0, 9.5),
        (two_sides("5", "10"), 15.0, 4.5),
        (down.to_owned(), 10.0, -9.5),
        (two_sides("10", "5"), 15.0, 9.5),
        (one_side("10"), 10.0, 9.5),
    ];
    for (extent, high, z) in steps {
        let model = publish(
            &engine,
            &[
                polygon("s0000001", "xy", &[[1.0, 2.0], [5.0, 2.0], [5.0, 5.0], [1.0, 5.0]]),
                pad("p0000001", None, "s0000001", &extent),
                r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "F", "base": "p0000001", "edges": ["p0000001.pad.Edge(G s0000001.sketch.Edge.na000001)"], "radius": 0.5}"#.to_owned(),
            ],
        );
        let got = volume(&model, "f0000001");
        assert!(
            (got - (12.0 * high - gone)).abs() <= 1e-8 * got,
            "{extent}: {got}"
        );
        let round = face(
            &model,
            "f0000001",
            "f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Edge.na000001))",
        );
        let Surface::Cylinder { axis, radius } = round.surface else {
            panic!("{extent}: {round:?}");
        };
        assert!(
            (radius - 0.5).abs() <= 1e-9
                && near([0.0, axis.origin[1], axis.origin[2]], [0.0, 2.5, z], 1e-9),
            "{extent}: {round:?}"
        );
    }
}

#[test]
fn a_two_sided_pocket_of_two_regions_names_each_regions_ends() {
    // Two squares pocketed 3 below their plane and 2 above it, inside a cube 100 on a side:
    // each void's floor, `length`'s end, at z = −3 and its ceiling at z = 2, each region
    // named by its loop's first side.
    let model = publish(
        &engine(),
        &[
            box_at("b0000001", [-50.0; 3], 100.0, 100.0, 100.0),
            rectangles(
                "s0000001",
                "xy",
                &[[0.0, 0.0, 4.0, 4.0], [10.0, 0.0, 16.0, 6.0]],
            ),
            pocket("q0000001", "b0000001", "s0000001", &two_sides("3", "2")),
        ],
    );
    let got = volume(&model, "q0000001");
    let want = 1e6 - (16.0 + 36.0) * 5.0;
    assert!((got - want).abs() <= 1e-8 * want, "{got}, not {want}");
    for (side, centre) in [("na000001", [2.0, 2.0]), ("nb000001", [13.0, 3.0])] {
        for (letter, z) in [("G", -3.0), ("M", 2.0)] {
            let name = format!(
                "q0000001.pocket.Face({letter} s0000001.sketch.Face(L s0000001.sketch.Edge.{side}))"
            );
            let end = face(&model, "q0000001", &name);
            assert!(
                near(end.centroid, [centre[0], centre[1], z], 1e-7),
                "{name}: {end:?}"
            );
        }
    }
}

#[test]
fn a_two_sided_pad_on_a_tilted_plane_either_way_up_has_its_ends_along_the_sketchs_normal() {
    // xy turned 30° about x: its normal (0, −1/2, √3/2), and with x along +x its y
    // (0, √3/2, 1/2). Turned over, its normal and x go the other way and its y stays
    // (docs/ports/attacher.md, F1). 7 along the normal and 3 against it.
    let (half, high) = (0.5, 0.866_025_403_784_438_6);
    let corners = [[1.0, 2.0], [5.0, 2.0], [5.0, 5.0], [1.0, 5.0]];
    for (reversed, sign) in [("false", 1.0), ("true", -1.0)] {
        let sketch = polygon("s0000001", "xy", &corners).replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"feature": "w0000001", "x": "+x", "reversed": {reversed}}}"#),
        );
        let model = publish(
            &engine(),
            &[
                r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "W", "method": {"type": "angle", "from": "xy", "hinge": "x", "angle": 30}, "reversed": false}"#.to_owned(),
                sketch,
                pad("p0000001", None, "s0000001", &two_sides("7", "3")),
            ],
        );
        let got = volume(&model, "p0000001");
        assert!((got - 120.0).abs() <= 1e-8 * 120.0, "{got}");
        let axes = [
            [sign, 0.0, 0.0],
            [0.0, high, half],
            [0.0, sign * -half, sign * high],
        ];
        ends_are_where_the_extent_puts_them(
            &model,
            ("p0000001", "pad"),
            axes,
            &corners,
            [7.0, 3.0],
            1.0,
        )
        .unwrap();
    }
}

#[test]
fn a_fillet_of_the_end_a_longer_length2_takes_out_of_the_base_breaks_loudly() {
    // A cube 10 on a side, z −5 to 5, and a 4 × 4 square pocketed 3 below its plane and 2
    // above it: the ceiling's edge, `length2`'s end, is filleted. With `length2` 9 the
    // ceiling leaves the cube, and with it the edge: the fillet says its reference is broken,
    // with candidates, and never takes the floor's edge, whose name is `G`.
    let engine = engine();
    let features = |length2: &str| {
        [
            box_at("b0000001", [0.0, 0.0, -5.0], 10.0, 10.0, 10.0),
            polygon("s0000001", "xy", &[[3.0, 3.0], [7.0, 3.0], [7.0, 7.0], [3.0, 7.0]]),
            pocket("q0000001", "b0000001", "s0000001", &two_sides("3", length2)),
            r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "F", "base": "q0000001", "edges": ["q0000001.pocket.Edge(M s0000001.sketch.Edge.na000001)"], "radius": 0.5}"#.to_owned(),
        ]
    };
    let model = publish(&engine, &features("2"));
    let added = (1.0 - std::f64::consts::FRAC_PI_4) * 0.25 * 4.0;
    let got = volume(&model, "f0000001");
    assert!((got - (1000.0 - 80.0 + added)).abs() <= 1e-8 * got, "{got}");
    let model = publish(&engine, &features("9"));
    let got = volume(&model, "q0000001");
    assert!((got - (1000.0 - 16.0 * 8.0)).abs() <= 1e-8 * got, "{got}");
    let Some(FeatureOutcome::Broken { errors, total: 1 }) = model.outcome(&id("f0000001")) else {
        panic!("{:?}", model.outcome(&id("f0000001")));
    };
    assert_eq!(errors[0].code(), ErrorCode::ReferenceBroken, "{errors:?}");
    assert!(!errors[0].candidates().is_empty(), "{errors:?}");
}
