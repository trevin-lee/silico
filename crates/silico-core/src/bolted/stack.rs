//! A bolted joint's holes read (docs/design/bolted-joints.md, section 2): from the walls a
//! screw goes through, each a face of a finished body, which walls take one screw, and along
//! each screw what it clamps: how thick each plate is, where the head and the nut sit, and
//! how much of a tapped plate has thread.
//!
//! No document is read and no kernel asked. A body is what its model keeps of it, each
//! element's description and the topology of its last step, so a wall is a face's number,
//! and each [`Fault`] is data, for its reader to name and word.
//!
//! Two axes are parallel, and as far apart, as `angle` and `center_distance` read them, so
//! what a joint judges can be measured. Along a screw, each place is rounded to the nanometre
//! once, from the head's seat, and every length after is a difference of whole nanometres: so
//! the plates add up to the grip.

use std::collections::BTreeSet;
use std::f64::consts::TAU;

use silico_protocol::vec3::{cross, dot, norm, normalize, sub};
use silico_protocol::{Axis, Description, EdgeCurve, EdgeDescription, Surface, Topology};

use crate::document::{Angle, Length};
use crate::lines::{lines_angle, parallel, point_to_line};

/// A finished body, as its model describes it.
#[derive(Debug, Clone, Copy)]
pub struct Body<'a> {
    pub description: &'a Description,
    pub topology: &'a Topology,
}

/// A hole's wall: a cylinder's face of a body, by the body's place among those given and the
/// face's number in it, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Wall {
    pub body: usize,
    pub face: u32,
}

/// The holes a joint's screws go through.
#[derive(Debug, Clone)]
pub struct Holes<'a> {
    /// The walls of each plate, two plates at least, from the head to the nut or the tapped
    /// plate: a screw for each of the first's.
    pub entries: &'a [Vec<Wall>],
    /// The screw's thread, across.
    pub diameter: Length,
    /// The last plate's holes are tapped, so each holds its screw on its own axis.
    pub tapped: bool,
}

/// One screw's way through its plates.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    /// Out of the head, a unit vector.
    pub out: [f64; 3],
    pub head: Seat,
    /// The plates it clamps, from the head.
    pub plates: Vec<Clamped>,
    pub foot: Foot,
}

/// A hole a screw goes through.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    pub wall: Wall,
    /// Its wall, across: a chamfer is left out.
    pub across: Length,
    /// Every face that's the hole's, and those it opens in: sorted.
    pub own: Vec<u32>,
    /// Where its plate starts and ends on its axis, the head's end first; in a tapped plate,
    /// where its wall ends.
    pub ends: [[f64; 3]; 2],
}

/// A plate a screw clamps.
#[derive(Debug, Clone, PartialEq)]
pub struct Clamped {
    pub hole: Hole,
    /// From the plate before, or the head's seat, to the plate after, or the nut's.
    pub thickness: Length,
}

/// The flat face a head or a nut sits on.
#[derive(Debug, Clone, PartialEq)]
pub struct Seat {
    pub wall: Wall,
    pub face: u32,
    /// On the axis.
    pub center: [f64; 3],
    /// Its edge about the hole, across.
    pub inner: Length,
    /// How wide a disc about the axis its other edges leave room for: those that are lines
    /// and circles, none if it has none of them.
    pub room: Option<Length>,
    /// Its other edges, of any other curve, whose distance from the centre is the kernel's to
    /// measure.
    pub curved: Vec<u32>,
    /// The wider parts of the hole past it, going out, the seat the first one's floor.
    pub counterbores: Vec<Counterbore>,
}

/// A wider part of a hole, from its floor to the next one's or to the face the hole leaves its
/// plate by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counterbore {
    /// Across, at its widest.
    pub across: Length,
    pub depth: Length,
}

/// What holds the screw at its far end.
#[derive(Debug, Clone, PartialEq)]
pub enum Foot {
    Nut(Seat),
    Tapped(Tapped),
}

/// A tapped hole, its lengths from where its plate starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Tapped {
    pub hole: Hole,
    /// Where its wall starts, past any chamfer, and where it ends.
    pub from: Length,
    pub to: Length,
    /// Whether the hole goes on out of its plate there, so a longer screw comes through.
    pub through: bool,
    /// Its edge in the face the plate before it sits on.
    pub opening: Rim,
}

/// A hole's edge in a flat face square to it: one whole circle about its axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rim {
    pub face: u32,
    pub edge: u32,
    pub radius: f64,
    /// Its centre, on the axis.
    pub center: [f64; 3],
}

