//! A draft's fields (docs/ports/draft.md, section 7.2): the plane its faces turn about,
//! `neutral`, and the range of its `angle`. The document holds them as the file writes them;
//! the gate checks them (section 7.3), and the rebuild resolves the plane (section 7.4).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::{ElementName, OriginPlane};

/// A draft's neutral plane: `xy`, `xz`, or `yz`, the origin's planes, their normals as the
/// origin planes' (+Z, −Y, +X); a planar face of the base's solid by its stable name, its
/// normal the face's outward one; or a plane feature by its ID, of a plane before the draft,
/// as placed, its normal its own (its `reversed` taken). Read as a mirror's plane is: an
/// origin word, then an ID, then a name (docs/ports/construction-planes.md, section 7.2). The
/// normal is the pull (decision 1).
pub type NeutralPlane = super::PlaneReference;

/// The least draft angle taken, in nanodegrees: 0.005729578°, 1.0000000085e-4 radians, just
/// past OCCT's floor of 1e-4 radians, at or below which its `Add` drafts nothing and says
/// nothing (section 1); 0.005729577° is 9.9999983e-5 radians.
pub const MIN_DRAFT_NDEG: i64 = 5_729_578;

/// The greatest draft angle taken, in nanodegrees: a nanodegree short of a right angle, at
/// which a face would turn to lie across the pull (FreeCAD's bound, `42bf2c8285`).
pub const MAX_DRAFT_NDEG: i64 = 89_999_999_999;

/// The JSON Schema of a draft's neutral plane (its own `$defs` entry, beside a mirror's,
/// whose words are a mirror's).
pub(crate) struct NeutralPlaneSchema;

impl JsonSchema for NeutralPlaneSchema {
    fn schema_name() -> Cow<'static, str> {
        "NeutralPlane".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let plane = generator.subschema_for::<OriginPlane>();
        let name = generator.subschema_for::<ElementName>();
        let id = generator.subschema_for::<super::plane::PlaneId>();
        // The contract's words: `NeutralPlane` is an alias, so its rustdoc can't drive them.
        json_schema!({
            "description": "A draft's neutral plane: xy, xz, or yz, the origin's planes, their normals +Z, -Y, and +X, or a planar face of the base's solid by its stable name, its normal the face's outward one. Each drafted face turns about its line on this plane, and its normal is the pull. Or a plane feature by its ID, of a plane before the draft, its normal the plane's own, its reversed taken.",
            "anyOf": [plane, name, id]
        })
    }
}
