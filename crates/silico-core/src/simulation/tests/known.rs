//! The answer that's known, asked of a part with a hair in it (docs/design/simulation.md,
//! section 7.4), by the tests' own [`Direct`](super::direct::Direct) solver.

use silico_protocol::vec3::{dot, norm, sub};

use super::super::balance::left;
use super::super::element::work;
use super::super::fault::REPORT;
use super::super::known::{ASKED_PAST, Known, MOST_LEFT, Told, greatest};
use super::super::*;
use super::block::{Case, block, block_of};
use super::body::{near, sides};
use super::corrected::{Run, Took, between, layered, logged, node, run, said, sound, strip};
use super::direct::Reads;
use super::judged::turned;
use super::meshed::{sides_of_a_block, whole};
use super::road::{Meshes, studied};
use crate::ErrorCode;
use crate::static_study::{Outcome, Stopped};

/// A block 2 × 4 × 4, whose box is 6 across, so h is 3, about (1, 2, 2). U is 5. The first corner is (−1, −2, −2) from the middle, and
/// (1, 1, 1) × that is (0, 1, −1): it's asked to move by 5 (1, 1, 1) + 5/3 of that. One across
/// the block turns the other way, and the middle not at all.
#[test]
fn the_known_answer_moves_and_turns_the_whole_part() {
    let mut case = Case::new(block([2, 2, 2], |[x, y, z]| [2.0 * x, 4.0 * y, 4.0 * z]));
    let [first, middle, last, held] =
        [[0.0; 3], [1.0, 2.0, 2.0], [2.0, 4.0, 4.0], [2.0, 0.0, 0.0]].map(|at| node(&case, at));
    let slant = [0.6, 0.0, 0.8];
    let moves = |case: &Case| Known::new(&case.deck(), 5.0).unwrap().movements;
    let free = moves(&case);
    let third = 5.0 / 3.0;
    near(free[first], [5.0, 5.0 + third, 5.0 - third], 1e-14);
    near(free[middle], [5.0; 3], 1e-14);
    near(free[last], [5.0, 5.0 - third, 5.0 + third], 1e-14);
    // (1, −2, −2) from the middle: (0, 3, −3), so 5 along each and 5 of that ÷ 3 besides.
    near(free[held], [5.0, 10.0, 0.0], 1e-14);
    // Held along a slant, or every way, it's asked for what's left: (5, 10, 0) less its 3 along
    // (0.6, 0, 0.8).
    for (hold, by_hand) in [
        (Held::One(slant), [3.2, 10.0, -2.4]),
        (Held::Two([slant, [0.0, 1.0, 0.0]]), [3.2, 0.0, -2.4]),
        (Held::All, [0.0; 3]),
    ] {
        case.held = [(held as u32, hold)].into();
        let moves = moves(&case);
        near(moves[held], by_hand, 1e-14);
        assert_eq!(moves[first], free[first]);
    }
}

/// U is how far the first answer moves the farthest node, along no axis here: the tops of both
/// blocks go down by 40 × 100 ÷ 210,000, and down is askew.
#[test]
fn the_known_answer_goes_by_how_far_the_first_one_moves() {
    let (case, _) = on_a_leaf(0.05, 0.008, turned);
    let run = run(&case, sound);
    let known = Known::new(&case.deck(), 40.0 * 100.0 / 210_000.0).unwrap();
    let known: Vec<[f64; 3]> = known
        .loads
        .iter()
        .map(|load| load.map(Pair::nearest))
        .collect();
    let asked = &run.solves[1].asked;
    let most = greatest(&known);
    assert_eq!(asked.len(), known.len());
    for (asked, known) in asked.iter().zip(known) {
        near(*asked, known, 1e-3 * most);
    }
}

