//! What `ccx` 2.24 answered to each golden deck, read and judged, against answers by hand and
//! by statics.
//!
//! Beside a case's `job.inp` are three files, as they came: `job.frd`, its results; `said.txt`,
//! all it printed; and `ended.txt`, its exit and, on a second line, the build. They're
//! Silico's own build's on Linux x86-64. On macOS ARM it left the same bytes but for the time
//! of day in the results' heading, how long it took, and the build's name (run 51749091811),
//! and none of the three is read. So one recording serves both.
//!
//! To make one: `ccx -i job` in a directory with the deck alone, by the `ccx` that
//! `pixi run ccx` builds, on Linux x86-64, on one thread (`OMP_NUM_THREADS=1`), its output kept
//! as `said.txt`. `ended.txt` is written beside them: the exit, then the version, the first 12
//! characters of `target/ccx/install/.stamp`, that it has no `libm` shim, and the platform. Of
//! the same deck it should differ from these in those three lines and the heading's date.

use sha2::{Digest, Sha256};
use silico_protocol::vec3::{cross, dot, norm, sub};

use super::super::*;
use super::block::{Case, recorded};
use super::golden::{cases, directory};
use super::judged::{pulled, turned};

/// What `ccx` left for a case.
struct Recording {
    exit: i32,
    said: String,
    results: Vec<u8>,
}

impl Recording {
    fn of(case: &str) -> Self {
        let text = |file: &str| std::fs::read_to_string(directory(case).join(file)).unwrap();
        Self {
            exit: text("ended.txt").lines().next().unwrap().parse().unwrap(),
            said: text("said.txt"),
            results: std::fs::read(directory(case).join("job.frd")).unwrap(),
        }
    }

    /// Judged as the answer to `deck`.
    fn solved(&self, deck: &Deck) -> Result<Solved, Fault> {
        solved(deck, &self.answer())
    }

    fn answer(&self) -> Answer<'_> {
        Answer {
            exit: self.exit,
            said: &self.said,
            results: Some(&self.results),
        }
    }
}

fn case(name: &str) -> Case {
    let (_, case) = cases().into_iter().find(|(is, _)| *is == name).unwrap();
    case
}

/// A case whose answer counts, and that answer.
fn sound(name: &str) -> (Case, Solved) {
    let case = case(name);
    let solve = Recording::of(name).solved(&case.deck());
    let solve = solve.unwrap_or_else(|fault| panic!("{name}: {fault:?}"));
    (case, solve)
}

const SOUND: [&str; 6] = [
    "one-element",
    "bar",
    "bar-turned",
    "cantilever",
    "strip",
    "loose",
];

#[track_caller]
fn near(got: [f64; 3], by_hand: [f64; 3], within: f64) {
    let off = norm(sub(got, by_hand));
    assert!(off <= within, "{got:?}, not {by_hand:?}: {off:e} off");
}

/// The deck beside each recording is the one `ccx` was given, to the byte. The other tests judge
/// a recording by what its deck comes to, so they'd pass beside one that `ccx` never read, its
/// numbers spelled otherwise or its solver another. A deck that changes is solved again before
/// its hash is changed here, which nothing but its approval sees to.
#[test]
fn each_recording_is_of_the_deck_beside_it() {
    let hash = |name| {
        let deck = std::fs::read(directory(name).join("job.inp")).unwrap();
        format!("{} {name}", crate::hex(&Sha256::digest(deck)))
    };
    let decks: Vec<_> = cases().iter().map(|(name, _)| hash(*name)).collect();
    let solved = [
        "ddd6f1a9aca87b71cb642864525cf71b24cc7ae4a53876a0758725c16cd43f72 one-element",
        "1a3ee937e0eca8b295d1adb5dd598db4a5ae80ea1e9764c895b98218310866a7 bar",
        "780618eadb9491c0fd199d2a8d62b8679725b8dd437656721cde3e4e7f686561 bar-turned",
        "28df132c6def1b0208cb4ab032566d20a81bb048e49664dbfa54ab68819a6348 cantilever",
        "85c0ff018a59467308d81b49ad609c765b94412d0fbb4709a5c481360a4d7e81 strip",
        "deb210b015190400e4980ef25e5a4aef4897136d3f7c31ed1aa080b78fc1b193 loose",
        "897d76c73c5debf1dec281f762d4663be41ba367c9473f76031ad394a4b77513 adrift",
    ];
    assert_eq!(decks, solved, "a deck that changed is to be solved again");
}

