//! A bolted joint's holes read (docs/design/bolted-joints.md, section 2): from the walls a
//! screw goes through, each a face of a finished body, which walls take one screw, and along
//! each screw what it clamps: how thick each plate is, where the head and the nut sit, and
//! how much of a tapped plate has thread. Each hole is read first from its wall alone
//! ([`hole`](super::hole)). Whether anything stands in a screw's way isn't judged ([`Stack`]).
//!
//! No document is read and no kernel asked. A body is what its model keeps of it, each
//! element's description and the topology of its last step, so a wall is a face's number,
//! and each [`Fault`] is data, for its reader to name and word. A screw a fault keeps out
//! takes no other's with it, but where a plate has more walls than a joint may have
//! ([`Fault::TooMany`]): then nothing is read.
//!
//! Two axes are parallel, and as far apart, as `center_distance` reads them, so what a joint
//! judges can be measured. Along a screw, each place is rounded to the nanometre once, from
//! the head's seat, and every length after is a difference of whole nanometres: so the plates
//! add up to the grip.

use std::collections::BTreeMap;

use silico_protocol::vec3::{dot, norm, sub};
use silico_protocol::{Axis, MAX_INSTANCES};

use super::hole::{Bodies, Bore, End, Hole, HolePart, MEETS, Rim, Wall, Way, length, nm, one_line};
use crate::document::{Angle, Length};
use crate::lines::{lines_angle, parallel, point_to_line, square_to};

/// The most walls one plate of a joint has, and so the most screws: a pattern's every hole.
pub const MAX_SCREWS: usize = MAX_INSTANCES;

/// One plate's holes, as its joint lists them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A wall for each hole, so a hole listed by two of its walls is a mistake
    /// ([`Fault::Twice`], [`Fault::Farther`]).
    Walls(Vec<Wall>),
    /// Every wall a feature made, each hole taken once, however many pieces its wall is in, by
    /// the first given; and of a tapped hole's lengths in line with each other, whatever is
    /// between them, the first along the screw.
    Feature(Vec<Wall>),
}

impl Entry {
    fn walls(&self) -> &[Wall] {
        match self {
            Entry::Walls(walls) | Entry::Feature(walls) => walls,
        }
    }
}

/// The holes a joint's screws go through.
#[derive(Debug, Clone)]
pub struct Holes<'a> {
    /// Each plate's, two plates at least, from the head to the nut or the tapped plate: a screw
    /// for each hole of the first's.
    pub entries: &'a [Entry],
    /// The screw's thread, across.
    pub diameter: Length,
    /// How wide what sits at the head's end is, at its widest: the head, or its washer where
    /// that's wider. It sits on the deepest floor of its hole whose opening it's no wider than.
    pub head: Length,
    /// The same at the nut's end, the nut across its corners. None where the last plate's holes
    /// are tapped, so each holds its screw on its own axis. Each is as it's drilled, the thread
    /// not modelled in it: one cut by `helix_cut` breaks the wall it's cut in, which is then no
    /// whole wall, or whole only to the thread's start.
    pub nut: Option<Length>,
}

/// One screw's way through its plates. Whether anything stands in a screw's, a head's, or a nut's
/// way isn't judged here: [`Fault::Closed`] is a refusal where the faces show it, and none isn't a
/// pass.
#[derive(Debug, Clone, PartialEq)]
pub struct Stack {
    /// Out of the head, a unit vector.
    pub out: [f64; 3],
    pub head: Seat,
    /// The plates it clamps, from the head.
    pub plates: Vec<Clamped>,
    pub foot: Foot,
}

/// A plate a screw clamps.
#[derive(Debug, Clone, PartialEq)]
pub struct Clamped {
    pub hole: Hole,
    /// Where it starts and ends on the hole's axis, the head's end first.
    pub ends: [[f64; 3]; 2],
    /// From the plate before, or the head's seat, to the plate after, or the nut's.
    pub thickness: Length,
    /// The parts of its hole in that thickness past its wall, going out from it: toward the
    /// head, to where the plate starts, and away from it, to where it ends.
    pub parts: [Vec<HolePart>; 2],
}

/// The flat face a head or a nut sits on.
#[derive(Debug, Clone, PartialEq)]
pub struct Seat {
    pub wall: Wall,
    /// By the first of its pieces.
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
    /// The parts of the hole past it, going out, the seat the first one's floor: none of the
    /// plate's thickness.
    pub parts: Vec<HolePart>,
    /// The floor under it that what sits here was too wide to go on to, the nearest: none on
    /// the deepest floor the hole has, or where it has none.
    pub over: Option<Over>,
}

/// A floor that what sits past it is too wide for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Over {
    /// The floor, by the first of its pieces.
    pub face: u32,
    /// The narrowest the hole is from that floor out, across.
    pub opening: Length,
    /// How far under the seat it is.
    pub below: Length,
}

