//! M6.16's `draft` read on the real kernel (docs/ports/draft.md, decision 4's condition):
//! what OCCT drafted, read back by name. Section 2's H, a 10 mm square with r 2 corners
//! padded 10 and one flat side drafted 5° about xy, reads all eight side faces, the listed
//! one `named` and the seven OCCT drafted through tangency `tangent`, top and bottom absent,
//! byte for byte the contract's `draft/result` example; and section 2's T2 among others, F's
//! already leaning side listed again at its own 10° with the opposite side, reads the leaning
//! one `unchanged` (OCCT gave it no new surface) and the other `named`, the `draft/
//! result-unchanged` example. Each value by hand: the volumes, and each face's name and state
//! written out. A neutral face by name reads the bottom's plane and outward normal.

use super::close::assert_close;
use super::drafts::{BOTTOM, TOP, block, draft, side, sides};
use super::pattern_docs::{self, map, summary, up, with};
use super::sweeps::{pad, sketch_of};

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use silico_core::command::draft::{DraftRead, FaceState, read};
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::document::FeatureId;
use silico_core::fake::FakeSketches;
use silico_core::kernel::ElementKind;
use silico_core::pool::KernelPool;
use silico_core::recompute::{Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

fn built(features: &[String]) -> Arc<Model> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
    pattern_docs::published(&engine, features, HANG)
}

fn read_of(model: &Model, draft: &str) -> DraftRead {
    read(model, &FeatureId::new(draft).unwrap())
        .unwrap_or_else(|p| panic!("{draft}: {:?}", p.errors()))
}

/// `value` as the API writes it, and a newline, as each example file holds it.
fn written<T: ToWire>(value: &T) -> String {
    write(&value.to_wire(), Layout::Canonical).unwrap() + "\n"
}

