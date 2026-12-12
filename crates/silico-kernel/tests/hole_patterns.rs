//! M6.12's patterns of holes on the real kernel (docs/ports/hole.md, section 7.7, decision
//! 7): one copies step for a hole, each of its holes copied in every instance, moved from its
//! first hole before the instance's placement; the copies named `C` and the instance of each
//! hole's own names; an instance any of whose holes changes nothing named by the warning;
//! and the `pattern` read's anchor by Fable's rule. Every volume and place by hand.

use super::close::assert_close;
use super::holes::{NONE, at, hole, through};
use super::pattern_docs::{self, down, map, of, polar, summary, with};
use super::sweeps::{circles, id, pad, pocket, rectangle};

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::command::pattern::read;
use silico_core::document::Length;
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

fn built(features: &[String]) -> Arc<Model> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
    pattern_docs::published(&engine, features, HANG)
}

/// A disc r 30, 10 thick, its top the xy plane, centred on the origin: `p0000001`.
fn disc() -> Vec<String> {
    vec![
        circles("s0000001", "xy", &[([0.0, 0.0], 30.0)]),
        pad("p0000001", None, "s0000001", &down("10")),
    ]
}

fn point(p: [f64; 3]) -> [Length; 3] {
    p.map(|c| Length::rounded(c).unwrap())
}

fn names(model: &Model, feature: &str) -> Vec<String> {
    pattern_docs::names(&map(model, feature))
        .into_iter()
        .map(|(_, name)| name)
        .collect()
}

