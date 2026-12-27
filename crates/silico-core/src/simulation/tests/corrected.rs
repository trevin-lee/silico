//! A study solved again for what its answer misses (docs/design/simulation.md, section 7.4),
//! every way that ends, by the tests' own [`Direct`].

use std::sync::{Arc, Mutex};

use super::super::balance::{allowed, judged, left, slips};
use super::super::element::work;
use super::super::fault::{MEND, REPORT, THIN};
use super::super::solves::{Change, MOST_CHANGE};
use super::super::*;
use super::block::{Case, block_of, nearest};
use super::body::{near, sides};
use super::direct::{Direct, Reads};
use super::judged::turned;
use super::meshed::{sides_of_a_block, whole};
use super::road::{Meshes, studied};
use crate::ErrorCode;
use crate::static_study::StaticStudy;

/// One solve that a study took: its deck, the loads it was asked for before they were written,
/// and its answer.
pub(super) struct Took {
    pub deck: Deck,
    pub asked: Vec<[f64; 3]>,
    pub moved: Vec<[f64; 3]>,
}

/// A study's solves, and how it ended.
pub(super) struct Run {
    pub solves: Vec<Took>,
    pub ended: Result<Solved, Fault>,
}

/// Runs `case` by a solver that does each solve, from 1, once `spoil` has been at its load.
pub(super) fn run(case: &Case, spoil: impl Fn(usize, &mut [[f64; 3]])) -> Run {
    run_moved(case, spoil, sound)
}

/// The same, `slide` at each solve's movements besides.
fn run_moved(
    case: &Case,
    spoil: impl Fn(usize, &mut [[f64; 3]]),
    slide: impl Fn(usize, &mut [[f64; 3]]),
) -> Run {
    let deck = case.deck();
    let direct = Direct::new(&deck);
    let mut solves: Vec<Took> = Vec::new();
    let mut solve = |deck: Deck, asked: &[[f64; 3]]| {
        let mut forces = deck.forces.clone();
        spoil(solves.len() + 1, &mut forces);
        let mut moved = direct.moved(&forces);
        slide(solves.len() + 1, &mut moved);
        solves.push(Took {
            deck: deck.clone(),
            asked: asked.to_vec(),
            moved: moved.clone(),
        });
        (deck, moved)
    };
    let (deck, moved) = solve(deck, &case.forces);
    let mut judged = Judged::first(deck, moved);
    let ended = loop {
        let so_far = match judged {
            Ok(Judged::Again(so_far)) => so_far,
            Ok(Judged::Given(solved)) => break Ok(solved),
            Err(fault) => break Err(fault),
        };
        let mut again = case.clone();
        again.loads.clear();
        again.forces = nearest(so_far.loads());
        let (deck, moved) = solve(again.deck(), &again.forces);
        judged = so_far.and(&deck, &moved);
    };
    Run { solves, ended }
}

/// A place along `lines`, which are evenly apart in a block's cells.
pub(super) fn between(lines: &[f64], at: f64) -> f64 {
    let at = at * (lines.len() - 1) as f64;
    let from = (at as usize).min(lines.len() - 2);
    lines[from] + (at - from as f64) * (lines[from + 1] - lines[from])
}

/// A strip of steel 100 mm long and 10 wide, `thin` thick, out of the middle of a block 20 ×
/// 30 × 20 that's fixed at its back; and `newtons` down on the strip's end.
fn strip_out_of_a_block(thin: f64, cells: usize, newtons: f64) -> Case {
    let mut x = vec![0.0];
    x.extend((0..=cells).map(|n| 20.0 + 100.0 * n as f64 / cells as f64));
    let (y, z) = (
        [0.0, 10.0, 20.0, 30.0],
        [0.0, 10.0, 10.0 + thin, 20.0 + thin],
    );
    let mesh = block_of(
        [cells + 1, 3, 3],
        |[x, y, z]| x == 0 || (y, z) == (1, 1),
        |at| [between(&x, at[0]), between(&y, at[1]), between(&z, at[2])],
    );
    let mut case = Case::new(mesh);
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 120.0, [0.0, 0.0, -newtons / (10.0 * thin)]);
    case
}

