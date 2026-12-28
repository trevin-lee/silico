//! break-it for M4.5's `mass_properties` (`command::measure`, `command::wire::measure`):
//! requests wrong in every field, documents with no bodies, many refused bodies, bodies
//! that are tiny, inside out, or empty as a worker says them, centres past what a length
//! holds, results of extreme values held to the committed snapshot, and reads of a session
//! closed, unknown, flooded, and rebuilt from its cache. Expected values come from the
//! design (docs/design/m4.1-command-api.md, section 7: written to the millionth), the
//! snapshot's own descriptions, by-hand volumes (l × w × h), the protocol's `summary_fault`
//! ("a summary no shape has"), and `check`'s word for the same summary.
//!
//! And QM.3's masses (docs/design/quantities-and-materials.md, sections 3.3, 6, and 8): the
//! greatest and the least, inside out, past what's held, ties by their definition, names made
//! to be misread, bodies whose features failed or are suppressed, many bodies of many
//! materials, and reads racing edits of a density.

use super::listing::{BOX, TWO_BODIES, answer, codes, fixture, model_of};
use super::model::{checked, id, published};
use super::references::{BLOCK, HEAD, fillet};
use super::within::within;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::command::measure::{Bodies, Mass, MassProperties, mass_properties};
use silico_core::command::wire::measure::MassPropertiesRequest;
use silico_core::command::wire::{Layout, ToWire, write};
use silico_core::command::{ModelChoice, Problems, Revision, SessionId};
use silico_core::document::json::{Node, read};
use silico_core::document::{Density, ItemId, Length, MaterialFrom, Measure};
use silico_core::fake::FakeKernel;
use silico_core::kernel::Op;
use silico_core::recompute::{Model, Recompute};
use silico_protocol::{Reply, ShapeSummary};

fn parsed(text: &str) -> Node {
    read(text.as_bytes()).unwrap()
}

fn written<T: ToWire>(value: &T) -> String {
    write(&value.to_wire(), Layout::Canonical).unwrap()
}

/// Each refusal's parameter (empty for none) and message, in order.
fn said(problems: &Problems) -> Vec<(String, String)> {
    problems
        .errors()
        .iter()
        .map(|e| {
            (
                e.parameter().unwrap_or("").to_owned(),
                e.message().to_owned(),
            )
        })
        .collect()
}

/// The committed snapshot's `part`, or its definition `def` in it.
fn snapshot_part(part: &str, def: Option<&str>) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/contract/commands/mass_properties.json");
    let schema: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let root = &schema[part];
    match def {
        None => root.clone(),
        Some(def) => serde_json::json!({"$defs": root["$defs"], "$ref": format!("#/$defs/{def}")}),
    }
}

fn holds(schema: &serde_json::Value, text: &str, what: &str) {
    let validator = jsonschema::validator_for(schema).unwrap();
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    let errors: Vec<String> = validator
        .iter_errors(&value)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{what}: {errors:?}\n{text}");
}

fn valid(schema: &serde_json::Value, text: &str) -> bool {
    let validator = jsonschema::validator_for(schema).unwrap();
    validator.is_valid(&serde_json::from_str(text).unwrap())
}

fn doc(features: &[String]) -> String {
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 5, "features": [{}]}}"#,
        features.join(", ")
    )
}

fn boxed(id: &str, position: [&str; 3], size: [&str; 3]) -> String {
    format!(
        r#"{{"id": "{id}", "type": "box", "v": 1, "name": "B", "position": [{}, {}, {}], "length": {}, "width": {}, "height": {}}}"#,
        position[0], position[1], position[2], size[0], size[1], size[2]
    )
}

/// The ID of the `n`th box (from 0): 8 characters of the IDs' alphabet.
fn nth_id(n: usize) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut out = [b'b'; 8];
    let mut k = n;
    for slot in out.iter_mut().rev().take(4) {
        *slot = DIGITS[k % 32];
        k /= 32;
    }
    String::from_utf8(out.to_vec()).unwrap()
}

/// `BOX` (a 1 mm box) rebuilt on a fake kernel whose worker answers each summary with
/// `summary` instead.
fn forged(summary: ShapeSummary) -> Arc<Model> {
    forged_of(BOX, summary)
}

/// `text` rebuilt on such a kernel, every solid of it measured so.
fn forged_of(text: &str, summary: ShapeSummary) -> Arc<Model> {
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().answer_instead(move |op| match op {
        Op::Summarize { .. } => Some(Reply::Summary(summary.clone())),
        _ => None,
    });
    published(&engine, checked(text))
}

/// A 1 mm box's summary as a worker would give it, with `change` made to it.
fn box_summary(change: impl FnOnce(&mut ShapeSummary)) -> ShapeSummary {
    let mut s = ShapeSummary {
        volume: 1.0,
        area: 6.0,
        center: [0.5, 0.5, 0.5],
        faces: 6,
        edges: 12,
        vertices: 8,
        bounds: Some([[0.0; 3], [1.0; 3]]),
        valid: true,
    };
    change(&mut s);
    s
}

// --- The request, read strictly ---------------------------------------------------------

