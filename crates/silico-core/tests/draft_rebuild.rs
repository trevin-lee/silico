//! M6.16 on the fake kernel: a draft's step (docs/ports/draft.md, section 7.4). What it asks
//! of the kernel (its faces found by name, numbered in its base's solid and sent in
//! increasing order; its angle in radians, negated where it's `reversed`; its neutral plane's
//! point and normal, the pull that normal), its key (the angle, `reversed`, the neutral
//! plane, and the faces' written order each another step, since a kept refusal names a face
//! by its place in `faces`), its broken references, its neutral face
//! read from its description, the kernel's refusals worded as the draft's with why the face
//! can't be drafted where its description says, a draft that drafts nothing refused, its
//! names its base's, and a hang kept for the session. The real kernel's geometry is pinned in
//! silico-kernel's draft_documents.rs.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::document::FeatureId;
use silico_core::document::json::shown;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{
    Axis, Description, ElementKind, ElementRef, FaceDescription, Kernel, KernelRequest, Op, Surface,
};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_protocol::{DraftStatus, FaceOrientation, Failure, ImageFault, Refusal, Reply};

use super::drafts::{BOTTOM, TOP, block, draft, plane, side, sides};
use super::pattern_docs::{checked, map, names, with};

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// 5° in radians, as the kernel takes it: 5π/180.
const FIVE: f64 = 0.087_266_462_599_716_47;

/// What a draft asks of the kernel: its faces, angle, point, normal, and pull.
type Asked = (Vec<u32>, f64, [f64; 3], [f64; 3], [f64; 3]);

/// Every draft the kernel was sent, in order.
fn drafts(kernel: &FakeKernel) -> Vec<Asked> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Draft {
                faces,
                angle,
                point,
                normal,
                pull,
                ..
            } => Some((faces, angle, point, normal, pull)),
            _ => None,
        })
        .collect()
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

/// The cube's four sides, as names.
fn four() -> Vec<String> {
    sides().to_vec()
}

fn refs(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

/// The number of `name`'s face in feature `feature`'s solid.
fn face_number(model: &Model, feature: &str, name: &str) -> u32 {
    let map = map(model, feature);
    map.iter()
        .find(|(element, names)| {
            element.kind == ElementKind::Face && names.iter().any(|n| n.to_string() == name)
        })
        .map(|(element, _)| element.index)
        .unwrap_or_else(|| panic!("no {name} in {feature}"))
}

/// The cube's face numbers, by name, as the fake numbers the pad's.
fn numbers(names: &[&str]) -> Vec<u32> {
    let model = published(&engine(), &block(10.0, "10"));
    names
        .iter()
        .map(|name| face_number(&model, "p0000001", name))
        .collect()
}

/// A feature's failure.
fn failed(model: &Model, feature: &str) -> silico_core::Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}

fn built(model: &Model, feature: &str) -> bool {
    matches!(
        model.outcome(&id(feature)),
        Some(FeatureOutcome::Built { .. })
    )
}

/// A kernel refusal, the face described for it (its number and description) if any, and
/// the error's code, message, parameter, elements, cause, and suggestion.
type RefusalCase<'a> = (
    Refusal,
    Option<(u32, FaceDescription)>,
    ErrorCode,
    String,
    Option<&'a str>,
    Vec<String>,
    Option<&'a str>,
    String,
);

/// A plane face's description: its outward `normal` and a point on it, `location`, oriented
/// as `orientation`.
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

/// A face's description, `surface`, forward.
fn face(surface: Surface) -> FaceDescription {
    FaceDescription {
        surface,
        area: 100.0,
        centroid: [0.0; 3],
        orientation: FaceOrientation::Forward,
    }
}

/// Has the fake describe face `number` of any shape of six faces as `description`, and
/// every other as it does.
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
        _ => None,
    });
}

#[test]
fn a_draft_asks_for_its_faces_by_number_its_angle_in_radians_and_its_origin_planes_normal() {
    // Section 7.1: an origin plane through the origin, its normal as the origin planes' (+Z,
    // −Y, +X), the pull that normal; `reversed` negates the angle and leaves the pull.
    let sides = four();
    let want = {
        let mut n = numbers(&refs(&sides));
        n.sort_unstable();
        n
    };
    for (neutral, normal) in [
        ("xy", [0.0, 0.0, 1.0]),
        ("xz", [0.0, -1.0, 0.0]),
        ("yz", [1.0, 0.0, 0.0]),
    ] {
        for (reversed, angle) in [(false, FIVE), (true, -FIVE)] {
            let engine = engine();
            let model = published(&engine, &cube_draft(&refs(&sides), "5", neutral, reversed));
            assert!(built(&model, "d0000001"), "{neutral} {reversed}");
            assert_eq!(
                drafts(engine.kernel()),
                [(want.clone(), angle, [0.0; 3], normal, normal)],
                "{neutral} {reversed}"
            );
        }
    }
}

#[test]
fn faces_written_in_any_order_ask_one_request_in_increasing_order_and_name_alike() {
    let sides = four();
    let forward = refs(&sides);
    let mut backward = forward.clone();
    backward.reverse();
    let (a, b) = (engine(), engine());
    let one = published(&a, &cube_draft(&forward, "5", "xy", false));
    let two = published(&b, &cube_draft(&backward, "5", "xy", false));
    let (asked_a, asked_b) = (drafts(a.kernel()), drafts(b.kernel()));
    assert_eq!(asked_a, asked_b);
    assert_eq!(asked_a.len(), 1);
    let faces = &asked_a[0].0;
    assert_eq!(faces.len(), 4);
    assert!(faces.windows(2).all(|w| w[0] < w[1]), "{faces:?}");
    assert_eq!(names(&map(&one, "d0000001")), names(&map(&two, "d0000001")));
    // On one engine, the faces' written order is another step all the same: a refusal kept
    // with the step names a face by its place in `faces` (`faces.N`). The same order again
    // is the same step, kept.
    let engine = engine();
    for faces in [&forward, &backward, &forward] {
        assert!(built(
            &published(&engine, &cube_draft(faces, "5", "xy", false)),
            "d0000001"
        ));
    }
    assert_eq!(drafts(engine.kernel()).len(), 2);
}

#[test]
fn a_drafts_names_are_its_bases_every_one() {
    // Section 7.5: the draft bites its base and keeps each element one for one, so no name
    // changes and none writes `draft`.
    let sides = four();
    let model = published(&engine(), &cube_draft(&refs(&sides), "5", "xy", false));
    let (pad, drafted) = (
        names(&map(&model, "p0000001")),
        names(&map(&model, "d0000001")),
    );
    assert_eq!(drafted, pad);
    assert_eq!(drafted.len(), 26);
    assert!(drafted.iter().all(|(_, name)| !name.contains("draft")));
}

