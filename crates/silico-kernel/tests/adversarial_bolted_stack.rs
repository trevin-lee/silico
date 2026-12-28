//! break-it: a bolted joint's holes read off finished bodies (`silico_core::bolted::stack`
//! and `reach`), and `Op::NearestFaces`, which their reach is measured by. The same three
//! bodies a thousand ways up, a kilometre out, and with every axis run backward;
//! two axes a hair either side of parallel; clearances and offsets at random, judged against
//! the least a screw can miss by, worked out another way; walls that aren't there, twice, or
//! in no plate; two holes that just touch, in every direction; a thin shim's neighbours out to a
//! kilometre; holes that end in broken edges, or in several lengths, a thousand ways up; a
//! wall's pieces with their axes run opposite ways; descriptions and topologies with
//! their numbers and lengths spoilt; two hundred screws; a hole drilled across another; and lines
//! inside a box at random. Every expected value is by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use proptest::prelude::*;

use super::bolted_parts::{
    AT, Part, about, bar, bar_of, bodies, cone, cornered, halved, hole_part, mm, one, reaches,
    read, rod, tapped, thicknesses, wall, whole,
};
use silico_core::bolted::hole::{Bodies, Body, Hole, HolePart, Wall};
use silico_core::bolted::reach::{Bound, Edges, Reach, clamped, from_axis, neighbours};
use silico_core::bolted::stack::{Cut, Entry, Fault, Foot, HoleEnd, Holes, Reading, Stack, stacks};
use silico_core::document::{Angle, Length};
use silico_kernel::{Primitive, make, make_faces, nearest_faces, prism, translate};
use silico_protocol::vec3::{dot, norm, sub};
use silico_protocol::{
    Axis, AxisLine, Curve, Description, EdgeCurve, FaceRegions, Region, SketchPlane, Surface,
    Topology,
};

/// What's read of a body: no shape, so it can be moved, or spoilt, as nothing a kernel makes
/// could be.
#[derive(Clone)]
struct Seen {
    description: Description,
    topology: Topology,
}

/// A turn, then a move; and whether each line's direction is given the other way round, which
/// says nothing of the line.
#[derive(Clone, Copy)]
struct Motion {
    turn: [[f64; 3]; 3],
    by: [f64; 3],
    backward: bool,
}

const STILL: Motion = Motion {
    turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    by: [0.0; 3],
    backward: false,
};

impl Motion {
    /// The turn of the quaternion (w, x, y, z).
    fn turned([w, x, y, z]: [f64; 4]) -> Motion {
        let of = 2.0 / (w * w + x * x + y * y + z * z);
        let turn = [
            [
                1.0 - of * (y * y + z * z),
                of * (x * y - w * z),
                of * (x * z + w * y),
            ],
            [
                of * (x * y + w * z),
                1.0 - of * (x * x + z * z),
                of * (y * z - w * x),
            ],
            [
                of * (x * z - w * y),
                of * (y * z + w * x),
                1.0 - of * (x * x + y * y),
            ],
        ];
        Motion { turn, ..STILL }
    }

    fn direction(&self, d: [f64; 3]) -> [f64; 3] {
        self.turn.map(|row| dot(row, d))
    }

    fn point(&self, p: [f64; 3]) -> [f64; 3] {
        let turned = self.direction(p);
        [0, 1, 2].map(|i| turned[i] + self.by[i])
    }

    fn line(&self, axis: &mut Axis) {
        axis.origin = self.point(axis.origin);
        axis.direction = self.direction(axis.direction);
        if self.backward {
            axis.direction = axis.direction.map(|c| -c);
        }
    }
}

impl Seen {
    fn of(part: &Part) -> Seen {
        Seen {
            description: part.description.clone(),
            topology: part.topology.clone(),
        }
    }

    fn moved(mut self, motion: &Motion) -> Seen {
        for face in &mut self.description.faces {
            face.centroid = motion.point(face.centroid);
            match &mut face.surface {
                Surface::Plane { normal, location } => {
                    *normal = motion.direction(*normal);
                    *location = motion.point(*location);
                }
                Surface::Cone {
                    axis, half_angle, ..
                } => {
                    motion.line(axis);
                    if motion.backward {
                        *half_angle = -*half_angle;
                    }
                }
                Surface::Cylinder { axis, .. }
                | Surface::Sphere { axis, .. }
                | Surface::Torus { axis, .. } => motion.line(axis),
                _ => {}
            }
        }
        for edge in &mut self.description.edges {
            for point in [&mut edge.start, &mut edge.end, &mut edge.middle] {
                *point = motion.point(*point);
            }
            if let EdgeCurve::Circle { axis, .. } | EdgeCurve::Ellipse { axis, .. } =
                &mut edge.curve
            {
                motion.line(axis);
            }
        }
        for vertex in &mut self.description.vertices {
            *vertex = motion.point(*vertex);
        }
        self
    }

    fn body(&self) -> Body<'_> {
        Body {
            description: &self.description,
            topology: &self.topology,
        }
    }
}

fn seen_bodies(seen: &[Seen]) -> Bodies<'_> {
    Bodies::of(seen.iter().map(Seen::body))
}

