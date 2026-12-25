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
pub(crate) use super::parameter::ExpressionText;
use super::parameter::Parameter;
use super::parameter_gate::{self, Known};
use super::pattern::{LinearDistribution, PolarDistribution};
use super::plane::PlaneMethod;
use super::quantity::{Angle, Length, Proportion};
use super::sketch::{DimensionValue, ElementKind, Form, MemberPaths, Sketch, member_id};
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

/// One operation's fields that take an expression, each found by its path: a sketch's
/// dimensions by their places, worked out once ([`DimensionPlaces`]), so finding each of a
/// sketch's expressions costs a lookup, never a walk of the sketch.
pub(crate) struct Fields<'o> {
    operation: &'o Operation,
    places: Option<DimensionPlaces>,
}

impl<'o> Fields<'o> {
    pub(crate) fn of(operation: &'o Operation) -> Self {
        let places = match operation {
            Operation::Sketch(sketch) => Some(DimensionPlaces::of(sketch)),
            _ => None,
        };
        Fields { operation, places }
    }

    /// What the field at `path` holds, if it takes an expression: one of [`FIELDS`], or a
    /// sketch's driving dimension's `value` (section 3.2).
    pub(crate) fn kind(&self, path: &str) -> Option<Field> {
        if let (Operation::Sketch(sketch), Some(places)) = (self.operation, &self.places) {
            return sketch
                .constraints
                .get(places.place(path)?)
                .and_then(|c| dimension_kind(&c.form));
        }
        let type_name = self.operation.type_name();
        FIELDS
            .iter()
            .find(|(of, pattern, _)| *of == type_name && matches(pattern, path))
            .map(|&(_, _, kind)| kind)
    }
}

/// What a sketch's constraint's `value` holds if it takes an expression: a driving
/// dimension's length or angle (section 3.2); a reference dimension's value is the solve's.
/// The forms that are dimensions are [`Form::driving`]'s.
fn dimension_kind(form: &Form) -> Option<Field> {
    match (form.driving(), form) {
        (Some(true), Form::Angle { .. }) => Some(Field::Angle),
        (Some(true), _) => Some(Field::Length),
        _ => None,
    }
}

/// Where each of a sketch's constraints' `value` is in its list, by the value's path
/// (`constraints.<id>.value`, or `constraints.<i>.value` for one named by its place,
/// [`MemberPaths`]): the sketch's paths worked out once, each then a lookup.
pub(crate) struct DimensionPlaces(BTreeMap<String, usize>);

impl DimensionPlaces {
    pub(crate) fn of(sketch: &Sketch) -> Self {
        DimensionPlaces(
            MemberPaths::of(sketch)
                .list(ElementKind::Constraint)
                .iter()
                .enumerate()
                .map(|(place, named)| (format!("{}.value", named.path), place))
                .collect(),
        )
    }

    /// The place of the constraint whose `value` `path` is.
    pub(crate) fn place(&self, path: &str) -> Option<usize> {
        self.0.get(path).copied()
    }
}

/// The type words of a sketch's dimensions, whose `value` a driving one takes an expression
/// in (section 3.2).
const DIMENSIONS: [&str; 8] = [
    "length",
    "distance",
    "distance_x",
    "distance_y",
    "point_line_distance",
    "angle",
    "radius",
    "diameter",
];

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

/// `feature`'s expressions, each by its field's path, in the order the document writes the
/// fields (`diff`'s): a list's items by place (`directions.2` before `directions.10`, which
/// their paths sort the other way), each item's fields together; and a sketch's dimensions by
/// their constraints' IDs, as its constraints are written.
pub(super) fn as_written(feature: &Feature) -> Vec<(&str, &str)> {
    let mut expressions: Vec<(&str, &str)> = feature
        .expressions
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let type_name = feature.operation.type_name();
    // A sketch's are its constraints' (`constraints.<id>.value`), in ID order as they are.
    if type_name != "sketch" {
        expressions.sort_by_cached_key(|(path, _)| written_at(type_name, path));
    }
    expressions
}

