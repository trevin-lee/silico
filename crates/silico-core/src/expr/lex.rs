//! An expression's text as tokens (section 2.1), each at its column: the characters of the
//! text after `=`, counted from 1.

use super::refuse::Refusal;

/// A token, and the column it starts at.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Token<'a> {
    pub kind: Kind<'a>,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kind<'a> {
    /// A number: as the user spelled it, as the printer writes it, and its value.
    Number(Number<'a>),
    Word(&'a str),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Open,
    Close,
    Comma,
    End,
}

impl Kind<'_> {
    /// The token as a refusal names it.
    pub fn described(&self) -> String {
        match self {
            Kind::Number(number) => format!("the number {}", number.spelled),
            Kind::Word(word) => (*word).to_owned(),
            Kind::Plus => "+".to_owned(),
            Kind::Minus => "-".to_owned(),
            Kind::Star => "*".to_owned(),
            Kind::Slash => "/".to_owned(),
            Kind::Caret => "^".to_owned(),
            Kind::Open => "(".to_owned(),
            Kind::Close => ")".to_owned(),
            Kind::Comma => ",".to_owned(),
            Kind::End => "the end".to_owned(),
        }
    }
}

/// A number literal.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Number<'a> {
    /// As the text writes it: `1e3`, `.5`.
    pub spelled: &'a str,
    /// Its plain decimal, from its digits (section 3.3): `1000`, `0.5`.
    pub plain: String,
    /// The nearest f64 to the decimal it writes.
    pub value: f64,
}

/// The most significant digits a literal may have.
pub const SIGNIFICANT_DIGITS: usize = 17;
/// The longest a literal's plain decimal may be.
pub const PLAIN_CHARACTERS: usize = 32;

/// `text`'s tokens, ending with [`Kind::End`] at the column after its last character.
pub(crate) fn tokens(text: &str) -> Result<Vec<Token<'_>>, Refusal> {
    // A character outside the language first, wherever it is, naming it by its column in
    // characters: every later column is then a byte's too, the text being ASCII.
    for (at, c) in text.chars().enumerate() {
        if !allowed(c) {
            return Err(Refusal::Character {
                character: c,
                column: at + 1,
            });
        }
    }
    let bytes = text.as_bytes();
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(&b) = bytes.get(at) {
        let column = at + 1;
        let single = match b {
            b' ' => {
                at += 1;
                continue;
            }
            b'+' => Some(Kind::Plus),
            b'-' => Some(Kind::Minus),
            b'*' => Some(Kind::Star),
            b'/' => Some(Kind::Slash),
            b'^' => Some(Kind::Caret),
            b'(' => Some(Kind::Open),
            b')' => Some(Kind::Close),
            b',' => Some(Kind::Comma),
            _ => None,
        };
        if let Some(kind) = single {
            tokens.push(Token { kind, column });
            at += 1;
        } else if b.is_ascii_digit() || b == b'.' {
            let end = number_end(bytes, at);
            // A point starts a number only with a digit after it: `.5`, never `.e5`.
            if b == b'.' && !bytes.get(at + 1).is_some_and(u8::is_ascii_digit) {
                return Err(Refusal::Token {
                    column,
                    what: "a point that starts no number".to_owned(),
                });
            }
            let spelled = text.get(at..end).unwrap_or("");
            tokens.push(Token {
                kind: Kind::Number(number(spelled, column)?),
                column,
            });
            at = end;
        } else {
            // A word: a letter or `_`, then letters, digits, and `_`.
            let end = bytes
                .iter()
                .enumerate()
                .skip(at)
                .find(|(_, b)| !(b.is_ascii_alphanumeric() || **b == b'_'))
                .map_or(bytes.len(), |(end, _)| end);
            tokens.push(Token {
                kind: Kind::Word(text.get(at..end).unwrap_or("")),
                column,
            });
            at = end;
        }
    }
    tokens.push(Token {
        kind: Kind::End,
        column: bytes.len() + 1,
    });
    Ok(tokens)
}

/// Whether the language has `c`: ASCII letters and digits, `_`, `.`, the space, and the
/// operators.
fn allowed(c: char) -> bool {
    c.is_ascii_alphanumeric() || " _.+-*/^(),".contains(c)
}

