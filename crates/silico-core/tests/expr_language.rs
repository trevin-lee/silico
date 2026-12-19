//! M7.1: the expression language (docs/design/m7.0-parameters.md, section 2), its values
//! by hand: each grammar row, each unit and the bare-literal rule, each function's value
//! and refusal, every refusal of section 4.1 and 4.3 in its words at its column, and a
//! field's one rounding (section 2.7), with the ruling's rows (section 10).

use silico_core::ErrorCode;
use silico_core::expr::{Expression, Field, Quantity, Settled, Unit};

const NONE: &[(&str, Quantity)] = &[];

/// The parameters these tests read: `width` and `d` lengths of 40, `n` a number of 3,
/// `a` and `b` numbers of 2 and 5, `theta` an angle of 30.
fn scope() -> Vec<(&'static str, Quantity)> {
    vec![
        ("width", Quantity::length(40.0)),
        ("d", Quantity::length(40.0)),
        ("n", Quantity::number(3.0)),
        ("a", Quantity::number(2.0)),
        ("b", Quantity::number(5.0)),
        ("theta", Quantity::angle(30.0)),
    ]
}

fn value(source: &str) -> Quantity {
    Expression::parse(source)
        .unwrap_or_else(|e| panic!("{source}: {}", e.message()))
        .evaluate(&scope()[..])
        .unwrap_or_else(|e| panic!("{source}: {}", e.message()))
}

/// `source`'s value, `expected` exactly (its bits), with `unit`.
fn is(source: &str, expected: f64, unit: Unit) {
    let got = value(source);
    assert_eq!(
        (got.value.to_bits(), got.unit),
        (expected.to_bits(), unit),
        "{source}: {got:?}, not {expected:?}"
    );
}

/// Why `source` doesn't read.
fn unread(source: &str) -> String {
    let error = Expression::parse(source).expect_err(source);
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{source}");
    error.message().to_owned()
}

/// Why `source` reads but has no value.
fn refused(source: &str) -> silico_core::Error {
    Expression::parse(source)
        .unwrap_or_else(|e| panic!("{source}: {}", e.message()))
        .evaluate(&scope()[..])
        .expect_err(source)
}

const MM: Unit = Unit::LENGTH;
const DEG: Unit = Unit::ANGLE;
const NO: Unit = Unit::NONE;

/// Section 2.2's rows, each by hand.
#[test]
fn precedence_and_associativity_are_section_2_2s() {
    is("=-2^2", -4.0, NO); // FreeCAD: 4 (P1)
    is("=2^3^2", 512.0, NO); // FreeCAD: 64 (P2)
    is("=2^-1", 0.5, NO);
    is("=-a * b", -10.0, NO);
    is("=-a^2", -4.0, NO);
    is("=8 - 2 - 1", 5.0, NO);
    is("=16 / 4 / 2", 2.0, NO);
    is("=1 + 2 * 3", 7.0, NO);
    is("=(1 + 2) * 3", 9.0, NO);
    // A unit binds to the number before it: 4 / (2 mm), a length to the -1 (P4).
    is(
        "=4 / 2 mm",
        2.0,
        Unit {
            length: -1,
            angle: 0,
        },
    );
    is("=(pi / 3) rad", 59.99999999999999, DEG);
    is("=max(n, 2) mm", 3.0, MM);
    is("=round(n / 2) mm", 2.0, MM);
    is("=max(1, 2)", 2.0, NO); // FreeCAD: 1.2 (P7)
    is("=sin (30 deg)", 0.49999999999999994, NO); // FreeCAD refuses the space (N1)
    is("=width + 8 - 2", 46.0, MM);
    // 2^3 mm is 2 to the power of 3 mm.
    assert_eq!(
        refused("=2^3 mm").message(),
        "\"=2^3 mm\" raises to a length at column 2: an exponent has no unit"
    );
    // (8 - 2) is no bare literal, so it can't take width's unit.
    assert_eq!(
        refused("=8 - 2 + width").message(),
        "\"=8 - 2 + width\" adds a length to a number with no unit at column 7"
    );
}

/// A unit word binds to a number or a `)` alone, a function call's included.
#[test]
fn a_unit_after_a_name_pi_or_a_unit_is_refused_at_its_column() {
    assert_eq!(
        unread("=width mm"),
        "\"=width mm\" can't be read at column 7: a unit after a name: write width * 1 mm, \
         or give the parameter the unit"
    );
    assert_eq!(
        unread("=pi mm"),
        "\"=pi mm\" can't be read at column 4: a unit after pi: write pi * 1 mm"
    );
    assert_eq!(
        unread("=1 mm mm"),
        "\"=1 mm mm\" can't be read at column 6: a unit after a unit"
    );
    is("=(2) mm", 2.0, MM);
    // `M`'s suggestion's arc-minute route, as FreeCAD reads `30 M`: an arc minute is a
    // sixtieth of a degree, so 30 of them are 0.5 degrees, by hand.
    is("=(30 / 60) deg", 0.5, DEG);
    is("=abs(-2) in", 50.8, MM);
}