/// The example `draft/name`, as committed.
fn example(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../silico-core/tests/contract/commands/examples/draft")
        .join(format!("{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Each face the read gives, by name, with its state.
fn faces(read: &DraftRead) -> Vec<(String, Option<FaceState>)> {
    read.faces
        .iter()
        .map(|face| (face.name.as_str().to_owned(), face.state))
        .collect()
}

/// The number of each face of `feature`'s solid the read names, in the read's order.
fn numbers(model: &Model, feature: &str, read: &DraftRead) -> Vec<u32> {
    let map = map(model, feature);
    read.faces
        .iter()
        .map(|face| {
            map.iter()
                .find(|(element, names)| {
                    element.kind == ElementKind::Face
                        && names
                            .first()
                            .is_some_and(|n| n.to_string() == face.name.as_str())
                })
                .map(|(element, _)| element.index)
                .unwrap_or_else(|| panic!("no {} in {feature}", face.name.as_str()))
        })
        .collect()
}

/// A sketch `s0000001` on xy of the 10 mm square from the origin with r 2 corners: its flat
/// sides na000001 (y = 0), na000002 (x = 10), na000003 (y = 10), and na000004 (x = 0), and
/// its corners' arcs, each counter-clockwise about its centre, ra000001 (about (8, 2)),
/// ra000002 (8, 8), ra000003 (2, 8), and ra000004 (2, 2). No constraints: its stored
/// coordinates are its solve.
fn rounded_square() -> String {
    let point = |id: &str, x: f64, y: f64| {
        format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
    };
    let line = |id: &str, from: &str, to: &str| {
        format!(r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": false}}"#)
    };
    let arc = |id: &str, center: &str, start: &str, end: &str| {
        format!(
            r#"{{"id": "{id}", "center": "{center}", "start": "{start}", "end": "{end}", "construction": false}}"#
        )
    };
    let points = [
        point("pa000001", 2.0, 0.0),
        point("pa000002", 8.0, 0.0),
        point("pa000003", 10.0, 2.0),
        point("pa000004", 10.0, 8.0),
        point("pa000005", 8.0, 10.0),
        point("pa000006", 2.0, 10.0),
        point("pa000007", 0.0, 8.0),
        point("pa000008", 0.0, 2.0),
        point("pc000001", 8.0, 2.0),
        point("pc000002", 8.0, 8.0),
        point("pc000003", 2.0, 8.0),
        point("pc000004", 2.0, 2.0),
    ];
    let lines = [
        line("na000001", "pa000001", "pa000002"),
        line("na000002", "pa000003", "pa000004"),
        line("na000003", "pa000005", "pa000006"),
        line("na000004", "pa000007", "pa000008"),
    ];
    let arcs = [
        arc("ra000001", "pc000001", "pa000002", "pa000003"),
        arc("ra000002", "pc000002", "pa000004", "pa000005"),
        arc("ra000003", "pc000003", "pa000006", "pa000007"),
        arc("ra000004", "pc000004", "pa000008", "pa000001"),
    ];
    sketch_of("s0000001", "xy", &points, &lines, &[], &arcs)
}

/// The pad's face generated from arc `arc` of the rounded square: a fillet's face.
fn corner(arc: &str) -> String {
    format!("p0000001.pad.Face(G s0000001.sketch.Edge.{arc})")
}

#[test]
fn a_rounded_squares_one_side_drafted_reads_every_face_of_its_tangent_chain() {
    // Section 2's H: the section, a 10 square with r 2 corners, A₀ = 84 + 4π and P₀ = 24 + 4π,
    // padded 10 is 10A₀ = 965.663706; the right side drafted 5° about xy shrinks it by zt,
    // 10A₀ − 50P₀t + (1000/3)πt² = 813.7220902599457 (t = tan 5°): every side and corner
    // drafted, OCCT reaching the seven not listed through tangency.
    let right = side("na000002");
    let model = built(&[
        rounded_square(),
        pad("p0000001", None, "s0000001", &up("10")),
        draft("d0000001", "p0000001", &[&right], "5", "xy", false),
    ]);
    let t = libm::tan(5.0_f64.to_radians());
    let (a0, p0) = (84.0 + 4.0 * PI, 24.0 + 4.0 * PI);
    assert_close("pad", summary(&model, "p0000001").volume, 10.0 * a0, 1e-9);
    assert_close(
        "draft",
        summary(&model, "d0000001").volume,
        10.0 * a0 - 50.0 * p0 * t + 1000.0 / 3.0 * PI * t * t,
        1e-9,
    );
    let read = read_of(&model, "d0000001");
    // Every side face, by name: the listed one named, the other seven tangent; the top and
    // bottom (neither listed nor drafted) absent.
    let mut got = faces(&read);
    got.sort();
    let mut want: Vec<(String, Option<FaceState>)> = vec![
        (side("na000001"), Some(FaceState::Tangent)),
        (side("na000002"), Some(FaceState::Named)),
        (side("na000003"), Some(FaceState::Tangent)),
        (side("na000004"), Some(FaceState::Tangent)),
        (corner("ra000001"), Some(FaceState::Tangent)),
        (corner("ra000002"), Some(FaceState::Tangent)),
        (corner("ra000003"), Some(FaceState::Tangent)),
        (corner("ra000004"), Some(FaceState::Tangent)),
    ];
    want.sort();
    assert_eq!(got, want);
    assert!(
        faces(&read)
            .iter()
            .all(|(name, _)| name != TOP && name != BOTTOM)
    );
    // In the base's face order, each face's number rising.
    let order = numbers(&model, "p0000001", &read);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    // The plane as sent: xy through the origin, +Z.
    let plane = read.neutral.as_ref().unwrap();
    assert_eq!(plane.point.map(|c| c.nm()), [0; 3]);
    assert_eq!(plane.normal, [0.0, 0.0, 1.0]);
    assert_eq!((read.problems.len(), read.problems_total), (0, 0));
    assert_eq!(written(&read), example("result"));
}

#[test]
fn a_leaning_side_listed_again_at_its_own_angle_beside_another_reads_unchanged() {
    // Section 2's T2 among others: F's solid (the cube's x = 10 side leaning 10°), that side
    // and the x = 0 side drafted 10° about xy. OCCT gives the leaning side no new surface,
    // so it's `unchanged`, and drafts the x = 0 side: each side now loses its wedge,
    // 1,000 − 2 · 500 tan 10° = 823.6730..., the volume by hand. At 5° both are drafted,
    // 1,000 − 2 · 500 tan 5°.
    let [_, right, _, left] = sides();
    let again = |angle: &str| {
        built(&with(
            block(10.0, "10"),
            &[
                draft("d0000001", "p0000001", &[&right], "10", "xy", false),
                draft("d0000002", "d0000001", &[&right, &left], angle, "xy", false),
            ],
        ))
    };
    let model = again("10");
    let ten = libm::tan(10.0_f64.to_radians());
    assert_close(
        "d0000002",
        summary(&model, "d0000002").volume,
        1000.0 - 1000.0 * ten,
        1e-9,
    );
    let read = read_of(&model, "d0000002");
    let mut got = faces(&read);
    got.sort();
    let mut want = vec![
        (right.clone(), Some(FaceState::Unchanged)),
        (left.clone(), Some(FaceState::Named)),
    ];
    want.sort();
    assert_eq!(got, want);
    let order = numbers(&model, "d0000001", &read);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    assert_eq!(written(&read), example("result-unchanged"));
    let model = again("5");
    let five = libm::tan(5.0_f64.to_radians());
    assert_close(
        "d0000002",
        summary(&model, "d0000002").volume,
        1000.0 - 1000.0 * five,
        1e-9,
    );
    let mut got = faces(&read_of(&model, "d0000002"));
    got.sort();
    let mut want = vec![
        (right, Some(FaceState::Named)),
        (left, Some(FaceState::Named)),
    ];
    want.sort();
    assert_eq!(got, want);
}

#[test]
fn a_neutral_face_by_name_reads_its_plane_and_its_outward_normal() {
    // The cube's four sides about its bottom face: the plane z = 0, its outward normal −Z.
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    let model = built(&with(
        block(10.0, "10"),
        &[draft("d0000001", "p0000001", &refs, "5", BOTTOM, false)],
    ));
    let read = read_of(&model, "d0000001");
    let plane = read.neutral.as_ref().unwrap();
    assert_eq!(plane.point[2].nm(), 0, "{plane:?}");
    assert_eq!(plane.normal, [0.0, 0.0, -1.0]);
    // About the bottom, pulling −Z, the sides lean out going up: A′'s solid,
    // 1,000 + 2,000t + 4,000t²/3.
    let t = libm::tan(5.0_f64.to_radians());
    assert_close(
        "d0000001",
        summary(&model, "d0000001").volume,
        1000.0 + 2000.0 * t + 4000.0 * t * t / 3.0,
        1e-9,
    );
    assert!(
        read.faces
            .iter()
            .all(|face| face.state == Some(FaceState::Named))
    );
    assert_eq!(read.faces.len(), 4);
}
