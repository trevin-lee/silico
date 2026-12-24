//! The expression rows' oracle (M7.7; docs/design/m7.0-parameters.md, section 10;
//! docs/ports/expressions.md, section 8): every row of tests/oracle/expressions/cases.json
//! (protected), an expression as typed, evaluated by Silico through the gate and by FreeCAD
//! 1.1.3's own expression engine, and each compared with its answer by hand. The two agree, or
//! the row names the section of M7.0 that chose otherwise. That the file holds each row it
//! must; that a row can't leave a disagreement out; and that the harness sees each side
//! answer otherwise.
//! Needs the FreeCAD oracle (`pixi install -e oracle`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value as Json, json};
use silico_oracle::expressions::{
    self, Answer, Compared, FreecadPrinted, Given, Outcome, Row, compare, platform, report, rows,
    silico,
};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");
const DESIGN: &str = include_str!("../../../docs/design/m7.0-parameters.md");

fn every_row() -> Vec<Row> {
    expressions::load(Path::new(CASES)).unwrap().unwrap()
}

#[test]
fn every_expression_row_is_as_it_says_in_silico_and_in_freecad_by_the_oracle() {
    let rows = every_row();
    let found = expressions::run(&rows).unwrap();
    println!("{found}");
    assert!(
        found.differences.is_empty(),
        "{} rows:\n{}",
        found.differences.len(),
        found.differences.join("\n")
    );
    // The agreement table (docs/ports/expressions.md, section 8): a row added or changed says
    // so there too.
    assert_eq!(
        (found.agree, found.both_refuse, &found.differ),
        (
            217,
            45,
            &BTreeMap::from(
                [
                    ("2.1", 26),
                    ("2.2", 25),
                    ("2.3", 31),
                    ("2.4", 36),
                    ("2.5", 14),
                    ("2.7", 5),
                    ("4.3", 1),
                ]
                .map(|(section, count)| (section.to_owned(), count))
            )
        )
    );
}

#[test]
fn the_rows_hold_every_probed_row_and_cite_sections_the_design_has() {
    let rows = every_row();
    let from: BTreeSet<&str> = rows
        .iter()
        .flat_map(|r| r.from.iter().map(String::as_str))
        .collect();
    // expressions.md's section 2: P1 to P8, N1 to N15, S1 to S3, and the names' R1 to R3; and
    // section 5's files of FreeCAD's tests.
    let probed = (1..=8)
        .map(|n| format!("P{n}"))
        .chain((1..=15).map(|n| format!("N{n}")))
        .chain((1..=3).map(|n| format!("S{n}")))
        .chain((1..=3).map(|n| format!("R{n}")));
    let missing: Vec<String> = probed.filter(|p| !from.contains(p.as_str())).collect();
    assert!(missing.is_empty(), "no row is from {missing:?}");
    for test in [
        "TestSpreadsheet.test_cos",
        "TestSpreadsheet.test_sin",
        "TestSpreadsheet.test_tan",
        "TestSpreadsheet.test_abs",
        "TestSpreadsheet.test_exp",
        "TestSpreadsheet.test_log",
        "TestSpreadsheet.test_log10",
        "TestSpreadsheet.test_round",
        "TestSpreadsheet.test_trunc",
        "TestSpreadsheet.test_ceil",
        "TestSpreadsheet.test_floor",
        "TestSpreadsheet.test_asin",
        "TestSpreadsheet.test_acos",
        "TestSpreadsheet.test_atan",
        "TestSpreadsheet.test_sqrt",
        "TestSpreadsheet.test_mod",
        "TestSpreadsheet.test_atan2",
        "TestSpreadsheet.test_pow",
        "TestSpreadsheet.test_hypot",
        "TestSpreadsheet.test_cath",
        "TestSpreadsheet.test_min",
        "TestSpreadsheet.test_max",
        "TestSpreadsheet.testPrecedence",
        "TestSpreadsheet.testUnits",
        "TestSpreadsheet.testNumbers",
        "TestSpreadsheet.testQuantitiesAndFractionsAsNumbers",
        "TestSpreadsheet.testAmbiguousAlias",
        "TestSpreadsheet.testSetInvalidAlias",
        "TestSpreadsheet.testIssue19517",
        "TestSpreadsheet.testIssue3432",
        "DocumentExpressionCases.testExpression",
        "DocumentExpressionCases.testCyclicDependencyOnPlacement",
        "PropertyTests.testRemovePropertyExpression",
        "TestSketchExpression.testConstraintWithExpression",
        "UnitTests.testConversions",
        "UnitTests.testImperial",
        "Quantity.cpp TestPow",
        "Unit.cpp overflow",
        "Expression.cpp Evaluate.test_evaluate_simple",
    ] {
        assert!(
            from.iter().any(|f| f.starts_with(test)),
            "no row is from {test}"
        );
    }
    let headings: BTreeSet<&str> = DESIGN
        .lines()
        .filter_map(|l| l.strip_prefix("## ").or_else(|| l.strip_prefix("### ")))
        .filter_map(|l| l.split(' ').next())
        .map(|n| n.trim_end_matches('.'))
        .collect();
    for row in rows.iter() {
        if let Some(section) = &row.section {
            assert!(headings.contains(section.as_str()), "{row}: {section}");
        }
    }
    // FreeCAD's answer is its platform's for N6's casts alone.
    let by_platform: Vec<&str> = rows
        .iter()
        .filter(|r| matches!(&r.freecad, Some(expressions::Theirs::Each(_))))
        .map(|r| r.text.as_str())
        .collect();
    assert_eq!(by_platform, ["3000000000", "3000000000 mm"]);
}

