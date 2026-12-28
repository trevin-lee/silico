//! M4.5's measures (docs/design/m4.1-command-api.md, section 7; docs/ports/measure.md):
//! `mass_properties`, a solid's volume, area, and centre of mass as M1's `measure` gives
//! them (OCCT's integration, asked for a relative 1e-9: docs/ports/measure.md lists the
//! shapes it's known to miss that on), read from its rebuild's summary, so it asks the
//! kernel nothing: volume and area as the feature's rebuilt fingerprint holds them, as
//! `format` writes it, to a millionth of a mm³ and mm² (a stored fingerprint that differs
//! is `check`'s drift); the centre rounded to the nanometre, as the fingerprint's `center`
//! holds it; and, from the model's own document, what the solid is made of and its mass, that
//! volume by its material's density, or why it has none
//! (docs/design/quantities-and-materials.md, sections 6 and 8).
//! `distance` between two elements by name, the least as OCCT
//! measures it, with their centres', normal, and centre-to-element distances; and `angle`
//! between two, from their geometry.

use std::cmp::Ordering;
use std::fmt;

use super::elements::summarized;
use super::lookup::{Kinds, Lookup};
use super::{ModelChoice, Problems, ReadCommand, Running, SessionId, Sessions};
use crate::document::json::shown;
use crate::document::{
    Angle, BodyMaterials, Density, Document, ElementName, FeatureId, Fingerprint, Length,
    MATERIAL_DECIMALS, MEASURE_DECIMALS, MaterialFrom, MaterialId, Measure, write_decimal,
};
use crate::error::article;
use crate::kernel::{
    Clients, EdgeCurve, EdgeDescription, ElementKind, ElementRef, FaceDescription, Kernel,
    KernelRequest, ShapeData, Surface,
};
use crate::naming::ElementMap;
use crate::pool::Outcome;
use crate::recompute::Model;
use crate::{Error, ErrorCode};
use silico_protocol::vec3::{cross, dot, sub};

impl<P: Clients + 'static> Sessions<P> {
    /// `mass_properties` (M4.5): the mass properties of the feature `feature`'s solid, or of
    /// every body, of the model `model` names (decision 33) ([`mass_properties`]).
    pub fn mass_properties(
        &self,
        session: &SessionId,
        model: ModelChoice,
        feature: Option<FeatureId>,
    ) -> Running<Bodies> {
        self.read_model(session, ReadCommand::MassProperties, model, move |read| {
            mass_properties(read.model(), feature.as_ref())
        })
    }

    /// `distance` (M4.5): the least distance between the two elements `elements` names, of
    /// the model `model` names, measured on the read's own client of the kernel
    /// ([`distance`]).
    pub fn distance(
        &self,
        session: &SessionId,
        model: ModelChoice,
        elements: [String; 2],
        feature: Option<FeatureId>,
    ) -> Running<DistanceAnswer> {
        self.read_model(session, ReadCommand::Distance, model, move |read| {
            distance(read.model(), read.kernel(), &elements, feature.as_ref())
        })
    }

    /// `angle` (M4.5): the angle between the two elements `elements` names, of the model
    /// `model` names, from their geometry, asking the kernel nothing ([`angle`]).
    pub fn angle(
        &self,
        session: &SessionId,
        model: ModelChoice,
        elements: [String; 2],
        feature: Option<FeatureId>,
    ) -> Running<AngleAnswer> {
        self.read_model(session, ReadCommand::Angle, model, move |read| {
            angle(read.model(), &elements, feature.as_ref())
        })
    }
}

/// A solid's mass properties: its volume (mm³) and area (mm²), to 6 decimals, as its
/// fingerprint holds them; its centre of mass, to the nanometre; what it's made of; and its
/// mass.
#[derive(Debug, Clone, PartialEq)]
pub struct MassProperties {
    /// The feature whose solid it is.
    pub feature: FeatureId,
    pub volume: Measure,
    pub area: Measure,
    /// Right whatever the solid is made of: a body is one material.
    pub center_of_mass: [Length; 3],
    /// The material in force for it, in the document the model was built from, and where
    /// that's set; none where neither its body nor the part has one.
    pub material: Option<(MaterialId, MaterialFrom)>,
    /// Its mass; or, where it has no material, or its material no density, why it has none
    /// and what to do. No density is ever assumed.
    pub mass: Result<Mass, Error>,
}

/// A mass's decimals, in grams: a millionth of a gram.
const MASS_DECIMALS: u32 = 6;

/// A mass in grams, to 6 decimals: millionths in an `i128`, as a [`Measure`] is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mass(i128);

/// 10¹²: a volume's millionths of a mm³ times a density's millionths of a kg/m³, over this,
/// are a mass's millionths of a gram. 1 mm³ is 10⁻⁹ m³, so 1 mm³ of 1 kg/m³ is 10⁻⁹ kg,
/// which is a millionth of a gram itself: what's left to divide by is the two millionths.
const PER_MILLIONTH_OF_A_GRAM: i128 = 10_i128.pow(MEASURE_DECIMALS + MATERIAL_DECIMALS);