impl Stack {
    /// The hole in each plate, from the head.
    pub fn holes(&self) -> impl Iterator<Item = &Hole> {
        let tapped = match &self.foot {
            Foot::Tapped(tapped) => Some(&tapped.hole),
            Foot::Nut(_) => None,
        };
        self.plates.iter().map(|plate| &plate.hole).chain(tapped)
    }

    /// How much of the screw's thread is in the tapped plate's: what lies in both the hole's
    /// wall and the screw's threaded end, for a screw `length` long, threaded for
    /// `thread_length` of it, with a washer of `washer` under its head. None at a nut.
    pub fn engaged(&self, length: Length, thread_length: Length, washer: Length) -> Option<Length> {
        let Foot::Tapped(tapped) = &self.foot else {
            return None;
        };
        let grip: i128 = self
            .plates
            .iter()
            .map(|p| i128::from(p.thickness.nm()))
            .sum();
        // From where the tapped plate starts.
        let tip = i128::from(length.nm()) - i128::from(washer.nm()) - grip;
        let threaded = tip - i128::from(thread_length.nm());
        let from = threaded.max(i128::from(tapped.from.nm()));
        let to = tip.min(i128::from(tapped.to.nm()));
        i64::try_from((to - from).max(0)).ok().map(Length::from_nm)
    }
}

/// Which end of a hole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Head,
    Nut,
}

/// What keeps holes from being a joint's.
#[derive(Debug, Clone, PartialEq)]
pub enum Fault {
    /// It isn't a cylinder's face, so no hole's wall.
    NotRound(Wall),
    /// No hole of the plate `among`, on a parallel axis, is near enough for one straight
    /// screw through both: the nearest is `apart`, and their clearances allow `allowed`.
    NoPartner {
        wall: Wall,
        among: usize,
        nearest: Option<Near>,
    },
    /// Its axis is `angle` off every hole's of the first plate, and `to`'s is the nearest.
    NotParallel { wall: Wall, to: Wall, angle: Angle },
    /// Each lines up with the first, and no straight screw goes through them all.
    NoPlace(Vec<Wall>),
    /// Two holes of one plate that one screw would go through.
    Shared([Wall; 2]),
    /// One hole of a plate whose wall is two faces, so the plate is two layers there.
    Split([Wall; 2]),
    /// Two plates that follow each other are one body, so nothing is clamped between them.
    OneBody([Wall; 2]),
    /// The second isn't past the first, along the screw from the head.
    OutOfOrder([Wall; 2]),
    /// The second's plate starts `by` past the first's end, or, below 0, before it.
    Apart { walls: [Wall; 2], by: Length },
    /// The hole ends in its plate at that side, or narrows there, at `face`.
    Closed { wall: Wall, side: Side, face: u32 },
    /// The hole doesn't open there in a flat face square to it, its edge one whole circle:
    /// it opens in `face`, or its own is uneven.
    NotFlat { wall: Wall, side: Side, face: u32 },
}

/// The nearest hole to one with no partner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Near {
    pub wall: Wall,
    pub apart: Length,
    /// How far apart the two's clearances let their axes be.
    pub allowed: Length,
}

/// Why holes couldn't be read, all of it that's found at once.
#[derive(Debug, Clone, PartialEq)]
pub struct Misread {
    pub faults: Vec<Fault>,
    /// Of each plate, the walls that do line up with one in every other: what a joint could
    /// name.
    pub paired: Vec<Vec<Wall>>,
}

/// The stack of each screw through `holes`, in the order of the first plate's walls: none for
/// fewer than two plates, which are no joint.
pub fn stacks(bodies: &Bodies<'_>, holes: &Holes<'_>) -> Result<Vec<Stack>, Misread> {
    let misread = |faults| Misread {
        faults,
        paired: vec![Vec::new(); holes.entries.len()],
    };
    let mut faults = Vec::new();
    let mut entries = Vec::new();
    for walls in holes.entries {
        let bores = walls.iter().filter_map(|&wall| {
            let bore = bodies.of_wall(wall).and_then(|body| body.bore(wall));
            if bore.is_none() {
                faults.push(Fault::NotRound(wall));
            }
            bore
        });
        entries.push(bores.collect::<Vec<Bore<'_>>>());
    }
    if !faults.is_empty() {
        return Err(misread(faults));
    }
    let screws = lined_up(&entries, holes.diameter, holes.tapped)?;
    let mut stacks = Vec::new();
    for bores in screws {
        match stack(&bores, holes.tapped) {
            Ok(stack) => stacks.extend(stack),
            Err(fault) => faults.push(fault),
        }
    }
    if faults.is_empty() {
        Ok(stacks)
    } else {
        Err(misread(faults))
    }
}

/// A hole's wall, read.
#[derive(Clone)]
struct Bore<'r> {
    read: &'r Read<'r>,
    wall: Wall,
    axis: Axis,
    across: Length,
    /// Its centre of area.
    middle: [f64; 3],
}

