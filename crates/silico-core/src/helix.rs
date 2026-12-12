//! What a helix's rebuild refuses of its profile and its axis before any kernel step
//! (docs/ports/helix.md, section 7.2), from its sketch as solved, and what it sends the
//! kernel: the axis in the sketch's plane, the pitch, and the turns worked out from the
//! document's integers.
//!
//! The kernel refuses the same helices before OCCT sees them, by its own looser bounds
//! (section 7.3): this is where the document's limits are, worded as the helix's.

use std::f64::consts::TAU;

use silico_protocol::{LENGTH_TOLERANCE, MAX_HELIX_PROFILE_EDGES, MAX_HELIX_SIDES, MAX_LENGTH};

use crate::document::{
    Checked, FeatureId, HelixExtent, HelixHand, Length, Operation, PROBLEMS_LISTED,
};
use crate::profile::{Edge, Profile};
use crate::sketch::SketchSolution;
use crate::{Error, ErrorCode};

/// The steepest helix a document may hold: its pitch at most this many times its profile's
/// radius (section 7.2), lower than the kernel's [`silico_protocol::MAX_HELIX_STEEPNESS`],
/// so the core's centre and OCCT's may differ in their last bits and a helix the core
/// sends is never refused there.
pub const MAX_STEEPNESS: f64 = 100.0;

/// What a helix that passes sends the kernel: its axis in the sketch's coordinates, its
/// pitch, its whole turns and the part of one after them, its hand, and its way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Helix {
    pub origin: [f64; 2],
    pub direction: [f64; 2],
    pub pitch: f64,
    pub whole: u32,
    pub part: f64,
    pub hand: silico_protocol::Hand,
    pub reversed: bool,
}

