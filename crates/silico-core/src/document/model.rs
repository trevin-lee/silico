//! A `.silico` document's types (docs/design/m2.1-document-format.md). The JSON Schema
//! agents get is generated from them; the reader and writer are Silico's own (`decode`,
//! `write`), so the `serde` attributes here only shape the schema.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use silico_protocol::{BooleanOp, ElementKind, ElementRef, Primitive};

use super::draft::{NeutralPlane, NeutralPlaneSchema};
use super::field::{AngleField, CountField, LengthField, ProportionField};
use super::fingerprint::Fingerprint;
use super::hole::{HoleExtent, HoleHead};
use super::material::{Material, MaterialId, in_material_order};
use super::parameter::Parameter;
use super::pattern::{
    AxisReference, AxisReferenceSchema, Copies, LinearDirection, MirrorPlane, MirrorPlaneSchema,
    PatternFeature, PolarDistribution, Skipped, sorted_features, sorted_skip,
};
use super::plane::{PlaneMethod, PlaneReference};
use super::quantity::{Angle, Length, Proportion};
use super::sketch::{ElementId, Reference, Sketch};

/// A Silico document: a part's feature timeline, rebuilt from this text.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Silico document")]
pub struct Document {
    /// The format's version.
    pub silico: FormatVersion,
    /// The units every length and angle is written in.
    pub units: Units,
    /// The naming scheme the document's element names were written under.
    pub naming: NamingScheme,
    /// The parameters, named values the document's expressions read, at most 1,000
    /// (`MAX_PARAMETERS`), in the user's order, which is presentation only: a value may read
    /// a parameter listed after it (left out when there are none).
    #[serde(default)]
    #[schemars(
        description = "The parameters, named values the document's expressions read, at most 1,000, in the user's order, which is presentation only: a value may read a parameter listed after it (left out when there are none).",
        length(max = 1000)
    )]
    pub parameters: Vec<Parameter>,
    /// The materials, at most 1,000 (`MAX_MATERIALS`), written in ID order whatever order
    /// they're held in (docs/design/quantities-and-materials.md, section 3; left out when
    /// there are none).
    #[serde(default)]
    #[schemars(
        description = "The materials the part and its bodies may have, at most 1,000, written in ID order (left out when there are none).",
        length(max = 1000)
    )]
    pub materials: Vec<Material>,
    /// The part's material, by its ID: every body's but one whose first feature has a
    /// `material` of its own (left out when the part has none).
    #[serde(default)]
    #[schemars(with = "MaterialId")]
    pub material: Option<MaterialId>,
    /// The features, in timeline order: each may use only features before it.
    pub features: Vec<Feature>,
}

impl Document {
    /// Whether `self` and `other` are the same document as canonical form writes it, so
    /// each writes the other's text: every value equal, but the materials and each sketch's
    /// lists compared in ID order
    /// ([`Sketch::canonically_eq`](super::Sketch::canonically_eq)), as the writer puts them.
    /// A document read from a file whose lists aren't in ID order is the one its canonical
    /// text reads as, though `==` (which counts the order held) says not.
    pub fn canonically_eq(&self, other: &Document) -> bool {
        let Document {
            silico,
            units,
            naming,
            parameters,
            materials,
            material,
            features,
        } = self;
        *silico == other.silico
            && *units == other.units
            && *naming == other.naming
            && *parameters == other.parameters
            && in_material_order(materials) == in_material_order(&other.materials)
            && *material == other.material
            && features.len() == other.features.len()
            && features
                .iter()
                .zip(&other.features)
                .all(|(a, b)| a.canonically_eq(b))
    }

    /// The feature whose ID is `id`; or, refused naming `feature`, why there's no one such
    /// feature: none has it, or (in a document the gate refused) more than one does.
    ///
    /// It scans the whole timeline, so it's for a document that may hold an ID twice (one
    /// the gate hasn't passed, or refused). A holder of a [`Checked`](super::Checked) or a
    /// [`Model`](crate::recompute::Model) finds a feature by their index instead
    /// (`Checked::feature`, `Model::feature`), in logarithmic time.
    pub fn feature(&self, id: &FeatureId) -> Result<&Feature, crate::Error> {
        let mut found = self.features.iter().filter(|f| &f.id == id);
        let first = found.next().ok_or_else(|| no_feature(id))?;
        match found.count() {
            0 => Ok(first),
            more => Err(feature_refused(
                format!("{} features in the document have the ID {id}", more + 1),
                "give each feature an ID of its own: the gate refuses an ID used twice",
            )),
        }
    }

    /// What has the ID `id`, `feature` or `material`, and its name, if anything does: a new
    /// feature or material may take only an ID nothing has
    /// (docs/design/quantities-and-materials.md, section 3.2). A scan, for one ID at a time:
    /// the gate, which asks it of every feature, keeps an index of its own.
    pub(crate) fn holder_of(&self, id: &str) -> Option<(&'static str, &str)> {
        let feature = self.features.iter().find(|f| f.id.as_str() == id);
        feature
            .map(|feature| ("feature", feature.name.as_str()))
            .or_else(|| {
                self.material_of(id)
                    .map(|material| ("material", material.name.as_str()))
            })
    }

    /// The material whose ID is `id`, if there's one. A scan, as [`holder_of`](Self::holder_of)
    /// is.
    pub(crate) fn material_of(&self, id: &str) -> Option<&Material> {
        self.materials.iter().find(|m| m.id.as_str() == id)
    }

    /// Why an edit of the timeline that named `id`, an ID no feature has, can't be made: what
    /// the ID is, where it's a material's (docs/design/quantities-and-materials.md, section
    /// 5), or else that the document has no such feature, then `purpose`, what the edit wanted
    /// of it (` to add this one before`, or nothing).
    pub(crate) fn no_place(&self, id: &FeatureId, purpose: &str) -> String {
        if self.material_of(id.as_str()).is_some() {
            format!("{id} is a material, which has no place in the timeline")
        } else {
            format!("the document has no feature {id}{purpose}")
        }
    }

    /// The refusal of an edit of the timeline whose `feature` is `id`, which no feature has:
    /// as a read's ([`no_feature`]), but it says what a material's ID is, which an edit may be
    /// given ([`no_place`](Self::no_place)).
    pub(crate) fn no_feature_to_edit(&self, id: &FeatureId) -> crate::Error {
        feature_refused(
            self.no_place(id, ""),
            "name a feature by its ID, as the document holds it",
        )
    }

    /// The material `id` as a message names it ([`Material::named`]), or its ID alone where
    /// the document hasn't it. A scan, as [`holder_of`](Self::holder_of) is.
    pub(crate) fn material_named(&self, id: &MaterialId) -> String {
        self.material_of(id.as_str())
            .map_or_else(|| id.to_string(), Material::named)
    }
}

/// The format's version: 1. A document of another version is refused, naming it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FormatVersion;

impl FormatVersion {
    pub const NUMBER: u32 = 1;
}

impl JsonSchema for FormatVersion {
    fn schema_name() -> Cow<'static, str> {
        "FormatVersion".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "The format's version: 1.",
            "const": 1
        })
    }
}

/// The naming scheme a document's element names were written under (`naming`, M4.0): one
/// whose names Silico reads as they are ([`crate::naming::NAMING_SCHEMES_READ`]: the one it
/// names by, [`crate::naming::NAMING_SCHEME_NUMBER`], and every scheme from 5 before it,
/// each a strict superset of the one before, N10 to N15), so a name is never read under a
/// scheme that names otherwise than its own. A document of another scheme is refused,
/// naming it; one that records none was saved before the header recorded it, and is read
/// as scheme [`crate::naming::UNRECORDED_NAMING_SCHEME`]. Every save writes the scheme
/// Silico names by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NamingScheme;

impl NamingScheme {
    pub const NUMBER: u32 = crate::naming::NAMING_SCHEME_NUMBER;
}

impl JsonSchema for NamingScheme {
    fn schema_name() -> Cow<'static, str> {
        "NamingScheme".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let read = crate::naming::NAMING_SCHEMES_READ;
        let listed: Vec<String> = read.iter().map(u32::to_string).collect();
        // `5, 6, 7, 8, 9, 10, or 11`: the schemes read, as a sentence offers them.
        let listed = crate::error::either(&listed);
        let description = format!(
            "The naming scheme the document's element names were written under: {}, and every save writes {}. A document without it was saved before Silico recorded it, and is read as scheme {}.",
            listed,
            NamingScheme::NUMBER,
            crate::naming::UNRECORDED_NAMING_SCHEME
        );
        json_schema!({
            "description": description,
            "enum": read
        })
    }
}

/// The units header. Version 1 reads only millimetres at a resolution of 1 nm (angles in
/// degrees at 1 nanodegree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Units;

impl Units {
    pub const LENGTH: &'static str = "mm";
    pub const RESOLUTION: &'static str = "1nm";
}

impl JsonSchema for Units {
    fn schema_name() -> Cow<'static, str> {
        "Units".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "The units lengths and angles are written in. Version 1 reads only millimetres at 1 nm (angles in degrees at 1 nanodegree).",
            "type": "object",
            "properties": {
                "length": {"const": "mm"},
                "resolution": {"const": "1nm"}
            },
            "required": ["length", "resolution"],
            "additionalProperties": false
        })
    }
}

/// The refusal of a read whose `feature` names no feature of the document. An edit of the
/// timeline's is [`Document::no_feature_to_edit`].
pub(crate) fn no_feature(id: &FeatureId) -> crate::Error {
    feature_refused(
        format!("the document has no feature {id}"),
        "name a feature by its ID, as the document's outline lists them",
    )
}

/// A request's `feature` refused: `message`, with `suggestion`.
fn feature_refused(message: String, suggestion: &str) -> crate::Error {
    crate::Error::new(crate::ErrorCode::InvalidInput, message)
        .with_parameter("feature")
        .with_suggestion(suggestion)
}

/// A feature's ID: 8 characters of Crockford's base32 in lower case, unique within the
/// document. Other features refer to it by this.
///
/// Compared, ordered, hashed, and cloned as its text, exactly as derived; written out by
/// hand only so a test can count every comparison of two IDs (`document::compared`, in
/// test builds) and every copy of one (`document::cloned`), wherever it's made.
#[derive(Debug)]
pub struct FeatureId(String);

