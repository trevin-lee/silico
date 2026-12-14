//! A solved sketch's profile (docs/design/m3.5-profile.md; docs/ports/profile.md, *What the
//! core computes*): its loops, each an outline its curves walk in order, nested into regions
//! (an outer loop counter-clockwise and its holes clockwise), or what keeps it from being
//! one, named. It's pure computation on the solve's coordinates, never the stored ones, so
//! it needs no worker; the kernel only builds the faces it's told to (decision 2).
//!
//! What's refused, in the order it's checked, each an `invalid_input` naming the sketch and
//! the elements at fault:
//! 1. no profile curve (none, or construction only);
//! 2. a curve too small to build: a radius, or a line's or an arc's ends apart, of at most
//!    the tolerance (`silico_protocol::Curve::size_problem`, the kernel request's own rule);
//! 3. an open end (a point that ends one profile curve), or open ends close enough to be one
//!    point ("share the point", D2);
//! 4. a point where three or more profile curves meet;
//! 5. two curves that meet away from a point they share: crossing, overlapping, or within
//!    the tolerance of each other;
//! 6. a loop, or a region (its outer loop less its holes), with no area to speak of.
//!
//! 3 to 5 are listed together; 6 only once they pass, since it needs the loops. Every
//! refusal of a kind is listed, up to [`PROBLEMS_LISTED`] in all, and the rest counted.
//!
//! The tolerance is OCCT's, [`LENGTH_TOLERANCE`] (1e-7 mm), inclusive: every vertex, edge,
//! and face the kernel builds carries it, so two curves within it are one place in the
//! B-rep (the maintainer's decision, 2026-10-18, on the design's open question 1). Every
//! closeness question measures by the request's `distance` (`libm`'s `hypot`) and asks
//! whether it's within the tolerance (two curves that close meet, and two open ends that
//! close should share a point), or whether a loop or region is a sliver (the request's
//! `sliver`). Nothing is joined or moved. Every rule the kernel's faces request checks
//! (`silico_protocol::FaceRegions::check`) the profile applies first, by the request's own
//! code on the request's own numbers: each curve is converted to the request's form by
//! one conversion, and kept on its edge ([`Edge::sent`], which [`Profile::faces`] sends as
//! it is); its size
//! by `Curve::size_problem`, an arc's ends by `Curve::off_circle`, and each loop's area and
//! perimeter by `area_and_perimeter`, so a profile made is a request taken. Nothing here
//! depends on the order the sketch lists its geometry: loops, regions, and refusals are
//! ordered by ID.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use silico_protocol::{
    LENGTH_TOLERANCE, SizeProblem, arc_from_points, area_and_perimeter, distance, format_number,
    loop_area, on_circle, side_of_line, sliver,
};

use crate::document::{Checked, ElementId, FeatureId, Operation, PROBLEMS_LISTED, Plane, Sketch};
use crate::sketch::SketchSolution;
use crate::{Error, ErrorCode};

/// Whether two things `distance` apart (by `silico_protocol::distance`, the request's own
/// measure) are one place to OCCT: within [`LENGTH_TOLERANCE`], inclusive. Two curves that
/// close meet, and two open ends that close should share a point (D2).
fn touching(distance: f64) -> bool {
    distance <= LENGTH_TOLERANCE
}

/// What kind of curve an edge is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CurveKind {
    Line,
    Arc,
    Circle,
}

impl CurveKind {
    /// As messages name it.
    pub fn noun(self) -> &'static str {
        match self {
            CurveKind::Line => "line",
            CurveKind::Arc => "arc",
            CurveKind::Circle => "circle",
        }
    }
}

/// One curve of a loop, as the loop walks it.
#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    /// The sketch's curve.
    pub curve: ElementId,
    pub kind: CurveKind,
    /// An arc's or a circle's centre; none for a line.
    pub center: Option<ElementId>,
    /// The points the walk goes from and to; none for a circle, which has no ends.
    pub ends: Option<[ElementId; 2]>,
    /// Whether the walk runs against the curve as drawn: a line from its `to` to its
    /// `from`, an arc clockwise from its end to its start, a circle clockwise.
    pub reversed: bool,
    /// The curve as the kernel's faces request takes it, walked this way: by the one
    /// conversion, and what its loop's area and perimeter were measured from
    /// (`silico_protocol::area_and_perimeter`, the request's own measure).
    pub sent: silico_protocol::Curve,
}

/// A closed outline: its curves in walking order, from the one with the smallest ID, each
/// starting where the one before ends (and the first where the last ends).
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    pub curves: Vec<Edge>,
    /// The area it encloses, in mm², signed by the way it's walked: above 0 for
    /// counter-clockwise (an outer loop), below for clockwise (a hole).
    pub area: f64,
    /// Its length, in mm.
    pub perimeter: f64,
}

impl Loop {
    /// Its curves as the kernel's faces request takes them, in walking order
    /// ([`Edge::sent`]).
    pub fn sent(&self) -> Vec<silico_protocol::Curve> {
        self.curves.iter().map(|e| e.sent).collect()
    }
}

/// A face to be: an outer loop, counter-clockwise, and the holes in it, clockwise.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub outer: Loop,
    /// By their smallest curve ID.
    pub holes: Vec<Loop>,
    /// How many loops are around the outer one: 0 for an outline in the open, 2 for an
    /// island in a hole, and so on.
    pub depth: usize,
}

impl Region {
    /// The area the region covers, in mm²: its outer loop's less its holes'.
    pub fn area(&self) -> f64 {
        self.outer.area + self.holes.iter().map(|h| h.area).sum::<f64>()
    }

    /// The length of its outline, in mm: its outer loop's and its holes'.
    pub fn perimeter(&self) -> f64 {
        self.outer.perimeter + self.holes.iter().map(|h| h.perimeter).sum::<f64>()
    }
}

/// A sketch's profile: its regions, by their outer loops' smallest curve IDs. Several are
/// several faces; whether a feature takes them is the feature's (M3.6).
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// The sketch's plane, as its document writes it: an origin plane, or a face, whose
    /// frame only a rebuild resolves (`Profile::faces` takes the plane resolved).
    pub plane: Plane,
    pub regions: Vec<Region>,
}

/// Why a sketch makes no profile: its refusals, in the order they're checked, the first
/// [`PROBLEMS_LISTED`] of them listed, and how many there are; and every element any of
/// them names, listed or not, by ID.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    errors: Vec<Error>,
    total: u64,
    elements: BTreeSet<String>,
}

impl Refused {
    /// The refusals listed: every one, or the first [`PROBLEMS_LISTED`].
    pub fn errors(&self) -> &[Error] {
        &self.errors
    }

    /// How many there are, listed or not.
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The elements at fault, every refusal's, by ID: every one, or the first
    /// [`PROBLEMS_LISTED`].
    pub fn elements(&self) -> Vec<String> {
        self.elements
            .iter()
            .take(PROBLEMS_LISTED)
            .cloned()
            .collect()
    }

    /// How many elements are at fault, listed or not.
    pub fn elements_total(&self) -> u64 {
        self.elements.len() as u64
    }

    fn of(error: Error) -> Self {
        Refused {
            elements: error.elements().iter().cloned().collect(),
            errors: vec![error],
            total: 1,
        }
    }
}

/// Refusals as they're found: the first [`PROBLEMS_LISTED`] kept, the rest counted, and
/// every one's elements, kept or not.
#[derive(Default)]
struct Found {
    errors: Vec<Error>,
    total: u64,
    elements: BTreeSet<String>,
}

impl Found {
    /// A refusal of `elements`: made by `error`, given them, if it's among the first
    /// listed.
    fn add(&mut self, elements: Vec<String>, error: impl FnOnce(Vec<String>) -> Error) {
        self.total += 1;
        self.elements.extend(elements.iter().cloned());
        if self.errors.len() < PROBLEMS_LISTED {
            self.errors.push(error(elements));
        }
    }

    /// Counts refusals that weren't made into errors, of these elements.
    fn count(&mut self, unlisted: u64, elements: impl IntoIterator<Item = String>) {
        self.total += unlisted;
        self.elements.extend(elements);
    }

    fn into_result(self) -> Result<(), Refused> {
        if self.total == 0 {
            Ok(())
        } else {
            Err(Refused {
                errors: self.errors,
                total: self.total,
                elements: self.elements,
            })
        }
    }
}

type Xy = [f64; 2];

fn sub(a: Xy, b: Xy) -> Xy {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: Xy, b: Xy) -> Xy {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: Xy, k: f64) -> Xy {
    [a[0] * k, a[1] * k]
}

fn dot(a: Xy, b: Xy) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: Xy, b: Xy) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// An arc: counter-clockwise from `start` to `end`, from angle `from` to `to` (radians,
/// `from` in (−π, π], `to` past it by the sweep, less than a turn).
#[derive(Debug, Clone, Copy)]
struct Arc {
    start: Xy,
    end: Xy,
    from: f64,
    to: f64,
    /// Where the kernel ends it, start and end: at its angles on its circle, of its start's
    /// radius, as the request's check has it ([`on_circle`]; bridge.cpp builds the arc from
    /// `from` to `to`). A drawn end can be as far as the tolerance from there (the request
    /// refuses one further), along its ray from the centre.
    built: [Xy; 2],
}

/// A curve's geometry, solved.
#[derive(Debug, Clone, Copy)]
enum Shape {
    Line {
        a: Xy,
        b: Xy,
    },
    /// A circle about `c` of radius `r`, or an arc of it.
    Round {
        c: Xy,
        r: f64,
        arc: Option<Arc>,
    },
}

impl Shape {
    /// Its bounding box, `[min x, min y, max x, max y]`: a round's is its circle's.
    fn bounds(&self) -> [f64; 4] {
        match *self {
            Shape::Line { a, b } => [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[0].max(b[0]),
                a[1].max(b[1]),
            ],
            Shape::Round { c, r, .. } => [c[0] - r, c[1] - r, c[0] + r, c[1] + r],
        }
    }
}

/// A profile curve: what the sketch calls it, and where the solve put it.
struct ProfileCurve<'a> {
    id: &'a ElementId,
    kind: CurveKind,
    center: Option<&'a ElementId>,
    /// Its ends as drawn (a line's from and to, an arc's start and end), by place in the
    /// points table; none for a circle.
    ends: Option<[usize; 2]>,
    shape: Shape,
}