impl Mass {
    /// `millionths` of a gram.
    pub const fn from_millionths(millionths: i128) -> Self {
        Mass(millionths)
    }

    pub const fn millionths(self) -> i128 {
        self.0
    }

    /// The mass of `volume` at `density`, worked out in integers and rounded once, to a
    /// millionth of a gram, ties to even.
    ///
    /// Any volume a [`Measure`] holds has one: `density` is a document's, at most 100,000
    /// kg/m³, a tenth of a gram a mm³, so a mass's number is at most a tenth of its volume's.
    /// The product of the two needn't fit an `i128`, though (the gate bounds a length, never
    /// what a body's mirrors and patterns add up to), so it's worked out in two parts.
    pub fn of(volume: Measure, density: Density) -> Self {
        let density = i128::from(density.millionths());
        // The volume's whole 10¹²s, each a density of millionths of a gram; and the rest of
        // it, never negative, so a tie is read alike on either side of 0.
        let whole = volume.millionths().div_euclid(PER_MILLIONTH_OF_A_GRAM);
        let rest = volume.millionths().rem_euclid(PER_MILLIONTH_OF_A_GRAM) * density;
        // The whole millionth below the mass, and what's over that.
        let below = whole * density + rest / PER_MILLIONTH_OF_A_GRAM;
        let up = match (rest % PER_MILLIONTH_OF_A_GRAM).cmp(&(PER_MILLIONTH_OF_A_GRAM / 2)) {
            Ordering::Less => false,
            Ordering::Equal => below % 2 != 0,
            Ordering::Greater => true,
        };
        Mass(below + i128::from(up))
    }
}

impl fmt::Display for Mass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&write_decimal(self.0, MASS_DECIMALS))
    }
}

/// `mass_properties`' answer: each solid's, in timeline order.
#[derive(Debug, Clone, PartialEq)]
pub struct Bodies {
    pub bodies: Vec<MassProperties>,
}

/// `mass_properties` on `model`: the feature `feature`'s solid's, or, for none, each
/// body's (the solids no later feature consumed, in timeline order). Refused as `elements`
/// refuses a solid it can't read (naming `feature` if the request did), for each solid that
/// can't be read, every one said; and for a solid that couldn't be measured, why, as
/// `check` says it: the kernel's refusal of its values, or the worker's failure to measure
/// it (`elements::summarized`). A solid with no mass is no refusal: its `mass` says why.
///
/// What each is made of is read from the document `model` was built from, never the
/// session's: a material reaches no feature, so an edit of one leaves the solids as they
/// are, but it's a new revision, whose model is another. So a published model of an older
/// revision gives that revision's masses.
pub fn mass_properties(model: &Model, feature: Option<&FeatureId>) -> Result<Bodies, Problems> {
    let _span =
        tracing::debug_span!("mass_properties", feature = feature.map(FeatureId::as_str)).entered();
    let mut refused = Problems::none();
    let mut bodies = Vec::new();
    let asked: Vec<(&FeatureId, bool)> = match feature {
        Some(id) => vec![(id, true)],
        None => model.bodies().iter().map(|id| (id, false)).collect(),
    };
    let materials = BodyMaterials::of(model.document());
    for (id, asked) in asked {
        match properties(model, &materials, id, asked) {
            Ok(body) => bodies.push(body),
            Err(problems) => refused.absorb(problems),
        }
    }
    refused.into_result()?;
    Ok(Bodies { bodies })
}

/// The feature `id`'s solid's mass properties, or why it has none; `materials` what each body
/// of the model's document is made of.
fn properties(
    model: &Model,
    materials: &BodyMaterials<'_>,
    id: &FeatureId,
    asked: bool,
) -> Result<MassProperties, Problems> {
    let summary = summarized(model, id, asked)?;
    // The fingerprint's own rounding, so the two never disagree.
    let fingerprint = Fingerprint::of(summary);
    let center = summary.center.map(Length::rounded);
    match (fingerprint, center) {
        (Some(fingerprint), [Some(x), Some(y), Some(z)]) => {
            let material = materials.in_force_from(id);
            let density = density(model.document(), materials, id, material.map(|(id, _)| id));
            Ok(MassProperties {
                feature: id.clone(),
                volume: fingerprint.volume,
                area: fingerprint.area,
                center_of_mass: [x, y, z],
                material: material.map(|(material, from)| (material.clone(), from)),
                mass: density.map(|density| Mass::of(fingerprint.volume, density)),
            })
        }
        // The core refuses a summary that isn't finite when it's had, and the gate bounds a
        // solid to a kilometre: a finite value past what these hold is the worker's, a
        // summary no admitted solid has (as `check` takes it, never Silico's bug).
        _ => Err(Error::new(
            ErrorCode::ProtocolError,
            format!(
                "the kernel worker measured {id}'s solid past what a measure or a length holds"
            ),
        )
        .with_feature(id.as_str())
        .with_suggestion("start a new kernel worker")
        .into()),
    }
}

