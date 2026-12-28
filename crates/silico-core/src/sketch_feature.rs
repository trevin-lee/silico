//! What a pad, pocket, revolve, or groove's rebuild refuses that the gate can't see
//! (docs/design/m3.6-sketch-features.md, S5 to S7), as pure functions of what the rebuild
//! already has, for recompute to call (M3.6's step iv): from the solved sketch, before the
//! kernel is asked for anything (decision 2), a revolve's or groove's axis of no length (S6),
//! and a pad or revolve of more than one region (decision 3); and from the built result, more
//! than one solid (D2), or a volume that shows the feature changed nothing (S7). And M2's
//! booleans' one-solid rule (D2), which keeps every base one solid. Recompute asks the
//! result's checks of each feature when its outcome is decided, from its solid's stored
//! measures, however the solid was had (made, kept, or read from the cache).
//!
//! And where a pad or pocket sweeps from its sketch's plane ([`prism`]): its prism step's
//! start and vector, and where each of its lengths ends, so the rebuild's step and the app's
//! arrows on the canvas read one rule.

use silico_protocol::{
    EndAtStart, MEASURE_PRECISION, Refusal, boolean_advice, format_number, no_distance,
};

use crate::document::{
    Axis, Checked, Extent, FeatureId, Length, Operation, PROBLEMS_LISTED, SketchFeature,
};
use crate::profile::Profile;
use crate::sketch::SketchSolution;
use crate::{Error, ErrorCode};

/// A revolve's or groove's axis as its sketch solved it: the feature's type word, its
/// sketch, its axis as written, the line's ID if it's a line, and two points along it
/// (`x_axis` the origin and (1, 0), `y_axis` the origin and (0, 1), a line its solved
/// `from` and `to`). Found once, for every check of the axis and the step's axis.
struct SolvedAxis<'a> {
    word: &'static str,
    sketch: &'a FeatureId,
    axis: &'a Axis,
    line: Option<&'a crate::document::ElementId>,
    from: [f64; 2],
    to: [f64; 2],
}

impl SolvedAxis<'_> {
    /// The axis as a message says it: its line by ID, or the sketch's own axis.
    fn said(&self) -> String {
        match self.line {
            Some(line) => format!("line {line}"),
            None => format!("the sketch's {}", self.axis),
        }
    }
}

/// `feature`'s axis, as its sketch solved it ([`SolvedAxis`]).
fn solved_axis<'a>(
    document: &'a Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
) -> Result<SolvedAxis<'a>, Error> {
    let found = document.feature(feature)?;
    let (Some(axis), Some(sketch)) = (found.operation.axis(), found.operation.sketch()) else {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!("feature {feature} isn't a revolve or groove: it has no axis"),
        )
        .with_feature(feature.as_str()));
    };
    let word = match found.operation.made() {
        crate::document::Made::SketchFeature(kind) => kind.word(),
        _ => "revolve",
    };
    let along = |to| SolvedAxis {
        word,
        sketch,
        axis,
        line: None,
        from: [0.0, 0.0],
        to,
    };
    let line_id = match axis {
        Axis::XAxis => return Ok(along([1.0, 0.0])),
        Axis::YAxis => return Ok(along([0.0, 1.0])),
        Axis::Line(line) => line,
    };
    // The gate has checked that the sketch is one, and the axis a line of it.
    let line = document
        .feature(sketch)
        .ok()
        .and_then(|f| match &f.operation {
            Operation::Sketch(drawn) => drawn.lines.iter().find(|l| &l.id == line_id),
            _ => None,
        })
        .ok_or_else(|| {
            unchecked(format!(
                "turns {feature} about {line_id}, which isn't a line of sketch {sketch}"
            ))
        })?;
    let end = |id| {
        solution.point(id).ok_or_else(|| {
            unchecked(format!(
                "solves sketch {sketch} with no point {id}, an end of {feature}'s axis"
            ))
        })
    };
    Ok(SolvedAxis {
        word,
        sketch,
        axis,
        line: Some(line_id),
        from: end(&line.from)?,
        to: end(&line.to)?,
    })
}

/// Whether revolve or groove `feature`'s axis gives a direction to turn about, its sketch
/// solved as `solution`: `x_axis` and `y_axis` always do; a line does unless its solved ends
/// are no distance apart by M3.2's zero-size rule, the solver's own squared length
/// (`dx² + dy²`, exactly 0: [`silico_protocol::no_distance`]), which the gate can't see (a
/// solve can bring two points together). So ends at one place are refused, and so are ends
/// so close their squared distance underflows to 0 (5e-324 apart), where OCCT's direction
/// would throw. Refused as `invalid_input`, naming the feature and its `axis`. Ends whose
/// squared distance isn't 0 pass, however small: whether the profile can be turned about
/// them is the kernel's to say.
pub fn check_axis_length(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
) -> Result<(), Error> {
    let _span = tracing::debug_span!("check_axis_length", feature = feature.as_str()).entered();
    length_of(feature, &solved_axis(document, feature, solution)?).map(|_| ())
}

/// [`check_axis_length`] of an axis found: its unit direction, if it has one.
fn length_of(feature: &FeatureId, axis: &SolvedAxis<'_>) -> Result<[f64; 2], Error> {
    // As the gate and the solver measure a line of no size: -0 and 0 are one place.
    if let Some(line_id) = axis.line
        && no_distance(axis.from, axis.to)
    {
        return Err(Error::new(
            ErrorCode::InvalidInput,
            format!(
                "axis {line_id}, a line of sketch {}, has its ends at one point: it gives no direction to turn about",
                axis.sketch
            ),
        )
        .with_feature(feature.as_str())
        .with_parameter("axis")
        .with_suggestion("give the line some length, or turn about another line"));
    }
    // The ends are apart (dx² + dy² isn't 0) and within reach (a solution's every value is,
    // or it isn't kept), so the length is finite and above 0.
    let (dx, dy) = (axis.to[0] - axis.from[0], axis.to[1] - axis.from[1]);
    let length = (dx * dx + dy * dy).sqrt();
    Ok([dx / length, dy / length])
}

/// Where a revolve's, groove's, or helix's axis lies in its sketch's plane, in the sketch's
/// coordinates: a point on it, its unit direction, and its line's ID, if it's a line.
#[derive(Debug, Clone, PartialEq)]
pub struct AxisLine {
    pub origin: [f64; 2],
    pub direction: [f64; 2],
    pub line: Option<crate::document::ElementId>,
}

/// Where revolve, groove, helix, or helix cut `feature`'s axis lies, its sketch solved as `solution`: `x_axis`
/// from the origin along +x, `y_axis` along +y, a line from its solved `from` towards its
/// `to`, its direction divided by its length. An axis of no length is refused, as
/// [`check_axis_length`] refuses it.
pub fn axis_line(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
) -> Result<AxisLine, Error> {
    let axis = solved_axis(document, feature, solution)?;
    let direction = length_of(feature, &axis)?;
    Ok(AxisLine {
        origin: axis.from,
        direction,
        line: axis.line.cloned(),
    })
}

/// The signed distance of `p` from the line through `origin` along the unit `direction`,
/// positive to the line's left.
fn side(origin: [f64; 2], direction: [f64; 2], p: [f64; 2]) -> f64 {
    direction[0] * (p[1] - origin[1]) - direction[1] * (p[0] - origin[0])
}

/// Whether the direction `angle` from an arc's centre lies on the arc, which runs from the
/// lesser of its angles to the greater, less than a turn.
fn on_arc(start_angle: f64, end_angle: f64, angle: f64) -> bool {
    let (from, to) = (start_angle.min(end_angle), start_angle.max(end_angle));
    from + (angle - from).rem_euclid(std::f64::consts::TAU) <= to
}

/// How far each of a profile's curves reaches either side of the line through `origin`
/// along the unit `direction`: its least and greatest signed distance from it (positive to
/// the line's left), closed-form (design S6): a line's ends; an arc's ends, and its circle's
/// two points farthest from the line where they lie on the arc; a circle's centre ± its
/// radius.
pub(crate) fn reach(
    edge: &crate::profile::Edge,
    origin: [f64; 2],
    direction: [f64; 2],
) -> (f64, f64) {
    let side = |p: [f64; 2]| side(origin, direction, p);
    match edge.sent {
        silico_protocol::Curve::Line { start, end } => {
            let (a, b) = (side(start), side(end));
            (a.min(b), a.max(b))
        }
        silico_protocol::Curve::Circle { center, radius } => {
            let c = side(center);
            (c - radius, c + radius)
        }
        silico_protocol::Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => {
            let (a, b) = (side(start), side(end));
            let (mut low, mut high) = (a.min(b), a.max(b));
            // The line's left normal, and the circle's points along it and against it.
            let normal = [-direction[1], direction[0]];
            let c = side(center);
            if on_arc(start_angle, end_angle, libm::atan2(normal[1], normal[0])) {
                high = high.max(c + radius);
            }
            if on_arc(start_angle, end_angle, libm::atan2(-normal[1], -normal[0])) {
                low = low.min(c - radius);
            }
            (low, high)
        }
    }
}

/// The distances from the line through `origin` along the unit `direction` of a curve's
/// points that could be the nearest of a profile to it: its ends; and its interior point
/// nearest the line, where it has one: where its circle lies off the line, the circle's
/// point toward it, the centre's distance less the radius (a circle's always; an arc's
/// where that point lies on it). A line's points between its ends are no nearer than its
/// nearer end, and an arc whose circle meets the line is nearest it at an end or where it
/// meets it.
fn nearest_distances(
    edge: &crate::profile::Edge,
    origin: [f64; 2],
    direction: [f64; 2],
) -> [Option<f64>; 3] {
    let side = |p: [f64; 2]| side(origin, direction, p);
    // The circle's point toward the line, as an angle, and its distance from the line, if
    // the circle lies off it.
    let toward = |center: [f64; 2], radius: f64| {
        let c = side(center);
        // The line's normal toward it from the centre: against the left normal from the
        // left of it, along it from the right.
        let normal = if c >= 0.0 {
            [direction[1], -direction[0]]
        } else {
            [-direction[1], direction[0]]
        };
        (c.abs() > radius).then(|| (libm::atan2(normal[1], normal[0]), c.abs() - radius))
    };
    match edge.sent {
        silico_protocol::Curve::Line { start, end } => {
            [Some(side(start).abs()), Some(side(end).abs()), None]
        }
        silico_protocol::Curve::Circle { center, radius } => {
            [None, None, toward(center, radius).map(|(_, d)| d)]
        }
        silico_protocol::Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => {
            let inside = toward(center, radius)
                .and_then(|(angle, d)| on_arc(start_angle, end_angle, angle).then_some(d));
            [Some(side(start).abs()), Some(side(end).abs()), inside]
        }
    }
}

/// How a line OCCT would turn into a cylinder lies against the axis it turns about
/// ([`slender_line`]): its length, its length along the axis, and how far apart its ends
/// lie across it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slender {
    pub length: f64,
    pub along: f64,
    pub across: f64,
}