/// U is 8 here. What the solver missed of the known answer is asked for as it is, however much or
/// little that was; and what it misses of that again, at the most of any part, is held to 3% of
/// the most it missed at first.
#[test]
fn a_solver_is_asked_for_what_it_missed_and_may_miss_little_of_that_again() {
    let case = Case::new(block([1, 1, 1], |at| at));
    let deck = case.deck();
    let known = Known::new(&deck, 8.0).unwrap();
    assert_eq!(known.solve(), Solve::Known);
    // What comes back, where it's the most off at one node and less at another.
    let back = |asked: &Known, most: f64| {
        let mut back = asked.movements.clone();
        back[3][1] += most;
        back[5][2] -= most / 2.0;
        back
    };
    let told = |asked: &Known, most: f64| asked.clone().told(&deck, &back(asked, most));
    assert_eq!(MOST_LEFT, 0.03);
    for most in [1e-6, 0.004, -40.0] {
        let Ok(Told::Ask(next)) = told(&known, most) else {
            panic!("{most} wasn't asked for");
        };
        assert_eq!(next.solve(), Solve::Missed);
        near(next.movements[3], [0.0, most, 0.0], 1e-14);
        near(next.movements[5], [0.0, 0.0, -most / 2.0], 1e-14);
        near(next.movements[4], [0.0; 3], 0.0);
        assert_eq!(next.loads, deck.loads_of(&next.movements).unwrap());
        for again in [0.0299, -0.0299, 0.0301, -0.0301, 25.0] {
            let strayed = match told(&next, again * most) {
                Ok(Told::Near(strayed)) if again.abs() < 0.03 => strayed,
                Ok(Told::Far(strayed)) if again.abs() > 0.03 => strayed,
                told => panic!("{again} of {most} came to {told:?}"),
            };
            let missed = most.abs() / 8.0;
            assert!((strayed.missed / missed - 1.0).abs() < 1e-8, "{strayed:?}");
            assert!((strayed.again / again.abs() - 1.0).abs() < 1e-8);
        }
    }
    // Nothing missed is nothing to ask for.
    let Ok(Told::Near(strayed)) = told(&known, 0.0) else {
        panic!("nothing was asked for");
    };
    assert_eq!((strayed.missed, strayed.again), (0.0, 0.0));
}

/// The layered bar, fixed at one end and pulled at the other.
fn pulled(thin: f64) -> Case {
    let mut case = Case::new(layered(thin, |at| at));
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 100.0, [100.0, 0.0, 0.0]);
    case
}

/// The bar is 101.0 mm across its corners, so past 10,000 of its layer where that's under 0.0101
/// mm. Then, and only then, the solver is asked for the known answer and for what it missed of it,
/// once each: the loads of the first move the bar as one, along what isn't held, and those of the
/// other bring back what the first was off by. And a layer in a stout bar is no neck, however thin.
#[test]
fn a_part_with_a_hair_in_it_is_asked_for_a_known_answer_and_what_it_missed() {
    for (thin, asked) in [(0.0102, false), (0.01, true), (0.0001, true)] {
        let case = pulled(thin);
        assert_eq!(case.mesh.long() > ASKED_PAST, asked);
        let Run { solves, ended } = run(&case, sound);
        let solved = ended.unwrap();
        assert_eq!(
            (solved.solves, solves.len()),
            (2, 2 + 2 * usize::from(asked))
        );
        assert_eq!(solved.strayed.is_some(), asked);
        let Some(Strayed { missed, again }) = solved.strayed else {
            continue;
        };
        assert!(missed > 0.0 && missed < 1e-6, "{missed:e}");
        assert!(again > 0.0 && again < 1e-6, "{again:e}");
        let farthest = solves[0].moved.iter().map(|by| norm(*by));
        let farthest = farthest.fold(0.0, f64::max);
        let known = Known::new(&case.deck(), farthest).unwrap().movements;
        let most = missed * farthest;
        for (node, moved) in solves[2].moved.iter().enumerate() {
            let left = std::array::from_fn(|axis| solves[1].moved[node][axis] - known[node][axis]);
            near(*moved, left, 1.001 * again * most);
        }
        // Of the far corner, 50 along, 5 across, and 5 up from the middle.
        let far = node(&case, [100.0, 10.0, 10.0 + thin]);
        let turned = [0.0, 45.0, -45.0].map(|by| farthest * (1.0 + by / 50.497_5));
        near(solves[1].moved[far], turned, 1e-3 * farthest);
        // It's no part of what's given: the bar goes out by 100 × 100 ÷ 210,000, or a little
        // under for its end that can't draw in.
        assert!((solved.movements[far][0] / 0.047_619 - 1.0).abs() < 0.02);
    }
}

