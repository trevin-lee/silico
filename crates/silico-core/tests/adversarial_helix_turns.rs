//! /break-it on the helix's turn forms, `pitch_turns` and `height_turns` (docs/ports/helix.md,
//! sections 7.1, 7.2, and 7.4): the gate's refusals and what each suggests, the rebuild's
//! steepness suggestion, the integers `HelixExtent::turns` works in at their limits, and the
//! three forms of one helix giving the same values. Each expected value is worked by hand
//! from the document's integers: a suggestion is only useful if the value it names passes
//! the gate it came from.

use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use silico_core::cache::Cache;
use silico_core::command::{Response, Revision, Running, SessionId, Sessions};
use silico_core::document::json::read as read_node;
use silico_core::document::{HelixExtent, Length, Proportion};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::Op;
use silico_core::recompute::{Model, Recompute};
use silico_core::sketch::SketchSolver;

use super::helices::Helix;
use super::pattern_docs::{document as doc, failure};
use super::sweeps::{checked, circles, empty_sketch, problem};

fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}

/// A helix `x0000001` of `form` (`pitch_height`, `pitch_turns`, or `height_turns`) from
/// `s0000001`, about its y axis, as [`Helix`] writes it: `first` its pitch or height as the
/// form gives it, `second` its height or turns.
fn helix_text(form: &str, first: &str, second: &str) -> String {
    match form {
        "pitch_height" => Helix::new(first, second),
        "pitch_turns" => Helix::pitch_turns(first, second),
        _ => Helix::height_turns(first, second),
    }
    .text()
}

/// Whether the gate takes a helix of `form`, `first`, and `second`.
fn gate_takes(form: &str, first: &str, second: &str) -> bool {
    checked(&[
        &empty_sketch("s0000001", "S", "xz"),
        &helix_text(form, first, second),
    ])
    .is_ok()
}

/// The gate's one problem with a helix of `form`, `first`, and `second`.
fn gate_problem(form: &str, first: &str, second: &str) -> silico_core::Error {
    problem(&[
        &empty_sketch("s0000001", "S", "xz"),
        &helix_text(form, first, second),
    ])
}

/// Every number a suggestion names, as its text: each word that reads as a number once a
/// trailing comma is dropped.
fn numbers(suggestion: &str) -> Vec<String> {
    suggestion
        .split_whitespace()
        .map(|word| word.trim_end_matches(','))
        .filter(|word| Proportion::parse(word).is_ok())
        .map(str::to_owned)
        .collect()
}

/// The disc r 1 at (`x`, 0) on xz, its centre `x` from the sketch's y axis.
fn disc_at(x: f64) -> String {
    circles("s0000001", "xz", &[([x, 0.0], 1.0)])
}

/// The rebuild's refusal of `x0000001`, before any helix request.
#[track_caller]
fn rebuild_refusal(features: &[String]) -> silico_core::Error {
    let rebuild = engine();
    let model = published(&rebuild, features);
    let error = failure(&model, "x0000001");
    assert!(
        !rebuild
            .kernel()
            .calls()
            .into_iter()
            .any(|call| matches!(call.op, Op::HelixSweep { .. })),
        "{error:?}"
    );
    error
}

// ---------------------------------------------------------------------------------------
// The gate's suggestions, fed back to the gate.
// ---------------------------------------------------------------------------------------

