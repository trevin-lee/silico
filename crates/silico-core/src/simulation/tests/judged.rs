//! Whether a solve counts (docs/design/simulation.md, section 7.4), on movements known by a
//! formula: a straight bar's, pulled evenly.

use silico_protocol::vec3::norm;

use super::super::balance::balance;
use super::super::element::{Worked, work};
use super::super::*;
use super::block::{Case, SAID, block, recorded};
use crate::ErrorCode;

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

pub(super) fn answered(deck: &Deck, movements: &[[f64; 3]]) -> Result<Solved, Fault> {
    let results = recorded(deck, movements);
    let answer = Answer {
        exit: 0,
        said: SAID,
        results: Some(&results),
    };
    solved(deck, &answer)
}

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
        rounding,
        work,
        loaded,
        missed,
        slipped,
    } = solve.balance;
    assert!((loaded - 10_000.0).abs() < 1e-8, "{loaded}");
    // Those 10,000 N move by 1 ÷ 21 mm.
    assert!((work - 10_000.0 / 21.0).abs() < 1e-10, "{work}");
    assert!(rounding > 0.0 && rounding < 1e-9, "{rounding}");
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
/// pressures has the same stresses and the same worst miss, to the bit, since times a power
/// of 2 nothing rounds otherwise. So has one of a modulus 2³⁰ times as great, which moves by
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
        let balance = balance(&deck, &moved, &worked).unwrap();
        let newtons = size * size;
        let work = newtons * size / stiffness;
        (
            worked.stress,
            balance.missed,
            balance.rounding / work,
            balance.work / work,
            balance.loaded / newtons,
        )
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
            assert!(times > 1000.0, "{times}");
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
        assert!(times > 1e9, "{times}");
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
        assert!(balance(&deck, &moved, &worked).is_ok());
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
            }) = balance(&deck, &slipped, &worked)
            else {
                panic!("{row:?} was let slip");
            };
            assert_eq!((misses, of), (1, Missed::Hold));
            assert_eq!((node, along), (row.node as usize, row.along));
        }
    }
}

/// A body that slid 10¹⁰ mm: its strain is lost in the last digits of its movement, whatever
/// the stress looks like, so it's refused before any force of it is judged.
#[test]
fn a_body_that_slid_far_is_refused_as_past_what_doubles_carry() {
    let (case, mut moved) = pulled(|at| at);
    for by in &mut moved {
        by[1] += 1e10;
    }
    let fault = answered(&case.deck(), &moved).unwrap_err();
    let Fault::Swallowed { work, moved, .. } = fault else {
        panic!("{fault:?}");
    };
    // The load is across the slide, which does no work.
    assert!((work - 10_000.0 / 21.0).abs() < 1e-10);
    assert!((moved - 1e10).abs() < 1.0);
    let error = fault.error("y0000001", "y0000001 \"Bar\"", "p0000001");
    assert_eq!(error.code(), ErrorCode::InvalidResult);
    assert_eq!(error.feature(), Some("y0000001"));
    assert!(
        error
            .suggestion()
            .unwrap()
            .starts_with("p0000001 is too thin")
    );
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
            rounding: 0.0,
            work: 0.0,
            loaded: 0.0,
            missed: 0.0,
            slipped: 0.0
        }
    );
    // The same zeros under a load that isn't held are no answer. The end's middle node is on
    // both its facets, each half of it, and so has a third of the load, where a 16th of 10⁻¹²
    // of it is what rounding is worth.
    let (case, _) = pulled(|at| at);
    let fault = answered(&case.deck(), &still).unwrap_err();
    let Fault::Unbalanced { times, .. } = fault else {
        panic!("{fault:?}");
    };
    assert!((times / (16e12 / 3.0) - 1.0).abs() < 1e-12, "{times}");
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