/// The grammar's words are matched exactly, in lower case; a reserved word anywhere else,
/// or in any other case, is refused saying what it is, or by its place (section 4.1, Fable,
/// 2026-12-19): a kept word or a word in another case anywhere, the reserved row, its
/// suggestion its own or its lower case; a lower-case unit word where a value should be,
/// the reserved row with none; a lower-case function's name with no `(`, its arguments
/// missing; anything else by its place.
#[test]
fn reserved_words_are_refused_saying_what_they_are() {
    for (source, message, suggestion) in [
        (
            "=SIN(30 deg)",
            "\"=SIN(30 deg)\" reads SIN at column 1, which is reserved (a function)",
            Some("write sin"),
        ),
        (
            "=PI",
            "\"=PI\" reads PI at column 1, which is reserved (the constant pi)",
            Some("write pi"),
        ),
        (
            "=2 MM",
            "\"=2 MM\" reads MM at column 3, which is reserved (a unit)",
            Some("write mm"),
        ),
        // `M` is FreeCAD's arc minute, so it is told both (Fable, 2026-12-19); `Mm` and
        // `MM` are no unit of FreeCAD's, and are told their lower case.
        (
            "=30 M",
            "\"=30 M\" reads M at column 4, which is reserved (a unit)",
            Some("write m for metres, or (… / 60) deg for arc minutes"),
        ),
        (
            "=10 deg + M",
            "\"=10 deg + M\" reads M at column 10, which is reserved (a unit)",
            Some("write m for metres, or (… / 60) deg for arc minutes"),
        ),
        (
            "=30 Mm",
            "\"=30 Mm\" reads Mm at column 4, which is reserved (a unit)",
            Some("write mm"),
        ),
        (
            "=e",
            "\"=e\" reads e at column 1, which is reserved (not a constant)",
            Some("write exp(1)"),
        ),
        (
            "=2 * tau",
            "\"=2 * tau\" reads tau at column 5, which is reserved (not a constant)",
            Some("write 2 * pi"),
        ),
        (
            "=2 * mm",
            "\"=2 * mm\" reads mm at column 5, which is reserved (a unit)",
            None,
        ),
        (
            "=sin + 1",
            "\"=sin + 1\" can't be read at column 1: sin without its arguments: write sin(…)",
            None,
        ),
        (
            "=a mod 2",
            "\"=a mod 2\" reads mod at column 3, which is reserved (kept for later)",
            None,
        ),
        (
            "=2e",
            "\"=2e\" reads e at column 2, which is reserved (not a constant)",
            Some("write exp(1)"),
        ),
        // A kept word in another case is the kept word, its suggestion its own.
        (
            "=TAU",
            "\"=TAU\" reads TAU at column 1, which is reserved (not a constant)",
            Some("write 2 * pi"),
        ),
        // By its place: pi and a function's name where an operator should be.
        (
            "=(1) pi",
            "\"=(1) pi\" can't be read at column 5: pi where an operator should be",
            None,
        ),
        (
            "=2 sin(30 deg)",
            "\"=2 sin(30 deg)\" can't be read at column 3: sin where an operator should be",
            None,
        ),
    ] {
        let error = Expression::parse(source).unwrap_err();
        assert_eq!(error.message(), message, "{source}");
        assert_eq!(error.suggestion(), suggestion, "{source}");
    }
}

/// Each refusal of section 4.1 in its words.
#[test]
fn reading_refusals_are_section_4_1s() {
    let error = Expression::parse("=(width - 8").unwrap_err();
    assert_eq!(
        error.message(),
        "\"=(width - 8\" can't be read at column 1: an unclosed parenthesis"
    );
    assert_eq!(
        error.suggestion(),
        Some("close the parenthesis at column 1")
    );
    assert_eq!(
        unread("=sin(30 deg"),
        "\"=sin(30 deg\" can't be read at column 4: an unclosed parenthesis"
    );
    assert_eq!(
        unread("=1,5"),
        "\"=1,5\" can't be read at column 2: a comma outside a function's arguments"
    );
    assert_eq!(
        unread("=(1,5)"),
        "\"=(1,5)\" can't be read at column 3: a comma outside a function's arguments"
    );
    assert_eq!(
        unread("="),
        "\"=\" can't be read at column 1: nothing after ="
    );
    assert_eq!(
        unread("=   "),
        "\"=   \" can't be read at column 1: nothing after ="
    );
    assert_eq!(
        unread("=1 +"),
        "\"=1 +\" can't be read at column 4: nothing after +"
    );
    assert_eq!(
        unread("=1)"),
        "\"=1)\" can't be read at column 2: a ) with nothing open"
    );
    assert_eq!(
        unread("=* 2"),
        "\"=* 2\" can't be read at column 1: * where a value should be"
    );
    assert_eq!(
        unread("=+2"),
        "\"=+2\" can't be read at column 1: + where a value should be"
    );
    assert_eq!(
        unread("=2 width"),
        "\"=2 width\" can't be read at column 3: width where an operator should be"
    );
    assert_eq!(
        unread("=1.5.3"),
        "\"=1.5.3\" can't be read at column 4: the number .3 where an operator should be"
    );
    assert_eq!(
        unread("=a.b"),
        "\"=a.b\" can't be read at column 2: a point that starts no number"
    );
    assert_eq!(
        unread("=atan2(1)"),
        "\"=atan2(1)\" can't be read at column 1: atan2 takes 2 arguments, and has 1"
    );
    assert_eq!(
        unread("=min(1)"),
        "\"=min(1)\" can't be read at column 1: min takes 2 or more arguments, and has 1"
    );
    assert_eq!(
        unread("=sin()"),
        "\"=sin()\" can't be read at column 1: sin takes 1 argument, and has 0"
    );
    assert_eq!(
        unread("width"),
        "\"width\" isn't an expression, which starts with ="
    );
}

