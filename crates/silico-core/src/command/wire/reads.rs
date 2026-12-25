//! `text`, `outline`, `check`, `timeline`, and `diff`'s wire types
//! (docs/design/m4.1-command-api.md, section 7; docs/design/m5.0-app.md, section 7, for
//! `timeline`; Fable's decision of 2026-11-04, section 1, for `diff`): their requests, read
//! strictly ([`TextRequest`], [`CheckRequest`], [`TimelineRequest`], [`DiffRequest`], and the
//! [`SessionRequest`](super::transaction::SessionRequest) `outline` takes); their results,
//! written field for field ([`ToWire`]: [`TextAnswer`], [`OutlineAnswer`], [`CheckAnswer`],
//! [`TimelineAnswer`], and [`DiffAnswer`], what the session's commands give); and the
//! mirrors their snapshots, `commands/text.json`, `outline.json`, `check.json`,
//! `timeline.json`, and `diff.json`, are generated from. A timeline entry's health is written as [`Health::word`] gives it, and its
//! snapshot's words are [`Health::ALL`]'s.
//!
//! `check`'s `fresh` (M4.3: the current revision rebuilt with every step built anew) is
//! taken only with the current model: a published read never rebuilds. The request's
//! [`CheckModel`] is what [`Sessions::check`](crate::command::Sessions::check) takes.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::elements::ModelChoiceSchema;
use super::{
    DISK, ErrorSchema, Json, Layout, MAX_RESPONSE_LEN, Named, RequestFields, ToWire, WarningSchema,
    answer_within_or, problems, wire_shape, words,
};
use crate::command::session::SESSION_ID_PATTERN;
use crate::command::{
    CheckAnswer, CheckModel, DiffAnswer, ModelChoice, OutlineAnswer, Problems, Response, SessionId,
    TextAnswer, TimelineAnswer,
};
use crate::document::json::Node;
use crate::document::write::{Out, length};
use crate::document::{
    Change, FeatureId, MaterialChange, MaterialId, PROBLEMS_LISTED, ParameterChange, ParameterField,
};
use crate::timeline::{Entry, Health};
use crate::{Error, ErrorCode};

/// A `text` request: the session, the feature to read alone (`None` for the whole
/// document), and the text to read: a revision's, or the file's on disk (`None` for the
/// document now: Fable's decisions of 2026-11-04, the three core gaps' section 2 and 6d's
/// other half).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextRequest {
    pub session: SessionId,
    pub feature: Option<FeatureId>,
    pub revision: Option<Named>,
}

impl TextRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let feature = f.nullable_feature("feature");
            let revision = f.nullable_named("revision");
            Some(TextRequest {
                session: session?,
                feature: feature?,
                revision: revision?,
            })
        })
    }
}

impl ToWire for TextRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            (
                "feature",
                Json::or_null(self.feature.as_ref(), ToWire::to_wire),
            ),
            (
                "revision",
                Json::or_null(self.revision.as_ref(), ToWire::to_wire),
            ),
        ])
    }
}

/// A `check` request: the session, and the model it reads (the wire's `model` and
/// `fresh`), as [`Sessions::check`](crate::command::Sessions::check) takes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckRequest {
    pub session: SessionId,
    pub model: CheckModel,
}

impl CheckRequest {
    /// The request `node` holds, or every reason its shape is refused: `fresh` true with the
    /// published model among them (a published read never rebuilds), naming `fresh`.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let model = match (f.model(), f.bool("fresh")) {
                (Some(ModelChoice::Current), Some(fresh)) => CheckModel::Current { fresh },
                (Some(ModelChoice::Published), Some(false)) => CheckModel::Published,
                (Some(ModelChoice::Published), Some(true)) => {
                    f.refuse(fresh_published());
                    return None;
                }
                (None, _) | (_, None) => return None,
            };
            Some(CheckRequest {
                session: session?,
                model,
            })
        })
    }
}

/// The refusal of `fresh` with the published model, which is read as it is, never rebuilt
/// (decision 33): as a request's fields that must agree are refused (a camera's
/// projection's), naming the field to change.
fn fresh_published() -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        "fresh must be false for a read of the published model",
    )
    .with_parameter("fresh")
    .with_cause(
        "a read of the published model answers from the newest model as it is, rebuilding nothing",
    )
    .with_suggestion(
        "give model current with fresh true to rebuild the current revision anew, or fresh \
         false to read the published model",
    )
}