impl Clone for FeatureId {
    fn clone(&self) -> Self {
        #[cfg(test)]
        CLONED.with(|cloned| cloned.set(cloned.get() + 1));
        FeatureId(self.0.clone())
    }
}

impl PartialEq for FeatureId {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(test)]
        count_comparison();
        self.0 == other.0
    }
}

impl Eq for FeatureId {}

impl PartialOrd for FeatureId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FeatureId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        #[cfg(test)]
        count_comparison();
        self.0.cmp(&other.0)
    }
}

/// As its text hashes, so equal IDs hash alike.
impl std::hash::Hash for FeatureId {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

#[cfg(test)]
thread_local! {
    /// How many times two IDs have been compared on this thread.
    static COMPARED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
thread_local! {
    /// How many times an ID has been cloned on this thread.
    static CLONED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times an ID has been cloned on this thread so far, by anything: a test's count
/// of the copies a structure holds of IDs it could read where they are.
#[cfg(test)]
pub(crate) fn cloned() -> u64 {
    CLONED.with(std::cell::Cell::get)
}

#[cfg(test)]
fn count_comparison() {
    COMPARED.with(|compared| compared.set(compared.get() + 1));
}

/// How many times two IDs have been compared on this thread so far, for equality or order,
/// by anything (an index's search, a scan, a map's): a test's measure of a read's work
/// that no clock moves, and that a scan put back can't get past.
#[cfg(test)]
pub(crate) fn compared() -> u64 {
    COMPARED.with(std::cell::Cell::get)
}

/// The characters of an ID: Crockford's base32, lower case (no `i`, `l`, `o`, or `u`).
pub const ID_ALPHABET: &str = "0123456789abcdefghjkmnpqrstvwxyz";

/// How many characters an ID has.
pub const ID_LENGTH: usize = 8;

/// How an ID is spelled, as its refusals say it: [`ID_LENGTH`] characters of
/// [`ID_ALPHABET`].
pub(super) const ID_FORM: &str = "8 characters of digits and lower-case letters but i, l, o, and u";
const _: () = assert!(ID_LENGTH == 8);

/// Whether `text` is spelled as an ID is: a feature's, a material's, or a sketch element's.
pub(super) fn is_id(text: &str) -> bool {
    text.chars().count() == ID_LENGTH && text.chars().all(|c| ID_ALPHABET.contains(c))
}

/// The pattern an ID's schema gives: what [`is_id`] takes.
pub(super) fn id_pattern() -> String {
    format!("^[{ID_ALPHABET}]{{{ID_LENGTH}}}$")
}

impl FeatureId {
    /// The ID `text` writes, if it's one.
    pub fn new(text: &str) -> Option<Self> {
        is_id(text).then(|| FeatureId(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FeatureId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl JsonSchema for FeatureId {
    fn schema_name() -> Cow<'static, str> {
        "FeatureId".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A feature's ID: 8 characters of Crockford's base32 in lower case (digits and letters but i, l, o, and u).",
            "type": "string",
            "pattern": id_pattern()
        })
    }
}

/// The ID of a feature or a material, as an edit that takes either is given one: a document
/// spells the two alike and gives no ID to both, so which it is of is the document's to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemId(String);

impl ItemId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<FeatureId> for ItemId {
    fn from(id: FeatureId) -> Self {
        ItemId(id.0)
    }
}

impl From<MaterialId> for ItemId {
    fn from(id: MaterialId) -> Self {
        ItemId(id.as_str().to_owned())
    }
}

/// For an edit whose item may be none.
impl From<FeatureId> for Option<ItemId> {
    fn from(id: FeatureId) -> Self {
        Some(id.into())
    }
}

/// For an edit whose item may be none.
impl From<MaterialId> for Option<ItemId> {
    fn from(id: MaterialId) -> Self {
        Some(id.into())
    }
}

impl fmt::Display for ItemId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A point, `[x, y, z]`, in millimetres.
pub type Position = [Length; 3];

/// An element of a feature's solid, by its name in Silico's form as written
/// (docs/ports/naming.md, `m3tq8v0z.cut.Edge(G k7f2qx3m.box.Face6, G a91cw0de.cylinder.Face1)`):
/// in a document, never an element's number, which an upstream edit can make another's. The gate reads it back
/// (`naming::Name::parse`), knowing what each feature before it is; recompute finds the
/// element it names, or fails the feature saying so.
///
/// Commands answer with it too, as the text the wire writes: `angle`'s vertex and an
/// `elements` page's cursor, by their names (from a [`crate::naming::Name`]), and an export's faces left
/// out, by their names or, for a solid with no element map, as FreeCAD numbers them
/// ([`ElementName::numbered`]), which names the face only in that answer and is no reference
/// a document can hold (the gate refuses it). Never empty, but for a cursor's name as a client sent it
/// ([`ElementName::as_sent`]), which the listing reads as a name before it goes on from it,
/// refusing one that isn't.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ElementName(String);

impl ElementName {
    /// The name `text` writes, if it's not empty (whether it's a name, and whose, is the
    /// gate's to say).
    pub fn new(text: &str) -> Option<Self> {
        (!text.is_empty()).then(|| ElementName(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// An element as FreeCAD numbers it (`Face3`): an export's face of a solid with no
    /// element map.
    pub(crate) fn numbered(element: ElementRef) -> Self {
        ElementName(element.to_string())
    }

    /// A cursor's name as a client sent it, empty or not: `elements` reads it as a name where
    /// the listing goes on from it, and refuses one that isn't, as it refuses any other text.
    pub fn as_sent(text: &str) -> Self {
        ElementName(text.to_owned())
    }
}

impl From<&crate::naming::Name> for ElementName {
    /// The name as Silico writes it, which is never empty.
    fn from(name: &crate::naming::Name) -> Self {
        ElementName(name.to_string())
    }
}

impl JsonSchema for ElementName {
    fn schema_name() -> Cow<'static, str> {
        "ElementName".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "An element of an earlier feature's solid, by its name in Silico's form (feature.type.Kind(...)), never by its number. A sketch's elements appear only as sources in what a feature made of them, by ID (sketch.sketch.Edge.<id>, sketch.sketch.Vertex.<id>), its only region sketch.sketch.Face1: a pad's side face is pad.pad.Face(G sketch.sketch.Edge.<id>). A copy a pattern or mirror placed is pattern.type.Kind(C<instance> <name>), of an element of a feature's tool, or pattern.type.Kind(S<instance> <name>), of an element of the base solid; its instance its steps from the original along each direction, direction 1 first, trailing zeros left off (C2, C2,1, S1). A hole's element is named from the role of the curve or point of its profile it came of, at one of its sketch's points, the role between the source's letter and the point: hole.hole.Face(G wall sketch.sketch.Vertex.<id>), the wall of the hole at that point. A helix's side faces and edges carry the turn they lie in, from 1, between the source's letter and the source: helix.helix.Face(G turn2 sketch.sketch.Edge.<id>), its start and end faces none.",
            "type": "string",
            "minLength": 1
        })
    }
}

/// How far a chamfer cuts each edge back: along both its faces alike. (The uneven forms,
/// measured from one of each edge's faces, are left for later: which face is the document's
/// to name, not OCCT's order to pick.)
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChamferSize {
    #[schemars(with = "LengthField")]
    pub distance: Length,
}

/// One feature of the timeline: what it is, its version, and its name.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Feature {
    pub id: FeatureId,
    #[serde(flatten)]
    pub operation: Operation,
    #[serde(rename = "v")]
    pub version: FeatureVersion,
    pub name: Name,
    /// Whether the feature is suppressed: not built, a feature that consumes it building on
    /// the nearest unsuppressed feature up its chain (written only as true; a feature that
    /// isn't suppressed leaves it out).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[schemars(schema_with = "suppressed_schema")]
    pub suppressed: bool,
    /// The material of the body this feature starts, by its ID, in place of the part's: only
    /// on a feature that makes a solid and has no `base` (left out when the body has the
    /// part's).
    #[serde(default)]
    #[schemars(with = "MaterialId")]
    pub material: Option<MaterialId>,
    /// A note about the feature, kept with it (left out when there's none).
    #[schemars(extend("type" = "string"))]
    pub note: Option<String>,
    /// What the feature's solid measured when it was last built and saved; a rebuild that
    /// measures otherwise is drift (left out when it has none: new, or not built).
    #[serde(default)]
    #[schemars(with = "Fingerprint")]
    pub fingerprint: Option<Fingerprint>,
    /// Each of its fields that holds an expression (docs/design/m7.0-parameters.md, section
    /// 3.2), by path (`extent.length`, `directions.0.count`): the expression as the file
    /// writes it, in place of the field's number. The field holds 0 until the gate works
    /// the expression out, and then its value; the schema gives each field's own type.
    #[schemars(skip)]
    pub expressions: BTreeMap<String, String>,
}

impl Feature {
    /// Whether `self` and `other` are the same feature as canonical form writes it: every
    /// field equal, a sketch's lists compared in ID order
    /// ([`Operation::canonically_eq`]).
    pub fn canonically_eq(&self, other: &Feature) -> bool {
        // Every field taken apart, so one added is a compile error here until it's compared.
        let Feature {
            id,
            operation,
            version,
            name,
            suppressed,
            material,
            note,
            fingerprint,
            expressions,
        } = self;
        *id == other.id
            && written_alike(operation, expressions, &other.operation, &other.expressions)
            && *version == other.version
            && *name == other.name
            && *suppressed == other.suppressed
            && *material == other.material
            && *note == other.note
            && *fingerprint == other.fingerprint
    }
}

/// Whether two operations, each with the expressions its feature keeps, are written alike:
/// the same expressions at the same fields, and every other value equal
/// ([`Operation::canonically_eq`]), whatever the gate worked the expressions out to.
pub(crate) fn written_alike(
    operation: &Operation,
    expressions: &BTreeMap<String, String>,
    other: &Operation,
    other_expressions: &BTreeMap<String, String>,
) -> bool {
    expressions == other_expressions
        && as_written(operation, expressions).canonically_eq(&as_written(other, other_expressions))
}

/// `operation` as its text writes it: each field `expressions` holds an expression for at
/// 0, as the reader leaves it, whether the gate has worked it out or not
/// ([`field::unset`](super::field::unset)); borrowed as it is where there's none.
fn as_written<'a>(
    operation: &'a Operation,
    expressions: &BTreeMap<String, String>,
) -> Cow<'a, Operation> {
    if expressions.is_empty() {
        Cow::Borrowed(operation)
    } else {
        Cow::Owned(super::field::unset(operation, expressions.keys()))
    }
}

/// `suppressed`'s shape in the schema: `true` only, since a feature that isn't suppressed
/// leaves it out (decision 4: one spelling; the reader refuses `false`).
fn suppressed_schema(_: &mut SchemaGenerator) -> Schema {
    json_schema!({ "const": true })
}

/// A feature's version: changing a feature type's behaviour bumps it, and a document keeps
/// the behaviour it was made with. 1 for every type so far, so it holds no other value: a
/// document in memory can hold only what the file can.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FeatureVersion;

impl FeatureVersion {
    pub const NUMBER: u32 = 1;
}

impl JsonSchema for FeatureVersion {
    fn schema_name() -> Cow<'static, str> {
        "FeatureVersion".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "The feature's version: changing a feature type's behaviour bumps it, and a document keeps the behaviour it was made with. 1 for every type so far.",
            "const": 1
        })
    }
}