/// ASCII alone: a character outside it is refused by its code point at its column in
/// characters; U+2212, U+00D7, and U+00F7 naming the operator to write; any whitespace but
/// U+0020 refused.
#[test]
fn characters_outside_the_language_are_refused_by_code_point() {
    let error = Expression::parse("=2 \u{2212} 1").unwrap_err();
    assert_eq!(
        error.message(),
        "\"=2 \u{2212} 1\" has \u{2212} (U+2212) at column 3, which no expression may hold"
    );
    assert_eq!(error.suggestion(), Some("write - (U+002D)"));
    let error = Expression::parse("=  \u{d7}").unwrap_err();
    assert!(
        error.message().contains("(U+00D7) at column 3"),
        "{}",
        error.message()
    );
    assert_eq!(error.suggestion(), Some("write * (U+002A)"));
    let error = Expression::parse("=6 \u{f7} 2").unwrap_err();
    assert_eq!(error.suggestion(), Some("write / (U+002F)"));
    // Columns count characters: the emoji is one, so the í after it is at column 2.
    assert!(
        unread("=\u{1F600}w\u{ed}dth").contains("(U+1F600) at column 1"),
        "the first one found"
    );
    assert!(unread("=w\u{ed}dth").contains("\u{ed} (U+00ED) at column 2"));
    let error = Expression::parse("=1\t+ 2").unwrap_err();
    assert_eq!(
        error.message(),
        "\"=1\\u{9}+ 2\" has the character U+0009 at column 2, which no expression may hold"
    );
    assert_eq!(
        error.suggestion(),
        Some("write a space (U+0020) where a space goes")
    );
    assert!(unread("=1\n").contains("the character U+000A at column 2"));
    assert!(unread("=1 % 2").contains("% (U+0025) at column 3"));
    // Only a space of another kind, and the three signs, have a suggestion: a character
    // with no stand-in in the language has none.
    for source in ["=1 % 2", "=a\u{202e}b", "=w\u{ed}dth", "=2 \u{2264} 3"] {
        assert_eq!(
            Expression::parse(source).unwrap_err().suggestion(),
            None,
            "{source}"
        );
    }
    assert_eq!(
        Expression::parse("=1\u{2003}+ 2").unwrap_err().suggestion(),
        Some("write a space (U+0020) where a space goes")
    );
    assert!(unread("=a; b").contains("; (U+003B) at column 2"));
    assert!(unread("=1\u{a0}+ 2").contains("the character U+00A0 at column 2"));
    // An invisible one is escaped in the quote, so the message draws as it reads.
    assert_eq!(
        unread("=a\u{202e}b"),
        "\"=a\\u{202e}b\" has the character U+202E at column 2, which no expression may hold"
    );
}

/// Every number form, read from its digits; at most 17 significant digits and a plain
/// decimal of at most 32 characters.
#[test]
fn numbers_are_read_from_their_digits_within_their_bounds() {
    for (source, expected) in [
        ("=1e3", 1000.0),
        ("=.5", 0.5),
        ("=1.", 1.0),
        ("=1.50", 1.5),
        ("=007", 7.0),
        ("=2.5e-3", 0.0025),
        ("=1E+2", 100.0),
        ("=0.1", 0.1),
        ("=12345678901234567", 12345678901234568.0),
        ("=0.12345678901234567", 0.12345678901234567),
        ("=1e31", 1e31),
        ("=1e-30", 1e-30),
        ("=0e999999999999", 0.0),
        ("=100000000000000000000", 1e20),
    ] {
        is(source, expected, NO);
    }
    assert_eq!(
        unread("=0.123456789012345678"),
        "\"=0.123456789012345678\" writes 0.123456789012345678, with more than the 17 \
         significant digits a number may have"
    );
    assert_eq!(
        unread("=1e32"),
        "\"=1e32\" writes 1e32, whose plain decimal is longer than the 32 characters a \
         number may be"
    );
    assert!(unread("=1e-31").contains("whose plain decimal is longer than the 32"));
    assert!(unread("=1e99999999999999999999").contains("whose plain decimal"));
    assert!(unread("=1e-99999999999999999999").contains("whose plain decimal"));
    // A sign isn't part of a number.
    is("=-8", -8.0, NO);
}

/// Section 2.3's units, by hand.
#[test]
fn units_are_section_2_3s() {
    is("=1 mm", 1.0, MM);
    is("=1 cm", 10.0, MM);
    is("=1 m", 1000.0, MM);
    is("=1 in", 25.4, MM);
    is("=1 ft", 304.8, MM);
    is("=1 deg", 1.0, DEG);
    is("=1 rad", 57.29577951308232, DEG); // FreeCAD too (N5)
    is("=10 m", 10000.0, MM); // FreeCAD's testConversions
    is("=(3 / 8) in", 9.524999999999999, MM); // FreeCAD's testImperial: 9.525
    is("=(2 * pi) rad", 360.0, DEG);
    is("=10 mm + 1 in", 35.4, MM);
    assert_eq!(
        refused("=10 mm + 5 deg").message(),
        "\"=10 mm + 5 deg\" adds an angle to a length at column 7"
    );
    assert_eq!(
        refused("=10 mm - 5 deg").message(),
        "\"=10 mm - 5 deg\" subtracts an angle from a length at column 7"
    );
    is(
        "=2 mm * 3 mm",
        6.0,
        Unit {
            length: 2,
            angle: 0,
        },
    );
    is(
        "=(4 mm)^2",
        16.0,
        Unit {
            length: 2,
            angle: 0,
        },
    );
    is(
        "=(2 mm)^-3",
        0.125,
        Unit {
            length: -3,
            angle: 0,
        },
    );
    is(
        "=(30 deg) rad",
        30.0 * 57.29577951308232,
        Unit {
            length: 0,
            angle: 2,
        },
    );
    is("=width / d", 1.0, NO);
    // A unit word after a group or a call multiplies by one of its unit (Fable, 2026-12-17),
    // so a doubled unit is a square, refused wherever a plain length or angle is wanted.
    is(
        "=(2 mm) mm",
        2.0,
        Unit {
            length: 2,
            angle: 0,
        },
    );
    is(
        "=abs(2 mm) in",
        50.8,
        Unit {
            length: 2,
            angle: 0,
        },
    );
    assert_eq!(
        refused("=sin((30 deg) deg)").message(),
        "\"=sin((30 deg) deg)\" takes the sin of a quantity in deg^2"
    );
}