#[test]
fn pitch_turns_past_a_kilometre_suggests_turns_the_gate_takes() {
    // Found by /break-it: the most turns that keep P · T within a kilometre, rounded down to a billionth,
    // can leave a last part under 1e-5 of a turn, which the same gate refuses. P 99999.995
    // mm is 99999995000 nm; 10^21 / 99999995000 = 10000000500.000025, so `most` is
    // 10000000500 billionths, 10.0000005 turns: 500 billionths past 10, under the 10000 the
    // gate takes. 10.1 turns rises 1009999949500 nm, past 10^12, so it's refused first.
    // The suggestion should name turns the gate takes (here 10, the whole number under
    // `most`, or any of 10.00001 to 10.0000005's floor that isn't a sliver: only 10).
    let error = gate_problem("pitch_turns", "99999.995", "10.1");
    assert_eq!(error.parameter(), Some("extent.turns"), "{error:?}");
    let suggestion = error.suggestion().unwrap().to_owned();
    assert_eq!(
        suggestion,
        "make the turns at most 10, or the pitch smaller"
    );
    let suggested = numbers(&suggestion);
    assert!(!suggested.is_empty(), "{suggestion}");
    for turns in &suggested {
        assert!(
            gate_takes("pitch_turns", "99999.995", turns),
            "suggested {turns} ({suggestion}), refused: {:?}",
            checked(&[
                &empty_sketch("s0000001", "S", "xz"),
                &helix_text("pitch_turns", "99999.995", turns)
            ])
        );
    }
}

#[test]
fn height_turns_pitch_past_a_kilometre_suggests_turns_the_gate_takes() {
    // Found by /break-it: the fewest turns that keep H / T within a kilometre, ceil(H · 10^9 / 10^12)
    // billionths, is under 10000 billionths (1e-5 of a turn) wherever H is under 10 mm, so
    // it's a sliver the gate refuses. H 1 mm in 0.000000001 of a turn is a pitch of 10^9
    // mm; `fewest` is ceil(10^15 / 10^12) = 1000 billionths, 0.000001 of a turn: a pitch of
    // exactly a kilometre, but a last part 1000 · 100000 < 10^9. The fewest the gate takes
    // are 0.00001 (a pitch of 100 m).
    let error = gate_problem("height_turns", "1", "0.000000001");
    assert_eq!(error.parameter(), Some("extent.turns"), "{error:?}");
    let suggestion = error.suggestion().unwrap().to_owned();
    assert_eq!(
        suggestion,
        "make the turns at least 0.00001, or the height smaller"
    );
    let suggested = numbers(&suggestion);
    assert!(!suggested.is_empty(), "{suggestion}");
    for turns in &suggested {
        assert!(
            gate_takes("height_turns", "1", turns),
            "suggested {turns} ({suggestion}), refused: {:?}",
            checked(&[
                &empty_sketch("s0000001", "S", "xz"),
                &helix_text("height_turns", "1", turns)
            ])
        );
    }
}

#[test]
fn pitch_turns_sliver_suggests_no_turns_whose_height_is_past_a_kilometre() {
    // Found by /break-it: the turn forms' sliver suggestion always offers "or at least" whole + 0.00001,
    // which for `pitch_turns` near a kilometre of height rises past it, so the gate refuses
    // it on the height (`pitch_height`'s own branch, `least > MAX_SWEEP_NM`, leaves it out;
    // the turn forms have no such branch). P 19999.999999 mm is 19999999999 nm; at
    // 50.000000001 turns it rises 999999999969.999999999 nm, within 10^12, and its last part,
    // a billionth, is a sliver. 50.00001 turns rises 1000000199949.99999 nm, past 10^12, so
    // only the whole 50 is offered.
    let error = gate_problem("pitch_turns", "19999.999999", "50.000000001");
    assert_eq!(error.parameter(), Some("extent.turns"), "{error:?}");
    let suggestion = error.suggestion().unwrap().to_owned();
    assert_eq!(suggestion, "make the turns 50");
    for turns in numbers(&suggestion) {
        assert!(
            gate_takes("pitch_turns", "19999.999999", &turns),
            "suggested {turns} ({suggestion}), refused: {:?}",
            checked(&[
                &empty_sketch("s0000001", "S", "xz"),
                &helix_text("pitch_turns", "19999.999999", &turns)
            ])
        );
    }
}

// ---------------------------------------------------------------------------------------
// The rebuild's steepness suggestion for `height_turns`.
// ---------------------------------------------------------------------------------------