/// The screws of `diameter` through one wall of each of `seen`, their heads and nuts half as
/// wide again.
fn screws(
    seen: &[Seen],
    walls: &[u32],
    diameter: Length,
    tapped: bool,
) -> Result<Vec<Stack>, Reading> {
    let entries = (0..).zip(walls);
    let entries = entries.map(|(b, &f)| Entry::Walls(vec![wall(b, f)]));
    let entries: Vec<Entry> = entries.collect();
    let across = diameter.nm().saturating_mul(3) / 2;
    let across = Length::from_nm(across);
    let holes = Holes {
        entries: &entries,
        diameter,
        head: across,
        nut: (!tapped).then_some(across),
    };
    whole(stacks(&seen_bodies(seen), &holes))
}

/// A cap screw's cover 20 thick, sunk ⌀18 to leave 13.6 under the head, a shim 2.5 thick, and
/// a base tapped ⌀8.5, 22 deep to a drill's point 2 high, its mouth chamfered 1 by 45°; the
/// base's top at z = 0. Each with its wall.
fn sunk_shimmed_and_tapped() -> ([Part; 3], [u32; 3]) {
    let cover = bar(2.5, 22.5, 5.5).bored(AT, 9.0, 16.1, 23.0);
    let shim = bar(0.0, 2.5, 5.5);
    let base = Part::block([0.0, 0.0, -30.0], [60.0, 40.0, 30.0])
        .bored(AT, 4.25, -22.0, 1.0)
        .less(&cone(AT, (-24.0, 0.0), (-22.0, 4.25)))
        .less(&cone(AT, (-1.0, 4.25), (0.0, 5.25)));
    let walls = [
        cover.round(AT, 5.5),
        shim.round(AT, 5.5),
        base.round(AT, 4.25),
    ];
    ([cover, shim, base], walls)
}

/// What's read of a tapped hole that isn't of where it is: how far its wall goes, what cuts it,
/// what ends it, the parts before it, and its faces and edges.
#[derive(Debug, Clone, PartialEq)]
struct Ended {
    lengths: (Length, Option<Length>),
    cuts: [Vec<Cut>; 2],
    closed: bool,
    parts: Vec<HolePart>,
    hole: [Vec<u32>; 3],
}

/// The screw's hole in `base`'s wall `its`, under `lid`, or what keeps it from being one.
fn ended(seen: &[Seen], walls: &[u32]) -> Result<Ended, Vec<Fault>> {
    let read = screws(seen, walls, mm(8.0), true).map_err(|reading| reading.faults)?;
    let foot = tapped(&read[0]);
    let hole = foot.hole.clone();
    Ok(Ended {
        lengths: (foot.from, foot.to),
        cuts: [&foot.cuts, &foot.far].map(Clone::clone),
        closed: foot.closed,
        parts: foot.parts.clone(),
        hole: [hole.own, hole.opens, hole.toe],
    })
}

/// How thick a clamped plate is, and its hole's parts.
type Through = (Length, [Vec<HolePart>; 2]);

/// The same hole with the base clamped on a nut: how thick it is, and its parts.
fn clamped_there(seen: &[Seen], walls: &[u32]) -> Result<Through, Vec<Fault>> {
    let read = screws(seen, walls, mm(6.0), false).map_err(|reading| reading.faults)?;
    let base = &read[0].plates[1];
    Ok((base.thickness, base.parts.clone()))
}

