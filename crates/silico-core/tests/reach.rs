//! What an edit reaches (docs/design/m4.1-command-api.md, section 5; decision 28), on
//! documents written by hand: the features whose own values changed, compared by ID, those
//! added, and everything that uses them through what it consumes and the sketch it sweeps.
//! Every expected set is read off the documents by hand.

use std::collections::BTreeSet;
use std::time::Duration;

use silico_core::document::{Before, Document, FeatureId, QuotedIds, net_reach, read, with_users};

use crate::within::within;

/// Two sketches, a pad of the first, a pocket of the second in the pad, a box apart, a
/// second box, and a cut of the second box from the pocket: who uses whom is
/// s0000001 → p0000001 → q0000001 → c0000001, s0000002 → q0000001, and b0000001 →
/// c0000001; k7f2qx3m stands alone.
const PART: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [
  {"id": "s0000001", "type": "sketch", "v": 1, "name": "Outline", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "p0000001", "type": "pad", "v": 1, "name": "Plate", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": false}},
  {"id": "s0000002", "type": "sketch", "v": 1, "name": "Hole", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "q0000001", "type": "pocket", "v": 1, "name": "Bore", "base": "p0000001", "sketch": "s0000002", "extent": {"type": "through_all", "reversed": true}},
  {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10},
  {"id": "b0000001", "type": "box", "v": 1, "name": "Lug", "position": [100, 0, 0], "length": 10, "width": 10, "height": 10},
  {"id": "c0000001", "type": "cut", "v": 1, "name": "Notch", "base": "q0000001", "tool": "b0000001"}
]}"#;

/// What the edits from `before` to `after` reach, with nothing carried: each feature whose
/// own values changed, each added, and what uses one.
fn reached(before: &Document, after: &Document) -> BTreeSet<FeatureId> {
    net_reach(Before::Read(before), &BTreeSet::new(), after)
}

fn part() -> Document {
    read(PART.as_bytes()).unwrap()
}

/// [`PART`] with `from` replaced by `to` (exactly once).
fn edited(from: &str, to: &str) -> Document {
    assert_eq!(PART.matches(from).count(), 1, "{from}");
    read(PART.replacen(from, to, 1).as_bytes()).unwrap()
}

fn ids(texts: &[&str]) -> BTreeSet<FeatureId> {
    texts.iter().map(|t| FeatureId::new(t).unwrap()).collect()
}

#[test]
fn nothing_changed_reaches_nothing() {
    assert_eq!(reached(&part(), &part()), ids(&[]));
}

#[test]
fn a_pads_value_reaches_it_and_what_is_made_from_it() {
    let after = edited(
        r#""length": 10, "reversed": false"#,
        r#""length": 12, "reversed": false"#,
    );
    assert_eq!(
        reached(&part(), &after),
        ids(&["p0000001", "q0000001", "c0000001"])
    );
}

#[test]
fn a_sketch_reaches_what_sweeps_it() {
    // The second sketch, on another plane: the pocket sweeps it, and the cut uses the pocket.
    let after = edited(
        r#""name": "Hole", "plane": "xy""#,
        r#""name": "Hole", "plane": "xz""#,
    );
    assert_eq!(
        reached(&part(), &after),
        ids(&["s0000002", "q0000001", "c0000001"])
    );
}