/// The line from `start` to `end`, if OCCT would build its turn about an axis along the
/// unit `direction` as a cylinder that misses it: its length within OCCT's 1e-7 mm of its
/// length along the axis, and its ends more than that apart across it.
///
/// OCCT's `GeomAdaptor_SurfaceOfRevolution::GetType` (7.9.3, lines 358–394), which a
/// revolution's face takes its surface from (`BRepSweep_Rotation`), calls a turned line a
/// cylinder when it's parallel to the axis within 1e-12 rad, or its length is within
/// `Precision::Confusion()` (1e-7) of its length along the axis, as long as its first
/// point is more than 1e-7 off the axis; the cylinder's radius is that point's. A line
/// parallel within 1e-12 rad is within 1e-7 of its length along the axis too, at any
/// length up to a kilometre, so the second rule holds both. A cylinder through one end
/// misses the other by how far apart they lie across the axis: within 1e-7, the cylinder is
/// the line's surface to the tolerance, and is built; past it, the solid is valid and its
/// volume wrong (a frustum 5 to 5.0009 mm about the axis and 5 tall, 392.769772 mm³ by
/// hand, built as 392.72265, as FreeCAD 1.1.3 builds it: docs/ports/sketch-features.md,
/// *A line nearly along the axis*). Which end is first is the kernel's edge's, the line as
/// the profile's walk sends it, not as the sketch draws it; the rule refuses either way
/// (Fable for the maintainer, 2026-12-04; the maintainer's veto open), so a line whose first
/// end lies on the axis, which OCCT would build right, is refused as its mirror image is,
/// and nothing hangs on the walk's direction.
///
/// The rule on the numbers OCCT reads, as far as the core has them: the line's ends as
/// solved, and the axis's direction normalized again as the kernel's `gp_Dir` normalizes the
/// one it's sent (a unit direction worked out in doubles may be a hair short of one: the
/// diagonal's (0.7071067811865475, 0.7071067811865475) is 1 − 1e-16 long, which moves
/// `along` by ulps, enough to pass a line OCCT would take for a cylinder); `along` as OCCT
/// measures it, the projection of the line on the axis. OCCT's own rounding of the edge's
/// ends and of a placed frame can still decide a line within a few ulps of the threshold.
pub fn slender_line(start: [f64; 2], end: [f64; 2], direction: [f64; 2]) -> Option<Slender> {
    let norm = (direction[0] * direction[0] + direction[1] * direction[1]).sqrt();
    let direction = [direction[0] / norm, direction[1] / norm];
    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let length = (dx * dx + dy * dy).sqrt();
    let along = (dx * direction[0] + dy * direction[1]).abs();
    let across = (direction[0] * dy - direction[1] * dx).abs();
    let tolerance = silico_protocol::LENGTH_TOLERANCE;
    (length - along <= tolerance && across > tolerance).then_some(Slender {
        length,
        along,
        across,
    })
}

/// A slender line's measure for a message, to three figures: a gap is the difference of two
/// near-equal lengths, so its figures past the third or so are rounding (a gap of 8.1e-8
/// between lengths near 5 is known to about 1e-15, 1e-8 of it), which [`significant`]'s nine
/// would show.
fn figures(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        format!("{value:.2e}")
    }
}

/// [`check_axis`]'s refusal of every line of `profile` OCCT would build as a cylinder about
/// `axis`, along the unit `direction` ([`slender_line`]): `invalid_input`, naming `feature`
/// and its `axis`, every such line by ID, each once (a line between two regions is in both),
/// the message the first's.
fn check_slender(
    feature: &FeatureId,
    axis: &SolvedAxis<'_>,
    direction: [f64; 2],
    profile: &Profile,
) -> Result<(), Error> {
    let mut slender: std::collections::BTreeMap<String, Slender> =
        std::collections::BTreeMap::new();
    for edge in profile
        .regions
        .iter()
        .flat_map(|region| std::iter::once(&region.outer).chain(&region.holes))
        .flat_map(|l| &l.curves)
    {
        if let silico_protocol::Curve::Line { start, end } = edge.sent
            && let Some(found) = slender_line(start, end, direction)
        {
            slender.entry(edge.curve.to_string()).or_insert(found);
        }
    }
    let Some((line, measures)) = slender.iter().next() else {
        return Ok(());
    };
    let more = match slender.len() - 1 {
        0 => String::new(),
        1 => ", as is 1 more line of it".to_owned(),
        n => format!(", as are {n} more lines of it"),
    };
    // A length is never less than its projection, but rounding on a long line can make it so.
    let gap = (measures.length - measures.along).max(0.0);
    Err(Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{} {feature} turns line {line} of sketch {} about its axis, {}, so nearly along it that OCCT would build its surface as a cylinder, not a cone, and the solid wrong: its ends are {} mm apart across the axis, but its length is only {} mm more than its length along it, within 1e-7 mm{more}",
            axis.word,
            axis.sketch,
            axis.said(),
            figures(measures.across),
            figures(gap)
        ),
    )
    .with_feature(feature.as_str())
    .with_parameter("axis")
    .with_elements(slender.keys().take(PROBLEMS_LISTED).cloned())
    .with_elements_total(slender.len() as u64)
    .with_cause(SLENDER_CAUSE)
    .with_suggestion(if gap <= PARALLEL_GAP * measures.length {
        // Parallel as far as doubles tell (a long line a constraint holds parallel, which a
        // solve leaves a hair off): parallel already, so only a shorter line will do.
        format!(
            "line {line} is parallel to the axis to the solve's precision, but over its length its ends lie {} mm apart across it: shorten it, so they lie within 1e-7 mm",
            figures(measures.across)
        )
    } else {
        format!(
            "make line {line} parallel to the axis, or give it more taper, so its length is more than 1e-7 mm longer than its length along the axis"
        )
    }))
}

/// A slender line's gap, as a share of its length, at or below which it's parallel to its
/// axis as far as doubles can tell: a few rounding errors of the length it's worked from.
const PARALLEL_GAP: f64 = 4.0 * f64::EPSILON;

/// Why OCCT builds a slender line wrong, as a refusal of one says it.
const SLENDER_CAUSE: &str = "OCCT (GeomAdaptor_SurfaceOfRevolution) takes a line turned about an axis for a cylinder when its length is within 1e-7 mm of its length along the axis: a cylinder through one of its ends, which misses the other";

/// Whether revolve or groove `feature` can turn its sketch's `profile` (solved as
/// `solution`) about its axis (design S6): every check of the axis, its length first
/// ([`check_axis_length`]), the axis found once; its line, if it passes, for the step.
///
/// - **the axis mustn't cross any region**: each region's curves lie on one side of the
///   axis's line, a point within OCCT's tolerance (1e-7 mm) of it counting as on it, so a
///   region may touch the axis or run along it, and two regions may lie on opposite sides
///   (FreeCAD checks each face's outer wire alone: `checkLineCrossesFace`, per face). A
///   crossing is refused as `invalid_input`, naming the feature and its `axis`, the
///   elements the sketch's, where it's fixed: the crossing region's curves reaching off
///   the axis, by ID, and the axis, if it's a line;
/// - **no line of the profile may run so nearly along the axis that OCCT would build its
///   surface as a cylinder** ([`slender_line`]): its length within 1e-7 mm of its length
///   along the axis, its ends more than that apart across it, which OCCT builds as a
///   valid solid of the wrong volume. Refused as `invalid_input`, naming the feature and
///   its `axis`, the elements every such line of the profile, by ID;
/// - **the turn's end mustn't be where it started** ([`silico_protocol::end_at_start`], M1's
///   revolve's rule): the profile's farthest point from the axis, over every region, must
///   move more than the tolerance, and, short of a whole turn, its slit must be wider than
///   that where it's narrowest, at its nearest point off the axis over every region and
///   hole ([`silico_protocol::slit_radius`]): 360 degrees less a few
///   nanodegrees leaves ends one place, which OCCT builds as two; refused as
///   `invalid_input`, naming the feature and its `extent.angle`.
pub fn check_axis(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
    profile: &Profile,
) -> Result<AxisLine, Error> {
    let _span = tracing::debug_span!("check_axis", feature = feature.as_str()).entered();
    let axis = solved_axis(document, feature, solution)?;
    let direction = length_of(feature, &axis)?;
    let origin = axis.from;
    let word = axis.word;
    let tolerance = silico_protocol::LENGTH_TOLERANCE;
    let mut farthest = 0.0f64;
    // Every point that could be the profile's nearest to the axis, over every region and
    // hole, with its curve: where its slit is measured, and the curves there.
    let mut near: Vec<(f64, &crate::document::ElementId)> = Vec::new();
    // Each curve's farthest reach, for the curves there when the slit is measured there.
    let mut far: Vec<(f64, &crate::document::ElementId)> = Vec::new();
    for region in &profile.regions {
        let (mut low, mut high) = (0.0f64, 0.0f64);
        let mut off: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for edge in std::iter::once(&region.outer)
            .chain(&region.holes)
            .flat_map(|l| &l.curves)
        {
            let (l, h) = reach(edge, origin, direction);
            low = low.min(l);
            high = high.max(h);
            near.extend(
                nearest_distances(edge, origin, direction)
                    .into_iter()
                    .flatten()
                    .map(|d| (d, &edge.curve)),
            );
            far.push(((-l).max(h), &edge.curve));
            if l < -tolerance || h > tolerance {
                off.insert(edge.curve.to_string());
            }
        }
        farthest = farthest.max(-low).max(high);
        if low < -tolerance && high > tolerance {
            let total = off.len() + usize::from(axis.line.is_some());
            let mut elements: Vec<String> = off.iter().take(PROBLEMS_LISTED).cloned().collect();
            if let Some(line) = axis.line
                && elements.len() < PROBLEMS_LISTED
            {
                elements.push(line.to_string());
            }
            let said = format!("its axis, {},", axis.said());
            return Err(Error::new(
                ErrorCode::InvalidInput,
                format!(
                    "{word} {feature} turns sketch {} about a line that crosses its profile: {said} has the profile's curves on both sides, {} mm on one and {} mm on the other",
                    axis.sketch,
                    format_number(-low),
                    format_number(high)
                ),
            )
            .with_feature(feature.as_str())
            .with_parameter("axis")
            .with_elements(elements)
            .with_elements_total(total as u64)
            .with_suggestion(
                "move the profile to one side of the axis, or turn it about another line; a profile may touch its axis",
            ));
        }
    }
    check_slender(feature, &axis, direction, profile)?;
    let found = document.feature(feature).ok();
    let degrees = match found.and_then(|f| f.operation.extent()) {
        Some(crate::document::Extent::Turn(
            crate::document::TurnExtent::OneSide { angle, .. }
            | crate::document::TurnExtent::Symmetric { angle },
        )) => angle.degrees(),
        _ => return Err(unchecked(format!("has {feature}, which turns by no angle"))),
    };
    let refused = |message: String, suggestion: &str| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(feature.as_str())
            .with_parameter("extent.angle")
            .with_suggestion(suggestion)
    };
    let turned = silico_protocol::radians(degrees);
    let slit_at = silico_protocol::slit_radius(near.iter().map(|&(d, _)| d), farthest);
    match silico_protocol::end_at_start(slit_at.distance(), farthest, turned) {
        Some(EndAtStart::Unmoved) => {
            return Err(refused(
                format!(
                    "{word} {feature}'s angle, {} degrees, moves its profile's farthest point, {} mm from the axis, by at most 1e-7 mm: it would make no solid",
                    format_number(degrees),
                    format_number(farthest)
                ),
                "turn it by a larger angle",
            ));
        }
        Some(EndAtStart::ShortOfWhole { at, slit }) => {
            // The sketch's curves where the slit is measured, by ID: a sweep refusal's
            // elements are its sketch's. Those with a point there that could be nearest; or,
            // where the rule fell back to the farthest point (no point off the axis), those
            // reaching it. `far` names curves only in that fallback: a curve whose farthest
            // point merely lies at `at` beside a measured corner isn't named, since its edges
            // running out from the axis share the axis vertex and are harmless, and its
            // extreme sitting at `at` is a coincidence, not where the rule measured.
            let measured = match slit_at {
                silico_protocol::SlitAt::Nearest(_) => &near,
                silico_protocol::SlitAt::Farthest(_) => &far,
            };
            let there: std::collections::BTreeSet<String> = measured
                .iter()
                .filter(|&&(d, _)| d == at)
                .map(|(_, curve)| curve.to_string())
                .collect();
            return Err(refused(
                format!(
                    "{word} {feature}'s angle, {} degrees, short of a whole turn, leaves a slit of {} mm at its profile's point {} mm from the axis: within 1e-7 mm, its ends would be one place",
                    format_number(degrees),
                    format_number(slit),
                    format_number(at)
                ),
                "turn it by 360 degrees for a whole turn, or by less, so its ends are more than 1e-7 mm apart",
            )
            .with_elements(there.iter().take(PROBLEMS_LISTED).cloned())
            .with_elements_total(there.len() as u64));
        }
        None => {}
    }
    Ok(AxisLine {
        origin,
        direction,
        line: axis.line.cloned(),
    })
}

