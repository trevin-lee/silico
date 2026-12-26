//! What an answer may miss its loads by, and what's doubted of it (docs/design/simulation.md,
//! section 7.4), on movements known by a formula: a straight bar's, pulled evenly. What's then
//! solved again is corrected.rs's.

use silico_protocol::vec3::norm;

use super::super::balance::{allowed, judged, left, slips, unbalanced};
use super::super::doubt::{far, long};
use super::super::element::{Worked, work};
use super::super::*;
use super::block::{Case, SAID, block, recorded};

/// A turn of 30° about (1, 2, 2) ÷ 3, so no axis stays one: Rodrigues' formula, with a cosine
/// of √3 ÷ 2 and a sine of a half.
pub(super) fn turned(at: [f64; 3]) -> [f64; 3] {
    let k = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
    let (cosine, sine) = (3.0_f64.sqrt() / 2.0, 0.5);
    let along = silico_protocol::vec3::dot(k, at) * (1.0 - cosine);
    let across = cross(k, at);
    std::array::from_fn(|axis| at[axis] * cosine + across[axis] * sine + k[axis] * along)
}

/// A bar 100 × 10 × 10 on three rollers, pulled along itself by 100 MPa, and how each place
/// moves: out by px ÷ E along it and in by νp ÷ E across it. `set` puts the whole thing where
/// a test wants it.
pub(super) fn pulled(set: impl Fn([f64; 3]) -> [f64; 3]) -> (Case, Vec<[f64; 3]>) {
    let mesh = block([5, 1, 1], |[u, v, w]| set([100.0 * u, 10.0 * v, 10.0 * w]));
    let mut case = Case::new(mesh);
    let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(&set);
    for side in [x, y, z] {
        case.roll(side, 0.0);
    }
    case.load(x, 100.0, x.map(|along| 100.0 * along));
    let straight = block([5, 1, 1], |[u, v, w]| [100.0 * u, 10.0 * v, 10.0 * w]);
    let moved = straight.nodes().iter().map(|&[x, y, z]| {
        let strain = 100.0 / 210_000.0;
        set([strain * x, -0.3 * strain * y, -0.3 * strain * z])
    });
    (case, moved.collect())
}

/// What `ccx`'s first answer to `deck` comes to, where it moves the nodes by `movements`.
pub(super) fn first(deck: &Deck, by: &[[f64; 3]]) -> Result<Judged, Fault> {
    let results = recorded(deck, by);
    let answer = Answer {
        exit: 0,
        said: SAID,
        results: Some(&results),
    };
    Judged::first(deck.clone(), movements(deck, &answer)?)
}

/// The same where there's no doubt of it.
pub(super) fn answered(deck: &Deck, by: &[[f64; 3]]) -> Result<Solved, Fault> {
    first(deck, by).map(|judged| match judged {
        Judged::Given(solved) => {
            assert_eq!((solved.doubt, solved.solves), (Doubt::default(), 1));
            solved
        }
        Judged::Doubted(doubted) => panic!("{doubted:?}"),
    })
}

/// What an answer that's given may miss by, kept or not: the worst load and the worst hold as
/// a `Balance` has them, and the load on what's free.
fn kept(deck: &Deck, by: &[[f64; 3]], worked: &Worked) -> Result<[f64; 3], Fault> {
    let (allowed, loaded) = allowed(deck, worked);
    let (misses, _) = judged(deck, &allowed, &worked.internal);
    let slips = slips(deck, by);
    unbalanced(1, &misses, &slips)?;
    Ok([misses.reads(), slips.reads(), loaded])
}

/// How long the bar is for its thinnest element. Its box is √(100² + 10² + 10²) across. Its
/// elements' corners go along a cell's 20, 10, and 10 mm in turn, so each has a volume of
/// 1000 ÷ 3 mm³. One that goes along the 20 first has a face with that on one side and the
/// other two's diagonal on the next, 100 √2 mm², and so a height of 3 V over it, 10 ÷ √2: the
/// least there is.
const BAR_LONG: f64 = 14.282_856_857_085_7;

