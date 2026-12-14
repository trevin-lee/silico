//! M6.16 on the real kernel: drafts rebuilt through the document (docs/ports/draft.md,
//! sections 2 and 7.7). Every volume and centre is worked by hand there (t = tan 5°): the
//! 10 mm cube's sides about each neutral plane and each sense, a face neutral plane by name
//! (its outward normal the pull, so the cube's bottom pulls down), a cylinder's side, a
//! square hole's walls, a face drafted again from its own lean, TestDraft's top face, the
//! 20 × 10 block's sides found again after its pad's length changes and `reference_broken`
//! once its sketch's line is gone or a slot cuts it in two (its pieces the candidates), a
//! sloped neutral face, a fillet on a drafted side's top edge that keeps its edge as the
//! draft changes and goes, the drafted solid's names its base's, and each refusal OCCT
//! comes to with its code, parameter, and elements. Sketches are solved as stored, by the
//! fake sketch solver.

use super::close::assert_close;
use super::drafts::{BOTTOM, TOP, block, draft, plane, side, sides};
use super::pattern_docs::{self, failure, map, names, summary, up, with};
use super::sweeps::{circles, id, pad, pocket, rectangle};

use std::f64::consts::PI;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
const HANG: Duration = Duration::from_secs(300);

/// tan 5°.
fn t() -> f64 {
    libm::tan(5.0_f64.to_radians())
}

fn engine() -> Recompute<KernelPool> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    Recompute::new(pool).with_sketches(FakeSketches::new())
}

fn built(features: &[String]) -> Arc<Model> {
    pattern_docs::published(&engine(), features, HANG)
}

