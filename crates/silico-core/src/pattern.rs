//! A linear pattern's, polar pattern's, and mirror's rebuild (docs/design/m6.0-patterns.md,
//! sections 2.4, 4.2, and 4.3): the instances it places, its references resolved from what
//! the kernel describes of them, each instance's placement worked out from its index and the
//! document's integers, never accumulated, and what each step's history says of its copies.
//! The recompute plans and runs the steps (`recompute`); the kernel places the copies and
//! runs the one boolean, deciding nothing (ARCHITECTURE.md, invariant 2).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::sync::Arc;

use silico_protocol::{
    ANGULAR_TOLERANCE, Axis, CopiesOp, EdgeCurve, EdgeDescription, FaceDescription, History,
    MAX_LENGTH, Placement, Rigid, SketchPlane, Surface, boolean_advice, vec3,
};

use crate::document::json::shown;
use crate::document::{
    ElementId, ElementName, FeatureId, Length, LinearDistribution, Made, NameField, Operation,
    OriginAxis, OriginOrName, PROBLEMS_LISTED, PatternFeature, PlaneReference, PolarDistribution,
    skipped_in_range,
};
use crate::error::{article, listed_first};
use crate::kernel::ElementKind;
use crate::naming::Instance;
use crate::references::cut_short;
use crate::sketch_feature::PatternStep;
use crate::{Error, ErrorCode};

/// Nanometres in a millimetre.
const NM_PER_MM: f64 = 1e6;

/// Nanodegrees in a degree.
const NDEG_PER_DEGREE: f64 = 1e9;

/// The pattern's type word (`linear_pattern`, `polar_pattern`, `mirror`), as its type's
/// own (`PatternFeature::word`); empty for a feature that isn't a pattern, which nothing
/// here is given.
fn word(operation: &Operation) -> &'static str {
    match operation.made() {
        Made::Pattern(kind) => kind.word(),
        _ => "",
    }
}

/// The counts a pattern's instances are indexed by, one a direction: a linear pattern's
/// directions', a polar pattern's one, a mirror's 2 (it's a pattern of two instances, N10).
pub(crate) fn counts(operation: &Operation) -> Vec<u32> {
    match operation {
        Operation::LinearPattern { directions, .. } => {
            directions.iter().map(|direction| direction.count).collect()
        }
        Operation::PolarPattern { count, .. } => vec![*count],
        Operation::Mirror { .. } => vec![2],
        _ => Vec::new(),
    }
}

/// The instances a pattern places: every one but the original and those `skip` leaves out
/// (those in range: a skip past a count takes nothing away, `skipped_in_range`), in `skip`'s
/// order, direction 1's offset first, each in its one spelling (N10). None for the identity:
/// a count of 1 in every direction, or every copy skipped (section 2.4).
pub(crate) fn placed(operation: &Operation) -> Vec<Instance> {
    let skipped = skipped(operation);
    instances(operation)
        .into_iter()
        .filter(|instance| !skipped.contains(instance.offsets()))
        .collect()
}

/// The instances `skip` leaves out that the pattern's counts reach (`skipped_in_range`), by
/// their offsets.
pub(crate) fn skipped(operation: &Operation) -> BTreeSet<&[u32]> {
    skipped_in_range(operation.skip(), &counts(operation))
        .into_iter()
        .map(|instance| instance.offsets())
        .collect()
}

/// Every instance of a pattern but the original, skipped or not, in `skip`'s order,
/// direction 1's offset first, each in its one spelling (N10).
pub(crate) fn instances(operation: &Operation) -> Vec<Instance> {
    let counts = counts(operation);
    // Every instance by its offsets, a direction at a time, direction 1 outer: (i) and
    // (i, 0) are one instance, written `i`, before (i, 1), so the order is the one `skip`
    // is written in. Built for as many directions as the pattern has (the gate allows two).
    let mut all: Vec<Vec<u32>> = vec![Vec::new()];
    for &count in &counts {
        all = all
            .into_iter()
            .flat_map(|before| {
                (0..count).map(move |offset| {
                    let mut offsets = before.clone();
                    offsets.push(offset);
                    offsets
                })
            })
            .collect();
    }
    all.iter()
        .filter_map(|offsets| Instance::new(offsets))
        .collect()
}

/// A pattern's values as its step's key holds them (section 2.4): `reversed`, each
/// distribution's kind and value, in nanometres or nanodegrees, each count, and `skip` as
/// written; the references aren't here, but in the step's digest of them.
pub(crate) fn values(operation: &Operation) -> String {
    use std::fmt::Write as _;
    let mut line = String::new();
    match operation {
        Operation::LinearPattern { directions, .. } => {
            for direction in directions {
                let (kind, length) = match direction.distribution {
                    LinearDistribution::Extent { length } => ("extent", length),
                    LinearDistribution::Spacing { length } => ("spacing", length),
                };
                let _ = write!(
                    line,
                    "direction {} {kind} {} {} ",
                    direction.reversed,
                    length.nm(),
                    direction.count
                );
            }
        }
        Operation::PolarPattern {
            reversed,
            distribution,
            count,
            ..
        } => {
            let (kind, angle) = match distribution {
                PolarDistribution::Extent { angle } => ("extent", angle),
                PolarDistribution::Spacing { angle } => ("spacing", angle),
            };
            let _ = write!(line, "turn {reversed} {kind} {} {count} ", angle.ndeg());
        }
        _ => line.push_str("mirror "),
    }
    line.push_str("skip");
    for instance in operation.skip() {
        line.push_str(" [");
        for (i, offset) in instance.offsets().iter().enumerate() {
            if i > 0 {
                line.push(',');
            }
            let _ = write!(line, "{offset}");
        }
        line.push(']');
    }
    line
}

