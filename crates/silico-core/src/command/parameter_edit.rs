//! Edits of a document's parameters (docs/design/m7.0-parameters.md, section 6.2): one added,
//! at the end or before another; its value or note set; renamed, with every expression that
//! reads it; or removed, while nothing does. Each is given the document the session holds and
//! gives what it did, and the state it leads to ([`Candidate`], made as every edit's is, so
//! refused with the gate's words where the gate refuses it), or none where nothing changes.

use super::Problems;
use super::edit::{Candidate, candidate, shown_field};
use super::parameters::readers;
use super::quoted;
use crate::document::json::{self, Node, Plain, Value};
use crate::document::{
    self, Document, Holder, MAX_NAME_BYTES, Parameter, ParameterField, ParameterValue, Reader,
    Reading, well_formed_name,
};
use crate::expr::{self, Reserved};
use crate::{Error, ErrorCode};

/// What an edit's request suggests for a parameter it names that the document hasn't.
const NAME_ONE: &str = "name a parameter by its name, as the document holds it";

/// The parameter `name` of `document` and its place in the list, or the refusal of a request
/// whose `field` names none: `purpose` ends its message.
fn place_of<'a>(
    document: &'a Document,
    name: &str,
    field: &str,
    purpose: &str,
    suggestion: &str,
) -> Result<(usize, &'a Parameter), Error> {
    document
        .parameters
        .iter()
        .enumerate()
        .find(|(_, parameter)| parameter.name == name)
        .ok_or_else(|| {
            let names: Vec<&str> = document
                .parameters
                .iter()
                .map(|p| p.name.as_str())
                .collect();
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "the document has no parameter {}{purpose}",
                    json::shown(name)
                ),
            )
            .with_parameter(field)
            .with_suggestion(suggestion)
            .with_candidates(expr::nearest(name, &names))
        })
}

/// The parameter a request's `parameter` names.
fn named<'a>(document: &'a Document, name: &str) -> Result<(usize, &'a Parameter), Error> {
    place_of(document, name, "parameter", "", NAME_ONE)
}

/// Why `name` can't be the name of a parameter of `document`, if it can't: its spelling, a
/// reserved word, or one another parameter has, or has but for its case. `renamed` is the
/// place of the parameter to take it, whose own name is no other's.
fn judge_name(
    document: &Document,
    name: &str,
    renamed: Option<usize>,
    field: &str,
) -> Result<(), Error> {
    let refused = |message: String| {
        Err(Error::new(ErrorCode::InvalidInput, message)
            .with_parameter(field)
            .with_suggestion("give it another name"))
    };
    if !well_formed_name(name) {
        return refused(format!(
            "{} isn't a name: a letter or _, then letters, digits, or _, at most {MAX_NAME_BYTES} bytes",
            // Cut short, so a name refused for its length is never repeated whole.
            json::shown(name)
        ));
    }
    if let Some(reserved) = Reserved::of(name) {
        return refused(format!(
            "{} is reserved ({}), and can't name a parameter",
            quoted(name),
            reserved.what()
        ));
    }
    let twin = document
        .parameters
        .iter()
        .enumerate()
        .find(|(at, held)| Some(*at) != renamed && held.name.eq_ignore_ascii_case(name));
    match twin {
        None => Ok(()),
        Some((_, held)) if held.name == name => {
            refused(format!("a parameter is already named {}", quoted(name)))
        }
        Some((_, held)) => refused(format!(
            "a parameter is already named {}, which differs from {} only in case",
            quoted(&held.name),
            quoted(name)
        )),
    }
}

/// What `add_parameter` found: the parameter added, and its place in the list.
pub(super) struct Placed {
    pub(super) parameter: Parameter,
    pub(super) index: usize,
}

/// `parameter`, one as the document writes it, added to `document` before the parameter
/// `before`, or at the end for none. A refusal of its name is at `parameter.name`, whatever
/// else is wrong with it left for the next try; one of its other fields at
/// `parameters.<name>`, as the document's reader and the gate name it.
pub(super) fn add(
    document: &Document,
    mut parameter: Node,
    before: Option<&str>,
) -> Result<(Placed, Option<Candidate>), Problems> {
    json::unplace(&mut parameter);
    let read = document::new_parameter(parameter, |name| {
        judge_name(document, name, None, "parameter.name")
    });
    let index = match before {
        None => Ok(document.parameters.len()),
        Some(name) => place_of(
            document,
            name,
            "before",
            " to add this one before",
            "name a parameter by its name, or give null to add at the end",
        )
        .map(|(at, _)| at),
    };
    let (parameter, index) = match (read, index) {
        (Ok(parameter), Ok(index)) => (parameter, index),
        (read, index) => {
            let mut problems = Problems::none();
            for error in [read.err(), index.err()].into_iter().flatten() {
                problems.push(error);
            }
            return Err(problems);
        }
    };
    let mut edited = document.clone();
    edited.parameters.insert(index, parameter.clone());
    let candidate = candidate(&edited, "parameter")?;
    Ok((Placed { parameter, index }, Some(candidate)))
}

/// What `set_parameter` found: the field's value before and after, as the document writes
/// it (`null` for no note), and the places that read the parameter directly.
pub(super) struct ValueSet {
    pub(super) before: Plain,
    pub(super) after: Plain,
    pub(super) readers: Vec<Reader>,
}

