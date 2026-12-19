//! The fields of a feature that take an expression (docs/design/m7.0-parameters.md, section
//! 3.2): which they are, an expression read from one, and its value worked out over the
//! document's parameters and rounded into the field (section 2.7).
//!
//! The reader keeps each expression beside the feature ([`Feature::expressions`], by its
//! field's path) and leaves the field at 0 until the gate works it out; the gate puts each
//! value it works out in its field, so what it passes holds numbers alone (section 5.1),
//! and the writer writes each expression back in place of its field's number.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::hole::{DrillPoint, HoleExtent, HoleHead};
use super::json::{Member, Node, Value};
use super::model::{
    Document, Feature, HelixExtent, Operation, PadExtent, PocketExtent, TurnExtent,
};
use super::parameter::{ExpressionText, Parameter};
use super::parameter_gate;
use super::pattern::{LinearDistribution, PolarDistribution};
use super::plane::PlaneMethod;
use super::quantity::{Angle, Length, Proportion};
use crate::error::{Error, ErrorCode};
use crate::expr::{Expression, Field, Quantity, Scope, Settled};

/// Each feature type's fields that take an expression, by path (`*` an array's item), and
/// what each holds (section 3.2): in the order the file writes them.
const FIELDS: &[(&str, &str, Field)] = &[
    ("box", "position.*", Field::Length),
    ("box", "length", Field::Length),
    ("box", "width", Field::Length),
    ("box", "height", Field::Length),
    ("cylinder", "position.*", Field::Length),
    ("cylinder", "radius", Field::Length),
    ("cylinder", "height", Field::Length),
    ("sphere", "position.*", Field::Length),
    ("sphere", "radius", Field::Length),
    ("cone", "position.*", Field::Length),
    ("cone", "radius1", Field::Length),
    ("cone", "radius2", Field::Length),
    ("cone", "height", Field::Length),
    ("torus", "position.*", Field::Length),
    ("torus", "radius1", Field::Length),
    ("torus", "radius2", Field::Length),
    ("fillet", "radius", Field::Length),
    ("chamfer", "size.distance", Field::Length),
    ("pad", "extent.length", Field::Length),
    ("pad", "extent.length2", Field::Length),
    ("pocket", "extent.length", Field::Length),
    ("pocket", "extent.length2", Field::Length),
    ("revolve", "extent.angle", Field::Angle),
    ("groove", "extent.angle", Field::Angle),
    (
        "linear_pattern",
        "directions.*.distribution.length",
        Field::Length,
    ),
    ("linear_pattern", "directions.*.count", Field::Count),
    ("polar_pattern", "distribution.angle", Field::Angle),
    ("polar_pattern", "count", Field::Count),
    ("shell", "thickness", Field::Length),
    ("draft", "angle", Field::Angle),
    ("hole", "diameter", Field::Length),
    ("hole", "head.diameter", Field::Length),
    ("hole", "head.depth", Field::Length),
    ("hole", "head.angle", Field::Angle),
    ("hole", "extent.depth", Field::Length),
    ("hole", "extent.drill_point.angle", Field::Angle),
    ("plane", "method.distance", Field::Length),
    ("plane", "method.angle", Field::Angle),
    ("plane", "method.at", Field::Proportion),
    ("helix", "extent.pitch", Field::Length),
    ("helix", "extent.height", Field::Length),
    ("helix", "extent.turns", Field::Proportion),
    ("helix_cut", "extent.pitch", Field::Length),
    ("helix_cut", "extent.height", Field::Length),
    ("helix_cut", "extent.turns", Field::Proportion),
];

/// What the field at `path` of a feature of type `type_name` holds, if it takes an
/// expression.
pub(crate) fn kind(type_name: &str, path: &str) -> Option<Field> {
    FIELDS
        .iter()
        .find(|(of, pattern, _)| *of == type_name && matches(pattern, path))
        .map(|&(_, _, kind)| kind)
}

/// Whether `path` is one `pattern` names: segment for segment, `*` an array's place (from 0,
/// with no leading zero).
fn matches(pattern: &str, path: &str) -> bool {
    let mut segments = path.split('.');
    for want in pattern.split('.') {
        let Some(segment) = segments.next() else {
            return false;
        };
        let fits = if want == "*" {
            !segment.is_empty()
                && segment.bytes().all(|b| b.is_ascii_digit())
                && (segment == "0" || !segment.starts_with('0'))
        } else {
            want == segment
        };
        if !fits {
            return false;
        }
    }
    segments.next().is_none()
}

