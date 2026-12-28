//! Temporary, copied into silico-kernel's tests in CI: the hostile boxes of
//! adversarial_boolean.rs (`box_booleans_match_interval_arithmetic`'s 1,000 pairs, by its own
//! generator and seed, and `boxes_with_flat_faces_just_past_the_fuzzy_value_…`'s six), each
//! result written down with its volume by hand and nothing asserted, so every setting of the
//! fuzzy value answers every one of them.

use std::io::Write as _;

use proptest::prelude::*;
use proptest::test_runner::{RngSeed, TestRunner};
use silico_kernel::{BooleanOp, Primitive, Shape, boolean, make, summarize, translate};

fn note(line: &str) {
    let path = std::env::var("SILICO_BOXES_LOG").unwrap();
    let mut log = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    log.write_all(format!("{line}\n").as_bytes()).unwrap();
}

fn block(size: [f64; 3], offset: [f64; 3]) -> Shape {
    let made = make(&Primitive::Box {
        dx: size[0],
        dy: size[1],
        dz: size[2],
    })
    .unwrap();
    translate(&made, offset).unwrap().shape
}

/// Each boolean of a box at the origin and one at `o`, by interval arithmetic.
fn record(what: &str, a: [f64; 3], b: [f64; 3], o: [f64; 3]) {
    let base = make(&Primitive::Box {
        dx: a[0],
        dy: a[1],
        dz: a[2],
    })
    .unwrap();
    let tool = block(b, o);
    let (va, vb) = (a.iter().product::<f64>(), b.iter().product::<f64>());
    let across: Vec<f64> = (0..3)
        .map(|i| a[i].min(o[i] + b[i]) - 0.0_f64.max(o[i]))
        .collect();
    let held: Vec<f64> = across.iter().map(|x| x.max(0.0)).collect();
    let common = held.iter().product::<f64>();
    let area = held[0] * held[1] + held[1] * held[2] + held[0] * held[2];
    let round = (0..3)
        .map(|i| (a[i].max(o[i] + b[i]) - 0.0_f64.min(o[i])).powi(2))
        .sum::<f64>()
        .sqrt();
    for (op, want) in [
        (BooleanOp::Fuse, va + vb - common),
        (BooleanOp::Cut, va - common),
        (BooleanOp::Common, common),
    ] {
        let said = match boolean(op, &base, &tool) {
            Ok(built) => {
                let s = summarize(&built.shape).unwrap();
                format!(
                    "\"volume\": {}, \"ok\": {}, \"solids\": {}",
                    s.volume, s.valid, built.history.result.solids
                )
            }
            Err(refused) => format!("\"refused\": \"{:?}\"", refused.kind()),
        };
        note(&format!(
            "{{\"part\": \"{what}\", \"does\": \"{op:?}\", \"a\": {a:?}, \"b\": {b:?}, \"o\": {o:?}, \"want\": {want:e}, \"base\": {va:e}, \"tool_volume\": {vb:e}, \"f\": {:e}, \"area\": {area:e}, {said}}}",
            1e-6 * round
        ));
    }
}

fn offset() -> impl Strategy<Value = f64> {
    let whole = prop_oneof![
        Just(0.0),
        Just(0.5),
        Just(1.0),
        Just(-1.0),
        Just(2.0),
        Just(-0.5)
    ];
    let nudge = prop_oneof![
        4 => Just(0.0),
        1 => Just(1e-7),
        1 => Just(-1e-7),
        1 => Just(2e-7),
        1 => Just(-2e-7),
        1 => Just(1e-9),
        1 => Just(-1e-9),
        1 => Just(1e-4),
        1 => Just(-1e-4),
        1 => Just(5e-6),
        1 => Just(-5e-6),
        1 => Just(5e-5),
        1 => Just(-5e-5),
    ];
    (whole, nudge).prop_map(|(w, n)| w + n)
}

fn size() -> impl Strategy<Value = f64> {
    prop_oneof![
        Just(1.0),
        Just(2.0),
        Just(0.5),
        Just(1.0 + 1e-7),
        Just(3.0),
        0.1f64..4.0
    ]
}

#[test]
fn hostile_boxes_written_down() {
    let mut runner = TestRunner::new(ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        rng_seed: RngSeed::Fixed(0x5111_c0b0),
        ..ProptestConfig::default()
    });
    runner
        .run(
            &(
                (size(), size(), size()),
                (size(), size(), size()),
                (offset(), offset(), offset()),
            ),
            |(a, b, o)| {
                record(
                    "box",
                    [a.0, a.1, a.2],
                    [b.0, b.1, b.2],
                    [o.0, o.1, o.2],
                );
                Ok(())
            },
        )
        .unwrap();
    let side = 1.000_000_1;
    for d in [3e-6, 4e-6, 5e-6, 6e-6, 8e-6, 1e-5] {
        record("just-past", [side, 1.0, side], [side, 3.0, side], [0.5, d, 0.5]);
    }
}