/// The three bounds, each at its value and just past it. The numbers are powers of 2 or small
/// whole ones times 2⁻⁵², so nothing here rounds.
#[test]
fn each_bound_is_kept_at_its_value_and_not_past_it() {
    let judged = |case: &Case, moved: [f64; 3], worked: &Worked| {
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[0] = moved;
        balance(&case.deck(), &movements, worked)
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
        judged(&case, [0.0; 3], &worked)
    };
    assert_eq!(with(16_384.0).unwrap().missed, 16.0);
    assert_eq!(
        with(16_640.0).unwrap_err(),
        Fault::Unbalanced {
            misses: 1,
            of: Missed::Load,
            times: 16.25,
            node: 0,
            along: [1.0, 0.0, 0.0],
            by: 16_640.0 * EPSILON,
            worth: 1024.0 * EPSILON,
        }
    );
    // What rounding moves of the loads' work, 2 N by half a millimetre: 2⁴³ × 2⁻⁵² N by that is
    // 2⁻¹⁰ of it, which is under a thousandth; and 3 × 2⁴⁰ by 1 mm at one node and 2 × 2⁴⁰ by 2
    // at another, whichever way each is, come to √(3² + 4²) × 2⁴⁰ × 2⁻⁵², 5 × 2⁻¹², which is over.
    let with = |first: [f64; 3], last: [f64; 3]| {
        let (mut case, mut worked) = made([2.0, 0.0, 0.0], first, [0.0; 3]);
        case.forces[0] = [2.0, 0.0, 0.0];
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        for (node, moving) in [(0, first), (half_cells([6, 2, 2]), last)] {
            worked.moving[node] = moving;
            movements[node] = [0.5, -1.0, 2.0];
        }
        balance(&case.deck(), &movements, &worked)
    };
    let size = (1_u64 << 40) as f64;
    let balance = with([8.0 * size, 0.0, 0.0], [0.0; 3]).unwrap();
    assert_eq!((balance.rounding, balance.work), (1.0 / 1024.0, 1.0));
    let Err(Fault::Swallowed { rounding, work, .. }) =
        with([0.0, 3.0 * size, 0.0], [0.0, 0.0, 2.0 * size])
    else {
        panic!("a solve lost in rounding was let through");
    };
    assert_eq!((rounding, work), (5.0 / 4096.0, 1.0));
    // A held row, x − y = 0 here: its two products come to 2, so 32 × 2⁻⁵² is let through.
    let with = |slip: f64| {
        let (mut case, worked) = made([0.0; 3], [0.0; 3], [0.0; 3]);
        case.held = [(0, Held::One([1.0, -1.0, 0.0]))].into();
        judged(&case, [1.0 + slip * EPSILON, 1.0, 0.0], &worked)
    };
    let kept = with(32.0).unwrap();
    assert!(kept.missed == 0.0 && kept.slipped > 15.0 && kept.slipped <= 16.0);
    assert!(with(33.0).is_err());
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
    let judged = |node: usize, miss: f64| {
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
        balance(&case.deck(), &still, &worked)
    };
    for (node, size) in [(first, 206.0), (second, 8.0), (corner, 8.0), (far, 1.0)] {
        assert_eq!(judged(node, 16.0 * size).unwrap().missed, 16.0);
        assert_eq!(
            judged(node, 16.5 * size).unwrap_err(),
            Fault::Unbalanced {
                misses: 1,
                of: Missed::Load,
                times: 16.5,
                node,
                along: std::array::from_fn(|axis| {
                    f64::from(axis == usize::from(node != first))
                }),
                by: 16.5 * size * EPSILON,
                worth: size * EPSILON,
            }
        );
    }
}

