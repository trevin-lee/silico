//! The nearest face of a shape to each of a list of lines, never said to be farther than it is.
//!
//! OCCT works out where a line is nearest a cylinder, a sphere, or a plane along it; and a line
//! that leans on a plane is nearest it at an end of the line or on an edge of the face, unless
//! it goes through it, as a hole's axis does through no face of its plate. On any other surface
//! (a cone or a torus, or one of revolution, of extrusion, offset, or a spline's) OCCT seeks one
//! place with a swarm of particles and refines that; and where that fails it has only the
//! line's ends and the face's edges left, and says the face is farther than it is: beside a
//! drilled hole's point, by up to 2.6 mm (docs/ports/measure.md). A joint would then take a plate
//! for wider than it is. So those faces are measured from points of the line instead, as many
//! as show how near they can come to all of it ([`least_along`]).

use silico_protocol::vec3::{norm, sub};
use silico_protocol::{
    AxisLine, NANOMETRE, NEAREST_WITHIN, Nearest, Refusal, check_lines, nearest_of,
};

use crate::{KernelError, Shape, ffi, met_at, point3};

/// The most points of its lines a request measures from: docs/ports/measure.md has what parts
/// take, and how long.
const MOST_POINTS: u32 = 50_000;

/// The nearest face of `shape` to each of `lines`, in turn, as bounded, of those the line
/// doesn't leave out: the nearest by [`nearest_of`], and where on it, chosen as
/// [`distance`](crate::distance) chooses. From a plane, a cylinder, or a sphere an edge made of
/// the line is measured by OCCT's `BRepExtrema_DistShapeShape`, on one thread; any other face
/// is measured so from points of the line, its distance then up to [`NEAREST_WITHIN`] less than
/// it is and never more. A face whose box is more than a nanometre farther than a face already
/// measured isn't measured: it's nearer by [`NEAREST_WITHIN`] at most, if at all. None for a
/// line that leaves out every face. Refused, naming the line, by [`check_lines`], if OCCT finds
/// no distance to a face it measures, and if how near one comes isn't settled within
/// [`MOST_POINTS`].
pub fn nearest_faces(
    shape: &Shape,
    lines: &[AxisLine],
) -> Result<Vec<Option<Nearest>>, KernelError> {
    let faces = ffi::boxed_faces(shape.get()?)?;
    let boxed = faces
        .as_ref()
        .ok_or_else(|| KernelError::new(Refusal::NoShape))?;
    check_lines(lines, Some(boxed.count())).map_err(KernelError::new)?;
    let others = boxed.others()?;
    let mut measured = 0;
    let mut nearest = Vec::with_capacity(lines.len());
    for (n, line) in lines.iter().enumerate() {
        let near = nearest_face(boxed, &others, line, &mut measured);
        nearest.push(near.map_err(|error| error.at_line(n))?);
    }
    Ok(nearest)
}

/// How far a face is, and where on it that is.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Near {
    far: f64,
    at: [f64; 3],
}

impl Near {
    fn of(met: &ffi::FaceMet) -> Result<Near, KernelError> {
        let met = met_at(met.done, met.value, &met.pairs)?;
        Ok(Near {
            far: met.distance,
            at: met.to,
        })
    }
}

/// [`nearest_faces`]'s answer to one line, `others` being the faces measured from points of it,
/// and `points` how many the request has measured from so far.
fn nearest_face(
    faces: &ffi::BoxedFaces,
    others: &[u32],
    line: &AxisLine,
    points: &mut u32,
) -> Result<Option<Nearest>, KernelError> {
    let (from, to) = (point3(line.from), point3(line.to));
    let mut measured: Vec<(u32, Near)> = Vec::new();
    for met in &faces.near(&from, &to, &line.except, NANOMETRE)? {
        measured.push((met.face, Near::of(met)?));
    }
    let ways = measured.iter().map(|(_, near)| near.far);
    let mut least = ways.fold(f64::INFINITY, f64::min);
    // The nearest box first, so that few are measured.
    let mut boxed: Vec<(f64, u32)> = Vec::new();
    for &face in others.iter().filter(|face| !line.except.contains(face)) {
        boxed.push((faces.at_least(face, &from, &to)?, face));
    }
    boxed.sort_by(|(a, one), (b, other)| a.total_cmp(b).then(one.cmp(other)));
    for (at_least, face) in boxed {
        if is_passed_over(at_least, least) {
            break;
        }
        let near = least_along([line.from, line.to], least, |point| {
            if *points == MOST_POINTS {
                return Err(KernelError::new(Refusal::NearestNotSettled {
                    face,
                    points: MOST_POINTS,
                }));
            }
            *points += 1;
            Near::of(&faces.measured(face, &point3(point))?)
        })?;
        least = least.min(near.far);
        measured.push((face, near));
    }
    let ways = measured.iter().map(|(face, near)| (*face, near.far));
    let Some((nearest, distance)) = nearest_of(ways) else {
        return Ok(None);
    };
    let near = measured.iter().find(|(face, _)| *face == nearest);
    Ok(near.map(|(face, near)| Nearest {
        face: *face,
        distance,
        at: near.at,
    }))
}

