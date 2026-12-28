//! A `.silico` document: its types, read exactly from strict JSON and written back in
//! canonical form (ARCHITECTURE.md, Document model; docs/design/m2.1-document-format.md).
//! Reading checks each value on its own; whether features fit together, and the kernel can
//! make each, is the validation gate's ([`validate`]).

mod body_material;
pub mod chain;
mod decode;
mod diff;
mod draft;
pub(crate) mod field;
mod fingerprint;
mod hole;
mod index;
pub mod json;
mod material;
mod material_gate;
mod model;
mod parameter;
mod parameter_gate;
mod pattern;
mod pattern_gate;
mod plane;
mod quantity;
mod reach;
mod readers;
mod sketch;
pub mod sketch_edit;
mod sketch_gate;
pub mod suppression;
pub mod undo;
mod validate;
pub(crate) mod write;

pub(crate) use body_material::BodyMaterials;
pub use body_material::MaterialFrom;
pub(crate) use decode::{
    angle_suggestion, area_suggestion, field_name, length_suggestion, shown_number,
};

pub(crate) use decode::{new_parameter, optional_members, parameter_value, string, string_refused};
pub use diff::{
    Change, MaterialChange, ParameterChange, ParameterField, diff, diff_materials, diff_parameters,
    diff_until,
};
pub use draft::{MAX_DRAFT_NDEG, MIN_DRAFT_NDEG, NeutralPlane};
pub use fingerprint::{Difference, Fingerprint, MEASURE_DECIMALS, Measure};
pub use hole::{DepthTo, DrillPoint, HoleExtent, HoleHead};
pub(crate) use index::FeatureIndex;
#[cfg(test)]
pub(crate) use index::looked_up;
pub(crate) use material::{Held, MATERIAL_KEYS, in_material_order};
pub use material::{
    MAX_MATERIAL_NAME_BYTES, MAX_MATERIAL_TEXT_BYTES, MAX_MATERIALS, Material, MaterialId,
};
pub(crate) use model::TURN_BILLIONTHS;
pub use model::{
    Axis, ChamferSize, Document, ElementName, Extent, ExtentValue, FEATURE_TYPES, Feature,
    FeatureId, FeatureVersion, FormatVersion, HelixExtent, HelixHand, HelixTurns, ID_ALPHABET,
    ID_LENGTH, ItemId, Made, Name, NameField, NamingScheme, NmRatio, Operation, PadExtent,
    PocketExtent, Position, ShellDirection, ShellJoin, SketchFeature, SweepOrientation, TurnExtent,
    Units, copyable_types,
};
#[cfg(test)]
pub(crate) use model::{cloned, compared};
pub use parameter::{
    Decimal, DecimalError, MAX_NAME_BYTES, MAX_PARAMETERS, Parameter, ParameterKind,
    ParameterValue, parameter_keys, well_formed_name,
};
pub use parameter_gate::evaluate as evaluate_parameters;
pub(crate) use parameter_gate::{
    ANOTHER_NAME, judged as judged_parameters, misspelling, reservation,
};
pub use pattern::{
    AxisReference, Copies, DirectionReference, LinearDirection, LinearDistribution, MOST_INSTANCES,
    MirrorPlane, OriginAxis, OriginOrName, PatternFeature, PolarDistribution, Skipped,
    skipped_in_range,
};
pub(crate) use pattern::{sorted_features, sorted_skip};
pub(crate) use pattern_gate::TURN_NDEG;
pub use plane::{PlaneMethod, PlaneReference};
pub use quantity::{
    ANGLE_DECIMALS, Angle, Density, Expansion, LENGTH_DECIMALS, Length, MATERIAL_DECIMALS,
    NumberError, PROPORTION_DECIMALS, Proportion, Stress,
};
pub(crate) use quantity::{number_exponent, write_decimal};
pub(crate) use reach::written_features;
pub use reach::{Before, QuotedIds, net_reach, net_reach_but, with_users};
pub(crate) use readers::{Holder, readings, readings_of};
pub use readers::{READERS_LISTED, Reader, Readers};
pub use sketch::{
    AxisToken, CONSTRAINT_TYPES, Coordinate, DimensionValue, Direction, ElementId, ElementKind,
    FacePlane, FeaturePlane, Form, LineSide, OriginPlane, Plane, Reference, Sketch, SketchArc,
    SketchCircle, SketchConstraint, SketchLine, SketchPoint, TangentSide,
};
pub(crate) use sketch::{MemberPaths, member_id};
pub(crate) use sketch_gate::{
    CONSTRAINTS_COUNTED, SPLIT_THE_SKETCH, TWO_LINES_TANGENT, an_id_of_its_own,
    counted_constraints, id_held, nearest_ids, past_the_solver, repeats, too_small,
    with_candidates,
};
pub use sketch_gate::{MAX_ANGLE_DEGREES, MAX_REFERENCE_LENGTH};
pub use validate::{Checked, Invalid, MAX_DOCUMENT_HELIX_TURNS, PROBLEMS_LISTED, validate};
pub(crate) use validate::{takeable_pitch, takeable_turns};
pub(crate) use write::{sketch_elements, sketch_elements_shown};