/// As far as a hole's places go, in nanometres: past any point the kernel makes
/// ([`MAX_POINT_COORDINATE`](silico_protocol::MAX_POINT_COORDINATE)), and near enough that a
/// difference of two of them, or a sum, is still a whole number of nanometres.
const FARTHEST: i64 = i64::MAX / 4;

/// `mm` in whole nanometres, as a length is rounded, or the [`FARTHEST`] there is.
pub(super) fn nm(mm: f64) -> i64 {
    let past = if mm < 0.0 { -FARTHEST } else { FARTHEST };
    let nm = Length::rounded(mm).map_or(past, Length::nm);
    nm.clamp(-FARTHEST, FARTHEST)
}

/// How far `bore`'s axis is from `screw`'s, parallel to it, as `center_distance` reads it.
fn apart(screw: &Bore<'_>, bore: &Bore<'_>) -> i64 {
    nm(point_to_line(
        bore.axis.origin,
        screw.axis.origin,
        screw.axis.direction,
    ))
}

/// Which holes take one screw: for each of the first plate's, one of each plate's
/// (section 2.2).
fn lined_up<'b, 'r>(
    entries: &'b [Vec<Bore<'r>>],
    diameter: Length,
    tapped: bool,
) -> Result<Vec<Vec<&'b Bore<'r>>>, Misread> {
    let Some((screws, others)) = entries.split_first() else {
        return Ok(Vec::new());
    };
    // Twice how far off its own axis a hole lets a straight screw be: a tapped one, or one
    // that's too small, not at all.
    let loose = |entry: usize, bore: &Bore<'_>| {
        if tapped && entry + 1 == entries.len() {
            0
        } else {
            bore.across.nm().saturating_sub(diameter.nm()).max(0)
        }
    };
    let mut faults = Vec::new();
    // Two holes of the first plate on one axis are one hole in two faces, and not two screws.
    for (place, bore) in screws.iter().enumerate() {
        let same = |other: &&Bore<'_>| {
            parallel(bore.axis.direction, other.axis.direction) && apart(bore, other) <= 1
        };
        if let Some(other) = screws.iter().skip(place + 1).find(same) {
            faults.push(Fault::Split([bore.wall, other.wall]));
        }
    }
    let mut taken: Vec<Vec<Option<&Bore<'_>>>> = Vec::new();
    for (entry, bores) in (1..).zip(others) {
        let allowed =
            |screw: &Bore<'_>, bore: &Bore<'_>| loose(0, screw).saturating_add(loose(entry, bore));
        let near = |screw: &Bore<'_>, bore: &Bore<'_>, wall| Near {
            wall,
            apart: Length::from_nm(apart(screw, bore)),
            allowed: Length::from_nm(allowed(screw, bore) / 2),
        };
        let mut takes: Vec<Option<&Bore<'_>>> = vec![None; screws.len()];
        // The screws a hole near them was too far from, said once and not from both sides.
        let mut said = vec![false; screws.len()];
        for bore in bores {
            let Some((place, screw)) = nearest(bore, screws) else {
                faults.push(tilted(bore, screws).unwrap_or(Fault::NoPartner {
                    wall: bore.wall,
                    among: 0,
                    nearest: None,
                }));
                continue;
            };
            if 2 * i128::from(apart(screw, bore)) > i128::from(allowed(screw, bore)) {
                faults.push(Fault::NoPartner {
                    wall: bore.wall,
                    among: 0,
                    nearest: Some(near(screw, bore, screw.wall)),
                });
                said[place] = true;
            } else if let Some(other) = takes[place] {
                let walls = [other.wall, bore.wall];
                faults.push(if apart(other, bore) <= 1 && other.across == bore.across {
                    Fault::Split(walls)
                } else {
                    Fault::Shared(walls)
                });
            } else {
                takes[place] = Some(bore);
            }
        }
        for ((screw, bore), said) in screws.iter().zip(&takes).zip(&said) {
            if bore.is_none() && !said {
                let nearest = nearest(screw, bores).map(|(_, bore)| near(screw, bore, bore.wall));
                faults.push(Fault::NoPartner {
                    wall: screw.wall,
                    among: entry,
                    nearest,
                });
            }
        }
        taken.push(takes);
    }
    // Each screw's holes, where every plate has one.
    let whole: Vec<Vec<&Bore<'_>>> = (0..screws.len())
        .filter_map(|place| {
            let others = taken.iter().map(|takes| takes[place]);
            std::iter::once(Some(&screws[place]))
                .chain(others)
                .collect()
        })
        .collect();
    for bores in &whole {
        let clearances = bores.iter().enumerate();
        let clearances: Vec<(&Bore<'_>, i64)> = clearances
            .map(|(entry, bore)| (*bore, loose(entry, bore)))
            .collect();
        if !one_place(&clearances) {
            faults.push(Fault::NoPlace(bores.iter().map(|bore| bore.wall).collect()));
        }
    }
    if faults.is_empty() {
        return Ok(whole);
    }
    let of_entry = |entry: usize| {
        whole
            .iter()
            .filter_map(move |b| b.get(entry))
            .map(|b| b.wall)
    };
    Err(Misread {
        faults,
        paired: (0..entries.len())
            .map(|entry| of_entry(entry).collect())
            .collect(),
    })
}

