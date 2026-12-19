//! What a draft's rebuild says when its faces can't be drafted (docs/ports/draft.md, section
//! 7.4, *The rebuild's refusals*): its neutral face refused for what it is, the kernel's draft
//! refusals worded as the draft's, and a draft that drafts nothing, each face named as the
//! document names it.
//!
//! The kernel's draft (M6.15) refuses as data, naming faces, edges, and vertices by number;
//! the draft's step words each refusal, naming them by their names in the base feature's
//! solid, whose element map the step found its faces in, and says why a face can't be drafted
//! where `describe` can tell it: not a plane, a cylinder, or a cone; a plane parallel to the
//! neutral plane; a cylinder or cone whose axis isn't the pull. The words are kept with the
//! step's result, by its key, which holds the base's naming key but not the draft's own ID,
//! so they say "the draft", never its ID: the error's `feature` names it when it's reported.

use silico_protocol::{
    DraftStatus, ElementKind, ElementRef, FaceDescription, Failure, LENGTH_TOLERANCE, Refusal,
    Surface, Topology, vec3,
};

use crate::document::{Angle, ElementName, FeatureId, OriginPlane, PROBLEMS_LISTED};
use crate::naming::ElementMap;
use crate::plane::PlaneAt;
use crate::references::{ListedNames, cut_short};
use crate::{Error, ErrorCode};

/// What a draft whose step hung suggests, beside asking again.
pub(crate) const HUNG: &str = "check with fresh (silico check --fresh) to ask the kernel again; if the draft hangs again, draft fewer faces at once, or make the angle smaller";

/// What a face the kernel couldn't draft is, as `describe` tells it: why OCCT's draft
/// refused it, where its surface says (docs/ports/draft.md, section 7.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// Not a plane, a cylinder, or a cone: OCCT drafts only those. Its surface's word.
    NotDraftable(&'static str),
    /// A plane parallel to the neutral plane: no line on it to turn about.
    Parallel,
    /// A cylinder or a cone (its word) whose axis isn't along the pull.
    AxisOffPull(&'static str),
    /// None of those: OCCT's status says all there is.
    Unknown,
}

/// Why `face` can't be drafted along `pull` (a unit vector), as its description tells it.
pub(crate) fn why(face: &FaceDescription, pull: [f64; 3]) -> Why {
    match &face.surface {
        Surface::Plane { normal, .. } => {
            if crate::pattern::parallel(vec3::normalize(*normal), pull) {
                Why::Parallel
            } else {
                Why::Unknown
            }
        }
        Surface::Cylinder { axis, .. } | Surface::Cone { axis, .. } => {
            let word = match face.surface {
                Surface::Cylinder { .. } => "cylinder",
                _ => "cone",
            };
            if crate::pattern::parallel(vec3::normalize(axis.direction), pull) {
                Why::Unknown
            } else {
                Why::AxisOffPull(word)
            }
        }
        other => Why::NotDraftable(crate::elements::surface_type(other).word()),
    }
}

/// The face whose description says why an `Add` refused, if `error` is one: the face OCCT
/// blamed, where it's a face, or else the face listed.
pub(crate) fn blamed_face(error: &Error) -> Option<u32> {
    let Some(("Draft", failure)) = error.worker_failure() else {
        return None;
    };
    match failure.refusal {
        Refusal::DraftAddRefused {
            problem:
                Some(ElementRef {
                    kind: ElementKind::Face,
                    index,
                }),
            ..
        } => Some(index),
        Refusal::DraftAddRefused { face, .. } => Some(face),
        _ => None,
    }
}

/// Two faces of the base's solid in one plane, joined along an edge: as an unrefined fuse
/// leaves two flush solids' faces, or a pad flush with a face (docs/ports/draft.md, section
/// 7.12). OCCT's draft can't turn faces across such an edge at any angle: it either can't
/// recompute the edge or throws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seam {
    pub edge: u32,
    pub faces: [u32; 2],
}

/// A plane: a point on it and its unit normal. A draft's neutral plane, as its step sends it
/// the kernel (the normal its pull) and its read gives it; or a face's, for a seam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PointNormal {
    pub point: [f64; 3],
    pub normal: [f64; 3],
}

/// An origin plane as a draft's neutral plane: through the origin, its normal the plane's
/// (+Z, −Y, +X), exact.
pub(crate) fn origin_neutral(plane: OriginPlane) -> PointNormal {
    PointNormal {
        point: [0.0; 3],
        normal: silico_protocol::SketchPlane::from(plane).normal(),
    }
}

