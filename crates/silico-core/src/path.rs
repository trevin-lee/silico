//! A sweep's path placed against its profile (docs/ports/sweep.md, section 7, *The path*,
//! decisions 3 to 6): where it starts, whether the profile carried along it stays clear of
//! each arc's axis (`follow`) or never turns back toward its own plane (`fixed`), and where
//! along it the kernel must find the profile's loops. Each rule is exact on lines and arcs,
//! as `tests/determinism/check-sweep-hand.py` has it, so the core refuses what OCCT would
//! build wrong before the kernel is asked.

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::vec3::{cross, dot, norm, normalize, sub};
use silico_protocol::{
    Curve, LENGTH_TOLERANCE, SketchPlane, SweepOrientation, SweepPath, format_number,
};

use crate::document::{ElementId, ElementKind as SketchKind, FeatureId, PROBLEMS_LISTED, Sketch};
use crate::kernel::ElementKind;
use crate::naming::Name;
use crate::profile::{
    Chain, Edge, PATH_JOINT_TOLERANCE, Refused, Region, encloses, heading, turn_between,
};
use crate::{Error, ErrorCode};

/// How far a path's curve end may lie from the profile's plane and still be where OCCT
/// places a loop (`IntTol`, GeomFill_SectionPlacement.cxx:375).
pub const PLANE_SNAP: f64 = 1e-5;

/// The rules' tolerance on a direction's component, and on a reach relative to an arc's
/// radius (or 1 mm, if that's larger): `check-sweep-hand.py`'s.
pub const RULE_TOLERANCE: f64 = 1e-9;

/// A path ready for the kernel: its curves from where the sweep starts, and where along it,
/// from its first point, the profile's loops must be placed; and the chain's curves as the
/// sweep walks them (`edges[k]` sent as `path.curves[k]`), whose IDs name what the sweep
/// makes (§3).
#[derive(Debug, Clone, PartialEq)]
pub struct Placed {
    pub path: SweepPath,
    pub placement: f64,
    pub edges: Vec<Edge>,
}

/// The sweep feature placing a path, and the sketches its profile and path are drawn in:
/// every element a refusal lists is named in its own sketch (`s.sketch.Edge.<id>`), so a
/// profile's line and a path's arc in one refusal, or two sketches of the same IDs, are never
/// confused.
#[derive(Debug, Clone, Copy)]
pub struct Sweeping<'a> {
    pub feature: &'a FeatureId,
    pub profile: &'a FeatureId,
    pub path: &'a FeatureId,
}

impl Sweeping<'_> {
    fn named(sketch: &FeatureId, kind: ElementKind, id: &ElementId) -> String {
        Name::Sketch {
            feature: sketch.clone(),
            kind,
            id: id.clone(),
        }
        .to_string()
    }

    /// A curve of the path, by its name.
    fn path_curve(&self, id: &ElementId) -> String {
        Self::named(self.path, ElementKind::Edge, id)
    }

    /// A point of the path, by its name.
    fn path_point(&self, id: &ElementId) -> String {
        Self::named(self.path, ElementKind::Vertex, id)
    }

    /// A curve of the profile, by its name.
    fn profile_curve(&self, id: &ElementId) -> String {
        Self::named(self.profile, ElementKind::Edge, id)
    }

    /// A point of the profile, by its name.
    fn profile_point(&self, id: &ElementId) -> String {
        Self::named(self.profile, ElementKind::Vertex, id)
    }
}

type Xyz = [f64; 3];

fn add(a: Xyz, b: Xyz) -> Xyz {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: Xyz, k: f64) -> Xyz {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// `v` turned `angle` about the unit `axis` through the origin (Rodrigues).
fn rotate(v: Xyz, axis: Xyz, angle: f64) -> Xyz {
    let (sin, cos) = (libm::sin(angle), libm::cos(angle));
    add(
        add(scale(v, cos), scale(cross(axis, v), sin)),
        scale(axis, dot(axis, v) * (1.0 - cos)),
    )
}

/// A path's or a profile's curves in model space: their sketch's plane.
#[derive(Debug, Clone, Copy)]
struct Placing {
    plane: SketchPlane,
}

impl Placing {
    fn point(self, p: [f64; 2]) -> Xyz {
        self.plane.place(p)
    }

    fn direction(self, d: [f64; 2]) -> Xyz {
        add(
            scale(self.plane.x_axis(), d[0]),
            scale(self.plane.y_axis(), d[1]),
        )
    }

    /// The axis an arc turns about: the plane's normal, or against it for one turning
    /// clockwise.
    fn turning(self, curve: &Curve) -> Xyz {
        match *curve {
            Curve::Arc {
                start_angle,
                end_angle,
                ..
            } if end_angle < start_angle => scale(self.plane.normal(), -1.0),
            _ => self.plane.normal(),
        }
    }
}

/// Whether a curve has a length, finite and above 0.
fn has_length(curve: &Curve) -> bool {
    let l = length(curve);
    l.is_finite() && l > 0.0
}

/// A curve's length, as the request measures it.
fn length(curve: &Curve) -> f64 {
    match *curve {
        Curve::Line { start, end } => {
            let d = [end[0] - start[0], end[1] - start[1]];
            libm::hypot(d[0], d[1])
        }
        Curve::Arc {
            radius,
            start_angle,
            end_angle,
            ..
        } => radius * (end_angle - start_angle).abs(),
        Curve::Circle { radius, .. } => radius * std::f64::consts::TAU,
    }
}

/// The point `s` along a curve from its start (a circle's at angle 0).
fn point_at(curve: &Curve, s: f64) -> [f64; 2] {
    match *curve {
        Curve::Line { start, end } => {
            let l = length(curve);
            let t = if l > 0.0 { s / l } else { 0.0 };
            [
                start[0] + (end[0] - start[0]) * t,
                start[1] + (end[1] - start[1]) * t,
            ]
        }
        Curve::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            ..
        } => {
            let sign = if end_angle > start_angle { 1.0 } else { -1.0 };
            let (sin, cos) = (
                libm::sin(start_angle + sign * s / radius),
                libm::cos(start_angle + sign * s / radius),
            );
            [center[0] + radius * cos, center[1] + radius * sin]
        }
        Curve::Circle { center, radius } => {
            let (sin, cos) = (libm::sin(s / radius), libm::cos(s / radius));
            [center[0] + radius * cos, center[1] + radius * sin]
        }
    }
}

/// A curve's unit heading `s` along it.
fn heading_at(curve: &Curve, s: f64) -> [f64; 2] {
    match *curve {
        Curve::Line { .. } => heading(curve, false).unwrap_or([0.0, 0.0]),
        Curve::Arc {
            radius,
            start_angle,
            end_angle,
            ..
        } => {
            let sign = if end_angle > start_angle { 1.0 } else { -1.0 };
            let (sin, cos) = (
                libm::sin(start_angle + sign * s / radius),
                libm::cos(start_angle + sign * s / radius),
            );
            [-sign * sin, sign * cos]
        }
        Curve::Circle { radius, .. } => {
            let (sin, cos) = (libm::sin(s / radius), libm::cos(s / radius));
            [-sin, cos]
        }
    }
}

/// A path's curve walked the other way: its ends swapped, and its curve sent end first.
fn walked_back(edge: &Edge) -> Edge {
    Edge {
        ends: edge.ends.clone().map(|[a, b]| [b, a]),
        reversed: !edge.reversed,
        sent: reversed(&edge.sent),
        ..edge.clone()
    }
}

/// A curve walked the other way.
fn reversed(curve: &Curve) -> Curve {
    match *curve {
        Curve::Line { start, end } => Curve::Line {
            start: end,
            end: start,
        },
        Curve::Arc {
            center,
            start,
            end,
            radius,
            start_angle,
            end_angle,
        } => Curve::Arc {
            center,
            start: end,
            end: start,
            radius,
            start_angle: end_angle,
            end_angle: start_angle,
        },
        circle @ Curve::Circle { .. } => circle,
    }
}

/// Where a path meets the profile's plane: on curve `curve`, `along` it from its start.
#[derive(Debug, Clone, Copy)]
struct Meeting {
    curve: usize,
    along: f64,
}

/// The profile's plane, and its unit normal.
#[derive(Debug, Clone, Copy)]
struct ProfilePlane {
    plane: SketchPlane,
    normal: Xyz,
}

impl ProfilePlane {
    fn of(plane: SketchPlane) -> Self {
        ProfilePlane {
            plane,
            normal: normalize(plane.normal()),
        }
    }

    /// `p`'s signed distance from the plane, along its normal.
    fn height(self, p: Xyz) -> f64 {
        dot(sub(p, self.plane.origin()), self.normal)
    }

    /// `p` in the plane's own coordinates.
    fn local(self, p: Xyz) -> [f64; 2] {
        let d = sub(p, self.plane.origin());
        [dot(d, self.plane.x_axis()), dot(d, self.plane.y_axis())]
    }
}

