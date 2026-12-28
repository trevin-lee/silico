//! The parametric cases' oracle (M7.7; docs/design/m7.0-parameters.md, section 10;
//! docs/ports/expressions.md, section 8): the documents of `parametric::MODELS` in
//! tests/oracle (protected), whose parameters, feature fields, and sketch dimensions are
//! expressions, rebuilt by Silico and built by FreeCAD 1.1.3's PartDesign, driven by FreeCAD's
//! own expression engine over a VarSet. Each case's solids are compared with each other and
//! with the values worked by hand in its note, and every parameter and driven field with what
//! FreeCAD's holds. That each field the harness can drive is driven, and drives FreeCAD's
//! build, and that the harness sees one driven otherwise.
//! Needs the FreeCAD oracle (`pixi install -e oracle`) and the workers built
//! (`cargo nextest run --workspace` builds them).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/cases.rs"]
mod shared;

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;
use std::path::Path;

use shared::{case, report};
use silico_oracle::features;
use silico_oracle::parametric::{self, Bound, Job, MODELS, Model, Outcome, compare};

const CASES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/oracle");

fn models() -> Vec<Model> {
    parametric::load(Path::new(CASES)).unwrap()
}

fn model(file: &str) -> Model {
    models().into_iter().find(|m| m.file == file).unwrap()
}