/// However little rounding is worth where a force is, it may miss by 10⁻¹² of the whole load.
/// That adds up the sizes of the nodes' loads, so ones that cancel count: 5 N, which is 3 and
/// 4, and 3 N the other way are 8. What's on a node that's held every way doesn't.
#[test]
fn any_force_may_miss_by_a_little_of_the_whole_load() {
    let judged = |miss: f64| {
        let (mut case, mut worked) = made([3.0, 4.0, 0.0], [0.0; 3], [0.0; 3]);
        case.forces[0] = [3.0, 4.0, 0.0];
        case.forces[1] = [-3.0, 0.0, 0.0];
        worked.internal[1] = [-3.0, 0.0, 0.0];
        case.forces[2] = [100.0, 0.0, 0.0];
        case.held = [(2, Held::All)].into();
        worked.internal[3] = [0.0, miss, 0.0];
        let still = vec![[0.0; 3]; case.mesh.nodes().len()];
        balance(&case.deck(), &still, &worked)
    };
    let most = 8.0 * 1e-12;
    assert_eq!(judged(most).unwrap().missed, 16.0);
    assert!(judged(most.next_up()).is_err());
    assert_eq!(
        judged(2.0 * most).unwrap_err(),
        Fault::Unbalanced {
            misses: 1,
            of: Missed::Load,
            times: 32.0,
            node: 3,
            along: [0.0, 1.0, 0.0],
            by: 2.0 * most,
            worth: most / 16.0,
        }
    );
}

/// Rounding is measured where the body moves far, whatever is pushed hard elsewhere: a node that
/// moves 1 mm under 1 N, by a rounding worth a 512th of that, is refused alone, and beside a million
/// newtons that move theirs by 10⁻⁴ mm. They do a hundred times its work, and that's a hundredth of
/// the movement that counts in full, so it counts by the square of a hundredth. A node that stands
/// still may have as much rounding as it will, since it does nothing with it.
#[test]
fn a_load_on_what_hardly_moves_doesnt_excuse_the_rounding_of_what_does() {
    let judged = |limp: f64, elsewhere: f64| {
        let (mut case, mut worked) = made([1.0, 0.0, 0.0], [limp, 0.0, 0.0], [0.0; 3]);
        case.forces[0] = [1.0, 0.0, 0.0];
        let [stout, still] = [[6, 1, 1], [6, 2, 2]].map(half_cells);
        case.forces[stout] = [0.0, elsewhere, 0.0];
        worked.internal[stout] = case.forces[stout];
        worked.moving[still] = [(1_u64 << 50) as f64; 3];
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[0] = [1.0, 0.0, 0.0];
        movements[stout] = [0.0, 1e-4, 0.0];
        balance(&case.deck(), &movements, &worked)
    };
    let limp = (1_u64 << 43) as f64;
    for elsewhere in [0.0, 1e6] {
        assert!(judged(limp / 4.0, elsewhere).is_ok());
        let fault = judged(limp, elsewhere).unwrap_err();
        assert!(matches!(fault, Fault::Swallowed { .. }), "{fault:?}");
    }
}

/// What moves a hundredth as far as the farthest counts in full, and no more than that, and what
/// moves half of that counts for a quarter. The farthest moves 200 mm here, under no load. Then 1 N
/// that moves 100 mm does 100 N mm, 3 N that move 2 do 6, and 8 N that move 1 do a quarter of 8:
/// 108. The last two's sizes, 3 and 32, come to 6 and 8, and so to 10.
#[test]
fn work_counts_in_full_from_a_hundredth_of_the_farthest_movement() {
    let (mut case, mut worked) = made([0.0; 3], [0.0; 3], [0.0; 3]);
    let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
    movements[1] = [0.0, 0.0, -200.0];
    let size = (1_u64 << 20) as f64;
    for (node, force, moved, moving) in [
        (2, 1.0, 100.0, 0.0),
        (3, 3.0, 2.0, 3.0),
        (4, 8.0, 1.0, 32.0),
    ] {
        case.forces[node] = [0.0, force, 0.0];
        worked.internal[node] = case.forces[node];
        worked.moving[node] = [0.0, moving * size, 0.0];
        movements[node] = [0.0, moved, 0.0];
    }
    let judged = balance(&case.deck(), &movements, &worked).unwrap();
    assert_eq!(
        (judged.work, judged.rounding),
        (108.0, 10.0 * size * EPSILON)
    );
}

