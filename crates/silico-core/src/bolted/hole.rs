//! A hole of a finished body, read from its wall alone (docs/design/bolted-joints.md, sections
//! 2.3 and 4.3): its faces each way out along its axis, to the face it opens in or to what ends
//! it, whatever goes through it, and whether or not a joint there fits.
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
use crate::lines::{parallel, point_to_line};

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
    /// Every face that's the hole's, with those it opens in, or what ends it: sorted.
    pub own: Vec<u32>,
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

/// A wider part of a hole than its wall: one face of it, going out, as a counterbore's wall is,
/// or the chamfer at its mouth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wider {
    /// Across, where it starts.
    pub from: Length,
    /// And at its widest.
    pub across: Length,
    pub depth: Length,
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
                radius: far,
            },
        ) => one_line(axis, its) && near(*radius, *far),
        (
            Surface::Cone {
                axis,
                radius,
                half_angle,
            },
            Surface::Cone {
                axis: its,
                radius: far,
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
                && near(radius + along * libm::tan(*half_angle), *far)
        }
        (
            Surface::Sphere { axis, radius },
            Surface::Sphere {
                axis: its,
                radius: far,
            },
        ) => one_point(axis, its) && near(*radius, *far),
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

/// Whether a surface about a hole's axis comes to a point along `out`, as a drill leaves it.
fn narrows(surface: &Surface, out: [f64; 3]) -> bool {
    match surface {
        Surface::Cone {
            axis, half_angle, ..
        } => half_angle * dot(axis.direction, out) < 0.0,
        Surface::Sphere { .. } => true,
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
struct Whole {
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
    wholes: Vec<Whole>,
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
    /// It ends in its plate, or goes on narrower, at this face.
    Closed(u32),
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

    /// The wider parts past its first floor, going out as far as the floor `to`, or as far as
    /// they go in whole circles: where each starts and ends is as `at` rounds it.
    pub fn wider(&self, to: Option<&Rim>, at: impl Fn([f64; 3]) -> i64) -> Vec<Wider> {
        let is_there = |step: &Step| match (&step.floor, to) {
            (Some(floor), Some(to)) => floor.face == to.face,
            _ => false,
        };
        let past = self.steps.iter().skip_while(|step| step.floor.is_none());
        let past = past.take_while(|step| !is_there(step));
        past.filter_map(|step| {
            let end = step.end.as_ref()?;
            Some(Wider {
                from: length(2.0 * step.start.radius),
                across: length(2.0 * step.widest),
                depth: Length::from_nm((at(end.center) - at(step.start.center)).abs()),
            })
        })
        .collect()
    }

    /// Every face it goes by, by the first of its pieces: past the wall, and what it opens in,
    /// if that's one face, or is ended by.
    fn faces(&self) -> impl Iterator<Item = u32> + '_ {
        let steps = self.steps.iter();
        let steps = steps.flat_map(|step| {
            let floor = step.floor.as_ref().map(|floor| floor.face);
            floor.into_iter().chain([step.face])
        });
        let last = match &self.end {
            End::Flat(rim) => Some(rim.face),
            End::Closed(face) => Some(*face),
            End::Uneven(faces) => match faces[..] {
                [one] => Some(one),
                _ => None,
            },
        };
        steps.chain(last)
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

    /// Whether `wall` is this hole's too, by another of its pieces.
    pub fn is(&self, wall: Wall) -> bool {
        let its = self.hole.wall;
        its.body == wall.body && self.read.one(its.face, wall.face)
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
        // The first piece each is known to be one with: itself, to begin with.
        let mut first: Vec<usize> = (0..faces.len()).collect();
        let lead = |first: &[usize], mut at: usize| {
            // Each is one with a face before it, or none, so this ends.
            while let Some(&before) = first.get(at).filter(|&&before| before < at) {
                at = before;
            }
            at
        };
        for at in &sides {
            let [a, b] = at[..] else { continue };
            let (Some(a), Some(b)) = (place(a), place(b)) else {
                continue;
            };
            let (Some(one), Some(other)) = (faces.get(a), faces.get(b)) else {
                continue;
            };
            if one_surface(&one.surface, &other.surface) {
                let (a, b) = (lead(&first, a), lead(&first, b));
                if let Some(later) = first.get_mut(a.max(b)) {
                    *later = a.min(b);
                }
            }
        }
        let mut wholes: Vec<Whole> = Vec::new();
        let mut of: Vec<usize> = Vec::new();
        for (at, face) in (0..faces.len()).zip(1u32..) {
            // Its first piece has been met, unless it's that itself.
            let its = of.get(lead(&first, at)).copied();
            let its = its.unwrap_or_else(|| {
                wholes.push(Whole::default());
                wholes.len() - 1
            });
            of.push(its);
            if let Some(whole) = wholes.get_mut(its) {
                whole.pieces.push(face);
            }
        }
        for (edge, at) in (1u32..).zip(&sides) {
            let its = at.iter().filter_map(|&face| of.get(place(face)?).copied());
            let its: BTreeSet<usize> = its.collect();
            for &whole in &its {
                if let Some(whole) = wholes.get_mut(whole) {
                    if its.len() > 1 {
                        whole.edges.push(edge);
                    } else {
                        whole.seams.push(edge);
                    }
                }
            }
        }
        Read {
            body,
            sides,
            wholes,
            of,
        }
    }

    fn whole(&self, face: u32) -> Option<&Whole> {
        self.wholes.get(*self.of.get(place(face)?)?)
    }

    /// Whether two faces are pieces of one.
    fn one(&self, a: u32, b: u32) -> bool {
        let of = |face| place(face).and_then(|at| self.of.get(at));
        of(a).is_some() && of(a) == of(b)
    }

    /// The faces `face` is in.
    pub fn pieces(&self, face: u32) -> &[u32] {
        self.whole(face).map_or(&[], |whole| &whole.pieces)
    }

    /// Its edges, but those where its pieces join.
    pub fn edges(&self, face: u32) -> &[u32] {
        self.whole(face).map_or(&[], |whole| &whole.edges)
    }

    fn seams(&self, face: u32) -> &[u32] {
        self.whole(face).map_or(&[], |whole| &whole.seams)
    }

    fn surface(&self, face: u32) -> Option<&'a Surface> {
        let faces = &self.body.description.faces;
        faces.get(place(face)?).map(|face| &face.surface)
    }

    fn is_flat(&self, face: u32) -> bool {
        matches!(self.surface(face), Some(Surface::Plane { .. }))
    }

    fn edge(&self, edge: u32) -> Option<&'a EdgeDescription> {
        self.body.description.edges.get(place(edge)?)
    }

    /// The face past `edge` from `face`, by the first of its pieces: none past a seam.
    pub fn past(&self, edge: u32, face: u32) -> Option<u32> {
        let mut faces = self.sides.get(place(edge)?)?.iter().copied();
        let past = faces.find(|&other| !self.one(face, other))?;
        self.pieces(past).first().copied()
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
    /// `axis` with nothing of the face past it. Else the faces past the end it has.
    pub fn far_end(&self, face: u32, axis: &Axis, out: [f64; 3]) -> Result<Rim, Vec<u32>> {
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
        Err(farthest.map_or_else(Vec::new, |edge| {
            self.all_past(&self.loop_of(edge, face), face)
        }))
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

    /// Whether the round `wall` is a shaft's and not a hole's: whether the first flat face that
    /// it, or a face about its axis past it, ends at is in the circle where it faces on out, a
    /// shaft's end, or outside it where it faces back, what a shaft stands on.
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

    /// How near `axis` a face about it comes between its edges, and how far off, by the
    /// middles of its seams: a bead in a hole, or a groove.
    fn between(&self, face: u32, axis: &Axis) -> Option<[f64; 2]> {
        let seams = self.seams(face).iter();
        let middles = seams.filter_map(|&edge| self.edge(edge)).map(|edge| {
            let off = point_to_line(edge.middle, axis.origin, axis.direction);
            [off, off]
        });
        middles.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }

    /// From the hole's wall out along `out`, a unit vector, to the face it leaves its plate by,
    /// or what ends it (section 2.3): on through each face about its axis that's no narrower
    /// than where it starts, and through each flat face its whole edge leads on from.
    fn way(&self, wall: u32, axis: &Axis, out: [f64; 3]) -> Way {
        let along = |at: [f64; 3]| nm(dot(sub(at, axis.origin), out));
        let mut steps: Vec<Step> = Vec::new();
        let mut rim = match self.far_end(wall, axis, out) {
            Ok(rim) => rim,
            Err(past) => {
                let end = End::Uneven(past);
                return Way { steps, end };
            }
        };
        // Each turn goes farther out, so it ends.
        let end = loop {
            let past = self.all_past(&rim.edges, rim.face);
            let [next] = past[..] else {
                break End::Uneven(past);
            };
            let Some(surface) = self.surface(next) else {
                break End::Uneven(past);
            };
            let from = Rim {
                face: next,
                ..rim.clone()
            };
            let (floor, start, face) = if let Surface::Plane { normal, .. } = surface {
                if dot(*normal, out) < 0.0 {
                    break End::Closed(next);
                }
                match self.rises(&from, axis, out) {
                    Some((outer, up)) => (Some(from), outer, up),
                    None => break End::Flat(from),
                }
            } else if is_about(surface, axis) {
                (None, from, next)
            } else {
                break End::Uneven(past);
            };
            let [least, most] = self.between(face, axis).unwrap_or([start.radius; 2]);
            if nm(least - start.radius) < -MEETS {
                break End::Closed(face);
            }
            let step = |end: Option<Rim>, to: f64| Step {
                floor: floor.clone(),
                face,
                start: start.clone(),
                widest: start.radius.max(most).max(to),
                end,
            };
            match self.far_end(face, axis, out) {
                Ok(far)
                    if along(far.center) > along(rim.center)
                        && nm(far.radius) >= nm(start.radius) =>
                {
                    steps.push(step(Some(far.clone()), far.radius));
                    rim = far;
                }
                Ok(_) => break End::Closed(face),
                Err(_) if self.surface(face).is_some_and(|s| narrows(s, out)) => {
                    break End::Closed(face);
                }
                Err(past) => {
                    steps.push(step(None, start.radius));
                    break End::Uneven(past);
                }
            }
        };
        Way { steps, end }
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
        let own = ways.iter().flat_map(Way::faces).chain([wall.face]);
        let own: BTreeSet<u32> = own.flat_map(|face| self.pieces(face)).copied().collect();
        let end = |way: &Way, out: [f64; 3]| {
            // What it opens in goes on past it; what ends it is its own.
            let its = way.steps.iter().map(|step| step.face).chain([wall.face]);
            let last = match way.end {
                End::Closed(face) => Some(face),
                _ => None,
            };
            let far = its.chain(last).map(|face| self.goes(face, &axis, out));
            on_axis(&axis, out, far.fold(f64::NEG_INFINITY, f64::max))
        };
        let [to, from] = [end(&ways[0], along), end(&ways[1], back)];
        Some(Bore {
            read: self,
            hole: Hole {
                wall,
                across: length(2.0 * radius),
                own: own.into_iter().collect(),
                along,
                ends: [from, to],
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
        let x = normalize(sub(about.start, axis.origin));
        let y = cross(normalize(axis.direction), x);
        // Round the circle from where the edge starts, 0 to a whole turn.
        let turn = |to: [f64; 3]| {
            let turn = libm::atan2(dot(to, y), dot(to, x));
            if turn < 0.0 { turn + TAU } else { turn }
        };
        let [middle, end] = [about.middle, about.end].map(|at| turn(sub(at, axis.origin)));
        let whole = self.close(&[edge]);
        let is_on = |to: [f64; 3]| {
            let at = turn(to);
            whole || if middle < end { at <= end } else { at >= end }
        };
        let toward = sub(from, axis.origin);
        let apart = norm(toward);
        if nm(apart) == 0 {
            // From its centre every point of it is as far.
            [span.near, span.far] = [*radius; 2];
            return Some(span);
        }
        if is_on(toward) {
            span.near = (apart - radius).abs();
            span.at = [0, 1, 2].map(|i| axis.origin[i] + toward[i] * radius / apart);
        }
        if is_on(toward.map(|c| -c)) {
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