/// Every point where `curve`, placed by `placing`, meets the profile's plane: lines by
/// their heights at their ends, arcs and circles by the heights' sinusoid along them. A curve
/// lying in the plane, every point within the length tolerance of it, meets it all along:
/// at its ends, and where it passes nearest `centre`.
fn meetings_of(curve: &Curve, placing: Placing, plane: ProfilePlane, centre: Xyz) -> Vec<f64> {
    let l = length(curve);
    match *curve {
        Curve::Line { start, end } => {
            let (h0, h1) = (
                plane.height(placing.point(start)),
                plane.height(placing.point(end)),
            );
            if h0.abs() <= LENGTH_TOLERANCE && h1.abs() <= LENGTH_TOLERANCE {
                let (a, b) = (placing.point(start), placing.point(end));
                let along = dot(sub(centre, a), sub(b, a)) / (l * l).max(f64::MIN_POSITIVE);
                let nearest = along.clamp(0.0, 1.0) * l;
                let mut found = vec![0.0, nearest, l];
                found.dedup();
                return found;
            }
            // A crossing within the length tolerance past an end is the end's: a joint's two
            // curves, one ending at the sketch's point and the other at its own, may put it
            // a rounding either side of the plane.
            let t = h0 / (h0 - h1);
            let slack = LENGTH_TOLERANCE / l;
            if (-slack..=1.0 + slack).contains(&t) {
                vec![t.clamp(0.0, 1.0) * l]
            } else {
                Vec::new()
            }
        }
        Curve::Arc { center, radius, .. } | Curve::Circle { center, radius } => {
            let c = placing.point(center);
            let e = sub(placing.point(point_at(curve, 0.0)), c);
            let f = cross(placing.turning(curve), e);
            // h(φ) = n · (c − O) + cos φ (n · e) + sin φ (n · f), φ from the start.
            let (p, q, h) = (dot(plane.normal, e), dot(plane.normal, f), plane.height(c));
            let amp = libm::hypot(p, q);
            if amp <= LENGTH_TOLERANCE && h.abs() <= LENGTH_TOLERANCE {
                let toward = sub(centre, c);
                let nearest = libm::atan2(dot(toward, f), dot(toward, e))
                    .rem_euclid(std::f64::consts::TAU)
                    * radius;
                let mut found: Vec<f64> =
                    [0.0, nearest, l].into_iter().filter(|&s| s <= l).collect();
                found.sort_by(f64::total_cmp);
                found.dedup();
                return found;
            }
            if amp == 0.0 || h.abs() > amp {
                return Vec::new();
            }
            let delta = libm::atan2(q, p);
            let spread = libm::acos(-h / amp);
            let tau = std::f64::consts::TAU;
            let mut found: Vec<f64> = [delta + spread, delta - spread]
                .into_iter()
                .filter_map(|phi| {
                    // As a line's, a crossing within the length tolerance past an end.
                    let s = phi.rem_euclid(tau) * radius;
                    if s <= l {
                        Some(s)
                    } else if s <= l + LENGTH_TOLERANCE {
                        Some(l)
                    } else if tau * radius - s <= LENGTH_TOLERANCE {
                        Some(0.0)
                    } else {
                        None
                    }
                })
                .collect();
            found.sort_by(f64::total_cmp);
            found.dedup();
            found
        }
    }
}

/// The path's curves and points placed in model space, its meetings with the profile's
/// plane, and the profile's outline in its own plane.
struct Scene<'a> {
    sweeping: Sweeping<'a>,
    /// The path's curves as the walk from the sweep's start takes them.
    edges: Vec<Edge>,
    placing: Placing,
    plane: ProfilePlane,
    /// The outer loop's curves as `encloses` takes them: `outer_edges`' own, in order.
    outer: Vec<Curve>,
    /// The outer loop's curves, for their names.
    outer_edges: &'a [Edge],
    /// The outer loop's centre, as OCCT weighs a loop's crossings ([`occt_centre`]).
    centre: Xyz,
}

impl Scene<'_> {
    /// A refusal of the path: `invalid_input`, its parameter `path`.
    fn refuse(&self, message: String, elements: Vec<String>, suggestion: &str) -> Error {
        self.refused("path", message, elements, suggestion)
    }

    /// A refusal of the path swept `fixed`: its parameter `orientation`, which sweeping it
    /// following the path would take.
    fn refuse_fixed(&self, message: String, elements: Vec<String>, suggestion: &str) -> Error {
        self.refused("orientation", message, elements, suggestion)
    }

    fn refused(
        &self,
        parameter: &str,
        message: String,
        elements: Vec<String>,
        suggestion: &str,
    ) -> Error {
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(self.sweeping.feature.as_str())
            .with_parameter(parameter)
            .with_elements(elements)
            .with_suggestion(suggestion)
    }

    fn point(&self, curve: usize, along: f64) -> Xyz {
        self.placing.point(point_at(&self.edges[curve].sent, along))
    }

    fn heading(&self, curve: usize, along: f64) -> Xyz {
        self.placing
            .direction(heading_at(&self.edges[curve].sent, along))
    }

    /// Whether `p`, on the profile's plane, is inside its outer loop or on it.
    fn inside(&self, p: Xyz) -> bool {
        encloses(self.plane.local(p), &self.outer)
    }

    /// The heading's component along the profile's normal: whether the path crosses the
    /// plane there, or runs along it.
    fn leaves(&self, curve: usize, along: f64) -> bool {
        dot(self.heading(curve, along), self.plane.normal).abs() > RULE_TOLERANCE
    }

    fn start_of(&self, curve: usize) -> Option<&ElementId> {
        self.edges[curve].ends.as_ref().map(|[a, _]| a)
    }

    fn end_of(&self, curve: usize) -> Option<&ElementId> {
        self.edges[curve].ends.as_ref().map(|[_, b]| b)
    }

    fn named(&self, curve: usize) -> String {
        let edge = &self.edges[curve];
        format!("{} {}", edge.kind.noun(), edge.curve)
    }
}

/// Where OCCT centres a loop on `plane` as it weighs where to place it
/// (GeomFill_SectionPlacement.cxx:192–339): a lone circle's centre; any other loop made one
/// B-spline (BRepFill_SectionPlacement.cxx:112–150), the mean of ten points on each of its
/// spans, at the tenths of the span's parameter from its start (`GeomLib::AxeOfInertia`'s
/// barycentre). A line is one span, uniform along it; an arc is ⌊1.2 θ / π⌋ + 1 equal spans
/// of its turn θ, each a rational quadratic of weights 1, cos α, 1 over its half-turn α
/// (Convert_ConicToBSplineCurve.cxx:282, `Convert_TgtThetaOver2`, `GeomConvert`'s and
/// `GeomConvert_CompCurveToBSplineCurve`'s default). The concatenation scales each curve's
/// parameter linearly, which moves no sample; but it removes each joining knot it can
/// (GeomConvert_CompCurveToBSplineCurve.cxx:240–248), so two lines in line may be one span
/// ([`occt_spans`]). Given its spans, the sum is the same whichever span it starts from and
/// whichever way they're walked, as each span's samples move by its chord, which sum to
/// nothing round a loop; but which joints are removed depends on both, since the seam's
/// never is, and on which curves come before each joint.
fn occt_centre(outer: &[Curve], plane: SketchPlane) -> [f64; 2] {
    if let [Curve::Circle { center, .. }] = outer {
        return *center;
    }
    let outer = occt_spans(outer, plane);
    let mut sum = [0.0, 0.0];
    let mut count = 0u32;
    let mut take = |p: [f64; 2]| {
        sum = [sum[0] + p[0], sum[1] + p[1]];
        count += 1;
    };
    let tenths = (0..10u32).map(|j| f64::from(j) / 10.0);
    for curve in &outer {
        match *curve {
            Curve::Line { start, end } => {
                for u in tenths.clone() {
                    take([
                        start[0] + (end[0] - start[0]) * u,
                        start[1] + (end[1] - start[1]) * u,
                    ]);
                }
            }
            Curve::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ..
            } => {
                let turn = end_angle - start_angle;
                let mut spans = 1u32;
                while f64::from(spans) <= 1.2 * turn.abs() / std::f64::consts::PI {
                    spans += 1;
                }
                let half = turn / (2.0 * f64::from(spans));
                let weight = libm::cos(half);
                let unit = |angle: f64| [libm::cos(angle), libm::sin(angle)];
                for k in 0..spans {
                    let from = start_angle + 2.0 * half * f64::from(k);
                    let (p0, p1, p2) = (unit(from), unit(from + half), unit(from + 2.0 * half));
                    for u in tenths.clone() {
                        let (b0, b1, b2) = ((1.0 - u) * (1.0 - u), 2.0 * u * (1.0 - u), u * u);
                        let den = b0 + b1 * weight + b2;
                        take([
                            center[0] + radius * (b0 * p0[0] + b1 * p1[0] + b2 * p2[0]) / den,
                            center[1] + radius * (b0 * p0[1] + b1 * p1[1] + b2 * p2[1]) / den,
                        ]);
                    }
                }
            }
            Curve::Circle { center, .. } => take(center),
        }
    }
    let n = f64::from(count.max(1));
    [sum[0] / n, sum[1] / n]
}