impl ProfileCurve<'_> {
    fn named(&self) -> String {
        format!("{} {}", self.kind.noun(), self.id)
    }

    /// The curve as drawn, for [`sent`].
    fn drawn(&self) -> Drawn {
        match self.shape {
            Shape::Line { a, b } => Drawn::Line { from: a, to: b },
            Shape::Round {
                c, arc: Some(arc), ..
            } => Drawn::Arc {
                center: c,
                start: arc.start,
                end: arc.end,
            },
            Shape::Round { c, r, arc: None } => Drawn::Circle {
                center: c,
                radius: r,
            },
        }
    }
}

/// A profile curve as the sketch draws it, where the solve put it. The gate measures a
/// sketch's curves by the same conversion ([`sent`]), drawn where the file stores them, and
/// so does the app's display of a sketch's read (its arrows' place on the profile).
#[derive(Debug, Clone, Copy)]
pub enum Drawn {
    Line {
        from: Xy,
        to: Xy,
    },
    /// Counter-clockwise from `start` to `end` about `center`.
    Arc {
        center: Xy,
        start: Xy,
        end: Xy,
    },
    Circle {
        center: Xy,
        radius: f64,
    },
}

/// `p` with a zero of either sign as +0, so a point is one point, and an arc one angle,
/// whatever the sign of its zeros (a solve can leave −0, and atan2(±0, −1) is ±π).
pub fn unsigned([x, y]: Xy) -> Xy {
    [x + 0.0, y + 0.0]
}

/// The one conversion of a profile curve to the kernel request's: walked as drawn, or
/// `reversed`. A line goes from its walk's first point to its second; an arc has its
/// radius and angles from its own points, as M3.3's translation has them
/// (`arc_from_points`, the libm crate's), and one walked against its drawing is sent end
/// first with its angles swapped, so it turns clockwise; a circle has its radius, and no
/// direction (the request runs it with its loop's). Its points' zeros are +0 already, as
/// `gather` puts them, and a caller from outside puts them by [`unsigned`]. None for an arc
/// whose points make none (its ends at one angle from its centre).
pub fn sent(drawn: Drawn, reversed: bool) -> Option<silico_protocol::Curve> {
    use silico_protocol::Curve;
    Some(match drawn {
        Drawn::Line { from, to } => {
            let (start, end) = if reversed { (to, from) } else { (from, to) };
            Curve::Line { start, end }
        }
        Drawn::Arc { center, start, end } => {
            let [radius, start_angle, end_angle] = arc_from_points(center, start, end)?;
            if reversed {
                Curve::Arc {
                    center,
                    start: end,
                    end: start,
                    radius,
                    start_angle: end_angle,
                    end_angle: start_angle,
                }
            } else {
                Curve::Arc {
                    center,
                    start,
                    end,
                    radius,
                    start_angle,
                    end_angle,
                }
            }
        }
        Drawn::Circle { center, radius } => Curve::Circle { center, radius },
    })
}

/// A walk's curves as the request takes them: none if one can't be converted.
fn sent_loop(
    curves: &[ProfileCurve<'_>],
    edges: &[(usize, bool)],
) -> Option<Vec<silico_protocol::Curve>> {
    edges
        .iter()
        .map(|&(c, reversed)| sent(curves[c].drawn(), reversed))
        .collect()
}

/// The profile of `feature`, a sketch of `document`, from `solution`, its solve: the
/// regions its non-construction curves make, or why they make none, as `invalid_input`
/// errors naming the feature and the elements at fault. The sketch is one the gate took,
/// so its size is bounded: at most `MAX_SKETCH_UNKNOWNS` (1,024) unknowns, and a loop
/// costs at least 3 (a circle's centre and radius), so at most 341 loops. That bound
/// matters to the kernel, whose face check grows with the square of a face's holes
/// (OCCT, optimized: 1,000 holes 3.7 s, 3,000 holes 24 s).
pub fn profile(
    document: &Checked,
    feature: &FeatureId,
    solution: &SketchSolution,
) -> Result<Profile, Refused> {
    let found = document.feature(feature).map_err(Refused::of)?;
    let Operation::Sketch(sketch) = &found.operation else {
        return Err(Refused::of(
            Error::new(
                ErrorCode::InvalidInput,
                format!("feature {} isn't a sketch", feature.as_str()),
            )
            .with_feature(feature.as_str()),
        ));
    };
    of_sketch(feature, sketch, solution)
}

/// `sketch`'s profile ([`profile`]), the sketch `feature` names.
pub(crate) fn of_sketch(
    feature: &FeatureId,
    sketch: &Sketch,
    solution: &SketchSolution,
) -> Result<Profile, Refused> {
    let _span = tracing::debug_span!(
        "profile",
        feature = feature.as_str(),
        lines = sketch.lines.len(),
        circles = sketch.circles.len(),
        arcs = sketch.arcs.len()
    )
    .entered();
    let refuse = |message: String, elements: Vec<String>, suggestion: &str| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(feature.as_str())
            .with_elements(elements)
            .with_suggestion(suggestion)
    };
    let Joined {
        ids,
        curves,
        at_point,
    } = joined(feature, sketch, solution, Reading::Profile)?;

    // The loops, then 6: loops and regions with no area, measured as the request measures
    // them.

    let loops =
        walk(&curves, &at_point).map_err(|e| Refused::of(e.with_feature(feature.as_str())))?;
    let profile = regions(&curves, &ids, &loops, sketch.plane.clone())
        .map_err(|e| Refused::of(e.with_feature(feature.as_str())))?;
    let named =
        |l: &Loop| -> Vec<String> { l.curves.iter().map(|e| e.curve.to_string()).collect() };
    let thin = format!(
        "give it some width: the kernel builds nothing thinner than {} mm",
        format_number(LENGTH_TOLERANCE)
    );
    let mut found = Found::default();
    let all = profile
        .regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes));
    let mut any_thin = false;
    for l in all {
        if sliver(l.area, l.perimeter) {
            any_thin = true;
            found.add(named(l), |elements| {
                refuse(
                    format!(
                        "loop {} encloses no area to speak of ({} mm², against a perimeter of {} mm)",
                        elements.join(", "),
                        format_number(l.area.abs()),
                        format_number(l.perimeter)
                    ),
                    elements,
                    &thin,
                )
            });
        }
    }
    // A region of loops that each have area can still have none: a ring.
    if !any_thin {
        for region in &profile.regions {
            if !region.holes.is_empty() && sliver(region.area(), region.perimeter()) {
                let elements: Vec<String> = std::iter::once(&region.outer)
                    .chain(&region.holes)
                    .flat_map(named)
                    .collect();
                found.add(elements, |elements| {
                    refuse(
                        format!(
                            "the region inside loop {} less its holes encloses no area to speak of ({} mm², against a perimeter of {} mm)",
                            named(&region.outer).join(", "),
                            format_number(region.area().abs()),
                            format_number(region.perimeter())
                        ),
                        elements,
                        &thin,
                    )
                });
            }
        }
    }
    found.into_result()?;
    Ok(profile)
}

/// What a sketch's curves are read as: a profile's loops, or a sweep's path, one chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reading {
    Profile,
    Path,
}

impl Reading {
    /// As messages name what the curves make.
    fn noun(self) -> &'static str {
        match self {
            Reading::Profile => "profile",
            Reading::Path => "path",
        }
    }
}

/// A sketch's curves where the solve put them, each joined only to the curves it shares a
/// point with.
pub(crate) struct Joined<'a> {
    /// Each point's ID, by place in the points table (in ID order).
    ids: Vec<&'a ElementId>,
    /// The curves, in ID order.
    curves: Vec<ProfileCurve<'a>>,
    /// Each point's curves, once for each end of theirs there.
    at_point: Vec<Vec<usize>>,
}

