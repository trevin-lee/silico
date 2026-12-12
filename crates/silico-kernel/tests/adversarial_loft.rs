//! M6.L2, the loft through the kernel attacked (`/break-it`): a section the core's matching
//! sends wrongly, built by OCCT and measured against its volume by hand; hostile sections
//! through a real worker, each refused as data with the worker still lofting after; and the
//! fake kernel's counts against the real kernel's on lofts the existing cases leave out.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
use std::path::Path;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::document::ElementId;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    Blob, BuiltData, Curve, FaceRegions, Kernel, KernelRequest, LoftSection, Primitive, Region,
    ShapeData, ShapeSummary, SketchPlane,
};
use silico_core::loft::{LoopCurve, Matched, Section, match_sections};
use silico_core::pool::{KernelPool, Pending};
use silico_kernel::{LoftPart, Shape, loft, make_faces, summarize};
use silico_protocol::FaceFrame;

fn id(prefix: char, n: usize) -> ElementId {
    ElementId::new(&format!("{prefix}{n:07}")).unwrap()
}

fn level(z: f64) -> SketchPlane {
    SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, z],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    })
}

/// The square [−5, 5]² counter-clockwise, its right side bitten by a clockwise arc about
/// (10, 0) of radius √50 (a quarter turn, from −135° to −225°): 100 − 25(π/2 − 1) mm².
fn bitten_square(first: usize) -> Vec<LoopCurve> {
    let p = [[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let line = |i: usize| LoopCurve {
        id: id('n', first + i),
        ends: Some([id('p', first + i), id('p', first + (i + 1) % 4)]),
        sent: Curve::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        },
    };
    vec![
        line(0),
        LoopCurve {
            id: id('a', first + 1),
            ends: Some([id('p', first + 1), id('p', first + 2)]),
            sent: Curve::Arc {
                center: [10.0, 0.0],
                start: p[1],
                end: p[2],
                radius: 50f64.sqrt(),
                start_angle: -3.0 * FRAC_PI_4,
                end_angle: -5.0 * FRAC_PI_4,
            },
        },
        line(2),
        line(3),
    ]
}

const BITTEN_AREA: f64 = 100.0 - 25.0 * (FRAC_PI_2 - 1.0);

#[test]
fn a_bitten_square_lofted_to_itself_is_its_prism() {
    // The face drawn, made directly: its area the hand's, so the kernel takes the arc as the
    // profile walks it.
    let drawn = make_faces(&FaceRegions {
        plane: level(0.0),
        regions: vec![Region {
            outer: bitten_square(1).iter().map(|c| c.sent).collect(),
            holes: vec![],
        }],
    })
    .unwrap();
    let area = summarize(&drawn.shape).unwrap().area;
    assert!((area - BITTEN_AREA).abs() < 1e-9, "{area}");
    // Broke (break-it): through the core's matching (the same section 20 above: four curves each,
    // matched corner to corner) the bite is sent as its circle's other three quarters, and
    // OCCT builds a valid prism of 20 × 242.81 = 4,856.19 mm³ instead of 20 × 85.73 =
    // 1,714.60: a silently wrong solid.
    let sections = [
        Section::Face {
            plane: level(0.0),
            outer: bitten_square(1),
            hole: None,
        },
        Section::Face {
            plane: level(20.0),
            outer: bitten_square(11),
            hole: None,
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let shapes: Vec<Shape> = matched
        .iter()
        .map(|m| match m {
            Matched::Face { regions, .. } => make_faces(regions).unwrap().shape,
            Matched::Point(_) => panic!("a point"),
        })
        .collect();
    let parts: Vec<LoftPart> = shapes.iter().map(LoftPart::Face).collect();
    let built = loft(&parts, true, false).unwrap();
    let s = summarize(&built.shape).unwrap();
    assert!(s.valid);
    assert!(
        (s.volume - 20.0 * BITTEN_AREA).abs() < 1e-6,
        "the prism of the bitten square is {} mm³, not {}",
        s.volume,
        20.0 * BITTEN_AREA
    );
}

fn square_curves(h: f64, clockwise: bool) -> Vec<Curve> {
    let mut p = [[-h, -h], [h, -h], [h, h], [-h, h]];
    if clockwise {
        p.reverse();
    }
    (0..4)
        .map(|i| Curve::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}

fn circle_curves(c: [f64; 2], r: f64) -> Vec<Curve> {
    vec![Curve::Circle {
        center: c,
        radius: r,
    }]
}

fn regions(plane: SketchPlane, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
    FaceRegions {
        plane,
        regions: vec![Region { outer, holes }],
    }
}

#[test]
fn hostile_sections_through_the_worker_are_refused_as_data_and_the_worker_lofts_after() {
    let mut k = super::kernel::kernel();
    let mut faces = |r: FaceRegions| k.run(KernelRequest::make_faces(&r).unwrap()).unwrap().shape;
    let square = faces(regions(level(0.0), square_curves(5.0, false), vec![]));
    let square_up = faces(regions(level(10.0), square_curves(5.0, false), vec![]));
    let disc = faces(regions(level(0.0), circle_curves([0.0; 2], 5.0), vec![]));
    let two_holes = faces(regions(
        level(10.0),
        square_curves(5.0, false),
        vec![
            circle_curves([-2.5, 0.0], 1.0),
            circle_curves([2.5, 0.0], 1.0),
        ],
    ));
    let block = k
        .make(Primitive::Box {
            dx: 10.0,
            dy: 10.0,
            dz: 10.0,
        })
        .unwrap();
    let garbage = ShapeData::checked(Blob::inline(b"not a B-rep".to_vec()), true);
    let empty = ShapeData::checked(Blob::inline(Vec::new()), true);
    let f = LoftSection::Face;
    let p = LoftSection::Point;
    let cone = [f(disc.clone()), p([0.0, 0.0, 15.0])];
    // Each case: its sections, and the code and parameter it must come back with (`None` for
    // any parameter).
    let cases: Vec<(&str, Vec<LoftSection>, ErrorCode, Option<&str>)> = vec![
        (
            "a solid",
            vec![f(square.clone()), f(block.clone())],
            ErrorCode::InvalidInput,
            Some("sections"),
        ),
        (
            "two holes",
            vec![f(two_holes.clone()), f(square.clone())],
            ErrorCode::InvalidInput,
            Some("sections"),
        ),
        (
            "bytes that aren't a B-rep",
            vec![f(square.clone()), f(garbage)],
            ErrorCode::InvalidInput,
            None,
        ),
        (
            "no bytes",
            vec![f(empty), f(square.clone())],
            ErrorCode::InvalidInput,
            None,
        ),
        (
            "a point on the square's corner",
            vec![f(square.clone()), p([5.0, 5.0, 0.0])],
            ErrorCode::KernelFailed,
            None,
        ),
        // OCCT builds this one, invalid: refused as the result.
        (
            "a point on the circle's vertex",
            vec![f(disc.clone()), p([5.0, 0.0, 0.0])],
            ErrorCode::InvalidResult,
            None,
        ),
        (
            "the square twice in one place, closed",
            vec![f(square.clone()), f(square.clone()), f(square_up.clone())],
            ErrorCode::KernelFailed,
            None,
        ),
    ];
    for (what, sections, code, parameter) in cases {
        let closed = what.ends_with("closed");
        let result = k.loft(&sections, true, closed);
        let Err(error) = result else {
            panic!("{what}: built")
        };
        assert_eq!(error.code(), code, "{what}: {error:?}");
        if let Some(parameter) = parameter {
            assert_eq!(error.parameter(), Some(parameter), "{what}: {error:?}");
        }
        assert!(!error.message().is_empty(), "{what}");
        let built = k.loft(&cone, true, false);
        assert!(built.is_ok(), "{what}: the worker lofts no more: {built:?}");
    }
    // A point in the face's own plane, at its centre: OCCT's loft of no height. Refused
    // somehow, never a solid of no volume.
    match k.loft(&[f(square.clone()), p([0.0, 0.0, 0.0])], true, false) {
        Ok(built) => {
            let s = k.summarize(&built.shape).unwrap();
            panic!("a point in the face's plane lofted: {s:?}");
        }
        Err(error) => assert!(
            matches!(
                error.code(),
                ErrorCode::KernelFailed | ErrorCode::InvalidResult | ErrorCode::InvalidInput
            ),
            "{error:?}"
        ),
    }
    assert!(k.loft(&cone, true, false).is_ok());
}

fn pool() -> KernelPool {
    KernelPool::start_on_demand(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker")), 2).unwrap()
}

fn done<T>(pending: Pending<T>) -> T {
    let outcome = pending
        .wait_timeout(Duration::from_secs(60))
        .unwrap_or_else(|_| panic!("no outcome within a minute"));
    outcome.done().expect("superseded").unwrap()
}

fn built<K: Kernel>(kernel: &K, request: KernelRequest<BuiltData>) -> BuiltData {
    done(kernel.submit(kernel.generation(), request))
}

fn summary<K: Kernel>(kernel: &K, shape: &ShapeData) -> ShapeSummary {
    done(kernel.submit(kernel.generation(), KernelRequest::summarize(shape)))
}

/// A section of a case: faces of one region, or a point.
type Sent = Result<FaceRegions, [f64; 3]>;

fn sent<K: Kernel>(kernel: &K, sections: &[Sent]) -> Vec<LoftSection> {
    sections
        .iter()
        .map(|s| match s {
            Ok(r) => LoftSection::Face(built(kernel, KernelRequest::make_faces(r).unwrap()).shape),
            Err(p) => LoftSection::Point(*p),
        })
        .collect()
}

#[test]
fn the_fakes_counts_are_the_kernels_on_points_at_both_ends_rings_and_smoothed_triangles() {
    let real = pool();
    let fake = FakeKernel::new(2).unwrap();
    let square = |z: f64, h: f64| Ok(regions(level(z), square_curves(h, false), vec![]));
    let disc = |z: f64, r: f64| Ok(regions(level(z), circle_curves([0.0; 2], r), vec![]));
    let triangle = |z: f64, s: f64| {
        let p = [[-s, -s], [s, -s], [0.0, s]];
        Ok(regions(
            level(z),
            (0..3)
                .map(|i| Curve::Line {
                    start: p[i],
                    end: p[(i + 1) % 3],
                })
                .collect(),
            vec![],
        ))
    };
    let bored = |z: f64| {
        Ok(regions(
            level(z),
            square_curves(10.0, false),
            vec![square_curves(2.0, true)],
        ))
    };
    // Three squares round the z axis, each on a plane through it, 120° apart.
    let ring: Vec<Sent> = (0..3)
        .map(|k| {
            let a = f64::from(k) * 120f64.to_radians();
            let out = [libm::cos(a), libm::sin(a), 0.0];
            Ok(regions(
                SketchPlane::Face(FaceFrame {
                    origin: out.map(|c| 20.0 * c),
                    x: [0.0, 0.0, 1.0],
                    y: out,
                }),
                square_curves(5.0, false),
                vec![],
            ))
        })
        .collect();
    let cases: Vec<(&str, Vec<Sent>, bool, bool)> = vec![
        (
            "a point, a square, a point, ruled",
            vec![
                Err([0.0, 0.0, -10.0]),
                square(0.0, 5.0),
                Err([0.0, 0.0, 10.0]),
            ],
            true,
            false,
        ),
        (
            "a point, a square, a point, smoothed",
            vec![
                Err([0.0, 0.0, -10.0]),
                square(0.0, 5.0),
                Err([0.0, 0.0, 10.0]),
            ],
            false,
            false,
        ),
        (
            "a point, a disc, a point, ruled",
            vec![
                Err([0.0, 0.0, -10.0]),
                disc(0.0, 5.0),
                Err([0.0, 0.0, 10.0]),
            ],
            true,
            false,
        ),
        (
            "a point, a disc, a point, smoothed",
            vec![
                Err([0.0, 0.0, -10.0]),
                disc(0.0, 5.0),
                Err([0.0, 0.0, 10.0]),
            ],
            false,
            false,
        ),
        (
            "a disc to a point, smoothed",
            vec![disc(0.0, 5.0), Err([0.0, 0.0, 15.0])],
            false,
            false,
        ),
        (
            "four triangles, smoothed",
            vec![
                triangle(0.0, 5.0),
                triangle(10.0, 7.0),
                triangle(20.0, 5.0),
                triangle(30.0, 6.0),
            ],
            false,
            false,
        ),
        (
            "a point and three squares, smoothed",
            vec![
                Err([0.0, 0.0, -10.0]),
                square(0.0, 5.0),
                square(10.0, 7.0),
                square(20.0, 5.0),
            ],
            false,
            false,
        ),
        ("three squares in a ring, closed", ring, true, true),
        (
            "two bored squares",
            vec![bored(0.0), bored(20.0)],
            true,
            false,
        ),
    ];
    // Broke (break-it): smoothed, a point at an end of a square gives OCCT a degenerate edge in each
    // wall at the point (a point at each end: 4 faces, 12 edges, 2 vertices; a point and three
    // squares: 5/12/5), where the fake gives a point's degenerate edge only to a loop of one
    // edge (a circle), so its 4/4/2 and 5/8/5 aren't the kernel's. Ruled, the same sections
    // agree.
    let mut wrong = Vec::new();
    for (what, sections, ruled, closed) in cases {
        let from_real = built(
            &real,
            KernelRequest::loft(&sent(&real, &sections), ruled, closed).unwrap(),
        );
        let from_fake = built(
            &fake,
            KernelRequest::loft(&sent(&fake, &sections), ruled, closed).unwrap(),
        );
        let s = summary(&real, &from_real.shape);
        assert!(s.valid, "{what}: the kernel's is invalid");
        let r = from_real.history.result;
        assert_eq!(
            (s.faces, s.edges, s.vertices),
            (r.faces, r.edges, r.vertices),
            "{what}: the kernel's history against its shape"
        );
        let shape = |h: &silico_core::kernel::History| {
            (
                h.result,
                h.inputs
                    .iter()
                    .map(|i| (i.faces.len(), i.edges.len(), i.vertices.len()))
                    .collect::<Vec<_>>(),
            )
        };
        if shape(&from_fake.history) != shape(&from_real.history) {
            wrong.push(format!(
                "{what}: the fake's {:?}, the kernel's {:?}",
                shape(&from_fake.history),
                shape(&from_real.history)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