/// Blocks under a lid whose underside is z = 0, each tapped 6.8 across and with a wall of the
/// hole, or one with a slot's end there; and whether each is closed, if a screw goes in it.
fn unevenly_ended() -> Vec<(Part, u32, Option<bool>)> {
    let block = || Part::block([0.0, 0.0, -40.0], [60.0, 40.0, 40.0]);
    let drill = |deep: f64| Part::rod([20.0, 20.0, 1.0], [20.0, 20.0, -deep], 3.4);
    let along = |z: f64, radius: f64| rod([-1.0, 20.0, z], [61.0, 20.0, z], radius);
    let blind = |deep: f64| block().less(&drill(deep).shape);
    // A flat bottom 30° off square, a slot taking its nearer side as far as x = 19.
    let low = |x: f64| -16.0 - (x - 16.6) * 3f64.sqrt() / 3.0;
    let corners = [
        [0.0, -60.0],
        [40.0, -60.0],
        [40.0, low(40.0)],
        [0.0, low(0.0)],
    ];
    let sides = (0..4).map(|n| Curve::Line {
        start: corners[n],
        end: corners[(n + 1) % 4],
    });
    let region = Region {
        outer: sides.collect(),
        holes: vec![],
    };
    let regions = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![region],
    };
    let side = make_faces(&regions).unwrap().shape;
    let under = prism(&side, [0.0; 3], [0.0, 40.0, 0.0]).unwrap().shape;
    let slot = Part::block([5.0, -1.0, -30.0], [14.0, 42.0, 16.0]);
    let tilted = block().less(&drill(25.0).less(&under).shape);
    let tilted = tilted.less(&slot.shape);
    // An oil hole across a flat bottom; a port 10 across, so that the wall's in two lengths; a
    // relief round it, the length past that listed; and a slot with a lip under it.
    let oiled = blind(16.0).less(&along(-16.0, 1.5));
    let ported = blind(32.0).less(&along(-25.0, 5.0));
    let relieved = blind(25.0).bored(AT, 4.5, -11.0, -8.0);
    let undercut = Part::block([20.0, -1.0, -32.0], [41.0, 42.0, 6.0]);
    let undercut = undercut.and(&Part::block([22.0, -1.0, -41.0], [39.0, 42.0, 11.0]).shape);
    let lipped = blind(41.0).less(&undercut.shape);
    // A slot 6.8 wide and 20 deep, its end about the hole's axis, and the top 2 lower on one
    // side of its middle.
    let cut = drill(20.0).and(&Part::block([20.0, 16.6, -20.0], [15.0, 6.8, 21.0]).shape);
    let step = Part::block([-1.0, 20.0, -2.0], [62.0, 21.0, 3.0]);
    let stepped = block().less(&cut.shape).less(&step.shape);
    // A plate 100 across, a flat milled on it and its back leaning by 1 in 10: seen from the hole,
    // the back's outline, an ellipse's arc, goes more than half a turn to its middle.
    let round = bar_of(
        [20.0, 60.0, -20.0],
        [20.0, 60.0, 0.0],
        50.0,
        [-1.0, 0.0, 0.0],
    );
    let milled = Part::block([-40.0, 0.0, -21.0], [20.0, 120.0, 22.0]);
    let under = rod([26.0, 60.0, -75.0], [20.0, 60.0, -15.0], 100.0);
    let leaning = Part::of(round).less(&milled.shape).less(&under);
    let leaning = leaning.less(&drill(60.0).shape);
    // Relieved 14 across from 10 down to 20, then half a ball as wide with a bore 10 across on
    // through it: and from 21 down all of that on one side of the hole's axis cut away, so two of
    // the ball's edges are arcs in a plane that has the axis in it.
    let ball = make(&Primitive::Sphere { radius: 7.0 }).unwrap();
    let ball = translate(&ball, [20.0, 20.0, -20.0]).unwrap();
    let seated = block()
        .bored(AT, 3.4, -11.0, 1.0)
        .bored(AT, 7.0, -20.0, -10.0)
        .less(&ball.shape)
        .bored(AT, 5.0, -41.0, -20.0)
        .less(&Part::block([20.0, -1.0, -41.0], [41.0, 42.0, 20.0]).shape);
    // The nearest the lid of its lengths, or the farthest from it.
    let length = |part: &Part, is_first: bool| {
        let up = |face: &u32| part.description.faces[*face as usize - 1].centroid[2];
        let mut walls = part.rounds(AT, 3.4);
        walls.sort_by(|a, b| up(b).total_cmp(&up(a)));
        if is_first {
            walls[0]
        } else {
            walls[walls.len() - 1]
        }
    };
    [
        (tilted, true, Some(true)),
        (oiled, true, Some(true)),
        (ported, true, Some(false)),
        (relieved, false, Some(false)),
        (lipped, true, Some(false)),
        (stepped, true, None),
        (leaning, true, Some(false)),
        (seated, true, Some(false)),
    ]
    .map(|(part, is_first, closed)| {
        let its = length(&part, is_first);
        (part, its, closed)
    })
    .into()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Nor is a hole that ends in a broken edge, or is in several lengths.
    #[test]
    fn an_uneven_end_reads_the_same_whichever_way_up_it_is(
        turn in prop::array::uniform4(-1.0f64..1.0),
        by in prop::array::uniform3(prop_oneof![Just(0.0), -1e6..1e6f64, -100.0..100.0f64]),
        backward in prop::array::uniform2(any::<bool>()),
    ) {
        prop_assume!(turn.iter().map(|c| c * c).sum::<f64>() > 0.01);
        type Still = (Result<Ended, Vec<Fault>>, Result<Through, Vec<Fault>>);
        type Made = (Seen, u32, Vec<(Seen, u32, Still)>);
        thread_local! {
            static MADE: Made = {
                let lid = bar(0.0, 10.0, 4.5);
                let over = lid.round(AT, 4.5);
                let lid = Seen::of(&lid);
                let bases = unevenly_ended().into_iter().map(|(base, its, closed)| {
                    let base = Seen::of(&base);
                    let seen = [lid.clone(), base.clone()];
                    let still = ended(&seen, &[over, its]);
                    let is_closed = still.as_ref().ok().map(|ended| ended.closed);
                    assert_eq!(is_closed, closed, "{still:?}");
                    let clamped = clamped_there(&seen, &[over, its]);
                    (base, its, (still, clamped))
                });
                let bases = bases.collect();
                (lid, over, bases)
            };
        }
        MADE.with(|(lid, over, bases)| {
            let motion = Motion { by, ..Motion::turned(turn) };
            let [lid_back, base_back] = backward;
            let lid = lid.clone().moved(&Motion { backward: lid_back, ..motion });
            for (base, its, still) in bases {
                let base = base.clone().moved(&Motion { backward: base_back, ..motion });
                let seen = [lid.clone(), base];
                let walls = [*over, *its];
                prop_assert_eq!(&(ended(&seen, &walls), clamped_there(&seen, &walls)), still);
            }
            Ok(())
        })?;
    }

    /// Nothing read is of where the bodies are, which way up, or which way OCCT ran a line.
    #[test]
    fn a_stack_reads_the_same_whichever_way_up_it_is(
        turn in prop::array::uniform4(-1.0f64..1.0),
        by in prop::array::uniform3(prop_oneof![Just(0.0), -1e6..1e6f64, -100.0..100.0f64]),
        backward in prop::array::uniform3(any::<bool>()),
    ) {
        prop_assume!(turn.iter().map(|c| c * c).sum::<f64>() > 0.01);
        thread_local! {
            static MADE: ([Part; 3], [u32; 3]) = sunk_shimmed_and_tapped();
        }
        MADE.with(|(parts, walls)| {
            let motion = Motion { by, ..Motion::turned(turn) };
            let seen: Vec<Seen> = parts
                .iter()
                .zip(backward)
                .map(|(part, backward)| Seen::of(part).moved(&Motion { backward, ..motion }))
                .collect();
            let read = screws(&seen, walls, mm(10.0), true).unwrap();
            let [stack] = read.as_slice() else { panic!("{read:?}") };
            prop_assert_eq!(thicknesses(stack), [mm(13.6), mm(2.5)]);
            prop_assert_eq!(stack.head.inner, mm(11.0));
            prop_assert_eq!(stack.head.room, Some(mm(18.0)));
            prop_assert_eq!(&stack.head.parts, &[hole_part(18.0, 18.0, 6.4)]);
            // Each place's last bits are the coordinates' own.
            let near = |got: [f64; 3], want: [f64; 3]| norm(sub(got, want)) < 1e-8;
            prop_assert!(near(stack.out, motion.direction([0.0, 0.0, 1.0])));
            prop_assert!(near(stack.head.center, motion.point([20.0, 20.0, 16.1])));
            let tapped = tapped(stack);
            prop_assert_eq!((tapped.from, tapped.to), (mm(1.0), Some(mm(22.0))));
            prop_assert_eq!(&tapped.parts, &[hole_part(8.5, 10.5, 1.0)]);
            prop_assert_eq!(tapped.end(&[]), Some(HoleEnd::Closed { at: mm(22.0) }));
            prop_assert!(tapped.cuts.is_empty());
            // A grip of 16.1. Screws 50 and 30 long, threaded for 26: one's thread starts at
            // 7.9, and the wall ends at 22; the other's starts above it, so the thread takes
            // it from the chamfer's foot, at 1, to its tip, at 13.9.
            let engaged = |length| stack.engaged(mm(22.0), mm(length), mm(26.0), mm(0.0));
            prop_assert_eq!(engaged(50.0), Some(mm(14.1)));
            prop_assert_eq!(engaged(30.0), Some(mm(12.9)));
            let edges = Edges::of(&seen_bodies(&seen), tapped, &[]).unwrap();
            prop_assert!(edges.curved.is_empty());
            let reach = edges.reach(&[]).unwrap();
            prop_assert_eq!((reach.edge, reach.width), (mm(20.0), mm(40.0)));
            // Each hole read from its wall alone is the one its screw goes through, as long as
            // the plates are thick; and the base's, from its chamfer to its point.
            let bodies = seen_bodies(&seen);
            for (hole, long) in stack.holes().zip([20.0, 2.5, 24.0]) {
                let alone = bodies.hole(hole.wall);
                prop_assert_eq!(alone.as_ref(), Some(hole));
                prop_assert_eq!(Length::rounded(norm(sub(hole.ends[1], hole.ends[0]))), Some(mm(long)));
            }
            Ok(())
        })?;
    }

    /// Three plates with one hole each, moved at random and all turned together: a straight
    /// screw goes through where some place is within every hole's clearance, and by how much
    /// the best place misses is a minimum found by search.
    #[test]
    fn a_screw_goes_through_where_one_place_is_in_every_clearance(
        offsets in prop::array::uniform3(prop::array::uniform2(-1.0f64..1.0)),
        turn in prop::array::uniform4(-1.0f64..1.0),
    ) {
        prop_assume!(turn.iter().map(|c| c * c).sum::<f64>() > 0.01);
        let turned = Motion::turned(turn);
        thread_local! {
            static PLATES: ([Part; 3], [u32; 3]) = {
                let radii = [5.5, 5.25, 5.9];
                let parts = [bar(20.0, 30.0, radii[0]), bar(10.0, 20.0, radii[1]), bar(0.0, 10.0, radii[2])];
                let walls = [0, 1, 2].map(|i| parts[i].round(AT, radii[i]));
                (parts, walls)
            };
        }
        // How far off its axis each lets a screw 10 across stand.
        let loose = [0.5, 0.25, 0.9];
        let far = |a: [f64; 2], b: [f64; 2]| {
            let (x, y) = (a[0] - b[0], a[1] - b[1]);
            (x * x + y * y).sqrt()
        };
        let misses: Vec<f64> = [1, 2]
            .map(|i| far(offsets[0], offsets[i]) - loose[0] - loose[i])
            .to_vec();
        // The farthest a screw at (x, y) is past a hole's clearance: it bends one way
        // alone, so the least of it is found by thirds, across and then along.
        let least = |f: &dyn Fn(f64) -> f64| {
            let (mut low, mut high) = (-1.0, 1.0);
            for _ in 0..60 {
                let third = (high - low) / 3.0;
                if f(low + third) < f(high - third) { high -= third } else { low += third }
            }
            f((low + high) / 2.0)
        };
        let past = |x: f64, y: f64| {
            let each = offsets.iter().zip(loose).map(|(o, loose)| far(*o, [x, y]) - loose);
            each.fold(f64::NEG_INFINITY, f64::max)
        };
        let best = least(&|x| least(&|y| past(x, y)));
        // Not so near either line that a nanometre or the search decides.
        prop_assume!(misses.iter().chain([&best]).all(|miss| miss.abs() > 1e-5));
        PLATES.with(|(parts, walls)| {
            let seen: Vec<Seen> = parts
                .iter()
                .zip(offsets)
                .map(|(part, [x, y])| {
                    let by = turned.direction([x, y, 0.0]);
                    Seen::of(part).moved(&Motion { by, ..turned })
                })
                .collect();
            let read = screws(&seen, walls, mm(10.0), false);
            let alone: Vec<Wall> = (1..).zip(&misses)
                .filter(|(_, miss)| **miss > 0.0)
                .map(|(i, _)| wall(i, walls[i]))
                .collect();
            if !alone.is_empty() {
                let faults = read.unwrap_err().faults;
                let named: Vec<Wall> = faults
                    .iter()
                    .filter_map(|fault| match fault {
                        Fault::NoPartner { wall, among: 0, nearest: Some(_) } => Some(*wall),
                        _ => None,
                    })
                    .collect();
                prop_assert_eq!(named.len(), faults.len(), "{:?}", faults);
                prop_assert_eq!(named, alone);
            } else if best > 0.0 {
                let all = (0..).zip(walls).map(|(b, &f)| wall(b, f)).collect();
                prop_assert_eq!(read.unwrap_err().faults, [Fault::NoPlace(all)]);
            } else {
                prop_assert_eq!(thicknesses(&read.unwrap()[0]), [mm(10.0); 3]);
            }
            Ok(())
        })?;
    }

    /// A description or a topology no kernel would send, a number or a list of it spoilt at a
    /// time: read or refused, and never a panic or a loop.
    #[test]
    fn spoilt_bodies_are_read_or_refused(
        spoilt in prop::collection::vec((any::<prop::sample::Index>(), 0usize..12, 0usize..3), 1..6),
        diameter in prop_oneof![Just(10_000_000), Just(0), Just(i64::MIN), Just(i64::MAX)],
        holds in any::<bool>(),
    ) {
        thread_local! {
            static MADE: ([Part; 3], [u32; 3]) = sunk_shimmed_and_tapped();
        }
        MADE.with(|(parts, walls)| {
            let mut seen: Vec<Seen> = parts.iter().map(Seen::of).collect();
            for (at, how, body) in &spoilt {
                spoil(&mut seen[*body], at, *how);
            }
            let bodies = seen_bodies(&seen);
            let every: Vec<Hole> = seen
                .iter()
                .enumerate()
                .flat_map(|(body, part)| {
                    let faces = 0..=part.description.faces.len() as u32 + 1;
                    faces.filter_map(|face| bodies.hole(wall(body, face))).collect::<Vec<Hole>>()
                })
                .collect();
            for hole in &every {
                neighbours(hole, &every);
            }
            if let Ok(read) = screws(&seen, walls, Length::from_nm(diameter), holds) {
                let holes: Vec<&Hole> = read.iter().flat_map(Stack::holes).collect();
                for stack in &read {
                    for plate in &stack.plates {
                        from_axis(plate, &neighbours(&plate.hole, holes.iter().copied()));
                    }
                    let Foot::Tapped(tapped) = &stack.foot else { continue };
                    let beside = neighbours(&tapped.hole, holes.iter().copied());
                    if let Some(edges) = Edges::of(&bodies, tapped, &beside) {
                        edges.reach(&vec![(f64::MAX, [0.0; 3]); edges.curved.len()]);
                    }
                    let huge = Length::from_nm(i64::MAX);
                    let far = vec![f64::MAX; tapped.asks().len()];
                    tapped.whole_to(&far);
                    tapped.end(&far);
                    stack.engaged(huge, huge, Length::from_nm(i64::MIN), huge);
                }
            }
        });
    }

    /// A line inside a box is nearest it at one of its ends, on the side that end is nearest.
    #[test]
    fn a_line_inside_a_box_is_nearest_the_side_one_of_its_ends_is(
        size in prop::array::uniform3(prop_oneof![0.01..1.0f64, 1.0..1000.0f64]),
        from in prop::array::uniform3(0.0..=1.0f64),
        to in prop::array::uniform3(0.0..=1.0f64),
    ) {
        let place = |part: [f64; 3]| [0, 1, 2].map(|i| part[i] * size[i]);
        let (from, to) = (place(from), place(to));
        prop_assume!(norm(sub(from, to)) > 1e-6);
        let [dx, dy, dz] = size;
        let block = make(&Primitive::Box { dx, dy, dz }).unwrap();
        let line = AxisLine { from, to, except: vec![] };
        let near = nearest_faces(&block, &[line]).unwrap()[0].unwrap();
        let ways = [from, to].map(|end| {
            [0, 1, 2].map(|i| end[i].min(size[i] - end[i])).into_iter().fold(f64::INFINITY, f64::min)
        });
        let least = ways[0].min(ways[1]).max(0.0);
        prop_assert!((near.distance - least).abs() < 1e-9, "{near:?} against {least}");
        // Where it's nearest is on the box.
        let on = [0, 1, 2].iter().any(|&i| {
            near.at[i].abs() < 1e-7 || (near.at[i] - size[i]).abs() < 1e-7
        });
        prop_assert!(on, "{near:?}");
    }
}

