//! M5.10's sketch read's wire types (docs/design/m5.0-app.md, section 7, *`sketch`
//! (M5.10)*): its request, read strictly and written back as a client writes it; its result,
//! written field for field ([`ToWire`]: [`SketchRead`], what
//! [`Sessions::sketch`](crate::command::Sessions::sketch) gives), each member as the
//! document's own writer writes it with its state after its fields; and the mirrors its
//! snapshot, `commands/sketch.json`, is generated from.

use std::borrow::Cow;
use std::collections::BTreeSet;

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::elements::ModelChoiceSchema;
use super::{ErrorSchema, Json, RequestFields, ToWire, close, wire_shape, words};
use crate::command::session::SESSION_ID_PATTERN;
use crate::command::sketch::{Region, SketchRead, state_word};
use crate::command::{ModelChoice, Problems, SessionId};
use crate::document::json::Node;
use crate::document::{Coordinate, ElementId, ElementKind, FeatureId, Form, PROBLEMS_LISTED};
use crate::sketch_states::{ConstraintState, MemberState, SketchState};
use silico_protocol::SketchPlane;

/// A `sketch` request: the session, the model it reads, and the sketch.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchRequest {
    pub session: SessionId,
    pub model: ModelChoice,
    pub sketch: FeatureId,
}

impl SketchRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let model = f.model();
            let sketch = f.feature("sketch");
            Some(SketchRequest {
                session: session?,
                model: model?,
                sketch: sketch?,
            })
        })
    }
}

impl ToWire for SketchRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("model", self.model.to_wire()),
            ("sketch", self.sketch.to_wire()),
        ])
    }
}

impl ToWire for SketchRead {
    /// `sketch`'s result: the sketch's plane, state, and degrees of freedom; each member as
    /// the document writes it, with its state; the profile's regions, or why there's none;
    /// why it wasn't solved; and why its plane wasn't resolved, its plane then null
    /// ([`SketchRead::plane`]: a broken face's `reference_broken`, `invalid_input` on
    /// `plane` for a frame that can't place the sketch or a profile or axis past the reach,
    /// a blocked sketch's error as a read of its own solid gives it (the root, or the
    /// kernel fault, kept), or a bug's `internal`).
    fn to_wire(&self) -> Json<'_> {
        let frame = |frame: &SketchPlane| {
            Json::object([
                ("origin", Json::direction(frame.origin())),
                ("x", Json::direction(frame.x_axis())),
                ("y", Json::direction(frame.y_axis())),
                ("normal", Json::direction(frame.normal())),
            ])
        };
        let states = &self.states;
        // Every member has one: a read whose member had none was refused as a bug
        // (`command::sketch`'s `every_member_stated`), so none is ever written null.
        // A dimension's `expression`, its `"=…"` or null (docs/design/m7.0-parameters.md,
        // section 6.4), before its state.
        let dimensions: BTreeSet<&ElementId> = self
            .members
            .constraints
            .iter()
            .filter(|c| c.form.driving().is_some())
            .map(|c| &c.id)
            .collect();
        let extra = |kind: ElementKind, id: &ElementId| {
            let expression =
                (kind == ElementKind::Constraint && dimensions.contains(id)).then(|| {
                    (
                        "expression",
                        Json::or_null(self.expressions.get(id), |text| Json::str(text)),
                    )
                });
            expression
                .into_iter()
                .chain(state_word(states, kind, id).map(|word| ("state", Json::str(word))))
                .collect()
        };
        let [points, lines, circles, arcs, constraints] =
            Json::sketch_lists(&self.members, extra).map(|(_, list)| list);
        Json::object([
            ("sketch", self.sketch.to_wire()),
            ("plane", Json::or_null(self.plane.as_ref().ok(), frame)),
            ("state", Json::str(states.state.as_str())),
            ("dofs", Json::integer(i64::from(states.dofs))),
            ("points", points),
            ("lines", lines),
            ("circles", circles),
            ("arcs", arcs),
            ("constraints", constraints),
            (
                "regions",
                Json::array(self.regions.iter().map(ToWire::to_wire)),
            ),
            (
                "profile_problems",
                Json::array(self.profile_problems.iter().map(ToWire::to_wire)),
            ),
            (
                "profile_problems_total",
                Json::whole(self.profile_problems_total),
            ),
            (
                "solve_problem",
                Json::or_null(states.solve_problem.as_ref(), ToWire::to_wire),
            ),
            (
                "plane_problem",
                Json::or_null(self.plane.as_ref().err(), ToWire::to_wire),
            ),
        ])
    }
}