/// The density of `material`, what `id`'s solid is made of in `document`, or why its mass
/// can't be worked out: nothing is in force for it, or what is has no density
/// (docs/design/quantities-and-materials.md, section 8). Either names the feature its body
/// starts at, where a material of its own is set, as a study's needs do
/// (docs/design/simulation.md, section 10.3).
fn density(
    document: &Document,
    materials: &BodyMaterials<'_>,
    id: &FeatureId,
    material: Option<&MaterialId>,
) -> Result<Density, Error> {
    // Every solid's feature has a start: itself, if nothing before it.
    let start = materials.start(id).map_or(id, |start| &start.id);
    let needs = |message: String, parameter: String, suggestion: String| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(start.as_str())
            .with_parameter(parameter)
            .with_suggestion(suggestion)
    };
    let Some(material) = material.and_then(|material| document.material_of(material.as_str()))
    else {
        // SEAM (QM.4): `add_material` adds one, and this names it.
        let first = if document.materials.is_empty() {
            "add one, with its density in kg/m³, to the document's materials with replace_text, then set it"
        } else {
            "set one of the document's materials"
        };
        return Err(needs(
            format!("{start} has no material, which its mass needs"),
            "material".to_owned(),
            format!(
                "{first} with set_field: the part's (feature null, field material), or this body's own, where it starts (feature {start}, field material)"
            ),
        ));
    };
    material.density.ok_or_else(|| {
        let held = &material.id;
        needs(
            format!(
                "{start}'s material {held}, {}, has no density, which its mass needs",
                shown(&material.name)
            ),
            format!("materials.{held}.density"),
            format!(
                "set it with set_field (feature {held}, field density), in kg/m³, from the material's data sheet"
            ),
        )
    })
}

/// What `distance` answers (M4.5; Fable's decision, `m4-measure-fable.md`): the least
/// distance between the two elements as bounded, a pair of points where it's met (a witness,
/// not an identity: [`silico_protocol::witness_within`]), the distance between their centres
/// where both have one, the normal distance where both are straight edges or planar faces at
/// exactly 0 or 180 degrees, and the distance from one's centre to the other where one has a
/// centre and the other is a planar face or a straight edge (the maintainer's, 2026-10-25).
#[derive(Debug, Clone, PartialEq)]
pub struct DistanceAnswer {
    pub distance: Length,
    pub from: [Length; 3],
    pub to: [Length; 3],
    /// Between the elements' centres: a vertex's point, a circle's or arc's centre, or a
    /// cylinder face's axis, as an infinite line. Present iff both have one.
    pub center_distance: Option<Length>,
    /// Where both are straight edges or planar faces and `angle` would read exactly 0 or
    /// 180: two faces or two edges, the second's reference point's (a face's centre of area,
    /// an edge's midpoint) distance from the first's plane or line; an edge and a face, the
    /// edge's midpoint's from the face's plane, whichever comes first.
    pub normal_distance: Option<Length>,
    /// Where one element has a centre (as `center_distance` has them) and the other is a
    /// planar face or a straight edge: a point centre's least distance from the other as
    /// bounded, as FreeCAD's QuickMeasure measures a circle's centre against a face or an
    /// edge (`Measurement::circleCenterDistance`, 0c4e125e44); a cylinder's axis's from the
    /// infinite plane or line it's parallel to, ignoring its bounds (at exactly 0 degrees, at
    /// the nanodegree; Silico's addition, not FreeCAD's), or none if it isn't.
    pub center_to_element: Option<Length>,
}

/// What `angle` answers: the angle in degrees, and, for two straight edges that share one
/// vertex, the vertex, by its own name, as `elements` lists it (unstable, it may be: its
/// entry gives its aliases).
#[derive(Debug, Clone, PartialEq)]
pub struct AngleAnswer {
    pub angle: Angle,
    pub vertex: Option<ElementName>,
}

/// One of a measure's two elements, found by its name in a solid of the model.
struct Found<'m> {
    /// Its place in the request (`elements.0`), and its name as written.
    at: usize,
    text: &'m str,
    feature: &'m FeatureId,
    shape: &'m ShapeData,
    element: ElementRef,
    geometry: Seen<'m>,
    /// Its solid's vertices' points (to find a vertex two edges share), and element map.
    vertices: &'m [[f64; 3]],
    map: &'m ElementMap,
}