/// The non-construction curves of `sketch`, the sketch `feature` names, where `solution`
/// puts them, read as `reading` says, or why they can't be: none (1); one the request
/// can't build (2); ends that should be one point (3), and, for a profile, an open end;
/// a point where three or more meet (4); and curves that meet away from a point they share
/// (5).
fn joined<'a>(
    feature: &FeatureId,
    sketch: &'a Sketch,
    solution: &SketchSolution,
    reading: Reading,
) -> Result<Joined<'a>, Refused> {
    let refuse = |message: String, elements: Vec<String>, suggestion: &str| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(feature.as_str())
            .with_elements(elements)
            .with_suggestion(suggestion)
    };
    let noun = reading.noun();

    let Gathered {
        points,
        ids,
        curves,
        unbuilt,
    } = gather(feature, sketch, solution)?;
    if curves.is_empty() && unbuilt.is_empty() {
        return Err(Refused::of(refuse(
            format!("the sketch has no curves to make a {noun} of"),
            Vec::new(),
            match reading {
                Reading::Profile => {
                    "draw a closed outline of lines, arcs, or circles that aren't construction geometry"
                }
                Reading::Path => {
                    "draw a chain of lines and arcs, or a circle, that aren't construction geometry"
                }
            },
        )));
    }

    // 2. Curves the request can't build, by its own rules on the curve as it would be
    // sent: too small, or an arc with an end off its circle; and arcs whose points make
    // none. By curve ID.
    let mut small: BTreeMap<&ElementId, Error> = unbuilt.into_iter().collect();
    for curve in &curves {
        let Some(as_sent) = sent(curve.drawn(), false) else {
            continue;
        };
        let (problem, off) = (as_sent.size_problem(), as_sent.off_circle());
        let mut elements = vec![curve.id.to_string()];
        for p in curve
            .center
            .iter()
            .map(|id| id.to_string())
            .chain(curve.ends.into_iter().flatten().map(|p| ids[p].to_string()))
        {
            if !elements.contains(&p) {
                elements.push(p);
            }
        }
        let rule = format!(
            "a {noun}'s lines and arcs are longer than {} mm between their ends",
            format_number(LENGTH_TOLERANCE)
        );
        let error = match (problem, off, curve.kind) {
            (None, None, _) => continue,
            (None, Some((end, d)), _) => refuse(
                format!(
                    "{}'s {} is {} mm from its circle (the circle about its centre through its start): a {noun}'s arcs end within {} mm of their circles",
                    curve.named(),
                    end.as_str(),
                    format_number(d),
                    format_number(LENGTH_TOLERANCE)
                ),
                elements,
                "solve the sketch again, or put the arc's end on its circle",
            ),
            (Some(SizeProblem::Ends(d)), _, CurveKind::Line) => refuse(
                format!("{} is {} mm long: {rule}", curve.named(), format_number(d)),
                elements,
                "lengthen it, or remove it and end its neighbours at one point",
            ),
            (Some(SizeProblem::Ends(d)), _, _) => refuse(
                format!(
                    "{}'s ends are {} mm apart: {rule}",
                    curve.named(),
                    format_number(d)
                ),
                elements,
                "draw a circle instead, or open the arc",
            ),
            (Some(SizeProblem::Radius(r)), _, _) => refuse(
                format!(
                    "{}'s radius is {} mm: a {noun}'s arcs and circles have a radius above {} mm",
                    curve.named(),
                    format_number(r),
                    format_number(LENGTH_TOLERANCE)
                ),
                elements,
                "draw it larger, or remove it",
            ),
        };
        small.insert(curve.id, error);
    }
    let mut found = Found::default();
    for (_, error) in small {
        found.add(error.elements().to_vec(), |_| error);
    }
    found.into_result()?;

    let mut found = Found::default();
    // Each point's curves, once for each end of theirs there.
    let mut at_point: Vec<Vec<usize>> = vec![Vec::new(); points.len()];
    for (i, curve) in curves.iter().enumerate() {
        for end in curve.ends.into_iter().flatten() {
            at_point[end].push(i);
        }
    }
    let point_name = |p: usize| ids[p].to_string();

    // 3. Open ends, and open ends that should be one point (never one curve's own two:
    // those are a curve too small, refused above).
    let open: Vec<usize> = (0..points.len())
        .filter(|&p| at_point[p].len() == 1)
        .collect();
    let groups = one_place_groups(&open, &points, |p, q| touching(distance(p, q)));
    // Each point as the meet test takes it: an open end grouped with others is the group's
    // first, so curves ending there are neighbours, not a meeting.
    let mut shared_as: Vec<usize> = (0..points.len()).collect();
    for group in &groups {
        for &p in group {
            shared_as[p] = group[0];
        }
    }
    for group in &groups {
        if let [p] = group.as_slice() {
            // A path has open ends: whether it has two, in one piece, is the chain's.
            if reading == Reading::Path {
                continue;
            }
            let curve = &curves[at_point[*p][0]];
            let elements = vec![point_name(*p), curve.id.to_string()];
            found.add(elements, |elements| {
                refuse(
                    format!(
                        "point {} ends {} and no other profile curve, so the profile is open there",
                        ids[*p],
                        curve.named()
                    ),
                    elements,
                    "end another curve at the point to close the outline, or make the curve construction geometry",
                )
            });
        } else {
            let names: Vec<String> = group.iter().map(|&p| point_name(p)).collect();
            // A curve with both its ends here would collapse if they shared a point: a line
            // to nothing, an arc to a circle or to nothing. By ID, as `check`'s warning names
            // them.
            let mut both_ends: Vec<Collapsing<&ElementId>> = group
                .iter()
                .flat_map(|&p| &at_point[p])
                .map(|&c| &curves[c])
                .filter(|curve| {
                    curve
                        .ends
                        .is_some_and(|ends| ends.iter().all(|p| group.contains(p)))
                })
                .map(|curve| Collapsing {
                    id: curve.id,
                    kind: curve.kind,
                    past_half_turn: match curve.shape {
                        Shape::Round {
                            c, arc: Some(arc), ..
                        } => sweeps_past_half_turn(c, arc.start, arc.end),
                        Shape::Round { arc: None, .. } | Shape::Line { .. } => false,
                    },
                })
                .collect();
            both_ends.sort();
            both_ends.dedup();
            let suggestion = if both_ends.is_empty() {
                "share the point: end the curves at one point".to_owned()
            } else {
                collapsing_advice(&both_ends, "end the curves at one point")
            };
            // The points alone, which are what isn't joined, as `check`'s warning of the
            // same ends names them; a curve that would collapse is named in the advice.
            let elements: Vec<String> = names.clone();
            found.add(elements, |elements| {
                refuse(
                    format!(
                        "points {} end curves within {} mm of each other, but aren't one point, so the {noun} {} there",
                        names.join(", "),
                        format_number(LENGTH_TOLERANCE),
                        match reading {
                            Reading::Profile => "is open",
                            Reading::Path => "breaks",
                        }
                    ),
                    elements,
                    &suggestion,
                )
            });
        }
    }

    // 4. Points where three or more curves meet.
    for (p, there) in at_point.iter().enumerate() {
        if there.len() >= 3 {
            let mut named: Vec<&ElementId> = there.iter().map(|&c| curves[c].id).collect();
            named.dedup();
            let elements: Vec<String> = std::iter::once(point_name(p))
                .chain(named.iter().map(|id| id.to_string()))
                .collect();
            found.add(elements, |elements| {
                refuse(
                    format!(
                        "{} curve ends meet at point {}: a {noun}'s points each join two curves",
                        there.len(),
                        ids[p]
                    ),
                    elements,
                    match reading {
                        Reading::Profile => {
                            "draw each outline so its points join two curves each, or make the extra curves construction geometry"
                        }
                        Reading::Path => {
                            "draw the path as one chain, each point joining two curves, or make the extra curves construction geometry"
                        }
                    },
                )
            });
        }
    }

    // 5. Curves that meet away from a point they share.
    let (meets, unlisted, unkept) = meetings(&curves, &points, &shared_as);
    let rule = format!(
        "a {noun}'s curves must be more than {} mm apart except at a point they share",
        format_number(LENGTH_TOLERANCE)
    );
    let redraw = format!(
        "move or remove one of them: a {noun}'s curves meet only at the points they share, and each point joins two curves"
    );
    let part_name = |part: &Part| match *part {
        Part::Curve(c) => curves[c].id.to_string(),
        Part::Point(p) => point_name(p),
    };
    for (&(a, b), &how) in &meets {
        let elements: Vec<String> = how.parts(a, b).iter().map(part_name).collect();
        let (a, b) = (&curves[a], &curves[b]);
        found.add(elements, |elements| match how {
            Meeting::Cross => refuse(
                format!("{} and {} cross", a.named(), b.named()),
                elements,
                &redraw,
            ),
            Meeting::Overlap => refuse(
                format!("{} and {} overlap", a.named(), b.named()),
                elements,
                &redraw,
            ),
            Meeting::Apart(d) => refuse(
                format!(
                    "{} and {} are {} mm apart: {rule}",
                    a.named(),
                    b.named(),
                    format_number(d)
                ),
                elements,
                &format!(
                    "move them more than {} mm apart",
                    format_number(LENGTH_TOLERANCE)
                ),
            ),
            Meeting::End {
                point,
                of,
                distance,
                built,
            } => {
                let (end, other) = if of == 0 { (a, b) } else { (b, a) };
                // Near only where the kernel ends the arc, the point itself further: said so,
                // as the point is what's measured otherwise.
                let at = if built {
                    ", measured where the kernel ends the arc (at the point's angle on its circle)"
                } else {
                    ""
                };
                refuse(
                    format!(
                        "point {}, the end of {}, is {} mm from {}{at}: {rule}",
                        ids[point],
                        end.named(),
                        format_number(distance),
                        other.named()
                    ),
                    elements,
                    &format!(
                        "move point {} more than {} mm from {}, or redraw so they share a point",
                        ids[point],
                        format_number(LENGTH_TOLERANCE),
                        other.id
                    ),
                )
            }
        });
    }
    found.count(unlisted, unkept.iter().map(part_name));
    found.into_result()?;
    Ok(Joined {
        ids,
        curves,
        at_point,
    })
}

/// A sketch's profile curves and their points, where the solve put them.
struct Gathered<'a> {
    /// The points table: the curves' ends and centres, in ID order.
    points: Vec<Xy>,
    /// Each point's ID, by place in the table.
    ids: Vec<&'a ElementId>,
    /// The profile curves, in ID order.
    curves: Vec<ProfileCurve<'a>>,
    /// Arcs whose solved points make none (their ends at one angle from their centre),
    /// left out of `curves`, each with its refusal.
    unbuilt: Vec<(&'a ElementId, Error)>,
}

/// The points and profile curves of `sketch` where `solution` puts them, each point's
/// zeros as +0. Refused where the solution doesn't hold the sketch (a bug).
fn gather<'a>(
    feature: &FeatureId,
    sketch: &'a Sketch,
    solution: &SketchSolution,
) -> Result<Gathered<'a>, Refused> {
    let lines: Vec<_> = sketch.lines.iter().filter(|l| !l.construction).collect();
    let circles: Vec<_> = sketch.circles.iter().filter(|c| !c.construction).collect();
    let arcs: Vec<_> = sketch.arcs.iter().filter(|a| !a.construction).collect();

    let mut table: BTreeMap<&ElementId, Xy> = BTreeMap::new();
    let mut missing = None;
    let used = lines
        .iter()
        .flat_map(|l| [(&l.from, &l.id), (&l.to, &l.id)])
        .chain(circles.iter().map(|c| (&c.center, &c.id)))
        .chain(
            arcs.iter()
                .flat_map(|a| [(&a.center, &a.id), (&a.start, &a.id), (&a.end, &a.id)]),
        );
    for (point, curve) in used {
        match solution.point(point) {
            Some(xy) => {
                table.insert(point, unsigned(xy));
            }
            None => {
                missing.get_or_insert((point, curve));
            }
        }
    }
    let unsolved = |what: String, elements: [&ElementId; 2]| {
        Refused::of(
            Error::new(
                ErrorCode::Internal,
                format!("the sketch's solution has no {what}"),
            )
            .with_feature(feature.as_str())
            .with_elements(elements.iter().map(|id| id.to_string()))
            .with_suggestion("solve the sketch again: its solution is of another sketch"),
        )
    };
    if let Some((point, curve)) = missing {
        return Err(unsolved(
            format!("point {point}, which curve {curve} is drawn from"),
            [point, curve],
        ));
    }
    let ids: Vec<&ElementId> = table.keys().copied().collect();
    let place: BTreeMap<&ElementId, usize> =
        ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let points: Vec<Xy> = table.values().copied().collect();
    let at = |id: &ElementId| place.get(id).copied().unwrap_or(0);

    let mut unbuilt = Vec::new();
    let mut curves = Vec::new();
    for l in lines {
        let (a, b) = (at(&l.from), at(&l.to));
        curves.push(ProfileCurve {
            id: &l.id,
            kind: CurveKind::Line,
            center: None,
            ends: Some([a, b]),
            shape: Shape::Line {
                a: points[a],
                b: points[b],
            },
        });
    }
    for c in circles {
        let Some(r) = solution.radius(&c.id) else {
            return Err(unsolved(
                format!("radius for circle {}", c.id),
                [&c.id, &c.center],
            ));
        };
        curves.push(ProfileCurve {
            id: &c.id,
            kind: CurveKind::Circle,
            center: Some(&c.center),
            ends: None,
            shape: Shape::Round {
                c: points[at(&c.center)],
                r,
                arc: None,
            },
        });
    }
    for a in arcs {
        let (c, s, e) = (at(&a.center), at(&a.start), at(&a.end));
        let Some([r, from, to]) = arc_from_points(points[c], points[s], points[e]) else {
            unbuilt.push((
                &a.id,
                Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "arc {}'s start and end are solved to one angle from its centre, so it sweeps nothing, or a whole turn",
                        a.id
                    ),
                )
                .with_feature(feature.as_str())
                .with_elements([&a.id, &a.center, &a.start, &a.end].map(|id| id.to_string()))
                .with_suggestion(
                    "move the arc's end round its centre from its start, or draw a circle",
                ),
            ));
            continue;
        };
        curves.push(ProfileCurve {
            id: &a.id,
            kind: CurveKind::Arc,
            center: Some(&a.center),
            ends: Some([s, e]),
            shape: Shape::Round {
                c: points[c],
                r,
                arc: Some(Arc {
                    start: points[s],
                    end: points[e],
                    from,
                    to,
                    built: [from, to].map(|angle| on_circle(points[c], r, angle)),
                }),
            },
        });
    }
    curves.sort_by(|a, b| a.id.cmp(b.id));
    Ok(Gathered {
        points,
        ids,
        curves,
        unbuilt,
    })
}