use schemars::generate::SchemaSettings;

use crate::{Error, ErrorCode};

/// The document `bytes` hold, or an `invalid_input` error saying what's wrong and where.
/// A document whose canonical text would pass [`json::MAX_DOCUMENT_LEN`] is refused, as
/// `write` would refuse it, its stored fingerprints counted as `write` counts them (the
/// maintainer, 2026-10-21): a document that opens can always be written back as it is,
/// and what's written always opens. A save writes the fingerprints the rebuild measured
/// and the sketches as solved, which can take a document that opens past the limit; then
/// it's refused, as `write` refuses any document past it.
pub fn read(bytes: &[u8]) -> Result<Document, Error> {
    let _span = tracing::debug_span!("document_read", bytes = bytes.len()).entered();
    read_tree(decode::tree(bytes)?)
}

/// The reader's tree of `bytes` ([`json::read`]), or why they aren't a document's JSON, as
/// [`read`] says it.
pub(crate) fn tree(bytes: &[u8]) -> Result<json::Node, Error> {
    decode::tree(bytes)
}

/// The document the reader's tree `root` holds, read and refused as [`read`] reads and
/// refuses the text it's the tree of: so an edit made on a document's tree is read by the
/// one reader every file is.
pub(crate) fn read_tree(root: json::Node) -> Result<Document, Error> {
    let document = decode::decode_node(root)?;
    if fits(&document) {
        Ok(document)
    } else {
        Err(too_long(
            &document,
            "the document is too large for Silico to read",
        ))
    }
}

/// The extent `text` writes, of a feature of type `kind`, or why it isn't one: read as a
/// document's feature's `extent` is, so a client holding an extent's fields (the app's
/// dialog) has the [`Extent`] the core would read of them.
pub fn read_extent(kind: SketchFeature, text: &str) -> Result<Extent, Error> {
    decode::extent(kind, decode::tree(text.as_bytes())?)
}

/// The feature the reader's tree `node` holds, at `index` in the timeline, read as [`read`]
/// reads each of a document's features.
pub(crate) fn read_feature(index: usize, node: json::Node) -> Result<Feature, Error> {
    decode::feature(index, node)
}

/// The material the reader's tree `node` holds, read as [`read`] reads each of a document's
/// materials, its refusals' paths by its ID (`materials.s355j216.density`).
pub(crate) fn read_material(node: json::Node) -> Result<Material, Error> {
    decode::material(0, node, &mut material::MaterialKeys::default())
}

/// The material's ID the reader's tree `node` holds, read as [`read`] reads the document's
/// own `material`, the part's.
pub(crate) fn read_part_material(node: json::Node) -> Result<MaterialId, Error> {
    decode::material_reference(node, None)
}

/// The document's canonical text: the same document always writes the same bytes. Refused
/// if the text would be more than [`json::MAX_DOCUMENT_LEN`], as `read` would refuse it.
pub fn write(document: &Document) -> Result<String, Error> {
    let _span =
        tracing::debug_span!("document_write", features = document.features.len()).entered();
    write::write(document, json::MAX_DOCUMENT_LEN)
        .map_err(|write::TooLong| too_long(document, "the document is too large to write"))
}

