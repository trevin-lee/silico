//! /break-it on patterns of holes (M6.12 D2, docs/ports/hole.md, section 7.7) on the real
//! kernel: copies that land on their original, copies that overlap each other, and a hole
//! patterned about an axis through it; and M6.0 section 4.3's rule (Fable, 2026-12-03), a
//! copy or hole each of whose faces in the result is also an earlier input's changing
//! nothing, on pockets and holes. Every volume by hand. A test that breaks the code is
//! kept failing with a `// BREAKS:` comment; one that passes stays as protection.

use super::cached::{Counted, Scratch};
use super::close::assert_close;
use super::holes::{NONE, at, flat, hole, through};
use super::pattern_docs::{self, down, of, polar, summary, with};
use super::sweeps::{circles, id, pad, pocket, rectangle};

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
    // M6.0 section 4.3's rule (Fable, 2026-12-03): the copy that lands on its original
    // shares its faces with the original's in OCCT's history, every one of them, so it
    // changed nothing.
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
    // It landed: its hole's every face in the result is the original's, and the warning
    // says so, naming the hole's point (Fable, 2026-12-04).
    let said = warnings(&model);
    assert!(
        said.iter().any(|w| w.message()
            == "mirror m0000001: the copy of the hole at point pa000001 in instance 1 removes nothing (each of its faces in the result is also the base's or an earlier copy's)"),
        "{said:#?}"
    );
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

/// The 40 × 40 plate centred on the origin, 10 thick, its top the xy plane: `p0000001`.
fn plate() -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
    ]
}

const PLATE: f64 = 16000.0;

#[test]
fn a_two_fold_slot_turned_four_times_names_the_instances_that_land_on_earlier_ones() {
    // A 20 × 4 slot 2 deep centred on the disc's axis, 4 about z over 360°: instance 1 at
    // 90° cuts the cross; instance 2 at 180° lands on the original and instance 3 at 270° on
    // instance 1. The cross is 80 + 80 − 16 = 144 mm² by 2: 288 removed.
    let model = built(&with(
        vec![
            circles("s0000001", "xy", &[([0.0, 0.0], 30.0)]),
            pad("p0000001", None, "s0000001", &down("10")),
        ],
        &[
            rectangle("s0000002", "xy", [-10.0, -2.0], 20.0, 4.0),
            pocket(
                "q0000001",
                "p0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 2, "reversed": false}"#,
            ),
            polar("t0000001", "q0000001", &of("q0000001"), "z", "360", 4),
        ],
    ));
    assert_close(
        "the cross",
        DISC - built_valid(&model, "t0000001"),
        288.0,
        1e-9,
    );
    assert_eq!(changed_nothing(&model, "t0000001"), ["2", "3"]);
    let said = warnings(&model);
    assert!(
        said.iter().any(|w| w.message()
            == "polar_pattern t0000001: the copies of instances 2 and 3 remove nothing (each face of theirs in the result is also the base's or an earlier copy's)"),
        "{said:#?}"
    );
}

