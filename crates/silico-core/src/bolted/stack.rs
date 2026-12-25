//! A bolted joint's holes read (docs/design/bolted-joints.md, section 2): from the walls a
//! screw goes through, each a face of a finished body, which walls take one screw, and along
//! each screw what it clamps: how thick each plate is, where the head and the nut sit, and
//! how much of a tapped plate has thread. Each hole is read first from its wall alone
//! ([`hole`](super::hole)).
//!
//! No document is read and no kernel asked. A body is what its model keeps of it, each
//! element's description and the topology of its last step, so a wall is a face's number,
//! and each [`Fault`] is data, for its reader to name and word. A screw a fault keeps out
//! takes no other's with it.
//!
//! Two axes are parallel, and as far apart, as `center_distance` reads them, so what a joint
//! judges can be measured. Along a screw, each place is rounded to the nanometre once, from
//! the head's seat, and every length after is a difference of whole nanometres: so the plates
//! add up to the grip.

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::MAX_INSTANCES;
use silico_protocol::vec3::{cross, dot, normalize, sub};

use super::hole::{Bodies, Bore, End, Hole, MEETS, Rim, Wall, Way, Wider, length, nm, one_line};
use crate::document::{Angle, AxisToken, Length};
use crate::lines::{lines_angle, parallel, point_to_line};

/// The most walls one plate of a joint has, and so the most screws: a pattern's every hole.
pub const MAX_SCREWS: usize = MAX_INSTANCES;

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

/// A plate a screw clamps.
#[derive(Debug, Clone, PartialEq)]
pub struct Clamped {
    pub hole: Hole,
    /// Where it starts and ends on the hole's axis, the head's end first.
    pub ends: [[f64; 3]; 2],
    /// From the plate before, or the head's seat, to the plate after, or the nut's.
    pub thickness: Length,
    /// The wider parts of its hole where it meets the plate before, going out toward it, and
    /// where it meets the one after: none at a seat, which has its own.
    pub wider: [Vec<Wider>; 2],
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
    /// The wider parts of the hole past it, going out, the seat the first one's floor.
    pub wider: Vec<Wider>,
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
    pub hole: Hole,
    /// Its edge in the face the plate before it sits on, which is where its plate starts.
    pub opening: Rim,
    /// The wider parts of the hole there, going out.
    pub wider: Vec<Wider>,
    /// Where its wall starts, past any chamfer, and its edge there.
    pub from: Length,
    pub starts: Rim,
    /// Where its wall ends, if in one whole circle: none where it comes out unevenly.
    pub to: Option<Length>,
    /// Whether the hole goes on out of its plate, so a longer screw comes through.
    pub through: bool,
    /// The wall's other edges, each with the face past it: those of an uneven end, or of what's
    /// cut through it. The thread is whole only as far as the nearest ([`Tapped::whole_to`]).
    pub cuts: Vec<(u32, u32)>,
}

