//! The helix oracle (Helix 4, docs/ports/helix.md, section 7.8): the cases of
//! tests/oracle/helices.silico (protected), each helix built by FreeCAD 1.1.3's PartDesign
//! `AdditiveHelix` and each helix cut by its `SubtractiveHelix` (`Angle` 0, unrefined, about
//! a construction line at the profile's height, so FreeCAD's start offset is 0 as Silico's
//! is, its shape passing FreeCAD's boolean check), checked against its expected values,
//! worked by hand in its note (Pappus for a screw motion; TNP's SubHelix FreeCAD's asserted
//! volume): the plan's spring by each extent form, the hand and the direction, a part turn,
//! 30 turns, a square, TestHelix's cases at angle 0, a thread cut, SUB, and a fuse. That the
//! harness sees a FreeCAD helix built otherwise than the document says (the hand swapped
//! among them), refuses a case about an axis that isn't a construction line at its profile's
//! height, and Silico's rebuild, compared with FreeCAD's and the expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;
use std::path::Path;

use silico_oracle::Outcome;
use silico_oracle::compare::Tolerance;
use silico_oracle::features::{
    self, Cases, FeatureCase, Helix, PartDesignFeature, SketchGeometry, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn cases() -> Cases {
    features::load_helices(Path::new(CASES)).unwrap().unwrap()
}

fn report(found: &[String]) -> String {
    format!("{} cases:\n{}", found.len(), found.join("\n"))
}

/// The helix and helix cut cases, by name, in the file's order.
const HELICES: [&str; 21] = [
    "spring",
    "spring_pitch_turns",
    "spring_height_turns",
    "hand_right",
    "hand_left",
    "hand_right_reversed",
    "quarter_turn",
    "thirty_turns",
    "square",
    "testhelix_circle_q1",
    "testhelix_rectangle",
    "testhelix_helical_tube",
    "testhelix_giant_0",
    "testhelix_giant_1",
    "testhelix_giant_2",
    "testhelix_giant_additive",
    "testhelix_giant_subtractive",
    "thread",
    "sub",
    "fuse",
    "tnp_subhelix",
];

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .clone()
}

fn helix(f: &mut PartDesignFeature) -> &mut Helix {
    match f {
        PartDesignFeature::AdditiveHelix(h) | PartDesignFeature::SubtractiveHelix(h) => h,
        other => panic!("{other:?}"),
    }
}

/// The last feature of `case`'s model, a helix, changed by `spoil`.
fn spoiled(mut case: FeatureCase, spoil: impl FnOnce(&mut Helix)) -> FeatureCase {
    spoil(helix(case.model.last_mut().unwrap()));
    case
}

/// Whether `got`, a value a note writes rounded to nine decimals, is `want`: within 1e-9 of
/// it relative to the larger of 1 and it (half a unit of the ninth decimal, and room for the
/// formula's rounding).
fn written(got: f64, want: f64) -> bool {
    (got - want).abs() <= 1e-9 * want.abs().max(1.0)
}

#[test]
fn the_helix_file_holds_every_case_of_the_step() {
    // Every helix and helix cut is a case, held to the helix's tolerance; nothing else is.
    let cases = cases();
    let names: Vec<&str> = cases.cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, HELICES);
    for c in &cases.cases {
        assert!(
            matches!(
                c.model.last(),
                Some(PartDesignFeature::AdditiveHelix(_) | PartDesignFeature::SubtractiveHelix(_))
            ),
            "{}",
            c.name
        );
        assert_eq!(c.tolerance, Tolerance::HELIX, "{}", c.name);
    }
}