/// A strip of steel by itself, fixed at one end, and `newtons` down on its other.
fn strip([long, wide, thin]: [f64; 3], cells: usize, newtons: f64) -> Case {
    let mesh = block_of(
        [cells, 1, 1],
        |_| true,
        |[x, y, z]| [long * x, wide * y, thin * z],
    );
    let mut case = Case::new(mesh);
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], long, [0.0, 0.0, -newtons / (wide * thin)]);
    case
}

/// The mesh of a bar 100 × 10 × 10 with a layer of elements `thin` thick through its middle:
/// stout, and long for its thinnest element. `set` puts it where a test wants it.
fn layered(thin: f64, set: impl Fn([f64; 3]) -> [f64; 3]) -> Mesh {
    let z = [0.0, 5.0, 5.0 + thin, 10.0 + thin];
    block_of(
        [5, 1, 3],
        |_| true,
        |[x, y, at]| set([100.0 * x, 10.0 * y, between(&z, at)]),
    )
}

/// The layered bar, fixed at one end and pulled at the other.
fn pulled(thin: f64) -> Case {
    let mut case = Case::new(layered(thin, |at| at));
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 100.0, [100.0, 0.0, 0.0]);
    case
}

pub(super) fn sound(_: usize, _: &mut [[f64; 3]]) {}

/// The strip out of a block at 0.2 mm, 0.05, and 0.015. What these tests say the harness has was
/// worked from their own solver's answers by the one that measured the rule (section 7.4 of
/// docs/design/simulation.md), which is Python's and isn't in this repository.
const GIVEN_AT_TWO: f64 = 0.2;
const GIVEN_AT_THREE: f64 = 0.05;
const NEVER_SETTLED: f64 = 0.015;

/// The node at `at`.
pub(super) fn node(case: &Case, at: [f64; 3]) -> usize {
    let mut nodes = case.mesh.nodes().iter();
    nodes.position(|node| *node == at).unwrap()
}

/// To three digits.
#[track_caller]
pub(super) fn alike(got: f64, harness: f64) {
    assert!(
        ((got - harness) / harness).abs() < 5e-4,
        "{got:e} and not {harness:e}"
    );
}

/// What `f` does, and each line it logs at the usual level.
pub(super) fn logged<T>(f: impl FnOnce() -> T) -> (T, Vec<String>) {
    #[derive(Clone, Default)]
    struct Log(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for Log {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let log = Log::default();
    let writer = log.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_ansi(false)
        .without_time()
        .with_writer(move || writer.clone())
        .finish();
    let done = tracing::subscriber::with_default(subscriber, f);
    let lines = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    (done, lines.lines().map(str::to_string).collect())
}

/// What a line of the log gives as `name`.
#[track_caller]
pub(super) fn said<'a>(line: &'a str, name: &str) -> &'a str {
    let name = format!(" {name}=");
    let (_, after) = line
        .split_once(&name)
        .unwrap_or_else(|| panic!("no{name} in {line}"));
    after.split(' ').next().unwrap()
}

/// The strip's end goes down by 238 mm by hand, and what its forces round by reaches the
/// block's nodes, which move by next to nothing. So the block misses by ten times what an answer
/// that's given may, by 0.01 of what a direct solve can leave, and by next to nothing once it's
/// corrected.
#[test]
fn what_a_limp_strip_leaves_in_its_block_is_put_right_and_no_fault() {
    let case = strip_out_of_a_block(GIVEN_AT_TWO, 5, 1.0);
    let (run, log) = logged(|| run(&case, sound));
    let solved = run.ended.unwrap();
    assert_eq!(solved.solves, 2);
    alike(solved.last_correction, 7.116_19e-6);
    alike(solved.balance.first, 161.2);
    assert!(solved.balance.missed < 1.0, "{:?}", solved.balance);
    let sum = |node: usize| {
        std::array::from_fn(|axis| {
            run.solves[0].moved[node][axis] + run.solves[1].moved[node][axis]
        })
    };
    let nodes = 0..case.mesh.nodes().len();
    assert_eq!(solved.movements, nodes.map(sum).collect::<Vec<_>>());

    // The first solve, by both measures; the second against its own load; and what that made.
    let [first, second, sum] = &log[..] else {
        panic!("{log:#?}");
    };
    for line in &log {
        assert!(line.starts_with(" INFO"), "{line}");
    }
    let number = |line: &str, name: &str| said(line, name).parse::<f64>().unwrap();
    assert_eq!(said(first, "solve"), "1");
    assert_eq!(number(first, "reads"), solved.balance.first);
    assert_eq!(said(first, "allowed_by"), "Usual");
    assert!(number(first, "left") < 0.5, "{first}");
    assert_eq!(said(second, "solve"), "2");
    assert!(number(second, "left") < 0.5, "{second}");
    assert_eq!(said(sum, "solve"), "2");
    alike(number(sum, "movement"), 6.638_63e-6);
    alike(number(sum, "stress"), 7.116_19e-6);
    assert_eq!(number(sum, "reads"), solved.balance.missed);
    assert_eq!(said(sum, "allowed_by"), "Own");
}