#[test]
fn the_angle_reversed_and_the_neutral_plane_each_make_another_step_and_the_same_one_is_kept() {
    let engine = engine();
    let sides = four();
    for (angle, neutral, reversed) in [
        ("5", "xy", false),
        ("5", "xy", true),
        ("6", "xy", false),
        ("5", "yz", false),
        ("5", "yz", false),
    ] {
        published(
            &engine,
            &cube_draft(&refs(&sides), angle, neutral, reversed),
        );
    }
    let asked: Vec<(f64, [f64; 3])> = drafts(engine.kernel())
        .into_iter()
        .map(|(_, angle, _, normal, _)| (angle, normal))
        .collect();
    let six = 6.0_f64.to_radians();
    assert_eq!(
        asked,
        [
            (FIVE, [0.0, 0.0, 1.0]),
            (-FIVE, [0.0, 0.0, 1.0]),
            (six, [0.0, 0.0, 1.0]),
            (FIVE, [1.0, 0.0, 0.0]),
        ],
        "the last, asked again, is its step, kept"
    );
}

#[test]
fn a_face_moved_from_faces_to_neutral_is_another_step() {
    // The step's key holds the faces and the neutral plane apart: {top} about x = 10 and
    // {top, x = 10} about xy store the same names in the same order, and are two steps.
    let engine = engine();
    let [_, right, _, _] = sides();
    let r = numbers(&[&right])[0];
    describe_face(
        &engine,
        r,
        plane_face([1.0, 0.0, 0.0], [10.0, 0.0, 0.0], FaceOrientation::Forward),
    );
    let about_right = cube_draft(&[TOP], "5", &right, false);
    let about_xy = cube_draft(&[TOP, &right], "5", "xy", false);
    assert!(built(&published(&engine, &about_right), "d0000001"));
    assert!(built(&published(&engine, &about_xy), "d0000001"));
    let asked = drafts(engine.kernel());
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert_eq!(asked[0].3, [1.0, 0.0, 0.0]);
    assert_eq!(asked[1].3, [0.0, 0.0, 1.0]);
}

/// The cube's four sides drafted 5° by `d0000001` about `neutral`, after `planes`, the
/// draft `reversed` as given.
fn about(planes: &[String], neutral: &str, reversed: bool) -> Vec<String> {
    let sides = four();
    let mut features = block(10.0, "10");
    features.extend_from_slice(planes);
    features.push(draft(
        "d0000001",
        "p0000001",
        &refs(&sides),
        "5",
        neutral,
        reversed,
    ));
    features
}

/// `values`' bits, so +0 and −0 differ.
fn bits(values: [f64; 3]) -> [u64; 3] {
    values.map(f64::to_bits)
}

#[test]
fn a_draft_about_a_plane_drafts_about_it_as_placed_its_reversed_taken_the_drafts_the_angle_alone() {
    // D7: the plane as placed, n and d, the neutral plane through n·d, its normal n, the
    // pull n. A plane offset 5 from xy is n +Z, d 5; reversed, n −Z and d −5, the same
    // plane, z = 5, pulled down. The draft's own `reversed` negates the angle and leaves the
    // pull, as an origin plane's does. A plane offset 3 from yz is x = 3, pulled +X.
    for (from, distance, flipped, reversed, angle, point, normal) in [
        (
            "xy",
            "5",
            false,
            false,
            FIVE,
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 1.0],
        ),
        (
            "xy",
            "5",
            true,
            false,
            FIVE,
            [0.0, 0.0, 5.0],
            [0.0, 0.0, -1.0],
        ),
        (
            "xy",
            "5",
            false,
            true,
            -FIVE,
            [0.0, 0.0, 5.0],
            [0.0, 0.0, 1.0],
        ),
        (
            "xy",
            "5",
            true,
            true,
            -FIVE,
            [0.0, 0.0, 5.0],
            [0.0, 0.0, -1.0],
        ),
        (
            "yz",
            "3",
            false,
            false,
            FIVE,
            [3.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
        ),
        (
            "xz",
            "-2",
            false,
            false,
            FIVE,
            [0.0, 2.0, 0.0],
            [0.0, -1.0, 0.0],
        ),
    ] {
        let case = format!("{from} {distance} {flipped} {reversed}");
        let engine = engine();
        let model = published(
            &engine,
            &about(
                &[plane("w0000001", from, distance, flipped)],
                "w0000001",
                reversed,
            ),
        );
        assert!(built(&model, "d0000001"), "{case}");
        let asked = drafts(engine.kernel());
        assert_eq!(asked.len(), 1, "{case}: {asked:?}");
        let (_, sent, at, n, pull) = &asked[0];
        assert_eq!(*sent, angle, "{case}");
        // No −0 reaches the kernel: every zero is +0, as a frame's are.
        assert_eq!(bits(*at), bits(point), "{case}: {at:?}");
        assert_eq!(bits(*n), bits(normal), "{case}: {n:?}");
        assert_eq!(bits(*pull), bits(normal), "{case}: {pull:?}");
    }
}

#[test]
fn a_draft_about_a_tilted_plane_is_sent_its_normal_and_point_as_worked_by_hand() {
    // A plane turned 30° from xy about x: n = cos 30° (0, 0, 1) + sin 30° (x × z), that is
    // (0, −1/2, √3/2), through the origin; and a plane offset 4 from it, n·d = 4n =
    // (0, −2, 2√3). The draft is asked about that point, pulled along n.
    let tilted = r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "angle", "from": "xy", "hinge": "x", "angle": 30}, "reversed": false}"#;
    let engine = engine();
    let model = published(
        &engine,
        &about(
            &[tilted.to_owned(), plane("w0000002", "w0000001", "4", false)],
            "w0000002",
            false,
        ),
    );
    assert!(
        built(&model, "d0000001"),
        "{:?}",
        model.outcome(&id("d0000001"))
    );
    let asked = drafts(engine.kernel());
    assert_eq!(asked.len(), 1, "{asked:?}");
    let (_, _, point, normal, pull) = asked[0].clone();
    let root3 = 3.0_f64.sqrt();
    let close = |got: [f64; 3], want: [f64; 3]| {
        got.iter()
            .zip(want)
            .all(|(g, w)| (g - w).abs() <= 4.0 * f64::EPSILON * w.abs().max(1.0))
    };
    assert!(close(normal, [0.0, -0.5, root3 / 2.0]), "{normal:?}");
    assert_eq!(bits(pull), bits(normal));
    assert!(close(point, [0.0, -2.0, 2.0 * root3]), "{point:?}");
    // The +0 of its x, never −0.
    assert_eq!(normal[0].to_bits(), 0);
    assert_eq!(point[0].to_bits(), 0);
}

