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
use std::f64::consts::TAU;

use silico_protocol::vec3::{cross, dot, norm, normalize, sub};
use silico_protocol::{Axis, Description, EdgeCurve, EdgeDescription, Surface, Topology};

use crate::document::{Angle, Length};
use crate::joined::Joined;
use crate::lines::{line_plane_angle, parallel, point_to_line};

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

/// A whole hole, whatever screw is in it.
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
pub struct Wider {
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
pub(super) struct Step {
    /// The hole's edge in the flat face this one rises from, which a head may sit on: none
    /// where it goes straight on from the face before it.
    pub floor: Option<Rim>,
    face: u32,
    /// Its edge where it starts.
    pub start: Rim,
    widest: f64,
    /// Its edge where it ends: none where that's uneven, which is where the hole ends.
    end: Option<Rim>,
}

/// The hole's way out of its plate, from its wall.
pub(super) struct Way {
    /// The wall's edge there: none where that's uneven, which is where the hole ends.
    pub rim: Option<Rim>,
    pub steps: Vec<Step>,
    pub end: End,
}

impl Way {
    /// Its edge in the first flat face out from the wall, which a head or a nut sits on.
    pub fn seat(&self) -> Option<&Rim> {
        let floor = self.steps.iter().find_map(|step| step.floor.as_ref());
        floor.or(match &self.end {
            End::Flat(rim) => Some(rim),
            _ => None,
        })
    }

    /// The hole's parts past its wall, going out: those in its plate, where that starts or ends
    /// at `to`, and those past it. Where each starts and ends is as `at` rounds it.
    pub fn parts(&self, to: &Rim, at: impl Fn([f64; 3]) -> i64) -> [Vec<Wider>; 2] {
        let is_there = |step: &Step| step.floor.as_ref().is_some_and(|f| f.face == to.face);
        let inside = self.steps.iter().position(is_there);
        let (inside, past) = self.steps.split_at(inside.unwrap_or(self.steps.len()));
        let part = |step: &Step| Wider {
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
        let steps = self.steps.iter();
        let steps = steps.flat_map(|step| {
            let floor = step.floor.as_ref().map(|floor| floor.face);
            floor.into_iter().chain([step.face])
        });
        let mut faces: Vec<u32> = steps.collect();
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
    /// Its wall's centre of area.
    pub middle: [f64; 3],
    /// Along its axis, and back.
    ways: [Way; 2],
}

impl Bore<'_> {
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

    /// The rest of a tapped hole along `out`, away from the head: each farther length of its
    /// wall that it goes on into, past a port that parts it or a gap, and where the last of
    /// them is closed, none if it goes through. It never goes on past what closes it.
    pub fn farther(&self, out: [f64; 3]) -> (Vec<u32>, Option<[f64; 3]>) {
        let mut lengths = Vec::new();
        let mut last = self.hole.wall.face;
        let mut walked: Option<Way> = None;
        // Each is farther along than the one before it, so it ends.
        loop {
            let way = walked.as_ref().unwrap_or_else(|| self.way(out));
            if let End::Closed(closed) = &way.end {
                return (lengths, Some(closed.at));
            }
            let Some(next) = self.read.next_length(last, &self.axis, out) else {
                return (lengths, None);
            };
            walked = Some(self.read.way(next, &self.axis, out));
            lengths.push(next);
            last = next;
        }
    }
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
    fn past(&self, edge: u32, face: u32) -> Option<u32> {
        self.pieces(self.piece_past(edge, face)?).first().copied()
    }

    /// The faces past any of `edges` from `face`, sorted.
    fn all_past(&self, edges: &[u32], face: u32) -> Vec<u32> {
        let past = edges.iter().filter_map(|&edge| self.past(edge, face));
        past.collect::<BTreeSet<u32>>().into_iter().collect()
    }

    /// Which of the faces past an uneven end to name: the first that isn't flat, or the first;
    /// or, there being none, the hole's own `wall`.
    pub fn named(&self, faces: &[u32], wall: u32) -> u32 {
        let round = faces.iter().find(|&&face| !self.is_flat(face));
        *round.or(faces.first()).unwrap_or(&wall)
    }

    /// How far `face` goes along `out` from `axis`'s origin, by its edges' ends and middles.
    fn goes(&self, face: u32, axis: &Axis, out: [f64; 3]) -> f64 {
        let edges = self.edges(face).iter().chain(self.seams(face));
        let far = edges.map(|&edge| self.edge_goes(edge, axis, out));
        far.fold(f64::NEG_INFINITY, f64::max)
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
            let ends = place(edge).and_then(|at| self.body.topology.edge_vertices.get(at));
            let ends = match ends.map(Vec::as_slice) {
                Some(&[one]) => [one, one],
                Some(&[a, b]) => [a, b],
                _ => return false,
            };
            for end in ends {
                *at.entry(end).or_default() += 1;
            }
        }
        at.values().all(|&count| count == 2)
    }

