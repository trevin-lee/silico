//! A construction plane's fields (docs/ports/construction-planes.md, section 7.1): how it's
//! made (`method`), and whether its normal is flipped (`reversed`). A plane is a feature that
//! makes no solid, referenced by its ID: by a sketch drawn on it, a plane built on it, and a
//! mirror about it (section 7.2). The document holds its fields as the file writes them; the
//! gate checks them (section 7.5), and the rebuild places it (Planes 2).

use std::borrow::Cow;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};

use super::field::{AngleField, LengthField, ProportionField};
use super::pattern::{AxisReference, origin_plane};
use super::quantity::{Angle, Length, Proportion};
use super::{ElementName, FeatureId, OriginAxis, OriginPlane};

/// A plane as a plane feature's `from`, or a mirror's `plane`, names it, read in this order
/// (section 7.2): an origin plane's word, `xy`, `xz`, or `yz`; a `plane` feature's ID, eight
/// characters with no dot; or a planar face by its stable name, which always has a dot. So an
/// ID and a name can't be mistaken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaneReference {
    Origin(OriginPlane),
    Feature(FeatureId),
    Face(ElementName),
}

impl PlaneReference {
    /// The reference `text` writes, if it isn't empty: an origin word, then an ID (text with
    /// no dot that's an ID), then anything else as a name, whether it's one (and of what)
    /// being the gate's to say.
    pub(crate) fn read(text: &str) -> Option<Self> {
        if let Some(plane) = origin_plane(text) {
            return Some(PlaneReference::Origin(plane));
        }
        if !text.contains('.')
            && let Some(id) = FeatureId::new(text)
        {
            return Some(PlaneReference::Feature(id));
        }
        ElementName::new(text).map(PlaneReference::Face)
    }

    /// As the file writes it.
    pub fn as_str(&self) -> &str {
        match self {
            PlaneReference::Origin(plane) => plane.as_str(),
            PlaneReference::Feature(id) => id.as_str(),
            PlaneReference::Face(name) => name.as_str(),
        }
    }

    /// The face's name, if it's one.
    pub fn name(&self) -> Option<&ElementName> {
        match self {
            PlaneReference::Face(name) => Some(name),
            PlaneReference::Origin(_) | PlaneReference::Feature(_) => None,
        }
    }

    /// The origin plane, if it's one.
    pub fn origin(&self) -> Option<OriginPlane> {
        match self {
            PlaneReference::Origin(plane) => Some(*plane),
            PlaneReference::Feature(_) | PlaneReference::Face(_) => None,
        }
    }

    /// The plane feature's ID, if it's one.
    pub fn feature(&self) -> Option<&FeatureId> {
        match self {
            PlaneReference::Feature(id) => Some(id),
            PlaneReference::Origin(_) | PlaneReference::Face(_) => None,
        }
    }
}

/// A plane feature's ID as a plane reference holds it: its own `$defs` entry, so the schemas
/// of a mirror's plane and a plane's `from` take it beside an origin plane and a face's name.
pub(crate) struct PlaneId;

impl JsonSchema for PlaneId {
    fn schema_name() -> Cow<'static, str> {
        "PlaneId".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let id = generator.subschema_for::<FeatureId>();
        json_schema!({
            "description": "A plane feature's ID, of a plane before this feature: the plane, as its method places it, with its normal flipped where it's reversed.",
            "allOf": [id]
        })
    }
}

/// The JSON Schema of a plane's `from` (its own `$defs` entry).
pub(crate) struct PlaneReferenceSchema;

impl JsonSchema for PlaneReferenceSchema {
    fn schema_name() -> Cow<'static, str> {
        "PlaneReference".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let plane = generator.subschema_for::<OriginPlane>();
        let id = generator.subschema_for::<PlaneId>();
        let name = generator.subschema_for::<ElementName>();
        json_schema!({
            "description": "A plane a plane is built from: xy, xz, or yz, the origin's planes (normals +Z, -Y, +X); a plane feature's ID, of a plane before this one; or a planar face, along its outward normal, by its stable name.",
            "anyOf": [plane, id, name]
        })
    }
}

/// The JSON Schema of an angled plane's hinge (its own `$defs` entry).
pub(crate) struct HingeSchema;

impl JsonSchema for HingeSchema {
    fn schema_name() -> Cow<'static, str> {
        "Hinge".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let axis = generator.subschema_for::<super::OriginAxis>();
        let name = generator.subschema_for::<ElementName>();
        json_schema!({
            "description": "The line an angled plane turns about: x, y, or z, the model's axes through the origin, along +X, +Y, or +Z; or a straight edge, from its start to its end, by its stable name. It lies in the plane it's measured from, or runs parallel to it.",
            "anyOf": [axis, name]
        })
    }
}

