//! Planes 2's plane read, `plane` (docs/ports/construction-planes.md, section 7.4 and
//! decision 7): a construction plane as the model a read names placed it, for the app to
//! draw and pick planes and for an agent to check where a plane landed before sketching on
//! it. Its unit normal and its offset, the frame a sketch on it takes when its x is left
//! out (origin n·d, its `default_x` token, x and y), or, where the rebuild didn't place it,
//! the rebuild's one error for it, as `sketch` reports a face sketch's plane.
//!
//! A read asks no worker anything: the model keeps each plane's placement as its outcome
//! ([`Model::plane`]).

use silico_protocol::{FaceFrame, FaceFrameError, SketchPlane};

use super::elements::built;
use super::of_kind::{Kind, feature_of};
use super::{ModelChoice, Problems, ReadCommand, Running, SessionId, Sessions};
use crate::document::{AxisToken, FeatureId, Operation};
use crate::kernel::Clients;
use crate::plane::PlaneAt;
use crate::recompute::{FeatureOutcome, Model};
use crate::worker::SILICO_BUG;
use crate::{Error, ErrorCode};

impl<P: Clients + 'static> Sessions<P> {
    /// `plane` (decision 7): the construction plane `plane` of the model `model` names, as
    /// its rebuild placed it ([`PlaneRead`]). Refused, naming `plane`, for a feature the
    /// document doesn't have, or one that isn't a plane, the document's first planes the
    /// candidates; or for a suppressed one, which isn't placed. A plane that wasn't placed
    /// isn't refused: its `placed` is none and its problem says why. Read as every model is
    /// ([`read_model`](Self::read_model)): the current one queued, waiting for the
    /// revision's rebuild, or the newest published at once, counted among the session's
    /// published reads.
    pub fn plane(
        &self,
        session: &SessionId,
        model: ModelChoice,
        plane: FeatureId,
    ) -> Running<PlaneRead> {
        self.read_model(session, ReadCommand::Plane, model, move |read| {
            let _span = tracing::info_span!(
                "plane",
                feature = plane.as_str(),
                model = read.model_read().of.as_str()
            )
            .entered();
            self::read(read.model(), &plane)
        })
    }
}

/// What `plane` answers: the plane as its model placed it, or why it wasn't.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaneRead {
    /// The plane's ID, as the request named it.
    pub plane: FeatureId,
    /// Where the rebuild placed it; or the rebuild's one error for it, as `check` reports
    /// it and a read of a feature's solid words it: a reference broken (with candidates), a
    /// reference that can't make a plane or a plane past the reach (`invalid_input`), the
    /// error a read of its own solid gives when it's blocked (the root it's blocked on, or
    /// the kernel fault, kept), or a bug's (`internal`).
    pub placed: Result<Placed, Error>,
}

/// A placed plane: its normal and offset, and the frame of a sketch on it whose x is left
/// out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Its unit normal and its offset along it from the model's origin, `reversed` taken.
    pub at: PlaneAt,
    /// The x a sketch on it takes when none is given (F1's token for its normal).
    pub default_x: AxisToken,
    /// The frame of a sketch on it, not reversed, its x following `default_x` (F1, F2): its
    /// origin n·d, the point of the plane nearest the model's origin.
    pub frame: FaceFrame,
}

/// The plane `id` of `model`, as its rebuild placed it: its normal and offset and its
/// default frame, or the rebuild's one error for it ([`problem`]). What `plane` answers,
/// for a model a test rebuilt itself.
pub fn read(model: &Model, id: &FeatureId) -> Result<PlaneRead, Problems> {
    plane_of(model, id)?;
    let placed = match model.plane(id) {
        Some(at) => {
            let default_x = at.default_x();
            // F1's token is never along the normal, and a placed plane's values are finite
            // and its normal a unit: a frame refused here is a bug's.
            let frame = at
                .frame(default_x, false)
                .map_err(|refusal| Problems::from(unframed(id, &refusal)))?;
            Ok(Placed {
                at: *at,
                default_x,
                frame,
            })
        }
        None => Err(problem(model, id)?),
    };
    Ok(PlaneRead {
        plane: id.clone(),
        placed,
    })
}

/// The plane `id` of `model`'s document, or why there's none ([`feature_of`]'s refusals;
/// a suppressed plane is one that isn't placed).
fn plane_of(model: &Model, id: &FeatureId) -> Result<(), Problems> {
    let kind = Kind {
        field: "plane",
        noun: "a construction plane",
        suppressed: "isn't placed",
        none: "the document has no construction plane: add a plane, and read it by its ID",
        some: "name a construction plane of the document, by its ID",
    };
    feature_of(model, id, &kind, |f| {
        matches!(f.operation, Operation::Plane { .. }).then_some(())
    })
}

/// The rebuild's one error for the plane `id`, which it didn't place, as `check` reports it
/// and a read of a feature's solid words it (its first, for a plane whose references are
/// broken: the rest are `check`'s). Refused only as a bug: a plane the model holds neither a
/// placement of nor a failure.
fn problem(model: &Model, id: &FeatureId) -> Result<Error, Problems> {
    let failure = match model.outcome(id) {
        Some(
            FeatureOutcome::Failed(_)
            | FeatureOutcome::Broken { .. }
            | FeatureOutcome::Blocked { .. },
        ) => built(model, id, false)
            .err()
            .and_then(|problems| problems.errors().first().cloned()),
        _ => None,
    };
    failure.ok_or_else(|| unplaced(id).into())
}

/// A bug's refusal: a plane the model holds no placement of, though it doesn't say why.
fn unplaced(id: &FeatureId) -> Error {
    Error::new(
        ErrorCode::Internal,
        format!("the model holds no placement of the plane {id}, nor why"),
    )
    .with_feature(id.as_str())
    .with_suggestion(SILICO_BUG)
}

/// A bug's refusal: a placed plane whose default frame can't be made, and the frame's
/// refusal, which says why.
fn unframed(id: &FeatureId, refusal: &FaceFrameError) -> Error {
    let why = match refusal {
        FaceFrameError::AxisAlongNormal(off) => format!(
            "its x is along its normal, {} off it",
            silico_protocol::format_number(*off)
        ),
        FaceFrameError::Invalid(invalid) => invalid.message.clone(),
    };
    Error::new(
        ErrorCode::Internal,
        format!("the plane {id} is placed, but its default frame can't be made: {why}"),
    )
    .with_feature(id.as_str())
    .with_suggestion(SILICO_BUG)
}

impl Placed {
    /// The frame as a sketch plane, for its origin and axes as `sketch` writes a sketch
    /// plane's, each component plus 0 by [`SketchPlane`]'s accessors, so the two reads write
    /// one frame alike, byte for byte.
    pub fn sketch_plane(&self) -> SketchPlane {
        SketchPlane::Face(self.frame)
    }
}
