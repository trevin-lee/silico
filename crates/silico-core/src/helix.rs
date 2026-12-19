//! What a helix's rebuild refuses of its profile and its axis before any kernel step
//! (docs/ports/helix.md, section 7.2), from its sketch as solved, and what it sends the
//! kernel: the axis in the sketch's plane, the pitch, and the turns worked out from the
//! document's integers.
//!
//! The kernel refuses the same helices before OCCT sees them, by its own looser bounds
//! (section 7.3): this is where the document's limits are, worded as the helix's.

use silico_protocol::{
    LENGTH_TOLERANCE, MAX_HELIX_PROFILE_EDGES, MAX_HELIX_SIDES, MAX_LENGTH, SketchPlane,
};

use crate::document::{
    Checked, FeatureId, HelixExtent, HelixHand, HelixTurns, Operation, PROBLEMS_LISTED,
};
use crate::profile::{Edge, Profile};
use crate::sketch::SketchSolution;
use crate::{Error, ErrorCode};

/// The steepest helix a document may hold: its pitch at most this many times its profile's
/// radius (section 7.2), lower than the kernel's [`silico_protocol::MAX_HELIX_STEEPNESS`],
/// so the core's centre and OCCT's may differ in their last bits and a helix the core
/// sends is never refused there.
pub const MAX_STEEPNESS: f64 = 100.0;

