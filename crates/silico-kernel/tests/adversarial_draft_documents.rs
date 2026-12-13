//! Break-it for M6.16's draft on the real kernel, through the document (docs/ports/draft.md,
//! section 7): a neutral face past the kilometre the kernel's request takes; a draft of a
//! draft (the angle is from the pull, not added, and the same angle again changes nothing);
//! a face whose coplanar neighbour across a fuse's seam OCCT may or may not draft with it;
//! and a hole's round wall, an inward cylinder with a seam, drafted about the plate's top.
//! Each value by hand (t = tan of the angle).

use super::close::assert_close;
use super::drafts::{block, draft, sides};
use super::holes::{NONE, at, hole, through};
use super::pattern_docs::{self, down, map, summary, with};
use super::sweeps::{pad, rectangle};

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::command::draft::{FaceState, read};
use silico_core::document::FeatureId;
use silico_core::fake::FakeSketches;
use silico_core::kernel::{ElementKind, Surface};
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn built(features: &[String]) -> Arc<Model> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    let engine = Recompute::new(pool).with_sketches(FakeSketches::new());
    pattern_docs::published(&engine, features, HANG)
}

fn tan(degrees: f64) -> f64 {
    libm::tan(degrees.to_radians())
}

fn refs(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

/// A box primitive `id` at `position`, `size` a side.
fn cube(id: &str, position: [f64; 3], size: f64) -> String {
    let [x, y, z] = position;
    format!(
        r#"{{"id": "{id}", "type": "box", "v": 1, "name": "Box", "position": [{x}, {y}, {z}], "length": {size}, "width": {size}, "height": {size}}}"#
    )
}

/// The name of each face of `feature`'s solid that `keep` takes, by its description.
fn faces_where(
    model: &Model,
    feature: &str,
    keep: impl Fn(&silico_core::kernel::FaceDescription) -> bool,
) -> Vec<String> {
    let description = model.description(&id(feature)).unwrap();
    let map = map(model, feature);
    description
        .faces
        .iter()
        .enumerate()
        .filter(|(_, face)| keep(face))
        .map(|(i, _)| {
            map.iter()
                .find(|(element, _)| {
                    element.kind == ElementKind::Face && element.index as usize == i + 1
                })
                .and_then(|(_, names)| names.first().map(ToString::to_string))
                .unwrap_or_else(|| panic!("{feature}'s Face{} has no name", i + 1))
        })
        .collect()
}

#[test]
fn a_neutral_face_past_a_kilometre_is_refused_naming_neutral() {
    // Found by break-it, and fixed: the gate bounds a box's placement to a kilometre, not its far faces: a 10 mm
    // box placed at z = 999,995 has its top at 1,000,005. Its four sides drafted 5° about
    // that top (section 2's B, pulled +Z: the top stays 10, the bottom grows) is
    // 1,185.1830153792514 by hand, ∫₀¹⁰ (10 + 2zt)² dz. The step sends the top's plane
    // point, past 1e6 mm, which the kernel request's own check refuses, and the step hands
    // that refusal back unworded: `invalid_input`, parameter `point` (no field of a draft),
    // "give the draft a valid point". Now refused as the draft's, naming `neutral`.
    let model = built(&[
        cube("b0000001", [0.0, 0.0, 999_995.0], 10.0),
        draft(
            "d0000001",
            "b0000001",
            &[
                "b0000001.box.Face1",
                "b0000001.box.Face2",
                "b0000001.box.Face3",
                "b0000001.box.Face4",
            ],
            "5",
            "b0000001.box.Face6",
            false,
        ),
    ]);
    // Refused naming `neutral` and the face (section 7.12): the kernel takes no plane
    // through a point past a kilometre.
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("d0000001")) else {
        panic!("{:?}", model.outcome(&id("d0000001")));
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("d0000001"));
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(error.elements(), ["b0000001.box.Face6"]);
    assert!(
        error
            .message()
            .starts_with(r#"neutral, "b0000001.box.Face6", lies past a kilometre from the origin"#),
        "{error:?}"
    );
}

#[test]
fn the_read_of_a_draft_whose_neutral_face_lies_past_a_kilometre_gives_no_neutral_plane() {
    // Found by review: the read resolved the neutral face again by its own copy of the step's
    // rules, which lacked the kilometre's, and gave a plane the step refused and never sent.
    // Both now resolve it by one function: the read gives none, and the step's refusal as
    // its one problem.
    let model = built(&[
        cube("b0000001", [0.0, 0.0, 999_995.0], 10.0),
        draft(
            "d0000001",
            "b0000001",
            &[
                "b0000001.box.Face1",
                "b0000001.box.Face2",
                "b0000001.box.Face3",
                "b0000001.box.Face4",
            ],
            "5",
            "b0000001.box.Face6",
            false,
        ),
    ]);
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("d0000001")) else {
        panic!("{:?}", model.outcome(&id("d0000001")));
    };
    let read = read(&model, &id("d0000001")).unwrap();
    assert_eq!(read.neutral, None, "{read:#?}");
    assert_eq!(read.problems, std::slice::from_ref(error), "{read:#?}");
    assert_eq!(read.problems_total, 1);
    // Its faces are read all the same, each with no state, since it didn't build.
    assert_eq!(read.faces.len(), 4, "{read:#?}");
    assert!(
        read.faces.iter().all(|face| face.state.is_none()),
        "{read:#?}"
    );
}

