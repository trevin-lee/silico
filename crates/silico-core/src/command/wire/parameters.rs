//! M7.5's parameter commands' wire types (docs/design/m7.0-parameters.md, sections 6.1 and
//! 6.2): the requests of `parameters`, `add_parameter`, `set_parameter`, `rename_parameter`,
//! and `remove_parameter`, read strictly and written back as a client writes them; their
//! results, written field for field ([`ToWire`]); and the mirrors their snapshots,
//! `commands/parameters.json` and the edits', are generated from. The parameter an edit
//! gives and the value it sets are read by the document's own reader, in the session.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::edits::{FieldValueSchema, null_left_out};
use super::elements::ModelChoiceSchema;
use super::transaction::CommitResultSchema;
use super::{ErrorSchema, Json, RequestFields, ToWire, wire_shape, words};
use crate::command::parameters::{ParameterRead, ParametersRead};
use crate::command::session::SESSION_ID_PATTERN;
use crate::command::{
    ModelChoice, ParameterPlaced, ParameterRenamed, ParameterSet, Problems, Revision, SessionId,
};
use crate::document::json::Node;
use crate::document::{FeatureId, Parameter, ParameterKind, Reader, Readers};

/// A `parameters` request: the session, and the model whose document's parameters it reads.
#[derive(Debug, Clone, PartialEq)]
pub struct ParametersRequest {
    pub session: SessionId,
    pub model: ModelChoice,
}

impl ParametersRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let model = f.model();
            Some(ParametersRequest {
                session: session?,
                model: model?,
            })
        })
    }
}

impl ToWire for ParametersRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("model", self.model.to_wire()),
        ])
    }
}

/// An `add_parameter` request: the session, the revision the edit was made against, the
/// parameter, an object as the document writes one, read by the document's reader when it's
/// added, and the parameter to add it before (none for the end).
#[derive(Debug, Clone, PartialEq)]
pub struct AddParameterRequest {
    pub session: SessionId,
    pub revision: Revision,
    pub parameter: Node,
    pub before: Option<String>,
}

impl AddParameterRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let revision = f.revision("revision");
            let parameter = f.whole_object("parameter");
            let before = f.nullable_string("before");
            Some(AddParameterRequest {
                session: session?,
                revision: revision?,
                parameter: parameter?.clone(),
                before: before?.map(str::to_owned),
            })
        })
    }
}

impl ToWire for AddParameterRequest {
    /// The request as a client writes it, every field in the shape's order, the parameter's
    /// members in theirs.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("revision", self.revision.to_wire()),
            ("parameter", Json::node(&self.parameter)),
            ("before", Json::or_null(self.before.as_deref(), Json::str)),
        ])
    }
}

/// A `set_parameter` request: the session, the revision the edit was made against, the
/// parameter by its name, the field, and its value, read by the document's reader as that
/// field is.
#[derive(Debug, Clone, PartialEq)]
pub struct SetParameterRequest {
    pub session: SessionId,
    pub revision: Revision,
    pub parameter: String,
    pub field: String,
    pub value: Node,
}

impl SetParameterRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let revision = f.revision("revision");
            let parameter = f.string("parameter");
            let field = f.string("field");
            let value = f.node("value");
            Some(SetParameterRequest {
                session: session?,
                revision: revision?,
                parameter: parameter?.to_owned(),
                field: field?.to_owned(),
                value: value?.clone(),
            })
        })
    }
}

impl ToWire for SetParameterRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("revision", self.revision.to_wire()),
            ("parameter", Json::str(&self.parameter)),
            ("field", Json::str(&self.field)),
            ("value", Json::node(&self.value)),
        ])
    }
}

/// A `rename_parameter` request: the session, the revision the edit was made against, the
/// parameter by its name, and its new name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameParameterRequest {
    pub session: SessionId,
    pub revision: Revision,
    pub parameter: String,
    pub to: String,
}

impl RenameParameterRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let revision = f.revision("revision");
            let parameter = f.string("parameter");
            let to = f.string("to");
            Some(RenameParameterRequest {
                session: session?,
                revision: revision?,
                parameter: parameter?.to_owned(),
                to: to?.to_owned(),
            })
        })
    }
}

