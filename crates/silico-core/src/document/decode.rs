//! A document from the reader's tree: every key known, every value of its type, every
//! number exact. A refusal is an `invalid_input` error naming the feature (its ID, or its
//! place in `features` when the ID itself is at fault), the field (`parameter`, dotted:
//! `position.2`), and where in the text.

use std::fmt;

use super::fingerprint::{Fingerprint, MEASURE_DECIMALS, Measure};
use super::hole::{DepthTo, DrillPoint, HoleExtent, HoleHead};
use super::json::{At, Member, Node, SHOWN_CHARS, SyntaxError, Value, shown};
use super::material::{self, Material, MaterialId, MaterialKeys, NumberRule, TextRule};
use super::model::{
    Axis, ChamferSize, Document, ElementName, Extent, FEATURE_TYPES, Feature, FeatureId,
    FeatureVersion, FormatVersion, HelixExtent, HelixHand, Name, NamingScheme, Operation,
    PadExtent, PocketExtent, Position, ShellDirection, ShellJoin, SketchFeature, SweepOrientation,
    TurnExtent, Units,
};
use super::parameter::{
    Decimal, DecimalError, Parameter, ParameterKeys, ParameterKind, ParameterValue,
};
use super::pattern::{
    Copies, LinearDirection, LinearDistribution, MOST_INSTANCES, OriginAxis, OriginOrName,
    PolarDistribution, Skipped, origin_plane,
};
use super::plane::{PlaneMethod, PlaneReference};
use super::quantity::{
    ANGLE_DECIMALS, Angle, Density, Expansion, LENGTH_DECIMALS, Length, NumberError,
    PROPORTION_DECIMALS, Proportion, Stress,
};
use super::sketch::{
    AxisToken, CONSTRAINT_TYPES, Coordinate, Direction, ElementId, ElementKind, FacePlane,
    FeaturePlane, Form, LineSide, MemberPaths, Plane, Reference, Sketch, SketchArc, SketchCircle,
    SketchConstraint, SketchLine, SketchPoint, TangentSide, member_id,
};
use crate::expr::{Field, too_long_plain, too_many_digits};
use crate::naming::{NAMING_SCHEME_NUMBER, NAMING_SCHEMES_READ, UNRECORDED_NAMING_SCHEME};
use crate::{Error, ErrorCode};

/// The reader's tree of `bytes`, or why they aren't a document's JSON.
pub fn tree(bytes: &[u8]) -> Result<Node, Error> {
    super::json::read(bytes).map_err(syntax)
}

/// The document the reader's tree `root` holds, or why it doesn't hold one: what a
/// document's text is read as, once the reader has its tree ([`tree`]), so an edit of the
/// tree is read exactly as a file is.
pub fn decode_node(root: Node) -> Result<Document, Error> {
    let mut top = Fields::of(root, None, None, "the document")?;
    let silico = top.take("silico")?;
    let version = whole_number(&silico, None, "silico", FormatVersion::NUMBER)?;
    if version != FormatVersion::NUMBER.to_string() {
        return Err(refuse(
            None,
            "silico",
            silico.at,
            format!(
                "the document is format version {}, which this Silico doesn't read",
                shown_number(&version)
            ),
            format!(
                "this Silico reads format version {}: open it in the Silico that wrote it",
                FormatVersion::NUMBER
            ),
        ));
    }
    units(top.take("units")?)?;
    let naming = naming(top.optional("naming"), top.at)?;
    let parameters = top.optional("parameters");
    let materials = top.optional("materials");
    let material = top.optional("material");
    let features = top.take("features")?;
    let Value::Array(items) = features.value else {
        return Err(wrong_kind(
            None,
            "features",
            &features,
            "an array of features",
        ));
    };
    top.finish()?;
    // Absent, there are none (section 3.1: an empty block is left out).
    let parameters = match parameters {
        Some(node) => self::parameters(node)?,
        None => Vec::new(),
    };
    // The same of the materials (docs/design/quantities-and-materials.md, section 3.1).
    let materials = match materials {
        Some(node) => self::materials(node)?,
        None => Vec::new(),
    };
    let material = match material {
        Some(node) => Some(material_reference(node, None)?),
        None => None,
    };
    let features = items
        .into_iter()
        .enumerate()
        .map(|(index, node)| feature(index, node))
        .collect::<Result<_, _>>()?;
    Ok(Document {
        silico: FormatVersion,
        units: Units,
        naming,
        parameters,
        materials,
        material,
        features,
    })
}

/// The document's parameters (docs/design/m7.0-parameters.md, section 3.1), each named in
/// its refusals' paths by its key ([`ParameterKeys`]): `parameters.width.value`, or
/// `parameters.3.value` for one whose name is malformed or an earlier one's.
fn parameters(node: Node) -> Result<Vec<Parameter>, Error> {
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(
            None,
            "parameters",
            &node,
            "an array of parameters",
        ));
    };
    let mut keys = ParameterKeys::default();
    items
        .into_iter()
        .enumerate()
        .map(|(index, node)| parameter(index, node, &mut keys))
        .collect()
}

/// The parameter at `index`: its name first, which names the rest in their paths.
fn parameter(index: usize, node: Node, keys: &mut ParameterKeys) -> Result<Parameter, Error> {
    let placed = format!("parameters.{index}");
    let mut fields =
        Fields::of(node, None, Some(&placed), &format!("parameter {index}"))?.under(&placed);
    // A name that isn't a string, or none, can't be the path: the index is.
    let name = string(fields.take("name")?, None, &fields.name("name"))?;
    let key = keys.key(index, &name);
    if key != index.to_string() {
        fields = named_parameter(fields, &key);
    }
    parameter_fields(fields, name)
}

/// The parameter `node` holds, one to add to a document (`add_parameter`'s `parameter`): its
/// name first, refused at `parameter.name` where it has none, or as `judge` refuses it there;
/// then its other fields, named in their refusals' paths by it, as a document's are. A `note`
/// given as `null` is one left out.
pub(crate) fn new_parameter(
    node: Node,
    judge: impl FnOnce(&str) -> Result<(), Error>,
) -> Result<Parameter, Error> {
    let mut fields = Fields::of(node, None, Some("parameter"), "the parameter")?.under("parameter");
    let name = string(fields.take("name")?, None, &fields.name("name"))?;
    judge(&name)?;
    fields
        .members
        .retain(|member| !(member.key == "note" && member.value.value == Value::Null));
    parameter_fields(named_parameter(fields, &name), name)
}

/// `fields`, a parameter's, named in their refusals by `key`, its key in their paths.
fn named_parameter(mut fields: Fields, key: &str) -> Fields {
    fields.what = format!("parameter {key}");
    fields.under(&format!("parameters.{key}"))
}

/// The parameter named `name`, its other fields read from `fields`.
fn parameter_fields(mut fields: Fields, name: String) -> Result<Parameter, Error> {
    let kind = word(
        &mut fields,
        "kind",
        &ParameterKind::ALL.map(|kind| (kind.as_str(), kind)),
    )?;
    let value = parameter_value(fields.take("value")?, kind, &fields.name("value"))?;
    let note = match fields.optional("note") {
        Some(node) => Some(string(node, None, &fields.name("note"))?),
        None => None,
    };
    fields.finish()?;
    Ok(Parameter {
        name,
        kind,
        value,
        note,
    })
}

/// A parameter's value at `path`, of `kind`: a number spelled as the kind is, or an
/// expression, a string starting with `=` (section 3.1); any other string refused in the
/// kind's words (section 4.1), and a `number` past a literal's bounds in a literal's
/// (section 4.2).
pub(crate) fn parameter_value(
    node: Node,
    kind: ParameterKind,
    path: &str,
) -> Result<ParameterValue, Error> {
    let (what, such) = match kind {
        ParameterKind::Length => (
            "a length in millimetres",
            "a number, such as 10.5, or an expression starting with =, such as \"=width / 2\"",
        ),
        ParameterKind::Angle => (
            "an angle in degrees",
            "a number, such as 45, or an expression starting with =, such as \"=360 deg / n\"",
        ),
        ParameterKind::Number => (
            "a number",
            "a number, such as 2.5, or an expression starting with =, such as \"=n * 2\"",
        ),
    };
    let text = match &node.value {
        Value::String(text) if text.starts_with('=') => {
            return Ok(ParameterValue::expression(text));
        }
        Value::String(_) => {
            return Err(refuse(
                None,
                path,
                node.at,
                format!("{path} is a string, not {what} or an expression"),
                format!("write {such}"),
            ));
        }
        Value::Number(text) => text,
        _ => {
            return Err(wrong_kind(
                None,
                path,
                &node,
                &format!("{what} or an expression"),
            ));
        }
    };
    match kind {
        ParameterKind::Length => length_value(&node, None, path).map(ParameterValue::Length),
        ParameterKind::Angle => angle_value(&node, None, path).map(ParameterValue::Angle),
        ParameterKind::Number => Decimal::parse(text)
            .map(ParameterValue::Number)
            .map_err(|e| {
                let number = shown_number(text);
                let bounded = |message: String| {
                    Error::new(
                        ErrorCode::InvalidInput,
                        format!("{message}{}", place(node.at)),
                    )
                    .with_parameter(path)
                };
                match e {
                    DecimalError::Digits => bounded(too_many_digits(path, &number)),
                    DecimalError::Plain => bounded(too_long_plain(path, &number)),
                    DecimalError::NegativeZero => refuse(
                        None,
                        path,
                        node.at,
                        format!("{path} {number} {}", NumberError::NegativeZero),
                        "write 0",
                    ),
                    DecimalError::Malformed => refuse(
                        None,
                        path,
                        node.at,
                        format!("{path} {number} {}", NumberError::Malformed),
                        "write a number, such as 2.5",
                    ),
                }
            }),
    }
}

/// The document's materials (docs/design/quantities-and-materials.md, section 3), each named
/// in its refusals' paths by its key ([`MaterialKeys`]): `materials.s355j216.density`, or
/// `materials.3.density` for one whose ID an earlier one has.
fn materials(node: Node) -> Result<Vec<Material>, Error> {
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(
            None,
            "materials",
            &node,
            "an array of materials",
        ));
    };
    let mut keys = MaterialKeys::default();
    items
        .into_iter()
        .enumerate()
        .map(|(index, node)| material(index, node, &mut keys))
        .collect()
}

/// The material at `index`: its ID first, which names the rest in their paths. Whether each
/// value is in its range, and each text as long as it may be, is the gate's to say, but for
/// a number no quantity holds, refused here in its range's words.
fn material(index: usize, node: Node, keys: &mut MaterialKeys) -> Result<Material, Error> {
    let placed = format!("materials.{index}");
    let mut fields =
        Fields::of(node, None, Some(&placed), &format!("material {index}"))?.under(&placed);
    let id = material_id(
        fields.take("id")?,
        None,
        &fields.name("id"),
        format!("an ID is {ID_FORM}"),
    )?;
    let key = keys.key(index, &id);
    fields.what = format!("material {key}");
    let mut fields = fields.under(&format!("materials.{key}"));
    let name = string(fields.take("name")?, None, &fields.name("name"))?;
    let read = Material {
        id,
        name,
        density: material_number(&mut fields, &material::DENSITY, Density::parse)?,
        elastic_modulus: material_number(&mut fields, &material::ELASTIC_MODULUS, Stress::parse)?,
        poisson_ratio: material_number(&mut fields, &material::POISSON_RATIO, Proportion::parse)?,
        thermal_expansion: material_number(
            &mut fields,
            &material::THERMAL_EXPANSION,
            Expansion::parse,
        )?,
        yield_strength: material_number(&mut fields, &material::YIELD_STRENGTH, Stress::parse)?,
        tensile_strength: material_number(&mut fields, &material::TENSILE_STRENGTH, Stress::parse)?,
        shear_strength: material_number(&mut fields, &material::SHEAR_STRENGTH, Stress::parse)?,
        source: material_text(&mut fields, &material::SOURCE)?,
        library: material_text(&mut fields, &material::LIBRARY)?,
        note: material_text(&mut fields, &material::NOTE)?,
    };
    fields.finish()?;
    Ok(read)
}