/// An element's geometry as its solid's rebuild described it, unrounded (not
/// `elements::Geometry`, the description an entry is made from: this borrows it).
enum Seen<'m> {
    Face(&'m FaceDescription),
    Edge(&'m EdgeDescription),
    Vertex([f64; 3]),
}

/// The kinds a measure takes by name.
const MEASURED: Kinds = Kinds {
    taken: &[ElementKind::Face, ElementKind::Edge, ElementKind::Vertex],
    why: "a measure is between faces, edges, and vertices",
    suggestion: "name a face, an edge, or a vertex of the solid",
};

/// The two elements `names` name, each looked for by [`Lookup`] with [`MEASURED`], and
/// their geometry.
fn find<'m>(
    model: &'m Model,
    names: &'m [String; 2],
    feature: Option<&FeatureId>,
) -> Result<[Found<'m>; 2], Problems> {
    let mut lookup = Lookup::new(model, feature, MEASURED);
    let mut found = Vec::with_capacity(2);
    for (at, text) in names.iter().enumerate() {
        let Some(hit) = lookup.find(&format!("elements.{at}"), text) else {
            continue;
        };
        let (id, element, description) = (hit.feature, hit.element, hit.description);
        let slot = (element.index as usize).checked_sub(1);
        let geometry = match element.kind {
            ElementKind::Face => slot.and_then(|i| description.faces.get(i)).map(Seen::Face),
            ElementKind::Edge => slot.and_then(|i| description.edges.get(i)).map(Seen::Edge),
            _ => slot
                .and_then(|i| description.vertices.get(i))
                .map(|p| Seen::Vertex(*p)),
        };
        let Some(geometry) = geometry else {
            lookup.refuse(Error::bug(format!(
                "{id}'s element map names {element}, which its description hasn't"
            )));
            continue;
        };
        found.push(Found {
            at,
            text,
            feature: id,
            shape: &hit.built.shape,
            element,
            geometry,
            vertices: &description.vertices,
            map: hit.map,
        });
    }
    lookup.finish()?;
    let [a, b]: [Found<'m>; 2] = found.try_into().map_err(|_| {
        Problems::from(Error::bug(
            "a measure found no two elements, yet refused none",
        ))
    })?;
    Ok([a, b])
}

/// `distance` on `model` (M4.5): the elements `names` names, found as [`find`] finds them,
/// measured by `kernel` ([`KernelRequest::distance`], OCCT's least distance), and their
/// centre and normal distances worked out from their geometry; and the distance from one's
/// centre to the other ([`centre_to`]), a circle's or arc's centre's measured by `kernel` too
/// ([`KernelRequest::point_distance`], asked with the least distance), a vertex's the least
/// distance itself. Everything is rounded once, at the end: lengths to the nanometre.
pub fn distance<K: Kernel>(
    model: &Model,
    kernel: &K,
    names: &[String; 2],
    feature: Option<&FeatureId>,
) -> Result<DistanceAnswer, Problems> {
    let _span =
        tracing::debug_span!("distance", feature = feature.map(FeatureId::as_str)).entered();
    let [a, b] = find(model, names, feature)?;
    let other = (a.feature != b.feature).then_some(b.shape);
    let request = KernelRequest::distance(a.shape, a.element, other, b.element)
        .map_err(|e| Problems::from(named(e, &a, &b)))?;
    let from_centre = match centre_to(&a.geometry, &b.geometry) {
        None | Some(CentreTo::Axis(None)) => FromCentre::Nothing,
        Some(CentreTo::Vertex) => FromCentre::Least,
        Some(CentreTo::Axis(Some(gap))) => FromCentre::Gap(gap),
        Some(CentreTo::Point { point, of }) => {
            let other = match of {
                Of::First => &b,
                Of::Second => &a,
            };
            // Refused only for a centre past the point's bound, which no solid the gate
            // admits has (the element is the pair's, found, never a solid or numbered 0):
            // the core's bug, never the request's (break-it).
            let request = KernelRequest::point_distance(other.shape, other.element, point)
                .map_err(|e| {
                    Problems::from(named(
                        Error::bug(
                            "a centre of these elements is past the farthest point the \
                             kernel measures from",
                        )
                        .with_cause(e.message()),
                        &a,
                        &b,
                    ))
                })?;
            FromCentre::Asked(request)
        }
    };
    // Both asked before either is waited for, at the generation the read began at, once
    // nothing more can fail.
    let generation = kernel.generation();
    let least = kernel.submit(generation, request);
    let from_centre = match from_centre {
        FromCentre::Nothing => FromCentre::Nothing,
        FromCentre::Least => FromCentre::Least,
        FromCentre::Gap(gap) => FromCentre::Gap(gap),
        FromCentre::Asked(request) => FromCentre::Asked(kernel.submit(generation, request)),
    };
    let measured = waited(least.wait(), LEAST_NOT_DONE, &a, &b)?;
    let length = |value: f64| Length::rounded(value).ok_or_else(|| too_far(&a, &b));
    let point = |p: [f64; 3]| -> Result<[Length; 3], Problems> {
        Ok([length(p[0])?, length(p[1])?, length(p[2])?])
    };
    let center_distance = match (centre(&a.geometry), centre(&b.geometry)) {
        (Some(p), Some(q)) => Some(length(centre_gap(&p, &q))?),
        _ => None,
    };
    let normal_distance = match (carrier(&a.geometry), carrier(&b.geometry)) {
        (Some(first), Some(second)) => {
            let parallel = matches!(
                carriers_angle(&first, &second).map(Angle::ndeg),
                Some(0 | 180_000_000_000)
            );
            if parallel {
                // A line and a plane: the line's point from the plane, whichever is first (a
                // line's reference is its middle, so the second's from the first serves a
                // plane then a line too).
                let apart = match (&first, &second) {
                    (Carrier::Line { middle, .. }, Carrier::Plane { .. }) => {
                        second.distance_to(*middle)
                    }
                    _ => first.distance_to(second.reference()),
                };
                Some(length(apart)?)
            } else {
                None
            }
        }
        _ => None,
    };
    let center_to_element = match from_centre {
        FromCentre::Nothing => None,
        FromCentre::Least => Some(length(measured.distance)?),
        FromCentre::Gap(gap) => Some(length(gap)?),
        FromCentre::Asked(pending) => Some(length(
            waited(pending.wait(), CENTRE_NOT_DONE, &a, &b)?.distance,
        )?),
    };
    Ok(DistanceAnswer {
        distance: length(measured.distance)?,
        from: point(measured.from)?,
        to: point(measured.to)?,
        center_distance,
        normal_distance,
        center_to_element,
    })
}

