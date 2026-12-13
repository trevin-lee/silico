//! Hostile and degenerate inputs to the plane oracle (docs/ports/construction-planes.md,
//! section 7.8): attachment notes, `in_plane`, the chain's planes, and FreeCAD's build.
//! Tests marked "Broke before its fix" each failed before the harness was fixed. Needs the
//! FreeCAD oracle (`pixi install -e oracle`) and the workers built, as plane_oracle.rs does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use serde_json::Value;
use silico_oracle::Outcome;
use silico_oracle::features::{
    self, Attachment, Cases, FeatureCase, PartDesignFeature, Reference, against_expected,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn cases() -> Cases {
    features::load_planes(Path::new(CASES)).unwrap().unwrap()
}

fn plane_file() -> String {
    std::fs::read_to_string(Path::new(CASES).join(features::PLANES)).unwrap()
}

fn loaded_text(text: &str) -> Result<Option<Cases>, String> {
    let temp = tempfile::Builder::new()
        .prefix("silico-adversarial-plane-oracle-")
        .tempdir()
        .unwrap();
    std::fs::write(temp.path().join(features::PLANES), text).unwrap();
    features::load_planes(temp.path())
}

/// The plane file as JSON, changed by `edit`, loaded from a directory of its own.
fn loaded_document(edit: impl FnOnce(&mut Value)) -> Result<Option<Cases>, String> {
    let mut document: Value = serde_json::from_str(&plane_file()).unwrap();
    edit(&mut document);
    loaded_text(&serde_json::to_string_pretty(&document).unwrap())
}

fn feature<'d>(document: &'d mut Value, name: &str) -> &'d mut Value {
    document["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["name"] == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
}

fn case(cases: &[FeatureCase], name: &str) -> FeatureCase {
    cases
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no case {name}"))
        .clone()
}

fn sketch_attachment(case: &mut FeatureCase) -> &mut Attachment {
    let mut found = case.model.iter_mut().filter_map(|f| match f {
        PartDesignFeature::SketchOnDatum { attachment, .. } => Some(attachment),
        _ => None,
    });
    let attachment = found.next().unwrap();
    assert!(found.next().is_none(), "{}", case.name);
    attachment
}