/// The turns the rebuild's steepness refusal of `height_turns` `height` at `turns`, about
/// the disc r 1 at 10 (radius 10, so a pitch at most 1000 mm), suggests.
#[track_caller]
fn steepness_suggestion(height: &str, turns: &str) -> (String, Vec<String>) {
    let error = rebuild_refusal(&[disc_at(10.0), Helix::height_turns(height, turns).text()]);
    assert_eq!(error.parameter(), Some("extent.turns"), "{error:?}");
    assert!(
        error
            .message()
            .contains("is more than 100 times its profile's radius"),
        "{error:?}"
    );
    let suggestion = error.suggestion().unwrap().to_owned();
    let suggested = numbers(&suggestion);
    (suggestion, suggested)
}

#[test]
fn height_turns_steepness_suggests_turns_the_gate_takes() {
    // Found by /break-it: the fewest turns that keep the pitch at most 100 times the radius,
    // ceil(H · 10^9 / steepest) billionths, aren't checked against the gate's sliver rule.
    // H 2000.000001 mm (2000000001 nm) in 1 turn is a pitch of 2000.000001, past 1000; the
    // suggestion is ceil(2000000001 · 10^9 / 10^9) = 2000000001 billionths, 2.000000001
    // turns: a last part of a billionth, which the gate refuses. The fewest the gate takes
    // that keep it that steep are 2.00001.
    let (suggestion, suggested) = steepness_suggestion("2000.000001", "1");
    assert_eq!(suggested, ["2.00001"], "{suggestion}");
    for turns in &suggested {
        assert!(
            checked(&[
                &disc_at(10.0),
                &Helix::height_turns("2000.000001", turns).text()
            ])
            .is_ok(),
            "suggested {turns} ({suggestion}), refused by the gate"
        );
    }
}

#[test]
fn height_turns_steepness_never_suggests_more_than_100_turns() {
    // Found by /break-it: the suggestion isn't held to the gate's 100 turns. H 200000 mm in 1 turn,
    // about a radius of 10 (a pitch at most 1000): the fewest turns that keep it are
    // 200000 / 1000 = 200, which the gate refuses ("at most 100"). No turns can make this
    // helix; only "move the profile farther from the axis" can, so the turns half of the
    // suggestion shouldn't be offered.
    let (suggestion, suggested) = steepness_suggestion("200000", "1");
    assert_eq!(suggestion, "move the profile farther from the axis");
    assert!(suggested.is_empty(), "{suggestion}");
    for turns in &suggested {
        assert!(
            checked(&[&disc_at(10.0), &Helix::height_turns("200000", turns).text()]).is_ok(),
            "suggested {turns} ({suggestion}), refused by the gate"
        );
    }
}

#[test]
fn pitch_height_steepness_suggests_a_pitch_the_gate_takes() {
    // Found by /break-it (from Helix 3; the turn forms' rewording kept it): the steepest
    // pitch suggested wasn't held to the gate's rules for the height it's given with. About
    // a radius of 10 (a pitch at most 1000 mm):
    // - H 200000 at P 200000: any pitch at most 1000 is over 100 turns, so no pitch alone
    //   can make it; the height at most 100 · 1000 can.
    // - H 2000.000001 at P 2000.000001: 1000 is 2 turns and a nanometre, a sliver of 1e-6
    //   of a turn. The largest pitch in the band of 2 turns whose last part is at least
    //   1e-5 of one is H / 2.00001 = 2000000001 · 100000 / 200001 = 999995000.47 nm,
    //   999.995 mm, rounded down: 2 turns and 10001 nm, 10001 · 100000 ≥ 999995000.
    for (pitch, height, suggestion, takes) in [
        (
            "200000",
            "200000",
            "make the height at most 100000 mm and the pitch at most 1000 mm, or move the profile farther from the axis",
            ("1000", "100000"),
        ),
        (
            "2000.000001",
            "2000.000001",
            "make the pitch at most 999.995 mm, or move the profile farther from the axis",
            ("999.995", "2000.000001"),
        ),
    ] {
        let error = rebuild_refusal(&[disc_at(10.0), Helix::new(pitch, height).text()]);
        assert_eq!(error.parameter(), Some("extent.pitch"), "{error:?}");
        assert_eq!(error.suggestion(), Some(suggestion), "{error:?}");
        assert!(
            checked(&[&disc_at(10.0), &Helix::new(takes.0, takes.1).text()]).is_ok(),
            "suggested {takes:?}, refused by the gate"
        );
    }
    // Where the pitch one nanometre steeper would be a sliver, it isn't offered: 999.995
    // is the largest the gate takes at 2000.000001.
    assert!(
        checked(&[
            &disc_at(10.0),
            &Helix::new("999.995001", "2000.000001").text()
        ])
        .is_err()
    );
}