/// The solve numbered `at` is given `times` its load.
fn given(at: usize, times: f64) -> impl Fn(usize, &mut [[f64; 3]]) {
    move |solve, forces| {
        for force in forces.iter_mut().filter(|_| solve == at) {
            *force = force.map(|part| times * part);
        }
    }
}

/// The most that any of `solves` misses its own load by.
fn reads(solves: &[Took]) -> f64 {
    let reads = solves.iter().map(|Took { deck, moved, .. }| {
        let worked = work(&deck.mesh, deck.material, moved).unwrap();
        left(deck, moved, &worked).unwrap().reads()
    });
    reads.fold(0.0, f64::max)
}

/// Each of the two is held to its loads as any solve is. Given a little too much, one is told by
/// its name once the solver is near enough: a hundred-thousandth too much of what it missed, and
/// it misses that much of it again. Given twice as much, which is more than rounding can have it
/// miss, it's told there and then.
#[test]
fn a_known_answer_to_another_load_is_a_fault() {
    for ((spoiled, times), solves, solve, words) in [
        ((2, 1.0 + 1e-10), 3, Solve::Known, "the known movement"),
        ((2, 2.0), 2, Solve::Known, "the known movement"),
        (
            (3, 1.0 + 1e-5),
            3,
            Solve::Missed,
            "what it missed of the known movement",
        ),
    ] {
        let run = run(&pulled(0.0001), given(spoiled, times));
        assert_eq!(run.solves.len(), solves);
        let reads = reads(&run.solves);
        assert_eq!(reads > 1000.0, times == 2.0, "{reads}");
        let fault = run.ended.unwrap_err();
        let Fault::Unbalanced { solve: at, of, .. } = &fault else {
            panic!("{fault:?}");
        };
        assert_eq!((*at, *of), (solve, Missed::Load));
        let error = fault.error("y0000001", "y0000001 \"Bracket\"");
        let words = format!("the solver's answer to {words} doesn't balance what it was given");
        assert!(error.message().contains(&words), "{error}");
        assert_eq!(error.suggestion(), Some(REPORT));
    }
}

/// A solve of the study's that misses its own load by what rounding can is a fault once the solver
/// is near enough to the known answer. It's asked for that then, by the two solves told here, if
/// it hasn't been: it has where the bar's layer is thin, ahead of the study's second. One that
/// misses it by more is a fault there and then, and so is one that moves nothing.
#[test]
fn a_solve_that_misses_its_load_is_a_fault_once_the_solver_has_done_a_known_answer() {
    let strip = || strip([100.0, 10.0, 0.05], 20, 0.001);
    for (case, (at, times), solve, asked) in [
        (pulled(0.1), (1, 1.0 + 1e-11), 1, 2),
        (pulled(0.1), (2, 1.0 + 1e-9), 2, 2),
        (strip(), (1, 2.0), 1, 2),
        (strip(), (3, 1.01), 3, 2),
        (pulled(0.01), (1, 1.0 + 1e-11), 1, 2),
        (pulled(0.01), (4, 1.0 + 1e-8), 2, 0),
        (pulled(0.1), (1, 1.0 + 1e-9), 1, 0),
        (pulled(0.1), (2, 1.0 + 1e-8), 2, 0),
        (strip(), (3, 2.0), 3, 0),
        (pulled(0.01), (1, 1.0 + 1e-9), 1, 0),
        (pulled(0.1), (1, 0.0), 1, 0),
    ] {
        let run = run(&case, given(at, times));
        assert_eq!(run.solves.len(), at + asked, "{at} given {times:?}");
        // It's asked for once, ahead of it or after.
        let past = asked == 0 && at != 4;
        let reads = reads(&run.solves);
        assert_eq!(reads > 1000.0, past, "{reads}");
        let fault = run.ended.unwrap_err();
        let Fault::Unbalanced { solve: told, .. } = fault else {
            panic!("{fault:?}");
        };
        assert_eq!(told, Solve::Study(solve));
    }
}

