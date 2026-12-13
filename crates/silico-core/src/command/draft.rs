//! M6.16's draft read, `draft` (docs/ports/draft.md, decision 4's condition): a draft as the
//! model a read names built it, so an agent sees every face it drafted, those it lists and
//! those OCCT drafted with them through tangency, which the file doesn't list. Its angle and
//! `reversed` as stored; its neutral plane resolved as its step resolved it (the point and
//! the unit pull normal the rebuild sent the kernel); every face it lists or drafted, in its
//! base's face order, each by its name and what the draft did to it (`state`); and the
//! draft's own problems.
//!
//! A read asks no worker anything: its faces and a neutral face are found in its base's
//! element map, as its step finds them (`references::find`); a neutral face is read from
//! its base's description, which the rebuild kept (`Model::description`); and the faces it
//! drafted are those its step's result keeps (`Model::drafted`), made, kept in memory, or
//! read from the rebuild cache.

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::{SketchPlane, Surface, vec3};

use super::elements::{built, solid};
use super::{ModelChoice, Problems, ReadCommand, Running, SessionId, Sessions};
use crate::document::{
    Angle, ElementName, FeatureId, Length, NameField, NeutralPlane, Operation, OriginOrName,
    PROBLEMS_LISTED,
};
use crate::kernel::{Clients, ElementKind, ElementRef};
use crate::recompute::Model;
use crate::references::CANDIDATES;
use crate::worker::SILICO_BUG;
use crate::{Error, ErrorCode};

impl<P: Clients + 'static> Sessions<P> {
    /// `draft` (M6.16): the draft `draft` of the model `model` names, as its rebuild built
    /// it ([`DraftRead`]). Refused, naming `draft`, for a feature the document doesn't have,
    /// or one that isn't a draft, the document's first drafts the candidates; or for a
    /// suppressed one, which drafts nothing. A draft that failed, or is blocked, isn't
    /// refused: its problems say why, and what of it can be read is. Read as every model is
    /// ([`read_model`](Self::read_model)): the current one queued, waiting for the
    /// revision's rebuild, or the newest published at once, counted among the session's
    /// published reads.
    pub fn draft(
        &self,
        session: &SessionId,
        model: ModelChoice,
        draft: FeatureId,
    ) -> Running<DraftRead> {
        self.read_model(session, ReadCommand::Draft, model, move |read| {
            let _span = tracing::info_span!(
                "draft",
                feature = draft.as_str(),
                model = read.model_read().of.as_str()
            )
            .entered();
            self::read(read.model(), &draft)
        })
    }
}

/// What `draft` answers: the draft as its model built it.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftRead {
    /// The draft's ID, as the request named it.
    pub draft: FeatureId,
    /// Its angle, as the document stores it.
    pub angle: Angle,
    /// Whether it's reversed, as the document stores it.
    pub reversed: bool,
    /// Its neutral plane, as its rebuild resolved it and sent it to the kernel; none where
    /// it couldn't be resolved: `problems` says why, or the base didn't build.
    pub neutral: Option<NeutralRead>,
    /// Every face it lists or drafted, in its base's face order (each once): none where its
    /// base didn't build or its faces couldn't be found.
    pub faces: Vec<DraftFace>,
    /// The draft's own problems, as `check` gives them, then any the read meets that they
    /// don't hold already, the first [`PROBLEMS_LISTED`]: none when it built.
    pub problems: Vec<Error>,
    /// How many problems there are, listed or not.
    pub problems_total: u64,
}

/// A point in global coordinates, each coordinate rounded to the nanometre.
pub type Point = [Length; 3];

/// A draft's neutral plane, resolved: the point and the unit normal its step sent the
/// kernel, the normal its pull.
#[derive(Debug, Clone, PartialEq)]
pub struct NeutralRead {
    /// A point on it: the origin for an origin plane, or the point `describe` gives on a
    /// face's plane.
    pub point: Point,
    /// Its unit normal, the pull: an origin plane's (+Z, −Y, +X), or a face's outward one.
    pub normal: [f64; 3],
}

/// One face of a draft's base, listed or drafted.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftFace {
    /// Its name in its base's solid (the draft's solid's too: a draft renames nothing), as
    /// `elements` gives it.
    pub name: ElementName,
    /// What the draft did to it; none where the draft didn't build.
    pub state: Option<FaceState>,
}

/// What a draft did to a face of its base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FaceState {
    /// Listed in `faces`, and drafted.
    Named,
    /// Drafted by OCCT through tangency to a listed face, but not listed (decision 4).
    Tangent,
    /// Listed, but OCCT gave it no new surface: it already stood at the angle (section 2's
    /// T2), drafted with other faces that changed.
    Unchanged,
}

