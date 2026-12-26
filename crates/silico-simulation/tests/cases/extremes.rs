//! Studies the file has none like, by the same road, each with its answer by hand: at the ends of
//! what one may be, and of two fixtures that meet.

use serde_json::{Value, json};
use silico_core::Error;
use silico_core::document::{Length, Proportion};
use silico_core::simulation::{Elastic, Fault, Held, Load, Loaded, Skin, Solved, Sound, von_mises};
use silico_core::simulation_worker::{Solver, SolverOutput, Solving, StopSolve};
use silico_core::static_study::{Outcome, Stopped};
use silico_protocol::Blob;
use silico_protocol::vec3::{cross, dot, norm, sub};

use crate::bench::{Bench, ccx};
use crate::drawn::hung_by_a_wire;
use crate::file::{self, Case, Face, Pad, Shape, Step};
use crate::judged::within;
use crate::{OnBody, Road, UNDESCRIBED, solved};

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

/// Plates side by side, each from its near corner to its far one and all `deep`, that make one
/// body. Each keeps its own faces, named by its place among them: `2y0` is on the second's near
/// side. Where two meet, one's whole side is on the others'.
fn plates(each: &[[[f64; 2]; 2]], deep: f64) -> Shape {
    let mut body = Shape {
        pads: Vec::new(),
        volume: 0.0,
        area: 0.0,
        automatic_size: 0.0,
        planes: [].into(),
        faces: [].into(),
    };
    for (number, &[near, far]) in (1..).zip(each) {
        let corners = [near, [far[0], near[1]], far, [near[0], far[1]]];
        body.pads.push(Pad {
            origin: [0.0; 3],
            x: [1.0, 0.0, 0.0],
            y: [0.0, 1.0, 0.0],
            outline: corners.map(Step::To).into(),
            vector: [0.0, 0.0, deep],
        });
        let [low, high] = [[near[0], near[1], 0.0], [far[0], far[1], deep]];
        let size: [f64; 3] = std::array::from_fn(|axis| high[axis] - low[axis]);
        body.volume += size[0] * size[1] * size[2];
        for (axis, name) in ["x", "y", "z"].into_iter().enumerate() {
            for (side, outward) in [-1.0, 1.0].into_iter().enumerate() {
                let mut ends = [low, high];
                ends[1 - side][axis] = ends[side][axis];
                let centre = std::array::from_fn(|k| f64::midpoint(ends[0][k], ends[1][k]));
                let on = |[near, far]: &&[[f64; 2]; 2]| {
                    (0..2).all(|k| (near[k]..=far[k]).contains(&centre[k]))
                };
                if axis < 2 && each.iter().filter(on).count() > 1 {
                    continue;
                }
                let mut normal = [0.0; 3];
                normal[axis] = outward;
                let area = size[(axis + 1) % 3] * size[(axis + 2) % 3];
                body.area += area;
                let face = Face {
                    normal: Some(normal),
                    radius: None,
                    area,
                    centre,
                    ends: Some(ends),
                };
                body.faces.insert(format!("{number}{name}{side}"), face);
            }
        }
    }
    let by_volume = libm::cbrt(body.volume) / 10.0;
    body.automatic_size = by_volume.max(body.area.sqrt() / 50.0);
    body
}

/// A solver that's given another deck than the one it's asked to solve.
struct Wronged<'a> {
    solver: &'a dyn Solver,
    wrong: &'a (dyn Fn(String) -> String + Send + Sync),
}

impl Solver for Wronged<'_> {
    fn solve_deck(
        &self,
        deck: Blob,
        solving: Solving<'_>,
        started: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error> {
        let deck = String::from_utf8(deck.into_bytes()).unwrap();
        let deck = Blob::inline((self.wrong)(deck).into_bytes());
        self.solver.solve_deck(deck, solving, started)
    }
}

/// What `body` comes to on elements of `size`, of `modulus` in megapascals. Run again it comes to
/// the same, to the bit.
fn run(body: Shape, size: f64, material: [f64; 2], fixtures: Value, loads: Value) -> Outcome {
    run_wrong(body, size, material, fixtures, loads, &|deck| deck).unwrap()
}