impl Tapped {
    /// How far the thread is whole all round: to the wall's end, or to the nearest of
    /// [`cuts`](Tapped::cuts) and the face past it, `measured` being the least distance from
    /// the wall's edge where it [`starts`](Tapped::starts) to each of them in turn, which is a
    /// length along the wall, both being on its cylinder. None if they aren't each measured.
    pub fn whole_to(&self, measured: &[f64]) -> Option<(Length, Option<u32>)> {
        if measured.len() != self.cuts.len() || measured.iter().any(|far| !far.is_finite()) {
            return None;
        }
        let from = self.from.nm();
        let cuts = self.cuts.iter().zip(measured);
        let cuts = cuts.map(|(&(_, past), &far)| (from.saturating_add(nm(far)), Some(past)));
        let end = self.to.map(|to| (to.nm(), None));
        let (to, past) = end.into_iter().chain(cuts).min()?;
        Some((Length::from_nm(to), past))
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
    /// Two names of one wall, in one plate.
    Twice([Wall; 2]),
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
    /// Two holes of one plate that one screw would go through.
    Shared([Wall; 2]),
    /// One hole of a plate whose wall is in pieces no edge joins, as a channel's two ears are:
    /// so the plate is several layers there.
    Split(Vec<Wall>),
    /// Two plates that follow each other are one body, so nothing is clamped between them.
    OneBody([Wall; 2]),
    /// The second isn't past the first, along the screw from the head.
    OutOfOrder([Wall; 2]),
    /// The second's plate starts `by` past the first's end, or, below 0, before it.
    Apart { walls: [Wall; 2], by: Length },
    /// The hole ends in its plate at that side, or narrows there, at `face`.
    Closed { wall: Wall, side: Side, face: u32 },
    /// The hole doesn't open there in a flat face square to it, its edge one whole circle, for
    /// a head or a nut to sit on or another plate to meet: `face` is what's past its edge.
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

/// A joint's holes, read a screw at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reading {
    /// The stack at each of the first plate's walls, in their order: none for a screw that one
    /// of `faults` keeps out.
    pub stacks: Vec<Option<Stack>>,
    /// All that's found at once, though of one screw's way through its plates, the first.
    pub faults: Vec<Fault>,
    /// Of each plate, the walls that line up with one in every other, in the order of the
    /// first's: what a joint could name.
    pub paired: Vec<Vec<Wall>>,
}

/// The stack of each screw through `holes`: none, and no fault, for fewer than two plates,
/// which are no joint.
pub fn stacks(bodies: &Bodies<'_>, holes: &Holes<'_>) -> Reading {
    let walls: &[Wall] = holes.entries.first().map_or(&[], Vec::as_slice);
    let mut reading = Reading {
        stacks: vec![None; walls.len()],
        faults: Vec::new(),
        paired: vec![Vec::new(); holes.entries.len()],
    };
    let faults = &mut reading.faults;
    if holes.entries.len() < 2 {
        return reading;
    }
    for (entry, walls) in holes.entries.iter().enumerate() {
        if walls.len() > MAX_SCREWS {
            let walls = walls.len();
            faults.push(Fault::TooMany { entry, walls });
        }
    }
    if !faults.is_empty() {
        return reading;
    }
    let mut entries: Vec<Vec<Bore<'_>>> = Vec::new();
    let mut readable = true;
    for walls in holes.entries {
        let mut bores: Vec<Bore<'_>> = Vec::new();
        for &wall in walls {
            if let Some(first) = bores.iter().find(|bore| bore.is(wall)) {
                faults.push(Fault::Twice([first.hole.wall, wall]));
            } else if let Some(bore) = bodies.bore(wall) {
                bores.push(bore);
            } else {
                faults.push(Fault::NoHole(wall));
                readable = false;
            }
        }
        entries.push(bores);
    }
    // With a wall that's no hole's, what the rest lack is that one.
    if !readable {
        return reading;
    }
    let mut found: BTreeMap<Wall, Stack> = BTreeMap::new();
    for bores in lined_up(&entries, holes.diameter, holes.tapped, faults) {
        for (paired, bore) in reading.paired.iter_mut().zip(&bores) {
            paired.push(bore.hole.wall);
        }
        match stack(&bores, holes.tapped) {
            Ok(stack) => found.extend(stack.map(|stack| (stack.head.wall, stack))),
            Err(fault) => faults.push(fault),
        }
    }
    reading.stacks = walls.iter().map(|wall| found.remove(wall)).collect();
    reading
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
/// (section 2.2), but the screws a fault keeps out, and what does.
fn lined_up<'b, 'r>(
    entries: &'b [Vec<Bore<'r>>],
    diameter: Length,
    tapped: bool,
    faults: &mut Vec<Fault>,
) -> Vec<Vec<&'b Bore<'r>>> {
    let Some((screws, others)) = entries.split_first() else {
        return Vec::new();
    };
    // Twice how far off its own axis a hole lets a straight screw be: a tapped one, or one
    // that's too small, not at all.
    let loose = |entry: usize, bore: &Bore<'_>| {
        if tapped && entry + 1 == entries.len() {
            0
        } else {
            bore.hole.across.nm().saturating_sub(diameter.nm()).max(0)
        }
    };
    // The walls of `at`'s that no edge joins, or two holes there, where there's more than one.
    let crowded = |at: &[&Bore<'_>]| -> Option<Fault> {
        let (first, rest) = at.split_first()?;
        let piece = |other: &&&Bore<'_>| {
            one_line(&first.axis, &other.axis) && other.hole.across == first.hole.across
        };
        let walls = at.iter().map(|bore| bore.hole.wall);
        match rest.iter().find(|other| !piece(other)) {
            Some(other) => Some(Fault::Shared([first.hole.wall, other.hole.wall])),
            None if rest.is_empty() => None,
            None => Some(Fault::Split(walls.collect())),
        }
    };
    // Which screw each of the first plate's walls is, by its place: those on one axis are one.
    let mut out = vec![false; screws.len()];
    let mut one_screw: Vec<usize> = Vec::new();
    for (place, screw) in screws.iter().enumerate() {
        let on_it = |other: &Bore<'_>| one_line(&screw.axis, &other.axis);
        if one_screw.iter().any(|&other| on_it(&screws[other])) {
            continue;
        }
        one_screw.push(place);
        let same: Vec<&Bore<'_>> = screws[place..]
            .iter()
            .filter(|other| on_it(other))
            .collect();
        if let Some(fault) = crowded(&same) {
            faults.push(fault);
            out[place] = true;
        }
    }
    let mut taken: Vec<Vec<Option<&'b Bore<'r>>>> = Vec::new();
    for (entry, bores) in (1..).zip(others) {
        let allowed =
            |screw: &Bore<'_>, bore: &Bore<'_>| loose(0, screw).saturating_add(loose(entry, bore));
        // Whether they're too far apart for one screw, and how far.
        let off = |screw: &Bore<'_>, bore: &Bore<'_>| {
            let apart = apart(screw, bore);
            (2 * apart > allowed(screw, bore), apart)
        };
        let near = |screw: &Bore<'_>, bore: &Bore<'_>, wall: Wall| Near {
            wall,
            apart: Length::from_nm(apart(screw, bore)),
            allowed: Length::from_nm(allowed(screw, bore) / 2),
        };
        let mut at: Vec<Vec<&'b Bore<'r>>> = vec![Vec::new(); screws.len()];
        // The screws a hole near them was too far from, said once and not from both sides.
        let mut said = vec![false; screws.len()];
        for bore in bores {
            let beside = one_screw
                .iter()
                .filter(|&&place| parallel(screws[place].axis.direction, bore.axis.direction));
            // One it's near enough to, before one it isn't, and then the nearest.
            let best = beside
                .map(|&place| (off(&screws[place], bore), place))
                .min();
            match best {
                Some(((false, _), place)) => at[place].push(bore),
                Some(((true, _), place)) => {
                    let screw = &screws[place];
                    faults.push(Fault::NoPartner {
                        wall: bore.hole.wall,
                        among: 0,
                        nearest: Some(near(screw, bore, screw.hole.wall)),
                    });
                    said[place] = true;
                }
                None => match tilted(bore, screws) {
                    Some((place, fault)) => {
                        faults.push(fault);
                        said[place] = true;
                    }
                    None => faults.push(Fault::NoPartner {
                        wall: bore.hole.wall,
                        among: 0,
                        nearest: None,
                    }),
                },
            }
        }
        for &place in &one_screw {
            if let Some(fault) = crowded(&at[place]) {
                faults.push(fault);
                out[place] = true;
            }
            if !at[place].is_empty() {
                continue;
            }
            out[place] = true;
            if said[place] {
                continue;
            }
            let screw = &screws[place];
            let beside = bores
                .iter()
                .filter(|bore| parallel(bore.axis.direction, screw.axis.direction));
            let best = beside.min_by_key(|bore| off(screw, bore));
            // The screw that has it, where this one would go through it too.
            let has = best.filter(|bore| !off(screw, bore).0).and_then(|best| {
                let has =
                    |place: &&usize| at[**place].iter().any(|b| b.hole.wall == best.hole.wall);
                one_screw.iter().find(has)
            });
            if let Some(&other) = has {
                let both = [other.min(place), other.max(place)];
                let shared = Fault::Shared(both.map(|place| screws[place].hole.wall));
                if !faults.contains(&shared) {
                    faults.push(shared);
                }
                out[other] = true;
            } else {
                faults.push(Fault::NoPartner {
                    wall: screw.hole.wall,
                    among: entry,
                    nearest: best.map(|bore| near(screw, bore, bore.hole.wall)),
                });
            }
        }
        taken.push(at.iter().map(|at| at.first().copied()).collect());
    }
    // Each screw's holes, where every plate has one and one place is in them all.
    let mut whole = Vec::new();
    for &place in one_screw.iter().filter(|&&place| !out[place]) {
        let others = taken.iter().map(|at| at[place]);
        let bores = std::iter::once(Some(&screws[place])).chain(others);
        let Some(bores) = bores.collect::<Option<Vec<&'b Bore<'r>>>>() else {
            continue;
        };
        let clearances = bores.iter().enumerate();
        let clearances: Vec<(&Bore<'_>, i64)> = clearances
            .map(|(entry, bore)| (*bore, loose(entry, bore)))
            .collect();
        if one_place(&clearances) {
            whole.push(bores);
        } else {
            let walls = bores.iter().map(|bore| bore.hole.wall);
            faults.push(Fault::NoPlace(walls.collect()));
        }
    }
    whole
}