/// What holds the screw at its far end.
#[derive(Debug, Clone, PartialEq)]
pub enum Foot {
    Nut(Seat),
    Tapped(Box<Tapped>),
}

/// A tapped hole, its lengths from where its plate starts.
#[derive(Debug, Clone, PartialEq)]
pub struct Tapped {
    /// Named by the length its thread starts in, and read from that alone, whichever of the
    /// lengths a cavity joins was listed.
    pub hole: Hole,
    /// Its edge in the face the plate before it sits on, which is where its plate starts.
    pub opening: Rim,
    /// The parts of the hole there past its wall, going out from it.
    pub parts: Vec<HolePart>,
    /// Where its wall starts, past any chamfer, and its edge there.
    pub from: Length,
    pub starts: Rim,
    /// Where its wall ends, if in one whole circle: none where it comes out unevenly.
    pub to: Option<Length>,
    /// The wall's other edges: those of an uneven end, or of what's cut through it. The thread
    /// is whole only as far as the nearest ([`Tapped::whole_to`]).
    pub cuts: Vec<Cut>,
    /// The edges that end its wall: those that close it, if any does, or all that it opens by.
    /// [`Tapped::end`] says how it ends, by these.
    pub far: Vec<Cut>,
    /// Whether they close it.
    pub closed: bool,
}

/// How a tapped hole ends, which is where its wall does: nothing past that is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoleEnd {
    /// It narrows there, past a part of its wall's edge at least, as at a flat bottom or a
    /// drill's point: nothing as wide as the wall goes farther than `at`, the nearest place.
    Closed { at: Length },
    /// It opens into the face `into` at `at`, where that first takes the wall: the very piece,
    /// and of two as near the first by number. How far a screw may go on from there isn't known.
    Open { at: Length, into: u32 },
}

/// An edge that ends a wall, or is cut in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cut {
    pub edge: u32,
    /// The face past it.
    pub past: u32,
}

impl Tapped {
    /// The pairs of edges whose distance apart [`whole_to`](Tapped::whole_to) needs measured:
    /// each arc of where the wall starts, with each of [`cuts`](Tapped::cuts). A distance from
    /// one arc alone may be to a place that another is nearer.
    pub fn asks(&self) -> Vec<[u32; 2]> {
        let arcs = self.starts.edges.iter();
        let pairs = arcs.flat_map(|&arc| self.cuts.iter().map(move |cut| [arc, cut.edge]));
        pairs.collect()
    }

    /// How far the thread is whole all round: to the wall's end, or to the nearest of
    /// [`cuts`](Tapped::cuts) and the face past it, `measured` being the least distance between
    /// each of [`asks`](Tapped::asks) in turn. None if they aren't each measured. It says that
    /// the wall is there, and not that nothing stands clear of it.
    pub fn whole_to(&self, measured: &[f64]) -> Option<(Length, Option<u32>)> {
        let cuts = self.places(measured)?.into_iter();
        let cuts = cuts.map(|(at, cut)| (at, Some(cut.past)));
        self.to.map(|to| (to, None)).into_iter().chain(cuts).min()
    }

    /// How the hole ends, `measured` as [`whole_to`](Tapped::whole_to) has it.
    pub fn end(&self, measured: &[f64]) -> Option<HoleEnd> {
        let mut places = self.places(measured)?;
        places.retain(|(_, cut)| self.far.contains(cut));
        let cut = places.into_iter().map(|(at, cut)| (at, cut.past)).min();
        // Those of a whole circle aren't measured.
        let (at, into) = cut.or_else(|| Some((self.to?, self.far.first()?.past)))?;
        Some(if self.closed {
            HoleEnd::Closed { at }
        } else {
            HoleEnd::Open { at, into }
        })
    }