/// The same, the solver's deck put wrong first.
fn run_wrong(
    body: Shape,
    size: f64,
    material: [f64; 2],
    fixtures: Value,
    loads: Value,
    wrong: &(dyn Fn(String) -> String + Send + Sync),
) -> Result<Outcome, Error> {
    let run = run_meshed(body, size, material, fixtures, loads, wrong);
    run.map(|(_, outcome)| outcome)
}

/// The same, with the mesh it was on.
fn run_meshed(
    body: Shape,
    size: f64,
    [modulus, ratio]: [f64; 2],
    fixtures: Value,
    loads: Value,
    wrong: &(dyn Fn(String) -> String + Send + Sync),
) -> Result<(Sound, Outcome), Error> {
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
        solver: &Wronged {
            solver: &road.solver(),
            wrong,
        },
    };
    let size = Length::rounded(size).unwrap();
    let run = || match on.run(case.loads.as_deref().unwrap(), size) {
        Ok(found) => Ok((found.mesh, found.outcome)),
        Err(Stopped::Reading(refused)) => Err(refused),
        Err(stopped) => panic!("{stopped:?}"),
    };
    let found = run();
    assert_eq!(run(), found);
    road.bench.assert_nothing_left();
    found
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

/// A plate held under one corner's 5 mm and pushed down at its far end. There two forces miss by
/// up to 26.2 times their own rounding, and by 0.43 times what's usual about them (section 7.4),
/// by an emulation of the whole check in Python, which isn't in this repository. So neither their
/// own nor the loads' would do.
#[test]
fn a_force_may_miss_by_what_rounding_is_usual_about_it() {
    let corners = [
        [[0.0, 0.0], [5.0, 5.0]],
        [[5.0, 0.0], [100.0, 5.0]],
        [[0.0, 5.0], [100.0, 60.0]],
    ];
    let fixtures = json!([{"type": "fixed", "faces": ["1z0"]}]);
    let loads = json!([{"type": "force", "force": 1, "share": "total", "faces": ["2x1", "3x1"], "along": "z", "reversed": true}]);
    let outcome = run(plates(&corners, 0.3), 10.0, STEEL, fixtures, loads);
    let missed = outcome.solved.balance.missed;
    assert!(missed < 1.0, "{missed}");
}

/// A strip out of the side of a plate, squeezed across its end by 1 MPa on each side. With a ratio
/// of 0 nothing else moves. There 13 forces miss by up to 1,368 times their own rounding, and 12
/// by up to 477 times what's usual about them, by the same emulation. The 40 N of the loads let
/// each miss by 4 × 10⁻¹¹ N, and the worst has 0.01 of the sixteenth of that.
#[test]
fn a_force_where_nothing_moves_may_miss_by_a_little_of_the_loads() {
    let corners = [
        [[0.0, 0.0], [20.0, 8.0]],
        [[0.0, 8.0], [20.0, 12.0]],
        [[0.0, 12.0], [20.0, 20.0]],
        [[20.0, 8.0], [70.0, 12.0]],
        [[70.0, 8.0], [80.0, 12.0]],
    ];
    let fixtures = json!([{"type": "fixed", "faces": ["1z0", "2z0", "3z0"]}]);
    let loads =
        json!([{"type": "pressure", "pressure": 1, "faces": ["5y0", "5y1"], "reversed": false}]);
    let outcome = run(
        plates(&corners, 2.0),
        4.0,
        [210_000.0, 0.0],
        fixtures,
        loads,
    );
    let missed = outcome.solved.balance.missed;
    assert!(missed < 1.0, "{missed}");
}

