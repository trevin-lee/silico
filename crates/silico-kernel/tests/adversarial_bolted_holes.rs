//! break-it: holes of any shape, read (`silico_core::bolted`). Each is made of lengths about one
//! axis at random, straight or tapered, with a bottom of some kind or none; then ports are
//! drilled across it anywhere, over its edges most of all, one of them big enough to part it, and
//! a ledge may stand in any straight length, its roots rounded or not. How a tapped one ends,
//! closed or open and into what, how far its thread is whole, what ends a clamped one, and where
//! a nut sits in it are known from what it's made of, and are never taken from a reading. Where a
//! port breaks an edge that a plate or a nut needs whole, it may be refused; it's never read as
//! anything else.
//!
//! Whether anything stands in a screw's way isn't judged by a reading, so it's held one way:
//! what's said to close a hole does, by columns of the shape. A ledge that isn't seen is no
//! failure, and its hole is held to all the rest as if it weren't there.
//!
//! Two ports may meet, and then a tapped one is held to less: its thread is no longer than its
//! wall is whole; it's closed only where the hole comes to body past its wall; and it opens
//! between the end of its thread and that of its wall's first length.
//!
//! One that OCCT makes no body of is turned away, and never counted as read: 10 of 58,829 in the
//! longest run there's been, each with a port near its bottom, most of those a ball. So is one it
//! makes a wrong body of, the hole's side still standing where a port's own line crosses it: that's
//! asked of the body, by where the kernel has that place, and never of a reading.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Debug;

use proptest::prelude::*;
use proptest::sample::Index;

use super::bolted_parts::{
    AT, Part, bar, cone, end_of, hole_part, ledge, mm, read_across, rod, tapped, wall, whole_to,
};
use silico_core::bolted::hole::{HolePart, Wall};
use silico_core::bolted::stack::{Entry, Fault, Foot, HoleEnd, Over, Reading, Side, Stack};
use silico_core::document::Length;
use silico_kernel::{Primitive, Shape, boolean, classify, make, translate};
use silico_protocol::{BooleanOp, PointPlace, Surface};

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

    /// Whether it goes through all of that circle.
    fn takes(&self, radius: f64, level: f64) -> bool {
        self.through && self.spare(radius, level) > 0.0
    }

    /// The place `along` its line, out from beside the hole's axis.
    fn place(&self, along: f64) -> [f64; 3] {
        let (sin, cos) = (libm::sin(self.way), libm::cos(self.way));
        let across = [
            cos * along - sin * self.aside,
            sin * along + cos * self.aside,
        ];
        [AT[0] + across[0], AT[1] + across[1], self.level]
    }

    /// Whether a place is in it: `off` the hole's axis, `turn` round that, and at `level`.
    fn is_at(&self, off: f64, turn: f64, level: f64) -> bool {
        let by = turn - self.way;
        let across = off * libm::sin(by) - self.aside;
        let is_along = self.through || libm::cos(by) > 0.0;
        is_along && libm::hypot(across, level - self.level) < self.radius
    }

    /// How far off in line another is with it: the sine of the angle between them.
    fn turned(&self, other: &Port) -> f64 {
        libm::sin(other.way - self.way).abs()
    }

    fn is_in_line(&self, other: &Port) -> bool {
        self.turned(other) < 1e-9
    }

    /// How far apart the lines down the middle of it and another are.
    fn apart(&self, other: &Port) -> f64 {
        let up = self.level - other.level;
        if self.is_in_line(other) {
            let side = libm::cos(other.way - self.way).signum();
            libm::hypot(up, self.aside - side * other.aside)
        } else {
            up.abs()
        }
    }

    fn meets(&self, other: &Port) -> bool {
        self.apart(other) < self.radius + other.radius
    }

    /// Whether another is clear of it, or meets it by more than a touch: not all but in line
    /// with it, nor by the flat end that either starts at.
    fn is_clear(&self, other: &Port) -> bool {
        let sum = self.radius + other.radius;
        let less = (self.radius - other.radius).abs();
        let (apart, turned) = (self.apart(other), self.turned(other));
        let ends = [(self, other), (other, self)].into_iter().all(|(a, b)| {
            let is_beside = (b.aside.abs() - b.radius).abs() < 0.05 && turned > 1.0 - 1e-9;
            a.through
                || if self.is_in_line(other) {
                    b.through
                } else {
                    !is_beside
                }
        });
        let is_turned = self.is_in_line(other) || turned > 0.2;
        let is_met = apart < sum - 0.1 && (apart - less).abs() > 0.1 && is_turned && ends;
        apart > sum + 0.1 || is_met
    }
}

/// A ledge 1 thick across a straight length, from the side to `off` past the axis.
#[derive(Debug, Clone, Copy)]
struct Ledge {
    top: f64,
    off: f64,
    side: usize,
    /// What its roots are rounded by, over it and under it.
    root: f64,
    /// The length's radius.
    wide: f64,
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

