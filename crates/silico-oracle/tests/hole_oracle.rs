//! The hole oracle (M6.12, docs/ports/hole.md, section 7.10): the cases of
//! tests/oracle/holes.silico (protected), each hole built by FreeCAD 1.1.3's PartDesign `Hole`
//! (`Refine = False`, `BaseProfileType` 7, threads off, the head cut's values custom) and each
//! pattern or mirror of a hole by its `LinearPattern`, `PolarPattern`, or `Mirrored`, checked
//! against its expected values, worked by hand in its note: TestHole.py's four holes and its
//! unrefined overlap, hole.md section 1's observed cases, a drill point to the tip, and a
//! bolt circle, a two-point hole stepped along x, and a two-point hole mirrored. That the
//! harness sees a FreeCAD hole built otherwise than the document says, refuses a sketch whose
//! holes FreeCAD's set and Silico's rule place apart, and Silico's rebuild, compared with
//! FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::path::Path;

use silico_oracle::Outcome;
use silico_oracle::features::{
    self, Cases, FeatureCase, Hole, PartDesignFeature, SketchGeometry, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn cases() -> Cases {
    features::load_holes(Path::new(CASES)).unwrap().unwrap()
}

fn report(found: &[String]) -> String {
    format!("{} cases:\n{}", found.len(), found.join("\n"))
}

/// The hole cases, by name, in the file's order.
const HOLES: [&str; 17] = [
    "testhole_plain",
    "testhole_angled_to_tip",
    "testhole_counterbore",
    "testhole_countersink",
    "testhole_no_refine",
    "hole_to_shoulder",
    "hole_flat",
    "hole_to_tip_90",
    "hole_counterbore_through",
    "hole_countersink_through",
    "hole_four_points",
    "hole_shared_centre",
    "hole_sketch_above",
    "hole_construction_line",
    "bolt_hole",
    "linear_seed",
    "mirror_seed",
];

/// The patterns and mirror of holes, by name, in the file's order.
const PATTERNS: [&str; 3] = ["bolt_circle", "linear_holes", "mirror_holes"];

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .clone()
}

fn hole(f: &mut PartDesignFeature) -> &mut Hole {
    match f {
        PartDesignFeature::Hole(h) => h,
        other => panic!("{other:?}"),
    }
}

/// The last feature of `case`'s model, a hole, changed by `spoil`.
fn spoiled(mut case: FeatureCase, spoil: impl FnOnce(&mut Hole)) -> FeatureCase {
    spoil(hole(case.model.last_mut().unwrap()));
    case
}

/// Whether `got` is `want` to the nine decimals a note writes.
fn written(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-9 * want.abs().max(1.0)
}

