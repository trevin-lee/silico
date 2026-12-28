//! break-it: holes of any shape, read (`silico_core::bolted`). Each is made of lengths about one
//! axis at random, straight or tapered, with a bottom of some kind or none; then ports are
//! drilled across it anywhere, over its edges most of all, one of them big enough to part it, and
//! a ledge may stand in it. How deep it is, what closes it, how far its thread is whole, and
//! where a nut sits in it are known from what it's made of, and are never taken from a reading;
//! and how deep that says it is, is never past where the hole and its ports leave a rod to go.
//! Where a port breaks an edge that a plate or a nut needs whole, it may be refused; it's never
//! read as anything else. One that OCCT can't cut is turned away.

use std::fmt::Debug;

use proptest::prelude::*;
use proptest::sample::Index;

use super::bolted_parts::{
    AT, Part, bar, cone, hole_part, mm, read_across, rod, tapped, wall, whole_to,
};
use silico_core::bolted::hole::{HolePart, Wall};
use silico_core::bolted::stack::{Entry, Fault, Foot, Over, Reading, Side, Stack};
use silico_core::document::Length;
use silico_kernel::{Primitive, Shape, boolean, make, translate};
use silico_protocol::{BooleanOp, Surface};

/// The hole's radius, and how thick its plate is, its top at z = 0.
const R: f64 = 3.4;
const THICK: f64 = 40.0;

/// A length of a hole, going down: how long, and its radius at its top and its foot.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Turned {
    long: f64,
    from: f64,
    to: f64,
}

impl Turned {
    fn is_wall(&self) -> bool {
        self.from == R && self.to == R
    }

    fn slope(&self) -> f64 {
        (self.to - self.from) / self.long
    }

    /// Its radius `down` its top.
    fn radius(&self, down: f64) -> f64 {
        self.from + self.slope() * down
    }
}

/// How a hole ends, past its lengths.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Bottom {
    Through,
    Flat,
    /// A drill's point.
    Point,
    /// Half a ball.
    Ball,
    /// It goes on narrower, by a flat or by a cone 2.03 high, for 3 more. That, and 0.61 of its
    /// radius for a drill's point, are as steep as no other length of a hole here.
    Step,
    Neck,
}

/// A round hole across it, level, `aside` from its axis, from the axis out or right through.
#[derive(Debug, Clone, Copy)]
struct Port {
    level: f64,
    radius: f64,
    aside: f64,
    /// Which way it goes, in radians.
    way: f64,
    through: bool,
}

impl Port {
    fn is_over(&self, level: f64) -> bool {
        (self.level - level).abs() < self.radius
    }

    fn top(&self) -> f64 {
        self.level + self.radius
    }

    fn foot(&self) -> f64 {
        self.level - self.radius
    }

    /// Half how wide it is `up` its middle, level with it.
    fn wide(&self, up: f64) -> f64 {
        (self.radius * self.radius - up * up).max(0.0).sqrt()
    }
}

/// A ledge 1 thick across a wall, from the side to `off` past the axis.
#[derive(Debug, Clone, Copy)]
struct Ledge {
    top: f64,
    off: f64,
    side: usize,
}

const LEDGE: f64 = 1.0;

#[derive(Debug, Clone)]
struct Made {
    lengths: Vec<Turned>,
    bottom: Bottom,
    ports: Vec<Port>,
    ledge: Option<Ledge>,
}

/// Where a nut sits: its level, the hole's edge there across, the floor it was too wide for, and
/// how many of the hole's lengths are above it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sits {
    level: f64,
    inner: f64,
    over: Option<(f64, f64)>,
    above: usize,
}

impl Made {
    /// The level each length starts at, and the last one's end.
    fn levels(&self) -> Vec<f64> {
        let mut at = 0.0;
        let mut levels = vec![at];
        for length in &self.lengths {
            at = mm(at - length.long).mm();
            levels.push(at);
        }
        levels
    }

    /// The first length of the hole's wall.
    fn first(&self) -> usize {
        self.lengths.iter().position(Turned::is_wall).unwrap()
    }

    /// Whether a port takes all of the hole's turn somewhere in a length, so that it parts it.
    fn parts(&self, port: &Port, n: usize) -> bool {
        port.through && self.spare(port, n) > 0.0
    }