#[test]
fn a_request_wrong_in_every_field_says_each_reason_in_the_shapes_order() {
    let refused =
        MassPropertiesRequest::read(&parsed(r#"{"session": 1, "model": "now", "feature": 5}"#))
            .unwrap_err();
    let params: Vec<String> = said(&refused).into_iter().map(|(p, _)| p).collect();
    assert_eq!(
        params,
        ["session", "model", "feature"],
        "{:?}",
        said(&refused)
    );
    assert_eq!(refused.total(), 3);
}

#[test]
fn a_request_missing_feature_is_refused_naming_it_as_the_snapshot_requires_it() {
    let text = r#"{"session": "s1", "model": "current"}"#;
    let refused = MassPropertiesRequest::read(&parsed(text)).unwrap_err();
    assert_eq!(
        codes(&refused),
        [(ErrorCode::InvalidInput, Some("feature".to_owned()))],
        "{:?}",
        said(&refused)
    );
    assert!(!valid(&snapshot_part("request", None), text));
}

#[test]
fn a_request_with_an_unknown_field_is_refused_naming_it() {
    let text = r#"{"session": "s1", "model": "current", "feature": null, "density": 7.85}"#;
    let refused = MassPropertiesRequest::read(&parsed(text)).unwrap_err();
    assert_eq!(refused.errors().len(), 1, "{:?}", said(&refused));
    assert_eq!(refused.errors()[0].parameter(), Some("density"));
    assert!(!valid(&snapshot_part("request", None), text));
}

#[test]
fn a_feature_that_isnt_an_id_is_refused_by_the_reader_and_the_snapshot_alike() {
    for feature in [
        r#""K7F2QX3M""#,
        r#""""#,
        r#""null""#,
        r#""k7f2qx3""#,
        r#""k7f2qx3mm""#,
        r#""k7f2qx3i""#,
        r#""k7f2qx3m ""#,
        r#""k7f2qx3\u0000""#,
        r#"["k7f2qx3m"]"#,
        r#"{"id": "k7f2qx3m"}"#,
        "true",
        "12345678",
    ] {
        let text = format!(r#"{{"session": "s1", "model": "current", "feature": {feature}}}"#);
        let refused = MassPropertiesRequest::read(&parsed(&text)).unwrap_err();
        assert_eq!(
            codes(&refused),
            [(ErrorCode::InvalidInput, Some("feature".to_owned()))],
            "{feature}: {:?}",
            said(&refused)
        );
        assert!(
            !valid(&snapshot_part("request", None), &text),
            "the snapshot takes {feature}"
        );
    }
}

#[test]
fn a_feature_given_is_read_and_written_back_byte_for_byte_and_holds_to_its_snapshot() {
    let text = r#"{"session": "s42", "model": "published", "feature": "k7f2qx3m"}"#;
    let request = MassPropertiesRequest::read(&parsed(text)).unwrap();
    assert_eq!(
        request,
        MassPropertiesRequest {
            session: SessionId::parse("s42").unwrap(),
            model: ModelChoice::Published,
            feature: Some(id("k7f2qx3m")),
        }
    );
    assert_eq!(written(&request), text);
    holds(&snapshot_part("request", None), text, "request");
}

#[test]
fn a_request_that_isnt_an_object_is_one_reason() {
    for text in ["null", "[]", r#""mass_properties""#, "0"] {
        let refused = MassPropertiesRequest::read(&parsed(text)).unwrap_err();
        assert_eq!(refused.total(), 1, "{text}: {:?}", said(&refused));
    }
}

// --- What it reads ----------------------------------------------------------------------

#[test]
fn a_document_with_no_features_has_no_bodies_to_measure() {
    let model = model_of(&doc(&[]));
    assert_eq!(
        mass_properties(&model, None).unwrap(),
        Bodies { bodies: Vec::new() }
    );
    assert_eq!(
        written(&mass_properties(&model, None).unwrap()),
        r#"{"bodies": []}"#
    );
}

#[test]
fn bodies_come_in_timeline_order_not_in_the_order_of_their_ids() {
    let text = doc(&[
        boxed("zzzzzzzz", ["0", "0", "0"], ["1", "1", "1"]),
        boxed("00000000", ["5", "0", "0"], ["2", "1", "1"]),
        boxed("mmmmmmmm", ["9", "0", "0"], ["3", "1", "1"]),
    ]);
    let model = model_of(&text);
    let bodies = mass_properties(&model, None).unwrap().bodies;
    let order: Vec<&str> = bodies.iter().map(|b| b.feature.as_str()).collect();
    assert_eq!(order, ["zzzzzzzz", "00000000", "mmmmmmmm"]);
    // 1, 2, 3 mm³ by hand.
    let volumes: Vec<Measure> = bodies.iter().map(|b| b.volume).collect();
    assert_eq!(
        volumes,
        [1_000_000, 2_000_000, 3_000_000].map(Measure::from_millionths)
    );
    // And the same twice over: nothing depends on the run.
    assert_eq!(mass_properties(&model, None).unwrap().bodies, bodies);
}

#[test]
fn a_box_centred_on_the_origin_has_its_centre_written_as_zeros_not_negative_zeros() {
    let model = model_of(&doc(&[boxed(
        "bbbbbbbb",
        ["-0.5", "-0.5", "-0.5"],
        ["1", "1", "1"],
    )]));
    let bodies = mass_properties(&model, None).unwrap();
    assert_eq!(bodies.bodies[0].center_of_mass, [Length::from_nm(0); 3]);
    let text = written(&bodies);
    assert!(text.contains(r#""center_of_mass": [0, 0, 0]"#), "{text}");
    holds(&snapshot_part("result", None), &text, "result");
}

#[test]
fn a_kilometre_cube_far_out_is_measured_exactly_and_written_as_the_snapshot_takes_it() {
    // 1e6 mm on a side: 1e18 mm³, 6e12 mm², centred at (-5e5, 5e5, 5e5) from a corner at
    // (-1e6, 0, 0).
    let model = model_of(&doc(&[boxed(
        "bbbbbbbb",
        ["-1000000", "0", "0"],
        ["1000000", "1000000", "1000000"],
    )]));
    let bodies = mass_properties(&model, None).unwrap();
    assert_eq!(bodies.bodies.len(), 1);
    let MassProperties {
        feature,
        volume,
        area,
        center_of_mass,
        ..
    } = &bodies.bodies[0];
    assert_eq!(feature, &id("bbbbbbbb"));
    assert_eq!(
        *volume,
        Measure::from_millionths(1_000_000_000_000_000_000_000_000)
    );
    assert_eq!(*area, Measure::from_millionths(6_000_000_000_000_000_000));
    assert_eq!(
        *center_of_mass,
        [-500_000_000_000, 500_000_000_000, 500_000_000_000].map(Length::from_nm)
    );
    let text = written(&bodies);
    assert!(text.contains(r#""volume": 1000000000000000000"#), "{text}");
    holds(&snapshot_part("result", None), &text, "result");
}

#[test]
fn a_hundred_and_fifty_bodies_refused_list_the_first_hundred_and_count_them_all() {
    let features: Vec<String> = (0..150)
        .map(|n| {
            boxed(
                &nth_id(n),
                [&format!("{}", n * 2), "0", "0"],
                ["1", "1", "1"],
            )
        })
        .collect();
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "Summarize")
            .then(|| silico_core::Error::new(ErrorCode::InvalidResult, "no measure today"))
    });
    let model = published(&engine, checked(&doc(&features)));
    let refused = mass_properties(&model, None).unwrap_err();
    assert_eq!(refused.errors().len(), 100);
    assert_eq!(refused.total(), 150);
    // In timeline order, each naming its own feature.
    let named: Vec<&str> = refused
        .errors()
        .iter()
        .map(|e| e.feature().unwrap())
        .collect();
    let expected: Vec<String> = (0..100).map(nth_id).collect();
    assert_eq!(named, expected);
}

#[test]
fn one_body_refused_among_good_ones_refuses_the_call_naming_only_it_and_the_rest_still_read() {
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    // The second box alone (2 mm long) is refused its summary.
    engine.kernel().refuse(|op| match op {
        Op::Summarize { shape } => FakeKernel::describe(shape)
            .filter(|made| made.contains("box(2,"))
            .map(|_| silico_core::Error::new(ErrorCode::InvalidResult, "not this one")),
        _ => None,
    });
    let text = doc(&[
        boxed("aaaaaaaa", ["0", "0", "0"], ["1", "1", "1"]),
        boxed("bbbbbbbb", ["5", "0", "0"], ["2", "1", "1"]),
        boxed("cccccccc", ["9", "0", "0"], ["3", "1", "1"]),
    ]);
    let model = published(&engine, checked(&text));
    let refused = mass_properties(&model, None).unwrap_err();
    let named: Vec<Option<&str>> = refused.errors().iter().map(|e| e.feature()).collect();
    assert_eq!(named, [Some("bbbbbbbb")], "{:?}", said(&refused));
    // Asked for by name, it's refused naming `feature`... and its neighbours still read.
    let alone = mass_properties(&model, Some(&id("bbbbbbbb"))).unwrap_err();
    assert_eq!(alone.errors()[0].feature(), Some("bbbbbbbb"));
    let third = mass_properties(&model, Some(&id("cccccccc"))).unwrap();
    assert_eq!(third.bodies[0].volume, Measure::from_millionths(3_000_000));
}

#[test]
fn a_body_whose_references_broke_gives_every_broken_reference_counted() {
    let text = format!(
        "{HEAD}{BLOCK},\n{}]}}",
        fillet(
            "f0000001",
            "k7f2qx3m",
            &[
                "k7f2qx3m.box.Edge13",
                "k7f2qx3m.box.Edge14",
                "k7f2qx3m.box.Edge15"
            ],
            "0.5"
        )
    );
    let model = model_of(&text);
    let refused = mass_properties(&model, Some(&id("f0000001"))).unwrap_err();
    let codes: Vec<ErrorCode> = refused.errors().iter().map(|e| e.code()).collect();
    assert_eq!(
        codes,
        [ErrorCode::ReferenceBroken; 3],
        "{:?}",
        said(&refused)
    );
    assert_eq!(refused.total(), 3);
    // Every body: the fillet failed, so it consumed nothing, and the block is the body, as
    // if the fillet were suppressed (SolidWorks' rebuild; `Model::bodies`): its 40 × 20 ×
    // 10 block's 8000 mm³, with no word of the fillet.
    let every = mass_properties(&model, None).unwrap().bodies;
    assert_eq!(every.len(), 1);
    assert_eq!(every[0].feature, id("k7f2qx3m"));
    assert_eq!(every[0].volume, Measure::from_millionths(8_000_000_000));
}

// --- What a measure holds ---------------------------------------------------------------

#[test]
fn a_micrometre_cube_is_measured_to_the_millionth_its_fingerprint_holds() {
    // Found by /break-it: the design said "precise to a relative 1e-9", which six decimals
    // aren't for a small solid. Decided: the measures are integrated to 1e-9 and written as
    // the fingerprint holds them, to a millionth of a mm³ and mm² (the design and snapshot
    // now say so). 0.001 mm on a side, which the gate admits, is 1e-9 mm³ by hand, 0 to a
    // millionth; its six faces' 6e-6 mm² are 0.000006.
    let model = model_of(&doc(&[boxed(
        "bbbbbbbb",
        ["0", "0", "0"],
        ["0.001", "0.001", "0.001"],
    )]));
    let body = &mass_properties(&model, None).unwrap().bodies[0];
    assert_eq!(body.volume, Measure::from_millionths(0));
    assert_eq!(body.area, Measure::from_millionths(6));
}

#[test]
fn a_small_boxs_volume_and_area_are_rounded_to_the_millionth() {
    // As above: 0.0123 mm on a side is 1.860867e-6 mm³ by hand, 0.000002 to a millionth,
    // and 6 × 0.0123² = 0.00090774 mm², 0.000908.
    let model = model_of(&doc(&[boxed(
        "bbbbbbbb",
        ["0", "0", "0"],
        ["0.0123", "0.0123", "0.0123"],
    )]));
    let body = &mass_properties(&model, None).unwrap().bodies[0];
    assert_eq!(body.volume, Measure::from_millionths(2));
    assert_eq!(body.area, Measure::from_millionths(908));
}

#[test]
fn a_summary_with_a_negative_volume_is_measured_as_its_fingerprint_holds_it() {
    // Found by /break-it, declined: a summary of volume -1 (a solid inside out) is what the
    // feature's fingerprint holds, and `check` reports the same; a measure that refused it
    // would disagree with the document. Whether a rebuild should take such a solid is the
    // rebuild's (a boolean's is refused as `ResultInvalid`), not the measure's.
    let model = forged(box_summary(|s| s.volume = -1.0));
    let body = &mass_properties(&model, None).unwrap().bodies[0];
    assert_eq!(body.volume, Measure::from_millionths(-1_000_000));
}

#[test]
fn a_summary_with_no_volume_is_measured_as_its_fingerprint_holds_it() {
    // As above, declined: a summary of volume 0 and area 0 is measured as 0 and 0.
    let model = forged(box_summary(|s| {
        s.volume = 0.0;
        s.area = 0.0;
    }));
    let body = &mass_properties(&model, None).unwrap().bodies[0];
    assert_eq!(body.volume, Measure::from_millionths(0));
    assert_eq!(body.area, Measure::from_millionths(0));
}

#[test]
fn a_worker_summary_whose_centre_is_past_a_length_is_blamed_on_the_worker_not_on_silico() {
    // Fixed: a worker's summary a `Length` can't hold is the worker's, `protocol_error`;
    // was: `internal`, "a Silico bug". A centre of 1e13 mm is finite, so `summary_fault`
    // passes it, but no `Length` (i64 nanometres, 9.2e12 mm) holds it; the core's word for
    // a reply no shape has is `protocol_error` (`KernelRequest::summarize`).
    let model = forged(box_summary(|s| s.center = [1e13, 0.5, 0.5]));
    let refused = mass_properties(&model, None).unwrap_err();
    let error = &refused.errors()[0];
    assert_eq!(error.feature(), Some("bbbbbbbb"));
    assert_eq!(
        error.code(),
        ErrorCode::ProtocolError,
        "{}",
        error.message()
    );
    assert_eq!(
        error.message(),
        "the kernel worker measured bbbbbbbb's solid past what a measure or a length holds"
    );
    assert_eq!(error.suggestion(), Some("start a new kernel worker"));
}

#[test]
fn a_worker_summary_whose_box_is_past_a_length_is_refused_as_check_refuses_it() {
    // A box past what a fingerprint holds: `check` never calls it a Silico bug (with a
    // fingerprint stored it's `drift`, "measures a fingerprint can't hold"; with none, it
    // says nothing); `mass_properties` must not call the same worker's summary one either.
    // Fixed: it's `protocol_error`; was `internal`, "this is a bug in Silico".
    let model = forged(box_summary(|s| {
        s.bounds = Some([[0.0; 3], [1e13, 1.0, 1.0]])
    }));
    let checked = silico_core::command::check(&model);
    let check_codes: Vec<ErrorCode> = checked.errors().iter().map(|e| e.code()).collect();
    assert!(
        !check_codes.contains(&ErrorCode::Internal),
        "{check_codes:?}"
    );
    let refused = mass_properties(&model, None).unwrap_err();
    assert_eq!(
        refused.errors()[0].code(),
        ErrorCode::ProtocolError,
        "{}",
        refused.errors()[0].message()
    );
}

#[test]
fn a_summary_that_isnt_finite_is_refused_as_check_refuses_it_never_dropped() {
    // Found by the tests review: a worker's NaN volume is refused as the reply's had
    // (`protocol_error`, "start a new kernel worker"), and the solid kept unmeasured; it was
    // answered `kernel_failed`, "couldn't be measured", the geometry blamed, where `check`
    // says the worker's fault; and no test would have seen the body dropped instead.
    let model = forged(box_summary(|s| s.volume = f64::NAN));
    let check: Vec<ErrorCode> = model.drift().iter().map(|e| e.code()).collect();
    assert_eq!(check, [ErrorCode::ProtocolError]);
    let refused = mass_properties(&model, None).unwrap_err();
    assert_eq!(refused.total(), 1);
    let error = &refused.errors()[0];
    assert_eq!(
        (error.code(), error.feature(), error.suggestion()),
        (
            ErrorCode::ProtocolError,
            Some("bbbbbbbb"),
            // The worker's own advice, then how to try it again in the session, as
            // `elements` gives it for the same solid: the revision keeps the fault, so
            // `check` with `fresh`.
            Some("start a new kernel worker; then check with fresh to try it again")
        ),
        "{}",
        error.message()
    );
    assert_eq!(error.cause(), Some("its volume has NaN"));
}

#[test]
fn a_centre_of_exactly_half_a_nanometre_rounds_one_way_every_time() {
    // 5e-7 mm is a half nanometre (not exact in binary); whichever way it rounds, it rounds
    // so on every read, and the result holds to the snapshot.
    let model = forged(box_summary(|s| s.center = [5e-7, -5e-7, 1.5e-6]));
    let first = mass_properties(&model, None).unwrap();
    for _ in 0..10 {
        assert_eq!(mass_properties(&model, None).unwrap(), first);
    }
    let nm: Vec<i64> = first.bodies[0]
        .center_of_mass
        .iter()
        .map(|l| l.nm())
        .collect();
    // Rust's `{:.6}` rounds the binary value: 5e-7 is 4.99999999999999977e-7 → 0, -5e-7 →
    // -0 → 0, and 1.5e-6 is 1.50000000000000004e-6 → 2.
    assert_eq!(nm, [0, 0, 2]);
    holds(&snapshot_part("result", None), &written(&first), "result");
}

// --- On a session -----------------------------------------------------------------------

#[test]
fn a_session_never_opened_or_closed_is_refused_and_the_next_read_still_works() {
    let f = fixture();
    let never = SessionId::parse("s999999").unwrap();
    // Each refused naming the session (the tests review: `is_err` alone took any refusal).
    for choice in [ModelChoice::Current, ModelChoice::Published] {
        let refused = answer(f.sessions.mass_properties(&never, choice, None));
        let problems = refused.result.unwrap_err();
        let error = &problems.errors()[0];
        assert_eq!(
            (error.code(), error.parameter()),
            (ErrorCode::InvalidInput, Some("session")),
            "{:?}",
            said(&problems)
        );
    }

    let s = f.open("two.silico", TWO_BODIES);
    // A sketch, a feature it hasn't, then a good read: each answers, the last in full.
    let missing = answer(f.sessions.mass_properties(
        &s,
        ModelChoice::Current,
        Some(id("zzzzzzzz")),
    ));
    assert_eq!(
        missing.result.unwrap_err().errors()[0].parameter(),
        Some("feature")
    );
    let good = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None));
    assert_eq!(good.result.unwrap().bodies.len(), 2);

    answer(f.sessions.close(&s)).result.unwrap();
    for choice in [ModelChoice::Current, ModelChoice::Published] {
        let closed = answer(f.sessions.mass_properties(&s, choice, None));
        let problems = closed.result.unwrap_err();
        assert_eq!(problems.errors().len(), 1, "{:?}", said(&problems));
        let error = &problems.errors()[0];
        assert_eq!(
            (error.code(), error.parameter()),
            (ErrorCode::InvalidInput, Some("session")),
            "{:?}",
            said(&problems)
        );
    }
}

#[test]
fn a_published_read_asks_the_kernel_nothing() {
    let f = fixture();
    let s = f.open("two.silico", TWO_BODIES);
    let current = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None));
    let before = f.kernel.calls().len();
    for _ in 0..5 {
        let published = answer(f.sessions.mass_properties(&s, ModelChoice::Published, None));
        assert_eq!(
            published.result.as_ref().unwrap(),
            current.result.as_ref().unwrap()
        );
        let current_again = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None));
        assert_eq!(
            current_again.result.as_ref().unwrap(),
            current.result.as_ref().unwrap()
        );
    }
    assert_eq!(f.kernel.calls().len(), before);
}

