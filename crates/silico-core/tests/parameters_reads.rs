//! M7.2's reads of the `parameters` block (docs/design/m7.0-parameters.md, sections 2.6 and
//! 6.4): `outline` printing it first, one parameter to a line, each expression with its value
//! (`(?)` where it doesn't evaluate, best effort on a document the gate refuses), and nothing
//! where there's none; `diff`'s `parameters`, before `changes`, each parameter added,
//! removed, moved, or changed in a field, in `to`'s list order and then the removals in
//! `from`'s; `text` writing the block in canonical form; and `version`'s three limits.
//! Expected values are written out by hand: each outline line, each value's rounding
//! (2 mm / 3 is 0.666667 mm to the nanometre), each place counted.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::cache::Cache;
use silico_core::command::wire::{Layout, Named, ToWire, write};
use silico_core::command::{self, SessionId, Sessions, VERSION};
use silico_core::document::{
    self, Checked, Document, MAX_PARAMETERS, NamingScheme, ParameterChange, diff_parameters,
    evaluate_parameters,
};
use silico_core::expr::{MAX_BYTES, MAX_DEPTH};
use silico_core::fake::FakeKernel;
use tempfile::TempDir;

use crate::sessions::answer;

/// Section 3.1's golden model, `tests/golden/parameters.silico`.
fn golden() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/parameters.silico");
    std::fs::read_to_string(path).unwrap()
}