impl ToWire for RenameParameterRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("revision", self.revision.to_wire()),
            ("parameter", Json::str(&self.parameter)),
            ("to", Json::str(&self.to)),
        ])
    }
}

/// A `remove_parameter` request: the session, the revision the edit was made against, and the
/// parameter by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoveParameterRequest {
    pub session: SessionId,
    pub revision: Revision,
    pub parameter: String,
}

impl RemoveParameterRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let revision = f.revision("revision");
            let parameter = f.string("parameter");
            Some(RemoveParameterRequest {
                session: session?,
                revision: revision?,
                parameter: parameter?.to_owned(),
            })
        })
    }
}

impl ToWire for RemoveParameterRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("revision", self.revision.to_wire()),
            ("parameter", Json::str(&self.parameter)),
        ])
    }
}

impl ToWire for Reader {
    /// A place that reads a parameter: the feature, `null` for a parameter's value, and the
    /// field's path.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            (
                "feature",
                Json::or_null(self.feature.as_ref(), ToWire::to_wire),
            ),
            ("field", Json::str(&self.field)),
        ])
    }
}

/// The readers listed, in their order.
fn listed(readers: &Readers) -> Json<'_> {
    Json::array(readers.listed.iter().map(ToWire::to_wire))
}

impl ToWire for ParametersRead {
    /// `parameters`' result: each parameter, in the document's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([(
            "parameters",
            Json::array(self.parameters.iter().map(ToWire::to_wire)),
        )])
    }
}

impl ToWire for ParameterRead {
    /// A parameter as `parameters` gives it.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("name", Json::str(&self.name)),
            ("kind", Json::str(self.kind.as_str())),
            ("value", Json::or_null(self.value.as_ref(), Json::plain)),
            (
                "expression",
                Json::or_null(self.expression.as_deref(), Json::str),
            ),
            ("note", Json::or_null(self.note.as_deref(), Json::str)),
            ("readers", listed(&self.readers)),
            ("readers_total", Json::count(self.readers.total)),
            (
                "problem",
                Json::or_null(self.problem.as_ref(), ToWire::to_wire),
            ),
        ])
    }
}

impl ToWire for ParameterPlaced {
    /// `add_parameter`'s and `remove_parameter`'s result: the parameter, its place, whether
    /// the document changed, and the commit outside a transaction.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("parameter", Json::parameter(&self.parameter)),
            ("index", Json::count(self.index)),
            ("changed", Json::bool(self.changed)),
            (
                "commit",
                Json::or_null(self.commit.as_ref(), ToWire::to_wire),
            ),
        ])
    }
}

impl ToWire for ParameterSet {
    /// `set_parameter`'s result: the parameter and field, the field's value before and after,
    /// what reads the parameter, whether the document changed, and the commit outside a
    /// transaction.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("parameter", Json::str(&self.parameter)),
            ("field", Json::str(&self.field)),
            ("before", Json::plain(&self.before)),
            ("after", Json::plain(&self.after)),
            ("readers", listed(&self.readers)),
            ("readers_total", Json::count(self.readers.total)),
            ("changed", Json::bool(self.changed)),
            (
                "commit",
                Json::or_null(self.commit.as_ref(), ToWire::to_wire),
            ),
        ])
    }
}

impl ToWire for ParameterRenamed {
    /// `rename_parameter`'s result: the name before and after, what it rewrote, whether the
    /// document changed, and the commit outside a transaction.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("parameter", Json::str(&self.parameter)),
            ("to", Json::str(&self.to)),
            ("rewritten", listed(&self.rewritten)),
            ("rewritten_total", Json::count(self.rewritten.total)),
            ("changed", Json::bool(self.changed)),
            (
                "commit",
                Json::or_null(self.commit.as_ref(), ToWire::to_wire),
            ),
        ])
    }
}

/// `parameters`' request: the document's parameters, as the model named holds them.
#[derive(JsonSchema)]
#[schemars(rename = "ParametersRequest", transform = wire_shape)]
pub struct ParametersRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// `current`: the document as the session holds it now, waiting for no rebuild;
    /// `published`: the newest published model's document.
    pub model: ModelChoiceSchema,
}

