//! A hole of a finished body, read from its wall alone (docs/design/bolted-joints.md, sections
//! 2.3, 3, and 4.3): its faces each way out along its axis, to the face it opens in or to what
//! ends it, whatever goes through it, and whether or not a joint there fits.
//!
//! **A face in pieces is one face.** Silico merges no faces, so a flat top made by two flush
//! pads has a seam across it, and an import's round hole is often two halves. Faces of one
//! surface that an edge joins are made one as a body is first read ([`Read::of`]), so nothing
//! past that knows of pieces: a face is called by the first of them, its edges are those with
//! another surface past them, and a hole's edge in it is whole where its arcs close.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};
use std::slice;

use silico_protocol::vec3::{cross, dot, norm, normalize, sub};
use silico_protocol::{Axis, Description, EdgeCurve, EdgeDescription, Surface, Topology};

use crate::document::{Angle, Length};
use crate::joined::Joined;
use crate::lines::{line_plane_angle, parallel, point_to_line, square_to};

/// A finished body, as its model describes it.
#[derive(Debug, Clone, Copy)]
pub struct Body<'a> {
    pub description: &'a Description,
    pub topology: &'a Topology,
}

/// A hole's wall: a cylinder's face of a body, by the body's place among those given and the
/// face's number in it, from 1. Any one of its pieces names a wall that's in several.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wall {
    pub body: usize,
    pub face: u32,
}

/// A whole hole, whatever screw is in it: but of a tapped one that a port or a gap parts, the
/// length `wall` is in, and nothing past that.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub wall: Wall,
    /// Its wall, across: a chamfer is left out.
    pub across: Length,
    /// Every face of it, with what ends it: sorted.
    pub own: Vec<u32>,
    /// The flat faces it opens in, every piece of each: sorted. One that isn't flat is none of
    /// them, since it goes on round to be its plate's side.
    pub opens: Vec<u32>,
    /// The edges where the two flat faces it opens in meet: sorted. Such a one is its plate's,
    /// though neither face is.
    pub toe: Vec<u32>,
    /// Along its axis, a unit vector, either way.
    pub along: [f64; 3],
    /// As far as its own faces go on its axis, `along`'s end the second.
    pub ends: [[f64; 3]; 2],
}

/// A hole's edge in a face: one whole circle about its axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Rim {
    pub face: u32,
    /// The arcs it's in, or the one edge that's all of it: sorted.
    pub edges: Vec<u32>,
    pub radius: f64,
    /// Its centre, on the axis.
    pub center: [f64; 3],
}

/// A part of a hole past its wall: one face of it, going out, as a counterbore's wall is, the
/// chamfer at its mouth, or the wall's own width again past a cavity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HolePart {
    /// Across, where it starts.
    pub from: Length,
    /// And at its widest.
    pub across: Length,
    /// None where it comes out unevenly, as a spotface on a slope does: then it's as wide as
    /// where it starts, at least.
    pub depth: Option<Length>,
}

/// Two places this near, in nanometres, are one: each is rounded once, so two that are one
/// may read as one apart.
pub(super) const MEETS: i64 = 1;

/// As far as a hole's places go, in nanometres: past any point the kernel makes
/// ([`MAX_POINT_COORDINATE`](silico_protocol::MAX_POINT_COORDINATE)), and near enough that a
/// difference of two of them, or a sum, still fits an `i64`.
const FARTHEST: i64 = i64::MAX / 4;

/// `mm` in whole nanometres, as a length is rounded, or the [`FARTHEST`] there is.
pub(super) fn nm(mm: f64) -> i64 {
    let past = if mm < 0.0 { -FARTHEST } else { FARTHEST };
    let nm = Length::rounded(mm).map_or(past, Length::nm);
    nm.clamp(-FARTHEST, FARTHEST)
}

/// `mm` as a length: as far as there is, if it's farther.
pub(super) fn length(mm: f64) -> Length {
    Length::from_nm(nm(mm))
}

/// Whether two lines are one, to the nanometre.
pub(super) fn one_line(a: &Axis, b: &Axis) -> bool {
    nm(point_to_line(b.origin, a.origin, a.direction)) <= MEETS
        && parallel(a.direction, b.direction)
}

/// The point `far` along `out` from an axis's origin.
fn on_axis(axis: &Axis, out: [f64; 3], far: f64) -> [f64; 3] {
    [0, 1, 2].map(|i| axis.origin[i] + far * out[i])
}

/// Where an element's own is among its kind's, which are numbered from 1.
fn place(number: u32) -> Option<usize> {
    usize::try_from(number).ok()?.checked_sub(1)
}

/// Whether a surface is the same all round `axis`, and one a hole is made of. A sphere is about
/// every line through its centre.
fn is_about(surface: &Surface, axis: &Axis) -> bool {
    match surface {
        Surface::Cylinder { axis: its, .. }
        | Surface::Cone { axis: its, .. }
        | Surface::Torus { axis: its, .. } => one_line(axis, its),
        Surface::Sphere { axis: its, .. } => {
            nm(point_to_line(its.origin, axis.origin, axis.direction)) <= MEETS
        }
        _ => false,
    }
}

/// Whether two faces that share an edge are pieces of one: of one plane and facing one way, or
/// of one cylinder, cone, sphere, or torus, to the nanometre and the nanodegree. Two round ones
/// can't be on two sides of their surface where only they meet, so that isn't asked.
fn one_surface(a: &Surface, b: &Surface) -> bool {
    let near = |a: f64, b: f64| nm(a - b).abs() <= MEETS;
    let one_point = |a: &Axis, b: &Axis| near(norm(sub(a.origin, b.origin)), 0.0);
    match (a, b) {
        (
            Surface::Plane { normal, location },
            Surface::Plane {
                normal: its,
                location: at,
            },
        ) => {
            dot(*normal, *its) > 0.0
                && parallel(*normal, *its)
                && near(dot(sub(*at, *location), *normal), 0.0)
        }
        (
            Surface::Cylinder { axis, radius },
            Surface::Cylinder {
                axis: its,
                radius: other,
            },
        ) => one_line(axis, its) && near(*radius, *other),
        (
            Surface::Cone {
                axis,
                radius,
                half_angle,
            },
            Surface::Cone {
                axis: its,
                radius: other,
                half_angle: angle,
            },
        ) => {
            // As the first's axis runs, where the second's runs the other way.
            let runs = dot(axis.direction, its.direction);
            let angle = if runs < 0.0 { -angle } else { *angle };
            let along = dot(sub(its.origin, axis.origin), axis.direction);
            let off = Angle::rounded((angle - half_angle).to_degrees());
            one_line(axis, its)
                && off.is_some_and(|off| off.ndeg() == 0)
                && near(radius + along * libm::tan(*half_angle), *other)
        }
        (
            Surface::Sphere { axis, radius },
            Surface::Sphere {
                axis: its,
                radius: other,
            },
        ) => one_point(axis, its) && near(*radius, *other),
        (
            Surface::Torus {
                axis,
                major_radius,
                minor_radius,
            },
            Surface::Torus {
                axis: its,
                major_radius: major,
                minor_radius: minor,
            },
        ) => {
            one_point(axis, its)
                && parallel(axis.direction, its.direction)
                && near(*major_radius, *major)
                && near(*minor_radius, *minor)
        }
        _ => false,
    }
}

/// The bodies holes are read from, once for every joint there is.
pub struct Bodies<'a>(Vec<Read<'a>>);

impl<'a> Bodies<'a> {
    pub fn of(bodies: impl IntoIterator<Item = Body<'a>>) -> Self {
        Bodies(bodies.into_iter().map(Read::of).collect())
    }

    /// The whole hole `wall` is of, read from it alone: what a screw's neighbours are told by,
    /// whether or not the joint it's in fits. None if it's no hole's wall.
    pub fn hole(&self, wall: Wall) -> Option<Hole> {
        self.bore(wall).map(|bore| bore.hole)
    }

    pub(super) fn bore(&self, wall: Wall) -> Option<Bore<'_>> {
        self.of_wall(wall)?.bore(wall)
    }

    /// The body `wall` is a face of.
    pub(super) fn of_wall(&self, wall: Wall) -> Option<&Read<'a>> {
        self.0.get(wall.body)
    }
}

/// A face, all its pieces together.
#[derive(Default)]
struct Merged {
    /// The faces it's in, sorted.
    pieces: Vec<u32>,
    /// The edges with another face past them, sorted.
    edges: Vec<u32>,
    /// The rest: where its pieces join, or where a round one meets itself.
    seams: Vec<u32>,
}

/// A body, with what's at each of its edges, and its faces made whole.
pub(super) struct Read<'a> {
    body: Body<'a>,
    /// The faces at each edge.
    sides: Vec<Vec<u32>>,
    merged: Vec<Merged>,
    /// Which of them each face is a piece of.
    of: Vec<usize>,
}

/// How a hole ends, one way out from its wall.
pub(super) enum End {
    /// It opens in a flat face square to it.
    Flat(Rim),
    /// It opens, but not so: its edge there isn't one whole circle, or the face past it isn't
    /// flat. The faces past its edge, sorted; if there's one, it opens in that.
    Uneven(Vec<u32>),
    /// It ends in its plate, or goes on narrower.
    Closed(Closed),
}

/// What closes a hole, whether or not its edge there is whole.
pub(super) struct Closed {
    /// The face that does, the nearest if there are several.
    pub face: u32,
    /// The others, where the hole's edge there is in parts.
    with: Vec<u32>,
    /// On the axis, level with the nearest place that face meets the hole.
    pub at: [f64; 3],
}

/// A face of a hole past its wall.
struct Step {
    /// The hole's edge in the flat face between the face before this one and this, a wider
    /// one's floor or the end of a relief: none where it goes straight on.
    flat: Option<Rim>,
    face: u32,
    /// Its edge where it starts.
    start: Rim,
    narrowest: f64,
    widest: f64,
    /// Its edge where it ends: none where that's uneven, which is where the hole ends.
    end: Option<Rim>,
}

impl Step {
    /// The flat face it rises from, if it does, and its own, each by the first of its pieces.
    fn faces(&self) -> impl Iterator<Item = u32> + use<> {
        let flat = self.flat.as_ref().map(|flat| flat.face);
        flat.into_iter().chain([self.face])
    }
}

