//! What the pinned `ccx` answered to each golden deck (`tests/golden/simulation/`), read and
//! judged. Beside a case's `job.inp` are `job.frd`, the results file as `ccx` left it;
//! `said.txt`, all it printed; and `ended.txt`, its exit and, on a line below, the build that
//! ran. A deck can't change without its recording made again.

use silico_protocol::vec3::{cross, norm};

use super::super::*;
use super::block::Case;
use super::golden::{cases, directory, text};
use super::judged::turned;

/// What `ccx` left for a case, as its files have it.
struct Recording {
    exit: i32,
    said: String,
    results: Vec<u8>,
}

impl Recording {
    fn of(case: &str) -> Self {
        let ended = text(case, "ended.txt");
        Self {
            exit: ended.lines().next().unwrap().parse().unwrap(),
            said: text(case, "said.txt"),
            results: std::fs::read(directory(case).join("job.frd")).unwrap(),
        }
    }

    fn answer(&self) -> Answer<'_> {
        Answer {
            exit: self.exit,
            said: &self.said,
            results: Some(&self.results),
        }
    }
}

fn case(name: &str) -> (Case, Deck, Result<Solved, Fault>) {
    let (_, case) = cases().into_iter().find(|(is, _)| *is == name).unwrap();
    let deck = case.deck();
    let solve = solved(&deck, &Recording::of(name).answer());
    (case, deck, solve)
}

#[track_caller]
fn near(got: f64, expected: f64, within: f64) {
    assert!((got - expected).abs() <= within, "{got}, not {expected}");
}

/// Movements and corner stresses from the same twelve equations assembled and solved apart
/// from this code and from `ccx`'s, at 60 digits, in Python's decimals. `ccx` gives the
/// greatest movement to 13 digits.
#[test]
fn one_element_moves_as_its_twelve_equations_say() {
    let solve = case("one-element").2.unwrap();
    for (node, moved) in [
        (
            3,
            [
                0.002_724_435_614_953_946,
                0.003_997_905_002_709_049,
                0.000_404_767_924_869_062_7,
            ],
        ),
        (
            7,
            [
                0.000_796_387_935_705_255_5,
                0.001_300_469_568_358_316_9,
                0.000_684_865_450_605_020_7,
            ],
        ),
        (
            8,
            [
                0.000_993_606_646_198_302_3,
                0.001_314_556_619_107_82,
                -0.000_376_359_039_190_897_6,
            ],
        ),
        (
            9,
            [
                0.000_810_474_986_454_758_9,
                0.001_497_688_278_851_363_5,
                -0.000_641_665_161_639_877_2,
            ],
        ),
    ] {
        for (got, expected) in solve.movements[node].into_iter().zip(moved) {
            near(got, expected, 1e-16);
        }
    }
    let corners = [
        [
            28.285_714_285_714_285,
            28.285_714_285_714_285,
            66.0,
            0.0,
            9.724_399_494_311,
            3.724_399_494_310_999,
        ],
        [
            -23.142_857_142_857_142,
            -23.142_857_142_857_142,
            -54.0,
            0.0,
            10.179_519_595_448_8,
            10.096_080_910_240_202,
        ],
        [
            -36.0,
            -36.0,
            -84.0,
            0.0,
            16.096_080_910_240_204,
            4.179_519_595_448_799,
        ],
        [
            13.380_530_973_451_327,
            13.380_530_973_451_327,
            -24.0,
            0.910_240_202_275_600_5,
            12.0,
            6.0,
        ],
    ];
    for (stress, expected) in solve.stress.iter().zip(corners) {
        for (got, expected) in stress.mean.into_iter().zip(expected) {
            near(got, expected, 1e-11);
        }
    }
}

/// 100 MPa along the bar everywhere, and its free end out by 100 × 100 ÷ 210,000 mm, whether
/// its rollers are square to the axes or are equations at a slant.
#[test]
fn a_bar_pulls_evenly_however_it_lies() {
    for name in ["bar", "bar-turned"] {
        let (case, _, solve) = case(name);
        let solve = solve.unwrap();
        for stress in &solve.stress {
            for size in [von_mises(&stress.mean), stress.least, stress.greatest] {
                near(size, 100.0, 1e-9);
            }
        }
        let along = if name == "bar" {
            [1.0, 0.0, 0.0]
        } else {
            turned([1.0, 0.0, 0.0])
        };
        let strain = 100.0 / 210_000.0;
        for (at, moved) in case.mesh.nodes().iter().zip(&solve.movements) {
            let place = silico_protocol::vec3::dot(*at, along);
            near(
                silico_protocol::vec3::dot(*moved, along),
                strain * place,
                1e-14,
            );
        }
    }
}