/// What a helix whose sweep hung suggests (docs/ports/helix.md, section 7.3, *A hang kept*):
/// asking again, and what to change if it hangs again.
pub(crate) const HUNG: &str = "check with fresh (silico check --fresh) to ask the kernel again; if the helix hangs again, give it fewer turns or a smaller pitch";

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
/// its height (`extent`); a helix that moves nothing, and a last part turn that moves its
/// farthest point no more than OCCT's tolerance (`extent`); turns that meet (`extent.pitch`,
/// or `height_turns`' `extent.turns`); a turn short of whole whose end meets its start
/// (`extent.height` for `pitch_height`, `extent.turns` for the turn forms, each the value
/// its suggestion changes); and a pitch too
/// steep for its radius (`extent.pitch`, or `height_turns`' `extent.turns`), the radius
/// measured as the kernel measures it, from the profile's box in model space on `plane`.
/// Each suggestion names only values the gate takes. (Several regions are refused before
/// this, as every sweep's.)
pub fn check(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
    profile: &Profile,
    plane: SketchPlane,
) -> Result<Helix, Error> {
    let _span = tracing::debug_span!("check_helix", feature = feature.as_str()).entered();
    let found = document.feature(feature)?;
    let found_turns = match &found.operation {
        Operation::Helix { extent, hand, .. } | Operation::HelixCut { extent, hand, .. } => {
            extent.turns().map(|turns| (*extent, turns, *hand))
        }
        _ => None,
    };
    let (extent, turns, hand) = match found_turns {
        Some(found) => found,
        None => {
            return Err(Error::new(
                ErrorCode::Internal,
                format!("feature {feature} was checked as a helix with its turns, which it isn't"),
            )
            .with_feature(feature.as_str())
            .with_suggestion(crate::worker::SILICO_BUG));
        }
    };
    let word = found.operation.type_name();
    let axis = crate::sketch_feature::axis_line(document, feature, solution)?;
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
        .map(|edge| crate::sketch_feature::reach(edge, axis.origin, axis.direction))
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

    // The turns, from the document's integers: n whole, and the part of one after them; and
    // the pitch and height, the derived one exact.
    let reversed = extent.reversed();
    let HelixTurns { rest, per_turn, .. } = turns;
    let whole = u32::try_from(turns.whole).unwrap_or(u32::MAX);
    let part = turns.part();
    let (pitch, height) = (turns.pitch.mm(), turns.height.mm());
    let (pitch_text, height_text) = (turns.pitch.text(), turns.height.text());
    let turn_count = u64::from(whole) + u64::from(rest > 0);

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
    let sides = curves * turn_count;
    if sides > MAX_HELIX_SIDES {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature} would make {sides} side faces, its profile's {curves} curves in each of its {turn_count} turns, more than the {MAX_HELIX_SIDES} a helix makes"
            ),
            "make fewer turns, or draw the profile with fewer curves".to_owned(),
        ));
    }

    // Reach: as the profile turns about its axis, no point of it is farther from the axis's
    // foot (the point of the axis nearest the sketch's origin) than it starts, so it reaches
    // at most the foot's distance from the origin and its farthest point's from the foot;
    // and it advances its height along the axis. On an axis through the origin, that's its
    // farthest point from the origin.
    let toward = [-axis.origin[0], -axis.origin[1]];
    let along_axis = toward[0] * axis.direction[0] + toward[1] * axis.direction[1];
    let foot = [
        axis.origin[0] + along_axis * axis.direction[0],
        axis.origin[1] + along_axis * axis.direction[1],
    ];
    let turning_reach = silico_protocol::distance(foot, [0.0, 0.0])
        + edges
            .iter()
            .map(|edge| farthest_from(edge, foot))
            .fold(0.0, f64::max);
    if turning_reach + height > MAX_LENGTH {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature}'s profile reaches up to {} mm from its sketch's origin as it turns about its axis, and its height is {height_text} mm: together past the {} mm (a kilometre) a model may reach",
                silico_protocol::format_number(turning_reach),
                silico_protocol::format_number(MAX_LENGTH)
            ),
            format!(
                "{}, or move the profile and its axis nearer the origin",
                advance_less(extent)
            ),
        ));
    }

    // A helix that moves nothing, and a last part of a turn that moves its farthest point
    // no more than OCCT's 1e-7 (section 7.2): for `pitch_height` each travels at least a
    // nanometre along the axis alone (the height, and its rest H mod P), but the turn forms'
    // nine decimals can say less.
    let farthest = low.abs().max(high.abs());
    let travel =
        |turned: f64| libm::hypot(std::f64::consts::TAU * farthest * turned, pitch * turned);
    let all = f64::from(whole) + part;
    // The turns as the file gives them: the turn forms' proportion, or H/P.
    let (all_text, part_text) = match extent {
        HelixExtent::PitchTurns { turns: t, .. } | HelixExtent::HeightTurns { turns: t, .. } => (
            t.to_string(),
            crate::document::Proportion::from_billionths(rest).to_string(),
        ),
        HelixExtent::PitchHeight { .. } => (
            silico_protocol::format_number(all),
            silico_protocol::format_number(part),
        ),
    };
    if travel(all) <= tolerance {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature} moves nothing: its farthest point travels {} mm in its {} turns, within OCCT's {} mm",
                silico_protocol::format_number(travel(all)),
                all_text,
                silico_protocol::format_number(tolerance)
            ),
            format!(
                "{}, or move the profile farther from the axis",
                advance_more(extent)
            ),
        ));
    }
    if rest > 0 && travel(part) <= tolerance {
        return Err(refused(
            "extent",
            format!(
                "{word} {feature}'s last part turn, {} of a turn, moves its farthest point {} mm, within OCCT's {} mm, a sliver OCCT builds wrong",
                part_text,
                silico_protocol::format_number(travel(part)),
                silico_protocol::format_number(tolerance)
            ),
            "make the turns whole, or their last part larger".to_owned(),
        ));
    }

    // Turns that meet: a whole turn or more, with a pitch no more than the profile's extent
    // along the axis (and OCCT's tolerance).
    let along = [axis.direction[1], -axis.direction[0]];
    let (bottom, top) = profile
        .regions
        .iter()
        .flat_map(|region| &region.outer.curves)
        .map(|edge| crate::sketch_feature::reach(edge, axis.origin, along))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(b, t), (l, h)| {
            (b.min(l), t.max(h))
        });
    let tall = top - bottom;

    // The profile's box's centre's distance from the axis, which the steepness check below
    // holds the pitch to, and the turns' offers too: the box the kernel takes (and FreeCAD's
    // getProfileCenterPoint), the profile's, square to the model's axes, on the sketch's
    // plane, its centre taken back into the sketch's plane, where the kernel measures it,
    // along the direction the helix starts in. The steepest pitch a document can hold is
    // its whole nanometres, rounded down.
    let centre = box_centre(&edges, plane);
    let radius = (axis.direction[0] * (centre[1] - axis.origin[1])
        - axis.direction[1] * (centre[0] - axis.origin[0]))
        .abs();
    let steepest_nm = (MAX_STEEPNESS * radius * 1e6).floor();

    if whole >= 1 && pitch <= tall + tolerance {
        let tall_text = nanometres(tall);
        let meets = if pitch < tall - tolerance {
            "overlaps"
        } else {
            "touches"
        };
        // A larger pitch or fewer turns is offered only where one parts them that the gate
        // and the steepness check below both take: its pitch past the profile's extent and
        // the tolerance, and at most a kilometre and 100 times the radius (`most`). Besides
        // that, `pitch_turns`' height, with the profile's reach, stays within a kilometre
        // (the reach check's own sum, which a height within a kilometre alone can still
        // pass); `height_turns`' fewer turns, strictly under the height over that extent, in
        // billionths of a turn, aren't a sliver, and the most of those makes the least pitch;
        // and `pitch_height`'s height stays, so of the pitches past it the gate takes only
        // those that leave no sliver of a part turn there (`takeable_pitch`).
        let clear = tall + tolerance;
        // The pitch, in nanometres, is to be past the extent and the tolerance, and past the
        // extent as the message gives it, to the nanometre: `least` the least a document can
        // say, `most` the most it may be.
        let past_nm = (clear * 1e6).max((tall * 1e6).round());
        let least = past_nm.floor() + 1.0;
        let most = steepest_nm.min(MAX_LENGTH * 1e6);
        let (parameter, larger) = match extent {
            HelixExtent::HeightTurns {
                height: given_height,
                ..
            } => {
                let under = given_height.nm() as f64
                    * crate::document::Proportion::ONE.billionths() as f64
                    / past_nm;
                (
                    "extent.turns",
                    crate::document::takeable_turns(under.ceil() as i128 - 1, false)
                        .filter(|fewer| {
                            given_height.nm() as f64
                                * crate::document::Proportion::ONE.billionths() as f64
                                <= fewer.billionths() as f64 * most
                        })
                        .map(|_| "make the turns fewer, so the pitch is"),
                )
            }
            HelixExtent::PitchTurns { .. } => (
                "extent.pitch",
                (least <= most && turning_reach + least / 1e6 * all <= MAX_LENGTH)
                    .then_some("make the pitch"),
            ),
            HelixExtent::PitchHeight {
                height: given_height,
                ..
            } => (
                "extent.pitch",
                // The largest pitch at most `most` that the gate takes at this height, if
                // it's past the extent.
                crate::document::takeable_pitch(given_height.nm(), most as i64)
                    .filter(|largest| *largest as f64 >= least)
                    .map(|_| "make the pitch"),
            ),
        };
        return Err(refused(
            parameter,
            format!(
                "{word} {feature}'s turns meet: its profile is {tall_text} mm tall along the axis, and its pitch is {pitch_text} mm, so each turn {meets} the next"
            ),
            match larger {
                Some(larger) => format!(
                    "{larger} more than {tall_text} mm, or the profile shorter along the axis"
                ),
                None => "make the profile shorter along the axis".to_owned(),
            },
        ));
    }

    // A turn short of whole whose last part meets its start: no two points of the turn share
    // the start's angle, but within 1e-7 the last of the turn can lie on its start (section
    // 7.2), which OCCT builds as a solid that touches itself and calls valid. The least
    // bound of that gap (`short_turns_gap`), at most 1e-7, is refused. (The farthest point's
    // travel over 1 − f, which section 7.2 first gave, measures the end against the start
    // moved a pitch, and misses a profile taller than its height, whose start is beside its
    // end; and the end face alone misses the turn's side, which passes nearer the start
    // than its end does where the profile is a little shorter than its height.) Past 1e-7
    // and within the built solid's own tolerance, OCCT builds such a solid valid too, and
    // only a boolean check finds it touching itself, as FreeCAD builds it (section 7.2).
    if whole == 0 && rest > 0 {
        let nearest = if low > tolerance { low } else { -high };
        let short_of_whole = (per_turn - rest) as f64 / per_turn as f64;
        if short_turns_gap(nearest, pitch, tall, short_of_whole) <= tolerance {
            let tall_text = nanometres(tall);
            // Where the end starts above the start's top, it's the turn's side, just before
            // the end, that passes the start.
            let meets = if height < tall - tolerance {
                "its end overlaps its start"
            } else if height <= tall + tolerance {
                "its end touches its start"
            } else {
                "its side passes its start just before its end"
            };
            // A smaller height only widens the gap (it starts the end farther back, and
            // leaves less of the turn beside the start), and so does a profile farther out.
            // How far short of a whole turn it is, as its form gives its turns.
            let (parameter, short, less) = match extent {
                HelixExtent::PitchHeight { .. } => (
                    "extent.height",
                    format!(
                        "its height, {height_text} mm, is all but {} mm of a turn of its pitch, {pitch_text} mm",
                        nanometres((per_turn - rest) as f64 / 1e6)
                    ),
                    "make the height smaller",
                ),
                HelixExtent::PitchTurns { turns, .. } | HelixExtent::HeightTurns { turns, .. } => (
                    "extent.turns",
                    format!(
                        "its turns, {turns}, are all but {} of one, at a pitch of {pitch_text} mm",
                        crate::document::Proportion::from_billionths(per_turn - rest)
                    ),
                    "make the turns fewer",
                ),
            };
            return Err(refused(
                parameter,
                format!(
                    "{word} {feature}'s turns meet: {short}, so the last of its turn comes within {} mm of its start, and its profile is {tall_text} mm tall along the axis, so {meets}",
                    silico_protocol::format_number(tolerance)
                ),
                format!(
                    "{less}, or move the profile farther from the axis, so the last of its turn stays clear of its start"
                ),
            ));
        }
    }

    // Steepness: the pitch against the profile's box's centre's distance from the axis
    // (`radius`, worked out above).
    if pitch > MAX_STEEPNESS * radius {
        let steepest = steepest_nm.max(1.0) as i64;
        let (parameter, suggestion) = match extent {
            HelixExtent::HeightTurns {
                height: given_height,
                ..
            } => (
                "extent.turns",
                // The fewest turns that keep the pitch that steep at most: the height over
                // the steepest pitch, in billionths, rounded up to turns the gate takes.
                match crate::document::takeable_turns(
                    (i128::from(given_height.nm())
                        * i128::from(crate::document::Proportion::ONE.billionths())
                        + i128::from(steepest)
                        - 1)
                        / i128::from(steepest),
                    true,
                ) {
                    Some(fewest) => format!(
                        "make the turns at least {fewest}, or move the profile farther from the axis"
                    ),
                    None => "move the profile farther from the axis".to_owned(),
                },
            ),
            HelixExtent::PitchHeight {
                height: given_height,
                ..
            } => (
                "extent.pitch",
                // The largest pitch that steep at most that the gate takes at this height.
                match crate::document::takeable_pitch(given_height.nm(), steepest) {
                    Some(most) => format!(
                        "make the pitch at most {} mm, or move the profile farther from the axis",
                        crate::document::Length::from_nm(most)
                    ),
                    None => format!(
                        "make the height at most {} mm and the pitch at most {} mm, or move the profile farther from the axis",
                        crate::document::Length::from_nm(
                            i64::from(crate::document::MAX_DOCUMENT_HELIX_TURNS) * steepest
                        ),
                        crate::document::Length::from_nm(steepest)
                    ),
                },
            ),
            HelixExtent::PitchTurns { .. } => (
                "extent.pitch",
                format!(
                    "make the pitch at most {} mm, or move the profile farther from the axis",
                    silico_protocol::format_number(steepest_nm / 1e6)
                ),
            ),
        };
        return Err(refused(
            parameter,
            format!(
                "{word} {feature}'s pitch, {pitch_text} mm, is more than {} times its profile's radius, {} mm (its box's centre's distance from the axis): OCCT's sweep of a helix that steep can fail or crash",
                silico_protocol::format_number(MAX_STEEPNESS),
                nanometres(radius)
            ),
            suggestion,
        ));
    }

    Ok(Helix {
        origin: axis.origin,
        direction: axis.direction,
        pitch,
        whole,
        part,
        hand: match hand {
            HelixHand::Right => silico_protocol::Hand::Right,
            HelixHand::Left => silico_protocol::Hand::Left,
        },
        reversed,
    })
}