/// A pattern's references, each its field's path and its text as written, a word or a name
/// alike: a linear pattern's `directions.N.along`, a polar pattern's `axis`, a mirror's
/// `plane`, each path as [`NameField`] writes it, where a name stored there is read
/// (`Operation::stored_names`).
pub(crate) fn references(operation: &Operation) -> Vec<(String, &str)> {
    match operation {
        Operation::LinearPattern { directions, .. } => directions
            .iter()
            .enumerate()
            .map(|(i, direction)| (NameField::Along(i).to_string(), direction.along.as_str()))
            .collect(),
        Operation::PolarPattern { axis, .. } => vec![(NameField::Axis.to_string(), axis.as_str())],
        Operation::Mirror { plane, .. } => vec![(NameField::Plane.to_string(), plane.as_str())],
        _ => Vec::new(),
    }
}

/// Each name `operation` stores, with its field's path and the kind of element its own word
/// says (the gate has checked the word is one the field takes; one that doesn't parse is
/// looked for as an edge, and refused there): what a pattern's step finds in its base's map,
/// and what the `pattern` read finds there too. `makers` says how each feature makes its
/// elements, to read the names.
pub(crate) fn wanted<'o>(
    operation: &'o Operation,
    makers: &dyn Fn(&FeatureId) -> Option<crate::naming::Maker>,
) -> Vec<(NameField, &'o ElementName, ElementKind)> {
    operation
        .stored_names()
        .map(|(field, name)| {
            let kind = crate::naming::Name::parse(name.as_str(), makers)
                .map_or(ElementKind::Edge, |parsed| parsed.kind());
            (field, name, kind)
        })
        .collect()
}

/// What the kernel describes of a referenced element (`describe`, M4.4).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Geometry {
    Face(FaceDescription),
    Edge(EdgeDescription),
}

/// A pattern's references resolved in 3D, `reversed` taken: a linear pattern's unit
/// direction for each of its directions, a polar pattern's axis (a point and a unit
/// direction, which it turns about right-handed), or a mirror's plane (a point and a unit
/// normal).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Resolved {
    Linear(Vec<[f64; 3]>),
    Polar(Axis),
    Mirror { origin: [f64; 3], normal: [f64; 3] },
}

/// An origin axis's unit direction.
pub(crate) fn unit(axis: OriginAxis) -> [f64; 3] {
    match axis {
        OriginAxis::X => [1.0, 0.0, 0.0],
        OriginAxis::Y => [0.0, 1.0, 0.0],
        OriginAxis::Z => [0.0, 0.0, 1.0],
    }
}

fn negated(v: [f64; 3]) -> [f64; 3] {
    v.map(|c| -c + 0.0)
}

/// A reference refused for what it is: `invalid_input`, naming the feature, the field, and
/// the element (decision 3, section 4.2).
pub(crate) fn wrong(
    id: &FeatureId,
    field: &str,
    name: &ElementName,
    is: &str,
    suggestion: &str,
) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!("{field}, {}, {is}", shown(name.as_str())),
    )
    .with_feature(id.as_str())
    .with_parameter(field)
    .with_element(cut_short(name.as_str()))
    .with_suggestion(suggestion)
}

/// What an element is, in a refusal's words: `a circle`, `a cylinder face`.
pub(crate) fn what(geometry: &Geometry) -> String {
    match geometry {
        Geometry::Edge(EdgeDescription {
            curve: EdgeCurve::Other,
            ..
        }) => "an edge of a curve OCCT doesn't type".to_owned(),
        Geometry::Face(FaceDescription {
            surface: Surface::Other,
            ..
        }) => "a face of a surface OCCT doesn't type".to_owned(),
        Geometry::Edge(edge) => article(crate::elements::curve_type(&edge.curve).word()),
        Geometry::Face(face) => format!(
            "{} face",
            article(crate::elements::surface_type(&face.surface).word())
        ),
    }
}