/// 100 MPa along the bar and nothing else, in every element; its free end out by
/// 100 × 100 ÷ 210,000 mm; and 10,000 N on its end.
#[test]
fn a_bar_pulled_evenly_balances() {
    let (case, moved) = pulled(|at| at);
    let solve = answered(&case.deck(), &moved).unwrap();
    assert_eq!(solve.movements, moved);
    for stress in &solve.stress {
        for (got, by_hand) in stress.mean.iter().zip([100.0, 0.0, 0.0, 0.0, 0.0, 0.0]) {
            assert!((got - by_hand).abs() < 1e-10, "{:?}", stress.mean);
        }
        assert!((stress.least - 100.0).abs() < 1e-10);
        assert!((stress.greatest - 100.0).abs() < 1e-10);
    }
    // What the fixtures push with is the load, the other way.
    let along: f64 = solve
        .internal
        .iter()
        .zip(&case.forces)
        .map(|(internal, force)| internal[0] - force[0])
        .sum();
    assert!((along + 10_000.0).abs() < 1e-8, "{along}");
    let Balance {
        far,
        long,
        loaded,
        missed,
        slipped,
    } = solve.balance;
    assert!((loaded - 10_000.0).abs() < 1e-8, "{loaded}");
    assert!(far > 0.0 && far < 1e-12, "{far}");
    assert!((long - BAR_LONG).abs() < 1e-12, "{long}");
    assert!(missed > 0.0 && missed < 4.0, "{missed}");
    assert_eq!(slipped, 0.0);
}

/// The same bar turned, so every roller is an equation of three components, every node on two
/// has two, and no direction the balance is judged along is an axis.
#[test]
fn a_bar_on_slanted_rollers_balances_too() {
    let (case, moved) = pulled(turned);
    let deck = case.deck();
    assert!(deck.text.contains("*EQUATION\n3\n") || deck.text.contains("*EQUATION\n2\n"));
    let solve = answered(&deck, &moved).unwrap();
    assert!((solve.balance.loaded - 10_000.0).abs() < 1e-8);
    assert!(solve.balance.missed < 4.0, "{}", solve.balance.missed);
    assert!(solve.balance.slipped > 0.0 && solve.balance.slipped < 4.0);
    for stress in &solve.stress {
        assert!((von_mises(&stress.mean) - 100.0).abs() < 1e-10);
    }
    let total = solve.internal.iter().zip(&case.forces).fold(
        [0.0; 3],
        |total: [f64; 3], (internal, force)| {
            std::array::from_fn(|axis| total[axis] + internal[axis] - force[axis])
        },
    );
    assert!((norm(total) - 10_000.0).abs() < 1e-8, "{total:?}");
}

/// No size is taken for small or large. A part 2³⁰ times as big, or as small, under the same
/// pressures has the same stresses, the same worst miss, and as much to doubt, to the bit,
/// since times a power of 2 nothing rounds otherwise. So has one of a modulus 2³⁰ times as great, which moves by
/// that much less.
#[test]
fn a_part_of_any_size_or_stiffness_is_judged_alike() {
    let (case, moved) = pulled(turned);
    let judged = |size: f64, stiffness: f64| {
        let mut deck = case.deck();
        for at in &mut deck.mesh.nodes {
            *at = at.map(|part| part * size);
        }
        for force in &mut deck.forces {
            *force = force.map(|part| part * size * size);
        }
        deck.material.lambda *= stiffness;
        deck.material.mu *= stiffness;
        let moved: Vec<_> = moved
            .iter()
            .map(|by| by.map(|part| part * size / stiffness))
            .collect();
        let worked = work(&deck.mesh, deck.material, &moved).unwrap();
        let [missed, slipped, loaded] = kept(&deck, &moved, &worked).unwrap();
        let ratios = [
            missed,
            slipped,
            loaded / (size * size),
            far(&deck, &moved, &worked),
            long(&deck.mesh),
            left(&deck, &moved, &worked).unwrap().reads(),
        ];
        (worked.stress, ratios)
    };
    let as_it_is = judged(1.0, 1.0);
    let many = (1_u64 << 30) as f64;
    for (size, stiffness) in [
        (many, 1.0),
        (1.0 / many, 1.0),
        (1.0, many),
        (many, 1.0 / many),
    ] {
        assert!(
            judged(size, stiffness) == as_it_is,
            "{size:e}, {stiffness:e}"
        );
    }
}

/// A part in a million, on a part this stout, is thousands of roundings: a load that isn't
/// the core's, a modulus that isn't, and the turned bar's. The two facets on the bar's end
/// have five midnodes. Along the axes each misses one way; turned, the three that are free
/// miss all three ways, and the two on a roller both of theirs.
#[test]
fn a_load_or_a_modulus_off_by_a_millionth_doesnt_balance() {
    for (set, missing) in [((|at| at) as fn(_) -> _, 5), (turned, 13)] {
        let (case, moved) = pulled(set);
        let off = 1.0 + 1e-6;
        let mut heavier = case.clone();
        for force in &mut heavier.forces {
            *force = force.map(|part| part * off);
        }
        let mut stiffer = case.clone();
        stiffer.material.pascals = 210_000_210_000;
        for case in [heavier, stiffer] {
            let fault = answered(&case.deck(), &moved).unwrap_err();
            let Fault::Unbalanced {
                misses, of, times, ..
            } = fault
            else {
                panic!("{fault:?}");
            };
            assert_eq!((misses, of), (missing, Missed::Load));
            assert!(times > 60.0, "{times}");
        }
    }
}