/// A curve with both its ends among ends that should be one point, so sharing one would
/// collapse it: its ID, its kind, and, for an arc, whether it sweeps past a half turn
/// ([`sweeps_past_half_turn`]), which decides the advice for it ([`collapsing_advice`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Collapsing<I> {
    pub(crate) id: I,
    pub(crate) kind: CurveKind,
    pub(crate) past_half_turn: bool,
}

/// Whether an arc about `c`, counter-clockwise from `s` to `e` as Silico's arcs run, sweeps
/// past a half turn: by the sign of the cross product of `s − c` and `e − c`, negative past
/// one, positive short of one. A product of zero is a sweep of exactly a half turn (the dot
/// product negative), which isn't past one, or ends on one ray from the centre (the dot
/// product positive), a whole turn or nothing, ends at one place, which is. No tolerance:
/// the signs as doubles compute them, the same on every platform.
pub(crate) fn sweeps_past_half_turn(c: Xy, s: Xy, e: Xy) -> bool {
    let (u, v) = (sub(s, c), sub(e, c));
    let turn = cross(u, v);
    turn < 0.0 || (turn == 0.0 && dot(u, v) > 0.0)
}

/// The advice for ends that should be one point where `collapsing`, in ID order, have both
/// their ends among them, so sharing one point would collapse each: first, those to be
/// lengthened, by noun and ID, joined by " and ", each line and each arc short of a half
/// turn, which lengthening moves its ends apart; then each arc past a half turn, named,
/// given the sketch gate's advice for an arc whose ends are one place, "draw a circle
/// instead, or open the arc" (lengthening it would make it overlap itself); then, those
/// done, the ends shared at one point, `share`; clauses apart by "; ". The profile's refusal
/// of those ends and `check`'s warning of them ([`crate::warnings`]) say it alike, each with
/// its own `share`.
pub(crate) fn collapsing_advice<I: std::fmt::Display>(
    collapsing: &[Collapsing<I>],
    share: &str,
) -> String {
    let mut lengthen = Vec::new();
    let mut arcs = Vec::new();
    for curve in collapsing {
        let id = &curve.id;
        match curve.kind {
            CurveKind::Line => lengthen.push(format!("line {id}")),
            CurveKind::Arc if curve.past_half_turn => {
                arcs.push(format!(
                    "for arc {id}, draw a circle instead, or open the arc"
                ));
            }
            CurveKind::Arc => lengthen.push(format!("arc {id}")),
            // A circle has no ends, so it's never among them: no advice for it.
            CurveKind::Circle => {}
        }
    }
    let lengthen = (!lengthen.is_empty()).then(|| format!("lengthen {}", lengthen.join(" and ")));
    lengthen
        .into_iter()
        .chain(arcs)
        .chain([format!("then {share}")])
        .collect::<Vec<_>>()
        .join("; ")
}

