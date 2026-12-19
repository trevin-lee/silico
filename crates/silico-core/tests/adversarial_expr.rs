//! Hostile input for the expression language (M7.1, `silico_core::expr`;
//! docs/design/m7.0-parameters.md, sections 2, 3.3, 4.1, and 4.3): depth and bytes at and
//! past their limits, every unit and the bare-literal rule's edges, literals at their digit
//! and plain-decimal bounds, non-finite and signed-zero values, characters outside the
//! language at their columns, reserved words in every case, arity, the canonical round trip
//! over generated text, a field's rounding at the i64 bounds and on ties, the unknown-name
//! candidates, a refusal's column, the stack, and determinism. Expected values are by hand
//! or the design's formulas.

use std::f64::consts::PI;

use proptest::prelude::*;
use silico_core::expr::{Expression, Field, MAX_BYTES, MAX_DEPTH, Quantity, Settled, Unit};
use silico_core::expr::{UnitWord, is_reserved};
use silico_core::{Error, ErrorCode};

/// A text quoted as a refusal quotes it: in double quotes, a control or invisible character
/// escaped (`command::quoted`).
fn q(text: &str) -> String {
    silico_core::command::quoted(text)
}

/// A character as a refusal names it: by its code point alone where a quote escapes it
/// (Fable, 2026-12-17), drawn and by its code point otherwise.
fn named(c: char) -> String {
    let hex = u32::from(c);
    if c != '"' && c != '\\' && q(&c.to_string()) != format!("\"{c}\"") {
        format!("the character U+{hex:04X}")
    } else {
        format!("{c} (U+{hex:04X})")
    }
}

const NONE: &[(&str, Quantity)] = &[];
const MM: Unit = Unit::LENGTH;
const DEG: Unit = Unit::ANGLE;
const NO: Unit = Unit::NONE;

/// `width` a length of 40, `n` a number of 3, `theta` an angle of 30.
fn scope() -> Vec<(&'static str, Quantity)> {
    vec![
        ("width", Quantity::length(40.0)),
        ("n", Quantity::number(3.0)),
        ("theta", Quantity::angle(30.0)),
    ]
}

fn read(source: &str) -> Expression {
    Expression::parse(source).unwrap_or_else(|e| panic!("{source:?}: {}", e.message()))
}

fn unread(source: &str) -> Error {
    match Expression::parse(source) {
        Ok(e) => panic!("{source:?} read, as {:?}", e.canonical()),
        Err(error) => {
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{source:?}");
            error
        }
    }
}

fn value(source: &str) -> Quantity {
    read(source)
        .evaluate(&scope()[..])
        .unwrap_or_else(|e| panic!("{source:?}: {}", e.message()))
}

/// `source`'s value is `expected` bit for bit, with `unit`.
fn is(source: &str, expected: f64, unit: Unit) {
    let got = value(source);
    assert_eq!(
        (got.value.to_bits(), got.unit),
        (expected.to_bits(), unit),
        "{source}: {got:?}, not {expected:?}"
    );
}

fn refused(source: &str) -> Error {
    match read(source).evaluate(&scope()[..]) {
        Ok(q) => panic!("{source:?} has the value {q:?}"),
        Err(error) => error,
    }
}

fn settled(source: &str, kind: Field) -> Result<Settled, Error> {
    read(source).settle(&scope()[..], kind, "x")
}

// ------------------------------------------------------------------ numbers

// Section 2.1 writes a number `digits [ "." [ digits ] ] [ exponent ]` or `"." digits
// [ exponent ]`, so a point with no digit either side is no number whatever follows it: `.e5`
// is refused, never read as a literal with no digits (it was once read as 0).
#[test]
fn a_point_followed_by_an_exponent_with_no_digits_is_no_number() {
    for (source, column) in [("=.e5", 1), ("=.E+5", 1), ("=.e-3 mm", 1), ("=1 + .e1", 5)] {
        let message = match Expression::parse(source) {
            Ok(e) => panic!("{source:?} read as the number {:?}", e.canonical()),
            Err(error) => error.message().to_owned(),
        };
        assert!(
            message.contains(&format!("at column {column}")),
            "{source:?}: {message}"
        );
    }
}

/// 17 significant digits read and 18 don't, wherever the point and the zeros are; a plain
/// decimal of 32 characters reads and of 33 doesn't, in each of its three shapes.
#[test]
fn literals_at_their_digit_and_plain_decimal_bounds() {
    let zeros = |n: usize| "0".repeat(n);
    for (source, canonical) in [
        (
            "=12345678901234567".to_owned(),
            "=12345678901234567".to_owned(),
        ),
        (
            "=1.2345678901234567".to_owned(),
            "=1.2345678901234567".to_owned(),
        ),
        (
            format!("=1{}1{}", zeros(15), zeros(4)),
            format!("=1{}1{}", zeros(15), zeros(4)),
        ),
        // 32 characters: an integer of 17 digits and 15 zeros; 0. and 13 zeros and 17 digits.
        (
            "=12345678901234567e15".to_owned(),
            format!("=12345678901234567{}", zeros(15)),
        ),
        (
            "=1.2345678901234567e-14".to_owned(),
            format!("=0.{}12345678901234567", zeros(13)),
        ),
        (
            "=99999999999999999e15".to_owned(),
            format!("=99999999999999999{}", zeros(15)),
        ),
        // Leading and trailing zeros are no digits, and the exponent's zeros nothing.
        (format!("={}1", zeros(38)), "=1".to_owned()),
        (format!("=1.{}", zeros(36)), "=1".to_owned()),
        (format!("=1e{}31", zeros(30)), format!("=1{}", zeros(31))),
        ("=0e99999999999999999999999999".to_owned(), "=0".to_owned()),
        ("=0.000e-99999999999999".to_owned(), "=0".to_owned()),
        ("=00.".to_owned(), "=0".to_owned()),
        ("=1.e1".to_owned(), "=10".to_owned()),
    ] {
        let e = read(&source);
        assert_eq!(e.canonical(), canonical, "{source}");
        assert!(e.canonical().len() - 1 <= 32, "{source}");
        let v = e.evaluate(NONE).unwrap().value;
        assert!(v.is_finite(), "{source}");
    }
    is("=12345678901234567e15", 1.2345678901234567e31, NO);
    is("=1.2345678901234567e-14", 1.2345678901234567e-14, NO);

    for source in [
        "=123456789012345678",
        "=1.23456789012345678",
        "=1000000000000000100001",
        "=0.000000000000000000000000000000001234567890123456789",
    ] {
        let message = unread(source).message().to_owned();
        assert!(
            message.contains("more than the 17 significant digits"),
            "{source}: {message}"
        );
    }
    for source in [
        format!("=12345678901234567{}", zeros(16)),
        "=12345678901234567e16".to_owned(),
        format!("=0.{}12345678901234567", zeros(14)),
        "=1.2345678901234567e-15".to_owned(),
        "=1e-1048577".to_owned(),
        "=1e1048577".to_owned(),
        format!("=1e{}", "9".repeat(990)),
    ] {
        let message = unread(&source).message().to_owned();
        assert!(
            message.contains("whose plain decimal is longer than the 32 characters"),
            "{source}: {message}"
        );
    }
}

/// Every result that isn't finite is refused at the operation that makes it, named by its
/// column; finite results right at the edge, and underflow to subnormals and to zero, are
/// values.
#[test]
fn overflow_is_refused_at_its_operation_and_underflow_is_a_value() {
    is("=2^1023", libm::pow(2.0, 1023.0), NO);
    is("=exp(709.78)", libm::exp(709.78), NO);
    is(
        "=(2^1023 / 10) cm",
        (libm::pow(2.0, 1023.0) / 10.0) * 10.0,
        MM,
    );
    for (source, column) in [
        ("=2^1024", 2),
        ("=2^1023 * 2", 8),
        ("=2^1023 + 2^1023", 8),
        ("=-2^1023 - 2^1023", 9),
        ("=exp(709.79)", 1),
        ("=hypot(2^1023 * 1.5, 2^1023 * 1.5)", 1),
        ("=pow(10, 309)", 1),
        // A unit word's one multiplication.
        ("=(2^1023 / 10) ft", 15),
        ("=(2^1023 / 10) m", 15),
        ("=(2^1023 / 10) in", 15),
        ("=(2^1023 / 10) rad", 15),
        ("=1 / (1e-30^10 * 1e-15)", 3),
    ] {
        assert_eq!(
            refused(source).message(),
            format!("{} overflows at column {column}", q(source)),
            "{source}"
        );
    }
    // Subnormal and zero results are finite, so values.
    let tiny = libm::pow(1e-30, 10.0) * 1e-15;
    assert!(tiny.is_subnormal());
    is("=1e-30^10 * 1e-15", tiny, NO);
    is("=1e-30^11", 0.0, NO);
    is("=-1e-30^11", -0.0, NO);
    // A divisor that underflowed is 0.
    assert_eq!(
        refused("=1 / 1e-30^11").message(),
        "\"=1 / 1e-30^11\" divides by 0 at column 3"
    );
}