/// A plane feature, `plane`, as placed (`at`), as a draft's neutral plane, as its step sends it the
/// kernel and its read gives it (docs/ports/draft.md, section 7.4): through its point nearest the
/// origin, n·d, its normal its own n made a unit again, its `reversed` taken. A plane may lie
/// up to a sketch plane's reach out, past where `check_draft` takes a point (within a
/// kilometre of the origin on each axis): one whose point is past that is refused,
/// `invalid_input` naming `neutral`, as a far neutral face is.
pub(crate) fn plane_neutral(plane: &FeatureId, at: &PlaneAt) -> Result<PointNormal, Error> {
    let point = at.origin();
    // A placed plane's point is finite (`crate::plane` refuses one past the reach); the
    // comparison is false for a NaN all the same.
    if !point.iter().all(|c| c.abs() <= silico_protocol::MAX_LENGTH) {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "neutral, {plane}, is a plane past a kilometre from the origin (its point nearest the origin at {point:?}): the kernel drafts about a plane through a point within 1e6 mm of it on each axis"
            ),
        )
        .with_parameter("neutral")
        .with_suggestion(format!(
            "move {plane} nearer the origin, or draft about xy, xz, yz, or a planar face"
        )));
    }
    // The placed normal is a unit already, to the 4ε `check_draft` takes, however long the
    // chain of planes it's built on: `crate::plane::place` makes each method's normal one (an
    // angled plane's, cos·n + sin·(h × n), drifted an ulp a plane down a chain of them until
    // it did, `/break-it`, R8-H). It's made a unit again here all the same, as it was before
    // the plane made it one: the step's key holds the plane's normal as placed, not the one
    // sent, so a normal sent otherwise for the same placed one would be another request under
    // the same key, and a cache entry made by an earlier Silico would answer it. Its zeros
    // are +0 already (`crate::plane::place`), and +0 over a length stays +0.
    Ok(PointNormal {
        point,
        normal: vec3::normalize(at.normal),
    })
}

/// Draft neutral face `name` of `base`'s solid, as `describe` gives it, `face`, resolved as
/// its step sends it the kernel and its read gives it (docs/ports/draft.md, sections 7.4 and
/// 7.12): a plane with an outside, its point `describe`'s, within a kilometre of the origin
/// on each axis as `check_draft` takes it, and its normal the face's outward one made exactly
/// a unit (`describe`'s reply check holds it a unit to `NORMAL_LENGTH_TOLERANCE`, refusing
/// one further off as the worker's fault). Else refused, `invalid_input` naming `neutral`:
/// not a plane, a plane with no outside, or too far.
pub(crate) fn neutral_face(
    name: &ElementName,
    base: &FeatureId,
    face: &FaceDescription,
) -> Result<PointNormal, Error> {
    match (&face.surface, face.orientation.has_outside()) {
        (Surface::Plane { normal, location }, true) => {
            if !location
                .iter()
                .all(|c| c.is_finite() && c.abs() <= silico_protocol::MAX_LENGTH)
            {
                return Err(neutral_far(name, *location));
            }
            Ok(PointNormal {
                point: *location,
                normal: vec3::normalize(*normal).map(|c| c + 0.0),
            })
        }
        (Surface::Plane { .. }, false) => Err(neutral_refused(name, base, None)),
        _ => {
            let what = crate::pattern::what(&crate::pattern::Geometry::Face(face.clone()));
            Err(neutral_refused(name, base, Some(&what)))
        }
    }
}

/// The first face of the batch of [`DESCRIBE_BATCH`](silico_protocol::DESCRIBE_BATCH) that
/// holds face `face`, as a seam's search asks the base's faces: 1 for faces 1 to 1000, 1001
/// for 1001 to 2000, and so on; none for 0, which numbers no face.
pub(crate) fn batch_start(face: u32) -> Option<u32> {
    let batch = silico_protocol::DESCRIBE_BATCH;
    Some(face.checked_sub(1)? / batch * batch + 1)
}

/// The cosine past which two faces' unit normals are one direction, for a seam: about
/// 1.4e-6 rad between them. A seam only words a refusal OCCT has already made, never decides
/// a result, so it's looser than OCCT's angular tolerance (`ANGULAR_TOLERANCE`, 1e-12 rad),
/// which `pattern::parallel` uses to decide one; and, unlike `parallel`, opposite normals (a
/// slot's two walls) aren't one direction.
const SEAM_COSINE: f64 = 1.0 - 1e-12;