    /// Where each of [`cuts`](Tapped::cuts) is, by its distance from each arc the wall starts
    /// at. The least from a whole circle about a cylinder to a point of it is a length along it.
    fn places(&self, measured: &[f64]) -> Option<Vec<(Length, Cut)>> {
        let asked = self.starts.edges.len() * self.cuts.len();
        if measured.len() != asked || measured.iter().any(|far| !far.is_finite()) {
            return None;
        }
        let at = |far: f64| Length::from_nm(self.from.nm().saturating_add(nm(far)));
        let cuts = self.cuts.iter().cycle().zip(measured);
        Some(cuts.map(|(&cut, &far)| (at(far), cut)).collect())
    }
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
    /// wall, whole as far as `whole_to`, and the screw's threaded end, for a screw `length`
    /// long, threaded for `thread_length` of it, with a washer of `washer` under its head. None
    /// at a nut.
    pub fn engaged(
        &self,
        whole_to: Length,
        length: Length,
        thread_length: Length,
        washer: Length,
    ) -> Option<Length> {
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
        let to = tip.min(i128::from(whole_to.nm()));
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
    /// A plate, by its place, with more walls than a joint may have screws.
    TooMany { entry: usize, walls: usize },
    /// It's no hole's wall, the inside of a cylinder: another kind of face, or, where it is a
    /// cylinder's, a shaft's outside; or it isn't there.
    NoHole(Wall),
    /// Two names of one wall, in one plate, the first listed first.
    Twice([Wall; 2]),
    /// The second is another length of a tapped wall, in line with the one the first names and
    /// farther from the head, or beside it where a port leaves the two level. A screw is held by
    /// the first alone, whatever is between them.
    Farther([Wall; 2]),
    /// The plate `among` has no hole on a parallel axis near enough for one straight screw
    /// through both: `nearest` is the nearest, and none if none there is parallel.
    NoPartner {
        wall: Wall,
        among: usize,
        nearest: Option<Near>,
    },
    /// Its axis is `angle` off every hole's of the first plate, and `to`'s is the nearest.
    NotParallel { wall: Wall, to: Wall, angle: Angle },
    /// Each lines up with the first, and no straight screw goes through them all.
    NoPlace(Vec<Wall>),
    /// Two holes of one plate that one screw would go through, or two lengths of a tapped wall,
    /// one on either side of the plates it holds.
    Shared([Wall; 2]),
    /// One hole of a clamped plate whose wall is in pieces that neither an edge nor the hole's
    /// own faces join, as a channel's two ears are: so the plate is several layers there.
    Split(Vec<Wall>),
    /// Two plates that follow each other are one body, so nothing is clamped between them.
    OneBody([Wall; 2]),
    /// The second isn't past the first, along the screw from the head.
    OutOfOrder([Wall; 2]),
    /// The second's plate starts `by` past the first's end, or, below 0, before it.
    Apart { walls: [Wall; 2], by: Length },
    /// The hole ends in its plate at that side, or narrows there, at `face`: said where its own
    /// faces show it, and where they don't, nothing is ([`Stack`]).
    Closed { wall: Wall, side: Side, face: u32 },
    /// The hole doesn't open there in a flat face square to it, its edge one whole circle, for
    /// a head or a nut to sit on or another plate to meet: `face` is what's past its edge.
    NotFlat { wall: Wall, side: Side, face: u32 },
    /// The hole has a flat floor there and doesn't open flat past it, as a spotface in a slope
    /// doesn't, `face` being what's past its edge; and what's to sit there doesn't fit on the
    /// floor, whose opening is `floor` across, the widest if it has several. That's the other
    /// plate's face, or a head, a nut, or a washer, and it `reaches` this far from the hole's
    /// axis: none said where an edge of the face is neither straight nor a circle's, and then
    /// it's taken not to fit.
    TooWide {
        wall: Wall,
        side: Side,
        face: u32,
        floor: Length,
        reaches: Option<Length>,
    },
    /// Two plates would meet there past a counterbore or a relief, `across` wide, that isn't
    /// whole: it comes out through its plate's side, or over an edge of it, and `face` is what's
    /// left of its wall. Where it comes out is `through`, the nearest face past the edges it
    /// runs into, and how far off that edge is, or would be if it went on across it: none where
    /// that's neither straight nor a circle's, or is no nearer than the wall is, as where it
    /// runs on into another as deep.
    Broken {
        wall: Wall,
        side: Side,
        face: u32,
        across: Length,
        through: Option<(u32, Length)>,
    },
}

/// The nearest hole to one with no partner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Near {
    pub wall: Wall,
    pub apart: Length,
    /// How far apart the two's clearances let their axes be.
    pub allowed: Length,
}

/// A joint's holes, read a screw at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    /// The stack at each of the first plate's walls, in their order: none for a screw that one
    /// of `faults` keeps out, nor at a wall of a hole that has its stack at another.
    pub stacks: Vec<Option<Stack>>,
    /// All that's found at once, though of one screw's way through its plates, the first. What
    /// a hole lacks in a plate that lists a wall of no hole isn't said: it's likely that one.
    pub faults: Vec<Fault>,
    /// Of each plate, the walls that line up with one in every other, in the order of the
    /// first's: what a joint could name.
    pub paired: Vec<Vec<Wall>>,
}

