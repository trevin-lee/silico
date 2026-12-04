//! The hole oracle (M6.12, docs/ports/hole.md, section 7.10): the cases of
//! tests/oracle/holes.silico (protected), each hole built by FreeCAD 1.1.3's PartDesign `Hole`
//! (`Refine = False`, `BaseProfileType` 7, threads off, the head cut's values custom) and each
//! pattern or mirror of a hole by its `LinearPattern`, `PolarPattern`, or `Mirrored`, checked
//! against its expected values, worked by hand in its note: TestHole.py's four holes and its
//! unrefined overlap, hole.md section 1's observed cases, drill points to the tip, head cuts
//! over drill points, a reversed through-all hole, a hole sketched on xz, a hole at an arc's
//! centre, and a bolt circle, a two-point hole stepped along x, and a two-point hole
//! mirrored. That the harness sees a FreeCAD hole built otherwise than the document says (a
//! hole half a millimetre off among them, which a curved boolean's tolerance would pass),
//! refuses a sketch whose holes FreeCAD's set and Silico's rule place apart, and Silico's
//! rebuild, compared with FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::path::Path;

use serde_json::Value;
use silico_oracle::Outcome;
use silico_oracle::compare::Tolerance;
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
const HOLES: [&str; 23] = [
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
    "counterbore_to_shoulder",
    "counterbore_to_tip",
    "countersink_drill_point",
    "hole_reversed_through_all",
    "hole_on_xz",
    "hole_arc_centre",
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

/// `case` with its hole's lone points moved `dx` along its sketch's x, in FreeCAD's model.
fn shifted(mut case: FeatureCase, dx: f64) -> FeatureCase {
    let sketch = hole(case.model.last_mut().unwrap()).sketch.clone();
    let mut moved = 0;
    for f in &mut case.model {
        if let PartDesignFeature::Sketch { id, geometry, .. } = f
            && *id == sketch
        {
            for g in geometry {
                if let SketchGeometry::Point { at, .. } = g {
                    at[0] += dx;
                    moved += 1;
                }
            }
        }
    }
    assert_eq!(moved, 1, "{}", case.name);
    case
}

/// Whether `got`, a value a note writes rounded to nine decimals, is `want`: within 1e-9 of
/// it, absolutely (half a unit of the ninth decimal, and room for the formula's rounding).
fn written(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-9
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
    assert_eq!(cases.cases.len(), HOLES.len() + PATTERNS.len() + 3);
    // Each case's volume is the one its note works by hand, read as the harness reads it,
    // here by the formula: base less cylinders (pi r^2 l), cones (pi r^2 h / 3, a drill
    // point's h = r / tan(a / 2)), and frusta (pi l / 3 (R^2 + R r + r^2)).
    let volume = |name: &str| case(&cases.cases, name).expected.volume;
    let t59 = libm::tan(59f64.to_radians());
    let frustum =
        |big: f64, small: f64, l: f64| l / 3.0 * (big * big + big * small + small * small);
    for (name, want) in [
        ("testhole_plain", 1000.0 - 90.0 * PI),
        (
            "testhole_angled_to_tip",
            1000.0 - 9.0 * PI * (10.0 - 2.0 / t59),
        ),
        ("testhole_counterbore", 1000.0 - 125.0 * PI),
        (
            "testhole_countersink",
            1000.0 - PI * (frustum(4.5, 3.0, 1.5) + 9.0 * 8.5),
        ),
        ("testhole_no_refine", 1100.0 - 90.0 * PI),
        ("hole_to_shoulder", 8000.0 - 9.0 * PI * (10.0 + 1.0 / t59)),
        ("hole_flat", 8000.0 - 90.0 * PI),
        ("hole_to_tip_90", 8000.0 - 72.0 * PI),
        (
            "hole_counterbore_through",
            4000.0 - PI * (3.3 * 3.3 * 3.6 + 5.5 * 5.5 * 6.4),
        ),
        (
            "hole_countersink_through",
            4000.0 - PI * (frustum(6.7, 3.3, 3.4) + 3.3 * 3.3 * 6.6),
        ),
        ("hole_four_points", 16_000.0 - 360.0 * PI),
        ("hole_shared_centre", 8000.0 - 90.0 * PI),
        ("hole_sketch_above", 8000.0 - 45.0 * PI),
        ("hole_construction_line", 4000.0 - 10.0 * PI),
        ("bolt_hole", 8990.0 * PI),
        ("bolt_circle", 8960.0 * PI),
        ("linear_seed", 32_000.0 - 80.0 * PI),
        ("linear_holes", 32_000.0 - 240.0 * PI),
        ("mirror_seed", 32_000.0 - 80.0 * PI),
        ("mirror_holes", 32_000.0 - 160.0 * PI),
        (
            "counterbore_to_shoulder",
            8000.0 - PI * (5.5 * 5.5 * 3.0 + 9.0 * 7.0 + 9.0 / t59),
        ),
        (
            "counterbore_to_tip",
            8000.0 - PI * (5.5 * 5.5 * 3.0 + 9.0 * (7.0 - 3.0 / t59) + 9.0 / t59),
        ),
        (
            "countersink_drill_point",
            8000.0 - PI * (frustum(6.0, 3.0, 3.0) + 9.0 * 9.0 + 9.0 / t59),
        ),
        ("hole_reversed_through_all", 4000.0 - 90.0 * PI),
        ("hole_on_xz", 8000.0 - 90.0 * PI),
        ("hole_arc_centre", 8000.0 - 90.0 * PI),
    ] {
        assert!(
            written(volume(name), want),
            "{name}: {} against {want}",
            volume(name)
        );
    }
    // TestHole's own numbers: the countersink's extra over the plain hole, 24.7400421.
    assert!((volume("testhole_countersink") - (1000.0 - 90.0 * PI - 24.740_042_1)).abs() < 1e-7);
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
fn a_hole_case_is_held_to_a_curved_shapes_tolerance_not_a_curved_booleans() {
    // A hole's walls meet its base's planar faces in exact circles, so its cut, and a
    // pattern's or mirror's of holes, makes no curved boolean: every hole case is held to
    // CURVED's 1e-8 (#647: CURVED_BOOLEAN's 1e-5 of the box let a hole half
    // a millimetre off pass). The pads under them keep their own: planar boxes, and the disc
    // curved.
    let cases = cases();
    for name in HOLES.iter().chain(&PATTERNS) {
        assert_eq!(
            case(&cases.cases, name).tolerance,
            Tolerance::CURVED,
            "{name}"
        );
    }
    for (name, want) in [
        ("testhole_no_refine_first", Tolerance::PLANAR),
        ("testhole_no_refine_second", Tolerance::PLANAR),
        ("bolt_disc", Tolerance::CURVED),
    ] {
        assert_eq!(case(&cases.cases, name).tolerance, want, "{name}");
    }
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
        // A hole sketched on xz reversed: drilled along -y, into nothing.
        spoiled(case(&described, "hole_on_xz"), |h| h.reversed = true),
        // A counterbore over a drill point, to the shoulder for the tip.
        spoiled(case(&described, "counterbore_to_tip"), |h| {
            h.drill_for_depth = false;
        }),
        // A hole half a millimetre off: the bolt hole's point at (20.5, 0) for (20, 0).
        shifted(case(&described, "bolt_hole"), 0.5),
    ];
    let theirs = features::freecad(&wrong).unwrap();
    for (case, outcome) in wrong.iter().zip(&theirs) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{} built wrong passes: {outcome:?}",
            case.name
        );
    }
    // The shifted hole removes the same volume; only its centre of mass tells, by
    // 10 pi x 0.5 / 8990 pi = 5.6e-4 along x, 9.3e-6 of the 60 mm box: past CURVED's 1e-8,
    // within CURVED_BOOLEAN's 1e-5, which would have passed it.
    let (moved, outcome) = (wrong.last().unwrap(), theirs.last().unwrap());
    let Outcome::Built(built) = outcome else {
        panic!("{outcome:?}");
    };
    assert!((built.volume - 8990.0 * PI).abs() < 1e-6, "{built:?}");
    let how = against_expected(moved, outcome);
    assert!(how.len() == 1 && how[0].starts_with("center"), "{how:?}");
    let loose = FeatureCase {
        tolerance: Tolerance::CURVED_BOOLEAN,
        ..moved.clone()
    };
    assert!(against_expected(&loose, outcome).is_empty());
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
    let bore_tip = last("counterbore_to_tip");
    assert_eq!(
        bore_tip,
        Hole {
            id: bore_tip.id.clone(),
            sketch: bore_tip.sketch.clone(),
            hole_cut_type: "Counterbore",
            hole_cut_diameter: Some(11.0),
            hole_cut_depth: Some(3.0),
            drill_point: "Angled",
            drill_point_angle: Some(118.0),
            drill_for_depth: true,
            ..none.clone()
        }
    );
    let sink_point = last("countersink_drill_point");
    assert_eq!(
        sink_point,
        Hole {
            id: sink_point.id.clone(),
            sketch: sink_point.sketch.clone(),
            hole_cut_type: "Countersink",
            hole_cut_diameter: Some(12.0),
            hole_cut_countersink_angle: Some(90.0),
            depth: Some(12.0),
            drill_point: "Angled",
            drill_point_angle: Some(118.0),
            ..none.clone()
        }
    );
    let up = last("hole_reversed_through_all");
    assert_eq!(
        up,
        Hole {
            id: up.id.clone(),
            sketch: up.sketch.clone(),
            depth_type: "ThroughAll",
            depth: None,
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
    // An arc's centre is its own, and a lone construction point reaches FreeCAD as
    // construction, which its sketch's shape leaves out.
    let arc = last("hole_arc_centre");
    let drawn = geometry("hole_arc_centre", &arc.sketch);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(
        matches!(
            &drawn[0],
            SketchGeometry::Arc {
                center: [10.0, 10.0],
                construction: false,
                ..
            }
        ),
        "{drawn:?}"
    );
    assert!(
        matches!(
            &drawn[1],
            SketchGeometry::Point {
                at: [3.0, 3.0],
                construction: true,
                ..
            }
        ),
        "{drawn:?}"
    );
    // The xz case's sketch on FreeCAD's XZ plane.
    let xz = last("hole_on_xz");
    assert!(
        case(&cases.cases, "hole_on_xz")
            .model
            .iter()
            .any(|f| matches!(
                f,
                PartDesignFeature::Sketch { id, plane: "XZ_Plane", .. } if *id == xz.sketch
            ))
    );
}

/// The hole file's text, as tests/oracle holds it.
fn hole_file() -> String {
    std::fs::read_to_string(Path::new(CASES).join(features::HOLES)).unwrap()
}

/// `text` loaded as the hole file of a directory of its own.
fn loaded_text(text: &str) -> Result<Option<Cases>, String> {
    let temp = tempfile::Builder::new()
        .prefix("silico-hole-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(temp.path().join(features::HOLES), text).unwrap();
    features::load_holes(temp.path())
}

/// The hole file with the sketch named `sketch` changed by `edit`, loaded from a directory
/// of its own.
fn loaded_editing(sketch: &str, edit: impl FnOnce(&mut Value)) -> Result<Option<Cases>, String> {
    let mut document: Value = serde_json::from_str(&hole_file()).unwrap();
    let found = document["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == sketch)
        .unwrap();
    edit(found);
    loaded_text(&serde_json::to_string_pretty(&document).unwrap())
}

/// The hole file's text with `from` put for `to` once, loaded from a directory of its own.
fn loaded_with(from: &str, to: &str) -> Result<Option<Cases>, String> {
    let text = hole_file();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    loaded_text(&text.replacen(from, to, 1))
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
    // The file unchanged through the edit's own reading and writing: taken.
    assert!(loaded_editing("four_points", |_| {}).is_ok());
    // A circle about a construction point: FreeCAD drills its centre, Silico nothing there.
    let construction_centre = loaded_editing("four_points", |s| {
        s["points"][0]["construction"] = Value::Bool(true);
        s["circles"] = serde_json::json!([
            {"id": "ca000001", "center": "pa000001", "radius": 1, "construction": false}
        ]);
    })
    .unwrap_err();
    assert!(
        construction_centre.contains("has holes at pa000002, pa000003, pa000004 by Silico's rule")
            && construction_centre
                .contains("and at pa000001, pa000002, pa000003, pa000004 by FreeCAD 1.1.3's"),
        "{construction_centre}"
    );
    // An arc whose ends aren't construction: Silico drills them too, FreeCAD only its centre.
    let arc_ends = loaded_editing("arc_centre", |s| {
        s["points"][1]["construction"] = Value::Bool(false);
        s["points"][2]["construction"] = Value::Bool(false);
    })
    .unwrap_err();
    assert!(
        arc_ends.contains("has holes at pa000001, pa000002, pa000003 by Silico's rule")
            && arc_ends.contains("and at pa000001 by FreeCAD 1.1.3's"),
        "{arc_ends}"
    );
    // The arc made construction: FreeCAD drills nothing, Silico its centre.
    let arc = loaded_editing("arc_centre", |s| {
        s["arcs"][0]["construction"] = Value::Bool(true);
    })
    .unwrap_err();
    assert!(
        arc.contains("has holes at pa000001 by Silico's rule")
            && arc.contains("and at none by FreeCAD 1.1.3's"),
        "{arc}"
    );
}

#[test]
fn a_property_freecad_rewrites_is_read_back_and_refused() {
    // A depth past the through-all length: FreeCAD's Hole clamps Depth to it as it's set
    // (FeatureHole.cpp's onChanged), so the hole it would build isn't the one asked for, and
    // oracle.py's read-back refuses it, naming the property, rather than measuring it.
    let described = features::described(&cases()).unwrap();
    let wrong = [spoiled(case(&described, "hole_flat"), |h| {
        h.depth = Some(1000.0);
    })];
    let theirs = features::freecad(&wrong).unwrap();
    match &theirs[0] {
        Outcome::Failed(why) => assert!(
            why.contains("the hole's Depth is") && why.contains("not the 1000.0 it was given"),
            "{why}"
        ),
        other => panic!("{other:?}"),
    }
}