/// A linear pattern's direction from a named element: a straight edge from its start to its
/// end, or a planar face along its outward normal, exactly as `describe` gives them
/// (decision 3), as a unit vector.
fn direction_of(
    id: &FeatureId,
    field: &str,
    name: &ElementName,
    geometry: &Geometry,
) -> Result<[f64; 3], Error> {
    let base = "name a straight edge or a planar face, or give x, y, or z";
    match geometry {
        Geometry::Edge(EdgeDescription {
            curve: EdgeCurve::Line,
            start,
            end,
            ..
        }) => Ok(vec3::normalize(vec3::sub(*end, *start))),
        Geometry::Face(FaceDescription {
            surface: Surface::Plane { normal, .. },
            orientation,
            ..
        }) => {
            if orientation.has_outside() {
                Ok(vec3::normalize(*normal))
            } else {
                Err(wrong(
                    id,
                    field,
                    name,
                    "is a face with no outside: the solid holds it within itself, so it points no way",
                    "name a face of the solid's boundary, or an edge",
                ))
            }
        }
        other => {
            let circle = matches!(
                other,
                Geometry::Edge(EdgeDescription {
                    curve: EdgeCurve::Circle { .. },
                    ..
                })
            );
            let suggestion = if circle {
                format!("{base}; a circle is a polar pattern's axis")
            } else {
                base.to_owned()
            };
            Err(wrong(
                id,
                field,
                name,
                &format!(
                    "is {}: a direction is a straight edge or a planar face",
                    what(other)
                ),
                &suggestion,
            ))
        }
    }
}

/// A polar pattern's axis from a named element: a straight edge, from its start to its end,
/// or a circular edge, about its circle's axis through its centre (decision 3).
fn axis_of(id: &FeatureId, name: &ElementName, geometry: &Geometry) -> Result<Axis, Error> {
    match geometry {
        Geometry::Edge(EdgeDescription {
            curve: EdgeCurve::Line,
            start,
            end,
            ..
        }) => Ok(Axis {
            origin: *start,
            direction: vec3::normalize(vec3::sub(*end, *start)),
        }),
        Geometry::Edge(EdgeDescription {
            curve: EdgeCurve::Circle { axis, .. },
            ..
        }) => Ok(Axis {
            origin: axis.origin,
            direction: vec3::normalize(axis.direction),
        }),
        other => Err(wrong(
            id,
            "axis",
            name,
            &format!("is {}: an axis is a straight or circular edge", what(other)),
            "name a straight or circular edge, or give x, y, or z",
        )),
    }
}

/// A mirror's plane from a named planar face: its normal, and its origin the global origin
/// projected onto it, o = n(n·p) (docs/ports/attacher.md, F2), p the plane's own location.
fn plane_of(
    id: &FeatureId,
    name: &ElementName,
    geometry: &Geometry,
) -> Result<([f64; 3], [f64; 3]), Error> {
    match geometry {
        Geometry::Face(FaceDescription {
            surface: Surface::Plane { normal, location },
            ..
        }) => {
            let n = vec3::normalize(*normal);
            let along = vec3::dot(n, *location);
            Ok((n.map(|c| c * along + 0.0), n))
        }
        other => Err(wrong(
            id,
            "plane",
            name,
            &format!("is {}: a mirror plane is a planar face", what(other)),
            "name a planar face, or give xy, xz, or yz",
        )),
    }
}

/// How a reference is said in a message: an origin word bare, a name quoted and cut short.
fn said<O: Copy>(reference: &OriginOrName<O>, text: &str) -> String {
    match reference {
        OriginOrName::Origin(_) => text.to_owned(),
        OriginOrName::Name(_) => shown(text),
    }
}

/// Whether two unit directions are parallel, either way, within OCCT's angular tolerance, as
/// `gp_Dir::IsParallel` takes them (decision 11): the angle between them, by its sine and
/// cosine, within 1e-12 radians of none or of a half turn.
pub(crate) fn parallel(a: [f64; 3], b: [f64; 3]) -> bool {
    let angle = libm::atan2(vec3::norm(vec3::cross(a, b)), vec3::dot(a, b));
    angle <= ANGULAR_TOLERANCE || PI - angle <= ANGULAR_TOLERANCE
}

