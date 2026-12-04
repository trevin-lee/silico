//! Break-it for M6.10's shell on the real kernel, through the document: thicknesses at the
//! gate's bounds (1 nm and a kilometre), a shell of a shell, a cube whose top edges are
//! rounded shelled through its top or through a round, and a face of a pattern's copy
//! removed. Each expected value is worked by hand or is FreeCAD 1.1.3's for the same solid
//! (`Part.makeThickness`, tolerance 1e-7, run on the CI VM, 2026-12-03, the script's
//! numbers quoted in each test). Sketches are solved as stored, by the fake sketch solver.

use super::close::assert_close;
use super::pattern_docs::{self, direction, failure, linear_as, of, summary, up, with};
use super::shells::{TOP, block, shell};
use super::sweeps::{id, pad, rectangle};

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");
const HANG: Duration = Duration::from_secs(300);

fn built(features: &[String]) -> Arc<Model> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
    pattern_docs::published(&engine, features, HANG)
}

fn cube_shell(thickness: &str, direction: &str, join: &str) -> Vec<String> {
    with(
        block(20.0, "20"),
        &[shell(
            "h0000001",
            "p0000001",
            &[TOP],
            thickness,
            direction,
            join,
        )],
    )
}

#[test]
fn a_wall_one_nanometre_thick_is_refused_either_way_never_built() {
    // The gate takes 1 nm (the format's resolution). Inward, OCCT builds a solid it calls
    // invalid (FreeCAD: valid=False, 0.002); outward, FreeCAD's throws ("gce_MakePln::Value()
    // - no result") and Silico's offset stops. Neither is a wall: each refused, worded as
    // the shell's.
    let error = failure(&built(&cube_shell("0.000001", "inside", "arc")), "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult, "{error:?}");
    assert_eq!(error.feature(), Some("h0000001"));
    assert_eq!(
        error.message(),
        "the kernel's shell of p0000001's solid isn't a valid solid"
    );
    let error = failure(
        &built(&cube_shell("0.000001", "outside", "arc")),
        "h0000001",
    );
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.feature(), Some("h0000001"));
    // The thinnest wall the gate takes can't be made thinner: what to try mustn't say so.
    // Break-it found OCCT's offset stopping (UnknownError) and the shell suggesting "try a
    // thinner wall", which a 1 nm wall can't be (the gate refuses less): it says another
    // thickness now.
    let suggestion = error.suggestion().unwrap();
    assert!(!suggestion.contains("thinner"), "{suggestion}");
}