/// The hole's way out of its plate, from its wall.
pub(super) struct Way {
    /// The wall's edge there: none where that's uneven, which is where the hole ends.
    pub rim: Option<Rim>,
    steps: Vec<Step>,
    pub end: End,
    /// How near the axis it comes past an uneven end, as at the end of a relief that a port
    /// breaks: nothing wider goes in past that.
    lets: f64,
}

impl Way {
    /// Its floors, from the wall out: its edge in each flat face that a wider part rises from,
    /// and that one's opening, how near the axis the hole comes from there out, where that's
    /// farther than its edge. The end of a relief in the middle of a hole opens no wider, nor
    /// does the side of a groove in a counterbore's wall.
    pub fn floors(&self) -> impl Iterator<Item = (&Rim, f64)> {
        let steps = self.steps.iter().enumerate();
        steps.filter_map(|(n, step)| {
            let flat = step.flat.as_ref()?;
            let past = self.steps.iter().skip(n).map(|past| past.narrowest);
            let opening = past.fold(self.lets, f64::min);
            (nm(opening - flat.radius) > MEETS).then_some((flat, opening))
        })
    }

    /// What something that `goes_in` an opening, given its radius, comes to rest on: the
    /// deepest floor it gets to, or the flat face the hole opens in, none if that isn't one;
    /// and the floor under that, the nearest, whose opening it's too wide for.
    pub fn rest(&self, goes_in: impl Fn(f64) -> bool) -> (Option<&Rim>, Option<(&Rim, f64)>) {
        let mut under = None;
        // None is narrower than the one before it.
        for (floor, opening) in self.floors() {
            if goes_in(opening) {
                return (Some(floor), under);
            }
            under = Some((floor, opening));
        }
        match &self.end {
            End::Flat(rim) => (Some(rim), under),
            _ => (None, under),
        }
    }

    /// The hole's parts past its wall, going out: those in its plate, where that starts or ends
    /// at `to`, and those past it. Where each starts and ends is as `at` rounds it.
    pub fn parts(&self, to: &Rim, at: impl Fn([f64; 3]) -> i64) -> [Vec<HolePart>; 2] {
        let is_there = |step: &Step| step.flat.as_ref().is_some_and(|f| f.face == to.face);
        let inside = self.steps.iter().position(is_there);
        let (inside, past) = self.steps.split_at(inside.unwrap_or(self.steps.len()));
        let part = |step: &Step| HolePart {
            from: length(2.0 * step.start.radius),
            across: length(2.0 * step.widest),
            depth: step.end.as_ref().map(|end| {
                let deep = at(end.center) - at(step.start.center);
                Length::from_nm(deep.abs())
            }),
        };
        [inside, past].map(|steps| steps.iter().map(part).collect())
    }

    /// The hole's own faces past its wall, and what closes it, each by the first of its pieces.
    fn faces(&self) -> Vec<u32> {
        let mut faces: Vec<u32> = self.steps.iter().flat_map(Step::faces).collect();
        if let End::Closed(closed) = &self.end {
            faces.push(closed.face);
            faces.extend(&closed.with);
        }
        faces
    }

    /// The one face it opens in, if it does in one, by the first of its pieces.
    fn opens(&self) -> Option<u32> {
        match &self.end {
            End::Flat(rim) => Some(rim.face),
            End::Uneven(faces) => match faces[..] {
                [one] => Some(one),
                _ => None,
            },
            End::Closed(_) => None,
        }
    }
}

/// A hole, read, with its ways out.
pub(super) struct Bore<'r> {
    pub read: &'r Read<'r>,
    pub hole: Hole,
    /// Its direction a unit vector.
    pub axis: Axis,
    /// Of its wall.
    radius: f64,
    /// Its wall's centre of area.
    pub middle: [f64; 3],
    /// Along its axis, and back.
    ways: [Way; 2],
}

impl<'r> Bore<'r> {
    /// Its way out along `out`, a direction of its axis.
    pub fn way(&self, out: [f64; 3]) -> &Way {
        let [along, back] = &self.ways;
        if dot(out, self.axis.direction) < 0.0 {
            back
        } else {
            along
        }
    }

    /// Whether `wall` is this hole's too: another piece of its wall, or a length of it past a
    /// cavity about the hole, which the hole's own faces join to it.
    pub fn is(&self, wall: Wall) -> bool {
        let read = self.read;
        let its = self.hole.wall;
        let is_length =
            |step: &Step| read.one(step.face, wall.face) && read.one_cylinder(step.face, its.face);
        let mut steps = self.ways.iter().flat_map(|way| &way.steps);
        its.body == wall.body && (read.one(its.face, wall.face) || steps.any(is_length))
    }

    /// The same hole read from the last length of its wall along `out`, of those a cavity about
    /// it joins: none where that's the one it's read from.
    pub fn last_length(&self, out: [f64; 3]) -> Option<Bore<'r>> {
        let own = self.hole.wall;
        let is_length = |step: &&Step| self.read.one_cylinder(step.face, own.face);
        let last = self.way(out).steps.iter().rev().find(is_length)?;
        let face = last.face;
        self.read.bore(Wall { face, ..own })
    }

    /// The rest of a tapped hole along `out`, away from the head: each other length of its wall
    /// that it goes on into, past a port that parts it or a gap, or that a port leaves beside
    /// one, and how far a rod as wide as the hole goes down it before it meets its body, never
    /// said to be farther than it does: none if nothing's known to stop it. It never goes on
    /// past what stops that, though a port may leave a length of its own beside another that
    /// goes down to it. Past an open end, broken or not, no face leads on, so there it's the
    /// nearest that's in the way, joined to the hole or not.
    pub fn farther(&self, out: [f64; 3]) -> (Vec<u32>, Option<[f64; 3]>) {
        let (read, axis, radius) = (self.read, &self.axis, self.radius);
        let mut last = self.hole.wall.face;
        // With the one it's read from first, which isn't given.
        let mut lengths = vec![last];
        let mut walked: Option<Way> = None;
        // The nearest of what's in the way of any of them.
        let mut stands: Option<f64> = None;
        // Each is one it hasn't been to, so it ends.
        loop {
            let way = walked.as_ref().unwrap_or_else(|| self.way(out));
            let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
            let its = match &way.end {
                End::Closed(closed) => Some(along(closed.at)),
                End::Flat(rim) => read.stands_past(along(rim.center), axis, radius, out),
                End::Uneven(_) => {
                    let ends = way.steps.last().map_or(last, |step| step.face);
                    read.stands_past(read.starts(ends, axis, out), axis, radius, out)
                }
            };
            stands = stands.into_iter().chain(its).min_by(f64::total_cmp);
            let next = read.next_length(last, &lengths, axis, out);
            let next = next.filter(|&next| {
                stands.is_none_or(|stands| nm(stands - read.starts(next, axis, out)) >= -MEETS)
            });
            let Some(next) = next else {
                let others = lengths.split_off(1);
                return (others, stands.map(|far| on_axis(axis, out, far)));
            };
            walked = Some(read.way(next, axis, out));
            lengths.push(next);
            last = next;
        }
    }
}

/// The angle about `axis` of the direction `to`, from one that's the axis's own, in radians.
fn angle(axis: &Axis, to: [f64; 3]) -> f64 {
    let [x, y] = square_to(normalize(axis.direction));
    libm::atan2(dot(to, y), dot(to, x))
}

/// An angle, the short way round.
fn short(by: f64) -> f64 {
    (by + PI).rem_euclid(TAU) - PI
}

/// How far in the whole of a cylinder or a cone `at` is from its side: in no other surface.
fn within(surface: &Surface, at: [f64; 3]) -> f64 {
    let off = |axis: &Axis| point_to_line(at, axis.origin, axis.direction);
    match surface {
        Surface::Cylinder { axis, radius } => radius - off(axis),
        Surface::Cone {
            axis,
            radius,
            half_angle,
        } => {
            let along = dot(sub(at, axis.origin), axis.direction);
            radius + along * libm::tan(*half_angle) - off(axis)
        }
        _ => f64::NEG_INFINITY,
    }
}

/// How far apart two lines are.
fn apart(a: &Axis, b: &Axis) -> f64 {
    if parallel(a.direction, b.direction) {
        return point_to_line(b.origin, a.origin, a.direction);
    }
    let square = normalize(cross(a.direction, b.direction));
    dot(sub(b.origin, a.origin), square).abs()
}

/// How far past the middle of `by`, a port or a ball, `at` is along `out`: none for any other.
fn past_middle(by: &Surface, at: [f64; 3], out: [f64; 3]) -> Option<f64> {
    let (axis, along) = match by {
        Surface::Cylinder { axis, .. } => (axis, dot(axis.direction, out)),
        Surface::Sphere { axis, .. } => (axis, 0.0),
        _ => return None,
    };
    let to = sub(at, axis.origin);
    Some(dot(to, out) - along * dot(to, axis.direction))
}

/// The part of a turn about an axis that an edge takes, in radians: from where, and how far on
/// round, less than none where it goes the other way.
#[derive(Clone, Copy)]
struct Turn {
    from: f64,
    by: f64,
}

impl Turn {
    /// How far along it an angle is, none to a whole turn.
    fn along(&self, to: f64) -> f64 {
        let far = if self.by < 0.0 {
            self.from - to
        } else {
            to - self.from
        };
        far.rem_euclid(TAU)
    }

    fn takes(&self, to: f64) -> bool {
        self.along(to) <= self.by.abs()
    }
}

/// What a rod down a hole may go out into: a port or a ball across it, or more of the hole, or
/// of one beside it.
struct Hollow<'a> {
    /// Its wall: of a port, each face of its cylinder, since a slot along it parts them.
    walls: Vec<u32>,
    surface: &'a Surface,
    axis: &'a Axis,
    /// Whether it goes the way the rod does.
    is_along: bool,
    /// Which way its axis goes, and from where to where along that each of its walls does.
    way: [f64; 3],
    spans: Vec<[f64; 2]>,
    /// The turns about its axis of those of its edges that go farther than its middle.
    turns: Vec<Turn>,
}