impl ToWire for CheckRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        let (choice, fresh) = match self.model {
            CheckModel::Current { fresh } => (ModelChoice::Current, fresh),
            CheckModel::Published => (ModelChoice::Published, false),
        };
        Json::object([
            ("session", self.session.to_wire()),
            ("model", Json::str(choice.as_str())),
            ("fresh", Json::bool(fresh)),
        ])
    }
}

/// A `timeline` request: the session, and the model whose marks the features carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimelineRequest {
    pub session: SessionId,
    pub model: ModelChoice,
}

impl TimelineRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let model = f.model();
            Some(TimelineRequest {
                session: session?,
                model: model?,
            })
        })
    }
}

impl ToWire for TimelineRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("model", self.model.to_wire()),
        ])
    }
}

impl ToWire for Entry {
    /// A feature as the timeline draws it: its ID, type, and name, whether it's suppressed,
    /// the features it names, its health, and how many problems and warnings it has.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("id", self.id.to_wire()),
            ("type", Json::str(self.kind)),
            ("name", Json::str(&self.name)),
            ("suppressed", Json::bool(self.suppressed)),
            ("inputs", Json::ids(&self.inputs)),
            ("health", Json::str(self.health.word())),
            ("problems", Json::whole(self.problems)),
            ("warnings", Json::whole(self.warnings)),
        ])
    }
}

impl ToWire for TimelineAnswer {
    /// The session's revision, the model's, the gate's count of problems, the features (or
    /// `null` for text that doesn't read as a document), and the bodies.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("revision", self.revision.to_wire()),
            (
                "model_revision",
                Json::or_null(self.model.as_ref(), ToWire::to_wire),
            ),
            ("problems", Json::whole(self.problems)),
            (
                "features",
                Json::or_null(self.features.as_deref(), |features| {
                    Json::array(features.iter().map(ToWire::to_wire))
                }),
            ),
            ("bodies", Json::ids(&self.bodies)),
        ])
    }
}

impl ToWire for TextAnswer {
    fn to_wire(&self) -> Json<'_> {
        Json::object([("text", Json::str(&self.text))])
    }
}

impl ToWire for OutlineAnswer {
    fn to_wire(&self) -> Json<'_> {
        Json::object([("outline", Json::str(&self.outline))])
    }
}

/// A `diff` request: the session, and the two texts to compare, each a revision the
/// session holds or its file on disk ([`Named`]), or `None` for the session's revision now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiffRequest {
    pub session: SessionId,
    pub from: Option<Named>,
    pub to: Option<Named>,
}

impl DiffRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let from = f.nullable_named("from");
            let to = f.nullable_named("to");
            Some(DiffRequest {
                session: session?,
                from: from?,
                to: to?,
            })
        })
    }
}

impl ToWire for DiffRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("from", Json::or_null(self.from.as_ref(), ToWire::to_wire)),
            ("to", Json::or_null(self.to.as_ref(), ToWire::to_wire)),
        ])
    }
}

impl ToWire for Change {
    /// A change: the feature and its name, the field's path (`null` for its place), and
    /// the values before and after, a field's laid out as the document lays it out.
    fn to_wire(&self) -> Json<'_> {
        change(self, &self.name)
    }
}

/// `change` written with `name` as its feature's name.
fn change<'a>(change: &'a Change, name: &'a str) -> Json<'a> {
    let value = |value| match &change.field {
        Some(field) => Json::field(field, value),
        None => Json::plain(value),
    };
    Json::object([
        ("feature", change.feature.to_wire()),
        ("name", Json::str(name)),
        ("field", Json::or_null(change.field.as_deref(), Json::str)),
        ("before", value(&change.before)),
        ("after", value(&change.after)),
    ])
}

impl ToWire for ParameterChange {
    /// A change to a parameter: its name, the field (`null` for its place), and the values
    /// before and after, as the document writes the field, or its places.
    fn to_wire(&self) -> Json<'_> {
        parameter_change(self)
    }
}

/// `change`, a change to a parameter, written.
fn parameter_change(change: &ParameterChange) -> Json<'_> {
    Json::object([
        ("parameter", Json::str(&change.parameter)),
        (
            "field",
            Json::or_null(change.field, |field| Json::str(field.as_str())),
        ),
        ("before", Json::plain(&change.before)),
        ("after", Json::plain(&change.after)),
    ])
}