/// Negative zero through every operation that treats its sign, and the domains at it.
#[test]
fn negative_zero_and_the_rounding_functions_at_their_edges() {
    is("=-0", -0.0, NO);
    is("=0 * -1", -0.0, NO);
    is("=-0 - 0", -0.0, NO);
    is("=-0 + 0", 0.0, NO);
    is("=abs(-0)", 0.0, NO);
    is("=sqrt(-0)", -0.0, NO);
    is("=(-0)^0.5", 0.0, NO);
    is("=0^0", 1.0, NO);
    is("=(0 mm)^0", 1.0, NO);
    is("=(-8)^3", -512.0, NO);
    is("=(-8)^-3", -0.001953125, NO);
    is("=floor(-0.5)", -1.0, NO);
    is("=ceil(-0.5)", -0.0, NO);
    // Half away from zero, and nothing below a half rounded up.
    is("=round(0.5)", 1.0, NO);
    is("=round(-0.5)", -1.0, NO);
    is("=round(0.49999999999999994)", 0.0, NO);
    is("=round(-0.49999999999999994)", -0.0, NO);
    is("=round(4503599627370497)", 4503599627370497.0, NO);
    is("=atan2(-0, -1)", -PI * (180.0 / PI), DEG);
    is("=atan2(0, -1)", PI * (180.0 / PI), DEG);
    is("=tan(90 deg)", libm::tan(90.0 * (PI / 180.0)), NO);
    is("=asin(-1)", -90.0, DEG);
    for (source, message) in [
        ("=1 / -0", "\"=1 / -0\" divides by 0 at column 3"),
        (
            "=ln(-0)",
            "\"=ln(-0)\" takes the ln of -0, outside its domain",
        ),
        (
            "=atan2(-0, 0)",
            "\"=atan2(-0, 0)\" takes the atan2 of -0 and 0, outside its domain",
        ),
        (
            "=(-0)^-1",
            "\"=(-0)^-1\" raises -0 to -1 at column 5, outside its domain",
        ),
        (
            "=asin(1.0000000000000002)",
            "\"=asin(1.0000000000000002)\" takes the asin of 1.0000000000000002, outside its \
             domain",
        ),
    ] {
        assert_eq!(refused(source).message(), message, "{source}");
    }
    let huge = value("=sin(1e31 deg)");
    assert!(huge.value.is_finite() && huge.unit == NO);
}

// -------------------------------------------------------------------- units

/// Each unit word after a number (with and without a space), a group, and a call: the number
/// times its factor, one multiplication (section 2.3's table).
#[test]
fn every_unit_word_after_a_number_a_group_and_a_call() {
    for (word, factor, unit) in [
        ("mm", 1.0, MM),
        ("cm", 10.0, MM),
        ("m", 1000.0, MM),
        ("in", 25.4, MM),
        ("ft", 304.8, MM),
        ("deg", 1.0, DEG),
        ("rad", 180.0 / PI, DEG),
    ] {
        for source in [
            format!("=3 {word}"),
            format!("=3{word}"),
            format!("=(3) {word}"),
            format!("=abs(3){word}"),
            format!("=max(1, 3) {word}"),
        ] {
            is(&source, 3.0 * factor, unit);
        }
        // A bare literal beside it takes its unit.
        is(&format!("=1 {word} + 2"), factor + 2.0, unit);
        // A unit word where a value should be, at its column: the reserved row, with no
        // suggestion (Fable, 2026-12-19).
        let error = unread(&format!("={word}"));
        assert!(
            error.message().ends_with(&format!(
                "reads {word} at column 1, which is reserved (a unit)"
            )),
            "{}",
            error.message()
        );
        assert_eq!(error.suggestion(), None, "{word}");
        assert!(
            unread(&format!("=width {word}"))
                .message()
                .contains("at column 7: a unit after a name")
        );
        assert!(unread(&format!("=pi {word}")).message().contains(&format!(
            "at column 4: a unit after pi: write pi * 1 {word}"
        )));
        for other in UnitWord::ALL {
            let source = format!("=2 {word} {}", other.word());
            let column = 4 + word.len();
            assert!(
                unread(&source)
                    .message()
                    .contains(&format!("at column {column}: a unit after a unit")),
                "{source}"
            );
        }
    }
}

/// The bare-literal rule's edges (section 2.3): unary minus on a literal, however many, is
/// bare; a parenthesis, a call, a product, or a literal with a unit isn't; only a plain
/// length or angle lends its unit.
#[test]
fn the_bare_literal_rules_edges() {
    is("=width - --8", 32.0, MM);
    is("=width + 8 + 8", 56.0, MM);
    is("=8 + width + 8", 56.0, MM);
    is("=-8 - width", -48.0, MM);
    is("=8 mm + 8", 16.0, MM);
    is("=(width) + 8", 48.0, MM);
    is("=theta - 8", 22.0, DEG);
    is("=1 rad + 8", 180.0 / PI + 8.0, DEG);
    is("=width / width + 8", 9.0, NO);
    is("=n + 8", 11.0, NO);
    is("=min(8, 9, 10)", 8.0, NO);
    is("=max(8, -9, width)", 40.0, MM);
    is("=hypot(8 mm, 6)", 10.0, MM);
    is("=atan2(8, 8)", 45.0, DEG);
    for (source, message) in [
        (
            "=width - -(8)",
            "\"=width - -(8)\" subtracts a number with no unit from a length at column 7",
        ),
        (
            "=8 + 8 + width",
            "\"=8 + 8 + width\" adds a length to a number with no unit at column 7",
        ),
        (
            "=(2 mm) mm + 8",
            "\"=(2 mm) mm + 8\" adds a number with no unit to a quantity in mm^2 at column 11",
        ),
        (
            "=n + 8 mm",
            "\"=n + 8 mm\" adds a length to a number with no unit at column 3",
        ),
        (
            "=abs(8) + width",
            "\"=abs(8) + width\" adds a length to a number with no unit at column 8",
        ),
        (
            "=min(8, theta, width)",
            "\"=min(8, theta, width)\" compares an angle with a length at column 1",
        ),
    ] {
        assert_eq!(refused(source).message(), message, "{source}");
    }
}

// ------------------------------------------------------------ reserved words

/// Every spelling of `word` in upper and lower case.
fn cases(word: &str) -> Vec<String> {
    let letters: Vec<usize> = word
        .char_indices()
        .filter(|(_, c)| c.is_ascii_alphabetic())
        .map(|(i, _)| i)
        .collect();
    (0..1u32 << letters.len())
        .map(|mask| {
            let mut chars: Vec<char> = word.chars().collect();
            for (bit, &at) in letters.iter().enumerate() {
                if mask & (1 << bit) != 0 {
                    chars[at] = chars[at].to_ascii_uppercase();
                }
            }
            chars.into_iter().collect()
        })
        .collect()
}

const UNITS: [&str; 7] = ["mm", "cm", "m", "in", "ft", "deg", "rad"];
const FUNCTIONS: [(&str, usize); 19] = [
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("asin", 1),
    ("acos", 1),
    ("atan", 1),
    ("atan2", 2),
    ("sqrt", 1),
    ("abs", 1),
    ("min", 0),
    ("max", 0),
    ("floor", 1),
    ("ceil", 1),
    ("round", 1),
    ("exp", 1),
    ("ln", 1),
    ("log10", 1),
    ("pow", 2),
    ("hypot", 2),
];
const KEPT: [&str; 10] = [
    "e", "tau", "log", "true", "false", "if", "and", "or", "not", "mod",
];

/// What a reserved word is (section 4's `{what it is}`), and what a refusal of it suggests
/// written as `spelled` (section 4.1).
fn reserved_words(word: &str, spelled: &str) -> (&'static str, Option<String>) {
    let what = match word {
        "e" | "tau" => "not a constant",
        "log" => "not a function",
        "pi" => "the constant pi",
        _ if KEPT.contains(&word) => "kept for later",
        _ if UNITS.contains(&word) => "a unit",
        _ => "a function",
    };
    let suggestion = match word {
        "e" => Some("write exp(1)".to_owned()),
        "tau" => Some("write 2 * pi".to_owned()),
        "log" => Some("write ln for the natural log, or log10 for base 10".to_owned()),
        _ if KEPT.contains(&word) || spelled == word => None,
        // FreeCAD's arc minute, the one exception (Fable, 2026-12-19).
        _ if spelled == "M" => {
            Some("write m for metres, or (… / 60) deg for arc minutes".to_owned())
        }
        _ => Some(format!("write {word}")),
    };
    (what, suggestion)
}

