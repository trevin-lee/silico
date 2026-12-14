//! The loft oracle (docs/ports/loft.md, section 5, M6.L3): the cases of
//! tests/oracle/lofts.silico (protected), each loft and loft cut built by FreeCAD 1.1.3 as
//! PartDesign's `AdditiveLoft` or `SubtractiveLoft` (`Refine = False`), its first section the
//! `Profile` and the rest its `Sections`. TestLoft's simple additive and subtractive lofts,
//! its closed loft ruled (L10r: smoothed, the gate refuses it), its loft between cones and the
//! pad on it, TestTopologicalNamingProblem's loft and loft cut, and three squares (a Silico
//! case, pinning the order a loft's sections reach FreeCAD in), each checked against its
//! expected values, worked by hand in its note. Every FreeCAD section is drawn from the case
//! file alone, its curves as FreeCAD's own test draws them and its outer loop first (FreeCAD
//! 1.1.3 pairs a section's loops by their order), never from Silico's matching: that FreeCAD
//! walks a loft from its first section's drawing, so a profile drawn otherwise twists its
//! solid, where Silico's rebuild doesn't (decision 3); that a loft built wrong disagrees; and
//! Silico's rebuild, compared with FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::path::Path;

use serde_json::{Value, json};
use silico_oracle::Outcome;
use silico_oracle::features::{
    self, Cases, FeatureCase, Loft, Ours, PartDesignFeature, SketchGeometry, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

/// The loft cases, by name, in the file's order: the subtractive loft's pad is a case too,
/// and the three squares, a Silico case, pin the order a loft's sections reach FreeCAD in.
const LOFTS: [&str; 9] = [
    "loft_simple_additive",
    "loft_subtractive_pad",
    "loft_simple_subtractive",
    "loft_closed_ruled",
    "loft_cones",
    "loft_cones_pad",
    "loft_tnp",
    "loft_tnp_sub",
    "loft_three_squares",
];

fn cases() -> Cases {
    features::load_lofts(Path::new(CASES)).unwrap().unwrap()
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

/// The loft in `case`'s model: the last feature FreeCAD builds.
fn loft_of(case: &mut FeatureCase) -> &mut Loft {
    match case.model.last_mut() {
        Some(PartDesignFeature::Loft(loft)) => loft,
        other => panic!("{}'s model ends with {other:?}", case.name),
    }
}

/// The lines of the sketch `id` in `case`'s model, as the harness hands them to FreeCAD.
fn lines(case: &FeatureCase, id: &str) -> Vec<([f64; 2], [f64; 2])> {
    let geometry = case
        .model
        .iter()
        .find_map(|f| match f {
            PartDesignFeature::Sketch {
                id: i, geometry, ..
            }
            | PartDesignFeature::SketchOnDatum {
                id: i, geometry, ..
            } if i == id => Some(geometry),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{} has no sketch {id}", case.name));
    geometry
        .iter()
        .map(|g| match g {
            SketchGeometry::Line { start, end, .. } => (*start, *end),
            other => panic!("{id} holds {other:?}"),
        })
        .collect()
}

/// The loft file with the feature named `name` changed by `edit`, loaded from a directory
/// of its own.
fn loaded_editing(name: &str, edit: impl FnOnce(&mut Value)) -> Cases {
    let text = std::fs::read_to_string(Path::new(CASES).join(features::LOFTS)).unwrap();
    let mut document: Value = serde_json::from_str(&text).unwrap();
    let found = document["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == name)
        .unwrap();
    edit(found);
    let temp = tempfile::Builder::new()
        .prefix("silico-loft-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(
        temp.path().join(features::LOFTS),
        serde_json::to_string_pretty(&document).unwrap(),
    )
    .unwrap();
    features::load_lofts(temp.path()).unwrap().unwrap()
}

#[test]
fn the_loft_file_holds_every_case_of_the_step() {
    // TestLoft's cases but the two faces and the smoothed closed loft, the closed loft ruled,
    // the TNP loft and loft cut, and the three squares: each built by FreeCAD as its loft,
    // its sections in the document's order, ruled and closed as the document has them.
    let cases = cases();
    let names: Vec<&str> = cases.cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, LOFTS);
    let mut lofts = Vec::new();
    for name in LOFTS {
        let mut case = case(&cases.cases, name);
        if let Some(PartDesignFeature::Loft(_)) = case.model.last() {
            let loft = loft_of(&mut case).clone();
            lofts.push((
                name,
                loft.sections,
                loft.ruled,
                loft.closed,
                loft.subtractive,
            ));
        }
    }
    let s = |ids: &[&str]| ids.iter().map(|&i| i.to_owned()).collect::<Vec<_>>();
    assert_eq!(
        lofts,
        [
            (
                "loft_simple_additive",
                s(&["s0000001", "s0000002"]),
                false,
                false,
                false
            ),
            (
                "loft_simple_subtractive",
                s(&["s0000004", "s0000005"]),
                false,
                false,
                true
            ),
            (
                "loft_closed_ruled",
                s(&["s0000006", "s0000007", "s0000008", "s0000009"]),
                true,
                true,
                false
            ),
            (
                "loft_cones",
                s(&["s0000010", "s0000011"]),
                false,
                false,
                false
            ),
            (
                "loft_tnp",
                s(&["s0000013", "s0000014"]),
                false,
                false,
                false
            ),
            (
                "loft_tnp_sub",
                s(&["s0000015", "s0000016"]),
                false,
                false,
                true
            ),
            (
                "loft_three_squares",
                s(&["s0000017", "s0000018", "s0000019"]),
                true,
                false,
                false
            ),
        ]
    );
    // The cones' top, the TNP lofts' second squares, and the three squares' upper two are on
    // construction planes, each FreeCAD's datum, which their cases build first.
    for name in [
        "loft_cones",
        "loft_cones_pad",
        "loft_tnp",
        "loft_tnp_sub",
        "loft_three_squares",
    ] {
        let case = case(&cases.cases, name);
        let datum = case
            .model
            .iter()
            .position(|f| matches!(f, PartDesignFeature::Datum(_)))
            .unwrap_or_else(|| panic!("{name} builds no datum"));
        let on = case
            .model
            .iter()
            .position(|f| matches!(f, PartDesignFeature::SketchOnDatum { .. }))
            .unwrap_or_else(|| panic!("{name} has no sketch on a datum"));
        assert!(datum < on, "{name}: {:?}", case.model);
    }
}

#[test]
fn every_section_reaches_freecad_as_the_case_file_draws_it() {
    // FreeCAD walks a loft from how its first section is drawn (loft.md, section 2's L1), so
    // the harness hands it each sketch's lines as the file stores them, in ID order, never
    // re-walked: TestSketcherApp's rectangle, from its top left corner clockwise.
    let cases = cases();
    let simple = case(&cases.cases, "loft_simple_additive");
    assert_eq!(
        lines(&simple, "s0000001"),
        [
            ([0.0, 1.0], [1.0, 1.0]),
            ([1.0, 1.0], [1.0, 0.0]),
            ([1.0, 0.0], [0.0, 0.0]),
            ([0.0, 0.0], [0.0, 1.0]),
        ]
    );
    assert_eq!(
        lines(&simple, "s0000002"),
        [
            ([0.0, 2.0], [1.0, 2.0]),
            ([1.0, 2.0], [1.0, 1.0]),
            ([1.0, 1.0], [0.0, 1.0]),
            ([0.0, 1.0], [0.0, 2.0]),
        ]
    );
    let sub = case(&cases.cases, "loft_tnp_sub");
    assert_eq!(
        lines(&sub, "s0000016"),
        [
            ([1.0, 3.0], [3.0, 3.0]),
            ([3.0, 3.0], [3.0, 1.0]),
            ([3.0, 1.0], [1.0, 1.0]),
            ([1.0, 1.0], [1.0, 3.0]),
        ]
    );
}

#[test]
fn freecad_builds_every_loft_case_to_its_expected_values() {
    // Each case built by FreeCAD 1.1.3's PartDesign, unrefined: its volume, and its area,
    // counts, box, and center where the case gives them, are the ones worked by hand in its
    // note.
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
fn every_loft_case_matches_freecad() {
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
fn freecad_measures_the_ruled_ring_as_the_port_note_records_it() {
    // L10r: 16,000 pi by Pappus (each span the disc's area, 100 pi, times its centre's 40
    // from Z, four times), 50,265.482457; FreeCAD 1.1.3 measures 50,265.482521, 8/16/8, as
    // loft.md's section 2 records, 1.3e-9 off the hand value: within the case's tolerance,
    // and recorded here as FreeCAD's own.
    let described = features::described(&cases()).unwrap();
    let ring = case(&described, "loft_closed_ruled");
    let theirs = features::freecad(std::slice::from_ref(&ring)).unwrap();
    let Outcome::Built(measured) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!(
        (measured.volume - 50_265.482_521).abs() < 5e-7,
        "{measured:?}"
    );
    assert!((ring.expected.volume - 16_000.0 * PI).abs() < 1e-9);
    assert_eq!(
        (measured.faces, measured.edges, measured.vertices),
        (8, 16, 8),
        "{measured:?}"
    );
}

#[test]
fn freecad_walks_from_the_first_sections_drawing_and_silico_doesnt() {
    // L1's profile drawn from its bottom left corner counter-clockwise: FreeCAD walks the
    // loft from that drawing and twists it, each (x, y, 0) ruled to (x, 0, 2 - y), whose
    // Jacobian 2 - y - 2t changes sign, so its measure is 0.5, the overlap cancelled
    // (loft.md, section 2). Silico's matching takes the geometry alone (decision 3), so its
    // loft is the untwisted one, 1, as before.
    let redrawn = loaded_editing("simple_profile", |sketch| {
        sketch["points"] = json!([
            {"id": "pa000001", "x": 0, "y": 0, "construction": false},
            {"id": "pa000002", "x": 1, "y": 0, "construction": false},
            {"id": "pa000003", "x": 1, "y": 1, "construction": false},
            {"id": "pa000004", "x": 0, "y": 1, "construction": false},
        ]);
    });
    let described = features::described(&redrawn).unwrap();
    let simple = case(&described, "loft_simple_additive");
    assert_eq!(
        lines(&simple, "s0000001"),
        [
            ([0.0, 0.0], [1.0, 0.0]),
            ([1.0, 0.0], [1.0, 1.0]),
            ([1.0, 1.0], [0.0, 1.0]),
            ([0.0, 1.0], [0.0, 0.0]),
        ]
    );
    let theirs = features::freecad(std::slice::from_ref(&simple)).unwrap();
    let Outcome::Built(twisted) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!((twisted.volume - 0.5).abs() < 1e-9, "{twisted:?}");
    assert!(!against_expected(&simple, &theirs[0]).is_empty());
    let model = features::rebuilt(&redrawn).unwrap();
    let ours = features::silico(&redrawn, &model).unwrap();
    let at = redrawn
        .cases
        .iter()
        .position(|c| c.name == "loft_simple_additive")
        .unwrap();
    let Ours::Built(untwisted) = &ours[at] else {
        panic!("{:?}", ours[at]);
    };
    assert!(
        against_expected(&simple, &Outcome::Built(untwisted.clone())).is_empty(),
        "{untwisted:?}"
    );
}

#[test]
fn the_harness_catches_a_loft_built_wrong() {
    // Each of the loft's choices done wrong on a case FreeCAD builds to its expected values:
    // the expected values say so.
    let described = features::described(&cases()).unwrap();
    let with = |name: &str, spoil: fn(&mut Loft)| {
        let mut spoiled = case(&described, name);
        spoil(loft_of(&mut spoiled));
        spoiled
    };
    let wrong = [
        // Smoothed, the ring is TestLoft's closed loft, 85,105.58, not 16,000 pi.
        with("loft_closed_ruled", |l| l.ruled = false),
        // Left open, the ring has three spans of its four, 12,000 pi.
        with("loft_closed_ruled", |l| l.closed = false),
        // Fused, not cut, the loft inside the cube leaves it 1,000, not 993.
        with("loft_tnp_sub", |l| l.subtractive = false),
        // Lofted top to bottom, the cones are the same solid (checked below, not spoiled).
        with("loft_cones", |l| l.sections.reverse()),
    ];
    let theirs = features::freecad(&wrong).unwrap();
    for (case, outcome) in wrong.iter().zip(&theirs).take(3) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{} built wrong passes: {outcome:?}",
            case.name
        );
    }
    // By hand: three spans of 4,000 pi each.
    let Outcome::Built(open) = &theirs[1] else {
        panic!("{:?}", theirs[1]);
    };
    assert!(
        (open.volume - 12_000.0 * PI).abs() < 1e-6 * 12_000.0 * PI,
        "{open:?}"
    );
    // The cones lofted top to bottom are the same solid: the order a loft's sections take is
    // the harness's to pass through, and FreeCAD's walk doesn't depend on it here.
    assert!(
        against_expected(&wrong[3], &theirs[3]).is_empty(),
        "{:?}",
        theirs[3]
    );
}