/// A load that another drags back a long way takes no more from the work than its own: 25 N moves
/// 1 mm here, and drags 1 N back 5 mm, so they do 20 N mm. Were each counted by how far it moves as
/// well, they'd do nothing, and the sound part they're on would be refused.
#[test]
fn a_load_dragged_back_a_long_way_undoes_no_more_than_its_work() {
    let (mut case, mut worked) = made([25.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0; 3]);
    let back = half_cells([6, 1, 1]);
    case.forces[0] = [25.0, 0.0, 0.0];
    case.forces[back] = [0.0, -1.0, 0.0];
    worked.internal[back] = case.forces[back];
    let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
    movements[0] = [1.0, 0.0, 0.0];
    movements[back] = [0.0, 5.0, 0.0];
    let judged = balance(&case.deck(), &movements, &worked).unwrap();
    assert_eq!((judged.work, judged.rounding), (20.0, EPSILON));
}

/// Loads that undo each other's work, as two that press a part together do where a limb carries
/// it along, don't excuse the limb's rounding: here a million newtons each way, on nodes that both
/// move 1 mm.
#[test]
fn loads_whose_work_cancels_dont_excuse_rounding() {
    let judged = |limp: f64| {
        let (mut case, mut worked) = made([1.0, 0.0, 0.0], [limp, 0.0, 0.0], [0.0; 3]);
        case.forces[0] = [1.0, 0.0, 0.0];
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[0] = [1.0, 0.0, 0.0];
        for (at, push) in [([6, 1, 1], 1e6), ([6, 2, 2], -1e6)] {
            let node = half_cells(at);
            case.forces[node] = [0.0, push, 0.0];
            worked.internal[node] = case.forces[node];
            movements[node] = [0.0, 1.0, 0.0];
        }
        balance(&case.deck(), &movements, &worked)
    };
    let limp = (1_u64 << 43) as f64;
    assert_eq!(judged(limp / 4.0).unwrap().work, 1.0);
    let fault = judged(limp).unwrap_err();
    assert!(
        matches!(fault, Fault::Swallowed { work: 1.0, .. }),
        "{fault:?}"
    );
}

/// Rounding and work that are both past what a double holds are refused, though neither is more
/// than the other.
#[test]
fn work_past_what_a_double_holds_is_refused() {
    let huge = [1e200, 0.0, 0.0];
    let (mut case, worked) = made(huge, huge, [0.0; 3]);
    case.forces[0] = huge;
    let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
    movements[0] = huge;
    let fault = balance(&case.deck(), &movements, &worked).unwrap_err();
    let Fault::Swallowed { rounding, work, .. } = fault else {
        panic!("{fault:?}");
    };
    assert_eq!((rounding, work), (f64::INFINITY, f64::INFINITY));
}

/// A load and a hold that both miss are two misses, and the one that's told is the worse,
/// whichever it is. The worse is more times what rounding is worth where it is, not the larger
/// number: that's 2¹⁰ × 2⁻⁵² N at the load, so 100 and 16.25 of those are that many times it.
/// At the hold it's 2 × 2⁻⁵² along x − y, which is √2 times a unit, so 40 is 20 times it, and
/// the node is off by 40 ÷ √2. The largest number of all is a miss of twice its rounding.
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
        match balance(&case.deck(), &movements, &worked) {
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
    let fault = balance(&case.deck(), &moved, &worked).unwrap_err();
    let Fault::Unbalanced {
        by, worth, times, ..
    } = fault
    else {
        panic!("{fault:?}");
    };
    assert!((by - 1e-6).abs() < 1e-18, "{by}");
    assert!((by / worth / times - 1.0).abs() < 1e-15);
}

