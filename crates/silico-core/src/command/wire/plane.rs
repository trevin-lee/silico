//! Planes 2's plane read's wire types (docs/ports/construction-planes.md, section 7.4 and
//! decision 7): its request, read strictly and written back as a client writes it; its
//! result, written field for field ([`ToWire`]: [`PlaneRead`], what
//! [`Sessions::plane`](crate::command::Sessions::plane) gives); and the mirrors its
//! snapshot, `commands/plane.json`, is generated from.

use schemars::JsonSchema;

use super::elements::ModelChoiceSchema;
use super::{ErrorSchema, Json, RequestFields, ToWire, wire_shape};
use crate::command::plane::{Placed, PlaneRead};
use crate::command::session::SESSION_ID_PATTERN;
use crate::command::{ModelChoice, Problems, SessionId};
use crate::document::json::Node;
use crate::document::{AxisToken, FeatureId};

/// A `plane` request: the session, the model it reads, and the plane.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaneRequest {
    pub session: SessionId,
    pub model: ModelChoice,
    pub plane: FeatureId,
}

impl PlaneRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let model = f.model();
            let plane = f.feature("plane");
            Some(PlaneRequest {
                session: session?,
                model: model?,
                plane: plane?,
            })
        })
    }
}

impl ToWire for PlaneRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("model", self.model.to_wire()),
            ("plane", self.plane.to_wire()),
        ])
    }
}

impl ToWire for PlaneRead {
    /// `plane`'s result: the plane's ID; where it was placed, null where it wasn't; and why
    /// it wasn't, null where it was ([`PlaneRead::placed`]).
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("plane", self.plane.to_wire()),
            ("placed", Json::or_null(self.placed.as_ref().ok(), placed)),
            (
                "plane_problem",
                Json::or_null(self.placed.as_ref().err(), ToWire::to_wire),
            ),
        ])
    }
}

/// A placed plane, as the result writes it: its normal and offset, then its default frame.
fn placed(placed: &Placed) -> Json<'_> {
    let drawn = placed.sketch_plane();
    Json::object([
        ("normal", Json::direction(placed.at.normal)),
        // Plus 0, so an offset of −0 is written 0, as a direction's components are.
        ("offset", Json::coordinate(placed.at.offset + 0.0)),
        ("origin", Json::direction(drawn.origin())),
        ("default_x", Json::str(placed.default_x.word())),
        ("x", Json::direction(drawn.x_axis())),
        ("y", Json::direction(drawn.y_axis())),
    ])
}

/// `plane`'s request: a construction plane as the model named placed it.
#[derive(JsonSchema)]
#[schemars(rename = "PlaneRequest", transform = wire_shape)]
pub struct PlaneRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    pub model: ModelChoiceSchema,
    /// The construction plane, by its feature's ID.
    pub plane: FeatureId,
}

/// `plane`'s result: the construction plane as the model's rebuild placed it, for the app to
/// draw and pick and for an agent to check where it landed before sketching on it.
#[derive(JsonSchema)]
#[schemars(rename = "PlaneResult", transform = wire_shape)]
pub struct PlaneResultSchema {
    /// The plane, by its feature's ID.
    pub plane: FeatureId,
    /// Where the rebuild placed it: null when it didn't (a reference broken, or one that
    /// can't make a plane, or a plane past a sketch plane's reach, or a feature it uses that
    /// didn't build); `plane_problem` says why.
    pub placed: Option<PlacedPlaneSchema>,
    /// Why `placed` is null: the rebuild's one error for the plane, as `check` and a read of
    /// a feature's solid give it: a reference broken (`reference_broken`, with candidates,
    /// on the field that holds it, such as `method.from`); a reference that can't make a
    /// plane, or a plane past a sketch plane's reach (`invalid_input` on the field at
    /// fault); the feature it's blocked on, if one it uses didn't build; or the worker's
    /// failure describing a solid it names. Null when the rebuild placed it.
    pub plane_problem: Option<ErrorSchema>,
}

/// A placed construction plane: every point p with normal · p = offset, and the frame of a
/// sketch on it whose `x` is left out (docs/ports/attacher.md, F1 and F2).
#[derive(JsonSchema)]
#[schemars(rename = "PlacedPlane", transform = wire_shape)]
pub struct PlacedPlaneSchema {
    /// Its normal, a unit vector, the plane's `reversed` taken: the normal a sketch on it,
    /// and a plane built on it, take.
    pub normal: [f64; 3],
    /// Its signed distance from the model's origin along its normal (mm).
    pub offset: f64,
    /// The point of it nearest the model's origin, normal times offset (mm): the origin of
    /// a sketch on it.
    pub origin: [f64; 3],
    /// The global axis a sketch on it takes as its x when `add_feature` leaves `plane.x`
    /// out (F1's token for its normal).
    pub default_x: AxisToken,
    /// That sketch's x: `default_x`'s axis projected onto the plane, a unit vector.
    pub x: [f64; 3],
    /// That sketch's y, normal × x, a unit vector.
    pub y: [f64; 3],
}