/// `operation`'s references resolved, feature `id`'s, each named element's geometry as
/// `geometry` describes it (found in the base's map, which the caller has done: a name that
/// finds nothing is `reference_broken` before this). An origin word is exact; a name is read
/// from its element's description and checked for its kind (decision 3); `reversed` negates
/// a linear direction or a polar axis; two parallel directions are refused (decision 11). A
/// mirror about a plane feature mirrors about `placed`, that plane as placed: its origin n·d
/// and its normal, which way it points changing nothing (docs/ports/construction-planes.md,
/// section 7.2).
pub(crate) fn resolve(
    id: &FeatureId,
    operation: &Operation,
    placed: Option<crate::plane::PlaneAt>,
    geometry: &mut dyn FnMut(&ElementName) -> Result<Geometry, Error>,
) -> Result<Resolved, Error> {
    match operation {
        Operation::LinearPattern { directions, .. } => {
            let mut resolved = Vec::with_capacity(directions.len());
            for (i, direction) in directions.iter().enumerate() {
                let field = format!("directions.{i}.along");
                let along = match &direction.along {
                    OriginOrName::Origin(axis) => unit(*axis),
                    OriginOrName::Name(name) => direction_of(id, &field, name, &geometry(name)?)?,
                };
                resolved.push(if direction.reversed {
                    negated(along)
                } else {
                    along
                });
            }
            if let ([first, second], [d0, d1]) = (directions.as_slice(), resolved.as_slice())
                && parallel(*d0, *d1)
            {
                let mut error = Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "linear_pattern {id}'s directions are parallel: directions.1.along, {}, runs along directions.0.along, {}, so copies would land on copies",
                        said(&second.along, second.along.as_str()),
                        said(&first.along, first.along.as_str())
                    ),
                )
                .with_feature(id.as_str())
                .with_parameter("directions.1.along")
                .with_cause("the two directions are within 1e-12 radians of each other, either way (OCCT's Precision::Angular)")
                .with_suggestion("give directions.1 another way, or drop it and raise directions.0.count");
                if let Some(name) = second.along.name() {
                    error = error.with_element(cut_short(name.as_str()));
                }
                return Err(error);
            }
            Ok(Resolved::Linear(resolved))
        }
        Operation::PolarPattern { axis, reversed, .. } => {
            let mut axis = match axis {
                OriginOrName::Origin(word) => Axis {
                    origin: [0.0; 3],
                    direction: unit(*word),
                },
                OriginOrName::Name(name) => axis_of(id, name, &geometry(name)?)?,
            };
            if *reversed {
                axis.direction = negated(axis.direction);
            }
            Ok(Resolved::Polar(axis))
        }
        Operation::Mirror { plane, .. } => {
            let (origin, normal) = match plane {
                PlaneReference::Origin(plane) => ([0.0; 3], SketchPlane::from(*plane).normal()),
                PlaneReference::Face(name) => plane_of(id, name, &geometry(name)?)?,
                PlaneReference::Feature(feature) => match placed {
                    Some(at) => (at.origin(), at.normal),
                    None => {
                        return Err(Error::bug(format!(
                            "a mirror about plane {feature} was resolved before the plane was placed"
                        ))
                        .with_feature(id.as_str()));
                    }
                },
            };
            Ok(Resolved::Mirror { origin, normal })
        }
        _ => Err(
            Error::bug("a feature that isn't a pattern was resolved as one")
                .with_feature(id.as_str()),
        ),
    }
}

/// How far a linear direction moves instance offset `i`, in millimetres: `i · L / (count −
/// 1)` for an extent, `i · L` taken exactly in nanometres and divided once, or `i · S` for a
/// spacing (section 2.4).
pub(crate) fn linear_step(distribution: LinearDistribution, count: u32, i: u32) -> f64 {
    let (length, divisor) = match distribution {
        LinearDistribution::Extent { length } => (length, i128::from(count.saturating_sub(1))),
        LinearDistribution::Spacing { length } => (length, 1),
    };
    if divisor == 0 {
        return 0.0;
    }
    // Exact: at most 999 × 1e12 nm, below 2^53; and the divisor at most 999 × 1e6.
    let along = i128::from(i) * i128::from(length.nm());
    along as f64 / (divisor as f64 * NM_PER_MM)
}

/// How far a polar pattern turns `instance`, in degrees ([`polar_degrees`] of its one
/// offset); none for another type's. What its placement turns by, and the read says.
pub(crate) fn polar_turn(operation: &Operation, instance: &Instance) -> Option<f64> {
    match operation {
        Operation::PolarPattern {
            distribution,
            count,
            ..
        } => Some(polar_degrees(
            *distribution,
            *count,
            instance.offsets().first().copied().unwrap_or(0),
        )),
        _ => None,
    }
}

/// How far a polar pattern turns instance `k`, in degrees: `k · A / count` for an extent of
/// exactly 360°, `k · A / (count − 1)` for any other extent, or `k · A` for a spacing, `k · A`
/// exact in nanodegrees and divided once (section 2.4, decision 5).
pub(crate) fn polar_degrees(distribution: PolarDistribution, count: u32, k: u32) -> f64 {
    let (angle, divisor) = match distribution {
        PolarDistribution::Extent { angle } if angle.ndeg() == crate::document::TURN_NDEG => {
            (angle, i128::from(count))
        }
        PolarDistribution::Extent { angle } => (angle, i128::from(count.saturating_sub(1))),
        PolarDistribution::Spacing { angle } => (angle, 1),
    };
    if divisor == 0 {
        return 0.0;
    }
    let turned = i128::from(k) * i128::from(angle.ndeg());
    turned as f64 / (divisor as f64 * NDEG_PER_DEGREE)
}

/// Each instance's placement, `instances` in order, of feature `id`'s `operation` with its
/// references `resolved`: worked out from its index and the document's integers, never from
/// another instance's (section 2.4), and checked by the kernel's own rules for a placement
/// (`check_copies`) before any is sent, each failure worded for its instance (section 4.2).
pub(crate) fn placements(
    id: &FeatureId,
    operation: &Operation,
    resolved: &Resolved,
    instances: &[Instance],
) -> Result<Vec<Rigid>, Error> {
    let kind = word(operation);
    instances
        .iter()
        .map(|instance| {
            let placement = placement(operation, resolved, instance).ok_or_else(|| {
                Error::bug("a pattern's references were resolved as another type's")
                    .with_feature(id.as_str())
            })?;
            match Placement::from(placement).check() {
                Ok(()) => Ok(placement),
                Err(invalid) => Err(unplaceable(
                    id,
                    kind,
                    instance,
                    &placement,
                    &invalid.message,
                )),
            }
        })
        .collect()
}