#[test]
fn a_drafted_solid_drafted_again_ends_at_the_new_angle_and_at_its_own_angle_changes_nothing() {
    // Decision 3: the angle is from the pull. The cube's sides drafted 5° about xy, then
    // drafted again by a second draft, by the same names (a draft renames nothing), at 10°:
    // each side turns about the same line on xy, so the solid is the 10° draft's,
    // ∫₀¹⁰ (10 − 2z tan 10°)² dz. The same sides again at 5° are each already 5° off the
    // pull: nothing drafted, refused naming them.
    let four = sides();
    let first = with(
        block(10.0, "10"),
        &[draft(
            "d0000001",
            "p0000001",
            &refs(&four),
            "5",
            "xy",
            false,
        )],
    );
    let t = tan(10.0);
    let model = built(&with(
        first.clone(),
        &[draft(
            "d0000002",
            "d0000001",
            &refs(&four),
            "10",
            "xy",
            false,
        )],
    ));
    assert_close(
        "d0000002",
        summary(&model, "d0000002").volume,
        1000.0 - 2000.0 * t + 4000.0 * t * t / 3.0,
        1e-9,
    );
    let drafted = read(&model, &id("d0000002")).unwrap();
    assert!(drafted.problems.is_empty(), "{:?}", drafted.problems);
    let mut names: Vec<(String, Option<FaceState>)> = drafted
        .faces
        .iter()
        .map(|f| (f.name.as_str().to_owned(), f.state))
        .collect();
    names.sort();
    let mut want: Vec<(String, Option<FaceState>)> = four
        .iter()
        .map(|n| (n.clone(), Some(FaceState::Named)))
        .collect();
    want.sort();
    assert_eq!(names, want);
    // Again at 5°: unchanged, refused.
    let model = built(&with(
        first,
        &[draft(
            "d0000002",
            "d0000001",
            &refs(&four),
            "5",
            "xy",
            false,
        )],
    ));
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("d0000002")) else {
        panic!("{:?}", model.outcome(&id("d0000002")));
    };
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("angle"));
    assert!(
        error.message().starts_with("the draft changes nothing"),
        "{error:?}"
    );
    assert_eq!(error.elements().len(), 4, "{error:?}");
}

/// What's wrong with draft `d0000001` of `model`, listing `listed`, if anything: it should
/// be built to `volume` (by hand), or refused in the draft's words: `kernel_failed` or
/// `invalid_result`, at `faces.N` or `angle`, naming a listed face, its message more than
/// OCCT's "Draft failed".
fn drafted_or_worded(what: &str, model: &Model, listed: &[String], volume: f64) -> Option<String> {
    match model.outcome(&id("d0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let got = built.summary().unwrap().volume;
            ((got - volume).abs() > 1e-9 * volume)
                .then(|| format!("{what}: built {got}, by hand {volume}"))
        }
        Some(FeatureOutcome::Failed(error)) => {
            let worded = error.feature() == Some("d0000001")
                && matches!(
                    error.code(),
                    ErrorCode::KernelFailed | ErrorCode::InvalidResult
                )
                && error
                    .parameter()
                    .is_some_and(|p| p.starts_with("faces") || p == "angle")
                && error.elements().iter().any(|e| listed.contains(e))
                && error.message() != "Draft failed";
            (!worded).then(|| format!("{what}: {error:?}"))
        }
        other => Some(format!("{what}: {other:?}")),
    }
}

