//! M4.5: `mass_properties` on a model and on a session (`silico_core::command::measure`;
//! docs/design/m4.1-command-api.md, section 7): which solids it reads, in what order, and
//! every reason one can't be read. On the fake kernel, whose measures aren't a solid's but
//! for a box alone; the values themselves are measured on a worker (silico-kernel's
//! tests/mass_properties.rs).
//!
//! And QM.3's (docs/design/quantities-and-materials.md, sections 3.3, 6, 8, and 9): what each
//! solid is made of, where that's set, and its mass or why it has none. Each mass is worked
//! by hand from the solid's volume in mm³ and the density in kg/m³, whose product is
//! millionths of a gram.

use super::example;
use super::listing::{TWO_BODIES, answer, codes, fixture, model_of};
use super::model;

use example::EXAMPLE;
use model::{checked, id, published};
use silico_core::command::measure::{MassProperties, mass_properties};
use silico_core::command::{FieldSet, ModelChoice, ModelRead, Response, Revision, SessionId};
use silico_core::document::json::read;
use silico_core::document::{Fingerprint, ItemId, MaterialFrom};
use silico_core::fake::FakeKernel;
use silico_core::kernel::Op;
use silico_core::recompute::{Model, Recompute};
use silico_core::{Error, ErrorCode};
use silico_protocol::{Reply, ShapeSummary};

/// The fingerprint the feature `feature`'s rebuild gives, as `fmt` writes it.
fn fingerprint(model: &Model, feature: &str) -> Fingerprint {
    model.fingerprint(&id(feature)).unwrap()
}

#[test]
fn every_body_is_measured_in_timeline_order_its_numbers_its_fingerprints() {
    let model = model_of(TWO_BODIES);
    let bodies = mass_properties(&model, None).unwrap().bodies;
    let features: Vec<&str> = bodies.iter().map(|b| b.feature.as_str()).collect();
    assert_eq!(features, ["aaaaaaaa", "bbbbbbbb"]);
    for body in &bodies {
        let held = fingerprint(&model, body.feature.as_str());
        assert_eq!((body.volume, body.area), (held.volume, held.area));
    }
    // One feature's own solid, a body or not: the example's box, which its cut consumed.
    let model = model_of(EXAMPLE);
    let every = mass_properties(&model, None).unwrap().bodies;
    assert_eq!(
        every.iter().map(|b| b.feature.as_str()).collect::<Vec<_>>(),
        ["m3tq8v0z"]
    );
    let block = mass_properties(&model, Some(&id("k7f2qx3m")))
        .unwrap()
        .bodies;
    assert_eq!(block.len(), 1);
    assert_eq!(block[0].feature, id("k7f2qx3m"));
    assert_eq!(block[0].volume, fingerprint(&model, "k7f2qx3m").volume);
}

const SKETCH_AND_BOX: &str = r#"{"silico": 1, "units": {"length": "mm", "resolution": "1nm"}, "naming": 5, "features": [{"id": "s0000001", "type": "sketch", "v": 1, "name": "Outline", "plane": "xy", "points": [], "lines": [], "circles": [], "arcs": [], "constraints": []}, {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}]}"#;

#[test]
fn a_solid_that_cant_be_read_is_refused_as_elements_refuses_it() {
    let model = model_of(SKETCH_AND_BOX);
    let sketch = mass_properties(&model, Some(&id("s0000001"))).unwrap_err();
    assert_eq!(
        codes(&sketch),
        [(ErrorCode::InvalidInput, Some("feature".to_owned()))]
    );
    assert_eq!(
        sketch.errors()[0].message(),
        "s0000001 is a sketch, which makes no solid"
    );
    let missing = mass_properties(&model, Some(&id("zzzzzzzz"))).unwrap_err();
    assert_eq!(
        missing.errors()[0].message(),
        "the document has no feature zzzzzzzz"
    );
    assert_eq!(missing.errors()[0].parameter(), Some("feature"));

    // A feature that failed: its failure; one that used it: blocked, naming it.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "MakeCylinder")
            .then(|| silico_core::Error::new(ErrorCode::InvalidInput, "no pins today"))
    });
    let model = published(&engine, checked(EXAMPLE));
    let failed = mass_properties(&model, Some(&id("a91cw0de"))).unwrap_err();
    assert_eq!(failed.errors()[0].message(), "no pins today");
    let blocked = mass_properties(&model, Some(&id("m3tq8v0z"))).unwrap_err();
    assert_eq!(
        blocked.errors()[0].message(),
        "m3tq8v0z didn't build, since it uses a91cw0de, which failed"
    );
    assert_eq!(blocked.errors()[0].parameter(), Some("feature"));
}