/// An expression as a feature keeps it: its canonical text if it reads, and as given if it
/// doesn't, so the gate refuses it as it was written (section 3.3).
pub(crate) fn stored(text: &str) -> String {
    match Expression::parse(text) {
        Ok(expression) => expression.canonical().to_owned(),
        Err(_) => text.to_owned(),
    }
}

/// Each `"=…"` string in a field of a feature of type `type_name` that takes an expression,
/// among `members` (the feature's), by its path, as [`stored`] keeps it; each left as the
/// number 0 for the reader, which reads it as the field's number, until the gate works it
/// out. Any other string is left for the reader to refuse, by the field's kind.
pub(super) fn mark(type_name: &str, members: &mut [Member]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for (of, pattern, _) in FIELDS {
        if *of != type_name {
            continue;
        }
        let mut segments = pattern.split('.');
        let Some(first) = segments.next() else {
            continue;
        };
        let rest: Vec<&str> = segments.collect();
        if let Some(member) = members.iter_mut().find(|member| member.key == first) {
            mark_in(&mut member.value, &rest, first.to_owned(), &mut found);
        }
    }
    found
}

/// [`mark`] under `node`, the field at `path`, `segments` the rest of the pattern.
fn mark_in(node: &mut Node, segments: &[&str], path: String, found: &mut BTreeMap<String, String>) {
    match segments.split_first() {
        None => {
            if let Value::String(text) = &node.value
                && text.starts_with('=')
            {
                found.insert(path, stored(text));
                node.value = Value::Number("0".to_owned());
            }
        }
        Some((&"*", rest)) => {
            if let Value::Array(items) = &mut node.value {
                for (i, item) in items.iter_mut().enumerate() {
                    mark_in(item, rest, format!("{path}.{i}"), found);
                }
            }
        }
        Some((key, rest)) => {
            if let Value::Object(members) = &mut node.value
                && let Some(member) = members.iter_mut().find(|member| member.key == *key)
            {
                mark_in(&mut member.value, rest, format!("{path}.{key}"), found);
            }
        }
    }
}

/// A field's value, of its kind, as the document holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    Length(Length),
    Angle(Angle),
    Proportion(Proportion),
    Count(u32),
}

impl std::fmt::Display for Held {
    /// As the document writes it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Held::Length(length) => length.fmt(f),
            Held::Angle(angle) => angle.fmt(f),
            Held::Proportion(proportion) => proportion.fmt(f),
            Held::Count(count) => count.fmt(f),
        }
    }
}

/// The field at `path` of `operation` set to `value`, if it has that field and the field
/// is of `value`'s kind: whether it was.
pub(crate) fn set(operation: &mut Operation, path: &str, value: Held) -> bool {
    match (slot(operation, path), value) {
        (Some(Slot::Length(field)), Held::Length(value)) => *field = value,
        (Some(Slot::Angle(field)), Held::Angle(value)) => *field = value,
        (Some(Slot::Proportion(field)), Held::Proportion(value)) => *field = value,
        (Some(Slot::Count(field)), Held::Count(value)) => *field = value,
        _ => return false,
    }
    true
}

/// `operation` with each field an expression is kept for at 0, as the reader leaves it: so
/// two features that write the same text compare equal whether the gate has worked their
/// expressions out or not.
pub(crate) fn unset<'a>(
    operation: &Operation,
    expressions: impl IntoIterator<Item = &'a String>,
) -> Operation {
    let mut operation = operation.clone();
    for path in expressions {
        match slot(&mut operation, path) {
            Some(Slot::Length(field)) => *field = Length::default(),
            Some(Slot::Angle(field)) => *field = Angle::default(),
            Some(Slot::Proportion(field)) => *field = Proportion::default(),
            Some(Slot::Count(field)) => *field = 0,
            None => {}
        }
    }
    operation
}