/// The material ID `node` holds; refused as `parameter`, with `advice`, if its text isn't
/// one.
fn material_id(
    node: Node,
    feature: Option<&str>,
    parameter: &str,
    advice: String,
) -> Result<MaterialId, Error> {
    let at = node.at;
    let text = string(node, feature, parameter)?;
    MaterialId::new(&text).ok_or_else(|| {
        refuse(
            feature,
            parameter,
            at,
            format!("{parameter} {} isn't a material ID", shown(&text)),
            advice,
        )
    })
}

/// A `material`: the ID of one of the document's materials, the part's or, for `feature`,
/// the body's it starts. Whether a material has it is the gate's to say.
fn material_reference(node: Node, feature: Option<&str>) -> Result<MaterialId, Error> {
    material_id(
        node,
        feature,
        "material",
        format!("write the ID of one of the document's materials, not its name: {ID_FORM}"),
    )
}

/// A material's number, if it has it: read by `parse`, its quantity's own. A string, an
/// expression, and a number the quantity doesn't hold are refused in `rule`'s words
/// (docs/design/quantities-and-materials.md, section 5); one it holds, but out of `rule`'s
/// range, is the gate's to refuse, in the same words.
fn material_number<T>(
    fields: &mut Fields,
    rule: &NumberRule,
    parse: impl Fn(&str) -> Result<T, NumberError>,
) -> Result<Option<T>, Error> {
    let Some(node) = fields.optional(rule.key) else {
        return Ok(None);
    };
    let path = fields.name(rule.key);
    let such = || format!("write a number, such as {}", rule.example);
    let refused = |message: String, suggestion: String| {
        Err(refuse(None, &path, node.at, message, suggestion))
    };
    let text = match &node.value {
        Value::Number(text) => text,
        Value::String(text) if text.starts_with('=') => {
            return refused(
                format!(
                    "{path} takes no expression: a material's values are facts, written as numbers"
                ),
                such(),
            );
        }
        Value::String(_) => {
            return refused(format!("{path} is a string, not {}", rule.what), such());
        }
        _ => return Err(wrong_kind(None, &path, &node, rule.what)),
    };
    let number = shown_number(text);
    match parse(text) {
        Ok(value) => Ok(Some(value)),
        // Past what the quantity holds, or a zero where none is allowed, however it's
        // written: out of range, said as the gate says it.
        Err(e)
            if e == NumberError::OutOfRange
                || (e == NumberError::NegativeZero && rule.least > 0) =>
        {
            let (message, suggestion) = rule.out_of_range(&path, &number);
            refused(message, suggestion.to_owned())
        }
        Err(e) => {
            let suggestion = match &e {
                NumberError::TooPrecise { decimals } => format!("round it to {decimals} decimals"),
                NumberError::NegativeZero => "write 0".to_owned(),
                NumberError::OutOfRange | NumberError::Malformed => such(),
            };
            refused(format!("{path} {number} {e}"), suggestion)
        }
    }
}

/// A material's text, if it has it. How long it is, is the gate's to say.
fn material_text(fields: &mut Fields, rule: &TextRule) -> Result<Option<String>, Error> {
    match fields.optional(rule.key) {
        Some(node) => string(node, None, &fields.name(rule.key)).map(Some),
        None => Ok(None),
    }
}

/// The reader's refusal, as an error.
fn syntax(e: SyntaxError) -> Error {
    if e.cause == super::json::Cause::Size {
        return Error::new(
            ErrorCode::InvalidInput,
            format!("the document is too large for Silico to read: {}", e.message),
        )
        .with_suggestion(format!(
            "make it smaller: Silico reads at most {} bytes, and a document's values take at most about {} bytes to hold",
            super::json::MAX_INPUT_LEN,
            super::json::MAX_TREE_BYTES
        ));
    }
    Error::new(
        ErrorCode::InvalidInput,
        format!("the document isn't valid JSON: {}, at {}", e.message, e.at),
    )
    .with_suggestion("fix the text there: a document is strict JSON (RFC 8259)")
}

/// Where `at` is, as a message ends with it: `, at line 1, column 5`; nothing for a value
/// no one wrote ([`At::UNPLACED`]: an edit's), which its path alone names.
fn place(at: At) -> String {
    if at == At::UNPLACED {
        String::new()
    } else {
        format!(", at {at}")
    }
}

/// An `invalid_input` error about `parameter` of `feature` (none for the document's own
/// fields), at `at`.
fn refuse(
    feature: Option<&str>,
    parameter: &str,
    at: At,
    message: impl fmt::Display,
    suggestion: impl Into<String>,
) -> Error {
    let error = Error::new(ErrorCode::InvalidInput, format!("{message}{}", place(at)))
        .with_parameter(parameter)
        .with_suggestion(suggestion);
    match feature {
        Some(feature) => error.with_feature(feature),
        None => error,
    }
}

/// What `parameter` was, and what it should have been.
fn wrong_kind(feature: Option<&str>, parameter: &str, node: &Node, want: &str) -> Error {
    refuse(
        feature,
        parameter,
        node.at,
        format!("{parameter} is {}, not {want}", node.value.kind()),
        format!("write {parameter} as {want}"),
    )
}

/// An object's members, taken one by one; what's left is unknown.
struct Fields {
    members: Vec<Member>,
    feature: Option<String>,
    /// Where the object starts, for a missing key.
    at: At,
    /// What the object is, for messages (`the document`, `units`, `feature k7f2qx3m`).
    what: String,
    /// The dotted name of the object's field, before its members' (`units.`).
    prefix: String,
}

impl Fields {
    /// The members of `node`, an object: `what` it is for messages, and its field
    /// (`parameter`), if it's one.
    fn of(
        node: Node,
        feature: Option<&str>,
        parameter: Option<&str>,
        what: &str,
    ) -> Result<Self, Error> {
        let Value::Object(members) = node.value else {
            let error = Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{what} is {}, not an object{}",
                    node.value.kind(),
                    place(node.at)
                ),
            )
            .with_suggestion(format!("write {what} as an object"));
            let error = match parameter {
                Some(parameter) => error.with_parameter(parameter),
                None => error,
            };
            return Err(match feature {
                Some(feature) => error.with_feature(feature),
                None => error,
            });
        };
        Ok(Fields {
            members,
            feature: feature.map(str::to_owned),
            at: node.at,
            what: what.to_owned(),
            prefix: String::new(),
        })
    }

    fn under(mut self, prefix: &str) -> Self {
        self.prefix = format!("{prefix}.");
        self
    }

    fn feature(&self) -> Option<&str> {
        self.feature.as_deref()
    }

    fn name(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    /// The member `key`, which must be there.
    fn take(&mut self, key: &str) -> Result<Node, Error> {
        self.optional(key).ok_or_else(|| {
            refuse(
                self.feature(),
                &self.name(key),
                self.at,
                format!("{} has no {key}", self.what),
                format!("add {key} to {}", self.what),
            )
        })
    }

    /// The value of the member `key`, if it's there, left to be taken.
    fn peek(&self, key: &str) -> Option<&Value> {
        self.members
            .iter()
            .find(|m| m.key == key)
            .map(|m| &m.value.value)
    }

    /// The member `key`, if it's there.
    fn optional(&mut self, key: &str) -> Option<Node> {
        let index = self.members.iter().position(|m| m.key == key)?;
        Some(self.members.remove(index).value)
    }

    /// Refuses any member not taken: the first, as written. The key is quoted, and cut
    /// short if it's long, wherever the error shows it.
    fn finish(self) -> Result<(), Error> {
        match self.members.first() {
            None => Ok(()),
            Some(extra) => {
                let key = shown(&extra.key);
                Err(refuse(
                    self.feature(),
                    &self.name(&field_name(&extra.key)),
                    extra.at,
                    format!("{} has a key it can't have: {key}", self.what),
                    format!("remove {key} (or check its spelling)"),
                ))
            }
        }
    }
}

/// An unknown key as `parameter` names it: as written if it's a plain name (letters,
/// digits, and `_`, at most [`SHOWN_CHARS`]), quoted as messages show it otherwise.
pub(crate) fn field_name(key: &str) -> String {
    let plain = !key.is_empty()
        && key.len() <= SHOWN_CHARS
        && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if plain { key.to_owned() } else { shown(key) }
}

/// A non-negative whole number's digits, as `silico`, `naming`, `v`, and a fingerprint's
/// counts are written: compared as text, so no number is too large to say which it is. A
/// refusal suggests `example`, a value the field takes.
fn whole_number(
    node: &Node,
    feature: Option<&str>,
    parameter: &str,
    example: u32,
) -> Result<String, Error> {
    let Value::Number(text) = &node.value else {
        return Err(wrong_kind(feature, parameter, node, "a whole number"));
    };
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(text.clone());
    }
    Err(refuse(
        feature,
        parameter,
        node.at,
        format!("{parameter} is {}, not a whole number", shown_number(text)),
        format!("write {parameter} as a whole number, such as {example}"),
    ))
}

/// A number's text as an error shows it, cut short if it's long. (The reader has checked
/// its characters: digits, `-`, `.`, `e`, `+`.)
pub(crate) fn shown_number(text: &str) -> String {
    match text.get(..SHOWN_CHARS) {
        Some(start) if start.len() < text.len() => format!("{start}…"),
        _ => text.to_owned(),
    }
}

pub(crate) fn string(node: Node, feature: Option<&str>, parameter: &str) -> Result<String, Error> {
    str_value(&node, feature, parameter).map(str::to_owned)
}

/// The text `node` holds, if it's a string; refused as `parameter` otherwise.
fn str_value<'a>(node: &'a Node, feature: Option<&str>, parameter: &str) -> Result<&'a str, Error> {
    node.value
        .as_str()
        .ok_or_else(|| wrong_kind(feature, parameter, node, "a string"))
}

fn units(node: Node) -> Result<(), Error> {
    let mut fields = Fields::of(node, None, Some("units"), "units")?.under("units");
    for (key, want) in [("length", Units::LENGTH), ("resolution", Units::RESOLUTION)] {
        let value = fields.take(key)?;
        let at = value.at;
        let name = format!("units.{key}");
        let got = string(value, None, &name)?;
        if got != want {
            return Err(refuse(
                None,
                &name,
                at,
                format!(
                    "the document's {key} is {}, which format version {} doesn't read",
                    shown(&got),
                    FormatVersion::NUMBER
                ),
                format!(
                    "version {} reads only {{\"length\": \"{}\", \"resolution\": \"{}\"}}",
                    FormatVersion::NUMBER,
                    Units::LENGTH,
                    Units::RESOLUTION
                ),
            ));
        }
    }
    fields.finish()
}

/// The naming scheme the document's names were written under (`naming`, M4.0): read as
/// `silico` is, so it's a whole number, and refused, naming it, unless it's one whose names
/// this Silico reads as they are ([`NAMING_SCHEMES_READ`]: every scheme from 5 to its own,
/// each a strict superset of the one before, N10 to N15): so no name is read under a scheme
/// that names otherwise than the one it was written under. A document without it was saved
/// before the header recorded it, so its names are [`UNRECORDED_NAMING_SCHEME`]'s
/// (`document_at`, where the document starts, is where a refusal of that scheme points).
/// Either is written back as this Silico's scheme.
fn naming(node: Option<Node>, document_at: At) -> Result<NamingScheme, Error> {
    let (scheme, at) = match &node {
        Some(node) => (
            whole_number(node, None, "naming", NAMING_SCHEME_NUMBER)?,
            node.at,
        ),
        None => (UNRECORDED_NAMING_SCHEME.to_string(), document_at),
    };
    if NAMING_SCHEMES_READ
        .iter()
        .any(|read| scheme == read.to_string())
    {
        return Ok(NamingScheme);
    }
    let said = if node.is_some() {
        "the document's names were written under"
    } else {
        "the document records no naming scheme, so its names are read as written under"
    };
    Err(refuse(
        None,
        "naming",
        at,
        format!(
            "{said} naming scheme {}, which this Silico doesn't read",
            shown_number(&scheme)
        ),
        format!(
            "this Silico reads naming schemes {}: open it in the Silico that wrote it",
            schemes_read()
        ),
    ))
}

/// The schemes this Silico reads, as a message lists them: `5, 6, 7, 8, 9, 10, and 11`.
fn schemes_read() -> String {
    let words: Vec<String> = NAMING_SCHEMES_READ.iter().map(u32::to_string).collect();
    crate::error::listed(&words)
}

/// How an ID is spelled, as its refusals say it: `ID_LENGTH` characters of `ID_ALPHABET`.
const ID_FORM: &str = "8 characters of digits and lower-case letters but i, l, o, and u";

