//! Break-it for the sweep's rebuild on the fake kernel (`recompute`'s `Step::PathSweep`,
//! `Plan::path`, `PathNaming`, and `naming::build`'s `ElementMap::path_swept` and
//! `ElementMap::path`): paths the gate passes by their text that make no sweep by their
//! numbers, a path drawn on a face placed only in a later round, two sweeps sharing one
//! kernel step, and a closed path of several curves. The fake measures by Pappus's theorems
//! along the path, so a volume here is the profile's area times the path's length, each
//! worked by hand.

use std::f64::consts::PI;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{ElementKind, Op};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::{Reply, SketchPlane, Surface, SweepOrientation, SweepPath};

use super::pattern_docs::{map, names, summary};
use super::sweeps::{box_at, id, sketch_of};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// Every sweep request sent, in order.
fn sweeps(kernel: &FakeKernel) -> Vec<(SweepPath, SweepOrientation, f64)> {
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

fn arc(id: &str, center: &str, start: &str, end: &str) -> String {
    format!(
        r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
    )
}

/// Sweep `id` of `type_name`, `base` if any, profile s0000001 along `path`.
fn sweep_along(id: &str, type_name: &str, base: Option<&str>, path: &str) -> String {
    let base = base.map_or(String::new(), |b| format!(r#""base": "{b}", "#));
    format!(
        r#"{{"id": "{id}", "type": "{type_name}", "v": 1, "name": "Sweep", {base}"sketch": "s0000001", "path": "{path}", "orientation": "follow"}}"#
    )
}

fn sweep() -> String {
    sweep_along("e0000001", "sweep", None, "s0000002")
}

/// The annulus on XY about the origin, circles r 2 and r 1: its area 3π.
fn annulus() -> String {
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

/// The note's tube path on `plane` (its text, quoted or an object): up 20 from the origin,
/// a quarter arc r 10 about (−10, 20) to (−10, 30), and on 30 along −x. 50 + 5π long.
fn tube_path(id: &str, plane: &str) -> String {
    sketch_of(
        id,
        "xz",
        &[
            point("pa000001", 0.0, 0.0),
            point("pa000002", 0.0, 20.0),
            point("pa000003", -10.0, 20.0),
            point("pa000004", -10.0, 30.0),
            point("pa000005", -40.0, 30.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
        ],
        &[],
        &[arc("aa000001", "pa000003", "pa000002", "pa000004")],
    )
    .replace(r#""plane": "xz""#, &format!(r#""plane": {plane}"#))
}

#[track_caller]
fn assert_close(got: f64, want: f64) {
    assert!(
        (got - want).abs() <= 1e-9 * want.abs().max(1.0),
        "{got} against {want}"
    );
}

/// The sweep's outcome: refused (before any sweep is sent) at its `path`, naming at least
/// `element`.
#[track_caller]
fn assert_path_refused(features: &[String], element: &str) {
    let rebuild = engine();
    let model = published(&rebuild, features);
    match model.outcome(&id("e0000001")) {
        Some(FeatureOutcome::Failed(error)) => {
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
            assert_eq!(error.feature(), Some("e0000001"), "{error:?}");
            assert_eq!(error.parameter(), Some("path"), "{error:?}");
            assert!(
                error.elements().iter().any(|e| e == element),
                "{element} not named: {error:?}"
            );
            assert!(error.suggestion().is_some(), "{error:?}");
        }
        other => panic!(
            "the sweep wasn't refused: {other:?}; sent {:?}",
            sweeps(rebuild.kernel())
        ),
    }
    assert!(sweeps(rebuild.kernel()).is_empty());
}

// --- Paths the gate passes by their text --------------------------------------------------

#[test]
fn a_path_of_two_lines_over_each_other_is_refused_where_it_turns_back() {
    // Up 20 from the origin and straight back down, na000001 then na000002 between the same
    // two points: one closed piece by its text (each point two curve ends), so the gate
    // passes it; by its numbers it turns back on itself, π, at both points.
    let digon = sketch_of(
        "s0000002",
        "xz",
        &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 20.0)],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000002", "pa000001"),
        ],
        &[],
        &[],
    );
    assert_path_refused(
        &[annulus(), digon, sweep()],
        "s0000002.sketch.Edge.na000001",
    );
}

// --- A path placed in a later round ----------------------------------------------------------

#[test]
fn a_path_on_a_face_is_placed_in_its_round_and_swept_as_on_its_origin_plane() {
    // The tube's path on the −y face (Face3) of a box far from the profile, at y = 0, its x
    // +x: that face's frame is XZ's (its origin the model's origin projected onto it, (0, 0,
    // 0); its normal −y; y = n × x = +z). So the sweep is the one on XZ: 3π along 50 + 5π,
    // its request's plane the face's frame, built once its face is placed in the second
    // round.
    let face = r#"{"face": "k0000001.box.Face3", "x": "+x", "reversed": false}"#;
    let rebuild = engine();
    // The fake describes no face as a plane: its box's Face3 described as the box's y-min
    // face is, the plane y = 0 facing −y.
    rebuild.kernel().answer_instead(|op| {
        let Op::DescribeAll { shape } = op else {
            return None;
        };
        let mut description = FakeKernel::described(shape)?;
        if let Some(face) = description.faces.get_mut(2) {
            face.surface = Surface::Plane {
                normal: [0.0, -1.0, 0.0],
                location: [100.0, 0.0, 100.0],
            };
        }
        Some(Reply::DescribedAll(description))
    });
    let model = published(
        &rebuild,
        &[
            box_at("k0000001", [100.0, 0.0, 100.0], 10.0, 10.0, 10.0),
            annulus(),
            tube_path("s0000002", face),
            sweep(),
        ],
    );
    assert!(
        matches!(
            model.outcome(&id("e0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}; its path {:?}",
        model.outcome(&id("e0000001")),
        model.outcome(&id("s0000002"))
    );
    assert_close(
        summary(&model, "e0000001").volume,
        3.0 * PI * (50.0 + 5.0 * PI),
    );
    let sent = sweeps(rebuild.kernel());
    assert_eq!(sent.len(), 1, "{sent:?}");
    match sent[0].0.plane {
        SketchPlane::Face(frame) => {
            for (got, want) in [
                (frame.origin, [0.0, 0.0, 0.0]),
                (frame.x, [1.0, 0.0, 0.0]),
                (frame.y, [0.0, 0.0, 1.0]),
            ] {
                assert!(
                    got.iter().zip(want).all(|(g, w)| (g - w).abs() <= 1e-12),
                    "{frame:?}"
                );
            }
        }
        other => panic!("{other:?}"),
    }
    // The same, on XZ, names the same walls.
    let on_xz = published(
        &engine(),
        &[
            box_at("k0000001", [100.0, 0.0, 100.0], 10.0, 10.0, 10.0),
            annulus(),
            tube_path("s0000002", r#""xz""#),
            sweep(),
        ],
    );
    assert_eq!(
        names(&map(&model, "e0000001")),
        names(&map(&on_xz, "e0000001"))
    );
}

// --- Two sweeps, one step -----------------------------------------------------------------

#[test]
fn two_sweep_cuts_along_two_alike_sketches_share_a_sweep_and_each_names_its_own_path() {
    // Two blocks alike, and the tube cut from each along its own path sketch (s0000002,
    // s0000003), alike to the bit, even their elements' IDs: one sweep for both (one
    // step), but each cut's walls are named from its own path's sketch, never the other's.
    let features = vec![
        box_at("k0000001", [-60.0, -5.0, 5.0], 70.0, 10.0, 30.0),
        box_at("k0000002", [-60.0, -5.0, 5.0], 70.0, 10.0, 30.0),
        annulus(),
        tube_path("s0000002", r#""xz""#),
        tube_path("s0000003", r#""xz""#),
        sweep_along("e0000001", "sweep_cut", Some("k0000001"), "s0000002"),
        sweep_along("e0000002", "sweep_cut", Some("k0000002"), "s0000003"),
    ];
    let rebuild = engine();
    let model = published(&rebuild, &features);
    assert_eq!(sweeps(rebuild.kernel()).len(), 1);
    for (feature, own, other) in [
        ("e0000001", "s0000002", "s0000003"),
        ("e0000002", "s0000003", "s0000002"),
    ] {
        let named: Vec<String> = names(&map(&model, feature))
            .into_iter()
            .map(|(_, n)| n)
            .collect();
        let wall = format!(
            "{feature}.sweep_cut.Face(G s0000001.sketch.Edge.ca000001, G {own}.sketch.Edge.aa000001)"
        );
        assert!(named.contains(&wall), "{wall} not in {named:#?}");
        assert!(
            named.iter().all(|n| !n.contains(other)),
            "{feature} names {other}: {named:#?}"
        );
    }
}

// --- A closed path of several curves --------------------------------------------------------

#[test]
fn a_stadium_paths_every_element_is_named_from_its_two_sketches() {
    // A stadium on XZ through the origin, square to XY there: na000001 up from (0, −10) to
    // (0, 10), the top half circle aa000001 r 10 about (−10, 10) on to (−20, 10), na000002
    // down to (−20, −10), and the bottom half circle aa000002 about (−10, −10) back to
    // (0, −10). 40 + 20π long; the annulus placed half way along na000001, where it crosses
    // XY. Every wall is named from a profile circle and a path curve, every section edge
    // from a joint (each of the four points, the path closed) and a circle; nothing is named
    // by its number alone, as a history that couldn't be paired would name it.
    let stadium = sketch_of(
        "s0000002",
        "xz",
        &[
            point("pa000001", 0.0, -10.0),
            point("pa000002", 0.0, 10.0),
            point("pa000003", -10.0, 10.0),
            point("pa000004", -20.0, 10.0),
            point("pa000005", -20.0, -10.0),
            point("pa000006", -10.0, -10.0),
        ],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000004", "pa000005"),
        ],
        &[],
        &[
            arc("aa000001", "pa000003", "pa000002", "pa000004"),
            arc("aa000002", "pa000006", "pa000005", "pa000001"),
        ],
    );
    let rebuild = engine();
    let model = published(&rebuild, &[annulus(), stadium, sweep()]);
    assert_close(
        summary(&model, "e0000001").volume,
        3.0 * PI * (40.0 + 20.0 * PI),
    );
    let sent = sweeps(rebuild.kernel());
    assert_eq!(sent.len(), 1, "{sent:?}");
    let named = names(&map(&model, "e0000001"));
    let has = |kind: ElementKind, text: &str| named.iter().any(|(k, n)| *k == kind && n == text);
    for circle in ["ca000001", "ca000002"] {
        for curve in ["na000001", "aa000001", "na000002", "aa000002"] {
            let wall = format!(
                "e0000001.sweep.Face(G s0000001.sketch.Edge.{circle}, G s0000002.sketch.Edge.{curve})"
            );
            assert!(has(ElementKind::Face, &wall), "{wall} not in {named:#?}");
        }
        for joint in ["pa000001", "pa000002", "pa000004", "pa000005"] {
            let section = format!(
                "e0000001.sweep.Edge(G s0000002.sketch.Vertex.{joint}, G s0000001.sketch.Edge.{circle})"
            );
            assert!(
                has(ElementKind::Edge, &section),
                "{section} not in {named:#?}"
            );
        }
    }
    // Eight walls, and no face but them: a closed sweep has no start or end.
    let faces: Vec<_> = named
        .iter()
        .filter(|(k, _)| *k == ElementKind::Face)
        .collect();
    assert_eq!(faces.len(), 8, "{faces:#?}");
    for (_, name) in &named {
        assert!(
            name.contains("s0000001.sketch.") || name.contains("s0000002.sketch."),
            "named by number: {name}"
        );
    }
}

// --- After a failure, the next good rebuild ---------------------------------------------------

#[test]
fn a_refused_path_mended_on_the_same_engine_sweeps_as_a_fresh_engine_does() {
    // The digon (refused, or not: `a_path_of_two_lines_over_each_other_...`), then the tube on the same engine: built, its request the fresh
    // engine's, as if the refusal had never been.
    let digon = sketch_of(
        "s0000002",
        "xz",
        &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 20.0)],
        &[
            line("na000001", "pa000001", "pa000002"),
            line("na000002", "pa000002", "pa000001"),
        ],
        &[],
        &[],
    );
    let rebuild = engine();
    published(&rebuild, &[annulus(), digon, sweep()]);
    let mended = published(
        &rebuild,
        &[annulus(), tube_path("s0000002", r#""xz""#), sweep()],
    );
    let fresh = engine();
    let first = published(
        &fresh,
        &[annulus(), tube_path("s0000002", r#""xz""#), sweep()],
    );
    assert_eq!(
        names(&map(&mended, "e0000001")),
        names(&map(&first, "e0000001"))
    );
    assert_eq!(
        format!("{:?}", sweeps(rebuild.kernel())),
        format!("{:?}", sweeps(fresh.kernel()))
    );
}
