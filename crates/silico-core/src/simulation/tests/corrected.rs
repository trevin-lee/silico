//! A study solved again for what its answer misses (docs/design/simulation.md, section 7.4),
//! every way that ends. A direct solver of the tests' own is in `ccx`'s place: it factors in
//! doubles too, so a thin part's answer comes out of it as spoiled.

use std::sync::{Arc, Mutex};

use silico_protocol::Blob;
use silico_protocol::vec3::dot;

use super::super::balance::{allowed, each_free, judged, left, slips};
use super::super::element::work;
use super::super::fault::{MEND, REPORT};
use super::super::solves::{Change, MOST_CHANGE};
use super::super::*;
use super::block::{Case, block_of};
use super::body::{near, sides};
use super::judged::turned;
use super::meshed::{sides_of_a_block, whole};
use super::road::{Meshes, moved, studied};
use crate::Error;
use crate::simulation_worker::{Solver, SolverOutput, Solving, StopSolve};
use crate::static_study::StaticStudy;

/// A deck's stiffness over what it leaves free, factored: L, by rows, whose product with
/// itself turned over it is.
struct Direct {
    nodes: usize,
    free: Vec<(usize, [f64; 3])>,
    factor: Vec<Vec<f64>>,
    /// The first column of each row that isn't 0.
    first: Vec<usize>,
}

impl Direct {
    fn new(deck: &Deck) -> Self {
        let nodes = deck.mesh.nodes().len();
        let mut free = Vec::new();
        each_free(deck, |node, along| free.push((node, along)));
        let mut of = vec![Vec::new(); nodes];
        for (row, (node, _)) in free.iter().enumerate() {
            of[*node].push(row);
        }
        let mut factor: Vec<_> = (0..free.len()).map(|row| vec![0.0; row + 1]).collect();
        let mut first: Vec<_> = (0..free.len()).collect();
        // Each element by itself, moved at one node in one direction at a time.
        for has in deck.mesh.elements() {
            let has = has.map(|node| node as usize);
            let places = has.map(|node| deck.mesh.nodes()[node]).to_vec();
            let numbers = std::array::from_fn(|k| k as u32);
            let alone = Mesh::new(places, vec![numbers]).unwrap();
            for (k, node) in has.into_iter().enumerate() {
                for &column in &of[node] {
                    let mut moved = vec![[0.0; 3]; 10];
                    moved[k] = free[column].1;
                    let forces = work(&alone, deck.material, &moved).unwrap().internal;
                    for (force, node) in forces.into_iter().zip(has) {
                        for &row in of[node].iter().filter(|row| **row >= column) {
                            factor[row][column] += dot(free[row].1, force);
                            first[row] = first[row].min(column);
                        }
                    }
                }
            }
        }
        for row in 0..factor.len() {
            let (above, below) = factor.split_at_mut(row);
            let own = &mut below[0];
            for column in first[row]..row {
                let from = first[row].max(first[column]);
                let gone = along(&own[from..column], &above[column][from..column]);
                own[column] = (own[column] - gone) / above[column][column];
            }
            let gone = along(&own[first[row]..row], &own[first[row]..row]);
            own[row] = f64::sqrt(own[row] - gone);
        }
        Self {
            nodes,
            free,
            factor,
            first,
        }
    }

    /// How far these forces move each node.
    fn moved(&self, forces: &[[f64; 3]]) -> Vec<[f64; 3]> {
        let load = self
            .free
            .iter()
            .map(|(node, along)| dot(*along, forces[*node]));
        let mut by: Vec<_> = load.collect();
        for row in 0..by.len() {
            let has = &self.factor[row][self.first[row]..row];
            by[row] = (by[row] - along(has, &by[self.first[row]..row])) / self.factor[row][row];
        }
        for row in (0..by.len()).rev() {
            by[row] /= self.factor[row][row];
            for column in self.first[row]..row {
                by[column] -= self.factor[row][column] * by[row];
            }
        }
        let mut moved = vec![[0.0; 3]; self.nodes];
        for ((node, along), by) in self.free.iter().zip(by) {
            for axis in 0..3 {
                moved[*node][axis] += along[axis] * by;
            }
        }
        moved
    }
}