/// The seam behind the kernel's refusal `error` of a draft of `faces` (increasing), if one
/// is: for a build that couldn't recompute an edge, that edge, if its two faces lie in one
/// plane; else, for a build refused or an exception OCCT threw, the first listed face's
/// edge to a face in its plane, which OCCT can't draft past whichever edge it stops at.
/// Read from the base's `topology` and each face's plane, `plane` (or none if it isn't a
/// plane), as the kernel numbers them.
pub(crate) fn find_seam(
    error: &Error,
    faces: &[u32],
    topology: &Topology,
    plane: &mut dyn FnMut(u32) -> Option<PointNormal>,
) -> Option<Seam> {
    let Some(("Draft", failure)) = error.worker_failure() else {
        return None;
    };
    let blamed = match failure.refusal {
        Refusal::DraftBuildRefused { problem, .. } => problem,
        Refusal::Occt { .. } => None,
        _ => return None,
    };
    // The faces holding edge `edge`, by number.
    let holding = |edge: u32| -> Vec<u32> {
        (1..)
            .zip(&topology.face_edges)
            .filter(|(_, edges)| edges.contains(&edge))
            .map(|(face, _)| face)
            .collect()
    };
    let mut across = |edge: u32| match holding(edge)[..] {
        [a, b] => match (plane(a), plane(b)) {
            (Some(first), Some(second))
                if vec3::dot(first.normal, second.normal) > SEAM_COSINE
                    && vec3::dot(first.normal, vec3::sub(second.point, first.point)).abs()
                        <= LENGTH_TOLERANCE =>
            {
                Some(Seam {
                    edge,
                    faces: [a, b],
                })
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(ElementRef {
        kind: ElementKind::Edge,
        index,
    }) = blamed
        && let Some(seam) = across(index)
    {
        return Some(seam);
    }
    faces.iter().find_map(|&face| {
        let edges = topology
            .face_edges
            .get(usize::try_from(face).ok()?.checked_sub(1)?)?;
        edges.iter().find_map(|&edge| across(edge))
    })
}

/// The draft being worded for: its base feature (whose solid it drafts), its angle as
/// written, its base's element map, which names the elements the kernel numbers, and its
/// listed faces by number, each with its place in `faces` and its name as written.
pub(crate) struct Draft<'a> {
    pub(crate) base: &'a FeatureId,
    pub(crate) angle: Angle,
    pub(crate) map: &'a ElementMap,
    pub(crate) faces: &'a ListedNames,
}

impl Draft<'_> {
    /// Element `element` of the base's solid by its name: a listed face's as written, any
    /// other's as the map names it, or by its number where the map has none; cut short as
    /// an error shows a name (`references::cut_short`).
    fn name(&self, element: ElementRef) -> String {
        if element.kind == ElementKind::Face
            && let Some((_, written)) = self.faces.get(element.index)
        {
            return cut_short(written);
        }
        self.map.name(element).map_or_else(
            || element.to_string(),
            |name| cut_short(ElementName::from(&*name).as_str()),
        )
    }

    /// Where listed face `face` is in `faces` (`faces.N`), if it's listed.
    fn place(&self, face: u32) -> Option<String> {
        self.faces
            .get(face)
            .map(|(position, _)| format!("faces.{position}"))
    }

    /// `error`, the kernel's refusal of the draft, worded as the draft's: the refusals a
    /// document can come to (docs/ports/draft.md, section 7.4), each with its code,
    /// parameter, and elements; `why` is what the blamed face's description says
    /// ([`blamed_face`]), where it was described. Any other error (a crash, a hang, a refusal
    /// the gate rules out) is the kernel's, as it said it.
    pub(crate) fn refused(&self, error: Error, why: Option<Why>) -> Error {
        let Some(("Draft", failure)) = error.worker_failure() else {
            return error;
        };
        let failure: Failure = failure.clone();
        let base = self.base;
        match failure.refusal {
            Refusal::DraftAddRefused {
                face,
                status,
                problem,
            } => self.not_added(face, status, problem, why.unwrap_or(Why::Unknown)),
            Refusal::DraftBuildRefused { status, problem } => {
                let angle = self.angle;
                let message = match problem {
                    Some(p) => format!(
                        "the draft can't make {base}'s faces {angle}° off the pull: OCCT couldn't recompute {} ({}), where faces meet before their ends",
                        self.name(p),
                        status.name()
                    ),
                    None => format!(
                        "the draft can't make {base}'s faces {angle}° off the pull: OCCT couldn't build it ({})",
                        status.name()
                    ),
                };
                Error::new(ErrorCode::KernelFailed, message)
                    .with_parameter("angle")
                    .with_elements(problem.map(|p| self.name(p)))
                    .with_cause(format!("BRepOffsetAPI_DraftAngle::Build: {}", status.name()))
                    .with_suggestion(
                        "make the angle smaller: drafted faces that would meet across the part, or shrink a face to nothing, can't be built",
                    )
            }
            Refusal::DraftFaceComesToAPoint { face, tip } => {
                let (named, tip) = (self.name(ElementRef::face(face)), self.name(ElementRef::edge(tip)));
                let (how, parameter) = match self.place(face) {
                    Some(place) => (String::new(), place),
                    None => (", a face tangent to one listed, which a draft drafts with it".to_owned(), "faces".to_owned()),
                };
                Error::new(
                    ErrorCode::KernelFailed,
                    format!(
                        "the draft can't draft {named}{how}: it comes to a point at {tip}, as a cone's tip does, where OCCT's draft fails"
                    ),
                )
                .with_parameter(parameter)
                .with_elements([named.clone(), tip])
                .with_suggestion(format!(
                    "leave {named} out, and any face that joins it smoothly, or end it short of its point with a face across it"
                ))
            }
            Refusal::NotOneSolid { solids, loose, .. } => {
                let what = if loose.any() {
                    format!("{solids} solids and elements in none")
                } else {
                    format!("{solids} solids")
                };
                Error::new(
                    ErrorCode::InvalidInput,
                    format!("the draft drafts one solid, and {base}'s result is {what}"),
                )
                .with_parameter("base")
                .with_suggestion(
                    "draft a feature whose result is one solid: join the solids first, or draft each before they meet",
                )
            }
            Refusal::ResultNotOneSolid { solids, .. } => Error::new(
                ErrorCode::KernelFailed,
                format!("the kernel's draft of {base}'s solid made {solids} solids, not one"),
            )
            .with_suggestion(
                "make the angle smaller: a draft of one solid is one solid unless faces turned through it",
            ),
            Refusal::ResultInvalid { .. } => Error::new(
                ErrorCode::InvalidResult,
                format!("the kernel's draft of {base}'s solid isn't a valid solid"),
            )
            .with_cause(
                failure
                    .refusal
                    .describe(failure.cause.as_deref(), &|e| e.to_string())
                    .message,
            )
            .with_suggestion(
                "make the angle smaller, or set reversed: a face turned until it meets another, as a top turned 45° about one side meets the bottom at the other, leaves no valid solid",
            ),
            Refusal::DraftNotOneToOne { fault } => Error::new(
                ErrorCode::KernelFailed,
                format!(
                    "the kernel's draft of {base}'s solid doesn't map its elements one for one: {}",
                    fault.words(&|e| self.name(e))
                ),
            )
            .with_elements(fault.input_elements().into_iter().map(|e| self.name(e)))
            .with_suggestion(
                "report it with the document: a draft keeps the solid's faces, edges, and vertices, each modified into one of its own, and OCCT's result didn't",
            ),
            // An exception OCCT threw, which no seam explains ([`Draft::seam_refused`]
            // words one that does): the faces listed named, OCCT's words its cause.
            Refusal::Occt { .. } => {
                let named: Vec<String> = self
                    .faces
                    .numbers()
                    .map(|face| self.name(ElementRef::face(face)))
                    .collect();
                Error::new(
                    ErrorCode::KernelFailed,
                    format!(
                        "OCCT failed drafting {} of {base}'s solid {}° off the pull",
                        crate::pattern::first_said(&named),
                        self.angle
                    ),
                )
                .with_parameter("faces")
                .with_elements(named.iter().take(PROBLEMS_LISTED))
                .with_elements_total(named.len() as u64)
                .with_cause(
                    failure
                        .refusal
                        .describe(failure.cause.as_deref(), &|e| e.to_string())
                        .message,
                )
                .with_suggestion(
                    "draft the faces one at a time to find the one OCCT can't, and leave it out; if one face alone fails, report it with the document",
                )
            }
            // A face missing, or a value the gate takes but the kernel doesn't: the step
            // found the faces in the base's map, and the gate held the values to the
            // kernel's rules, so the kernel's words stand.
            _ => error,
        }
    }

    /// OCCT's refusal to add listed face `face`: by `status`, blaming `problem`, the face
    /// itself or one its tangent chain reached, an edge, or a vertex, or nothing; `why` the
    /// blamed face's description says.
    fn not_added(
        &self,
        face: u32,
        status: DraftStatus,
        problem: Option<ElementRef>,
        why: Why,
    ) -> Error {
        let listed = self.name(ElementRef::face(face));
        let status = status.name();
        let reason = match why {
            Why::NotDraftable(surface) => {
                format!("it's a {surface} face, and OCCT drafts only planes, cylinders, and cones")
            }
            Why::Parallel => "it's a plane parallel to the neutral plane, so there's no line on it to turn it about".to_owned(),
            Why::AxisOffPull(kind) => format!("it's a {kind} whose axis isn't the pull"),
            Why::Unknown => format!("OCCT couldn't recompute it ({status})"),
        };
        let (message, elements, suggestion) = match problem {
            Some(p) if p.kind == ElementKind::Face && p.index != face => {
                let reached = self.name(p);
                (
                    format!(
                        "the draft can't draft {listed}: {reached} is tangent to it, so it's drafted too, and {reason}"
                    ),
                    vec![listed.clone(), reached.clone()],
                    format!(
                        "draft the faces before the feature that joins {listed} smoothly to {reached}, or leave {listed} out"
                    ),
                )
            }
            Some(p) if p.kind != ElementKind::Face => (
                format!(
                    "the draft can't draft {listed}: OCCT couldn't recompute {} ({status})",
                    self.name(p)
                ),
                vec![listed.clone(), self.name(p)],
                format!("leave {listed} out, or make the angle smaller"),
            ),
            _ => (
                format!("the draft can't draft {listed}: {reason}"),
                vec![listed.clone()],
                match why {
                    Why::Parallel => {
                        format!("leave {listed} out, or draft it about a neutral plane it crosses")
                    }
                    Why::AxisOffPull(_) => format!(
                        "leave {listed} out, or draft it about a neutral plane square to its axis"
                    ),
                    Why::NotDraftable(_) | Why::Unknown => {
                        format!("leave {listed} out, or make the angle smaller")
                    }
                },
            ),
        };
        let error = Error::new(ErrorCode::KernelFailed, message)
            .with_elements(elements)
            .with_cause(format!("BRepOffsetAPI_DraftAngle::Add: {status}"))
            .with_suggestion(suggestion);
        match self.place(face) {
            Some(place) => error.with_parameter(place),
            None => error.with_parameter("faces"),
        }
    }

    /// A draft that drafted nothing (docs/ports/draft.md, section 2's T2): every listed face,
    /// `faces` in increasing order, already makes the angle with the pull, so OCCT kept every
    /// element. Read from the history's `drafted`, never from the volume, which a draft can
    /// keep (section 2's S).
    pub(crate) fn nothing_drafted(&self, faces: &[u32]) -> Error {
        let named: Vec<String> = faces
            .iter()
            .map(|&face| self.name(ElementRef::face(face)))
            .collect();
        let verb = if named.len() == 1 { "makes" } else { "make" };
        Error::new(
            ErrorCode::KernelFailed,
            format!(
                "the draft changes nothing: {} already {verb} {}° with the pull",
                crate::pattern::first_said(&named),
                self.angle
            ),
        )
        .with_parameter("angle")
        .with_elements(named.iter().take(PROBLEMS_LISTED))
        .with_elements_total(named.len() as u64)
        .with_suggestion(
            "the draft angle is measured from the pull, not added to the face's own: give the angle the face should end at",
        )
    }

    /// The kernel's refusal of the draft at `seam`, two faces in one plane joined along an
    /// edge, which OCCT's draft can't turn faces across at any angle: named, the listed one
    /// of them its parameter's place.
    /// OCCT's own refusal, `error`, is its cause.
    pub(crate) fn seam_refused(&self, seam: Seam, error: &Error) -> Error {
        let [a, b] = seam.faces;
        let edge = self.name(ElementRef::edge(seam.edge));
        let (first, second) = (
            self.name(ElementRef::face(a)),
            self.name(ElementRef::face(b)),
        );
        let parameter = self
            .place(a)
            .or_else(|| self.place(b))
            .unwrap_or_else(|| "faces".to_owned());
        Error::new(
            ErrorCode::KernelFailed,
            format!(
                "the draft can't draft across {edge}: it joins {first} and {second}, two faces in one plane, as a fuse or a pad flush with a face leaves them, and OCCT's draft can't turn faces across such an edge at any angle"
            ),
        )
        .with_parameter(parameter)
        .with_elements([edge, first, second])
        .with_cause(match error.worker_failure() {
            Some((_, failure)) => {
                failure
                    .refusal
                    .describe(failure.cause.as_deref(), &|e| self.name(e))
                    .message
            }
            None => error.message().to_owned(),
        })
        .with_suggestion(
            "draft each solid before they're joined flush, or make the flush faces one: sketch the whole outline and pad it once",
        )
    }
}

/// A draft's neutral face refused for what it is (docs/ports/draft.md, section 7.4):
/// `invalid_input`, naming the face; `what` is what the face is (`a cylinder face`), or none
/// where it's planar but has no outside.
fn neutral_refused(name: &ElementName, base: &FeatureId, what: Option<&str>) -> Error {
    let shown = crate::document::json::shown(name.as_str());
    let (message, suggestion) = match what {
        Some(what) => (
            format!("neutral, {shown}, is {what}: a draft's neutral plane is a planar face"),
            format!("name a planar face of {base}'s solid, or give xy, xz, or yz"),
        ),
        None => (
            format!(
                "neutral, {shown}, is a face with no outside: the solid holds it within itself, so its normal points no way to pull along"
            ),
            format!("name a face of {base}'s solid's boundary, or give xy, xz, or yz"),
        ),
    };
    Error::new(ErrorCode::InvalidInput, message)
        .with_parameter("neutral")
        .with_element(cut_short(name.as_str()))
        .with_suggestion(suggestion)
}

/// A draft's neutral face whose plane's point, as `describe` gives it, lies past a
/// kilometre of the origin on an axis, where the kernel's draft takes no point
/// (`check_draft`): `invalid_input`, naming the face.
fn neutral_far(name: &ElementName, point: [f64; 3]) -> Error {
    let shown = crate::document::json::shown(name.as_str());
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "neutral, {shown}, lies past a kilometre from the origin (its plane's point at {point:?}): the kernel drafts about a plane through a point within 1e6 mm of it on each axis"
        ),
    )
    .with_parameter("neutral")
    .with_element(cut_short(name.as_str()))
    .with_suggestion(
        "move the part nearer the origin, or draft about xy, xz, or yz, though the faces then turn about their lines on that plane, not on the face",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_protocol::{Axis, FaceOrientation};

    #[test]
    fn a_plane_neutral_sends_its_placed_normal_made_a_unit_again_bit_for_bit() {
        // A three-points plane's normal is one normalization of the cross product's: for
        // (6, 3, 2), 7 long, 6/7, 3/7, and 2/7 each rounded, a unit only to its rounding. The
        // draft makes it a unit again, so for a plane placed as before it sends the normal it
        // sent before under the same key (which holds the placed normal): here each component
        // moves up an ulp. Bits worked independently, in IEEE doubles by hand's arithmetic
        // (Python's), not by `vec3`.
        let placed = vec3::normalize([6.0, 3.0, 2.0]);
        assert_eq!(
            placed.map(f64::to_bits),
            [
                0x3feb_6db6_db6d_b6db,
                0x3fdb_6db6_db6d_b6db,
                0x3fd2_4924_9249_2492
            ]
        );
        let at = PlaneAt {
            normal: placed,
            offset: 1.0,
        };
        let neutral = plane_neutral(&FeatureId::new("w0000001").unwrap(), &at).unwrap();
        assert_eq!(
            neutral.normal.map(f64::to_bits),
            [
                0x3feb_6db6_db6d_b6dc,
                0x3fdb_6db6_db6d_b6dc,
                0x3fd2_4924_9249_2493
            ]
        );
        assert_eq!(neutral.point, placed);
    }

    fn face(surface: Surface) -> FaceDescription {
        FaceDescription {
            surface,
            area: 1.0,
            centroid: [0.0; 3],
            orientation: FaceOrientation::Forward,
        }
    }

    fn axis(direction: [f64; 3]) -> Axis {
        Axis {
            origin: [0.0; 3],
            direction,
        }
    }

    const UP: [f64; 3] = [0.0, 0.0, 1.0];

    #[test]
    fn why_a_face_cant_be_drafted_is_read_from_its_surface_and_the_pull() {
        let plane = |normal| {
            face(Surface::Plane {
                normal,
                location: [0.0; 3],
            })
        };
        // A plane facing along the pull, either way, unnormalized too: parallel to the
        // neutral plane. One leaning off it: OCCT's status says the rest.
        assert_eq!(why(&plane([0.0, 0.0, 2.0]), UP), Why::Parallel);
        assert_eq!(why(&plane([0.0, 0.0, -1.0]), UP), Why::Parallel);
        assert_eq!(why(&plane([1.0, 0.0, 0.0]), UP), Why::Unknown);
        assert_eq!(why(&plane([0.0, 1e-3, 1.0]), UP), Why::Unknown);
        // A cylinder or cone whose axis isn't the pull, either way: OCCT drafts none.
        let cylinder = |direction| {
            face(Surface::Cylinder {
                axis: axis(direction),
                radius: 1.0,
            })
        };
        let cone = |direction| {
            face(Surface::Cone {
                axis: axis(direction),
                radius: 1.0,
                half_angle: 0.2,
            })
        };
        assert_eq!(
            why(&cylinder([1.0, 0.0, 0.0]), UP),
            Why::AxisOffPull("cylinder")
        );
        assert_eq!(why(&cone([0.0, 1.0, 1.0]), UP), Why::AxisOffPull("cone"));
        assert_eq!(why(&cylinder([0.0, 0.0, -3.0]), UP), Why::Unknown);
        assert_eq!(why(&cone([0.0, 0.0, 1.0]), UP), Why::Unknown);
        // Anything else isn't a plane, a cylinder, or a cone.
        assert_eq!(
            why(
                &face(Surface::Sphere {
                    axis: axis(UP),
                    radius: 1.0
                }),
                UP
            ),
            Why::NotDraftable("sphere")
        );
        assert_eq!(
            why(&face(Surface::Bspline), UP),
            Why::NotDraftable(crate::elements::surface_type(&Surface::Bspline).word())
        );
    }

    fn refused(refusal: Refusal) -> Error {
        crate::worker::failure_error("Draft", Failure::new(refusal))
    }

    #[test]
    fn the_face_described_for_an_add_refused_is_the_face_blamed_or_else_the_face_listed() {
        let add = |problem| {
            refused(Refusal::DraftAddRefused {
                face: 2,
                status: DraftStatus::FaceRecomputation,
                problem,
            })
        };
        assert_eq!(blamed_face(&add(Some(ElementRef::face(5)))), Some(5));
        assert_eq!(blamed_face(&add(Some(ElementRef::edge(5)))), Some(2));
        assert_eq!(blamed_face(&add(None)), Some(2));
        // Another refusal, or another operation's, describes nothing.
        assert_eq!(
            blamed_face(&refused(Refusal::DraftBuildRefused {
                status: DraftStatus::EdgeRecomputation,
                problem: Some(ElementRef::face(1)),
            })),
            None
        );
        let shell = crate::worker::failure_error(
            "ThickSolid",
            Failure::new(Refusal::DraftAddRefused {
                face: 2,
                status: DraftStatus::FaceRecomputation,
                problem: None,
            }),
        );
        assert_eq!(blamed_face(&shell), None);
        assert_eq!(
            blamed_face(&Error::new(ErrorCode::WorkerTimeout, "timed out")),
            None
        );
    }

    fn words(map: &ElementMap, faces: &ListedNames) -> Error {
        let base = FeatureId::new("bbbbbbbb").unwrap();
        let draft = Draft {
            base: &base,
            angle: Angle::from_ndeg(5_000_000_000),
            map,
            faces,
        };
        draft.refused(
            refused(Refusal::DraftAddRefused {
                face: 3,
                status: DraftStatus::FaceRecomputation,
                problem: None,
            }),
            Some(Why::Parallel),
        )
    }

    #[test]
    fn a_neutral_faces_plane_is_its_point_and_its_normal_made_a_unit_its_zeros_positive() {
        // The pull is sent as the kernel takes it and the step's key holds it: a unit, with
        // no negative zero (`describe` may give one, as OCCT's frames carry its sign), so a
        // face whose normal is −0 on an axis pulls exactly as one whose normal is +0.
        let base = FeatureId::new("bbbbbbbb").unwrap();
        let name = ElementName::new("bbbbbbbb.box.Face6").unwrap();
        let top = |normal: [f64; 3]| FaceDescription {
            surface: Surface::Plane {
                normal,
                location: [1.0, -2.0, 10.0],
            },
            area: 100.0,
            centroid: [5.0, 5.0, 10.0],
            orientation: silico_protocol::FaceOrientation::Forward,
        };
        let plane = neutral_face(&name, &base, &top([-0.0, -0.0, 2.0])).unwrap();
        assert_eq!(plane.point, [1.0, -2.0, 10.0]);
        assert_eq!(
            plane.normal.map(f64::to_bits),
            [0.0f64, 0.0, 1.0].map(f64::to_bits)
        );
    }

    #[test]
    fn a_listed_face_is_named_as_written_and_another_by_the_bases_map_or_its_number() {
        let base = FeatureId::new("bbbbbbbb").unwrap();
        let map = ElementMap::primitive(
            base,
            &silico_protocol::Primitive::Box {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
        );
        let mut faces = ListedNames::default();
        faces.insert(3, 1, "bbbbbbbb.box.Face3");
        let error = words(&map, &faces);
        assert_eq!(
            error.message(),
            "the draft can't draft bbbbbbbb.box.Face3: it's a plane parallel to the neutral plane, so there's no line on it to turn it about"
        );
        assert_eq!(error.parameter(), Some("faces.1"));
        assert_eq!(error.elements(), ["bbbbbbbb.box.Face3"]);
        assert_eq!(
            error.cause(),
            Some("BRepOffsetAPI_DraftAngle::Add: FaceRecomputation")
        );
        assert_eq!(
            error.suggestion(),
            Some("leave bbbbbbbb.box.Face3 out, or draft it about a neutral plane it crosses")
        );
        // Unlisted, the face is the map's, and the parameter the list's.
        let error = words(&map, &ListedNames::default());
        assert_eq!(error.parameter(), Some("faces"));
        assert_eq!(error.elements(), ["bbbbbbbb.box.Face3"]);
        // A listed face is named as the document writes it, though the map names it
        // otherwise (a name written in FreeCAD's form, say); an edge of the same number is
        // the map's.
        let mut written = ListedNames::default();
        written.insert(3, 0, "Face3 as written");
        let error = words(&map, &written);
        assert_eq!(error.elements(), ["Face3 as written"]);
        let draft = Draft {
            base: &FeatureId::new("bbbbbbbb").unwrap(),
            angle: Angle::from_ndeg(5_000_000_000),
            map: &map,
            faces: &written,
        };
        assert_eq!(draft.name(ElementRef::edge(3)), "bbbbbbbb.box.Edge3");
        // A face the map hasn't is named by its number.
        let base = FeatureId::new("bbbbbbbb").unwrap();
        let draft = Draft {
            base: &base,
            angle: Angle::from_ndeg(5_000_000_000),
            map: &map,
            faces: &ListedNames::default(),
        };
        assert_eq!(draft.name(ElementRef::face(9)), "Face9");
    }

    #[test]
    fn a_draft_of_many_faces_says_the_first_ten_names_the_first_hundred_and_counts_them_all() {
        // A draft that drafts nothing, or that OCCT throws on, names its faces: the message
        // the first SAID (10), the rest counted; `elements` the first PROBLEMS_LISTED (100),
        // `elements_total` every one. Each face is named by its number (the map has none).
        let base = FeatureId::new("bbbbbbbb").unwrap();
        let map = ElementMap::primitive(
            base.clone(),
            &silico_protocol::Primitive::Box {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
        );
        let numbers: Vec<u32> = (101..=220).collect();
        let mut faces = ListedNames::default();
        for (position, &face) in numbers.iter().enumerate() {
            faces.insert(face, position, &format!("Face{face}"));
        }
        let draft = Draft {
            base: &base,
            angle: Angle::from_ndeg(5_000_000_000),
            map: &map,
            faces: &faces,
        };
        let said = "Face101, Face102, Face103, Face104, Face105, Face106, Face107, Face108, Face109, Face110, and 110 more";
        let named: Vec<String> = (101..=200).map(|face| format!("Face{face}")).collect();
        let nothing = draft.nothing_drafted(&numbers);
        assert_eq!(
            nothing.message(),
            format!("the draft changes nothing: {said} already make 5° with the pull")
        );
        let occt = draft.refused(
            refused(Refusal::Occt {
                operation: silico_protocol::Operation::Draft,
                edges: Vec::new(),
            }),
            None,
        );
        assert_eq!(
            occt.message(),
            format!("OCCT failed drafting {said} of bbbbbbbb's solid 5° off the pull")
        );
        for error in [nothing, occt] {
            assert_eq!(error.elements(), named.as_slice(), "{error:?}");
            assert_eq!(error.elements_total(), 120, "{error:?}");
        }
    }

    #[test]
    fn an_invalid_result_and_one_of_not_one_solid_are_the_drafts() {
        let base = FeatureId::new("bbbbbbbb").unwrap();
        let map = ElementMap::primitive(
            base.clone(),
            &silico_protocol::Primitive::Box {
                dx: 10.0,
                dy: 10.0,
                dz: 10.0,
            },
        );
        let faces = ListedNames::default();
        let draft = Draft {
            base: &base,
            angle: Angle::from_ndeg(45_000_000_000),
            map: &map,
            faces: &faces,
        };
        let invalid = draft.refused(
            refused(Refusal::ResultInvalid {
                operation: silico_protocol::Operation::Draft,
                edges: Vec::new(),
            }),
            None,
        );
        assert_eq!(invalid.code(), ErrorCode::InvalidResult);
        assert_eq!(
            invalid.message(),
            "the kernel's draft of bbbbbbbb's solid isn't a valid solid"
        );
        assert_eq!(invalid.parameter(), None);
        assert!(invalid.elements().is_empty());
        let loose = draft.refused(
            refused(Refusal::NotOneSolid {
                operation: silico_protocol::Operation::Draft,
                solids: 2,
                loose: silico_protocol::LooseElements::default(),
            }),
            None,
        );
        assert_eq!(loose.code(), ErrorCode::InvalidInput);
        assert_eq!(
            loose.message(),
            "the draft drafts one solid, and bbbbbbbb's result is 2 solids"
        );
        assert_eq!(loose.parameter(), Some("base"));
        // A build refused with no element blamed.
        let build = draft.refused(
            refused(Refusal::DraftBuildRefused {
                status: DraftStatus::NoError,
                problem: None,
            }),
            None,
        );
        assert_eq!(
            build.message(),
            "the draft can't make bbbbbbbb's faces 45° off the pull: OCCT couldn't build it (NoError)"
        );
        assert!(build.elements().is_empty());
        assert_eq!(build.parameter(), Some("angle"));
        // Another operation's refusal is left as it was.
        let other =
            crate::worker::failure_error("ThickSolid", Failure::new(Refusal::NothingOffset));
        assert_eq!(draft.refused(other.clone(), None), other);
    }

    /// A box-like topology: face 1 (the listed one) holding edges 1, 2, 3; face 2 holding
    /// edges 1 and 4; face 3 holding edges 2 and 5; face 4 holding edge 3; and each face's
    /// plane as `planes` gives it (none where it isn't a plane).
    fn seam_of(refusal: Refusal, planes: &[Option<PointNormal>; 4]) -> Option<Seam> {
        let topology = Topology {
            face_edges: vec![vec![1, 2, 3], vec![1, 4], vec![2, 5], vec![3]],
            ..Topology::default()
        };
        find_seam(&refused(refusal), &[1], &topology, &mut |face| {
            planes[usize::try_from(face).unwrap() - 1]
        })
    }

    #[test]
    fn a_faces_batch_starts_at_the_first_face_of_its_thousand() {
        assert_eq!(silico_protocol::DESCRIBE_BATCH, 1000);
        for (face, first) in [
            (0, None),
            (1, Some(1)),
            (999, Some(1)),
            (1000, Some(1)),
            (1001, Some(1001)),
            (2000, Some(1001)),
            (2001, Some(2001)),
            (u32::MAX, Some(4_294_967_001)),
        ] {
            assert_eq!(batch_start(face), first, "{face}");
        }
    }

    #[test]
    fn a_seam_is_two_faces_of_one_plane_and_side_sharing_an_edge() {
        let plane = |normal: [f64; 3], point: [f64; 3]| Some(PointNormal { point, normal });
        let front = plane([0.0, -1.0, 0.0], [0.0, 0.0, 0.0]);
        let build = |edge: u32| Refusal::DraftBuildRefused {
            status: DraftStatus::EdgeRecomputation,
            problem: Some(ElementRef::edge(edge)),
        };
        let occt = Refusal::Occt {
            operation: silico_protocol::Operation::Draft,
            edges: Vec::new(),
        };
        // Face 2 in face 1's plane (its point elsewhere on it), across edge 1.
        let flush = [front, plane([0.0, -1.0, 0.0], [7.0, 0.0, 3.0]), None, None];
        let at_1 = Some(Seam {
            edge: 1,
            faces: [1, 2],
        });
        assert_eq!(seam_of(build(1), &flush), at_1);
        assert_eq!(seam_of(occt.clone(), &flush), at_1);
        // The blamed edge isn't the seam (edge 3, to face 4, not a plane): the listed
        // face's seam is found all the same.
        assert_eq!(seam_of(build(3), &flush), at_1);
        // The blamed edge is the seam, and the first found: edge 2, to face 3 in the plane.
        let both = [
            front,
            flush[1],
            plane([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            None,
        ];
        assert_eq!(
            seam_of(build(2), &both),
            Some(Seam {
                edge: 2,
                faces: [1, 3],
            })
        );
        // A plane 2e-7 off face 1's (past LENGTH_TOLERANCE, 1e-7), or 1e-7 off (within it).
        let off = |d: f64| [front, plane([0.0, -1.0, 0.0], [7.0, d, 3.0]), None, None];
        assert_eq!(seam_of(build(1), &off(2e-7)), None);
        assert_eq!(seam_of(build(1), &off(-2e-7)), None);
        assert_eq!(seam_of(build(1), &off(1e-7)), at_1);
        // Facing the other way (a slot's far wall), or turned 1e-5 rad: not one plane.
        let facing = [front, plane([0.0, 1.0, 0.0], [7.0, 0.0, 3.0]), None, None];
        assert_eq!(seam_of(build(1), &facing), None);
        // At SEAM_COSINE exactly (face 2's normal scaled so the dot is that value): not one
        // plane, since the cosine must pass it.
        let at_bound = [
            front,
            plane([0.0, -SEAM_COSINE, 0.0], [7.0, 0.0, 3.0]),
            None,
            None,
        ];
        assert_eq!(seam_of(build(1), &at_bound), None);
        let past_bound = [
            front,
            plane([0.0, -(SEAM_COSINE + f64::EPSILON), 0.0], [7.0, 0.0, 3.0]),
            None,
            None,
        ];
        assert_eq!(seam_of(build(1), &past_bound), at_1);
        let turned = [
            front,
            plane([1e-5, -(1.0f64 - 1e-10).sqrt(), 0.0], [7.0, 0.0, 3.0]),
            None,
            None,
        ];
        assert_eq!(seam_of(build(1), &turned), None);
        // A refusal no seam explains: an add refused, or no draft's.
        let add = Refusal::DraftAddRefused {
            face: 1,
            status: DraftStatus::FaceRecomputation,
            problem: None,
        };
        assert_eq!(seam_of(add, &flush), None);
        let topology = Topology {
            face_edges: vec![vec![1], vec![1]],
            ..Topology::default()
        };
        let other =
            crate::worker::failure_error("ThickSolid", Failure::new(Refusal::NothingOffset));
        assert_eq!(find_seam(&other, &[1], &topology, &mut |_| front), None);
    }
}