fn refs(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

/// The 10 mm cube (`side` 10, from the origin) drafted by `d0000001` as the rest say.
fn cube_draft(faces: &[&str], angle: &str, neutral: &str, reversed: bool) -> Vec<String> {
    with(
        block(10.0, "10"),
        &[draft(
            "d0000001", "p0000001", faces, angle, neutral, reversed,
        )],
    )
}

#[track_caller]
fn volume(model: &Model, feature: &str, want: f64) {
    assert_close(feature, summary(model, feature).volume, want, 1e-9);
}

#[track_caller]
fn centre(model: &Model, feature: &str, want: [f64; 3]) {
    let got = summary(model, feature).center;
    for (axis, (g, w)) in got.iter().zip(want).enumerate() {
        assert!(
            (g - w).abs() < 1e-6,
            "{feature} centre {axis}: got {got:?}, want {want:?}"
        );
    }
}

#[test]
fn the_cubes_sides_drafted_about_xy_narrow_upward_and_reversed_widen() {
    // Section 2's A and A′: ∫₀¹⁰ (10 ∓ 2zt)² dz, 1,000 ∓ 2,000t + 4,000t²/3.
    let four = sides();
    let (t, faces) = (t(), refs(&four));
    let a = built(&cube_draft(&faces, "5", "xy", false));
    volume(&a, "d0000001", 1000.0 - 2000.0 * t + 4000.0 * t * t / 3.0);
    volume(&a, "d0000001", 835.228_361_275_555_2);
    let s = summary(&a, "d0000001");
    assert_eq!([s.faces, s.edges, s.vertices], [6, 12, 8]);
    assert!(s.valid);
    let reversed = built(&cube_draft(&faces, "5", "xy", true));
    volume(&reversed, "d0000001", 1_185.183_015_379_251_4);
}

#[test]
fn a_face_neutral_plane_pulls_along_its_outward_normal() {
    // Section 2's A about the bottom by name: its outward normal is −Z, so each side leans
    // out going up, A′'s solid (where FreeCAD, pulling along the face's surface axis, makes
    // A's); reversed, A's. About the top (outward +Z, B): the top stays 10, the bottom grows,
    // A′'s volume too.
    let four = sides();
    let faces = refs(&four);
    for (neutral, reversed, want) in [
        (BOTTOM, false, 1_185.183_015_379_251_4),
        (BOTTOM, true, 835.228_361_275_555_2),
        (TOP, false, 1_185.183_015_379_251_4),
    ] {
        let model = built(&cube_draft(&faces, "5", neutral, reversed));
        volume(&model, "d0000001", want);
    }
}

#[test]
fn one_side_at_10_degrees_loses_its_wedge_and_a_cylinder_becomes_a_cone() {
    // F: 1,000 − 10 · 10 · 10 tan 10° / 2; G and G′: π(250 ∓ 500t + 1,000t²/3).
    let [_, right, _, _] = sides();
    let f = built(&cube_draft(&[&right], "10", "xy", false));
    volume(&f, "d0000001", 911.836_509_645_767_5);
    let t = t();
    for (reversed, want) in [
        (false, PI * (250.0 - 500.0 * t + 1000.0 * t * t / 3.0)),
        (true, 930.840_563_568_713_6),
    ] {
        let model = built(&[
            circles("s0000001", "xy", &[([0.0, 0.0], 5.0)]),
            pad("p0000001", None, "s0000001", &up("10")),
            draft(
                "d0000001",
                "p0000001",
                &["p0000001.pad.Face(G s0000001.sketch.Edge.ca000001)"],
                "5",
                "xy",
                reversed,
            ),
        ]);
        volume(&model, "d0000001", want);
    }
}

#[test]
fn a_square_holes_walls_widen_along_the_pull() {
    // K: 1,000 − ∫₀¹⁰ (4 + 2zt)² dz = 1,000 − (160 + 800t + 4,000t²/3).
    let walls: Vec<String> = ["na000001", "na000002", "na000003", "na000004"]
        .iter()
        .map(|line| format!("q0000001.pocket.Face(G s0000002.sketch.Edge.{line})"))
        .collect();
    let model = built(&[
        block(10.0, "10")[0].clone(),
        block(10.0, "10")[1].clone(),
        rectangle("s0000002", "xy", [3.0, 3.0], 4.0, 4.0),
        pocket(
            "q0000001",
            "p0000001",
            "s0000002",
            r#"{"type": "through_all", "reversed": true}"#,
        ),
        draft("d0000001", "q0000001", &refs(&walls), "5", "xy", false),
    ]);
    volume(&model, "q0000001", 840.0);
    volume(&model, "d0000001", 759.803_380_851_857_7);
}

#[test]
fn a_face_already_leaning_is_drafted_to_the_angle_not_by_it_and_at_its_own_angle_is_refused() {
    // T: F's solid, its leaning side drafted again: the angle is from the pull (decision 3),
    // so 5° gives 1,000 − 500 tan 5° and 15° 1,000 − 500 tan 15°; at its own 10° OCCT keeps
    // every element, which is refused, naming the face (T2).
    let [_, right, _, _] = sides();
    let again = |angle: &str| {
        with(
            cube_draft(&[&right], "10", "xy", false),
            &[draft("d0000002", "d0000001", &[&right], angle, "xy", false)],
        )
    };
    volume(&built(&again("5")), "d0000002", 956.255_668_237_038);
    volume(&built(&again("15")), "d0000002", 866.025_403_784_438_6);
    let error = failure(&built(&again("10")), "d0000002");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(
        error.message(),
        format!("the draft changes nothing: {right} already makes 10° with the pull")
    );
    assert_eq!(error.parameter(), Some("angle"));
    assert_eq!(error.elements(), [right.as_str()]);
}

#[test]
fn testdrafts_top_reversed_is_1500_and_unreversed_an_invalid_solid() {
    // D: the top turned 45° about its line on x = 0, to z = 10 + x: 1,000 + 10 · 10 · 10/2.
    // D2: to z = 10 − x, meeting the bottom at x = 10, a face of no area: invalid.
    volume(
        &built(&cube_draft(&[TOP], "45", "yz", true)),
        "d0000001",
        1500.0,
    );
    let error = failure(&built(&cube_draft(&[TOP], "45", "yz", false)), "d0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult, "{error:?}");
    assert_eq!(error.feature(), Some("d0000001"));
    assert_eq!(
        error.message(),
        "the kernel's draft of p0000001's solid isn't a valid solid"
    );
}

#[test]
fn testdraft_literally_about_a_datum_plane_on_yz_is_as_about_yz() {
    // FreeCAD's testSimpleDraft drafts about a PartDesign::Plane attached FlatFace to
    // YZ_Plane (TestDraft.py, 44–47 and 69), which D7 writes as it is: a plane offset 0
    // from yz, its normal +X, through the origin. Reversed, 1,500 as about yz itself;
    // unreversed, the same invalid solid.
    let about_plane = |reversed: bool| {
        with(
            block(10.0, "10"),
            &[
                plane("w0000001", "yz", "0", false),
                draft("d0000001", "p0000001", &[TOP], "45", "w0000001", reversed),
            ],
        )
    };
    volume(&built(&about_plane(true)), "d0000001", 1500.0);
    let error = failure(&built(&about_plane(false)), "d0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult, "{error:?}");
    assert_eq!(
        error.message(),
        "the kernel's draft of p0000001's solid isn't a valid solid"
    );
}

#[test]
fn the_unit_cubes_sides_at_45_reversed_make_the_cpp_tests_frustum() {
    // E: each side leans out by 45°, a frustum 1 to 3 a side and 1 tall: (1 + 9 + 3)/3.
    let four = sides();
    let model = built(&with(
        block(1.0, "1"),
        &[draft(
            "d0000001",
            "p0000001",
            &refs(&four),
            "45",
            "xy",
            true,
        )],
    ));
    volume(&model, "d0000001", 13.0 / 3.0);
}

/// The 20 × 10 block padded `length`, its side on the sketch's line `line` (na000002 at
/// x = 20, na000004 at x = 0) drafted 5° about xy.
fn long_side(length: &str, line: &str) -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [0.0, 0.0], 20.0, 10.0),
        pad("p0000001", None, "s0000001", &up(length)),
        draft("d0000001", "p0000001", &[&side(line)], "5", "xy", false),
    ]
}