#[test]
fn a_hole_in_a_bolt_circle_is_copied_named_and_anchored_at_each_quarter() {
    // Section 7.10's patterns and Fable's hand values: a ⌀2 hole through the disc at
    // (20, 0), patterned 4 about z over 360°: 4 · 10π removed; the copies' walls `C1`, `C2`,
    // `C3`; the original anchored at (20, 0) and its instances at (0, 20), (−20, 0), (0, −20).
    let model = built(&with(
        disc(),
        &[
            at("s0000002", "xy", &[[20.0, 0.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "2",
                NONE,
                &through(false),
            ),
            polar("t0000001", "h0000001", &of("h0000001"), "z", "360", 4),
        ],
    ));
    let plain = PI * 900.0 * 10.0;
    assert_close(
        "four holes",
        plain - summary(&model, "t0000001").volume,
        40.0 * PI,
        1e-9,
    );
    let names = names(&model, "t0000001");
    let wall = "h0000001.hole.Face(G wall s0000002.sketch.Vertex.pa000001)";
    assert!(names.iter().any(|n| n == wall), "{names:#?}");
    for copy in 1..=3 {
        let name = format!("t0000001.polar_pattern.Face(C{copy} {wall})");
        assert!(names.contains(&name), "{name}: {names:#?}");
    }
    let read = read(&model, &id("t0000001")).unwrap();
    assert_eq!(read.anchor, Some(point([20.0, 0.0, 0.0])));
    let anchors: Vec<_> = read.instances.iter().map(|i| i.anchor.unwrap()).collect();
    assert_eq!(
        anchors,
        [
            point([0.0, 20.0, 0.0]),
            point([-20.0, 0.0, 0.0]),
            point([0.0, -20.0, 0.0])
        ]
    );
}

#[test]
fn a_two_point_hole_patterned_by_three_is_six_holes_in_one_step() {
    // Decision 7: one copies step for the hole, each hole moved from the first before the
    // instance's move. Holes at (−15, −5) and (−15, 5), ⌀2 through the 40 × 40 × 10 plate,
    // stepped 10 along x three times: six holes, 60π, each copy named for its hole's point.
    let plate = vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
    ];
    let model = built(&with(
        plate,
        &[
            at("s0000002", "xy", &[[-15.0, -5.0], [-15.0, 5.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "2",
                NONE,
                &through(false),
            ),
            pattern_docs::linear_as(
                "t0000001",
                "h0000001",
                &of("h0000001"),
                &[pattern_docs::direction("x", "spacing", "10", 3)],
                "[]",
            ),
        ],
    ));
    assert_close(
        "six holes",
        16000.0 - summary(&model, "t0000001").volume,
        60.0 * PI,
        1e-9,
    );
    let names = names(&model, "t0000001");
    for copy in 1..=2 {
        for point in ["pa000001", "pa000002"] {
            let name = format!(
                "t0000001.linear_pattern.Face(C{copy} h0000001.hole.Face(G wall s0000002.sketch.Vertex.{point}))"
            );
            assert!(names.contains(&name), "{name}: {names:#?}");
        }
    }
}

#[test]
fn a_two_point_hole_mirrored_is_each_hole_reflected_after_its_move() {
    // A reflection after a move is no reflection, so the request says the move: holes at
    // (5, 3) and (12, 3), ⌀2 through the plate, mirrored about yz: four holes, 40π, the
    // copies at (−5, 3) and (−12, 3), so the result's centre lies on x = 0.
    let plate = vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
    ];
    let model = built(&with(
        plate,
        &[
            at("s0000002", "xy", &[[5.0, 3.0], [12.0, 3.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "2",
                NONE,
                &through(false),
            ),
            pattern_docs::mirror("m0000001", "h0000001", &of("h0000001"), "yz"),
        ],
    ));
    let s = summary(&model, "m0000001");
    assert_close("four holes", 16000.0 - s.volume, 40.0 * PI, 1e-9);
    assert!(s.center[0].abs() < 1e-9, "{:?}", s.center);
}

#[test]
fn an_instance_one_of_whose_holes_misses_the_base_is_named_by_the_warning() {
    // Decision 7: an instance is named when any of its holes changes nothing. Holes at
    // (0, 0) and (0, 25) of the disc r 30, stepped 20 along x once: instance 1's (20, 0)
    // cuts, and its (20, 25), √1025 = 32.0 out, misses the disc. Instance 1 is named, though
    // one of its holes cut: three holes, 30π.
    let model = built(&with(
        disc(),
        &[
            at("s0000002", "xy", &[[0.0, 0.0], [0.0, 25.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "2",
                NONE,
                &through(false),
            ),
            pattern_docs::linear_as(
                "t0000001",
                "h0000001",
                &of("h0000001"),
                &[pattern_docs::direction("x", "spacing", "20", 2)],
                "[]",
            ),
        ],
    ));
    assert!(matches!(
        model.outcome(&id("t0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
    let verdicts = model.pattern_verdicts(&id("t0000001")).unwrap();
    let nothing: Vec<String> = verdicts[0]
        .changed_nothing
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(nothing, ["1"]);
    // Naming the hole's point (Fable, 2026-12-04), the elements the instances skip takes,
    // and the suggestion saying skip takes an instance whole.
    let said = warnings(&model);
    let warning = said
        .iter()
        .find(|w| w.code() == silico_core::WarningCode::InstancesChangedNothing)
        .unwrap_or_else(|| panic!("{said:#?}"));
    assert_eq!(
        warning.message(),
        "linear_pattern t0000001: the copy of the hole at point pa000002 in instance 1 removes nothing (none of its faces is in the result)"
    );
    assert_eq!(warning.elements(), ["1"]);
    assert_eq!(
        warning.suggestion(),
        Some(
            "lower count or add them to skip if they aren't meant; a copy inside the base, or a pocket's copy that misses it, is built exactly as asked; skip takes an instance whole, with every hole of it"
        )
    );
    assert_close(
        "three holes",
        PI * 900.0 * 10.0 - summary(&model, "t0000001").volume,
        30.0 * PI,
        1e-9,
    );
}

#[test]
fn a_pocket_and_a_hole_copied_together_are_anchored_by_their_areas() {
    // Fable's mixed case by hand: a 10 × 10 pocket centred on the origin and a ⌀6 hole at
    // (30, 0) and (50, 0), copied together: x = (100 · 0 + 18π · 40) / (100 + 18π)
    // = 14.448840, y = 0, on the plate's top (z 0).
    let model = built(&[
        rectangle("s0000001", "xy", [-60.0, -20.0], 120.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
        rectangle("s0000002", "xy", [-5.0, -5.0], 10.0, 10.0),
        pocket(
            "q0000001",
            "p0000001",
            "s0000002",
            r#"{"type": "one_side", "length": 2, "reversed": false}"#,
        ),
        at("s0000003", "xy", &[[30.0, 0.0], [50.0, 0.0]]),
        hole(
            "h0000001",
            "q0000001",
            "s0000003",
            "6",
            NONE,
            &through(false),
        ),
        pattern_docs::linear_as(
            "t0000001",
            "h0000001",
            r#"{"type": "features", "features": ["q0000001", "h0000001"]}"#,
            &[pattern_docs::direction("y", "spacing", "1", 2)],
            "[]",
        ),
    ]);
    let read = read(&model, &id("t0000001")).unwrap();
    let x = 40.0 * 18.0 * PI / (100.0 + 18.0 * PI);
    assert!((x - 14.448840).abs() < 1e-6, "{x}");
    assert_eq!(read.anchor, Some(point([x, 0.0, 0.0])));
}

/// The warnings `model`'s features give, none spared.
fn warnings(model: &Model) -> Vec<silico_core::Warning> {
    let spared = model
        .document()
        .features
        .iter()
        .map(|f| f.id.clone())
        .collect();
    silico_core::warnings::of(model, &spared).listed().to_vec()
}

#[test]
fn each_copied_rim_name_finds_its_own_instances_hole() {
    // The tests round's: the copies are sent instance by instance, each instance's holes in
    // their points' ID order, and named so. Holes at (−15, −5) and (−15, 5), stepped 10
    // along x three times: C1 of the pa000002 rim is the circle about (−5, 5), C2's about
    // (5, 5), never another instance's hole.
    let plate = vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
    ];
    let model = built(&with(
        plate,
        &[
            at("s0000002", "xy", &[[-15.0, -5.0], [-15.0, 5.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "2",
                NONE,
                &through(false),
            ),
            pattern_docs::linear_as(
                "t0000001",
                "h0000001",
                &of("h0000001"),
                &[pattern_docs::direction("x", "spacing", "10", 3)],
                "[]",
            ),
        ],
    ));
    let map = map(&model, "t0000001");
    let description = model.description(&id("t0000001")).unwrap();
    let maker = |f: &silico_core::document::FeatureId| {
        model
            .document()
            .features
            .iter()
            .find(|x| &x.id == f)
            .and_then(|x| silico_core::naming::Maker::of(&x.operation))
    };
    for k in 1..=2u32 {
        for (point, y) in [("pa000001", -5.0), ("pa000002", 5.0)] {
            let name = format!(
                "t0000001.linear_pattern.Edge(C{k} h0000001.hole.Edge(G rim s0000002.sketch.Vertex.{point}))"
            );
            let parsed = silico_core::naming::Name::parse(&name, &maker).unwrap();
            let edge = &description.edges[map.element(&parsed).unwrap().index as usize - 1];
            let silico_protocol::EdgeCurve::Circle { axis, .. } = &edge.curve else {
                panic!("{name}: {edge:?}")
            };
            let want = [-15.0 + 10.0 * f64::from(k), y];
            assert!(
                (axis.origin[0] - want[0]).abs() < 1e-9 && (axis.origin[1] - want[1]).abs() < 1e-9,
                "{name} is at {:?}, not {want:?}",
                axis.origin
            );
        }
    }
}

#[test]
fn a_hole_sketched_on_xz_is_anchored_where_its_plane_puts_its_points() {
    // A plate on xz padded 10 along +y; ⌀2 holes at (−13, 7) and (−3, 7) of the xz sketch,
    // its x the model's x and its y the model's z, so the hole goes along +y through it,
    // stepped 20 along x once: four holes, 40π; the original anchored at its points' mean
    // placed, (−8, 0, 7), and its instance at (12, 0, 7).
    let model = built(&[
        rectangle("s0000001", "xz", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
        at("s0000002", "xz", &[[-13.0, 7.0], [-3.0, 7.0]]),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "2",
            NONE,
            &through(false),
        ),
        pattern_docs::linear_as(
            "t0000001",
            "h0000001",
            &of("h0000001"),
            &[pattern_docs::direction("x", "spacing", "20", 2)],
            "[]",
        ),
    ]);
    assert_close(
        "four holes",
        16000.0 - summary(&model, "t0000001").volume,
        40.0 * PI,
        1e-9,
    );
    let read = read(&model, &id("t0000001")).unwrap();
    assert_eq!(read.anchor, Some(point([-8.0, 0.0, 7.0])));
    assert_eq!(read.instances[0].anchor, Some(point([12.0, 0.0, 7.0])));
}