#[test]
fn a_wall_a_kilometre_thick_outward_is_built_to_its_volume_or_refused_as_data() {
    // The gate's largest thickness, outward with the intersection join: everything within a
    // kilometre of the cube's five kept faces, (2,000,020)² · 1,000,020 − 8,000 =
    // 4,000,160,002,000,000,000 mm³ (FreeCAD: valid, the same). Built at that volume, or
    // refused with a code that isn't Silico's bug.
    let model = built(&cube_shell("1000000", "outside", "intersection"));
    match model.outcome(&id("h0000001")) {
        Some(FeatureOutcome::Built { .. }) => assert_close(
            "a kilometre outward",
            summary(&model, "h0000001").volume,
            4_000_160_002_000_000_000.0,
            1e-9,
        ),
        Some(FeatureOutcome::Failed(error)) => {
            assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
            assert_eq!(error.feature(), Some("h0000001"), "{error:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_shell_of_a_shell_through_its_rim_stops_in_occt_as_in_freecad() {
    // The cube shelled 2 inward, then its rim (the top's name) removed by a second shell,
    // 0.5 and 1 inward: FreeCAD's makeThickness of the same says "BRep_API: command not
    // done". Refused as data, the first shell still built.
    for thickness in ["0.5", "1"] {
        let features = with(
            cube_shell("2", "inside", "arc"),
            &[shell(
                "h0000002",
                "h0000001",
                &[TOP],
                thickness,
                "inside",
                "arc",
            )],
        );
        let model = built(&features);
        assert_close(
            "the first shell",
            summary(&model, "h0000001").volume,
            3392.0,
            1e-9,
        );
        let error = failure(&model, "h0000002");
        assert_eq!(
            error.code(),
            ErrorCode::KernelFailed,
            "{thickness}: {error:?}"
        );
        assert_eq!(error.feature(), Some("h0000002"));
    }
}

/// The cube with its four top edges rounded r 2 (`f0000001`, by the names the pad gives
/// the top's edges), shelled 1 inward removing `faces`.
fn rounded_top(faces: &[&str]) -> Vec<String> {
    let edges: Vec<String> = ["na000001", "na000002", "na000003", "na000004"]
        .iter()
        .map(|line| format!("\"p0000001.pad.Edge(G s0000001.sketch.Edge.{line})\""))
        .collect();
    with(
        block(20.0, "20"),
        &[
            format!(
                r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "p0000001", "edges": [{}], "radius": 2}}"#,
                edges.join(", ")
            ),
            shell("h0000001", "f0000001", faces, "1", "inside", "arc"),
        ],
    )
}

#[test]
fn a_cube_with_a_rounded_top_shelled_through_its_top_is_refused_as_freecads_is_invalid() {
    // The top, bitten by the fillet, keeps its name: the shell finds it. OCCT's result
    // removing it, 1 inward, is invalid (FreeCAD: valid=False, 2,032.129781), so it's
    // refused, never published.
    let error = failure(&built(&rounded_top(&[TOP])), "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult, "{error:?}");
    assert_eq!(error.feature(), Some("h0000001"));
}

#[test]
fn a_round_removed_never_builds_a_wall_larger_than_its_solid() {
    // The round along the x = 20 top edge removed, 1 inward (alone, or with the top): a
    // wall is part of its solid, less than the filleted cube: 8,000 less (1 − π/4) r² L an
    // edge, r³(5/3 − π/2) given back at each of the four mitred corners, 8,000 − 80(4 − π)
    // + 32(5/3 − π/2) = 7,934.395263. FreeCAD's makeThickness gives that volume back for
    // both, and calls it valid: the solid unchanged, no wall. Silico must refuse it, or
    // build something within the solid.
    let round = "f0000001.fillet.Face(G p0000001.pad.Edge(G s0000001.sketch.Edge.na000002))";
    let pi = std::f64::consts::PI;
    let solid = 8000.0 - 80.0 * (4.0 - pi) + 32.0 * (5.0 / 3.0 - pi / 2.0);
    for faces in [vec![round], vec![TOP, round]] {
        let model = built(&rounded_top(&faces));
        assert_close(
            "the rounded cube",
            summary(&model, "f0000001").volume,
            solid,
            1e-9,
        );
        match model.outcome(&id("h0000001")) {
            Some(FeatureOutcome::Built { built, .. }) => {
                let volume = built.summary().unwrap().volume;
                // BREAKS (if it does): a "wall" larger than its solid is built as a shell.
                assert!(volume < solid, "{faces:?}: a wall of {volume} in {solid}");
            }
            Some(FeatureOutcome::Failed(error)) => {
                assert_ne!(error.code(), ErrorCode::Internal, "{error:?}");
                assert_eq!(error.feature(), Some("h0000001"));
            }
            other => panic!("{faces:?}: {other:?}"),
        }
    }
}

#[test]
fn a_face_of_a_patterns_copy_is_removed_by_its_copy_name_as_freecad_shells_it() {
    // A 40 × 20 × 5 plate with a 4 × 4 boss 9 tall at x = 2, patterned twice more 10
    // apart along x; the top of copy 2 (x = 22 to 26) removed by its name, `C2`, and the
    // whole shelled 1 inward: FreeCAD's makeThickness of the same plate and bosses, fused,
    // gives 2,081.699112 (valid; the solid 4,192).
    let features = vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 40.0, 20.0),
        pad("p0000001", None, "s0000001", &up("5")),
        rectangle("s0000002", "xy", [2.0, 8.0], 4.0, 4.0),
        pad("p0000002", Some("p0000001"), "s0000002", &up("9")),
        linear_as(
            "t0000001",
            "p0000002",
            &of("p0000002"),
            &[direction("x", "spacing", "10", 3)],
            "[]",
        ),
        shell(
            "h0000001",
            "t0000001",
            &["t0000001.linear_pattern.Face(C2 p0000002.pad.Face(G s0000002.sketch.Face1))"],
            "1",
            "inside",
            "arc",
        ),
    ];
    let model = built(&features);
    assert_close(
        "the plate",
        summary(&model, "t0000001").volume,
        4192.0,
        1e-9,
    );
    assert_close(
        "the plate shelled through copy 2's top",
        summary(&model, "h0000001").volume,
        2081.699111843,
        1e-9,
    );
}