/// One row, `json`, read as the file is.
fn row(json: Json) -> Row {
    rows(&json!([json]).to_string()).unwrap().remove(0)
}

fn refused(json: Json) -> String {
    rows(&json!([json]).to_string()).unwrap_err()
}

/// A quantity as FreeCAD's side gives it.
fn gives(value: f64, unit: [i32; 8]) -> Given {
    Given::Gives {
        bits: format!("{:016x}", value.to_bits()),
        unit,
    }
}

const NONE: [i32; 8] = [0; 8];
const MM: [i32; 8] = [1, 0, 0, 0, 0, 0, 0, 0];

fn evaluated(answers: Vec<Given>) -> Outcome {
    Outcome::Evaluated {
        answers,
        printed: None,
    }
}

/// How `row` isn't as it says, evaluated by Silico, when FreeCAD gives `answers`.
fn against(row: &Row, answers: Vec<Given>) -> Compared {
    compare(row, &silico(row), &evaluated(answers), &platform())
}

#[test]
fn a_row_that_hides_a_disagreement_isnt_read() {
    // Each rule of a row, broken alone: a disagreement can't be written without the section
    // that chose it, nor a section without FreeCAD's answer and the text that would agree.
    let good = json!({"from": ["P2"], "text": "2^3^2", "silico": "512", "freecad": "64",
        "spelled": "2 ^ (3 ^ 2)", "section": "2.2", "why": "groups right to left"});
    row(good.clone());
    let without = |key: &str| {
        let mut one = good.clone();
        one.as_object_mut().unwrap().remove(key);
        refused(one)
    };
    let with = |key: &str, value: Json| {
        let mut one = good.clone();
        one[key] = value;
        refused(one)
    };
    for (said, want) in [
        (without("section"), "without a section"),
        (without("why"), "a section without a reason"),
        (without("freecad"), "doesn't say what FreeCAD answers"),
        (without("spelled"), "how FreeCAD spells it"),
        (without("from"), "from"),
        (without("silico"), "silico"),
        (with("from", json!([])), "comes from nowhere"),
        (with("silico", json!("true")), "isn't a quantity"),
        (with("silico", json!("512 furlong")), "no base unit"),
        (with("silico", json!("512 mm mm")), "mm twice"),
        (with("silico", json!("512 mm^1")), "is written"),
        (with("silico", json!({"refuses": ""})), "isn't an answer"),
        (with("tolerance", json!(5)), "tolerance"),
    ] {
        assert!(said.contains(want), "{said}");
    }
    let both = json!({"from": ["N1"], "text": "1 2", "silico": {"refuses": "a"},
        "freecad": {"refuses": "b"}});
    row(both.clone());
    let mut chosen = both.clone();
    chosen["section"] = json!("2.2");
    chosen["why"] = json!("for no reason");
    assert!(refused(chosen).contains("refused by both"));
    let mut spelt = both;
    spelt["spelled"] = json!("1");
    assert!(refused(spelt).contains("spelled for FreeCAD"));
    // Unlisted, one answer where FreeCAD refuses.
    let unlisted = json!({"from": ["P6"], "text": "10 + 5mm", "silico": "15 mm",
        "freecad": {"refuses": "Unit mismatch"}});
    assert!(refused(unlisted).contains("no section"));
    let twice = rows(&json!([good, good]).to_string()).unwrap_err();
    assert!(twice.contains("two rows are"), "{twice}");
    assert!(rows("[]").unwrap_err().contains("no rows"));
}

