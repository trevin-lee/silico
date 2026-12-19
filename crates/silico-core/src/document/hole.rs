//! A hole's fields (docs/ports/hole.md, section 7.1): its head cut, and how deep it goes.
//! The document holds the numbers alone (decision 4), as the file writes them; the gate
//! checks them (section 7.5) and draws the profile they make (`crate::hole`), and the
//! rebuild drills it at each of its sketch's hole points (M6.12).

use schemars::JsonSchema;

use super::field::{AngleField, LengthField};
use super::{Angle, Length};

/// What a hole's top is cut as, for a fastener's head to sit in (FreeCAD's `HoleCutType`;
/// Fusion's *Hole Type*): nothing, a counterbore, or a countersink.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum HoleHead {
    /// No head cut: the hole's wall runs up to its sketch's plane.
    None,
    /// A wider bore at the top, `diameter` across (above the hole's) and `depth` deep
    /// (above 0), its floor square to the hole.
    Counterbore {
        #[schemars(with = "LengthField")]
        diameter: Length,
        #[schemars(with = "LengthField")]
        depth: Length,
    },
    /// A cone at the top, `diameter` across at the sketch's plane (above the hole's), its
    /// included `angle` above 0° and below 180°, down to where it meets the hole's wall: its
    /// depth follows from them, and isn't stored.
    Countersink {
        #[schemars(with = "LengthField")]
        diameter: Length,
        #[schemars(with = "AngleField")]
        angle: Angle,
    },
}

impl HoleHead {
    /// Every form's `type`, as the file writes it, in the schema's order.
    pub const TYPES: [&'static str; 3] = ["none", "counterbore", "countersink"];

    /// Its `type`, as the file writes it.
    pub fn type_name(self) -> &'static str {
        match self {
            HoleHead::None => "none",
            HoleHead::Counterbore { .. } => "counterbore",
            HoleHead::Countersink { .. } => "countersink",
        }
    }
}

/// How deep a hole goes from its sketch's plane: a depth, with a drill point or a flat end,
/// or through all of its base (SolidWorks' end conditions). `reversed` as a pocket's: the
/// hole goes against the sketch's normal, or along it when `true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum HoleExtent {
    /// `depth` (above 0, at most a kilometre) from the sketch's plane, to the drill point's
    /// shoulder or tip as `drill_point` says, or to a flat floor.
    Blind {
        #[schemars(with = "LengthField")]
        depth: Length,
        drill_point: DrillPoint,
        reversed: bool,
    },
    /// Through all of its base, with a flat end and no drill point.
    ThroughAll { reversed: bool },
}

impl HoleExtent {
    /// Every form's `type`, as the file writes it, in the schema's order.
    pub const TYPES: [&'static str; 2] = ["blind", "through_all"];

    /// Its `type`, as the file writes it.
    pub fn type_name(self) -> &'static str {
        match self {
            HoleExtent::Blind { .. } => "blind",
            HoleExtent::ThroughAll { .. } => "through_all",
        }
    }

    /// Whether the hole goes along its sketch's normal, rather than against it.
    pub fn reversed(self) -> bool {
        match self {
            HoleExtent::Blind { reversed, .. } | HoleExtent::ThroughAll { reversed } => reversed,
        }
    }
}

/// A blind hole's end: a drill point's cone, its included `angle` above 0° and below 180°,
/// the depth measured to its shoulder (where the wall ends and the cone begins) or its tip
/// (the cone's apex), as `depth_to` says; or a flat floor, the depth measured to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum DrillPoint {
    Angle {
        #[schemars(with = "AngleField")]
        angle: Angle,
        depth_to: DepthTo,
    },
    Flat,
}

impl DrillPoint {
    /// Every form's `type`, as the file writes it, in the schema's order.
    pub const TYPES: [&'static str; 2] = ["angle", "flat"];

    /// Its `type`, as the file writes it.
    pub fn type_name(self) -> &'static str {
        match self {
            DrillPoint::Angle { .. } => "angle",
            DrillPoint::Flat => "flat",
        }
    }
}

/// Where a drill point's hole is measured to: its shoulder, where the wall ends and the
/// cone begins (SolidWorks' Depth to Shoulder; FreeCAD's default), or its tip, the cone's
/// apex (Depth to Tip; FreeCAD's `DrillForDepth`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum DepthTo {
    Shoulder,
    Tip,
}

impl DepthTo {
    pub const ALL: [DepthTo; 2] = [DepthTo::Shoulder, DepthTo::Tip];

    /// As the file writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            DepthTo::Shoulder => "shoulder",
            DepthTo::Tip => "tip",
        }
    }
}
