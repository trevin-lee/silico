//! /break-it on the hole (M6.12 D1, docs/ports/hole.md, section 7): hostile values, hostile
//! files, hostile names, and hostile sketches, on the gate, the section the core draws, the
//! name grammar's roles, and the fake kernel's rebuild. A test that breaks the code is kept
//! failing with a `// BREAKS:` comment; one that passes stays as protection.

use std::sync::Arc;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::document::{
    Angle, DepthTo, DrillPoint, FeatureId, HoleExtent, HoleHead, Length, read, validate, write,
};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::hole::{End, Section, blind_refused, section, through, values_refused};
use silico_core::kernel::{Op, Placement};
use silico_core::naming::{Maker, Name, OpCode, PrimitiveKind, Role};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};
use silico_protocol::{LENGTH_TOLERANCE, SketchPlane};

use super::holes::{
    NONE, at, counterbore, countersink, flat, hole, pointed, points, through as through_all,
};
use super::pattern_docs::{down, failure, with};
use super::sweeps::{document, pad, rectangle};

// ---------------------------------------------------------------------------------------
// Geometry of a section: is what the gate passes a polygon OCCT can take?
// ---------------------------------------------------------------------------------------

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The least distance from `p` to the segment `a`–`b`.
fn to_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = sub(b, a);
    let length2 = dot(ab, ab);
    let t = if length2 == 0.0 {
        0.0
    } else {
        (dot(sub(p, a), ab) / length2).clamp(0.0, 1.0)
    };
    let q = [a[0] + t * ab[0], a[1] + t * ab[1]];
    let d = sub(p, q);
    dot(d, d).sqrt()
}

/// Whether the segments `a`–`b` and `c`–`d` cross or touch.
fn meet(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let d1 = cross(sub(b, a), sub(c, a));
    let d2 = cross(sub(b, a), sub(d, a));
    let d3 = cross(sub(d, c), sub(a, c));
    let d4 = cross(sub(d, c), sub(b, c));
    (d1 * d2 < 0.0) && (d3 * d4 < 0.0)
}

/// What's wrong with `section` as a polygon at OCCT's tolerance, if anything: a point
/// within 1e-7 mm of a curve it isn't an end of (OCCT takes the two as touching, so the
/// loop touches itself), or two curves that cross. Plus the faces request's own check.
///
/// But one: a countersink whose cone is less than 1e-7 deep, its `sink_step` within the
/// tolerance of `top`, which the real kernel builds right, valid and removing what it should
/// (silico-kernel's `adversarial_hole_documents`, a ⌀6.2 countersink at 179.9999° and one
/// 2 nm wider than its hole at 170°): it isn't counted.
fn unsound(section: &Section) -> Option<String> {
    if let Err(e) = section.faces(SketchPlane::Xy).check() {
        return Some(format!("the faces request refuses it: {}", e.message));
    }
    let n = section.points.len();
    let at = |i: usize| section.points[i % n].1;
    for k in 0..n {
        for i in 0..n {
            // Curve i runs from point i to point i + 1: skip the two point k is an end of.
            if i == k || (i + 1) % n == k {
                continue;
            }
            let distance = to_segment(at(k), at(i), at(i + 1));
            let shallow_sink =
                section.points[k].0 == Role::SinkStep && section.curves[i] == Role::Top;
            if distance <= LENGTH_TOLERANCE && !shallow_sink {
                return Some(format!(
                    "point {:?} {:?} is {distance:e} mm from curve {:?} ({:?} to {:?}), within OCCT's 1e-7",
                    section.points[k].0,
                    at(k),
                    section.curves[i],
                    at(i),
                    at(i + 1)
                ));
            }
        }
    }
    for i in 0..n {
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if meet(at(i), at(i + 1), at(j), at(j + 1)) {
                return Some(format!(
                    "curves {:?} and {:?} cross",
                    section.curves[i], section.curves[j]
                ));
            }
        }
    }
    None
}

/// Whether the gate passes a blind hole of these values (its values alone, then as they
/// draw together), as `document::validate` runs the two.
fn gate_passes(diameter: Length, head: HoleHead, depth: Length, drill_point: DrillPoint) -> bool {
    let extent = HoleExtent::Blind {
        depth,
        drill_point,
        reversed: false,
    };
    values_refused("h0000001", diameter, head, extent).is_empty()
        && blind_refused("h0000001", diameter, head, depth, drill_point).is_none()
}

const NM: i64 = 1_000_000;
const KM_NM: i64 = 1_000_000_000_000;
const HALF_TURN: i64 = 180_000_000_000;

/// Lengths in nanometres, biased to the edges: a nanometre or two, OCCT's tolerance and
/// either side of it, everyday sizes, and a kilometre.
fn length_nm() -> impl Strategy<Value = i64> {
    prop_oneof![
        3 => 1i64..=3,
        2 => 99i64..=101,
        2 => 400i64..=600,
        4 => (1i64..=50).prop_map(|k| k * NM / 2),
        2 => 1i64..=KM_NM,
        1 => (KM_NM - 3)..=KM_NM,
    ]
}

/// How much wider a head is than its hole, in nanometres, biased as [`length_nm`].
fn wider_nm() -> impl Strategy<Value = i64> {
    prop_oneof![
        3 => 1i64..=3,
        2 => 99i64..=101,
        2 => 199i64..=201,
        4 => (1i64..=20).prop_map(|k| k * NM / 2),
        1 => 1i64..=KM_NM / 2,
    ]
}