/// Where the document writes the field at `path` of a feature of type `type_name` among the
/// fields that take an expression: the place in [`FIELDS`] of the first field of the member
/// it's in, then each list place on its path, then its own field's place in [`FIELDS`].
fn written_at(type_name: &str, path: &str) -> (usize, Vec<usize>, usize) {
    let member = |path: &str| path.split('.').next().map(str::to_owned);
    let place = |is: &dyn Fn(&str) -> bool| {
        FIELDS
            .iter()
            .position(|(of, pattern, _)| *of == type_name && is(pattern))
            .unwrap_or(FIELDS.len())
    };
    (
        place(&|pattern| member(pattern) == member(path)),
        path.split('.').filter_map(|s| s.parse().ok()).collect(),
        place(&|pattern| matches(pattern, path)),
    )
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
    if type_name == "sketch" {
        return mark_dimensions(members);
    }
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

/// [`mark`] of a sketch's members: each driving dimension's `value` holding an expression,
/// by the path the reader names it by (`constraints.<id>.value`, [`MemberPaths`], counted
/// over every list in the format's order as the reader counts them). A reference
/// dimension's is left for the reader to refuse: its value is the solve's.
fn mark_dimensions(members: &mut [Member]) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut paths = MemberPaths::default();
    for kind in ElementKind::ALL {
        let Some(list) = members.iter_mut().find(|member| member.key == kind.list()) else {
            continue;
        };
        let Value::Array(items) = &mut list.value.value else {
            continue;
        };
        for (i, item) in items.iter_mut().enumerate() {
            let named = paths.next(kind, i, member_id(item).as_ref());
            if kind != ElementKind::Constraint {
                continue;
            }
            let Value::Object(fields) = &mut item.value else {
                continue;
            };
            let is = |key: &str, want: &Value| {
                fields
                    .iter()
                    .any(|field| field.key == key && field.value.value == *want)
            };
            let dimension = DIMENSIONS
                .iter()
                .any(|word| is("type", &Value::String((*word).to_owned())));
            if !dimension || !is("driving", &Value::Bool(true)) {
                continue;
            }
            if let Some(value) = fields.iter_mut().find(|field| field.key == "value") {
                mark_in(
                    &mut value.value,
                    &[],
                    format!("{}.value", named.path),
                    &mut found,
                );
            }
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
/// `places` is the operation's sketch's ([`DimensionPlaces`]), worked out once for all its
/// fields: a sketch's dimension is found by them alone, none for any other operation.
pub(crate) fn set(
    operation: &mut Operation,
    path: &str,
    value: Held,
    places: Option<&DimensionPlaces>,
) -> bool {
    match (slot(operation, path, places), value) {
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
    let places = sketch_places(operation);
    let mut operation = operation.clone();
    for path in expressions {
        match slot(&mut operation, path, places.as_ref()) {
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

/// The places of `operation`'s dimensions, if it's a sketch ([`DimensionPlaces`]).
fn sketch_places(operation: &Operation) -> Option<DimensionPlaces> {
    match operation {
        Operation::Sketch(sketch) => Some(DimensionPlaces::of(sketch)),
        _ => None,
    }
}

/// The field at `path` of `operation`, if it's one that takes an expression ([`FIELDS`])
/// and the operation has it in the form it's in: a sketch's dimension found in `places`, its
/// sketch's, and none without them.
fn slot<'a>(
    operation: &'a mut Operation,
    path: &str,
    places: Option<&DimensionPlaces>,
) -> Option<Slot<'a>> {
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
        Operation::Sketch(sketch) => {
            let place = places?.place(path)?;
            let form = &mut sketch.constraints.get_mut(place)?.form;
            if form.driving() != Some(true) {
                return None;
            }
            match form.value_mut()? {
                DimensionValue::Length(value) => L(value),
                DimensionValue::Angle(value) => A(value),
            }
        }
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

/// What a field's expression came to (section 4.3). A refusal that would be costly to word
/// (a name no parameter has, its candidates found among every parameter's name) or a cause
/// (every parameter the expression read, found among every name) is kept as what makes it,
/// so only those said are worded ([`broken`], [`cause`]): reach and the outline, which say
/// none, and a gate that lists only so many, never pay for the rest.
#[derive(Debug, Clone)]
pub(crate) enum Outcome {
    /// Its value, rounded into the field, and its value before rounding, which a refusal of
    /// the field's own range quotes, with the parameters it read ([`cause`]).
    Settled { value: Held, quantity: Quantity },
    /// Refused, naming neither the feature nor the field: their caller's to add.
    Refused(Error),
    /// It reads `name`, which no parameter has: refused as [`broken`] words it.
    Broken { name: String },
    /// It reads a parameter that has no value, whose own refusal says why.
    Unread,
}

impl Outcome {
    /// Whether the field holds a value: only a settled expression gives one; every other
    /// leaves the reader's 0, which no check may judge (section 5.1).
    pub(crate) fn has_value(&self) -> bool {
        match self {
            Self::Settled { .. } => true,
            Self::Refused(_) | Self::Broken { .. } | Self::Unread => false,
        }
    }
}

/// The document's parameters as the expressions of its features read them: every name, and
/// the values the gate worked out, by name ([`Known`], the parameters' own), and the names
/// as a set, to find one no parameter has.
pub(crate) struct Values<'a> {
    known: Known<'a>,
    named: BTreeSet<&'a str>,
}

impl Scope for Values<'_> {
    fn names(&self) -> Vec<&str> {
        self.known.names()
    }

    fn value(&self, name: &str) -> Option<Quantity> {
        self.known.value(name)
    }
}

/// `parameters` as features' expressions read them, `values` those worked out (those with
/// none left out).
pub(crate) fn scope<'a>(
    parameters: &'a [Parameter],
    values: &'a [(String, Quantity)],
) -> Values<'a> {
    let names = names(parameters);
    Values {
        named: names.iter().copied().collect(),
        known: Known {
            names,
            values: values
                .iter()
                .map(|(name, value)| (name.as_str(), *value))
                .collect(),
        },
    }
}

/// The refusal of `text`, an expression that reads `name`, which no parameter of `scope` has
/// ([`Outcome::Broken`]): `reference_broken`, with the nearest names as candidates.
pub(crate) fn broken(text: &str, name: &str, scope: &(impl Scope + ?Sized)) -> Error {
    match Expression::parse(text) {
        Ok(expression) => expression.broken(name, scope),
        Err(error) => error,
    }
}

/// The cause told with a refusal at a field whose expression `text` evaluated to
/// `quantity` before rounding ([`Outcome::Settled`]): the expression, that value, and each
/// parameter it read over `scope` with its value (section 4.3's last row); none if it read
/// none.
pub(crate) fn cause(
    text: &str,
    quantity: Quantity,
    scope: &(impl Scope + ?Sized),
) -> Option<String> {
    Expression::parse(text)
        .ok()
        .and_then(|expression| expression.cause_after(quantity, scope))
}

/// The parameters of `scope`, owned, for refusals worded after the document they came from
/// is out of reach.
#[derive(Debug, Default)]
pub(crate) struct Owned {
    names: Vec<String>,
    values: BTreeMap<String, Quantity>,
}

impl Values<'_> {
    pub(crate) fn owned(&self) -> Owned {
        Owned {
            names: self
                .known
                .names
                .iter()
                .map(|&name| name.to_owned())
                .collect(),
            values: self
                .known
                .values
                .iter()
                .map(|(&name, &value)| (name.to_owned(), value))
                .collect(),
        }
    }
}

impl Scope for Owned {
    fn names(&self) -> Vec<&str> {
        self.names.iter().map(String::as_str).collect()
    }

    fn value(&self, name: &str) -> Option<Quantity> {
        self.values.get(name).copied()
    }
}

/// What each expression of each of `document`'s features came to, over `scope`: a list for
/// each feature, in timeline order, each expression by its path, in the order of its paths.
pub(crate) fn settle(document: &Document, scope: &Values<'_>) -> Vec<Vec<(String, Outcome)>> {
    document
        .features
        .iter()
        .map(|feature| {
            if feature.expressions.is_empty() {
                return Vec::new();
            }
            let fields = Fields::of(&feature.operation);
            feature
                .expressions
                .iter()
                .map(|(path, text)| (path.clone(), outcome(feature, &fields, path, text, scope)))
                .collect()
        })
        .collect()
}

/// Each of `document`'s features' fields that hold an expression, by path, and its value if
/// it has one, as the gate would work it out: what an outline shows (section 6.4). A list for
/// each feature, in timeline order; none for a feature with no expression.
pub(crate) fn values(document: &Document) -> Vec<Vec<(String, Option<Held>)>> {
    outcomes(document)
        .into_iter()
        .map(|outcomes| {
            outcomes
                .into_iter()
                .map(|(path, outcome)| {
                    let value = match outcome {
                        Outcome::Settled { value, .. } => Some(value),
                        Outcome::Refused(_) | Outcome::Broken { .. } | Outcome::Unread => None,
                    };
                    (path, value)
                })
                .collect()
        })
        .collect()
}

/// `document`'s features, in timeline order, each with every expression that has a value, as
/// the gate would work it out, replaced by that value: what an edit's reach compares (section
/// 5.2). One with no value stays as written, its field at the reader's 0.
pub(crate) fn settled(document: &Document) -> Cow<'_, [Feature]> {
    let mut outcomes = outcomes(document);
    let Some(mut features) = substituted(&document.features, &mut outcomes) else {
        return Cow::Borrowed(&document.features);
    };
    for (feature, outcomes) in features.iter_mut().zip(outcomes) {
        for (path, outcome) in outcomes {
            if let Outcome::Settled { .. } = outcome {
                feature.expressions.remove(&path);
            }
        }
    }
    Cow::Owned(features)
}

