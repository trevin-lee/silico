//! /break-it on Helix 3 on the real kernel (docs/ports/helix.md, sections 7.2 to 7.4):
//! documents the core's checks pass, at the edges of what they measure, each volume by
//! Pappus's theorem (a screw motion of a profile in its axis's half-plane sweeps its area
//! times its centroid's path, 2π r̄ a turn) or, where the core should refuse, the refusal the
//! note gives. Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
use super::helices::{Helix, spring};
use super::pattern_docs::{self, map, names};
use super::sweeps::{box_at, circles, polygon, rectangle, sketch_of};

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::document::FeatureId;
use silico_core::fake::FakeSketches;
use silico_core::kernel::ElementKind;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::Surface;

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

/// A helix's volume against Pappus's, at scale 1 (section 7.8).
const VOLUME: f64 = 1e-5;

fn engine() -> Recompute<KernelPool> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    Recompute::new(pool).with_sketches(FakeSketches::new())
}

fn built(features: &[String]) -> Arc<Model> {
    pattern_docs::published(&engine(), features, HANG)
}

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

/// `feature` built, valid, of `volume` by Pappus; or refused by a structured error naming
/// it: the core's `invalid_input`, or the kernel's failure or invalid result. A panic, a
/// hang, or a valid solid of another volume fails.
#[track_caller]
fn assert_pappus_or_refused(what: &str, model: &Model, feature: &str, volume: f64) {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let s = built.summary().unwrap();
            assert!(s.valid, "{what}: built invalid, {s:?}");
            assert_close(what, s.volume, volume, VOLUME);
        }
        Some(FeatureOutcome::Failed(error)) => {
            assert!(
                matches!(
                    error.code(),
                    ErrorCode::InvalidInput | ErrorCode::KernelFailed | ErrorCode::InvalidResult
                ),
                "{what}: {error:?}"
            );
            assert_eq!(error.feature(), Some(feature), "{what}: {error:?}");
        }
        other => panic!("{what}: {other:?}"),
    }
}

/// The box `b0000001`, 100 on a side from the origin, its corner (100, 100, 100) chamfered
/// 30 by `c0000001` on its three edges there (Edge6, Edge7, and Edge12, FreeCAD's box's),
/// which leaves a triangular face whose outward normal is (1, 1, 1)/√3.
fn chamfered_corner() -> Vec<String> {
    vec![
        box_at("b0000001", [0.0, 0.0, 0.0], 100.0, 100.0, 100.0),
        super::helices::chamfer(
            "c0000001",
            "b0000001",
            &[
                "b0000001.box.Edge6",
                "b0000001.box.Edge7",
                "b0000001.box.Edge12",
            ],
            "30",
        ),
    ]
}

/// The name of the chamfer's face whose plane's normal is (1, 1, 1)/√3.
fn corner_face(model: &Model) -> String {
    let Some(FeatureOutcome::Built { built, .. }) = model.outcome(&id("c0000001")) else {
        panic!(
            "the chamfer isn't built: {:?}",
            model.outcome(&id("c0000001"))
        );
    };
    let shape = silico_kernel::from_brep(built.shape.brep().as_bytes()).unwrap();
    let third = 1.0 / 3.0_f64.sqrt();
    for (element, names) in map(model, "c0000001").iter() {
        if element.kind != ElementKind::Face {
            continue;
        }
        let (_, described) =
            silico_kernel::describe(&shape, ElementKind::Face, element.index, 1).unwrap();
        if let Surface::Plane { normal, .. } = described.faces[0].surface
            && normal.iter().all(|c| (c - third).abs() < 1e-9)
        {
            return names[0].to_string();
        }
    }
    panic!(
        "no face of the chamfer is square to (1, 1, 1): {:?}",
        names(&map(model, "c0000001"))
    );
}