/// [`check_axis`]'s checks of the profile, once [`check_axis_length`] has passed.
pub fn check_axis_turn(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
    profile: &Profile,
) -> Result<(), Error> {
    check_axis(document, feature, solution, profile).map(|_| ())
}

/// A document or solution the caller should have checked, and didn't: a bug in Silico.
fn unchecked(what: String) -> Error {
    Error::bug(format!(
        "a revolve's axis was checked against a document or solution that {what}"
    ))
}

/// Design S3: pad, pocket, revolve, or groove `feature`, of type `kind`, sweeps `sketch`,
/// which solved but makes no profile (`refused`). The feature's own error, one however many
/// refusals there are, each sweep of the sketch its own, whole: `invalid_input` (or the
/// first listed refusal's code that isn't, a bug, with a bug's advice), naming the feature
/// and its `sketch`; the sketch's elements at fault, every refusal's, by ID (the first
/// hundred, and their total: a sweep refusal's elements are its sketch's); its cause each
/// listed refusal's message, each distinct advice given once, after the first refusal it
/// follows, and how many more. The sketch itself isn't failed, and no error names it: a
/// sketch nothing sweeps may be open.
pub fn unprofiled(
    feature: &FeatureId,
    kind: SketchFeature,
    sketch: &FeatureId,
    refused: &crate::profile::Refused,
) -> Error {
    unprofiled_as(
        &format!("{} {feature} sweeps sketch {sketch}", kind.word()),
        feature,
        "sketch",
        &format!("fix sketch {sketch} where the cause says, or sweep another sketch"),
        refused,
    )
}

/// [`unprofiled`]'s error in `what`'s words (`pad p sweeps sketch s`), its `parameter`
/// and `suggestion` given: a loft's section's too.
pub(crate) fn unprofiled_as(
    what: &str,
    feature: &FeatureId,
    parameter: &str,
    suggestion: &str,
    refused: &crate::profile::Refused,
) -> Error {
    refused_as(
        what,
        "profile",
        feature,
        parameter,
        suggestion,
        refused,
        refused.elements(),
    )
}

/// `refused` as one error, as [`unprofiled_as`] words it, of a sketch that makes no `noun`
/// (`profile`, a sweep's `path`), its `elements` as the caller names them (the first
/// [`crate::document::PROBLEMS_LISTED`] of `refused`'s, `refused`'s total kept).
pub(crate) fn refused_as(
    what: &str,
    noun: &str,
    feature: &FeatureId,
    parameter: &str,
    suggestion: &str,
    refused: &crate::profile::Refused,
    elements: Vec<String>,
) -> Error {
    let listed = refused.errors();
    let code = listed
        .iter()
        .map(Error::code)
        .find(|&code| code != ErrorCode::InvalidInput)
        .unwrap_or(ErrorCode::InvalidInput);
    // Each refusal's message, with its advice the first time that advice is given.
    let mut given: Vec<&str> = Vec::new();
    let mut cause = listed
        .iter()
        .map(|e| match e.suggestion() {
            Some(advice) if !given.contains(&advice) => {
                given.push(advice);
                format!("{} ({advice})", e.message())
            }
            _ => e.message().to_owned(),
        })
        .collect::<Vec<_>>()
        .join("; ");
    let more = refused.total().saturating_sub(listed.len() as u64);
    if more > 0 {
        cause.push_str(&format!("; and {more} more"));
    }
    let count = match refused.total() {
        1 => "1 refusal".to_owned(),
        n => format!("{n} refusals"),
    };
    let suggestion = if code == ErrorCode::Internal {
        crate::worker::SILICO_BUG
    } else {
        suggestion
    };
    Error::new(code, format!("{what}, which makes no {noun} ({count})"))
        .with_feature(feature.as_str())
        .with_parameter(parameter)
        .with_elements(elements)
        .with_elements_total(refused.elements_total())
        .with_cause(cause)
        .with_suggestion(suggestion)
}

/// A solid as a sketch feature's checks see it: its volume, by the precise measure, and how
/// many solids, faces, edges, and vertices it has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measured {
    pub volume: f64,
    pub solids: u32,
    pub faces: u32,
    pub edges: u32,
    pub vertices: u32,
}

/// Decision 3, strict (design S5): a pad or a revolve makes one solid of one region, so a
/// profile of several is refused before any kernel step, with or without a base that would
/// join them. `invalid_input`, naming the feature and its `sketch`, the elements the
/// sketch's, where they're fixed: every region's outer-loop curves in region order (the
/// first hundred, and their total). A pocket or a groove takes every region; a helix cut,
/// as a helix, one (docs/ports/helix.md, 7.2), and a sweep cut, as a sweep, one
/// (docs/ports/sweep.md, §7).
pub fn check_regions(
    feature: &FeatureId,
    kind: SketchFeature,
    sketch: &FeatureId,
    profile: &Profile,
) -> Result<(), Error> {
    let one_region =
        kind.adds() || matches!(kind, SketchFeature::HelixCut | SketchFeature::SweepCut);
    if !one_region || profile.regions.len() <= 1 {
        return Ok(());
    }
    let loops: Vec<Vec<String>> = profile
        .regions
        .iter()
        .map(|region| {
            region
                .outer
                .curves
                .iter()
                .map(|edge| edge.curve.to_string())
                .collect()
        })
        .collect();
    let total: usize = loops.iter().map(Vec::len).sum();
    let listed: Vec<String> = loops
        .iter()
        .flatten()
        .take(PROBLEMS_LISTED)
        .cloned()
        .collect();
    // The listed curves, region by region, as the message says them.
    let mut said: Vec<String> = Vec::new();
    let mut left = PROBLEMS_LISTED;
    for curves in &loops {
        if left == 0 {
            break;
        }
        let shown: Vec<&str> = curves.iter().take(left).map(String::as_str).collect();
        left -= shown.len();
        said.push(shown.join(", "));
    }
    let more = match total.saturating_sub(PROBLEMS_LISTED) {
        0 => String::new(),
        n => format!(", and {n} more curves"),
    };
    let message = format!(
        "sketch {} makes {} separate regions (inside loops {}{more}), and {} {} makes one solid of one region",
        sketch.as_str(),
        loops.len(),
        and_list(&said),
        kind.word(),
        feature.as_str()
    );
    Err(Error::new(ErrorCode::InvalidInput, message)
        .with_feature(feature.as_str())
        .with_parameter("sketch")
        .with_elements(listed)
        .with_elements_total(total as u64)
        .with_suggestion(match kind {
            SketchFeature::Helix | SketchFeature::HelixCut => format!(
                "sweep each region in a {} of its own sketch, or join them into one region",
                kind.word()
            ),
            SketchFeature::Sweep | SketchFeature::SweepCut => format!(
                "sweep each region in a {} of its own sketch along the same path, or join them into one region",
                kind.word().replace('_', " ")
            ),
            _ => format!(
                "{} each region from its own sketch, or join them into one region; a {} takes several",
                kind.word(),
                if kind == SketchFeature::Pad {
                    "pocket"
                } else {
                    "groove"
                }
            ),
        }))
}

/// `a and b`, `a; b; and c`: the loops, each its curves joined by commas.
fn and_list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}; and {last}", rest.join("; ")),
    }
}

/// D2's letter for M2's booleans (Fable's decision, 2026-10-18; design S5): a `fuse`, `cut`,
/// or `common` feature whose result holds more than one solid is refused, `kernel_failed`,
/// naming the feature: two boxes apart fused, a box cut in two, two pieces in common. A
/// solid nothing can address can't be made until bodies exist; the kernel's boolean
/// returns what OCCT builds, and the feature layer refuses it here.
pub fn check_boolean_solids(
    feature: &FeatureId,
    op: silico_protocol::BooleanOp,
    base: &FeatureId,
    tool: &FeatureId,
    solids: u32,
) -> Result<(), Error> {
    use silico_protocol::BooleanOp;
    if solids <= 1 {
        return Ok(());
    }
    let (message, suggestion) = match op {
        // Whether the two touch isn't measured: only how many solids came out.
        BooleanOp::Fuse => (
            format!(
                "fuse {feature} makes {solids} solids of its base {base} and tool {tool}, not one"
            ),
            boolean_advice(Some(
                "if they don't touch, or meet only along an edge or at a point, move them so they overlap or share a face",
            )),
        ),
        BooleanOp::Cut => (
            format!(
                "cut {feature} cuts its base {base} in {}: the result is {solids} solids",
                pieces(solids)
            ),
            "shorten or move the tool so the base stays one piece".to_owned(),
        ),
        BooleanOp::Common => (
            format!(
                "common {feature} makes {solids} solids of base {base} and tool {tool}: they overlap in {} places",
                pieces(solids)
            ),
            "move them so they overlap in one place".to_owned(),
        ),
    };
    Err(Error::new(ErrorCode::KernelFailed, message)
        .with_feature(feature.as_str())
        .with_suggestion(suggestion))
}