#[track_caller]
fn broken(model: &Model) -> silico_core::Error {
    let Some(FeatureOutcome::Broken { errors, .. }) = model.outcome(&id("d0000001")) else {
        panic!("{:?}", model.outcome(&id("d0000001")));
    };
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code(), ErrorCode::ReferenceBroken);
    assert_eq!(errors[0].parameter(), Some("faces.0"));
    assert_eq!(errors[0].elements(), [side("na000002").as_str()]);
    errors[0].clone()
}

#[test]
fn a_side_drafted_by_name_is_found_again_after_its_pad_changes_and_broken_once_its_face_goes() {
    // 10 ∫₀ʰ (20 − zt) dz = 10(20h − th²/2) either side; x̄ by hand, 5 ∫₀ʰ (20 − zt)² dz / V
    // for x = 20's, 20 less that for x = 0's: h = 10, 1,956.255668 at x̄ 9.782909 and
    // 10.217091; h = 15, 2,901.575254 at x̄ 9.675627 and 10.324373.
    let t = t();
    for (length, h, line, x) in [
        ("10", 10.0, "na000002", 9.782_909),
        ("15", 15.0, "na000002", 9.675_627),
        ("10", 10.0, "na000004", 10.217_091),
        ("15", 15.0, "na000004", 10.324_373),
    ] {
        let model = built(&long_side(length, line));
        let v = 10.0 * (20.0 * h - t * h * h / 2.0);
        volume(&model, "d0000001", v);
        let got = summary(&model, "d0000001").center;
        assert!((got[0] - x).abs() < 1e-6, "{line} h {h}: {got:?}");
        assert!((got[1] - 5.0).abs() < 1e-9, "{line} h {h}: {got:?}");
    }
    // The sketch's x = 20 line replaced by another (nb000002): its face is gone, and no
    // face of the base is made from it.
    let mut gone = long_side("10", "na000002");
    gone[0] = gone[0].replace("na000002", "nb000002");
    broken(&built(&gone));
    // A slot through the x = 20 side (x 15 to 25, y 4 to 6, through all) cuts it in two: the
    // side's name is gone from the pocket's solid, and its candidates are its two pieces,
    // each named from it.
    let mut slot = long_side("10", "na000002");
    slot.truncate(2);
    slot.extend([
        rectangle("s0000002", "xy", [15.0, 4.0], 10.0, 2.0),
        pocket(
            "q0000001",
            "p0000001",
            "s0000002",
            r#"{"type": "through_all", "reversed": true}"#,
        ),
        draft(
            "d0000001",
            "q0000001",
            &[&side("na000002")],
            "5",
            "xy",
            false,
        ),
    ]);
    let model = built(&slot);
    volume(&model, "q0000001", 2000.0 - 100.0);
    let error = broken(&model);
    let whole = side("na000002");
    let mut pieces: Vec<String> = map(&model, "q0000001")
        .iter()
        .filter(|(element, _)| element.kind == silico_core::kernel::ElementKind::Face)
        .flat_map(|(_, names)| names.iter().map(|name| name.to_string()))
        .filter(|name| name.contains(&whole) && *name != whole)
        .collect();
    pieces.sort();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    let mut candidates = error.candidates().to_vec();
    candidates.sort();
    assert_eq!(candidates, pieces);
}

#[test]
fn two_sides_drafted_about_a_sloped_face_turn_about_their_lines_on_it() {
    // Section 7.7's sloped neutral face: F's solid, its y sides drafted 5° about its leaning
    // x side, whose outward normal (cos 10°, 0, sin 10°) is the pull: 10A − 2 tan 5° · A s̄,
    // A = 100 − 50 tan 10° and s̄ = −4.503910, 983.696711, its centre (4.462714, 5, 4.827155)
    // from the profile's moments.
    let [front, right, back, _] = sides();
    let model = built(&with(
        cube_draft(&[&right], "10", "xy", false),
        &[draft(
            "d0000002",
            "d0000001",
            &[&front, &back],
            "5",
            &right,
            false,
        )],
    ));
    assert_close(
        "sloped",
        summary(&model, "d0000002").volume,
        983.696_711_146_160_2,
        1e-9,
    );
    centre(&model, "d0000002", [4.462_714, 5.0, 4.827_155]);
}