#[test]
fn a_feature_a_fault_stopped_or_blocked_is_refused_with_the_fault_as_elements_refuses_it() {
    // The worker crashes making the pin: the pin fails with the fault, and the cut that
    // uses it is blocked on it. Either's mass properties are refused with the fault itself,
    // naming the pin, which met it (the design's section 6), as the revision keeps it.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "MakeCylinder")
            .then(|| silico_core::Error::new(ErrorCode::WorkerCrashed, "crashed"))
    });
    let model = published(&engine, checked(EXAMPLE));
    let fault = (
        ErrorCode::WorkerCrashed,
        "crashed".to_owned(),
        Some("a91cw0de".to_owned()),
        // The design's words for a crash (section 6): reading the revision again won't
        // try it again, `check` with `fresh` will.
        Some(
            "check with fresh to try it again; if the same feature crashes the worker again, report it with the document"
                .to_owned(),
        ),
    );
    for feature in ["a91cw0de", "m3tq8v0z"] {
        let refused = mass_properties(&model, Some(&id(feature))).unwrap_err();
        assert_eq!(refused.total(), 1, "{feature}");
        let e = &refused.errors()[0];
        let said = (
            e.code(),
            e.message().to_owned(),
            e.feature().map(str::to_owned),
            e.suggestion().map(str::to_owned),
        );
        assert_eq!(said, fault, "{feature}");
        let entries = silico_core::command::elements::entries(&model, &id(feature)).unwrap_err();
        assert_eq!(entries.errors(), refused.errors(), "{feature}");
    }
}

#[test]
fn a_solid_whose_summary_the_kernel_refused_is_refused_with_its_refusal_and_each_is_said() {
    // Every summary refused for its values: each body's refusal, in timeline order, each
    // naming its feature and not the request's field, which was null.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "Summarize").then(|| {
            silico_core::Error::new(ErrorCode::InvalidResult, "the shape can't be measured")
        })
    });
    let model = published(&engine, checked(TWO_BODIES));
    let refused = mass_properties(&model, None).unwrap_err();
    let said: Vec<(Option<&str>, Option<&str>)> = refused
        .errors()
        .iter()
        .map(|e| (e.feature(), e.parameter()))
        .collect();
    assert_eq!(
        said,
        [(Some("aaaaaaaa"), None), (Some("bbbbbbbb"), None)],
        "{:?}",
        refused.errors()
    );
    assert_eq!(refused.total(), 2);
}

#[test]
fn a_solid_a_worker_failed_to_measure_is_refused_with_that_failure_as_check_says_it() {
    // Found by the robustness and architecture reviews: a worker that crashed, timed out,
    // or ran short measuring a solid (kept unmeasured, not as a refusal) was refused as
    // `kernel_failed`, "couldn't be measured", with no cause: the kernel refusing the
    // geometry, to an agent, where `check` says the worker's own failure.
    for code in [
        ErrorCode::WorkerCrashed,
        ErrorCode::WorkerTimeout,
        ErrorCode::ResourceExhausted,
    ] {
        let engine = Recompute::new(FakeKernel::new(2).unwrap());
        engine.kernel().refuse(move |op| {
            (op.name() == "Summarize").then(|| {
                silico_core::Error::new(code, "the worker failed")
                    .with_suggestion("check again: a new worker is started")
            })
        });
        let model = published(&engine, checked(TWO_BODIES));
        let check: Vec<ErrorCode> = model.drift().iter().map(|e| e.code()).collect();
        assert_eq!(check, [code, code]);
        let refused = mass_properties(&model, None).unwrap_err();
        let said: Vec<(ErrorCode, Option<&str>, Option<&str>)> = refused
            .errors()
            .iter()
            .map(|e| (e.code(), e.feature(), e.suggestion()))
            .collect();
        // The worker's own advice, then how to try it again in the session, as `elements`
        // gives it for the same solid: the revision keeps the fault, so `check` with
        // `fresh`.
        let advice =
            Some("check again: a new worker is started; then check with fresh to try it again");
        assert_eq!(
            said,
            [
                (code, Some("aaaaaaaa"), advice),
                (code, Some("bbbbbbbb"), advice)
            ],
            "{code:?}"
        );
    }
}