/// A loop's curves on `plane` as OCCT's one B-spline of them has its spans: the wire's
/// edges added in turn, each after the last, and the last before the first, since it meets
/// both (`GeomConvert_CompCurveToBSplineCurve::Add`, `After` false), each joining knot
/// removed where the curve keeps its shape to the edges' 1e-7 without it
/// (`Geom_BSplineCurve::RemoveKnot`). Two lines meeting in line may lose their knot; a line
/// and an arc, or two arcs, keep theirs, as an arc's weights, 1 at its ends and below 1
/// inside, make it no one polynomial with what it meets (but for an arc turning so little
/// it's all but a line, which this doesn't model). The joint between the last two edges is
/// the B-spline's seam, never a knot, so its lines stay two spans. The B-spline is of degree
/// 1 until an arc is added, a polyline whose knots are removed once each ([`in_line`]); from
/// then on of degree 2, its lines' knots removed twice, each test reading the poles and
/// knots the last left ([`Run`]). The last edge, added before the first, meets a span with
/// its own poles, a polyline's or an arc's, never a run's.
fn occt_spans(outer: &[Curve], plane: SketchPlane) -> Vec<Curve> {
    let n = outer.len();
    let mut spans: Vec<Curve> = Vec::with_capacity(n);
    let mut quadratic = false;
    let mut run: Option<Run> = None;
    for (i, &curve) in outer.iter().enumerate() {
        let Curve::Line { start, end } = curve else {
            quadratic = true;
            run = None;
            spans.push(curve);
            continue;
        };
        if i + 1 == n {
            spans.push(curve);
            break;
        }
        let (s, e, l) = (plane.place(start), plane.place(end), length(&curve));
        let joined = match run.as_mut() {
            Some(run) => run.joined(e, l),
            None if quadratic => {
                run = Some(Run::new(s, e, l));
                false
            }
            None => spans
                .last()
                .is_some_and(|last| in_line(last, &curve, plane)),
        };
        match spans.last_mut() {
            Some(Curve::Line { end: last, .. }) if joined => *last = end,
            _ => spans.push(curve),
        }
    }
    if spans.len() > 1
        && let (Some(&last), Some(&first)) = (spans.last(), spans.first())
        && let (Curve::Line { start, end: joint }, Curve::Line { end, .. }) = (last, first)
    {
        let joined = if quadratic {
            let place = |p| plane.place(p);
            Run::new(place(start), place(joint), length(&last)).joined(place(end), length(&first))
        } else {
            in_line(&last, &first, plane)
        };
        if joined {
            spans[0] = Curve::Line { start, end };
            spans.pop();
        }
    }
    spans
}

/// Whether lines `a` then `b` on `plane`, as OCCT's B-spline of degree 1 has them, lose
/// their knot (`RemoveKnot`, `AntiBoorScheme`'s one-pole case, BSplCLib.cxx:1105–1121):
/// the joint where the one line from `a`'s start to `b`'s end would be as far along as `a`
/// is long, each coordinate of their model space points to the 1e-7 apart, as OCCT tests.
fn in_line(a: &Curve, b: &Curve, plane: SketchPlane) -> bool {
    let (Curve::Line { start, end: joint }, Curve::Line { end, .. }) = (*a, *b) else {
        return false;
    };
    let x = length(b) / (length(a) + length(b));
    let (s, j, e) = (plane.place(start), plane.place(joint), plane.place(end));
    near(blend(s, e, x), j)
}

/// Whether model space points `p` and `q` are the same to OCCT's 1e-7, coordinate by
/// coordinate, as `AntiBoorScheme` compares them.
fn near(p: [f64; 3], q: [f64; 3]) -> bool {
    (0..3).all(|k| (p[k] - q[k]).abs() <= LENGTH_TOLERANCE)
}

/// `x p + (1 − x) q`.
fn blend(p: [f64; 3], q: [f64; 3], x: f64) -> [f64; 3] {
    std::array::from_fn(|k| x * p[k] + (1.0 - x) * q[k])
}

/// Lines in a row as OCCT's B-spline of degree 2 holds them, from a knot it keeps whole (an
/// arc's end, or a fresh line's start): its knots, each line's parameter its length (OCCT
/// scales each to the speed of what it follows, which in a row of lines is one speed), their
/// multiplicities, the ends 3, and its poles in model space. Each line is added after the
/// last, its joint a knot of multiplicity 2, and the knot removed as far as `RemoveKnot`
/// removes it, once and then again (GeomConvert_CompCurveToBSplineCurve.cxx:240–248): what
/// one removal leaves, a pole averaged off the line or a knot left at 1, is what the next
/// joint is tested against, as OCCT tests it.
struct Run {
    knots: Vec<f64>,
    multiplicities: Vec<usize>,
    poles: Vec<[f64; 3]>,
}

impl Run {
    /// The line from `s` to `e`, `length` long, raised to degree 2: its ends and their
    /// midpoint.
    fn new(s: [f64; 3], e: [f64; 3], length: f64) -> Self {
        Run {
            knots: vec![0.0, length],
            multiplicities: vec![3, 3],
            poles: vec![s, blend(s, e, 0.5), e],
        }
    }

    /// The index of the first pole of the span that knot `k` starts (`BSplCLib::PoleIndex`).
    fn pole_index(&self, k: usize) -> usize {
        self.multiplicities
            .iter()
            .take(k + 1)
            .sum::<usize>()
            .saturating_sub(3)
    }

    /// The line from the run's end to `e`, `length` long, added after it, and whether its
    /// joint's knot is removed entirely, the two lines one span (BSplCLib.cxx:1092–1172,
    /// `AntiBoorScheme`, with `RemoveKnot`'s knots and poles, :2316–2410).
    fn joined(&mut self, e: [f64; 3], length: f64) -> bool {
        let (Some(&j), Some(&end)) = (self.poles.last(), self.knots.last()) else {
            return false;
        };
        if let Some(m) = self.multiplicities.last_mut() {
            *m = 2;
        }
        self.knots.push(end + length);
        self.multiplicities.push(3);
        self.poles.extend([blend(j, e, 0.5), e]);
        let k = self.knots.len() - 2;
        let (before, at, after) = (self.knots[k - 1], self.knots[k], self.knots[k + 1]);
        // 2 → 1: the joint's pole where its neighbours, with the knots each side, put it;
        // removed, they stay.
        let p = self.pole_index(k - 1) + 1;
        let x = (after - at) / (after - before);
        if !near(
            blend(self.poles[p], self.poles[p + 2], x),
            self.poles[p + 1],
        ) {
            return false;
        }
        self.poles.remove(p + 1);
        self.multiplicities[k] = 1;
        // 1 → 0: the pole each side's knots and outer pole put between the two inner poles,
        // the same from both sides; the span before reaching back past its own start where
        // that knot is left at 1. The line just added ends the run, its end 3.
        let p = self.pole_index(k - 1);
        let reach = if self.multiplicities[k - 1] >= 2 {
            before
        } else {
            self.knots[k - 2]
        };
        let (x1, x2) = (
            (after - at) / (after - reach),
            (after - at) / (after - before),
        );
        let [outer_before, q1, q2, outer_after] = [p, p + 1, p + 2, p + 3].map(|i| self.poles[i]);
        let left: [f64; 3] = std::array::from_fn(|c| (q1[c] - x1 * outer_before[c]) / (1.0 - x1));
        let right: [f64; 3] = std::array::from_fn(|c| (q2[c] - (1.0 - x2) * outer_after[c]) / x2);
        if !near(left, right) {
            return false;
        }
        self.poles[p + 1] = blend(left, right, 0.5);
        self.poles.remove(p + 2);
        self.knots.remove(k);
        self.multiplicities.remove(k);
        true
    }
}

