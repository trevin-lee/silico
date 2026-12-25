//! M2.3: the in-memory kernel. Core tests run on it without OCCT, through the same
//! [`Kernel`] trait the worker pool implements, and see every call it was given. Expected
//! values are written by hand: OCCT's element counts for each primitive (checked against
//! the real kernel in silico-kernel's tests/fake_kernel.rs), and shapes described as built.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::echo::{echo, echoed};
use super::model::WAIT;

use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    Axis, Blob, BooleanOp, BuiltData, ClientId, Clients, CopiesOp, Curve, ElementCounts,
    ElementKind, FaceRegions, Generation, Kernel, KernelRequest, Op, Placement, Primitive, Region,
    ShapeData, SketchPlane, ThickJoin,
};
use silico_core::pool::Outcome;
use silico_protocol::PointPlace;

fn done<T: std::fmt::Debug>(outcome: Outcome<T>) -> T {
    match outcome {
        Outcome::Done(result) => result.unwrap(),
        Outcome::Superseded => panic!("superseded"),
    }
}

fn run<K: Kernel, T: Send + std::fmt::Debug + 'static>(kernel: &K, request: KernelRequest<T>) -> T {
    done(kernel.submit(kernel.generation(), request).wait())
}

fn block(dx: f64, dy: f64, dz: f64) -> Primitive {
    Primitive::Box { dx, dy, dz }
}

/// The design's example part: a block with a pin cut from it.
fn holed_block<K: Kernel>(kernel: &K) -> BuiltData {
    let block = run(
        kernel,
        KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap(),
    );
    let pin = run(
        kernel,
        KernelRequest::make(Primitive::Cylinder {
            radius: 2.5,
            height: 12.0,
        })
        .unwrap(),
    );
    let pin = run(
        kernel,
        KernelRequest::translate(&pin, [20.0, 10.0, -1.0]).unwrap(),
    );
    run(
        kernel,
        KernelRequest::boolean(BooleanOp::Cut, &block, &pin.shape),
    )
}

fn counts(faces: u32, edges: u32, vertices: u32, solids: u32) -> ElementCounts {
    ElementCounts {
        faces,
        edges,
        vertices,
        solids,
    }
}

#[test]
fn a_shapes_edges_are_asked_for_their_sides_by_its_own_faces() {
    // A cylinder's Edge1 is its wall's seam, Face1 alone's; its Edge3 its wall's and its other
    // end's, Face3's. A box's Edge12 is Face4's and Face6's.
    let kernel = FakeKernel::new(1).unwrap();
    let cylinder = Primitive::Cylinder {
        radius: 1.0,
        height: 2.0,
    };
    for (primitive, edge, faces) in [
        (cylinder, 1, [1, 1]),
        (cylinder, 3, [1, 3]),
        (block(1.0, 2.0, 3.0), 12, [4, 6]),
    ] {
        let shape = run(&kernel, KernelRequest::make(primitive).unwrap());
        let at = [f64::from(edge), 0.5, 0.0];
        let sides = run(
            &kernel,
            KernelRequest::edge_sides(&shape, edge, at).unwrap(),
        );
        assert_eq!(sides.at, at);
        assert_eq!(sides.sides.map(|side| side.face), faces);
    }
}

#[test]
fn a_part_is_built_symbolically_and_described_as_built() {
    let kernel = FakeKernel::new(2).unwrap();
    let hole = holed_block(&kernel);
    assert_eq!(
        FakeKernel::describe(&hole.shape).as_deref(),
        Some("cut(box(40, 20, 10), translate(cylinder(2.5, 12), 20, 10, -1))")
    );
    assert_eq!(hole.shape.valid(), Some(true));
    // A box's 6, 12, 8 and a cylinder's 3, 3, 2, side by side, one solid (D2: the fake's
    // booleans are one solid, Fable's decision of 2026-10-18; it was two).
    assert_eq!(FakeKernel::counts(&hole.shape), Some(counts(9, 15, 10, 1)));
}

#[test]
fn each_primitive_has_occts_element_counts() {
    let kernel = FakeKernel::new(1).unwrap();
    let cases = [
        (block(1.0, 2.0, 3.0), counts(6, 12, 8, 1)),
        (
            Primitive::Cylinder {
                radius: 1.0,
                height: 2.0,
            },
            counts(3, 3, 2, 1),
        ),
        (Primitive::Sphere { radius: 1.0 }, counts(1, 3, 2, 1)),
        (
            Primitive::Cone {
                radius1: 2.0,
                radius2: 1.0,
                height: 3.0,
            },
            counts(3, 3, 2, 1),
        ),
        (
            Primitive::Cone {
                radius1: 2.0,
                radius2: 0.0,
                height: 3.0,
            },
            counts(2, 3, 2, 1),
        ),
        (
            Primitive::Torus {
                major_radius: 5.0,
                minor_radius: 1.0,
            },
            counts(1, 2, 1, 1),
        ),
    ];
    for (primitive, expected) in cases {
        let shape = run(&kernel, KernelRequest::make(primitive).unwrap());
        assert_eq!(FakeKernel::counts(&shape), Some(expected), "{primitive:?}");
    }
}

#[test]
fn a_move_reports_each_element_modified_into_its_own_number_or_kept_by_nothing() {
    let kernel = FakeKernel::new(1).unwrap();
    let shape = run(&kernel, KernelRequest::make(block(1.0, 1.0, 1.0)).unwrap());
    let moved = run(
        &kernel,
        KernelRequest::translate(&shape, [1.0, 0.0, 0.0]).unwrap(),
    );
    let input = &moved.history.inputs[0];
    assert_eq!(
        (input.faces.len(), input.edges.len(), input.vertices.len()),
        (6, 12, 8)
    );
    for (n, fate) in input.edges.iter().enumerate() {
        assert_eq!(fate.kept, None);
        assert_eq!(fate.modified.len(), 1);
        assert_eq!(fate.modified[0].element.kind, ElementKind::Edge);
        assert_eq!(fate.modified[0].element.index as usize, n + 1);
        assert_eq!(fate.modified[0].position, 1);
        assert!(fate.generated.is_empty());
    }
    let still = run(
        &kernel,
        KernelRequest::translate(&shape, [0.0, 0.0, 0.0]).unwrap(),
    );
    let input = &still.history.inputs[0];
    for (n, fate) in input.faces.iter().enumerate() {
        assert_eq!(fate.kept, Some(n as u32 + 1));
        assert!(fate.modified.is_empty());
    }
    // A move by nothing is the shape it moved, as the kernel gives it back.
    assert_eq!(still.shape, shape);
}

#[test]
fn a_boolean_keeps_the_base_then_numbers_the_tools_elements_after_it() {
    let kernel = FakeKernel::new(1).unwrap();
    let hole = holed_block(&kernel);
    let [base, tool] = &hole.history.inputs[..] else {
        panic!("{:?}", hole.history)
    };
    assert_eq!(base.faces[5].kept, Some(6));
    assert_eq!(tool.faces[0].kept, Some(7));
    assert_eq!(tool.edges[2].kept, Some(15));
    assert_eq!(tool.vertices[1].kept, Some(10));
    // One solid: the fake's booleans hold to D2, as a feature's must (Fable's decision,
    // 2026-10-18; it was two, the inputs side by side).
    assert_eq!(hole.history.result, counts(9, 15, 10, 1));
}

#[test]
fn the_same_request_makes_the_same_bytes_on_any_fake_kernel() {
    let one = FakeKernel::new(1).unwrap();
    let other = FakeKernel::new(4).unwrap();
    let a = holed_block(&one);
    let b = holed_block(&other);
    assert_eq!(a.shape, b.shape);
    // A different value is a different shape.
    let c = run(
        &one,
        KernelRequest::make(block(40.0, 20.0, 10.000001)).unwrap(),
    );
    let d = run(&one, KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap());
    assert_ne!(c, d);
}

#[test]
fn every_call_is_recorded_with_its_generation_and_operation() {
    let kernel = FakeKernel::new(1).unwrap();
    kernel.advance(Generation(3));
    holed_block(&kernel);
    let calls = kernel.calls();
    let names: Vec<&str> = calls.iter().map(|c| c.op.name()).collect();
    assert_eq!(names, ["MakeBox", "MakeCylinder", "Translate", "Cut"]);
    assert!(calls.iter().all(|c| c.generation == Generation(3)));
    assert_eq!(
        calls[0].op,
        Op::MakePrimitive(Primitive::Box {
            dx: 40.0,
            dy: 20.0,
            dz: 10.0
        })
    );
}

#[test]
fn a_value_the_request_refuses_never_reaches_the_kernel() {
    let kernel = FakeKernel::new(1).unwrap();
    let error = KernelRequest::make(block(0.0, 1.0, 1.0)).err().unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert!(kernel.calls().is_empty());
}

#[test]
fn a_newer_generation_supersedes_requests_waiting_and_held() {
    let kernel = FakeKernel::new(1).unwrap();
    let hold = kernel.hold(|_| true);
    let first = kernel.submit(
        Generation(0),
        KernelRequest::make(block(1.0, 1.0, 1.0)).unwrap(),
    );
    assert!(kernel.wait_running(1, WAIT));
    let second = kernel.submit(
        Generation(0),
        KernelRequest::make(block(2.0, 2.0, 2.0)).unwrap(),
    );
    kernel.advance(Generation(1));
    assert!(matches!(first.wait(), Outcome::Superseded));
    assert!(matches!(second.wait(), Outcome::Superseded));
    // Only the first started; the second was dropped waiting.
    assert_eq!(kernel.calls().len(), 1);
    // A request for the superseded generation is superseded without starting.
    let late = kernel.submit(Generation(0), KernelRequest::echo(Blob::inline(vec![1])));
    assert!(matches!(late.wait(), Outcome::Superseded));
    assert_eq!(kernel.calls().len(), 1);
    drop(hold);
    let current = kernel.submit(Generation(1), KernelRequest::echo(Blob::inline(vec![2])));
    assert_eq!(done(current.wait()), Blob::inline(vec![2]));
}

#[test]
fn a_held_request_superseded_ends_before_it_stops_counting_as_running() {
    // A race, so run many times: a kernel that stopped counting a request before sending
    // its outcome fails in most runs of this.
    let kernel = FakeKernel::new(1).unwrap();
    let _hold = kernel.hold(|_| true);
    for round in 0..1000u64 {
        let held = kernel.submit(Generation(round), KernelRequest::echo(Blob::inline(vec![])));
        assert!(kernel.wait_running(1, WAIT));
        kernel.advance(Generation(round + 1));
        // Once it isn't running, its outcome has been sent: no wait for it.
        while kernel.wait_running(1, Duration::ZERO) {}
        assert!(
            matches!(held.try_take(), Ok(Outcome::Superseded)),
            "round {round}"
        );
    }
    assert!(!kernel.wait_running(1, Duration::from_millis(100)));
}

#[test]
fn a_request_queued_for_the_generation_advance_starts_survives_it() {
    let kernel = FakeKernel::new(1).unwrap();
    let hold = kernel.hold(|op| matches!(op, Op::Echo { data } if data.as_bytes() == [0]));
    let blocker = kernel.submit(Generation(1), KernelRequest::echo(Blob::inline(vec![0])));
    assert!(kernel.wait_running(1, WAIT));
    let queued = kernel.submit(Generation(1), KernelRequest::echo(Blob::inline(vec![1])));
    kernel.advance(Generation(1));
    hold.release();
    assert_eq!(done(blocker.wait()), Blob::inline(vec![0]));
    assert_eq!(done(queued.wait()), Blob::inline(vec![1]));
}

#[test]
fn requests_run_at_once_up_to_the_kernels_size() {
    let kernel = FakeKernel::new(2).unwrap();
    let hold = kernel.hold(|_| true);
    let pending: Vec<_> = (1..=3)
        .map(|n| {
            kernel.submit(
                Generation(0),
                KernelRequest::make(block(f64::from(n), 1.0, 1.0)).unwrap(),
            )
        })
        .collect();
    assert!(kernel.wait_running(2, WAIT));
    assert!(!kernel.wait_running(3, Duration::from_millis(100)));
    hold.release();
    for p in pending {
        done(p.wait());
    }
    assert_eq!(kernel.most_running(), 2);
}

#[test]
fn a_refused_request_comes_back_with_the_error_given() {
    let kernel = FakeKernel::new(1).unwrap();
    kernel.refuse(|op| {
        matches!(op, Op::MakePrimitive(Primitive::Sphere { .. })).then(|| {
            silico_core::Error::new(ErrorCode::KernelFailed, "MakeSphere failed")
                .with_cause("StdFail_NotDone")
        })
    });
    let outcome = kernel
        .submit(
            Generation(0),
            KernelRequest::make(Primitive::Sphere { radius: 1.0 }).unwrap(),
        )
        .wait();
    let Outcome::Done(Err(error)) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    assert_eq!(error.cause(), Some("StdFail_NotDone"));
    // Others are answered.
    run(&kernel, KernelRequest::make(block(1.0, 1.0, 1.0)).unwrap());
}

#[test]
fn an_operation_the_fake_doesnt_do_is_an_internal_error() {
    let kernel = FakeKernel::new(1).unwrap();
    let shape = run(&kernel, KernelRequest::make(block(1.0, 1.0, 1.0)).unwrap());
    let outcome = kernel
        .submit(Generation(0), KernelRequest::measure_as_freecad(&shape))
        .wait();
    let Outcome::Done(Err(error)) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(error.code(), ErrorCode::Internal);
    assert_eq!(
        error.message(),
        "the fake kernel doesn't do MeasureAsFreecad"
    );
}

#[test]
fn a_shape_one_fake_kernel_made_is_read_by_another_as_a_worker_reads_any_brep() {
    let first = FakeKernel::new(1).unwrap();
    let made = run(&first, KernelRequest::make(block(1.0, 1.0, 1.0)).unwrap());
    drop(first);
    let second = FakeKernel::new(1).unwrap();
    let moved = run(
        &second,
        KernelRequest::translate(&made, [1.0, 0.0, 0.0]).unwrap(),
    );
    assert_eq!(
        FakeKernel::describe(&moved.shape).as_deref(),
        Some("translate(box(1, 1, 1), 1, 0, 0)")
    );
}