/// How far off parallel `bore` is to every one of `screws`, and the place of the one it's
/// least off: of those as little, the nearest to its middle. None if there are none.
fn tilted(bore: &Bore<'_>, screws: &[Bore<'_>]) -> Option<(usize, Fault)> {
    let off = |(place, screw): (usize, &Bore<'_>)| {
        let angle = lines_angle(screw.axis.direction, bore.axis.direction)?;
        let gap = point_to_line(bore.middle, screw.axis.origin, screw.axis.direction);
        Some((angle, nm(gap), place, screw.hole.wall))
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
    let along = normalize(first.axis.direction);
    let x = normalize(cross(along, AxisToken::default_x(along).axis()));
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

/// What a head or a nut sits on, `rim` its hole's edge there.
fn seat(bore: &Bore<'_>, rim: &Rim, wider: Vec<Wider>) -> Seat {
    let edges = bore.read.edges(rim.face).iter().copied();
    let others = edges.filter(|edge| !rim.edges.contains(edge));
    let spans: Vec<(u32, Option<f64>)> = others
        .map(|edge| {
            let span = bore.read.span(edge, rim.center);
            (edge, span.map(|span| span.near))
        })
        .collect();
    let known = spans.iter().filter_map(|(_, near)| *near);
    let curved = spans.iter().filter(|(_, near)| near.is_none());
    Seat {
        wall: bore.hole.wall,
        face: rim.face,
        center: rim.center,
        inner: length(2.0 * rim.radius),
        room: known.reduce(f64::min).map(|near| length(2.0 * near)),
        curved: curved.map(|(edge, _)| *edge).collect(),
        wider,
    }
}

/// That `bore` doesn't open, on `way`, as a head, a nut, or a plate needs.
fn not_flat(bore: &Bore<'_>, way: &Way, side: Side) -> Fault {
    let wall = bore.hole.wall;
    let face = match &way.end {
        End::Uneven(past) => bore.read.named(past, wall.face),
        End::Flat(Rim { face, .. }) | End::Closed(face) => *face,
    };
    Fault::NotFlat { wall, side, face }
}

/// Where two plates that follow each other meet: the hole's edge in each. They meet by the
/// faces it leaves them by; but where one's face fits inside a counterbore of the other's, on
/// that counterbore's floor, the deepest it fits, as a cap sunk in a recess does. Which it is
/// turns on the fit alone, and never on how near the two are.
fn meet<'w>(
    upper: (&Bore<'_>, &'w Way),
    lower: (&Bore<'_>, &'w Way),
) -> Result<[&'w Rim; 2], Fault> {
    let on = |(bore, way): (&Bore<'_>, &'w Way), (other, its): (&Bore<'_>, &'w Way), side| {
        let floor = way.steps.iter().find_map(|step| {
            let End::Flat(leaves) = &its.end else {
                return None;
            };
            let floor = step.floor.as_ref()?;
            let fits = other.read.fits(leaves.face, &bore.axis, step.start.radius);
            fits.then_some(floor)
        });
        match (floor, &way.end) {
            (Some(rim), _) | (None, End::Flat(rim)) => Ok(rim),
            _ => Err(not_flat(bore, way, side)),
        }
    };
    Ok([on(upper, lower, Side::Nut)?, on(lower, upper, Side::Head)?])
}

/// One screw's way through the walls it lines up with, one of each plate from the head: none
/// for fewer than two.
fn stack(bores: &[&Bore<'_>], tapped: bool) -> Result<Option<Stack>, Fault> {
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
        match bore.way(toward).end {
            End::Closed(face) => Err(Fault::Closed {
                wall: bore.hole.wall,
                side,
                face,
            }),
            _ => Ok(()),
        }
    };
    for bore in clamped {
        through(bore, Side::Head)?;
        through(bore, Side::Nut)?;
    }
    through(bottom, Side::Head)?;
    if !tapped {
        through(bottom, Side::Nut)?;
    }
    let way = first.way(out);
    let seated = way.seat().ok_or_else(|| not_flat(first, way, Side::Head))?;
    let on = seated.center;
    let at = move |place: [f64; 3]| nm(dot(sub(place, on), down));
    let head = seat(first, seated, way.wider(None, at));
    // Each plate clamped, the start of the next taken as its end, so they add up to the grip.
    let mut plates: Vec<Clamped> = Vec::new();
    let mut start = seated;
    let mut above = Vec::new();
    for pair in bores.windows(2) {
        let [upper, lower] = pair else { continue };
        let (way, its) = (upper.way(down), lower.way(out));
        let [end, next] = meet((upper, way), (lower, its))?;
        let by = at(next.center) - at(end.center);
        if by.abs() > MEETS {
            // A counterbore that breaks out through its plate's side has left it by its floor.
            let broken = |bore: &Bore<'_>, rim: &Rim, toward, to: &Rim, side| {
                let face = bore.read.broken(rim, &bore.axis, toward, to.center)?;
                let wall = bore.hole.wall;
                Some(Fault::NotFlat { wall, side, face })
            };
            let fault = broken(upper, end, down, next, Side::Nut);
            let fault = fault.or_else(|| broken(lower, next, out, end, Side::Head));
            return Err(fault.unwrap_or(Fault::Apart {
                walls: [upper.hole.wall, lower.hole.wall],
                by: Length::from_nm(by),
            }));
        }
        plates.push(Clamped {
            hole: upper.hole.clone(),
            ends: [start.center, end.center],
            thickness: Length::from_nm(at(next.center) - at(start.center)),
            wider: [above, way.wider(Some(end), at)],
        });
        above = its.wider(Some(next), at);
        start = next;
    }
    let way = bottom.way(down);
    let foot = if tapped {
        let from = |rim: &Rim| Length::from_nm(at(rim.center) - at(start.center));
        let (read, wall) = (bottom.read, bottom.hole.wall.face);
        let Ok(starts) = read.far_end(wall, &bottom.axis, out) else {
            return Err(not_flat(bottom, bottom.way(out), Side::Head));
        };
        let ends = read.far_end(wall, &bottom.axis, down).ok();
        let rims = starts
            .edges
            .iter()
            .chain(ends.iter().flat_map(|rim| &rim.edges));
        let rims: BTreeSet<u32> = rims.copied().collect();
        let cuts = read.edges(wall).iter().filter(|edge| !rims.contains(edge));
        let cuts = cuts.map(|&edge| (edge, read.past(edge, wall).unwrap_or(wall)));
        Foot::Tapped(Box::new(Tapped {
            hole: bottom.hole.clone(),
            opening: start.clone(),
            wider: above,
            from: from(&starts),
            to: ends.as_ref().map(from),
            through: !matches!(way.end, End::Closed(_)),
            cuts: cuts.collect(),
            starts,
        }))
    } else {
        let seated = way.seat().ok_or_else(|| not_flat(bottom, way, Side::Nut))?;
        let nut = seat(bottom, seated, way.wider(None, at));
        plates.push(Clamped {
            hole: bottom.hole.clone(),
            ends: [start.center, nut.center],
            thickness: Length::from_nm(at(nut.center) - at(start.center)),
            wider: [above, Vec::new()],
        });
        Foot::Nut(nut)
    };
    Ok(Some(Stack {
        out,
        head,
        plates,
        foot,
    }))
}