/// Instance `instance`'s placement, of `operation` with its references `resolved`: a linear
/// instance's move, i · s₁ · d₁ + j · s₂ · d₂; a polar instance's turn about the axis; a
/// mirror's reflection in its plane (section 2.4). Unchecked: [`placements`] checks each by
/// the kernel's rules. None where `resolved` is another type's than `operation`.
pub(crate) fn placement(
    operation: &Operation,
    resolved: &Resolved,
    instance: &Instance,
) -> Option<Rigid> {
    let offsets = instance.offsets();
    let offset = |d: usize| offsets.get(d).copied().unwrap_or(0);
    match (operation, resolved) {
        (Operation::LinearPattern { directions, .. }, Resolved::Linear(along)) => {
            let mut moved = [0.0; 3];
            for (d, (direction, unit)) in directions.iter().zip(along).enumerate() {
                let step = linear_step(direction.distribution, direction.count, offset(d));
                for (m, u) in moved.iter_mut().zip(unit) {
                    *m += u * step;
                }
            }
            Some(Rigid::Translation {
                offset: moved.map(|c| c + 0.0),
            })
        }
        (Operation::PolarPattern { .. }, Resolved::Polar(axis)) => Some(Rigid::Rotation {
            axis: *axis,
            angle: silico_protocol::radians(polar_turn(operation, instance)?),
        }),
        (Operation::Mirror { .. }, Resolved::Mirror { origin, normal }) => Some(Rigid::Mirror {
            origin: *origin,
            normal: *normal,
        }),
        _ => None,
    }
}

/// A placement the kernel's rules refuse, worded for its instance (section 4.2): one moved
/// past a kilometre along an axis, which two directions together can do though the gate
/// passed each, or else the rule's own words.
fn unplaceable(
    id: &FeatureId,
    kind: &str,
    instance: &Instance,
    placement: &Rigid,
    why: &str,
) -> Error {
    let parameter = match placement {
        Rigid::Translation { .. } | Rigid::TurnedAndMoved { .. } => "directions",
        Rigid::Rotation { .. } => "axis",
        Rigid::Mirror { .. } => "plane",
    };
    let past = match placement {
        Rigid::Translation { offset } | Rigid::TurnedAndMoved { offset, .. } => offset
            .iter()
            .zip(["x", "y", "z"])
            .find(|(c, _)| c.abs() > MAX_LENGTH),
        _ => None,
    };
    let error = match past {
        Some((c, axis)) => {
            let along = if *c < 0.0 {
                format!("-{axis}")
            } else {
                axis.to_owned()
            };
            let distance = Length::rounded(c.abs())
                .map_or_else(|| format!("{}", c.abs()), |length| length.to_string());
            Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{kind} {id} would move instance {instance} {distance} mm along {along}, past the {} mm (a kilometre) a copy may move",
                    silico_protocol::format_number(MAX_LENGTH)
                ),
            )
            .with_suggestion(
                "lower a count or a spacing, so every instance stays within a kilometre of the original",
            )
        }
        None => Error::new(
            ErrorCode::InvalidInput,
            format!("{kind} {id} can't place instance {instance}: {why}"),
        )
        .with_suggestion("change the directions, the axis, or the plane, or the distribution"),
    };
    error
        .with_feature(id.as_str())
        .with_parameter(parameter)
        .with_element(instance.to_string())
}

/// What one step's history says of its copies (section 4.2, *Every verdict kept*; 4.3):
/// which instances' copies lie off the base, and which changed nothing; and how many of the
/// result's solids the base's faces lie in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepVerdict {
    /// The original the step copies, none for a whole solid's copies.
    pub original: Option<FeatureId>,
    /// Whether the step fuses its copies or cuts them.
    pub op: CopiesOp,
    /// How many solids the result has.
    pub solids: u32,
    /// How many of them the base's faces lie in.
    pub base_solids: u32,
    /// The instances any of whose copy's faces lies in a solid other than the one holding
    /// the base's faces, in `skip`'s order: none where the base's faces lie in more than one.
    pub off_base: Vec<Instance>,
    /// The instances a copy of which changed nothing, by the history's fates (section 4.3's
    /// rule, [`nothing_changed`]): none of its faces in the result, or each of them also an
    /// earlier input's; an instance of a hole of several points where any one of its holes'
    /// copies did (docs/ports/hole.md, decision 7), in `skip`'s order.
    pub changed_nothing: Vec<Instance>,
    /// The original's hole points in ID order, each instance's copies in a row, where it's
    /// a hole; none for any other original.
    pub points: Arc<[ElementId]>,
    /// Each copy that changed nothing, in the request's order (instances in `skip`'s order,
    /// each one's holes in their points' order): the warning's words name each (section
    /// 4.3, Fable, 2026-12-04).
    pub idle: Vec<Idle>,
}

/// A copy of a step that changed nothing (section 4.3): its instance, which of the
/// original's holes it copies (its index in [`StepVerdict::points`]; 0 for any other
/// original), and how it changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Idle {
    pub instance: Instance,
    pub hole: usize,
    pub how: Nothing,
}