/// Cone angles in nanodegrees: near nothing, everyday ones, and near half a turn.
fn cone_ndeg() -> impl Strategy<Value = i64> {
    prop_oneof![
        2 => 1i64..=1_000,
        3 => prop::sample::select(vec![60_000_000_000i64, 82_000_000_000, 90_000_000_000, 100_000_000_000, 118_000_000_000, 120_000_000_000]),
        3 => (HALF_TURN - 1_000_000)..HALF_TURN,
        2 => (HALF_TURN - 1_000)..HALF_TURN,
        1 => 1i64..HALF_TURN,
    ]
}

fn head() -> impl Strategy<Value = (u8, i64, i64)> {
    prop_oneof![
        1 => Just((0u8, 0i64, 0i64)),
        2 => (wider_nm(), length_nm()).prop_map(|(w, d)| (1u8, w, d)),
        3 => (wider_nm(), cone_ndeg()).prop_map(|(w, a)| (2u8, w, a)),
    ]
}

fn make_head(diameter: i64, (form, a, b): (u8, i64, i64)) -> HoleHead {
    match form {
        0 => HoleHead::None,
        1 => HoleHead::Counterbore {
            diameter: Length::from_nm(diameter.saturating_add(a)),
            depth: Length::from_nm(b),
        },
        _ => HoleHead::Countersink {
            diameter: Length::from_nm(diameter.saturating_add(a)),
            angle: Angle::from_ndeg(b),
        },
    }
}

fn drill() -> impl Strategy<Value = DrillPoint> {
    prop_oneof![
        1 => Just(DrillPoint::Flat),
        2 => (cone_ndeg(), any::<bool>()).prop_map(|(a, tip)| DrillPoint::Angle {
            angle: Angle::from_ndeg(a),
            depth_to: if tip { DepthTo::Tip } else { DepthTo::Shoulder },
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, max_global_rejects: 1_000_000, failure_persistence: None, ..ProptestConfig::default() })]

    /// Every blind hole the gate passes draws a section OCCT can take: no point within its
    /// tolerance of a curve it isn't an end of, and no curves crossing (section 7.3: "every
    /// refusal of a blind hole's values is the gate's").
    #[test]
    fn prop_every_blind_hole_the_gate_passes_draws_a_sound_section(
        diameter in length_nm(),
        head in head(),
        depth in length_nm(),
        drill_point in drill(),
    ) {
        let head = make_head(diameter, head);
        let depth = Length::from_nm(depth);
        let diameter = Length::from_nm(diameter);
        prop_assume!(gate_passes(diameter, head, depth, drill_point));
        let drawn = section(diameter, head, End::Blind { depth, drill_point });
        prop_assert_eq!(drawn.points.len(), drawn.curves.len());
        if let Some(why) = unsound(&drawn) {
            prop_assert!(false, "{:?} {:?} {:?} {:?}: {}", diameter, head, depth, drill_point, why);
        }
    }

    /// Every through-all section `hole::through` accepts is sound too, for any through-all
    /// length the rebuild could work out.
    // Broke until `through` checked its section as `blind_refused` does, as
    // `a_through_all_section_too_thin_to_be_a_face_is_refused_in_a_holes_words` did:
    // `through` checks the head against the length only, never the faces request's own
    // rules, so a nanometre hole under a wide, nearly flat countersink (⌀1 nm, ⌀0.5 mm at
    // 179.999999°, 1 mm through) is drawn and left for the faces request to refuse.
    #[test]
    fn prop_every_through_all_section_accepted_is_sound(
        diameter in length_nm(),
        head in head(),
        length in prop_oneof![1 => 1e-3f64..1e-2, 3 => 1e-2f64..1e3, 1 => 1e3f64..=1e6],
    ) {
        let head = make_head(diameter, head);
        let diameter = Length::from_nm(diameter);
        let extent = HoleExtent::ThroughAll { reversed: false };
        prop_assume!(values_refused("h0000001", diameter, head, extent).is_empty());
        if let Ok(drawn) = through("h0000001", diameter, head, length)
            && let Some(why) = unsound(&drawn)
        {
            prop_assert!(false, "{:?} {:?} {}: {}", diameter, head, length, why);
        }
    }
}

#[test]
fn a_through_all_section_too_thin_to_be_a_face_is_refused_in_a_holes_words() {
    // A micron-sized base (a cube 1 µm a side: through all of it is 2.02 · √3 µm, 3.5e-6
    // mm), a ⌀1 nm hole with a ⌀100 nm countersink at 179.999°: `hole::through` draws it,
    // but its profile encloses 1.8e-12 mm² against a 1.1e-4 mm perimeter, which the faces
    // request refuses.
    // Broke until `through` checked its section: it returned the section (no `unbuildable`
    // check, as `blind_refused`
    // has), so the refusal reaches the rebuild as the faces request's words ("region 1's
    // outer loop encloses no area to speak of") rather than the hole's, at `diameter`.
    let diameter = Length::from_nm(1);
    let head = HoleHead::Countersink {
        diameter: Length::from_nm(100),
        angle: Angle::from_ndeg(179_999_000_000),
    };
    assert!(
        values_refused(
            "h0000001",
            diameter,
            head,
            HoleExtent::ThroughAll { reversed: false }
        )
        .is_empty()
    );
    if let Ok(drawn) = through("h0000001", diameter, head, 3.5e-6) {
        assert_eq!(unsound(&drawn), None);
    }
}