    /// Whether a port has taken all of the edge its bottom starts at, or, of a flat one, all
    /// that's as near the axis as the wall.
    fn is_opened(&self) -> bool {
        let foot = *self.levels().last().unwrap();
        let radius = match self.bottom {
            Bottom::Flat | Bottom::Step => R,
            _ => self.lengths.last().unwrap().to,
        };
        self.bottom != Bottom::Through && self.ports.iter().any(|port| port.takes(radius, foot))
    }

    /// Whether a port comes into a bottom that starts wider than the wall and narrows: it may
    /// have taken all that's in a screw's way, and how near the axis the rest is seen to come
    /// turns on where its edges end.
    fn is_hollowed(&self) -> bool {
        let foot = *self.levels().last().unwrap();
        let narrows = matches!(self.bottom, Bottom::Point | Bottom::Ball | Bottom::Neck);
        let is_wide = self.lengths.last().unwrap().to > R;
        narrows && is_wide && self.ports.iter().any(|port| port.foot() < foot)
    }

    /// The hole as it is with no ledge in it.
    fn bare(&self) -> Made {
        Made {
            ledge: None,
            ..self.clone()
        }
    }

    /// Whether two ports meet.
    fn meets(&self) -> bool {
        match &self.ports[..] {
            [a, b] => a.meets(b),
            _ => false,
        }
    }

    /// How a screw's hole ends, tapped along the first length of its wall: whether it's closed,
    /// at which level, and the port it opens into, if it's one. No two ports meet.
    fn end(&self) -> (bool, f64, Option<&Port>) {
        let first = self.first();
        let ends = self.levels()[first + 1];
        let highest = |is: &dyn Fn(&&Port) -> bool| {
            let ports = self.ports.iter().filter(is);
            ports.max_by(|a, b| a.top().total_cmp(&b.top()))
        };
        if let Some(port) = highest(&|port| self.parts(port, first)) {
            return (false, port.top(), Some(port));
        }
        if first + 1 == self.lengths.len() && self.bottom != Bottom::Through {
            return (true, ends, None);
        }
        let port = highest(&|port| port.is_over(ends));
        (false, port.map_or(ends, Port::top), port)
    }

    /// Whether there's body at a place `off` the hole's axis, in or beside it, `turn` round that,
    /// and at `level`.
    fn is_body(&self, off: f64, turn: f64, level: f64) -> bool {
        let levels = self.levels();
        let (foot, end) = (*levels.last().unwrap(), self.lengths.last().unwrap().to);
        let is_ledge = self.ledge.is_some_and(|ledge| {
            let (x, y) = (off * libm::cos(turn), off * libm::sin(turn));
            let along = [x, -x, y, -y][ledge.side];
            // How far off it, along the hole, and how far out from where its roots start.
            let past = (level - ledge.top).max(ledge.top - LEDGE - level);
            let (root, out) = (ledge.root, off - (ledge.wide - ledge.root));
            let is_root = past < root && out > 0.0 && libm::hypot(out, root - past) > root;
            along < ledge.off && (past < 0.0 || is_root)
        });
        let n = levels.iter().skip(1).position(|&foot| level > foot);
        let past = foot - level;
        let radius = match (n, self.bottom) {
            (Some(n), _) => self.lengths[n].radius(levels[n] - level),
            (None, Bottom::Through) => f64::INFINITY,
            (None, Bottom::Flat) => 0.0,
            (None, Bottom::Point) => end - past / 0.61,
            (None, Bottom::Ball) => (end * end - past * past).max(0.0).sqrt(),
            (None, Bottom::Neck) if past < 2.03 => end - (end - 2.0) * past / 2.03,
            (None, Bottom::Step) if past > 3.0 => 0.0,
            (None, Bottom::Neck) if past > 5.0 => 0.0,
            (None, Bottom::Step | Bottom::Neck) => 2.0,
        };
        let is_out = level > 0.0 || off < radius;
        let is_in_port = || self.ports.iter().any(|port| port.is_at(off, turn, level));
        is_ledge || !(is_out || is_in_port())
    }

    /// Whether there's body anywhere right beside the hole's wall, by columns of it.
    fn is_walled(&self) -> bool {
        let levels = self.levels();
        let mut walls = (0..self.lengths.len()).filter(|&n| self.lengths[n].is_wall());
        walls.any(|n| {
            (0..200).any(|part| {
                let level = levels[n] - self.lengths[n].long * (f64::from(part) + 0.5) / 200.0;
                (0..720).any(|half| self.is_body(R + 1e-6, f64::from(half) / 360.0 * PI, level))
            })
        })
    }

    /// The level a hole said to be closed at `at` is closed at: that, but up to 0.026 short of
    /// the ball it ends in, the ball's. A port's cut of the wall may end that soon, where the
    /// wall is within a ten-thousandth of the ball's surface: √(2 × 3.4 × 0.0001).
    fn ends_at(&self, at: Length) -> f64 {
        let (level, foot) = (-at.mm(), *self.levels().last().unwrap());
        let is_ball = self.bottom == Bottom::Ball && (foot..foot + 0.026).contains(&level);
        if is_ball { foot } else { level }
    }