/// Whether a face no nearer than `at_least` needn't be measured, another being `least` off:
/// it's neither nearer than that one nor as near to the nanometre.
fn is_passed_over(at_least: f64, least: f64) -> bool {
    at_least > least + NANOMETRE
}

/// How far a face is from the point `along` a line from its start.
#[derive(Debug, Clone, Copy)]
struct Place {
    along: f64,
    far: f64,
}

/// A part of a line, between two places of it.
struct Part {
    start: Place,
    end: Place,
    /// The face is no nearer than this to any point of it, and if this near, `there` along.
    least: f64,
    there: f64,
}

impl Part {
    /// The square of the way from a point `s` along the line to one point of the face is s² and
    /// what goes up or down straight with s. The least of those over the face's points, less
    /// s², is then the least of many straight lines, which between two places is never under
    /// the straight line from its value at one to its value at the other.
    fn between(start: Place, end: Place) -> Part {
        let long = end.along - start.along;
        let [a, b] = [start, end].map(|place| place.far * place.far);
        let rise = (b - a) / long;
        // `u` past the start, the square is no less than this.
        let square = |u: f64| a + rise * u - u * (long - u);
        let u = ((long - rise) / 2.0).clamp(0.0, long);
        Part {
            start,
            end,
            least: square(u).max(0.0).sqrt(),
            there: start.along + u,
        }
    }
}

