//! M2.3: the in-memory kernel (silico_core::fake) answers as the real one does where it
//! claims to. The same requests go through the `Kernel` trait to the worker pool and to the
//! fake: each primitive has the same faces, edges, and vertices, a move reports the same
//! history, element for element, and so do faces made from a profile's regions, whose area
//! and box the fake works out by formula. (A fake boolean keeps both inputs whole, which the real
//! one doesn't claim; that's the fake's own model, tested in silico-core.)
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::planes;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::path::Path;
use std::time::Duration;

use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    BuiltData, Curve, FaceRegions, Kernel, KernelRequest, Primitive, Region, ShapeData,
    ShapeSummary, SketchPlane,
};
use silico_core::pool::{KernelPool, Pending};
use silico_protocol::{ElementKind, ElementRef, History};

fn pool() -> KernelPool {
    KernelPool::start_on_demand(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")), 2).unwrap()
}

fn done<T>(pending: Pending<T>) -> T {
    let outcome = pending
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no outcome within a minute"));
    outcome.done().expect("superseded").unwrap()
}

const PRIMITIVES: [Primitive; 7] = [
    Primitive::Box {
        dx: 10.0,
        dy: 20.0,
        dz: 30.0,
    },
    Primitive::Cylinder {
        radius: 2.5,
        height: 12.0,
    },
    Primitive::Sphere { radius: 4.0 },
    Primitive::Cone {
        radius1: 3.0,
        radius2: 1.0,
        height: 5.0,
    },
    Primitive::Cone {
        radius1: 3.0,
        radius2: 0.0,
        height: 5.0,
    },
    Primitive::Cone {
        radius1: 0.0,
        radius2: 3.0,
        height: 5.0,
    },
    Primitive::Torus {
        major_radius: 10.0,
        minor_radius: 2.0,
    },
];

/// `primitive`, and it moved by `offset`, on any kernel.
fn made<K: Kernel>(kernel: &K, primitive: Primitive, offset: [f64; 3]) -> (ShapeData, BuiltData) {
    let generation = kernel.generation();
    let shape = done(kernel.submit(generation, KernelRequest::make(primitive).unwrap()));
    let moved = done(kernel.submit(
        generation,
        KernelRequest::translate(&shape, offset).unwrap(),
    ));
    (shape, moved)
}

#[test]
fn each_primitive_has_the_real_kernels_element_counts() {
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    for primitive in PRIMITIVES {
        let (shape, _) = made(&real, primitive, [0.0; 3]);
        let summary: ShapeSummary =
            done(real.submit(real.generation(), KernelRequest::summarize(&shape)));
        let (faked, _) = made(&fake, primitive, [0.0; 3]);
        let counts = FakeKernel::counts(&faked).unwrap();
        assert_eq!(
            (counts.faces, counts.edges, counts.vertices),
            (summary.faces, summary.edges, summary.vertices),
            "{primitive:?}"
        );
        assert_eq!(counts.solids, 1);
    }
}

#[test]
fn a_move_has_the_real_kernels_history() {
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    for primitive in PRIMITIVES {
        for offset in [[1.0, -2.0, 3.5], [0.0, 0.0, 0.0]] {
            let (_, real_moved) = made(&real, primitive, offset);
            let (_, fake_moved) = made(&fake, primitive, offset);
            assert_eq!(
                fake_moved.history, real_moved.history,
                "{primitive:?} by {offset:?}"
            );
        }
    }
}

/// Regions with every kind of curve, an arc each way, holes, and an island: a 10 × 6
/// rectangle with a slot hole (walked clockwise) and a circle hole; a circle; and the slot
/// moved along, counter-clockwise.
fn regions(plane: SketchPlane) -> FaceRegions {
    use std::f64::consts::FRAC_PI_2;
    let line = |start, end| Curve::Line { start, end };
    let rectangle = vec![
        line([-3.0, -3.0], [7.0, -3.0]),
        line([7.0, -3.0], [7.0, 3.0]),
        line([7.0, 3.0], [-3.0, 3.0]),
        line([-3.0, 3.0], [-3.0, -3.0]),
    ];
    let arc = |center: [f64; 2], start, end, start_angle, end_angle| Curve::Arc {
        center,
        start,
        end,
        radius: 1.0,
        start_angle,
        end_angle,
    };
    let slot = |dx: f64| {
        vec![
            line([dx, -1.0], [dx + 4.0, -1.0]),
            arc(
                [dx + 4.0, 0.0],
                [dx + 4.0, -1.0],
                [dx + 4.0, 1.0],
                -FRAC_PI_2,
                FRAC_PI_2,
            ),
            line([dx + 4.0, 1.0], [dx, 1.0]),
            arc([dx, 0.0], [dx, 1.0], [dx, -1.0], FRAC_PI_2, 3.0 * FRAC_PI_2),
        ]
    };
    let slot_hole = vec![
        arc(
            [0.0, 0.0],
            [0.0, -1.0],
            [0.0, 1.0],
            3.0 * FRAC_PI_2,
            FRAC_PI_2,
        ),
        line([0.0, 1.0], [4.0, 1.0]),
        arc([4.0, 0.0], [4.0, 1.0], [4.0, -1.0], FRAC_PI_2, -FRAC_PI_2),
        line([4.0, -1.0], [0.0, -1.0]),
    ];
    FaceRegions {
        plane,
        regions: vec![
            Region {
                outer: rectangle,
                holes: vec![
                    slot_hole,
                    vec![Curve::Circle {
                        center: [6.0, 2.0],
                        radius: 0.5,
                    }],
                ],
            },
            Region {
                outer: vec![Curve::Circle {
                    center: [20.0, 0.0],
                    radius: 2.0,
                }],
                holes: vec![],
            },
            Region {
                outer: slot(30.0),
                holes: vec![],
            },
        ],
    }
}

#[test]
fn faces_have_the_real_kernels_history_area_and_box() {
    // On every plane, both face frames among them. Where the plane's axes are model space's
    // the fake is exact: the same volume (0), centre, and box to 1e-9. On the tilted frame
    // the kernel's faces enclose 0 only to rounding (about 1e-16), with a centre of that
    // rounding's, and its box of a tilted circle or arc is tight to about 1e-6, so there the
    // volume is 0 to 1e-12 of the area, the centre isn't compared, and the box is to 1e-6;
    // the history, counts, and area are the kernel's on every plane.
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    for plane in planes::every() {
        let square = planes::square().contains(&plane);
        let request = || KernelRequest::make_faces(&regions(plane)).unwrap();
        let real_faces = done(real.submit(real.generation(), request()));
        let fake_faces = done(fake.submit(fake.generation(), request()));
        assert_eq!(fake_faces.history, real_faces.history, "{plane:?}");
        let summary = |kernel: &dyn Fn(KernelRequest<ShapeSummary>) -> ShapeSummary,
                       shape: &ShapeData| {
            kernel(KernelRequest::summarize(shape))
        };
        let real_summary = summary(
            &|r| done(real.submit(real.generation(), r)),
            &real_faces.shape,
        );
        let fake_summary = summary(
            &|r| done(fake.submit(fake.generation(), r)),
            &fake_faces.shape,
        );
        assert_eq!(
            (
                fake_summary.faces,
                fake_summary.edges,
                fake_summary.vertices
            ),
            (
                real_summary.faces,
                real_summary.edges,
                real_summary.vertices
            )
        );
        if square {
            assert_eq!(fake_summary.volume, real_summary.volume, "{plane:?}");
            assert_eq!(fake_summary.center, real_summary.center, "{plane:?}");
        } else {
            assert_eq!(fake_summary.volume, 0.0);
            assert!(
                real_summary.volume.abs() <= 1e-12 * real_summary.area,
                "{plane:?}: {}",
                real_summary.volume
            );
        }
        assert!(
            (fake_summary.area - real_summary.area).abs() < 1e-9 * real_summary.area,
            "{plane:?}: {} and {}",
            fake_summary.area,
            real_summary.area
        );
        let (fake_box, real_box) = (fake_summary.bounds.unwrap(), real_summary.bounds.unwrap());
        let tolerance = if square { 1e-9 } else { 1e-6 };
        for (f, r) in fake_box.iter().flatten().zip(real_box.iter().flatten()) {
            assert!(
                (f - r).abs() < tolerance,
                "{plane:?}: {fake_box:?}, {real_box:?}"
            );
        }
    }
}

#[test]
fn a_prism_and_a_turn_of_faces_have_the_real_kernels_counts_and_rule() {
    // The fake numbers a sweep its own way, but its counts are the kernel's for a prism and
    // for a turn with nothing on the axis (and, for a whole turn, no edge square to it), its
    // raw history the worker's form, element for element (each start and end, and each
    // side, by kind and position), and both keep the design's rule once paired; for a
    // rectangle swept square, its measures are the kernel's too.
    use silico_core::kernel::{Axis, SweepKind};
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    let axis = Axis {
        origin: [-20.0, 0.0, 0.0],
        direction: [0.0, 1.0, 0.0],
    };
    // The prisms on every plane whose axes are model space's (the reversed top's among
    // them), as the faces above.
    for plane in planes::square() {
        let sweep = |faces: &ShapeData, kind: SweepKind| match kind {
            SweepKind::Turn => KernelRequest::revolution(faces, axis, -0.25, 1.0).unwrap(),
            SweepKind::WholeTurn => {
                KernelRequest::revolution(faces, axis, 0.0, std::f64::consts::TAU).unwrap()
            }
            SweepKind::Prism => {
                KernelRequest::prism(faces, [0.0, 0.0, 0.0], plane.normal().map(|c| 7.0 * c))
                    .unwrap()
            }
        };
        let mut sent = vec![regions(plane)];
        sent.push(FaceRegions {
            plane,
            regions: vec![Region {
                outer: vec![
                    Curve::Line {
                        start: [0.0, 0.0],
                        end: [4.0, 0.0],
                    },
                    Curve::Line {
                        start: [4.0, 0.0],
                        end: [4.0, 3.0],
                    },
                    Curve::Line {
                        start: [4.0, 3.0],
                        end: [0.0, 3.0],
                    },
                    Curve::Line {
                        start: [0.0, 3.0],
                        end: [0.0, 0.0],
                    },
                ],
                holes: vec![],
            }],
        });
        // A diamond, none of its sides square to the axis: each sweeps a cone with a seam in
        // a whole turn, as the fake numbers every side of one.
        sent.push(FaceRegions {
            plane,
            regions: vec![Region {
                outer: [[5.0, 0.0], [10.0, 5.0], [5.0, 10.0], [0.0, 5.0], [5.0, 0.0]]
                    .windows(2)
                    .map(|p| Curve::Line {
                        start: p[0],
                        end: p[1],
                    })
                    .collect(),
                holes: vec![],
            }],
        });
        for (n, sent) in sent.iter().enumerate() {
            for kind in [SweepKind::Prism, SweepKind::Turn, SweepKind::WholeTurn] {
                let turn = kind != SweepKind::Prism;
                // The axis, the line x = −20 along +y, lies in the XY plane only, clear of
                // every region, as the fake assumes of a turn's axis; a whole turn takes the
                // diamond alone.
                if turn && plane != SketchPlane::Xy || kind == SweepKind::WholeTurn && n != 2 {
                    continue;
                }
                let real_faces =
                    done(real.submit(real.generation(), KernelRequest::make_faces(sent).unwrap()));
                let fake_faces =
                    done(fake.submit(fake.generation(), KernelRequest::make_faces(sent).unwrap()));
                let real_swept =
                    done(real.submit(real.generation(), sweep(&real_faces.shape, kind)));
                let fake_swept =
                    done(fake.submit(fake.generation(), sweep(&fake_faces.shape, kind)));
                let what = format!("{plane:?} regions {n}, {kind:?}");
                assert_eq!(
                    fake_swept.history.result, real_swept.history.result,
                    "{what}"
                );
                assert_eq!(
                    raw_form(&fake_swept.history),
                    raw_form(&real_swept.history),
                    "{what}"
                );
                assert_eq!(
                    real_swept.history.checked_sweep(kind).map(|_| ()),
                    Ok(()),
                    "{what}"
                );
                assert_eq!(
                    fake_swept.history.checked_sweep(kind).map(|_| ()),
                    Ok(()),
                    "{what}"
                );
                if n == 1 && !turn {
                    let real_summary: ShapeSummary = done(real.submit(
                        real.generation(),
                        KernelRequest::summarize(&real_swept.shape),
                    ));
                    let fake_summary: ShapeSummary = done(fake.submit(
                        fake.generation(),
                        KernelRequest::summarize(&fake_swept.shape),
                    ));
                    assert!(
                        (fake_summary.volume - real_summary.volume).abs()
                            < 1e-9 * real_summary.volume,
                        "{what}"
                    );
                    assert!(
                        (fake_summary.area - real_summary.area).abs() < 1e-9 * real_summary.area,
                        "{what}"
                    );
                    for (f, r) in fake_summary.center.iter().zip(&real_summary.center) {
                        assert!((f - r).abs() < 1e-9, "{what}");
                    }
                    let (f, r) = (fake_summary.bounds.unwrap(), real_summary.bounds.unwrap());
                    for (f, r) in f.iter().flatten().zip(r.iter().flatten()) {
                        assert!((f - r).abs() < 1e-9, "{what}");
                    }
                }
            }
        }
    }
}

/// An element's fate as its start's kind, and each element it generates by kind and
/// position, in order.
type Form = (Vec<ElementKind>, Vec<(ElementKind, u32)>);

/// Each input element's fate as its [`Form`], so two numberings of one form compare equal.
fn raw_form(history: &History) -> Vec<Vec<Form>> {
    history
        .inputs
        .iter()
        .flat_map(|input| [&input.faces, &input.edges, &input.vertices])
        .map(|fates| {
            fates
                .iter()
                .map(|fate| {
                    let mut generated: Vec<_> = fate
                        .generated
                        .iter()
                        .map(|r| (r.element.kind, r.position))
                        .collect();
                    generated.sort();
                    (
                        fate.modified.iter().map(|r| r.element.kind).collect(),
                        generated,
                    )
                })
                .collect()
        })
        .collect()
}

/// The square of half side `h` about the origin, counter-clockwise from (−h, −h).
fn square_loop(h: f64) -> Vec<Curve> {
    let p = [[-h, -h], [h, -h], [h, h], [-h, h]];
    (0..4)
        .map(|i| Curve::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}

/// The circle `r` about `c`, a loop of its own.
fn circle_loop(c: [f64; 2], r: f64) -> Vec<Curve> {
    vec![Curve::Circle {
        center: c,
        radius: r,
    }]
}

/// The plane z = `z`.
fn at(z: f64) -> SketchPlane {
    SketchPlane::Face(silico_protocol::FaceFrame {
        origin: [0.0, 0.0, z],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    })
}

/// How a history relates each input element: whether it's kept, and how many result
/// elements it's modified into and generates: what the fake's numbering can't change.
fn relations(history: &silico_core::kernel::History) -> Vec<Vec<(bool, usize, usize)>> {
    history
        .inputs
        .iter()
        .map(|input| {
            [&input.faces, &input.edges, &input.vertices]
                .into_iter()
                .flatten()
                .map(|f| (f.kept.is_some(), f.modified.len(), f.generated.len()))
                .collect()
        })
        .collect()
}

#[test]
fn a_loft_has_the_real_kernels_counts_and_relations() {
    // The fake numbers a loft its own way, but its counts are the kernel's, and each section's
    // elements are kept, modified, and generate as many as the kernel's do; for a frustum of
    // squares its measures are the kernel's too.
    use silico_core::kernel::LoftSection;
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    // Each case: its sections (faces, or a point), ruled, closed.
    type Sent = Option<(SketchPlane, Vec<Curve>, Vec<Vec<Curve>>)>;
    let face = |plane, outer, holes| -> Sent { Some((plane, outer, holes)) };
    let squares = |hs: &[(f64, f64)]| -> Vec<(Sent, [f64; 3])> {
        hs.iter()
            .map(|&(z, h)| (face(at(z), square_loop(h), vec![]), [0.0; 3]))
            .collect()
    };
    let bored = |z: f64| {
        (
            face(at(z), square_loop(10.0), vec![circle_loop([5.0, 0.0], 2.0)]),
            [0.0; 3],
        )
    };
    let ring: Vec<(Sent, [f64; 3])> = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, -1.0, 0.0],
    ]
    .into_iter()
    .map(|out: [f64; 3]| {
        let plane = SketchPlane::Face(silico_protocol::FaceFrame {
            origin: out.map(|c| 20.0 * c),
            x: [0.0, 0.0, 1.0],
            y: out,
        });
        let hole: Vec<Curve> = square_loop(2.5)
            .into_iter()
            .rev()
            .map(|c| match c {
                Curve::Line { start, end } => Curve::Line {
                    start: end,
                    end: start,
                },
                other => other,
            })
            .collect();
        (face(plane, square_loop(5.0), vec![hole]), [0.0; 3])
    })
    .collect();
    type Case = (&'static str, Vec<(Sent, [f64; 3])>, bool, bool);
    let cases: Vec<Case> = vec![
        (
            "L3 ruled",
            squares(&[(0.0, 5.0), (30.0, 10.0)]),
            true,
            false,
        ),
        (
            "L3 smooth",
            squares(&[(0.0, 5.0), (30.0, 10.0)]),
            false,
            false,
        ),
        (
            "L19 ruled",
            squares(&[(0.0, 5.0), (15.0, 10.0), (30.0, 5.0)]),
            true,
            false,
        ),
        (
            "L19 smooth",
            squares(&[(0.0, 5.0), (15.0, 10.0), (30.0, 5.0)]),
            false,
            false,
        ),
        (
            "H2",
            vec![bored(0.0), bored(20.0), bored(40.0)],
            true,
            false,
        ),
        (
            "H2 smooth",
            vec![bored(0.0), bored(20.0), bored(40.0)],
            false,
            false,
        ),
        (
            "L8",
            vec![
                (face(at(0.0), circle_loop([0.0; 2], 5.0), vec![]), [0.0; 3]),
                (None, [0.0, 0.0, 15.0]),
            ],
            true,
            false,
        ),
        (
            "P1",
            vec![
                (None, [0.0; 3]),
                (face(at(15.0), square_loop(5.0), vec![]), [0.0; 3]),
            ],
            true,
            false,
        ),
        (
            "L5 smooth",
            [(0.0, 5.0), (10.0, 10.0), (20.0, 5.0)]
                .into_iter()
                .map(|(z, r)| (face(at(z), circle_loop([0.0; 2], r), vec![]), [0.0; 3]))
                .collect(),
            false,
            false,
        ),
        ("R4h", ring, true, true),
        // A point after two squares, and one before them, smoothed: the point generates its
        // side edges and not its apex edges, as the real kernel reports it.
        (
            "P2 smooth",
            {
                let mut sections = squares(&[(0.0, 5.0), (15.0, 10.0)]);
                sections.push((None, [0.0, 0.0, 30.0]));
                sections
            },
            false,
            false,
        ),
        (
            "P3 smooth",
            {
                let mut sections = vec![(None, [0.0, 0.0, -15.0])];
                sections.extend(squares(&[(0.0, 5.0), (15.0, 10.0)]));
                sections
            },
            false,
            false,
        ),
    ];
    for (what, sections, ruled, closed) in cases {
        let mut made = Vec::new();
        for kernel in [&real as &dyn KernelLoft, &fake as &dyn KernelLoft] {
            let sent: Vec<LoftSection> = sections
                .iter()
                .map(|(sent, point)| match sent {
                    Some((plane, outer, holes)) => LoftSection::Face(
                        kernel
                            .built(
                                KernelRequest::make_faces(&FaceRegions {
                                    plane: *plane,
                                    regions: vec![Region {
                                        outer: outer.clone(),
                                        holes: holes.clone(),
                                    }],
                                })
                                .unwrap(),
                            )
                            .shape,
                    ),
                    None => LoftSection::Point(*point),
                })
                .collect();
            made.push(kernel.built(KernelRequest::loft(&sent, ruled, closed).unwrap()));
        }
        let (real_made, fake_made) = (&made[0], &made[1]);
        if what == "L3 ruled" {
            let volume = |kernel: &dyn KernelSummary, shape: &ShapeData| kernel.volume(shape);
            assert_eq!(volume(&fake, &fake_made.shape), 7000.0);
            assert!((volume(&real, &real_made.shape) - 7000.0).abs() < 1e-9);
        }
        assert_eq!(fake_made.history.result, real_made.history.result, "{what}");
        assert_eq!(
            relations(&fake_made.history),
            relations(&real_made.history),
            "{what}"
        );
        // And as the core pairs them, by the loft's rule.
        let paired = |made: &BuiltData| made.history.checked_loft(ruled, closed).unwrap();
        assert_eq!(
            relations(&paired(fake_made)),
            relations(&paired(real_made)),
            "{what}: paired"
        );
        let sizes = |t: &silico_core::kernel::Topology| {
            let mut faces: Vec<usize> = t.face_edges.iter().map(Vec::len).collect();
            let mut edges: Vec<usize> = t.edge_vertices.iter().map(Vec::len).collect();
            faces.sort_unstable();
            edges.sort_unstable();
            (faces, edges, t.solid_faces.len())
        };
        assert_eq!(
            sizes(&fake_made.history.topology),
            sizes(&real_made.history.topology),
            "{what}: each face's edges and each edge's vertices"
        );
    }
}

/// A kernel run to its built result, real or fake.
trait KernelLoft {
    fn built(&self, request: KernelRequest<BuiltData>) -> BuiltData;
}

impl<K: Kernel> KernelLoft for K {
    fn built(&self, request: KernelRequest<BuiltData>) -> BuiltData {
        done(self.submit(self.generation(), request))
    }
}

/// A kernel's volume of a shape, real or fake.
trait KernelSummary {
    fn volume(&self, shape: &ShapeData) -> f64;
}

impl<K: Kernel> KernelSummary for K {
    fn volume(&self, shape: &ShapeData) -> f64 {
        let summary: ShapeSummary =
            done(self.submit(self.generation(), KernelRequest::summarize(shape)));
        summary.volume
    }
}

#[test]
fn a_helix_has_the_real_kernels_counts_rule_measures_and_refusals() {
    // The fake numbers a helix its own way (OCCT's start face is its first, the fake's after
    // the sides), but its counts are the kernel's, both keep the helix's rule, each element
    // with the same role (where it came from, how, at which turn) bounds the same elements
    // in both, and, for a profile symmetric about its centre's height, its volume, area, and
    // (over whole turns) centre are the kernel's, its box holding the kernel's.
    use silico_core::kernel::{Axis, Hand};
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    let z = Axis {
        origin: [0.0, 0.0, -3.0],
        direction: [0.0, 0.0, 1.0],
    };
    let line = |start, end| Curve::Line { start, end };
    let on_xz = |outer: Vec<Curve>| FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer,
            holes: vec![],
        }],
    };
    let disc = on_xz(vec![Curve::Circle {
        center: [10.0, 0.0],
        radius: 1.0,
    }]);
    let square = on_xz(vec![
        line([9.5, -0.5], [10.5, -0.5]),
        line([10.5, -0.5], [10.5, 0.5]),
        line([10.5, 0.5], [9.5, 0.5]),
        line([9.5, 0.5], [9.5, -0.5]),
    ]);
    let triangle = on_xz(vec![
        line([10.0, 0.0], [11.0, 0.0]),
        line([11.0, 0.0], [10.0, 1.0]),
        line([10.0, 1.0], [10.0, 0.0]),
    ]);
    let summary = |kernel: &dyn Fn(KernelRequest<ShapeSummary>) -> ShapeSummary,
                   shape: &ShapeData| { kernel(KernelRequest::summarize(shape)) };
    // Loops of two edges, as an outline and as a hole, and holes of one: their roles alone.
    let half_disc = |reversed: bool| {
        let arc = |start, end, from, to| Curve::Arc {
            center: [10.0, 0.0],
            start,
            end,
            radius: 1.0,
            start_angle: from,
            end_angle: to,
        };
        let half = std::f64::consts::FRAC_PI_2;
        if reversed {
            vec![
                line([10.0, -1.0], [10.0, 1.0]),
                arc([10.0, 1.0], [10.0, -1.0], half, -half),
            ]
        } else {
            vec![
                arc([10.0, -1.0], [10.0, 1.0], -half, half),
                line([10.0, 1.0], [10.0, -1.0]),
            ]
        }
    };
    let half = on_xz(half_disc(false));
    let holed = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: vec![
                line([9.0, -1.5], [12.0, -1.5]),
                line([12.0, -1.5], [12.0, 1.5]),
                line([12.0, 1.5], [9.0, 1.5]),
                line([9.0, 1.5], [9.0, -1.5]),
            ],
            holes: vec![half_disc(true)],
        }],
    };
    let annulus = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![Region {
            outer: vec![Curve::Circle {
                center: [10.0, 0.0],
                radius: 2.0,
            }],
            holes: vec![vec![Curve::Circle {
                center: [10.0, 0.0],
                radius: 1.0,
            }]],
        }],
    };
    for (what, sent, symmetric, profile_area) in [
        ("disc", &disc, true, PI),
        ("square", &square, true, 1.0),
        ("triangle", &triangle, false, 0.5),
        ("half disc", &half, false, PI / 2.0),
        (
            "square with a half-disc hole",
            &holed,
            false,
            9.0 - PI / 2.0,
        ),
        ("annulus", &annulus, false, 3.0 * PI),
    ] {
        for (whole, part, hand, reversed) in [
            (4, 0.0, Hand::Right, false),
            (3, 0.0, Hand::Left, true),
            (2, 0.5, Hand::Left, true),
            (0, 0.25, Hand::Right, true),
        ] {
            let helix = |faces: &ShapeData| {
                KernelRequest::helix(faces, z, 5.0, whole, part, hand, reversed).unwrap()
            };
            let real_faces =
                done(real.submit(real.generation(), KernelRequest::make_faces(sent).unwrap()));
            let fake_faces =
                done(fake.submit(fake.generation(), KernelRequest::make_faces(sent).unwrap()));
            let real_swept = done(real.submit(real.generation(), helix(&real_faces.shape)));
            let fake_swept = done(fake.submit(fake.generation(), helix(&fake_faces.shape)));
            let turns = silico_protocol::helix_turns(whole, part);
            let name = format!("{what}, {whole} and {part} turns");
            assert_eq!(
                fake_swept.history.result, real_swept.history.result,
                "{name}"
            );
            // Each raw history paired as the core pairs it, and checked by the helix's rule.
            let real_paired = real_swept.history.checked_helix(turns).unwrap();
            let fake_paired = fake_swept.history.checked_helix(turns).unwrap();
            assert_eq!(
                helix_adjacency(&fake_paired),
                helix_adjacency(&real_paired),
                "{name}: the elements by their roles"
            );
            if symmetric {
                let real_summary = summary(
                    &|r| done(real.submit(real.generation(), r)),
                    &real_swept.shape,
                );
                let fake_summary = summary(
                    &|r| done(fake.submit(fake.generation(), r)),
                    &fake_swept.shape,
                );
                let (fake_volume, real_volume) = (fake_summary.volume, real_summary.volume);
                assert!(
                    (fake_volume - real_volume).abs() <= 1e-5 * real_volume,
                    "{name}: the fake's {fake_volume}, the kernel's {real_volume}"
                );
                // The fake's side area is its outline's length times its centre's helix's,
                // which leaves out the outline's own rise: the area element is
                // √(dl²(4π²u² + p²) − p²dz²), so on a disc or a square, whose outline rises
                // along half its length on the whole, the fake's sides run high by
                // p²/(4(4π²r̄² + p²)) of themselves, 1.57e-3 here. Past that, they agree
                // within 2e-4 (the outline's spread about r̄, (r/r̄)² at 1 in 10).
                let (fake_area, real_area) = (fake_summary.area, real_summary.area);
                let (pitch, r) = (5.0f64, 10.0f64);
                let rise = pitch * pitch / (4.0 * (4.0 * PI * PI * r * r + pitch * pitch));
                let sides = fake_area - 2.0 * profile_area;
                assert!(
                    (fake_area - real_area - sides * rise).abs() <= 2e-4 * real_area,
                    "{name}: the fake's area {fake_area}, the kernel's {real_area}"
                );
                let [real_low, real_high] = real_summary.bounds.unwrap();
                let [fake_low, fake_high] = fake_summary.bounds.unwrap();
                let side = (0..3)
                    .map(|k| real_high[k] - real_low[k])
                    .fold(0.0, f64::max);
                for k in 0..3 {
                    assert!(
                        fake_low[k] <= real_low[k] + 1e-9 && fake_high[k] >= real_high[k] - 1e-9,
                        "{name}: the fake's box {:?} doesn't hold the kernel's {:?}",
                        fake_summary.bounds,
                        real_summary.bounds
                    );
                    assert!(
                        fake_high[k] - fake_low[k] <= 3.0 * side,
                        "{name}: the fake's box {:?} is far larger than the kernel's {:?}",
                        fake_summary.bounds,
                        real_summary.bounds
                    );
                }
                if part == 0.0 {
                    // Whole turns put the centre on the axis, halfway up (or down) the
                    // helix's height from the profile's centre.
                    let scale = (0..3)
                        .map(|k| (real_high[k] - real_low[k]) * (real_high[k] - real_low[k]))
                        .sum::<f64>()
                        .sqrt();
                    for k in 0..3 {
                        assert!(
                            (fake_summary.center[k] - real_summary.center[k]).abs() <= 1e-5 * scale,
                            "{name}: the fake's centre {:?}, the kernel's {:?}",
                            fake_summary.center,
                            real_summary.center
                        );
                    }
                }
            }
        }
    }
    // What the kernel refuses of a helix, the fake refuses the same way: too steep, an axis
    // out of the plane (its direction or its point), two faces, too many side faces, and too
    // many edges.
    let near = on_xz(vec![Curve::Circle {
        center: [1.0, 0.0],
        radius: 0.25,
    }]);
    let two = FaceRegions {
        plane: SketchPlane::Xz,
        regions: vec![disc.regions[0].clone(), square.regions[0].clone()],
    };
    let along_normal = Axis {
        origin: [0.0; 3],
        direction: [0.0, 1.0, 0.0],
    };
    let off_the_plane = Axis {
        origin: [0.0, 1.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    let polygon = |n: u32| {
        let corner = |i: u32| {
            let a = std::f64::consts::TAU * f64::from(i % n) / f64::from(n);
            [10.0 + 0.4 * libm::cos(a), 0.4 * libm::sin(a)]
        };
        on_xz((0..n).map(|i| line(corner(i), corner(i + 1))).collect())
    };
    let (twenty_one, five_hundred_and_one) = (polygon(21), polygon(501));
    for (what, sent, axis, pitch, whole) in [
        ("too steep", &near, z, 200.0, 4),
        ("an axis along the normal", &disc, along_normal, 5.0, 4),
        ("an axis point off the plane", &disc, off_the_plane, 5.0, 4),
        ("two faces", &two, z, 5.0, 4),
        ("21 edges at 100 turns", &twenty_one, z, 5.0, 100),
        ("501 edges", &five_hundred_and_one, z, 5.0, 1),
    ] {
        let refused = helix_refusal(&real, sent, axis, pitch, whole);
        assert_eq!(refused.0, silico_core::ErrorCode::InvalidInput, "{what}");
        assert_eq!(
            helix_refusal(&fake, sent, axis, pitch, whole),
            refused,
            "{what}"
        );
    }
}

/// A helix's elements by their roles: each face's edges, outer edges, each edge's vertices,
/// and the solid's faces, every element named by where it came from in the profile, how
/// (its start, or generated at a turn, and of which kind), so two kernels that number them
/// differently can be compared.
fn helix_adjacency(history: &History) -> BTreeSet<String> {
    let mut roles: BTreeMap<ElementRef, String> = BTreeMap::new();
    let [input] = history.inputs.as_slice() else {
        panic!("not one input")
    };
    for (kind, fates) in [
        ("face", &input.faces),
        ("edge", &input.edges),
        ("vertex", &input.vertices),
    ] {
        for (n, fate) in (1..).zip(fates) {
            for (how, reported) in fate
                .modified
                .iter()
                .map(|r| ("start", r))
                .chain(fate.generated.iter().map(|r| ("at", r)))
            {
                let role = format!(
                    "{kind}{n} {how} {} {:?}",
                    reported.position, reported.element.kind
                );
                assert!(
                    roles.insert(reported.element, role).is_none(),
                    "{:?} has two roles",
                    reported.element
                );
            }
        }
    }
    let role = |kind, index: u32| -> String {
        roles
            .get(&ElementRef { kind, index })
            .cloned()
            .unwrap_or_else(|| panic!("{kind:?}{index} has no role"))
    };
    let t = &history.topology;
    let mut facts = BTreeSet::new();
    for (lists, owner, member, how) in [
        (
            &t.face_edges,
            ElementKind::Face,
            ElementKind::Edge,
            "bounds",
        ),
        (
            &t.outer_edges,
            ElementKind::Face,
            ElementKind::Edge,
            "outer of",
        ),
        (
            &t.edge_vertices,
            ElementKind::Edge,
            ElementKind::Vertex,
            "ends",
        ),
        (
            &t.solid_faces,
            ElementKind::Solid,
            ElementKind::Face,
            "faces",
        ),
    ] {
        for (n, list) in (1..).zip(lists) {
            for &m in list {
                facts.insert(format!("{} {how} {}", role(member, m), role(owner, n)));
            }
        }
    }
    facts
}

/// What `kernel` refuses of `whole` turns at `pitch` of `sent`'s faces about `axis`: its code
/// and parameter.
fn helix_refusal<K: Kernel>(
    kernel: &K,
    sent: &FaceRegions,
    axis: silico_core::kernel::Axis,
    pitch: f64,
    whole: u32,
) -> (silico_core::ErrorCode, Option<String>) {
    let faces = done(kernel.submit(
        kernel.generation(),
        KernelRequest::make_faces(sent).unwrap(),
    ));
    let request = KernelRequest::helix(
        &faces.shape,
        axis,
        pitch,
        whole,
        0.0,
        silico_core::kernel::Hand::Right,
        false,
    )
    .unwrap();
    let error = kernel
        .submit(kernel.generation(), request)
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no outcome within a minute"))
        .done()
        .expect("superseded")
        .unwrap_err();
    (error.code(), error.parameter().map(str::to_owned))
}

#[test]
fn the_fakes_helix_box_reaches_its_farthest_corner_and_its_steepness_reads_its_centre() {
    // The fake's helix, worked by hand from its own rule (mutants of #667 survived both):
    // its box is its centre ± (the profile box's farthest corner from the axis's point, plus
    // half the height), its centre on the axis, half the height up from the profile's; and
    // its steepness is measured from the profile box's centre to the axis.
    use silico_core::kernel::{Axis, Hand};
    let fake = FakeKernel::new(2).unwrap();
    let square = |x: [f64; 2], y: [f64; 2]| {
        let line = |start, end| Curve::Line { start, end };
        FaceRegions {
            plane: SketchPlane::Xz,
            regions: vec![Region {
                outer: vec![
                    line([x[0], y[0]], [x[1], y[0]]),
                    line([x[1], y[0]], [x[1], y[1]]),
                    line([x[1], y[1]], [x[0], y[1]]),
                    line([x[0], y[1]], [x[0], y[0]]),
                ],
                holes: vec![],
            }],
        }
    };
    let sweep = |sent: &FaceRegions, axis: Axis, pitch: f64| {
        let faces = done(fake.submit(fake.generation(), KernelRequest::make_faces(sent).unwrap()));
        let request =
            KernelRequest::helix(&faces.shape, axis, pitch, 4, 0.0, Hand::Right, false).unwrap();
        fake.submit(fake.generation(), request)
            .wait_timeout(Duration::from_secs(60))
            .unwrap_or_else(|_| panic!("no outcome within a minute"))
            .done()
            .expect("superseded")
    };
    let z = Axis {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    };
    // A square x 9 to 11 on xz, z 2 to 4 (its farthest corner (11, 0, 4), all its highs) and
    // z -4 to -2 (its farthest (11, 0, -4), high in x and low in z), 4 turns at pitch 5: the
    // height 20, the reach √(11² + 4²) + 10, the centre z 3 + 10 and -3 + 10.
    let reach = 137f64.sqrt() + 10.0;
    for (y, centre) in [([2.0, 4.0], 13.0), ([-4.0, -2.0], 7.0)] {
        let swept = sweep(&square([9.0, 11.0], y), z, 5.0).unwrap();
        let summary = done(fake.submit(fake.generation(), KernelRequest::summarize(&swept.shape)));
        let [low, high] = summary.bounds.unwrap();
        let want = [
            [-reach, -reach, centre - reach],
            [reach, reach, centre + reach],
        ];
        for k in 0..3 {
            assert!(
                (low[k] - want[0][k]).abs() <= 1e-12 && (high[k] - want[1][k]).abs() <= 1e-12,
                "z {y:?}: the box [{low:?}, {high:?}], by hand {want:?}"
            );
        }
    }
    // The same square, z 2 to 4, about the z axis through (2, 0, 0): its corners from that
    // point x 7 to 9 and z 2 to 4, the farthest (9, 0, 4), √97 from it; the centre (2, 0, 13),
    // on the axis, 3 + 10 up. (From the point's mirror, the farthest would be √185.)
    let off = Axis {
        origin: [2.0, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    let reach = 97f64.sqrt() + 10.0;
    let swept = sweep(&square([9.0, 11.0], [2.0, 4.0]), off, 5.0).unwrap();
    let summary = done(fake.submit(fake.generation(), KernelRequest::summarize(&swept.shape)));
    let [low, high] = summary.bounds.unwrap();
    let want = [
        [2.0 - reach, -reach, 13.0 - reach],
        [2.0 + reach, reach, 13.0 + reach],
    ];
    for k in 0..3 {
        assert!(
            (low[k] - want[0][k]).abs() <= 1e-12 && (high[k] - want[1][k]).abs() <= 1e-12,
            "off the origin: the box [{low:?}, {high:?}], by hand {want:?}"
        );
    }
    // A square x 9 to 11, z -1 to 1, about the same axis: its centre 8 from the axis, so a
    // pitch of 150 × 8 = 1200 at most: 1199 builds, 1201 is too steep.
    let centred = square([9.0, 11.0], [-1.0, 1.0]);
    assert!(sweep(&centred, off, 1199.0).is_ok());
    let error = sweep(&centred, off, 1201.0).unwrap_err();
    assert_eq!(error.parameter(), Some("pitch"), "{error:?}");
}