#[test]
fn a_draft_about_a_plane_moves_its_key_with_the_planes_place_alone() {
    // The key holds the plane's n and d by their bits, not its text: the plane renamed, or
    // made another way to the same place (offset 2 from a plane offset 3 from xy), is the
    // same step, kept; moved to 6, or reversed, another.
    let engine = engine();
    let renamed =
        plane("w0000001", "xy", "5", false).replace(r#""name": "Plane""#, r#""name": "Neutral""#);
    let cases: [Vec<String>; 6] = [
        vec![plane("w0000001", "xy", "5", false)],
        vec![plane("w0000001", "xy", "5", false)],
        vec![renamed],
        vec![
            plane("w0000002", "xy", "3", false),
            plane("w0000001", "w0000002", "2", false),
        ],
        vec![plane("w0000001", "xy", "6", false)],
        vec![plane("w0000001", "xy", "6", true)],
    ];
    for planes in &cases {
        assert!(
            built(
                &published(&engine, &about(planes, "w0000001", false)),
                "d0000001"
            ),
            "{planes:?}"
        );
    }
    let asked: Vec<([f64; 3], [f64; 3])> = drafts(engine.kernel())
        .into_iter()
        .map(|(_, _, point, normal, _)| (point, normal))
        .collect();
    assert_eq!(
        asked,
        [
            ([0.0, 0.0, 5.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 6.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, 6.0], [0.0, 0.0, -1.0]),
        ]
    );
    // An origin plane's draft and a face's are steps of their own beside it: xy is the
    // plane z = 0, never the plane w0000001 at 0 either.
    let at_zero = Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new());
    for (planes, neutral) in [
        (vec![plane("w0000001", "xy", "0", false)], "w0000001"),
        (vec![plane("w0000001", "xy", "0", false)], "xy"),
    ] {
        assert!(built(
            &published(&at_zero, &about(&planes, neutral, false)),
            "d0000001"
        ));
    }
    assert_eq!(drafts(at_zero.kernel()).len(), 2);
}

#[test]
fn a_draft_about_a_plane_on_its_bases_face_waits_for_it_and_is_blocked_on_one_not_placed() {
    // A plane offset 2 from the cube's bottom, which the fake describes as a plane facing
    // down through the origin: placed once the pad is built, n −Z and d 2, so the draft is
    // asked about z = −2, pulled down.
    let engine = engine();
    let bottom = numbers(&[BOTTOM])[0];
    // A plane on a face is placed from its solid's every face described at once.
    engine.kernel().answer_instead(move |op| {
        let Op::DescribeAll { shape } = op else {
            return None;
        };
        let mut description = FakeKernel::described(shape)?;
        if description.faces.len() != 6 {
            return None;
        }
        *description.faces.get_mut(bottom as usize - 1)? =
            plane_face([0.0, 0.0, -1.0], [0.0; 3], FaceOrientation::Forward);
        Some(Reply::DescribedAll(description))
    });
    let planed = about(&[plane("w0000001", BOTTOM, "2", false)], "w0000001", false);
    let model = published(&engine, &planed);
    assert!(
        built(&model, "d0000001"),
        "{:?} {:?}",
        model.outcome(&id("w0000001")),
        model.outcome(&id("d0000001"))
    );
    let asked = drafts(engine.kernel());
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(bits(asked[0].2), bits([0.0, 0.0, -2.0]));
    assert_eq!(bits(asked[0].3), bits([0.0, 0.0, -1.0]));
    // Where the fake describes the bottom as it does by default, no plane, the plane is
    // broken, and the draft is blocked on it, never asked.
    let engine = self::engine();
    let model = published(&engine, &planed);
    assert!(
        matches!(
            model.outcome(&id("w0000001")),
            Some(FeatureOutcome::Broken { .. })
        ),
        "{:?}",
        model.outcome(&id("w0000001"))
    );
    assert_eq!(
        model.outcome(&id("d0000001")),
        Some(&FeatureOutcome::Blocked { on: id("w0000001") })
    );
    assert!(drafts(engine.kernel()).is_empty());
}