impl FaceState {
    /// Every state, in the order the contract lists them.
    pub const ALL: [FaceState; 3] = [FaceState::Named, FaceState::Tangent, FaceState::Unchanged];

    /// As the read writes it.
    pub const fn as_str(self) -> &'static str {
        match self {
            FaceState::Named => "named",
            FaceState::Tangent => "tangent",
            FaceState::Unchanged => "unchanged",
        }
    }

    /// A face's state, from whether the draft lists it and whether OCCT drafted it; none for
    /// a face it neither lists nor drafted, which the read doesn't give.
    pub const fn of(listed: bool, drafted: bool) -> Option<FaceState> {
        match (listed, drafted) {
            (true, true) => Some(FaceState::Named),
            (false, true) => Some(FaceState::Tangent),
            (true, false) => Some(FaceState::Unchanged),
            (false, false) => None,
        }
    }
}

/// The problems a read gathers: the draft's own, as `check` gives them, then any the read
/// meets that they don't hold already; the first [`PROBLEMS_LISTED`] listed, every one
/// counted.
struct Gathered {
    errors: Vec<Error>,
    total: u64,
}

impl Gathered {
    fn add(&mut self, error: Error) {
        if self.errors.contains(&error) {
            return;
        }
        if self.errors.len() < PROBLEMS_LISTED {
            self.errors.push(error);
        }
        self.total += 1;
    }
}

/// The draft `id` of `model`, as its rebuild built it ([`DraftRead`]): what `draft` answers
/// from the model it reads, refused as it refuses.
pub fn read(model: &Model, id: &FeatureId) -> Result<DraftRead, Problems> {
    let Draft {
        faces,
        angle,
        neutral,
        reversed,
    } = draft_of(model, id)?;
    // Its own problems, as a read of its solid gives them: none when it built.
    let mut problems = match built(model, id, false) {
        Ok(_) => Gathered {
            errors: Vec::new(),
            total: 0,
        },
        Err(refused) => Gathered {
            errors: refused.errors().to_vec(),
            total: refused.total(),
        },
    };
    let draft_built = problems.total == 0;
    let found = match model.standing_base(id) {
        Some(base) => found(model, id, base, faces, neutral),
        None => Err(Unfound::Unbuilt),
    };
    let found = match found {
        Ok(found) => Some(found),
        Err(Unfound::Unbuilt) => None,
        Err(Unfound::Because(errors)) => {
            for error in errors {
                problems.add(error);
            }
            None
        }
    };
    let mut read = DraftRead {
        draft: id.clone(),
        angle,
        reversed,
        neutral: None,
        faces: Vec::new(),
        problems: Vec::new(),
        problems_total: 0,
    };
    if let Some(found) = &found {
        match &found.neutral {
            Ok((point, normal)) => {
                read.neutral = Some(NeutralRead {
                    point: rounded(*point)?,
                    normal: *normal,
                });
            }
            Err(error) => problems.add(error.clone()),
        }
        let drafted = if draft_built {
            match model.drafted(id) {
                Some(drafted) => Some(drafted),
                None => {
                    problems.add(bug(
                        id,
                        "the draft built, but its drafted faces weren't kept",
                    ));
                    None
                }
            }
        } else {
            None
        };
        read.faces = faces_of(found, drafted).map_err(|error| Problems::from(bug(id, error)))?;
    }
    // A read never leaves its faces unread with no problem to say why.
    if found.is_none() && problems.total == 0 {
        problems.add(bug(id, "the draft's faces couldn't be read, nor why"));
    }
    read.problems = problems.errors;
    read.problems_total = problems.total;
    Ok(read)
}

/// A draft's fields, as its document holds them.
struct Draft<'m> {
    faces: &'m [ElementName],
    angle: Angle,
    neutral: &'m NeutralPlane,
    reversed: bool,
}

/// The draft `id` of `model`'s document, or why there's none: a feature the document
/// doesn't have, or one that isn't a draft, each `invalid_input` naming `draft`, the
/// document's first [`CANDIDATES`] drafts, in timeline order, the candidates (as `pattern`
/// offers patterns); or a suppressed draft, which drafts nothing, refused naming `draft` and
/// the feature, as `pattern` refuses a suppressed pattern.
fn draft_of<'m>(model: &'m Model, id: &FeatureId) -> Result<Draft<'m>, Problems> {
    let document = model.document();
    let refused = |message: String| {
        let drafts: Vec<String> = document
            .features
            .iter()
            .filter(|f| matches!(f.operation, Operation::Draft { .. }))
            .take(CANDIDATES)
            .map(|f| f.id.as_str().to_owned())
            .collect();
        let suggestion = if drafts.is_empty() {
            "the document has no draft: add a draft, and read it by its ID"
        } else {
            "name a draft of the document, by its ID"
        };
        Problems::from(
            Error::new(ErrorCode::InvalidInput, message)
                .with_parameter("draft")
                .with_suggestion(suggestion)
                .with_candidates(drafts),
        )
    };
    let Some(feature) = document.features.iter().find(|f| &f.id == id) else {
        return Err(refused(format!("the document has no feature {id}")));
    };
    let Operation::Draft {
        faces,
        angle,
        neutral,
        reversed,
        ..
    } = &feature.operation
    else {
        return Err(refused(format!(
            "{id} is {}, not a draft",
            crate::error::article(feature.operation.type_name())
        )));
    };
    if feature.suppressed {
        return Err(Problems::from(
            Error::new(
                ErrorCode::InvalidInput,
                format!("{id} is suppressed, so it drafts no faces"),
            )
            .with_feature(id.as_str())
            .with_parameter("draft")
            .with_suggestion(format!(
                "unsuppress {id} first (suppress_feature with suppressed false), or name a draft that isn't suppressed"
            )),
        ));
    }
    Ok(Draft {
        faces,
        angle: *angle,
        neutral,
        reversed: *reversed,
    })
}