impl Hollow<'_> {
    /// Whether `at` is beside a wall of it, between that one's ends.
    fn is_beside(&self, at: [f64; 3]) -> bool {
        let along = nm(dot(sub(at, self.axis.origin), self.way));
        let is_in = |&[from, to]: &[f64; 2]| nm(from) - along <= MEETS && along - nm(to) <= MEETS;
        self.spans.iter().any(is_in)
    }

    /// Whether `at` is in it: what a drill takes, it takes from side to side, so all that's
    /// beside its wall is gone.
    fn holds(&self, at: [f64; 3]) -> bool {
        nm(within(self.surface, at)) >= -MEETS && self.is_beside(at)
    }

    /// Whether its far side is there at `at`, on it, and not cut away with all that's past it, as
    /// a channel's is.
    fn is_there(&self, at: [f64; 3]) -> bool {
        let to = angle(self.axis, sub(at, self.axis.origin));
        let is_ball = matches!(self.surface, Surface::Sphere { .. });
        is_ball || self.turns.iter().any(|turn| turn.takes(to))
    }
}

/// The middle of the widest gap between `angles` round a whole turn.
fn clear_of(angles: impl Iterator<Item = f64>) -> f64 {
    let mut angles: Vec<f64> = angles.map(|angle| angle.rem_euclid(TAU)).collect();
    angles.sort_by(f64::total_cmp);
    let Some(first) = angles.first() else {
        return 0.0;
    };
    let past = angles.iter().skip(1).copied().chain([first + TAU]);
    let gaps = angles.iter().zip(past);
    let widest = gaps.max_by(|(a, b), (c, d)| (b - *a).total_cmp(&(d - *c)));
    widest.map_or(0.0, |(a, b)| (a + b) / 2.0)
}

/// How near an edge of a flat face comes to a point of its plane, where, and how far from it
/// it goes.
pub(super) struct Span {
    pub near: f64,
    pub at: [f64; 3],
    far: f64,
}

/// What a turn, or an edge, is looked along in to find a place of it: this many parts.
const PARTS: i32 = 256;

/// How far along all of them the first `n` go.
fn part(n: i32) -> f64 {
    f64::from(n) / f64::from(PARTS)
}

/// The least of `of` from 0 to 1: of [`PARTS`] places along it, and then between those either
/// side of that one, a third of the way in from each in turn. Where it `is_round`, 1 is 0 again,
/// and it's looked for past either.
fn least(of: impl Fn(f64) -> f64, is_round: bool) -> f64 {
    let places = (0..=PARTS).map(|n| (of(part(n)), n));
    let Some((near, at)) = places.min_by(|(a, _), (b, _)| a.total_cmp(b)) else {
        return f64::INFINITY;
    };
    let side = |n: i32| part(if is_round { n } else { n.clamp(0, PARTS) });
    let (mut low, mut high) = (side(at - 1), side(at + 1));
    for _ in 0..100 {
        let third = (high - low) / 3.0;
        if of(low + third) < of(high - third) {
            high -= third;
        } else {
            low += third;
        }
    }
    near.min(of(low))
}

/// A cone about a hole's axis, or a rod down the hole, by the lines along its side, one at each
/// turn round it. A place on one of them is given by how far up it is: on a cone how far off
/// the axis, from its point, and on a rod how far along the way it goes.
struct Ruled {
    /// Where the lines start: at one point, or this wide about it.
    from: [f64; 3],
    wide: f64,
    /// How far they go along the axis, and out from it, for each 1 up.
    rises: [f64; 3],
    spreads: f64,
    /// How far up they begin: a cone's at its point, and a rod's nowhere.
    least: f64,
    /// Square to the axis, and to each other: a turn is from the first toward the second.
    square: [[f64; 3]; 2],
}

impl Ruled {
    /// None of any other surface.
    fn cone(surface: &Surface, axis: &Axis) -> Option<Self> {
        let Surface::Cone {
            axis: its,
            radius,
            half_angle,
        } = surface
        else {
            return None;
        };
        let slope = libm::tan(*half_angle);
        Some(Ruled {
            from: on_axis(its, its.direction, -radius / slope),
            wide: 0.0,
            rises: its.direction.map(|c| c / slope),
            spreads: 1.0,
            least: 0.0,
            square: square_to(normalize(axis.direction)),
        })
    }

    /// One of `radius` that goes along `out`, up from the axis's origin.
    fn rod(axis: &Axis, radius: f64, out: [f64; 3]) -> Self {
        Ruled {
            from: axis.origin,
            wide: radius,
            rises: out,
            spreads: 0.0,
            least: f64::NEG_INFINITY,
            square: square_to(normalize(axis.direction)),
        }
    }

    /// The line at `turn`: where it starts, and how far it goes for each 1 up.
    fn line(&self, turn: f64) -> [[f64; 3]; 2] {
        let (cos, sin) = (libm::cos(turn), libm::sin(turn));
        let [x, y] = self.square;
        let out = [0, 1, 2].map(|i| cos * x[i] + sin * y[i]);
        [
            [0, 1, 2].map(|i| self.from[i] + self.wide * out[i]),
            [0, 1, 2].map(|i| self.rises[i] + self.spreads * out[i]),
        ]
    }

    /// Where the line at `turn` meets a port, a slope, or a ball: the nearer place and the
    /// farther, one twice where there's one. None where it misses, or `by` is none of those.
    fn meets(&self, by: &Surface, turn: f64) -> Option<[f64; 2]> {
        let [start, up] = self.line(turn);
        let round = |from: [f64; 3], up: [f64; 3], radius: f64| {
            let square = dot(up, up);
            let middle = -dot(from, up) / square;
            let rest = (dot(from, from) - radius * radius) / square;
            // No number, where it misses.
            let apart = (middle * middle - rest).sqrt();
            [middle - apart, middle + apart]
        };
        let [near, far] = match by {
            Surface::Plane { normal, location } => {
                let off = dot(sub(*location, start), *normal) / dot(up, *normal);
                [off, off]
            }
            Surface::Cylinder { axis, radius } => {
                let seen = |to: [f64; 3]| cross(to, axis.direction);
                round(seen(sub(start, axis.origin)), seen(up), *radius)
            }
            Surface::Sphere { axis, radius } => round(sub(start, axis.origin), up, *radius),
            _ => return None,
        };
        // One that's less is on the line's other half, past the cone's point.
        let near = if near >= self.least { near } else { far };
        (far >= self.least).then_some([near, far])
    }

    /// The part of a turn round it that has `turn` in it, through which its lines meet `by`: its
    /// middle and half of it, or none if they do all the way round.
    fn stretch(&self, by: &Surface, turn: f64) -> Option<[f64; 2]> {
        let goes = |way: f64| {
            let misses = |part: f64| self.meets(by, turn + way * part * TAU).is_none();
            let first = (1..=PARTS).find(|&n| misses(part(n)))?;
            let (mut low, mut high) = (part(first - 1), part(first));
            for _ in 0..60 {
                let middle = low.midpoint(high);
                if misses(middle) {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            Some(low * TAU)
        };
        let (on, back) = (goes(1.0)?, goes(-1.0)?);
        Some([turn + (on - back) / 2.0, on.midpoint(back)])
    }
}

impl<'a> Read<'a> {
    fn of(body: Body<'a>) -> Self {
        let mut sides = vec![Vec::new(); body.description.edges.len()];
        for (face, edges) in (1u32..).zip(&body.topology.face_edges) {
            for &edge in edges {
                if let Some(faces) = place(edge).and_then(|at| sides.get_mut(at)) {
                    faces.push(face);
                }
            }
        }
        let faces = &body.description.faces;
        let mut joined = Joined::new(faces.len());
        for at in &sides {
            let &[a, b] = &at[..] else { continue };
            let surface = |face: u32| faces.get(place(face)?).map(|face| &face.surface);
            if let (Some(one), Some(other)) = (surface(a), surface(b))
                && one_surface(one, other)
            {
                // Each numbered from 1, and there, its surface being.
                joined.union(a - 1, b - 1);
            }
        }
        let mut merged: Vec<Merged> = Vec::new();
        let mut of: Vec<usize> = Vec::new();
        for (at, face) in (0u32..).zip(1u32..).take(faces.len()) {
            // Its first piece has been met, unless it's that itself.
            let first = usize::try_from(joined.find(at)).ok();
            let its = first.and_then(|first| of.get(first).copied());
            let its = its.unwrap_or_else(|| {
                merged.push(Merged::default());
                merged.len() - 1
            });
            of.push(its);
            if let Some(whole) = merged.get_mut(its) {
                whole.pieces.push(face);
            }
        }
        for (edge, at) in (1u32..).zip(&sides) {
            let here = at.iter().filter_map(|&face| of.get(place(face)?).copied());
            let here: BTreeSet<usize> = here.collect();
            for &face in &here {
                if let Some(face) = merged.get_mut(face) {
                    if here.len() > 1 {
                        face.edges.push(edge);
                    } else {
                        face.seams.push(edge);
                    }
                }
            }
        }
        Read {
            body,
            sides,
            merged,
            of,
        }
    }

    fn merged(&self, face: u32) -> Option<&Merged> {
        self.merged.get(*self.of.get(place(face)?)?)
    }

    /// Whether two faces are pieces of one.
    fn one(&self, a: u32, b: u32) -> bool {
        let of = |face| place(face).and_then(|at| self.of.get(at));
        of(a).is_some() && of(a) == of(b)
    }

    /// Whether they're of one cylinder, joined or not.
    fn one_cylinder(&self, a: u32, b: u32) -> bool {
        match (self.surface(a), self.surface(b)) {
            (Some(a @ Surface::Cylinder { .. }), Some(b)) => one_surface(a, b),
            _ => false,
        }
    }

    /// The faces `face` is in.
    fn pieces(&self, face: u32) -> &[u32] {
        self.merged(face).map_or(&[], |face| &face.pieces)
    }

    /// Its edges, but those where its pieces join.
    pub fn edges(&self, face: u32) -> &[u32] {
        self.merged(face).map_or(&[], |face| &face.edges)
    }

    fn seams(&self, face: u32) -> &[u32] {
        self.merged(face).map_or(&[], |face| &face.seams)
    }

    fn surface(&self, face: u32) -> Option<&'a Surface> {
        let faces = &self.body.description.faces;
        faces.get(place(face)?).map(|face| &face.surface)
    }

    fn is_flat(&self, face: u32) -> bool {
        matches!(self.surface(face), Some(Surface::Plane { .. }))
    }

    pub fn edge(&self, edge: u32) -> Option<&'a EdgeDescription> {
        self.body.description.edges.get(place(edge)?)
    }

