//! The golden decks (`tests/golden/simulation/`), and what the pinned `ccx` answered to each.
//!
//! Each directory is one case: `job.inp`, the deck this code writes for it; `job.frd`, the
//! results file `ccx` left, as it left it; `said.txt`, all it printed; and `ended.txt`, its
//! exit and, on a line below, the build that ran. A deck can't change without its recording
//! made again.

use std::path::PathBuf;

use silico_protocol::vec3::{cross, norm};

use super::super::*;
use super::block::{Case, block};
use super::judged::{pulled, turned};

/// A tetrahedron 10 mm along each axis, fixed below, and 100, 200, and −400 N along x, y, and
/// z on each midnode of its slanted face.
fn one_element() -> Case {
    let mut case = Case::new(super::decks::one_element());
    case.fix([0.0, 0.0, 1.0], 0.0);
    let slanted = [1, 2, 3, 5, 8, 9];
    for mid in &slanted[3..] {
        case.forces[*mid] = [100.0, 200.0, -400.0];
    }
    case.loads.push(Load {
        kind: LoadKind::Force,
        nodes: slanted.into_iter().map(|node| node as u32).collect(),
    });
    case
}

/// A cantilever 100 long, `width` and `depth` across, of Poisson's ratio 0, pushed down at
/// its end by `force`.
fn cantilever(cells: [usize; 3], [width, depth]: [f64; 2], force: f64) -> Case {
    let mesh = block(cells, |[u, v, w]| [100.0 * u, width * v, depth * w]);
    let mut case = Case::new(mesh);
    case.material.poisson = Decimal {
        units: 0,
        places: 0,
    };
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 100.0, [0.0, 0.0, -force / (width * depth)]);
    case
}

/// A cube nothing holds, with two of its faces pulled apart.
fn loose() -> Case {
    let mut case = Case::new(block([1, 1, 1], |at| at.map(|c| 10.0 * c)));
    case.load([1.0, 0.0, 0.0], 0.0, [-1.0, 0.0, 0.0]);
    case.load([1.0, 0.0, 0.0], 10.0, [1.0, 0.0, 0.0]);
    case
}

fn cases() -> Vec<(&'static str, Case)> {
    vec![
        ("one-element", one_element()),
        ("bar", pulled(|at| at).0),
        ("bar-turned", pulled(turned).0),
        ("cantilever", cantilever([10, 2, 2], [10.0, 10.0], 1000.0)),
        ("strip", cantilever([20, 2, 1], [6.0, 0.2], 0.01)),
        ("loose", loose()),
    ]
}

fn directory(case: &str) -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/golden/simulation"
    ))
    .join(case)
}

fn text(case: &str, file: &str) -> String {
    let path = directory(case).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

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

#[test]
fn each_case_writes_its_golden_deck() {
    let mut there: Vec<_> = std::fs::read_dir(directory("."))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    there.sort();
    let mut names: Vec<_> = cases().iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    assert_eq!(there, names);
    for (name, case) in cases() {
        assert!(
            case.deck().text == text(name, "job.inp"),
            "{name}'s deck isn't its golden one"
        );
    }
}

#[track_caller]
fn near(got: f64, expected: f64, within: f64) {
    assert!((got - expected).abs() <= within, "{got}, not {expected}");
}

/// Movements and corner stresses from the same twelve equations assembled and solved apart
/// from this code and from `ccx`'s, at 60 digits, in Python's decimals.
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
            near(got, expected, 1e-17);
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
/// 0.2 thick moves by millimetres, so its forces are small differences of large ones, and it
/// balances by its own rounding, as the stout beam does by its.
#[test]
fn a_cantilever_holds_its_load_and_its_moment() {
    for (name, force, within) in [("cantilever", 1000.0, 1e-7), ("strip", 0.01, 1e-7)] {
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

/// `ccx` finishes a body nothing holds, and says nothing is wrong. Its movements aren't
/// numbers, so there's no answer to judge.
#[test]
fn a_body_nothing_holds_has_no_answer() {
    let Fault::Unread { cause } = case("loose").2.unwrap_err() else {
        panic!("a loose body's answer was read");
    };
    assert!(cause.starts_with("it moves node "), "{cause}");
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
