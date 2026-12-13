//! A draft's fields (docs/ports/draft.md, section 7.2): the plane its faces turn about,
//! `neutral`, and the range of its `angle`. The document holds them as the file writes them;
//! the gate checks them (section 7.3), and the rebuild resolves the plane (section 7.4).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::pattern::OriginOrName;
use super::{ElementName, OriginPlane};

/// A draft's neutral plane: `xy`, `xz`, or `yz`, the origin's planes, their normals as the
/// origin planes' (+Z, −Y, +X), or a planar face of the base's solid by its stable name, its
/// normal the face's outward one. The normal is the pull (decision 1).
pub type NeutralPlane = OriginOrName<OriginPlane>;

impl OriginOrName<OriginPlane> {
    /// As the file writes it.
    pub fn as_str(&self) -> &str {
        match self {
            OriginOrName::Origin(plane) => plane.as_str(),
            OriginOrName::Name(name) => name.as_str(),
        }
    }
}

/// The least draft angle taken, in nanodegrees: 0.005729578°, 1.0000000085e-4 radians, just
/// past OCCT's floor of 1e-4 radians, at or below which its `Add` drafts nothing and says
/// nothing (section 1); 0.005729577° is 9.9999983e-5 radians.
pub const MIN_DRAFT_NDEG: i64 = 5_729_578;

/// The greatest draft angle taken, in nanodegrees: a nanodegree short of a right angle, at
/// which a face would turn to lie across the pull (FreeCAD's bound, `42bf2c8285`).
pub const MAX_DRAFT_NDEG: i64 = 89_999_999_999;

/// The JSON Schema of a draft's neutral plane (its own `$defs` entry, not a mirror's, which
/// takes a plane feature's ID too).
pub(crate) struct NeutralPlaneSchema;

impl JsonSchema for NeutralPlaneSchema {
    fn schema_name() -> Cow<'static, str> {
        "NeutralPlane".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let plane = generator.subschema_for::<OriginPlane>();
        let name = generator.subschema_for::<ElementName>();
        // The contract's words: `NeutralPlane` is an alias, so its rustdoc can't drive them.
        json_schema!({
            "description": "A draft's neutral plane: xy, xz, or yz, the origin's planes, their normals +Z, -Y, and +X, or a planar face of the base's solid by its stable name, its normal the face's outward one. Each drafted face turns about its line on this plane, and its normal is the pull.",
            "anyOf": [plane, name]
        })
    }
}