/// One feature's canonical text, as the document's canonical form writes it, but not
/// indented and with no newline after it: a value, as a command's result gives it. Refused,
/// as `write` refuses a document, if it would be more than [`json::MAX_DOCUMENT_LEN`]: a
/// feature of a document that was read never is, since the document's text holds it.
pub fn write_feature(feature: &Feature) -> Result<String, Error> {
    let limit = json::MAX_DOCUMENT_LEN;
    write::feature_text(feature, limit).map_err(|write::TooLong| {
        Error::new(
            ErrorCode::InvalidInput,
            format!(
                "the feature is too large to write: its canonical text would be more than the {limit} bytes a document may be"
            ),
        )
        .with_feature(feature.id.as_str())
        .with_suggestion(smaller(feature))
    })
}

/// One material's canonical text, on one line, as the document's canonical form writes it. A
/// material of a document that was read always fits, since the document's text holds it.
pub(crate) fn write_material(material: &Material) -> Result<String, Error> {
    write::material_text(material, json::MAX_DOCUMENT_LEN).map_err(|write::TooLong| {
        Error::bug(format!(
            "material {} is longer than the document that holds it",
            material.id
        ))
    })
}

/// Whether the document's canonical text is within [`json::MAX_DOCUMENT_LEN`]: whether it
/// can be written, counted without writing it.
pub(crate) fn fits(document: &Document) -> bool {
    write::fits(document, json::MAX_DOCUMENT_LEN)
}

/// The gate's first refusal of an edit's result `edited`, said as the edit's refusal:
/// "{`doing`} would leave a sketch the gate refuses: {the gate's message}", naming `leading`
/// and then what the gate names, each once; `Ok` if the gate takes it. The sketch edits
/// place points by ID and extend moves one, so what they leave by value is the gate's to
/// find.
pub(crate) fn refused_by_gate(
    edited: &Sketch,
    doing: &str,
    mut leading: Vec<String>,
    parameter: &str,
    suggestion: &str,
) -> Result<(), Error> {
    let Some(problem) = sketch_problems(edited).into_iter().next() else {
        return Ok(());
    };
    for e in problem.elements() {
        if !leading.contains(e) {
            leading.push(e.clone());
        }
    }
    Err(Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{doing} would leave a sketch the gate refuses: {}",
            problem.message()
        ),
    )
    .with_elements(leading)
    .with_parameter(parameter.to_owned())
    .with_suggestion(suggestion.to_owned()))
}

/// What the gate refuses of `sketch` on its own (`sketch_gate`): M3.4 checks a solve's
/// result as its file would hold it, so a save never writes what the gate refuses.
pub(crate) fn sketch_problems(sketch: &Sketch) -> Vec<Error> {
    let refuse = |parameter: &str, message: String, suggestion: String| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_parameter(parameter)
            .with_suggestion(suggestion)
    };
    let mut problems = Vec::new();
    sketch_gate::check(sketch, &refuse, &mut |error| problems.push(error));
    problems
}

/// A document whose canonical text would pass the limit, naming the first feature (in
/// timeline order) whose own text is more than half the limit, if one is: it alone is
/// most of the text.
fn too_long(document: &Document, what: &str) -> Error {
    let limit = json::MAX_DOCUMENT_LEN;
    let error = Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{what}: its canonical text would be more than the {limit} bytes a document may be"
        ),
    );
    let large = document
        .features
        .iter()
        .find(|f| !write::feature_fits(f, limit / 2));
    match large {
        Some(feature) => error
            .with_feature(feature.id.as_str())
            .with_suggestion(smaller(feature)),
        None => error.with_suggestion(
            "make it smaller: fewer features, smaller sketches, fewer edges named, or shorter \
             names and notes",
        ),
    }
}