/// A field of a feature that takes an expression, to set.
enum Slot<'a> {
    Length(&'a mut Length),
    Angle(&'a mut Angle),
    Proportion(&'a mut Proportion),
    Count(&'a mut u32),
}

/// The field at `path` of `operation`, if it's one that takes an expression ([`FIELDS`])
/// and the operation has it in the form it's in.
fn slot<'a>(operation: &'a mut Operation, path: &str) -> Option<Slot<'a>> {
    use Slot::{Angle as A, Count as C, Length as L, Proportion as P};
    let position = |position: &'a mut [Length; 3], path: &str| {
        let i: usize = path.strip_prefix("position.")?.parse().ok()?;
        position.get_mut(i).map(L)
    };
    Some(match operation {
        Operation::Box {
            position: at,
            length,
            width,
            height,
        } => match path {
            "length" => L(length),
            "width" => L(width),
            "height" => L(height),
            _ => return position(at, path),
        },
        Operation::Cylinder {
            position: at,
            radius,
            height,
        } => match path {
            "radius" => L(radius),
            "height" => L(height),
            _ => return position(at, path),
        },
        Operation::Sphere {
            position: at,
            radius,
        } => match path {
            "radius" => L(radius),
            _ => return position(at, path),
        },
        Operation::Cone {
            position: at,
            radius1,
            radius2,
            height,
        } => match path {
            "radius1" => L(radius1),
            "radius2" => L(radius2),
            "height" => L(height),
            _ => return position(at, path),
        },
        Operation::Torus {
            position: at,
            radius1,
            radius2,
        } => match path {
            "radius1" => L(radius1),
            "radius2" => L(radius2),
            _ => return position(at, path),
        },
        Operation::Fillet { radius, .. } if path == "radius" => L(radius),
        Operation::Chamfer { size, .. } if path == "size.distance" => L(&mut size.distance),
        Operation::Pad { extent, .. } => match (extent, path) {
            (
                PadExtent::OneSide { length, .. }
                | PadExtent::Symmetric { length }
                | PadExtent::TwoSides { length, .. },
                "extent.length",
            ) => L(length),
            (PadExtent::TwoSides { length2, .. }, "extent.length2") => L(length2),
            _ => return None,
        },
        Operation::Pocket { extent, .. } => match (extent, path) {
            (
                PocketExtent::OneSide { length, .. }
                | PocketExtent::Symmetric { length }
                | PocketExtent::TwoSides { length, .. },
                "extent.length",
            ) => L(length),
            (PocketExtent::TwoSides { length2, .. }, "extent.length2") => L(length2),
            _ => return None,
        },
        Operation::Revolve { extent, .. } | Operation::Groove { extent, .. }
            if path == "extent.angle" =>
        {
            match extent {
                TurnExtent::OneSide { angle, .. } | TurnExtent::Symmetric { angle } => A(angle),
            }
        }
        Operation::LinearPattern { directions, .. } => {
            let rest = path.strip_prefix("directions.")?;
            let (i, field) = rest.split_once('.')?;
            let direction = directions.get_mut(i.parse::<usize>().ok()?)?;
            match field {
                "count" => C(&mut direction.count),
                "distribution.length" => match &mut direction.distribution {
                    LinearDistribution::Extent { length }
                    | LinearDistribution::Spacing { length } => L(length),
                },
                _ => return None,
            }
        }
        Operation::PolarPattern {
            distribution,
            count,
            ..
        } => match path {
            "count" => C(count),
            "distribution.angle" => match distribution {
                PolarDistribution::Extent { angle } | PolarDistribution::Spacing { angle } => {
                    A(angle)
                }
            },
            _ => return None,
        },
        Operation::Shell { thickness, .. } if path == "thickness" => L(thickness),
        Operation::Draft { angle, .. } if path == "angle" => A(angle),
        Operation::Hole {
            diameter,
            head,
            extent,
            ..
        } => match (path, head, extent) {
            ("diameter", _, _) => L(diameter),
            (
                "head.diameter",
                HoleHead::Counterbore { diameter, .. } | HoleHead::Countersink { diameter, .. },
                _,
            ) => L(diameter),
            ("head.depth", HoleHead::Counterbore { depth, .. }, _) => L(depth),
            ("head.angle", HoleHead::Countersink { angle, .. }, _) => A(angle),
            ("extent.depth", _, HoleExtent::Blind { depth, .. }) => L(depth),
            (
                "extent.drill_point.angle",
                _,
                HoleExtent::Blind {
                    drill_point: DrillPoint::Angle { angle, .. },
                    ..
                },
            ) => A(angle),
            _ => return None,
        },
        Operation::Plane { method, .. } => match (path, method) {
            ("method.distance", PlaneMethod::Offset { distance, .. }) => L(distance),
            ("method.angle", PlaneMethod::Angle { angle, .. }) => A(angle),
            ("method.at", PlaneMethod::NormalToEdge { at, .. }) => P(at),
            _ => return None,
        },
        Operation::Helix { extent, .. } | Operation::HelixCut { extent, .. } => {
            match (path, extent) {
                (
                    "extent.pitch",
                    HelixExtent::PitchHeight { pitch, .. } | HelixExtent::PitchTurns { pitch, .. },
                ) => L(pitch),
                (
                    "extent.height",
                    HelixExtent::PitchHeight { height, .. }
                    | HelixExtent::HeightTurns { height, .. },
                ) => L(height),
                (
                    "extent.turns",
                    HelixExtent::PitchTurns { turns, .. } | HelixExtent::HeightTurns { turns, .. },
                ) => P(turns),
                _ => return None,
            }
        }
        _ => return None,
    })
}