/// Why a draft's faces weren't found: its base didn't build, which the draft's own problems
/// say (it's blocked on it); or a reason of the read's own.
enum Unfound {
    Unbuilt,
    Because(Vec<Error>),
}

/// A neutral plane's point and unit normal, unrounded, as a draft's step sends them.
type Plane = ([f64; 3], [f64; 3]);

/// What a draft's references come to in its base's solid: each listed face's number, and
/// its neutral plane's point and unit normal, or why that couldn't be had; and the base's
/// element map, which names its faces.
struct Found<'m> {
    listed: BTreeSet<u32>,
    neutral: Result<Plane, Error>,
    map: &'m crate::naming::ElementMap,
}

/// Draft `id`'s faces and neutral plane, found in `base`'s solid as its step finds them
/// (docs/ports/draft.md, section 7.4): its faces and a neutral face found in `base`'s map
/// at once (`references::find`, each broken one `reference_broken` with candidates); a
/// neutral face read from `base`'s kept description, a plane with an outside, its normal
/// made a unit vector as the step makes it; an origin plane through the origin, its normal
/// the origin plane's. A base that didn't build is the draft's block, said already; a base
/// whose description wasn't kept is refused as `elements` refuses it.
fn found<'m>(
    model: &'m Model,
    id: &FeatureId,
    base: &FeatureId,
    faces: &[ElementName],
    neutral: &NeutralPlane,
) -> Result<Found<'m>, Unfound> {
    if built(model, base, false).is_err() {
        return Err(Unfound::Unbuilt);
    }
    let Some(map) = model.element_map(base) else {
        return Err(Unfound::Because(vec![bug(
            base,
            "its solid built, but its elements couldn't be named",
        )]));
    };
    let makers = |f: &FeatureId| model.maker(f);
    let mut wanted: Vec<(NameField, &ElementName, ElementKind)> = faces
        .iter()
        .enumerate()
        .map(|(i, name)| (NameField::Drafted(i), name, ElementKind::Face))
        .collect();
    if let Some(name) = neutral.name() {
        wanted.push((NameField::Neutral, name, ElementKind::Face));
    }
    let elements = crate::references::find(id, &wanted, map, &makers)
        .map_err(|broken| Unfound::Because(broken.errors))?;
    let listed: BTreeSet<u32> = elements
        .iter()
        .take(faces.len())
        .map(|element| element.index)
        .collect();
    let neutral = match neutral {
        OriginOrName::Origin(plane) => Ok(([0.0; 3], SketchPlane::from(*plane).normal())),
        OriginOrName::Name(name) => {
            let Some(element) = elements.get(faces.len()) else {
                return Err(Unfound::Because(vec![bug(
                    id,
                    "the draft's neutral face wasn't found with its faces",
                )]));
            };
            neutral_face(model, id, base, name, *element)?
        }
    };
    Ok(Found {
        listed,
        neutral,
        map,
    })
}