/// Rounding can have a solve miss its load by 1,000 times what it's worth, and by no more. A fault
/// says how many times 16 it was.
#[test]
fn what_no_rounding_leaves_is_past_a_thousand() {
    for (times, past) in [(1.0, false), (62.5, false), (62.6, true), (f64::NAN, true)] {
        let fault = Fault::Unbalanced {
            solve: Solve::Study(1),
            misses: 1,
            of: Missed::Load,
            times,
            node: 0,
            along: [1.0, 0.0, 0.0],
            by: times,
            may: 1.0,
        };
        assert_eq!(fault.past_rounding(), past, "{times}");
    }
    assert!(!Fault::Uncorrected { misses: 1 }.past_rounding());
}

/// A stout bar whose every deck has 10⁻⁸ N too much at a corner, as a mistake in how it's written
/// would put there. The first solve could have missed that by rounding. What was missed of the
/// known answer is next to nothing, so there the same 10⁻⁸ N is more than all of what's asked for:
/// the solver misses it all again, and it's no less a fault for that.
#[test]
fn a_little_too_much_in_every_deck_is_a_fault() {
    let case = pulled(0.1);
    let far = node(&case, [100.0, 10.0, 10.1]);
    let run = run(&case, |_, forces| forces[far][1] += 1e-8);
    let first = reads(&run.solves[..1]);
    assert!((16.0..1000.0).contains(&first), "{first}");
    assert_eq!(run.solves.len(), 3);
    let Err(Fault::Unbalanced { solve, node, .. }) = run.ended else {
        panic!("{:?}", run.ended);
    };
    assert_eq!((solve, node), (Solve::Study(1), far));
}

/// Two wedges 40 mm long and 10 wide, each 20 deep at its far end, whose edges a web `long` and
/// `thin` joins.
fn hinged(long: f64, thin: f64) -> Meshed {
    let mut mesh = whole([3, 1, 1], |[x, y, z]| {
        // On a cell's middle too, so what's put there is moved to its edge's below.
        let (along, deep) = match (x * 6.0).round() {
            0.0 => (0.0, 20.0),
            2.0 => (40.0, thin),
            4.0 => (40.0 + long, thin),
            6.0 => (80.0 + long, 20.0),
            _ => (0.0, 0.0),
        };
        [along, 10.0 * y, deep * (z - 0.5)]
    });
    let edges = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]];
    for has in &mesh.elements {
        for (ends, middle) in edges.into_iter().zip(&has[4..]) {
            let [a, b] = ends.map(|end| mesh.nodes[has[end] as usize]);
            mesh.nodes[*middle as usize] = std::array::from_fn(|axis| (a[axis] + b[axis]) / 2.0);
        }
    }
    mesh
}

/// What a study of that comes to, its web 10 mm long, the one wedge's end fixed and 1 N down on the
/// other's.
fn hung(thin: f64) -> Result<Outcome, Stopped> {
    let meshed = hinged(10.0, thin);
    let mut case = Case::new(Mesh::new(meshed.nodes.clone(), meshed.elements.clone()).unwrap());
    case.fix([1.0, 0.0, 0.0], 0.0);
    let solver = Reads::new(&case.deck());
    let down = Load::Force(ForceLoad {
        faces: vec![2],
        newtons: 1.0,
        share: Share::Each,
        along: Along::Direction([0.0, 0.0, 1.0]),
        reversed: true,
    });
    let run = studied(
        &sides([90.0, 10.0, 20.0], |at| at),
        &sides_of_a_block(),
        &[Fixture::Fixed(vec![1])],
        &[down],
        |study| study.run(&Meshes::new(Ok(meshed)), &solver),
    );
    run.map(|(_, outcome)| outcome)
}