/// Whether helix (or helix cut) `feature` can sweep its sketch's `profile`, solved as
/// `solution`, and what it sends the kernel if it can. Refused as `invalid_input`, naming
/// the feature, in section 7.2's order: an axis of no length (`axis`); a profile that
/// reaches its axis (`axis`, its curves that do); more curves than a helix sweeps
/// (`sketch`); more side faces than it makes (`extent`); a profile past the kilometre with
/// its height (`extent`); a helix that moves nothing, or whose last part of a turn moves
/// nothing (`extent`); turns that meet (`extent.pitch`); and a pitch too steep for its
/// radius (`extent.pitch`). (Several regions are refused before this, as every sweep's.)
pub fn check(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
    profile: &Profile,
) -> Result<Helix, Error> {
    let _span = tracing::debug_span!("check_helix", feature = feature.as_str()).entered();
    let found = document.feature(feature)?;
    let (pitch, height, reversed, hand) = match &found.operation {
        Operation::Helix { extent, hand, .. } | Operation::HelixCut { extent, hand, .. } => {
            let HelixExtent::PitchHeight {
                pitch,
                height,
                reversed,
            } = *extent;
            (pitch, height, reversed, *hand)
        }
        _ => {
            return Err(Error::new(
                ErrorCode::Internal,
                format!("feature {feature} was checked as a helix, which it isn't"),
            )
            .with_feature(feature.as_str())
            .with_suggestion(crate::worker::SILICO_BUG));
        }
    };
    let word = found.operation.type_name();
    let axis = crate::sweep::axis_line(document, feature, solution)?;
    let refused = |parameter: &str, message: String, suggestion: String| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(feature.as_str())
            .with_parameter(parameter)
            .with_suggestion(suggestion)
    };
    let edges: Vec<&Edge> = profile
        .regions
        .iter()
        .flat_map(|region| std::iter::once(&region.outer).chain(&region.holes))
        .flat_map(|l| &l.curves)
        .collect();

    // Off the axis: every curve's reach across it, the profile wholly on one side, more
    // than OCCT's tolerance from it.
    let tolerance = LENGTH_TOLERANCE;
    let reaches: Vec<(f64, f64)> = edges
        .iter()
        .map(|edge| crate::sweep::reach(edge, axis.origin, axis.direction))
        .collect();
    let low = reaches.iter().map(|r| r.0).fold(f64::INFINITY, f64::min);
    let high = reaches
        .iter()
        .map(|r| r.1)
        .fold(f64::NEG_INFINITY, f64::max);
    if !(low > tolerance || high < -tolerance) {
        let reaching: Vec<(&Edge, &str)> = edges
            .iter()
            .zip(&reaches)
            .filter(|(_, (l, h))| *l <= tolerance && *h >= -tolerance)
            .map(|(edge, &(l, h))| {
                let how = if l >= -tolerance && h <= tolerance {
                    "lies on it"
                } else if l < -tolerance && h > tolerance {
                    "crosses it"
                } else {
                    "touches it"
                };
                (*edge, how)
            })
            .collect();
        let (first, how) = reaching
            .first()
            .map_or(("its curves", "reach it"), |(edge, how)| {
                (edge.kind.noun(), *how)
            });
        let id = reaching
            .first()
            .map_or(String::new(), |(edge, _)| format!(" {}", edge.curve));
        return Err(refused(
            "axis",
            format!(
                "{word} {feature}'s profile reaches its axis: {first}{id} {how}, and a helix's profile must lie wholly off its axis, or the solid it sweeps is invalid"
            ),
            "move the profile off the axis, or revolve it instead".to_owned(),
        )
        .with_elements(
            reaching
                .iter()
                .take(PROBLEMS_LISTED)
                .map(|(edge, _)| edge.curve.to_string()),
        )
        .with_elements_total(reaching.len() as u64));
    }

    // The turns, from the document's nanometres: n whole, and the part of one after them.
    let (p, h) = (pitch.nm(), height.nm());
    let (whole, rest) = (h / p, h % p);
    let whole = u32::try_from(whole).unwrap_or(u32::MAX);
    let part = rest as f64 / p as f64;
    let turns = u64::from(whole) + u64::from(rest > 0);

    let curves = edges.len() as u64;
    if curves > u64::from(MAX_HELIX_PROFILE_EDGES) {
        return Err(refused(
            "sketch",
            format!(
                "{word} {feature}'s profile has {curves} curves, more than the {MAX_HELIX_PROFILE_EDGES} a helix sweeps"
            ),
            format!("draw the profile with at most {MAX_HELIX_PROFILE_EDGES} curves"),
        ));
    }
    let sides = curves * turns;
    if sides > MAX_HELIX_SIDES {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature} would make {sides} side faces, its profile's {curves} curves in each of its {turns} turns, more than the {MAX_HELIX_SIDES} a helix makes"
            ),
            "make fewer turns, or draw the profile with fewer curves".to_owned(),
        ));
    }

    // Reach: the profile's farthest point from the sketch's origin, and its height.
    let origin_reach = edges
        .iter()
        .map(|edge| farthest_from_origin(edge))
        .fold(0.0, f64::max);
    if origin_reach + height.mm() > MAX_LENGTH {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature}'s profile reaches {} mm from its sketch's origin, and its height is {height} mm: together past the {} mm (a kilometre) a model may reach",
                silico_protocol::format_number(origin_reach),
                silico_protocol::format_number(MAX_LENGTH)
            ),
            "make the height smaller, or move the profile nearer the origin".to_owned(),
        ));
    }

    // How far the farthest point travels over a number of turns.
    let farthest = (-low).max(high);
    let travel = |turns: f64| {
        let around = TAU * farthest * turns;
        let along = pitch.mm() * turns;
        (around * around + along * along).sqrt()
    };
    let all = f64::from(whole) + part;
    if travel(all) <= tolerance {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature}'s height, {height} mm, moves its profile's farthest point, {} mm from the axis, by at most 1e-7 mm: it would make no solid",
                silico_protocol::format_number(farthest)
            ),
            "make the height larger".to_owned(),
        ));
    }
    if rest > 0 && whole > 0 && travel(part) <= tolerance {
        let at = Length::from_nm(i64::from(whole) * p);
        return Err(refused(
            "extent",
            format!(
                "{word} {feature}'s last part of a turn, {} mm of its height, moves its profile's farthest point {} mm, within OCCT's 1e-7 mm",
                Length::from_nm(rest),
                silico_protocol::format_number(travel(part))
            ),
            format!("make the height {at} mm, a whole number of turns, {whole}"),
        ));
    }

    // Turns that meet: a whole turn or more, or one a sliver short of whole, with a pitch
    // no more than the profile's extent along the axis (and OCCT's tolerance).
    let along = [axis.direction[1], -axis.direction[0]];
    let (bottom, top) = profile
        .regions
        .iter()
        .flat_map(|region| &region.outer.curves)
        .map(|edge| crate::sweep::reach(edge, axis.origin, along))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(b, t), (l, h)| {
            (b.min(l), t.max(h))
        });
    let tall = top - bottom;
    let short_by_a_sliver = whole == 0 && travel(1.0 - part) <= tolerance;
    if (whole >= 1 || short_by_a_sliver) && pitch.mm() <= tall + tolerance {
        let tall_text = silico_protocol::format_number(tall);
        let meets = if pitch.mm() < tall - tolerance {
            "overlaps"
        } else {
            "touches"
        };
        return Err(if short_by_a_sliver {
            refused(
                "extent.pitch",
                format!(
                    "{word} {feature}'s turns meet: its turn ends within 1e-7 mm of where it starts, and its profile is {tall_text} mm tall along the axis against a pitch of {pitch} mm, so its end {meets} its start"
                ),
                format!(
                    "make the pitch more than {tall_text} mm, or the height less, so its end stops short of its start"
                ),
            )
        } else {
            refused(
                "extent.pitch",
                format!(
                    "{word} {feature}'s turns meet: its profile is {tall_text} mm tall along the axis, and its pitch is {pitch} mm, so each turn {meets} the next"
                ),
                format!(
                    "make the pitch more than {tall_text} mm, or the profile shorter along the axis"
                ),
            )
        });
    }

    // Steepness: the pitch against the profile's box's centre's distance from the axis.
    let (mut min, mut max) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for edge in &edges {
        // The signed distance to the left of a line through the origin along −y is x, and
        // along +x is y: each curve's extent along each sketch axis, closed-form.
        for (k, direction) in [[0.0, -1.0], [1.0, 0.0]].into_iter().enumerate() {
            let (l, h) = crate::sweep::reach(edge, [0.0, 0.0], direction);
            min[k] = min[k].min(l);
            max[k] = max[k].max(h);
        }
    }
    let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
    let radius = (axis.direction[0] * (centre[1] - axis.origin[1])
        - axis.direction[1] * (centre[0] - axis.origin[0]))
        .abs();
    if pitch.mm() > MAX_STEEPNESS * radius {
        return Err(refused(
            "extent.pitch",
            format!(
                "{word} {feature}'s pitch, {pitch} mm, is more than {} times its profile's radius, {} mm (its box's centre's distance from the axis): OCCT's sweep of a helix that steep can fail or crash",
                silico_protocol::format_number(MAX_STEEPNESS),
                silico_protocol::format_number(radius)
            ),
            format!(
                "make the pitch at most {} mm, or move the profile farther from the axis",
                silico_protocol::format_number(MAX_STEEPNESS * radius)
            ),
        ));
    }

    Ok(Helix {
        origin: axis.origin,
        direction: axis.direction,
        pitch: pitch.mm(),
        whole,
        part,
        hand: match hand {
            HelixHand::Right => silico_protocol::Hand::Right,
            HelixHand::Left => silico_protocol::Hand::Left,
        },
        reversed,
    })
}

/// A curve's farthest point from the sketch's origin, closed-form: a line's ends; a
/// circle's centre's distance and its radius; an arc's ends, or its circle's farthest
/// point where that lies on it (the farthest along the centre's direction, as
/// [`crate::sweep::reach`] finds it: nearer than that on the arc, the farthest is an end).
fn farthest_from_origin(edge: &Edge) -> f64 {
    let norm = |p: [f64; 2]| (p[0] * p[0] + p[1] * p[1]).sqrt();
    match edge.sent {
        silico_protocol::Curve::Line { start, end } => norm(start).max(norm(end)),
        silico_protocol::Curve::Circle { center, radius } => norm(center) + radius,
        silico_protocol::Curve::Arc {
            center, start, end, ..
        } => {
            let ends = norm(start).max(norm(end));
            let c = norm(center);
            if c == 0.0 {
                return ends;
            }
            // A line through the origin whose left is the centre's direction.
            let toward = [center[1] / c, -center[0] / c];
            let (_, along) = crate::sweep::reach(edge, [0.0, 0.0], toward);
            ends.max(along)
        }
    }
}
