//! The sweep oracle (docs/ports/sweep.md, section 8's M6.S4): the cases of
//! tests/oracle/sweeps.silico (protected), each sweep and sweep cut built by FreeCAD 1.1.3 as
//! PartDesign's `AdditivePipe` or `SubtractivePipe` (`Refine = False`), its `Profile` the
//! sweep's sketch and its `Spine` the path sketch's edges, `Mode` `Standard` for `follow` and `Fixed` for
//! `fixed`. TestPipe's two cases, TestTopologicalNamingProblem's pipe and sub pipe (its box
//! a sketched pad), and section 2's built rows but S8 with an annulus, each checked against
//! its expected values, worked by hand in its note; that a sweep built wrong disagrees; S8
//! with an annulus, where FreeCAD fills the hole and Silico builds the tube, each against its
//! hand value; and Silico's rebuild, compared with FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::path::Path;

use serde_json::{Value, json};
use silico_core::recompute::FeatureOutcome;
use silico_oracle::Outcome;
use silico_oracle::compare::Tolerance;
use silico_oracle::features::{
    self, Cases, FeatureCase, Ours, PartDesignFeature, Pipe, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

/// The sweep cases, by name, in the file's order: the three pads a cut is made from are
/// cases too.
const SWEEPS: [&str; 28] = [
    "sweep_simple_additive",
    "sweep_subtractive_pad",
    "sweep_simple_subtractive",
    "sweep_tnp",
    "sweep_tnp_box",
    "sweep_tnp_sub",
    "sweep_line",
    "sweep_quarter_arc",
    "sweep_quarter_arc_to_profile",
    "sweep_line_arc_line",
    "sweep_oblique",
    "sweep_rectangle_arc",
    "sweep_annulus_tube",
    "sweep_torus",
    "sweep_torus_from_far_side",
    "sweep_rounded_square",
    "sweep_square_offset",
    "sweep_square_offset_fixed",
    "sweep_s_curve",
    "sweep_beside",
    "sweep_touching_axis",
    "sweep_back_past_start",
    "sweep_annulus_line_arc_line",
    "sweep_holed_square_arc",
    "sweep_square_away_from_arc",
    "sweep_block",
    "sweep_cut_quarter_arc",
    "sweep_square_offset_fixed_line_arc",
];

fn cases() -> Cases {
    features::load_sweeps(Path::new(CASES)).unwrap().unwrap()
}

fn report(found: &[String]) -> String {
    format!("{} cases:\n{}", found.len(), found.join("\n"))
}

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .clone()
}

/// The pipe in `case`'s model: the last feature FreeCAD builds.
fn pipe_of(case: &mut FeatureCase) -> &mut Pipe {
    match case.model.last_mut() {
        Some(PartDesignFeature::Pipe(pipe)) => pipe,
        other => panic!("{}'s model ends with {other:?}", case.name),
    }
}

/// A document of sweep cases holding `features` alone, loaded from a directory of its own.
fn loaded(features: Value) -> Cases {
    let document = json!({
        "silico": 1,
        "units": {"length": "mm", "resolution": "1nm"},
        "naming": 11,
        "features": features,
    });
    let temp = tempfile::Builder::new()
        .prefix("silico-sweep-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(
        temp.path().join(features::SWEEPS),
        serde_json::to_string_pretty(&document).unwrap(),
    )
    .unwrap();
    features::load_sweeps(temp.path()).unwrap().unwrap()
}