#[test]
fn a_shape_whose_bytes_are_another_kernels_is_refused() {
    let kernel = FakeKernel::new(1).unwrap();
    let shape = ShapeData::checked(Blob::inline(b"not a shape".to_vec()), true);
    let outcome = kernel
        .submit(
            Generation(0),
            KernelRequest::translate(&shape, [1.0, 0.0, 0.0]).unwrap(),
        )
        .wait();
    let Outcome::Done(Err(error)) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(FakeKernel::describe(&shape), None);
}

#[test]
fn a_boolean_of_booleans_reads_back_as_built() {
    let kernel = FakeKernel::new(1).unwrap();
    let a = run(&kernel, KernelRequest::make(block(1.0, 2.0, 3.0)).unwrap());
    let b = run(
        &kernel,
        KernelRequest::make(Primitive::Sphere { radius: 1.0 }).unwrap(),
    );
    let c = run(
        &kernel,
        KernelRequest::make(Primitive::Cylinder {
            radius: 1.0,
            height: 2.0,
        })
        .unwrap(),
    );
    let moved = run(
        &kernel,
        KernelRequest::translate(&c, [1.0, 0.0, 0.0]).unwrap(),
    )
    .shape;
    let inner = run(&kernel, KernelRequest::boolean(BooleanOp::Cut, &b, &moved)).shape;
    let base = run(
        &kernel,
        KernelRequest::translate(&a, [0.0, 1.0, 0.0]).unwrap(),
    )
    .shape;
    let outer = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Fuse, &base, &inner),
    )
    .shape;
    assert_eq!(
        std::str::from_utf8(outer.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 1 2 3\ntranslate 0 0 1 0\nsphere 1\ncylinder 1 2\ntranslate 3 1 0 0\ncut 2 4\nfuse 1 5\n"
    );
    assert_eq!(
        FakeKernel::describe(&outer).as_deref(),
        Some(
            "fuse(translate(box(1, 2, 3), 0, 1, 0), cut(sphere(1), translate(cylinder(1, 2), 1, 0, 0)))"
        )
    );
    // And a boolean of that with itself, each input's steps shifted after the base's.
    let again = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Common, &outer, &outer),
    )
    .shape;
    assert_eq!(
        FakeKernel::describe(&again).as_deref(),
        Some(
            "common(fuse(translate(box(1, 2, 3), 0, 1, 0), cut(sphere(1), translate(cylinder(1, 2), 1, 0, 0))), fuse(translate(box(1, 2, 3), 0, 1, 0), cut(sphere(1), translate(cylinder(1, 2), 1, 0, 0))))"
        )
    );
}

#[test]
fn a_boolean_of_booleans_counts_every_input() {
    // A box (6, 12, 8), a sphere (1, 3, 2), a cylinder (3, 3, 2): every boolean has both
    // inputs' elements, so the counts are sums of those, by hand; and one solid, D2's (the
    // fake's booleans are one solid since Fable's decision of 2026-10-18).
    let kernel = FakeKernel::new(1).unwrap();
    let a = run(&kernel, KernelRequest::make(block(1.0, 2.0, 3.0)).unwrap());
    let b = run(
        &kernel,
        KernelRequest::make(Primitive::Sphere { radius: 1.0 }).unwrap(),
    );
    let c = run(
        &kernel,
        KernelRequest::make(Primitive::Cylinder {
            radius: 1.0,
            height: 2.0,
        })
        .unwrap(),
    );
    let inner = run(&kernel, KernelRequest::boolean(BooleanOp::Cut, &b, &c));
    // One solid, its base's (D2, as above).
    assert_eq!(inner.history.result, counts(4, 6, 4, 1));
    let outer = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Fuse, &a, &inner.shape),
    );
    assert_eq!(outer.history.result, counts(10, 18, 12, 1));
    let again = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Common, &outer.shape, &outer.shape),
    );
    assert_eq!(again.history.result, counts(20, 36, 24, 1));
    assert_eq!(
        FakeKernel::counts(&again.shape),
        Some(counts(20, 36, 24, 1))
    );
    let [base, tool] = &again.history.inputs[..] else {
        panic!("{:?}", again.history)
    };
    assert_eq!(base.faces.len(), 10);
    assert_eq!(tool.faces.len(), 10);
    assert_eq!(tool.faces[0].kept, Some(11));
    assert_eq!(tool.faces[9].kept, Some(20));
    let moved = run(
        &kernel,
        KernelRequest::translate(&outer.shape, [1.0, 0.0, 0.0]).unwrap(),
    );
    let last = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Cut, &moved.shape, &a),
    );
    assert_eq!(last.history.result, counts(16, 30, 20, 1));
}

#[test]
fn a_shapes_bytes_are_its_steps_one_to_a_line() {
    let kernel = FakeKernel::new(1).unwrap();
    let hole = holed_block(&kernel);
    assert_eq!(
        std::str::from_utf8(hole.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 40 20 10\ncylinder 2.5 12\ntranslate 1 20 10 -1\ncut 0 2\n"
    );
}

#[test]
fn dropping_the_kernel_ends_requests_waiting_and_held() {
    let kernel = FakeKernel::new(1).unwrap();
    let hold = kernel.hold(|_| true);
    let held = kernel.submit(Generation(0), KernelRequest::echo(Blob::inline(vec![])));
    assert!(kernel.wait_running(1, WAIT));
    let waiting = kernel.submit(Generation(0), KernelRequest::echo(Blob::inline(vec![])));
    drop(kernel);
    for pending in [held, waiting] {
        let Outcome::Done(Err(error)) = pending.wait() else {
            panic!("expected the stop's error")
        };
        assert_eq!(error.code(), ErrorCode::Internal);
        assert_eq!(
            error.message(),
            "the fake kernel stopped before Echo was done"
        );
        assert_eq!(
            error.suggestion(),
            Some("submit the request to a running fake kernel")
        );
    }
    drop(hold);
}

#[test]
fn moves_compose_as_the_kernels_locations_do() {
    let kernel = FakeKernel::new(1).unwrap();
    let unit = run(&kernel, KernelRequest::make(block(1.0, 1.0, 1.0)).unwrap());
    let moved = |shape: &ShapeData, offset| {
        run(&kernel, KernelRequest::translate(shape, offset).unwrap()).shape
    };
    // 0.1 then 0.2 is one move by 0.1 + 0.2 (0.30000000000000004), not by 0.3.
    let twice = moved(&moved(&unit, [0.1, 0.0, 0.0]), [0.2, 0.0, 0.0]);
    assert_eq!(twice, moved(&unit, [0.1 + 0.2, 0.0, 0.0]));
    assert_ne!(twice, moved(&unit, [0.3, 0.0, 0.0]));
    // Moved and moved back is the shape itself.
    let there = moved(&unit, [1.0, -2.0, 3.0]);
    assert_eq!(moved(&there, [-1.0, 2.0, -3.0]), unit);
    // A long chain is one move.
    let mut shape = unit.clone();
    for _ in 0..10_000 {
        shape = moved(&shape, [1.0, 0.0, 0.0]);
    }
    assert_eq!(
        FakeKernel::describe(&shape).as_deref(),
        Some("translate(box(1, 1, 1), 10000, 0, 0)")
    );
}

#[test]
fn the_fake_summarizes_a_shape_by_formula() {
    // Expected values worked in Python, from the formulas: πr²h, 2πrh + 2πr²; a cone's
    // πh(a² + ab + b²)/3 and π(a + b)·slant + πa² + πb², its centroid at
    // h(a² + 2ab + 3b²)/(4(a² + ab + b²)); 4πr³/3 and 4πr²; 2π²Rr² and 4π²Rr.
    let kernel = FakeKernel::new(1).unwrap();
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * b.abs().max(1.0);
    let summary = |primitive: Primitive, offset: [f64; 3]| {
        let shape = run(&kernel, KernelRequest::make(primitive).unwrap());
        let shape = run(&kernel, KernelRequest::translate(&shape, offset).unwrap()).shape;
        (run(&kernel, KernelRequest::summarize(&shape)), shape)
    };
    let (boxed, box_shape) = summary(block(2.0, 3.0, 4.0), [0.0; 3]);
    assert_eq!((boxed.volume, boxed.area), (24.0, 52.0));
    assert_eq!(boxed.center, [1.0, 1.5, 2.0]);
    assert_eq!(boxed.bounds, Some([[0.0; 3], [2.0, 3.0, 4.0]]));
    assert_eq!((boxed.faces, boxed.edges, boxed.vertices), (6, 12, 8));
    assert!(boxed.valid);
    let (cylinder, cylinder_shape) = summary(
        Primitive::Cylinder {
            radius: 1.0,
            height: 2.0,
        },
        [10.0, 0.0, 0.0],
    );
    assert!(
        close(cylinder.volume, std::f64::consts::TAU),
        "{cylinder:?}"
    );
    assert!(close(cylinder.area, 18.84955592153876), "{cylinder:?}");
    assert_eq!(cylinder.center, [10.0, 0.0, 1.0]);
    assert_eq!(cylinder.bounds, Some([[9.0, -1.0, 0.0], [11.0, 1.0, 2.0]]));
    assert_eq!(
        (cylinder.faces, cylinder.edges, cylinder.vertices),
        (3, 3, 2)
    );
    let (cone, _) = summary(
        Primitive::Cone {
            radius1: 2.0,
            radius2: 1.0,
            height: 3.0,
        },
        [0.0; 3],
    );
    assert!(close(cone.volume, 21.991148575128552), "{cone:?}");
    assert!(close(cone.area, 45.511728065337266), "{cone:?}");
    assert!(close(cone.center[2], 1.1785714285714286), "{cone:?}");
    assert_eq!(cone.bounds, Some([[-2.0, -2.0, 0.0], [2.0, 2.0, 3.0]]));
    let (sphere, _) = summary(Primitive::Sphere { radius: 2.0 }, [0.0; 3]);
    assert!(close(sphere.volume, 33.510321638291124), "{sphere:?}");
    assert!(close(sphere.area, 50.26548245743669), "{sphere:?}");
    assert_eq!(sphere.bounds, Some([[-2.0; 3], [2.0; 3]]));
    let (torus, _) = summary(
        Primitive::Torus {
            major_radius: 3.0,
            minor_radius: 1.0,
        },
        [0.0; 3],
    );
    assert!(close(torus.volume, 59.21762640653615), "{torus:?}");
    assert!(close(torus.area, 118.4352528130723), "{torus:?}");
    assert_eq!(torus.bounds, Some([[-4.0, -4.0, -1.0], [4.0, 4.0, 1.0]]));
    // The fake's boolean: both inputs, as if they didn't touch.
    let fused = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Fuse, &box_shape, &cylinder_shape),
    )
    .shape;
    let fused = run(&kernel, KernelRequest::summarize(&fused));
    assert!(close(fused.volume, 30.283185307179586), "{fused:?}");
    assert!(close(fused.area, 70.84955592153875), "{fused:?}");
    for (got, want) in
        fused
            .center
            .into_iter()
            .zip([2.8673289216775233, 1.188778513053746, 1.7925190087024974])
    {
        assert!(close(got, want), "{fused:?}");
    }
    assert_eq!(fused.bounds, Some([[0.0, -1.0, 0.0], [11.0, 3.0, 4.0]]));
    assert_eq!((fused.faces, fused.edges, fused.vertices), (9, 15, 10));
}

#[test]
fn the_fake_summarizes_a_cone_and_a_torus_of_any_radii_by_formula() {
    // Found by the milestone's mutation run: the cone above has a first radius of 2, where
    // a·a = a + a and 2a = 2 + a, and the torus a second radius of 1, where Rr² = Rr/r, so
    // those slips passed every test. Worked by hand: a cone of radii 3 and 1.5, 4 high, has
    // a² + ab + b² = 15.75, so a volume of 21π, a slant of √18.25, an area of
    // π(4.5·√18.25 + 11.25), and its centroid at 4·24.75/63 = 11/7; upside down (radii 1.5
    // and 3), the same volume, area, and bounds, its centroid at 4·38.25/63 = 17/7 (and the
    // bounds of its wider end, the second); a torus of radii 5 and 3 has a volume of 90π²
    // and an area of 60π².
    use std::f64::consts::PI;
    let kernel = FakeKernel::new(1).unwrap();
    let close = |a: f64, b: f64| (a - b).abs() <= 1e-12 * b.abs().max(1.0);
    let summary = |primitive: Primitive| {
        let shape = run(&kernel, KernelRequest::make(primitive).unwrap());
        run(&kernel, KernelRequest::summarize(&shape))
    };
    let cone = summary(Primitive::Cone {
        radius1: 3.0,
        radius2: 1.5,
        height: 4.0,
    });
    assert!(close(cone.volume, 21.0 * PI), "{cone:?}");
    assert!(
        close(cone.area, PI * (4.5 * 18.25f64.sqrt() + 11.25)),
        "{cone:?}"
    );
    assert_eq!(cone.center[..2], [0.0, 0.0]);
    assert!(close(cone.center[2], 11.0 / 7.0), "{cone:?}");
    assert_eq!(cone.bounds, Some([[-3.0, -3.0, 0.0], [3.0, 3.0, 4.0]]));
    let upside_down = summary(Primitive::Cone {
        radius1: 1.5,
        radius2: 3.0,
        height: 4.0,
    });
    assert!(close(upside_down.volume, 21.0 * PI), "{upside_down:?}");
    assert!(
        close(upside_down.area, PI * (4.5 * 18.25f64.sqrt() + 11.25)),
        "{upside_down:?}"
    );
    assert_eq!(upside_down.center[..2], [0.0, 0.0]);
    assert!(close(upside_down.center[2], 17.0 / 7.0), "{upside_down:?}");
    assert_eq!(
        upside_down.bounds,
        Some([[-3.0, -3.0, 0.0], [3.0, 3.0, 4.0]])
    );
    let torus = summary(Primitive::Torus {
        major_radius: 5.0,
        minor_radius: 3.0,
    });
    assert!(close(torus.volume, 90.0 * PI * PI), "{torus:?}");
    assert!(close(torus.area, 60.0 * PI * PI), "{torus:?}");
    assert_eq!(torus.center, [0.0; 3]);
    assert_eq!(torus.bounds, Some([[-8.0, -8.0, -3.0], [8.0, 8.0, 3.0]]));
}

fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