    /// The very piece past `edge` from `face`: none past a seam.
    pub fn piece_past(&self, edge: u32, face: u32) -> Option<u32> {
        let mut faces = self.sides.get(place(edge)?)?.iter().copied();
        faces.find(|&other| !self.one(face, other))
    }

    /// The face past `edge` from `face`, by the first of its pieces: none past a seam.
    pub fn past(&self, edge: u32, face: u32) -> Option<u32> {
        self.pieces(self.piece_past(edge, face)?).first().copied()
    }

    /// The faces past any of `edges` from `face`, sorted.
    fn all_past(&self, edges: &[u32], face: u32) -> Vec<u32> {
        let past = edges.iter().filter_map(|&edge| self.past(edge, face));
        past.collect::<BTreeSet<u32>>().into_iter().collect()
    }

    /// Which of the faces past an uneven end of a hole about `axis` to name: the first that's
    /// neither flat across it, as what it ought to open in is, nor about it, as its own are; or
    /// the first; or, there being none, its own `wall`.
    pub fn named(&self, faces: &[u32], wall: u32, axis: &Axis) -> u32 {
        let is_its_own = |face: u32| match self.surface(face) {
            Some(Surface::Plane { normal, .. }) => parallel(*normal, axis.direction),
            surface => surface.is_some_and(|surface| is_about(surface, axis)),
        };
        let other = faces.iter().find(|&&face| !is_its_own(face));
        *other.or(faces.first()).unwrap_or(&wall)
    }

    /// Whether `face` is flat, and faces back along `out`, if only leaning.
    fn faces_back(&self, face: u32, out: [f64; 3]) -> bool {
        let Some(Surface::Plane { normal, .. }) = self.surface(face) else {
            return false;
        };
        let is_along = line_plane_angle(out, *normal).is_none_or(|by| by.ndeg() == 0);
        dot(*normal, out) < 0.0 && !is_along
    }

    /// How far `face` goes along `out` from `axis`'s origin, by its edges' ends and middles.
    fn goes(&self, face: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        let edges = self.edges(face).iter().chain(self.seams(face));
        let far = edges.map(|&edge| self.edge_goes(edge, axis, out));
        far.fold(f64::NEG_INFINITY, f64::max)
    }

    /// How far along `out` from `axis`'s origin `face` starts, alike.
    pub fn starts(&self, face: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        -self.goes(face, axis, out.map(|c| -c))
    }

    fn edge_goes(&self, edge: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        let Some(edge) = self.edge(edge) else {
            return f64::NEG_INFINITY;
        };
        let along = [edge.start, edge.middle, edge.end].map(|at| dot(sub(at, axis.origin), out));
        along.into_iter().fold(f64::NEG_INFINITY, f64::max)
    }

    /// Whether `edges`, each an arc of one circle or all of it, are all of it together: each
    /// of their vertices is on two of them, or twice on one.
    fn close(&self, edges: &[u32]) -> bool {
        let mut at: BTreeMap<u32, u32> = BTreeMap::new();
        for &edge in edges {
            let ends = match *self.ends(edge) {
                [one] => [one, one],
                [a, b] => [a, b],
                _ => return false,
            };
            for end in ends {
                *at.entry(end).or_default() += 1;
            }
        }
        at.values().all(|&count| count == 2)
    }

    /// The centre and the radius of the circle about `axis` that `edge` is on, if it's on one.
    fn circle(&self, edge: u32, axis: &Axis) -> Option<([f64; 3], f64)> {
        match &self.edge(edge)?.curve {
            EdgeCurve::Circle {
                axis: about,
                radius,
            } if one_line(axis, about) => Some((about.origin, *radius)),
            _ => None,
        }
    }

    /// Each edge of `face` that's one whole circle about `axis`, in one arc or several.
    fn rims(&self, face: u32, axis: &Axis) -> Vec<Rim> {
        let mut rims: Vec<Rim> = Vec::new();
        for &edge in self.edges(face) {
            let Some((center, radius)) = self.circle(edge, axis) else {
                continue;
            };
            let one = |rim: &&mut Rim| {
                nm(rim.radius - radius).abs() <= MEETS && nm(norm(sub(rim.center, center))) <= MEETS
            };
            match rims.iter_mut().find(one) {
                Some(rim) => rim.edges.push(edge),
                None => rims.push(Rim {
                    face,
                    edges: vec![edge],
                    radius,
                    center,
                }),
            }
        }
        rims.retain(|rim| self.close(&rim.edges));
        rims
    }

    /// The vertices an edge ends at.
    fn ends(&self, edge: u32) -> &[u32] {
        let ends = place(edge).and_then(|at| self.body.topology.edge_vertices.get(at));
        ends.map_or(&[], Vec::as_slice)
    }

    /// The edges of `face` that go on from one of `edges`, some of its own, at a vertex.
    pub fn beside(&self, edges: &[u32], face: u32) -> Vec<u32> {
        let ends: Vec<u32> = edges
            .iter()
            .flat_map(|&edge| self.ends(edge))
            .copied()
            .collect();
        let others = self.edges(face).iter().copied();
        let others = others.filter(|edge| !edges.contains(edge));
        others
            .filter(|&edge| self.ends(edge).iter().any(|end| ends.contains(end)))
            .collect()
    }

    /// `edge` and those of `face`'s others that are joined to it, through each other or not, by
    /// a vertex they share.
    pub fn loop_of(&self, edge: u32, face: u32) -> Vec<u32> {
        let mut left: Vec<u32> = self.edges(face).to_vec();
        let mut found = Vec::new();
        let mut reached: BTreeSet<u32> = self.ends(edge).iter().copied().collect();
        loop {
            let (joined, rest): (Vec<u32>, Vec<u32>) = left
                .into_iter()
                .partition(|&edge| self.ends(edge).iter().any(|end| reached.contains(end)));
            if joined.is_empty() {
                return found;
            }
            reached.extend(joined.iter().flat_map(|&edge| self.ends(edge)));
            found.extend(joined);
            left = rest;
        }
    }

    /// Where `face` ends farthest along `out`: its edge there, if that's one whole circle about
    /// `axis` with nothing of the face past it. Else the edges of the end it has.
    fn far_end(&self, face: u32, axis: &Axis, out: [f64; 3]) -> Result<Rim, Vec<u32>> {
        let along = |rim: &Rim| dot(sub(rim.center, axis.origin), out);
        let rims = self.rims(face, axis).into_iter();
        if let Some(rim) = rims.max_by(|a, b| along(a).total_cmp(&along(b)))
            && nm(self.goes(face, axis, out) - along(&rim)) <= MEETS
        {
            return Ok(rim);
        }
        let goes = |edge: &u32| self.edge_goes(*edge, axis, out);
        let edges = self.edges(face).iter().copied();
        let farthest = edges.max_by(|a, b| goes(a).total_cmp(&goes(b)));
        Err(farthest.map_or_else(Vec::new, |edge| self.loop_of(edge, face)))
    }

    /// Whether the flat face `flat` is in is outside that circle, as a hole's is, and not in
    /// it, as the end of a shaft is.
    fn is_outside(&self, flat: &Rim, axis: &Axis) -> bool {
        let beyond = |at| nm(point_to_line(at, axis.origin, axis.direction) - flat.radius) > MEETS;
        let others = self.edges(flat.face).iter();
        let others = others.filter(|edge| !flat.edges.contains(edge));
        let mut others = others.filter_map(|&edge| self.edge(edge));
        others.any(|edge| [edge.start, edge.middle, edge.end].into_iter().any(beyond))
    }

    /// Whether the round `wall` is a shaft's and not a hole's, by what it ends at. The first
    /// flat face it comes to, straight or by faces about its axis, faces on out or back. A
    /// shaft's end faces out and is in the circle; what a shaft stands on faces back and is
    /// outside it. A hole's faces are the other way about.
    ///
    /// The wall's own orientation can't say: a cylinder's frame is left-handed in a mirrored
    /// body, and a description doesn't tell. A bar that ends in no such face at either end, a
    /// handle between two round posts, is taken for a hole, which opens in no flat face.
    fn is_shaft(&self, wall: u32, axis: &Axis) -> bool {
        let back = axis.direction.map(|c| -c);
        [axis.direction, back].into_iter().any(|out| {
            let mut met = BTreeSet::from([wall]);
            let mut face = wall;
            loop {
                let Ok(rim) = self.far_end(face, axis, out) else {
                    return false;
                };
                let [next] = self.all_past(&rim.edges, face)[..] else {
                    return false;
                };
                match self.surface(next) {
                    Some(Surface::Plane { normal, .. }) => {
                        let flat = Rim { face: next, ..rim };
                        return (dot(*normal, out) > 0.0) != self.is_outside(&flat, axis);
                    }
                    Some(surface) if is_about(surface, axis) && met.insert(next) => face = next,
                    _ => return false,
                }
            }
        })
    }

    /// Whether `face` is about `axis`, and goes on along `out` past `from`.
    fn leads_on(&self, face: u32, axis: &Axis, out: [f64; 3], from: [f64; 3]) -> bool {
        self.surface(face)
            .is_some_and(|surface| is_about(surface, axis))
            && nm(self.goes(face, axis, out) - dot(sub(from, axis.origin), out)) > MEETS
    }

    /// Where a hole goes on from the flat face `flat` is in, its edge there: the face's other
    /// edge about `axis`, one whole circle, and the face that leads on out past all of it. It's
    /// a wider one where the face is a counterbore's floor, and a narrower where it faces
    /// `back`, the end of a relief.
    fn goes_on(&self, flat: &Rim, back: bool, axis: &Axis, out: [f64; 3]) -> Option<(Rim, u32)> {
        // A face in one piece, or joined, can't go past a circle about it, so that's all of it.
        let is_other = |rim: &Rim| {
            let past = nm(rim.radius - flat.radius);
            if back { past < 0 } else { past > 0 }
        };
        let other = self.rims(flat.face, axis).into_iter().find(is_other)?;
        let [on] = self.all_past(&other.edges, flat.face)[..] else {
            return None;
        };
        let leads = self.leads_on(on, axis, out, flat.center);
        leads.then_some((other, on))
    }