#[test]
fn the_sweep_file_holds_every_case_of_the_step() {
    // TestPipe's two cases, the TNP pipe and sub pipe, and section 2's built rows, each built
    // by FreeCAD as its pipe: its profile the sweep's sketch, its spine the path's, Standard
    // for follow and Fixed for fixed, subtractive for a sweep cut.
    let cases = cases();
    let names: Vec<&str> = cases.cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, SWEEPS);
    let mut pipes = Vec::new();
    for name in SWEEPS {
        let mut case = case(&cases.cases, name);
        if let Some(PartDesignFeature::Pipe(_)) = case.model.last() {
            let pipe = pipe_of(&mut case).clone();
            pipes.push((name, pipe.profile, pipe.spine, pipe.mode, pipe.subtractive));
        }
    }
    let row = |name: &'static str, profile: &str, spine: &str, mode, subtractive| {
        (
            name,
            profile.to_owned(),
            spine.to_owned(),
            mode,
            subtractive,
        )
    };
    assert_eq!(
        pipes,
        [
            row(
                "sweep_simple_additive",
                "s0000001",
                "s0000002",
                "Standard",
                false
            ),
            row(
                "sweep_simple_subtractive",
                "s0000001",
                "s0000002",
                "Standard",
                true
            ),
            row("sweep_tnp", "s0000004", "s0000002", "Standard", false),
            row("sweep_tnp_sub", "s0000004", "s0000002", "Standard", true),
            row("sweep_line", "s0000006", "s0000007", "Standard", false),
            row(
                "sweep_quarter_arc",
                "s0000006",
                "s0000008",
                "Standard",
                false
            ),
            row(
                "sweep_quarter_arc_to_profile",
                "s0000006",
                "s0000009",
                "Standard",
                false
            ),
            row(
                "sweep_line_arc_line",
                "s0000006",
                "s0000010",
                "Standard",
                false
            ),
            row("sweep_oblique", "s0000006", "s0000011", "Standard", false),
            row(
                "sweep_rectangle_arc",
                "s0000012",
                "s0000008",
                "Standard",
                false
            ),
            row(
                "sweep_annulus_tube",
                "s0000013",
                "s0000014",
                "Standard",
                false
            ),
            row("sweep_torus", "s0000015", "s0000016", "Standard", false),
            row(
                "sweep_torus_from_far_side",
                "s0000017",
                "s0000016",
                "Standard",
                false
            ),
            row(
                "sweep_rounded_square",
                "s0000015",
                "s0000018",
                "Standard",
                false
            ),
            row(
                "sweep_square_offset",
                "s0000019",
                "s0000020",
                "Standard",
                false
            ),
            row(
                "sweep_square_offset_fixed",
                "s0000019",
                "s0000020",
                "Fixed",
                false
            ),
            row("sweep_s_curve", "s0000021", "s0000022", "Standard", false),
            row("sweep_beside", "s0000006", "s0000023", "Standard", false),
            row(
                "sweep_touching_axis",
                "s0000024",
                "s0000025",
                "Standard",
                false
            ),
            row(
                "sweep_back_past_start",
                "s0000006",
                "s0000026",
                "Standard",
                false
            ),
            row(
                "sweep_annulus_line_arc_line",
                "s0000013",
                "s0000010",
                "Standard",
                false
            ),
            row(
                "sweep_holed_square_arc",
                "s0000027",
                "s0000008",
                "Standard",
                false
            ),
            row(
                "sweep_square_away_from_arc",
                "s0000028",
                "s0000029",
                "Standard",
                false
            ),
            row(
                "sweep_cut_quarter_arc",
                "s0000006",
                "s0000008",
                "Standard",
                true
            ),
            row(
                "sweep_square_offset_fixed_line_arc",
                "s0000019",
                "s0000031",
                "Fixed",
                false
            ),
        ]
    );
    // A pipe's model holds both its sketches, before it: the profile and the path.
    for name in SWEEPS {
        let mut case = case(&cases.cases, name);
        let Some(PartDesignFeature::Pipe(_)) = case.model.last() else {
            continue;
        };
        let pipe = pipe_of(&mut case).clone();
        for sketch in [&pipe.profile, &pipe.spine] {
            assert!(
                case.model
                    .iter()
                    .any(|f| matches!(f, PartDesignFeature::Sketch { id, .. } if id == sketch)),
                "{name} builds no sketch {sketch}: {:?}",
                case.model
            );
        }
    }
}