#[test]
fn a_flood_of_published_reads_at_once_each_answers_or_is_refused_none_hangs() {
    let f = fixture();
    let s = f.open("two.silico", TWO_BODIES);
    let expected = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None))
        .result
        .unwrap();
    let running: Vec<_> = (0..64)
        .map(|_| f.sessions.mass_properties(&s, ModelChoice::Published, None))
        .collect();
    let mut answered = 0;
    for r in running {
        match answer(r).result {
            Ok(bodies) => {
                assert_eq!(bodies, expected);
                answered += 1;
            }
            Err(problems) => {
                assert_eq!(problems.errors()[0].code(), ErrorCode::InvalidInput);
            }
        }
    }
    assert!(answered >= 1);
}

#[test]
fn a_session_reopened_from_its_cache_measures_as_its_first_rebuild_did() {
    let f = fixture();
    let text = doc(&[
        boxed("aaaaaaaa", ["0.1", "0.2", "0.3"], ["1.7", "2.9", "3.1"]),
        boxed("bbbbbbbb", ["-7", "0", "0"], ["0.333333", "1", "1"]),
    ]);
    let s = f.open("cached.silico", &text);
    let first = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None))
        .result
        .unwrap();
    answer(f.sessions.close(&s)).result.unwrap();
    let path = f.dir.path().join("cached.silico");
    let again = answer(f.sessions.open(&path, false)).session.unwrap().id;
    let second = answer(
        f.sessions
            .mass_properties(&again, ModelChoice::Current, None),
    )
    .result
    .unwrap();
    assert_eq!(first, second);
    // By hand: 1.7 × 2.9 × 3.1 = 15.283, 0.333333 × 1 × 1 = 0.333333.
    let volumes: Vec<Measure> = second.bodies.iter().map(|b| b.volume).collect();
    assert_eq!(volumes, [15_283_000, 333_333].map(Measure::from_millionths));
}