/// A loft of three sections, s0000001 to s0000003, cut from a box apart by c0000001; and a
/// sweep of s0000004 along the path s0000005: s0000001, s0000002, s0000003 → k0000001 →
/// c0000001, b0000001 → c0000001, and s0000004, s0000005 → e0000001.
const LOFT_AND_SWEEP: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 11, "features": [
  {"id": "s0000001", "type": "sketch", "v": 1, "name": "Base", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "s0000002", "type": "sketch", "v": 1, "name": "Middle", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "s0000003", "type": "sketch", "v": 1, "name": "Top", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "k0000001", "type": "loft", "v": 1, "name": "Loft", "sections": ["s0000001", "s0000002", "s0000003"], "ruled": true, "closed": false},
  {"id": "b0000001", "type": "box", "v": 1, "name": "Lug", "position": [100, 0, 0], "length": 10, "width": 10, "height": 10},
  {"id": "c0000001", "type": "cut", "v": 1, "name": "Notch", "base": "k0000001", "tool": "b0000001"},
  {"id": "s0000004", "type": "sketch", "v": 1, "name": "Profile", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "s0000005", "type": "sketch", "v": 1, "name": "Path", "plane": "xz", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []},
  {"id": "e0000001", "type": "sweep", "v": 1, "name": "Tube", "sketch": "s0000004", "path": "s0000005", "orientation": "follow"}
]}"#;