#[test]
fn the_harness_sees_each_side_answer_otherwise() {
    let sum = row(json!({"from": ["x"], "text": "0.1 + 0.2", "silico": "0.30000000000000004"}));
    let right = 0.1 + 0.2;
    let same = vec![gives(right, NONE), gives(right, NONE)];
    assert_eq!(
        against(&sum, same.clone()),
        Compared {
            apart: Some(0),
            ..Compared::default()
        }
    );
    // One double off, another unit, a refusal, a truth value, another object: each is seen.
    for wrong in [
        gives(0.3, NONE),
        gives(right, MM),
        Given::Refused("no".to_owned()),
        Given::Truth(true),
        Given::Other("complex".to_owned()),
    ] {
        let how = against(&sum, vec![wrong.clone(), gives(right, NONE)]).how;
        assert!(
            how[0].contains("is said to give 0.30000000000000004"),
            "{how:?}"
        );
        // And in the text in FreeCAD's words alone.
        let how = against(&sum, vec![gives(right, NONE), wrong]).how;
        assert_eq!(how.len(), 1, "{how:?}");
        assert!(how[0].contains("in its own words"), "{how:?}");
    }
    // Silico's own answer against the hand's.
    let wrong = row(json!({"from": ["x"], "text": "0.1 + 0.2", "silico": "0.3"}));
    let how = against(&wrong, same).how;
    assert!(how[0].starts_with("Silico gives 0.30000000000000004, and by hand it's 0.3"));
    // A refusal's whole message, and a phrase of FreeCAD's.
    let refuses = row(json!({"from": ["x"], "text": "1 ? 2 : 3",
        "silico": {"refuses": "\"=1 ? 2 : 3\" has ? (U+003F) at column 3, which no expression may hold"},
        "freecad": "2", "section": "2.1", "why": "no conditional"}));
    assert_eq!(against(&refuses, vec![gives(2.0, NONE)]).how, [""; 0]);
    let mut other = refuses;
    other.silico = Answer::Refuses("it can't".to_owned());
    assert_eq!(against(&other, vec![gives(2.0, NONE)]).how.len(), 1);
    // FreeCAD's side lost or failed, or answering for another text, is never agreement.
    for outcome in [
        Outcome::Lost("crashed".to_owned()),
        Outcome::Failed("why".to_owned()),
        evaluated(vec![]),
        evaluated(vec![gives(right, NONE)]),
    ] {
        assert!(!compare(&sum, &silico(&sum), &outcome, "x").how.is_empty());
    }
}