    /// A face about `axis` that leads on out past a part of the flat face `flat` is in, and its
    /// radius where they meet, if it and what's past it about the axis, as a chamfer at its
    /// mouth is, end just as far as `to`: what's left of a counterbore that breaks out through
    /// its plate's side. A whole one is none.
    pub fn broken(
        &self,
        flat: &Rim,
        axis: &Axis,
        out: [f64; 3],
        to: [f64; 3],
    ) -> Option<(u32, f64)> {
        if self.goes_on(flat, false, axis, out).is_some() {
            return None;
        }
        // The next of the faces about the axis past `face`, going out from `from`.
        let next = |face: u32, from: [f64; 3]| {
            let mut past = self.all_past(self.edges(face), face).into_iter();
            past.find(|&next| self.leads_on(next, axis, out, from))
        };
        let as_far = |face: u32| {
            let mut last = self.leads_on(face, axis, out, flat.center).then_some(face);
            let mut far = f64::NEG_INFINITY;
            // Each goes farther out, so it ends.
            while let Some(face) = last {
                far = self.goes(face, axis, out);
                last = next(face, on_axis(axis, out, far));
            }
            nm(far - dot(sub(to, axis.origin), out)).abs() <= MEETS
        };
        self.edges(flat.face).iter().find_map(|&edge| {
            let face = self.past(edge, flat.face).filter(|&face| as_far(face))?;
            Some((face, self.offs(&[edge], axis).next()?))
        })
    }

    /// Where the way `out` comes out in a flat face across `axis` and in others too, as a
    /// relief whose mouth runs into its plate's chamfer does: its edge in that face, in part a
    /// circle, and the face of the hole it's the end of.
    pub fn torn(&self, way: &Way, axis: &Axis, out: [f64; 3]) -> Option<(Rim, u32)> {
        let (End::Uneven(past), Some(last)) = (&way.end, way.steps.last()) else {
            return None;
        };
        let is_open = |face: &&u32| {
            let normal = match self.surface(**face) {
                Some(Surface::Plane { normal, .. }) => *normal,
                _ => return false,
            };
            parallel(normal, axis.direction) && dot(normal, out) > 0.0
        };
        let face = *past.iter().find(is_open)?;
        let edges = self.edges(face).iter().copied();
        let edges = edges.filter(|&edge| self.past(edge, face) == Some(last.face));
        let edges: Vec<u32> = edges.collect();
        let at = self.edge(*edges.first()?)?.start;
        Some((
            Rim {
                face,
                edges,
                radius: point_to_line(at, axis.origin, axis.direction),
                center: on_axis(axis, out, dot(sub(at, axis.origin), out)),
            },
            last.face,
        ))
    }

    /// Each end and middle of `edges`.
    fn places(&self, edges: &[u32]) -> impl Iterator<Item = [f64; 3]> {
        let edges = edges.iter().filter_map(|&edge| self.edge(edge));
        edges.flat_map(|edge| [edge.start, edge.middle, edge.end])
    }

    /// How far off `axis` each of them is.
    fn offs(&self, edges: &[u32], axis: &Axis) -> impl Iterator<Item = f64> {
        let places = self.places(edges);
        places.map(|at| point_to_line(at, axis.origin, axis.direction))
    }

    /// How near `edge` comes to `axis`: just so if it's straight, or a circle's about a line
    /// along it; else by its ends and its middle.
    fn off(&self, edge: u32, axis: &Axis) -> f64 {
        let Some(about) = self.edge(edge) else {
            return f64::INFINITY;
        };
        let along = normalize(axis.direction);
        // Seen along the axis, which is the origin.
        let seen = |at: [f64; 3]| {
            let to = sub(at, axis.origin);
            sub(to, along.map(|c| c * dot(to, along)))
        };
        let near = self.offs(&[edge], axis).fold(f64::INFINITY, f64::min);
        match &about.curve {
            curve if curve.is_straight() => {
                let (from, way) = (seen(about.start), sub(seen(about.end), seen(about.start)));
                let part = (-dot(from, way) / dot(way, way)).clamp(0.0, 1.0);
                // No number, if it's along the axis: as near all along it.
                near.min(norm([0, 1, 2].map(|i| from[i] + part * way[i])))
            }
            EdgeCurve::Circle { axis: its, radius } if parallel(its.direction, along) => {
                let middle = seen(its.origin);
                if self.turns_past(edge, its, middle.map(|c| -c)) {
                    near.min((norm(middle) - radius).abs())
                } else {
                    near
                }
            }
            _ => near,
        }
    }

    /// Whether the flat `face`, none of whose edges `axis` meets, has it going through it: a way
    /// out from it, seen along it, crosses the face's edges an odd number of times.
    fn covers(&self, face: u32, axis: &Axis) -> bool {
        let edges = self.edges(face).iter();
        let turns: Vec<Turn> = edges.filter_map(|&edge| self.turn(edge, axis)).collect();
        let ends = turns
            .iter()
            .flat_map(|turn| [turn.from, turn.from + turn.by]);
        let way = clear_of(ends);
        !turns
            .iter()
            .filter(|turn| turn.takes(way))
            .count()
            .is_multiple_of(2)
    }

    /// Whether `face`, which a hole of `radius` about `axis` meets at `from` as it goes out along
    /// `out`, is in the way of it: nearer the axis than that, or right across it. A flat one is
    /// if it faces back up the hole.
    fn blocks(&self, face: u32, axis: &Axis, radius: f64, out: [f64; 3], from: [f64; 3]) -> bool {
        let is_in = |off: f64| nm(off - radius) < -MEETS;
        match self.surface(face) {
            Some(Surface::Plane { .. }) => {
                let mut edges = self.edges(face).iter();
                self.faces_back(face, out)
                    && (edges.any(|&edge| is_in(self.off(edge, axis))) || self.covers(face, axis))
            }
            // A ball's own edges don't say how near the axis it comes at its far side.
            Some(Surface::Sphere { axis: its, .. }) => {
                let level = |at: [f64; 3]| nm(dot(sub(at, from), out));
                if level(its.origin) > MEETS {
                    // Wider past there: a cavity, if the hole doesn't go on out of it as wide.
                    let far = self.far_end(face, axis, out);
                    return !far.is_ok_and(|far| level(far.center) > MEETS && !is_in(far.radius));
                }
                // A hole's round bottom, or the outside of a ball that it comes out of.
                let [_, widest] = self.radii(face, axis);
                nm(widest - point_to_line(from, axis.origin, axis.direction)) <= MEETS
            }
            Some(surface) if is_about(surface, axis) => is_in(self.radii(face, axis)[0]),
            _ => false,
        }
    }

    /// How near `face`, about `axis`, comes to it, and how far from it: by its edges' ends and
    /// middles, and a ball's or a ring's own middle where it goes on past that both ways. Where
    /// no edge about the axis is as near as any, what's cut through its narrow end took that
    /// away, and the edge it left may come nearer between those places ([`Read::comes`]).
    fn radii(&self, face: u32, axis: &Axis) -> [f64; 2] {
        let edges = [self.edges(face), self.seams(face)].concat();
        let offs = self.offs(&edges, axis);
        let [near, far] = offs.fold([f64::INFINITY, 0.0], |[near, far], off: f64| {
            [near.min(off), far.max(off)]
        });
        let is_near = |(_, radius): ([f64; 3], f64)| nm(radius - near) <= MEETS;
        let mut circles = edges.iter().filter_map(|&edge| self.circle(edge, axis));
        let near = if circles.any(is_near) {
            near
        } else {
            near.min(self.comes(face, axis))
        };
        let is_both_ways = |origin: [f64; 3]| {
            let middle = Axis { origin, ..*axis };
            let ways = [axis.direction, axis.direction.map(|c| -c)];
            ways.iter()
                .all(|&out| nm(self.goes(face, &middle, out)) > MEETS)
        };
        match self.surface(face) {
            Some(Surface::Sphere { axis: its, radius }) if is_both_ways(its.origin) => {
                [near, far.max(*radius)]
            }
            Some(Surface::Torus {
                axis: its,
                major_radius,
                minor_radius,
            }) if is_both_ways(its.origin) => {
                // Through its throat, or round its outside: its seam's middle is on that side.
                let mut middles = self.seams(face).iter().filter_map(|&edge| self.edge(edge));
                let is_throat = middles.any(|seam| {
                    let off = point_to_line(seam.middle, axis.origin, axis.direction);
                    off < *major_radius
                });
                if is_throat {
                    [near.min(major_radius - minor_radius), far]
                } else {
                    [near, far.max(major_radius + minor_radius)]
                }
            }
            _ => [near, far],
        }
    }

    /// How near `axis` a face about it may come where one of its edges isn't about it too, as
    /// one that a port or a slope left isn't. A cone's nearest place is on such an edge, and
    /// it's worked out where that's a port's or a slope's; else it's as near as the whole
    /// surface comes, as any other face's is.
    fn comes(&self, face: u32, axis: &Axis) -> f64 {
        match self.surface(face) {
            Some(Surface::Cone { .. }) => self.cone_comes(face, axis).unwrap_or(0.0),
            Some(Surface::Cylinder { radius, .. }) => *radius,
            Some(Surface::Torus {
                major_radius,
                minor_radius,
                ..
            }) => (major_radius - minor_radius).max(0.0),
            _ => 0.0,
        }
    }

    /// How near `axis` a cone about it comes on any of its edges that aren't about it too:
    /// infinite for none of them. None if one of them isn't a port's or a slope's.
    fn cone_comes(&self, face: u32, axis: &Axis) -> Option<f64> {
        let cone = Ruled::cone(self.surface(face)?, axis)?;
        let mut comes = self.loose(face, axis).map(|edge| {
            let by = self.surface(self.past(edge, face)?)?;
            self.edge_comes(edge, &cone, by, axis)
        });
        comes.try_fold(f64::INFINITY, |least, its| Some(least.min(its?)))
    }

    /// The edges of `face` that aren't about `axis`.
    fn loose(&self, face: u32, axis: &Axis) -> impl Iterator<Item = u32> {
        let edges = self.edges(face).iter().copied();
        edges.filter(|&edge| self.circle(edge, axis).is_none())
    }