/// Every number of a description the holes are read from.
fn numbers(description: &mut Description) -> Vec<&mut f64> {
    let mut all: Vec<&mut f64> = Vec::new();
    for face in &mut description.faces {
        all.extend(&mut face.centroid);
        match &mut face.surface {
            Surface::Plane { normal, location } => all.extend(normal.iter_mut().chain(location)),
            Surface::Cylinder { axis, radius } => {
                all.extend(axis.origin.iter_mut().chain(&mut axis.direction));
                all.push(radius);
            }
            Surface::Cone {
                axis,
                radius,
                half_angle,
            } => {
                all.extend(axis.origin.iter_mut().chain(&mut axis.direction));
                all.extend([radius, half_angle]);
            }
            _ => {}
        }
    }
    for edge in &mut description.edges {
        let ends = edge.start.iter_mut().chain(&mut edge.end);
        all.extend(ends.chain(&mut edge.middle));
        if let EdgeCurve::Circle { axis, radius } = &mut edge.curve {
            all.extend(axis.origin.iter_mut().chain(&mut axis.direction));
            all.push(radius);
        }
    }
    all
}

/// One thing of `seen` made what no kernel would send, the thing by `at`.
fn spoil(seen: &mut Seen, at: &prop::sample::Index, how: usize) {
    // `at` among `count`, or 0 of none.
    let pick = |count: usize| if count == 0 { 0 } else { at.index(count) };
    let Topology {
        face_edges,
        outer_edges,
        edge_vertices,
        ..
    } = &mut seen.topology;
    let mut lists: Vec<&mut Vec<u32>> = face_edges.iter_mut().chain(outer_edges).collect();
    match how {
        0..=5 => {
            let hostile = [
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                1e300,
                -1e300,
                0.0,
            ][how];
            let mut numbers = numbers(&mut seen.description);
            let at = pick(numbers.len());
            *numbers[at] = hostile;
        }
        6 | 7 => {
            let hostile = if how == 6 { 0 } else { u32::MAX };
            let at = pick(lists.len());
            if let Some(edge) = lists[at].last_mut() {
                *edge = hostile;
            }
        }
        // An edge of another face's.
        8 => {
            let (from, to) = (pick(lists.len()), pick(lists.len() / 2));
            let edges = lists[from].clone();
            lists[to].extend(edges);
        }
        9 => {
            let to = pick(lists.len());
            lists[to].clear();
        }
        10 => face_edges.truncate(pick(face_edges.len())),
        _ => {
            edge_vertices.truncate(pick(edge_vertices.len()));
            let keep = pick(seen.description.faces.len());
            seen.description.faces.truncate(keep);
        }
    }
}

