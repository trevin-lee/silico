//! break-it: a bolted joint's holes read off finished bodies (`silico_core::bolted::stack`
//! and `reach`), and `Op::NearestFaces`, which their reach is measured by. The same three
//! bodies a thousand ways up, a thousand kilometres out, and with every axis run backward;
//! two axes a hair either side of parallel; clearances and offsets at random, judged against
//! the least a screw can miss by, worked out another way; walls that aren't there, twice, or
//! in no plate; descriptions and topologies with their numbers and lengths spoilt; a thousand
//! screws; a hole drilled across another; and lines inside a box at random. Every expected
//! value is by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use proptest::prelude::*;

use super::bolted_parts::{AT, Part, bar, cone, mm, one, reaches, read, rod, tapped, wall};
use silico_core::bolted::reach::{Bound, Edges, Reach, clamped, from_axis, neighbours};
use silico_core::bolted::stack::{
    Bodies, Body, Counterbore, Fault, Foot, Hole, Holes, Misread, Stack, Wall, stacks,
};
use silico_core::document::{Angle, Length};
use silico_kernel::{Primitive, make, make_faces, nearest_faces, prism};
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

/// The screws of `diameter` through one wall of each of `seen`.
fn screws(
    seen: &[Seen],
    walls: &[u32],
    diameter: Length,
    tapped: bool,
) -> Result<Vec<Stack>, Misread> {
    let entries: Vec<Vec<Wall>> = (0..).zip(walls).map(|(b, &f)| vec![wall(b, f)]).collect();
    let holes = Holes {
        entries: &entries,
        diameter,
        tapped,
    };
    stacks(&seen_bodies(seen), &holes)
}