/// The one of `among` on an axis parallel to `bore`'s and nearest it, the first of those as
/// near, and its place.
fn nearest<'b, 'r>(bore: &Bore<'_>, among: &'b [Bore<'r>]) -> Option<(usize, &'b Bore<'r>)> {
    among
        .iter()
        .enumerate()
        .filter(|(_, other)| parallel(other.axis.direction, bore.axis.direction))
        .min_by_key(|(_, other)| apart(other, bore))
}

/// How far off parallel `bore` is to every one of `screws`: of those it's least off, the
/// nearest to its middle. None if there are none.
fn tilted(bore: &Bore<'_>, screws: &[Bore<'_>]) -> Option<Fault> {
    let off = |screw: &Bore<'_>| {
        let angle = lines_angle(screw.axis.direction, bore.axis.direction)?;
        let gap = point_to_line(bore.middle, screw.axis.origin, screw.axis.direction);
        Some((angle, nm(gap), screw.wall))
    };
    let (angle, _, to) = screws
        .iter()
        .filter_map(off)
        .min_by_key(|(a, gap, _)| (a.ndeg(), *gap))?;
    Some(Fault::NotParallel {
        wall: bore.wall,
        to,
        angle,
    })
}

/// Whether one straight screw goes through every hole, each with twice how far off its axis
/// it lets the screw be: whether discs that wide about their axes have a place in common, to
/// the nanometre. If they have, one of these is in them all: the middle of one of them, or
/// where two of their edges cross.
fn one_place(holes: &[(&Bore<'_>, i64)]) -> bool {
    let Some((first, _)) = holes.first() else {
        return true;
    };
    let along = normalize(first.axis.direction);
    // Any direction square to it: from the axis of the model it's least along.
    let least = (0..3).min_by(|&a, &b| along[a].abs().total_cmp(&along[b].abs()));
    let mut model = [0.0; 3];
    if let Some(axis) = least.and_then(|least| model.get_mut(least)) {
        *axis = 1.0;
    }
    let x = normalize(cross(along, model));
    let y = cross(along, x);
    let discs: Vec<([f64; 2], f64)> = holes
        .iter()
        .map(|(bore, loose)| {
            let from = sub(bore.axis.origin, first.axis.origin);
            ([dot(from, x), dot(from, y)], *loose as f64 / 2e6)
        })
        .collect();
    let within = |place: [f64; 2]| {
        discs
            .iter()
            .all(|(center, radius)| nm(flat_distance(place, *center) - radius) <= 0)
    };
    let crossings = discs.iter().enumerate().flat_map(|(place, a)| {
        let later = discs.iter().skip(place + 1);
        later.flat_map(move |b| crossing(*a, *b))
    });
    discs
        .iter()
        .map(|(center, _)| *center)
        .chain(crossings)
        .any(within)
}

/// Where two circles cross, or, no further apart than rounding, touch.
fn crossing((a, ra): ([f64; 2], f64), (b, rb): ([f64; 2], f64)) -> Vec<[f64; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let far = flat_distance(a, b);
    if far == 0.0 {
        return Vec::new();
    }
    let along = (far * far + ra * ra - rb * rb) / (2.0 * far);
    let aside = (ra * ra - along * along).max(0.0).sqrt();
    let (ux, uy) = (dx / far, dy / far);
    [aside, -aside]
        .map(|aside| {
            [
                a[0] + along * ux - aside * uy,
                a[1] + along * uy + aside * ux,
            ]
        })
        .to_vec()
}

fn flat_distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    (dx * dx + dy * dy).sqrt()
}

/// Where an element's own is among its kind's, which are numbered from 1.
fn place(number: u32) -> Option<usize> {
    usize::try_from(number).ok()?.checked_sub(1)
}

/// The line a surface is the same all round, if it's one of those a hole is made of.
fn round_about(surface: &Surface) -> Option<&Axis> {
    match surface {
        Surface::Cylinder { axis, .. }
        | Surface::Cone { axis, .. }
        | Surface::Sphere { axis, .. }
        | Surface::Torus { axis, .. } => Some(axis),
        _ => None,
    }
}

/// Whether two lines are one, to the nanometre.
fn one_line(a: &Axis, b: &Axis) -> bool {
    parallel(a.direction, b.direction)
        && nm(point_to_line(b.origin, a.origin, a.direction)) <= MEETS
}

/// Plates this near, in nanometres, meet: each place is rounded once, so two that are one may
/// read as one apart.
pub(super) const MEETS: i64 = 1;

/// The bodies holes are read from, once for every joint there is.
pub struct Bodies<'a>(Vec<Read<'a>>);

