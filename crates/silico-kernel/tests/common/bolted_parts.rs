//! For the bolted joints' tests (bolted_stack.rs, adversarial_bolted_stack.rs): plates cut by
//! the real kernel, each kept as its model keeps it, and their holes and reaches read off
//! them.

use silico_core::bolted::reach::{Edges, Reach, clamped, from_axis, neighbours};
use silico_core::bolted::stack::{
    Bodies, Body, Clamped, Fault, Foot, Hole, Holes, Misread, Stack, Tapped, Wall, stacks,
};
use silico_core::document::Length;
use silico_kernel::{
    Built, Primitive, Shape, boolean, describe_whole, make, make_faces, nearest_faces,
    point_distance, prism, translate,
};
use silico_protocol::vec3::{cross, norm, normalize, sub};
use silico_protocol::{
    BooleanOp, Curve, Description, ElementRef, FaceDescription, FaceFrame, FaceRegions, Region,
    SketchPlane, Surface, Topology,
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

    pub fn less(self, tool: &Shape) -> Part {
        Part::of(boolean(BooleanOp::Cut, &self.shape, tool).unwrap())
    }

    pub fn and(self, tool: &Shape) -> Part {
        Part::of(boolean(BooleanOp::Fuse, &self.shape, tool).unwrap())
    }

    /// A hole of `radius` along z about (x, y), from `low` to `high`.
    pub fn bored(self, [x, y]: [f64; 2], radius: f64, low: f64, high: f64) -> Part {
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

    /// Its face flat across `axis` (0 to 2) at `at`.
    #[track_caller]
    pub fn flat(&self, axis: usize, at: f64) -> u32 {
        self.face(|face| {
            matches!(&face.surface, Surface::Plane { normal, location }
                if normal[axis].abs() > 0.999_999 && (location[axis] - at).abs() < 1e-9)
        })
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

pub fn bodies<'a>(parts: &[&'a Part]) -> Bodies<'a> {
    Bodies::of(parts.iter().map(|part| Body {
        description: &part.description,
        topology: &part.topology,
    }))
}

pub fn wall(body: usize, face: u32) -> Wall {
    Wall { body, face }
}

/// How the screws of `diameter` go through `entries`, each a plate's walls.
pub fn read(
    parts: &[&Part],
    entries: &[Vec<Wall>],
    diameter: f64,
    tapped: bool,
) -> Result<Vec<Stack>, Misread> {
    let holes = Holes {
        entries,
        diameter: mm(diameter),
        tapped,
    };
    stacks(&bodies(parts), &holes)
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
        Err(misread) => Err(misread.faults),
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
        let nearest = nearest_faces(&part.shape, &[from_axis(&plate.hole, &beside)]).unwrap();
        clamped(&beside, &nearest[0].unwrap())
    };
    stack.plates.iter().map(reach).collect()
}

/// How far a tapped plate reaches, its curved edges measured by the kernel.
pub fn tapped_reach(parts: &[&Part], tapped: &Tapped, all: &[&Hole]) -> Reach {
    let beside = neighbours(&tapped.hole, all.iter().copied());
    let edges = Edges::of(&bodies(parts), tapped, &beside).unwrap();
    let part = parts[tapped.hole.wall.body];
    let far = |&(edge, _): &(u32, u32)| {
        let edge = ElementRef::edge(edge);
        point_distance(&part.shape, edge, tapped.opening.center)
            .unwrap()
            .distance
    };
    let measured: Vec<f64> = edges.curved.iter().map(far).collect();
    edges.reach(&measured).unwrap()
}