/// The faces of the result each of input `input`'s faces is, kept or modified into.
pub(crate) fn result_faces(history: &History, input: usize) -> BTreeSet<u32> {
    history
        .inputs
        .get(input)
        .map_or_else(BTreeSet::new, |input| {
            input
                .faces
                .iter()
                .flat_map(|fate| {
                    fate.kept.into_iter().chain(
                        fate.modified
                            .iter()
                            .filter(|r| r.element.kind == ElementKind::Face)
                            .map(|r| r.element.index),
                    )
                })
                .collect()
        })
}

/// How an input of a copies step changed nothing (docs/design/m6.0-patterns.md, section 4.3,
/// Fable, 2026-12-03): the two cases the rule meets, which the warnings word apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nothing {
    /// None of its faces is in the result: it misses the base or lies inside it.
    Missed,
    /// Each of its faces in the result is also an earlier input's: it lands exactly on what
    /// is already there (OCCT gives two inputs' faces one face of the result only where it
    /// found them the same face).
    Landed,
}

/// Which inputs of a copies step `op` the boolean's cells show changing the base
/// (docs/ports/boolean-cells.md): a cut's input that holds a cell of the base no earlier
/// input holds, which it alone of them removes; a fuse's that holds a cell neither the base
/// nor an earlier input holds, which it alone of them adds. Indexed by input, the base's
/// `false`. Public so the kernel's tests can check this very rule against what the real
/// boolean removes or adds.
pub fn changes_by_cells(history: &History, op: CopiesOp) -> Vec<bool> {
    let mut changes = vec![false; history.inputs.len()];
    for cell in &history.cells {
        let base = cell.first() == Some(&0);
        let first = match op {
            CopiesOp::Cut if base => cell.get(1),
            CopiesOp::Fuse if !base => cell.first(),
            CopiesOp::Cut | CopiesOp::Fuse => None,
        };
        if let Some(change) = first.and_then(|&k| changes.get_mut(k as usize)) {
            *change = true;
        }
    }
    changes
}

/// What each input of `history`, a copies step `op`, changed (section 4.3's rule): an input,
/// a pattern's copy or a hole's hole, changes nothing when the boolean's cells show it
/// removing or adding no cell an earlier input doesn't ([`changes_by_cells`]), and by its
/// faces, none of them generates anything an earlier input's faces don't generate too, and
/// every face of the result one of its faces is kept as or modified into is also one a face
/// of an earlier input is: the base, and the inputs before it in the request. The faces say
/// how it changed nothing, missed or landed; the cells keep a copy that cuts or adds from
/// being named when its own faces lie wholly in other copies. So of copies that land on each
/// other the first changes something and the later ones nothing; a copy that lands on
/// what's there meets what the earlier one met, so the section edges it's reported
/// generating are the earlier one's too. Indexed by input, the base's `None`.
pub(crate) fn nothing_changed(history: &History, op: CopiesOp) -> Vec<Option<Nothing>> {
    let changes = changes_by_cells(history, op);
    let made = |input: usize| -> BTreeSet<(ElementKind, u32)> {
        history
            .inputs
            .get(input)
            .map_or_else(BTreeSet::new, |input| {
                input
                    .faces
                    .iter()
                    .flat_map(|fate| fate.generated.iter())
                    .map(|r| (r.element.kind, r.element.index))
                    .collect()
            })
    };
    let mut earlier = result_faces(history, 0);
    let mut generated = made(0);
    let mut out = vec![None];
    for input in 1..history.inputs.len() {
        let faces = result_faces(history, input);
        let its = made(input);
        out.push(
            if changes.get(input).copied().unwrap_or(false) || !its.is_subset(&generated) {
                None
            } else if faces.is_empty() {
                Some(Nothing::Missed)
            } else if faces.is_subset(&earlier) {
                Some(Nothing::Landed)
            } else {
                None
            },
        );
        earlier.extend(faces);
        generated.extend(its);
    }
    out
}

/// What step `history` says of its copies, each instance `n` copies in a row from input 1,
/// n the original's hole `points` or else 1 (`instances[i]`'s at inputs 1 + i·n onward):
/// an instance off the base where any of its copies is, and each copy that changed nothing
/// (section 4.3's rule), its instance named where any of its copies did (docs/ports/hole.md,
/// decision 7).
pub(crate) fn verdict(
    history: &History,
    instances: &[Instance],
    points: &Arc<[ElementId]>,
    original: Option<FeatureId>,
    op: CopiesOp,
) -> StepVerdict {
    let mut solid_of: BTreeMap<u32, usize> = BTreeMap::new();
    for (s, faces) in history.topology.solid_faces.iter().enumerate() {
        for &face in faces {
            solid_of.entry(face).or_insert(s);
        }
    }
    let solids_of = |faces: &BTreeSet<u32>| -> BTreeSet<usize> {
        faces
            .iter()
            .filter_map(|face| solid_of.get(face).copied())
            .collect()
    };
    let base = solids_of(&result_faces(history, 0));
    let nothing = nothing_changed(history, op);
    let mut off_base = Vec::new();
    let mut changed_nothing = Vec::new();
    let mut idle = Vec::new();
    let holes = points.len().max(1);
    // A base in pieces names no instance (open decision 4(a)): the step is refused, and a
    // copy that lands on another, which the fuzzy value that parted the base can make of
    // copies a hair apart, says nothing of it.
    let whole_base = base.len() <= 1;
    for (k, instance) in instances.iter().enumerate() {
        let inputs = (1 + k * holes)..(1 + (k + 1) * holes);
        let copies: Vec<BTreeSet<u32>> = inputs
            .clone()
            .map(|input| result_faces(history, input))
            .collect();
        let its: Vec<Idle> = inputs
            .enumerate()
            .filter_map(|(hole, input)| {
                let how = nothing.get(input).copied().flatten()?;
                Some(Idle {
                    instance: instance.clone(),
                    hole,
                    how,
                })
            })
            .collect();
        if !its.is_empty() && whole_base {
            changed_nothing.push(instance.clone());
            idle.extend(its);
        }
        if let [held] = base.iter().copied().collect::<Vec<_>>().as_slice()
            && copies
                .iter()
                .any(|faces| solids_of(faces).iter().any(|s| s != held))
        {
            off_base.push(instance.clone());
        }
    }
    StepVerdict {
        original,
        op,
        solids: history.result.solids,
        base_solids: u32::try_from(base.len()).unwrap_or(u32::MAX),
        off_base,
        changed_nothing,
        points: Arc::clone(points),
        idle,
    }
}

