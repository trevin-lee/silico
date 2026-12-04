//! The shell oracle (M6.10, docs/ports/shell.md, §5; docs/roadmap/m6-features.md, M6.10):
//! the cases of tests/oracle/shells.silico (protected), each shell built by FreeCAD 1.1.3's
//! PartDesign `Thickness` (Skin, `Intersection` off, `Refine = False`) and checked against
//! its expected values, worked by hand in its note: TestThickness's, FreeCAD's three Part
//! tests, their boxes sketched and padded (primitives left the app), and shell.md's 20 mm
//! cube. That the harness sees a FreeCAD Thickness built otherwise than the document says,
//! and Silico's rebuild, compared with FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use silico_oracle::features::{
    self, Cases, Expected, FeatureCase, PartDesignFeature, Reference, Thickness, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn cases() -> Cases {
    features::load_shells(Path::new(CASES)).unwrap().unwrap()
}

fn report(found: &[String]) -> String {
    format!("{} cases:\n{}", found.len(), found.join("\n"))
}

/// The shell cases, by name, in the file's order.
const SHELLS: [&str; 5] = [
    "thickness_reversed",
    "thickness_part_box",
    "thickness_unit_cube",
    "thickness_box1",
    "thickness_cube_20",
];

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases.iter().find(|c| c.name == name).unwrap().clone()
}

fn thickness(f: &mut PartDesignFeature) -> &mut Thickness {
    match f {
        PartDesignFeature::Thickness(t) => t,
        other => panic!("{other:?}"),
    }
}

/// The last feature of `case`'s model, changed by `spoil`.
fn spoiled(mut case: FeatureCase, spoil: impl FnOnce(&mut Thickness)) -> FeatureCase {
    spoil(thickness(case.model.last_mut().unwrap()));
    case
}

#[test]
fn the_shell_file_holds_every_case_of_the_step() {
    // Every shell case, and nothing else is a shell: the five shells and the five pads
    // they're built on, each a case of its own.
    let cases = cases();
    let shells: Vec<&str> = cases
        .cases
        .iter()
        .filter(|c| matches!(c.model.last(), Some(PartDesignFeature::Thickness(_))))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(shells, SHELLS);
    assert_eq!(cases.cases.len(), 10);
    // Each case's values are the ones its note works by hand, read as the harness reads
    // them: TestThickness's 424 and 11 faces, and PartFeaturesTest's volume, area, and box.
    let reversed = case(&cases.cases, "thickness_reversed");
    assert_eq!(reversed.expected.volume, 424.0);
    assert_eq!(reversed.expected.area, Some(888.0));
    assert_eq!(reversed.expected.faces, Some(11));
    let part = case(&cases.cases, "thickness_part_box");
    assert_eq!(part.expected.volume, 4.9375);
    assert_eq!(part.expected.area, Some(42.5));
    assert_eq!(
        part.expected.bounds,
        Some([[0.0, -0.25, -0.25], [1.25, 2.25, 3.25]])
    );
    let unit = case(&cases.cases, "thickness_unit_cube");
    let pi = std::f64::consts::PI;
    assert!((unit.expected.area.unwrap() - (8.8 + 0.22 * pi)).abs() < 1e-9);
    assert!((unit.expected.volume - (0.4 + 0.01 * pi)).abs() < 1e-9);
    let box1 = case(&cases.cases, "thickness_box1");
    assert!((box1.expected.area.unwrap() - (17.6 + 0.22 * pi)).abs() < 1e-9);
    assert!((box1.expected.volume - (0.8 + 0.01 * pi)).abs() < 1e-9);
    assert_eq!(
        case(&cases.cases, "thickness_cube_20").expected.volume,
        3392.0
    );
}