/// A bare literal takes the other operands' plain length or angle; anything else stays
/// unitless.
#[test]
fn a_bare_literal_takes_a_plain_length_or_angle_beside_it() {
    is("=width - 8", 32.0, MM);
    is("=8 - width", -32.0, MM);
    is("=width / 2 - 8", 12.0, MM);
    is("=(d - 8) / d", 0.8, NO);
    is("=-8 + width", 32.0, MM);
    is("=--8 + width", 48.0, MM);
    is("=theta + 15", 45.0, DEG);
    is("=n - 8", -5.0, NO);
    is("=max(width, 8, 2 cm)", 40.0, MM);
    is("=min(8, width)", 8.0, MM);
    is("=hypot(30, width)", 50.0, MM);
    is("=atan2(width, 40)", 45.0, DEG);
    assert_eq!(
        refused("=(8) + width").message(),
        "\"=(8) + width\" adds a length to a number with no unit at column 5"
    );
    assert_eq!(
        refused("=pi + width").message(),
        "\"=pi + width\" adds a length to a number with no unit at column 4"
    );
    assert_eq!(
        refused("=sqrt(width^2 + 9)").message(),
        "\"=sqrt(width^2 + 9)\" adds a number with no unit to a quantity in mm^2 at column 14"
    );
    assert_eq!(
        refused("=width - 2 * 4").message(),
        "\"=width - 2 * 4\" subtracts a number with no unit from a length at column 7"
    );
    assert_eq!(
        refused("=max(width, 8, theta)").message(),
        "\"=max(width, 8, theta)\" compares a length with an angle at column 1"
    );
    assert_eq!(
        refused("=hypot(1 mm, 1 deg)").message(),
        "\"=hypot(1 mm, 1 deg)\" takes the hypot of a length and an angle at column 1"
    );
    assert_eq!(
        refused("=atan2(width * width, 1)").message(),
        "\"=atan2(width * width, 1)\" takes the atan2 of a quantity in mm^2 and a number \
         with no unit at column 1"
    );
}

/// Each function (section 2.4), its value and its refusals, by hand.
#[test]
fn every_function_is_section_2_4s() {
    is("=sin(30 deg)", 0.49999999999999994, NO); // unsnapped
    is("=cos(0 deg)", 1.0, NO);
    is("=tan(45 deg)", 0.9999999999999999, NO);
    is("=sin(theta)", 0.49999999999999994, NO);
    is("=asin(1)", 90.0, DEG);
    is("=acos(1)", 0.0, DEG);
    is("=atan(1)", 45.0, DEG);
    is("=atan2(1, 1)", 45.0, DEG);
    is("=atan2(-1 mm, 0 mm)", -90.0, DEG);
    is("=sqrt(16)", 4.0, NO);
    is("=sqrt(4 mm * 4 mm)", 4.0, MM);
    // Each exponent halved: an angle's too, and both at once (sqrt(16 * 81) is 36).
    is("=sqrt(30 deg * 30 deg)", 30.0, DEG);
    is(
        "=sqrt(4 mm * 4 mm * 9 deg * 9 deg)",
        36.0,
        Unit {
            length: 1,
            angle: 1,
        },
    );
    is("=abs(-3 deg)", 3.0, DEG);
    is("=min(3, 1, 2)", 1.0, NO);
    is("=max(3, 1, 2)", 3.0, NO);
    is("=floor(2.7 mm)", 2.0, MM);
    is("=ceil(-2.7)", -2.0, NO);
    is("=round(2.5)", 3.0, NO); // half away from zero (N2)
    is("=round(-2.5)", -3.0, NO);
    is("=round(1 in)", 25.0, MM); // on the held unit
    is("=exp(0)", 1.0, NO);
    is("=ln(1)", 0.0, NO);
    is("=log10(1000)", 3.0, NO);
    is("=pow(2, 10)", 1024.0, NO);
    is(
        "=pow(2 mm, 2)",
        4.0,
        Unit {
            length: 2,
            angle: 0,
        },
    );
    is("=hypot(3 mm, 4)", 5.0, MM);
    is("=pi", std::f64::consts::PI, NO);
    // min and max: the first of equal values, -0 and 0 equal.
    assert_eq!(value("=max(-0, 0)").value.to_bits(), (-0.0f64).to_bits());
    assert_eq!(value("=min(0, -0)").value.to_bits(), 0.0f64.to_bits());

    for (source, message) in [
        ("=sin(10 mm)", "\"=sin(10 mm)\" takes the sin of a length"),
        (
            "=asin(1 deg)",
            "\"=asin(1 deg)\" takes the asin of an angle",
        ),
        ("=exp(1 mm)", "\"=exp(1 mm)\" takes the exp of a length"),
        ("=ln(theta)", "\"=ln(theta)\" takes the ln of an angle"),
        (
            "=asin(2)",
            "\"=asin(2)\" takes the asin of 2, outside its domain",
        ),
        (
            "=acos(-1.5)",
            "\"=acos(-1.5)\" takes the acos of -1.5, outside its domain",
        ),
        (
            "=sqrt(-1)",
            "\"=sqrt(-1)\" takes the sqrt of -1, outside its domain",
        ),
        ("=ln(0)", "\"=ln(0)\" takes the ln of 0, outside its domain"),
        (
            "=log10(-1)",
            "\"=log10(-1)\" takes the log10 of -1, outside its domain",
        ),
        (
            "=atan2(0 mm, 0)",
            "\"=atan2(0 mm, 0)\" takes the atan2 of 0 mm and 0 mm, outside its domain",
        ),
        (
            "=sqrt(2 mm)",
            "\"=sqrt(2 mm)\" takes the square root of a length",
        ),
        (
            "=(2 mm)^0.5",
            "\"=(2 mm)^0.5\" raises a length to 0.5, which isn't whole",
        ),
        (
            "=pow(2 mm, 1.5)",
            "\"=pow(2 mm, 1.5)\" raises a length to 1.5, which isn't whole",
        ),
        (
            "=(-8)^(1/3)",
            "\"=(-8)^(1/3)\" raises -8 to 0.3333333333333333 at column 5, outside its domain",
        ),
        ("=1/0", "\"=1/0\" divides by 0 at column 2"),
        ("=1 mm / -0", "\"=1 mm / -0\" divides by 0 at column 6"),
        (
            "=0^-1",
            "\"=0^-1\" raises 0 to -1 at column 2, outside its domain",
        ),
        (
            "=pow(-0, -2)",
            "\"=pow(-0, -2)\" raises -0 to -2 at column 1, outside its domain",
        ),
        ("=exp(1000)", "\"=exp(1000)\" overflows at column 1"),
        ("=10^400", "\"=10^400\" overflows at column 3"),
        (
            "=1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31",
            "\"=1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31 * 1e31\" \
             overflows at column 62",
        ),
        (
            "=(1 mm)^2000000000 * (1 mm)^2000000000",
            "\"=(1 mm)^2000000000 * (1 mm)^2000000000\" overflows at column 19",
        ),
        (
            "=(1 mm)^3000000000",
            "\"=(1 mm)^3000000000\" overflows at column 7",
        ),
        (
            "=(1 mm)^-3000000000",
            "\"=(1 mm)^-3000000000\" overflows at column 7",
        ),
        (
            "=(1 mm)^2147483648",
            "\"=(1 mm)^2147483648\" overflows at column 7",
        ),
    ] {
        assert_eq!(refused(source).message(), message, "{source}");
    }
}