/// Every reserved word, in every case but its own, is refused wherever it stands, naming it
/// at its column; in its own case it reads only where the grammar takes it (section 2.5).
#[test]
fn every_reserved_word_in_every_case_is_refused_where_it_stands() {
    let mut words: Vec<&str> = UNITS.to_vec();
    words.extend(FUNCTIONS.iter().map(|(f, _)| *f));
    words.push("pi");
    words.extend(KEPT);
    let mut tried = 0;
    for word in words {
        let unit = UNITS.contains(&word);
        let arity = FUNCTIONS.iter().find(|(f, _)| *f == word).map(|(_, n)| *n);
        let pi = word == "pi";
        for spelled in cases(word) {
            assert!(is_reserved(&spelled), "{spelled}");
            let lower = spelled == word;
            // Each place, its column, and what the grammar makes of the word there in its own
            // case: `None` that it reads, else the words of its refusal.
            let reserved =
                |column: usize| format!("reads {spelled} at column {column}, which is reserved (");
            let after = |column: usize| {
                format!("at column {column}: {spelled} where an operator should be")
            };
            // A function's name where a value should be, with no `(` after it.
            let bare = |column: usize| {
                format!("at column {column}: {spelled} without its arguments: write {spelled}(…)")
            };
            let value = |column: usize| {
                if pi {
                    None
                } else if arity.is_some() {
                    Some(bare(column))
                } else {
                    Some(reserved(column))
                }
            };
            let placed = [
                (format!("={spelled}"), value(1)),
                (format!("=1 + {spelled}"), value(5)),
                (
                    format!("={spelled}(1)"),
                    match arity {
                        Some(1) => None,
                        Some(_) => Some(format!("at column 1: {spelled} takes")),
                        None if pi => Some("at column 3: ( where an operator should be".to_owned()),
                        None => Some(reserved(1)),
                    },
                ),
                (
                    format!("=2 {spelled}"),
                    if unit {
                        None
                    } else if pi || arity.is_some() {
                        Some(after(3))
                    } else {
                        Some(reserved(3))
                    },
                ),
                (
                    format!("=(1) {spelled} + 1"),
                    if unit {
                        None
                    } else if pi || arity.is_some() {
                        Some(after(5))
                    } else {
                        Some(reserved(5))
                    },
                ),
            ];
            for (column, (source, own_case)) in [1, 5, 1, 3, 5].into_iter().zip(placed) {
                let expected = if lower {
                    own_case
                } else {
                    Some(reserved(column))
                };
                let reads = Expression::parse(&source);
                match (expected, reads) {
                    (None, Ok(_)) => {}
                    (None, Err(error)) => panic!("{source}: {}", error.message()),
                    (Some(words), Ok(_)) => panic!("{source} read; expected {words}"),
                    (Some(words), Err(error)) => {
                        let message = error.message();
                        assert!(message.contains(&words), "{source}: {message}");
                        // The reserved row says what the word is, and suggests its own or its
                        // lower case (section 4.1); a place's refusal suggests nothing.
                        let (what, suggestion) = reserved_words(word, &spelled);
                        if message.contains(", which is reserved (") {
                            assert!(
                                message.ends_with(&format!(", which is reserved ({what})")),
                                "{source}: {message}"
                            );
                            assert_eq!(
                                error.suggestion(),
                                suggestion.as_deref(),
                                "{source}: {message}"
                            );
                        } else {
                            assert!(lower, "{source}: {message}");
                            assert_eq!(error.suggestion(), None, "{source}: {message}");
                        }
                    }
                }
                tried += 1;
            }
        }
    }
    assert!(tried > 1000, "{tried}");
}

/// Words that only look reserved are names: read, and refused at evaluation as broken
/// references when no parameter has them.
#[test]
fn words_near_the_reserved_ones_are_names() {
    for word in [
        "e1", "E_", "pi_", "_pi", "Pi2", "mm2", "inch", "sine", "tau0", "ee", "inf", "Infinity",
        "nan", "NaN", "_", "__", "degrees", "Rad_", "mod_", "iff", "True1", "log2", "atan3",
        "sqrt2", "minimum", "M_", "deg2rad",
    ] {
        assert!(!is_reserved(word), "{word}");
        let e = read(&format!("={word}"));
        assert_eq!(e.names(), [word]);
        let error = e.evaluate(NONE).unwrap_err();
        assert_eq!(error.code(), ErrorCode::ReferenceBroken, "{word}");
    }
}

// -------------------------------------------------------------------- arity

/// Each function with every count from 0 to 3 (and min and max with many): its own counts
/// read, any other refused at the function's column in section 4.1's words.
#[test]
fn every_function_takes_exactly_its_arguments() {
    for (name, takes) in FUNCTIONS {
        for count in 0..=3usize {
            let arguments = vec!["1"; count].join(", ");
            for (prefix, column) in [("", 1), ("2 * ", 5), ("  ", 3)] {
                let source = format!("={prefix}{name}({arguments})");
                let fits = if takes == 0 {
                    count >= 2
                } else {
                    count == takes
                };
                if fits {
                    read(&source);
                    continue;
                }
                let wanted = match takes {
                    0 => "2 or more arguments".to_owned(),
                    1 => "1 argument".to_owned(),
                    n => format!("{n} arguments"),
                };
                assert_eq!(
                    unread(&source).message(),
                    format!(
                        "{} can't be read at column {column}: {name} takes {wanted}, and has {count}",
                        q(&source)
                    )
                );
            }
        }
    }
    let many: Vec<String> = (1..=200).map(|i| i.to_string()).collect();
    is(&format!("=max({})", many.join(",")), 200.0, NO);
    is(&format!("=min({})", many.join(",")), 1.0, NO);
    for (source, message) in [
        (
            "=max(1, 2,)",
            "\"=max(1, 2,)\" can't be read at column 10: ) where a value should be",
        ),
        (
            "=max(,1)",
            "\"=max(,1)\" can't be read at column 5: , where a value should be",
        ),
        (
            "=sin(1 deg)(2)",
            "\"=sin(1 deg)(2)\" can't be read at column 11: ( where an operator should be",
        ),
    ] {
        assert_eq!(unread(source).message(), message);
    }
}

// --------------------------------------------------------------- characters

/// Every character outside the language, control and invisible ones too, is refused naming
/// its code point at its column in characters, the first one found.
#[test]
fn every_character_outside_the_language_is_named_at_its_column() {
    let long = format!("={}\u{e9}", "a".repeat(997));
    for (source, character, column) in [
        ("=\u{0}", '\u{0}', 1),
        ("=1 +\u{1b}[31m2", '\u{1b}', 4),
        ("=1\u{7f}", '\u{7f}', 2),
        ("=\u{feff}1", '\u{feff}', 1),
        ("=1\u{200b}+ 2", '\u{200b}', 2),
        ("=1\u{2028}", '\u{2028}', 2),
        ("=1\r\n", '\r', 2),
        ("=e\u{301}", '\u{301}', 2),
        ("=12\u{ff11}", '\u{ff11}', 3),
        ("=2 \u{ff0b} 1", '\u{ff0b}', 3),
        ("=2 * \u{3c0}", '\u{3c0}', 5),
        ("=\u{10ffff}", '\u{10ffff}', 1),
        ("=ab\u{1F600}\u{1F600}cd", '\u{1F600}', 3),
        ("=\u{e9}\u{e9}\u{e9}#", '\u{e9}', 1),
        ("=1 + 2 \u{202e}3", '\u{202e}', 7),
        ("=\"width\"", '"', 1),
        ("==1", '=', 1),
        ("=a#b", '#', 2),
        ("=[1]", '[', 1),
        ("=1!", '!', 2),
        ("=$x", '$', 1),
        ("=x'", '\'', 2),
        ("=1 \\ 2", '\\', 3),
        (long.as_str(), '\u{e9}', 998),
    ] {
        let error = unread(source);
        assert_eq!(
            error.message(),
            format!(
                "{} has {} at column {column}, which no expression may hold",
                q(source),
                named(character)
            ),
            "{source:?}"
        );
        if character.is_whitespace() {
            assert_eq!(
                error.suggestion(),
                Some("write a space (U+0020) where a space goes")
            );
        }
    }
    // 500 two-byte characters are 1000 bytes: past the character check, not the length's.
    let at_limit = format!("={}", "\u{e9}".repeat(500));
    assert!(unread(&at_limit).message().contains("(U+00E9) at column 1"));
    let past = format!("={}", "\u{e9}".repeat(600));
    let error = unread(&past);
    assert_eq!(
        error.message(),
        format!(
            "\"={}…\" is 1200 bytes, more than the 1000 an expression may be",
            "\u{e9}".repeat(39)
        )
    );
}