    /// By how much a port going right through is wider than a length, at most.
    fn spare(&self, port: &Port, n: usize) -> f64 {
        let levels = self.levels();
        let spare = (0..=400).map(|part| {
            let down = self.lengths[n].long * f64::from(part) / 400.0;
            let up = levels[n] - down - port.level;
            port.wide(up) - port.aside.abs() - self.lengths[n].radius(down)
        });
        spare.fold(f64::NEG_INFINITY, f64::max)
    }

    /// Whether every edge from the level `top` down to `foot`, both in it, is whole, and every
    /// length there in one.
    fn is_whole(&self, top: f64, foot: f64) -> bool {
        let levels = self.levels();
        let mut edges = levels.iter().filter(|&&at| at <= top && at >= foot);
        let broken = edges.any(|&at| self.ports.iter().any(|port| port.is_over(at)));
        let parted = self.ports.iter().any(|port| {
            let mut lengths = 0..self.lengths.len();
            port.level < top && port.level > foot && lengths.any(|n| self.parts(port, n))
        });
        !broken && !parted
    }

    /// The level of what closes it: the ledge's or the bottom's, whether or not a port takes it.
    fn closed(&self) -> Option<f64> {
        let bottom = (self.bottom != Bottom::Through).then(|| *self.levels().last().unwrap());
        self.ledge.map(|ledge| ledge.top).or(bottom)
    }

    /// The port that takes all of the circle of `radius` about the hole's axis at `level`.
    fn taken(&self, radius: f64, level: f64) -> Option<&Port> {
        let takes = |port: &&Port| {
            port.through && port.wide(level - port.level) - port.aside.abs() > radius
        };
        self.ports.iter().find(takes)
    }

    /// How far down its bottom is as narrow as the wall, where it's wider as it starts and
    /// narrows as it goes.
    fn narrows(&self) -> Option<f64> {
        let end = self.lengths.last().unwrap().to;
        match self.bottom {
            Bottom::Point => Some(0.61 * (end - R)),
            Bottom::Neck => Some(2.03 * (end - R) / (end - 2.0)),
            _ => None,
        }
    }

    /// The level a screw is said to be stopped at: by the ledge; by the bottom, where that
    /// starts, or, a port having taken all of its edge there, where it's as narrow as the wall;
    /// or, a port having taken that too, by the port's far side.
    fn stopped(&self) -> Option<f64> {
        let closed = self.closed()?;
        if self.ledge.is_some() || self.bottom == Bottom::Ball {
            return Some(closed);
        }
        let end = self.lengths.last().unwrap().to;
        let narrow = match self.narrows() {
            Some(_) if self.taken(end, closed).is_none() => closed,
            narrows => closed - narrows.unwrap_or(0.0),
        };
        Some(match self.taken(R, narrow) {
            Some(port) => port.level - port.wide(R + port.aside.abs()),
            None => narrow,
        })
    }

    /// Whether a port has taken all of the edge that what closes it starts at, or of so much of
    /// a flat one as is in a screw's way: then no face that closes it is joined to it.
    fn is_opened(&self) -> bool {
        let closes = match self.bottom {
            Bottom::Flat | Bottom::Step => R,
            _ => self.lengths.last().unwrap().to,
        };
        let is_taken = |closed: f64| self.taken(closes, closed).is_some();
        self.ledge.is_none() && self.closed().is_some_and(is_taken)
    }

    /// The level that the hole and its ports let a rod as wide as its wall go down to, by
    /// columns of it, its side most of all: each through what's drilled, one after another.
    fn lets(&self) -> f64 {
        let foot = *self.levels().last().unwrap();
        let end = self.lengths.last().unwrap().to;
        let bottom = |off: f64| match self.bottom {
            Bottom::Through => f64::NEG_INFINITY,
            Bottom::Step if off < 2.0 => foot - 3.0,
            Bottom::Neck if off < 2.0 => foot - 5.0,
            Bottom::Flat | Bottom::Step => foot,
            Bottom::Point => foot - 0.61 * (end - off),
            Bottom::Neck => foot - 2.03 * (end - off) / (end - 2.0),
            Bottom::Ball => foot - (end * end - off * off).sqrt(),
        };
        let column = |off: f64, turn: f64| {
            let mut low = bottom(off);
            // Each may lead on into the other.
            for port in self.ports.iter().chain(&self.ports) {
                let by = turn - port.way;
                let (along, across) = (off * libm::cos(by), off * libm::sin(by) - port.aside);
                let half = port.wide(across);
                let is_in = port.through || along > 0.0;
                if is_in && port.level + half > low && port.level - half < low {
                    low = port.level - half;
                }
            }
            low
        };
        let columns = (0..2000).flat_map(|n| {
            let turn = f64::from(n) / 2000.0 * std::f64::consts::TAU;
            [1.0, 0.8, 0.5, 0.2].map(|part| column(part * R, turn))
        });
        let lets = columns.fold(f64::NEG_INFINITY, f64::max);
        self.ledge.map_or(lets, |ledge| lets.max(ledge.top))
    }