/// Trigonometry of a unitless argument is refused, with a suggestion that reads.
#[test]
fn trigonometry_of_a_number_with_no_unit_is_refused() {
    let error = refused("=sin(30)");
    assert_eq!(
        error.message(),
        "\"=sin(30)\" takes the sin of 30, which has no unit"
    );
    assert_eq!(
        error.suggestion(),
        Some("give the angle a unit, as in sin(30 deg)")
    );
    let error = refused("=cos(pi / 3)");
    assert_eq!(
        error.message(),
        "\"=cos(pi / 3)\" takes the cos of pi / 3, which has no unit"
    );
    let suggestion = error.suggestion().unwrap();
    assert_eq!(suggestion, "give the angle a unit, as in cos((pi / 3) deg)");
    // The suggestion's expression reads, and is the angle meant: cos of 60 degrees as
    // section 2.4 converts it.
    let suggested = format!("={}", suggestion.rsplit("as in ").next().unwrap());
    let radians = (std::f64::consts::PI / 3.0) * (std::f64::consts::PI / 180.0);
    is(&suggested, libm::cos(radians), NO);
    let error = refused("=tan(n)");
    assert_eq!(
        error.suggestion(),
        Some("give the angle a unit, as in tan((n) deg)")
    );
}

/// An unknown name is `reference_broken`, its candidates within two edits after ASCII
/// lower-casing, nearest first, ties in list order, at most 5; its cause the parameters it
/// did read.
#[test]
fn an_unknown_name_is_a_broken_reference_with_its_nearest_names() {
    // Each name's edits from widht, after lower-casing, by hand: widths 2 (an insertion
    // and a substitution), height 3, Width 2, wdth 3, wid 2, WIDTH_ 2, widt 1, n 5.
    let names = [
        ("widths", Quantity::length(1.0)),
        ("height", Quantity::length(1.0)),
        ("Width", Quantity::length(1.0)),
        ("wdth", Quantity::length(1.0)),
        ("wid", Quantity::length(1.0)),
        ("WIDTH_", Quantity::length(1.0)),
        ("widt", Quantity::length(1.0)),
        ("n", Quantity::number(3.0)),
    ];
    let error = Expression::parse("=n + widht")
        .unwrap()
        .evaluate(&names[..])
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ReferenceBroken);
    assert_eq!(
        error.message(),
        "\"=n + widht\" reads widht, which no parameter is named"
    );
    assert_eq!(
        error.candidates(),
        ["widt", "widths", "Width", "wid", "WIDTH_"]
    );
    assert_eq!(error.cause(), Some("\"=n + widht\" reads n = 3"));
    assert!(error.ranking().is_empty());

    // Six names within one edit: the nearest five, in list order.
    let six: Vec<(String, Quantity)> = ["wa", "wb", "wc", "wd", "we", "wf"]
        .into_iter()
        .map(|n| (n.to_owned(), Quantity::number(1.0)))
        .collect();
    let error = Expression::parse("=w")
        .unwrap()
        .evaluate(&six[..])
        .unwrap_err();
    assert_eq!(error.candidates(), ["wa", "wb", "wc", "wd", "we"]);
    assert_eq!(error.cause(), None);

    // None near: no candidates.
    let error = Expression::parse("=zzzz")
        .unwrap()
        .evaluate(NONE)
        .unwrap_err();
    assert!(error.candidates().is_empty());
    // A name read before a failure elsewhere is still the refusal.
    let error = Expression::parse("=1 / 0 + nothing")
        .unwrap()
        .evaluate(NONE)
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::ReferenceBroken);
}

/// A refusal at evaluation names the parameters the expression read, in the document's
/// order.
#[test]
fn a_refusal_names_the_parameters_read_in_list_order() {
    let error = refused("=width / (n - 3)");
    assert_eq!(
        error.message(),
        "\"=width / (n - 3)\" divides by 0 at column 7"
    );
    assert_eq!(
        error.cause(),
        Some("\"=width / (n - 3)\" reads width = 40 mm, n = 3")
    );
    let reversed = [
        ("n", Quantity::number(3.0)),
        ("width", Quantity::length(40.0)),
    ];
    let error = Expression::parse("=width / (n - 3)")
        .unwrap()
        .evaluate(&reversed[..])
        .unwrap_err();
    assert_eq!(
        error.cause(),
        Some("\"=width / (n - 3)\" reads n = 3, width = 40 mm")
    );
    assert_eq!(refused("=1 / 0").cause(), None);
}