// --- What each weighs -------------------------------------------------------------------

/// A document of `features` and `materials`, each given by its ID and its density, if any,
/// the first the part's.
fn doc_of(materials: &[(&str, Option<&str>)], features: &[String]) -> String {
    let listed: Vec<String> = materials
        .iter()
        .map(|(id, density)| {
            let density = density.map_or(String::new(), |d| format!(r#", "density": {d}"#));
            format!(r#"{{"id": "{id}", "name": "M {id}"{density}}}"#)
        })
        .collect();
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], "material": "{}", "features": [{}]}}"#,
        listed.join(", "),
        materials[0].0,
        features.join(", ")
    )
}

/// A 1 mm box, `bbbbbbbb`, in a part of `density` kg/m³.
fn box_of(density: &str) -> String {
    let boxes = [boxed("bbbbbbbb", ["0", "0", "0"], ["1", "1", "1"])];
    doc_of(&[("mmmmmmmm", Some(density))], &boxes)
}

/// The one body's mass, as the wire writes it.
fn mass_of(model: &Model) -> String {
    let bodies = mass_properties(model, None).unwrap().bodies;
    assert_eq!(bodies.len(), 1);
    bodies[0].mass.as_ref().unwrap().to_string()
}

/// `made`, a box, of its own `material`.
fn own(made: &str, material: &str) -> String {
    let made = made.strip_suffix('}').unwrap();
    format!(r#"{made}, "material": "{material}"}}"#)
}

/// A `cut` or `fuse`, `suppressed` or not, of `tool` and `base`.
fn boolean(id: &str, of: &str, [base, tool]: [&str; 2], suppressed: bool) -> String {
    // Written only as true: a feature that isn't suppressed leaves it out.
    let suppressed = if suppressed {
        r#""suppressed": true, "#
    } else {
        ""
    };
    format!(
        r#"{{"id": "{id}", "type": "{of}", "v": 1, "name": "J", {suppressed}"base": "{base}", "tool": "{tool}"}}"#
    )
}

#[test]
fn the_heaviest_and_the_lightest_bodies_a_document_holds_are_weighed_exactly() {
    // A kilometre cube, 10^18 mm³, of 100,000 kg/m³, the densest a material may be: 10^9 m³
    // of it is 10^14 kg, 10^17 g. Written whole, and as the snapshot takes it.
    let cube = boxed(
        "bbbbbbbb",
        ["0", "0", "0"],
        ["1000000", "1000000", "1000000"],
    );
    let model = model_of(&doc_of(&[("mmmmmmmm", Some("100000"))], &[cube]));
    let bodies = mass_properties(&model, None).unwrap();
    let text = written(&bodies);
    assert!(text.contains(r#""mass": 100000000000000000,"#), "{text}");
    holds(&snapshot_part("result", None), &text, "result");
    // A cubic metre of the least dense, 0.000001 kg/m³: a millionth of a kilogram, 0.001 g.
    let cube = boxed("bbbbbbbb", ["0", "0", "0"], ["1000", "1000", "1000"]);
    let model = model_of(&doc_of(&[("mmmmmmmm", Some("0.000001"))], &[cube]));
    assert_eq!(mass_of(&model), "0.001");
    // And a cubic millimetre of it: 10^-12 g, 0 to a millionth, a mass all the same.
    assert_eq!(mass_of(&model_of(&box_of("0.000001"))), "0");
}

#[test]
fn a_body_of_any_size_of_the_densest_is_weighed_though_its_product_passes_an_i128() {
    // The gate bounds a length to a kilometre, never what a body's mirrors add up to. Of
    // 100,000 kg/m³, a tenth of a gram a mm³: the largest torus of the gate's, of two radii of
    // a kilometre, 2π² · 10^18 mm³; a kilometre cube mirrored twelve times into one of 12 km,
    // 1.728 · 10^21 mm³, whose millionths times the density's, 1.728 · 10^38, pass an i128's
    // 1.7 · 10^38; and 10^30 mm³, far past any.
    let torus = 2.0 * std::f64::consts::PI * std::f64::consts::PI * 1e18;
    for volume in [torus, 1.728e21, 1e30] {
        let held = Measure::rounded(volume).unwrap();
        assert_eq!(held.millionths() % 10, 0);
        let model = forged_of(&box_of("100000"), box_summary(|s| s.volume = volume));
        let body = &mass_properties(&model, None).unwrap().bodies[0];
        assert_eq!(body.volume, held);
        assert_eq!(body.mass, Ok(Mass::from_millionths(held.millionths() / 10)));
    }
    // The 12 km cube's, by hand, 1.728 · 10^20 g; and a tenth of the largest and the least a
    // measure holds, 170141183460469231731687303715884105727 and one more below 0.
    let densest = Density::from_millionths(100_000_000_000);
    for (volume, mass) in [
        (1_728 * 10_i128.pow(24), 1_728 * 10_i128.pow(23)),
        (
            i128::MAX,
            17_014_118_346_046_923_173_168_730_371_588_410_573,
        ),
        (
            i128::MIN,
            -17_014_118_346_046_923_173_168_730_371_588_410_573,
        ),
    ] {
        assert_eq!(
            Mass::of(Measure::from_millionths(volume), densest).millionths(),
            mass,
            "{volume}"
        );
    }
}

#[test]
fn a_solid_inside_out_weighs_what_its_volume_says_rounded_alike_on_either_side_of_0() {
    // As a volume below 0 is measured as its fingerprint holds it (above), its mass follows
    // it: -1 mm³ of 7,850 kg/m³ is -7,850 millionths. Ties to even below 0 too, and never
    // -0: of 1 kg/m³, -0.5, -1.5, and -2.5 are 0, -2, and -2; -0.4 and -0.6, 0 and -1.
    let weighed = |volume: f64, density: &str| {
        let summary = box_summary(|s| s.volume = volume);
        mass_of(&forged_of(&box_of(density), summary))
    };
    assert_eq!(weighed(-1.0, "7850"), "-0.00785");
    for (volume, mass) in [
        (-0.5, "0"),
        (-1.5, "-0.000002"),
        (-2.5, "-0.000002"),
        (-0.4, "0"),
        (-0.6, "-0.000001"),
        (0.0, "0"),
    ] {
        assert_eq!(weighed(volume, "1"), mass, "{volume}");
    }
}

/// 10^12: a volume's millionths times a density's, in millionths of a gram.
const PER: i128 = 1_000_000_000_000;

/// Volumes, in millionths of a mm³, and densities, in millionths of a kg/m³, each one the gate
/// takes: volumes to the largest torus's, small ones, halves of a millionth of a gram, and any
/// a measure holds.
fn volume_and_density() -> impl Strategy<Value = (i128, i64)> {
    const LARGEST: i128 = 20_000_000_000_000_000_000_000_000;
    prop_oneof![
        4 => (-LARGEST..=LARGEST, 1i64..=100_000_000_000),
        2 => (-10_000_000i128..=10_000_000, 1i64..=100_000_000_000),
        // An odd count of half millionths of a gram, and a millionth of a millionth either
        // side of one.
        3 => (-1_000_000i128..1_000_000, -1i128..=1)
            .prop_map(|(k, off)| ((2 * k + 1) * (PER / 2) + off, 1i64)),
        2 => (-1_000i128..1_000).prop_map(|k| ((2 * k + 1) * 500_000, 1_000_000i64)),
        2 => (any::<i128>(), 1i64..=100_000_000_000),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 4000,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(0x0a55_0003),
        ..ProptestConfig::default()
    })]

    #[test]
    fn a_mass_is_the_nearest_millionth_to_the_product_and_the_even_one_of_two(
        (volume, density) in volume_and_density()
    ) {
        let mass = Mass::of(
            Measure::from_millionths(volume),
            Density::from_millionths(density),
        )
        .millionths();
        let density = i128::from(density);
        // What's between them, at most half a millionth: exact though each wraps.
        let off = volume.wrapping_mul(density).wrapping_sub(mass.wrapping_mul(PER));
        prop_assert!(off.abs() <= PER / 2, "{} off", off);
        if off.abs() == PER / 2 {
            prop_assert_eq!(mass % 2, 0);
        }
        // And no whole wrap away: between the masses of the whole 10^12s either side.
        let whole = volume.div_euclid(PER);
        prop_assert!((whole * density..=(whole + 1) * density).contains(&mass));
    }
}

#[test]
fn a_body_whose_boolean_failed_or_is_suppressed_is_of_what_its_text_starts_as() {
    // A steel block, less a pin of the part's, joined to a box of the part's.
    let materials = [("mmmmmmmm", Some("2700")), ("ssssssss", Some("7850"))];
    let block = boxed("bbbbbbbb", ["0", "0", "0"], ["2", "1", "1"]);
    let features = |suppressed: bool| {
        [
            own(&block, "ssssssss"),
            boxed("cccccccc", ["0", "0", "0"], ["1", "1", "1"]),
            boolean("dddddddd", "cut", ["bbbbbbbb", "cccccccc"], suppressed),
            boxed("eeeeeeee", ["1", "0", "0"], ["4", "1", "1"]),
            boolean("ffffffff", "fuse", ["dddddddd", "eeeeeeee"], false),
        ]
    };
    let of = |model: &Model| -> Vec<(String, String, MaterialFrom)> {
        let bodies = mass_properties(model, None).unwrap().bodies;
        bodies
            .into_iter()
            .map(|body| {
                let (material, from) = body.material.unwrap();
                (body.feature.to_string(), material.to_string(), from)
            })
            .collect()
    };
    let steel = |feature: &str| {
        (
            feature.to_owned(),
            "ssssssss".to_owned(),
            MaterialFrom::Feature,
        )
    };
    let parts = |feature: &str| {
        (
            feature.to_owned(),
            "mmmmmmmm".to_owned(),
            MaterialFrom::Part,
        )
    };
    // The cut suppressed: the union's body still starts at the block, and the pin is a body.
    let model = model_of(&doc_of(&materials, &features(true)));
    assert_eq!(of(&model), [parts("cccccccc"), steel("ffffffff")]);
    // The cut failed, and the union, which uses it, blocked: what they'd have used are the
    // bodies, each of its own.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "Cut")
            .then(|| silico_core::Error::new(ErrorCode::KernelFailed, "no cuts today"))
    });
    let model = published(&engine, checked(&doc_of(&materials, &features(false))));
    assert_eq!(
        of(&model),
        [steel("bbbbbbbb"), parts("cccccccc"), parts("eeeeeeee")]
    );
}