fn circle(center: [f64; 2], radius: f64) -> Curve {
    Curve::Circle { center, radius }
}

/// The `w` × `h` rectangle from the origin, counter-clockwise.
fn rectangle(w: f64, h: f64) -> Vec<Curve> {
    let p = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// A slot of half circles r 1 about (0, 0) and (4, 0), counter-clockwise: 8 + π.
fn slot() -> Vec<Curve> {
    use std::f64::consts::FRAC_PI_2;
    let arc = |center: [f64; 2], start, end, start_angle, end_angle| Curve::Arc {
        center,
        start,
        end,
        radius: 1.0,
        start_angle,
        end_angle,
    };
    vec![
        line([0.0, -1.0], [4.0, -1.0]),
        arc([4.0, 0.0], [4.0, -1.0], [4.0, 1.0], -FRAC_PI_2, FRAC_PI_2),
        line([4.0, 1.0], [0.0, 1.0]),
        arc(
            [0.0, 0.0],
            [0.0, 1.0],
            [0.0, -1.0],
            FRAC_PI_2,
            3.0 * FRAC_PI_2,
        ),
    ]
}

fn regions(plane: SketchPlane, regions: Vec<(Vec<Curve>, Vec<Vec<Curve>>)>) -> FaceRegions {
    FaceRegions {
        plane,
        regions: regions
            .into_iter()
            .map(|(outer, holes)| Region { outer, holes })
            .collect(),
    }
}

#[test]
fn faces_are_made_symbolically_with_their_areas_by_formula() {
    use std::f64::consts::PI;
    let kernel = FakeKernel::new(1).unwrap();
    // FreeCAD's FaceMakerBullseye cases, with their areas worked out by hand.
    let cases = [
        (
            vec![(rectangle(4.0, 3.0), vec![])],
            12.0,
            counts(1, 4, 4, 0),
        ),
        (
            vec![(rectangle(4.0, 3.0), vec![vec![circle([2.0, 1.5], 0.5)]])],
            12.0 - PI / 4.0,
            counts(1, 5, 5, 0),
        ),
        (
            vec![(
                rectangle(10.0, 6.0),
                vec![
                    vec![circle([2.0, 3.0], 0.5)],
                    vec![circle([5.0, 3.0], 1.0)],
                    vec![circle([8.0, 3.0], 0.75)],
                ],
            )],
            60.0 - 1.8125 * PI,
            counts(1, 7, 7, 0),
        ),
        (
            vec![
                (rectangle(10.0, 10.0), vec![vec![circle([5.0, 5.0], 4.0)]]),
                (vec![circle([5.0, 5.0], 2.0)], vec![]),
            ],
            100.0 - 12.0 * PI,
            counts(2, 6, 6, 0),
        ),
        (
            vec![(vec![circle([0.0, 0.0], 1.0)], vec![])],
            PI,
            counts(1, 1, 1, 0),
        ),
        (vec![(slot(), vec![])], 8.0 + PI, counts(1, 4, 4, 0)),
    ];
    // Every plane: the origin planes, and a face's frame, tilted 30° about X from (1, 2, 3)
    // (x +X, y (0, cos 30°, sin 30°)), on which a region's area is the same.
    let (c, s) = (libm::cos(PI / 6.0), libm::sin(PI / 6.0));
    let tilted = SketchPlane::Face(silico_protocol::FaceFrame {
        origin: [1.0, 2.0, 3.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, c, s],
    });
    for (sent, area, want) in cases {
        for plane in SketchPlane::ORIGIN_PLANES.into_iter().chain([tilted]) {
            let faces = regions(plane, sent.clone());
            let built = run(&kernel, KernelRequest::make_faces(&faces).unwrap());
            assert_eq!(FakeKernel::counts(&built.shape), Some(want));
            assert_eq!(built.history.result, want);
            let summary = run(&kernel, KernelRequest::summarize(&built.shape));
            assert!(
                (summary.area - area).abs() <= 1e-12 * area,
                "{plane:?}: {} for {area}",
                summary.area
            );
            assert_eq!(summary.volume, 0.0);
            // Every curve kept as the edge of its number; every point as a vertex.
            let input = &built.history.inputs[0];
            assert!(input.faces.is_empty());
            for (n, fate) in input.edges.iter().enumerate() {
                assert_eq!(fate.kept, Some(n as u32 + 1));
            }
            assert_eq!(input.vertices.len(), faces.points().count());
        }
    }
    // The rectangle with a hole, described, on XZ, where the sketch's y is +Z: its box.
    let faces = regions(
        SketchPlane::Xz,
        vec![(rectangle(4.0, 3.0), vec![vec![circle([2.0, 1.5], 0.5)]])],
    );
    let built = run(&kernel, KernelRequest::make_faces(&faces).unwrap());
    assert_eq!(
        FakeKernel::describe(&built.shape).as_deref(),
        Some("faces(xz, 1 regions, 5 curves)")
    );
    let summary = run(&kernel, KernelRequest::summarize(&built.shape));
    assert_eq!(summary.bounds, Some([[0.0, 0.0, 0.0], [4.0, 0.0, 3.0]]));
    // The slot's arcs reach past its points, to x = -1 and x = 5.
    let slotted = run(
        &kernel,
        KernelRequest::make_faces(&regions(SketchPlane::Yz, vec![(slot(), vec![])])).unwrap(),
    );
    let summary = run(&kernel, KernelRequest::summarize(&slotted.shape));
    assert_eq!(summary.bounds, Some([[0.0, -1.0, -1.0], [0.0, 5.0, 1.0]]));
}

#[test]
fn faces_on_a_face_frame_are_placed_on_it_and_read_back_as_written() {
    use silico_protocol::FaceFrame;
    let kernel = FakeKernel::new(1).unwrap();
    // A reversed top face's frame at z = 7: x −X, y +Y, so n −Z. The 4 × 3 rectangle from the
    // sketch's origin is x −4..0, y 0..3 at z = 7, 12 mm²: its box's low corner is where
    // the sketch's high x lands, so the box is taken in model space, not of the sketch's
    // low and high corners placed.
    let frame = FaceFrame {
        origin: [0.0, 0.0, 7.0],
        x: [-1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    };
    let faces = regions(
        SketchPlane::Face(frame),
        vec![(rectangle(4.0, 3.0), vec![])],
    );
    let built = run(&kernel, KernelRequest::make_faces(&faces).unwrap());
    assert_eq!(
        std::str::from_utf8(built.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nfaces frame 0 0 7 -1 0 0 0 1 0 region loop line 0 0 4 0 \
         line 4 0 4 3 line 4 3 0 3 line 0 3 0 0\n"
    );
    assert_eq!(
        FakeKernel::describe(&built.shape).as_deref(),
        Some("faces(frame, 1 regions, 4 curves)")
    );
    let summary = run(&kernel, KernelRequest::summarize(&built.shape));
    assert_eq!(summary.area, 12.0);
    assert_eq!(summary.bounds, Some([[-4.0, 0.0, 7.0], [0.0, 3.0, 7.0]]));
    // The same request, the same bytes, on another fake kernel; and swept 2 along n, down,
    // 24 mm³ from z = 5 to 7.
    let other = FakeKernel::new(1).unwrap();
    assert_eq!(
        run(&other, KernelRequest::make_faces(&faces).unwrap()),
        built
    );
    let pad = run(
        &other,
        KernelRequest::prism(&built.shape, [0.0; 3], [0.0, 0.0, -2.0]).unwrap(),
    );
    let summary = run(&other, KernelRequest::summarize(&pad.shape));
    assert_eq!(summary.volume, 24.0);
    assert_eq!(summary.bounds, Some([[-4.0, 0.0, 5.0], [0.0, 3.0, 7.0]]));
    // Along the frame's x, in its plane, no pad: refused as the kernel refuses it.
    let flat = kernel
        .submit(
            Generation(0),
            KernelRequest::prism(&built.shape, [0.0; 3], [-1.0, 0.0, 0.0]).unwrap(),
        )
        .wait();
    let Outcome::Done(Err(error)) = flat else {
        panic!("{flat:?}")
    };
    assert_eq!(error.parameter(), Some("vector"));
    // A frame the protocol refuses doesn't read back: its y twice a unit, x and y not
    // square, short of its nine numbers, or one of them not a number.
    for text in [
        "silico fake shape 1\nfaces frame 0 0 7 -1 0 0 0 2 0 region loop circle 0 0 1\n",
        "silico fake shape 1\nfaces frame 0 0 7 -1 0 0 -1 0 0 region loop circle 0 0 1\n",
        "silico fake shape 1\nfaces frame 0 0 7 -1 0 0 0 1 region loop circle 0 0 1\n",
        "silico fake shape 1\nfaces frame 0 0 7 -1 0 0 0 1 nan region loop circle 0 0 1\n",
    ] {
        let shape = ShapeData::checked(Blob::inline(text.as_bytes().to_vec()), true);
        assert_eq!(FakeKernel::describe(&shape), None, "{text}");
    }
    let good = "silico fake shape 1\nfaces frame 0 0 7 -1 0 0 0 1 0 region loop circle 0 0 1\n";
    let shape = ShapeData::checked(Blob::inline(good.as_bytes().to_vec()), true);
    assert_eq!(
        FakeKernel::describe(&shape).as_deref(),
        Some("faces(frame, 1 regions, 1 curves)")
    );
}

#[test]
fn faces_boxes_reach_as_far_as_their_circles_and_arcs_go() {
    use std::f64::consts::PI;
    let kernel = FakeKernel::new(1).unwrap();
    // Arcs r 5 about (2, 1), between points 3-4-5 from it, each closed by its chord.
    let arc = |start: [f64; 2], end: [f64; 2]| {
        let angle = |p: [f64; 2]| libm::atan2(p[1] - 1.0, p[0] - 2.0);
        let (start_angle, mut end_angle) = (angle(start), angle(end));
        if end_angle < start_angle {
            end_angle += 2.0 * PI;
        }
        vec![
            Curve::Arc {
                center: [2.0, 1.0],
                start,
                end,
                radius: 5.0,
                start_angle,
                end_angle,
            },
            line(end, start),
        ]
    };
    // a: the angle of (4, 3) from the centre; b: of (3, 4).
    let (a, b) = (libm::atan2(3.0, 4.0), libm::atan2(4.0, 3.0));
    // Each region, its area by hand, and its box on XY by hand. A segment of angle θ is
    // (r²/2)(θ − sin θ); sin 2a = sin 2b = 2·0.6·0.8 = 0.96.
    let cases = [
        // A ring: circles r 2 and r 1 about (5, 3). Its box is the outer circle's.
        (
            vec![(
                vec![circle([5.0, 3.0], 2.0)],
                vec![vec![circle([5.0, 3.0], 1.0)]],
            )],
            3.0 * PI,
            [[3.0, 1.0, 0.0], [7.0, 5.0, 0.0]],
        ),
        // From (6, 4) over the top to (−2, 4): past 90°, to y = 6.
        (
            vec![(arc([6.0, 4.0], [-2.0, 4.0]), vec![])],
            12.5 * (PI - 2.0 * a - 0.96),
            [[-2.0, 4.0, 0.0], [6.0, 6.0, 0.0]],
        ),
        // From (6, 4) round past the top, the left, and the bottom to (6, −2): past 90°,
        // 180°, and 270°, and not 360° (2π − a, short of it).
        (
            vec![(arc([6.0, 4.0], [6.0, -2.0]), vec![])],
            12.5 * (2.0 * PI - 2.0 * a + 0.96),
            [[-3.0, -4.0, 0.0], [6.0, 6.0, 0.0]],
        ),
        // From (−1, 5), at π − b, past the left to (−1, −3): past 180° only.
        (
            vec![(arc([-1.0, 5.0], [-1.0, -3.0]), vec![])],
            12.5 * (2.0 * b - 0.96),
            [[-3.0, -3.0, 0.0], [-1.0, 5.0, 0.0]],
        ),
    ];
    for (sent, area, bounds) in cases {
        let faces = regions(SketchPlane::Xy, sent);
        let built = run(&kernel, KernelRequest::make_faces(&faces).unwrap());
        let summary = run(&kernel, KernelRequest::summarize(&built.shape));
        assert!(
            (summary.area - area).abs() <= 1e-12 * area,
            "{} for {area}",
            summary.area
        );
        assert_eq!(summary.bounds, Some(bounds), "{faces:?}");
    }
}

#[test]
fn faces_read_back_and_move_as_any_fake_shape() {
    let kernel = FakeKernel::new(1).unwrap();
    let faces = regions(SketchPlane::Xy, vec![(slot(), vec![])]);
    let built = run(&kernel, KernelRequest::make_faces(&faces).unwrap());
    // The same request, the same bytes, on another fake kernel.
    let other = FakeKernel::new(1).unwrap();
    assert_eq!(
        run(&other, KernelRequest::make_faces(&faces).unwrap()),
        built
    );
    let moved = run(
        &kernel,
        KernelRequest::translate(&built.shape, [0.0, 0.0, 2.0]).unwrap(),
    );
    let summary = run(&kernel, KernelRequest::summarize(&moved.shape));
    assert_eq!(summary.bounds, Some([[-1.0, -1.0, 2.0], [5.0, 1.0, 2.0]]));
    assert_eq!(
        FakeKernel::describe(&moved.shape).as_deref(),
        Some("translate(faces(xy, 1 regions, 4 curves), 0, 0, 2)")
    );
}

#[test]
fn regions_that_cant_make_faces_never_reach_the_kernel() {
    let kernel = FakeKernel::new(1).unwrap();
    let mut open = rectangle(4.0, 3.0);
    open.pop();
    let mut nan = rectangle(4.0, 3.0);
    nan[0] = line([0.0, 0.0], [f64::NAN, 0.0]);
    let mut clockwise = rectangle(4.0, 3.0);
    clockwise.reverse();
    for c in &mut clockwise {
        if let Curve::Line { start, end } = c {
            std::mem::swap(start, end);
        }
    }
    let bad = [
        regions(SketchPlane::Xy, vec![]),
        regions(SketchPlane::Xy, vec![(open, vec![])]),
        regions(SketchPlane::Xy, vec![(nan, vec![])]),
        regions(SketchPlane::Xy, vec![(clockwise, vec![])]),
        regions(SketchPlane::Xy, vec![(vec![], vec![])]),
    ];
    for faces in &bad {
        let error = KernelRequest::make_faces(faces).err().unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.parameter(), Some("regions"));
        // Regions come from a profile, which refuses by name all the request does.
        assert_eq!(
            error.suggestion(),
            Some("send the faces of a profile the core made: this is a bug in the profile")
        );
    }
    assert!(kernel.calls().is_empty());
}

// --- Sweeps of faces (M3.6) -----------------------------------------------------------------

/// The fake's faces of `sent` on `plane`.
fn made_faces<K: Kernel>(
    kernel: &K,
    plane: SketchPlane,
    sent: Vec<(Vec<Curve>, Vec<Vec<Curve>>)>,
) -> BuiltData {
    run(
        kernel,
        KernelRequest::make_faces(&regions(plane, sent)).unwrap(),
    )
}

/// The line x = −10 along +y, in the XY plane, clear of faces on it near the origin.
fn beside() -> silico_core::kernel::Axis {
    silico_core::kernel::Axis {
        origin: [-10.0, 0.0, 0.0],
        direction: [0.0, 1.0, 0.0],
    }
}

fn z_axis() -> silico_core::kernel::Axis {
    silico_core::kernel::Axis {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    }
}

#[test]
fn a_sweep_reports_each_element_as_the_kernel_does_with_the_fakes_own_numbers() {
    use silico_core::kernel::SweepKind;
    use std::f64::consts::{FRAC_PI_2, TAU};
    let kernel = FakeKernel::new(1).unwrap();
    // A rectangle with a round hole: 1 face, 5 edges, 5 vertices.
    let faces = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(rectangle(4.0, 3.0), vec![vec![circle([2.0, 1.5], 0.5)]])],
    );
    let prism = run(
        &kernel,
        KernelRequest::prism(&faces.shape, [0.0, 0.0, -1.0], [0.0, 0.0, 2.0]).unwrap(),
    );
    // As the kernel's prism: twice the faces and the edges' sides; twice the edges and the
    // vertices' sides; twice the vertices; a solid.
    assert_eq!(prism.history.result, counts(7, 15, 10, 1));
    assert_eq!(FakeKernel::counts(&prism.shape), Some(counts(7, 15, 10, 1)));
    assert_eq!(prism.history.validate(1), Ok(()));
    assert_eq!(prism.history.sweep_fault(SweepKind::Prism), None);
    let input = &prism.history.inputs[0];
    // By the fake's numbering: the face starts at Face6, ends at Face7, sweeps Solid1; edge
    // 2 starts at Edge2, ends at Edge7, sweeps Face2; vertex 3 starts at Vertex3, ends at
    // Vertex8, sweeps Edge13.
    let reported = |list: &[silico_core::kernel::Reported]| -> Vec<String> {
        list.iter().map(|r| r.element.to_string()).collect()
    };
    assert_eq!(reported(&input.faces[0].modified), ["Face6"]);
    assert_eq!(reported(&input.faces[0].generated), ["Face7", "Solid1"]);
    assert_eq!(reported(&input.edges[1].modified), ["Edge2"]);
    assert_eq!(reported(&input.edges[1].generated), ["Edge7", "Face2"]);
    assert_eq!(reported(&input.vertices[2].modified), ["Vertex3"]);
    assert_eq!(
        reported(&input.vertices[2].generated),
        ["Vertex8", "Edge13"]
    );
    assert!(
        input
            .faces
            .iter()
            .chain(&input.edges)
            .chain(&input.vertices)
            .all(|f| f.kept.is_none())
    );
    // The hole's side face: its start and end circles and its seam's side edge.
    assert_eq!(prism.history.topology.face_edges[4], [5, 10, 15]);
    assert_eq!(
        FakeKernel::describe(&prism.shape).as_deref(),
        Some("prism(faces(xy, 1 regions, 5 curves), 0, 0, -1, 0, 0, 2)")
    );
    // A sweep the kernel would refuse as flat (about the faces' own normal, or along their
    // plane) is refused alike.
    for refused in [
        KernelRequest::revolution(&faces.shape, z_axis(), 0.0, FRAC_PI_2).unwrap(),
        KernelRequest::prism(&faces.shape, [0.0; 3], [1.0, 0.0, 0.0]).unwrap(),
    ] {
        let Outcome::Done(Err(error)) = kernel.submit(Generation(0), refused).wait() else {
            panic!("a flat sweep built")
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert!(
            error.suggestion().unwrap().contains("their plane"),
            "{error:?}"
        );
    }
    // A turn reports as a prism does; a whole turn, raw as the worker reports it: each edge
    // its seam as its start and its end, and its face, each vertex itself as its start and
    // its end, and its circle, the face nothing; paired, each end that is its start dropped.
    let turned = run(
        &kernel,
        KernelRequest::revolution(&faces.shape, beside(), 0.0, FRAC_PI_2).unwrap(),
    );
    assert_eq!(turned.history.result, counts(7, 15, 10, 1));
    assert_eq!(turned.history.sweep_fault(SweepKind::Turn), None);
    let whole = run(
        &kernel,
        KernelRequest::revolution(&faces.shape, beside(), 0.0, TAU).unwrap(),
    );
    assert_eq!(whole.history.result, counts(5, 10, 5, 1));
    assert_eq!(whole.history.validate(1), Ok(()));
    assert_eq!(
        whole.history.sweep_fault(SweepKind::WholeTurn).as_deref(),
        Some("Edge1 has 1 end counterparts in a WholeTurn sweep")
    );
    let input = &whole.history.inputs[0];
    assert_eq!(input.faces[0], Default::default());
    assert_eq!(reported(&input.edges[4].modified), ["Edge5"]);
    assert_eq!(reported(&input.edges[4].generated), ["Edge5", "Face5"]);
    assert_eq!(reported(&input.vertices[4].modified), ["Vertex5"]);
    assert_eq!(
        reported(&input.vertices[4].generated),
        ["Vertex5", "Edge10"]
    );
    let paired = whole.history.checked_sweep(SweepKind::WholeTurn).unwrap();
    let input = &paired.inputs[0];
    assert_eq!(input.faces[0], Default::default());
    assert_eq!(reported(&input.edges[4].modified), ["Edge5"]);
    assert_eq!(reported(&input.edges[4].generated), ["Face5"]);
    assert_eq!(reported(&input.vertices[4].modified), ["Vertex5"]);
    assert_eq!(reported(&input.vertices[4].generated), ["Edge10"]);
    // The circle's face: its seam, and its vertex's circle.
    assert_eq!(whole.history.topology.face_edges[4], [5, 10]);
}

#[test]
fn a_sweeps_measures_are_the_fakes_own_model_by_formula() {
    use std::f64::consts::{PI, TAU};
    let kernel = FakeKernel::new(1).unwrap();
    // A 4 × 3 rectangle on XZ (normal −Y), swept two sides 10 and 5: 12 × 15, from y = 5
    // to y = −10.
    let faces = made_faces(
        &kernel,
        SketchPlane::Xz,
        vec![(rectangle(4.0, 3.0), vec![])],
    );
    let prism = run(
        &kernel,
        KernelRequest::prism(&faces.shape, [0.0, 5.0, 0.0], [0.0, -15.0, 0.0]).unwrap(),
    );
    let s = run(&kernel, KernelRequest::summarize(&prism.shape));
    assert_eq!(s.volume, 180.0);
    assert_eq!(s.area, 2.0 * 12.0 + 14.0 * 15.0);
    assert_eq!(s.bounds, Some([[0.0, -10.0, 0.0], [4.0, 5.0, 3.0]]));
    assert_eq!(s.center, [2.0, -2.5, 1.5]);
    assert_eq!((s.faces, s.edges, s.vertices), (6, 12, 8));
    // A circle r 1 at 5 from the z axis, turned a whole turn: Pappus, 2π²·5·1.
    let ring = made_faces(
        &kernel,
        SketchPlane::Xz,
        vec![(vec![circle([5.0, 0.0], 1.0)], vec![])],
    );
    let torus = run(
        &kernel,
        KernelRequest::revolution(&ring.shape, z_axis(), 0.0, TAU).unwrap(),
    );
    let s = run(&kernel, KernelRequest::summarize(&torus.shape));
    assert!(
        (s.volume - 2.0 * PI * PI * 5.0).abs() < 1e-12,
        "{}",
        s.volume
    );
    assert!((s.area - 4.0 * PI * PI * 5.0).abs() < 1e-12, "{}", s.area);
    // Through all sizes by the protocol's rule from the fake's boxes: a 10 mm cube and a
    // square on XY in it, √300 × 2.02 long.
    let cube = run(
        &kernel,
        KernelRequest::make(block(10.0, 10.0, 10.0)).unwrap(),
    );
    let square = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(rectangle(2.0, 2.0), vec![])],
    );
    let through = run(
        &kernel,
        KernelRequest::prism_through_all(&square.shape, &cube, [0.0, 0.0, 1.0]).unwrap(),
    );
    let s = run(&kernel, KernelRequest::summarize(&through.shape));
    let length = silico_protocol::THROUGH_ALL_FACTOR * 300f64.sqrt();
    assert_eq!(s.volume, 4.0 * length);
    assert_eq!(s.bounds, Some([[0.0; 3], [2.0, 2.0, length]]));
}