/// How a helix's form makes it advance less along its axis.
fn advance_less(extent: HelixExtent) -> &'static str {
    match extent {
        HelixExtent::PitchHeight { .. } | HelixExtent::HeightTurns { .. } => {
            "make the height smaller"
        }
        HelixExtent::PitchTurns { .. } => "make the turns fewer, or the pitch smaller",
    }
}

/// How a helix's form makes it turn and advance more.
fn advance_more(extent: HelixExtent) -> &'static str {
    match extent {
        HelixExtent::PitchHeight { .. } => "make the height larger",
        HelixExtent::PitchTurns { .. } | HelixExtent::HeightTurns { .. } => "make the turns more",
    }
}

/// A lower bound of how near the last of a turn short of whole comes to its start face, the
/// profile's nearest point `nearest` from the axis, its extent along it `tall`, at `pitch`,
/// the turn `short_of_whole` short of a whole one (1 − f). The swept body φ before the
/// start, for φ from the end's 2π(1 − f) to half a turn (past it, the body nearer the start
/// is the start's own), is the profile turned φ back and raised P(1 − φ/2π): no nearer the
/// start face than the chord 2 r sin(φ/2) at the nearest point, combined with how far its
/// bottom is above the start's top, P(1 − φ/2π) − tall, where that's positive. The chord is
/// at least its slope from 0 to the last φ taken, times φ (sin x / x falls on [0, π/2]), so
/// the bound is the least distance from the origin of a segment, closed-form. A turn of at
/// most a half (the end at least half a turn back) has no gap to bound: infinity.
fn short_turns_gap(nearest: f64, pitch: f64, tall: f64, short_of_whole: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    let chord = |angle: f64| 2.0 * nearest * libm::sin(angle / 2.0);
    // The end's angle back from the start.
    let end = TAU * short_of_whole;
    // A turn of at most a half: every part of the body is at most half a turn from the
    // start, joined to it through the body, so nothing passes it.
    if end >= PI {
        return f64::INFINITY;
    }
    // Where the body's bottom passes the start's top: past it, the two overlap in height,
    // and only the chord parts them.
    let level = TAU * (1.0 - tall / pitch);
    if level <= end {
        return chord(end);
    }
    // The rise a radian, and the last angle taken (end is under both π and level, so under
    // last).
    let rise = pitch / TAU;
    let last = level.min(PI);
    let slope = chord(last) / last;
    let nearest_angle = (rise * rise * level / (slope * slope + rise * rise)).clamp(end, last);
    libm::hypot(slope * nearest_angle, rise * (level - nearest_angle))
}

