//! The validation gate's rules for the `parameters` block (docs/design/m7.0-parameters.md,
//! sections 2.5 to 2.7 and 4.2; M7.2), and the parameters' values, evaluated:
//!
//! - each name spelled as a name (a letter or `_`, then letters, digits, or `_`, at most 64
//!   bytes), no reserved word in any case, each the document's once, and no two alike but
//!   for case;
//! - at most [`MAX_PARAMETERS`];
//! - each expression read, no parameter reading itself, no parameters reading each other
//!   round a cycle (named whole), and every name it reads a parameter's (`reference_broken`
//!   otherwise, with the nearest names as candidates);
//! - each evaluated after the parameters it reads, and among those that read none of each
//!   other in list order, to an f64 quantity **never rounded** (section 2.7), its unit
//!   exactly its kind's (section 4.3).
//!
//! A parameter is named in its errors' paths by its key ([`parameter_keys`]): its name, or
//! its index where its name is malformed or an earlier parameter's exactly. Every refusal
//! is `feature` null, found from the text alone.

use std::collections::{BTreeMap, BTreeSet};

use super::json::shown;
use super::parameter::{
    MAX_NAME_BYTES, MAX_PARAMETERS, Parameter, ParameterKind, ParameterValue, parameter_keys,
    well_formed_name,
};
use super::validate::Problems;
use crate::command::quoted;
use crate::error::listed;
use crate::expr::{Expression, Field, Quantity, Reserved, Scope};
use crate::{Error, ErrorCode};

/// The parameters' values as the gate evaluated them: each name and its value, in list
/// order, never rounded (section 2.7). Two are equal when their names, units, and values'
/// bits are.
#[derive(Debug, Clone, Default)]
pub(crate) struct Evaluated(Vec<(String, Quantity)>);

impl Evaluated {
    pub(crate) fn as_slice(&self) -> &[(String, Quantity)] {
        &self.0
    }
}

impl PartialEq for Evaluated {
    fn eq(&self, other: &Evaluated) -> bool {
        self.0.len() == other.0.len()
            && self.0.iter().zip(&other.0).all(|((a, x), (b, y))| {
                a == b && x.unit == y.unit && x.value.to_bits() == y.value.to_bits()
            })
    }
}

impl Eq for Evaluated {}

/// A parameter's problem, found before its error is made: an unknown name's error, whose
/// candidates cost the most to find, is made only if it's listed.
enum Fault {
    Refused(Error),
    /// A name the parameter's expression reads that no parameter has.
    Unknown(String),
}

/// A parameter's value, read.
enum Value {
    /// A number, as a quantity in the kind's unit.
    Literal(Quantity),
    Expression(Expression),
    /// An expression that doesn't read, refused.
    Unread,
}

/// Where the parameters' expressions, and features' ([`super::field`]), find their names:
/// every parameter's name that an expression could read, once, in list order (for
/// candidates and causes), and the values of those that may be read, as they're evaluated.
pub(super) struct Known<'a> {
    pub(super) names: Vec<&'a str>,
    pub(super) values: BTreeMap<&'a str, Quantity>,
}

impl Scope for Known<'_> {
    fn names(&self) -> Vec<&str> {
        self.names.clone()
    }

    fn value(&self, name: &str) -> Option<Quantity> {
        self.values.get(name).copied()
    }
}

/// The field an expression of `kind` evaluates for: its unit is exactly the kind's.
fn field(kind: ParameterKind) -> Field {
    match kind {
        ParameterKind::Length => Field::Length,
        ParameterKind::Angle => Field::Angle,
        ParameterKind::Number => Field::Number,
    }
}

/// The f64 nearest the decimal `text` writes (a length's millimetres, an angle's degrees, as
/// the document writes them), correctly rounded: dividing the integer in f64 rounds twice
/// past 2^53 of it. `fallback` for a text that isn't a decimal, which the document's
/// quantities never write.
fn nearest(text: &str, fallback: f64) -> f64 {
    text.parse().unwrap_or(fallback)
}

/// A refusal of the document's own, at `path`.
fn refusal(path: String, message: String, suggestion: impl Into<String>) -> Error {
    Error::new(ErrorCode::InvalidInput, message)
        .with_parameter(path)
        .with_suggestion(suggestion)
}

