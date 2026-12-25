//! The angle inside a body at one of its edges (docs/design/simulation.md, section 8), from
//! the edge's two sides as the kernel gives them ([`KernelRequest::edge_sides`]). Two of the
//! warnings that doubt a stress are judged by it.
//!
//! [`KernelRequest::edge_sides`]: crate::kernel::KernelRequest::edge_sides

use silico_protocol::vec3::dot;
use silico_protocol::{EdgeSides, Refusal, SidesTrouble};

use crate::Error;

/// Within this many degrees of 0 or of 360, an inside angle can't be told from the other.
/// Either way the edge's two faces lie on each other there: the body is a blade's edge between
/// them, or all but a slit between them, and only how each curves away says which. The
/// kernel's own directions are off by under a millionth of a degree even at an edge it
/// approximates, so this leaves room for one a STEP file holds roughly, and it's a tenth of
/// the 1° a warning is judged at.
const TOO_NEAR: f64 = 0.1;

/// The angle inside the body between an edge's two faces at a point of it, in degrees: 90 at a
/// box's edge, 270 in the inner corner of an L, 180 where the two run smoothly into each other
/// or are one face. An outer edge is under 180 and an inner one past it, by as much as the two
/// outward normals turn from or toward each other. `None` where it's within 0.1° of nothing
/// or of a whole turn, which the faces' directions can't tell apart.
///
/// The angle is turned from one face's way in to the other's, through the body. Its sine is
/// what the second's way in has against the first's outward normal, and its cosine what the two
/// ways in share. Each is also what the other face gives, so both are added: the answer is the
/// same whichever face comes first. Both signs are changed and a half turn added, so that it
/// runs from nothing to a whole turn.
pub fn inside_angle(edge: &EdgeSides) -> Option<f64> {
    let [a, b] = &edge.sides;
    let less_sine = dot(a.normal, b.into) + dot(b.normal, a.into);
    let less_cosine = dot(a.normal, b.normal) - dot(a.into, b.into);
    let angle = 180.0 + libm::atan2(less_sine, less_cosine).to_degrees();
    (TOO_NEAR..=360.0 - TOO_NEAR)
        .contains(&angle)
        .then_some(angle)
}

/// Why the kernel refused to give an edge's sides, if `error` is its refusal to: what a
/// warning acts on, where the error's own words are for a reader.
pub fn sides_trouble(error: &Error) -> Option<SidesTrouble> {
    match error.worker_failure() {
        Some(("EdgeSides", failure)) => match failure.refusal {
            Refusal::EdgeSidesRefused { trouble, .. } => Some(trouble),
            _ => None,
        },
        _ => None,
    }
}