/// The triangle (−9, 1), (0, 7), (9, 1) in sketch `s0000001` on the chamfer's corner face,
/// its x the model's +x projected (so (2, −1, −1)/√6, and its y (0, 1, −1)/√2), swept about
/// the sketch's x axis at `pitch` for one turn.
fn triangle_on_the_corner(face: &str, pitch: &str) -> Vec<String> {
    let mut features = chamfered_corner();
    features.push(
        polygon("s0000001", "xy", &[[-9.0, 1.0], [0.0, 7.0], [9.0, 1.0]]).replace(
            r#""plane": "xy""#,
            &format!(r#""plane": {{"face": "{face}", "x": "+x", "reversed": false}}"#),
        ),
    );
    features.push(
        Helix {
            axis: "x_axis",
            ..Helix::new(pitch, pitch)
        }
        .text(),
    );
    features
}

#[test]
fn a_helix_the_core_sends_from_a_tilted_face_is_never_refused_by_the_kernel() {
    // The core measures the steepness's radius as the kernel does (helix.h,
    // `profile_centre`), and FreeCAD: from the profile's box in the model's axes, not the
    // sketch's. On a face square to (1, 1, 1) whose x is the model's x projected, the
    // triangle's corners are, from the sketch's origin, at (−7.348, 4.381, 2.967), (0, 4.950, −4.950), and
    // (7.348, −2.967, −4.381), the box's centre (0, 0.9915, −0.9915), whose dot with the
    // sketch's y, (0, 1, −1)/√2, is 1.4019 (its box in the sketch's axes, [−9, 9] × [1, 7],
    // would give 4, and a pitch of 400, which the kernel, at 150 times 1.4019, 210.3,
    // refused in its own words). So the core refuses a pitch of 300, and the kernel never
    // sees it.
    let model = built(&chamfered_corner());
    let face = corner_face(&model);
    // A pitch of 100 builds, on the face: the triangle, area 54, its centroid (0, 3) 3 from
    // the axis, swept one turn: 54 · 2π · 3 = 324π. A whole turn's centroid is on the axis,
    // half its height along it from the profile's centroid's foot. The three edges'
    // chamfers are the planes x + y = 170, y + z = 170, and z + x = 170, and the corner's
    // triangle joins their ends, (70, 100, 70), (100, 70, 70), and (70, 70, 100): its plane
    // is x + y + z = 240, so the sketch's origin is the model's projected, (80, 80, 80), and
    // the centroid (80, 80, 80) + 50 (2, −1, −1)/√6.
    let model = built(&triangle_on_the_corner(&face, "100"));
    let Some(FeatureOutcome::Built { built: helix, .. }) = model.outcome(&id("x0000001")) else {
        panic!(
            "a pitch of 100 didn't build: {:?}",
            model.outcome(&id("x0000001"))
        );
    };
    let s = helix.summary().unwrap();
    assert!(s.valid, "{s:?}");
    assert_close("a pitch of 100", s.volume, 324.0 * PI, VOLUME);
    let along = 50.0 / 6.0_f64.sqrt();
    let want = [80.0 + 2.0 * along, 80.0 - along, 80.0 - along];
    for axis in 0..3 {
        assert!(
            (s.center[axis] - want[axis]).abs() <= 1e-4,
            "its centre: got {:?}, want {want:?}",
            s.center
        );
    }
    let model = built(&triangle_on_the_corner(&face, "300"));
    match model.outcome(&id("x0000001")) {
        Some(FeatureOutcome::Failed(error)) => {
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
            assert_eq!(error.parameter(), Some("extent.pitch"), "{error:?}");
            assert_eq!(
                error.message(),
                "helix x0000001's pitch, 300 mm, is more than 100 times its profile's radius, 1.401924 mm (its box's centre's distance from the axis): OCCT's sweep of a helix that steep can fail or crash",
                "the kernel's refusal reached the user: {error:?}"
            );
            assert_eq!(
                error.suggestion(),
                Some(
                    "make the pitch at most 140.192378 mm, or move the profile farther from the axis"
                )
            );
        }
        other => panic!("a pitch of 300 wasn't refused by the core: {other:?}"),
    }
}

/// The rectangle x 1.75 to 2.25, y 0 to 151, on xz (151 tall along the sketch's y axis, its
/// box's centre 2 from it), swept about the y axis at a pitch of 150 to `height`.
fn tall_strip(height: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xz", [1.75, 0.0], 0.5, 151.0),
        spring("150", height),
    ]
}

#[test]
fn a_turn_a_nanometre_short_of_whole_whose_end_lies_on_its_start_is_refused() {
    // With a pitch of 150 and a height of 149.999999, the strip turns 1 − 1/150000000 of a
    // turn: its end face, at heights 149.999999 to 300.999999, lies over its start face's
    // top millimetre (150 to 151) at an angle 2π/150000000 short of it, so no point of the
    // end is more than 2π · 2.25 / 150000000 = 9.4e-8 from the start face: within OCCT's
    // 1e-7, which the kernel builds and `BRepCheck` calls valid (on the CI VM, 2026-12-12).
    // Its travel P − H, 1 nm, is its distance from the start moved a pitch, not from the
    // start, which a strip taller than the pitch has beside its end. Refused as `turns
    // meet`, on `extent.pitch`, as the note's T 0.999999999 case.
    let model = built(&tall_strip("149.999999"));
    let error = match model.outcome(&id("x0000001")) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("a turn ending on its start wasn't refused: {other:?}"),
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.parameter(), Some("extent.pitch"), "{error:?}");
}