/// What a refusal of a parameter's name suggests, the gate's and an edit's alike.
pub(crate) const ANOTHER_NAME: &str = "give it another name";

/// Why `name` isn't spelled as a parameter's name may be ([`well_formed_name`]), if it isn't:
/// the words after what names it (section 4.2). Cut short, as the reader shows a document's
/// strings: a name refused for its length is never repeated whole.
pub(crate) fn misspelling(name: &str) -> Option<String> {
    (!well_formed_name(name)).then(|| {
        format!(
            "{} isn't a name: a letter or _, then letters, digits, or _, at most {MAX_NAME_BYTES} bytes",
            shown(name)
        )
    })
}

/// Why `name` can't name a parameter, if it's a word the language keeps (section 4.2).
pub(crate) fn reservation(name: &str) -> Option<String> {
    Reserved::of(name).map(|reserved| {
        format!(
            "{} is reserved ({}), and can't name a parameter",
            quoted(name),
            reserved.what()
        )
    })
}

/// What [`run`] hands each problem to, as it's found: the place of the parameter whose it is
/// (none for the document's count of them), and what makes its error, so one that isn't
/// listed is never made.
type Found<'a> = &'a mut dyn FnMut(Option<usize>, &mut dyn FnMut() -> Error);

/// Each problem with `parameters`, added to `problems` in list order (each parameter's
/// name's, then its value's), after the document's count; and every parameter's value,
/// evaluated, in list order, where none has a problem.
pub(super) fn check(parameters: &[Parameter], problems: &mut Problems) -> Evaluated {
    let _span =
        tracing::debug_span!("parameters_validate", parameters = parameters.len()).entered();
    Evaluated(
        parameters
            .iter()
            .zip(run(parameters, &mut |_, error| problems.add(error)))
            .filter_map(|(parameter, value)| value.map(|value| (parameter.name.clone(), value)))
            .collect(),
    )
}

/// Each of `parameters`' values as the gate evaluates it, in list order, or `None` for one
/// it doesn't (docs/design/m7.0-parameters.md, section 6.4's `(?)`): best effort, for a
/// document the gate refuses too, each value worked out as [`check`] works it out, whatever
/// the others' problems. A value that doesn't read, reads itself, a cycle, a name no
/// parameter has, or one refused (or whose name is), or isn't its kind's, is `None`; and
/// every one is where there are more than [`MAX_PARAMETERS`], whose values the gate leaves
/// unworked.
pub fn evaluate(parameters: &[Parameter]) -> Vec<Option<Quantity>> {
    let _span =
        tracing::debug_span!("parameters_evaluate", parameters = parameters.len()).entered();
    run(parameters, &mut |_, _| {})
}

/// Each of `parameters`' values as [`evaluate`] gives them, with the first problem [`check`]
/// finds at that parameter's own path, if it finds one: what the `parameters` read says of
/// each (docs/design/m7.0-parameters.md, section 6.1). A parameter that only reads one
/// refused, or a cycle's members past the one that names it, has neither; nor does any where
/// there are more than [`MAX_PARAMETERS`], whose one problem is the document's.
pub(crate) fn judged(parameters: &[Parameter]) -> Vec<(Option<Quantity>, Option<Error>)> {
    let _span = tracing::debug_span!("parameters_judge", parameters = parameters.len()).entered();
    let mut first: Vec<Option<Error>> = parameters.iter().map(|_| None).collect();
    let values = run(parameters, &mut |index, error| {
        if let Some(slot) = index.and_then(|index| first.get_mut(index))
            && slot.is_none()
        {
            *slot = Some(error());
        }
    });
    values.into_iter().zip(first).collect()
}