#[test]
fn a_sweep_reads_back_as_built_and_only_faces_are_swept() {
    let kernel = FakeKernel::new(1).unwrap();
    let faces = made_faces(&kernel, SketchPlane::Yz, vec![(slot(), vec![])]);
    let prism = run(
        &kernel,
        KernelRequest::prism(&faces.shape, [0.0; 3], [3.0, 0.0, 0.0]).unwrap(),
    );
    // Another fake kernel reads it, and booleans of it read back.
    let other = FakeKernel::new(1).unwrap();
    let cube = run(
        &other,
        KernelRequest::make(block(10.0, 10.0, 10.0)).unwrap(),
    );
    let cut = run(
        &other,
        KernelRequest::boolean(BooleanOp::Cut, &cube, &prism.shape),
    );
    assert_eq!(
        FakeKernel::describe(&cut.shape).as_deref(),
        Some("cut(box(10, 10, 10), prism(faces(yz, 1 regions, 4 curves), 0, 0, 0, 3, 0, 0))")
    );
    let fused = run(
        &other,
        KernelRequest::boolean(BooleanOp::Fuse, &prism.shape, &cube),
    );
    assert!(FakeKernel::counts(&fused.shape).is_some());
    // A solid isn't faces, and neither is a sweep: refused as the kernel refuses them.
    for shape in [&cube, &prism.shape, &cut.shape] {
        let outcome = kernel
            .submit(
                Generation(0),
                KernelRequest::prism(shape, [0.0; 3], [0.0, 0.0, 1.0]).unwrap(),
            )
            .wait();
        let Outcome::Done(Err(error)) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput);
        assert_eq!(error.parameter(), Some("faces"));
    }
    // Bytes a request couldn't have made: a sweep that isn't of the faces before it, or of
    // values the kernel refuses.
    for text in [
        "silico fake shape 1\nbox 1 1 1\nprism 0 0 0 0 0 0 1\n",
        "silico fake shape 1\nfaces xy region loop circle 0 0 1\nprism 0 0 0 0 0 0 0\n",
        "silico fake shape 1\nfaces xy region loop circle 0 0 1\nrevolution 0 0 0 0 0 0 1 0 7\n",
        "silico fake shape 1\nfaces xy region loop circle 0 0 1\nprism 0 0 0 0 0 0 1 9\n",
        // A sweep as the first step, so of no step before it: refused, not panicked on.
        "silico fake shape 1\nprism 0 0 0 0 0 0 1\n",
        "silico fake shape 1\nrevolution 0 2 0 0 0 1 0 0 1\n",
    ] {
        let shape = ShapeData::checked(Blob::inline(text.as_bytes().to_vec()), true);
        assert_eq!(FakeKernel::describe(&shape), None, "{text}");
    }
    let good =
        "silico fake shape 1\nfaces xy region loop circle 0 0 1\nrevolution 0 2 0 0 0 1 0 0 1\n";
    let shape = ShapeData::checked(Blob::inline(good.as_bytes().to_vec()), true);
    assert_eq!(
        FakeKernel::describe(&shape).as_deref(),
        Some("revolution(faces(xy, 1 regions, 1 curves), 2, 0, 0, 0, 1, 0, 0, 1)")
    );
}

