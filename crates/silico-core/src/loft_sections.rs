//! A loft's sections read from their sketches as the rebuild solved them, and every refusal
//! the rebuild makes of them before the kernel (docs/ports/loft.md, section 7): each
//! section's profile, one region of at most one hole, or one point first or last; as many
//! holes in every section; no two consecutive sections on one plane or centred alike; no
//! section its two neighbours double back past (L18); then the matching's own
//! ([`crate::loft::match_sections`]).

use silico_protocol::vec3::{dot, norm, sub};
use silico_protocol::{Curve, SketchPlane};

use crate::document::{ElementId, FeatureId, PROBLEMS_LISTED, Sketch};
use crate::loft::{LoopCurve, Matched, Refused, Section, loop_centre};
use crate::profile::Profile;
use crate::sketch::SketchSolution;
use crate::{Error, ErrorCode};

/// Two sections this close to one plane are on it, and a neighbour this far past a
/// section's plane, at its nearest, lies wholly on one side of it: OCCT's confusion, the
/// matching's merge distance.
const ON_PLANE: f64 = crate::loft::MERGE_DISTANCE;

/// One section as the rebuild has it: its sketch, as drawn and as solved on its plane
/// resolved, and its profile, or why it makes none.
pub struct Input<'a> {
    pub sketch: &'a FeatureId,
    pub drawn: &'a Sketch,
    pub plane: SketchPlane,
    pub solution: &'a SketchSolution,
    pub profile: Result<&'a Profile, &'a crate::profile::Refused>,
}

/// A section as read, for its names: a face's loops' curves as the profile walks them, or a
/// point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Face {
        outer: Vec<ElementId>,
        hole: Vec<ElementId>,
    },
    Point(ElementId),
}

/// The sections read and matched: each as read, and as matched, in order.
#[derive(Debug, Clone)]
pub struct Sections {
    pub read: Vec<Read>,
    pub matched: Vec<Matched>,
}

/// The point that makes `sketch` a point section (decision 5): its one point that isn't
/// construction, where every curve is construction; none for any other sketch.
pub fn point_section(sketch: &Sketch) -> Option<&ElementId> {
    let curves = sketch.lines.iter().map(|l| l.construction);
    let curves = curves
        .chain(sketch.circles.iter().map(|c| c.construction))
        .chain(sketch.arcs.iter().map(|a| a.construction));
    if curves.into_iter().any(|construction| !construction) {
        return None;
    }
    let mut points = sketch.points.iter().filter(|p| !p.construction);
    match (points.next(), points.next()) {
        (Some(only), None) => Some(&only.id),
        _ => None,
    }
}

