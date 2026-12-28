//! The sketch-edit oracle (tests/oracle/sketch-edits/, held for the maintainer): every case
//! agrees with FreeCAD 1.1.3 modulo docs/ports/sketch-edit.md, or is one of the differences
//! reported for a decision; and the harness catches a real difference, a Silico result
//! changed by hand being reported, while a divergence the note states is excused only where
//! the note says. Expected values are worked by hand from the cases' drawings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;

use silico_core::document::sketch_edit::Edited;
use silico_core::document::{
    Checked, Coordinate, ElementId, Form, Length, LineSide, Operation, Reference, Sketch,
    SketchConstraint, SketchPoint, read,
};
use silico_core::sketch::{SketchWorker, Translation};
use silico_oracle::sketch::{FreecadGeometry, freecad_sketch};
use silico_oracle::sketch_edit::nudge::{NUDGES, freecad_nudged, settled};
use silico_oracle::sketch_edit::rerun::{REPRODUCED, Reran, rejudge, rerun_differing};
use silico_oracle::sketch_edit::{
    self, Edit, EditCase, ExtendBy, FcConstraint, FcGeometry, FreecadEdit, FreecadEdited, KNOWN,
    PlacedSolve, Plan, Prepared, Refusal, Rule, SilicoSide, Theirs, VALUE_TOLERANCE, Verdict,
    freecad_outcomes, plan, prepare, rule, silico_side, verdict, without_known,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn cases(names: &[&str]) -> Vec<EditCase> {
    let all = sketch_edit::load(Path::new(CASES)).unwrap();
    names
        .iter()
        .map(|n| {
            all.iter()
                .find(|c| c.name == *n)
                .unwrap_or_else(|| panic!("no case {n}"))
                .clone()
        })
        .collect()
}

/// The cases named, prepared, with FreeCAD's outcome of each (one run of FreeCAD).
fn both(names: &[&str]) -> (Vec<EditCase>, Vec<Prepared>, Vec<Option<Theirs>>) {
    let cases = cases(names);
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = cases
        .iter()
        .map(|c| prepare(c, &mut worker).unwrap())
        .collect();
    let theirs = freecad_outcomes(&prepared).unwrap();
    (cases, prepared, theirs)
}

/// `p` with Silico's edited sketch replaced by `change` of it, through the gate and solved
/// again.
fn changed(case: &EditCase, p: &Prepared, change: impl FnOnce(&mut Sketch)) -> Prepared {
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{}: Silico didn't edit it: {:?}", p.name, p.silico);
    };
    let mut edited: Edited = s.edited.clone();
    change(&mut edited.sketch);
    let mut worker = SketchWorker::start().unwrap();
    let silico = silico_side(&case.document, case.feature, edited, &mut worker).unwrap();
    assert!(
        matches!(silico, SilicoSide::Edited(_)),
        "the change made a sketch the gate refuses: {silico:?}"
    );
    Prepared {
        silico,
        ..p.clone()
    }
}

fn id(text: &str) -> ElementId {
    ElementId::new(text).unwrap()
}

fn agrees(v: &Verdict) {
    assert!(v.how.is_empty(), "{v}");
}

#[test]
fn every_case_agrees_with_freecad_modulo_the_note_or_is_a_reported_difference() {
    let all = sketch_edit::load(Path::new(CASES)).unwrap();
    // Every case runs FreeCAD (#251's condition b): no plan is FreeCAD's refusal before it.
    let mut worker = SketchWorker::start().unwrap();
    for case in &all {
        let p = prepare(case, &mut worker).unwrap();
        assert!(
            matches!(p.plan, Plan::Run { .. }),
            "{}: {:?}",
            p.name,
            p.plan
        );
    }
    let verdicts = sketch_edit::run(&all).unwrap();
    assert_eq!(verdicts.len(), all.len());
    let (differ, shown, stale) = without_known(verdicts, KNOWN);
    let differ: Vec<String> = differ.iter().map(ToString::to_string).collect();
    assert!(differ.is_empty(), "{differ:#?}");
    assert!(stale.is_empty(), "{stale:#?}");
    // Every known difference of the case file shows (the sweep's are known by their names).
    let of_the_file = KNOWN
        .iter()
        .filter(|k| all.iter().any(|c| c.name == k.case))
        .count();
    assert_eq!(shown.len(), of_the_file, "{shown:#?}");
}

#[test]
fn a_merge_that_would_make_a_constraint_hold_its_own_curve_agrees_with_freecads_rollback() {
    // A merge after which an `on` would hold an arc's own centre on the arc, which Silico
    // refuses as the gate's rule for the merged sketch (#se-a-curve-s-own-point-constrained,
    // #se-the-merged-sketch-is-gated). FreeCAD 1.1.3 makes the merge, its solve failing (-1), which
    // its Coincident command rolls back (#se-any-result-whose-solve-is-worse): both refuse. (An
    // `on` held on its own curve's end is dropped as implied instead,
    // #se-an-on-the-merge-makes-hold.)
    let mut cases = vec![holds_own_centre()];
    // `--seed 43`'s case 6, a symmetric that would mirror an end of its line about it: the
    // rule too, though FreeCAD's answer there varies run to run (KNOWN).
    let mut sweep = silico_oracle::generate::sketch_edit_cases(43, 500).unwrap();
    cases.push(sweep.swap_remove(6));
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = cases
        .iter()
        .map(|c| prepare(c, &mut worker).unwrap())
        .collect();
    assert!(
        matches!(rule(&prepared[1]), Some(Rule::MergeHoldsOwn(id)) if id == "k0000032"),
        "{:?}",
        prepared[1].silico
    );
    let prepared = &prepared[..1];
    // A merge that would make a constraint name a point twice is its own rule, not this one.
    let (_, twice, _) = both(&["merge_with_constraint_between"]);
    assert!(
        matches!(rule(&twice[0]), Some(Rule::MergeNamesTwice(_))),
        "{:?}",
        twice[0].silico
    );
    let theirs = freecad_outcomes(prepared).unwrap();
    for (p, fc) in prepared.iter().zip(&theirs) {
        assert!(
            matches!(rule(p), Some(Rule::MergeHoldsOwn(_))),
            "{}: {:?}",
            p.name,
            p.silico
        );
        assert!(
            sketch_edit::rolled_back_worse(p, fc.as_ref()),
            "{}: {fc:?}",
            p.name
        );
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert!(
            v.refused
                && v.modulo
                    .iter()
                    .any(|c| c == "se-a-curve-s-own-point-constrained")
                && v.modulo
                    .iter()
                    .any(|c| c == "se-the-merged-sketch-is-gated"),
            "{v:?}"
        );
        // FreeCAD otherwise: its solve no worse than before, its edit raising, a constraint
        // of the case's changed, its merge's coincidence missing, a geometry made: a
        // difference each.
        let changes: Vec<(&str, Doctoring)> = vec![
            (
                "its solve no worse",
                Box::new(|fc| fc.after = fc.before.clone()),
            ),
            (
                "a constraint of the case's made a reference",
                Box::new(|fc| {
                    let named = fc
                        .constraints
                        .iter_mut()
                        .find(|c| !c.name.is_empty())
                        .unwrap();
                    named.driving = false;
                }),
            ),
            (
                "the merge's coincidence missing",
                Box::new(|fc| {
                    fc.constraints.pop();
                }),
            ),
            (
                "a geometry made",
                Box::new(|fc| {
                    let mut made = fc.geometry[0].clone();
                    made.id = 999;
                    fc.geometry.push(made.clone());
                    fc.edited.push(made);
                }),
            ),
        ];
        for (what, change) in changes {
            let made = doctored(fc, |fc| change(fc));
            assert!(
                !sketch_edit::rolled_back_worse(p, Some(&made)),
                "{}: {what}",
                p.name
            );
            let v = verdict(p, Some(&made));
            assert!(!v.refused && !v.how.is_empty(), "{}: {what}: {v:?}", p.name);
        }
        let v = verdict(p, Some(&Theirs::Failed("refused by hand".to_owned())));
        assert!(!v.refused && v.how.len() == 1, "{}: {v:?}", p.name);
        // The same refusal naming a constraint that holds nothing of its own curve: not the
        // rule.
        let SilicoSide::Refused(r) = &p.silico else {
            panic!("{}: {:?}", p.name, p.silico);
        };
        let mut r = r.clone();
        r.elements[0] = "k0099999".to_owned();
        let none = Prepared {
            silico: SilicoSide::Refused(r.clone()),
            ..p.clone()
        };
        assert!(rule(&none).is_none(), "{}", p.name);
        // Naming a constraint of the sketch that holds nothing of its own curve (490's
        // horizontal, k0000009): not the rule.
        if let Some(other) = p.sketch.constraints.iter().find(|k| k.id == id("k0000009")) {
            r.elements[0] = other.id.to_string();
            let wrong = Prepared {
                silico: SilicoSide::Refused(r),
                ..p.clone()
            };
            assert!(rule(&wrong).is_none(), "{}", p.name);
        } else {
            assert_eq!(p.name, "merge_holds_own_centre");
        }
    }
}

#[test]
fn a_split_line_agrees_and_freecads_form_is_brought_to_decision_ones() {
    let (_, prepared, theirs) =
        both(&["split_level_line", "split_line_with_direction_constraints"]);
    for (p, fc) in prepared.iter().zip(&theirs) {
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert!(v.excused.is_empty(), "{v:?}");
        // 1.1.3 joins line pieces with a Coincident, which becomes main's end-to-end
        // Tangent (#se-a-split-line-s-two-pieces), and copies the horizontal (and the perpendicular
        // and parallel) to the second piece, which come off it (#se-split-direction-constraints).
        assert_eq!(
            v.modulo,
            [
                "se-split-direction-constraints",
                "se-a-split-line-s-two-pieces"
            ],
            "{}",
            p.name
        );
    }
}

#[test]
fn a_dropped_constraint_in_silicos_result_is_reported_with_the_freedom_it_frees() {
    let (cases, prepared, theirs) = both(&["split_level_line"]);
    // The level line (0,0)-(10,0) split at x 4: FreeCAD's pieces n0000003 and the new one,
    // joined by an end-to-end Tangent (3 equations), the horizontal on n0000003 (1), the
    // length a distance of the outer ends (1), and the start's lock (2): 8 coordinates less
    // 7, 1 freedom. Without the horizontal, Silico's has 2.
    let p = changed(&cases[0], &prepared[0], |s| {
        s.constraints.retain(|c| c.id != id("k0000004"));
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert_eq!(
        v.how,
        [
            "FreeCAD has Horizontal(n0000003) (from k0000004), Silico hasn't",
            "degrees of freedom 2 against FreeCAD's 1",
        ],
        "{v}"
    );
}

#[test]
fn a_point_silico_puts_elsewhere_is_reported_before_and_after_the_solve() {
    let (cases, prepared, theirs) = both(&["split_level_line"]);
    // The split point, w0000000, moved from x 4 to 4.5: it's free to slide along the line,
    // so the solve leaves it there, and FreeCAD's at 4.
    let p = changed(&cases[0], &prepared[0], |s| {
        let point = s
            .points
            .iter_mut()
            .find(|p| p.id == id("w0000000"))
            .unwrap();
        point.x = silico_core::document::Coordinate::new(4.5).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    let starts = |prefix: &str| v.how.iter().any(|h| h.starts_with(prefix));
    assert!(
        starts(
            "after the edit, before the solve, Silico's point w0000000 is at [4.5, 0.0], FreeCAD's n0000003's end at [4"
        ),
        "{v}"
    );
    assert!(
        starts(
            "after the edit, before the solve, Silico's point w0000000 is at [4.5, 0.0], FreeCAD's w0000001's start at [4"
        ),
        "{v}"
    );
    assert!(
        starts("point w0000000 at [4.5, 0.0], FreeCAD's at Some([4"),
        "{v}"
    );
}

#[test]
fn ends_freecad_joins_and_silico_keeps_apart_are_reported() {
    let (cases, prepared, theirs) = both(&["merge_touching_ends"]);
    agrees(&verdict(&prepared[0], theirs[0].as_ref()));
    // Silico's result replaced by the sketch unmerged: FreeCAD's coincidence joins n0000004's
    // end and n0000006's start, Silico's p0000002 and p0000003 (D2, #se-share-a-point); five points
    // (the loose one at (6, 5) the merge_apart case uses too) less the horizontal and the vertical
    // is 8 freedoms, and FreeCAD's coincidence takes 2 more.
    let original = cases[0].sketch().unwrap().clone();
    let p = changed(&cases[0], &prepared[0], |s| *s = original);
    let v = verdict(&p, theirs[0].as_ref());
    assert_eq!(
        v.how,
        [
            "FreeCAD joins n0000004's end, n0000006's start, which are Silico's points p0000002, p0000003 apart (docs/ports/sketch-edit.md#se-share-a-point)",
            "degrees of freedom 8 against FreeCAD's 6",
        ],
        "{v}"
    );
}

#[test]
fn a_piece_of_another_construction_is_reported() {
    let (cases, prepared, theirs) = both(&["trim_arc_between_cuts"]);
    agrees(&verdict(&prepared[0], theirs[0].as_ref()));
    // The arc a0000004 (0 to 270 degrees) trimmed between its cuts at 90 and 180: its
    // first piece made construction in Silico's result.
    let p = changed(&cases[0], &prepared[0], |s| {
        s.arcs
            .iter_mut()
            .find(|a| a.id == id("a0000004"))
            .unwrap()
            .construction = true;
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert_eq!(
        v.how,
        ["Silico's a0000004 is construction, FreeCAD's isn't"],
        "{v}"
    );
}

#[test]
fn only_a_split_construction_circles_pieces_are_excused_their_construction() {
    let (cases, prepared, theirs) = both(&[
        "split_construction_circle",
        "split_construction_line",
        "split_construction_arc",
        "split_construction_circle_beside_line",
        "split_circle_at_two_positions",
    ]);
    // 1.1.3's circle split drops construction from both arcs, where Silico's keep it
    // (#se-the-start-side-piece-keeps-the): excused, each piece by name, and compared modulo that
    // line, beside decision 3's joining of 1.1.3's two arcs (#se-splitting-a-circle).
    let excuse = |piece: &str| {
        format!(
            "Silico's {piece} is construction, FreeCAD's isn't: FreeCAD 1.1.3's split of a construction circle drops it, where Silico's pieces keep it (docs/ports/sketch-edit.md#se-the-start-side-piece-keeps-the)"
        )
    };
    for i in [0, 3] {
        let v = verdict(&prepared[i], theirs[i].as_ref());
        agrees(&v);
        assert_eq!(v.excused, [excuse("c0000002"), excuse("w0000002")], "{v:?}");
        assert_eq!(
            v.modulo,
            ["se-the-start-side-piece-keeps-the", "se-splitting-a-circle"],
            "{v:?}"
        );
    }
    // A line's and an arc's pieces keep it in 1.1.3 too: nothing to excuse.
    for i in [1, 2] {
        let v = verdict(&prepared[i], theirs[i].as_ref());
        agrees(&v);
        assert!(v.excused.is_empty(), "{v:?}");
        assert!(
            !v.modulo
                .iter()
                .any(|c| c == "se-the-start-side-piece-keeps-the"),
            "{v:?}"
        );
    }
    // Beside the circle, a normal line Silico's result made construction: not a piece of
    // the split, so reported, while the pieces stay excused.
    let p = changed(&cases[3], &prepared[3], |s| {
        s.lines
            .iter_mut()
            .find(|l| l.id == id("n0000005"))
            .unwrap()
            .construction = true;
    });
    let v = verdict(&p, theirs[3].as_ref());
    assert_eq!(
        v.how,
        ["Silico's n0000005 is construction, FreeCAD's isn't"],
        "{v}"
    );
    assert_eq!(v.excused, [excuse("c0000002"), excuse("w0000002")], "{v:?}");
    // FreeCAD's pieces of a construction line or arc made normal, as its circle's are:
    // reported, since only a circle's split drops it (#se-the-start-side-piece-keeps-the).
    for i in [1, 2] {
        let Some(Theirs::Edited(fc)) = &theirs[i] else {
            panic!("FreeCAD didn't split it: {:?}", theirs[i]);
        };
        let mut fc = fc.clone();
        for g in &mut fc.geometry {
            g.construction = false;
        }
        let v = verdict(&prepared[i], Some(&Theirs::Edited(fc)));
        assert_eq!(v.how.len(), 2, "{v}");
        assert!(
            v.how
                .iter()
                .all(|h| h.ends_with("is construction, FreeCAD's isn't")),
            "{v}"
        );
        assert!(v.excused.is_empty(), "{v:?}");
    }
    // The circle's pieces normal in Silico's result where FreeCAD's are construction: the
    // other way round from #se-the-start-side-piece-keeps-the, reported.
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("FreeCAD didn't split it: {:?}", theirs[0]);
    };
    let mut fc = fc.clone();
    for g in &mut fc.geometry {
        g.construction = true;
    }
    let p = changed(&cases[0], &prepared[0], |s| {
        for a in &mut s.arcs {
            a.construction = false;
        }
    });
    let v = verdict(&p, Some(&Theirs::Edited(fc)));
    assert!(v.excused.is_empty(), "{v:?}");
    assert!(
        !v.how.is_empty()
            && v.how
                .iter()
                .all(|h| h.ends_with("is not construction, FreeCAD's is")),
        "{v}"
    );
    // A normal circle's split, a piece made construction in Silico's result: the circle
    // wasn't construction, so nothing excuses it.
    let p = changed(&cases[4], &prepared[4], |s| {
        s.arcs[0].construction = true;
    });
    let v = verdict(&p, theirs[4].as_ref());
    assert!(v.excused.is_empty(), "{v:?}");
    assert_eq!(v.how.len(), 1, "{v}");
    assert!(
        v.how[0].ends_with("is construction, FreeCAD's isn't"),
        "{v}"
    );
    // A split arc's pieces made normal in Silico's result where FreeCAD's are construction:
    // the other way round, never excused.
    let p = changed(&cases[2], &prepared[2], |s| {
        for a in &mut s.arcs {
            a.construction = false;
        }
    });
    let v = verdict(&p, theirs[2].as_ref());
    assert_eq!(v.how.len(), 2, "{v}");
    assert!(
        v.how
            .iter()
            .all(|h| h.ends_with("is not construction, FreeCAD's is")),
        "{v}"
    );
    assert!(v.excused.is_empty(), "{v:?}");
}

#[test]
fn a_refusal_is_excused_only_where_the_note_gives_it() {
    let (_, prepared, theirs) = both(&[
        "split_line_at_freecads_position",
        "split_line_at_projection",
        "trim_arc_pick_outside_sweep",
    ]);
    // (2, 3.1) is |3.1 - 3| / √2 = 0.0707 mm off the line y = x + 1: Silico refuses it,
    // FreeCAD splits at the projection, and decision 4 (#se-decision-split-position) says so.
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    assert!(
        v.excused[0].starts_with("a split position 7.07106781")
            && v.excused[0]
                .contains("decision 4, docs/ports/sketch-edit.md#se-decision-split-position"),
        "{v:?}"
    );
    // The same refusal of a position on the line, (2.05, 3.05), far from its ends: nothing in
    // the note gives it, so it's a difference.
    let refused = Prepared {
        silico: SilicoSide::Refused("refused by hand".into()),
        ..prepared[1].clone()
    };
    let v = verdict(&refused, theirs[1].as_ref());
    assert!(v.excused.is_empty(), "{v:?}");
    assert_eq!(v.how.len(), 1, "{v}");
    assert!(
        v.how[0].starts_with(
            "Silico refused (its edit refused: refused by hand); FreeCAD made the edit (2 line,"
        ),
        "{v}"
    );
    // A pick at 315 degrees, outside the arc's 0 to 270: Silico places it at the nearer end
    // (#se-an-arc-s-pick-outside-its), and FreeCAD is given it there, so the results compare in
    // full.
    let v = verdict(&prepared[2], theirs[2].as_ref());
    agrees(&v);
    assert!(v.excused.is_empty(), "{v:?}");
    assert!(
        v.modulo.iter().any(|c| c == "se-an-arc-s-pick-outside-its"),
        "{v:?}"
    );
}

#[test]
fn a_cutters_end_freecad_joins_by_tolerance_is_compared_as_decision_five_has_it() {
    let (_, prepared, theirs) = both(&["trim_line_end_as_drawn", "trim_line_end_held"]);
    // Drawn only: FreeCAD's 5e-5 mm test joins the new end to the cutter's start, which
    // becomes a point on the cutter, as Silico's (#se-trim-s-the-cut-is-the).
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert_eq!(v.modulo, ["se-trim-s-the-cut-is-the"]);
    // Held by an on: FreeCAD's coincidence is Silico's shared point, as it is.
    let v = verdict(&prepared[1], theirs[1].as_ref());
    agrees(&v);
    assert!(v.modulo.is_empty(), "{v:?}");
}

#[test]
fn merges_freecads_coincident_command_would_refuse_agree_with_silicos_refusals() {
    let (_, prepared, theirs) = both(&[
        "merge_line_ends",
        "merge_with_constraint_between",
        "merge_touching_ends",
    ]);
    // A line's two ends (FreeCAD: a collapse, #se-a-coincidence-that-would-bring-two), and a
    // horizontal_points between the points (FreeCAD: a new redundancy, rolled back,
    // #se-any-result-whose-solve-is-worse): both refused on both sides.
    for (p, fc) in prepared.iter().zip(&theirs).take(2) {
        let v = verdict(p, fc.as_ref());
        assert!(v.refused && v.how.is_empty(), "{}: {v:?}", p.name);
    }
    // FreeCAD's merge refused where Silico's made it: a difference.
    let v = verdict(
        &prepared[2],
        Some(&Theirs::Failed("refused by hand".to_owned())),
    );
    assert_eq!(
        v.how,
        ["FreeCAD refused (its edit raised: refused by hand); Silico made the edit"],
        "{v}"
    );
}

/// The sketch of a document's one feature, written as `fields`.
fn sketch(fields: &str) -> Sketch {
    let text = format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"features\": [{{\"id\": \"s0000001\", \"type\": \"sketch\", \"v\": 1, \"name\": \"S\", \"plane\": \"xy\", {fields}}}]}}"
    );
    let checked = Checked::new(read(text.as_bytes()).unwrap()).unwrap();
    match &checked.document().features[0].operation {
        Operation::Sketch(s) => s.clone(),
        other => panic!("{other:?}"),
    }
}

/// Lines n0000001 (0,0)-(5,0), n0000002 (5,0)-(5,5), n0000003 (5,0)-(10,0), meeting at
/// p0000002, which a distance_x from the origin holds.
fn three_way() -> Sketch {
    sketch(
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 5, "y": 0, "construction": false}, {"id": "p0000003", "x": 5, "y": 5, "construction": false}, {"id": "p0000004", "x": 10, "y": 0, "construction": false}],
        "lines": [{"id": "n0000001", "from": "p0000001", "to": "p0000002", "construction": false}, {"id": "n0000002", "from": "p0000002", "to": "p0000003", "construction": false}, {"id": "n0000003", "from": "p0000002", "to": "p0000004", "construction": false}],
        "circles": [], "arcs": [],
        "constraints": [{"id": "k0000001", "type": "distance_x", "a": "origin", "b": "p0000002", "value": 5, "driving": true}]"#,
    )
}

fn planned(s: &Sketch, edit: Edit) -> Plan {
    let model = freecad_sketch(s, &Translation::new(s).unwrap()).unwrap();
    plan(s, &model, &edit)
}

#[test]
fn an_unjoins_shared_point_keeps_its_constraints_on_a_curve_that_keeps_it() {
    // FreeCAD's model has the lines as geometry 0, 1, 2; p0000002 is n0000001's end (0, 2),
    // n0000002's start (1, 1), and n0000003's start (2, 1), its distance_x on the first.
    // Unjoining n0000001 there, the distance_x sits on n0000002's start instead, as Silico's
    // stays with the point the others keep (#se-the-other-curves-keep-the-point); FreeCAD's vertex
    // Delete leaves an end's constraints on the curve it detaches
    // (#se-the-end-s-other-constraints-stay). The coincidences come first
    // (#se-the-result-depends-on-the-order).
    let Plan::Run { job, modulo } = planned(
        &three_way(),
        Edit::Unjoin {
            point: "p0000002".to_owned(),
            curve: "n0000001".to_owned(),
        },
    ) else {
        panic!("FreeCAD's plan refuses it");
    };
    assert_eq!(modulo, ["se-the-other-curves-keep-the-point"]);
    assert_eq!(
        job.edit,
        FreecadEdit::Unjoin {
            geometry: 0,
            position: 2
        }
    );
    let made: Vec<(&str, Vec<i32>, Option<&str>)> = job
        .constraints
        .iter()
        .map(|c| (c.kind, c.ints.clone(), c.name.as_deref()))
        .collect();
    assert_eq!(
        made,
        [
            ("Coincident", vec![0, 2, 1, 1], None),
            ("Coincident", vec![0, 2, 2, 1], None),
            ("DistanceX", vec![-1, 1, 1, 1], Some("s_k0000001")),
        ]
    );
}

#[test]
fn edits_freecad_has_no_counterpart_for_still_run_freecad() {
    let s = three_way();
    // Deleting a point curves end at: FreeCAD has no such edit (#se-freecad-has-no-delete-a-point),
    // so it's given its Delete on that vertex, the point's first place, n0000001's end
    // (#se-freecad-s-gui-delete-on-a to #se-on-any-curve-s-end-it).
    let Plan::Run { job, .. } = planned(
        &s,
        Edit::Remove {
            members: vec!["p0000002".to_owned()],
        },
    ) else {
        panic!("FreeCAD isn't run");
    };
    assert_eq!(
        job.edit,
        FreecadEdit::VertexDelete {
            geometry: 0,
            position: 2
        }
    );
    // A merge naming a point twice: FreeCAD is given the coincidence of n0000001's start with
    // itself, which its Coincident command refuses as already coincident
    // (#se-points-already-coincident-even-through-other).
    let Plan::Run { job, .. } = planned(
        &s,
        Edit::Merge {
            points: vec!["p0000001".to_owned(), "p0000001".to_owned()],
        },
    ) else {
        panic!("FreeCAD isn't run");
    };
    assert_eq!(
        job.edit,
        FreecadEdit::Merge {
            coincidences: vec![[0, 1, 0, 1]],
            placed: None,
            answer: None,
        }
    );
    // Deleting a curve at the joint: geometry 1, the coincidences first
    // (#se-the-result-depends-on-the-order); the distance_x sits on n0000001's end, which stays, so
    // nothing moves.
    let Plan::Run { job, modulo } = planned(
        &s,
        Edit::Remove {
            members: vec!["n0000002".to_owned()],
        },
    ) else {
        panic!("FreeCAD's plan refuses it");
    };
    assert_eq!(modulo, ["se-the-result-depends-on-the-order"]);
    assert_eq!(
        job.edit,
        FreecadEdit::Delete {
            geometries: vec![1],
            constraints: Vec::new(),
            rejoin: Vec::new()
        }
    );
}

#[test]
fn a_known_difference_that_no_longer_shows_is_a_problem() {
    let known = [sketch_edit::Known {
        case: "c",
        shows: sketch_edit::Shows::Difference("it differs"),
        why: "because",
    }];
    let agreeing = Verdict {
        case: "c".to_owned(),
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![agreeing], &known);
    assert!(differ.is_empty() && shown.is_empty());
    assert_eq!(stale.len(), 1);
    // Another difference in a known case shows, as itself.
    let other = Verdict {
        case: "c".to_owned(),
        how: vec!["it differs".to_owned(), "and more".to_owned()],
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![other], &known);
    assert_eq!(differ.len(), 1);
    assert!(shown.is_empty());
    assert_eq!(stale.len(), 1);
}

#[test]
fn a_case_freecad_answers_otherwise_run_to_run_is_known_only_by_its_rule_on_a_sound_case() {
    let known = [sketch_edit::Known {
        case: "c",
        shows: sketch_edit::Shows::Varies(Rule::MergeSolveUnbuildable),
        why: "FreeCAD varies",
    }];
    // Agreeing or differing, Silico's side the rule's, it's shown as known, never a
    // difference, and never stale.
    for how in [Vec::new(), vec!["it differs".to_owned()]] {
        let v = Verdict {
            case: "c".to_owned(),
            how: how.clone(),
            rule: Some(Rule::MergeSolveUnbuildable),
            ..Verdict::default()
        };
        let (differ, shown, stale) = without_known(vec![v], &known);
        assert!(differ.is_empty() && stale.is_empty(), "{how:?}");
        assert_eq!(shown.len(), 1, "{how:?}");
        assert!(shown[0].contains("varies run to run"), "{shown:?}");
    }
    // Silico's side otherwise (a regression: it made the merge, or refused it for another
    // rule): compared, and the known case a problem.
    for rule in [None, Some(Rule::MergeSolveConflicts)] {
        let v = Verdict {
            case: "c".to_owned(),
            how: vec!["it differs".to_owned()],
            rule: rule.clone(),
            ..Verdict::default()
        };
        let (differ, shown, stale) = without_known(vec![v], &known);
        assert_eq!(differ.len(), 1, "{rule:?}");
        assert!(shown.is_empty(), "{rule:?}");
        assert_eq!(stale.len(), 1, "{rule:?}");
    }
    // The rule's, but the case itself with a problem: compared, and a problem.
    let v = Verdict {
        case: "c".to_owned(),
        how: vec!["it differs".to_owned()],
        rule: Some(Rule::MergeSolveUnbuildable),
        problem: true,
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![v], &known);
    assert!(differ.len() == 1 && shown.is_empty() && stale.len() == 1);
    // Another case is compared as ever.
    let other = Verdict {
        case: "d".to_owned(),
        how: vec!["it differs".to_owned()],
        ..Verdict::default()
    };
    let (differ, _, _) = without_known(vec![other], &known);
    assert_eq!(differ.len(), 1);
}

#[test]
fn a_merge_silico_makes_where_freecads_varies_hides_only_freecads_rollback() {
    let known = [sketch_edit::Known {
        case: "c",
        shows: sketch_edit::Shows::VariesMade,
        why: "FreeCAD varies",
    }];
    let rolled = "FreeCAD refused (its solve failed); Silico made the edit".to_owned();
    // FreeCAD's merge failing and rolled back, Silico making it: shown as known, never a
    // difference, and never stale.
    let v = Verdict {
        case: "c".to_owned(),
        how: vec![rolled.clone()],
        made: true,
        rolled_back: true,
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![v], &known);
    assert!(
        differ.is_empty() && stale.is_empty(),
        "{differ:?} {stale:?}"
    );
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].contains("varies run to run"), "{shown:?}");
    // FreeCAD making the merge too: compared as any case. Agreeing, nothing shows; differing
    // (another degree of freedom, a constraint re-pointed), it's a difference, and the entry
    // isn't stale, as FreeCAD's answer still varies.
    let v = Verdict {
        case: "c".to_owned(),
        made: true,
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![v], &known);
    assert!(differ.is_empty() && shown.is_empty() && stale.is_empty());
    let v = Verdict {
        case: "c".to_owned(),
        how: vec!["degrees of freedom: Silico 7, FreeCAD 8".to_owned()],
        made: true,
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![v], &known);
    assert_eq!(differ.len(), 1, "{differ:?}");
    assert!(shown.is_empty() && stale.is_empty(), "{shown:?} {stale:?}");
    // Silico refusing it (by a rule or none), or the case with a problem of its own though
    // Silico made the edit, FreeCAD's merge rolled back or not: compared, and the known case
    // a problem.
    for rolled_back in [false, true] {
        for (rule, made, problem) in [
            (None, false, false),
            (Some(Rule::MergeSolveFails), false, false),
            (None, true, true),
        ] {
            let what = format!("{rule:?} made {made} problem {problem} rolled back {rolled_back}");
            let v = Verdict {
                case: "c".to_owned(),
                how: vec![rolled.clone()],
                rule: rule.clone(),
                made,
                problem,
                rolled_back,
                ..Verdict::default()
            };
            let (differ, shown, stale) = without_known(vec![v], &known);
            assert_eq!(differ.len(), 1, "{what}");
            assert!(shown.is_empty(), "{what}");
            assert_eq!(stale.len(), 1, "{what}");
            assert!(stale[0].contains("no longer makes the edit"), "{stale:?}");
        }
    }
    // A refusal agreeing with FreeCAD's, Silico not making the edit: still a problem.
    let v = Verdict {
        case: "c".to_owned(),
        refused: true,
        rolled_back: true,
        ..Verdict::default()
    };
    let (differ, shown, stale) = without_known(vec![v], &known);
    assert!(differ.is_empty() && shown.is_empty() && stale.len() == 1);
}

#[test]
fn the_known_merge_freecad_varies_on_is_the_one_its_entry_says_and_a_crash_there_is_compared() {
    // KNOWN's edit_78_52, as seed 78 makes it, on Silico's side alone: if the generator or the
    // merge changes, its entry is about another case and must be redone. The arc a0000016
    // (centre p0000014 at (31.807, -12.943), start p0000011 at (31.807, -16.418): radius
    // 3.475) has its end p0000015 merged onto the circle c0000026's centre p0000025, 31 mm
    // away; Silico places the end there, 27.75 mm from the arc's centre, and its solve from
    // there is clean, the arc's radius 22.05.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(78, 500).unwrap();
    let case = sweep.swap_remove(52);
    assert_eq!(case.name, "edit_78_52");
    assert_eq!(
        case.edit,
        Edit::Merge {
            points: vec!["p0000025".to_owned(), "p0000015".to_owned()],
        }
    );
    let mut worker = SketchWorker::start().unwrap();
    let p = prepare(&case, &mut worker).unwrap();
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    assert_eq!(rule(&p), None, "{:?}", p.silico);
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("Silico didn't make the merge: {:?}", p.silico);
    };
    assert!(
        s.ours.conflicting.is_empty()
            && s.ours.redundant.is_empty()
            && s.ours.partially_redundant.is_empty(),
        "{:?}",
        s.ours
    );
    let solved = s.ours.outcome.as_ref().unwrap();
    let at = |point: &str| solved.point(&id(point)).unwrap();
    let from = |a: [f64; 2], b: [f64; 2]| libm::hypot(b[0] - a[0], b[1] - a[1]);
    let (centre, start, end) = (at("p0000014"), at("p0000011"), at("p0000025"));
    assert!(
        (from(centre, start) - 22.05).abs() < 0.005,
        "{centre:?} {start:?}"
    );
    assert!(
        (from(centre, end) - from(centre, start)).abs() < 1e-6,
        "{centre:?} {start:?} {end:?}"
    );
    // A FreeCAD crash, hang, or raise there is no rollback: compared, a difference, never
    // shown as known, and the entry not stale, as Silico still makes the merge.
    for theirs in [
        Theirs::Lost("FreeCAD crashed".to_owned()),
        Theirs::Failed("RuntimeError: doctored".to_owned()),
    ] {
        let v = verdict(&p, Some(&theirs));
        assert!(v.made && !v.rolled_back, "{v:?}");
        let (differ, shown, stale) = without_known(vec![v], KNOWN);
        assert_eq!(differ.len(), 1, "{theirs:?}");
        assert!(shown.is_empty() && stale.is_empty(), "{shown:?} {stale:?}");
    }
    // Its merge's solve failing: Silico refuses it, so it made no edit, and the entry is stale.
    let mut failed = s.clone();
    failed.ours.outcome = Err(silico_core::Error::new(
        silico_core::ErrorCode::SolveFailed,
        "doctored",
    ));
    let failed = Prepared {
        silico: SilicoSide::Edited(failed),
        ..p.clone()
    };
    let v = verdict(&failed, Some(&Theirs::Lost("FreeCAD crashed".to_owned())));
    assert!(!v.made, "{v:?}");
    let (_, shown, stale) = without_known(vec![v], KNOWN);
    assert!(shown.is_empty(), "{shown:?}");
    assert!(
        stale.len() == 1 && stale[0].starts_with("edit_78_52: "),
        "{stale:?}"
    );
}

#[test]
fn the_sweeps_self_mirroring_merge_is_refused_as_holding_its_own_curve() {
    // The sweep's edit_58_356, as seed 58 makes it (KNOWN's until FreeCAD's merge made was
    // excused by its rule): the symmetric k0000019 would mirror an end of n0000005 about
    // n0000005 itself, which Silico refuses by MergeHoldsOwn.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(58, 500).unwrap();
    let case = sweep.swap_remove(356);
    assert_eq!(case.name, "edit_58_356");
    let mut worker = SketchWorker::start().unwrap();
    let p = prepare(&case, &mut worker).unwrap();
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    assert!(
        matches!(rule(&p), Some(Rule::MergeHoldsOwn(id)) if id == "k0000019"),
        "{:?}",
        p.silico
    );
}

#[test]
fn an_arc_extend_whose_solve_fails_is_no_edit_made() {
    // `sketch-extend-sweep --seed 43 --count 500`'s case 212, whose solve fails from the
    // written end (ExtendSolveFails, #se-an-arc-swept-a-whole-turn): Silico refuses it, so a
    // VariesMade entry for it is stale whatever FreeCAD answers.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(43, 500).unwrap();
    let case = sweep.swap_remove(212);
    assert_eq!(case.name, "extend_43_212");
    let mut worker = SketchWorker::start().unwrap();
    let p = prepare(&case, &mut worker).unwrap();
    assert_eq!(rule(&p), Some(Rule::ExtendSolveFails), "{:?}", p.silico);
    assert!(matches!(&p.silico, SilicoSide::Edited(s) if s.ours.outcome.is_err()));
    let known = [sketch_edit::Known {
        case: "extend_43_212",
        shows: sketch_edit::Shows::VariesMade,
        why: "doctored",
    }];
    for theirs in [None, Some(Theirs::Lost("FreeCAD crashed".to_owned()))] {
        let v = verdict(&p, theirs.as_ref());
        assert!(!v.made, "{v:?}");
        let (_, shown, stale) = without_known(vec![v], &known);
        assert!(shown.is_empty() && stale.len() == 1, "{shown:?} {stale:?}");
    }
}

#[test]
fn an_arc_extend_whose_solve_gives_a_result_the_file_cant_hold_is_the_solve_failing_rule() {
    // `sketch-extend-sweep --seed 158 --count 500`'s case 266: an arc's shared end, Silico's
    // solve from the written end collapsing the line n0000013 (invalid_result), where FreeCAD's
    // from its own start, setRange moving only the arc's end, solves (#328, investigated
    // 2026-11-16): the note's refusal (#se-an-arc-swept-a-whole-turn), agreeing.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(158, 500).unwrap();
    let case = sweep.swap_remove(266);
    assert_eq!(case.name, "extend_158_266");
    let mut worker = SketchWorker::start().unwrap();
    let p = prepare(&case, &mut worker).unwrap();
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let Err(e) = &s.ours.outcome else {
        panic!("solved: {:?}", s.ours);
    };
    assert_eq!(e.code(), silico_core::ErrorCode::InvalidResult, "{e}");
    assert!(format!("{e:?}").contains("n0000013"), "{e:?}");
    assert_eq!(rule(&p), Some(Rule::ExtendSolveFails));
    let theirs = freecad_outcomes(std::slice::from_ref(&p)).unwrap();
    let v = verdict(&p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.contains("#se-an-arc-swept-a-whole-turn")),
        "{v:?}"
    );
    // The same solve refused under another code (over-constrained): no rule, a difference.
    let mut other = p.clone();
    let SilicoSide::Edited(s) = &mut other.silico else {
        panic!("{:?}", other.silico);
    };
    s.ours.outcome = Err(silico_core::Error::new(
        silico_core::ErrorCode::OverConstrained,
        "by hand",
    ));
    assert_eq!(rule(&other), None);
    assert!(!verdict(&other, theirs[0].as_ref()).how.is_empty());
}

#[test]
fn an_extend_through_a_lines_flip_freecad_lands_either_side_of_compares_all_but_its_places() {
    // `sketch-extend-sweep --seed 146 --count 500`'s case 424 (FRAME_VARIES): FreeCAD's drag
    // lands on one of two frames by its process's state, and Silico's on the other, pinned whole:
    // each of the seven points its drag moved at both coordinates (p0000012 at x 35.873736898,
    // which puts a0000017's radius at 3.947421693), every other point where the case drew it.
    // Only the places the drag settles go uncompared; the rest is compared, so this run's
    // FreeCAD agrees whichever frame it lands on.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(146, 500).unwrap();
    let case = sweep.swap_remove(424);
    assert_eq!(case.name, "extend_146_424");
    let mut worker = SketchWorker::start().unwrap();
    let p = prepare(&case, &mut worker).unwrap();
    assert!(p.problems.is_empty(), "{:?}", p.problems);
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert!(s.ours.outcome.is_ok(), "{:?}", s.ours);
    let theirs = freecad_outcomes(std::slice::from_ref(&p)).unwrap();
    let v = verdict(&p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.contains("lands on one of two frames") && e.contains("7 points")),
        "{v:?}"
    );
    // FreeCAD's frame the other of the two, or anywhere: still only places.
    let elsewhere = doctored(&theirs[0], |fc| {
        for list in [&mut fc.edited, &mut fc.geometry] {
            for g in list.iter_mut() {
                for at in g.points.values_mut() {
                    at[0] += 0.386;
                }
            }
        }
    });
    agrees(&verdict(&p, Some(&elsewhere)));
    // Silico's degrees of freedom otherwise: a difference, the frame's places notwithstanding.
    let mut fewer = p.clone();
    let SilicoSide::Edited(s) = &mut fewer.silico else {
        panic!("{:?}", fewer.silico);
    };
    s.ours.dofs += 1;
    let v = verdict(&fewer, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h.contains("degrees of freedom")),
        "{v:?}"
    );
    // FreeCAD not making the edit, its solve failing (-1) or its extend raising: a difference.
    let failed = doctored(&theirs[0], |fc| fc.after.code = -1);
    assert!(!verdict(&p, Some(&failed)).how.is_empty());
    let raised = Theirs::Failed("Not able to extend geometry".to_owned());
    assert!(!verdict(&p, Some(&raised)).how.is_empty());
    // Silico's frame off the one pinned anywhere: its places compared, a difference. The
    // reviewer's p0000012 y by 1e-3 mm; each coordinate of each of the seven points the drag
    // moved (the extend's `modified`), alone, by 1e-5 mm, past the drag's band of 5e-7; and a
    // point it didn't move. (An arc's radius is its centre's distance to its start, both pinned
    // points; the sketch has no circle.)
    let off = |change: &dyn Fn(&mut Sketch)| {
        let off = changed(&case, &p, change);
        let v = verdict(&off, theirs[0].as_ref());
        assert!(
            !v.how.is_empty() && !v.excused.iter().any(|e| e.contains("two frames")),
            "{v:?}"
        );
    };
    let nudge = |id: ElementId, axis: usize, by: f64| {
        move |sketch: &mut Sketch| {
            let q = sketch.points.iter_mut().find(|q| q.id == id).unwrap();
            let c = if axis == 0 { &mut q.x } else { &mut q.y };
            *c = silico_core::document::Coordinate::new(c.mm() + by).unwrap();
        }
    };
    off(&nudge(id("p0000012"), 1, 1e-3));
    let moved = [
        "p0000001", "p0000002", "p0000003", "p0000012", "p0000015", "p0000016", "p0000030",
    ];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let modified: Vec<&str> = s.edited.modified.iter().map(ElementId::as_str).collect();
    assert_eq!(modified, moved);
    for point in moved {
        for axis in [0, 1] {
            off(&nudge(id(point), axis, 1e-5));
        }
    }
    let unmoved = p
        .sketch
        .points
        .iter()
        .map(|q| q.id.clone())
        .find(|q| !moved.contains(&q.as_str()))
        .unwrap();
    off(&nudge(unmoved, 0, 1e-5));
    // A report beyond places is no known case either: KNOWN holds no entry that hides it.
    let v = Verdict {
        case: "extend_146_424".into(),
        how: vec![
            "degrees of freedom: Silico 3, FreeCAD 2; constraint k0000020 missing in Silico's"
                .into(),
        ],
        made: true,
        ..Verdict::default()
    };
    let (differ, _, _) = without_known(vec![v], KNOWN);
    assert_eq!(differ.len(), 1);
}

#[test]
fn a_generated_sweep_is_the_same_for_a_seed_and_every_sketch_is_drawn_as_it_solves() {
    let first = silico_oracle::generate::sketch_edit_cases(7, 30).unwrap();
    let again = silico_oracle::generate::sketch_edit_cases(7, 30).unwrap();
    for (a, b) in first.iter().zip(&again) {
        assert_eq!(a.edit, b.edit);
        assert!(a.sketch().unwrap().canonically_eq(b.sketch().unwrap()));
    }
    let mut worker = SketchWorker::start().unwrap();
    for case in &first {
        let p = prepare(case, &mut worker).unwrap();
        assert!(p.problems.is_empty(), "{}: {:?}", case.name, p.problems);
    }
}

// ---- The port review's proofs (#251), each a way a difference was read as agreement ----

#[test]
fn a_result_the_gate_refuses_is_a_difference_whatever_freecad_does() {
    // Every edit's result has to pass the gate (#se-every-edit-s-result-has-to,
    // #se-split-refusals-as-data): a gated result is Silico's bug, even where FreeCAD refuses too
    // (it fails in OCCT, or throws).
    let (_, prepared, theirs) = both(&[
        "split_line_at_end",
        "split_level_line_within_1e-8_of_start",
        "split_line_beyond_end",
        "trim_at_centre",
    ]);
    for (p, fc) in prepared.iter().zip(&theirs) {
        let gated = Prepared {
            silico: SilicoSide::Gated(vec!["a line of length 0 (the gate)".to_owned()]),
            ..p.clone()
        };
        let v = verdict(&gated, fc.as_ref());
        assert!(
            v.how.iter().any(|h| h.contains("the gate refuses")),
            "{}: {v:?}",
            p.name
        );
        assert!(!v.refused, "{v:?}");
    }
}

#[test]
fn a_refusal_for_another_reason_than_the_notes_is_a_difference() {
    // The note excuses these refusals for a reason (decision 2's constraint, a split's or a
    // merge's own): a refusal for any other is a difference, however FreeCAD ends; and so is
    // one of an edit Silico makes (the merge that makes an edge tangent a tangent_at).
    // Every excusal path, and every refusal both sides make.
    let (_, prepared, theirs) = both(&[
        "trim_symmetric_about_line_into_two",
        "trim_arc_tangent_no_piece_touches",
        "merge_leaves_edge_tangent",
        "split_line_at_end",
        "split_line_at_freecads_position",
        "split_circle_at_one_position",
        "split_level_line_within_1e-8_of_start",
        "split_line_beyond_end",
        "split_point",
        "trim_point",
        "trim_at_centre",
        "unjoin_unshared_point",
        "remove_point_curves_use",
        "merge_line_ends",
        "merge_named_twice",
        "merge_collapses_through_chain",
        "merge_with_constraint_between",
    ]);
    for (p, fc) in prepared.iter().zip(&theirs) {
        let wrong = Prepared {
            silico: SilicoSide::Refused("internal: an unrelated bug's refusal".into()),
            ..p.clone()
        };
        let v = verdict(&wrong, fc.as_ref());
        assert!(!v.how.is_empty(), "{}: {v:?}", p.name);
        assert!(v.excused.is_empty(), "{}: {v:?}", p.name);
    }
}

/// FreeCAD's result of `theirs` with `change` made to it.
fn doctored(theirs: &Option<Theirs>, change: impl FnOnce(&mut FreecadEdited)) -> Theirs {
    let Some(Theirs::Edited(fc)) = theirs else {
        panic!("FreeCAD didn't make the edit: {theirs:?}");
    };
    let mut fc = fc.clone();
    change(&mut fc);
    Theirs::Edited(fc)
}

#[test]
fn a_merge_the_gate_refuses_is_the_notes_where_its_placement_collapses_a_line() {
    // merge_apart_onto_a_lines_other_end: p0000004, at the line's start, named first, so the
    // line's end goes there and the line is 0 mm long: the gate refuses the merge
    // (#se-the-merged-sketch-is-gated). FreeCAD's Coincident command rolls back its solve, so both
    // refuse.
    let (_, prepared, theirs) = both(&["merge_apart_onto_a_lines_other_end", "merge_line_ends"]);
    // A merge of a line's own ends is the collapse rule's (#se-a-merge-after-which-a-curve), not
    // this one's, though it names the line last too.
    assert_eq!(
        rule(&prepared[1]),
        Some(Rule::MergeCollapses),
        "{:?}",
        prepared[1].silico
    );
    let p = &prepared[0];
    assert!(
        matches!(rule(p), Some(Rule::MergeGated(c)) if c == "n0000003"),
        "{:?}",
        p.silico
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.refused && v.modulo == ["se-the-merged-sketch-is-gated"],
        "{v:?}"
    );
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("Silico made the merge: {:?}", p.silico);
    };
    // Named in another order, or naming a curve the placement doesn't collapse: not the rule.
    for change in [
        |r: &mut Refusal| r.elements.swap(0, 1),
        |r: &mut Refusal| *r.elements.last_mut().unwrap() = "p0000001".to_owned(),
    ] {
        let mut r = r.clone();
        change(&mut r);
        let wrong = Prepared {
            silico: SilicoSide::Refused(r),
            ..p.clone()
        };
        assert!(rule(&wrong).is_none(), "{:?}", wrong.silico);
    }
    // The line's end named first, so the merged point stays at (10, 0) and the line keeps its
    // length: the same refusal isn't the note's.
    let mut r = r.clone();
    r.elements.swap(0, 1);
    let kept = Prepared {
        edit: Edit::Merge {
            points: vec!["p0000002".to_owned(), "p0000004".to_owned()],
        },
        silico: SilicoSide::Refused(r),
        ..p.clone()
    };
    assert!(rule(&kept).is_none(), "{:?}", kept.silico);
    // FreeCAD's coincidences solving, its line kept 5 mm long: Silico's refusal excused. Its
    // line 1e-15 mm long, its merge made and its solve clean: excused too, FreeCAD making
    // the line no profile can use (#se-a-merge-freecad-makes-by-collapsing; Fable, 2026-12-17);
    // but not with its last constraint, the merge's coincidence, gone: a difference.
    for (end, dropped, excuse) in [
        ([5.0, 0.0], false, Some("solve to a curve with length")),
        (
            [1e-15, 0.0],
            false,
            Some("only by taking n0000003 to 1e-15 mm"),
        ),
        ([1e-15, 0.0], true, None),
    ] {
        let excused = excuse.is_some();
        let made = doctored(&theirs[0], |fc| {
            fc.after.code = 0;
            fc.after.redundant.clear();
            if dropped {
                fc.constraints.pop();
            }
            let i = p
                .model
                .elements
                .iter()
                .position(|e| e == "n0000003")
                .unwrap();
            let id = fc.ids_before[i];
            let line = fc.geometry.iter_mut().find(|g| g.id == id).unwrap();
            *line.points.get_mut("1").unwrap() = [0.0, 0.0];
            *line.points.get_mut("2").unwrap() = end;
        });
        let v = verdict(p, Some(&made));
        assert_eq!(!v.excused.is_empty(), excused, "{end:?}: {v:?}");
        assert_eq!(v.how.is_empty(), excused, "{end:?}: {v:?}");
        if let Some(words) = excuse {
            assert!(
                v.excused.iter().any(|e| e.contains(words)),
                "{end:?}: {v:?}"
            );
        }
    }
}

#[test]
fn a_merge_from_apart_still_compares_the_points_it_doesnt_merge() {
    // merge_apart, Silico's result with p0000001 (the first line's start, which the merge
    // doesn't touch) moved 1 mm: reported.
    let (cases, prepared, theirs) = both(&["merge_apart"]);
    let p = changed(&cases[0], &prepared[0], |s| {
        let pt = s
            .points
            .iter_mut()
            .find(|p| p.id == id("p0000001"))
            .unwrap();
        pt.x = silico_core::document::Coordinate::new(-1.0).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(v.how.iter().any(|h| h.contains("p0000001")), "{v:?}");
}

#[test]
fn a_pick_outside_the_sweep_compares_the_result() {
    // trim_arc_pick_outside_sweep, Silico's result with its arcs made construction: FreeCAD
    // is given the pick where Silico places it (#se-an-arc-s-pick-outside-its), so the results
    // compare, and this shows.
    let (cases, prepared, theirs) = both(&["trim_arc_pick_outside_sweep"]);
    let p = changed(&cases[0], &prepared[0], |s| {
        for a in &mut s.arcs {
            a.construction = true;
        }
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(v.how.iter().any(|h| h.contains("construction")), "{v:?}");
}

#[test]
fn a_refusal_naming_another_constraint_than_the_one_no_piece_takes_is_a_difference() {
    // trim_symmetric_about_line_into_two: Silico's refusal as the rule's in all but the
    // constraint it names (k0000012 is the symmetric; k0000099 is none of the sketch's).
    let (_, prepared, theirs) = both(&["trim_symmetric_about_line_into_two"]);
    let SilicoSide::Refused(right) = &prepared[0].silico else {
        panic!("{:?}", prepared[0].silico);
    };
    assert_eq!(right.elements[0], "k0000012");
    agrees(&verdict(&prepared[0], theirs[0].as_ref()));
    let mut wrong = right.clone();
    wrong.elements[0] = "k0000099".to_owned();
    let v = verdict(
        &Prepared {
            silico: SilicoSide::Refused(wrong),
            ..prepared[0].clone()
        },
        theirs[0].as_ref(),
    );
    assert!(v.excused.is_empty() && v.how.len() == 1, "{v:?}");
}

#[test]
fn an_arcs_shared_end_freecads_solve_takes_back_to_where_it_was_drawn_is_one_it_moved() {
    // extend_arc_order_probe: the arc's end, p0000003, drawn at (0, 10), turned 30 degrees on,
    // to (-5, 8.660254). FreeCAD's setRange moves the arc's end alone, and its solve may take it
    // all the way back to the neighbour's (the sweep's extend_23_464, its arc's start turned to
    // x 20.670433 and back at 20.671): its result as drawn, which its solve moved the end to.
    let (_, prepared, theirs) = both(&["extend_arc_order_probe"]);
    let p = &prepared[0];
    let (arc, line) = (
        fc_id(p, &theirs[0], "a0000004"),
        fc_id(p, &theirs[0], "n0000006"),
    );
    let as_drawn = |fc: &mut FreecadEdited| {
        for g in &mut fc.geometry {
            if g.id == arc {
                g.points.insert("1".to_owned(), [10.0, 0.0]);
                g.points.insert("2".to_owned(), [0.0, 10.0]);
                g.points.insert("3".to_owned(), [0.0, 0.0]);
            } else if g.id == line {
                g.points.insert("1".to_owned(), [0.0, 10.0]);
                g.points.insert("2".to_owned(), [-10.0, 10.0]);
            }
        }
    };
    let taken_back = doctored(&theirs[0], as_drawn);
    let Theirs::Edited(fc) = &taken_back else {
        panic!("{taken_back:?}");
    };
    let turned = fc.edited.iter().find(|g| g.id == arc).unwrap().points["2"];
    assert!(
        (turned[0] + 5.0).abs() < 1e-8 && (turned[1] - 75.0_f64.sqrt()).abs() < 1e-8,
        "{turned:?}"
    );
    agrees(&verdict(p, Some(&taken_back)));
    // The end where FreeCAD's edit never turned it: neither its edit nor its solve moved it, so
    // Silico's, at (-5, 8.660254) after its solve, is a difference.
    let never_turned = doctored(&theirs[0], |fc| {
        as_drawn(fc);
        let edited = fc.edited.iter_mut().find(|g| g.id == arc).unwrap();
        edited.points.insert("2".to_owned(), [0.0, 10.0]);
    });
    let v = verdict(p, Some(&never_turned));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("after the solve, Silico's point p0000003, which neither solve")),
        "{v:?}"
    );
}

#[test]
fn a_merge_not_from_apart_reports_a_point_it_doesnt_merge_moved() {
    // merge_touching_ends, Silico's result with p0000001 (the first line's start) moved:
    // the points merged are at one place, so every point is compared.
    let (cases, prepared, theirs) = both(&["merge_touching_ends"]);
    let p = changed(&cases[0], &prepared[0], |s| {
        let pt = s
            .points
            .iter_mut()
            .find(|p| p.id == id("p0000001"))
            .unwrap();
        pt.x = silico_core::document::Coordinate::new(-1.0).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(v.excused.is_empty(), "{v:?}");
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the edit, before the solve, Silico's point p0000001 is at [-1.0, 0.0]"
        )),
        "{v:?}"
    );
}

#[test]
fn the_harnesss_own_failure_is_never_freecads_refusal() {
    let (_, prepared, _) = both(&["split_line_at_end"]);
    let v = verdict(
        &prepared[0],
        Some(&Theirs::Harness("KeyError: 'geometry'".to_owned())),
    );
    assert!(!v.refused, "{v:?}");
    assert_eq!(
        v.how,
        ["the harness's FreeCAD side failed, not FreeCAD's edit: KeyError: 'geometry'"]
    );
}

// ---- Every case pins FreeCAD's outcome (#251's condition b) ----

/// A change made to FreeCAD's result of a case, given the case.
type CaseDoctor = fn(&Prepared, &mut FreecadEdited);
/// A change to FreeCAD's result.
type Doctor = fn(&mut FreecadEdited);
/// A change made to FreeCAD's result that captures what it sets.
type Doctoring = Box<dyn Fn(&mut FreecadEdited)>;

/// `v` reports Silico's refusal against FreeCAD's edit (`what` made of it), and excuses
/// nothing.
fn refused_against_freecads_edit(v: &Verdict, what: &str) {
    assert!(v.excused.is_empty(), "{what}: {v:?}");
    assert_eq!(v.how.len(), 1, "{what}: {v}");
    assert!(
        v.how[0].starts_with("Silico refused (") && v.how[0].contains("; FreeCAD made the edit ("),
        "{what}: {v}"
    );
}

/// The FreeCAD geometry of `p`'s element `element`, after the edit (before the last solve).
fn edited_geometry<'a>(
    p: &Prepared,
    fc: &'a mut FreecadEdited,
    element: &str,
) -> &'a mut FcGeometry {
    let i = p.model.elements.iter().position(|e| e == element).unwrap();
    let id = fc.ids_before[i];
    fc.edited.iter_mut().find(|g| g.id == id).unwrap()
}

#[test]
fn a_circle_split_at_one_position_is_excused_only_where_freecad_opens_it_into_one_arc() {
    // split_circle_at_one_position: the circle about (1, 2), radius 3, split at (2, 3.1).
    // 1.1.3 makes one arc in its place, its ends at one place, not joined
    // (#se-a-circle-gives-one-arc-from): excused.
    let (_, prepared, theirs) = both(&["split_circle_at_one_position"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::SplitCircleAtOne));
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    // FreeCAD's arc otherwise than the note says: each a difference.
    let changes: [(&str, CaseDoctor); 7] = [
        ("opened 10 degrees on", |p, fc| {
            let arc = edited_geometry(p, fc, "c0000002");
            let c = arc.points["3"];
            let (sin, cos) = (libm::sin(10f64.to_radians()), libm::cos(10f64.to_radians()));
            for k in ["1", "2"] {
                let e = arc.points.get_mut(k).unwrap();
                let (dx, dy) = (e[0] - c[0], e[1] - c[1]);
                *e = [c[0] + dx * cos - dy * sin, c[1] + dx * sin + dy * cos];
            }
        }),
        ("its ends joined", |_, fc| {
            fc.constraints.push(FcConstraint {
                kind: "Coincident".to_owned(),
                refs: vec![[0, 1], [0, 2]],
                value: 0.0,
                driving: true,
                name: String::new(),
            });
        }),
        ("its end 1 mm on", |p, fc| {
            let arc = edited_geometry(p, fc, "c0000002");
            arc.points.get_mut("2").unwrap()[0] += 1.0;
        }),
        ("its centre moved", |p, fc| {
            let arc = edited_geometry(p, fc, "c0000002");
            arc.points.get_mut("3").unwrap()[1] += 1.0;
        }),
        ("its radius 4", |p, fc| {
            edited_geometry(p, fc, "c0000002").radius = Some(4.0);
        }),
        ("still a circle", |p, fc| {
            edited_geometry(p, fc, "c0000002").kind = "circle".to_owned();
        }),
        ("a second arc made", |p, fc| {
            let mut arc = edited_geometry(p, fc, "c0000002").clone();
            arc.id = 99;
            fc.edited.push(arc.clone());
            fc.geometry.push(arc);
        }),
    ];
    for (what, change) in changes {
        let made = doctored(&theirs[0], |fc| change(p, fc));
        refused_against_freecads_edit(&verdict(p, Some(&made)), what);
    }
}

#[test]
fn a_split_off_the_curve_is_excused_only_where_freecads_pieces_meet_at_its_projection() {
    // (2, 3.1) is off the line y = x + 1, from (1, 2) to (3, 4): its projection is
    // (2.05, 3.05). (-2, 3.1) is off the arc about (1, 2), radius 3: its projection is
    // (1, 2) + 3 (-3, 1.1) / |(-3, 1.1)| = (-1.81663, 3.03276).
    let (_, prepared, theirs) = both(&[
        "split_line_at_freecads_position",
        "split_arc_at_freecads_position",
    ]);
    let given = [[2.0, 3.1], [-2.0, 3.1]];
    let projected = [
        [2.05, 3.05],
        [1.0 - 9.0 / 10.21_f64.sqrt(), 2.0 + 3.3 / 10.21_f64.sqrt()],
    ];
    for (((p, fc), at), projected) in prepared.iter().zip(&theirs).zip(given).zip(projected) {
        assert!(
            matches!(rule(p), Some(Rule::SplitOffCurve(_))),
            "{}",
            p.name
        );
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert_eq!(v.excused.len(), 1, "{v:?}");
        // The joint where each piece meets the other: at the projection, by hand.
        let Some(Theirs::Edited(edited)) = fc else {
            panic!("FreeCAD didn't split {}", p.name);
        };
        let kept = edited.edited[0].points["2"];
        assert!(
            (kept[0] - projected[0]).abs() < 1e-12 && (kept[1] - projected[1]).abs() < 1e-12,
            "{}: {kept:?}",
            p.name
        );
        // FreeCAD's pieces meeting at the position as given, not its projection; meeting
        // nowhere; one piece only; or pieces of another kind: each a difference.
        let changes: [(&str, Doctoring); 8] = [
            (
                "the kept piece's start moved",
                Box::new(|fc| {
                    fc.edited[0].points.get_mut("1").unwrap()[1] += 1e-6;
                }),
            ),
            (
                "the new piece's end moved",
                Box::new(|fc| {
                    fc.edited[1].points.get_mut("2").unwrap()[0] -= 1e-6;
                }),
            ),
            (
                "a piece about another centre",
                Box::new(|fc| {
                    if let Some(c) = fc.edited[1].points.get_mut("3") {
                        c[0] += 1e-6;
                    } else {
                        // A line has none: move its start off the joint instead.
                        fc.edited[1].points.get_mut("1").unwrap()[1] += 1e-6;
                    }
                }),
            ),
            (
                "a piece of another radius",
                Box::new(|fc| {
                    if let Some(r) = &mut fc.edited[1].radius {
                        *r += 1e-6;
                    } else {
                        // A line has none: move its start off the joint instead.
                        fc.edited[1].points.get_mut("1").unwrap()[1] += 1e-6;
                    }
                }),
            ),
            (
                "split at the position given",
                Box::new(move |fc| {
                    *fc.edited[0].points.get_mut("2").unwrap() = at;
                    *fc.edited[1].points.get_mut("1").unwrap() = at;
                }),
            ),
            (
                "the new piece's start moved",
                Box::new(|fc| {
                    fc.edited[1].points.get_mut("1").unwrap()[0] += 1e-6;
                }),
            ),
            (
                "no new piece",
                Box::new(|fc| {
                    fc.edited.truncate(1);
                    fc.geometry.truncate(1);
                }),
            ),
            (
                "pieces of another kind",
                Box::new(|fc| {
                    for g in &mut fc.edited {
                        g.kind = "bspline".to_owned();
                    }
                }),
            ),
        ];
        for (what, change) in changes {
            let made = doctored(fc, |fc| change(fc));
            refused_against_freecads_edit(&verdict(p, Some(&made)), what);
        }
    }
}

#[test]
fn a_trim_of_a_point_is_excused_only_where_freecad_deletes_it_and_nothing_else() {
    // point_alone: the point p0000001 and the line n0000004; FreeCAD 1.1.3 deletes the point
    // (#se-what-may-be-trimmed).
    let (_, prepared, theirs) = both(&["trim_point"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::TrimPoint));
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    let point_id = fc_id(p, &theirs[0], "p0000001");
    let changes: [(&str, Doctoring); 4] = [
        (
            "the line moved",
            Box::new(|fc| {
                fc.edited[0].points.get_mut("2").unwrap()[0] += 1e-6;
            }),
        ),
        (
            "the point kept",
            Box::new(move |fc| {
                let mut point = fc.edited[0].clone();
                point.id = point_id;
                point.kind = "point".to_owned();
                point.points = [("1".to_owned(), [2.0, 2.0])].into();
                fc.edited.push(point.clone());
                fc.geometry.push(point);
            }),
        ),
        (
            "the line deleted too",
            Box::new(|fc| {
                fc.edited.clear();
                fc.geometry.clear();
            }),
        ),
        (
            "something made",
            Box::new(|fc| {
                let mut line = fc.edited[0].clone();
                line.id = 99;
                fc.edited.push(line.clone());
                fc.geometry.push(line);
            }),
        ),
    ];
    for (what, change) in changes {
        let made = doctored(&theirs[0], |fc| change(fc));
        refused_against_freecads_edit(&verdict(p, Some(&made)), what);
    }
}

/// FreeCAD's geometry ID, before the edit, of `member` of `p`'s sketch.
fn fc_id(p: &Prepared, theirs: &Option<Theirs>, member: &str) -> i64 {
    let Some(Theirs::Edited(fc)) = theirs else {
        panic!("FreeCAD didn't make the edit: {theirs:?}");
    };
    fc.ids_before[p.model.elements.iter().position(|e| e == member).unwrap()]
}

#[test]
fn a_merge_whose_solve_silico_cant_take_agrees_where_freecads_solves_or_rolls_back() {
    // `sketch-edit-sweep --seed 32 --count 500`'s case 184: the top-left corner merged onto
    // the bottom line's far end, so the vertical n0000008 is left with no length
    // (#se-a-line-the-solve-shortens-to), and Silico refuses it. FreeCAD 1.1.3's solve fails (-1),
    // which its Coincident command rolls back (10 of 10 runs, when this test was written): both
    // refuse, as the note has it (#se-so-does-any-refusal-of-the).
    let mut cases = silico_oracle::generate::sketch_edit_cases(32, 500).unwrap();
    let case = cases.swap_remove(184);
    assert_eq!(case.name, "edit_32_184");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::MergeSolveUnbuildable), "{:?}", p.silico);
    assert!(
        sketch_edit::rolled_back(p, theirs[0].as_ref()),
        "{:?}",
        theirs[0]
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.refused && v.excused.is_empty(), "{v:?}");
    // The verdict records the rollback, as a VariesMade case reads it.
    assert!(v.rolled_back, "{v:?}");
    assert_eq!(
        v.modulo,
        [
            "se-so-does-any-refusal-of-the",
            "se-a-tangent-at-or-tangent-on",
            "se-a-line-the-solve-shortens-to"
        ],
        "{v:?}"
    );
    // Its solve succeeding instead, the note's other outcome, the merged places (the job's
    // coincidence of geometry 4's end and geometry 2's end) at one place: Silico's refusal
    // excused.
    let Plan::Run { job, .. } = &p.plan else {
        panic!("FreeCAD isn't run");
    };
    // FreeCAD's geometry placed as Silico places the merge, by hand: p0000004, the end of
    // n0000007 and the start of n0000008, at the kept p0000013's place, (19.483, -17.098);
    // the rest as drawn.
    let line = |start: [f64; 2], end: [f64; 2]| FreecadGeometry::Line { start, end };
    let kept = [19.482999999999997, -17.098];
    assert_eq!(
        job.edit,
        FreecadEdit::Merge {
            coincidences: vec![[4, 2, 2, 2]],
            placed: Some(vec![
                line([-10.829, -17.098], [15.479, -17.098]),
                line([15.479, -17.098], [15.479, 11.804000000000002]),
                line([15.479, 11.804000000000002], kept),
                line(kept, [-10.829, -17.098]),
                line([15.479, -17.098], kept),
                line([7.245, -20.288], [7.245, 13.893000000000002]),
                line([-4.831, -21.785], [22.217, 5.262999999999998]),
                FreecadGeometry::Circle {
                    center: [-0.99, -17.711],
                    radius: 6.522
                },
                FreecadGeometry::Circle {
                    center: [15.479, -3.109],
                    radius: 6.522
                },
                FreecadGeometry::Point {
                    at: [-1.279, -17.098]
                },
            ]),
            answer: None,
        }
    );
    let solved = |fc: &mut FreecadEdited| {
        fc.after.code = 0;
        let to = fc.geometry[4].points["2"];
        *fc.geometry[2].points.get_mut("2").unwrap() = to;
    };
    let v = verdict(p, Some(&doctored(&theirs[0], solved)));
    agrees(&v);
    assert!(!v.refused, "{v:?}");
    assert_eq!(v.excused.len(), 1, "{v:?}");
    // Its solve succeeding with the places apart, or without the coincidence: not merged, a
    // difference.
    let unmerged: [(&str, Doctor); 2] = [
        ("code 0, the places apart", |fc| fc.after.code = 0),
        ("code 0, no coincidence", |fc| {
            let to = fc.geometry[4].points["2"];
            *fc.geometry[2].points.get_mut("2").unwrap() = to;
            fc.after.code = 0;
            fc.constraints.pop();
        }),
    ];
    for (what, change) in unmerged {
        refused_against_freecads_edit(&verdict(p, Some(&doctored(&theirs[0], change))), what);
    }
    // Anything else FreeCAD does is a difference: a failure that moved a point, a partial
    // merge (its coincidence missing), a constraint of the case's gone or one more, a
    // geometry made or gone, a failure where the sketch failed before the merge too (nothing
    // to roll back), its edit raising, a crash, or a hang.
    let failed: Vec<(&str, Doctoring)> = vec![
        (
            "a dimension's value another",
            Box::new(|fc| {
                let length = fc
                    .constraints
                    .iter_mut()
                    .find(|c| c.kind == "Distance")
                    .unwrap();
                length.value += 1e-6;
            }),
        ),
        (
            "a point moved",
            Box::new(|fc| {
                fc.geometry[0].points.get_mut("1").unwrap()[0] += 1e-6;
            }),
        ),
        (
            "the merge's coincidence missing",
            Box::new(|fc| {
                fc.constraints.pop();
            }),
        ),
        (
            "a named constraint gone",
            Box::new(|fc| {
                let named = fc
                    .constraints
                    .iter()
                    .position(|c| !c.name.is_empty())
                    .unwrap();
                fc.constraints.remove(named);
            }),
        ),
        (
            "a constraint more",
            Box::new(|fc| {
                let mut extra = fc.constraints[0].clone();
                extra.name = "s_k9999999".to_owned();
                fc.constraints.push(extra);
            }),
        ),
        (
            "a geometry made",
            Box::new(|fc| {
                let mut made = fc.geometry[0].clone();
                made.id = 999;
                fc.geometry.push(made.clone());
                fc.edited.push(made);
            }),
        ),
        (
            "a geometry gone",
            Box::new(|fc| {
                fc.geometry.pop();
                fc.edited.pop();
            }),
        ),
        (
            "failing before the merge too",
            Box::new(|fc| {
                fc.before.code = -1;
            }),
        ),
    ];
    // Its solve finding a constraint redundant (-2) instead, which the command rolls back
    // too (#se-so-does-any-refusal-of-the, `edit_44_310`): agreeing, its geometry not checked.
    let redundant = doctored(&theirs[0], |fc| {
        fc.after.code = -2;
        fc.after.redundant = vec![1];
    });
    let v = verdict(p, Some(&redundant));
    assert!(v.refused && v.how.is_empty(), "{v:?}");
    for (what, change) in failed {
        let made = doctored(&theirs[0], |fc| change(fc));
        assert!(!sketch_edit::rolled_back(p, Some(&made)), "{what}");
        let v = verdict(p, Some(&made));
        assert!(!v.refused && v.excused.is_empty(), "{what}: {v:?}");
        assert_eq!(v.how.len(), 1, "{what}: {v}");
    }
    for other in [
        Theirs::Failed("refused by hand".to_owned()),
        Theirs::Lost(
            "FreeCAD crashed building it by a segmentation fault (signal: 11 (SIGSEGV))".to_owned(),
        ),
        Theirs::Lost("FreeCAD took longer than 60 s building it".to_owned()),
    ] {
        let v = verdict(p, Some(&other));
        assert!(
            !v.refused && !v.crashed && v.excused.is_empty(),
            "{other:?}: {v:?}"
        );
        assert_eq!(v.how.len(), 1, "{other:?}: {v}");
    }
}

#[test]
fn freecad_refusing_an_edit_the_note_has_it_make_is_a_difference() {
    // The rules whose edit the note has FreeCAD make: its refusal of one isn't the note's.
    let (_, prepared, _) = both(&[
        "split_circle_at_one_position",
        "split_line_at_freecads_position",
        "trim_point",
        "trim_symmetric_about_line_into_two",
        "trim_arc_tangent_no_piece_touches",
    ]);
    for p in &prepared {
        assert_eq!(
            rule(p).and_then(|r| r.pinned()),
            Some(sketch_edit::Pinned::Edits),
            "{}",
            p.name
        );
        let v = verdict(p, Some(&Theirs::Failed("refused by hand".to_owned())));
        assert!(!v.refused && v.excused.is_empty(), "{}: {v:?}", p.name);
        assert_eq!(v.how.len(), 1, "{}: {v}", p.name);
        assert!(
            v.how[0].starts_with("both refused, but the note has FreeCAD make the edit"),
            "{}: {v}",
            p.name
        );
    }
}

#[test]
fn a_freecad_crash_is_its_own_outcome_agreeing_only_where_the_note_has_it_crash() {
    let (_, prepared, theirs) = both(&[
        "split_point",
        "merge_line_ends",
        "split_line_beyond_end",
        "trim_point",
        "split_level_line",
    ]);
    // Splitting a point: 1.1.3 segfaults (#se-split-index-refusals), and Silico refuses it
    // (#se-split-refusals-as-data).
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::SplitNotCurve));
    let Some(Theirs::Lost(why)) = &theirs[0] else {
        panic!("FreeCAD didn't crash: {:?}", theirs[0]);
    };
    assert!(why.starts_with("FreeCAD crashed"), "{why}");
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.crashed && !v.refused, "{v:?}");
    assert_eq!(
        v.modulo,
        ["se-split-index-refusals", "se-split-refusals-as-data"],
        "{v:?}"
    );
    // On Linux, FreeCAD 1.1.3's SIGSEGV handler prints its line and exits with status 1
    // (src/App/Application.cpp:1815-1825), which the harness tells as a segmentation fault
    // too: the crash the note has.
    let linux = Theirs::Lost(
        "FreeCAD crashed building it by a segmentation fault (exit status: 1, after its SIGSEGV handler's \"Program received signal SIGSEGV, Segmentation fault.\"); its last output:\n#20  0x0 in main".to_owned(),
    );
    let v = verdict(p, Some(&linux));
    agrees(&v);
    assert!(v.crashed && !v.refused, "{v:?}");
    assert_eq!(
        v.modulo,
        ["se-split-index-refusals", "se-split-refusals-as-data"],
        "{v:?}"
    );
    // FreeCAD hanging on it, raising, or making it: not the crash the note has; nor exiting
    // with status 1 without the handler's line, even with the line in its output, which the
    // harness doesn't read (it tells how FreeCAD ended); nor an abort or another status.
    for other in [
        Theirs::Lost("FreeCAD took longer than 60 s building it".to_owned()),
        Theirs::Lost("FreeCAD crashed building it (exit status: 1)".to_owned()),
        Theirs::Lost(
            "FreeCAD crashed building it (exit status: 1); its last output:\nProgram received signal SIGSEGV, Segmentation fault.\nFreeCAD crashed building it by a segmentation fault".to_owned(),
        ),
        Theirs::Lost("FreeCAD crashed building it (exit status: 3)".to_owned()),
        Theirs::Lost("FreeCAD crashed building it (signal: 6 (SIGABRT))".to_owned()),
        Theirs::Failed("refused by hand".to_owned()),
    ] {
        let v = verdict(p, Some(&other));
        assert!(!v.crashed && !v.refused, "{other:?}: {v:?}");
        assert_eq!(v.how.len(), 1, "{other:?}: {v}");
    }
    // A crash where the note has FreeCAD refuse (a collapse,
    // #se-a-coincidence-that-would-bring-two; a split past the end, in OCCT,
    // #se-at-or-beyond-an-end-it), or make the edit (a trim of a point, #se-what-may-be-trimmed, a
    // line's split): a difference, never its refusal.
    let crash = Theirs::Lost(
        "FreeCAD crashed building it by a segmentation fault (signal: 11 (SIGSEGV))".to_owned(),
    );
    for p in &prepared[1..] {
        let v = verdict(p, Some(&crash));
        assert!(!v.crashed && !v.refused, "{}: {v:?}", p.name);
        assert!(v.excused.is_empty(), "{}: {v:?}", p.name);
        assert_eq!(v.how.len(), 1, "{}: {v}", p.name);
        assert!(
            v.how[0].starts_with("FreeCAD crashed or hung (FreeCAD crashed building it"),
            "{}: {v}",
            p.name
        );
    }
}

// ---- The tangency band compares all but the curves it touches (#251's condition c) ----

#[test]
fn a_trim_in_the_tangency_band_compares_every_curve_it_doesnt_touch() {
    // tangent_gap_1e-10: the circle c0000002 about the origin, radius 5, trimmed; the line
    // n0000005 1e-10 mm above its top, in the band; the upright line n0000008 at x 3,
    // crossing it, which neither side's trim touches but to cut.
    let (cases, prepared, theirs) = both(&["trim_circle_line_1e-10_off"]);
    let p = &prepared[0];
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    assert!(v.excused[0].starts_with("n0000005 is 1.0000000"), "{v:?}");
    assert!(
        v.modulo
            .iter()
            .any(|c| c == "se-where-trim-finds-intersections"),
        "{v:?}"
    );
    // The upright line made construction in Silico's result: reported, as in any case.
    let construction = |line: &'static str| {
        move |s: &mut Sketch| {
            s.lines
                .iter_mut()
                .find(|l| l.id == id(line))
                .unwrap()
                .construction = true;
        }
    };
    let v = verdict(
        &changed(&cases[0], p, construction("n0000008")),
        theirs[0].as_ref(),
    );
    assert_eq!(
        v.how,
        ["Silico's n0000008 is construction, FreeCAD's isn't"],
        "{v}"
    );
    // A `vertical` on the upright line on Silico's side only: reported, and the freedom it
    // takes. A distance from the trimmed piece's centre to the upright line, 3 as drawn, on
    // Silico's side only: it names the touched piece, so isn't compared, but the freedom it
    // takes still is (11 less 1).
    let constrained = |form: Form| {
        move |s: &mut Sketch| {
            s.constraints.push(SketchConstraint {
                id: id("k0000099"),
                form,
            });
        }
    };
    let vertical = Form::Vertical {
        line: Reference::Element(id("n0000008")),
    };
    let v = verdict(
        &changed(&cases[0], p, constrained(vertical)),
        theirs[0].as_ref(),
    );
    assert_eq!(
        v.how,
        [
            "Silico has Vertical(n0000008) (k0000099), FreeCAD hasn't",
            "degrees of freedom 10 against FreeCAD's 11",
        ],
        "{v}"
    );
    let distance = Form::PointLineDistance {
        point: Reference::Element(id("p0000001")),
        line: Reference::Element(id("n0000008")),
        value: Length::from_nm(3_000_000),
        side: LineSide::Left,
        driving: true,
    };
    let v = verdict(
        &changed(&cases[0], p, constrained(distance)),
        theirs[0].as_ref(),
    );
    assert_eq!(v.how, ["degrees of freedom 10 against FreeCAD's 11"], "{v}");
    // Its top end moved 1 mm right: before and after the solve, reported.
    let v = verdict(
        &changed(&cases[0], p, |s| {
            let top = s
                .points
                .iter_mut()
                .find(|q| q.id == id("p0000007"))
                .unwrap();
            top.x = silico_core::document::Coordinate::new(4.0).unwrap();
        }),
        theirs[0].as_ref(),
    );
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the edit, before the solve, Silico's point p0000007 is at [4.0, 8.0]"
        )),
        "{v}"
    );
    assert!(
        v.how.iter().any(|h| h.starts_with("point p0000007 at [")),
        "{v}"
    );
    // The touched curves: the line in the band, and the trimmed circle's piece, made
    // construction: not compared, so not reported.
    let v = verdict(
        &changed(&cases[0], p, construction("n0000005")),
        theirs[0].as_ref(),
    );
    agrees(&v);
    let v = verdict(
        &changed(&cases[0], p, |s| {
            for a in &mut s.arcs {
                a.construction = true;
            }
        }),
        theirs[0].as_ref(),
    );
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    // A curve missing from FreeCAD's result: the line in the band isn't compared, the
    // upright line is. FreeCAD's geometry is n0000005, n0000008, and the arc, in that order.
    let without = |member: &str| {
        doctored(&theirs[0], |fc| {
            let i = p.model.elements.iter().position(|e| e == member).unwrap();
            let gone = fc.ids_before[i];
            let at = fc.geometry.iter().position(|g| g.id == gone).unwrap();
            fc.edited.remove(at);
            fc.geometry.remove(at);
            let at = i32::try_from(at).unwrap();
            fc.constraints.retain(|c| c.refs.iter().all(|r| r[0] != at));
            for c in &mut fc.constraints {
                for r in &mut c.refs {
                    if r[0] > at {
                        r[0] -= 1;
                    }
                }
            }
        })
    };
    let v = verdict(p, Some(&without("n0000005")));
    agrees(&v);
    // A constraint of FreeCAD's on the line in the band, last, found redundant: touched, so
    // not named as FreeCAD's own.
    let listed = doctored(&theirs[0], |fc| {
        fc.constraints.push(FcConstraint {
            kind: "Horizontal".to_owned(),
            refs: vec![[0, 0]],
            value: 0.0,
            driving: true,
            name: String::new(),
        });
        fc.after.redundant.push(fc.constraints.len());
    });
    agrees(&verdict(p, Some(&listed)));
    let v = verdict(p, Some(&without("n0000008")));
    assert!(
        v.how
            .iter()
            .any(|h| h == "Silico has line n0000008, which FreeCAD hasn't"),
        "{v}"
    );
}

// ---- Edits FreeCAD has no counterpart for still run FreeCAD (#251's condition b) ----

#[test]
fn removing_a_point_curves_use_is_excused_only_where_freecads_vertex_delete_unjoins_it() {
    // arcs_through_circle_centre: the centre p0000001 of the arcs a0000004 and a0000007 and
    // the circle c0000008. FreeCAD has no edit deleting it (#se-freecad-has-no-delete-a-point); its
    // Delete on that vertex, a0000004's centre, unjoins that centre from the others, deleting no
    // curve (#se-freecad-s-gui-delete-on-a to #se-on-any-curve-s-end-it).
    let (_, prepared, theirs) = both(&["remove_point_curves_use"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::RemovePointInUse));
    assert!(
        matches!(theirs[0], Some(Theirs::Edited(_))),
        "{:?}",
        theirs[0]
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    // A curve deleted, a curve moved, or the end still joined: not the vertex Delete, a
    // difference.
    let changes: [(&str, Doctor); 3] = [
        ("a curve deleted", |fc| {
            fc.edited.pop();
            fc.geometry.pop();
        }),
        ("a curve moved", |fc| {
            fc.edited[1].points.get_mut("3").unwrap()[0] += 1e-6;
        }),
        ("the end still joined", |fc| {
            fc.constraints.push(FcConstraint {
                kind: "Coincident".to_owned(),
                refs: vec![[0, 3], [1, 3]],
                value: 0.0,
                driving: true,
                name: String::new(),
            });
        }),
    ];
    for (what, change) in changes {
        refused_against_freecads_edit(&verdict(p, Some(&doctored(&theirs[0], change))), what);
    }
    // Its Delete raising on a shared point, where 1.1.3 raises only on an end with no
    // coincidence (#se-on-a-point-with-no-coincidence): a difference.
    let raises = Theirs::Failed(sketch_edit::VERTEX_DELETE_RAISES.to_owned());
    for theirs in [&raises, &Theirs::Failed("refused by hand".to_owned())] {
        let v = verdict(p, Some(theirs));
        assert!(!v.refused && v.excused.is_empty(), "{v:?}");
        assert_eq!(v.how.len(), 1, "{v}");
    }
    // The job's vertex (the centre, on c0000008) moved to a0000004's start, p0000002, which
    // no other curve uses: an end with no coincidence in FreeCAD's model (the centre still
    // shared), where 1.1.3 raises, as the note gives it (#se-on-a-point-with-no-coincidence), and
    // both refuse; raising otherwise is a difference.
    let Plan::Run { job, modulo } = &p.plan else {
        panic!("FreeCAD isn't run");
    };
    assert!(
        matches!(job.edit, FreecadEdit::VertexDelete { position: 3, .. }),
        "{:?}",
        job.edit
    );
    let geometry = i32::try_from(
        p.model
            .elements
            .iter()
            .position(|e| e == "a0000004")
            .unwrap(),
    )
    .unwrap();
    let mut moved = job.clone();
    moved.edit = FreecadEdit::VertexDelete {
        geometry,
        position: 1,
    };
    let unshared = Prepared {
        plan: Plan::Run {
            job: moved,
            modulo: modulo.clone(),
        },
        ..p.clone()
    };
    let v = verdict(&unshared, Some(&raises));
    agrees(&v);
    assert!(v.refused, "{v:?}");
    let v = verdict(
        &unshared,
        Some(&Theirs::Failed("refused by hand".to_owned())),
    );
    assert!(!v.refused && v.how.len() == 1, "{v:?}");
}

#[test]
fn an_unjoin_of_an_unshared_point_agrees_only_where_freecad_raises_as_the_note_says() {
    // chain's p0000001, n0000005's start, no other curve's: 1.1.3's vertex Delete raises
    // "Not able to delete a constraint on point" (#se-on-a-point-with-no-coincidence).
    let (_, prepared, theirs) = both(&["unjoin_unshared_point"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::UnjoinUnshared));
    assert!(
        matches!(&theirs[0], Some(Theirs::Failed(why)) if why.contains(sketch_edit::VERTEX_DELETE_RAISES)),
        "{:?}",
        theirs[0]
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // Raising otherwise: a difference.
    let v = verdict(p, Some(&Theirs::Failed("refused by hand".to_owned())));
    assert!(!v.refused && v.how.len() == 1, "{v:?}");
}

#[test]
fn a_point_merged_with_itself_runs_freecad_whose_command_refuses_it() {
    let (_, prepared, theirs) = both(&["merge_named_twice"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::MergeNamedTwice));
    assert!(
        matches!(theirs[0], Some(Theirs::Edited(_))),
        "{:?}",
        theirs[0]
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // Its solve after the coincidence no worse than before: the command still refuses it,
    // the points being one already (#se-points-already-coincident-even-through-other).
    let clean = doctored(&theirs[0], |fc| fc.after = fc.before.clone());
    let v = verdict(p, Some(&clean));
    agrees(&v);
    assert!(v.refused, "{v:?}");
}

#[test]
fn a_trim_at_a_rounds_centre_agrees_only_where_freecad_raises() {
    // 1.1.3 throws "Unknown C++ exception" (#se-a-pick-at-a-round-s).
    let (_, prepared, theirs) = both(&["trim_at_centre"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::TrimAtCentre));
    assert!(
        matches!(theirs[0], Some(Theirs::Failed(_))),
        "{:?}",
        theirs[0]
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // Its edit raising otherwise: a difference.
    let v = verdict(p, Some(&Theirs::Failed("refused by hand".to_owned())));
    assert!(!v.refused && v.how.len() == 1, "{v:?}");
    // FreeCAD refusing it otherwise (its plan, never run): a difference.
    let planned = Prepared {
        plan: Plan::Refuses("refused by hand".to_owned()),
        ..p.clone()
    };
    let v = verdict(&planned, None);
    assert!(!v.refused, "{v:?}");
    assert_eq!(v.how.len(), 1, "{v}");
    // A crash or a hang instead: a difference.
    for other in [
        Theirs::Lost(
            "FreeCAD crashed building it by a segmentation fault (signal: 11 (SIGSEGV))".to_owned(),
        ),
        Theirs::Lost("FreeCAD took longer than 60 s building it".to_owned()),
    ] {
        let v = verdict(p, Some(&other));
        assert!(!v.refused && !v.crashed, "{other:?}: {v:?}");
        assert_eq!(v.how.len(), 1, "{other:?}: {v}");
    }
}

#[test]
fn a_case_freecad_was_run_on_and_gave_no_outcome_is_a_difference() {
    let (_, prepared, _) = both(&["split_point", "split_level_line"]);
    for p in &prepared {
        let v = verdict(p, None);
        assert!(!v.refused && !v.crashed, "{}: {v:?}", p.name);
        assert_eq!(
            v.how,
            ["FreeCAD was run on it and gave no outcome"],
            "{}",
            p.name
        );
    }
}

#[test]
fn a_removed_tangent_at_leaves_its_point_shared_where_freecads_delete_unjoins_it() {
    // `sketch-edit-sweep --seed 42 --count 500`'s case 214: the tangent_at k0000016 of the
    // line n0000012 and the arc a0000015 at their shared point p0000011, removed. FreeCAD's
    // endpoint Tangent is all that joins the two ends, so its delete leaves them apart (10 of
    // 10 runs); Silico's point stays shared (#se-in-silico-a-constraint-is-removed), so FreeCAD's
    // ends are joined again.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(42, 500).unwrap();
    let case = sweep.swap_remove(214);
    assert_eq!(case.name, "edit_42_214");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let Plan::Run { job, modulo } = &p.plan else {
        panic!("FreeCAD isn't run");
    };
    let FreecadEdit::Delete { rejoin, .. } = &job.edit else {
        panic!("{:?}", job.edit);
    };
    let at = |member: &str, pos: i32| {
        let g = p.model.elements.iter().position(|e| e == member).unwrap();
        (i32::try_from(g).unwrap(), pos)
    };
    let ((g1, p1), (g2, p2)) = (at("n0000012", 2), at("a0000015", 1));
    assert!(
        rejoin == &vec![[g1, p1, g2, p2]] || rejoin == &vec![[g2, p2, g1, p1]],
        "{rejoin:?}"
    );
    assert!(
        modulo
            .iter()
            .any(|c| c == "se-in-silico-a-constraint-is-removed"),
        "{modulo:?}"
    );
    let theirs = freecad_outcomes(&prepared).unwrap();
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    // FreeCAD's ends left apart (the rejoining coincidence taken off): a difference, the
    // point Silico keeps shared reported.
    let apart = doctored(&theirs[0], |fc| {
        fc.constraints.retain(|c| {
            !(c.kind == "Coincident"
                && (c.refs == [[g1, p1], [g2, p2]] || c.refs == [[g2, p2], [g1, p1]]))
        });
    });
    let v = verdict(p, Some(&apart));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("Silico's point p0000011 is one point, which FreeCAD has apart")),
        "{v}"
    );
}

#[test]
fn a_removed_tangent_at_is_rejoined_in_freecads_job_only_where_nothing_else_joins_its_ends() {
    // Three lines at p0000002, n0000001's end, n0000002's start and n0000003's start. In
    // FreeCAD's model a tangent_at there is the endpoint Tangent that joins its two ends in
    // place of a Coincident, the third end joined by a Coincident: its removal joins the two
    // again (#se-in-silico-a-constraint-is-removed), either pair. None removed, nothing is added.
    let three = |a: &str, b: &str| {
        sketch(&format!(
            r#""points": [{{"id": "p0000001", "x": 0, "y": 0, "construction": false}}, {{"id": "p0000002", "x": 5, "y": 0, "construction": false}}, {{"id": "p0000003", "x": 5, "y": 5, "construction": false}}, {{"id": "p0000004", "x": 10, "y": 0, "construction": false}}],
        "lines": [{{"id": "n0000001", "from": "p0000001", "to": "p0000002", "construction": false}}, {{"id": "n0000002", "from": "p0000002", "to": "p0000003", "construction": false}}, {{"id": "n0000003", "from": "p0000002", "to": "p0000004", "construction": false}}],
        "circles": [], "arcs": [],
        "constraints": [{{"id": "k0000001", "type": "tangent_at", "a": "{a}", "b": "{b}", "at": "p0000002", "direction": "same"}}]"#
        ))
    };
    let removed = || Edit::Remove {
        members: vec!["k0000001".to_owned()],
    };
    for (a, b, want) in [
        ("n0000001", "n0000003", vec![[0, 2, 2, 1]]),
        ("n0000002", "n0000003", vec![[1, 1, 2, 1]]),
    ] {
        let Plan::Run { job, modulo } = planned(&three(a, b), removed()) else {
            panic!("FreeCAD isn't run");
        };
        let FreecadEdit::Delete { rejoin, .. } = &job.edit else {
            panic!("{:?}", job.edit);
        };
        assert_eq!(rejoin, &want, "{a}, {b}: {:?}", job.constraints);
        assert!(
            modulo
                .iter()
                .any(|c| c == "se-in-silico-a-constraint-is-removed"),
            "{modulo:?}"
        );
    }
    let Plan::Run { job, modulo } = planned(
        &three("n0000001", "n0000003"),
        Edit::Remove {
            members: vec!["n0000002".to_owned()],
        },
    ) else {
        panic!("FreeCAD isn't run");
    };
    let FreecadEdit::Delete { rejoin, .. } = &job.edit else {
        panic!("{:?}", job.edit);
    };
    assert!(
        rejoin.is_empty()
            && !modulo
                .iter()
                .any(|c| c == "se-in-silico-a-constraint-is-removed"),
        "{rejoin:?} {modulo:?}"
    );
}

#[test]
fn a_merge_whose_solve_fails_from_the_kept_points_place_is_refused_and_named_the_other_way_solves()
{
    // `sketch-edit-sweep --seed 43 --count 500`'s case 229's sketch: p0000001 held at
    // (-29.382, -9.384) by distance_x and distance_y, p0000003 33 mm away at
    // (-11.093, 18.734). Merged with p0000003 kept, the solve starts from p0000003's place
    // and fails (#se-so-does-any-refusal-of-the, #se-a-solve-that-fails-or-conflicts); named the
    // other way round, the held point first, it solves. Its freedoms by hand: 15 points (30 values)
    // and 2 circle radii, 32; less the horizontal, distance_x, distance_y, parallel, tangent_at,
    // the arc's rule, tangent, radius, and equal (one each) and the tangent_on (two): 21.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(43, 500).unwrap();
    let case = sweep.swap_remove(229);
    assert_eq!(case.name, "edit_43_229");
    let sketch = case.sketch().unwrap().clone();
    let mut worker = SketchWorker::start().unwrap();
    for (points, solves) in [
        (["p0000003", "p0000001"], false),
        (["p0000001", "p0000003"], true),
    ] {
        let edited =
            silico_core::document::sketch_edit::merge(&sketch, &[id(points[0]), id(points[1])])
                .unwrap();
        let SilicoSide::Edited(s) =
            silico_side(&case.document, case.feature, edited, &mut worker).unwrap()
        else {
            panic!("{points:?}: the gate refuses the merge");
        };
        match (&s.ours.outcome, solves) {
            (Err(e), false) => assert_eq!(e.code(), silico_core::ErrorCode::SolveFailed, "{e}"),
            (Ok(solution), true) => {
                assert_eq!(solution.dofs, 21);
                let held = solution.points[&id("p0000001")];
                assert_eq!([held[0].mm(), held[1].mm()], [-29.382, -9.384]);
            }
            (outcome, _) => panic!("{points:?}: {outcome:?}"),
        }
    }
}

#[test]
fn a_merge_whose_solve_fails_is_excused_only_where_freecads_merge_solves_and_merges() {
    let mut sweep = silico_oracle::generate::sketch_edit_cases(43, 500).unwrap();
    let case = sweep.swap_remove(229);
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::MergeSolveFails), "{:?}", p.silico);
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Plan::Run { job, .. } = &p.plan else {
        panic!("FreeCAD isn't run");
    };
    let FreecadEdit::Merge { coincidences, .. } = &job.edit else {
        panic!("{:?}", job.edit);
    };
    let [g1, p1, g2, p2] = coincidences[0];
    let (i1, i2) = (usize::try_from(g1).unwrap(), usize::try_from(g2).unwrap());
    let together = move |fc: &mut FreecadEdited| {
        let to = fc.geometry[i1].points[&p1.to_string()];
        *fc.geometry[i2].points.get_mut(&p2.to_string()).unwrap() = to;
    };
    // FreeCAD's merge solving (0), its places together: Silico's refusal excused.
    let merged = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        together(fc);
    });
    let v = verdict(p, Some(&merged));
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    // The case's points drawn together: both solvers start alike, so a failure Silico's
    // alone finds is no seed's, a difference.
    let Edit::Merge { points } = &p.edit else {
        panic!("{:?}", p.edit);
    };
    let mut drawn_together = p.clone();
    let kept = drawn_together
        .sketch
        .points
        .iter()
        .find(|q| q.id == id(&points[0]))
        .map(|q| (q.x, q.y))
        .unwrap();
    for q in &mut drawn_together.sketch.points {
        if points[1..].iter().any(|other| q.id == id(other)) {
            (q.x, q.y) = kept;
        }
    }
    let v = verdict(&drawn_together, Some(&merged));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    // Reporting success with its places apart (as one run of FreeCAD's did), or without its
    // coincidence: a difference.
    let apart = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        together(fc);
        fc.geometry[i2].points.get_mut(&p2.to_string()).unwrap()[0] += 1.0;
    });
    let unmade = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        together(fc);
        fc.constraints.pop();
    });
    for (what, made) in [("apart", apart), ("no coincidence", unmade)] {
        let v = verdict(p, Some(&made));
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{what}: {v:?}");
    }
}

#[test]
fn a_merge_freecad_rolls_back_after_finding_constraints_redundant_agrees() {
    // `sketch-edit-sweep --seed 44 --count 500`'s case 310: points merged from apart, whose
    // solve puts a symmetry's two points at one place, a result Silico refuses
    // (#se-so-does-any-refusal-of-the). FreeCAD 1.1.3's merge finds 13 constraints redundant (-2),
    // which its Coincident command rolls back, in 39 of 40 runs; in one it found one conflicting as
    // well (-3), rolled back too. FreeCAD's diagnosis here is set to the -2 it gives nearly
    // always, not taken as it came. Its geometry and constraints are FreeCAD's own.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(44, 500).unwrap();
    let case = sweep.swap_remove(310);
    assert_eq!(case.name, "edit_44_310");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::MergeSolveUnbuildable), "{:?}", p.silico);
    let live = freecad_outcomes(&prepared).unwrap();
    let theirs = [Some(doctored(&live[0], |fc| {
        fc.after.code = -2;
        fc.after.conflicting.clear();
        fc.after.redundant = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14];
        fc.after.malformed.clear();
    }))];
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // Its solve finding a constraint conflicting beside the redundancy (-3), as it did once in
    // 40 runs: worse, which the command rolls back too (#se-so-does-any-refusal-of-the). Agrees.
    let conflict = doctored(&theirs[0], |fc| {
        fc.after.code = -3;
        fc.after.conflicting = vec![1];
    });
    let v = verdict(p, Some(&conflict));
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // FreeCAD's merge's coincidence missing, a case's constraint gone, its solve's code a
    // conflict's with nothing newly conflicting, or a conflicting constraint beside the
    // redundancy under -2's code: a difference.
    let changes: [(&str, Doctor); 5] = [
        ("a conflict's code alone", |fc| fc.after.code = -3),
        ("redundant with a conflict", |fc| {
            fc.after.conflicting = vec![1]
        }),
        ("-2 with no redundancy new", |fc| fc.after.redundant.clear()),
        ("the coincidence missing", |fc| {
            fc.constraints.pop();
        }),
        ("a constraint gone", |fc| {
            let named = fc
                .constraints
                .iter()
                .position(|c| !c.name.is_empty())
                .unwrap();
            fc.constraints.remove(named);
        }),
    ];
    for (what, change) in changes {
        let v = verdict(p, Some(&doctored(&theirs[0], change)));
        assert!(!v.refused && !v.how.is_empty(), "{what}: {v:?}");
    }
}

#[test]
fn a_split_circles_edge_tangent_goes_to_the_arc_whose_sweep_holds_the_contact() {
    // `sketch-edit-sweep --seed 45 --count 500`'s case 170: the circle c0000025 about
    // (-0.262, -17.213), radius 2.557, tangent to the line y = -19.77 at its bottom (270
    // degrees), split at about -63.7 and 97.6 degrees. The kept arc runs -63.7 to 97.6, the
    // new one, w0000002, 97.6 to 296.3, which holds 270: the tangent goes to w0000002 on
    // both sides (#se-split-on-dropped, #se-a-constraint-that-no-piece-can).
    let mut sweep = silico_oracle::generate::sketch_edit_cases(45, 500).unwrap();
    let case = sweep.swap_remove(170);
    assert_eq!(case.name, "edit_45_170");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert!(s.edited.sketch.constraints.iter().any(|k| k.id == id("k0000026")
        && matches!(&k.form, Form::Tangent { b, .. } if b.element() == Some(&id("w0000002")))));
    let theirs = freecad_outcomes(&prepared).unwrap();
    agrees(&verdict(p, theirs[0].as_ref()));
}

#[test]
fn a_varying_case_is_shown_known_only_while_silicos_side_is_its_rules_refusal() {
    // merge_holds_own_centre, made known here as FreeCAD varying by its rule: shown so while
    // Silico refuses it by MergeHoldsOwn; with Silico's result gated, refused for a reason no
    // rule names, or the case's sketch not drawn as it solves, it's compared, and the known
    // case a problem.
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&holds_own_centre(), &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let p = &prepared[0];
    let known = [sketch_edit::Known {
        case: "merge_holds_own_centre",
        shows: sketch_edit::Shows::Varies(Rule::MergeHoldsOwn(String::new())),
        why: "varies here",
    }];
    let v = verdict(p, theirs[0].as_ref());
    // Refused: Silico didn't make the edit.
    assert!(!v.made, "{v:?}");
    let (differ, shown, stale) = without_known(vec![v], &known);
    assert!(differ.is_empty() && stale.is_empty() && shown.len() == 1);
    let mut problem = p.clone();
    problem
        .problems
        .push("the case's sketch isn't drawn as it solves".to_owned());
    for (what, other) in [
        (
            "gated",
            Prepared {
                silico: SilicoSide::Gated(vec!["a line of length 0".to_owned()]),
                ..p.clone()
            },
        ),
        (
            "refused for no rule",
            Prepared {
                silico: SilicoSide::Refused("refused by hand".into()),
                ..p.clone()
            },
        ),
        ("a problem of its own", problem),
    ] {
        let v = verdict(&other, theirs[0].as_ref());
        // Gated or refused, Silico made no edit.
        assert!(!v.made, "{what}: {v:?}");
        let (differ, shown, stale) = without_known(vec![v], &known);
        assert!(
            differ.len() == 1 && shown.is_empty() && stale.len() == 1,
            "{what}: {differ:?} {shown:?} {stale:?}"
        );
    }
    // FreeCAD's model of the case malformed before the edit, or the harness's own code
    // failing around FreeCAD's edit: not hidden as known either.
    let malformed = doctored(&theirs[0], |fc| fc.before.malformed = vec![1]);
    let harness = Theirs::Harness("KeyError: 'geometry'".to_owned());
    for (what, other) in [("malformed before", malformed), ("the harness", harness)] {
        let v = verdict(p, Some(&other));
        assert!(v.problem, "{what}: {v:?}");
        let (differ, shown, stale) = without_known(vec![v], &known);
        assert!(
            differ.len() == 1 && shown.is_empty() && stale.len() == 1,
            "{what}: {differ:?} {shown:?} {stale:?}"
        );
    }
}

#[test]
fn a_merge_left_with_an_edge_tangent_beside_a_tangent_on_is_the_gates_rule() {
    // `sketch-edit-sweep --seed 45 --count 500`'s case 93: the merge would leave the edge
    // tangent k0000020 beside the tangent_on k0000024 of the same pair, which the gate
    // refuses (#290, #se-the-merged-sketch-is-gated). Naming another constraint isn't the rule.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(45, 500).unwrap();
    let case = sweep.swap_remove(93);
    assert_eq!(case.name, "edit_45_93");
    let mut worker = SketchWorker::start().unwrap();
    let p = prepare(&case, &mut worker).unwrap();
    assert!(
        matches!(rule(&p), Some(Rule::MergeGatedTangentOn(id)) if id == "k0000024"),
        "{:?}",
        p.silico
    );
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    for change in [
        |r: &mut Refusal| *r.elements.last_mut().unwrap() = "k0000020".to_owned(),
        |r: &mut Refusal| {
            r.message = r
                .message
                .replace("constraint k0000020", "constraint k0000099")
        },
        |r: &mut Refusal| {
            r.message = r
                .message
                .replace("a tangent_on puts point", "a constraint puts point")
        },
        |r: &mut Refusal| r.elements.swap(0, 1),
    ] {
        let mut r = r.clone();
        change(&mut r);
        let wrong = Prepared {
            silico: SilicoSide::Refused(r),
            ..p.clone()
        };
        assert!(rule(&wrong).is_none(), "{:?}", wrong.silico);
    }
    // The tangent_on's at moved to a point that's no curve's end: not the rule.
    let mut moved = p.clone();
    let elsewhere = p
        .sketch
        .points
        .iter()
        .map(|q| q.id.clone())
        .find(|q| {
            !p.sketch.lines.iter().any(|l| l.from == *q || l.to == *q)
                && !p.sketch.arcs.iter().any(|a| a.start == *q || a.end == *q)
        })
        .unwrap();
    let tangent_on = moved
        .sketch
        .constraints
        .iter_mut()
        .find(|k| k.id == id("k0000024"))
        .unwrap();
    let Form::TangentOn { at, .. } = &mut tangent_on.form else {
        panic!("{:?}", tangent_on.form);
    };
    *at = Reference::Element(elsewhere);
    assert!(rule(&moved).is_none(), "{:?}", moved.sketch.constraints);
}

#[test]
fn a_split_circles_edge_tangent_in_the_kept_arc_across_its_wrap_stays_on_it() {
    // A circle about the origin, radius 5, tangent to the upright line x = 5 at (5, 0),
    // 0 degrees, split at 300 and 60 degrees: the kept arc runs from 300 to 60 across 0,
    // which holds the contact, so the tangent stays on it, c0000002, on both sides.
    let text = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000003", "x": 5, "y": -8, "construction": false}, {"id": "p0000004", "x": 5, "y": 8, "construction": false}], "lines": [{"id": "n0000005", "from": "p0000003", "to": "p0000004", "construction": false}], "circles": [{"id": "c0000002", "center": "p0000001", "radius": 5, "construction": false}], "arcs": [], "constraints": [{"id": "k0000006", "type": "tangent", "a": "n0000005", "b": "c0000002", "side": "left"}]}]}"#;
    let document = Checked::new(read(text.as_bytes()).unwrap())
        .unwrap()
        .document()
        .clone();
    let at = |deg: f64| {
        let r = deg.to_radians();
        [5.0 * libm::cos(r), 5.0 * libm::sin(r)]
    };
    let case = EditCase {
        name: "split_circle_contact_across_the_wrap".to_owned(),
        note: String::new(),
        document,
        feature: 0,
        edit: Edit::Split {
            curve: "c0000002".to_owned(),
            at: vec![at(300.0), at(60.0)],
        },
    };
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert!(s.edited.sketch.constraints.iter().any(|k| k.id == id("k0000006")
        && matches!(&k.form, Form::Tangent { b, .. } if b.element() == Some(&id("c0000002")))));
    let theirs = freecad_outcomes(&prepared).unwrap();
    agrees(&verdict(p, theirs[0].as_ref()));
}

#[test]
fn a_merge_freecad_rolls_back_after_finding_constraints_conflicting_agrees() {
    // `sketch-edit-sweep --seed 45 --count 500`'s case 243: a merge whose solve fails from
    // the kept point's place, which Silico refuses (#se-so-does-any-refusal-of-the,
    // #se-a-solve-that-fails-or-conflicts). FreeCAD 1.1.3's merge finds eight constraints
    // conflicting (-3, 10 of 10 runs), which its Coincident command rolls back.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(45, 500).unwrap();
    let case = sweep.swap_remove(243);
    assert_eq!(case.name, "edit_45_243");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::MergeSolveFails), "{:?}", p.silico);
    // FreeCAD's diagnosis set to the one it gave in 10 of 10 runs, not taken as it came.
    let live = freecad_outcomes(&prepared).unwrap();
    let theirs = [Some(doctored(&live[0], |fc| {
        fc.after.code = -3;
        fc.after.conflicting = vec![3, 6, 7, 11, 12, 13, 14, 15];
        fc.after.redundant.clear();
        fc.after.malformed.clear();
    }))];
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // Its conflict beside a redundancy, as `edit_228_451`'s and `edit_231_130`'s are: worse,
    // rolled back too. Agrees.
    let v = verdict(
        p,
        Some(&doctored(&theirs[0], |fc| fc.after.redundant = vec![1])),
    );
    agrees(&v);
    assert!(v.refused, "{v:?}");
    // No conflict new, or a malformed constraint: not what was measured.
    let changes: [(&str, Doctor); 2] = [
        ("-3 with no conflict new", |fc| fc.after.conflicting.clear()),
        ("a malformed constraint too", |fc| {
            fc.after.malformed = vec![1]
        }),
    ];
    for (what, change) in changes {
        let v = verdict(p, Some(&doctored(&theirs[0], change)));
        assert!(!v.refused && !v.how.is_empty(), "{what}: {v:?}");
    }
}

/// A case of the sketch of `fields` (as [`sketch`] takes them) and `edit`.
fn case_of(name: &str, fields: &str, edit: Edit) -> EditCase {
    let text = format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"features\": [{{\"id\": \"s0000001\", \"type\": \"sketch\", \"v\": 1, \"name\": \"S\", \"plane\": \"xy\", {fields}}}]}}"
    );
    let document = Checked::new(read(text.as_bytes()).unwrap())
        .unwrap()
        .document()
        .clone();
    EditCase {
        name: name.to_owned(),
        note: String::new(),
        document,
        feature: 0,
        edit,
    }
}

/// `p`'s FreeCAD geometry index, after the edit, of its element `element`.
fn solved_index(p: &Prepared, fc: &FreecadEdited, element: &str) -> i32 {
    let i = p.model.elements.iter().position(|e| e == element).unwrap();
    let id = fc.ids_before[i];
    i32::try_from(fc.geometry.iter().position(|g| g.id == id).unwrap()).unwrap()
}

#[test]
fn freecad_keeping_what_silicos_removal_removed_is_a_difference() {
    // remove_point_alone removes the lone point p0000001 at (2, 2); remove_middle_of_chain
    // the line n0000006 from (5, 0) to (10, 0). FreeCAD keeping either: a difference that
    // says so.
    let (_, prepared, theirs) = both(&["remove_point_alone", "remove_middle_of_chain"]);
    for ((p, fc), (member, kind, points)) in prepared.iter().zip(&theirs).zip([
        ("p0000001", "point", vec![("1", [2.0, 2.0])]),
        (
            "n0000006",
            "line",
            vec![("1", [5.0, 0.0]), ("2", [10.0, 0.0])],
        ),
    ]) {
        agrees(&verdict(p, fc.as_ref()));
        let kept = doctored(fc, |fc| {
            let i = p.model.elements.iter().position(|e| e == member).unwrap();
            fc.geometry.push(FcGeometry {
                id: fc.ids_before[i],
                kind: kind.to_owned(),
                points: points.iter().map(|(k, q)| ((*k).to_owned(), *q)).collect(),
                radius: None,
                construction: false,
            });
        });
        let v = verdict(p, Some(&kept));
        let want = format!("FreeCAD keeps {kind} {member}");
        assert!(v.how.iter().any(|h| h.starts_with(&want)), "{want}: {v}");
    }
}

#[test]
fn freecad_joining_what_silico_has_apart_names_each_place_and_point() {
    // remove_constraint leaves chain's lines, p0000001 at the origin, and its distance_x
    // k0000008 from the origin to p0000002, 5. FreeCAD joining the origin (its geometry -1's
    // start) with n0000005's start, which Silico has as p0000001, apart from the origin: a
    // difference naming FreeCAD's -1 and both of Silico's points.
    let (_, prepared, theirs) = both(&["remove_constraint", "remove_circle_sharing_centre"]);
    let p = &prepared[0];
    agrees(&verdict(p, theirs[0].as_ref()));
    let joined = doctored(&theirs[0], |fc| {
        let n5 = solved_index(p, fc, "n0000005");
        fc.constraints.push(FcConstraint {
            kind: "Coincident".to_owned(),
            refs: vec![[-1, 1], [n5, 1]],
            value: 0.0,
            driving: true,
            name: String::new(),
        });
    });
    let v = verdict(p, Some(&joined));
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "FreeCAD joins FreeCAD's -1, n0000005's start, which are Silico's points origin, p0000001 apart"
        )),
        "{v}"
    );
    // A line of FreeCAD's own, first, its start joined with n0000005's start and n0000006's
    // end: named as FreeCAD's geometry 0.
    let own = doctored(&theirs[0], |fc| {
        for c in &mut fc.constraints {
            for r in &mut c.refs {
                if r[0] >= 0 {
                    r[0] += 1;
                }
            }
        }
        let line = FcGeometry {
            id: 999,
            kind: "line".to_owned(),
            points: [("1", [0.0, 0.0]), ("2", [5.0, 0.0])]
                .into_iter()
                .map(|(k, q)| (k.to_owned(), q))
                .collect(),
            radius: None,
            construction: false,
        };
        fc.edited.insert(0, line.clone());
        fc.geometry.insert(0, line);
        let (n5, n6) = (
            solved_index(p, fc, "n0000005"),
            solved_index(p, fc, "n0000006"),
        );
        for other in [[n5, 1], [n6, 2]] {
            fc.constraints.push(FcConstraint {
                kind: "Coincident".to_owned(),
                refs: vec![[0, 1], other],
                value: 0.0,
                driving: true,
                name: String::new(),
            });
        }
    });
    let v = verdict(p, Some(&own));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("FreeCAD joins FreeCAD's geometry 0's start, ")),
        "{v}"
    );
    // FreeCAD's distance_y k0000009 1e-9 rather than 0, exactly the values' tolerance: the
    // same value.
    let near = doctored(&theirs[0], |fc| {
        let c = fc
            .constraints
            .iter_mut()
            .find(|c| c.kind == "DistanceY")
            .unwrap();
        c.value = 1e-9;
    });
    agrees(&verdict(p, Some(&near)));
    // FreeCAD's distance_x 5.001: the dimension's value differs.
    let longer = doctored(&theirs[0], |fc| {
        let c = fc
            .constraints
            .iter_mut()
            .find(|c| c.kind == "DistanceX")
            .unwrap();
        c.value += 1e-3;
    });
    let v = verdict(p, Some(&longer));
    assert!(
        v.how
            .iter()
            .any(|h| h.contains("is 5 in Silico's (k0000008), 5.001 in FreeCAD's")),
        "{v}"
    );
    // remove_circle_sharing_centre leaves the arcs a0000004 (about p0000001, from
    // p0000002) and a0000007, about the same p0000001. FreeCAD joining a0000004's centre with
    // its start: each place named by its role.
    let p = &prepared[1];
    agrees(&verdict(p, theirs[1].as_ref()));
    let joined = doctored(&theirs[1], |fc| {
        let a4 = solved_index(p, fc, "a0000004");
        fc.constraints.push(FcConstraint {
            kind: "Coincident".to_owned(),
            refs: vec![[a4, 3], [a4, 1]],
            value: 0.0,
            driving: true,
            name: String::new(),
        });
    });
    let v = verdict(p, Some(&joined));
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "FreeCAD joins a0000004's start, a0000004's centre, a0000007's centre, which are Silico's points p0000001, p0000002 apart"
        )),
        "{v}"
    );
}

#[test]
fn a_redundancy_both_sides_find_agrees_and_one_only_freecads_is_named() {
    // The line n0000003 along y = 0, held horizontal and both ends at y = 0: one constraint
    // redundant, on both sides alike. Removing the lone point p0000008 leaves it so.
    let case = case_of(
        "redundancy_kept",
        r#""points": [{"id": "p0000001", "x": 1, "y": 0, "construction": false}, {"id": "p0000002", "x": 10, "y": 0, "construction": false}, {"id": "p0000008", "x": 6, "y": 7, "construction": false}],
        "lines": [{"id": "n0000003", "from": "p0000001", "to": "p0000002", "construction": false}], "circles": [], "arcs": [],
        "constraints": [{"id": "k0000005", "type": "horizontal", "line": "n0000003"}, {"id": "k0000006", "type": "distance_y", "a": "origin", "b": "p0000001", "value": 0, "driving": true}, {"id": "k0000007", "type": "distance_y", "a": "origin", "b": "p0000002", "value": 0, "driving": true}]"#,
        Edit::Remove {
            members: vec!["p0000008".to_owned()],
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert_eq!(s.ours.redundant.len(), 1, "{:?}", s.ours);
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert_eq!(fc.after.redundant.len(), 1, "{fc:?}");
    agrees(&verdict(p, theirs[0].as_ref()));
    // A constraint of FreeCAD's own, which Silico hasn't, redundant too: named as FreeCAD's.
    let extra = doctored(&theirs[0], |fc| {
        let n3 = solved_index(p, fc, "n0000003");
        fc.constraints.push(FcConstraint {
            kind: "DistanceX".to_owned(),
            refs: vec![[-1, 1], [n3, 2]],
            value: 10.0,
            driving: true,
            name: String::new(),
        });
        fc.after.redundant.push(fc.constraints.len());
    });
    let v = verdict(p, Some(&extra));
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "FreeCAD finds its DistanceX(origin, p0000002), which Silico hasn't, redundant"
        )),
        "{v}"
    );
}

#[test]
fn a_merge_from_apart_agrees_and_silicos_other_points_moved_before_the_solve_are_named() {
    // p0000006 (3, 4), a lone point, merged into the line n0000003's end p0000002 (10, 3);
    // the lone points p0000007 (6, 7) and p0000008 (0, 0) stay where they are.
    let case = case_of(
        "merge_lone_point_from_apart",
        r#""points": [{"id": "p0000001", "x": 1, "y": 2, "construction": false}, {"id": "p0000002", "x": 10, "y": 3, "construction": false}, {"id": "p0000006", "x": 3, "y": 4, "construction": false}, {"id": "p0000007", "x": 6, "y": 7, "construction": false}, {"id": "p0000008", "x": 0, "y": 0, "construction": false}],
        "lines": [{"id": "n0000003", "from": "p0000001", "to": "p0000002", "construction": false}], "circles": [], "arcs": [], "constraints": []"#,
        Edit::Merge {
            points: vec!["p0000002".to_owned(), "p0000006".to_owned()],
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    // Silico made the edit, as its side says.
    assert!(v.made, "{v:?}");
    // The lone p0000007, which neither solve moves: Silico's solved place 0.9e-8 mm one way
    // and FreeCAD's 0.9e-8 the other, each within 1e-8 of where it started, agree (1.8e-8
    // apart, within twice that); 1.1e-8 each way, each solve has moved it, so it isn't
    // compared by place.
    let nudged = |by: f64| {
        let SilicoSide::Edited(s) = &p.silico else {
            panic!("{:?}", p.silico);
        };
        let mut s = s.clone();
        let solution = s.ours.outcome.as_mut().unwrap();
        let q = solution.points.get_mut(&id("p0000007")).unwrap();
        q[0] = silico_core::document::Coordinate::new(q[0].mm() + by).unwrap();
        let ours = Prepared {
            silico: SilicoSide::Edited(s),
            ..p.clone()
        };
        let i = p
            .model
            .elements
            .iter()
            .position(|e| e == "p0000007")
            .unwrap();
        let theirs = doctored(&theirs[0], |fc| {
            let gid = fc.ids_before[i];
            fc.geometry
                .iter_mut()
                .find(|g| g.id == gid)
                .unwrap()
                .points
                .get_mut("1")
                .unwrap()[0] -= by;
        });
        verdict(&ours, Some(&theirs))
    };
    agrees(&nudged(0.9e-8));
    agrees(&nudged(1.1e-8));
    // Silico's p0000008 moved before the solve by exactly 1e-8, across or up: within the
    // comparison's 1e-8, so not named.
    for axis in [0, 1] {
        let moved = changed(&case, p, |sketch| {
            let q = sketch
                .points
                .iter_mut()
                .find(|q| q.id == id("p0000008"))
                .unwrap();
            let at = if axis == 0 { &mut q.x } else { &mut q.y };
            *at = silico_core::document::Coordinate::new(1e-8).unwrap();
        });
        agrees(&verdict(&moved, theirs[0].as_ref()));
    }
    // Silico's p0000007 moved before the solve, across or up: each named.
    for (axis, by) in [(0, 1e-6), (1, -1e-6)] {
        let moved = changed(&case, p, |sketch| {
            let q = sketch
                .points
                .iter_mut()
                .find(|q| q.id == id("p0000007"))
                .unwrap();
            let at = if axis == 0 { &mut q.x } else { &mut q.y };
            *at = silico_core::document::Coordinate::new(at.mm() + by).unwrap();
        });
        let v = verdict(&moved, theirs[0].as_ref());
        assert!(
            v.how.iter().any(|h| h
                .starts_with("after the edit, before the solve, Silico's point p0000007 is at")),
            "{axis}: {v}"
        );
        // Neither solve moves it from where it started, so after the solve it's compared,
        // 1e-6 apart, and reported.
        assert!(
            v.how.iter().any(|h| h.starts_with(
                "after the solve, Silico's point p0000007, which neither solve moved, is at"
            )),
            "{axis}: {v}"
        );
    }
}

/// The arc a0000004 about p0000001 (0, 0), radius 3, and the point p0000005 (-3, 0) held on
/// it by k0000006; the centre and that point merged, the centre kept, so the `on` would hold
/// the arc's own centre on it.
fn holds_own_centre() -> EditCase {
    case_of(
        "merge_holds_own_centre",
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 3, "y": 0, "construction": false}, {"id": "p0000003", "x": 0, "y": 3, "construction": false}, {"id": "p0000005", "x": -3, "y": 0, "construction": false}],
        "lines": [], "circles": [], "arcs": [{"id": "a0000004", "center": "p0000001", "start": "p0000002", "end": "p0000003", "construction": false}],
        "constraints": [{"id": "k0000006", "type": "on", "point": "p0000005", "curve": "a0000004"}]"#,
        Edit::Merge {
            points: vec!["p0000001".to_owned(), "p0000005".to_owned()],
        },
    )
}

#[test]
fn a_merge_dropping_an_implied_on_is_excused_only_where_freecad_rolls_back_just_its_redundancy() {
    // merge_holds_own_point_on_line, and `sketch-edit-sweep --seed 32 --count 500`'s case 490:
    // a merge after which an `on` would hold a line's own end on the line, which Silico drops
    // as implied, listing it in `removed` (decision 13b, #se-an-on-the-merge-makes-hold). FreeCAD
    // 1.1.3 keeps the PointOnObject, its solve finding just it redundant (-2), which its Coincident
    // command rolls back (#se-any-result-whose-solve-is-worse).
    let mut cases = cases(&["merge_holds_own_point_on_line"]);
    let mut sweep = silico_oracle::generate::sketch_edit_cases(32, 500).unwrap();
    cases.push(sweep.swap_remove(490));
    assert_eq!(cases[1].name, "edit_32_490");
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = cases
        .iter()
        .map(|c| prepare(c, &mut worker).unwrap())
        .collect();
    let theirs = freecad_outcomes(&prepared).unwrap();
    for (p, fc) in prepared.iter().zip(&theirs) {
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert!(
            v.excused.len() == 1
                && v.excused[0].starts_with("a merge that drops the `on`")
                && v.modulo
                    == [
                        "se-any-result-whose-solve-is-worse",
                        "se-an-on-the-merge-makes-hold"
                    ],
            "{v:?}"
        );
    }
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert!(s.edited.removed.contains(&id("k0000005")), "{:?}", s.edited);
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let on = fc
        .constraints
        .iter()
        .position(|c| c.name == "s_k0000005")
        .unwrap()
        + 1;
    assert_eq!((fc.after.code, &fc.after.redundant[..]), (-2, &[on][..]));
    // FreeCAD otherwise: another constraint redundant too, one conflicting, its solve
    // succeeding or failing, the sketch not clean before the merge, or the sketch not as it
    // was (a geometry made): a difference each.
    let dropped = |v: &Verdict| {
        v.excused
            .iter()
            .any(|e| e.starts_with("a merge that drops"))
    };
    let other = if on == 1 { 2 } else { 1 };
    let changes: Vec<(&str, Doctoring)> = vec![
        (
            "another constraint redundant too",
            Box::new(move |fc| fc.after.redundant.push(other)),
        ),
        (
            "a constraint conflicting",
            Box::new(move |fc| fc.after.conflicting.push(other)),
        ),
        (
            "its solve succeeding",
            Box::new(|fc| fc.after = fc.before.clone()),
        ),
        (
            "its solve failing (-1), the `on` redundant still",
            Box::new(|fc| fc.after.code = -1),
        ),
        (
            "the sketch not solving cleanly before the merge",
            Box::new(|fc| fc.before.code = -1),
        ),
        (
            "a geometry made",
            Box::new(|fc| {
                let mut made = fc.geometry[0].clone();
                made.id = 999;
                fc.geometry.push(made.clone());
                fc.edited.push(made);
            }),
        ),
    ];
    for (what, change) in changes {
        let v = verdict(p, Some(&doctored(&theirs[0], |fc| change(fc))));
        assert!(!dropped(&v) && !v.how.is_empty(), "{what}: {v:?}");
    }
    // Silico's merge not listing the `on` as removed: a difference.
    let mut kept = s.clone();
    kept.edited.removed.retain(|r| *r != id("k0000005"));
    let kept = Prepared {
        silico: SilicoSide::Edited(kept),
        ..p.clone()
    };
    let v = verdict(&kept, theirs[0].as_ref());
    assert!(!dropped(&v) && !v.how.is_empty(), "{v:?}");
}

// ---- extend (section 7) ----

#[test]
fn the_notes_extend_probe_slides_the_line_to_5_15_on_both_sides() {
    // A horizontal 10 mm line with its length, its end extended by 5: the drag pulls the
    // end toward (15, 0); the length holds 10 and horizontal holds y, so the start follows
    // to (5, 0) (section 7's 1.1.3 probe).
    let (_, prepared, theirs) = both(&["extend_probe_line_end_by_5"]);
    let SilicoSide::Edited(s) = &prepared[0].silico else {
        panic!("{:?}", prepared[0].silico);
    };
    let at = |name: &str| {
        let p = s
            .edited
            .sketch
            .points
            .iter()
            .find(|p| p.id == id(name))
            .unwrap();
        [p.x.mm(), p.y.mm()]
    };
    for (got, want) in [(at("p0000001"), [5.0, 0.0]), (at("p0000002"), [15.0, 0.0])] {
        assert!(
            (got[0] - want[0]).abs() <= 1e-9 && (got[1] - want[1]).abs() <= 1e-9,
            "{got:?} against {want:?}"
        );
    }
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert!(v.excused.is_empty(), "{v:?}");
}

/// `p` with Silico's refusal changed by `change`.
fn refused_otherwise(p: &Prepared, change: impl FnOnce(&mut Refusal)) -> Prepared {
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{}: Silico didn't refuse it: {:?}", p.name, p.silico);
    };
    let mut r = r.clone();
    change(&mut r);
    Prepared {
        silico: SilicoSide::Refused(r),
        ..p.clone()
    }
}

/// A change to a refusal, named.
type Change = Box<dyn Fn(&mut Refusal)>;

fn reported(v: &Verdict, why: &str) {
    assert!(!v.how.is_empty() && v.excused.is_empty(), "{why}: {v:?}");
}

#[test]
fn an_extend_refused_for_another_reason_than_the_notes_is_a_difference() {
    // Each extend refusal the note gives, as Silico makes it, with one thing about it changed:
    // its code, its field, the curve it names, or its words. None is the note's any more, but
    // a held end in other words, which is matched by what it names.
    let names = [
        "extend_held_end",
        "extend_probe_line_by_0",
        "extend_free_line_flipped",
        "extend_free_line_to_nothing",
        "extend_arc_inverted",
        "extend_arc_whole_turn",
        "extend_arc_past_a_whole_turn",
        "extend_arc_turn_too_small",
        "extend_collapses_neighbour",
        "extend_arc_collapses_neighbour",
        "extend_circle",
    ];
    let (_, prepared, theirs) = both(&names);
    for (p, fc) in prepared.iter().zip(&theirs) {
        let v = verdict(p, fc.as_ref());
        assert!(rule(p).is_some(), "{}: {:?}", p.name, p.silico);
        agrees(&v);
        let changes: [(&str, Change); 4] = [
            ("its code", Box::new(|r| r.code = "internal".to_owned())),
            (
                "its field",
                Box::new(|r| r.parameter = Some("elsewhere".to_owned())),
            ),
            (
                "the curve",
                Box::new(|r| r.elements[0] = "n0009999".to_owned()),
            ),
            (
                "its words",
                Box::new(|r| r.message = "an unrelated refusal".to_owned()),
            ),
        ];
        for (what, change) in &changes {
            let wrong = refused_otherwise(p, change);
            // A held end is matched by its code and the line and end it names, not its
            // words, so a reword can't lose it: the same rule, in other words.
            if p.name == "extend_held_end" && *what == "its words" {
                assert_eq!(rule(&wrong), Some(Rule::ExtendHeld), "{} by {what}", p.name);
                continue;
            }
            assert!(rule(&wrong).is_none(), "{} by {what}", p.name);
            reported(
                &verdict(&wrong, fc.as_ref()),
                &format!("{} by {what}", p.name),
            );
        }
    }
    // A held end or a frame that can't be built names the moving end: another point isn't.
    for i in [0, 8] {
        let wrong = refused_otherwise(&prepared[i], |r| r.elements[1] = "p0009999".to_owned());
        assert!(rule(&wrong).is_none(), "{}", prepared[i].name);
    }
    // Within 1e-7 mm of the bounds, on the arc of radius 5: 1e-6 degrees short of a whole
    // turn, 8.7e-8 mm, and 1e-6 degrees of sweep left, each still the note's.
    for (i, by) in [
        (5, ExtendBy::Angle(269.999999)),
        (4, ExtendBy::Angle(-89.999999)),
    ] {
        let Edit::Extend { curve, end, .. } = &prepared[i].edit else {
            panic!("{}", prepared[i].name);
        };
        let near = Prepared {
            edit: Edit::Extend {
                curve: curve.clone(),
                end: *end,
                by,
            },
            ..prepared[i].clone()
        };
        assert!(rule(&near).is_some(), "{} by {by:?}", prepared[i].name);
    }
    // Just outside: 1e-5 degrees short of a whole turn, 8.7e-7 mm, and 1e-5 degrees of sweep
    // left: neither is the note's.
    for (i, by) in [
        (5, ExtendBy::Angle(269.99999)),
        (4, ExtendBy::Angle(-89.99999)),
    ] {
        let Edit::Extend { curve, end, .. } = &prepared[i].edit else {
            panic!("{}", prepared[i].name);
        };
        let outside = Prepared {
            edit: Edit::Extend {
                curve: curve.clone(),
                end: *end,
                by,
            },
            ..prepared[i].clone()
        };
        assert!(rule(&outside).is_none(), "{} by {by:?}", prepared[i].name);
    }
    // The increment: by 1, not 0; a turn of 1e-6 degrees on a radius of 1, 1.7e-8 mm, more
    // than the 1e-9 the note's "too small" is; by -60 degrees, which leaves a 30 degree arc;
    // by 200, a 290 degree one. Each refusal then isn't the note's.
    for (i, by) in [
        (1, ExtendBy::Length(1.0)),
        (7, ExtendBy::Angle(1e-6)),
        (4, ExtendBy::Angle(-60.0)),
        (5, ExtendBy::Angle(200.0)),
    ] {
        let Edit::Extend { curve, end, .. } = &prepared[i].edit else {
            panic!("{}", prepared[i].name);
        };
        let wrong = Prepared {
            edit: Edit::Extend {
                curve: curve.clone(),
                end: *end,
                by,
            },
            ..prepared[i].clone()
        };
        assert!(rule(&wrong).is_none(), "{} by {by:?}", prepared[i].name);
    }
}

#[test]
fn an_extend_excused_only_where_freecads_result_is_the_notes() {
    let (_, prepared, theirs) = both(&[
        "extend_held_end",
        "extend_probe_line_by_0",
        "extend_arc_turn_too_small",
        "extend_free_line_flipped",
        "extend_free_line_to_nothing",
        "extend_collapses_neighbour",
        "extend_arc_collapses_neighbour",
    ]);
    // The flipped line's and the line taken to nothing's refusals asked by -5, a target the
    // request leaves 5 mm long: so a drag's result, not the request's own target, is what's
    // refused (#se-refuse-a-result-of-size-1e), and FreeCAD's result decides.
    let by_minus_5 = |p: &Prepared| {
        let Edit::Extend { curve, end, .. } = &p.edit else {
            panic!("not an extend");
        };
        Prepared {
            edit: Edit::Extend {
                curve: curve.clone(),
                end: *end,
                by: ExtendBy::Length(-5.0),
            },
            ..p.clone()
        }
    };
    let (flipped, to_nothing) = (by_minus_5(&prepared[3]), by_minus_5(&prepared[4]));
    agrees(&verdict(&flipped, theirs[3].as_ref()));
    agrees(&verdict(&to_nothing, theirs[4].as_ref()));
    // "Nothing moved" and "leaves the sketch as it was" hold of the whole sketch: FreeCAD's
    // line start, not the extended end, moved 1e-6 mm, and each is a difference.
    for i in [0, 1, 4, 5] {
        let p = if i == 4 { &to_nothing } else { &prepared[i] };
        let moved = doctored(&theirs[i], |fc| {
            let curve = match &p.edit {
                Edit::Extend { curve, .. } => curve.clone(),
                _ => unreachable!(),
            };
            let g = edited_geometry(p, fc, &curve);
            g.points.get_mut("1").unwrap()[0] += 1e-6;
        });
        reported(&verdict(p, Some(&moved)), &p.name);
    }
    // The arc's turn too small, its radius changed by FreeCAD.
    let p = &prepared[2];
    let grown = doctored(&theirs[2], |fc| {
        *edited_geometry(p, fc, "a0000004").radius.as_mut().unwrap() += 1e-6;
    });
    reported(&verdict(p, Some(&grown)), &p.name);
    // The arc's turn too small, with its centre moved by FreeCAD.
    let p = &prepared[2];
    let moved = doctored(&theirs[2], |fc| {
        edited_geometry(p, fc, "a0000004")
            .points
            .get_mut("3")
            .unwrap()[1] += 1e-6;
    });
    reported(&verdict(p, Some(&moved)), &p.name);
    // A sound target, FreeCAD's line left 1e-8 mm long (the note's), or 1e-6 (not).
    for (left, excused) in [(1e-8, true), (1e-6, false)] {
        let made = doctored(&theirs[4], |fc| {
            let line = edited_geometry(&to_nothing, fc, "n0000003");
            let start = line.points["1"];
            *line.points.get_mut("2").unwrap() = [start[0] + left, start[1]];
        });
        let v = verdict(&to_nothing, Some(&made));
        assert_eq!(v.how.is_empty(), excused, "{left} mm: {v:?}");
    }
    // A line FreeCAD left running the same way, 5 mm long, where the note's is flipped.
    let p = &flipped;
    let same_way = doctored(&theirs[3], |fc| {
        *edited_geometry(p, fc, "n0000003")
            .points
            .get_mut("2")
            .unwrap() = [5.0, 0.0];
    });
    reported(&verdict(p, Some(&same_way)), &p.name);
    // A frame that can't be built: FreeCAD's drag leaving B 1e-6 mm long is no collapse (and
    // moved the sketch), where B 1e-8 mm long is the note's.
    let p = &prepared[5];
    for (left, excused) in [(1e-6, false), (1e-8, true)] {
        let made = doctored(&theirs[5], |fc| {
            let b = edited_geometry(p, fc, "n0000005");
            let start = b.points["1"];
            *b.points.get_mut("2").unwrap() = [start[0] + left, start[1]];
        });
        let v = verdict(p, Some(&made));
        assert_eq!(v.how.is_empty(), excused, "B {left} mm long: {v:?}");
    }
    // A gated arc's extend at a shared end names the shared point; one that doesn't isn't
    // the note's. FreeCAD 1.1.3's solve there collapses the line in some runs and not in
    // others, so its result is given the line as drawn, no curve 1e-7 mm or less, and only
    // the refusal decides.
    let p = &prepared[6];
    let sound = doctored(&theirs[6], |fc| {
        let i = p
            .model
            .elements
            .iter()
            .position(|e| e == "n0000006")
            .unwrap();
        let id = fc.ids_before[i];
        let line = fc.geometry.iter_mut().find(|g| g.id == id).unwrap();
        *line.points.get_mut("1").unwrap() = [0.0, 5.0];
        *line.points.get_mut("2").unwrap() = [-5.0, 0.0];
    });
    agrees(&verdict(p, Some(&sound)));
    let wrong = refused_otherwise(p, |r| r.elements.retain(|e| e != "p0000003"));
    reported(&verdict(&wrong, Some(&sound)), &p.name);
    // Nor one naming the shared point but not the neighbour that shares it.
    let wrong = refused_otherwise(p, |r| r.elements.retain(|e| e != "n0000006"));
    reported(&verdict(&wrong, Some(&sound)), &p.name);
}

#[test]
fn a_request_whose_own_target_flips_the_line_is_refused_before_the_drag() {
    // The probe's line, 10 long and held so, its end by -15: the request's own target flips
    // it, so Silico refuses it before any drag (#se-refuse-a-result-of-size-1e,
    // #se-an-increment-whose-target-is-1e, Worker 1's #270), where FreeCAD drags toward it and
    // keeps what the constraints leave, unflipped.
    let (_, prepared, theirs) = both(&["extend_probe_line_end_by_minus_15"]);
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    // FreeCAD's line slid to (-15, 0)-(-5, 0), unflipped.
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("FreeCAD didn't make the edit: {:?}", theirs[0]);
    };
    let mut fc = fc.clone();
    let line = edited_geometry(&prepared[0], &mut fc, "n0000003");
    for (pos, want) in [("1", [-15.0, 0.0]), ("2", [-5.0, 0.0])] {
        let at = line.points[pos];
        assert!(
            libm::hypot(at[0] - want[0], at[1] - want[1]) <= 1e-8,
            "{pos}: {at:?}"
        );
    }
    assert!(
        v.excused[0].starts_with("an extend whose own target leaves the line"),
        "{v:?}"
    );
    // The same refusal of an increment of -5, whose target leaves 5 mm: not the note's.
    let Edit::Extend { curve, end, .. } = &prepared[0].edit else {
        panic!("not an extend");
    };
    let wrong = Prepared {
        edit: Edit::Extend {
            curve: curve.clone(),
            end: *end,
            by: ExtendBy::Length(-5.0),
        },
        ..prepared[0].clone()
    };
    reported(&verdict(&wrong, theirs[0].as_ref()), "by -5");
}

/// FreeCAD's reported value of the constraint named `name` (`s_` and the Silico ID).
fn fc_value(theirs: &Option<Theirs>, name: &str) -> f64 {
    let Some(Theirs::Edited(fc)) = theirs else {
        panic!("FreeCAD didn't make the edit: {theirs:?}");
    };
    fc.constraints
        .iter()
        .find(|c| c.name == format!("s_{name}"))
        .unwrap_or_else(|| panic!("no {name}: {:?}", fc.constraints))
        .value
}

#[test]
fn a_drag_a_reference_reaches_is_compared_in_full_freecads_reference_left_out() {
    // extend_line_with_reference_length: the line (0, 0)-(10, 0), horizontal, its reference
    // length 10, its end extended by 4. FreeCAD 1.1.3 solves for a reference's value, which
    // pulls its drag elsewhere; the harness leaves FreeCAD's reference out of its solves, as
    // FreeCAD main and Silico do (#se-references-left-out), so both drags end at (14, 0), and
    // the reference measures 14 on both sides: compared in full, nothing excused.
    let (cases, prepared, theirs) = both(&["extend_line_with_reference_length"]);
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert!(v.excused.is_empty(), "{v:?}");
    assert!((fc_value(&theirs[0], "k0000005") - 14.0).abs() <= 1e-9);
    // FreeCAD's reference measured otherwise: reported.
    let off = doctored(&theirs[0], |fc| {
        let r = fc
            .constraints
            .iter_mut()
            .find(|c| c.name == "s_k0000005")
            .unwrap();
        r.value = 14.5;
    });
    let v = verdict(&prepared[0], Some(&off));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("reference k0000005 measures 14")),
        "{v:?}"
    );
    // Silico's result without the horizontal: reported.
    let p = changed(&cases[0], &prepared[0], |s| {
        s.constraints.retain(|c| c.id != id("k0000004"));
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how
            .iter()
            .any(|h| h == "FreeCAD has Horizontal(n0000003) (from k0000004), Silico hasn't"),
        "{v:?}"
    );
    // The dragged end elsewhere: Silico's end off the request's target, and off FreeCAD's
    // drag, before the solve and after it, each reported.
    let p = changed(&cases[0], &prepared[0], |s| {
        let end = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000002"))
            .unwrap();
        end.x = silico_core::document::Coordinate::new(14.5).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert_eq!(
        v.how,
        [
            "after the edit, before the solve, Silico's p0000002, the line's moving end, is at [14.5, 0.0], not the request's target [14.0, 0.0] exactly (docs/ports/sketch-edit.md#se-extend-built)",
            "after the edit, before the solve, Silico's point p0000002 is at [14.5, 0.0], FreeCAD's n0000003's end at [14.0, 0.0]",
            "reference k0000005 measures 14.5, FreeCAD's 14",
            "after the solve, Silico's point p0000002, which the drag moved, is at [14.5, 0.0], FreeCAD's at [14.0, 0.0], farther apart than the drag's band (5e-7 mm)",
        ],
        "{v:?}"
    );
    // The lone point, which nothing joins to the line, elsewhere: reported before the solve
    // and after it.
    let p = changed(&cases[0], &prepared[0], |s| {
        let lone = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000006"))
            .unwrap();
        lone.x = silico_core::document::Coordinate::new(21.0).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert_eq!(
        v.how,
        [
            "after the edit, before the solve, Silico's point p0000006 is at [21.0, 20.0], FreeCAD's p0000006's start at [20.0, 20.0]",
            "after the solve, Silico's point p0000006, which the drag moved, is at [21.0, 20.0], FreeCAD's at [20.0, 20.0], farther apart than the drag's band (5e-7 mm)",
        ],
        "{v:?}"
    );
}

#[test]
fn a_reference_an_edit_carries_is_measured_from_freecads_geometry_not_its_stored_value() {
    // A line (1, 2)-(7, 10) whose reference length is stored as 7, split at (4, 6): FreeCAD's
    // split carries the reference to the distance between the line's far ends, sqrt(6² + 8²)
    // = 10 mm by hand (where its x part is 6 and the far end's distance from the origin
    // 12.21). The harness reports it measured, 10, not the 7 stored, as FreeCAD main and
    // Silico evaluate a reference (#se-references-left-out).
    let split = case_of(
        "split_a_line_with_a_reference_length",
        r#""points": [{"id": "p0000001", "x": 1, "y": 2, "construction": false}, {"id": "p0000002", "x": 7, "y": 10, "construction": false}],
        "lines": [{"id": "n0000003", "from": "p0000001", "to": "p0000002", "construction": false}], "circles": [], "arcs": [],
        "constraints": [{"id": "k0000004", "type": "length", "line": "n0000003", "value": 7, "driving": false}]"#,
        Edit::Split {
            curve: "n0000003".to_owned(),
            at: vec![[4.0, 6.0]],
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&split, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let r = fc
        .constraints
        .iter()
        .find(|c| c.name == "s_k0000004")
        .unwrap();
    assert!(
        r.kind == "Distance"
            && !r.driving
            && r.refs.len() == 2
            && r.refs.iter().all(|[_, pos]| *pos != 0)
            && (r.value - 10.0).abs() <= 1e-9,
        "{r:?}"
    );
}

#[test]
fn a_reference_another_kind_than_the_harness_measures_is_the_harnesss_failure() {
    // The harness measures a reference as FreeCAD main and Silico evaluate one, from the solved
    // geometry: a distance or its x or y part, the only kinds the sketch-edit cases make. A reference radius is no
    // value it can give, so FreeCAD's side is the harness's own failure, never a value taken
    // from 1.1.3's solve of it.
    let case = case_of(
        "extend_line_beside_a_reference_radius",
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 10, "y": 0, "construction": false}, {"id": "p0000004", "x": 20, "y": 20, "construction": false}],
        "lines": [{"id": "n0000003", "from": "p0000001", "to": "p0000002", "construction": false}], "circles": [{"id": "c0000005", "center": "p0000004", "radius": 3, "construction": false}], "arcs": [],
        "constraints": [{"id": "k0000006", "type": "radius", "curve": "c0000005", "value": 3, "driving": false}]"#,
        Edit::Extend {
            curve: "n0000003".to_owned(),
            end: sketch_edit::ExtendEnd::End,
            by: ExtendBy::Length(4.0),
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Some(Theirs::Harness(why)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!(why.contains("isn't one the harness measures"), "{why}");
    let v = verdict(&prepared[0], theirs[0].as_ref());
    assert!(v.problem && !v.how.is_empty(), "{v:?}");
}

#[test]
fn a_reference_that_doesnt_reach_the_line_leaves_its_drag_compared_in_full() {
    // extend_line_beside_a_reference: the reference length is on another line, joined to
    // the extended one by nothing; the drag is compared as any, its end before the solve.
    let (cases, prepared, theirs) = both(&["extend_line_beside_a_reference"]);
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert!(v.excused.is_empty(), "{v:?}");
    let p = changed(&cases[0], &prepared[0], |s| {
        let end = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000002"))
            .unwrap();
        end.x = silico_core::document::Coordinate::new(14.5).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the edit, before the solve, Silico's p0000002, the line's moving end, is at [14.5, 0.0], not the request's target"
        )),
        "{v:?}"
    );
}

#[test]
fn a_reference_reaching_the_line_through_a_shared_point_is_compared_in_full() {
    // extend_line_joined_to_a_reference: the reference length is on a line that shares the
    // extended one's start. FreeCAD's reference left out of its drag, as Silico's is: the two
    // agree, compared in full, nothing excused.
    let (_, prepared, theirs) = both(&["extend_line_joined_to_a_reference"]);
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert!(v.excused.is_empty(), "{v:?}");
}

#[test]
fn a_shared_arc_ends_places_are_checked_where_both_settle_them() {
    // The note's arc-order probe (#se-a-line-s-end-goes-through): the arc's end, which the line
    // shares, turned 30 degrees on. Silico's shared point is compared with FreeCAD's arc end before
    // the solve, and FreeCAD's line end, which its setRange leaves, with where the case drew it.
    let (cases, prepared, theirs) = both(&["extend_arc_order_probe"]);
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    // Silico's shared point elsewhere: reported.
    let p = changed(&cases[0], &prepared[0], |s| {
        let end = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000003"))
            .unwrap();
        end.x = silico_core::document::Coordinate::new(-6.0).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h
            .starts_with("after the edit, before the solve, Silico's point p0000003 is at [-6.0,")),
        "{v:?}"
    );
    // The line's far end, which neither solve moves, elsewhere: reported after the solve.
    let p = changed(&cases[0], &prepared[0], |s| {
        let end = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000005"))
            .unwrap();
        end.x = silico_core::document::Coordinate::new(-11.0).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the solve, Silico's point p0000005, which neither solve moved, is at [-11.0, 10.0]"
        )),
        "{v:?}"
    );
    // FreeCAD's solve failing there (-1): it solved in 10 of 10 runs, so not a case that
    // varies (only extend_32_115 is), and a difference.
    let v = verdict(
        &prepared[0],
        Some(&doctored(&theirs[0], |fc| fc.after.code = -1)),
    );
    assert!(!v.how.is_empty(), "{v:?}");
    assert!(
        !v.excused
            .iter()
            .any(|e| e.starts_with("harness limit: FreeCAD 1.1.3's solve after setRange")),
        "{v:?}"
    );
    // But only the failure: a conflict FreeCAD finds (-3), or its degrees of freedom
    // otherwise, each found before FreeCAD solves, is reported.
    let changes: [(&str, Doctor); 3] = [
        ("a conflict's code alone", |fc| fc.after.code = -3),
        ("a conflict", |fc| {
            fc.after.code = -3;
            fc.after.conflicting = vec![1];
        }),
        ("another dof", |fc| {
            fc.after.code = -1;
            fc.after.dof += 1;
        }),
    ];
    for (what, change) in changes {
        let v = verdict(&prepared[0], Some(&doctored(&theirs[0], change)));
        assert!(!v.how.is_empty(), "{what}: {v:?}");
    }
    // Nor where Silico's solve failed too: then FreeCAD's failure is no harness limit's.
    let SilicoSide::Edited(edited) = &prepared[0].silico else {
        panic!("Silico didn't extend it: {:?}", prepared[0].silico);
    };
    let mut edited = edited.clone();
    edited.ours.outcome = Err(silico_core::Error::new(
        silico_core::ErrorCode::SolveFailed,
        "doctored",
    ));
    let both_failed = Prepared {
        silico: SilicoSide::Edited(edited),
        ..prepared[0].clone()
    };
    let v = verdict(
        &both_failed,
        Some(&doctored(&theirs[0], |fc| fc.after.code = -1)),
    );
    assert!(
        !v.excused
            .iter()
            .any(|e| e.starts_with("harness limit: FreeCAD 1.1.3's solve after setRange")),
        "{v:?}"
    );
    // FreeCAD's line end moved by its edit: not what setRange does, reported.
    let moved = doctored(&theirs[0], |fc| {
        edited_geometry(&prepared[0], fc, "n0000006")
            .points
            .get_mut("1")
            .unwrap()[0] += 1e-3;
    });
    let v = verdict(&prepared[0], Some(&moved));
    assert!(
        v.how
            .iter()
            .any(|h| h.contains("not where the case drew it")),
        "{v:?}"
    );
}

#[test]
fn freecads_failed_solve_is_excused_only_at_a_shared_arc_end() {
    // extend_arc_end_by_30 shares no end: FreeCAD's solve failing there is a difference.
    let (_, prepared, theirs) = both(&["extend_arc_end_by_30"]);
    let failed = doctored(&theirs[0], |fc| fc.after.code = -1);
    reported(
        &verdict(&prepared[0], Some(&failed)),
        "extend_arc_end_by_30",
    );
}

#[test]
fn an_extended_arc_moved_elsewhere_by_silico_is_reported() {
    // extend_arc_end_by_30: the end turned to 120 degrees, (-2.5, 4.330127); Silico's result
    // with it at 125 instead is reported before and after the solve.
    let (cases, prepared, theirs) = both(&["extend_arc_end_by_30"]);
    agrees(&verdict(&prepared[0], theirs[0].as_ref()));
    let p = changed(&cases[0], &prepared[0], |s| {
        let a = 125f64.to_radians();
        let end = s
            .points
            .iter_mut()
            .find(|p| p.id == id("p0000003"))
            .unwrap();
        end.x = silico_core::document::Coordinate::new(5.0 * libm::cos(a)).unwrap();
        end.y = silico_core::document::Coordinate::new(5.0 * libm::sin(a)).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the edit, before the solve, Silico's point p0000003 is at [-2.867882182, 4.095760221], FreeCAD's a0000004's end at [-2.5, 4.330127019]"
        )),
        "{v:?}"
    );
}

#[test]
fn a_shared_arc_end_excuses_only_what_follows_from_it() {
    // extend_arc_start_with_tangent: the arc a0000006's start, p0000001, is the line
    // n0000003's end too. Excused by its pattern (#se-a-line-s-end-goes-through): the line's end
    // moving before the solve, and places after it that a solve moved.
    let (cases, prepared, theirs) = both(&["extend_arc_start_with_tangent"]);
    let v = verdict(&prepared[0], theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.modulo.iter().any(|c| c == "se-a-line-s-end-goes-through"),
        "{v:?}"
    );
    assert!(
        v.excused
            .iter()
            .any(|e| e.contains("#se-a-line-s-end-goes-through")),
        "{v:?}"
    );
    // Silico's result without the line's horizontal: another difference, reported.
    let p = changed(&cases[0], &prepared[0], |s| {
        s.constraints.retain(|c| c.id != id("k0000008"));
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how
            .iter()
            .any(|h| h == "FreeCAD has Horizontal(n0000003) (from k0000008), Silico hasn't"),
        "{v:?}"
    );
    // And the arc's own end put elsewhere: reported before the solve.
    let p = changed(&cases[0], &prepared[0], |s| {
        let end = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000005"))
            .unwrap();
        end.x = silico_core::document::Coordinate::new(4.0).unwrap();
    });
    let v = verdict(&p, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the edit, before the solve, Silico's point p0000005 is at [4.0, 3.0]"
        )),
        "{v:?}"
    );
}

#[test]
fn a_whole_turn_is_excused_only_where_freecads_range_wraps() {
    // extend_arc: its arc a0000004 extended at its end by 270 and by 300 degrees, a whole
    // turn and past one, which Silico refuses (#se-an-arc-swept-a-whole-turn). FreeCAD's range
    // wraps (#se-extend-unchecked): its arc after the edit sweeps the sweep plus the turn, less a
    // whole turn, about the same centre with the same radius.
    let (_, prepared, theirs) = both(&["extend_arc_whole_turn", "extend_arc_past_a_whole_turn"]);
    for (p, fc) in prepared.iter().zip(&theirs) {
        assert_eq!(rule(p), Some(Rule::ExtendWholeTurn), "{}", p.name);
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert_eq!(v.excused.len(), 1, "{}: {v:?}", p.name);
        // FreeCAD's arc otherwise: its end 10 degrees on from the wrap, its centre moved, its
        // radius another: each a difference.
        let changes: [(&str, CaseDoctor); 4] = [
            (
                "the whole arc turned, its start, not extended, with it",
                |p, fc| {
                    let arc = edited_geometry(p, fc, "a0000004");
                    let c = arc.points["3"];
                    let (sin, cos) = (libm::sin(1e-6), libm::cos(1e-6));
                    for k in ["1", "2"] {
                        let q = arc.points.get_mut(k).unwrap();
                        let (dx, dy) = (q[0] - c[0], q[1] - c[1]);
                        *q = [c[0] + dx * cos - dy * sin, c[1] + dx * sin + dy * cos];
                    }
                },
            ),
            ("its end 10 degrees on", |p, fc| {
                let arc = edited_geometry(p, fc, "a0000004");
                let c = arc.points["3"];
                let e = arc.points.get_mut("2").unwrap();
                let (dx, dy) = (e[0] - c[0], e[1] - c[1]);
                let (sin, cos) = (libm::sin(10f64.to_radians()), libm::cos(10f64.to_radians()));
                *e = [c[0] + dx * cos - dy * sin, c[1] + dx * sin + dy * cos];
            }),
            ("its centre moved", |p, fc| {
                let arc = edited_geometry(p, fc, "a0000004");
                for q in arc.points.values_mut() {
                    q[0] += 1e-6;
                }
            }),
            ("its radius another", |p, fc| {
                let arc = edited_geometry(p, fc, "a0000004");
                arc.radius = arc.radius.map(|r| r + 1e-6);
            }),
        ];
        for (what, change) in changes {
            let made = doctored(fc, |fc| change(p, fc));
            refused_against_freecads_edit(&verdict(p, Some(&made)), what);
        }
        // FreeCAD refusing it: the note gives it the edit, so a difference.
        let v = verdict(p, Some(&Theirs::Failed("refused by hand".to_owned())));
        assert!(!v.refused && v.excused.is_empty(), "{v:?}");
        assert!(
            v.how[0].starts_with("both refused, but the note has FreeCAD make the edit"),
            "{v}"
        );
    }
}

#[test]
fn a_failed_solve_at_a_shared_arc_end_is_excused_only_where_freecad_varies() {
    // `sketch-extend-sweep --seed 32 --count 500`'s case 115: the arc a0000018's start,
    // p0000013, is the line n0000014's end too. FreeCAD 1.1.3's solve after setRange failed in
    // 5 of 10 runs (#se-a-line-s-end-goes-through). Its failure (-1), its geometry where setRange
    // left it: a harness limit, excused, and the points neither solve moved still compared after
    // it.
    let mut cases = silico_oracle::generate::sketch_extend_cases(32, 500).unwrap();
    let case = cases.swap_remove(115);
    assert_eq!(case.name, "extend_32_115");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let p = &prepared[0];
    let failed = Some(doctored(&theirs[0], |fc| {
        fc.after.code = -1;
        fc.geometry = fc.edited.clone();
    }));
    let v = verdict(p, failed.as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.starts_with("harness limit: FreeCAD 1.1.3's solve after setRange")),
        "{v:?}"
    );
    // The free line n0000027's start moved 1 mm in Silico's result: no solve moves it, so
    // it's reported after the solve, FreeCAD's failed one included.
    let p = changed(&case, p, |s| {
        let start = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000025"))
            .unwrap();
        start.x = silico_core::document::Coordinate::new(-21.777).unwrap();
    });
    let v = verdict(&p, failed.as_ref());
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the solve, Silico's point p0000025, which neither solve moved, is at [-21.777, -9.332]"
        )),
        "{v:?}"
    );
}

#[test]
fn freecad_refusing_an_extend_the_note_has_it_make_is_a_difference() {
    // Every extend of the case file Silico refuses: FreeCAD 1.1.3 makes each, reporting
    // success (#se-extend-unchecked, #se-an-increment-of-0-since-it to
    // #se-a-line-s-end-that-stays), but for a kind 1.1 refuses
    // (#se-other-kinds-and-the-mid-position) and an arc turned to no sweep, which OCCT raises
    // (#se-extend-unchecked), so its refusal of one isn't the note's; those two agree only with its
    // raising.
    let names = [
        "extend_probe_line_by_0",
        "extend_arc_by_0",
        "extend_arc_turn_too_small",
        "extend_held_end",
        "extend_collapses_neighbour",
        "extend_arc_collapses_neighbour",
        "extend_free_line_flipped",
        "extend_free_line_to_nothing",
        "extend_probe_line_end_by_minus_15",
        "extend_arc_to_nothing",
        "extend_arc_inverted",
        "extend_arc_whole_turn",
        "extend_arc_past_a_whole_turn",
        "extend_circle",
        "extend_point",
    ];
    let (_, prepared, theirs) = both(&names);
    let (_, _, made) = both(&["extend_arc_end_by_30"]);
    let made = made.into_iter().next().flatten();
    assert!(matches!(made, Some(Theirs::Edited(_))), "{made:?}");
    let mut seen = std::collections::BTreeSet::new();
    for (p, fc) in prepared.iter().zip(&theirs) {
        let Some(r) = rule(p) else {
            panic!("{}: not a rule's refusal: {:?}", p.name, p.silico);
        };
        agrees(&verdict(p, fc.as_ref()));
        seen.insert(format!("{r:?}"));
        let refused = verdict(p, Some(&Theirs::Failed("refused by hand".to_owned())));
        if matches!(r, Rule::ExtendKind | Rule::ExtendArcToNothing) {
            assert!(
                matches!(r.pinned(), Some(sketch_edit::Pinned::Raises(_))),
                "{}",
                p.name
            );
            // Raising with another text than the note's: a difference.
            assert!(
                !refused.refused && refused.how.len() == 1,
                "{}: {refused:?}",
                p.name
            );
            // Its hanging instead: a difference.
            assert!(
                !verdict(
                    p,
                    Some(&Theirs::Lost(
                        "FreeCAD took longer than 60 s building it".to_owned()
                    ))
                )
                .how
                .is_empty(),
                "{}",
                p.name
            );
            // Its making the edit instead (another case's edit, extend_arc_end_by_30's,
            // standing in): a difference, never excused.
            let v = verdict(p, made.as_ref());
            assert!(!v.refused && v.excused.is_empty(), "{}: {v:?}", p.name);
            assert_eq!(v.how.len(), 1, "{}: {v}", p.name);
            assert!(
                v.how[0].starts_with("Silico refused (")
                    && v.how[0].contains("; FreeCAD made the edit ("),
                "{}: {v}",
                p.name
            );
        } else if matches!(
            r,
            Rule::ExtendFrame | Rule::ExtendShortOrFlipped | Rule::ExtendGated
        ) {
            // Its drag failing as FreeCAD's `extend` raises it: the note's other outcome.
            assert_eq!(
                r.pinned(),
                Some(sketch_edit::Pinned::EditsOrDragFails),
                "{}",
                p.name
            );
            let drag = Theirs::Failed(
                "Not able to extend geometry with id : (0) for increment (-15) and point position (2)"
                    .to_owned(),
            );
            let v = verdict(p, Some(&drag));
            // A line's drag; an arc's extend never drags (#se-extend-lines), so its raising so
            // differs.
            let line = !p.name.contains("arc");
            assert_eq!(v.refused && v.how.is_empty(), line, "{}: {v:?}", p.name);
            // Nudged runs that raise refuse as Silico does, and 1 in 5 settle a line's; one that
            // makes the edit, excused, isn't Silico's answer, but where Silico's own drag can't
            // be built and FreeCAD's leaves the sketch as it was, its drag failing unsaid.
            let made = fc.clone().unwrap();
            let failed = r == Rule::ExtendFrame
                && verdict(p, Some(&made))
                    .excused
                    .iter()
                    .any(|e| e.contains("FreeCAD 1.1.3's drag fails, leaves the sketch as it was"));
            let why = settled(p, &vec![made.clone(); 2]);
            assert_eq!(why.is_some(), failed, "{}: {why:?}", p.name);
            let raising = |times: usize| {
                let mut runs = vec![drag.clone(); times];
                runs.resize(60, made.clone());
                settled(p, &runs)
            };
            let why = raising(11);
            assert_eq!(why.is_some(), failed, "{}: {why:?}", p.name);
            let why = raising(12);
            assert_eq!(why.is_some(), line, "{}: {why:?}", p.name);
            let gives = format!(
                "{} of its 60 nudged runs give Silico's answer",
                if failed { 60 } else { 12 }
            );
            assert!(why.is_none_or(|why| why.contains(&gives)), "{}", p.name);
            assert!(
                !refused.refused && refused.how.len() == 1,
                "{}: {refused:?}",
                p.name
            );
            assert!(
                refused.how[0]
                    .starts_with("both refused, but the note has FreeCAD make the edit, or raise"),
                "{}: {refused}",
                p.name
            );
        } else {
            assert_eq!(r.pinned(), Some(sketch_edit::Pinned::Edits), "{}", p.name);
            assert!(
                !refused.refused && refused.excused.is_empty(),
                "{}: {refused:?}",
                p.name
            );
            assert_eq!(refused.how.len(), 1, "{}: {refused}", p.name);
            assert!(
                refused.how[0].starts_with("both refused, but the note has FreeCAD make the edit"),
                "{}: {refused}",
                p.name
            );
        }
    }
    // Every extend rule is among them.
    for want in [
        "ExtendKind",
        "ExtendArcToNothing",
        "ExtendZero",
        "ExtendTurnTooSmall",
        "ExtendHeld",
        "ExtendFrame",
        "ExtendShortOrFlipped",
        "ExtendGated",
        "ExtendWholeTurn",
    ] {
        assert!(seen.contains(want), "{want} not seen: {seen:?}");
    }
}

#[test]
fn an_extend_whose_solve_fails_from_the_written_end_is_refused_and_excused_where_freecads_solves() {
    // `sketch-extend-sweep --seed 43 --count 500`'s case 212: the arc a0000020's start, which
    // the line n0000016 shares and holds tangent and parallel to the horizontal n0000005,
    // turned 130.869 degrees on. Silico's solve fails from the written end
    // (#se-an-arc-swept-a-whole-turn), which refuses the extend; FreeCAD's solve succeeds, at a
    // different place each run (KNOWN). A hand-built sketch of the kind (an arc's start a line
    // shares, held tangent there and parallel to a fixed line, its centre held or free) solved at
    // every turn tried, 3 to 179 degrees, so the refusal is shown on the sweep's case.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(43, 500).unwrap();
    let case = sweep.swap_remove(212);
    assert_eq!(case.name, "extend_43_212");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::ExtendSolveFails), "{:?}", p.silico);
    let theirs = freecad_outcomes(&prepared).unwrap();
    // FreeCAD's solve succeeding: excused; failing, or its edit raising: a difference.
    let solved = doctored(&theirs[0], |fc| fc.after.code = 0);
    let v = verdict(p, Some(&solved));
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
    let failed = doctored(&theirs[0], |fc| fc.after.code = -1);
    // FreeCAD's solve succeeding, but its arc's other end, the end a0000020's, turned instead
    // of its start: not the request, a difference.
    let wrong_end = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        let arc = edited_geometry(p, fc, "a0000020");
        let (start, end) = (arc.points["1"], arc.points["2"]);
        let drawn_start = p
            .sketch
            .points
            .iter()
            .find(|q| q.id == id("p0000015"))
            .unwrap();
        *arc.points.get_mut("1").unwrap() = [drawn_start.x.mm(), drawn_start.y.mm()];
        *arc.points.get_mut("2").unwrap() = [end[0] + (start[0] - drawn_start.x.mm()), end[1]];
    });
    // FreeCAD's arc turned as requested, but its centre moved, or its radius changed, by
    // 1e-6 (past the comparison's 1e-8): not the request, a difference.
    let moved_centre = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        edited_geometry(p, fc, "a0000020")
            .points
            .get_mut("3")
            .unwrap()[0] += 1e-6;
    });
    let changed_radius = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        let arc = edited_geometry(p, fc, "a0000020");
        arc.radius = arc.radius.map(|r| r + 1e-6);
    });
    // Its start turned as requested, but its end moved 1e-6 too: not the request.
    let end_moved = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        edited_geometry(p, fc, "a0000020")
            .points
            .get_mut("2")
            .unwrap()[0] += 1e-6;
    });
    for other in [
        failed,
        wrong_end,
        moved_centre,
        changed_radius,
        end_moved,
        Theirs::Failed("refused by hand".to_owned()),
    ] {
        let v = verdict(p, Some(&other));
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    }
    // The same refusal for the arc's end, p0000019, which no other curve shares: Silico's write
    // and FreeCAD's setRange start the two solves alike there (#se-a-line-s-end-goes-through),
    // so a solve Silico fails where FreeCAD's succeeds is no rule's, and a difference even with
    // FreeCAD's arc turned exactly as requested (its end on by the request's angle about the
    // drawn centre, its start where it was drawn); its start turned instead too.
    let mut at_end = p.clone();
    let Edit::Extend { end, by, .. } = &mut at_end.edit else {
        panic!("{:?}", at_end.edit)
    };
    *end = sketch_edit::ExtendEnd::End;
    let ExtendBy::Angle(degrees) = *by else {
        panic!("{by:?}")
    };
    let arc = p
        .sketch
        .arcs
        .iter()
        .find(|a| a.id == id("a0000020"))
        .unwrap();
    let place = |point: &ElementId| {
        let q = p.sketch.points.iter().find(|q| q.id == *point).unwrap();
        [q.x.mm(), q.y.mm()]
    };
    let (centre, start, end) = (place(&arc.center), place(&arc.start), place(&arc.end));
    let radius = libm::hypot(start[0] - centre[0], start[1] - centre[1]);
    let angle = libm::atan2(end[1] - centre[1], end[0] - centre[0]) + degrees.to_radians();
    let end_turned = doctored(&theirs[0], |fc| {
        fc.after.code = 0;
        let g = edited_geometry(&at_end, fc, "a0000020");
        *g.points.get_mut("1").unwrap() = start;
        *g.points.get_mut("2").unwrap() = [
            centre[0] + radius * libm::cos(angle),
            centre[1] + radius * libm::sin(angle),
        ];
        *g.points.get_mut("3").unwrap() = centre;
        g.radius = Some(radius);
    });
    assert_eq!(rule(&at_end), None, "{:?}", at_end.silico);
    let v = verdict(&at_end, Some(&end_turned));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    assert!(
        v.how
            .iter()
            .any(|h| h.contains("FreeCAD's solve gave 0") && h.contains("solve_failed")),
        "{v:?}"
    );
    // Its end turned as requested, but its start moved 1e-6 too: a difference.
    let Theirs::Edited(start_moved) = &end_turned else {
        unreachable!()
    };
    let mut start_moved = start_moved.clone();
    edited_geometry(&at_end, &mut start_moved, "a0000020")
        .points
        .get_mut("1")
        .unwrap()[1] += 1e-6;
    let v = verdict(&at_end, Some(&Theirs::Edited(start_moved)));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    let v = verdict(&at_end, Some(&solved));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
}

#[test]
fn an_arcs_shared_start_turned_a_few_degrees_is_written_at_the_turned_angle_and_solves() {
    // The arc a0000009 about (10, 5), radius 5, from (10, 0) (270 degrees), the end of the
    // line n0000003, which is held tangent there (tangent_at) and parallel to the fixed
    // horizontal n0000006. Its start turned back 3 degrees is written at 267 degrees,
    // (10 + 5 cos 267, 5 + 5 sin 267), by hand (9.738320218785281, 0.006852326227130945),
    // and the solve succeeds, taking it back to the arc's bottom, where the line is level.
    let s = sketch(
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 10, "y": 0, "construction": false}, {"id": "p0000004", "x": 0, "y": -5, "construction": false}, {"id": "p0000005", "x": 10, "y": -5, "construction": false}, {"id": "p0000007", "x": 10, "y": 5, "construction": false}, {"id": "p0000008", "x": 15, "y": 5, "construction": false}],
        "lines": [{"id": "n0000003", "from": "p0000001", "to": "p0000002", "construction": false}, {"id": "n0000006", "from": "p0000004", "to": "p0000005", "construction": false}],
        "circles": [], "arcs": [{"id": "a0000009", "center": "p0000007", "start": "p0000002", "end": "p0000008", "construction": false}],
        "constraints": [{"id": "k0000010", "type": "horizontal", "line": "n0000006"}, {"id": "k0000011", "type": "parallel", "a": "n0000003", "b": "n0000006"}, {"id": "k0000012", "type": "tangent_at", "a": "n0000003", "b": "a0000009", "at": "p0000002", "direction": "same"}, {"id": "k0000013", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 0, "driving": true}, {"id": "k0000014", "type": "distance_y", "a": "origin", "b": "p0000001", "value": 0, "driving": true}, {"id": "k0000015", "type": "distance_x", "a": "origin", "b": "p0000007", "value": 10, "driving": true}, {"id": "k0000016", "type": "distance_y", "a": "origin", "b": "p0000007", "value": 5, "driving": true}]"#,
    );
    let mut worker = SketchWorker::start().unwrap();
    let edit = Edit::Extend {
        curve: "a0000009".to_owned(),
        end: sketch_edit::ExtendEnd::Start,
        by: ExtendBy::Angle(3.0),
    };
    let edited = sketch_edit::silico_edit(&s, &edit, &mut worker)
        .unwrap()
        .unwrap();
    let start = edited
        .sketch
        .points
        .iter()
        .find(|q| q.id == id("p0000002"))
        .unwrap();
    let want = [9.738320218785281, 0.006852326227130945];
    assert!(
        (start.x.mm() - want[0]).abs() <= 1e-9 && (start.y.mm() - want[1]).abs() <= 1e-9,
        "({}, {})",
        start.x.mm(),
        start.y.mm()
    );
    let case = silico_oracle::sketch::SketchCase {
        name: "turned".into(),
        note: String::new(),
        sketch: edited.sketch.clone(),
    };
    let ours = silico_oracle::sketch::silico_solve(&case, &mut worker).unwrap();
    let solved = ours.outcome.unwrap().points[&id("p0000002")];
    assert!(
        (solved[0].mm() - 10.0).abs() <= 1e-9 && solved[1].mm().abs() <= 1e-9,
        "({}, {})",
        solved[0].mm(),
        solved[1].mm()
    );
}

#[test]
fn a_lines_drag_compares_the_points_it_moved_within_its_band_and_the_rest_exactly() {
    // `sketch-extend-sweep --seed 43 --count 500`'s case 425: the line n0000005's end
    // extended by 21.587 mm through the drag. FreeCAD's drag lands short of the target
    // otherwise each run, up to 1.6e-7 mm from Silico's (sketcher.md:51): within the band
    // (5e-7 mm) for the points the drag moved, the rest compared as ever.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(43, 500).unwrap();
    let case = sweep.swap_remove(425);
    assert_eq!(case.name, "extend_43_425");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    agrees(&verdict(p, theirs[0].as_ref()));
    // A line's extend whose solve failed is no ExtendSolveFails: that rule is an arc's,
    // whose end is written, not dragged (#se-an-arc-swept-a-whole-turn).
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let mut failed = s.clone();
    failed.ours.outcome = Err(silico_core::Error::new(
        silico_core::ErrorCode::SolveFailed,
        "doctored",
    ));
    let failed = Prepared {
        silico: SilicoSide::Edited(failed),
        ..p.clone()
    };
    assert_eq!(rule(&failed), None);
    // Compared as the edit it is, not as the arc rule's refusal.
    let v = verdict(&failed, theirs[0].as_ref());
    assert!(
        !v.how.is_empty() && !v.how.iter().any(|h| h.contains("extend's solve refused")),
        "{v}"
    );
    // FreeCAD's dragged end (n0000005's end, p0000002), which the harness writes at the
    // target as decision (3) writes Silico's (#se-extend-built), 1e-6 mm further short, before the
    // solve and after: past the band, reported both times.
    let short = doctored(&theirs[0], |fc| {
        let g = &mut edited_geometry(p, fc, "n0000005").points;
        g.get_mut("2").unwrap()[0] -= 1e-6;
        let id = fc.ids_before[p
            .model
            .elements
            .iter()
            .position(|e| e == "n0000005")
            .unwrap()];
        let solved = fc.geometry.iter_mut().find(|g| g.id == id).unwrap();
        solved.points.get_mut("2").unwrap()[0] -= 1e-6;
    });
    let v = verdict(p, Some(&short));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("after the edit, before the solve, Silico's point p0000002")),
        "{v}"
    );
    assert!(
        v.how.iter().any(
            |h| h.starts_with("after the solve, Silico's point p0000002, which the drag moved")
        ),
        "{v}"
    );
    // A circle the drag doesn't move (c0000033, joined to nothing it moves) its radius 2e-8
    // mm off in FreeCAD's: past the comparison's tolerance, reported.
    let off = doctored(&theirs[0], |fc| {
        let circle = edited_geometry(p, fc, "c0000033");
        circle.radius = circle.radius.map(|r| r + 2e-8);
    });
    let v = verdict(p, Some(&off));
    assert!(
        v.how.iter().any(
            |h| h.starts_with("after the edit, before the solve, Silico's c0000033 has radius")
        ),
        "{v}"
    );
    // A point the drag doesn't move (the upright line n0000020's start, p0000018, joined to
    // nothing) 2e-8 mm off in FreeCAD's: past the comparison's tolerance, reported.
    let off = doctored(&theirs[0], |fc| {
        edited_geometry(p, fc, "n0000020")
            .points
            .get_mut("1")
            .unwrap()[0] += 2e-8;
    });
    let v = verdict(p, Some(&off));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("after the edit, before the solve, Silico's point p0000018")),
        "{v}"
    );
}

#[test]
fn a_lines_drag_that_moves_a_circles_centre_compares_its_solved_radius_and_misses_none() {
    // The line n0000002 from (0, 0) to (10, 0), its end p0000003 the centre of the circle
    // c0000004, radius 2: the line's end extended 5 mm drags the circle's centre to (15, 0),
    // its radius 2 still. FreeCAD's solved radius 1e-6 mm off, past the drag's band, is
    // reported after the solve, and 2e-7 off, within it, isn't; so is the circle, or the
    // line's end, missing from FreeCAD's solve, or its end 1e-6 off across the line. The
    // circle c0000005 about p0000006 (20, 20), radius 1, which the drag doesn't move, is
    // compared exactly.
    let text = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "features": [{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000003", "x": 10, "y": 0, "construction": false}, {"id": "p0000006", "x": 20, "y": 20, "construction": false}], "lines": [{"id": "n0000002", "from": "p0000001", "to": "p0000003", "construction": false}], "circles": [{"id": "c0000004", "center": "p0000003", "radius": 2, "construction": false}, {"id": "c0000005", "center": "p0000006", "radius": 1, "construction": false}], "arcs": [], "constraints": []}]}"#;
    let document = Checked::new(read(text.as_bytes()).unwrap())
        .unwrap()
        .document()
        .clone();
    let case = EditCase {
        name: "extend_drags_a_circles_centre".to_owned(),
        note: String::new(),
        document,
        feature: 0,
        edit: Edit::Extend {
            curve: "n0000002".to_owned(),
            end: sketch_edit::ExtendEnd::End,
            by: ExtendBy::Length(5.0),
        },
    };
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico)
    };
    let centre = s
        .edited
        .sketch
        .points
        .iter()
        .find(|q| q.id == id("p0000003"))
        .unwrap();
    assert_eq!([centre.x.mm(), centre.y.mm()], [15.0, 0.0]);
    let theirs = freecad_outcomes(&prepared).unwrap();
    agrees(&verdict(p, theirs[0].as_ref()));
    let solved = |fc: &FreecadEdited, element: &str| {
        let i = p.model.elements.iter().position(|e| e == element).unwrap();
        fc.ids_before[i]
    };
    let off = doctored(&theirs[0], |fc| {
        let circle = solved(fc, "c0000004");
        let g = fc.geometry.iter_mut().find(|g| g.id == circle).unwrap();
        g.radius = g.radius.map(|r| r + 1e-6);
    });
    let v = verdict(p, Some(&off));
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the solve, Silico's c0000004, whose points the drag moved, has radius"
        )),
        "{v}"
    );
    let within = doctored(&theirs[0], |fc| {
        let circle = solved(fc, "c0000004");
        let g = fc.geometry.iter_mut().find(|g| g.id == circle).unwrap();
        g.radius = g.radius.map(|r| r + 2e-7);
    });
    agrees(&verdict(p, Some(&within)));
    let still = doctored(&theirs[0], |fc| {
        let circle = solved(fc, "c0000005");
        let g = fc.geometry.iter_mut().find(|g| g.id == circle).unwrap();
        g.radius = g.radius.map(|r| r + 1e-6);
    });
    let v = verdict(p, Some(&still));
    assert!(v.how.iter().any(|h| h.contains("c0000005")), "{v}");
    // The dragged end, the line's end and the circle's centre, 1e-6 off across the line in
    // FreeCAD's, before the solve and after.
    let across = doctored(&theirs[0], |fc| {
        let (line, circle) = (solved(fc, "n0000002"), solved(fc, "c0000004"));
        for g in fc.edited.iter_mut().chain(fc.geometry.iter_mut()) {
            if g.id == line {
                g.points.get_mut("2").unwrap()[1] += 1e-6;
            } else if g.id == circle {
                g.points.get_mut("3").unwrap()[1] += 1e-6;
            }
        }
    });
    // FreeCAD's dragged end exactly the band (5e-7) across the line, before the solve or
    // after it, and the undragged start p0000001 exactly 1e-8 across before it: within, so
    // agreeing.
    let edge = |change: fn(&mut FcGeometry, bool)| {
        doctored(&theirs[0], |fc| {
            let line = solved(fc, "n0000002");
            let circle = solved(fc, "c0000004");
            for g in &mut fc.edited {
                if g.id == line || g.id == circle {
                    change(g, false);
                }
            }
            for g in &mut fc.geometry {
                if g.id == line || g.id == circle {
                    change(g, true);
                }
            }
        })
    };
    let at_the_band = |after: bool| -> fn(&mut FcGeometry, bool) {
        if after {
            |g, solved| {
                if solved {
                    let k = if g.kind == "line" { "2" } else { "3" };
                    g.points.get_mut(k).unwrap()[1] = 5e-7;
                }
            }
        } else {
            |g, solved| {
                if !solved {
                    let k = if g.kind == "line" { "2" } else { "3" };
                    g.points.get_mut(k).unwrap()[1] = 5e-7;
                }
            }
        }
    };
    for after in [false, true] {
        agrees(&verdict(p, Some(&edge(at_the_band(after)))));
    }
    agrees(&verdict(
        p,
        Some(&edge(|g, solved| {
            if !solved && g.kind == "line" {
                g.points.get_mut("1").unwrap()[0] = 1e-8;
            }
        })),
    ));
    let v = verdict(p, Some(&across));
    for want in [
        "after the edit, before the solve, Silico's point p0000003 is at",
        "after the solve, Silico's point p0000003, which the drag moved, is at",
    ] {
        assert!(v.how.iter().any(|h| h.starts_with(want)), "{want}: {v}");
    }
    // FreeCAD's end, which its drag left where it stopped, written at the request's target
    // by the harness, as decision (3) writes Silico's (#se-extend-built), at each of its places
    // (the line's end and the circle's centre); 4e-7 off it before the solve, within the band,
    // agrees.
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!(fc.applied.iter().any(|c| c == "se-extend-built"), "{fc:?}");
    let (line, circle) = (solved(fc, "n0000002"), solved(fc, "c0000004"));
    for g in &fc.edited {
        if g.id == line {
            assert_eq!(g.points["2"], [15.0, 0.0]);
        } else if g.id == circle {
            assert_eq!(g.points["3"], [15.0, 0.0]);
        }
    }
    let near = doctored(&theirs[0], |fc| {
        for g in &mut fc.edited {
            if g.id == line {
                g.points.get_mut("2").unwrap()[0] += 4e-7;
            } else if g.id == circle {
                g.points.get_mut("3").unwrap()[0] += 4e-7;
            }
        }
    });
    agrees(&verdict(p, Some(&near)));
    // Silico's own end 1e-11 mm off the target, well inside any tolerance: reported.
    let off = changed(&case, p, |sketch| {
        let q = sketch
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000003"))
            .unwrap();
        q.x = silico_core::document::Coordinate::new(15.000_000_000_01).unwrap();
    });
    let v = verdict(&off, theirs[0].as_ref());
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the edit, before the solve, Silico's p0000003, the line's moving end, is at [15.00000000001, 0.0], not the request's target [15.0, 0.0] exactly"
        )),
        "{v}"
    );
    let no_circle = doctored(&theirs[0], |fc| {
        let circle = solved(fc, "c0000004");
        fc.geometry.retain(|g| g.id != circle);
    });
    let v = verdict(p, Some(&no_circle));
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the solve, Silico's c0000004, whose points the drag moved, has no radius"
        )),
        "{v}"
    );
    // The line and the circle both missing, p0000003 has no place in FreeCAD's solve.
    let no_end = doctored(&theirs[0], |fc| {
        let (line, circle) = (solved(fc, "n0000002"), solved(fc, "c0000004"));
        fc.geometry.retain(|g| g.id != line && g.id != circle);
    });
    let v = verdict(p, Some(&no_end));
    assert!(
        v.how.iter().any(|h| h.starts_with(
            "after the solve, Silico's point p0000003, which the drag moved, has no place"
        )),
        "{v}"
    );
}

#[test]
fn a_lines_drag_that_moves_an_arc_compares_its_radius_within_the_band() {
    // `sketch-extend-sweep --seed 45 --count 500`'s case 412: the drag moves the arc
    // a0000017's points, and FreeCAD's leaves its radius up to 3e-7 mm from Silico's
    // (sketcher.md:51): within the band, before the solve and after it. Its radius 1e-6 mm
    // off in FreeCAD's, past the band, is reported.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(45, 500).unwrap();
    let case = sweep.swap_remove(412);
    assert_eq!(case.name, "extend_45_412");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    agrees(&verdict(p, theirs[0].as_ref()));
    let off = doctored(&theirs[0], |fc| {
        let arc = edited_geometry(p, fc, "a0000017");
        arc.radius = arc.radius.map(|r| r + 1e-6);
    });
    let v = verdict(p, Some(&off));
    assert!(
        v.how.iter().any(
            |h| h.starts_with("after the edit, before the solve, Silico's a0000017 has radius")
        ),
        "{v}"
    );
}

#[test]
fn an_extends_band_and_tolerances_hold_at_their_edges_exactly() {
    // The line n0000002 from (-10, 0) to (-5, 0), its end p0000003 the centre of c0000004,
    // radius 1e-6; the lone point p0000005 at (0, 7). The end extended 5 mm lands at (0, 0)
    // exactly. Each difference below is exactly its tolerance in f64 (from 0, or 1e-6 less
    // 5e-7): within it, so agreeing.
    let case = case_of(
        "extend_to_the_origin",
        r#""points": [{"id": "p0000001", "x": -10, "y": 0, "construction": false}, {"id": "p0000003", "x": -5, "y": 0, "construction": false}, {"id": "p0000005", "x": 0, "y": 7, "construction": false}],
        "lines": [{"id": "n0000002", "from": "p0000001", "to": "p0000003", "construction": false}], "circles": [{"id": "c0000004", "center": "p0000003", "radius": 0.000001, "construction": false}], "arcs": [], "constraints": []"#,
        Edit::Extend {
            curve: "n0000002".to_owned(),
            end: sketch_edit::ExtendEnd::End,
            by: ExtendBy::Length(5.0),
        },
    );
    assert_eq!(1e-6 - 5e-7, 5e-7);
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico)
    };
    let end = s
        .edited
        .sketch
        .points
        .iter()
        .find(|q| q.id == id("p0000003"))
        .unwrap();
    assert_eq!([end.x.mm(), end.y.mm()], [0.0, 0.0]);
    let theirs = freecad_outcomes(&prepared).unwrap();
    agrees(&verdict(p, theirs[0].as_ref()));
    let index = |fc: &FreecadEdited, element: &str| {
        let i = p.model.elements.iter().position(|e| e == element).unwrap();
        fc.ids_before[i]
    };
    // FreeCAD's dragged end 5e-7 across after the solve; its dragged circle's radius 5e-7,
    // before the solve or after it.
    let end_across = doctored(&theirs[0], |fc| {
        let (line, circle) = (index(fc, "n0000002"), index(fc, "c0000004"));
        for g in &mut fc.geometry {
            if g.id == line {
                g.points.get_mut("2").unwrap()[0] = 5e-7;
            } else if g.id == circle {
                g.points.get_mut("3").unwrap()[0] = 5e-7;
            }
        }
    });
    agrees(&verdict(p, Some(&end_across)));
    for solved in [false, true] {
        let smaller = doctored(&theirs[0], |fc| {
            let circle = index(fc, "c0000004");
            let list = if solved {
                &mut fc.geometry
            } else {
                &mut fc.edited
            };
            list.iter_mut().find(|g| g.id == circle).unwrap().radius = Some(5e-7);
        });
        agrees(&verdict(p, Some(&smaller)));
    }
    // A line held horizontal, or vertical, at its length 10, its end extended 5: the drag
    // takes its start along (section 7's probe), on y = 0 (x = 0) exactly. FreeCAD's start
    // exactly the band across it before the solve is within; 6e-7, past it, is reported.
    for (name, held, end, axis) in [
        ("frame_horizontal", "horizontal", [10, 0], 1),
        ("frame_vertical", "vertical", [0, 10], 0),
    ] {
        let frame = case_of(
            name,
            &format!(
                r#""points": [{{"id": "p0000001", "x": 0, "y": 0, "construction": false}}, {{"id": "p0000002", "x": {}, "y": {}, "construction": false}}],
        "lines": [{{"id": "n0000003", "from": "p0000001", "to": "p0000002", "construction": false}}], "circles": [], "arcs": [],
        "constraints": [{{"id": "k0000004", "type": "{held}", "line": "n0000003"}}, {{"id": "k0000005", "type": "length", "line": "n0000003", "value": 10, "driving": true}}]"#,
                end[0], end[1]
            ),
            Edit::Extend {
                curve: "n0000003".to_owned(),
                end: sketch_edit::ExtendEnd::End,
                by: ExtendBy::Length(5.0),
            },
        );
        let prepared = vec![prepare(&frame, &mut worker).unwrap()];
        let p = &prepared[0];
        let SilicoSide::Edited(s) = &p.silico else {
            panic!("{:?}", p.silico)
        };
        let start = s
            .edited
            .sketch
            .points
            .iter()
            .find(|q| q.id == id("p0000001"))
            .unwrap();
        let start = [start.x.mm(), start.y.mm()];
        assert!(
            start[axis] == 0.0 && start[1 - axis] > 1.0,
            "{name}: {start:?}"
        );
        let theirs = freecad_outcomes(&prepared).unwrap();
        agrees(&verdict(p, theirs[0].as_ref()));
        let across = |by: f64| {
            doctored(&theirs[0], |fc| {
                edited_geometry(p, fc, "n0000003")
                    .points
                    .get_mut("1")
                    .unwrap()[axis] = by;
            })
        };
        agrees(&verdict(p, Some(&across(5e-7))));
        let v = verdict(p, Some(&across(6e-7)));
        assert!(
            v.how.iter().any(|h| h
                .starts_with("after the edit, before the solve, Silico's point p0000001 is at")),
            "{name}: {v}"
        );
    }
    // Silico's lone p0000005, or the line's start, moved by exactly 1e-8 (from 0): not moved
    // by the drag, so FreeCAD's 2e-7 there, before the solve, is past the comparison's 1e-8.
    for (point, axis) in [("p0000005", 0), ("p0000001", 1)] {
        let moved = changed(&case, p, |sketch| {
            let q = sketch
                .points
                .iter_mut()
                .find(|q| q.id == id(point))
                .unwrap();
            let at = if axis == 0 { &mut q.x } else { &mut q.y };
            *at = silico_core::document::Coordinate::new(1e-8).unwrap();
        });
        let theirs_moved = doctored(&theirs[0], |fc| {
            let (member, k) = if point == "p0000005" {
                ("p0000005", "1")
            } else {
                ("n0000002", "1")
            };
            let id = index(fc, member);
            fc.edited
                .iter_mut()
                .find(|g| g.id == id)
                .unwrap()
                .points
                .get_mut(k)
                .unwrap()[axis] = 2e-7;
        });
        let v = verdict(&moved, Some(&theirs_moved));
        let want = format!("after the edit, before the solve, Silico's point {point} is at");
        assert!(v.how.iter().any(|h| h.starts_with(&want)), "{want}: {v}");
    }
}

#[test]
fn a_shared_arc_ends_neighbour_is_where_the_case_drew_it_within_1e_8_exactly() {
    // The arc a0000003 about (0, 5) from p0000001 (0, 0) to (5, 5), the line n0000006 from
    // (-10, 0) ending at p0000001; the arc's start turned 10 degrees back. FreeCAD's
    // setRange leaves the line's end where the case drew it; 1e-8 off it (exactly, from 0) is
    // within the comparison, 2e-8 isn't.
    let case = case_of(
        "extend_shared_start",
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 0, "y": 5, "construction": false}, {"id": "p0000004", "x": 5, "y": 5, "construction": false}, {"id": "p0000005", "x": -10, "y": 0, "construction": false}],
        "lines": [{"id": "n0000006", "from": "p0000005", "to": "p0000001", "construction": false}], "circles": [], "arcs": [{"id": "a0000003", "center": "p0000002", "start": "p0000001", "end": "p0000004", "construction": false}], "constraints": []"#,
        Edit::Extend {
            curve: "a0000003".to_owned(),
            end: sketch_edit::ExtendEnd::Start,
            by: ExtendBy::Angle(10.0),
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let neighbour = |x: f64| {
        doctored(&theirs[0], |fc| {
            let i = p
                .model
                .elements
                .iter()
                .position(|e| e == "n0000006")
                .unwrap();
            let id = fc.ids_before[i];
            let g = fc.edited.iter_mut().find(|g| g.id == id).unwrap();
            *g.points.get_mut("2").unwrap() = [x, 0.0];
        })
    };
    let drawn = |v: &Verdict| {
        v.how
            .iter()
            .any(|h| h.contains("not where the case drew it"))
    };
    assert!(!drawn(&verdict(p, theirs[0].as_ref())));
    assert!(!drawn(&verdict(p, Some(&neighbour(1e-8)))));
    assert!(drawn(&verdict(p, Some(&neighbour(2e-8)))));
}

#[test]
fn a_line_extend_freecad_settles_otherwise_compares_only_what_both_settle_alike() {
    // `sketch-extend-sweep --seed 44 --count 500`'s case 305: n0000006's start extended
    // 6.715 mm, written at the target (#se-extend-built), off where n0000005's length lets it be,
    // so both solves have far to go, and FreeCAD 1.1.3 settles the perpendicular n0000016's free
    // places otherwise run to run (SETTLES_OTHERWISE). After the solve only the points
    // neither solve moved are compared by place, and the rest in full.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(44, 500).unwrap();
    let case = sweep.swap_remove(305);
    assert_eq!(case.name, "extend_44_305");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.starts_with("harness limit: FreeCAD 1.1.3's solve after its extend")),
        "{v:?}"
    );
    let solved = |fc: &mut FreecadEdited, element: &str| {
        let i = p.model.elements.iter().position(|e| e == element).unwrap();
        let id = fc.ids_before[i];
        fc.geometry.iter_mut().position(|g| g.id == id).unwrap()
    };
    // FreeCAD's n0000016's start (p0000014, which the solves move) 1e-3 off after the solve:
    // not compared here; in a case not on the list, past the band, reported.
    let moved = doctored(&theirs[0], |fc| {
        let i = solved(fc, "n0000016");
        fc.geometry[i].points.get_mut("1").unwrap()[0] += 1e-3;
    });
    agrees(&verdict(p, Some(&moved)));
    let unlisted = Prepared {
        name: "extend_44_305_unlisted".to_owned(),
        ..p.clone()
    };
    let v = verdict(&unlisted, Some(&moved));
    assert!(
        v.how.iter().any(|h| h
            .starts_with("after the solve, Silico's point p0000014, which the drag moved, is at")),
        "{v}"
    );
    // FreeCAD's perpendicular k0000017 gone, or its degrees of freedom one fewer: compared
    // still, reported.
    let dropped = doctored(&theirs[0], |fc| {
        fc.constraints.retain(|c| c.name != "s_k0000017");
    });
    let v = verdict(p, Some(&dropped));
    assert!(
        v.how
            .iter()
            .any(|h| h.starts_with("Silico has Perpendicular") && h.contains("k0000017")),
        "{v}"
    );
    let fewer = doctored(&theirs[0], |fc| fc.after.dof -= 1);
    let v = verdict(p, Some(&fewer));
    assert!(
        v.how.iter().any(|h| h.starts_with("degrees of freedom")),
        "{v}"
    );
}

#[test]
fn the_nightly_sweeps_held_short_extends_are_made_and_compared_under_the_far_seed_limit() {
    // `extend_185_300` and `extend_225_186`, which the nightly sweep found apart: each line's
    // constraints hold its end off the target, so both drags stop short, FreeCAD 1.1.3's by
    // 2.919 and 0.387 mm (its drag end read before the harness writes it; measured in the
    // sweeps of PR #631). Silico makes each, its end written at the target and the sketch
    // solved from there (#se-extend-built), and the two agree under SETTLES_OTHERWISE's
    // harness limit. With FreeCAD's drag end unread, the limit isn't taken.
    // `needs`: whether FreeCAD, without the limit, differs in every run, so the case shows the
    // limit is still needed: extend_225_186 does; extend_185_300 isn't asserted so, since
    // FreeCAD agrees with Silico in some runs of it once references are left out (#629).
    for (seed, index, end, short, needs) in [
        (185, 300, "p0000002", 2.919, false),
        (225, 186, "p0000014", 0.387, true),
        // The nightly sweeps of 2026-12-07 to 2026-12-17: FreeCAD's drag 0.890 and 3.641 mm
        // short, its solve's free places varying with its process (SETTLES_OTHERWISE).
        (242, 354, "p0000002", 0.890, false),
        (247, 150, "p0000002", 3.641, false),
    ] {
        let name = format!("extend_{seed}_{index}");
        let mut sweep = silico_oracle::generate::sketch_extend_cases(seed, 500).unwrap();
        let case = sweep.swap_remove(index);
        assert_eq!(case.name, name);
        let mut worker = SketchWorker::start().unwrap();
        let prepared = vec![prepare(&case, &mut worker).unwrap()];
        let p = &prepared[0];
        let SilicoSide::Edited(s) = &p.silico else {
            panic!("{name}: {:?}", p.silico)
        };
        assert!(s.ours.outcome.is_ok(), "{name}: {:?}", s.ours.outcome);
        let target = s
            .edited
            .sketch
            .points
            .iter()
            .find(|q| q.id.as_str() == end)
            .map(|q| [q.x.mm(), q.y.mm()])
            .unwrap();
        let theirs = freecad_outcomes(&prepared).unwrap();
        let Some(Theirs::Edited(fc)) = &theirs[0] else {
            panic!("{name}: FreeCAD didn't make the edit: {:?}", theirs[0]);
        };
        let [x, y] = fc.dragged_end.unwrap();
        let freecads = libm::hypot(x - target[0], y - target[1]);
        assert!((freecads - short).abs() <= 1e-3, "{name}: {freecads}");
        let v = verdict(p, theirs[0].as_ref());
        agrees(&v);
        assert!(
            v.excused
                .iter()
                .any(|e| e.starts_with("harness limit: FreeCAD 1.1.3's solve after its extend")),
            "{name}: {v:?}"
        );
        // FreeCAD's drag end unread: the limit isn't taken (whether FreeCAD then agrees
        // hangs on its run, alone or in a whole sweep).
        let unread = doctored(&theirs[0], |fc| fc.dragged_end = None);
        let v = verdict(p, Some(&unread));
        assert!(
            !v.excused
                .iter()
                .any(|e| e.starts_with("harness limit: FreeCAD 1.1.3's solve after its extend")),
            "{name}: {v:?}"
        );
        if needs {
            assert!(!v.how.is_empty(), "{name}: {v:?}");
        }
        // The limit is narrow: before the solve, a FreeCAD place on a line Silico's drag left
        // where the case drew it, 1e-3 mm off, and FreeCAD's moving end 1e-3 mm off the
        // target, are each still a difference.
        let drawn = |sketch: &silico_core::document::Sketch, id: &str| {
            sketch
                .points
                .iter()
                .find(|q| q.id.as_str() == id)
                .map(|q| [q.x.mm(), q.y.mm()])
        };
        let still = p
            .sketch
            .lines
            .iter()
            .find(|l| {
                [&l.from, &l.to]
                    .iter()
                    .all(|q| drawn(&p.sketch, q.as_str()) == drawn(&s.edited.sketch, q.as_str()))
            })
            .unwrap_or_else(|| panic!("{name}: every line moved"));
        let moving = p
            .sketch
            .lines
            .iter()
            .find(|l| l.from.as_str() == end || l.to.as_str() == end)
            .unwrap();
        let at_end = if moving.to.as_str() == end { "2" } else { "1" };
        // FreeCAD's moving end is compared within the drag's band, 5e-7 mm: 1e-6 mm off is
        // reported too, and 4e-7 mm off isn't.
        for (line, pos, by, reported) in [
            (&still.id, "1", 1e-3, true),
            (&moving.id, at_end, 1e-3, true),
            (&moving.id, at_end, 1e-6, true),
            (&moving.id, at_end, 4e-7, false),
        ] {
            let i = p
                .model
                .elements
                .iter()
                .position(|e| e == line.as_str())
                .unwrap();
            let off = doctored(&theirs[0], |fc| {
                let id = fc.ids_before[i];
                let g = fc.edited.iter_mut().find(|g| g.id == id).unwrap();
                g.points.get_mut(pos).unwrap()[0] += by;
            });
            let v = verdict(p, Some(&off));
            assert_eq!(
                v.how
                    .iter()
                    .any(|h| h.starts_with("after the edit, before the solve")),
                reported,
                "{name}: {line} at {pos} by {by}: {v}"
            );
        }
    }
}

#[test]
fn the_nightly_sweeps_extend_whose_end_stays_is_refused_as_freecad_leaves_it() {
    // `extend_239_445` (the nightly sweep of seed 239): n0000006's end p0000002 by -4.263 mm,
    // which its constraints hold. FreeCAD's drag leaves it where it was, to the gate's 1e-7
    // mm, the whole 4.263 mm short, and reports success. Silico's drag brought it back a few
    // units in the last place off, so Silico took it as moved, wrote it at the target, and
    // made an extend whose solve threw the rest of the sketch about; the harness once listed
    // that as its own limit. It's refused (#se-a-line-s-end-that-stays), naming the line and
    // the end.
    let case = silico_oracle::generate::sketch_extend_cases(239, 500)
        .unwrap()
        .swap_remove(445);
    assert_eq!(case.name, "extend_239_445");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let SilicoSide::Refused(refused) = &p.silico else {
        panic!("{:?}", p.silico)
    };
    assert_eq!(refused.elements, ["n0000006", "p0000002"], "{refused:?}");
    assert_eq!(rule(p), Some(Rule::ExtendHeld), "{refused:?}");
    let drawn = p
        .sketch
        .points
        .iter()
        .find(|q| q.id.as_str() == "p0000002")
        .map(|q| [q.x.mm(), q.y.mm()])
        .unwrap();
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let [x, y] = fc.dragged_end.unwrap();
    let left = libm::hypot(x - drawn[0], y - drawn[1]);
    assert!(left <= 1e-7, "{left}");
    agrees(&verdict(p, theirs[0].as_ref()));
}

#[test]
fn a_line_extends_end_an_arc_shares_is_written_at_the_target_in_freecads_arc_too() {
    // The line n0000005 from (0, 0) to p0000002 (10, 0), which starts the arc a0000006 about
    // (10, 5) to (15, 5); the line's end extended 2 mm. Silico's write puts p0000002 at
    // (12, 0); the harness writes FreeCAD's arc as Silico's model takes one from its points,
    // its start there too (#se-extend-built), so both solves start alike, and they agree.
    let case = case_of(
        "extend_line_into_an_arc",
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 10, "y": 0, "construction": false}, {"id": "p0000003", "x": 10, "y": 5, "construction": false}, {"id": "p0000004", "x": 15, "y": 5, "construction": false}],
        "lines": [{"id": "n0000005", "from": "p0000001", "to": "p0000002", "construction": false}], "circles": [], "arcs": [{"id": "a0000006", "center": "p0000003", "start": "p0000002", "end": "p0000004", "construction": false}], "constraints": []"#,
        Edit::Extend {
            curve: "n0000005".to_owned(),
            end: sketch_edit::ExtendEnd::End,
            by: ExtendBy::Length(2.0),
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert!(fc.applied.iter().any(|c| c == "se-extend-built"), "{fc:?}");
    let start = edited_geometry(p, &mut fc.as_ref().clone(), "a0000006").points["1"];
    assert!(
        (start[0] - 12.0).abs() <= 1e-12 && start[1].abs() <= 1e-12,
        "{start:?}"
    );
    agrees(&verdict(p, theirs[0].as_ref()));
}

#[test]
fn a_held_ends_every_place_is_written_at_the_target_in_freecads_sketch() {
    // The line n0000002 from (0, 0) to p0000003 (10, 0), the centre of c0000004, radius 2,
    // and held on the slanted n0000007 from (5, -5) to (15, 5): the end extended 5 mm, both
    // drags stop on n0000007, short of (15, 0). Silico writes p0000003 there (#se-extend-built);
    // the harness writes FreeCAD's line end and circle centre there too, so before the solve
    // nothing of p0000003 differs.
    let case = case_of(
        "extend_end_held_on_a_slant",
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000003", "x": 10, "y": 0, "construction": false}, {"id": "p0000005", "x": 5, "y": -5, "construction": false}, {"id": "p0000006", "x": 15, "y": 5, "construction": false}],
        "lines": [{"id": "n0000002", "from": "p0000001", "to": "p0000003", "construction": false}, {"id": "n0000007", "from": "p0000005", "to": "p0000006", "construction": false}], "circles": [{"id": "c0000004", "center": "p0000003", "radius": 2, "construction": false}], "arcs": [],
        "constraints": [{"id": "k0000008", "type": "on", "point": "p0000003", "curve": "n0000007"}]"#,
        Edit::Extend {
            curve: "n0000002".to_owned(),
            end: sketch_edit::ExtendEnd::End,
            by: ExtendBy::Length(5.0),
        },
    );
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let mut edited = fc.as_ref().clone();
    assert_eq!(
        edited_geometry(p, &mut edited, "n0000002").points["2"],
        [15.0, 0.0]
    );
    assert_eq!(
        edited_geometry(p, &mut edited, "c0000004").points["3"],
        [15.0, 0.0]
    );
    let v = verdict(p, theirs[0].as_ref());
    assert!(
        !v.how
            .iter()
            .any(|h| h.starts_with("after the edit, before the solve") && h.contains("p0000003")),
        "{v}"
    );
}

#[test]
fn a_merge_its_command_judges_worse_is_refused_and_agrees_with_freecads_rollback() {
    // `sketch-edit-sweep` seed 84's case 479 and 90's 254: Silico's merge solves, but more of
    // its constraints' equations repeat the others than the sketch's did before it, so its
    // command refuses it (silico_core::sketch_judge, #se-no-automatic-fix-up, #se-merge-built);
    // FreeCAD's merge finds the constraints it names redundant too (-2, 8 of 8 runs each),
    // which its Coincident command rolls back
    // (#se-any-result-whose-solve-is-worse). (Seed 52's case 215 was the same, until Silico
    // refused it as a collapsed symmetry: KNOWN.)
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = [(84u64, 479usize), (90, 254)]
        .into_iter()
        .map(|(seed, n)| {
            let mut sweep = silico_oracle::generate::sketch_edit_cases(seed, 500).unwrap();
            prepare(&sweep.swap_remove(n), &mut worker).unwrap()
        })
        .collect();
    let theirs = freecad_outcomes(&prepared).unwrap();
    for (p, fc) in prepared.iter().zip(&theirs) {
        assert_eq!(
            rule(p),
            Some(Rule::MergeSolveWorse),
            "{}: {:?}",
            p.name,
            p.silico
        );
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert!(
            v.refused && v.modulo.iter().any(|c| c == "se-merge-built"),
            "{v:?}"
        );
        // FreeCAD's merge solving cleanly instead: a difference.
        let clean = doctored(fc, |fc| fc.after = fc.before.clone());
        let v = verdict(p, Some(&clean));
        assert!(!v.refused && !v.how.is_empty(), "{}: {v:?}", p.name);
        // FreeCAD refusing otherwise than measured: its sketch not clean before the merge, a
        // constraint of its own after the rollback, its solve a conflict (-3), or redundancy
        // of constraints other than those Silico names: both refuse, but not as the note has
        // it, a difference each.
        let Some(Theirs::Edited(edited)) = fc else {
            panic!("{fc:?}");
        };
        let named: Vec<usize> = edited
            .after
            .redundant
            .iter()
            .copied()
            .filter(|i| edited.constraints[i - 1].name.starts_with("s_"))
            .collect();
        let unnamed = (1..=edited.constraints.len())
            .find(|i| !edited.after.redundant.contains(i) && !edited.before.redundant.contains(i))
            .unwrap();
        let changes: Vec<(&str, Doctoring)> = vec![
            ("not clean before", Box::new(|fc| fc.before.code = -2)),
            (
                "a constraint of its own after the rollback",
                Box::new(|fc| {
                    let mut extra = fc.constraints[0].clone();
                    extra.name = "s_k9999999".to_owned();
                    fc.constraints.push(extra);
                }),
            ),
            ("a conflict", Box::new(|fc| fc.after.code = -3)),
            (
                "a constraint conflicting too",
                Box::new(move |fc| fc.after.conflicting.push(unnamed)),
            ),
            (
                "other constraints redundant",
                Box::new(move |fc| fc.after.redundant = vec![unnamed]),
            ),
        ];
        assert!(!named.is_empty(), "{}: {edited:?}", p.name);
        for (what, change) in changes {
            let v = verdict(p, Some(&doctored(fc, |fc| change(fc))));
            assert!(!v.how.is_empty(), "{}: {what}: {v:?}", p.name);
        }
    }
    // The refusal naming a constraint the sketch hasn't, or another edit's words: no rule.
    let p = &prepared[0];
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    for change in [
        Box::new(|r: &mut Refusal| r.elements = vec!["k9999999".to_owned()])
            as Box<dyn Fn(&mut Refusal)>,
        Box::new(|r: &mut Refusal| {
            r.message = r.message.replace("after the merge", "after the split")
        }),
        Box::new(|r: &mut Refusal| r.code = "solve_failed".to_owned()),
    ] {
        let mut other = r.clone();
        change(&mut other);
        let p = Prepared {
            silico: SilicoSide::Refused(other),
            ..p.clone()
        };
        assert!(rule(&p).is_none(), "{:?}", p.silico);
    }
}

/// The nightly sweeps' edit_169_486, edit_84_479, and edit_90_254, prepared, with FreeCAD's
/// outcome of each: merges whose solve Silico's command judges worse
/// ([`Rule::MergeSolveWorse`]). (edit_175_299 and edit_158_347 were among them until Silico
/// refused them as collapsed symmetries: [`merges_collapsing_a_symmetry`].)
fn merges_judged_worse() -> (Vec<Prepared>, Vec<Option<Theirs>>) {
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = [(169u64, 486usize), (84, 479), (90, 254)]
        .into_iter()
        .map(|(seed, n)| {
            let mut sweep = silico_oracle::generate::sketch_edit_cases(seed, 500).unwrap();
            prepare(&sweep.swap_remove(n), &mut worker).unwrap()
        })
        .collect();
    let theirs = freecad_outcomes(&prepared).unwrap();
    (prepared, theirs)
}

/// FreeCAD's merge of one of [`merges_judged_worse`], checked to be as measured: Silico's
/// refusal the rule's, and FreeCAD's merge solved worse (-2 or -3), with its solve from
/// Silico's start where it has one.
fn judged_worse<'a>(p: &Prepared, fc: &'a Option<Theirs>) -> &'a FreecadEdited {
    assert_eq!(
        rule(p),
        Some(Rule::MergeSolveWorse),
        "{}: {:?}",
        p.name,
        p.silico
    );
    let Some(Theirs::Edited(edited)) = fc else {
        panic!("{}: {fc:?}", p.name);
    };
    assert!(
        [-2, -3].contains(&edited.after.code),
        "{}: {edited:?}",
        p.name
    );
    edited
}

/// The indices (from 1) of FreeCAD's constraints that Silico's refusal of `p` names.
fn named_by_refusal(p: &Prepared, edited: &FreecadEdited) -> Vec<usize> {
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let named: Vec<usize> = (1..=edited.constraints.len())
        .filter(|i| {
            r.elements
                .iter()
                .any(|id| edited.constraints[i - 1].name == format!("s_{id}"))
        })
        .collect();
    assert_eq!(named.len(), r.elements.len(), "{}: {r:?}", p.name);
    named
}

#[test]
fn a_merge_its_command_judges_worse_agrees_with_freecads_rollback_as_a_conflict_too() {
    // The nightly sweeps' edit_169_486, edit_84_479, and edit_90_254: Silico's merge leaves
    // more of the constraints' equations repeating than before it, so its command refuses it
    // (MergeSolveWorse); FreeCAD's calls the dependent constraints conflicting (-3: 169_486 in
    // 3 of 3 runs alone and its nights' sweeps) or redundant (-2: 84_479 and 90_254, 8 of 8
    // runs each), which its Coincident command rolls back. Both refuse the merge as worse:
    // agreement either way, where each constraint Silico names is among those FreeCAD newly
    // finds redundant or conflicting.
    let (prepared, theirs) = merges_judged_worse();
    for (p, fc) in prepared.iter().zip(&theirs) {
        let edited = judged_worse(p, fc);
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert!(
            v.refused && v.modulo.iter().any(|c| c == "se-merge-built"),
            "{v:?}"
        );
        // FreeCAD's rollback as a conflict, whatever this run gave: the constraints Silico
        // names conflicting (-3), nothing else redundant. Agrees.
        let named = named_by_refusal(p, edited);
        let as_conflict = {
            let named = named.clone();
            doctored(fc, move |fc| {
                fc.after.code = -3;
                fc.after.conflicting = named;
                fc.after.redundant = fc.before.redundant.clone();
            })
        };
        let v = verdict(p, Some(&as_conflict));
        agrees(&v);
        assert!(v.refused, "{}: {v:?}", p.name);
        // From there: Silico's named constraints in neither list, nothing newly conflicting,
        // or a constraint newly malformed: a difference each.
        let as_conflict = Some(as_conflict);
        let unnamed = (1..=edited.constraints.len())
            .find(|i| !named.contains(i) && !edited.before.conflicting.contains(i))
            .unwrap();
        let changes: Vec<(&str, Doctoring)> = vec![
            (
                "other constraints conflicting",
                Box::new(move |fc| fc.after.conflicting = vec![unnamed]),
            ),
            (
                "nothing newly conflicting",
                Box::new(|fc| fc.after.conflicting = fc.before.conflicting.clone()),
            ),
            (
                "a constraint malformed",
                Box::new(move |fc| fc.after.malformed.push(unnamed)),
            ),
        ];
        for (what, change) in changes {
            let v = verdict(p, Some(&doctored(&as_conflict, |fc| change(fc))));
            assert!(!v.how.is_empty(), "{}: {what}: {v:?}", p.name);
        }
    }
}

#[test]
fn a_merge_freecad_solves_clean_from_silicos_start_differs_however_its_own_start_rolls_back() {
    // The three of the conflict test above, FreeCAD's merge rolled back
    // as a conflict (-3) or for redundancy (-2) of the constraints Silico names, but its solve
    // of the same merge from Silico's start, the kept point's place, clean: what FreeCAD would
    // make from where Silico's merge starts, so Silico's refusal is a difference, not FreeCAD's
    // rollback (#se-the-first-point-the-request-names).
    let (prepared, theirs) = merges_judged_worse();
    for (p, fc) in prepared.iter().zip(&theirs) {
        let edited = judged_worse(p, fc);
        let named = named_by_refusal(p, edited);
        for code in [-3, -2] {
            let named = named.clone();
            let clean_from_silicos_start = doctored(fc, move |fc| {
                fc.after.code = code;
                if code == -3 {
                    fc.after.conflicting = named;
                    fc.after.redundant = fc.before.redundant.clone();
                } else {
                    fc.after.redundant = named;
                    fc.after.conflicting = fc.before.conflicting.clone();
                }
                // Where the harness made no solve from Silico's start (FreeCAD refused the
                // placed merge, or the placement can't be built), one made for the test.
                let geometry = fc.geometry.clone();
                let placed = fc.placed.get_or_insert_with(|| PlacedSolve {
                    solve: fc.before.clone(),
                    geometry,
                });
                placed.solve.code = 0;
                placed.solve.conflicting = fc.before.conflicting.clone();
                placed.solve.redundant = fc.before.redundant.clone();
                placed.solve.malformed = fc.before.malformed.clone();
            });
            let v = verdict(p, Some(&clean_from_silicos_start));
            assert!(!v.refused && !v.how.is_empty(), "{}: {code}: {v:?}", p.name);
            // From Silico's start, worse but by other constraints than Silico names: a
            // difference too.
            let unnamed = (1..=edited.constraints.len())
                .find(|i| {
                    !named_by_refusal(p, edited).contains(i)
                        && !edited.before.conflicting.contains(i)
                        && !edited.before.redundant.contains(i)
                })
                .unwrap();
            let others_from_silicos_start = doctored(&Some(clean_from_silicos_start), |fc| {
                let placed = fc.placed.as_mut().unwrap();
                placed.solve.code = -3;
                placed.solve.conflicting.push(unnamed);
            });
            let v = verdict(p, Some(&others_from_silicos_start));
            assert!(!v.refused && !v.how.is_empty(), "{}: {code}: {v:?}", p.name);
            // And worse by the named ones: agreement, as the conflict test's.
            let named = named_by_refusal(p, edited);
            let named_from_silicos_start = doctored(&Some(others_from_silicos_start), |fc| {
                let placed = fc.placed.as_mut().unwrap();
                placed.solve.conflicting = fc.before.conflicting.clone();
                placed.solve.conflicting.extend(named);
            });
            let v = verdict(p, Some(&named_from_silicos_start));
            agrees(&v);
            assert!(v.refused, "{}: {code}: {v:?}", p.name);
        }
    }
}

/// The nightly sweeps' edit_175_299 and edit_158_347, prepared, with FreeCAD's outcome of
/// each: merges of points apart whose solve brings a symmetric's two points together, which
/// Silico refuses as the collapsed symmetry (#se-a-line-the-solve-shortens-to), naming it.
fn merges_collapsing_a_symmetry() -> (Vec<Prepared>, Vec<Option<Theirs>>) {
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = [(175u64, 299usize), (158, 347)]
        .into_iter()
        .map(|(seed, n)| {
            let mut sweep = silico_oracle::generate::sketch_edit_cases(seed, 500).unwrap();
            prepare(&sweep.swap_remove(n), &mut worker).unwrap()
        })
        .collect();
    let theirs = freecad_outcomes(&prepared).unwrap();
    (prepared, theirs)
}

/// M3.3's refusal of a solution that puts a symmetry's two points at one place.
const COLLAPSED: &str =
    "the solution puts a symmetry's two points at one place, where the next solve can't measure it";

/// Whether Silico's side of `p` is M3.3's collapsed symmetry, naming just `symmetric`.
fn refused_as_collapsed(p: &Prepared, symmetric: &str) -> bool {
    matches!(&p.silico, SilicoSide::Edited(s) if matches!(&s.ours.outcome, Err(e)
        if e.code() == silico_core::ErrorCode::InvalidResult
            && e.message() == COLLAPSED
            && e.elements() == [symmetric.to_owned()]))
}

#[test]
fn a_merge_that_collapses_a_symmetry_agrees_with_freecads_rollback_of_the_collapse() {
    // edit_175_299 and edit_158_347: the merged point lands on the symmetric's axis, so its
    // mirror must meet it. Silico's solve leaves the pair a few ulps apart, and refuses it as
    // the collapsed symmetry, naming k0000027 and k0000030 (MergeSolveUnbuildable). FreeCAD's
    // coincidence is solved as it's added, so the harness's solve after it is diagnosed where
    // the pair meets, and PlaneGCS reads every row dependent: the symmetric conflicting and
    // every other constraint redundant (-3, conflicting [12] beside [1, ..., 11, 13, 14] in
    // 175_299, [14] beside [1, ..., 13, 15] in 158_347, 3 of 3 runs alone each, the CI VM,
    // 2026-12-01), which its Coincident command rolls back: a conflict with constraints
    // redundant beside it, a rollback the note measures. Agreement. So is the same collapse
    // read as redundancy alone (-2, every constraint redundant and the symmetric partly,
    // edit_230_466's form in a probe of 1.1.3).
    let (prepared, theirs) = merges_collapsing_a_symmetry();
    for ((p, fc), symmetric) in prepared.iter().zip(&theirs).zip(["k0000027", "k0000030"]) {
        assert_eq!(
            rule(p),
            Some(Rule::MergeSolveUnbuildable),
            "{}: {:?}",
            p.name,
            p.silico
        );
        assert!(
            refused_as_collapsed(p, symmetric),
            "{}: {:?}",
            p.name,
            p.silico
        );
        let Some(Theirs::Edited(edited)) = fc else {
            panic!("{}: {fc:?}", p.name);
        };
        let n = edited.constraints.len();
        let at = edited
            .constraints
            .iter()
            .position(|c| c.name == format!("s_{symmetric}"))
            .unwrap()
            + 1;
        let others: Vec<usize> = (1..=n).filter(|&i| i != at).collect();
        // FreeCAD's live outcome: the collapse's -3 (3 of 3 runs alone each), or, as one
        // FreeCAD gave it in 1 of 4 runs, -2 with every constraint redundant or partly so.
        // Either agrees.
        let flagged = |i: &usize| {
            edited.after.redundant.contains(i) || edited.after.partially_redundant.contains(i)
        };
        let collapse = match edited.after.code {
            -3 => {
                edited.after.conflicting == [at]
                    && others.iter().all(|i| edited.after.redundant.contains(i))
            }
            -2 => edited.after.conflicting.is_empty() && (1..=n).all(|i| flagged(&i)),
            _ => false,
        };
        assert!(
            collapse && edited.after.malformed.is_empty(),
            "{}: {:?}",
            p.name,
            edited.after
        );
        let live = verdict(p, fc.as_ref());
        agrees(&live);
        assert!(live.refused, "{}: {live:?}", p.name);
        // FreeCAD's form as measured, whatever this run gave, and as redundancy alone.
        let measured = {
            let others = others.clone();
            Some(doctored(fc, move |fc| {
                fc.after.code = -3;
                fc.after.conflicting = vec![at];
                fc.after.redundant = others;
                fc.after.partially_redundant.clear();
                fc.after.malformed.clear();
            }))
        };
        let v = verdict(p, measured.as_ref());
        agrees(&v);
        assert!(
            v.refused
                && v.modulo
                    .iter()
                    .any(|c| c == "se-a-line-the-solve-shortens-to"),
            "{}: {v:?}",
            p.name
        );
        let as_redundancy = doctored(&measured, move |fc| {
            fc.after.code = -2;
            fc.after.conflicting.clear();
            fc.after.partially_redundant = vec![at];
        });
        let v = verdict(p, Some(&as_redundancy));
        agrees(&v);
        assert!(v.refused, "{}: {v:?}", p.name);
        // Not a rollback the note measures: a -3 with nothing conflicting, a constraint
        // malformed, a -2 with the conflict, a failure (-1) with FreeCAD's geometry moved, or
        // the coincidence missing after the rollback. A difference each.
        let changes: Vec<(&str, Doctoring)> = vec![
            (
                "nothing conflicting",
                Box::new(|fc| fc.after.conflicting.clear()),
            ),
            (
                "a constraint malformed",
                Box::new(move |fc| fc.after.malformed.push(at)),
            ),
            ("a -2 with the conflict", Box::new(|fc| fc.after.code = -2)),
            ("a -1", Box::new(|fc| fc.after.code = -1)),
            (
                "the coincidence missing",
                Box::new(|fc| {
                    fc.constraints.pop();
                }),
            ),
        ];
        for (what, change) in changes {
            let v = verdict(p, Some(&doctored(&measured, |fc| change(fc))));
            assert!(!v.refused && !v.how.is_empty(), "{}: {what}: {v:?}", p.name);
        }
    }
}

#[test]
fn freecads_collapse_rollback_beside_a_merge_silico_makes_is_a_difference() {
    // FreeCAD's form for a collapse (-3, one constraint conflicting and every other
    // redundant) is a rollback, taken beside Silico's refusal of the merge; beside a merge
    // Silico makes (merge_touching_ends, its ends 4e-8 mm apart, so no start of FreeCAD's
    // differs from Silico's), it's a difference.
    let (_, prepared, theirs) = both(&["merge_touching_ends"]);
    let p = &prepared[0];
    assert!(
        matches!(&p.silico, SilicoSide::Edited(s) if s.ours.outcome.is_ok()),
        "{:?}",
        p.silico
    );
    agrees(&verdict(p, theirs[0].as_ref()));
    let collapse = doctored(&theirs[0], |fc| {
        let n = fc.constraints.len();
        fc.after.code = -3;
        fc.after.conflicting = vec![n];
        fc.after.redundant = (1..n).collect();
        fc.after.malformed.clear();
    });
    let v = verdict(p, Some(&collapse));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
}

#[test]
fn the_merges_a_symmetry_collapses_are_refused_by_their_rules() {
    // edit_52_215 is refused as the collapsed k0000022 (MergeSolveUnbuildable; its solve's
    // pair a few ulps apart read 7 constraints redundant before), and FreeCAD's merge is
    // rolled back as the collapse reads, -2 or -3, either taken beside it (KNOWN as FreeCAD
    // varying until the -3 with redundancy beside it was measured). edit_185_202 is the gate's
    // refusal of the symmetric k0000023 mirroring an end of n0000005 about n0000005 itself
    // (MergeHoldsOwn), whose merge FreeCAD makes or rolls back, either taken beside it.
    let mut worker = SketchWorker::start().unwrap();
    let mut prepared = [(52u64, 215usize), (185, 202)]
        .into_iter()
        .map(|(seed, n)| {
            let mut sweep = silico_oracle::generate::sketch_edit_cases(seed, 500).unwrap();
            prepare(&sweep.swap_remove(n), &mut worker).unwrap()
        });
    let p = prepared.next().unwrap();
    assert_eq!(
        (p.name.as_str(), rule(&p)),
        ("edit_52_215", Some(Rule::MergeSolveUnbuildable))
    );
    assert!(refused_as_collapsed(&p, "k0000022"), "{:?}", p.silico);
    let p = prepared.next().unwrap();
    assert_eq!(p.name, "edit_185_202");
    assert!(
        matches!(rule(&p), Some(Rule::MergeHoldsOwn(id)) if id == "k0000023"),
        "{:?}",
        p.silico
    );
}

#[test]
fn a_merge_whose_solve_conflicts_from_the_kept_points_place_is_excused_where_freecads_solves() {
    // `sketch-edit-sweep --seed 90 --count 500`'s case 370: p0000002 merged into p0000004
    // leaves n0000005 upright where it starts from the kept point's place, and Silico's solve
    // from there finds its horizontal and its length conflicting, refusing the merge (the
    // request's order is the seed, #se-a-solve-that-fails-or-conflicts); FreeCAD's coincidences,
    // from the points apart, solve and merge.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(90, 500).unwrap();
    let case = sweep.swap_remove(370);
    assert_eq!(case.name, "edit_90_370");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::MergeSolveConflicts), "{:?}", p.silico);
    // FreeCAD's coincidences solve here in 9 of 10 runs, and its merge is otherwise rolled
    // back (#se-any-result-whose-solve-is-worse), a refusal too: either agrees. Its solving run is
    // taken for the excusal's checks (one is all but certain in eight).
    let mut solved = None;
    for _ in 0..8 {
        let theirs = freecad_outcomes(&prepared).unwrap();
        let v = verdict(p, theirs[0].as_ref());
        agrees(&v);
        if v.excused.is_empty() {
            assert!(v.refused, "{v:?}");
        } else {
            assert!(
                v.excused.len() == 1
                    && v.excused[0]
                        .starts_with("a merge whose solve conflicts from the kept point's place"),
                "{v:?}"
            );
            solved = Some(theirs);
            break;
        }
    }
    let theirs = solved.expect("FreeCAD's coincidences solved in none of eight runs");
    // The dropped point drawn onto the kept one: points together start both solvers alike,
    // so the seed's excusal doesn't hold, a difference.
    let mut together = p.clone();
    let kept = together
        .sketch
        .points
        .iter()
        .find(|q| q.id == id("p0000004"))
        .map(|q| (q.x, q.y))
        .unwrap();
    for q in &mut together.sketch.points {
        if q.id == id("p0000002") {
            (q.x, q.y) = kept;
        }
    }
    let v = verdict(&together, theirs[0].as_ref());
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    // FreeCAD's solve succeeding with its merge's coincidence not made, or its merged places
    // left apart: no merge, a difference.
    let unmerged = doctored(&theirs[0], |fc| {
        fc.constraints.pop();
    });
    let Plan::Run { job, .. } = &p.plan else {
        panic!("{:?}", p.plan);
    };
    let FreecadEdit::Merge { coincidences, .. } = &job.edit else {
        panic!("{:?}", job.edit);
    };
    let [g, pos, ..] = coincidences[0];
    let apart = doctored(&theirs[0], |fc| {
        fc.geometry[usize::try_from(g).unwrap()]
            .points
            .get_mut(&pos.to_string())
            .unwrap()[0] += 1e-3;
    });
    for other in [unmerged, apart] {
        let v = verdict(p, Some(&other));
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    }
}

#[test]
fn a_merge_freecad_conflicts_on_only_from_its_own_start_is_excused_where_its_placed_solve_is_clean()
{
    // `sketch-edit-sweep --seed 90 --count 500`'s case 328: p0000033 (n0000005's midpoint)
    // and p0000024 (n0000026's start, held tangent on c0000018) merged from apart, at the
    // circle's contact with n0000005, a double root. Silico's solve, from the kept point's
    // place (#se-the-first-point-the-request-names), is clean; FreeCAD's, from the points apart,
    // finds six constraints conflicting (-3), which its Coincident command rolls back, while its
    // solve of the same merge placed as Silico places it is clean (#se-so-does-any-refusal-of-the).
    let mut sweep = silico_oracle::generate::sketch_edit_cases(90, 500).unwrap();
    let case = sweep.swap_remove(328);
    assert_eq!(case.name, "edit_90_328");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert_eq!(fc.after.code, -3, "{:?}", fc.after);
    assert_eq!(
        fc.placed.as_ref().map(|d| d.solve.code),
        Some(0),
        "{:?}",
        fc.placed
    );
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.starts_with("points merged from apart, whose solve Silico takes clean")),
        "{v:?}"
    );
    // FreeCAD's placed solve not run, conflicting too, failing, or one degree of freedom off
    // Silico's, and no solve from Silico's answer to stand for it; its own solve -2 rather
    // than a conflict, whatever that one gives: a difference each.
    let changes: Vec<(&str, Doctoring)> = vec![
        ("no placed solve", Box::new(|fc| fc.placed = None)),
        (
            "the placed solve conflicting",
            Box::new(|fc| {
                if let Some(d) = &mut fc.placed {
                    d.solve.code = -3;
                    d.solve.conflicting = vec![1];
                }
            }),
        ),
        (
            "the placed solve failing",
            Box::new(|fc| {
                if let Some(d) = &mut fc.placed {
                    d.solve.code = -1;
                }
            }),
        ),
        (
            "the placed solve's degrees of freedom one fewer",
            Box::new(|fc| {
                if let Some(d) = &mut fc.placed {
                    d.solve.dof -= 1;
                }
            }),
        ),
        ("its own solve -2", Box::new(|fc| fc.after.code = -2)),
    ];
    for (what, change) in changes {
        let other = doctored(&theirs[0], |fc| {
            if what.contains("placed solve") {
                fc.answered = None;
            }
            change(fc);
        });
        let v = verdict(p, Some(&other));
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{what}: {v:?}");
    }
    // FreeCAD's rollback is excused, but isn't Silico's edit, so no such run settles a case.
    let rolled_back = theirs[0].clone().unwrap();
    assert_eq!(settled(p, &vec![rolled_back; 4]), None);
}

/// The sweeps' cases named, `edit_<seed>_<n>`, prepared, with FreeCAD's outcome of each.
fn swept_all(cases: &[(u64, usize)]) -> (Vec<Prepared>, Vec<Option<Theirs>>) {
    let mut worker = SketchWorker::start().unwrap();
    let prepared: Vec<Prepared> = cases
        .iter()
        .map(|&(seed, n)| {
            let case = silico_oracle::generate::sketch_edit_cases(seed, 500)
                .unwrap()
                .swap_remove(n);
            assert_eq!(case.name, format!("edit_{seed}_{n}"));
            prepare(&case, &mut worker).unwrap()
        })
        .collect();
    let theirs = freecad_outcomes(&prepared).unwrap();
    (prepared, theirs)
}

/// One of FreeCAD's nudged runs of `p` that made the edit and ended `as_said`, as more than half
/// of them do: for a test of an answer FreeCAD gives in most runs, not all, as its heap has it.
fn a_run_of(p: &Prepared, as_said: impl Fn(&FreecadEdited) -> bool) -> Option<Theirs> {
    let runs = freecad_nudged(p).unwrap();
    let all = runs.len();
    let mut said: Vec<Theirs> = runs
        .into_iter()
        .filter(|t| matches!(t, Theirs::Edited(fc) if as_said(fc)))
        .collect();
    assert!(2 * said.len() > all, "{}: {} of {all}", p.name, said.len());
    said.pop()
}

#[test]
fn a_merge_neither_of_freecads_starts_solves_is_excused_only_where_it_takes_silicos_answer() {
    // edit_105_133: a rectangle from (-4.349, -13.017), its corner p0000004 merged onto
    // p0000014, the free end of its base produced (#se-a-merge-freecads-start-hides). Silico's
    // merge leaves p0000014 where the left side's x and the top's height put it, and every
    // other point where it was. FreeCAD's solve fails (-1) from the points apart and from the
    // kept point's place. edit_335_5: an arc's centre merged onto a point, FreeCAD's solve in
    // conflict (-3) from the points apart, the arc not to be drawn from the kept point's place.
    let (prepared, theirs) = swept_all(&[(105, 133), (335, 5)]);
    for ((p, fc), code) in prepared.iter().zip(&theirs).zip([-1, -3]) {
        let Some(Theirs::Edited(edited)) = fc else {
            panic!("{}: {fc:?}", p.name);
        };
        assert_eq!(edited.after.code, code, "{}: {:?}", p.name, edited.after);
        assert!(
            edited.placed.as_ref().is_none_or(|d| d.solve.code == -1),
            "{}: {:?}",
            p.name,
            edited.placed
        );
        let SilicoSide::Edited(s) = &p.silico else {
            panic!("{:?}", p.silico);
        };
        if p.name == "edit_105_133" {
            let at = s.ours.outcome.as_ref().unwrap().points[&id("p0000014")].map(|c| c.mm());
            assert!(
                (at[0] + 4.349).abs() < 1e-9 && (at[1] - 3.922).abs() < 1e-9,
                "{at:?}"
            );
        }
        let v = verdict(p, fc.as_ref());
        agrees(&v);
        assert!(
            v.excused.iter().any(|e| e.contains("Silico's answer"))
                && v.modulo
                    .contains(&"se-a-merge-freecads-start-hides".to_owned()),
            "{v:?}"
        );
        // FreeCAD's solve from that answer not run, failing, with a constraint redundant or in
        // conflict, a degree of freedom off Silico's, or moving a place by 1e-6 mm: a
        // difference each.
        type Change = fn(&mut PlacedSolve);
        let changes: Vec<(&str, Change)> = vec![
            ("failing", |d| d.solve.code = -1),
            ("redundant", |d| d.solve.redundant.push(1)),
            ("in conflict", |d| d.solve.conflicting.push(1)),
            ("malformed", |d| d.solve.malformed.push(1)),
            ("a degree of freedom off", |d| d.solve.dof += 1),
            ("a place moved", |d| {
                d.geometry[1].points.get_mut("2").unwrap()[1] += 1e-6
            }),
        ];
        for (what, change) in changes {
            let other = doctored(fc, |fc| change(fc.answered.as_mut().unwrap()));
            let v = verdict(p, Some(&other));
            assert!(
                v.excused.is_empty() && v.how.len() == 1,
                "{}: {what}: {v:?}",
                p.name
            );
        }
        let v = verdict(p, Some(&doctored(fc, |fc| fc.answered = None)));
        assert!(
            v.excused.is_empty() && v.how.len() == 1,
            "{}: {v:?}",
            p.name
        );
    }
}

#[test]
fn a_merge_freecad_fails_once_it_has_collapsed_a_line_agrees_with_silicos_collapse() {
    // edit_322_208 and edit_226_134: merges from apart whose solve takes lines n0000005 and
    // n0000007 to nothing, which Silico refuses (#se-a-line-the-solve-shortens-to). FreeCAD's
    // coincidence, solved as it's added, does too in edit_322_208, and its next solve then
    // fails (-1) in most runs and is clean in others: either way the two agree. In
    // edit_226_134 it takes other lines to nothing, which this doesn't read as agreement.
    let (prepared, theirs) = swept_all(&[(322, 208), (226, 134)]);
    agrees(&verdict(&prepared[0], theirs[0].as_ref()));
    for (p, fc) in prepared.iter().zip(&theirs) {
        assert_eq!(rule(p), Some(Rule::MergeSolveUnbuildable), "{:?}", p.silico);
        assert_eq!(p.model.elements[..2], ["n0000005", "n0000006"]);
        // The failure, whatever this run gave: `line` `length` long, every line but it longer
        // than 1e-7 mm.
        let failed = |line: usize, length: f64| {
            doctored(fc, move |fc| {
                fc.after = fc.before.clone();
                fc.after.code = -1;
                for (i, g) in fc.geometry.iter_mut().enumerate() {
                    if g.kind == "line" {
                        let start = [i as f64, 0.0];
                        let long = if i == line { length } else { 5.0 };
                        g.points.insert("1".to_owned(), start);
                        g.points.insert("2".to_owned(), [start[0], long]);
                    }
                }
            })
        };
        let v = verdict(p, Some(&failed(0, 1e-7)));
        agrees(&v);
        assert!(v.refused, "{}: {v:?}", p.name);
        // Not the line Silico names.
        let v = verdict(p, Some(&failed(1, 1e-7)));
        assert!(!v.refused && v.how.len() == 1, "{}: {v:?}", p.name);
        // A line longer than the floor isn't collapsed; nor is a failure with a constraint in
        // conflict beside it, or a merge that dropped a constraint of the case's, this one.
        let v = verdict(p, Some(&failed(0, 1.1e-7)));
        assert!(!v.refused && v.how.len() == 1, "{}: {v:?}", p.name);
        let changes: [fn(&mut FreecadEdited); 4] = [
            |fc| fc.after.conflicting.push(1),
            |fc| fc.after.redundant.push(1),
            |fc| fc.after.malformed.push(1),
            |fc| {
                fc.constraints.remove(0);
            },
        ];
        for change in changes {
            let v = verdict(p, Some(&doctored(&Some(failed(0, 1e-7)), change)));
            assert!(!v.refused && v.how.len() == 1, "{}: {v:?}", p.name);
        }
    }
}

/// The one element Silico's refusal of `p` names.
fn refused_for(p: &Prepared) -> &str {
    match &p.silico {
        SilicoSide::Refused(Refusal { elements, .. }) if elements.len() == 1 => &elements[0],
        other => panic!("{}: {other:?}", p.name),
    }
}

#[test]
fn a_merge_that_makes_a_tangent_line_its_arcs_chord_is_excused_only_where_freecad_collapses_it() {
    // edit_255_49: the line n0000014, tangent_at (k0000019) to the arc a0000018, radius 5.434,
    // at p0000013, its other end p0000002 merged with the arc's, p0000017
    // (#se-a-merge-freecad-makes-by-collapsing). A line of length l tangent to a circle of
    // radius r has its far end off the circle by l²/2r, so only a line of no length is a chord
    // of it. edit_265_143, radius 6.956, the same.
    // FreeCAD's solve is clean in all but 1 run in 119 of the first and 2 in 99 of the second.
    let (prepared, _) = swept_all(&[(255, 49), (265, 143)]);
    for (p, radius) in prepared.iter().zip([5.434, 6.956]) {
        assert_eq!(rule(p), Some(Rule::MergeSolveWorse), "{:?}", p.silico);
        let fc = &a_run_of(p, |fc| fc.after.code == 0);
        agrees(&verdict(p, fc.as_ref()));
        let line = p
            .model
            .elements
            .iter()
            .position(|e| e == "n0000014")
            .unwrap();
        // FreeCAD's solve clean, the line `length` long from where its merged end is.
        let clean = |length: f64| {
            doctored(fc, move |fc| {
                fc.after = fc.before.clone();
                let g = &mut fc.geometry[line];
                let at = g.points["1"];
                g.points.insert("2".to_owned(), [at[0], at[1] + length]);
            })
        };
        // l²/2r at the comparison's tolerance, 1e-8 mm: l = √(2r × 1e-8).
        let most = libm::sqrt(2.0 * radius * 1e-8);
        let v = verdict(p, Some(&clean(most * 0.999)));
        agrees(&v);
        assert!(
            v.excused.len() == 1 && v.excused[0].contains("n0000014 would be a chord of a"),
            "{}: {v:?}",
            p.name
        );
        let v = verdict(p, Some(&clean(most * 1.001)));
        assert!(
            v.excused.is_empty() && v.how.len() == 1,
            "{}: {v:?}",
            p.name
        );
        // FreeCAD's merge dropping a constraint of the case's isn't the one the note gives.
        let dropped = doctored(&Some(clean(0.0)), |fc| {
            fc.constraints.remove(0);
        });
        let v = verdict(p, Some(&dropped));
        assert!(
            v.excused.is_empty() && v.how.len() == 1,
            "{}: {v:?}",
            p.name
        );
        // FreeCAD's solve from the points apart finding the tangency redundant (-2), as
        // Silico's does, and its solve from the kept point's place clean: both refuse the
        // merge where that one collapses the line; where it fails, or leaves the line longer,
        // it says nothing for Silico.
        let tangent = format!("s_{}", refused_for(p));
        let redundant = |code: i32, length: f64| {
            doctored(&Some(clean(0.0)), |fc| {
                let i = fc.constraints.iter().position(|c| c.name == tangent);
                fc.after.code = -2;
                fc.after.redundant = vec![i.unwrap() + 1];
                let placed = fc.placed.as_mut().unwrap();
                placed.solve.code = code;
                let g = &mut placed.geometry[line];
                let at = g.points["1"];
                g.points.insert("2".to_owned(), [at[0], at[1] + length]);
            })
        };
        let v = verdict(p, Some(&redundant(0, most * 0.999)));
        agrees(&v);
        assert!(v.refused, "{}: {v:?}", p.name);
        for (code, length) in [(-1, 0.0), (0, most * 1.001)] {
            let v = verdict(p, Some(&redundant(code, length)));
            assert!(
                !v.refused && v.excused.is_empty() && v.how.len() == 1,
                "{}: {code}, {length}: {v:?}",
                p.name
            );
        }
        // Silico naming another constraint: no tangency at a chord.
        let other = refused_otherwise(p, |r| r.elements = vec!["k0000009".to_owned()]);
        let v = verdict(&other, Some(&clean(0.0)));
        assert!(
            v.excused.is_empty() && v.how.len() == 1,
            "{}: {v:?}",
            p.name
        );
    }
}

#[test]
fn a_merge_the_gate_refuses_for_a_tangent_beside_a_tangent_on_is_excused_where_freecad_makes_it() {
    // edit_121_178: n0000005's end merged onto p0000026, which the tangent_on k0000029 holds
    // on c0000023, the circle the edge tangent k0000024 makes n0000005 touch
    // (#se-the-merged-sketch-is-gated). FreeCAD keeps both, and its solve holds them.
    let (prepared, theirs) = swept_all(&[(121, 178)]);
    let (p, fc) = (&prepared[0], &theirs[0]);
    assert!(
        matches!(rule(p), Some(Rule::MergeGatedTangentOn(id)) if id == "k0000029"),
        "{:?}",
        p.silico
    );
    let v = verdict(p, fc.as_ref());
    agrees(&v);
    assert!(v.excused.len() == 1 && !v.refused, "{v:?}");
    // Its coincidence not made, its ends left apart, or a constraint of the case's gone: a
    // difference each.
    let changes: Vec<(&str, Doctoring)> = vec![
        (
            "no coincidence",
            Box::new(|fc| fc.constraints.retain(|c| c.refs != [[7, 1], [0, 2]])),
        ),
        (
            "the ends apart",
            Box::new(|fc| fc.geometry[0].points.get_mut("2").unwrap()[0] += 1e-6),
        ),
        (
            "a constraint gone",
            Box::new(|fc| fc.constraints.retain(|c| c.name != "s_k0000025")),
        ),
    ];
    for (what, change) in changes {
        let v = verdict(p, Some(&doctored(fc, |fc| change(fc))));
        assert!(v.excused.is_empty() && v.how.len() == 1, "{what}: {v:?}");
    }
}

#[test]
fn a_circle_split_where_a_tangent_on_holds_an_end_shares_it_as_a_tangent_at() {
    // edit_134_362: the circle c0000031 split at p0000035, which the tangent_on k0000038 holds
    // n0000037's start at, and at another position. Silico shares the point and the
    // tangent_on becomes the tangent_at there (#se-tangent-on-onto-the-split-curve), the pieces' own
    // two radii and centres one: 29 degrees of freedom before, 30 after, the new point's one
    // along the circle. FreeCAD 1.1.3 drops the tangency, which the harness puts back so.
    let (prepared, theirs) = swept_all(&[(134, 362)]);
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert_eq!(s.ours.dofs, 30);
    assert!(s.edited.sketch.constraints.iter().any(|k| {
        k.id == id("k0000038")
            && matches!(&k.form, Form::TangentAt { at, .. } if at.element() == Some(&id("p0000035")))
    }));
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.modulo
            .contains(&"se-tangent-on-onto-the-split-curve".to_owned()),
        "{v:?}"
    );
}

#[test]
fn a_trimmed_end_two_cutters_cut_at_one_place_is_excused_only_for_freecads_other_join() {
    // `sketch-edit-sweep --seed 84 --count 500`'s case 466: n0000005 trimmed where the
    // upright n0000013 crosses it, at c0000019's tangent contact. Silico holds the new end
    // on the circle, its tangency the end's; FreeCAD 1.1.3 holds it on n0000013, the
    // tangency kept edge to edge (Fable, 2026-10-30, #se-of-cuts-within-1e-7-mm).
    let mut sweep = silico_oracle::generate::sketch_edit_cases(84, 500).unwrap();
    let case = sweep.swap_remove(466);
    assert_eq!(case.name, "edit_84_466");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let p = &prepared[0];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.starts_with("a trimmed end that two cutters cut at one place"))
            && v.modulo.iter().any(|c| c == "se-of-cuts-within-1e-7-mm"),
        "{v:?}"
    );
    let index = |fc: &FreecadEdited, element: &str| {
        let i = p.model.elements.iter().position(|e| e == element).unwrap();
        let id = fc.ids_before[i];
        i32::try_from(fc.geometry.iter().position(|g| g.id == id).unwrap()).unwrap()
    };
    let joined = "FreeCAD has PointOnObject(w0000000, n0000013), Silico hasn't";
    // FreeCAD joining the circle, the cutter Silico takes: no tie, reported.
    let same = doctored(&theirs[0], |fc| {
        let (upright, circle) = (index(fc, "n0000013"), index(fc, "c0000019"));
        let c = fc
            .constraints
            .iter_mut()
            .find(|c| c.kind == "PointOnObject" && c.refs[1] == [upright, 0])
            .unwrap();
        c.refs[1] = [circle, 0];
    });
    let v = verdict(p, Some(&same));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
    // The upright drawn 1e-6 mm off the cut: no longer cutting at one place, reported.
    let mut off = p.clone();
    for q in &mut off.sketch.points {
        if q.id == id("p0000011") || q.id == id("p0000012") {
            q.x = silico_core::document::Coordinate::new(q.x.mm() + 1e-6).unwrap();
        }
    }
    let v = verdict(&off, theirs[0].as_ref());
    assert!(v.how.iter().any(|h| h.contains(joined)), "{v}");
    // FreeCAD's edge tangency gone, so nothing of the tie's form to set aside; or the circle
    // drawn 1e-6 mm off the cut (its centre, above it, raised): no tie, the join reported.
    let edgeless = doctored(&theirs[0], |fc| {
        fc.constraints.retain(|c| c.name != "s_k0000020");
    });
    let v = verdict(p, Some(&edgeless));
    assert!(v.how.iter().any(|h| h.contains(joined)), "{v}");
    let mut moved = p.clone();
    for q in &mut moved.sketch.points {
        if q.id == id("p0000018") {
            q.y = silico_core::document::Coordinate::new(q.y.mm() + 1e-6).unwrap();
        }
    }
    let v = verdict(&moved, theirs[0].as_ref());
    assert!(v.how.iter().any(|h| h.contains(joined)), "{v}");
    // FreeCAD making the end tangency too (beside its edge one): the forms agree, so no tie,
    // the join reported.
    let both_forms = doctored(&theirs[0], |fc| {
        let (upright, circle) = (index(fc, "n0000013"), index(fc, "c0000019"));
        let end = fc
            .constraints
            .iter()
            .find(|c| c.kind == "PointOnObject" && c.refs[1] == [upright, 0])
            .unwrap()
            .refs[0];
        fc.constraints.push(FcConstraint {
            kind: "Tangent".to_owned(),
            refs: vec![end, [circle, 0]],
            value: 0.0,
            driving: true,
            name: "s_k0000020".to_owned(),
        });
    });
    let v = verdict(p, Some(&both_forms));
    assert!(
        v.excused.iter().all(|e| !e.starts_with("a trimmed end"))
            && v.how.iter().any(|h| h.contains(joined)),
        "{v}"
    );
    // Silico's end held on the upright too: FreeCAD's join is Silico's, no tie.
    let held = changed(&case, p, |sketch| {
        sketch.constraints.push(SketchConstraint {
            id: id("k0000099"),
            form: Form::On {
                point: Reference::Element(id("w0000000")),
                curve: Reference::Element(id("n0000013")),
            },
        });
    });
    let v = verdict(&held, theirs[0].as_ref());
    assert!(
        v.excused.iter().all(|e| !e.starts_with("a trimmed end")),
        "{v}"
    );
    // Another difference beside the join: FreeCAD's horizontal k0000009 gone, reported
    // still, the tie excused.
    let other = doctored(&theirs[0], |fc| {
        fc.constraints.retain(|c| c.name != "s_k0000009");
    });
    let v = verdict(p, Some(&other));
    assert!(
        !v.excused.is_empty()
            && v.how.iter().any(|h| h.contains("k0000009"))
            && !v.how.iter().any(|h| h.contains(joined)),
        "{v}"
    );
}

#[test]
fn a_line_trimmed_in_two_at_a_contact_keeps_its_tangency_on_the_piece_ending_there_alone() {
    // `sketch-edit-sweep --seed 137 --count 500`'s case 34: n0000005, along y = -11.632, loses
    // the span between c0000023, which it's held tangent to where the free upright n0000016
    // crosses it too, and c0000027. Silico holds the first piece's new end by the tangency, which
    // leaves none for the piece past the other cut, as FreeCAD 1.1.3 does where the circle cuts;
    // here its tie-break takes the upright, and copies the edge tangency to both pieces
    // (#se-of-cuts-within-1e-7-mm). By hand: the contact is under c0000023's centre (13.859,
    // -7.807), its radius 3.825 below; c0000027's centre (24.308, -8.207) is 3.425 above the
    // line, so with its radius, 3.825, it crosses sqrt(3.825^2 - 3.425^2) to the centre's left.
    let (p, theirs) = swept(137, 34);
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused.len() == 1
            && v.excused[0].starts_with(
                "a trimmed end that two cutters cut at one place: Silico holds it on c0000023"
            ),
        "{v:?}"
    );
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let tangent = s.edited.sketch.constraints.iter();
    let tangent: Vec<&SketchConstraint> = tangent
        .filter(|k| {
            matches!(
                k.form,
                Form::Tangent { .. } | Form::TangentOn { .. } | Form::TangentAt { .. }
            )
        })
        .collect();
    assert!(
        matches!(&tangent[..], [k] if k.id == id("k0000024")
            && matches!(&k.form, Form::TangentOn { a, at, b, .. }
                if a.element() == Some(&id("n0000005"))
                    && at.element() == Some(&id("w0000000"))
                    && b.element() == Some(&id("c0000023")))),
        "{tangent:?}"
    );
    let [before, edited, solved] = silicos_places(&p);
    let crossing = [24.308 - 2.9_f64.sqrt(), -11.632];
    for at in [&edited, &solved] {
        assert!(apart(at["w0000000"], [13.859, -11.632]) <= VALUE_TOLERANCE);
        assert!(apart(at["w0000001"], crossing) <= VALUE_TOLERANCE, "{at:?}");
        for (id, was) in &before {
            assert!(apart(at[id], *was) <= VALUE_TOLERANCE, "{id}: {at:?}");
        }
        assert_eq!(at.len(), before.len() + 2);
    }
    // 14 points and 2 radii, 30 unknowns, less 12 equations: a direction each from k0000009,
    // 10, 17, and the two angles, a value each from k0000011, 12, 13, and 25, the crossing's
    // `on`, and the end tangency's two.
    assert_eq!(s.ours.dofs, 18);
}

/// The line n0000001 from (`from`, 0) to (`from` + 20, 0) trimmed in two about (`pick`, 0), in a
/// sketch of the rest of its points, lines, and circles, and its constraints, written as
/// `fields` but for the line's own: Silico's side, FreeCAD's, and Silico's tangencies, each with
/// its curve and whether it's an end's.
fn trimmed_in_two(
    [from, pick]: [i32; 2],
    [points, lines, circles, constraints]: [&str; 4],
) -> (Prepared, Option<Theirs>, Vec<(String, String, bool)>) {
    let to = from + 20;
    let fields = format!(
        r#""points": [{{"id": "p0000001", "x": {from}, "y": 0, "construction": false}}, {{"id": "p0000002", "x": {to}, "y": 0, "construction": false}}, {points}],
        "lines": [{{"id": "n0000001", "from": "p0000001", "to": "p0000002", "construction": false}}, {lines}],
        "circles": [{circles}], "arcs": [], "constraints": [{constraints}]"#
    );
    let case = case_of(
        "trim_in_two",
        &fields,
        Edit::Trim {
            curve: "n0000001".to_owned(),
            pick: [f64::from(pick), 0.0],
        },
    );
    let p = prepare(&case, &mut SketchWorker::start().unwrap()).unwrap();
    let theirs = freecad_outcomes(std::slice::from_ref(&p))
        .unwrap()
        .remove(0);
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let named = |r: &Reference| r.element().unwrap().as_str().to_owned();
    let constraints = s.edited.sketch.constraints.iter();
    let tangent = constraints
        .filter_map(|k| match &k.form {
            Form::Tangent { a, b, .. } => Some((named(a), named(b), false)),
            Form::TangentOn { a, b, .. } => Some((named(a), named(b), true)),
            _ => None,
        })
        .collect();
    (p, theirs, tangent)
}

/// `curve`'s tangency with `cutter`, an end's or edge to edge, as [`trimmed_in_two`] has it.
fn touching(curve: &str, cutter: &str, end: bool) -> (String, String, bool) {
    (curve.to_owned(), cutter.to_owned(), end)
}

#[test]
fn a_line_trimmed_in_two_at_a_held_end_keeps_an_edge_tangency_there_on_both_pieces() {
    // The span lost is between x = 8, where the free upright n0000002 crosses the line,
    // n0000003 starts, held `on` it, and the circle c0000005 (centre (8, 5), radius 5) touches it,
    // held tangent; and x = 14, where n0000004 crosses it. A cutter's held end goes before a
    // tangency (#se-of-cuts-within-1e-7-mm, rank 1), so Silico's first piece ends at that point,
    // and the tangency, not its end's, goes to both of the line's pieces
    // (#se-constraints-on-the-curve-itself), as FreeCAD's does, whose tie-break takes the upright.
    let (p, theirs, tangent) = trimmed_in_two(
        [0, 11],
        [
            r#"{"id": "p0000003", "x": 8, "y": -3, "construction": false}, {"id": "p0000004", "x": 8, "y": 3, "construction": false}, {"id": "p0000005", "x": 8, "y": 0, "construction": false}, {"id": "p0000006", "x": 4, "y": -6, "construction": false}, {"id": "p0000007", "x": 14, "y": -3, "construction": false}, {"id": "p0000008", "x": 14, "y": 3, "construction": false}, {"id": "p0000009", "x": 8, "y": 5, "construction": false}"#,
            r#"{"id": "n0000002", "from": "p0000003", "to": "p0000004", "construction": false}, {"id": "n0000003", "from": "p0000005", "to": "p0000006", "construction": false}, {"id": "n0000004", "from": "p0000007", "to": "p0000008", "construction": false}"#,
            r#"{"id": "c0000005", "center": "p0000009", "radius": 5, "construction": false}"#,
            r#"{"id": "k0000001", "type": "on", "point": "p0000005", "curve": "n0000001"}, {"id": "k0000002", "type": "tangent", "a": "n0000001", "b": "c0000005", "side": "left"}"#,
        ],
    );
    let each = ["n0000001", "w0000001"].map(|piece| touching(piece, "c0000005", false));
    assert_eq!(tangent, each);
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused.len() == 1
            && v.excused[0].starts_with(
                "a trimmed end that two cutters cut at one place: Silico's is the cutter's own end p0000005"
            ),
        "{v:?}"
    );
}

#[test]
fn a_line_trimmed_in_two_where_two_circles_touch_it_keeps_the_others_tangency_on_both_pieces() {
    // c0000003 below the line and c0000004 above it, radius 5, touch it at (8, 0), each held
    // tangent; n0000002 crosses it at x = 14. Both sides take c0000003, Silico by its ID, and make
    // its tangency the end's; the other's is with no cutter of a new end, so it goes to both of
    // the line's pieces. (With the two circles the other way up, FreeCAD's tie-break takes
    // c0000004, and the case is reported.)
    let circles = r#"{"id": "c0000003", "center": "p0000005", "radius": 5, "construction": false}, {"id": "c0000004", "center": "p0000006", "radius": 5, "construction": false}"#;
    let (p, theirs, tangent) = trimmed_in_two(
        [0, 11],
        [
            r#"{"id": "p0000003", "x": 14, "y": -3, "construction": false}, {"id": "p0000004", "x": 14, "y": 3, "construction": false}, {"id": "p0000005", "x": 8, "y": -5, "construction": false}, {"id": "p0000006", "x": 8, "y": 5, "construction": false}"#,
            r#"{"id": "n0000002", "from": "p0000003", "to": "p0000004", "construction": false}"#,
            circles,
            r#"{"id": "k0000001", "type": "tangent", "a": "n0000001", "b": "c0000003", "side": "right"}, {"id": "k0000002", "type": "tangent", "a": "n0000001", "b": "c0000004", "side": "left"}"#,
        ],
    );
    assert_eq!(
        tangent,
        [
            touching("n0000001", "c0000003", true),
            touching("n0000001", "c0000004", false),
            touching("w0000002", "c0000004", false),
        ]
    );
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(v.excused.is_empty(), "{v:?}");
}

#[test]
fn a_line_held_on_the_origin_is_trimmed_in_two_there_as_anywhere_else() {
    // The line from (-10, 0) to (10, 0), held on the origin, which no curve ends at: where the
    // upright n0000002 crosses it and c0000004 (centre (0, 5), radius 5) touches it, held
    // tangent; n0000003 crosses it at x = 6. FreeCAD takes the upright, the lower GeoId, and
    // copies the tangency to both pieces; Silico's is the first piece's end's alone.
    let (p, theirs, tangent) = trimmed_in_two(
        [-10, 3],
        [
            r#"{"id": "p0000003", "x": 0, "y": -3, "construction": false}, {"id": "p0000004", "x": 0, "y": 3, "construction": false}, {"id": "p0000005", "x": 6, "y": -3, "construction": false}, {"id": "p0000006", "x": 6, "y": 3, "construction": false}, {"id": "p0000007", "x": 0, "y": 5, "construction": false}"#,
            r#"{"id": "n0000002", "from": "p0000003", "to": "p0000004", "construction": false}, {"id": "n0000003", "from": "p0000005", "to": "p0000006", "construction": false}"#,
            r#"{"id": "c0000004", "center": "p0000007", "radius": 5, "construction": false}"#,
            r#"{"id": "k0000001", "type": "on", "point": "origin", "curve": "n0000001"}, {"id": "k0000002", "type": "tangent", "a": "n0000001", "b": "c0000004", "side": "left"}"#,
        ],
    );
    assert_eq!(tangent, [touching("n0000001", "c0000004", true)]);
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused.len() == 1
            && v.excused[0].starts_with(
                "a trimmed end that two cutters cut at one place: Silico holds it on c0000004"
            ),
        "{v:?}"
    );
}

// ---- The sweeps' reruns (#541): FreeCAD varying run to run ----

/// split_level_line (the level line (0, 0) to (10, 0) split at x 4), its FreeCAD outcome
/// from one run, and FreeCAD's outcome with the split point, n0000003's end and w0000001's
/// start (FreeCAD's geometry 0 at 2 and 1 at 1), at x `at`, before the solve and after it.
fn split_at(at: f64) -> (EditCase, Prepared, Option<Theirs>, Theirs) {
    let (mut cases, mut prepared, mut theirs) = both(&["split_level_line"]);
    let (case, p, fc) = (cases.remove(0), prepared.remove(0), theirs.remove(0));
    agrees(&verdict(&p, fc.as_ref()));
    let slid = doctored(&fc, |fc| {
        for list in [&mut fc.edited, &mut fc.geometry] {
            for (g, pos) in [(0, "2"), (1, "1")] {
                let place = list[g].points.get_mut(pos).unwrap();
                assert_eq!(*place, [4.0, 0.0], "geometry {g} at {pos}");
                place[0] = at;
            }
        }
    });
    (case, p, fc, slid)
}

/// What FreeCAD's runs gave, where they varied.
fn varied_as(reran: &Reran) -> (&[String], &[String]) {
    match reran {
        Reran::Varied { varied, uncompared } => (varied, uncompared),
        other => panic!("FreeCAD's runs didn't vary: {other:?}"),
    }
}

#[test]
fn a_sweep_case_freecad_slides_otherwise_in_one_run_is_left_uncompared_only_there() {
    // FreeCAD's sweep run leaves the split point, free to slide along the line, at x 4.5, and
    // its two runs alone at 4, where Silico's is: the places differ in the sweep's run alone,
    // at the two FreeCAD places that are Silico's w0000000, each 0.5 mm apart, before the
    // solve and after it. Every difference is one of those, so none is compared.
    let (_, p, fc, slid) = split_at(4.5);
    let first = verdict(&p, Some(&slid));
    assert!(first.how.iter().any(|h| h.contains("w0000000")), "{first}");
    let runs = [Some(slid), fc.clone(), fc.clone()];
    let (v, reran) = rejudge(&p, &runs);
    agrees(&v);
    let (varied, uncompared) = varied_as(&reran);
    assert_eq!(
        varied,
        [
            "its places after the edit, before the solve (2 places or radii, up to 5e-1 mm apart)",
            "its places after the solve (2 places or radii, up to 5e-1 mm apart)",
        ]
    );
    // Each of the sweep's run's differences, said as that run gave it.
    let said: Vec<String> = first.how.iter().map(|h| format!("{h} (run 1)")).collect();
    assert_eq!(uncompared, said);
    // Where every run slides it, FreeCAD reproduces its answer: compared in full.
    let (_, p, _, slid) = split_at(4.5);
    let runs = [Some(slid.clone()), Some(slid.clone()), Some(slid)];
    let (v, reran) = rejudge(&p, &runs);
    assert_eq!(reran, Reran::Alike);
    assert_eq!(v, first);
}

#[test]
fn a_difference_every_run_of_freecad_reproduces_is_kept_beside_one_it_varies_on() {
    // Silico's horizontal k0000004 dropped: FreeCAD's Horizontal unmatched and one freedom
    // more (2 against 1, the split point's slide and the line's tilt), against every run of
    // FreeCAD; and the sweep's run sliding the split point to 4.5, which the runs alone don't.
    // Only the slide is left uncompared.
    let (case, p, fc, slid) = split_at(4.5);
    let p = changed(&case, &p, |s| {
        s.constraints.retain(|c| c.id != id("k0000004"));
    });
    let reproduced = [
        "FreeCAD has Horizontal(n0000003) (from k0000004), Silico hasn't",
        "degrees of freedom 2 against FreeCAD's 1",
    ];
    let first = verdict(&p, Some(&slid));
    assert!(first.how.len() > reproduced.len(), "{first}");
    let (v, reran) = rejudge(&p, &[Some(slid), fc.clone(), fc]);
    assert_eq!(v.how, reproduced, "{v}");
    let (_, uncompared) = varied_as(&reran);
    assert_eq!(uncompared.len(), first.how.len() - reproduced.len());
    assert!(
        uncompared
            .iter()
            .all(|u| u.contains("w0000000") && u.ends_with("(run 1)")),
        "{uncompared:?}"
    );
}

#[test]
fn freecads_runs_within_the_drag_band_of_each_other_are_one_answer() {
    // The sweep's run 4e-7 mm off Silico's split point (past the comparison's 1e-8), the runs
    // alone on it: within REPRODUCED (5e-7) of each other, so FreeCAD's answer is the same,
    // and Silico's 4e-7 from it a difference. 6e-7 off, FreeCAD's answer varies there, and
    // what only the sweep's run gives isn't compared.
    assert_eq!(REPRODUCED, 5e-7);
    let (_, p, fc, near) = split_at(4.0 + 4e-7);
    let first = verdict(&p, Some(&near));
    assert!(!first.how.is_empty(), "{first}");
    let (v, reran) = rejudge(&p, &[Some(near), fc.clone(), fc.clone()]);
    assert_eq!(reran, Reran::Alike);
    assert_eq!(v, first);
    let (_, p, fc, far) = split_at(4.0 + 6e-7);
    let (v, reran) = rejudge(&p, &[Some(far), fc.clone(), fc]);
    agrees(&v);
    varied_as(&reran);
}

#[test]
fn where_freecad_raises_in_one_run_its_edits_in_the_others_are_compared() {
    // FreeCAD's split raising in one run and made in the other two, alike: what the two give
    // against Silico's is compared, a difference whichever run raised; what the raise gives
    // isn't.
    let raised = Theirs::Failed("ValueError: split failed".to_owned());
    let refused =
        "FreeCAD refused (its edit raised: ValueError: split failed); Silico made the edit";
    let (case, p, fc, _) = split_at(4.0);
    let outcome = "its outcome (run 1 raised \"ValueError: split failed\", run 2 made the edit, run 3 made the edit)";
    // The sweep's run raising, Silico's edit as FreeCAD's alone: no difference left.
    let (v, reran) = rejudge(&p, &[Some(raised.clone()), fc.clone(), fc.clone()]);
    agrees(&v);
    let (varied, uncompared) = varied_as(&reran);
    assert_eq!(varied, [outcome]);
    assert_eq!(uncompared, [format!("{refused} (run 1)")]);
    // Silico's horizontal dropped (as above): its two differences, from the two runs that
    // made the edit, whichever raised.
    let p = changed(&case, &p, |s| {
        s.constraints.retain(|c| c.id != id("k0000004"));
    });
    let reproduced = [
        "FreeCAD has Horizontal(n0000003) (from k0000004), Silico hasn't",
        "degrees of freedom 2 against FreeCAD's 1",
    ];
    for runs in [
        [Some(raised.clone()), fc.clone(), fc.clone()],
        [fc.clone(), Some(raised.clone()), fc.clone()],
    ] {
        let (v, reran) = rejudge(&p, &runs);
        assert_eq!(v.how, reproduced, "{v}");
        let (_, uncompared) = varied_as(&reran);
        assert_eq!(uncompared.len(), 1, "{uncompared:?}");
        assert!(uncompared[0].starts_with(refused), "{uncompared:?}");
    }
}

#[test]
fn a_difference_is_reproduced_whatever_freecad_says_beside_it() {
    // FreeCAD's solve failing (-1) in every run, where Silico's solves: a difference each run
    // gives, though the values FreeCAD's line lists beside it differ, its length k0000005
    // 10.5 in the second run (which that run gives as a difference of its own, left
    // uncompared).
    let (_, p, fc, _) = split_at(4.0);
    let failed = doctored(&fc, |fc| fc.after.code = -1);
    let longer = doctored(&Some(failed.clone()), |fc| {
        let length = fc
            .constraints
            .iter_mut()
            .find(|c| c.name == "s_k0000005")
            .unwrap();
        assert_eq!(length.value, 10.0);
        length.value = 10.5;
    });
    let first = verdict(&p, Some(&failed));
    assert_eq!(first.how.len(), 1, "{first}");
    assert!(
        first.how[0].starts_with("FreeCAD's solve gave -1 (degrees of freedom 1, values ")
            && first.how[0].ends_with("), Silico's a solution"),
        "{first}"
    );
    let (v, reran) = rejudge(&p, &[Some(failed.clone()), Some(longer), Some(failed)]);
    assert_eq!(v.how, first.how, "{v}");
    let (varied, uncompared) = varied_as(&reran);
    assert_eq!(varied, ["its constraints"]);
    assert!(
        uncompared
            .iter()
            .any(|u| u.contains("10.5") && u.ends_with("(run 2)")),
        "{uncompared:?}"
    );
    assert!(
        !uncompared
            .iter()
            .any(|u| u.starts_with("FreeCAD's solve gave")),
        "{uncompared:?}"
    );
}

#[test]
fn a_refusal_the_note_doesnt_give_is_a_difference_whatever_freecads_runs_answer() {
    // Silico refusing the split for a reason of no rule of the note's: a difference against
    // the edit FreeCAD made and against its raise alike, so its runs varying leaves it whole.
    let (_, p, fc, _) = split_at(4.0);
    let p = Prepared {
        silico: SilicoSide::Refused(Refusal::from("refused by hand")),
        ..p
    };
    assert_eq!(rule(&p), None);
    let raised = Theirs::Failed("ValueError: split failed".to_owned());
    let first = verdict(&p, fc.as_ref());
    assert_eq!(first.how.len(), 1, "{first}");
    let (v, reran) = rejudge(&p, &[fc.clone(), Some(raised), fc]);
    assert_eq!(v, first);
    let (varied, uncompared) = varied_as(&reran);
    assert_eq!(varied.len(), 1, "{varied:?}");
    assert!(uncompared.is_empty(), "{uncompared:?}");
}

#[test]
fn a_rerun_the_harness_fails_on_or_a_crash_ended_alike_leaves_the_first_run_compared() {
    let (_, p, fc, slid) = split_at(4.5);
    let first = verdict(&p, Some(&slid));
    // The harness's own failure in a run alone: the sweep's run's verdict, unjudged.
    let harness = Theirs::Harness("KeyError: 'geometry'".to_owned());
    let (v, reran) = rejudge(&p, &[Some(slid), fc, Some(harness)]);
    assert_eq!(v, first);
    assert!(
        matches!(&reran, Reran::Unjudged(why) if why.contains("run 3") && why.contains("KeyError")),
        "{reran:?}"
    );
    // FreeCAD crashing every run, the same way, its last output aside: one answer.
    let crashed = |tail: &str| {
        Theirs::Lost(format!(
            "FreeCAD crashed building it by a segmentation fault (signal: 11 (SIGSEGV)); its last output:\n{tail}"
        ))
    };
    let first = verdict(&p, Some(&crashed("at 0x7f01")));
    assert_eq!(first.how.len(), 1, "{first}");
    let runs = [
        Some(crashed("at 0x7f01")),
        Some(crashed("at 0x7f02")),
        Some(crashed("at 0x7f03")),
    ];
    let (v, reran) = rejudge(&p, &runs);
    assert_eq!(reran, Reran::Alike);
    assert_eq!(v, first);
}

/// FreeCAD's split_level_line outcome `fc` with its split point (n0000003's end and
/// w0000001's start) at x `before` before the solve and `after` after it.
fn rv550_at(fc: &Option<Theirs>, before: f64, after: f64) -> Theirs {
    doctored(fc, |fc| {
        for (list, at) in [(&mut fc.edited, before), (&mut fc.geometry, after)] {
            for (g, pos) in [(0, "2"), (1, "1")] {
                list[g].points.get_mut(pos).unwrap()[0] = at;
            }
        }
    })
}

#[test]
fn rv550_silico_a_millimetre_off_every_run_is_kept_where_freecad_jitters_1e6() {
    // Review of #550: FreeCAD's runs put the split point at 5, 5 + 1e-6 and 5 - 1e-6, past
    // REPRODUCED of each other, and Silico's at 4, a millimetre from every one of them: no run
    // agrees with Silico there, so the difference is kept.
    let (_, p, fc, _) = split_at(4.0);
    let runs = [
        Some(rv550_at(&fc, 5.0, 5.0)),
        Some(rv550_at(&fc, 5.0 + 1e-6, 5.0 + 1e-6)),
        Some(rv550_at(&fc, 5.0 - 1e-6, 5.0 - 1e-6)),
    ];
    let (v, reran) = rejudge(&p, &runs);
    assert!(
        v.how.iter().any(|h| h.contains("w0000000")),
        "{v}\n{reran:?}"
    );
    // Every one of the first run's differences, each a place of w0000000's.
    let first = verdict(&p, runs[0].as_ref());
    assert!(!first.how.is_empty());
    assert_eq!(v.how, first.how, "{reran:?}");
    varied_as(&reran);
}

#[test]
fn where_freecads_solve_fails_in_some_runs_the_places_are_compared_with_its_solution() {
    // FreeCAD's solve succeeding in the sweep's run, the split point at 5 after it, and failing
    // (-1) in the two alone; Silico's solved, its point at 4, a millimetre from FreeCAD's only
    // solution: the places are compared against the run whose solve succeeded, a difference.
    // The failures, Silico's solving where they don't, are what's left uncompared.
    let (_, p, fc, _) = split_at(4.0);
    let solved = rv550_at(&fc, 4.0, 5.0);
    let failed = doctored(&Some(solved.clone()), |fc| fc.after.code = -1);
    let first = verdict(&p, Some(&solved));
    assert!(
        !first.how.is_empty() && first.how.iter().all(|h| h.contains("w0000000")),
        "{first}"
    );
    for runs in [
        [
            Some(solved.clone()),
            Some(failed.clone()),
            Some(failed.clone()),
        ],
        [
            Some(failed.clone()),
            Some(failed.clone()),
            Some(solved.clone()),
        ],
    ] {
        let (v, reran) = rejudge(&p, &runs);
        assert_eq!(v.how, first.how, "{reran:?}");
        let (_, uncompared) = varied_as(&reran);
        assert_eq!(uncompared.len(), 1, "{uncompared:?}");
        assert!(
            uncompared[0].starts_with("FreeCAD's solve gave -1 ("),
            "{uncompared:?}"
        );
    }
}

#[test]
fn a_crash_and_a_hang_are_two_answers_and_a_loss_every_run_is_still_a_difference() {
    // FreeCAD crashing in two runs and hanging in the third: two ways of ending, which aren't
    // one answer; but FreeCAD gave no outcome in any run, where Silico made the edit, so that
    // difference is every run's and kept.
    let (_, p, _, _) = split_at(4.0);
    let crashed = Theirs::Lost("FreeCAD crashed building it (exit status: 1)".to_owned());
    let hung = Theirs::Lost("FreeCAD took longer than 120 s building it".to_owned());
    let first = verdict(&p, Some(&crashed));
    assert_eq!(first.how.len(), 1, "{first}");
    let (v, reran) = rejudge(&p, &[Some(crashed.clone()), Some(hung), Some(crashed)]);
    let (varied, uncompared) = varied_as(&reran);
    assert!(
        varied.len() == 1 && varied[0].starts_with("its outcome ("),
        "{varied:?}"
    );
    assert!(uncompared.is_empty(), "{uncompared:?}");
    assert_eq!(v.how, first.how);
}

#[test]
fn an_edit_freecad_made_in_one_run_alone_is_still_compared_with_silicos() {
    // FreeCAD raising in two runs and making the edit in one: what its edit made there (its
    // constraints, its degrees of freedom) is its edit code's, not what varies, so Silico's
    // horizontal dropped is compared with it, two differences kept; only the raise, the kind
    // of outcome the other runs gave, is left uncompared.
    let (case, p, fc, _) = split_at(4.0);
    let p = changed(&case, &p, |s| {
        s.constraints.retain(|c| c.id != id("k0000004"));
    });
    let raised = Theirs::Failed("ValueError: split failed".to_owned());
    let (v, reran) = rejudge(&p, &[Some(raised.clone()), fc, Some(raised)]);
    assert_eq!(
        v.how,
        [
            "FreeCAD has Horizontal(n0000003) (from k0000004), Silico hasn't",
            "degrees of freedom 2 against FreeCAD's 1",
        ],
        "{reran:?}"
    );
    let (_, uncompared) = varied_as(&reran);
    assert_eq!(
        uncompared,
        [
            "FreeCAD refused (its edit raised: ValueError: split failed); Silico made the edit (run 1, 3)"
        ]
    );
}

#[test]
fn a_run_with_a_constraint_more_snaps_its_values_by_constraint_name() {
    // The sweep's run gives the length k0000005 as 10 + 4e-7 (past VALUE_TOLERANCE, 1e-9, of
    // Silico's 10, within REPRODUCED) and has, listed before it, a reference of the same kind
    // and references, s_k0000099, at 20; the runs alone give it as 10, without the reference.
    // Matched by name, the runs alone's length is the sweep's within REPRODUCED, one answer,
    // so Silico's 4e-7 from it is kept, whatever the count or the reference's value.
    let (_, p, fc, _) = split_at(4.0);
    let longer = doctored(&fc, |fc| {
        let at = fc
            .constraints
            .iter()
            .position(|c| c.name == "s_k0000005")
            .unwrap();
        let mut reference = fc.constraints[at].clone();
        assert_eq!(reference.value, 10.0);
        fc.constraints[at].value = 10.0 + 4e-7;
        reference.name = "s_k0000099".to_owned();
        reference.driving = false;
        reference.value = 20.0;
        fc.constraints.insert(at, reference);
    });
    let first = verdict(&p, Some(&longer));
    let length: Vec<&String> = first
        .how
        .iter()
        .filter(|h| h.contains("in Silico's (k0000005)"))
        .collect();
    assert_eq!(length.len(), 1, "{first}");
    let (v, reran) = rejudge(&p, &[Some(longer), fc.clone(), fc]);
    assert!(v.how.contains(length[0]), "{v}\n{reran:?}");
}
#[test]
fn a_sweep_reruns_at_most_its_cap_of_differing_cases_and_says_which_it_didnt() {
    // Five cases: one agreeing, four differing (Silico's split point moved to 4.5), the cap 2,
    // FreeCAD's runs alone stubbed with its first run: two cases run again (four runs alone),
    // each the same answer every run; the other two compared as their first run has it, each
    // said not to have been run again; the agreeing one not run again at all.
    let (case, p, fc, _) = split_at(4.0);
    let differs = changed(&case, &p, |s| {
        let q = s
            .points
            .iter_mut()
            .find(|q| q.id == id("w0000000"))
            .unwrap();
        q.x = silico_core::document::Coordinate::new(4.5).unwrap();
    });
    let mut prepared = vec![p];
    for n in 0..4 {
        prepared.push(Prepared {
            name: format!("differs_{n}"),
            ..differs.clone()
        });
    }
    let first = vec![fc.clone(); prepared.len()];
    let mut calls = Vec::new();
    let alone = |p: &Prepared| {
        calls.push(p.name.clone());
        Ok(fc.clone())
    };
    let mut nudged = Vec::new();
    let (verdicts, reruns) = rerun_differing(&prepared, first, 2, alone, |p| {
        nudged.push(p.name.clone());
        Ok(vec![fc.clone().unwrap(); 3])
    })
    .unwrap();
    assert_eq!(calls, ["differs_0", "differs_0", "differs_1", "differs_1"]);
    // Each run again still differs, so each is nudged once: the same answer again, which
    // settles nothing.
    assert_eq!(nudged, ["differs_0", "differs_1"]);
    assert_eq!(
        reruns.iter().map(|r| r.nudged).collect::<Vec<_>>(),
        [3, 3, 0, 0]
    );
    agrees(&verdicts[0]);
    assert!(verdicts[1..].iter().all(|v| !v.how.is_empty()));
    let said: Vec<(&str, usize, bool)> = reruns
        .iter()
        .map(|r| {
            let not_again =
                matches!(&r.reran, Reran::Unjudged(why) if why.starts_with("not run again"));
            (r.case.as_str(), r.runs, not_again)
        })
        .collect();
    assert_eq!(
        said,
        [
            ("differs_0", 3, false),
            ("differs_1", 3, false),
            ("differs_2", 1, true),
            ("differs_3", 1, true),
        ]
    );
    assert!(reruns[..2].iter().all(|r| r.reran == Reran::Alike));
}

#[test]
fn a_case_every_rerun_reproduces_is_left_uncompared_where_a_nudged_run_gives_silicos_answer() {
    // FreeCAD's split point at x 4.5 in the sweep's run and the runs alone, Silico's at 4:
    // compared in full, its places differ. One of the two nudged runs has it at 4, so the
    // case is settled, and each difference is said to be left uncompared.
    let (_, p, fc, slid) = split_at(4.5);
    let differs = verdict(&p, Some(&slid));
    assert!(!differs.how.is_empty());
    let run = |nudged: Vec<Theirs>| {
        let (verdicts, reruns) = rerun_differing(
            std::slice::from_ref(&p),
            vec![Some(slid.clone())],
            1,
            |_| Ok(Some(slid.clone())),
            |_| Ok(nudged.clone()),
        )
        .unwrap();
        let [v] = <[Verdict; 1]>::try_from(verdicts).unwrap();
        let [rerun] = <[_; 1]>::try_from(reruns).unwrap();
        (v, rerun)
    };
    let (v, rerun) = run(vec![slid.clone(), fc.unwrap()]);
    let Reran::Settled { why, uncompared } = &rerun.reran else {
        panic!("{rerun:?}");
    };
    assert!(why.contains("1 of its 2 nudged runs give"), "{why}");
    assert_eq!(*uncompared, differs.how);
    assert_eq!((rerun.runs, rerun.nudged), (3, 2));
    agrees(&v);
    assert_eq!(v.excused.last(), Some(why));
    assert_eq!(v.solved, 0);
    // No nudged run giving it, the case differs as it did.
    let (v, rerun) = run(vec![slid.clone(); 2]);
    assert_eq!(rerun.reran, Reran::Alike);
    assert_eq!(v, differs);
}

#[test]
fn a_run_with_a_curve_more_snaps_its_places_by_curve_not_by_count() {
    // The sweep's run puts the split point 4e-7 off Silico's after the solve; the runs alone
    // put it on Silico's, one of them with a curve more listed first (a copy of w0000001 as
    // geometry 99 at index 0, every constraint's reference shifted past it). Within
    // REPRODUCED of the first run, the split point is the same answer in every run, matched
    // by its curve's ID and kind whatever its index or the count, so Silico's 4e-7 from it is
    // kept.
    let (_, p, fc, _) = split_at(4.0);
    let off = rv550_at(&fc, 4.0, 4.0 + 4e-7);
    let more = curve_first(&rv550_at(&fc, 4.0, 4.0));
    let first = verdict(&p, Some(&off));
    assert!(
        !first.how.is_empty() && first.how.iter().all(|h| h.contains("w0000000")),
        "{first}"
    );
    let (v, reran) = rejudge(&p, &[Some(off), Some(more), fc]);
    assert_eq!(v.how, first.how, "{reran:?}");
}

/// `t` with a curve more listed first: a copy of its geometry 1 as geometry 99, at index 0
/// before the edit's solve and after it, every constraint's reference to a curve shifted past
/// it.
fn curve_first(t: &Theirs) -> Theirs {
    doctored(&Some(t.clone()), |fc| {
        for list in [&mut fc.edited, &mut fc.geometry] {
            let mut copy = list[1].clone();
            copy.id = 99;
            list.insert(0, copy);
        }
        for c in &mut fc.constraints {
            for r in &mut c.refs {
                if r[0] >= 0 {
                    r[0] += 1;
                }
            }
        }
    })
}

// ---- #550 round 3: a difference is left uncompared only where some run agrees with Silico ----

#[test]
fn rv550c_a_constraint_every_run_has_and_silico_hasnt_is_kept() {
    let (_, p, fc, _) = split_at(4.0);
    let with = |name: &str| {
        doctored(&fc, |fc| {
            let at = fc
                .constraints
                .iter()
                .position(|c| c.name == "s_k0000005")
                .unwrap();
            let mut r = fc.constraints[at].clone();
            r.name = name.to_owned();
            r.driving = false;
            r.value = 20.0;
            fc.constraints.push(r);
        })
    };
    let (one, two) = (with("s_k0000099"), with("s_k0000098"));
    let first = verdict(&p, Some(&one));
    assert!(!first.how.is_empty(), "{first}");
    let (v, reran) = rejudge(&p, &[Some(one), Some(two.clone()), Some(two)]);
    assert!(!v.how.is_empty(), "{first}\n{v}\n{reran:?}");
}

#[test]
fn rv550c_an_edit_no_run_of_freecad_makes_is_still_a_difference() {
    let (_, p, _, _) = split_at(4.0);
    let raised = Theirs::Failed("ValueError: split failed".to_owned());
    let crashed = Theirs::Lost("FreeCAD crashed building it (exit status: 1)".to_owned());
    assert_eq!(verdict(&p, Some(&raised)).how.len(), 1);
    let (v, reran) = rejudge(&p, &[Some(raised.clone()), Some(raised), Some(crashed)]);
    assert!(!v.how.is_empty(), "{v}\n{reran:?}");
}

/// `p` against three runs of FreeCAD, each giving a line with `kind` in it (in the first run's
/// own verdict too) whose FreeCAD side differs run to run, Silico's differing from all three:
/// the line is kept, as often as the run giving it least often does.
fn kept_whatever_freecad_says(p: &Prepared, runs: [Theirs; 3], kind: &str) {
    let given = |t: &Theirs| {
        verdict(p, Some(t))
            .how
            .iter()
            .filter(|h| h.contains(kind))
            .count()
    };
    let least = runs.iter().map(given).min().unwrap();
    assert!(least > 0, "{kind}: {}", verdict(p, Some(&runs[0])));
    let full: Vec<Vec<String>> = runs.iter().map(|t| verdict(p, Some(t)).how).collect();
    assert!(
        full.windows(2).any(|w| w[0] != w[1]),
        "{kind}: the runs' lines don't differ: {full:?}"
    );
    let runs = runs.map(Some);
    let (v, reran) = rejudge(p, &runs);
    let kept = v.how.iter().filter(|h| h.contains(kind)).count();
    assert_eq!(kept, least, "{kind}: {v}\n{reran:?}");
}

#[test]
fn every_kind_of_difference_is_kept_whatever_freecads_runs_say_beside_silicos() {
    let (case, p, fc, _) = split_at(4.0);
    let fc_with = |change: &dyn Fn(&mut FreecadEdited)| doctored(&fc, |fc| change(fc));
    let index_of = |fc: &FreecadEdited, name: &str| {
        fc.constraints.iter().position(|c| c.name == name).unwrap()
    };
    // FreeCAD's model malformed before the edit, by other constraints each run.
    kept_whatever_freecad_says(
        &p,
        [1, 2, 3].map(|i| fc_with(&|fc| fc.before.malformed = vec![i])),
        "FreeCAD's model of the sketch, before the edit, has malformed constraints",
    );
    // A curve FreeCAD has that Silico hasn't, of another kind each run (and so FreeCAD's
    // count of new curves otherwise than Silico's, a curve more or two).
    let extra = |kind: &'static str, n: usize| {
        move |fc: &mut FreecadEdited| {
            for k in 0..n {
                let mut g = fc.geometry[1].clone();
                g.id = 90 + i64::try_from(k).unwrap();
                g.kind = kind.to_owned();
                fc.geometry.push(g);
            }
        }
    };
    let runs = [
        fc_with(&extra("line", 1)),
        fc_with(&extra("arc", 2)),
        fc_with(&extra("point", 1)),
    ];
    kept_whatever_freecad_says(&p, runs.clone(), "FreeCAD has a ");
    kept_whatever_freecad_says(
        &p,
        runs,
        "Silico's edit made 1 new curves (w0000001), FreeCAD's ",
    );
    // Silico's piece another kind than FreeCAD's, FreeCAD's another each run.
    let kind = |k: &'static str| {
        move |fc: &mut FreecadEdited| {
            fc.geometry[1].kind = k.to_owned();
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&kind("arc")),
            fc_with(&kind("circle")),
            fc_with(&kind("ellipse")),
        ],
        "Silico's w0000001 is a line, FreeCAD's a ",
    );
    // FreeCAD's split pieces apart where Silico's are one point, joined otherwise each run.
    let apart = |also: Option<[i32; 2]>| {
        move |fc: &mut FreecadEdited| {
            fc.constraints
                .retain(|c| !(c.kind == "Tangent" && c.refs == [[0, 2], [1, 1]]));
            if let Some(other) = also {
                let mut c = fc.constraints[0].clone();
                c.kind = "Coincident".to_owned();
                c.refs = vec![[0, 2], other];
                c.name = String::new();
                c.driving = true;
                fc.constraints.push(c);
            }
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&apart(None)),
            fc_with(&apart(Some([1, 2]))),
            fc_with(&apart(None)),
        ],
        "Silico's point w0000000 is one point, which FreeCAD has apart",
    );
    // FreeCAD's length k0000005 otherwise than Silico's 10, otherwise each run.
    let length = |value: f64| {
        move |fc: &mut FreecadEdited| {
            let at = index_of(fc, "s_k0000005");
            fc.constraints[at].value = value;
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&length(10.5)),
            fc_with(&length(11.0)),
            fc_with(&length(12.0)),
        ],
        "in Silico's (k0000005), ",
    );
    // A constraint FreeCAD finds redundant or conflicting that Silico hasn't, otherwise each
    // run.
    let found = |conflicting: bool| {
        move |fc: &mut FreecadEdited| {
            let at = index_of(fc, "s_k0000005");
            let mut r = fc.constraints[at].clone();
            r.name = "s_k0000099".to_owned();
            r.driving = false;
            fc.constraints.push(r);
            let n = fc.constraints.len();
            if conflicting {
                fc.after.conflicting = vec![n];
            } else {
                fc.after.redundant = vec![n];
            }
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&found(false)),
            fc_with(&found(true)),
            fc_with(&found(false)),
        ],
        "FreeCAD finds its ",
    );
    // FreeCAD's degrees of freedom, its diagnostic lists, and its constraints malformed,
    // otherwise than Silico's, otherwise each run.
    kept_whatever_freecad_says(
        &p,
        [2, 3, 4].map(|d| fc_with(&|fc| fc.after.dof = d)),
        "degrees of freedom 1 against FreeCAD's ",
    );
    let listed = |name: &'static str| {
        move |fc: &mut FreecadEdited| {
            fc.after.redundant = vec![index_of(fc, name) + 1];
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&listed("s_k0000005")),
            fc_with(&listed("s_k0000004")),
            fc_with(&listed("s_k0000005")),
        ],
        "redundant [] against FreeCAD's ",
    );
    let malformed = |name: &'static str| {
        move |fc: &mut FreecadEdited| {
            fc.after.malformed = vec![index_of(fc, name) + 1];
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&malformed("s_k0000005")),
            fc_with(&malformed("s_k0000004")),
            fc_with(&malformed("s_k0000005")),
        ],
        "FreeCAD found constraints malformed: ",
    );
    // FreeCAD's solve failing otherwise each run, where Silico's solves.
    kept_whatever_freecad_says(
        &p,
        [-1, -3, -4].map(|code| fc_with(&|fc| fc.after.code = code)),
        "FreeCAD's solve gave ",
    );
    // A curve FreeCAD keeps that Silico's edit removed (n0000003, with what names it), at
    // another index in one run.
    let removed = changed(&case, &p, |s| {
        s.lines.retain(|l| l.id != id("n0000003"));
        s.constraints
            .retain(|c| !format!("{c:?}").contains("n0000003"));
    });
    let swapped = doctored(&fc, |fc| {
        for list in [&mut fc.edited, &mut fc.geometry] {
            list.swap(0, 1);
        }
        for c in &mut fc.constraints {
            for r in &mut c.refs {
                r[0] = match r[0] {
                    0 => 1,
                    1 => 0,
                    g => g,
                };
            }
        }
    });
    kept_whatever_freecad_says(
        &removed,
        [fc.clone().unwrap(), swapped.clone(), fc.clone().unwrap()],
        "FreeCAD keeps line n0000003 (geometry ",
    );
    // ... and its kind otherwise in one run.
    let arc = doctored(&Some(swapped.clone()), |fc| {
        fc.geometry[1].kind = "arc".to_owned()
    });
    kept_whatever_freecad_says(
        &removed,
        [fc.clone().unwrap(), arc, swapped],
        "FreeCAD keeps ",
    );
    // FreeCAD's model conflicting before the edit, by other constraints each run.
    kept_whatever_freecad_says(
        &p,
        [1, 2, 3].map(|i| fc_with(&|fc| fc.before.conflicting = vec![i])),
        "FreeCAD's model of the sketch, before the edit, has malformed constraints",
    );
    // A curve FreeCAD has that Silico hasn't, of one kind, elsewhere each run.
    let placed = |x: f64| {
        move |fc: &mut FreecadEdited| {
            let mut g = fc.geometry[1].clone();
            g.id = 90;
            for at in g.points.values_mut() {
                at[0] += x;
            }
            fc.geometry.push(g);
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&placed(1.0)),
            fc_with(&placed(2.0)),
            fc_with(&placed(3.0)),
        ],
        "FreeCAD has a ",
    );
    // Silico's points w0000000 and p0000002 joined by FreeCAD, through other places each
    // run: n0000003's end to w0000001's end, with or without the split's own Tangent.
    let joined = |tangent: bool| {
        move |fc: &mut FreecadEdited| {
            if !tangent {
                fc.constraints
                    .retain(|c| !(c.kind == "Tangent" && c.refs == [[0, 2], [1, 1]]));
            }
            let mut c = fc.constraints[0].clone();
            c.kind = "Coincident".to_owned();
            c.refs = vec![[0, 2], [1, 2]];
            c.name = String::new();
            c.driving = true;
            fc.constraints.push(c);
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&joined(true)),
            fc_with(&joined(false)),
            fc_with(&joined(true)),
        ],
        "FreeCAD joins ",
    );
    // A constraint FreeCAD finds redundant that Silico hasn't, another each run.
    let found_of = |name: &'static str| {
        move |fc: &mut FreecadEdited| {
            let at = index_of(fc, name);
            let mut r = fc.constraints[at].clone();
            r.name = "s_k0000099".to_owned();
            r.driving = false;
            fc.constraints.push(r);
            fc.after.redundant = vec![fc.constraints.len()];
        }
    };
    kept_whatever_freecad_says(
        &p,
        [
            fc_with(&found_of("s_k0000005")),
            fc_with(&found_of("s_k0000004")),
            fc_with(&found_of("s_k0000005")),
        ],
        "FreeCAD finds its ",
    );
}

#[test]
fn a_refusal_freecads_edits_dont_excuse_is_kept_whatever_each_edit_is() {
    // split_line_at_freecads_position: Silico refuses a split position off the line by the
    // note's rule, excused only where FreeCAD's pieces meet at the position's projection with
    // the far ends where they were; FreeCAD's first piece's start moved 1 mm, and its degrees
    // of freedom otherwise each run, the refusal against FreeCAD's edit is every run's.
    let (_, prepared, theirs) = both(&["split_line_at_freecads_position"]);
    let p = &prepared[0];
    assert!(rule(p).is_some(), "{:?}", p.silico);
    let moved = |dof: i32| {
        doctored(&theirs[0], |fc| {
            for list in [&mut fc.edited, &mut fc.geometry] {
                list[0].points.get_mut("1").unwrap()[0] += 1.0;
            }
            fc.after.dof += dof;
        })
    };
    kept_whatever_freecad_says(p, [moved(0), moved(1), moved(2)], "Silico refused (");
}

#[test]
fn a_radius_freecads_runs_give_otherwise_is_kept_where_silicos_differs_from_all() {
    // split_circle_at_two_positions: each arc's radius in FreeCAD's result 1, 1 + 1e-6 and 1 -
    // 1e-6 more than Silico's, before the solve and after it.
    let (_, prepared, theirs) = both(&["split_circle_at_two_positions"]);
    let p = &prepared[0];
    agrees(&verdict(p, theirs[0].as_ref()));
    let grown = |by: f64| {
        doctored(&theirs[0], |fc| {
            for list in [&mut fc.edited, &mut fc.geometry] {
                for g in list.iter_mut() {
                    if let Some(r) = &mut g.radius {
                        *r += by;
                    }
                }
            }
        })
    };
    let runs = [grown(1.0), grown(1.0 + 1e-6), grown(1.0 - 1e-6)];
    let first = verdict(p, Some(&runs[0]));
    let radii: Vec<&String> = first.how.iter().filter(|h| h.contains("radius")).collect();
    assert!(!radii.is_empty(), "{first}");
    let (v, reran) = rejudge(p, &runs.map(Some));
    for line in radii {
        assert!(v.how.contains(line), "{line}\n{v}\n{reran:?}");
    }
}

#[test]
fn a_dragged_point_freecads_runs_settle_otherwise_is_kept_where_silicos_differs_from_all() {
    // extend_probe_line_end_by_5: the drag slides the line to (5, 0)-(15, 0); FreeCAD's start
    // after the solve 1, 1 + 1e-6 and 1 - 1e-6 mm farther along x than Silico's in its three
    // runs, past the drag's band of every one.
    let (_, prepared, theirs) = both(&["extend_probe_line_end_by_5"]);
    let p = &prepared[0];
    agrees(&verdict(p, theirs[0].as_ref()));
    let slid = |by: f64| {
        doctored(&theirs[0], |fc| {
            fc.geometry[0].points.get_mut("1").unwrap()[0] += by;
        })
    };
    kept_whatever_freecad_says(
        p,
        [slid(1.0), slid(1.0 + 1e-6), slid(1.0 - 1e-6)],
        "which the drag moved, is at",
    );
}

/// The one case `name`, prepared, with FreeCAD's outcome of it.
fn one(name: &str) -> (Prepared, Option<Theirs>) {
    let (_, mut prepared, mut theirs) = both(&[name]);
    (prepared.remove(0), theirs.remove(0))
}

#[test]
fn a_circles_radius_freecads_solves_give_otherwise_is_kept_where_silicos_differs_from_all() {
    // split_line_at_tangent_contact_side: the circle the line is tangent to stays whole; its
    // radius after FreeCAD's solve 1, 1 + 1e-6 and 1 - 1e-6 more than Silico's.
    let (p, fc) = one("split_line_at_tangent_contact_side");
    agrees(&verdict(&p, fc.as_ref()));
    let grown = |by: f64| {
        doctored(&fc, |fc| {
            for g in &mut fc.geometry {
                if g.kind == "circle"
                    && let Some(r) = &mut g.radius
                {
                    *r += by;
                }
            }
        })
    };
    kept_whatever_freecad_says(
        &p,
        [grown(1.0), grown(1.0 + 1e-6), grown(1.0 - 1e-6)],
        "'s radius ",
    );
}

#[test]
fn a_reference_freecad_measures_otherwise_each_run_is_kept_where_silicos_differs() {
    // extend_line_beside_a_reference: a reference dimension the extend doesn't reach, which
    // FreeCAD measures 1, 1 + 1e-6 and 1 - 1e-6 more than Silico.
    let (p, fc) = one("extend_line_beside_a_reference");
    agrees(&verdict(&p, fc.as_ref()));
    let longer = |by: f64| {
        doctored(&fc, |fc| {
            for c in fc.constraints.iter_mut().filter(|c| !c.driving) {
                c.value += by;
            }
        })
    };
    kept_whatever_freecad_says(
        &p,
        [longer(1.0), longer(1.0 + 1e-6), longer(1.0 - 1e-6)],
        "reference ",
    );
}

#[test]
fn a_tangency_freecad_locks_otherwise_each_run_is_kept_where_silicos_differs() {
    // split_arc_keeps_end_tangents: each Tangent's angle in FreeCAD's result 0.5, 0.5 + 1e-6
    // and 0.5 - 1e-6 off, so the direction each tangency at an end is locked to isn't
    // Silico's in any run.
    let (p, fc) = one("split_arc_keeps_end_tangents");
    agrees(&verdict(&p, fc.as_ref()));
    let turned = |by: f64| {
        doctored(&fc, |fc| {
            for c in fc.constraints.iter_mut().filter(|c| c.kind == "Tangent") {
                c.value += by;
            }
        })
    };
    kept_whatever_freecad_says(
        &p,
        [turned(0.5), turned(0.5 + 1e-6), turned(0.5 - 1e-6)],
        "tangency ",
    );
}

#[test]
fn a_shared_arc_ends_neighbour_freecad_moves_otherwise_each_run_is_kept() {
    // extend_arc_start_with_tangent: FreeCAD's setRange leaves the neighbour's end where the
    // case drew it; here it moves it 1, 1 + 1e-6 and 1 - 1e-6 mm, past where the case drew it
    // in every run. The neighbour's end is found as the place whose move gives the line.
    let (p, fc) = one("extend_arc_start_with_tangent");
    agrees(&verdict(&p, fc.as_ref()));
    let Some(Theirs::Edited(edited)) = &fc else {
        panic!("{fc:?}");
    };
    let kind = "not where the case drew it";
    let nudged = |g: usize, pos: &str, by: f64| {
        let pos = pos.to_owned();
        doctored(&fc, move |fc| {
            fc.edited[g].points.get_mut(&pos).unwrap()[0] += by
        })
    };
    let (g, pos) = edited
        .edited
        .iter()
        .enumerate()
        .flat_map(|(g, geo)| geo.points.keys().map(move |pos| (g, pos.clone())))
        .find(|(g, pos)| {
            verdict(&p, Some(&nudged(*g, pos, 1.0)))
                .how
                .iter()
                .any(|h| h.contains(kind))
        })
        .unwrap();
    kept_whatever_freecad_says(
        &p,
        [
            nudged(g, &pos, 1.0),
            nudged(g, &pos, 1.0 + 1e-6),
            nudged(g, &pos, 1.0 - 1e-6),
        ],
        kind,
    );
}

#[test]
fn a_point_silicos_edit_writes_off_is_kept_where_a_run_of_freecad_moves_it_elsewhere() {
    // merge_apart: points merged from apart, so after the solve only the points neither
    // solve moved are compared by place; the bottom line's start p0000001, drawn at (0, 0),
    // written by Silico's edit (changed here) at (-1, 0), where Silico's solve leaves it.
    // FreeCAD's solve leaves it at (0, 0) in two runs and moves it 1e-6 in the third, which
    // then doesn't compare it: that isn't agreeing with Silico, so the difference is kept,
    // whichever run moved it. Where a run has it at Silico's place, it isn't.
    let (cases, prepared, theirs) = both(&["merge_apart"]);
    let p = changed(&cases[0], &prepared[0], |s| {
        let q = s
            .points
            .iter_mut()
            .find(|q| q.id == id("p0000001"))
            .unwrap();
        q.x = silico_core::document::Coordinate::new(-1.0).unwrap();
    });
    let at = |x: f64| {
        doctored(&theirs[0], |fc| {
            for g in &mut fc.geometry {
                for place in g.points.values_mut() {
                    if *place == [0.0, 0.0] {
                        place[0] = x;
                    }
                }
            }
        })
    };
    let (left, nudged, there) = (at(0.0), at(1e-6), at(-1.0));
    let kind = "Silico's point p0000001, which neither solve moved";
    let first = verdict(&p, Some(&left));
    assert!(first.how.iter().any(|h| h.contains(kind)), "{first}");
    assert!(
        !verdict(&p, Some(&nudged))
            .how
            .iter()
            .any(|h| h.contains(kind)),
        "the run whose solve moves it doesn't compare it"
    );
    for runs in [
        [left.clone(), nudged.clone(), left.clone()],
        [nudged.clone(), left.clone(), left.clone()],
    ] {
        let (v, reran) = rejudge(&p, &runs.map(Some));
        assert_eq!(
            v.how.iter().filter(|h| h.contains(kind)).count(),
            1,
            "{v}\n{reran:?}"
        );
    }
    let (v, reran) = rejudge(&p, &[Some(left), Some(nudged), Some(there)]);
    assert!(!v.how.iter().any(|h| h.contains(kind)), "{v}\n{reran:?}");
}

#[test]
fn a_circle_on_a_dragged_end_freecads_runs_size_otherwise_is_kept_where_silicos_differs() {
    // extend_probe_line_end_by_5, with a circle c0000099 of radius 2 about the dragged end
    // p0000002 in Silico's result (no hand case has one): its radius after FreeCAD's solve 1,
    // 1 + 1e-6 and 1 - 1e-6 more than Silico's in its three runs, past the drag's band of
    // every one.
    let (cases, prepared, theirs) = both(&["extend_probe_line_end_by_5"]);
    let SilicoSide::Edited(s) = &prepared[0].silico else {
        panic!("{:?}", prepared[0].silico);
    };
    let mut edited = s.edited.clone();
    edited
        .sketch
        .circles
        .push(silico_core::document::SketchCircle {
            id: id("c0000099"),
            center: id("p0000002"),
            radius: silico_core::document::Coordinate::new(2.0).unwrap(),
            construction: false,
        });
    edited.added.push(id("c0000099"));
    let mut worker = SketchWorker::start().unwrap();
    let silico = silico_side(&cases[0].document, cases[0].feature, edited, &mut worker).unwrap();
    assert!(matches!(silico, SilicoSide::Edited(_)), "{silico:?}");
    let p = Prepared {
        silico,
        ..prepared[0].clone()
    };
    let circled = |by: f64| {
        doctored(&theirs[0], |fc| {
            let centre = fc.geometry[0].points["2"];
            fc.geometry.push(FcGeometry {
                id: 99,
                kind: "circle".to_owned(),
                points: BTreeMap::from([("3".to_owned(), centre)]),
                radius: Some(2.0 + by),
                construction: false,
            });
        })
    };
    kept_whatever_freecad_says(
        &p,
        [circled(1.0), circled(1.0 + 1e-6), circled(1.0 - 1e-6)],
        "whose points the drag moved, has radius",
    );
}

#[test]
fn a_difference_one_run_gives_more_often_than_another_is_kept_as_often_as_the_other() {
    // FreeCAD's result with copies of its piece w0000001 added: three in the sweep's run, one
    // in each run alone, so the piece is unmatched and FreeCAD has four lines Silico hasn't,
    // all alike, in the sweep's run and two in each other. Each run gives that difference, at
    // least twice: kept twice; the sweep's other two left uncompared, said once, as its.
    let (_, p, fc, _) = split_at(4.0);
    let copies = |n: i64| {
        doctored(&fc, |fc| {
            for k in 0..n {
                let mut g = fc.geometry[1].clone();
                g.id = 90 + k;
                fc.geometry.push(g);
            }
        })
    };
    let kind = "FreeCAD has a line (";
    let given = |t: &Theirs| {
        verdict(&p, Some(t))
            .how
            .iter()
            .filter(|h| h.starts_with(kind))
            .count()
    };
    assert_eq!((given(&copies(3)), given(&copies(1))), (4, 2));
    let (v, reran) = rejudge(&p, &[Some(copies(3)), Some(copies(1)), Some(copies(1))]);
    assert_eq!(
        v.how.iter().filter(|h| h.starts_with(kind)).count(),
        2,
        "{v}\n{reran:?}"
    );
    let (_, uncompared) = varied_as(&reran);
    let said: Vec<&String> = uncompared.iter().filter(|u| u.starts_with(kind)).collect();
    assert_eq!(said.len(), 1, "{uncompared:?}");
    assert!(said[0].ends_with(" that Silico hasn't (run 1)"), "{said:?}");
}

#[test]
fn a_sweeps_run_with_reruns_gives_each_cases_verdict_and_reruns_none_that_agree() {
    // Two hand cases that agree with FreeCAD: their verdicts, by name, in order, no
    // difference, and no case run again.
    let all = sketch_edit::load(Path::new(CASES)).unwrap();
    let cases: Vec<EditCase> = all
        .into_iter()
        .filter(|c| c.name == "split_level_line" || c.name == "merge_touching_ends")
        .collect();
    let (verdicts, reruns) = silico_oracle::sketch_edit::rerun::run_rerunning(&cases).unwrap();
    let names: Vec<&str> = verdicts.iter().map(|v| v.case.as_str()).collect();
    let expected: Vec<&str> = cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, expected);
    assert_eq!(names.len(), 2);
    verdicts.iter().for_each(agrees);
    assert!(reruns.is_empty(), "{reruns:?}");
}

/// The sketch-edit sweep's case `n` of `seed`, prepared, with FreeCAD's outcome of it (one run).
fn swept(seed: u64, n: usize) -> (Prepared, Option<Theirs>) {
    let mut sweep = silico_oracle::generate::sketch_edit_cases(seed, 500).unwrap();
    let case = sweep.swap_remove(n);
    assert_eq!(case.name, format!("edit_{seed}_{n}"));
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    (
        prepared.into_iter().next().unwrap(),
        theirs.into_iter().next().unwrap(),
    )
}

/// Whether `after` lists an index `before` doesn't.
fn newly(after: &[usize], before: &[usize]) -> bool {
    after.iter().any(|i| !before.contains(i))
}

/// FreeCAD's merge of `p` (`theirs`) made clean by hand: its solve as before the merge, and
/// each coincidence's second place moved to its first.
fn merged_clean(p: &Prepared, theirs: &Option<Theirs>) -> Theirs {
    let Plan::Run { job, .. } = &p.plan else {
        panic!("{}: FreeCAD isn't run", p.name);
    };
    let FreecadEdit::Merge { coincidences, .. } = &job.edit else {
        panic!("{}: not a merge", p.name);
    };
    let coincidences = coincidences.clone();
    doctored(theirs, move |fc| {
        fc.after = fc.before.clone();
        for [g1, p1, g2, p2] in &coincidences {
            let to = fc.geometry[usize::try_from(*g1).unwrap()].points[&p1.to_string()];
            *fc.geometry[usize::try_from(*g2).unwrap()]
                .points
                .get_mut(&p2.to_string())
                .unwrap() = to;
        }
    })
}

#[test]
fn a_merge_freecad_rolls_back_as_a_conflict_beside_a_redundancy_agrees_with_silicos_refusal() {
    // The nightly sweeps' edit_228_451 and edit_231_130 (seeds 228 and 231, 2026-11-27 and
    // -30): points merged from apart, whose solve puts a symmetry's two points at one place,
    // which Silico refuses (#se-so-does-any-refusal-of-the). FreeCAD 1.1.3's merge finds
    // constraints conflicting (-3) and others redundant beside them, in 9 of 9 runs alone on
    // the CI VM and in every run of their nights: worse than before, which its Coincident
    // command rolls back. Both refuse the merge: agreement.
    for (seed, n) in [(228, 451), (231, 130)] {
        let (p, fc) = swept(seed, n);
        assert_eq!(
            rule(&p),
            Some(Rule::MergeSolveUnbuildable),
            "{:?}",
            p.silico
        );
        let Some(Theirs::Edited(edited)) = &fc else {
            panic!("{}: {fc:?}", p.name);
        };
        let (b, a) = (&edited.before, &edited.after);
        assert!(
            a.code == -3
                && newly(&a.conflicting, &b.conflicting)
                && newly(&a.redundant, &b.redundant)
                && !newly(&a.malformed, &b.malformed),
            "{}: {edited:?}",
            p.name
        );
        let v = verdict(&p, fc.as_ref());
        agrees(&v);
        assert!(v.refused && v.excused.is_empty(), "{}: {v:?}", p.name);
        // Otherwise: a constraint newly malformed, -3 with nothing newly conflicting, a
        // geometry made, or a constraint of the case's gone: a difference each.
        let changes: Vec<(&str, Doctoring)> = vec![
            (
                "a constraint malformed",
                Box::new(|fc| fc.after.malformed.push(1)),
            ),
            (
                "nothing newly conflicting",
                Box::new(|fc| fc.after.conflicting = fc.before.conflicting.clone()),
            ),
            (
                "a geometry made",
                Box::new(|fc| {
                    let mut made = fc.geometry[0].clone();
                    made.id = 999;
                    fc.geometry.push(made.clone());
                    fc.edited.push(made);
                }),
            ),
            (
                "a named constraint gone",
                Box::new(|fc| {
                    let named = fc
                        .constraints
                        .iter()
                        .position(|c| !c.name.is_empty())
                        .unwrap();
                    fc.constraints.remove(named);
                }),
            ),
        ];
        for (what, change) in changes {
            let v = verdict(&p, Some(&doctored(&fc, |fc| change(fc))));
            assert!(!v.refused && v.how.len() == 1, "{}: {what}: {v:?}", p.name);
        }
    }
    // The same rollback where Silico makes the merge (two ends at one place, merged): FreeCAD
    // refusing what Silico made, a difference.
    let (_, prepared, theirs) = both(&["merge_touching_ends"]);
    let (p, fc) = (&prepared[0], &theirs[0]);
    agrees(&verdict(p, fc.as_ref()));
    let rolled = doctored(fc, |fc| {
        fc.after.code = -3;
        fc.after.conflicting = vec![1];
        fc.after.redundant = vec![2];
    });
    let v = verdict(p, Some(&rolled));
    assert!(
        v.how.len() == 1 && v.how[0].starts_with("FreeCAD refused (") && !v.refused,
        "{v:?}"
    );
}

#[test]
fn a_symmetric_a_merge_would_mirror_about_its_own_line_is_refused_where_freecad_merges_it() {
    // The nightly sweep's edit_229_361 (seed 229, 2026-11-28): merging p0000026 and p0000027
    // would make the symmetric k0000028 mirror an end of n0000005 about n0000005 itself, which
    // Silico's gate refuses by design (#se-a-symmetric-about-its-own-line). FreeCAD 1.1.3 makes
    // the merge, its solve succeeding (0), in 9 of 9 runs alone on the CI VM, the 3 of its
    // night, and 12,000 of 12,000 on the CI VM since; but its solve's path follows the heap
    // addresses of its unknowns (docs/ports/sketcher.md, "Determinism"), so where its
    // allocator lays them out otherwise, its merge's solve is worse (-2) and its Coincident
    // command rolls the merge back: once on a hosted runner (gate run 49091797634,
    // 2026-12-13: 14 constraints redundant, 42 degrees of freedom), and on the CI VM with
    // glibc's malloc tuned otherwise (`GLIBC_TUNABLES` `glibc.malloc.tcache_count` 0, 1, or 2,
    // or `glibc.malloc.top_pad=0`, 200 runs each): that diagnosis, to the bit, in 320 of 800,
    // and -2 with one constraint redundant in 267 more. Silico's refusal agrees with either,
    // so the live run is judged by whichever it gave, and the rest of the test by FreeCAD's
    // merge made clean, which no run of FreeCAD changes.
    let (p, fc) = swept(229, 361);
    let Some(Rule::MergeHoldsOwn(named)) = rule(&p) else {
        panic!("{:?}", p.silico);
    };
    assert_eq!(named, "k0000028");
    assert!(
        p.sketch
            .constraints
            .iter()
            .any(|k| k.id == id("k0000028") && matches!(k.form, Form::Symmetric { .. })),
        "{:?}",
        p.sketch.constraints
    );
    let Some(Theirs::Edited(edited)) = &fc else {
        panic!("{fc:?}");
    };
    // The live run: FreeCAD's merge made, its solve clean, excused by the rule; or rolled back
    // as a worse solve, which agrees with Silico's refusal outright. Nothing else is either.
    let excused = |v: &Verdict| {
        agrees(v);
        assert!(!v.refused, "{v:?}");
        assert_eq!(v.excused.len(), 1, "{v:?}");
        assert!(
            v.excused[0].contains("symmetric k0000028")
                && v.excused[0].contains("#se-a-symmetric-about-its-own-line"),
            "{v:?}"
        );
    };
    let rolled_back = |v: &Verdict| {
        agrees(v);
        assert!(v.refused && v.excused.is_empty(), "{v:?}");
    };
    let v = verdict(&p, fc.as_ref());
    if edited.after.code == 0 {
        excused(&v);
    } else {
        assert!(
            sketch_edit::rolled_back_worse(&p, fc.as_ref()),
            "{edited:?}"
        );
        rolled_back(&v);
    }
    // FreeCAD's merge made clean, from the live run whichever it gave: its solve as before the
    // merge, its coincidences at one place. Excused, as the live run's is when it's made.
    let made = Some(merged_clean(&p, &fc));
    excused(&verdict(&p, made.as_ref()));
    // Its merge rolled back as a worse solve instead, as in other runs of its kind: agrees. The
    // hosted runner's rollback too, its diagnosis as gate run 49091797634 gave it, kept as the
    // record of that run: the rule reads only the code and what's newly redundant, conflicting,
    // or malformed, so its degrees of freedom and partial redundancy change nothing here.
    let worse = doctored(&made, |fc| {
        fc.after.code = -2;
        fc.after.redundant = vec![1];
    });
    rolled_back(&verdict(&p, Some(&worse)));
    let hosted = doctored(&made, |fc| {
        fc.after.code = -2;
        fc.after.dof = 42;
        fc.after.redundant = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15];
        fc.after.partially_redundant = vec![13];
    });
    rolled_back(&verdict(&p, Some(&hosted)));
    // FreeCAD otherwise: its merge's places apart, its coincidence missing, a geometry made,
    // a constraint of the case's made a reference, its solve failing as it did before the
    // merge (nothing for the command to roll back), or its edit raising: a difference each.
    let (g2, p2) = {
        let Plan::Run { job, .. } = &p.plan else {
            panic!("FreeCAD isn't run");
        };
        let FreecadEdit::Merge { coincidences, .. } = &job.edit else {
            panic!("not a merge");
        };
        (
            usize::try_from(coincidences[0][2]).unwrap(),
            coincidences[0][3].to_string(),
        )
    };
    let apart: Doctoring = Box::new(move |fc| {
        fc.geometry[g2].points.get_mut(&p2).unwrap()[0] += 1e-3;
    });
    let changes: Vec<(&str, Doctoring)> = vec![
        ("the merged places apart", apart),
        (
            "the merge's coincidence missing",
            Box::new(|fc| {
                fc.constraints.pop();
            }),
        ),
        (
            "a geometry made",
            Box::new(|fc| {
                let mut made = fc.geometry[0].clone();
                made.id = 999;
                fc.geometry.push(made.clone());
                fc.edited.push(made);
            }),
        ),
        (
            "a constraint of the case's made a reference",
            Box::new(|fc| {
                let named = fc
                    .constraints
                    .iter_mut()
                    .find(|c| !c.name.is_empty())
                    .unwrap();
                named.driving = false;
            }),
        ),
        (
            "its solve failing before and after",
            Box::new(|fc| {
                fc.before.code = -1;
                fc.after.code = -1;
            }),
        ),
    ];
    for (what, change) in changes {
        let v = verdict(&p, Some(&doctored(&made, |fc| change(fc))));
        assert!(
            !v.refused && v.excused.is_empty() && v.how.len() == 1,
            "{what}: {v:?}"
        );
    }
    let v = verdict(&p, Some(&Theirs::Failed("refused by hand".to_owned())));
    assert!(!v.refused && v.how.len() == 1, "{v:?}");
    // Silico's side otherwise: its refusal naming a constraint that holds nothing of its own
    // curve is no rule's, a difference against FreeCAD's merge.
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let mut r = r.clone();
    r.elements[0] = "k0099999".to_owned();
    let other = Prepared {
        silico: SilicoSide::Refused(r),
        ..p.clone()
    };
    assert_eq!(rule(&other), None);
    let v = verdict(&other, made.as_ref());
    assert!(v.how.len() == 1 && v.excused.is_empty(), "{v:?}");
    // The rule for another of its constraints than a symmetric (an `on` holding an arc's own
    // centre on it), FreeCAD's merge made clean by hand: not the measured merge, a difference.
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&holds_own_centre(), &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let centre = &prepared[0];
    assert!(
        matches!(rule(centre), Some(Rule::MergeHoldsOwn(_))),
        "{:?}",
        centre.silico
    );
    let clean = merged_clean(centre, &theirs[0]);
    let v = verdict(centre, Some(&clean));
    assert!(
        !v.refused && v.excused.is_empty() && v.how.len() == 1,
        "{v:?}"
    );
    // The same beside a symmetric of other points: the rule names the `on`, not the
    // symmetric, so FreeCAD's clean merge is no excuse.
    let beside = case_of(
        "merge_holds_own_centre_beside_a_symmetric",
        r#""points": [{"id": "p0000001", "x": 0, "y": 0, "construction": false}, {"id": "p0000002", "x": 3, "y": 0, "construction": false}, {"id": "p0000003", "x": 0, "y": 3, "construction": false}, {"id": "p0000005", "x": -3, "y": 0, "construction": false}, {"id": "p0000010", "x": 6, "y": 6, "construction": false}, {"id": "p0000011", "x": 5, "y": 5, "construction": false}, {"id": "p0000012", "x": 7, "y": 7, "construction": false}],
        "lines": [], "circles": [], "arcs": [{"id": "a0000004", "center": "p0000001", "start": "p0000002", "end": "p0000003", "construction": false}],
        "constraints": [{"id": "k0000006", "type": "on", "point": "p0000005", "curve": "a0000004"}, {"id": "k0000013", "type": "symmetric", "a": "p0000011", "b": "p0000012", "about": "p0000010"}]"#,
        Edit::Merge {
            points: vec!["p0000001".to_owned(), "p0000005".to_owned()],
        },
    );
    let prepared = vec![prepare(&beside, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let beside = &prepared[0];
    assert_eq!(
        rule(beside),
        Some(Rule::MergeHoldsOwn("k0000006".to_owned())),
        "{:?}",
        beside.silico
    );
    let v = verdict(beside, Some(&merged_clean(beside, &theirs[0])));
    assert!(
        !v.refused && v.excused.is_empty() && v.how.len() == 1,
        "{v:?}"
    );
    // The same doctoring of edit_229_361's own merge agrees: the `on` alone is why.
    let v = verdict(&p, made.as_ref());
    agrees(&v);
    assert_eq!(v.excused.len(), 1, "{v:?}");
}

/// A merge Silico's command refuses as worse (MergeSolveWorse), and FreeCAD's merge of it rolled
/// back as conflicting, by constraints other than those Silico names: no rollback of these is the
/// measured one of Silico's named constraints, so a difference, the run the others are judged
/// beside. The sweep's edit_84_479 (its live FreeCAD answer -2, 8 of 8 runs), FreeCAD's -3 set by
/// hand on its own sketch of it. Until Silico refused a symmetry a solve brings within 1e-7 mm as
/// collapsed, this was edit_230_466 (seed 230, 2026-11-29), whose refusal named ten constraints
/// redundant: a collapse now, MergeSolveUnbuildable, beside which FreeCAD's -3 is the note's.
fn worse_merge() -> (Prepared, Option<Theirs>) {
    let (p, live) = swept(84, 479);
    assert_eq!(rule(&p), Some(Rule::MergeSolveWorse), "{:?}", p.silico);
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let Some(Theirs::Edited(edited)) = &live else {
        panic!("{live:?}");
    };
    // FreeCAD's first two constraints Silico doesn't name and the solve before didn't flag.
    let unnamed: Vec<usize> = (1..=edited.constraints.len())
        .filter(|i| {
            !r.elements
                .iter()
                .any(|id| edited.constraints[i - 1].name == format!("s_{id}"))
                && !edited.before.conflicting.contains(i)
                && !edited.before.redundant.contains(i)
        })
        .take(2)
        .collect();
    assert_eq!(unnamed.len(), 2, "{edited:?}");
    let fc = Some(doctored(&live, move |fc| {
        fc.after = fc.before.clone();
        fc.after.code = -3;
        fc.after.conflicting = unnamed;
    }));
    let v = verdict(&p, fc.as_ref());
    assert!(!v.refused && v.how.len() == 1, "{v:?}");
    (p, fc)
}

#[test]
fn a_refusal_by_a_rule_where_freecads_runs_give_other_outcomes_is_varying_not_a_difference() {
    let (p, fc) = worse_merge();
    let first = verdict(&p, fc.as_ref());
    // FreeCAD's three answers of that night, each a difference alone: a rollback as redundant
    // (the constraints redundant not Silico's named ones), and the merge made clean.
    let redundant = doctored(&fc, |fc| {
        fc.after.code = -2;
        fc.after.conflicting = fc.before.conflicting.clone();
        fc.after.redundant = vec![1];
    });
    let made = merged_clean(&p, &fc);
    for other in [&redundant, &made] {
        assert_eq!(verdict(&p, Some(other)).how.len(), 1);
    }
    let raised = Theirs::Failed("ValueError: refused by hand".to_owned());
    let hung = Theirs::Lost("FreeCAD took longer than 120 s building it".to_owned());
    for (runs, said) in [
        (
            [Some(redundant.clone()), fc.clone(), Some(made.clone())],
            "its solve (run 1 code -2",
        ),
        (
            [fc.clone(), Some(made.clone()), Some(made.clone())],
            "its solve (run 1 code -3",
        ),
        // The last run alone otherwise.
        (
            [fc.clone(), fc.clone(), Some(made.clone())],
            "its solve (run 1 code -3",
        ),
        // Its edit raising in one run and made in another.
        (
            [Some(raised.clone()), fc.clone(), Some(made.clone())],
            "its outcome (run 1 raised \"ValueError: refused by hand\", run 2 rolled its merge back, run 3 made the edit)",
        ),
        // A hung first run, which answered nothing, beside the two kinds.
        (
            [Some(hung.clone()), fc.clone(), Some(made.clone())],
            "its outcome (run 1 crashed or hung (FreeCAD took longer than 120 s building it), run 2 rolled its merge back, run 3 made the edit)",
        ),
    ] {
        let (v, reran) = rejudge(&p, &runs);
        agrees(&v);
        let (varied, uncompared) = varied_as(&reran);
        assert!(varied.iter().any(|w| w.starts_with(said)), "{varied:?}");
        // Each run's difference listed with the runs that gave it, none dropped unsaid.
        let mut listed: Vec<String> = Vec::new();
        for (i, run) in runs.iter().enumerate() {
            for line in verdict(&p, run.as_ref()).how {
                assert!(
                    uncompared
                        .iter()
                        .any(|u| u.starts_with(&line) && u.contains(&(i + 1).to_string())),
                    "run {}: {line}: {uncompared:?}",
                    i + 1
                );
                if !listed.contains(&line) {
                    listed.push(line);
                }
            }
        }
        assert_eq!(uncompared.len(), listed.len(), "{uncompared:?}");
    }
    // A problem of the case's own is kept where its outcome varies: only the outcome goes
    // uncompared.
    let problem = Prepared {
        problems: vec!["a problem of the case's, by hand".to_owned()],
        ..p.clone()
    };
    let (v, reran) = rejudge(&problem, &[fc.clone(), Some(made.clone()), fc.clone()]);
    varied_as(&reran);
    assert_eq!(v.how, ["a problem of the case's, by hand"], "{v:?}");
    // Every run the same answer: compared in full, the difference kept.
    let (v, reran) = rejudge(&p, &[fc.clone(), fc.clone(), fc.clone()]);
    assert_eq!(reran, Reran::Alike);
    assert_eq!(v, first);
}

#[test]
fn freecads_runs_of_one_kind_of_outcome_or_none_keep_the_difference_they_all_give() {
    // worse_merge's case again. Its runs varying, but each rolled back (by another code), each
    // raising (in other words), each refusing it one way or the other, each made, or one
    // crashing or hanging: FreeCAD answered whether it makes the edit alike in every run that
    // answered, so the difference is kept.
    let (p, fc) = worse_merge();
    let redundant = doctored(&fc, |fc| {
        fc.after.code = -2;
        fc.after.conflicting = fc.before.conflicting.clone();
        fc.after.redundant = vec![1];
    });
    let made = merged_clean(&p, &fc);
    let raised = |why: &str| Some(Theirs::Failed(why.to_owned()));
    let lost = |why: &str| Some(Theirs::Lost(why.to_owned()));
    let segfault = "FreeCAD crashed building it by a segmentation fault (signal: 11 (SIGSEGV))";
    let hung = "FreeCAD took longer than 120 s building it";
    for runs in [
        [fc.clone(), Some(redundant.clone()), fc.clone()],
        [
            raised("ValueError: a"),
            raised("ValueError: b"),
            raised("ValueError: a"),
        ],
        // Refused each run, rolled back or raising: no run made it.
        [fc.clone(), raised("ValueError: a"), fc.clone()],
        [Some(made.clone()), lost(hung), Some(made.clone())],
        [lost(hung), Some(made.clone()), Some(made.clone())],
        [fc.clone(), lost(segfault), fc.clone()],
        [lost(segfault), lost(hung), lost(hung)],
    ] {
        let first = verdict(&p, runs[0].as_ref());
        assert_eq!(first.how.len(), 1, "{first}");
        let (v, reran) = rejudge(&p, &runs);
        let (_, uncompared) = varied_as(&reran);
        assert_eq!(v.how.len(), 1, "{runs:?}: {v:?}");
        assert!(
            uncompared.iter().all(|u| !u.starts_with(&v.how[0])),
            "{uncompared:?}"
        );
    }
}

#[test]
fn an_edit_freecad_makes_against_the_note_every_run_is_kept_whatever_its_solves_code() {
    // A trim of a point, which Silico refuses and the note has FreeCAD delete, nothing else
    // changed (#se-what-may-be-trimmed): FreeCAD's line moved by 1 mm in every run, its solve
    // reporting -2 in one. Every run made the edit against the note: kept.
    let (_, prepared, theirs) = both(&["trim_point"]);
    let p = &prepared[0];
    assert_eq!(rule(p), Some(Rule::TrimPoint));
    let moved = doctored(&theirs[0], |fc| {
        fc.edited[0].points.get_mut("2").unwrap()[0] += 1.0;
    });
    let first = verdict(p, Some(&moved));
    assert_eq!(first.how.len(), 1, "{first}");
    let other_code = doctored(&Some(moved.clone()), |fc| fc.after.code = -2);
    let (v, reran) = rejudge(p, &[Some(moved.clone()), Some(other_code), Some(moved)]);
    varied_as(&reran);
    assert_eq!(v.how, first.how, "{v:?}");
}

#[test]
fn a_kind_of_outcome_every_run_gives_is_compared_however_freecads_places_scatter() {
    // worse_merge's -3 rollback in every run, but its places before and after the solve a
    // millimetre apart in one: FreeCAD varies, but every run refuses the merge in a form the
    // note doesn't give beside Silico's refusal, so the difference is kept.
    let (p, fc) = worse_merge();
    let first = verdict(&p, fc.as_ref());
    let scattered = doctored(&fc, |fc| {
        for list in [&mut fc.edited, &mut fc.geometry] {
            for at in list[0].points.values_mut() {
                at[0] += 1.0;
            }
        }
    });
    let (v, reran) = rejudge(&p, &[fc.clone(), Some(scattered), fc.clone()]);
    let (varied, uncompared) = varied_as(&reran);
    assert!(
        varied.iter().all(|w| w.starts_with("its places")),
        "{varied:?}"
    );
    assert!(uncompared.is_empty(), "{uncompared:?}");
    assert_eq!(v.how, first.how);
    // The same where FreeCAD's merge, made clean in every run, puts its places otherwise each
    // run: Silico's refusal against FreeCAD's merge, every run, kept.
    let made = merged_clean(&p, &fc);
    let moved = doctored(&Some(made.clone()), |fc| {
        for at in fc.geometry[0].points.values_mut() {
            at[1] += 1.0;
        }
    });
    let (v, reran) = rejudge(&p, &[Some(made.clone()), Some(moved), Some(made)]);
    varied_as(&reran);
    assert!(
        v.how.len() == 1 && v.how[0].starts_with("Silico refused ("),
        "{v:?}"
    );
}

#[test]
fn an_edit_silico_makes_that_no_run_of_freecad_makes_is_a_difference_however_its_refusals_vary() {
    // Two ends at one place, merged by Silico; FreeCAD's runs each refuse it otherwise: its
    // edit raising, its merge rolled back as conflicting, and as redundant. FreeCAD varies, but
    // refuses what Silico made in every run: a difference, kept.
    let (_, prepared, theirs) = both(&["merge_touching_ends"]);
    let (p, fc) = (&prepared[0], &theirs[0]);
    let rolled = |code: i32| {
        doctored(fc, move |fc| {
            fc.after.code = code;
            if code == -3 {
                fc.after.conflicting = vec![1];
            } else {
                fc.after.redundant = vec![1];
            }
        })
    };
    let runs = [
        Some(Theirs::Failed("ValueError: refused by hand".to_owned())),
        Some(rolled(-3)),
        Some(rolled(-2)),
    ];
    let (v, reran) = rejudge(p, &runs);
    varied_as(&reran);
    assert_eq!(v.how.len(), 1, "{v:?}");
    assert!(
        v.how[0].starts_with("FreeCAD refused (") && v.how[0].ends_with("Silico made the edit"),
        "{v:?}"
    );
}

#[test]
fn a_refusal_freecad_answers_otherwise_only_in_the_sweeps_run_is_listed_as_varying() {
    // edit_228_451, which Silico refuses and FreeCAD rolls back as a conflict beside a
    // redundancy, agreeing (above), but in the sweep's run FreeCAD's edit raised, by hand: its
    // runs alone agree, so FreeCAD varied; the sweep's run's difference is listed with its run,
    // uncompared, never dropped unsaid, and the case counted as varying (main.rs's `varying`).
    let (p, fc) = swept(228, 451);
    agrees(&verdict(&p, fc.as_ref()));
    let raised = Theirs::Failed("ValueError: refused by hand".to_owned());
    let first = verdict(&p, Some(&raised));
    assert_eq!(first.how.len(), 1, "{first}");
    let (v, reran) = rejudge(&p, &[Some(raised), fc.clone(), fc.clone()]);
    agrees(&v);
    let (_, uncompared) = varied_as(&reran);
    assert_eq!(uncompared, [format!("{} (run 1)", first.how[0])]);
}

#[test]
fn a_tangencys_side_silicos_solve_refuses_is_excused_only_where_freecads_circle_is_across_its_line()
{
    // The nightly sweep's extend_227_3 (seed 227, 2026-11-26): the left edge extended by 29.859
    // swings the bottom line n0000005, which the circle c0000019 is tangent to on its left
    // (k0000020). Silico's solve finds the circle only on its right and refuses the solution
    // (invalid_result); FreeCAD 1.1.3's line–circle tangency has no side, and its solve (0)
    // puts the circle on the line's right (#se-a-tangency-s-side). Excused.
    let mut sweep = silico_oracle::generate::sketch_extend_cases(227, 500).unwrap();
    let case = sweep.swap_remove(3);
    assert_eq!(case.name, "extend_227_3");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let e = s.ours.outcome.as_ref().unwrap_err();
    assert_eq!(e.elements(), ["k0000020"], "{e}");
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused.len() == 1
            && v.excused[0].starts_with("a tangency's side")
            && v.modulo.iter().any(|m| m == "se-a-tangency-s-side"),
        "{v:?}"
    );
    // FreeCAD's circle mirrored across the line, onto the stored side, or onto the line itself:
    // a difference each (FreeCAD's solve doesn't contradict Silico's side there).
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    let of = |member: &str| {
        let i = p.model.elements.iter().position(|e| e == member).unwrap();
        let id = fc.ids_before[i];
        fc.geometry.iter().position(|g| g.id == id).unwrap()
    };
    let line = &fc.geometry[of("n0000005")];
    let (a, b) = (line.points["1"], line.points["2"]);
    let circle = of("c0000019");
    let centre = fc.geometry[circle].points["3"];
    // The centre's foot on the line, and its mirror image across it.
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let t = ((centre[0] - a[0]) * dx + (centre[1] - a[1]) * dy) / (dx * dx + dy * dy);
    let foot = [a[0] + t * dx, a[1] + t * dy];
    for (what, to) in [
        (
            "mirrored",
            [2.0 * foot[0] - centre[0], 2.0 * foot[1] - centre[1]],
        ),
        ("on the line", foot),
    ] {
        let moved = doctored(&theirs[0], |fc| {
            *fc.geometry[circle].points.get_mut("3").unwrap() = to;
        });
        let v = verdict(p, Some(&moved));
        assert!(
            v.excused.is_empty()
                && v.how
                    .iter()
                    .any(|h| h.starts_with("FreeCAD's solve gave 0")),
            "{what}: {v:?}"
        );
    }
    // The side Silico stores, and the order the tangency names its curves, read as they are:
    // Silico's constraint (left of the line, as drawn) set to the right, or naming the circle
    // first, against FreeCAD's circle where it solved it (the line's right) and mirrored to
    // its left.
    let with_tangency = |side: silico_core::document::TangentSide, circle_first: bool| {
        let mut s = s.clone();
        let k = s
            .edited
            .sketch
            .constraints
            .iter_mut()
            .find(|k| k.id == id("k0000020"))
            .unwrap();
        let Form::Tangent { a, b, .. } = k.form.clone() else {
            panic!("{:?}", k.form);
        };
        let (a, b) = if circle_first { (b, a) } else { (a, b) };
        k.form = Form::Tangent { a, b, side };
        Prepared {
            silico: SilicoSide::Edited(s),
            ..p.clone()
        }
    };
    let mirrored = doctored(&theirs[0], |fc| {
        *fc.geometry[circle].points.get_mut("3").unwrap() =
            [2.0 * foot[0] - centre[0], 2.0 * foot[1] - centre[1]];
    });
    let excused_by = |p: &Prepared, fc: &Theirs| {
        let v = verdict(p, Some(fc));
        v.excused.iter().any(|e| e.starts_with("a tangency's side")) && v.how.is_empty()
    };
    use silico_core::document::TangentSide::{Left, Right};
    let real = theirs[0].clone().unwrap();
    for (what, side, circle_first, fc, excused) in [
        (
            "left, the circle first, FreeCAD's on the right",
            Left,
            true,
            &real,
            true,
        ),
        ("right, FreeCAD's on the right", Right, false, &real, false),
        (
            "right, FreeCAD's on the left",
            Right,
            false,
            &mirrored,
            true,
        ),
        (
            "right, the circle first, FreeCAD's on the left",
            Right,
            true,
            &mirrored,
            true,
        ),
    ] {
        assert_eq!(
            excused_by(&with_tangency(side, circle_first), fc),
            excused,
            "{what}"
        );
    }
    // FreeCAD's line laid along the x axis, 1 mm long, and its circle's centre exactly the
    // comparison's tolerance across it, then a hair past it: across by the tolerance itself is
    // on the line, not across it, and the distance is the cross product over the line's
    // length, not times it.
    let line_at = |y: f64| {
        let (l, c) = (of("n0000005"), circle);
        doctored(&theirs[0], move |fc| {
            *fc.geometry[l].points.get_mut("1").unwrap() = [0.0, 0.0];
            *fc.geometry[l].points.get_mut("2").unwrap() = [1.0, 0.0];
            *fc.geometry[c].points.get_mut("3").unwrap() = [0.5, y];
        })
    };
    let tol = silico_oracle::sketch::TOLERANCE;
    for (what, side, y, excused) in [
        ("left, at the tolerance's right", Left, -tol, false),
        ("left, past it", Left, -2.0 * tol, true),
        ("right, at the tolerance's left", Right, tol, false),
        ("right, past it", Right, 2.0 * tol, true),
    ] {
        assert_eq!(
            excused_by(&with_tangency(side, false), &line_at(y)),
            excused,
            "{what}"
        );
    }
    // A long line, 10 mm, the centre 5e-9 mm across: within the tolerance, however its cross
    // product scales.
    let long = {
        let (l, c) = (of("n0000005"), circle);
        doctored(&theirs[0], move |fc| {
            *fc.geometry[l].points.get_mut("1").unwrap() = [0.0, 0.0];
            *fc.geometry[l].points.get_mut("2").unwrap() = [10.0, 0.0];
            *fc.geometry[c].points.get_mut("3").unwrap() = [5.0, -5e-9];
        })
    };
    assert!(!excused_by(&with_tangency(Left, false), &long));
    // FreeCAD's solve failing (conflicting, -3), its circle where it was: no excuse, the
    // two outcomes compared.
    let failed = doctored(&theirs[0], |fc| fc.after.code = -3);
    let v = verdict(p, Some(&failed));
    assert!(
        v.excused.is_empty()
            && v.how
                .iter()
                .any(|h| h.starts_with("FreeCAD's solve gave -3")),
        "{v:?}"
    );
    // Silico's refusal naming a constraint that isn't a tangency (the symmetric k0000023),
    // alone or beside the tangency, or nothing, or another refusal of its solve: no excuse.
    for (what, message, elements) in [
        ("a symmetric named", None, vec!["k0000023".to_owned()]),
        (
            "the tangency and a symmetric named",
            None,
            vec!["k0000020".to_owned(), "k0000023".to_owned()],
        ),
        ("nothing named", None, Vec::new()),
        (
            "another refusal",
            Some("the solution leaves an arc's ends unmirrored about the line through its centre"),
            vec!["k0000020".to_owned()],
        ),
    ] {
        let mut s = s.clone();
        let refusal = silico_core::Error::new(
            silico_core::ErrorCode::InvalidResult,
            message.map_or_else(|| e.message().to_owned(), str::to_owned),
        )
        .with_elements(elements);
        s.ours.outcome = Err(refusal);
        let other = Prepared {
            silico: SilicoSide::Edited(s),
            ..p.clone()
        };
        let v = verdict(&other, theirs[0].as_ref());
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{what}: {v:?}");
    }
}

#[test]
fn one_redundancy_each_side_names_otherwise_is_excused_only_where_freecads_names_both() {
    // The nightly sweep's edit_228_270 (seed 228, 2026-11-27): trimming n0000005 leaves its new
    // piece w0000002 horizontal (w0000003), parallel to n0000013 (w0000004), and at 45 degrees
    // to n0000020 (w0000005). Silico's solve names the parallel redundant, FreeCAD 1.1.3's the
    // angle: Silico's shared points order the solver's pivots otherwise. Without the parallel,
    // FreeCAD's sketch names the angle again, and without both it solves clean, at the same
    // degrees of freedom (#se-which-of-a-redundant-set). Excused.
    let mut sweep = silico_oracle::generate::sketch_edit_cases(228, 500).unwrap();
    let case = sweep.swap_remove(270);
    assert_eq!(case.name, "edit_228_270");
    let mut worker = SketchWorker::start().unwrap();
    let prepared = vec![prepare(&case, &mut worker).unwrap()];
    let theirs = freecad_outcomes(&prepared).unwrap();
    let p = &prepared[0];
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert_eq!(s.ours.redundant, ["w0000004"]);
    let Some(Theirs::Edited(fc)) = &theirs[0] else {
        panic!("{:?}", theirs[0]);
    };
    assert_eq!(fc.after.redundant.len(), 1, "{:?}", fc.after);
    // FreeCAD's constraints 9 and 10 are the two pieces' horizontals, 11 and 12 their parallels
    // (12 Silico's w0000004), 13 and 14 their angles (14 FreeCAD's named one): without any of
    // the four, FreeCAD names 14 again, and without it and 14 solves clean.
    assert_eq!(fc.also_redundant, [9, 10, 11, 12]);
    assert_eq!(fc.after.redundant, [14]);
    let v = verdict(p, theirs[0].as_ref());
    agrees(&v);
    assert!(
        v.excused.iter().any(|e| e.starts_with(
            "which redundancy is named: Silico's solve names w0000004 and FreeCAD's w0000005"
        )) && v.modulo.iter().any(|m| m == "se-which-of-a-redundant-set"),
        "{v:?}"
    );
    // Silico's not a redundancy beside FreeCAD's in FreeCAD's sketch, none found, or its
    // degrees of freedom otherwise: a difference each.
    let theirs_own = fc.after.redundant[0];
    let other = (1..=fc.constraints.len())
        .find(|i| *i != theirs_own && !fc.also_redundant.contains(i))
        .unwrap();
    let changes: Vec<(&str, Doctoring)> = vec![
        (
            "Silico's not beside it",
            Box::new(move |fc| fc.also_redundant = vec![other]),
        ),
        ("none beside it", Box::new(|fc| fc.also_redundant.clear())),
        (
            "all but Silico's beside it",
            Box::new(|fc| fc.also_redundant = vec![9, 10, 11]),
        ),
        ("another freedom", Box::new(|fc| fc.after.dof += 1)),
    ];
    for (what, change) in changes {
        let v = verdict(p, Some(&doctored(&theirs[0], |fc| change(fc))));
        assert!(
            v.excused.iter().all(|e| !e.starts_with("which redundancy"))
                && v.how
                    .iter()
                    .any(|h| h.starts_with("redundant [") || h.starts_with("degrees of freedom")),
            "{what}: {v:?}"
        );
    }
    // Silico's own, FreeCAD's 12, alone beside it: excused.
    let alone = doctored(&theirs[0], |fc| fc.also_redundant = vec![12]);
    let v = verdict(p, Some(&alone));
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.starts_with("which redundancy is named")),
        "{v:?}"
    );
    // Silico's solve naming a second constraint redundant beside it: a difference.
    let mut two = s.clone();
    two.ours.redundant.push("k0000009".to_owned());
    let two = Prepared {
        silico: SilicoSide::Edited(two),
        ..p.clone()
    };
    let v = verdict(&two, theirs[0].as_ref());
    assert!(
        v.excused.iter().all(|e| !e.starts_with("which redundancy"))
            && v.how.iter().any(|h| h.starts_with("redundant [")),
        "{v:?}"
    );
}

#[test]
fn a_merge_freecad_rolls_back_for_its_implied_on_is_the_notes_with_a_reference_re_measured() {
    // The nightly sweep's edit_247_350 (seed 247, 2026-12-17): the lone point p0000028, held
    // `on` n0000005 at (6.66, -13.948), merged with n0000005's start p0000001 (-11.951,
    // -13.948). Silico removes the `on` as implied (#se-an-on-the-merge-makes-hold); FreeCAD
    // keeps its PointOnObject, its solve finds just that redundant (-2), and its Coincident
    // command rolls the merge back (#se-any-result-whose-solve-is-worse). The solve inside
    // its `addConstraint` moved n0000005's start to the kept point first, and the harness,
    // FreeCAD's references inactive (#se-references-left-out), measured the reference length
    // k0000012 from the moved line: 21.642 - 6.66 = 14.982 mm by hand, where the case gave
    // 33.593.
    let (p, theirs) = swept(247, 350);
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.starts_with("a merge that drops the `on` k0000029")),
        "{v:?}"
    );
    let Some(Theirs::Edited(fc)) = &theirs else {
        panic!("{theirs:?}");
    };
    let reference = fc
        .constraints
        .iter()
        .find(|c| c.name == "s_k0000012")
        .unwrap();
    assert!(
        !reference.driving && (reference.value - 14.982).abs() <= 1e-6,
        "{reference:?}"
    );
    // A driving dimension FreeCAD changed, k0000025's radius, is still a difference.
    let changed = doctored(&theirs, |fc| {
        fc.constraints
            .iter_mut()
            .find(|c| c.name == "s_k0000025")
            .unwrap()
            .value += 1e-3;
    });
    let v = verdict(&p, Some(&changed));
    assert!(v.excused.is_empty() && !v.how.is_empty(), "{v:?}");
}

#[test]
fn a_merge_freecads_dogleg_fails_from_apart_is_the_notes_where_its_own_start_at_the_kept_point_solves()
 {
    // The nightly sweep's edit_246_225 (seed 246, 2026-12-16): p0000013, the tangent end of
    // n0000014 and the arc a0000017, kept, merged with the rectangle's corner p0000003, 19.6 mm
    // away. Silico's solve from the kept point's place is clean; FreeCAD's, from the points
    // apart, fails (-1), and its Coincident command rolls the merge back; FreeCAD's own solve
    // of the merge from the kept point's place is clean at Silico's degrees of freedom
    // (#se-the-reverse-comes-too-points-merged).
    let (p, theirs) = swept(246, 225);
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert!(s.ours.outcome.is_ok(), "{:?}", s.ours.outcome);
    let Some(Theirs::Edited(fc)) = &theirs else {
        panic!("{theirs:?}");
    };
    assert_eq!((fc.before.code, fc.after.code), (0, -1));
    let placed = fc.placed.as_ref().unwrap();
    assert_eq!((placed.solve.code, placed.solve.dof), (0, s.ours.dofs));
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused
            .iter()
            .any(|e| e.contains("from the points apart, fails")),
        "{v:?}"
    );
    // FreeCAD's solve from the kept point's place failing too, its failure newly finding a
    // constraint redundant, conflicting, or malformed, or its geometry moved 1e-6 mm: each a
    // difference.
    type Change = Box<dyn Fn(&mut FreecadEdited)>;
    let changes: [(&str, Change); 5] = [
        (
            "placed fails, and no solve from Silico's answer to stand for it",
            Box::new(|fc| {
                fc.placed.as_mut().unwrap().solve.code = -1;
                fc.answered = None;
            }),
        ),
        ("newly redundant", Box::new(|fc| fc.after.redundant.push(1))),
        (
            "newly conflicting",
            Box::new(|fc| fc.after.conflicting.push(1)),
        ),
        ("newly malformed", Box::new(|fc| fc.after.malformed.push(1))),
        (
            "moved",
            Box::new(|fc| fc.geometry[0].points.get_mut("1").unwrap()[0] += 1e-6),
        ),
    ];
    for (what, change) in changes {
        let v = verdict(&p, Some(&doctored(&theirs, |fc| change(fc))));
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{what}: {v:?}");
    }
}

#[test]
fn a_merge_freecad_makes_only_by_taking_a_line_to_nothing_stays_refused() {
    // The nightly sweeps' edit_244_260 (seed 244, 2026-12-15) and edit_239_195 (seed 239,
    // 2026-12-10). In the first, n0000027's start p0000025 is drawn exactly at p0000004, so
    // merging n0000027's end p0000026 onto p0000004 leaves the line 0 mm long, which the gate
    // refuses (#se-the-merged-sketch-is-gated). In the second, p0000017, held at n0000005's
    // midpoint, merged onto n0000005's end p0000002, would hold an end of its own line
    // (#se-an-on-the-merge-makes-hold). FreeCAD 1.1.3 makes each merge with its solve clean,
    // but only by bringing that line's ends together (#se-a-merge-freecad-makes-by-collapsing).
    for (seed, index, line) in [(244, 260, "n0000027"), (239, 195, "n0000005")] {
        let (p, theirs) = swept(seed, index);
        let name = &p.name;
        assert!(
            matches!(rule(&p), Some(Rule::MergeGated(_) | Rule::MergeHoldsOwn(_))),
            "{name}: {:?}",
            p.silico
        );
        let Some(Theirs::Edited(fc)) = &theirs else {
            panic!("{name}: {theirs:?}");
        };
        let i = p.model.elements.iter().position(|e| e == line).unwrap();
        let solved = fc
            .geometry
            .iter()
            .find(|g| g.id == fc.ids_before[i])
            .unwrap();
        let (a, b) = (solved.points["1"], solved.points["2"]);
        let length = libm::hypot(b[0] - a[0], b[1] - a[1]);
        assert!(fc.after.code == 0 && length <= 1e-7, "{name}: {length}");
        let v = verdict(&p, theirs.as_ref());
        agrees(&v);
        assert!(
            v.excused
                .iter()
                .any(|e| e.contains(&format!("only by taking {line} to"))),
            "{name}: {v:?}"
        );
        // That line 1e-6 mm long in FreeCAD's solve: its merge collapses nothing, so where a
        // midpoint names it, a difference; a constraint of the case's gone: a difference.
        let stretched = doctored(&theirs, |fc| {
            let g = fc
                .geometry
                .iter_mut()
                .find(|g| g.id == fc.ids_before[i])
                .unwrap();
            let start = g.points["1"];
            *g.points.get_mut("2").unwrap() = [start[0] + 1e-6, start[1]];
        });
        let v = verdict(&p, Some(&stretched));
        if matches!(rule(&p), Some(Rule::MergeHoldsOwn(_))) {
            assert!(v.excused.is_empty() && !v.how.is_empty(), "{name}: {v:?}");
        }
        let dropped = doctored(&theirs, |fc| {
            let named = fc
                .constraints
                .iter()
                .position(|c| c.name.starts_with("s_"))
                .unwrap();
            fc.constraints.remove(named);
        });
        let v = verdict(&p, Some(&dropped));
        assert!(v.excused.is_empty() && !v.how.is_empty(), "{name}: {v:?}");
    }
}

#[test]
fn a_trimmed_end_two_unheld_cutters_cut_at_one_place_is_excused_only_for_freecads_other_join() {
    // The nightly sweep's edit_241_132 (seed 241, 2026-12-12): n0000016 (y = 8.063) trimmed
    // back to (14.996, 8.063), where the upright n0000006 (x = 14.996) crosses it and the
    // circle c0000022 (centre (14.996, 11.097), radius 3.034: 11.097 - 3.034 = 8.063) touches
    // it, neither held to it. A crossing goes before a contact (#se-of-cuts-within-1e-7-mm),
    // so Silico's end is `on` the upright, as FreeCAD's is by its tie-break (the upright's
    // lower GeoId): they agree, nothing excused.
    let (p, theirs) = swept(241, 132);
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused.iter().all(|e| !e.starts_with("a trimmed end")),
        "{v:?}"
    );
    // Silico's end `on` the circle where FreeCAD's is on the upright, as the old rule had it:
    // the rule takes the crossing, so no tie, reported.
    let mut regressed = p.clone();
    let SilicoSide::Edited(s) = &mut regressed.silico else {
        panic!("{:?}", regressed.silico);
    };
    let at = |member: &str| {
        i32::try_from(s.model.elements.iter().position(|e| e == member).unwrap()).unwrap()
    };
    let (upright, circle) = (at("n0000006"), at("c0000022"));
    let join = s
        .model
        .constraints
        .iter_mut()
        .find(|c| c.kind == "PointOnObject" && c.ints.get(2) == Some(&upright))
        .unwrap();
    join.ints[2] = circle;
    let v = verdict(&regressed, theirs.as_ref());
    assert!(
        v.excused.iter().all(|e| !e.starts_with("a trimmed end"))
            && v.how
                .iter()
                .any(|h| h.contains("FreeCAD has PointOnObject(w0000000, n0000006), Silico hasn't")),
        "{v}"
    );
    // FreeCAD's tie-break the other way, its end `on` the circle (as a lower GeoId would have
    // it): a stated departure, excused.
    let theirs = Some(Theirs::Edited(Box::new({
        let Some(Theirs::Edited(fc)) = &theirs else {
            panic!("{theirs:?}");
        };
        let mut fc = (**fc).clone();
        let geo = |member: &str| {
            let i = p.model.elements.iter().position(|e| e == member).unwrap();
            let id = fc.ids_before[i];
            i32::try_from(fc.geometry.iter().position(|g| g.id == id).unwrap()).unwrap()
        };
        let (upright, circle) = (geo("n0000006"), geo("c0000022"));
        let join = fc
            .constraints
            .iter_mut()
            .find(|c| c.kind == "PointOnObject" && c.name.is_empty() && c.refs[1] == [upright, 0])
            .unwrap();
        join.refs[1] = [circle, 0];
        fc
    })));
    let v = verdict(&p, theirs.as_ref());
    agrees(&v);
    assert!(
        v.excused.iter().any(|e| e.starts_with(
            "a trimmed end that two cutters neither held to the curve cut at one place: Silico holds it on n0000006"
        )) && v.modulo.iter().any(|c| c == "se-of-cuts-within-1e-7-mm"),
        "{v:?}"
    );
    // Ties of one rank, FreeCAD's end on the circle and Silico's on the upright, each excused:
    // the case redrawn with the circle through the end crossing the line (both crossings),
    // or with the upright laid along the line, ending at the end (both contacts, an
    // overlap's end and the circle's touch).
    let tie = "a trimmed end that two cutters neither held to the curve cut at one place";
    let mm = |id_: &str, sketch: &silico_core::document::Sketch| {
        let q = sketch.points.iter().find(|q| q.id == id(id_)).unwrap();
        [q.x.mm(), q.y.mm()]
    };
    let trimmed = p
        .sketch
        .lines
        .iter()
        .find(|l| l.id == id("n0000016"))
        .unwrap();
    let (a, b) = (
        mm(trimmed.from.as_str(), &p.sketch),
        mm(trimmed.to.as_str(), &p.sketch),
    );
    let length = libm::hypot(b[0] - a[0], b[1] - a[1]);
    let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
    let circle = p
        .sketch
        .circles
        .iter()
        .find(|c| c.id == id("c0000022"))
        .unwrap();
    let (centre_id, radius) = (circle.center.clone(), circle.radius.mm());
    let centre = mm(centre_id.as_str(), &p.sketch);
    let t = (centre[0] - a[0]) * along[0] + (centre[1] - a[1]) * along[1];
    let touch = [a[0] + t * along[0], a[1] + t * along[1]];
    let normal = [
        (centre[0] - touch[0]) / radius,
        (centre[1] - touch[1]) / radius,
    ];
    let place = |sketch: &mut silico_core::document::Sketch, id_: &str, at: [f64; 2]| {
        let q = sketch.points.iter_mut().find(|q| q.id == id(id_)).unwrap();
        q.x = silico_core::document::Coordinate::new(at[0]).unwrap();
        q.y = silico_core::document::Coordinate::new(at[1]).unwrap();
    };
    let mut crossing = p.clone();
    place(
        &mut crossing.sketch,
        centre_id.as_str(),
        [
            touch[0] + radius * (0.6 * along[0] + 0.8 * normal[0]),
            touch[1] + radius * (0.6 * along[1] + 0.8 * normal[1]),
        ],
    );
    let mut overlap = p.clone();
    let upright = p
        .sketch
        .lines
        .iter()
        .find(|l| l.id == id("n0000006"))
        .unwrap();
    place(&mut overlap.sketch, upright.from.as_str(), touch);
    place(
        &mut overlap.sketch,
        upright.to.as_str(),
        [touch[0] + 5.0 * along[0], touch[1] + 5.0 * along[1]],
    );
    for (what, redrawn) in [("both crossings", &crossing), ("both contacts", &overlap)] {
        let v = verdict(redrawn, theirs.as_ref());
        assert!(
            v.excused
                .iter()
                .any(|e| e.starts_with(&format!("{tie}: Silico holds it on n0000006"))),
            "{what}: {v}"
        );
    }
    let joined = "FreeCAD has PointOnObject(w0000000, c0000022), Silico hasn't";
    // The upright drawn 1e-6 mm off the cut: no longer at one place, reported.
    let mut off = p.clone();
    for q in &mut off.sketch.points {
        if q.id == id("p0000002") || q.id == id("p0000003") {
            q.x = silico_core::document::Coordinate::new(q.x.mm() + 1e-6).unwrap();
        }
    }
    let v = verdict(&off, theirs.as_ref());
    assert!(v.how.iter().any(|h| h.contains(joined)), "{v}");
    // FreeCAD's end held on a second curve too: not a tie of one join each, reported.
    let twice = doctored(&theirs, |fc| {
        let mut also = fc
            .constraints
            .iter()
            .find(|c| c.kind == "PointOnObject" && c.name.is_empty())
            .unwrap()
            .clone();
        also.refs[1] = [0, 0];
        fc.constraints.push(also);
    });
    let v = verdict(&p, Some(&twice));
    assert!(
        v.excused.iter().all(|e| !e.starts_with("a trimmed end")),
        "{v:?}"
    );
    assert!(!v.how.is_empty(), "{v:?}");
    // Either cutter held to the trimmed line in the case, the upright's end `on` it or
    // `tangent_on` it, or the circle `tangent` to it, named either way round: rank 1 or 2, not
    // this tie, so reported.
    let (upright_end, trimmed, circle) = (
        || Reference::Element(id("p0000002")),
        || Reference::Element(id("n0000016")),
        || Reference::Element(id("c0000022")),
    );
    let side = silico_core::document::TangentSide::Left;
    let holds = [
        Form::On {
            point: upright_end(),
            curve: trimmed(),
        },
        Form::TangentOn {
            a: Reference::Element(id("n0000006")),
            at: upright_end(),
            b: trimmed(),
            direction: silico_core::document::Direction::Same,
        },
        Form::Tangent {
            a: circle(),
            b: trimmed(),
            side,
        },
        Form::Tangent {
            a: trimmed(),
            b: circle(),
            side,
        },
    ];
    for form in holds {
        let mut held = p.clone();
        held.sketch.constraints.push(SketchConstraint {
            id: id("k0000099"),
            form: form.clone(),
        });
        let v = verdict(&held, theirs.as_ref());
        assert!(
            v.excused.iter().all(|e| !e.starts_with("a trimmed end"))
                && v.how.iter().any(|h| h.contains(joined)),
            "{form:?}: {v}"
        );
    }
    // Near misses, each holding a cutter's end or edge to another curve, or another point to
    // the trimmed line: neither cutter held to it, so still the tie, still excused.
    let near_misses = [
        Form::On {
            point: upright_end(),
            curve: circle(),
        },
        Form::On {
            point: Reference::Element(id("p0000099")),
            curve: trimmed(),
        },
        Form::TangentOn {
            a: Reference::Element(id("n0000006")),
            at: upright_end(),
            b: circle(),
            direction: silico_core::document::Direction::Same,
        },
        Form::Tangent {
            a: circle(),
            b: Reference::Element(id("n0000006")),
            side,
        },
        Form::Tangent {
            a: trimmed(),
            b: Reference::Element(id("n0000099")),
            side,
        },
    ];
    for form in near_misses {
        let mut near = p.clone();
        near.sketch.constraints.push(SketchConstraint {
            id: id("k0000099"),
            form: form.clone(),
        });
        let v = verdict(&near, theirs.as_ref());
        assert!(
            v.how.is_empty()
                && v.excused.iter().any(|e| e.starts_with(
                    "a trimmed end that two cutters neither held to the curve cut at one place"
                )),
            "{form:?}: {v}"
        );
    }
}

#[test]
fn a_trim_at_a_cutters_held_end_freecad_holds_on_another_curve_is_excused_as_its_tie_break() {
    // The line n0000002 along y = 0, trimmed past (10, 0), where n0000003 ends, held `on` it,
    // and n0000001 crosses it, held by nothing. A held end goes first
    // (#se-of-cuts-within-1e-7-mm), so Silico's line ends at p0000005 itself, its `on` implied;
    // FreeCAD's tie-break takes the crossing's lower GeoId, a new end on it, the `on` kept.
    let case = case_of(
        "trim_at_a_held_end_and_a_crossing",
        r#""points": [{"id": "p0000001", "x": 10, "y": -5, "construction": false}, {"id": "p0000002", "x": 10, "y": 5, "construction": false}, {"id": "p0000003", "x": 0, "y": 0, "construction": false}, {"id": "p0000004", "x": 20, "y": 0, "construction": false}, {"id": "p0000005", "x": 10, "y": 0, "construction": false}, {"id": "p0000006", "x": 10, "y": 8, "construction": false}],
        "lines": [{"id": "n0000001", "from": "p0000001", "to": "p0000002", "construction": false}, {"id": "n0000002", "from": "p0000003", "to": "p0000004", "construction": false}, {"id": "n0000003", "from": "p0000005", "to": "p0000006", "construction": false}],
        "circles": [], "arcs": [],
        "constraints": [{"id": "k0000001", "type": "on", "point": "p0000005", "curve": "n0000002"}]"#,
        Edit::Trim {
            curve: "n0000002".to_owned(),
            pick: [15.0, 0.0],
        },
    );
    let line = prepare(&case, &mut SketchWorker::start().unwrap()).unwrap();
    let theirs = freecad_outcomes(std::slice::from_ref(&line))
        .unwrap()
        .remove(0);
    // The nightly sweep's edit_364_89 (seed 364): the circle c0000026 trimmed at its top,
    // (-11.363, -12.507), where n0000033 starts, `tangent_on` it, and the upright n0000016
    // crosses it. Silico's arc ends at p0000031, the tangency the arc's end's.
    let (arc, arcs) = swept(364, 89);
    let excused = |v: &Verdict, end: &str, on: &str| {
        v.excused.iter().any(|e| {
            e.starts_with(&format!(
                "a trimmed end that two cutters cut at one place: Silico's is the cutter's own end {end}, which the case holds on the curve, FreeCAD 1.1.3's another there, held on {on},"
            ))
        }) && v.modulo.iter().any(|c| c == "se-of-cuts-within-1e-7-mm")
    };
    for (p, theirs, end, on) in [
        (&line, &theirs, "p0000005", "n0000001"),
        (&arc, &arcs, "p0000031", "n0000016"),
    ] {
        let v = verdict(p, theirs.as_ref());
        agrees(&v);
        assert!(excused(&v, end, on), "{v:?}");
        // The end not held on the curve in the case: no rank of its own, reported.
        let mut unheld = p.clone();
        unheld
            .sketch
            .constraints
            .retain(|k| !matches!(k.form, Form::On { .. } | Form::TangentOn { .. }));
        let v = verdict(&unheld, theirs.as_ref());
        assert!(!v.how.is_empty() && !excused(&v, end, on), "{v}");
    }
    let reported = |p: &Prepared, theirs: &Theirs, what: &str| {
        let v = verdict(p, Some(theirs));
        let apart = "Silico's point p0000005 is one point, which FreeCAD has apart";
        assert!(
            v.how.iter().any(|h| h.starts_with(apart)) && !excused(&v, "p0000005", "n0000001"),
            "{what}: {v}"
        );
    };
    // The crossing drawn 1e-6 mm off the end.
    let mut off = line.clone();
    for q in &mut off.sketch.points {
        if q.id == id("p0000001") || q.id == id("p0000002") {
            q.x = Coordinate::new(q.x.mm() + 1e-6).unwrap();
        }
    }
    reported(&off, theirs.as_ref().unwrap(), "a crossing elsewhere");
    let join = |fc: &FreecadEdited| {
        fc.constraints
            .iter()
            .position(|c| c.kind == "PointOnObject" && c.name.is_empty())
            .unwrap()
    };
    // FreeCAD's new end on the very line whose end is there; the case's `on` gone; and its new
    // end one point with an end of the crossing's.
    let own = doctored(&theirs, |fc| {
        let (join, own) = (join(fc), solved_index(&line, fc, "n0000003"));
        fc.constraints[join].refs[1] = [own, 0];
    });
    reported(&line, &own, "on the line whose end it is");
    let gone = doctored(&theirs, |fc| {
        fc.constraints.retain(|c| c.name != "s_k0000001");
    });
    reported(&line, &gone, "the case's `on` gone");
    let joined = doctored(&theirs, |fc| {
        let mut also = fc.constraints[join(fc)].clone();
        let crossing = solved_index(&line, fc, "n0000001");
        also.kind = "Coincident".to_owned();
        also.refs[1] = [crossing, 1];
        fc.constraints.push(also);
    });
    reported(&line, &joined, "the new end the crossing's too");
    // The end held by the case is a point alone, no cutter's: nothing cuts there but the
    // crossing, so an end taken there is no tie. The line that ended there ends elsewhere.
    let mut alone = line.clone();
    alone.sketch.points.push(SketchPoint {
        id: id("p0000099"),
        x: Coordinate::new(30.0).unwrap(),
        y: Coordinate::new(0.0).unwrap(),
        construction: false,
    });
    for l in &mut alone.sketch.lines {
        if l.id == id("n0000003") {
            l.from = id("p0000099");
        }
    }
    reported(
        &alone,
        theirs.as_ref().unwrap(),
        "a point alone on the line",
    );
    // The tie leaves FreeCAD's new end, the piece's second, compared by its place, before the
    // solve and after it: 1e-6 mm off in either, its join and all else as they were, it's a
    // difference still.
    type Lists = fn(&mut FreecadEdited) -> Vec<&mut Vec<FcGeometry>>;
    let lists: [(bool, Lists); 2] = [(true, the_drag), (false, the_solve)];
    for (p, theirs, end, kind, at) in [
        (&line, &theirs, "p0000005", "line", [10.0, 0.0]),
        (&arc, &arcs, "p0000031", "arc", [-11.363, -12.507]),
    ] {
        for (before_the_solve, list) in lists {
            let moved = doctored(theirs, |fc| {
                for geometry in list(fc) {
                    let ends = geometry.iter_mut().filter(|g| g.kind == kind);
                    let mut ends = ends
                        .filter_map(|g| g.points.get_mut("2"))
                        .filter(|q| apart(**q, at) < 1e-8);
                    ends.next().unwrap()[0] += 1e-6;
                    assert!(ends.next().is_none());
                }
            });
            let v = verdict(p, Some(&moved));
            let [how] = &v.how[..] else {
                panic!("{end}, before the solve {before_the_solve}: {v}");
            };
            assert!(
                how.contains(&format!("point {end} "))
                    && how.starts_with("after the edit, before the solve") == before_the_solve,
                "{end}: {how}"
            );
        }
    }
    // The arc's tangency gone from Silico's, or from FreeCAD's: reported.
    let mut lost = arc.clone();
    let SilicoSide::Edited(s) = &mut lost.silico else {
        panic!("{:?}", lost.silico)
    };
    s.model
        .constraints
        .retain(|c| c.id.as_deref() != Some("k0000034"));
    let v = verdict(&lost, arcs.as_ref());
    assert!(
        !v.how.is_empty() && !excused(&v, "p0000031", "n0000016"),
        "{v}"
    );
    let v = verdict(
        &arc,
        Some(&doctored(&arcs, |fc| {
            fc.constraints.retain(|c| c.name != "s_k0000034");
        })),
    );
    assert!(
        !v.how.is_empty() && !excused(&v, "p0000031", "n0000016"),
        "{v}"
    );
}

/// The extend sweep's case `n` of `seed`, prepared.
fn swept_extend(seed: u64, n: usize) -> Prepared {
    let case = silico_oracle::generate::sketch_extend_cases(seed, 500)
        .unwrap()
        .swap_remove(n);
    assert_eq!(case.name, format!("extend_{seed}_{n}"));
    prepare(&case, &mut SketchWorker::start().unwrap()).unwrap()
}

/// The distance in mm between two points.
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}

/// Where a sketch's points are, by ID.
type Drawn = BTreeMap<String, [f64; 2]>;

/// Where `sketch` draws each point.
fn drawn(sketch: &Sketch) -> Drawn {
    let points = sketch.points.iter();
    points
        .map(|q| (q.id.as_str().to_owned(), [q.x.mm(), q.y.mm()]))
        .collect()
}

/// Silico's edit of `p`: where the case draws each point, where the edit does, and where the
/// solve after it puts it.
fn silicos_places(p: &Prepared) -> [Drawn; 3] {
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{}: Silico didn't edit it: {:?}", p.name, p.silico);
    };
    let solution = s.ours.outcome.as_ref().unwrap();
    let solved = solution.points.iter();
    [
        drawn(&p.sketch),
        drawn(&s.edited.sketch),
        solved
            .map(|(id, [x, y])| (id.as_str().to_owned(), [x.mm(), y.mm()]))
            .collect(),
    ]
}

/// The centre of the arc of radius `r` that turns left out of the end `at` of a line from
/// `from`, tangent to it there (`tangent_at`, direction `same`): `r` to the line's left.
fn left_of(from: [f64; 2], at: [f64; 2], r: f64) -> [f64; 2] {
    let k = r / apart(from, at);
    [at[0] - k * (at[1] - from[1]), at[1] + k * (at[0] - from[0])]
}

#[test]
fn silicos_extend_that_stops_as_short_as_one_of_freecads_runs_is_held_to_that_run_and_by_hand() {
    // `sketch-extend-sweep --seed 52 --count 500`'s case 364: p0000002, the end at
    // (-11.135, -5.176) of the line n0000005, 18.089 mm long from p0000001, moved by 22.374 mm
    // to (11.239, -5.176), drawing along n0000011, which starts there, and the arc a0000014 of
    // radius 7.543 tangent at n0000011's end p0000010. Where FreeCAD's drag stops within 1e-6 mm
    // of the target turns on its heap, the free points following it, so the sweep reports the
    // case where no run stops as short as Silico's (docs/ports/sketch-edit.md,
    // #se-an-answer-freecads-runs-give), whatever Silico does. So this holds Silico's own.
    let p = swept_extend(52, 364);
    let [case, edited, solved] = silicos_places(&p);
    let near = |a: [f64; 2], b: [f64; 2], by: f64, what: &str| {
        assert!(apart(a, b) <= by, "{what}: {a:?}, not {b:?}");
    };
    // By hand: the edit writes the end at its target, and the solve holds the length, the
    // radius, and the tangency, and leaves alone what nothing joins to the end.
    near(edited["p0000002"], [11.239, -5.176], VALUE_TOLERANCE, "end");
    let long = apart(solved["p0000001"], solved["p0000002"]);
    assert!((long - 18.089).abs() <= VALUE_TOLERANCE, "{long}");
    let centre = left_of(solved["p0000002"], solved["p0000010"], 7.543);
    near(solved["p0000012"], centre, VALUE_TOLERANCE, "centre");
    let radius = apart(solved["p0000012"], solved["p0000013"]);
    assert!((radius - 7.543).abs() <= VALUE_TOLERANCE, "{radius}");
    for id in [
        "p0000003", "p0000004", "p0000017", "p0000019", "p0000020", "p0000021",
    ] {
        near(solved[id], case[id], VALUE_TOLERANCE, id);
    }
    // The rest is free, and FreeCAD's to say: the run of 60 nudged ones (2026-12-24) whose drag
    // stopped shortest, 7.643e-7 mm from the target, chosen by that and not by how near
    // Silico's it is. Its line is 7.23e-7 mm too long once its end is written at the target,
    // Silico's 7.72e-7, and the solve takes either's end back by that.
    for (id, at) in [
        ("p0000001", [-6.783439796561775, -6.726358323376521]),
        ("p0000002", [11.238999274472341, -5.176]),
        ("p0000010", [-1.6038481267385478, -14.074566712367226]),
        ("p0000012", [2.6921058943229306, -20.27469800524528]),
        ("p0000013", [10.204243159737576, -19.593050951728156]),
    ] {
        near(solved[id], at, 1e-6, id);
    }
}

#[test]
fn silicos_extend_that_freecads_drag_stops_short_of_reaches_its_target_by_hand() {
    // `sketch-extend-sweep --seed 9 --count 500`'s case 170: p0000002, the start at
    // (-5.461, -0.93) of the vertical line n0000006, moved down by 25.787 mm to (-5.461, -26.717),
    // where FreeCAD's drag stops 0.133 mm short in every run, for a cause not known. Nothing
    // holds the end off the target: the horizontal n0000005 follows it down, and n0000013,
    // parallel to that, with the arc a0000017, of radius 2.808, tangent at its end p0000012.
    let p = swept_extend(9, 170);
    let [case, edited, solved] = silicos_places(&p);
    let near = |a: [f64; 2], b: [f64; 2], what: &str| {
        assert!(apart(a, b) <= VALUE_TOLERANCE, "{what}: {a:?}, not {b:?}");
    };
    for at in [&edited, &solved] {
        near(at["p0000002"], [-5.461, -26.717], "the end");
        near(at["p0000001"], [-23.026, -26.717], "the level line's start");
        assert!((at["p0000012"][1] + 26.717).abs() <= VALUE_TOLERANCE);
        let centre = left_of(at["p0000002"], at["p0000012"], 2.808);
        near(at["p0000015"], centre, "centre");
        let radius = apart(at["p0000015"], at["p0000016"]);
        assert!((radius - 2.808).abs() <= VALUE_TOLERANCE, "{radius}");
        for id in [
            "p0000003", "p0000004", "p0000020", "p0000021", "p0000024", "p0000027", "p0000028",
        ] {
            near(at[id], case[id], id);
        }
    }
}

#[test]
fn silicos_extend_that_freecads_drag_mostly_fails_holds_every_constraint_by_hand() {
    // `sketch-extend-sweep --seed 402 --count 500`'s case 384: p0000002, the end at
    // (29.787, -19.008) of the horizontal line n0000005, moved by 6.818 mm to (36.605, -19.008).
    // FreeCAD's drag raises in 43 of 60 nudged runs and the rest end up to 1.3 m apart, so the
    // free places can be Silico's own; what the constraints say, they can't. The edit writes the
    // end at the target, off the level its drag left the line's start at, and the solve levels
    // the two, the end 2.4 mm from the target: a solve holding the end there is
    // #se-extend-built's open design item, so that isn't held here.
    let p = swept_extend(402, 384);
    let [case, edited, solved] = silicos_places(&p);
    let near = |a: [f64; 2], b: [f64; 2], what: &str| {
        assert!(apart(a, b) <= VALUE_TOLERANCE, "{what}: {a:?}, not {b:?}");
    };
    near(edited["p0000002"], [36.605, -19.008], "end");
    let level = |a: &str, b: &str| {
        let [a, b] = [solved[a], solved[b]];
        assert!((a[1] - b[1]).abs() <= VALUE_TOLERANCE, "{a:?}, {b:?}");
    };
    // n0000005 and n0000007 horizontal, n0000013 parallel to the first, p0000030 on it, and
    // n0000008 vertical.
    level("p0000001", "p0000002");
    level("p0000003", "p0000004");
    level("p0000002", "p0000012");
    level("p0000001", "p0000030");
    assert!((solved["p0000004"][0] - solved["p0000001"][0]).abs() <= VALUE_TOLERANCE);
    // The arc a0000017, of radius 6.019, tangent to n0000013 at its end p0000012, going on as
    // it does: its centre is to the line's left.
    let centre = left_of(solved["p0000002"], solved["p0000012"], 6.019);
    near(solved["p0000015"], centre, "centre");
    let radius = apart(solved["p0000015"], solved["p0000016"]);
    assert!((radius - 6.019).abs() <= VALUE_TOLERANCE, "{radius}");
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    let circle = s.ours.outcome.as_ref().unwrap().radius(&id("c0000028"));
    assert!((circle.unwrap() - 9.491).abs() <= VALUE_TOLERANCE);
    // n0000025 is at 45 degrees to n0000005, which stays level and points right, so it stays
    // where it is, as does all that nothing joins to the end.
    assert!(solved["p0000001"][0] < solved["p0000002"][0]);
    for id in [
        "p0000003", "p0000020", "p0000021", "p0000023", "p0000024", "p0000027", "p0000032",
    ] {
        near(solved[id], case[id], id);
    }
}

#[test]
fn silicos_refusal_of_a_drag_it_cant_build_is_pinned_whole() {
    // `sketch-extend-sweep --seed 196 --count 500`'s case 395, settled where FreeCAD's drag fails
    // in a fifth of its runs (30 of 60 did, and 30 made it). Nothing worked by hand says that a
    // drag must fail, so this pins what Silico answers: the note's refusal of a frame it can't
    // build (#se-a-frame-that-isn-t-a), naming the line and its end. Making the extend instead,
    // or refusing it for another reason, is a change to look at.
    let p = swept_extend(196, 395);
    let SilicoSide::Refused(r) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    assert_eq!(r.code, "invalid_result");
    assert_eq!(
        r.message,
        "line n0000014's end p0000013 can't move by 19.052 mm: the drag reaches geometry that can't be built"
    );
    assert_eq!(r.elements, ["n0000014", "p0000013"]);
    assert_eq!(r.parameter.as_deref(), Some("by"));
}

#[test]
fn silicos_trim_at_a_cutters_held_end_and_a_crossing_is_held_by_hand() {
    // `sketch-edit-sweep --seed 364 --count 500`'s case 89: the circle c0000026, centre
    // (-11.363, -15.178) and radius 2.671, trimmed between its top, where n0000033 starts, held
    // `tangent_on` it, and the free upright n0000016 crosses it, and where n0000023 crosses it on
    // its left. What holds the end at the top is the note's rule
    // (#se-of-cuts-within-1e-7-mm, rank 1): the held end p0000031 itself, never the upright.
    let case = silico_oracle::generate::sketch_edit_cases(364, 500)
        .unwrap()
        .swap_remove(89);
    assert_eq!(case.name, "edit_364_89");
    let p = prepare(&case, &mut SketchWorker::start().unwrap()).unwrap();
    let SilicoSide::Edited(s) = &p.silico else {
        panic!("{:?}", p.silico);
    };
    // The arc keeps the circle's ID and centre, and runs counter-clockwise from the crossing
    // on the left, under the centre, to the top.
    let new = id("w0000000");
    let arc = s
        .edited
        .sketch
        .arcs
        .iter()
        .find(|a| a.id == id("c0000026"))
        .unwrap();
    assert_eq!(
        (&arc.center, &arc.start, &arc.end),
        (&id("p0000025"), &new, &id("p0000031"))
    );
    assert_eq!(s.edited.added, [new.clone(), id("w0000001")]);
    // n0000023 runs up at 45 degrees through (-17.672, -20.152): y = x - 2.48, which is 1.335 mm
    // above the centre at its x. So the crossing is `u` to the centre's side with
    // u^2 + (u + 1.335)^2 = 2.671^2, the lesser root.
    let u = (-1.335 - (2.0 * 2.671_f64 * 2.671 - 1.335_f64 * 1.335).sqrt()) / 2.0;
    let crossing = [-11.363 + u, -13.843 + u];
    let [before, edited, solved] = silicos_places(&p);
    for at in [&edited, &solved] {
        assert!(apart(at["w0000000"], crossing) <= VALUE_TOLERANCE, "{at:?}");
        assert!(apart(at["p0000031"], [-11.363, -12.507]) <= VALUE_TOLERANCE);
        // Every point the case drew is where it was.
        for (id, was) in &before {
            assert!(apart(at[id], *was) <= VALUE_TOLERANCE, "{id}: {at:?}");
        }
        assert_eq!(at.len(), before.len() + 1);
    }
    // Every constraint of the case's but the tangency is as it was. That is the arc's end's
    // now, and the new point is `on` the line that cuts there.
    let mut held = p.sketch.constraints.clone();
    let tangency = held.iter_mut().find(|k| k.id == id("k0000034")).unwrap();
    let Form::TangentOn {
        a,
        at,
        b,
        direction,
    } = tangency.form.clone()
    else {
        panic!("{tangency:?}")
    };
    tangency.form = Form::TangentAt {
        a,
        b,
        at,
        direction,
    };
    held.push(SketchConstraint {
        id: id("w0000001"),
        form: Form::On {
            point: Reference::Element(new),
            curve: Reference::Element(id("n0000023")),
        },
    });
    assert_eq!(s.edited.sketch.constraints, held);
}

/// `run` with point `id` of `p`'s off by `by` mm in y, in each of `list`'s geometries.
fn shifted(
    p: &Prepared,
    run: &Theirs,
    id: &str,
    by: f64,
    list: fn(&mut FreecadEdited) -> Vec<&mut Vec<FcGeometry>>,
) -> Theirs {
    let places = p.model.places.get(id).unwrap().clone();
    doctored(&Some(run.clone()), |fc| {
        for geometry in list(fc) {
            for (g, pos) in &places {
                let g = &mut geometry[usize::try_from(*g).unwrap()];
                g.points.get_mut(&pos.to_string()).unwrap()[1] += by;
            }
        }
    })
}

fn both_solves(fc: &mut FreecadEdited) -> Vec<&mut Vec<FcGeometry>> {
    vec![&mut fc.edited, &mut fc.geometry]
}

fn the_drag(fc: &mut FreecadEdited) -> Vec<&mut Vec<FcGeometry>> {
    vec![&mut fc.edited]
}

fn the_solve(fc: &mut FreecadEdited) -> Vec<&mut Vec<FcGeometry>> {
    vec![&mut fc.geometry]
}

/// A hand case's nudged run of FreeCAD's that agrees with Silico, for the tests of
/// [`settled`] to change.
fn agreeing_run(case: &str) -> (Prepared, Theirs) {
    let (_, prepared, _) = both(&[case]);
    let p = prepared.into_iter().next().unwrap();
    let runs = freecad_nudged(&p).unwrap();
    assert_eq!(runs.len(), usize::try_from(NUDGES).unwrap());
    let run = runs.into_iter().next().unwrap();
    agrees(&verdict(&p, Some(&run)));
    (p, run)
}

#[test]
fn a_drag_neither_side_can_build_is_settled_where_freecads_fails_in_a_fifth_of_its_runs() {
    // `sketch-extend-sweep --seed 196 --count 500`'s case 395: Silico's drag reaches geometry
    // that can't be built. FreeCAD's fails too in about half its nudged runs, which 1.1.3 says
    // only by leaving the sketch as it was (#se-a-frame-that-isn-t-a), and makes the extend in the
    // rest.
    let p = swept_extend(196, 395);
    assert_eq!(rule(&p), Some(Rule::ExtendFrame), "{:?}", p.silico);
    let runs = freecad_nudged(&p).unwrap();
    let leaves = |t: &Theirs| {
        let v = verdict(&p, Some(t));
        v.how.is_empty()
            && v.excused
                .iter()
                .any(|e| e.contains("FreeCAD 1.1.3's drag fails, leaves the sketch as it was"))
    };
    let untouched = runs.iter().find(|t| leaves(t)).unwrap();
    let made = runs
        .iter()
        .find(|t| !verdict(&p, Some(t)).how.is_empty())
        .unwrap();
    let mix = |p: &Prepared, failed: &Theirs, made: &Theirs, times: usize| {
        let mut runs = vec![failed.clone(); times];
        runs.resize(60, made.clone());
        settled(p, &runs)
    };
    let mixed = |failed: &Theirs, times: usize| mix(&p, failed, made, times);
    let why = mixed(untouched, 12).unwrap();
    assert!(
        why.contains("12 of its 60 nudged runs give Silico's answer"),
        "{why}"
    );
    assert_eq!(mixed(untouched, 11), None);
    // The same where Silico's drag ends in no solution, the frame's other refusal.
    let mut ended = p.clone();
    let SilicoSide::Refused(r) = &mut ended.silico else {
        panic!("{:?}", ended.silico)
    };
    r.message = r.message.replace(
        "the drag reaches geometry that can't be built",
        "the drag's solve ended Failed",
    );
    assert!(r.message.ends_with("ended Failed"), "{r:?}");
    assert!(mix(&ended, untouched, made, 12).is_some());
    assert_eq!(mix(&ended, untouched, made, 11), None);
    // A drag that raises is one bit too, held to the same.
    let raised = Theirs::Failed(
        "Not able to extend geometry with id : (4) for increment (19.052) and point position (2)"
            .to_owned(),
    );
    assert!(mixed(&raised, 12).is_some());
    assert_eq!(mixed(&raised, 11), None);
    // So it is where the gate refuses what Silico's drag makes: `sketch-extend-sweep --seed 173`'s
    // case 34, a circle taken to a radius of 9.5e-11 mm, FreeCAD's drag raising in 21 of 60
    // nudged runs and making the circle as small in the rest.
    let gated = swept_extend(173, 34);
    assert_eq!(rule(&gated), Some(Rule::ExtendGated), "{:?}", gated.silico);
    let runs = freecad_nudged(&gated).unwrap();
    let small = runs
        .iter()
        .find(|t| matches!(t, Theirs::Edited(_)))
        .unwrap();
    assert!(mix(&gated, &raised, small, 12).is_some());
    assert_eq!(mix(&gated, &raised, small, 11), None);
    // A sketch FreeCAD's drag moved a point of, past the comparison's 1e-8 mm, isn't left.
    let moved = shifted(&p, untouched, "p0000013", 1.1e-8, the_drag);
    assert_eq!(mixed(&moved, 60), None);
}

#[test]
fn a_case_is_settled_where_a_nudged_run_gives_silicos_answer_whole() {
    let (p, run) = agreeing_run("extend_line_beside_a_reference");
    let off = |by| shifted(&p, &run, "p0000001", by, both_solves);
    let why = settled(&p, &[off(3.0), run.clone(), off(60.0)]).unwrap();
    assert!(
        why.contains("1 of its 3 nudged runs give Silico's answer, compared in full"),
        "{why}"
    );
    assert_eq!(settled(&p, &[off(3.0), off(3.0), off(3.0)]), None);
    assert_eq!(settled(&p, &[]), None);
}

#[test]
fn a_lines_extend_is_settled_where_its_places_are_as_near_freecads_runs_as_theirs_are() {
    // The horizontal line's free start, drawn at (0, 0), which FreeCAD's runs put `by` mm off
    // in y. Silico's is as far from the nearest run's as that is off; the rule's measure is
    // the farthest of the quarter of the other runs nearest that one.
    let (p, run) = agreeing_run("extend_line_beside_a_reference");
    let off = |by: f64| shifted(&p, &run, "p0000001", by, both_solves);
    let all = |by: &[f64]| by.iter().map(|by| off(*by)).collect::<Vec<_>>();
    let scattered = [1.0, 2.5, 3.0, 60.0, 61.0, 62.0, 63.0, 64.0];
    // Of eight, the quarter is two: 2 mm from the nearest, 1 mm off.
    let why = settled(&p, &all(&scattered)).unwrap();
    assert!(
        why.contains("as near as the nearest 1 in 4 of the others' are"),
        "{why}"
    );
    // 3 mm off, the quarter 1.5 mm; and close together 3 mm off, but for one that strays.
    assert_eq!(
        settled(&p, &all(&[3.0, 4.0, 4.5, 60.0, 61.0, 62.0, 63.0, 64.0])),
        None
    );
    assert_eq!(
        settled(&p, &all(&[3.0, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 60.0])),
        None
    );
    // Fewer than four are no quarter of anything.
    assert_eq!(settled(&p, &all(&[1.0, 2.5, 3.0])), None);
    // The nearest a stray, some 96 mm from the rest, which are 1 or 2 mm from their quarter's
    // farthest, 1 mm for the median: Silico's may be 4 mm from it, no more.
    let stray = |by: f64| {
        let rest = [100.0, 101.0, 102.0, 103.0, 104.0, 105.0, 106.0];
        settled(&p, &all(&[&[by][..], &rest].concat()))
    };
    assert!(stray(3.9).is_some());
    assert_eq!(stray(4.1), None);
    // The rest at one place, the median run at its quarter's farthest: Silico's may still be
    // the 1e-6 mm from the stray that one place's runs may be apart.
    let close = |by: f64| settled(&p, &all(&[by, 7.0, 7.0, 7.0, 7.0, 7.0, 7.0, 7.0]));
    assert!(close(0.9e-6).is_some());
    assert_eq!(close(1.1e-6), None);
    // As `sketch-extend-sweep --seed 52`'s case 364 has them, whose drags stop anywhere in the
    // last 1e-6 mm before the target: a run that stopped about as short as Silico's ends
    // 2.3e-7 mm from it, and the rest 3.6e-6 mm. With no such run in the sample, the difference
    // is reported.
    let shortfalls = |nearest: f64| {
        let rest = [3.6e-6; 6];
        settled(&p, &all(&[&[nearest][..], &rest, &[24.0]].concat()))
    };
    assert!(shortfalls(2.3e-7).is_some());
    assert_eq!(shortfalls(3.6e-6), None);
    // The other line's start, at (0, 5) in Silico's answer and `by` mm off in y in every run,
    // which the scatter would hide: one place of FreeCAD's, so Silico's must be there too.
    // Where the runs put it apart, it's part of the scatter.
    let one_place = |by: f64, last: f64| {
        let mut runs: Vec<Theirs> = all(&scattered)
            .iter()
            .map(|run| shifted(&p, run, "p0000004", by, both_solves))
            .collect();
        let run = shifted(&p, &runs[7], "p0000004", last, both_solves);
        runs[7] = run;
        settled(&p, &runs)
    };
    assert!(one_place(0.9e-6, 0.0).is_some());
    assert_eq!(one_place(1.1e-6, 0.0), None);
    assert_eq!(one_place(0.5, 0.0), None);
    assert_eq!(one_place(0.5, 0.9e-6), None);
    assert!(one_place(0.5, 1.1e-6).is_some());
    // 1 in 5 must solve: of sixty, twelve, their quarter three runs, 2.5 mm from the nearest;
    // not eleven, though alone those would do. FreeCAD's drag raising, or its solve failing.
    let twelve = [
        1.0, 2.5, 3.0, 3.5, 60.0, 61.0, 62.0, 63.0, 64.0, 65.0, 66.0, 67.0,
    ];
    let failing = |mut runs: Vec<Theirs>| {
        let raised = Theirs::Failed("Not able to extend geometry with id : (0)".to_owned());
        let unsolved = doctored(&Some(off(0.0)), |fc| fc.after.code = -1);
        runs.resize(40, raised);
        runs.resize(60, unsolved);
        runs
    };
    let why = settled(&p, &failing(all(&twelve))).unwrap();
    assert!(
        why.contains("one of the 12 of its 60 nudged runs that solve"),
        "{why}"
    );
    assert_eq!(settled(&p, &failing(all(&twelve[..11]))), None);
    assert!(settled(&p, &all(&twelve[..11])).is_some());
    // Where fewer than half solve, each that does must take Silico's answer, the farthest too.
    let one_wont = |runs: usize| {
        let mut by = twelve.to_vec();
        by.extend((68_i32..).map(f64::from).take(runs - 12));
        let mut solved = all(&by);
        solved[11] = doctored(&Some(off(67.0)), |fc| {
            fc.answered.as_mut().unwrap().solve.code = -1;
        });
        settled(&p, &failing(solved))
    };
    assert_eq!(one_wont(12), None);
    assert_eq!(one_wont(29), None);
    assert!(one_wont(30).is_some());
    // An arc's extend is a write, not a drag, so its runs' scatter settles nothing.
    let (arc, run) = agreeing_run("extend_arc_end_by_30");
    let end = |by: f64| shifted(&arc, &run, "p0000003", by, both_solves);
    assert_eq!(settled(&arc, &scattered.map(end)), None);
}

#[test]
fn a_lines_extend_isnt_settled_by_places_alone() {
    let (p, run) = agreeing_run("extend_line_beside_a_reference");
    let scattered = [1.0, 2.5, 3.0, 60.0, 61.0, 62.0, 63.0, 64.0];
    let runs: Vec<Theirs> = scattered
        .iter()
        .map(|by| shifted(&p, &run, "p0000001", *by, both_solves))
        .collect();
    let with = |i: usize, change: &dyn Fn(&mut FreecadEdited)| {
        let mut runs = runs.clone();
        runs[i] = doctored(&Some(runs[i].clone()), change);
        settled(&p, &runs)
    };
    assert!(with(0, &|_| ()).is_some());
    // The nearest run otherwise different: another run's difference says nothing.
    type Difference = Box<dyn Fn(&mut FreecadEdited)>;
    let differences: [(&str, Difference); 6] = [
        (
            "a constraint fewer",
            Box::new(|fc| drop(fc.constraints.pop())),
        ),
        ("fewer degrees of freedom", Box::new(|fc| fc.after.dof -= 1)),
        (
            "no solve of Silico's answer",
            Box::new(|fc| fc.answered = None),
        ),
        (
            "Silico's answer failing its solve",
            Box::new(|fc| fc.answered.as_mut().unwrap().solve.code = -1),
        ),
        (
            "Silico's answer solving to other degrees of freedom",
            Box::new(|fc| fc.answered.as_mut().unwrap().solve.dof -= 1),
        ),
        (
            "Silico's answer moved by its solve",
            Box::new(|fc| {
                let g = &mut fc.answered.as_mut().unwrap().geometry[0];
                g.points.get_mut("1").unwrap()[0] += 1.1e-8;
            }),
        ),
    ];
    for (what, change) in &differences {
        assert_eq!(with(0, change), None, "{what}");
        assert!(with(1, change).is_some(), "{what}, of another run");
    }
    // Every run's reference 10 mm from Silico's: far past the 1.5 mm their places scatter by.
    let measured: Vec<Theirs> = runs
        .iter()
        .map(|run| {
            doctored(&Some(run.clone()), |fc| {
                let reference = fc.constraints.iter_mut().find(|c| !c.driving).unwrap();
                reference.value += 10.0;
            })
        })
        .collect();
    assert_eq!(settled(&p, &measured), None);
}

#[test]
fn an_extend_that_takes_an_arc_off_one_radius_is_settled_by_its_drag_alone() {
    // `sketch-extend-sweep --seed 175 --count 500`'s case 208: n0000015's end, which the arc
    // a0000018 starts at, written at its target 0.19 mm off the arc's radius as the drag left
    // it. FreeCAD's arc, of one radius, takes the written end's, so its solve starts from
    // another sketch than Silico's and ends 0.19 mm away (#540); their drags agree.
    let p = swept_extend(175, 208);
    let mut runs = freecad_nudged(&p).unwrap();
    let why = settled(&p, &runs).unwrap();
    assert!(
        why.contains(
            "after the solve, only the points no solve moved are compared: Silico's solve starts from a0000018, whose two ends are at two distances from its centre"
        ),
        "{why}"
    );
    // Of those that solve, sixty alike: Silico's drag isn't theirs to the last bit, and
    // nothing says how near is near.
    runs.retain(|t| matches!(t, Theirs::Edited(fc) if fc.after.code == 0));
    assert_eq!(settled(&p, &vec![runs[0].clone(); 60]), None);
    // After the solve, the rest within twice the gap of the nearest run's: a corner every run's
    // solve takes 0.45 mm on is past 2 × 0.187 mm; 0.3 mm isn't.
    let solve_moves = |by: f64| {
        let runs: Vec<Theirs> = runs
            .iter()
            .map(|run| shifted(&p, run, "p0000003", by, the_solve))
            .collect();
        settled(&p, &runs)
    };
    assert!(solve_moves(0.3).is_some());
    assert_eq!(solve_moves(0.45), None);
    // The drag's radius of that arc, which the write hides, is FreeCAD's dragged end's
    // distance from its centre: 50 mm off, it isn't Silico's.
    let runs: Vec<Theirs> = runs
        .iter()
        .map(|run| {
            doctored(&Some(run.clone()), |fc| {
                fc.dragged_end.as_mut().unwrap()[0] += 50.0;
            })
        })
        .collect();
    assert_eq!(settled(&p, &runs), None);
}

#[test]
fn the_extend_whose_drag_freecad_stops_short_every_run_is_settled_by_name_and_only_so() {
    // `sketch-extend-sweep --seed 9 --count 500`'s case 170: Silico's drag takes the end to its
    // target, (-5.461, -26.717); FreeCAD's stops 0.133 mm short in every run, however nudged.
    let p = swept_extend(9, 170);
    let runs = freecad_nudged(&p).unwrap();
    let why = settled(&p, &runs).unwrap();
    assert!(
        why.contains("stops short of the extend's target in each of its 60 nudged runs"),
        "{why}"
    );
    let unlisted = Prepared {
        name: "extend_9_170_unlisted".to_owned(),
        ..p.clone()
    };
    assert_eq!(settled(&unlisted, &runs), None);
    assert_eq!(settled(&p, &[]), None);
    // Any one run otherwise: its drag at the target, its solve failed, a constraint fewer, or
    // Silico's answer not a solution of FreeCAD's.
    type Difference = Box<dyn Fn(&mut FreecadEdited)>;
    let differences: [(&str, Difference); 4] = [
        (
            "the drag at the target",
            Box::new(|fc| fc.dragged_end = Some([-5.461, -26.717])),
        ),
        ("the solve failed", Box::new(|fc| fc.after.code = -1)),
        (
            "a constraint fewer",
            Box::new(|fc| drop(fc.constraints.pop())),
        ),
        ("no answer", Box::new(|fc| fc.answered = None)),
    ];
    for (what, change) in &differences {
        let mut runs = runs.clone();
        runs[59] = doctored(&Some(runs[59].clone()), change);
        assert_eq!(settled(&p, &runs), None, "{what}");
    }
    // Silico's own end off its target: the drag that stops short would be Silico's.
    let Edit::Extend { curve, end, .. } = &p.edit else {
        panic!("{:?}", p.edit)
    };
    let farther = Prepared {
        edit: Edit::Extend {
            curve: curve.clone(),
            end: *end,
            by: ExtendBy::Length(25.788),
        },
        ..p.clone()
    };
    assert_eq!(settled(&farther, &runs), None);
}

#[test]
fn an_extend_freecads_drag_leaves_where_it_is_is_reported_where_silico_makes_it() {
    // extend_held_end: the line's end held, so Silico refuses the extend and FreeCAD's drag
    // leaves it. Silico making it all the same, the end written at the target as main did
    // where the drag left it a rounding off (extend_254_479): the solve brings it back, and
    // the harness says so whatever the places say (#se-a-line-s-end-that-stays).
    let (cases, prepared, theirs) = both(&["extend_held_end"]);
    let p = &prepared[0];
    agrees(&verdict(p, theirs[0].as_ref()));
    let Edit::Extend { curve, end, by } = &p.edit else {
        panic!("{:?}", p.edit)
    };
    let ExtendBy::Length(by) = by else {
        panic!("{by:?}")
    };
    let line = p
        .sketch
        .lines
        .iter()
        .find(|l| l.id.as_str() == curve)
        .unwrap();
    let (moving, other) = match end {
        sketch_edit::ExtendEnd::Start => (&line.from, &line.to),
        sketch_edit::ExtendEnd::End => (&line.to, &line.from),
    };
    let at = |id: &ElementId| {
        let q = p.sketch.points.iter().find(|q| q.id == *id).unwrap();
        [q.x.mm(), q.y.mm()]
    };
    let (from, to) = (at(other), at(moving));
    let along = by / libm::hypot(to[0] - from[0], to[1] - from[1]);
    let mut sketch = p.sketch.clone();
    let written = sketch.points.iter_mut().find(|q| q.id == *moving).unwrap();
    written.x = Coordinate::new(to[0] + (to[0] - from[0]) * along).unwrap();
    written.y = Coordinate::new(to[1] + (to[1] - from[1]) * along).unwrap();
    let edited = Edited {
        modified: vec![moving.clone()],
        sketch,
        added: Vec::new(),
        removed: Vec::new(),
    };
    // FreeCAD is asked the extend as it is of one Silico makes, its end written at the target
    // after its drag: where Silico refuses, as here, `prepare` leaves its end alone.
    let mut worker = SketchWorker::start().unwrap();
    let made = Prepared {
        silico: silico_side(&cases[0].document, cases[0].feature, edited, &mut worker).unwrap(),
        plan: plan(&p.sketch, &p.model, &p.edit),
        ..p.clone()
    };
    let said = |theirs: &Theirs| {
        verdict(&made, Some(theirs))
            .how
            .iter()
            .any(|h| h.contains("whose end p0000002 FreeCAD's drag leaves where it was"))
    };
    let run = freecad_outcomes(std::slice::from_ref(&made))
        .unwrap()
        .remove(0)
        .unwrap();
    // That alone: each side's end is written at the target, and each solve brings it back.
    let v = verdict(&made, Some(&run));
    assert!(said(&run) && v.how.len() == 1, "{v}");
    // To the gate's 1e-7 mm; an end FreeCAD's drag moves farther lands where the solve puts it.
    let left = |by: f64| {
        doctored(&Some(run.clone()), |fc| {
            fc.dragged_end = Some([to[0] + by, to[1]]);
        })
    };
    assert!(said(&left(0.9e-7)));
    assert!(!said(&left(1.1e-7)));
    // Such a run is Silico's answer whole, so it settles the case where most runs move the
    // end; but not where half of them hold it, as constraints that hold it do in every heap.
    let moved = left(1.1e-7);
    agrees(&verdict(&made, Some(&moved)));
    let settles = |moved_in: usize, held_in: usize| {
        let mut runs = vec![moved.clone(); moved_in];
        runs.resize(moved_in + held_in, run.clone());
        settled(&made, &runs)
    };
    let why = settles(3, 2).unwrap();
    assert!(why.contains("3 of its 5 nudged runs give"), "{why}");
    assert_eq!(settles(2, 2), None);
    assert_eq!(settles(1, 2), None);
    assert_eq!(settles(12, 48), None);
}