/// The bar pushed together by as much as the load pulls it apart: every force is as large as
/// its load and the other way, so each misses by twice it.
#[test]
fn movements_the_other_way_dont_balance() {
    for (set, missing) in [((|at| at) as fn(_) -> _, 5), (turned, 13)] {
        let (case, moved) = pulled(set);
        let back: Vec<_> = moved.iter().map(|by| by.map(|part| -part)).collect();
        let fault = answered(&case.deck(), &back).unwrap_err();
        let Fault::Unbalanced { misses, times, .. } = fault else {
            panic!("{fault:?}");
        };
        assert_eq!(misses, missing);
        assert!(times > 1e8, "{times}");
    }
}

/// A node held along a direction has to have stayed there: each row of each bar's rollers
/// slipped by a millionth of a millimetre, on an axis and at a slant, is a miss of its own.
#[test]
fn a_row_that_isnt_kept_is_a_miss() {
    for set in [|at| at, turned] {
        let (case, moved) = pulled(set);
        let deck = case.deck();
        let worked = work(&deck.mesh, deck.material, &moved).unwrap();
        assert!(kept(&deck, &moved, &worked).is_ok());
        for row in &deck.rows {
            // The component a row settles is in no other row of its node.
            let mut slipped = moved.clone();
            slipped[row.node as usize][row.settles] += 1e-6;
            // Judged against the forces of the movement that was right, so the row alone
            // misses.
            let Err(Fault::Unbalanced {
                misses,
                of,
                node,
                along,
                ..
            }) = kept(&deck, &slipped, &worked)
            else {
                panic!("{row:?} was let slip");
            };
            assert_eq!((misses, of), (1, Missed::Hold));
            assert_eq!((node, along), (row.node as usize, row.along));
        }
    }
}

/// A body that slid off a roller, of 11 × 3 nodes, isn't where it's held, whatever its forces
/// look like. By 1 mm they still balance, and there's nothing to doubt of it. By 10¹⁰ its
/// strain is lost in the last digits of its movement, and there is.
#[test]
fn a_body_that_slid_off_its_roller_is_a_fault_in_doubt_or_not() {
    for (slid, in_doubt) in [(1.0, false), (1e10, true)] {
        let (case, mut moved) = pulled(|at| at);
        for by in &mut moved {
            by[1] += slid;
        }
        let deck = case.deck();
        let worked = work(&deck.mesh, deck.material, &moved).unwrap();
        let (allowed, _) = allowed(&deck, &worked);
        let (loads, _) = judged(&deck, &allowed, &worked.internal);
        let doubt = Doubt::new(
            far(&deck, &moved, &worked),
            long(&deck.mesh),
            loads.over > 0,
        );
        assert_eq!(doubt.is_raised(), in_doubt, "{doubt:?}");

        let fault = first(&deck, &moved).unwrap_err();
        let Fault::Unbalanced {
            solve,
            of,
            misses,
            by,
            ..
        } = fault
        else {
            panic!("{fault:?}");
        };
        assert_eq!((solve, of), (1, Missed::Hold));
        assert!(misses == 33 || in_doubt && misses > 33, "{misses}");
        assert!((by - slid).abs() <= 1e-10 * slid, "{by}");
    }
}

/// Where there's no doubt, an answer is held to the balance alone. The bar's load is 10,000 N,
/// so any force may miss by 10⁻⁸ N of it: one that misses by half that reads 8 of 16, and is
/// given, though a direct solve would have left less than a third of what's missing.
#[test]
fn an_answer_in_no_doubt_isnt_held_to_what_a_solve_can_leave() {
    let (mut case, moved) = pulled(|at| at);
    let mut nodes = case.mesh.nodes().iter();
    let short = nodes.position(|at| *at == [60.0, 10.0, 10.0]).unwrap();
    case.forces[short][1] = 5e-9;
    let deck = case.deck();
    let worked = work(&deck.mesh, deck.material, &moved).unwrap();
    let left = left(&deck, &moved, &worked).unwrap();
    assert_eq!((left.over, left.worst.node), (1, short));
    assert!(left.reads() > 48.0, "{}", left.reads());
    let reads = answered(&deck, &moved).unwrap().balance.missed;
    assert!((reads / 8.0 - 1.0).abs() < 1e-3, "{reads}");
}

