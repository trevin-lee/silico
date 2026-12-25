//! The expression language (docs/design/m7.0-parameters.md, section 2; M7.1): an expression
//! is a string starting with `=`, read into a tree, written back in one canonical spelling,
//! and evaluated over parameters' values to a [`Quantity`], an f64 and a unit, its
//! functions on the `libm` crate in frozen operation sequences, so it's the same bits on
//! every platform. A field then takes its value rounded once ([`Expression::settle`]).
//!
//! No document is read here: where an expression sits, and where its parameters come from,
//! are its caller's. Its refusals are the core's errors, worded as section 4 words them,
//! with no feature or parameter: the caller names the field.

mod eval;
mod lex;
mod parse;
mod print;
mod refuse;
mod words;

#[cfg(test)]
mod reference;
#[cfg(test)]
mod tests;

use crate::document::{
    ANGLE_DECIMALS, Angle, Length, PROPORTION_DECIMALS, Proportion, well_formed_name,
};
use crate::{Error, ErrorCode};

pub use eval::Quantity;
pub use words::{Arity, Function, Reserved, Unit, UnitWord, is_reserved};

pub(crate) use lex::{Bound, PLAIN_CHARACTERS, SIGNIFICANT_DIGITS, literal, number_end};
pub(crate) use refuse::{too_long_plain, too_many_digits};

use eval::{Failure, Verb};
use parse::{Form, Node};
use refuse::Refusal;

/// The most bytes an expression's text may be after its `=`, as given and as printed
/// (section 2.6).
pub const MAX_BYTES: usize = 1000;
/// The most levels an expression may nest (section 2.6): each parenthesis, each function's
/// arguments, each unary minus, and each `^`'s right side.
pub const MAX_DEPTH: usize = 64;
/// The most candidates an unknown name's refusal gives (`references::CANDIDATES`).
const CANDIDATES: usize = crate::references::CANDIDATES;
/// How many edits from an unknown name a candidate may be.
const EDITS: usize = 2;

/// An expression, read: its text as given, its tree, and its canonical text.
#[derive(Debug, Clone)]
pub struct Expression {
    source: String,
    tree: Node,
    canonical: String,
}

/// Where an expression's names find their values: each parameter by its name. Its values
/// are finite, as every value a document holds or an expression gives is: a name's value is
/// taken as it is, where every operation's result is checked.
pub trait Scope {
    /// Every parameter's name, in the document's order.
    fn names(&self) -> Vec<&str>;
    /// The value of the parameter named `name`, exactly, if there is one.
    fn value(&self, name: &str) -> Option<Quantity>;
}

/// Parameters as a list of names and values, in order.
impl<S: AsRef<str>> Scope for [(S, Quantity)] {
    fn names(&self) -> Vec<&str> {
        self.iter().map(|(name, _)| name.as_ref()).collect()
    }

    fn value(&self, name: &str) -> Option<Quantity> {
        self.iter()
            .find(|(n, _)| n.as_ref() == name)
            .map(|(_, value)| *value)
    }
}

/// What a field holds (section 2.7), and so the unit its expression must have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// A length, rounded to whole nanometres.
    Length,
    /// An angle, rounded to whole nanodegrees.
    Angle,
    /// A proportion, rounded to whole billionths.
    Proportion,
    /// A count: a whole number exactly, never rounded.
    Count,
    /// A `number` parameter: no unit, never rounded.
    Number,
}

/// A field's value from its expression (section 2.7).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Settled {
    Length(Length),
    Angle(Angle),
    Proportion(Proportion),
    /// Whole, and inside an `i64`; the field's own range is its own to check.
    Count(i64),
    Number(f64),
}

impl Expression {
    /// `source`, a string starting with `=`, read (section 2.1, 2.2, 2.6), or the first
    /// reason it can't be, at its column.
    pub fn parse(source: &str) -> Result<Expression, Error> {
        Self::read(source).map_err(|refusal| refusal.error(source))
    }

    fn read(source: &str) -> Result<Expression, Refusal> {
        let text = source.strip_prefix('=').ok_or(Refusal::NoEquals)?;
        if text.len() > MAX_BYTES {
            return Err(Refusal::Bytes { bytes: text.len() });
        }
        let tokens = lex::tokens(text)?;
        let tree = parse::parse(&tokens)?;
        let printed = print::print(&tree);
        if printed.len() > MAX_BYTES {
            return Err(Refusal::Printed {
                bytes: printed.len(),
            });
        }
        Ok(Expression {
            source: source.to_owned(),
            tree,
            canonical: format!("={printed}"),
        })
    }

