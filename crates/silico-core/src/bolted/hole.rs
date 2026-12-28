//! A hole of a finished body, read from its wall alone (docs/design/bolted-joints.md, sections
//! 2.3, 3, and 4.3): its faces each way out along its axis, to the face it opens in or to what
//! ends it, whatever goes through it, and whether or not a joint there fits. What stands in it is
//! said only where these faces show it: a core clear of its wall, or a face of a kind that isn't
//! read here, isn't seen.
//!
//! **A face in pieces is one face.** Silico merges no faces, so a flat top made by two flush
//! pads has a seam across it, and an import's round hole is often two halves. Faces of one
//! surface that an edge joins are made one as a body is first read ([`Read::of`]), so nothing
//! past that knows of pieces: a face is called by the first of them, its edges are those with
//! another surface past them, and a hole's edge in it is whole where its arcs close.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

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

/// A face that goes on by no more than this past where a hole meets it, in nanometres, doesn't
/// go on: a hundredth of a millimetre. A cut moves the end of an edge by as much as the kernel's
/// tolerance for it, which grows with the body.
const MARGIN: i64 = 10_000;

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

/// How far along `out` from `axis`'s origin `places` go.
fn most_along(places: impl Iterator<Item = [f64; 3]>, axis: &Axis, out: [f64; 3]) -> f64 {
    let along = places.map(|at| dot(sub(at, axis.origin), out));
    along.fold(f64::NEG_INFINITY, f64::max)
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

/// Whether two faces are of one surface: of one plane and facing one way, or of one cylinder,
/// cone, sphere, or torus, to the nanometre and the nanodegree. Which side of a round one each
/// has its body on isn't asked: two that share an edge can't have it on two.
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
    /// It ends in its plate, or goes on narrower, as far as its faces show: that none does isn't
    /// that nothing's in the way. [`Bore::wall_end`] says whether a tapped hole is, at the end of
    /// its wall.
    Closed(Closed),
}

/// What closes a hole, whether or not its edge there is whole.
pub(super) struct Closed {
    /// The face that does, the nearest if there are several.
    pub face: u32,
    /// The others, where the hole's edge there is in parts.
    with: Vec<u32>,
}

impl Closed {
    fn faces(&self) -> impl Iterator<Item = u32> {
        [self.face].into_iter().chain(self.with.iter().copied())
    }
}

/// A face in the way of something as wide as a hole is where it meets it, going out.
struct Stand {
    /// How far along the hole first meets it, in nanometres.
    at: i64,
    face: u32,
    /// How near the axis it's [seen to come](Read::comes): what it leads on to may come nearer.
    comes: f64,
    /// Whether it's met before the end of the hole's face there.
    is_partway: bool,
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
            faces.extend(closed.faces());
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