/// What `distance` says when OCCT finds no least distance between the elements.
const LEAST_NOT_DONE: &str = "the kernel couldn't find the least distance between these elements";

/// What it says when OCCT finds no distance from one element's centre to the other.
const CENTRE_NOT_DONE: &str =
    "the kernel couldn't find the distance from one of these elements' centre to the other";

/// `outcome`, a distance about the elements `a` and `b` asked of the read's own kernel
/// client; its failure named for both elements, in the design's words where it has them
/// (OCCT finding no distance, said as `not_done`).
fn waited(
    outcome: Outcome<silico_protocol::Distance>,
    not_done: &str,
    a: &Found<'_>,
    b: &Found<'_>,
) -> Result<silico_protocol::Distance, Problems> {
    match outcome {
        Outcome::Done(Ok(measured)) => Ok(measured),
        Outcome::Done(Err(error)) => Err(named(kernel_words(error, not_done), a, b).into()),
        // A read's own client is advanced only when its session closes (and, with decision
        // 34's cancel, when the read is cancelled, which will say `cancelled`).
        Outcome::Superseded => {
            Err(super::session_closed("the kernel measured the distance", "measure").into())
        }
    }
}

/// `error`, a kernel's about the pair, naming both elements, as the request names them;
/// and the request's `elements` as at fault only if the pair is (OCCT finding no distance,
/// a value refused), not for a worker that crashed or hung.
fn named(error: Error, a: &Found<'_>, b: &Found<'_>) -> Error {
    let theirs = matches!(
        error.code(),
        ErrorCode::InvalidInput | ErrorCode::KernelFailed | ErrorCode::InvalidResult
    );
    let error = error.with_elements([
        crate::references::cut_short(a.text),
        crate::references::cut_short(b.text),
    ]);
    if theirs {
        error.with_parameter("elements")
    } else {
        error
    }
}

/// A kernel's failure to measure the pair, in the design's words where it has them: OCCT
/// finding no distance, said as `not_done`.
fn kernel_words(error: Error, not_done: &str) -> Error {
    if error.code() == ErrorCode::KernelFailed
        && error.cause() == Some("BRepExtrema_DistShapeShape: not done")
    {
        return Error::new(ErrorCode::KernelFailed, not_done)
            .with_cause("BRepExtrema_DistShapeShape: not done")
            .with_suggestion("report it with the document: the kernel couldn't measure this pair");
    }
    error
}

/// A measure past what a length holds: the gate keeps every solid within a kilometre, so
/// none is, and one would be a bug.
fn too_far(a: &Found<'_>, b: &Found<'_>) -> Problems {
    named(
        Error::bug("a measure of these elements is past what a length holds"),
        a,
        b,
    )
    .into()
}

/// An element's centre, for `center_distance` and `center_to_element`: a vertex's point, a
/// circle's or arc's centre, or a cylinder face's axis, as an infinite line. None for any
/// other.
enum Centre {
    Point([f64; 3]),
    Line {
        point: [f64; 3],
        direction: [f64; 3],
    },
}

fn centre(geometry: &Seen<'_>) -> Option<Centre> {
    match geometry {
        Seen::Vertex(p) => Some(Centre::Point(*p)),
        Seen::Edge(edge) => match &edge.curve {
            EdgeCurve::Circle { axis, .. } => Some(Centre::Point(axis.origin)),
            _ => None,
        },
        Seen::Face(face) => match &face.surface {
            Surface::Cylinder { axis, .. } => Some(Centre::Line {
                point: axis.origin,
                direction: axis.direction,
            }),
            _ => None,
        },
    }
}

/// The least distance between two centres: points, a point and a line, or two lines (the
/// least between them as infinite lines; parallel lines, the distance of either's point from
/// the other).
fn centre_gap(p: &Centre, q: &Centre) -> f64 {
    match (p, q) {
        (Centre::Point(a), Centre::Point(b)) => norm(sub(*a, *b)),
        (Centre::Point(a), Centre::Line { point, direction })
        | (Centre::Line { point, direction }, Centre::Point(a)) => {
            point_to_line(*a, *point, *direction)
        }
        (
            Centre::Line {
                point: o1,
                direction: d1,
            },
            Centre::Line {
                point: o2,
                direction: d2,
            },
        ) => {
            // Parallel as `angle` and `normal_distance` read lines: 0 between them at the
            // nanodegree, where the skew formula would put lines a bit apart meeting far off.
            if lines_angle(*d1, *d2).is_some_and(|a| a.ndeg() == 0) {
                point_to_line(*o2, *o1, *d1)
            } else {
                let n = cross(*d1, *d2);
                dot(sub(*o2, *o1), n).abs() / norm(n)
            }
        }
    }
}