#[test]
fn the_hole_file_holds_every_case_of_the_step() {
    // Every hole and every pattern of one is a case, and the three pads under two of them:
    // nothing else is a hole or a pattern.
    let cases = cases();
    let holes: Vec<&str> = cases
        .cases
        .iter()
        .filter(|c| matches!(c.model.last(), Some(PartDesignFeature::Hole(_))))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(holes, HOLES);
    let patterns: Vec<&str> = cases
        .cases
        .iter()
        .filter(|c| {
            matches!(
                c.model.last(),
                Some(
                    PartDesignFeature::LinearPattern(_)
                        | PartDesignFeature::PolarPattern(_)
                        | PartDesignFeature::Mirrored(_)
                )
            )
        })
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(patterns, PATTERNS);
    assert_eq!(cases.cases.len(), 17 + 3 + 3);
    // Each case's values are the ones its note works by hand, read as the harness reads
    // them: TestHole's volumes, and hole.md section 1's removed volumes from FreeCAD's.
    let volume = |name: &str| case(&cases.cases, name).expected.volume;
    let t59 = libm::tan(59f64.to_radians());
    for (name, want) in [
        ("testhole_plain", 1000.0 - 90.0 * PI),
        (
            "testhole_angled_to_tip",
            1000.0 - 9.0 * PI * (10.0 - 2.0 / t59),
        ),
        ("testhole_counterbore", 1000.0 - 125.0 * PI),
        ("testhole_countersink", 1000.0 - 90.0 * PI - 24.740_042_1),
        ("testhole_no_refine", 1100.0 - 90.0 * PI),
        ("hole_to_shoulder", 8000.0 - 299.732_272_582),
        ("hole_flat", 8000.0 - 282.743_338_823),
        ("hole_to_tip_90", 8000.0 - 72.0 * PI),
        ("hole_counterbore_through", 4000.0 - 731.375_336_126),
        ("hole_countersink_through", 4000.0 - 503.123_969_077),
        ("hole_four_points", 16_000.0 - 1_130.973_355_292),
        ("hole_shared_centre", 8000.0 - 90.0 * PI),
        ("hole_sketch_above", 8000.0 - 141.371_669_412),
        ("hole_construction_line", 4000.0 - 31.415_926_536),
        ("bolt_hole", 8990.0 * PI),
        ("bolt_circle", 8960.0 * PI),
        ("linear_seed", 32_000.0 - 80.0 * PI),
        ("linear_holes", 32_000.0 - 240.0 * PI),
        ("mirror_seed", 32_000.0 - 80.0 * PI),
        ("mirror_holes", 32_000.0 - 160.0 * PI),
    ] {
        // TestHole's countersink extra and FreeCAD's printed volumes carry 7 to 9 decimals.
        assert!(
            (volume(name) - want).abs() < 2e-7,
            "{name}: {} against {want}",
            volume(name)
        );
    }
    let plain = case(&cases.cases, "testhole_plain").expected;
    assert_eq!(
        (plain.faces, plain.edges, plain.vertices),
        (Some(7), Some(15), Some(10))
    );
    assert!(written(plain.volume, 1000.0 - 90.0 * PI));
    assert_eq!(
        case(&cases.cases, "testhole_no_refine").expected.faces,
        Some(15)
    );
    assert_eq!(
        case(&cases.cases, "testhole_angled_to_tip").expected.faces,
        Some(8)
    );
}

