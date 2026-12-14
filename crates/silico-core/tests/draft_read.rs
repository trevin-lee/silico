//! M6.16: the `draft` read (docs/ports/draft.md, decision 4's condition), on the fake kernel.
//! Its request read and written back byte for byte and held to the committed snapshot; its
//! result examples held to it, and broken ones refused by it; its refusals made through the
//! session's own command, each equal to its example byte for byte; and what it reads: each
//! face listed or drafted, in its base's face order, `named`, `tangent` (the fake answering
//! a tangent chain as OCCT would), or `unchanged`; its neutral plane as the step sent it to
//! the kernel; a failed, blocked, or broken draft's problems; the current model and the
//! published one; and a draft whose step came from the rebuild cache, its drafted faces read
//! back from disk, or the entry a miss where they break their promises. The real kernel's
//! tangent chain and unchanged face, byte for byte, are silico-kernel's `draft_read.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::command::draft::{DraftRead, FaceState, read};
use silico_core::command::wire::draft::DraftRequest;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::command::{ModelChoice, Response, Revision, Running, SessionId, Sessions};
use silico_core::document::FeatureId;
use silico_core::document::json;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{
    Axis, Description, ElementKind, FaceDescription, Kernel, KernelRequest, Op, Surface,
};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::{FaceOrientation, Reply};

use super::cache::{Scratch, cache};
use super::cache_format::{decode, encode, entry_path};
use super::drafts::{BOTTOM, TOP, block, draft, plane, side, sides};
use super::pattern_docs::{document, map, with};

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// The 10 mm cube padded from a square, drafted by `d0000001` as the rest say.
fn cube_draft(faces: &[&str], angle: &str, neutral: &str, reversed: bool) -> Vec<String> {
    with(
        block(10.0, "10"),
        &[draft(
            "d0000001", "p0000001", faces, angle, neutral, reversed,
        )],
    )
}

/// The number of `name`'s face in the pad's solid, as its element map has it.
fn face_number(model: &Model, name: &str) -> u32 {
    map(model, "p0000001")
        .iter()
        .find(|(element, names)| {
            element.kind == ElementKind::Face && names.iter().any(|n| n.to_string() == name)
        })
        .map(|(element, _)| element.index)
        .unwrap_or_else(|| panic!("no {name} in p0000001"))
}

/// The cube's face numbers, by name, as the fake numbers the pad's.
fn numbers(names: &[&str]) -> Vec<u32> {
    let model = published(&engine(), &block(10.0, "10"));
    names.iter().map(|name| face_number(&model, name)).collect()
}

/// `names`, sorted by their faces' numbers in the pad's solid.
fn in_face_order(names: &[String]) -> Vec<String> {
    let numbers = numbers(&names.iter().map(String::as_str).collect::<Vec<_>>());
    let mut paired: Vec<(u32, String)> = numbers.into_iter().zip(names.iter().cloned()).collect();
    paired.sort();
    paired.into_iter().map(|(_, name)| name).collect()
}

fn read_of(model: &Model, draft: &str) -> DraftRead {
    read(model, &id(draft)).unwrap_or_else(|p| panic!("{draft}: {:?}", p.errors()))
}

/// Each face the read gives, by name, with its state.
fn faces(read: &DraftRead) -> Vec<(String, Option<FaceState>)> {
    read.faces
        .iter()
        .map(|face| (face.name.as_str().to_owned(), face.state))
        .collect()
}

/// `value` as the API writes it, and a newline, as each example file holds it.
fn written<T: ToWire>(value: &T) -> String {
    write(&value.to_wire(), Layout::Canonical).unwrap() + "\n"
}

/// Has every draft the kernel is sent answered as the fake answers it, but with `drafted` its
/// drafted faces, each modified into itself: as OCCT answers a face's tangent chain, or a
/// listed face it gave no new surface.
fn drafting(kernel: &FakeKernel, drafted: Vec<u32>) {
    kernel.answer_instead(move |op| match op {
        Op::Draft {
            shape,
            faces,
            angle,
            point,
            normal,
            pull,
        } => {
            let other = FakeKernel::new(1).ok()?;
            let request =
                KernelRequest::draft(shape, faces, *angle, *point, *normal, *pull).ok()?;
            let mut answer = match other.submit(other.generation(), request).wait() {
                silico_core::pool::Outcome::Done(Ok(answer)) => answer,
                _ => return None,
            };
            // Each face drafted is a new face, modified into itself as OCCT's draft makes it.
            if let Some(input) = answer.built.history.inputs.first_mut() {
                for &face in &drafted {
                    let fate = usize::try_from(face - 1)
                        .ok()
                        .and_then(|index| input.faces.get_mut(index));
                    if let Some(fate) = fate {
                        *fate = silico_protocol::ElementFate {
                            modified: vec![silico_protocol::Reported {
                                element: silico_protocol::ElementRef::face(face),
                                position: 1,
                            }],
                            ..silico_protocol::ElementFate::default()
                        };
                    }
                }
            }
            answer.drafted = drafted.clone();
            Some(Reply::Drafted(answer))
        }
        _ => None,
    });
}