/// How a plane is made (section 7.1), as Fusion's *Method* names it: each form holds exactly
/// the values it needs, each required.
#[derive(Debug, Clone, PartialEq, Eq, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlaneMethod {
    /// Parallel to `from`, `distance` along `from`'s normal (against it when negative): 0 is a
    /// plane on `from`. The distance runs along `from`'s normal whatever this plane's
    /// `reversed`.
    Offset {
        #[schemars(with = "PlaneReferenceSchema")]
        from: PlaneReference,
        /// From −1,000,000 to 1,000,000 mm.
        #[schemars(with = "LengthField")]
        distance: Length,
    },
    /// Through the hinge's line, at `angle` to `from`, `from`'s normal turned right-handed
    /// about the hinge's direction: SolidWorks' At angle. A hinge parallel to `from` moves the
    /// plane onto its line.
    Angle {
        #[schemars(with = "PlaneReferenceSchema")]
        from: PlaneReference,
        #[schemars(with = "HingeSchema")]
        hinge: AxisReference,
        /// Above −180° and below 180°.
        #[schemars(with = "AngleField")]
        angle: Angle,
    },
    /// Through three vertices by their stable names, each once, its normal by the right-hand
    /// rule on their order.
    ThreePoints {
        #[schemars(length(min = 3, max = 3))]
        points: Vec<ElementName>,
    },
    /// Square to a straight or circular edge, by its stable name, at `at`, a proportion of
    /// the edge's length from its start, from 0 to 1; its normal along the edge, from its
    /// start to its end.
    NormalToEdge {
        edge: ElementName,
        #[schemars(with = "ProportionField")]
        at: Proportion,
    },
}

impl PlaneMethod {
    /// Every method's `type`, as the file writes it.
    pub const TYPES: [&'static str; 4] = ["offset", "angle", "three_points", "normal_to_edge"];

    /// The method's `type`, as the file writes it.
    pub fn type_name(&self) -> &'static str {
        match self {
            PlaneMethod::Offset { .. } => "offset",
            PlaneMethod::Angle { .. } => "angle",
            PlaneMethod::ThreePoints { .. } => "three_points",
            PlaneMethod::NormalToEdge { .. } => "normal_to_edge",
        }
    }

    /// The plane it's built from, for an offset or angled plane; none for another.
    pub fn from(&self) -> Option<&PlaneReference> {
        match self {
            PlaneMethod::Offset { from, .. } | PlaneMethod::Angle { from, .. } => Some(from),
            PlaneMethod::ThreePoints { .. } | PlaneMethod::NormalToEdge { .. } => None,
        }
    }
}

/// The farthest a plane's `distance` may go either way, in nanometres: a kilometre, the
/// model's reach ([`silico_protocol::MAX_LENGTH`]).
const MOST_DISTANCE_NM: i64 = (silico_protocol::MAX_LENGTH * 1e6) as i64;

/// An angle's half turn, in nanodegrees: an angled plane's angle lies strictly within it
/// either way.
const HALF_TURN_NDEG: i64 = 180_000_000_000;