#[test]
fn each_solid_a_worker_failed_to_measure_gives_its_own_failure() {
    // Found by the tests review: a `Model::unmeasured` that gave every feature the first
    // one's failure passed every test, each body's failure being alike. One body's worker
    // crashed, the other's timed out: each is said as its own.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| match op {
        Op::Summarize { shape } => Some(
            if FakeKernel::describe(shape).is_some_and(|d| d.contains("5, 0, 0")) {
                silico_core::Error::new(ErrorCode::WorkerTimeout, "timed out")
            } else {
                silico_core::Error::new(ErrorCode::WorkerCrashed, "crashed")
            },
        ),
        _ => None,
    });
    let model = published(&engine, checked(TWO_BODIES));
    let refused = mass_properties(&model, None).unwrap_err();
    let codes: Vec<_> = refused
        .errors()
        .iter()
        .map(|e| (e.code(), e.feature()))
        .collect();
    assert_eq!(
        codes,
        [
            (ErrorCode::WorkerCrashed, Some("aaaaaaaa")),
            (ErrorCode::WorkerTimeout, Some("bbbbbbbb"))
        ]
    );
}

#[test]
fn entries_of_a_solid_a_worker_failed_to_measure_give_that_failure() {
    // Found by the tests review: `elements` reads a worker's failure to measure a solid
    // too, as `check` says it; with that read gone, it said `kernel_failed`, "couldn't be
    // described", and every test passed.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "Summarize")
            .then(|| silico_core::Error::new(ErrorCode::WorkerCrashed, "crashed"))
    });
    let model = published(&engine, checked(TWO_BODIES));
    let refused = silico_core::command::elements::entries(&model, &id("bbbbbbbb")).unwrap_err();
    let e = &refused.errors()[0];
    assert_eq!(
        (e.code(), e.feature(), e.parameter()),
        (ErrorCode::WorkerCrashed, Some("bbbbbbbb"), Some("feature"))
    );
}

#[test]
fn a_summary_refused_for_a_feature_the_request_named_names_its_feature_as_elements_does() {
    // Found by the quality and robustness reviews: the refusal named the feature but not
    // the request's `feature`, where `elements` names both for the same solid.
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().refuse(|op| {
        (op.name() == "Summarize").then(|| {
            silico_core::Error::new(ErrorCode::InvalidResult, "the shape can't be measured")
        })
    });
    let model = published(&engine, checked(TWO_BODIES));
    let refused = mass_properties(&model, Some(&id("bbbbbbbb"))).unwrap_err();
    let said: Vec<(ErrorCode, Option<&str>, Option<&str>)> = refused
        .errors()
        .iter()
        .map(|e| (e.code(), e.feature(), e.parameter()))
        .collect();
    assert_eq!(
        said,
        [(ErrorCode::InvalidResult, Some("bbbbbbbb"), Some("feature"))]
    );
    let listed = silico_core::command::elements::entries(&model, &id("bbbbbbbb")).unwrap_err();
    let listed: Vec<(ErrorCode, Option<&str>, Option<&str>)> = listed
        .errors()
        .iter()
        .map(|e| (e.code(), e.feature(), e.parameter()))
        .collect();
    assert_eq!(listed, said);
}

#[test]
fn on_a_session_it_says_which_model_it_read_and_a_published_read_waits_for_one() {
    let f = fixture();
    let s = f.open("two.silico", TWO_BODIES);
    let none = answer(f.sessions.mass_properties(&s, ModelChoice::Published, None));
    assert_eq!(
        none.result.unwrap_err().errors()[0].parameter(),
        Some("model")
    );
    let current = answer(f.sessions.mass_properties(&s, ModelChoice::Current, None));
    assert_eq!(
        current.model,
        Some(ModelRead {
            revision: Revision::OPENED,
            of: ModelChoice::Current,
            fault: None,
        })
    );
    assert_eq!(current.result.unwrap().bodies.len(), 2);
    let published = answer(f.sessions.mass_properties(
        &s,
        ModelChoice::Published,
        Some(id("bbbbbbbb")),
    ));
    assert_eq!(
        published.model,
        Some(ModelRead {
            revision: Revision::OPENED,
            of: ModelChoice::Published,
            fault: None,
        })
    );
    assert_eq!(published.result.unwrap().bodies[0].feature, id("bbbbbbbb"));
}

