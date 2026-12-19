//! The expressions' determinism reference (section 9): a generated set of expressions,
//! every function across its domain, every unit, the precedence rows, and texts the
//! grammar's generator writes, each read and evaluated, and its canonical text (section 3.3)
//! and its value's bits, or, refused, its error's code (the words are the hand tests', so
//! rewording one never touches this file), written to
//! `tests/determinism/expression-reference.json`, which every checked platform must give
//! byte for byte (ARCHITECTURE.md, invariant 5; `cross_platform_determinism`).
//! The generator is integers alone, so its texts are the same everywhere.
//!
//! To write the reference again (after a deliberate change to the language, for review):
//! `SILICO_WRITE_EXPRESSION_REFERENCE=1 cargo nextest run -p silico-core --lib
//! expr::reference`.

use std::collections::BTreeMap;

use super::tests::{Rng, generated};
use super::*;

const REFERENCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/determinism/expression-reference.json"
);

/// A literal of 1 to `digits` significant digits, its last digit at 10^`low` to 10^`high`
/// at most, its plain decimal inside the language's bounds; negative when `signed` says.
fn literal(rng: &mut Rng, digits: u64, low: i64, high: i64, signed: bool) -> String {
    let count = 1 + rng.below(digits) as i64;
    let mut text = String::new();
    text.push(char::from(b'1' + rng.below(9) as u8));
    for _ in 1..count {
        text.push(char::from(b'0' + rng.below(10) as u8));
    }
    // The last digit's place: within [low, high], and the plain decimal within 32
    // characters (the first digit below 10^31, the last at or above 10^-30).
    let low = low.max(-30);
    let high = high.min(31 - count).max(low);
    let place = low + rng.below((high - low + 1) as u64) as i64;
    let sign = if signed && rng.below(2) == 0 { "-" } else { "" };
    format!("{sign}{text}e{place}")
}

/// The parameters the generated texts read.
fn scope() -> Vec<(&'static str, Quantity)> {
    vec![
        ("a", Quantity::number(2.5)),
        ("width", Quantity::length(40.0)),
        ("n_2", Quantity::number(-3.0)),
        ("_x", Quantity::angle(17.25)),
    ]
}

/// Every text of the set, by name.
fn corpus() -> Vec<(String, String)> {
    let mut texts = Vec::new();
    let mut rng = Rng(0x51_1c0e_4e55);
    let mut add = |name: String, text: String| texts.push((name, text));

    let precedence = [
        "-2^2",
        "2^3^2",
        "2^-1",
        "-2 * 3",
        "4 / 2 mm",
        "(pi / 3) rad",
        "max(3, 2) mm",
        "round(3 / 2) mm",
        "2^3 mm",
        "8 - 2 + width",
        "width + 8 - 2",
        "max(1, 2)",
        "sin (30 deg)",
        "width / 2 - 8",
        "(width - 8) / width",
        "sqrt(width^2 + 9)",
        "width - 2 * 4",
        "10 mm + 1 in",
        "10 mm + 5 deg",
        "sin(30)",
        "cos(pi / 3)",
        "sin(30 deg)",
        "sin(30 deg) * 10 mm",
        "1 / 0",
        "(-8)^(1 / 3)",
        "hypot(1e31, 1e31)",
        "(1e31)^10",
        "-(2 mm)^2",
        "2^64 + 1 - 2^64",
        "0.1 + 0.2",
        "1 rad",
        "(2 * pi) rad",
        "(3 / 8) in",
    ];
    for (i, text) in precedence.into_iter().enumerate() {
        add(format!("rows_{i:03}"), text.to_owned());
    }

    for unit in UnitWord::ALL {
        for i in 0..12 {
            let x = literal(&mut rng, 17, -12, 8, true);
            add(
                format!("unit_{}_{i:03}", unit.word()),
                format!("({x}) {}", unit.word()),
            );
        }
    }

    for function in Function::ALL {
        let name = function.name();
        for i in 0..40 {
            let text = match function {
                Function::Sin | Function::Cos | Function::Tan => {
                    let unit = if i % 4 == 3 { "rad" } else { "deg" };
                    let x = match i {
                        0 => "0".to_owned(),
                        1 => "30".to_owned(),
                        2 => "45".to_owned(),
                        4 => "90".to_owned(),
                        5 => "180".to_owned(),
                        6 => "360".to_owned(),
                        _ => literal(&mut rng, 17, -24, 7, true),
                    };
                    format!("{name}(({x}) {unit})")
                }
                Function::Asin | Function::Acos => {
                    let x = match i {
                        0 => "1".to_owned(),
                        1 => "-1".to_owned(),
                        2 => "0".to_owned(),
                        3 => "0.5".to_owned(),
                        _ => {
                            let sign = if rng.below(2) == 0 { "-" } else { "" };
                            let count = 1 + rng.below(17);
                            let digits: String = (0..count)
                                .map(|_| char::from(b'0' + rng.below(10) as u8))
                                .collect();
                            format!("{sign}0.{digits}")
                        }
                    };
                    format!("{name}({x})")
                }
                Function::Atan | Function::Exp => {
                    let high = if function == Function::Exp { 2 } else { 20 };
                    format!("{name}({})", literal(&mut rng, 17, -20, high, true))
                }
                Function::Ln | Function::Log10 => {
                    format!("{name}({})", literal(&mut rng, 17, -30, 31, false))
                }
                Function::Sqrt => format!(
                    "{name}({} mm * {} mm)",
                    literal(&mut rng, 17, -15, 15, false),
                    literal(&mut rng, 17, -15, 15, false)
                ),
                Function::Atan2 | Function::Hypot => format!(
                    "{name}({} mm, {} mm)",
                    literal(&mut rng, 17, -20, 20, true),
                    literal(&mut rng, 17, -20, 20, true)
                ),
                Function::Pow => {
                    if i % 2 == 0 {
                        format!(
                            "pow({}, {})",
                            literal(&mut rng, 17, -18, 3, false),
                            literal(&mut rng, 17, -16, 1, true)
                        )
                    } else {
                        format!(
                            "pow(-{}, {})",
                            literal(&mut rng, 17, -18, 3, false),
                            rng.below(61) as i64 - 30
                        )
                    }
                }
                Function::Min | Function::Max => format!(
                    "{name}({} deg, {} deg, {})",
                    literal(&mut rng, 17, -20, 20, true),
                    literal(&mut rng, 17, -20, 20, true),
                    literal(&mut rng, 17, -20, 20, true)
                ),
                Function::Floor | Function::Ceil | Function::Round | Function::Abs => {
                    let x = if i < 8 {
                        format!("{}.5", i as i64 - 4)
                    } else {
                        literal(&mut rng, 17, -17, 14, true)
                    };
                    format!("{name}(({x}) mm)")
                }
            };
            add(format!("fn_{name}_{i:03}"), text);
        }
    }

    for i in 0..1000 {
        let budget = 1 + rng.below(20) as u32;
        add(format!("gen_{i:04}"), generated(&mut rng, budget));
    }
    texts
}