/// What the gate refuses of `sketch`, sketch `path`, as the path of sweep `label` (a `word`,
/// `sweep` or `sweep cut`), from its text alone (docs/ports/sweep.md, §7, the gate's table),
/// every one at once: no curve but construction; a point three or more of its curves meet
/// at, a branch; and its curves in more than one piece, by the points they share. Each an
/// `invalid_input` error naming the feature and its `path`, and the points at fault, each in
/// the path's sketch (`s.sketch.Vertex.<id>`), the first [`PROBLEMS_LISTED`] and their
/// total: a branch's points; for pieces, each piece's ends (its points on one curve), or,
/// for a piece with none (a loop, a circle), its curve with the least ID. Whether the curves
/// as solved meet where they share no point, and how they turn where they meet, is the
/// rebuild's (`profile::chain`, [`place`]).
pub fn gate_refusals(word: &str, label: &str, path: &FeatureId, sketch: &Sketch) -> Vec<Error> {
    let refuse = |message: String, elements: Vec<String>, suggestion: String| {
        let total = elements.len() as u64;
        Error::new(ErrorCode::InvalidInput, message)
            .with_feature(label)
            .with_parameter("path")
            .with_elements(elements.into_iter().take(PROBLEMS_LISTED))
            .with_elements_total(total)
            .with_suggestion(suggestion)
    };
    let point = |id: &ElementId| Sweeping::named(path, ElementKind::Vertex, id);
    let curve = |id: &ElementId| Sweeping::named(path, ElementKind::Edge, id);
    // Its curves that aren't construction, by ID, each with its ends (none for a circle).
    let mut curves: Vec<(&ElementId, Option<[&ElementId; 2]>)> = sketch
        .lines
        .iter()
        .filter(|l| !l.construction)
        .map(|l| (&l.id, Some([&l.from, &l.to])))
        .chain(
            sketch
                .arcs
                .iter()
                .filter(|a| !a.construction)
                .map(|a| (&a.id, Some([&a.start, &a.end]))),
        )
        .chain(
            sketch
                .circles
                .iter()
                .filter(|c| !c.construction)
                .map(|c| (&c.id, None)),
        )
        .collect();
    curves.sort_by(|a, b| a.0.cmp(b.0));
    if curves.is_empty() {
        return vec![refuse(
            format!(
                "{word} {label}'s path, sketch {path}, has no curve but construction: a path is its sketch's curves that aren't construction"
            ),
            Vec::new(),
            format!("draw the path in sketch {path}, or switch its curves from construction"),
        )];
    }
    // How many curve ends each point is, and which curves it joins.
    let mut at: BTreeMap<&ElementId, Vec<usize>> = BTreeMap::new();
    for (c, (_, ends)) in curves.iter().enumerate() {
        for end in ends.iter().flatten() {
            at.entry(end).or_default().push(c);
        }
    }
    let mut refusals = Vec::new();
    let branches: Vec<String> = at
        .iter()
        .filter(|(_, joined)| joined.len() >= 3)
        .map(|(id, _)| point(id))
        .collect();
    if !branches.is_empty() {
        let points: Vec<String> = at
            .iter()
            .filter(|(_, joined)| joined.len() >= 3)
            .map(|(id, _)| id.to_string())
            .collect();
        refusals.push(refuse(
            format!(
                "{word} {label}'s path, sketch {path}, branches at point{} {}, where three or more curves meet: a path is one chain of curves",
                if points.len() == 1 { "" } else { "s" },
                listed(&points)
            ),
            branches,
            "remove the curves that aren't the path, or make them construction, so one chain is left"
                .to_owned(),
        ));
    }
    // The pieces: the curves joined through the points they share, each piece by its curve
    // with the least ID (curves are in ID order).
    let mut piece: Vec<usize> = (0..curves.len()).collect();
    let root = |piece: &mut Vec<usize>, mut c: usize| {
        while piece[c] != c {
            piece[c] = piece[piece[c]];
            c = piece[c];
        }
        c
    };
    for joined in at.values() {
        for pair in joined.windows(2) {
            let (a, b) = (root(&mut piece, pair[0]), root(&mut piece, pair[1]));
            if a != b {
                let (low, high) = (a.min(b), a.max(b));
                piece[high] = low;
            }
        }
    }
    let roots: Vec<usize> = (0..curves.len()).map(|c| root(&mut piece, c)).collect();
    let firsts: BTreeSet<usize> = roots.iter().copied().collect();
    if firsts.len() > 1 {
        // Each piece's ends, in one pass over the points (in ID order), so the check takes
        // time in proportion to the path's curves however many pieces it's in.
        let mut ends: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (id, joined) in &at {
            if let [only] = joined.as_slice() {
                ends.entry(roots[*only]).or_default().push(point(id));
            }
        }
        let mut elements = Vec::new();
        for &first in &firsts {
            match ends.remove(&first) {
                Some(piece_ends) => elements.extend(piece_ends),
                None => elements.push(curve(curves[first].0)),
            }
        }
        refusals.push(refuse(
            format!(
                "{word} {label}'s path, sketch {path}, is in {} pieces that share no point: a path is one chain of curves",
                firsts.len()
            ),
            elements,
            "join the pieces end to end, or make the curves that aren't the path construction"
                .to_owned(),
        ));
    }
    refusals
}

/// `a`, `a and b`, `a, b, and c`, the first [`PROBLEMS_LISTED`], and how many more.
fn listed(items: &[String]) -> String {
    let shown: Vec<&str> = items
        .iter()
        .take(PROBLEMS_LISTED)
        .map(String::as_str)
        .collect();
    let more = items.len().saturating_sub(PROBLEMS_LISTED);
    let mut text = match shown.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    };
    if more > 0 {
        text.push_str(&format!(", and {more} more"));
    }
    text
}

/// Why sketch `sketch`, `sweeping`'s path, makes no path: `refused`, `profile::chain`'s
/// refusals, as one error, `invalid_input` (or the first other code among them), naming
/// the feature (a `word`, `sweep` or `sweep cut`) and its `path`, every refusal's message in
/// its cause, and the elements at fault each in the path's sketch, as a sketch feature's
/// profile refusals are worded (`sweep::unprofiled`).
pub fn unchained(sweeping: Sweeping<'_>, word: &str, sketch: &Sketch, refused: &Refused) -> Error {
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
        crate::worker::SILICO_BUG.to_owned()
    } else {
        format!(
            "fix sketch {} where the cause says, or follow another sketch",
            sweeping.path
        )
    };
    // Each element in the path's sketch: a point a vertex, a curve an edge.
    let kinds: BTreeMap<&str, (&ElementId, SketchKind)> = sketch
        .elements()
        .map(|(id, kind)| (id.as_str(), (id, kind)))
        .collect();
    let elements: Vec<String> = refused
        .elements()
        .into_iter()
        .map(|text| match kinds.get(text.as_str()) {
            Some(&(id, SketchKind::Point)) => sweeping.path_point(id),
            Some(&(id, SketchKind::Line | SketchKind::Circle | SketchKind::Arc)) => {
                sweeping.path_curve(id)
            }
            Some((_, SketchKind::Constraint)) | None => text,
        })
        .collect();
    Error::new(
        code,
        format!(
            "{word} {} follows sketch {}, which makes no path ({count})",
            sweeping.feature, sweeping.path
        ),
    )
    .with_feature(sweeping.feature.as_str())
    .with_parameter("path")
    .with_elements(elements)
    .with_elements_total(refused.elements_total())
    .with_cause(cause)
    .with_suggestion(suggestion)
}

/// `chain`, a sweep's path on `path_plane` (its sketch's plane, resolved), placed against
/// `region`, the profile's one region on `profile_plane`, to be swept as `orientation`
/// says: its curves from where the sweep starts, and where the profile's loops must be
/// placed; or why it can't be swept, an `invalid_input` error naming `sweeping`'s feature
/// and the elements at fault, each in its own sketch ([`Sweeping`]).
pub fn place(
    sweeping: Sweeping<'_>,
    chain: &Chain,
    path_plane: SketchPlane,
    profile_plane: SketchPlane,
    region: &Region,
    orientation: SweepOrientation,
) -> Result<Placed, Error> {
    let feature = sweeping.feature;
    let _span = tracing::debug_span!("path_place", feature = feature.as_str()).entered();
    if chain.curves.is_empty() {
        return Err(Error::new(
            ErrorCode::Internal,
            "a sweep's path was placed with no curves".to_owned(),
        )
        .with_feature(feature.as_str()));
    }
    // The rules below read curves as `profile::chain` and `profile::profile` make them: each
    // of some length, so no arc's two angles are one, and an outer loop of one curve a
    // circle. A curve of no length, or none finite, or an outer loop of one curve but not a
    // circle, is refused here; the rest of what they guarantee, a chain's curves end to end
    // and smooth at each joint, is read as given.
    let outer_curves = &region.outer.curves;
    if chain
        .curves
        .iter()
        .chain(outer_curves)
        .any(|e| !has_length(&e.sent))
        || outer_curves.is_empty()
        || matches!(outer_curves.as_slice(), [e] if !matches!(e.sent, Curve::Circle { .. }))
    {
        return Err(Error::new(
            ErrorCode::Internal,
            "a sweep's path was placed with a curve of no length, or a profile whose outer loop is one curve but not a circle".to_owned(),
        )
        .with_feature(feature.as_str()));
    }
    let plane = ProfilePlane::of(profile_plane);
    let outer = region.outer.sent();
    let centre = profile_plane.place(occt_centre(&outer, profile_plane));
    let mut scene = Scene {
        sweeping,
        edges: chain.curves.clone(),
        placing: Placing { plane: path_plane },
        plane,
        outer,
        outer_edges: &region.outer.curves,
        centre,
    };
    let placement = if chain.closed {
        if orientation == SweepOrientation::Fixed {
            return Err(scene.refuse_fixed(
                "a closed path can't be swept fixed: the profile, never turning, would come back over the space it swept".to_owned(),
                chain
                    .curves
                    .iter()
                    .map(|e| sweeping.path_curve(&e.curve))
                    .collect(),
                "sweep it following the path, or open the path",
            ));
        }
        closed_placement(&scene)?
    } else {
        open_start(&mut scene)?;
        (0, 0.0, 0.0)
    };
    let (curve, along, placement) = placement;
    match orientation {
        SweepOrientation::Follow => clear_of_axes(&scene, curve, along)?,
        SweepOrientation::Fixed => never_turns_back(&scene)?,
    }
    Ok(Placed {
        path: SweepPath {
            plane: path_plane,
            curves: scene.edges.iter().map(|e| e.sent).collect(),
        },
        placement,
        edges: scene.edges,
    })
}