    /// Whether the ledge is in the first length of the hole's wall.
    fn is_stopped_at_once(&self) -> bool {
        let levels = self.levels();
        self.ledge.is_some_and(|ledge| {
            let parted = |port: &Port| port.level > ledge.top && self.parts(port, self.first());
            ledge.top > levels[self.first() + 1] && !self.ports.iter().any(parted)
        })
    }

    /// Where a nut `across` wide sits, below: the first floor from the wall out whose way out is
    /// nowhere narrower than that, or the plate's face.
    fn sits(&self, across: f64) -> Sits {
        let levels = self.levels();
        let narrow = |length: &Turned| length.from.min(length.to);
        let mut over = None;
        for n in self.first()..self.lengths.len() - 1 {
            let (inner, below) = (self.lengths[n].to, &self.lengths[n + 1..]);
            let opening = below.iter().map(narrow).fold(f64::INFINITY, f64::min);
            if below[0].from > inner && opening > inner {
                if 2.0 * opening >= across {
                    return Sits {
                        level: levels[n + 1],
                        inner: 2.0 * inner,
                        over,
                        above: n + 1,
                    };
                }
                over = Some((levels[n + 1], 2.0 * opening));
            }
        }
        Sits {
            level: -THICK,
            inner: 2.0 * self.lengths.last().unwrap().to,
            over,
            above: self.lengths.len(),
        }
    }

    /// The hole's lengths as parts of it, going down, or up.
    fn parts_of(&self, lengths: std::ops::Range<usize>, down: bool) -> Vec<HolePart> {
        let part = |length: &Turned| {
            let from = if down { length.from } else { length.to };
            hole_part(2.0 * from, 2.0 * length.from.max(length.to), length.long)
        };
        let parts = self.lengths[lengths].iter().map(part);
        if down {
            parts.collect()
        } else {
            parts.rev().collect()
        }
    }

    /// None where OCCT can't.
    fn build(&self) -> Option<Part> {
        let [x, y] = AT;
        let levels = self.levels();
        let foot = *levels.last().unwrap();
        let mut part = Part::block([0.0, 0.0, -THICK], [60.0, 40.0, THICK]);
        // Its wall from end to end first, as it's drilled, and then each wider length.
        let deep = if self.bottom == Bottom::Through {
            foot - 1.0
        } else {
            foot
        };
        part = part.bored(AT, R, deep, 1.0);
        for (n, length) in self.lengths.iter().enumerate() {
            let (top, foot) = (levels[n], levels[n + 1]);
            if length.is_wall() {
                continue;
            }
            // Out past the plate's faces.
            let (over, under) = (if n == 0 { 1.0 } else { 0.0 }, f64::from(foot <= -THICK));
            part = if length.from == length.to {
                part.bored(AT, length.from, foot - under, top + over)
            } else {
                let slope = length.slope();
                let low = (foot - under, length.to + slope * under);
                let high = (top + over, length.from - slope * over);
                part.less(&cone(AT, low, high))
            };
        }
        let end = self.lengths.last().unwrap().to;
        part = match self.bottom {
            Bottom::Through | Bottom::Flat => part,
            Bottom::Point => part.less(&cone(AT, (foot - 0.61 * end, 0.0), (foot, end))),
            Bottom::Ball => part.less(&bowl([x, y, foot], end)),
            Bottom::Step => part.bored(AT, 2.0, foot - 3.0, foot + 0.5),
            Bottom::Neck => {
                let coned = part.less(&cone(AT, (foot - 2.03, 2.0), (foot, end)));
                coned.bored(AT, 2.0, foot - 5.0, foot - 1.0)
            }
        };
        for port in &self.ports {
            let (sin, cos) = (libm::sin(port.way), libm::cos(port.way));
            let at = |along: f64| {
                let across = [
                    cos * along - sin * port.aside,
                    sin * along + cos * port.aside,
                ];
                [x + across[0], y + across[1], port.level]
            };
            let from = if port.through { -80.0 } else { 0.0 };
            let port = rod(at(from), at(80.0), port.radius);
            part = Part::of(boolean(BooleanOp::Cut, &part.shape, &port).ok()?);
        }
        if let Some(Ledge { top, off, side }) = self.ledge {
            // From past the hole's side, in the plate, to `off` past its axis.
            let (wide, long) = (2.0 * R + 2.0, R + 1.0 + off);
            let low = top - LEDGE;
            let (at, size) = match side {
                0 => ([x - R - 1.0, y - R - 1.0, low], [long, wide, LEDGE]),
                1 => ([x - off, y - R - 1.0, low], [long, wide, LEDGE]),
                2 => ([x - R - 1.0, y - R - 1.0, low], [wide, long, LEDGE]),
                _ => ([x - R - 1.0, y - off, low], [wide, long, LEDGE]),
            };
            let ledge = Part::block(at, size).shape;
            part = Part::of(boolean(BooleanOp::Fuse, &part.shape, &ledge).ok()?);
        }
        Some(part)
    }
}