// --------------------------------------------------------------- the limits

/// Depth counts each parenthesis, each call's arguments, each unary minus, and each `^`'s
/// right side alike, mixed: 64 of them read and evaluate, 65 are refused naming 65.
#[test]
fn mixed_nesting_at_and_past_64() {
    let text = |extra: usize| {
        format!(
            "={}{}{}{}1{}",
            "-".repeat(16 + extra),
            "(".repeat(16),
            "abs(".repeat(16),
            "1^".repeat(16),
            ")".repeat(32)
        )
    };
    let e = read(&text(0));
    assert_eq!(e.evaluate(NONE).unwrap().value, 1.0);
    let error = unread(&text(1));
    assert_eq!(
        error.message(),
        format!(
            "\"{}\" nests 65 deep, more than the 64 an expression may",
            text(1)
        )
    );
    assert_eq!(MAX_DEPTH, 64);
}

/// The printed limit counts each literal's plain decimal: 28 `1e31`s and a `1e19` print as
/// 28 × 32 + 20 + 28 × 3 = 1000 bytes, and read; a `1e20` in its place prints 1001.
#[test]
fn printed_bytes_count_each_literals_plain_decimal() {
    let at = |last: &str| format!("={}+{last}", vec!["1e31"; 28].join("+"));
    let e = read(&at("1e19"));
    assert_eq!(e.canonical().len() - 1, MAX_BYTES);
    assert_eq!(
        unread(&at("1e20")).message(),
        format!(
            "\"{}\" would be written in 1001 bytes, more than the 1000 an expression may be",
            at("1e20")
        )
    );
}

/// A text of two megabytes is refused for its length, quoting its first 40 characters.
#[test]
fn a_two_megabyte_text_is_refused_quoting_forty_characters() {
    let source = format!("={}", "1+".repeat(1 << 20));
    let error = unread(&source);
    assert_eq!(
        error.message(),
        format!(
            "\"={}…\" is 2097152 bytes, more than the 1000 an expression may be",
            &source[1..40]
        )
    );
}

// A string with no `=` is refused before its length is known, so it's quoted cut to 40
// characters as the length refusal is: a 1 MiB string never makes a 1 MiB message (it once
// did).
#[test]
fn a_megabyte_string_with_no_equals_is_not_quoted_whole() {
    let source = "1".repeat(1 << 20);
    let error = unread(&source);
    assert!(
        error
            .message()
            .ends_with("isn't an expression, which starts with =")
    );
    assert!(
        error.message().len() <= 2 * MAX_BYTES,
        "a message of {} bytes",
        error.message().len()
    );
}

// ---------------------------------------------------------------- settling

fn nm(s: Settled) -> i64 {
    match s {
        Settled::Length(l) => l.nm(),
        other => panic!("{other:?}"),
    }
}

fn ndeg(s: Settled) -> i64 {
    match s {
        Settled::Angle(a) => a.ndeg(),
        other => panic!("{other:?}"),
    }
}

fn billionths(s: Settled) -> i64 {
    match s {
        Settled::Proportion(p) => p.billionths(),
        other => panic!("{other:?}"),
    }
}

fn beyond(source: &str, kind: Field) {
    let error = settled(source, kind).unwrap_err();
    assert!(
        error.message().contains("beyond what x can hold"),
        "{source}: {}",
        error.message()
    );
}

/// The largest f64 whose nanometres (or nanodegrees, or billionths) fit an i64, and the next
/// one up, each way (by hand: i64::MAX nm is 9223372036854.775807 mm; the f64s either side
/// are ...775390625 and ...77734375; i64::MAX ndeg is 9223372036.854775807°, between
/// ...85477447509765625 and ...8547763824462890625).
#[test]
fn a_field_at_the_i64_bounds() {
    let ok = |source: &str, kind| settled(source, kind).unwrap();
    assert_eq!(
        nm(ok("=9223372036854.775 mm", Field::Length)),
        9_223_372_036_854_775_391
    );
    assert_eq!(
        nm(ok("=-9223372036854.775 mm", Field::Length)),
        -9_223_372_036_854_775_391
    );
    beyond("=9223372036854.777 mm", Field::Length);
    beyond("=-9223372036854.777 mm", Field::Length);
    assert_eq!(
        ndeg(ok("=9223372036.854774 deg", Field::Angle)),
        9_223_372_036_854_774_475
    );
    assert_eq!(
        ndeg(ok("=-9223372036.854774 deg", Field::Angle)),
        -9_223_372_036_854_774_475
    );
    beyond("=9223372036.854776 deg", Field::Angle);
    beyond("=-9223372036.854776 deg", Field::Angle);
    assert_eq!(
        billionths(ok("=9223372036.854774", Field::Proportion)),
        9_223_372_036_854_774_475
    );
    beyond("=9223372036.854776", Field::Proportion);
    beyond("=-9223372036.854776", Field::Proportion);
    // A count: the f64 below 2^63 is 2^63 - 1024.
    assert_eq!(
        ok("=2^63 - 1024", Field::Count),
        Settled::Count(9_223_372_036_854_774_784)
    );
    assert_eq!(
        ok("=-(2^63) + 1024", Field::Count),
        Settled::Count(-9_223_372_036_854_774_784)
    );
    beyond("=2^63", Field::Count);
    beyond("=10^300", Field::Count);
    // Every rounding of a value far past every integer.
    for kind in [Field::Length, Field::Angle, Field::Proportion] {
        let unit = match kind {
            Field::Length => " mm",
            Field::Angle => " deg",
            _ => "",
        };
        beyond(&format!("=(2^1023){unit}"), kind);
        beyond(&format!("=-(2^1023){unit}"), kind);
    }
    assert_eq!(
        ok("=2^1023", Field::Number),
        Settled::Number(libm::pow(2.0, 1023.0))
    );
}

/// Ties at the last place go to even (section 2.7): only dyadic values can tie, 2^-7 mm
/// (7812.5 nm) and 2^-10 of a degree or of one (976562.5 units) among them.
#[test]
fn a_field_rounds_its_ties_to_even() {
    let ok = |source: &str, kind| settled(source, kind).unwrap();
    assert_eq!(nm(ok("=0.0078125 mm", Field::Length)), 7812);
    assert_eq!(nm(ok("=0.0234375 mm", Field::Length)), 23438);
    assert_eq!(nm(ok("=0.0390625 mm", Field::Length)), 39062);
    assert_eq!(nm(ok("=-0.0078125 mm", Field::Length)), -7812);
    assert_eq!(nm(ok("=-0.0234375 mm", Field::Length)), -23438);
    assert_eq!(ndeg(ok("=0.0009765625 deg", Field::Angle)), 976_562);
    assert_eq!(ndeg(ok("=0.0029296875 deg", Field::Angle)), 2_929_688);
    assert_eq!(ndeg(ok("=-0.0009765625 deg", Field::Angle)), -976_562);
    assert_eq!(billionths(ok("=0.0009765625", Field::Proportion)), 976_562);
    assert_eq!(
        billionths(ok("=0.0029296875", Field::Proportion)),
        2_929_688
    );
}

/// A value that rounds to zero is zero whatever its sign, in every rounded field; a count's
/// -0 is 0; a number keeps its sign, as it is.
#[test]
fn a_field_takes_negative_zero_as_zero() {
    let ok = |source: &str, kind| settled(source, kind).unwrap();
    for source in [
        "=-0 mm",
        "=0 mm * -1",
        "=-0.0000004 mm",
        "=-0.0000005 mm",
        "=-1e-30^10 * 1e-15 * 1 mm",
    ] {
        assert_eq!(nm(ok(source, Field::Length)), 0, "{source}");
    }
    assert_eq!(nm(ok("=-0.0000006 mm", Field::Length)), -1);
    assert_eq!(ndeg(ok("=-0 deg", Field::Angle)), 0);
    assert_eq!(ndeg(ok("=-0.0000000004 deg", Field::Angle)), 0);
    assert_eq!(billionths(ok("=-0", Field::Proportion)), 0);
    assert_eq!(billionths(ok("=-0.0000000004", Field::Proportion)), 0);
    assert_eq!(ok("=-0", Field::Count), Settled::Count(0));
    match ok("=-0", Field::Number) {
        Settled::Number(v) => assert_eq!(v.to_bits(), (-0.0f64).to_bits()),
        other => panic!("{other:?}"),
    }
}