/// What a sketch feature's result must be, once its boolean is built (design S5, S7): one
/// solid, and a change to its base's volume. Both `kernel_failed`, naming the feature: the
/// geometry is valid and so is the input, but the feature didn't do what it's for.
///
/// - **One solid** (D2): more than one is refused (a pad that misses its base, a pocket that
///   cuts it in two), and so is none, which the kernel's empty boolean refuses first. A base
///   is always one solid: M2's booleans hold to D2 too ([`check_boolean_solids`]).
/// - **A change**: a pad or revolve is refused when V(result) − V(base) is at most
///   [`MEASURE_PRECISION`] × V(base), and a pocket or groove when V(base) − V(result) is: the
///   change within the precise measure's own precision is no change. By volume alone: a fuse
///   only adds and a cut only removes, so the volume is the witness, and counts aren't (a pad
///   reversed into its base scars its top, 7 faces at the base's volume). The counts are in
///   the message as evidence only. A change above 0 but within the precision (a small
///   feature on a large part, S11) is said as what it is, the change and the limit.
/// - **A volume**: the change needs both volumes to be ones a solid has, finite and above 0
///   (the base's) or at least 0 (the result's); one that isn't (NaN, infinite, or negative,
///   as a broken or inverted shape measures) witnesses nothing, and is refused, as the
///   kernel's boolean refuses a result of no volume (break-it found NaN passing every
///   comparison, and an inverted base making the threshold negative).
pub fn check_result(
    feature: &FeatureId,
    kind: impl Into<Sketched>,
    base: &FeatureId,
    before: &Measured,
    after: &Measured,
) -> Result<(), Error> {
    judged(
        feature.as_str(),
        kind.into(),
        base.as_str(),
        PatternStep::default(),
        before,
        after,
    )
}

/// Whether [`check_result`] passes a result, whatever feature it's for: the verdict is the
/// measures', the same for every feature sharing the step (only the words are each
/// feature's), so the scheduler stops the work only a refused feature's users need by it.
pub fn result_holds(kind: impl Into<Sketched>, before: &Measured, after: &Measured) -> bool {
    judged("", kind.into(), "", PatternStep::default(), before, after).is_ok()
}

/// A feature made of sketches whose result S5 and S7 judge: a pad, pocket, revolve, or
/// groove, or a loft or loft cut (docs/ports/loft.md, section 7), which adds to its base or
/// takes from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sketched {
    SketchFeature(SketchFeature),
    Loft { adds: bool },
}

impl From<SketchFeature> for Sketched {
    fn from(kind: SketchFeature) -> Self {
        Sketched::SketchFeature(kind)
    }
}

impl Changes for Sketched {
    fn word(self) -> &'static str {
        match self {
            Sketched::SketchFeature(kind) => Changes::word(kind),
            Sketched::Loft { adds: true } => "loft",
            Sketched::Loft { adds: false } => "loft_cut",
        }
    }

    fn adds(self) -> bool {
        match self {
            Sketched::SketchFeature(kind) => Changes::adds(kind),
            Sketched::Loft { adds } => adds,
        }
    }

    fn when_lost(self) -> Option<&'static str> {
        match self {
            Sketched::SketchFeature(kind) => kind.when_lost(),
            Sketched::Loft { adds: true } => None,
            Sketched::Loft { adds: false } => {
                Some("if the loft cut takes all of its base, move its sections")
            }
        }
    }

    fn when_parted(self) -> String {
        match self {
            Sketched::SketchFeature(kind) => kind.when_parted(),
            Sketched::Loft { adds: true } => {
                "move the sections so the loft reaches its base, or loft with no base".to_owned()
            }
            Sketched::Loft { adds: false } => {
                "move the sections, so the loft cut leaves its base in one piece".to_owned()
            }
        }
    }

    fn when_too_small(self) -> String {
        match self {
            Sketched::SketchFeature(kind) => kind.when_too_small(),
            Sketched::Loft { adds: true } => {
                "make the loft larger, or make it on a smaller part".to_owned()
            }
            Sketched::Loft { adds: false } => {
                "make the loft cut larger, or make it on a smaller part".to_owned()
            }
        }
    }

    fn when_unchanged(self) -> String {
        match self {
            Sketched::SketchFeature(kind) => kind.when_unchanged(),
            Sketched::Loft { adds: true } => {
                "if the loft lies inside its base, move its sections so it reaches out of it"
                    .to_owned()
            }
            Sketched::Loft { adds: false } => {
                "if the loft cut misses its base, move its sections onto it".to_owned()
            }
        }
    }
}

/// What an M2 `fuse`, `cut`, or `common` feature's result must be, once
/// [`check_boolean_solids`] has passed it: a change to its base's volume, by S7's rule and
/// in its words, as [`check_result`] judges a sketch feature's (SolidWorks refuses a
/// feature that changes nothing). A fuse adds to its base, and a cut and a common take from
/// it, so a fuse whose tool lies inside its base, a cut whose tool misses it, and a common
/// whose tool holds all of it are refused, `kernel_failed`, naming the feature; and so is
/// one whose tool OCCT took for nothing under the fuzzy value every boolean runs with (a
/// tool under a millionth of the boolean's size, docs/ports/booleans.md).
pub fn check_boolean_change(
    feature: &FeatureId,
    op: silico_protocol::BooleanOp,
    base: &FeatureId,
    before: &Measured,
    after: &Measured,
) -> Result<(), Error> {
    judged(
        feature.as_str(),
        op,
        base.as_str(),
        PatternStep::default(),
        before,
        after,
    )
}

/// Whether [`check_boolean_change`] passes a result, as [`result_holds`] is for a sketch
/// feature's.
pub fn boolean_change_holds(
    op: silico_protocol::BooleanOp,
    before: &Measured,
    after: &Measured,
) -> bool {
    judged("", op, "", PatternStep::default(), before, after).is_ok()
}

/// Why `feature`, a cut (`word`) of `base` by one tool, is refused where its result has
/// changed but no face of it is the tool's (`recompute`'s `left_no_face`): what it took, as
/// measured, and what to do if it should take nothing, or if it should take more.
pub(crate) fn no_face_left(
    feature: &FeatureId,
    word: &str,
    base: &FeatureId,
    before: &Measured,
    after: &Measured,
) -> Error {
    Error::new(
        ErrorCode::KernelFailed,
        format!(
            "{word} {feature} takes {} mm³ from its base {base}, and none of the result's faces is the {word}'s",
            format_number(significant(before.volume - after.volume))
        ),
    )
    .with_feature(feature.as_str())
    .with_suggestion(boolean_advice(Some(&format!(
        "if the {word} should take nothing, remove or suppress it"
    ))))
}

/// What a linear pattern's, polar pattern's, or mirror's step must be, once its result is
/// one solid (docs/design/m6.0-patterns.md, section 4.2): a change to the volume of what it
/// builds on (its base, or the step before), by S7's rule and in its words, as
/// [`check_result`] judges a sketch feature's (decisions 6 and 9): a fuse step adds, a cut
/// step removes. A mirror about its original's own plane of symmetry, or copies all inside
/// the base or all missing it, change nothing, and are refused, `kernel_failed`, naming the
/// feature, and saying which step it is (`step`).
pub fn check_pattern_change(
    feature: &FeatureId,
    kind: crate::document::PatternFeature,
    op: silico_protocol::CopiesOp,
    base: &FeatureId,
    step: PatternStep<'_>,
    before: &Measured,
    after: &Measured,
) -> Result<(), Error> {
    judged(
        feature.as_str(),
        PatternChange { kind, op },
        base.as_str(),
        step,
        before,
        after,
    )
}

/// Which of a pattern's steps a refusal is of, for its words. A pattern makes one step for
/// each original, each built on the one before, so a later step's result is judged against
/// the base with the earlier steps' copies on it: that's no longer the base, and isn't
/// called it. The default is a pattern's only step, or a feature that has no others.
#[derive(Debug, Clone, Copy, Default)]
pub struct PatternStep<'a> {
    /// The original it copies, where the pattern copies several.
    pub copying: Option<&'a FeatureId>,
    /// Whether another step comes before it.
    pub later: bool,
}

impl PatternStep<'_> {
    /// Feature `id`, a `word`, and whose copies this step makes: a sentence's subject.
    pub(crate) fn who(self, word: &str, id: &str) -> String {
        match self.copying {
            Some(original) => format!("{word} {id}, copying {original},"),
            None => format!("{word} {id}"),
        }
    }

    /// What this step is built on, for a feature on `base`.
    pub(crate) fn onto(self, base: &str) -> String {
        if self.later {
            format!("the solid it had built on its base {base}")
        } else {
            format!("its base {base}")
        }
    }

    /// What this step is built on again, as the owner of its volume, its faces, and so on.
    pub(crate) fn whose(self) -> &'static str {
        if self.later {
            "that solid's"
        } else {
            "the base's"
        }
    }
}

/// Whether [`check_pattern_change`] passes a step's result, as [`result_holds`] is for a
/// sketch feature's.
pub fn pattern_change_holds(
    kind: crate::document::PatternFeature,
    op: silico_protocol::CopiesOp,
    before: &Measured,
    after: &Measured,
) -> bool {
    let step = PatternStep::default();
    judged("", PatternChange { kind, op }, "", step, before, after).is_ok()
}

/// What a hole's result must be, once its cut is built (docs/ports/hole.md, 7.4): one solid
/// (S5: a hole that cuts its base in two is refused, where FreeCAD keeps a piece or both
/// silently, a deliberate departure) and a change to its base's volume (S7: a hole whose
/// every hole misses its base removes nothing), each `kernel_failed`, naming the feature,
/// by [`check_result`]'s rule and in a hole's words. A hole inside its base, a void, is one
/// solid and changes its volume: built, as FreeCAD builds it.
pub fn check_hole_result(
    feature: &FeatureId,
    base: &FeatureId,
    before: &Measured,
    after: &Measured,
) -> Result<(), Error> {
    judged(
        feature.as_str(),
        HoleChange,
        base.as_str(),
        PatternStep::default(),
        before,
        after,
    )
}

/// Whether [`check_hole_result`] passes a result, as [`result_holds`] is for a sketch
/// feature's.
pub fn hole_result_holds(before: &Measured, after: &Measured) -> bool {
    judged("", HoleChange, "", PatternStep::default(), before, after).is_ok()
}

/// A hole, as S5 and S7 judge its cut.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HoleChange;

