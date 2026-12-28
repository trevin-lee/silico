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

    /// By how much it's wider at `level`, either side, than the circle of `radius` about the
    /// hole's axis there.
    fn spare(&self, radius: f64, level: f64) -> f64 {
        self.wide(level - self.level) - self.aside.abs() - radius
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
            port.spare(self.lengths[n].radius(down), levels[n] - down)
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

    /// How far down its bottom is as narrow as the wall, where that's a cone, wider as it starts.
    fn narrows(&self) -> f64 {
        let end = self.lengths.last().unwrap().to;
        match self.bottom {
            Bottom::Point => 0.61 * (end - R),
            Bottom::Neck => 2.03 * (end - R) / (end - 2.0),
            _ => 0.0,
        }
    }

    /// By how much a port is wider than what it has to take of the bottom for a screw to go on
    /// into it. Of a flat or a cone, that's the circle as wide as the wall: what's left farther
    /// out is clear of the screw, and what's left farther in is past the port's far side. Of a
    /// ball it's all there is, at its least: a screw's said to stop at its middle for any of it.
    fn takes_by(&self, port: &Port) -> f64 {
        let foot = *self.levels().last().unwrap();
        let end = self.lengths.last().unwrap().to;
        if self.bottom != Bottom::Ball {
            return port.spare(R, foot - self.narrows());
        }
        let spare = (0..=400).map(|part| {
            let off = end * f64::from(part) / 400.0;
            port.spare(off, foot - (end * end - off * off).sqrt())
        });
        spare.fold(f64::INFINITY, f64::min)
    }

    /// The port that has taken what closes it out of a screw's way.
    fn opens(&self) -> Option<&Port> {
        let is_closed = self.ledge.is_none() && self.bottom != Bottom::Through;
        let opens = |port: &&Port| port.through && self.takes_by(port) > 0.0;
        self.ports.iter().find(opens).filter(|_| is_closed)
    }

    /// Whether a port has taken all of the edge its bottom starts at.
    fn is_rimless(&self) -> bool {
        let foot = *self.levels().last().unwrap();
        let end = self.lengths.last().unwrap().to;
        let takes = |port: &Port| port.through && port.spare(end, foot) > 0.0;
        self.ports.iter().any(takes)
    }

    /// The level a screw is said to be stopped at: by the ledge; by the bottom, where that
    /// starts, or, none of a cone's edge being left there, where it's as narrow as the wall; or,
    /// a port having taken that, by the port's far side.
    fn stopped(&self) -> Option<f64> {
        let closed = self.closed()?;
        if let Some(port) = self.opens() {
            return Some(port.level - port.wide(R + port.aside.abs()));
        }
        let is_narrow = self.ledge.is_none() && self.is_rimless();
        Some(if is_narrow {
            closed - self.narrows()
        } else {
            closed
        })
    }

    /// Whether no face that closes it is joined to it: a port has taken all of the edge that
    /// starts at, or all of it that's in a screw's way.
    fn is_opened(&self) -> bool {
        let is_closed = self.ledge.is_none() && self.bottom != Bottom::Through;
        is_closed && (self.is_rimless() || self.opens().is_some())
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

    /// Whether one of its ports opens into the other.
    fn has_ports_that_meet(&self) -> bool {
        match self.ports[..] {
            [a, b] => (a.level - b.level).abs() < a.radius + b.radius,
            _ => false,
        }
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
            Ok(_)
                if made.lengths[first..]
                    .windows(2)
                    .any(|two| two[1].from > two[0].to) =>
            {
                Ok(())
            }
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

/// `made`, whose ports meet, read as [`as_tapped`] reads it. How deep that's said to be isn't
/// known but by columns, so it's only held to be no deeper than they are.
fn as_no_deeper(made: &Made, lid: &Part, part: &Part) -> Result<(), String> {
    let walls = [
        wall(0, lid.round(AT, 4.5)),
        wall(1, part.rounds_down(AT, R)[0]),
    ];
    let entries = walls.map(|wall| Entry::Walls(vec![wall]));
    let stacks = match read_across(&[lid, part], &entries, 8.0, 12.0, None) {
        Err(_) if made.is_stopped_at_once() => return Ok(()),
        Err(reading) if is_refused(&reading, Side::Head) => return Ok(()),
        got => got.map_err(|reading| format!("tapped: {:?}", reading.faults))?,
    };
    let (deep, lets) = (tapped(&stacks[0]).deep, made.lets());
    let is_long = deep.is_none_or(|deep| -deep.mm() < lets - 1e-4);
    if lets.is_finite() && is_long {
        return Err(format!("too deep: {deep:?}, and it goes to {lets}"));
    }
    Ok(())
}

/// `made`'s hole, as `part` has it, read each way there is.
fn judge(made: &Made, part: &Part, across: f64) -> Result<(), String> {
    let lid = bar(0.0, 10.0, 4.5);
    if made.has_ports_that_meet() {
        return as_no_deeper(made, &lid, part);
    }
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
/// ledge, the other port, or well into that, and each edge or bottom it isn't over, and leaves
/// no sliver at one it's over, nor where what closes it is as narrow as the wall; and none takes
/// all of the edge its wall starts at.
fn is_clear(made: &Made) -> bool {
    let levels = made.levels();
    let foot = *levels.last().unwrap();
    let is_clear = |port: &Port| {
        let off_faces = port.top() < -0.5 && port.foot() > -THICK + 0.5;
        let edges = levels.iter().all(|&at| {
            let off = (port.level - at).abs() - port.radius;
            // Nor is where its own edges start, at its middle, a hair from one.
            off.abs() > 0.05 && (port.level - at).abs() > 0.001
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
            let narrow = foot - made.narrows();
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
        // Nor leaves a sliver of a ball.
        let ball = made.bottom != Bottom::Ball || made.takes_by(port).abs() > 0.05;
        off_faces && edges && sides && !slivers && ledge && closes && feet && ball && starts
    };
    let apart = match made.ports[..] {
        [a, b] => {
            let off = (a.level - b.level).abs();
            let ends = [a.radius + b.radius, (a.radius - b.radius).abs()];
            ends.into_iter().all(|end| (off - end).abs() > 0.1)
        }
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

#[test]
fn a_hole_is_as_deep_as_what_a_port_left_of_its_bottom_lets_it_be() {
    // All but one found at random, each with one port right through, of radius `r` and `a`
    // aside, and worked by hand. Where the port has taken all of the bottom in a rod's way, the
    // rod's side meets its far side √(r² − (3.4 + a)²) under its middle.
    let turned = |long: f64, from: f64, to: f64| Turned { long, from, to };
    let is = |lengths: &[Turned], bottom, [level, radius, aside]: [f64; 3], deep: f64| {
        let made = Made {
            lengths: lengths.to_vec(),
            bottom,
            ports: vec![Port {
                level,
                radius,
                aside,
                way: std::f64::consts::FRAC_PI_2,
                through: true,
            }],
            ledge: None,
        };
        let stopped = made.stopped().unwrap();
        assert!(
            (stopped + deep).abs() < 1e-6,
            "{stopped} for {deep}: {made:?}"
        );
        judge(&made, &made.build().unwrap(), 16.0).unwrap();
    };
    // A cone from 7 out, 13.3 down, to 2 out: it's 3.4 out 1.4616 farther down. The port is
    // 4.9071 wide there, less the 1.2884 it's aside, 3.6187, so it's gone, though at its edge
    // the port is only 4.4497 wide, and most of that's left. 15.49501 + √(4.961597² − 4.688399²).
    let wide = [turned(9.7, 3.4, 3.4), turned(3.6, 4.0, 7.0)];
    let port = [-15.495_010, 4.961_597, -1.288_399];
    is(&wide, Bottom::Neck, port, 17.118_697);
    // A drill's point from 6 out, 7.6 down, is 3.4 out at 9.186, where the port, 5.2861 wide, is
    // but 0.1294 aside; at the point's edge it's 5.0373 wide. 9.202642 + √(5.28608² − 3.529363²).
    let point = [turned(3.2, 3.4, 3.4), turned(4.4, 7.0, 6.0)];
    let port = [-9.202_642, 5.286_080, 0.129_363];
    is(&point, Bottom::Point, port, 13.137_898);
    // All of a ball: its foot is 8.8 down, and the port's, 0.4649 aside, is 9.2611. 5.320695 +
    // √(3.96776² − 3.864939²).
    let ball = [turned(5.4, 3.4, 3.4)];
    let port = [-5.320_695, 3.967_760, -0.464_939];
    is(&ball, Bottom::Ball, port, 6.218_117);
    // A ball's foot 11.4 down, and a port's 11.1986: it takes all of the ball's edge, 3.566 wide
    // there, and leaves some of its foot, so a screw's said to stop at the ball's middle, though
    // the port's far side is what stops it, at 8.7.
    let port = [-7.5, 3.7, 0.1];
    is(&[turned(8.0, 3.4, 3.4)], Bottom::Ball, port, 8.0);
    // A cone from 7 out, 11.1 down, is 3.4 out at 12.5616, where the port is 3.4780 wide less
    // the 0.3774 it's aside: some of it is in the way there, and some of its edge is left, so
    // it's said to be met at that. At the edge the port is wider than the rod.
    let coned = [
        turned(3.9, 3.4, 3.4),
        turned(3.7, 4.5, 5.0),
        turned(3.5, 3.4, 7.0),
    ];
    let port = [-9.971_401, 4.336_570, -0.377_393];
    is(&coned, Bottom::Neck, port, 11.1);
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