/// The points `of` names (indices into `points`), grouped: points `joined` (and so on,
/// through each other) together, each group in `of`'s order and the groups by their first,
/// singletons too. `joined` holds of no two points further apart along x than twice
/// [`LENGTH_TOLERANCE`]: the sweep compares only those nearer. Deterministic: nothing
/// depends on the order the sweep meets the points in. The profile's open ends that should
/// be one point (`touching`), and `check`'s ends FreeCAD would join
/// ([`crate::warnings`]), each by its own comparison.
pub(crate) fn one_place_groups(
    of: &[usize],
    points: &[Xy],
    joined: impl Fn(Xy, Xy) -> bool,
) -> Vec<Vec<usize>> {
    let mut by_x: Vec<usize> = (0..of.len()).collect();
    by_x.sort_by(|&a, &b| {
        points[of[a]][0]
            .total_cmp(&points[of[b]][0])
            .then(a.cmp(&b))
    });
    let mut parent: Vec<usize> = (0..of.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (k, &i) in by_x.iter().enumerate() {
        let p = points[of[i]];
        for &j in &by_x[k + 1..] {
            let q = points[of[j]];
            // Twice the tolerance: a pair this far apart along x is apart.
            if q[0] - p[0] > 2.0 * LENGTH_TOLERANCE {
                break;
            }
            if joined(p, q) {
                let (ri, rj) = (root(&mut parent, i), root(&mut parent, j));
                parent[ri.max(rj)] = ri.min(rj);
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, &p) in of.iter().enumerate() {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(p);
    }
    groups.into_values().collect()
}

/// How two curves meet away from the points they share.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Meeting {
    /// They cross: their lines or circles meet at a point on both, and pass through.
    Cross,
    /// They lie on one line or circle and run along each other.
    Overlap,
    /// They come within the tolerance of each other, at their nearest this far apart.
    Apart(f64),
    /// An end of one, `point`, not shared, is `distance` from the other; `of` is the curve
    /// it ends (0 the first of the pair, 1 the second). `built` when it's only where the
    /// kernel ends an arc that's that near, the point itself further than the tolerance.
    End {
        point: usize,
        of: usize,
        distance: f64,
        built: bool,
    },
}

/// A part of the sketch a meeting names: a curve or a point, by its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Curve(usize),
    Point(usize),
}

impl Meeting {
    /// What a meeting of curves `a` and `b` names: the two curves, and for an end near the
    /// other curve, the curve it ends first, then the other, then the end's point.
    fn parts(self, a: usize, b: usize) -> Vec<Part> {
        match self {
            Meeting::End { point, of, .. } => {
                let (end, other) = if of == 0 { (a, b) } else { (b, a) };
                vec![Part::Curve(end), Part::Curve(other), Part::Point(point)]
            }
            Meeting::Cross | Meeting::Overlap | Meeting::Apart(_) => {
                vec![Part::Curve(a), Part::Curve(b)]
            }
        }
    }
}

/// Every pair of curves that meets away from a point they share, by their places (in ID
/// order), with how: the first [`PROBLEMS_LISTED`] pairs, how many more there are, and the
/// parts those more name ([`Meeting::parts`]), which are at fault too.
/// Pairs are found by a sweep over bounding boxes, whose order can't change which.
fn meetings(
    curves: &[ProfileCurve<'_>],
    points: &[Xy],
    shared_as: &[usize],
) -> (BTreeMap<(usize, usize), Meeting>, u64, BTreeSet<Part>) {
    let bounds: Vec<[f64; 4]> = curves.iter().map(|c| c.shape.bounds()).collect();
    let mut by_x: Vec<usize> = (0..curves.len()).collect();
    by_x.sort_by(|&a, &b| bounds[a][0].total_cmp(&bounds[b][0]).then(a.cmp(&b)));
    // Boxes this far apart hold curves that are apart: a box is off by at most an ulp or so
    // of its coordinates, under 2.4e-10 within reach (1e6 mm), far inside the margin's 1e-7
    // to spare. That holds only within reach: near 2^28 mm an ulp is 6e-8.
    let margin = 2.0 * LENGTH_TOLERANCE;
    let mut kept: BTreeMap<(usize, usize), Meeting> = BTreeMap::new();
    let mut total = 0u64;
    // The parts of the meetings not kept, which are at fault too: at most every curve and
    // point, however many meetings there are.
    let mut unkept: BTreeSet<Part> = BTreeSet::new();
    for (k, &i) in by_x.iter().enumerate() {
        for &j in &by_x[k + 1..] {
            if bounds[j][0] > bounds[i][2] + margin {
                break;
            }
            if bounds[j][1] > bounds[i][3] + margin || bounds[i][1] > bounds[j][3] + margin {
                continue;
            }
            let (a, b) = (i.min(j), i.max(j));
            if let Some(how) = meeting(&curves[a], &curves[b], points, shared_as) {
                total += 1;
                let listed = kept.len() < PROBLEMS_LISTED
                    || kept
                        .last_key_value()
                        .is_some_and(|(&last, _)| (a, b) < last);
                if listed {
                    kept.insert((a, b), how);
                    if kept.len() > PROBLEMS_LISTED
                        && let Some(((c, d), dropped)) = kept.pop_last()
                    {
                        unkept.extend(dropped.parts(c, d));
                    }
                } else {
                    unkept.extend(how.parts(a, b));
                }
            }
        }
    }
    let unlisted = total - kept.len() as u64;
    (kept, unlisted, unkept)
}

/// How curves `a` and `b` meet away from the points they share, if they do (the
/// decision's predicate 1), said as what's to be moved: along each other, then an end of
/// one near the other, then a crossing, then how near they come. Ends share a point when
/// `shared_as` takes them as one.
/// - Sharing none, they meet if they come within the tolerance anywhere.
/// - Sharing one or two, they meet if their lines or circles cross again on both curves,
///   further than the tolerance from the shared points (a line, where it comes back out
///   of a circle it has dipped into deeper than the tolerance); if an end of either, not
///   shared, is within the tolerance of the other; or if they lie on one line or circle
///   and run along each other beyond the shared points. Near a shared point they may be
///   as close as tangent neighbours are.
fn meeting(
    a: &ProfileCurve<'_>,
    b: &ProfileCurve<'_>,
    points: &[Xy],
    shared_as: &[usize],
) -> Option<Meeting> {
    let ends = |c: &ProfileCurve<'_>| -> ([usize; 2], usize) {
        match c.ends {
            Some(e) => (e, 2),
            None => ([0; 2], 0),
        }
    };
    let ((ends_a, na), (ends_b, nb)) = (ends(a), ends(b));
    let (ends_a, ends_b) = (&ends_a[..na], &ends_b[..nb]);
    // The points they share, as `shared_as` takes them: two at most.
    let mut shared_points = [0usize; 2];
    let mut count = 0;
    for &p in ends_a {
        let s = shared_as[p];
        if ends_b.iter().any(|&q| shared_as[q] == s) && !shared_points[..count].contains(&s) {
            shared_points[count] = s;
            count += 1;
        }
    }
    let shared = &shared_points[..count];

    if let Some(gap) = along(&a.shape, &b.shape) {
        return Some(if gap == 0.0 {
            Meeting::Overlap
        } else {
            Meeting::Apart(gap)
        });
    }
    // The end nearest the other curve, of those within the tolerance of it; the first by
    // ID where two are as near. An arc's end is measured where it's drawn, and if that's
    // further than the tolerance, where the kernel ends the arc.
    let mut nearest: Option<Meeting> = None;
    for (of, ends, own, other) in [(0, ends_a, a, b), (1, ends_b, b, a)] {
        for (end, &p) in ends.iter().enumerate() {
            if shared.contains(&shared_as[p]) {
                continue;
            }
            let drawn = point_distance(points[p], &other.shape);
            let d = match built_end(&own.shape, end) {
                Some(at) if !touching(drawn) => point_distance(at, &other.shape),
                _ => drawn,
            };
            let nearer = match nearest {
                Some(Meeting::End {
                    point, distance, ..
                }) => d < distance || (d == distance && p < point),
                _ => true,
            };
            if touching(d) && nearer {
                nearest = Some(Meeting::End {
                    point: p,
                    of,
                    distance: d,
                    built: !touching(drawn),
                });
            }
        }
    }
    if nearest.is_some() {
        return nearest;
    }
    let crossed = if shared.is_empty() {
        cross_apart(&a.shape, &b.shape)
    } else {
        // Each curve's own ends at the shared points, and where the kernel ends an arc
        // there.
        let (mut at, mut built) = (Vec::new(), Vec::new());
        for c in [a, b] {
            for (end, &p) in c.ends.iter().flatten().enumerate() {
                if shared.contains(&shared_as[p]) {
                    at.push(points[p]);
                    built.extend(built_end(&c.shape, end));
                }
            }
        }
        cross_beside(&a.shape, &b.shape, &at, &built)
    };
    if crossed {
        return Some(Meeting::Cross);
    }
    if shared.is_empty() {
        let d = between(&a.shape, &b.shape);
        if touching(d) {
            return Some(Meeting::Apart(d));
        }
    }
    None
}

/// If the two curves lie on one line (each end of the shorter within the tolerance of the
/// longer's line) or one circle (centres and radii each within the tolerance) and share a
/// stretch longer than the tolerance, how far apart their lines or circles are at most:
/// 0 when they're exactly on one.
fn along(a: &Shape, b: &Shape) -> Option<f64> {
    match (*a, *b) {
        (Shape::Line { a: p, b: q }, Shape::Line { a: r, b: s }) => {
            let ((p, q), (r, s)) = if distance(r, s) > distance(p, q) {
                ((r, s), (p, q))
            } else {
                ((p, q), (r, s))
            };
            let u = sub(q, p);
            let length = distance(p, q);
            // Off the longer's line (exactly 0 for an end on it at either of its ends, or
            // on an axis), and along it from p.
            let off = |e: Xy| (cross(u, sub(e, p)) / length).abs();
            let at = |e: Xy| dot(u, sub(e, p)) / length;
            let gap = off(r).max(off(s));
            let (lo, hi) = (at(r).min(at(s)), at(r).max(at(s)));
            let shared = hi.min(length) - lo.max(0.0);
            (touching(gap) && !touching(shared)).then_some(gap)
        }
        (
            Shape::Round {
                c: c1,
                r: r1,
                arc: a1,
            },
            Shape::Round {
                c: c2,
                r: r2,
                arc: a2,
            },
        ) => {
            let (apart, radii) = (distance(c1, c2), (r1 - r2).abs());
            if !(touching(apart) && touching(radii)) {
                return None;
            }
            let sweep = |arc: Option<Arc>| arc.map_or((-PI, PI), |arc| (arc.from, arc.to));
            let ((f1, t1), (f2, t2)) = (sweep(a1), sweep(a2));
            let common: f64 = (-2..=2)
                .map(|k| {
                    let turn = f64::from(k) * TAU;
                    (t1.min(t2 + turn) - f1.max(f2 + turn)).max(0.0)
                })
                .sum();
            (!touching(r1.min(r2) * common)).then_some(apart + radii)
        }
        _ => None,
    }
}

/// Where the kernel ends a curve at its end `end` (0 its start, 1 its end), if that isn't
/// where the end is drawn: an arc's.
fn built_end(shape: &Shape, end: usize) -> Option<Xy> {
    match *shape {
        Shape::Round { arc: Some(arc), .. } => Some(arc.built[end]),
        _ => None,
    }
}

/// The distance from `p` to a curve: from an arc's ends where they're drawn and where the
/// kernel ends it, where `p` is off the arc.
fn point_distance(p: Xy, shape: &Shape) -> f64 {
    match *shape {
        Shape::Line { a, b } => point_segment_distance(p, a, b),
        Shape::Round { c, r, arc } => {
            let d = distance(c, p);
            match arc {
                Some(arc) if !(d > 0.0 && on_arc(c, &arc, p)) => {
                    let [start, end] = arc.built;
                    distance(p, arc.start)
                        .min(distance(p, arc.end))
                        .min(distance(p, start))
                        .min(distance(p, end))
                }
                _ => (d - r).abs(),
            }
        }
    }
}

/// The distance from `p` to the segment `a`–`b`: to whichever end is nearest where the
/// foot of `p` falls off the segment, measured from the end itself (so an end's distance
/// from an end is exactly theirs), and otherwise off the segment's line, by the cross
/// product.
fn point_segment_distance(p: Xy, a: Xy, b: Xy) -> f64 {
    let (u, w) = (sub(b, a), sub(p, a));
    let along = dot(w, u);
    if along <= 0.0 {
        distance(a, p)
    } else if along >= dot(u, u) {
        distance(b, p)
    } else {
        (cross(u, w) / distance(a, b)).abs()
    }
}

/// Whether `p`, a point of the arc's circle, is on the arc: counter-clockwise from its
/// start and clockwise from its end about `c`, by cross products. Which of the two rules
/// holds, between the ends or all but the rest of the turn, is the arc's sweep where its
/// ends are less than a quarter turn apart (it then turns almost nothing or almost a whole
/// circle, far from a half turn, and a cross product of its ends can round to 0, and
/// might round to the wrong sign), and the sign of their cross product near a half turn, where the sweep can
/// be π either side.
fn on_arc(c: Xy, arc: &Arc, p: Xy) -> bool {
    let (s, e, v) = (sub(arc.start, c), sub(arc.end, c), sub(p, c));
    let se = cross(s, e);
    let (sv, ve) = (cross(s, v), cross(v, e));
    // Less than a half turn: between the two.
    let minor = sv >= 0.0 && ve >= 0.0;
    // More: anywhere but strictly inside the rest of the turn, from end to start.
    let major = !(sv < 0.0 && ve < 0.0);
    if dot(s, e) > 0.0 {
        if arc.to - arc.from > PI { major } else { minor }
    } else if se > 0.0 {
        minor
    } else if se < 0.0 {
        major
    } else {
        // A half turn: the start's left.
        sv >= 0.0
    }
}

/// Whether `p`, a point of the round's circle, is on the round.
fn on_round(c: Xy, arc: Option<&Arc>, p: Xy) -> bool {
    arc.is_none_or(|arc| on_arc(c, arc, p))
}

/// The line through `p` and `q` against a circle about `c`: where the foot of the centre
/// is along it (p at 0, q at 1), the foot, and its distance from the centre.
fn foot(p: Xy, q: Xy, c: Xy) -> (f64, Xy, f64) {
    let u = sub(q, p);
    let t = dot(sub(c, p), u) / dot(u, u);
    let f = add(p, scale(u, t));
    (t, f, distance(f, c))
}

/// Where the segment `p`–`q` passes through the circle about `c` of radius `r`: the points
/// of its line on the circle (none for a tangent, which touches without passing through)
/// that are on the segment.
fn line_circle_crossings(p: Xy, q: Xy, c: Xy, r: f64) -> impl Iterator<Item = Xy> {
    let u = sub(q, p);
    let (t, _, d) = foot(p, q, c);
    // Half the chord, along the segment: none (NaN, on no segment) unless it passes
    // through.
    let h = if d < r {
        ((r - d) * (r + d)).sqrt() / dot(u, u).sqrt()
    } else {
        f64::NAN
    };
    [t - h, t + h]
        .into_iter()
        .filter(|t| (0.0..=1.0).contains(t))
        .map(move |t| add(p, scale(u, t)))
}

/// Whether two curves that share no point cross: two segments whose ends are each surely
/// on opposite sides of the other's line ([`side_of_line`]), or a line or a
/// circle passing through a circle at a point on both curves. A tangent, which touches
/// without passing through, is [`between`]'s.
fn cross_apart(a: &Shape, b: &Shape) -> bool {
    match (*a, *b) {
        (Shape::Line { a: p, b: q }, Shape::Line { a: r, b: s }) => {
            // Only sides rounding can't have chosen count: the ends of two sides on one
            // line, apart along it, are on it by rounding only, and their signs are
            // rounding's. Two that cross with an end too near the other's line to place
            // have met already: the crossing's stretch to that end passes the other's end
            // at most that end's distance from it, within the tolerance.
            side_of_line(p, q, r) * side_of_line(p, q, s) < 0
                && side_of_line(r, s, p) * side_of_line(r, s, q) < 0
        }
        (Shape::Line { a: p, b: q }, Shape::Round { c, r, arc })
        | (Shape::Round { c, r, arc }, Shape::Line { a: p, b: q }) => {
            line_circle_crossings(p, q, c, r).any(|x| on_round(c, arc.as_ref(), x))
        }
        (
            Shape::Round {
                c: c1,
                r: r1,
                arc: a1,
            },
            Shape::Round {
                c: c2,
                r: r2,
                arc: a2,
            },
        ) => circle_crossings(c1, r1, c2, r2)
            .any(|x| on_round(c1, a1.as_ref(), x) && on_round(c2, a2.as_ref(), x)),
    }
}

/// Where the circles about `c1` of radius `r1` and about `c2` of radius `r2` pass through
/// each other: none for circles apart, one inside the other, on one centre, or tangent.
fn circle_crossings(c1: Xy, r1: f64, c2: Xy, r2: f64) -> impl Iterator<Item = Xy> {
    let w = sub(c2, c1);
    let d = distance(c1, c2);
    let crossing = !(d == 0.0 || d >= r1 + r2 || d <= (r1 - r2).abs());
    let u = scale(w, 1.0 / d);
    // Along the line of centres from c1 to the chord through the crossings, and half the
    // chord.
    let along = (d + (r1 - r2) * (r1 + r2) / d) / 2.0;
    let half = ((r1 - along) * (r1 + along)).max(0.0).sqrt();
    let m = add(c1, scale(u, along));
    let across = [-u[1], u[0]];
    [-half, half]
        .into_iter()
        .filter(move |_| crossing)
        .map(move |k| add(m, scale(across, k)))
}

/// How near two curves that share no point and don't cross come between their ends (an
/// end's distance is the caller's): along the common normal, the line from a circle's
/// centre square to a segment, or the line of two circles' centres. Infinite for two
/// segments, which come nearest at an end.
fn between(a: &Shape, b: &Shape) -> f64 {
    match (*a, *b) {
        (Shape::Line { .. }, Shape::Line { .. }) => f64::INFINITY,
        (Shape::Line { a: p, b: q }, Shape::Round { c, r, arc })
        | (Shape::Round { c, r, arc }, Shape::Line { a: p, b: q }) => {
            let (t, f, d) = foot(p, q, c);
            if !(0.0..=1.0).contains(&t) || d == 0.0 {
                return f64::INFINITY;
            }
            let nearest = add(c, scale(sub(f, c), r / d));
            if on_round(c, arc.as_ref(), nearest) {
                (d - r).abs()
            } else {
                f64::INFINITY
            }
        }
        (
            Shape::Round {
                c: c1,
                r: r1,
                arc: a1,
            },
            Shape::Round {
                c: c2,
                r: r2,
                arc: a2,
            },
        ) => {
            let w = sub(c2, c1);
            let d = distance(c1, c2);
            if d == 0.0 {
                // On one centre: a circle and anything round on it are their radii apart,
                // all along the arc if one is (its ends' distances from the circle, the
                // caller's, can differ from that by an ulp of their own measure). Two arcs
                // are apart unless they share a stretch, which `along` has found first, or
                // an end comes near the other, which the caller has.
                return if a1.is_none() || a2.is_none() {
                    (r1 - r2).abs()
                } else {
                    f64::INFINITY
                };
            }
            let u = scale(w, 1.0 / d);
            let mut nearest = f64::INFINITY;
            for s1 in [1.0, -1.0] {
                for s2 in [1.0, -1.0] {
                    let (p1, p2) = (add(c1, scale(u, s1 * r1)), add(c2, scale(u, s2 * r2)));
                    if on_round(c1, a1.as_ref(), p1) && on_round(c2, a2.as_ref(), p2) {
                        nearest = nearest.min((s1 * r1 - d - s2 * r2).abs());
                    }
                }
            }
            nearest
        }
    }
}

/// Whether two curves that share points (each curve's own ends there, `at`, and where the
/// kernel ends an arc there, `built`) cross again, further than the tolerance from all of
/// those, at a point on both. Near a shared point they may be as close as tangent
/// neighbours are, and the point can be off a circle by the tolerance, so a line counts
/// only where it comes back out of a circle it has dipped into deeper than the tolerance:
/// before that the two run within the tolerance of each other, and where they cross
/// there is rounding's to say (a line tangent to an arc at an end drawn an ulp inside its
/// circle crosses it again √(2r·ulp) along). Two rounds cross at the shared point
/// mirrored in their line of centres. Two lines from one point meet again only along each
/// other, and two arcs of one circle only by running along each other ([`along`]'s).
fn cross_beside(a: &Shape, b: &Shape, at: &[Xy], built: &[Xy]) -> bool {
    let away = |x: Xy| at.iter().chain(built).all(|&s| !touching(distance(x, s)));
    match (*a, *b) {
        (Shape::Line { .. }, Shape::Line { .. }) => false,
        (Shape::Line { a: p0, b: q0 }, Shape::Round { c, r, arc })
        | (Shape::Round { c, r, arc }, Shape::Line { a: p0, b: q0 }) => {
            // From its shared end, `p`: where it comes back out of the circle, if it's
            // deeper than the tolerance in it somewhere before that. Its distance from the
            // centre is least at the centre's foot and grows away from it, so it's deepest
            // at the foot if that's ahead of `p`, and at `p` otherwise (deeper than the
            // tolerance only for an end taken as one point with the arc's, but not it).
            let (p, q) = if at.contains(&p0) { (p0, q0) } else { (q0, p0) };
            let u = sub(q, p);
            let (t, _, d) = foot(p, q, c);
            let deepest = distance(c, add(p, scale(u, t.max(0.0))));
            let out = t + ((r - d) * (r + d)).sqrt() / dot(u, u).sqrt();
            let x = add(p, scale(u, out));
            !touching(r - deepest)
                && (0.0..=1.0).contains(&out)
                && away(x)
                && on_round(c, arc.as_ref(), x)
        }
        (Shape::Round { c: c1, arc: a1, .. }, Shape::Round { c: c2, arc: a2, .. }) => {
            let Some(&p) = at.first() else {
                return false;
            };
            let d = sub(c2, c1);
            if dot(d, d) == 0.0 {
                return false;
            }
            // The circles' other crossing: the shared point mirrored in the line of
            // centres.
            let w = sub(p, c1);
            let x = sub(add(c1, scale(d, 2.0 * dot(w, d) / dot(d, d))), w);
            away(x) && on_round(c1, a1.as_ref(), x) && on_round(c2, a2.as_ref(), x)
        }
    }
}

/// A loop as walked: its curves (by place) and whether each is reversed, and its area
/// signed by the walk, as the request measures it.
struct Walked {
    edges: Vec<(usize, bool)>,
    area: f64,
}

/// The loops of a profile whose every point joins two curves: each from its curve with the
/// smallest ID, walked as that curve is drawn; a circle alone.
fn walk(curves: &[ProfileCurve<'_>], at_point: &[Vec<usize>]) -> Result<Vec<Walked>, Error> {
    let broken = || {
        Error::new(
            ErrorCode::Internal,
            "a profile's loop didn't close, though each of its points joins two curves",
        )
    };
    let mut seen = vec![false; curves.len()];
    let mut loops = Vec::new();
    for first in 0..curves.len() {
        if seen[first] {
            continue;
        }
        seen[first] = true;
        let mut edges = vec![(first, false)];
        if let Some([start, mut at]) = curves[first].ends {
            let mut current = first;
            while at != start {
                let next = at_point
                    .get(at)
                    .and_then(|there| there.iter().copied().find(|&c| c != current))
                    .ok_or_else(broken)?;
                if seen[next] {
                    return Err(broken());
                }
                seen[next] = true;
                let [from, to] = curves[next].ends.ok_or_else(broken)?;
                let reversed = from != at;
                at = if reversed { from } else { to };
                edges.push((next, reversed));
                current = next;
            }
        }
        let (area, _) = area_and_perimeter(&sent_loop(curves, &edges).ok_or_else(broken)?);
        loops.push(Walked { edges, area });
    }
    Ok(loops)
}

/// How many times the ray from `p` along +x crosses the loop, by the half-open rule
/// (an end counts as above the ray when it's above `p`); a round is split at its circle's
/// top and bottom so each piece runs one way in y.
fn crossings(p: Xy, curves: &[ProfileCurve<'_>], edges: &[(usize, bool)]) -> usize {
    crossings_of(p, edges.iter().map(|&(c, _)| curves[c].shape))
}

/// Whether `p` is inside the loop of `curves`, as the faces request takes them, or within
/// [`LENGTH_TOLERANCE`] of it.
pub(crate) fn encloses(p: Xy, curves: &[silico_protocol::Curve]) -> bool {
    use silico_protocol::Curve;
    let shape = |curve: &Curve| match *curve {
        Curve::Line { start, end } => Shape::Line { a: start, b: end },
        Curve::Circle { center, radius } => Shape::Round {
            c: center,
            r: radius,
            arc: None,
        },
        Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => {
            // Counter-clockwise from its lower angle, whichever way it's walked.
            let (from, to, a, b) = if end_angle > start_angle {
                (start_angle, end_angle, start, end)
            } else {
                (end_angle, start_angle, end, start)
            };
            Shape::Round {
                c: center,
                r: radius,
                arc: Some(Arc {
                    start: a,
                    end: b,
                    from,
                    to,
                    built: [a, b],
                }),
            }
        }
    };
    let on = curves
        .iter()
        .any(|curve| touching(point_distance(p, &shape(curve))));
    on || crossings_of(p, curves.iter().map(shape)) % 2 == 1
}

/// How many times the ray from `p` along +x crosses the curves ([`crossings`]).
fn crossings_of(p: Xy, shapes: impl Iterator<Item = Shape>) -> usize {
    let mut count = 0;
    let mut piece = |a: Xy, b: Xy, x: &dyn Fn() -> f64| {
        if (a[1] > p[1]) != (b[1] > p[1]) && x() > p[0] {
            count += 1;
        }
    };
    for shape in shapes {
        match shape {
            Shape::Line { a, b } => piece(a, b, &|| {
                a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
            }),
            Shape::Round { c, r, arc } => {
                let (top, bottom) = ([c[0], c[1] + r], [c[0], c[1] - r]);
                let dy = p[1] - c[1];
                let half = ((r - dy) * (r + dy)).max(0.0).sqrt();
                let right = || c[0] + half;
                let left = || c[0] - half;
                match arc {
                    None => {
                        piece(bottom, top, &right);
                        piece(top, bottom, &left);
                    }
                    Some(arc) => {
                        // The arc's cuts at the top (π/2 + 2kπ) and bottom (−π/2 + 2kπ)
                        // strictly inside it, from its start to its end.
                        let mut cuts = vec![(arc.from, arc.start)];
                        let mut k = ((arc.from - FRAC_PI_2) / PI).floor() + 1.0;
                        for _ in 0..4 {
                            let angle = FRAC_PI_2 + k * PI;
                            if angle >= arc.to {
                                break;
                            }
                            let at_top = (k as i64).rem_euclid(2) == 0;
                            cuts.push((angle, if at_top { top } else { bottom }));
                            k += 1.0;
                        }
                        cuts.push((arc.to, arc.end));
                        for pair in cuts.windows(2) {
                            if let [(a0, pa), (a1, pb)] = pair {
                                let side = libm::cos((a0 + a1) / 2.0) > 0.0;
                                piece(*pa, *pb, if side { &right } else { &left });
                            }
                        }
                    }
                }
            }
        }
    }
    count
}

/// The loops nested into regions: each loop's depth is how many loops hold one of its
/// points (a point on no other loop: none come within the tolerance of another once no
/// curves meet); a loop at even depth is a region's outer loop, counter-clockwise, and one
/// at odd depth a hole, clockwise, of the loop just around it.
fn regions(
    curves: &[ProfileCurve<'_>],
    ids: &[&ElementId],
    loops: &[Walked],
    plane: Plane,
) -> Result<Profile, Error> {
    let bounds: Vec<[f64; 4]> = loops
        .iter()
        .map(|l| {
            l.edges.iter().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |b, &(c, _)| {
                    let e = curves[c].shape.bounds();
                    [
                        b[0].min(e[0]),
                        b[1].min(e[1]),
                        b[2].max(e[2]),
                        b[3].max(e[3]),
                    ]
                },
            )
        })
        .collect();
    // One point of each loop: its first curve's start, or a circle's (cx + r, cy).
    let probe = |l: &Walked| -> Xy {
        let Some(&(c, _)) = l.edges.first() else {
            return [0.0, 0.0];
        };
        match curves[c].shape {
            Shape::Line { a, .. } => a,
            Shape::Round { arc: Some(arc), .. } => arc.start,
            Shape::Round { c, r, arc: None } => [c[0] + r, c[1]],
        }
    };
    // The loops around each loop, in order.
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); loops.len()];
    for (j, inner) in loops.iter().enumerate() {
        let p = probe(inner);
        for (i, outer) in loops.iter().enumerate() {
            let b = bounds[i];
            if i == j || p[0] < b[0] || p[0] > b[2] || p[1] < b[1] || p[1] > b[3] {
                continue;
            }
            if crossings(p, curves, &outer.edges) % 2 == 1 {
                around[j].push(i);
            }
        }
    }
    let depth: Vec<usize> = around.iter().map(Vec::len).collect();
    // The loop just around each loop, by depth among the loops around it (not every loop at that
    // depth, since separate outlines share depths): loops that don't meet (rule 5 refuses
    // any that do) are disjoint or nested, so the m loops around one are nested in each
    // other, at depths 0 to m - 1, and the innermost is the one at depth m - 1. That rests
    // only on the crossings' parity, so no areas are compared. (Areas would tie only if
    // rounding closed the band, at least 1e-7 wide, between two nested loops; a worst-case
    // bound keeps it open with 6% to spare at a kilometre, and none for a loop that
    // spirals. FreeCAD's Bullseye compares sizes instead: it sorts by squared box diagonal
    // with a tie tolerance, and a hole sorted before its container is lost; see the port note.)
    let parent: Vec<Option<usize>> = around
        .iter()
        .zip(&depth)
        .map(|(out, &d)| out.iter().copied().find(|&k| depth[k] + 1 == d))
        .collect();

    let oriented = |l: &Walked, outer: bool| -> Result<Loop, Error> {
        let mut walked = l.edges.clone();
        if (l.area > 0.0) != outer {
            // Walked the other way, still from the first curve.
            if let Some((first, rest)) = walked.split_first_mut() {
                rest.reverse();
                for e in std::iter::once(first).chain(rest.iter_mut()) {
                    e.1 = !e.1;
                }
            }
        }
        // Measured as the request will measure what it's sent.
        let sent = sent_loop(curves, &walked).ok_or_else(|| {
            Error::new(
                ErrorCode::Internal,
                "a profile's loop has a curve it can't send",
            )
        })?;
        let (area, perimeter) = (loop_area(&sent, outer), area_and_perimeter(&sent).1);
        let edges = walked
            .iter()
            .zip(sent)
            .map(|(&(c, reversed), sent)| {
                let curve = &curves[c];
                Edge {
                    curve: curve.id.clone(),
                    kind: curve.kind,
                    center: curve.center.cloned(),
                    ends: curve.ends.map(|[a, b]| {
                        let (a, b) = (ids[a].clone(), ids[b].clone());
                        if reversed { [b, a] } else { [a, b] }
                    }),
                    reversed,
                    sent,
                }
            })
            .collect();
        Ok(Loop {
            curves: edges,
            area,
            perimeter,
        })
    };

    // Loops are in their first curves' order, which is ID order, so regions and holes
    // come out in it too.
    let mut index_of_region: BTreeMap<usize, usize> = BTreeMap::new();
    let mut regions = Vec::new();
    for (i, l) in loops.iter().enumerate() {
        if depth[i].is_multiple_of(2) {
            index_of_region.insert(i, regions.len());
            regions.push(Region {
                outer: oriented(l, true)?,
                holes: Vec::new(),
                depth: depth[i],
            });
        }
    }
    for (i, l) in loops.iter().enumerate() {
        if depth[i].is_multiple_of(2) {
            continue;
        }
        let region = parent[i]
            .and_then(|k| index_of_region.get(&k))
            .and_then(|&r| regions.get_mut(r))
            .ok_or_else(|| {
                Error::new(
                    ErrorCode::Internal,
                    "a hole of a profile has no outer loop just around it",
                )
                .with_elements(l.edges.iter().map(|&(c, _)| curves[c].id.to_string()))
            })?;
        region.holes.push(oriented(l, false)?);
    }
    Ok(Profile { plane, regions })
}

/// A loop's part in its region: the outline, whose area counts, or a hole, whose area is
/// taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopRole {
    Outer,
    Hole,
}