impl<'a> Bodies<'a> {
    pub fn of(bodies: impl IntoIterator<Item = Body<'a>>) -> Self {
        Bodies(bodies.into_iter().map(Read::of).collect())
    }

    /// The body `wall` is a face of.
    pub(super) fn of_wall(&self, wall: Wall) -> Option<&Read<'a>> {
        self.0.get(wall.body)
    }
}

/// A body, with the faces at each of its edges.
pub(super) struct Read<'a> {
    body: Body<'a>,
    sides: Vec<Vec<u32>>,
}

/// The hole's way out of its plate from its wall, along one way.
struct Way {
    /// Its faces past the wall, its counterbores' floors among them.
    passed: Vec<u32>,
    /// Its edge in each counterbore's floor, from the wall out.
    floors: Vec<Rim>,
    /// Its edge in the face it leaves its plate by.
    leaves: Rim,
}

impl Way {
    /// Its edge in the first flat face out from the wall, which a head or a nut sits on.
    fn seat(&self) -> &Rim {
        self.floors.first().unwrap_or(&self.leaves)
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
        Read { body, sides }
    }

    fn surface(&self, face: u32) -> Option<&'a Surface> {
        let faces = &self.body.description.faces;
        faces.get(place(face)?).map(|face| &face.surface)
    }

    fn edge(&self, edge: u32) -> Option<&'a EdgeDescription> {
        self.body.description.edges.get(place(edge)?)
    }

    pub(super) fn edges(&self, face: u32) -> &'a [u32] {
        let of = place(face).and_then(|at| self.body.topology.face_edges.get(at));
        of.map_or(&[], Vec::as_slice)
    }

    fn outer(&self, face: u32) -> &'a [u32] {
        let of = place(face).and_then(|at| self.body.topology.outer_edges.get(at));
        of.map_or(&[], Vec::as_slice)
    }

    /// The face past `edge` from `face`.
    pub(super) fn past(&self, edge: u32, face: u32) -> Option<u32> {
        let faces = self.sides.get(place(edge)?)?;
        faces.iter().copied().find(|&other| other != face)
    }

    /// A hole's wall, if `wall` is a cylinder's face.
    fn bore(&'a self, wall: Wall) -> Option<Bore<'a>> {
        let face = self.body.description.faces.get(place(wall.face)?)?;
        let Surface::Cylinder { axis, radius } = &face.surface else {
            return None;
        };
        Some(Bore {
            read: self,
            wall,
            axis: *axis,
            across: length(2.0 * radius),
            middle: face.centroid,
        })
    }

    /// `edge` of `face`, if it's one whole circle about `axis`.
    fn rim(&self, face: u32, edge: u32, axis: &Axis) -> Option<Rim> {
        let EdgeCurve::Circle {
            axis: about,
            radius,
        } = &self.edge(edge)?.curve
        else {
            return None;
        };
        let ends = self.body.topology.edge_vertices.get(place(edge)?)?;
        (ends.len() == 1 && one_line(axis, about)).then_some(Rim {
            face,
            edge,
            radius: *radius,
            center: about.origin,
        })
    }

    /// Where `face` ends farthest along `out`: its edge there, one whole circle about `axis`
    /// with nothing of the face past it. Else the face past the farthest of its edges that
    /// have one.
    fn far_end(&self, face: u32, axis: &Axis, out: [f64; 3]) -> Result<Rim, u32> {
        let along = |at: [f64; 3]| dot(sub(at, axis.origin), out);
        let edges = self.edges(face);
        let reach = |edge: u32| {
            let EdgeDescription {
                start, end, middle, ..
            } = self.edge(edge)?;
            let far = [start, end, middle].map(|&at| along(at));
            Some(far.into_iter().fold(f64::NEG_INFINITY, f64::max))
        };
        let far = edges.iter().filter_map(|&edge| reach(edge));
        let far = far.fold(f64::NEG_INFINITY, f64::max);
        let rims = edges.iter().filter_map(|&edge| self.rim(face, edge, axis));
        let rim = rims.max_by(|a, b| along(a.center).total_cmp(&along(b.center)));
        rim.filter(|rim| nm(far - along(rim.center)) <= MEETS)
            .ok_or_else(|| {
                // A seam has the face itself on both sides.
                let past = edges.iter().filter_map(|&edge| {
                    let past = self.past(edge, face)?;
                    Some((reach(edge)?, past))
                });
                let farthest = past.max_by(|a, b| a.0.total_cmp(&b.0));
                farthest.map_or(face, |(_, past)| past)
            })
    }

    /// The outer edge of the flat `face`, if it's one whole circle about `axis`, as a
    /// counterbore's floor has it.
    fn floor(&self, face: u32, axis: &Axis) -> Option<Rim> {
        match *self.outer(face) {
            [edge] => self.rim(face, edge, axis),
            _ => None,
        }
    }

    /// Whether `face` is about `axis`, and goes on along `out` past `from`.
    fn leads_on(&self, face: u32, axis: &Axis, out: [f64; 3], from: [f64; 3]) -> bool {
        let about = self.surface(face).and_then(round_about);
        let edges = self.edges(face).iter().filter_map(|&edge| self.edge(edge));
        let mut ends = edges.flat_map(|edge| [edge.start, edge.end, edge.middle]);
        about.is_some_and(|about| one_line(axis, about))
            && ends.any(|end| nm(dot(sub(end, from), out)) > MEETS)
    }

    /// From the hole's wall out along `out`, a unit vector, to the face it leaves its plate by
    /// (section 2.3): on through each face about its axis that's no narrower than where it
    /// starts, and through each flat face its whole edge leads on from.
    fn way(&self, bore: &Bore<'_>, out: [f64; 3], side: Side) -> Result<Way, Fault> {
        let wall = bore.wall;
        let along = |at: [f64; 3]| nm(dot(sub(at, bore.axis.origin), out));
        let uneven = |face| Fault::NotFlat { wall, side, face };
        let closed = |face| Fault::Closed { wall, side, face };
        let (mut passed, mut floors) = (Vec::new(), Vec::new());
        let mut end = self.far_end(wall.face, &bore.axis, out).map_err(uneven)?;
        // Each turn goes farther out, so it ends.
        loop {
            let next = self.past(end.edge, end.face).ok_or(uneven(end.face))?;
            let surface = self.surface(next).ok_or(uneven(next))?;
            let about = round_about(surface).is_some_and(|axis| one_line(&bore.axis, axis));
            if let Surface::Plane { normal, .. } = surface {
                if dot(*normal, out) < 0.0 {
                    return Err(closed(next));
                }
                if self.outer(next).contains(&end.edge) {
                    // The flat face is inside the circle: this wall is a shaft's.
                    return Err(Fault::NotRound(wall));
                }
                let flat = Rim { face: next, ..end };
                // It's a counterbore's floor if its other edge is a circle that leads on out.
                let rim = self.floor(next, &bore.axis);
                let up = rim.and_then(|rim| self.past(rim.edge, next));
                let up = up.filter(|&up| self.leads_on(up, &bore.axis, out, end.center));
                let far = up.map(|up| (up, self.far_end(up, &bore.axis, out)));
                match far {
                    Some((up, Ok(far))) => {
                        floors.push(flat);
                        passed.extend([next, up]);
                        end = far;
                    }
                    other => {
                        // What's round an uneven end, as a spotface on a slope has, is still
                        // the hole's.
                        passed.extend(other.map(|(up, _)| up));
                        return Ok(Way {
                            passed,
                            floors,
                            leaves: flat,
                        });
                    }
                }
            } else {
                match self.far_end(next, &bore.axis, out) {
                    Ok(far)
                        if about
                            && along(far.center) > along(end.center)
                            && nm(far.radius) >= nm(end.radius) =>
                    {
                        passed.push(next);
                        end = far;
                    }
                    Ok(_) if about => return Err(closed(next)),
                    _ if about && narrows(surface, out) => return Err(closed(next)),
                    _ => return Err(uneven(next)),
                }
            }
        }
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

/// A plate, as one screw goes through it.
struct Layer<'r> {
    bore: &'r Bore<'r>,
    /// The hole's way toward the head.
    up: Way,
    /// And toward the nut: none in a tapped plate, whose thread needs no far end.
    down: Option<Way>,
}

impl Layer<'_> {
    /// Every face that's the hole's, and those it opens in: sorted.
    fn own(&self) -> Vec<u32> {
        let ways = std::iter::once(&self.up).chain(&self.down);
        let faces = ways.flat_map(|way| way.passed.iter().copied().chain([way.leaves.face]));
        let own: BTreeSet<u32> = faces.chain([self.bore.wall.face]).collect();
        own.into_iter().collect()
    }

    /// The hole, its plate from `start` to `end`.
    fn hole(&self, start: &Rim, end: &Rim) -> Hole {
        Hole {
            wall: self.bore.wall,
            across: self.bore.across,
            own: self.own(),
            ends: [start.center, end.center],
        }
    }
}

