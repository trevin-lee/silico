//! A STEP file read, in the core (`KernelRequest::read_step`, `StepReader`), on the fake
//! kernel: the solids a file of the fake's own states, what's refused before a worker is
//! asked, a worker's refusal in the read's words, and replies no worker should send. Expected
//! values are by hand from the file and the reply; a real file's are the real worker's tests'
//! (silico-kernel, step_import.rs).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use proptest::prelude::*;
use silico_core::fake::FakeKernel;
use silico_core::kernel::Op;
use silico_core::step_worker::StepReader;
use silico_core::{Error, ErrorCode};
use silico_protocol::{
    Blob, Failure, LooseShapes, MAX_STEP_FILE, Refusal, Reply, ShapeCounts, SolidFault, StepCame,
    StepFault, StepPlace, StepRead, StepShape, StepSolid,
};

/// Three solids in two products: a 10 × 20 × 30 box, a ⌀10 × 40 pin, and a 5 cube.
const FILE: &str = "FAKE STEP\nplate\tbox 10 20 30\npin\tcylinder 5 40\npin\tbox 5 5 5";

fn read(kernel: &FakeKernel, file: &[u8]) -> Result<StepRead, Error> {
    kernel
        .read_step(Blob::inline(file.to_vec()), &|_| {})
        .map(|(read, _)| read)
}

/// The reply a kernel gives to every read.
fn answering(reply: StepRead) -> FakeKernel {
    let kernel = FakeKernel::new(1).unwrap();
    kernel.answer_instead(move |op| {
        matches!(op, Op::ReadStep { .. }).then(|| Reply::StepRead(Box::new(reply.clone())))
    });
    kernel
}

/// What the fake reads of [`FILE`].
fn sound() -> StepRead {
    read(&FakeKernel::new(1).unwrap(), FILE.as_bytes()).unwrap()
}

#[test]
fn a_files_solids_come_in_its_order_each_with_its_product_and_measures() {
    let read = sound();
    let solids: Vec<_> = read
        .placed()
        .map(|(solid, shape)| {
            let StepCame::Solid(sound) = &shape.came else {
                panic!("{shape:?}");
            };
            assert_eq!((solid.place, solid.far), (StepPlace::HERE, None));
            let s = &sound.summary;
            (
                shape.entity,
                shape.product.as_str(),
                s.volume,
                [s.faces, s.edges, s.vertices],
            )
        })
        .collect();
    // 10 · 20 · 30, π · 25 · 40, and 5³; a pin is its side, two ends, two rims, and a seam.
    assert_eq!(
        [solids[0], solids[2]],
        [
            (Some(2), "plate", 6000.0, [6, 12, 8]),
            (Some(4), "pin", 125.0, [6, 12, 8])
        ]
    );
    let (entity, product, volume, counts) = solids[1];
    assert_eq!((entity, product, counts), (Some(3), "pin", [3, 3, 2]));
    assert!((volume - 1000.0 * std::f64::consts::PI).abs() < 1e-9 * volume);
    assert_eq!(solids.len(), 3);
    assert_eq!(read.loose, LooseShapes::default());
    assert_eq!(
        (read.left_out.total, read.triangulated, read.other_files),
        (0, 0, 0)
    );
}

#[test]
fn the_reader_says_which_build_read_it() {
    let kernel = Arc::new(FakeKernel::new(1).unwrap());
    let (_, by) = kernel
        .read_step(Blob::inline(FILE.as_bytes().to_vec()), &|_| {})
        .unwrap();
    assert_eq!(by, "fake STEP worker");
}

#[test]
fn a_file_too_large_is_refused_before_a_worker_is_asked() {
    let kernel = FakeKernel::new(1).unwrap();
    let error = read(&kernel, &vec![b' '; MAX_STEP_FILE + 1]).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("file"));
    assert_eq!(
        error.message(),
        "the STEP file is 268435457 bytes, more than the 268435456 Silico reads"
    );
    assert_eq!(
        error.suggestion(),
        Some("export the parts you need to a file of their own")
    );
    assert!(kernel.asked().is_empty(), "{:?}", kernel.asked());
}