/// Loads that all fall on held nodes move nothing, and that balances: 0 is within 0.
#[test]
fn a_solve_of_zeros_under_a_load_that_is_held_passes() {
    let (mut case, moved) = pulled(|at| at);
    case.forces.fill([0.0; 3]);
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 0.0, [5.0, -7.0, 3.0]);
    let still = vec![[0.0; 3]; moved.len()];
    let solve = answered(&case.deck(), &still).unwrap();
    assert_eq!(
        solve.balance,
        Balance {
            long: solve.balance.long,
            ..Balance::default()
        }
    );
    // The same zeros under a load that isn't held are no answer. The end's middle node is on
    // both its facets, each half of it, and so has a third of the load, where 10⁻¹² of it is
    // allowed.
    let (case, _) = pulled(|at| at);
    let deck = case.deck();
    let worked = work(&deck.mesh, deck.material, &still).unwrap();
    let fault = kept(&deck, &still, &worked).unwrap_err();
    let Fault::Unbalanced { times, .. } = fault else {
        panic!("{fault:?}");
    };
    assert!((times / (1e12 / 3.0) - 1.0).abs() < 1e-12, "{times}");
    // Nor does a direct solve leave a load whole: 16 × 2⁻⁵² of it, by the sums of the force.
    let Err(Fault::Unbalanced { times, .. }) = first(&deck, &still) else {
        panic!("zeros were let through");
    };
    assert_eq!(times, 1.0 / (16.0 * EPSILON));
}

/// Three cells in a row that nothing holds, and forces, sizes, and loads made up for the first
/// node: along x, sizes that make a rounding worth 2⁻⁵² N.
fn made(internal: [f64; 3], moving: [f64; 3], shaping: [f64; 3]) -> (Case, Worked) {
    let mesh = block([3, 1, 1], |at| at);
    let still = vec![[0.0; 3]; mesh.nodes().len()];
    let mut worked = work(&mesh, Lame::new(1.0, 0.0), &still).unwrap();
    worked.internal[0] = internal;
    worked.moving[0] = moving;
    worked.shaping[0] = shaping;
    (Case::new(mesh), worked)
}

/// Where a node of [`made`]'s is among them, given how many half cells along it is.
fn half_cells([x, y, z]: [usize; 3]) -> usize {
    9 * x + 3 * y + z
}

const EPSILON: f64 = f64::EPSILON;

/// Each bound at its value and just past it. The numbers are powers of 2 or small whole ones
/// times 2⁻⁵², so nothing here rounds.
#[test]
fn each_bound_is_kept_at_its_value_and_not_past_it() {
    let kept = |case: &Case, moved: [f64; 3], worked: &Worked| {
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[0] = moved;
        kept(&case.deck(), &movements, worked)
    };
    // A miss of 16 times what rounding is worth: 1000 for the movement, 23 for the shape, and 1
    // for the load are 2¹⁰ × 2⁻⁵² N, and so 2¹⁴ × 2⁻⁵² is let through.
    let with = |miss: f64| {
        let (mut case, worked) = made(
            [1.0 + miss * EPSILON, 0.0, 0.0],
            [1000.0, 0.0, 0.0],
            [23.0, 0.0, 0.0],
        );
        case.forces[0] = [1.0, 0.0, 0.0];
        kept(&case, [0.0; 3], &worked)
    };
    assert_eq!(with(16_384.0).unwrap(), [16.0, 0.0, 1.0]);
    assert_eq!(
        with(16_640.0).unwrap_err(),
        Fault::Unbalanced {
            solve: 1,
            misses: 1,
            of: Missed::Load,
            times: 1.015_625,
            node: 0,
            along: [1.0, 0.0, 0.0],
            by: 16_640.0 * EPSILON,
            may: 16_384.0 * EPSILON,
        }
    );
    // A held row, x − y = 0 here: its two products come to 2, so 32 × 2⁻⁵² is let through.
    let with = |slip: f64| {
        let (mut case, worked) = made([0.0; 3], [0.0; 3], [0.0; 3]);
        case.held = [(0, Held::One([1.0, -1.0, 0.0]))].into();
        kept(&case, [1.0 + slip * EPSILON, 1.0, 0.0], &worked)
    };
    let [missed, slipped, _] = with(32.0).unwrap();
    assert!(missed == 0.0 && slipped > 15.0 && slipped <= 16.0);
    assert!(with(33.0).is_err());
    // And the three doubts, each its own.
    let least = Doubt::new(1e-5, 1500.0, false);
    assert_eq!(least, Doubt::default());
    assert!(!least.is_raised() && !least.is_the_balances_alone());
    for (doubt, [far, long, balance]) in [
        (
            Doubt::new(1e-5_f64.next_up(), 1500.0, false),
            [true, false, false],
        ),
        (
            Doubt::new(1e-5, 1500.0_f64.next_up(), false),
            [false, true, false],
        ),
        (Doubt::new(1e-5, 1500.0, true), [false, false, true]),
        (Doubt::new(f64::NAN, 1500.0, true), [true, false, true]),
        (Doubt::new(1e-5, f64::NAN, true), [false, true, true]),
    ] {
        assert_eq!(doubt, Doubt { far, long, balance });
        assert!(doubt.is_raised());
        assert_eq!(doubt.is_the_balances_alone(), balance && !far && !long);
    }
}