impl ToWire for Region {
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("outer", curves(&self.outer)),
            ("holes", Json::array(self.holes.iter().map(|h| curves(h)))),
        ])
    }
}

/// Curves by their IDs, in order.
fn curves(ids: &[ElementId]) -> Json<'_> {
    Json::array(ids.iter().map(|id| Json::str(id.as_str())))
}

/// `sketch`'s request: a sketch as the model named solved it.
#[derive(JsonSchema)]
#[schemars(rename = "SketchRequest", transform = wire_shape)]
pub struct SketchRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    pub model: ModelChoiceSchema,
    /// The sketch, by its feature's ID.
    pub sketch: FeatureId,
}

/// `sketch`'s result: the sketch as the model's rebuild solved it, for sketch mode to draw
/// and colour.
#[derive(JsonSchema)]
#[schemars(rename = "SketchResult", transform = wire_shape)]
pub struct SketchResultSchema {
    /// The sketch, by its feature's ID.
    pub sketch: FeatureId,
    /// The sketch's plane, as its rebuild resolved it: null when the rebuild couldn't
    /// resolve it (a sketch on a face whose face broke, or whose face's feature didn't
    /// build); `plane_problem` says why.
    pub plane: Option<SketchFrameSchema>,
    pub state: SketchStateSchema,
    /// The degrees of freedom left, PlaneGCS's number as given: its unknowns less the rank
    /// of its equations, so 0 or more while something is free, a conflict or not (two
    /// lengths on one free line leave 3). Where nothing is free and a linear dependency
    /// among the equations holds no constraint PlaneGCS found redundant (a conflict, or an
    /// arc's own rules repeating each other), PlaneGCS counts the equations left in place of
    /// their rank, and the number is negative: a 40 by 20 rectangle given a second width of
    /// 50 reads -1. 0 for an empty sketch.
    pub dofs: i32,
    /// Each point, by ID, as the document writes it, at its solved place.
    pub points: Vec<SketchPointReadSchema>,
    /// Each line, by ID, as the document writes it.
    pub lines: Vec<SketchLineReadSchema>,
    /// Each circle, by ID, as the document writes it, at its solved radius.
    pub circles: Vec<SketchCircleReadSchema>,
    /// Each arc, by ID, as the document writes it.
    pub arcs: Vec<SketchArcReadSchema>,
    /// Each constraint, by ID, as the document writes it, a reference dimension's value as
    /// the solve measured it. A dimension driven by an expression gives `value` as its rounded value, as the solve took it, and the expression in `expression`.
    pub constraints: Vec<SketchConstraintReadSchema>,
    /// The profile's regions, as the profile finds them from the solved curves that aren't
    /// construction geometry (each a face a pad, pocket, revolve, or groove of the sketch
    /// sweeps), by their outer loops' smallest curve IDs: none if the sketch makes no
    /// profile, or wasn't solved.
    pub regions: Vec<SketchRegionSchema>,
    /// Why the solved sketch makes no profile, each as an error (the first 100, in the
    /// order they're checked): none if it makes one, or wasn't solved (`solve_problem` says
    /// why).
    #[schemars(length(max = PROBLEMS_LISTED))]
    pub profile_problems: Vec<ErrorSchema>,
    /// How many reasons there are, listed or not.
    pub profile_problems_total: u64,
    /// Why the sketch wasn't solved, as `check` reports it: a conflict (`over_constrained`),
    /// no solution (`solve_failed`), or geometry that can't be held (`invalid_result`,
    /// `invalid_input`). Null when it solved.
    pub solve_problem: Option<ErrorSchema>,
    /// Why `plane` is null: the rebuild's one error for the sketch, as `check` and a read of
    /// a feature's solid give it. For a sketch on a face: its face's reference broken
    /// (`reference_broken`, with candidates, on `plane.face` or `plane.x`); the feature it's
    /// blocked on, if its face's feature didn't build; or the worker's failure describing
    /// the face. Null when the rebuild resolved the plane. The rest of the read is the
    /// sketch as solved all the same.
    pub plane_problem: Option<ErrorSchema>,
}