/// What a field's expression came to (section 4.3).
#[derive(Debug, Clone)]
pub(crate) enum Outcome {
    /// Its value, rounded into the field, and its value before rounding, which a refusal of
    /// the field's own range quotes, with the parameters it read: its cause, none if it read
    /// none.
    Settled { value: Held, cause: Option<String> },
    /// Refused, naming neither the feature nor the field: their caller's to add.
    Refused(Error),
    /// It reads a parameter that has no value, whose own refusal says why.
    Unread,
}

/// The document's parameters as the expressions of its features read them: every name, and
/// the values worked out, by name.
struct Values<'a> {
    names: Vec<&'a str>,
    known: BTreeSet<&'a str>,
    values: BTreeMap<&'a str, Quantity>,
}

impl Scope for Values<'_> {
    fn names(&self) -> Vec<&str> {
        self.names.clone()
    }

    fn value(&self, name: &str) -> Option<Quantity> {
        self.values.get(name).copied()
    }
}

/// What each expression of each of `document`'s features came to, over `values`, the
/// parameters' values as the gate worked them out (those with none left out): a list for
/// each feature, in timeline order, each expression by its path, in the order of its paths.
pub(crate) fn settle(
    document: &Document,
    values: &[(String, Quantity)],
) -> Vec<Vec<(String, Outcome)>> {
    let names = names(&document.parameters);
    let scope = Values {
        known: names.iter().copied().collect(),
        names,
        values: values
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect(),
    };
    document
        .features
        .iter()
        .map(|feature| {
            feature
                .expressions
                .iter()
                .map(|(path, text)| (path.clone(), outcome(feature, path, text, &scope)))
                .collect()
        })
        .collect()
}

/// Each of `document`'s features' fields that hold an expression, by path, and its value if
/// it has one, as the gate would work it out: what an edit's reach compares (section 5.2).
/// A list for each feature, in timeline order; none for a feature with no expression.
pub(crate) fn values(document: &Document) -> Vec<Vec<(String, Option<Held>)>> {
    if document.features.iter().all(|f| f.expressions.is_empty()) {
        return vec![Vec::new(); document.features.len()];
    }
    let evaluated: Vec<(String, Quantity)> = document
        .parameters
        .iter()
        .zip(parameter_gate::evaluate(&document.parameters))
        .filter_map(|(parameter, value)| value.map(|value| (parameter.name.clone(), value)))
        .collect();
    settle(document, &evaluated)
        .into_iter()
        .map(|outcomes| {
            outcomes
                .into_iter()
                .map(|(path, outcome)| {
                    let value = match outcome {
                        Outcome::Settled { value, .. } => Some(value),
                        Outcome::Refused(_) | Outcome::Unread => None,
                    };
                    (path, value)
                })
                .collect()
        })
        .collect()
}

/// `features` with each value `outcomes` gives (as [`settle`] gives them, in timeline order)
/// in its field; none if no feature holds an expression. A field whose expression gave no
/// value keeps the reader's 0, which the gate says nothing of.
pub(crate) fn substituted(
    features: &[Feature],
    outcomes: &[Vec<(String, Outcome)>],
) -> Option<Vec<Feature>> {
    if outcomes.iter().all(Vec::is_empty) {
        return None;
    }
    let mut features = features.to_vec();
    for (feature, outcomes) in features.iter_mut().zip(outcomes) {
        for (path, outcome) in outcomes {
            if let Outcome::Settled { value, .. } = outcome {
                set(&mut feature.operation, path, *value);
            }
        }
    }
    Some(features)
}

/// Every parameter's name, in list order.
fn names(parameters: &[Parameter]) -> Vec<&str> {
    parameters.iter().map(|p| p.name.as_str()).collect()
}

