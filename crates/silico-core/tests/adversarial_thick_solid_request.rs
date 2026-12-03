//! break-it: the core's thick solid request (`KernelRequest::thick_solid`, docs/ports/
//! shell.md, §7) at the edges of `check_thick_solid`, and the fake kernel's symbolic thick
//! solid: every thickness the check takes or refuses one ulp either side of each bound, face
//! numbers at the ends of `u32`, a repeat far down a long list, every choice of faces of a
//! cube, and the fake's own bytes read back at each edge value. Real solids are hollowed on
//! a worker in silico-kernel's tests/adversarial_thick_solid.rs. Expected values are the
//! check's documented bounds and the fake's documented history, by hand.

use super::model::WAIT;

use silico_core::ErrorCode;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    BuiltData, ElementKind, Kernel, KernelRequest, Primitive, ShapeData, ThickJoin,
};
use silico_core::pool::Outcome;
use silico_protocol::{LENGTH_TOLERANCE, MAX_LENGTH};

fn run<T: Send + 'static>(
    kernel: &FakeKernel,
    request: KernelRequest<T>,
) -> Result<T, silico_core::Error> {
    match kernel
        .submit(kernel.generation(), request)
        .wait_timeout(WAIT)
    {
        Ok(Outcome::Done(result)) => result,
        Ok(Outcome::Superseded) => panic!("superseded"),
        Err(_) => panic!("no outcome within {WAIT:?} (the fake hung)"),
    }
}

fn cube(kernel: &FakeKernel) -> ShapeData {
    run(
        kernel,
        KernelRequest::make(Primitive::Box {
            dx: 20.0,
            dy: 20.0,
            dz: 20.0,
        })
        .unwrap(),
    )
    .unwrap()
}

/// The thicknesses the check refuses: within 1e-7 of none (both bounds and every value
/// between, signed zeros and subnormals among them), past a kilometre by an ulp, and every
/// value that isn't finite.
fn refused_thicknesses() -> Vec<f64> {
    let mut all = vec![
        0.0,
        -0.0,
        f64::from_bits(1),
        -f64::from_bits(1),
        f64::MIN_POSITIVE,
        LENGTH_TOLERANCE,
        -LENGTH_TOLERANCE,
        LENGTH_TOLERANCE.next_down(),
        MAX_LENGTH.next_up(),
        -MAX_LENGTH.next_up(),
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
    ];
    all.extend([1e-7f64.next_down(), -(1e-7f64.next_down())]);
    all
}

/// The thicknesses it takes: an ulp past 1e-7 and a kilometre exactly, either way.
const TAKEN: [f64; 4] = [1.0000000000000002e-7, -1.0000000000000002e-7, 1e6, -1e6];

#[test]
fn every_thickness_past_the_checks_bounds_is_refused_naming_it_before_sending() {
    let kernel = FakeKernel::new(1).unwrap();
    let c = cube(&kernel);
    let calls = kernel.calls().len();
    for thickness in refused_thicknesses() {
        let Err(error) = KernelRequest::thick_solid(&c, &[6], thickness, ThickJoin::Arc) else {
            panic!("{thickness:e} was taken");
        };
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{thickness:e}");
        assert_eq!(error.parameter(), Some("thickness"), "{thickness:e}");
        assert!(
            error
                .message()
                .starts_with("the thick solid's thickness must be a length"),
            "{thickness:e}: {}",
            error.message()
        );
        assert!(error.suggestion().is_some(), "{thickness:e}");
    }
    assert_eq!(kernel.calls().len(), calls, "nothing reached the kernel");
}