/// An open path's start (decision 3): the end on the profile's plane, leaving it; of two,
/// the one inside the profile's outer loop or on it. Walks the path from it.
fn open_start(scene: &mut Scene<'_>) -> Result<(), Error> {
    let last = scene.edges.len() - 1;
    let ends = [
        (0, 0.0, scene.start_of(0)),
        (last, length(&scene.edges[last].sent), scene.end_of(last)),
    ];
    let heights: Vec<f64> = ends
        .iter()
        .map(|&(c, s, _)| scene.plane.height(scene.point(c, s)))
        .collect();
    let on: Vec<bool> = heights
        .iter()
        .map(|h| h.abs() <= LENGTH_TOLERANCE)
        .collect();
    let name = |i: usize| ends[i].2.map(|id| id.to_string()).unwrap_or_default();
    let named = || -> Vec<String> {
        ends.iter()
            .filter_map(|end| end.2.map(|id| scene.sweeping.path_point(id)))
            .collect()
    };
    let start = match (on[0], on[1]) {
        (false, false) => {
            return Err(scene.refuse(
                format!(
                    "the path doesn't start on the profile's plane: its ends, points {} and {}, are {} mm and {} mm from it",
                    name(0),
                    name(1),
                    format_number(heights[0].abs()),
                    format_number(heights[1].abs())
                ),
                named(),
                "move one end of the path onto the profile's plane",
            ));
        }
        (true, false) => 0,
        (false, true) => 1,
        (true, true) => {
            let inside: Vec<bool> = ends
                .iter()
                .map(|&(c, s, _)| scene.inside(scene.point(c, s)))
                .collect();
            match (inside[0], inside[1]) {
                (true, false) => 0,
                (false, true) => 1,
                (both, _) => {
                    return Err(scene.refuse(
                        format!(
                            "both ends of the path, points {} and {}, lie on the profile's plane and {} inside the profile, so it isn't clear which the sweep starts from",
                            name(0),
                            name(1),
                            if both { "both" } else { "neither" }
                        ),
                        named(),
                        "move the end the sweep shouldn't start from off the profile's plane",
                    ));
                }
            }
        }
    };
    if start == 1 {
        scene.edges = scene.edges.iter().rev().map(walked_back).collect();
    }
    if !scene.leaves(0, 0.0) {
        let start = scene.start_of(0);
        let point = start.map(|id| id.to_string()).unwrap_or_default();
        let mut elements: Vec<String> = start
            .map(|id| scene.sweeping.path_point(id))
            .into_iter()
            .collect();
        elements.push(scene.sweeping.path_curve(&scene.edges[0].curve));
        return Err(scene.refuse(
            format!(
                "the path starts along the profile's plane at point {point}, so it would sweep the profile edge on"
            ),
            elements,
            "start the path leaving the profile's plane",
        ));
    }
    Ok(())
}

/// A closed path's placement: the one point where it meets the profile's plane inside the
/// profile's outer loop or on it, crossing it, as a distance along the path from its first
/// point, the joint or the crossing OCCT would take there (`IntTol`'s snap).
fn closed_placement(scene: &Scene<'_>) -> Result<(usize, f64, f64), Error> {
    let lengths: Vec<f64> = scene.edges.iter().map(|e| length(&e.sent)).collect();
    let total: f64 = lengths.iter().sum();
    let mut before = 0.0;
    let mut met: Vec<(Meeting, f64)> = Vec::new();
    for (c, curve) in scene.edges.iter().map(|e| &e.sent).enumerate() {
        for along in meetings_of(curve, scene.placing, scene.plane, scene.centre) {
            let at = before + along;
            // A joint is met by the curves on both sides of it: once. Each may find it up to
            // the length tolerance past its own end (`meetings_of`), on either side, so two
            // finds within twice that are one.
            let seen = met.iter().any(|&(_, m)| {
                let apart = (m - at).abs();
                apart <= 2.0 * LENGTH_TOLERANCE || (total - apart).abs() <= 2.0 * LENGTH_TOLERANCE
            });
            if !seen {
                met.push((Meeting { curve: c, along }, at));
            }
        }
        before += lengths[c];
    }
    let inside: Vec<(Meeting, f64)> = met
        .into_iter()
        .filter(|&(m, _)| scene.inside(scene.point(m.curve, m.along)))
        .collect();
    let elements: Vec<String> = scene
        .edges
        .iter()
        .map(|e| scene.sweeping.path_curve(&e.curve))
        .collect();
    let [(meeting, _)] = inside.as_slice() else {
        return Err(scene.refuse(
            if inside.is_empty() {
                "the closed path doesn't meet the profile's plane inside the profile".to_owned()
            } else {
                format!(
                    "the closed path meets the profile's plane at {} points inside the profile, so it isn't clear where the sweep starts",
                    inside.len()
                )
            },
            elements,
            "make the path cross the profile's plane once, inside the profile",
        ));
    };
    if !scene.leaves(meeting.curve, meeting.along) {
        return Err(scene.refuse(
            format!(
                "the closed path touches the profile's plane inside the profile on {}, running along it, so it would sweep the profile edge on",
                scene.named(meeting.curve)
            ),
            elements,
            "make the path cross the profile's plane there",
        ));
    }
    // OCCT's pick on the crossing's curve: each end within the snap of the plane, the start
    // first, and then each crossing, each taking the place where strictly nearer the loop's
    // centre.
    let c = meeting.curve;
    let curve_length = lengths[c];
    let near = |along: f64| norm(sub(scene.point(c, along), scene.centre));
    let mut pick: Option<(f64, f64)> = None;
    let mut weigh = |along: f64| {
        let d = near(along);
        if pick.is_none_or(|(_, best)| d < best) {
            pick = Some((along, d));
        }
    };
    for along in [0.0, curve_length] {
        if scene.plane.height(scene.point(c, along)).abs() <= PLANE_SNAP {
            weigh(along);
        }
    }
    for along in meetings_of(
        &scene.edges[c].sent,
        scene.placing,
        scene.plane,
        scene.centre,
    ) {
        weigh(along);
    }
    let along = pick.map_or(meeting.along, |(along, _)| along);
    // The snap can move the placement off the crossing to the curve's end, a joint just off
    // the plane: the path must leave the plane there too.
    if !scene.leaves(c, along) {
        let point = if along == 0.0 {
            scene.start_of(c)
        } else if along == curve_length {
            scene.end_of(c)
        } else {
            None
        };
        let at = point.map_or(String::new(), |id| format!(" at point {id}"));
        let mut elements: Vec<String> = point
            .iter()
            .map(|id| scene.sweeping.path_point(id))
            .collect();
        elements.push(scene.sweeping.path_curve(&scene.edges[c].curve));
        return Err(scene.refuse(
            format!(
                "the closed path would be placed on {}{at}, {} mm from the profile's plane, as OCCT places it, and the path runs along the plane there, so it would sweep the profile edge on",
                scene.named(c),
                format_number(scene.plane.height(scene.point(c, along)).abs()),
            ),
            elements,
            "make the path cross the profile's plane farther from its joints, or more steeply",
        ));
    }
    let start: f64 = lengths[..c].iter().sum();
    Ok((c, along, start + along))
}