/// The stack of each screw through `holes`: none, and no fault, for fewer than two plates,
/// which are no joint.
pub fn stacks(bodies: &Bodies<'_>, holes: &Holes<'_>) -> Reading {
    let walls: &[Wall] = holes.entries.first().map_or(&[], Entry::walls);
    let mut reading = Reading {
        stacks: vec![None; walls.len()],
        faults: Vec::new(),
        paired: vec![Vec::new(); holes.entries.len()],
    };
    let faults = &mut reading.faults;
    if holes.entries.len() < 2 {
        return reading;
    }
    for (entry, listed) in holes.entries.iter().enumerate() {
        if listed.walls().len() > MAX_SCREWS {
            let walls = listed.walls().len();
            faults.push(Fault::TooMany { entry, walls });
        }
    }
    if !faults.is_empty() {
        return reading;
    }
    let last = holes.entries.len() - 1;
    let plates = holes.entries.iter().enumerate().map(|(entry, listed)| {
        let mut plate = Plate {
            entry,
            bores: Vec::new(),
            whole: true,
            tapped: holes.nut.is_none() && entry == last,
            by_feature: matches!(listed, Entry::Feature(_)),
        };
        for &wall in listed.walls() {
            if let Some(first) = plate.bores.iter().find(|bore| bore.is(wall)) {
                if !plate.by_feature {
                    faults.push(Fault::Twice([first.hole.wall, wall]));
                }
            } else if let Some(bore) = bodies.bore(wall) {
                plate.bores.push(bore);
            } else {
                faults.push(Fault::NoHole(wall));
                plate.whole = false;
            }
        }
        plate
    });
    let plates: Vec<Plate<'_>> = plates.collect();
    let mut found: BTreeMap<Wall, Stack> = BTreeMap::new();
    for bores in lined_up(&plates, holes.diameter, faults) {
        for (paired, bore) in reading.paired.iter_mut().zip(&bores) {
            paired.push(bore.hole.wall);
        }
        match stack(&bores, holes) {
            Ok(stack) => found.extend(stack.map(|stack| (stack.head.wall, stack))),
            Err(fault) => faults.push(fault),
        }
    }
    reading.stacks = walls.iter().map(|wall| found.remove(wall)).collect();
    reading
}

/// One plate's holes, each read.
struct Plate<'r> {
    /// Its place among the joint's.
    entry: usize,
    bores: Vec<Bore<'r>>,
    /// Whether every wall it lists is a hole's.
    whole: bool,
    tapped: bool,
    by_feature: bool,
}

impl Plate<'_> {
    /// Twice how far off its own axis a hole of it lets a straight screw of `diameter` be: a
    /// tapped one, or one that's too small, not at all.
    fn loose(&self, bore: &Bore<'_>, diameter: Length) -> i64 {
        if self.tapped {
            0
        } else {
            bore.hole.across.nm().saturating_sub(diameter.nm()).max(0)
        }
    }
}

/// A screw, and the holes that take it.
struct Screw<'b, 'r> {
    /// The first plate's, and then one of each plate after it, as they're paired.
    bores: Vec<&'b Bore<'r>>,
    /// The first plate's, whatever comes of the rest.
    first: &'b Bore<'r>,
    kept_out: bool,
}

/// How far `bore`'s axis is from `screw`'s, parallel to it, as `center_distance` reads it.
fn apart(screw: &Bore<'_>, bore: &Bore<'_>) -> i64 {
    nm(point_to_line(
        bore.axis.origin,
        screw.axis.origin,
        screw.axis.direction,
    ))
}

/// The one hole of `plate` among those `at` one screw, which starts at `first`; or what they
/// are, being more than one. None for none.
fn one_hole<'b, 'r>(
    plate: &Plate<'_>,
    first: &Bore<'_>,
    at: &[&'b Bore<'r>],
) -> Result<Option<&'b Bore<'r>>, Fault> {
    let (one, rest) = match at {
        [] => return Ok(None),
        [one] => return Ok(Some(*one)),
        [one, rest @ ..] => (*one, rest),
    };
    let piece = |other: &&&Bore<'_>| {
        one_line(&one.axis, &other.axis) && other.hole.across == one.hole.across
    };
    if let Some(other) = rest.iter().find(|other| !piece(other)) {
        return Err(Fault::Shared([one.hole.wall, other.hole.wall]));
    }
    if !plate.tapped {
        return Err(Fault::Split(at.iter().map(|bore| bore.hole.wall).collect()));
    }
    // Lengths of one tapped wall: the screw is held by the one it comes to first, and which way
    // that is can't be told with some on either side of the plates.
    let along = first.axis.direction;
    let is_ahead = |bore: &Bore<'_>| dot(sub(bore.middle, first.middle), along) > 0.0;
    let ahead = is_ahead(one);
    if let Some(other) = rest.iter().find(|other| is_ahead(other) != ahead) {
        let mut both = [one.hole.wall, other.hole.wall];
        both.sort_unstable();
        return Err(Fault::Shared(both));
    }
    let down = along.map(|c| if ahead { c } else { -c });
    // By where each starts, and then by number.
    let mut along = at.to_vec();
    along.sort_by_key(|bore| {
        let face = bore.hole.wall.face;
        (nm(bore.read.starts(face, &one.axis, down)), face)
    });
    match along[..] {
        [near, other, ..] if !plate.by_feature => {
            Err(Fault::Farther([near.hole.wall, other.hole.wall]))
        }
        _ => Ok(along.first().copied()),
    }
}

