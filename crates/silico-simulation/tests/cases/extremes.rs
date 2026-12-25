//! Studies the file has none like, by the same road, each with its answer by hand: at the ends of
//! what one may be, and of two fixtures that meet.

use serde_json::{Value, json};
use silico_core::document::Length;
use silico_core::simulation::von_mises;
use silico_core::static_study::Outcome;
use silico_protocol::vec3::{norm, sub};

use crate::file::{self, Case, Shape, Step};
use crate::judged::within;
use crate::{OnBody, Road};

const STEEL: [f64; 2] = [210_000.0, 0.3];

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

/// What `body` comes to on elements of `size`, of `modulus` in megapascals. Run again it comes to
/// the same, to the bit.
fn run(
    body: Shape,
    size: f64,
    [modulus, ratio]: [f64; 2],
    fixtures: Value,
    loads: Value,
) -> Outcome {
    let case = json!({
        "name": "extreme", "row": "", "kind": "exact", "shape": "body", "note": "",
        "material": {"elastic_modulus": modulus, "poisson_ratio": ratio},
        "fixtures": fixtures, "loads": loads, "expected": [],
    });
    let case: Case = serde_json::from_value(case).unwrap();
    let mut road = Road::new([("body".to_string(), body)].into());
    let built = road.built("body");
    let on = OnBody {
        case: &case,
        name: "body",
        shape: &road.shapes["body"],
        built: &built,
        solver: &road.solver(),
    };
    let size = Length::rounded(size).unwrap();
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
        let outcome = run(
            bar(scale),
            5.0 * scale,
            [modulus, ratio],
            fixtures.clone(),
            loads,
        );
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
        let outcome = run(bar(1.0), 5.0, STEEL, fixtures, loads);
        let greatest = [&outcome.highest_stress, &outcome.greatest_movement];
        assert_eq!(greatest.map(|most| most.value), [0.0, 0.0]);
        let force = outcome.reactions.fixtures[0].force;
        assert!(within(norm(sub(force, pushes_back)), 1e-10), "{force:?}");
    }
}

/// Pushed evenly on rollers, with a ratio of 0, a body doesn't move at its base, nor any way but
/// down. So there a node's own force has next to no rounding, and still has some of the solver's
/// (section 7.4): against its own alone the worst miss is 2.1 times it here, and 15 times on a
/// cube of 91,125 nodes. Its neighbours' share or the loads' is enough here; silico-core's own
/// tests hold each to its value.
#[test]
fn a_base_that_doesnt_move_balances_as_the_rest_does() {
    let fixtures = json!([{"type": "roller", "faces": ["x0"]}, {"type": "roller", "faces": ["y0"]}, {"type": "roller", "faces": ["z0"]}]);
    let loads = json!([{"type": "pressure", "pressure": 1, "faces": ["z1"], "reversed": false}]);
    let outcome = run(bar(1.0), 2.15, [210_000.0, 0.0], fixtures, loads);
    let missed = outcome.solved.balance.missed;
    assert!(missed < 1.0, "{missed}");
    let base = outcome.reactions.fixtures[2].force;
    assert!(
        within(norm(sub(base, [0.0, 0.0, 1000.0])), 1e-9),
        "{base:?}"
    );
}