/// The most instances a message names, the rest counted (`…, and 989 more`); `elements`
/// holds the first [`PROBLEMS_LISTED`].
pub(crate) const SAID: usize = 10;

/// `items` as a message lists them: the first [`SAID`], the rest counted (`…, and 989 more`).
pub(crate) fn first_said(items: &[String]) -> String {
    listed_first(items.get(..SAID).unwrap_or(items), items.len())
}

/// `the copy of instance 3` or `the copies of instances 3 and 4`, of `original`'s where a
/// pattern copies several, and whether it's plural.
fn copies_of(instances: &[Instance], original: Option<&FeatureId>) -> (String, bool) {
    let texts: Vec<String> = instances.iter().map(Instance::to_string).collect();
    let whose = original.map_or_else(String::new, |o| format!("{o}'s "));
    match texts.as_slice() {
        [one] => (format!("the copy of {whose}instance {one}"), false),
        _ => (
            format!("the copies of {whose}instances {}", first_said(&texts)),
            true,
        ),
    }
}

/// How many pieces `n` is, in words where it's short.
fn pieces(n: u32) -> String {
    match n {
        2 => "two".to_owned(),
        3 => "three".to_owned(),
        n => n.to_string(),
    }
}

/// `value` to three significant figures, for an "about".
fn about(value: f64) -> String {
    if value <= 0.0 || !value.is_finite() {
        return silico_protocol::format_number(value);
    }
    let scale = libm::pow(10.0, 2.0 - libm::floor(libm::log10(value)));
    silico_protocol::format_number(libm::round(value * scale) / scale)
}

/// A step's result of more than one solid refused (S5, decision 6, open decision 4(a)),
/// `kernel_failed`, naming feature `id`, a `kind` of pattern, built on `base`: copies off
/// the base, named, for a fuse whose base's faces lie in one solid; a base cut in pieces; or
/// a base a fuse leaves in pieces, with how near faces are joined at this size, from the
/// result's tight box `bounds` (the copies' and the base's, which the boolean's fuzzy value
/// is a millionth of). `step` says whose copies they are, where the pattern copies several
/// originals, and whether they're on the base itself or on what an earlier step made of it.
/// None for a result of one solid. Whether a copy off the base touches it isn't measured,
/// only which solids their faces are in, so the message doesn't say.
pub(crate) fn solids_refused(
    id: &FeatureId,
    kind: PatternFeature,
    base: &FeatureId,
    verdict: &StepVerdict,
    step: PatternStep<'_>,
    bounds: Option<[[f64; 3]; 2]>,
) -> Option<Error> {
    let n = verdict.solids;
    if n <= 1 {
        return None;
    }
    let word = kind.word();
    let (who, onto) = (step.who(word, id.as_str()), step.onto(base.as_str()));
    let failed =
        |message: String| Error::new(ErrorCode::KernelFailed, message).with_feature(id.as_str());
    if verdict.op == CopiesOp::Cut {
        return Some(
            failed(format!(
                "{who} cuts {onto} in {}: the result is {n} solids",
                pieces(n)
            ))
            .with_suggestion("shorten or move the copies so the base stays one piece"),
        );
    }
    if verdict.base_solids == 1 && !verdict.off_base.is_empty() {
        let (copies, plural) = copies_of(&verdict.off_base, step.copying);
        let (are, apart) = if plural {
            ("aren't", "they don't touch the base, or meet it")
        } else {
            ("isn't", "it doesn't touch the base, or meets it")
        };
        // A mirror has no count, and nothing to skip.
        let instead = match kind {
            PatternFeature::Mirror => {
                "move what it copies, or its plane, so the copy touches the base"
            }
            PatternFeature::Linear | PatternFeature::Polar => {
                "lower count so every instance touches the base, add those that don't to skip, or move the pattern onto the base"
            }
        };
        let elements: Vec<String> = verdict
            .off_base
            .iter()
            .take(PROBLEMS_LISTED)
            .map(Instance::to_string)
            .collect();
        return Some(
            failed(format!(
                "{word} {id} makes {n} solids: {copies} {are} in one solid with the base"
            ))
            .with_elements(elements)
            .with_elements_total(verdict.off_base.len() as u64)
            .with_suggestion(boolean_advice(Some(&format!(
                "if {apart} only along an edge or at a point, {instead}"
            )))),
        );
    }
    let mut error = failed(format!(
        "{who} makes {n} solids of {onto} and its copies, not one: {} faces lie in {} of them",
        step.whose(),
        verdict.base_solids
    ))
    .with_suggestion(boolean_advice(Some(
        "if the copies reach far from the base, keep them nearer to it",
    )));
    if let Some([low, high]) = bounds {
        let across = vec3::norm(vec3::sub(high, low));
        error = error.with_cause(format!(
            "the base and the copies are about {} mm across together, and on a part this size faces within about {} mm are joined",
            about(across),
            about(across * 1e-6)
        ));
    }
    Some(error)
}