/// By statics, whatever the mesh: the fixed end pushes up with what the free end is pushed
/// down by, and its moment about the origin is that force times the beam's length. A strip
/// 0.2 thick moves by millimetres on 0.01 N, so its forces are small differences of large
/// ones: it holds its load to four digits, and the stout beam to ten.
#[test]
fn a_cantilever_holds_its_load_and_its_moment() {
    for (name, force, within) in [("cantilever", 1000.0, 1e-7), ("strip", 0.01, 1e-6)] {
        let (_, deck, solve) = case(name);
        let solve = solve.unwrap();
        let (mut push, mut moment) = ([0.0; 3], [0.0; 3]);
        for (node, at) in deck.mesh.nodes().iter().enumerate() {
            let left: [f64; 3] =
                std::array::from_fn(|axis| solve.internal[node][axis] - deck.forces[node][axis]);
            let turns = cross(*at, left);
            if at[0] == 0.0 {
                for axis in 0..3 {
                    push[axis] += left[axis];
                    moment[axis] += turns[axis];
                }
            }
        }
        near(norm([push[0], push[1], push[2] - force]), 0.0, within);
        near(moment[1], -100.0 * force, 100.0 * within);
        let down = solve.movements.iter().map(|moved| moved[2]);
        assert!(down.fold(0.0, f64::min) < 0.0, "{name} didn't bend down");
    }
}

/// `ccx` finishes a body nothing holds, exits with 0, and says nothing is wrong. Pushed by
/// more than pushes back, this one is thirty thousand kilometres off, and no digit of its
/// stress is left.
#[test]
fn a_body_that_drifts_away_is_swallowed_by_rounding() {
    let Fault::Swallowed {
        rounding,
        loaded,
        moved,
        ..
    } = case("adrift").2.unwrap_err()
    else {
        panic!("a body adrift was let through, or stopped by something else");
    };
    near(loaded, 150.0, 1e-9);
    assert!(rounding > loaded && moved > 1e9, "{rounding}, {moved}");
}

/// Its pushes balanced, the same body's stress is right, and its forces balance. Where it
/// went is another matter: `ccx` answers with one of the many places it could be. So nothing
/// here tells that it isn't held, and what does is the check before a run (section 2.4).
#[test]
fn a_body_nothing_holds_can_balance_all_the_same() {
    let (case, _, solve) = case("loose");
    let solve = solve.unwrap();
    for stress in &solve.stress {
        for (got, expected) in stress.mean.into_iter().zip([1.0, 0.0, 0.0, 0.0, 0.0, 0.0]) {
            near(got, expected, 1e-12);
        }
    }
    let at = |place: [f64; 3]| {
        let found = case.mesh.nodes().iter().position(|at| *at == place);
        solve.movements[found.unwrap()]
    };
    let (near_end, far_end) = (at([0.0, 5.0, 5.0]), at([10.0, 5.0, 5.0]));
    near(far_end[0] - near_end[0], 10.0 / 210_000.0, 1e-17);
    // Held at its middle and kept from turning, both ends would stay on the x axis.
    assert!(far_end[1].abs() > 1e-6 && far_end[2].abs() > 1e-6);
}

/// Each recording cut short at every line and record of it: an error, and never a panic.
#[test]
fn a_recording_cut_short_at_any_record_is_refused() {
    for (name, case) in cases() {
        let deck = case.deck();
        let whole = Recording::of(name);
        let find = |part: &str| {
            let found = whole
                .results
                .windows(part.len())
                .position(|w| w == part.as_bytes());
            found.unwrap()
        };
        let after = |part: &str| {
            let line = find(part);
            line + whole.results[line..]
                .iter()
                .position(|&b| b == b'\n')
                .unwrap()
                + 1
        };
        let (nodes, elements) = (deck.mesh.nodes().len(), deck.mesh.elements().len());
        let records = |first: usize, size: usize, count: usize| {
            (0..=count).map(move |record| first + size * record)
        };
        let cuts = records(after("    2C"), 28, nodes)
            .chain(records(after("    3C"), 56, elements))
            .chain(["    1PSTEP", "  100CL", " -4", " -5  D1"].map(after))
            .chain(records(after(" -5  ALL"), 28, nodes));
        for cut in cuts {
            let answer = Answer {
                results: Some(&whole.results[..cut]),
                ..whole.answer()
            };
            assert!(
                matches!(solved(&deck, &answer), Err(Fault::Unread { .. })),
                "{name} cut at byte {cut}"
            );
        }
    }
}