    /// How near `axis` an edge comes where `cone`, about it, meets `by`: none if that isn't a
    /// port's or a slope's.
    ///
    /// Where each line up the cone meets `by`, the edge is on a curve that goes round it once.
    /// Else it's on one round the stretch of lines that do: over their nearer places one way,
    /// and back over their farther ones. A place on either is given by an angle, a whole turn
    /// all the way round, so an edge is the way from its start to its end that has its middle on
    /// it.
    fn edge_comes(&self, edge: u32, cone: &Ruled, by: &Surface, axis: &Axis) -> Option<f64> {
        if !matches!(by, Surface::Plane { .. } | Surface::Cylinder { .. }) {
            return None;
        }
        let about = self.edge(edge)?;
        let places = [about.start, about.middle, about.end].map(|at| {
            let off = point_to_line(at, axis.origin, axis.direction);
            (angle(axis, sub(at, axis.origin)), off)
        });
        let [(first, _), between, _] = places;
        let near = places.iter().map(|&(_, off)| off);
        let near = near.fold(f64::INFINITY, f64::min);
        // Straight up one of them, if it's to the cone's point, which is at no turn.
        if about.curve.is_straight() {
            return Some(near);
        }
        let is_farther = |(turn, off): (f64, f64)| {
            let meets = cone.meets(by, turn);
            meets.is_some_and(|[near, far]| (far - off).abs() < (off - near).abs())
        };
        let stretch = cone.stretch(by, first);
        let [start, middle, end] = places.map(|place| match stretch {
            None => place.0,
            Some([middle, half]) => {
                let round = libm::acos((short(place.0 - middle) / half).clamp(-1.0, 1.0));
                if is_farther(place) { -round } else { round }
            }
        });
        let is_whole = self.close(&[edge]);
        let goes = if is_whole {
            TAU
        } else {
            let on = |from: f64, to: f64| (to - from).rem_euclid(TAU);
            let goes = on(start, middle) + on(middle, end);
            // More than a turn on is less than one back.
            if goes > TAU { goes - 2.0 * TAU } else { goes }
        };
        let off = |part: f64| {
            let round = start + part * goes;
            let (turn, is_farther) = match stretch {
                None => (round, is_farther(between)),
                Some([middle, half]) => (middle + half * libm::cos(round), libm::sin(round) < 0.0),
            };
            let meets = cone.meets(by, turn);
            meets.map_or(
                f64::INFINITY,
                |[near, far]| if is_farther { far } else { near },
            )
        };
        Some(near.min(least(off, is_whole)))
    }