#[test]
fn a_row_the_design_chose_to_differ_on_has_to_differ_as_it_says() {
    let square = json!({"from": ["P2"], "text": "2^3^2", "silico": "512", "freecad": "64",
        "spelled": "2 ^ (3 ^ 2)", "section": "2.2", "why": "groups right to left"});
    let one = row(square.clone());
    let how = |answers: [f64; 2]| against(&one, answers.map(|a| gives(a, NONE)).to_vec()).how;
    assert_eq!(how([64.0, 512.0]), [""; 0]);
    // FreeCAD come to agree is seen: the row, and the design, are out of date.
    let agreed = how([512.0, 512.0]);
    assert!(
        agreed.iter().any(|h| h.contains("which agree")),
        "{agreed:?}"
    );
    assert!(how([64.0, 64.0])[0].contains("in its own words"));
    // Another spelling than the harness gives a document's expressions.
    let mut other = square.clone();
    other["spelled"] = json!("2^(3^2)");
    let how = against(&row(other), vec![gives(64.0, NONE), gives(512.0, NONE)]).how;
    assert!(how[0].contains("in FreeCAD's words it's"), "{how:?}");
    // Said to have none, where the words agree.
    let mut none = square;
    none["spelled"] = json!(null);
    let how = against(&row(none), vec![gives(64.0, NONE), gives(512.0, NONE)]).how;
    assert!(how[0].contains("the row says none do"), "{how:?}");
    // An answer that's a platform's: this one's, and no other's.
    let cast = row(
        json!({"from": ["N6"], "text": "3000000000", "silico": "3000000000",
        "freecad": {"there": "1", "here": "2"}, "spelled": null, "section": "2.3", "why": "cast"}),
    );
    let on = |platform: &str| {
        let answers = evaluated(vec![gives(2.0, NONE)]);
        compare(&cast, &silico(&cast), &answers, platform).how
    };
    assert_eq!(on("here"), [""; 0]);
    assert!(on("there")[0].contains("is said to give 1.0"));
    assert!(on("elsewhere")[0].contains("no answer of FreeCAD's is given for elsewhere"));
}

#[test]
fn four_doubles_apart_pass_where_a_function_is_in_it_and_five_nowhere() {
    let up = |x: f64, n: u64| f64::from_bits(x.to_bits() + n);
    let exp = row(json!({"from": ["x"], "text": "exp(0)", "silico": "1"}));
    let at = |row: &Row, n: u64| {
        let answer = gives(up(1.0, n), NONE);
        against(row, vec![answer.clone(), answer])
    };
    let four = at(&exp, 4);
    assert_eq!((four.how.len(), four.apart), (0, Some(4)));
    assert_eq!(at(&exp, 5).how.len(), 3, "{:?}", at(&exp, 5));
    // The same through a parameter that has one, and not where none has.
    let read = |value: &str| {
        row(json!({"from": ["x"], "text": "a", "silico": "1",
            "parameters": [{"name": "a", "kind": "number", "value": value}]}))
    };
    assert_eq!(at(&read("=exp(0)"), 4).how, [""; 0]);
    assert!(!at(&read("=1"), 1).how.is_empty());
    assert!(
        !at(
            &row(json!({"from": ["x"], "text": "sqrt(1)", "silico": "1"})),
            1
        )
        .how
        .is_empty()
    );
    // A zero's sign is no difference; the doubles either side of zero are counted across it.
    let zero = row(json!({"from": ["x"], "text": "0 * 1", "silico": "0"}));
    let minus = vec![gives(-0.0, NONE), gives(-0.0, NONE)];
    assert_eq!(against(&zero, minus).how, [""; 0]);
    let sine = row(json!({"from": ["x"], "text": "sin(0 deg)", "silico": "0"}));
    let below = |n: u64| vec![gives(-f64::from_bits(n), NONE); 2];
    assert_eq!(against(&sine, below(4)).how, [""; 0]);
    assert!(!against(&sine, below(5)).how.is_empty());
}