/// What `center_to_element` measures for two elements (the maintainer's, 2026-10-25): where
/// one has a centre ([`centre`]) and the other is a planar face or a straight edge
/// ([`carrier`]). (No element has both, so at most one way round applies.)
enum CentreTo {
    /// A vertex: it's its own centre, so its distance from the other element as bounded is
    /// the pair's least distance, asked of the kernel once.
    Vertex,
    /// A circle's or arc's centre, of the element `of`: its least distance from the other
    /// element as bounded is the kernel's, as FreeCAD's QuickMeasure measures it
    /// (`Measurement::circleCenterDistance`: a vertex made at the centre, and
    /// `BRepExtrema_DistShapeShape` from it to the face or edge).
    Point { point: [f64; 3], of: Of },
    /// A cylinder face's axis: its gap from the plane or line, if they're parallel (Silico's
    /// own rule, not FreeCAD's, measured from the infinite carrier: [`axis_gap`]).
    Axis(Option<f64>),
}

/// Where `center_to_element` comes from: none; the pair's least distance (a vertex); an
/// axis's gap; or the kernel's answer for a circle's or arc's centre, `P`: its request, then
/// the request pending.
enum FromCentre<P> {
    Nothing,
    Least,
    Gap(f64),
    Asked(P),
}

/// Which of the request's two elements: `elements.0` or `elements.1`.
#[derive(Clone, Copy)]
enum Of {
    First,
    Second,
}

fn centre_to(a: &Seen<'_>, b: &Seen<'_>) -> Option<CentreTo> {
    [(Of::First, a, b), (Of::Second, b, a)]
        .into_iter()
        .find_map(|(of, with, other)| {
            let (centre, carrier) = (centre(with)?, carrier(other)?);
            Some(match centre {
                Centre::Point(_) if matches!(with, Seen::Vertex(_)) => CentreTo::Vertex,
                Centre::Point(point) => CentreTo::Point { point, of },
                Centre::Line { point, direction } => {
                    CentreTo::Axis(axis_gap(point, direction, &carrier))
                }
            })
        })
}

/// The gap between an axis, through `point` along `direction`, and `carrier`, if they're
/// parallel as `angle` reads it, 0 between them at the nanodegree (the one test of
/// parallel lines, [`lines_angle`], and of a line and a plane, [`line_plane_angle`]): the
/// distance of the axis's point from the infinite line or plane, the face's or edge's
/// bounds ignored (where a point centre's distance is bounded). None if they aren't
/// parallel. A Silico addition: FreeCAD's QuickMeasure has no axis-to-plane or axis-to-line
/// distance (its `cylinderAxisDistance` is between two axes).
fn axis_gap(point: [f64; 3], direction: [f64; 3], carrier: &Carrier) -> Option<f64> {
    let angle = match carrier {
        Carrier::Line { start, end, .. } => lines_angle(direction, sub(*end, *start)),
        Carrier::Plane { normal, .. } => line_plane_angle(direction, *normal),
    };
    angle
        .is_some_and(|a| a.ndeg() == 0)
        .then(|| carrier.distance_to(point))
}

/// A straight edge's or a planar face's carrier, for `angle`, `normal_distance`, and
/// `center_to_element`: a line through its start in its direction, or a plane through its
/// centre of area with its outward unit normal; with its reference point (an edge's
/// midpoint, a face's centre).
enum Carrier {
    Line {
        start: [f64; 3],
        end: [f64; 3],
        middle: [f64; 3],
    },
    Plane {
        centroid: [f64; 3],
        normal: [f64; 3],
    },
}

impl Carrier {
    fn reference(&self) -> [f64; 3] {
        match self {
            Carrier::Line { middle, .. } => *middle,
            Carrier::Plane { centroid, .. } => *centroid,
        }
    }

    /// The perpendicular distance from `p` to this carrier.
    fn distance_to(&self, p: [f64; 3]) -> f64 {
        match self {
            Carrier::Line { start, end, .. } => point_to_line(p, *start, sub(*end, *start)),
            Carrier::Plane { centroid, normal } => dot(sub(p, *centroid), *normal).abs(),
        }
    }
}

fn carrier(geometry: &Seen<'_>) -> Option<Carrier> {
    match geometry {
        Seen::Edge(edge) if edge.curve.is_straight() => Some(Carrier::Line {
            start: edge.start,
            end: edge.end,
            middle: edge.middle,
        }),
        Seen::Face(face) => match &face.surface {
            Surface::Plane { normal, .. } => Some(Carrier::Plane {
                centroid: face.centroid,
                normal: *normal,
            }),
            _ => None,
        },
        _ => None,
    }
}