/// `model`'s jobs, each case described by Silico's rebuild.
fn jobs(model: &Model) -> Vec<Job> {
    let rebuilt = features::rebuilt(&model.cases).unwrap();
    parametric::jobs(model, &rebuilt)
        .unwrap()
        .into_iter()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn the_parametric_documents_hold_every_case_with_the_volume_worked_by_hand() {
    let found = models();
    assert_eq!(found.iter().map(|m| m.file).collect::<Vec<_>>(), MODELS);
    // Each volume from its formula, not its note's digits.
    let (t59, k) = (libm::tan(59.0 * PI / 180.0), libm::sqrt(1.01));
    let cube = |x: f64| x * x * x;
    let hole = PI * (4.04 * 4.04 * 2.0 + 2.54 * 2.54 * 4.0 + cube(2.54) / (3.0 * t59));
    let sink = PI * (2.5 / 3.0 * (25.0 + 12.5 + 6.25) + 6.25 * 3.5);
    let cavity = (cube(19.6 - 4.0 * k) - cube(17.6 - 4.0 * k)) / 0.6;
    let want = [
        ("driven_plate", 19200.0),
        ("driven_pocket", 18600.0),
        ("driven_pocket_grid", 16800.0),
        ("driven_counterbore", 16800.0 - hole),
        ("driven_hole_row", 16800.0 - 3.0 * hole),
        ("driven_draft_seed", 4800.0),
        ("driven_draft", (8000.0 - cube(17.6)) / 0.6),
        ("driven_shell", (8000.0 - cube(17.6)) / 0.6 - cavity),
        ("driven_two_sides", 2880.0),
        ("driven_fillet", 2880.0 - 12.0 * (9.0 - 9.0 * PI / 4.0)),
        ("driven_plane_boss", 4120.0),
        ("driven_wedge", 1800.0),
        ("driven_ring", 1125.0 * PI),
        ("driven_notch", 1037.5 * PI),
        ("driven_disc", 5400.0 * PI),
        ("driven_countersink", 5400.0 * PI - sink),
        ("driven_bolts_spaced", 5400.0 * PI - 3.0 * sink),
        ("driven_bolts_extent", 5400.0 * PI - 4.0 * sink),
        ("driven_spring", 80.0 * PI * PI),
        ("driven_turns", 50.0 * PI * PI),
    ];
    let cases = found.iter().flat_map(|m| &m.cases.cases);
    let held: Vec<(&str, f64)> = cases
        .map(|c| (c.name.as_str(), c.expected.volume))
        .collect();
    assert_eq!(held.len(), want.len());
    for ((name, got), (wanted, want)) in held.into_iter().zip(want) {
        assert_eq!(name, wanted);
        assert!(
            (got - want).abs() < 1e-10 * want,
            "{name}: {got} for {want}"
        );
    }
}

#[test]
fn every_parametric_case_matches_freecad_driven_by_its_own_expressions_by_the_oracle() {
    let mut wrong = Vec::new();
    for model in models() {
        let differ = parametric::run(&model).unwrap();
        wrong.extend(differ.iter().map(|d| format!("{}: {d}", model.file)));
    }
    assert!(wrong.is_empty(), "{}", report(&wrong));
}

#[test]
fn freecad_builds_every_parametric_case_to_its_values_by_hand_by_the_oracle() {
    // FreeCAD's solid with the case's note, Silico's build nowhere in it but where the faces
    // and edges it names are.
    let mut wrong = Vec::new();
    for model in models() {
        let theirs = parametric::freecad(&jobs(&model)).unwrap();
        assert_eq!(theirs.len(), model.cases.cases.len());
        for (case, outcome) in model.cases.cases.iter().zip(theirs) {
            let how = match outcome {
                Outcome::Parametric { measured, .. } => {
                    features::against_expected(case, &silico_oracle::Outcome::Built(measured))
                }
                other => vec![format!("{other:?}")],
            };
            if !how.is_empty() {
                wrong.push(format!("{}: {}", case.name, how.join("; ")));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", report(&wrong));
}

#[test]
fn the_documents_drive_every_kind_of_field_the_harness_can() {
    // Each of FreeCAD's properties the harness binds, by the feature that has it, and each
    // kind of sketch dimension; a pattern's second direction's `Length2` is its `Length`'s
    // code with another suffix, and is in the unit tests.
    let mut driven: BTreeSet<String> = BTreeSet::new();
    let mut dimensions: BTreeSet<String> = BTreeSet::new();
    for model in models() {
        let document = model.cases.document.document();
        for feature in &document.features {
            let kind = feature.operation.type_name();
            for path in feature.expressions.keys() {
                if kind != "sketch" {
                    driven.insert(format!("{kind} {path}"));
                }
            }
        }
        let text = std::fs::read_to_string(Path::new(CASES).join(model.file)).unwrap();
        for line in text.lines().filter(|l| l.contains("\"value\": \"=")) {
            if let Some((_, rest)) = line.split_once("\"type\": \"") {
                dimensions.insert(rest.split('"').next().unwrap().to_owned());
            }
        }
    }
    let list = |found: &BTreeSet<String>| found.iter().cloned().collect::<Vec<_>>();
    assert_eq!(
        list(&driven),
        [
            "draft angle",
            "fillet radius",
            "groove extent.angle",
            "helix extent.height",
            "helix extent.pitch",
            "helix extent.turns",
            "hole diameter",
            "hole extent.depth",
            "hole extent.drill_point.angle",
            "hole head.angle",
            "hole head.depth",
            "hole head.diameter",
            "linear_pattern directions.0.count",
            "linear_pattern directions.0.distribution.length",
            "linear_pattern directions.1.count",
            "linear_pattern directions.1.distribution.length",
            "pad extent.length",
            "pad extent.length2",
            "plane method.at",
            "pocket extent.length",
            "polar_pattern count",
            "polar_pattern distribution.angle",
            "revolve extent.angle",
            "shell thickness",
        ]
    );
    assert_eq!(
        list(&dimensions),
        [
            "angle",
            "diameter",
            "distance",
            "distance_x",
            "distance_y",
            "length",
            "point_line_distance",
            "radius",
        ]
    );
}

#[test]
fn freecad_is_sent_its_own_words_for_a_document() {
    // The plate's first pad and the grid's pattern, written out by hand from the design's
    // section 2.3 (a bare literal takes the length's unit), expressions.md section 1.6 (`; `
    // between arguments), and FreeCAD's property names.
    let sent = jobs(&model("expressions.silico"));
    let grid = sent
        .iter()
        .find(|j| j.name() == "driven_pocket_grid")
        .unwrap();
    let words: BTreeMap<&str, (&str, Option<f64>, Option<&str>)> = grid
        .parametric
        .parameters
        .iter()
        .map(|p| {
            let held = (p.kind.as_str(), p.value, p.expression.as_deref());
            (p.name.as_str(), held)
        })
        .collect();
    assert_eq!(
        words,
        BTreeMap::from([
            ("p_depth", ("length", None, Some("p_width * 2 / 3"))),
            ("p_width", ("length", Some(60.0), None)),
            ("p_thickness", ("length", Some(8.0), None)),
            ("p_margin", ("length", None, Some("p_width / 2 - 20 mm"))),
            ("p_columns", ("number", Some(3.0), None)),
            (
                "p_pitch",
                (
                    "length",
                    None,
                    Some("(p_width - 2 * p_margin) / (p_columns - 1)")
                )
            ),
            ("p_bore", ("length", None, Some("0.2 in"))),
            ("p_point", ("angle", None, Some("180 deg - 62 deg"))),
        ])
    );
    let bound: Vec<(&str, &str, &str)> = grid
        .parametric
        .features
        .iter()
        .flat_map(|f| &f.expressions)
        .map(|b| (b.path.as_str(), b.property.as_str(), b.text.as_str()))
        .collect();
    assert_eq!(
        bound,
        [
            ("extent.length", "Length", "Parameters.p_thickness"),
            (
                "extent.length",
                "Length",
                "Parameters.p_thickness / 4 + 1 mm"
            ),
            (
                "directions.0.count",
                "Occurrences",
                "Parameters.p_columns - 1"
            ),
            (
                "directions.0.distribution.length",
                "Length",
                "Parameters.p_pitch + Parameters.p_margin / 2"
            ),
            (
                "directions.1.count",
                "Occurrences2",
                "floor(Parameters.p_columns / 2) + 1"
            ),
            (
                "directions.1.distribution.length",
                "Offset2",
                "Parameters.p_depth / 2"
            ),
        ]
    );
    // The plate's profile: its eight constraints, the two lengths driven.
    let plate = serde_json::to_value(&grid.parametric.features[0]).unwrap();
    assert_eq!(plate["kind"], "sketch");
    assert_eq!(plate["expressions"], serde_json::json!([]));
    let constraints = plate["constraints"].as_array().unwrap();
    assert_eq!(
        constraints[6],
        serde_json::json!({"kind": "Distance", "ints": [0], "value": 60.0, "driving": true,
            "name": "c_k0000007",
            "bound": {"path": "constraints.k0000007.value",
                "property": "Constraints.c_k0000007", "text": "Parameters.p_width"}})
    );
    let driven = constraints.iter().filter(|c| !c["bound"].is_null());
    assert_eq!(driven.count(), 2);
}

/// Every expression of `job`, with its feature's ID: its fields', then its sketch's
/// dimensions'.
fn bound(job: &mut Job) -> impl Iterator<Item = (&str, &mut Bound)> {
    job.parametric.features.iter_mut().flat_map(|f| {
        let id = f.feature.id();
        let constraints = f.constraints.iter_mut().flat_map(|c| &mut c.bound);
        let bound = f.expressions.iter_mut().chain(constraints);
        bound.map(move |b| (id, b))
    })
}

/// `job` with the first expression whose field is `path` made `text`.
fn redriven(job: &Job, path: &str, text: &str) -> Job {
    let mut job = job.clone();
    let (_, found) = bound(&mut job).find(|(_, b)| b.path == path).unwrap();
    found.text = text.to_owned();
    job
}

#[test]
fn every_field_and_dimension_drives_freecads_build_by_the_oracle() {
    // Each expression of each document made another, alone, in the first case that has it: a
    // count one less, anything else nine tenths. FreeCAD's engine has to bring the property
    // it's bound to there, and the solid with it, so a property bound that isn't the field's,
    // or a feature's branch that binds none, is seen, whatever number was sent beside it.
    // The notch's rectangle is 10 by 5 with 5 by 2 of it in the ring, so nine tenths of a
    // side cuts the same: three tenths of it doesn't reach past the ring.
    let notch = [
        "s0000002 constraints.k0000007.value",
        "s0000002 constraints.k0000008.value",
    ];
    let mut wrong = Vec::new();
    for model in models() {
        let rebuilt = features::rebuilt(&model.cases).unwrap();
        let ours = features::silico(&model.cases, &rebuilt).unwrap();
        let (mut seen, mut changed) = (BTreeSet::new(), Vec::new());
        for (place, job) in jobs(&model).iter().enumerate() {
            for n in 0..bound(&mut job.clone()).count() {
                let mut other = job.clone();
                let (id, driven) = bound(&mut other).nth(n).unwrap();
                let field = format!("{id} {}", driven.path);
                if !seen.insert(field.clone()) {
                    continue;
                }
                let inside = job.name() == "driven_notch" && notch.contains(&field.as_str());
                driven.text = if driven.path.ends_with("count") {
                    format!("{} - 1", driven.text)
                } else {
                    format!("({}) * {}", driven.text, if inside { 0.3 } else { 0.9 })
                };
                changed.push((place, field, other));
            }
        }
        let sent: Vec<Job> = changed.iter().map(|(_, _, job)| job.clone()).collect();
        let theirs = parametric::freecad(&sent).unwrap();
        assert_eq!(theirs.len(), changed.len());
        for ((place, field, _), theirs) in changed.iter().zip(&theirs) {
            let case = &model.cases.cases[*place];
            let differs = compare(&model, case, &ours[*place].outcome(), theirs).unwrap();
            let how = differs.map(|d| d.how).unwrap_or_default();
            let holds = |h: &String| h.contains(" in Silico, and FreeCAD's holds ");
            let field_moved = how
                .first()
                .is_some_and(|h| h.starts_with(&format!("{field} is ")));
            if !field_moved || how.iter().all(holds) {
                wrong.push(format!("{}, {field}: {how:?}", case.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", report(&wrong));
}

#[test]
fn the_harness_sees_a_freecad_build_driven_otherwise_by_the_oracle() {
    // FreeCAD given another expression than the document's, in each place one goes: a field,
    // a count, a sketch's dimension, and a parameter. Its engine drives its build, so the
    // field it holds and the solid are both another, though the numbers the harness sent
    // beside the expressions are Silico's.
    let model = model("expressions.silico");
    let rebuilt = features::rebuilt(&model.cases).unwrap();
    let ours = features::silico(&model.cases, &rebuilt).unwrap();
    let jobs = jobs(&model);
    let at = |name: &str| jobs.iter().position(|j| j.name() == name).unwrap();
    let (plate, grid) = (at("driven_plate"), at("driven_pocket_grid"));
    let mut wider = jobs[plate].clone();
    wider.parametric.parameters[1].value = Some(61.0);
    let width = "constraints.k0000007.value";
    let wrong = [
        (
            plate,
            redriven(&jobs[plate], "extent.length", "9 mm"),
            "p0000001 extent.length is 8.0 mm",
        ),
        (
            plate,
            redriven(&jobs[plate], width, "59 mm"),
            "s0000001 constraints.k0000007.value is 60.0 mm",
        ),
        (plate, wider, "the parameter width is 60.0 mm"),
        (
            grid,
            redriven(&jobs[grid], "directions.1.count", "1"),
            "t0000001 directions.1.count is 2.0",
        ),
    ];
    let sent: Vec<Job> = wrong.iter().map(|(_, job, _)| job.clone()).collect();
    let theirs = parametric::freecad(&sent).unwrap();
    for ((place, _, want), theirs) in wrong.iter().zip(&theirs) {
        let case = &model.cases.cases[*place];
        let differs = compare(&model, case, &ours[*place].outcome(), theirs)
            .unwrap()
            .unwrap();
        for seen in [want, "volume: "] {
            assert!(
                differs.how.iter().any(|h| h.starts_with(seen)),
                "{seen}: {differs}"
            );
        }
    }
    // A property FreeCAD's engine has no expression of its own on is refused (two bound to
    // one property here), and one left out is seen by its field, whatever the solid.
    let mut doubled = jobs[plate].clone();
    let last = doubled.parametric.features.last_mut().unwrap();
    last.expressions.push(last.expressions[0].clone());
    let theirs = parametric::freecad(&[doubled]).unwrap();
    let said = "FreeCAD's expressions are on ['Length'], not on ['Length', 'Length']";
    assert!(
        matches!(&theirs[0], Outcome::Failed(why) if why.contains(said)),
        "{theirs:?}"
    );
    let mut undriven = jobs[plate].clone();
    for feature in &mut undriven.parametric.features {
        feature.expressions.clear();
    }
    let theirs = parametric::freecad(&[undriven]).unwrap();
    let said = compare(
        &model,
        &model.cases.cases[plate],
        &ours[plate].outcome(),
        &theirs[0],
    )
    .unwrap_err();
    assert!(said.contains("the document's expressions are at"), "{said}");
}

#[test]
fn what_freecad_cant_build_or_solve_is_never_agreement_by_the_oracle() {
    // A field's expression FreeCAD can't evaluate, and a sketch it can't solve or that's left
    // free: each says why, and is a difference.
    let model = model("expressions.silico");
    let jobs = jobs(&model);
    let plate = jobs.iter().find(|j| j.name() == "driven_plate").unwrap();
    let mut free = plate.clone();
    free.parametric.features[0].constraints.remove(0);
    let wrong = [
        redriven(plate, "extent.length", "nothing"),
        redriven(plate, "constraints.k0000007.value", "-60 mm"),
        free,
    ];
    let case = case(&model.cases.cases, "driven_plate");
    let ours = features::silico(&model.cases, &features::rebuilt(&model.cases).unwrap()).unwrap();
    for (job, theirs) in wrong.iter().zip(parametric::freecad(&wrong).unwrap()) {
        assert!(matches!(theirs, Outcome::Failed(_)), "{job:?}: {theirs:?}");
        let differs = compare(&model, &case, &ours[0].outcome(), &theirs).unwrap();
        assert!(differs.is_some(), "{theirs:?}");
    }
    let lost = Outcome::Lost("crashed".to_owned());
    assert!(
        compare(&model, &case, &ours[0].outcome(), &lost)
            .unwrap()
            .is_some()
    );
}

/// The plate's document with `from` made `to`, once, in a directory of its own.
fn changed(from: &str, to: &str) -> Result<Vec<Model>, String> {
    let text = std::fs::read_to_string(Path::new(CASES).join("expressions.silico")).unwrap();
    assert!(text.contains(from), "{from}");
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("expressions.silico"),
        text.replacen(from, to, 1),
    )
    .unwrap();
    parametric::load(temp.path())
}

#[test]
fn a_dimension_that_comes_to_0_is_moved_first_too_by_the_oracle() {
    // The plate's corner held on the y axis by a distance along x of 0, an expression:
    // FreeCAD's constraint is sent another number first, and its engine brings it back.
    let on = r#""type": "on", "point": "p0000001", "curve": "y_axis"}"#;
    let across = r#""type": "distance_x", "a": "origin", "b": "p0000001", "value": "=width / 2 - 30", "driving": true}"#;
    let found = changed(on, across).unwrap();
    let plate = &jobs(&found[0])[0];
    assert_eq!(plate.name(), "driven_plate");
    let sent = &plate.parametric.features[0].constraints[5];
    assert_eq!((sent.value, sent.bound.is_some()), (Some(0.0), true));
    let differ = parametric::run(&found[0]).unwrap();
    assert!(differ.is_empty(), "{}", differ[0]);
}

#[test]
fn a_document_the_harness_cant_give_freecad_is_refused_saying_which_field() {
    // Its other documents aren't there, and aren't asked for.
    let found = changed("Read before", "Read before").unwrap();
    assert_eq!(found.len(), 1);
    // A whole number FreeCAD casts to a 32-bit integer has no words of its own.
    let said = changed("\"=width * 2 / 3\"", "\"=width * 3000000000 / 4500000000\"").unwrap_err();
    assert!(
        said.contains("expressions.silico") && said.contains("depth") && said.contains("32-bit"),
        "{said}"
    );
    // The gate's refusal, as any oracle document's.
    let said = changed("\"=0.2 in\"", "\"=0.2 yd\"").unwrap_err();
    assert!(said.contains("yd"), "{said}");
    // A case has to say what it measures.
    let said = changed("Expected: volume 19200", "Volume 19200").unwrap_err();
    assert!(said.contains("driven_plate"), "{said}");
}

#[test]
fn a_fillet_refers_to_each_edge_it_rounds_so_each_is_described_before_freecad_builds_it() {
    // The edge as the document names it: described in Silico's rebuild before FreeCAD is
    // asked, which finds it by that description alone.
    let edge = "p0000002.pad.Edge(G s0000002.sketch.Vertex.p0000003)";
    let tapered = model("expressions-tapered.silico");
    let fillet = case(&tapered.cases.cases, "driven_fillet");
    let references = fillet.model.last().unwrap().references();
    assert!(
        matches!(&references[..], [features::Reference::Element { name, .. }] if name == edge),
        "{references:?}"
    );
    // Undescribed, FreeCAD isn't asked, and the edge is named.
    let refused = features::freecad(std::slice::from_ref(&fillet)).unwrap_err();
    assert!(refused.contains(edge), "{refused}");
}