#[test]
fn two_axes_are_parallel_to_the_nanodegree() {
    // The base turned about a line across it at its top: half a nanodegree is the line.
    let (base, cover) = (bar(-12.0, 0.0, 5.5), bar(0.0, 8.0, 5.5));
    let walls = [cover.round(AT, 5.5), base.round(AT, 5.5)];
    let tilted = |nanodegrees: f64| {
        let turn = nanodegrees * 1e-9 * PI / 180.0;
        // About x through (20, 20, 0): a turn this small moves y by its angle times z alone.
        let motion = Motion {
            turn: [[1.0, 0.0, 0.0], [0.0, 1.0, -turn], [0.0, turn, 1.0]],
            by: [0.0, 0.0, -20.0 * turn],
            backward: false,
        };
        let seen = [Seen::of(&cover), Seen::of(&base).moved(&motion)];
        screws(&seen, &walls, mm(10.0), false)
    };
    assert_eq!(tilted(0.49).unwrap()[0].plates[1].thickness, mm(12.0));
    let off = Fault::NotParallel {
        wall: wall(1, walls[1]),
        to: wall(0, walls[0]),
        angle: Angle::from_ndeg(1),
    };
    assert_eq!(tilted(0.51).unwrap_err().faults, [off]);
}

#[test]
fn two_holes_as_far_apart_as_they_allow_take_a_screw_whichever_way_they_are_apart() {
    // Two ⌀9 for an M8, 1 apart: the one place for it is midway, where the two just touch.
    let parts = [bar(10.0, 20.0, 4.5), bar(0.0, 10.0, 4.5)];
    let walls = parts.each_ref().map(|part| part.round(AT, 4.5));
    for degrees in 0..360 {
        let way = f64::from(degrees).to_radians();
        let by = [libm::cos(way), libm::sin(way), 0.0];
        let moved = Motion { by, ..STILL };
        let seen = [Seen::of(&parts[0]), Seen::of(&parts[1]).moved(&moved)];
        let read = screws(&seen, &walls, mm(8.0), false);
        assert!(read.is_ok(), "{degrees}: {read:?}");
    }
}