/// The expression a suggestion offers, between `as in "` and the next `"`.
fn suggested(error: &Error) -> String {
    let suggestion = error.suggestion().unwrap();
    let after = suggestion.split("as in \"").nth(1).unwrap();
    after.split('"').next().unwrap().to_owned()
}

/// At ordinary sizes, each suggestion that writes an expression reads, and gives the field
/// what the refused one meant.
#[test]
fn a_suggestions_expression_reads() {
    let error = settled("=n * 2", Field::Length).unwrap_err();
    assert_eq!(
        nm(settled(&suggested(&error), Field::Length).unwrap()),
        6_000_000
    );
    let error = settled("=n * 2", Field::Angle).unwrap_err();
    assert_eq!(
        ndeg(settled(&suggested(&error), Field::Angle).unwrap()),
        6_000_000_000
    );
    let error = settled("=n / 2", Field::Count).unwrap_err();
    assert_eq!(
        settled(&suggested(&error), Field::Count).unwrap(),
        Settled::Count(2)
    );
}

// A length's suggestion wraps the canonical text in a parenthesis, `"=({t}) mm"` (section
// 4.3), which nests one deeper: for a unitless text 64 deep, the expression it would offer
// nests 65, so it offers none and says how in words.
#[test]
fn a_lengths_suggestion_for_a_64_deep_text_reads() {
    let source = format!("={}n{}", "(".repeat(64), ")".repeat(64));
    let error = settled(&source, Field::Length).unwrap_err();
    assert_eq!(
        error.suggestion(),
        Some(
            "give it a unit, multiplying it by 1 mm; a fixed value can be the number alone, \
             which is millimetres"
        )
    );
    // At 63 deep it offers the expression, and it reads.
    let source = format!("={}n{}", "(".repeat(63), ")".repeat(63));
    let error = settled(&source, Field::Length).unwrap_err();
    Expression::parse(&suggested(&error)).unwrap();
}

// A count's suggestion, `"=round({t})"` (section 4.3), adds 7 bytes to the canonical text: a
// 997-byte text that isn't whole would be offered a 1004-byte one, so it's offered none.
#[test]
fn a_counts_suggestion_for_a_997_byte_text_reads() {
    let source = format!("=1 / 2{}", " + 0".repeat(248));
    assert_eq!(read(&source).canonical().len() - 1, 997);
    let error = settled(&source, Field::Count).unwrap_err();
    assert_eq!(
        error.suggestion(),
        Some("round it to a whole number with round")
    );
    // At 993 bytes, the offered expression is exactly 1,000 and reads.
    let source = format!("=1 / 2{}", " + 0".repeat(247));
    let error = settled(&source, Field::Count).unwrap_err();
    Expression::parse(&suggested(&error)).unwrap();
}

// ----------------------------------------------------- unknown names' candidates

fn candidates(name: &str, names: &[&str]) -> Vec<String> {
    let scope: Vec<(&str, Quantity)> = names.iter().map(|n| (*n, Quantity::number(1.0))).collect();
    let error = read(&format!("={name}")).evaluate(&scope[..]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ReferenceBroken);
    assert!(error.ranking().is_empty() && error.elements().is_empty());
    error.candidates().to_vec()
}

/// Within two edits after ASCII lower-casing, nearest first, ties in the scope's order, at
/// most 5; each as the scope spells it. Distances by hand.
#[test]
fn an_unknown_names_candidates_at_the_rules_edges() {
    // From "ab": abcd 2, ab 0, AB 0, abc 1, xyz 3, abcde 3, ba 2.
    assert_eq!(
        candidates("Ab", &["abcd", "ab", "AB", "abc", "xyz", "abcde", "ba"]),
        ["ab", "AB", "abc", "abcd", "ba"]
    );
    // Seven within one; "q" is 0 from "Q": it first, then the scope's order.
    assert_eq!(
        candidates("Q", &["q9", "q1", "q2", "q3", "Q4", "q5", "q"]),
        ["q", "q9", "q1", "q2", "q3"]
    );
    // A transposition is two edits.
    assert_eq!(candidates("wdith", &["width", "wdth"]), ["wdth", "width"]);
    // Three edits are out: three insertions, three substitutions; two substitutions in.
    assert!(candidates("abcdef", &["abc", "xyzdef"]).is_empty());
    assert_eq!(candidates("abcdef", &["abxdyf"]), ["abxdyf"]);
    // Digits and _ are kept by lower-casing.
    assert_eq!(
        candidates("_A1", &["_a2", "_a1", "_B1"]),
        ["_a1", "_a2", "_B1"]
    );
    // Names of 64 bytes.
    let long = "a".repeat(64);
    let near = format!("{}b", "a".repeat(63));
    assert_eq!(candidates(&near, &[long.as_str()]), [long]);
    // A thousand parameters, none near: none, quickly.
    let many: Vec<String> = (0..1000).map(|i| format!("p{i:063}")).collect();
    let names: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(candidates("zzzz", &names).is_empty());
    assert_eq!(candidates(&format!("p{:063}", 1000), &names).len(), 5);
}

// ------------------------------------------------------------------ columns

/// Each reading refusal at the column of the token it names, counted by hand.
#[test]
fn each_refusal_is_at_the_column_of_what_it_names() {
    for (source, column, what) in [
        ("=1 + 2 3", 7, "the number 3 where an operator should be"),
        ("=  )", 3, ") where a value should be"),
        ("=max(1, 2 mm mm)", 13, "a unit after a unit"),
        ("=(1 + 2", 1, "an unclosed parenthesis"),
        ("=1 + (2 * (3", 10, "an unclosed parenthesis"),
        ("=    ", 1, "nothing after ="),
        ("=1 *   ", 7, "nothing after *"),
        ("=  width mm", 9, "a unit after a name"),
        ("=2^3^", 5, "nothing after ^"),
        ("=a b", 3, "b where an operator should be"),
        ("=(1)(2)", 4, "( where an operator should be"),
        ("=1 +* 2", 4, "* where a value should be"),
        ("=1 + 2 ) * 3", 7, "a ) with nothing open"),
        ("=max(1 2)", 7, "the number 2 where an operator should be"),
        ("=1 + .", 5, "a point that starts no number"),
    ] {
        let message = unread(source).message().to_owned();
        assert!(
            message.starts_with(&format!(
                "{} can't be read at column {column}: {what}",
                q(source)
            )),
            "{source}: {message}"
        );
    }
    for (source, message) in [
        ("=   1/0", "\"=   1/0\" divides by 0 at column 5"),
        (
            "=1 + (2 / (3 - 3))",
            "\"=1 + (2 / (3 - 3))\" divides by 0 at column 8",
        ),
        (
            "=width   +   5 deg",
            "\"=width   +   5 deg\" adds an angle to a length at column 9",
        ),
        (
            "=2 ^ 2 mm",
            "\"=2 ^ 2 mm\" raises to a length at column 3: an exponent has no unit",
        ),
        (
            "=(-8) ^ 0.5",
            "\"=(-8) ^ 0.5\" raises -8 to 0.5 at column 6, outside its domain",
        ),
        (
            "=sin 30 deg",
            "\"=sin 30 deg\" can't be read at column 1: sin without its arguments: write sin(…)",
        ),
    ] {
        let got = match Expression::parse(source) {
            Err(error) => error.message().to_owned(),
            Ok(e) => e.evaluate(&scope()[..]).unwrap_err().message().to_owned(),
        };
        assert_eq!(got, message, "{source}");
    }
}

/// The depth a refusal reports counts a unit word after a `)` as ending the atom it binds
/// to, whatever follows it: the minuses before `(1) mm` close there, so `(` after it, and a
/// unit after it, open from the outside (by hand: 65 minuses and the group's parenthesis
/// are 66; then 10 minuses in a group, or after a `^`, are 11).
#[test]
fn a_unit_after_a_parenthesis_ends_its_atom_in_the_depth_a_refusal_reports() {
    for text in [
        format!("={}(1) mm({}1)", "-".repeat(65), "-".repeat(10)),
        format!("={}(1) mm mm ^ {}1", "-".repeat(65), "-".repeat(10)),
    ] {
        let error = Expression::parse(&text).unwrap_err();
        assert_eq!(
            error.message(),
            format!(
                "{} nests 66 deep, more than the 64 an expression may",
                q(&text)
            )
        );
    }
}

// -------------------------------------------------------------- the stack