/// The lower half of a ball about `at`.
fn bowl(at: [f64; 3], radius: f64) -> Shape {
    let ball = make(&Primitive::Sphere { radius }).unwrap();
    let ball = Part::of(translate(&ball, at).unwrap());
    let (corner, wide) = (radius + 1.0, 2.0 * radius + 2.0);
    let above = Part::block([at[0] - corner, at[1] - corner, at[2]], [wide; 3]);
    ball.less(&above.shape).shape
}

/// A nut or a head that's too wide, or a plate that doesn't fit, or an edge that isn't whole: what
/// a broken hole may be refused as, at `side` of the plate.
fn is_refused(reading: &Reading, side: Side) -> bool {
    let is = |fault: &Fault| match fault {
        Fault::NotFlat { wall, side: at, .. }
        | Fault::TooWide { wall, side: at, .. }
        | Fault::Broken { wall, side: at, .. } => wall.body == 1 && *at == side,
        _ => false,
    };
    matches!(&reading.faults[..], [fault] if is(fault))
}

/// What's read is what's known, `what` said if it isn't.
fn same<T: PartialEq + Debug>(what: &str, got: &T, want: &T) -> Result<(), String> {
    if got == want {
        Ok(())
    } else {
        Err(format!("{what}: {got:?}, and it's {want:?}"))
    }
}