/// The files the other tests make are the ones `ccx` writes, byte for byte after the heading,
/// whose lines hold the date and the time. So each cut, flipped bit, and value that isn't
/// finite among them (`answers`) is one in a real file.
#[test]
fn the_results_the_tests_make_are_in_the_form_of_the_solvers_own() {
    for (name, case) in cases() {
        let deck = case.deck();
        let real = Recording::of(name);
        let made = recorded(&deck, &results::movements(&deck, &real.answer()).unwrap());
        let past_heading = |file: &[u8]| {
            let nodes = file.windows(6).position(|bytes| bytes == b"    2C");
            file[nodes.unwrap()..].to_vec()
        };
        assert!(
            past_heading(&real.results) == past_heading(&made),
            "{name}'s results have another form than the tests'"
        );
    }
}

/// One element by hand: its stiffness integrated exactly, term by term, with no points and
/// nothing carried to the corners, and its twelve equations solved in fractions.
#[test]
fn one_element_answers_in_the_fractions_it_should() {
    let (_, solve) = sound("one-element");
    let of = |parts: [i32; 3], whole: i32| parts.map(|part| f64::from(part) / f64::from(whole));
    for (node, moved) in [
        (3, of([150_852, 221_364, 22_412], 55_370_000)),
        (7, of([44_096, 72_007, 37_921], 55_370_000)),
        (8, of([55_016, 72_787, -20_839], 55_370_000)),
        (9, of([44_876, 82_927, -35_529], 55_370_000)),
    ] {
        near(solve.movements[node], moved, 1e-16);
    }
    for (corner, pulls, shears) in [
        (0, of([198, 198, 462], 7), of([0, 7692, 2946], 791)),
        (1, of([-162, -162, -378], 7), of([0, 8052, 7986], 791)),
        (2, of([-36, -36, -84], 1), of([0, 12_732, 3306], 791)),
        (3, of([1512, 1512, -2712], 113), of([720, 9492, 4746], 791)),
    ] {
        let [x, y, z, xy, yz, zx] = solve.stress[corner].mean;
        near([x, y, z], pulls, 1e-11);
        near([xy, yz, zx], shears, 1e-11);
    }
}

/// A bar pulled evenly, whether its rollers are square to the axes or are equations at a
/// slant: out by 100 × 100 ÷ 210,000 mm along itself and in by 0.3 times that strain, and at
/// 100 MPa along itself everywhere and nothing else.
#[test]
fn a_bar_is_pulled_evenly_however_it_lies() {
    for (name, (_, by_hand), along) in [
        ("bar", pulled(|at| at), [1.0, 0.0, 0.0]),
        ("bar-turned", pulled(turned), turned([1.0, 0.0, 0.0])),
    ] {
        let (_, solve) = sound(name);
        for (moved, by_hand) in solve.movements.iter().zip(by_hand) {
            near(*moved, by_hand, 1e-14);
        }
        let [x, y, z] = along;
        let pulls = [x * x, y * y, z * z].map(|part| 100.0 * part);
        let shears = [x * y, y * z, z * x].map(|part| 100.0 * part);
        for stress in &solve.stress {
            let [xx, yy, zz, xy, yz, zx] = stress.mean;
            near([xx, yy, zz], pulls, 1e-10);
            near([xy, yz, zx], shears, 1e-10);
            assert!(stress.least > 100.0 - 1e-10 && stress.greatest < 100.0 + 1e-10);
        }
    }
}

/// By statics, whatever the mesh: what holds a part pushes back with its load, and with the
/// load's moment, here about the origin and in N·mm. The turned bar's are the straight one's
/// turned by Rodrigues' formula in another program, to the digits here.
#[test]
fn what_holds_each_part_pushes_back_with_its_load_and_its_moment() {
    for (name, force, moment, within) in [
        (
            "one-element",
            [-300.0, -600.0, 1200.0],
            [6000.0, -5000.0, -1000.0],
            1e-10,
        ),
        (
            "bar",
            [-10_000.0, 0.0, 0.0],
            [0.0, -50_000.0, 50_000.0],
            1e-8,
        ),
        (
            "bar-turned",
            [-8_809.114_70, -3_631.054_66, 3_035.612_01],
            [33_333.333_3, -51_634.603_5, 34_967.936_9],
            1e-5,
        ),
        (
            "cantilever",
            [0.0, 0.0, 1000.0],
            [5000.0, -100_000.0, 0.0],
            1e-7,
        ),
        // Its forces are small differences of large ones, and good to four digits.
        ("strip", [0.0, 0.0, 0.01], [0.03, -1.0, 0.0], 1e-6),
    ] {
        let (case, solve) = sound(name);
        let (mut pushed, mut turns) = ([0.0; 3], [0.0; 3]);
        for &node in case.held.keys() {
            let node = node as usize;
            let left = sub(solve.internal[node], case.forces[node]);
            let turn = cross(case.mesh.nodes()[node], left);
            for axis in 0..3 {
                pushed[axis] += left[axis];
                turns[axis] += turn[axis];
            }
        }
        near(pushed, force, within);
        // No arm is much over 100 mm.
        near(turns, moment, 100.0 * within);
    }
}