/// What `text`, the expression `feature` keeps for its field at `path`, comes to over
/// `scope` (sections 2.7, 4.3).
fn outcome(feature: &Feature, path: &str, text: &str, scope: &Values<'_>) -> Outcome {
    let type_name = feature.operation.type_name();
    let Some(kind) = kind(type_name, path) else {
        // The reader keeps expressions only for fields that take one.
        return Outcome::Refused(
            Error::new(
                ErrorCode::Internal,
                format!("{path} of a {type_name} takes no expression, but holds one"),
            )
            .with_suggestion(crate::worker::SILICO_BUG),
        );
    };
    let expression = match Expression::parse(text) {
        Ok(expression) => expression,
        Err(error) => return Outcome::Refused(error),
    };
    let read = expression.names();
    if let Some(name) = read.iter().find(|name| !scope.known.contains(*name)) {
        return Outcome::Refused(expression.broken(name, scope));
    }
    if read.iter().any(|name| scope.value(name).is_none()) {
        return Outcome::Unread;
    }
    let quantity = match expression.evaluate_as(scope, kind, path) {
        Ok(quantity) => quantity,
        Err(error) => return Outcome::Refused(error),
    };
    let settled = match expression.round(quantity, scope, kind, path) {
        Ok(settled) => settled,
        Err(error) => return Outcome::Refused(error),
    };
    let cause = expression.cause_after(quantity, scope);
    let value = match settled {
        Settled::Length(length) => Held::Length(length),
        Settled::Angle(angle) => Held::Angle(angle),
        Settled::Proportion(proportion) => Held::Proportion(proportion),
        Settled::Count(count) => match u32::try_from(count) {
            Ok(count) => Held::Count(count),
            Err(_) => {
                let error = if count < 0 {
                    // Below what a count may be: the field's own refusal, as of a count of 0.
                    let (message, suggestion) =
                        super::pattern_gate::too_few_words(type_name, path, count);
                    Error::new(ErrorCode::InvalidInput, message).with_suggestion(suggestion)
                } else {
                    Error::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "{} is {quantity}, beyond what {path} can hold",
                            expression.quoted()
                        ),
                    )
                };
                return Outcome::Refused(match cause {
                    Some(cause) => error.with_cause(cause),
                    None => error,
                });
            }
        },
        // A feature's field holds no bare number.
        Settled::Number(_) => {
            return Outcome::Refused(
                Error::new(
                    ErrorCode::Internal,
                    format!("{path} of a {type_name} was worked out as a number with no kind"),
                )
                .with_suggestion(crate::worker::SILICO_BUG),
            );
        }
    };
    Outcome::Settled { value, cause }
}

/// A length field's schema (docs/design/m7.0-parameters.md, section 11): a length, or an
/// expression giving one. A document's fields alone take it: a request's or a result's length
/// is a number.
pub(crate) struct LengthField;

impl JsonSchema for LengthField {
    fn schema_name() -> Cow<'static, str> {
        "LengthField".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let (number, expression) = (
            generator.subschema_for::<Length>(),
            generator.subschema_for::<ExpressionText>(),
        );
        json_schema!({
            "description": "A length in millimetres, or an expression giving one.",
            "oneOf": [number, expression]
        })
    }
}

/// An angle field's schema, as [`LengthField`]'s.
pub(crate) struct AngleField;

impl JsonSchema for AngleField {
    fn schema_name() -> Cow<'static, str> {
        "AngleField".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let (number, expression) = (
            generator.subschema_for::<Angle>(),
            generator.subschema_for::<ExpressionText>(),
        );
        json_schema!({
            "description": "An angle in degrees, or an expression giving one.",
            "oneOf": [number, expression]
        })
    }
}

/// A proportion field's schema, as [`LengthField`]'s.
pub(crate) struct ProportionField;

impl JsonSchema for ProportionField {
    fn schema_name() -> Cow<'static, str> {
        "ProportionField".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let (number, expression) = (
            generator.subschema_for::<Proportion>(),
            generator.subschema_for::<ExpressionText>(),
        );
        json_schema!({
            "description": "A proportion, or an expression giving a number with no unit.",
            "oneOf": [number, expression]
        })
    }
}

/// A pattern's count's schema: a whole number from 1 to 1,000 (the instances, the original
/// included), or an expression giving one, as [`LengthField`]'s.
pub(crate) struct CountField;

impl JsonSchema for CountField {
    fn schema_name() -> Cow<'static, str> {
        "CountField".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let expression = generator.subschema_for::<ExpressionText>();
        json_schema!({
            "description": "A count, or an expression giving a whole number with no unit.",
            "oneOf": [{"maximum": 1000, "minimum": 1, "type": "integer"}, expression]
        })
    }
}
