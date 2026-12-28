//! For the bolted joints' tests (bolted_stack.rs, bolted_holes.rs, nearest_faces.rs,
//! adversarial_bolted_stack.rs, and adversarial_bolted_holes.rs): plates cut by the real kernel,
//! each kept as its model keeps it, and their holes and reaches read off them.

use std::f64::consts::{FRAC_PI_2, TAU};

use silico_core::bolted::hole::{Bodies, Body, Hole, HolePart, Wall};
use silico_core::bolted::reach::{Edges, Reach, clamped, from_axis, neighbours};
use silico_core::bolted::stack::{
    Clamped, Cut, Entry, Fault, Foot, HoleEnd, Holes, Reading, Stack, Tapped, stacks,
};
use silico_core::document::Length;
use silico_kernel::{
    Built, Primitive, Shape, boolean, describe_whole, distance, make, make_faces, nearest_faces,
    point_distance, prism, revolution, translate,
};
use silico_protocol::vec3::{cross, norm, normalize, sub};
use silico_protocol::{
    Axis, BooleanOp, Curve, Description, ElementRef, FaceDescription, FaceFrame, FaceRegions,
    Region, SketchPlane, Surface, Topology,
};

pub fn mm(mm: f64) -> Length {
    Length::rounded(mm).unwrap()
}

/// A body as its model keeps it: its shape, described, and its last step's topology.
pub struct Part {
    pub shape: Shape,
    pub description: Description,
    pub topology: Topology,
}

impl Part {
    pub fn of(built: Built) -> Part {
        Part {
            description: describe_whole(&built.shape).unwrap(),
            topology: built.history.topology,
            shape: built.shape,
        }
    }

    /// A round bar from `from` to `to`.
    pub fn rod(from: [f64; 3], to: [f64; 3], radius: f64) -> Part {
        Part::of(bar_of(from, to, radius, [1.0, 0.0, 0.0]))
    }

    /// A box of `size`, its least corner at `at`.
    pub fn block(at: [f64; 3], [dx, dy, dz]: [f64; 3]) -> Part {
        let block = make(&Primitive::Box { dx, dy, dz }).unwrap();
        Part::of(translate(&block, at).unwrap())
    }

    pub fn less(&self, tool: &Shape) -> Part {
        Part::of(boolean(BooleanOp::Cut, &self.shape, tool).unwrap())
    }

    pub fn and(&self, tool: &Shape) -> Part {
        Part::of(boolean(BooleanOp::Fuse, &self.shape, tool).unwrap())
    }

    /// A hole of `radius` along z about (x, y), from `low` to `high`.
    pub fn bored(&self, [x, y]: [f64; 2], radius: f64, low: f64, high: f64) -> Part {
        self.less(&rod([x, y, low], [x, y, high], radius))
    }

    /// The number of its one face that `is` it.
    #[track_caller]
    pub fn face(&self, is: impl Fn(&FaceDescription) -> bool) -> u32 {
        let faces = &self.description.faces;
        let found: Vec<usize> = (0..faces.len()).filter(|&i| is(&faces[i])).collect();
        assert_eq!(found.len(), 1, "{found:?} of {faces:#?}");
        u32::try_from(found[0] + 1).unwrap()
    }

    /// Its one face flat across `axis` (0 to 2) at `at`.
    #[track_caller]
    pub fn flat(&self, axis: usize, at: f64) -> u32 {
        let found = self.flats(axis, at);
        assert_eq!(found.len(), 1, "{found:?} at {at} along {axis}");
        found[0]
    }

    /// Every face of it that's so.
    pub fn flats(&self, axis: usize, at: f64) -> Vec<u32> {
        let is = |surface: &Surface| {
            matches!(surface, Surface::Plane { normal, location }
                if normal[axis].abs() > 0.999_999 && (location[axis] - at).abs() < 1e-9)
        };
        let faces = (1..).zip(&self.description.faces);
        let found = faces.filter(|(_, face)| is(&face.surface));
        found.map(|(number, _)| number).collect()
    }

    /// Its round faces of `radius` about the line along z at `at`, in the order of their
    /// numbers.
    pub fn rounds(&self, at: [f64; 2], radius: f64) -> Vec<u32> {
        let faces = (1..).zip(&self.description.faces);
        let found = faces.filter(|(_, face)| about(face, at, radius));
        found.map(|(number, _)| number).collect()
    }

    /// The same, the highest first.
    pub fn rounds_down(&self, at: [f64; 2], radius: f64) -> Vec<u32> {
        let up = |face: &u32| self.description.faces[*face as usize - 1].centroid[2];
        let mut found = self.rounds(at, radius);
        found.sort_by(|a, b| up(b).total_cmp(&up(a)));
        found
    }

