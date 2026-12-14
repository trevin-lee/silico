//! The sweep along a path on the fake kernel (docs/ports/sweep.md, section 7): what its
//! rebuild sends, each value by hand from the document's numbers (the path's curves in order
//! from the end on the profile's plane, its plane, the orientation, and where the profile
//! lies along it); which edits sweep again (the keys); the rebuild's refusals, each naming
//! its elements in their own sketch; its names (section 3); and each rebuild twice, byte for
//! byte. The geometry is the real kernel's (silico-kernel's `sweep_documents.rs`); the fake
//! measures by Pappus's theorems along the path, so a volume read here is the profile's area
//! times the path's length.

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{ElementKind, Op};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::{Curve, SketchPlane, SweepOrientation, SweepPath};

use super::pattern_docs::{failure, map, names, summary};
use super::sweeps::{box_at, circles, id, sketch_of};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// What one sweep request held.
type Sent = (SweepPath, SweepOrientation, f64);

/// Every sweep request sent, in order.
fn sweeps(kernel: &FakeKernel) -> Vec<Sent> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Sweep {
                path,
                orientation,
                placement,
                ..
            } => Some((path, orientation, placement)),
            _ => None,
        })
        .collect()
}

fn point(id: &str, x: f64, y: f64) -> String {
    format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
}

fn line(id: &str, from: &str, to: &str) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": false}}"#)
}

fn construction_line(id: &str, from: &str, to: &str) -> String {
    format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": true}}"#)
}

fn arc(id: &str, center: &str, start: &str, end: &str) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
    )
}

/// Sweep `e0000001` of `type_name`, `base` if any, profile s0000001 along s0000002.
fn sweep(type_name: &str, base: Option<&str>, orientation: &str) -> String {
    let base = base.map_or(String::new(), |b| format!(r#""base": "{b}", "#));
    format!(
        r#"{{"id": "e0000001", "type": "{type_name}", "v": 1, "name": "Sweep", {base}"sketch": "s0000001", "path": "s0000002", "orientation": "{orientation}"}}"#
    )
}

/// The tube's profile, S11's annulus: circles r 2 and r 1 about the origin on XY, its area
/// 3π.
fn annulus() -> String {
    // One centre for both, pc000001.
    sketch_of(
        "s0000001",
        "xy",
        &[point("pc000001", 0.0, 0.0)],
        &[],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 2, "construction": false}"#
                .to_owned(),
            r#"{"id": "ca000002", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    )
}

/// The note's path on XZ (section 8, M6.S4), `last` the last line's length: up +z from the
/// origin 20 (na000001, pa000001 to pa000002), a quarter arc r 10 about (−10, 20) on to
/// (−10, 30) (aa000001, 5π), and along −x (na000002, from pa000004). 50 + 5π long at 30.
/// `reversed` draws each line the other way, so the end on the profile's plane is a `to`.
fn tube_path(last: f64, reversed: bool) -> String {
    let (first, second) = if reversed {
        (
            line("na000001", "pa000002", "pa000001"),
            line("na000002", "pa000005", "pa000004"),
        )
    } else {
        (
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
        )
    };
    sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000003", -10.0, 20.0),
            point("pa000004", -10.0, 30.0),
            point("pa000005", -10.0 - last, 30.0),
        ],
        &[first, second],
        &[],
        &[arc("aa000001", "pa000003", "pa000002", "pa000004")],
    )
}

fn tube(last: f64) -> Vec<String> {
    vec![
        annulus(),
        tube_path(last, false),
        sweep("sweep", None, "follow"),
    ]
}

/// The tube's path as the request holds it, in sketch coordinates on XZ.
fn tube_sent(last: f64) -> SweepPath {
    SweepPath {
        plane: SketchPlane::Xz,
        curves: vec![
            Curve::Line {
                start: [0.0, 0.0],
                end: [0.0, 20.0],
            },
            Curve::Arc {
                center: [-10.0, 20.0],
                start: [0.0, 20.0],
                end: [-10.0, 30.0],
                radius: 10.0,
                start_angle: 0.0,
                end_angle: PI / 2.0,
            },
            Curve::Line {
                start: [-10.0, 30.0],
                end: [-10.0 - last, 30.0],
            },
        ],
    }
}