#[test]
fn every_sweep_case_is_held_to_its_shapes_tolerance() {
    // A sweep's walls are swept surfaces, curved: each sweep is held to the curved tolerance,
    // and each cut, a boolean of curved shapes, to the curved boolean one; the pads it cuts
    // are planar (compare.rs). A looser one (the helix's, 1e-5) would pass every case here.
    let cases = cases();
    for c in &cases.cases {
        let want = match c.name.as_str() {
            "sweep_subtractive_pad" | "sweep_tnp_box" | "sweep_block" => Tolerance::PLANAR,
            "sweep_simple_subtractive" | "sweep_tnp_sub" | "sweep_cut_quarter_arc" => {
                Tolerance::CURVED_BOOLEAN
            }
            _ => Tolerance::CURVED,
        };
        assert_eq!(c.tolerance, want, "{}", c.name);
    }
}

#[test]
fn freecad_builds_every_sweep_case_to_its_expected_values() {
    // Each case built by FreeCAD 1.1.3's PartDesign, unrefined: its volume, area, counts,
    // box, and center are the ones worked by hand in its note.
    let described = features::described(&cases()).unwrap();
    let theirs = features::freecad(&described).unwrap();
    assert_eq!(theirs.len(), described.len());
    let mut wrong = Vec::new();
    for (case, outcome) in described.iter().zip(&theirs) {
        let how = against_expected(case, outcome);
        if !how.is_empty() {
            wrong.push(format!("{}: {}", case.name, how.join("; ")));
        }
    }
    assert!(wrong.is_empty(), "{}", report(&wrong));
}

#[test]
fn every_sweep_case_matches_freecad() {
    // Silico's rebuild of the document through the core's commands, each case compared with
    // FreeCAD's and with its expected values: every one of them.
    let differ: Vec<String> = features::run(&cases())
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert!(differ.is_empty(), "{}", report(&differ));
}

#[test]
fn the_harness_catches_a_sweep_built_wrong() {
    // Each of the pipe's choices done wrong on a case FreeCAD builds to its expected values:
    // the expected values say so.
    let described = features::described(&cases()).unwrap();
    let with = |name: &str, spoil: fn(&mut Pipe)| {
        let mut spoiled = case(&described, name);
        spoil(pipe_of(&mut spoiled));
        spoiled
    };
    let wrong = [
        // Fixed, the square beside the arc is carried, never turned: 320, not 120 pi.
        with("sweep_square_offset", |p| p.mode = "Fixed"),
        // Standard, the fixed one turns with the arc: 120 pi, not 320.
        with("sweep_square_offset_fixed", |p| p.mode = "Standard"),
        // Fused, not cut, the cube inside the box leaves it 1,000, not 999.
        with("sweep_tnp_sub", |p| p.subtractive = false),
        // Along S4b's arc, which bends toward +x, the tube's box isn't S4's.
        with("sweep_quarter_arc", |p| p.spine = "s0000009".to_owned()),
    ];
    let theirs = features::freecad(&wrong).unwrap();
    for (case, outcome) in wrong.iter().zip(&theirs) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{} built wrong passes: {outcome:?}",
            case.name
        );
    }
    // By hand: the two orientations swap their volumes.
    let volume = |at: usize| match &theirs[at] {
        Outcome::Built(measured) => measured.volume,
        other => panic!("{other:?}"),
    };
    assert!((volume(0) - 320.0).abs() < 1e-6, "{:?}", theirs[0]);
    assert!((volume(1) - 120.0 * PI).abs() < 1e-6, "{:?}", theirs[1]);
}