#[test]
fn freecad_builds_every_hole_case_to_its_expected_values() {
    // Each case built by FreeCAD 1.1.3's PartDesign, unrefined: its volume, and its counts,
    // box, and center where the case gives them, are the ones worked by hand in its note.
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
fn every_hole_case_matches_freecad() {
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
fn the_harness_catches_a_freecad_hole_built_otherwise_than_the_document_says() {
    // Each of the translation's choices done wrong on a case FreeCAD builds to its expected
    // values: the expected values say so.
    let described = features::described(&cases()).unwrap();
    let wrong = [
        // Not reversed: drilled down from the cube's bottom, into nothing.
        spoiled(case(&described, "testhole_plain"), |h| h.reversed = false),
        // Reversed: drilled up from the cube's top, into nothing.
        spoiled(case(&described, "hole_flat"), |h| h.reversed = true),
        // To the tip for the shoulder, and the other way.
        spoiled(case(&described, "hole_to_shoulder"), |h| {
            h.drill_for_depth = true;
        }),
        spoiled(case(&described, "hole_to_tip_90"), |h| {
            h.drill_for_depth = false;
        }),
        // Flat for a drill point, and a drill point for flat.
        spoiled(case(&described, "hole_to_shoulder"), |h| {
            h.drill_point = "Flat";
        }),
        spoiled(case(&described, "hole_flat"), |h| {
            h.drill_point = "Angled";
            h.drill_point_angle = Some(118.0);
        }),
        // Another point angle.
        spoiled(case(&described, "hole_to_tip_90"), |h| {
            h.drill_point_angle = Some(118.0);
        }),
        // Another diameter.
        spoiled(case(&described, "hole_four_points"), |h| h.diameter = 5.0),
        // Through all for a blind depth.
        spoiled(case(&described, "hole_flat"), |h| {
            h.depth_type = "ThroughAll";
            h.depth = None;
        }),
        // Another depth.
        spoiled(case(&described, "hole_sketch_above"), |h| {
            h.depth = Some(12.0);
        }),
        // No head cut, a countersink for a counterbore, and a counterbore for a countersink.
        spoiled(case(&described, "testhole_counterbore"), |h| {
            h.hole_cut_type = "None";
            h.hole_cut_diameter = None;
            h.hole_cut_depth = None;
        }),
        spoiled(case(&described, "hole_counterbore_through"), |h| {
            h.hole_cut_type = "Countersink";
            h.hole_cut_depth = None;
            h.hole_cut_countersink_angle = Some(90.0);
        }),
        spoiled(case(&described, "hole_countersink_through"), |h| {
            h.hole_cut_type = "Counterbore";
            h.hole_cut_depth = Some(3.4);
            h.hole_cut_countersink_angle = None;
        }),
        // The head cut's diameter, depth, and angle each another.
        spoiled(case(&described, "testhole_counterbore"), |h| {
            h.hole_cut_diameter = Some(9.0);
        }),
        spoiled(case(&described, "hole_counterbore_through"), |h| {
            h.hole_cut_depth = Some(5.0);
        }),
        spoiled(case(&described, "testhole_countersink"), |h| {
            h.hole_cut_countersink_angle = Some(82.0);
        }),
    ];
    let theirs = features::freecad(&wrong).unwrap();
    for (case, outcome) in wrong.iter().zip(&theirs) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{} built wrong passes: {outcome:?}",
            case.name
        );
    }
    // By hand: the cube's plain hole drilled down from its bottom face cuts nothing, so
    // FreeCAD keeps the cube whole, or refuses a cut of nothing.
    match &theirs[0] {
        Outcome::Built(cube) => assert!((cube.volume - 1000.0).abs() < 1e-6, "{cube:?}"),
        Outcome::Failed(_) => {}
        other @ Outcome::Lost(_) => panic!("{other:?}"),
    }
    // The 20 cube's point to the tip, not the shoulder: 9 pi (10 - 2 / tan 59) removed.
    let Outcome::Built(tip) = &theirs[2] else {
        panic!("{:?}", theirs[2]);
    };
    let t59 = libm::tan(59f64.to_radians());
    let want = 8000.0 - 9.0 * PI * (10.0 - 2.0 / t59);
    assert!(
        (tip.volume - want).abs() < 1e-6,
        "{} against {want}",
        tip.volume
    );
}