fn id(node: Node, feature: Option<&str>, parameter: &str) -> Result<FeatureId, Error> {
    let at = node.at;
    let text = string(node, feature, parameter)?;
    FeatureId::new(&text).ok_or_else(|| {
        refuse(
            feature,
            parameter,
            at,
            format!("{parameter} {} isn't a feature ID", shown(&text)),
            format!("an ID is {ID_FORM}"),
        )
    })
}

/// The feature `node` holds, at `index` in the timeline (which names it until its ID is
/// read), as a document's features are read.
pub fn feature(index: usize, node: Node) -> Result<Feature, Error> {
    let place = format!("features[{index}]");
    let mut fields = Fields::of(node, Some(&place), None, &place)?;
    let id = id(fields.take("id")?, Some(&place), "id")?;
    // From here on, the feature is named by its ID.
    let label = id.to_string();
    fields.feature = Some(label.clone());
    fields.what = format!("feature {label}");
    let feature = Some(label.as_str());
    let type_node = fields.take("type")?;
    let type_at = type_node.at;
    let type_name = string(type_node, feature, "type")?;
    let version_node = fields.take("v")?;
    let version = whole_number(&version_node, feature, "v", 1)?;
    if !FEATURE_TYPES.contains(&type_name.as_str()) {
        return Err(refuse(
            feature,
            "type",
            type_at,
            format!("{} isn't a feature type", shown(&type_name)),
            format!("the types are {}", FEATURE_TYPES.join(", ")),
        ));
    }
    if version != FeatureVersion::NUMBER.to_string() {
        return Err(refuse(
            feature,
            "v",
            version_node.at,
            format!(
                "this Silico has no {type_name} of version {}",
                shown_number(&version)
            ),
            format!(
                "this Silico reads {type_name} version {}",
                FeatureVersion::NUMBER
            ),
        ));
    }
    let name_node = fields.take("name")?;
    let name_at = name_node.at;
    let name = Name::new(string(name_node, feature, "name")?).ok_or_else(|| {
        refuse(
            feature,
            "name",
            name_at,
            "name is empty",
            "give the feature a name",
        )
    })?;
    let suppressed = suppressed(&mut fields)?;
    // Each expression in a field that takes one, kept beside the feature, its field read as
    // 0 until the gate works it out (docs/design/m7.0-parameters.md, sections 3.2, 5.1).
    let expressions = super::field::mark(&type_name, &mut fields.members);
    let operation = operation(&type_name, &mut fields)?;
    // On any type: whether a feature may have one is the gate's to say.
    let material = match fields.optional("material") {
        Some(node) => Some(material_reference(node, fields.feature())?),
        None => None,
    };
    let note = match fields.optional("note") {
        Some(node) => Some(string(node, fields.feature(), "note")?),
        None => None,
    };
    let fingerprint = match fields.optional("fingerprint") {
        Some(node) => Some(fingerprint(node, fields.feature())?),
        None => None,
    };
    fields.finish()?;
    Ok(Feature {
        id,
        operation,
        version: FeatureVersion,
        name,
        suppressed,
        material,
        note,
        fingerprint,
        expressions,
    })
}

/// Whether the feature is suppressed: `true` if it says so, and false if it leaves
/// `suppressed` out. `false` is refused, naming the field, so a document has one spelling
/// (decision 4, as M2.1's D6 writes optional fields omitted, never as their absent value).
fn suppressed(fields: &mut Fields) -> Result<bool, Error> {
    let Some(node) = fields.optional("suppressed") else {
        return Ok(false);
    };
    match node.value {
        Value::Bool(true) => Ok(true),
        Value::Bool(false) => Err(refuse(
            fields.feature(),
            "suppressed",
            node.at,
            "suppressed is false: a feature that isn't suppressed leaves suppressed out",
            "remove suppressed; write it only as true",
        )),
        _ => Err(wrong_kind(fields.feature(), "suppressed", &node, "true")),
    }
}

fn fingerprint(node: Node, feature: Option<&str>) -> Result<Fingerprint, Error> {
    let mut fields =
        Fields::of(node, feature, Some("fingerprint"), "fingerprint")?.under("fingerprint");
    let volume = measure(&mut fields, "volume")?;
    let area = measure(&mut fields, "area")?;
    let center = match fields.optional("center") {
        Some(node) => Some(lengths(&node, fields.feature(), "center", CENTER)?),
        None => None,
    };
    let bbox = match fields.optional("bbox") {
        Some(node) => Some(lengths(&node, fields.feature(), "bbox", BBOX)?),
        None => None,
    };
    let faces = count(&mut fields, "faces")?;
    let edges = count(&mut fields, "edges")?;
    let vertices = count(&mut fields, "vertices")?;
    fields.finish()?;
    Ok(Fingerprint {
        volume,
        area,
        center,
        bbox,
        faces,
        edges,
        vertices,
    })
}

fn measure(fields: &mut Fields, key: &str) -> Result<Measure, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let feature = fields.feature();
    no_expression(feature, &name, &node, MEASURED)?;
    let Value::Number(text) = &node.value else {
        return Err(wrong_kind(feature, &name, &node, "a number"));
    };
    Measure::parse(text).map_err(|e| {
        number_refused(
            feature,
            &name,
            &node,
            text,
            &e,
            &Refused {
                precise: String::new(),
                range: format!(
                    "a fingerprint's {key} is at most {} either way",
                    Measure::from_millionths(i128::MAX)
                ),
                decimals: MEASURE_DECIMALS,
            },
        )
    })
}

fn count(fields: &mut Fields, key: &str) -> Result<u32, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let feature = fields.feature();
    no_expression(feature, &name, &node, MEASURED)?;
    let digits = whole_number(&node, feature, &name, 1)?;
    digits.parse::<u32>().map_err(|_| {
        refuse(
            feature,
            &name,
            node.at,
            format!("{name} {} is too large", shown_number(&digits)),
            format!("a fingerprint's {key} is at most {}", u32::MAX),
        )
    })
}

/// A fingerprint's centre: what it holds and how to write it.
const CENTER: &str = "an array of three lengths, [x, y, z]";
/// A fingerprint's box.
const BBOX: &str = "an array of six lengths, [x, y, z, x, y, z]";

/// A fingerprint's centre or box: `N` lengths, each named `fingerprint.<key>.<i>` in its
/// errors.
fn lengths<const N: usize>(
    node: &Node,
    feature: Option<&str>,
    key: &str,
    want: &str,
) -> Result<[Length; N], Error> {
    let name = format!("fingerprint.{key}");
    let Value::Array(items) = &node.value else {
        return Err(wrong_kind(feature, &name, node, want));
    };
    if items.len() != N {
        return Err(refuse(
            feature,
            &name,
            node.at,
            format!("{name} has {} values, not {N}", items.len()),
            format!("write {name} as {want}"),
        ));
    }
    let mut lengths = [Length::default(); N];
    for (i, (length, item)) in lengths.iter_mut().zip(items).enumerate() {
        let path = format!("{name}.{i}");
        no_expression(feature, &path, item, MEASURED)?;
        *length = length_value(item, feature, &path)?;
    }
    Ok(lengths)
}

fn operation(type_name: &str, fields: &mut Fields) -> Result<Operation, Error> {
    Ok(match type_name {
        "box" => Operation::Box {
            position: position(fields)?,
            length: length(fields, "length")?,
            width: length(fields, "width")?,
            height: length(fields, "height")?,
        },
        "cylinder" => Operation::Cylinder {
            position: position(fields)?,
            radius: length(fields, "radius")?,
            height: length(fields, "height")?,
        },
        "sphere" => Operation::Sphere {
            position: position(fields)?,
            radius: length(fields, "radius")?,
        },
        "cone" => Operation::Cone {
            position: position(fields)?,
            radius1: length(fields, "radius1")?,
            radius2: length(fields, "radius2")?,
            height: length(fields, "height")?,
        },
        "torus" => Operation::Torus {
            position: position(fields)?,
            radius1: length(fields, "radius1")?,
            radius2: length(fields, "radius2")?,
        },
        "fuse" => Operation::Fuse {
            base: reference(fields, "base")?,
            tool: reference(fields, "tool")?,
        },
        "cut" => Operation::Cut {
            base: reference(fields, "base")?,
            tool: reference(fields, "tool")?,
        },
        "common" => Operation::Common {
            base: reference(fields, "base")?,
            tool: reference(fields, "tool")?,
        },
        "sketch" => Operation::Sketch(sketch(fields)?),
        "fillet" => Operation::Fillet {
            base: reference(fields, "base")?,
            edges: element_names(fields, "edges")?,
            radius: length(fields, "radius")?,
        },
        "chamfer" => Operation::Chamfer {
            base: reference(fields, "base")?,
            edges: element_names(fields, "edges")?,
            size: chamfer_size(fields)?,
        },
        "pad" => Operation::Pad {
            base: optional_reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            extent: pad_extent(fields)?,
        },
        "pocket" => Operation::Pocket {
            base: reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            extent: pocket_extent(fields)?,
        },
        "revolve" => Operation::Revolve {
            base: optional_reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            axis: axis(fields, SketchFeature::Revolve)?,
            extent: turn_extent(fields, SketchFeature::Revolve)?,
        },
        "groove" => Operation::Groove {
            base: reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            axis: axis(fields, SketchFeature::Groove)?,
            extent: turn_extent(fields, SketchFeature::Groove)?,
        },
        "linear_pattern" => Operation::LinearPattern {
            base: reference(fields, "base")?,
            copies: copies(fields)?,
            directions: directions(fields)?,
            skip: skip(fields)?,
        },
        "polar_pattern" => Operation::PolarPattern {
            base: reference(fields, "base")?,
            copies: copies(fields)?,
            axis: origin_or_name(fields, "axis", OriginAxis::new)?,
            reversed: boolean(fields, "reversed")?,
            distribution: polar_distribution(fields)?,
            count: pattern_count(fields, "count")?,
            skip: skip(fields)?,
        },
        "mirror" => Operation::Mirror {
            base: reference(fields, "base")?,
            copies: copies(fields)?,
            plane: plane_reference(fields, "plane")?,
        },
        "shell" => Operation::Shell {
            base: reference(fields, "base")?,
            faces: element_names(fields, "faces")?,
            thickness: length(fields, "thickness")?,
            direction: word(
                fields,
                "direction",
                &ShellDirection::ALL.map(|d| (d.as_str(), d)),
            )?,
            join: word(fields, "join", &ShellJoin::ALL.map(|j| (j.as_str(), j)))?,
        },
        "draft" => Operation::Draft {
            base: reference(fields, "base")?,
            faces: element_names(fields, "faces")?,
            angle: angle(fields, "angle")?,
            neutral: plane_reference(fields, "neutral")?,
            reversed: boolean(fields, "reversed")?,
        },
        "hole" => Operation::Hole {
            base: reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            diameter: length(fields, "diameter")?,
            head: hole_head(fields)?,
            extent: hole_extent(fields)?,
        },
        "loft" => Operation::Loft {
            base: optional_reference(fields, "base")?,
            sections: sections(fields)?,
            ruled: boolean(fields, "ruled")?,
            closed: boolean(fields, "closed")?,
        },
        "loft_cut" => Operation::LoftCut {
            base: reference(fields, "base")?,
            sections: sections(fields)?,
            ruled: boolean(fields, "ruled")?,
            closed: boolean(fields, "closed")?,
        },
        "plane" => Operation::Plane {
            method: plane_method(fields)?,
            reversed: boolean(fields, "reversed")?,
        },
        "helix" => Operation::Helix {
            base: optional_reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            axis: axis(fields, SketchFeature::Helix)?,
            extent: helix_extent(fields, SketchFeature::Helix)?,
            hand: word(fields, "hand", &HelixHand::ALL.map(|h| (h.as_str(), h)))?,
        },
        "helix_cut" => Operation::HelixCut {
            base: reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            axis: axis(fields, SketchFeature::HelixCut)?,
            extent: helix_extent(fields, SketchFeature::HelixCut)?,
            hand: word(fields, "hand", &HelixHand::ALL.map(|h| (h.as_str(), h)))?,
        },
        "sweep" => Operation::Sweep {
            base: optional_reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            path: reference(fields, "path")?,
            orientation: word(
                fields,
                "orientation",
                &SweepOrientation::ALL.map(|o| (o.as_str(), o)),
            )?,
        },
        "sweep_cut" => Operation::SweepCut {
            base: reference(fields, "base")?,
            sketch: reference(fields, "sketch")?,
            path: reference(fields, "path")?,
            orientation: word(
                fields,
                "orientation",
                &SweepOrientation::ALL.map(|o| (o.as_str(), o)),
            )?,
        },
        // A type in FEATURE_TYPES with no arm here: Silico's bug, not the document's.
        other => {
            return Err(Error::bug(format!(
                "the feature type {} has no reader",
                shown(other)
            )));
        }
    })
}