#[test]
fn every_value_at_its_limits_is_refused_or_drawn_sound() {
    // The edges of every range, exactly: one nanometre, a kilometre and one past it, an
    // angle of one nanodegree and half a turn less one. Each either refused by the gate, or
    // drawn sound.
    let lengths = [1, 2, 100, 101, NM, KM_NM - 1, KM_NM];
    let angles = [1, 2, 90_000_000_000, HALF_TURN - 2, HALF_TURN - 1];
    let mut drawn = 0;
    let mut bad = Vec::new();
    for &d in &lengths {
        for &depth in &lengths {
            let mut heads = vec![HoleHead::None];
            for &w in &[1i64, 2, 200, NM] {
                for &c in &lengths {
                    heads.push(HoleHead::Counterbore {
                        diameter: Length::from_nm(d.saturating_add(w)),
                        depth: Length::from_nm(c),
                    });
                }
                for &a in &angles {
                    heads.push(HoleHead::Countersink {
                        diameter: Length::from_nm(d.saturating_add(w)),
                        angle: Angle::from_ndeg(a),
                    });
                }
            }
            let mut ends = vec![DrillPoint::Flat];
            for &a in &angles {
                for depth_to in DepthTo::ALL {
                    ends.push(DrillPoint::Angle {
                        angle: Angle::from_ndeg(a),
                        depth_to,
                    });
                }
            }
            for &head in &heads {
                for &drill_point in &ends {
                    let (diameter, depth) = (Length::from_nm(d), Length::from_nm(depth));
                    if !gate_passes(diameter, head, depth, drill_point) {
                        continue;
                    }
                    drawn += 1;
                    let section = section(diameter, head, End::Blind { depth, drill_point });
                    if let Some(why) = unsound(&section) {
                        bad.push(format!(
                            "{diameter:?} {head:?} {depth:?} {drill_point:?}: {why}"
                        ));
                    }
                }
            }
        }
    }
    assert!(drawn > 100, "{drawn}");
    assert!(
        bad.is_empty(),
        "{} of {drawn} unsound, e.g. {:#?}",
        bad.len(),
        &bad[..bad.len().min(3)]
    );
}

#[test]
fn a_kilometre_deep_hole_its_drill_point_to_the_tip_is_drawn_within_a_kilometre() {
    // To the tip, the apex sits at exactly the depth: a kilometre deep is allowed, and the
    // section's lowest point is a kilometre down, within the faces request's range.
    let diameter = Length::from_nm(6 * NM);
    let depth = Length::from_nm(KM_NM);
    let drill_point = DrillPoint::Angle {
        angle: Angle::from_ndeg(118_000_000_000),
        depth_to: DepthTo::Tip,
    };
    assert!(gate_passes(diameter, HoleHead::None, depth, drill_point));
    let drawn = section(diameter, HoleHead::None, End::Blind { depth, drill_point });
    assert_eq!(unsound(&drawn), None);
    let deepest = drawn.points.iter().map(|(_, p)| p[1]).fold(0.0, f64::max);
    assert_eq!(deepest, 1e6);
}

// ---------------------------------------------------------------------------------------
// Hostile files: every hostile value is a structured refusal naming the hole's field.
// ---------------------------------------------------------------------------------------

/// The plate, a one-point sketch, and the hole whose text is `hole`.
fn plate_and(hole_text: &str) -> String {
    let features = [
        rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
        pad("p0000001", None, "s0000001", &down("10")),
        at("s0000002", "xy", &[[0.0, 0.0]]),
        hole_text.to_owned(),
    ];
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    document(&texts)
}

/// The refusal of a document, by the reader or the gate.
fn refusal(text: &str) -> silico_core::Error {
    match read(text.as_bytes()) {
        Err(error) => error,
        Ok(document) => match validate(&document) {
            Err(invalid) => invalid.errors()[0].clone(),
            Ok(()) => panic!("accepted: {text}"),
        },
    }
}