    /// Its round face of `radius` about the line along z at (x, y).
    #[track_caller]
    pub fn round(&self, [x, y]: [f64; 2], radius: f64) -> u32 {
        self.face(|face| about(face, [x, y], radius))
    }
}

/// Whether a face is a cylinder's of `radius` about the line along z at (x, y).
pub fn about(face: &FaceDescription, [x, y]: [f64; 2], radius: f64) -> bool {
    matches!(&face.surface, Surface::Cylinder { axis, radius: its }
        if (its - radius).abs() < 1e-9
            && axis.direction[2].abs() > 0.999_999_999
            && (axis.origin[0] - x).abs() < 1e-9
            && (axis.origin[1] - y).abs() < 1e-9)
}

/// A round bar from `from` to `to`, its seam (where OCCT parts a round face in two if it's cut
/// on both sides of it) toward `across`, or square to it where that's along the bar.
pub fn bar_of(from: [f64; 3], to: [f64; 3], radius: f64, across: [f64; 3]) -> Built {
    let whole = sub(to, from);
    let along = normalize(whole);
    let across = if norm(cross(along, across)) > 0.1 {
        across
    } else {
        [0.0, 1.0, 0.0]
    };
    let y = normalize(cross(along, across));
    let circle = Curve::Circle {
        center: [0.0, 0.0],
        radius,
    };
    let regions = FaceRegions {
        plane: SketchPlane::Face(FaceFrame {
            origin: from,
            x: cross(y, along),
            y,
        }),
        regions: vec![Region {
            outer: vec![circle],
            holes: vec![],
        }],
    };
    prism(&make_faces(&regions).unwrap().shape, [0.0; 3], whole).unwrap()
}

/// A round bar to cut or join with.
pub fn rod(from: [f64; 3], to: [f64; 3], radius: f64) -> Shape {
    bar_of(from, to, radius, [1.0, 0.0, 0.0]).shape
}

/// A cone about z from radius `low.1` at `low.0` up to radius `high.1` at `high.0`.
pub fn cone([x, y]: [f64; 2], low: (f64, f64), high: (f64, f64)) -> Shape {
    let cone = make(&Primitive::Cone {
        radius1: low.1,
        radius2: high.1,
        height: high.0 - low.0,
    });
    translate(&cone.unwrap(), [x, y, low.0]).unwrap().shape
}

/// What's in `outer`, each place in it how far from the line through [`AT`] along z and how far
/// up, turned about that line.
pub fn turned(outer: Vec<Curve>) -> Shape {
    let side = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer,
            holes: vec![],
        }],
    };
    let up = Axis {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    };
    let whole = revolution(&make_faces(&side).unwrap().shape, &up, 0.0, TAU).unwrap();
    translate(&whole.shape, [AT[0], AT[1], 0.0]).unwrap().shape
}

/// What rounds the root of something flat at `level` that stands in a hole of `radius` at
/// [`AT`], by `by`, all the way round: over it, or under it.
fn root(radius: f64, level: f64, by: f64, is_over: bool) -> Shape {
    let (inner, outer) = (radius - by, radius + 1.0);
    let line = |start: [f64; 2], end: [f64; 2]| Curve::Line { start, end };
    // A quarter of a mm into what stands there, and 1 into the hole's side.
    let far = if is_over { level + by } else { level - by };
    let within = if is_over { level - 0.25 } else { level + 0.25 };
    let (wall, flat) = ([radius, far], [inner, level]);
    let arc = |start: [f64; 2], end: [f64; 2], start_angle: f64, end_angle: f64| Curve::Arc {
        center: [inner, far],
        start,
        end,
        radius: by,
        start_angle,
        end_angle,
    };
    let (low, high) = ([inner, within], [outer, within]);
    turned(if is_over {
        vec![
            line(low, high),
            line(high, [outer, far]),
            line([outer, far], wall),
            arc(wall, flat, 0.0, -FRAC_PI_2),
            line(flat, low),
        ]
    } else {
        vec![
            arc(flat, wall, FRAC_PI_2, 0.0),
            line(wall, [outer, far]),
            line([outer, far], high),
            line(high, low),
            line(low, flat),
        ]
    })
}

