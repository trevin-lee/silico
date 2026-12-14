//! Sweep 4: `sweep` and `sweep_cut` read, written, and checked by the gate
//! (docs/ports/sweep.md, section 7, the gate's table): the path a sketch before the sweep,
//! not its profile's, with a curve that isn't construction. Whether its curves make one
//! chain is the rebuild's (path_sweep_rebuild.rs).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::path_sweeps::{arc, circle, line_as, path_sweep as sweep, point};
use super::sweeps;

use silico_core::ErrorCode;
use silico_core::document::{Operation, SweepOrientation, read, write, write_feature};
use sweeps::*;

/// The profile, an empty sketch s0000001 on XY (the gate reads none of its curves), and
/// the path, sketch s0000002 on XZ of these elements; then the sweep e0000001 along it.
fn along(points: &[String], lines: &[String], circles: &[String], arcs: &[String]) -> Vec<String> {
    vec![
        empty_sketch("s0000001", "Profile", "xy"),
        sketch_of("s0000002", "xz", points, lines, circles, arcs),
        sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
    ]
}

fn problems_along(
    points: &[String],
    lines: &[String],
    circles: &[String],
    arcs: &[String],
) -> Vec<silico_core::Error> {
    let features = along(points, lines, circles, arcs);
    let features: Vec<&str> = features.iter().map(String::as_str).collect();
    match checked(&features) {
        Ok(()) => Vec::new(),
        Err(invalid) => {
            assert_eq!(invalid.total(), invalid.errors().len() as u64);
            invalid.errors().to_vec()
        }
    }
}

/// The line, arc, line of the note's tube (section 8, S4): (0, 0) to (50, 0), a quarter
/// arc about (50, 10) to (60, 10), and on to (60, 60).
fn tube_path() -> (Vec<String>, Vec<String>, Vec<String>) {
    (
        vec![
            point("pa000001", 0.0, 0.0),
            point("pa000002", 50.0, 0.0),
            point("pa000003", 50.0, 10.0),
            point("pa000004", 60.0, 10.0),
            point("pa000005", 60.0, 60.0),
        ],
        vec![
            line_as("na000001", "pa000001", "pa000002", false),
            line_as("na000002", "pa000004", "pa000005", false),
        ],
        vec![arc("aa000001", "pa000003", "pa000002", "pa000004")],
    )
}