/// How to make `feature`'s text shorter: by what can make it large, every type saying, so a
/// new one has to.
fn smaller(feature: &Feature) -> &'static str {
    match feature.operation {
        Operation::Sketch(_) => "make this sketch smaller: split it into several sketches",
        Operation::Fillet { .. } | Operation::Chamfer { .. } => {
            "name fewer edges, or shorten this feature's name or note"
        }
        Operation::Shell { .. } => "remove fewer faces, or shorten this feature's name or note",
        Operation::Draft { .. } => "draft fewer faces, or shorten this feature's name or note",
        Operation::Plane { .. } => "shorten this plane's names, its name, or its note",
        Operation::Loft { .. } | Operation::LoftCut { .. } => {
            "loft fewer sections, or shorten this feature's name or note"
        }
        Operation::LinearPattern { .. } | Operation::PolarPattern { .. } => {
            "skip fewer instances, or shorten this feature's name or note"
        }
        Operation::Box { .. }
        | Operation::Cylinder { .. }
        | Operation::Sphere { .. }
        | Operation::Cone { .. }
        | Operation::Torus { .. }
        | Operation::Fuse { .. }
        | Operation::Cut { .. }
        | Operation::Common { .. }
        | Operation::Pad { .. }
        | Operation::Pocket { .. }
        | Operation::Revolve { .. }
        | Operation::Groove { .. }
        | Operation::Helix { .. }
        | Operation::HelixCut { .. }
        | Operation::Sweep { .. }
        | Operation::SweepCut { .. }
        | Operation::Mirror { .. }
        | Operation::Hole { .. } => "make this feature's name or note shorter",
    }
}

/// The JSON Schema of a document (draft 2020-12), as agents get it. The reader is the
/// authority where a schema can't say enough: a seventh decimal, a key written twice.
pub fn schema() -> Result<String, Error> {
    schema_text(&schema_value_of::<Document>(), "the document")
}

/// The JSON Schema of `T` (draft 2020-12), every object's keys sorted: the document's, and
/// the command API's (`command::wire::snapshot_value`). With no `format` keyword anywhere:
/// schemars names a Rust integer's or float's type in `format` (`uint64`, `uint32`,
/// `double`), which JSON Schema doesn't define (its formats are all strings', and Silico's
/// strings have none), so strict validators warn of each (Ajv, the MCP SDKs': one warning
/// for each such field a `tools/list` names). Each bound is its field's own `range`.
pub(crate) fn schema_value_of<T: schemars::JsonSchema>() -> serde_json::Value {
    let schema = SchemaSettings::draft2020_12()
        .with_transform(schemars::transform::RecursiveTransform(
            |schema: &mut schemars::Schema| {
                schema.remove("format");
            },
        ))
        .into_generator()
        .into_root_schema_for::<T>();
    sorted(schema.as_value())
}

/// `schema` as the protected snapshots hold it: its keys sorted, pretty, with a trailing
/// newline. `what` names it for the error a schema that couldn't be written gives.
pub(crate) fn schema_text(schema: &serde_json::Value, what: &str) -> Result<String, Error> {
    contract_text(schema, &format!("{what}'s schema"))
}

/// `value` as every protected contract file holds its value (the core's snapshots, MCP's
/// `tools.json`): its keys sorted, pretty, with a trailing newline. `what` names it for
/// the error a value that couldn't be written gives.
pub fn contract_text(value: &serde_json::Value, what: &str) -> Result<String, Error> {
    serde_json::to_string_pretty(&sorted(value))
        .map(|text| text + "\n")
        .map_err(|e| Error::bug(format!("{what} couldn't be written")).with_cause(e.to_string()))
}

/// `value` with every object's keys in sorted order. serde_json keeps an object's keys in
/// the order they were added when a crate in the build turns on its `preserve_order`
/// feature, and sorts them otherwise: sorting here makes the schema (and MCP's tool list)
/// the same either way.
pub fn sorted(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<_> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            serde_json::Value::Object(
                entries
                    .into_iter()
                    .map(|(k, v)| (k.clone(), sorted(v)))
                    .collect(),
            )
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(sorted).collect())
        }
        other => other.clone(),
    }
}