impl Changes for HoleChange {
    fn word(self) -> &'static str {
        "hole"
    }

    fn adds(self) -> bool {
        false
    }

    fn when_lost(self) -> Option<&'static str> {
        Some(
            "if the holes take all of the base, move the sketch's points or make the holes smaller",
        )
    }

    fn when_parted(self) -> String {
        "move the sketch's points or make the holes smaller, so the base stays in one piece"
            .to_owned()
    }

    fn when_too_small(self) -> String {
        "make the holes larger, or drill them in a smaller part".to_owned()
    }

    fn when_unchanged(self) -> String {
        "if the holes go away from the base, reverse them; if their points miss it, move them onto it".to_owned()
    }
}

/// A pattern's step, as S7 judges its change.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PatternChange {
    pub kind: crate::document::PatternFeature,
    pub op: silico_protocol::CopiesOp,
}

impl Changes for PatternChange {
    fn word(self) -> &'static str {
        self.kind.word()
    }

    fn adds(self) -> bool {
        self.op == silico_protocol::CopiesOp::Fuse
    }

    fn when_lost(self) -> Option<&'static str> {
        (!self.adds()).then_some("if the copies take all of the base, move or shrink them")
    }

    fn when_parted(self) -> String {
        "move the copies so the result is one piece".to_owned()
    }

    fn when_too_small(self) -> String {
        format!(
            "make what the {} copies larger, or the {} on a smaller part",
            self.word(),
            self.word()
        )
    }

    fn when_unchanged(self) -> String {
        "if every copy lies inside the base or misses it, change the direction, length, count, or plane; a mirror about the original's own plane of symmetry changes nothing".to_owned()
    }
}

/// What changes a base's volume and is judged for it (S7): a sketch feature, or an M2
/// boolean. Its word, whether it adds, and what to try when it changes nothing.
pub(crate) trait Changes: Copy {
    /// The `type` the file writes for it.
    fn word(self) -> &'static str;
    /// Whether it adds to its base (a fuse), rather than taking from it (a cut).
    fn adds(self) -> bool;
    /// What to try first when the result is no solid ([`boolean_advice`]): nothing for what
    /// adds, whose result holds its base unless OCCT loses it.
    fn when_lost(self) -> Option<&'static str>;
    /// What to try when the result is several solids.
    fn when_parted(self) -> String;
    /// What to try when the change is above 0 but within the measure's precision.
    fn when_too_small(self) -> String;
    /// What to try when the result's volume is the base's.
    fn when_unchanged(self) -> String;
}

impl Changes for SketchFeature {
    fn word(self) -> &'static str {
        SketchFeature::word(self)
    }

    fn adds(self) -> bool {
        SketchFeature::adds(self)
    }

    fn when_lost(self) -> Option<&'static str> {
        (!self.adds())
            .then_some("if the cut takes all of its base, move the sketch or shorten the cut")
    }

    fn when_parted(self) -> String {
        let word = self.word();
        if self.adds() {
            format!("move the sketch or lengthen the {word}, or {word} it with no base")
        } else {
            format!("move the sketch or shorten the {word}")
        }
    }

    fn when_too_small(self) -> String {
        format!(
            "make the {} larger, or make it on a smaller part",
            self.word()
        )
    }

    fn when_unchanged(self) -> String {
        let word = self.word();
        if self.adds() {
            format!(
                "if the {word} points into its base, reverse it; if it lies inside it, move its sketch"
            )
        } else {
            format!(
                "if the {word} points away from its base, reverse it; if it misses it, move its sketch"
            )
        }
    }
}

impl Changes for silico_protocol::BooleanOp {
    fn word(self) -> &'static str {
        silico_protocol::BooleanOp::word(self)
    }

    fn adds(self) -> bool {
        self == silico_protocol::BooleanOp::Fuse
    }

    fn when_lost(self) -> Option<&'static str> {
        self.when_empty()
    }

    fn when_parted(self) -> String {
        "move the tool so the result is one piece".to_owned()
    }

    fn when_too_small(self) -> String {
        // A larger tool takes more in a cut, and less in a common.
        let size = match self {
            silico_protocol::BooleanOp::Common => "smaller",
            _ => "larger",
        };
        format!(
            "make the tool {size}, or the {} on a smaller part",
            self.word()
        )
    }

    fn when_unchanged(self) -> String {
        use silico_protocol::BooleanOp;
        match self {
            BooleanOp::Fuse => {
                "if its tool lies inside its base, move it so it reaches out of it, or remove or suppress the fuse"
            }
            BooleanOp::Cut => {
                "if its tool misses its base, move it so they overlap, or remove or suppress the cut"
            }
            BooleanOp::Common => {
                "if its tool holds all of its base, the common is its base: move or shrink the tool, or remove or suppress the common"
            }
        }
        .to_owned()
    }
}

/// A boolean of `id`, a `kind` built on `base_id`, whose result has no solid in it.
fn lost(id: &str, kind: impl Changes, base_id: &str) -> Error {
    let word = kind.word();
    Error::new(
        ErrorCode::KernelFailed,
        format!("{word} {id} leaves nothing of its base {base_id}: the result is no solid"),
    )
    .with_feature(id)
    .with_suggestion(boolean_advice(kind.when_lost()))
}

/// `error`, why the kernel didn't make the boolean of `feature`, a `kind` built on `base`, in
/// that feature's words: one with nothing in it as [`check_result`] words a result of no
/// solid, with the feature's advice; and one that isn't valid, or that OCCT couldn't build,
/// saying so, with the kernel's. Its code and its cause (OCCT's words, where it threw) are
/// the kernel's, and it names no elements, as the kernel's names none. Any other error, as
/// it is.
pub(crate) fn boolean_refused(
    error: &Error,
    feature: &FeatureId,
    kind: impl Changes,
    base: &FeatureId,
) -> Error {
    let Some(failure) = error
        .worker_failure()
        .map(|(_, failure)| failure)
        .filter(|failure| crate::worker::of_a_boolean(&failure.refusal))
    else {
        return error.clone();
    };
    let came_out = match failure.refusal {
        Refusal::BooleanResultEmpty { .. } => {
            return lost(feature.as_str(), kind, base.as_str());
        }
        Refusal::ResultInvalid { .. } => "makes no valid solid",
        _ => "couldn't be built",
    };
    let mut worded = Error::new(
        error.code(),
        format!("{} {feature} {came_out} with its base {base}", kind.word()),
    )
    .with_feature(feature.as_str());
    if let Some(cause) = &failure.cause {
        worded = worded.with_cause(cause.clone());
    }
    match error.suggestion() {
        Some(advice) => worded.with_suggestion(advice),
        None => worded,
    }
}

/// [`check_result`], [`check_boolean_change`], and [`check_pattern_change`], the feature and
/// base by ID. Any of a pattern's steps that leaves nothing leaves nothing of its base, so
/// that's said of the base whichever step it is.
fn judged(
    id: &str,
    kind: impl Changes,
    base_id: &str,
    step: PatternStep<'_>,
    before: &Measured,
    after: &Measured,
) -> Result<(), Error> {
    let word = kind.word();
    let (who, onto, whose) = (step.who(word, id), step.onto(base_id), step.whose());
    let failed = |message: String, suggestion: &str| {
        Err(Error::new(ErrorCode::KernelFailed, message)
            .with_feature(id)
            .with_suggestion(suggestion))
    };
    match after.solids {
        0 => return Err(lost(id, kind, base_id)),
        1 => {}
        n => {
            return if kind.adds() {
                // Whether it touches its base isn't measured: only how many solids came out.
                failed(
                    format!("{who} makes {n} solids with {onto}, not one"),
                    &boolean_advice(Some(&format!(
                        "if it doesn't touch its base, or meets it only along an edge or at a point, {}",
                        kind.when_parted()
                    ))),
                )
            } else {
                failed(
                    format!(
                        "{who} cuts {onto} in {}: the result is {n} solids",
                        pieces(n)
                    ),
                    &kind.when_parted(),
                )
            };
        }
    }
    for (of, volume, least) in [
        (whose, before.volume, f64::MIN_POSITIVE),
        ("the result's", after.volume, 0.0),
    ] {
        if !(volume.is_finite() && volume >= least) {
            return failed(
                format!(
                    "{who} can't be told to change {onto}: {of} volume measured {}, which no solid has",
                    format_number(volume)
                ),
                &format!("a shape that measures so is broken: change the base, or the {word}"),
            );
        }
    }
    let change = if kind.adds() {
        after.volume - before.volume
    } else {
        before.volume - after.volume
    };
    let limit = MEASURE_PRECISION * before.volume;
    if change <= limit {
        let (verb, preposition) = if kind.adds() {
            ("adds", "to")
        } else {
            ("removes", "from")
        };
        let counts = format!(
            "{} faces, {} edges, and {} vertices, against {whose} {}, {}, and {}",
            after.faces, after.edges, after.vertices, before.faces, before.edges, before.vertices
        );
        if change > 0.0 {
            // Something changed, but no more than the volume is measured to: a feature small
            // against its part (S11), or OCCT's thin-wall loss measured a hair off nothing.
            return failed(
                format!(
                    "{who} {verb} nothing {preposition} {onto} that its volume can tell: the {} mm³ it {verb} is no more than the {} mm³ (1e-9 of {whose} volume) the volume is measured to ({counts})",
                    format_number(significant(change)),
                    format_number(significant(limit))
                ),
                &boolean_advice(Some(&format!(
                    "if it really {verb} so little, {}",
                    kind.when_too_small()
                ))),
            );
        }
        // No change, or one the wrong way: a result that measures less than its base for
        // what adds, or more for what takes away, says both volumes.
        let said = if change < 0.0 {
            let than = if after.volume < before.volume {
                "less"
            } else {
                "more"
            };
            format!(
                "the result's volume, {} mm³, is {than} than {whose}, {} mm³",
                format_number(after.volume),
                format_number(before.volume)
            )
        } else {
            format!(
                "the result's volume is {whose}, {} mm³",
                format_number(after.volume)
            )
        };
        // Of the base's size and no more: a result of its volume can still have other faces
        // (a pad reversed into its base splits its top).
        let changed = if kind.adds() { "larger" } else { "smaller" };
        return failed(
            format!("{who} leaves {onto} no {changed}: {said} ({counts})"),
            &boolean_advice(Some(&kind.when_unchanged())),
        );
    }
    Ok(())
}

/// `value` to 9 significant figures, for a message: a measure and its limit, which the
/// precise measure gives to 1e-9 of the base's volume, read without its last bits' noise
/// (1e-9 × 8e15 is 8000000.000000001 in floating point).
fn significant(value: f64) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let scale = libm::pow(10.0, 8.0 - libm::floor(libm::log10(value.abs())));
    if !scale.is_finite() || scale == 0.0 {
        return value;
    }
    let rounded = libm::round(value * scale) / scale;
    if rounded.is_finite() { rounded } else { value }
}

/// How many pieces `n` is, in words where it's short: `two`, `three`, else the number.
fn pieces(n: u32) -> String {
    match n {
        2 => "two".to_owned(),
        3 => "three".to_owned(),
        n => n.to_string(),
    }
}