/// By hand, F L³ ÷ (3 E I) + 6 F L ÷ (5 G A) less the mesh's own share of it, h² ÷ (4 L²): a
/// strip 3,333 times as long as thick, at a Poisson's ratio of 0, whose held end resists nothing
/// that leaves out. As first solved it's 0.7% off, and corrected once 5 × 10⁻⁵, 150 times less.
/// So what it's off by once it's corrected twice, 9 × 10⁻⁶, is what else the mesh does.
#[test]
fn a_thin_strip_corrected_twice_bends_as_it_does_by_hand() {
    let (case, by_hand) = even_strip();
    let run = run(&case, sound);
    let end = node(&case, [100.0, 5.0, 0.015]);
    let mut moved = 0.0;
    let off: Vec<_> = (run.solves.iter())
        .map(|solve| {
            moved += solve.moved[end][2];
            (moved / by_hand - 1.0).abs()
        })
        .collect();
    let solved = run.ended.unwrap();
    assert_eq!(solved.movements[end][2], moved);
    let [first, second, third] = off[..] else {
        panic!("{off:?}");
    };
    assert!(first > 5e-3 && second > 4e-5 && third < 2e-5, "{off:?}");
    assert_eq!(solved.solves, 3);
    // Bent and not sheared, it moves by what it's stressed by: the last correction is as large
    // a share of both.
    let last = (run.solves[2].moved[end][2] / moved).abs();
    assert!(
        (solved.last_correction / last - 1.0).abs() < 0.1,
        "{last:e}"
    );
}

/// That strip, 100 × 10 × 0.03 with 0.001 N down on its end, and how far that moves by hand.
fn even_strip() -> (Case, f64) {
    let ([long, wide, thin], cells, newtons) = ([100.0, 10.0, 0.03], 20, 0.001);
    let mut case = strip([long, wide, thin], cells, newtons);
    case.material.poisson = Proportion::from_billionths(0);
    let bent = newtons * long * long * long / (3.0 * 210_000.0 * wide * thin * thin * thin / 12.0);
    let sheared = 6.0 * newtons * long / (5.0 * 105_000.0 * wide * thin);
    let mesh = 1.0 / (4.0 * (cells * cells) as f64);
    (case, -(bent + sheared) * (1.0 - mesh))
}

/// Thinner than arithmetic can carry: the harness has the second correction at 0.153 of the
/// answer.
#[test]
fn an_answer_that_never_settles_is_rounding() {
    let run = run(&strip_out_of_a_block(NEVER_SETTLED, 5, 1.0), sound);
    let fault = run.ended.unwrap_err();
    let Fault::Unsettled { change } = fault else {
        panic!("{fault:?}");
    };
    alike(change, 0.153_189);
    assert_eq!(run.solves.len(), 3);
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket\": the arithmetic can't carry this solve: after two corrections its answer is still changing by 15%, and Silico gives none that changes by more than 0.1%"
    );
    assert_eq!(error.suggestion(), Some(MEND));
}