fn datum_attachment<'c>(case: &'c mut FeatureCase, id: &str) -> &'c mut Attachment {
    case.model
        .iter_mut()
        .find_map(|f| match f {
            PartDesignFeature::Datum(d) if d.id == id => Some(&mut d.attachment),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no datum {id}"))
}

fn note(text: &str) -> Result<Option<Attachment>, String> {
    Attachment::parse(&format!("By hand. FreeCAD: {text}"))
}

fn at(axis: [f64; 3], angle: f64) -> Attachment {
    Attachment {
        offset: [0.0; 3],
        axis,
        angle,
        reversed: false,
    }
}

// ---- Attachment::parse ----

#[test]
fn two_freecad_clauses_in_one_note_are_refused() {
    // The second clause would otherwise be read into the first's last value, or ignored.
    let refused = Attachment::parse(
        "FreeCAD: offset 0 0 0; axis 0 0 1; angle 0; reversed false. \
         FreeCAD: offset 0 0 5; axis 0 0 1; angle 0; reversed false.",
    )
    .unwrap_err();
    assert!(refused.contains("twice"), "{refused}");
}

#[test]
fn an_attachment_clause_followed_by_more_prose_is_refused() {
    // Mid-note: the clause must end the note, or its last value takes the prose with it.
    let refused =
        note("offset 0 0 0; axis 0 0 1; angle 0; reversed false. Then more.").unwrap_err();
    assert!(refused.contains("isn't true or false"), "{refused}");
    let refused =
        note("offset 0 0 0; axis 0 0 1; reversed false; angle 0. Then more.").unwrap_err();
    assert!(refused.contains("isn't a finite number"), "{refused}");
}

#[test]
fn non_finite_or_overflowing_attachment_numbers_are_refused() {
    for text in [
        "offset 0 0 0; axis 0 0 1; angle NaN; reversed false.",
        "offset 0 0 0; axis 0 0 1; angle inf; reversed false.",
        "offset 0 0 0; axis 0 0 1; angle -inf; reversed false.",
        "offset 0 0 0; axis 0 0 1; angle 1e309; reversed false.",
        "offset 0 0 0; axis 0 0 infinity; angle 0; reversed false.",
        "offset 0  0 0; axis 0 0 1; angle 0; reversed false.",
        "offset 0 0 0; axis 0 0 1; angle ; reversed false.",
    ] {
        assert!(note(text).is_err(), "{text}: {:?}", note(text));
    }
}

#[test]
fn a_negative_zero_angle_and_offset_stay_in_plane() {
    let a = note("offset 0 0 -0; axis 1 0 0; angle -0; reversed false.")
        .unwrap()
        .unwrap();
    assert!(a.in_plane(), "{a:?}");
    // A whole turn the other way about an axis in the plane is refused: only no turn is
    // none, since FreeCAD's own reduction by 2π can leave a whole turn a tilt.
    assert!(!at([1.0, 0.0, 0.0], -360.0).in_plane());
    // About -z by a turn and a hair: still about z, so in the plane.
    assert!(at([0.0, 0.0, -1.0], 360.000_000_1).in_plane());
    // About x by a turn and a hair: off it.
    assert!(!at([1.0, 0.0, 0.0], 360.000_000_1).in_plane());
}

#[test]
fn an_axis_freecad_cannot_normalize_is_refused() {
    // Broke before its fix: FreeCAD's Rotation::setValue (src/Base/Rotation.cpp:250) normalizes the axis by
    // its Length, sqrt(x² + y² + z²): for (1e-320, 0, 0) the square underflows to 0, for
    // (1e200, 0, 0) it overflows to inf and the axis divides to (0, 0, 0). Either way l < 0.5,
    // and FreeCAD keeps its default axis, +z, without a word. The note says "turn 30 about x"
    // and FreeCAD's datum turns 30 about z. Parse accepted both, its only check `axis == 0`;
    // it now refuses an axis whose length squared isn't a normal number.
    for text in [
        "offset 0 0 0; axis 1e-320 0 0; angle 30; reversed false.",
        "offset 0 0 0; axis 1e200 0 0; angle 30; reversed false.",
    ] {
        assert!(
            note(text).is_err(),
            "{text}: parsed as {:?}, which FreeCAD turns about z",
            note(text)
        );
    }
}

// ---- in_plane ----

#[test]
fn a_whole_number_of_turns_freecad_cannot_make_exactly_is_not_in_plane() {
    // Broke before its fix: in_plane took `angle % 360 == 0` about any axis as no turn. 360 * 7e11 degrees
    // is a whole number of turns exactly in f64, but FreeCAD turns degrees into radians
    // (RotationPyImp.cpp:88, toRadians, times pi/180) and reduces them by its own 2 pi
    // (Rotation.cpp:257): 4.4e12 rad leaves about 1e-3 rad, so the sketch is tilted about x
    // by that much. FreeCAD's own check
    // (oracle.py, on_datum) catches it; the Rust one, which claims to refuse anything that
    // leaves the plane, didn't. It now takes no turn about any axis but z as none.
    let turns = 360.0 * 7e11;
    assert_eq!(turns % 360.0, 0.0);
    // FreeCAD's arithmetic, Rotation::setValue's reduction into [0, 2 pi).
    let radians = turns * (std::f64::consts::PI / 180.0);
    let tau = 2.0 * std::f64::consts::PI;
    let reduced = radians - (radians / tau).floor() * tau;
    let tilt = reduced.min(tau - reduced);
    assert!(tilt > 1e-6, "FreeCAD's turn is {tilt} rad off whole");
    assert!(
        !at([1.0, 0.0, 0.0], turns).in_plane(),
        "a turn FreeCAD makes {tilt} rad about x is taken as in the plane"
    );
}

#[test]
fn freecad_refuses_a_sketch_turned_a_huge_whole_number_of_turns_about_x() {
    // The Python check backs up the Rust one above: the case fails, never passes.
    let described = features::described(&cases()).unwrap();
    let mut off = case(&described, "offset_yz");
    *sketch_attachment(&mut off) = at([1.0, 0.0, 0.0], 360.0 * 7e11);
    let theirs = features::freecad(&[off]).unwrap();
    match &theirs[0] {
        Outcome::Failed(why) => assert!(why.contains("off its datum's plane"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_datum_turned_about_an_axis_freecad_cannot_normalize_disagrees() {
    // What FreeCAD does with the axis an_axis_freecad_cannot_normalize_is_refused takes: a
    // turn about z, not x. The expected values catch it here, since the profile is
    // asymmetric, so the break is loud.
    let described = features::described(&cases()).unwrap();
    let mut wrong = case(&described, "angle_about_x");
    datum_attachment(&mut wrong, "w0000005").axis = [1e-320, 0.0, 0.0];
    let theirs = features::freecad(std::slice::from_ref(&wrong)).unwrap();
    assert!(
        !against_expected(&wrong, &theirs[0]).is_empty(),
        "{:?}",
        theirs[0]
    );
}

// ---- chain() ----

#[test]
fn a_plane_on_a_plane_on_a_solid_off_the_chain_is_refused() {
    // w0000009 put on w0000006, the angled plane on b0000001's top: b0000001 isn't in
    // p0000009's chain, which is on b0000004.
    let refused = loaded_document(|d| {
        feature(d, "offset_top_plane")["method"]["from"] = Value::String("w0000006".to_owned());
    })
    .unwrap_err();
    assert!(
        refused.contains("w0000006 is on b0000001's solid, which isn't in p0000009's chain"),
        "{refused}"
    );
}

#[test]
fn three_points_on_a_solid_off_the_chain_are_refused() {
    // Two of b0000002's corners and one of b0000001's, the same point in space.
    let refused = loaded_document(|d| {
        feature(d, "three_points_plane")["method"]["points"][2] =
            Value::String("b0000001.box.Vertex3".to_owned());
    })
    .unwrap_err();
    assert!(
        refused.contains("w0000007 is on b0000001's solid, which isn't in p0000007's chain"),
        "{refused}"
    );
}

#[test]
fn a_normal_to_edge_plane_on_a_solid_off_the_chain_is_refused() {
    let refused = loaded_document(|d| {
        feature(d, "normal_to_edge_plane")["method"]["edge"] =
            Value::String("b0000002.box.Edge10".to_owned());
    })
    .unwrap_err();
    assert!(
        refused.contains("w0000008 is on b0000002's solid, which isn't in p0000008's chain"),
        "{refused}"
    );
}

#[test]
fn a_mirror_of_a_pad_sketched_on_a_plane_builds_both_datums_first() {
    // The mirror's base the pad on w0000001, its own plane w0000010: both datums are in its
    // body, each before what uses it, the sketch on its datum.
    let cases = loaded_document(|d| {
        feature(d, "mirror_about_plane")["base"] = Value::String("p0000002".to_owned());
        let features = d["features"].as_array_mut().unwrap();
        features.retain(|f| f["name"] != "mirror_box");
    })
    .unwrap()
    .unwrap();
    let mirror = case(&cases.cases, "mirror_about_plane");
    let kinds: Vec<String> = mirror
        .model
        .iter()
        .map(|f| match f {
            PartDesignFeature::Datum(d) => format!("datum {}", d.id),
            PartDesignFeature::SketchOnDatum { id, datum, .. } => format!("sketch {id} on {datum}"),
            PartDesignFeature::Mirrored(m) => format!("mirrored about {:?}", m.plane),
            other => format!("{other:?}")
                .split(['(', ' '])
                .next()
                .unwrap()
                .to_owned(),
        })
        .collect();
    assert_eq!(kinds.len(), 5, "{kinds:?}");
    assert_eq!(kinds[0], "datum w0000001", "{kinds:?}");
    assert_eq!(kinds[1], "sketch s0000002 on w0000001", "{kinds:?}");
    assert_eq!(kinds[3], "datum w0000010", "{kinds:?}");
    let PartDesignFeature::Mirrored(m) = mirror.model.last().unwrap() else {
        panic!("{kinds:?}");
    };
    assert_eq!(
        m.plane,
        Reference::Datum {
            of: "w0000010".to_owned()
        }
    );
}

#[test]
fn a_plane_suppressed_under_a_case_it_carries_is_refused_by_the_gate() {
    // w0000003 suppressed alone: the gate refuses w0000004, s0000004, and p0000004 standing
    // on it, so no case reaches FreeCAD with a datum Silico didn't build.
    let refused = loaded_document(|d| {
        feature(d, "reversed_xy_plane")["suppressed"] = Value::Bool(true);
    })
    .unwrap_err();
    assert!(
        refused.contains("w0000004 isn't suppressed, but its method.from w0000003 is suppressed"),
        "{refused}"
    );
}

#[test]
fn a_case_suppressed_with_its_planes_is_never_passed() {
    // w0000003 suppressed with everything on it, the case p0000004 too: Silico builds none
    // of them, so FreeCAD's build of the case (which the harness asks for whatever
    // `suppressed` says) must never be called agreement.
    let loaded = loaded_document(|d| {
        for name in [
            "reversed_xy_plane",
            "plane_on_reversed_plane_plane",
            "plane_on_reversed_plane_profile",
            "plane_on_reversed_plane",
        ] {
            feature(d, name)["suppressed"] = Value::Bool(true);
        }
    });
    let Ok(Some(cases)) = loaded else {
        return; // refused at load: fine.
    };
    // Today the load takes it and the run stops, the whole batch with it: "the rebuild has
    // no solid for p0000004". Loud, so it holds; a refusal at load would be better.
    let Ok(differ) = features::run(&cases) else {
        return;
    };
    let differ: Vec<String> = differ.iter().map(ToString::to_string).collect();
    assert!(
        differ.iter().any(|d| d.contains("plane_on_reversed_plane")),
        "a suppressed case passed: {differ:?}"
    );
}

// ---- What a case must say ----

#[test]
fn a_plane_case_must_give_its_centre() {
    // Broke before its fix: a plane case's frame (its origin, x, and normal's sign) is pinned only by its
    // centre of mass and box; with neither, a sketch turned the wrong way or a datum
    // reversed builds a solid of the same volume, area, and counts, and passes. FreeCAD's
    // build of plane_on_reversed_plane with its sketch unturned (plane_oracle.rs's
    // the_harness_catches_an_attachment_or_a_reversal_done_wrong) is volume 90, area 126,
    // 6/12/8, all as expected; only its centre (-5, 2.5, 7.5) and box differ. Run against
    // FreeCAD with `expected.center` and `expected.bounds` set to None, against_expected
    // calls that build right. The harness took such a case without a word; it now refuses
    // a plane case (a pad of a sketch on a plane, or a mirror about one) whose note doesn't
    // give its centre.
    // Its box kept: the refusal is for the centre, which the box doesn't stand in for.
    let refused = loaded_document(|d| {
        let f = feature(d, "plane_on_reversed_plane");
        let note = f["note"].as_str().unwrap();
        let (before, _) = note.split_once("Expected: ").unwrap();
        f["note"] = Value::String(format!(
            "{before}Expected: volume 90; area 126; faces 6; edges 12; vertices 8; box 2 -4 5 8 -1 10."
        ));
    })
    .unwrap_err();
    assert!(
        refused.contains("p0000004 (plane_on_reversed_plane) is built on a construction plane, but its note doesn't give its center"),
        "{refused}"
    );
    // And a mirror about a plane, whose copy's side only its centre and box pin.
    let refused = loaded_document(|d| {
        let f = feature(d, "mirror_about_plane");
        let note = f["note"].as_str().unwrap();
        let (before, _) = note.split_once("Expected: ").unwrap();
        f["note"] = Value::String(format!(
            "{before}Expected: volume 6000; area 2200; box 0 0 0 30 20 10."
        ));
    })
    .unwrap_err();
    assert!(
        refused.contains("m0000001 (mirror_about_plane) is built on a construction plane, but its note doesn't give its center"),
        "{refused}"
    );
}