/// The angle between two carriers as `angle` reads it, with no shared vertex: two planes,
/// the wedge both outward normals point into, 0 to 180 (Trevin's choice, 2026-10-25: a 30°
/// wedge reads 30); two lines, 0 to 90 between them; a line and a plane, 0 to 90. Rounded
/// to the nanodegree; none past what an angle holds (none is).
fn carriers_angle(a: &Carrier, b: &Carrier) -> Option<Angle> {
    let radians = match (a, b) {
        (Carrier::Plane { normal: n1, .. }, Carrier::Plane { normal: n2, .. }) => {
            libm::atan2(norm(cross(*n1, *n2)), -dot(*n1, *n2))
        }
        (
            Carrier::Line {
                start: s1, end: e1, ..
            },
            Carrier::Line {
                start: s2, end: e2, ..
            },
        ) => return lines_angle(sub(*e1, *s1), sub(*e2, *s2)),
        (Carrier::Line { start, end, .. }, Carrier::Plane { normal, .. })
        | (Carrier::Plane { normal, .. }, Carrier::Line { start, end, .. }) => {
            return line_plane_angle(sub(*end, *start), *normal);
        }
    };
    Angle::rounded(radians.to_degrees())
}

/// The angle between a line of direction `d` and a plane of normal `n`, 0 to 90, rounded to
/// the nanodegree: 0 where the line is parallel to the plane.
fn line_plane_angle(d: [f64; 3], n: [f64; 3]) -> Option<Angle> {
    Angle::rounded(libm::atan2(dot(d, n).abs(), norm(cross(d, n))).to_degrees())
}

/// The angle between two lines of directions `d1` and `d2`, 0 to 90, rounded to the
/// nanodegree: the one test of whether two lines are parallel, for `angle`,
/// `normal_distance`, `center_distance`, and `center_to_element` alike.
fn lines_angle(d1: [f64; 3], d2: [f64; 3]) -> Option<Angle> {
    Angle::rounded(libm::atan2(norm(cross(d1, d2)), dot(d1, d2).abs()).to_degrees())
}

/// `angle` on `model` (M4.5): of the elements `names` names, found as [`find`] finds them:
/// two planar faces, the wedge both outward normals point into, 0 to 180; two straight edges
/// that share one vertex, the angle at it, 0 to 180, the vertex named; any other two
/// straight edges, 0 to 90 between their lines; a straight edge and a planar face, 0 to 90.
/// Anything else is refused, naming the element, saying what it is and what applies to it:
/// never NaN, never 0 in an answer's place. In the core, by `libm`'s `atan2`, never `acos`.
pub fn angle(
    model: &Model,
    names: &[String; 2],
    feature: Option<&FeatureId>,
) -> Result<AngleAnswer, Problems> {
    let _span = tracing::debug_span!("angle", feature = feature.map(FeatureId::as_str)).entered();
    let [a, b] = find(model, names, feature)?;
    let mut refused = Problems::none();
    let carriers = [&a, &b].map(|found| {
        let carrier = carrier(&found.geometry);
        if carrier.is_none() {
            refused.push(not_angled(found));
        }
        carrier
    });
    refused.into_result()?;
    let [Some(first), Some(second)] = carriers else {
        return Err(Error::bug("an angle's carriers went missing").into());
    };
    let rounded = |angle: Option<Angle>| {
        angle.ok_or_else(|| Problems::from(Error::bug("an angle past what an angle holds")))
    };
    if let (
        Carrier::Line {
            start: s1, end: e1, ..
        },
        Carrier::Line {
            start: s2, end: e2, ..
        },
    ) = (&first, &second)
        && a.feature == b.feature
        && let Some((at, u, w)) = shared_vertex([*s1, *e1], [*s2, *e2])
    {
        // The vertex by its own name, as `elements` lists it (an unstable one too: a read's
        // answer is stored nowhere; its entry gives its aliases).
        let vertex = a
            .vertices
            .iter()
            .position(|v| same(*v, at))
            .and_then(|i| u32::try_from(i + 1).ok())
            .and_then(|index| {
                a.map.name(ElementRef {
                    kind: ElementKind::Vertex,
                    index,
                })
            })
            .map(|name| ElementName::from(&*name));
        // A valid solid's edges sharing an end share its named vertex: one not found is a
        // bug, said, never a quiet change to the angle between the lines.
        let Some(vertex) = vertex else {
            return Err(Error::bug(
                "two edges share an end that's none of their solid's named vertices",
            )
            .with_elements([
                crate::references::cut_short(a.text),
                crate::references::cut_short(b.text),
            ])
            .into());
        };
        let degrees = libm::atan2(norm(cross(u, w)), dot(u, w)).to_degrees();
        return Ok(AngleAnswer {
            angle: rounded(Angle::rounded(degrees))?,
            vertex: Some(vertex),
        });
    }
    Ok(AngleAnswer {
        angle: rounded(carriers_angle(&first, &second))?,
        vertex: None,
    })
}