/// The deepest trees the limits let through, read, printed, evaluated, settled, cloned, and
/// dropped on a thread with 2 MiB of stack: 64 levels on the left of 233 products (a tree
/// 297 deep), and their refusals' paths.
#[test]
fn the_deepest_trees_on_a_two_mebibyte_stack() {
    let texts = [
        format!("={}1{}", "-".repeat(64), "*1".repeat(233)),
        format!("={}width{}", "(".repeat(64), ")".repeat(64)) + &"+width".repeat(108),
        format!("={}1 mm{}", "abs(".repeat(64), ")".repeat(64)) + &"-1".repeat(100),
        format!("={}1{}", "-".repeat(64), "/1".repeat(233)),
        format!("={}nothing{}", "-".repeat(64), "+1".repeat(230)),
        format!("={}1{}", "-".repeat(64), "/0".repeat(233)),
        format!("=2{}", "^2".repeat(64)),
    ];
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            for text in &texts {
                let e = Expression::parse(text).unwrap_or_else(|r| panic!("{}", r.message()));
                assert!(e.canonical().len() - 1 <= MAX_BYTES);
                let again = Expression::parse(e.canonical()).unwrap();
                assert_eq!(again.canonical(), e.canonical());
                let copy = e.clone();
                let _ = format!("{copy:?}");
                let _ = e.evaluate(&scope()[..]);
                for kind in [
                    Field::Length,
                    Field::Angle,
                    Field::Proportion,
                    Field::Count,
                    Field::Number,
                ] {
                    let _ = e.settle(&scope()[..], kind, "x");
                }
                drop(copy);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

// ------------------------------------------------------------ determinism

/// The same texts, read, evaluated, and settled on eight threads at once, three times each,
/// give the same canonical text, bits, and words as one thread.
#[test]
fn the_same_texts_give_the_same_answers_on_every_thread() {
    let sources: Vec<String> = [
        "=sin(30 deg) * 10 mm",
        "=(pi / 3) rad",
        "=width / (n - 3)",
        "=widht",
        "=1e31 ^ 10",
        "=round(-0.5) mm",
        "=atan2(-0, -1)",
        "=hypot(3 mm, 4)",
        "=exp(709.78)",
        "=1 / 3",
        "=2 mm / 3",
        "=(2 mm)^0.5",
        "=max(-0, 0)",
        "=.e5",
        "=\u{2212}1",
        "=SIN(1 deg)",
        "=1e-30^10 * 1e-15",
        "=0.0078125 mm",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    fn answers(sources: &[String]) -> Vec<String> {
        sources
            .iter()
            .map(|source| match Expression::parse(source) {
                Err(e) => format!("unread {}", e.message()),
                Ok(e) => {
                    let mut out = e.canonical().to_owned();
                    match e.evaluate(&scope()[..]) {
                        Ok(q) => out += &format!(" {:x} {:?}", q.value.to_bits(), q.unit),
                        Err(error) => out += &format!(" {:?} {:?}", error.message(), error.cause()),
                    }
                    for kind in [Field::Length, Field::Angle, Field::Count] {
                        match e.settle(&scope()[..], kind, "x") {
                            Ok(s) => out += &format!(" {s:?}"),
                            Err(error) => out += &format!(" {:?}", error.message()),
                        }
                    }
                    out
                }
            })
            .collect()
    }
    let once = answers(&sources);
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let sources = sources.clone();
            std::thread::spawn(move || (0..3).map(|_| answers(&sources)).collect::<Vec<_>>())
        })
        .collect();
    for thread in threads {
        for answer in thread.join().unwrap() {
            assert_eq!(answer, once);
        }
    }
}

// ---------------------------------------------------------- property tests

fn config(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x0e4b_2e55),
        ..ProptestConfig::default()
    }
}

/// The parameters generated texts read.
fn names_scope() -> Vec<(&'static str, Quantity)> {
    vec![
        ("a", Quantity::length(3.0)),
        ("b", Quantity::number(2.0)),
        ("t", Quantity::angle(30.0)),
        ("w", Quantity::length(40.0)),
        ("n_2", Quantity::number(7.0)),
        ("_x", Quantity::number(0.5)),
        ("e1", Quantity::length(1.0)),
        ("pi_", Quantity::angle(2.0)),
    ]
}

const NAMES: [&str; 9] = ["a", "b", "t", "w", "n_2", "_x", "e1", "pi_", "zz"];

/// Literal spellings at the edges of section 2.1 and 3.3's forms.
const EDGE_LITERALS: [&str; 30] = [
    "0",
    "00",
    "0.",
    ".0",
    "0e0",
    "0e999999999",
    "1e31",
    "1e-30",
    "12345678901234567",
    "0.12345678901234567",
    "1.2345678901234567e-14",
    "12345678901234567e15",
    "99999999999999999e15",
    "007",
    "1.50",
    "2.5e-3",
    "1E+2",
    "1e-0",
    ".5",
    "5.",
    "1e0000000000000000031",
    "0.49999999999999994",
    "4503599627370497",
    "9223372036854.775",
    "0.0078125",
    "1.7976931348623157e30",
    "1.e3",
    "000.000100",
    "2E-00",
    "100000000000000010000",
];

fn space() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec!["", "", "", " ", "  "])
}

fn digits(range: std::ops::RangeInclusive<usize>) -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!['0', '0', '1', '5', '9']), range)
        .prop_map(|v| v.into_iter().collect())
}

fn literal() -> impl Strategy<Value = String> {
    let built = (
        digits(0..=9),
        prop::option::of(digits(0..=9)),
        prop::option::of((
            prop::sample::select(vec!["e", "E", "e+", "e-", "E-"]),
            prop::collection::vec(prop::sample::select(vec!['0', '1', '2']), 1..=2)
                .prop_map(|v| v.into_iter().collect::<String>()),
        )),
    )
        .prop_filter_map("a number", |(whole, fraction, exponent)| {
            let mut s = whole;
            if let Some(f) = fraction {
                s.push('.');
                s.push_str(&f);
            }
            if s.is_empty() || s == "." {
                return None;
            }
            if let Some((e, d)) = exponent {
                s.push_str(e);
                s.push_str(&d);
            }
            Some(s)
        });
    prop_oneof![
        1 => prop::sample::select(EDGE_LITERALS.to_vec()).prop_map(str::to_owned),
        2 => built,
    ]
}

/// A unit word after a parenthesis, or none.
fn suffix() -> impl Strategy<Value = String> {
    prop::option::of((space(), unit_word()))
        .prop_map(|u| u.map_or(String::new(), |(s, u)| format!("{s}{u}")))
}

fn unit_word() -> impl Strategy<Value = &'static str> {
    prop::sample::select(UNITS.to_vec())
}

fn leaf() -> BoxedStrategy<String> {
    prop_oneof![
        4 => (literal(), prop::option::of((space(), unit_word())))
            .prop_map(|(n, u)| match u {
                Some((s, u)) => format!("{n}{s}{u}"),
                None => n,
            }),
        2 => prop::sample::select(NAMES.to_vec()).prop_map(str::to_owned),
        1 => Just("pi".to_owned()),
    ]
    .boxed()
}

/// Texts the grammar mostly reads, spaced at random, biased to the edge forms: every
/// operator, unary minus, groups and calls with and without a unit, every function at its
/// arity, every unit word, the edge literals, and names that look reserved.
fn expression() -> impl Strategy<Value = String> {
    let one: Vec<&str> = FUNCTIONS
        .iter()
        .filter(|(_, n)| *n == 1)
        .map(|(f, _)| *f)
        .collect();
    let two: Vec<&str> = FUNCTIONS
        .iter()
        .filter(|(_, n)| *n == 2)
        .map(|(f, _)| *f)
        .collect();
    leaf().prop_recursive(6, 48, 4, move |inner| {
        prop_oneof![
            3 => (
                inner.clone(),
                space(),
                prop::sample::select(vec!["+", "-", "*", "/", "^"]),
                space(),
                inner.clone()
            )
                .prop_map(|(a, s1, op, s2, b)| format!("{a}{s1}{op}{s2}{b}")),
            1 => (space(), inner.clone()).prop_map(|(s, a)| format!("-{s}{a}")),
            1 => (space(), inner.clone(), space(), suffix())
                .prop_map(|(s1, a, s2, u)| format!("({s1}{a}{s2}){u}")),
            1 => (prop::sample::select(one.clone()), space(), inner.clone(), suffix())
                .prop_map(|(f, s, a, u)| format!("{f}{s}({a}){u}")),
            1 => (
                prop::sample::select(two.clone()),
                inner.clone(),
                space(),
                inner.clone(),
                suffix()
            )
                .prop_map(|(f, a, s, b, u)| format!("{f}({a},{s}{b}){u}")),
            1 => (
                prop::sample::select(vec!["min", "max"]),
                prop::collection::vec(inner.clone(), 2..5),
                suffix()
            )
                .prop_map(|(f, args, u)| format!("{f}({}){u}", args.join(", "))),
        ]
    })
}