#[test]
fn every_expected_value_is_its_hand_formula() {
    // Each note's values, worked again here from the formulas its note gives: Pappus's A x 2
    // pi x the centroid's radius x T, and a screw's centre rv x the mean of (cos, sin) over
    // its angle, rv the profile's second moment about the axis over its first.
    let cases = cases();
    let disc = 20.0 * PI * PI; // a turn of the disc r 1 at 10
    let rv = 10.025; // (10^2 + 1/4) / 10
    let y = rv * 2.0 / (5.0 * PI);
    let sq_rv = (331.0 / 3.0) / 10.5;
    let sq = 2.0 * PI * 10.5 * 2.5;
    let sq_y = sq_rv * 2.0 / (5.0 * PI);
    let quarter = rv / (PI / 2.0);
    #[rustfmt::skip]
    let want: [(&str, f64, Option<[f64; 3]>); 21] = [
        ("spring", 4.0 * disc, Some([0.0, 0.0, 10.0])),
        ("spring_pitch_turns", 4.0 * disc, Some([0.0, 0.0, 10.0])),
        ("spring_height_turns", 4.0 * disc, Some([0.0, 0.0, 10.0])),
        ("hand_right", 2.5 * disc, Some([0.0, y, 6.25])),
        ("hand_left", 2.5 * disc, Some([0.0, -y, 6.25])),
        ("hand_right_reversed", 2.5 * disc, Some([0.0, -y, -6.25])),
        ("quarter_turn", 0.25 * disc, Some([quarter, quarter, 0.625])),
        ("thirty_turns", 30.0 * disc, Some([0.0, 0.0, 45.0])),
        ("square", 80.0 * PI, Some([0.0, 0.0, 10.0])),
        ("testhelix_circle_q1", 8.0 * PI * PI, Some([0.0, 0.0, 3.0])),
        ("testhelix_rectangle", 525.0 * PI, Some([0.0, 77.5, 0.0])),
        ("testhelix_helical_tube", 10000.0 * PI * PI, None),
        ("testhelix_giant_0", 42.0 * PI, Some([0.0, 0.0, 2.5])),
        ("testhelix_giant_1", 42.0 * PI * 1e3, Some([0.0, 0.0, 25.0])),
        ("testhelix_giant_2", 42.0 * PI * 1e6, Some([0.0, 0.0, 250.0])),
        ("testhelix_giant_additive", 852.5 * PI,
            Some([0.0, sq * sq_y / (852.5 * PI), (800.0 * PI * 4.0 + sq * 3.0) / (852.5 * PI)])),
        ("testhelix_giant_subtractive", 915.5 * PI,
            Some([0.0, -sq * sq_y / (915.5 * PI), (968.0 * PI * 4.0 - sq * 3.0) / (915.5 * PI)])),
        ("thread", 2905.0 * PI,
            Some([0.0, 0.0, (3000.0 * PI * 15.0 - 95.0 * PI * 12.5) / (2905.0 * PI)])),
        ("sub", 926.0 * PI, Some([0.0, 0.0, (968.0 * PI * 4.0 - 42.0 * PI * 2.5) / (926.0 * PI)])),
        ("fuse", 2707.5 * PI + 160.0 / 3.0 * PI * PI + 22.0 * 3f64.sqrt() * PI,
            Some([0.0, 0.0, 15.0])),
        ("tnp_subhelix", 991.3606, None),
    ];
    for (name, volume, center) in want {
        let expected = case(&cases.cases, name).expected;
        assert!(
            written(expected.volume, volume),
            "{name}: {} against {volume}",
            expected.volume
        );
        if let Some(center) = center {
            let got = expected
                .center
                .unwrap_or_else(|| panic!("{name} has no centre"));
            assert!(
                (0..3).all(|k| written(got[k], center[k])),
                "{name}: {got:?} against {center:?}"
            );
        }
    }
    // The hand's centre, as section 7.8 has it to six places.
    assert_eq!(format!("{y:.6}"), "1.276423");
}