#[test]
fn a_drafted_solids_names_are_its_bases_and_each_drafted_face_leans_from_the_pull() {
    // Section 7.5: every element keeps its base's name. Their count is the base's, none
    // writes `draft`, and the drafted side's name finds the leaning face: a fillet on its
    // top edge below finds that edge.
    let four = sides();
    let model = built(&cube_draft(&refs(&four), "5", "xy", false));
    assert_eq!(
        names(&map(&model, "d0000001")),
        names(&map(&model, "p0000001"))
    );
    assert!(
        names(&map(&model, "d0000001"))
            .iter()
            .all(|(_, name)| !name.contains("draft"))
    );
}

#[test]
fn a_sketch_on_a_drafted_side_lies_on_its_tilt() {
    // Section 7.7: F's x = 10 side drafted 10° about xy turns about its line on xy, (10, y,
    // 0), so a sketch on it lies on the plane of normal n′ = (cos 10°, 0, sin 10°) (n′ · D
    // = sin 10°, 80° from the pull) through that line: n′ · o = 10 cos 10°.
    let [_, right, _, _] = sides();
    let sketch = rectangle("s0000003", "xy", [2.0, 2.0], 2.0, 2.0).replace(
        r#""plane": "xy""#,
        &format!(r#""plane": {{"face": "{right}", "x": "+y", "reversed": false}}"#),
    );
    let model = built(&with(cube_draft(&[&right], "10", "xy", false), &[sketch]));
    let frame = model
        .frame(&id("s0000003"))
        .unwrap_or_else(|| panic!("{:?}", model.outcome(&id("s0000003"))));
    let (x, y) = (frame.x, frame.y);
    let n = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    let ten = 10.0_f64.to_radians();
    let want = [libm::cos(ten), 0.0, libm::sin(ten)];
    for k in 0..3 {
        assert!((n[k] - want[k]).abs() < 1e-9, "{n:?}");
    }
    assert_eq!(x, [0.0, 1.0, 0.0]);
    let o = frame.origin;
    let along = n[0] * o[0] + n[1] * o[1] + n[2] * o[2];
    assert!((along - 10.0 * libm::cos(ten)).abs() < 1e-9, "{o:?}");
}

/// The fillet `f0000001` of radius 1 on the top edge of the cube's x = 10 side, on `base`.
fn top_edge_fillet(base: &str) -> String {
    format!(
        r#"{{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "{base}", "edges": ["p0000001.pad.Edge(G s0000001.sketch.Edge.na000002)"], "radius": 1}}"#
    )
}

#[test]
fn a_fillet_on_a_drafted_sides_top_edge_keeps_its_edge_as_the_draft_changes_and_goes() {
    // Section 7.7, by hand: the top edge's faces meet at 90° + the angle, so the fillet
    // removes 10(cot(45° + a/2) − (90° − a) in radians) of the drafted solid: at 10°,
    // 911.836510 − 1.409679 = 910.426830; at 5°, 1,000 − 500 tan 5° − 10(cot 47.5° −
    // 17π/72) = 954.510006; with no draft, 1,000 − 10(1 − π/4) = 997.853982, its centre on
    // x = 10's top edge's side (4.989727, 5, 4.989727). The fillet takes from x = 10's side,
    // so the drafted solid's centre moves below F's own (4.573390, 4.838854).
    let [_, right, _, _] = sides();
    let at = |angle: &str| {
        with(
            cube_draft(&[&right], angle, "xy", false),
            &[top_edge_fillet("d0000001")],
        )
    };
    let ten = built(&at("10"));
    assert_close("10°", summary(&ten, "f0000001").volume, 910.426_830, 1e-8);
    let c = summary(&ten, "f0000001").center;
    assert!(c[0] < 4.573_390 && c[2] < 4.838_854, "{c:?}");
    let five = built(&at("5"));
    assert_close("5°", summary(&five, "f0000001").volume, 954.510_006, 1e-8);
    let none = built(&with(block(10.0, "10"), &[top_edge_fillet("p0000001")]));
    assert_close(
        "no draft",
        summary(&none, "f0000001").volume,
        1000.0 - 10.0 * (1.0 - PI / 4.0),
        1e-9,
    );
    centre(&none, "f0000001", [4.989_727, 5.0, 4.989_727]);
}

#[test]
fn the_refusals_occt_comes_to_are_the_drafts_with_their_code_parameter_and_elements() {
    let four = sides();
    // J: the top, parallel to xy, has no line on it to turn about.
    let error = failure(&built(&cube_draft(&[TOP], "5", "xy", false)), "d0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(
        error.message(),
        format!(
            "the draft can't draft {TOP}: it's a plane parallel to the neutral plane, so there's no line on it to turn it about"
        )
    );
    assert_eq!(error.parameter(), Some("faces.0"));
    assert_eq!(error.elements(), [TOP]);
    // Section 7.7's face order: the top and the bottom, both parallel to xy, listed either
    // way, name the same one, the bottom (Face5, before the top's Face6 as the kernel numbers
    // them, and so handed to OCCT first), at its own place in `faces`.
    for (faces, at) in [([TOP, BOTTOM], "faces.1"), ([BOTTOM, TOP], "faces.0")] {
        let error = failure(&built(&cube_draft(&faces, "5", "xy", false)), "d0000001");
        assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
        assert_eq!(error.parameter(), Some(at), "{faces:?}: {error:?}");
        assert_eq!(error.elements(), [BOTTOM], "{faces:?}");
    }
    // Q: the sides about xz, pull −Y: the y = 0 and y = 10 sides (faces.0 and faces.2) are
    // parallel to the plane; OCCT is handed the faces in increasing order and refuses the
    // first of them it meets.
    let error = failure(
        &built(&cube_draft(&refs(&four), "5", "xz", false)),
        "d0000001",
    );
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    let at = match error.parameter() {
        Some("faces.0") => 0,
        Some("faces.2") => 2,
        other => panic!("{other:?}: {error:?}"),
    };
    assert_eq!(error.elements(), [four[at].as_str()]);
    assert!(
        error.message().ends_with(
            "it's a plane parallel to the neutral plane, so there's no line on it to turn it about"
        ),
        "{}",
        error.message()
    );
    // L′: the sides at 30°, past atan ½, meet below the top: the build is refused.
    let error = failure(
        &built(&cube_draft(&refs(&four), "30", "xy", false)),
        "d0000001",
    );
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("angle"), "{error:?}");
    assert!(
        error.message().starts_with(
            "the draft can't make p0000001's faces 30° off the pull: OCCT couldn't recompute "
        ),
        "{}",
        error.message()
    );
    assert_eq!(error.elements().len(), 1, "{error:?}");
    // J2, FreeCAD's makeElementDraftTopoShapes through the document: `reversed` still
    // refuses a face OCCT can't add (FreeCAD 1.1.3 retries without it, decision 6). The top
    // and the sides at 5° reversed name the top at its place; the six faces at 45° reversed
    // name the bottom (Face5, handed to OCCT before the top) at its own.
    let mut five = refs(&four);
    five.push(TOP);
    let error = failure(&built(&cube_draft(&five, "5", "xy", true)), "d0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("faces.4"), "{error:?}");
    assert_eq!(error.elements(), [TOP]);
    assert_eq!(
        error.message(),
        format!(
            "the draft can't draft {TOP}: it's a plane parallel to the neutral plane, so there's no line on it to turn it about"
        )
    );
    let mut six = five.clone();
    six.push(BOTTOM);
    let error = failure(&built(&cube_draft(&six, "45", "xy", true)), "d0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("faces.5"), "{error:?}");
    assert_eq!(error.elements(), [BOTTOM]);
}

#[test]
fn a_side_whose_top_edge_is_filleted_is_refused_naming_the_fillet_its_tangent_chain_reaches() {
    // Section 2's I through the document: x = 10's side, its top edge filleted, drafted about
    // xy. Its tangent chain reaches the fillet, a cylinder along y, across the pull, which
    // OCCT blames; the words say so from the fillet's description, naming both faces.
    let [_, right, _, _] = sides();
    let model = built(&with(
        block(10.0, "10"),
        &[
            top_edge_fillet("p0000001"),
            draft("d0000001", "f0000001", &[&right], "5", "xy", false),
        ],
    ));
    let error = failure(&model, "d0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.parameter(), Some("faces.0"), "{error:?}");
    let [listed, reached] = error.elements() else {
        panic!("{error:?}");
    };
    assert_eq!(listed, &right);
    assert_ne!(reached, &right);
    assert_eq!(
        error.message(),
        format!(
            "the draft can't draft {right}: {reached} is tangent to it, so it's drafted too, and it's a cylinder whose axis isn't the pull"
        )
    );
}