/// Two rollers 10⁻⁴ rad apart barely hold a bar along y: its end leans, so that its normal is
/// (1, −10⁻⁴, 0). That end alone can push back along y, so 1 N that way takes 10⁴ N along x, which
/// the other roller gives back. Each part of each push may be off by the share of itself that
/// rounding moves of the load's work, which the balance works out: some 3 in 10⁵ here, and 3 in 10¹³
/// where the bar is pulled along itself.
#[test]
fn two_rollers_nearly_parallel_hold_what_they_can() {
    let lean = 1e-4;
    let mut bar = bar(1.0);
    let far = 100.0 + 10.0 * lean;
    bar.pads[0].outline[2] = Step::To([far, 10.0]);
    let slant = libm::hypot(1.0, lean);
    let end = bar.faces.get_mut("x1").unwrap();
    end.normal = Some([1.0 / slant, -lean / slant, 0.0]);
    end.area *= slant;
    end.centre[0] += 5.0 * lean;
    let side = bar.faces.get_mut("y1").unwrap();
    side.area = far * 10.0;
    side.centre[0] = far / 2.0;
    // Of a trapezium whose sides are 100 and `far` long, 10 apart.
    let sides = 100.0 + far;
    for name in ["z0", "z1"] {
        let face = bar.faces.get_mut(name).unwrap();
        face.area = sides * 5.0;
        face.centre[0] = (100.0 * 100.0 + 100.0 * far + far * far) / (3.0 * sides);
        face.centre[1] = 10.0 * (100.0 + 2.0 * far) / (3.0 * sides);
    }
    bar.volume = sides * 50.0;
    bar.area = bar.faces.values().map(|face| face.area).sum();
    bar.automatic_size = libm::cbrt(bar.volume) / 10.0;
    let fixtures = json!([{"type": "roller", "faces": ["x0"]}, {"type": "roller", "faces": ["x1"]}, {"type": "roller", "faces": ["z0"]}]);
    let loads = json!([{"type": "force", "force": 1, "share": "each", "faces": ["y1"], "along": "y", "reversed": false}]);
    let outcome = run(bar, 5.0, [210_000.0, 0.0], fixtures, loads);
    let balance = outcome.solved.balance;
    let share = balance.rounding / balance.work;
    assert!(within(share, 1e-4), "{balance:?}");
    let by_hand = [[-1e4, 0.0, 0.0], [1e4, -1.0, 0.0], [0.0; 3]];
    for (pushed, by_hand) in outcome.reactions.fixtures.iter().zip(by_hand) {
        // Along x of the 10⁴ N there, and along y and z of the 1 N loaded.
        for (axis, of) in [1e4, 1.0, 1.0].into_iter().enumerate() {
            let off = (pushed.force[axis] - by_hand[axis]).abs() / of;
            assert!(within(off, share), "{:?}, not {by_hand:?}", pushed.force);
        }
    }
}

/// A block 60 × 40 × 30 fixed at its base by one fixture and at one end by another, and pushed by
/// 1,000 N along −x over its top. The faces meet along an edge, whose nodes are both's. Statics
/// has what the two push back with together: 1,000 N, and (0, 30, −20) N m about the origin. Half
/// of what's at those nodes left out, or all of it counted in both, would show there. How much each
/// has isn't statics', but it's the same whichever is named first.
#[test]
fn two_fixtures_that_meet_push_back_the_load_between_them() {
    let pushed = |faces: [&str; 2]| {
        let block = file::read().shapes.remove("block").unwrap();
        let fixtures =
            json!([{"type": "fixed", "faces": [faces[0]]}, {"type": "fixed", "faces": [faces[1]]}]);
        let loads = json!([{"type": "force", "force": 1000, "share": "each", "faces": ["z1"], "along": "x", "reversed": true}]);
        let pushed = run(block, 5.0, STEEL, fixtures, loads).reactions.fixtures;
        <[_; 2]>::try_from(pushed).unwrap()
    };
    let [end, base] = pushed(["x0", "z0"]);
    assert!(
        end.force[0] > 100.0 && base.force[0] > 100.0,
        "{end:?}, {base:?}"
    );
    let sum = |one: [f64; 3], other: [f64; 3]| std::array::from_fn(|axis| one[axis] + other[axis]);
    let force = sum(end.force, base.force);
    let off = norm(sub(force, [1000.0, 0.0, 0.0])) / 1000.0;
    assert!(within(off, 1e-10), "{force:?}");
    let origin = [0.0; 3];
    let moment = sum(end.moment(origin), base.moment(origin));
    let off = norm(sub(moment, [0.0, 30_000.0, -20_000.0])) / 30_000.0;
    assert!(within(off, 1e-10), "{moment:?}");
    let other_way = pushed(["z0", "x0"]);
    for (one, other) in [(&end, &other_way[1]), (&base, &other_way[0])] {
        assert!(
            within(norm(sub(one.force, other.force)), 1e-7),
            "{one:?}, {other:?}"
        );
    }
}