impl ToWire for MaterialChange {
    /// A change to a material: its ID and its name (`null` for the part's), the key (`null`
    /// for one added or removed), and the values before and after, as the document writes the
    /// key, or its places.
    fn to_wire(&self) -> Json<'_> {
        material_change(self)
    }
}

/// `change`, a change to a material, or to the part's, written.
fn material_change(change: &MaterialChange) -> Json<'_> {
    Json::object([
        (
            "material",
            Json::or_null(change.material.as_ref(), |id| Json::str(id.as_str())),
        ),
        ("name", Json::or_null(change.name.as_deref(), Json::str)),
        ("field", Json::or_null(change.field, Json::str)),
        ("before", Json::plain(&change.before)),
        ("after", Json::plain(&change.after)),
    ])
}

impl ToWire for DiffAnswer {
    /// The revisions compared, each change to the parameters, each to the materials, and
    /// each to the features, in order.
    fn to_wire(&self) -> Json<'_> {
        diff_answer(self, false)
    }
}

/// `answer` written, the name of each change to a feature left empty if `nameless`.
fn diff_answer(answer: &DiffAnswer, nameless: bool) -> Json<'_> {
    Json::object([
        ("from", answer.from.to_wire()),
        ("to", answer.to.to_wire()),
        (
            "parameters",
            Json::array(answer.parameters.iter().map(parameter_change)),
        ),
        (
            "materials",
            Json::array(answer.materials.iter().map(material_change)),
        ),
        (
            "changes",
            Json::array(
                answer
                    .changes
                    .iter()
                    .map(|c| change(c, if nameless { "" } else { &c.name })),
            ),
        ),
    ])
}

/// A `diff` answer written with the name of every change to a feature empty: what
/// [`written_length`] counts, those names added by their own lengths. A parameter's or a
/// material's name is written, and so counted, where it stands: neither has more than a few
/// changes.
struct Nameless<'a>(&'a DiffAnswer);

impl ToWire for Nameless<'_> {
    fn to_wire(&self) -> Json<'_> {
        diff_answer(self.0, true)
    }
}

/// `diff`'s response as text, in `layout`, and whether it ran: its envelope; or, past the
/// [`MAX_RESPONSE_LEN`] a response may be, its refusal saying the limit and the size.
pub(crate) fn diff_answer_text(response: &Response<DiffAnswer>, layout: Layout) -> (bool, String) {
    diff_answer_within(response, layout, MAX_RESPONSE_LEN)
}

/// [`diff_answer_text`], against `limit`.
pub(crate) fn diff_answer_within(
    response: &Response<DiffAnswer>,
    layout: Layout,
    limit: usize,
) -> (bool, String) {
    answer_within_or(response, layout, limit, |response| {
        let answer = response.result.as_ref().ok()?;
        Some(diff_too_long(
            answer,
            written_length(response, answer, layout),
            limit,
        ))
    })
}

/// How many bytes `response`, whose answer is `answer`, is written in, in `layout`, counted
/// and never held: its envelope with the name of each change to a feature empty, then each
/// name's own length, a feature's counted once for all its changes (they share it: a name of
/// a megabyte on a sketch's thousands of changes would take gigabytes to write).
fn written_length(response: &Response<DiffAnswer>, answer: &DiffAnswer, layout: Layout) -> u64 {
    let nameless = Response {
        session: response.session.clone(),
        model: response.model.clone(),
        result: Ok(Nameless(answer)),
    };
    let base = length(&super::response(&nameless).0, layout);
    let mut total = u64::try_from(base).unwrap_or(u64::MAX);
    let mut last: Option<(&std::sync::Arc<str>, u64)> = None;
    for c in &answer.changes {
        let own = match last {
            Some((name, n)) if std::sync::Arc::ptr_eq(name, &c.name) => n,
            _ => {
                // The name quoted, less the two quotes the empty name already wrote.
                let quoted = length(&Out::Str(&c.name), layout).saturating_sub(2);
                u64::try_from(quoted).unwrap_or(u64::MAX)
            }
        };
        last = Some((&c.name, own));
        total = total.saturating_add(own);
    }
    total
}