    /// That the thread is no longer than its wall is there all round, and that the hole ends no
    /// sooner than that: open, no farther than its wall's first length goes; closed, where
    /// there's body right past the wall and none in the hole over that, by columns of it, where
    /// [`ends_at`](Self::ends_at) puts it.
    fn holds(&self, whole: Length, end: HoleEnd) -> Result<(), String> {
        let turns = |all: u32| {
            let turn = move |n: u32| f64::from(n) / f64::from(all) * TAU;
            (0..all).map(turn)
        };
        let starts = self.levels()[self.first()];
        let long = whole.mm() + starts - 2e-5;
        let cut = (0..=50).find_map(|part| {
            let level = starts - 1e-5 - long * f64::from(part) / 50.0;
            let turn = turns(180).find(|&turn| !self.is_body(R + 1e-6, turn, level))?;
            Some((level, turn))
        });
        if let Some(cut) = cut {
            return Err(format!("said whole to {whole:?}, and it's cut at {cut:?}"));
        }
        let (HoleEnd::Closed { at } | HoleEnd::Open { at, .. }) = end;
        if at < whole {
            return Err(format!("said whole to {whole:?}, and to end at {at:?}"));
        }
        if matches!(end, HoleEnd::Open { .. }) {
            let level = -at.mm();
            let ends = self.levels()[self.first() + 1];
            return if level > ends - 1e-5 {
                Ok(())
            } else {
                Err(format!(
                    "said to open at {at:?}, and its wall ends at {ends}"
                ))
            };
        }
        let level = self.ends_at(at);
        let is_closed = turns(3600).any(|turn| {
            // A ball's as wide as the wall to a ten-millionth so little past its middle, and a
            // rounded root as near it.
            let is_open = !self.is_body(R - 1e-5, turn, level + 1e-3);
            let [above, past] = [(R + 1e-6, level + 1e-3), (R - 1e-8, level - 1e-3)];
            let mut both = [above, past].into_iter();
            is_open && both.all(|(off, level)| self.is_body(off, turn, level))
        });
        if is_closed {
            Ok(())
        } else {
            Err(format!("said to be closed at {at:?}, and nothing's there"))
        }
    }