/// What a head or a nut sits on, on `way` out of the plate along `out`.
fn seat(bore: &Bore<'_>, way: &Way, out: [f64; 3]) -> Seat {
    let rim = way.seat();
    let ends = way.floors.iter().skip(1).chain([&way.leaves]);
    let parts = way.floors.iter().zip(ends).map(|(floor, end)| Counterbore {
        // No part is narrower than where it starts, so it's widest where it ends.
        across: length(2.0 * end.radius),
        depth: length(dot(sub(end.center, floor.center), out)),
    });
    let edges = bore.read.edges(rim.face).iter().copied();
    let others = edges.filter(|&edge| edge != rim.edge);
    let ways: Vec<(u32, Option<f64>)> = others
        .map(|edge| (edge, bore.read.way_to(edge, rim.center)))
        .collect();
    let known = ways.iter().filter_map(|(_, way)| *way);
    let curved = ways.iter().filter(|(_, way)| way.is_none());
    Seat {
        wall: bore.wall,
        face: rim.face,
        center: rim.center,
        inner: length(2.0 * rim.radius),
        room: known.reduce(f64::min).map(|way| length(2.0 * way)),
        curved: curved.map(|(edge, _)| *edge).collect(),
        counterbores: parts.collect(),
    }
}

/// `mm` as a length: as far as there is, if it's farther.
pub(super) fn length(mm: f64) -> Length {
    Length::from_nm(nm(mm))
}