#[test]
fn a_file_that_isnt_step_is_refused_in_the_reads_words() {
    for file in [
        "",
        "ISO-10303-21;",
        "FAKE STEP\nplate box 10 20 30",
        "FAKE STEP\n\u{FE}\tbox",
    ] {
        let error = read(&FakeKernel::new(1).unwrap(), file.as_bytes()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{file:?}");
        assert_eq!(error.parameter(), Some("file"), "{file:?}");
        assert_eq!(
            error.message(),
            "the file isn't a STEP file Silico can read",
            "{file:?}"
        );
        assert_eq!(
            error.suggestion(),
            Some("export the file again as STEP (AP203, AP214, or AP242)"),
            "{file:?}"
        );
    }
}

#[test]
fn a_workers_refusal_names_the_files_entity() {
    let kernel = FakeKernel::new(1).unwrap();
    kernel.refuse_as_worker(|op| {
        matches!(op, Op::ReadStep { .. }).then(|| {
            Failure::new(Refusal::StepNotRead {
                fault: StepFault::Mirrors { entity: 214 },
            })
        })
    });
    let error = read(&kernel, FILE.as_bytes()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("file"));
    assert_eq!(
        error.message(),
        "the STEP file's placement #214 mirrors what it places, and a part is placed as it is"
    );
}

#[test]
fn a_solid_that_failed_keeps_its_place() {
    let mut reply = sound();
    reply.shapes[0].came = StepCame::Faulty(SolidFault::Open);
    reply.shapes[1].came = StepCame::Otherwise(ShapeCounts {
        loose: LooseShapes {
            shells: 2,
            ..LooseShapes::default()
        },
        ..ShapeCounts::default()
    });
    assert_eq!(
        read(&answering(reply.clone()), FILE.as_bytes()).unwrap(),
        reply
    );
}

/// A reply no worker should send is the worker's fault, whatever it says.
fn refused_reply(reply: StepRead) -> String {
    let error = read(&answering(reply), FILE.as_bytes()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ProtocolError);
    let suggestion = error.suggestion().unwrap();
    assert!(
        suggestion.contains("a bug in Silico's STEP worker"),
        "{suggestion}"
    );
    error
        .message()
        .strip_prefix("the STEP worker sent a read that contradicts itself: ")
        .unwrap()
        .to_owned()
}

/// `change` made to the first solid's reading.
fn with_first(change: impl Fn(&mut silico_protocol::ReadSolid)) -> StepRead {
    let mut read = sound();
    let StepCame::Solid(solid) = &mut read.shapes[0].came else {
        panic!("{:?}", read.shapes[0]);
    };
    change(solid);
    read
}

#[test]
fn a_reply_that_contradicts_itself_is_the_workers_fault() {
    let cases = [
        (
            with_first(|s| s.summary.volume = f64::NAN),
            "shape 0: it has a volume of NaN mm³ in 2200 mm² of faces, which is none to speak of",
        ),
        (
            with_first(|s| s.summary.valid = false),
            "shape 0: it isn't said to be valid",
        ),
        (
            with_first(|s| {
                s.description.faces.pop();
            }),
            "shape 0: it describes 5 faces, and its summary counts 6",
        ),
        (
            {
                let mut read = sound();
                read.solids[2].shape = 3;
                read
            },
            "solid 3: it's shape 3 of 3",
        ),
        (
            StepRead {
                shapes: vec![StepShape {
                    entity: Some(1),
                    product: String::new(),
                    came: StepCame::Faulty(SolidFault::Invalid),
                }],
                solids: vec![
                    StepSolid {
                        shape: 0,
                        place: StepPlace::HERE,
                        far: None,
                    };
                    1001
                ],
                ..sound()
            },
            "it has 1001 solids",
        ),
    ];
    for (reply, wrong) in cases {
        assert_eq!(refused_reply(reply), wrong);
    }
}

#[test]
fn a_reply_of_another_kind_is_the_workers_fault() {
    let kernel = FakeKernel::new(1).unwrap();
    kernel.answer_instead(|op| {
        matches!(op, Op::ReadStep { .. }).then(|| Reply::Echo {
            data: Blob::inline(vec![1]),
        })
    });
    let error = read(&kernel, FILE.as_bytes()).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ProtocolError);
    assert_eq!(
        error.message(),
        "the STEP worker answered ReadStep with the wrong kind of reply"
    );
}

#[test]
fn a_read_stopped_says_so() {
    let kernel = FakeKernel::new(1).unwrap();
    let _held = kernel.hold(|op| matches!(op, Op::ReadStep { .. }));
    let error = kernel
        .read_step(Blob::inline(FILE.as_bytes().to_vec()), &|stop| stop.stop())
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::WorkerCrashed);
    assert_eq!(error.suggestion(), Some("it was stopped: run it again"));
}

proptest! {
    /// Any bytes are read or refused as not STEP: the fake's reader never panics.
    #[test]
    fn any_bytes_are_read_or_refused(file in prop::collection::vec(any::<u8>(), 0..200)) {
        let mut own = b"FAKE STEP\n".to_vec();
        own.extend(&file);
        let kernel = FakeKernel::new(1).unwrap();
        for bytes in [&file, &own] {
            if let Err(error) = read(&kernel, bytes) {
                prop_assert_eq!(error.code(), ErrorCode::InvalidInput);
            }
        }
    }
}