/// A solver works each force from those about it, so where a node has next to no rounding of its
/// own, a miss is judged by the mean over an element there. This one has 26 free directions, one
/// of its ten nodes being held every way and another on a roller, and their sizes come to 8 × 26:
/// 206 at the first node, 1 at the second, and 1 at the third, 2⁻¹⁰ of which is the load. The
/// first is judged by its own, the second and a corner that has none by the mean, which is less
/// over each other element they're in, and one two cells along, which has 1 as well and no element
/// with those, by its own.
#[test]
fn a_force_with_little_rounding_of_its_own_has_whats_usual_about_it() {
    let [first, second, third, corner, held, far] = [
        [0, 0, 0],
        [2, 1, 1],
        [1, 0, 1],
        [2, 2, 2],
        [2, 0, 0],
        [6, 1, 1],
    ]
    .map(half_cells);
    let with = |node: usize, miss: f64| {
        let (mut case, mut worked) = made([0.0; 3], [206.0, 0.0, 0.0], [0.0; 3]);
        let has = case.mesh.elements()[3].map(|node| node as usize);
        assert!(
            [first, second, third, corner, held]
                .iter()
                .all(|node| has.contains(node))
        );
        worked.moving[second] = [0.0, 1.0, 0.0];
        worked.moving[far] = [0.0, 1.0, 0.0];
        let load = 1.0 / 1024.0;
        worked.moving[third] = [0.0, 0.0, 1.0 - load];
        case.forces[third] = [0.0, 0.0, load];
        worked.internal[third] = case.forces[third];
        case.held = [
            (held as u32, Held::All),
            (third as u32, Held::One([1.0, 0.0, 0.0])),
        ]
        .into();
        worked.moving[held] = [1e6; 3];
        worked.moving[third][0] = 1e6;
        let along = usize::from(node != first);
        worked.internal[node][along] = miss * EPSILON;
        let still = vec![[0.0; 3]; case.mesh.nodes().len()];
        kept(&case.deck(), &still, &worked)
    };
    for (node, size) in [(first, 206.0), (second, 8.0), (corner, 8.0), (far, 1.0)] {
        assert_eq!(with(node, 16.0 * size).unwrap()[0], 16.0);
        assert_eq!(
            with(node, 16.5 * size).unwrap_err(),
            Fault::Unbalanced {
                solve: 1,
                misses: 1,
                of: Missed::Load,
                times: 1.031_25,
                node,
                along: std::array::from_fn(|axis| {
                    f64::from(axis == usize::from(node != first))
                }),
                by: 16.5 * size * EPSILON,
                may: 16.0 * size * EPSILON,
            }
        );
    }
}

/// However little rounding is worth where a force is, it may miss by 10⁻¹² of the whole load.
/// That adds up the sizes of the nodes' loads, so ones that cancel count: 5 N, which is 3 and
/// 4, and 3 N the other way are 8. What's on a node that's held every way doesn't.
#[test]
fn any_force_may_miss_by_a_little_of_the_whole_load() {
    let with = |miss: f64| {
        let (mut case, mut worked) = made([3.0, 4.0, 0.0], [0.0; 3], [0.0; 3]);
        case.forces[0] = [3.0, 4.0, 0.0];
        case.forces[1] = [-3.0, 0.0, 0.0];
        worked.internal[1] = [-3.0, 0.0, 0.0];
        case.forces[2] = [100.0, 0.0, 0.0];
        case.held = [(2, Held::All)].into();
        worked.internal[3] = [0.0, miss, 0.0];
        let still = vec![[0.0; 3]; case.mesh.nodes().len()];
        kept(&case.deck(), &still, &worked)
    };
    let most = 8.0 * 1e-12;
    assert_eq!(with(most).unwrap()[0], 16.0);
    assert!(with(most.next_up()).is_err());
    assert_eq!(
        with(2.0 * most).unwrap_err(),
        Fault::Unbalanced {
            solve: 1,
            misses: 1,
            of: Missed::Load,
            times: 2.0,
            node: 3,
            along: [0.0, 1.0, 0.0],
            by: 2.0 * most,
            may: most,
        }
    );
}

