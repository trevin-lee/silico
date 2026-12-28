//! Lines and planes against each other, as the measures read them (docs/ports/measure.md)
//! and as a bolted joint reads its holes' axes, so the two agree: whether two lines are
//! parallel, and how far a point is from one.

use silico_protocol::vec3::{cross, dot, norm, normalize, sub};

use crate::document::{Angle, AxisToken};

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

/// Two directions square to the unit vector `along` and to each other, unit vectors too, the
/// second a quarter turn on from the first about it: always the same two for one `along`.
pub(crate) fn square_to(along: [f64; 3]) -> [[f64; 3]; 2] {
    let x = normalize(cross(along, AxisToken::default_x(along).axis()));
    [x, cross(along, x)]
}

/// How far apart two segments are, each from one end to the other, and where on `b` that is:
/// an end of one against the other, or, where they pass each other, square to both.
pub(crate) fn segments_apart(a: [[f64; 3]; 2], b: [[f64; 3]; 2]) -> (f64, [f64; 3]) {
    let along = |[from, to]: [[f64; 3]; 2], part: f64| {
        [0, 1, 2].map(|i| from[i] + part * (to[i] - from[i]))
    };
    // The nearest place of a segment to a point.
    let nearest = |segment: [[f64; 3]; 2], p: [f64; 3]| {
        let whole = sub(segment[1], segment[0]);
        let part = dot(sub(p, segment[0]), whole) / dot(whole, whole);
        // Of one with no length, its end.
        let part = if part.is_nan() { 0.0 } else { part };
        along(segment, part.clamp(0.0, 1.0))
    };
    let ends_of_a = a.map(|p| (p, nearest(b, p)));
    let ends_of_b = b.map(|p| (nearest(a, p), p));
    let (u, v, w) = (sub(a[1], a[0]), sub(b[1], b[0]), sub(b[0], a[0]));
    let square = cross(u, v);
    let area = dot(square, square);
    // Where the lines they're on pass, as parts of each: none if they're parallel.
    let [on_a, on_b] = [cross(w, v), cross(w, u)].map(|c| dot(c, square) / area);
    let crossing = [on_a, on_b].iter().all(|part| (0.0..=1.0).contains(part));
    let crossing = crossing.then(|| (along(a, on_a), along(b, on_b)));
    let pairs = ends_of_a.into_iter().chain(ends_of_b).chain(crossing);
    let far = |(p, q): ([f64; 3], [f64; 3])| (norm(sub(q, p)), q);
    let apart = pairs.map(far).min_by(|a, b| a.0.total_cmp(&b.0));
    apart.unwrap_or((f64::INFINITY, b[0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segments_are_as_far_apart_as_their_nearest_places() {
        let up = [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0]];
        let is = |b: [[f64; 3]; 2], far: f64, at: [f64; 3]| {
            for a in [up, [up[1], up[0]]] {
                for (b, name) in [(b, "on"), ([b[1], b[0]], "back")] {
                    let (got, place) = segments_apart(a, b);
                    assert!((got - far).abs() < 1e-12, "{a:?} {name} {b:?}: {got}");
                    assert!(
                        norm(sub(place, at)) < 1e-12,
                        "{a:?} {name} {b:?}: {place:?}"
                    );
                }
            }
        };
        // Passing level with its middle, 3 off; and past its end, 5 up it, √(3² + 1²).
        is([[3.0, -7.0, 2.0], [3.0, 9.0, 2.0]], 3.0, [3.0, 0.0, 2.0]);
        is(
            [[3.0, -7.0, 5.0], [3.0, 9.0, 5.0]],
            10.0f64.sqrt(),
            [3.0, 0.0, 5.0],
        );
        // Level with it, but stopping 2 short: √(3² + 2²).
        is(
            [[3.0, 2.0, 2.0], [3.0, 9.0, 2.0]],
            13.0f64.sqrt(),
            [3.0, 2.0, 2.0],
        );
        // Leaning over it: from (4, 0, 0) down to where it's nearest the foot, 4·3/5 off.
        is([[4.0, 0.0, 0.0], [0.0, 0.0, -3.0]], 2.4, [1.44, 0.0, -1.92]);
        // Across it.
        is([[-1.0, 0.0, 1.0], [2.0, 0.0, 1.0]], 0.0, [0.0, 0.0, 1.0]);
        // Parallel, wholly past its end: 1 up from it and 2 off.
        is(
            [[2.0, 0.0, 5.0], [2.0, 0.0, 9.0]],
            5.0f64.sqrt(),
            [2.0, 0.0, 5.0],
        );
        // Of no length.
        is([[2.0, 0.0, 1.0], [2.0, 0.0, 1.0]], 2.0, [2.0, 0.0, 1.0]);
    }
}