/// `parameters`' result.
#[derive(JsonSchema)]
#[schemars(rename = "ParametersResult", transform = wire_shape)]
pub struct ParametersResultSchema {
    /// Each parameter, in the document's order.
    pub parameters: Vec<ParameterReadSchema>,
}

/// One parameter: what the document holds, its value worked out, and what reads it.
#[derive(JsonSchema)]
#[schemars(rename = "ParameterEntry", transform = wire_shape)]
pub struct ParameterReadSchema {
    /// Its name, which expressions read it by.
    pub name: String,
    pub kind: ParameterKind,
    /// Its value: a length in millimetres or an angle in degrees, rounded to the document's 6
    /// or 9 decimals, or a number, never rounded. An expression that reads it takes it
    /// unrounded. Null where it couldn't be worked out: `problem` says why, or, where that's
    /// null too, the problem is another parameter's, one it reads, or the document's own, which
    /// `check` gives.
    pub value: Option<f64>,
    /// The expression the document holds for its value, a string starting with =, or null
    /// where it holds a number. In a document the gate refuses it may be one no expression
    /// may be, unreadable or past 1000 bytes: `problem` says.
    #[schemars(regex(pattern = "^="))]
    pub expression: Option<String>,
    /// Its note: null for none.
    pub note: Option<String>,
    /// The first 100 places that read it directly: the parameters whose values do, in the document's
    /// order, then the features' fields, in timeline order. What reads it only through
    /// another parameter is that parameter's reader.
    pub readers: Vec<ReaderSchema>,
    /// How many places read it directly, listed or not.
    pub readers_total: u64,
    /// The first problem with this parameter itself, as `check` words it: null for none.
    pub problem: Option<ErrorSchema>,
}

/// A place whose expression reads a parameter.
#[derive(JsonSchema)]
#[schemars(rename = "Reader", transform = wire_shape)]
pub struct ReaderSchema {
    /// The feature whose field it is, by ID: null for a parameter's value.
    pub feature: Option<FeatureId>,
    /// The field's path, as `set_field` names it (`extent.length`,
    /// `constraints.<id>.value`); or `parameters.<name>.value`, a parameter's value, which
    /// `set_parameter` sets.
    pub field: String,
}

/// A parameter to add: one as the document writes it, its `note` left out or `null` for none.
pub struct NewParameterSchema;

impl JsonSchema for NewParameterSchema {
    fn schema_name() -> Cow<'static, str> {
        "NewParameter".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let mut schema = <Parameter as JsonSchema>::json_schema(generator);
        if let Some(object) = schema.as_object_mut() {
            object.insert(
                "description".to_owned(),
                serde_json::Value::String(
                    "A parameter as the document writes it, to add to its parameters. Its note \
                     may be left out, or given as null, which is the same."
                        .to_owned(),
                ),
            );
            if let Some(note) = object
                .get_mut("properties")
                .and_then(|properties| properties.get_mut("note"))
            {
                null_left_out(note, None);
            }
        }
        schema
    }
}

/// `add_parameter`'s request: add a parameter to the document, at the end or before another.
#[derive(JsonSchema)]
#[schemars(rename = "AddParameterRequest", transform = wire_shape)]
pub struct AddParameterRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// The session's revision the edit was made against: an edit against another is
    /// refused as a `conflict`.
    #[schemars(range(min = 1))]
    pub revision: u64,
    pub parameter: NewParameterSchema,
    /// The parameter to add it before, by name, or null for the end. The order is for people
    /// alone: a value may read a parameter listed after it.
    pub before: Option<String>,
}

/// `add_parameter`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "AddParameterResult", transform = wire_shape)]
pub struct AddParameterResultSchema {
    /// The parameter as the document now holds it.
    pub parameter: Parameter,
    /// Its place among the parameters, from 0.
    pub index: u64,
    /// Whether the document changed: always, a parameter added.
    pub changed: bool,
    /// Outside a transaction, the commit that saved the edit; null inside one.
    pub commit: Option<CommitResultSchema>,
}

/// Which of a parameter's fields an edit sets.
pub struct SettableFieldSchema;