/// Every draft the kernel was sent: its point and normal.
fn sent_planes(kernel: &FakeKernel) -> Vec<([f64; 3], [f64; 3])> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Draft { point, normal, .. } => Some((point, normal)),
            _ => None,
        })
        .collect()
}

fn drafts_sent(kernel: &FakeKernel) -> usize {
    sent_planes(kernel).len()
}

/// Has the fake describe face `number` of any shape of six faces as `description`, alone
/// (as the draft's step asks) and among every element (as the rebuild describes a solid,
/// which the read reads), and every other face as it does.
fn describe_face(engine: &Recompute<FakeKernel>, number: u32, description: FaceDescription) {
    engine.kernel().answer_instead(move |op| match op {
        Op::Describe {
            shape,
            kind: ElementKind::Face,
            first,
            count: 1,
        } if *first == number && FakeKernel::counts(shape).is_some_and(|c| c.faces == 6) => {
            Some(Reply::Described {
                total: 6,
                description: Description {
                    faces: vec![description.clone()],
                    edges: Vec::new(),
                    vertices: Vec::new(),
                },
            })
        }
        Op::DescribeAll { shape } if FakeKernel::counts(shape).is_some_and(|c| c.faces == 6) => {
            let mut all = FakeKernel::described(shape)?;
            *all.faces.get_mut(number as usize - 1)? = description.clone();
            Some(Reply::DescribedAll(all))
        }
        _ => None,
    });
}

/// A plane face's description: its outward `normal` and a point on it, `location`.
fn plane_face(
    normal: [f64; 3],
    location: [f64; 3],
    orientation: FaceOrientation,
) -> FaceDescription {
    FaceDescription {
        surface: Surface::Plane { normal, location },
        area: 100.0,
        centroid: location,
        orientation,
    }
}