/// A cap screw's cover 20 thick, sunk ⌀18 to leave 13.6 under the head, a shim 2.5 thick, and
/// a base tapped ⌀8.5, 22 deep, its mouth chamfered 1 by 45°; the base's top at z = 0. Each
/// with its wall.
fn sunk_shimmed_and_tapped() -> ([Part; 3], [u32; 3]) {
    let cover = bar(2.5, 22.5, 5.5).bored(AT, 9.0, 16.1, 23.0);
    let shim = bar(0.0, 2.5, 5.5);
    let base = Part::block([0.0, 0.0, -30.0], [60.0, 40.0, 30.0])
        .bored(AT, 4.25, -22.0, 1.0)
        .less(&cone(AT, (-1.0, 4.25), (0.0, 5.25)));
    let walls = [
        cover.round(AT, 5.5),
        shim.round(AT, 5.5),
        base.round(AT, 4.25),
    ];
    ([cover, shim, base], walls)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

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
            let thick: Vec<Length> = stack.plates.iter().map(|plate| plate.thickness).collect();
            prop_assert_eq!(thick, [mm(13.6), mm(2.5)]);
            prop_assert_eq!(stack.head.inner, mm(11.0));
            prop_assert_eq!(stack.head.room, Some(mm(18.0)));
            let sunk = Counterbore { across: mm(18.0), depth: mm(6.4) };
            prop_assert_eq!(&stack.head.counterbores, &[sunk]);
            // Each place's last bits are the coordinates' own.
            let near = |got: [f64; 3], want: [f64; 3]| norm(sub(got, want)) < 1e-8;
            prop_assert!(near(stack.out, motion.direction([0.0, 0.0, 1.0])));
            prop_assert!(near(stack.head.center, motion.point([20.0, 20.0, 16.1])));
            let tapped = tapped(stack);
            prop_assert_eq!((tapped.from, tapped.to), (mm(1.0), mm(22.0)));
            prop_assert!(!tapped.through);
            // A grip of 16.1. Screws 50 and 30 long, threaded for 26: one's thread starts at
            // 7.9, and the wall ends at 22; the other's starts above it, so the thread takes
            // it from the chamfer's foot, at 1, to its tip, at 13.9.
            let zero = Length::from_nm(0);
            prop_assert_eq!(stack.engaged(mm(50.0), mm(26.0), zero), Some(mm(14.1)));
            prop_assert_eq!(stack.engaged(mm(30.0), mm(26.0), zero), Some(mm(12.9)));
            let edges = Edges::of(&seen_bodies(&seen), tapped, &[]).unwrap();
            prop_assert!(edges.curved.is_empty());
            let reach = edges.reach(&[]).unwrap();
            prop_assert_eq!((reach.edge, reach.width), (mm(20.0), mm(40.0)));
            Ok(())
        })?;
    }

    /// Three plates with one hole each, moved at random: a straight screw goes through where
    /// some place is within every hole's clearance, and by how much the best place misses is
    /// a minimum found by search.
    #[test]
    fn a_screw_goes_through_where_one_place_is_in_every_clearance(
        offsets in prop::array::uniform3(prop::array::uniform2(-1.0f64..1.0)),
    ) {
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
                .map(|(part, [x, y])| Seen::of(part).moved(&Motion { by: [x, y, 0.0], ..STILL }))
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
                let read = read.unwrap();
                let thick: Vec<Length> = read[0].plates.iter().map(|p| p.thickness).collect();
                prop_assert_eq!(thick, [mm(10.0); 3]);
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
            if let Ok(read) = screws(&seen, walls, Length::from_nm(diameter), holds) {
                let holes: Vec<&Hole> = read.iter().flat_map(Stack::holes).collect();
                for stack in &read {
                    for hole in stack.holes() {
                        from_axis(hole, &neighbours(hole, holes.iter().copied()));
                    }
                    let Foot::Tapped(tapped) = &stack.foot else { continue };
                    let beside = neighbours(&tapped.hole, holes.iter().copied());
                    if let Some(edges) = Edges::of(&seen_bodies(&seen), tapped, &beside) {
                        edges.reach(&vec![f64::NAN; edges.curved.len()]);
                    }
                    let huge = Length::from_nm(i64::MAX);
                    stack.engaged(huge, Length::from_nm(i64::MIN), huge);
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
    let alone = Fault::NoPartner {
        wall: wall(0, walls[0]),
        among: 1,
        nearest: None,
    };
    assert_eq!(tilted(0.51).unwrap_err().faults, [off, alone]);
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
        assert_eq!(found, [Fault::NotRound(missing)]);
    }
    // One wall twice in a plate, and one wall as two plates.
    let twice = faults(&[vec![above, above], vec![below]]);
    assert!(twice.contains(&Fault::Split([above, above])), "{twice:?}");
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
fn a_thousand_screws_are_read_and_each_ones_reach() {
    let (across, up) = (40, 25);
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
    assert_eq!(read.len(), 1000);
    let holes: Vec<&Hole> = read.iter().flat_map(Stack::holes).collect();
    for (body, part) in parts.iter().enumerate() {
        let plates: Vec<&Hole> = read.iter().map(|stack| &stack.plates[body].hole).collect();
        let besides: Vec<_> = plates
            .iter()
            .map(|hole| neighbours(hole, holes.iter().copied()))
            .collect();
        let lines: Vec<AxisLine> = plates
            .iter()
            .zip(&besides)
            .map(|(hole, beside)| from_axis(hole, beside))
            .collect();
        let nearest = nearest_faces(&part.shape, &lines).unwrap();
        for ((hole, beside), nearest) in plates.iter().zip(&besides).zip(nearest) {
            assert_eq!(beside.len(), 999);
            let [x, y, _] = hole.ends[0];
            let side = x.min(y).min(span(across) - x).min(span(up) - y);
            let Reach { edge, width, from } = clamped(beside, &nearest.unwrap());
            // The next screw is 30 off, and no side is nearer than 20.
            assert_eq!((edge, width), (mm(side), mm(30.0)));
            assert!(matches!(from, Bound::Screw(_)), "{from:?}");
        }
    }
    let thick = |stack: &Stack| (stack.plates[0].thickness, stack.plates[1].thickness);
    assert!(read.iter().all(|stack| thick(stack) == (mm(8.0), mm(12.0))));
}
