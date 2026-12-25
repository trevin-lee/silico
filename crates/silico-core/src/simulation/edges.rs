//! The angle inside a body at one of its edges (docs/design/simulation.md, section 8), from
//! the edge's two sides as the kernel gives them ([`KernelRequest::edge_sides`]). Two of the
//! warnings that doubt a stress are judged by it.
//!
//! [`KernelRequest::edge_sides`]: crate::kernel::KernelRequest::edge_sides

use silico_protocol::EdgeSides;
use silico_protocol::vec3::dot;

/// How near nothing or a whole turn an inside angle is too near to tell which, in degrees.
/// Either way the edge's two faces lie on each other there: the body is a blade's edge between
/// them, or all but a slit between them, and only how each curves away says which. It's far
/// past what the kernel's directions are off by, and far under any angle a warning is judged
/// at.
const TOO_NEAR: f64 = 0.01;

/// The angle inside the body between an edge's two faces at a point of it, in degrees: 90 at a
/// box's edge, 270 in the inner corner of an L, 180 where the two run smoothly into each other
/// or are one face. An outer edge is under 180 and an inner one past it, by as much as the two
/// outward normals turn from or toward each other. `None` where it's within 0.01° of nothing
/// or of a whole turn, which the faces' directions can't tell apart.
///
/// The angle is turned from one face's way in to the other's, through the body. Its sine is
/// what the second's way in has against the first's outward normal, and its cosine what the two
/// ways in share. Each is also what the other face gives, so both are added: the answer is the
/// same whichever face comes first.
pub fn inside_angle(edge: &EdgeSides) -> Option<f64> {
    let [a, b] = &edge.sides;
    let sine = -(dot(a.normal, b.into) + dot(b.normal, a.into));
    let cosine = dot(a.into, b.into) - dot(a.normal, b.normal);
    let turned = libm::atan2(sine, cosine).to_degrees();
    let angle = if turned < 0.0 { turned + 360.0 } else { turned };
    (TOO_NEAR..=360.0 - TOO_NEAR)
        .contains(&angle)
        .then_some(angle)
}