/// Rounding is measured where the body moves far, whatever is pushed hard elsewhere: each force
/// counts by its node's movement as a share of the farthest. That's 200 mm here, of a node with
/// no load and no rounding. Then 1 N that moves 100 mm counts for a half, and does 50 N mm; 3 N
/// that move 2 do 6, and count for a hundredth; and 8 N that move 1 do 8, and count for half
/// that: 50.1. The last two's sizes, 3 and 16, come to 0.06 and 0.08, and so to 0.1.
#[test]
fn rounding_counts_by_how_far_what_it_pushes_moves() {
    let (mut case, mut worked) = made([0.0; 3], [0.0; 3], [0.0; 3]);
    let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
    movements[1] = [0.0, 0.0, -200.0];
    for (node, force, moved, moving) in [
        (2, 1.0, 100.0, 0.0),
        (3, 3.0, 2.0, 3.0),
        (4, -8.0, -1.0, 16.0),
    ] {
        case.forces[node] = [0.0, force, 0.0];
        worked.moving[node] = [0.0, moving, 0.0];
        movements[node] = [0.0, moved, 0.0];
    }
    // One that stands still may have as much as it will, since it does nothing with it.
    worked.moving[5] = [1e30; 3];
    let share = far(&case.deck(), &movements, &worked) / EPSILON;
    assert!((share / (0.1 / 50.1) - 1.0).abs() < 1e-14, "{share}");
    // The same work the other way is as much.
    for force in &mut case.forces {
        *force = force.map(|part| -part);
    }
    assert_eq!(far(&case.deck(), &movements, &worked) / EPSILON, share);
}

/// Loads that undo each other's work excuse no rounding, and there's a doubt however little
/// there is. Nor is it a number where the forces are past what a double holds, and that's a
/// doubt too. Where nothing moves there's nothing to doubt.
#[test]
fn what_no_load_accounts_for_is_in_doubt() {
    let (mut case, mut worked) = made([0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]);
    let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
    assert_eq!(far(&case.deck(), &movements, &worked), 0.0);
    for (node, push) in [(0, 1.0), (1, -1.0)] {
        case.forces[node] = [push, 0.0, 0.0];
        movements[node] = [1.0, 0.0, 0.0];
    }
    assert_eq!(far(&case.deck(), &movements, &worked), f64::INFINITY);
    worked.moving[0] = [1e200; 3];
    case.forces[0] = [1e200, 0.0, 0.0];
    movements[0] = [1e200, 0.0, 0.0];
    assert!(far(&case.deck(), &movements, &worked).is_nan());
}

/// An answer that moves the bar's far corner by 10¹⁰⁰ mm is told by what misses its load, there
/// or at a node beside it. By 10²⁰⁰ what rounding is worth can't be worked out, and that's said;
/// and of the near one, which is held, no less.
#[test]
fn a_movement_past_what_a_double_can_square_is_a_fault() {
    let with = |at: [f64; 3], by: f64| {
        let (case, mut moved) = pulled(|at| at);
        let mut nodes = case.mesh.nodes().iter();
        moved[nodes.position(|node| *node == at).unwrap()][2] = by;
        let fault = first(&case.deck(), &moved).unwrap_err();
        fault.error("y0000001", "y0000001 \"Bracket\"")
    };
    let far = [100.0, 10.0, 10.0];
    let error = with(far, 1e100);
    assert!(
        error
            .message()
            .contains("doesn't balance what it was given"),
        "{error}"
    );
    for at in [far, [0.0; 3]] {
        let error = with(at, 1e200);
        assert_eq!(
            error.message(),
            "y0000001 \"Bracket\": the solver's answer isn't whole"
        );
        assert_eq!(
            error.cause(),
            Some("it moves nodes farther than a double's square can hold")
        );
    }
}