impl Read<'_> {
    /// How far the nearest point of `edge` is from `from`, a point of a flat face it bounds: none
    /// if it's neither straight nor a circle's.
    pub(super) fn way_to(&self, edge: u32, from: [f64; 3]) -> Option<f64> {
        let about = self.edge(edge)?;
        let ends = [about.start, about.end].map(|end| norm(sub(end, from)));
        let nearest_end = ends[0].min(ends[1]);
        if about.curve.is_straight() {
            let along = sub(about.end, about.start);
            let far = dot(sub(from, about.start), along) / dot(along, along);
            let beside = far > 0.0 && far < 1.0;
            return Some(if beside {
                point_to_line(from, about.start, along)
            } else {
                nearest_end
            });
        }
        let EdgeCurve::Circle { axis, radius } = &about.curve else {
            return None;
        };
        let off = sub(from, axis.origin);
        let x = normalize(sub(about.start, axis.origin));
        let y = cross(normalize(axis.direction), x);
        // Round the circle from where the edge starts, 0 to a whole turn.
        let turn = |to: [f64; 3]| {
            let turn = libm::atan2(dot(to, y), dot(to, x));
            if turn < 0.0 { turn + TAU } else { turn }
        };
        let (middle, end) = (
            turn(sub(about.middle, axis.origin)),
            turn(sub(about.end, axis.origin)),
        );
        let whole = self.is_closed(edge);
        // From its centre, every point of a circle is as near.
        let at = turn(off);
        let on_it = whole || nm(norm(off)) == 0 || if middle < end { at <= end } else { at >= end };
        Some(if on_it {
            (norm(off) - radius).abs()
        } else {
            nearest_end
        })
    }

    fn is_closed(&self, edge: u32) -> bool {
        let ends = place(edge).and_then(|at| self.body.topology.edge_vertices.get(at));
        ends.is_some_and(|ends| ends.len() == 1)
    }

    /// Whether the flat `face`, square to `about`, lies within `radius` of it, however far
    /// along it is: false where an edge of the face is neither straight nor a circle's.
    fn fits(&self, face: u32, about: &Axis, radius: f64) -> bool {
        let off = |at: [f64; 3]| point_to_line(at, about.origin, about.direction);
        let reach = |&edge: &u32| {
            let edge = self.edge(edge)?;
            match &edge.curve {
                EdgeCurve::Circle { axis, radius } => Some(off(axis.origin) + radius),
                curve if curve.is_straight() => Some(off(edge.start).max(off(edge.end))),
                _ => None,
            }
        };
        let mut reaches = self.outer(face).iter().map(reach);
        reaches.all(|reach| reach.is_some_and(|reach| nm(reach - radius) <= MEETS))
    }
}