// ---------------------------------------------------------------------------------------
// What held.
// ---------------------------------------------------------------------------------------

#[test]
fn turns_at_the_proportions_limits_are_refused_without_a_panic() {
    // The range, by its values' text: i64's limits, exponents, and just past 100.
    for (turns, ok) in [
        ("1e2", true),
        ("1E+2", true),
        ("0.1e3", true),
        ("1e-9", false), // a billionth: a sliver
        ("1e-5", true),
        ("100.000000001", false),
        ("9223372036.854775807", false),
        ("-9223372036.854775807", false),
        ("-0.000000001", false),
    ] {
        for form in ["pitch_turns", "height_turns"] {
            // A pitch or height of 1 mm keeps every derived length in range at 1e-5 to
            // 100 turns (a height of 1 in 1e-5 of a turn is a pitch of 100000).
            let length = "1";
            let result = checked(&[
                &empty_sketch("s0000001", "S", "xz"),
                &helix_text(form, length, turns),
            ]);
            assert_eq!(result.is_ok(), ok, "{form} {turns}: {result:?}");
        }
    }
    // Every length and every proportion i64 holds: no overflow in the i128 products, and
    // the derived length's millimetres finite.
    for extent in [
        HelixExtent::PitchTurns {
            pitch: Length::from_nm(i64::MAX),
            turns: Proportion::from_billionths(i64::MAX),
            reversed: false,
        },
        HelixExtent::HeightTurns {
            height: Length::from_nm(i64::MAX),
            turns: Proportion::from_billionths(1),
            reversed: false,
        },
        HelixExtent::HeightTurns {
            height: Length::from_nm(1),
            turns: Proportion::from_billionths(i64::MAX),
            reversed: false,
        },
    ] {
        let turns = extent.turns().unwrap();
        assert!(turns.pitch().mm().is_finite() && turns.pitch().mm() > 0.0);
        assert!(turns.height().mm().is_finite() && turns.height().mm() > 0.0);
        assert!(!turns.pitch().text().is_empty() && !turns.height().text().is_empty());
    }
    for extent in [
        HelixExtent::PitchTurns {
            pitch: Length::from_nm(i64::MIN),
            turns: Proportion::from_billionths(1),
            reversed: false,
        },
        HelixExtent::HeightTurns {
            height: Length::from_nm(1),
            turns: Proportion::from_billionths(i64::MIN),
            reversed: false,
        },
        HelixExtent::HeightTurns {
            height: Length::from_nm(1),
            turns: Proportion::from_billionths(0),
            reversed: false,
        },
    ] {
        assert_eq!(extent.turns(), None, "{extent:?}");
    }
}