/// What each expression `document`'s features hold comes to over its parameters, whether the
/// gate takes the document or not: a list for each feature, in timeline order.
fn outcomes(document: &Document) -> Vec<Vec<(String, Outcome)>> {
    if document.features.iter().all(|f| f.expressions.is_empty()) {
        return document.features.iter().map(|_| Vec::new()).collect();
    }
    let evaluated: Vec<(String, Quantity)> = document
        .parameters
        .iter()
        .zip(parameter_gate::evaluate(&document.parameters))
        .filter_map(|(parameter, value)| value.map(|value| (parameter.name.clone(), value)))
        .collect();
    settle(document, &scope(&document.parameters, &evaluated))
}

/// `features` with each value `outcomes` gives (as [`settle`] gives them, in timeline order)
/// in its field; none if no feature holds an expression. A field whose expression gave no
/// value keeps the reader's 0, which the gate neither refuses nor reads with another field
/// (docs/design/m7.0-parameters.md, section 5.1); a value with no field to take it
/// ([`FIELDS`] and the operation's fields out of step) is Silico's bug, its outcome made
/// that refusal, never a 0 built silently.
pub(crate) fn substituted(
    features: &[Feature],
    outcomes: &mut [Vec<(String, Outcome)>],
) -> Option<Vec<Feature>> {
    if outcomes.iter().all(Vec::is_empty) {
        return None;
    }
    let mut features = features.to_vec();
    for (feature, outcomes) in features.iter_mut().zip(outcomes.iter_mut()) {
        if outcomes.is_empty() {
            continue;
        }
        let places = sketch_places(&feature.operation);
        for (path, outcome) in outcomes.iter_mut() {
            if let Outcome::Settled { value, .. } = outcome
                && !set(&mut feature.operation, path, *value, places.as_ref())
            {
                let type_name = feature.operation.type_name();
                *outcome = Outcome::Refused(
                    Error::new(
                        ErrorCode::Internal,
                        format!(
                            "{path} of a {type_name} took an expression but has no field to hold its value"
                        ),
                    )
                    .with_suggestion(crate::worker::SILICO_BUG),
                );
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
fn outcome(
    feature: &Feature,
    fields: &Fields<'_>,
    path: &str,
    text: &str,
    scope: &Values<'_>,
) -> Outcome {
    let type_name = feature.operation.type_name();
    let Some(kind) = fields.kind(path) else {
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
    if let Some(name) = read.iter().find(|name| !scope.named.contains(*name)) {
        return Outcome::Broken {
            name: (*name).to_owned(),
        };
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
    let value = match settled {
        Settled::Length(length) => Held::Length(length),
        Settled::Angle(angle) => Held::Angle(angle),
        Settled::Proportion(proportion) => Held::Proportion(proportion),
        Settled::Count(count) => match u32::try_from(count) {
            Ok(count) => Held::Count(count),
            Err(_) => {
                // Out of u32's range: below it (negative; 0 converts, so it never comes here)
                // or above it.
                let error = if count.is_negative() {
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
                return Outcome::Refused(match expression.cause_after(quantity, scope) {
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
    Outcome::Settled { value, quantity }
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::Value as Json;

    use super::super::{Document, schema_value_of};
    use super::{FIELDS, Field, written_at};

    /// Each place the document's schema offers an expression, as (feature type, path, kind):
    /// each operation's form walked from the feature's own properties through the
    /// definitions they name, an array's items at `*`.
    fn offered() -> BTreeSet<(String, String, String)> {
        fn walk(
            node: &Json,
            defs: &serde_json::Map<String, Json>,
            of: &str,
            path: &str,
            depth: usize,
            found: &mut BTreeSet<(String, String, String)>,
        ) {
            assert!(
                depth < 32,
                "{of} {path}: the schema nests past what a field does"
            );
            let at = |key: &str| {
                if path.is_empty() {
                    key.to_owned()
                } else {
                    format!("{path}.{key}")
                }
            };
            if let Some(reference) = node.get("$ref").and_then(Json::as_str) {
                let name = reference.trim_start_matches("#/$defs/");
                if name.ends_with("Field") {
                    found.insert((of.to_owned(), path.to_owned(), name.to_owned()));
                } else if let Some(def) = defs.get(name) {
                    walk(def, defs, of, path, depth + 1, found);
                }
                return;
            }
            for key in ["oneOf", "anyOf", "allOf"] {
                for branch in node.get(key).and_then(Json::as_array).into_iter().flatten() {
                    walk(branch, defs, of, path, depth + 1, found);
                }
            }
            if let Some(items) = node.get("items") {
                walk(items, defs, of, &at("*"), depth + 1, found);
            }
            // A sketch's constraint is told apart by its form: `constraints.<type>`.
            let path = match node
                .pointer("/properties/type/const")
                .and_then(Json::as_str)
            {
                Some(word) if of == "sketch" && path.ends_with('*') => {
                    format!("{}{word}", &path[..path.len() - 1])
                }
                _ => path.to_owned(),
            };
            for (key, property) in node
                .get("properties")
                .and_then(Json::as_object)
                .into_iter()
                .flatten()
            {
                let at = if path.is_empty() {
                    key.to_owned()
                } else {
                    format!("{path}.{key}")
                };
                walk(property, defs, of, &at, depth + 1, found);
            }
        }
        let schema = schema_value_of::<Document>();
        let defs = schema["$defs"].as_object().unwrap();
        let mut found = BTreeSet::new();
        for form in defs["Feature"]["oneOf"].as_array().unwrap() {
            let of = form["properties"]["type"]["const"].as_str().unwrap();
            for (key, property) in form["properties"].as_object().unwrap() {
                walk(property, defs, of, key, 0, &mut found);
            }
        }
        found
    }

    /// Each sketch constraint form whose `value` the reader takes an expression in, as
    /// ("sketch", `constraints.<type>.value`, kind): every dimension form read once driving
    /// and once a reference, and a form with no value, each asked of [`super::Fields::kind`].
    fn dimensions_read() -> Vec<(String, String, String)> {
        let forms = [
            r#""type": "length", "line": "na000000""#,
            r#""type": "distance", "a": "pa000000", "b": "pb000000""#,
            r#""type": "distance_x", "a": "pa000000", "b": "pb000000""#,
            r#""type": "distance_y", "a": "origin", "b": "pb000000""#,
            r#""type": "point_line_distance", "point": "pb000000", "line": "na000000", "side": "left""#,
            r#""type": "angle", "a": "x_axis", "b": "na000000""#,
            r#""type": "radius", "curve": "ca000000""#,
            r#""type": "diameter", "curve": "ca000000""#,
        ];
        let mut constraints =
            vec![r#"{"id": "h0000000", "type": "horizontal", "line": "na000000"}"#.to_owned()];
        for (i, form) in forms.iter().enumerate() {
            for driving in [true, false] {
                let id = format!("k{}{:06}", u8::from(driving), i);
                constraints.push(format!(
                    r#"{{"id": "{id}", {form}, "value": 10, "driving": {driving}}}"#
                ));
            }
        }
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "features": [{{"id": "s0000001", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{{"id": "pa000000", "x": 0, "y": 0, "construction": false}}, {{"id": "pb000000", "x": 10, "y": 5, "construction": false}}], "lines": [{{"id": "na000000", "from": "pa000000", "to": "pb000000", "construction": false}}], "circles": [{{"id": "ca000000", "center": "pa000000", "radius": 5, "construction": false}}], "arcs": [], "constraints": [{}]}}]}}"#,
            super::super::NamingScheme::NUMBER,
            constraints.join(", ")
        );
        let document = super::super::read(text.as_bytes()).unwrap();
        let operation = &document.features[0].operation;
        let super::super::Operation::Sketch(sketch) = operation else {
            panic!("{operation:?}");
        };
        assert_eq!(sketch.constraints.len(), 1 + 2 * forms.len());
        let mut read = Vec::new();
        for constraint in &sketch.constraints {
            let path = format!("constraints.{}.value", constraint.id);
            let kind = super::Fields::of(operation).kind(&path);
            let driving = constraint.id.as_str().starts_with("k1");
            assert_eq!(kind.is_some(), driving, "{path}: {kind:?}");
            let name = match kind {
                None => continue,
                Some(Field::Length) => "LengthField",
                Some(Field::Angle) => "AngleField",
                Some(other) => panic!("{path}: {other:?}"),
            };
            read.push((
                "sketch".to_owned(),
                format!("constraints.{}.value", constraint.form.type_name()),
                name.to_owned(),
            ));
        }
        assert_eq!(read.len(), forms.len());
        read
    }

    #[test]
    fn the_schema_offers_an_expression_exactly_where_the_reader_takes_one() {
        // Two lists say which fields take an expression, the schema's attributes and
        // `FIELDS`, the reader's: they must say the same, field for field and kind for kind.
        let table: BTreeSet<(String, String, String)> = FIELDS
            .iter()
            .map(|&(of, path, kind)| {
                let name = match kind {
                    Field::Length => "LengthField",
                    Field::Angle => "AngleField",
                    Field::Proportion => "ProportionField",
                    Field::Count => "CountField",
                    Field::Number => "NumberField",
                };
                (of.to_owned(), path.to_owned(), name.to_owned())
            })
            .chain(dimensions_read())
            .collect();
        let offered = offered();
        assert_eq!(
            offered.difference(&table).collect::<Vec<_>>(),
            Vec::<&(String, String, String)>::new(),
            "offered by the schema, not taken by the reader"
        );
        assert_eq!(
            table.difference(&offered).collect::<Vec<_>>(),
            Vec::<&(String, String, String)>::new(),
            "taken by the reader, not offered by the schema"
        );
    }

    #[test]
    fn a_place_in_a_path_is_digits_from_0_with_no_leading_zero() {
        // `*` names an array's place as the reader writes one: digits, from 0, with no
        // leading zero; every other segment exactly.
        let pattern = "directions.*.count";
        for (path, fits) in [
            ("directions.0.count", true),
            ("directions.10.count", true),
            ("directions.x.count", false),
            ("directions.1x.count", false),
            ("directions.01.count", false),
            ("directions.00.count", false),
            ("directions..count", false),
            ("directions.0.length", false),
            ("directions.0", false),
            ("directions.0.count.x", false),
        ] {
            assert_eq!(super::matches(pattern, path), fits, "{path}");
        }
    }

    #[test]
    fn a_slot_is_found_only_at_a_path_its_operation_takes_an_expression_at() {
        // Each operation whose fields are found by a guard on the path alone: a slot at each
        // path FIELDS gives it, and none at any other type's path (a fillet has no
        // `size.distance`, a shell no `angle`, a revolve no `extent.length`).
        let features = [
            r#"{"id": "cccccccc", "type": "chamfer", "v": 1, "name": "Chamfer", "base": "aaaaaaaa", "edges": ["aaaaaaaa.box.Edge1"], "size": {"distance": 1}}"#,
            r#"{"id": "ffffffff", "type": "fillet", "v": 1, "name": "Round", "base": "cccccccc", "edges": ["aaaaaaaa.box.Edge5"], "radius": 0.5}"#,
            r#"{"id": "r0000001", "type": "revolve", "v": 1, "name": "Boss", "base": "q0000001", "sketch": "s0000003", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": false}}"#,
            r#"{"id": "g0000001", "type": "groove", "v": 1, "name": "Groove", "base": "p0000007", "sketch": "s0000011", "axis": "y_axis", "extent": {"type": "one_side", "angle": 360, "reversed": false}}"#,
            r#"{"id": "h0000001", "type": "shell", "v": 1, "name": "Shell", "base": "p0000001", "faces": ["aaaaaaaa.box.Face1"], "thickness": 1, "direction": "inside", "join": "arc"}"#,
            r#"{"id": "d0000001", "type": "draft", "v": 1, "name": "Draft", "base": "p0000011", "faces": ["aaaaaaaa.box.Face2"], "angle": 5, "neutral": "xy", "reversed": false}"#,
        ];
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": {}, "features": [{}]}}"#,
            super::super::NamingScheme::NUMBER,
            features.join(", ")
        );
        let document = super::super::read(text.as_bytes()).unwrap();
        assert_eq!(document.features.len(), 6);
        for feature in &document.features {
            let mut operation = feature.operation.clone();
            let type_name = operation.type_name().to_owned();
            for (_, path, _) in FIELDS {
                let takes = FIELDS
                    .iter()
                    .any(|(of, own, _)| *of == type_name && own == path);
                assert_eq!(
                    super::slot(&mut operation, path, None).is_some(),
                    takes,
                    "{type_name} {path}"
                );
            }
        }
    }

    #[test]
    fn a_lists_items_are_in_their_places_order_each_ones_fields_together() {
        // The order a linear pattern's directions are written in: each one's length, then its
        // count, the eleventh after the third, though its path sorts before.
        let written = [
            "directions.0.distribution.length",
            "directions.0.count",
            "directions.2.distribution.length",
            "directions.2.count",
            "directions.10.distribution.length",
            "directions.10.count",
        ];
        let mut sorted = written;
        sorted.sort_unstable();
        assert_ne!(sorted, written);
        sorted.sort_by_key(|path| written_at("linear_pattern", path));
        assert_eq!(sorted, written);
        // A box's: its position before its length, and that before its height.
        let written = ["position.0", "position.2", "length", "width", "height"];
        let mut sorted = written;
        sorted.sort_unstable();
        assert_ne!(sorted, written);
        sorted.sort_by_key(|path| written_at("box", path));
        assert_eq!(sorted, written);
    }
}