/// How near a face comes to the line between `ends`, by `ask`, which gives how far it is from a
/// point: the most that's shown to be no farther than it is, within [`NEAREST_WITHIN`] of the
/// nearest found, and where that is. Each place asked of says how near the face can be on
/// either side of it ([`Part::between`]), and they're asked of until that's settled for every
/// part of the line; or, of a face farther than `beat`, another's distance, that it is.
fn least_along(
    ends: [[f64; 3]; 2],
    beat: f64,
    mut ask: impl FnMut([f64; 3]) -> Result<Near, KernelError>,
) -> Result<Near, KernelError> {
    let way = sub(ends[1], ends[0]);
    let long = norm(way);
    let mut best = Near {
        far: f64::INFINITY,
        at: ends[0],
    };
    let mut measure = |along: f64, best: &mut Near| -> Result<Place, KernelError> {
        let near = ask([0, 1, 2].map(|i| ends[0][i] + way[i] * (along / long)))?;
        if near.far < best.far {
            *best = near;
        }
        let far = near.far;
        Ok(Place { along, far })
    };
    let (start, end) = (measure(0.0, &mut best)?, measure(long, &mut best)?);
    let mut at_least = f64::INFINITY;
    let mut parts = vec![Part::between(start, end)];
    while let Some(part) = parts.pop() {
        if part.least >= (best.far - NEAREST_WITHIN).min(beat + NANOMETRE) {
            at_least = at_least.min(part.least);
            continue;
        }
        let (start, end) = (part.start, part.end);
        // Never at its end, where it's measured already: a line of kilometres has squares so
        // large that their last bits can put the place there.
        let inset = (end.along - start.along) / 16.0;
        let along = part.there.min(end.along - inset);
        let place = measure(along, &mut best)?;
        let mut halves = [Part::between(start, place), Part::between(place, end)];
        // The one it may be nearer goes last, to be taken next: so the nearest is soon found.
        halves.sort_by(|a, b| b.least.total_cmp(&a.least));
        parts.extend(halves);
    }
    Ok(Near {
        far: at_least.min(best.far),
        at: best.at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How far a ball of `radius` about `middle` is from a point outside it.
    fn from_ball(middle: [f64; 3], radius: f64) -> impl Fn([f64; 3]) -> Near {
        move |point| {
            let way = sub(point, middle);
            let far = norm(way);
            Near {
                far: far - radius,
                at: [0, 1, 2].map(|i| middle[i] + way[i] * radius / far),
            }
        }
    }

    /// A flat face `far` off the line all along it.
    fn beside(far: f64) -> impl Fn([f64; 3]) -> Near {
        move |point| Near {
            far,
            at: [far, 0.0, point[2]],
        }
    }

    /// What `least_along` says of a face beside a line along z from 0 to `long`, and from how
    /// many points.
    fn settled(long: f64, beat: f64, face: impl Fn([f64; 3]) -> Near) -> (Near, u32) {
        let mut asked = 0;
        let near = least_along([[0.0; 3], [0.0, 0.0, long]], beat, |point| {
            asked += 1;
            assert!(asked < 10_000, "it's never settled");
            Ok(face(point))
        });
        (near.unwrap(), asked)
    }

    /// That `near` is no more than `far`, and a thousandth less at most.
    #[track_caller]
    fn assert_short(near: Near, far: f64) {
        assert!((0.0..=1e-3).contains(&(far - near.far)), "{far}: {near:?}");
    }

    #[test]
    fn a_place_between_a_lines_ends_is_found_and_never_said_to_be_farther() {
        // A ball 30 in radius, its middle 50 off the line and `up` along it: 20 off.
        for up in [0.1, 3.0, 5.0, 7.77, 9.999] {
            let (near, _) = settled(10.0, f64::INFINITY, from_ball([50.0, 0.0, up], 30.0));
            assert_short(near, 20.0);
            // Where it's found is a thousandth farther at most: √(2 × 0.001 × 50) along.
            assert!((near.at[2] - up).abs() < 0.32, "{up}: {near:?}");
        }
        // Past the line's end, its end is nearest: √(50² + 2²) − 30.
        let (near, _) = settled(10.0, f64::INFINITY, from_ball([50.0, 0.0, 12.0], 30.0));
        assert_short(near, 2504f64.sqrt() - 30.0);
    }

    #[test]
    fn of_two_places_the_nearer_is_found_though_it_is_the_smaller() {
        // A ball 30 in radius that's 20 off, 3 up a line 40 long; and one a tenth of a
        // millimetre in radius, 0.002 nearer, 31.4 up.
        let (large, small) = (
            from_ball([50.0, 0.0, 3.0], 30.0),
            from_ball([0.0, 20.098, 31.4], 0.1),
        );
        let (near, _) = settled(40.0, f64::INFINITY, |point| {
            let (a, b) = (large(point), small(point));
            if b.far < a.far { b } else { a }
        });
        assert_short(near, 19.998);
        assert!(near.at[1] > 0.0, "{near:?}");
    }

    #[test]
    fn a_face_as_far_all_along_takes_the_most_points() {
        // A part w long can have a place √(20² − (w/2)²) off, a thousandth less than 20 where w
        // is 0.399 99: 10 in two, again and again, is 32 parts 0.3125 long, and 33 points.
        let (near, points) = settled(10.0, f64::INFINITY, beside(20.0));
        assert!((near.far - (400f64 - 0.156_25 * 0.156_25).sqrt()).abs() < 1e-12);
        // Of places as near, it's at the first it was measured from, the line's start.
        assert_eq!((near.at, points), ([20.0, 0.0, 0.0], 33));
        // Nearer, more of them: 0.02 off, w is 0.012 49, and 1,024 parts are 0.009 77.
        let (near, points) = settled(10.0, f64::INFINITY, beside(0.02));
        assert_short(near, 0.02);
        assert_eq!(points, 1025);
        // One the line meets is settled at once.
        assert_eq!(settled(10.0, f64::INFINITY, beside(0.0)).1, 2);
    }

    #[test]
    fn a_face_another_is_nearer_than_is_measured_from_few_points() {
        let ball = from_ball([50.0, 0.0, 5.0], 30.0);
        // Another is 19 off, so how near this one is doesn't matter.
        let (near, points) = settled(10.0, 19.0, &ball);
        assert!(near.far > 19.0 && points < 6, "{near:?} {points}");
        // Where it does, by 0.01, it's found.
        assert_short(settled(10.0, 20.01, &ball).0, 20.0);
    }

    #[test]
    fn a_face_that_may_be_as_near_as_another_is_measured_till_it_is_shown_not_to_be() {
        // A flat face √425 = 20.6155 off, and another 20 off. From the two ends of a line 10
        // long the first may be √(425 − 5²) = 20 off midway: as near as the other, so if it's
        // the first by number it would be named. From midway too, it's √(425 − 2.5²) at least.
        let (near, points) = settled(10.0, 20.0, beside(425f64.sqrt()));
        assert!((near.far - 418.75f64.sqrt()).abs() < 1e-12, "{near:?}");
        assert_eq!(points, 3);
    }

    #[test]
    fn a_line_of_kilometres_is_settled_beside_a_place_at_its_end() {
        // A place 0.01 off the end of a line 10⁷ long. Its start is as far from that place, and
        // the square of 10⁷ is kept to a 64th, in which 0.01² is lost: so from its two ends the
        // face may meet the line at its end, where measuring again shows nothing more.
        let place = from_ball([0.01, 0.0, 1e7], 0.0);
        let (near, points) = settled(1e7, f64::INFINITY, place);
        assert_short(near, 0.01);
        assert!(points < 10, "{points}");
    }

    #[test]
    fn a_face_is_passed_over_only_once_another_is_a_nanometre_nearer() {
        // Beside one 20 off, a face whose box is no farther than that may be nearer, and one up
        // to a nanometre farther may be as near.
        for at_least in [0.0, 19.999_999_5, 20.0, 20.000_000_5, 20.0 + NANOMETRE] {
            assert!(!is_passed_over(at_least, 20.0), "{at_least}");
        }
        for at_least in [20.000_001_5, 30.0] {
            assert!(is_passed_over(at_least, 20.0), "{at_least}");
        }
        assert!(!is_passed_over(30.0, f64::INFINITY));
    }

    #[test]
    fn a_point_that_cannot_be_measured_from_ends_it() {
        let refusal = Refusal::NearestNotSettled { face: 1, points: 9 };
        let mut left = 9;
        let ended = least_along([[0.0; 3], [0.0, 0.0, 10.0]], f64::INFINITY, |point| {
            left -= 1;
            if left < 0 {
                return Err(KernelError::new(refusal.clone()));
            }
            Ok(beside(20.0)(point))
        });
        assert_eq!(ended.unwrap_err().refusal(), &refusal);
    }
}