/// `made`, read as the plate a screw is tapped in, by its wall's first length.
fn as_tapped(made: &Made, lid: &Part, part: &Part) -> Result<(), String> {
    let over = Entry::Walls(vec![wall(0, lid.round(AT, 4.5))]);
    let read = |listed: Entry| {
        let entries = [over.clone(), listed];
        read_across(&[lid, part], &entries, 8.0, 12.0, None)
    };
    let walls: Vec<Wall> = part
        .rounds_down(AT, R)
        .iter()
        .map(|&f| wall(1, f))
        .collect();
    let levels = made.levels();
    let first = made.first();
    let (starts, ends) = (levels[first], levels[first + 1]);
    let is_open = made.is_whole(0.0, starts);
    let got = read(Entry::Walls(vec![walls[0]]));
    if made.is_stopped_at_once() {
        return is_closed(made, part, got, Side::Head);
    }
    let stacks = match got {
        Err(reading) if !is_open && is_refused(&reading, Side::Head) => return Ok(()),
        got => got.map_err(|reading| format!("tapped: {:?}", reading.faults))?,
    };
    let of = |stack: &Stack| {
        let foot = tapped(stack);
        (foot.from, foot.to, foot.deep, foot.parts.clone())
    };
    // How far each port is that comes into the first length.
    let ports = made.ports.iter().filter(|port| port.foot() < starts);
    let nearest = ports.map(Port::top).fold(ends, f64::max);
    let is_cut = |port: &Port| {
        port.is_over(ends) || (port.level < starts && port.level > ends && made.parts(port, first))
    };
    let to = (!made.ports.iter().any(is_cut)).then(|| mm(-ends));
    let deep = made.stopped().map(|level| mm(-level));
    let lets = made.lets();
    if made.stopped().is_some_and(|level| level < lets - 1e-6) {
        return Err(format!("said to stop at {deep:?}, and it does at {lets}"));
    }
    let known = (mm(-starts), to, deep, made.parts_of(0..first, false));
    same("tapped", &of(&stacks[0]), &known)?;
    let (whole, _) = whole_to(&[lid, part], tapped(&stacks[0]));
    if (whole.mm() + nearest).abs() > 1e-5 {
        return Err(format!("whole to {whole:?}, and it's {}", -nearest));
    }
    if made.ledge.is_some() {
        return Ok(());
    }
    // Listed by any other of its walls, or by all of them, it's the same hole, if it's a joint.
    let listed = walls.iter().map(|&wall| Entry::Walls(vec![wall]));
    for listed in listed.chain([Entry::Feature(walls.clone())]) {
        match read(listed.clone()) {
            Ok(stacks) => same(&format!("by {listed:?}"), &of(&stacks[0]), &known)?,
            Err(reading) => {
                let by_all = matches!(listed, Entry::Feature(_));
                if by_all || made.ports.is_empty() || !is_refused(&reading, Side::Head) {
                    return Err(format!("by {listed:?}: {:?}", reading.faults));
                }
            }
        }
    }
    Ok(())
}

/// `got` is that the hole is closed at `side`, by what closes it; or that it's refused at the
/// head's side, where an edge above its wall is broken.
fn is_closed(
    made: &Made,
    part: &Part,
    got: Result<Vec<Stack>, Reading>,
    side: Side,
) -> Result<(), String> {
    let is_open = made.is_whole(0.0, made.levels()[made.first()]);
    let faults = match got {
        Err(reading) if !is_open && is_refused(&reading, Side::Head) => return Ok(()),
        got => got.err().map(|reading| reading.faults).unwrap_or_default(),
    };
    let [Fault::Closed { side: at, face, .. }] = faults[..] else {
        return Err(format!("closed at {side:?}: {faults:?}"));
    };
    let level = made.closed().unwrap();
    // A ledge is met at its underside from the head's side.
    let flat = if side == Side::Head {
        level - LEDGE
    } else {
        level
    };
    let surface = &part.description.faces[face as usize - 1].surface;
    let is_it = match (made.ledge, made.bottom) {
        (Some(_), _) | (None, Bottom::Flat | Bottom::Step) => part.flats(2, flat).contains(&face),
        (None, Bottom::Ball) => matches!(surface, Surface::Sphere { .. }),
        _ => matches!(surface, Surface::Cone { .. }),
    };
    if at == side && is_it {
        Ok(())
    } else {
        Err(format!(
            "closed at {side:?} by a face at {flat}: {faults:?}, {surface:?}"
        ))
    }
}