#[test]
fn freecad_fills_the_annulus_torus_and_silico_builds_the_tube() {
    // S8 with an annulus r 2 and r 1 (section 2): Silico sweeps each loop and builds the tube,
    // 160 pi^2 - 40 pi^2 = 120 pi^2 by Pappus, its walls 160 pi^2 + 80 pi^2; FreeCAD 1.1.3
    // fills the hole (its regression, a2c5788a98, section 4) and builds the solid torus,
    // 160 pi^2 = 1,579.136704, recorded here as its own, not copied.
    let pi2 = PI * PI;
    let cases = loaded(json!([
        {
            "id": "s0000001", "type": "sketch", "v": 1, "name": "annulus_at_20", "plane": "xy",
            "points": [{"id": "pa000001", "x": 20, "y": 0, "construction": false}],
            "lines": [],
            "circles": [
                {"id": "ca000001", "center": "pa000001", "radius": 2, "construction": false},
                {"id": "ca000002", "center": "pa000001", "radius": 1, "construction": false}
            ],
            "arcs": [], "constraints": []
        },
        {
            "id": "s0000002", "type": "sketch", "v": 1, "name": "circle_r20", "plane": "xz",
            "points": [{"id": "pa000001", "x": 0, "y": 0, "construction": false}],
            "lines": [],
            "circles": [
                {"id": "ca000001", "center": "pa000001", "radius": 20, "construction": false}
            ],
            "arcs": [], "constraints": []
        },
        {
            "id": "e0000001", "type": "sweep", "v": 1, "name": "sweep_annulus_torus",
            "sketch": "s0000001", "path": "s0000002", "orientation": "follow",
            "note": format!(
                "S8 with an annulus: a tube. Expected: volume {}; area {}; box -22 -2 -22 22 2 22; center 0 0 0.",
                120.0 * pi2,
                240.0 * pi2
            )
        }
    ]));
    let described = features::described(&cases).unwrap();
    let torus = case(&described, "sweep_annulus_torus");
    let theirs = features::freecad(std::slice::from_ref(&torus)).unwrap();
    let Outcome::Built(filled) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!((filled.volume - 160.0 * pi2).abs() < 1e-6, "{filled:?}");
    assert!((filled.volume - 1_579.136_704).abs() < 5e-7, "{filled:?}");
    assert!(!against_expected(&torus, &theirs[0]).is_empty());
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let Ours::Built(tube) = &ours[0] else {
        panic!("{:?}", ours[0]);
    };
    let how = against_expected(&torus, &Outcome::Built(tube.clone()));
    assert!(how.is_empty(), "{how:?}: {tube:?}");
}

#[test]
fn the_oblique_sweeps_area_is_the_hand_value_where_freecads_measure_is_off() {
    // S9's wall: the disc r 2 carried along (1, 0, 1)/sqrt 2, whose right section is the
    // ellipse of semi-axes 2 and sqrt 2, its perimeter integrated by the trapezoid rule
    // (exact to rounding for a smooth periodic integrand), times its length 10 sqrt 2, and
    // its ends 8 pi: 177.940653. Silico's own measure of its solid is that value; FreeCAD's
    // way of measuring (OCCT's fixed-order integration, the oracle's measure on both sides)
    // takes the swept wall as 177.940691, 2.1e-7 over, recorded here as its own.
    let n = 4096;
    let perimeter: f64 = (0..n)
        .map(|k| {
            let t = 2.0 * PI * f64::from(k) / f64::from(n);
            (4.0 * libm::sin(t) * libm::sin(t) + 2.0 * libm::cos(t) * libm::cos(t)).sqrt()
        })
        .sum::<f64>()
        * 2.0
        * PI
        / f64::from(n);
    let hand = perimeter * 10.0 * 2.0_f64.sqrt() + 8.0 * PI;
    assert!((hand - 177.940_653).abs() < 5e-7, "{hand}");
    let cases = cases();
    let model = features::rebuilt(&cases).unwrap();
    let oblique = case(&cases.cases, "sweep_oblique");
    let summary = match model.outcome(&oblique.feature) {
        Some(FeatureOutcome::Built { built, .. }) => built.summary().unwrap().clone(),
        other => panic!("{other:?}"),
    };
    assert!(
        (summary.area - hand).abs() < 1e-9 * hand,
        "{} against {hand}",
        summary.area
    );
    let described = features::described(&cases).unwrap();
    let theirs =
        features::freecad(std::slice::from_ref(&case(&described, "sweep_oblique"))).unwrap();
    let Outcome::Built(measured) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!((measured.area - 177.940_691).abs() < 5e-7, "{measured:?}");
    assert!((measured.area - hand).abs() > 1e-7 * hand, "{measured:?}");
}