impl JsonSchema for SettableFieldSchema {
    fn schema_name() -> Cow<'static, str> {
        "SettableField".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "Which of the parameter's fields to set: its value or its note. Its kind can't be \
             set, and its name is `rename_parameter`'s.",
            ["value", "note"],
        )
    }
}

/// `set_parameter`'s request: set a parameter's value or its note.
#[derive(JsonSchema)]
#[schemars(rename = "SetParameterRequest", transform = wire_shape)]
pub struct SetParameterRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// The session's revision the edit was made against: an edit against another is
    /// refused as a `conflict`.
    #[schemars(range(min = 1))]
    pub revision: u64,
    /// The parameter, by its name, exactly as the document writes it.
    pub parameter: String,
    pub field: SettableFieldSchema,
    /// The field's new value, as the document writes that field: for `value`, a number
    /// spelled as the parameter's kind is, or an expression; for `note`, a string, or null to
    /// remove it.
    pub value: FieldValueSchema,
}

/// `set_parameter`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "SetParameterResult", transform = wire_shape)]
pub struct SetParameterResultSchema {
    /// The parameter, as the request named it.
    pub parameter: String,
    pub field: SettableFieldSchema,
    /// The field's value before, as the document wrote it (an expression as its string): null
    /// for no note.
    pub before: FieldValueSchema,
    /// The field's value after, as the document writes it.
    pub after: FieldValueSchema,
    /// The first 100 places that read the parameter directly, as `parameters` lists them:
    /// where a new value reaches first.
    pub readers: Vec<ReaderSchema>,
    /// How many places read it directly, listed or not.
    pub readers_total: u64,
    /// Whether the document changed: false for a field given the value it had, which makes
    /// no new revision and writes nothing.
    pub changed: bool,
    /// Outside a transaction, the commit that saved the edit; null inside one, or if
    /// nothing changed.
    pub commit: Option<CommitResultSchema>,
}

/// `rename_parameter`'s request: rename a parameter, in every expression that reads it too.
#[derive(JsonSchema)]
#[schemars(rename = "RenameParameterRequest", transform = wire_shape)]
pub struct RenameParameterRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// The session's revision the edit was made against: an edit against another is
    /// refused as a `conflict`.
    #[schemars(range(min = 1))]
    pub revision: u64,
    /// The parameter, by its name, exactly as the document writes it.
    pub parameter: String,
    /// Its new name: a letter or _, then letters, digits, or _, at most 64 bytes, no reserved
    /// word, and no other parameter's in any case.
    pub to: String,
}

/// `rename_parameter`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "RenameParameterResult", transform = wire_shape)]
pub struct RenameParameterResultSchema {
    /// The parameter's name before, as the request named it.
    pub parameter: String,
    /// Its name after.
    pub to: String,
    /// The first 100 places whose expressions read it, now written with its new name, as
    /// `parameters` lists its readers.
    pub rewritten: Vec<ReaderSchema>,
    /// How many places it rewrote, listed or not.
    pub rewritten_total: u64,
    /// Whether the document changed: false for the name it had, which makes no new revision
    /// and writes nothing.
    pub changed: bool,
    /// Outside a transaction, the commit that saved the edit; null inside one, or if
    /// nothing changed.
    pub commit: Option<CommitResultSchema>,
}

/// `remove_parameter`'s request: remove a parameter nothing reads.
#[derive(JsonSchema)]
#[schemars(rename = "RemoveParameterRequest", transform = wire_shape)]
pub struct RemoveParameterRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// The session's revision the edit was made against: an edit against another is
    /// refused as a `conflict`.
    #[schemars(range(min = 1))]
    pub revision: u64,
    /// The parameter, by its name, exactly as the document writes it. Refused while any
    /// expression reads it, each one named.
    pub parameter: String,
}

/// `remove_parameter`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "RemoveParameterResult", transform = wire_shape)]
pub struct RemoveParameterResultSchema {
    /// The parameter removed, as the document held it. To put it back, give `add_parameter`
    /// this parameter, `before` the one that followed it.
    pub parameter: Parameter,
    /// The place it had among the parameters, from 0.
    pub index: u64,
    /// Whether the document changed: always, a parameter removed.
    pub changed: bool,
    /// Outside a transaction, the commit that saved the edit; null inside one.
    pub commit: Option<CommitResultSchema>,
}