/// A beam's answer, at a Poisson's ratio of 0: its end goes down by FL³ ÷ 3EI for the bending
/// and 6FL ÷ 5GA for the shear, and halfway along, its top is pulled and its bottom pushed by
/// 6 × FL ÷ 2 ÷ bh². So coarse a mesh bends too little, by under a thousandth here, and its
/// stress is good to 3%.
#[test]
fn a_cantilever_bends_down_as_a_beam_does() {
    for (name, [width, depth], down, stress) in [
        ("cantilever", [10.0, 10.0], 1.904_762 + 0.011_429, 300.0),
        ("strip", [6.0, 0.2], 3.968_254 + 0.000_010, 12.5),
    ] {
        let (case, solve) = sound(name);
        let at = |place: [f64; 3]| {
            let mut nodes = case.mesh.nodes().iter();
            nodes.position(|at| norm(sub(*at, place)) < 1e-9)
        };
        let end = at([100.0, width / 2.0, depth / 2.0]).unwrap();
        let part = -solve.movements[end][2] / down;
        assert!(part > 0.999 && part < 1.0, "{name} bends by {part} of it");
        for (height, by_hand) in [(depth, stress), (0.0, -stress)] {
            let halfway = at([50.0, width / 2.0, height]).unwrap();
            let part = solve.stress[halfway].mean[0] / by_hand;
            assert!((part - 1.0).abs() < 0.03, "{name}: {part} of {by_hand}");
        }
    }
}

/// How far each answer misses its loads and its holds by, in what rounding is worth there. A
/// sound solve may miss by 16 of those, which is the least power of two at least eight times
/// the worst that's known (section 18, W5): one over 2 would raise it, and none of these is.
#[test]
fn no_sound_answer_misses_by_more_than_the_sixteen_allows_for() {
    for name in SOUND {
        let (_, solve) = sound(name);
        let Balance {
            missed, slipped, ..
        } = solve.balance;
        assert!(missed > 0.0 && missed <= 2.0, "{name} misses by {missed}");
        assert!(slipped <= 2.0, "{name} slips by {slipped}");
        // A node held along an axis doesn't move at all. One held at a slant does, by roundings.
        assert_eq!(slipped > 0.0, name == "bar-turned", "{name}: {slipped}");
    }
}

/// What rounding is worth of each part's load, as the solver study's own program works it out
/// from the same files (`tests/simulation/fea.py`, `worked`), and the load on what's free to
/// move, by hand. The body adrift is past the thousandth a result may carry, 2,700 times over.
/// The turned bar isn't here: that program doesn't read a slanted roller, and what rounding is
/// worth beside one depends on which two directions are taken as free there.
#[test]
fn rounding_is_worth_what_the_studys_program_finds() {
    for (name, loaded, part) in [
        ("one-element", 2.0 * 210_000.0_f64.sqrt(), 2.620_419e-15),
        ("bar", 10_000.0, 7.157_288e-14),
        ("cantilever", 1000.0, 5.597_779e-11),
        ("strip", 0.01, 4.630_593e-5),
        ("loose", 200.0, 1.498_966e-15),
        ("adrift", 150.0, 2.703_172),
    ] {
        let (rounding, load) = match Recording::of(name).solved(&case(name).deck()) {
            Ok(Solved { balance, .. }) => (balance.rounding, balance.loaded),
            Err(Fault::Swallowed {
                rounding, loaded, ..
            }) => (rounding, loaded),
            Err(fault) => panic!("{name}: {fault:?}"),
        };
        assert!((load / loaded - 1.0).abs() < 1e-12, "{name}: {load} N");
        let got = rounding / load;
        assert!((got / part - 1.0).abs() < 1e-6, "{name}: {got:e}");
    }
}