#[test]
fn freecad_builds_every_helix_case_to_its_expected_values() {
    // Each case built by FreeCAD 1.1.3's PartDesign, unrefined, its shape through FreeCAD's
    // boolean check: its volume, and its counts, box, and centre where the case gives them,
    // are the ones worked by hand in its note.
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
fn every_helix_case_matches_freecad() {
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
fn tnp_subhelix_is_freecads_asserted_volume_to_four_places() {
    // TNP's test asserts 991.3606 to 4 places (assertAlmostEqual: rounded to 4 places, the
    // difference is 0); the helix's tolerance is looser, so both sides are held to that.
    let cases = cases();
    let described = features::described(&cases).unwrap();
    let subhelix = case(&described, "tnp_subhelix");
    let theirs = features::freecad(std::slice::from_ref(&subhelix)).unwrap();
    let model = features::rebuilt(&cases).unwrap();
    let ours = features::silico(&cases, &model).unwrap();
    let at = cases
        .cases
        .iter()
        .position(|c| c.name == "tnp_subhelix")
        .unwrap();
    for (side, outcome) in [("FreeCAD", &theirs[0]), ("Silico", &ours[at].outcome())] {
        match outcome {
            Outcome::Built(m) => assert!(
                ((m.volume - 991.3606) * 1e4).round() == 0.0,
                "{side}: {}",
                m.volume
            ),
            other => panic!("{side}: {other:?}"),
        }
    }
}

#[test]
fn the_harness_catches_a_freecad_helix_built_otherwise_than_the_document_says() {
    // Each of the translation's choices done wrong on a case FreeCAD builds to its expected
    // values: the expected values say so.
    let described = features::described(&cases()).unwrap();
    let wrong = [
        // The hand swapped: the 2.5 turns' centre at y -1.276423 for +1.276423.
        spoiled(case(&described, "hand_right"), |h| h.left_handed = true),
        spoiled(case(&described, "hand_left"), |h| h.left_handed = false),
        // Not reversed: rising from the profile, its centre at z +6.25 for -6.25.
        spoiled(case(&described, "hand_right_reversed"), |h| {
            h.reversed = false
        }),
        // A turn more, by each form's turns or height.
        spoiled(case(&described, "spring_pitch_turns"), |h| {
            h.turns = Some(5.0);
        }),
        spoiled(case(&described, "spring_height_turns"), |h| {
            h.turns = Some(5.0);
        }),
        spoiled(case(&described, "spring"), |h| h.height = Some(25.0)),
    ];
    let theirs = features::freecad(&wrong).unwrap();
    for (case, outcome) in wrong.iter().zip(&theirs) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{}: {outcome:?}",
            case.name
        );
    }
}

#[test]
fn a_helix_about_an_axis_off_its_profiles_height_is_refused_in_freecad() {
    // The construction line moved a millimetre along itself: FreeCAD's start offset would be
    // 10000 x 1, so the harness refuses the case rather than compare FreeCAD's lost digits.
    let mut moved = case(&features::described(&cases()).unwrap(), "spring");
    let axis = helix(moved.model.last_mut().unwrap()).axis.clone();
    let mut found = 0;
    for f in &mut moved.model {
        if let PartDesignFeature::Sketch { geometry, .. } = f {
            for g in geometry {
                if let SketchGeometry::Line { id, start, end, .. } = g
                    && *id == axis
                {
                    start[1] += 1.0;
                    end[1] += 1.0;
                    found += 1;
                }
            }
        }
    }
    assert_eq!(found, 1);
    let theirs = features::freecad(&[moved]).unwrap();
    match &theirs[0] {
        Outcome::Failed(why) => assert!(why.contains("not at its height"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_helix_case_about_its_sketchs_own_axis_or_a_profile_line_is_refused() {
    // FreeCAD's `V_Axis` starts at the sketch's origin, and an edge of the profile isn't an
    // axis of the case's: each is refused as the file loads, naming the feature.
    let text = std::fs::read_to_string(Path::new(CASES).join(features::HELICES)).unwrap();
    for (from, to) in [
        (r#""axis": "na000001""#, r#""axis": "y_axis""#),
        (r#""axis": "nj000001""#, r#""axis": "nj000003""#),
    ] {
        assert_eq!(text.matches(from).count(), 1, "{from}");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(features::HELICES),
            text.replacen(from, to, 1),
        )
        .unwrap();
        let error = features::load_helices(dir.path()).unwrap_err();
        assert!(
            error.contains("isn't a construction line"),
            "{from} -> {to}: {error}"
        );
    }
}