/// Along a slant each size counts whole, and the load and the movement are what's along a unit
/// that's free. Held along (0.6, 0, 0.8), y and (−0.8, 0, 0.6) are free: sizes of 5, 24, and 5 are
/// 24 and 7 there, so 25 where it moves 1 mm along each. Held along z and (0.8, 0.6, 0),
/// (−0.6, 0.8, 0) is: 3 + 4, and 1.8 + 3.2 N.
#[test]
fn rounding_and_the_load_are_taken_along_whats_free() {
    let judged = |held: Held, force: [f64; 3], moving: [f64; 3], moved: [f64; 3]| {
        let size = (1_u64 << 20) as f64;
        let (mut case, worked) = made(force, moving.map(|part| part * size), [0.0; 3]);
        case.forces[0] = force;
        case.held = [(0, held)].into();
        let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
        movements[0] = moved;
        balance(&case.deck(), &movements, &worked).unwrap()
    };
    let part = 1.0 / (1_u64 << 32) as f64;
    let slant = Held::One([0.6, 0.0, 0.8]);
    let one = judged(slant, [0.0, 1.0, 0.0], [5.0, 24.0, 5.0], [-0.8, 1.0, 0.6]);
    assert_eq!((one.loaded, one.work), (1.0, 1.0));
    assert!((one.rounding - 25.0 * part).abs() < 1e-20, "{one:?}");
    let two = Held::Two([[0.0, 0.0, 1.0], [0.8, 0.6, 0.0]]);
    let two = judged(two, [-3.0, 4.0, 12.0], [5.0, 5.0, 9.0], [-0.6, 0.8, 0.0]);
    assert!((two.loaded - 5.0).abs() < 1e-14, "{two:?}");
    assert!((two.work - 5.0).abs() < 1e-14, "{two:?}");
    assert!((two.rounding - 7.0 * part).abs() < 1e-20, "{two:?}");
}

/// A refusal has the place of the greatest movement, and that where rounding moves the most,
/// which are two nodes here, neither the first nor the last. Of two alike it's the first. One that
/// has 400 times as much, and moves a thousandth as far as the farthest, isn't it: that's twice
/// the work, and it counts for a hundredth. Nor is one that has more and stands still.
#[test]
fn a_swallowed_solve_says_where_it_moves_most_and_where_its_roughest() {
    let size = (1_u64 << 50) as f64;
    let (mut case, mut worked) = made([0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]);
    case.forces[0] = [1.0, 0.0, 0.0];
    worked.moving[5] = [0.0, size, 0.0];
    worked.moving[6] = [0.0, 0.0, size];
    worked.moving[7] = [400.0 * size, 0.0, 0.0];
    worked.moving[8] = [4.0 * size, 0.0, 0.0];
    let mut movements = vec![[0.0; 3]; case.mesh.nodes().len()];
    movements[1] = [4.5, 0.0, 0.0];
    movements[2] = [0.0, 3.0, -4.0];
    movements[3] = [4.75, 0.0, 0.0];
    movements[4] = [-5.0, 0.0, 0.0];
    movements[5] = [0.0, -1.0, 0.0];
    movements[6] = [0.0, 0.0, 1.0];
    movements[7] = [0.005, 0.0, 0.0];
    let Err(Fault::Swallowed {
        moved,
        moved_at,
        roughest_at,
        ..
    }) = balance(&case.deck(), &movements, &worked)
    else {
        panic!("a solve lost in rounding was let through");
    };
    let nodes = case.mesh.nodes();
    assert_eq!((moved, moved_at, roughest_at), (5.0, nodes[2], nodes[5]));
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
        balance(&case.deck(), &still, &worked).unwrap().loaded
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
    }) = balance(&case.deck(), &still, &worked)
    else {
        panic!("a force that isn't a number was let through");
    };
    assert_eq!((misses, node), (5, 2));
    assert!(by.is_nan());
}