/// The refusal of a `diff` answer of `size` bytes, past `limit`: saying both, and what to
/// ask instead (with a side the file on disk, a revision nearer it, or the file's text).
fn diff_too_long(answer: &DiffAnswer, size: u64, limit: usize) -> Error {
    let suggestion = if answer.from == Named::Disk || answer.to == Named::Disk {
        "compare the file with a nearer revision, or read the file with text and revision \"disk\""
    } else {
        "diff revisions nearer each other, or read the text of each side with text instead"
    };
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "the diff from {} to {} would be {size} bytes, more than the {limit} bytes a \
             response may be",
            answer.from, answer.to
        ),
    )
    .with_cause(format!(
        "it has {} changes, each written with the name of what changed",
        answer.parameters.len() + answer.materials.len() + answer.changes.len()
    ))
    .with_suggestion(suggestion)
}

impl ToWire for CheckAnswer {
    /// The problems, the first 100 and how many, and the warnings, likewise.
    fn to_wire(&self) -> Json<'_> {
        let (problems, problems_total) = problems(&self.problems);
        let (warnings, warnings_total) = super::warnings(&self.warnings);
        Json::object([
            ("problems", problems),
            ("problems_total", problems_total),
            ("warnings", warnings),
            ("warnings_total", warnings_total),
        ])
    }
}

/// `text`'s request: the document's text as the session holds it, or one feature's.
#[derive(JsonSchema)]
#[schemars(rename = "TextRequest", transform = wire_shape)]
pub struct TextRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// The feature whose text to give alone, by ID, or null for the whole document. For a
    /// document too large to give in one response, read it a feature at a time.
    pub feature: Option<FeatureId>,
    /// The revision whose text to give, "disk" for the session's file as this command reads
    /// it (inside a transaction too, reloading nothing there), or null for the document now.
    /// A session holds the text of its revision now, of the one its last reload replaced
    /// (after a response that says `reloaded`), and, inside a transaction, of the one it
    /// began at; any other is refused, the revisions it holds its candidates. A revision by
    /// number reads nothing of the file. To put back the text a reload replaced, `begin`,
    /// then `replace_text` with it: an edit like any other, which `undo` takes back and
    /// `commit` saves.
    #[schemars(schema_with = "nullable_named_schema")]
    pub revision: Option<u64>,
}

/// `text`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "TextResult", transform = wire_shape)]
pub struct TextResultSchema {
    /// The whole document's text: the file's bytes until an edit, then the edited document
    /// in canonical form (inside a transaction, as yet uncommitted). Or one feature's, as
    /// the canonical form writes it.
    pub text: String,
}

/// `outline`'s request: the document's outline, one line a feature, as `silico show`
/// prints it. The document's parameters, then its materials, come first, a line each.
#[derive(JsonSchema)]
#[schemars(rename = "OutlineRequest", transform = wire_shape)]
pub struct OutlineRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
}

/// `outline`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "OutlineResult", transform = wire_shape)]
pub struct OutlineResultSchema {
    /// The outline: each feature's ID, name, type, and values, with its stored fingerprint,
    /// a line each, its note on the line after; then the bodies. Before the features, if the
    /// document has any parameters, a line `parameters`, then each one's name, kind, and value
    /// as the document writes it, an expression followed by its value in parentheses (a
    /// length's or an angle's rounded as the document writes one), or (?) where it doesn't
    /// evaluate, a line each, its note on the line after. Then, if it has any materials, a
    /// line `materials`, then each one's ID, name, and numbers, a line each, in ID order, its
    /// source, library, and note each on a line after it. Then the part's material, if it has
    /// one: `material`, its ID, and its name, or (?) where no material has the ID. A feature's
    /// own material follows its values, likewise.
    pub outline: String,
}

/// `check`'s request: the document's problems and warnings, from the model named.
#[derive(JsonSchema)]
#[schemars(rename = "CheckRequest", transform = wire_shape)]
pub struct CheckRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    pub model: ModelChoiceSchema,
    /// Whether to rebuild the current revision with every step built anew, reading nothing
    /// kept, in memory or in the rebuild cache (still keeping what it builds, so later
    /// rebuilds hit it), as a forced rebuild does: it tries again a kernel fault the
    /// revision keeps. Usually false. True only with model current: a read of the published
    /// model never rebuilds.
    pub fresh: bool,
}