/// The third solve is given 10⁻¹⁰ N on the block that isn't there. It's a hundredth of what a
/// direct solve can leave, and 100 times what the block's own forces may miss by in an answer.
#[test]
fn an_answer_that_settles_where_it_doesnt_balance_is_either() {
    let case = strip_out_of_a_block(GIVEN_AT_THREE, 5, 1.0);
    let top = node(&case, [10.0, 15.0, 20.05]);
    let spoiled = |push: f64| {
        run(&case, |solve, forces| {
            if solve == 3 {
                forces[top][2] += push;
            }
        })
    };
    let solved = spoiled(0.0).ended.unwrap();
    assert_eq!(solved.solves, 3);
    assert!(solved.last_correction < MOST_CHANGE, "{solved:?}");
    let fault = spoiled(1e-10).ended.unwrap_err();
    assert_eq!(fault, Fault::Uncorrected { misses: 1 });
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket\": the arithmetic can't carry this solve: corrected twice, 1 component still misses by more than Silico allows for rounding"
    );
    assert_eq!(error.suggestion(), Some(MEND));
}

/// A strip 0.1 mm thick is given at two. Its second solve is given 10⁻¹⁰ N on the block too, which
/// that solve could have left. The correction is still small enough to be given by, but the sum
/// reads 166 of the 16 it may. The third takes the push back, and that's given.
#[test]
fn an_answer_that_settles_out_of_balance_is_corrected_once_more() {
    let case = strip_out_of_a_block(0.1, 5, 1.0);
    let top = node(&case, [10.0, 15.0, 20.1]);
    let pushed = |push: f64| {
        logged(|| {
            run(&case, |solve, forces| {
                if solve == 2 {
                    forces[top][2] += push;
                }
            })
        })
    };
    let (sound, _) = pushed(0.0);
    assert_eq!(sound.ended.unwrap().solves, 2);
    let (run, log) = pushed(1e-10);
    let second = &log[2];
    for share in ["movement", "stress"] {
        assert!(said(second, share).parse::<f64>().unwrap() < MOST_CHANGE);
    }
    assert!(
        said(second, "reads").parse::<f64>().unwrap() > 16.0,
        "{second}"
    );
    let solved = run.ended.unwrap();
    assert_eq!(solved.solves, 3);
    assert!(solved.balance.missed < 16.0, "{:?}", solved.balance);
}

/// The second deck is given twice the load it should have. The harness has 301 directions over, the
/// worst by 910.43 times: at the 212th node, 1.8647 × 10⁻⁵ N where a direct solve can leave
/// 2.0481 × 10⁻⁸.
#[test]
fn a_later_solve_of_another_load_is_a_fault() {
    let case = strip_out_of_a_block(GIVEN_AT_TWO, 5, 1.0);
    let run = run(&case, |solve, forces| {
        if solve == 2 {
            for force in forces {
                *force = force.map(|part| 2.0 * part);
            }
        }
    });
    let error = run.ended.unwrap_err();
    let error = error.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket\": the solver's answer to the second solve doesn't balance what it was given: 301 components miss by more than Silico allows for rounding, the worst by 910 times that"
    );
    assert_eq!(
        error.cause(),
        Some(
            "node 212 misses the load it was given by 1.9e-5 N along (0, 0, 1), and Silico allows 2e-8 N there"
        )
    );
    assert_eq!(error.suggestion(), Some(REPORT));
}

/// A bar pulled by 10,000 N whose first deck is short of 8 × 10⁻⁹ N at one node. That's under
/// 10⁻¹² of the load, so by the balance it may be given: the harness reads 4.022 of 16. A direct
/// solve can't leave it: by its 1.5982 × 10⁻⁹ N, which is √k's there times the whole body's, and
/// not 16 times what the node's own sums round by, it reads 80.06.
#[test]
fn a_force_only_the_whole_bodys_rounding_tells_is_refused() {
    let case = pulled(0.02);
    let short = node(&case, [60.0, 0.0, 10.02]);
    let run = run(&case, |solve, forces| {
        if solve == 1 {
            forces[short][1] -= 8e-9;
        }
    });
    let [Took { deck, moved, .. }] = &run.solves[..] else {
        panic!("{} solves", run.solves.len());
    };
    let worked = work(&deck.mesh, deck.material, moved).unwrap();
    let (allowed, _) = allowed(deck, &worked);
    let (misses, _) = judged(deck, &allowed, &worked.internal);
    alike(misses.reads(), 4.022);
    alike(left(deck, moved, &worked).unwrap().reads(), 80.06);
    let fault = run.ended.unwrap_err();
    let Fault::Unbalanced { node, may, .. } = fault else {
        panic!("{fault:?}");
    };
    assert_eq!(node, short);
    alike(may, 1.5982e-9);
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket\": the solver's answer to the first solve doesn't balance what it was given: 1 component misses by more than Silico allows for rounding, the worst by 5 times that"
    );
    assert_eq!(
        error.cause(),
        Some(
            "node 133 misses the load it was given by 8e-9 N along (0, 1, 0), and Silico allows 1.6e-9 N there"
        )
    );
}