/// The sketches a loft joins, `sections`: their IDs, in the loft's order (how many there are,
/// whether each is a sketch before the loft, and whether any is repeated, are the gate's to
/// say).
fn sections(fields: &mut Fields) -> Result<Vec<FeatureId>, Error> {
    let node = fields.take("sections")?;
    let feature = fields.feature();
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(
            feature,
            "sections",
            &node,
            "an array of sketch IDs",
        ));
    };
    items
        .into_iter()
        .enumerate()
        .map(|(i, item)| id(item, feature, &format!("sections.{i}")))
        .collect()
}

/// What a pattern or mirror copies, `copies`: `{"type": "features", "features": [...]}`, its
/// originals by ID, in any order (whether each is one the pattern may copy, and whether any
/// is repeated, is the gate's to say), or `{"type": "solid"}`.
fn copies(fields: &mut Fields) -> Result<Copies, Error> {
    let node = fields.take("copies")?;
    let mut copies = Fields::of(node, fields.feature(), Some("copies"), "copies")?.under("copies");
    let form = form(&mut copies, &["features", "solid"])?;
    let read = if form == "features" {
        let node = copies.take("features")?;
        let feature = copies.feature();
        let Value::Array(items) = node.value else {
            return Err(wrong_kind(
                feature,
                "copies.features",
                &node,
                "an array of feature IDs",
            ));
        };
        let features = items
            .into_iter()
            .enumerate()
            .map(|(i, item)| id(item, feature, &format!("copies.features.{i}")))
            .collect::<Result<_, _>>()?;
        Copies::Features { features }
    } else {
        Copies::Solid
    };
    copies.finish()?;
    Ok(read)
}

/// A tagged object's form (`type`), one of `forms`: a pattern's `copies`, or a
/// `distribution`.
fn form(fields: &mut Fields, forms: &[&str]) -> Result<String, Error> {
    let type_node = fields.take("type")?;
    let at = type_node.at;
    let name = fields.name("type");
    let form = string(type_node, fields.feature(), &name)?;
    if forms.contains(&form.as_str()) {
        return Ok(form);
    }
    Err(refuse(
        fields.feature(),
        &name,
        at,
        format!("{name} {} isn't one of {}", shown(&form), forms.join(", ")),
        format!("write {name} as one of {}", forms.join(", ")),
    ))
}

/// A hole's `head`: `{"type": "none"}`, `{"type": "counterbore", "diameter": D, "depth":
/// d}`, or `{"type": "countersink", "diameter": D, "angle": A}`. Whether each value is in
/// range is the gate's to say.
fn hole_head(fields: &mut Fields) -> Result<HoleHead, Error> {
    let node = fields.take("head")?;
    let mut head = Fields::of(node, fields.feature(), Some("head"), "head")?.under("head");
    let form = form(&mut head, &HoleHead::TYPES)?;
    let read = match form.as_str() {
        "counterbore" => HoleHead::Counterbore {
            diameter: length(&mut head, "diameter")?,
            depth: length(&mut head, "depth")?,
        },
        "countersink" => HoleHead::Countersink {
            diameter: length(&mut head, "diameter")?,
            angle: angle(&mut head, "angle")?,
        },
        _ => HoleHead::None,
    };
    head.finish()?;
    Ok(read)
}

/// A hole's `extent`: `{"type": "blind", "depth": L, "drill_point": P, "reversed": R}`, its
/// drill point `{"type": "angle", "angle": A, "depth_to": "shoulder" | "tip"}` or
/// `{"type": "flat"}`; or `{"type": "through_all", "reversed": R}`. Whether each value is
/// in range is the gate's to say.
fn hole_extent(fields: &mut Fields) -> Result<HoleExtent, Error> {
    let node = fields.take("extent")?;
    let mut extent = Fields::of(node, fields.feature(), Some("extent"), "extent")?.under("extent");
    let form = form(&mut extent, &HoleExtent::TYPES)?;
    let read = if form == "blind" {
        HoleExtent::Blind {
            depth: length(&mut extent, "depth")?,
            drill_point: drill_point(&mut extent)?,
            reversed: boolean(&mut extent, "reversed")?,
        }
    } else {
        HoleExtent::ThroughAll {
            reversed: boolean(&mut extent, "reversed")?,
        }
    };
    extent.finish()?;
    Ok(read)
}

/// A plane's `method` (docs/ports/construction-planes.md, section 7.1): its form, then its
/// fields, each there, of its type, and nothing else. Whether each value is in range, and
/// each name one, is the gate's to say.
fn plane_method(fields: &mut Fields) -> Result<PlaneMethod, Error> {
    let node = fields.take("method")?;
    let mut method = Fields::of(node, fields.feature(), Some("method"), "method")?.under("method");
    let form = form(&mut method, &PlaneMethod::TYPES)?;
    let read = match form.as_str() {
        "offset" => PlaneMethod::Offset {
            from: plane_reference(&mut method, "from")?,
            distance: length(&mut method, "distance")?,
        },
        "angle" => PlaneMethod::Angle {
            from: plane_reference(&mut method, "from")?,
            hinge: origin_or_name(&mut method, "hinge", OriginAxis::new)?,
            angle: angle(&mut method, "angle")?,
        },
        "three_points" => PlaneMethod::ThreePoints {
            points: element_names(&mut method, "points")?,
        },
        _ => PlaneMethod::NormalToEdge {
            edge: element_name(&mut method, "edge")?,
            at: proportion(&mut method, "at")?,
        },
    };
    method.finish()?;
    Ok(read)
}

/// A plane reference, `key` (section 7.2): an origin plane's word, a plane feature's ID (text
/// with no dot that's an ID), or any other text, not empty, as a face's name. Whether an ID is
/// a plane's before this feature, and a name a face's, is the gate's to say.
fn plane_reference(fields: &mut Fields, key: &str) -> Result<PlaneReference, Error> {
    let node = fields.take(key)?;
    let at = node.at;
    let name = fields.name(key);
    let feature = fields.feature();
    let text = string(node, feature, &name)?;
    PlaneReference::read(&text).ok_or_else(|| {
        refuse(
            feature,
            &name,
            at,
            format!("{name} is empty"),
            "write xy, xz, or yz, a plane's ID, or a planar face's name, as Silico names it (feature.type.Face(...))",
        )
    })
}

/// An element's name, `key`: a string, not empty. Whether it's a name, and of what, is the
/// gate's to say.
fn element_name(fields: &mut Fields, key: &str) -> Result<ElementName, Error> {
    let node = fields.take(key)?;
    let parameter = fields.name(key);
    name_value(&node, fields.feature(), &parameter, ANY_ELEMENT)
}

/// What a name is to be of, in [`name_value`]'s refusals.
#[derive(Clone, Copy)]
struct Wanted {
    /// What a value that's no string isn't.
    kind: &'static str,
    /// What to write for an empty one.
    suggestion: &'static str,
}

/// The name of any element.
const ANY_ELEMENT: Wanted = Wanted {
    kind: "an element's name, a string",
    suggestion: "write the element's name, as Silico names it (feature.type.Kind(...))",
};

/// The name of the face a sketch is on.
const SKETCH_FACE: Wanted = Wanted {
    kind: "a face's name, a string",
    suggestion: "write the face's name, as Silico names it (feature.type.Face...), of a feature before this sketch",
};

/// The element's name `node` holds, a string, not empty; refused as `parameter` otherwise,
/// in `wanted`'s words.
fn name_value(
    node: &Node,
    feature: Option<&str>,
    parameter: &str,
    wanted: Wanted,
) -> Result<ElementName, Error> {
    let Value::String(text) = &node.value else {
        return Err(wrong_kind(feature, parameter, node, wanted.kind));
    };
    ElementName::new(text).ok_or_else(|| {
        refuse(
            feature,
            parameter,
            node.at,
            format!("{parameter} is empty"),
            wanted.suggestion,
        )
    })
}

/// A blind hole's `drill_point`, under its `extent`.
fn drill_point(fields: &mut Fields) -> Result<DrillPoint, Error> {
    let node = fields.take("drill_point")?;
    let path = fields.name("drill_point");
    let mut point = Fields::of(node, fields.feature(), Some(&path), &path)?.under(&path);
    let form = form(&mut point, &DrillPoint::TYPES)?;
    let read = if form == "angle" {
        DrillPoint::Angle {
            angle: angle(&mut point, "angle")?,
            depth_to: word(
                &mut point,
                "depth_to",
                &DepthTo::ALL.map(|d| (d.as_str(), d)),
            )?,
        }
    } else {
        DrillPoint::Flat
    };
    point.finish()?;
    Ok(read)
}

/// A linear pattern's `directions`: an array of directions, each `along`, `reversed`,
/// `distribution`, and `count`. How many there are is the gate's to say (one or two).
fn directions(fields: &mut Fields) -> Result<Vec<LinearDirection>, Error> {
    let node = fields.take("directions")?;
    let feature = fields.feature().map(str::to_owned);
    let feature = feature.as_deref();
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(
            feature,
            "directions",
            &node,
            "an array of one or two directions",
        ));
    };
    items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let path = format!("directions.{i}");
            let mut direction = Fields::of(item, feature, Some(&path), &path)?.under(&path);
            let read = LinearDirection {
                along: origin_or_name(&mut direction, "along", OriginAxis::new)?,
                reversed: boolean(&mut direction, "reversed")?,
                distribution: linear_distribution(&mut direction)?,
                count: pattern_count(&mut direction, "count")?,
            };
            direction.finish()?;
            Ok(read)
        })
        .collect()
}

/// A linear direction's `distribution`: `{"type": "extent", "length": L}` or
/// `{"type": "spacing", "length": S}`. Whether its length is above 0 is the gate's to say.
fn linear_distribution(fields: &mut Fields) -> Result<LinearDistribution, Error> {
    let (mut distribution, form) = distribution_form(fields)?;
    let length = length(&mut distribution, "length")?;
    distribution.finish()?;
    Ok(if form == "extent" {
        LinearDistribution::Extent { length }
    } else {
        LinearDistribution::Spacing { length }
    })
}

/// A polar pattern's `distribution`: `{"type": "extent", "angle": A}` or
/// `{"type": "spacing", "angle": A}`. Whether its angle is in range is the gate's to say.
fn polar_distribution(fields: &mut Fields) -> Result<PolarDistribution, Error> {
    let (mut distribution, form) = distribution_form(fields)?;
    let angle = angle(&mut distribution, "angle")?;
    distribution.finish()?;
    Ok(if form == "extent" {
        PolarDistribution::Extent { angle }
    } else {
        PolarDistribution::Spacing { angle }
    })
}

/// A `distribution`'s members, and its form, `extent` or `spacing`.
fn distribution_form(fields: &mut Fields) -> Result<(Fields, String), Error> {
    let node = fields.take("distribution")?;
    let path = fields.name("distribution");
    let mut distribution = Fields::of(node, fields.feature(), Some(&path), &path)?.under(&path);
    let form = form(&mut distribution, &["extent", "spacing"])?;
    Ok((distribution, form))
}

/// A pattern's count, a whole number that fits in 32 bits: whether it's at least 1, and
/// the counts' product at most 1,000, is the gate's to say.
fn pattern_count(fields: &mut Fields, key: &str) -> Result<u32, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let feature = fields.feature();
    expression_string(feature, &name, &node, Field::Count)?;
    let digits = whole_number(&node, feature, &name, 3)?;
    digits.parse::<u32>().map_err(|_| {
        refuse(
            feature,
            &name,
            node.at,
            format!("{name} {} is too large", shown_number(&digits)),
            format!("a pattern has at most {MOST_INSTANCES} instances, the original included"),
        )
    })
}