/// What the gate refuses of a plane's method's values on their own (section 7.5), each as its
/// field's path, the message, and the suggestion, in the order the fields come: a distance
/// past a kilometre either way; an angle of −180° or less, or 180° or more (180° is 0°
/// reversed: one spelling a plane); an origin axis as the hinge square to an origin plane as
/// `from` (known without building); points not three, or one named twice; an `at` below 0 or
/// above 1. `plane` names the plane.
pub(crate) fn values_refused(plane: &str, method: &PlaneMethod) -> Vec<(String, String, String)> {
    let mut refused = Vec::new();
    match method {
        PlaneMethod::Offset { distance, .. } => {
            if !(-MOST_DISTANCE_NM..=MOST_DISTANCE_NM).contains(&distance.nm()) {
                let most = Length::from_nm(MOST_DISTANCE_NM);
                refused.push((
                    "method.distance".to_owned(),
                    format!(
                        "plane {plane}'s method.distance must be a length from -{most} mm to {most} mm (a kilometre either way), got {distance}"
                    ),
                    "give the plane a distance within a kilometre of the plane it's built from"
                        .to_owned(),
                ));
            }
        }
        PlaneMethod::Angle {
            from, hinge, angle, ..
        } => {
            if !(-HALF_TURN_NDEG + 1..HALF_TURN_NDEG).contains(&angle.ndeg()) {
                refused.push((
                    "method.angle".to_owned(),
                    format!(
                        "plane {plane}'s method.angle must be an angle above -180° and below 180°, got {angle}°"
                    ),
                    "give an angle above -180° and below 180°: a plane at 180° is the one at 0° with reversed true"
                        .to_owned(),
                ));
            }
            if let (Some(on), Some(axis)) = (from.origin(), hinge.origin())
                && super::pattern::origin_normal(on).0 == axis
            {
                let (a, b) = in_plane(on);
                refused.push((
                    "method.hinge".to_owned(),
                    format!(
                        "plane {plane}'s hinge {} crosses its plane {} at 90°: a hinge must lie in the plane it's measured from or run parallel to it",
                        axis.as_str(),
                        on.as_str()
                    ),
                    format!(
                        "give an axis in {}, {} or {}, or name an edge; for a plane square to an edge, use normal_to_edge",
                        on.as_str(),
                        a.as_str(),
                        b.as_str()
                    ),
                ));
            }
        }
        PlaneMethod::ThreePoints { points } => {
            if points.len() != 3 {
                let count = match points.len() {
                    1 => "1 point".to_owned(),
                    n => format!("{n} points"),
                };
                refused.push((
                    "method.points".to_owned(),
                    format!(
                        "plane {plane}'s method.points names {count}: a plane is through three"
                    ),
                    "name three vertices, each once, by their stable names".to_owned(),
                ));
            }
            // Each name's first place, so a repeat names it: the reader takes any number.
            let mut first: std::collections::BTreeMap<&ElementName, usize> =
                std::collections::BTreeMap::new();
            for (i, point) in points.iter().enumerate() {
                if let Some(&j) = first.get(point) {
                    refused.push((
                        format!("method.points.{i}"),
                        format!(
                            "plane {plane}'s method.points.{i} names the point method.points.{j} names: two of its three points are one, so no one plane passes through them"
                        ),
                        "name three different vertices".to_owned(),
                    ));
                } else {
                    first.insert(point, i);
                }
            }
        }
        PlaneMethod::NormalToEdge { at, .. } => {
            if !(0..=Proportion::ONE.billionths()).contains(&at.billionths()) {
                refused.push((
                    "method.at".to_owned(),
                    format!(
                        "plane {plane}'s method.at must be a proportion of the edge's length from 0 to 1, got {at}"
                    ),
                    "give at from 0, the edge's start, to 1, its end".to_owned(),
                ));
            }
        }
    }
    refused
}

/// The two origin axes lying in `plane`, in order: `xy`'s are x and y.
fn in_plane(plane: OriginPlane) -> (OriginAxis, OriginAxis) {
    match plane {
        OriginPlane::Xy => (OriginAxis::X, OriginAxis::Y),
        OriginPlane::Xz => (OriginAxis::X, OriginAxis::Z),
        OriginPlane::Yz => (OriginAxis::Y, OriginAxis::Z),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference_is_an_origin_word_then_an_id_then_a_name() {
        assert_eq!(
            PlaneReference::read("xz"),
            Some(PlaneReference::Origin(OriginPlane::Xz))
        );
        let id = FeatureId::new("w0000001").unwrap();
        assert_eq!(
            PlaneReference::read("w0000001"),
            Some(PlaneReference::Feature(id.clone()))
        );
        // A name always has a dot; text with no dot that isn't an ID is held as a name, for
        // the gate to refuse (an origin axis, `x`, among them).
        let name = "p0000001.pad.Face(G s0000001.sketch.Face1)";
        assert_eq!(
            PlaneReference::read(name),
            Some(PlaneReference::Face(ElementName::new(name).unwrap()))
        );
        assert_eq!(
            PlaneReference::read("x"),
            Some(PlaneReference::Face(ElementName::new("x").unwrap()))
        );
        // An ID's characters with a dot after them are a name's beginning, not an ID.
        assert_eq!(
            PlaneReference::read("w0000001.box.Face6"),
            Some(PlaneReference::Face(
                ElementName::new("w0000001.box.Face6").unwrap()
            ))
        );
        assert_eq!(PlaneReference::read(""), None);
        for text in ["xy", "w0000001", name] {
            assert_eq!(PlaneReference::read(text).unwrap().as_str(), text);
        }
        let read = PlaneReference::read("w0000001").unwrap();
        assert_eq!(
            (read.feature(), read.origin(), read.name()),
            (Some(&id), None, None)
        );
    }
}
