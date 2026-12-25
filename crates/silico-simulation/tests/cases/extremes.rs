//! Studies at the ends of what one may be, by the same road, each with its answer by hand.

use serde_json::{Value, json};
use silico_core::document::Length;
use silico_core::simulation::von_mises;
use silico_core::static_study::Outcome;
use silico_protocol::vec3::{norm, sub};

use crate::file::{self, Case, Shape, Step};
use crate::judged::within;
use crate::{OnBody, Road};

/// The file's bar, 100 × 10 × 10 mm in a corner of the axes, every length `scale` times as long.
fn bar(scale: f64) -> Shape {
    let mut bar = file::read().shapes.remove("bar").unwrap();
    for pad in &mut bar.pads {
        pad.vector = pad.vector.map(|part| part * scale);
        for step in &mut pad.outline {
            if let Step::To(to) = step {
                *to = to.map(|part| part * scale);
            }
        }
    }
    for face in bar.faces.values_mut() {
        face.area *= scale * scale;
        face.centre = face.centre.map(|part| part * scale);
    }
    bar.area *= scale * scale;
    bar.volume *= scale * scale * scale;
    bar.automatic_size = libm::cbrt(bar.volume) / 10.0;
    bar
}

/// What the bar comes to on elements of half its thickness, of `modulus` in megapascals. Run
/// again it comes to the same, to the bit.
fn run(scale: f64, modulus: f64, ratio: f64, fixtures: Value, loads: Value) -> Outcome {
    let case = json!({
        "name": "extreme", "row": "", "kind": "exact", "shape": "bar", "note": "",
        "material": {"elastic_modulus": modulus, "poisson_ratio": ratio},
        "fixtures": fixtures, "loads": loads, "expected": [],
    });
    let case: Case = serde_json::from_value(case).unwrap();
    let mut road = Road::new([("bar".to_string(), bar(scale))].into());
    let built = road.built("bar");
    let on = OnBody {
        case: &case,
        name: "bar",
        shape: &road.shapes["bar"],
        built: &built,
        solver: &road.solver(),
    };
    let size = Length::rounded(5.0 * scale).unwrap();
    let run = || on.run(case.loads.as_deref().unwrap(), size).unwrap();
    let found = run();
    assert_eq!(run().outcome, found.outcome);
    road.bench.assert_nothing_left();
    found.outcome
}

/// Hooke's law has no size of its own. On a roller at its end and on two sides that meet, a bar
/// pulled by p has a stress of p all over, and its far corner moves by p ÷ E of its length, and
/// by ν of that across. It may be a tenth of a millimetre long, or the kilometre a document may
/// be; of a pascal's modulus, or stiffer than diamond; of a ratio near either end; and pulled by
/// a thousandth of a pascal, or a million megapascals.
#[test]
fn a_bar_of_any_size_and_stiffness_is_pulled_as_hooke_says() {
    let fixtures = json!([
        {"type": "roller", "faces": ["x0"]},
        {"type": "roller", "faces": ["y0"]},
        {"type": "roller", "faces": ["z0"]},
    ]);
    for (scale, modulus, ratio, pull) in [
        (1e-3, 210_000.0, 0.3, 1e-9),
        (1e4, 1e-3, -0.99, 1e6),
        (1.0, 1.2e6, 0.4999, 1.0),
        (1.0, 1e-6, 0.0, 1e-9),
    ] {
        let what = format!("{scale} times as long, of {modulus} MPa and {ratio}, by {pull} MPa");
        let loads = json!([
            {"type": "pressure", "pressure": pull, "faces": ["x1"], "reversed": true},
        ]);
        let outcome = run(scale, modulus, ratio, fixtures.clone(), loads);
        for node in &outcome.solved.stress {
            let off = (von_mises(&node.mean) - pull).abs() / pull;
            assert!(within(off, 1e-7), "{what}: {node:?}");
        }
        let long = pull / modulus * 100.0 * scale;
        let corner = [long, -ratio * long / 10.0, -ratio * long / 10.0];
        let last = outcome.greatest_movement;
        assert!(
            within((last.value - norm(corner)).abs() / long, 1e-7),
            "{what}: {last:?}"
        );
        let area = 100.0 * scale * scale;
        let pushed = outcome.reactions.fixtures[0].force;
        let off = norm(sub(pushed, [-pull * area, 0.0, 0.0])) / (pull * area);
        assert!(within(off, 1e-9), "{what}: {pushed:?}");
    }
}

/// Every node a load acts on is held, or every force on one meets its opposite: the solver is
/// given no force at all. Nothing moves, and the fixture gives back what it's given: 3 MPa on
/// 100 mm², or nothing.
#[test]
fn a_load_that_nothing_free_feels_moves_nothing() {
    let pushed = |faces: &str, reversed: bool| json!({"type": "pressure", "pressure": 3, "faces": [faces], "reversed": reversed});
    for (loads, pushes_back) in [
        (json!([pushed("x0", false)]), [-300.0, 0.0, 0.0]),
        (json!([pushed("y1", false), pushed("y1", true)]), [0.0; 3]),
    ] {
        let fixtures = json!([{"type": "fixed", "faces": ["x0"]}]);
        let outcome = run(1.0, 210_000.0, 0.3, fixtures, loads);
        let greatest = [&outcome.highest_stress, &outcome.greatest_movement];
        assert_eq!(greatest.map(|most| most.value), [0.0, 0.0]);
        let force = outcome.reactions.fixtures[0].force;
        assert!(within(norm(sub(force, pushes_back)), 1e-10), "{force:?}");
    }
}