fn along(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// One of a study's solves: its deck, the loads it was asked for before they were written, and
/// its answer.
struct Solve {
    deck: Deck,
    asked: Vec<[f64; 3]>,
    moved: Vec<[f64; 3]>,
}

/// A study's solves, and how it ended.
struct Run {
    solves: Vec<Solve>,
    ended: Result<Solved, Fault>,
}

/// Runs `case` by a solver that does each solve, from 1, once `spoil` has been at its load.
fn run(case: &Case, spoil: impl Fn(usize, &mut [[f64; 3]])) -> Run {
    let deck = case.deck();
    let direct = Direct::new(&deck);
    let mut solves: Vec<Solve> = Vec::new();
    let mut solve = |deck: Deck, asked: &[[f64; 3]]| {
        let mut forces = deck.forces.clone();
        spoil(solves.len() + 1, &mut forces);
        let moved = direct.moved(&forces);
        solves.push(Solve {
            deck: deck.clone(),
            asked: asked.to_vec(),
            moved: moved.clone(),
        });
        (deck, moved)
    };
    let (deck, moved) = solve(deck, &case.forces);
    let mut judged = Judged::first(deck, moved);
    let ended = loop {
        let doubted = match judged {
            Ok(Judged::Doubted(doubted)) => doubted,
            Ok(Judged::Given(solved)) => break Ok(solved),
            Err(fault) => break Err(fault),
        };
        let mut again = case.clone();
        again.loads.clear();
        again.forces = doubted.missed().to_vec();
        let (deck, moved) = solve(again.deck(), &again.forces);
        judged = doubted.corrected(&deck, &moved);
    };
    Run { solves, ended }
}

/// A place along `lines`, which are evenly apart in a block's cells.
fn between(lines: &[f64], at: f64) -> f64 {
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

fn sound(_: usize, _: &mut [[f64; 3]]) {}

/// The strip out of a block at 0.2 mm, 0.05, and 0.01. What these tests say the harness has was
/// worked from their own solver's answers by the one that measured the rule (section 7.4 of
/// docs/design/simulation.md), which is Python's and isn't in this repository.
const GIVEN_AT_TWO: f64 = 0.2;
const GIVEN_AT_THREE: f64 = 0.05;
const NEVER_SETTLED: f64 = 0.01;

/// The node at `at`.
fn node(case: &Case, at: [f64; 3]) -> usize {
    let mut nodes = case.mesh.nodes().iter();
    nodes.position(|node| *node == at).unwrap()
}

/// To three digits.
#[track_caller]
fn alike(got: f64, harness: f64) {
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
fn said<'a>(line: &'a str, name: &str) -> &'a str {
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
fn what_a_limp_strip_leaves_in_its_block_is_a_doubt_and_no_fault() {
    let case = strip_out_of_a_block(GIVEN_AT_TWO, 5, 1.0);
    let (run, log) = logged(|| run(&case, sound));
    let solved = run.ended.unwrap();
    let doubt = Doubt {
        far: true,
        long: false,
        balance: true,
    };
    assert_eq!((solved.doubt, solved.solves), (doubt, 2));
    alike(solved.corrected, 7.116_19e-6);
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
    alike(number(first, "reads"), 161.2);
    assert_eq!(said(first, "allowed_by"), "Usual");
    alike(number(first, "far"), 8.574e-5);
    alike(number(first, "long"), 626.784);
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
    let doubt = Doubt {
        far: true,
        long: true,
        balance: false,
    };
    assert_eq!((solved.doubt, solved.solves), (doubt, 3));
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

/// Ten times thinner than what it can carry: the harness has the second correction at 0.205 of
/// the answer.
#[test]
fn an_answer_that_never_settles_is_rounding() {
    let run = run(&strip_out_of_a_block(NEVER_SETTLED, 5, 1.0), sound);
    let fault = run.ended.unwrap_err();
    let Fault::Unsettled { change } = fault else {
        panic!("{fault:?}");
    };
    alike(change, 0.205_327);
    assert_eq!(run.solves.len(), 3);
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket\": the arithmetic can't carry this solve: after two corrections its answer is still changing by 21%, and Silico answers to 0.1%"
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
    alike(solved.corrected, 0.013_005_8);
    let fault = spoiled(1e-10).ended.unwrap_err();
    assert_eq!(fault, Fault::Uncorrected { misses: 1 });
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert_eq!(
        error.message(),
        "y0000001 \"Bracket\": the arithmetic can't carry this solve: corrected twice, 1 component still misses by more than Silico allows for rounding"
    );
    assert_eq!(error.suggestion(), Some(MEND));
}

/// The second deck is given twice the load it should have, on a part whose first answer is only
/// in doubt. The harness has 301 directions over, the worst by 910.43 times: at the 212th node,
/// 1.8647 × 10⁻⁵ N where a direct solve can leave 2.0481 × 10⁻⁸.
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
        "y0000001 \"Bracket\": the solver's answer to the second solve doesn't balance what it was given: 301 components miss by more than a direct solve's rounding can leave, the worst by 910 times that"
    );
    assert_eq!(
        error.cause(),
        Some(
            "node 212 misses the load it was given by 1.9e-5 N along (0, 0, 1), and a direct solve's rounding can leave 2e-8 N there"
        )
    );
    assert_eq!(error.suggestion(), Some(REPORT));
}

/// A bar pulled by 10,000 N whose first deck is short of 8 × 10⁻⁹ N at one node. That's under
/// 10⁻¹² of the load, so by the balance it may be given: the harness reads 4.022 of 16. A direct
/// solve can't leave it: by its 1.5982 × 10⁻⁹ N, which is √k's there times the whole body's, and
/// not 16 times what the node's own sums round by, it reads 80.06.
#[test]
fn a_force_only_the_whole_bodys_rounding_tells_is_a_fault() {
    let mut case = Case::new(layered(0.02, |at| at));
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 100.0, [100.0, 0.0, 0.0]);
    let short = node(&case, [60.0, 0.0, 10.02]);
    let run = run(&case, |solve, forces| {
        if solve == 1 {
            forces[short][1] -= 8e-9;
        }
    });
    let [Solve { deck, moved, .. }] = &run.solves[..] else {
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
        "y0000001 \"Bracket\": the solver's answer to the first solve doesn't balance what it was given: 1 component misses by more than a direct solve's rounding can leave, the worst by 5 times that"
    );
    assert_eq!(
        error.cause(),
        Some(
            "node 133 misses the load it was given by 8e-9 N along (0, 1, 0), and a direct solve's rounding can leave 1.6e-9 N there"
        )
    );
}