    /// `face` as what a rod of `radius` about `axis` may go out into along `out`: none if it's no
    /// port or ball, nor round about the axis, or is nowhere near the rod.
    fn hollow(&self, face: u32, axis: &Axis, radius: f64, out: [f64; 3]) -> Option<Hollow<'a>> {
        let surface = self.surface(face)?;
        let (its, off) = match surface {
            Surface::Cylinder { axis: its, radius } => (its, apart(axis, its) - radius),
            Surface::Sphere { axis: its, .. } => (its, 0.0),
            Surface::Cone { axis: its, .. } if one_line(axis, its) => (its, 0.0),
            _ => return None,
        };
        if off > radius {
            return None;
        }
        let is_ball = matches!(surface, Surface::Sphere { .. });
        let is_along = !is_ball && parallel(its.direction, out);
        let way = if is_along { out } else { its.direction };
        let faces = self.merged.iter().filter_map(|face| face.pieces.first());
        let is_part = |other: u32| !is_along && self.one_cylinder(face, other);
        let is_its = |&other: &u32| self.one(face, other) || is_part(other);
        let walls: Vec<u32> = faces.copied().filter(is_its).collect();
        let back = out.map(|c| -c);
        let span = |&wall: &u32| {
            if is_ball {
                return [f64::NEG_INFINITY, f64::INFINITY];
            }
            // More of a hole, with no edge of its own at its near end, is open from the far side
            // of whatever cut that.
            let is_open = is_along
                && self.far_end(wall, its, back).is_err_and(|ends| {
                    let mut ends = ends.into_iter();
                    ends.all(|edge| self.circle(edge, its).is_none())
                });
            let from = if is_open {
                f64::NEG_INFINITY
            } else {
                self.starts(wall, its, way)
            };
            [from, self.goes(wall, its, way)]
        };
        let spans = walls.iter().map(span).collect();
        // One that's all before the middle, as the hole's own is, goes round none of its far
        // side.
        let goes = |edge: &u32| {
            let mut places = self.places(slice::from_ref(edge));
            places.any(|at| past_middle(surface, at, out).is_some_and(|past| nm(past) > -MEETS))
        };
        let edges = walls.iter().flat_map(|&wall| self.edges(wall)).copied();
        let turns = edges.filter(goes).filter_map(|edge| self.turn(edge, its));
        let turns = turns.collect();
        Some(Hollow {
            walls,
            surface,
            axis: its,
            is_along,
            way,
            spans,
            turns,
        })
    }

    /// What `from`, a port or a ball that a rod of `radius` about `axis` goes across along `out`,
    /// opens into where the rod may go on. Not a ball, since what's left of one doesn't say how
    /// much of it there was.
    ///
    /// Nor the outside of a body or a boss, which is round too. That's told by what's in it:
    /// nothing is in what's been taken out of a body, so what an edge of `from` is well inside,
    /// between its ends, is solid.
    fn opens_into(
        &self,
        from: &Hollow,
        axis: &Axis,
        radius: f64,
        out: [f64; 3],
    ) -> Vec<Hollow<'a>> {
        /// So far in, in nanometres, isn't on its side, however an edge there was worked out.
        const WELL_IN: i64 = 1_000;
        let walls = from.walls.iter();
        let past = walls.flat_map(|&wall| self.all_past(self.edges(wall), wall));
        let past: BTreeSet<u32> = past.collect();
        let into = past.into_iter().filter_map(|face| {
            let into = self.hollow(face, axis, radius, out)?;
            let (its, way) = (into.axis, into.way);
            let (starts, goes) = (self.starts(face, its, way), self.goes(face, its, way));
            let is_in = |at: [f64; 3]| {
                let along = dot(sub(at, its.origin), way);
                nm(within(into.surface, at)) > WELL_IN && along > starts && along < goes
            };
            let mut others = from.walls.iter().flat_map(|&wall| {
                let edges = self.edges(wall).iter().copied();
                edges.filter(move |&edge| self.past(edge, wall) != Some(face))
            });
            let is_solid = self.is_shaft(face, its)
                || others.any(|edge| self.places(&[edge]).any(is_in));
            let is_ball = matches!(into.surface, Surface::Sphere { .. });
            (!is_ball && !is_solid).then_some(into)
        });
        into.collect()
    }

    /// How far along `out` a rod of `radius` about `axis`, gone into `by`, a port or a ball
    /// across it, meets that one's far side, or the far side of what it goes on into from there:
    /// none if it isn't one, or doesn't stop it.
    ///
    /// It's the least, round the rod's side, of where its lines come out: those in from its side
    /// come out of what's round farther on. A line that comes out where there's none of that
    /// side, as where a groove is cut along a hole's mouth, is stopped by nothing there, nor one
    /// that comes out into more of the hole; and one that comes out in another port goes on to
    /// the far side of that. One past the end of a port's own wall, over a drill's point, goes
    /// no farther than the port's middle: it does, but by how much isn't worked out.
    fn far_side(&self, by: u32, axis: &Axis, radius: f64, out: [f64; 3]) -> Option<f64> {
        let first = self.hollow(by, axis, radius, out);
        // With what that opens into, and what each of those does, each once.
        let mut hollows = vec![first.filter(|by| !by.is_along)?];
        let mut asked = 0;
        while let Some(from) = hollows.get(asked) {
            asked += 1;
            if from.is_along {
                continue;
            }
            let into = self.opens_into(from, axis, radius, out).into_iter();
            let is_new = |into: &Hollow| {
                let mut met = hollows.iter().flat_map(|met| &met.walls);
                !met.any(|wall| into.walls.contains(wall))
            };
            let into: Vec<Hollow> = into.filter(is_new).collect();
            hollows.extend(into);
        }
        let rod = Ruled::rod(axis, radius, out);
        let leaves = |part: f64| {
            let turn = part * TAU;
            let [start, up] = rod.line(turn);
            let on = |far: f64| [0, 1, 2].map(|i| start[i] + far * up[i]);
            let mut left: Vec<&Hollow> = hollows.iter().rev().collect();
            let mut next = left.pop();
            let mut reached: Option<f64> = None;
            while let Some(hollow) = next {
                // One it's in by a hair may be missed by a hair.
                let meets = rod.meets(hollow.surface, turn);
                let Some([near, far]) = meets.or(reached.map(|far| [far, far])) else {
                    return f64::INFINITY;
                };
                let is_beside = hollow.is_beside(on(far));
                let far = if is_beside { far } else { near.midpoint(far) };
                let far = reached.map_or(far, |reached| far.max(reached));
                reached = Some(far);
                let into = left.iter().position(|into| into.holds(on(far)));
                next = into.map(|into| left.remove(into));
                match next {
                    Some(into) if into.is_along => return f64::INFINITY,
                    None if is_beside && !hollow.is_there(on(far)) => return f64::INFINITY,
                    _ => {}
                }
            }
            reached.unwrap_or(f64::INFINITY)
        };
        let far = least(leaves, true);
        far.is_finite().then_some(far)
    }

    /// How far along `out` a rod of `radius` about `axis` meets the far side of what `face`,
    /// about it too, runs out into: the nearest of the ports and balls it ends at, none if it
    /// ends whole or at no such thing.
    fn runs_into(&self, face: u32, axis: &Axis, radius: f64, out: [f64; 3]) -> Option<f64> {
        let ends = self.far_end(face, axis, out).err()?;
        // The side of a bar that it comes out through is past the bar's middle.
        let is_into = |edge: &&u32| {
            let by = self.past(**edge, face).and_then(|by| self.surface(by));
            let mut places = self.places(slice::from_ref(*edge));
            by.is_some_and(|by| {
                places.any(|at| past_middle(by, at, out).is_some_and(|past| nm(past) < -MEETS))
            })
        };
        let into: Vec<u32> = ends.iter().filter(is_into).copied().collect();
        let far = self.all_past(&into, face).into_iter();
        let far = far.filter_map(|by| self.far_side(by, axis, radius, out));
        far.min_by(f64::total_cmp)
    }

    /// How far along `out` a rod of `radius` about `axis` meets `face`, which is in its way:
    /// never said to be farther than it does. None if that isn't known.
    ///
    /// A flat face that leans is met at the rod's side. What's in the way of a ball, or of a
    /// ring, is past its middle, as a hole's round bottom is, but where some of it is nearer
    /// than that. A cone or a narrower wall is met where it starts, as what closes a hole is;
    /// or, where a port or a ball took all of that, no farther than the far side of it, nor than
    /// where a cone that narrows is as narrow as the rod.
    fn begins(&self, face: u32, axis: &Axis, radius: f64, out: [f64; 3]) -> Option<f64> {
        let starts = self.starts(face, axis, out);
        let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
        let nearest = |middle: f64, round: f64| {
            if nm(starts - middle) < -MEETS {
                middle - round
            } else {
                middle
            }
        };
        // An arc of where it starts, if that's about the axis.
        let is_met = |&edge: &u32| {
            let circle = self.circle(edge, axis);
            circle.is_some_and(|(center, _)| nm(along(center) - starts) <= MEETS)
        };
        let surface = self.surface(face)?;
        let first = match surface {
            Surface::Plane { normal, .. } if parallel(*normal, out) => return Some(starts),
            Surface::Plane { normal, location } => {
                let facing = dot(*normal, out);
                let aside = norm(sub(*normal, out.map(|c| c * facing)));
                let level = dot(sub(*location, axis.origin), *normal);
                return Some((level + radius * aside) / facing);
            }
            Surface::Sphere { axis: its, radius } => {
                return Some(nearest(along(its.origin), *radius));
            }
            Surface::Torus {
                axis: its,
                minor_radius,
                ..
            } => return Some(nearest(along(its.origin), *minor_radius)),
            _ if self.edges(face).iter().any(is_met) => return Some(starts),
            Surface::Cone {
                axis: its,
                radius: wide,
                half_angle,
            } => {
                // How much wider it is for each 1 along `out`.
                let widens = libm::tan(*half_angle) * dot(its.direction, out);
                if widens < 0.0 {
                    starts.max(along(its.origin) + (radius - wide) / widens)
                } else {
                    starts
                }
            }
            _ => starts,
        };
        self.loose(face, axis).try_fold(first, |first, edge| {
            let by = self.past(edge, face)?;
            match self.surface(by)? {
                // One that faces back is in the way itself.
                Surface::Plane { .. } => Some(first),
                Surface::Cylinder { .. } | Surface::Sphere { .. } => {
                    let far = self.far_side(by, axis, radius, out);
                    Some(first.min(far.unwrap_or(f64::INFINITY)))
                }
                _ => None,
            }
        })
    }

    /// The part of a turn about `axis` that `edge` takes, none if it ends in line with its
    /// start, unless it goes all round. It turns the short way to its middle, and from there to
    /// its end: so one that goes out past its end and back, as a port's does in a hole's wall,
    /// turns no farther than to that.
    fn turn(&self, edge: u32, axis: &Axis) -> Option<Turn> {
        /// So little of a turn, in radians, is none: a nanometre, a millimetre off the axis.
        const NONE: f64 = 1e-6;
        let about = self.edge(edge)?;
        let to = [about.start, about.middle, about.end].map(|at| sub(at, axis.origin));
        let [from, middle, end] = to.map(|to| angle(axis, to));
        if self.close(&[edge]) {
            // Its middle is across a circle from its start, and seen from in the circle the two
            // are more than a quarter turn apart.
            let along = normalize(axis.direction);
            let [start, across, _] = to.map(|to| cross(to, along));
            return (dot(start, across) < 0.0).then_some(Turn { from, by: TAU });
        }
        let by = short(middle - from) + short(end - middle);
        (by.abs() > NONE).then_some(Turn { from, by })
    }

    /// Whether the part of a turn about `axis` that `edge` takes has the direction `to` in it.
    fn turns_past(&self, edge: u32, axis: &Axis, to: [f64; 3]) -> bool {
        let turn = self.turn(edge, axis);
        turn.is_some_and(|turn| turn.takes(angle(axis, to)))
    }

    /// How far along `out` from `axis`'s origin a plane of `normal`, which faces back along
    /// `out`, first meets `face`, which is about the axis, in `edge`. In a cylinder it's where
    /// the plane leans nearest, if the edge goes past there, or an end of it.
    fn meets_at(&self, edge: u32, face: u32, normal: [f64; 3], axis: &Axis, out: [f64; 3]) -> f64 {
        let Some(about) = self.edge(edge) else {
            return f64::INFINITY;
        };
        let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
        let ends = along(about.start).min(along(about.end));
        if parallel(normal, out) {
            return ends;
        }
        let Some(Surface::Cylinder { radius, .. }) = self.surface(face) else {
            // Of no other is it worked out, and no place of it is nearer than where it starts.
            return self.starts(face, axis, out);
        };
        let facing = dot(normal, out);
        let aside = sub(normal, out.map(|c| c * facing));
        if !self.turns_past(edge, axis, aside.map(|c| -c)) {
            return ends;
        }
        let level = dot(sub(about.start, axis.origin), normal) / facing;
        ends.min(level + radius * norm(aside) / facing)
    }

    /// What closes a hole of `radius` past `edges` of its `face`: each face past one of them
    /// that's [in the way](Read::blocks), whatever is cut across it there, since the rest of it
    /// is still in a screw's. So a flat bottom that an oil hole is drilled across closes it, and
    /// a rib across a hole; and what a slot is cut in, the lip of a T-slot, and the end of a
    /// relief close nothing. One about the axis is met at the face's end. The far side of a port
    /// that the hole runs out into isn't joined to it ([`Read::runs_into`]).
    fn closed_by(
        &self,
        edges: &[u32],
        face: u32,
        axis: &Axis,
        radius: f64,
        out: [f64; 3],
    ) -> Option<Closed> {
        let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
        let end = self.goes(face, axis, out);
        let closed_at = |by: u32| -> Option<f64> {
            let shared = edges.iter().copied();
            let shared = shared.filter(|&edge| self.past(edge, face) == Some(by));
            // Two faces about one axis meet in circles about it.
            let meets = shared
                .clone()
                .filter_map(|edge| Some(self.edge(edge)?.start));
            let from = meets.max_by(|a, b| along(*a).total_cmp(&along(*b)))?;
            let far = match self.surface(by)? {
                &Surface::Plane { normal, .. } => shared
                    .map(|edge| self.meets_at(edge, face, normal, axis, out))
                    .fold(f64::INFINITY, f64::min),
                _ if nm(end - along(from)) <= MEETS => along(from),
                _ => return None,
            };
            self.blocks(by, axis, radius, out, from).then_some(far)
        };
        let past = self.all_past(edges, face).into_iter();
        let mut closing: Vec<(f64, u32)> =
            past.filter_map(|by| Some((closed_at(by)?, by))).collect();
        // Of those as near to the nanometre, the first by number, whichever way up it is.
        closing.sort_by_key(|&(far, by)| (nm(far), by));
        let [(far, face), ref others @ ..] = closing[..] else {
            return None;
        };
        Some(Closed {
            face,
            with: others.iter().map(|(_, face)| *face).collect(),
            at: on_axis(axis, out, far),
        })
    }

    /// From the hole's wall out along `out`, a unit vector, to the face it leaves its plate by,
    /// or what ends it (section 2.3): on through each face about its axis that's nowhere
    /// narrower than the wall, and through each flat face that leaves the wall's width open and
    /// leads on from its whole edge.
    fn way(&self, wall: u32, axis: &Axis, out: [f64; 3]) -> Way {
        let radius = match self.surface(wall) {
            Some(Surface::Cylinder { radius, .. }) => *radius,
            // A wall is always one.
            _ => 0.0,
        };
        let along = |rim: &Rim| nm(dot(sub(rim.center, axis.origin), out));
        let is_slim = |off: f64| nm(off - radius) < -MEETS;
        let uneven = |edges: &[u32], face: u32| End::Uneven(self.all_past(edges, face));
        let closed_by = |edges: &[u32], face: u32| {
            let closed = self.closed_by(edges, face, axis, radius, out);
            closed.map(End::Closed)
        };
        // By a ledge or a rib partway, or by what's left of its end where that's cut across.
        let closed_partway = |face: u32| {
            let rims = self.rims(face, axis);
            let is_loose = |edge: &&u32| !rims.iter().any(|rim| rim.edges.contains(edge));
            let loose = self.edges(face).iter().filter(is_loose);
            let loose: Vec<u32> = loose.copied().collect();
            closed_by(&loose, face)
        };
        let closed = |face: u32, rim: &Rim| {
            End::Closed(Closed {
                face,
                with: Vec::new(),
                at: rim.center,
            })
        };
        let mut steps: Vec<Step> = Vec::new();
        let first = match (self.far_end(wall, axis, out), closed_partway(wall)) {
            (Ok(rim), None) => rim,
            (far, closed) => {
                let end = |edges: &Vec<u32>| uneven(edges, wall);
                let end = closed.or_else(|| far.as_ref().err().map(end));
                return Way {
                    rim: far.ok(),
                    steps,
                    end: end.unwrap_or(End::Uneven(Vec::new())),
                    // With no floor before it, nothing comes to that.
                    lets: f64::INFINITY,
                };
            }
        };
        let mut rim = first.clone();
        // Each turn goes farther out, so it ends.
        let end = loop {
            let past = self.all_past(&rim.edges, rim.face);
            let [next] = past[..] else {
                break closed_by(&rim.edges, rim.face).unwrap_or(End::Uneven(past));
            };
            let from = Rim {
                face: next,
                ..rim.clone()
            };
            let (flat, start, face) = match self.surface(next) {
                Some(Surface::Plane { normal, .. }) => {
                    let back = dot(*normal, out) < 0.0;
                    match self.goes_on(&from, back, axis, out) {
                        Some((edge, on)) if !is_slim(edge.radius) => (Some(from), edge, on),
                        _ if back => {
                            break closed_by(&rim.edges, rim.face).unwrap_or(End::Uneven(past));
                        }
                        _ => break End::Flat(from),
                    }
                }
                Some(surface) if is_about(surface, axis) => (None, from, next),
                _ => break End::Uneven(past),
            };
            let [narrowest, widest] = self.radii(face, axis);
            let far = self.far_end(face, axis, out);
            // It goes back round the hole's mouth, as the crown of a boss does, so that's what
            // the hole opens in.
            if far.as_ref().is_ok_and(|far| along(far) <= along(&start)) {
                break End::Uneven(vec![face]);
            }
            // A ball that nothing whole leads on out of is wider past its edge, and closes at
            // its far side.
            let is_ball = matches!(self.surface(face), Some(Surface::Sphere { .. }));
            if is_slim(narrowest) || (is_ball && far.is_err()) {
                break closed(face, &start);
            }
            steps.push(Step {
                flat,
                face,
                start,
                narrowest,
                widest,
                end: far.as_ref().ok().cloned(),
            });
            match (far, closed_partway(face)) {
                (Ok(far), None) => rim = far,
                (_, Some(end)) => break end,
                (Err(edges), None) => break uneven(&edges, face),
            }
        };
        let lets = match (&end, steps.last()) {
            (End::Uneven(_), Some(last)) => {
                let own = steps.iter().flat_map(Step::faces);
                let own = own.chain(self.pieces(wall).first().copied());
                self.lets_past(last.face, own.collect(), axis, out)
            }
            _ => f64::INFINITY,
        };
        Way {
            rim: Some(first),
            steps,
            end,
            lets,
        }
    }

    /// How near `axis` a hole comes past `face`, the last of its `own` as it's read from its
    /// wall, about the axis and ending unevenly along `out`: by every other face from there on,
    /// each about the axis or flat across it, that what's left of the edges between them joins
    /// to it, or the round wall of a port that they both run into. None at all, if one's right
    /// across it.
    fn lets_past(&self, face: u32, own: BTreeSet<u32>, axis: &Axis, out: [f64; 3]) -> f64 {
        let from = self.starts(face, axis, out);
        let mut near = f64::INFINITY;
        let mut met = own;
        // Each with whether it's the hole's own.
        let mut left = vec![(face, true)];
        while let Some((face, is_own)) = left.pop() {
            for next in self.all_past(self.edges(face), face) {
                let comes = match self.surface(next) {
                    Some(Surface::Plane { normal, .. }) if parallel(*normal, axis.direction) => {
                        let offs = self.edges(next).iter().map(|&edge| self.off(edge, axis));
                        let near = offs.fold(f64::INFINITY, f64::min);
                        Some(if self.covers(next, axis) { 0.0 } else { near })
                    }
                    Some(surface) if is_about(surface, axis) => Some(self.radii(next, axis)[0]),
                    Some(Surface::Plane { .. }) | None => continue,
                    Some(_) => None,
                };
                let is_past = nm(self.starts(next, axis, out) - from) >= -MEETS;
                if comes.map_or(is_own, |_| is_past) && met.insert(next) {
                    near = near.min(comes.unwrap_or(f64::INFINITY));
                    left.push((next, comes.is_some()));
                }
            }
        }
        near
    }

    /// How far along `out` a rod of `radius` about `axis` goes, from where a hole's last face
    /// starts or its whole end is: to the nearest face [in its way](Read::blocks), or the far
    /// side of a port that the hole, or a wider one on from there about its axis, [runs out
    /// into](Read::runs_into). At `from` itself where how far one is isn't known, and none if
    /// there's none.
    ///
    /// Not looked at: a round face that's neither about the axis nor the end of one that is, as
    /// a boss's across a gap.
    fn stands_past(&self, from: f64, axis: &Axis, radius: f64, out: [f64; 3]) -> Option<f64> {
        let along = |at: &[f64; 3]| dot(sub(*at, axis.origin), out);
        let faces = self.merged.iter().filter_map(|face| face.pieces.first());
        let meets = faces.filter_map(|&face| {
            let is_round = is_about(self.surface(face)?, axis);
            let starts = self.starts(face, axis, out);
            let starts = if is_round {
                starts
            } else if self.faces_back(face, out) {
                // The plane of one that leans may meet the rod's side before any of it does.
                self.begins(face, axis, radius, out)?.max(starts)
            } else {
                return None;
            };
            if nm(starts - from) < -MEETS {
                return None;
            }
            let first = self.places(self.edges(face));
            let first = first.min_by(|a, b| along(a).total_cmp(&along(b)))?;
            if self.blocks(face, axis, radius, out, first) {
                let begins = self.begins(face, axis, radius, out);
                Some(begins.unwrap_or(from).max(from))
            } else if is_round && !self.is_shaft(face, axis) {
                self.runs_into(face, axis, radius, out)
            } else {
                None
            }
        });
        meets.min_by(f64::total_cmp)
    }

    /// The next length of the hole that `wall` is one of along `out`, past the `lengths` it's
    /// been to: the nearest other face of its cylinder that's a hole's and starts no nearer than
    /// `wall`, as one that a port leaves beside it doesn't. None where what's in the way of that
    /// one closes it on this side, at its end and not partway along it.
    fn next_length(&self, wall: u32, lengths: &[u32], axis: &Axis, out: [f64; 3]) -> Option<u32> {
        let back = out.map(|c| -c);
        let starts = |face: u32| nm(self.starts(face, axis, out));
        let from = starts(wall);
        let others = self.merged.iter().filter_map(|face| face.pieces.first());
        let farther = others.copied().filter(|&face| {
            !lengths.iter().any(|&its| self.one(its, face))
                && self.one_cylinder(wall, face)
                && starts(face) >= from
                && !self.is_shaft(face, axis)
        });
        let next = farther.min_by_key(|&face| starts(face))?;
        let is_closed = match self.way(next, axis, back).end {
            End::Closed(closed) => {
                nm(self.goes(next, axis, back) - dot(sub(closed.at, axis.origin), back)) <= MEETS
            }
            _ => false,
        };
        (!is_closed).then_some(next)
    }

    /// The hole `wall` is of: none if that isn't a cylinder's face, or it's a shaft's.
    fn bore<'r>(&'r self, wall: Wall) -> Option<Bore<'r>> {
        let face = self.body.description.faces.get(place(wall.face)?)?;
        let Surface::Cylinder { axis, radius } = &face.surface else {
            return None;
        };
        let along = normalize(axis.direction);
        let axis = Axis {
            origin: axis.origin,
            direction: along,
        };
        if self.is_shaft(wall.face, &axis) {
            return None;
        }
        let back = along.map(|c| -c);
        let ways = [along, back].map(|out| self.way(wall.face, &axis, out));
        // Every piece of each, sorted.
        let whole = |faces: &[u32]| -> Vec<u32> {
            let pieces = faces.iter().flat_map(|&face| self.pieces(face)).copied();
            pieces.collect::<BTreeSet<u32>>().into_iter().collect()
        };
        let own = ways.iter().flat_map(Way::faces).chain([wall.face]);
        let own: Vec<u32> = own.collect();
        let far = |out: [f64; 3]| {
            let far = own.iter().map(|&face| self.goes(face, &axis, out));
            on_axis(&axis, out, far.fold(f64::NEG_INFINITY, f64::max))
        };
        let ends = [far(back), far(along)];
        let opens: Vec<u32> = ways.iter().filter_map(Way::opens).collect();
        let flat = opens.iter().copied().filter(|&face| self.is_flat(face));
        let flat: Vec<u32> = flat.collect();
        let toe = match flat[..] {
            [a, b] => {
                let edges = self.edges(a).iter().copied();
                edges
                    .filter(|&edge| self.past(edge, a) == Some(b))
                    .collect()
            }
            _ => Vec::new(),
        };
        Some(Bore {
            read: self,
            hole: Hole {
                wall,
                across: length(2.0 * radius),
                own: whole(&own),
                opens: whole(&flat),
                toe,
                along,
                ends,
            },
            axis,
            radius: *radius,
            middle: face.centroid,
            ways,
        })
    }

    /// How far the whole line or circle that `edge` is on is from `from`, a point of a flat face
    /// it bounds: none if it's on neither.
    pub fn whole_off(&self, edge: u32, from: [f64; 3]) -> Option<f64> {
        let about = self.edge(edge)?;
        match &about.curve {
            curve if curve.is_straight() => {
                let along = sub(about.end, about.start);
                Some(point_to_line(from, about.start, along))
            }
            EdgeCurve::Circle { axis, radius } => {
                Some((norm(sub(from, axis.origin)) - radius).abs())
            }
            _ => None,
        }
    }

    /// How near `edge` comes to `from`, a point of a flat face it bounds, and how far it goes:
    /// none if it's neither straight nor a circle's.
    pub fn span(&self, edge: u32, from: [f64; 3]) -> Option<Span> {
        let about = self.edge(edge)?;
        let off = |at: [f64; 3]| norm(sub(at, from));
        let ends = [about.start, about.end];
        let [a, b] = ends.map(off);
        // By its ends alone.
        let mut span = Span {
            near: a.min(b),
            at: if b < a { about.end } else { about.start },
            far: a.max(b),
        };
        if about.curve.is_straight() {
            let along = sub(about.end, about.start);
            let part = dot(sub(from, about.start), along) / dot(along, along);
            if part > 0.0 && part < 1.0 {
                span.at = [0, 1, 2].map(|i| about.start[i] + part * along[i]);
                span.near = point_to_line(from, about.start, along);
            }
            return Some(span);
        }
        let EdgeCurve::Circle { axis, radius } = &about.curve else {
            return None;
        };
        let toward = sub(from, axis.origin);
        let apart = norm(toward);
        if nm(apart) == 0 {
            // From its centre every point of it is as far.
            [span.near, span.far] = [*radius; 2];
            return Some(span);
        }
        if self.turns_past(edge, axis, toward) {
            span.near = (apart - radius).abs();
            span.at = [0, 1, 2].map(|i| axis.origin[i] + toward[i] * radius / apart);
        }
        if self.turns_past(edge, axis, toward.map(|c| -c)) {
            span.far = apart + radius;
        }
        Some(span)
    }

    /// How far from `about` the flat `face`, square to it, goes: none where an edge of the face
    /// is neither straight nor a circle's.
    pub fn farthest(&self, face: u32, about: &Axis) -> Option<f64> {
        let far = self.edges(face).iter().map(|&edge| {
            // Where the axis goes through the face.
            let along = dot(sub(self.edge(edge)?.start, about.origin), about.direction);
            let from = on_axis(about, about.direction, along);
            Some(self.span(edge, from)?.far)
        });
        far.reduce(|a, b| Some(a?.max(b?)))?
    }
}