/// `check`'s result. A kernel fault isn't the document's: it's in the response's
/// `model.fault`, never here.
#[derive(JsonSchema)]
#[schemars(rename = "CheckResult", transform = wire_shape)]
pub struct CheckResultSchema {
    /// The document's problems, the first 100: the gate's, if it refused the document;
    /// otherwise each failed feature's, and each drift of a feature no edit has reached
    /// since the last save.
    #[schemars(length(max = PROBLEMS_LISTED))]
    pub problems: Vec<ErrorSchema>,
    /// How many problems there are, listed or not.
    pub problems_total: u64,
    /// The document's warnings, the first 100, in the error contract's shape: they never
    /// fail anything.
    #[schemars(length(max = PROBLEMS_LISTED))]
    pub warnings: Vec<WarningSchema>,
    /// How many warnings there are, listed or not.
    pub warnings_total: u64,
}

/// `timeline`'s request: the document's features as the browser and the timeline draw them,
/// each with its health, from the model named.
#[derive(JsonSchema)]
#[schemars(rename = "TimelineRequest", transform = wire_shape)]
pub struct TimelineRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    pub model: ModelChoiceSchema,
}

/// `timeline`'s result. The features are the session's document's at its revision; their
/// health is the model's, of `model_revision`, which may be older.
#[derive(JsonSchema)]
#[schemars(rename = "TimelineResult", transform = wire_shape)]
pub struct TimelineResultSchema {
    /// The session's revision, whose document the features are.
    #[schemars(range(min = 1))]
    pub revision: u64,
    /// The revision of the model the health comes from, as the response's `model` names
    /// it: older than `revision` where the published model is an older revision's. Null
    /// with no model to read (a document the gate refused, with nothing published).
    #[schemars(range(min = 1))]
    pub model_revision: Option<u64>,
    /// How many problems the gate found in the document (or the reader, in text that
    /// doesn't read as one): 0 for a document the gate took, whose model's problems
    /// `check` gives.
    pub problems: u64,
    /// The features, in timeline order: null if the text doesn't read as a document. While
    /// the gate refuses the document, every health is `unknown`, and an ID used twice is
    /// listed twice, so don't key entries by ID then.
    pub features: Option<Vec<TimelineEntrySchema>>,
    /// The bodies the model has, in timeline order: the solids no later feature consumes.
    /// Empty with no model.
    pub bodies: Vec<FeatureId>,
}

/// A feature as the browser and the timeline draw it.
#[derive(JsonSchema)]
#[schemars(rename = "TimelineEntry", transform = wire_shape)]
pub struct TimelineEntrySchema {
    /// Its ID. Unique, but in a document the gate refuses for an ID used twice.
    pub id: FeatureId,
    /// Its type, as the document writes it (`sketch`, `pad`, `fillet`, ...).
    #[schemars(rename = "type")]
    pub kind: String,
    /// Its name.
    pub name: String,
    /// Whether it's suppressed.
    pub suppressed: bool,
    /// The features it names: its `base` and `tool`, then its `sketch`, then, for a sketch on
    /// a face, the feature its `plane.face` begins with, then a pattern's originals in
    /// timeline order, each once.
    pub inputs: Vec<FeatureId>,
    pub health: HealthSchema,
    /// How many problems the model has on it, whose text `check` gives.
    pub problems: u64,
    /// How many warnings the model has on it, whose text `check` gives.
    pub warnings: u64,
}

/// `diff`'s request: what changed between two revisions the session holds.
#[derive(JsonSchema)]
#[schemars(rename = "DiffRequest", transform = wire_shape)]
pub struct DiffRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    /// The revision to compare from, "disk" for the session's file as this command reads it
    /// (inside a transaction too, reloading nothing there: what changed on disk since the
    /// transaction began, from its base), or null for the document now. A session holds the
    /// text of its revision now, of the one its last reload replaced (after a response that
    /// says `reloaded`), and, inside a transaction, of the one it began at; any other is
    /// refused, the revisions it holds its candidates. Revisions by number read nothing of
    /// the file.
    #[schemars(schema_with = "nullable_named_schema")]
    pub from: Option<u64>,
    /// The revision to compare to, "disk", or null for the document now, as `from` is.
    #[schemars(schema_with = "nullable_named_schema")]
    pub to: Option<u64>,
}

