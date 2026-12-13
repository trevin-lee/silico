//! The plane oracle (docs/ports/construction-planes.md, section 7.8, Planes 3): the cases of
//! tests/oracle/planes.silico (protected), each construction plane built by FreeCAD 1.1.3 as
//! a `PartDesign::Plane` by its mode (`FlatFace` on `from` for an offset or angled plane,
//! `ThreePointsPlane`, `NormalToEdge` with its `MapPathParameter`), each sketch on a plane
//! attached `FlatFace` to its datum, each attachment's offset and reversal written by hand in
//! its note from section 7.3's frame worked by hand, never read from Silico's model; each pad
//! of a sketch on a plane, and each mirror about a plane, checked against its expected
//! values, worked by hand in its note. Every method is a case, `reversed` both ways (a plane
//! and a sketch on one), a plane on a plane, and a mirror about a plane and about it reversed;
//! every profile is off-centre and asymmetric, so the centre of mass pins the frame's origin,
//! its x, and its normal's sign. That the harness refuses an attachment that moves a sketch
//! off its datum's plane, here and in FreeCAD's build; that a case with an attachment or a
//! reversal done wrong disagrees; and Silico's rebuild, compared with FreeCAD's and the
//! expected values.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use serde_json::Value;
use silico_oracle::Outcome;
use silico_oracle::features::{
    self, Attachment, Cases, FeatureCase, PartDesignFeature, Reference, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

/// The plane cases, by name, in the file's order.
const PLANES: [&str; 14] = [
    "offset_yz",
    "offset_yz_reversed",
    "plane_on_reversed_plane",
    "angle_about_x",
    "angle_about_edge",
    "three_points_reversed_sketch",
    "normal_to_edge",
    "offset_top_reversed_pad",
    "mirror_about_plane",
    "mirror_about_reversed_plane",
    "angle_about_back_edge",
    "oblique_x_on_angled_plane",
    "offset_reversed_face",
    "normal_to_circle",
];

fn cases() -> Cases {
    features::load_planes(Path::new(CASES)).unwrap().unwrap()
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

/// The attachment of the sketch on a datum in `case`'s model.
fn sketch_attachment(case: &mut FeatureCase) -> &mut Attachment {
    let mut found = case.model.iter_mut().filter_map(|f| match f {
        PartDesignFeature::SketchOnDatum { attachment, .. } => Some(attachment),
        _ => None,
    });
    let attachment = found.next().unwrap();
    assert!(found.next().is_none(), "{}", case.name);
    attachment
}

/// The attachment of the datum `id` in `case`'s model.
fn datum_attachment<'c>(case: &'c mut FeatureCase, id: &str) -> &'c mut Attachment {
    case.model
        .iter_mut()
        .find_map(|f| match f {
            PartDesignFeature::Datum(d) if d.id == id => Some(&mut d.attachment),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no datum {id}"))
}

/// `case` with its sketch's attachment changed by `spoil`.
fn spoiled(mut case: FeatureCase, spoil: impl FnOnce(&mut Attachment)) -> FeatureCase {
    spoil(sketch_attachment(&mut case));
    case
}

/// The plane file's text, as tests/oracle holds it.
fn plane_file() -> String {
    std::fs::read_to_string(Path::new(CASES).join(features::PLANES)).unwrap()
}

/// `text` loaded as the plane file of a directory of its own.
fn loaded_text(text: &str) -> Result<Option<Cases>, String> {
    let temp = tempfile::Builder::new()
        .prefix("silico-plane-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(temp.path().join(features::PLANES), text).unwrap();
    features::load_planes(temp.path())
}

/// The plane file with the feature named `name` changed by `edit`, loaded from a directory
/// of its own.
fn loaded_editing(name: &str, edit: impl FnOnce(&mut Value)) -> Result<Option<Cases>, String> {
    let mut document: Value = serde_json::from_str(&plane_file()).unwrap();
    let found = document["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == name)
        .unwrap();
    edit(found);
    loaded_text(&serde_json::to_string_pretty(&document).unwrap())
}

/// `note` with its FreeCAD attachment replaced by `attachment`.
fn reattached(note: &Value, attachment: &str) -> Value {
    let note = note.as_str().unwrap();
    let (before, _) = note.split_once(features::ATTACHED).unwrap();
    Value::String(format!("{before}{}{attachment}", features::ATTACHED))
}

#[test]
fn the_plane_file_holds_every_case_of_the_step() {
    // Every method with a pad sketched on it, `reversed` both ways (a plane, and a sketch on
    // one), a plane on a plane, and a mirror about a plane and about it reversed; an angled
    // plane off the origin, a sketch's x projected onto its plane, a plane on a face OCCT
    // holds reversed, and a plane square to a circle.
    let cases = cases();
    let names: Vec<&str> = cases.cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, PLANES);
    let datums = |case: &FeatureCase| -> Vec<(&'static str, bool)> {
        case.model
            .iter()
            .filter_map(|f| match f {
                PartDesignFeature::Datum(d) => Some((d.mode, d.attachment.reversed)),
                _ => None,
            })
            .collect()
    };
    let all: Vec<FeatureCase> = cases.cases.clone();
    assert_eq!(datums(&all[0]), [("FlatFace", false)]);
    assert_eq!(datums(&all[1]), [("FlatFace", true)]);
    assert_eq!(datums(&all[2]), [("FlatFace", true), ("FlatFace", false)]);
    assert_eq!(datums(&all[3]), [("FlatFace", false)]);
    assert_eq!(datums(&all[4]), [("FlatFace", false)]);
    assert_eq!(datums(&all[5]), [("ThreePointsPlane", false)]);
    assert_eq!(datums(&all[6]), [("NormalToEdge", true)]);
    assert_eq!(datums(&all[7]), [("FlatFace", false)]);
    assert_eq!(datums(&all[8]), [("FlatFace", false)]);
    assert_eq!(datums(&all[9]), [("FlatFace", true)]);
    assert_eq!(datums(&all[10]), [("FlatFace", false)]);
    assert_eq!(datums(&all[11]), [("FlatFace", false)]);
    assert_eq!(datums(&all[12]), [("FlatFace", false)]);
    assert_eq!(datums(&all[13]), [("NormalToEdge", true)]);
    // The plane on a plane is attached to the other's datum; the mirrors mirror about theirs.
    let on_plane = &all[2].model;
    assert!(on_plane.iter().any(|f| matches!(
        f,
        PartDesignFeature::Datum(d) if d.id == "w0000004"
            && d.support == [Reference::Datum { of: "w0000003".to_owned() }]
    )));
    for (case, plane) in [(&all[8], "w0000010"), (&all[9], "w0000011")] {
        let PartDesignFeature::Mirrored(m) = case.model.last().unwrap() else {
            panic!("{:?}", case.model.last());
        };
        assert_eq!(
            m.plane,
            Reference::Datum {
                of: plane.to_owned()
            }
        );
    }
    // The sketch on the reversed three-point plane is reversed itself.
    let mut three = all[5].clone();
    assert!(sketch_attachment(&mut three).reversed);
    // normal_to_edge's datums: a quarter along a line, and an eighth round a circle, where
    // walking it the other way would give another normal.
    for (case, at) in [(&all[6], 0.25), (&all[13], 0.125)] {
        assert!(case.model.iter().any(|f| matches!(
            f,
            PartDesignFeature::Datum(d) if d.mode == "NormalToEdge" && d.at == Some(at)
        )));
    }
    // The sketch whose stored x lies off its plane is turned a quarter about the datum's z.
    let mut oblique = all[11].clone();
    assert_eq!(sketch_attachment(&mut oblique).angle, 90.0);
}

#[test]
fn an_attachment_is_read_from_its_note_and_refused_when_malformed() {
    let note = |text: &str| Attachment::parse(&format!("By hand. FreeCAD: {text}"));
    assert_eq!(
        note("offset -6.5 0 0; axis 0 0 1; angle 180; reversed true.").unwrap(),
        Some(Attachment {
            offset: [-6.5, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            angle: 180.0,
            reversed: true,
        })
    );
    assert_eq!(Attachment::parse("No FreeCAD clause.").unwrap(), None);
    for (text, why) in [
        (
            "offset 0 0 0; axis 0 0 1; angle 0; reversed false",
            "full stop",
        ),
        (
            "offset 0 0; axis 0 0 1; angle 0; reversed false.",
            "offset takes 3 numbers, not 2",
        ),
        (
            "offset 0 0 0 0; axis 0 0 1; angle 0; reversed false.",
            "offset takes 3 numbers, not 4",
        ),
        (
            "offset 0 0 0; axis 0 0 1; angle 0 0; reversed false.",
            "angle takes 1 number, not 2",
        ),
        (
            "offset 0 0 0; axis 0 0 0; angle 0; reversed false.",
            "axis is no direction",
        ),
        (
            "offset 0 0 0; axis 0 0 1; angle 0; reversed yes.",
            "\"yes\" isn't true or false",
        ),
        (
            "offset 0 0 0; axis 0 0 1; angle 0.",
            "doesn't say if it's reversed",
        ),
        (
            "offset 0 0 0; axis 0 0 1; reversed false.",
            "doesn't give its angle",
        ),
        (
            "offset 0 0 0; axis 0 0 1; angle 0; angle 0; reversed false.",
            "gives angle twice",
        ),
        (
            "offset 0 0 0; axis 0 0 1; angle 0; reversed false; turn 3.",
            "\"turn\" isn't part of a FreeCAD attachment",
        ),
        (
            "offset 0 0 NaN; axis 0 0 1; angle 0; reversed false.",
            "isn't a finite number",
        ),
    ] {
        let refused = note(text).unwrap_err();
        assert!(refused.contains(why), "{text}: {refused}");
    }
    // In the plane: no move along z, and a turn about z or none.
    let at = |offset: [f64; 3], axis: [f64; 3], angle: f64| Attachment {
        offset,
        axis,
        angle,
        reversed: false,
    };
    assert!(at([3.0, -4.0, 0.0], [0.0, 0.0, -1.0], 90.0).in_plane());
    assert!(at([0.0; 3], [1.0, 0.0, 0.0], 0.0).in_plane());
    // A whole turn about another axis isn't none in FreeCAD's arithmetic.
    assert!(!at([0.0; 3], [1.0, 0.0, 0.0], 360.0).in_plane());
    assert!(!at([0.0, 0.0, 1e-9], [0.0, 0.0, 1.0], 0.0).in_plane());
    assert!(!at([0.0; 3], [1.0, 0.0, 0.0], 30.0).in_plane());
    assert!(!at([0.0; 3], [0.0, 1e-9, 1.0], 30.0).in_plane());
}

#[test]
fn a_plane_or_a_sketch_on_one_whose_note_says_no_attachment_is_refused_never_skipped() {
    for name in ["offset_yz_plane", "offset_yz_profile"] {
        let refused = loaded_editing(name, |f| {
            let note = f["note"].as_str().unwrap();
            let (before, _) = note.split_once(features::ATTACHED).unwrap();
            f["note"] = Value::String(before.to_owned());
        })
        .unwrap_err();
        assert!(
            refused.contains("doesn't say how FreeCAD attaches it"),
            "{name}: {refused}"
        );
    }
}

#[test]
fn a_sketch_attached_off_its_datums_plane_is_refused_never_skipped() {
    // Moved along the datum's normal, or turned about an axis in its plane: either leaves the
    // plane, so the sketch landing on Silico's frame would no longer show the planes are one.
    for attachment in [
        "offset 0 0 1; axis 0 0 1; angle 180; reversed false.",
        "offset 0 0 0; axis 1 0 0; angle 180; reversed false.",
    ] {
        let refused = loaded_editing("plane_on_reversed_plane_profile", |f| {
            f["note"] = reattached(&f["note"], attachment);
        })
        .unwrap_err();
        assert!(
            refused.contains("s0000004's FreeCAD attachment moves it off its datum's plane"),
            "{attachment}: {refused}"
        );
    }
}

#[test]
fn freecad_refuses_a_sketch_its_attachment_moves_off_the_datums_plane() {
    // The harness's own check in FreeCAD's build, past the note's: a sketch on the offset yz
    // plane moved 1 along the datum's normal fails, naming why.
    let described = features::described(&cases()).unwrap();
    let off = spoiled(case(&described, "offset_yz"), |a| {
        a.offset = [0.0, 0.0, 1.0]
    });
    let theirs = features::freecad(&[off]).unwrap();
    match &theirs[0] {
        Outcome::Failed(why) => assert!(why.contains("off its datum's plane"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_plane_on_a_solid_off_its_cases_chain_is_refused() {
    // The plane the pad on b0000004 is sketched on put on another case's box: FreeCAD would
    // have to build that box in the pad's body, and fuse the pad into it.
    let refused = loaded_editing("offset_top_plane", |f| {
        f["method"]["from"] = Value::String("b0000003.box.Face6".to_owned());
    })
    .unwrap_err();
    assert!(
        refused.contains("w0000009 is on b0000003's solid, which isn't in p0000009's chain"),
        "{refused}"
    );
}

#[test]
fn freecad_builds_every_plane_case_to_its_expected_values() {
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
fn every_plane_case_matches_freecad() {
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
fn the_harness_catches_an_attachment_or_a_reversal_done_wrong() {
    // Each hand-written choice done wrong on a case FreeCAD builds to its expected values:
    // the expected values say so, as M6.4's harness showed of `Reversed`.
    let described = features::described(&cases()).unwrap();
    let mut flipped_datum = case(&described, "normal_to_edge");
    datum_attachment(&mut flipped_datum, "w0000008").reversed = false;
    let mut unmoved_datum = case(&described, "plane_on_reversed_plane");
    datum_attachment(&mut unmoved_datum, "w0000003").offset = [0.0, 0.0, 20.0];
    let wrong = [
        // Not turned: FreeCAD's x, -X, for Silico's +X, so the rectangle lands at x -8 to -2.
        spoiled(case(&described, "plane_on_reversed_plane"), |a| {
            a.angle = 0.0
        }),
        // Not reversed: the sketch on the three-point plane padded down into the box.
        spoiled(case(&described, "three_points_reversed_sketch"), |a| {
            a.reversed = false;
        }),
        // Not moved: the rectangle 10 above where Silico's frame puts it.
        spoiled(case(&described, "angle_about_edge"), |a| {
            a.offset = [0.0; 3]
        }),
        // The datum square to the edge not reversed: its x -Y, its normal -X.
        flipped_datum,
        // The reversed datum moved +20 along its reversed normal: the plane z = -20.
        unmoved_datum,
    ];
    let theirs = features::freecad(&wrong).unwrap();
    for (case, outcome) in wrong.iter().zip(&theirs) {
        assert!(
            !against_expected(case, outcome).is_empty(),
            "{} built wrong passes: {outcome:?}",
            case.name
        );
    }
    // By hand: turned the other way about z, the 6 x 3 rectangle from (2, 1) lands at x -8 to
    // -2 and y 1 to 4, its pad's centre (-5, 2.5, 7.5).
    let Outcome::Built(unturned) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!((unturned.volume - 90.0).abs() < 1e-9, "{unturned:?}");
    for (got, want) in unturned.center.unwrap().iter().zip([-5.0, 2.5, 7.5]) {
        assert!((got - want).abs() < 1e-9, "{unturned:?}");
    }
}

#[test]
fn a_datums_support_left_undescribed_is_refused_before_freecad_runs() {
    // A datum's support is found in FreeCAD's build by its geometry, as Silico's rebuild
    // describes it; one not yet described (a case as loaded, before `described`) is refused
    // by name before FreeCAD is asked, as a pattern's reference is.
    let cases = cases();
    let case = cases
        .cases
        .iter()
        .find(|c| c.name == "angle_about_edge")
        .unwrap();
    let refused = features::freecad(std::slice::from_ref(case)).unwrap_err();
    assert_eq!(
        refused,
        "angle_about_edge's reference b0000001.box.Face6 isn't described: FreeCAD finds it by its geometry as Silico's rebuild describes it (`describe`)"
    );
}
