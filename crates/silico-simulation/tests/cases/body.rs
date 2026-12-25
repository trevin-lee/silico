//! A case's body: built by the kernel's worker, and described by it as a study's is.

use std::collections::BTreeMap;

use silico_core::document::Fingerprint;
use silico_core::kernel::KernelWorker;
use silico_core::simulation::automatic_size;
use silico_protocol::vec3::{norm, sub};
use silico_protocol::{
    BooleanOp, BuiltData, Curve, FaceDescription, FaceFrame, FaceRegions, Region, ShapeData,
    SketchPlane, Surface,
};

use crate::file::{Face, Pad, Shape, Step};

pub struct Built {
    pub solid: ShapeData,
    /// As the kernel describes them, in its order.
    pub faces: Vec<FaceDescription>,
    pub face_edges: Vec<Vec<u32>>,
    /// Each one's name in the file.
    pub names: Vec<String>,
}

impl Built {
    pub fn new(kernel: &mut KernelWorker, name: &str, shape: &Shape) -> Self {
        let mut built: Option<BuiltData> = None;
        for one in &shape.pads {
            let one = pad(kernel, one);
            built = Some(match built {
                None => one,
                Some(base) => kernel
                    .boolean(BooleanOp::Fuse, &base.shape, &one.shape)
                    .unwrap(),
            });
        }
        let BuiltData {
            shape: solid,
            history,
        } = built.unwrap();
        // The automatic size, from what the kernel measures, against its size by hand.
        let summary = kernel.summarize(&solid).unwrap();
        for (measured, by_hand) in [(summary.volume, shape.volume), (summary.area, shape.area)] {
            assert!(alike(measured, by_hand, by_hand), "{name}: {measured}");
        }
        let size = automatic_size(&Fingerprint::of(&summary).unwrap()).unwrap();
        assert!(
            (size.mm() - shape.automatic_size).abs() < 1.5e-6,
            "{name}: {size:?}"
        );

        let faces = kernel.describe(&solid).unwrap().faces;
        assert_eq!(faces.len(), shape.faces.len(), "{name}");
        let named = |face: &FaceDescription| {
            let mut names = shape.faces.iter().filter(|(_, by_hand)| is(face, by_hand));
            let found = names
                .next()
                .unwrap_or_else(|| panic!("{name}: no name for {face:?}"));
            found.0.clone()
        };
        let names: Vec<_> = faces.iter().map(named).collect();
        let each: BTreeMap<_, _> = names.iter().zip(1..).collect();
        assert_eq!(
            each.len(),
            names.len(),
            "{name}: two faces have one name: {names:?}"
        );
        Self {
            solid,
            faces,
            face_edges: history.topology.face_edges,
            names,
        }
    }

    /// The kernel's number of the face named so.
    pub fn number(&self, name: &str) -> u32 {
        let at = self.names.iter().position(|one| one == name);
        at.unwrap_or_else(|| panic!("no face {name}")) as u32 + 1
    }

    pub fn numbers(&self, names: &[String]) -> Vec<u32> {
        names.iter().map(|name| self.number(name)).collect()
    }
}

fn pad(kernel: &mut KernelWorker, pad: &Pad) -> BuiltData {
    let mut curves = Vec::new();
    let corner = |step: &Step| match step {
        Step::To(to) | Step::Arc { to, .. } => Some(*to),
        Step::Circle { .. } => None,
    };
    let mut last = pad.outline.last().and_then(corner);
    for step in &pad.outline {
        curves.push(match *step {
            Step::To(end) => Curve::Line {
                start: last.unwrap(),
                end,
            },
            Step::Arc {
                arc_about: center,
                clockwise,
                to: end,
            } => arc(center, last.unwrap(), end, clockwise),
            Step::Circle {
                circle_about: center,
                radius,
            } => Curve::Circle { center, radius },
        });
        last = corner(step);
    }
    let regions = FaceRegions {
        plane: SketchPlane::Face(FaceFrame {
            origin: pad.origin,
            x: pad.x,
            y: pad.y,
        }),
        regions: vec![Region {
            outer: curves,
            holes: Vec::new(),
        }],
    };
    let face = kernel.make_faces(&regions).unwrap().shape;
    kernel.prism(&face, [0.0; 3], pad.vector).unwrap()
}

fn arc(center: [f64; 2], start: [f64; 2], end: [f64; 2], clockwise: bool) -> Curve {
    let angle = |at: [f64; 2]| libm::atan2(at[1] - center[1], at[0] - center[0]);
    let (start_angle, mut end_angle) = (angle(start), angle(end));
    if clockwise && end_angle > start_angle {
        end_angle -= std::f64::consts::TAU;
    }
    if !clockwise && end_angle < start_angle {
        end_angle += std::f64::consts::TAU;
    }
    Curve::Arc {
        center,
        start,
        end,
        radius: libm::hypot(start[0] - center[0], start[1] - center[1]),
        start_angle,
        end_angle,
    }
}

/// Whether the kernel's `face` is this one of the file's.
fn is(face: &FaceDescription, by_hand: &Face) -> bool {
    let surface = match (&face.surface, by_hand.normal, by_hand.radius) {
        (Surface::Plane { normal, .. }, Some(by_hand), None) => norm(sub(*normal, by_hand)) < 1e-9,
        (Surface::Cylinder { radius, .. }, None, Some(by_hand)) => alike(*radius, by_hand, by_hand),
        _ => false,
    };
    surface
        && alike(face.area, by_hand.area, by_hand.area)
        && norm(sub(face.centroid, by_hand.centre)) < 1e-6
}

/// Whether two are one number, to what the kernel measures to.
fn alike(one: f64, other: f64, of: f64) -> bool {
    (one - other).abs() <= 1e-9 * of
}