/// `value`, a zero of either sign as +0: the requests' zeros are all +0 (design S3).
pub(crate) fn plus_zero(value: f64) -> f64 {
    value + 0.0
}

/// Where a pad or pocket sweeps from its sketch's plane, each place from the profile on the
/// plane ([`prism`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Prism {
    /// The way it sweeps, a unit vector for a unit normal: along the sketch's normal for a
    /// pad, against it for a pocket, the other way when the extent is `reversed`.
    pub direction: [f64; 3],
    /// Its prism step's start and vector; none for `through_all`, which sweeps from the
    /// plane through all of its base.
    pub span: Option<Span>,
    /// Each length the extent holds, in the order the file writes them: where it ends.
    pub ends: Vec<LengthEnd>,
}

/// A prism's start, from the profile on the plane, and the vector it sweeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub start: [f64; 3],
    pub vector: [f64; 3],
}

/// Where one of an extent's lengths ends: the end of the sweep the length sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LengthEnd {
    /// The extent's field: `length`, or `length2`.
    pub field: &'static str,
    /// What it holds.
    pub length: Length,
    /// The end, from the profile on the plane.
    pub offset: [f64; 3],
    /// The way the end moves as the length grows: the sweep's direction, or against it for
    /// `length2`.
    pub way: [f64; 3],
    /// How far the length grows for each millimetre its end moves: 1, or 2 for a
    /// `symmetric` extent's, half of which lies each side of the plane.
    pub per_mm: f64,
}

/// The way a pad (`kind` adding) or a pocket sweeps from a plane whose normal is `normal`:
/// along it for a pad, against it for a pocket, and either the other way when `reversed`
/// (docs/design/m3.6-sketch-features.md, *Directions*).
pub fn prism_direction(kind: SketchFeature, reversed: bool, normal: [f64; 3]) -> [f64; 3] {
    let sign = if kind.adds() != reversed { 1.0 } else { -1.0 };
    normal.map(|c| plus_zero(c * sign))
}