/// A strip 1 mm thick is neither long nor far, and the 10⁻⁸ N on the block it's cut from is a
/// twentieth of what a direct solve can leave there. The first deck leaves it out, as one that
/// dropped a kind of load would. The harness reads 10,110 of 16 by the balance; and the
/// correction puts it back.
#[test]
fn a_doubt_the_balance_alone_raises_is_told() {
    let mut case = strip_out_of_a_block(1.0, 5, 1.0);
    let without = case.deck().forces;
    case.load([0.0, 0.0, 1.0], 21.0, [0.0, 0.0, -1e-8 / 600.0]);
    let (run, log) = logged(|| {
        run(&case, |solve, forces| {
            if solve == 1 {
                forces.copy_from_slice(&without);
            }
        })
    });
    let solved = run.ended.unwrap();
    let doubt = Doubt {
        far: false,
        long: false,
        balance: true,
    };
    assert_eq!((solved.doubt, solved.solves), (doubt, 2));
    alike(solved.corrected, 1.162_48e-8);
    // The load's own nodes push back with all of it that isn't on the held back.
    let on_top = |forces: &[[f64; 3]]| {
        let nodes = case.mesh.nodes().iter().zip(forces);
        let on = nodes.filter(|(at, _)| at[0] > 0.0 && at[2] == 21.0);
        on.map(|(_, force)| force[2]).sum::<f64>()
    };
    let (load, given) = (on_top(&case.forces), on_top(&solved.internal));
    assert!(load < -5e-9, "{load:e}");
    assert!((given / load - 1.0).abs() < 1e-3, "{given:e} of {load:e} N");
    let warned: Vec<_> = log.iter().filter(|line| line.contains("WARN")).collect();
    let [warned] = warned[..] else {
        panic!("{log:#?}");
    };
    assert!(warned.starts_with(" WARN"), "{warned}");
    alike(said(warned, "reads").parse().unwrap(), 10_110.0);
    assert!(
        warned.contains("a study's first solve doesn't balance"),
        "{warned}"
    );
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

/// A strip whose load is all on its held end is as long for its thinnest element as it ever
/// was, and its answer, that nothing moves, misses nothing. So there's nothing to solve again.
#[test]
fn an_answer_in_doubt_that_misses_nothing_is_given() {
    let mut case = strip([100.0, 10.0, 0.03], 5, 0.0);
    case.load([1.0, 0.0, 0.0], 0.0, [5.0, -7.0, 3.0]);
    let run = run(&case, sound);
    let solved = run.ended.unwrap();
    let doubt = Doubt {
        far: false,
        long: true,
        balance: false,
    };
    assert_eq!((solved.doubt, solved.solves), (doubt, 1));
    assert_eq!(solved.corrected, 0.0);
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
    for (thin, most) in [(0.01, 0), (0.02, 1)] {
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
    let run = run(&on_slanted_rollers(0.02), sound);
    let [first, second] = &run.solves[..] else {
        panic!("{} solves", run.solves.len());
    };
    let judged = Judged::first(first.deck.clone(), first.moved.clone()).unwrap();
    let Judged::Doubted(doubted) = judged else {
        panic!("no doubt");
    };
    let off = turned([1e-6, 0.0, 0.0]);
    let slid = |by: &[f64; 3]| std::array::from_fn(|axis| by[axis] + off[axis]);
    let slid: Vec<_> = second.moved.iter().map(slid).collect();
    let fault = doubted.corrected(&second.deck, &slid).unwrap_err();
    let Fault::Unbalanced { solve, of, .. } = fault else {
        panic!("{fault:?}");
    };
    assert_eq!((solve, of), (2, Missed::Hold));
}

/// A solver that takes its loads from the deck's own text, as `ccx` does, and keeps each deck.
struct Reads {
    mesh: Mesh,
    direct: Direct,
    asked: Mutex<Vec<String>>,
}

impl Solver for Reads {
    fn solve_deck(
        &self,
        deck: Blob,
        _: Solving<'_>,
        _: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error> {
        let text = String::from_utf8(deck.as_bytes().to_vec()).unwrap();
        let mut forces = vec![[0.0; 3]; self.mesh.nodes().len()];
        let (_, loads) = text.split_once("*CLOAD\n").unwrap();
        for line in loads.lines().take_while(|line| !line.starts_with('*')) {
            let mut parts = line.split(',');
            let [node, axis, force] = std::array::from_fn(|_| parts.next().unwrap());
            let [node, axis] = [node, axis].map(|number| number.parse::<usize>().unwrap());
            forces[node - 1][axis - 1] = force.parse().unwrap();
        }
        self.asked.lock().unwrap().push(text);
        Ok(moved(&self.mesh, &self.direct.moved(&forces)))
    }
}

/// The even strip as a study: its solver is given three decks, the second and third of them
/// for what the answer so far misses, and it moves as it does by hand. The log's last line says
/// that it was answered.
#[test]
fn a_study_in_doubt_is_solved_again_by_the_decks_it_writes() {
    let (case, by_hand) = even_strip();
    let solver = Reads {
        mesh: case.mesh.clone(),
        direct: Direct::new(&case.deck()),
        asked: Mutex::default(),
    };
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
    let corrected = said(last, "corrected").parse::<f64>().unwrap();
    assert_eq!(corrected, outcome.solved.corrected);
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
/// a number may have, and 13 digits are left it. The solver answers to those, and against them
/// the harness reads 0.13; and against the double they were written from 25.57, a fault.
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
    let solved = run.ended.unwrap();
    let doubt = Doubt {
        far: false,
        long: true,
        balance: false,
    };
    assert_eq!((solved.doubt, solved.solves), (doubt, 2));
    let Solve { deck, asked, moved } = &run.solves[1];
    let worked = work(&deck.mesh, deck.material, moved).unwrap();
    assert!(left(deck, moved, &worked).unwrap().reads() < 0.5);
    let mut unwritten = deck.clone();
    unwritten.forces.clone_from(asked);
    let unwritten = left(&unwritten, moved, &worked).unwrap();
    alike(unwritten.reads(), 25.57);
    assert!(unwritten.over > 0);
}
