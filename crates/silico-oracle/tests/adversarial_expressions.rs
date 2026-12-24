//! break-it on the expression oracle (M7.7; docs/ports/expressions.md, section 8): generated
//! expressions, nested, of functions, and of operators with no parentheses, each evaluated by
//! Silico and, in FreeCAD's words, by FreeCAD 1.1.3's engine, which has to give the same
//! double; random texts, which the core and the harness's own reader read alike; and hostile
//! rows and documents handed to the harness, each refused naming what's wrong with it, or
//! seen as a difference.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/random.rs"]
mod random;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use random::Random;
use serde_json::{Value as Json, json};
use silico_core::expr::{Expression, Unit};
use silico_oracle::expressions::translate::{is_approximate, translate};
use silico_oracle::expressions::{self, Answer, Outcome, Row, SERIES_ULPS, rows, silico};
use silico_oracle::parametric;

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

/// `text`, a space or two or none before it.
fn spaced(random: &mut Random, text: &str) -> String {
    let space = random.pick(&["", " ", "  "]);
    format!("{space}{text}")
}

/// Numbers small enough that no whole number passes 2^53 in a text this deep, where FreeCAD's
/// are exact and Silico's doubles (N7).
const NUMBERS: [&str; 16] = [
    "1", "2", "3", "7", "10", "12", "0.5", ".25", "2.5", "1.75", "0.1", "3.", "1e1", "25e-1",
    "0.001", "11.3",
];

/// A parameter, or a number written out, of `unit`.
fn leaf(random: &mut Random, unit: Unit) -> String {
    let words: &[&str] = match unit {
        Unit::LENGTH if random.below(3) == 0 => return "width".to_owned(),
        Unit::ANGLE if random.below(3) == 0 => return "tilt".to_owned(),
        Unit::LENGTH => &["mm", "cm", "m", "in", "ft"],
        Unit::ANGLE => &["deg", "rad"],
        _ => {
            let numbers = ["n", "pi", "3", "2", "0.5", "7", "1.75", "12", ".25"];
            return random.pick(&numbers).to_owned();
        }
    };
    let (word, number) = (random.pick(words), random.pick(&NUMBERS));
    format!("{number}{}", spaced(random, word))
}

/// An expression whose result is of `unit`, `depth` operators deep at most, of operations IEEE
/// 754 rounds alone (section 6), so both programs give one double.
fn exact(random: &mut Random, unit: Unit, depth: usize) -> String {
    if depth == 0 {
        return leaf(random, unit);
    }
    let one = |random: &mut Random| exact(random, unit, depth - 1);
    let bare = |random: &mut Random| random.pick(&NUMBERS).to_owned();
    match random.below(14) {
        0 => leaf(random, unit),
        1..=3 => {
            let sign = random.pick(&["+", "-"]);
            let (left, right) = (one(random), one(random));
            let right = spaced(random, &format!("({right})"));
            format!("{left}{}{right}", spaced(random, sign))
        }
        4 => {
            // Decision 1: a bare literal beside a length or an angle, on either side.
            let (part, number) = (one(random), bare(random));
            let sign = random.pick(&["+", "-"]);
            if random.below(2) == 0 {
                format!("({part}) {sign}{}", spaced(random, &number))
            } else {
                format!("{number}{} ({part})", spaced(random, sign))
            }
        }
        5 | 6 => {
            let number = exact(random, Unit::NONE, depth - 1);
            let part = one(random);
            match random.below(3) {
                0 => format!("({number}) *{}", spaced(random, &format!("({part})"))),
                1 => format!("({part})*({number})"),
                _ => format!("({part}) /{}", spaced(random, &format!("({number})"))),
            }
        }
        7 => {
            let part = format!("({})", one(random));
            format!("-{}", spaced(random, &part))
        }
        8 => {
            let name = random.pick(&["abs", "floor", "ceil", "round"]);
            format!("{name}({})", one(random))
        }
        9 | 10 => {
            let name = random.pick(&["min", "max"]);
            let (part, number, other) = (one(random), bare(random), one(random));
            let mut list = [part, number, other];
            list.rotate_left(random.below(3));
            format!("{name}({})", list.join(random.pick(&[",", ", ", " , "])))
        }
        11 => {
            // sqrt of a square of its unit: an area for a length.
            let part = one(random);
            let square = format!("sqrt(({part}) * ({part}))");
            if unit == Unit::ANGLE { part } else { square }
        }
        12 if unit != Unit::NONE => {
            let number = exact(random, Unit::NONE, depth - 1);
            let word = if unit == Unit::LENGTH {
                random.pick(&["mm", "cm", "in", "ft"])
            } else {
                random.pick(&["deg", "rad"])
            };
            format!("({number}){}", spaced(random, word))
        }
        12 => {
            let (left, right) = (
                exact(random, Unit::LENGTH, depth - 1),
                exact(random, Unit::LENGTH, depth - 1),
            );
            format!("({left}) / ({right})")
        }
        _ => format!("({})", one(random)),
    }
}

