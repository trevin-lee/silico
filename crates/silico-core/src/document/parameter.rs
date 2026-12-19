//! A document's parameters (docs/design/m7.0-parameters.md, section 3.1; M7.2): named, typed
//! values at the top of the document, after `naming` and before `features`, which its
//! expressions read. Each is a `name`, a `kind` (`length`, `angle`, or `number`), a `value`
//! (a number spelled as its kind is, or an expression, a string starting with `=`), and an
//! optional `note`. Read exactly and written in canonical form here; whether their names,
//! values, and readings fit together is the gate's.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::json::Plain;
use super::quantity::{Angle, Length};
use crate::expr::{self, Bound, Expression};

/// The most bytes a parameter's name may be (section 2.5).
pub const MAX_NAME_BYTES: usize = 64;

/// The most parameters a document may have (section 2.6).
pub const MAX_PARAMETERS: usize = 1000;

/// A parameter: a named, typed value the document's expressions read (section 3.1).
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(
    description = "A parameter: a named value of one kind, which the document's expressions read by its name."
)]
pub struct Parameter {
    /// Its name: a letter or _, then letters, digits, or _, at most 64 bytes, and no reserved
    /// word in any case (a unit, a function, pi, e, tau, log, true, false, if, and, or, not,
    /// mod). Case-sensitive, and each the document's once: two that differ only in case are
    /// refused.
    // As written: the reader takes any string, and the gate judges it.
    #[schemars(schema_with = "name_schema")]
    pub name: String,
    /// What it holds.
    pub kind: ParameterKind,
    /// Its value: a number spelled as its kind is, or an expression.
    pub value: ParameterValue,
    /// A note about it, kept with it (left out when there's none).
    #[schemars(extend("type" = "string"))]
    pub note: Option<String>,
}

/// A parameter's name's schema (its description its field's).
fn name_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({
        "maxLength": MAX_NAME_BYTES,
        "pattern": "^[A-Za-z_][A-Za-z0-9_]*$",
        "type": "string"
    })
}

/// What a parameter holds: a length in millimetres, an angle in degrees, or a number with no
/// unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ParameterKind {
    Length,
    Angle,
    Number,
}

impl ParameterKind {
    pub const ALL: [ParameterKind; 3] = [
        ParameterKind::Length,
        ParameterKind::Angle,
        ParameterKind::Number,
    ];

    /// As the file writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            ParameterKind::Length => "length",
            ParameterKind::Angle => "angle",
            ParameterKind::Number => "number",
        }
    }
}

/// A parameter's value: a number, read as its kind spells one, or an expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParameterValue {
    /// A `length` parameter's number: whole nanometres, as a length field holds one.
    Length(Length),
    /// An `angle` parameter's number: whole nanodegrees, as an angle field holds one.
    Angle(Angle),
    /// A `number` parameter's number, exactly.
    Number(Decimal),
    /// An expression, `=` and its text: its canonical text if it reads, so a document read,
    /// written, and read again is the same; as given if it doesn't, for the gate to refuse.
    Expression(String),
}

impl ParameterValue {
    /// As the document writes it: a number's text, as its kind spells one, or the
    /// expression's string.
    pub fn written(&self) -> Plain {
        match self {
            ParameterValue::Length(length) => Plain::Number(length.to_string()),
            ParameterValue::Angle(angle) => Plain::Number(angle.to_string()),
            ParameterValue::Number(decimal) => Plain::Number(decimal.plain().to_owned()),
            ParameterValue::Expression(text) => Plain::String(text.clone()),
        }
    }

    /// The expression `text` (a string starting with `=`) as a value holds it: its
    /// canonical text if it reads ([`Expression::parse`]), and as given if it doesn't.
    pub fn expression(text: &str) -> ParameterValue {
        match Expression::parse(text) {
            Ok(expression) => ParameterValue::Expression(expression.canonical().to_owned()),
            Err(_) => ParameterValue::Expression(text.to_owned()),
        }
    }
}

impl JsonSchema for ParameterValue {
    fn schema_name() -> Cow<'static, str> {
        "ParameterValue".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let expression = generator.subschema_for::<ExpressionText>();
        json_schema!({
            "description": "A parameter's value: a number, spelled as its kind is (a length in millimetres to at most 6 decimals, an angle in degrees to at most 9, or a number of at most 17 significant digits whose plain decimal is at most 32 characters), or an expression, whose result is exactly the kind's (a length, an angle, or a number with no unit).",
            "oneOf": [{"type": "number"}, expression]
        })
    }
}

/// An expression's schema: what [`ParameterValue::Expression`] holds, described as section 2
/// gives the language.
pub(crate) struct ExpressionText;