/// A feature's display name: any text but none, and needn't be unique.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Name(String);

impl Name {
    /// The name `text` is, if it isn't empty.
    pub fn new(text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        (!text.is_empty()).then_some(Name(text))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl JsonSchema for Name {
    fn schema_name() -> Cow<'static, str> {
        "Name".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "A display name, which needn't be unique.",
            "type": "string",
            "minLength": 1
        })
    }
}

/// Where a feature stores an element's name ([`Operation::stored_names`]): a fillet's or
/// chamfer's `edges`, by place, a sketch's face, `plane.face`, a shell's faces removed,
/// `faces.N`, by place, a linear pattern's direction,
/// `directions.N.along`, a polar pattern's `axis`, a mirror's `plane`, or a plane's
/// `method.from`, `method.hinge`, `method.points.N`, by place, or `method.edge`. Written as
/// the field's path (`edges.3`, `plane.face`, `directions.1.along`), as an error's
/// `parameter` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NameField {
    Edge(usize),
    Face,
    /// A shell's face removed, `faces.N`.
    Removed(usize),
    /// A draft's face drafted, `faces.N`.
    Drafted(usize),
    /// A draft's neutral plane, where it's a face, `neutral`.
    Neutral,
    Along(usize),
    Axis,
    Plane,
    /// The face a plane is built from, `method.from`.
    From,
    /// An angled plane's hinge, `method.hinge`.
    Hinge,
    /// One of a plane's three points, `method.points.N`.
    Point(usize),
    /// The edge a plane is square to, `method.edge`.
    SquareTo,
}

impl NameField {
    /// The kinds of element a name stored there may name: a direction an edge or a face
    /// (docs/design/m6.0-patterns.md, section 6), an axis an edge, a mirror's plane a face; a
    /// plane's `from` a face, its hinge and its edge an edge, and its points vertices
    /// (docs/ports/construction-planes.md, section 7.5).
    pub fn kinds(self) -> &'static [ElementKind] {
        match self {
            NameField::Edge(_) | NameField::Axis | NameField::Hinge | NameField::SquareTo => {
                &[ElementKind::Edge]
            }
            NameField::Face
            | NameField::Removed(_)
            | NameField::Drafted(_)
            | NameField::Neutral
            | NameField::Plane
            | NameField::From => &[ElementKind::Face],
            NameField::Along(_) => &[ElementKind::Edge, ElementKind::Face],
            NameField::Point(_) => &[ElementKind::Vertex],
        }
    }
}

impl fmt::Display for NameField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NameField::Edge(i) => write!(f, "edges.{i}"),
            NameField::Face => f.write_str("plane.face"),
            NameField::Removed(i) | NameField::Drafted(i) => write!(f, "faces.{i}"),
            NameField::Neutral => f.write_str("neutral"),
            NameField::Along(i) => write!(f, "directions.{i}.along"),
            NameField::Axis => f.write_str("axis"),
            NameField::Plane => f.write_str("plane"),
            NameField::From => f.write_str("method.from"),
            NameField::Hinge => f.write_str("method.hinge"),
            NameField::Point(i) => write!(f, "method.points.{i}"),
            NameField::SquareTo => f.write_str("method.edge"),
        }
    }
}

/// What a feature makes. A primitive makes a solid; a boolean makes one from two earlier
/// features' solids, consuming them; a sketch makes no solid; a pad, pocket, revolve, or
/// groove sweeps a sketch's profile into a solid, and fuses it with its base or cuts it from
/// it, consuming the base and using the sketch (docs/design/m3.6-sketch-features.md, S1).
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Operation {
    /// A box from `position` (its lowest corner), `length` along x, `width` along y, and
    /// `height` along z.
    Box {
        #[schemars(with = "[LengthField; 3]")]
        position: Position,
        #[schemars(with = "LengthField")]
        length: Length,
        #[schemars(with = "LengthField")]
        width: Length,
        #[schemars(with = "LengthField")]
        height: Length,
    },
    /// A cylinder along z, its base centred on `position`.
    Cylinder {
        #[schemars(with = "[LengthField; 3]")]
        position: Position,
        #[schemars(with = "LengthField")]
        radius: Length,
        #[schemars(with = "LengthField")]
        height: Length,
    },
    /// A sphere centred on `position`.
    Sphere {
        #[schemars(with = "[LengthField; 3]")]
        position: Position,
        #[schemars(with = "LengthField")]
        radius: Length,
    },
    /// A cone along z, its base (`radius1`) centred on `position`, `radius2` at `height`.
    /// Either radius may be zero, not both.
    Cone {
        #[schemars(with = "[LengthField; 3]")]
        position: Position,
        #[schemars(with = "LengthField")]
        radius1: Length,
        #[schemars(with = "LengthField")]
        radius2: Length,
        #[schemars(with = "LengthField")]
        height: Length,
    },
    /// A torus around z, centred on `position`: `radius1` from the axis to the tube's
    /// centre, `radius2` the tube's.
    Torus {
        #[schemars(with = "[LengthField; 3]")]
        position: Position,
        #[schemars(with = "LengthField")]
        radius1: Length,
        #[schemars(with = "LengthField")]
        radius2: Length,
    },
    /// Everything in either of two features' solids.
    Fuse { base: FeatureId, tool: FeatureId },
    /// `base`'s solid less what's in `tool`'s.
    Cut { base: FeatureId, tool: FeatureId },
    /// What's in both of two features' solids.
    Common { base: FeatureId, tool: FeatureId },
    /// A constrained 2D sketch (docs/design/m3.2-sketch-format.md).
    Sketch(Sketch),
    /// `base`'s solid with `edges` rounded to `radius`.
    Fillet {
        base: FeatureId,
        #[schemars(length(min = 1))]
        edges: Vec<ElementName>,
        #[schemars(with = "LengthField")]
        radius: Length,
    },
    /// `base`'s solid with `edges` cut back by `size`.
    Chamfer {
        base: FeatureId,
        #[schemars(length(min = 1))]
        edges: Vec<ElementName>,
        size: ChamferSize,
    },
    /// `sketch`'s profile swept along the sketch's normal as `extent` says, and fused with
    /// `base`'s solid, if it has one (left out when it has none).
    Pad {
        #[serde(default)]
        #[schemars(with = "FeatureId")]
        base: Option<FeatureId>,
        sketch: FeatureId,
        extent: PadExtent,
    },
    /// `sketch`'s profile swept against the sketch's normal as `extent` says, and cut from
    /// `base`'s solid.
    Pocket {
        base: FeatureId,
        sketch: FeatureId,
        extent: PocketExtent,
    },
    /// `sketch`'s profile turned about `axis` as `extent` says, and fused with `base`'s
    /// solid, if it has one (left out when it has none).
    Revolve {
        #[serde(default)]
        #[schemars(with = "FeatureId")]
        base: Option<FeatureId>,
        sketch: FeatureId,
        axis: Axis,
        extent: TurnExtent,
    },
    /// `sketch`'s profile turned about `axis` as `extent` says, and cut from `base`'s solid.
    Groove {
        base: FeatureId,
        sketch: FeatureId,
        axis: Axis,
        extent: TurnExtent,
    },
    /// `base`'s solid with copies of `copies` placed along one or two `directions`, each
    /// instance's steps along them by place, `skip`'s instances left out.
    #[serde(rename = "linear_pattern")]
    LinearPattern {
        base: FeatureId,
        copies: Copies,
        #[schemars(length(min = 1, max = 2))]
        directions: Vec<LinearDirection>,
        skip: Vec<Skipped>,
    },
    /// `base`'s solid with copies of `copies` turned about `axis`, right-handed, or
    /// left-handed when `reversed`, `count` instances the original included, `skip`'s left
    /// out.
    #[serde(rename = "polar_pattern")]
    PolarPattern {
        base: FeatureId,
        copies: Copies,
        #[schemars(with = "AxisReferenceSchema")]
        axis: AxisReference,
        reversed: bool,
        distribution: PolarDistribution,
        #[schemars(with = "CountField")]
        count: u32,
        skip: Vec<Skipped>,
    },
    /// `base`'s solid with `copies` mirrored about `plane`, merged into it.
    Mirror {
        base: FeatureId,
        copies: Copies,
        #[schemars(with = "MirrorPlaneSchema")]
        plane: MirrorPlane,
    },
    /// `base`'s solid hollowed into a wall `thickness` thick, open where `faces` are removed:
    /// every other face offset by `thickness`, into the solid when `direction` is `inside`,
    /// out of it when `outside`, the offset faces joined as `join` says where they part
    /// (docs/ports/shell.md).
    Shell {
        base: FeatureId,
        #[schemars(length(min = 1))]
        faces: Vec<ElementName>,
        #[schemars(with = "LengthField")]
        thickness: Length,
        direction: ShellDirection,
        join: ShellJoin,
    },
    /// `base`'s solid with `faces` tapered by `angle` about the `neutral` plane: each turned
    /// about its line on the plane until it makes `angle` with the plane's normal, the pull,
    /// leaning away from the pull's side, or toward it where `reversed`; every face tangent to
    /// one listed drafted with it (docs/ports/draft.md, section 7.2).
    Draft {
        base: FeatureId,
        #[schemars(length(min = 1))]
        faces: Vec<ElementName>,
        #[schemars(with = "AngleField")]
        angle: Angle,
        #[schemars(with = "NeutralPlaneSchema")]
        neutral: NeutralPlane,
        reversed: bool,
    },
    /// Holes `diameter` across cut from `base`'s solid, one at each of `sketch`'s points
    /// that isn't construction, with the `head` cut and to the `extent` given
    /// (docs/ports/hole.md, section 7).
    Hole {
        base: FeatureId,
        sketch: FeatureId,
        #[schemars(with = "LengthField")]
        diameter: Length,
        head: HoleHead,
        extent: HoleExtent,
    },
    /// `sections`' profiles joined in order by one solid (each section a sketch's one region,
    /// or its one point, as the first section or the last), ruled between each pair of
    /// sections when `ruled`, or else one smooth surface through them all, and the last joined
    /// back to the first when `closed` (which takes three sections or more, none a point, and
    /// `ruled`); fused with `base`'s solid, if it has one (left out when it has none)
    /// (docs/ports/loft.md, section 7).
    Loft {
        #[serde(default)]
        #[schemars(with = "FeatureId")]
        base: Option<FeatureId>,
        #[schemars(length(min = 2, max = 1000))]
        sections: Vec<FeatureId>,
        ruled: bool,
        closed: bool,
    },
    /// A loft of `sections`, as `loft` makes it, cut from `base`'s solid.
    #[serde(rename = "loft_cut")]
    LoftCut {
        base: FeatureId,
        #[schemars(length(min = 2, max = 1000))]
        sections: Vec<FeatureId>,
        ruled: bool,
        closed: bool,
    },
    /// A construction plane, made by `method`, its normal flipped where `reversed` (which
    /// never moves it): no solid, referenced by its ID by sketches drawn on it, planes built
    /// on it, and mirrors about it (docs/ports/construction-planes.md, section 7.1).
    Plane { method: PlaneMethod, reversed: bool },
    /// `sketch`'s profile swept along a helix about `axis`, as `extent` and `hand` say, and
    /// fused with `base`'s solid, if it has one (left out when it has none).
    Helix {
        #[serde(default)]
        #[schemars(with = "FeatureId")]
        base: Option<FeatureId>,
        sketch: FeatureId,
        axis: Axis,
        extent: HelixExtent,
        hand: HelixHand,
    },
    /// `sketch`'s profile swept along a helix about `axis`, as `extent` and `hand` say, and
    /// cut from `base`'s solid.
    #[serde(rename = "helix_cut")]
    HelixCut {
        base: FeatureId,
        sketch: FeatureId,
        axis: Axis,
        extent: HelixExtent,
        hand: HelixHand,
    },
    /// `sketch`'s profile swept along `path`'s curves, one chain of them, turning with it
    /// or kept parallel as `orientation` says, and fused with `base`'s solid, if it has one
    /// (left out when it has none) (docs/ports/sweep.md, §7).
    #[serde(rename = "sweep")]
    Sweep {
        #[serde(default)]
        #[schemars(with = "FeatureId")]
        base: Option<FeatureId>,
        sketch: FeatureId,
        path: FeatureId,
        orientation: SweepOrientation,
    },
    /// `sketch`'s profile swept along `path`'s curves as `sweep` sweeps it, and cut from
    /// `base`'s solid.
    #[serde(rename = "sweep_cut")]
    SweepCut {
        base: FeatureId,
        sketch: FeatureId,
        path: FeatureId,
        orientation: SweepOrientation,
    },
}

