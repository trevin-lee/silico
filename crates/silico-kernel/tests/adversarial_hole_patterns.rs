//! /break-it on patterns of holes (M6.12 D2, docs/ports/hole.md, section 7.7) on the real
//! kernel: copies that land on their original, copies that overlap each other, and a hole
//! patterned about an axis through it. Every volume by hand. A test that breaks the code is
//! kept failing with a `// BREAKS:` comment; one that passes stays as protection.

use super::close::assert_close;
use super::holes::{NONE, at, hole, through};
use super::pattern_docs::{self, down, of, polar, summary, with};
use super::sweeps::{circles, id, pad};

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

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

/// A disc r 30, 10 thick, its top the xy plane, centred on the origin, with hole
/// `h0000001`, ⌀`diameter` through it at `points`, then `pattern`.
fn disc_hole(points: &[[f64; 2]], diameter: &str, pattern: String) -> Vec<String> {
    with(
        vec![
            circles("s0000001", "xy", &[([0.0, 0.0], 30.0)]),
            pad("p0000001", None, "s0000001", &down("10")),
        ],
        &[
            at("s0000002", "xy", points),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                diameter,
                NONE,
                &through(false),
            ),
            pattern,
        ],
    )
}

const DISC: f64 = PI * 900.0 * 10.0;

/// The instances of `feature`'s first step that change nothing, as the warning words them.
fn changed_nothing(model: &Model, feature: &str) -> Vec<String> {
    model.pattern_verdicts(&id(feature)).unwrap()[0]
        .changed_nothing
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn built_valid(model: &Model, feature: &str) -> f64 {
    assert!(
        matches!(
            model.outcome(&id(feature)),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id(feature))
    );
    let s = summary(model, feature);
    assert!(s.valid, "{s:?}");
    s.volume
}

/// `feature`'s failure's message: a step that changes nothing (M6.0 decision 6, S7).
fn refused(model: &Model, feature: &str) -> String {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.message().to_owned(),
        other => panic!("{feature} wasn't refused: {other:?}"),
    }
}

#[test]
fn a_hole_on_a_polar_patterns_axis_is_copied_onto_itself_and_the_step_refused() {
    // A ⌀4 hole at the origin, patterned 4 about z: each copy lands on the hole it copies,
    // so the step removes nothing, refused as a pocket's pattern would be (S7), never built
    // as though it cut.
    let model = built(&disc_hole(
        &[[0.0, 0.0]],
        "4",
        polar("t0000001", "h0000001", &of("h0000001"), "z", "360", 4),
    ));
    let message = refused(&model, "t0000001");
    assert!(
        message.starts_with("polar_pattern t0000001 removes nothing from its base h0000001"),
        "{message}"
    );
}

#[test]
fn a_hole_on_a_mirrors_plane_is_mirrored_onto_itself_and_the_step_refused() {
    // A ⌀4 hole at (0, 10), on the yz plane, mirrored about it: the copy is the hole, so the
    // mirror removes nothing, refused as a notch mirrored about its own plane of symmetry is
    // (M6.0 decision 9's example).
    let model = built(&disc_hole(
        &[[0.0, 10.0]],
        "4",
        pattern_docs::mirror("m0000001", "h0000001", &of("h0000001"), "yz"),
    ));
    let message = refused(&model, "m0000001");
    assert!(
        message.starts_with("mirror m0000001 removes nothing from its base h0000001"),
        "{message}"
    );
}

#[test]
fn a_two_point_hole_mirrored_with_one_point_on_the_plane_names_its_instance() {
    // Holes at (0, 10) and (10, 10), mirrored about yz: the copy of (0, 10) is that hole
    // again, the copy of (10, 10) is new at (−10, 10). The instance cut, but one of its
    // holes changed nothing, so it's named (decision 7): three holes, 120π.
    // BREAKS: decision 6 judges a copy by its faces in the result, and the copy that lands
    // on its original shares its faces with the original's in OCCT's history, so it reads
    // as cutting and the instance isn't named (raised with the coordinator, 2026-12-04).
    let model = built(&disc_hole(
        &[[0.0, 10.0], [10.0, 10.0]],
        "4",
        pattern_docs::mirror("m0000001", "h0000001", &of("h0000001"), "yz"),
    ));
    assert_close(
        "three holes",
        DISC - built_valid(&model, "m0000001"),
        120.0 * PI,
        1e-9,
    );
    assert_eq!(changed_nothing(&model, "m0000001"), ["1"]);
}

#[test]
fn copies_that_overlap_their_original_cut_the_union_of_the_two() {
    // A ⌀4 hole at the origin stepped 2 along x once: two discs r 2 two apart, overlapping
    // in a lens of 2r² acos(d/2r) − (d/2)√(4r² − d²) = 8π/3 − √12; their union through 10 is
    // 10 (8π − 8π/3 + √12) = 10 (16π/3 + √12). Neither changes nothing.
    let model = built(&disc_hole(
        &[[0.0, 0.0]],
        "4",
        pattern_docs::linear_as(
            "t0000001",
            "h0000001",
            &of("h0000001"),
            &[pattern_docs::direction("x", "spacing", "2", 2)],
            "[]",
        ),
    ));
    let union = 10.0 * (16.0 * PI / 3.0 + 12f64.sqrt());
    assert_close(
        "two overlapping holes",
        DISC - built_valid(&model, "t0000001"),
        union,
        1e-9,
    );
    assert!(changed_nothing(&model, "t0000001").is_empty());
}