/// `diff`'s result.
#[derive(JsonSchema)]
#[schemars(rename = "DiffResult", transform = wire_shape)]
pub struct DiffResultSchema {
    /// The revision compared from: the request's, or, for null, the session's then; or
    /// "disk", the session's file as the command read it.
    #[schemars(schema_with = "named_schema")]
    pub from: u64,
    /// The revision compared to, or "disk", likewise.
    #[schemars(schema_with = "named_schema")]
    pub to: u64,
    /// Each change to the document's parameters from `from` to `to`, in `to`'s list order (a
    /// parameter's change of place first, then its fields in the order the document writes
    /// them: kind, value, note), then each parameter removed, in `from`'s order, as `changes`
    /// orders the features. Empty if their parameters are the same.
    pub parameters: Vec<DiffParameterChangeSchema>,
    /// Each change to the document's materials from `from` to `to`, in `to`'s ID order (one
    /// added, or each of its keys that changed, in the order the document writes them), then
    /// each material removed, in `from`'s, then the part's `material`, if it changed. Never
    /// one moved: their order is their IDs'. Empty if they're the same. A feature's own
    /// `material` is in `changes`.
    pub materials: Vec<DiffMaterialChangeSchema>,
    /// Each change from `from` to `to`, in `to`'s timeline order (a feature's change of
    /// place first, then its fields in the order the document writes them), then each
    /// feature removed, in `from`'s order. Empty if the two documents are the same.
    pub changes: Vec<DiffChangeSchema>,
}

/// One change between two revisions: a feature's place in the timeline, or one of its
/// fields.
#[derive(JsonSchema)]
#[schemars(rename = "DiffChange", transform = wire_shape)]
pub struct DiffChangeSchema {
    /// The feature, by ID.
    pub feature: FeatureId,
    /// Its name: as `to` has it, or, for a feature removed, as `from` had it.
    pub name: String,
    /// The path to the field that changed, as `set_field` names one (a sketch's members by
    /// ID, other lists by place, from 0), down to the first value that's a number, a string,
    /// true or false, or absent on one side. A change set_field accepts is applied by
    /// set_field with its feature, field, and after. set_field doesn't accept: fingerprint
    /// fields; `type`, `id`, and `v` (and, with a feature's `type`, each field its new type
    /// brings or takes away); a member only one side has below the feature's top level (a
    /// sketch member added or removed, an item added to or removed from a list by place),
    /// but for a sketch angle's `reversed`; and an extent's or a constraint's `type` changed
    /// to one that takes other fields. Null for a change of the feature's place: added,
    /// removed, or moved (its order among the features both revisions hold changed: one
    /// removed or added moves none of the others).
    pub field: Option<String>,
    pub before: DiffValueSchema,
    pub after: DiffValueSchema,
}

/// One change to a document's parameters: a parameter's place in the list, or one of its
/// fields.
#[derive(JsonSchema)]
#[schemars(rename = "DiffParameterChange", transform = wire_shape)]
pub struct DiffParameterChangeSchema {
    /// The parameter, by name. A parameter's name is what it's known by, so one renamed is
    /// one removed and another added; where two share a name (in a document the gate
    /// refuses), the first on one side is the first on the other, and so on.
    pub parameter: String,
    /// The field that changed: kind, value, or note (a note added or removed too). Null for
    /// a change of the parameter's place in the list: added, removed, or moved (its order
    /// among the parameters both revisions hold changed: one removed or added moves none of
    /// the others).
    #[schemars(schema_with = "parameter_field_schema")]
    pub field: Option<String>,
    pub before: DiffParameterValueSchema,
    pub after: DiffParameterValueSchema,
}

/// A parameter's field a change names, or null.
fn parameter_field_schema(_: &mut SchemaGenerator) -> Schema {
    let mut words: Vec<serde_json::Value> = ParameterField::ALL
        .iter()
        .map(|field| serde_json::Value::from(field.as_str()))
        .collect();
    words.push(serde_json::Value::Null);
    schemars::json_schema!({
        "enum": words,
        "type": ["string", "null"],
    })
}

/// A parameter's change's value on one side.
pub struct DiffParameterValueSchema;

impl JsonSchema for DiffParameterValueSchema {
    fn schema_name() -> Cow<'static, str> {
        "DiffParameterValue".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "description": "With a field, its value on that side, as the document writes \
                            it: kind a word, value a number or an expression's string, and \
                            note a string, or null where the parameter has none. With field \
                            null, the parameter's place in that side's list, from 0: null \
                            where it isn't there."
        })
    }
}