/// The solve numbered `at` is given `times` its load.
pub(super) fn given(at: usize, times: f64) -> impl Fn(usize, &mut [[f64; 3]]) {
    move |solve, forces| {
        for force in forces.iter_mut().filter(|_| solve == at) {
            *force = force.map(|part| times * part);
        }
    }
}

/// The most that any of `solves` misses its own load by.
pub(super) fn reads(solves: &[Took]) -> f64 {
    let reads = solves.iter().map(|Took { deck, moved, .. }| {
        let worked = work(&deck.mesh, deck.material, moved).unwrap();
        left(deck, moved, &worked).unwrap().reads()
    });
    reads.fold(0.0, f64::max)
}

/// Whichever solve misses its own load by more than Silico allows is the study's last. How much it
/// was says whether rounding can have done it: up to 1,000, where 16 passes, it may have, and the
/// study is refused in words that take no side. Past that it's told as a fault, and so is a solve
/// that moves nothing.
#[test]
fn a_solve_that_misses_its_load_is_the_last() {
    let strip = || strip([100.0, 10.0, 0.05], 20, 0.001);
    for (case, (at, times), rounding) in [
        (pulled(0.1), (1, 1.0 + 1e-11), true),
        (pulled(0.1), (2, 1.0 + 1e-9), true),
        (strip(), (1, 2.0), true),
        (strip(), (3, 1.01), true),
        (pulled(0.01), (1, 1.0 + 1e-11), true),
        (pulled(0.01), (2, 1.0 + 1e-8), true),
        (pulled(0.1), (1, 1.0 + 1e-9), false),
        (pulled(0.1), (2, 1.0 + 1e-8), false),
        (strip(), (3, 2.0), false),
        (pulled(0.01), (1, 1.0 + 1e-9), false),
        (pulled(0.1), (1, 0.0), false),
    ] {
        let run = run(&case, given(at, times));
        assert_eq!(run.solves.len(), at, "{at} given {times:?}");
        let reads = reads(&run.solves);
        assert!(reads > 16.0, "{reads}");
        assert_eq!(reads <= 1000.0, rounding, "{reads}");
        let fault = run.ended.unwrap_err();
        let Fault::Unbalanced { solve, times, .. } = fault else {
            panic!("{fault:?}");
        };
        // What's told is the most that any of its solves read.
        assert_eq!((solve as usize, 16.0 * times), (at, reads));
        let error = fault.error("y0000001", "y0000001 \"Bracket\"");
        assert_eq!(error.code(), ErrorCode::InvalidResult);
        let advice = if rounding { THIN } else { REPORT };
        assert_eq!(error.suggestion(), Some(advice));
    }
}

/// A stout bar whose every deck has 10⁻⁸ N too much at a corner, as a mistake in how it's written
/// would put there. Rounding could have the first solve miss that, so it isn't told as a fault,
/// and no answer is given.
#[test]
fn a_little_too_much_in_every_deck_is_refused() {
    let case = pulled(0.1);
    let far = node(&case, [100.0, 10.0, 10.1]);
    let run = run(&case, |_, forces| forces[far][1] += 1e-8);
    let reads = reads(&run.solves);
    assert!((16.0..1000.0).contains(&reads), "{reads}");
    assert_eq!(run.solves.len(), 1);
    let fault = run.ended.unwrap_err();
    let Fault::Unbalanced { node, .. } = fault else {
        panic!("{fault:?}");
    };
    assert_eq!(node, far);
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(error.suggestion(), Some(THIN));
}