#[test]
fn a_partial_turn_an_offset_prism_and_a_pocket_measure_by_the_fakes_own_model() {
    // Mutants that survived M3.6's round 1, each worked out by hand from the model
    // (`Measured::swept`, `Measured::less`).
    use std::f64::consts::{FRAC_PI_2, PI};
    let kernel = FakeKernel::new(1).unwrap();
    let close = |got: f64, want: f64, what: &str| {
        assert!(
            (got - want).abs() <= 1e-12 * want.abs().max(1.0),
            "{what}: {got} for {want}"
        );
    };
    // A 4 × 3 rectangle on XY from the origin, swept from 5 below the plane to 10 above:
    // the box of the faces at its start and its end, z −5 to 10.
    let square = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(rectangle(4.0, 3.0), vec![])],
    );
    let prism = run(
        &kernel,
        KernelRequest::prism(&square.shape, [0.0, 0.0, -5.0], [0.0, 0.0, 15.0]).unwrap(),
    );
    let s = run(&kernel, KernelRequest::summarize(&prism.shape));
    assert_eq!(s.volume, 180.0);
    assert_eq!(s.bounds, Some([[0.0, 0.0, -5.0], [4.0, 3.0, 10.0]]));
    assert_eq!(s.center, [2.0, 1.5, 2.5]);

    // The rectangle x 2..6, z −4..−1 on XZ (area 12, perimeter 14, its box's centre 4 from
    // the z axis), turned a quarter turn about the z axis: Pappus, 12·4·π/2 = 24π, and
    // 14·4·π/2 + 2·12 = 28π + 24 (its two caps); a cube about the axis's point reaching
    // its box's farthest corner, (6, 0, −4): √52.
    let p = [[2.0, -4.0], [6.0, -4.0], [6.0, -1.0], [2.0, -1.0]];
    let off = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
    let faces = made_faces(&kernel, SketchPlane::Xz, vec![(off, vec![])]);
    let turned = |origin: [f64; 3]| {
        let axis = silico_core::kernel::Axis {
            origin,
            direction: [0.0, 0.0, 1.0],
        };
        let made = run(
            &kernel,
            KernelRequest::revolution(&faces.shape, axis, 0.0, FRAC_PI_2).unwrap(),
        );
        run(&kernel, KernelRequest::summarize(&made.shape))
    };
    let s = turned([0.0; 3]);
    close(s.volume, 24.0 * PI, "the quarter turn's volume");
    close(s.area, 28.0 * PI + 24.0, "the quarter turn's area");
    let [low, high] = s.bounds.unwrap();
    let reach = 52f64.sqrt();
    for k in 0..3 {
        close(low[k], -reach, "the quarter turn's box");
        close(high[k], reach, "the quarter turn's box");
    }
    // The same axis by its point (0, 0, −2): the same solid by Pappus; the farthest corner
    // from that point is (6, 0, −4) still, √(36 + 4) = √40 away, and the centre is there.
    let s = turned([0.0, 0.0, -2.0]);
    close(s.volume, 24.0 * PI, "about (0, 0, −2)");
    let reach = 40f64.sqrt();
    let [low, high] = s.bounds.unwrap();
    for (k, at) in [0.0, 0.0, -2.0].into_iter().enumerate() {
        close(low[k], at - reach, "the box about (0, 0, −2)");
        close(high[k], at + reach, "the box about (0, 0, −2)");
    }
    assert_eq!(s.center, [0.0, 0.0, -2.0]);

    // A pocket: the 10 mm cube less the 4 × 3 rectangle's prism from z 5 to 10, all inside
    // it. Volume 1000 − 60; area 600 more by the prism's 2·12 + 14·5 = 94 (the model's,
    // where the real cut adds only the walls); moment (5, 5, 5)·1000 − (2, 1.5, 7.5)·60.
    let cube = run(
        &kernel,
        KernelRequest::make(block(10.0, 10.0, 10.0)).unwrap(),
    );
    let tool = run(
        &kernel,
        KernelRequest::prism(&square.shape, [0.0, 0.0, 5.0], [0.0, 0.0, 5.0]).unwrap(),
    );
    let cut = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Cut, &cube, &tool.shape),
    );
    let s = run(&kernel, KernelRequest::summarize(&cut.shape));
    assert_eq!(s.volume, 940.0);
    assert_eq!(s.area, 694.0);
    for (k, moment) in [4880.0, 4910.0, 4550.0].into_iter().enumerate() {
        close(s.center[k], moment / 940.0, "the pocket's centre");
    }
}

#[test]
fn a_turn_about_an_axis_off_the_origin_is_measured_from_the_axis_to_its_farthest_corner() {
    // Mutants that survived M3.6's recheck, worked out by hand from the model
    // (`Measured::swept`): the distance of the faces' box centre from an axis whose point
    // is off the origin across it, and the box's farthest corner being one of its highest.
    use std::f64::consts::PI;
    let kernel = FakeKernel::new(1).unwrap();
    let close = |got: f64, want: f64, what: &str| {
        assert!(
            (got - want).abs() <= 1e-12 * want.abs().max(1.0),
            "{what}: {got} for {want}"
        );
    };
    // The rectangle x 2..6, z 1..4 on XZ (area 12, perimeter 14, its box's centre
    // (4, 0, 2.5)), turned a quarter turn about the line x = 1 along z, through (1, 0, 0):
    // the centre is 3 from it, so by Pappus 12·3·π/2 = 18π, and 14·3·π/2 + 2·12 = 21π + 24
    // with its two caps. The box's farthest corner from (1, 0, 0) is its highest,
    // (6, 0, 4): (5, 0, 4) away, √41; the cube about (1, 0, 0) reaches that far.
    let p = [[2.0, 1.0], [6.0, 1.0], [6.0, 4.0], [2.0, 4.0]];
    let off = (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect();
    let faces = made_faces(&kernel, SketchPlane::Xz, vec![(off, vec![])]);
    let axis = silico_core::kernel::Axis {
        origin: [1.0, 0.0, 0.0],
        direction: [0.0, 0.0, 1.0],
    };
    let made = run(
        &kernel,
        KernelRequest::revolution(&faces.shape, axis, 0.0, PI / 2.0).unwrap(),
    );
    let s = run(&kernel, KernelRequest::summarize(&made.shape));
    close(s.volume, 18.0 * PI, "the volume");
    close(s.area, 21.0 * PI + 24.0, "the area");
    let reach = 41f64.sqrt();
    let [low, high] = s.bounds.unwrap();
    for (k, at) in [1.0, 0.0, 0.0].into_iter().enumerate() {
        close(low[k], at - reach, "the box's low corner");
        close(high[k], at + reach, "the box's high corner");
        close(s.center[k], at, "the centre");
    }
}

#[test]
fn a_sweep_in_shape_bytes_is_refused_by_each_kernel_rule_on_its_own() {
    // A circle on XY (normal +z) swept: bytes no request could make, each breaking one of
    // the kernel's rules and passing the other. The values' rule (`check_prism`,
    // `check_revolution`): a vector past 1e6 mm, out of the plane; an angle past a turn,
    // about an axis in the plane. The plane's (`check_leaves_plane`,
    // `check_axis_in_plane`): a vector of 1 mm in the plane; an axis along the normal,
    // turned 1 radian.
    let shape = |text: &str| ShapeData::checked(Blob::inline(text.as_bytes().to_vec()), true);
    let faces = "silico fake shape 1\nfaces xy region loop circle 0 0 1\n";
    for sweep in [
        "prism 0 0 0 0 0 0 2000000",
        "revolution 0 0 0 0 1 0 0 0 7",
        "prism 0 0 0 0 1 0 0",
        "revolution 0 0 0 0 0 0 1 0 1",
    ] {
        let text = format!("{faces}{sweep}\n");
        assert_eq!(FakeKernel::describe(&shape(&text)), None, "{text}");
    }
    // And each value made good, read: so it's the one rule that refused it.
    for sweep in ["prism 0 0 0 0 0 0 1000000", "revolution 0 0 0 0 1 0 0 0 1"] {
        let text = format!("{faces}{sweep}\n");
        assert!(FakeKernel::describe(&shape(&text)).is_some(), "{text}");
    }
}

#[test]
fn a_fuse_has_a_solid_where_either_side_has_one() {
    // A fuse of the fake is one solid of solids that met, and none of none: faces (no
    // solid) with faces are none, as OCCT's fuse of two faces is faces; with a box, either
    // way round, one.
    let kernel = FakeKernel::new(1).unwrap();
    let square = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(rectangle(4.0, 3.0), vec![])],
    );
    let other = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(vec![circle([20.0, 0.0], 1.0)], vec![])],
    );
    let cube = run(
        &kernel,
        KernelRequest::make(block(10.0, 10.0, 10.0)).unwrap(),
    );
    for (base, tool, solids) in [
        (&square.shape, &other.shape, 0),
        (&cube, &square.shape, 1),
        (&square.shape, &cube, 1),
    ] {
        let fused = run(&kernel, KernelRequest::boolean(BooleanOp::Fuse, base, tool));
        assert_eq!(
            FakeKernel::counts(&fused.shape).map(|c| c.solids),
            Some(solids),
            "{:?}",
            FakeKernel::describe(&fused.shape)
        );
    }
}

// --- Clients (M4.2, MA2) ------------------------------------------------------------------
// Each client of a kernel has its own generations, and the kernel serves its clients' queues
// in turn. Expected values are the call record's, worked by hand from what each test asks.

#[test]
fn a_clients_newer_generation_supersedes_only_its_own_requests() {
    let kernel = FakeKernel::new(2).unwrap();
    let (a, b) = (kernel.client(), kernel.client());
    a.advance(Generation(1));
    b.advance(Generation(1));
    let hold = kernel.hold(|_| true);
    let boxed = a.submit(
        Generation(1),
        KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap(),
    );
    let sphere = b.submit(
        Generation(1),
        KernelRequest::make(Primitive::Sphere { radius: 5.0 }).unwrap(),
    );
    assert!(kernel.wait_running(2, WAIT));
    b.advance(Generation(2));
    // `b`'s sphere stops while still held; `a`'s box stays held, with no outcome.
    assert!(matches!(sphere.wait_timeout(WAIT), Ok(Outcome::Superseded)));
    let boxed = boxed.try_take().err().unwrap();
    hold.release();
    let boxed = done(boxed.wait());
    assert_eq!(
        FakeKernel::describe(&boxed).as_deref(),
        Some("box(40, 20, 10)")
    );
    // Both started, at generation 1: `a`'s first, as it was queued first and `a` is the
    // lower client.
    let calls = kernel.calls();
    let started: Vec<(ClientId, Generation)> =
        calls.iter().map(|c| (c.client, c.generation)).collect();
    assert_eq!(started, [(a.id(), Generation(1)), (b.id(), Generation(1))]);
}

#[test]
fn a_clients_queue_survives_another_clients_advance() {
    let kernel = FakeKernel::new(1).unwrap();
    let (a, b) = (kernel.client(), kernel.client());
    a.advance(Generation(1));
    let hold = kernel.hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { .. })));
    let boxes: Vec<_> = (1..=3)
        .map(|n| {
            a.submit(
                Generation(1),
                KernelRequest::make(block(f64::from(n), 1.0, 1.0)).unwrap(),
            )
        })
        .collect();
    // The first holds the kernel's one thread; the other two wait behind it.
    assert!(kernel.wait_running(1, WAIT));
    b.advance(Generation(9));
    hold.release();
    let made: Vec<String> = boxes
        .into_iter()
        .map(|p| FakeKernel::describe(&done(p.wait())).unwrap())
        .collect();
    assert_eq!(made, ["box(1, 1, 1)", "box(2, 1, 1)", "box(3, 1, 1)"]);
    let calls = kernel.calls();
    assert_eq!(calls.len(), 3);
    assert!(
        calls
            .iter()
            .all(|c| c.client == a.id() && c.generation == Generation(1))
    );
    assert_eq!(a.generation(), Generation(1));
    assert_eq!(b.generation(), Generation(9));
}

#[test]
fn each_client_has_its_own_generation_and_the_kernels_identity() {
    let kernel = FakeKernel::new(1).unwrap();
    let (a, b) = (kernel.client(), kernel.client());
    // Numbered from one, in the order given; the kernel's own is 0.
    assert_eq!(
        [ClientId::KERNEL, a.id(), b.id()].map(ClientId::number),
        [0, 1, 2]
    );
    // One identity, so the clients' steps share the results kept on disk.
    assert_eq!(a.identity(), "silico fake kernel 1");
    assert_eq!(b.identity(), kernel.identity());
    a.advance(Generation(5));
    assert_eq!(a.generation(), Generation(5));
    assert_eq!(b.generation(), Generation(0));
    assert_eq!(kernel.generation(), Generation(0));
    kernel.advance(Generation(2));
    assert_eq!(a.generation(), Generation(5));
    assert_eq!(b.generation(), Generation(0));
    assert_eq!(kernel.generation(), Generation(2));
    // Each request is judged by its own client's generation: `b`'s 1 and the kernel's 2
    // run, below `a`'s 5, and `a`'s 4 is superseded at once, never starting.
    assert_eq!(
        done(b.submit(Generation(1), echo(1)).wait()).as_bytes(),
        [1]
    );
    assert_eq!(
        done(kernel.submit(Generation(2), echo(2)).wait()).as_bytes(),
        [2]
    );
    assert!(matches!(
        a.submit(Generation(4), echo(4)).wait(),
        Outcome::Superseded
    ));
    let calls = kernel.calls();
    let started: Vec<(ClientId, Generation)> =
        calls.iter().map(|c| (c.client, c.generation)).collect();
    assert_eq!(
        started,
        [(b.id(), Generation(1)), (ClientId::KERNEL, Generation(2))]
    );
    assert_eq!(echoed(&calls), [1, 2]);
}

#[test]
fn clients_waiting_requests_are_served_in_turn() {
    let kernel = FakeKernel::new(1).unwrap();
    let (a, b) = (kernel.client(), kernel.client());
    let hold = kernel.hold(|_| true);
    // `a`'s first takes the kernel's one thread; then `a` queues two more and `b` three.
    let first = a.submit(Generation(0), echo(11));
    assert!(kernel.wait_running(1, WAIT));
    let mut pending = vec![first];
    pending.extend([12, 13].map(|n| a.submit(Generation(0), echo(n))));
    pending.extend([21, 22, 23].map(|n| b.submit(Generation(0), echo(n))));
    hold.release();
    for p in pending {
        done(p.wait());
    }
    let calls = kernel.calls();
    // In turn: a, b, a, b, a, b. Served first come, it would be a, a, a, b, b, b.
    let clients: Vec<ClientId> = calls.iter().map(|c| c.client).collect();
    assert_eq!(clients, [a.id(), b.id(), a.id(), b.id(), a.id(), b.id()]);
    assert_eq!(echoed(&calls), [11, 21, 12, 22, 13, 23]);
}

#[test]
fn a_client_with_nothing_waiting_is_passed_over_for_the_next_one_with_some() {
    // `a`, `b`, `c`, with `b` idle between them: after `a`'s turn, the next with work is
    // `c`, then `a` again. A kernel that went to the next-numbered client or else the first
    // would serve `a`, `a`, `c`.
    let kernel = FakeKernel::new(1).unwrap();
    let (a, b, c) = (kernel.client(), kernel.client(), kernel.client());
    let hold = kernel.hold(|_| true);
    let mut pending = vec![a.submit(Generation(0), echo(11))];
    assert!(kernel.wait_running(1, WAIT));
    pending.push(a.submit(Generation(0), echo(12)));
    pending.push(c.submit(Generation(0), echo(31)));
    hold.release();
    for p in pending {
        done(p.wait_timeout(WAIT).ok().unwrap());
    }
    let calls = kernel.calls();
    let clients: Vec<ClientId> = calls.iter().map(|c| c.client).collect();
    assert_eq!(clients, [a.id(), c.id(), a.id()]);
    assert_eq!(echoed(&calls), [11, 31, 12]);
    assert!(calls.iter().all(|call| call.client != b.id()));
}