// Each thickness the check takes is built by the fake, and its bytes, which spell the
// thickness, read back as the fake's own shape: an ulp past 1e-7 and a kilometre, either
// way, each join.
#[test]
fn every_thickness_at_the_checks_bounds_is_built_and_read_back() {
    let kernel = FakeKernel::new(1).unwrap();
    let c = cube(&kernel);
    for thickness in TAKEN {
        for join in [ThickJoin::Arc, ThickJoin::Intersection] {
            let request = KernelRequest::thick_solid(&c, &[6], thickness, join).unwrap();
            let made: BuiltData = run(&kernel, request).unwrap();
            made.history.validate(1).unwrap();
            let summary = run(&kernel, KernelRequest::summarize(&made.shape)).unwrap();
            assert_eq!(summary.faces, 11, "{thickness:e} {join:?}");
            let again = KernelRequest::thick_solid(&c, &[6], thickness, join).unwrap();
            assert_eq!(run(&kernel, again).unwrap().shape, made.shape);
        }
    }
}

// Face numbers are checked against the shape by the kernel, not by the request: 0 and
// u32::MAX are sent, and refused there as a face the shape hasn't, naming `faces`.
#[test]
fn faces_at_the_ends_of_u32_are_sent_and_refused_against_the_shape() {
    let kernel = FakeKernel::new(1).unwrap();
    let c = cube(&kernel);
    for faces in [
        vec![0],
        vec![u32::MAX],
        vec![1, u32::MAX],
        vec![u32::MAX, 0],
    ] {
        let request = KernelRequest::thick_solid(&c, &faces, -2.0, ThickJoin::Arc).unwrap();
        let error = run(&kernel, request).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{faces:?}");
        assert_eq!(error.parameter(), Some("faces"), "{faces:?}");
    }
}

// A repeat two hundred thousand faces down a list: refused naming that face, promptly.
#[test]
fn a_face_repeated_far_down_a_long_list_is_refused_naming_it() {
    let kernel = FakeKernel::new(1).unwrap();
    let c = cube(&kernel);
    let mut faces: Vec<u32> = (1..=200_000).collect();
    faces.push(77);
    let started = std::time::Instant::now();
    let Err(error) = KernelRequest::thick_solid(&c, &faces, -2.0, ThickJoin::Arc) else {
        panic!("a repeated face was taken");
    };
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(error.parameter(), Some("faces"));
    assert_eq!(error.message(), "face 77 is listed twice");
}

// Every choice of some but not all of a cube's six faces (62 of them): the fake's history
// as its documentation has it, each removed face modified into the face of its own number,
// each other kept and generating one offset numbered after the six, in face order; 12 − k
// faces; and a thick solid of that, removing one of its offset faces (which have no edges),
// as consistent.
#[test]
fn every_choice_of_a_cubes_faces_gives_the_fakes_documented_history() {
    let kernel = FakeKernel::new(1).unwrap();
    let c = cube(&kernel);
    for mask in 1u32..63 {
        let removed: Vec<u32> = (1..=6).filter(|f| mask & (1 << (f - 1)) != 0).collect();
        let made = run(
            &kernel,
            KernelRequest::thick_solid(&c, &removed, -2.0, ThickJoin::Arc).unwrap(),
        )
        .unwrap();
        made.history.validate(1).unwrap();
        let k = removed.len() as u32;
        assert_eq!(made.history.result.faces, 12 - k, "{removed:?}");
        assert_eq!(made.history.result.solids, 1);
        let mut next = 6;
        for (n, fate) in (1u32..).zip(&made.history.inputs[0].faces) {
            if removed.contains(&n) {
                assert_eq!(fate.kept, None);
                assert!(fate.generated.is_empty());
                assert_eq!(fate.modified.len(), 1);
                assert_eq!(fate.modified[0].element.index, n);
            } else {
                next += 1;
                assert_eq!(fate.kept, Some(n));
                assert_eq!(fate.generated.len(), 1);
                assert_eq!(fate.generated[0].element.kind, ElementKind::Face);
                assert_eq!(fate.generated[0].element.index, next, "{removed:?}");
            }
        }
        // Again, removing its last offset face.
        let last = made.history.result.faces;
        let again = run(
            &kernel,
            KernelRequest::thick_solid(&made.shape, &[last], 1.0, ThickJoin::Intersection).unwrap(),
        )
        .unwrap();
        again.history.validate(1).unwrap();
        assert_eq!(again.history.result.faces, 2 * last - 1, "{removed:?}");
    }
}