/// A mesh is as long as its box's diagonal, and as thin as its thinnest element. A cell of
/// 3 × 4 × 12 has a diagonal of 13, and √(3² + 4²) is 5, so of 12 × 4 × 3 ÷ 5 and the like the
/// least height is 3 × 4 ÷ 5. In two cells, 3 × 4 × 3 and 3 × 4 × 1.5, the second's is the least,
/// 3 × 1.5 ÷ √(3² + 1.5²).
#[test]
fn a_mesh_is_as_long_as_its_thinnest_element_makes_it() {
    let cell = block([1, 1, 1], |[x, y, z]| [3.0 * x, 4.0 * y, 12.0 * z]);
    let by_hand = 13.0 / 2.4;
    assert!(
        (long(&cell) / by_hand - 1.0).abs() < 1e-15,
        "{}",
        long(&cell)
    );
    let two = block([1, 1, 2], |[x, y, z]| {
        [
            3.0 * x,
            4.0 * y,
            if z > 0.5 { 3.0 * z } else { 6.0 * z - 1.5 },
        ]
    });
    // 4.5 in z, beside 3 and 4.
    let by_hand = (9.0 + 16.0 + 20.25_f64).sqrt() / (3.0 * 1.5 / 11.25_f64.sqrt());
    assert!((long(&two) / by_hand - 1.0).abs() < 1e-15, "{}", long(&two));
}

/// Whichever of an element's faces is its greatest. A corner of a box of 3 × 4 × 12 cut off is
/// 1 ÷ √(1 ÷ 9 + 1 ÷ 16 + 1 ÷ 144) = 12 ÷ √26 high over the cut, and the box is 13 across. The
/// corner that's across from the cut is each of the element's four in turn.
#[test]
fn an_elements_least_height_is_over_its_greatest_face() {
    let mut corners = [[0.0; 3], [3.0, 0.0, 0.0], [0.0, 4.0, 0.0], [0.0, 0.0, 12.0]];
    for _ in 0..4 {
        corners.rotate_left(1);
        let edges = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]];
        let mids = edges
            .map(|[a, b]| std::array::from_fn(|axis| (corners[a][axis] + corners[b][axis]) / 2.0));
        let nodes = corners.into_iter().chain(mids).collect();
        let element = Mesh::new(nodes, vec![std::array::from_fn(|k| k as u32)]).unwrap();
        let by_hand = 13.0 * 26.0_f64.sqrt() / 12.0;
        let long = long(&element);
        assert!((long / by_hand - 1.0).abs() < 1e-14, "{corners:?}: {long}");
    }
}