#[test]
fn dropping_a_client_supersedes_its_work_and_leaves_another_clients() {
    let kernel = FakeKernel::new(2).unwrap();
    let (a, b) = (kernel.client(), kernel.client());
    let hold = kernel.hold(|_| true);
    let boxed = a.submit(
        Generation(0),
        KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap(),
    );
    let sphere = b.submit(
        Generation(0),
        KernelRequest::make(Primitive::Sphere { radius: 5.0 }).unwrap(),
    );
    assert!(kernel.wait_running(2, WAIT));
    // Both threads are held, so `a`'s cylinder waits.
    let cylinder = a.submit(
        Generation(0),
        KernelRequest::make(Primitive::Cylinder {
            radius: 2.5,
            height: 12.0,
        })
        .unwrap(),
    );
    drop(a);
    // Its held box and its waiting cylinder end superseded, with the hold not released.
    assert!(matches!(boxed.wait_timeout(WAIT), Ok(Outcome::Superseded)));
    assert!(matches!(
        cylinder.wait_timeout(WAIT),
        Ok(Outcome::Superseded)
    ));
    // `b`'s sphere is still held: one request running, and no outcome yet.
    assert!(!kernel.wait_running(2, Duration::from_millis(100)));
    assert!(kernel.wait_running(1, Duration::ZERO));
    let sphere = sphere.try_take().err().unwrap();
    hold.release();
    assert_eq!(
        FakeKernel::describe(&done(sphere.wait())).as_deref(),
        Some("sphere(5)")
    );
    // Only the box and the sphere started; the cylinder never did.
    let names: Vec<&str> = kernel.calls().iter().map(|c| c.op.name()).collect();
    assert_eq!(names, ["MakeBox", "MakeSphere"]);
    // A client's number isn't given again once it's retired.
    assert_eq!(kernel.client().id().number(), 3);
}

#[test]
fn a_point_is_classified_inside_a_fake_solid_by_its_box() {
    // The fake's solids are their boxes: the block from the origin to (40, 20, 10), a point
    // strictly within it inside, one on its faces, edges, or corners on its boundary, as
    // OCCT's classifier says.
    let fake = FakeKernel::new(1).unwrap();
    let block = run(&fake, KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap());
    for (point, inside) in [
        ([20.0, 10.0, 5.0], PointPlace::Inside),
        ([39.999_999, 19.999_999, 9.999_999], PointPlace::Inside),
        ([1e-9, 1e-9, 1e-9], PointPlace::Inside),
        ([40.0, 20.0, 10.0], PointPlace::OnBoundary),
        ([0.0, 0.0, 0.0], PointPlace::OnBoundary),
        ([40.0, 10.0, 5.0], PointPlace::OnBoundary),
        ([20.0, 0.0, 5.0], PointPlace::OnBoundary),
        ([20.0, 10.0, 10.0], PointPlace::OnBoundary),
        ([40.000_001, 10.0, 5.0], PointPlace::Outside),
        ([20.0, -1.0, 5.0], PointPlace::Outside),
        // As far as a point may be, either way.
        ([1e12, 10.0, 5.0], PointPlace::Outside),
        ([-1e12, 10.0, 5.0], PointPlace::Outside),
    ] {
        assert_eq!(
            run(&fake, KernelRequest::classify(&block, point)),
            inside,
            "{point:?}"
        );
    }
    for point in [
        [f64::NAN, 0.0, 0.0],
        [1e12f64.next_up(), 10.0, 5.0],
        [20.0, 10.0, -1e12f64.next_up()],
    ] {
        let refused = match fake
            .submit(fake.generation(), KernelRequest::classify(&block, point))
            .wait()
        {
            Outcome::Done(Err(e)) => e,
            other => panic!("{other:?}"),
        };
        assert_eq!(refused.code(), ErrorCode::InvalidInput, "{refused:?}");
        assert_eq!(refused.parameter(), Some("point"), "{refused:?}");
    }
}

#[test]
fn a_fake_solid_is_meshed_a_triangle_a_face_with_the_kernels_floor_on_its_box() {
    // The block 40 x 20 x 10: six faces, twelve edges, its floor 1e-4 of its box's diagonal,
    // √2100, by hand. And a block away from the origin, from (10, 20, 30) to (13, 24, 30.5):
    // its diagonal is √(9 + 16 + 0.25), so its floor 1e-4 × √25.25, its corners not.
    let fake = FakeKernel::new(1).unwrap();
    let block = run(&fake, KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap());
    let floor = 1e-4 * 2100.0f64.sqrt();
    let mesh = run(&fake, KernelRequest::tessellate(&block, 0.1));
    assert_eq!(mesh.face_triangles, vec![1; 6]);
    assert_eq!(mesh.edge_point_counts, vec![2; 12]);
    let made = run(
        &fake,
        KernelRequest::tessellate_at_least_the_floor(&block, 1e-3),
    );
    assert_eq!(made.mesh.face_triangles.len(), 6);
    let used = made.deflection;
    assert!((used - floor).abs() <= 1e-15, "{used} for {floor}");
    let made = run(
        &fake,
        KernelRequest::tessellate_at_least_the_floor(&block, 0.5),
    );
    assert_eq!(made.deflection, 0.5);
    let away = run(
        &fake,
        KernelRequest::make(Primitive::Box {
            dx: 3.0,
            dy: 4.0,
            dz: 0.5,
        })
        .unwrap(),
    );
    let away = run(
        &fake,
        KernelRequest::translate(&away, [10.0, 20.0, 30.0]).unwrap(),
    );
    let made = run(
        &fake,
        KernelRequest::tessellate_at_least_the_floor(&away.shape, 1e-9),
    );
    let floor = 1e-4 * 25.25f64.sqrt();
    assert!(
        (made.deflection - floor).abs() <= 1e-15,
        "{} for {floor}",
        made.deflection
    );
    let refused = match fake
        .submit(fake.generation(), KernelRequest::tessellate(&block, 1e-3))
        .wait()
    {
        Outcome::Done(Err(e)) => e,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused.code(), ErrorCode::InvalidInput, "{refused:?}");
    assert_eq!(refused.parameter(), Some("deflection"), "{refused:?}");
}

#[test]
fn copies_are_built_symbolically_their_inputs_numbered_one_after_another() {
    // A 40 × 20 × 10 block, and a cylinder r 2.5, 12 tall, at (20, 10, −1): copied 10 along
    // X, turned a quarter about Z, mirrored in YZ, and turned a half then moved 5 up. As the
    // fake's boolean: every input's elements kept, the block's first (6 faces, 12 edges, 8
    // vertices), then each copy's (3, 3, 2) after the one before it, one solid; the bytes
    // say what made it, and read back as the same shape.
    let kernel = FakeKernel::new(1).unwrap();
    let block = run(
        &kernel,
        KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap(),
    );
    let pin = run(
        &kernel,
        KernelRequest::make(Primitive::Cylinder {
            radius: 2.5,
            height: 12.0,
        })
        .unwrap(),
    );
    let pin = run(
        &kernel,
        KernelRequest::translate(&pin, [20.0, 10.0, -1.0]).unwrap(),
    )
    .shape;
    let z = Axis {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    };
    let placements = [
        Placement::Translation {
            offset: [10.0, 0.0, 0.0],
        },
        Placement::Rotation {
            axis: z,
            angle: std::f64::consts::FRAC_PI_2,
        },
        Placement::Mirror {
            origin: [0.0; 3],
            normal: [1.0, 0.0, 0.0],
        },
        Placement::TurnedAndMoved {
            axis: z,
            angle: std::f64::consts::PI,
            offset: [0.0, 0.0, 5.0],
        },
    ];
    let made = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Cut, &block, &pin, &placements, false).unwrap(),
    );
    assert_eq!(
        FakeKernel::describe(&made.shape).as_deref(),
        Some(
            "copies_cut(box(40, 20, 10), translate(cylinder(2.5, 12), 20, 10, -1), \
             [t:10,0,0, r:0,0,0,0,0,1,1.5707963267948966, m:0,0,0,1,0,0, \
             tm:0,0,0,0,0,1,3.141592653589793,0,0,5])"
        )
    );
    let history = &made.history;
    assert_eq!(history.inputs.len(), 5);
    assert_eq!(history.result, counts(6 + 4 * 3, 12 + 4 * 3, 8 + 4 * 2, 1));
    for (copy, input) in history.inputs.iter().enumerate().skip(1) {
        let before = 6 + 3 * (copy as u32 - 1);
        assert_eq!(input.faces[0].kept, Some(before + 1), "copy {copy}");
        assert_eq!(input.faces[2].kept, Some(before + 3), "copy {copy}");
    }
    assert_eq!(
        history.topology.solid_faces,
        vec![(1..=18).collect::<Vec<u32>>()]
    );
    assert_eq!(history.validate(5), Ok(()));
    assert_eq!(FakeKernel::counts(&made.shape), Some(history.result));
    // Read back by another fake kernel, and copied again, as any shape.
    let other = FakeKernel::new(1).unwrap();
    let summary = run(&other, KernelRequest::summarize(&made.shape));
    assert_eq!(
        (summary.faces, summary.edges, summary.vertices),
        (18, 24, 16)
    );
    let again = run(
        &other,
        KernelRequest::copies(CopiesOp::Fuse, &made.shape, &pin, &placements[..1], false).unwrap(),
    );
    assert_eq!(
        FakeKernel::counts(&again.shape),
        Some(counts(21, 27, 18, 1))
    );
}

#[test]
fn the_fake_places_each_copys_measures_as_its_placement_says() {
    // A 2 × 3 × 4 box at the origin (volume 24, centre (1, 1.5, 2)), fused with copies as
    // if they didn't touch: moved 10 along X, its centre (11, 1.5, 2); turned a quarter about
    // Z, (x, y) to (−y, x), (−1.5, 1, 2), its box x −3 to 0, y 0 to 2; mirrored in z = −1,
    // (1, 1.5, −4), its box z −6 to −2. The volume four boxes', the centre their mean.
    let kernel = FakeKernel::new(1).unwrap();
    let b = run(&kernel, KernelRequest::make(block(2.0, 3.0, 4.0)).unwrap());
    let quarter = Placement::Rotation {
        axis: Axis {
            origin: [0.0; 3],
            direction: [0.0, 0.0, 1.0],
        },
        angle: std::f64::consts::FRAC_PI_2,
    };
    let placements = [
        Placement::Translation {
            offset: [10.0, 0.0, 0.0],
        },
        quarter,
        Placement::Mirror {
            origin: [0.0, 0.0, -1.0],
            normal: [0.0, 0.0, 1.0],
        },
    ];
    let made = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Fuse, &b, &b, &placements, false).unwrap(),
    );
    let s = run(&kernel, KernelRequest::summarize(&made.shape));
    assert_eq!(s.volume, 96.0);
    let want = [
        (1.0 + 11.0 - 1.5 + 1.0) / 4.0,
        (1.5 + 1.5 + 1.0 + 1.5) / 4.0,
        (2.0 + 2.0 + 2.0 - 4.0) / 4.0,
    ];
    for k in 0..3 {
        assert!(
            (s.center[k] - want[k]).abs() < 1e-12,
            "{:?} against {want:?}",
            s.center
        );
    }
    let [low, high] = s.bounds.unwrap();
    for (got, want) in low
        .iter()
        .chain(&high)
        .zip([-3.0, 0.0, -6.0, 12.0, 3.0, 4.0])
    {
        assert!((got - want).abs() < 1e-12, "{low:?} {high:?}");
    }
    // Only one copy turned: its box alone.
    let turned = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Fuse, &b, &b, &[quarter], false).unwrap(),
    );
    let [low, high] = run(&kernel, KernelRequest::summarize(&turned.shape))
        .bounds
        .unwrap();
    for (got, want) in [
        (low[0], -3.0),
        (high[0], 2.0),
        (low[1], 0.0),
        (high[1], 3.0),
    ] {
        assert!((got - want).abs() < 1e-12, "{low:?} {high:?}");
    }
}

#[test]
fn the_fake_turns_copies_about_any_axis_and_turns_before_it_moves() {
    // The 2 × 3 × 4 box (centre (1, 1.5, 2)) fused with one copy, so the centre is the two
    // centres' mean and the box their union. By hand, right-handed:
    // - a half turn about Z: (x, y, z) to (−x, −y, z), the copy's centre (−1, −1.5, 2), its
    //   box x −2 to 0, y −3 to 0;
    // - a quarter turn about X through (0, 0, 10): y − 0 to −(z − 10), z − 10 to y, so
    //   (x, 10 − z, 10 + y): centre (1, 8, 11.5), box y 6 to 10, z 10 to 13;
    // - a quarter turn about Y: z to x, x to −z, so (z, y, −x): centre (2, 1.5, −1), box x 0
    //   to 4, z −2 to 0;
    // - a quarter turn about Z then a move of 10 along X: (10 − y, x, z), centre (8.5, 1, 2),
    //   box x 7 to 10, y 0 to 2 (moved first, then turned, it would be (−1.5, 11, 2)).
    let kernel = FakeKernel::new(1).unwrap();
    let b = run(&kernel, KernelRequest::make(block(2.0, 3.0, 4.0)).unwrap());
    let axis = |origin: [f64; 3], direction: [f64; 3]| Axis { origin, direction };
    let half = std::f64::consts::PI;
    let quarter = std::f64::consts::FRAC_PI_2;
    let cases = [
        (
            Placement::Rotation {
                axis: axis([0.0; 3], [0.0, 0.0, 1.0]),
                angle: half,
            },
            [-1.0, -1.5, 2.0],
            [[-2.0, -3.0, 0.0], [0.0, 0.0, 4.0]],
        ),
        (
            Placement::Rotation {
                axis: axis([0.0, 0.0, 10.0], [1.0, 0.0, 0.0]),
                angle: quarter,
            },
            [1.0, 8.0, 11.5],
            [[0.0, 6.0, 10.0], [2.0, 10.0, 13.0]],
        ),
        (
            Placement::Rotation {
                axis: axis([0.0; 3], [0.0, 1.0, 0.0]),
                angle: quarter,
            },
            [2.0, 1.5, -1.0],
            [[0.0, 0.0, -2.0], [4.0, 3.0, 0.0]],
        ),
        (
            Placement::TurnedAndMoved {
                axis: axis([0.0; 3], [0.0, 0.0, 1.0]),
                angle: quarter,
                offset: [10.0, 0.0, 0.0],
            },
            [8.5, 1.0, 2.0],
            [[7.0, 0.0, 0.0], [10.0, 2.0, 4.0]],
        ),
    ];
    for (placement, centre, [copy_low, copy_high]) in cases {
        let (copy_low, copy_high): ([f64; 3], [f64; 3]) = (copy_low, copy_high);
        let made = run(
            &kernel,
            KernelRequest::copies(CopiesOp::Fuse, &b, &b, &[placement], false).unwrap(),
        );
        let s = run(&kernel, KernelRequest::summarize(&made.shape));
        assert_eq!(s.volume, 48.0, "{placement:?}");
        let want = [
            (1.0 + centre[0]) / 2.0,
            (1.5 + centre[1]) / 2.0,
            (2.0 + centre[2]) / 2.0,
        ];
        let [low, high] = s.bounds.unwrap();
        let box_low = [0, 1, 2].map(|k| copy_low[k].min(0.0));
        let box_high = [0, 1, 2].map(|k| copy_high[k].max([2.0, 3.0, 4.0][k]));
        for k in 0..3 {
            assert!(
                (s.center[k] - want[k]).abs() < 1e-12,
                "{placement:?}: {:?} against {want:?}",
                s.center
            );
            assert!(
                (low[k] - box_low[k]).abs() < 1e-12 && (high[k] - box_high[k]).abs() < 1e-12,
                "{placement:?}: {low:?} {high:?} against {box_low:?} {box_high:?}"
            );
        }
    }
}