/// The neutral face `element`, named `name`, of `base`'s solid, as draft `id`'s step reads
/// it: a plane with an outside, its point `describe`'s and its normal the face's outward
/// one, made a unit vector; or the step's refusal of it, naming `id`.
fn neutral_face(
    model: &Model,
    id: &FeatureId,
    base: &FeatureId,
    name: &ElementName,
    element: ElementRef,
) -> Result<Result<Plane, Error>, Unfound> {
    let Some(described) = model.description(base) else {
        // Why it wasn't described, as `elements` says it of that solid.
        let why = solid(model, base, false)
            .err()
            .map(|problems| problems.errors().to_vec())
            .filter(|errors| !errors.is_empty())
            .unwrap_or_else(|| vec![bug(base, "its solid wasn't described, nor why")]);
        return Err(Unfound::Because(why));
    };
    let Some(face) = (element.index as usize)
        .checked_sub(1)
        .and_then(|i| described.faces.get(i))
    else {
        return Err(Unfound::Because(vec![bug(
            id,
            "the draft's neutral face was found, but not described",
        )]));
    };
    let named = |error: Error| error.with_feature(id.as_str());
    Ok(match (&face.surface, face.orientation.has_outside()) {
        // As the step makes it: `describe`'s reply check holds a plane's normal a unit vector
        // to NORMAL_LENGTH_TOLERANCE, and the pull is made exactly a unit.
        (Surface::Plane { normal, location }, true) => {
            Ok((*location, vec3::normalize(*normal).map(|c| c + 0.0)))
        }
        (Surface::Plane { .. }, false) => {
            Err(named(crate::draft::neutral_refused(name, base, None)))
        }
        _ => {
            let what = crate::pattern::what(&crate::pattern::Geometry::Face(face.clone()));
            Err(named(crate::draft::neutral_refused(
                name,
                base,
                Some(&what),
            )))
        }
    })
}

/// Every face `found` lists, and every face `drafted` holds, in the base's face order, each
/// named by the base's map, with its state: none for each where the draft didn't build
/// (`drafted` none). Or what's wrong, a bug: a face the map doesn't name.
fn faces_of(found: &Found<'_>, drafted: Option<&[u32]>) -> Result<Vec<DraftFace>, &'static str> {
    let drafted_set: BTreeSet<u32> = drafted.unwrap_or(&[]).iter().copied().collect();
    let mut faces: BTreeMap<u32, Option<FaceState>> = BTreeMap::new();
    for &face in found.listed.iter().chain(&drafted_set) {
        let state = match drafted {
            Some(_) => FaceState::of(found.listed.contains(&face), drafted_set.contains(&face)),
            None => None,
        };
        faces.insert(face, state);
    }
    faces
        .into_iter()
        .map(|(index, state)| {
            let element = ElementRef {
                kind: ElementKind::Face,
                index,
            };
            let name = found
                .map
                .name(element)
                .ok_or("a face the draft lists or drafted has no name in its base's solid")?;
            Ok(DraftFace {
                name: ElementName::from(&*name),
                state,
            })
        })
        .collect()
}

/// `point`, each coordinate rounded to the nanometre, once.
fn rounded(point: [f64; 3]) -> Result<Point, Problems> {
    Ok([length(point[0])?, length(point[1])?, length(point[2])?])
}

fn length(mm: f64) -> Result<Length, Problems> {
    Length::rounded(mm).ok_or_else(|| {
        Error::new(
            ErrorCode::Internal,
            format!("a draft's read worked out a length of {mm} mm, which isn't one"),
        )
        .with_suggestion(SILICO_BUG)
        .into()
    })
}

/// A bug's refusal, naming `feature`.
fn bug(feature: &FeatureId, what: &str) -> Error {
    Error::new(ErrorCode::Internal, format!("{feature}: {what}"))
        .with_feature(feature.as_str())
        .with_suggestion(SILICO_BUG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faces_state_is_named_tangent_or_unchanged_by_whether_its_listed_and_drafted() {
        assert_eq!(FaceState::of(true, true), Some(FaceState::Named));
        assert_eq!(FaceState::of(false, true), Some(FaceState::Tangent));
        assert_eq!(FaceState::of(true, false), Some(FaceState::Unchanged));
        assert_eq!(FaceState::of(false, false), None);
        assert_eq!(
            FaceState::ALL.map(FaceState::as_str),
            ["named", "tangent", "unchanged"]
        );
    }

    #[test]
    fn the_problems_a_read_gathers_are_each_listed_once_the_first_hundred_and_all_counted() {
        let error = |n: usize| Error::new(ErrorCode::InvalidInput, format!("problem {n}"));
        let mut gathered = Gathered {
            errors: vec![error(0)],
            total: 1,
        };
        // One already listed isn't listed again, nor counted.
        gathered.add(error(0));
        assert_eq!((gathered.errors.len(), gathered.total), (1, 1));
        for n in 1..=PROBLEMS_LISTED {
            gathered.add(error(n));
        }
        assert_eq!(gathered.errors.len(), PROBLEMS_LISTED);
        assert_eq!(gathered.total, PROBLEMS_LISTED as u64 + 1);
        assert_eq!(gathered.errors.last(), Some(&error(PROBLEMS_LISTED - 1)));
    }

    #[test]
    fn a_length_that_isnt_one_is_a_bug_never_a_panic() {
        for value in [f64::NAN, f64::INFINITY, 1e30] {
            let problems = length(value).unwrap_err();
            assert_eq!(problems.errors()[0].code(), ErrorCode::Internal, "{value}");
        }
        assert_eq!(length(-0.0).unwrap(), Length::from_nm(0));
    }
}