/// The web of 0.0001 mm holds the far wedge by its bending, some 2 × 10⁻⁸ N mm a radian, and
/// rounding in the wedges by more. So the solver leaves it behind when it's asked to move them as
/// one. One 200 times as thick is given, and isn't thin enough to be asked.
///
/// The thinnest wall is where a wedge meets the web: an element there rises 10 mm in 40, so it's
/// 4 ÷ √17 as high as the web is thick. The one named has two corners at the wedge's far end,
/// 10 mm down, and two at the web's middle, three of the four at 10 across.
#[test]
fn a_piece_that_hangs_by_a_hair_is_refused_with_where_it_does() {
    assert_eq!(hung(0.02).unwrap().solved.strayed, None);

    let (stopped, log) = logged(|| hung(0.0001));
    let Err(Stopped::Reading(error)) = stopped else {
        panic!("{stopped:?}");
    };
    assert_eq!(error.code(), ErrorCode::InvalidResult);
    let asked = "y0000001 \"Bracket under load\": the arithmetic can't carry this solve: asked to move the part as one piece, the solver missed some of the movement, and asked for exactly what it missed, it missed ";
    let again = error.message().strip_prefix(asked).unwrap();
    let so = "% of that again. Each correction leaves that share of what's wrong, and an answer is given only where it's 3% or less";
    let again = again.strip_suffix(so).unwrap().replace(',', "");
    assert!(again.parse::<f64>().unwrap() > 95.0, "{again}");
    assert_eq!(
        error.suggestion(),
        Some(
            "most often this comes of two pieces of the body joined by a wall or a neck far thinner than either. The thinnest wall here is 0.000097 mm thick, near (20, 7.5, -5): thicken it, or take it away. If the body has no such joint, it may be a fault in Silico: report it with the deck, which export writes"
        )
    );
    assert_eq!(
        error.elements(),
        ["p0000001.pad.Face5", "p0000001.pad.Face6"]
    );
    // Both were asked before the answer was corrected, and what they came to is in the log.
    let [.., first, second, came, _] = &log[..] else {
        panic!("{log:#?}");
    };
    for asked in [first, second] {
        assert!(asked.contains("asked for a known answer"), "{log:#?}");
        assert!(
            said(asked, "left").parse::<f64>().unwrap() < 16.0,
            "{asked}"
        );
    }
    assert!(said(came, "again").parse::<f64>().unwrap() > 0.95, "{came}");
}

/// Two blocks 40 × 20 mm and 40 high, side by side, joined by a leaf `long` across, `thin` thick, and
/// as high as they are, whose bending is all that keeps the far one from turning about it. The near
/// one stands on what's fixed, and both are squeezed by 100 MPa top and bottom, which nothing in the
/// leaf has to carry: at a Poisson's ratio of 0, each place moves by its height × 100 ÷ 210,000
/// down and no other way. `set` puts it where a test wants it.
fn on_a_leaf(long: f64, thin: f64, set: impl Fn([f64; 3]) -> [f64; 3]) -> (Case, Vec<[f64; 3]>) {
    let (x, z) = (
        [0.0, 40.0, 40.0 + long, 80.0 + long],
        [0.0, 10.0, 10.0 + thin, 20.0],
    );
    let mesh = |set: &dyn Fn([f64; 3]) -> [f64; 3]| {
        block_of(
            [3, 1, 3],
            |[x, _, z]| x != 1 || z == 1,
            |at| set([between(&x, at[0]), 40.0 * at[1], between(&z, at[2])]),
        )
    };
    let mut case = Case::new(mesh(&set));
    case.material.poisson = Proportion::from_billionths(0);
    let [along, up] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].map(&set);
    case.fix(up, 0.0);
    let nodes = case.mesh.nodes();
    let near = |node: &u32| dot(nodes[*node as usize], along) < 40.0 + long / 4.0;
    case.held.retain(|node, _| near(node));
    case.fixtures[0].nodes.retain(near);
    case.load(up, 0.0, up.map(|part| 100.0 * part));
    case.load(up, 40.0, up.map(|part| -100.0 * part));
    let moved = mesh(&|at| at)
        .nodes()
        .iter()
        .map(|[_, y, _]| set([0.0, -y * 100.0 / 210_000.0, 0.0]))
        .collect();
    (case, moved)
}