#[test]
fn what_each_file_holds_for_an_expression_is_compared_too() {
    let printed = row(
        json!({"from": ["P7"], "text": "max(1,2)", "silico": "2", "freecad": "1.2",
        "spelled": "max(1; 2)", "section": "2.2", "why": "a comma separates",
        "printed": {"silico": "max(1, 2)", "freecad": "max(1.2)", "reads_back": "1.2"}}),
    );
    let with = |text: &str, back: f64| {
        let outcome = Outcome::Evaluated {
            answers: vec![gives(1.2, NONE), gives(2.0, NONE)],
            printed: Some(FreecadPrinted {
                text: text.to_owned(),
                reads_back: gives(back, NONE),
            }),
        };
        compare(&printed, &silico(&printed), &outcome, "x").how
    };
    assert_eq!(with("max(1.2)", 1.2), [""; 0]);
    assert!(with("max(1; 2)", 1.2)[0].contains("FreeCAD's file holds"));
    assert!(with("max(1.2)", 2.0)[0].contains("reads its own text back as 2.0"));
    let mut ours = printed.clone();
    ours.printed.as_mut().unwrap().silico = Some("max(1,2)".to_owned());
    let same = Outcome::Evaluated {
        answers: vec![gives(1.2, NONE), gives(2.0, NONE)],
        printed: Some(FreecadPrinted {
            text: "max(1.2)".to_owned(),
            reads_back: gives(1.2, NONE),
        }),
    };
    assert!(compare(&ours, &silico(&ours), &same, "x").how[0].contains("Silico writes"));
    let missing = evaluated(vec![gives(1.2, NONE), gives(2.0, NONE)]);
    assert!(
        !compare(&printed, &silico(&printed), &missing, "x")
            .how
            .is_empty()
    );
}

#[test]
fn a_report_counts_every_row_and_the_most_doubles_apart() {
    let rows = rows(
        &json!([
            {"from": ["x"], "text": "exp(0)", "silico": "1"},
            {"from": ["x"], "text": "exp(0) + 0", "silico": "1"},
            {"from": ["x"], "text": "1 2", "silico": {"refuses": "a"}, "freecad": {"refuses": "b"}},
            {"from": ["P2"], "text": "2^3^2", "silico": "512", "freecad": "64",
             "spelled": "2 ^ (3 ^ 2)", "section": "2.2", "why": "groups right to left"}
        ])
        .to_string(),
    )
    .unwrap();
    let near = f64::from_bits(1.0_f64.to_bits() + 3);
    let theirs = [
        evaluated(vec![gives(near, NONE); 2]),
        evaluated(vec![gives(1.0, NONE); 2]),
        evaluated(vec![Given::Refused("b".to_owned())]),
        evaluated(vec![gives(64.0, NONE), gives(512.0, NONE)]),
    ];
    let ours: Vec<_> = rows.iter().map(silico).collect();
    let found = report(&rows, &ours, &theirs, "x");
    assert_eq!((found.agree, found.both_refuse, found.rows()), (2, 1, 4));
    assert_eq!(found.differ, BTreeMap::from([("2.2".to_owned(), 1)]));
    assert_eq!(
        found.apart,
        BTreeMap::from([("^", [0, 0, 0]), ("exp", [3, 0, 3])])
    );
    // Silico's refusal of `1 2` isn't "a": reported, naming its row.
    assert_eq!(found.differences.len(), 1);
    assert!(found.differences[0].starts_with("the row \"1 2\" (x): Silico gives the refusal"));
    assert_eq!(
        found.to_string(),
        "4 expression rows: 2 agree, 1 are refused by both, and 1 differ by \
         docs/design/m7.0-parameters.md: 1 by section 2.2\n\
         the most doubles between Silico and FreeCAD: ^ 0, exp 3"
    );
}

#[test]
fn a_directory_with_no_rows_has_none_and_a_bad_file_is_an_error() {
    let temp = tempfile::tempdir().unwrap();
    assert_eq!(expressions::load(temp.path()), Ok(None));
    let dir = temp.path().join(expressions::DIR);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(expressions::CASES), "[{}]").unwrap();
    let said = expressions::load(temp.path()).unwrap_err();
    assert!(said.contains("cases.json") && said.contains("isn't a list of expression rows"));
}