/// The 10⁻⁸ N on the block a strip is cut from is a twentieth of what a direct solve can leave
/// there. The first deck leaves it out, as one that dropped a kind of load would. The correction
/// puts it back, and the balance keeps what the first answer read: the harness has 10,110 of 16.
#[test]
fn what_the_first_deck_left_out_is_put_back() {
    let mut case = strip_out_of_a_block(1.0, 5, 1.0);
    let without = case.deck().forces;
    case.load([0.0, 0.0, 1.0], 21.0, [0.0, 0.0, -1e-8 / 600.0]);
    let run = run(&case, |solve, forces| {
        if solve == 1 {
            forces.copy_from_slice(&without);
        }
    });
    let solved = run.ended.unwrap();
    assert_eq!(solved.solves, 2);
    alike(solved.last_correction, 1.162_48e-8);
    alike(solved.balance.first, 10_110.0);
    assert!(solved.balance.missed < 16.0, "{:?}", solved.balance);
    // The load's own nodes push back with all of it that isn't on the held back.
    let on_top = |forces: &[[f64; 3]]| {
        let nodes = case.mesh.nodes().iter().zip(forces);
        let on = nodes.filter(|(at, _)| at[0] > 0.0 && at[2] == 21.0);
        on.map(|(_, force)| force[2]).sum::<f64>()
    };
    let (load, given) = (on_top(&case.forces), on_top(&solved.internal));
    assert!(load < -5e-9, "{load:e}");
    assert!((given / load - 1.0).abs() < 1e-3, "{given:e} of {load:e} N");
}

/// The last correction may be a thousandth of the movement and of the stress, and of neither a
/// bit more.
#[test]
fn an_answer_has_settled_where_both_shares_are_small() {
    let settled = |movement, stress| Change { movement, stress }.settled();
    assert_eq!(MOST_CHANGE, 0.001);
    assert!(settled(0.001, 0.001));
    assert!(!settled(0.001_f64.next_up(), 0.0));
    assert!(!settled(0.0, 0.001_f64.next_up()));
}

/// A bar whose load is all on its held end doesn't move, and that misses nothing. So there's
/// nothing to solve again.
#[test]
fn an_answer_that_misses_nothing_is_given_as_it_is() {
    let mut case = Case::new(layered(0.0001, |at| at));
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 0.0, [5.0, -7.0, 3.0]);
    let run = run(&case, sound);
    let solved = run.ended.unwrap();
    assert_eq!(solved.solves, 1);
    assert_eq!(solved.last_correction, 0.0);
    assert!(solved.movements.iter().all(|by| *by == [0.0; 3]));
}

/// The bar turned, on three rollers that no axis is along, and pulled along itself.
fn on_slanted_rollers(thin: f64) -> Case {
    let mut case = Case::new(layered(thin, turned));
    let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(turned);
    for side in [x, y, z] {
        case.roll(side, 0.0);
    }
    case.load(x, 100.0, x.map(|along| 100.0 * along));
    case
}

/// A slanted roller's rows are kept to a few roundings in each solve, and the most of any of them
/// is what's told, whether it's the first's or the second's.
#[test]
fn what_slips_the_most_in_any_solve_is_told() {
    for (thin, most) in [(0.014, 0), (0.02, 1)] {
        let run = run(&on_slanted_rollers(thin), sound);
        let reads = run
            .solves
            .iter()
            .map(|of| slips(&of.deck, &of.moved).reads());
        let reads: Vec<_> = reads.collect();
        assert_eq!(reads.len(), 2);
        assert!(reads[most] > reads[1 - most], "{reads:?}");
        assert_eq!(run.ended.unwrap().balance.slipped, reads[most]);
    }
}