#[test]
fn a_thin_plates_holes_are_neighbours_however_far_out_and_whichever_way_up() {
    // Two holes 20 apart through a shim a tenth of a millimetre thick, up to a kilometre out:
    // its two sides are too near each other there for the way between them to say which way a
    // hole runs.
    let next = [40.0, 20.0];
    let shim = bar(0.0, 0.1, 5.5).bored(next, 5.5, -1.0, 1.0);
    let walls = [AT, next].map(|at| wall(0, shim.round(at, 5.5)));
    for n in 0..200 {
        let n = f64::from(n);
        let turned = Motion::turned([1.0, libm::sin(n), libm::cos(3.0 * n), libm::sin(7.0 * n)]);
        for far in [1e2, 1e4, 1e6] {
            let by = [far, -0.7 * far, 0.3 * far];
            let seen = [Seen::of(&shim).moved(&Motion { by, ..turned })];
            let bodies = seen_bodies(&seen);
            let both = walls.map(|wall| bodies.hole(wall).unwrap());
            for (hole, other) in [(0, 1), (1, 0)] {
                let beside = neighbours(&both[hole], &both);
                assert_eq!(beside, [(&both[other], mm(20.0))], "{n} {far}");
            }
        }
    }
}

#[test]
fn a_face_whose_pieces_run_opposite_ways_is_one_all_the_same() {
    // A sunk and chamfered cover and a base tapped to a point, each cut in two along its
    // hole's axis and joined again; then the line of each second piece run backward, as a
    // mirrored half's is.
    let cover =
        bar(0.0, 20.0, 5.5)
            .bored(AT, 9.0, 9.4, 21.0)
            .less(&cone(AT, (19.0, 9.0), (20.0, 10.0)));
    let base = Part::block([0.0, 0.0, -30.0], [60.0, 40.0, 30.0])
        .bored(AT, 4.25, -22.0, 1.0)
        .less(&cone(AT, (-24.0, 0.0), (-22.0, 4.25)))
        .less(&cone(AT, (-1.0, 4.25), (0.0, 5.25)));
    let backward = Motion {
        backward: true,
        ..STILL
    };
    let seen = [&cover, &base].map(|part| {
        let part = halved(part);
        let (forth, back) = (Seen::of(&part), Seen::of(&part).moved(&backward));
        let mut mixed = forth.clone();
        // Two pieces of one round face: the second of them, by its surface's kind and size.
        let mut met: Vec<(std::mem::Discriminant<Surface>, i64)> = Vec::new();
        for (at, face) in forth.description.faces.iter().enumerate() {
            let size = match &face.surface {
                Surface::Cylinder { radius, .. } => *radius,
                Surface::Cone { half_angle, .. } => face.centroid[2] + half_angle.abs(),
                _ => continue,
            };
            let kind = (std::mem::discriminant(&face.surface), mm(size).nm());
            if met.contains(&kind) {
                mixed.description.faces[at] = back.description.faces[at].clone();
            }
            met.push(kind);
        }
        assert!(met.len() > 5, "{met:?}");
        mixed
    });
    let first = |seen: &Seen, radius: f64| {
        let faces = seen.description.faces.iter();
        let mut faces = (1u32..).zip(faces);
        faces
            .find(|(_, face)| about(face, AT, radius))
            .map(|(n, _)| n)
            .unwrap()
    };
    let walls = [first(&seen[0], 5.5), first(&seen[1], 4.25)];
    let read = screws(&seen, &walls, mm(10.0), true).unwrap();
    assert_eq!(thicknesses(&read[0]), [mm(9.4)]);
    let head = &read[0].head;
    assert_eq!((head.inner, head.room), (mm(11.0), Some(mm(18.0))));
    let parts = [hole_part(18.0, 18.0, 9.6), hole_part(18.0, 20.0, 1.0)];
    assert_eq!(head.parts, parts);
    let foot = tapped(&read[0]);
    assert_eq!((foot.from, foot.to), (mm(1.0), Some(mm(22.0))));
    assert_eq!(foot.end(&[]), Some(HoleEnd::Closed { at: mm(22.0) }));
}