/// Where the pad or pocket of `extent` sweeps from its sketch's plane, whose normal is
/// `normal`; none for a revolve's or groove's extent. Each value is from the document's
/// integers, exact or rounded once (design S3): `one_side` starts on the plane; `symmetric`
/// half its length back (halving is exact), its end half its length on; `two_sides`
/// `length2` back, swept their sum, taken in nanometres, `length` ending on the sweep and
/// `length2` against it. `through_all` has no length.
pub fn prism(extent: Extent, normal: [f64; 3]) -> Option<Prism> {
    use crate::document::{PadExtent, PocketExtent};
    let kind = match extent {
        Extent::Pad(_) => SketchFeature::Pad,
        Extent::Pocket(_) => SketchFeature::Pocket,
        Extent::Turn(_) | Extent::Helix(_) => return None,
    };
    let along = |d: [f64; 3], length: f64| d.map(|c| plus_zero(c * length));
    let swept = |direction: [f64; 3], back: f64, length: f64, ends: Vec<LengthEnd>| Prism {
        direction,
        span: Some(Span {
            start: along(direction, -back),
            vector: along(direction, length),
        }),
        ends,
    };
    let end = |field, length: Length, offset: f64, way: [f64; 3], per_mm| LengthEnd {
        field,
        length,
        offset: along(way, offset),
        way,
        per_mm,
    };
    Some(match extent {
        Extent::Pad(PadExtent::OneSide { length, reversed })
        | Extent::Pocket(PocketExtent::OneSide { length, reversed }) => {
            let d = prism_direction(kind, reversed, normal);
            let ends = vec![end("length", length, length.mm(), d, 1.0)];
            swept(d, 0.0, length.mm(), ends)
        }
        Extent::Pad(PadExtent::Symmetric { length })
        | Extent::Pocket(PocketExtent::Symmetric { length }) => {
            let d = prism_direction(kind, false, normal);
            let half = length.mm() / 2.0;
            swept(
                d,
                half,
                length.mm(),
                vec![end("length", length, half, d, 2.0)],
            )
        }
        Extent::Pad(PadExtent::TwoSides { length, length2 })
        | Extent::Pocket(PocketExtent::TwoSides { length, length2 }) => {
            let d = prism_direction(kind, false, normal);
            let total = Length::from_nm(length.nm().saturating_add(length2.nm()));
            let against = d.map(|c| plus_zero(-c));
            let ends = vec![
                end("length", length, length.mm(), d, 1.0),
                end("length2", length2, length2.mm(), against, 1.0),
            ];
            swept(d, length2.mm(), total.mm(), ends)
        }
        Extent::Pocket(PocketExtent::ThroughAll { reversed }) => Prism {
            direction: prism_direction(kind, reversed, normal),
            span: None,
            ends: Vec::new(),
        },
        Extent::Turn(_) | Extent::Helix(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{compared, looked_up};

    /// A document of `n` sketches on xz, `s0000000` on, each followed by its revolve,
    /// `r0000000` on: the square from (1, 0) to (2, 1), turned a whole turn about the
    /// construction line na000000 from (0, 0) to (0, 1).
    fn revolves(n: usize) -> Checked {
        let point = |id: &str, x: u32, y: u32| {
            format!(r#"{{"id": "{id}", "x": {x}, "y": {y}, "construction": false}}"#)
        };
        let line = |id: &str, from: &str, to: &str, construction: bool| {
            format!(
                r#"{{"id": "{id}", "from": "{from}", "to": "{to}", "construction": {construction}}}"#
            )
        };
        let points = [
            point("pa000000", 0, 0),
            point("pb000000", 0, 1),
            point("pc000000", 1, 0),
            point("pd000000", 2, 0),
            point("pe000000", 2, 1),
            point("pf000000", 1, 1),
        ]
        .join(", ");
        let lines = [
            line("na000000", "pa000000", "pb000000", true),
            line("nb000000", "pc000000", "pd000000", false),
            line("nc000000", "pd000000", "pe000000", false),
            line("nd000000", "pe000000", "pf000000", false),
            line("ne000000", "pf000000", "pc000000", false),
        ]
        .join(", ");
        let features: Vec<String> = (0..n)
            .flat_map(|i| {
                [
                    format!(
                        r#"{{"id": "s{i:07}", "type": "sketch", "v": 1, "name": "Profile", "plane": "xz", "points": [{points}], "lines": [{lines}], "circles": [], "arcs": [], "constraints": []}}"#
                    ),
                    format!(
                        r#"{{"id": "r{i:07}", "type": "revolve", "v": 1, "name": "Turned", "sketch": "s{i:07}", "axis": "na000000", "extent": {{"type": "one_side", "angle": 360, "reversed": false}}}}"#
                    ),
                ]
            })
            .collect();
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{}]}}"#,
            features.join(", ")
        );
        Checked::new(crate::document::read(text.as_bytes()).unwrap()).unwrap()
    }

    /// This thread's comparisons of IDs and lookups in indexes made by `run`.
    fn counting<T>(run: impl FnOnce() -> T) -> (T, u64, u64) {
        let (compared_before, looked_up_before) = (compared(), looked_up());
        let made = run();
        (
            made,
            compared() - compared_before,
            looked_up() - looked_up_before,
        )
    }

    #[test]
    fn solving_profiling_and_checking_the_axes_of_n_revolves_compares_n_log_n_ids() {
        // Each of these finds the features it's given by the document's index, once each
        // feature it reads: `sketch::solve` its sketch, `profile::profile` its sketch,
        // `check_axis` its revolve (for the axis), its sketch (for the axis's line), and its
        // revolve again (for its angle), `check_axis_length` the first two. Of N = 1,000
        // features (500 sketches, 500 revolves), a lookup is a binary search of 1,000 IDs:
        // ⌈log₂ 1,000⌉ + 1 = 11 comparisons each, and at least 1. Nothing else they do
        // compares two features' IDs. So for the 500: 500 lookups and at most 5,500
        // comparisons solving, the same profiling, 1,500 and 16,500 checking the axes, and
        // 1,000 and 11,000 checking their lengths. A scan put back in any of them compares
        // far more: `Document::feature` every ID, 1,000 a lookup, 500,000 for the 500; a
        // scan to the sketch or the revolve, its place + 1, 2i + 1 or 2i + 2 for the i-th,
        // about 250,000 for the 500.
        let pairs = 500;
        let document = revolves(pairs);
        let n = document.document().features.len();
        assert_eq!(n, 2 * pairs);
        let each = u64::from(n.next_power_of_two().trailing_zeros()) + 1;
        assert_eq!(each, 11);
        let mut solver = crate::fake::FakeSketches::new();
        let ids = |prefix: char| -> Vec<FeatureId> {
            (0..pairs)
                .map(|i| FeatureId::new(&format!("{prefix}{i:07}")).unwrap())
                .collect()
        };
        let (sketches, turned) = (ids('s'), ids('r'));
        let within = |what: &str, compared: u64, looked_up: u64, lookups: u64| {
            assert!(
                (lookups..=lookups * each).contains(&compared),
                "{what}: {compared} comparisons, not from {lookups} to {}",
                lookups * each
            );
            assert_eq!(looked_up, lookups, "{what}");
        };
        let pairs = pairs as u64;

        let (solutions, compared, looked_up) = counting(|| {
            sketches
                .iter()
                .map(|sketch| crate::sketch::solve(&document, sketch, &mut solver).unwrap())
                .collect::<Vec<_>>()
        });
        within("solving", compared, looked_up, pairs);

        let (profiles, compared, looked_up) = counting(|| {
            sketches
                .iter()
                .zip(&solutions)
                .map(|(sketch, solution)| {
                    crate::profile::profile(&document, sketch, solution).unwrap()
                })
                .collect::<Vec<_>>()
        });
        within("profiling", compared, looked_up, pairs);
        assert!(profiles.iter().all(|p| p.regions.len() == 1));

        let (axes, compared, looked_up) = counting(|| {
            turned
                .iter()
                .zip(solutions.iter().zip(&profiles))
                .map(|(revolve, (solution, profile))| {
                    check_axis(&document, revolve, solution, profile).unwrap()
                })
                .collect::<Vec<_>>()
        });
        within("checking the axes", compared, looked_up, 3 * pairs);
        // About (0, 0), along +y: the line na000000.
        for axis in &axes {
            assert_eq!(axis.origin, [0.0, 0.0]);
            assert_eq!(axis.direction, [0.0, 1.0]);
            assert_eq!(axis.line.as_ref().map(|l| l.as_str()), Some("na000000"));
        }

        let (lengths, compared, looked_up) = counting(|| {
            turned
                .iter()
                .zip(&solutions)
                .map(|(revolve, solution)| check_axis_length(&document, revolve, solution))
                .collect::<Vec<_>>()
        });
        within("checking the axes' lengths", compared, looked_up, 2 * pairs);
        assert!(lengths.iter().all(Result::is_ok));
    }

    /// Whether every zero of `v` is +0, as the requests' are (design S3).
    fn plus_zeros(v: [f64; 3]) -> bool {
        v.iter().all(|c| *c != 0.0 || c.to_bits() == 0)
    }

    #[test]
    fn a_prism_sweeps_each_form_as_worked_by_hand_and_each_length_ends_where_it_does() {
        use crate::document::{Angle, PadExtent, PocketExtent, TurnExtent};
        let mm = |n: i64| Length::from_nm(n * 1_000_000);
        let up = [0.0, 0.0, 1.0];
        let span = |p: &Prism| p.span.unwrap();
        let end = |field, length, offset, way, per_mm| LengthEnd {
            field,
            length,
            offset,
            way,
            per_mm,
        };
        // A pad's one side, 10, on +Z: from the plane up to 10; reversed, down.
        let p = prism(
            Extent::Pad(PadExtent::OneSide {
                length: mm(10),
                reversed: false,
            }),
            up,
        )
        .unwrap();
        assert_eq!(p.direction, [0.0, 0.0, 1.0]);
        assert_eq!(
            span(&p),
            Span {
                start: [0.0, 0.0, 0.0],
                vector: [0.0, 0.0, 10.0]
            }
        );
        assert_eq!(p.ends, [end("length", mm(10), [0.0, 0.0, 10.0], up, 1.0)]);
        let p = prism(
            Extent::Pad(PadExtent::OneSide {
                length: mm(10),
                reversed: true,
            }),
            up,
        )
        .unwrap();
        assert_eq!(span(&p).vector, [0.0, 0.0, -10.0]);
        assert_eq!(p.ends[0].offset, [0.0, 0.0, -10.0]);
        assert_eq!(p.ends[0].way, [0.0, 0.0, -1.0]);
        // A pocket's goes against the normal, the other way reversed.
        let p = prism(
            Extent::Pocket(PocketExtent::OneSide {
                length: mm(5),
                reversed: false,
            }),
            up,
        )
        .unwrap();
        assert_eq!(p.direction, [0.0, 0.0, -1.0]);
        assert_eq!(span(&p).vector, [0.0, 0.0, -5.0]);
        let p = prism(
            Extent::Pocket(PocketExtent::OneSide {
                length: mm(5),
                reversed: true,
            }),
            up,
        )
        .unwrap();
        assert_eq!(p.ends[0].offset, [0.0, 0.0, 5.0]);
        // Symmetric 10 on XZ, whose normal is −Y: from +5 to −5, its end at −5, each
        // millimetre the end moves two of the length.
        let p = prism(
            Extent::Pad(PadExtent::Symmetric { length: mm(10) }),
            [0.0, -1.0, 0.0],
        )
        .unwrap();
        assert_eq!(
            span(&p),
            Span {
                start: [0.0, 5.0, 0.0],
                vector: [0.0, -10.0, 0.0]
            }
        );
        assert_eq!(
            p.ends,
            [end(
                "length",
                mm(10),
                [0.0, -5.0, 0.0],
                [0.0, -1.0, 0.0],
                2.0
            )]
        );
        // A pocket's two sides, 10 and 4, on +Z: from +4 down 14; `length` ends at −10 along
        // the sweep, `length2` at +4 against it.
        let p = prism(
            Extent::Pocket(PocketExtent::TwoSides {
                length: mm(10),
                length2: mm(4),
            }),
            up,
        )
        .unwrap();
        assert_eq!(
            span(&p),
            Span {
                start: [0.0, 0.0, 4.0],
                vector: [0.0, 0.0, -14.0]
            }
        );
        assert_eq!(
            p.ends,
            [
                end("length", mm(10), [0.0, 0.0, -10.0], [0.0, 0.0, -1.0], 1.0),
                end("length2", mm(4), [0.0, 0.0, 4.0], up, 1.0),
            ]
        );
        // Through all: its way alone.
        let p = prism(
            Extent::Pocket(PocketExtent::ThroughAll { reversed: true }),
            up,
        )
        .unwrap();
        assert_eq!(
            p,
            Prism {
                direction: up,
                span: None,
                ends: Vec::new()
            }
        );
        // A turn has no prism.
        let angle = Angle::parse("90").unwrap();
        assert_eq!(
            prism(Extent::Turn(TurnExtent::Symmetric { angle }), up),
            None
        );
    }

    #[test]
    fn each_length_ends_at_its_prisms_start_or_end_and_every_zero_is_plus() {
        use crate::document::{PadExtent, PocketExtent};
        // On a tilted face's normal, whose products round: `length` ends where the prism
        // does, `length2` where it starts, and a symmetric end halfway, each exactly as the
        // prism's own arithmetic places it.
        let n = silico_protocol::vec3::normalize([1.0, -2.0, 3.0]);
        let mm = |text: &str| Length::parse(text).unwrap();
        let (l, l2) = (mm("10.3"), mm("0.7"));
        let forms = [
            Extent::Pad(PadExtent::OneSide {
                length: l,
                reversed: true,
            }),
            Extent::Pocket(PocketExtent::OneSide {
                length: l,
                reversed: false,
            }),
            Extent::Pad(PadExtent::Symmetric { length: l }),
            Extent::Pocket(PocketExtent::Symmetric { length: l }),
            Extent::Pad(PadExtent::TwoSides {
                length: l,
                length2: l2,
            }),
            Extent::Pocket(PocketExtent::TwoSides {
                length: l,
                length2: l2,
            }),
        ];
        for extent in forms {
            let p = prism(extent, n).unwrap();
            let Span { start, vector } = p.span.unwrap();
            for end in &p.ends {
                let (expected, way) = match (end.field, extent.type_name()) {
                    ("length2", _) => (start, p.direction.map(|c| -c)),
                    ("length", "symmetric") => {
                        (p.direction.map(|c| c * (l.mm() / 2.0)), p.direction)
                    }
                    _ => (p.direction.map(|c| c * l.mm()), p.direction),
                };
                assert_eq!(end.offset, expected, "{extent:?} {}", end.field);
                assert_eq!(end.way, way, "{extent:?} {}", end.field);
            }
            // The sweep's far end is `length`'s for one side and two sides (start + vector,
            // to within the one rounding of the sum).
            if extent.type_name() != "symmetric" {
                let far: [f64; 3] = std::array::from_fn(|k| start[k] + vector[k]);
                let at = p.ends[0].offset;
                for k in 0..3 {
                    assert!(
                        (far[k] - at[k]).abs() <= 1e-14,
                        "{extent:?}: {far:?} {at:?}"
                    );
                }
            }
            assert!(plus_zeros(start) && plus_zeros(vector) && plus_zeros(p.direction));
        }
        // On an origin plane, the zeros are +0 whichever way it goes.
        let p = prism(
            Extent::Pocket(PocketExtent::TwoSides {
                length: l,
                length2: l2,
            }),
            [0.0, 0.0, 1.0],
        )
        .unwrap();
        let Span { start, vector } = p.span.unwrap();
        assert!(plus_zeros(start) && plus_zeros(vector) && plus_zeros(p.direction));
        assert!(
            p.ends
                .iter()
                .all(|e| plus_zeros(e.offset) && plus_zeros(e.way))
        );
    }

    #[test]
    fn two_sides_sweep_their_sum_taken_in_nanometres_not_millimetres() {
        // 0.1 + 0.2 in f64 is 0.30000000000000004; 300000 nm is 0.3.
        use crate::document::PadExtent;
        let mm = |t: &str| Length::parse(t).unwrap();
        let p = prism(
            Extent::Pad(PadExtent::TwoSides {
                length: mm("0.1"),
                length2: mm("0.2"),
            }),
            [0.0, 0.0, 1.0],
        )
        .unwrap();
        assert_eq!(
            p.span.unwrap(),
            Span {
                start: [0.0, 0.0, -0.2],
                vector: [0.0, 0.0, 0.3]
            }
        );
    }

    /// How every refused boolean's advice ends (`silico_protocol::boolean_advice`): a
    /// possibility, and what to do either way.
    const LEVEL: &str = "do this, here or earlier in the part. If they should be level, give both the same value, to 6 decimals; if not, set them further apart.";

    /// A refused boolean's whole advice, `first` what fits what came out.
    fn advice(first: &str) -> String {
        format!("{first}. Two nearly level faces can also {LEVEL}")
    }

    #[test]
    fn a_boolean_the_kernel_refused_is_said_as_the_feature_that_asked_for_it() {
        use crate::worker::failure_error;
        use silico_protocol::{BooleanOp, Failure, Role};
        let (p, b) = (
            FeatureId::new("p0000001").unwrap(),
            FeatureId::new("b0000001").unwrap(),
        );
        let (pad, pocket) = (SketchFeature::Pad, SketchFeature::Pocket);
        let of = |op| silico_protocol::Operation::Boolean { op };
        let empty = |op| Failure::new(Refusal::BooleanResultEmpty { op });
        let invalid = Failure::new(Refusal::ResultInvalid {
            operation: of(BooleanOp::Fuse),
            edges: Vec::new(),
        });
        let threw = Failure {
            refusal: Refusal::Occt {
                operation: of(BooleanOp::Cut),
                edges: Vec::new(),
            },
            cause: Some("StdFail_NotDone".to_owned()),
        };
        for (failure, kind, code, message, cause, suggestion) in [
            (
                empty(BooleanOp::Fuse),
                pad,
                ErrorCode::KernelFailed,
                "pad p0000001 leaves nothing of its base b0000001: the result is no solid",
                None,
                format!("two nearly level faces can {LEVEL}"),
            ),
            (
                empty(BooleanOp::Cut),
                pocket,
                ErrorCode::KernelFailed,
                "pocket p0000001 leaves nothing of its base b0000001: the result is no solid",
                None,
                advice("if the cut takes all of its base, move the sketch or shorten the cut"),
            ),
            (
                invalid,
                pad,
                ErrorCode::InvalidResult,
                "pad p0000001 makes no valid solid with its base b0000001",
                None,
                advice(
                    "if the shapes only just touch, move one so they clearly overlap or stay clearly apart",
                ),
            ),
            (
                threw,
                pocket,
                ErrorCode::KernelFailed,
                "pocket p0000001 couldn't be built with its base b0000001",
                Some("StdFail_NotDone"),
                format!("two nearly level faces can {LEVEL}"),
            ),
        ] {
            // The step's own operation, `FuseCopies`, is nothing a person knows: never said.
            let e = boolean_refused(&failure_error("FuseCopies", failure), &p, kind, &b);
            assert_eq!(
                (e.code(), e.message(), e.cause(), e.suggestion()),
                (code, message, cause, Some(&*suggestion))
            );
            assert_eq!(e.feature(), Some("p0000001"), "{e:?}");
            assert!(e.elements().is_empty() && e.parameter().is_none(), "{e:?}");
        }
        // What isn't what a boolean came to says what it said: an operand with nothing in
        // it, and a worker that died.
        for error in [
            failure_error(
                "Fuse",
                Failure::new(Refusal::BooleanInputEmpty {
                    op: BooleanOp::Fuse,
                    role: Role::Tool,
                }),
            ),
            Error::new(ErrorCode::WorkerCrashed, "the kernel worker crashed"),
        ] {
            assert_eq!(boolean_refused(&error, &p, pad, &b), error);
        }
    }

    #[test]
    fn a_patterns_step_is_judged_by_s7s_rule_with_its_own_advice() {
        // Section 4.2: a pattern's step changes its base's volume, by S7's rule, each
        // refusal with a pattern's advice: no solid left, several, a change the volume
        // can't tell, and none.
        use crate::document::PatternFeature;
        use silico_protocol::CopiesOp;
        let (t, q) = (
            FeatureId::new("t0000001").unwrap(),
            FeatureId::new("q0000001").unwrap(),
        );
        let measured = |volume: f64, solids: u32| Measured {
            volume,
            solids,
            faces: 10,
            edges: 24,
            vertices: 16,
        };
        let base = measured(1000.0, 1);
        let refused = |op, after: Measured| {
            let step = PatternStep::default();
            check_pattern_change(&t, PatternFeature::Linear, op, &q, step, &base, &after)
                .unwrap_err()
        };
        let lost = refused(CopiesOp::Cut, measured(0.0, 0));
        assert_eq!(
            lost.message(),
            "linear_pattern t0000001 leaves nothing of its base q0000001: the result is no solid"
        );
        assert_eq!(
            lost.suggestion(),
            Some(&*advice(
                "if the copies take all of the base, move or shrink them"
            ))
        );
        // A fuse's holds its base, unless OCCT loses it: nothing of the pattern's to try.
        assert_eq!(
            refused(CopiesOp::Fuse, measured(0.0, 0)).suggestion(),
            Some(&*format!("two nearly level faces can {LEVEL}"))
        );
        let parted = refused(CopiesOp::Cut, measured(900.0, 2));
        assert_eq!(
            parted.suggestion(),
            Some("move the copies so the result is one piece")
        );
        let small = refused(CopiesOp::Fuse, measured(1000.0 + 5e-7, 1));
        assert_eq!(
            small.suggestion(),
            Some(&*advice(
                "if it really adds so little, make what the linear_pattern copies larger, or the linear_pattern on a smaller part"
            ))
        );
        let none = refused(CopiesOp::Fuse, measured(1000.0, 1));
        assert!(
            none.message()
                .starts_with("linear_pattern t0000001 leaves its base q0000001 no larger: ")
        );
        // Of a pattern of several originals, whose copies; and a later step's, against what
        // the earlier ones built, 1125 here, which is never called the base.
        let p = FeatureId::new("p0000001").unwrap();
        let of_step = |later, before: Measured, after: Measured| {
            let step = PatternStep {
                copying: Some(&p),
                later,
            };
            let (kind, op) = (PatternFeature::Linear, CopiesOp::Fuse);
            check_pattern_change(&t, kind, op, &q, step, &before, &after)
                .unwrap_err()
                .message()
                .to_owned()
        };
        let built = measured(1125.0, 1);
        let counts = "10 faces, 24 edges, and 16 vertices";
        assert_eq!(
            of_step(false, base, base),
            format!(
                "linear_pattern t0000001, copying p0000001, leaves its base q0000001 no larger: the result's volume is the base's, 1000 mm³ ({counts}, against the base's 10, 24, and 16)"
            )
        );
        assert_eq!(
            of_step(true, built, built),
            format!(
                "linear_pattern t0000001, copying p0000001, leaves the solid it had built on its base q0000001 no larger: the result's volume is that solid's, 1125 mm³ ({counts}, against that solid's 10, 24, and 16)"
            )
        );
        assert_eq!(
            of_step(true, built, measured(1124.5, 1)),
            format!(
                "linear_pattern t0000001, copying p0000001, leaves the solid it had built on its base q0000001 no larger: the result's volume, 1124.5 mm³, is less than that solid's, 1125 mm³ ({counts}, against that solid's 10, 24, and 16)"
            )
        );
        let hair = of_step(true, measured(1e9, 1), measured(1e9 + 0.5, 1));
        assert_eq!(
            hair,
            format!(
                "linear_pattern t0000001, copying p0000001, adds nothing to the solid it had built on its base q0000001 that its volume can tell: the 0.5 mm³ it adds is no more than the 1 mm³ (1e-9 of that solid's volume) the volume is measured to ({counts}, against that solid's 10, 24, and 16)"
            )
        );
        // Held as it's checked: a change past the limit passes, one within it doesn't.
        assert!(pattern_change_holds(
            PatternFeature::Linear,
            CopiesOp::Cut,
            &base,
            &measured(990.0, 1)
        ));
        assert!(!pattern_change_holds(
            PatternFeature::Linear,
            CopiesOp::Cut,
            &base,
            &measured(1000.0, 1)
        ));
    }

    #[test]
    fn a_line_is_slender_where_occt_takes_it_for_a_cylinder_that_misses_it() {
        // About the y axis, a line from (5, 0) to (5 + d, 5): its length √(25 + d²), its
        // length along the axis 5, apart by d²/10 to first order, and its ends d apart
        // across it. By hand: d = 0.0009, 8.1e-8 apart; d = 0.001, 9.99999994e-8 (within
        // 1e-7 by 6e-16); d = 0.0011, 1.21e-7 (past it).
        let y = [0.0, 1.0];
        let frustum = |d: f64| slender_line([5.0, 0.0], [5.0 + d, 5.0], y);
        let found = frustum(0.0009).unwrap();
        assert!(
            (found.length - found.along - 8.1e-8).abs() < 1e-14,
            "{found:?}"
        );
        assert!((found.across - 0.0009).abs() < 1e-15, "{found:?}");
        assert_eq!(found.along, 5.0);
        assert!(frustum(0.001).is_some());
        assert_eq!(frustum(0.0011), None);
        // Either way along the line, and either end on the axis: a needle 0.001 across and
        // 10 long, √(100 + 1e-6) − 10 = 5e-8, is slender from its foot or from its point;
        // 0.0015 across, 1.125e-7, isn't.
        assert!(slender_line([0.001, 0.0], [0.0, 10.0], y).is_some());
        assert!(slender_line([0.0, 10.0], [0.001, 0.0], y).is_some());
        assert!(slender_line([0.0, 0.0], [0.001, 10.0], y).is_some());
        assert_eq!(slender_line([0.0015, 0.0], [0.0, 10.0], y), None);
        assert_eq!(slender_line([0.0, 0.0], [0.0015, 10.0], y), None);
        // Against the axis's direction too: along is the projection's size.
        assert!(slender_line([5.0, 5.0], [5.0009, 0.0], y).is_some());
        assert!(slender_line([5.0, 0.0], [5.0009, 5.0], [0.0, -1.0]).is_some());
    }

    #[test]
    fn a_line_whose_ends_are_within_the_tolerance_across_the_axis_is_its_cylinder() {
        // A cylinder through one end misses the other by how far apart they are across the
        // axis: within 1e-7, the line's surface to the tolerance, so it's built. A side 5 from
        // the axis tapering by 0.99e-7 over 5, or 1.01e-7 (its length within 1e-15 of its
        // length along: refused); exactly parallel; along the axis itself; and a hair off it
        // by a solve's 3e-11 over 10 (3e-12 rad, past OCCT's 1e-12 parallel).
        let y = [0.0, 1.0];
        assert_eq!(slender_line([5.0, 0.0], [5.0 + 0.99e-7, 5.0], y), None);
        // Exactly 1e-7 across (and 10 along, its length its length along): within, built.
        assert_eq!(slender_line([0.0, 0.0], [1e-7, 10.0], y), None);
        assert!(slender_line([5.0, 0.0], [5.0 + 1.01e-7, 5.0], y).is_some());
        assert_eq!(slender_line([5.0, 0.0], [5.0, 5.0], y), None);
        assert_eq!(slender_line([0.0, 0.0], [0.0, 10.0], y), None);
        assert_eq!(slender_line([5.0, 0.0], [5.0 + 3e-11, 10.0], y), None);
        // Ends 1.01e-7 across but 1 apart along an axis normal to it: no cylinder.
        assert_eq!(slender_line([0.0, 0.0], [1.0, 1.01e-7], y), None);
    }

    #[test]
    fn a_slender_line_about_a_slanted_axis_is_measured_along_that_axis() {
        // The axis along (3, 4)/5. A line from (0, 0) to 5 along it, (3, 4), and then off it
        // by e along its normal (−4, 3)/5: length √(25 + e²), along 5, across e. e = 0.0009
        // (8.1e-8 apart): slender; e = 0.0011 (1.21e-7): not. The same line about the y axis
        // is about 3 across and 1 shorter along it: not slender.
        let axis = [0.6, 0.8];
        let off = |e: f64| [3.0 - 0.8 * e, 4.0 + 0.6 * e];
        let found = slender_line([0.0, 0.0], off(0.0009), axis).unwrap();
        assert!((found.across - 0.0009).abs() < 1e-12, "{found:?}");
        assert!((found.along - 5.0).abs() < 1e-12, "{found:?}");
        assert_eq!(slender_line([0.0, 0.0], off(0.0011), axis), None);
        assert_eq!(slender_line([0.0, 0.0], off(0.0009), [0.0, 1.0]), None);
    }

    #[test]
    fn the_axis_direction_is_read_as_occts_gp_dir_reads_it() {
        // Break-it's: the diagonal from (0, 0) to (10, 10) gives the unit direction
        // (0.7071067811865475, 0.7071067811865475), 1 − 1e-16 long; the kernel's gp_Dir
        // normalizes it again. The side from (5, 0) to (9.001504382662434, 4) is
        // 1.0000000028e-7 longer than its length along the direction as sent, and
        // 9.9999998504e-8 along it as gp_Dir reads it: OCCT's cylinder (measured, 222.17571
        // mm³ for 222.210992 by hand), so slender.
        let sent = [0.7071067811865475, 0.7071067811865475];
        assert!(slender_line([5.0, 0.0], [9.001504382662434, 4.0], sent).is_some());
        // A direction not yet a unit is read as gp_Dir reads it too: the same line, the same
        // verdict.
        assert!(slender_line([5.0, 0.0], [9.001504382662434, 4.0], [3.0, 3.0]).is_some());
        assert_eq!(slender_line([5.0, 0.0], [9.0016, 4.0], sent), None);
    }

    #[test]
    fn a_line_with_a_coordinate_that_isnt_a_number_is_never_slender() {
        // NaN fails every comparison: no slender line, never a panic.
        let y = [0.0, 1.0];
        assert_eq!(slender_line([f64::NAN, 0.0], [5.0, 5.0], y), None);
        assert_eq!(slender_line([5.0, 0.0], [5.0, f64::NAN], y), None);
    }
}