/// `made`, read as a plate clamped on a nut `across` wide, by its wall's first length.
fn as_clamped(made: &Made, lid: &Part, part: &Part, across: f64) -> Result<(), String> {
    let first = made.first();
    let walls = [(lid.round(AT, 4.5), 0), (part.rounds_down(AT, R)[0], 1)];
    let entries = walls.map(|(face, body)| Entry::Walls(vec![wall(body, face)]));
    let got = read_across(&[lid, part], &entries, 6.0, 12.0, Some(across));
    if made.is_stopped_at_once() {
        return is_closed(made, part, got, Side::Head);
    }
    let starts = made.levels()[first];
    if made.is_opened() {
        return match got {
            Err(reading) if is_refused(&reading, Side::Nut) => Ok(()),
            Err(reading) if !made.is_whole(0.0, starts) && is_refused(&reading, Side::Head) => {
                Ok(())
            }
            // On a floor of it past its wall.
            Ok(_) if made.lengths[first..].windows(2).any(|two| two[1].from > two[0].to) => Ok(()),
            got => Err(format!("its bottom's gone: {got:?}")),
        };
    }
    if let Some(closed) = made.closed() {
        // Short of what closes it, by less than any length.
        if made.is_whole(starts - 0.01, closed + 0.01) {
            return is_closed(made, part, got, Side::Nut);
        }
        return match got {
            Err(reading) if is_refused(&reading, Side::Nut) => Ok(()),
            // Or as it is.
            got => is_closed(made, part, got, Side::Nut),
        };
    }
    let stacks = match got {
        Err(reading) if !made.is_whole(0.0, starts) && is_refused(&reading, Side::Head) => {
            return Ok(());
        }
        Err(reading)
            if !made.is_whole(starts - 0.01, -THICK) && is_refused(&reading, Side::Nut) =>
        {
            return Ok(());
        }
        got => got.map_err(|reading| format!("clamped: {:?}", reading.faults))?,
    };
    let sits = made.sits(across);
    let Foot::Nut(nut) = &stacks[0].foot else {
        return Err(format!("{:?}", stacks[0].foot));
    };
    let plate = &stacks[0].plates[1];
    let of = |face: u32, level: f64| part.flats(2, level).contains(&face);
    let is_seat = of(nut.face, sits.level);
    same(
        "the nut's seat",
        &(is_seat, nut.inner),
        &(true, mm(sits.inner)),
    )?;
    let over = |over: &Over| (over.opening, over.below);
    let known = sits
        .over
        .map(|(level, opening)| (mm(opening), mm(level - sits.level)));
    same("over", &nut.over.as_ref().map(over), &known)?;
    let mut known: [Vec<HolePart>; 3] = [
        made.parts_of(0..first, false),
        made.parts_of(first + 1..sits.above, true),
        made.parts_of(sits.above..made.lengths.len(), true),
    ];
    let [above, below] = plate.parts.clone();
    let mut past = nut.parts.clone();
    let is_broken = |n: usize| {
        let levels = made.levels();
        made.ports.iter().any(|port| {
            let is_in = port.level < levels[n] && port.level > levels[n + 1];
            port.is_over(levels[n + 1]) || (is_in && made.parts(port, n))
        })
    };
    if let Some(broken) = (sits.above..made.lengths.len()).position(is_broken) {
        // The first whose far edge is broken ends unevenly, and nothing's said past it.
        known[2].truncate(broken + 1);
        let ends = past.last_mut().filter(|part| part.depth.is_none());
        let Some((ends, its)) = ends.zip(known[2].last()) else {
            return Err(format!(
                "broken past the nut, and its parts are {:?}",
                nut.parts
            ));
        };
        if ends.from != its.from {
            return Err(format!("{ends:?} past the nut, and it's {its:?}"));
        }
        *ends = *its;
    }
    same("its parts", &[above, below, past], &known)?;
    let thick: Length = mm(-sits.level);
    same("how thick", &plate.thickness, &thick)
}

/// `made`'s hole, as `part` has it, read each way there is.
fn judge(made: &Made, part: &Part, across: f64) -> Result<(), String> {
    let lid = bar(0.0, 10.0, 4.5);
    as_tapped(made, &lid, part)?;
    as_clamped(made, &lid, part, across)
}

/// How much wider than the hole a length may be.
fn wider() -> impl Strategy<Value = f64> {
    prop::sample::select(vec![0.0, 0.6, 1.1, 1.6, 2.6, 3.6])
}

/// A tenth of a millimetre at a time.
fn tenths(range: std::ops::RangeInclusive<u32>) -> impl Strategy<Value = f64> {
    range.prop_map(|tenths| f64::from(tenths) / 10.0)
}

fn length() -> impl Strategy<Value = Turned> {
    (wider(), wider(), any::<bool>(), tenths(15..=45)).prop_map(|(from, to, straight, long)| {
        Turned {
            long,
            from: R + from,
            to: if straight { R + from } else { R + to },
        }
    })
}

/// Lengths that go on as one are one.
fn joined(lengths: impl IntoIterator<Item = Turned>) -> Vec<Turned> {
    let mut whole: Vec<Turned> = Vec::new();
    for length in lengths {
        match whole.last_mut() {
            Some(last)
                if last.to == length.from && (last.slope() - length.slope()).abs() < 1e-9 =>
            {
                last.long = mm(last.long + length.long).mm();
                last.to = length.to;
            }
            _ => whole.push(length),
        }
    }
    whole
}