#[test]
fn freecad_builds_every_shell_case_to_its_expected_values() {
    // Each case built by FreeCAD 1.1.3's PartDesign, unrefined, its faces found by their
    // geometry as Silico's rebuild describes them: its volume, and its area, counts, box,
    // and center where the case gives them, are the ones worked by hand in its note.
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
fn every_shell_case_matches_freecad() {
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
fn the_harness_catches_a_freecad_thickness_built_otherwise_than_the_document_says() {
    // Each of the translation's choices done wrong on a case FreeCAD builds to its expected
    // values: the expected values say so. The side reversed (outward for inward, and the
    // other way); the join swapped (the arc's tubes for the intersection's corners, and
    // back); the value another; and one face of two removed (the unit cube open at x = 1
    // alone, closed by a wall at x = 0).
    let described = features::described(&cases()).unwrap();
    let one_face = {
        let unit = case(&described, "thickness_unit_cube");
        thickness(&mut unit.model.last().unwrap().clone()).faces[1].clone()
    };
    let wrong = [
        spoiled(case(&described, "thickness_reversed"), |t| {
            t.reversed = false;
        }),
        spoiled(case(&described, "thickness_part_box"), |t| {
            t.reversed = true;
        }),
        spoiled(case(&described, "thickness_part_box"), |t| t.join = "Arc"),
        spoiled(case(&described, "thickness_unit_cube"), |t| {
            t.join = "Intersection";
        }),
        spoiled(case(&described, "thickness_cube_20"), |t| t.value = 3.0),
        spoiled(case(&described, "thickness_unit_cube"), |t| {
            t.faces = vec![one_face];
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
    // By hand: the 10 cube shelled 1 outward, its x = 0 face open, reaches 1 past every
    // face but the opening: its box is (0, -1, -1) to (11, 11, 11).
    let silico_oracle::Outcome::Built(outward) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let [low, high] = outward.bounds.unwrap();
    for (got, want) in low
        .iter()
        .chain(&high)
        .zip([0.0, -1.0, -1.0, 11.0, 11.0, 11.0])
    {
        assert!((got - want).abs() < 1e-7, "{outward:?}");
    }
    // The 1 x 2 x 3 box with the arc join for the intersection: its outer edges and
    // corners rounded, so less than the sharp corners' 4.9375 (each convex edge alone takes
    // (1 - pi/4) 0.25^2 a unit length, 0.013 for the shortest, 1 long).
    let silico_oracle::Outcome::Built(arc) = &theirs[2] else {
        panic!("{:?}", theirs[2]);
    };
    assert!(arc.volume < 4.9375 - 1e-3, "{arc:?}");
}

#[test]
fn a_shell_is_freecads_thickness_as_the_port_note_maps_it() {
    // Written out by hand from docs/ports/shell.md §1 and §7: the faces removed as elements
    // of the base's solid, by name; the thickness as Value; inside as Reversed, FreeCAD's
    // default (`2f5e6ef85c`); the join by FreeCAD's word.
    let cases = cases();
    let element = |name: &str| Reference::Element {
        of: "p0000003".to_owned(),
        name: name.to_owned(),
        element: None,
        sense: None,
        corrected: true,
    };
    assert_eq!(
        case(&cases.cases, "thickness_unit_cube").model.last(),
        Some(&PartDesignFeature::Thickness(Thickness {
            id: "h0000003".to_owned(),
            faces: vec![
                element("p0000003.pad.Face(G s0000003.sketch.Edge.na000004)"),
                element("p0000003.pad.Face(G s0000003.sketch.Edge.na000002)"),
            ],
            value: 0.1,
            reversed: false,
            join: "Arc",
        }))
    );
    let PartDesignFeature::Thickness(reversed) = case(&cases.cases, "thickness_reversed")
        .model
        .last()
        .cloned()
        .unwrap()
    else {
        panic!();
    };
    assert_eq!(
        (reversed.value, reversed.reversed, reversed.join),
        (1.0, true, "Arc")
    );
    let PartDesignFeature::Thickness(part) = case(&cases.cases, "thickness_part_box")
        .model
        .last()
        .cloned()
        .unwrap()
    else {
        panic!();
    };
    assert_eq!(
        (part.value, part.reversed, part.join),
        (0.25, false, "Intersection")
    );
}

#[test]
fn a_case_expects_an_area_only_as_a_finite_number_said_once() {
    let expected = Expected::parse("Expected: volume 4.9375; area 42.5.").unwrap();
    assert_eq!(expected.area, Some(42.5));
    assert_eq!(Expected::parse("Expected: volume 1.").unwrap().area, None);
    for bad in [
        "Expected: volume 1; area x.",
        "Expected: volume 1; area 1 2.",
        "Expected: volume 1; area 1; area 1.",
        "Expected: volume 1; area inf.",
    ] {
        assert!(Expected::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_shells_tolerance_is_curved_by_the_arc_join_and_planar_by_the_intersection_join() {
    // The arc join rounds where offset faces part with tubes and balls, so an arc shell of a
    // box is a curved boolean's case; the intersection join extends planes into planes, so
    // the Part box's intersection shell stays planar (the mutants run's miss: every shell
    // taken for curved, its tolerance loosened unseen).
    let cases = cases();
    use silico_oracle::compare::Tolerance;
    assert_eq!(
        case(&cases.cases, "thickness_part_box").tolerance,
        Tolerance::PLANAR
    );
    for name in [
        "thickness_reversed",
        "thickness_unit_cube",
        "thickness_box1",
        "thickness_cube_20",
    ] {
        assert_eq!(
            case(&cases.cases, name).tolerance,
            Tolerance::CURVED_BOOLEAN,
            "{name}"
        );
    }
}

#[test]
fn a_thickness_refers_to_each_face_it_removes_so_each_is_described_before_freecad_builds_it() {
    // The references a case's features hold are the ones described in Silico's rebuild and
    // checked described before FreeCAD is asked (the mutants run's miss: a thickness's faces
    // left out of them, never described, and FreeCAD's build never asked to find them).
    let cases = cases();
    let unit = case(&cases.cases, "thickness_unit_cube");
    let names: Vec<&str> = unit
        .model
        .last()
        .unwrap()
        .references()
        .into_iter()
        .map(|r| match r {
            Reference::Element { name, .. } => name.as_str(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        names,
        [
            "p0000003.pad.Face(G s0000003.sketch.Edge.na000004)",
            "p0000003.pad.Face(G s0000003.sketch.Edge.na000002)",
        ]
    );
    // Undescribed, FreeCAD isn't asked: the first undescribed face is named.
    let refused = features::freecad(std::slice::from_ref(&unit)).unwrap_err();
    assert!(
        refused.contains("p0000003.pad.Face(G s0000003.sketch.Edge.na000004)"),
        "{refused}"
    );
}