#[test]
fn a_hole_is_freecads_hole_as_the_port_note_maps_it() {
    // Written out by hand from docs/ports/hole.md sections 1 and 7.1: the diameter; the head
    // cut's type with its diameter and depth (a counterbore) or angle (a countersink); a
    // blind depth as Dimension, through all as ThroughAll and flat; a drill point as Angled,
    // to the tip as DrillForDepth; and reversed as Reversed.
    let cases = cases();
    let last = |name: &str| match case(&cases.cases, name).model.last() {
        Some(PartDesignFeature::Hole(h)) => h.clone(),
        other => panic!("{other:?}"),
    };
    let none = Hole {
        id: String::new(),
        sketch: String::new(),
        diameter: 6.0,
        hole_cut_type: "None",
        hole_cut_diameter: None,
        hole_cut_depth: None,
        hole_cut_countersink_angle: None,
        depth_type: "Dimension",
        depth: Some(10.0),
        drill_point: "Flat",
        drill_point_angle: None,
        drill_for_depth: false,
        reversed: false,
    };
    let tip = last("testhole_angled_to_tip");
    assert_eq!(
        tip,
        Hole {
            id: tip.id.clone(),
            sketch: tip.sketch.clone(),
            drill_point: "Angled",
            drill_point_angle: Some(118.0),
            drill_for_depth: true,
            reversed: true,
            ..none.clone()
        }
    );
    let shoulder = last("hole_to_shoulder");
    assert_eq!(
        shoulder,
        Hole {
            id: shoulder.id.clone(),
            sketch: shoulder.sketch.clone(),
            drill_point: "Angled",
            drill_point_angle: Some(118.0),
            ..none.clone()
        }
    );
    let counterbore = last("hole_counterbore_through");
    assert_eq!(
        counterbore,
        Hole {
            id: counterbore.id.clone(),
            sketch: counterbore.sketch.clone(),
            diameter: 6.6,
            hole_cut_type: "Counterbore",
            hole_cut_diameter: Some(11.0),
            hole_cut_depth: Some(6.4),
            depth_type: "ThroughAll",
            depth: None,
            ..none.clone()
        }
    );
    let countersink = last("testhole_countersink");
    assert_eq!(
        countersink,
        Hole {
            id: countersink.id.clone(),
            sketch: countersink.sketch.clone(),
            hole_cut_type: "Countersink",
            hole_cut_diameter: Some(9.0),
            hole_cut_countersink_angle: Some(90.0),
            reversed: true,
            ..none.clone()
        }
    );
    // Its sketch, and the sketch's lone points as FreeCAD's points, each where it's stored;
    // a construction line's ends are its own, never points of their own.
    let geometry = |name: &str, sketch: &str| {
        case(&cases.cases, name)
            .model
            .into_iter()
            .find_map(|f| match f {
                PartDesignFeature::Sketch { id, geometry, .. } if id == sketch => Some(geometry),
                _ => None,
            })
            .unwrap()
    };
    let four = last("hole_four_points");
    let points: Vec<[f64; 2]> = geometry("hole_four_points", &four.sketch)
        .into_iter()
        .map(|g| match g {
            SketchGeometry::Point {
                at,
                construction: false,
                ..
            } => at,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        points,
        [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]]
    );
    let line = last("hole_construction_line");
    let drawn = geometry("hole_construction_line", &line.sketch);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(
        matches!(
            &drawn[0],
            SketchGeometry::Line {
                construction: true,
                ..
            }
        ),
        "{drawn:?}"
    );
    assert!(
        matches!(
            &drawn[1],
            SketchGeometry::Point {
                at: [10.0, 10.0],
                construction: false,
                ..
            }
        ),
        "{drawn:?}"
    );
}

/// The hole file's text with `from` put for `to` once, loaded from a directory of its own.
fn loaded_with(from: &str, to: &str) -> Result<Option<Cases>, String> {
    let text = std::fs::read_to_string(Path::new(CASES).join(features::HOLES)).unwrap();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    let temp = tempfile::Builder::new()
        .prefix("silico-hole-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(
        temp.path().join(features::HOLES),
        text.replacen(from, to, 1),
    )
    .unwrap();
    features::load_holes(temp.path())
}

#[test]
fn a_sketch_whose_holes_freecad_and_silico_place_apart_is_refused_naming_both() {
    // The construction line's ends not construction: Silico drills them too (every point
    // that isn't construction), FreeCAD only the lone point (a line's ends never).
    let ends = loaded_with(
        r#"{"id": "pa000001", "x": 2, "y": 2, "construction": true}"#,
        r#"{"id": "pa000001", "x": 2, "y": 2, "construction": false}"#,
    )
    .unwrap_err();
    assert!(
        ends.contains("has holes at pa000001, pa000003 by Silico's rule")
            && ends.contains("and at pa000003 by FreeCAD 1.1.3's"),
        "{ends}"
    );
    // The line itself not construction: its ends are still construction, so Silico drills
    // the lone point alone, and FreeCAD the same; taken.
    assert!(
        loaded_with(
            r#"{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": true}"#,
            r#"{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}"#,
        )
        .is_ok()
    );
    // TestHole's circle made construction about a centre that isn't: Silico still drills
    // the centre, FreeCAD nothing (a construction circle isn't in its sketch's shape).
    let circle = loaded_with(
        r#"{"id": "ca000001", "center": "pa000001", "radius": 1, "construction": false}"#,
        r#"{"id": "ca000001", "center": "pa000001", "radius": 1, "construction": true}"#,
    )
    .unwrap_err();
    assert!(
        circle.contains("has holes at pa000001 by Silico's rule")
            && circle.contains("and at none by FreeCAD 1.1.3's"),
        "{circle}"
    );
}