/// One operation no IEEE rule rounds, of exact parts: within [`SERIES_ULPS`] in both.
fn one_series(random: &mut Random) -> String {
    let small = exact(random, Unit::NONE, 2);
    let length = exact(random, Unit::LENGTH, 2);
    let angle = exact(random, Unit::ANGLE, 2);
    match random.below(12) {
        0 => format!("sin({angle})"),
        1 => format!("cos({angle})"),
        2 => format!("tan({angle})"),
        3 => format!("asin(({small}) / 40)"),
        4 => format!("acos(({small}) / 40)"),
        5 => format!("atan({small})"),
        6 => format!("atan2({length}, {})", exact(random, Unit::LENGTH, 2)),
        7 => format!("exp(({small}) / 10)"),
        8 => format!("ln(abs({small}))"),
        9 => format!("log10(abs({small}))"),
        10 => format!("hypot({length}, {})", random.pick(&NUMBERS)),
        _ => {
            let by = random.pick(&["2", "3", "-1", "-2", "0"]);
            if random.below(2) == 0 {
                format!("pow({length}, {by})")
            } else {
                format!("({small}) ^{}", spaced(random, by))
            }
        }
    }
}

/// Operands and the operators between them, with no parentheses: how they group is the
/// grammar's to say.
#[derive(Default)]
struct Chain {
    text: String,
    /// Each operand's operator before it (a space for the first), and whether a minus is on it.
    operands: Vec<(char, bool)>,
}

impl Chain {
    fn push(&mut self, random: &mut Random, before: char, operand: &str) {
        let minus = random.below(3) == 0;
        self.push_signed(random, before, minus, operand);
    }

    fn push_signed(&mut self, random: &mut Random, before: char, minus: bool, operand: &str) {
        if before != ' ' {
            self.text.push_str(&spaced(random, &before.to_string()));
            self.text.push_str(&spaced(random, ""));
        }
        self.text.push_str(if minus { "-" } else { "" });
        self.text.push_str(operand);
        self.operands.push((before, minus));
    }

    /// Up to three terms of up to three factors, its result of `unit`. A power is of 2, so
    /// it's exact, and small, so no whole number passes 2^53.
    fn new(random: &mut Random, unit: Unit) -> Chain {
        let mut chain = Chain::default();
        let terms = 1 + random.below(3);
        // A bare literal may come first only where a length or an angle is next to it.
        let bare_first = terms == 2 && random.below(4) == 0;
        for term in 0..terms {
            let sign = match term {
                0 => ' ',
                _ => ['+', '-'][random.below(2)],
            };
            let bare = match term {
                0 => bare_first,
                _ => !bare_first && random.below(4) == 0,
            };
            if unit != Unit::NONE && bare {
                let number = random.pick(&NUMBERS);
                chain.push(random, sign, number);
                continue;
            }
            let factors = 1 + random.below(3);
            // The factor of the unit, which nothing divides by.
            let of_unit = (unit != Unit::NONE).then(|| random.below(factors));
            for factor in 0..factors {
                let before = match factor {
                    0 => sign,
                    _ if of_unit == Some(factor) => '*',
                    _ => ['*', '/'][random.below(2)],
                };
                if of_unit == Some(factor) {
                    let operand = leaf(random, unit);
                    chain.push(random, before, &operand);
                } else if random.below(2) == 0 {
                    let operand = leaf(random, Unit::NONE);
                    chain.push(random, before, &operand);
                } else {
                    chain.push(random, before, "2");
                    let by = random.pick(&["1", "2", "3"]);
                    chain.push(random, '^', by);
                    if random.below(2) == 0 {
                        let by = random.pick(&["1", "2"]);
                        chain.push_signed(random, '^', false, by);
                    }
                }
            }
        }
        chain
    }
}