/// `field` (`value` or `note`) of the parameter `name` of `document` set to `value`, read as
/// the document reads that field: a note set to `null` removed.
pub(super) fn set(
    document: &Document,
    name: &str,
    field: &str,
    mut value: Node,
) -> Result<(ValueSet, Option<Candidate>), Problems> {
    let (at, held) = named(document, name)?;
    let field = settable(field)?;
    json::unplace(&mut value);
    let path = format!("parameters.{name}.{}", field.as_str());
    let mut parameter = held.clone();
    match field {
        ParameterField::Value => {
            parameter.value = document::parameter_value(value, held.kind, &path)?;
        }
        ParameterField::Note => {
            parameter.note = match value.value {
                Value::Null => None,
                _ => Some(document::string(value, None, &path)?),
            };
        }
        // Refused by `settable`.
        ParameterField::Kind => {}
    }
    let set = ValueSet {
        before: field.of(held),
        after: field.of(&parameter),
        readers: readers(document, name),
    };
    if parameter == *held {
        return Ok((set, None));
    }
    let mut edited = document.clone();
    if let Some(slot) = edited.parameters.get_mut(at) {
        *slot = parameter;
    }
    Ok((set, Some(candidate(&edited, "value")?)))
}

/// The parameter's field `field` names, one an edit can set; or its refusal.
fn settable(field: &str) -> Result<ParameterField, Error> {
    let refused = |message: String, suggestion: &str| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_parameter("field")
            .with_suggestion(suggestion)
    };
    match field {
        "value" => Ok(ParameterField::Value),
        "note" => Ok(ParameterField::Note),
        "kind" => Err(refused(
            "a parameter's kind can't be set".to_owned(),
            "add a parameter of the kind you want, and remove this one",
        )),
        "name" => Err(refused(
            "a parameter's name can't be set: rename_parameter changes it".to_owned(),
            "rename it with rename_parameter, which rewrites each expression that reads it",
        )),
        _ => Err(refused(
            format!("a parameter has no field {}", shown_field(field)),
            "name one of the parameter's fields",
        )
        .with_candidates(vec!["value".to_owned(), "note".to_owned()])),
    }
}

/// The parameter `name` of `document` named `to`, and each expression that reads it written
/// with that name instead, no other word of it changed (decision 7): the places rewritten, in
/// readers' order.
pub(super) fn rename(
    document: &Document,
    name: &str,
    to: &str,
) -> Result<(Vec<Reader>, Option<Candidate>), Problems> {
    let (at, _) = named(document, name)?;
    if to == name {
        return Ok((Vec::new(), None));
    }
    judge_name(document, to, Some(at), "to")?;
    let mut edited = document.clone();
    let mut rewritten = Vec::new();
    for reading in document::readings(document) {
        let Some(text) = reading.expression.renamed(name, to) else {
            continue;
        };
        match reading.holder {
            Holder::Parameter(at) => {
                if let Some(reader) = edited.parameters.get_mut(at) {
                    reader.value = ParameterValue::Expression(text);
                }
            }
            Holder::Feature(at) => {
                if let Some(reader) = edited.features.get_mut(at) {
                    reader
                        .expressions
                        .insert(reading.reader.field.clone(), text);
                }
            }
        }
        rewritten.push(reading.reader);
    }
    if let Some(parameter) = edited.parameters.get_mut(at) {
        to.clone_into(&mut parameter.name);
    }
    Ok((rewritten, Some(candidate(&edited, "to")?)))
}

/// The parameter `name` removed from `document`: it as the document held it, and its place.
/// Refused while anything reads it, first in all, then each reader where it reads it.
pub(super) fn remove(
    document: &Document,
    name: &str,
) -> Result<(Placed, Option<Candidate>), Problems> {
    let (index, held) = named(document, name)?;
    let reading: Vec<Reading> = document::readings(document)
        .filter(|reading| reading.expression.names().contains(&name))
        .collect();
    if !reading.is_empty() {
        return Err(in_use(name, reading));
    }
    let parameter = held.clone();
    let mut edited = document.clone();
    edited.parameters.remove(index);
    let candidate = candidate(&edited, "parameter")?;
    Ok((Placed { parameter, index }, Some(candidate)))
}

/// The refusal of the removal of `name`, which `reading` read: how many fields read it, then
/// one error for each, as many as are listed.
fn in_use(name: &str, reading: Vec<Reading>) -> Problems {
    let count = reading.len();
    let fields = if count == 1 { "field" } else { "fields" };
    let mut problems = Problems::none();
    problems.push(
        Error::new(
            ErrorCode::InvalidInput,
            format!("{name} is read by {count} {fields}, so it can't be removed"),
        )
        .with_parameter(format!("parameters.{name}"))
        .with_suggestion(format!("write each of them without {name} first")),
    );
    for found in reading {
        problems.push_with(|| {
            let error = Error::new(
                ErrorCode::InvalidInput,
                format!("{} reads {name}", found.expression.quoted()),
            )
            .with_parameter(found.reader.field);
            match found.reader.feature {
                Some(feature) => error.with_feature(feature.as_str()),
                None => error,
            }
        });
    }
    problems
}