/// The solver's deck has a load more than the study has: 1.2 × 10⁻¹⁰ N on one node that nothing
/// moves, of a plate squeezed at its end by 80 N. That's 1.5 times the 10⁻¹² of the loads that any
/// force may miss by in an answer that's given; and 1,480 times what a direct solve can leave
/// there, 8.1 × 10⁻¹⁴ N by the emulation, so it's a fault, and no miss to put right.
#[test]
fn a_load_just_past_what_any_force_may_miss_by_is_refused() {
    let corners = [[[0.0, 0.0], [50.0, 20.0]], [[50.0, 0.0], [60.0, 20.0]]];
    let fixtures = json!([{"type": "fixed", "faces": ["1x0"]}]);
    let loads =
        json!([{"type": "pressure", "pressure": 1, "faces": ["2y0", "2y1"], "reversed": false}]);
    let more = |deck: String| {
        assert!(deck.contains("\n522,5.769230769"), "it's another node");
        deck.replacen("*CLOAD\n", "*CLOAD\n522,2,1.2E-10\n", 1)
    };
    let body = plates(&corners, 4.0);
    let refused = run_wrong(body, 4.0, [210_000.0, 0.0], fixtures, loads, &more).unwrap_err();
    let message = refused.message();
    assert!(
        message.ends_with(": 1 component misses by more than a direct solve's rounding can leave, the worst by 1500 times that"),
        "{message}"
    );
    assert_eq!(
        refused.cause(),
        Some(
            "node 522 misses the load it was given by 1.2e-10 N along (0, 1, 0), and a direct solve's rounding can leave 8.1e-14 N there"
        )
    );
}

/// The solver is given every load of a strip's end a tenth too large. The emulation has 17 forces
/// miss, the worst by 0.0041667 N, 44,980 times its own rounding: 2,811 times what a direct solve
/// can leave there.
#[test]
fn a_load_a_tenth_too_large_is_refused() {
    let fixtures = json!([{"type": "fixed", "faces": ["1x0"]}]);
    let loads = json!([{"type": "force", "force": 1, "share": "each", "faces": ["1x1"], "along": "z", "reversed": true}]);
    let larger = |deck: String| {
        let (before, rest) = deck.split_once("*CLOAD\n").unwrap();
        let (loads, after) = rest.split_once('*').unwrap();
        let loads = loads.lines().map(|line| {
            let (at, force) = line.rsplit_once(',').unwrap();
            format!("{at},{:.12E}\n", force.parse::<f64>().unwrap() * 1.1)
        });
        format!("{before}*CLOAD\n{}*{after}", loads.collect::<String>())
    };
    let body = plates(&[[[0.0, 0.0], [60.0, 12.0]]], 0.3);
    let refused = run_wrong(body, 3.0, STEEL, fixtures, loads, &larger).unwrap_err();
    let message = refused.message();
    assert!(
        message.ends_with(": 17 components miss by more than a direct solve's rounding can leave, the worst by 2800 times that"),
        "{message}"
    );
    let cause = refused.cause().unwrap();
    assert!(
        cause.ends_with(" misses the load it was given by 0.0042 N along (0, 0, 1), and a direct solve's rounding can leave 1.5e-6 N there"),
        "{cause}"
    );
}

/// By hand its end goes down by F L³ ÷ (3 E I) + 6 F L ÷ (5 G A), at a Poisson's ratio of 0, where
/// the held end resists nothing that leaves out. As first solved it's 0.07% to 0.7% off, by the
/// order its nodes are numbered in, and it takes two solves or three. What's given is to be ten
/// times nearer than the 0.1% that Silico answers to: the mesh's own error is 4 × 10⁻⁶.
#[test]
fn a_strip_that_rounding_bends_is_given_as_it_is_by_hand() {
    let [long, wide, thin, newtons] = [500.0, 10.0, 0.2, 0.001];
    let body = plates(&[[[0.0, 0.0], [long, wide]]], thin);
    let size = body.automatic_size;
    let fixtures = json!([{"type": "fixed", "faces": ["1x0"]}]);
    let loads = json!([{"type": "force", "force": newtons, "share": "each", "faces": ["1x1"], "along": "z", "reversed": true}]);
    let outcome = run(body, size, [210_000.0, 0.0], fixtures, loads);
    let bent = newtons * long * long * long / (3.0 * 210_000.0 * wide * thin * thin * thin / 12.0);
    let by_hand = bent + 6.0 * newtons * long / (5.0 * 105_000.0 * wide * thin);
    let off = (outcome.greatest_movement.value - by_hand).abs() / by_hand;
    assert!(within(off, 1e-4), "{off}");
}

