//! Hostile input for the expression language's refusal words (M7.2's first item,
//! docs/design/m7.0-parameters.md, section 4): every parse refusal's `{what}` from section
//! 4.1's closed list and at the column of what it names, the reserved row only where Fable's
//! ruling of 2026-12-19 puts it, each reserved word's suggestion, `nothing after {token}`
//! at every token that can end a text, and `{value}` and `{unit}` at their edges (signed
//! zeros, lengths and angles that round to zero or pass the field's integer, every exponent
//! sign, the i32 ends). Expected words are the design's, written out by hand.

use proptest::prelude::*;
use silico_core::Error;
use silico_core::expr::{Expression, Field, Quantity, Settled, Unit};

const UNITS: [&str; 7] = ["mm", "cm", "m", "in", "ft", "deg", "rad"];
/// Each function and the arguments it takes, 0 for two or more.
const FUNCTIONS_ARITY: [(&str, usize); 19] = [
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
const FUNCTIONS: [&str; 19] = [
    "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "sqrt", "abs", "min", "max", "floor",
    "ceil", "round", "exp", "ln", "log10", "pow", "hypot",
];
const KEPT: [&str; 10] = [
    "e", "tau", "log", "true", "false", "if", "and", "or", "not", "mod",
];

fn q(text: &str) -> String {
    silico_core::command::quoted(text)
}

fn unread(source: &str) -> Error {
    match Expression::parse(source) {
        Ok(e) => panic!("{source:?} read, as {:?}", e.canonical()),
        Err(error) => error,
    }
}

/// `source`'s refusal, which must be `can't be read at column {column}: {what}`, with no
/// suggestion.
fn token(source: &str, column: usize, what: &str) {
    let error = unread(source);
    assert_eq!(
        error.message(),
        format!("{} can't be read at column {column}: {what}", q(source)),
        "{source}"
    );
    assert_eq!(error.suggestion(), None, "{source}");
}

/// `source`'s refusal, which must be the reserved row, `{word}` at `column`.
fn reserved(source: &str, word: &str, column: usize, what: &str, suggestion: Option<&str>) {
    let error = unread(source);
    assert_eq!(
        error.message(),
        format!(
            "{} reads {word} at column {column}, which is reserved ({what})",
            q(source)
        ),
        "{source}"
    );
    assert_eq!(error.suggestion(), suggestion, "{source}");
}

fn scope() -> Vec<(&'static str, Quantity)> {
    vec![
        ("width", Quantity::length(40.0)),
        ("n", Quantity::number(3.0)),
        ("theta", Quantity::angle(30.0)),
        // A length and an angle a document can't write (finer than a nanometre and a
        // nanodegree): as the refusals write a value, a length rounded to the nanometre.
        ("sliver", Quantity::length(4e-7)),
        ("tilt", Quantity::angle(-4e-10)),
        (
            "square",
            Quantity::new(
                -4.0,
                Unit {
                    length: 2,
                    angle: 0,
                },
            ),
        ),
    ]
}

/// `source` settled at a field `x` of `kind`: its refusal's message and cause.
fn settle_refused(source: &str, kind: Field) -> (String, Option<String>) {
    let e = Expression::parse(source).unwrap_or_else(|e| panic!("{source}: {}", e.message()));
    match e.settle(&scope()[..], kind, "x") {
        Ok(v) => panic!("{source} settled, as {v:?}"),
        Err(error) => (error.message().to_owned(), error.cause().map(str::to_owned)),
    }
}

fn evaluate_refused(source: &str) -> String {
    let e = Expression::parse(source).unwrap_or_else(|e| panic!("{source}: {}", e.message()));
    match e.evaluate(&scope()[..]) {
        Ok(v) => panic!("{source} evaluated, as {v:?}"),
        Err(error) => error.message().to_owned(),
    }
}

// ------------------------------------------------------------- nothing after

/// Every token a text can end on where a value should follow: `nothing after {token}`, at
/// the column after the text's last character, trailing spaces counted; an empty text or
/// one of spaces `nothing after =` at column 1.
#[test]
fn a_text_ending_where_a_value_should_be_names_its_last_token() {
    for (source, column, last) in [
        ("=", 1, "="),
        ("=     ", 1, "="),
        ("=-", 2, "-"),
        ("=--", 3, "-"),
        ("=1 +", 4, "+"),
        ("=1 -", 4, "-"),
        ("=1 *", 4, "*"),
        ("=1 /", 4, "/"),
        ("=2 ^", 4, "^"),
        ("=2 ^ -", 6, "-"),
        ("=(", 2, "("),
        ("=((", 3, "("),
        ("=sin(", 5, "("),
        ("=min(1,", 7, ","),
        ("=min(1, 2,   ", 13, ","),
        ("=width *   ", 11, "*"),
        ("=(1 mm) +", 9, "+"),
    ] {
        token(source, column, &format!("nothing after {last}"));
    }
}

// --------------------------------------------------------- where a value/operator

/// A token that is no value where a value should be: `{token} where a value should be`;
/// a number, a `(`, or a word where an operator should be: `{token} where an operator
/// should be`, a number as `the number {as written}`.
#[test]
fn a_token_out_of_place_is_named_by_its_place() {
    for (source, column, what) in [
        ("=)", 1, ") where a value should be"),
        ("=,", 1, ", where a value should be"),
        ("=*2", 1, "* where a value should be"),
        ("=^2", 1, "^ where a value should be"),
        ("=1 + * 2", 5, "* where a value should be"),
        ("=min(1, )", 8, ") where a value should be"),
        ("=sin(,1)", 5, ", where a value should be"),
        ("=2 3", 3, "the number 3 where an operator should be"),
        ("=2 .5", 3, "the number .5 where an operator should be"),
        ("=2 1e3", 3, "the number 1e3 where an operator should be"),
        ("=2 (3)", 3, "( where an operator should be"),
        ("=pi(2)", 3, "( where an operator should be"),
        ("=2 mm (3)", 6, "( where an operator should be"),
        ("=sin(1 deg)(2)", 11, "( where an operator should be"),
        ("=2 width", 3, "width where an operator should be"),
        ("=width sin", 7, "sin where an operator should be"),
        ("=2 pi", 3, "pi where an operator should be"),
        ("=2 sin(30 deg)", 3, "sin where an operator should be"),
        ("=1)", 2, "a ) with nothing open"),
        ("=(1))", 4, "a ) with nothing open"),
        ("=1, 2", 2, "a comma outside a function's arguments"),
        ("=(1, 2)", 3, "a comma outside a function's arguments"),
    ] {
        token(source, column, what);
    }
}

/// A lower-case function's name with no `(` after it, where a value should be.
#[test]
fn a_functions_name_alone_asks_for_its_arguments() {
    for name in FUNCTIONS {
        for (source, column) in [
            (format!("={name}"), 1),
            (format!("={name} + 1"), 1),
            (format!("=2 * {name}"), 5),
            (format!("=-{name}"), 2),
            (format!("=({name})"), 2),
            (format!("=2 ^ {name}"), 5),
            (format!("=min({name}, 1)"), 5),
            (format!("={name} 30 deg"), 1),
        ] {
            token(
                &source,
                column,
                &format!("{name} without its arguments: write {name}(…)"),
            );
        }
    }
}

/// A unit after `pi`, wherever `pi` is the last atom read: `write pi * 1 {word}`, which
/// reads.
#[test]
fn a_unit_after_pi_suggests_a_product_that_reads() {
    for unit in UNITS {
        for (source, column) in [
            (format!("=pi {unit}"), 4),
            (format!("=-pi {unit}"), 5),
            (format!("=2 ^ pi {unit}"), 8),
            (format!("=(2 * pi {unit})"), 9),
            (format!("=min(pi {unit}, 1)"), 8),
        ] {
            token(
                &source,
                column,
                &format!("a unit after pi: write pi * 1 {unit}"),
            );
        }
        let fixed = format!("=pi * 1 {unit}");
        assert!(Expression::parse(&fixed).is_ok(), "{fixed}");
    }
}

/// Arity in section 4.1's words: `{fn} takes {k}, and has {m}`, `{k}` `1 argument`,
/// `2 arguments`, or `2 or more arguments`, `{m}` a bare count.
#[test]
fn arity_is_worded_with_its_counts() {
    for (source, what) in [
        ("=sin()", "sin takes 1 argument, and has 0"),
        ("=sin(1, 2)", "sin takes 1 argument, and has 2"),
        ("=atan2(1)", "atan2 takes 2 arguments, and has 1"),
        ("=pow(1, 2, 3)", "pow takes 2 arguments, and has 3"),
        ("=min()", "min takes 2 or more arguments, and has 0"),
        ("=max(1)", "max takes 2 or more arguments, and has 1"),
    ] {
        token(source, 1, what);
    }
}

// --------------------------------------------------------------- reserved row

/// Each reserved row in its words: a kept word in any case with its own hint, a grammar
/// word in another case suggesting its lower case, a lower-case unit word where a value
/// should be with none.
#[test]
fn the_reserved_row_and_its_suggestions() {
    let exp = Some("write exp(1)");
    let log = Some("write ln for the natural log, or log10 for base 10");
    for (source, word, column, what, suggestion) in [
        ("=2 * e", "e", 5, "not a constant", exp),
        ("=2 * E", "E", 5, "not a constant", exp),
        ("=E(1)", "E", 1, "not a constant", exp),
        ("=2 e", "e", 3, "not a constant", exp),
        ("=TAU", "TAU", 1, "not a constant", Some("write 2 * pi")),
        ("=log(3)", "log", 1, "not a function", log),
        ("=LOG(3)", "LOG", 1, "not a function", log),
        ("=2 Log", "Log", 3, "not a function", log),
        ("=2 mod 3", "mod", 3, "kept for later", None),
        ("=TRUE", "TRUE", 1, "kept for later", None),
        ("=If(1)", "If", 1, "kept for later", None),
        ("=MM", "MM", 1, "a unit", Some("write mm")),
        ("=2 MM", "MM", 3, "a unit", Some("write mm")),
        ("=2 mm Deg", "Deg", 6, "a unit", Some("write deg")),
        ("=mm", "mm", 1, "a unit", None),
        ("=mm(2)", "mm", 1, "a unit", None),
        ("=1 + deg", "deg", 5, "a unit", None),
        ("=SIN", "SIN", 1, "a function", Some("write sin")),
        ("=Sqrt(4)", "Sqrt", 1, "a function", Some("write sqrt")),
        ("=Log10(100)", "Log10", 1, "a function", Some("write log10")),
        ("=2 aTaN2", "aTaN2", 3, "a function", Some("write atan2")),
        ("=Pi", "Pi", 1, "the constant pi", Some("write pi")),
        ("=2 PI", "PI", 3, "the constant pi", Some("write pi")),
    ] {
        reserved(source, word, column, what, suggestion);
    }
}

/// A reserved row's `write {lower case}` followed as written, the word replaced at its
/// column: what the text that results gives, by hand for each kind of word and each place,
/// so a suggestion never sends an agent round to the same refusal. (Some places refuse the
/// lower case too, as section 4.1 routes it: a known dead end, written down.)
#[test]
fn a_reserved_rows_suggestion_followed_gives_what_its_place_gives() {
    let mut words: Vec<String> = Vec::new();
    for w in UNITS.iter().chain(FUNCTIONS.iter()).chain(["pi"].iter()) {
        words.push(w.to_uppercase());
        let mut first = w.to_string();
        first.replace_range(..1, &w[..1].to_uppercase());
        words.push(first);
    }
    let mut tried = 0;
    for word in &words {
        for (prefix, suffix) in [
            ("", ""),
            ("2 ", ""),
            ("1 + ", ""),
            ("", "(1)"),
            ("width ", ""),
        ] {
            let source = format!("={prefix}{word}{suffix}");
            let error = unread(&source);
            let Some(suggestion) = error.suggestion() else {
                panic!("{source}: {} has no suggestion", error.message())
            };
            // `M` is told metres or arc minutes, FreeCAD's `M` (Fable, 2026-12-19); its
            // metres followed as the others' lower case is.
            let lower = if word == "M" {
                assert_eq!(
                    suggestion, "write m for metres, or (… / 60) deg for arc minutes",
                    "{source}"
                );
                "m"
            } else {
                suggestion
                    .strip_prefix("write ")
                    .unwrap_or_else(|| panic!("{source}: {suggestion}"))
            };
            assert_eq!(lower, word.to_lowercase(), "{source}");
            let followed = format!("={prefix}{lower}{suffix}");
            let column = prefix.len() + 1;
            let unit = UNITS.contains(&lower);
            let pi = lower == "pi";
            let arity = FUNCTIONS_ARITY
                .iter()
                .find(|(f, _)| *f == lower)
                .map(|(_, n)| *n);
            let reserved_unit =
                format!("reads {lower} at column {column}, which is reserved (a unit)");
            let bare =
                format!("at column {column}: {lower} without its arguments: write {lower}(…)");
            let operator = format!("at column {column}: {lower} where an operator should be");
            // `None` that it reads; else the words its refusal holds.
            let expected: Option<String> = match (prefix, suffix) {
                ("", "") | ("1 + ", "") if unit => Some(reserved_unit),
                ("", "") | ("1 + ", "") if pi => None,
                ("", "") | ("1 + ", "") => Some(bare),
                ("2 ", "") if unit => None,
                ("2 ", "") => Some(operator),
                ("", "(1)") if unit => Some(reserved_unit),
                ("", "(1)") if pi => Some("at column 3: ( where an operator should be".to_owned()),
                ("", "(1)") if arity == Some(1) => None,
                ("", "(1)") => Some(format!("at column 1: {lower} takes")),
                ("width ", "") if unit => Some("at column 7: a unit after a name".to_owned()),
                ("width ", "") => Some(format!("at column 7: {lower} where an operator should be")),
                other => panic!("{other:?}"),
            };
            match (expected, Expression::parse(&followed)) {
                (None, Ok(_)) => {}
                (None, Err(again)) => panic!("{followed}: {}", again.message()),
                (Some(words), Ok(_)) => panic!("{followed} read; expected {words}"),
                (Some(words), Err(again)) => {
                    assert!(
                        again.message().contains(&words),
                        "{followed}: {}",
                        again.message()
                    );
                    // Never the suggestion it came from.
                    assert_ne!(again.suggestion(), Some(suggestion), "{followed}");
                }
            }
            tried += 1;
        }
    }
    assert!(tried > 200, "{tried}");
}

// --------------------------------------------------------- {value} and {unit}

/// `{value}` at its edges: a length or an angle rounded as the document writes it (a
/// signed zero and a value finer than its resolution `0`), past the field's integer its
/// shortest round trip, a value with no unit its shortest round trip (`-0` as given), and
/// any other unit its shortest round trip then its exponents.
#[test]
fn values_at_their_edges_in_refusals() {
    for (source, message) in [
        (
            "=(0 mm) ^ -1",
            "raises 0 mm to -1 at column 8, outside its domain",
        ),
        (
            "=(-0 mm) ^ -1",
            "raises 0 mm to -1 at column 9, outside its domain",
        ),
        (
            "=pow(0 deg, -2)",
            "raises 0° to -2 at column 1, outside its domain",
        ),
        (
            "=pow(-0 deg, -2)",
            "raises 0° to -2 at column 1, outside its domain",
        ),
        (
            "=(0 mm * 1 mm) ^ -1",
            "raises 0 mm^2 to -1 at column 15, outside its domain",
        ),
        (
            "=(-8) ^ 0.5",
            "raises -8 to 0.5 at column 6, outside its domain",
        ),
        (
            "=(-0) ^ -1",
            "raises -0 to -1 at column 6, outside its domain",
        ),
        (
            "=atan2(0 mm, -0 mm)",
            "takes the atan2 of 0 mm and 0 mm, outside its domain",
        ),
        (
            "=atan2(0, 0 deg)",
            "takes the atan2 of 0° and 0°, outside its domain",
        ),
        (
            "=atan2(0 / (1 mm), 0 / (1 mm))",
            "takes the atan2 of 0 mm^-1 and 0 mm^-1, outside its domain",
        ),
        (
            "=sqrt(square)",
            "takes the sqrt of -4 mm^2, outside its domain",
        ),
        (
            "=sqrt(-4 deg * 1 deg)",
            "takes the sqrt of -4 deg^2, outside its domain",
        ),
        ("=ln(-0)", "takes the ln of -0, outside its domain"),
    ] {
        let got = evaluate_refused(source);
        assert_eq!(got, format!("{} {message}", q(source)), "{source}");
    }
}

/// A value in a cause and in `beyond`: a parameter finer than the document's resolution
/// rounded as the document would write it, the result likewise; an angle with `°` and no
/// space; a result past the field's integer as its shortest round trip.
#[test]
fn values_in_causes_and_beyond() {
    let (_, cause) = settle_refused("=sliver", Field::Angle);
    assert_eq!(
        cause.as_deref(),
        Some("\"=sliver\" is 0 mm, from sliver = 0 mm")
    );
    let (_, cause) = settle_refused("=tilt", Field::Length);
    assert_eq!(cause.as_deref(), Some("\"=tilt\" is 0°, from tilt = 0°"));
    // A tie at the seventh decimal goes to even, as the document rounds: 40 / 5120 is
    // 0.0078125 exactly, 0.007812 to the nanometre (half away from zero would give 0.007813).
    let (_, cause) = settle_refused("=width / 5120", Field::Angle);
    assert_eq!(
        cause.as_deref(),
        Some("\"=width / 5120\" is 0.007812 mm, from width = 40 mm")
    );
    // An angle to the nanodegree, 9 decimals, not a length's 6: 30 / 7 is
    // 4.28571428571…, 4.285714286 to 9 decimals.
    let (_, cause) = settle_refused("=theta / 7", Field::Length);
    assert_eq!(
        cause.as_deref(),
        Some("\"=theta / 7\" is 4.285714286°, from theta = 30°")
    );
    let (message, cause) = settle_refused("=theta * 1e20", Field::Angle);
    assert_eq!(
        message,
        "\"=theta * 1e20\" is 3e21°, beyond what x can hold"
    );
    assert_eq!(
        cause.as_deref(),
        Some("\"=theta * 1e20\" is 3e21°, from theta = 30°")
    );
    let (message, _) = settle_refused("=-1e30 mm", Field::Length);
    assert_eq!(message, "\"=-1e30 mm\" is -1e30 mm, beyond what x can hold");
    // 2^63 nanometres is one past the field's integer: 9223372036854.775808 mm rounds to an
    // f64 whose nanometres pass it.
    let (message, _) = settle_refused("=9223372036854.777 mm", Field::Length);
    assert_eq!(
        message,
        "\"=9223372036854.777 mm\" is 9223372036854.777 mm, beyond what x can hold"
    );
    // Just inside, the document's writing: 9223372036854.775 mm's f64 is
    // 9223372036854.775390625, 9223372036854775391 nm, written to the nanometre.
    let e = Expression::parse("=9223372036854.775 mm").unwrap();
    match e.settle(&scope()[..], Field::Length, "x") {
        Ok(Settled::Length(l)) => assert_eq!(l.to_string(), "9223372036854.775391"),
        other => panic!("{other:?}"),
    }
    let (_, cause) = settle_refused("=(9223372036854.775 mm) / n", Field::Angle);
    assert_eq!(
        cause.as_deref(),
        Some("\"=(9223372036854.775 mm) / n\" is 3074457345618.258301 mm, from n = 3")
    );
}

/// `{unit}` never an area or a volume, every sign of each exponent, and the i32 ends.
#[test]
fn units_in_words_at_every_sign_and_the_i32_ends() {
    for (source, unit) in [
        ("=width * width", "a quantity in mm^2"),
        ("=width * width * width", "a quantity in mm^3"),
        ("=1 / width", "a quantity in mm^-1"),
        ("=theta * theta", "a quantity in deg^2"),
        ("=width * theta", "a quantity in mm deg"),
        ("=theta / width", "a quantity in mm^-1 deg"),
        ("=width / theta", "a quantity in mm deg^-1"),
        ("=1 / width / theta", "a quantity in mm^-1 deg^-1"),
        ("=(1 mm) ^ 2147483647", "a quantity in mm^2147483647"),
        (
            "=(1 mm) ^ -2147483647 / (1 mm)",
            "a quantity in mm^-2147483648",
        ),
    ] {
        let (message, _) = settle_refused(source, Field::Length);
        assert_eq!(
            message,
            format!("{} is {unit}, and x is a length", q(source)),
            "{source}"
        );
    }
    // The i32's least exponent raised by -1 overflows at the `^`, never wraps.
    let got = evaluate_refused("=((1 mm) ^ -2147483647 / (1 mm)) ^ -1");
    assert!(got.ends_with("overflows at column 33"), "{got}");
    for (source, words) in [
        (
            "=width + width * width",
            "adds a quantity in mm^2 to a length at column 7",
        ),
        (
            "=1 / width - theta",
            "subtracts an angle from a quantity in mm^-1 at column 11",
        ),
        (
            "=min(width * width, width)",
            "compares a quantity in mm^2 with a length at column 1",
        ),
        (
            "=hypot(theta, width)",
            "takes the hypot of an angle and a length at column 1",
        ),
        (
            "=atan2(n, width)",
            "takes the atan2 of a number with no unit and a length at column 1",
        ),
        ("=sqrt(width)", "takes the square root of a length"),
        ("=exp(width * width)", "takes the exp of a quantity in mm^2"),
        (
            "=2 ^ (1 mm * 1 deg)",
            "raises to a quantity in mm deg at column 3: an exponent has no unit",
        ),
        (
            "=(width * width) ^ 0.5",
            "raises a quantity in mm^2 to 0.5, which isn't whole",
        ),
    ] {
        let got = evaluate_refused(source);
        assert_eq!(got, format!("{} {words}", q(source)), "{source}");
        assert!(
            !got.contains("an area") && !got.contains("a volume"),
            "{got}"
        );
    }
}

// ------------------------------------------------------- the closed list, generated

/// The words generated texts are made of: every kind of token, reserved words in several
/// cases, names, and numbers.
const VOCABULARY: [&str; 41] = [
    "M", "sin", "SIN", "Sin", "atan2", "min", "pi", "PI", "Pi", "mm", "MM", "in", "IN", "deg",
    "Deg", "m", "e", "E", "log", "LOG", "tau", "mod", "true", "False", "width", "w_2", "1", "2.5",
    ".5", "1e3", ".", "(", ")", ",", "+", "-", "*", "/", "^", "(", ")",
];

/// The text after `=` from `column`.
fn from(text: &str, column: usize) -> &str {
    text.get(column - 1..).unwrap_or("")
}

/// Whether `text` starts with the word `word`, whole.
fn starts_with_word(text: &str, word: &str) -> bool {
    text.starts_with(word)
        && !text[word.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn reserved_word(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    UNITS.contains(&lower.as_str())
        || FUNCTIONS.contains(&lower.as_str())
        || lower == "pi"
        || KEPT.contains(&lower.as_str())
}

/// A token as `{token}` names it, found at the start of `text`.
fn token_named(text: &str, named: &str) -> bool {
    match named.strip_prefix("the number ") {
        Some(number) => text.starts_with(number),
        None if named.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') => {
            starts_with_word(text, named)
        }
        None => text.starts_with(named),
    }
}

/// Whether `what`, a refusal's `{what}` at `column` of `text` (after `=`), is one of
/// section 4.1's closed list, and names what is at its column.
fn closed_list(text: &str, column: usize, what: &str) -> Result<(), String> {
    let here = from(text, column);
    let exact = [
        "a unit after a unit",
        "an unclosed parenthesis",
        "a comma outside a function's arguments",
        "a point that starts no number",
    ];
    if exact.contains(&what) {
        return Ok(());
    }
    if what == "nothing after =" {
        return (text.trim().is_empty() && column == 1)
            .then_some(())
            .ok_or("nothing after = with something after".to_owned());
    }
    if what == "a ) with nothing open" {
        return here
            .starts_with(')')
            .then_some(())
            .ok_or("no ) at its column".to_owned());
    }
    if let Some(last) = what.strip_prefix("nothing after ") {
        let trimmed = text.trim_end();
        return (trimmed.ends_with(last)
            && column == text.len() + 1
            && ["+", "-", "*", "/", "^", "(", ","].contains(&last))
        .then_some(())
        .ok_or(format!("nothing after {last}, the text ending {trimmed:?}"));
    }
    if let Some(unit) = what.strip_prefix("a unit after pi: write pi * 1 ") {
        return (UNITS.contains(&unit) && starts_with_word(here, unit))
            .then_some(())
            .ok_or("a unit after pi, at no such unit".to_owned());
    }
    if let Some(rest) = what.strip_prefix("a unit after a name: write ") {
        let (name, unit) = rest
            .strip_suffix(", or give the parameter the unit")
            .and_then(|r| r.split_once(" * 1 "))
            .ok_or("a unit after a name, worded otherwise")?;
        return (UNITS.contains(&unit) && starts_with_word(here, unit) && !reserved_word(name))
            .then_some(())
            .ok_or(format!("a unit after the name {name}"));
    }
    if let Some((name, _)) = what.split_once(" without its arguments: write ") {
        let after = here.get(name.len()..).unwrap_or("").trim_start();
        return (FUNCTIONS.contains(&name)
            && starts_with_word(here, name)
            && what == format!("{name} without its arguments: write {name}(…)")
            && !after.starts_with('('))
        .then_some(())
        .ok_or(format!("{name} without its arguments"));
    }
    if let Some((name, rest)) = what.split_once(" takes ") {
        let (k, m) = rest
            .split_once(", and has ")
            .ok_or("takes, worded otherwise")?;
        return (FUNCTIONS.contains(&name)
            && starts_with_word(here, name)
            && ["1 argument", "2 arguments", "2 or more arguments"].contains(&k)
            && m.parse::<usize>().is_ok())
        .then_some(())
        .ok_or(format!("{name} takes {k}, and has {m}"));
    }
    if let Some(rest) = what.strip_prefix("^ after the unit ") {
        let word = rest.split(' ').next().unwrap_or("");
        let words = format!(
            "{word} reads two ways: put the value and its unit in parentheses to raise both, as \
             in (5 {word}) ^ 2, or raise the unit alone, as in 5 * (1 {word}) ^ 2"
        );
        return (rest == words && here.starts_with('^') && UNITS.contains(&word))
            .then_some(())
            .ok_or("^ after a unit, worded otherwise".to_owned());
    }
    if let Some(named) = what.strip_suffix(" where a value should be") {
        // A word where a value should be is a name, a call, or a reserved row's: never this.
        return (["+", "*", "/", "^", ")", ","].contains(&named) && token_named(here, named))
            .then_some(())
            .ok_or(format!("{named} where a value should be"));
    }
    if let Some(named) = what.strip_suffix(" where an operator should be") {
        let word = named.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        // A kept word, or a grammar word in another case, takes the reserved row anywhere.
        let wrong_row = word
            && reserved_word(named)
            && (KEPT.contains(&named.to_ascii_lowercase().as_str())
                || named != named.to_ascii_lowercase());
        return (token_named(here, named) && !wrong_row)
            .then_some(())
            .ok_or(format!("{named} where an operator should be"));
    }
    Err(format!("{what:?} is in no row of the closed list"))
}

/// Checks every refusal of `source` (made of [`VOCABULARY`]) against section 4.1.
fn judge(source: &str) -> Result<(), String> {
    let Err(error) = Expression::parse(source) else {
        return Ok(());
    };
    let text = &source[1..];
    let message = error.message();
    let quoted = q(source);
    let rest = message
        .strip_prefix(&quoted)
        .ok_or(format!("{message} doesn't quote its text"))?;
    for old in [
        "where a value must be",
        "with no operator between them",
        "written in lower case",
        "a value missing",
        "with none open",
        "where no unit can be",
        "which follows a number",
        "which takes its arguments",
        "kept for truth values",
        "kept for conditions",
        "kept for a remainder",
    ] {
        if rest.contains(old) {
            return Err(format!("{message}: old words {old:?}"));
        }
    }
    if let Some(rest) = rest.strip_prefix(" can't be read at column ") {
        let (column, what) = rest.split_once(": ").ok_or("no column")?;
        let column: usize = column.parse().map_err(|_| "column not a number")?;
        closed_list(text, column, what).map_err(|why| format!("{message}: {why}"))?;
        if what == "an unclosed parenthesis" {
            let wanted = format!("close the parenthesis at column {column}");
            if error.suggestion() != Some(wanted.as_str()) || !from(text, column).starts_with('(') {
                return Err(format!("{message}: {:?}", error.suggestion()));
            }
        } else if error.suggestion().is_some() {
            return Err(format!("{message}: a suggestion {:?}", error.suggestion()));
        }
        return Ok(());
    }
    if let Some(rest) = rest.strip_prefix(" reads ") {
        let (word, rest) = rest.split_once(" at column ").ok_or("no column")?;
        let (column, what) = rest
            .split_once(", which is reserved (")
            .ok_or("reserved, worded otherwise")?;
        let column: usize = column.parse().map_err(|_| "column not a number")?;
        let what = what.strip_suffix(')').ok_or("no )")?;
        let lower = word.to_ascii_lowercase();
        if !reserved_word(word) || !starts_with_word(from(text, column), word) {
            return Err(format!("{message}: no reserved {word} at its column"));
        }
        // A lower-case function or pi never takes the reserved row (Fable, 2026-12-19).
        if word == lower && (FUNCTIONS.contains(&word) || word == "pi") {
            return Err(format!(
                "{message}: {word} in its own case in the reserved row"
            ));
        }
        let (expected, suggestion) = match lower.as_str() {
            "e" | "tau" => ("not a constant", None),
            "log" => ("not a function", None),
            "pi" => ("the constant pi", Some("write pi".to_owned())),
            w if KEPT.contains(&w) => ("kept for later", None),
            w if UNITS.contains(&w) => ("a unit", (word != w).then(|| format!("write {w}"))),
            w => ("a function", Some(format!("write {w}"))),
        };
        if what != expected {
            return Err(format!("{message}: ({what}), not ({expected})"));
        }
        let suggestion = match lower.as_str() {
            "e" => Some("write exp(1)".to_owned()),
            "tau" => Some("write 2 * pi".to_owned()),
            "log" => Some("write ln for the natural log, or log10 for base 10".to_owned()),
            _ if word == "M" => {
                Some("write m for metres, or (… / 60) deg for arc minutes".to_owned())
            }
            _ => suggestion,
        };
        if error.suggestion() != suggestion.as_deref() {
            return Err(format!(
                "{message}: suggests {:?}, not {suggestion:?}",
                error.suggestion()
            ));
        }
        return Ok(());
    }
    if rest.starts_with(" calls ") || rest.starts_with(" nests ") || rest.starts_with(" writes ") {
        return Ok(());
    }
    Err(format!("{message}: in no row of section 4.1"))
}

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(
        (
            prop::sample::select(&VOCABULARY[..]),
            prop::bool::weighted(0.75),
        ),
        1..12,
    )
    .prop_map(|tokens| {
        let mut text = "=".to_owned();
        for (token, space) in tokens {
            text.push_str(token);
            if space {
                text.push(' ');
            }
        }
        text
    })
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 20_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Every refusal of a generated text is a row of section 4.1, worded as it is, at the
    /// column of what it names, with its row's suggestion and no other.
    #[test]
    fn every_parse_refusal_is_a_row_of_the_closed_list(source in text()) {
        if let Err(why) = judge(&source) {
            return Err(TestCaseError::fail(format!("{source:?}: {why}")));
        }
    }
}

/// The generated texts' rows met by hand, so the property can fail: one text for each row
/// it judges, judged right, and wrong words judged wrong.
#[test]
fn the_judge_tells_each_row() {
    for source in [
        "=",
        "=1 +",
        "=)",
        "=1)",
        "=2 3",
        "=sin",
        "=sin()",
        "=pi mm",
        "=width mm",
        "=2 mm mm",
        "=1, 2",
        "=(1",
        "=.",
        "=2 mm ^ 2",
        "=E",
        "=MM",
        "=mm",
        "=Sin(1)",
        "=log",
        "=2 mod",
        "=f(1)",
    ] {
        assert!(Expression::parse(source).is_err(), "{source}");
        judge(source).unwrap_or_else(|why| panic!("{source}: {why}"));
    }
    assert!(closed_list("1 +", 4, "a value missing at the end").is_err());
    assert!(closed_list("2 E", 3, "E where an operator should be").is_err());
    assert!(closed_list("2 mm", 3, "mm where no unit can be").is_err());
    assert!(closed_list("sin", 1, "sin without its arguments: write sin(…)").is_ok());
    assert!(closed_list("sin(1)", 1, "sin without its arguments: write sin(…)").is_err());
}

// ------------------------------------------------- {value} in generated refusals

/// Each `{value}` in a refusal's message or cause (the expression's own text left out):
/// a length ` mm` or an angle `°` to at most the document's decimals, never `-0`, unless
/// past the field's integer, where it is its shortest round trip; never `deg` after a
/// value, nor an area or a volume.
fn values_written_as_the_document_writes_them(source: &str, words: &str) -> Result<(), String> {
    let quoted = q(source);
    let words = words.replace(&quoted, " ");
    if words.contains("an area") || words.contains("a volume") {
        return Err(format!("{words}: an area or a volume"));
    }
    let parts: Vec<&str> = words.split(' ').collect();
    for (at, part) in parts.iter().enumerate() {
        let next = parts.get(at + 1).copied().unwrap_or("");
        // A length's ` mm` alone, not `mm deg` or `mm deg^-1`, a unit of its own.
        let after = parts.get(at + 2).copied().unwrap_or("");
        let length = next == "mm," || (next == "mm" && !after.starts_with("deg"));
        let (number, decimals, bound) = if length {
            (*part, 6, 9_223_372_036_854.775)
        } else if let Some(number) = part.trim_end_matches(',').strip_suffix('°') {
            (number, 9, 9_223_372_036.854_776)
        } else {
            if next.trim_end_matches(',') == "deg" && part.parse::<f64>().is_ok() {
                return Err(format!("{words}: {part} deg"));
            }
            continue;
        };
        let Ok(value) = number.parse::<f64>() else {
            continue;
        };
        let written = number.split_once('.').map_or(0, |(_, d)| d.len());
        let rounded = !number.contains(['e', 'N', 'i']) && written <= decimals;
        if number.starts_with("-0") && value == 0.0 {
            return Err(format!("{words}: a signed zero {number}"));
        }
        if !rounded && value.abs() <= bound {
            return Err(format!("{words}: {number} not as the document writes it"));
        }
    }
    Ok(())
}

fn valued() -> impl Strategy<Value = String> {
    let leaf = prop::sample::select(vec![
        "width",
        "n",
        "theta",
        "sliver",
        "tilt",
        "square",
        "0",
        "-0",
        "2.5",
        "1e15",
        "1e-9",
        "(0 mm)",
        "(-0 mm)",
        "(1e13 mm)",
        "(1e10 deg)",
        "(-0 deg)",
        "(0.0000005 mm)",
        "(0.3333333333 deg)",
        "(theta / 7)",
        "(1 / 3 mm)",
    ])
    .prop_map(str::to_owned);
    leaf.prop_recursive(4, 24, 2, |inner| {
        prop_oneof![
            (
                inner.clone(),
                prop::sample::select(vec!["+", "-", "*", "/", "^"]),
                inner.clone()
            )
                .prop_map(|(a, op, b)| format!("({a} {op} {b})")),
            (
                prop::sample::select(vec!["atan2", "pow", "hypot", "min", "max"]),
                inner.clone(),
                inner.clone()
            )
                .prop_map(|(f, a, b)| format!("{f}({a}, {b})")),
            (
                prop::sample::select(vec!["sqrt", "ln", "asin", "sin", "abs", "round", "exp"]),
                inner
            )
                .prop_map(|(f, a)| format!("{f}({a})")),
        ]
    })
    .prop_map(|text| format!("={text}"))
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 5_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Every value a generated expression's refusal writes, at every kind of field.
    #[test]
    fn every_value_in_a_refusal_is_written_as_the_document_writes_it(source in valued()) {
        let Ok(e) = Expression::parse(&source) else { return Ok(()) };
        let value = e.evaluate(&scope()[..]).ok();
        for kind in [Field::Length, Field::Angle, Field::Proportion, Field::Count, Field::Number] {
            if let Err(error) = e.settle(&scope()[..], kind, "x") {
                for words in [Some(error.message()), error.cause()].into_iter().flatten() {
                    if let Err(why) = values_written_as_the_document_writes_them(&source, words) {
                        return Err(TestCaseError::fail(format!("{source:?}: {why}")));
                    }
                }
                // The cause's value exactly as std's fixed-point formatting writes it to the
                // document's decimals (ties to even, as `round_to`): a length to 6, an angle
                // to 9.
                if let (Some(cause), Some(expected)) =
                    (error.cause(), value.and_then(written_by_std))
                {
                    let shown = cause
                        .strip_prefix(&format!("{} is ", q(&source)))
                        .and_then(|rest| rest.split_once(", from "))
                        .map(|(shown, _)| shown);
                    prop_assert_eq!(shown, Some(expected.as_str()), "{}", cause);
                }
            }
        }
    }
}

/// A length or an angle as the document writes it, by std's fixed-point formatting rather
/// than the document's integer rounding: to 6 decimals then ` mm`, or to 9 then `°`, its
/// trailing zeros and a bare point dropped, a zero never signed. None for anything else, and
/// for a value within a thousandth of the field's integer's bound, which the property leaves
/// to the hand tests.
fn written_by_std(value: Quantity) -> Option<String> {
    let (decimals, bound, unit) = match value.unit {
        Unit::LENGTH => (6, 9_223_372_036_854.775, " mm"),
        Unit::ANGLE => (9, 9_223_372_036.854_775, "°"),
        _ => return None,
    };
    if value.value.is_nan() || value.value.abs() >= bound * (1.0 - 1e-3) {
        return None;
    }
    let fixed = format!("{:.*}", decimals, value.value);
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    let unsigned = trimmed.strip_prefix('-').unwrap_or(trimmed);
    let number = if unsigned == "0" { "0" } else { trimmed };
    Some(format!("{number}{unit}"))
}

/// The std oracle, by hand: 30 / 7 degrees to 9 decimals, 10 / 3 mm to 6, a tie at the
/// seventh decimal to even (1 / 128 mm is 0.0078125 exactly), and a negative that rounds to
/// zero.
#[test]
fn the_std_oracle_writes_as_the_document_does() {
    assert_eq!(
        written_by_std(Quantity::angle(30.0 / 7.0)).as_deref(),
        Some("4.285714286°")
    );
    assert_eq!(
        written_by_std(Quantity::length(10.0 / 3.0)).as_deref(),
        Some("3.333333 mm")
    );
    assert_eq!(
        written_by_std(Quantity::length(1.0 / 128.0)).as_deref(),
        Some("0.007812 mm")
    );
    assert_eq!(
        written_by_std(Quantity::length(-4e-7)).as_deref(),
        Some("0 mm")
    );
    assert_eq!(written_by_std(Quantity::number(2.0)), None);
}

/// The value judge, by hand, so the property can fail.
#[test]
fn the_value_judge_tells_old_words_from_new() {
    let ok = values_written_as_the_document_writes_them;
    assert!(ok("=x", "\"=x\" is 40 mm, from w = 0.000001 mm").is_ok());
    assert!(ok("=x", "\"=x\" is 30°, beyond 1e31 mm").is_ok());
    assert!(ok("=x", "\"=x\" is 0.0000001 mm").is_err());
    assert!(ok("=x", "\"=x\" is 1e-7 mm").is_err());
    assert!(ok("=x", "\"=x\" is 30 deg").is_err());
    assert!(ok("=x", "\"=x\" is -0°").is_err());
    assert!(ok("=x", "\"=x\" is an area").is_err());
    assert!(ok("=x", "\"=x\" is 0.0000001 mm deg").is_ok());
}