/// A document of one line with `parameters`, each a JSON object, and one box `length` long.
fn one_line(parameters: &[&str], length: u32) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "parameters": [{}], "features": [{{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": {length}, "width": 20, "height": 10}}]}}"#,
        parameters.join(", ")
    )
}

fn doc(parameters: &[&str]) -> Document {
    document::read(one_line(parameters, 40).as_bytes()).unwrap()
}

/// A length parameter `name` of `value` (a number's text, or an expression's JSON string).
fn length(name: &str, value: &str) -> String {
    format!(r#"{{"name": "{name}", "kind": "length", "value": {value}}}"#)
}

/// The outline's lines of `parameters`: up to the first feature's line.
fn block_lines(parameters: &[&str]) -> Vec<String> {
    command::outline(&doc(parameters))
        .lines()
        .take_while(|line| !line.starts_with("k7f2qx3m "))
        .map(str::to_owned)
        .collect()
}

// `outline`.

/// The box's line and the bodies', as the outline writes them, by hand.
const BLOCK_LINES: &str =
    "k7f2qx3m \"Block\" box length 40, width 20, height 10, at (0, 0, 0)\nbodies k7f2qx3m\n";

#[test]
fn the_golden_models_outline_is_its_block_then_its_feature_word_for_word() {
    let text = golden();
    let expected = "parameters
  thickness length 5
  width length 40
    note \"Along y\"
  pitch length 16
  hole_d length 5.5
    note \"M5 clearance, ISO 273 medium\"
  hole_y length \"=(width - pitch) / 2\" (12)
  holes number 2
p0000001 \"Plate\" box length 60, width 40, height 5, at (0, 0, 0) | volume 12000, area 5800, center (30, 20, 2.5), box (0, 0, 0) to (60, 40, 5), 6 faces, 12 edges, 8 vertices
bodies p0000001
";
    let document = document::read(text.as_bytes()).unwrap();
    assert_eq!(command::outline(&document), expected);

    // Through a session, as `silico show` and `git diff`'s textconv print it.
    let f = opened(&text);
    let outline = answer(f.sessions.outline(&f.id)).result.unwrap().outline;
    assert_eq!(outline, expected);
}

#[test]
fn a_document_without_parameters_outlines_as_it_did() {
    // No block: the box's line first, as before M7.2.
    let none = document::read(
        r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [{"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}]}"#
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(command::outline(&none), BLOCK_LINES);
    // An empty block is none (it's left out of the file too).
    assert_eq!(command::outline(&doc(&[])), BLOCK_LINES);
    // The golden model with its block taken away: its feature's lines alone, unchanged.
    let mut golden = document::read(golden().as_bytes()).unwrap();
    let with = command::outline(&golden);
    golden.parameters.clear();
    let without = command::outline(&golden);
    assert!(!without.contains("parameters"), "{without}");
    assert_eq!(
        with.lines().skip(9).collect::<Vec<_>>(),
        without.lines().collect::<Vec<_>>()
    );
}

#[test]
fn a_parameter_that_doesnt_evaluate_prints_a_question_mark_and_the_rest_their_values() {
    let parameters = [
        length("a", "10"),
        // A name no parameter has.
        length("b", r#""=a + nope""#),
        // A cycle of two.
        length("c", r#""=d * 2""#),
        length("d", r#""=c / 2""#),
        // Reads itself.
        length("s", r#""=s + 1 mm""#),
        // Evaluated, though the document is refused: 2 × 10 mm.
        length("e", r#""=a * 2""#),
        // A number where a length must be (section 2.3).
        length("f", r#""=40""#),
        // Doesn't read: held as given.
        length("g", r#""=(a""#),
        // Reads one that didn't evaluate.
        length("h", r#""=b + 1 mm""#),
    ];
    let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
    assert!(Checked::new(doc(&parameters)).is_err());
    assert_eq!(
        block_lines(&parameters),
        [
            "parameters",
            "  a length 10",
            "  b length \"=a + nope\" (?)",
            "  c length \"=d * 2\" (?)",
            "  d length \"=c / 2\" (?)",
            "  s length \"=s + 1 mm\" (?)",
            "  e length \"=a * 2\" (20)",
            "  f length \"=40\" (?)",
            "  g length \"=(a\" (?)",
            "  h length \"=b + 1 mm\" (?)",
        ]
    );
}

#[test]
fn an_expressions_value_is_written_as_its_kind_is_rounded_for_display_alone() {
    let parameters = [
        length("a", "10"),
        // 2/3 mm, 0.666666…, to the nanometre: 0.666667.
        length("l", r#""=2 mm / 3""#),
        // 10/3 degrees, 3.333333333… to the nanodegree.
        r#"{"name": "t", "kind": "angle", "value": "=10 deg / 3"}"#.to_owned(),
        // A number: the f64 nearest 2/3, its shortest round trip.
        r#"{"name": "n", "kind": "number", "value": "=2 / 3"}"#.to_owned(),
        // 10^20, past 1e16: written with an exponent.
        r#"{"name": "big", "kind": "number", "value": "=10 ^ 20"}"#.to_owned(),
        // 10^13 mm, past the nanometres a length holds (i64, 9.2e12 mm): as its f64.
        length("far", r#""=10 ^ 13 * 1 mm""#),
        length("neg", r#""=-a""#),
        // A number parameter's literal, written as its plain decimal.
        r#"{"name": "k", "kind": "number", "value": 1.5e3}"#.to_owned(),
        r#"{"name": "q", "kind": "angle", "value": 22.5}"#.to_owned(),
    ];
    let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
    let document = doc(&parameters);
    assert_eq!(
        block_lines(&parameters),
        [
            "parameters",
            "  a length 10",
            "  l length \"=2 mm / 3\" (0.666667)",
            "  t angle \"=10 deg / 3\" (3.333333333)",
            "  n number \"=2 / 3\" (0.6666666666666666)",
            "  big number \"=10 ^ 20\" (1e20)",
            "  far length \"=10 ^ 13 * 1 mm\" (10000000000000)",
            "  neg length \"=-a\" (-10)",
            "  k number 1500",
            "  q angle 22.5",
        ]
    );
    // The values shown are the gate's, unrounded, for a document it takes.
    let checked = Checked::new(document.clone()).unwrap();
    let evaluated: Vec<_> = evaluate_parameters(&document.parameters)
        .into_iter()
        .map(Option::unwrap)
        .collect();
    let gated: Vec<_> = checked.parameters().iter().map(|(_, q)| *q).collect();
    assert_eq!(evaluated, gated);
    assert_eq!(evaluated[1].value.to_bits(), (2.0_f64 / 3.0).to_bits());
}

#[test]
fn a_name_not_spelled_as_one_is_quoted_so_each_parameter_keeps_its_line() {
    let parameters = [
        length("two words", "1"),
        length("a\\nb", "2"),
        length("ok", r#""=3 mm""#),
    ];
    let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
    assert_eq!(
        block_lines(&parameters),
        [
            "parameters",
            "  \"two words\" length 1",
            "  \"a\\u{a}b\" length 2",
            "  ok length \"=3 mm\" (3)",
        ]
    );
}

#[test]
fn past_the_most_parameters_none_is_evaluated_and_at_it_each_is() {
    // `MAX_PARAMETERS` parameters, the last reading the first: evaluated; one more, and the
    // gate evaluates none.
    for (count, shown) in [(MAX_PARAMETERS, "(1)"), (MAX_PARAMETERS + 1, "(?)")] {
        let mut parameters: Vec<String> = (0..count - 1)
            .map(|i| length(&format!("p{i}"), "1"))
            .collect();
        parameters.push(length("q", r#""=p0""#));
        let parameters: Vec<&str> = parameters.iter().map(String::as_str).collect();
        let lines = block_lines(&parameters);
        assert_eq!(lines.len(), count + 1);
        assert_eq!(lines[1], "  p0 length 1");
        assert_eq!(lines[count], format!("  q length \"=p0\" {shown}"));
    }
}

// `diff`.

/// Each change to the parameters from `from` to `to`, on one line as the API writes it.
fn diffed(from: &[&str], to: &[&str]) -> Vec<String> {
    lines(&diff_parameters(&doc(from), &doc(to)))
}

fn lines(changes: &[ParameterChange]) -> Vec<String> {
    changes
        .iter()
        .map(|c| write(&c.to_wire(), Layout::OneLine).unwrap())
        .collect()
}

#[test]
fn each_kind_of_change_is_its_own_entry() {
    let from = [
        r#"{"name": "w", "kind": "length", "value": 40, "note": "Along y"}"#,
        r#"{"name": "p", "kind": "length", "value": 16}"#,
        r#"{"name": "k", "kind": "length", "value": 5}"#,
        r#"{"name": "h", "kind": "length", "value": "=w / 2"}"#,
        r#"{"name": "x", "kind": "angle", "value": 30}"#,
    ];
    let to = [
        // Its value changed, its note removed.
        r#"{"name": "w", "kind": "length", "value": 41}"#,
        // Its kind alone: 16 is written alike as a length and a number.
        r#"{"name": "p", "kind": "number", "value": 16}"#,
        // A note added.
        r#"{"name": "k", "kind": "length", "value": 5, "note": "new"}"#,
        // Its expression changed.
        r#"{"name": "h", "kind": "length", "value": "=w / 3"}"#,
        // Added, at place 4; `x`, at place 4 before, removed.
        r#"{"name": "y", "kind": "length", "value": "=w"}"#,
    ];
    assert_eq!(
        diffed(&from, &to),
        [
            r#"{"parameter": "w", "field": "value", "before": 40, "after": 41}"#,
            r#"{"parameter": "w", "field": "note", "before": "Along y", "after": null}"#,
            r#"{"parameter": "p", "field": "kind", "before": "length", "after": "number"}"#,
            r#"{"parameter": "k", "field": "note", "before": null, "after": "new"}"#,
            r#"{"parameter": "h", "field": "value", "before": "=w / 2", "after": "=w / 3"}"#,
            r#"{"parameter": "y", "field": null, "before": null, "after": 4}"#,
            r#"{"parameter": "x", "field": null, "before": 4, "after": null}"#,
        ]
    );
    // A number made an expression, and back; a note changed.
    assert_eq!(
        diffed(
            &[r#"{"name": "w", "kind": "length", "value": 40, "note": "a"}"#],
            &[r#"{"name": "w", "kind": "length", "value": "=40 mm", "note": "b"}"#]
        ),
        [
            r#"{"parameter": "w", "field": "value", "before": 40, "after": "=40 mm"}"#,
            r#"{"parameter": "w", "field": "note", "before": "a", "after": "b"}"#,
        ]
    );
    assert_eq!(
        diffed(&[&length("w", r#""=40 mm""#)], &[&length("w", "40")]),
        [r#"{"parameter": "w", "field": "value", "before": "=40 mm", "after": 40}"#]
    );
    // Every field at once: kind, value, and note, in the order the document writes them.
    assert_eq!(
        diffed(
            &[r#"{"name": "w", "kind": "length", "value": 40}"#],
            &[r#"{"name": "w", "kind": "angle", "value": 45, "note": "n"}"#]
        ),
        [
            r#"{"parameter": "w", "field": "kind", "before": "length", "after": "angle"}"#,
            r#"{"parameter": "w", "field": "value", "before": 40, "after": 45}"#,
            r#"{"parameter": "w", "field": "note", "before": null, "after": "n"}"#,
        ]
    );
    // A rename is a removal and an addition: a name is a parameter's identity.
    assert_eq!(
        diffed(&[&length("w", "40")], &[&length("width", "40")]),
        [
            r#"{"parameter": "width", "field": null, "before": null, "after": 0}"#,
            r#"{"parameter": "w", "field": null, "before": 0, "after": null}"#,
        ]
    );
}

#[test]
fn nothing_changed_is_no_entry_however_it_was_spelled() {
    // An expression is held in its canonical text, a length in nanometres, a number as its
    // plain decimal: the same values spelled otherwise are no change.
    assert!(
        diffed(
            &[
                &length("a", r#""=( a2-8 )/2""#),
                &length("b", "40.0"),
                r#"{"name": "n", "kind": "number", "value": 1e3}"#,
            ],
            &[
                &length("a", r#""=(a2 - 8) / 2""#),
                &length("b", "40"),
                r#"{"name": "n", "kind": "number", "value": 1000}"#,
            ]
        )
        .is_empty()
    );
    assert!(diffed(&[], &[]).is_empty());
}

#[test]
fn changes_come_in_tos_order_then_the_removals_in_froms_and_moves_are_by_rank() {
    // From a, b, c, d to d, b, e, a, with d's value changed: among those both hold (a, b, d),
    // a's rank 0 → 2 and d's 2 → 0 (each moved), b's 1 → 1 (not, its place 1 → 1 too); e
    // added at 2, c removed from 2. In `to`'s order, d (its place, then its value), e, a;
    // then c.
    let from = [
        length("a", "1"),
        length("b", "2"),
        length("c", "3"),
        length("d", "4"),
    ];
    let to = [
        length("d", "5"),
        length("b", "2"),
        length("e", "6"),
        length("a", "1"),
    ];
    let (from, to): (Vec<&str>, Vec<&str>) = (
        from.iter().map(String::as_str).collect(),
        to.iter().map(String::as_str).collect(),
    );
    assert_eq!(
        diffed(&from, &to),
        [
            r#"{"parameter": "d", "field": null, "before": 3, "after": 0}"#,
            r#"{"parameter": "d", "field": "value", "before": 4, "after": 5}"#,
            r#"{"parameter": "e", "field": null, "before": null, "after": 2}"#,
            r#"{"parameter": "a", "field": null, "before": 0, "after": 3}"#,
            r#"{"parameter": "c", "field": null, "before": 2, "after": null}"#,
        ]
    );
    // One added at the front moves none of the others, though each one's place changes.
    let (one, two) = (length("a", "1"), length("b", "2"));
    let new = length("n", "0");
    assert_eq!(
        diffed(&[&one, &two], &[&new, &one, &two]),
        [r#"{"parameter": "n", "field": null, "before": null, "after": 0}"#]
    );
    // Two removed: in `from`'s order.
    assert_eq!(
        diffed(&[&one, &new, &two], &[&new]),
        [
            r#"{"parameter": "a", "field": null, "before": 0, "after": null}"#,
            r#"{"parameter": "b", "field": null, "before": 2, "after": null}"#,
        ]
    );
    // A name two share (a document the gate refuses): the first with the first, so the
    // second, gone, is the one removed.
    assert_eq!(
        diffed(
            &[&length("a", "1"), &length("a", "2")],
            &[&length("a", "1")]
        ),
        [r#"{"parameter": "a", "field": null, "before": 1, "after": null}"#]
    );
}

// Through a session: `text`, and `diff` with a parameter's change beside a feature's.

struct Fixture {
    _dir: TempDir,
    sessions: Sessions<Arc<FakeKernel>>,
    id: SessionId,
}

fn opened(text: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let secret = dir.path().join("secret");
    let sessions = Sessions::with_cache_opener(Arc::new(FakeKernel::new(2).unwrap()), move |c| {
        Cache::with_secret(c, &secret)
    });
    let path: &Path = &dir.path().join("a.silico");
    std::fs::write(path, text).unwrap();
    let id = answer(sessions.open(path, false)).session.unwrap().id;
    Fixture {
        _dir: dir,
        sessions,
        id,
    }
}

impl Fixture {
    fn text(&self) -> String {
        answer(self.sessions.text(&self.id, None))
            .result
            .unwrap()
            .text
    }

    fn replace(&self, text: &str) {
        let revision = answer(self.sessions.text(&self.id, None))
            .session
            .unwrap()
            .revision;
        let response = answer(
            self.sessions
                .replace_text(&self.id, revision, text.to_owned()),
        );
        assert!(response.result.unwrap().changed);
    }
}

#[test]
fn text_writes_the_block_in_canonical_form_and_diff_lists_a_parameters_change_beside_a_features() {
    let w40 = r#"{"name": "w", "kind": "length", "note": "Along y", "value": 40}"#;
    let w41 = r#"{"name": "w", "kind": "length", "note": "Along y", "value": 41}"#;
    let h = r#"{"name": "h", "kind": "length", "value": "=w/2"}"#;
    let first = one_line(&[w40, h], 40);
    let f = opened(&first);
    // The file's bytes until an edit.
    assert_eq!(f.text(), first);
    let base = answer(f.sessions.begin(&f.id)).result.unwrap().base;

    // The box alone lengthened: the text in canonical form, its block one parameter to a
    // line, each one's keys in section 3.1's order, its expression in canonical text.
    f.replace(&one_line(&[w40, h], 41));
    let canonical = |w: u32, length: u32| {
        format!(
            "{{\n  \"silico\": 1,\n  \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}},\n  \"naming\": {},\n  \"parameters\": [\n    {{\"name\": \"w\", \"kind\": \"length\", \"value\": {w}, \"note\": \"Along y\"}},\n    {{\"name\": \"h\", \"kind\": \"length\", \"value\": \"=w / 2\"}}\n  ],\n  \"features\": [\n    {{\"id\": \"k7f2qx3m\", \"type\": \"box\", \"v\": 1, \"name\": \"Block\", \"position\": [0, 0, 0], \"length\": {length}, \"width\": 20, \"height\": 10}}\n  ]\n}}\n",
            NamingScheme::NUMBER
        )
    };
    assert_eq!(f.text(), canonical(40, 41));
    let diffed = answer(f.sessions.diff(&f.id, Some(Named::Revision(base)), None))
        .result
        .unwrap();
    assert!(diffed.parameters.is_empty());

    // Then `w` too: its change an entry of its own, in `parameters`, before `changes`.
    f.replace(&one_line(&[w41, h], 41));
    assert_eq!(f.text(), canonical(41, 41));
    let diffed = answer(f.sessions.diff(&f.id, Some(Named::Revision(base)), None))
        .result
        .unwrap();
    let Named::Revision(now) = diffed.to else {
        panic!("a revision");
    };
    assert_eq!(
        write(&diffed.to_wire(), Layout::OneLine).unwrap(),
        format!(
            r#"{{"from": {}, "to": {}, "parameters": [{{"parameter": "w", "field": "value", "before": 40, "after": 41}}], "materials": [], "changes": [{{"feature": "k7f2qx3m", "name": "Block", "field": "length", "before": 40, "after": 41}}]}}"#,
            base.number(),
            now.number()
        )
    );
    // Its outline shows `h`'s new value, as section 6.4 has it: a parameter's change shows
    // every reader's new value.
    let outline = answer(f.sessions.outline(&f.id)).result.unwrap().outline;
    assert!(
        outline.starts_with(
            "parameters\n  w length 41\n    note \"Along y\"\n  h length \"=w / 2\" (20.5)\n"
        ),
        "{outline}"
    );
}

// `version`.

#[test]
fn version_gives_the_three_limits_of_expressions_and_parameters() {
    let limits = VERSION.limits;
    // Section 2.6: 1,000 bytes, 64 levels, and 1,000 parameters, each the constant the
    // reader and the gate hold to.
    assert_eq!(
        (
            limits.expression_bytes,
            limits.expression_depth,
            limits.parameters
        ),
        (1000, 64, 1000)
    );
    assert_eq!((MAX_BYTES, MAX_DEPTH, MAX_PARAMETERS), (1000, 64, 1000));
    let text = write(&limits.to_wire(), Layout::OneLine).unwrap();
    assert!(
        text.ends_with(
            r#""drag_unknowns": 256, "expression_bytes": 1000, "expression_depth": 64, "parameters": 1000, "materials": 1000}"#
        ),
        "{text}"
    );
}