    /// The wall's edges that end it along `out`, and whether they close it: those the hole
    /// narrows past, as at its bottom, its drill's point, or a ledge in it, if it does past any;
    /// or all of its far end's, by which it opens. Only the faces past the wall's own edges are
    /// looked at, and nothing past those.
    pub fn wall_end(&self, out: [f64; 3]) -> (Vec<u32>, bool) {
        let (read, wall) = (self.read, self.hole.wall.face);
        let way = self.way(out);
        if let ([], End::Closed(closed)) = (&way.steps[..], &way.end) {
            // What's wider than the wall before it closes, as a ball about the hole, opens it.
            let narrows = |&face: &u32| {
                read.is_flat(face) || nm(read.radii(face, &self.axis)[1] - self.radius) <= MEETS
            };
            let closing: Vec<u32> = closed.faces().filter(narrows).collect();
            let mut edges = read.edges(wall).to_vec();
            edges.retain(|&edge| {
                read.past(edge, wall)
                    .is_some_and(|by| closing.contains(&by))
            });
            if !edges.is_empty() {
                return (edges, true);
            }
        }
        let far = read.far_end(wall, &self.axis, out);
        (far.map_or_else(|edges| edges, |rim| rim.edges), false)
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

/// Whether `at`, from the middle of the ellipse about `its` that `arc` is part of, is inside that.
fn is_in_ellipse(arc: &EdgeDescription, its: &Axis, at: [f64; 3]) -> bool {
    let [start, middle, end] = [arc.start, arc.middle, arc.end].map(|at| sub(at, its.origin));
    // An ellipse is a circle squashed, and an arc's middle halves its turn of that: so its start
    // and end add up to `by` times its middle, twice the half's cosine, there and here.
    let by = dot([0, 1, 2].map(|i| start[i] + end[i]), middle) / dot(middle, middle);
    // And `at` is `a` times the start and `b` times the middle.
    let turned = |from: [f64; 3], to: [f64; 3]| dot(cross(from, to), its.direction);
    let [a, b] = [turned(at, middle), turned(start, at)].map(|part| part / turned(start, middle));
    a * a + b * b + a * b * by < 1.0
}

/// The part of a turn about an axis that an edge takes, in radians: from where, and how far on
/// round, less than none where it goes the other way.
#[derive(Clone, Copy)]
struct Turn {
    from: f64,
    by: f64,
}

impl Turn {
    fn takes(&self, to: f64) -> bool {
        let far = if self.by < 0.0 {
            self.from - to
        } else {
            to - self.from
        };
        far.rem_euclid(TAU) <= self.by.abs()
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

    /// How far `face` goes along `out` from `axis`'s origin, by its edges' ends and middles, and
    /// its pieces' centres of area: the end of a ball may have no edge past where it starts.
    fn goes(&self, face: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        let faces = &self.body.description.faces;
        let pieces = self.pieces(face).iter();
        let middles = pieces.filter_map(|&piece| Some(faces.get(place(piece)?)?.centroid));
        let edges = self.all_edges(face);
        most_along(self.places(&edges).chain(middles), axis, out)
    }

    /// How far along `out` from `axis`'s origin `face` starts, alike.
    pub fn starts(&self, face: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        -self.goes(face, axis, out.map(|c| -c))
    }

    fn edge_goes(&self, edge: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        most_along(self.places(&[edge]), axis, out)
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
    /// a vertex they share: sorted, since which edge it's asked of may turn on rounding.
    pub fn loop_of(&self, edge: u32, face: u32) -> Vec<u32> {
        let mut left: Vec<u32> = self.edges(face).to_vec();
        let mut found = Vec::new();
        let mut reached: BTreeSet<u32> = self.ends(edge).iter().copied().collect();
        loop {
            let (joined, rest): (Vec<u32>, Vec<u32>) = left
                .into_iter()
                .partition(|&edge| self.ends(edge).iter().any(|end| reached.contains(end)));
            if joined.is_empty() {
                found.sort_unstable();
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
        let mut others = self.edges(flat.face).to_vec();
        others.retain(|edge| !flat.edges.contains(edge));
        let mut offs = self.offs(&others, axis);
        offs.any(|off| nm(off - flat.radius) > MEETS)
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

    /// The place of `edges` nearest `axis`: just so on one that's straight, or a circle's about a
    /// line along it; else of its ends and its middle.
    fn nearest(&self, edges: &[u32], axis: &Axis) -> Option<[f64; 3]> {
        let along = normalize(axis.direction);
        // Seen along the axis, which is the origin.
        let seen = |at: [f64; 3]| {
            let to = sub(at, axis.origin);
            sub(to, along.map(|c| c * dot(to, along)))
        };
        let between = edges.iter().filter_map(|&edge| {
            let about = self.edge(edge)?;
            match &about.curve {
                curve if curve.is_straight() => {
                    let way = sub(about.end, about.start);
                    let (from, across) =
                        (seen(about.start), sub(seen(about.end), seen(about.start)));
                    // No number, if it's along the axis: as near all along it.
                    let part = (-dot(from, across) / dot(across, across)).clamp(0.0, 1.0);
                    Some([0, 1, 2].map(|i| about.start[i] + part * way[i]))
                }
                EdgeCurve::Circle { axis: its, radius } if parallel(its.direction, along) => {
                    let toward = seen(its.origin).map(|c| -c);
                    // About the axis itself its ends are as near as any of it, and which way it
                    // is to the axis is only the last bits of where it is.
                    let is_aside = nm(norm(toward)) > MEETS;
                    let part = radius / norm(toward);
                    (is_aside && self.turns_past(edge, its, toward))
                        .then(|| [0, 1, 2].map(|i| its.origin[i] + part * toward[i]))
                }
                _ => None,
            }
        });
        let off = |at: [f64; 3]| point_to_line(at, axis.origin, axis.direction);
        let places = self.places(edges).chain(between);
        let places = places.filter(|&at| off(at).is_finite());
        places.min_by(|&a, &b| off(a).total_cmp(&off(b)))
    }

    /// Whether `face`, flat or a ball's about `axis`, and none of whose edges that meets, has it
    /// going through it: a way out from it, seen along it, crosses the face's edges an odd number
    /// of times. It isn't said of a ball's with an edge that closes on itself but is no circle
    /// about the axis, as a port's may, since that may go round the axis or beside it.
    fn covers(&self, face: u32, axis: &Axis) -> bool {
        let edges = self.edges(face);
        let is_plain = |&edge: &u32| !self.close(&[edge]) || self.circle(edge, axis).is_some();
        let is_known = match self.surface(face) {
            Some(Surface::Plane { .. }) => true,
            Some(Surface::Sphere { .. }) => edges.iter().all(is_plain),
            _ => false,
        };
        let turns = edges.iter().filter_map(|&edge| self.turn(edge, axis));
        let turns: Vec<Turn> = turns.collect();
        let ends = turns
            .iter()
            .flat_map(|turn| [turn.from, turn.from + turn.by]);
        let way = clear_of(ends);
        let crossed = turns.iter().filter(|turn| turn.takes(way)).count();
        is_known && !crossed.is_multiple_of(2)
    }

    /// How near `axis` a face that's flat or about it is seen to come: right to it, if it goes
    /// through the face; else as near as the face's edges do, and a ring at its throat. A flat one
    /// comes no nearer. A round one may, between its edges' ends and middles.
    fn comes(&self, face: u32, axis: &Axis) -> f64 {
        if self.covers(face, axis) {
            return 0.0;
        }
        let near = self.nearest(&self.all_edges(face), axis);
        let near = near.map(|at| point_to_line(at, axis.origin, axis.direction));
        let throat = self.throat(face, axis);
        near.into_iter().chain(throat).fold(f64::INFINITY, f64::min)
    }

    /// How far along `out` from `axis`'s origin the flat `face`, through `at` and square to
    /// `normal`, is where it [comes nearest](Read::comes) that.
    fn comes_at(
        &self,
        face: u32,
        [at, normal]: [[f64; 3]; 2],
        axis: &Axis,
        out: [f64; 3],
    ) -> Option<f64> {
        if self.covers(face, axis) {
            return Some(dot(sub(at, axis.origin), normal) / dot(out, normal));
        }
        let near = self.nearest(self.edges(face), axis)?;
        Some(dot(sub(near, axis.origin), out))
    }

    /// `face`, if it's in the way of something as wide as a hole about `axis` is at `edges`, where
    /// a round face of it that goes from `start` to `end` meets it, going out along `out`. A flat
    /// one is if it faces back up the hole, if only leaning, and comes nearest past the start: a
    /// slope that a hole's bottom comes out through goes on under that, behind what goes the
    /// other way. One about the axis is if it goes on out from where it's met, as a drill's point
    /// does, or the rounded root of a ledge, and what the hole starts from doesn't; and if it's
    /// no wider there than the hole is, or the hole ends at it: the crown of a boss goes on
    /// outside its hole.
    fn stand(
        &self,
        face: u32,
        edges: &[u32],
        axis: &Axis,
        out: [f64; 3],
        [start, end]: [f64; 2],
    ) -> Option<Stand> {
        let along = |at: &[f64; 3]| dot(sub(*at, axis.origin), out);
        let first = |a: &[f64; 3], b: &[f64; 3]| along(a).total_cmp(&along(b));
        let from = self.places(edges).min_by(first)?;
        let wide = point_to_line(from, axis.origin, axis.direction);
        let is_partway = nm(end - along(&from)) > MARGIN;
        let is_met = match self.surface(face)? {
            Surface::Plane { normal, location } => {
                let is_along = line_plane_angle(out, *normal).is_none_or(|by| by.ndeg() == 0);
                dot(*normal, out) < 0.0
                    && !is_along
                    && self
                        .comes_at(face, [*location, *normal], axis, out)
                        .is_some_and(|at| nm(at - start) > MARGIN)
            }
            surface if is_about(surface, axis) => {
                let goes = self.goes(face, axis, out);
                let past = |edge: &u32| nm(goes - self.edge_goes(*edge, axis, out));
                let [_, widest] = self.radii(face, axis);
                edges.iter().any(|edge| past(edge) > MARGIN)
                    && (!is_partway || nm(widest - wide) <= MEETS)
            }
            _ => false,
        };
        let comes = self.comes(face, axis);
        (is_met && nm(comes - wide) < -MEETS).then(|| Stand {
            at: nm(along(&from)),
            face,
            comes,
            is_partway,
        })
    }

    /// What's [in the way](Read::stand) past `edges` of the round `face`, whatever is cut across
    /// it there, since the rest of it still is: in the order it's met, and then by number,
    /// whichever way up it is. So a flat bottom that an oil hole is drilled across is, and a rib
    /// across a hole; and what a slot is cut in isn't, nor the lip of a T-slot.
    fn standing(&self, edges: &[u32], face: u32, axis: &Axis, out: [f64; 3]) -> Vec<Stand> {
        let goes = [self.starts(face, axis, out), self.goes(face, axis, out)];
        let mut met: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &edge in edges {
            if let Some(by) = self.past(edge, face) {
                met.entry(by).or_default().push(edge);
            }
        }
        let met = met.iter();
        let mut standing: Vec<Stand> = met
            .filter_map(|(&by, edges)| self.stand(by, edges, axis, out, goes))
            .collect();
        standing.sort_by_key(|stand| (stand.at, stand.face));
        standing
    }

    /// Every edge of `face`, its seams among them.
    fn all_edges(&self, face: u32) -> Vec<u32> {
        [self.edges(face), self.seams(face)].concat()
    }

    /// How near `axis` a face about it comes that has `edges`, by their ends and middles. None
    /// where the nearest is neither on the axis nor on an edge about it, since the face may come
    /// nearer between those.
    fn nears(&self, edges: &[u32], axis: &Axis) -> Option<f64> {
        let near = self.offs(edges, axis).fold(f64::INFINITY, f64::min);
        let mut circles = edges.iter().filter_map(|&edge| self.circle(edge, axis));
        let is_near = nm(near) == 0 || circles.any(|(_, radius)| nm(radius - near) <= MEETS);
        is_near.then_some(near)
    }

    /// How near `axis` the surface `face` is on comes, by the edges of every face of the body on
    /// it: so a part that a port cuts off from a cone's narrow end is no nearer than that end is.
    /// Where something's cut through all of that, it's taken to come as near as its surface
    /// does at all, a cone's or a ball's all the way.
    fn nears_whole(&self, face: u32, axis: &Axis) -> f64 {
        match self.surface(face) {
            Some(Surface::Cylinder { radius, .. }) => *radius,
            Some(Surface::Torus {
                major_radius,
                minor_radius,
                ..
            }) => (major_radius - minor_radius).max(0.0),
            Some(surface) => {
                let faces = (1u32..).zip(&self.body.description.faces);
                let of_it = faces.filter(|(_, other)| one_surface(surface, &other.surface));
                let edges: Vec<u32> = of_it.flat_map(|(face, _)| self.all_edges(face)).collect();
                self.nears(&edges, axis).unwrap_or(0.0)
            }
            None => 0.0,
        }
    }

    /// Whether `face`, about `axis`, goes on both ways past `origin`, its ball's or its ring's
    /// own middle.
    fn is_both_ways(&self, face: u32, axis: &Axis, origin: [f64; 3]) -> bool {
        let middle = Axis { origin, ..*axis };
        let ways = [axis.direction, axis.direction.map(|c| -c)];
        ways.iter()
            .all(|&out| nm(self.goes(face, &middle, out)) > MEETS)
    }

    /// How near `axis` a ring's `face` comes at its throat, if it goes through that, and not round
    /// its outside: the middle of its seam is on that side.
    fn throat(&self, face: u32, axis: &Axis) -> Option<f64> {
        let Surface::Torus {
            axis: its,
            major_radius,
            minor_radius,
        } = self.surface(face)?
        else {
            return None;
        };
        let mut middles = self.seams(face).iter().filter_map(|&edge| self.edge(edge));
        let is_throat = middles.any(|seam| {
            let off = point_to_line(seam.middle, axis.origin, axis.direction);
            off < *major_radius
        });
        let is_through = is_throat && self.is_both_ways(face, axis, its.origin);
        is_through.then_some(major_radius - minor_radius)
    }

    /// How near `face`, about `axis`, may come to it, and how far from it: by its edges, or its
    /// whole surface where they don't say, and a ball's or a ring's own middle where it goes on
    /// past that both ways. How wide a floor's opening is goes by this; what closes a hole, by
    /// what's [seen](Read::comes).
    fn radii(&self, face: u32, axis: &Axis) -> [f64; 2] {
        let edges = self.all_edges(face);
        let near = self.nears(&edges, axis);
        let near = near.unwrap_or_else(|| self.nears_whole(face, axis));
        let far = self.offs(&edges, axis).fold(0.0, f64::max);
        if let Some(throat) = self.throat(face, axis) {
            return [near.min(throat), far];
        }
        let middle = match self.surface(face) {
            Some(Surface::Sphere { axis: its, radius }) => Some((its.origin, *radius)),
            Some(Surface::Torus {
                axis: its,
                major_radius,
                minor_radius,
            }) => Some((its.origin, major_radius + minor_radius)),
            _ => None,
        };
        let middle = middle.filter(|&(origin, _)| self.is_both_ways(face, axis, origin));
        [near, middle.map_or(far, |(_, widest)| far.max(widest))]
    }

    /// The part of a turn about `axis` that `edge` takes, none if it ends in line with its
    /// start, unless it goes all round. It turns the short way to its middle, and from there to
    /// its end: so one that goes out past its end and back, as a port's does in a hole's wall,
    /// turns no farther than to that. But seen from inside its circle or ellipse an arc turns one
    /// way all along, and by more than half a turn to its middle where that's near.
    fn turn(&self, edge: u32, axis: &Axis) -> Option<Turn> {
        /// So little of a turn, in radians, is none: a nanometre, a millimetre off the axis.
        const NONE: f64 = 1e-6;
        let about = self.edge(edge)?;
        let to = [about.start, about.middle, about.end].map(|at| sub(at, axis.origin));
        let [from, middle, end] = to.map(|to| angle(axis, to));
        // From the middle of a curve about `its` to where the axis goes through its plane, which
        // it does nowhere if it runs along that.
        let through = |its: &Axis| {
            let leaning = line_plane_angle(axis.direction, its.direction);
            leaning.filter(|by| by.ndeg() != 0)?;
            let far = dot(sub(its.origin, axis.origin), its.direction);
            let far = far / dot(axis.direction, its.direction);
            Some(sub(on_axis(axis, axis.direction, far), its.origin))
        };
        let is_inside = match &about.curve {
            EdgeCurve::Circle { axis: its, radius } => {
                Some(through(its).is_some_and(|at| norm(at) < *radius))
            }
            EdgeCurve::Ellipse { axis: its, .. } if !self.close(&[edge]) => {
                Some(through(its).is_some_and(|at| is_in_ellipse(about, its, at)))
            }
            _ => None,
        };
        if self.close(&[edge]) {
            // The middle of any other is across it from its start, and seen from inside it the
            // two are more than a quarter turn apart.
            let along = normalize(axis.direction);
            let [start, across, _] = to.map(|to| cross(to, along));
            let is_inside = is_inside.unwrap_or_else(|| dot(start, across) < 0.0);
            return is_inside.then_some(Turn { from, by: TAU });
        }
        let by = if is_inside == Some(true) {
            let [middle, end] = [middle, end].map(|at| (at - from).rem_euclid(TAU));
            if middle <= end { end } else { end - TAU }
        } else {
            short(middle - from) + short(end - middle)
        };
        (by.abs() > NONE).then_some(Turn { from, by })
    }

    /// Whether the part of a turn about `axis` that `edge` takes has the direction `to` in it.
    fn turns_past(&self, edge: u32, axis: &Axis, to: [f64; 3]) -> bool {
        let turn = self.turn(edge, axis);
        turn.is_some_and(|turn| turn.takes(angle(axis, to)))
    }

    /// From the hole's wall out along `out`, a unit vector, to the face it leaves its plate by,
    /// or what ends it (section 2.3): on through each face about its axis that's nowhere seen to
    /// be narrower than the wall, and through each flat face that leaves the wall's width open
    /// and leads on from its whole edge.
    fn way(&self, wall: u32, axis: &Axis, out: [f64; 3]) -> Way {
        let radius = match self.surface(wall) {
            Some(Surface::Cylinder { radius, .. }) => *radius,
            // A wall is always one.
            _ => 0.0,
        };
        let along = |rim: &Rim| nm(dot(sub(rim.center, axis.origin), out));
        let is_slim = |off: f64| nm(off - radius) < -MEETS;
        let uneven = |edges: &[u32], face: u32| End::Uneven(self.all_past(edges, face));
        // What's in the way of one as wide as the wall closes it, and so does anything that stands
        // partway in a wider part, since how near the axis all of that comes isn't worked out.
        let closed = |standing: &[Stand]| {
            let closing = standing.iter();
            let closing = closing.filter(|stand| stand.is_partway || is_slim(stand.comes));
            let mut faces = closing.map(|stand| stand.face);
            let face = faces.next()?;
            let with = faces.collect();
            Some(End::Closed(Closed { face, with }))
        };
        let closed_past = |rim: &Rim| closed(&self.standing(&rim.edges, rim.face, axis, out));
        // What stands in `face`, which goes out by `far`: a ledge or a rib partway, or what's left
        // of its end where that's cut across. Past its other end, if that's whole, only a face
        // about the axis can, a bottom that rises into the hole from there.
        let stands_in = |face: u32, far: Option<&Rim>| {
            let rims = self.rims(face, axis);
            let is_about_it = |edge: u32| {
                let past = self.past(edge, face).and_then(|by| self.surface(by));
                past.is_some_and(|surface| is_about(surface, axis))
            };
            let mut edges = self.edges(face).to_vec();
            edges.retain(|&edge| {
                let whole = rims.iter().find(|rim| rim.edges.contains(&edge));
                whole.is_none_or(|rim| {
                    let is_far = far.is_some_and(|far| far.edges == rim.edges);
                    !is_far && is_about_it(edge)
                })
            });
            self.standing(&edges, face, axis, out)
        };
        // With no floor before its end, nothing comes to what's past that.
        let ends = |rim: Option<Rim>, end: End| Way {
            rim,
            steps: Vec::new(),
            end,
            lets: f64::INFINITY,
        };
        let far = self.far_end(wall, axis, out);
        let first = match (closed(&stands_in(wall, far.as_ref().ok())), far) {
            (Some(end), far) => return ends(far.ok(), end),
            (None, Err(edges)) => return ends(None, uneven(&edges, wall)),
            (None, Ok(rim)) => rim,
        };
        let mut steps: Vec<Step> = Vec::new();
        let mut rim = first.clone();
        // Each turn goes farther out, so it ends.
        let end = loop {
            let past = self.all_past(&rim.edges, rim.face);
            let [next] = past[..] else {
                break closed_past(&rim).unwrap_or(End::Uneven(past));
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
                            break closed_past(&rim).unwrap_or(End::Uneven(past));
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
            if is_slim(self.comes(face, axis)) {
                break End::Closed(Closed {
                    face,
                    with: Vec::new(),
                });
            }
            steps.push(Step {
                flat,
                face,
                start,
                narrowest,
                widest,
                end: far.as_ref().ok().cloned(),
            });
            match (closed(&stands_in(face, far.as_ref().ok())), far) {
                (Some(end), _) => break end,
                (None, Err(edges)) => break uneven(&edges, face),
                (None, Ok(far)) => rim = far,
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
                        Some(self.comes(next, axis))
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