/// The profile carried along the path, `follow` (decision 6): along each arc it stays on
/// the path's side of the arc's axis, touching it only at a smooth point of its outline,
/// never along an edge or at a corner (`check-sweep-hand.py`'s `reaches_past_axis`). The
/// sweep starts `along` its path's curve `curve`, where `leaves` found it leaving the plane.
fn clear_of_axes(scene: &Scene<'_>, curve: usize, along: f64) -> Result<(), Error> {
    // The walk from the placement, once round a closed path, as (curve, from, to) pieces: the
    // rest of its curve, or from the next curve's start where it's its curve's end, then each
    // curve in turn. Mid-curve, its curve's part before it isn't carried over: along an arc
    // the profile keeps to its axis as it is anywhere on it. At its curve's end, that curve
    // is carried last, whole.
    let lengths: Vec<f64> = scene.edges.iter().map(|e| length(&e.sent)).collect();
    let n = lengths.len();
    let (first, from) = if along < lengths[curve] {
        (curve, along)
    } else {
        ((curve + 1) % n, 0.0)
    };
    let mut pieces: Vec<(usize, f64, f64)> = vec![(first, from, lengths[first])];
    for k in 1..n {
        let c = (first + k) % n;
        pieces.push((c, 0.0, lengths[c]));
    }
    // The way the path leaves the plane there: the heading `leaves` took, so never along it.
    let start_heading = scene.heading(curve, along);
    let n0 = if dot(scene.plane.normal, start_heading) > 0.0 {
        scene.plane.normal
    } else {
        scale(scene.plane.normal, -1.0)
    };
    let outline = Outline::of(scene);
    // The motion carrying the profile from where it is: q ↦ Q q + t, Q's columns.
    let mut cols = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut t = [0.0; 3];
    for (c, s0, s1) in pieces {
        if s1 <= s0 {
            continue;
        }
        let curve = &scene.edges[c].sent;
        match *curve {
            Curve::Line { .. } => {
                t = add(t, scale(scene.heading(c, 0.0), s1 - s0));
            }
            Curve::Arc { center, radius, .. } | Curve::Circle { center, radius } => {
                let back = |v: Xyz, point: bool| {
                    let w = if point { sub(v, t) } else { v };
                    [dot(cols[0], w), dot(cols[1], w), dot(cols[2], w)]
                };
                let axis = scene.placing.turning(curve);
                let c3 = scene.placing.point(center);
                let (c0, a0) = (back(c3, true), back(axis, false));
                let tolerance = RULE_TOLERANCE * radius.max(1.0);
                let u = normalize(cross(a0, n0));
                let (reach, touch) = outline.reach(c0, u, n0, tolerance);
                if reach > tolerance {
                    return Err(scene.refuse(
                        format!(
                            "the profile, carried along {} (radius {} mm), reaches {} mm toward its centre, past the arc's axis: the sweep would cross itself",
                            scene.named(c),
                            format_number(radius),
                            format_number(radius + reach)
                        ),
                        vec![scene.sweeping.path_curve(&scene.edges[c].curve)],
                        "give the arc a larger radius, or keep the profile nearer the path on the arc's inside",
                    ));
                }
                match touch {
                    Touch::Clear => {}
                    Touch::AlongEdge(line) => {
                        return Err(scene.refuse(
                            format!(
                                "line {line} of the profile lies along the axis of {} (radius {} mm), which the sweep can't build",
                                scene.named(c),
                                format_number(radius)
                            ),
                            vec![
                                scene.sweeping.path_curve(&scene.edges[c].curve),
                                scene.sweeping.profile_curve(&line),
                            ],
                            "give the arc a larger radius, or move the profile off its axis",
                        ));
                    }
                    Touch::AtCorner(point) => {
                        return Err(scene.refuse(
                            format!(
                                "the profile's corner at point {point} touches the axis of {} (radius {} mm), which the sweep can't build",
                                scene.named(c),
                                format_number(radius)
                            ),
                            vec![
                                scene.sweeping.path_curve(&scene.edges[c].curve),
                                scene.sweeping.profile_point(&point),
                            ],
                            "give the arc a larger radius, or round the profile's corner",
                        ));
                    }
                }
                let theta = (s1 - s0) / radius;
                cols = cols.map(|col| rotate(col, axis, theta));
                t = add(c3, rotate(sub(t, c3), axis, theta));
            }
        }
    }
    Ok(())
}

/// The profile's outer loop in model space, as the reach rule reads it.
struct Outline {
    /// Each curve, and its ID.
    curves: Vec<(OutlineCurve, ElementId)>,
    /// Its points where two curves meet at an angle, and their IDs.
    corners: Vec<(Xyz, ElementId)>,
}

enum OutlineCurve {
    Line {
        a: Xyz,
        b: Xyz,
    },
    /// An arc, or a circle (`turn` a whole turn), from `a` about `c` by `turn` about `axis`.
    Round {
        a: Xyz,
        c: Xyz,
        r: f64,
        axis: Xyz,
        turn: f64,
    },
}

/// Where the outline touches an arc's axis, if it does: along a line of it, or at a corner,
/// each named by its ID.
enum Touch {
    Clear,
    AlongEdge(ElementId),
    AtCorner(ElementId),
}

impl Outline {
    fn of(scene: &Scene<'_>) -> Self {
        let placing = Placing {
            plane: scene.plane.plane,
        };
        let edges = scene.outer_edges;
        let curves = edges
            .iter()
            .map(|edge| {
                let curve = &edge.sent;
                let placed = match *curve {
                    Curve::Line { start, end } => OutlineCurve::Line {
                        a: placing.point(start),
                        b: placing.point(end),
                    },
                    Curve::Arc { center, radius, .. } | Curve::Circle { center, radius } => {
                        OutlineCurve::Round {
                            a: placing.point(point_at(curve, 0.0)),
                            c: placing.point(center),
                            r: radius,
                            axis: placing.turning(curve),
                            turn: length(curve) / radius,
                        }
                    }
                };
                (placed, edge.curve.clone())
            })
            .collect();
        let n = edges.len();
        let corners = (0..n)
            .filter_map(|k| {
                let (before, after) = (&edges[k], &edges[(k + 1) % n]);
                let into = heading(&before.sent, true)?;
                let out_of = heading(&after.sent, false)?;
                let [_, point] = before.ends.as_ref()?;
                (turn_between(into, out_of) > PATH_JOINT_TOLERANCE).then(|| {
                    (
                        placing.point(point_at(&before.sent, length(&before.sent))),
                        point.clone(),
                    )
                })
            })
            .collect();
        Outline { curves, corners }
    }

    /// The outline's reach along `u` past the point `c0` (its greatest (q − c0) · u), and
    /// whether a line of it lies on the axis there, or a corner touches it, to `tolerance`.
    fn reach(&self, c0: Xyz, u: Xyz, n0: Xyz, tolerance: f64) -> (f64, Touch) {
        let mut reach = f64::NEG_INFINITY;
        let mut along_edge = None;
        for (curve, id) in &self.curves {
            match *curve {
                OutlineCurve::Line { a, b } => {
                    let (fa, fb) = (dot(sub(a, c0), u), dot(sub(b, c0), u));
                    reach = reach.max(fa).max(fb);
                    if along_edge.is_none() && fa.abs() <= tolerance && fb.abs() <= tolerance {
                        along_edge = Some(id.clone());
                    }
                }
                OutlineCurve::Round {
                    a,
                    c,
                    r,
                    axis,
                    turn,
                } => {
                    reach = reach.max(dot(sub(a, c0), u));
                    let w = sub(u, scale(n0, dot(u, n0)));
                    if norm(w) > 0.0 {
                        let top = add(c, scale(normalize(w), r));
                        let (ea, et) = (sub(a, c), sub(top, c));
                        let angle = libm::atan2(dot(axis, cross(ea, et)), dot(ea, et))
                            .rem_euclid(std::f64::consts::TAU);
                        if angle <= turn {
                            reach = reach.max(dot(et, u) + dot(sub(c, c0), u));
                        }
                    }
                }
            }
        }
        let touch = if let Some(id) = along_edge {
            Touch::AlongEdge(id)
        } else if let Some((_, id)) = self
            .corners
            .iter()
            .find(|&&(p, _)| dot(sub(p, c0), u).abs() <= tolerance)
        {
            Touch::AtCorner(id.clone())
        } else {
            Touch::Clear
        };
        (reach, touch)
    }
}