/// A block of `size` from its low corner `at`, to stand in the side of a hole of `radius` at
/// [`AT`], each of its roots there rounded by `by`: none for 0. It ends more than 1 past the
/// hole's side, or not in it. None where OCCT can't.
pub fn ledge(at: [f64; 3], size: [f64; 3], radius: f64, by: f64) -> Option<Shape> {
    let ledge = Part::block(at, size).shape;
    if by == 0.0 {
        return Some(ledge);
    }
    let ([x, y, low], [dx, dy, dz]) = (at, size);
    let over = Part::block([x, y, low - by - 1.0], [dx, dy, dz + 2.0 * by + 2.0]).shape;
    let mut whole = ledge;
    for (level, is_over) in [(low, false), (low + dz, true)] {
        let root = boolean(BooleanOp::Common, &over, &root(radius, level, by, is_over)).ok()?;
        whole = boolean(BooleanOp::Fuse, &whole, &root.shape).ok()?.shape;
    }
    Some(whole)
}

/// A flat bar 60 × 40 from `low` to `high`, a hole of `radius` through it at (20, 20).
pub fn bar(low: f64, high: f64, radius: f64) -> Part {
    Part::block([0.0, 0.0, low], [60.0, 40.0, high - low]).bored(
        [20.0, 20.0],
        radius,
        low - 1.0,
        high + 1.0,
    )
}

pub const AT: [f64; 2] = [20.0, 20.0];

/// A plate 100 square and 10 thick, its hole ⌀11 at [`AT`], 60 and 30 from its near sides,
/// its far corner rounded by 30 about a middle 41.23 from the hole: so 30 to the near side,
/// and never 41.23 − 30 = 11.23 to the arc, which is on that middle's far side.
pub fn cornered() -> Part {
    let (left, low) = (AT[0] - 60.0, AT[1] - 30.0);
    let middle = |z: f64| [left + 70.0, low + 70.0, z];
    let corner = Part::block(middle(-1.0), [31.0, 31.0, 12.0]);
    let corner = corner.less(&rod(middle(-2.0), middle(12.0), 30.0));
    let square = Part::block([left, low, 0.0], [100.0, 100.0, 10.0]).less(&corner.shape);
    let arc = |face: &&FaceDescription| matches!(face.surface, Surface::Cylinder { radius, .. } if radius > 29.0);
    assert_eq!(square.description.faces.iter().filter(arc).count(), 1);
    square.bored(AT, 5.5, -1.0, 11.0)
}

/// `part` cut in two along y = 20, through the hole at [`AT`] and its seam, and joined again:
/// every face that crosses there is in two pieces.
pub fn halved(part: &Part) -> Part {
    let half = |low: f64| {
        let away = Part::block([-200.0, low, -200.0], [400.0, 200.0, 400.0]);
        boolean(BooleanOp::Cut, &part.shape, &away.shape).unwrap()
    };
    let (near, far) = (half(AT[1]), half(AT[1] - 200.0));
    Part::of(near).and(&far.shape)
}

/// A part of a hole past its wall.
pub fn hole_part(from: f64, across: f64, depth: f64) -> HolePart {
    HolePart {
        from: mm(from),
        across: mm(across),
        depth: Some(mm(depth)),
    }
}

pub fn bodies<'a>(parts: &[&'a Part]) -> Bodies<'a> {
    Bodies::of(parts.iter().map(|part| Body {
        description: &part.description,
        topology: &part.topology,
    }))
}

pub fn wall(body: usize, face: u32) -> Wall {
    Wall { body, face }
}

/// Every screw's stack, or what's read where anything's at fault.
pub fn whole(reading: Reading) -> Result<Vec<Stack>, Reading> {
    if reading.faults.is_empty() {
        Ok(reading.stacks.into_iter().flatten().collect())
    } else {
        Err(reading)
    }
}

/// How the screws of `diameter` go through `entries`, each a plate's walls, their heads and
/// nuts half as wide again.
pub fn read(
    parts: &[&Part],
    entries: &[Vec<Wall>],
    diameter: f64,
    tapped: bool,
) -> Result<Vec<Stack>, Reading> {
    let entries: Vec<Entry> = entries.iter().cloned().map(Entry::Walls).collect();
    read_listed(parts, &entries, diameter, tapped)
}

/// The same, each plate listed as it is.
pub fn read_listed(
    parts: &[&Part],
    entries: &[Entry],
    diameter: f64,
    tapped: bool,
) -> Result<Vec<Stack>, Reading> {
    let across = 1.5 * diameter;
    let nut = (!tapped).then_some(across);
    read_across(parts, entries, diameter, across, nut)
}