/// Where two plates that follow each other meet: the hole's edge in each. They meet by the
/// faces it leaves them by; but where one's face fits inside a counterbore of the other's, on
/// that counterbore's floor, the deepest it fits, as a cap sunk in a recess does. Which it is
/// turns on the fit alone, and never on how near the two are.
fn meet([upper, lower]: [(&Bore<'_>, &Way); 2]) -> [Rim; 2] {
    let on = |(bore, way): (&Bore<'_>, &Way), (other, its): (&Bore<'_>, &Way)| {
        let fits = |floor: &&Rim| {
            let rim = bore.read.floor(floor.face, &bore.axis);
            rim.is_some_and(|rim| other.read.fits(its.leaves.face, &bore.axis, rim.radius))
        };
        *way.floors.iter().find(fits).unwrap_or(&way.leaves)
    };
    [on(upper, lower), on(lower, upper)]
}

/// One screw's way through the walls it lines up with, one of each plate from the head: none
/// for fewer than two.
fn stack(bores: &[&Bore<'_>], tapped: bool) -> Result<Option<Stack>, Fault> {
    let [first, second, ..] = bores else {
        return Ok(None);
    };
    let axis = normalize(first.axis.direction);
    let ahead = nm(dot(sub(second.middle, first.middle), axis));
    let out = if ahead < 0 { axis } else { axis.map(|c| -c) };
    let down = out.map(|c| -c);
    for pair in bores.windows(2) {
        let [before, after] = pair else { continue };
        let walls = [before.wall, after.wall];
        if before.wall.body == after.wall.body {
            return Err(Fault::OneBody(walls));
        }
        if nm(dot(sub(after.middle, before.middle), down)) <= 0 {
            return Err(Fault::OutOfOrder(walls));
        }
    }
    let mut layers = Vec::new();
    for (i, &bore) in bores.iter().enumerate() {
        let way = |out, side| bore.read.way(bore, out, side);
        let holds = tapped && i + 1 == bores.len();
        layers.push(Layer {
            bore,
            up: way(out, Side::Head)?,
            down: if holds {
                None
            } else {
                Some(way(down, Side::Nut)?)
            },
        });
    }
    let (Some(top), Some(bottom)) = (layers.first(), layers.last()) else {
        return Ok(None);
    };
    let head = seat(top.bore, &top.up, out);
    let at = |rim: &Rim| nm(dot(sub(rim.center, head.center), down));
    // Each plate clamped, the start of the next taken as its end, so they add up to the grip.
    let mut plates = Vec::new();
    let mut start = *top.up.seat();
    let mut clamps = |layer: &Layer<'_>, start: &Rim, end: &Rim, to: i64| {
        plates.push(Clamped {
            hole: layer.hole(start, end),
            thickness: Length::from_nm(to - at(start)),
        });
    };
    for pair in layers.windows(2) {
        let [upper, lower] = pair else { continue };
        let Some(way) = &upper.down else { continue };
        let [end, next] = meet([(upper.bore, way), (lower.bore, &lower.up)]);
        let by = at(&next) - at(&end);
        if by.abs() > MEETS {
            return Err(Fault::Apart {
                walls: [upper.bore.wall, lower.bore.wall],
                by: Length::from_nm(by),
            });
        }
        clamps(upper, &start, &end, at(&next));
        start = next;
    }
    let foot = if let Some(way) = &bottom.down {
        clamps(bottom, &start, way.seat(), at(way.seat()));
        Foot::Nut(seat(bottom.bore, way, down))
    } else {
        let (wall, read) = (bottom.bore.wall, bottom.bore.read);
        let end = |way, side| {
            let end = read.far_end(wall.face, &bottom.bore.axis, way);
            end.map_err(|face| Fault::NotFlat { wall, side, face })
        };
        let (from, to) = (end(out, Side::Head)?, end(down, Side::Nut)?);
        let past = |rim: &Rim| Length::from_nm(at(rim) - at(&start));
        Foot::Tapped(Tapped {
            hole: bottom.hole(&start, &to),
            from: past(&from),
            to: past(&to),
            through: read.way(bottom.bore, down, Side::Nut).is_ok(),
            opening: start,
        })
    };
    Ok(Some(Stack {
        out,
        head,
        plates,
        foot,
    }))
}