// What each is made of, and its mass.

const STEEL: &str = r#"{"id": "s355j216", "name": "S355J2", "density": 7850}"#;
const ALUMINIUM: &str = r#"{"id": "a6082t05", "name": "EN AW-6082-T6", "density": 2700}"#;
const TITANIUM: &str = r#"{"id": "t6a4v005", "name": "Ti-6Al-4V", "density": 4430}"#;
/// One of no density, its name to be quoted as a message quotes one.
const FOAM: &str = r#"{"id": "f0am0001", "name": "Foam \"Weiß\"", "yield_strength": 0.2}"#;

/// A document of `materials` and `features`, the part's material `part`.
fn made_of(materials: &[&str], part: Option<&str>, features: &[String]) -> String {
    let part = part.map_or(String::new(), |part| format!(r#""material": "{part}", "#));
    format!(
        r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "naming": 11, "materials": [{}], {part}"features": [{}]}}"#,
        materials.join(", "),
        features.join(", ")
    )
}

/// The box `id`, `length` × 10 × 10 mm from the origin, `held` at its end
/// (`, "material": "s355j216"`).
fn a_box(id: &str, length: &str, held: &str) -> String {
    a_box_at(id, 0, length, held)
}

/// As [`a_box`], from (`x`, 0, 0).
fn a_box_at(id: &str, x: u32, length: &str, held: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "box", "v": 1, "name": "Box", "position": [{x}, 0, 0], "length": {length}, "width": 10, "height": 10{held}}}"#
    )
}

/// The boolean `id`, a `of` (`cut`, `fuse`) of `tool` and `base`.
fn boolean(id: &str, of: &str, base: &str, tool: &str) -> String {
    format!(
        r#"{{"id": "{id}", "type": "{of}", "v": 1, "name": "Joined", "base": "{base}", "tool": "{tool}"}}"#
    )
}

/// What `body` is made of, by its ID, and where that's set.
fn made(body: &MassProperties) -> Option<(&str, MaterialFrom)> {
    let material = body.material.as_ref();
    material.map(|(material, from)| (material.as_str(), *from))
}

/// `body`'s mass, as the wire writes it: panics, saying why, if it has none.
fn grams(body: &MassProperties) -> String {
    body.mass.as_ref().unwrap().to_string()
}

/// The error a mass that can't be worked out gives: `start`, the feature its body starts at.
fn needs(start: &str, message: &str, parameter: &str, suggestion: &str) -> Error {
    Error::new(ErrorCode::InvalidInput, message)
        .with_feature(start)
        .with_parameter(parameter)
        .with_suggestion(suggestion)
}

#[test]
fn the_designs_two_boxes_weigh_as_it_says_each_of_its_own_material_byte_for_byte() {
    // The golden model, the design's section 3: a cover of 60 × 40 × 10, 24,000 mm³, of the
    // part's EN AW-6082-T6 at 2,700 kg/m³, 64,800,000 millionths of a gram; and a base of
    // 60 × 40 × 15, 36,000 mm³, of its own S355J2 at 7,850, 282,600,000.
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden/materials.silico");
    let model = model_of(&std::fs::read_to_string(golden).unwrap());
    let bodies = mass_properties(&model, None).unwrap();
    assert_eq!(
        bodies.bodies.iter().map(made).collect::<Vec<_>>(),
        [
            Some(("a6082t05", MaterialFrom::Part)),
            Some(("s355j216", MaterialFrom::Feature))
        ]
    );
    assert_eq!(
        example::written(&bodies),
        example::committed("commands/examples/mass_properties/every-body-weighed.json")
    );
}