/// What's wrong with draft `d0000001` of `model`, listing `listed`, if anything: it should
/// be refused at the seam between two faces of `front` (its faces in one plane), in the
/// draft's words (docs/ports/draft.md, section 7.12): the seam's edge and the two faces
/// named, the first listed of them its field, and OCCT's own refusal its cause.
fn refused_at_seam(
    what: &str,
    model: &Model,
    listed: &[String],
    front: &[String],
) -> Option<String> {
    let Some(FeatureOutcome::Failed(error)) = model.outcome(&id("d0000001")) else {
        return Some(format!("{what}: {:?}", model.outcome(&id("d0000001"))));
    };
    let [edge, a, b] = error.elements() else {
        return Some(format!("{what}: {error:?}"));
    };
    let message = format!(
        "the draft can't draft across {edge}: it joins {a} and {b}, two faces in one plane, as a fuse or a pad flush with a face leaves them, and OCCT's draft can't turn faces across such an edge at any angle"
    );
    let place = listed
        .iter()
        .position(|f| f == a)
        .or_else(|| listed.iter().position(|f| f == b))
        .map(|i| format!("faces.{i}"));
    let right = error.code() == ErrorCode::KernelFailed
        && error.message() == message
        && front.contains(a)
        && front.contains(b)
        && place.is_some()
        && error.parameter() == place.as_deref()
        && error
            .cause()
            .is_some_and(|c| c.starts_with("OCCT couldn't build the draft"))
        && error.suggestion()
            == Some(
                "draft each solid before they're joined flush, or make the flush faces one: sketch the whole outline and pad it once",
            );
    (!right).then(|| format!("{what}: {error:?}"))
}

/// Two 10 mm cubes side by side, x 0 to 20, fused as `f0000001`, and its faces at y = 0
/// (the front, two coplanar faces where the fuse keeps the seam): those of the first cube,
/// and all.
fn fused_cubes() -> (Vec<String>, Vec<String>, Vec<String>) {
    let features = vec![
        cube("b0000001", [0.0, 0.0, 0.0], 10.0),
        cube("b0000002", [10.0, 0.0, 0.0], 10.0),
        r#"{"id": "f0000001", "type": "fuse", "v": 1, "name": "Both", "base": "b0000001", "tool": "b0000002"}"#.to_owned(),
    ];
    let probe = built(&features);
    let front = |face: &silico_core::kernel::FaceDescription| matches!(face.surface, Surface::Plane { normal, .. } if normal[1] < -0.5);
    let first = faces_where(&probe, "f0000001", |face| {
        front(face) && face.centroid[0] < 10.0
    });
    let all = faces_where(&probe, "f0000001", front);
    (features, first, all)
}