/// The area and the centre of area of a profile's loops, each its curves as the faces request
/// takes them ([`Edge::sent`], or [`sent`] of a read's curves) and its part in its region:
/// each measured exactly by the request's own measure (`silico_protocol::area_moments`), about
/// a point of its own, then all about the first's, so a profile far from its sketch's origin,
/// or a loop far from the others, keeps the precision its own size has. However the measure
/// runs a loop (a lone circle counter-clockwise, a hole or not), it counts by its part: an
/// outline's area added, a hole's taken away. None where the area isn't above 0 or the
/// centre isn't finite. What the pattern read's anchor and the app's pad arrows are both
/// placed at.
pub fn area_centre<C: AsRef<[silico_protocol::Curve]>>(
    loops: impl IntoIterator<Item = (C, LoopRole)>,
) -> Option<(f64, [f64; 2])> {
    let mut about: Option<[f64; 2]> = None;
    let (mut area, mut moment) = (0.0, [0.0, 0.0]);
    for (curves, role) in loops {
        let measured = silico_protocol::area_moments(curves.as_ref());
        let here = *about.get_or_insert(measured.about);
        let shift = [measured.about[0] - here[0], measured.about[1] - here[1]];
        let role = match role {
            LoopRole::Outer => 1.0,
            LoopRole::Hole => -1.0,
        };
        let sense = role * measured.area.signum();
        area += sense * measured.area;
        moment = [
            moment[0] + sense * (measured.moment[0] + shift[0] * measured.area),
            moment[1] + sense * (measured.moment[1] + shift[1] * measured.area),
        ];
    }
    let about = about?;
    let centre = [about[0] + moment[0] / area, about[1] + moment[1] / area];
    (area > 0.0 && centre.iter().all(|c| c.is_finite())).then_some((area, centre))
}