#[test]
fn a_mass_is_rounded_once_to_a_millionth_of_a_gram_ties_to_even() {
    // 1 mm³ of 1 kg/m³ is a millionth of a gram, so a box of `length` × 10 × 10 weighs 100
    // times its length in them.
    let chaff = r#"{"id": "chaff001", "name": "Chaff", "density": 1}"#;
    for (length, grams_of) in [
        // 0.5, 1.5, 2.5, and 3.5 of them: ties, to 0, 2, 2, and 4.
        ("0.005", "0"),
        ("0.015", "0.000002"),
        ("0.025", "0.000002"),
        ("0.035", "0.000004"),
        // 0.4999, 0.5001, 1.4999, and 1.5001.
        ("0.004999", "0"),
        ("0.005001", "0.000001"),
        ("0.014999", "0.000001"),
        ("0.015001", "0.000002"),
        // A metre, and 0.9999 of a millionth: a gram's decimals are written as they are.
        ("1000", "0.1"),
        ("0.009999", "0.000001"),
    ] {
        let boxes = [a_box("b0000001", length, "")];
        let model = model_of(&made_of(&[chaff], Some("chaff001"), &boxes));
        let bodies = mass_properties(&model, None).unwrap().bodies;
        assert_eq!(grams(&bodies[0]), grams_of, "{length}");
    }
    // Of the volume as it's written, 1.5 mm³, a tie, to 2 millionths; never of the kernel's
    // own number, 1.4999996, which is nearer 1.
    let boxes = [a_box("b0000001", "10", "")];
    let model = measuring(1.499_999_6, &made_of(&[chaff], Some("chaff001"), &boxes));
    let body = &mass_properties(&model, None).unwrap().bodies[0];
    assert_eq!(body.volume.to_string(), "1.5");
    assert_eq!(grams(body), "0.000002");
}

/// `text`, a document of one box, rebuilt on a fake kernel that measures it at `volume` mm³.
fn measuring(volume: f64, text: &str) -> std::sync::Arc<Model> {
    let engine = Recompute::new(FakeKernel::new(2).unwrap());
    engine.kernel().answer_instead(move |op| match op {
        Op::Summarize { .. } => Some(Reply::Summary(ShapeSummary {
            volume,
            area: 6.0,
            center: [0.5, 0.5, 0.5],
            faces: 6,
            edges: 12,
            vertices: 8,
            bounds: Some([[0.0; 3], [1.0; 3]]),
            valid: true,
        })),
        _ => None,
    });
    published(&engine, checked(text))
}

#[test]
fn the_two_plates_lower_one_weighs_as_the_design_has_it_of_steel() {
    // Section 9's: 35,078.934827 mm³ of 7,850 kg/m³ is 275,369,638.39195 millionths.
    let boxes = [a_box("b0000001", "10", "")];
    let model = measuring(35_078.934_827, &made_of(&[STEEL], Some("s355j216"), &boxes));
    assert_eq!(
        grams(&mass_properties(&model, None).unwrap().bodies[0]),
        "275.369638"
    );
}