/// [`check`]'s work: each problem handed to `found`, and each parameter's value or `None`,
/// in list order.
fn run(parameters: &[Parameter], found: Found<'_>) -> Vec<Option<Quantity>> {
    let count = parameters.len();
    if count > MAX_PARAMETERS {
        // The rest go unchecked: the document can't be taken until it has fewer, and a
        // document of a million costs no more to refuse than to read.
        found(None, &mut || {
            refusal(
                "parameters".to_owned(),
                format!(
                    "the document has {count} parameters, more than the {MAX_PARAMETERS} it may have"
                ),
                format!("remove parameters until there are at most {MAX_PARAMETERS}"),
            )
        });
        return vec![None; count];
    }
    let keys = parameter_keys(parameters);
    let path = |index: usize, field: &str| format!("parameters.{}.{field}", keys[index]);
    let mut faults: Vec<(usize, Fault)> = Vec::new();
    // Whether a parameter's name is refused, so no expression may read it.
    let mut misnamed = vec![false; count];

    // Names: spelling, reserved words, and each once. Each well-formed name that isn't
    // reserved, with its holders in list order; and each name refused for its spelling,
    // which an expression may still read (a word longer than a name may be).
    let mut holders: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut misspelt: BTreeSet<&str> = BTreeSet::new();
    for (index, parameter) in parameters.iter().enumerate() {
        let name = parameter.name.as_str();
        if let Some(fault) = misspelling(name) {
            faults.push((
                index,
                Fault::Refused(refusal(
                    path(index, "name"),
                    format!("parameter {index}'s name {fault}"),
                    ANOTHER_NAME,
                )),
            ));
            misnamed[index] = true;
            misspelt.insert(name);
            continue;
        }
        if let Some(fault) = reservation(name) {
            faults.push((
                index,
                Fault::Refused(refusal(path(index, "name"), fault, ANOTHER_NAME)),
            ));
            misnamed[index] = true;
            continue;
        }
        let held = holders.entry(name).or_default();
        if !held.is_empty() {
            faults.push((
                index,
                Fault::Refused(refusal(
                    path(index, "name"),
                    format!("two parameters are named {}", quoted(name)),
                    "give one of them another name",
                )),
            ));
            misnamed[index] = true;
        }
        held.push(index);
    }
    // Names alike but for case: each name's first holder, against the first of its case's
    // (or, the first, against the second).
    let mut folded: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for held in holders.values() {
        folded
            .entry(parameters[held[0]].name.to_ascii_lowercase())
            .or_default()
            .push(held[0]);
    }
    for twins in folded.values_mut() {
        if twins.len() < 2 {
            continue;
        }
        twins.sort_unstable();
        let (first, second) = (twins[0], twins[1]);
        for &index in twins.iter() {
            let other = if index == first { second } else { first };
            let (a, b) = (index.min(other), index.max(other));
            faults.push((
                index,
                Fault::Refused(refusal(
                    path(index, "name"),
                    format!(
                        "two parameters are named {} and {}, which differ only in case",
                        quoted(&parameters[a].name),
                        quoted(&parameters[b].name)
                    ),
                    "give one of them another name",
                )),
            ));
            misnamed[index] = true;
        }
    }

    // Values, read.
    let values: Vec<Value> = parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| match &parameter.value {
            ParameterValue::Length(length) => {
                Value::Literal(Quantity::length(nearest(&length.to_string(), length.mm())))
            }
            ParameterValue::Angle(angle) => Value::Literal(Quantity::angle(nearest(
                &angle.to_string(),
                angle.degrees(),
            ))),
            ParameterValue::Number(number) => Value::Literal(Quantity::number(number.value())),
            ParameterValue::Expression(text) => match Expression::parse(text) {
                Ok(expression) => Value::Expression(expression),
                Err(error) => {
                    faults.push((
                        index,
                        Fault::Refused(error.with_parameter(path(index, "value"))),
                    ));
                    Value::Unread
                }
            },
        })
        .collect();

    // What each reads: the parameter holding each name it reads, where one alone holds it,
    // once each, in the order it reads them (`names` gives each name once, and each holder
    // holds one); and whether it reads a name no one parameter holds: two hold it, or none,
    // a name refused for its spelling or one no parameter has, which `unknown` tells on its
    // own before this is asked.
    let mut reads: Vec<Vec<usize>> = vec![Vec::new(); count];
    let mut reads_unheld = vec![false; count];
    for (index, value) in values.iter().enumerate() {
        let Value::Expression(expression) = value else {
            continue;
        };
        for name in expression.names() {
            match holders.get(name).map(Vec::as_slice) {
                Some(&[holder]) => reads[index].push(holder),
                _ => reads_unheld[index] = true,
            }
        }
    }

    // Cycles: each set of parameters that read each other, named whole from its member
    // first in list order, round it once; a parameter that reads itself on its own.
    let component = components(&reads);
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, &c) in component.iter().enumerate() {
        members.entry(c).or_default().push(index);
    }
    for (&c, members) in &members {
        let first = members[0];
        let text = |index: usize| match &values[index] {
            Value::Expression(expression) => {
                format!(
                    "{} = {}",
                    parameters[index].name,
                    quoted(expression.source())
                )
            }
            Value::Literal(_) | Value::Unread => String::new(),
        };
        if members.len() == 1 {
            if reads[first].contains(&first) {
                faults.push((
                    first,
                    Fault::Refused(refusal(
                        path(first, "value"),
                        format!(
                            "parameter {} reads itself: {}",
                            parameters[first].name,
                            text(first)
                        ),
                        "give it a value that doesn't read it",
                    )),
                ));
            }
            continue;
        }
        let walk = round(first, &reads, |index| component[index] == c);
        let names: Vec<String> = walk
            .iter()
            .map(|&index| parameters[index].name.clone())
            .collect();
        let texts: Vec<String> = walk.iter().map(|&index| text(index)).collect();
        faults.push((
            first,
            Fault::Refused(refusal(
                path(first, "value"),
                format!(
                    "parameters {} read each other: {}",
                    listed(&names),
                    texts.join(", ")
                ),
                if walk.len() == 2 {
                    "give one of them a value that reads neither"
                } else {
                    "give one of them a value that reads none of the others"
                },
            )),
        ));
    }

    // Evaluation: each after the parameters it reads, among those ready in list order.
    let mut known = Known {
        names: {
            let mut named: Vec<(usize, &str)> = holders
                .iter()
                .map(|(&name, held)| (held[0], name))
                .collect();
            named.sort_unstable();
            named.into_iter().map(|(_, name)| name).collect()
        },
        values: BTreeMap::new(),
    };
    let unknown = |expression: &Expression| {
        expression
            .names()
            .into_iter()
            .find(|name| !holders.contains_key(name) && !misspelt.contains(name))
            .map(str::to_owned)
    };
    let mut waiting: Vec<usize> = reads.iter().map(Vec::len).collect();
    let mut readers: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (index, read) in reads.iter().enumerate() {
        for &holder in read {
            readers[holder].push(index);
        }
    }
    let mut ready: BTreeSet<usize> = (0..count).filter(|&i| waiting[i] == 0).collect();
    let mut evaluated: Vec<Option<Quantity>> = vec![None; count];
    let mut done = vec![false; count];
    while let Some(index) = ready.pop_first() {
        done[index] = true;
        let parameter = &parameters[index];
        evaluated[index] = match &values[index] {
            Value::Literal(quantity) => Some(*quantity),
            Value::Unread => None,
            Value::Expression(expression) => {
                if let Some(name) = unknown(expression) {
                    faults.push((index, Fault::Unknown(name)));
                    None
                } else if reads_unheld[index]
                    || reads[index]
                        .iter()
                        .any(|&holder| known.value(&parameters[holder].name).is_none())
                {
                    // It reads a parameter that was refused (or whose name is), which is
                    // reported where it is: refusing this one too would report one cause
                    // once for every parameter downstream of it.
                    None
                } else {
                    match expression.evaluate_as(
                        &known,
                        field(parameter.kind),
                        &path(index, "value"),
                    ) {
                        Ok(quantity) => Some(quantity),
                        Err(error) => {
                            faults.push((
                                index,
                                Fault::Refused(error.with_parameter(path(index, "value"))),
                            ));
                            None
                        }
                    }
                }
            }
        };
        // A name held once, and not refused, may be read.
        if let Some(quantity) = evaluated[index]
            && !misnamed[index]
            && holders.get(parameter.name.as_str()).map(Vec::len) == Some(1)
        {
            known.values.insert(parameter.name.as_str(), quantity);
        }
        for &reader in &readers[index] {
            waiting[reader] -= 1;
            if waiting[reader] == 0 {
                ready.insert(reader);
            }
        }
    }
    // Those in a cycle, or reading one, never evaluate; a name none has is still theirs to
    // be told of.
    for (index, value) in values.iter().enumerate() {
        if let (false, Value::Expression(expression)) = (done[index], value)
            && let Some(name) = unknown(expression)
        {
            faults.push((index, Fault::Unknown(name)));
        }
    }

    // In list order, each parameter's faults in the order they were found.
    faults.sort_by_key(|&(index, _)| index);
    for (index, fault) in faults {
        match fault {
            Fault::Refused(error) => found(Some(index), &mut || error.clone()),
            Fault::Unknown(name) => {
                if let Value::Expression(expression) = &values[index] {
                    found(Some(index), &mut || {
                        expression
                            .broken(&name, &known)
                            .with_parameter(path(index, "value"))
                    });
                }
            }
        }
    }
    evaluated
}