impl Profile {
    /// Its area and centre of area ([`area_centre`]), each region's outline counted and its
    /// holes taken away; none for a profile of no area.
    pub fn area_centre(&self) -> Option<(f64, [f64; 2])> {
        area_centre(self.regions.iter().flat_map(|region| {
            std::iter::once((region.outer.sent(), LoopRole::Outer)).chain(
                region
                    .holes
                    .iter()
                    .map(|hole| (hole.sent(), LoopRole::Hole)),
            )
        }))
    }

    /// The profile as the kernel's faces request takes it (`KernelRequest::make_faces`), on
    /// `plane`, the sketch's plane as the rebuild resolved it (an origin plane's, or a face's
    /// frame): its regions in order, each loop's curves as walked ([`Edge::sent`]), outer
    /// loops counter-clockwise and holes clockwise, exactly as the profile measured them.
    pub fn faces(&self, plane: silico_protocol::SketchPlane) -> silico_protocol::FaceRegions {
        silico_protocol::FaceRegions {
            plane,
            regions: self
                .regions
                .iter()
                .map(|r| silico_protocol::Region {
                    outer: r.outer.sent(),
                    holes: r.holes.iter().map(Loop::sent).collect(),
                })
                .collect(),
        }
    }
}

/// The most a path may turn where two of its curves meet, in radians: well above a solved
/// tangency's residue, and far below OCCT's 1e-2 rad (`Angmin`), at which `MakePipeShell`
/// starts treating a joint as a corner (docs/ports/sweep.md, section 7).
pub const PATH_JOINT_TOLERANCE: f64 = 1e-6;

/// A sweep's path: a sketch's non-construction curves as one chain (docs/ports/sweep.md,
/// section 7, *The path*), smooth where its curves meet.
#[derive(Debug, Clone, PartialEq)]
pub struct Chain {
    /// The sketch's plane, as its document writes it.
    pub plane: Plane,
    /// Its curves in walking order, each starting where the one before ends: a closed
    /// chain's from its point with the least ID, along the curve there with the smaller
    /// ID (a circle alone, its one curve); an open chain's from its end with the least ID.
    pub curves: Vec<Edge>,
    /// Whether it's a loop. An open chain has two ends.
    pub closed: bool,
}