/// The billionths of a turn that make a whole number of nanometres with some pitch, biased
/// to the gate's edges: none past a whole, the least part, just under it, a turn, 100.
fn billionths() -> impl Strategy<Value = i64> {
    let edge = prop_oneof![
        Just(1_i64),
        Just(9_999),
        Just(10_000),
        Just(999_999_999),
        Just(1_000_000_000),
        Just(1_000_000_001),
        Just(1_000_009_999),
        Just(1_000_010_000),
        Just(99_999_999_999),
        Just(100_000_000_000),
        Just(100_000_000_001),
    ];
    prop_oneof![
        edge,
        1_i64..=100_000_000_001,
        (
            0_i64..=100,
            prop_oneof![Just(0_i64), 1..10_000_i64, 10_000..1_000_000_000_i64]
        )
            .prop_map(|(whole, rest)| whole * 1_000_000_000 + rest)
            .prop_filter("above 0", |t| *t > 0),
    ]
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Section 7.1: one helix in all three forms, its P and H whole nanometres and T = H / P
    /// to the billionth, gives the same turns, the same part's bits, and the same pitch's and
    /// height's bits (what the kernel is sent), and the gate takes all three or none.
    #[test]
    fn one_helix_in_all_three_forms_gives_the_same_bits_and_the_same_verdict(
        t in billionths(),
        k in prop_oneof![1_i64..=1_000, 1_i64..=1_000_000_000_000],
    ) {
        // The least pitch whose T turns are whole nanometres: 10^9 / gcd(T, 10^9).
        let unit = 1_000_000_000 / gcd(t, 1_000_000_000);
        let p = k.saturating_mul(unit).min(2_000_000_000_000);
        let p = p - p % unit;
        prop_assume!(p > 0);
        let h = i64::try_from(i128::from(p) * i128::from(t) / 1_000_000_000).unwrap();
        prop_assert_eq!(i128::from(p) * i128::from(t) % 1_000_000_000, 0);
        let (pitch, height, turns) =
            (Length::from_nm(p), Length::from_nm(h), Proportion::from_billionths(t));
        let forms = [
            HelixExtent::PitchHeight { pitch, height, reversed: false },
            HelixExtent::PitchTurns { pitch, turns, reversed: false },
            HelixExtent::HeightTurns { height, turns, reversed: false },
        ];
        let bits: Vec<_> = forms
            .iter()
            .map(|extent| {
                let worked = extent.turns().unwrap();
                (
                    worked.whole(),
                    worked.part() > 0.0,
                    worked.part().to_bits(),
                    worked.pitch().mm().to_bits(),
                    worked.height().mm().to_bits(),
                )
            })
            .collect();
        // Each form's turns and lengths are the ones it was built from, not only the others'.
        prop_assert_eq!(bits[0].0, t / 1_000_000_000, "whole turns of T {}", turns);
        prop_assert_eq!(bits[0].3, pitch.mm().to_bits(), "pitch of T {}", turns);
        prop_assert_eq!(bits[0].4, height.mm().to_bits(), "height of T {}", turns);
        prop_assert_eq!(&bits[0], &bits[1], "P {} H {} T {}", pitch, height, turns);
        prop_assert_eq!(&bits[0], &bits[2], "P {} H {} T {}", pitch, height, turns);
        let verdicts = [
            gate_takes("pitch_height", &pitch.to_string(), &height.to_string()),
            gate_takes("pitch_turns", &pitch.to_string(), &turns.to_string()),
            gate_takes("height_turns", &height.to_string(), &turns.to_string()),
        ];
        prop_assert!(
            verdicts.iter().all(|v| *v == verdicts[0]),
            "P {} H {} T {}: {:?}", pitch, height, turns, verdicts
        );
    }
}

/// A session on a file of `features`, on the fake kernel and sketches.
struct Fixture {
    _dir: tempfile::TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
}

fn answer<T>(running: Running<T>) -> Response<T> {
    running
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no answer"))
}

impl Fixture {
    fn opened(features: &[String]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("secret");
        let sessions = Sessions::with_stand_ins(
            Arc::new(FakeKernel::new(2).unwrap()),
            move |cache| Cache::with_secret(cache, &secret),
            move || Ok(Box::new(FakeSketches::new()) as Box<dyn SketchSolver>),
        );
        let path = dir.path().join("part.silico");
        std::fs::write(&path, doc(features)).unwrap();
        let id = answer(sessions.open(&path, false)).session.unwrap().id;
        Fixture {
            _dir: dir,
            sessions,
            id,
        }
    }

    fn revision(&self) -> Revision {
        self.sessions.status(&self.id).session.unwrap().revision
    }

    fn text(&self) -> String {
        answer(self.sessions.text(&self.id, None))
            .result
            .unwrap()
            .text
    }