#[test]
fn a_blind_pocket_stepped_down_its_own_axis_is_not_named() {
    // A 10 × 10 pocket 2 deep, stepped 1 down z: its copy overlaps it but reaches 1 deeper,
    // its own floor in the result: 10 × 10 × 3 = 300 removed, no instance named.
    let model = built(&with(
        plate(),
        &[
            rectangle("s0000002", "xy", [-5.0, -5.0], 10.0, 10.0),
            pocket(
                "q0000001",
                "p0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 2, "reversed": false}"#,
            ),
            pattern_docs::linear_as(
                "t0000001",
                "q0000001",
                &of("q0000001"),
                &[r#"{"along": "z", "reversed": true, "distribution": {"type": "spacing", "length": 1}, "count": 2}"#.to_owned()],
                "[]",
            ),
        ],
    ));
    assert_close(
        "three deep",
        PLATE - built_valid(&model, "t0000001"),
        300.0,
        1e-9,
    );
    assert!(changed_nothing(&model, "t0000001").is_empty());
}

#[test]
fn a_pocket_straddling_a_step_is_not_named_and_one_resting_on_its_floor_is() {
    // A 40 × 20 block 10 thick, its half x > 20 stepped down 5 (6000); a 10 × 10 pocket 5
    // deep at x 5 to 15 (5500), stepped 10 along x twice: instance 1, x 15 to 25, straddles
    // the step and removes x 15 to 20, 250 (5250); instance 2, x 25 to 35, lies in the void
    // over the step, its floor flush on the step's floor, and changes nothing.
    let model = built(&[
        rectangle("s0000001", "xy", [0.0, 0.0], 40.0, 20.0),
        pad("p0000001", None, "s0000001", &down("10")),
        rectangle("s0000002", "xy", [20.0, 0.0], 20.0, 20.0),
        pocket(
            "q0000001",
            "p0000001",
            "s0000002",
            r#"{"type": "one_side", "length": 5, "reversed": false}"#,
        ),
        rectangle("s0000003", "xy", [5.0, 5.0], 10.0, 10.0),
        pocket(
            "q0000002",
            "q0000001",
            "s0000003",
            r#"{"type": "one_side", "length": 5, "reversed": false}"#,
        ),
        pattern_docs::linear_as(
            "t0000001",
            "q0000002",
            &of("q0000002"),
            &[pattern_docs::direction("x", "spacing", "10", 3)],
            "[]",
        ),
    ]);
    assert_close("the step", built_valid(&model, "q0000001"), 6000.0, 1e-9);
    assert_close("straddled", built_valid(&model, "t0000001"), 5250.0, 1e-9);
    assert_eq!(changed_nothing(&model, "t0000001"), ["2"]);
}

#[test]
fn a_hole_drilled_onto_a_same_size_hole_is_named_and_onto_a_shallower_one_is_not() {
    // A ⌀6 hole 5 deep, flat, at the origin (45π); a second hole of two points, the origin
    // and (10, 0), alike: its hole at the origin lands on the first, every face of it the
    // first's, and is named; the other cuts: 90π in all.
    let first = |depth: &str| {
        with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &flat(depth, false),
                ),
            ],
        )
    };
    let model = built(&with(
        first("5"),
        &[
            at("s0000003", "xy", &[[0.0, 0.0], [10.0, 0.0]]),
            hole(
                "h0000002",
                "h0000001",
                "s0000003",
                "6",
                NONE,
                &flat("5", false),
            ),
        ],
    ));
    assert_close(
        "two holes",
        PLATE - built_valid(&model, "h0000002"),
        90.0 * PI,
        1e-9,
    );
    let said = warnings(&model);
    let named: Vec<_> = said
        .iter()
        .filter(|w| w.code() == silico_core::WarningCode::HolesChangedNothing)
        .collect();
    assert_eq!(named.len(), 1, "{said:#?}");
    assert_eq!(named[0].elements(), ["pa000001"]);
    assert_eq!(
        named[0].message(),
        "hole h0000002: the hole at point pa000001 of sketch s0000003 removes nothing (each of its faces in the result is also the base's or an earlier hole's)"
    );
    // Onto a hole 3 deep, the same hole reaches 2 deeper, its own wall and floor: 45π in
    // all, and nothing named.
    let model = built(&with(
        first("3"),
        &[
            at("s0000003", "xy", &[[0.0, 0.0]]),
            hole(
                "h0000002",
                "h0000001",
                "s0000003",
                "6",
                NONE,
                &flat("5", false),
            ),
        ],
    ));
    assert_close(
        "one hole 5 deep",
        PLATE - built_valid(&model, "h0000002"),
        45.0 * PI,
        1e-9,
    );
    assert!(
        warnings(&model)
            .iter()
            .all(|w| w.code() != silico_core::WarningCode::HolesChangedNothing)
    );
}