/// How far a helix goes along its axis: by its pitch, the distance a turn advances, and its
/// height, each above 0 and at most a kilometre, the turns derived from the two in integers
/// (docs/ports/helix.md, section 7.1). `reversed`: the helix advances against the axis's
/// direction, or along it when `false`.
/// Or by its pitch and its turns, or its height and its turns, the turns a proportion above 0
/// and at most 100, and the third value derived from the two exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum HelixExtent {
    PitchHeight {
        #[schemars(with = "LengthField")]
        pitch: Length,
        #[schemars(with = "LengthField")]
        height: Length,
        reversed: bool,
    },
    PitchTurns {
        #[schemars(with = "LengthField")]
        pitch: Length,
        #[schemars(with = "ProportionField")]
        turns: Proportion,
        reversed: bool,
    },
    HeightTurns {
        #[schemars(with = "LengthField")]
        height: Length,
        #[schemars(with = "ProportionField")]
        turns: Proportion,
        reversed: bool,
    },
}

/// A turn's billionths, as a proportion counts them (a helix's `turns`, read and checked).
pub(crate) const TURN_BILLIONTHS: i64 = Proportion::ONE.billionths();

impl HelixExtent {
    /// Whether the helix advances against its axis's direction.
    pub fn reversed(self) -> bool {
        match self {
            HelixExtent::PitchHeight { reversed, .. }
            | HelixExtent::PitchTurns { reversed, .. }
            | HelixExtent::HeightTurns { reversed, .. } => reversed,
        }
    }

    /// Its turns, pitch, and height, worked out from the file's integers, never by a
    /// division in floating point: `pitch_height`'s turns are H div P and (H mod P)/P, the
    /// turn forms' the proportion's whole part and the rest of its billionths, and the
    /// derived length the exact ratio of the given two. `None` where a value isn't above 0,
    /// which the gate refuses.
    pub fn turns(self) -> Option<HelixTurns> {
        let exact = |nm: i64| NmRatio {
            num: i128::from(nm),
            den: 1,
        };
        let by_turns = |turns: Proportion| {
            let t = turns.billionths();
            (t / TURN_BILLIONTHS, t % TURN_BILLIONTHS, TURN_BILLIONTHS)
        };
        let (whole, rest, per_turn, pitch, height) = match self {
            HelixExtent::PitchHeight { pitch, height, .. } => {
                let (p, h) = (pitch.nm(), height.nm());
                if p <= 0 || h <= 0 {
                    return None;
                }
                (h / p, h % p, p, exact(p), exact(h))
            }
            HelixExtent::PitchTurns { pitch, turns, .. } => {
                if pitch.nm() <= 0 || turns.billionths() <= 0 {
                    return None;
                }
                let (whole, rest, per_turn) = by_turns(turns);
                let height = NmRatio {
                    num: i128::from(pitch.nm()) * i128::from(turns.billionths()),
                    den: i128::from(TURN_BILLIONTHS),
                };
                (whole, rest, per_turn, exact(pitch.nm()), height)
            }
            HelixExtent::HeightTurns { height, turns, .. } => {
                if height.nm() <= 0 || turns.billionths() <= 0 {
                    return None;
                }
                let (whole, rest, per_turn) = by_turns(turns);
                let pitch = NmRatio {
                    num: i128::from(height.nm()) * i128::from(TURN_BILLIONTHS),
                    den: i128::from(turns.billionths()),
                };
                (whole, rest, per_turn, pitch, exact(height.nm()))
            }
        };
        Some(HelixTurns {
            whole,
            rest,
            per_turn,
            pitch,
            height,
        })
    }
}

/// A helix's turns and lengths, exactly: `whole` turns and `rest` of `per_turn` more (the
/// last part turn, none where `rest` is 0), its pitch and its height in nanometres. `rest`
/// and `per_turn` are in the form's own units (`pitch_height`'s nanometres of its pitch, the
/// turn forms' billionths of a turn), so they're the crate's alone; outside it, the part
/// turn is [`HelixTurns::part`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelixTurns {
    pub(crate) whole: i64,
    pub(crate) rest: i64,
    pub(crate) per_turn: i64,
    pub(crate) pitch: NmRatio,
    pub(crate) height: NmRatio,
}

impl HelixTurns {
    /// Its whole turns.
    pub fn whole(self) -> i64 {
        self.whole
    }

    /// Its pitch, exactly.
    pub fn pitch(self) -> NmRatio {
        self.pitch
    }

    /// Its height, exactly.
    pub fn height(self) -> NmRatio {
        self.height
    }

    /// The last part turn, rest / per_turn: one correctly rounded division of two integers,
    /// so the same part, however a form says it, gives the same bits.
    pub fn part(self) -> f64 {
        self.rest as f64 / self.per_turn as f64
    }
}

/// A length in nanometres as a ratio of integers, `num` / `den`, `den` above 0: a helix's
/// derived pitch or height, which needn't be whole nanometres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NmRatio {
    pub num: i128,
    pub den: i128,
}

impl NmRatio {
    /// The length, where it's whole nanometres a document can hold.
    pub fn exact(self) -> Option<Length> {
        if self.num % self.den == 0 {
            i64::try_from(self.num / self.den).ok().map(Length::from_nm)
        } else {
            None
        }
    }

    /// In millimetres, as the kernel takes it: a whole number of nanometres as
    /// [`Length::mm`] gives it, so a length given and the same length derived are the same
    /// bits; otherwise its whole nanometres and the rest, each converted once.
    pub fn mm(self) -> f64 {
        match self.exact() {
            Some(length) => length.mm(),
            None => {
                let (whole, rest) = (self.num / self.den, self.num % self.den);
                (whole as f64 + rest as f64 / self.den as f64) / 1e6
            }
        }
    }

    /// As a message writes it, in millimetres: whole nanometres as the document would write
    /// them, otherwise the value the kernel is sent ([`NmRatio::mm`]).
    pub fn text(self) -> String {
        match self.exact() {
            Some(exact) => exact.to_string(),
            None => silico_protocol::format_number(self.mm()),
        }
    }

    /// Whether it's above `nm` nanometres.
    pub fn above(self, nm: i64) -> bool {
        self.num > i128::from(nm) * self.den
    }

    /// Whether it's under `nm` nanometres.
    pub fn under(self, nm: i64) -> bool {
        self.num < i128::from(nm) * self.den
    }
}

/// Which way a helix turns: `right`, counter-clockwise about its direction of advance seen
/// with that direction toward the eye (the right-hand rule, a right-hand thread's), or
/// `left`. Turning a helix end for end (`reversed`) keeps its hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum HelixHand {
    Right,
    Left,
}