fn settled(source: &str, kind: Field) -> Settled {
    Expression::parse(source)
        .unwrap()
        .settle(&scope()[..], kind, "extent.length")
        .unwrap_or_else(|e| panic!("{source}: {}", e.message()))
}

fn unsettled(source: &str, kind: Field, field: &str) -> silico_core::Error {
    Expression::parse(source)
        .unwrap()
        .settle(&scope()[..], kind, field)
        .expect_err(source)
}

fn nm(value: Settled) -> i64 {
    match value {
        Settled::Length(length) => length.nm(),
        other => panic!("{other:?}"),
    }
}

/// The ruling's rows (sections 2.3 and 10), with d a length of 40 and n a number of 3.
#[test]
fn a_result_has_exactly_its_fields_kind() {
    for source in ["=40", "=n * 2", "=(d - 8) / d * 10"] {
        let error = unsettled(source, Field::Length, "extent.length");
        assert_eq!(
            error.message(),
            format!("\"{source}\" has no unit, and extent.length is a length")
        );
    }
    // The design's example, word for word.
    let error = unsettled("=n * 2", Field::Length, "extent.length");
    assert_eq!(error.cause(), Some("\"=n * 2\" is 6, from n = 3"));
    assert_eq!(
        error.suggestion(),
        Some(
            "give it a unit, as in \"=(n * 2) mm\"; a fixed value can be the number alone, \
             which is millimetres"
        )
    );
    assert_eq!(unsettled("=40", Field::Length, "x").cause(), None);
    assert_eq!(nm(settled("=40 mm", Field::Length)), 40_000_000);
    assert_eq!(nm(settled("=n * 2 mm", Field::Length)), 6_000_000);
    assert_eq!(
        nm(settled("=(d - 8) / d * 10 mm", Field::Length)),
        8_000_000
    );
    assert_eq!(nm(settled("=width", Field::Length)), 40_000_000);

    for source in ["=90", "=360 / n"] {
        let error = unsettled(source, Field::Angle, "distribution.angle");
        assert_eq!(
            error.message(),
            format!("\"{source}\" has no unit, and distribution.angle is an angle")
        );
        assert!(error.suggestion().unwrap().ends_with("which is degrees"));
    }
    match settled("=360 deg / n", Field::Angle) {
        Settled::Angle(angle) => assert_eq!(angle.ndeg(), 120_000_000_000),
        other => panic!("{other:?}"),
    }
    assert_eq!(settled("=n * 2", Field::Number), Settled::Number(6.0));
    assert_eq!(settled("=n * 2", Field::Count), Settled::Count(6));

    assert_eq!(
        unsettled("=width * d", Field::Length, "extent.length").message(),
        "\"=width * d\" is a quantity in mm^2, and extent.length is a length"
    );
    assert_eq!(
        unsettled("=theta", Field::Length, "extent.length").message(),
        "\"=theta\" is an angle, and extent.length is a length"
    );
    assert_eq!(
        unsettled("=width", Field::Angle, "angle").message(),
        "\"=width\" is a length, and angle is an angle"
    );
    for kind in [Field::Count, Field::Proportion, Field::Number] {
        assert_eq!(
            unsettled("=width / 2", kind, "count").message(),
            "\"=width / 2\" is a length, and count is a number with no unit"
        );
    }
}

/// A field's value is rounded once: a length to whole nanometres, an angle to whole
/// nanodegrees, a proportion to billionths, from the f64's exact value; nothing snapped.
#[test]
fn a_field_rounds_once() {
    // sin(30 deg) is 0.49999999999999994: the field's rounding takes it to 5 mm.
    assert_eq!(
        nm(settled("=sin(30 deg) * 10 mm", Field::Length)),
        5_000_000
    );
    assert_eq!(nm(settled("=(3 / 8) in", Field::Length)), 9_525_000);
    assert_eq!(nm(settled("=1 mm / 3", Field::Length)), 333_333);
    assert_eq!(nm(settled("=2 mm / 3", Field::Length)), 666_667);
    assert_eq!(nm(settled("=-2 mm / 3", Field::Length)), -666_667);
    assert_eq!(nm(settled("=-0 mm", Field::Length)), 0);
    assert_eq!(nm(settled("=0.0000001 mm", Field::Length)), 0);
    assert_eq!(nm(settled("=-0.0000001 mm", Field::Length)), 0);
    match settled("=(pi / 3) rad", Field::Angle) {
        Settled::Angle(angle) => assert_eq!(angle.ndeg(), 60_000_000_000),
        other => panic!("{other:?}"),
    }
    match settled("=1 / 3", Field::Proportion) {
        Settled::Proportion(p) => assert_eq!(p.billionths(), 333_333_333),
        other => panic!("{other:?}"),
    }
    match settled("=2 / 3", Field::Proportion) {
        Settled::Proportion(p) => assert_eq!(p.billionths(), 666_666_667),
        other => panic!("{other:?}"),
    }
    // A value past the field's integer.
    let error = unsettled("=1e31 mm", Field::Length, "extent.length");
    assert_eq!(
        error.message(),
        "\"=1e31 mm\" is 1e31 mm, beyond what extent.length can hold"
    );
    assert_eq!(error.cause(), None);
    // i64::MAX nanometres is 9223372036854.775807 mm: 9223372036854 mm fits, 9223372036855
    // doesn't.
    assert_eq!(
        nm(settled("=9223372036854 mm", Field::Length)),
        9_223_372_036_854_000_000
    );
    assert!(
        unsettled("=9223372036855 mm", Field::Length, "x")
            .message()
            .contains("beyond what x can hold")
    );
    assert!(
        unsettled("=-9223372036855 mm", Field::Length, "x")
            .message()
            .contains("beyond what x can hold")
    );
}