/// A load and a hold that both miss are two misses, and the one that's told is the worse,
/// whichever it is. The worse is more times what it may be, not the larger number: at the load
/// that's 16 × 2¹⁰ × 2⁻⁵² N, so of 100 and 16.25 sixteenths of it. At the hold it's 16 × 2 ×
/// 2⁻⁵² along x − y, which is √2 times a unit, so 40 is 20 sixteenths, and the node is off by
/// 40 ÷ √2. The largest number of all is a miss of 2 sixteenths.
#[test]
fn a_load_and_a_hold_that_both_miss_are_counted_and_the_worse_is_told() {
    let worth = 1024.0 * EPSILON;
    let judged = |times: f64, slip: f64| {
        let (mut case, mut worked) = made(
            [1.0 + times * worth, 0.0, 0.0],
            [1000.0, 0.0, 0.0],
            [23.0, 0.0, 0.0],
        );
        case.forces[0] = [1.0, 0.0, 0.0];
        let far = half_cells([6, 0, 0]);
        worked.moving[far] = [1e6, 0.0, 0.0];
        worked.internal[far] = [2e6 * EPSILON, 0.0, 0.0];
        case.held = [(1, Held::One([1.0, -1.0, 0.0]))].into();
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[1] = [1.0 + slip * EPSILON, 1.0, 0.0];
        match kept(&case.deck(), &movements, &worked) {
            Err(Fault::Unbalanced {
                misses,
                of,
                node,
                by,
                ..
            }) => (misses, of, node, by),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(judged(100.0, 40.0), (2, Missed::Load, 0, 100.0 * worth));
    let slip = 40.0 * EPSILON / 2.0_f64.sqrt();
    assert_eq!(judged(16.25, 40.0), (2, Missed::Hold, 1, slip));
}

/// A node on two slanted rollers has a row like (1, 1, 0). One that moves a millionth of a
/// millimetre along that line has slipped by that much, and not by √2 times it.
#[test]
fn a_slip_off_two_rollers_is_as_far_as_the_node_moved() {
    let part = std::f64::consts::FRAC_1_SQRT_2;
    let (mut case, worked) = made([0.0; 3], [0.0; 3], [0.0; 3]);
    case.held = [(0, Held::Two([[0.0, 0.0, 1.0], [part, part, 0.0]]))].into();
    let mut moved = vec![[0.0; 3]; case.mesh.nodes().len()];
    moved[0] = [part * 1e-6, part * 1e-6, 0.0];
    let fault = kept(&case.deck(), &moved, &worked).unwrap_err();
    let Fault::Unbalanced { by, may, times, .. } = fault else {
        panic!("{fault:?}");
    };
    assert!((by - 1e-6).abs() < 1e-18, "{by}");
    assert!((by / may / times - 1.0).abs() < 1e-15);
}

/// Along a slant each size counts whole, and the load and the movement are what's along a unit
/// that's free. Held along (0.6, 0, 0.8), y and (−0.8, 0, 0.6) are free: sizes of 5, 24, and 5 are
/// 24 and 7 there, so 25 where it moves 1 mm along each, under 1 N. Held along z and (0.8, 0.6, 0),
/// (−0.6, 0.8, 0) is: 3 + 4, under 1.8 + 3.2 N.
#[test]
fn rounding_and_the_load_are_taken_along_whats_free() {
    let with = |held: Held, force: [f64; 3], moving: [f64; 3], moved: [f64; 3]| {
        let (mut case, worked) = made(force, moving, [0.0; 3]);
        case.forces[0] = force;
        case.held = [(0, held)].into();
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[0] = moved;
        let deck = case.deck();
        let [_, _, loaded] = kept(&deck, &movements, &worked).unwrap();
        (loaded, far(&deck, &movements, &worked) / EPSILON)
    };
    let slant = Held::One([0.6, 0.0, 0.8]);
    let (loaded, share) = with(slant, [0.0, 1.0, 0.0], [5.0, 24.0, 5.0], [-0.8, 1.0, 0.6]);
    assert_eq!(loaded, 1.0);
    assert!((share - 25.0).abs() < 1e-13, "{share}");
    let two = Held::Two([[0.0, 0.0, 1.0], [0.8, 0.6, 0.0]]);
    let (loaded, share) = with(two, [-3.0, 4.0, 12.0], [5.0, 5.0, 9.0], [-0.6, 0.8, 0.0]);
    assert!((loaded - 5.0).abs() < 1e-14, "{loaded}");
    assert!((share - 7.0 / 5.0).abs() < 1e-14, "{share}");
}

/// The load that counts is the length of each node's, along what's free there: 5 for (3, 4),
/// and not 7; and the load on a held direction is left out.
#[test]
fn the_load_is_the_sum_of_each_nodes_along_whats_free() {
    let loaded = |held: Option<Held>| {
        let (mut case, mut worked) = made([3.0, 4.0, 12.0], [0.0; 3], [0.0; 3]);
        case.forces[0] = [3.0, 4.0, 12.0];
        case.forces[1] = [0.0, -2.0, 0.0];
        worked.internal[1] = [0.0, -2.0, 0.0];
        case.held = held.map(|held| (0, held)).into_iter().collect();
        let still = vec![[0.0; 3]; case.mesh.nodes().len()];
        kept(&case.deck(), &still, &worked).unwrap()[2]
    };
    assert_eq!(loaded(None), 15.0);
    assert_eq!(loaded(Some(Held::One([0.0, 0.0, 1.0]))), 7.0);
    let flat = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    assert_eq!(loaded(Some(Held::Two(flat))), 6.0);
    assert_eq!(loaded(Some(Held::All)), 2.0);
}

/// A force that isn't a number balances nothing along any direction, and is a worse miss than
/// any that is, before it or after.
#[test]
fn a_force_that_isnt_a_number_is_the_worst_miss() {
    let (mut case, mut worked) = made([1.0, 0.0, 0.0], [1.0; 3], [1.0; 3]);
    worked.internal[2] = [0.0, f64::NAN, 0.0];
    worked.internal[3] = [1e300, 0.0, 0.0];
    case.forces[5] = [1.0, 0.0, 0.0];
    worked.internal[5] = [1.0, 0.0, 0.0];
    let still = vec![[0.0; 3]; case.mesh.nodes().len()];
    let Err(Fault::Unbalanced {
        misses, node, by, ..
    }) = kept(&case.deck(), &still, &worked)
    else {
        panic!("a force that isn't a number was let through");
    };
    assert_eq!((misses, node), (5, 2));
    assert!(by.is_nan());
}