/// The tree an expression's Debug shows, without its columns (which follow the spelling).
fn tree(expression: &Expression) -> String {
    let debug = format!("{expression:?}");
    let start = debug.find("tree: ").unwrap();
    let end = debug.rfind(", canonical: ").unwrap();
    let mut out = String::new();
    let mut rest = &debug[start..end];
    while let Some(at) = rest.find("column: ") {
        out.push_str(&rest[..at + 8]);
        out.push('_');
        rest = rest[at + 8..].trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out.push_str(rest);
    out
}

const FIELDS: [Field; 5] = [
    Field::Length,
    Field::Angle,
    Field::Proportion,
    Field::Count,
    Field::Number,
];

/// `source` read prints a text that reads to the same tree, prints itself, reads the same
/// names, and has the same value and the same settled values (or the same refusal's code).
fn round_trips(source: &str) {
    let Ok(first) = Expression::parse(source) else {
        return;
    };
    let canonical = first.canonical();
    let text = &canonical[1..];
    assert!(text.len() <= MAX_BYTES, "{canonical}");
    assert!(
        !text.starts_with(' ') && !text.ends_with(' ') && !text.contains("  "),
        "{canonical:?}"
    );
    let again = Expression::parse(canonical)
        .unwrap_or_else(|e| panic!("{source:?} prints {canonical:?}, refused: {}", e.message()));
    assert_eq!(again.canonical(), canonical, "{source:?}");
    assert_eq!(tree(&again), tree(&first), "{source:?} → {canonical:?}");
    assert_eq!(again.names(), first.names());
    let scope = names_scope();
    let same = |a: Result<String, Error>, b: Result<String, Error>| match (a, b) {
        (Ok(a), Ok(b)) => assert_eq!(a, b, "{source:?}"),
        (Err(a), Err(b)) => assert_eq!(a.code(), b.code(), "{source:?}"),
        (a, b) => panic!(
            "{source:?}: {:?} and {:?}",
            a.map_err(|e| e.message().to_owned()),
            b.map_err(|e| e.message().to_owned())
        ),
    };
    let value = |e: &Expression| {
        e.evaluate(&scope[..])
            .map(|q| format!("{:x} {:?}", q.value.to_bits(), q.unit))
    };
    same(value(&first), value(&again));
    for kind in FIELDS {
        let settle = |e: &Expression| e.settle(&scope[..], kind, "x").map(|s| format!("{s:?}"));
        same(settle(&first), settle(&again));
    }
}

/// The share of generated texts that read: the round trip is tested on most of them.
#[test]
fn most_generated_texts_read() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::new(config(1));
    let strategy = expression();
    let mut reads = 0;
    for _ in 0..1000 {
        let text = strategy.new_tree(&mut runner).unwrap().current();
        if Expression::parse(&format!("={text}")).is_ok() {
            reads += 1;
        }
    }
    assert!(reads >= 500, "{reads} of 1000 read");
}

/// Hostile fragments: every token, reserved words in other cases, literal edges, and
/// characters outside the language.
const FRAGMENTS: [&str; 50] = [
    "1",
    "0",
    "9",
    ".",
    "e",
    "E",
    "e5",
    "1e31",
    "1e-30",
    "12345678901234567",
    "+",
    "-",
    "-",
    "*",
    "/",
    "^",
    "(",
    "(",
    ")",
    ")",
    ",",
    " ",
    " ",
    "mm",
    "deg",
    "rad",
    "in",
    "m",
    "sin",
    "atan2",
    "max",
    "pow",
    "pi",
    "PI",
    "Mm",
    "tau",
    "mod",
    "width",
    "w",
    "_",
    "abs(",
    "-(",
    "1^",
    "\u{e9}",
    "\u{2212}",
    "\t",
    "\u{0}",
    "=",
    "\u{1F600}",
    ".e",
];

/// What a refusal of `source` says, checked against the text: its column on the character
/// or token it names, its depth past 64, its bytes past 1000.
fn refusal_points_at_what_it_names(source: &str, error: &Error) {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{source:?}");
    let message = error.message();
    let Some(text) = source.strip_prefix('=') else {
        assert_eq!(message, {
            let shown = match source.char_indices().nth(40) {
                Some((at, _)) => q(&format!("{}…", &source[..at])),
                None => q(source),
            };
            format!("{shown} isn't an expression, which starts with =")
        });
        return;
    };
    if text.len() > MAX_BYTES {
        assert!(
            message.ends_with(&format!(
                " is {} bytes, more than the 1000 an expression may be",
                text.len()
            )),
            "{message}"
        );
        return;
    }
    let quoted = format!("{} ", q(source));
    let rest = message
        .strip_prefix(&quoted)
        .unwrap_or_else(|| panic!("{message:?} doesn't quote {source:?}"));
    let chars: Vec<char> = text.chars().collect();
    let column_after = |s: &str, from: &str| -> usize {
        s.split(from)
            .nth(1)
            .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|d| d.parse().ok())
            .unwrap_or_else(|| panic!("no column in {message:?}"))
    };
    let at = |column: usize| -> &str {
        assert!(column >= 1 && column <= text.len() + 1, "{message:?}");
        &text[column - 1..]
    };
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    if let Some(has) = rest.strip_prefix("has ") {
        let column = column_after(has, " at column ");
        let c = chars[column - 1];
        assert!(
            has.starts_with(&format!("{} at column {column}", named(c))),
            "{message:?}"
        );
        assert!(
            !(c.is_ascii_alphanumeric() || " _.+-*/^(),".contains(c)),
            "{message:?}"
        );
        assert!(
            chars[..column - 1]
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || " _.+-*/^(),".contains(*c)),
            "not the first: {message:?}"
        );
    } else if let Some(cant) = rest.strip_prefix("can't be read at column ") {
        let column = column_after(rest, "at column ");
        let what = cant.split_once(": ").unwrap().1;
        let here = at(column);
        let starts = |token: &str| {
            assert!(
                here.starts_with(token),
                "{message:?}: {here:?} isn't {token:?}"
            );
        };
        if what == "nothing after =" {
            assert!(
                column == 1 && text.trim_matches(' ').is_empty(),
                "{message:?}"
            );
        } else if let Some(token) = what.strip_prefix("nothing after ") {
            // At the end, the last token before it the one named.
            assert_eq!(column, text.len() + 1, "{message:?}");
            assert!(text.trim_end_matches(' ').ends_with(token), "{message:?}");
        } else if what == "an unclosed parenthesis" {
            starts("(");
        } else if what == "a ) with nothing open" {
            starts(")");
        } else if what == "a comma outside a function's arguments" {
            starts(",");
        } else if what == "a point that starts no number" {
            starts(".");
        } else if let Some(after) = what.strip_prefix("^ after the unit ") {
            starts("^");
            let unit = after.split_once(' ').unwrap().0;
            let before = text[..column - 1].trim_end_matches(' ');
            assert!(
                before.ends_with(unit) && starts_a_word(text, before.len() - unit.len() + 1),
                "{message:?}"
            );
        } else if what.starts_with("a unit after") {
            assert!(
                UNITS.iter().any(|u| here.starts_with(u)
                    && !here.as_bytes().get(u.len()).is_some_and(|b| is_word(*b))),
                "{message:?}"
            );
        } else if let Some(function) = what
            .split_once(" without its arguments: write ")
            .map(|(function, _)| function)
        {
            starts(function);
            assert!(FUNCTIONS.iter().any(|(f, _)| *f == function), "{message:?}");
        } else if let Some(token) = what
            .strip_suffix(" where an operator should be")
            .or_else(|| what.strip_suffix(" where a value should be"))
        {
            starts(token.strip_prefix("the number ").unwrap_or(token));
        } else if let Some((function, _)) = what.split_once(" takes ") {
            starts(function);
        } else {
            panic!("an unknown refusal: {message:?}");
        }
    } else if let Some(reads) = rest.strip_prefix("reads ") {
        let (word, after) = reads.split_once(" at column ").unwrap();
        let column = column_after(reads, " at column ");
        assert!(after.contains("which is reserved ("), "{message:?}");
        assert!(at(column).starts_with(word), "{message:?}");
        let bytes = text.as_bytes();
        assert!(starts_a_word(text, column), "{message:?}");
        assert!(
            !bytes
                .get(column - 1 + word.len())
                .is_some_and(|b| is_word(*b)),
            "{message:?}"
        );
        assert!(is_reserved(word), "{message:?}");
    } else if let Some(calls) = rest.strip_prefix("calls ") {
        let (name, after) = calls.split_once(" at column ").unwrap();
        let column = column_after(calls, " at column ");
        assert!(
            after.ends_with(", which no function is named"),
            "{message:?}"
        );
        let here = at(column);
        assert!(here.starts_with(name), "{message:?}");
        assert!(starts_a_word(text, column), "{message:?}");
        assert!(
            here[name.len()..].trim_start_matches(' ').starts_with('('),
            "{message:?}"
        );
        assert!(!is_reserved(name), "{message:?}");
    } else if let Some(writes) = rest.strip_prefix("writes ") {
        let spelled = writes.split_once(", ").unwrap().0;
        assert!(text.contains(spelled), "{message:?}");
    } else if let Some(nests) = rest.strip_prefix("nests ") {
        let depth: usize = nests.split(' ').next().unwrap().parse().unwrap();
        assert!(depth > MAX_DEPTH, "{message:?}");
    } else if let Some(written) = rest.strip_prefix("would be written in ") {
        let bytes: usize = written.split(' ').next().unwrap().parse().unwrap();
        assert!(bytes > MAX_BYTES, "{message:?}");
    } else {
        panic!("an unknown refusal: {message:?}");
    }
}