/// The plate with a ⌀2 hole through it at the origin, `h0000001`, patterned 3 × 3 at a 1.2
/// pitch along x and y, `t0000001`, skipping `skip`.
fn hole_grid(skip: &str) -> Vec<String> {
    with(
        plate(),
        &[
            at("s0000002", "xy", &[[0.0, 0.0]]),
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
                &[
                    pattern_docs::direction("x", "spacing", "1.2", 3),
                    pattern_docs::direction("y", "spacing", "1.2", 3),
                ],
                skip,
            ),
        ],
    )
}

#[test]
fn an_inner_hole_whose_walls_lie_in_its_neighbours_is_not_named_as_it_alone_cuts_its_core() {
    // ⌀2 holes through the plate at a 1.2 pitch, 3 × 3: the centre hole's wall lies wholly
    // inside its neighbours, so none of its faces is in the result, yet it alone removes its
    // core. The faces' rule alone named it, instance 1,1 (pinned so until the boolean's
    // cells closed it, docs/ports/boolean-cells.md); the cells show it holding a piece of
    // the base no earlier copy holds, so nothing is said. The core, by hand: the points
    // within 1 of the centre and further than 1 from each of its four neighbours 1.2 away
    // (the diagonal ones, 1.697 away, reach none of it), 8 ∫₀ᵃ (1.2 − √(1 − y²) − y) dy
    // with a = (1.2 − √0.56)/2 where the arc meets the diagonal: 0.172807 mm², 1.72807 mm³
    // through the 10. The nine's union, 17.889602 mm² (integrated by hand in Python between
    // the circles' crossings to 1e-12), is the volume removed, 178.896015.
    let grid = |skip: &str| built(&hole_grid(skip));
    let model = grid("[]");
    assert_close(
        "the nine holes' union",
        PLATE - built_valid(&model, "t0000001"),
        178.896_015_239_359_3,
        1e-9,
    );
    assert!(changed_nothing(&model, "t0000001").is_empty());
    let said = warnings(&model);
    assert!(
        said.iter()
            .all(|w| w.code() != silico_core::WarningCode::InstancesChangedNothing),
        "{said:#?}"
    );
    // That the centre cuts, shown another way: skipped, its core is left standing free of
    // the plate, a second solid, which the step refuses (decision 6).
    let skipped = grid("[[1, 1]]");
    let message = refused(&skipped, "t0000001");
    assert!(
        message.contains("cuts its base") && message.contains("the result is 2 solids"),
        "{message}"
    );
}

#[test]
fn the_inner_holes_verdict_is_worked_out_again_from_the_cells_the_cache_kept() {
    // The grid above, rebuilt by two sessions through one cache directory: the first on the
    // kernel, the second from the cache alone, asking the kernel nothing. A cache hit works
    // out each instance's verdict again from the step's history (`pattern::verdict`), and
    // the centre hole, none of whose faces is in the result, is told from one that changes
    // nothing only by its cells (its core, a piece of the plate no earlier input holds). So
    // the cells must come back from the cache whole: each time, no instance is named, no
    // warning is given, and the nine holes' union, 178.896015 by hand, is removed.
    let scratch = Scratch::new("hole-grid-cells");
    let features = hole_grid("[]");
    for from_the_cache in [false, true] {
        let engine = Recompute::with_cache(Counted::new(WORKER, 2), scratch.cache())
            .with_sketches(FakeSketches::new());
        let model = pattern_docs::published(&engine, &features, HANG);
        assert_eq!(
            engine.kernel().asked() == 0,
            from_the_cache,
            "{from_the_cache}"
        );
        assert_close(
            "the nine holes' union",
            PLATE - built_valid(&model, "t0000001"),
            178.896_015_239_359_3,
            1e-9,
        );
        assert!(
            changed_nothing(&model, "t0000001").is_empty(),
            "{from_the_cache}: {:?}",
            changed_nothing(&model, "t0000001")
        );
        let said = warnings(&model);
        assert!(
            said.iter()
                .all(|w| w.code() != silico_core::WarningCode::InstancesChangedNothing),
            "{from_the_cache}: {said:#?}"
        );
    }
}