impl HelixHand {
    pub const ALL: [HelixHand; 2] = [HelixHand::Right, HelixHand::Left];

    /// As the file writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            HelixHand::Right => "right",
            HelixHand::Left => "left",
        }
    }
}

/// How a sweep's profile turns as it's swept along its path (docs/ports/sweep.md, decision
/// 4): `follow`, keeping its angle to the path (SolidWorks' *Follow Path*, Fusion's
/// *Perpendicular*), or `fixed`, kept parallel to where it starts (SolidWorks' *Keep Normal
/// Constant*, Fusion's *Parallel*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SweepOrientation {
    Follow,
    Fixed,
}

impl SweepOrientation {
    pub const ALL: [SweepOrientation; 2] = [SweepOrientation::Follow, SweepOrientation::Fixed];

    /// As the file writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            SweepOrientation::Follow => "follow",
            SweepOrientation::Fixed => "fixed",
        }
    }

    /// As the kernel's request takes it.
    pub fn kernel(self) -> silico_protocol::SweepOrientation {
        match self {
            SweepOrientation::Follow => silico_protocol::SweepOrientation::Follow,
            SweepOrientation::Fixed => silico_protocol::SweepOrientation::Fixed,
        }
    }
}

/// Which side of its faces a shell's wall is made on: `inside` the solid (its faces the
/// wall's outside), or `outside` it (its faces the wall's inside: SolidWorks' *Shell
/// outward*).
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ShellDirection {
    Inside,
    Outside,
}

impl ShellDirection {
    pub const ALL: [ShellDirection; 2] = [ShellDirection::Inside, ShellDirection::Outside];

    /// As the file writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            ShellDirection::Inside => "inside",
            ShellDirection::Outside => "outside",
        }
    }
}

/// How a shell's offset faces are joined where they part (outside a convex edge, inside a
/// concave one): `arc`, rounded by a tube on each edge and a ball on each corner (Fusion's
/// Rounded Offset), or `intersection`, the faces extended until they meet (Fusion's Sharp
/// Offset): FreeCAD's two.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ShellJoin {
    Arc,
    Intersection,
}

impl ShellJoin {
    pub const ALL: [ShellJoin; 2] = [ShellJoin::Arc, ShellJoin::Intersection];

    /// The kernel's join.
    pub fn thick_join(self) -> silico_protocol::ThickJoin {
        match self {
            ShellJoin::Arc => silico_protocol::ThickJoin::Arc,
            ShellJoin::Intersection => silico_protocol::ThickJoin::Intersection,
        }
    }

    /// As the file writes it: the kernel's word for it.
    pub fn as_str(self) -> &'static str {
        self.thick_join().word()
    }
}

/// How far a pad goes from its sketch's plane: each form holds exactly the values it needs.
/// Lengths are above 0; `reversed` only where it changes the solid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PadExtent {
    /// `length` along the feature's direction, or against it when `reversed`.
    OneSide {
        #[schemars(with = "LengthField")]
        length: Length,
        reversed: bool,
    },
    /// `length / 2` each way from the plane.
    Symmetric {
        #[schemars(with = "LengthField")]
        length: Length,
    },
    /// `length` along the feature's direction and `length2` against it.
    TwoSides {
        #[schemars(with = "LengthField")]
        length: Length,
        #[schemars(with = "LengthField")]
        length2: Length,
    },
}

/// How far a pocket goes from its sketch's plane: a pad's forms, or through everything of
/// its base along its direction (against it when `reversed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PocketExtent {
    /// `length` along the feature's direction, or against it when `reversed`.
    OneSide {
        #[schemars(with = "LengthField")]
        length: Length,
        reversed: bool,
    },
    /// `length / 2` each way from the plane.
    Symmetric {
        #[schemars(with = "LengthField")]
        length: Length,
    },
    /// `length` along the feature's direction and `length2` against it.
    TwoSides {
        #[schemars(with = "LengthField")]
        length: Length,
        #[schemars(with = "LengthField")]
        length2: Length,
    },
    /// Through everything of its base along the feature's direction, or against it when
    /// `reversed`.
    ThroughAll { reversed: bool },
}

/// How far a revolve or groove turns its profile: an angle above 0° and at most 360°.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TurnExtent {
    /// `angle` right-handed about the axis, or left-handed when `reversed`.
    OneSide {
        #[schemars(with = "AngleField")]
        angle: Angle,
        reversed: bool,
    },
    /// `angle / 2` each way from the sketch.
    Symmetric {
        #[schemars(with = "AngleField")]
        angle: Angle,
    },
}

/// A pad's, pocket's, revolve's, or groove's extent, for what reads every form alike: the
/// writer, the gate, and the outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    Pad(PadExtent),
    Pocket(PocketExtent),
    Turn(TurnExtent),
    Helix(HelixExtent),
}

impl Extent {
    /// The form's `type`, as the file writes it.
    pub fn type_name(self) -> &'static str {
        match self {
            Extent::Pad(PadExtent::OneSide { .. })
            | Extent::Pocket(PocketExtent::OneSide { .. })
            | Extent::Turn(TurnExtent::OneSide { .. }) => "one_side",
            Extent::Pad(PadExtent::Symmetric { .. })
            | Extent::Pocket(PocketExtent::Symmetric { .. })
            | Extent::Turn(TurnExtent::Symmetric { .. }) => "symmetric",
            Extent::Pad(PadExtent::TwoSides { .. })
            | Extent::Pocket(PocketExtent::TwoSides { .. }) => "two_sides",
            Extent::Pocket(PocketExtent::ThroughAll { .. }) => "through_all",
            Extent::Helix(HelixExtent::PitchHeight { .. }) => "pitch_height",
            Extent::Helix(HelixExtent::PitchTurns { .. }) => "pitch_turns",
            Extent::Helix(HelixExtent::HeightTurns { .. }) => "height_turns",
        }
    }

    /// The form's values after its `type`, in the order the file writes them, each by its
    /// field.
    pub fn values(self) -> Vec<(&'static str, ExtentValue)> {
        use ExtentValue::{Angle as A, Length as L, Reversed as R, Turns as T};
        match self {
            Extent::Pad(PadExtent::OneSide { length, reversed })
            | Extent::Pocket(PocketExtent::OneSide { length, reversed }) => {
                vec![("length", L(length)), ("reversed", R(reversed))]
            }
            Extent::Pad(PadExtent::Symmetric { length })
            | Extent::Pocket(PocketExtent::Symmetric { length }) => vec![("length", L(length))],
            Extent::Pad(PadExtent::TwoSides { length, length2 })
            | Extent::Pocket(PocketExtent::TwoSides { length, length2 }) => {
                vec![("length", L(length)), ("length2", L(length2))]
            }
            Extent::Pocket(PocketExtent::ThroughAll { reversed }) => {
                vec![("reversed", R(reversed))]
            }
            Extent::Turn(TurnExtent::OneSide { angle, reversed }) => {
                vec![("angle", A(angle)), ("reversed", R(reversed))]
            }
            Extent::Turn(TurnExtent::Symmetric { angle }) => vec![("angle", A(angle))],
            Extent::Helix(HelixExtent::PitchHeight {
                pitch,
                height,
                reversed,
            }) => vec![
                ("pitch", L(pitch)),
                ("height", L(height)),
                ("reversed", R(reversed)),
            ],
            Extent::Helix(HelixExtent::PitchTurns {
                pitch,
                turns,
                reversed,
            }) => vec![
                ("pitch", L(pitch)),
                ("turns", T(turns)),
                ("reversed", R(reversed)),
            ],
            Extent::Helix(HelixExtent::HeightTurns {
                height,
                turns,
                reversed,
            }) => vec![
                ("height", L(height)),
                ("turns", T(turns)),
                ("reversed", R(reversed)),
            ],
        }
    }
}

/// One of an extent's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtentValue {
    Length(Length),
    Angle(Angle),
    Reversed(bool),
    /// A helix's turns.
    Turns(Proportion),
}

/// What a revolve, groove, helix, or helix cut turns about: the sketch's x axis (from its
/// origin along +x), its y axis (along +y), or a line of the sketch, construction or not,
/// from its `from` point to its `to`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Axis {
    XAxis,
    YAxis,
    Line(ElementId),
}

impl Axis {
    /// The axis `text` writes, if it's one: `x_axis`, `y_axis`, or an element's ID (whether
    /// it's a line of the sketch is the gate's to say).
    pub fn new(text: &str) -> Option<Self> {
        match Reference::new(text)? {
            Reference::XAxis => Some(Axis::XAxis),
            Reference::YAxis => Some(Axis::YAxis),
            Reference::Element(id) => Some(Axis::Line(id)),
            Reference::Origin => None,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Axis::XAxis => Reference::X_AXIS,
            Axis::YAxis => Reference::Y_AXIS,
            Axis::Line(id) => id.as_str(),
        }
    }
}

impl fmt::Display for Axis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl JsonSchema for Axis {
    fn schema_name() -> Cow<'static, str> {
        "Axis".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let pattern = format!("^([{ID_ALPHABET}]{{{ID_LENGTH}}}|x_axis|y_axis)$");
        json_schema!({
            "description": "What a revolve or groove turns about: x_axis (the sketch's, from its origin along +x), y_axis (along +y), or the ID of a line of the sketch, construction or not, from its `from` point to its `to`. It is also what a helix or helix cut turns about and advances along.",
            "type": "string",
            "pattern": pattern
        })
    }
}

/// Which of the features that sweep a sketch's profile a feature is: what it does with its
/// sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SketchFeature {
    Pad,
    Pocket,
    Revolve,
    Groove,
    Helix,
    HelixCut,
    /// A sweep along a path (`sweep`), and its cut (`sweep_cut`): docs/ports/sweep.md.
    Sweep,
    SweepCut,
}

impl SketchFeature {
    /// Every sketch feature.
    pub const ALL: [SketchFeature; 8] = [
        SketchFeature::Pad,
        SketchFeature::Pocket,
        SketchFeature::Revolve,
        SketchFeature::Groove,
        SketchFeature::Helix,
        SketchFeature::HelixCut,
        SketchFeature::Sweep,
        SketchFeature::SweepCut,
    ];