/// Where a port is, before what it crosses is known: the edge it's near, how near, how wide it
/// is, how far aside, which way, and whether it's through.
type Aim = (Index, f64, f64, f64, f64, bool);

fn aim() -> impl Strategy<Value = Aim> {
    let way = prop_oneof![prop::sample::select(vec![0.0, 0.5, 1.0, 1.5]), 0.0..2.0f64];
    (
        any::<Index>(),
        prop_oneof![-3.0..3.0f64, -12.0..12.0f64],
        prop_oneof![3 => 0.5..3.0f64, 1 => 3.8..5.5f64],
        -1.0..1.0f64,
        way.prop_map(|turns| turns * std::f64::consts::PI),
        any::<bool>(),
    )
}

/// The holes there are, but those where two faces all but touch, which no kernel can be held to.
fn made() -> impl Strategy<Value = Made> {
    let bottom = prop::sample::select(vec![
        Bottom::Through,
        Bottom::Through,
        Bottom::Through,
        Bottom::Flat,
        Bottom::Point,
        Bottom::Ball,
        Bottom::Step,
        Bottom::Neck,
    ]);
    (
        prop::collection::vec(length(), 0..=2),
        tenths(30..=80),
        prop::collection::vec(length(), 0..=4),
        any::<bool>(),
        bottom,
        prop_oneof![
            1 => prop::collection::vec(aim(), 0),
            3 => prop::collection::vec(aim(), 1..=2),
        ],
        prop::option::weighted(0.25, (any::<Index>(), 0.0..1.0f64, -2.5..2.5f64, 0usize..4)),
    )
        .prop_filter_map("faces that all but touch", |parts| {
            let (above, long, below, ends_plain, bottom, aims, ledge) = parts;
            let wall = |long| Turned {
                long,
                from: R,
                to: R,
            };
            let deep: f64 = above.iter().chain(&below).map(|length| length.long).sum();
            // What's left of its plate, which a ball's bottom takes most of; one right through
            // ends in its wall, or goes on by what's below.
            let rest = mm(THICK - deep - long).mm();
            let lengths = above.into_iter().chain([wall(long)]);
            let lengths = if bottom != Bottom::Through {
                joined(lengths.chain(below))
            } else if ends_plain {
                joined(lengths.chain(below).chain([wall(rest)]))
            } else {
                joined(lengths.chain([wall(rest)]).chain(below))
            };
            let mut made = Made {
                lengths,
                bottom,
                ports: Vec::new(),
                ledge: None,
            };
            if rest < 8.0 {
                return None;
            }
            let levels = made.levels();
            made.ports = aims
                .into_iter()
                .map(|(near, by, radius, aside, way, through)| {
                    // One that starts at the axis starts inside the hole.
                    let through = through || radius > R;
                    let most = if through { 2.0 } else { R - 0.1 - radius };
                    Port {
                        level: levels[near.index(levels.len())] + by,
                        radius,
                        aside: aside * most,
                        way,
                        through,
                    }
                })
                .collect();
            if let Some((which, part, off, side)) = ledge {
                let long = |n: &usize| made.lengths[*n].is_wall() && made.lengths[*n].long > 2.0;
                let walls: Vec<usize> = (0..made.lengths.len()).filter(long).collect();
                let n = *walls.get(which.index(walls.len().max(1)))?;
                let room = made.lengths[n].long - 2.0;
                let top = mm(levels[n] - 0.5 - part * room).mm();
                made.ledge = Some(Ledge { top, off, side });
            }
            is_clear(&made).then_some(made)
        })
}