    /// Whether something stands in the hole on `surface`, going out from its wall by `side`: by
    /// columns of it no farther off the axis than the wall, or, at the ledge, than the length
    /// that's in, there's body right past that surface and none right before it.
    fn stands(&self, surface: &Surface, side: Side) -> bool {
        let (levels, first) = (self.levels(), self.first());
        let is_at = |off: f64, level: f64| {
            let wide = self.ledge.map_or(R, |ledge| {
                let past = (level - ledge.top).max(ledge.top - LEDGE - level);
                // A face's level is right to a rounding, which is past a plain ledge's own.
                if past <= ledge.root + 1e-6 {
                    ledge.wide
                } else {
                    R
                }
            });
            let (is_out, by) = match side {
                Side::Nut => (level < levels[first], -1e-5),
                Side::Head => (level > levels[first + 1], 1e-5),
            };
            let is_met = |half: u32| {
                let turn = f64::from(half) / 360.0 * PI;
                !self.is_body(off, turn, level - by) && self.is_body(off, turn, level + by)
            };
            off < wide && is_out && (0..720).any(is_met)
        };
        let widest = self.ledge.map_or(R, |ledge| ledge.wide.max(R));
        // From the outside in: what stands in a hole goes out to its side, all but always.
        let spaced = (1..=100).rev().map(|part| widest * f64::from(part) / 100.0);
        let mut offs = [widest, R].into_iter().chain(spaced).map(|off| off - 1e-6);
        offs.any(|off| {
            let mut met = levels_on(surface, off).into_iter();
            met.any(|level| is_at(off, level))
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

    /// None where OCCT can't, or makes a wrong one.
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
            let from = if port.through { -80.0 } else { 0.0 };
            let port = rod(port.place(from), port.place(80.0), port.radius);
            part = Part::of(boolean(BooleanOp::Cut, &part.shape, &port).ok()?);
        }
        if let Some(its) = self.ledge {
            // From past the hole's side, in the plate, to `off` past its axis.
            let (off, out) = (its.off, its.wide + 1.5);
            let (across, long, low) = (2.0 * out, out + off, its.top - LEDGE);
            let (at, size) = match its.side {
                0 => ([x - out, y - out, low], [long, across, LEDGE]),
                1 => ([x - off, y - out, low], [long, across, LEDGE]),
                2 => ([x - out, y - out, low], [across, long, LEDGE]),
                _ => ([x - out, y - off, low], [across, long, LEDGE]),
            };
            let ledge = ledge(at, size, its.wide, its.root)?;
            part = Part::of(boolean(BooleanOp::Fuse, &part.shape, &ledge).ok()?);
        }
        self.is_ported(&part).then_some(part)
    }

    /// Whether each port has taken the hole's side, in `part`, where the port's own line crosses
    /// that: the place is in the open. OCCT can miss that two round faces cross.
    fn is_ported(&self, part: &Part) -> bool {
        let levels = self.levels();
        let is_open = |port: &Port| {
            let n = levels.iter().skip(1).position(|&foot| port.level > foot);
            // None where it's in the bottom.
            n.is_none_or(|n| {
                let wide = self.lengths[n].radius(levels[n] - port.level);
                let along = (wide * wide - port.aside * port.aside).sqrt();
                let ways = [Some(along), port.through.then_some(-along)];
                ways.into_iter().flatten().all(|along| {
                    let place = classify(&part.shape, port.place(along)).unwrap();
                    place == PointPlace::Outside
                })
            })
        };
        self.ports.iter().all(is_open)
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

/// The levels of `surface`, one that's flat across the hole or about its axis, `off` that.
fn levels_on(surface: &Surface, off: f64) -> Vec<f64> {
    let both_ways = |middle: f64, square: f64| {
        if square < 0.0 {
            return vec![];
        }
        vec![middle - square.sqrt(), middle + square.sqrt()]
    };
    match surface {
        Surface::Plane { location, .. } => vec![location[2]],
        Surface::Cone {
            axis,
            radius,
            half_angle,
        } => {
            let along = (off - radius) / libm::tan(*half_angle);
            vec![axis.origin[2] + along * axis.direction[2]]
        }
        Surface::Sphere { axis, radius } => both_ways(axis.origin[2], radius * radius - off * off),
        Surface::Torus {
            axis,
            major_radius,
            minor_radius,
        } => {
            let out = off - major_radius;
            both_ways(axis.origin[2], minor_radius * minor_radius - out * out)
        }
        _ => vec![],
    }
}

/// The highest of `part`'s faces of the hole's wall: the one whose edges go highest. None where
/// ports have taken all of it.
fn highest(part: &Part) -> Option<u32> {
    let top = |face: &u32| {
        let edges = &part.topology.face_edges[*face as usize - 1];
        let edges = edges
            .iter()
            .map(|&edge| &part.description.edges[edge as usize - 1]);
        let ends = edges.flat_map(|edge| [edge.start[2], edge.middle[2], edge.end[2]]);
        ends.fold(f64::NEG_INFINITY, f64::max)
    };
    let walls = part.rounds_down(AT, R).into_iter();
    // The first of those as high.
    walls.rev().max_by(|a, b| top(a).total_cmp(&top(b)))
}

/// A nut or a head that's too wide, or a plate that doesn't fit, or an edge that isn't whole: what
/// a broken hole may be refused as, at `side` of the plate.
fn is_refused(reading: &Reading, side: Side) -> bool {
    let is = |fault: &Fault| match *fault {
        Fault::NotFlat { wall, side: at, .. }
        | Fault::TooWide { wall, side: at, .. }
        | Fault::Broken { wall, side: at, .. } => wall.body == 1 && at == side,
        _ => false,
    };
    matches!(&reading.faults[..], [fault] if is(fault))
}

/// Whether `got` is that the hole's closed, and it's no reading at all if what's said to close it
/// doesn't stand in it.
fn is_shut(made: &Made, part: &Part, got: &Result<Vec<Stack>, Reading>) -> Result<bool, String> {
    let faults = got.as_ref().err().map(|reading| &reading.faults[..]);
    let mut is_said = false;
    for fault in faults.unwrap_or_default() {
        let Fault::Closed { wall, side, face } = *fault else {
            continue;
        };
        let surface = &part.description.faces[face as usize - 1].surface;
        if wall.body != 1 || !made.stands(surface, side) {
            return Err(format!("nothing's there: {fault:?}, {surface:?}"));
        }
        is_said = true;
    }
    Ok(is_said)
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
    let levels = made.levels();
    let first = made.first();
    let (starts, ends) = (levels[first], levels[first + 1]);
    // Two that meet may part what neither does.
    let is_met = made.meets() && made.ports.iter().any(|port| port.top() > starts);
    let is_open = made.is_whole(0.0, starts) && !is_met;
    let Some(highest) = highest(part) else {
        // With no wall there's no hole to read, and only two that meet take all of one.
        return if made.meets() && !made.is_walled() {
            Ok(())
        } else {
            Err("it has no wall".to_owned())
        };
    };
    let got = read(Entry::Walls(vec![wall(1, highest)]));
    if is_shut(made, part, &got)? && made.ledge.is_some() {
        return Ok(());
    }
    let stacks = match got {
        Err(reading) if !is_open && is_refused(&reading, Side::Head) => return Ok(()),
        got => got.map_err(|reading| format!("tapped: {:?}", reading.faults))?,
    };
    let (parts, foot) = ([lid, part], tapped(&stacks[0]));
    let ((whole, _), end) = (whole_to(&parts, foot), end_of(&parts, foot));
    // How far each port is that comes into the first length, and a ledge's root there: its edge
    // is one in the wall, whether or not the ledge is seen.
    let ports = made.ports.iter().filter(|port| port.foot() < starts);
    let ledge = made.ledge.map(|ledge| ledge.top + ledge.root);
    let ledge = ledge.filter(|&top| top < starts);
    let nearest = ports.map(Port::top).chain(ledge).fold(ends, f64::max);
    if (whole.mm() + nearest).abs() > 1e-5 {
        return Err(format!("whole to {whole:?}, and it's {}", -nearest));
    }
    made.holds(whole, end)?;
    if made.meets() {
        return Ok(());
    }

    let of = |stack: &Stack| {
        let foot = tapped(stack);
        (foot.from, foot.to, foot.closed, foot.parts.clone())
    };
    let is_cut = |port: &Port| {
        port.is_over(ends) || (port.level < starts && port.level > ends && made.parts(port, first))
    };
    let to = (!made.ports.iter().any(is_cut)).then(|| mm(-ends));
    let (closed, level, port) = made.end();
    let known = (mm(-starts), to, closed, made.parts_of(0..first, false));
    same("tapped", &of(&stacks[0]), &known)?;
    let is_it = match end {
        HoleEnd::Closed { at } => (made.ends_at(at) - level).abs() < 1e-5,
        HoleEnd::Open { at, into } => {
            let surface = &part.description.faces[into as usize - 1].surface;
            let next = made.lengths.get(first + 1);
            let is_into = match (port, surface) {
                (Some(port), Surface::Cylinder { radius, .. }) => mm(*radius) == mm(port.radius),
                (Some(_), _) => false,
                // Straight on, by a taper, or by a flat.
                (None, Surface::Cone { .. }) => next.is_some_and(|next| next.from == R),
                (None, _) => part.flats(2, ends).contains(&into),
            };
            (at.mm() + level).abs() < 1e-5 && is_into
        }
    };
    if !is_it {
        return Err(format!("{end:?}, and it's {level} into {port:?}"));
    }
    if made.ledge.is_some() {
        return Ok(());
    }
    // Listed by any other of its walls, or by all of them, it's the same hole, if it's a joint.
    let walls = part.rounds_down(AT, R).into_iter();
    let walls: Vec<Wall> = walls.map(|face| wall(1, face)).collect();
    let listed = walls.iter().map(|&wall| Entry::Walls(vec![wall]));
    for listed in listed.chain([Entry::Feature(walls.clone())]) {
        match read(listed.clone()) {
            Ok(stacks) => same(&format!("by {listed:?}"), &of(&stacks[0]), &known)?,
            Err(reading) => {
                let by_all = matches!(listed, Entry::Feature(_));
                let is_let = is_refused(&reading, Side::Head);
                if by_all || made.ports.is_empty() || !is_let {
                    return Err(format!("by {listed:?}: {:?}", reading.faults));
                }
            }
        }
    }
    Ok(())
}

/// `got` is that the hole is closed at `side`, by its bottom; or that it's refused at the head's
/// side, where an edge above its wall is broken.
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
    let foot = *made.levels().last().unwrap();
    let surface = &part.description.faces[face as usize - 1].surface;
    let is_it = match made.bottom {
        Bottom::Flat | Bottom::Step => part.flats(2, foot).contains(&face),
        Bottom::Ball => matches!(surface, Surface::Sphere { .. }),
        _ => matches!(surface, Surface::Cone { .. }),
    };
    if at == side && is_it {
        Ok(())
    } else {
        Err(format!(
            "closed at {side:?} by a face at {foot}: {faults:?}, {surface:?}"
        ))
    }
}

/// `made`, read as a plate clamped on a nut `across` wide, by its wall's first length.
fn as_clamped(made: &Made, lid: &Part, part: &Part, across: f64) -> Result<(), String> {
    let first = made.first();
    let Some(highest) = highest(part) else {
        return Err("it has no wall".to_owned());
    };
    let walls = [(lid.round(AT, 4.5), 0), (highest, 1)];
    let entries = walls.map(|(face, body)| Entry::Walls(vec![wall(body, face)]));
    let got = read_across(&[lid, part], &entries, 6.0, 12.0, Some(across));
    if is_shut(made, part, &got)? && made.ledge.is_some() {
        return Ok(());
    }
    let made = &made.bare();
    let starts = made.levels()[first];
    if made.is_opened() {
        let is_open = made.is_whole(0.0, starts);
        return match got {
            Err(reading) if is_refused(&reading, Side::Nut) => Ok(()),
            Err(reading) if !is_open && is_refused(&reading, Side::Head) => Ok(()),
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
    if made.bottom != Bottom::Through {
        let foot = *made.levels().last().unwrap();
        // Short of that, by less than any length.
        if made.is_whole(starts - 0.01, foot + 0.01) && !made.is_hollowed() {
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
    if made.meets() {
        return Ok(());
    }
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
        prop_oneof![1 => Just(0.0), 4 => -3.0..3.0f64, 4 => -12.0..12.0f64],
        prop_oneof![3 => 0.5..3.0f64, 1 => 3.8..5.5f64],
        -1.0..1.0f64,
        way.prop_map(|turns| turns * PI),
        any::<bool>(),
    )
}

/// A ledge, before the length it's in is known: which that is, how far down what room there is, how
/// far across, from which side, and how much of the room there is its roots take.
fn stands() -> impl Strategy<Value = (Index, f64, f64, usize, f64)> {
    let root = prop_oneof![1 => Just(0.0), 2 => 0.0..1.0f64];
    let part = || 0.0..1.0f64;
    (any::<Index>(), part(), part(), 0usize..4, root)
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
        prop::option::weighted(0.3, stands()),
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
            if let Some((which, part, off, side, root)) = ledge {
                let is_long = |n: &usize| {
                    let Turned { long, from, to } = made.lengths[*n];
                    from == to && long > 2.0
                };
                let lengths: Vec<usize> = (0..made.lengths.len()).filter(is_long).collect();
                let n = *lengths.get(which.index(lengths.len().max(1)))?;
                let (long, wide) = (made.lengths[n].long, made.lengths[n].from);
                let room = (long - 2.0) / 2.0;
                let root = mm(root * room.min(wide - 0.2)).mm();
                let root = if root < 0.1 { 0.0 } else { root };
                let down = 0.5 + root + part * 2.0 * (room - root);
                made.ledge = Some(Ledge {
                    top: mm(levels[n] - down).mm(),
                    // From the side to 0.9 short of it, at least, and 2.5 past the axis, at most.
                    off: mm(0.9 - wide + off * (wide + 1.6)).mm(),
                    side,
                    root,
                    wide,
                });
            }
            is_clear(&made).then_some(made)
        })
}

/// Whether nothing of `made` all but touches anything else: a port is off the plate's faces, the
/// ledge, and each edge or bottom it isn't over, and leaves no sliver at one it's over, nor of a
/// flat bottom as near the axis as the wall, and its middle isn't all but level with one; two
/// are clear of each other, or meet by more than a touch, with no ledge; and none takes all of
/// the edge its wall starts at.
fn is_clear(made: &Made) -> bool {
    let levels = made.levels();
    let foot = *levels.last().unwrap();
    let is_clear = |port: &Port| {
        let off_faces = port.top() < -0.5 && port.foot() > -THICK + 0.5;
        // Its side's own seam is level with its middle, and OCCT joins what's nearer than its
        // tolerance for a cut this size, 0.17 of a micrometre: just level with an edge is fine.
        let edges = levels.iter().all(|&at| {
            let off = (port.level - at).abs();
            (off - port.radius).abs() > 0.05 && (off == 0.0 || off > 1e-3)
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
            let off = ledge.root + 0.2;
            port.foot() > ledge.top + off || port.top() < ledge.top - LEDGE - off
        });
        let up = port.level - levels[made.first()];
        let starts = !port.through || port.wide(up) - port.aside.abs() < R;
        let closes = [1.0, -1.0].into_iter().all(|side| {
            let far = libm::hypot(R + side * port.aside.abs(), foot - port.level);
            (far - port.radius).abs() > 0.05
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
    let ports = match &made.ports[..] {
        [a, b] => a.is_clear(b) && !(a.meets(b) && made.ledge.is_some()),
        _ => true,
    };
    // Its flat faces end at its roots, or well before those.
    let ledge = made.ledge.is_none_or(|ledge| {
        let off = ledge.off.abs() - (ledge.wide - ledge.root);
        off.abs() > 0.05
    });
    ports && ledge && made.ports.iter().all(is_clear)
}

#[test]
fn a_port_that_takes_all_of_a_balls_edge_opens_its_hole_though_some_of_it_is_left() {
    // Found at random, one 5.4 deep to its ball's middle, whose foot is 8.8 down, and one 8 deep,
    // whose foot is 11.4 down: the ports' feet are 9.3 and 11.2 down, so the first has taken all
    // of its ball, and the second leaves some of its foot. Each opens at its port's top.
    for (deep, [level, radius, aside], opens) in [
        (5.4, [-5.320_695, 3.967_760, -0.464_939], 1.352_935),
        (8.0, [-7.5, 3.7, 0.1], 3.8),
    ] {
        let made = Made {
            lengths: vec![Turned {
                long: deep,
                from: R,
                to: R,
            }],
            bottom: Bottom::Ball,
            ports: vec![Port {
                level,
                radius,
                aside,
                way: FRAC_PI_2,
                through: true,
            }],
            ledge: None,
        };
        let (closed, level, _) = made.end();
        assert!(!closed && (level + opens).abs() < 1e-9, "{level}");
        judge(&made, &made.build().unwrap(), 16.0).unwrap();
    }
}

#[test]
fn a_hole_whose_end_a_port_is_level_with_or_all_but_is_closed() {
    // Found at random, the port's middle 0.133 of a micrometre off the hole's end: nearer than
    // OCCT tells apart in a cut this size, so what's left of the hole's edge ends off its own
    // circle, at the port's seam. The port takes 1.6 of its 21.4 round at two places, so the cone
    // it goes on by still closes it, 20.5 down; it's whole to the port's top.
    let lid = bar(0.0, 10.0, 4.5);
    for off in [-0.01, -0.000_133, 0.0, 0.000_133, 0.01] {
        let made = Made {
            lengths: vec![Turned {
                long: 20.5,
                from: R,
                to: R,
            }],
            bottom: Bottom::Neck,
            ports: vec![Port {
                level: -20.5 + off,
                radius: 0.770_853,
                aside: -1.073_044,
                way: FRAC_PI_2,
                through: true,
            }],
            ledge: None,
        };
        let part = made.build().unwrap();
        let walls = [
            wall(0, lid.round(AT, 4.5)),
            wall(1, highest(&part).unwrap()),
        ];
        let entries = walls.map(|wall| Entry::Walls(vec![wall]));
        let parts = [&lid, &part];
        let stacks = read_across(&parts, &entries, 8.0, 12.0, None).unwrap();
        let foot = tapped(&stacks[0]);
        let ((whole, _), end) = (whole_to(&parts, foot), end_of(&parts, foot));
        // To the micrometre, since those two aren't cut nearer than that.
        let is_near = |at: Length, want: f64| (at.mm() - want).abs() < 1e-3;
        assert!(is_near(whole, 19.729_147 - off), "{off}: {whole:?}");
        let is_it = matches!(end, HoleEnd::Closed { at } if is_near(at, 20.5));
        assert!(is_it, "{off}: {end:?}");
        let got = read_across(&parts, &entries, 6.0, 12.0, Some(16.0));
        is_closed(&made, &part, got, Side::Nut).unwrap();
    }
}

#[test]
fn a_port_level_with_a_reliefs_end_or_all_but_lets_a_nut_in_to_its_floor() {
    // The same port at the end of a relief 14 across, 10 to 20.5 down, that narrows from there to
    // 9 by 24 and goes on so. It breaks the edge the cone starts at, so the relief ends unevenly;
    // but the cone doesn't stand partway in the relief, though what's left of that edge ends off
    // its circle, and a nut 8.6 across goes in past it to the relief's floor.
    let lid = bar(0.0, 10.0, 4.5);
    let length = |long: f64, from: f64, to: f64| Turned { long, from, to };
    for off in [-0.01, -0.000_133, 0.0, 0.000_133, 0.01] {
        let made = Made {
            lengths: vec![
                length(10.0, R, R),
                length(10.5, 7.0, 7.0),
                length(3.5, 7.0, 4.5),
                length(16.0, 4.5, 4.5),
            ],
            bottom: Bottom::Through,
            ports: vec![Port {
                level: -20.5 + off,
                radius: 0.770_853,
                aside: -1.073_044,
                way: FRAC_PI_2,
                through: true,
            }],
            ledge: None,
        };
        let part = made.build().unwrap();
        let walls = [
            wall(0, lid.round(AT, 4.5)),
            wall(1, highest(&part).unwrap()),
        ];
        let entries = walls.map(|wall| Entry::Walls(vec![wall]));
        let stacks = read_across(&[&lid, &part], &entries, 6.0, 12.0, Some(8.6)).unwrap();
        let Foot::Nut(nut) = &stacks[0].foot else {
            panic!("{:?}", stacks[0].foot)
        };
        let known = (part.flat(2, -10.0), mm(2.0 * R));
        assert_eq!((nut.face, nut.inner), known, "{off}");
    }
}

#[test]
fn two_ports_that_meet_may_take_all_of_a_holes_wall() {
    // Found at random: neither takes all of it, and between them they do.
    let port = |level: f64, radius: f64, aside: f64, way: f64| Port {
        level,
        radius,
        aside,
        way,
        through: true,
    };
    let length = |long: f64, from: f64, to: f64| Turned { long, from, to };
    for (lengths, ports) in [
        (
            vec![length(5.1, 4.5, 4.5), length(3.9, R, R)],
            [
                port(-6.115_768, 4.095_875, 1.774_981, 1.271_602),
                port(-6.043_433, 4.616_008, 1.671_1, 3.657_987),
            ],
        ),
        (
            vec![length(5.1, 4.0, 5.0), length(4.3, R, R)],
            [
                port(-6.556_56, 4.828_776, 1.258_5, 3.546_59),
                port(-9.513_999, 5.067_552, 1.842_293, 6.111_549),
            ],
        ),
    ] {
        let made = |ports: &[Port]| Made {
            lengths: lengths.clone(),
            bottom: Bottom::Step,
            ports: ports.to_vec(),
            ledge: None,
        };
        let both = made(&ports);
        let part = both.build().unwrap();
        assert!(!both.is_walled() && highest(&part).is_none(), "{both:?}");
        judge(&both, &part, 16.0).unwrap();
        for port in ports {
            let one = made(&[port]);
            let part = one.build().unwrap();
            assert!(one.is_walled() && highest(&part).is_some(), "{one:?}");
        }
    }
}

#[test]
fn a_body_whose_wall_still_stands_in_a_port_is_turned_away() {
    // Found at random: its wall ends 10.1 down, a port 1 across over that end, and another 9.7
    // across takes the foot of its ball, 16.6 lower. With the lower one cut first, OCCT misses
    // that the upper crosses the wall, and gives all of the wall back: a reading of that has its
    // thread whole past the port. With the upper alone the wall is cut, and whole to its top.
    let length = |long: f64, from: f64, to: f64| Turned { long, from, to };
    let port = |level: f64, radius: f64, aside: f64, way: f64| Port {
        level,
        radius,
        aside,
        way,
        through: true,
    };
    let over = port(
        -9.809_826_692_733_694,
        0.515_914_187_898_333_7,
        -0.842_135_914_118_102_3,
        PI,
    );
    let mut made = Made {
        lengths: vec![
            length(3.1, 7.0, R),
            length(1.5, 5.0, 5.0),
            length(5.5, R, R),
            length(4.3, 4.5, R),
            length(4.0, R, R),
        ],
        bottom: Bottom::Ball,
        ports: vec![over],
        ledge: None,
    };
    judge(&made, &made.build().unwrap(), 16.0).unwrap();
    let low = port(
        -26.374_001_884_738_234,
        4.856_576_947_196_201,
        1.644_580_956_784_310_6,
        1.5 * PI,
    );
    made.ports = vec![low, over];
    assert!(made.build().is_none());
}

#[test]
fn a_hole_that_ends_in_a_ball_across_a_port_reads_short_by_a_hair_at_most() {
    // Found at random: its wall ends 8.8 down in half a ball, and a port 7.6 across, its middle
    // 0.0743 over that end, cuts both. OCCT ends the two cuts together, 0.0248 up the wall,
    // where it's 0.00009 from the ball, and so the hole ends there: the safe way.
    let made = Made {
        lengths: vec![
            Turned {
                long: 3.9,
                from: 7.0,
                to: 6.0,
            },
            Turned {
                long: 4.9,
                from: R,
                to: R,
            },
        ],
        bottom: Bottom::Ball,
        ports: vec![Port {
            level: -8.725_741_845_320_757,
            radius: 3.808_900_551_907_533_4,
            aside: -1.514_599_340_697_014_4,
            way: 1.5 * PI,
            through: true,
        }],
        ledge: None,
    };
    judge(&made, &made.build().unwrap(), 16.0).unwrap();
}

#[test]
fn a_reading_that_no_hole_has_is_caught() {
    // One 20.5 deep to a flat bottom, whole all the way: said to be closed anywhere else, in the
    // hole or in the body under it, or to open past that.
    let made = Made {
        lengths: vec![Turned {
            long: 20.5,
            from: R,
            to: R,
        }],
        bottom: Bottom::Flat,
        ports: vec![],
        ledge: None,
    };
    let holds = |whole: f64, end: HoleEnd| made.holds(mm(whole), end);
    let closed = |at: f64| HoleEnd::Closed { at: mm(at) };
    let open = |at: f64| HoleEnd::Open {
        at: mm(at),
        into: 1,
    };
    holds(20.5, closed(20.5)).unwrap();
    for (whole, end) in [
        (20.5, closed(20.0)),
        (20.5, closed(20.51)),
        (20.5, closed(25.5)),
        (20.5, open(20.51)),
        (15.0, open(3.0)),
        (20.51, closed(20.5)),
    ] {
        assert!(holds(whole, end).is_err(), "{whole}, {end:?}");
    }
    // To the ball it ends in instead, it may read up to 0.026 short, and to a flat never.
    let round = Made {
        bottom: Bottom::Ball,
        ..made.clone()
    };
    for (at, is_held) in [(20.5, true), (20.48, true), (20.47, false), (20.52, false)] {
        let held = round.holds(mm(20.4), closed(at));
        assert_eq!(held.is_ok(), is_held, "{at}: {held:?}");
    }
    assert!(holds(20.4, closed(20.48)).is_err());
    // It's closed by that flat on the nut's side, and by nothing else.
    let stands = |made: &Made, level: f64, side: Side| {
        let flat = Surface::Plane {
            normal: [0.0, 0.0, 1.0],
            location: [AT[0], AT[1], level],
        };
        made.stands(&flat, side)
    };
    assert!(stands(&made, -20.5, Side::Nut));
    for (level, side) in [
        (-20.0, Side::Nut),
        (-21.0, Side::Nut),
        (0.0, Side::Nut),
        (-20.5, Side::Head),
    ] {
        assert!(!stands(&made, level, side), "{level}, {side:?}");
    }
    // Relieved 14 across from 10 down, a port 9 across takes all of that flat that's nearer the
    // axis than 4.5, and what's left is in no screw's way. A ledge that comes no nearer than 5
    // does stand in the relief, and one in the wall in that, from either side.
    let ledge = |off: f64, wide: f64| {
        Some(Ledge {
            top: -12.0,
            off,
            side: 0,
            root: 0.0,
            wide,
        })
    };
    let straight = |long: f64, wide: f64| Turned {
        long,
        from: wide,
        to: wide,
    };
    let relieved = Made {
        lengths: vec![straight(10.0, R), straight(10.5, 7.0)],
        ports: vec![Port {
            level: -20.5,
            radius: 4.5,
            aside: 0.0,
            way: 0.0,
            through: true,
        }],
        ledge: ledge(-5.0, 7.0),
        ..made.clone()
    };
    assert!(!stands(&relieved, -20.5, Side::Nut));
    // Its level as a face has it, too, a rounding over.
    assert!(stands(&relieved, -12.0, Side::Nut) && stands(&relieved, -12.0 + 1e-12, Side::Nut));
    let ledged = Made {
        ledge: ledge(1.0, R),
        ..made
    };
    assert!(stands(&ledged, -12.0, Side::Nut));
    assert!(stands(&ledged, -13.0, Side::Head));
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