/// The sketch's plane in global coordinates: its origin, and the directions of its x, its y,
/// and its normal (x × y, about which counter-clockwise turns), each a unit vector.
#[derive(JsonSchema)]
#[schemars(rename = "SketchFrame", transform = wire_shape)]
pub struct SketchFrameSchema {
    /// The sketch's (0, 0), in global coordinates (mm).
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    pub normal: [f64; 3],
}

/// A point, as the document writes it, at its solved place, with its state.
#[derive(JsonSchema)]
#[schemars(rename = "SketchPointRead", transform = wire_shape)]
pub struct SketchPointReadSchema {
    pub id: ElementId,
    /// Its x, as solved (as stored, if the sketch wasn't solved).
    pub x: Coordinate,
    /// Its y, as solved (as stored, if the sketch wasn't solved).
    pub y: Coordinate,
    pub construction: bool,
    pub state: MemberStateSchema,
}

/// A line, as the document writes it, with its state.
#[derive(JsonSchema)]
#[schemars(rename = "SketchLineRead", transform = wire_shape)]
pub struct SketchLineReadSchema {
    pub id: ElementId,
    pub from: ElementId,
    pub to: ElementId,
    pub construction: bool,
    pub state: MemberStateSchema,
}

/// A circle, as the document writes it, at its solved radius, with its state.
#[derive(JsonSchema)]
#[schemars(rename = "SketchCircleRead", transform = wire_shape)]
pub struct SketchCircleReadSchema {
    pub id: ElementId,
    pub center: ElementId,
    /// Its radius, as solved (as stored, if the sketch wasn't solved).
    pub radius: Coordinate,
    pub construction: bool,
    pub state: MemberStateSchema,
}

/// An arc, as the document writes it, with its state.
#[derive(JsonSchema)]
#[schemars(rename = "SketchArcRead", transform = wire_shape)]
pub struct SketchArcReadSchema {
    pub id: ElementId,
    pub center: ElementId,
    pub start: ElementId,
    pub end: ElementId,
    pub construction: bool,
    pub state: MemberStateSchema,
}

/// A region of the profile: its outer loop's curves and each hole's, by ID.
#[derive(JsonSchema)]
#[schemars(rename = "SketchRegion", transform = wire_shape)]
pub struct SketchRegionSchema {
    /// The outer loop's curves, in the order it walks them, counter-clockwise.
    pub outer: Vec<ElementId>,
    /// Each hole's curves, in the order it walks them, clockwise; the holes by their
    /// smallest curve IDs.
    pub holes: Vec<Vec<ElementId>>,
}

/// A constraint, as the document writes it (its ID, its type, and its form's fields, a
/// reference dimension's value as the solve measured it), with its state.
pub struct SketchConstraintReadSchema;