/// One change to a document's materials: a material added or removed, one of its keys, or
/// the part's material.
#[derive(JsonSchema)]
#[schemars(rename = "DiffMaterialChange", transform = wire_shape)]
pub struct DiffMaterialChangeSchema {
    /// The material, by ID. Null for a change of the part's: the document's `material`.
    pub material: Option<MaterialId>,
    /// Its name: as `to` has it, or, for a material removed, as `from` had it. Null for the
    /// part's.
    pub name: Option<String>,
    /// The key that changed, or `material` for the part's. Null for a material added or
    /// removed.
    #[schemars(schema_with = "material_field_schema")]
    pub field: Option<String>,
    pub before: DiffMaterialValueSchema,
    pub after: DiffMaterialValueSchema,
}

/// A material's key a change names, the part's `material`, or null.
fn material_field_schema(_: &mut SchemaGenerator) -> Schema {
    let mut words: Vec<serde_json::Value> = crate::document::MATERIAL_KEYS
        .into_iter()
        .chain(["material"])
        .map(serde_json::Value::from)
        .collect();
    words.push(serde_json::Value::Null);
    schemars::json_schema!({
        "enum": words,
        "type": ["string", "null"],
    })
}

/// A material's change's value on one side.
pub struct DiffMaterialValueSchema;

impl JsonSchema for DiffMaterialValueSchema {
    fn schema_name() -> Cow<'static, str> {
        "DiffMaterialValue".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "description": "With a field, its value on that side, as the document writes \
                            it: a number, a string, or null where the material has none; and \
                            for the part's, the material's ID, or null for none. With field \
                            null, the material's place in that side's list, in ID order, from \
                            0: null where it isn't there."
        })
    }
}

/// A side a read names, as its result says it: a revision, from 1, or the word `"disk"`.
fn named_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            {"type": "integer", "minimum": 1},
            {"type": "string", "enum": [DISK]},
        ],
    })
}

/// A side a read names, as its request gives it: a revision, from 1, the word `"disk"`, or
/// null.
fn nullable_named_schema(_: &mut SchemaGenerator) -> Schema {
    schemars::json_schema!({
        "anyOf": [
            {"type": "integer", "minimum": 1},
            {"type": "string", "enum": [DISK]},
            {"type": "null"},
        ],
    })
}

/// A change's value on one side.
pub struct DiffValueSchema;

impl JsonSchema for DiffValueSchema {
    fn schema_name() -> Cow<'static, str> {
        "DiffValue".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        schemars::json_schema!({
            "description": "With a field, its value on that side, as the document writes \
                            that field: a number, a string, true or false, a list, an object, \
                            or null where the feature hasn't the field (or isn't there). With \
                            field null, the feature's place in that side's timeline, from 0, \
                            as remove_feature gives a place: null where it isn't there."
        })
    }
}

/// A feature's health, in Fusion's states ([`Health::ALL`], each as [`Health::word`] writes
/// it).
pub struct HealthSchema;

impl JsonSchema for HealthSchema {
    fn schema_name() -> Cow<'static, str> {
        "Health".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "A feature's health, as the model gave it: healthy (built, or solved, with no \
             problem or warning), warning (built with warnings), error (not built, or built \
             failing a check: a failure, a broken reference, drift; or blocked by a failure \
             upstream), suppressed, or unknown (not built by this model: added or edited \
             since, or using one that was; stopped by a kernel fault; or no model at all).",
            Health::ALL.map(Health::word),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{diff_answer_within, written_length};
    use crate::command::wire::{Layout, Named};
    use crate::command::{DiffAnswer, Response, Revision, SessionId, SessionInfo};
    use crate::document::json::Plain;
    use crate::document::write::text;
    use crate::document::{
        Change, FeatureId, MaterialChange, MaterialId, ParameterChange, ParameterField,
    };