/// The one end two straight edges share, if they share exactly one (the same point, to the
/// bit: a valid solid's edges meeting at a point share its vertex), and each edge's
/// direction from it to its other end.
fn shared_vertex(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> Option<([f64; 3], [f64; 3], [f64; 3])> {
    let mut shared = Vec::new();
    for (i, p) in a.iter().enumerate() {
        for (j, q) in b.iter().enumerate() {
            if same(*p, *q) {
                shared.push((*p, a[1 - i], b[1 - j]));
            }
        }
    }
    match shared.as_slice() {
        [(at, other_a, other_b)] => Some((*at, sub(*other_a, *at), sub(*other_b, *at))),
        _ => None,
    }
}

/// Whether two points are one, to the bit (-0 as 0).
fn same(p: [f64; 3], q: [f64; 3]) -> bool {
    p.iter().zip(q).all(|(a, b)| *a == b)
}

/// The refusal of `found` as an angle's element: not a straight edge or a planar face.
fn not_angled(found: &Found<'_>) -> Error {
    let at = format!("elements.{}", found.at);
    let (what, suggestion) = match &found.geometry {
        Seen::Vertex(_) => (
            "a vertex".to_owned(),
            "a vertex has a position (its entry in elements) and a distance to other \
             elements; an angle needs a straight edge or a planar face"
                .to_owned(),
        ),
        Seen::Edge(edge) => match &edge.curve {
            EdgeCurve::Degenerated => (
                "a degenerated edge, a pole or an apex, with no curve".to_owned(),
                "a degenerated edge is a point of no length (its entry in elements) with a \
                 distance to other elements; an angle needs a straight edge"
                    .to_owned(),
            ),
            EdgeCurve::Circle { .. } => (
                "an edge on a circle".to_owned(),
                "a circle has a radius and a centre (its entry in elements) and a distance to \
                 other elements; an angle needs a straight edge"
                    .to_owned(),
            ),
            curve => {
                let on = article(match crate::elements::curve_type(curve) {
                    crate::elements::ElementType::Other => "curve",
                    t => t.word(),
                });
                (
                    format!("an edge on {on}"),
                    format!(
                        "an edge on {on} has a length and ends (its entry in elements) and a \
                         distance to other elements; an angle needs a straight edge"
                    ),
                )
            }
        },
        Seen::Face(face) => {
            let on = article(match crate::elements::surface_type(&face.surface) {
                crate::elements::ElementType::Other => "surface",
                t => t.word(),
            });
            (
                format!("a face on {on}, not a plane"),
                format!(
                    "a face on {on} has an area and a centre (its entry in elements) and a \
                     distance to other elements; an angle needs a planar face"
                ),
            )
        }
    };
    Error::new(
        ErrorCode::InvalidInput,
        "an angle takes two straight edges, two planar faces, or one of each",
    )
    .with_parameter("elements")
    .with_element(crate::references::cut_short(found.text))
    .with_cause(format!("{at} is {what}"))
    .with_suggestion(suggestion)
}

fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The perpendicular distance from `p` to the line through `point` along `direction`.
fn point_to_line(p: [f64; 3], point: [f64; 3], direction: [f64; 3]) -> f64 {
    norm(cross(sub(p, point), direction)) / norm(direction)
}

#[cfg(test)]
mod tests {
    use super::{Centre, article, centre_gap, cross, kernel_words};
    use crate::{Error, ErrorCode};

    #[test]
    fn a_cross_product_is_each_component_by_hand() {
        // The mutation run: every angle tested lay in one plane, so two of the three
        // components' signs went untested. (1, 2, 3) × (4, 5, 6) = (2·6 − 3·5, 3·4 − 1·6,
        // 1·5 − 2·4) = (−3, 6, −3).
        assert_eq!(cross([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), [-3.0, 6.0, -3.0]);
    }

    #[test]
    fn skew_axes_are_as_far_apart_as_their_common_perpendicular() {
        // The mutation run: the axes tested met at right angles, so the cross product's
        // length was 1 and dividing by it untested. The x axis, and an axis 5 above it at 45°
        // in a plane parallel to xy: their common perpendicular is along z, 5 long.
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let x = Centre::Line {
            point: [0.0, 0.0, 0.0],
            direction: [1.0, 0.0, 0.0],
        };
        let skew = Centre::Line {
            point: [3.0, -2.0, 5.0],
            direction: [h, h, 0.0],
        };
        let gap = centre_gap(&x, &skew);
        assert!((gap - 5.0).abs() <= 1e-12, "{gap}");
    }

    #[test]
    fn only_the_kernels_not_done_is_reworded() {
        // The mutation run: either half of the test alone was untested. Kernel_failed with
        // another cause, and another code with the not-done cause, pass as they are.
        const NOT_DONE: &str = "BRepExtrema_DistShapeShape: not done";
        let reworded = kernel_words(
            Error::new(ErrorCode::KernelFailed, "x").with_cause(NOT_DONE),
            "said so",
        );
        assert_eq!(reworded.message(), "said so");
        assert_eq!(reworded.cause(), Some(NOT_DONE));
        for kept in [
            Error::new(ErrorCode::KernelFailed, "x").with_cause("another"),
            Error::new(ErrorCode::InvalidResult, "x").with_cause(NOT_DONE),
        ] {
            assert_eq!(kernel_words(kept.clone(), "said so"), kept);
        }
    }

    #[test]
    fn a_word_takes_its_article() {
        assert_eq!(article("circle"), "a circle");
        assert_eq!(article("ellipse"), "an ellipse");
        assert_eq!(article("offset"), "an offset");
        assert_eq!(article("bspline"), "a bspline");
    }
}