/// The same, each head and nut as wide as is said: tapped, if no nut's is.
pub fn read_across(
    parts: &[&Part],
    entries: &[Entry],
    diameter: f64,
    head: f64,
    nut: Option<f64>,
) -> Result<Vec<Stack>, Reading> {
    let holes = Holes {
        entries,
        diameter: mm(diameter),
        head: mm(head),
        nut: nut.map(mm),
    };
    whole(stacks(&bodies(parts), &holes))
}

/// The whole hole `face` of `parts`' `body` is the wall of, read from that alone.
pub fn hole(parts: &[&Part], body: usize, face: u32) -> Hole {
    bodies(parts).hole(wall(body, face)).unwrap()
}

/// The one screw through each part's one wall of its radius at (20, 20), the first the
/// head's.
pub fn one(parts: &[(&Part, f64)], diameter: f64, tapped: bool) -> Result<Stack, Vec<Fault>> {
    let walls: Vec<Vec<Wall>> = (0..)
        .zip(parts)
        .map(|(body, (part, radius))| vec![wall(body, part.round(AT, *radius))])
        .collect();
    let parts: Vec<&Part> = parts.iter().map(|(part, _)| *part).collect();
    match read(&parts, &walls, diameter, tapped) {
        Ok(stacks) => {
            assert_eq!(stacks.len(), 1);
            Ok(stacks.into_iter().next().unwrap())
        }
        Err(reading) => Err(reading.faults),
    }
}

pub fn thicknesses(stack: &Stack) -> Vec<Length> {
    stack.plates.iter().map(|plate| plate.thickness).collect()
}

#[track_caller]
pub fn assert_at(got: [f64; 3], want: [f64; 3]) {
    assert!(norm(sub(got, want)) < 1e-9, "{got:?} against {want:?}");
}

pub fn tapped(stack: &Stack) -> &Tapped {
    match &stack.foot {
        Foot::Tapped(tapped) => tapped,
        Foot::Nut(seat) => panic!("a nut: {seat:?}"),
    }
}

/// How far each plate of `stack` that's clamped reaches, the holes of `all` its neighbours.
pub fn reaches(parts: &[&Part], stack: &Stack, all: &[&Hole]) -> Vec<Reach> {
    let reach = |plate: &Clamped| {
        let beside = neighbours(&plate.hole, all.iter().copied());
        let part = parts[plate.hole.wall.body];
        let nearest = nearest_faces(&part.shape, &[from_axis(plate, &beside)]).unwrap();
        clamped(&bodies(parts), plate, &beside, &nearest[0].unwrap())
    };
    stack.plates.iter().map(reach).collect()
}

/// How far a tapped plate reaches, its curved edges measured by the kernel.
pub fn tapped_reach(parts: &[&Part], tapped: &Tapped, all: &[&Hole]) -> Reach {
    let beside = neighbours(&tapped.hole, all.iter().copied());
    let edges = Edges::of(&bodies(parts), tapped, &beside).unwrap();
    let part = parts[tapped.hole.wall.body];
    let far = |cut: &Cut| {
        let edge = ElementRef::edge(cut.edge);
        let far = point_distance(&part.shape, edge, tapped.opening.center).unwrap();
        (far.distance, far.to)
    };
    let measured: Vec<(f64, [f64; 3])> = edges.curved.iter().map(far).collect();
    edges.reach(&measured).unwrap()
}

/// What a tapped hole asks of the kernel.
fn measured(parts: &[&Part], tapped: &Tapped) -> Vec<f64> {
    let shape = &parts[tapped.hole.wall.body].shape;
    let far = |pair: [u32; 2]| {
        let [arc, cut] = pair.map(ElementRef::edge);
        distance(shape, arc, None, cut).unwrap().distance
    };
    tapped.asks().into_iter().map(far).collect()
}

/// How far a tapped hole's thread is whole, and the face past the edge that ends it there.
pub fn whole_to(parts: &[&Part], tapped: &Tapped) -> (Length, Option<u32>) {
    tapped.whole_to(&measured(parts, tapped)).unwrap()
}

/// How it ends.
pub fn end_of(parts: &[&Part], tapped: &Tapped) -> HoleEnd {
    tapped.end(&measured(parts, tapped)).unwrap()
}

/// How much of a screw's thread is in the tapped hole of `stack`, which nothing cuts.
#[track_caller]
pub fn engaged(stack: &Stack, length: f64, thread_length: f64, washer: f64) -> Length {
    let (to, cut) = tapped(stack).whole_to(&[]).unwrap();
    assert_eq!(cut, None);
    let [length, thread_length, washer] = [length, thread_length, washer].map(mm);
    stack.engaged(to, length, thread_length, washer).unwrap()
}
