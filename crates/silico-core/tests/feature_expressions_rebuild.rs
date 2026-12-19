//! M7.3's rebuilds of features whose fields hold expressions (docs/design/m7.0-parameters.md,
//! section 5.2), on the fake kernel: a step's key is the value its expression gives, so an
//! expression and the number it comes to share one step and one cache entry; and a
//! parameter's edit rebuilds the features that read it and what uses them, held to the
//! kernel's call record, and nothing for a parameter none reads. The calls expected are
//! worked by hand from the design's example (a block, a pin, and the pin cut from the block).

use crate::cache::{HOLE, Scratch, calls, hole, session, subdirectory_files};
use crate::model::{checked, described, made, published};

use silico_core::document::Checked;
use silico_core::fake::FakeKernel;
use silico_core::recompute::Recompute;

/// The names of the kernel calls `engine` made shapes with since its `from`th, in order.
fn calls_since(engine: &Recompute<FakeKernel>, from: usize) -> Vec<&'static str> {
    made(&engine.kernel().calls()[from..])
}

/// The design's example with two parameters, `r` (a length of `r`) and `q` (a length of
/// `q`, read by nothing), and the pin's radius `radius` (as written).
fn example(r: &str, q: &str, radius: &str) -> Checked {
    let text = crate::example::EXAMPLE
        .replace(
            "\"naming\": 11,\n",
            &format!(
                "\"naming\": 11,\n  \"parameters\": [{{\"name\": \"r\", \"kind\": \"length\", \"value\": {r}}}, {{\"name\": \"q\", \"kind\": \"length\", \"value\": {q}}}],\n"
            ),
        )
        .replace(r#""radius": 2.5"#, &format!(r#""radius": {radius}"#));
    checked(&text)
}

#[test]
fn a_pin_at_r_and_a_pin_at_its_value_share_one_cache_entry_each_step() {
    let dir = Scratch::new("expression-keys");
    let first = session(&dir.0);
    published(&first, example("2.5", "1", "2.5"));
    assert_eq!(
        calls(&first),
        ["Cut", "MakeBox", "MakeCylinder", "Translate"]
    );
    // One entry per step.
    assert_eq!(subdirectory_files(&dir.0).len(), 4);
    drop(first);
    // The pin's radius `=r`, at r 2.5: every step from the cache, and no entry added.
    let second = session(&dir.0);
    let model = published(&second, example("2.5", "1", "\"=r\""));
    assert!(calls(&second).is_empty(), "{:?}", calls(&second));
    assert_eq!(subdirectory_files(&dir.0).len(), 4);
    assert_eq!(hole(&model), HOLE);
    // `=r` at r given as an expression of the same value, `=5 mm / 2`, alike.
    let third = session(&dir.0);
    published(&third, example("\"=5 mm / 2\"", "1", "\"=r\""));
    assert!(calls(&third).is_empty(), "{:?}", calls(&third));
    assert_eq!(subdirectory_files(&dir.0).len(), 4);
}

#[test]
fn a_parameters_edit_rebuilds_its_reader_and_what_uses_it_and_one_read_by_none_nothing() {
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    published(&engine, example("2.5", "1", "\"=r\""));
    // r to 3: the pin, which reads it, its move, and the cut that uses it; never the block.
    let before = engine.kernel().calls().len();
    let model = published(&engine, example("3", "1", "\"=r\""));
    assert_eq!(
        calls_since(&engine, before),
        ["MakeCylinder", "Translate", "Cut"]
    );
    assert_eq!(
        described(&model, "m3tq8v0z"),
        "cut(box(40, 20, 10), translate(cylinder(3, 12), 20, 10, -1))"
    );
    // q, which nothing reads, to 2: nothing.
    let before = engine.kernel().calls().len();
    published(&engine, example("3", "2", "\"=r\""));
    assert!(calls_since(&engine, before).is_empty());
}