fn failed(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

// --- What the read reads, on the fake ----------------------------------------------------

#[test]
fn a_listed_face_and_the_faces_drafted_through_tangency_are_read_in_the_bases_face_order() {
    // Decision 4: OCCT drafts a listed face's tangent chain. The fake answers the right side
    // listed with all four sides drafted, as OCCT does section 2's H: the right `named`, the
    // other three `tangent`, the top and bottom, neither listed nor drafted, absent.
    let four = sides();
    let [_, right, _, _] = four.clone();
    let numbers = numbers(&four.iter().map(String::as_str).collect::<Vec<_>>());
    let mut drafted = numbers.clone();
    drafted.sort_unstable();
    let engine = engine();
    drafting(engine.kernel(), drafted);
    let model = published(&engine, &cube_draft(&[&right], "5", "xy", false));
    let read = read_of(&model, "d0000001");
    let want: Vec<(String, Option<FaceState>)> = in_face_order(&four)
        .into_iter()
        .map(|name| {
            let state = if name == right {
                FaceState::Named
            } else {
                FaceState::Tangent
            };
            (name, Some(state))
        })
        .collect();
    assert_eq!(faces(&read), want);
    assert!(
        faces(&read)
            .iter()
            .all(|(name, _)| name != TOP && name != BOTTOM)
    );
    assert_eq!(read.draft, id("d0000001"));
    assert_eq!(read.angle.degrees(), 5.0);
    assert!(!read.reversed);
    assert_eq!((read.problems.len(), read.problems_total), (0, 0));
    // Its names are those `elements` gives the faces of the draft's own solid too: a draft
    // renames nothing.
    for (name, _) in faces(&read) {
        assert!(
            map(&model, "d0000001")
                .iter()
                .any(|(_, names)| names.first().is_some_and(|n| n.to_string() == name)),
            "{name}"
        );
    }
}

#[test]
fn a_listed_face_occt_gave_no_new_surface_is_unchanged() {
    // Section 2's T2 among others: two sides listed, the kernel drafting only the left.
    let [_, right, _, left] = sides();
    let engine = engine();
    drafting(engine.kernel(), numbers(&[&left]));
    let model = published(&engine, &cube_draft(&[&right, &left], "10", "xy", true));
    let read = read_of(&model, "d0000001");
    let want: Vec<(String, Option<FaceState>)> = in_face_order(&[right.clone(), left.clone()])
        .into_iter()
        .map(|name| {
            let state = if name == left {
                FaceState::Named
            } else {
                FaceState::Unchanged
            };
            (name, Some(state))
        })
        .collect();
    assert_eq!(faces(&read), want);
    assert!(read.reversed);
    assert_eq!(read.angle.degrees(), 10.0);
}

#[test]
fn a_face_both_listed_and_drafted_is_read_once_named() {
    // The fake drafts the listed faces alone: each listed face is in both sets, and read
    // once, in the base's face order, whatever order the file lists them in.
    let four = sides();
    let backwards: Vec<&str> = four.iter().rev().map(String::as_str).collect();
    let model = published(&engine(), &cube_draft(&backwards, "5", "xy", false));
    let read = read_of(&model, "d0000001");
    assert_eq!(
        faces(&read),
        in_face_order(&four)
            .into_iter()
            .map(|name| (name, Some(FaceState::Named)))
            .collect::<Vec<_>>()
    );
}

#[test]
fn an_origin_neutral_plane_is_read_as_the_step_sent_it_through_the_origin() {
    // Section 7.1: an origin plane's point is the origin and its normal +Z, −Y, or +X.
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    for (neutral, normal) in [
        ("xy", [0.0, 0.0, 1.0]),
        ("xz", [0.0, -1.0, 0.0]),
        ("yz", [1.0, 0.0, 0.0]),
    ] {
        let engine = engine();
        let model = published(&engine, &cube_draft(&refs, "5", neutral, false));
        let read = read_of(&model, "d0000001");
        let plane = read.neutral.as_ref().unwrap();
        assert_eq!(plane.point.map(|c| c.nm()), [0; 3], "{neutral}");
        assert_eq!(plane.normal, normal, "{neutral}");
        assert_eq!(
            sent_planes(engine.kernel()),
            [([0.0; 3], normal)],
            "{neutral}"
        );
    }
}

#[test]
fn a_plane_features_neutral_is_read_as_the_step_sent_it_or_why_it_couldnt_be() {
    // D7: the plane as placed, through n·d, its normal n: offset 5 from xy and reversed, n
    // −Z and d −5, the plane z = 5 pulled down.
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    let about = |planes: &[String], neutral: &str| -> Vec<String> {
        let mut features = block(10.0, "10");
        features.extend_from_slice(planes);
        features.push(draft("d0000001", "p0000001", &refs, "5", neutral, false));
        features
    };
    let engine = engine();
    let model = published(
        &engine,
        &about(&[plane("w0000001", "xy", "5", true)], "w0000001"),
    );
    let read = read_of(&model, "d0000001");
    let neutral = read.neutral.as_ref().unwrap();
    assert_eq!(neutral.point.map(|c| c.nm()), [0, 0, 5_000_000]);
    assert_eq!(neutral.normal, [0.0, 0.0, -1.0]);
    assert_eq!(
        sent_planes(engine.kernel()),
        [([0.0, 0.0, 5.0], [0.0, 0.0, -1.0])]
    );
    assert_eq!((read.problems.len(), read.problems_total), (0, 0));
    // Past a kilometre on z: no plane, the step's refusal once.
    let far = [
        plane("w0000001", "xy", "1000000", false),
        plane("w0000002", "w0000001", "1", false),
    ];
    let model = published(&self::engine(), &about(&far, "w0000002"));
    let error = failed(&model, "d0000001");
    let read = read_of(&model, "d0000001");
    assert_eq!(read.neutral, None);
    assert_eq!(read.problems, std::slice::from_ref(&error));
    assert_eq!(read.problems_total, 1);
    assert_eq!(error.parameter(), Some("neutral"));
    // A plane not placed (on the bottom, which the fake describes as no plane): the draft is
    // blocked on it, and reads no plane and its block alone, its faces found but unstated.
    let model = published(
        &self::engine(),
        &about(&[plane("w0000001", BOTTOM, "2", false)], "w0000001"),
    );
    assert_eq!(
        model.outcome(&id("d0000001")),
        Some(&FeatureOutcome::Blocked { on: id("w0000001") })
    );
    let read = read_of(&model, "d0000001");
    assert_eq!(read.neutral, None);
    assert_eq!(read.problems_total, 1, "{:?}", read.problems);
    assert!(
        read.problems[0]
            .message()
            .starts_with("d0000001 didn't build, since it uses w0000001"),
        "{}",
        read.problems[0].message()
    );
    assert_eq!(
        faces(&read),
        in_face_order(&four)
            .into_iter()
            .map(|name| (name, None))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_neutral_face_is_read_as_its_described_plane_its_outward_normal_normalized() {
    // As the step sends it: describe's location, exactly, and the outward normal made a
    // unit vector (describe holds normals to unit length only to 1e-6).
    let engine = engine();
    let bottom = numbers(&[BOTTOM])[0];
    describe_face(
        &engine,
        bottom,
        plane_face(
            [0.0, 0.0, -1.000_000_5],
            [2.5, -3.0, 0.0],
            FaceOrientation::Reversed,
        ),
    );
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    let model = published(&engine, &cube_draft(&refs, "5", BOTTOM, false));
    let read = read_of(&model, "d0000001");
    let plane = read.neutral.as_ref().unwrap();
    assert_eq!(
        plane.point.map(|c| c.nm()),
        [2_500_000, -3_000_000, 0],
        "{plane:?}"
    );
    assert_eq!(plane.normal, [0.0, 0.0, -1.0]);
    assert_eq!(
        sent_planes(engine.kernel()),
        [([2.5, -3.0, 0.0], [0.0, 0.0, -1.0])]
    );
    // The neutral face isn't a face the draft drafts: only the four sides are read.
    assert_eq!(read.faces.len(), 4);
}

#[test]
fn a_neutral_face_not_planar_reads_null_with_the_drafts_one_problem_and_its_faces_unstated() {
    let engine = engine();
    let bottom = numbers(&[BOTTOM])[0];
    describe_face(
        &engine,
        bottom,
        FaceDescription {
            surface: Surface::Cylinder {
                axis: Axis {
                    origin: [0.0; 3],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 5.0,
            },
            area: 100.0,
            centroid: [0.0; 3],
            orientation: FaceOrientation::Forward,
        },
    );
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    let model = published(&engine, &cube_draft(&refs, "5", BOTTOM, false));
    let error = failed(&model, "d0000001");
    let read = read_of(&model, "d0000001");
    assert_eq!(read.neutral, None);
    // The step's refusal, once: the read's own finding of it is the same error.
    assert_eq!(read.problems, std::slice::from_ref(&error));
    assert_eq!(read.problems_total, 1);
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(
        faces(&read),
        in_face_order(&four)
            .into_iter()
            .map(|name| (name, None))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_failed_draft_reads_its_listed_faces_unstated_its_neutral_plane_and_its_problem() {
    // The kernel drafted nothing (T2 alone): the draft fails, but its faces and plane are
    // found as its step found them.
    let [_, right, _, left] = sides();
    let engine = engine();
    drafting(engine.kernel(), Vec::new());
    let model = published(&engine, &cube_draft(&[&left, &right], "10", "xz", false));
    let error = failed(&model, "d0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    let read = read_of(&model, "d0000001");
    assert_eq!(read.problems, [error]);
    assert_eq!(read.problems_total, 1);
    let plane = read.neutral.as_ref().unwrap();
    assert_eq!(plane.normal, [0.0, -1.0, 0.0]);
    assert_eq!(
        faces(&read),
        in_face_order(&[right, left])
            .into_iter()
            .map(|name| (name, None))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_blocked_draft_reads_no_faces_and_no_plane_and_says_what_blocks_it() {
    // A draft on a draft that failed: its base has no solid, so nothing of it is found.
    let [_, right, _, left] = sides();
    let engine = engine();
    drafting(engine.kernel(), Vec::new());
    let features = with(
        cube_draft(&[&right], "10", "xy", false),
        &[draft("d0000002", "d0000001", &[&left], "5", "xy", false)],
    );
    let model = published(&engine, &features);
    let read = read_of(&model, "d0000002");
    assert_eq!((read.neutral.clone(), read.faces.clone()), (None, vec![]));
    assert_eq!(read.problems_total, 1);
    assert_eq!(read.problems[0].code(), ErrorCode::InvalidInput);
    assert_eq!(
        read.problems[0].message(),
        "d0000002 didn't build, since it uses d0000001, which failed"
    );
    assert_eq!(read.problems[0].feature(), Some("d0000002"));
}

#[test]
fn a_draft_whose_face_isnt_found_reads_no_faces_and_its_broken_reference_once() {
    let [_, right, ..] = sides();
    let gone = side("na000009");
    let engine = engine();
    let model = published(&engine, &cube_draft(&[&right, &gone], "5", "xy", false));
    let read = read_of(&model, "d0000001");
    assert_eq!((read.neutral.clone(), read.faces.clone()), (None, vec![]));
    assert_eq!(read.problems_total, 1, "{:?}", read.problems);
    assert_eq!(read.problems[0].code(), ErrorCode::ReferenceBroken);
    assert_eq!(read.problems[0].parameter(), Some("faces.1"));
    assert_eq!(read.problems[0].elements(), [gone.as_str()]);
    assert_eq!(drafts_sent(engine.kernel()), 0);
}

// --- The rebuild cache --------------------------------------------------------------------

/// A session's engine over the cache in `dir`, with the fake sketch solver.
fn cached(dir: &Path) -> Recompute<FakeKernel> {
    Recompute::with_cache(FakeKernel::new(2).unwrap(), cache(dir))
        .with_sketches(FakeSketches::new())
}

/// The step key of `feature`'s solid.
fn key_of(model: &Model, feature: &str) -> String {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { key, .. }) => key.to_string(),
        other => panic!("{feature}: {other:?}"),
    }
}

#[test]
fn a_draft_taken_from_the_cache_reads_the_faces_its_step_drafted() {
    // The first session's kernel drafts the right side's tangent chain, the four sides; a
    // second session on the same cache asks no draft, and reads the same four, though its
    // own kernel would draft the listed face alone.
    let dir = Scratch::new("draft-read-cached");
    let four = sides();
    let [_, right, _, _] = four.clone();
    let mut drafted = numbers(&four.iter().map(String::as_str).collect::<Vec<_>>());
    drafted.sort_unstable();
    let features = cube_draft(&[&right], "5", "xy", false);
    let first = cached(&dir.0);
    drafting(first.kernel(), drafted.clone());
    let made = written(&read_of(&published(&first, &features), "d0000001"));
    let second = cached(&dir.0);
    let model = published(&second, &features);
    assert_eq!(drafts_sent(second.kernel()), 0, "the draft was made again");
    let read = read_of(&model, "d0000001");
    assert_eq!(written(&read), made);
    let tangent = read
        .faces
        .iter()
        .filter(|f| f.state == Some(FaceState::Tangent))
        .count();
    assert_eq!(tangent, 3);
    // The entry keeps them as the step's result had them.
    let entry = decode(&std::fs::read(entry_path(&dir.0, &key_of(&model, "d0000001"))).unwrap());
    assert_eq!(entry.drafted, Some(drafted));
}

#[test]
fn a_cached_drafted_set_that_breaks_its_promises_is_a_miss_and_the_draft_is_made_again() {
    // Out of order, a face twice, face 0, a face past the input's, a face the history keeps,
    // and a set kept with no history: each an entry that doesn't hold together, so the draft
    // is asked again, and the read gives what this session's kernel drafted (the listed face
    // alone).
    let [_, right, _, left] = sides();
    let features = cube_draft(&[&right], "5", "xy", false);
    let [r, l] = [numbers(&[&right])[0], numbers(&[&left])[0]];
    let (low, high) = (r.min(l), r.max(l));
    for (what, drafted, history) in [
        ("out of order", vec![high, low], true),
        ("a face twice", vec![r, r], true),
        ("face 0", vec![0, r], true),
        ("past the input's faces", vec![r, 7], true),
        ("a face the history keeps", vec![low, high], true),
        ("with no history", vec![r], false),
    ] {
        let dir = Scratch::new(&format!("draft-read-forged-{}", what.replace(' ', "-")));
        let first = cached(&dir.0);
        let model = published(&first, &features);
        let path = entry_path(&dir.0, &key_of(&model, "d0000001"));
        let mut entry = decode(&std::fs::read(&path).unwrap());
        entry.drafted = Some(drafted);
        if !history {
            entry.history = None;
        }
        std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
        let second = cached(&dir.0);
        let model = published(&second, &features);
        assert_eq!(drafts_sent(second.kernel()), 1, "{what}");
        let read = read_of(&model, "d0000001");
        assert_eq!(
            faces(&read),
            [(right.clone(), Some(FaceState::Named))],
            "{what}"
        );
        // Written over with what the step made.
        let entry = decode(&std::fs::read(&path).unwrap());
        assert_eq!(entry.drafted, Some(vec![r]), "{what}");
    }
    // The same forging of a set that keeps its promises, its history modifying the left
    // side too, is taken: no draft asked, and the read says what the entry holds.
    let dir = Scratch::new("draft-read-forged-kept");
    let model = published(&cached(&dir.0), &features);
    let path = entry_path(&dir.0, &key_of(&model, "d0000001"));
    let mut entry = decode(&std::fs::read(&path).unwrap());
    entry.drafted = Some(vec![low, high]);
    let left_fate = entry
        .history
        .as_mut()
        .and_then(|history| history.inputs.first_mut())
        .and_then(|input| input.faces.get_mut(usize::try_from(l - 1).unwrap()))
        .unwrap();
    *left_fate = silico_protocol::ElementFate {
        modified: vec![silico_protocol::Reported {
            element: silico_protocol::ElementRef::face(l),
            position: 1,
        }],
        ..silico_protocol::ElementFate::default()
    };
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let second = cached(&dir.0);
    let model = published(&second, &features);
    assert_eq!(drafts_sent(second.kernel()), 0);
    let want: Vec<(String, Option<FaceState>)> = in_face_order(&[right.clone(), left.clone()])
        .into_iter()
        .map(|name| {
            let state = if name == right {
                FaceState::Named
            } else {
                FaceState::Tangent
            };
            (name, Some(state))
        })
        .collect();
    assert_eq!(faces(&read_of(&model, "d0000001")), want);
}

#[test]
fn a_non_draft_steps_entry_keeps_no_drafted_faces() {
    let dir = Scratch::new("draft-read-pad-entry");
    let model = published(&cached(&dir.0), &block(10.0, "10"));
    let entry = decode(&std::fs::read(entry_path(&dir.0, &key_of(&model, "p0000001"))).unwrap());
    assert_eq!(entry.drafted, None);
    assert!(model.drafted(&id("p0000001")).is_none());
}

// --- Through the session's own command -----------------------------------------------------

fn contract(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/contract")
        .join(name)
}

/// The example `draft/name`, as committed.
fn example(name: &str) -> String {
    let path = contract(&format!("commands/examples/draft/{name}.json"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The committed snapshot's `part` (`request` or `result`).
fn schema(part: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(contract("commands/draft.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&text).unwrap()[part].clone()
}

fn valid(schema: &serde_json::Value, text: &str) -> Result<(), Vec<String>> {
    let validator = jsonschema::validator_for(schema).unwrap();
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// What a command answered, within a minute.
fn answered<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no answer"))
}

/// The fakes' sessions, `text` open from a file in `dir`: the sessions, the session, and its
/// revision.
fn opened(dir: &Path, text: &str) -> (Sessions<Arc<FakeKernel>>, SessionId, Revision) {
    let secret = dir.join("secret");
    let sketches = FakeSketches::new();
    let sessions = Sessions::with_stand_ins(
        Arc::new(FakeKernel::new(2).unwrap()),
        move |cache| silico_core::cache::Cache::with_secret(cache, &secret),
        move || Ok(Box::new(sketches.clone()) as Box<dyn silico_core::sketch::SketchSolver>),
    );
    let path = dir.join("part.silico");
    std::fs::write(&path, text).unwrap();
    let session = answered(sessions.open(&path, false)).session.unwrap();
    (sessions, session.id, session.revision)
}

/// The one refusal of `response`, written as an example file writes it.
fn refusal<T: std::fmt::Debug>(response: Response<T>) -> String {
    let problems = response.result.unwrap_err();
    assert_eq!(problems.total(), 1, "{:?}", problems.errors());
    written(&problems.errors()[0])
}

/// The cube, its right side drafted 5° about xy by `d0000001`, and its left side by
/// `d0000002` on it.
fn two_drafts() -> String {
    let [_, right, _, left] = sides();
    document(&with(
        cube_draft(&[&right], "5", "xy", false),
        &[draft("d0000002", "d0000001", &[&left], "5", "xy", false)],
    ))
}

#[test]
fn a_draft_request_is_read_written_back_and_holds_to_its_schema() {
    let text = example("request");
    let request = DraftRequest::read(&json::read(text.as_bytes()).unwrap()).unwrap();
    assert_eq!(
        request,
        DraftRequest {
            session: SessionId::parse("s1").unwrap(),
            model: ModelChoice::Current,
            draft: id("d0000001"),
        }
    );
    assert_eq!(written(&request), text);
    let schema = schema("request");
    assert_eq!(valid(&schema, &text), Ok(()));
    let published = r#"{"session": "s4", "model": "published", "draft": "d0000002"}"#;
    assert_eq!(
        DraftRequest::read(&json::read(published.as_bytes()).unwrap()).unwrap(),
        DraftRequest {
            session: SessionId::parse("s4").unwrap(),
            model: ModelChoice::Published,
            draft: id("d0000002"),
        }
    );
    // Every field is given, and no other: each refused by the reader, naming the field, and
    // by the schema.
    for (text, field) in [
        (r#"{"session": "s1", "model": "current"}"#, "draft"),
        (r#"{"session": "s1", "draft": "d0000001"}"#, "model"),
        (r#"{"model": "current", "draft": "d0000001"}"#, "session"),
        (
            r#"{"session": "s1", "model": "current", "draft": "d0000001", "pattern": "d0000001"}"#,
            "pattern",
        ),
        (
            r#"{"session": "s1", "model": "current", "draft": "D0000001"}"#,
            "draft",
        ),
        (
            r#"{"session": "s1", "model": "current", "draft": 1}"#,
            "draft",
        ),
        (
            r#"{"session": "s1", "model": "latest", "draft": "d0000001"}"#,
            "model",
        ),
    ] {
        let problems = DraftRequest::read(&json::read(text.as_bytes()).unwrap()).unwrap_err();
        let parameters: Vec<Option<&str>> =
            problems.errors().iter().map(|e| e.parameter()).collect();
        assert_eq!(parameters, [Some(field)], "{text}");
        assert!(valid(&schema, text).is_err(), "{text}");
    }
}

#[test]
fn each_result_example_holds_to_its_schema_and_a_broken_one_doesnt() {
    let schema = schema("result");
    let result = example("result");
    for name in ["result", "result-unchanged"] {
        assert_eq!(valid(&schema, &example(name)), Ok(()), "{name}");
    }
    let named = r#""state": "named""#;
    // What the read may give where the rebuild couldn't say: a null state, a null plane, no
    // faces, and a problem.
    for (from, to) in [
        (named, r#""state": null"#),
        (named, r#""state": "unchanged""#),
        (
            r#""neutral": {"point": [0, 0, 0], "normal": [0, 0, 1]}"#,
            r#""neutral": null"#,
        ),
        (r#""reversed": false"#, r#""reversed": true"#),
        (r#""angle": 5"#, r#""angle": 89.999999999"#),
    ] {
        assert_eq!(result.matches(from).count(), 1, "{from}");
        let text = result.replacen(from, to, 1);
        assert_eq!(valid(&schema, &text), Ok(()), "{to}");
    }
    let refused = example("refused-not-a-draft");
    let start = result.find("  \"faces\"").unwrap();
    let end = result.find("  \"problems\"").unwrap();
    let unfound = result
        .replacen(&result[start..end], "  \"faces\": [],\n", 1)
        .replacen(
            "\"problems\": [],\n  \"problems_total\": 0",
            &format!(
                "\"problems\": [{}],\n  \"problems_total\": 1",
                refused.trim()
            ),
            1,
        );
    assert_eq!(valid(&schema, &unfound), Ok(()), "{unfound}");
    // And what isn't one: each refused by the snapshot.
    let no_state = format!(", {named}");
    for (from, to, what) in [
        (named, r#""state": "drafted""#, "a state not a state's word"),
        (no_state.as_str(), "", "a face with no state"),
        (
            named,
            r#""state": "named", "number": 3"#,
            "a face with a field it hasn't",
        ),
        (
            r#""normal": [0, 0, 1]"#,
            r#""normal": [0, 1]"#,
            "a normal of two components",
        ),
        (
            r#""point": [0, 0, 0]"#,
            r#""point": [0, 0, "0"]"#,
            "a point with a string",
        ),
        (
            r#""reversed": false"#,
            r#""reversed": 0"#,
            "reversed a number",
        ),
        (r#""angle": 5"#, r#""angle": "5""#, "an angle as a string"),
        (
            "\"problems_total\": 0",
            "\"problems_total\": -1",
            "a negative total",
        ),
        ("  \"problems\": [],\n", "", "no problems"),
        ("  \"draft\": \"d0000001\",\n", "", "no draft"),
    ] {
        assert_eq!(result.matches(from).count(), 1, "{what}");
        assert!(
            valid(&schema, &result.replacen(from, to, 1)).is_err(),
            "{what} held"
        );
    }
}

#[test]
fn a_feature_that_isnt_a_draft_or_is_suppressed_is_refused_as_its_examples_word_it() {
    let dir = tempfile::tempdir().unwrap();
    let (sessions, session, revision) = opened(dir.path(), &two_drafts());
    // A pad: the drafts, in timeline order, the candidates.
    let pad = answered(sessions.draft(&session, ModelChoice::Current, id("p0000001")));
    assert_eq!(refusal(pad), example("refused-not-a-draft"));
    // A sketch, and a feature the document hasn't, alike.
    let sketch = refusal(answered(sessions.draft(
        &session,
        ModelChoice::Current,
        id("s0000001"),
    )));
    assert!(
        sketch.contains(r#""message": "s0000001 is a sketch, not a draft""#),
        "{sketch}"
    );
    let none = refusal(answered(sessions.draft(
        &session,
        ModelChoice::Current,
        id("zzzzzzzz"),
    )));
    for said in [
        r#""message": "the document has no feature zzzzzzzz""#,
        r#""feature": null"#,
        r#""parameter": "draft""#,
        r#""candidates": ["d0000001", "d0000002"]"#,
    ] {
        assert!(none.contains(said), "{said}: {none}");
    }
    // Suppressed (with d0000002 on it, its dependent): refused, naming it.
    let suppressed = answered(sessions.suppress_feature(&session, revision, id("d0000001"), true));
    assert!(suppressed.result.is_ok(), "{:?}", suppressed.result.err());
    let read = answered(sessions.draft(&session, ModelChoice::Current, id("d0000001")));
    assert_eq!(refusal(read), example("refused-suppressed"));
}

#[test]
fn a_document_with_no_draft_offers_none_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let (sessions, session, _) = opened(dir.path(), &document(&block(10.0, "10")));
    let refused = refusal(answered(sessions.draft(
        &session,
        ModelChoice::Current,
        id("p0000001"),
    )));
    for said in [
        r#""message": "p0000001 is a pad, not a draft""#,
        r#""candidates": []"#,
        r#""suggestion": "the document has no draft: add a draft, and read it by its ID""#,
    ] {
        assert!(refused.contains(said), "{said}: {refused}");
    }
}

#[test]
fn the_current_model_is_read_after_an_edit_and_the_published_one_as_it_was_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let (sessions, session, revision) = opened(dir.path(), &two_drafts());
    let current = answered(sessions.draft(&session, ModelChoice::Current, id("d0000001")));
    let model = current.model.clone().unwrap();
    assert_eq!((model.revision, model.of), (revision, ModelChoice::Current));
    assert_eq!(current.result.unwrap().angle.degrees(), 5.0);
    // Published once its rebuild is: read at once, as it was.
    let published = answered(sessions.draft(&session, ModelChoice::Published, id("d0000001")));
    let model = published.model.clone().unwrap();
    assert_eq!(
        (model.revision, model.of),
        (revision, ModelChoice::Published)
    );
    assert_eq!(published.result.unwrap().angle.degrees(), 5.0);
    // An edit: its angle 7, saved at once. The current model is the edit's.
    let set = answered(sessions.set_field(
        &session,
        revision,
        id("d0000001"),
        "angle".to_owned(),
        json::read(b"7").unwrap(),
    ));
    let after = set.session.unwrap().revision;
    assert_ne!(after, revision);
    let current = answered(sessions.draft(&session, ModelChoice::Current, id("d0000001")));
    assert_eq!(current.model.unwrap().revision, after);
    let read = current.result.unwrap();
    assert_eq!(read.angle.degrees(), 7.0);
    assert_eq!(read.faces.len(), 1);
    let published = answered(sessions.draft(&session, ModelChoice::Published, id("d0000001")));
    assert_eq!(published.model.unwrap().revision, after);
    assert_eq!(published.result.unwrap().angle.degrees(), 7.0);
}

#[test]
fn a_neutral_face_of_a_base_whose_description_failed_reads_why_as_elements_says_it() {
    // The draft builds (its step asks for the neutral face alone), but the base's solid
    // wasn't described whole, so the read has no kept description to read the face from: it
    // reads no plane and no faces, and says why as `elements` says it of that solid, never a
    // bug.
    let engine = engine();
    describe_face(
        &engine,
        numbers(&[TOP])[0],
        plane_face([0.0, 0.0, 1.0], [0.0, 0.0, 10.0], FaceOrientation::Forward),
    );
    engine.kernel().refuse(|op| {
        matches!(op, Op::DescribeAll { .. }).then(|| {
            silico_core::Error::new(ErrorCode::KernelFailed, "the kernel couldn't describe it")
        })
    });
    let four = sides();
    let refs: Vec<&str> = four.iter().map(String::as_str).collect();
    let model = published(&engine, &cube_draft(&refs, "5", TOP, false));
    assert!(
        matches!(
            model.outcome(&id("d0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&id("d0000001"))
    );
    let read = read_of(&model, "d0000001");
    assert_eq!(read.neutral, None, "{read:#?}");
    assert!(read.faces.is_empty(), "{read:#?}");
    assert_eq!(read.problems_total, 1, "{read:#?}");
    let problem = &read.problems[0];
    assert_eq!(problem.code(), ErrorCode::KernelFailed, "{problem:?}");
    assert_eq!(problem.feature(), Some("p0000001"), "{problem:?}");
}