/// An answer to another deck than the one that's asked. On the stout parts a load or a modulus
/// that's a millionth off misses by thousands of times what rounding is worth. The strip, 500
/// times as long as it's thick, hides more: a ten-thousandth passes, and a five-hundredth
/// doesn't.
#[test]
fn an_answer_to_another_load_or_modulus_is_refused() {
    let off = |name: &str, by: f64| {
        let recording = Recording::of(name);
        let mut heavier = case(name);
        for force in &mut heavier.forces {
            *force = force.map(|part| part * (1.0 + by));
        }
        let mut stiffer = case(name);
        stiffer.material.pascals += (stiffer.material.pascals as f64 * by) as i64;
        [heavier, stiffer].map(|case| recording.solved(&case.deck()))
    };
    for name in SOUND.into_iter().filter(|name| *name != "strip") {
        for solve in off(name, 1e-6) {
            let Err(Fault::Unbalanced { of, times, .. }) = solve else {
                panic!("{name}, a millionth off: {solve:?}");
            };
            assert_eq!(of, Missed::Load);
            assert!(times > 1000.0, "{name} misses by {times}");
        }
    }
    assert!(off("strip", 1e-4).iter().all(Result::is_ok));
    for solve in off("strip", 2e-3) {
        assert!(matches!(solve, Err(Fault::Unbalanced { .. })), "{solve:?}");
    }
}

/// The node that goes furthest, put a millionth of a millionth further: on every part, thin or
/// stout, its elements' forces no longer balance.
#[test]
fn a_node_a_hair_out_of_place_is_refused() {
    for name in SOUND {
        let deck = case(name).deck();
        let mut recording = Recording::of(name);
        let moved = recording.solved(&deck).unwrap().movements;
        let farthest = (0..moved.len()).max_by(|a, b| norm(moved[*a]).total_cmp(&norm(moved[*b])));
        // The movements' records are the file's last, before its end mark.
        let from_end = " 9999\n".len() + 28 * (moved.len() - farthest.unwrap());
        let at = recording.results.len() - from_end + 4;
        for part in recording.results[at..at + 24].as_chunks_mut().0 {
            *part = (f64::from_le_bytes(*part) * (1.0 + 1e-12)).to_le_bytes();
        }
        let solve = recording.solved(&deck);
        let Err(Fault::Unbalanced { of, .. }) = solve else {
            panic!("{name}: {solve:?}");
        };
        assert_eq!(of, Missed::Load);
    }
}

/// `ccx` finishes a body nothing holds, exits with 0, and says nothing is wrong. Pushed by
/// more than pushes it back, this one is forty thousand kilometres off, and no digit of its
/// stress is left.
#[test]
fn a_body_that_drifts_away_is_lost_in_rounding() {
    let recording = Recording::of("adrift");
    assert_eq!(recording.exit, 0);
    let fault = recording.solved(&case("adrift").deck()).unwrap_err();
    let Fault::Swallowed { moved, .. } = fault else {
        panic!("a body adrift was stopped by something else: {fault:?}");
    };
    assert!(moved > 1e10, "{moved}");
    let error = fault.error("y0000001", "y0000001 \"Adrift\"", "p0000001");
    assert_eq!(error.code(), crate::ErrorCode::InvalidResult);
    let words = "its rounding comes to 2.7 of the 150 N loaded, and a result may carry 0.001";
    assert!(error.message().ends_with(words), "{error}");
}

/// Its pushes balanced, the same body's answer counts: 1 MPa, and its ends apart by
/// 10 ÷ 210,000 mm. But where it is means nothing. Held at its middle and kept from turning,
/// the middles of both ends would stay on the x axis, and they don't. Nothing in an answer
/// tells that, so what a body lacks is looked for before a run (section 2.4).
#[test]
fn a_body_nothing_holds_balances_all_the_same() {
    let (case, solve) = sound("loose");
    for stress in &solve.stress {
        let [x, y, z, xy, yz, zx] = stress.mean;
        near([x, y, z], [1.0, 0.0, 0.0], 1e-12);
        near([xy, yz, zx], [0.0; 3], 1e-12);
    }
    let middle = |x: f64| {
        let mut nodes = case.mesh.nodes().iter();
        solve.movements[nodes.position(|at| *at == [x, 5.0, 5.0]).unwrap()]
    };
    let (left, right) = (middle(0.0), middle(10.0));
    let apart = dot(sub(right, left), [1.0, 0.0, 0.0]);
    assert!((apart - 10.0 / 210_000.0).abs() < 1e-17, "{apart}");
    assert!(left[1].abs() > 1e-6 && right[1].abs() > 1e-6);
}