/// `feature`'s (of type `word`, `closed` or not) sections read, judged, and matched, or the
/// first refusal, each naming its section by its place in `sections` (`sections.N`).
pub fn read(
    feature: &FeatureId,
    word: &str,
    closed: bool,
    inputs: &[Input<'_>],
) -> Result<Sections, Error> {
    let n = inputs.len();
    let what = format!("{word} {feature}");
    let refused = |k: usize, message: String, suggestion: &str| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(feature.as_str())
            .with_parameter(format!("sections.{k}"))
            .with_suggestion(suggestion)
    };
    let mut sections = Vec::with_capacity(n);
    let mut read = Vec::with_capacity(n);
    let mut holes: Vec<Option<usize>> = Vec::with_capacity(n);
    for (k, input) in inputs.iter().enumerate() {
        let sketch = input.sketch;
        if let Some(point) = point_section(input.drawn) {
            if closed || (k != 0 && k + 1 != n) {
                let place = if closed {
                    "a closed loft"
                } else {
                    "the middle of a loft"
                };
                return Err(refused(
                    k,
                    format!(
                        "{what}'s section {k}, sketch {sketch}, is one point, {point}, which can't be in {place}: a loft starts or ends at a point, never passes through one"
                    ),
                    "move the point's sketch to the first or last section, or draw a profile in it",
                )
                .with_elements([point.to_string()]));
            }
            let Some(at) = input.solution.point(point) else {
                return Err(Error::new(
                    ErrorCode::Internal,
                    "a loft's point section's point isn't in its sketch's solve",
                )
                .with_suggestion(crate::worker::SILICO_BUG)
                .with_feature(feature.as_str()));
            };
            let placed = input.plane.place(at);
            let within = placed
                .iter()
                .all(|c| c.is_finite() && c.abs() <= silico_protocol::MAX_LENGTH);
            if !within {
                // As `face_plane::beyond_reach` refuses a profile placed past it, in the
                // document's terms, so the kernel's request never refuses a value the
                // document never wrote.
                return Err(refused(
                    k,
                    format!(
                        "{what}'s section {k}, sketch {sketch}, is one point, {point}, placed on its sketch's plane at {placed:?}: past 1e6 mm (a kilometre) of the model's origin, as far as a sketch's points may be"
                    ),
                    "draw the point nearer its plane's origin, or put its sketch on a plane nearer the model's origin",
                )
                .with_elements([point.to_string()]));
            }
            sections.push(Section::Point(placed));
            read.push(Read::Point(point.clone()));
            holes.push(None);
            continue;
        }
        let profile = match input.profile {
            Ok(profile) => profile,
            Err(refusal) => {
                return Err(crate::sketch_feature::unprofiled_as(
                    &format!("{what} lofts sketch {sketch} as section {k}"),
                    feature,
                    &format!("sections.{k}"),
                    &format!("fix sketch {sketch} where the cause says, or loft another sketch"),
                    refusal,
                ));
            }
        };
        let [region] = profile.regions.as_slice() else {
            let curves: Vec<String> = profile
                .regions
                .iter()
                .flat_map(|r| &r.outer.curves)
                .map(|e| e.curve.to_string())
                .collect();
            let total = curves.len() as u64;
            return Err(refused(
                k,
                format!(
                    "{what}'s section {k}, sketch {sketch}, makes {} separate regions, and a loft's section is one region",
                    profile.regions.len()
                ),
                "join the regions into one, or loft each from its own sketch",
            )
            .with_elements(curves.into_iter().take(PROBLEMS_LISTED))
            .with_elements_total(total));
        };
        if region.holes.len() > 1 {
            let curves: Vec<String> = region
                .holes
                .iter()
                .flat_map(|h| &h.curves)
                .map(|e| e.curve.to_string())
                .collect();
            let total = curves.len() as u64;
            return Err(refused(
                k,
                format!(
                    "{what}'s section {k}, sketch {sketch}, has {} holes, and a loft joins at most one hole through its sections",
                    region.holes.len()
                ),
                "loft the outer shape with one hole, and cut the other holes after",
            )
            .with_elements(curves.into_iter().take(PROBLEMS_LISTED))
            .with_elements_total(total));
        }
        let looped = |l: &crate::profile::Loop| -> Vec<LoopCurve> {
            l.curves
                .iter()
                .map(|e| LoopCurve {
                    id: e.curve.clone(),
                    ends: e.ends.clone(),
                    sent: e.sent,
                })
                .collect()
        };
        let outer = looped(&region.outer);
        let hole = region.holes.first().map(looped);
        read.push(Read::Face {
            outer: outer.iter().map(|c| c.id.clone()).collect(),
            hole: hole.iter().flatten().map(|c| c.id.clone()).collect(),
        });
        holes.push(Some(region.holes.len()));
        sections.push(Section::Face {
            plane: input.plane,
            outer,
            hole,
        });
    }
    // Every face section has as many holes as the first.
    let faces: Vec<(usize, usize)> = holes
        .iter()
        .enumerate()
        .filter_map(|(k, h)| h.map(|h| (k, h)))
        .collect();
    if let Some(&(first, count)) = faces.first()
        && let Some(&(k, other)) = faces.iter().find(|(_, h)| *h != count)
    {
        let said = |h: usize| match h {
            0 => "none".to_owned(),
            1 => "1 hole".to_owned(),
            h => format!("{h} holes"),
        };
        return Err(refused(
            k,
            format!(
                "{what}'s sections don't match: {} has {} and {} has {}, and a loft joins each section's holes to the next's",
                inputs[first].sketch,
                said(count),
                inputs[k].sketch,
                said(other)
            ),
            "give every section the same number of holes, or loft the outer shape and cut the hole after",
        ));
    }
    // A profile to start or end at: a loft of points alone has none.
    let Some(&(first, count)) = faces.first() else {
        let named: Vec<String> = inputs.iter().map(|i| i.sketch.to_string()).collect();
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "{what}'s sections, sketches {}, are each one point: a loft starts or ends at a point, but runs from or to a profile",
                named.join(" and ")
            ),
        )
        .with_feature(feature.as_str())
        .with_parameter("sections")
        .with_suggestion("draw a profile in one of its sketches, or loft another sketch"));
    };
    // A point closes the outer loop it's joined to; a hole has nothing to close on (FreeCAD
    // refuses it alike: "Sections need to have the same amount of wires or vertices").
    if count > 0
        && let Some(k) = holes.iter().position(Option::is_none)
    {
        return Err(refused(
            k,
            format!(
                "{what}'s section {k}, sketch {}, is one point, and sketch {} has {}: a point closes the outer loop it's joined to, and a hole has none to close on",
                inputs[k].sketch,
                inputs[first].sketch,
                if count == 1 {
                    "1 hole".to_owned()
                } else {
                    format!("{count} holes")
                }
            ),
            "loft the outer shape to the point and cut the hole after, or loft between profiles",
        ));
    }
    // Each pair of consecutive sections, the last and the first too in a closed loft.
    let pairs: Vec<(usize, usize)> = (1..n)
        .map(|k| (k - 1, k))
        .chain((closed && n > 2).then_some((n - 1, 0)))
        .collect();
    for &(a, b) in &pairs {
        let one_plane = match (&sections[a], &sections[b]) {
            (Section::Face { plane, .. }, other) => {
                let (low, high) = reach(other, *plane);
                low.abs() <= ON_PLANE && high.abs() <= ON_PLANE
            }
            (Section::Point(p), Section::Face { plane, .. }) => {
                dot(sub(*p, plane.origin()), plane.normal()).abs() <= ON_PLANE
            }
            (Section::Point(_), Section::Point(_)) => false,
        };
        if one_plane {
            return Err(refused(
                b,
                format!(
                    "{what}'s sections {a} and {b}, sketches {} and {}, lie on one plane: a loft joins sections across the space between them",
                    inputs[a].sketch, inputs[b].sketch
                ),
                "move one of the sketches onto another plane, or loft between other sections",
            ));
        }
        // The matching judges each section's centre against the one before it; the last
        // against the first of a closed loft is judged here.
        if b == 0
            && norm(sub(centre(&sections[a]), centre(&sections[b]))) <= crate::loft::MERGE_DISTANCE
        {
            return Err(refused(
                b,
                format!(
                    "{what}'s sections {a} and {b}, sketches {} and {}, are centred alike: a closed loft joins its last section to its first, and has no direction between them",
                    inputs[a].sketch, inputs[b].sketch
                ),
                "move one of the sketches, or reorder the sections",
            ));
        }
        // Their holes too, as the matching judges each hole against the one before it
        // (FreeCAD's guard is each wire's loft's, holes' included, TopoShapeExpansion.cpp).
        if b == 0
            && let (Some(first), Some(last)) =
                (hole_centre(&sections[b]), hole_centre(&sections[a]))
            && norm(sub(last, first)) <= crate::loft::MERGE_DISTANCE
        {
            return Err(refused(
                b,
                format!(
                    "{what}'s sections {a} and {b}, sketches {} and {}, have their holes centred alike: a closed loft joins its last section's hole to its first's, and has no direction between them",
                    inputs[a].sketch, inputs[b].sketch
                ),
                "move one of the sketches, or reorder the sections",
            ));
        }
    }
    // No section its two neighbours lie wholly on one side of (the loft doubles back
    // through it, L18).
    for k in 0..n {
        let Section::Face { plane, .. } = &sections[k] else {
            continue;
        };
        let (before, after) = match (k.checked_sub(1), k + 1 < n) {
            (Some(before), true) => (before, k + 1),
            _ if closed && n > 2 => ((k + n - 1) % n, (k + 1) % n),
            _ => continue,
        };
        let (b_low, b_high) = reach(&sections[before], *plane);
        let (a_low, a_high) = reach(&sections[after], *plane);
        let above = b_low > ON_PLANE && a_low > ON_PLANE;
        let below = b_high < -ON_PLANE && a_high < -ON_PLANE;
        if above || below {
            return Err(refused(
                k,
                format!(
                    "{what}'s section {k}, sketch {}, has both its neighbours, sketches {} and {}, on one side of its plane: the loft would double back through it and overlap itself",
                    inputs[k].sketch, inputs[before].sketch, inputs[after].sketch
                ),
                "reorder the sections so the loft runs through them in turn, or move the sketch",
            ));
        }
    }
    let matched = crate::loft::match_sections(&sections).map_err(|why| {
        let error = Error::new(
            ErrorCode::InvalidInput,
            format!("{what}: {}", why.message()),
        )
        .with_feature(feature.as_str());
        match why {
            Refused::Section { section, .. } => error
                .with_parameter(format!("sections.{section}"))
                .with_suggestion(
                    "move or redraw that section's sketch, or loft between other sections",
                ),
            Refused::TooManyEdges { .. } => error.with_parameter("sections").with_suggestion(
                "loft fewer sections, or sections whose vertices fall nearer each other's",
            ),
        }
    })?;
    beyond_reach(&what, feature, inputs, &read, &matched)?;
    Ok(Sections { read, matched })
}