    /// The expression as given, with its `=`.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The expression as the printer writes it, with its `=` (section 3.3).
    pub fn canonical(&self) -> &str {
        &self.canonical
    }

    /// Each name the expression reads, once, in the order it first reads them.
    pub fn names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        let mut stack = vec![&self.tree];
        while let Some(node) = stack.pop() {
            match &node.kind {
                Form::Name(name) => {
                    if !names.contains(&name.as_str()) {
                        names.push(name.as_str());
                    }
                }
                Form::Number { .. } | Form::Pi => {}
                Form::Group { inner, .. } | Form::Negate(inner) => stack.push(inner),
                Form::Call { arguments, .. } => stack.extend(arguments.iter().rev()),
                Form::Binary { left, right, .. } => {
                    stack.push(right);
                    stack.push(left);
                }
            }
        }
        names
    }

    /// The name the expression is alone (`=width`), if it's one name and nothing else, no
    /// parenthesis about it.
    pub fn bare_name(&self) -> Option<&str> {
        match &self.tree.kind {
            Form::Name(name) => Some(name),
            _ => None,
        }
    }

    /// The expression's canonical text, with its `=`, as it reads once the parameter `from`
    /// is named `to`: each word that names `from` replaced, and nothing else (decision 7), or
    /// none where it doesn't read `from`. Only the text: a longer name can take it past
    /// [`MAX_BYTES`], which its field's gate refuses.
    pub(crate) fn renamed(&self, from: &str, to: &str) -> Option<String> {
        if !self.names().contains(&from) {
            return None;
        }
        let mut tree = self.tree.clone();
        let mut stack = vec![&mut tree];
        while let Some(node) = stack.pop() {
            match &mut node.kind {
                Form::Name(name) => {
                    if name == from {
                        to.clone_into(name);
                    }
                }
                Form::Number { .. } | Form::Pi => {}
                Form::Group { inner, .. } | Form::Negate(inner) => stack.push(inner),
                Form::Call { arguments, .. } => stack.extend(arguments),
                Form::Binary { left, right, .. } => stack.extend([&mut **left, &mut **right]),
            }
        }
        Some(format!("={}", print::print(&tree)))
    }

    /// Whether the expression is a number with a unit word and nothing else, negated or not
    /// (`=6 mm`, `=-1 in`): what a value box reads as a plain number (section 7).
    pub fn is_unit_literal(&self) -> bool {
        let number = match &self.tree.kind {
            Form::Negate(inner) => &inner.kind,
            other => other,
        };
        matches!(number, Form::Number { unit: Some(_), .. })
    }

    /// The expression's value over `scope` (sections 2.3, 2.4), never rounded; or why it
    /// has none, naming the parameters it read (section 4.3).
    pub fn evaluate<S: Scope + ?Sized>(&self, scope: &S) -> Result<Quantity, Error> {
        // A name no parameter has first, in the order the text reads them, so a broken
        // reference is found whatever else the expression does.
        if let Some(name) = self.names().into_iter().find(|n| scope.value(n).is_none()) {
            return Err(self.failure(Failure::Unknown(name.to_owned()), scope));
        }
        let lookup = |name: &str| scope.value(name);
        eval::evaluate(&self.tree, &lookup).map_err(|failure| self.failure(failure, scope))
    }

    /// The refusal of `name`, a name the expression reads that no parameter in `scope` has:
    /// `reference_broken`, its candidates the parameters nearest it, its cause each
    /// parameter it read that has a value (section 4.3), as [`evaluate`](Self::evaluate)
    /// refuses it. For a caller that finds the name itself, by every parameter's name, before
    /// the parameters it reads have values.
    pub fn broken<S: Scope + ?Sized>(&self, name: &str, scope: &S) -> Error {
        self.failure(Failure::Unknown(name.to_owned()), scope)
    }

    /// The expression's value over `scope` for a field named `field` (its path, as the
    /// refusals name it), of `kind`, its unit exactly the field's, and **never rounded**: a
    /// parameter's value (section 2.7). A field takes it rounded once
    /// ([`settle`](Self::settle)).
    pub fn evaluate_as<S: Scope + ?Sized>(
        &self,
        scope: &S,
        kind: Field,
        field: &str,
    ) -> Result<Quantity, Error> {
        let value = self.evaluate(scope)?;
        let want = match kind {
            Field::Length => Unit::LENGTH,
            Field::Angle => Unit::ANGLE,
            Field::Proportion | Field::Count | Field::Number => Unit::NONE,
        };
        if value.unit == want {
            return Ok(value);
        }
        let quoted = self.quoted();
        Err(match kind {
            Field::Length | Field::Angle if value.unit == Unit::NONE => {
                let (what, word, held) = if kind == Field::Length {
                    ("a length", "mm", "millimetres")
                } else {
                    ("an angle", "deg", "degrees")
                };
                // The expression the suggestion writes, if it reads: one parenthesis more can
                // pass the depth or the length a text may have.
                let canonical = self.canonical.get(1..).unwrap_or("");
                let suggested = format!("=({canonical}) {word}");
                let how = if Expression::read(&suggested).is_ok() {
                    format!("as in \"{suggested}\"")
                } else {
                    format!("multiplying it by 1 {word}")
                };
                self.refused(
                    value,
                    scope,
                    format!("{quoted} has no unit, and {field} is {what}"),
                )
                .with_suggestion(format!(
                    "give it a unit, {how}; a fixed value can be the number alone, which is \
                     {held}"
                ))
            }
            Field::Length => self.refused(
                value,
                scope,
                format!(
                    "{quoted} is {}, and {field} is a length",
                    value.unit.phrase()
                ),
            ),
            Field::Angle => self.refused(
                value,
                scope,
                format!(
                    "{quoted} is {}, and {field} is an angle",
                    value.unit.phrase()
                ),
            ),
            Field::Proportion | Field::Count | Field::Number => self.refused(
                value,
                scope,
                format!(
                    "{quoted} is {}, and {field} is a number with no unit",
                    value.unit.phrase()
                ),
            ),
        })
    }

    /// The expression's value for a field named `field` (its path, as the refusals name it),
    /// of `kind`: its unit exactly the field's ([`evaluate_as`](Self::evaluate_as)), then
    /// rounded once, a length to whole nanometres and an angle to whole nanodegrees, a
    /// proportion to billionths (each from the f64's exact value, ties to even), a count
    /// whole exactly and a number as it is (section 2.7). The field's own range is its
    /// caller's to check.
    pub fn settle<S: Scope + ?Sized>(
        &self,
        scope: &S,
        kind: Field,
        field: &str,
    ) -> Result<Settled, Error> {
        let value = self.evaluate_as(scope, kind, field)?;
        self.round(value, scope, kind, field)
    }

    /// `value`, the expression's value over `scope` of `kind`'s unit
    /// ([`evaluate_as`](Self::evaluate_as)), rounded for a field named `field` as
    /// [`settle`](Self::settle) rounds it: for a caller that keeps the value before rounding
    /// too, for the cause of a refusal of the field's own (section 4.3).
    pub(crate) fn round<S: Scope + ?Sized>(
        &self,
        value: Quantity,
        scope: &S,
        kind: Field,
        field: &str,
    ) -> Result<Settled, Error> {
        let quoted = self.quoted();
        let canonical = self.canonical.get(1..).unwrap_or("");
        let refused = |message: String| self.refused(value, scope, message);
        let beyond = || refused(format!("{quoted} is {value}, beyond what {field} can hold"));
        Ok(match kind {
            Field::Length => Settled::Length(Length::rounded(value.value).ok_or_else(beyond)?),
            Field::Angle => Settled::Angle(Angle::rounded(value.value).ok_or_else(beyond)?),
            // There's no `Proportion::rounded` yet: billionths are rounded as an angle's
            // nanodegrees are, to the same 9 decimals, by `quantity::round_to` (section 2.7).
            Field::Proportion => Settled::Proportion(
                Angle::rounded(value.value)
                    .map(|angle| Proportion::from_billionths(angle.ndeg()))
                    .ok_or_else(beyond)?,
            ),
            Field::Count => {
                if value.value.fract() != 0.0 {
                    return Err(refused(format!(
                        "{quoted} is {value}, and {field} is a count: a whole number"
                    ))
                    .with_suggestion({
                        let suggested = format!("=round({canonical})");
                        if Expression::read(&suggested).is_ok() {
                            format!("round it, as in \"{suggested}\"")
                        } else {
                            "round it to a whole number with round".to_owned()
                        }
                    }));
                }
                // Whole, so exact: inside an i64 when below 2^63 either way.
                if value.value.abs() >= TWO_TO_THE_63 {
                    return Err(beyond());
                }
                Settled::Count(value.value as i64)
            }
            Field::Number => Settled::Number(value.value),
        })
    }

    /// The expression as the refusals quote it: as given, in double quotes, a control or
    /// invisible character escaped (`command::quoted`).
    pub(crate) fn quoted(&self) -> String {
        crate::command::quoted(&self.source)
    }

    /// A refusal of the expression's `value`, saying `message`, its cause the parameters it
    /// read (section 4.3).
    fn refused<S: Scope + ?Sized>(&self, value: Quantity, scope: &S, message: String) -> Error {
        let error = Error::new(ErrorCode::InvalidInput, message);
        match self.cause_after(value, scope) {
            Some(cause) => error.with_cause(cause),
            None => error,
        }
    }

    /// Each parameter the expression reads that `scope` has, `name = value`, in the
    /// document's order.
    fn readings<S: Scope + ?Sized>(&self, scope: &S) -> Vec<String> {
        let names = self.names();
        scope
            .names()
            .into_iter()
            .filter(|name| names.contains(name))
            .filter_map(|name| scope.value(name).map(|value| format!("{name} = {value}")))
            .collect()
    }

    /// Where an expression stopped: `"={t}" reads {name} = {value}, …`; none if it reads
    /// none.
    fn cause_stopped<S: Scope + ?Sized>(&self, scope: &S) -> Option<String> {
        let read = self.readings(scope);
        (!read.is_empty()).then(|| format!("{} reads {}", self.quoted(), read.join(", ")))
    }

    /// Where it evaluated: `"={t}" is {value}, from {name} = {value}, …`; none if it reads
    /// none. The cause of a refusal of a field's own, of the value its expression gave
    /// (section 4.3's last row).
    pub(crate) fn cause_after<S: Scope + ?Sized>(
        &self,
        value: Quantity,
        scope: &S,
    ) -> Option<String> {
        let read = self.readings(scope);
        (!read.is_empty())
            .then(|| format!("{} is {value}, from {}", self.quoted(), read.join(", ")))
    }

    /// `failure` as an error (section 4.3).
    fn failure<S: Scope + ?Sized>(&self, failure: Failure, scope: &S) -> Error {
        let q = self.quoted();
        let mut suggestion = None;
        let mut code = ErrorCode::InvalidInput;
        let mut candidates = Vec::new();
        let message = match failure {
            Failure::Unknown(name) => {
                code = ErrorCode::ReferenceBroken;
                candidates = nearest(&name, &scope.names());
                // Adding one is offered only where the name could be a parameter's: a word
                // longer than a name may be is read, but a parameter can't take it, nor one
                // a parameter's name matches but for case (its twin would be refused).
                let twin = scope
                    .names()
                    .iter()
                    .any(|held| held.eq_ignore_ascii_case(&name));
                suggestion = Some(if well_formed_name(&name) && !twin {
                    format!(
                        "write the name of one of the document's parameters, or add one named {name}"
                    )
                } else {
                    "write the name of one of the document's parameters".to_owned()
                });
                format!("{q} reads {name}, which no parameter is named")
            }
            Failure::Mismatch {
                verb,
                first,
                other,
                column,
            } => {
                let (a, b) = (first.phrase(), other.phrase());
                let done = match verb {
                    Verb::Add => format!("adds {b} to {a}"),
                    Verb::Subtract => format!("subtracts {b} from {a}"),
                    Verb::Compare => format!("compares {a} with {b}"),
                    Verb::Hypot => format!("takes the hypot of {a} and {b}"),
                    Verb::Atan2 => format!("takes the atan2 of {a} and {b}"),
                };
                format!("{q} {done} at column {column}")
            }
            Failure::Unitless { function, argument } => {
                let name = function.name();
                let with_unit = if !argument.is_empty()
                    && argument.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                {
                    format!("{argument} deg")
                } else {
                    format!("({argument}) deg")
                };
                suggestion = Some(format!("give the angle a unit, as in {name}({with_unit})"));
                format!("{q} takes the {name} of {argument}, which has no unit")
            }
            Failure::Takes { function, unit } => {
                format!("{q} takes the {} of {}", function.name(), unit.phrase())
            }
            Failure::Exponent { unit, column } => format!(
                "{q} raises to {} at column {column}: an exponent has no unit",
                unit.phrase()
            ),
            Failure::Root { unit } => format!("{q} takes the square root of {}", unit.phrase()),
            Failure::NotWhole { unit, exponent } => format!(
                "{q} raises {} to {}, which isn't whole",
                unit.phrase(),
                eval::number(exponent)
            ),
            Failure::Domain { function, argument } => format!(
                "{q} takes the {} of {argument}, outside its domain",
                function.name()
            ),
            Failure::PowerDomain {
                base,
                exponent,
                column,
            } => format!(
                "{q} raises {base} to {} at column {column}, outside its domain",
                eval::number(exponent)
            ),
            Failure::Zero { column } => format!("{q} divides by 0 at column {column}"),
            Failure::Overflow { column } => format!("{q} overflows at column {column}"),
        };
        let mut error = Error::new(code, message);
        if let Some(cause) = self.cause_stopped(scope) {
            error = error.with_cause(cause);
        }
        if let Some(suggestion) = suggestion {
            error = error.with_suggestion(suggestion);
        }
        if !candidates.is_empty() {
            error = error.with_candidates(candidates);
        }
        error
    }
}