/// The parameters every generated row reads: a length, an angle, and a number.
fn scope() -> Vec<Json> {
    vec![
        json!({"name": "width", "kind": "length", "value": 40}),
        json!({"name": "tilt", "kind": "angle", "value": "=30 deg"}),
        json!({"name": "n", "kind": "number", "value": 3}),
    ]
}

fn row(text: &str, silico: Answer) -> Row {
    Row {
        from: vec!["generated".to_owned()],
        parameters: scope(),
        text: text.to_owned(),
        into: None,
        silico,
        freecad: None,
        spelled: None,
        spelled_gives: None,
        section: None,
        why: None,
        printed: None,
    }
}

#[test]
fn generated_expressions_give_one_double_in_silico_and_in_freecads_words_by_the_oracle() {
    // A disagreement M7.0 doesn't list, in a combination no row has, shows here. FreeCAD is
    // asked each text in its own words (`translate`), so a chosen difference of spelling
    // isn't one of value. What Silico refuses is left out, for the two reasons there are.
    let units = [Unit::NONE, Unit::LENGTH, Unit::ANGLE];
    let mut random = Random(20_261_224);
    let mut texts: Vec<String> = Vec::new();
    for i in 0..700 {
        let depth = 1 + random.below(3);
        texts.push(exact(&mut random, units[i % 3], depth));
    }
    texts.extend((0..500).map(|_| one_series(&mut random)));
    // Each operator on both sides of an operand, a minus on it or not, so a core that groups
    // any two otherwise gives another value.
    let mut around = BTreeSet::new();
    for i in 0..600 {
        let chain = Chain::new(&mut random, units[i % 3]);
        for pair in chain.operands.windows(2) {
            around.insert((pair[0].0, pair[0].1, pair[1].0));
        }
        texts.push(chain.text);
    }
    let every: BTreeSet<(char, bool, char)> = " +-*/^"
        .chars()
        .flat_map(|before| [(before, false), (before, true)])
        .flat_map(|(before, minus)| "+-*/^".chars().map(move |after| (before, minus, after)))
        .collect();
    assert_eq!(around, every);
    texts.sort();
    texts.dedup();
    let mut asked = Vec::new();
    let mut refused = BTreeMap::new();
    for text in &texts {
        match silico(&row(text, Answer::Truth(true))) {
            (Answer::Gives(amount), _) => asked.push(row(text, Answer::Gives(amount))),
            (answer, _) => {
                refused.insert(text, answer);
            }
        }
    }
    assert!(asked.len() > 1_600, "{} asked: {refused:#?}", asked.len());
    assert!(
        refused
            .values()
            .all(|answer| matches!(answer, Answer::Refuses(why)
            if why.contains(" divides by 0 at column ") || why.ends_with(", outside its domain"))),
        "{refused:#?}"
    );
    let outcomes = expressions::freecad(&asked).unwrap();
    let mut wrong = Vec::new();
    for (row, outcome) in asked.iter().zip(outcomes) {
        let Answer::Gives(ours) = row.silico else {
            unreachable!("only rows with a value are asked")
        };
        let ulps = if is_approximate(&row.text, &BTreeMap::new()) {
            SERIES_ULPS
        } else {
            0
        };
        let theirs = match &outcome {
            Outcome::Evaluated { answers, .. } => match answers.get(1) {
                Some(given) => given.answer().unwrap(),
                None => Answer::Refuses("the harness has no words for it".to_owned()),
            },
            other => Answer::Refuses(format!("{other:?}")),
        };
        let agree = matches!(theirs, Answer::Gives(theirs)
            if ours.apart(&theirs).is_some_and(|apart| apart <= ulps));
        if !agree {
            wrong.push(format!("{:?}: Silico {ours}, FreeCAD {theirs}", row.text));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        asked.len(),
        wrong.join("\n")
    );
}

#[test]
fn the_core_and_the_harness_read_the_same_texts_whatever_they_are() {
    // Two readers of one grammar, sharing no code. A random text one reads and the other
    // doesn't, for another reason than these, is one of them wrong.
    let units = BTreeMap::from([
        ("width".to_owned(), Unit::LENGTH),
        ("tilt".to_owned(), Unit::ANGLE),
        ("n".to_owned(), Unit::NONE),
    ]);
    // Why the core refuses what the harness, which is given only what the core reads, takes.
    let stricter = [
        // Section 2.2: `5 mm^2`.
        "reads two ways",
        // Section 2.4: a function's count of arguments.
        " argument, and has ",
        " arguments, and has ",
        // Section 2.1: a number's bounds.
        "significant digits a number may have",
        "characters a number may be",
    ];
    let known = [
        // A name the scope hasn't, which reads and then isn't found.
        "no parameter is named",
        // A power whose exponent isn't written out, which only its value can tell.
        "raised to something other than a whole number",
        "past 32 bits",
        "32-bit integer",
    ];
    let pieces = [
        "1",
        "2.5",
        ".5",
        "3.",
        "1e2",
        "1e",
        "3000000000",
        "mm",
        "in",
        "deg",
        "rad",
        "width",
        "tilt",
        "n",
        "x",
        "e",
        "pi",
        "sin",
        "sqrt",
        "max",
        "min",
        "pow",
        "log",
        "mod",
        "(",
        ")",
        "(",
        ")",
        ",",
        "+",
        "-",
        "*",
        "/",
        "^",
        "-",
        " ",
        " ",
        "%",
        ";",
        "=",
        "é",
        "\u{2212}",
        "?",
        "\"",
        "\t",
        "..",
    ];
    let mut random = Random(7);
    let (mut read, mut wrong) = (0, Vec::new());
    for i in 0..60_000 {
        // Pieces in any order, or an expression with up to two characters taken out or pieces
        // put in.
        let text: String = if i % 2 == 0 {
            let length = 1 + random.below(9);
            (0..length).map(|_| random.pick(&pieces)).collect()
        } else {
            let unit = [Unit::NONE, Unit::LENGTH, Unit::ANGLE][random.below(3)];
            let mut text = match random.below(2) {
                0 => exact(&mut random, unit, 2),
                _ => Chain::new(&mut random, unit).text,
            };
            for _ in 0..random.below(3) {
                let at = random.below(text.chars().count() + 1);
                let (before, after): (String, String) = (
                    text.chars().take(at).collect(),
                    text.chars().skip(at).collect(),
                );
                text = if random.below(2) == 0 {
                    before + after.get(1..).unwrap_or("")
                } else {
                    before + random.pick(&pieces) + &after
                };
            }
            text
        };
        let ours = translate(&text, &units, &str::to_owned);
        let core = match Expression::parse(&format!("={text}")) {
            Ok(core) => core,
            Err(why) => {
                let why = why.message();
                if ours.is_ok() && !stricter.iter().any(|s| why.contains(s)) {
                    wrong.push(format!("{text:?}: {why}"));
                }
                continue;
            }
        };
        read += 1;
        if let Err(why) = &ours
            && !known.iter().any(|k| why.contains(k))
        {
            wrong.push(format!("{text:?}: {why}"));
        }
        // Its canonical text means the same, so FreeCAD has words for both or neither.
        let canonical = core.canonical().trim_start_matches('=').to_owned();
        let again = translate(&canonical, &units, &str::to_owned);
        if ours.is_ok() != again.is_ok() {
            wrong.push(format!("{text:?} {ours:?}, and {canonical:?} {again:?}"));
        }
    }
    assert!(read > 10_000, "only {read} read");
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_file_of_rows_that_isnt_one_is_refused_and_a_row_of_nonsense_names_itself() {
    let nested = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let good = r#""from": ["x"], "text": "1""#;
    let files = [
        String::new(),
        "null".to_owned(),
        "{}".to_owned(),
        "[1]".to_owned(),
        "[{".to_owned(),
        nested,
        format!("[{{{good}, \"silico\": null}}]"),
        format!("[{{{good}, \"silico\": 1}}]"),
        format!("[{{{good}, \"silico\": \"\"}}]"),
        format!("[{{{good}, \"silico\": \" 1\"}}]"),
        format!("[{{{good}, \"silico\": \"1 \"}}]"),
        format!("[{{{good}, \"silico\": \"1  mm\"}}]"),
        format!("[{{{good}, \"silico\": \"1 deg mm\"}}]"),
        format!("[{{{good}, \"silico\": \"1 mm^99999999999\"}}]"),
        format!("[{{{good}, \"silico\": \"1 mm^0\"}}]"),
        format!("[{{{good}, \"silico\": {{\"refuses\": 5}}}}]"),
        format!("[{{{good}, \"silico\": {{\"gives_a\": \"complex\"}}}}]"),
        format!("[{{{good}, \"silico\": \"1\", \"text\": \"2\"}}]"),
        format!("[{{{good}, \"silico\": \"1\", \"into\": \"area\"}}]"),
        format!("[{{{good}, \"silico\": \"1\", \"freecad\": {{}}}}]"),
        format!("[{{{good}, \"silico\": \"1\", \"parameters\": [1e999]}}]"),
    ];
    for file in &files {
        let said = rows(file).unwrap_err();
        assert!(!said.is_empty(), "{file}");
    }
    // Parameters that are none: Silico's gate refuses the document, and FreeCAD's side names
    // the row's parameter rather than sending it something else.
    for parameters in [
        json!([5]),
        json!([{"name": "a", "kind": "length"}]),
        json!([{"name": "a", "kind": "area", "value": 1}]),
        json!([{"name": "a", "kind": "length", "value": "5 mm"}]),
        json!([{"name": "a", "kind": "length", "value": null}]),
        json!([{"kind": "length", "value": 1}]),
    ] {
        let mut one = row("1", Answer::Refuses("x".to_owned()));
        one.parameters = parameters.as_array().unwrap().clone();
        assert!(matches!(silico(&one).0, Answer::Refuses(_)), "{parameters}");
        let said = expressions::freecad(&[one]).unwrap_err();
        assert!(said.starts_with("the parameter "), "{said}");
    }
}

/// A 20 x 10 x 5 box less a 4 x 4 pocket 2 deep, `edit` made to it, in `file` in a directory
/// of its own.
fn pocketed(edit: impl FnOnce(&mut Json)) -> Result<Vec<parametric::Model>, String> {
    let point = |id: &str, x: i32, y: i32| json!({"id": id, "x": x, "y": y, "construction": false});
    let line = |id: &str, from: &str, to: &str| json!({"id": id, "from": from, "to": to, "construction": false});
    let mut document = json!({
        "silico": 1,
        "units": {"length": "mm", "resolution": "1nm"},
        "naming": 11,
        "parameters": [{"name": "deep", "kind": "length", "value": 2}],
        "features": [
            {"id": "b0000001", "type": "box", "v": 1, "name": "Block", "position": [0, 0, -5],
             "length": 20, "width": 10, "height": 5},
            {"id": "s0000001", "type": "sketch", "v": 1, "name": "Profile", "plane": "xy",
             "points": [point("p0000001", 2, 2), point("p0000002", 6, 2),
                        point("p0000003", 6, 6), point("p0000004", 2, 6)],
             "lines": [line("n0000001", "p0000001", "p0000002"),
                       line("n0000002", "p0000002", "p0000003"),
                       line("n0000003", "p0000003", "p0000004"),
                       line("n0000004", "p0000004", "p0000001")],
             "circles": [], "arcs": [], "constraints": []},
            {"id": "k0000001", "type": "pocket", "v": 1, "name": "hostile", "sketch": "s0000001",
             "base": "b0000001",
             "extent": {"type": "one_side", "length": "=deep", "reversed": false},
             "note": "Expected: volume 968."}
        ]
    });
    edit(&mut document);
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("expressions.silico"), document.to_string()).unwrap();
    parametric::load(temp.path())
}

/// Why the harness can't send `model`'s case to FreeCAD.
fn unsent(model: &parametric::Model) -> String {
    let rebuilt = silico_oracle::features::rebuilt(&model.cases).unwrap();
    parametric::jobs(model, &rebuilt).unwrap_err()
}

#[test]
fn a_field_the_harness_cant_drive_is_refused_by_name_and_never_left_a_number() {
    let sound = pocketed(|_| {}).unwrap();
    let differ = parametric::run(&sound[0]).unwrap();
    assert!(differ.is_empty(), "{}", differ[0]);
    // A primitive's, which FreeCAD's side builds as one shape.
    let of_box = pocketed(|d| d["features"][0]["length"] = json!("=deep * 10")).unwrap();
    let said = unsent(&of_box[0]);
    assert!(
        said.contains("b0000001's length is an expression, which the harness can't give"),
        "{said}"
    );
    // A construction plane's distance, whose attachment is written by hand in its note: sent
    // as a number, FreeCAD's plane would stay where it is whatever the parameter.
    let of_plane = pocketed(|d| {
        d["features"][0]["position"] = json!([0, 0, -3]);
        d["features"][1]["plane"] = json!({"feature": "w0000001", "x": "+x", "reversed": false});
        d["features"][1]["note"] =
            json!("FreeCAD: offset 0 0 0; axis 0 0 1; angle 0; reversed false.");
        // The box less the pocket, its centre at (4, 4, 1).
        d["features"][2]["note"] =
            json!("Expected: volume 968; center 10.1983471074 5.03305785124 -0.549586776859.");
        d["features"].as_array_mut().unwrap().insert(
            1,
            json!({"id": "w0000001", "type": "plane", "v": 1, "name": "Datum",
                "method": {"type": "offset", "from": "xy", "distance": "=deep"},
                "reversed": false,
                "note": "FreeCAD: offset 0 0 2; axis 0 0 1; angle 0; reversed false."}),
        );
    })
    .unwrap();
    let said = unsent(&of_plane[0]);
    assert!(
        said.contains("w0000001's method.distance is an expression, which the harness can't give"),
        "{said}"
    );
}

#[test]
fn a_sketch_with_an_end_tangent_and_an_expression_is_refused_naming_why() {
    // FreeCAD locks a tangency's sense from where the curves are when it's added, and the
    // harness moves a driven sketch first.
    let model = pocketed(|d| {
        let sketch = &mut d["features"][1];
        // The profile's top side a half turn from (6, 6) to (2, 6) about (4, 6), tangent to
        // both sides.
        sketch["lines"].as_array_mut().unwrap().remove(2);
        sketch["points"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "p0000005", "x": 4, "y": 6, "construction": false}));
        sketch["arcs"] = json!([{"id": "a0000001", "center": "p0000005", "start": "p0000003",
            "end": "p0000004", "construction": false}]);
        sketch["constraints"] = json!([
            {"id": "c0000001", "type": "tangent_at", "a": "n0000002", "b": "a0000001",
             "at": "p0000003", "direction": "same"},
            {"id": "c0000002", "type": "length", "line": "n0000001", "value": "=deep * 2",
             "driving": true}
        ]);
    });
    let said = match model {
        Ok(model) => unsent(&model[0]),
        Err(why) => why,
    };
    assert!(
        said.contains("s0000001: it has a tangency at an end"),
        "{said}"
    );
}

