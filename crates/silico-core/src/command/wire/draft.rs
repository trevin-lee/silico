//! M6.16's draft read's wire types (docs/ports/draft.md, decision 4's condition): its
//! request, read strictly and written back as a client writes it; its result, written field
//! for field ([`ToWire`]: [`DraftRead`], what
//! [`Sessions::draft`](crate::command::Sessions::draft) gives); and the mirrors its snapshot,
//! `commands/draft.json`, is generated from.

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator};

use super::elements::ModelChoiceSchema;
use super::{ErrorSchema, Json, RequestFields, ToWire, wire_shape, words};
use crate::command::draft::{DraftFace, DraftRead, FaceState, NeutralRead};
use crate::command::session::SESSION_ID_PATTERN;
use crate::command::{ModelChoice, Problems, SessionId};
use crate::document::json::Node;
use crate::document::{Angle, FeatureId, Length, PROBLEMS_LISTED};

/// A `draft` request: the session, the model it reads, and the draft.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftRequest {
    pub session: SessionId,
    pub model: ModelChoice,
    pub draft: FeatureId,
}

impl DraftRequest {
    /// The request `node` holds, or every reason its shape is refused.
    pub fn read(node: &Node) -> Result<Self, Problems> {
        RequestFields::read(node, |f| {
            let session = f.session();
            let model = f.model();
            let draft = f.feature("draft");
            Some(DraftRequest {
                session: session?,
                model: model?,
                draft: draft?,
            })
        })
    }
}

impl ToWire for DraftRequest {
    /// The request as a client writes it, every field in the shape's order.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("session", self.session.to_wire()),
            ("model", self.model.to_wire()),
            ("draft", self.draft.to_wire()),
        ])
    }
}

impl ToWire for DraftRead {
    /// `draft`'s result: the draft's angle and `reversed` as stored; its neutral plane
    /// resolved, or null; every face it lists or drafted, in its base's face order; and its
    /// problems.
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("draft", self.draft.to_wire()),
            ("angle", Json::angle(self.angle)),
            ("reversed", Json::bool(self.reversed)),
            (
                "neutral",
                Json::or_null(self.neutral.as_ref(), ToWire::to_wire),
            ),
            ("faces", Json::array(self.faces.iter().map(ToWire::to_wire))),
            (
                "problems",
                Json::array(self.problems.iter().map(ToWire::to_wire)),
            ),
            ("problems_total", Json::whole(self.problems_total)),
        ])
    }
}

impl ToWire for NeutralRead {
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("point", Json::point(self.point)),
            ("normal", Json::direction(self.normal)),
        ])
    }
}

impl ToWire for DraftFace {
    fn to_wire(&self) -> Json<'_> {
        Json::object([
            ("name", self.name.to_wire()),
            (
                "state",
                Json::or_null(self.state, |state| Json::str(state.as_str())),
            ),
        ])
    }
}

/// `draft`'s request: a draft as the model named built it.
#[derive(JsonSchema)]
#[schemars(rename = "DraftRequest", transform = wire_shape)]
pub struct DraftRequestSchema {
    /// The session's ID, as `open` gave it.
    #[schemars(regex(pattern = SESSION_ID_PATTERN))]
    pub session: String,
    pub model: ModelChoiceSchema,
    /// The draft, by its feature's ID.
    pub draft: FeatureId,
}

/// `draft`'s result: the draft as the model's rebuild built it, every face it drafted named,
/// those it lists and those OCCT drafted with them through tangency, which its `faces`
/// doesn't list.
#[derive(JsonSchema)]
#[schemars(rename = "DraftResult", transform = wire_shape)]
pub struct DraftResultSchema {
    /// The draft, by its feature's ID.
    pub draft: FeatureId,
    /// Its angle (degrees), as the document stores it.
    pub angle: Angle,
    /// Whether it's reversed, as the document stores it.
    pub reversed: bool,
    /// Its neutral plane, as the rebuild resolved it and sent it to the kernel: null where it
    /// couldn't be resolved (`problems` says why, or its base didn't build).
    pub neutral: Option<DraftNeutralSchema>,
    /// Every face of its base's solid it lists in `faces` or drafted, in the base's face
    /// order, each once: none where its base didn't build or its faces couldn't be found
    /// (`problems` says why).
    pub faces: Vec<DraftFaceSchema>,
    /// The draft's own problems, as `check` gives them (the first 100): none when it built.
    /// For a draft blocked on another feature, the error a read of its solid gives; where its
    /// base's elements couldn't be described, the error `elements` gives for that solid.
    #[schemars(length(max = PROBLEMS_LISTED))]
    pub problems: Vec<ErrorSchema>,
    /// How many problems there are, listed or not.
    pub problems_total: u64,
}

/// A draft's neutral plane, resolved.
#[derive(JsonSchema)]
#[schemars(rename = "DraftNeutral", transform = wire_shape)]
pub struct DraftNeutralSchema {
    /// A point on the plane (mm): the origin for xy, xz, or yz, or the point `describe`
    /// gives on a face's plane.
    pub point: [Length; 3],
    /// The plane's unit normal, the pull: +Z, -Y, or +X for xy, xz, or yz, or a face's
    /// outward normal.
    pub normal: [f64; 3],
}

/// One face of a draft's base that it lists or drafted.
#[derive(JsonSchema)]
#[schemars(rename = "DraftFace", transform = wire_shape)]
pub struct DraftFaceSchema {
    /// The face's own name in its base's solid, as `elements` gives it (the draft keeps
    /// every name of its base's).
    pub name: String,
    /// What the draft did to it; null where the draft didn't build.
    pub state: Option<DraftFaceStateSchema>,
}

/// What a draft did to a face.
pub struct DraftFaceStateSchema;

impl JsonSchema for DraftFaceStateSchema {
    fn schema_name() -> Cow<'static, str> {
        "DraftFaceState".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        words(
            "What the draft did to the face: named (listed in `faces`, and drafted), tangent (drafted, but not listed: OCCT drafts every face tangent to a listed one, and theirs), or unchanged (listed, but given no new surface: it already stood at the angle from the pull).",
            FaceState::ALL.map(FaceState::as_str),
        )
    }
}