/// Each node's strongly connected component in the graph whose edges are `reads` (Kosaraju's,
/// without recursion, so a chain of a thousand is no deeper than one).
fn components(reads: &[Vec<usize>]) -> Vec<usize> {
    let count = reads.len();
    // Each node in the order its search finishes.
    let mut finished = Vec::with_capacity(count);
    let mut seen = vec![false; count];
    for start in 0..count {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![(start, 0)];
        while let Some((node, next)) = stack.last_mut() {
            if let Some(&to) = reads[*node].get(*next) {
                *next += 1;
                if !seen[to] {
                    seen[to] = true;
                    stack.push((to, 0));
                }
            } else {
                finished.push(*node);
                stack.pop();
            }
        }
    }
    let mut read_by: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (node, read) in reads.iter().enumerate() {
        for &to in read {
            read_by[to].push(node);
        }
    }
    let mut component = vec![usize::MAX; count];
    let mut next = 0;
    for &start in finished.iter().rev() {
        if component[start] != usize::MAX {
            continue;
        }
        component[start] = next;
        let mut stack = vec![start];
        while let Some(node) = stack.pop() {
            for &from in &read_by[node] {
                if component[from] == usize::MAX {
                    component[from] = next;
                    stack.push(from);
                }
            }
        }
        next += 1;
    }
    component
}