impl Chain {
    /// Its points in walking order, each curve's start, and an open chain's last end after
    /// them; none for a circle.
    pub fn points(&self) -> Vec<&ElementId> {
        let starts = self
            .curves
            .iter()
            .filter_map(|e| e.ends.as_ref().map(|[a, _]| a));
        let last = (!self.closed)
            .then(|| {
                self.curves
                    .last()
                    .and_then(|e| e.ends.as_ref().map(|[_, b]| b))
            })
            .flatten();
        starts.chain(last).collect()
    }
}

/// Where a curve sent as the request takes it heads at its start, or at its end if
/// `at_end`, as a unit vector; none for a circle, or a curve of no length.
pub(crate) fn heading(curve: &silico_protocol::Curve, at_end: bool) -> Option<Xy> {
    use silico_protocol::Curve;
    let direction = match *curve {
        Curve::Line { start, end } => sub(end, start),
        Curve::Arc {
            start_angle,
            end_angle,
            ..
        } => {
            let angle = if at_end { end_angle } else { start_angle };
            let (sin, cos) = (libm::sin(angle), libm::cos(angle));
            // Counter-clockwise when its angles increase, as the request builds it.
            if end_angle > start_angle {
                [-sin, cos]
            } else {
                [sin, -cos]
            }
        }
        Curve::Circle { .. } => return None,
    };
    let length = dot(direction, direction).sqrt();
    (length > 0.0).then(|| scale(direction, 1.0 / length))
}

/// The angle between two unit headings, in radians, from 0 to π.
pub(crate) fn turn_between(a: Xy, b: Xy) -> f64 {
    libm::atan2(cross(a, b).abs(), dot(a, b))
}

/// `sketch`'s non-construction curves, the sketch `feature` names, read as a sweep's path
/// from `solution`, its solve: one chain, open or closed, smooth where its curves meet; or
/// why they make none, as `invalid_input` errors naming the feature and the elements at
/// fault: no curve, a curve the request can't build, ends that should be one point, a
/// point where three or more curves meet, curves meeting away from a point they share
/// (each as a profile's are), the chain in pieces, and a corner.
pub fn chain(
    feature: &FeatureId,
    sketch: &Sketch,
    solution: &SketchSolution,
) -> Result<Chain, Refused> {
    let _span = tracing::debug_span!("path", feature = feature.as_str()).entered();
    let refuse = |message: String, elements: Vec<String>, suggestion: &str| {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(feature.as_str())
            .with_elements(elements)
            .with_suggestion(suggestion)
    };
    let Joined {
        ids,
        curves,
        at_point,
    } = joined(feature, sketch, solution, Reading::Path)?;
    let broken = || {
        Refused::of(
            Error::new(
                ErrorCode::Internal,
                "a path's chain didn't walk, though no point joins more than two curves",
            )
            .with_feature(feature.as_str()),
        )
    };

    // The pieces: curves joined through the points they share, each piece by its curves in
    // ID order, the pieces by their first curves.
    let mut piece_of: Vec<Option<usize>> = vec![None; curves.len()];
    let mut pieces: Vec<Vec<usize>> = Vec::new();
    for first in 0..curves.len() {
        if piece_of[first].is_some() {
            continue;
        }
        let piece = pieces.len();
        let mut members = vec![first];
        piece_of[first] = Some(piece);
        let mut next = 0;
        while let Some(&c) = members.get(next) {
            next += 1;
            for end in curves[c].ends.into_iter().flatten() {
                for &other in &at_point[end] {
                    if piece_of[other].is_none() {
                        piece_of[other] = Some(piece);
                        members.push(other);
                    }
                }
            }
        }
        members.sort_unstable();
        pieces.push(members);
    }
    if pieces.len() > 1 {
        // Each piece by its curves, the first [`PROBLEMS_LISTED`] curves in all named and
        // the rest counted, so a sketch of many curves apart gives a message of bounded size.
        let mut budget = PROBLEMS_LISTED;
        let mut named: Vec<String> = Vec::new();
        for piece in &pieces {
            if budget == 0 {
                break;
            }
            let shown = piece.len().min(budget);
            budget -= shown;
            let mut text = piece
                .iter()
                .take(shown)
                .map(|&c| curves[c].named())
                .collect::<Vec<_>>()
                .join(", ");
            if piece.len() > shown {
                text.push_str(&format!(", and {} more", piece.len() - shown));
            }
            named.push(text);
        }
        match pieces.len() - named.len() {
            0 => {}
            1 => named.push("and 1 more piece".to_owned()),
            more => named.push(format!("and {more} more pieces")),
        }
        let elements = pieces
            .iter()
            .flatten()
            .map(|&c| curves[c].id.to_string())
            .collect();
        return Err(Refused::of(refuse(
            format!(
                "the path is in {} pieces ({}): a path is one chain of curves, each ending where the next starts",
                pieces.len(),
                named.join("; ")
            ),
            elements,
            "join the pieces end to end, or make all but one construction geometry",
        )));
    }

    // The walk: from the end with the least ID, or, closed, from the point with the least
    // ID along its curve with the smaller ID.
    let ends: Vec<usize> = (0..at_point.len())
        .filter(|&p| at_point[p].len() == 1)
        .collect();
    let closed = ends.is_empty();
    let start = match ends.first() {
        Some(&p) => Some(p),
        None => (0..at_point.len()).find(|&p| !at_point[p].is_empty()),
    };
    let mut walked: Vec<(usize, bool)> = Vec::with_capacity(curves.len());
    match start {
        // A circle alone: no points of its own.
        None => walked.push((0, false)),
        Some(start) => {
            let mut at = start;
            let mut previous = None;
            while let Some(next) = at_point[at]
                .iter()
                .copied()
                .filter(|&c| Some(c) != previous)
                .min()
            {
                if walked.len() == curves.len() {
                    break;
                }
                let [from, to] = curves[next].ends.ok_or_else(broken)?;
                let reversed = from != at;
                walked.push((next, reversed));
                at = if reversed { from } else { to };
                previous = Some(next);
                if at == start {
                    break;
                }
            }
        }
    }
    if walked.len() != curves.len() {
        return Err(broken());
    }
    let edges: Vec<Edge> = walked
        .iter()
        .map(|&(c, reversed)| {
            let curve = &curves[c];
            sent(curve.drawn(), reversed).map(|sent| Edge {
                curve: curve.id.clone(),
                kind: curve.kind,
                center: curve.center.cloned(),
                ends: curve.ends.map(|[a, b]| {
                    let (a, b) = (ids[a].clone(), ids[b].clone());
                    if reversed { [b, a] } else { [a, b] }
                }),
                reversed,
                sent,
            })
        })
        .collect::<Option<_>>()
        .ok_or_else(broken)?;

    // Corners: where two curves meet with headings more than the tolerance apart.
    let mut found = Found::default();
    let joints = if closed {
        edges.len()
    } else {
        edges.len().saturating_sub(1)
    };
    for k in 0..joints {
        let (before, after) = (&edges[k], &edges[(k + 1) % edges.len()]);
        let (Some(into), Some(out_of)) = (heading(&before.sent, true), heading(&after.sent, false))
        else {
            continue;
        };
        let turn = turn_between(into, out_of);
        if turn > PATH_JOINT_TOLERANCE {
            let Some([_, point]) = &before.ends else {
                continue;
            };
            let elements = vec![
                point.to_string(),
                before.curve.to_string(),
                after.curve.to_string(),
            ];
            found.add(elements, |elements| {
                refuse(
                    format!(
                        "the path turns {} rad at point {point}, from {} {} to {} {}: a path's curves meet smoothly, their directions within {} rad",
                        format_number(turn),
                        before.kind.noun(),
                        before.curve,
                        after.kind.noun(),
                        after.curve,
                        format_number(PATH_JOINT_TOLERANCE)
                    ),
                    elements,
                    "round the corner with a sketch fillet, or make the curves tangent there",
                )
            });
        }
    }
    found.into_result()?;
    Ok(Chain {
        plane: sketch.plane.clone(),
        curves: edges,
        closed,
    })
}

#[cfg(test)]
mod tests {
    use super::sweeps_past_half_turn;

    #[test]
    fn an_arc_sweeps_past_a_half_turn_by_its_ends_cross_product_from_its_centre() {
        // Counter-clockwise from (1, 0): to (1, 1), an eighth of a turn (the cross product
        // and the dot product both 1), and to (0, 1), a quarter turn, short of a half; to
        // (0, −1), three quarters, past one; to (−1, 0), exactly a half turn (the cross
        // product 0, the dot product −1), not past one; to (2, 0), on the start's ray (the
        // cross product 0, the dot product 2), ends at one place, as a whole turn, past one.
        let c = [0.0, 0.0];
        let s = [1.0, 0.0];
        assert!(!sweeps_past_half_turn(c, s, [1.0, 1.0]));
        assert!(!sweeps_past_half_turn(c, s, [0.0, 1.0]));
        assert!(sweeps_past_half_turn(c, s, [0.0, -1.0]));
        assert!(!sweeps_past_half_turn(c, s, [-1.0, 0.0]));
        assert!(sweeps_past_half_turn(c, s, [2.0, 0.0]));
        // About (10, 10): the same, the ends moved with it.
        let c = [10.0, 10.0];
        assert!(!sweeps_past_half_turn(c, [11.0, 10.0], [10.0, 11.0]));
        assert!(sweeps_past_half_turn(c, [11.0, 10.0], [10.0, 9.0]));
    }

    #[test]
    fn a_quarter_turn_whose_products_underflow_to_zero_is_short_of_a_half_turn() {
        // Counter-clockwise from (1e-170, 0) to (0, 1e-170) about the origin: a quarter
        // turn, short of a half. Both products are 0 as doubles: the cross product,
        // 1e-170 · 1e-170 = 1e-340, is below the least subnormal (about 4.9e-324), and the
        // dot product is 1e-170 · 0 + 0 · 1e-170. Neither negative nor positive, so not past.
        let (c, s, e) = ([0.0, 0.0], [1e-170, 0.0], [0.0, 1e-170]);
        assert_eq!(1e-170_f64 * 1e-170, 0.0);
        assert!(!sweeps_past_half_turn(c, s, e));
    }
}