#[test]
fn a_solid_is_of_the_material_its_body_starts_with_or_else_the_parts_a_consumed_one_too() {
    // In a part of aluminium (2,700 kg/m³, so 2.7 g a cm³): a steel block, 10 × 10 × 10 mm,
    // 1 cm³ of 7.85 g; a pin of titanium, 4.43 g a cm³, half as long, 2.215 g; the block less
    // the pin, half of it left, 3.925 g; a block of the part's against its end, 2 cm³, 5.4 g;
    // the two joined, 2.5 cm³, all of it the steel its body starts with, 19.625 g; and a
    // block of the part's alone, 3 cm³, 8.1 g.
    let text = made_of(
        &[ALUMINIUM, STEEL, TITANIUM],
        Some("a6082t05"),
        &[
            a_box("b0000001", "10", r#", "material": "s355j216""#),
            a_box("b0000002", "5", r#", "material": "t6a4v005""#),
            boolean("c0000001", "cut", "b0000001", "b0000002"),
            a_box_at("b0000003", 10, "20", ""),
            boolean("f0000001", "fuse", "c0000001", "b0000003"),
            a_box("b0000004", "30", ""),
        ],
    );
    let model = model_of(&text);
    let steel = Some(("s355j216", MaterialFrom::Feature));
    let aluminium = Some(("a6082t05", MaterialFrom::Part));
    let titanium = Some(("t6a4v005", MaterialFrom::Feature));
    let bodies = mass_properties(&model, None).unwrap().bodies;
    let read: Vec<_> = bodies
        .iter()
        .map(|body| (body.feature.as_str(), made(body), grams(body)))
        .collect();
    assert_eq!(
        read,
        [
            ("f0000001", steel, "19.625".to_owned()),
            ("b0000004", aluminium, "8.1".to_owned())
        ]
    );
    // Each solid asked for by its feature, consumed or not: the pin's is its own.
    for (feature, of, weight) in [
        ("b0000001", steel, "7.85"),
        ("b0000002", titanium, "2.215"),
        ("c0000001", steel, "3.925"),
        ("b0000003", aluminium, "5.4"),
        ("f0000001", steel, "19.625"),
        ("b0000004", aluminium, "8.1"),
    ] {
        let bodies = mass_properties(&model, Some(&id(feature))).unwrap().bodies;
        assert_eq!(bodies.len(), 1, "{feature}");
        assert_eq!(made(&bodies[0]), of, "{feature}");
        assert_eq!(grams(&bodies[0]), weight, "{feature}");
    }
}

#[test]
fn a_bodys_own_material_is_its_own_where_the_parts_is_the_same_one() {
    // Set on the feature the body starts at, so an edit of the part's leaves it as it is:
    // what a client can't tell by comparing the two.
    let boxes = [
        a_box("b0000001", "10", r#", "material": "s355j216""#),
        a_box_at("b0000002", 20, "10", ""),
    ];
    let model = model_of(&made_of(&[STEEL], Some("s355j216"), &boxes));
    let bodies = mass_properties(&model, None).unwrap().bodies;
    assert_eq!(
        bodies.iter().map(made).collect::<Vec<_>>(),
        [
            Some(("s355j216", MaterialFrom::Feature)),
            Some(("s355j216", MaterialFrom::Part))
        ]
    );
}

#[test]
fn a_solid_of_no_material_has_its_measures_and_what_to_set_in_place_of_a_mass() {
    // Section 8: never a default. Named by where its body starts, where a material goes, and
    // not by the feature read; and how to add one, only where the document has none.
    let features = [
        a_box("b0000001", "10", ""),
        a_box("b0000002", "5", ""),
        boolean("c0000001", "cut", "b0000001", "b0000002"),
    ];
    let set = |first: &str, start: &str| {
        format!(
            "{first} with set_field: the part's (feature null, field material), or this body's own, where it starts (feature {start}, field material)"
        )
    };
    let add = "add one, with its density in kg/m³, to the document's materials with replace_text, then set it";
    let held = "set one of the document's materials";
    for (materials, first) in [(&[][..], add), (&[STEEL][..], held)] {
        let model = model_of(&made_of(materials, None, &features));
        // The block, 1,000 mm³; the pin, half of it; and the block less the pin, the rest.
        for (feature, start, volume) in [
            (None, "b0000001", "500"),
            (Some("c0000001"), "b0000001", "500"),
            (Some("b0000001"), "b0000001", "1000"),
            (Some("b0000002"), "b0000002", "500"),
        ] {
            let asked = feature.map(id);
            let bodies = mass_properties(&model, asked.as_ref()).unwrap().bodies;
            assert_eq!(bodies.len(), 1);
            assert_eq!(bodies[0].volume.to_string(), volume, "{feature:?}");
            assert_eq!(made(&bodies[0]), None);
            assert_eq!(
                bodies[0].mass,
                Err(needs(
                    start,
                    &format!("{start} has no material, which its mass needs"),
                    "material",
                    &set(first, start)
                )),
                "{feature:?}"
            );
        }
    }
}

#[test]
fn a_material_of_no_density_is_given_with_what_to_set_in_place_of_a_mass() {
    let problem = |start: &str| {
        needs(
            start,
            &format!(
                r#"{start}'s material f0am0001, "Foam \"Weiß\"", has no density, which its mass needs"#
            ),
            "materials.f0am0001.density",
            "set it with set_field (feature f0am0001, field density), in kg/m³, from the material's data sheet",
        )
    };
    // The part's, which has none; a body's own, beside one of steel; and a cut's, by its
    // base's start.
    let features = [
        a_box("b0000001", "10", ""),
        a_box("b0000002", "10", r#", "material": "s355j216""#),
        a_box("b0000003", "5", ""),
        boolean("c0000001", "cut", "b0000001", "b0000003"),
    ];
    let text = made_of(&[FOAM, STEEL], Some("f0am0001"), &features);
    let bodies = mass_properties(&model_of(&text), None).unwrap().bodies;
    let read: Vec<_> = bodies
        .iter()
        .map(|body| (body.feature.as_str(), made(body)))
        .collect();
    assert_eq!(
        read,
        [
            ("b0000002", Some(("s355j216", MaterialFrom::Feature))),
            ("c0000001", Some(("f0am0001", MaterialFrom::Part)))
        ]
    );
    assert_eq!(grams(&bodies[0]), "7.85");
    assert_eq!(bodies[1].mass, Err(problem("b0000001")));
    // Its own, of none, in a part of steel: the part's never stands in for it.
    let own = [a_box("b0000001", "10", r#", "material": "f0am0001""#)];
    let text = made_of(&[FOAM, STEEL], Some("s355j216"), &own);
    let bodies = mass_properties(&model_of(&text), None).unwrap().bodies;
    assert_eq!(made(&bodies[0]), Some(("f0am0001", MaterialFrom::Feature)));
    assert_eq!(bodies[0].mass, Err(problem("b0000001")));
    // Written with the material it has, beside the mass it hasn't.
    let written = example::written(&bodies[0]);
    for said in [
        r#""material": "f0am0001","#,
        r#""material_from": "feature","#,
        r#""mass": null,"#,
        r#""parameter": "materials.f0am0001.density","#,
    ] {
        assert!(written.contains(said), "{said}: {written}");
    }
}

#[test]
fn a_mass_is_of_its_models_own_materials_and_an_edit_of_one_is_weighed_with_no_kernel_call() {
    // A box of 1,000 mm³, of the part's steel: 7.85 g; at 8,000 kg/m³, 8; of aluminium, 2.7.
    // In a transaction, where an edit's rebuild waits for a read, so the newest model
    // published is of the revision before it: that model's masses, never the document's now.
    let f = fixture();
    let boxes = [a_box("b0000001", "10", "")];
    let text = made_of(&[ALUMINIUM, STEEL], Some("s355j216"), &boxes);
    let s = f.open("steel.silico", &text);
    let weighed = |choice: ModelChoice| {
        let read = answer(f.sessions.mass_properties(&s, choice, None));
        let body = read.result.unwrap().bodies.remove(0);
        let material = made(&body).unwrap().0.to_owned();
        (read.model.unwrap().revision, material, grams(&body))
    };
    let steel = |grams: &str| ("s355j216".to_owned(), grams.to_owned());
    let of = |(revision, material, grams)| (revision, (material, grams));
    assert_eq!(
        of(weighed(ModelChoice::Current)),
        (Revision::OPENED, steel("7.85"))
    );
    let calls = f.kernel.calls().len();
    answer(f.sessions.begin(&s)).result.unwrap();

    let before = now(&f, &s);
    let edited = set(&f, &s, Some("s355j216"), "density", "8000");
    let after = edited.session.unwrap().revision;
    assert!(after > before);
    let published = of(weighed(ModelChoice::Published));
    assert_eq!(published.1, steel("7.85"));
    assert!(published.0 < after);
    assert_eq!(of(weighed(ModelChoice::Current)), (after, steel("8")));
    // Published now, so both read it.
    assert_eq!(of(weighed(ModelChoice::Published)), (after, steel("8")));

    // The body's own, over the part's; and undone, the edit before.
    set(&f, &s, Some("b0000001"), "material", r#""a6082t05""#);
    let own = of(weighed(ModelChoice::Current));
    assert_eq!(own.1, ("a6082t05".to_owned(), "2.7".to_owned()));
    answer(f.sessions.undo(&s, now(&f, &s), None))
        .result
        .unwrap();
    assert_eq!(of(weighed(ModelChoice::Current)).1, steel("8"));
    assert_eq!(f.kernel.calls().len(), calls);

    // Saved, its model is the saved document's.
    answer(f.sessions.commit(&s)).result.unwrap();
    assert_eq!(of(weighed(ModelChoice::Published)).1, steel("8"));
    assert_eq!(of(weighed(ModelChoice::Current)), (now(&f, &s), steel("8")));
}

/// The session's revision now.
fn now(f: &super::listing::Fixture, s: &SessionId) -> Revision {
    f.sessions.status(s).session.unwrap().revision
}

/// `field` of what `of` is the ID of (the part's, for none) set to the JSON `to`.
#[track_caller]
fn set(
    f: &super::listing::Fixture,
    s: &SessionId,
    of: Option<&str>,
    field: &str,
    to: &str,
) -> Response<FieldSet> {
    let of = of.map(|of| ItemId::from(id(of)));
    let value = read(to.as_bytes()).unwrap();
    let edited = answer(
        f.sessions
            .set_field(s, now(f, s), of, field.to_owned(), value),
    );
    assert!(edited.result.is_ok(), "{:?}", edited.result);
    edited
}