#[test]
fn the_fake_cuts_copies_of_a_swept_tool_and_adds_any_other_as_its_booleans_do() {
    // A 40 × 20 × 10 block cut by copies of a 4 × 3 rectangle's prism through it (z 0 to
    // 10, 120 mm³), moved 10 and 20 along X: each copy wholly inside the block, so 8000 −
    // 2 · 120 = 7760 (the seed is the base's to cut, not the copies'). As the fake's boolean,
    // a cut by a tool that isn't swept (a box) adds it, as if they didn't touch: 8000 + 2 · 24.
    let kernel = FakeKernel::new(1).unwrap();
    let base = run(
        &kernel,
        KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap(),
    );
    let square = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(rectangle(4.0, 3.0), vec![])],
    );
    let prism = run(
        &kernel,
        KernelRequest::prism(&square.shape, [0.0, 0.0, 0.0], [0.0, 0.0, 10.0]).unwrap(),
    )
    .shape;
    let along = [10.0, 20.0].map(|x| Placement::Translation {
        offset: [x, 0.0, 0.0],
    });
    let cut = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Cut, &base, &prism, &along, false).unwrap(),
    );
    assert_eq!(
        run(&kernel, KernelRequest::summarize(&cut.shape)).volume,
        7760.0
    );
    let b = run(&kernel, KernelRequest::make(block(2.0, 3.0, 4.0)).unwrap());
    let added = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Cut, &base, &b, &along, false).unwrap(),
    );
    assert_eq!(
        run(&kernel, KernelRequest::summarize(&added.shape)).volume,
        8048.0
    );
}

#[test]
fn the_fake_cuts_the_tool_too_when_asked_with_or_without_copies() {
    // The block and prism above: with the tool, the seed is cut too (a hole's, decision 6 of
    // docs/ports/hole.md), so 8000 − 3 · 120 = 7640 with two copies, and 8000 − 120 = 7880
    // with none. The history numbers the base, then the tool, then each copy.
    let kernel = FakeKernel::new(1).unwrap();
    let base = run(
        &kernel,
        KernelRequest::make(block(40.0, 20.0, 10.0)).unwrap(),
    );
    let square = made_faces(
        &kernel,
        SketchPlane::Xy,
        vec![(rectangle(4.0, 3.0), vec![])],
    );
    let prism = run(
        &kernel,
        KernelRequest::prism(&square.shape, [0.0, 0.0, 0.0], [0.0, 0.0, 10.0]).unwrap(),
    )
    .shape;
    let along = [10.0, 20.0].map(|x| Placement::Translation {
        offset: [x, 0.0, 0.0],
    });
    let three = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Cut, &base, &prism, &along, true).unwrap(),
    );
    assert_eq!(three.history.inputs.len(), 4);
    // Its shape says the tool is cut, first, before its copies.
    assert_eq!(
        FakeKernel::describe(&three.shape).as_deref(),
        Some(
            "copies_cut(box(40, 20, 10), \
             prism(faces(xy, 1 regions, 4 curves), 0, 0, 0, 0, 0, 10), \
             [tool, t:10,0,0, t:20,0,0])"
        )
    );
    assert_eq!(
        run(&kernel, KernelRequest::summarize(&three.shape)).volume,
        7640.0
    );
    let one = run(
        &kernel,
        KernelRequest::copies(CopiesOp::Cut, &base, &prism, &[], true).unwrap(),
    );
    assert_eq!(one.history.inputs.len(), 2);
    assert_eq!(
        run(&kernel, KernelRequest::summarize(&one.shape)).volume,
        7880.0
    );
    // The tool's elements are numbered after the base's, as a copy's: the block's 6 faces,
    // then the prism's 6.
    let tool_faces: Vec<Option<u32>> = one.history.inputs[1]
        .faces
        .iter()
        .map(|fate| fate.kept)
        .collect();
    assert_eq!(tool_faces, (7..=12).map(Some).collect::<Vec<_>>());
    // A shape made with the tool, used as another boolean's tool, keeps it: fused with the
    // block, as the fake's boolean of a tool not swept adds it, 8000 + 7640.
    let fused = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Fuse, &base, &three.shape),
    );
    assert_eq!(
        run(&kernel, KernelRequest::summarize(&fused.shape)).volume,
        15640.0
    );
    // Without the tool, no copies is still refused.
    assert!(KernelRequest::copies(CopiesOp::Cut, &base, &prism, &[], false).is_err());
}

#[test]
fn each_solid_the_fake_makes_lists_its_faces() {
    // A box's one solid, all six faces. A prism of a 4 × 3 rectangle and a circle beside it,
    // by the fake's numbering (side faces 1–5, edge i's face i; starts 6 and 7; ends 8 and
    // 9): the rectangle's solid its four sides, its start, its end; the circle's its side,
    // start, and end. A fuse of the two prisms, one solid of every face, as the fake's
    // booleans meet; a cut of the box by them, the box's one solid.
    let kernel = FakeKernel::new(1).unwrap();
    let b = run(&kernel, KernelRequest::make(block(2.0, 3.0, 4.0)).unwrap());
    let fused_with_box = |shape: &ShapeData| {
        run(&kernel, KernelRequest::boolean(BooleanOp::Fuse, shape, &b))
            .history
            .topology
            .solid_faces
    };
    let faces = run(
        &kernel,
        KernelRequest::make_faces(&regions(
            SketchPlane::Xy,
            vec![
                (rectangle(4.0, 3.0), vec![]),
                (vec![circle([10.0, 1.0], 1.0)], vec![]),
            ],
        ))
        .unwrap(),
    );
    assert!(faces.history.topology.solid_faces.is_empty());
    let prisms = run(
        &kernel,
        KernelRequest::prism(&faces.shape, [0.0; 3], [0.0, 0.0, 2.0]).unwrap(),
    );
    assert_eq!(
        prisms.history.topology.solid_faces,
        vec![vec![1, 2, 3, 4, 6, 8], vec![5, 7, 9]]
    );
    // Fused with the box (6 faces after the prisms' 9): one solid, 15 faces.
    assert_eq!(
        fused_with_box(&prisms.shape),
        vec![(1..=15).collect::<Vec<u32>>()]
    );
    let cut = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Cut, &b, &prisms.shape),
    );
    assert_eq!(
        cut.history.topology.solid_faces,
        vec![(1..=15).collect::<Vec<u32>>()]
    );
    // A cut of the two prisms by the box: theirs, two solids as they were.
    let cut = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Cut, &prisms.shape, &b),
    );
    assert_eq!(
        cut.history.topology.solid_faces,
        vec![vec![1, 2, 3, 4, 6, 8], vec![5, 7, 9]]
    );
}