    /// The `type` the file writes: `pad`, `pocket`, `revolve`, `groove`, `helix`, `helix_cut`,
    /// `sweep`, `sweep_cut`.
    pub fn word(self) -> &'static str {
        match self {
            SketchFeature::Pad => "pad",
            SketchFeature::Pocket => "pocket",
            SketchFeature::Revolve => "revolve",
            SketchFeature::Groove => "groove",
            SketchFeature::Helix => "helix",
            SketchFeature::HelixCut => "helix_cut",
            SketchFeature::Sweep => "sweep",
            SketchFeature::SweepCut => "sweep_cut",
        }
    }

    /// Whether it fuses its sweep with its base (a pad, a revolve, a helix, a sweep), rather
    /// than cutting it away (a pocket, a groove, a helix cut, a sweep cut).
    pub fn adds(self) -> bool {
        matches!(
            self,
            SketchFeature::Pad
                | SketchFeature::Revolve
                | SketchFeature::Helix
                | SketchFeature::Sweep
        )
    }
}

/// What a feature makes its solid with ([`Operation::made`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Made {
    /// A primitive, from nothing.
    Primitive(Primitive),
    /// A boolean of its `base` and `tool` features' solids.
    Boolean(BooleanOp),
    /// No solid: a sketch (solved in M3.3).
    Sketch,
    /// Its `base` feature's solid with edges rounded, to the radius.
    Fillet { radius: f64 },
    /// Its `base` feature's solid with edges cut back, by the distance.
    Chamfer { distance: f64 },
    /// A sketch's profile swept, and fused with or cut from its `base`, if it has one.
    SketchFeature(SketchFeature),
    /// Copies of originals' tools, or of its base's whole solid, placed and fused with or
    /// cut from its `base` (built from M6.3).
    Pattern(PatternFeature),
    /// Its `base` feature's solid hollowed into a wall: `thickness` signed as the kernel
    /// takes it, negative into the solid (a shell `inside`), and the join.
    Shell { thickness: f64, join: ShellJoin },
    /// Its `base` feature's solid with faces drafted: `angle` in radians, negative where the
    /// draft is `reversed`, as the kernel takes it (docs/ports/draft.md, section 7.1).
    Draft { angle: f64 },
    /// Holes drilled at a sketch's points and cut from its `base` (M6.12).
    Hole,
    /// Sketches' profiles lofted, and fused with its `base`, if it has one, where it `adds`
    /// (a loft), or cut from it (a loft cut).
    Loft { adds: bool },
    /// No solid: a construction plane, placed by the rebuild (Planes 2).
    Plane,
}

impl Made {
    /// Whether a pattern or mirror can copy a feature that makes its solid so, naming it in
    /// `copies.features`: one that builds a tool of its own and fuses it with its base or cuts
    /// it from it, so the tool can be placed again (docs/design/m6.0-patterns.md): a sketch
    /// feature, a hole, or a loft or loft cut. The gate's one rule for it, its words from
    /// [`copyable_types`]. Every kind is listed, so a new one is decided here.
    pub fn copyable(self) -> bool {
        match self {
            Made::SketchFeature(_) | Made::Hole | Made::Loft { .. } => true,
            Made::Primitive(_)
            | Made::Boolean(_)
            | Made::Sketch
            | Made::Fillet { .. }
            | Made::Chamfer { .. }
            | Made::Pattern(_)
            | Made::Shell { .. }
            | Made::Draft { .. }
            | Made::Plane => false,
        }
    }
}

/// The `type` of every feature a pattern or mirror can copy ([`Made::copyable`]), as the
/// file writes it: the sketch features in [`SketchFeature::ALL`]'s order, then `hole`,
/// `loft`, and `loft_cut`.
pub fn copyable_types() -> impl Iterator<Item = &'static str> {
    SketchFeature::ALL
        .into_iter()
        .map(SketchFeature::word)
        .chain(["hole", "loft", "loft_cut"])
}

impl Operation {
    /// Whether `self` and `other` are the same as canonical form writes them: equal, but
    /// two sketches compared with their lists in ID order
    /// ([`Sketch::canonically_eq`](super::Sketch::canonically_eq)).
    pub fn canonically_eq(&self, other: &Operation) -> bool {
        match (self, other) {
            (Operation::Sketch(a), Operation::Sketch(b)) => a.canonically_eq(b),
            // A pattern's `copies.features` and `skip` are sets, written sorted; any other
            // operation is in written order as it is.
            _ => self.in_written_order() == other.in_written_order(),
        }
    }

    /// A pattern's, or a mirror's, `copies.features` and `skip` in the order canonical form
    /// writes them, sorted; any other operation as it is.
    pub(crate) fn in_written_order(&self) -> Operation {
        let mut sorted = self.clone();
        let (copies, skip) = match &mut sorted {
            Operation::LinearPattern { copies, skip, .. }
            | Operation::PolarPattern { copies, skip, .. } => (copies, Some(skip)),
            Operation::Mirror { copies, .. } => (copies, None),
            _ => return sorted,
        };
        // In the order the writer writes them: the one order of each set.
        if let Copies::Features { features } = copies {
            *features = sorted_features(features).into_iter().cloned().collect();
        }
        if let Some(skip) = skip {
            *skip = sorted_skip(skip).into_iter().cloned().collect();
        }
        sorted
    }

    /// What the feature makes its solid with: a primitive from nothing, a boolean of two
    /// earlier solids, or a fillet or chamfer of one; or, for a sketch, no solid. Every
    /// kind of feature is one, so a new kind has to say which (and so how its elements are
    /// named).
    pub fn made(&self) -> Made {
        match *self {
            Operation::Box {
                length,
                width,
                height,
                ..
            } => Made::Primitive(Primitive::Box {
                dx: length.mm(),
                dy: width.mm(),
                dz: height.mm(),
            }),
            Operation::Cylinder { radius, height, .. } => Made::Primitive(Primitive::Cylinder {
                radius: radius.mm(),
                height: height.mm(),
            }),
            Operation::Sphere { radius, .. } => Made::Primitive(Primitive::Sphere {
                radius: radius.mm(),
            }),
            Operation::Cone {
                radius1,
                radius2,
                height,
                ..
            } => Made::Primitive(Primitive::Cone {
                radius1: radius1.mm(),
                radius2: radius2.mm(),
                height: height.mm(),
            }),
            Operation::Torus {
                radius1, radius2, ..
            } => Made::Primitive(Primitive::Torus {
                major_radius: radius1.mm(),
                minor_radius: radius2.mm(),
            }),
            Operation::Fuse { .. } => Made::Boolean(BooleanOp::Fuse),
            Operation::Cut { .. } => Made::Boolean(BooleanOp::Cut),
            Operation::Common { .. } => Made::Boolean(BooleanOp::Common),
            Operation::Sketch(_) => Made::Sketch,
            Operation::Fillet { radius, .. } => Made::Fillet {
                radius: radius.mm(),
            },
            Operation::Chamfer { size, .. } => Made::Chamfer {
                distance: size.distance.mm(),
            },
            Operation::Pad { .. } => Made::SketchFeature(SketchFeature::Pad),
            Operation::Pocket { .. } => Made::SketchFeature(SketchFeature::Pocket),
            Operation::Revolve { .. } => Made::SketchFeature(SketchFeature::Revolve),
            Operation::Groove { .. } => Made::SketchFeature(SketchFeature::Groove),
            Operation::Helix { .. } => Made::SketchFeature(SketchFeature::Helix),
            Operation::HelixCut { .. } => Made::SketchFeature(SketchFeature::HelixCut),
            Operation::Sweep { .. } => Made::SketchFeature(SketchFeature::Sweep),
            Operation::SweepCut { .. } => Made::SketchFeature(SketchFeature::SweepCut),
            Operation::LinearPattern { .. } => Made::Pattern(PatternFeature::Linear),
            Operation::PolarPattern { .. } => Made::Pattern(PatternFeature::Polar),
            Operation::Mirror { .. } => Made::Pattern(PatternFeature::Mirror),
            Operation::Shell {
                thickness,
                direction,
                join,
                ..
            } => Made::Shell {
                thickness: match direction {
                    ShellDirection::Inside => -thickness.mm(),
                    ShellDirection::Outside => thickness.mm(),
                },
                join,
            },
            Operation::Draft {
                angle, reversed, ..
            } => {
                let radians = angle.degrees().to_radians();
                Made::Draft {
                    angle: if reversed { -radians } else { radians },
                }
            }
            Operation::Hole { .. } => Made::Hole,
            Operation::Loft { .. } => Made::Loft { adds: true },
            Operation::LoftCut { .. } => Made::Loft { adds: false },
            Operation::Plane { .. } => Made::Plane,
        }
    }

    /// The primitive the kernel makes for this feature, at the origin, before it's moved to
    /// its [`position`](Self::position); `None` for any other feature.
    pub fn primitive(&self) -> Option<Primitive> {
        match self.made() {
            Made::Primitive(primitive) => Some(primitive),
            Made::Boolean(_)
            | Made::Fillet { .. }
            | Made::Chamfer { .. }
            | Made::Sketch
            | Made::SketchFeature(_)
            | Made::Pattern(_)
            | Made::Shell { .. }
            | Made::Draft { .. }
            | Made::Hole
            | Made::Loft { .. }
            | Made::Plane => None,
        }
    }

