//! Lines and planes against each other, as the measures read them (docs/ports/measure.md)
//! and as a bolted joint reads its holes' axes, so the two agree: whether two lines are
//! parallel, and how far a point is from one.

use silico_protocol::vec3::{cross, dot, norm, sub};

use crate::document::Angle;

/// The angle between two lines of directions `d1` and `d2`, 0 to 90, rounded to the
/// nanodegree: the one test of whether two lines are parallel, for `angle`,
/// `normal_distance`, `center_distance`, `center_to_element`, and a bolted joint alike.
pub(crate) fn lines_angle(d1: [f64; 3], d2: [f64; 3]) -> Option<Angle> {
    Angle::rounded(libm::atan2(norm(cross(d1, d2)), dot(d1, d2).abs()).to_degrees())
}

/// Whether lines of directions `d1` and `d2` are parallel, by [`lines_angle`]. A pattern's
/// directions have a finer rule of their own, OCCT's 1e-12 radians (`pattern::parallel`).
pub(crate) fn parallel(d1: [f64; 3], d2: [f64; 3]) -> bool {
    lines_angle(d1, d2).is_some_and(|angle| angle.ndeg() == 0)
}

/// The angle between a line of direction `d` and a plane of normal `n`, 0 to 90, rounded to
/// the nanodegree: 0 where the line is parallel to the plane.
pub(crate) fn line_plane_angle(d: [f64; 3], n: [f64; 3]) -> Option<Angle> {
    Angle::rounded(libm::atan2(dot(d, n).abs(), norm(cross(d, n))).to_degrees())
}

/// The perpendicular distance from `p` to the line through `point` along `direction`.
pub(crate) fn point_to_line(p: [f64; 3], point: [f64; 3], direction: [f64; 3]) -> f64 {
    norm(cross(sub(p, point), direction)) / norm(direction)
}
