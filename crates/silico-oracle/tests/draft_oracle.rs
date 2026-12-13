//! The draft oracle (M6.16, docs/ports/draft.md, section 7.7; docs/roadmap/m6-features.md,
//! M6.16): the cases of tests/oracle/drafts.silico (protected), each draft built by FreeCAD
//! 1.1.3's PartDesign `Draft` (no `PullDirection`, `Refine = False`) and checked against its
//! expected values, worked by hand in its note: section 2's A, A′, A about the bottom face,
//! C, F, T at 5° and 15°, the sloped neutral face, G and G′, N, H, and K, each on a seed
//! sketched and padded, pocketed, or turned (primitives and fillets leave the app's cases).
//! That the harness sees a FreeCAD Draft built otherwise than the document says, and turns
//! `Reversed` round where a neutral face's surface axis points into the solid (decision 1);
//! and Silico's rebuild, compared with FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use silico_oracle::compare::Tolerance;
use silico_oracle::features::{
    self, Cases, Draft, FeatureCase, PartDesignFeature, Reference, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn cases() -> Cases {
    features::load_drafts(Path::new(CASES)).unwrap().unwrap()
}

fn report(found: &[String]) -> String {
    format!("{} cases:\n{}", found.len(), found.join("\n"))
}

/// The draft cases, by name, in the file's order: the three F solids that T at 5°, T at 15°,
/// and the sloped neutral face are drafted again from are cases too.
const DRAFTS: [&str; 19] = [
    "draft_cube_sides_5",
    "draft_cube_sides_5_reversed",
    "draft_cube_sides_about_bottom",
    "draft_middle_plane",
    "draft_one_side_10",
    "draft_leaning_side_5_seed",
    "draft_leaning_side_5",
    "draft_leaning_side_15_seed",
    "draft_leaning_side_15",
    "draft_sloped_neutral_seed",
    "draft_sloped_neutral_face",
    "draft_cylinder_side",
    "draft_cylinder_side_reversed",
    "draft_cone_side",
    "draft_tangent_chain",
    "draft_hole_walls",
    "draft_about_plane",
    "draft_about_plane_reversed",
    "draft_about_plane_draft_reversed",
];

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases.iter().find(|c| c.name == name).unwrap().clone()
}

fn draft(f: &mut PartDesignFeature) -> &mut Draft {
    match f {
        PartDesignFeature::Draft(d) => d,
        other => panic!("{other:?}"),
    }
}

/// The last feature of `case`'s model, changed by `spoil`.
fn spoiled(mut case: FeatureCase, spoil: impl FnOnce(&mut Draft)) -> FeatureCase {
    spoil(draft(case.model.last_mut().unwrap()));
    case
}

#[test]
fn the_draft_file_holds_every_case_of_the_step() {
    // Every draft case, and nothing else is a draft: the nineteen drafts and the seventeen
    // solids they're built on, each used once (fifteen pads, twelve of a square, two of a
    // circle, and one of a rounded square; a revolve; and a pocket), each a case of its own;
    // the three construction planes D7's drafts are drafted about are no cases.
    let cases = cases();
    let drafts: Vec<&str> = cases
        .cases
        .iter()
        .filter(|c| matches!(c.model.last(), Some(PartDesignFeature::Draft(_))))
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(drafts, DRAFTS);
    assert_eq!(cases.cases.len(), 36);
    // Each case's volume is the one draft.md section 2 works by hand, read as the harness
    // reads it (to the 12 figures the note writes).
    let t = libm::tan(5.0_f64.to_radians());
    let pi = std::f64::consts::PI;
    for (name, want) in [
        ("draft_cube_sides_5", 835.228_361_275_555_2),
        ("draft_cube_sides_5_reversed", 1_185.183_015_379_251_4),
        ("draft_cube_sides_about_bottom", 1_185.183_015_379_251_4),
        ("draft_middle_plane", 1_002.551_422_081_851_8),
        ("draft_one_side_10", 911.836_509_645_767_5),
        ("draft_sloped_neutral_seed", 911.836_509_645_767_5),
        ("draft_leaning_side_5", 956.255_668_237_038),
        ("draft_leaning_side_15", 866.025_403_784_438_6),
        ("draft_sloped_neutral_face", 983.696_711_146_160_2),
        ("draft_cylinder_side", 655.986_820_963_281_4),
        ("draft_cylinder_side_reversed", 930.840_563_568_713_6),
        ("draft_cone_side", 655.986_820_963_281_4),
        ("draft_tangent_chain", 813.722_090_259_945_7),
        (
            "draft_hole_walls",
            1000.0 - (160.0 + 800.0 * t + 4000.0 * t * t / 3.0),
        ),
        ("draft_cone_seed", 490.0 * pi / 3.0),
        ("draft_rounded_seed", 10.0 * (84.0 + 4.0 * pi)),
        ("draft_holed_cube_seed", 840.0),
        // D7 (section 7.13): about z = 5, 1000 + 1000t²/3 either way; about z = 10
        // reversed, A upside down.
        ("draft_about_plane", 1000.0 + 1000.0 * t * t / 3.0),
        ("draft_about_plane_reversed", 835.228_361_275_555_2),
        (
            "draft_about_plane_draft_reversed",
            1000.0 + 1000.0 * t * t / 3.0,
        ),
    ] {
        let got = case(&cases.cases, name).expected.volume;
        assert!((got - want).abs() < 1e-8 * want, "{name}: {got} for {want}");
    }
    // D7's centres: about z = 5, z̄ = 5 ∓ (10000t/3) / V; about z = 10 reversed, 10 − A's.
    let mid = 1000.0 + 1000.0 * t * t / 3.0;
    for (name, want) in [
        ("draft_about_plane", 5.0 - 10_000.0 * t / 3.0 / mid),
        ("draft_about_plane_reversed", 10.0 - 4.681_386_947_64),
        (
            "draft_about_plane_draft_reversed",
            5.0 + 10_000.0 * t / 3.0 / mid,
        ),
    ] {
        let [x, y, z] = case(&cases.cases, name).expected.center.unwrap();
        assert!(
            x == 5.0 && y == 5.0 && (z - want).abs() < 1e-9,
            "{name}: {z} for {want}"
        );
    }
    // The sloped face's centre, from the profile's moments (section 7.7's
    // (4.462714, 5, 4.827155)).
    let sloped = case(&cases.cases, "draft_sloped_neutral_face");
    let [x, y, z] = sloped.expected.center.unwrap();
    assert!((x - 4.462_714).abs() < 1e-6 && y == 5.0 && (z - 4.827_155).abs() < 1e-6);
}