#[test]
fn a_plane_past_a_kilometre_on_an_axis_is_refused_as_neutral_and_one_at_it_is_drafted() {
    // A plane may lie √3 · 1e6 mm out; the kernel's draft takes a point within 1e6 on each
    // axis. A plane offset 1 from one offset 1e6 from xy is z = 1000001: placed, and refused
    // as the draft's neutral plane; z = 1e6 itself is drafted.
    let far = [
        plane("w0000001", "xy", "1000000", false),
        plane("w0000002", "w0000001", "1", false),
    ];
    let engine = engine();
    let model = published(&engine, &about(&far, "w0000002", false));
    assert!(
        matches!(
            model.outcome(&id("w0000002")),
            Some(FeatureOutcome::Plane(_))
        ),
        "{:?}",
        model.outcome(&id("w0000002"))
    );
    let error = failed(&model, "d0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.feature(), Some("d0000001"));
    assert_eq!(error.parameter(), Some("neutral"));
    assert_eq!(
        error.message(),
        "neutral, w0000002, is a plane past a kilometre from the origin (its point nearest the origin at [0.0, 0.0, 1000001.0]): the kernel drafts about a plane through a point within 1e6 mm of it on each axis"
    );
    assert_eq!(
        error.suggestion(),
        Some("move w0000002 nearer the origin, or draft about xy, xz, yz, or a planar face")
    );
    assert!(drafts(engine.kernel()).is_empty());
    // Reversed, the same plane: its point is n·d, (0, 0, −1)·(−1000001), refused alike.
    let flipped = [
        plane("w0000001", "xy", "1000000", false),
        plane("w0000002", "w0000001", "1", true),
    ];
    let error = failed(
        &published(&self::engine(), &about(&flipped, "w0000002", false)),
        "d0000001",
    );
    assert_eq!(error.parameter(), Some("neutral"));
    let engine = self::engine();
    let model = published(&engine, &about(&far[..1], "w0000001", false));
    assert!(built(&model, "d0000001"));
    assert_eq!(drafts(engine.kernel())[0].2, [0.0, 0.0, 1_000_000.0]);
}

#[test]
fn a_draft_about_a_plane_is_its_child_in_removal_suppression_moves_and_the_outline() {
    let features = about(&[plane("w0000001", "xy", "5", false)], "w0000001", false);
    let checked = checked(&features);
    let e = silico_core::document::chain::remove(&checked, &id("w0000001")).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert_eq!(e.feature(), Some("w0000001"));
    assert_eq!(
        e.suggestion(),
        Some("remove d0000001 first, or set its neutral to another plane")
    );
    let suppressed =
        silico_core::document::suppression::suppress(&checked, &id("w0000001")).unwrap();
    assert_eq!(suppressed.suppressed, [id("w0000001"), id("d0000001")]);
    // The draft moved before its plane, or the plane after the draft: refused.
    let e = silico_core::document::chain::move_feature(
        &checked,
        &id("d0000001"),
        Some(&id("w0000001")),
    )
    .unwrap_err();
    assert_eq!(e.feature(), Some("d0000001"));
    assert!(
        e.message().contains("which it uses as a plane"),
        "{}",
        e.message()
    );
    let e =
        silico_core::document::chain::move_feature(&checked, &id("w0000001"), None).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert!(
        e.message().contains("d0000001") && e.message().contains("w0000001"),
        "{}",
        e.message()
    );
    let outline = silico_core::command::outline(checked.document());
    assert!(
        outline.lines().any(|line| line
            == r#"d0000001 "Draft" draft base p0000001, angle 5, neutral w0000001, reversed false"#),
        "{outline}"
    );
}

#[test]
fn a_neutral_face_is_its_described_plane_its_outward_normal_normalized_the_pull() {
    // Section 7.1: a face's point is its plane's location as describe gives it, exactly,
    // and its normal the outward one, normalized: describe holds normals to unit length
    // only to 1e-6.
    let engine = engine();
    let bottom = numbers(&[BOTTOM])[0];
    let long = [0.0, 0.0, -1.000_000_5];
    describe_face(
        &engine,
        bottom,
        plane_face(long, [2.5, -3.0, 0.0], FaceOrientation::Reversed),
    );
    let sides = four();
    let model = published(&engine, &cube_draft(&refs(&sides), "5", BOTTOM, false));
    assert!(
        built(&model, "d0000001"),
        "{:?}",
        model.outcome(&id("d0000001"))
    );
    let asked = drafts(engine.kernel());
    assert_eq!(asked.len(), 1);
    let (_, angle, point, normal, pull) = asked[0].clone();
    assert_eq!(angle, FIVE);
    assert_eq!(point, [2.5, -3.0, 0.0]);
    assert_eq!(normal, [0.0, 0.0, -1.0]);
    assert_eq!(pull, normal);
}

/// Section 7.7's oblique normal, n₀ = (cos 10°, 0, sin 10°), `length` long.
fn oblique(length: f64) -> [f64; 3] {
    let ten = 10.0_f64.to_radians();
    [libm::cos(ten) * length, 0.0, libm::sin(ten) * length]
}

#[test]
fn a_neutral_faces_normal_within_1e_6_of_unit_length_is_drafted_a_unit_in_its_direction() {
    // The M6 plan's M6.16 row: n₀ at 1 + 1e-7 and 1 − 1e-7 long is made a unit, pointing as
    // n₀ does, and the pull is that unit.
    let bottom = numbers(&[BOTTOM])[0];
    let sides = four();
    for length in [1.0 + 1e-7, 1.0 - 1e-7] {
        let engine = engine();
        let n = oblique(length);
        describe_face(
            &engine,
            bottom,
            plane_face(n, [1.0, 2.0, 3.0], FaceOrientation::Forward),
        );
        let model = published(&engine, &cube_draft(&refs(&sides), "5", BOTTOM, false));
        assert!(built(&model, "d0000001"), "{length}");
        let asked = drafts(engine.kernel());
        assert_eq!(asked.len(), 1);
        let (_, _, point, normal, pull) = asked[0].clone();
        assert_eq!(point, [1.0, 2.0, 3.0]);
        assert_eq!(pull, normal);
        let norm = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        assert!(
            (norm - 1.0).abs() <= 1e-15,
            "{length}: {normal:?}, {norm} long"
        );
        let unit = oblique(1.0);
        for k in 0..3 {
            assert!((normal[k] - unit[k]).abs() <= 1e-15, "{length}: {normal:?}");
        }
        // Not merely n₀ sent on as described: a length 1e-7 off is taken out.
        assert!((normal[0] - n[0]).abs() > 5e-8, "{length}: {normal:?}");
    }
}

#[test]
fn a_neutral_faces_normal_past_1e_6_off_unit_length_is_the_workers_fault_and_never_drafted() {
    // Either side of unit length, a hair past describe's tolerance (1e-6, FaceFrame::
    // from_normal's too, which a sketch on the face would meet): the describe reply's own
    // check refuses it as the worker's fault, before the draft or any frame sees it, and
    // the kernel is never asked to draft.
    let bottom = numbers(&[BOTTOM])[0];
    let sides = four();
    for length in [1.0 + 1.1e-6, 1.0 - 1.1e-6] {
        let engine = engine();
        let n = oblique(length);
        describe_face(
            &engine,
            bottom,
            plane_face(n, [1.0, 2.0, 3.0], FaceOrientation::Forward),
        );
        let model = published(&engine, &cube_draft(&refs(&sides), "5", BOTTOM, false));
        let error = failed(&model, "d0000001");
        assert!(
            silico_protocol::FaceFrame::from_normal([0.0; 3], n, [0.0, 1.0, 0.0]).is_err(),
            "{length}"
        );
        assert_eq!(error.code(), ErrorCode::ProtocolError, "{error:?}");
        assert_eq!(
            error.message(),
            "the kernel worker sent a description it can't have"
        );
        assert_eq!(error.feature(), Some("d0000001"));
        assert_eq!(
            error.cause(),
            Some(format!("the kernel's Face{bottom}'s normal {n:?} isn't a unit vector").as_str())
        );
        assert!(drafts(engine.kernel()).is_empty(), "{length}");
    }
}

#[test]
fn a_neutral_face_thats_not_planar_or_has_no_outside_is_refused_naming_it() {
    let bottom = numbers(&[BOTTOM])[0];
    let cylinder = face(Surface::Cylinder {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
        },
        radius: 5.0,
    });
    let inside = plane_face([0.0, 0.0, -1.0], [0.0; 3], FaceOrientation::Internal);
    let sides = four();
    for (description, message, suggestion) in [
        (
            cylinder,
            format!(
                "neutral, {}, is a cylinder face: a draft's neutral plane is a planar face",
                shown(BOTTOM)
            ),
            "name a planar face of p0000001's solid, or give xy, xz, or yz",
        ),
        (
            inside,
            format!(
                "neutral, {}, is a face with no outside: the solid holds it within itself, so its normal points no way to pull along",
                shown(BOTTOM)
            ),
            "name a face of p0000001's solid's boundary, or give xy, xz, or yz",
        ),
    ] {
        let engine = engine();
        describe_face(&engine, bottom, description);
        let model = published(&engine, &cube_draft(&refs(&sides), "5", BOTTOM, false));
        let error = failed(&model, "d0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.message(), message);
        assert_eq!(error.feature(), Some("d0000001"));
        assert_eq!(error.parameter(), Some("neutral"));
        assert_eq!(error.elements(), [BOTTOM]);
        assert_eq!(error.suggestion(), Some(suggestion));
        assert!(drafts(engine.kernel()).is_empty());
    }
}

#[test]
fn a_face_and_a_neutral_face_the_base_hasnt_are_each_reference_broken_and_the_kernel_isnt_asked() {
    // Every broken name at once, each at its field's path, as a shell's faces are; the
    // kernel not asked to draft, nor to describe the neutral face.
    let gone = side("na000009");
    let also = side("na000008");
    let engine = engine();
    let model = published(&engine, &cube_draft(&[TOP, &gone], "5", &also, false));
    let Some(FeatureOutcome::Broken { errors, total }) = model.outcome(&id("d0000001")) else {
        panic!("{:?}", model.outcome(&id("d0000001")));
    };
    assert_eq!(*total, 2);
    for (error, (parameter, name)) in errors
        .iter()
        .zip([("faces.1", gone.as_str()), ("neutral", also.as_str())])
    {
        assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{error:?}");
        assert_eq!(error.feature(), Some("d0000001"));
        assert_eq!(error.parameter(), Some(parameter));
        assert_eq!(error.elements(), [name]);
    }
    assert_eq!(errors.len(), 2);
    assert!(drafts(engine.kernel()).is_empty());
    assert!(
        !engine
            .kernel()
            .calls()
            .iter()
            .any(|call| matches!(call.op, Op::Describe { .. }))
    );
}

#[test]
fn the_kernels_refusals_are_worded_as_the_drafts_naming_the_faces_by_the_bases_map() {
    // Each refusal as a worker says it, through the fake, with the face OCCT blamed described
    // where it's a face: the words say why, from its description alone.
    let [front, right, back, left] = sides();
    let n = |name: &str| numbers(&[name])[0];
    let (r, b, t) = (n(&right), n(&back), n(TOP));
    let parallel = plane_face([0.0, 0.0, 1.0], [0.0, 0.0, 10.0], FaceOrientation::Forward);
    let tilted = face(Surface::Cone {
        axis: Axis {
            origin: [0.0; 3],
            direction: [1.0, 0.0, 0.0],
        },
        radius: 2.0,
        half_angle: 0.3,
    });
    let upright = face(Surface::Cylinder {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 0.0, -1.0],
        },
        radius: 2.0,
    });
    let ball = face(Surface::Sphere {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
        },
        radius: 2.0,
    });
    let add = |face: u32, problem: Option<ElementRef>| Refusal::DraftAddRefused {
        face,
        status: DraftStatus::FaceRecomputation,
        problem,
    };
    let edge = ElementRef::edge(3);
    let edge_name = map(&published(&engine(), &block(10.0, "10")), "p0000001")
        .name(edge)
        .map(|name| name.to_string())
        .unwrap();
    const ADDED: Option<&str> = Some("BRepOffsetAPI_DraftAngle::Add: FaceRecomputation");
    let tangent = format!(
        "draft the faces before the feature that joins {right} smoothly to {back}, or leave {right} out"
    );
    let smaller = format!("leave {right} out, or make the angle smaller");
    // Listed in face-number order, as an exception's words list them.
    let listed: Vec<String> = {
        let mut listed: Vec<(u32, String)> = [TOP, &right, &front, &left]
            .iter()
            .map(|name| (n(name), (*name).to_owned()))
            .collect();
        listed.sort();
        listed.into_iter().map(|(_, name)| name).collect()
    };
    let cases: Vec<RefusalCase> = vec![
        (
            add(t, Some(ElementRef::face(t))),
            Some((t, parallel.clone())),
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft {TOP}: it's a plane parallel to the neutral plane, so there's no line on it to turn it about"
            ),
            Some("faces.0"),
            vec![TOP.to_owned()],
            ADDED,
            format!("leave {TOP} out, or draft it about a neutral plane it crosses"),
        ),
        (
            add(r, None),
            Some((r, ball)),
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft {right}: it's a sphere face, and OCCT drafts only planes, cylinders, and cones"
            ),
            Some("faces.1"),
            vec![right.clone()],
            ADDED,
            smaller.clone(),
        ),
        (
            add(r, None),
            Some((r, tilted.clone())),
            ErrorCode::KernelFailed,
            format!("the draft can't draft {right}: it's a cone whose axis isn't the pull"),
            Some("faces.1"),
            vec![right.clone()],
            ADDED,
            format!("leave {right} out, or draft it about a neutral plane square to its axis"),
        ),
        (
            add(r, Some(ElementRef::face(b))),
            Some((b, tilted)),
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft {right}: {back} is tangent to it, so it's drafted too, and it's a cone whose axis isn't the pull"
            ),
            Some("faces.1"),
            vec![right.clone(), back.clone()],
            ADDED,
            tangent.clone(),
        ),
        (
            add(r, Some(ElementRef::face(b))),
            Some((b, upright)),
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft {right}: {back} is tangent to it, so it's drafted too, and OCCT couldn't recompute it (FaceRecomputation)"
            ),
            Some("faces.1"),
            vec![right.clone(), back.clone()],
            ADDED,
            tangent,
        ),
        (
            add(r, Some(edge)),
            None,
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft {right}: OCCT couldn't recompute {edge_name} (FaceRecomputation)"
            ),
            Some("faces.1"),
            vec![right.clone(), edge_name.clone()],
            ADDED,
            smaller,
        ),
        (
            Refusal::DraftBuildRefused {
                status: DraftStatus::EdgeRecomputation,
                problem: Some(edge),
            },
            None,
            ErrorCode::KernelFailed,
            format!(
                "the draft can't make p0000001's faces 5° off the pull: OCCT couldn't recompute {edge_name} (EdgeRecomputation), where faces meet before their ends"
            ),
            Some("angle"),
            vec![edge_name.clone()],
            Some("BRepOffsetAPI_DraftAngle::Build: EdgeRecomputation"),
            "make the angle smaller: drafted faces that would meet across the part, or shrink a face to nothing, can't be built".to_owned(),
        ),
        (
            Refusal::DraftFaceComesToAPoint { face: b, tip: 3 },
            None,
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft {back}, a face tangent to one listed, which a draft drafts with it: it comes to a point at {edge_name}, as a cone's tip does, where OCCT's draft fails"
            ),
            Some("faces"),
            vec![back.clone(), edge_name.clone()],
            None,
            format!(
                "leave {back} out, and any face that joins it smoothly, or end it short of its point with a face across it"
            ),
        ),
        (
            Refusal::DraftNotOneToOne {
                fault: ImageFault::NotOneImage {
                    element: ElementRef::face(r),
                    images: 0,
                },
            },
            None,
            ErrorCode::KernelFailed,
            format!(
                "the kernel's draft of p0000001's solid doesn't map its elements one for one: {right} has no image in the result"
            ),
            None,
            vec![right.clone()],
            None,
            "report it with the document: a draft keeps the solid's faces, edges, and vertices, each modified into one of its own, and OCCT's result didn't".to_owned(),
        ),
        (
            Refusal::ResultNotOneSolid {
                operation: silico_protocol::Operation::Draft,
                solids: 2,
            },
            None,
            ErrorCode::KernelFailed,
            "the kernel's draft of p0000001's solid made 2 solids, not one".to_owned(),
            None,
            Vec::new(),
            None,
            "make the angle smaller: a draft of one solid is one solid unless faces turned through it".to_owned(),
        ),
        // An exception OCCT threw, on a cube no seam explains: every listed face named, in
        // face-number order, OCCT's words its cause.
        (
            Refusal::Occt {
                operation: silico_protocol::Operation::Draft,
                edges: Vec::new(),
            },
            None,
            ErrorCode::KernelFailed,
            format!(
                "OCCT failed drafting {}, {}, {}, and {} of p0000001's solid 5° off the pull",
                listed[0], listed[1], listed[2], listed[3]
            ),
            Some("faces"),
            listed.clone(),
            Some("OCCT couldn't build the draft"),
            "draft the faces one at a time to find the one OCCT can't, and leave it out; if one face alone fails, report it with the document".to_owned(),
        ),
    ];
    for (refusal, described, code, message, parameter, elements, cause, suggestion) in cases {
        let engine = engine();
        if let Some((number, description)) = described {
            describe_face(&engine, number, description);
        }
        let said = refusal.clone();
        engine.kernel().refuse_as_worker(move |op| {
            matches!(op, Op::Draft { .. }).then(|| Failure::new(said.clone()))
        });
        let model = published(
            &engine,
            &cube_draft(&[TOP, &right, &front, &left], "5", "xy", false),
        );
        let error = failed(&model, "d0000001");
        assert_eq!(error.code(), code, "{refusal:?}: {error:?}");
        assert_eq!(error.message(), message, "{refusal:?}");
        assert_eq!(error.feature(), Some("d0000001"));
        assert_eq!(error.parameter(), parameter, "{refusal:?}: {error:?}");
        assert_eq!(error.elements(), elements, "{refusal:?}: {error:?}");
        assert_eq!(error.cause(), cause, "{refusal:?}: {error:?}");
        assert_eq!(error.suggestion(), Some(suggestion.as_str()), "{refusal:?}");
    }
}