/// Where the number starting at `start` ends: `digits [ "." [ digits ] ] [ exponent ]` or
/// `"." digits [ exponent ]`, the exponent taken only when digits follow its `e` (and its
/// sign), so `2e` is the number 2 and the word `e`.
fn number_end(bytes: &[u8], start: usize) -> usize {
    let digits = |from: usize| {
        bytes
            .iter()
            .skip(from)
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let mut end = start + digits(start);
    if bytes.get(end) == Some(&b'.') {
        end += 1 + digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let signed = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + signed);
        if exponent > 0 {
            end += 1 + signed + exponent;
        }
    }
    end
}

/// The largest exponent read as written: past it, every literal's plain decimal is longer
/// than [`PLAIN_CHARACTERS`] whatever its digits, so it's held there. That holds while the
/// digits before the exponent are fewer than it less [`PLAIN_CHARACTERS`], which a text
/// shorter than a terabyte keeps, though a document's number may be megabytes long; and
/// the point's place, the cap and those digits, stays far inside an `i64`.
const EXPONENT_CAP: i64 = 1 << 40;

/// A literal's plain decimal and value, or why it can't be one.
fn number<'a>(spelled: &'a str, column: usize) -> Result<Number<'a>, Refusal> {
    let (mantissa, exponent) = match spelled.find(['e', 'E']) {
        Some(at) => (
            spelled.get(..at).unwrap_or(""),
            spelled.get(at + 1..).unwrap_or(""),
        ),
        None => (spelled, ""),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let exponent = {
        let (sign, magnitude) = match exponent.strip_prefix('-') {
            Some(rest) => (-1, rest),
            None => (1, exponent.strip_prefix('+').unwrap_or(exponent)),
        };
        sign * magnitude.bytes().fold(0i64, |m, b| {
            (m * 10 + i64::from(b - b'0')).min(EXPONENT_CAP)
        })
    };
    // The digits with the point after `point` of them; leading zeros dropped (each moving
    // the point), trailing zeros dropped (which don't).
    let all: String = whole.chars().chain(fraction.chars()).collect();
    let mut point = whole.len() as i64 + exponent;
    let trimmed = all.trim_start_matches('0');
    point -= (all.len() - trimmed.len()) as i64;
    let digits = trimmed.trim_end_matches('0');
    if digits.len() > SIGNIFICANT_DIGITS {
        return Err(Refusal::Digits {
            spelled: spelled.to_owned(),
            column,
        });
    }
    let count = digits.len() as i64;
    let length = if digits.is_empty() {
        1
    } else if point >= count {
        point
    } else if point > 0 {
        count + 1
    } else {
        2 - point + count
    };
    if length > PLAIN_CHARACTERS as i64 {
        return Err(Refusal::Plain {
            spelled: spelled.to_owned(),
            column,
        });
    }
    let plain = if digits.is_empty() {
        "0".to_owned()
    } else if point >= count {
        format!("{digits}{}", "0".repeat((point - count) as usize))
    } else if point > 0 {
        let (head, tail) = digits.split_at(point as usize);
        format!("{head}.{tail}")
    } else {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    };
    // Rust reads a decimal to the nearest f64 (round to nearest, ties to even).
    let value = plain.parse::<f64>().map_err(|_| Refusal::Plain {
        spelled: spelled.to_owned(),
        column,
    })?;
    Ok(Number {
        spelled,
        plain,
        value,
    })
}

/// Why a decimal can't be a literal (section 2.1): [`literal`]'s refusal, for a caller that
/// words it for its own place (a `number` parameter's value, section 4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bound {
    /// More than [`SIGNIFICANT_DIGITS`] significant digits.
    Digits,
    /// A plain decimal longer than [`PLAIN_CHARACTERS`].
    Plain,
}

/// `spelled`, an unsigned decimal in a literal's grammar (`digits [ "." [ digits ] ]
/// [ exponent ]`, as JSON writes a number without its sign), read as a literal is: its plain
/// decimal, from its digits, and the nearest f64 to it; or the bound it passes.
pub(crate) fn literal(spelled: &str) -> Result<(String, f64), Bound> {
    match number(spelled, 1) {
        Ok(number) => Ok((number.plain, number.value)),
        Err(Refusal::Digits { .. }) => Err(Bound::Digits),
        Err(_) => Err(Bound::Plain),
    }
}