/// The refusal of the first face section that, as the matching cuts and sends it, has a
/// point past [`MAX_LENGTH`](silico_protocol::MAX_LENGTH) on any axis, on its plane or
/// placed in the model (said in its sketch's terms, a flipped section's y turned back): the points the faces request checks (each line's ends, each arc's
/// centre and ends, each circle's centre), so a cut the document never wrote (a circle cut
/// where another section's vertex falls, out past its centre's reach) is refused naming its
/// section and its curve, as `face_plane::beyond_reach` refuses a profile on a face, never
/// by the request's own check.
fn beyond_reach(
    what: &str,
    feature: &FeatureId,
    inputs: &[Input<'_>],
    read: &[Read],
    matched: &[Matched],
) -> Result<(), Error> {
    let within = |c: &f64| c.is_finite() && c.abs() <= silico_protocol::MAX_LENGTH;
    for (k, (matched, read)) in matched.iter().zip(read).enumerate() {
        let (
            Matched::Face {
                regions,
                outer_from,
                hole_from,
                flipped,
                ..
            },
            Read::Face { outer, hole },
        ) = (matched, read)
        else {
            continue;
        };
        for region in &regions.regions {
            let loops = std::iter::once((&region.outer, outer_from, outer))
                .chain(region.holes.iter().map(|h| (h, hole_from, hole)));
            for (curves, from, ids) in loops {
                for (i, curve) in curves.iter().enumerate() {
                    let points: &[[f64; 2]] = match curve {
                        Curve::Line { start, end } => &[*start, *end],
                        Curve::Arc {
                            center, start, end, ..
                        } => &[*center, *start, *end],
                        Curve::Circle { center, .. } => &[*center],
                    };
                    for &point in points {
                        let placed = regions.plane.place(point);
                        if point.iter().all(within) && placed.iter().all(within) {
                            continue;
                        }
                        let curve = from.get(i).and_then(|&f| ids.get(f));
                        // In the sketch's own terms: a flipped section is sent with its y
                        // reversed.
                        let drawn = if *flipped {
                            [point[0], 0.0 - point[1]]
                        } else {
                            point
                        };
                        let named =
                            curve.map_or("a curve".to_owned(), |c| format!("its curve {c}"));
                        let error = Error::new(
                            ErrorCode::InvalidInput,
                            format!(
                                "{what}'s section {k}, sketch {}, would be sent with a point of {named} at {drawn:?} in its sketch, {placed:?} in the model, where the loft cuts it or it ends: past 1e6 mm (a kilometre) of the origin on an axis, as far as a section's points may be",
                                inputs[k].sketch
                            ),
                        )
                        .with_feature(feature.as_str())
                        .with_parameter(format!("sections.{k}"))
                        .with_suggestion(
                            "draw the sketch within a kilometre of its plane's origin and the model's, or loft between other sections",
                        );
                        return Err(match curve {
                            Some(c) => error.with_elements([c.to_string()]),
                            None => error,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// A section's centre, as the matching takes it: its outer loop's, or its point.
fn centre(section: &Section) -> [f64; 3] {
    match section {
        Section::Face { plane, outer, .. } => plane.place(loop_centre(outer)),
        Section::Point(p) => *p,
    }
}

/// A section's hole's centre, as the matching takes it, if it has a hole.
fn hole_centre(section: &Section) -> Option<[f64; 3]> {
    match section {
        Section::Face {
            plane,
            hole: Some(hole),
            ..
        } => Some(plane.place(loop_centre(hole))),
        Section::Face { hole: None, .. } | Section::Point(_) => None,
    }
}

/// The least and greatest signed distance of `section`'s points from `plane` (along its
/// normal): its point's, or its outer loop's, which bounds it on its own plane, where the
/// distance is affine.
fn reach(section: &Section, plane: SketchPlane) -> (f64, f64) {
    let (o, n) = (plane.origin(), plane.normal());
    match section {
        Section::Point(p) => {
            let d = dot(sub(*p, o), n);
            (d, d)
        }
        Section::Face {
            plane: own, outer, ..
        } => {
            // The distance at (u, v) on the section's own plane is a + b u + c v.
            let a = dot(sub(own.place([0.0, 0.0]), o), n);
            let b = dot(own.x_axis(), n);
            let c = dot(own.y_axis(), n);
            let at = |[u, v]: [f64; 2]| a + b * u + c * v;
            let tilt = libm::hypot(b, c);
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            let mut take = |d: f64| {
                low = low.min(d);
                high = high.max(d);
            };
            for curve in outer {
                match curve.sent {
                    Curve::Line { start, end } => {
                        take(at(start));
                        take(at(end));
                    }
                    Curve::Circle { center, radius } => {
                        take(at(center) - radius * tilt);
                        take(at(center) + radius * tilt);
                    }
                    Curve::Arc {
                        center,
                        start,
                        end,
                        radius,
                        start_angle,
                        end_angle,
                    } => {
                        take(at(start));
                        take(at(end));
                        // The circle's farthest and nearest points, where the arc holds them:
                        // at `top` plus an even multiple of π the farthest, plus an odd one the
                        // nearest. A sent arc's angles are `arc_from_points`' (its start's in
                        // [−π, π], its end less than a turn on), so they lie in [−π, 3π), and
                        // `top` within π of 0: multiples up to 8π either way reach every angle
                        // an arc can hold, past the protocol's own bound of 4π.
                        let top = libm::atan2(c, b);
                        let (from, to) = if start_angle <= end_angle {
                            (start_angle, end_angle)
                        } else {
                            (end_angle, start_angle)
                        };
                        for half in -8..=8 {
                            let t = top + f64::from(half) * std::f64::consts::PI;
                            if (from..=to).contains(&t) {
                                let sign = if half % 2 == 0 { 1.0 } else { -1.0 };
                                take(at(center) + sign * radius * tilt);
                            }
                        }
                    }
                }
            }
            (low, high)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_protocol::FaceFrame;
    use std::f64::consts::{FRAC_PI_4, PI, SQRT_2};

    fn id(text: &str) -> ElementId {
        ElementId::new(text).unwrap()
    }

    /// A face section on the frame through `origin` along `x` and `y`, its outer loop
    /// `outer`'s curves as sent.
    fn on_frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3], outer: Vec<Curve>) -> Section {
        Section::Face {
            plane: SketchPlane::Face(FaceFrame { origin, x, y }),
            outer: outer
                .into_iter()
                .map(|sent| LoopCurve {
                    id: id("na000001"),
                    ends: None,
                    sent,
                })
                .collect(),
            hole: None,
        }
    }

    fn near(what: &str, (low, high): (f64, f64), (want_low, want_high): (f64, f64)) {
        assert!(
            (low - want_low).abs() <= 1e-12 && (high - want_high).abs() <= 1e-12,
            "{what}: ({low}, {high}) against ({want_low}, {want_high})"
        );
    }

    #[test]
    fn a_sections_reach_from_xy_is_its_lowest_and_highest_z() {
        // Each section on a frame through (0, 0, 10), so its reach from xy (normal +Z, at
        // the origin) is the z of its lowest and highest points.
        // A square of side 10 from its sketch's origin, the frame's x (0.6, 0, 0.8) rising
        // 0.8 for each 1 along it: (u, v) placed at z 10 + 0.8 u, from 10 to 18.
        let line = |a: [f64; 2], b: [f64; 2]| Curve::Line { start: a, end: b };
        let tilted = on_frame(
            [0.0, 0.0, 10.0],
            [0.6, 0.0, 0.8],
            [0.0, 1.0, 0.0],
            vec![
                line([0.0, 0.0], [10.0, 0.0]),
                line([10.0, 0.0], [10.0, 10.0]),
                line([10.0, 10.0], [0.0, 10.0]),
                line([0.0, 10.0], [0.0, 0.0]),
            ],
        );
        near("square", reach(&tilted, SketchPlane::Xy), (10.0, 18.0));
        // A circle r 5 about (10, 0) on that frame: its points (10 + 5 cos θ, 5 sin θ) at
        // z 10 + 0.8 (10 + 5 cos θ), from 14 to 22.
        let circle = on_frame(
            [0.0, 0.0, 10.0],
            [0.6, 0.0, 0.8],
            [0.0, 1.0, 0.0],
            vec![Curve::Circle {
                center: [10.0, 0.0],
                radius: 5.0,
            }],
        );
        near("circle", reach(&circle, SketchPlane::Xy), (14.0, 22.0));
    }

    #[test]
    fn a_reach_is_found_with_an_arc_walked_end_first_and_planes_tilted_both_ways() {
        // An arc walked end first, as a loop sends a clockwise one, its angles swapped: on
        // the upright frame through (0, 0, 10) (z 10 + 5 sin θ), from 4.8 back to π. It
        // holds 3π/2, its circle's lowest, z 5; its ends at z 10 + 5 sin 4.8 (5.019..) and
        // 10 + 5 sin π, 10: (5, 10).
        let walked_back = on_frame(
            [0.0, 0.0, 10.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            vec![Curve::Arc {
                center: [0.0, 0.0],
                start: [5.0 * libm::cos(4.8), 5.0 * libm::sin(4.8)],
                end: [5.0 * libm::cos(PI), 5.0 * libm::sin(PI)],
                radius: 5.0,
                start_angle: 4.8,
                end_angle: PI,
            }],
        );
        near(
            "walked end first",
            reach(&walked_back, SketchPlane::Xy),
            (5.0, 10.0),
        );
        // A circle r 5 about the origin of a frame through (0, 0, 10) along x (0.36, 0.8,
        // 0.48) and y (0.48, −0.6, 0.64): each unit (0.1296 + 0.64 + 0.2304 = 1, 0.2304 +
        // 0.36 + 0.4096 = 1), square to the other (0.1728 − 0.48 + 0.3072 = 0). A point at
        // angle θ at z 10 + 5 (0.48 cos θ + 0.64 sin θ), which ranges over 10 ± 5 · 0.8
        // (√(0.48² + 0.64²) = 0.8): (6, 14).
        let circle = on_frame(
            [0.0, 0.0, 10.0],
            [0.36, 0.8, 0.48],
            [0.48, -0.6, 0.64],
            vec![Curve::Circle {
                center: [0.0, 0.0],
                radius: 5.0,
            }],
        );
        near(
            "tilted both ways",
            reach(&circle, SketchPlane::Xy),
            (6.0, 14.0),
        );
        // An arc r 5 about the origin of a frame through (0, 0, 10) along x +Z and y +Y: a
        // point at angle θ at z 10 + 5 cos θ, its circle's highest at θ = 0, z 15, its lowest
        // at π. From −π/4 to π/4 it holds the highest and not the lowest, its ends at z
        // 10 + 5 cos(π/4) = 10 + 2.5√2: (10 + 2.5√2, 15).
        let rising = on_frame(
            [0.0, 0.0, 10.0],
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0],
            vec![Curve::Arc {
                center: [0.0, 0.0],
                start: [5.0 * libm::cos(-FRAC_PI_4), 5.0 * libm::sin(-FRAC_PI_4)],
                end: [5.0 * libm::cos(FRAC_PI_4), 5.0 * libm::sin(FRAC_PI_4)],
                radius: 5.0,
                start_angle: -FRAC_PI_4,
                end_angle: FRAC_PI_4,
            }],
        );
        near(
            "its x rising",
            reach(&rising, SketchPlane::Xy),
            (10.0 + 2.5 * SQRT_2, 15.0),
        );
    }

    #[test]
    fn an_arcs_reach_takes_its_circles_lowest_point_only_where_the_arc_holds_it() {
        // Arcs r 5 about the origin of the upright frame through (0, 0, 10) (its y +Z): a
        // point at angle θ at z 10 + 5 sin θ, its circle's lowest at θ = 3π/2 (or −π/2),
        // z 5. From π to 4.8, which holds 3π/2 (4.712..) but not π²/2 (4.935..): lowest 5,
        // highest its start (−5, 0), 10. From −π to −π/4, which holds −π/2, the lowest
        // point a turn round from 3π/2: lowest 5, highest its start, 10.
        let arc = |from: f64, to: f64| Curve::Arc {
            center: [0.0, 0.0],
            start: [5.0 * libm::cos(from), 5.0 * libm::sin(from)],
            end: [5.0 * libm::cos(to), 5.0 * libm::sin(to)],
            radius: 5.0,
            start_angle: from,
            end_angle: to,
        };
        for (from, to) in [(PI, 4.8), (-PI, -FRAC_PI_4)] {
            let section = on_frame(
                [0.0, 0.0, 10.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                vec![arc(from, to)],
            );
            near(
                &format!("{from} to {to}"),
                reach(&section, SketchPlane::Xy),
                (5.0, 10.0),
            );
        }
    }

    #[test]
    fn an_arcs_extremes_are_found_whole_and_half_turns_round_from_its_circles_highest() {
        // Arcs r 5 on the upright frame through (0, 0, 10): a point at angle θ at z 10 +
        // 5 sin θ, its circle's highest at π/2 and every turn round (z 15), its lowest half
        // a turn on (z 5). From 0 to π: the highest held at π/2, the lowest nowhere, so
        // (10, 15), its ends at z 10. From 3π to 3π + 1.7: the lowest held at 7π/2 (π/2 and
        // three half turns), the highest nowhere (5π/2 and 9π/2 outside), so (5, 10), its
        // start at z 10 the highest. From −12.5 to −10.5: the highest held at −7π/2 (π/2
        // less two turns), the lowest nowhere (−5π/2 and −9π/2 outside), so its lowest its
        // start, z 10 + 5 sin(−12.5), and 15.
        let arc = |from: f64, to: f64| Curve::Arc {
            center: [0.0, 0.0],
            start: [5.0 * libm::cos(from), 5.0 * libm::sin(from)],
            end: [5.0 * libm::cos(to), 5.0 * libm::sin(to)],
            radius: 5.0,
            start_angle: from,
            end_angle: to,
        };
        for (from, to, reached) in [
            (0.0, PI, (10.0, 15.0)),
            (3.0 * PI, 3.0 * PI + 1.7, (5.0, 10.0)),
            (-12.5, -10.5, (10.0 + 5.0 * libm::sin(-12.5), 15.0)),
        ] {
            let section = on_frame(
                [0.0, 0.0, 10.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                vec![arc(from, to)],
            );
            near(
                &format!("{from} to {to}"),
                reach(&section, SketchPlane::Xy),
                reached,
            );
        }
    }
}