/// The second solve takes the whole bar a millionth of a millimetre off a roller, which nothing
/// about its forces shows.
#[test]
fn a_later_solve_that_slips_is_a_fault() {
    let off = turned([1e-6, 0.0, 0.0]);
    let run = run_moved(&on_slanted_rollers(0.02), sound, |solve, moved| {
        if solve == 2 {
            for by in moved {
                *by = std::array::from_fn(|axis| by[axis] + off[axis]);
            }
        }
    });
    let fault = run.ended.unwrap_err();
    let Fault::Unbalanced { solve, of, .. } = fault else {
        panic!("{fault:?}");
    };
    assert_eq!((solve, of), (2, Missed::Hold));
}

/// The even strip as a study: its solver is given three decks, the second and third of them
/// for what the answer so far misses, and it moves as it does by hand. The log's last line says
/// that it was answered.
#[test]
fn a_study_is_solved_again_by_the_decks_it_writes() {
    let (case, by_hand) = even_strip();
    let solver = Reads::new(&case.deck());
    let size = [100.0, 10.0, 0.03];
    let place = |at: [f64; 3]| std::array::from_fn(|axis| size[axis] * at[axis]);
    let mesher = Meshes::new(Ok(whole([20, 1, 1], place)));
    let push = Load::Force(ForceLoad {
        faces: vec![2],
        newtons: 0.001,
        share: Share::Each,
        along: Along::Direction([0.0, 0.0, 1.0]),
        reversed: true,
    });
    let (run, log) = logged(|| {
        studied(
            &sides(size, |at| at),
            &sides_of_a_block(),
            &[Fixture::Fixed(vec![1])],
            &[push],
            |study| {
                let material = case.material;
                StaticStudy { material, ..study }.run(&mesher, &solver)
            },
        )
    });
    let (_, outcome) = run.unwrap();
    let last = log.last().unwrap();
    assert!(last.contains("a study was answered"), "{last}");
    assert_eq!(said(last, "solves"), "3");
    let correction = said(last, "last_correction").parse::<f64>().unwrap();
    assert_eq!(correction, outcome.solved.last_correction);
    let [first, second, third] = &solver.asked.lock().unwrap()[..] else {
        panic!("not three solves");
    };
    assert!(first.contains("\n** Load 1: force\n"), "{first}");
    // Only their loads are others.
    let before = |deck: &str| {
        let (before, _) = deck.split_once("*CLOAD").unwrap();
        before.to_string()
    };
    assert_eq!(before(second), before(third));
    for again in [second, third] {
        assert!(!again.contains("** Load"), "{again}");
    }
    assert_eq!(outcome.solved.solves, 3);
    let end = node(&case, [100.0, 5.0, 0.015]);
    let off = outcome.solved.movements[end][2] / by_hand - 1.0;
    assert!(off.abs() < 2e-5, "{off:e}");
    near(outcome.reactions.fixtures[0].force, [0.0, 0.0, 0.001], 5e-9);
}

/// A cube of 10 mm whose elements at the face that's held are a micron thick, pulled by
/// 10⁻⁹¹ N. What its answer misses is so small that its exponent takes five of the 20 characters
/// a number may have, and 13 digits are left it. The solver answers to those, and misses them by
/// next to nothing; and the doubles they were written from by enough for a fault.
#[test]
fn a_later_solve_is_held_to_its_loads_as_its_deck_has_them() {
    let x = [0.0, 0.001, 10.0];
    let mesh = block_of(
        [2, 2, 2],
        |_| true,
        |[along, y, z]| [between(&x, along), 10.0 * y, 10.0 * z],
    );
    let mut case = Case::new(mesh);
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load(
        [1.0, 0.0, 0.0],
        10.0,
        [1.027_492_914_801_082_6e-93, 0.0, 0.0],
    );
    let run = run(&case, sound);
    assert_eq!(run.ended.unwrap().solves, 2);
    let Took { deck, asked, moved } = run.solves.last().unwrap();
    let worked = work(&deck.mesh, deck.material, moved).unwrap();
    assert!(left(deck, moved, &worked).unwrap().reads() < 0.5);
    let mut unwritten = deck.clone();
    unwritten.forces.clone_from(asked);
    let unwritten = left(&unwritten, moved, &worked).unwrap();
    assert!(unwritten.over > 0, "{}", unwritten.reads());
}