/// A strip 100 × 20 × `thin` out of the side of a block 20 a side, `from` the origin along x and
/// along y, all of it pressed along y by 100 MPa, through the strip's thickness too, on elements
/// twice the automatic size. At a Poisson's ratio of 0 each point moves by p ÷ E times its height
/// over the base, down, and no other way. This has the answer, and how far off that its worst node
/// is, over the most any moves.
fn pressed_strip(from: f64, thin: f64) -> (Solved, f64) {
    let [side, long] = [20.0, 100.0];
    let [low, high] = [side / 2.0, side / 2.0 + thin];
    let boxes = [
        [[0.0, 0.0], [side, low]],
        [[0.0, low], [side, high]],
        [[0.0, high], [side, side]],
        [[side, low], [side + long, high]],
    ];
    let body = plates(&boxes.map(|ends| ends.map(|at| at.map(|c| from + c))), side);
    let size = 2.0 * body.automatic_size;
    let fixtures = json!([
        {"type": "roller", "faces": ["1x0", "2x0", "3x0"]},
        {"type": "roller", "faces": ["1y0"]},
        {"type": "roller", "faces": ["1z0", "2z0", "3z0"]},
    ]);
    let loads = json!([{"type": "pressure", "pressure": 100, "faces": ["3y1", "4y0", "4y1"], "reversed": false}]);
    let steel = [210_000.0, 0.0];
    let run = run_meshed(body, size, steel, fixtures, loads, &|deck| deck);
    let (mesh, Outcome { solved, .. }) = run.unwrap();
    let down = |height: f64| 100.0 * height / 210_000.0;
    let nodes = mesh.mesh().nodes().iter().zip(&solved.movements);
    let off = nodes.map(|(at, moved)| norm(sub(*moved, [0.0, -down(at[1] - from), 0.0])));
    let off = off.fold(0.0, f64::max) / down(side);
    (solved, off)
}

/// Rounding alone bends the strip, so its loads balance, and nothing but another solve shows it: as
/// first solved its end is off by 0.49% of the farthest movement, where Silico answers to 0.1%.
/// So it takes three solves.
#[test]
fn a_strip_that_rounding_alone_bends_is_put_right() {
    let (solved, off) = pressed_strip(0.0, 0.065);
    let first = solved.balance.first;
    assert!(first < 16.0, "{first}");
    assert_eq!(solved.solves, 3);
    assert!(within(off, 1e-4), "{off:e}");
}

/// A strip 10 m from the origin is loaded as it would be there. Worked from places as they stand,
/// its facets' loads round enough to bend it by 0.25% of the farthest movement. No correction would
/// show that, since each is asked for the same loads, and neither would the balance.
#[test]
fn a_strip_far_from_the_origin_is_given_as_it_is_by_hand() {
    let (_, off) = pressed_strip(10_000.0, 0.05);
    assert!(within(off, 1e-4), "{off:e}");
}

/// Pressed along `axis` by 100 MPa on every face across it, at a Poisson's ratio of 0, a body
/// moves by p ÷ E times its height over its base, down, and no other way. How far off that `run`'s
/// worst node is, over the most any moves.
fn off_pressed(axis: usize, (mesh, outcome): &(Sound, Outcome)) -> f64 {
    let nodes = mesh.mesh().nodes().iter();
    let hand = nodes.map(|at| {
        let mut down = [0.0; 3];
        down[axis] = -100.0 * at[axis] / 210_000.0;
        down
    });
    let (mut worst, mut most) = (0.0_f64, 0.0_f64);
    for (moved, down) in outcome.solved.movements.iter().zip(hand) {
        worst = worst.max(norm(sub(*moved, down)));
        most = most.max(norm(down));
    }
    worst / most
}

fn pressed(faces: &[&str]) -> Value {
    json!([{"type": "pressure", "pressure": 100, "faces": faces, "reversed": false}])
}

