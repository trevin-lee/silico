//! The core's request for the nearest face to each of a list of lines
//! (`KernelRequest::nearest_faces`, docs/design/bolted-joints.md, section 5): what it refuses
//! before asking, the fake kernel's answers (each face at its number along x, as its distances
//! place it), and a worker's reply checked before it's returned. Real bodies' nearest faces
//! are found on a worker (silico-kernel's tests/nearest_faces.rs).

use super::model::WAIT;

use silico_core::ErrorCode;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{Kernel, KernelRequest, Op, Primitive, ShapeData};
use silico_core::pool::Outcome;
use silico_protocol::{AxisLine, Nearest, Reply};

fn run<T: Send + 'static>(
    kernel: &FakeKernel,
    request: KernelRequest<T>,
) -> Result<T, silico_core::Error> {
    let pending = kernel.submit(kernel.generation(), request);
    match pending.wait_timeout(WAIT) {
        Ok(Outcome::Done(result)) => result,
        Ok(Outcome::Superseded) => panic!("superseded"),
        Err(_) => panic!("no outcome within {WAIT:?} (the fake hung)"),
    }
}

fn block(kernel: &FakeKernel) -> ShapeData {
    let block = Primitive::Box {
        dx: 1.0,
        dy: 2.0,
        dz: 3.0,
    };
    run(kernel, KernelRequest::make(block).unwrap()).unwrap()
}

/// A line along z, `x` along, from 3 up to 5, leaving out `except`.
fn line(x: f64, except: &[u32]) -> AxisLine {
    AxisLine {
        from: [x, 0.0, 3.0],
        to: [x, 0.0, 5.0],
        except: except.to_vec(),
    }
}

#[test]
fn lines_no_body_could_be_asked_of_are_refused_before_the_kernel_is_asked() {
    let kernel = FakeKernel::new(1).unwrap();
    let shape = block(&kernel);
    let asked = kernel.calls().len();
    for (lines, parameter) in [
        (vec![], "lines"),
        (vec![line(1.0, &[2, 0])], "lines.0.except"),
        (vec![line(1.0, &[]), line(f64::NAN, &[])], "lines.1.from"),
    ] {
        let Err(refused) = KernelRequest::nearest_faces(&shape, lines) else {
            panic!("{parameter} was asked for");
        };
        assert_eq!(refused.code(), ErrorCode::InvalidInput);
        assert_eq!(refused.parameter(), Some(parameter));
    }
    assert_eq!(kernel.calls().len(), asked);
}

#[test]
fn the_fakes_nearest_face_is_the_nearest_number_along_x() {
    let kernel = FakeKernel::new(1).unwrap();
    let shape = block(&kernel);
    let lines = vec![
        // 3 above face 4, at (4, 0, 0).
        line(4.0, &[]),
        // Without it, 3 and 5 are as near, √(1 + 9) off.
        line(4.0, &[4]),
        // A box has 6 faces: 4 along from the last, and 3 up, is 5.
        line(10.0, &[1]),
        line(4.0, &[1, 2, 3, 4, 5, 6]),
    ];
    let found = run(
        &kernel,
        KernelRequest::nearest_faces(&shape, lines).unwrap(),
    )
    .unwrap();
    let near = |face: u32, distance: f64| {
        Some(Nearest {
            face,
            distance,
            at: [f64::from(face), 0.0, 0.0],
        })
    };
    assert_eq!(
        found,
        [near(4, 3.0), near(3, 10f64.sqrt()), near(6, 5.0), None]
    );
    // Beside face 4, 3 off along y, nearest at its own middle; its ends are √10 off.
    let beside = AxisLine {
        from: [4.0, 3.0, -1.0],
        to: [4.0, 3.0, 1.0],
        except: vec![],
    };
    let found = run(
        &kernel,
        KernelRequest::nearest_faces(&shape, vec![beside]).unwrap(),
    );
    assert_eq!(found.unwrap(), [near(4, 3.0)]);
}

#[test]
fn an_answer_the_lines_could_not_have_is_a_protocol_error() {
    let near = Nearest {
        face: 3,
        distance: 2.0,
        at: [1.0, 2.0, 3.0],
    };
    let with = |change: fn(&mut Nearest)| {
        let mut near = near;
        change(&mut near);
        vec![Some(Nearest { ..near }), None]
    };
    for (what, bad) in [
        ("2 lines asked of, 1 answered", vec![Some(near)]),
        ("2 lines asked of, 3 answered", vec![Some(near), None, None]),
        (
            "lines.0: its face is numbered 0",
            with(|near| near.face = 0),
        ),
        (
            "lines.1: its face, 3, is one it leaves out",
            vec![None, Some(near)],
        ),
        (
            "lines.0: its distance is NaN",
            with(|near| near.distance = f64::NAN),
        ),
        (
            "lines.0: its distance is -1",
            with(|near| near.distance = -1.0),
        ),
        (
            "lines.0: its distance is inf",
            with(|near| near.distance = f64::INFINITY),
        ),
        (
            "lines.0: its point is [1.0, NaN, 3.0]",
            with(|near| near.at[1] = f64::NAN),
        ),
    ] {
        let kernel = FakeKernel::new(1).unwrap();
        let shape = block(&kernel);
        let reply = Reply::NearestFaces(bad);
        kernel
            .answer_instead(move |op| matches!(op, Op::NearestFaces { .. }).then(|| reply.clone()));
        let lines = vec![line(1.0, &[]), line(2.0, &[3])];
        let error = run(
            &kernel,
            KernelRequest::nearest_faces(&shape, lines).unwrap(),
        );
        let error = error.unwrap_err();
        assert_eq!(error.code(), ErrorCode::ProtocolError, "{what}");
        assert_eq!(error.cause(), Some(what));
        assert_eq!(error.suggestion(), Some("start a new kernel worker"));
    }
    // One they could: a face on the line itself, and none for the other.
    let kernel = FakeKernel::new(1).unwrap();
    let shape = block(&kernel);
    let answer = vec![
        Some(Nearest {
            distance: 0.0,
            ..near
        }),
        None,
    ];
    let reply = Reply::NearestFaces(answer.clone());
    kernel.answer_instead(move |op| matches!(op, Op::NearestFaces { .. }).then(|| reply.clone()));
    let lines = vec![line(1.0, &[]), line(2.0, &[3])];
    let found = run(
        &kernel,
        KernelRequest::nearest_faces(&shape, lines).unwrap(),
    );
    assert_eq!(found.unwrap(), answer);
}
