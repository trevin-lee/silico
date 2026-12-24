//! M7.5's parameters read, `parameters` (docs/design/m7.0-parameters.md, section 6.1): each
//! parameter of the document, as the document holds it, with its value worked out, the places
//! that read it, and its own first problem. It asks no worker anything: every value is worked
//! out from the document alone.

use std::collections::BTreeMap;

use super::{ModelChoice, ReadCommand, Running, SessionId, Sessions};
use crate::Error;
use crate::document::json::Plain;
use crate::document::{
    self, Document, Parameter, ParameterKind, ParameterValue, Reader, judged_parameters,
};
use crate::expr::Quantity;
use crate::kernel::Clients;

impl<P: Clients + 'static> Sessions<P> {
    /// `parameters`: the parameters of the document whose model `model` names, in the
    /// document's order ([`ParametersRead`]). Read as every model is
    /// ([`read_model`](Self::read_model)): the current one queued, waiting for the revision's
    /// rebuild, or the newest published at once, whose own document's it gives. A document the
    /// gate refused is answered, not refused, each parameter's own problem beside it, so one
    /// can be mended by what it says; a text that doesn't read as a document is refused, with
    /// the reader's error, as [`outline`](Self::outline) refuses it.
    pub fn parameters(&self, session: &SessionId, model: ModelChoice) -> Running<ParametersRead> {
        self.read_model_or(
            session,
            ReadCommand::Parameters,
            model,
            |read| {
                let _span =
                    tracing::info_span!("parameters", model = read.model_read().of.as_str())
                        .entered();
                Ok(self::read(read.model().document()))
            },
            |_, gated| {
                let _span = tracing::info_span!("parameters", refused = true).entered();
                Ok(self::read(gated.document().map_err(Clone::clone)?))
            },
        )
    }
}

/// What `parameters` answers: each parameter, in the document's order.
#[derive(Debug, Clone, PartialEq)]
pub struct ParametersRead {
    pub parameters: Vec<ParameterRead>,
}

/// One parameter, as `parameters` answers it.
#[derive(Debug, Clone, PartialEq)]
pub struct ParameterRead {
    pub name: String,
    pub kind: ParameterKind,
    /// Its value as a number: millimetres or degrees, rounded as the document writes one, or a
    /// `number`'s shortest round trip. None where it wasn't worked out: a problem of its own,
    /// or of a parameter it reads.
    pub value: Option<Plain>,
    /// The expression it holds, with its `=`: none for a plain number.
    pub expression: Option<String>,
    pub note: Option<String>,
    /// Each place that reads it itself, not through another parameter: the parameters, in
    /// list order, then the features' fields, in timeline order, each feature's as the
    /// document writes them. A name two parameters have is the first's.
    pub readers: Vec<Reader>,
    /// The first problem the gate finds at its own path.
    pub problem: Option<Error>,
}

/// `document`'s parameters as `parameters` answers them, whether the gate takes it or not.
pub fn read(document: &Document) -> ParametersRead {
    let mut readers: BTreeMap<&str, Vec<Reader>> = document
        .parameters
        .iter()
        .map(|parameter| (parameter.name.as_str(), Vec::new()))
        .collect();
    for reading in document::readings(document) {
        for name in reading.expression.names() {
            if let Some(readers) = readers.get_mut(name) {
                readers.push(reading.reader.clone());
            }
        }
    }
    let parameters = document
        .parameters
        .iter()
        .zip(judged_parameters(&document.parameters))
        .map(|(parameter, (value, problem))| {
            let Parameter {
                name,
                kind,
                value: held,
                note,
            } = parameter;
            ParameterRead {
                name: name.clone(),
                kind: *kind,
                value: value.map(|value| shown(held, &value)),
                expression: match held {
                    ParameterValue::Expression(text) => Some(text.clone()),
                    _ => None,
                },
                note: note.clone(),
                // Taken by the first of a name, so a name repeated a thousand times isn't
                // answered with its readers a thousand times over.
                readers: readers.remove(name.as_str()).unwrap_or_default(),
                problem,
            }
        })
        .collect();
    ParametersRead { parameters }
}

/// `value`, the worked-out value of a parameter holding `held`, as a read gives it: a length's
/// or an angle's number exactly as the document holds it, and any other rounded for display
/// ([`Quantity::plain`]).
fn shown(held: &ParameterValue, value: &Quantity) -> Plain {
    match held {
        ParameterValue::Length(_) | ParameterValue::Angle(_) => held.written(),
        ParameterValue::Number(_) | ParameterValue::Expression(_) => Plain::Number(value.plain()),
    }
}

/// The places of `document` that read the parameter `name` themselves, in the order
/// [`ParameterRead::readers`] gives them.
pub(super) fn readers(document: &Document, name: &str) -> Vec<Reader> {
    document::readings(document)
        .filter(|reading| reading.expression.names().contains(&name))
        .map(|reading| reading.reader)
        .collect()
}