impl JsonSchema for ExpressionText {
    fn schema_name() -> Cow<'static, str> {
        "Expression".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "An expression: a string starting with =, worked out from the document's parameters. ASCII, spaces (U+0020) around any token. Numbers: 10, 2.5, .5, 1e3, at most 17 significant digits and a plain decimal of at most 32 characters, never a sign (-8 is minus 8) or a comma. Unit words after a number or a closing parenthesis: mm, cm, m, in, ft (lengths, held in millimetres) and deg, rad (angles, held in degrees). Operators: + - * / and ^ (above unary minus and right to left: -2^2 is -4, 2^3^2 is 512), unary minus, and parentheses. pi; parameters by name; and the functions sin, cos, tan (of an angle), asin, acos, atan, atan2 (giving an angle), sqrt, abs, min, max, floor, ceil, round (half away from zero), exp, ln, log10, pow, and hypot, their arguments separated by commas. Units must agree in +, -, min, max, hypot, and atan2, where a bare number takes the other side's length or angle unit (width - 8 is a length). The result is exactly its place's kind: a length, an angle, or a number with no unit (=40 is no length: write 40 or =40 mm). Lower-case grammar words; reserved in any case: the units, the functions, pi, e, tau, log, true, false, if, and, or, not, mod. At most 1000 bytes after its =, as given and as written, nested at most 64 deep; evaluated in f64 on libm, a parameter's value never rounded.",
            "maxLength": 1001,
            "pattern": "^=",
            "type": "string"
        })
    }
}

/// A `number` parameter's number, held exactly: its plain decimal, from its digits, as an
/// expression's literal is (`1e3` is `1000`, section 3.3), and the nearest f64 to it. Two are
/// equal when their plain decimals are, the f64 being the decimal's.
#[derive(Debug, Clone)]
pub struct Decimal {
    plain: String,
    value: f64,
}

/// Why a number's text isn't a `number` parameter's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalError {
    /// More than a literal's 17 significant digits.
    Digits,
    /// A plain decimal longer than a literal's 32 characters (so 1e400 is never an
    /// infinity, nor 1e-400 a zero).
    Plain,
    /// Zero written with a minus sign, refused as a length's is, so a document has one
    /// spelling of it.
    NegativeZero,
    /// Not a JSON number.
    Malformed,
}

impl Decimal {
    /// The number a JSON number's text writes (`-1.5e3`), held to a literal's bounds
    /// (section 2.1): its plain decimal (`-1500`) and its nearest f64.
    pub fn parse(text: &str) -> Result<Decimal, DecimalError> {
        let (negative, unsigned) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        if !json_number(unsigned) {
            return Err(DecimalError::Malformed);
        }
        let (plain, value) = expr::literal(unsigned).map_err(|bound| match bound {
            Bound::Digits => DecimalError::Digits,
            Bound::Plain => DecimalError::Plain,
        })?;
        if !negative {
            return Ok(Decimal { plain, value });
        }
        if plain == "0" {
            return Err(DecimalError::NegativeZero);
        }
        Ok(Decimal {
            plain: format!("-{plain}"),
            value: -value,
        })
    }

    /// Its plain decimal, as the file writes it.
    pub fn plain(&self) -> &str {
        &self.plain
    }

    /// The nearest f64 to it.
    pub fn value(&self) -> f64 {
        self.value
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Decimal) -> bool {
        self.plain == other.plain
    }
}

impl Eq for Decimal {}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.plain)
    }
}

/// Whether `text` is an unsigned JSON number: `0` or a digit 1 to 9 and digits, then
/// optionally `.` and digits, then optionally `e` or `E`, a sign, and digits.
fn json_number(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes
            .iter()
            .skip(from)
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let whole = digits(0);
    if whole == 0 || (whole > 1 && bytes.first() == Some(&b'0')) {
        return false;
    }
    let mut at = whole;
    if bytes.get(at) == Some(&b'.') {
        let fraction = digits(at + 1);
        if fraction == 0 {
            return false;
        }
        at += 1 + fraction;
    }
    if matches!(bytes.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(bytes.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let exponent = digits(at);
        if exponent == 0 {
            return false;
        }
        at += exponent;
    }
    at == bytes.len()
}

/// Whether `name` is spelled as a parameter's name may be (section 2.5): a letter or `_`,
/// then letters, digits, or `_`, at most [`MAX_NAME_BYTES`]. A reserved word is spelled so;
/// the gate refuses it by its name.
pub fn well_formed_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    name.len() <= MAX_NAME_BYTES
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Each parameter's key in its errors' paths (section 4): `parameters.<key>.value`. Its name,
/// where it's well formed and no parameter before it has it exactly; its index otherwise,
/// counting from 0 (M4.1, decision 15), so no two share a path.
#[derive(Debug, Default)]
pub(crate) struct ParameterKeys {
    named: BTreeSet<String>,
}

impl ParameterKeys {
    /// The key of the parameter at `index`, named `name`, after every one before it.
    pub(crate) fn key(&mut self, index: usize, name: &str) -> String {
        if well_formed_name(name) && self.named.insert(name.to_owned()) {
            name.to_owned()
        } else {
            index.to_string()
        }
    }
}

/// Each of `parameters`' keys in its errors' paths ([`ParameterKeys`]), in order.
pub fn parameter_keys(parameters: &[Parameter]) -> Vec<String> {
    let mut keys = ParameterKeys::default();
    parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| keys.key(index, &parameter.name))
        .collect()
}