#[test]
fn a_thick_solid_is_built_symbolically_each_kept_face_generating_its_offset() {
    // A 20 cube, its top (Face6) removed, 2 inward (docs/ports/shell.md, §7): faces 1 to 5
    // kept as themselves and generating their offsets, 7 to 11 in turn; the top modified
    // into Face6, the rim; every edge and vertex kept; 11 faces, 12 edges, 8 vertices, one
    // solid of every face; an offset face has no edges of its own; the measures the cube's.
    let kernel = FakeKernel::new(1).unwrap();
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    let made = run(
        &kernel,
        KernelRequest::thick_solid(&cube, &[6], -2.0, ThickJoin::Arc).unwrap(),
    );
    assert_eq!(
        FakeKernel::describe(&made.shape).as_deref(),
        Some("thick(box(20, 20, 20), -2, arc, [6])")
    );
    assert_eq!(
        std::str::from_utf8(made.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 20 20 20\nthick 0 -2 arc 6\n"
    );
    let history = &made.history;
    assert_eq!(history.result, counts(11, 12, 8, 1));
    let faces = &history.inputs[0].faces;
    for n in 1..=5u32 {
        let fate = &faces[n as usize - 1];
        assert_eq!(fate.kept, Some(n));
        assert!(fate.modified.is_empty());
        let generated: Vec<u32> = fate.generated.iter().map(|r| r.element.index).collect();
        assert_eq!(generated, [6 + n]);
        assert!(
            fate.generated
                .iter()
                .all(|r| r.element.kind == ElementKind::Face)
        );
    }
    let top = &faces[5];
    assert_eq!(top.kept, None);
    assert!(top.generated.is_empty());
    assert_eq!(top.modified.len(), 1);
    assert_eq!(
        (top.modified[0].element.kind, top.modified[0].element.index),
        (ElementKind::Face, 6)
    );
    for (n, fate) in (1u32..).zip(&history.inputs[0].edges) {
        assert_eq!(fate.kept, Some(n));
    }
    for (n, fate) in (1u32..).zip(&history.inputs[0].vertices) {
        assert_eq!(fate.kept, Some(n));
    }
    let topology = &history.topology;
    assert_eq!(topology.solid_faces, [(1..=11).collect::<Vec<u32>>()]);
    assert!(topology.face_edges[6..].iter().all(Vec::is_empty));
    assert_eq!(topology.face_edges.len(), 11);
    history.validate(1).unwrap();
    let summary = run(&kernel, KernelRequest::summarize(&made.shape));
    assert_eq!(summary.volume, 8000.0);
    assert_eq!(summary.faces, 11);
    // Removing two faces: the others' offsets numbered after the six, in face order.
    let tube = run(
        &kernel,
        KernelRequest::thick_solid(&cube, &[6, 5], -2.0, ThickJoin::Intersection).unwrap(),
    );
    assert_eq!(tube.history.result.faces, 10);
    let generated: Vec<u32> = tube.history.inputs[0].faces[..4]
        .iter()
        .map(|f| f.generated[0].element.index)
        .collect();
    assert_eq!(generated, [7, 8, 9, 10]);
}

#[test]
fn a_thick_solid_the_kernel_refuses_the_fake_refuses() {
    let kernel = FakeKernel::new(1).unwrap();
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    // Values the request refuses never reach the kernel.
    let calls = kernel.calls().len();
    for (faces, thickness) in [(vec![6], 0.0), (vec![], -2.0), (vec![6, 6], -2.0)] {
        let error = KernelRequest::thick_solid(&cube, &faces, thickness, ThickJoin::Arc)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidInput);
    }
    assert_eq!(kernel.calls().len(), calls);
    // What the kernel refuses against the shape, the fake refuses too.
    for faces in [vec![7], vec![0], vec![1, 2, 3, 4, 5, 6]] {
        let outcome = kernel
            .submit(
                Generation(0),
                KernelRequest::thick_solid(&cube, &faces, -2.0, ThickJoin::Arc).unwrap(),
            )
            .wait();
        let Outcome::Done(Err(error)) = outcome else {
            panic!("{faces:?}: {outcome:?}")
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{faces:?}");
        assert_eq!(error.parameter(), Some("faces"), "{faces:?}");
    }
}

#[test]
fn a_thick_solid_reads_back_only_as_a_request_could_have_made_it() {
    let kernel = FakeKernel::new(1).unwrap();
    let read = |text: &str| {
        let shape = ShapeData::checked(Blob::inline(text.as_bytes().to_vec()), true);
        kernel
            .submit(Generation(0), KernelRequest::summarize(&shape))
            .wait()
    };
    assert!(matches!(
        read("silico fake shape 1\nbox 20 20 20\nthick 0 2 intersection 5,6\n"),
        Outcome::Done(Ok(_))
    ));
    for line in [
        "thick 0 0 arc 6",
        "thick 0 -2 arc 7",
        "thick 0 -2 arc 0",
        "thick 0 -2 arc 1,2,3,4,5,6",
        "thick 0 -2 arc 6,6",
        "thick 0 -2 arc 6,5",
        "thick 0 -2 tangent 6",
        "thick 0 -2 arc",
        "thick 1 -2 arc 6",
    ] {
        let text = format!("silico fake shape 1\nbox 20 20 20\n{line}\n");
        let outcome = read(&text);
        let Outcome::Done(Err(error)) = outcome else {
            panic!("{line}: {outcome:?}")
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{line}");
    }
}

#[test]
fn a_thick_solid_as_a_booleans_tool_reads_back_as_built() {
    // A thick solid made after another shape's steps, as a boolean's tool: its step's input
    // shifted past the base's, so the whole reads back and says what made it.
    let kernel = FakeKernel::new(1).unwrap();
    let base = run(
        &kernel,
        KernelRequest::make(block(40.0, 40.0, 10.0)).unwrap(),
    );
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    let shell = run(
        &kernel,
        KernelRequest::thick_solid(&cube, &[6], -2.0, ThickJoin::Arc).unwrap(),
    );
    let fused = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Fuse, &base, &shell.shape),
    );
    assert_eq!(
        std::str::from_utf8(fused.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 40 40 10\nbox 20 20 20\nthick 1 -2 arc 6\nfuse 0 2\n"
    );
    assert_eq!(
        FakeKernel::describe(&fused.shape).as_deref(),
        Some("fuse(box(40, 40, 10), thick(box(20, 20, 20), -2, arc, [6]))")
    );
    // It reads back: the fake summarizes it, and the shell's 11 faces follow the base's 6.
    let summary = run(&kernel, KernelRequest::summarize(&fused.shape));
    assert_eq!(summary.faces, 17);
}

/// 5° in radians, as `f64` rounds it.
const FIVE_DEGREES: f64 = 0.087_266_462_599_716_47;
const UP: [f64; 3] = [0.0, 0.0, 1.0];

fn draft_request(
    shape: &ShapeData,
    faces: &[u32],
    angle: f64,
) -> KernelRequest<silico_protocol::DraftedData> {
    KernelRequest::draft(shape, faces, angle, [0.0; 3], UP, UP).unwrap()
}

#[test]
fn a_draft_is_built_symbolically_modifying_the_faces_listed_and_keeping_the_rest() {
    // A 20 cube's four sides (docs/ports/draft.md, §7.1), listed out of order: written in
    // increasing order; the four modified into themselves and drafted (the fake has no
    // tangency, so no other), every other face, edge, and vertex kept as itself; the cube's
    // counts, topology, and measures.
    let kernel = FakeKernel::new(1).unwrap();
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    let made = run(&kernel, draft_request(&cube, &[4, 1, 3, 2], FIVE_DEGREES));
    assert_eq!(
        std::str::from_utf8(made.built.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 20 20 20\ndraft 0 0.08726646259971647 0 0 0 0 0 1 0 0 1 1,2,3,4\n"
    );
    assert_eq!(
        FakeKernel::describe(&made.built.shape).as_deref(),
        Some(
            "draft(box(20, 20, 20), 0.08726646259971647, [0, 0, 0], [0, 0, 1], [0, 0, 1], [1, 2, 3, 4])"
        )
    );
    assert_eq!(made.drafted, [1, 2, 3, 4]);
    let history = &made.built.history;
    assert_eq!(history.result, counts(6, 12, 8, 1));
    let input = &history.inputs[0];
    assert_eq!(
        (input.faces.len(), input.edges.len(), input.vertices.len()),
        (6, 12, 8)
    );
    // The faces listed modified into themselves, as OCCT's draft makes each anew; the top
    // and bottom, every edge, and every vertex kept.
    for (n, fate) in (1u32..).zip(input.faces.iter()) {
        if n <= 4 {
            assert_eq!(fate.kept, None, "Face{n}");
            assert_eq!(
                fate.modified,
                [silico_protocol::Reported {
                    element: silico_protocol::ElementRef::face(n),
                    position: 1
                }],
                "Face{n}"
            );
        } else {
            assert_eq!(fate.kept, Some(n), "Face{n}");
            assert!(fate.modified.is_empty(), "Face{n}");
        }
        assert!(fate.generated.is_empty(), "Face{n}");
    }
    for fates in [&input.edges, &input.vertices] {
        for (n, fate) in (1u32..).zip(fates.iter()) {
            assert_eq!(fate.kept, Some(n));
            assert!(fate.modified.is_empty() && fate.generated.is_empty());
        }
    }
    history.validate(1).unwrap();
    assert_eq!(history.draft_fault(), None);
    assert_eq!(made.fault(), None);
    // The cube's topology: as the cube's own history (a move by nothing has none, so a
    // fillet's, which keeps it, is the witness).
    let dressed = run(&kernel, KernelRequest::fillet(&cube, &[1], 1.0).unwrap());
    assert_eq!(history.topology, dressed.history.topology);
    let summary = run(&kernel, KernelRequest::summarize(&made.built.shape));
    assert_eq!(summary.volume, 8000.0);
    assert_eq!((summary.faces, summary.edges, summary.vertices), (6, 12, 8));
    // Reversed: the angle's sign, written as it is.
    let reversed = run(&kernel, draft_request(&cube, &[6], -FIVE_DEGREES));
    assert_eq!(
        std::str::from_utf8(reversed.built.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 20 20 20\ndraft 0 -0.08726646259971647 0 0 0 0 0 1 0 0 1 6\n"
    );
    assert_eq!(reversed.drafted, [6]);
}

#[test]
fn a_draft_request_sends_its_point_normal_and_pull_as_given() {
    // Each of the plane's point and normal and the pull in its own place, none the origin's
    // or another's: the fake writes them as the request carried them.
    let kernel = FakeKernel::new(1).unwrap();
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    let made = run(
        &kernel,
        KernelRequest::draft(
            &cube,
            &[1],
            FIVE_DEGREES,
            [1.0, 2.0, 3.0],
            [0.0, 1.0, 0.0],
            [0.6, 0.0, 0.8],
        )
        .unwrap(),
    );
    assert_eq!(
        std::str::from_utf8(made.built.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 20 20 20\ndraft 0 0.08726646259971647 1 2 3 0 1 0 0.6 0 0.8 1\n"
    );
}

#[test]
fn a_draft_the_kernel_refuses_the_fake_refuses() {
    let kernel = FakeKernel::new(1).unwrap();
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    // Values the request refuses never reach the kernel, each naming its parameter.
    let calls = kernel.calls().len();
    let tilted = [0.6, 0.0, 0.8];
    for (faces, angle, point, normal, pull, parameter) in [
        (vec![], FIVE_DEGREES, [0.0; 3], UP, UP, "faces"),
        (vec![1, 1], FIVE_DEGREES, [0.0; 3], UP, UP, "faces"),
        (vec![1], 1e-4, [0.0; 3], UP, UP, "angle"),
        (vec![1], -1e-4, [0.0; 3], UP, UP, "angle"),
        (
            vec![1],
            std::f64::consts::FRAC_PI_2,
            [0.0; 3],
            UP,
            UP,
            "angle",
        ),
        (vec![1], f64::NAN, [0.0; 3], UP, UP, "angle"),
        (
            vec![1],
            FIVE_DEGREES,
            [f64::INFINITY, 0.0, 0.0],
            UP,
            UP,
            "point",
        ),
        (
            vec![1],
            FIVE_DEGREES,
            [0.0; 3],
            [0.0, 0.0, 2.0],
            UP,
            "normal",
        ),
        (vec![1], FIVE_DEGREES, [0.0; 3], UP, [0.0; 3], "pull"),
    ] {
        let error = KernelRequest::draft(&cube, &faces, angle, point, normal, pull)
            .err()
            .unwrap();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{parameter}");
        assert_eq!(error.parameter(), Some(parameter));
    }
    assert_eq!(kernel.calls().len(), calls);
    // A pull and a plane apart are a request's to make: taken.
    run(
        &kernel,
        KernelRequest::draft(&cube, &[1], FIVE_DEGREES, [0.0; 3], UP, tilted).unwrap(),
    );
    // What the kernel refuses against the shape, the fake refuses too.
    for faces in [vec![7], vec![0], vec![6, 7]] {
        let outcome = kernel
            .submit(Generation(0), draft_request(&cube, &faces, FIVE_DEGREES))
            .wait();
        let Outcome::Done(Err(error)) = outcome else {
            panic!("{faces:?}: {outcome:?}")
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{faces:?}");
        assert_eq!(error.parameter(), Some("faces"), "{faces:?}");
    }
    // Faces made from a profile's regions are no solid: refused as the kernel refuses them.
    let square = regions(SketchPlane::Xy, vec![(rectangle(10.0, 10.0), vec![])]);
    let faces = run(&kernel, KernelRequest::make_faces(&square).unwrap());
    let outcome = kernel
        .submit(
            Generation(0),
            draft_request(&faces.shape, &[1], FIVE_DEGREES),
        )
        .wait();
    let Outcome::Done(Err(error)) = outcome else {
        panic!("{outcome:?}")
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("shape"));
    assert!(
        error.message().contains("a draft is made of one solid"),
        "{}",
        error.message()
    );
}

#[test]
fn a_draft_reads_back_only_as_a_request_could_have_made_it() {
    let kernel = FakeKernel::new(1).unwrap();
    let read = |text: &str| {
        let shape = ShapeData::checked(Blob::inline(text.as_bytes().to_vec()), true);
        kernel
            .submit(Generation(0), KernelRequest::summarize(&shape))
            .wait()
    };
    assert!(matches!(
        read("silico fake shape 1\nbox 20 20 20\ndraft 0 -0.5 1 2 3 0 1 0 1 0 0 5,6\n"),
        Outcome::Done(Ok(_))
    ));
    for line in [
        "draft 0 0.0001 0 0 0 0 0 1 0 0 1 6",
        "draft 0 1.5707963267948966 0 0 0 0 0 1 0 0 1 6",
        "draft 0 NaN 0 0 0 0 0 1 0 0 1 6",
        "draft 0 0.1 0 0 0 0 0 2 0 0 1 6",
        "draft 0 0.1 0 0 0 0 0 1 0 0 0 6",
        "draft 0 0.1 0 0 0 0 0 1 0 0 1 7",
        "draft 0 0.1 0 0 0 0 0 1 0 0 1 0",
        "draft 0 0.1 0 0 0 0 0 1 0 0 1 6,6",
        "draft 0 0.1 0 0 0 0 0 1 0 0 1 6,5",
        "draft 0 0.1 0 0 0 0 0 1 0 0 1 ",
        "draft 0 0.1 0 0 0 0 0 1 0 0 1",
        "draft 0 0.10 0 0 0 0 0 1 0 0 1 6",
        "draft 1 0.1 0 0 0 0 0 1 0 0 1 6",
    ] {
        let text = format!("silico fake shape 1\nbox 20 20 20\n{line}\n");
        let outcome = read(&text);
        let Outcome::Done(Err(error)) = outcome else {
            panic!("{line}: {outcome:?}")
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{line}");
    }
}

#[test]
fn a_draft_as_a_booleans_tool_reads_back_as_built() {
    let kernel = FakeKernel::new(1).unwrap();
    let base = run(
        &kernel,
        KernelRequest::make(block(40.0, 40.0, 10.0)).unwrap(),
    );
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    let drafted = run(&kernel, draft_request(&cube, &[2], 0.5));
    let fused = run(
        &kernel,
        KernelRequest::boolean(BooleanOp::Fuse, &base, &drafted.built.shape),
    );
    assert_eq!(
        std::str::from_utf8(fused.shape.brep().as_bytes()).unwrap(),
        "silico fake shape 1\nbox 40 40 10\nbox 20 20 20\ndraft 1 0.5 0 0 0 0 0 1 0 0 1 2\nfuse 0 2\n"
    );
    let summary = run(&kernel, KernelRequest::summarize(&fused.shape));
    assert_eq!(summary.faces, 12);
}

#[test]
fn a_drafts_reply_that_breaks_a_drafts_rule_is_the_workers_fault() {
    // The core reads a draft's reply by its rule (docs/ports/draft.md, §7.1): a history that
    // isn't one for one, or drafted faces out of order or not the input's, is a worker at
    // fault, never a result; and so is a drafted face the history keeps as it was, and a
    // reply of another kind.
    let kernel = FakeKernel::new(1).unwrap();
    let cube = run(
        &kernel,
        KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
    );
    let good = run(&kernel, draft_request(&cube, &[1], FIVE_DEGREES));
    let mut shared = good.clone();
    // Face 2 kept as face 1, which face 1 is too; face 2 of the result no one's image.
    shared.built.history.inputs[0].faces[1].kept = Some(1);
    let mut unordered = good.clone();
    unordered.drafted = vec![2, 1];
    let mut foreign = good.clone();
    foreign.drafted = vec![7];
    // Face 2 drafted too, which the history keeps; and face 1, drafted, kept instead.
    let mut also_kept = good.clone();
    also_kept.drafted = vec![1, 2];
    let mut unmodified = good.clone();
    unmodified.built.history.inputs[0].faces[0] = silico_protocol::ElementFate {
        kept: Some(1),
        ..silico_protocol::ElementFate::default()
    };
    // Face 1 modified into an edge: an image of another kind, which `validate` refuses
    // before the draft's own rule, which reads only the image's number.
    let mut wrong_kind = good.clone();
    wrong_kind.built.history.inputs[0].faces[0] = silico_protocol::ElementFate {
        kept: None,
        modified: vec![silico_protocol::Reported {
            element: silico_protocol::ElementRef::edge(1),
            position: 1,
        }],
        generated: vec![],
    };
    // Two inputs, where a draft has one.
    let mut two_inputs = good.clone();
    let first = two_inputs.built.history.inputs[0].clone();
    two_inputs.built.history.inputs.push(first);
    let built = good.built.clone();
    for (answer, cause) in [
        (
            silico_protocol::Reply::Drafted(shared),
            "Face1 and Face2 have one image in the result, its face 1",
        ),
        (
            silico_protocol::Reply::Drafted(unordered),
            "the drafted faces aren't in increasing order, or repeat one",
        ),
        (
            silico_protocol::Reply::Drafted(foreign),
            "the drafted faces name face 7, which the input, of 6 faces, hasn't",
        ),
        (
            silico_protocol::Reply::Drafted(also_kept),
            "the drafted faces name face 2, which the history doesn't modify: a face drafted is a new face",
        ),
        (
            silico_protocol::Reply::Drafted(unmodified),
            "the drafted faces name face 1, which the history doesn't modify: a face drafted is a new face",
        ),
        (silico_protocol::Reply::Drafted(wrong_kind), ""),
        (silico_protocol::Reply::Drafted(two_inputs), ""),
        (silico_protocol::Reply::Built(built), ""),
    ] {
        let faulty = FakeKernel::new(1).unwrap();
        let cube = run(
            &faulty,
            KernelRequest::make(block(20.0, 20.0, 20.0)).unwrap(),
        );
        let reply = answer.clone();
        faulty.answer_instead(move |op| matches!(op, Op::Draft { .. }).then(|| reply.clone()));
        let outcome = faulty
            .submit(Generation(0), draft_request(&cube, &[1], FIVE_DEGREES))
            .wait();
        let Outcome::Done(Err(error)) = outcome else {
            panic!("{answer:?}: {outcome:?}")
        };
        assert_eq!(error.code(), ErrorCode::ProtocolError, "{answer:?}");
        if !cause.is_empty() {
            assert_eq!(error.cause(), Some(cause));
        }
    }
}