    /// Where a primitive sits; `None` for any other feature.
    pub fn position(&self) -> Option<&Position> {
        match self {
            Operation::Box { position, .. }
            | Operation::Cylinder { position, .. }
            | Operation::Sphere { position, .. }
            | Operation::Cone { position, .. }
            | Operation::Torus { position, .. } => Some(position),
            Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pad { .. }
            | Operation::Pocket { .. }
            | Operation::Revolve { .. }
            | Operation::Groove { .. }
            | Operation::Helix { .. }
            | Operation::HelixCut { .. }
            | Operation::Sweep { .. }
            | Operation::SweepCut { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Plane { .. } => None,
        }
    }

    /// The field a [`primitive`](Self::primitive)'s parameter is in the file: a box's `dx`
    /// is its `length`, a torus's `major_radius` its `radius1`.
    pub fn document_field(&self, parameter: &'static str) -> &'static str {
        match self {
            Operation::Box { .. } => match parameter {
                "dx" => "length",
                "dy" => "width",
                "dz" => "height",
                other => other,
            },
            Operation::Torus { .. } => match parameter {
                "major_radius" => "radius1",
                "minor_radius" => "radius2",
                other => other,
            },
            // The kernel's names are the file's.
            Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pad { .. }
            | Operation::Pocket { .. }
            | Operation::Revolve { .. }
            | Operation::Groove { .. }
            | Operation::Helix { .. }
            | Operation::HelixCut { .. }
            | Operation::Sweep { .. }
            | Operation::SweepCut { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Plane { .. } => parameter,
        }
    }

    /// The features this one consumes, by field: a boolean's `base` then `tool`, a fillet's,
    /// chamfer's, pocket's, groove's, helix cut's, sweep cut's, pattern's, mirror's, shell's,
    /// hole's, or loft cut's `base`, and a pad's, revolve's, loft's, helix's, or sweep's if it
    /// has one; none for a primitive or a sketch. (A sketch a feature sweeps or lofts is used,
    /// not consumed: [`sketches`](Self::sketches), and a sweep's path,
    /// [`path`](Self::path); nor is an original a pattern
    /// copies: [`copies`](Self::copies).)
    pub fn inputs(&self) -> Vec<(&'static str, &FeatureId)> {
        match self {
            Operation::Fuse { base, tool }
            | Operation::Cut { base, tool }
            | Operation::Common { base, tool } => vec![("base", base), ("tool", tool)],
            Operation::Fillet { base, .. }
            | Operation::Chamfer { base, .. }
            | Operation::Pocket { base, .. }
            | Operation::Groove { base, .. }
            | Operation::HelixCut { base, .. }
            | Operation::SweepCut { base, .. }
            | Operation::LinearPattern { base, .. }
            | Operation::PolarPattern { base, .. }
            | Operation::Mirror { base, .. }
            | Operation::Shell { base, .. }
            | Operation::Draft { base, .. }
            | Operation::Hole { base, .. }
            | Operation::LoftCut { base, .. } => {
                vec![("base", base)]
            }
            Operation::Pad { base, .. }
            | Operation::Revolve { base, .. }
            | Operation::Loft { base, .. }
            | Operation::Helix { base, .. }
            | Operation::Sweep { base, .. } => base.iter().map(|base| ("base", base)).collect(),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Sketch(_)
            | Operation::Plane { .. } => Vec::new(),
        }
    }

    /// Every feature this one uses: those it consumes ([`inputs`](Self::inputs)), then the
    /// sketch it sweeps ([`sketch`](Self::sketch)) or the sections it lofts, in order
    /// ([`sections`](Self::sections)), then a sweep's path ([`path`](Self::path)), then, for a
    /// sketch on a face, the face's
    /// own feature ([`FacePlane::owner`](super::FacePlane::owner)), whose edit moves the
    /// face and so the sketch, then the planes it names by ID ([`planes`](Self::planes)), then,
    /// for a plane, the features its names begin with, whose edits move it, then the
    /// originals a pattern copies, in the order held, whose edits move or change its copies.
    /// What an edit of one of them reaches.
    pub fn uses(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.uses_but_originals()
            .chain(self.originals().iter().cloned())
    }

    /// What [`uses`](Self::uses) gives but a pattern's originals: what it consumes, the sketch
    /// it sweeps or the sections it lofts, a sweep's path, a sketch's face's feature, the
    /// planes it names, and a plane's names' features.
    pub fn uses_but_originals(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let face = match self {
            Operation::Sketch(sketch) => sketch.plane.face().and_then(|face| face.owner()),
            _ => None,
        };
        // Each feature once, where its first name is: three corners of one pad are one input.
        // A set keeps it n log n, not quadratic: the reader takes any number of points.
        let mut named: Vec<FeatureId> = Vec::new();
        if let Operation::Plane { .. } = self {
            let mut seen = std::collections::BTreeSet::new();
            for feature in self
                .stored_names()
                .filter_map(|(_, name)| leading_feature(name))
            {
                if seen.insert(feature.clone()) {
                    named.push(feature);
                }
            }
        }
        self.inputs()
            .into_iter()
            .map(|(_, id)| id.clone())
            .chain(self.sketches().into_iter().map(|(_, id)| id.clone()))
            .chain(face)
            .chain(self.planes().into_iter().map(|(_, id)| id.clone()))
            .chain(named)
    }

    /// The plane features this one names by ID, each with its field's path: a sketch's
    /// `plane.feature`, a plane's `method.from`, a mirror's `plane`, or a draft's `neutral`
    /// (docs/ports/construction-planes.md, section 7.2). It uses them without consuming them,
    /// as a sketch feature uses its sketch.
    pub fn planes(&self) -> Vec<(&'static str, &FeatureId)> {
        match self {
            Operation::Sketch(sketch) => sketch
                .plane
                .feature()
                .map(|plane| ("plane.feature", &plane.feature))
                .into_iter()
                .collect(),
            Operation::Plane { method, .. } => method
                .from()
                .and_then(PlaneReference::feature)
                .map(|id| ("method.from", id))
                .into_iter()
                .collect(),
            Operation::Mirror { plane, .. } => plane
                .feature()
                .map(|id| ("plane", id))
                .into_iter()
                .collect(),
            Operation::Draft { neutral, .. } => neutral
                .feature()
                .map(|id| ("neutral", id))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Its `base`, if it has one: the solid it builds on, its chain's link (a boolean's
    /// tool isn't one).
    pub fn base(&self) -> Option<&FeatureId> {
        self.inputs()
            .into_iter()
            .find(|(field, _)| *field == "base")
            .map(|(_, id)| id)
    }

    /// What a pattern or mirror copies; none for another feature.
    pub fn copies(&self) -> Option<&Copies> {
        match self {
            Operation::LinearPattern { copies, .. }
            | Operation::PolarPattern { copies, .. }
            | Operation::Mirror { copies, .. } => Some(copies),
            _ => None,
        }
    }

    /// The originals a pattern or mirror copies (`copies.features`), in the order held; none
    /// for one that copies its whole base, or another feature.
    pub fn originals(&self) -> &[FeatureId] {
        self.copies().map_or(&[], Copies::features)
    }

    /// The instances a pattern leaves out (`skip`), in the order held; none for a mirror or
    /// another feature.
    pub fn skip(&self) -> &[Skipped] {
        match self {
            Operation::LinearPattern { skip, .. } | Operation::PolarPattern { skip, .. } => skip,
            _ => &[],
        }
    }

    /// Every element name this feature stores, with where it stores it, in the order its
    /// fields come: a fillet's or chamfer's `edges`, a sketch's face (`plane.face`), a
    /// shell's faces removed (`faces.N`), a linear
    /// pattern's directions that are names (`directions.N.along`), a polar pattern's `axis`,
    /// a mirror's `plane`, and a plane's `method.from` and `method.hinge`, where they're
    /// names, its `method.points.N`, and its `method.edge`. Every reader of the names a feature
    /// stores reads them here, so a name stored in a field added later can't be missed.
    pub fn stored_names(&self) -> impl Iterator<Item = (NameField, &ElementName)> {
        let mut found: Vec<(NameField, &ElementName)> = self
            .edges()
            .iter()
            .enumerate()
            .map(|(i, edge)| (NameField::Edge(i), edge))
            .collect();
        match self {
            Operation::Sketch(sketch) => {
                found.extend(
                    sketch
                        .plane
                        .face()
                        .map(|face| (NameField::Face, &face.face)),
                );
            }
            Operation::LinearPattern { directions, .. } => {
                found.extend(directions.iter().enumerate().filter_map(|(i, direction)| {
                    direction
                        .along
                        .name()
                        .map(|name| (NameField::Along(i), name))
                }));
            }
            Operation::PolarPattern { axis, .. } => {
                found.extend(axis.name().map(|name| (NameField::Axis, name)));
            }
            Operation::Mirror { plane, .. } => {
                found.extend(plane.name().map(|name| (NameField::Plane, name)));
            }
            Operation::Shell { faces, .. } => {
                found.extend(
                    faces
                        .iter()
                        .enumerate()
                        .map(|(i, face)| (NameField::Removed(i), face)),
                );
            }
            Operation::Draft { faces, neutral, .. } => {
                found.extend(
                    faces
                        .iter()
                        .enumerate()
                        .map(|(i, face)| (NameField::Drafted(i), face)),
                );
                found.extend(neutral.name().map(|name| (NameField::Neutral, name)));
            }
            Operation::Plane { method, .. } => match method {
                PlaneMethod::Offset { from, .. } => {
                    found.extend(from.name().map(|name| (NameField::From, name)));
                }
                PlaneMethod::Angle { from, hinge, .. } => {
                    found.extend(from.name().map(|name| (NameField::From, name)));
                    found.extend(hinge.name().map(|name| (NameField::Hinge, name)));
                }
                PlaneMethod::ThreePoints { points } => {
                    found.extend(
                        points
                            .iter()
                            .enumerate()
                            .map(|(i, point)| (NameField::Point(i), point)),
                    );
                }
                PlaneMethod::NormalToEdge { edge, .. } => {
                    found.push((NameField::SquareTo, edge));
                }
            },
            _ => {}
        }
        found.into_iter()
    }

    /// The elements a fillet or chamfer names, by name; none for another feature.
    pub fn edges(&self) -> &[ElementName] {
        match self {
            Operation::Fillet { edges, .. } | Operation::Chamfer { edges, .. } => edges,
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Pad { .. }
            | Operation::Pocket { .. }
            | Operation::Revolve { .. }
            | Operation::Groove { .. }
            | Operation::Helix { .. }
            | Operation::HelixCut { .. }
            | Operation::Sweep { .. }
            | Operation::SweepCut { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Plane { .. } => &[],
        }
    }

    /// The sketch whose curves a sweep or sweep cut follows (its `path`), used as its profile's
    /// sketch is, never consumed; none for another feature.
    pub fn path(&self) -> Option<&FeatureId> {
        match self {
            Operation::Sweep { path, .. } | Operation::SweepCut { path, .. } => Some(path),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pad { .. }
            | Operation::Pocket { .. }
            | Operation::Revolve { .. }
            | Operation::Groove { .. }
            | Operation::Helix { .. }
            | Operation::HelixCut { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Plane { .. } => None,
        }
    }

    /// The sketch a pad, pocket, revolve, groove, helix, or sweep sweeps (a sweep's profile),
    /// or whose points a hole drills; none for another feature.
    pub fn sketch(&self) -> Option<&FeatureId> {
        match self {
            Operation::Pad { sketch, .. }
            | Operation::Sweep { sketch, .. }
            | Operation::SweepCut { sketch, .. }
            | Operation::Pocket { sketch, .. }
            | Operation::Revolve { sketch, .. }
            | Operation::Groove { sketch, .. }
            | Operation::Helix { sketch, .. }
            | Operation::HelixCut { sketch, .. }
            | Operation::Hole { sketch, .. } => Some(sketch),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Plane { .. } => None,
        }
    }

    /// The sketches a loft or loft cut joins (`sections`), in its order; none for another
    /// feature.
    pub fn sections(&self) -> &[FeatureId] {
        match self {
            Operation::Loft { sections, .. } | Operation::LoftCut { sections, .. } => sections,
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pad { .. }
            | Operation::Pocket { .. }
            | Operation::Revolve { .. }
            | Operation::Groove { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Plane { .. }
            | Operation::Helix { .. }
            | Operation::HelixCut { .. }
            | Operation::Sweep { .. }
            | Operation::SweepCut { .. } => &[],
        }
    }

    /// Its `base`, for a feature that may be built with none (a pad, revolve, loft, or helix,
    /// which leave it out when they have none); `None` for a feature whose base is required, or
    /// that takes none.
    pub fn optional_base(&self) -> Option<&Option<FeatureId>> {
        match self {
            Operation::Pad { base, .. }
            | Operation::Revolve { base, .. }
            | Operation::Loft { base, .. }
            | Operation::Helix { base, .. }
            | Operation::Sweep { base, .. } => Some(base),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pocket { .. }
            | Operation::Groove { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::LoftCut { .. }
            | Operation::Plane { .. }
            | Operation::HelixCut { .. }
            | Operation::SweepCut { .. } => None,
        }
    }

    /// [`Operation::optional_base`], to be changed.
    pub fn optional_base_mut(&mut self) -> Option<&mut Option<FeatureId>> {
        match self {
            Operation::Pad { base, .. }
            | Operation::Revolve { base, .. }
            | Operation::Loft { base, .. }
            | Operation::Helix { base, .. }
            | Operation::Sweep { base, .. } => Some(base),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pocket { .. }
            | Operation::Groove { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::LoftCut { .. }
            | Operation::Plane { .. }
            | Operation::HelixCut { .. }
            | Operation::SweepCut { .. } => None,
        }
    }

    /// Every sketch the feature uses, each with its field: a sketch feature's or hole's
    /// `sketch`, a loft's `sections.N`, in its order, and a sweep's `path`.
    pub fn sketches(&self) -> Vec<(String, &FeatureId)> {
        self.sketch()
            .map(|sketch| ("sketch".to_owned(), sketch))
            .into_iter()
            .chain(
                self.sections()
                    .iter()
                    .enumerate()
                    .map(|(i, section)| (format!("sections.{i}"), section)),
            )
            .chain(self.path().map(|path| ("path".to_owned(), path)))
            .collect()
    }

    /// What a revolve, groove, helix, or helix cut turns about; none for another feature.
    pub fn axis(&self) -> Option<&Axis> {
        match self {
            Operation::Revolve { axis, .. }
            | Operation::Groove { axis, .. }
            | Operation::Helix { axis, .. }
            | Operation::HelixCut { axis, .. } => Some(axis),
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::Pad { .. }
            | Operation::Pocket { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Sweep { .. }
            | Operation::SweepCut { .. }
            | Operation::Plane { .. } => None,
        }
    }

    /// How far a pad, pocket, revolve, or groove goes; none for another feature (a hole's
    /// `extent` is a form of its own: [`HoleExtent`]).
    pub fn extent(&self) -> Option<Extent> {
        match *self {
            Operation::Pad { extent, .. } => Some(Extent::Pad(extent)),
            Operation::Pocket { extent, .. } => Some(Extent::Pocket(extent)),
            Operation::Revolve { extent, .. } | Operation::Groove { extent, .. } => {
                Some(Extent::Turn(extent))
            }
            Operation::Helix { extent, .. } | Operation::HelixCut { extent, .. } => {
                Some(Extent::Helix(extent))
            }
            Operation::Box { .. }
            | Operation::Cylinder { .. }
            | Operation::Sphere { .. }
            | Operation::Cone { .. }
            | Operation::Torus { .. }
            | Operation::Fuse { .. }
            | Operation::Cut { .. }
            | Operation::Common { .. }
            | Operation::Sketch(_)
            | Operation::Fillet { .. }
            | Operation::Chamfer { .. }
            | Operation::LinearPattern { .. }
            | Operation::PolarPattern { .. }
            | Operation::Mirror { .. }
            | Operation::Shell { .. }
            | Operation::Draft { .. }
            | Operation::Hole { .. }
            | Operation::Loft { .. }
            | Operation::LoftCut { .. }
            | Operation::Sweep { .. }
            | Operation::SweepCut { .. }
            | Operation::Plane { .. } => None,
        }
    }

    /// Whether the feature makes a solid: every type but a sketch and a plane.
    pub fn makes_solid(&self) -> bool {
        // As `made` says, so the two can't disagree.
        !matches!(self.made(), Made::Sketch | Made::Plane)
    }

    /// The `type` the file writes.
    pub fn type_name(&self) -> &'static str {
        match self {
            Operation::Box { .. } => "box",
            Operation::Cylinder { .. } => "cylinder",
            Operation::Sphere { .. } => "sphere",
            Operation::Cone { .. } => "cone",
            Operation::Torus { .. } => "torus",
            Operation::Fuse { .. } => "fuse",
            Operation::Cut { .. } => "cut",
            Operation::Common { .. } => "common",
            Operation::Sketch(_) => "sketch",
            Operation::Fillet { .. } => "fillet",
            Operation::Chamfer { .. } => "chamfer",
            Operation::Pad { .. } => "pad",
            Operation::Pocket { .. } => "pocket",
            Operation::Revolve { .. } => "revolve",
            Operation::Groove { .. } => "groove",
            Operation::LinearPattern { .. } => "linear_pattern",
            Operation::PolarPattern { .. } => "polar_pattern",
            Operation::Mirror { .. } => "mirror",
            Operation::Shell { .. } => "shell",
            Operation::Draft { .. } => "draft",
            Operation::Hole { .. } => "hole",
            Operation::Loft { .. } => "loft",
            Operation::LoftCut { .. } => "loft_cut",
            Operation::Plane { .. } => "plane",
            Operation::Helix { .. } => "helix",
            Operation::HelixCut { .. } => "helix_cut",
            Operation::Sweep { .. } => "sweep",
            Operation::SweepCut { .. } => "sweep_cut",
        }
    }
}

/// Every feature type, as the file writes it.
pub const FEATURE_TYPES: [&str; 28] = [
    "box",
    "cylinder",
    "sphere",
    "cone",
    "torus",
    "fuse",
    "cut",
    "common",
    "sketch",
    "fillet",
    "chamfer",
    "pad",
    "pocket",
    "revolve",
    "groove",
    "linear_pattern",
    "polar_pattern",
    "mirror",
    "shell",
    "draft",
    "hole",
    "loft",
    "loft_cut",
    "plane",
    "helix",
    "helix_cut",
    "sweep",
    "sweep_cut",
];

/// The feature a name begins with, its outermost maker (`k7f2qx3m` of `k7f2qx3m.box.Face6`),
/// as `Name::parse` reads it of every name that parses; none for text that begins with no ID
/// (which the gate refuses).
pub(crate) fn leading_feature(name: &ElementName) -> Option<FeatureId> {
    let text = name.as_str();
    let id = text.get(..ID_LENGTH)?;
    if text.as_bytes().get(ID_LENGTH) != Some(&b'.') {
        return None;
    }
    FeatureId::new(id)
}

#[cfg(test)]
mod feature_id_tests {
    use super::FeatureId;
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

    /// What `value` hashes to under one fixed hasher.
    fn hashed(value: &impl std::hash::Hash) -> u64 {
        BuildHasherDefault::<DefaultHasher>::default().hash_one(value)
    }

    #[test]
    fn an_id_hashes_compares_and_orders_as_its_text_does() {
        // Exactly as derived: an ID is its text, so it hashes as the text does (two
        // different IDs hash apart as their texts do), and compares and orders as it does.
        let (a, b) = ("a0000001", "b0000002");
        let (id_a, id_b) = (FeatureId(a.to_owned()), FeatureId(b.to_owned()));
        assert_eq!(hashed(&id_a), hashed(&a.to_owned()));
        assert_eq!(hashed(&id_b), hashed(&b.to_owned()));
        assert_ne!(hashed(&id_a), hashed(&id_b));
        assert_eq!(id_a.cmp(&id_b), a.cmp(b));
        assert_eq!(id_b.partial_cmp(&id_a), Some(b.cmp(a)));
        assert!(id_a == FeatureId(a.to_owned()) && id_a != id_b);
    }
}

#[cfg(test)]
mod element_name_tests {
    use super::{ElementName, FeatureId};
    use crate::naming::{Maker, Name, PrimitiveKind};
    use silico_protocol::ElementRef;

    #[test]
    fn a_name_is_written_as_silico_writes_it_and_a_number_as_freecad_does() {
        // A box's second face, named as the gate reads it back (knowing k7f2qx3m is a box).
        let makers = |_: &FeatureId| Some(Maker::Itself(PrimitiveKind::Box));
        let name = Name::parse("k7f2qx3m.box.Face2", &makers).unwrap();
        assert_eq!(ElementName::from(&name).as_str(), "k7f2qx3m.box.Face2");
        assert_eq!(ElementName::numbered(ElementRef::face(3)).as_str(), "Face3");
        // A client's cursor text is kept as sent, empty too; a document's name never is.
        assert_eq!(ElementName::as_sent("").as_str(), "");
        assert_eq!(ElementName::new(""), None);
        assert_eq!(
            ElementName::new("Face3"),
            Some(ElementName::numbered(ElementRef::face(3)))
        );
    }
}