/// Which holes take one screw: for each of the first plate's, one of each plate's
/// (section 2.2), but the screws a fault keeps out, and what does.
fn lined_up<'b, 'r>(
    plates: &'b [Plate<'r>],
    diameter: Length,
    faults: &mut Vec<Fault>,
) -> Vec<Vec<&'b Bore<'r>>> {
    let Some((head, others)) = plates.split_first() else {
        return Vec::new();
    };
    // The first plate's walls on one axis are one screw's.
    let mut screws: Vec<Screw<'b, 'r>> = Vec::new();
    for (place, first) in head.bores.iter().enumerate() {
        let on_it = |other: &Bore<'_>| one_line(&first.axis, &other.axis);
        if screws.iter().any(|screw| on_it(screw.first)) {
            continue;
        }
        let same: Vec<&Bore<'_>> = head.bores.iter().skip(place).filter(|b| on_it(b)).collect();
        let fault = one_hole(head, first, &same).err();
        screws.push(Screw {
            bores: vec![first],
            first,
            kept_out: fault.is_some(),
        });
        faults.extend(fault);
    }
    for plate in others {
        pair(head, plate, diameter, &mut screws, faults);
    }
    // Each screw's holes, where every plate has one and one place is in them all.
    let mut whole = Vec::new();
    for screw in screws.into_iter().filter(|screw| !screw.kept_out) {
        let clearances = plates.iter().zip(&screw.bores);
        let clearances: Vec<(&Bore<'_>, i64)> = clearances
            .map(|(plate, bore)| (*bore, plate.loose(bore, diameter)))
            .collect();
        if one_place(&clearances) {
            whole.push(screw.bores);
        } else {
            let walls = screw.bores.iter().map(|bore| bore.hole.wall);
            faults.push(Fault::NoPlace(walls.collect()));
        }
    }
    whole
}

/// Gives each of `screws` its hole of `plate`: the hole's nearest screw of those that go
/// through it. A screw that gets none, or more than one, is out.
fn pair<'b, 'r>(
    head: &Plate<'_>,
    plate: &'b Plate<'r>,
    diameter: Length,
    screws: &mut [Screw<'b, 'r>],
    faults: &mut Vec<Fault>,
) {
    let allowed = |first: &Bore<'_>, bore: &Bore<'_>| {
        let both = head.loose(first, diameter);
        both.saturating_add(plate.loose(bore, diameter))
    };
    // Whether they're too far apart for one screw, and how far.
    let off = |first: &Bore<'_>, bore: &Bore<'_>| {
        let apart = apart(first, bore);
        (2 * apart > allowed(first, bore), apart)
    };
    let near = |first: &Bore<'_>, bore: &Bore<'_>, wall: Wall| Near {
        wall,
        apart: Length::from_nm(apart(first, bore)),
        allowed: Length::from_nm(allowed(first, bore) / 2),
    };
    let mut at: Vec<Vec<&'b Bore<'r>>> = vec![Vec::new(); screws.len()];
    // The screws a hole near them was too far from, said once and not from both sides.
    let mut said = vec![false; screws.len()];
    for bore in &plate.bores {
        let beside = screws
            .iter()
            .enumerate()
            .filter(|(_, screw)| parallel(screw.first.axis.direction, bore.axis.direction));
        // One it's near enough to, before one it isn't, and then the nearest.
        let best = beside
            .map(|(place, screw)| (off(screw.first, bore), place))
            .min();
        let lacks = |nearest: Option<Near>| Fault::NoPartner {
            wall: bore.hole.wall,
            among: 0,
            nearest,
        };
        let (place, fault) = match best {
            Some(((false, _), place)) => {
                at[place].push(bore);
                continue;
            }
            Some(((true, _), place)) => {
                let first = screws[place].first;
                (Some(place), lacks(Some(near(first, bore, first.hole.wall))))
            }
            None => match tilted(bore, screws) {
                Some((place, fault)) => (Some(place), fault),
                None => (None, lacks(None)),
            },
        };
        if head.whole {
            faults.push(fault);
            if let Some(place) = place {
                said[place] = true;
            }
        }
    }
    for place in 0..screws.len() {
        let first = screws[place].first;
        match one_hole(plate, first, &at[place]) {
            Ok(Some(bore)) => {
                screws[place].bores.push(bore);
                continue;
            }
            Ok(None) => screws[place].kept_out = true,
            Err(fault) => {
                faults.push(fault);
                screws[place].kept_out = true;
                continue;
            }
        }
        if said[place] {
            continue;
        }
        let beside = plate.bores.iter();
        let beside = beside.filter(|bore| parallel(bore.axis.direction, first.axis.direction));
        let best = beside.min_by_key(|bore| off(first, bore));
        // The screw that has it, where this one would go through it too.
        let has = best.filter(|bore| !off(first, bore).0).and_then(|best| {
            let its = |holes: &Vec<&Bore<'_>>| holes.iter().any(|b| b.hole.wall == best.hole.wall);
            at.iter().position(its)
        });
        if let Some(other) = has {
            let both = [other.min(place), other.max(place)];
            let shared = Fault::Shared(both.map(|place| screws[place].first.hole.wall));
            if !faults.contains(&shared) {
                faults.push(shared);
            }
            screws[other].kept_out = true;
        } else if plate.whole {
            faults.push(Fault::NoPartner {
                wall: first.hole.wall,
                among: plate.entry,
                nearest: best.map(|bore| near(first, bore, bore.hole.wall)),
            });
        }
    }
}

/// How far off parallel `bore` is to every one of `screws`, and the place of the one it's
/// least off: of those as little, the nearest to its middle. None if there are none.
fn tilted(bore: &Bore<'_>, screws: &[Screw<'_, '_>]) -> Option<(usize, Fault)> {
    let off = |(place, screw): (usize, &Screw<'_, '_>)| {
        let Axis { origin, direction } = screw.first.axis;
        let angle = lines_angle(direction, bore.axis.direction)?;
        let gap = point_to_line(bore.middle, origin, direction);
        Some((angle, nm(gap), place, screw.first.hole.wall))
    };
    let (angle, _, place, to) = screws
        .iter()
        .enumerate()
        .filter_map(off)
        .min_by_key(|(angle, gap, ..)| (angle.ndeg(), *gap))?;
    let wall = bore.hole.wall;
    Some((place, Fault::NotParallel { wall, to, angle }))
}

/// Whether one straight screw goes through every hole, each with twice how far off its axis
/// it lets the screw be: whether discs that wide about their axes have a place in common, to
/// the nanometre. If they have, one of these is in them all: the middle of one of them, or
/// where two of their edges cross.
fn one_place(holes: &[(&Bore<'_>, i64)]) -> bool {
    let Some((first, _)) = holes.first() else {
        return true;
    };
    let [x, y] = square_to(first.axis.direction);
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

/// Where two circles cross, or touch, though rounding leaves them a hair apart: whichever they
/// give, it's judged after, to the nanometre, by each circle (a sketch edit's crossing, in
/// `sketch_edit::trim`, has tolerances of its own).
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

/// Of `edges` of the flat face `rim` is in, a hole's edge there, the nearest of those that are
/// straight or a circle's, the first by number of those as near to the nanometre, and how far
/// it is; and those that are neither.
fn nearest(bore: &Bore<'_>, rim: &Rim, edges: &[u32]) -> (Option<(u32, f64)>, Vec<u32>) {
    let (mut known, mut curved) = (Vec::new(), Vec::new());
    for &edge in edges.iter().filter(|edge| !rim.edges.contains(edge)) {
        match bore.read.span(edge, rim.center) {
            Some(span) => known.push((edge, span.near)),
            None => curved.push(edge),
        }
    }
    let nearest = known
        .into_iter()
        .min_by_key(|(edge, near)| (nm(*near), *edge));
    (nearest, curved)
}

/// What a head, a nut, or a washer `across` wide sits on at `side` of `bore`, `way` being its
/// way out there: the hole's edge in it, and the floor it was too wide for.
fn rest<'w>(
    bore: &Bore<'_>,
    way: &'w Way,
    side: Side,
    across: Length,
) -> Result<(&'w Rim, Option<Over>), Fault> {
    let (rim, over) = way.rest(|opening| length(2.0 * opening) >= across);
    let Some(rim) = rim else {
        return Err(match over {
            // Half of a whole number of nanometres, and no less.
            Some((_, floor)) => {
                too_wide(bore, way, side, floor, Some(across.nm() - across.nm() / 2))
            }
            None => not_flat(bore, way, side),
        });
    };
    let over = over.map(|(floor, opening)| Over {
        face: floor.face,
        opening: length(2.0 * opening),
        below: length(norm(sub(rim.center, floor.center))),
    });
    Ok((rim, over))
}

/// The seat of what rests on `rim`, the hole's edge there, over the floor `over`.
fn seat(bore: &Bore<'_>, rim: &Rim, over: Option<Over>, parts: Vec<HolePart>) -> Seat {
    let (nearest, curved) = nearest(bore, rim, bore.read.edges(rim.face));
    Seat {
        wall: bore.hole.wall,
        face: rim.face,
        center: rim.center,
        inner: length(2.0 * rim.radius),
        room: nearest.map(|(_, near)| length(2.0 * near)),
        curved,
        parts,
        over,
    }
}

/// The face past `bore`'s edge where it ends, on `way`.
fn past_end(bore: &Bore<'_>, way: &Way) -> u32 {
    match &way.end {
        End::Uneven(past) => bore.read.named(past, bore.hole.wall.face, &bore.axis),
        End::Flat(rim) => rim.face,
        End::Closed(closed) => closed.face,
    }
}

/// That `bore` doesn't open, on `way`, as a head, a nut, or a plate needs.
fn not_flat(bore: &Bore<'_>, way: &Way, side: Side) -> Fault {
    let (wall, face) = (bore.hole.wall, past_end(bore, way));
    Fault::NotFlat { wall, side, face }
}

/// That it doesn't, and what's to sit there, which `reaches` so many nanometres from the axis,
/// doesn't fit on its widest floor, whose opening's radius is `floor`.
fn too_wide(bore: &Bore<'_>, way: &Way, side: Side, floor: f64, reaches: Option<i64>) -> Fault {
    Fault::TooWide {
        wall: bore.hole.wall,
        side,
        face: past_end(bore, way),
        floor: length(2.0 * floor),
        reaches: reaches.map(Length::from_nm),
    }
}

/// That `bore`'s counterbore or relief isn't whole at `rim`, its edge in a flat face there:
/// `left` is what's left of its wall, and its radius.
fn broken(bore: &Bore<'_>, rim: &Rim, (left, radius): (u32, f64), side: Side) -> Fault {
    // Only what it runs into there, and nothing else that's cut in the face.
    let arcs = bore.read.edges(rim.face).iter().copied();
    let mut arcs = arcs.filter(|&edge| bore.read.past(edge, rim.face) == Some(left));
    let about = arcs.next().map(|arc| bore.read.loop_of(arc, rim.face));
    let nearest = nearest(bore, rim, &about.unwrap_or_default()).0;
    broken_by(bore, rim, (left, radius), side, nearest)
}

/// The same where it's `torn` over an edge of the flat face it comes out in, as its plate's
/// chamfer is: what goes on there from either end of its own edge, `rim`, and how far off that
/// would be if it went on across it too.
fn torn(bore: &Bore<'_>, (rim, left): &(Rim, u32), side: Side) -> Fault {
    let edges = bore.read.beside(&rim.edges, rim.face).into_iter();
    let edges = edges.filter_map(|edge| Some((edge, bore.read.whole_off(edge, rim.center)?)));
    let nearest = edges.min_by_key(|(edge, near)| (nm(*near), *edge));
    broken_by(bore, rim, (*left, rim.radius), side, nearest)
}

/// The same, by the edge of the flat face `rim` is in that it runs into, and how far off that
/// is, where that's nearer than what's left of its wall.
fn broken_by(
    bore: &Bore<'_>,
    rim: &Rim,
    (left, radius): (u32, f64),
    side: Side,
    nearest: Option<(u32, f64)>,
) -> Fault {
    let nearest = nearest.filter(|(_, near)| nm(*near) < nm(radius));
    let past = |edge| bore.read.piece_past(edge, rim.face);
    Fault::Broken {
        wall: bore.hole.wall,
        side,
        face: left,
        across: length(2.0 * radius),
        through: nearest.and_then(|(edge, near)| Some((past(edge)?, length(near)))),
    }
}

/// Where two plates that follow each other meet: the hole's edge in each. They meet by the
/// faces it leaves them by; but where one's face fits inside a counterbore of the other's, on
/// that counterbore's floor, the deepest it fits, as a cap sunk in a recess does. Which it is
/// turns on the fit alone, and never on how near the two are.
fn meet<'w>(
    upper: (&Bore<'_>, &'w Way),
    lower: (&Bore<'_>, &'w Way),
    down: [f64; 3],
) -> Result<[&'w Rim; 2], Fault> {
    let on = |(bore, way): (&Bore<'_>, &'w Way), (other, its): (&Bore<'_>, &'w Way), side| {
        // The other plate's face, where it's one that could lie on a floor.
        let reaches = match &its.end {
            End::Flat(leaves) if way.floors().next().is_some() => {
                Some(other.read.farthest(leaves.face, &bore.axis))
            }
            _ => None,
        };
        let far = reaches.flatten();
        let fits = |opening: f64| far.is_some_and(|far| nm(far - opening) <= MEETS);
        let toward = if side == Side::Nut {
            down
        } else {
            down.map(|c| -c)
        };
        match (way.rest(fits), reaches) {
            ((Some(rim), _), _) => Ok(rim),
            ((None, Some((_, floor))), Some(far)) => {
                Err(match bore.read.torn(way, &bore.axis, toward) {
                    Some(left) => torn(bore, &left, side),
                    None => too_wide(bore, way, side, floor, far.map(nm)),
                })
            }
            _ => Err(not_flat(bore, way, side)),
        }
    };
    Ok([on(upper, lower, Side::Nut)?, on(lower, upper, Side::Head)?])
}

/// What holds a screw in the tapped hole `bore`, whose plate starts at `start`, `out` being the
/// way to the head, and `at` how far from the head's seat a place is.
fn thread(
    bore: &Bore<'_>,
    start: &Rim,
    out: [f64; 3],
    at: impl Fn([f64; 3]) -> i64 + Copy,
) -> Result<Tapped, Fault> {
    let from = |place: [f64; 3]| Length::from_nm(at(place) - at(start.center));
    let (read, wall) = (bore.read, bore.hole.wall.face);
    let down = out.map(|c| -c);
    let (up, way) = (bore.way(out), bore.way(down));
    let starts = up.rim.clone();
    let starts = starts.ok_or_else(|| not_flat(bore, up, Side::Head))?;
    let ends = way.rim.as_ref();
    let is_end = |edge: &u32| {
        starts.edges.contains(edge) || ends.is_some_and(|rim| rim.edges.contains(edge))
    };
    let cut = |&edge: &u32| Cut {
        edge,
        past: read.piece_past(edge, wall).unwrap_or(wall),
    };
    let cuts = read.edges(wall).iter().filter(|edge| !is_end(edge));
    let (far, closed) = bore.wall_end(down);
    let [parts, _] = up.parts(start, at);
    Ok(Tapped {
        hole: bore.hole.clone(),
        opening: start.clone(),
        parts,
        from: from(starts.center),
        to: ends.map(|rim| from(rim.center)),
        cuts: cuts.map(cut).collect(),
        far: far.iter().map(cut).collect(),
        closed,
        starts,
    })
}

/// One screw's way through the walls it lines up with, one of each plate from the head: none
/// for fewer than two.
fn stack(bores: &[&Bore<'_>], holes: &Holes<'_>) -> Result<Option<Stack>, Fault> {
    let ([first, second, ..], Some((&bottom, clamped))) = (bores, bores.split_last()) else {
        return Ok(None);
    };
    let axis = first.axis.direction;
    let ahead = nm(dot(sub(second.middle, first.middle), axis));
    let out = if ahead < 0 { axis } else { axis.map(|c| -c) };
    let down = out.map(|c| -c);
    for pair in bores.windows(2) {
        let [before, after] = pair else { continue };
        let walls = [before.hole.wall, after.hole.wall];
        if before.hole.wall.body == after.hole.wall.body {
            return Err(Fault::OneBody(walls));
        }
        if nm(dot(sub(after.middle, before.middle), down)) <= 0 {
            return Err(Fault::OutOfOrder(walls));
        }
    }
    let through = |bore: &Bore<'_>, side: Side| {
        let toward = if side == Side::Head { out } else { down };
        match &bore.way(toward).end {
            End::Closed(closed) => Err(Fault::Closed {
                wall: bore.hole.wall,
                side,
                face: closed.face,
            }),
            _ => Ok(()),
        }
    };
    for bore in clamped {
        through(bore, Side::Head)?;
        through(bore, Side::Nut)?;
    }
    through(bottom, Side::Head)?;
    if holes.nut.is_some() {
        through(bottom, Side::Nut)?;
    }
    let way = first.way(out);
    let (seated, over) = rest(first, way, Side::Head, holes.head)?;
    let on = seated.center;
    let at = move |place: [f64; 3]| nm(dot(sub(place, on), down));
    let [mut above, past] = way.parts(seated, at);
    let head = seat(first, seated, over, past);
    // Each plate clamped, the start of the next taken as its end, so they add up to the grip.
    let mut plates: Vec<Clamped> = Vec::new();
    let mut start = seated;
    for pair in bores.windows(2) {
        let [upper, lower] = pair else { continue };
        let (way, its) = (upper.way(down), lower.way(out));
        let [end, next] = meet((upper, way), (lower, its), down)?;
        let by = at(next.center) - at(end.center);
        if by.abs() > MEETS {
            // A counterbore that breaks out through its plate's side has left it by its floor.
            let counterbore = |bore: &Bore<'_>, rim: &Rim, toward, to: &Rim, side| {
                let left = bore.read.broken(rim, &bore.axis, toward, to.center)?;
                Some(broken(bore, rim, left, side))
            };
            let fault = counterbore(upper, end, down, next, Side::Nut);
            let fault = fault.or_else(|| counterbore(lower, next, out, end, Side::Head));
            return Err(fault.unwrap_or(Fault::Apart {
                walls: [upper.hole.wall, lower.hole.wall],
                by: Length::from_nm(by),
            }));
        }
        let [below, _] = way.parts(end, at);
        plates.push(Clamped {
            hole: upper.hole.clone(),
            ends: [start.center, end.center],
            thickness: Length::from_nm(at(next.center) - at(start.center)),
            parts: [above, below],
        });
        [above, _] = its.parts(next, at);
        start = next;
    }
    let foot = if let Some(across) = holes.nut {
        let way = bottom.way(down);
        let (seated, over) = rest(bottom, way, Side::Nut, across)?;
        let [below, past] = way.parts(seated, at);
        let nut = seat(bottom, seated, over, past);
        plates.push(Clamped {
            hole: bottom.hole.clone(),
            ends: [start.center, nut.center],
            thickness: Length::from_nm(at(nut.center) - at(start.center)),
            parts: [above, below],
        });
        Foot::Nut(nut)
    } else {
        // Its thread starts in the length nearest the head, whichever of them the joint names.
        let nearest = bottom.last_length(out);
        let bore = nearest.as_ref().unwrap_or(bottom);
        Foot::Tapped(Box::new(thread(bore, start, out, at)?))
    };
    Ok(Some(Stack {
        out,
        head,
        plates,
        foot,
    }))
}