impl JsonSchema for SketchConstraintReadSchema {
    fn schema_name() -> Cow<'static, str> {
        "SketchConstraintRead".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let id = generator.subschema_for::<ElementId>();
        let state = generator.subschema_for::<ConstraintStateSchema>();
        let (length, angle) = (
            generator.subschema_for::<crate::document::Length>(),
            generator.subschema_for::<crate::document::Angle>(),
        );
        let expression = generator.subschema_for::<ExpressionOrNull>();
        // Each of the document's forms, its own object, with the constraint's ID and its
        // state beside its fields, and closed to them. A field the document writes only
        // when it holds something (an angle's `reversed`, written only as true) stays
        // optional, as the document's own schema has it; every other is required.
        let mut schema = <Form as JsonSchema>::json_schema(generator);
        if let Some(object) = schema.as_object_mut() {
            object.insert(
                "description".to_owned(),
                serde_json::Value::String(
                    "A constraint, as the document writes it (its ID, its type, and its \
                     form's fields, a reference dimension's value as the solve measured it), \
                     with its state. A dimension driven by an expression gives `value` as its \
                     rounded value, as the solve took it, and the expression in \
                     `expression`; any other dimension's `expression` is null."
                        .to_owned(),
                ),
            );
            if let Some(serde_json::Value::Array(forms)) = object.get_mut("oneOf") {
                for form in forms {
                    if let Some(form) = form.as_object_mut() {
                        let optional = optional_properties(form);
                        if let Some(serde_json::Value::Object(properties)) =
                            form.get_mut("properties")
                        {
                            // A dimension's value as the solve took it, a number, and the
                            // expression the document holds for it beside it, or null.
                            let is_angle = properties
                                .get("type")
                                .and_then(|t| t.get("const"))
                                .is_some_and(|t| t == "angle");
                            if properties.contains_key("value") {
                                let value = if is_angle { &angle } else { &length };
                                properties.insert("value".to_owned(), value.clone().into());
                                properties
                                    .insert("expression".to_owned(), expression.clone().into());
                            }
                            properties.insert("id".to_owned(), id.clone().into());
                            properties.insert("state".to_owned(), state.clone().into());
                        }
                        close(form);
                        if let Some(serde_json::Value::Array(required)) = form.get_mut("required") {
                            required.retain(|key| !optional.contains(key));
                        }
                    }
                }
            }
        }
        schema
    }
}

/// A dimension's `expression` in the `sketch` read: the `"=…"` its document holds for its
/// value, or null for a value written as a number.
pub struct ExpressionOrNull;

impl JsonSchema for ExpressionOrNull {
    fn schema_name() -> Cow<'static, str> {
        "ExpressionOrNull".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let expression = generator.subschema_for::<crate::document::field::ExpressionText>();
        schemars::json_schema!({
            "description": "The expression the document holds for `value`, or null where it holds a number.",
            "oneOf": [expression, {"type": "null"}]
        })
    }
}

/// The properties of `object`, an object's schema, that its `required` leaves out.
fn optional_properties(
    object: &serde_json::Map<String, serde_json::Value>,
) -> Vec<serde_json::Value> {
    let required = object.get("required").and_then(serde_json::Value::as_array);
    object
        .get("properties")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flat_map(|properties| properties.keys())
        .map(|key| serde_json::Value::String(key.clone()))
        .filter(|key| !required.is_some_and(|required| required.contains(key)))
        .collect()
}

/// A sketch's state.
pub struct SketchStateSchema;

impl JsonSchema for SketchStateSchema {
    fn schema_name() -> Cow<'static, str> {
        "SketchState".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "The sketch's state, as SolidWorks names it: under_defined (solved, something \
             free), fully_defined (solved, nothing free; or empty), over_defined (constraints \
             in conflict, so not solved; or solved, with a driving dimension the solver found \
             redundant), no_solution (no algorithm placed it), or invalid (solved only to \
             geometry that can't be built or held).",
            SketchState::ALL.map(SketchState::as_str),
        )
    }
}

/// A point's or a curve's state.
pub struct MemberStateSchema;

impl JsonSchema for MemberStateSchema {
    fn schema_name() -> Cow<'static, str> {
        "MemberState".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "A point's or a curve's state: over_defined when a constraint that over-defines \
             governs it (a point when such a constraint reads its x or y; a curve when one \
             names it, not taking its points' state); otherwise under_defined when any of its \
             values (a curve's own, or its points') is free; otherwise fully_defined.",
            MemberState::ALL.map(MemberState::as_str),
        )
    }
}

/// A constraint's state.
pub struct ConstraintStateSchema;

impl JsonSchema for ConstraintStateSchema {
    fn schema_name() -> Cow<'static, str> {
        "ConstraintState".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "A constraint's state: conflicting (in conflict with others, so the sketch \
             isn't solved); redundant (its equations repeat others': removing it, or one of \
             those it repeats, resolves it); partially_redundant (some of them do); \
             satisfied (on a solved sketch, independent of the others and met, a reference \
             dimension always); or unsolved (on a sketch that wasn't solved, any not \
             flagged).",
            ConstraintState::ALL.map(ConstraintState::as_str),
        )
    }
}