/// A count is whole exactly, never rounded.
#[test]
fn a_count_is_whole_exactly() {
    let five = [("n", Quantity::number(5.0))];
    let error = Expression::parse("=n / 2")
        .unwrap()
        .settle(&five[..], Field::Count, "count")
        .unwrap_err();
    assert_eq!(
        error.message(),
        "\"=n / 2\" is 2.5, and count is a count: a whole number"
    );
    assert_eq!(
        error.suggestion(),
        Some("round it, as in \"=round(n / 2)\"")
    );
    assert_eq!(error.cause(), Some("\"=n / 2\" is 2.5, from n = 5"));
    assert_eq!(settled("=round(n / 2)", Field::Count), Settled::Count(2));
    assert_eq!(settled("=-4", Field::Count), Settled::Count(-4));
    assert_eq!(
        settled("=9223372036854775000", Field::Count),
        Settled::Count(9_223_372_036_854_774_784)
    );
    assert!(
        unsettled("=1e19", Field::Count, "count")
            .message()
            .contains("beyond what count can hold")
    );
    assert!(
        unsettled("=-9223372036854775800", Field::Count, "count")
            .message()
            .contains("beyond what count can hold")
    );
}

/// Section 2.6's length limit, as given and as printed.
#[test]
fn an_expression_is_at_most_1000_bytes_as_given_and_as_printed() {
    let at = |n: usize| format!("=1{}", " ".repeat(n - 1));
    let read = Expression::parse(&at(1000)).unwrap();
    assert_eq!(read.canonical(), "=1");
    let error = Expression::parse(&at(1001)).unwrap_err();
    assert_eq!(
        error.message(),
        format!(
            "\"=1{}…\" is 1001 bytes, more than the 1000 an expression may be",
            " ".repeat(38)
        )
    );
    // 999 bytes that print as 1,997: refused at reading.
    let text = format!("=a{}", "+a".repeat(499));
    assert_eq!(text.len() - 1, 999);
    let error = Expression::parse(&text).unwrap_err();
    assert_eq!(
        error.message(),
        format!(
            "\"{text}\" would be written in 1997 bytes, more than the 1000 an expression \
             may be"
        )
    );
    // 502 bytes that print as exactly 1,000: read; one byte more as printed isn't.
    let text = format!("=a{}+abcd", "+a".repeat(248));
    let read = Expression::parse(&text).unwrap();
    assert_eq!(read.canonical().len() - 1, 1000);
    let error = Expression::parse(&format!("{text}e")).unwrap_err();
    assert!(
        error.message().contains("would be written in 1001 bytes"),
        "{}",
        error.message()
    );
}

/// The expression keeps its text as given, prints its own, and lists the names it reads.
#[test]
fn an_expression_keeps_its_text_and_its_names() {
    let read = Expression::parse("= b*a +max( a ,c)").unwrap();
    assert_eq!(read.source(), "= b*a +max( a ,c)");
    assert_eq!(read.canonical(), "=b * a + max(a, c)");
    assert_eq!(read.names(), ["b", "a", "c"]);
    // A call's arguments in the order they're written, so the first unknown is the first
    // read.
    let read = Expression::parse("=hypot(x, y)").unwrap();
    assert_eq!(read.names(), ["x", "y"]);
    assert_eq!(
        read.evaluate(NONE).unwrap_err().message(),
        "\"=hypot(x, y)\" reads x, which no parameter is named"
    );
    assert!(Expression::parse("=pi * 2 mm").unwrap().names().is_empty());
}

/// The largest unit exponent a power may give is i32's: (1 mm)^2147483647 is 1 mm to it.
#[test]
fn a_unit_power_reaches_i32s_largest_exponent() {
    is(
        "=(1 mm)^2147483647",
        1.0,
        Unit {
            length: i32::MAX,
            angle: 0,
        },
    );
}

/// A result of length cubed is a quantity in mm^3, never "a volume" (section 4), and a name
/// no parameter has suggests adding one.
#[test]
fn a_length_cubed_and_an_unknown_names_suggestion_are_worded() {
    assert_eq!(
        unsettled("=d * d * d", Field::Length, "x").message(),
        "\"=d * d * d\" is a quantity in mm^3, and x is a length"
    );
    assert_eq!(
        refused("=v").suggestion(),
        Some("write the name of one of the document's parameters, or add one named v")
    );
}

/// `5 mm^2` reads two ways, (5 mm)^2 = 25 mm^2 and FreeCAD's 5 mm^2, so a unit word is no
/// `^`'s base wherever it comes, refused at the `^` (Fable, 2026-12-17; FreeCAD 1.1.3's
/// TestSpreadsheet: `=5mm^2` is 5 mm^2, `=sqrt(4mm^2)` 2 mm).
#[test]
fn a_unit_word_before_a_power_is_refused_as_reading_two_ways() {
    let two_ways = |unit: &str| {
        format!(
            "^ after the unit {unit} reads two ways: put the value and its unit in parentheses \
             to raise both, as in (5 {unit}) ^ 2, or raise the unit alone, as in 5 * (1 {unit}) \
             ^ 2"
        )
    };
    for (source, column, unit) in [
        ("=5 mm^2", 5, "mm"),
        ("=sqrt(4 mm^2)", 10, "mm"),
        ("=-2 mm^2", 6, "mm"),
        ("=(2) in ^ 2", 8, "in"),
        ("=abs(2) deg^2", 11, "deg"),
        ("=2 * 3 rad ^ -1", 11, "rad"),
    ] {
        assert_eq!(
            unread(source),
            format!(
                "{} can't be read at column {column}: {}",
                serde_json::to_string(source).unwrap(),
                two_ways(unit)
            ),
            "{source}"
        );
    }
    // Both readings, written so they read one way; each suggestion reads, for every unit.
    let area = Unit {
        length: 2,
        angle: 0,
    };
    is("=(5 mm)^2", 25.0, area);
    is("=5 * (1 mm)^2", 5.0, area);
    is("=sqrt(4 * (1 mm)^2)", 2.0, MM);
    is("=sqrt((4 mm)^2)", 4.0, MM);
    for unit in ["mm", "cm", "m", "in", "ft", "deg", "rad"] {
        for written in [format!("=(5 {unit}) ^ 2"), format!("=5 * (1 {unit}) ^ 2")] {
            assert!(Expression::parse(&written).is_ok(), "{written}");
        }
    }
}