/// Whether a word starts at `column` of `text`, scanning it from the start by the grammar
/// (section 2.1): a number is `digits [. [digits]] [e [sign] digits]` or `. digits [e [sign]
/// digits]`, its exponent taken only where digits follow, and a word a letter or `_`, then
/// letters, digits, and `_`; anything else is one byte. So a word starts where a number
/// ends (`1mod` is 1 and mod, `2e` 2 and e, `1.e1e` 1.e1 and e), never inside a number's
/// exponent (`1e-30`) or inside a word (`x1mod`, `1w1PI`).
fn starts_a_word(text: &str, column: usize) -> bool {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from.min(bytes.len())..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut at = 0;
    while at < bytes.len() {
        let b = bytes[at];
        if b.is_ascii_alphabetic() || b == b'_' {
            if at + 1 == column {
                return true;
            }
            at += bytes[at..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                .count();
        } else if b.is_ascii_digit() || (b == b'.' && digits(at + 1) > 0) {
            at += digits(at);
            if bytes.get(at) == Some(&b'.') {
                at += 1 + digits(at + 1);
            }
            if matches!(bytes.get(at), Some(b'e' | b'E')) {
                let sign = usize::from(matches!(bytes.get(at + 1), Some(b'+' | b'-')));
                let exponent = digits(at + 1 + sign);
                if exponent > 0 {
                    at += 1 + sign + exponent;
                }
            }
        } else {
            at += 1;
        }
    }
    false
}

/// The word starts the property checks against, by hand: a word glued to a number starts
/// where the number ends, and never inside a word.
#[test]
fn a_word_starts_after_a_number_or_no_word_never_inside_one() {
    for (text, column) in [
        ("1PI", 2),
        ("1mod", 2),
        ("1e31mm", 5),
        ("1.e1e", 5),
        ("mod", 1),
        ("2 * mod", 5),
        ("(mod", 2),
        ("1E5x", 4),
        (".5e", 3),
        ("1w1PI", 2),
        ("1e+x", 2),
    ] {
        assert!(starts_a_word(text, column), "{text} at {column}");
    }
    for (text, column) in [
        ("12abc", 4),
        ("x1mod", 3),
        ("_mod", 2),
        ("ab", 2),
        ("1e31mm", 6),
        ("1e+1", 2),
        ("1e-30", 2),
        ("1.e-5", 3),
        ("1w1PI", 4),
        ("1atan2PI", 7),
        ("1.ew1PI", 6),
        ("12a3b", 5),
        ("1+", 2),
    ] {
        assert!(!starts_a_word(text, column), "{text} at {column}");
    }
}

/// An evaluation refusal's column, if it has one, is on an operator, a function's name, or a
/// unit word.
fn failure_points_at_an_operation(source: &str, error: &Error) {
    let message = error.message();
    let quoted = format!("{} ", q(source));
    assert!(message.starts_with(&quoted), "{message:?}");
    let rest = &message[quoted.len()..];
    let Some((_, after)) = rest.rsplit_once(" at column ") else {
        return;
    };
    let column: usize = after
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let text = &source[1..];
    let here = &text[column - 1..];
    let c = here.chars().next().unwrap();
    assert!(
        "+-*/^".contains(c) || c.is_ascii_lowercase(),
        "{message:?} points at {here:?}"
    );
}

/// Openers of every kind the depth counts, and how many levels each opens.
const OPENERS: [&str; 10] = [
    "-",
    "(",
    "abs(",
    "1^",
    "- (",
    "max(1, ",
    "(1 mm) ^ ",
    "abs(1) ^ ",
    "1 ^ -",
    "abs(-",
];
const OPENERS_DEPTH: [usize; 10] = [1, 1, 1, 1, 2, 1, 1, 1, 2, 2];

/// Finite values at the f64s' edges.
const EXTREMES: [f64; 12] = [
    0.0,
    -0.0,
    5e-324,
    -5e-324,
    f64::MIN_POSITIVE,
    1e-300,
    1.0,
    -1.0,
    1e300,
    -1e300,
    f64::MAX,
    f64::MIN,
];

proptest! {
    #![proptest_config(config(3000))]

    /// Every print re-reads to the tree it was printed from and prints itself (section 3.3),
    /// with the same value, names, and settled values.
    #[test]
    fn every_print_reads_back_to_its_tree_and_prints_itself(text in expression()) {
        round_trips(&format!("={text}"));
    }

    /// Any text of hostile fragments: no panic; a refusal at the column of what it names;
    /// anything read round-trips, and evaluates and settles without a panic, each refusal's
    /// column on an operation.
    #[test]
    fn hostile_text_reads_or_is_refused_where_it_goes_wrong(
        fragments in prop::collection::vec(prop::sample::select(FRAGMENTS.to_vec()), 0..90),
        equals in prop::bool::weighted(0.95),
    ) {
        let source = format!("{}{}", if equals { "=" } else { "" }, fragments.concat());
        match Expression::parse(&source) {
            Err(error) => refusal_points_at_what_it_names(&source, &error),
            Ok(read) => {
                round_trips(&source);
                if let Err(error) = read.evaluate(&names_scope()[..]) {
                    failure_points_at_an_operation(&source, &error);
                }
                for kind in FIELDS {
                    let _ = read.settle(&names_scope()[..], kind, "x");
                }
            }
        }
    }

    /// Openers of each kind, in any order, any number: at most 64 read and evaluate to ±1;
    /// more are refused naming exactly how many.
    #[test]
    fn any_mix_of_openers_nests_exactly_as_many_deep(
        openers in prop::collection::vec(prop::sample::select(OPENERS.to_vec()), 0..90),
    ) {
        let open = |o: &str| o.matches('(').count() - o.matches(')').count();
        let closing: usize = openers.iter().map(|o| open(o)).sum();
        let source = format!("={}1{}", openers.concat(), ")".repeat(closing));
        let depth: usize = openers
            .iter()
            .map(|o| OPENERS_DEPTH[OPENERS.iter().position(|x| x == o).unwrap()])
            .sum();
        match Expression::parse(&source) {
            Ok(read) => {
                prop_assert!(depth <= MAX_DEPTH, "{} read", source);
                // Every level is 1 or -1 of some unit, or refused for its unit; never a panic.
                if let Ok(v) = read.evaluate(NONE) {
                    prop_assert!(v.value.abs() == 1.0, "{}: {:?}", source, v);
                }
            }
            Err(error) => {
                prop_assert!(depth > MAX_DEPTH, "{}: {}", source, error.message());
                prop_assert_eq!(
                    error.message(),
                    format!("{} nests {depth} deep, more than the 64 an expression may", q(&source))
                );
            }
        }
    }

    /// Parameters at the edges of the f64s, of each kind, through generated texts: no panic,
    /// and every value given is finite (section 2.4: every result that isn't finite refused).
    #[test]
    fn extreme_parameters_give_finite_values_or_refusals(
        text in expression(),
        values in prop::collection::vec(prop::sample::select(EXTREMES.to_vec()), 8),
    ) {
        let source = format!("={text}");
        let Ok(read) = Expression::parse(&source) else {
            return Ok(());
        };
        let scope: Vec<(&str, Quantity)> = names_scope()
            .into_iter()
            .zip(values)
            .map(|((name, q), v)| (name, Quantity::new(v, q.unit)))
            .collect();
        if let Ok(q) = read.evaluate(&scope[..]) {
            prop_assert!(q.value.is_finite(), "{}: {:?}", source, q);
        }
        for kind in FIELDS {
            if let Ok(Settled::Number(v)) = read.settle(&scope[..], kind, "x") {
                prop_assert!(v.is_finite(), "{}: {}", source, v);
            }
        }
    }
}