/// A JSON string.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

/// Every expression of the set reads to the reference's canonical text and evaluates to its
/// bits, or is refused with its code, on this platform; and the set covers what it claims.
#[test]
fn generated_expressions_evaluate_to_the_references_bits() {
    let scope = scope();
    let mut lines = BTreeMap::new();
    let (mut valued, mut refused) = (0, 0);
    for (name, text) in corpus() {
        let source = format!("={text}");
        let read = Expression::parse(&source);
        // The canonical text of every text that reads, so the spelling a save writes is held
        // byte for byte too.
        let canonical = match &read {
            Ok(read) => format!(", \"canonical\": {}", quoted(read.canonical())),
            Err(_) => String::new(),
        };
        let line = match read.and_then(|e| e.evaluate(&scope[..])) {
            Ok(value) => {
                valued += 1;
                format!(
                    "  {}: {{\"text\": {}{canonical}, \"value\": \"{:016x}\", \"unit\": {}}}",
                    quoted(&name),
                    quoted(&source),
                    value.value.to_bits(),
                    quoted(&value.unit.symbol())
                )
            }
            Err(error) => {
                refused += 1;
                format!(
                    "  {}: {{\"text\": {}{canonical}, \"refused\": {}}}",
                    quoted(&name),
                    quoted(&source),
                    quoted(error.code().as_str())
                )
            }
        };
        lines.insert(name, line);
    }
    let text = format!(
        "{{\n{}\n}}\n",
        lines.values().cloned().collect::<Vec<_>>().join(",\n")
    );
    if std::env::var_os("SILICO_WRITE_EXPRESSION_REFERENCE").is_some() {
        std::fs::write(REFERENCE, &text).unwrap();
        return;
    }
    assert!(
        valued > 1100 && refused > 300,
        "{valued} valued, {refused} refused"
    );

    let reference = std::fs::read_to_string(REFERENCE).unwrap();
    if reference != text {
        let want: Vec<&str> = reference.lines().collect();
        let got: Vec<&str> = text.lines().collect();
        let differing =
            want.iter().zip(&got).filter(|(w, g)| w != g).count() + want.len().abs_diff(got.len());
        let first: Vec<String> = want
            .iter()
            .zip(&got)
            .filter(|(w, g)| w != g)
            .take(5)
            .map(|(w, g)| format!("reference {w}\n     this {g}"))
            .collect();
        panic!(
            "{differing} of {} lines differ from {REFERENCE} (first 5):\n{}",
            want.len(),
            first.join("\n")
        );
    }
}