// A proportion is rounded as an angle is (`Expression::settle`).
const _: () = assert!(ANGLE_DECIMALS == PROPORTION_DECIMALS);

/// 2^63, one past the largest count an `i64` holds.
const TWO_TO_THE_63: f64 = 9_223_372_036_854_775_808.0;

/// The parameters within [`EDITS`] edits of `name` (each an insertion, a deletion, or a
/// substitution, after ASCII lower-casing), nearest first, ties in `names`' order, at most
/// [`CANDIDATES`] (section 4.3).
pub(crate) fn nearest(name: &str, names: &[&str]) -> Vec<String> {
    let wanted = name.to_ascii_lowercase();
    let mut near: Vec<(usize, usize, &str)> = names
        .iter()
        .enumerate()
        .filter_map(|(at, candidate)| {
            edits(&wanted, &candidate.to_ascii_lowercase())
                .filter(|&d| d <= EDITS)
                .map(|d| (d, at, *candidate))
        })
        .collect();
    near.sort_by_key(|&(d, at, _)| (d, at));
    near.into_iter()
        .take(CANDIDATES)
        .map(|(_, _, candidate)| candidate.to_owned())
        .collect()
}

/// The edits from `a` to `b`, by bytes, or none past [`EDITS`]. Only the cells within
/// [`EDITS`] of the table's diagonal are worked out, every other being past it, so a pair of
/// names costs their length times five, not their lengths multiplied: a thousand parameters'
/// unknown names each against every name (the gate's worst) stay quick.
fn edits(a: &str, b: &str) -> Option<usize> {
    /// Any count past [`EDITS`]: every cell outside the band, and every cell past it.
    const FAR: usize = EDITS + 1;
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len().abs_diff(b.len()) > EDITS {
        return None;
    }
    // The row before, and the row being worked out: `a`'s first i bytes to `b`'s first j.
    let mut row: Vec<usize> = (0..=b.len()).map(|j| j.min(FAR)).collect();
    let mut next = vec![FAR; b.len() + 1];
    for (i, x) in (1usize..).zip(a) {
        let low = i.saturating_sub(EDITS);
        let high = (i + EDITS).min(b.len());
        // The band's neighbours, outside it, are FAR: the cell left of it in this row, and
        // the cell above its last, which the row before's band ended short of.
        if let Some(cell) = low.checked_sub(1).and_then(|j| next.get_mut(j)) {
            *cell = FAR;
        }
        if let Some(cell) = row.get_mut(i + EDITS) {
            *cell = FAR;
        }
        let mut least = FAR;
        for j in low..=high {
            let cell = match j.checked_sub(1) {
                None => i.min(FAR),
                Some(before) => {
                    let at = |row: &[usize], j: usize| row.get(j).copied().unwrap_or(FAR);
                    let diagonal = at(&row, before) + usize::from(b.get(before) != Some(x));
                    let up = at(&row, j) + 1;
                    let left = at(&next, before) + 1;
                    diagonal.min(up).min(left).min(FAR)
                }
            };
            if let Some(slot) = next.get_mut(j) {
                *slot = cell;
            }
            least = least.min(cell);
        }
        if least == FAR {
            return None;
        }
        std::mem::swap(&mut row, &mut next);
    }
    row.last().copied().filter(|&d| d <= EDITS)
}