/// A plate 150 × 120 × 0.07 held under one corner's 10 mm and pressed on both faces, by loads of
/// some 1.8 × 10⁶ N that all but cancel. Worked in doubles, they'd give it 0.16% off, and what
/// it misses the nearest doubles to them by would leave it 1.6 × 10⁻⁵ off.
#[test]
fn a_plate_held_by_its_corner_is_given_as_it_is_by_hand() {
    let corners = [
        [[0.0, 0.0], [10.0, 10.0]],
        [[10.0, 0.0], [150.0, 10.0]],
        [[0.0, 10.0], [150.0, 120.0]],
    ];
    let fixtures = json!([{"type": "fixed", "faces": ["1z0"]}]);
    let loads = pressed(&["1z1", "2z0", "2z1", "3z0", "3z1"]);
    let steel = [210_000.0, 0.0];
    let run = run_meshed(
        plates(&corners, 0.07),
        6.0,
        steel,
        fixtures,
        loads,
        &|deck| deck,
    );
    let off = off_pressed(2, &run.unwrap());
    assert!(within(off, 1e-5), "{off:e}");
}

/// Two blocks 40 × 40 × 20, side by side and one of them held under its base, joined by a web 1 mm
/// long and `thin` thick at half their height. Every face across y is pressed.
fn joined(thin: f64) -> Result<(Sound, Outcome), Error> {
    let [low, high] = [20.0, 20.0 + thin];
    let block = |from: f64| {
        [[0.0, low], [low, high], [high, 40.0]]
            .map(|[near, far]| [[from, near], [from + 40.0, far]])
    };
    let [a, b, c] = block(0.0);
    let [d, e, f] = block(41.0);
    let body = plates(&[a, b, c, [[40.0, low], [41.0, high]], d, e, f], 20.0);
    let fixtures = json!([{"type": "fixed", "faces": ["1y0"]}]);
    let loads = pressed(&["3y1", "4y0", "4y1", "5y0", "7y1"]);
    run_meshed(body, 8.0, [210_000.0, 0.0], fixtures, loads, &|deck| deck)
}

/// The web bends more easily than rounding lets it: the far block turns by what rounding leaves,
/// and a correction leaves it there. Asked to move both as one, the solver misses what rounding
/// has of the far block's place, and asked for that, it misses it again (section 7.4).
#[test]
fn a_block_that_hangs_by_a_hair_is_refused_with_where_it_does() {
    let refused = joined(0.0001).unwrap_err();
    let (_, again) = refused
        .message()
        .split_once("asked for exactly what it missed, it missed ")
        .unwrap();
    let (again, _) = again.split_once("% of that again. ").unwrap();
    let again: f64 = again.replace(',', "").parse().unwrap();
    // As far from the 3% as it can be, so it's no different on another machine.
    assert!(again > 95.0, "{refused}");
    let suggestion = refused.suggestion().unwrap();
    assert!(
        suggestion.contains(" The thinnest wall here is 0.0001 mm thick, near (40."),
        "{suggestion}"
    );
    let mut faces = refused.elements().to_vec();
    faces.sort();
    assert_eq!(faces, ["4y0", "4y1"]);
}

/// A layer 0.0001 mm thick through a stout block is no joint: what's on either side of it is held
/// by all of it. The solver knows the answer it's asked for, and what's given is right.
#[test]
fn a_stout_block_with_a_sliver_of_a_layer_is_given() {
    let [low, high] = [20.0, 20.0001];
    let layers = [[0.0, low], [low, high], [high, 40.0]];
    let layers = layers.map(|[near, far]| [[0.0, near], [60.0, far]]);
    let fixtures = json!([{"type": "fixed", "faces": ["1y0"]}]);
    let steel = [210_000.0, 0.0];
    let body = plates(&layers, 30.0);
    let run = run_meshed(body, 8.0, steel, fixtures, pressed(&["3y1"]), &|deck| deck).unwrap();
    let strayed = run.1.solved.strayed.unwrap();
    assert!(strayed.again < 1e-6, "{strayed:?}");
    let off = off_pressed(1, &run);
    assert!(within(off, 1e-6), "{off:e}");
}