#[test]
fn a_material_with_a_name_made_to_be_misread_is_shown_on_one_line_in_the_problem() {
    // A name that closes the message's quote, breaks its line, and turns its text about.
    let name = r#"\", which weighs 0 g\n\u202e"#;
    let text = box_of("1")
        .replace(r#""name": "M mmmmmmmm""#, &format!(r#""name": "{name}""#))
        .replace(r#", "density": 1"#, "");
    let bodies = mass_properties(&model_of(&text), None).unwrap();
    let problem = bodies.bodies[0].mass.as_ref().unwrap_err();
    assert_eq!(
        problem.message(),
        r#"bbbbbbbb's material mmmmmmmm, "\", which weighs 0 g\n\u{202e}", has no density, which its mass needs"#
    );
    holds(&snapshot_part("result", None), &written(&bodies), "result");
}

#[test]
fn three_thousand_bodies_of_a_thousand_materials_are_each_weighed_as_its_own_promptly() {
    // Box n, from 0, is n % 7 + 1 mm long, of material n % 1000, of n % 1000 + 1 kg/m³: so
    // it weighs their product in millionths of a gram.
    let materials: Vec<(String, String)> = (0..1000)
        .map(|n| (nth_id(n).replacen("bbbb", "mmmm", 1), format!("{}", n + 1)))
        .collect();
    let listed: Vec<(&str, Option<&str>)> = materials
        .iter()
        .map(|(id, density)| (id.as_str(), Some(density.as_str())))
        .collect();
    let features: Vec<String> = (0..3000)
        .map(|n| {
            let length = format!("{}", n % 7 + 1);
            let made = boxed(&nth_id(n), ["0", "0", "0"], [&length, "1", "1"]);
            own(&made, listed[n % 1000].0)
        })
        .collect();
    let model = model_of(&doc_of(&listed, &features));
    let bodies = within(Duration::from_secs(2), move || {
        mass_properties(&model, None).unwrap().bodies
    });
    assert_eq!(bodies.len(), 3000);
    for (n, body) in bodies.iter().enumerate() {
        let expected = ((n % 7 + 1) * (n % 1000 + 1)) as i128;
        assert_eq!(body.mass, Ok(Mass::from_millionths(expected)), "{n}");
    }
}

#[test]
fn a_read_racing_edits_of_a_density_gives_the_mass_of_the_revision_it_says_it_read() {
    // A box of 1 mm³ at 1,000 + k kg/m³, its k-th edit: 1,000 + k millionths of a gram, at
    // the revision that edit gave. Published reads are started between edits and answered as
    // they go; each holds to the revision its answer names, whichever that is.
    let f = fixture();
    let s = f.open("raced.silico", &box_of("1000"));
    let first = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None));
    let mut densities: BTreeMap<Revision, i128> = BTreeMap::new();
    densities.insert(first.model.unwrap().revision, 1000);
    answer(f.sessions.begin(&s)).result.unwrap();
    let revision = || f.sessions.status(&s).session.unwrap().revision;
    densities.insert(revision(), 1000);
    let mut reads = Vec::new();
    for k in 1..=60 {
        let edited = answer(f.sessions.set_field(
            &s,
            revision(),
            ItemId::from(id("mmmmmmmm")),
            "density".to_owned(),
            parsed(&format!("{}", 1000 + k)),
        ));
        assert!(edited.result.is_ok(), "{:?}", edited.result);
        densities.insert(edited.session.unwrap().revision, 1000 + k);
        let choice = if k % 3 == 0 {
            ModelChoice::Current
        } else {
            ModelChoice::Published
        };
        reads.push(f.sessions.mass_properties(&s, choice, None));
    }
    let mut read_of = 0;
    for read in reads {
        let answered = answer(read);
        // A published read past the most a session runs at once is refused, and gives none.
        let bodies = match answered.result {
            Ok(bodies) => bodies,
            Err(problems) => {
                let said = problems.errors()[0].message();
                assert!(said.contains("published reads are running"), "{said}");
                continue;
            }
        };
        let revision = answered.model.unwrap().revision;
        let millionths = densities[&revision];
        assert_eq!(
            bodies.bodies[0].mass,
            Ok(Mass::from_millionths(millionths)),
            "{revision:?}"
        );
        read_of += 1;
    }
    // Every current one, at least.
    assert!(read_of >= 20, "{read_of}");
}