#[test]
fn hostile_hole_fields_are_each_refused_naming_the_hole_and_its_field() {
    let h = |diameter: &str, head: &str, extent: &str| {
        hole("h0000001", "p0000001", "s0000002", diameter, head, extent)
    };
    let blind = flat("10", false);
    for (what, text, field) in [
        (
            "a diameter as a string",
            h(r#""6""#, NONE, &blind),
            "diameter",
        ),
        (
            "a diameter below a nanometre",
            h("0.0000001", NONE, &blind),
            "diameter",
        ),
        ("a diameter past f64", h("1e400", NONE, &blind), "diameter"),
        (
            "a diameter of minus zero",
            h("-0", NONE, &blind),
            "diameter",
        ),
        ("a negative diameter", h("-6", NONE, &blind), "diameter"),
        ("a diameter of null", h("null", NONE, &blind), "diameter"),
        (
            "no head type",
            h("6", r#"{"diameter": 8, "depth": 1}"#, &blind),
            "head",
        ),
        (
            "an unknown head type",
            h(
                "6",
                r#"{"type": "counterdrill", "diameter": 8, "depth": 1}"#,
                &blind,
            ),
            "head",
        ),
        (
            "a head none with a depth",
            h("6", r#"{"type": "none", "depth": 1}"#, &blind),
            "head",
        ),
        (
            "a counterbore without its depth",
            h("6", r#"{"type": "counterbore", "diameter": 8}"#, &blind),
            "head",
        ),
        (
            "a counterbore with an angle",
            h(
                "6",
                r#"{"type": "counterbore", "diameter": 8, "depth": 1, "angle": 90}"#,
                &blind,
            ),
            "head",
        ),
        (
            "a countersink with a depth",
            h(
                "6",
                r#"{"type": "countersink", "diameter": 8, "angle": 90, "depth": 1}"#,
                &blind,
            ),
            "head",
        ),
        ("a head that's an array", h("6", r#"[]"#, &blind), "head"),
        (
            "a head type in capitals",
            h("6", r#"{"type": "None"}"#, &blind),
            "head",
        ),
        (
            "a countersink of 180°",
            h("6", &countersink("8", "180"), &blind),
            "head.angle",
        ),
        (
            "a countersink of 0°",
            h("6", &countersink("8", "0"), &blind),
            "head.angle",
        ),
        (
            "a countersink of a negative angle",
            h("6", &countersink("8", "-90"), &blind),
            "head.angle",
        ),
        (
            "a countersink as wide as its hole",
            h("6", &countersink("6", "90"), &blind),
            "head.diameter",
        ),
        (
            "a counterbore narrower than its hole",
            h("6", &counterbore("5.999999", "1"), &blind),
            "head.diameter",
        ),
        (
            "a counterbore of no depth",
            h("6", &counterbore("8", "0"), &blind),
            "head.depth",
        ),
        (
            "a counterbore past a kilometre wide",
            h("6", &counterbore("1000000.000001", "1"), &blind),
            "head.diameter",
        ),
        (
            "a through-all hole with a depth",
            h(
                "6",
                NONE,
                r#"{"type": "through_all", "depth": 10, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a through-all hole with a drill point",
            h(
                "6",
                NONE,
                r#"{"type": "through_all", "drill_point": {"type": "flat"}, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a through-all hole without reversed",
            h("6", NONE, r#"{"type": "through_all"}"#),
            "extent",
        ),
        (
            "a blind hole without a drill point",
            h(
                "6",
                NONE,
                r#"{"type": "blind", "depth": 10, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a reversed that's a string",
            h("6", NONE, r#"{"type": "through_all", "reversed": "false"}"#),
            "extent",
        ),
        (
            "an unknown extent type",
            h("6", NONE, r#"{"type": "up_to_face", "reversed": false}"#),
            "extent",
        ),
        (
            "a drill point to the middle",
            h(
                "6",
                NONE,
                r#"{"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118, "depth_to": "middle"}, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a drill point to the Tip",
            h(
                "6",
                NONE,
                r#"{"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118, "depth_to": "Tip"}, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a drill point without depth_to",
            h(
                "6",
                NONE,
                r#"{"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118}, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a flat drill point with an angle",
            h(
                "6",
                NONE,
                r#"{"type": "blind", "depth": 10, "drill_point": {"type": "flat", "angle": 118}, "reversed": false}"#,
            ),
            "extent",
        ),
        (
            "a drill point of 180°",
            h("6", NONE, &pointed("10", "180", "tip", false)),
            "extent.drill_point.angle",
        ),
        (
            "a drill point of 0°",
            h("6", NONE, &pointed("10", "0", "shoulder", false)),
            "extent.drill_point.angle",
        ),
        (
            "a blind depth of 0",
            h("6", NONE, &flat("0", false)),
            "extent.depth",
        ),
        (
            "a blind depth past a kilometre",
            h("6", NONE, &flat("1000000.000001", false)),
            "extent.depth",
        ),
        (
            "a drill point taller than its depth, to the tip",
            h("6", NONE, &pointed("1", "118", "tip", false)),
            "extent.depth",
        ),
        (
            "a drill point whose tip passes a kilometre",
            h("6", NONE, &pointed("1000000", "118", "shoulder", false)),
            "extent.drill_point.angle",
        ),
        (
            "a counterbore exactly as deep as its hole",
            h("6", &counterbore("8", "10"), &blind),
            "head.depth",
        ),
        (
            "a counterbore 1e-7 short of its hole's depth",
            h("6", &counterbore("8", "9.9999999"), &blind),
            "head.depth",
        ),
    ] {
        let error = refusal(&plate_and(&text));
        let said = format!(
            "{} {:?} {}",
            error.message(),
            error.parameter(),
            error.feature().unwrap_or_default()
        );
        assert!(
            said.contains(field) || error.parameter().is_some_and(|p| p.starts_with(field)),
            "{what}: {said}"
        );
        assert!(
            error.feature() == Some("h0000001") || error.message().contains("h0000001"),
            "{what}: names no hole: {said}"
        );
    }
}

#[test]
fn a_holes_base_or_sketch_naming_itself_a_later_feature_or_nothing_is_refused() {
    let doc = |hole_text: String, after: &[String]| {
        let mut features = vec![
            rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
            pad("p0000001", None, "s0000001", &down("10")),
            at("s0000002", "xy", &[[0.0, 0.0]]),
            hole_text,
        ];
        features.extend(after.iter().cloned());
        let texts: Vec<&str> = features.iter().map(String::as_str).collect();
        document(&texts)
    };
    let later_sketch = at("s0000009", "xy", &[[1.0, 1.0]]);
    let later_box = super::sweeps::box_at("k0000009", [0.0, 0.0, 0.0], 1.0, 1.0, 1.0);
    for (what, base, sketch, after, parameter) in [
        ("its base itself", "h0000001", "s0000002", vec![], "base"),
        (
            "its sketch itself",
            "p0000001",
            "h0000001",
            vec![],
            "sketch",
        ),
        (
            "a sketch after it",
            "p0000001",
            "s0000009",
            vec![later_sketch.clone()],
            "sketch",
        ),
        (
            "a base after it",
            "k0000009",
            "s0000002",
            vec![later_box.clone()],
            "base",
        ),
        ("no such base", "z0000009", "s0000002", vec![], "base"),
        ("no such sketch", "p0000001", "z0000009", vec![], "sketch"),
        (
            "its base its sketch",
            "s0000002",
            "s0000002",
            vec![],
            "base",
        ),
        (
            "a base that's a sketch it doesn't drill",
            "s0000001",
            "s0000002",
            vec![],
            "base",
        ),
    ] {
        let text = doc(
            hole("h0000001", base, sketch, "6", NONE, &through_all(false)),
            &after,
        );
        let error = refusal(&text);
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{what}: {error:?}");
        assert_eq!(error.parameter(), Some(parameter), "{what}: {error:?}");
        assert_eq!(error.feature(), Some("h0000001"), "{what}: {error:?}");
    }
}

#[test]
fn a_sketch_of_curves_whose_every_point_is_construction_fails_the_hole_but_one_lone_point_is_a_hole()
 {
    // A circle and a line, every point construction: no hole point, taken by the gate and
    // refused by the rebuild at `sketch` (Fable's ruling FQ1b). The same with one lone point
    // that isn't: one hole.
    let sketch = |lone: bool| {
        let extra = if lone {
            r#", {"id": "pz000001", "x": 5, "y": 5, "construction": false}"#
        } else {
            ""
        };
        format!(
            r#"{{"id": "s0000002", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{{"id": "pa000001", "x": 0, "y": 0, "construction": true}}, {{"id": "pa000002", "x": 10, "y": 0, "construction": true}}{extra}], "lines": [{{"id": "na000001", "from": "pa000001", "to": "pa000002", "construction": false}}], "circles": [{{"id": "ca000001", "center": "pa000001", "radius": 3, "construction": false}}], "arcs": [], "constraints": []}}"#
        )
    };
    let features = |lone| {
        [
            rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
            pad("p0000001", None, "s0000001", &down("10")),
            sketch(lone),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through_all(false),
            ),
        ]
    };
    for lone in [false, true] {
        let texts = features(lone);
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        validate(&read(document(&texts).as_bytes()).unwrap()).unwrap();
        let model = published(&engine(), &features(lone));
        let hole = FeatureId::new("h0000001").unwrap();
        if lone {
            assert!(
                matches!(model.outcome(&hole), Some(FeatureOutcome::Built { .. })),
                "{:?}",
                model.outcome(&hole)
            );
        } else {
            let error = failure(&model, "h0000001");
            assert_eq!(error.parameter(), Some("sketch"), "{error:?}");
            assert!(
                error.message().ends_with("and all of its points are"),
                "{error:?}"
            );
        }
    }
}

// ---------------------------------------------------------------------------------------
// Canonical form: written, read again, and written again, byte for byte.
// ---------------------------------------------------------------------------------------

fn number(nm: i64, decimals: u32) -> String {
    let scale = 10i64.pow(decimals);
    let (whole, frac) = (nm / scale, nm % scale);
    if frac == 0 {
        format!("{whole}")
    } else {
        let digits = format!("{frac:0width$}", width = decimals as usize);
        format!("{whole}.{}", digits.trim_end_matches('0'))
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, failure_persistence: None, ..ProptestConfig::default() })]

    /// Any hole, written in canonical form and read again, is the same hole, and its form
    /// written again is the same bytes, whatever the gate makes of its values.
    #[test]
    fn prop_a_hole_written_and_read_again_is_the_same_bytes(
        diameter in 1i64..=KM_NM,
        head in head(),
        depth in 1i64..=KM_NM,
        drill_point in drill(),
        through_all in any::<bool>(),
        reversed in any::<bool>(),
    ) {
        let head = make_head(diameter, head);
        let head_text = match head {
            HoleHead::None => NONE.to_owned(),
            HoleHead::Counterbore { diameter, depth } => counterbore(&number(diameter.nm(), 6), &number(depth.nm(), 6)),
            HoleHead::Countersink { diameter, angle } => countersink(&number(diameter.nm(), 6), &number(angle.ndeg(), 9)),
        };
        let extent_text = if through_all {
            through_all_text(reversed)
        } else {
            match drill_point {
                DrillPoint::Flat => flat(&number(depth, 6), reversed),
                DrillPoint::Angle { angle, depth_to } => pointed(&number(depth, 6), &number(angle.ndeg(), 9), depth_to.as_str(), reversed),
            }
        };
        let text = plate_and(&hole("h0000001", "p0000001", "s0000002", &number(diameter, 6), &head_text, &extent_text));
        let first = read(text.as_bytes()).unwrap();
        let written = write(&first).unwrap();
        let again = read(written.as_bytes()).unwrap();
        prop_assert_eq!(&first, &again);
        prop_assert_eq!(written, write(&again).unwrap());
    }
}

fn through_all_text(reversed: bool) -> String {
    through_all(reversed)
}

// ---------------------------------------------------------------------------------------
// Names: hostile text never panics, and what reads writes back byte for byte.
// ---------------------------------------------------------------------------------------

fn makers(id: &FeatureId) -> Option<Maker> {
    match id.as_str() {
        "h0000001" | "h0000002" => Some(Maker::By(OpCode::Hole)),
        "s0000001" | "s0000003" => Some(Maker::By(OpCode::Sketch)),
        "p0000001" => Some(Maker::By(OpCode::Pad)),
        "c0000001" => Some(Maker::By(OpCode::Cut)),
        "f0000001" => Some(Maker::By(OpCode::Fillet)),
        "t0000001" => Some(Maker::By(OpCode::PolarPattern)),
        "b0000001" => Some(Maker::Itself(PrimitiveKind::Box)),
        _ => None,
    }
}

const SEEDS: [&str; 8] = [
    "h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d)",
    "h0000001.hole.Edge(G p0000001.pad.Face(G s0000001.sketch.Face1), G h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d))",
    "h0000001.hole.Edge(M1/2 h0000001.hole.Edge(G sink_rim s0000003.sketch.Vertex.0a1b2c3d))",
    "h0000001.hole.Vertex(G apex s0000003.sketch.Vertex.0a1b2c3d)",
    "f0000001.fillet.Face(G h0000001.hole.Edge(G rim s0000003.sketch.Vertex.0a1b2c3d))",
    "t0000001.polar_pattern.Face(C2 h0000001.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d))",
    "h0000002.hole.Edge(G h0000001.hole.Face(G tip s0000003.sketch.Vertex.0a1b2c3d), G h0000002.hole.Face(G wall s0000003.sketch.Vertex.0a1b2c3d))",
    "h0000001.hole.Edge(G tip_shoulder s0000003.sketch.Vertex.zzzzzzzz)",
];

/// Words a mutation drops in: every role, near misses, and the grammar's own pieces.
const WORDS: [&str; 34] = [
    "top ",
    "bore_wall ",
    "bore_floor ",
    "sink ",
    "wall ",
    "floor ",
    "tip ",
    "axis ",
    "center ",
    "rim ",
    "bore_rim ",
    "bore_corner ",
    "bore_step ",
    "sink_rim ",
    "sink_step ",
    "shoulder ",
    "tip_shoulder ",
    "bottom ",
    "apex ",
    "_ ",
    "wall",
    " ",
    "  ",
    "G ",
    "M1/2 ",
    "I ",
    "C1 ",
    "(",
    ")",
    ", ",
    ".hole.",
    ".sketch.Vertex.",
    "wall wall ",
    "\u{e9} ",
];

fn mutated() -> impl Strategy<Value = String> {
    (
        prop::sample::select(SEEDS.to_vec()),
        prop::collection::vec(
            (
                0usize..400,
                0u8..3,
                prop::sample::select(WORDS.to_vec()),
                0usize..12,
            ),
            1..4,
        ),
    )
        .prop_map(|(seed, edits)| {
            let mut text = seed.to_owned();
            for (at, how, word, length) in edits {
                let mut at = at % (text.len() + 1);
                while !text.is_char_boundary(at) {
                    at -= 1;
                }
                match how {
                    0 => text.insert_str(at, word),
                    1 => {
                        let mut end = (at + length).min(text.len());
                        while !text.is_char_boundary(end) {
                            end -= 1;
                        }
                        text.replace_range(at..end, "");
                    }
                    _ => {
                        let mut end = (at + length).min(text.len());
                        while !text.is_char_boundary(end) {
                            end -= 1;
                        }
                        text.replace_range(at..end, word);
                    }
                }
            }
            text
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 20000, failure_persistence: None, ..ProptestConfig::default() })]

    /// A hole's name, mangled: read without a panic, and anything read writes back as the
    /// text it was read from (the grammar has one spelling of each name).
    #[test]
    fn prop_a_mangled_holes_name_never_panics_and_reads_only_its_one_spelling(text in mutated()) {
        if let Ok(name) = Name::parse(&text, &makers) {
            prop_assert_eq!(name.to_string(), text);
        }
    }
}

#[test]
fn each_role_reads_under_exactly_the_kinds_its_sweep_makes() {
    // Every role, under every kind and relation, under `hole`: read exactly when it's one
    // the grammar names and its sweep makes that kind; and never under `pocket`.
    for role in Role::ALL {
        for kind in ["Face", "Edge", "Vertex"] {
            for relation in ["G", "M", "G1/2"] {
                let text = format!(
                    "h0000001.hole.{kind}({relation} {} s0000003.sketch.Vertex.0a1b2c3d)",
                    role.word()
                );
                let read = Name::parse(&text, &makers);
                let element = match kind {
                    "Face" => silico_core::kernel::ElementKind::Face,
                    "Edge" => silico_core::kernel::ElementKind::Edge,
                    _ => silico_core::kernel::ElementKind::Vertex,
                };
                let should = Role::NAMED.contains(&role) && role.makes(element);
                assert_eq!(read.is_ok(), should, "{text}: {read:?}");
                if let Ok(name) = read {
                    assert_eq!(name.to_string(), text);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// The rebuild on the fake kernel: hostile sketches.
// ---------------------------------------------------------------------------------------

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(120))
}

fn plate() -> Vec<String> {
    vec![
        rectangle("s0000001", "xy", [-500.0, -500.0], 1000.0, 1000.0),
        pad("p0000001", None, "s0000001", &down("10")),
    ]
}

fn grid(n: usize) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            [
                -400.0 + 25.0 * (i % 32) as f64,
                -400.0 + 25.0 * (i / 32) as f64,
            ]
        })
        .collect()
}

/// Every copies request sent: its placements and whether it cut its tool.
fn cuts(kernel: &FakeKernel) -> Vec<(Vec<Placement>, bool)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Copies {
                placements,
                with_tool,
                ..
            } => Some((placements, with_tool)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_most_points_a_sketch_takes_build_in_one_cut_and_one_more_is_the_sketchs_refusal() {
    // The sketch solver takes 1024 unknowns, two a point: 512 points, so a hole's own cap of
    // 1,000 (section 7.2) is never reached; a sketch of 513 is refused as a sketch.
    let engine = engine();
    let started = Instant::now();
    let model = published(
        &engine,
        &with(
            plate(),
            &[
                at("s0000002", "xy", &grid(512)),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through_all(false),
                ),
            ],
        ),
    );
    assert!(
        matches!(
            model.outcome(&super::sweeps::id("h0000001")),
            Some(FeatureOutcome::Built { .. })
        ),
        "{:?}",
        model.outcome(&super::sweeps::id("h0000001"))
    );
    let sent = cuts(engine.kernel());
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0.len(), 511);
    assert!(sent[0].1);
    assert!(
        started.elapsed() < Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    let features = with(
        plate(),
        &[
            at("s0000002", "xy", &grid(513)),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "6",
                NONE,
                &through_all(false),
            ),
        ],
    );
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let error = refusal(&document(&texts));
    assert_eq!(error.feature(), Some("s0000002"), "{error:?}");
}

#[test]
fn the_most_points_all_at_one_place_are_refused_quickly_naming_the_first_two() {
    let engine = engine();
    let started = Instant::now();
    let model = published(
        &engine,
        &with(
            plate(),
            &[
                at("s0000002", "xy", &vec![[1.0, 2.0]; 512]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through_all(false),
                ),
            ],
        ),
    );
    let error = failure(&model, "h0000001");
    assert_eq!(error.elements(), ["pa000001", "pa000002"]);
    assert!(cuts(engine.kernel()).is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn two_points_just_past_occts_tolerance_apart_are_not_refused_and_one_at_it_is() {
    // Section 7.2: within 1e-7 refused; 2e-7 apart is two holes (the kernel's to cut).
    for (apart, refused) in [(0.0000001, true), (0.0000002, false)] {
        let engine = engine();
        let model = published(
            &engine,
            &with(
                plate(),
                &[
                    at("s0000002", "xy", &[[0.0, 0.0], [apart, 0.0]]),
                    hole(
                        "h0000001",
                        "p0000001",
                        "s0000002",
                        "6",
                        NONE,
                        &flat("5", false),
                    ),
                ],
            ),
        );
        let outcome = model.outcome(&super::sweeps::id("h0000001"));
        assert_eq!(
            matches!(outcome, Some(FeatureOutcome::Failed(_))),
            refused,
            "{apart}: {outcome:?}"
        );
    }
}

#[test]
fn the_order_a_sketch_lists_its_points_in_changes_no_request() {
    // Section 7.2: holes in their points' ID order, so the file's order changes nothing.
    let listed = |order: &[usize]| {
        let all = [
            ("pa000004", [7.0, -3.0]),
            ("pa000001", [-12.0, 4.0]),
            ("pa000003", [0.5, 0.25]),
            ("pa000002", [9.0, 9.0]),
        ];
        let chosen: Vec<(&str, [f64; 2], bool)> =
            order.iter().map(|&i| (all[i].0, all[i].1, false)).collect();
        with(
            plate(),
            &[
                points("s0000002", "xy", &chosen),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    &counterbore("9", "2"),
                    &pointed("8", "118", "tip", false),
                ),
            ],
        )
    };
    let calls = |order: &[usize]| {
        let engine = engine();
        published(&engine, &listed(order));
        engine
            .kernel()
            .calls()
            .into_iter()
            .map(|call| format!("{:?}", call.op))
            .collect::<std::collections::BTreeSet<_>>()
    };
    let first = calls(&[0, 1, 2, 3]);
    for order in [[3, 2, 1, 0], [1, 3, 0, 2], [2, 0, 3, 1]] {
        assert_eq!(calls(&order), first, "{order:?}");
    }
}

// ---------------------------------------------------------------------------------------
// D2: patterns of holes at the gate's cap (section 7.7)
// ---------------------------------------------------------------------------------------

/// The plate, a hole of `count` points through it, and a mirror of the hole.
fn mirrored_holes(count: u32) -> String {
    let points: Vec<[f64; 2]> = (0..count)
        .map(|i| [f64::from(i) * 0.05 - 12.0, 0.0])
        .collect();
    super::pattern_docs::document(&with(
        vec![
            rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
            pad("p0000001", None, "s0000001", &down("10")),
        ],
        &[
            at("s0000002", "xy", &points),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "0.01",
                NONE,
                &through_all(false),
            ),
            super::pattern_docs::mirror(
                "m0000001",
                "h0000001",
                &super::pattern_docs::of("h0000001"),
                "yz",
            ),
        ],
    ))
}

#[test]
fn a_mirror_of_exactly_a_thousand_holes_is_taken_and_of_one_more_point_refused() {
    // The cap counts the original's holes too: a mirror's 2 instances of 500 points are
    // 1,000 holes, the cap itself; of 501, 1,002, past it, refused naming the hole's place.
    validate(&read(mirrored_holes(500).as_bytes()).unwrap()).unwrap();
    let invalid = validate(&read(mirrored_holes(501).as_bytes()).unwrap()).unwrap_err();
    assert_eq!(invalid.total(), 1, "{:?}", invalid.errors());
    let error = &invalid.errors()[0];
    assert_eq!(error.parameter(), Some("copies.features.0"));
    assert_eq!(
        error.message(),
        "mirror m0000001 places 2 instances of hole h0000001's 501 holes, 1002 holes in all, more than the 1000 a pattern may have"
    );
}

#[test]
fn a_pattern_of_a_hole_whose_counts_overflow_is_refused_and_never_panics() {
    // Two directions of u32::MAX each: their product overflows a u32 and a u64's multiply
    // by the points too; the gate refuses it (the instance cap), and nothing panics.
    let document = super::pattern_docs::document(&with(
        vec![
            rectangle("s0000001", "xy", [-20.0, -20.0], 40.0, 40.0),
            pad("p0000001", None, "s0000001", &down("10")),
        ],
        &[
            at("s0000002", "xy", &[[0.0, 0.0], [5.0, 0.0]]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "1",
                NONE,
                &through_all(false),
            ),
            super::pattern_docs::linear_as(
                "t0000001",
                "h0000001",
                &super::pattern_docs::of("h0000001"),
                &[
                    super::pattern_docs::direction("x", "spacing", "1", u32::MAX),
                    super::pattern_docs::direction("y", "spacing", "1", u32::MAX),
                ],
                "[]",
            ),
        ],
    ));
    let result = read(document.as_bytes()).map(|d| validate(&d));
    assert!(
        matches!(result, Err(_) | Ok(Err(_))),
        "a pattern of 2^64 instances was taken"
    );
}

// ---------------------------------------------------------------------------------------
// A hole with no point (Fable's ruling FQ1b): taken by the gate, refused by the rebuild.
// Every reader of what it left reports the failure and never panics or gives a NaN.
// ---------------------------------------------------------------------------------------

/// The plate, sketch s0000003 of two construction points (`all`) or none, hole h0000001
/// ⌀6 through the plate at its points, and `patterns` of it.
fn pointless(all: bool, patterns: &[String]) -> Vec<String> {
    let sketch = if all {
        points(
            "s0000003",
            "xy",
            &[
                ("pa000001", [5.0, 5.0], true),
                ("pa000002", [-5.0, 5.0], true),
            ],
        )
    } else {
        points("s0000003", "xy", &[])
    };
    with(
        plate(),
        &[
            &[
                sketch,
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000003",
                    "6",
                    NONE,
                    &through_all(false),
                ),
            ][..],
            patterns,
        ]
        .concat(),
    )
}

#[test]
fn a_pattern_of_a_hole_with_no_point_is_read_with_no_anchor_no_nan_and_its_block_said() {
    use super::pattern_docs::{direction, linear_as, mirror, of, polar};
    use silico_core::command::pattern::read as pattern_read;
    use silico_core::timeline::{Excepted, Health, timeline};
    // A polar pattern, a linear one of a thousand instances (its count of holes, a thousand
    // times none, no cap's), and a mirror, each of the hole alone.
    let patterns = [
        (
            "t0000001",
            polar("t0000001", "h0000001", &of("h0000001"), "z", "360", 4),
        ),
        (
            "t0000002",
            linear_as(
                "t0000002",
                "h0000001",
                &of("h0000001"),
                &[direction("x", "spacing", "20", 1000)],
                "[]",
            ),
        ),
        (
            "t0000003",
            mirror("t0000003", "h0000001", &of("h0000001"), "yz"),
        ),
    ];
    for all in [true, false] {
        for (pattern, text) in &patterns {
            let what = format!("{pattern}, all construction {all}");
            let features = pointless(all, std::slice::from_ref(text));
            // The gate takes it.
            let checked = super::pattern_docs::checked(&features);
            let model = published(&engine(), &features);
            assert!(
                matches!(
                    model.outcome(&FeatureId::new("h0000001").unwrap()),
                    Some(FeatureOutcome::Failed { .. })
                ),
                "{what}"
            );
            let id = FeatureId::new(pattern).unwrap();
            match model.outcome(&id) {
                Some(FeatureOutcome::Blocked { on }) => assert_eq!(on.as_str(), "h0000001"),
                other => panic!("{what}: {other:?}"),
            }
            // The read: no anchor (a hole with no point has no mean), and nothing it gives
            // is a NaN or an infinity. Its one problem is the block on the hole, never a
            // Silico bug for a centre of no area (round 1's tests review: an anchor taken of
            // no points measures 0/0, which the read refused as internal).
            let read = pattern_read(&model, &id).unwrap_or_else(|p| panic!("{what}: {p:?}"));
            assert_eq!(read.anchor, None, "{what}");
            assert_eq!(read.problems_total, 1, "{what}: {:#?}", read.problems);
            let [problem] = read.problems.as_slice() else {
                panic!("{what}: {:#?}", read.problems);
            };
            assert_ne!(problem.code(), ErrorCode::Internal, "{what}: {problem:?}");
            assert_eq!(problem.feature(), Some(*pattern), "{what}: {problem:?}");
            assert!(
                problem.message().contains("h0000001"),
                "{what}: {problem:?}"
            );
            let text = format!("{read:?}");
            assert!(
                !text.contains("NaN") && !text.contains("inf"),
                "{what}: {text}"
            );
            // The timeline: the hole failed, its one problem; the pattern not healthy; the
            // plate built, no problem on it, warned only of its missing fingerprint.
            let marks = timeline(checked.document(), Some(&model), &Excepted::default());
            let health = |id: &str| {
                let entry = marks.features.iter().find(|e| e.id.as_str() == id).unwrap();
                (entry.health, entry.problems)
            };
            assert_eq!(health("p0000001"), (Health::Warning, 0), "{what}");
            assert_eq!(health("h0000001"), (Health::Error, 1), "{what}");
            assert_ne!(health(pattern).0, Health::Healthy, "{what}");
        }
    }
}