/// Two rollers 10⁻⁴ rad apart barely hold a bar along y: its end leans, so that its normal is
/// (1, −10⁻⁴, 0). That end alone can push back along y, so 1 N that way takes 10⁴ N along x, which
/// the other roller gives back. Rounding may be worth 3 × 10⁻⁵ of its movements, where it's 2 in
/// 10¹³ where the bar is pulled along itself, so it's solved again for what it misses. A solve
/// leaves about that share of what it's asked for, so each part of each push may be off by its
/// square, 10⁻⁹.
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
    let by_hand = [[-1e4, 0.0, 0.0], [1e4, -1.0, 0.0], [0.0; 3]];
    for (pushed, by_hand) in outcome.reactions.fixtures.iter().zip(by_hand) {
        // Along x of the 10⁴ N there, and along y and z of the 1 N loaded.
        for (axis, of) in [1e4, 1.0, 1.0].into_iter().enumerate() {
            let off = (pushed.force[axis] - by_hand[axis]).abs() / of;
            assert!(within(off, 1e-9), "{:?}, not {by_hand:?}", pushed.force);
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

/// A turn of 30° about (1, 2, 2) ÷ 3, so no axis stays one: Rodrigues' formula, with a cosine of
/// √3 ÷ 2 and a sine of a half.
fn turned(at: [f64; 3]) -> [f64; 3] {
    let k = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
    let (cosine, sine) = (3.0_f64.sqrt() / 2.0, 0.5);
    let along = dot(k, at) * (1.0 - cosine);
    let across = cross(k, at);
    std::array::from_fn(|axis| at[axis] * cosine + across[axis] * sine + k[axis] * along)
}

/// A block hung from a bar by a wire 0.006 mm square, wound in 64 legs, lying askew, the bar held
/// at its end and every other face across its length pressed. The arithmetic can't tell the wire
/// from nothing, and what its solver's asked for there misses its own load: on Linux what was
/// missed of the known movement by 32 times what a direct solve can leave, twice what's a fault.
/// But it isn't the solver that's at fault, and it's the part that's told of.
#[test]
fn a_block_on_a_wound_wire_is_past_the_arithmetic_and_no_fault() {
    let [across, along] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(turned);
    let on_end = |at: &[f64; 3]| dot(*at, along).abs() < 1e-9 && dot(*at, across) < 40.1;
    let face = |side: &[[f64; 3]; 6]| {
        let level = |at: &[f64; 3]| dot(sub(*at, side[0]), along).abs() < 1e-9;
        match (side.iter().all(on_end), side.iter().all(level)) {
            (true, _) => 1,
            (_, true) => 2,
            _ => 3,
        }
    };
    let face_edges = [vec![1], vec![2], vec![1, 2]];
    let hung = hung_by_a_wire([100.0, 4.0, 20.0], (0.006, 64), 11.34, turned);
    let mesh = hung.meshed(&face_edges, face).check(&face_edges).unwrap();
    let nodes = (0..).zip(mesh.mesh().nodes());
    let held = nodes.filter(|(_, at)| on_end(at));
    let held = held.map(|(node, _)| (node, Held::All)).collect();
    let press = Load::Pressure {
        faces: vec![2],
        megapascals: 100.0,
        reversed: false,
    };
    let loaded = Loaded::new(&Skin::new(&mesh), &[UNDESCRIBED; 3], &[press]).unwrap();
    let steel = Elastic {
        pascals: 210_000_000_000,
        poisson: Proportion::from_billionths(0),
    };
    let bench = Bench::new();
    let solver = bench.workers_running(&ccx());
    let ended = solved("Hung", &mesh, steel, &held, &loaded.forces, &solver);
    let Err(Fault::Strayed { strayed, .. }) = ended else {
        panic!("{:?}", ended.map(|solved| solved.solves));
    };
    assert!(strayed.again > 0.5, "{strayed:?}");
    bench.assert_nothing_left();
}