#[test]
fn an_arc_run_backward_is_where_it_was() {
    let backward = Motion {
        backward: true,
        ..STILL
    };
    let (plate, base) = (cornered(), bar(-12.0, 0.0, 5.5));
    let walls = [plate.round(AT, 5.5), base.round(AT, 5.5)];
    for motion in [STILL, backward] {
        let seen = [&plate, &base].map(|part| Seen::of(part).moved(&motion));
        let read = screws(&seen, &walls, mm(10.0), false).unwrap();
        assert_eq!(read[0].head.room, Some(mm(60.0)));
    }
}

#[test]
fn walls_that_are_not_there_twice_or_in_no_plate_are_each_a_fault() {
    let (base, cover) = (bar(0.0, 12.0, 5.5), bar(12.0, 20.0, 5.5));
    let parts = [&cover, &base];
    let (above, below) = (wall(0, cover.round(AT, 5.5)), wall(1, base.round(AT, 5.5)));
    let faults = |entries: &[Vec<Wall>]| read(&parts, entries, 10.0, false).unwrap_err().faults;
    for missing in [
        wall(0, 0),
        wall(0, 8),
        wall(0, u32::MAX),
        wall(2, 1),
        wall(usize::MAX, 1),
    ] {
        let found = faults(&[vec![missing], vec![below]]);
        assert_eq!(found, [Fault::NoHole(missing)]);
    }
    // One wall twice in a plate, and one wall as two plates.
    assert_eq!(
        faults(&[vec![above, above], vec![below]]),
        [Fault::Twice([above; 2])]
    );
    assert_eq!(
        faults(&[vec![above], vec![above]]),
        [Fault::OneBody([above; 2])]
    );
    // A plate with no wall leaves the other's hole with none to go through.
    let alone = |wall, among| Fault::NoPartner {
        wall,
        among,
        nearest: None,
    };
    assert_eq!(faults(&[vec![], vec![below]]), [alone(below, 0)]);
    assert_eq!(faults(&[vec![above], vec![]]), [alone(above, 1)]);
    // Fewer than two plates are no joint, and no fault.
    assert_eq!(read(&parts, &[], 10.0, false).unwrap(), []);
    assert_eq!(read(&parts, &[vec![above]], 10.0, false).unwrap(), []);
    assert_eq!(read(&parts, &[vec![], vec![]], 10.0, false).unwrap(), []);
    // A thousand walls is as many screws as a joint may have, and one more isn't read at all.
    let many = |walls: usize| [vec![below], (0..walls).map(|_| above).collect()];
    let found = faults(&many(1001));
    let crowd = Fault::TooMany {
        entry: 1,
        walls: 1001,
    };
    assert_eq!(found, [crowd]);
    assert_eq!(faults(&many(1000)), vec![Fault::Twice([above; 2]); 999]);
}