    /// Each edge of `face` that's one whole circle about `axis`, in one arc or several.
    fn rims(&self, face: u32, axis: &Axis) -> Vec<Rim> {
        let mut rims: Vec<Rim> = Vec::new();
        for &edge in self.edges(face) {
            let Some(EdgeCurve::Circle {
                axis: about,
                radius,
            }) = self.edge(edge).map(|edge| &edge.curve)
            else {
                continue;
            };
            if !one_line(axis, about) {
                continue;
            }
            let one = |rim: &&mut Rim| {
                nm(rim.radius - radius).abs() <= MEETS
                    && nm(norm(sub(rim.center, about.origin))) <= MEETS
            };
            match rims.iter_mut().find(one) {
                Some(rim) => rim.edges.push(edge),
                None => rims.push(Rim {
                    face,
                    edges: vec![edge],
                    radius: *radius,
                    center: about.origin,
                }),
            }
        }
        rims.retain(|rim| self.close(&rim.edges));
        rims
    }

    /// `edge` and those of `face`'s others that are joined to it, through each other or not, by
    /// a vertex they share.
    fn loop_of(&self, edge: u32, face: u32) -> Vec<u32> {
        let ends = |edge: u32| {
            let ends = place(edge).and_then(|at| self.body.topology.edge_vertices.get(at));
            ends.map_or(&[][..], Vec::as_slice)
        };
        let mut left: Vec<u32> = self.edges(face).to_vec();
        let mut found = Vec::new();
        let mut reached: BTreeSet<u32> = ends(edge).iter().copied().collect();
        loop {
            let (joined, rest): (Vec<u32>, Vec<u32>) = left
                .into_iter()
                .partition(|&edge| ends(edge).iter().any(|end| reached.contains(end)));
            if joined.is_empty() {
                return found;
            }
            reached.extend(joined.iter().flat_map(|&edge| ends(edge)));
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

    /// Where the flat face `flat` is in is a counterbore's floor: its outer edge, one whole
    /// circle, and the face that leads on out past all of it.
    fn rises(&self, flat: &Rim, axis: &Axis, out: [f64; 3]) -> Option<(Rim, u32)> {
        // A face in one piece, or joined, can't go past a circle about it, so that's all of it.
        let mut rims = self.rims(flat.face, axis).into_iter();
        let outer = rims.find(|rim| nm(rim.radius - flat.radius) > 0)?;
        let [up] = self.all_past(&outer.edges, flat.face)[..] else {
            return None;
        };
        let leads = self.leads_on(up, axis, out, flat.center);
        leads.then_some((outer, up))
    }

    /// A face about `axis` that leads on out past a part of the flat face `flat` is in, just as
    /// far as `to`: what's left of a counterbore that breaks out through its plate's side. A
    /// whole one is none.
    pub fn broken(&self, flat: &Rim, axis: &Axis, out: [f64; 3], to: [f64; 3]) -> Option<u32> {
        if self.rises(flat, axis, out).is_some() {
            return None;
        }
        let as_far = |face: &u32| {
            let far = self.goes(*face, axis, out) - dot(sub(to, axis.origin), out);
            self.leads_on(*face, axis, out, flat.center) && nm(far).abs() <= MEETS
        };
        let past = self.all_past(self.edges(flat.face), flat.face);
        past.into_iter().find(as_far)
    }

    /// How far off `axis` each end and middle of `edges` is.
    fn offs(&self, edges: &[u32], axis: &Axis) -> impl Iterator<Item = f64> {
        let edges = edges.iter().filter_map(|&edge| self.edge(edge));
        let places = edges.flat_map(|edge| [edge.start, edge.middle, edge.end]);
        places.map(|at| point_to_line(at, axis.origin, axis.direction))
    }

    /// Whether `face`, about `axis`, comes nearer it going out along `out` from where the hole
    /// meets it, `radius` off the axis at `from`: a drill's point, a ball's far half, a
    /// rounded corner, or a bead.
    fn narrows(
        &self,
        face: u32,
        axis: &Axis,
        out: [f64; 3],
        (radius, from): (f64, [f64; 3]),
    ) -> bool {
        match self.surface(face) {
            Some(Surface::Cone {
                axis: its,
                half_angle,
                ..
            }) => half_angle * dot(its.direction, out) < 0.0,
            Some(Surface::Sphere { axis: its, .. }) => nm(dot(sub(its.origin, from), out)) <= MEETS,
            Some(Surface::Torus { .. }) => {
                let all = [self.edges(face), self.seams(face)];
                let mut offs = all.into_iter().flat_map(|edges| self.offs(edges, axis));
                offs.any(|off| nm(off - radius) < -MEETS)
            }
            _ => false,
        }
    }

    /// The widest that `face`, about `axis`, is from its edge `start` to its edge `end`, if it
    /// has one: past both of them in a ball or a groove.
    fn widest(&self, face: u32, axis: &Axis, start: &Rim, end: Option<&Rim>) -> f64 {
        let ends = end.map_or(start.radius, |end| start.radius.max(end.radius));
        match (self.surface(face), end) {
            (Some(Surface::Sphere { axis: its, radius }), Some(end)) => {
                let [before, after] = [start, end].map(|rim| sub(rim.center, its.origin));
                // Its middle is between them.
                if dot(before, after) < 0.0 {
                    ends.max(*radius)
                } else {
                    ends
                }
            }
            (Some(Surface::Torus { .. }), _) => {
                self.offs(self.seams(face), axis).fold(ends, f64::max)
            }
            _ => ends,
        }
    }

    /// Whether the part of a turn about `axis` that `edge` takes has the direction `to` in it.
    /// One that ends in line with its start takes the whole turn if it's closed, and none if
    /// not, straight or out and back.
    fn turns_past(&self, edge: u32, axis: &Axis, to: [f64; 3]) -> bool {
        /// So little of a turn, in radians, is none: a nanometre, a millimetre off the axis.
        const NONE: f64 = 1e-6;
        let Some(about) = self.edge(edge) else {
            return false;
        };
        let along = normalize(axis.direction);
        let square = |to: [f64; 3]| sub(to, along.map(|c| c * dot(to, along)));
        let x = normalize(square(sub(about.start, axis.origin)));
        let y = cross(along, x);
        // From where the edge starts, 0 to a whole turn.
        let turn = |to: [f64; 3]| {
            let turn = libm::atan2(dot(to, y), dot(to, x));
            if turn < 0.0 { turn + TAU } else { turn }
        };
        let [middle, end] = [about.middle, about.end].map(|at| turn(sub(at, axis.origin)));
        let to = turn(to);
        if self.close(&[edge]) || end.min(TAU - end) <= NONE {
            return self.close(&[edge]);
        }
        if middle < end { to <= end } else { to >= end }
    }

    /// How far along `out` from `axis`'s origin the nearest place is of `edge`, where a face
    /// about the axis meets a plane of `normal`, which faces back along `out`. In a cylinder
    /// it's where the plane leans nearest, if the edge goes past there, or an end of it.
    fn nearest_of(
        &self,
        edge: u32,
        face: u32,
        normal: [f64; 3],
        axis: &Axis,
        out: [f64; 3],
    ) -> f64 {
        let Some(about) = self.edge(edge) else {
            return f64::INFINITY;
        };
        let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
        let ends = along(about.start).min(along(about.end));
        let Some(Surface::Cylinder { radius, .. }) = self.surface(face) else {
            // Of no other is it worked out, and no place of it is nearer than where it starts.
            return -self.goes(face, axis, out.map(|c| -c));
        };
        let facing = dot(normal, out);
        let aside = sub(normal, out.map(|c| c * facing));
        if !self.turns_past(edge, axis, aside.map(|c| -c)) {
            return ends;
        }
        let level = dot(sub(about.start, axis.origin), normal) / facing;
        ends.min(level + radius * norm(aside) / facing)
    }

    /// Whether a face about `axis`, whose edges `around` go all round it, starts at the middle
    /// of `edge`, one of those, going out along `out`, and doesn't end there: how many times it
    /// starts or ends on the way there, in line with that, says which. An edge along the axis is
    /// neither.
    fn starts_at(&self, edge: u32, around: &[u32], axis: &Axis, out: [f64; 3]) -> bool {
        let Some(EdgeDescription { middle: at, .. }) = self.edge(edge) else {
            return false;
        };
        let along = |at: &[f64; 3]| nm(dot(sub(*at, axis.origin), out));
        let to = sub(*at, axis.origin);
        let others = around.iter().filter(|&&other| other != edge);
        let in_line = others.filter(|&&other| self.turns_past(other, axis, to));
        let levels = in_line.filter_map(|&other| Some(along(&self.edge(other)?.middle)));
        // Two arcs that join there are one.
        let before: BTreeSet<i64> = levels.filter(|level| along(at) - level > MEETS).collect();
        self.turns_past(edge, axis, to) && before.len().is_multiple_of(2)
    }

    /// How a hole ends where `edges`, the end of its `face`, aren't one whole circle with one
    /// face past them. It's closed by any of those past them that faces back up it, if flat, or
    /// narrows, if about its axis: whatever is cut across it there, the rest of that is still in
    /// a screw's way.
    fn uneven(&self, edges: &[u32], face: u32, axis: &Axis, out: [f64; 3]) -> End {
        let back = out.map(|c| -c);
        let goes = |edge: &&u32| self.edge_goes(**edge, axis, back);
        let first = self.edges(face).iter();
        let first = first.max_by(|a, b| goes(a).total_cmp(&goes(b)));
        // Of a face open along its side, as a slot's end is, they're its other end's too.
        let is_open = first.is_some_and(|first| edges.contains(first));
        let its = edges.iter().copied();
        let its = its.filter(|&edge| !(is_open && self.starts_at(edge, edges, axis, out)));
        let edges: Vec<u32> = its.collect();
        let past = self.all_past(&edges, face);
        let closed_at = |by: u32| -> Option<f64> {
            let shared = edges.iter().copied();
            let shared = shared.filter(|&edge| self.past(edge, face) == Some(by));
            match self.surface(by)? {
                &Surface::Plane { normal, .. } => {
                    let along = line_plane_angle(out, normal)?.ndeg() == 0;
                    let back = dot(normal, out) < 0.0 && !along;
                    let places = shared.map(|edge| self.nearest_of(edge, face, normal, axis, out));
                    back.then(|| places.fold(f64::INFINITY, f64::min))
                }
                surface if is_about(surface, axis) => {
                    // Two faces about one axis meet in circles about it.
                    let meets = shared.filter_map(|edge| Some(self.edge(edge)?.start));
                    let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
                    let from = meets.min_by(|a, b| along(*a).total_cmp(&along(*b)))?;
                    let off = point_to_line(from, axis.origin, axis.direction);
                    self.narrows(by, axis, out, (off, from))
                        .then(|| along(from))
                }
                _ => None,
            }
        };
        let closing = past.iter().filter_map(|&by| Some((closed_at(by)?, by)));
        let mut closing: Vec<(f64, u32)> = closing.collect();
        closing.sort_by(|a, b| a.0.total_cmp(&b.0));
        match closing[..] {
            [(far, face), ref others @ ..] => End::Closed(Closed {
                face,
                with: others.iter().map(|(_, face)| *face).collect(),
                at: on_axis(axis, out, far),
            }),
            [] => End::Uneven(past),
        }
    }

    /// From the hole's wall out along `out`, a unit vector, to the face it leaves its plate by,
    /// or what ends it (section 2.3): on through each face about its axis that's no narrower
    /// than where it starts, and through each flat face its whole edge leads on from.
    fn way(&self, wall: u32, axis: &Axis, out: [f64; 3]) -> Way {
        let along = |rim: &Rim| nm(dot(sub(rim.center, axis.origin), out));
        let mut steps: Vec<Step> = Vec::new();
        let first = match self.far_end(wall, axis, out) {
            Ok(rim) => rim,
            Err(edges) => {
                return Way {
                    rim: None,
                    steps,
                    end: self.uneven(&edges, wall, axis, out),
                };
            }
        };
        let closed = |face: u32, rim: &Rim| {
            End::Closed(Closed {
                face,
                with: Vec::new(),
                at: rim.center,
            })
        };
        let mut rim = first.clone();
        // Each turn goes farther out, so it ends.
        let end = loop {
            let past = self.all_past(&rim.edges, rim.face);
            let [next] = past[..] else {
                break self.uneven(&rim.edges, rim.face, axis, out);
            };
            let from = Rim {
                face: next,
                ..rim.clone()
            };
            let (floor, start, face) = match self.surface(next) {
                Some(Surface::Plane { normal, .. }) => {
                    if dot(*normal, out) < 0.0 {
                        break closed(next, &from);
                    }
                    match self.rises(&from, axis, out) {
                        Some((outer, up)) => (Some(from), outer, up),
                        None => break End::Flat(from),
                    }
                }
                Some(surface) if is_about(surface, axis) => (None, from, next),
                _ => break End::Uneven(past),
            };
            if self.narrows(face, axis, out, (start.radius, start.center)) {
                break closed(face, &start);
            }
            let step = |end: Option<Rim>| Step {
                floor: floor.clone(),
                face,
                start: start.clone(),
                widest: self.widest(face, axis, &start, end.as_ref()),
                end,
            };
            match self.far_end(face, axis, out) {
                // It goes back round the hole's mouth, as the crown of a boss does, so that's
                // what the hole opens in.
                Ok(far) if along(&far) <= along(&start) => break End::Uneven(vec![face]),
                Ok(far) if nm(far.radius - start.radius) < -MEETS => break closed(face, &start),
                Ok(far) => {
                    steps.push(step(Some(far.clone())));
                    rim = far;
                }
                // It's wider past its edge, and closes at its far side.
                Err(_) if matches!(self.surface(face), Some(Surface::Sphere { .. })) => {
                    break closed(face, &start);
                }
                Err(edges) => {
                    steps.push(step(None));
                    break self.uneven(&edges, face, axis, out);
                }
            }
        };
        Way {
            rim: Some(first),
            steps,
            end,
        }
    }

    /// The next length of the hole that `wall` is one of, farther along `out`: the nearest
    /// other face of its cylinder there that's a hole's, unless what's in the way of that one
    /// closes it on this side.
    fn next_length(&self, wall: u32, axis: &Axis, out: [f64; 3]) -> Option<u32> {
        let back = out.map(|c| -c);
        // Twice how far along its middle is.
        let middle = |face: u32| nm(self.goes(face, axis, out)) - nm(self.goes(face, axis, back));
        let from = middle(wall);
        let others = self.merged.iter().filter_map(|face| face.pieces.first());
        let farther = others.copied().filter(|&face| {
            self.one_cylinder(wall, face) && middle(face) > from && !self.is_shaft(face, axis)
        });
        let next = farther.min_by_key(|&face| middle(face))?;
        let closed = matches!(self.way(next, axis, back).end, End::Closed(_));
        (!closed).then_some(next)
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
            middle: face.centroid,
            ways,
        })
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

    /// Whether the flat `face`, square to `about`, lies within `radius` of it, however far
    /// along it is: false where an edge of the face is neither straight nor a circle's.
    pub fn fits(&self, face: u32, about: &Axis, radius: f64) -> bool {
        self.edges(face).iter().all(|&edge| {
            let Some(at) = self.edge(edge).map(|edge| edge.start) else {
                return false;
            };
            // Where the axis goes through the face.
            let along = dot(sub(at, about.origin), about.direction);
            let from = on_axis(about, about.direction, along);
            let span = self.span(edge, from);
            span.is_some_and(|span| nm(span.far - radius) <= MEETS)
        })
    }
}
