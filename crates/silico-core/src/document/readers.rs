//! Where a document reads its parameters (docs/design/m7.0-parameters.md, section 6.1's
//! `readers`): each expression it holds, a parameter's value's or a feature's field's, and the
//! names it reads. What `parameters` lists, `remove_parameter` refuses by, and
//! `rename_parameter` rewrites.

use super::PROBLEMS_LISTED;
use super::field;
use super::model::{Document, FeatureId};
use super::parameter::{ParameterValue, parameter_keys};
use crate::expr::Expression;

/// A place that holds an expression: a feature's field, by its path, or a parameter's value
/// (`parameters.<name>.value`), which is no feature's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    pub feature: Option<FeatureId>,
    pub field: String,
}

/// The most readers of a parameter an answer lists: as many as it lists problems
/// ([`PROBLEMS_LISTED`]), the rest counted.
pub const READERS_LISTED: usize = PROBLEMS_LISTED;

/// The places that read a parameter: the first [`READERS_LISTED`] of them, in readers' order
/// ([`readings`]), and how many there are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Readers {
    pub listed: Vec<Reader>,
    pub total: usize,
}

impl Readers {
    /// One more, counted and not listed.
    pub(crate) fn count(&mut self) {
        self.total += 1;
    }

    /// One more, after the rest: listed while fewer than [`READERS_LISTED`] are.
    pub(crate) fn push(&mut self, reader: &Reader) {
        self.count();
        if self.listed.len() < READERS_LISTED {
            self.listed.push(reader.clone());
        }
    }
}

/// A place that holds an expression, and the expression: one that reads, so has names.
pub(crate) struct Reading {
    pub(crate) reader: Reader,
    pub(crate) holder: Holder,
    pub(crate) expression: Expression,
}

/// Which of a document's lists holds an expression, and where in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Holder {
    Parameter(usize),
    Feature(usize),
}

/// Each expression `document` holds, in readers' order: the parameters' values', in list
/// order, then the features' fields', in timeline order, then in the order the document
/// writes a feature's fields. One that doesn't read, which only a document the gate refuses
/// holds, reads nothing and is left out.
pub(crate) fn readings(document: &Document) -> impl Iterator<Item = Reading> {
    let keys = parameter_keys(&document.parameters);
    let parameters =
        document
            .parameters
            .iter()
            .enumerate()
            .zip(keys)
            .filter_map(|((at, parameter), key)| match &parameter.value {
                ParameterValue::Expression(text) => reading(
                    Holder::Parameter(at),
                    None,
                    format!("parameters.{key}.value"),
                    text,
                ),
                _ => None,
            });
    let fields = document
        .features
        .iter()
        .enumerate()
        .flat_map(|(at, feature)| {
            field::as_written(feature)
                .into_iter()
                .filter_map(move |(path, text)| {
                    reading(
                        Holder::Feature(at),
                        Some(feature.id.clone()),
                        path.to_owned(),
                        text,
                    )
                })
        });
    parameters.chain(fields)
}

/// The [`readings`] of `document` that read the parameter `name`.
pub(crate) fn readings_of<'a>(
    document: &'a Document,
    name: &'a str,
) -> impl Iterator<Item = Reading> + 'a {
    readings(document).filter(move |reading| reading.expression.names().contains(&name))
}

/// The expression `text` that `holder`'s `field` holds, if it reads.
fn reading(
    holder: Holder,
    feature: Option<FeatureId>,
    field: String,
    text: &str,
) -> Option<Reading> {
    Some(Reading {
        reader: Reader { feature, field },
        holder,
        expression: Expression::parse(text).ok()?,
    })
}