/// What one step's warning says (section 4.3): its original where a pattern copies several,
/// whether it fuses, the original's hole points where it's a hole, and the copies that
/// changed nothing.
pub(crate) struct StepWords<'a> {
    pub original: Option<&'a FeatureId>,
    pub fuses: bool,
    pub points: &'a [ElementId],
    pub idle: &'a [Idle],
}

/// The most hole points a step's words name, the rest counted (`and copies of 3 more holes`).
const POINTS_SAID: usize = 10;

/// The verb and why of copies that changed nothing: one or several, missed or landed.
fn verb_and_why(fuses: bool, plural: bool, how: Nothing) -> (&'static str, &'static str) {
    let verb = match (fuses, plural) {
        (true, true) => "add nothing",
        (true, false) => "adds nothing",
        (false, true) => "remove nothing",
        (false, false) => "removes nothing",
    };
    let why = match (how, plural) {
        (Nothing::Missed, true) => "no face of theirs is in the result",
        (Nothing::Missed, false) => "none of its faces is in the result",
        (Nothing::Landed, true) => {
            "each face of theirs in the result is also the base's or an earlier copy's"
        }
        (Nothing::Landed, false) => {
            "each of its faces in the result is also the base's or an earlier copy's"
        }
    };
    (verb, why)
}

/// A step's clauses: of a hole, for each point in ID order (at most [`POINTS_SAID`], the
/// rest counted), those of its copies that missed, then those that landed, by instance;
/// of any other original, its instances that missed, then those that landed.
fn step_clauses(step: &StepWords<'_>, original: Option<&FeatureId>) -> Vec<String> {
    // `the hole`, or `h0000001's hole` where a pattern copies several originals.
    let whose = original.map_or_else(|| "the ".to_owned(), |o| format!("{o}'s "));
    let instances = |hole: usize, how: Nothing| -> Vec<Instance> {
        step.idle
            .iter()
            .filter(|i| i.hole == hole && i.how == how)
            .map(|i| i.instance.clone())
            .collect()
    };
    let mut clauses = Vec::new();
    if step.points.is_empty() {
        for how in [Nothing::Missed, Nothing::Landed] {
            let these = instances(0, how);
            if these.is_empty() {
                continue;
            }
            let (copies, plural) = copies_of(&these, original);
            let (verb, why) = verb_and_why(step.fuses, plural, how);
            clauses.push(format!("{copies} {verb} ({why})"));
        }
        return clauses;
    }
    let holes: BTreeSet<usize> = step.idle.iter().map(|i| i.hole).collect();
    for &hole in holes.iter().take(POINTS_SAID) {
        let point = step
            .points
            .get(hole)
            .map_or_else(String::new, ToString::to_string);
        for how in [Nothing::Missed, Nothing::Landed] {
            let these = instances(hole, how);
            let texts: Vec<String> = these.iter().map(Instance::to_string).collect();
            let plural = texts.len() > 1;
            let (verb, why) = verb_and_why(step.fuses, plural, how);
            match texts.as_slice() {
                [] => {}
                [one] => clauses.push(format!(
                    "the copy of {whose}hole at point {point} in instance {one} {verb} ({why})"
                )),
                _ => clauses.push(format!(
                    "the copies of {whose}hole at point {point} in instances {} {verb} ({why})",
                    first_said(&texts)
                )),
            }
        }
    }
    match holes.len().saturating_sub(POINTS_SAID) {
        0 => {}
        1 => clauses.push("and copies of 1 more hole".to_owned()),
        more => clauses.push(format!("and copies of {more} more holes")),
    }
    clauses
}

/// The warning's words (section 4.3) for a pattern `id` of `kind` whose steps changed
/// nothing of these copies: each step's clauses, naming the original where there are
/// several, joined by "; ". None if no step has any.
pub(crate) fn changed_nothing_message(
    id: &FeatureId,
    kind: &str,
    steps: &[StepWords<'_>],
) -> Option<String> {
    let several = steps.len() > 1;
    let clauses: Vec<String> = steps
        .iter()
        .flat_map(|step| step_clauses(step, if several { step.original } else { None }))
        .collect();
    if clauses.is_empty() {
        return None;
    }
    Some(format!("{kind} {id}: {}", clauses.join("; ")))
}

#[cfg(test)]
mod tests;