#[test]
fn a_lofts_every_section_and_a_sweeps_path_reach_it() {
    // Each section a loft uses reaches it (not only its first), and a sweep's path as well
    // as its profile: edited, each reaches itself, its feature, and what consumes that.
    let edit = |from: &str, to: &str| {
        assert_eq!(LOFT_AND_SWEEP.matches(from).count(), 1, "{from}");
        let before = read(LOFT_AND_SWEEP.as_bytes()).unwrap();
        let after = read(LOFT_AND_SWEEP.replacen(from, to, 1).as_bytes()).unwrap();
        reached(&before, &after)
    };
    let replane = |name: &str, plane: &str| {
        (
            format!(r#""name": "{name}", "plane": "{plane}""#),
            format!(r#""name": "{name}", "plane": "yz""#),
        )
    };
    for (name, plane, want) in [
        ("Base", "xy", &["s0000001", "k0000001", "c0000001"][..]),
        ("Middle", "xy", &["s0000002", "k0000001", "c0000001"]),
        ("Top", "xy", &["s0000003", "k0000001", "c0000001"]),
        ("Profile", "xy", &["s0000004", "e0000001"]),
        ("Path", "xz", &["s0000005", "e0000001"]),
    ] {
        let (from, to) = replane(name, plane);
        assert_eq!(edit(&from, &to), ids(want), "{name}");
    }
}

#[test]
fn the_timeline_lists_a_lofts_every_section_and_a_sweeps_profile_and_path_as_its_inputs() {
    // The timeline's inputs read the same uses as reach: each section of the loft in the
    // order it lofts them, the sweep's profile then its path, and the cut's base then its
    // tool.
    let document = read(LOFT_AND_SWEEP.as_bytes()).unwrap();
    let got = silico_core::timeline::timeline(
        &document,
        None,
        &silico_core::timeline::Excepted::default(),
    );
    let inputs = |feature: &str| -> Vec<String> {
        let entry = got
            .features
            .iter()
            .find(|e| e.id.as_str() == feature)
            .unwrap();
        entry.inputs.iter().map(|i| i.as_str().to_owned()).collect()
    };
    assert_eq!(inputs("k0000001"), ["s0000001", "s0000002", "s0000003"]);
    assert_eq!(inputs("e0000001"), ["s0000004", "s0000005"]);
    assert_eq!(inputs("c0000001"), ["k0000001", "b0000001"]);
}

#[test]
fn a_tool_reaches_what_consumes_it_and_nothing_before() {
    let after = edited(
        r#""position": [100, 0, 0], "length": 10"#,
        r#""position": [100, 0, 0], "length": 11"#,
    );
    assert_eq!(reached(&part(), &after), ids(&["b0000001", "c0000001"]));
}

#[test]
fn a_name_a_note_and_a_fingerprint_reach_nothing() {
    let after = edited(
        r#""name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}"#,
        r#""name": "Block, renamed", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10, "note": "a note", "fingerprint": {"volume": 8000, "area": 2800, "center": [20, 10, 5], "bbox": [0, 0, 0, 40, 20, 10], "faces": 6, "edges": 12, "vertices": 8}}"#,
    );
    assert_eq!(reached(&part(), &after), ids(&[]));
}

#[test]
fn what_a_body_is_made_of_reaches_nothing() {
    // docs/design/quantities-and-materials.md, section 3.5: reaching no feature, a material
    // can't hide drift.
    let after = edited(
        r#""length": 40, "width": 20, "height": 10}"#,
        r#""length": 40, "width": 20, "height": 10, "material": "s355j216"}"#,
    );
    assert_eq!(reached(&part(), &after), ids(&[]));
}

/// A sketch whose every list is out of ID order (points pb then pa, lines nb then na,
/// circles cb then ca, arcs ab then aa, constraints k0000002 then k0000001), and a pad of
/// it. Read without the gate: only its values matter here.
const UNSORTED: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [
  {"id": "s0000001", "type": "sketch", "v": 1, "name": "Sketch", "plane": "xy", "points": [{"id": "pb000000", "x": 10, "y": 0, "construction": false}, {"id": "pa000000", "x": 0, "y": 0, "construction": false}], "lines": [{"id": "nb000000", "from": "pb000000", "to": "pa000000", "construction": false}, {"id": "na000000", "from": "pa000000", "to": "pb000000", "construction": false}], "circles": [{"id": "cb000000", "center": "pb000000", "radius": 2, "construction": false}, {"id": "ca000000", "center": "pa000000", "radius": 1, "construction": false}], "arcs": [{"id": "ab000000", "center": "pa000000", "start": "pb000000", "end": "pa000000", "construction": false}, {"id": "aa000000", "center": "pb000000", "start": "pa000000", "end": "pb000000", "construction": false}], "constraints": [{"id": "k0000002", "type": "length", "line": "na000000", "value": 10, "driving": true}, {"id": "k0000001", "type": "horizontal", "line": "na000000"}]},
  {"id": "p0000001", "type": "pad", "v": 1, "name": "Plate", "sketch": "s0000001", "extent": {"type": "one_side", "length": 10, "reversed": false}}
]}"#;

#[test]
fn canonical_order_alone_reaches_nothing() {
    let file = read(UNSORTED.as_bytes()).unwrap();
    // Its canonical text, read again: the sketch's lists in ID order.
    let canonical = read(silico_core::document::write(&file).unwrap().as_bytes()).unwrap();
    assert_ne!(file, canonical, "the lists are held in another order");
    assert!(reached(&file, &canonical).is_empty());
    assert!(reached(&canonical, &file).is_empty());
    assert!(net_reach(Before::Read(&file), &BTreeSet::new(), &canonical).is_empty());
    // A value of any list changed, or the plane, is still the sketch's change, and the
    // pad's, whichever order the lists are in.
    for (from, to) in [
        (r#""x": 10, "y": 0"#, r#""x": 11, "y": 0"#),
        (
            r#""to": "pb000000", "construction": false"#,
            r#""to": "pb000000", "construction": true"#,
        ),
        (r#""radius": 1,"#, r#""radius": 3,"#),
        (
            r#""end": "pb000000", "construction": false"#,
            r#""end": "pb000000", "construction": true"#,
        ),
        (r#""value": 10,"#, r#""value": 12,"#),
        (r#""plane": "xy""#, r#""plane": "xz""#),
    ] {
        assert_eq!(UNSORTED.matches(from).count(), 1, "{from}");
        let changed = read(UNSORTED.replacen(from, to, 1).as_bytes()).unwrap();
        assert_eq!(
            reached(&canonical, &changed),
            ids(&["s0000001", "p0000001"]),
            "{to}"
        );
    }
}

#[test]
fn a_feature_made_another_type_under_its_id_is_reached() {
    let after = edited(
        r#""type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10"#,
        r#""type": "sphere", "v": 1, "name": "Block", "position": [0, 0, 0], "radius": 5"#,
    );
    assert_eq!(reached(&part(), &after), ids(&["k7f2qx3m"]));
}

#[test]
fn a_feature_added_is_reached_and_one_removed_reaches_nothing() {
    let added = edited(
        r#""tool": "b0000001"}"#,
        r#""tool": "b0000001"}, {"id": "z0000001", "type": "sphere", "v": 1, "name": "Ball", "position": [0, 0, 0], "radius": 5}"#,
    );
    assert_eq!(reached(&part(), &added), ids(&["z0000001"]));
    // The cut removed: the features it used are as they were.
    let removed = edited(
        r#",
  {"id": "c0000001", "type": "cut", "v": 1, "name": "Notch", "base": "q0000001", "tool": "b0000001"}"#,
        "",
    );
    assert_eq!(reached(&part(), &removed), ids(&[]));
}

#[test]
fn a_feature_that_changed_what_it_uses_is_reached_with_what_uses_it() {
    // The cut's tool is now the block: the cut changed, not the block or the lug.
    let after = edited(r#""tool": "b0000001""#, r#""tool": "k7f2qx3m""#);
    assert_eq!(reached(&part(), &after), ids(&["c0000001"]));
}

#[test]
fn with_users_follows_every_use_and_leaves_out_ids_the_document_hasnt() {
    assert_eq!(
        with_users(&part(), &ids(&["s0000001", "zzzzzzzz"])),
        ids(&["s0000001", "p0000001", "q0000001", "c0000001"])
    );
    assert_eq!(with_users(&part(), &ids(&["k7f2qx3m"])), ids(&["k7f2qx3m"]));
}

#[test]
fn net_reach_carries_what_was_reached_and_an_edit_undone_reaches_nothing() {
    // An edit undone (the pad 12 long, then 10 again) leaves the part as it was: nothing.
    assert_eq!(
        net_reach(Before::Read(&part()), &ids(&[]), &part()),
        ids(&[])
    );
    // The lug carried from before (its record unwritten): it and the cut that uses it.
    assert_eq!(
        net_reach(Before::Read(&part()), &ids(&["b0000001"]), &part()),
        ids(&["b0000001", "c0000001"])
    );
    // And a change since, with what it reaches.
    let after = edited(
        r#""position": [0, 0, 0], "length": 40"#,
        r#""position": [0, 0, 0], "length": 41"#,
    );
    assert_eq!(
        net_reach(Before::Read(&part()), &ids(&["b0000001"]), &after),
        ids(&["b0000001", "c0000001", "k7f2qx3m"])
    );
}

#[test]
fn from_text_that_didnt_read_only_features_whose_ids_it_hasnt_are_reached() {
    // A merge's markers in the text before: every feature of the part but the cut is named
    // in it, quoted; the cut, whose ID it hasn't, is reached (and nothing uses it).
    let before = PART
        .replacen("[", "[\n<<<<<<< ours", 1)
        .replace(
            r#",
  {"id": "c0000001", "type": "cut", "v": 1, "name": "Notch", "base": "q0000001", "tool": "b0000001"}"#,
            "",
        );
    assert!(read(before.as_bytes()).is_err());
    assert!(!before.contains("c0000001"));
    assert_eq!(
        net_reach(
            Before::Unread(&QuotedIds::of(before.as_bytes())),
            &ids(&[]),
            &part()
        ),
        ids(&["c0000001"])
    );
    // An ID that only appears unquoted, inside another word, isn't one the text holds.
    let unquoted = before.replace(r#""id": "k7f2qx3m""#, r#""id": "xk7f2qx3m""#);
    assert_eq!(
        net_reach(
            Before::Unread(&QuotedIds::of(unquoted.as_bytes())),
            &ids(&[]),
            &part()
        ),
        ids(&["c0000001", "k7f2qx3m"])
    );
}

/// [`PART`] as a merge left it, markers and all: every feature but the cut, as the text
/// before [`from_text_that_didnt_read_only_features_whose_ids_it_hasnt_are_reached`] has it.
fn merged() -> String {
    let before = PART.replacen("[", "[\n<<<<<<< ours", 1).replace(
        r#",
  {"id": "c0000001", "type": "cut", "v": 1, "name": "Notch", "base": "q0000001", "tool": "b0000001"}"#,
        "",
    );
    assert!(read(before.as_bytes()).is_err());
    before
}

/// What the part reaches from text that didn't read, `before`.
fn reached_from(before: &str) -> BTreeSet<FeatureId> {
    net_reach(
        Before::Unread(&QuotedIds::of(before.as_bytes())),
        &ids(&[]),
        &part(),
    )
}

#[test]
fn from_text_that_didnt_read_mended_the_mends_new_features_and_what_changed_since_are_reached() {
    // The merge mended as the part: the cut, whose ID the text hadn't, is the mend's new
    // feature, reached. An edit after the mend, the block 50 long, reaches the block too,
    // against the mend; undone, only the cut again.
    let merged = merged();
    let unread = QuotedIds::of(merged.as_bytes());
    let mend = part();
    let block_50 = edited(r#""length": 40"#, r#""length": 50"#);
    let mended = |after: &Document| {
        net_reach(
            Before::Mended {
                unread: &unread,
                mend: &mend,
            },
            &ids(&[]),
            after,
        )
    };
    assert_eq!(mended(&part()), ids(&["c0000001"]));
    assert_eq!(mended(&block_50), ids(&["c0000001", "k7f2qx3m"]));
    // From the merge alone, the block's edit isn't seen: its ID was in the text.
    assert_eq!(
        net_reach(Before::Unread(&unread), &ids(&[]), &block_50),
        ids(&["c0000001"])
    );
    // The lug, which the cut uses, edited after the mend: the cut is reached through it.
    let lug = edited(
        r#""length": 10, "width": 10"#,
        r#""length": 20, "width": 10"#,
    );
    assert_eq!(mended(&lug), ids(&["b0000001", "c0000001"]));
}

#[test]
fn from_text_that_didnt_read_mended_without_a_feature_it_held_putting_it_back_reaches_it_not() {
    // The merge mended without the block, whose ID the merged text holds, and an edit after
    // the mend puts it back: the block is one the text had, so it keeps its stored record
    // and isn't reached; only the cut, whose ID the text hadn't, is.
    let merged = merged();
    let unread = QuotedIds::of(merged.as_bytes());
    let mend = edited(
        r#"
  {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10},"#,
        "",
    );
    assert!(unread.holds(&FeatureId::new("k7f2qx3m").unwrap()));
    assert_eq!(
        net_reach(
            Before::Mended {
                unread: &unread,
                mend: &mend,
            },
            &ids(&[]),
            &part(),
        ),
        ids(&["c0000001"])
    );
}

#[test]
fn from_text_mended_a_feature_added_after_the_mend_is_reached() {
    // A sphere whose ID neither the merged text nor the mend has, added after the mend: it
    // is reached, with the cut the mend brought.
    let merged = merged();
    let unread = QuotedIds::of(merged.as_bytes());
    let mend = part();
    let added = edited(
        r#""tool": "b0000001"}"#,
        r#""tool": "b0000001"}, {"id": "n0000001", "type": "sphere", "v": 1, "name": "Ball", "position": [0, 0, 0], "radius": 5}"#,
    );
    assert_eq!(
        net_reach(
            Before::Mended {
                unread: &unread,
                mend: &mend,
            },
            &ids(&[]),
            &added,
        ),
        ids(&["c0000001", "n0000001"])
    );
}

#[test]
fn from_text_mended_a_feature_removed_after_the_mend_is_not_reached() {
    // The block removed after the mend: nothing used it, so only the cut is reached. The cut
    // removed after the mend: the features it used are as they were, and it, gone, isn't
    // reached either.
    let merged = merged();
    let unread = QuotedIds::of(merged.as_bytes());
    let mend = part();
    let mended = |after: &Document| {
        net_reach(
            Before::Mended {
                unread: &unread,
                mend: &mend,
            },
            &ids(&[]),
            after,
        )
    };
    let no_block = edited(
        r#"
  {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10},"#,
        "",
    );
    assert_eq!(mended(&no_block), ids(&["c0000001"]));
    let no_cut = edited(
        r#",
  {"id": "c0000001", "type": "cut", "v": 1, "name": "Notch", "base": "q0000001", "tool": "b0000001"}"#,
        "",
    );
    assert_eq!(mended(&no_cut), ids(&[]));
}

#[test]
fn from_text_that_didnt_read_an_id_written_with_escapes_is_held() {
    // The block's ID with its last letter escaped, as JSON may write any character: the
    // text holds k7f2qx3m all the same, so only the cut is reached.
    let escaped = merged().replace(r#""id": "k7f2qx3m""#, r#""id": "k7f2qx3\u006d""#);
    assert!(!escaped.contains("k7f2qx3m"));
    assert_eq!(reached_from(&escaped), ids(&["c0000001"]));
    // Every character escaped.
    let all = merged().replace(
        r#""id": "k7f2qx3m""#,
        r#""id": "\u006b\u0037\u0066\u0032\u0071\u0078\u0033\u006d""#,
    );
    assert_eq!(reached_from(&all), ids(&["c0000001"]));
    // An escape that decodes to another ID isn't this one's.
    let other = merged().replace(r#""id": "k7f2qx3m""#, r#""id": "k7f2qx3\u006e""#);
    assert_eq!(reached_from(&other), ids(&["c0000001", "k7f2qx3m"]));
}

#[test]
fn from_text_that_didnt_read_a_stray_quote_hides_no_id_after_it() {
    // A quote the merge left on the marker's line: pairing quotes from the start would take
    // every string after it for the space between two, and every ID for new.
    let stray = merged().replacen("<<<<<<< ours", "<<<<<<< \"ours", 1);
    assert_eq!(reached_from(&stray), ids(&["c0000001"]));
}

#[test]
fn from_text_that_didnt_read_a_feature_that_uses_a_new_one_is_reached() {
    // Before: no lug, and the cut's tool the block. After (the part): the lug is new, and
    // the cut, whose ID the text holds, uses it now: both are reached. The cut's name, a
    // quote then the lug's ID, holds the ID after an escaped quote, which ends no string:
    // the text doesn't hold the lug's ID quoted.
    let before = PART.replacen("[", "[\n<<<<<<< ours", 1)
        .replace(
            r#",
  {"id": "b0000001", "type": "box", "v": 1, "name": "Lug", "position": [100, 0, 0], "length": 10, "width": 10, "height": 10}"#,
            "",
        )
        .replace(r#""tool": "b0000001""#, r#""tool": "k7f2qx3m""#)
        .replace(r#""name": "Notch""#, r#""name": "\"b0000001""#);
    assert_eq!(before.matches("b0000001").count(), 1);
    assert_eq!(reached_from(&before), ids(&["b0000001", "c0000001"]));
}

#[test]
fn from_a_large_text_that_didnt_read_what_edits_reach_is_found_promptly() {
    // Five thousand boxes, the text before them with a merge's markers: each ID is held, so
    // nothing is reached. Searching the text for each ID would read its 0.8 MB five
    // thousand times over (4e9 bytes); one pass reads it once.
    let boxes: Vec<String> = (0..5000)
        .map(|i| {
            format!(
                r#"{{"id": "b{i:07}", "type": "box", "v": 1, "name": "Box", "position": [{i}, 0, 0], "length": 1, "width": 1, "height": 1}}"#
            )
        })
        .collect();
    let text = format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 5, "features": [
{}
]}}"#,
        boxes.join(",\n")
    );
    let after = read(text.as_bytes()).unwrap();
    let before = text.replacen("[\n", "[\n<<<<<<< ours\n", 1);
    assert!(read(before.as_bytes()).is_err());
    // Milliseconds of CPU: two seconds is room to spare.
    let reached = within(Duration::from_secs(2), move || {
        net_reach(
            Before::Unread(&QuotedIds::of(before.as_bytes())),
            &BTreeSet::new(),
            &after,
        )
    });
    assert_eq!(reached, ids(&[]));
}