#[test]
fn a_turn_short_of_whole_by_more_than_a_sliver_builds_by_pappus() {
    // The same strip to 149.9: its end 2π · 1.75 · 0.1/150 = 7.3e-3 from its start at the
    // nearest, well clear. Area 75.5, centroid 2 from the axis, 149.9/150 of a turn.
    let model = built(&tall_strip("149.9"));
    assert_pappus_or_refused(
        "149.9 of 150",
        &model,
        "x0000001",
        75.5 * 2.0 * PI * 2.0 * 149.9 / 150.0,
    );
}

#[test]
fn a_profile_a_nanometre_off_its_axis_builds_by_pappus_or_is_refused_cleanly() {
    // The core takes a profile 1 nm off the axis (more than its 1e-7). The rectangle x 1e-6
    // to 2.000001, y 0 to 1, swept one turn at a pitch of 5: area 2, centroid 1.000001 from
    // the axis: 4π · 1.000001.
    let model = built(&[
        rectangle("s0000001", "xz", [0.000001, 0.0], 2.0, 1.0),
        spring("5", "5"),
    ]);
    assert_pappus_or_refused("a nanometre off", &model, "x0000001", 4.0 * PI * 1.000001);
}

#[test]
fn a_pitch_of_two_nanometres_swept_half_a_turn_builds_by_pappus_or_is_refused_cleanly() {
    // The spring's disc swept half a turn rising 1 nm: nearly a half revolve, 10π².
    let model = built(&[
        circles("s0000001", "xz", &[([10.0, 0.0], 1.0)]),
        spring("0.000002", "0.000001"),
    ]);
    assert_pappus_or_refused("a pitch of 2 nm", &model, "x0000001", 10.0 * PI * PI);
}

#[test]
fn turns_a_nanometre_apart_build_by_pappus_or_are_refused_cleanly() {
    // The unit square from (10, 0), 4 turns at 1.000001: each turn 1 nm from the next, more
    // than the core's 1e-7. Area 1, centroid 10.5 out: 4 · 2π · 10.5 = 84π.
    let model = built(&[
        rectangle("s0000001", "xz", [10.0, 0.0], 1.0, 1.0),
        spring("1.000001", "4.000004"),
    ]);
    assert_pappus_or_refused("turns 1 nm apart", &model, "x0000001", 84.0 * PI);
}

#[test]
fn a_ribbon_a_micrometre_thick_swept_a_hundred_turns_builds_by_pappus_or_is_refused_cleanly() {
    // 10 wide and 0.001 thick from (5, 0), 100 turns at 0.0011: area 0.01, centroid 10 out,
    // 0.01 · 2π · 10 · 100 = 20π.
    let model = built(&[
        rectangle("s0000001", "xz", [5.0, 0.0], 10.0, 0.001),
        spring("0.0011", "0.11"),
    ]);
    assert_pappus_or_refused("a ribbon", &model, "x0000001", 20.0 * PI);
}

#[test]
fn a_disc_swept_about_an_axis_six_hundred_metres_away_is_refused_as_past_a_kilometre() {
    // The disc r 1 at the sketch's origin, swept one turn at 5 about the line x = −600000:
    // half a turn on it is 1.2 km from the model's origin. Measured from the sketch's origin
    // alone, 1 + 5, the core would send it, and the kernel's path, a hundred times 600 m
    // out, came back as `kernel_failed` ("an element of the helix's pipe isn't in its fixed
    // solid") with no parameter (on the CI VM, 2026-12-12). The core's reach takes the
    // axis's foot's distance from the origin and the profile's farthest from the foot, and
    // refuses it on `extent`.
    let sketch = sketch_of(
        "s0000001",
        "xz",
        &[
            r#"{"id": "pc000001", "x": 0, "y": 0, "construction": false}"#.to_owned(),
            r#"{"id": "pb000001", "x": -600000, "y": 0, "construction": true}"#.to_owned(),
            r#"{"id": "pb000002", "x": -600000, "y": 1, "construction": true}"#.to_owned(),
        ],
        &[
            r#"{"id": "nb000001", "from": "pb000001", "to": "pb000002", "construction": true}"#
                .to_owned(),
        ],
        &[
            r#"{"id": "ca000001", "center": "pc000001", "radius": 1, "construction": false}"#
                .to_owned(),
        ],
        &[],
    );
    let helix = Helix {
        axis: "nb000001",
        ..Helix::new("5", "5")
    };
    let model = built(&[sketch, helix.text()]);
    match model.outcome(&id("x0000001")) {
        Some(FeatureOutcome::Failed(error)) => {
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
            assert_eq!(error.parameter(), Some("extent"), "{error:?}");
        }
        Some(FeatureOutcome::Built { built, .. }) => {
            let s = built.summary().unwrap();
            panic!(
                "built past a kilometre: valid {}, volume {} (Pappus {}), bounds {:?}",
                s.valid,
                s.volume,
                PI * 2.0 * PI * 600_000.0,
                s.bounds
            );
        }
        other => panic!("{other:?}"),
    }
}