/// A pattern's `skip`: an array of instances, each an array of whole numbers (offsets) that
/// fit in 32 bits. Whether each is an instance of the pattern, in its one spelling, is the
/// gate's to say.
fn skip(fields: &mut Fields) -> Result<Vec<Skipped>, Error> {
    let node = fields.take("skip")?;
    let feature = fields.feature();
    let want = "an array of instances, each an array of whole numbers, such as [[2], [2, 1]]";
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(feature, "skip", &node, want));
    };
    items
        .into_iter()
        .enumerate()
        .map(|(i, item)| {
            let path = format!("skip.{i}");
            let Value::Array(offsets) = item.value else {
                return Err(wrong_kind(
                    feature,
                    &path,
                    &item,
                    "an instance, an array of whole numbers, such as [2, 1]",
                ));
            };
            offsets
                .into_iter()
                .enumerate()
                .map(|(j, offset)| {
                    let name = format!("{path}.{j}");
                    no_expression(
                        feature,
                        &name,
                        &offset,
                        "a skip names an instance by its offsets",
                    )?;
                    let digits = whole_number(&offset, feature, &name, 2)?;
                    digits.parse::<u32>().map_err(|_| {
                        refuse(
                            feature,
                            &name,
                            offset.at,
                            format!("{name} {} is too large", shown_number(&digits)),
                            format!("an instance's offset is at most {}", u32::MAX),
                        )
                    })
                })
                .collect::<Result<Vec<u32>, Error>>()
                .map(Skipped)
        })
        .collect()
}

/// A pattern's reference, `key`: an origin word `origin` reads (`x`, `y`, `z`; or `xy`,
/// `xz`, `yz`), or any other text, not empty, as an element's name. Whether a name is one,
/// of what, and stable, is the gate's to say: it knows the features before this one.
fn origin_or_name<O>(
    fields: &mut Fields,
    key: &str,
    origin: impl Fn(&str) -> Option<O>,
) -> Result<OriginOrName<O>, Error> {
    let node = fields.take(key)?;
    let at = node.at;
    let name = fields.name(key);
    let feature = fields.feature();
    let text = string(node, feature, &name)?;
    if let Some(word) = origin(&text) {
        return Ok(OriginOrName::Origin(word));
    }
    ElementName::new(&text).map(OriginOrName::Name).ok_or_else(|| {
        refuse(
            feature,
            &name,
            at,
            format!("{name} is empty"),
            "write an origin word or an element's name, as Silico names it (feature.type.Kind(...))",
        )
    })
}

/// An array of element names (`edges`): strings, each not empty. Whether each is a name, and
/// of what, is the gate's to say: it knows the features before this one.
fn element_names(fields: &mut Fields, key: &str) -> Result<Vec<ElementName>, Error> {
    let node = fields.take(key)?;
    let path = fields.name(key);
    let feature = fields.feature();
    let want = "an array of element names, each a string";
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(feature, &path, &node, want));
    };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| name_value(item, feature, &format!("{path}.{i}"), ANY_ELEMENT))
        .collect()
}

/// A chamfer's `size`: `{"distance": d}`.
fn chamfer_size(fields: &mut Fields) -> Result<ChamferSize, Error> {
    let node = fields.take("size")?;
    let mut size = Fields::of(node, fields.feature(), Some("size"), "size")?.under("size");
    let distance = length(&mut size, "distance")?;
    size.finish()?;
    Ok(ChamferSize { distance })
}

fn reference(fields: &mut Fields, key: &str) -> Result<FeatureId, Error> {
    let node = fields.take(key)?;
    id(node, fields.feature(), key)
}

/// The members a feature of type `type_name` may leave out that an edit may give it, or
/// take away by setting it to `null`: every feature's material (on every type, so the gate
/// says why one can't have it, and an edit can take it out) and note, and a pad's, revolve's,
/// loft's, helix's, or sweep's base ([`optional_reference`]). Its fingerprint may be left out
/// too, but only a commit writes one. The reader below is held to it by a test.
pub(crate) fn optional_members(type_name: &str) -> &'static [&'static str] {
    match type_name {
        "pad" | "revolve" | "loft" | "helix" | "sweep" => &["base", "material", "note"],
        _ => &["material", "note"],
    }
}

/// A reference that may be left out (a pad's, revolve's, loft's, helix's, or sweep's
/// `base`): never `null`.
fn optional_reference(fields: &mut Fields, key: &str) -> Result<Option<FeatureId>, Error> {
    match fields.optional(key) {
        Some(node) => id(node, fields.feature(), key).map(Some),
        None => Ok(None),
    }
}

/// What a revolve, groove, or helix turns about: `x_axis`, `y_axis`, or an element's ID (whether
/// it's a line of the sketch is the gate's to say). The origin is a point, so it's refused
/// here.
fn axis(fields: &mut Fields, kind: SketchFeature) -> Result<Axis, Error> {
    let node = fields.take("axis")?;
    let at = node.at;
    let text = string(node, fields.feature(), "axis")?;
    let what = kind.word();
    let suggestion = "name a line of the sketch by its ID, or x_axis or y_axis";
    if text == super::sketch::Reference::ORIGIN {
        return Err(refuse(
            fields.feature(),
            "axis",
            at,
            format!("axis origin is the sketch's origin, a point: a {what} turns about a line"),
            suggestion,
        ));
    }
    Axis::new(&text).ok_or_else(|| {
        refuse(
            fields.feature(),
            "axis",
            at,
            format!(
                "axis {} isn't x_axis, y_axis, or a sketch element's ID",
                shown(&text)
            ),
            suggestion,
        )
    })
}

/// A sweep's `extent`: the object's members, and its form (`type`), which must be one of
/// `forms`. A pad's `through_all` is refused saying it's a pocket's.
fn extent_form(
    fields: &mut Fields,
    kind: SketchFeature,
    forms: &[&str],
) -> Result<(Fields, String), Error> {
    let node = fields.take("extent")?;
    let mut extent = Fields::of(node, fields.feature(), Some("extent"), "extent")?.under("extent");
    let type_node = extent.take("type")?;
    let at = type_node.at;
    let form = string(type_node, extent.feature(), "extent.type")?;
    if forms.contains(&form.as_str()) {
        return Ok((extent, form));
    }
    let what = kind.word();
    let (message, suggestion) = if kind == SketchFeature::Pad && form == "through_all" {
        (
            "extent.type through_all is a pocket's: a pad goes a length from its sketch".to_owned(),
            "write extent.type as one_side, symmetric, or two_sides".to_owned(),
        )
    } else {
        (
            format!(
                "extent.type {} isn't one of a {what}'s, {}",
                shown(&form),
                forms.join(", ")
            ),
            format!("write extent.type as one of {}", forms.join(", ")),
        )
    };
    Err(refuse(
        extent.feature(),
        "extent.type",
        at,
        message,
        suggestion,
    ))
}

/// A `kind` feature's `extent`, `node`, read by the same readers a feature's `extent` is read
/// by (and so `set_field`'s), which take it as their feature's member: so it's put in an
/// object of its own, as that member, for them to take.
pub fn extent(kind: SketchFeature, node: Node) -> Result<Extent, Error> {
    let at = node.at;
    let feature = Node {
        at,
        value: Value::Object(vec![Member {
            key: "extent".to_owned(),
            at,
            value: node,
        }]),
    };
    let mut fields = Fields::of(feature, None, None, "the feature")?;
    Ok(match kind {
        SketchFeature::Pad => Extent::Pad(pad_extent(&mut fields)?),
        SketchFeature::Pocket => Extent::Pocket(pocket_extent(&mut fields)?),
        SketchFeature::Revolve | SketchFeature::Groove => {
            Extent::Turn(turn_extent(&mut fields, kind)?)
        }
        SketchFeature::Helix | SketchFeature::HelixCut => {
            Extent::Helix(helix_extent(&mut fields, kind)?)
        }
        // A sweep goes the length of its path: it has no extent to read, and no field names
        // one for it (`set_field` reads an extent only for a feature that has one).
        SketchFeature::Sweep | SketchFeature::SweepCut => {
            return Err(Error::bug(format!(
                "a {} has no extent to read",
                kind.word()
            )));
        }
    })
}

/// A pad's `extent`: one side, symmetric, or two sides.
fn pad_extent(fields: &mut Fields) -> Result<PadExtent, Error> {
    let (mut extent, form) = extent_form(
        fields,
        SketchFeature::Pad,
        &["one_side", "symmetric", "two_sides"],
    )?;
    let read = match form.as_str() {
        "one_side" => PadExtent::OneSide {
            length: length(&mut extent, "length")?,
            reversed: boolean(&mut extent, "reversed")?,
        },
        "symmetric" => PadExtent::Symmetric {
            length: length(&mut extent, "length")?,
        },
        _ => PadExtent::TwoSides {
            length: length(&mut extent, "length")?,
            length2: length(&mut extent, "length2")?,
        },
    };
    extent.finish()?;
    Ok(read)
}

/// A pocket's `extent`: a pad's forms, or through all.
fn pocket_extent(fields: &mut Fields) -> Result<PocketExtent, Error> {
    let (mut extent, form) = extent_form(
        fields,
        SketchFeature::Pocket,
        &["one_side", "symmetric", "two_sides", "through_all"],
    )?;
    let read = match form.as_str() {
        "one_side" => PocketExtent::OneSide {
            length: length(&mut extent, "length")?,
            reversed: boolean(&mut extent, "reversed")?,
        },
        "symmetric" => PocketExtent::Symmetric {
            length: length(&mut extent, "length")?,
        },
        "two_sides" => PocketExtent::TwoSides {
            length: length(&mut extent, "length")?,
            length2: length(&mut extent, "length2")?,
        },
        _ => PocketExtent::ThroughAll {
            reversed: boolean(&mut extent, "reversed")?,
        },
    };
    extent.finish()?;
    Ok(read)
}

/// A revolve's or groove's `extent`: one side, or symmetric.
fn turn_extent(fields: &mut Fields, kind: SketchFeature) -> Result<TurnExtent, Error> {
    let (mut extent, form) = extent_form(fields, kind, &["one_side", "symmetric"])?;
    let read = match form.as_str() {
        "one_side" => TurnExtent::OneSide {
            angle: angle(&mut extent, "angle")?,
            reversed: boolean(&mut extent, "reversed")?,
        },
        _ => TurnExtent::Symmetric {
            angle: angle(&mut extent, "angle")?,
        },
    };
    extent.finish()?;
    Ok(read)
}

/// A helix's `extent`: two of its pitch, height, and turns (docs/ports/helix.md, section
/// 7.1).
fn helix_extent(fields: &mut Fields, kind: SketchFeature) -> Result<HelixExtent, Error> {
    let (mut extent, form) = extent_form(
        fields,
        kind,
        &["pitch_height", "pitch_turns", "height_turns"],
    )?;
    let read = match form.as_str() {
        "pitch_height" => HelixExtent::PitchHeight {
            pitch: length(&mut extent, "pitch")?,
            height: length(&mut extent, "height")?,
            reversed: boolean(&mut extent, "reversed")?,
        },
        "pitch_turns" => HelixExtent::PitchTurns {
            pitch: length(&mut extent, "pitch")?,
            turns: proportion(&mut extent, "turns")?,
            reversed: boolean(&mut extent, "reversed")?,
        },
        _ => HelixExtent::HeightTurns {
            height: length(&mut extent, "height")?,
            turns: proportion(&mut extent, "turns")?,
            reversed: boolean(&mut extent, "reversed")?,
        },
    };
    extent.finish()?;
    Ok(read)
}

/// A feature's length that takes an expression (docs/design/m7.0-parameters.md, section
/// 3.2), as the reader meets it once the feature's expressions are kept apart
/// ([`super::field::mark`]): a number.
fn length(fields: &mut Fields, key: &str) -> Result<Length, Error> {
    let node = fields.take(key)?;
    // Named by its path: a chamfer's `size.distance`, a feature's own `radius`.
    feature_length(&node, fields.feature(), &fields.name(key))
}

/// [`length`] of `node`, named `parameter`.
fn feature_length(node: &Node, feature: Option<&str>, parameter: &str) -> Result<Length, Error> {
    expression_string(feature, parameter, node, Field::Length)?;
    length_value(node, feature, parameter)
}

/// Why a fingerprint takes no expression (docs/design/m7.0-parameters.md, section 4.1).
const MEASURED: &str = "a fingerprint is what the rebuild measured";