/// The most any node of `movements` is off `by_hand`, as a share of the most it moves.
fn off(movements: &[[f64; 3]], by_hand: &[[f64; 3]]) -> f64 {
    let farthest = by_hand.iter().map(|by| norm(*by)).fold(0.0, f64::max);
    let apart = movements.iter().zip(by_hand);
    let apart = apart.map(|(by, hand)| norm(sub(*by, *hand)));
    apart.fold(0.0, f64::max) / farthest
}

/// What the solver misses at first is a sum of roundings of either sign. Here it's under 1% of how
/// far the part moves, and the far block is lost all the same: the first solve has it 4.5% of that
/// off, and the solver misses all of what it's asked for again.
#[test]
fn a_hair_is_told_however_little_was_missed_at_first() {
    let (case, by_hand) = on_a_leaf(0.5, 0.000_36, turned);
    let run = run(&case, sound);
    let first = off(&run.solves[0].moved, &by_hand);
    assert!(first > 0.04, "{first:e}");
    let Err(Fault::Strayed { strayed, .. }) = run.ended else {
        panic!("{:?}", run.ended);
    };
    let Strayed { missed, again } = strayed;
    assert!(missed < 0.01, "{missed}");
    assert!(again > 0.95, "{again}");
}

/// Rounding's hold on what's lost can be more of a load than any solve should miss, and that's no
/// fault of the solver's: whichever solve it is, the part is refused for the hair, and how much it
/// was is told. Past what any rounding holds, it's a fault all the same.
#[test]
fn a_solve_that_misses_its_load_is_no_fault_of_a_part_with_a_hair_in_it() {
    let (case, _) = on_a_leaf(0.5, 0.000_1, turned);
    for (spoiled, times) in [(1, 1.0 + 1e-10), (2, 1.0 + 1e-10), (3, 1.0001)] {
        let run = run(&case, given(spoiled, times));
        assert_eq!(run.solves.len(), 3);
        let most = reads(&run.solves);
        assert!((16.0..1000.0).contains(&most), "{most}");
        let Err(Fault::Strayed { strayed, reads }) = run.ended else {
            panic!("{:?}", run.ended);
        };
        assert!(strayed.again > 0.95, "{strayed:?}");
        assert_eq!(reads, most);
    }
    let run = run(&case, given(3, 1.5));
    let Err(Fault::Unbalanced { solve, .. }) = run.ended else {
        panic!("{:?}", run.ended);
    };
    assert_eq!(solve, Solve::Missed);
}

/// 0.008 mm thick and a tenth as long, the leaf is a joint like any other: the far block is
/// first solved wrong by 0.05% of how far the part moves, and one correction puts it right.
#[test]
fn a_stout_block_on_a_leaf_is_given() {
    let (case, by_hand) = on_a_leaf(0.05, 0.008, turned);
    let run = run(&case, sound);
    let first = off(&run.solves[0].moved, &by_hand);
    assert!(first > 1e-4, "{first:e}");
    let solved = run.ended.unwrap();
    let off = off(&solved.movements, &by_hand);
    assert!(off < 1e-5, "{off:e}");
    let Strayed { again, .. } = solved.strayed.unwrap();
    assert!(again < 0.005, "{again}");
}