#[test]
fn a_hole_drilled_across_anothers_wall_leaves_its_plate_and_is_its_edge() {
    // A cover 20 thick with an oil hole ⌀3 along x, half way up, through the screw's: still
    // one plate 20 thick, but the cross hole's wall starts at the screw's own, 5.5 out.
    let base = bar(-12.0, 0.0, 5.5);
    let cover = bar(0.0, 20.0, 5.5).less(&rod([-1.0, 20.0, 10.0], [61.0, 20.0, 10.0], 1.5));
    let stack = one(&[(&cover, 5.5), (&base, 5.5)], 10.0, false).unwrap();
    assert_eq!(stack.plates[0].thickness, mm(20.0));
    let holes: Vec<&Hole> = stack.holes().collect();
    let [over, under] = reaches(&[&cover, &base], &stack, &holes)[..] else {
        panic!("two plates");
    };
    // To where OCCT has the curve the two walls cross in, which it fits.
    assert!((over.edge.mm() - 5.5).abs() < 1e-5, "{over:?}");
    assert_eq!(over.width.nm(), 2 * over.edge.nm());
    assert_eq!((under.edge, under.width), (mm(20.0), mm(40.0)));
}

/// A plate from `low`, `thick`, with `across` by `up` holes ⌀11, 30 apart, the first 20 in
/// from two sides, and 20 past the last.
fn drilled(low: f64, thick: f64, across: u32, up: u32) -> Part {
    let (long, wide) = (span(across), span(up));
    let corners = [[0.0, 0.0], [long, 0.0], [long, wide], [0.0, wide]];
    let sides = (0..4).map(|i| Curve::Line {
        start: corners[i],
        end: corners[(i + 1) % 4],
    });
    let holes = centers(across, up).map(|center| {
        vec![Curve::Circle {
            center,
            radius: 5.5,
        }]
    });
    let regions = FaceRegions {
        plane: SketchPlane::Xy,
        regions: vec![Region {
            outer: sides.collect(),
            holes: holes.collect(),
        }],
    };
    let face = make_faces(&regions).unwrap().shape;
    Part::of(prism(&face, [0.0, 0.0, low], [0.0, 0.0, thick]).unwrap())
}

fn span(holes: u32) -> f64 {
    40.0 + 30.0 * f64::from(holes - 1)
}

fn centers(across: u32, up: u32) -> impl Iterator<Item = [f64; 2]> {
    let at = |n: u32| 20.0 + 30.0 * f64::from(n);
    (0..up).flat_map(move |y| (0..across).map(move |x| [at(x), at(y)]))
}

#[test]
fn two_hundred_screws_are_read_and_each_ones_reach() {
    let (across, up) = (20, 10);
    let parts = [
        drilled(12.0, 8.0, across, up),
        drilled(0.0, 12.0, across, up),
    ];
    // The holes' walls in the first plate as they come, and in the second backward.
    let walls = |body: usize| -> Vec<Wall> {
        (1..)
            .zip(&parts[body].description.faces)
            .filter(|(_, face)| matches!(face.surface, Surface::Cylinder { .. }))
            .map(|(face, _)| wall(body, face))
            .collect()
    };
    let mut entries = [walls(0), walls(1)];
    entries[1].reverse();
    let read = read(&[&parts[0], &parts[1]], &entries, 10.0, false).unwrap();
    assert_eq!(read.len(), 200);
    let holes: Vec<&Hole> = read.iter().flat_map(Stack::holes).collect();
    for (body, part) in parts.iter().enumerate() {
        let plates: Vec<_> = read.iter().map(|stack| &stack.plates[body]).collect();
        let besides: Vec<_> = plates
            .iter()
            .map(|plate| neighbours(&plate.hole, holes.iter().copied()))
            .collect();
        let lines: Vec<AxisLine> = plates
            .iter()
            .zip(&besides)
            .map(|(plate, beside)| from_axis(plate, beside))
            .collect();
        let nearest = nearest_faces(&part.shape, &lines).unwrap();
        for ((plate, beside), nearest) in plates.iter().zip(&besides).zip(nearest) {
            assert_eq!(beside.len(), 199);
            let [x, y, _] = plate.ends[0];
            let side = x.min(y).min(span(across) - x).min(span(up) - y);
            let Reach {
                edge, width, from, ..
            } = clamped(
                &bodies(&[&parts[0], &parts[1]]),
                plate,
                beside,
                &nearest.unwrap(),
            );
            // The next screw is 30 off, and no side is nearer than 20.
            assert_eq!((edge, width), (mm(side), mm(30.0)));
            assert!(matches!(from, Bound::Screw(_)), "{from:?}");
        }
    }
    assert!(
        read.iter()
            .all(|stack| thicknesses(stack) == [mm(8.0), mm(12.0)])
    );
}