    fn set(&self, field: &str, value: &str) -> Result<(), Vec<silico_core::Error>> {
        answer(self.sessions.set_field(
            &self.id,
            self.revision(),
            silico_core::document::FeatureId::new("x0000001").unwrap(),
            field.to_owned(),
            read_node(value.as_bytes()).unwrap(),
        ))
        .result
        .map(|_| ())
        .map_err(|p| p.errors().to_vec())
    }
}

#[test]
fn set_field_changes_a_helixs_form_and_refuses_a_half_changed_one() {
    let f = Fixture::opened(&[disc_at(10.0), Helix::new("5", "20").text()]);
    let start = f.text();
    // A form's type alone, its values left as the old form's: refused by the reader, the
    // file kept.
    for (field, value) in [
        ("extent.type", r#""pitch_turns""#),
        ("extent.type", r#""height_turns""#),
        (
            "extent",
            r#"{"type": "pitch_turns", "pitch": 5, "reversed": false}"#,
        ),
        (
            "extent",
            r#"{"type": "height_turns", "height": 20, "turns": 4.0000000001, "reversed": false}"#,
        ),
    ] {
        let errors = f.set(field, value).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|e| e.parameter().is_some_and(|p| p.starts_with("extent"))),
            "{field} {value}: {errors:#?}"
        );
        assert_eq!(f.text(), start, "{field} {value}");
    }
    // A field the form hasn't: refused naming the request's field, the form's own offered.
    let errors = f.set("extent.turns", "4").unwrap_err();
    assert_eq!(errors[0].parameter(), Some("field"), "{errors:#?}");
    assert!(
        errors[0].candidates().iter().any(|c| c == "extent.height"),
        "{errors:#?}"
    );
    assert_eq!(f.text(), start);
    // The gate's refusals of a whole new form, naming extent.turns.
    for value in [
        r#"{"type": "pitch_turns", "pitch": 5, "turns": 4.000000001, "reversed": false}"#,
        r#"{"type": "height_turns", "height": 20, "turns": 0, "reversed": false}"#,
        r#"{"type": "height_turns", "height": 20, "turns": 100.000000001, "reversed": false}"#,
    ] {
        let errors = f.set("extent", value).unwrap_err();
        assert!(
            errors.iter().any(|e| e.parameter() == Some("extent.turns")),
            "{value}: {errors:#?}"
        );
        assert_eq!(f.text(), start, "{value}");
    }
    // The same helix in each other form: taken, written as given, then its turns set alone.
    f.set(
        "extent",
        r#"{"type": "height_turns", "height": 20, "turns": 4, "reversed": false}"#,
    )
    .unwrap();
    assert!(
        f.text().contains(
            r#""extent": {"type": "height_turns", "height": 20, "turns": 4, "reversed": false}"#
        ),
        "{}",
        f.text()
    );
    f.set("extent.turns", "4.5").unwrap();
    assert!(f.text().contains(r#""turns": 4.5,"#), "{}", f.text());
    let errors = f.set("extent.turns", "4.000000001").unwrap_err();
    assert!(
        errors.iter().any(|e| e.parameter() == Some("extent.turns")),
        "{errors:#?}"
    );
}

// ---------------------------------------------------------------------------------------
// Mutants of #675 that survived: each boundary pinned by a value worked by hand.
// ---------------------------------------------------------------------------------------

#[test]
fn a_derived_pitch_a_tenth_of_a_nanometre_under_the_profile_touches_the_next_turn() {
    // `height_turns` H 19.999999 at 10 turns derives a pitch of 1.9999999 mm, the disc r 1's
    // extent along the axis (2) less OCCT's tolerance (1e-7), exactly in floating point too:
    // within the tolerance of its extent, so its turns touch, not overlap.
    let error = rebuild_refusal(&[disc_at(10.0), helix_text("height_turns", "19.999999", "10")]);
    assert_eq!(error.parameter(), Some("extent.turns"), "{error:?}");
    assert!(
        error.message().contains("each turn touches the next"),
        "{error:?}"
    );
}

#[test]
fn a_derived_height_a_tenth_of_a_nanometre_under_the_profile_touches_its_start() {
    // `pitch_turns` P 2 at 0.99999995 turns rises 1.9999999 mm, the disc's extent (2) less
    // 1e-7, exactly in floating point too. The disc r 1 at 1.3 is 0.3 from the axis at its
    // nearest, so its end, 2π · 5e-8 back from its start, is 2 · 0.3 · sin(π · 5e-8) =
    // 9.42e-8 from it: within 1e-7, refused, and its end touches its start, not overlaps it.
    let error = rebuild_refusal(&[disc_at(1.3), helix_text("pitch_turns", "2", "0.99999995")]);
    assert_eq!(error.parameter(), Some("extent.turns"), "{error:?}");
    assert!(
        error.message().contains("its end touches its start"),
        "{error:?}"
    );
}

#[test]
fn a_part_turn_whose_end_clears_its_start_by_its_chord_builds_on_either_side() {
    // `pitch_turns` P 1.5 at 0.999 turns, the disc r 1 at x 10 and at x -10 (on each side of
    // the sketch's y axis; 2 tall, so its end overlaps its start in height): its end is
    // 2π · 0.001 back from its start, at its nearest point, 9 from the axis, 2 · 9 · sin(π ·
    // 0.001) = 0.0565 mm from it, far past 1e-7: built, as FreeCAD builds it (section 7.8).
    let id = silico_core::document::FeatureId::new("x0000001").unwrap();
    for x in [10.0, -10.0] {
        let model = published(
            &engine(),
            &[disc_at(x), helix_text("pitch_turns", "1.5", "0.999")],
        );
        assert!(
            matches!(
                model.outcome(&id),
                Some(silico_core::recompute::FeatureOutcome::Built { .. })
            ),
            "x {x}: {:?}",
            model.outcome(&id)
        );
    }
}

#[test]
fn a_turn_form_that_moves_nothing_suggests_more_turns() {
    // `pitch_turns` P 0.000001 at 0.00001 turns, the disc r 0.0005 at 0.001: its farthest
    // point, 0.0015 from the axis, travels hypot(2π · 0.0015 · 0.00001, 0.000001 · 0.00001)
    // = 9.42e-8 mm, within 1e-7: it moves nothing, and more turns would move it.
    let error = rebuild_refusal(&[
        circles("s0000001", "xz", &[([0.001, 0.0], 0.0005)]),
        helix_text("pitch_turns", "0.000001", "0.00001"),
    ]);
    assert_eq!(error.parameter(), Some("extent"), "{error:?}");
    assert!(error.message().contains("moves nothing"), "{error:?}");
    assert_eq!(
        error.suggestion(),
        Some("make the turns more, or move the profile farther from the axis"),
        "{error:?}"
    );
}

#[test]
fn a_sliver_whose_next_part_turn_rises_exactly_a_kilometre_offers_it() {
    // P 999990.000099 mm (999990000099 nm) and H 999990.0001: one turn and a sliver of 1 nm.
    // The least part turn the gate takes, 0.00001 of a turn, is 9999900.00099 nm, rounded up
    // to 9999901: 999990000099 + 9999901 = 10^12 nm, a kilometre exactly, which the gate
    // takes, so it's offered.
    let error = gate_problem("pitch_height", "999990.000099", "999990.0001");
    assert_eq!(error.parameter(), Some("extent.height"), "{error:?}");
    let suggestion = error.suggestion().unwrap().to_owned();
    assert!(
        suggestion.ends_with("or at least 1000000 mm"),
        "{suggestion}"
    );
    for height in numbers(&suggestion) {
        assert!(
            gate_takes("pitch_height", "999990.000099", &height),
            "suggested {height} ({suggestion})"
        );
    }
}

#[test]
fn a_pitch_or_height_of_nothing_has_no_turns() {
    // HelixExtent::turns on values the gate refuses: no turns, never a division by nothing.
    let nm = Length::from_nm;
    for (pitch, height) in [(nm(5_000_000), nm(0)), (nm(0), nm(20_000_000))] {
        let extent = HelixExtent::PitchHeight {
            pitch,
            height,
            reversed: false,
        };
        assert!(extent.turns().is_none(), "{extent:?}");
    }
}