/// The refusal of a string in `parameter`, a field of `kind` that takes an expression
/// (docs/design/m7.0-parameters.md, section 4.1), if `node` holds one: one not starting
/// with `=` by the field's kind; an expression read here, where a document's feature keeps
/// each apart before its fields are read, is one read without its document (an extent
/// alone, `read_extent`), which can't work it out.
fn expression_string(
    feature: Option<&str>,
    parameter: &str,
    node: &Node,
    kind: Field,
) -> Result<(), Error> {
    let Value::String(text) = &node.value else {
        return Ok(());
    };
    if text.starts_with('=') {
        return Err(refuse(
            feature,
            parameter,
            node.at,
            format!("{parameter} holds an expression, which only its document can work out"),
            format!("write {parameter} as a number"),
        ));
    }
    Err(string_refused(feature, parameter, node.at, kind))
}

/// Section 4.1's refusal of a string that doesn't start with `=` at `parameter`, a field of
/// `kind` that takes an expression, at `at`: the commands', and the Modify box's for text
/// that's no value ([`crate::sketch_tools::read_typed`]).
pub(crate) fn string_refused(feature: Option<&str>, parameter: &str, at: At, kind: Field) -> Error {
    let (what, example, expression) = match kind {
        Field::Length => (
            "a length in millimetres",
            "a number, such as 10.5",
            "=width / 2",
        ),
        Field::Angle => (
            "an angle in degrees",
            "a number, such as 45",
            "=360 deg / n",
        ),
        Field::Proportion => ("a proportion", "a number, such as 0.25", "=1 / n"),
        Field::Count => ("a count", "a whole number, such as 4", "=n * 2"),
        Field::Number => ("a number", "a number, such as 2.5", "=n * 2"),
    };
    refuse(
        feature,
        parameter,
        at,
        format!("{parameter} is a string, not {what} or an expression"),
        format!("write {example}, or an expression starting with =, such as \"{expression}\""),
    )
}

/// The refusal of an expression in `parameter`, a field that takes none, for the reason
/// `why` (docs/design/m7.0-parameters.md, section 4.1), if `node` holds one. Any other
/// string is left for the field's own reader to refuse as the wrong kind.
fn no_expression(
    feature: Option<&str>,
    parameter: &str,
    node: &Node,
    why: &str,
) -> Result<(), Error> {
    match &node.value {
        Value::String(text) if text.starts_with('=') => Err(refuse(
            feature,
            parameter,
            node.at,
            format!("{parameter} takes no expression: {why}"),
            format!("write {parameter} as a number"),
        )),
        _ => Ok(()),
    }
}

fn length_value(node: &Node, feature: Option<&str>, parameter: &str) -> Result<Length, Error> {
    let Value::Number(text) = &node.value else {
        if let Value::String(_) = &node.value {
            return Err(refuse(
                feature,
                parameter,
                node.at,
                format!("{parameter} is a string, not a length in millimetres"),
                format!("write {parameter} as a number, such as 10.5"),
            ));
        }
        return Err(wrong_kind(
            feature,
            parameter,
            node,
            "a length in millimetres",
        ));
    };
    Length::parse(text)
        .map_err(|e| number_refused(feature, parameter, node, text, &e, &length_refused()))
}

/// What to say of a number a quantity refused: after "round it to N decimals" (`precise`),
/// how large it may be (`range`), and its decimals.
struct Refused {
    precise: String,
    range: String,
    decimals: u32,
}

/// What to say of a length refused.
fn length_refused() -> Refused {
    Refused {
        precise: ": lengths are whole nanometres".to_owned(),
        range: format!(
            "a length is at most {} mm either way",
            Length::from_nm(i64::MAX)
        ),
        decimals: LENGTH_DECIMALS,
    }
}

/// What to say of an angle refused.
fn angle_refused() -> Refused {
    Refused {
        precise: ": angles are whole nanodegrees".to_owned(),
        range: format!(
            "an angle is at most {} degrees either way",
            Angle::from_ndeg(i64::MAX)
        ),
        decimals: ANGLE_DECIMALS,
    }
}

/// What to do about a number refused for `e`.
fn number_suggestion(e: &NumberError, said: &Refused) -> String {
    match e {
        NumberError::TooPrecise { decimals } => {
            format!("round it to {decimals} decimals{}", said.precise)
        }
        NumberError::OutOfRange => said.range.clone(),
        NumberError::NegativeZero => "write 0".to_owned(),
        NumberError::Malformed => {
            format!("write a number, to at most {} decimals", said.decimals)
        }
    }
}

/// What to do about a length refused for `e`, as a document's refusal says it: a
/// request's lengths are refused as a document's are (`command::wire`).
pub(crate) fn length_suggestion(e: &NumberError) -> String {
    number_suggestion(e, &length_refused())
}

/// What to do about an angle refused for `e`, as a document's refusal says it.
pub(crate) fn angle_suggestion(e: &NumberError) -> String {
    number_suggestion(e, &angle_refused())
}

/// What to do about an area refused for `e`: a request's areas are refused as a
/// fingerprint's measures are (`command::wire`).
pub(crate) fn area_suggestion(e: &NumberError) -> String {
    number_suggestion(
        e,
        &Refused {
            precise: String::new(),
            range: format!(
                "an area is at most {} mm² either way",
                Measure::from_millionths(i128::MAX)
            ),
            decimals: MEASURE_DECIMALS,
        },
    )
}

/// The refusal of `text`, the number at `node` in `parameter`, for `e`.
fn number_refused(
    feature: Option<&str>,
    parameter: &str,
    node: &Node,
    text: &str,
    e: &NumberError,
    said: &Refused,
) -> Error {
    refuse(
        feature,
        parameter,
        node.at,
        format!("{parameter} {} {e}", shown_number(text)),
        number_suggestion(e, said),
    )
}

fn position(fields: &mut Fields) -> Result<Position, Error> {
    let node = fields.take("position")?;
    let feature = fields.feature();
    let want = "an array of three lengths, [x, y, z]";
    let Value::Array(items) = &node.value else {
        return Err(wrong_kind(feature, "position", &node, want));
    };
    let [x, y, z] = items.as_slice() else {
        return Err(refuse(
            feature,
            "position",
            node.at,
            format!("position has {} values, not 3", items.len()),
            format!("write position as {want}"),
        ));
    };
    Ok([
        feature_length(x, feature, "position.0")?,
        feature_length(y, feature, "position.1")?,
        feature_length(z, feature, "position.2")?,
    ])
}

/// A sketch's fields (docs/design/m3.2-sketch-format.md). Each list is kept in the order
/// written; the writer sorts it by ID. The lists are read in the format's order
/// ([`ElementKind::ALL`]), their members named as [`MemberPaths`] names them.
fn sketch(fields: &mut Fields) -> Result<Sketch, Error> {
    let mut sketch = Sketch {
        plane: plane(fields)?,
        points: Vec::new(),
        lines: Vec::new(),
        circles: Vec::new(),
        arcs: Vec::new(),
        constraints: Vec::new(),
    };
    let mut paths = MemberPaths::default();
    for kind in ElementKind::ALL {
        let paths = &mut paths;
        match kind {
            ElementKind::Point => sketch.points = list(fields, paths, kind, point)?,
            ElementKind::Line => sketch.lines = list(fields, paths, kind, line)?,
            ElementKind::Circle => sketch.circles = list(fields, paths, kind, circle)?,
            ElementKind::Arc => sketch.arcs = list(fields, paths, kind, arc)?,
            ElementKind::Constraint => {
                sketch.constraints = list(fields, paths, kind, constraint)?;
            }
        }
    }
    Ok(sketch)
}

/// A sketch's `plane`: an origin plane's word (`xy`, `xz`, `yz`), a face plane's object
/// (`{"face": ..., "x": ..., "reversed": ...}`, docs/ports/attacher.md), read as an extent's
/// object is ([`face_plane`]), or a plane feature's (`{"feature": ..., "x": ..., "reversed":
/// ...}`, docs/ports/construction-planes.md, section 7.2): an object with `feature` and no
/// `face` is a plane feature's, and any other a face plane's ([`feature_plane`]).
fn plane(fields: &mut Fields) -> Result<Plane, Error> {
    let node = fields.take("plane")?;
    let feature = fields.feature();
    let text = match &node.value {
        Value::Object(members) => {
            let has = |key: &str| members.iter().any(|m| m.key == key);
            return if has("feature") && !has("face") {
                feature_plane(node, feature).map(Plane::Feature)
            } else {
                face_plane(node, feature).map(Plane::Face)
            };
        }
        Value::String(text) => text,
        _ => {
            return Err(wrong_kind(
                feature,
                "plane",
                &node,
                "an origin plane's word (xy, xz, or yz), a face plane, or a plane on a plane feature",
            ));
        }
    };
    origin_plane(text)
        .map(Plane::Origin)
        .ok_or_else(|| {
            refuse(
                feature,
                "plane",
                node.at,
                format!("plane {} isn't a sketch plane", shown(text)),
                r#"the planes are xy, xz, and yz, a face's: {"face": "<its name>", "x": "+x", "reversed": false}, or a plane feature's: {"feature": "<its ID>", "x": "+x", "reversed": false}"#,
            )
        })
}

/// A face plane's object: its `face`, an element's name (whether it's a face's, and of
/// what, is the gate's to say, as a fillet's edges are); its `x`, one of the six axis
/// tokens; and its `reversed`, each there, of its type, and nothing else.
fn face_plane(node: Node, feature: Option<&str>) -> Result<FacePlane, Error> {
    let mut plane = Fields::of(node, feature, Some("plane"), "plane")?.under("plane");
    let face_node = plane.take("face")?;
    let face = name_value(&face_node, feature, "plane.face", SKETCH_FACE)?;
    let x = axis_token(&mut plane, feature)?;
    let reversed = boolean(&mut plane, "reversed")?;
    plane.finish()?;
    Ok(FacePlane { face, x, reversed })
}

/// A sketch's plane on a plane feature: its `feature`, a feature's ID (whether it's a plane's
/// before the sketch is the gate's to say); its `x`, one of the six axis tokens; and its
/// `reversed`, each there, of its type, and nothing else.
fn feature_plane(node: Node, feature: Option<&str>) -> Result<FeaturePlane, Error> {
    let mut plane = Fields::of(node, feature, Some("plane"), "plane")?.under("plane");
    let id = self::id(plane.take("feature")?, feature, "plane.feature")?;
    let x = axis_token(&mut plane, feature)?;
    let reversed = boolean(&mut plane, "reversed")?;
    plane.finish()?;
    Ok(FeaturePlane {
        feature: id,
        x,
        reversed,
    })
}

/// A sketch plane's `x`: one of the six axis tokens.
fn axis_token(plane: &mut Fields, feature: Option<&str>) -> Result<AxisToken, Error> {
    let x_node = plane.take("x")?;
    let at = x_node.at;
    let word = string(x_node, feature, "plane.x")?;
    AxisToken::of_word(&word).ok_or_else(|| {
        refuse(
            feature,
            "plane.x",
            at,
            format!("plane.x {} isn't an axis", shown(&word)),
            "write plane.x as one of +x, -x, +y, -y, +z, and -z: the global axis the sketch's x follows",
        )
    })
}

/// The list of `kind`'s elements, each item an object read by `item`, named as `paths`
/// names it: by its ID (`constraints.g4h5j6k7`), looked for among its members before any
/// is read, since a field written before `id` can be the one refused; or by its place
/// (`constraints.3`).
fn list<T>(
    fields: &mut Fields,
    paths: &mut MemberPaths,
    kind: ElementKind,
    item: fn(&mut Fields) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    let key = kind.list();
    let node = fields.take(key)?;
    let feature = fields.feature().map(str::to_owned);
    let feature = feature.as_deref();
    let Value::Array(items) = node.value else {
        return Err(wrong_kind(
            feature,
            key,
            &node,
            &format!("an array of {key}"),
        ));
    };
    items
        .into_iter()
        .enumerate()
        .map(|(i, node)| {
            let name = paths.next(kind, i, member_id(&node).as_ref()).path;
            let mut fields = Fields::of(node, feature, Some(&name), &name)?.under(&name);
            let value = item(&mut fields)?;
            fields.finish()?;
            Ok(value)
        })
        .collect()
}