#[track_caller]
fn assert_close(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-9 * want.abs().max(1.0),
        "{got} against {want}"
    );
}

#[test]
fn a_tubes_request_holds_its_path_from_the_end_on_the_profiles_plane() {
    for reversed in [false, true] {
        let rebuild = engine();
        let model = published(
            &rebuild,
            &[
                annulus(),
                tube_path(30.0, reversed),
                sweep("sweep", None, "follow"),
            ],
        );
        let sent = sweeps(rebuild.kernel());
        assert_eq!(sent.len(), 1, "{sent:?}");
        // From the origin, on the profile's plane, whichever way each line is drawn; the
        // profile at the path's start.
        assert_eq!(sent[0], (tube_sent(30.0), SweepOrientation::Follow, 0.0));
        // 3π, the annulus, along 50 + 5π.
        assert_close(
            summary(&model, "e0000001").volume,
            3.0 * PI * (50.0 + 5.0 * PI),
        );
    }
}

#[test]
fn a_sweep_cut_cuts_its_swept_solid_from_its_base() {
    let rebuild = engine();
    let model = published(
        &rebuild,
        &[
            box_at("k0000001", [-60.0, -5.0, 5.0], 70.0, 10.0, 30.0),
            annulus(),
            tube_path(30.0, false),
            sweep("sweep_cut", Some("k0000001"), "follow"),
        ],
    );
    assert!(
        matches!(
            model.outcome(&id("e0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("e0000001"))
    );
    let cuts: Vec<_> = rebuild
        .kernel()
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Boolean { op, .. } => Some(op),
            _ => None,
        })
        .collect();
    assert_eq!(cuts, [silico_protocol::BooleanOp::Cut]);
    assert_eq!(sweeps(rebuild.kernel()).len(), 1);
}

#[test]
fn each_value_a_sweep_is_keyed_by_sweeps_again_once_changed_and_nothing_else_does() {
    let first = tube(30.0);
    // Each edit changes one value its request holds, and sends one more.
    let edits: [(Vec<String>, Sent); 1] =
        [(tube(40.0), (tube_sent(40.0), SweepOrientation::Follow, 0.0))];
    for (k, (features, holds)) in edits.iter().enumerate() {
        let rebuild = engine();
        published(&rebuild, &first);
        published(&rebuild, features);
        let sent = sweeps(rebuild.kernel());
        assert_eq!(sent.len(), 2, "edit {k}: {sent:?}");
        assert_eq!(&sent[1], holds, "edit {k}");
    }
    // The orientation, on a path straight up 20, which `fixed` takes.
    let straight = || {
        sketch_of(
            "s0000002",
            "xz",
            &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 20.0)],
            &[line("na000001", "pa000001", "pa000002")],
            &[],
            &[],
        )
    };
    let rebuild = engine();
    published(
        &rebuild,
        &[annulus(), straight(), sweep("sweep", None, "follow")],
    );
    published(
        &rebuild,
        &[annulus(), straight(), sweep("sweep", None, "fixed")],
    );
    let sent = sweeps(rebuild.kernel());
    assert_eq!(sent.len(), 2, "{sent:?}");
    assert_eq!(
        (sent[0].1, sent[1].1),
        (SweepOrientation::Follow, SweepOrientation::Fixed)
    );
    assert_eq!(sent[0].0, sent[1].0);
    // The profile's size.
    let rebuild = engine();
    published(&rebuild, &first);
    let mut wider = first.clone();
    wider[0] = wider[0].replace(r#""radius": 2"#, r#""radius": 3"#);
    published(&rebuild, &wider);
    assert_eq!(sweeps(rebuild.kernel()).len(), 2);
    // A construction line in the path's sketch, the lines drawn the other way, or the
    // feature renamed sweep nothing again.
    let rebuild = engine();
    published(&rebuild, &first);
    let mut construction = first.clone();
    construction[1] = construction[1].replace(
        r#""lines": ["#,
        &format!(
            "\"lines\": [{}, ",
            construction_line("nz000001", "pa000001", "pa000003")
        ),
    );
    published(&rebuild, &construction);
    published(
        &rebuild,
        &[
            annulus(),
            tube_path(30.0, true),
            sweep("sweep", None, "follow"),
        ],
    );
    published(
        &rebuild,
        &[
            annulus(),
            tube_path(30.0, false),
            sweep("sweep", None, "follow").replace(r#""Sweep""#, r#""Tube""#),
        ],
    );
    assert_eq!(sweeps(rebuild.kernel()).len(), 1);
}

#[test]
fn a_cuts_base_changed_sweeps_nothing_again() {
    let cut = |height: f64| {
        vec![
            box_at("k0000001", [-60.0, -5.0, 5.0], 70.0, 10.0, height),
            annulus(),
            tube_path(30.0, false),
            sweep("sweep_cut", Some("k0000001"), "follow"),
        ]
    };
    let rebuild = engine();
    published(&rebuild, &cut(30.0));
    published(&rebuild, &cut(35.0));
    assert_eq!(sweeps(rebuild.kernel()).len(), 1);
}

#[test]
fn a_sweeps_walls_rails_and_joints_are_named_from_both_their_sketches() {
    let model = published(&engine(), &tube(30.0));
    let named: Vec<String> = names(&map(&model, "e0000001"))
        .into_iter()
        .map(|(_, name)| name)
        .collect();
    let profile = |c: &str| format!("s0000001.sketch.Edge.{c}");
    let path = |c: &str| format!("s0000002.sketch.Edge.{c}");
    // Each circle's wall along each curve: 2 × 3, both sources.
    for circle in ["ca000001", "ca000002"] {
        for curve in ["na000001", "aa000001", "na000002"] {
            let wall = format!(
                "e0000001.sweep.Face(G {}, G {})",
                profile(circle),
                path(curve)
            );
            assert!(named.contains(&wall), "{wall} not in {named:#?}");
        }
        // Its section edge at each joint, the path's point first.
        for joint in ["pa000002", "pa000004"] {
            let section = format!(
                "e0000001.sweep.Edge(G s0000002.sketch.Vertex.{joint}, G {})",
                profile(circle)
            );
            assert!(named.contains(&section), "{section} not in {named:#?}");
        }
    }
    // The path's ends are never a source: nothing names pa000001 or pa000005.
    for end in ["pa000001", "pa000005"] {
        assert!(named.iter().all(|n| !n.contains(end)), "{end}: {named:#?}");
    }
    // Faces of a sweep cut are `sweep_cut`'s.
    let model = published(
        &engine(),
        &[
            box_at("k0000001", [-60.0, -5.0, 5.0], 70.0, 10.0, 30.0),
            annulus(),
            tube_path(30.0, false),
            sweep("sweep_cut", Some("k0000001"), "follow"),
        ],
    );
    let named: Vec<(ElementKind, String)> = names(&map(&model, "e0000001"));
    assert!(
        named.iter().any(|(kind, n)| *kind == ElementKind::Face
            && n.starts_with(
                "e0000001.sweep_cut.Face(G s0000001.sketch.Edge.ca000001, G s0000002.sketch.Edge."
            )),
        "{named:#?}"
    );
}

#[test]
fn a_walls_name_survives_the_paths_last_length_its_arcs_radius_and_a_line_before_the_arc() {
    let wall =
        "e0000001.sweep.Face(G s0000001.sketch.Edge.ca000001, G s0000002.sketch.Edge.na000002)";
    let has = |features: &[String]| {
        let model = published(&engine(), features);
        names(&map(&model, "e0000001"))
            .iter()
            .filter(|(kind, n)| *kind == ElementKind::Face && n == wall)
            .count()
    };
    assert_eq!(has(&tube(30.0)), 1);
    assert_eq!(has(&tube(45.0)), 1);
    // The arc r 15: its centre (−15, 20), on to (−15, 35).
    let wider = tube_path(30.0, false)
        .replace(r#""x": -10, "y": 20"#, r#""x": -15, "y": 20"#)
        .replace(r#""x": -10, "y": 30"#, r#""x": -15, "y": 35"#)
        .replace(r#""x": -40, "y": 30"#, r#""x": -45, "y": 35"#);
    assert_eq!(has(&[annulus(), wider, sweep("sweep", None, "follow")]), 1);
    // A line inserted before the arc: the first line ends at (0, 10), a new one on to
    // (0, 20).
    let inserted = sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000003", -10.0, 20.0),
            point("pa000004", -10.0, 30.0),
            point("pa000005", -40.0, 30.0),
            point("pa000006", 0.0, 10.0),
        ],
        &[
            line("na000001", "pa000001", "pa000006"),
            line("na000003", "pa000006", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
        ],
        &[],
        &[arc("aa000001", "pa000003", "pa000002", "pa000004")],
    );
    assert_eq!(
        has(&[annulus(), inserted, sweep("sweep", None, "follow")]),
        1
    );
}

#[track_caller]
fn assert_refused(features: &[String], parameter: &str, elements: &[&str]) -> silico_core::Error {
    let rebuild = engine();
    let model = published(&rebuild, features);
    let error = failure(&model, "e0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("e0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some(parameter), "{error:?}");
    assert_eq!(error.elements(), elements, "{error:?}");
    assert_eq!(error.elements_total(), elements.len() as u64, "{error:?}");
    // Refused before the kernel sweeps anything.
    assert!(sweeps(rebuild.kernel()).is_empty());
    error
}

#[test]
fn the_rebuilds_refusals_name_their_elements_in_their_own_sketch() {
    // A corner: up 20, then along −x, at 90° at pa000002.
    let corner = sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000003", -20.0, 20.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000002", "pa000003"),
        ],
        &[],
        &[],
    );
    // The chain's refusal names the two curves and the point where they meet.
    let error = assert_refused(
        &[annulus(), corner, sweep("sweep", None, "follow")],
        "path",
        &[
            "s0000002.sketch.Edge.na000001",
            "s0000002.sketch.Edge.na000002",
            "s0000002.sketch.Vertex.pa000002",
        ],
    );
    assert!(
        error
            .cause()
            .is_some_and(|c| c.contains("1.5707963267948966 rad")),
        "{error:?}"
    );
    // No end on the profile's plane: the path lifted 5.
    let lifted = tube_path(30.0, false).replace(r#""x": 0, "y": 0"#, r#""x": 0, "y": 5"#);
    assert_refused(
        &[annulus(), lifted, sweep("sweep", None, "follow")],
        "path",
        &[
            "s0000002.sketch.Vertex.pa000001",
            "s0000002.sketch.Vertex.pa000005",
        ],
    );
    // Too tight: the annulus r 12 reaches past the arc's axis, r 10.
    let wide = annulus().replace(r#""radius": 2"#, r#""radius": 12"#);
    let error = assert_refused(
        &[wide, tube_path(30.0, false), sweep("sweep", None, "follow")],
        "path",
        &["s0000002.sketch.Edge.aa000001"],
    );
    assert!(error.message().contains("aa000001"), "{error:?}");
    // Fixed, the last line runs along the profile's plane's normal's square: along it.
    let error = assert_refused(
        &[
            annulus(),
            tube_path(30.0, false),
            sweep("sweep", None, "fixed"),
        ],
        "orientation",
        &["s0000002.sketch.Edge.na000002"],
    );
    assert!(error.message().contains("na000002"), "{error:?}");
    // A closed path, fixed: a circle r 20 about (−20, 0) on XZ, through the origin, where
    // it crosses the profile's plane square to it. Its curve named.
    let ring = circles("s0000002", "xz", &[([-20.0, 0.0], 20.0)]);
    assert_refused(
        &[annulus(), ring.clone(), sweep("sweep", None, "fixed")],
        "orientation",
        &["s0000002.sketch.Edge.ca000001"],
    );
    // Followed, it builds: 3π round 40π.
    let model = published(
        &engine(),
        &[annulus(), ring, sweep("sweep", None, "follow")],
    );
    assert_close(summary(&model, "e0000001").volume, 3.0 * PI * 40.0 * PI);
}

#[test]
fn the_profiles_refusals_are_a_pads() {
    // Two regions: a disc beside the annulus.
    let two = circles("s0000001", "xy", &[([0.0, 0.0], 2.0), ([10.0, 0.0], 1.0)]);
    let model = published(
        &engine(),
        &[two, tube_path(30.0, false), sweep("sweep", None, "follow")],
    );
    let error = failure(&model, "e0000001");
    assert_eq!(error.parameter(), Some("sketch"), "{error:?}");
}

#[test]
fn a_path_whose_sketch_fails_blocks_the_sweep_on_it() {
    // The path's sketch, the one with an arc, over-constrained as the solver answers it.
    let sketches = FakeSketches::new();
    sketches.answer(|system| {
        if !system
            .geometry
            .iter()
            .any(|g| matches!(g, silico_protocol::SketchGeometry::Arc { .. }))
        {
            Ok(FakeSketches::as_sent(system))
        } else {
            Err(silico_core::Error::new(
                ErrorCode::OverConstrained,
                "the sketch is over-constrained",
            ))
        }
    });
    let rebuild = Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(sketches);
    let model = published(&rebuild, &tube(30.0));
    assert!(
        matches!(
            model.outcome(&id("s0000002")),
            Some(FeatureOutcome::Failed(_))
        ),
        "{:?}",
        model.outcome(&id("s0000002"))
    );
    match model.outcome(&id("e0000001")) {
        Some(FeatureOutcome::Blocked { on }) => assert_eq!(on, &id("s0000002")),
        other => panic!("{other:?}"),
    }
    assert!(sweeps(rebuild.kernel()).is_empty());
    // The timeline marks the sweep an error blocked by what it uses, its path, not a fault
    // of unknown cause.
    use silico_core::timeline::{Excepted, Health, timeline};
    let entry = timeline(model.document(), Some(&model), &Excepted::default())
        .features
        .into_iter()
        .find(|e| e.id.as_str() == "e0000001")
        .unwrap();
    assert_eq!((entry.health, entry.problems), (Health::Error, 0));
}

#[test]
fn each_rebuild_of_a_sweep_gives_the_same_names_and_requests_twice() {
    let run = || {
        let rebuild = engine();
        let model = published(&rebuild, &tube(30.0));
        (names(&map(&model, "e0000001")), sweeps(rebuild.kernel()))
    };
    let (names_a, sent_a) = run();
    let (names_b, sent_b) = run();
    assert_eq!(names_a, names_b);
    assert_eq!(format!("{sent_a:?}"), format!("{sent_b:?}"));
}

#[test]
fn a_pattern_copies_a_sweep_cut_its_copies_named_from_the_sweeps_names() {
    // The tube cut from a block, copied 2 along y: the copy's names wrap the sweep's own,
    // each both its sources.
    let features = vec![
        box_at("k0000001", [-60.0, -10.0, 5.0], 70.0, 20.0, 30.0),
        annulus(),
        tube_path(30.0, false),
        sweep("sweep_cut", Some("k0000001"), "follow"),
        super::pattern_docs::linear_as(
            "t0000001",
            "e0000001",
            &super::pattern_docs::of("e0000001"),
            &[super::pattern_docs::direction("y", "spacing", "5", 2)],
            "[]",
        ),
    ];
    let model = published(&engine(), &features);
    let copies: Vec<String> = names(&map(&model, "t0000001"))
        .into_iter()
        .filter(|(_, name)| name.contains("(C1 "))
        .map(|(_, name)| name)
        .collect();
    let wall = "t0000001.linear_pattern.Face(C1 e0000001.sweep_cut.Face(G s0000001.sketch.Edge.ca000001, G s0000002.sketch.Edge.aa000001))";
    assert!(copies.iter().any(|n| n == wall), "{copies:#?}");
    for name in &copies {
        assert!(name.contains("(C1 e0000001.sweep_cut."), "{name}");
    }
}