#[test]
fn a_draft_that_drafts_nothing_is_refused_naming_its_faces_and_the_angle() {
    // Section 2's T2: OCCT keeps every element where each face already makes the angle with
    // the pull, and says nothing. Read from `drafted`, never the volume: the fake's reply
    // stands as it is but for `drafted`, emptied.
    let engine = engine();
    engine.kernel().answer_instead(|op| match op {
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
            let mut drafted = match other.submit(other.generation(), request).wait() {
                silico_core::pool::Outcome::Done(Ok(drafted)) => drafted,
                _ => return None,
            };
            drafted.drafted.clear();
            Some(Reply::Drafted(drafted))
        }
        _ => None,
    });
    let [_, right, _, left] = sides();
    let model = published(&engine, &cube_draft(&[&right, &left], "10", "xy", false));
    let error = failed(&model, "d0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    let (first, second) = {
        let (a, b) = (numbers(&[&right])[0], numbers(&[&left])[0]);
        if a < b {
            (&right, &left)
        } else {
            (&left, &right)
        }
    };
    assert_eq!(
        error.message(),
        format!("the draft changes nothing: {first} and {second} already make 10° with the pull")
    );
    assert_eq!(error.parameter(), Some("angle"));
    assert_eq!(error.elements(), [first.clone(), second.clone()]);
    assert_eq!(
        error.suggestion(),
        Some(
            "the draft angle is measured from the pull, not added to the face's own: give the angle the face should end at"
        )
    );
}