fn point(fields: &mut Fields) -> Result<SketchPoint, Error> {
    Ok(SketchPoint {
        id: element_id(fields, "id")?,
        x: coordinate(fields, "x")?,
        y: coordinate(fields, "y")?,
        construction: boolean(fields, "construction")?,
    })
}

fn line(fields: &mut Fields) -> Result<SketchLine, Error> {
    Ok(SketchLine {
        id: element_id(fields, "id")?,
        from: element_id(fields, "from")?,
        to: element_id(fields, "to")?,
        construction: boolean(fields, "construction")?,
    })
}

fn circle(fields: &mut Fields) -> Result<SketchCircle, Error> {
    Ok(SketchCircle {
        id: element_id(fields, "id")?,
        center: element_id(fields, "center")?,
        radius: coordinate(fields, "radius")?,
        construction: boolean(fields, "construction")?,
    })
}

fn arc(fields: &mut Fields) -> Result<SketchArc, Error> {
    Ok(SketchArc {
        id: element_id(fields, "id")?,
        center: element_id(fields, "center")?,
        start: element_id(fields, "start")?,
        end: element_id(fields, "end")?,
        construction: boolean(fields, "construction")?,
    })
}

fn constraint(fields: &mut Fields) -> Result<SketchConstraint, Error> {
    let id = element_id(fields, "id")?;
    let type_node = fields.take("type")?;
    let type_at = type_node.at;
    let type_name = string(type_node, fields.feature(), &fields.name("type"))?;
    let r = sketch_reference;
    let form = match type_name.as_str() {
        "horizontal" => Form::Horizontal {
            line: r(fields, "line")?,
        },
        "vertical" => Form::Vertical {
            line: r(fields, "line")?,
        },
        "horizontal_points" => Form::HorizontalPoints {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
        },
        "vertical_points" => Form::VerticalPoints {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
        },
        "length" => Form::Length {
            line: r(fields, "line")?,
            value: sketch_length(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "distance" => Form::Distance {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            value: sketch_length(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "distance_x" => Form::DistanceX {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            value: sketch_length(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "distance_y" => Form::DistanceY {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            value: sketch_length(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "point_line_distance" => Form::PointLineDistance {
            point: r(fields, "point")?,
            line: r(fields, "line")?,
            value: sketch_length(fields, "value")?,
            side: word(fields, "side", &LineSide::ALL.map(|w| (w.as_str(), w)))?,
            driving: boolean(fields, "driving")?,
        },
        "on" => Form::On {
            point: r(fields, "point")?,
            curve: r(fields, "curve")?,
        },
        "parallel" => Form::Parallel {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
        },
        "perpendicular" => Form::Perpendicular {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
        },
        "angle" => Form::Angle {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            reversed: reversed(fields)?,
            value: sketch_angle(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "radius" => Form::Radius {
            curve: r(fields, "curve")?,
            value: sketch_length(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "diameter" => Form::Diameter {
            curve: r(fields, "curve")?,
            value: sketch_length(fields, "value")?,
            driving: boolean(fields, "driving")?,
        },
        "equal" => Form::Equal {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
        },
        "tangent" => Form::Tangent {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            side: word(fields, "side", &TangentSide::ALL.map(|w| (w.as_str(), w)))?,
        },
        "tangent_on" => Form::TangentOn {
            a: r(fields, "a")?,
            at: r(fields, "at")?,
            b: r(fields, "b")?,
            direction: word(
                fields,
                "direction",
                &Direction::ALL.map(|w| (w.as_str(), w)),
            )?,
        },
        "tangent_at" => Form::TangentAt {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            at: r(fields, "at")?,
            direction: word(
                fields,
                "direction",
                &Direction::ALL.map(|w| (w.as_str(), w)),
            )?,
        },
        "symmetric" => Form::Symmetric {
            a: r(fields, "a")?,
            b: r(fields, "b")?,
            about: r(fields, "about")?,
        },
        "midpoint" => Form::Midpoint {
            point: r(fields, "point")?,
            line: r(fields, "line")?,
        },
        other => {
            return Err(refuse(
                fields.feature(),
                &fields.name("type"),
                type_at,
                format!("{} isn't a constraint type", shown(other)),
                format!("the types are {}", CONSTRAINT_TYPES.join(", ")),
            ));
        }
    };
    Ok(SketchConstraint { id, form })
}

/// Whether an angle takes `b`'s direction from its `to` to its `from`: `true` if it says
/// so, and false if it leaves `reversed` out. `false` is refused, naming the field, so an
/// angle has one spelling, as a feature's `suppressed` ([`suppressed`]).
fn reversed(fields: &mut Fields) -> Result<bool, Error> {
    let Some(node) = fields.optional("reversed") else {
        return Ok(false);
    };
    let name = fields.name("reversed");
    match node.value {
        Value::Bool(true) => Ok(true),
        Value::Bool(false) => Err(refuse(
            fields.feature(),
            &name,
            node.at,
            format!("{name} is false: an angle measured to b as drawn leaves reversed out"),
            "remove reversed; write it only as true",
        )),
        _ => Err(wrong_kind(fields.feature(), &name, &node, "true")),
    }
}

fn element_id(fields: &mut Fields, key: &str) -> Result<ElementId, Error> {
    let node = fields.take(key)?;
    id_value(&node, fields.feature(), &fields.name(key))
}

/// The sketch element's ID `node` writes, as its field `name` (of `feature`) is read: a
/// string ([`str_value`]) that is an ID ([`ElementId::new`]), as a member's path reads it
/// ([`member_id`]).
fn id_value(node: &Node, feature: Option<&str>, name: &str) -> Result<ElementId, Error> {
    let text = str_value(node, feature, name)?;
    ElementId::new(text).ok_or_else(|| {
        refuse(
            feature,
            name,
            node.at,
            format!("{name} {} isn't a sketch element's ID", shown(text)),
            format!("an ID is {ID_FORM}"),
        )
    })
}

fn sketch_reference(fields: &mut Fields, key: &str) -> Result<Reference, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let at = node.at;
    let text = string(node, fields.feature(), &name)?;
    Reference::new(&text).ok_or_else(|| {
        refuse(
            fields.feature(),
            &name,
            at,
            format!(
                "{name} {} isn't a sketch element's ID, origin, x_axis, or y_axis",
                shown(&text)
            ),
            format!(
                "name an element of this sketch by its ID ({ID_FORM}), or origin, x_axis, or y_axis"
            ),
        )
    })
}

/// One of `words`, by its text.
fn word<T: Copy>(fields: &mut Fields, key: &str, words: &[(&str, T)]) -> Result<T, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let at = node.at;
    let text = string(node, fields.feature(), &name)?;
    words
        .iter()
        .find(|(w, _)| *w == text)
        .map(|&(_, value)| value)
        .ok_or_else(|| {
            let all: Vec<&str> = words.iter().map(|(w, _)| *w).collect();
            refuse(
                fields.feature(),
                &name,
                at,
                format!("{name} {} isn't one of {}", shown(&text), all.join(", ")),
                format!("write {name} as one of {}", all.join(", ")),
            )
        })
}

fn boolean(fields: &mut Fields, key: &str) -> Result<bool, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    match node.value {
        Value::Bool(b) => Ok(b),
        _ => Err(wrong_kind(fields.feature(), &name, &node, "true or false")),
    }
}

fn coordinate(fields: &mut Fields, key: &str) -> Result<Coordinate, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let feature = fields.feature();
    no_expression(feature, &name, &node, STORED)?;
    let Value::Number(text) = &node.value else {
        return Err(wrong_kind(feature, &name, &node, "a number in millimetres"));
    };
    Coordinate::parse(text).ok_or_else(|| {
        refuse(
            feature,
            &name,
            node.at,
            format!("{name} {} is too large", shown_number(text)),
            format!(
                "a sketch's coordinates and radii are within a kilometre ({} mm)",
                silico_protocol::format_number(silico_protocol::MAX_LENGTH)
            ),
        )
    })
}

/// A dimension's length, named by its dotted field (`constraints.g4h5j6k7.value`): a driving
/// dimension's takes an expression, kept apart before it's read ([`super::field::mark`]); a
/// reference dimension's is the solve's (docs/design/m7.0-parameters.md, sections 3.2, 4.1).
fn sketch_length(fields: &mut Fields, key: &str) -> Result<Length, Error> {
    let node = dimension_value(fields, key, Field::Length)?;
    length_value(&node, fields.feature(), &fields.name(key))
}

/// A dimension's angle, as [`sketch_length`] reads a length.
fn sketch_angle(fields: &mut Fields, key: &str) -> Result<Angle, Error> {
    let node = dimension_value(fields, key, Field::Angle)?;
    angle_value(&node, fields.feature(), &fields.name(key))
}

/// Why a reference dimension's value takes no expression (section 4.1).
const REFERENCE: &str = "a reference dimension's value is the solve's";

/// Why a sketch's stored coordinates take no expression (section 4.1).
const STORED: &str = "a stored coordinate is the solve's, written back at save";

/// A dimension's `value` node, its string refused: an expression left in it, which the reader
/// keeps apart only in a driving dimension, is a reference dimension's (its `driving` read
/// first, so a missing or wrong one is refused as itself); any other string, a driving
/// dimension's by its field's kind and a reference dimension's as the wrong kind.
fn dimension_value(fields: &mut Fields, key: &str, kind: Field) -> Result<Node, Error> {
    let node = fields.take(key)?;
    let Value::String(text) = &node.value else {
        return Ok(node);
    };
    let (feature, name) = (fields.feature().map(str::to_owned), fields.name(key));
    let driving = match fields.peek("driving") {
        Some(Value::Bool(driving)) => *driving,
        // Missing, or not a boolean: refused as itself, before the value.
        _ => {
            boolean(fields, "driving")?;
            false
        }
    };
    if text.starts_with('=') || !driving {
        no_expression(feature.as_deref(), &name, &node, REFERENCE)?;
        return Ok(node);
    }
    expression_string(feature.as_deref(), &name, &node, kind)?;
    Ok(node)
}

/// A feature's angle that takes an expression, as [`length`] reads a length.
fn angle(fields: &mut Fields, key: &str) -> Result<Angle, Error> {
    let node = fields.take(key)?;
    let (feature, name) = (fields.feature(), fields.name(key));
    expression_string(feature, &name, &node, Field::Angle)?;
    angle_value(&node, feature, &name)
}

fn angle_value(node: &Node, feature: Option<&str>, name: &str) -> Result<Angle, Error> {
    let Value::Number(text) = &node.value else {
        if let Value::String(_) = &node.value {
            return Err(refuse(
                feature,
                name,
                node.at,
                format!("{name} is a string, not an angle in degrees"),
                format!("write {name} as a number, such as 45"),
            ));
        }
        return Err(wrong_kind(feature, name, node, "an angle in degrees"));
    };
    Angle::parse(text).map_err(|e| number_refused(feature, name, node, text, &e, &angle_refused()))
}

/// A proportion, named by its dotted field (`method.at`): a number, to at most 9 decimals.
fn proportion(fields: &mut Fields, key: &str) -> Result<Proportion, Error> {
    let node = fields.take(key)?;
    let name = fields.name(key);
    let feature = fields.feature();
    expression_string(feature, &name, &node, Field::Proportion)?;
    let Value::Number(text) = &node.value else {
        return Err(wrong_kind(feature, &name, &node, "a proportion, a number"));
    };
    let said = Refused {
        precise: ": proportions are whole billionths".to_owned(),
        range: format!(
            "a proportion is at most {} either way",
            Proportion::from_billionths(i64::MAX)
        ),
        decimals: PROPORTION_DECIMALS,
    };
    Proportion::parse(text).map_err(|e| number_refused(feature, &name, &node, text, &e, &said))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// One feature of each type, written by hand, with every member it may have.
    const FEATURES: [&str; 28] = [
        r#"{"id": "b0000001", "type": "box", "v": 1, "name": "B", "suppressed": true, "position": [0, 0, 0], "length": 1, "width": 1, "height": 1, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b0000002", "type": "cylinder", "v": 1, "name": "C", "suppressed": true, "position": [0, 0, 0], "radius": 1, "height": 1, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 3, "edges": 3, "vertices": 2}}"#,
        r#"{"id": "b0000003", "type": "sphere", "v": 1, "name": "S", "suppressed": true, "position": [0, 0, 0], "radius": 1, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 1, "edges": 3, "vertices": 2}}"#,
        r#"{"id": "b0000004", "type": "cone", "v": 1, "name": "C", "suppressed": true, "position": [0, 0, 0], "radius1": 2, "radius2": 1, "height": 1, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 3, "edges": 3, "vertices": 2}}"#,
        r#"{"id": "b0000005", "type": "torus", "v": 1, "name": "T", "suppressed": true, "position": [0, 0, 0], "radius1": 2, "radius2": 1, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 1, "edges": 2, "vertices": 1}}"#,
        r#"{"id": "b0000006", "type": "fuse", "v": 1, "name": "F", "suppressed": true, "base": "b0000001", "tool": "b0000002", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b0000007", "type": "cut", "v": 1, "name": "C", "suppressed": true, "base": "b0000001", "tool": "b0000002", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b0000008", "type": "common", "v": 1, "name": "C", "suppressed": true, "base": "b0000001", "tool": "b0000002", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b0000009", "type": "sketch", "v": 1, "name": "S", "suppressed": true, "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": [], "material": "s355j216", "note": "N"}"#,
        r#"{"id": "b000000a", "type": "fillet", "v": 1, "name": "F", "suppressed": true, "base": "b0000001", "edges": ["b0000001.box.Edge1"], "radius": 1, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 7, "edges": 15, "vertices": 10}}"#,
        r#"{"id": "b000000b", "type": "chamfer", "v": 1, "name": "C", "suppressed": true, "base": "b0000001", "edges": ["b0000001.box.Edge1"], "size": {"distance": 1}, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 7, "edges": 15, "vertices": 10}}"#,
        r#"{"id": "b000000c", "type": "pad", "v": 1, "name": "P", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "extent": {"type": "one_side", "length": 6, "reversed": false}, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000d", "type": "pocket", "v": 1, "name": "P", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "extent": {"type": "through_all", "reversed": false}, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000e", "type": "revolve", "v": 1, "name": "R", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "axis": "x_axis", "extent": {"type": "one_side", "angle": 90, "reversed": false}, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000f", "type": "groove", "v": 1, "name": "G", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "axis": "x_axis", "extent": {"type": "one_side", "angle": 90, "reversed": false}, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000g", "type": "linear_pattern", "v": 1, "name": "L", "suppressed": true, "base": "b000000c", "copies": {"type": "features", "features": ["b000000c"]}, "directions": [{"along": "x", "reversed": false, "distribution": {"type": "extent", "length": 80}, "count": 3}], "skip": [[2]], "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000h", "type": "polar_pattern", "v": 1, "name": "P", "suppressed": true, "base": "b000000c", "copies": {"type": "solid"}, "axis": "z", "reversed": false, "distribution": {"type": "spacing", "angle": 30}, "count": 4, "skip": [], "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000j", "type": "mirror", "v": 1, "name": "M", "suppressed": true, "base": "b000000c", "copies": {"type": "features", "features": ["b000000c"]}, "plane": "yz", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000k", "type": "shell", "v": 1, "name": "S", "suppressed": true, "base": "b0000001", "faces": ["b0000001.box.Face6"], "thickness": 1, "direction": "inside", "join": "arc", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 11, "edges": 24, "vertices": 16}}"#,
        r#"{"id": "b000000p", "type": "draft", "v": 1, "name": "D", "suppressed": true, "base": "b0000001", "faces": ["b0000001.box.Face1"], "angle": 5, "neutral": "xy", "reversed": false, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000m", "type": "hole", "v": 1, "name": "H", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "diameter": 6, "head": {"type": "counterbore", "diameter": 11, "depth": 6.4}, "extent": {"type": "blind", "depth": 10, "drill_point": {"type": "angle", "angle": 118, "depth_to": "shoulder"}, "reversed": false}, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 9, "edges": 18, "vertices": 12}}"#,
        r#"{"id": "b000000p", "type": "loft", "v": 1, "name": "L", "suppressed": true, "base": "b0000001", "sections": ["b0000009", "b000000q"], "ruled": false, "closed": false, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000r", "type": "loft_cut", "v": 1, "name": "L", "suppressed": true, "base": "b0000001", "sections": ["b0000009", "b000000q", "b000000s"], "ruled": true, "closed": true, "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000n", "type": "plane", "v": 1, "name": "P", "suppressed": true, "method": {"type": "normal_to_edge", "edge": "b0000001.box.Edge1", "at": 0.25}, "reversed": false, "material": "s355j216", "note": "N"}"#,
        r#"{"id": "b000000t", "type": "helix", "v": 1, "name": "H", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 5, "height": 20, "reversed": false}, "hand": "right", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 9, "vertices": 5}}"#,
        r#"{"id": "b000000v", "type": "helix_cut", "v": 1, "name": "H", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 1.5, "height": 30, "reversed": true}, "hand": "left", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 9, "vertices": 5}}"#,
        r#"{"id": "b000000w", "type": "sweep", "v": 1, "name": "W", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "path": "b000000a", "orientation": "follow", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
        r#"{"id": "b000000x", "type": "sweep_cut", "v": 1, "name": "W", "suppressed": true, "base": "b0000001", "sketch": "b0000009", "path": "b000000a", "orientation": "fixed", "material": "s355j216", "note": "N", "fingerprint": {"volume": 1, "area": 6, "faces": 6, "edges": 12, "vertices": 8}}"#,
    ];

    #[test]
    fn the_members_a_feature_may_leave_out_are_those_optional_members_names() {
        let mut sampled = BTreeSet::new();
        for text in FEATURES {
            let tree = super::super::json::read(text.as_bytes()).unwrap();
            feature(0, tree.clone()).unwrap();
            let Value::Object(members) = &tree.value else {
                panic!("{text}");
            };
            let type_name = members
                .iter()
                .find(|m| m.key == "type")
                .and_then(|m| m.value.value.as_str())
                .unwrap();
            sampled.insert(type_name.to_owned());
            // Each member the table names is one the sample has.
            for key in optional_members(type_name) {
                assert!(members.iter().any(|m| m.key == *key), "{type_name}'s {key}");
            }
            // Each member left out in turn: read only if the table (or a commit's
            // fingerprint) says it may be.
            for (i, member) in members.iter().enumerate() {
                let mut without = members.clone();
                without.remove(i);
                let reads = feature(
                    0,
                    Node {
                        at: tree.at,
                        value: Value::Object(without),
                    },
                )
                .is_ok();
                let optional = member.key == "fingerprint"
                    || member.key == "suppressed"
                    || optional_members(type_name).contains(&member.key.as_str());
                assert_eq!(reads, optional, "{type_name} without {}", member.key);
            }
        }
        let every: BTreeSet<String> = FEATURE_TYPES.iter().map(|t| (*t).to_owned()).collect();
        assert_eq!(sampled, every);
    }

    #[test]
    fn the_types_a_pattern_copies_are_those_whose_solid_is_copyable_and_no_others() {
        // M6's design and its port notes: a pattern or mirror copies a pad, pocket, revolve,
        // or groove (M6.2), a hole (M6.12), a loft or loft cut (M6.L3), a helix or helix cut
        // (Helix 3), and a sweep or sweep cut (M6.S4); nothing else.
        let want = [
            "pad",
            "pocket",
            "revolve",
            "groove",
            "helix",
            "helix_cut",
            "sweep",
            "sweep_cut",
            "hole",
            "loft",
            "loft_cut",
        ];
        assert_eq!(
            super::super::model::copyable_types().collect::<Vec<_>>(),
            want
        );
        for text in FEATURES {
            let read = feature(0, super::super::json::read(text.as_bytes()).unwrap()).unwrap();
            let type_name = read.operation.type_name();
            assert_eq!(
                read.operation.made().copyable(),
                want.contains(&type_name),
                "{type_name}"
            );
        }
    }

    #[test]
    fn the_schemas_copies_description_keeps_its_old_words_and_names_every_type_a_pattern_copies() {
        // The text agents read for `copies.features` names every type the gate takes there
        // (`copyable_types`, held to M6's design by the test above), each as prose writes it,
        // its underscore a space. A protected description may only gain sentences, its old
        // text a byte-for-byte prefix (Fable's ruling FQ4, 2026-12-18).
        let schema: serde_json::Value =
            serde_json::from_str(&crate::document::schema().unwrap()).unwrap();
        let variants = schema["$defs"]["Copies"]["oneOf"].as_array().unwrap();
        let features: Vec<&str> = variants
            .iter()
            .filter(|v| v["properties"]["type"]["const"] == "features")
            .map(|v| v["description"].as_str().unwrap())
            .collect();
        let [described] = features[..] else {
            panic!("one `features` variant, not {features:?}")
        };
        let old = "The tools of `features`, each a pad, pocket, revolve, or groove in the base's chain:\na set, read in any order and written sorted. A hole in the base's chain may be one\ntoo, its every hole copied in each instance. A loft or loft cut in the base's chain\nmay be one too. A sweep or sweep cut in the base's chain may be one too.";
        assert!(described.starts_with(old), "{described}");
        assert_eq!(
            described,
            format!("{old}\nA helix or helix cut in the base's chain may be one too.")
        );
        for word in super::super::model::copyable_types() {
            let prose = word.replace('_', " ");
            assert!(described.contains(&prose), "{prose}: {described}");
        }
    }

    #[test]
    fn an_extent_read_alone_is_the_one_its_feature_reads_and_refused_as_it_would_be() {
        use crate::document::read_extent;
        let mm = Length::from_nm;
        // Each kind's forms, alone and in a feature, the same.
        let cases = [
            (
                SketchFeature::Pad,
                "pad",
                r#"{"type": "two_sides", "length": 10, "length2": 4.5}"#,
                Extent::Pad(PadExtent::TwoSides {
                    length: mm(10_000_000),
                    length2: mm(4_500_000),
                }),
            ),
            (
                SketchFeature::Pocket,
                "pocket",
                r#"{"type": "through_all", "reversed": true}"#,
                Extent::Pocket(PocketExtent::ThroughAll { reversed: true }),
            ),
            (
                SketchFeature::Pocket,
                "pocket",
                r#"{"type": "symmetric", "length": 1.25e1}"#,
                Extent::Pocket(PocketExtent::Symmetric {
                    length: mm(12_500_000),
                }),
            ),
            (
                SketchFeature::Groove,
                "groove",
                r#"{"type": "symmetric", "angle": 90}"#,
                Extent::Turn(TurnExtent::Symmetric {
                    angle: Angle::parse("90").unwrap(),
                }),
            ),
        ];
        for (kind, word, text, expected) in cases {
            assert_eq!(read_extent(kind, text).unwrap(), expected, "{text}");
            let axis = if word == "groove" {
                r#""axis": "x_axis", "#
            } else {
                ""
            };
            let feature = format!(
                r#"{{"id": "b0000001", "type": "{word}", "v": 1, "name": "F", "base": "b0000002", "sketch": "b0000003", {axis}"extent": {text}}}"#
            );
            let read = super::feature(0, tree(feature.as_bytes()).unwrap()).unwrap();
            assert_eq!(read.operation.extent(), Some(expected), "{feature}");
        }
        // Refused as a feature's extent is: a pocket's form for a pad, a key a form hasn't, a
        // member missing, a length that isn't a number, and text that isn't JSON.
        let refused = [
            (
                SketchFeature::Pad,
                r#"{"type": "through_all", "reversed": false}"#,
                "extent.type",
            ),
            (
                SketchFeature::Pad,
                r#"{"type": "symmetric", "length": 1, "reversed": false}"#,
                "extent.reversed",
            ),
            (
                SketchFeature::Pad,
                r#"{"type": "two_sides", "length": 1}"#,
                "extent.length2",
            ),
            (
                SketchFeature::Revolve,
                r#"{"type": "one_side", "angle": "90", "reversed": false}"#,
                "extent.angle",
            ),
        ];
        for (kind, text, parameter) in refused {
            let error = read_extent(kind, text).unwrap_err();
            assert_eq!(error.code(), ErrorCode::InvalidInput, "{text}");
            assert_eq!(error.parameter(), Some(parameter), "{text}: {error:?}");
        }
        for text in [
            "",
            "{",
            "10",
            r#"{"type": "one_side", "length": 1, "reversed": false} 1"#,
        ] {
            assert_eq!(
                read_extent(SketchFeature::Pad, text).unwrap_err().code(),
                ErrorCode::InvalidInput,
                "{text:?}"
            );
        }
    }
}