#[test]
fn a_face_with_a_coplanar_neighbour_across_a_fuses_seam_is_drafted_whole_or_refused_naming_it() {
    // Found by break-it, and fixed: two cubes fused side by side keep their fronts as two coplanar faces (the fuse
    // isn't refined, as FreeCAD's isn't). Drafting one about xy, at 5° or 1°, either sense,
    // OCCT throws (Standard_OutOfRange: NCollection_Sequence::Value), and the draft's step
    // hands the kernel's refusal back unworded: "Draft failed", no element, no parameter,
    // and the suggestion "make the angle smaller", which no angle helps. Expected: drafted
    // with its neighbour (2,000 − 1,000t, the 20 × 10 front leaning in by zt), or refused
    // naming the face listed and its field, as section 7.4 words every refusal.
    let (features, first, all) = fused_cubes();
    assert_eq!(first.len(), 1);
    let mut wrong = Vec::new();
    for (angle, reversed) in [("5", false), ("1", false), ("5", true)] {
        let t = tan(angle.parse().unwrap());
        let mut features = features.clone();
        features.push(draft(
            "d0000001",
            "f0000001",
            &refs(&first),
            angle,
            "xy",
            reversed,
        ));
        let model = built(&features);
        let lean = if reversed { -t } else { t };
        wrong.extend(drafted_or_worded(
            &format!("one front face, {angle}°, reversed {reversed}"),
            &model,
            &first,
            2000.0 - 1000.0 * lean,
        ));
        wrong.extend(refused_at_seam(
            &format!("one front face, {angle}°, reversed {reversed}"),
            &model,
            &first,
            &all,
        ));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_coplanar_face_of_a_fused_front_listed_is_drafted_as_one_or_refused_naming_them() {
    // Found by break-it, and fixed: the same front, both its faces listed. Both turn about the same line on xy to
    // the same plane, so the solid is the 20 × 10 × 10 block's with its front drafted:
    // 2,000 − 1,000t. OCCT's `Build` stops (EdgeRecomputation) at the seam's edge between
    // them, and the draft is refused at `angle`, "where faces meet before their ends",
    // "make the angle smaller": no angle helps (the seam joins two faces of one plane), and
    // no listed face is named.
    let (features, _, all) = fused_cubes();
    assert_eq!(all.len(), 2, "{all:?}");
    let mut wrong = Vec::new();
    for angle in ["5", "1"] {
        let mut features = features.clone();
        features.push(draft(
            "d0000001",
            "f0000001",
            &refs(&all),
            angle,
            "xy",
            false,
        ));
        let model = built(&features);
        let t = tan(angle.parse().unwrap());
        wrong.extend(drafted_or_worded(
            &format!("both front faces, {angle}°"),
            &model,
            &all,
            2000.0 - 1000.0 * t,
        ));
        wrong.extend(refused_at_seam(
            &format!("both front faces, {angle}°"),
            &model,
            &all,
            &all,
        ));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_boss_padded_flush_with_a_plates_side_drafted_with_it_is_by_hand_or_refused_naming_them() {
    // Found by break-it, and fixed: the common way to the same seam: a 20 × 20 plate 5 thick, and a 20 × 5 boss
    // padded onto it, 15 tall, flush with its front (y = 0): Silico's pad doesn't refine, so
    // the front is the plate's and the boss's faces, coplanar. Every face of the front
    // listed, 5° about xy: the front (20 wide, 15 tall) leans in by zt, losing
    // 20 ∫₀¹⁵ zt dz = 2,250t of 3,000: 2,803.150507066671. Refused instead at `angle`
    // (EdgeRecomputation at the plate's top front edge, "make the angle smaller"), as is
    // listing one. FreeCAD 1.1.3 with `Refine` false fails too (an empty "Draft:"); with its
    // default, `RefineModel` true since e490531510 (#14406), the front is one face and the
    // draft builds 2,803.150507066671, by hand's value.
    let features = vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 20.0, 20.0),
        pad("p0000001", None, "s0000001", &super::pattern_docs::up("5")),
        rectangle("s0000002", "xy", [0.0, 0.0], 20.0, 5.0),
        pad(
            "p0000002",
            Some("p0000001"),
            "s0000002",
            &super::pattern_docs::up("15"),
        ),
    ];
    let probe = built(&features);
    assert_close("p0000002", summary(&probe, "p0000002").volume, 3000.0, 1e-9);
    let front = faces_where(
        &probe,
        "p0000002",
        |face| matches!(face.surface, Surface::Plane { normal, .. } if normal[1] < -0.5),
    );
    let mut wrong = Vec::new();
    for listed in [front.clone(), front[..1].to_vec()] {
        let mut features = features.clone();
        features.push(draft(
            "d0000001",
            "p0000002",
            &refs(&listed),
            "5",
            "xy",
            false,
        ));
        let model = built(&features);
        wrong.extend(drafted_or_worded(
            &format!("the flush front, listing {listed:?}"),
            &model,
            &listed,
            3000.0 - 2250.0 * tan(5.0),
        ));
        wrong.extend(refused_at_seam(
            &format!("the flush front, listing {listed:?}"),
            &model,
            &listed,
            &front,
        ));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_holes_round_wall_drafted_about_the_plates_top_narrows_away_from_the_pull() {
    // A 40 × 40 plate 10 thick under xy, a ⌀6 hole through it at the origin; its wall (an
    // inward cylinder with a seam) drafted 5° about xy, the plate's top, pulled +Z. As K's
    // square hole, a hole widens along the pull: its radius at height z ≤ 0 is 3 + zt, so it
    // removes π ∫₋₁₀⁰ (3 + zt)² dz = π(90 − 300t + 1000t²/3), and the solid is
    // 16,000 − that. The wall is the one face drafted: no face is tangent to it.
    let t = tan(5.0);
    let wall = "h0000001.hole.Face(G wall s0000002.sketch.Vertex.pa000001)";
    let model = built(&[
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
        draft("d0000001", "h0000001", &[wall], "5", "xy", false),
    ]);
    let removed = PI * (90.0 - 300.0 * t + 1000.0 * t * t / 3.0);
    match model.outcome(&id("d0000001")) {
        Some(FeatureOutcome::Built { built, .. }) => {
            assert_close(
                "d0000001",
                built.summary().unwrap().volume,
                16000.0 - removed,
                1e-9,
            );
        }
        other => panic!("{other:?}"),
    }
    let drafted = read(&model, &id("d0000001")).unwrap();
    let got: Vec<(&str, Option<FaceState>)> = drafted
        .faces
        .iter()
        .map(|f| (f.name.as_str(), f.state))
        .collect();
    assert_eq!(got, [(wall, Some(FaceState::Named))]);
    // Reversed, the hole narrows upward: it removes π ∫₋₁₀⁰ (3 − zt)² dz.
    let model = built(&[
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole(
            "h0000001",
            "p0000001",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
        draft("d0000001", "h0000001", &[wall], "5", "xy", true),
    ]);
    assert_close(
        "d0000001 reversed",
        summary(&model, "d0000001").volume,
        16000.0 - PI * (90.0 + 300.0 * t + 1000.0 * t * t / 3.0),
        1e-9,
    );
}