    /// Two features' changes: one name shared by three changes (a place, a scalar, and a
    /// whole object, which the canonical layout writes over lines), one with characters
    /// written as escapes (a quote, a newline, a right-to-left override, an é); from
    /// `from` to `to`.
    fn answer(from: Named, to: Named) -> Response<DiffAnswer> {
        let shared: Arc<str> = Arc::from("Sketch \"one\"\n");
        let other: Arc<str> = Arc::from("\u{202e}é");
        let id = |s: &str| FeatureId::new(s).unwrap();
        let number = |n: &str| Plain::Number(n.to_owned());
        let point = Plain::Object(vec![
            ("id".to_owned(), Plain::String("pa000003".to_owned())),
            ("x".to_owned(), number("1")),
        ]);
        let change = |feature: &str, name: &Arc<str>, field: Option<&str>, before, after| Change {
            feature: id(feature),
            name: Arc::clone(name),
            field: field.map(str::to_owned),
            before,
            after,
        };
        let changes = vec![
            change("s0000001", &shared, None, number("2"), number("0")),
            change(
                "s0000001",
                &shared,
                Some("plane"),
                Plain::String("xy".to_owned()),
                Plain::String("xz".to_owned()),
            ),
            change(
                "s0000001",
                &shared,
                Some("points.pa000003"),
                Plain::Null,
                point,
            ),
            change(
                "k7f2qx3m",
                &other,
                Some("length"),
                number("40"),
                number("41"),
            ),
        ];
        // Two changes to a parameter whose name is written with escapes: a place, and its
        // note, a string with a quote and a newline.
        let parameters = vec![
            ParameterChange {
                parameter: "w\"\n".to_owned(),
                field: None,
                before: Plain::Null,
                after: number("0"),
            },
            ParameterChange {
                parameter: "w\"\n".to_owned(),
                field: Some(ParameterField::Note),
                before: Plain::Null,
                after: Plain::String("a \"b\"\n".to_owned()),
            },
        ];
        // A material's change, its name and its source written with escapes; one removed; and
        // the part's, which names none.
        let materials = vec![
            MaterialChange {
                material: MaterialId::new("a6082t05"),
                name: Some(Arc::from("EN \"AW\"\né")),
                field: Some("source"),
                before: Plain::Null,
                after: Plain::String("a \"b\"\n".to_owned()),
            },
            MaterialChange {
                material: MaterialId::new("s355j216"),
                name: Some(Arc::from("S355J2")),
                field: None,
                before: number("1"),
                after: Plain::Null,
            },
            MaterialChange {
                material: None,
                name: None,
                field: Some("material"),
                before: Plain::Null,
                after: Plain::String("a6082t05".to_owned()),
            },
        ];
        let two = Revision::OPENED.next().unwrap();
        Response {
            session: Some(SessionInfo {
                id: SessionId::parse("s1").unwrap(),
                path: Some("a \"b\".silico".to_owned()),
                revision: two,
                transaction: false,
                reloaded: true,
            }),
            model: None,
            result: Ok(DiffAnswer {
                from,
                to,
                parameters,
                materials,
                changes,
            }),
        }
    }

    #[test]
    fn the_length_counted_is_the_texts_in_either_layout_and_past_it_the_refusal_says_both() {
        // Revision 1 to revision 2; and to and from the file on disk, which the refusal names
        // as such, its advice the file's: a nearer revision, or the file's own text.
        let one = Named::Revision(Revision::OPENED);
        let two = Named::Revision(Revision::OPENED.next().unwrap());
        // As the envelope writes it, its quotes escaped.
        let the_files = r#"compare the file with a nearer revision, or read the file with text and revision \"disk\""#;
        for (from, to, said, advice) in [
            (
                one,
                two,
                "revision 1 to revision 2",
                "diff revisions nearer each other, or read the text of each side with text instead",
            ),
            (
                one,
                Named::Disk,
                "revision 1 to the file on disk",
                the_files,
            ),
            (
                Named::Disk,
                two,
                "the file on disk to revision 2",
                the_files,
            ),
        ] {
            let response = answer(from, to);
            let Ok(diffed) = &response.result else {
                panic!("an answer");
            };
            for layout in [Layout::OneLine, Layout::Canonical] {
                // The text itself, written whole: the length the count must give.
                let whole = text(&super::super::response(&response).0, layout, usize::MAX).unwrap();
                let size = whole.len();
                assert_eq!(
                    written_length(&response, diffed, layout),
                    size as u64,
                    "{layout:?}"
                );
                // At the size, written; a byte short, refused, saying the size and the limit.
                assert_eq!(diff_answer_within(&response, layout, size), (true, whole));
                let (ok, refusal) = diff_answer_within(&response, layout, size - 1);
                assert!(!ok);
                let said = format!(
                    "the diff from {said} would be {size} bytes, more than the {} bytes a response may be",
                    size - 1
                );
                assert!(refusal.contains(&said), "{refusal}");
                assert!(
                    refusal
                        .contains("it has 9 changes, each written with the name of what changed"),
                    "{refusal}"
                );
                // The suggestion whole.
                assert!(
                    refusal.contains(&format!(r#""suggestion": "{advice}""#)),
                    "{refusal}"
                );
            }
        }
    }
}