#[test]
fn a_field_off_the_nanometre_is_a_difference_not_agreement_by_the_oracle() {
    // Silico rounds a field once, to a nanometre (M7.0, section 2.7); FreeCAD holds the
    // double. So a pocket of a third of an inch isn't one solid in both, by 3.3e-7 mm, and
    // the oracle's tolerance says so: a document's fields have to come out whole.
    let model = pocketed(|d| {
        d["features"][0]["height"] = json!(10);
        d["features"][0]["position"] = json!([0, 0, -10]);
        d["features"][2]["extent"]["length"] = json!("=1 in / 3");
        d["features"][2]["note"] = json!("Expected: volume 1864.533328.");
    })
    .unwrap();
    let found = parametric::run(&model[0]).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].how.iter().any(|h| h.contains("volume")),
        "{}",
        found[0]
    );
}

#[test]
fn a_model_missing_or_unreadable_is_said_not_skipped() {
    // Every document of MODELS is there (parametric_oracle.rs); a directory in one's place is
    // an error, not a document with no cases.
    assert!(Path::new(CASES).join(parametric::MODELS[0]).is_file());
    let temp = tempfile::tempdir().unwrap();
    std::fs::create_dir(temp.path().join(parametric::MODELS[1])).unwrap();
    let said = parametric::load(temp.path()).unwrap_err();
    assert!(said.contains(parametric::MODELS[1]), "{said}");
    std::fs::create_dir_all(temp.path().join(expressions::DIR).join(expressions::CASES)).unwrap();
    assert!(expressions::load(temp.path()).is_err());
}