/// Whether nothing of `made` all but touches anything else: a port is off the plate's faces, the
/// other port, the ledge, and each edge or bottom it isn't over, and leaves no sliver at one it's
/// over, nor where what closes it is as narrow as the wall; and none takes all of the edge its
/// wall starts at.
fn is_clear(made: &Made) -> bool {
    let levels = made.levels();
    let foot = *levels.last().unwrap();
    let is_clear = |port: &Port| {
        let off_faces = port.top() < -0.5 && port.foot() > -THICK + 0.5;
        let edges = levels.iter().all(|&at| {
            let off = (port.level - at).abs() - port.radius;
            off.abs() > 0.05
        });
        let sides = made.lengths.iter().enumerate().all(|(n, length)| {
            [length.from, length.to].into_iter().all(|radius| {
                let wide = port.radius - radius;
                (wide - port.aside.abs()).abs() > 0.05 && (wide + port.aside.abs()).abs() > 0.05
            }) && made.spare(port, n).abs() > 0.05
        });
        // Nor a sliver of a wall, a hundredth high, between it and an edge: OCCT has made a body
        // of one with the wall still standing in the port, its edges between three faces or four.
        let slivers = made.lengths.iter().enumerate().any(|(n, length)| {
            let ends = [(levels[n], length.from), (levels[n + 1], length.to)];
            ends.into_iter().any(|(level, radius)| {
                let spare = port.wide(level - port.level) - radius;
                let mut sides = [spare - port.aside.abs(), spare + port.aside.abs()].into_iter();
                port.is_over(level) && sides.any(|spare| spare.abs() < 0.05)
            })
        });
        let ledge = made.ledge.is_none_or(|ledge| {
            port.foot() > ledge.top + 0.2 || port.top() < ledge.top - LEDGE - 0.2
        });
        let up = port.level - levels[made.first()];
        let starts = !port.through || port.wide(up) - port.aside.abs() < R;
        let closes = made.closed().is_none_or(|_| {
            let narrow = foot - made.narrows().unwrap_or(0.0);
            [1.0, -1.0].into_iter().all(|side| {
                let far = libm::hypot(R + side * port.aside.abs(), narrow - port.level);
                (far - port.radius).abs() > 0.05
            })
        });
        // Nor all but touches the foot of its bottom, or of what goes on from that.
        let end = made.lengths.last().unwrap().to;
        let feet = match made.bottom {
            Bottom::Through | Bottom::Flat => vec![],
            Bottom::Point => vec![0.61 * end],
            Bottom::Ball => vec![end],
            Bottom::Step => vec![3.0],
            Bottom::Neck => vec![2.03, 5.0],
        };
        let feet = feet.into_iter().all(|down| {
            let off = (port.level - (foot - down)).abs() - port.radius;
            off.abs() > 0.05
        });
        off_faces && edges && sides && !slivers && ledge && closes && feet && starts
    };
    let apart = match made.ports[..] {
        [a, b] => (a.level - b.level).abs() > a.radius + b.radius + 0.1,
        _ => true,
    };
    apart && made.ports.iter().all(is_clear)
}

#[test]
fn a_blind_port_that_ends_at_a_drills_point_leaves_its_hole_as_deep_as_it_was() {
    // Found at random. 10.5 down an edge of the hole is broken, so what's past there is found by
    // where it is. The second port starts at the hole's axis, by a flat face, which cuts the
    // drill's point in two straight edges from its very tip. Its foot is 12.4 down, all round.
    let turned = |long: f64, from: f64, to: f64| Turned { long, from, to };
    let made = Made {
        lengths: vec![
            turned(7.4, 3.4, 3.4),
            turned(3.1, 4.5, 3.4),
            turned(1.9, 6.0, 3.4),
        ],
        bottom: Bottom::Point,
        ports: vec![
            Port {
                level: -10.794_775_411_156_875,
                radius: 0.568_711_643_890_952_9,
                aside: 0.959_549_428_147_062_5,
                way: std::f64::consts::PI,
                through: true,
            },
            Port {
                level: -14.032_736_762_803_232,
                radius: 1.475_190_342_518_781_3,
                aside: -0.645_026_257_989_837,
                way: 5.443_100_263_575_581,
                through: false,
            },
        ],
        ledge: None,
    };
    assert_eq!(made.closed(), Some(-12.4));
    judge(&made, &made.build().unwrap(), 10.5).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn a_hole_of_any_shape_is_read_as_it_was_made(
        made in made(),
        across in prop::sample::select(vec![8.6, 9.0, 10.5, 13.0, 16.0]),
    ) {
        let part = made.build();
        prop_assume!(part.is_some(), "OCCT can't cut it");
        if let Err(what) = judge(&made, &part.unwrap(), across) {
            prop_assert!(false, "{what}\nat {:?}, a nut {across}: {made:?}", made.levels());
        }
    }
}