/// `log` is reserved, in any case, pointing to ln and log10 (Fable, 2026-12-17): FreeCAD and
/// SolidWorks read it as the natural log, so no parameter may be named it.
#[test]
fn log_is_reserved_pointing_to_ln_and_log10() {
    for (source, word) in [("=log(3)", "log"), ("=LOG(3)", "LOG"), ("=2 * Log", "Log")] {
        let column = source.find(word).unwrap();
        let error = Expression::parse(source).unwrap_err();
        assert_eq!(
            error.message(),
            format!(
                "{} reads {word} at column {column}, which is reserved (not a function)",
                serde_json::to_string(source).unwrap()
            )
        );
        assert_eq!(
            error.suggestion(),
            Some("write ln for the natural log, or log10 for base 10"),
            "{source}"
        );
    }
    assert!(silico_core::expr::is_reserved("log"));
    assert!(silico_core::expr::is_reserved("lOg"));
}

/// A name before `(` is a call of no function, or a product missing its `*` (Fable,
/// 2026-12-17), refused at the name with every function's name; `pi`, a number, a unit, or
/// a `)` before `(` is `( where an operator should be` (section 4.1).
#[test]
fn a_name_called_as_a_function_is_refused_with_the_functions() {
    let functions = "sin, cos, tan, asin, acos, atan, atan2, sqrt, abs, min, max, floor, ceil, \
                     round, exp, ln, log10, pow, and hypot";
    for (source, name, column) in [
        ("=foo(3)", "foo", 1),
        ("=2 * width (3)", "width", 5),
        ("=log2(8)", "log2", 1),
        ("=Sine(30 deg)", "Sine", 1),
    ] {
        let error = Expression::parse(source).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{source}");
        assert_eq!(
            error.message(),
            format!(
                "{} calls {name} at column {column}, which no function is named",
                serde_json::to_string(source).unwrap()
            )
        );
        assert_eq!(
            error.suggestion(),
            Some(
                format!(
                    "the functions are {functions}; to multiply {name} by what follows, write \
                     * between them"
                )
                .as_str()
            )
        );
    }
    for (source, column) in [("=pi(2)", 3), ("=2(3)", 2), ("=(2)(3)", 4), ("=2 mm(3)", 5)] {
        assert_eq!(
            unread(source),
            format!(
                "{} can't be read at column {column}: ( where an operator should be",
                serde_json::to_string(source).unwrap()
            ),
            "{source}"
        );
    }
}

/// Section 4's `{value}`, by hand: a length as the document writes a length, then ` mm`;
/// an angle likewise, then `°`; a number as its shortest round trip; anything else as its
/// shortest round trip, then its unit; a length or an angle past what the document holds
/// as its shortest round trip, then ` mm` or `°`.
#[test]
fn values_in_refusals_are_written_as_section_4_spells_them() {
    // 10 / 3 mm is 3.3333333333333335 as an f64; the document writes it to 6 decimals.
    let third = [("w", Quantity::length(10.0 / 3.0))];
    let error = Expression::parse("=w")
        .unwrap()
        .settle(&third[..], Field::Angle, "x")
        .unwrap_err();
    assert_eq!(error.message(), "\"=w\" is a length, and x is an angle");
    assert_eq!(
        error.cause(),
        Some("\"=w\" is 3.333333 mm, from w = 3.333333 mm")
    );

    // An angle with `°` and no space: theta is 30, so theta * 2 is 60.
    let error = unsettled("=theta * 2", Field::Length, "x");
    assert_eq!(
        error.message(),
        "\"=theta * 2\" is an angle, and x is a length"
    );
    assert_eq!(
        error.cause(),
        Some("\"=theta * 2\" is 60°, from theta = 30°")
    );

    // 40 mm by 40 mm is 1600 mm^2.
    let error = unsettled("=width * d", Field::Count, "x");
    assert_eq!(
        error.message(),
        "\"=width * d\" is a quantity in mm^2, and x is a number with no unit"
    );
    assert_eq!(
        error.cause(),
        Some("\"=width * d\" is 1600 mm^2, from width = 40 mm, d = 40 mm")
    );

    // i64::MAX nanodegrees is about 9.2e9 degrees, so 1e20 degrees is past it.
    assert_eq!(
        unsettled("=1e20 deg", Field::Angle, "x").message(),
        "\"=1e20 deg\" is 1e20°, beyond what x can hold"
    );

    // A base of 0 mm to -1 is outside `^`'s domain, the base written with its unit; the `^`
    // is at column 8.
    assert_eq!(
        refused("=(0 mm) ^ -1").message(),
        "\"=(0 mm) ^ -1\" raises 0 mm to -1 at column 8, outside its domain"
    );
}

/// `nothing after {token}`, the token before the end (section 4.1): an operator, an opening
/// parenthesis, a comma, a `^`, or a unary minus.
#[test]
fn a_text_ending_where_a_value_should_be_names_the_token_before_it() {
    for (source, column, token) in [
        ("=1 -", 4, "-"),
        ("=2 *  ", 6, "*"),
        ("=(", 2, "("),
        ("=max(1,", 7, ","),
        ("=2 ^", 4, "^"),
        ("=-", 2, "-"),
        ("=1 / -", 6, "-"),
    ] {
        assert_eq!(
            unread(source),
            format!(
                "{} can't be read at column {column}: nothing after {token}",
                serde_json::to_string(source).unwrap()
            ),
            "{source}"
        );
    }
}