#[test]
fn a_draft_step_that_hangs_is_kept_for_the_session_until_check_with_fresh() {
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::Draft { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let sides = four();
    let features = cube_draft(&refs(&sides), "5", "xy", false);
    for _ in 0..2 {
        let error = failed(&published(&engine, &features), "d0000001");
        assert_eq!(error.code(), ErrorCode::WorkerTimeout);
        assert_eq!(
            error.suggestion(),
            Some(
                "check with fresh (silico check --fresh) to ask the kernel again; if the draft hangs again, draft fewer faces at once, or make the angle smaller"
            )
        );
    }
    assert_eq!(drafts(engine.kernel()).len(), 1);
    let fresh = match engine
        .start_fresh(checked(&features))
        .wait_timeout(Duration::from_secs(60))
    {
        Ok(Ok(RunOutcome::Published(model))) => model,
        _ => panic!("not published"),
    };
    assert_eq!(failed(&fresh, "d0000001").code(), ErrorCode::WorkerTimeout);
    assert_eq!(drafts(engine.kernel()).len(), 2);
}

#[test]
fn a_neutral_face_whose_description_hangs_is_kept_for_the_session() {
    let engine = engine();
    engine.kernel().refuse(|op| {
        matches!(op, Op::Describe { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let sides = four();
    let features = cube_draft(&refs(&sides), "5", BOTTOM, false);
    for _ in 0..2 {
        let error = failed(&published(&engine, &features), "d0000001");
        assert_eq!(error.code(), ErrorCode::WorkerTimeout, "{error:?}");
    }
    let described = engine
        .kernel()
        .calls()
        .iter()
        .filter(|call| matches!(call.op, Op::Describe { .. }))
        .count();
    assert_eq!(described, 1, "the second rebuild took the hang kept");
}

#[test]
fn a_kept_refusal_is_worded_true_for_the_draft_asking_now() {
    // As a shell's: kept by the step's key, which holds no draft's ID, so the words say
    // "the draft" and the error's feature names the one asking now.
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| {
        matches!(op, Op::Draft { .. }).then(|| {
            Failure::new(Refusal::ResultNotOneSolid {
                operation: silico_protocol::Operation::Draft,
                solids: 2,
            })
        })
    });
    let sides = four();
    let first = published(&engine, &cube_draft(&refs(&sides), "5", "xy", false));
    assert_eq!(failed(&first, "d0000001").feature(), Some("d0000001"));
    let again = with(
        block(10.0, "10"),
        &[draft(
            "d0000002",
            "p0000001",
            &refs(&sides),
            "5",
            "xy",
            false,
        )],
    );
    let error = failed(&published(&engine, &again), "d0000002");
    assert_eq!(error.feature(), Some("d0000002"));
    assert_eq!(
        error.message(),
        "the kernel's draft of p0000001's solid made 2 solids, not one"
    );
    assert_eq!(drafts(engine.kernel()).len(), 1);
}

#[test]
fn a_draft_is_a_child_of_its_base_in_suppression_and_removal() {
    let sides = four();
    let features = with(
        cube_draft(&refs(&sides), "5", "xy", false),
        &[
            super::sweeps::circles("s0000002", "xy", &[([5.0, 5.0], 2.0)]),
            super::sweeps::pocket(
                "q0000001",
                "d0000001",
                "s0000002",
                r#"{"type": "one_side", "length": 1, "reversed": true}"#,
            ),
        ],
    );
    let checked = checked(&features);
    let suppressed =
        silico_core::document::suppression::suppress(&checked, &id("p0000001")).unwrap();
    let ids: Vec<&str> = suppressed
        .suppressed
        .iter()
        .map(FeatureId::as_str)
        .collect();
    assert_eq!(ids, ["p0000001", "d0000001", "q0000001"]);
    let removed = silico_core::document::chain::remove(&checked, &id("d0000001")).unwrap();
    let pocket = removed
        .document
        .features
        .iter()
        .find(|f| f.id == id("q0000001"))
        .unwrap();
    assert_eq!(pocket.operation.base(), Some(&id("p0000001")));
    assert_eq!(removed.rewired.len(), 1, "{:?}", removed.rewired);
}

#[test]
fn the_outline_writes_a_drafts_values_its_faces_and_its_neutral_face() {
    let lines = |features: &[String]| -> Vec<String> {
        let outline = silico_core::command::outline(checked(features).document());
        outline
            .lines()
            .skip_while(|line| !line.starts_with("d0000001"))
            .take(3)
            .map(str::to_owned)
            .collect()
    };
    let right = side("na000002");
    assert_eq!(
        lines(&cube_draft(&[TOP, &right], "5", "xz", true)),
        [
            r#"d0000001 "Draft" draft base p0000001, angle 5, neutral xz, reversed true"#
                .to_owned(),
            format!("  face \"{TOP}\""),
            format!("  face \"{right}\""),
        ]
    );
    assert_eq!(
        lines(&cube_draft(&[TOP], "0.5", BOTTOM, false)),
        [
            r#"d0000001 "Draft" draft base p0000001, angle 0.5, reversed false"#.to_owned(),
            format!("  face \"{TOP}\""),
            format!("  neutral \"{BOTTOM}\""),
        ]
    );
}

#[test]
fn a_failed_draft_looks_for_a_seam_in_one_description_of_its_bases_faces() {
    // An exception no seam explains, on the cube: the step looks for two faces of one plane
    // along every listed face's edges, and asks the kernel for its base's faces a batch at a
    // time (one request for at most DESCRIBE_BATCH), never a face at a time, each request
    // carrying the whole base.
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| {
        matches!(op, Op::Draft { .. }).then(|| {
            Failure::new(Refusal::Occt {
                operation: silico_protocol::Operation::Draft,
                edges: Vec::new(),
            })
        })
    });
    let sides = four();
    let model = published(&engine, &cube_draft(&refs(&sides), "5", "xy", false));
    let error = failed(&model, "d0000001");
    assert!(
        error.message().starts_with("OCCT failed drafting"),
        "{error:?}"
    );
    assert_eq!(
        face_descriptions(engine.kernel()),
        [(1, silico_protocol::DESCRIBE_BATCH)]
    );
}

/// Each face description the kernel was asked for: its first face and how many.
fn face_descriptions(kernel: &FakeKernel) -> Vec<(u32, u32)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Describe {
                kind: ElementKind::Face,
                first,
                count,
                ..
            } => Some((first, count)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_description_that_fails_is_asked_once_not_again_for_each_face() {
    // Found by review: nothing held that the seam search's batch, refused, isn't asked again
    // for every face it looks at (32 requests on the cube, each a whole base, each a hang's
    // wait where it hung). A request that failed fails again at once: the batch is asked
    // once, and each face it looks at alone once (a batch fails whole for one face the
    // kernel can't describe), never twice, though the search looks at each side's face
    // from each of its edges.
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| match op {
        Op::Draft { .. } | Op::Describe { .. } => Some(Failure::new(Refusal::Occt {
            operation: silico_protocol::Operation::Draft,
            edges: Vec::new(),
        })),
        _ => None,
    });
    let sides = four();
    let model = published(&engine, &cube_draft(&refs(&sides), "5", "xy", false));
    let error = failed(&model, "d0000001");
    assert!(
        error.message().starts_with("OCCT failed drafting"),
        "{error:?}"
    );
    let described = face_descriptions(engine.kernel());
    assert_eq!(
        described.first(),
        Some(&(1, silico_protocol::DESCRIBE_BATCH))
    );
    let alone: Vec<u32> = described[1..]
        .iter()
        .map(|&(first, count)| {
            assert_eq!(count, 1, "{described:?}");
            first
        })
        .collect();
    let once: BTreeSet<u32> = alone.iter().copied().collect();
    assert_eq!(once.len(), alone.len(), "{described:?}");
    // Every face of the cube's sides' edges: each side, and the top and bottom.
    assert_eq!(once, (1..=6).collect(), "{described:?}");
}

#[test]
fn a_seam_search_whose_batch_hangs_asks_no_face_alone() {
    // A hang isn't asked again for each face: one wait, the batch's, and the draft's own
    // words.
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| {
        matches!(op, Op::Draft { .. }).then(|| {
            Failure::new(Refusal::Occt {
                operation: silico_protocol::Operation::Draft,
                edges: Vec::new(),
            })
        })
    });
    engine.kernel().refuse(|op| {
        matches!(op, Op::Describe { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let sides = four();
    let model = published(&engine, &cube_draft(&refs(&sides), "5", "xy", false));
    let error = failed(&model, "d0000001");
    assert!(
        error.message().starts_with("OCCT failed drafting"),
        "{error:?}"
    );
    assert_eq!(
        face_descriptions(engine.kernel()),
        [(1, silico_protocol::DESCRIBE_BATCH)]
    );
}

#[test]
fn a_seam_search_whose_face_alone_hangs_asks_no_other_face() {
    // Found by review: a batch refused, then a face asked alone that hangs, was followed by
    // every other face asked alone, each another wait for the kernel's timeout. The search
    // ends at the hang: the batch, the first face alone, and the draft's own words.
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| match op {
        Op::Draft { .. } => Some(Failure::new(Refusal::Occt {
            operation: silico_protocol::Operation::Draft,
            edges: Vec::new(),
        })),
        Op::Describe { count, .. } if *count == silico_protocol::DESCRIBE_BATCH => {
            Some(Failure::new(Refusal::Occt {
                operation: silico_protocol::Operation::Other,
                edges: Vec::new(),
            }))
        }
        _ => None,
    });
    engine.kernel().refuse(|op| {
        matches!(op, Op::Describe { count: 1, .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let sides = four();
    let model = published(&engine, &cube_draft(&refs(&sides), "5", "xy", false));
    let error = failed(&model, "d0000001");
    assert!(
        error.message().starts_with("OCCT failed drafting"),
        "{error:?}"
    );
    let described = face_descriptions(engine.kernel());
    assert_eq!(described.len(), 2, "{described:?}");
    assert_eq!(described[0], (1, silico_protocol::DESCRIBE_BATCH));
    assert_eq!(described[1].1, 1, "{described:?}");
}

#[test]
fn a_face_the_kernel_cant_describe_doesnt_hide_a_seam() {
    // Found by review (R4): a batch fails whole for one face the kernel can't describe, which
    // hid every face of it from the seam search. OCCT refuses to build edge 3; the batch is
    // refused, and each face asked alone is described in one plane, so edge 3 joins two
    // faces of one plane: the seam is said, its faces asked alone, once each.
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| match op {
        Op::Draft { .. } => Some(Failure::new(Refusal::DraftBuildRefused {
            status: DraftStatus::EdgeRecomputation,
            problem: Some(ElementRef::edge(3)),
        })),
        Op::Describe { count, .. } if *count == silico_protocol::DESCRIBE_BATCH => {
            Some(Failure::new(Refusal::Occt {
                operation: silico_protocol::Operation::Other,
                edges: Vec::new(),
            }))
        }
        _ => None,
    });
    engine.kernel().answer_instead(|op| {
        let Op::Describe {
            kind: ElementKind::Face,
            count: 1,
            ..
        } = op
        else {
            return None;
        };
        Some(Reply::Described {
            total: 6,
            description: Description {
                faces: vec![plane_face(
                    [0.0, 0.0, -1.0],
                    [0.0; 3],
                    FaceOrientation::Forward,
                )],
                edges: Vec::new(),
                vertices: Vec::new(),
            },
        })
    });
    let sides = four();
    let model = published(&engine, &cube_draft(&refs(&sides), "5", "xy", false));
    let error = failed(&model, "d0000001");
    let edge = map(&model, "p0000001")
        .name(ElementRef::edge(3))
        .map(|name| name.to_string())
        .unwrap();
    assert!(
        error
            .message()
            .starts_with(&format!("the draft can't draft across {edge}: it joins ")),
        "{error:?}"
    );
    let [_, first, second] = error.elements() else {
        panic!("{error:?}")
    };
    let joined = [
        face_number(&model, "p0000001", first),
        face_number(&model, "p0000001", second),
    ];
    assert_eq!(
        face_descriptions(engine.kernel()),
        [
            (1, silico_protocol::DESCRIBE_BATCH),
            (joined[0], 1),
            (joined[1], 1)
        ]
    );
}

#[test]
fn a_failed_draft_of_a_face_past_the_thousandth_asks_the_batch_that_holds_it() {
    // The seam search's batch on a base of more than DESCRIBE_BATCH faces: the plate's hole
    // patterned 40 × 25 times, its last face drafted, and OCCT's exception. Each face the
    // search looks at is asked with the batch of a thousand holding it, from k·1000 + 1,
    // that of the face drafted among them, never the first batch for every face.
    use super::pattern_docs::{direction, linear_as, of, plate_with_hole_at, summary};
    let pattern = with(
        plate_with_hole_at([-47.0, -27.0]),
        &[linear_as(
            "n0000001",
            "q0000002",
            &of("q0000002"),
            &[
                direction("x", "spacing", "2.25", 40),
                direction("y", "spacing", "2", 25),
            ],
            "[]",
        )],
    );
    let probe = published(&engine(), &pattern);
    let faces = summary(&probe, "n0000001").faces;
    assert!(faces > 1000, "{faces}");
    let last = map(&probe, "n0000001")
        .name(ElementRef::face(faces))
        .map(|name| name.to_string())
        .unwrap();
    let engine = engine();
    engine.kernel().refuse_as_worker(|op| {
        matches!(op, Op::Draft { .. }).then(|| {
            Failure::new(Refusal::Occt {
                operation: silico_protocol::Operation::Draft,
                edges: Vec::new(),
            })
        })
    });
    let model = published(
        &engine,
        &with(
            pattern,
            &[draft("d0000001", "n0000001", &[&last], "5", "xy", false)],
        ),
    );
    let error = failed(&model, "d0000001");
    assert!(
        error.message().starts_with("OCCT failed drafting"),
        "{error:?}"
    );
    let batch = silico_protocol::DESCRIBE_BATCH;
    let described: Vec<(u32, u32)> = engine
        .kernel()
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Describe {
                kind: ElementKind::Face,
                first,
                count,
                ..
            } => Some((first, count)),
            _ => None,
        })
        .collect();
    // The rebuild's own description of the pattern's solid asks its faces in batches too,
    // its last one only the faces left ((1001, faces − 1000)); the search's asks a whole
    // batch's worth, DESCRIBE_BATCH, from its start.
    assert_ne!(faces % batch, 0, "{faces}");
    let holding = (faces - 1) / batch * batch + 1;
    assert!(holding > 1000, "{holding}");
    assert!(described.contains(&(holding, batch)), "{described:?}");
    assert!(
        described
            .iter()
            .filter(|&&(_, count)| count == batch)
            .all(|&(first, _)| first % batch == 1),
        "{described:?}"
    );
}