#[track_caller]
fn assert_path_refusal(
    error: &silico_core::Error,
    message: &str,
    elements: &[&str],
    total: u64,
    suggestion: &str,
) {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
    assert_eq!(error.feature(), Some("e0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some("path"), "{error:?}");
    assert_eq!(error.message(), message);
    assert_eq!(error.elements(), elements);
    assert_eq!(error.elements_total(), total);
    assert_eq!(error.suggestion(), Some(suggestion));
}

#[test]
fn a_sweep_and_a_sweep_cut_are_read_as_written_and_written_back_the_same() {
    let (points, lines, arcs) = tube_path();
    let text = document(&[
        &empty_sketch("s0000001", "Profile", "xy"),
        &sketch_of("s0000002", "xz", &points, &lines, &[], &arcs),
        &block("k7f2qx3m"),
        &sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
        &sweep(
            "e0000002",
            "sweep_cut",
            Some("k7f2qx3m"),
            "s0000001",
            "s0000002",
            "fixed",
        ),
    ]);
    let document = read(text.as_bytes()).unwrap();
    let [_, _, _, tube, cut] = &document.features[..] else {
        panic!("five features");
    };
    assert_eq!(
        tube.operation,
        Operation::PathSweep {
            base: None,
            sketch: id("s0000001"),
            path: id("s0000002"),
            orientation: SweepOrientation::Follow,
        }
    );
    assert_eq!(
        cut.operation,
        Operation::PathSweepCut {
            base: id("k7f2qx3m"),
            sketch: id("s0000001"),
            path: id("s0000002"),
            orientation: SweepOrientation::Fixed,
        }
    );
    assert_eq!(tube.operation.type_name(), "sweep");
    assert_eq!(cut.operation.type_name(), "sweep_cut");
    assert_eq!(cut.operation.path(), Some(&id("s0000002")));
    // Its members in the design's order: base, sketch, path, orientation.
    assert_eq!(
        write_feature(cut).unwrap(),
        r#"{"id": "e0000002", "type": "sweep_cut", "v": 1, "name": "Sweep", "base": "k7f2qx3m", "sketch": "s0000001", "path": "s0000002", "orientation": "fixed"}"#
    );
    assert_eq!(
        write_feature(tube).unwrap(),
        r#"{"id": "e0000001", "type": "sweep", "v": 1, "name": "Sweep", "sketch": "s0000001", "path": "s0000002", "orientation": "follow"}"#
    );
    let written = write(&document).unwrap();
    assert_eq!(read(written.as_bytes()).unwrap(), document);
    assert_eq!(write(&read(written.as_bytes()).unwrap()).unwrap(), written);
    assert!(!written.contains("null"), "{written}");
}

#[test]
fn an_orientation_not_follow_or_fixed_or_a_member_missing_is_refused_by_the_reader() {
    let refused = |feature: &str| {
        read(
            document(&[
                &empty_sketch("s0000001", "Profile", "xy"),
                &empty_sketch("s0000002", "Path", "xz"),
                &block("k7f2qx3m"),
                feature,
            ])
            .as_bytes(),
        )
        .unwrap_err()
    };
    let follow = sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow");
    for word in ["Follow", "perpendicular", "parallel", "", "frenet"] {
        let error = refused(&follow.replace("\"follow\"", &format!("\"{word}\"")));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{word}: {error:?}");
        assert!(error.message().contains("orientation"), "{word}: {error:?}");
    }
    let error = refused(&follow.replace("\"follow\"", "null"));
    assert!(error.message().contains("orientation"), "{error:?}");
    for member in ["\"path\": \"s0000002\", ", ", \"orientation\": \"follow\""] {
        let error = refused(&follow.replace(member, ""));
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{member}: {error:?}");
    }
    // A cut has a base, always.
    let error = refused(&sweep(
        "e0000001",
        "sweep_cut",
        None,
        "s0000001",
        "s0000002",
        "follow",
    ));
    assert!(error.message().contains("base"), "{error:?}");
    // A sweep's base, if written, is an ID; the file never writes null.
    let error = refused(&follow.replace("\"sketch\"", "\"base\": null, \"sketch\""));
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
}

#[test]
fn a_path_not_a_sketch_before_it_or_the_profiles_own_sketch_is_refused() {
    let profile = empty_sketch("s0000001", "Profile", "xy");
    let (points, lines, arcs) = tube_path();
    let path = sketch_of("s0000002", "xz", &points, &lines, &[], &arcs);
    let advice = "use the ID of a sketch before this feature";
    assert_refused(
        &problem(&[
            &profile,
            &sweep("e0000001", "sweep", None, "s0000001", "s0000009", "follow"),
        ]),
        "e0000001",
        "path",
        "path s0000009 isn't the ID of any feature",
        advice,
    );
    assert_refused(
        &problem(&[
            &profile,
            &sweep("e0000001", "sweep", None, "s0000001", "e0000001", "follow"),
        ]),
        "e0000001",
        "path",
        "path e0000001 is this feature: a feature can't use itself",
        advice,
    );
    assert_refused(
        &problem(&[
            &profile,
            &block("k7f2qx3m"),
            &sweep("e0000001", "sweep", None, "s0000001", "k7f2qx3m", "follow"),
        ]),
        "e0000001",
        "path",
        "path k7f2qx3m is k7f2qx3m (\"Block\"), a box, not a sketch",
        advice,
    );
    assert_refused(
        &problem(&[
            &profile,
            &sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
            &path,
        ]),
        "e0000001",
        "path",
        "path s0000002 is s0000002 (\"Sketch\"), which comes after this feature: a feature may use only features before it",
        "move this feature after the sketch it sweeps along, or use a sketch before it",
    );
    // A path after the sweep, of construction curves only, is refused for coming after
    // alone (`problem` takes exactly one): what it holds is read only of a sketch before.
    let construction = sketch_of(
        "s0000002",
        "xz",
        &[point("pa000001", 0.0, 0.0), point("pa000002", 0.0, 5.0)],
        &[line_as("na000001", "pa000001", "pa000002", true)],
        &[],
        &[],
    );
    assert_refused(
        &problem(&[
            &profile,
            &sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
            &construction,
        ]),
        "e0000001",
        "path",
        "path s0000002 is s0000002 (\"Sketch\"), which comes after this feature: a feature may use only features before it",
        "move this feature after the sketch it sweeps along, or use a sketch before it",
    );
    // The profile's own sketch: its curves would be the path and the profile at once.
    let both = sketch_of("s0000001", "xz", &points, &lines, &[], &arcs);
    assert_refused(
        &problem(&[
            &both,
            &sweep("e0000001", "sweep", None, "s0000001", "s0000001", "follow"),
        ]),
        "e0000001",
        "path",
        "path s0000001 is the sketch its profile is, sketch s0000001: a sweep sweeps one sketch's profile along another's curves",
        "draw the path in a sketch of its own",
    );
    // Its profile's sketch is checked as a pad's: the path's checks are its own.
    let refused = checked(&[
        &path,
        &sweep("e0000001", "sweep", None, "s0000009", "s0000002", "follow"),
    ])
    .unwrap_err();
    assert_eq!(refused.total(), 1, "{:#?}", refused.errors());
    assert_eq!(refused.errors()[0].parameter(), Some("sketch"));
    // The path a cut sweeps along is checked as a sweep's.
    let refused = problem(&[
        &profile,
        &block("k7f2qx3m"),
        &sweep(
            "e0000001",
            "sweep_cut",
            Some("k7f2qx3m"),
            "s0000001",
            "s0000009",
            "follow",
        ),
    ]);
    assert_eq!(refused.parameter(), Some("path"));
    assert_eq!(
        refused.message(),
        "path s0000009 isn't the ID of any feature"
    );
}

#[test]
fn a_chain_open_or_closed_of_lines_arcs_or_one_circle_is_a_path_by_its_text() {
    let (points, lines, arcs) = tube_path();
    assert!(problems_along(&points, &lines, &[], &arcs).is_empty());
    // A closed square, its curves in any order of IDs.
    let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
    let corners: Vec<String> = square
        .iter()
        .enumerate()
        .map(|(i, &(x, y))| point(&format!("pa00000{}", i + 1), x, y))
        .collect();
    let sides: Vec<String> = (0..4)
        .map(|i| {
            line_as(
                &format!("na00000{}", 4 - i),
                &format!("pa00000{}", i + 1),
                &format!("pa00000{}", (i + 1) % 4 + 1),
                false,
            )
        })
        .collect();
    assert!(problems_along(&corners, &sides, &[], &[]).is_empty());
    // One circle, and construction anywhere beside a chain.
    let centre = vec![point("pa000001", 0.0, 0.0), point("pa000002", 5.0, 0.0)];
    assert!(
        problems_along(
            &centre,
            &[],
            &[circle("ca000001", "pa000001", 5.0, false)],
            &[]
        )
        .is_empty()
    );
    let mut lines_too = lines.clone();
    lines_too.push(line_as("nz000001", "pa000002", "pa000003", true));
    lines_too.push(line_as("nz000002", "pa000002", "pa000005", true));
    assert!(
        problems_along(
            &points,
            &lines_too,
            &[circle("cz000001", "pa000001", 3.0, true)],
            &arcs
        )
        .is_empty()
    );
}

#[test]
fn a_path_of_no_curve_but_construction_is_refused() {
    let message = "sweep e0000001's path, sketch s0000002, has no curve but construction: a path is its sketch's curves that aren't construction";
    let advice = "draw the path in sketch s0000002, or switch its curves from construction";
    let refusals = problems_along(&[], &[], &[], &[]);
    assert_eq!(refusals.len(), 1, "{refusals:#?}");
    assert_path_refusal(&refusals[0], message, &[], 0, advice);
    let points = vec![point("pa000001", 0.0, 0.0), point("pa000002", 5.0, 0.0)];
    let refusals = problems_along(
        &points,
        &[line_as("na000001", "pa000001", "pa000002", true)],
        &[circle("ca000001", "pa000001", 5.0, true)],
        &[],
    );
    assert_eq!(refusals.len(), 1, "{refusals:#?}");
    assert_path_refusal(&refusals[0], message, &[], 0, advice);
    // A construction arc alone, about pa000003 from pa000001 to pa000002.
    let points = vec![
        point("pa000001", 5.0, 0.0),
        point("pa000002", 0.0, 5.0),
        point("pa000003", 0.0, 0.0),
    ];
    let construction_arc = arc("aa000001", "pa000003", "pa000001", "pa000002")
        .replace(r#""construction": false"#, r#""construction": true"#);
    let refusals = problems_along(&points, &[], &[], &[construction_arc]);
    assert_eq!(refusals.len(), 1, "{refusals:#?}");
    assert_path_refusal(&refusals[0], message, &[], 0, advice);
    // The same arc not construction, alone: a path, so the gate reads an arc's flag.
    let drawn_arc = arc("aa000001", "pa000003", "pa000001", "pa000002");
    let refusals = problems_along(&points, &[], &[], &[drawn_arc]);
    assert!(refusals.is_empty(), "{refusals:#?}");
}

#[test]
fn a_path_that_branches_or_is_in_pieces_is_taken_by_the_gate_and_left_to_the_rebuild() {
    // Whether a path's curves make one chain is the rebuild's (docs/ports/sweep.md, section
    // 7): the gate takes a T, two lines apart, a chain beside a circle, two circles about one
    // centre, and a T beside a line apart, so the path's sketch can be edited through them
    // (path_sweep_rebuild.rs has the sweep's refusals of each).
    let points = vec![
        point("pa000001", 0.0, 0.0),
        point("pa000002", 10.0, 0.0),
        point("pa000003", -10.0, 0.0),
        point("pa000004", 0.0, 10.0),
        point("pa000005", 50.0, 50.0),
        point("pa000006", 60.0, 50.0),
    ];
    let t = vec![
        line_as("na000001", "pa000001", "pa000002", false),
        line_as("na000002", "pa000003", "pa000001", false),
        line_as("na000003", "pa000001", "pa000004", false),
    ];
    assert!(problems_along(&points, &t, &[], &[]).is_empty());
    let apart = vec![
        line_as("na000001", "pa000001", "pa000002", false),
        line_as("na000002", "pa000005", "pa000006", false),
    ];
    assert!(problems_along(&points, &apart, &[], &[]).is_empty());
    let (mut chain_points, lines, arcs) = tube_path();
    chain_points.push(point("pz000001", 100.0, 100.0));
    assert!(
        problems_along(
            &chain_points,
            &lines,
            &[circle("ca000001", "pz000001", 5.0, false)],
            &arcs
        )
        .is_empty()
    );
    let centre = vec![point("pa000001", 0.0, 0.0)];
    let circles = [
        circle("ca000002", "pa000001", 5.0, false),
        circle("ca000001", "pa000001", 3.0, false),
    ];
    assert!(problems_along(&centre, &[], &circles, &[]).is_empty());
    let mut both = t.clone();
    both.push(line_as("na000004", "pa000005", "pa000006", false));
    assert!(problems_along(&points, &both, &[], &[]).is_empty());
}

#[test]
fn a_sweep_cuts_path_refusals_name_it_a_sweep_cut() {
    let refused = problem(&[
        &empty_sketch("s0000001", "Profile", "xy"),
        &empty_sketch("s0000002", "Path", "xz"),
        &block("k7f2qx3m"),
        &sweep(
            "e0000001",
            "sweep_cut",
            Some("k7f2qx3m"),
            "s0000001",
            "s0000002",
            "fixed",
        ),
    ]);
    assert_eq!(
        refused.message(),
        "sweep_cut e0000001's path, sketch s0000002, has no curve but construction: a path is its sketch's curves that aren't construction"
    );
    assert_eq!(refused.parameter(), Some("path"));
}

#[test]
fn a_sweep_is_a_child_of_its_path_in_removals_moves_and_suppression() {
    use silico_core::document::{chain, validate};
    // The profile s0000001, the tube's path s0000002, a third sketch s0000003, and the
    // sweep e0000001 along s0000002: its path can't be removed from under it, nor the sweep
    // moved before it, and a path suppressed while its sweep isn't is refused at `path`.
    let (points, lines, arcs) = tube_path();
    let features = [
        empty_sketch("s0000001", "Profile", "xy"),
        sketch_of("s0000002", "xz", &points, &lines, &[], &arcs),
        empty_sketch("s0000003", "Other", "yz"),
        sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
    ];
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let checked = checked_document(&texts);
    let refused = chain::remove(&checked, &id("s0000002")).unwrap_err();
    assert_eq!(
        refused.message(),
        "e0000001 sweeps along s0000002 as its path, so s0000002 can't be removed"
    );
    assert_eq!(
        refused.suggestion(),
        Some("remove e0000001 first, or set its path to another sketch")
    );
    // Moved before s0000003 it still comes after its path: from place 3 to place 2.
    let moved = chain::move_feature(&checked, &id("e0000001"), Some(&id("s0000003"))).unwrap();
    assert_eq!((moved.from, moved.to, moved.changed), (3, 2, true));
    assert!(moved.rewired.is_empty(), "{:?}", moved.rewired);
    // Before its path, after its profile: refused naming the path.
    let refused =
        chain::move_feature(&checked, &id("e0000001"), Some(&id("s0000002"))).unwrap_err();
    assert_eq!(
        refused.message(),
        "e0000001 would come before s0000002, which it sweeps along as its path"
    );
    assert_eq!(refused.feature(), Some("e0000001"));
    assert_eq!(refused.parameter(), Some("before"));
    assert_eq!(
        refused.suggestion(),
        Some("move s0000002 first, or move e0000001 after it")
    );
    // The path suppressed alone: refused at the sweep's path; with the sweep, both pass.
    let document = read(document(&texts).as_bytes()).unwrap();
    let mut suppressed = document.clone();
    suppressed.features[1].suppressed = true;
    let invalid = validate(&suppressed).unwrap_err();
    let error = &invalid.errors()[0];
    assert_eq!(error.feature(), Some("e0000001"), "{error:?}");
    assert_eq!(error.parameter(), Some("path"), "{error:?}");
    assert!(
        error.message().contains("its path s0000002 is suppressed"),
        "{error:?}"
    );
    suppressed.features[3].suppressed = true;
    validate(&suppressed).unwrap();
    // The profile's sketch suppressed alone is refused at `sketch`, as a pad's is.
    let mut profile = document;
    profile.features[0].suppressed = true;
    let invalid = validate(&profile).unwrap_err();
    assert_eq!(invalid.errors()[0].parameter(), Some("sketch"));
}

#[test]
fn a_path_suppressed_suppresses_its_sweep_and_the_sweep_unsuppressed_brings_it_back() {
    use silico_core::document::{Checked, suppression};
    let (points, lines, arcs) = tube_path();
    let features = [
        empty_sketch("s0000001", "Profile", "xy"),
        sketch_of("s0000002", "xz", &points, &lines, &[], &arcs),
        sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
    ];
    let texts: Vec<&str> = features.iter().map(String::as_str).collect();
    let suppressed = suppression::suppress(&checked_document(&texts), &id("s0000002")).unwrap();
    assert_eq!(suppressed.suppressed, [id("s0000002"), id("e0000001")]);
    let checked = Checked::new(suppressed.document).unwrap();
    let back = suppression::unsuppress(&checked, &id("e0000001")).unwrap();
    assert_eq!(back.unsuppressed, [id("s0000002"), id("e0000001")]);
    Checked::new(back.document).unwrap();
}

#[test]
fn the_outline_says_a_sweeps_and_a_sweep_cuts_path_and_orientation() {
    // Each sweep's line: its base if it has one, its profile's sketch, its path, and its
    // orientation, as the document writes them.
    let text = document(&[
        &empty_sketch("s0000001", "Profile", "xy"),
        &empty_sketch("s0000002", "Path", "xz"),
        &sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow"),
        &block("k7f2qx3m"),
        &sweep(
            "e0000002",
            "sweep_cut",
            Some("k7f2qx3m"),
            "s0000001",
            "s0000002",
            "fixed",
        ),
    ]);
    let outline = silico_core::command::outline(&read(text.as_bytes()).unwrap());
    let line = |id: &str| {
        outline
            .lines()
            .find(|l| l.starts_with(id))
            .unwrap_or_else(|| panic!("{outline}"))
            .to_owned()
    };
    assert_eq!(
        line("e0000001"),
        "e0000001 \"Sweep\" sweep sketch s0000001, path s0000002, orientation follow"
    );
    assert_eq!(
        line("e0000002"),
        "e0000002 \"Sweep\" sweep_cut base k7f2qx3m, sketch s0000001, path s0000002, orientation fixed"
    );
}