/// A curve's farthest point from `from`, closed-form: a line's ends; a circle's centre's
/// distance and its radius; an arc's ends, or its circle's farthest point where that lies
/// on it (the farthest along the centre's direction, as [`crate::sketch_feature::reach`] finds it:
/// nearer than that on the arc, the farthest is an end).
fn farthest_from(edge: &Edge, from: [f64; 2]) -> f64 {
    let away = |p: [f64; 2]| silico_protocol::distance(p, from);
    match edge.sent {
        silico_protocol::Curve::Line { start, end } => away(start).max(away(end)),
        silico_protocol::Curve::Circle { center, radius } => away(center) + radius,
        silico_protocol::Curve::Arc {
            center, start, end, ..
        } => {
            let ends = away(start).max(away(end));
            let c = away(center);
            if c == 0.0 {
                return ends;
            }
            // A line through `from` whose left is the centre's direction from it.
            let toward = [(center[1] - from[1]) / c, -(center[0] - from[0]) / c];
            let (_, along) = crate::sketch_feature::reach(edge, from, toward);
            ends.max(along)
        }
    }
}

/// The centre of the box square to the model's axes round the profile's `edges` drawn on
/// `plane`, taken back into the sketch's plane (the sketch's x and y components of its
/// offset from the sketch's origin): along each model axis, each curve's extent is its
/// extent along that axis's shadow in the sketch's plane, closed-form, as
/// [`crate::sketch_feature::reach`] gives it. On an origin plane, that's the box's centre in the
/// sketch's own axes.
fn box_centre(edges: &[&Edge], plane: SketchPlane) -> [f64; 2] {
    let (origin, x, y) = (plane.origin(), plane.x_axis(), plane.y_axis());
    let mut centre = [0.0; 3];
    for (k, middle) in centre.iter_mut().enumerate() {
        // Model axis k in the sketch's coordinates: the gradient of a point's k-th model
        // coordinate across the sketch's plane.
        let shadow = [x[k], y[k]];
        let length = libm::hypot(shadow[0], shadow[1]);
        if length == 0.0 {
            *middle = origin[k];
            continue;
        }
        // The signed distance to the left of a line along (s_y, −s_x) is the distance along s.
        let direction = [shadow[1] / length, -shadow[0] / length];
        let (low, high) = edges
            .iter()
            .map(|edge| crate::sketch_feature::reach(edge, [0.0, 0.0], direction))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), (a, b)| {
                (l.min(a), h.max(b))
            });
        *middle = origin[k] + length * (low + high) / 2.0;
    }
    let offset = silico_protocol::vec3::sub(centre, origin);
    [
        silico_protocol::vec3::dot(offset, x),
        silico_protocol::vec3::dot(offset, y),
    ]
}

/// A length in mm as the document would write it: rounded to whole nanometres, so a
/// message's value or suggestion is one a file can hold.
fn nanometres(mm: f64) -> String {
    silico_protocol::format_number((mm * 1e6).round() / 1e6)
}