#[test]
fn freecad_builds_every_draft_case_to_its_expected_values() {
    // Each case built by FreeCAD 1.1.3's PartDesign, unrefined, its faces and its neutral
    // face found by their geometry as Silico's rebuild describes them: its volume, and its
    // area, counts, box, and center where the case gives them, are the ones worked by hand
    // in its note.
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
fn every_draft_case_matches_freecad() {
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
fn the_harness_catches_a_freecad_draft_built_otherwise_than_the_document_says() {
    // Each of the translation's choices done wrong on a case FreeCAD builds to its expected
    // values: the expected values say so. The sense reversed (A's sides out for in, G′'s
    // in for out); the angle another (F at 5°); a face left out (one of A's four sides); and
    // the bottom face's sense taken as FreeCAD's surface axis, not turned round (A about it
    // built as A, not A′: the harness's correction, decision 1).
    let described = features::described(&cases()).unwrap();
    let bottom_uncorrected =
        spoiled(
            case(&described, "draft_cube_sides_about_bottom"),
            |d| match &mut d.neutral {
                Reference::Element { corrected, .. } => *corrected = false,
                other => panic!("{other:?}"),
            },
        );
    let wrong = [
        spoiled(case(&described, "draft_cube_sides_5"), |d| {
            d.reversed = true
        }),
        spoiled(case(&described, "draft_cylinder_side_reversed"), |d| {
            d.reversed = false;
        }),
        spoiled(case(&described, "draft_one_side_10"), |d| d.angle = 5.0),
        spoiled(case(&described, "draft_cube_sides_5"), |d| {
            d.faces.pop();
        }),
        bottom_uncorrected,
        // About a plane, reversed, or about xy, not the plane (A's 835.228361).
        spoiled(case(&described, "draft_about_plane"), |d| d.reversed = true),
        spoiled(case(&described, "draft_about_plane"), |d| {
            d.neutral = Reference::Origin { role: "XY_Plane" };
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
    // By hand: A about the bottom face uncorrected is A, 835.228361, not A′'s 1,185.183015:
    // FreeCAD pulls along the bottom face's surface axis, +Z.
    let silico_oracle::Outcome::Built(uncorrected) = &theirs[4] else {
        panic!("{:?}", theirs[4]);
    };
    assert!(
        (uncorrected.volume - 835.228_361_275_555_2).abs() < 1e-6,
        "{uncorrected:?}"
    );
}

#[test]
fn a_draft_is_freecads_draft_as_the_port_note_maps_it() {
    // Written out by hand from docs/ports/draft.md, sections 1 and 7.2: the faces as
    // elements of the base's solid, by name; the angle in degrees; an origin plane by its
    // role, a face by its name, corrected for its sense; `reversed` as Reversed.
    let cases = cases();
    let element = |of: &str, name: &str| Reference::Element {
        of: of.to_owned(),
        name: name.to_owned(),
        element: None,
        sense: None,
        corrected: true,
    };
    assert_eq!(
        case(&cases.cases, "draft_one_side_10").model.last(),
        Some(&PartDesignFeature::Draft(Draft {
            id: "d0000005".to_owned(),
            faces: vec![element(
                "p0000014",
                "p0000014.pad.Face(G s0000014.sketch.Edge.na000002)"
            )],
            angle: 10.0,
            neutral: Reference::Origin { role: "XY_Plane" },
            reversed: false,
        }))
    );
    let about_bottom = case(&cases.cases, "draft_cube_sides_about_bottom");
    let PartDesignFeature::Draft(d) = about_bottom.model.last().unwrap() else {
        panic!();
    };
    assert_eq!(
        d.neutral,
        element("p0000013", "p0000013.pad.Face(M s0000013.sketch.Face1)")
    );
    assert!(!d.reversed);
    // A plane feature by its ID, as a datum (FeatureDraft.cpp:235 takes a PartDesign::Plane),
    // never turned round: the plane's own reversed is in its placement.
    let planed = case(&cases.cases, "draft_about_plane_reversed");
    let PartDesignFeature::Draft(d) = planed.model.last().unwrap() else {
        panic!();
    };
    assert_eq!(
        d.neutral,
        Reference::Datum {
            of: "w0000002".to_owned()
        }
    );
    assert!(!d.reversed);
    let reversed = case(&cases.cases, "draft_cylinder_side_reversed");
    let PartDesignFeature::Draft(d) = reversed.model.last().unwrap() else {
        panic!();
    };
    assert_eq!((d.angle, d.reversed), (5.0, true));
    // The sloped neutral face is the leaning side of the draft it's based on.
    let sloped = case(&cases.cases, "draft_sloped_neutral_face");
    let PartDesignFeature::Draft(d) = sloped.model.last().unwrap() else {
        panic!();
    };
    assert_eq!(
        d.neutral,
        element(
            "d0000010",
            "p0000017.pad.Face(G s0000017.sketch.Edge.na000002)"
        )
    );
}

#[test]
fn a_draft_refers_to_its_faces_and_its_neutral_face_so_each_is_described_before_freecad_builds_it()
{
    // The references a draft holds are its faces, then a neutral face: each described in
    // Silico's rebuild before FreeCAD is asked, an origin plane needing none.
    let cases = cases();
    let names = |name: &str| -> Vec<String> {
        case(&cases.cases, name)
            .model
            .last()
            .unwrap()
            .references()
            .into_iter()
            .map(|r| match r {
                Reference::Element { name, .. } => name.clone(),
                Reference::Origin { role } => (*role).to_owned(),
                Reference::Datum { of } => of.clone(),
            })
            .collect()
    };
    assert_eq!(
        names("draft_sloped_neutral_face"),
        [
            "p0000017.pad.Face(G s0000017.sketch.Edge.na000001)",
            "p0000017.pad.Face(G s0000017.sketch.Edge.na000003)",
            "p0000017.pad.Face(G s0000017.sketch.Edge.na000002)",
        ]
    );
    assert_eq!(
        names("draft_one_side_10"),
        [
            "p0000014.pad.Face(G s0000014.sketch.Edge.na000002)",
            "XY_Plane"
        ]
    );
    // Undescribed, FreeCAD isn't asked: the first undescribed face of the case's chain is
    // named, F's side, which the draft before it drafts.
    let sloped = case(&cases.cases, "draft_sloped_neutral_face");
    let refused = features::freecad(std::slice::from_ref(&sloped)).unwrap_err();
    assert!(
        refused.contains("p0000017.pad.Face(G s0000017.sketch.Edge.na000002)"),
        "{refused}"
    );
}

#[test]
fn a_drafts_tolerance_is_its_bases() {
    // A draft turns planes into planes and cylinders into cones: a draft of a box's faces is
    // planar, one of a cylinder's curved, as its base is (the tolerance is the chain's).
    let cases = cases();
    for name in [
        "draft_cube_sides_5",
        "draft_middle_plane",
        "draft_sloped_neutral_face",
    ] {
        assert_eq!(
            case(&cases.cases, name).tolerance,
            Tolerance::PLANAR,
            "{name}"
        );
    }
    for name in [
        "draft_cylinder_side",
        "draft_cone_side",
        "draft_tangent_chain",
    ] {
        assert_ne!(
            case(&cases.cases, name).tolerance,
            Tolerance::PLANAR,
            "{name}"
        );
    }
}