/// A `fixed` path never turns back toward the profile's plane, nor runs along it (decision
/// 4): its unit heading's component along the profile's normal, the way the path leaves
/// the plane, is never below −[`RULE_TOLERANCE`], and on no line within it of 0.
fn never_turns_back(scene: &Scene<'_>) -> Result<(), Error> {
    let start = scene.heading(0, 0.0);
    let n = if dot(scene.plane.normal, start) > 0.0 {
        scene.plane.normal
    } else {
        scale(scene.plane.normal, -1.0)
    };
    for (c, curve) in scene.edges.iter().map(|e| &e.sent).enumerate() {
        let lowest = match *curve {
            Curve::Line { .. } => {
                let v = dot(n, scene.heading(c, 0.0));
                if v.abs() <= RULE_TOLERANCE {
                    return Err(scene.refuse_fixed(
                        format!(
                            "{} runs along the profile's plane: swept fixed, the profile would slide within its own plane",
                            scene.named(c)
                        ),
                        vec![scene.sweeping.path_curve(&scene.edges[c].curve)],
                        "keep the path leaving the profile's plane, or sweep it following the path",
                    ));
                }
                v
            }
            Curve::Arc { center, radius, .. } | Curve::Circle { center, radius } => {
                // The heading φ along from the start: cos φ (axis × e) − sin φ e, e the unit
                // radius at the start.
                let c3 = scene.placing.point(center);
                let e = normalize(sub(scene.point(c, 0.0), c3));
                let axis = scene.placing.turning(curve);
                let (p, q) = (dot(n, cross(axis, e)), -dot(n, e));
                let end = length(curve) / radius;
                let mut lowest = p.min(p * libm::cos(end) + q * libm::sin(end));
                // The heading falls lowest where φ points along −(p, q).
                if libm::atan2(-q, -p).rem_euclid(std::f64::consts::TAU) <= end {
                    lowest = -libm::hypot(p, q);
                }
                lowest
            }
        };
        if lowest < -RULE_TOLERANCE {
            return Err(scene.refuse_fixed(
                format!(
                    "{} turns back toward the profile's plane: swept fixed, the profile would sweep the same space again",
                    scene.named(c)
                ),
                vec![scene.sweeping.path_curve(&scene.edges[c].curve)],
                "keep the path rising from the profile's plane, or sweep it following the path",
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    fn line(a: [f64; 2], b: [f64; 2]) -> Curve {
        Curve::Line { start: a, end: b }
    }

    /// An arc of radius 1 about `c` from angle `from` to `to`, as walked.
    fn arc(c: [f64; 2], from: f64, to: f64) -> Curve {
        let at = |t: f64| [c[0] + libm::cos(t), c[1] + libm::sin(t)];
        Curve::Arc {
            center: c,
            start: at(from),
            end: at(to),
            radius: 1.0,
            start_angle: from,
            end_angle: to,
        }
    }

    fn polygon(corners: &[[f64; 2]]) -> Vec<Curve> {
        (0..corners.len())
            .map(|i| line(corners[i], corners[(i + 1) % corners.len()]))
            .collect()
    }

    fn assert_near(got: [f64; 2], want: [f64; 2]) {
        assert!(
            (got[0] - want[0]).abs() <= 1e-12 && (got[1] - want[1]).abs() <= 1e-12,
            "{got:?} for {want:?}"
        );
    }

    #[test]
    fn occts_centre_of_lines_is_their_spans_corners_mean_two_in_line_one_but_at_the_seam() {
        // A 4 × 2 rectangle, and again with its bottom split at x −1: OCCT joins the two
        // halves, and its centre is the rectangle's.
        assert_near(
            occt_centre(
                &polygon(&[[-2.0, -1.0], [2.0, -1.0], [2.0, 1.0], [-2.0, 1.0]]),
                SketchPlane::Xy,
            ),
            [0.0, 0.0],
        );
        let split = [
            [-2.0, -1.0],
            [-1.0, -1.0],
            [2.0, -1.0],
            [2.0, 1.0],
            [-2.0, 1.0],
        ];
        assert_near(occt_centre(&polygon(&split), SketchPlane::Xy), [0.0, 0.0]);
        // The halves as the last edge and the first, joined before the first.
        let wrap = [
            [-1.0, -1.0],
            [2.0, -1.0],
            [2.0, 1.0],
            [-2.0, 1.0],
            [-2.0, -1.0],
        ];
        assert_near(occt_centre(&polygon(&wrap), SketchPlane::Xy), [0.0, 0.0]);
        // The halves as the last two edges, at the seam: five spans, each sampled from its
        // start, so the mean of the five corners, (−1, −1) among them.
        let seam = [
            [2.0, -1.0],
            [2.0, 1.0],
            [-2.0, 1.0],
            [-2.0, -1.0],
            [-1.0, -1.0],
        ];
        assert_near(occt_centre(&polygon(&seam), SketchPlane::Xy), [-0.2, -0.2]);
        // The bottom bent at x −1, its joint 1.5e-6 off the line, past the 1e-7: it keeps
        // its knot, and the centre is the five corners' mean.
        let bent = [
            [-2.0, -1.0],
            [-1.0, -1.0 + 1.5e-6],
            [2.0, -1.0],
            [2.0, 1.0],
            [-2.0, 1.0],
        ];
        assert_near(
            occt_centre(&polygon(&bent), SketchPlane::Xy),
            [-0.2, (-1.0 + 1.5e-6) / 5.0],
        );
    }

    /// The port review's probe: a D of r 1 about (1.268, 0), its half circle first, then
    /// its top from (1.268, 1) to (−2.732, 1) through `split`, and its back and bottom.
    fn probe(split: [f64; 2]) -> Vec<Curve> {
        vec![
            arc([1.268, 0.0], -FRAC_PI_2, FRAC_PI_2),
            line([1.268, 1.0], split),
            line(split, [-2.732, 1.0]),
            line([-2.732, 1.0], [-2.732, -1.0]),
            line([-2.732, -1.0], [1.268, -1.0]),
        ]
    }

    #[test]
    fn after_an_arc_two_lines_join_as_occts_knot_removed_twice_at_degree_two_says() {
        let spans = |curves: &[Curve]| occt_spans(curves, SketchPlane::Xy).len();
        // The top split 0.4 from its end, its joint h above: at degree 2 off by h / 2 and
        // then by h (a + b) |b − a| / 2ab = h 4 · 3.2 / 2.88 = 40h / 9, so joined to h 2.25e-8,
        // where at degree 1 it would be to h 1e-7.
        assert_eq!(spans(&probe([0.868, 1.0])), 4);
        assert_eq!(spans(&probe([0.868, 1.0 + 2.0e-8])), 4);
        assert_eq!(spans(&probe([0.868, 1.0 + 2.5e-8])), 5);
        assert_eq!(spans(&probe([0.868, 1.0 + 5e-8])), 5);
        // Split at its middle, the second removal's offset nothing, so joined to h 2e-7,
        // where at degree 1 it wouldn't be past 1e-7.
        assert_eq!(spans(&probe([-0.732, 1.0 + 1.5e-7])), 4);
        assert_eq!(spans(&probe([-0.732, 1.0 + 1.9e-7])), 4);
        assert_eq!(spans(&probe([-0.732, 1.0 + 2.1e-7])), 5);
        // Its centre as OCCT's, worked in Python apart from this code: the split kept, at x
        // +0.0788; joined, the D's, at x −0.0790.
        assert_near(
            occt_centre(&probe([0.868, 1.0 + 5e-8]), SketchPlane::Xy),
            [0.07882408664746626, 0.166666675],
        );
        // The same lines before the arc are added at degree 1: the middle split 1.5e-7 off
        // keeps its knot there.
        let mut first = probe([-0.732, 1.0 + 1.5e-7]);
        first.rotate_left(1);
        assert_eq!(spans(&first), 5);
        let mut first = probe([-0.732, 1.0 + 0.9e-7]);
        first.rotate_left(1);
        assert_eq!(spans(&first), 4);
    }

    /// A D of r 1 about (c, 0), its half circle first, then its top from (c, 1) to
    /// (c − 4, 1) through `joints`, and its back and bottom.
    fn d_through(c: f64, joints: &[[f64; 2]]) -> Vec<Curve> {
        let mut top = vec![[c, 1.0]];
        top.extend_from_slice(joints);
        top.push([c - 4.0, 1.0]);
        let mut curves = vec![arc([c, 0.0], -FRAC_PI_2, FRAC_PI_2)];
        curves.extend(top.windows(2).map(|w| line(w[0], w[1])));
        curves.push(line([c - 4.0, 1.0], [c - 4.0, -1.0]));
        curves.push(line([c - 4.0, -1.0], [c, -1.0]));
        curves
    }

    #[test]
    fn each_joint_of_a_row_of_lines_is_tested_against_what_the_last_removal_left() {
        // Each count as a transcription of OCCT's RemoveKnot and AntiBoorScheme into
        // Python, apart from this code, has it; the second, third, and fifth differ from
        // testing each joint as if the lines either side were fresh, their poles their ends
        // and midpoints (a joined pair one such line).
        let spans = |curves: &[Curve]| occt_spans(curves, SketchPlane::Xy).len();
        // Three lines in line: one span.
        assert_eq!(spans(&d_through(1.268, &[[1.068, 1.0], [0.868, 1.0]])), 4);
        // The first joint 1.5e-7 above, joined (the lines alike, off by 7.5e-8 and then
        // nothing), its pole averaged to 1.5e-7 above the line; so the second joint, 0.9 of
        // the way along, is 1.35e-7 off its blend, and kept.
        assert_eq!(
            spans(&d_through(1.268, &[[1.068, 1.0 + 1.5e-7], [0.868, 1.0]])),
            5
        );
        // The first joint 1.5e-7 above, 0.4 and 0.8 long, its knot left at 1 (off by
        // 7.5e-8, then 1.1e-7); the second joint, in line, tested reaching back past it,
        // joined, where tested as if fresh it wouldn't be. Below the line, kept.
        assert_eq!(
            spans(&d_through(1.268, &[[0.868, 1.0 + 1.5e-7], [0.068, 1.0]])),
            5
        );
        assert_eq!(
            spans(&d_through(
                1.268,
                &[[0.868, 1.0 + 1.5e-7], [0.068, 1.0 - 1.5e-7]]
            )),
            6
        );
        // The first joint 1.5e-7 above at the middle of 0.8, joined; the second, 1.5e-7
        // above too, kept, where tested as if fresh it would be joined.
        assert_eq!(
            spans(&d_through(
                1.268,
                &[[0.868, 1.0 + 1.5e-7], [0.468, 1.0 + 1.5e-7]]
            )),
            5
        );
    }

    #[test]
    fn the_last_line_is_joined_to_the_first_at_the_degree_the_whole_loop_has() {
        // The probe started at its top's second line: the top's first line is added last,
        // before the second, after the arc, so at degree 2: split at its middle, joined
        // 1.5e-7 off (where degree 1 keeps it past 1e-7), kept 2.1e-7 off.
        let spans = |curves: &[Curve]| occt_spans(curves, SketchPlane::Xy).len();
        let mut wrap = probe([-0.732, 1.0 + 1.5e-7]);
        wrap.rotate_left(2);
        assert_eq!(spans(&wrap), 4);
        let mut wrap = probe([-0.732, 1.0 + 2.1e-7]);
        wrap.rotate_left(2);
        assert_eq!(spans(&wrap), 5);
        // Started at its top's third line, so its second, added last, meets the third, while
        // its first, after the arc, begins a row: the last line tested afresh against the
        // first, in line, joined; not as a third line of that row.
        let top = [[1.268, 1.0], [0.868, 1.0], [-0.732, 1.0], [-2.732, 1.0]];
        let mut third_first = d_through(1.268, &top[1..3]);
        third_first.rotate_left(3);
        assert_eq!(spans(&third_first), 5);
    }

    #[test]
    fn a_row_of_lines_begins_again_after_each_arc_and_reaches_back_only_past_a_knot_left_at_1() {
        let spans = |curves: &[Curve]| occt_spans(curves, SketchPlane::Xy).len();
        // A stadium, its bottom in three lines in line, the first two after the second
        // arc: a row of their own, joined (the transcription: one span), not tested
        // against the top's line.
        let stadium = [
            arc([1.0, 0.0], -FRAC_PI_2, FRAC_PI_2),
            line([1.0, 1.0], [-1.0, 1.0]),
            arc([-1.0, 0.0], FRAC_PI_2, 3.0 * FRAC_PI_2),
            line([-1.0, -1.0], [-0.5, -1.0]),
            line([-0.5, -1.0], [0.0, -1.0]),
            line([0.0, -1.0], [1.0, -1.0]),
        ];
        assert_eq!(spans(&stadium), 5);
        // The first joint 1e-6 above, kept at 2; the second, in line with the first and the
        // end, tested on the span from the first joint, reaching no further, joined (the
        // transcription: knots 3, 2, 3).
        assert_eq!(
            spans(&d_through(
                1.268,
                &[[1.068, 1.0 + 1e-6], [0.868, 1.000000947368421]]
            )),
            5
        );
    }

    #[test]
    fn two_lines_join_where_each_model_space_coordinate_of_their_joint_is_within_1e_7() {
        // A 4 × 2 rectangle with its left side split at y 0 and pushed out by d, on a face
        // frame turned 30° about y, its sketch x along (cos 30°, 0, −sin 30°): the joint is
        // off by d along that, so 0.866 d along model x and 0.5 d along z. At degree 1 it
        // joins where 0.866 d ≤ 1e-7, d ≤ 1.1547e-7, though d itself is past 1e-7.
        let (sin, cos) = (0.5, 0.75f64.sqrt());
        let frame = SketchPlane::Face(silico_protocol::FaceFrame {
            origin: [20.0, 0.0, 10.0],
            x: [cos, 0.0, -sin],
            y: [0.0, 1.0, 0.0],
        });
        let split = |d: f64| {
            polygon(&[
                [-2.0 - d, 0.0],
                [-2.0, -1.0],
                [2.0, -1.0],
                [2.0, 1.0],
                [-2.0, 1.0],
            ])
        };
        assert_eq!(occt_spans(&split(1.1e-7), frame).len(), 4);
        assert_eq!(occt_spans(&split(1.2e-7), frame).len(), 5);
        // On XY the same d along x is d along model x: joined to 1e-7 alone.
        assert_eq!(occt_spans(&split(0.9e-7), SketchPlane::Xy).len(), 4);
        assert_eq!(occt_spans(&split(1.1e-7), SketchPlane::Xy).len(), 5);
    }

    #[test]
    fn occts_centre_of_arcs_samples_each_of_its_spans_rational_quadratics() {
        // Values by the same sampling worked in Python apart from this code: a D of r 1
        // about (−0.423, 0), its half circle two spans; and a 320° arc about the origin
        // closed by its chord on the left, three spans.
        let c = [-0.423, 0.0];
        let d = vec![
            arc(c, -FRAC_PI_2, FRAC_PI_2),
            line([-0.423, 1.0], [-0.423, -1.0]),
        ];
        assert_near(
            occt_centre(&d, SketchPlane::Xy),
            [-0.0013518267050673012, 0.0],
        );
        // Walked the other way, the same.
        let back = vec![
            line([-0.423, -1.0], [-0.423, 1.0]),
            arc(c, FRAC_PI_2, -FRAC_PI_2),
        ];
        assert_near(
            occt_centre(&back, SketchPlane::Xy),
            [-0.0013518267050673012, 0.0],
        );
        let wide = 160f64.to_radians();
        let keyhole = vec![
            arc([0.0, 0.0], -wide, wide),
            line(
                [libm::cos(wide), libm::sin(wide)],
                [libm::cos(wide), -libm::sin(wide)],
            ),
        ];
        assert_near(
            occt_centre(&keyhole, SketchPlane::Xy),
            [-0.1441746076403701, 0.0],
        );
        // A circle alone, its centre.
        assert_near(
            occt_centre(
                &[Curve::Circle {
                    center: [PI, 1.0],
                    radius: 2.0,
                }],
                SketchPlane::Xy,
            ),
            [PI, 1.0],
        );
    }

    #[test]
    fn occts_centre_of_a_quarter_disc_weighs_each_lines_samples_from_its_start() {
        // A quarter disc r 1: the line from the origin along x, the arc a quarter turn about
        // the origin, and the line back down y, three spans. Each line's ten samples run
        // from its start, so the first's sum x 4.5 and the last's sum y 5.5; the arc's,
        // symmetric about the diagonal but for its start (1, 0) taken and its end not, sum
        // 1 more in x than in y: the centre lies on the diagonal. The value by the same
        // sampling worked in Python apart from this code.
        let quarter = [
            line([0.0, 0.0], [1.0, 0.0]),
            arc([0.0, 0.0], 0.0, FRAC_PI_2),
            line([0.0, 1.0], [0.0, 0.0]),
        ];
        assert_near(
            occt_centre(&quarter, SketchPlane::Xy),
            [0.377490753314133, 0.37749075331413295],
        );
    }

    #[test]
    fn a_rows_lines_in_line_after_two_kept_corners_are_one_span() {
        // After a half circle r 1, lines from (0, 1) to (−2, 1), a corner down to (−2, 0.5),
        // a corner left to (−3, 0.5), and on in line to (−4, 0.5), then the seam's line back
        // to the arc's start. The row's knots, by lengths, 0, 2, 2.5, 3.5, and 4.5: the
        // corners' kept at 2, the last joint's tested at 3.5 and removed, as the independent
        // transcription of OCCT's removal leaves them, 0, 2, 2.5, 4.5. Five spans.
        let row = [
            arc([0.0, 0.0], -FRAC_PI_2, FRAC_PI_2),
            line([0.0, 1.0], [-2.0, 1.0]),
            line([-2.0, 1.0], [-2.0, 0.5]),
            line([-2.0, 0.5], [-3.0, 0.5]),
            line([-3.0, 0.5], [-4.0, 0.5]),
            line([-4.0, 0.5], [0.0, -1.0]),
        ];
        let spans = occt_spans(&row, SketchPlane::Xy);
        assert_eq!(spans.len(), 5, "{spans:?}");
        assert_eq!(spans[3], line([-2.0, 0.5], [-4.0, 0.5]));
    }
}
