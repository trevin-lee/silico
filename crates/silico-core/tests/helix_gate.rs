//! Helix 3: `helix` and `helix_cut` read, written, and checked by the gate
//! (docs/ports/helix.md, sections 7.1 and 7.4). Each limit is worked by hand from the note:
//! a pitch and height above 0 and at most a kilometre (10^12 nm), at most 100 turns
//! (H ≤ 100 · P), and a last part turn none or at least 1e-5 of a turn,
//! (H mod P) · 100000 ≥ P, in nanometres, never snapped.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::sweeps;

use silico_core::document::{
    Axis, HelixExtent, HelixHand, Length, Operation, read, write, write_feature,
};
use sweeps::*;

/// A helix's text: `base`, if any, about `axis`, `pitch` and `height` as the file writes
/// them, right-handed.
fn helix(id: &str, type_name: &str, base: Option<&str>, pitch: &str, height: &str) -> String {
    let base = base.map_or(String::new(), |b| format!(r#""base": "{b}", "#));
    format!(
        r#"{{"id": "{id}", "type": "{type_name}", "v": 1, "name": "H", {base}"sketch": "s0000001", "axis": "y_axis", "extent": {{"type": "pitch_height", "pitch": {pitch}, "height": {height}, "reversed": false}}, "hand": "right"}}"#
    )
}

/// The problems of a helix of `pitch` and `height` from an empty sketch.
fn helix_problems(pitch: &str, height: &str) -> Result<(), silico_core::document::Invalid> {
    checked(&[
        &empty_sketch("s0000001", "S", "xz"),
        &helix("x0000001", "helix", None, pitch, height),
    ])
}

fn helix_problem(pitch: &str, height: &str) -> silico_core::Error {
    problem(&[
        &empty_sketch("s0000001", "S", "xz"),
        &helix("x0000001", "helix", None, pitch, height),
    ])
}

#[test]
fn a_helix_and_a_helix_cut_are_read_as_written_and_written_back_the_same() {
    let text = document(&[
        &empty_sketch("s0000001", "S", "xz"),
        &block("k7f2qx3m"),
        &helix("x0000001", "helix", None, "5", "20"),
        &helix("x0000002", "helix_cut", Some("k7f2qx3m"), "1.5", "30"),
    ]);
    let document = read(text.as_bytes()).unwrap();
    let [_, _, spring, thread] = &document.features[..] else {
        panic!("four features");
    };
    assert_eq!(
        spring.operation,
        Operation::Helix {
            base: None,
            sketch: id("s0000001"),
            axis: Axis::YAxis,
            extent: HelixExtent::PitchHeight {
                pitch: Length::from_nm(5_000_000),
                height: Length::from_nm(20_000_000),
                reversed: false,
            },
            hand: HelixHand::Right,
        }
    );
    assert_eq!(
        thread.operation,
        Operation::HelixCut {
            base: id("k7f2qx3m"),
            sketch: id("s0000001"),
            axis: Axis::YAxis,
            extent: HelixExtent::PitchHeight {
                pitch: Length::from_nm(1_500_000),
                height: Length::from_nm(30_000_000),
                reversed: false,
            },
            hand: HelixHand::Right,
        }
    );
    // Its members in the note's order, one to a line (D7): the extent's on its one line,
    // the hand after it.
    assert_eq!(
        write_feature(thread).unwrap(),
        concat!(
            "{\n",
            "  \"id\": \"x0000002\",\n",
            "  \"type\": \"helix_cut\",\n",
            "  \"v\": 1,\n",
            "  \"name\": \"H\",\n",
            "  \"base\": \"k7f2qx3m\",\n",
            "  \"sketch\": \"s0000001\",\n",
            "  \"axis\": \"y_axis\",\n",
            "  \"extent\": {\"type\": \"pitch_height\", \"pitch\": 1.5, \"height\": 30, \"reversed\": false},\n",
            "  \"hand\": \"right\"\n",
            "}"
        )
    );
    let written = write(&document).unwrap();
    assert_eq!(read(written.as_bytes()).unwrap(), document);
    assert_eq!(write(&read(written.as_bytes()).unwrap()).unwrap(), written);
    assert!(!written.contains("\"base\": null"), "{written}");
    assert_eq!(
        checked(&[
            &empty_sketch("s0000001", "S", "xz"),
            &block("k7f2qx3m"),
            &helix("x0000001", "helix", None, "5", "20"),
            &helix("x0000002", "helix_cut", Some("k7f2qx3m"), "1.5", "30"),
        ]),
        Ok(())
    );
}

#[test]
fn a_hand_or_an_extent_not_a_helixs_is_refused_by_the_reader() {
    let refused = |feature: &str| {
        read(document(&[&empty_sketch("s0000001", "S", "xz"), feature]).as_bytes()).unwrap_err()
    };
    let left_handed = helix("x0000001", "helix", None, "5", "20").replace("right", "left");
    let document_left =
        read(document(&[&empty_sketch("s0000001", "S", "xz"), &left_handed]).as_bytes()).unwrap();
    let Operation::Helix { hand, .. } = document_left.features[1].operation else {
        panic!("a helix");
    };
    assert_eq!(hand, HelixHand::Left);
    let up = helix("x0000001", "helix", None, "5", "20").replace("right", "up");
    assert_eq!(refused(&up).parameter(), Some("hand"));
    let pad_extent = helix("x0000001", "helix", None, "5", "20").replace(
        r#"{"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}"#,
        r#"{"type": "one_side", "length": 5, "reversed": false}"#,
    );
    let error = refused(&pad_extent);
    assert_eq!(error.parameter(), Some("extent.type"));
    assert!(
        error
            .message()
            .starts_with("extent.type \"one_side\" isn't one of a helix's, pitch_height, at "),
        "{}",
        error.message()
    );
    // A helix cut has a base to cut from.
    let error = refused(&helix("x0000001", "helix_cut", None, "5", "20"));
    assert_eq!(error.parameter(), Some("base"));
    // A member the form hasn't is refused.
    let turns = helix("x0000001", "helix", None, "5", "20")
        .replace(r#""reversed": false}"#, r#""reversed": false, "turns": 4}"#);
    assert!(refused(&turns).message().contains("turns"), "{turns}");
}

#[test]
fn a_pitch_and_a_height_are_above_0_and_at_most_a_kilometre_exactly() {
    // 1 nm and 10^12 nm each pass (with the other value keeping the turns in bounds).
    assert_eq!(helix_problems("0.000001", "0.000001"), Ok(()));
    assert_eq!(helix_problems("1000000", "1000000"), Ok(()));
    for (pitch, height, parameter, got) in [
        ("0", "20", "extent.pitch", "0"),
        ("5", "0", "extent.height", "0"),
        ("1000000.000001", "20", "extent.pitch", "1000000.000001"),
        ("5", "1000000.000001", "extent.height", "1000000.000001"),
    ] {
        let error = helix_problem(pitch, height);
        assert_refused(
            &error,
            "x0000001",
            parameter,
            &format!(
                "helix {parameter} must be a length above 0 mm and at most 1000000 mm (a kilometre), got {got}"
            ),
            &format!("give the helix a valid {parameter}"),
        );
    }
}

#[test]
fn a_helix_makes_at_most_100_turns() {
    // H = 100 · P passes; a nanometre more is refused.
    assert_eq!(helix_problems("5", "500"), Ok(()));
    assert_refused(
        &helix_problem("5", "500.000001"),
        "x0000001",
        "extent.height",
        "helix extent.height 500.000001 mm at a pitch of 5 mm makes more than 100 turns, the most a helix may make",
        "make the height at most 500 mm, or the pitch larger",
    );
    // A kilometre at a pitch of 10 m is 100 turns; at 9.999999999 m, more.
    assert_eq!(helix_problems("10000", "1000000"), Ok(()));
    assert_eq!(
        helix_problem("9999.999999", "1000000").parameter(),
        Some("extent.height")
    );
}

#[test]
fn a_last_part_turn_under_a_hundred_thousandth_is_refused_in_integers() {
    // At a pitch of 5 mm a hundred-thousandth of a turn is 50 nm: 4 turns and 50 nm pass,
    // 49 nm don't (0.0000098 of a turn), and a whole number of turns passes.
    assert_eq!(helix_problems("5", "20"), Ok(()));
    assert_eq!(helix_problems("5", "20.00005"), Ok(()));
    assert_refused(
        &helix_problem("5", "20.000049"),
        "x0000001",
        "extent.height",
        "helix x0000001's last part turn is 0.0000098 of a turn, 0.000049 mm of its 5 mm pitch; a part turn must be at least 0.00001",
        "a height of 20 mm (4 turns), or at least 20.00005 mm",
    );
    // One nanometre past a whole turn: 0.0000002 of a turn.
    assert_refused(
        &helix_problem("5", "20.000001"),
        "x0000001",
        "extent.height",
        "helix x0000001's last part turn is 0.0000002 of a turn, 0.000001 mm of its 5 mm pitch; a part turn must be at least 0.00001",
        "a height of 20 mm (4 turns), or at least 20.00005 mm",
    );
    // A pitch of 1000001 nm: the least part is 10.00001 nm, so 11 nm, by the rule's
    // integers (11 · 100000 ≥ 1000001 > 10 · 100000), never rounded to 10.
    assert_eq!(helix_problems("1.000001", "3.000014"), Ok(()));
    assert_refused(
        &helix_problem("1.000001", "3.000013"),
        "x0000001",
        "extent.height",
        "helix x0000001's last part turn is 0.00000999 of a turn, 0.00001 mm of its 1.000001 mm pitch; a part turn must be at least 0.00001",
        "a height of 3.000003 mm (3 turns), or at least 3.000014 mm",
    );
    // One turn and a part: one turn, not "1 turns".
    assert_eq!(
        helix_problem("5", "5.000049").suggestion(),
        Some("a height of 5 mm (1 turn), or at least 5.00005 mm")
    );
    // Short of one turn, the same rule: 0.00005 mm of a 5 mm pitch passes, 0.000049 mm
    // doesn't, and there's no whole number of turns to suggest.
    assert_eq!(helix_problems("5", "0.00005"), Ok(()));
    assert_refused(
        &helix_problem("5", "0.000049"),
        "x0000001",
        "extent.height",
        "helix x0000001's last part turn is 0.0000098 of a turn, 0.000049 mm of its 5 mm pitch; a part turn must be at least 0.00001",
        "make the height at least 0.00005 mm",
    );
    // Where the least part turn's height is past a kilometre, which the gate refuses, the
    // whole turns alone are suggested.
    assert_eq!(
        helix_problem("333333.333333", "1000000").suggestion(),
        Some("a height of 999999.999999 mm (3 turns)")
    );
}

#[test]
fn a_fillet_on_a_sketchs_edge_of_a_helix_is_told_the_helixs_start_edge() {
    // A helix starts at its sketch's plane: its start's edges are its curves' own, `M`, as a
    // one-sided pad's are.
    let error = problem(&[
        &empty_sketch("s0000001", "S", "xz"),
        &helix("x0000001", "helix", None, "5", "20"),
        r#"{"id": "f0000001", "type": "fillet", "v": 1, "name": "Round", "base": "x0000001", "edges": ["s0000001.sketch.Edge.e0000001"], "radius": 1}"#,
    ]);
    assert!(
        error
            .message()
            .contains(" (x0000001.helix.Edge(M s0000001.sketch.Edge.e0000001))"),
        "{error:?}"
    );
}

#[test]
fn a_helix_cuts_base_follows_the_sweeps_rules() {
    // A helix may begin a body; a helix cut needs a solid before it, consumed once.
    assert_eq!(
        checked(&[
            &empty_sketch("s0000001", "S", "xz"),
            &block("k7f2qx3m"),
            &helix("x0000001", "helix", Some("k7f2qx3m"), "5", "20"),
            &helix("x0000002", "helix_cut", Some("x0000001"), "5", "20"),
        ]),
        Ok(())
    );
    let error = problem(&[
        &empty_sketch("s0000001", "S", "xz"),
        &block("k7f2qx3m"),
        &helix("x0000001", "helix", Some("k7f2qx3m"), "5", "20"),
        &helix("x0000002", "helix_cut", Some("k7f2qx3m"), "5", "20"),
    ]);
    assert_eq!(error.feature(), Some("x0000002"));
    assert_eq!(error.parameter(), Some("base"));
    // A sketch's line is an axis; an element that isn't the sketch's is refused.
    let error = problem(&[
        &empty_sketch("s0000001", "S", "xz"),
        &helix("x0000001", "helix", None, "5", "20").replace("y_axis", "na000000"),
    ]);
    assert_eq!(error.parameter(), Some("axis"));
    assert_eq!(
        error.message(),
        "axis na000000 isn't an element of sketch s0000001: a helix turns about a line of its sketch, x_axis, or y_axis"
    );
}

#[test]
fn a_part_turns_fraction_is_cut_at_its_third_significant_digit_zeros_counted() {
    // 9031 nm of a 1000 mm pitch is 0.000009031 of a turn, under the least, 10000 nm: its
    // fraction's significant digits are 9, 0, and 3, so it's told as 0.00000903, the 1 cut.
    assert_refused(
        &helix_problem("1000", "0.009031"),
        "x0000001",
        "extent.height",
        "helix x0000001's last part turn is 0.00000903 of a turn, 0.009031 mm of its 1000 mm pitch; a part turn must be at least 0.00001",
        "make the height at least 0.01 mm",
    );
}