/// A cycle's members from `first`, round it once: each in the order a search from `first`
/// reaches it, following each one's reads in the order it reads them, within the cycle
/// (`within`). Where each reads one other member, as in every simple cycle, that's the
/// cycle's own order.
fn round(first: usize, reads: &[Vec<usize>], within: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut walk = vec![first];
    let mut stack = vec![(first, 0)];
    while let Some((node, next)) = stack.last_mut() {
        if let Some(&to) = reads[*node].get(*next) {
            *next += 1;
            if within(to) && !walk.contains(&to) {
                walk.push(to);
                stack.push((to, 0));
            }
        } else {
            stack.pop();
        }
    }
    walk
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::Unit;

    fn of(values: &[(&str, f64, Unit)]) -> Evaluated {
        Evaluated(
            values
                .iter()
                .map(|&(name, value, unit)| (name.to_owned(), Quantity::new(value, unit)))
                .collect(),
        )
    }

    #[test]
    fn evaluated_values_are_equal_by_their_names_units_and_bits() {
        let one = of(&[("a", 0.0, Unit::LENGTH), ("b", f64::NAN, Unit::NONE)]);
        assert_eq!(one, one.clone());
        // -0 is 0 as an f64, but not by its bits.
        assert_ne!(
            one,
            of(&[("a", -0.0, Unit::LENGTH), ("b", f64::NAN, Unit::NONE)])
        );
        assert_ne!(
            one,
            of(&[("a", 0.0, Unit::ANGLE), ("b", f64::NAN, Unit::NONE)])
        );
        assert_ne!(
            one,
            of(&[("A", 0.0, Unit::LENGTH), ("b", f64::NAN, Unit::NONE)])
        );
        assert_ne!(one, of(&[("a", 0.0, Unit::LENGTH)]));
        assert_ne!(of(&[("a", 0.0, Unit::LENGTH)]), one);
    }
}
