//! /break-it on the copies boolean's cells (docs/ports/boolean-cells.md) on the real
//! kernel: tools of two solids, one landing on the other's place or inside it; a base of
//! two solids; a hollow tool, its void a piece the base alone holds; copies that coincide
//! off the base, a copy whose moves cancel to none (the tool's own shape twice), a turn a
//! hair short of whole, a cylinder turned about its own axis, tangent holes; cells on two
//! workers alike; a worker's history whose cells name an input past the last; and random
//! placements on a half-millimetre grid, each copy's verdict by the cells checked against
//! what the volume of each prefix of the request says it cut or added. Each set of
//! holders and each volume by hand.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use proptest::prelude::*;

use super::close::assert_close;
use super::kernel::kernel;
use silico_core::kernel::{
    Axis, BooleanOp, BuiltData, CopiesOp, History, InputHistory, KernelWorker, Placement,
    Primitive, ShapeData,
};
use silico_core::pattern::changes_by_cells;
use silico_protocol::Rigid;

const Z: Axis = Axis {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 1.0],
};

fn at(k: &mut KernelWorker, primitive: Primitive, offset: [f64; 3]) -> ShapeData {
    let made = k.make(primitive).unwrap();
    k.translate(&made, offset).unwrap().shape
}

/// A box `size` with its least corner at `corner`.
fn block(k: &mut KernelWorker, corner: [f64; 3], size: [f64; 3]) -> ShapeData {
    let [dx, dy, dz] = size;
    at(k, Primitive::Box { dx, dy, dz }, corner)
}

/// The 40 × 40 × 10 plate centred on the z axis, its top at z = 0.
fn plate(k: &mut KernelWorker) -> ShapeData {
    block(k, [-20.0, -20.0, -10.0], [40.0, 40.0, 10.0])
}

const PLATE: f64 = 16000.0;

fn volume(k: &mut KernelWorker, shape: &ShapeData) -> f64 {
    k.summarize(shape).unwrap().volume
}

/// The step's result, checked valid, and the volume it gained over `base` (negative: lost).
fn step(
    k: &mut KernelWorker,
    op: CopiesOp,
    base: &ShapeData,
    tool: &ShapeData,
    placements: &[Placement],
    with_tool: bool,
) -> (BuiltData, f64) {
    let built = k.copies(op, base, tool, placements, with_tool).unwrap();
    let summary = k.summarize(&built.shape).unwrap();
    assert!(summary.valid, "{op:?}: the result is invalid");
    let change = summary.volume - volume(k, base);
    (built, change)
}

fn turn(angle: f64) -> Placement {
    Placement::Rotation { axis: Z, angle }
}

// ---------------------------------------------------------------------------------------
// Tools and bases of several solids, and a hollow tool.
// ---------------------------------------------------------------------------------------

#[test]
fn a_tool_of_two_solids_turned_half_round_lands_each_on_the_other_and_changes_nothing() {
    // Two 2 × 2 × 4 blocks half in the plate's top (z −2 to 2), at x 4 to 6 and −6 to −4,
    // one tool of two solids (a two-region pocket's). Turned 180° about z, the copy's first
    // block lands on the tool's second and its second on the first: every piece the copy
    // holds the tool holds too. Each block: its half in the plate [0, 1, 2], above [1, 2];
    // the rest of the plate [0]. A cut removes the two halves in the plate, 2 × 8; a fuse
    // adds the two above it, 2 × 8. By the rule the tool (input 1) changes something, the
    // copy nothing.
    let mut k = kernel();
    let base = plate(&mut k);
    let a = block(&mut k, [4.0, -1.0, -2.0], [2.0, 2.0, 4.0]);
    let b = block(&mut k, [-6.0, -1.0, -2.0], [2.0, 2.0, 4.0]);
    let pair = k.boolean(BooleanOp::Fuse, &a, &b).unwrap();
    assert_eq!(pair.history.result.solids, 2);
    for (op, gained) in [(CopiesOp::Cut, -16.0), (CopiesOp::Fuse, 16.0)] {
        let (built, change) = step(&mut k, op, &base, &pair.shape, &[turn(PI)], true);
        assert_close(&format!("{op:?}"), change, gained, 1e-9);
        assert_eq!(
            built.history.cells,
            [vec![0], vec![0, 1, 2], vec![1, 2]],
            "{op:?}"
        );
        assert_eq!(
            changes_by_cells(&built.history, op),
            [false, true, false],
            "{op:?}"
        );
    }
}

#[test]
fn a_tool_whose_small_solid_lands_inside_its_big_one_still_changes_by_its_big_one() {
    // The tool: a 2 × 2 × 4 block at x 4 to 6, y −1 to 1, z −2 to 2 (A), and a 1 × 1 × 2
    // one at x −5.5 to −4.5, y −0.5 to 0.5, z −1 to 1 (B). Turned 180° about z, the copy's
    // B lands wholly inside A (x 4.5 to 5.5), above the plate and in it, and the copy's A
    // (x −6 to −4) wholly round B. So the copy holds, by its A, pieces no one else holds,
    // and by its B none: A's halves split by B′, B′'s halves [0, 1, 2] in the plate and
    // [1, 2] above, A less B′ [0, 1] and [1]; about B the same with the copy's A, A′ less
    // B [0, 2] and [2]. A cut removes A's and A′'s halves in the plate, 2 × 8 (B and B′
    // inside them); a fuse adds their halves above, 2 × 8.
    let mut k = kernel();
    let base = plate(&mut k);
    let a = block(&mut k, [4.0, -1.0, -2.0], [2.0, 2.0, 4.0]);
    let b = block(&mut k, [-5.5, -0.5, -1.0], [1.0, 1.0, 2.0]);
    let pair = k.boolean(BooleanOp::Fuse, &a, &b).unwrap();
    assert_eq!(pair.history.result.solids, 2);
    for (op, gained) in [(CopiesOp::Cut, -16.0), (CopiesOp::Fuse, 16.0)] {
        let (built, change) = step(&mut k, op, &base, &pair.shape, &[turn(PI)], true);
        assert_close(&format!("{op:?}"), change, gained, 1e-9);
        assert_eq!(
            built.history.cells,
            [
                vec![0],
                vec![0, 1],
                vec![0, 1, 2],
                vec![0, 2],
                vec![1],
                vec![1, 2],
                vec![2]
            ],
            "{op:?}"
        );
        assert_eq!(
            changes_by_cells(&built.history, op),
            [false, true, true],
            "{op:?}"
        );
    }
}

#[test]
fn a_base_of_two_solids_holds_each_of_its_pieces_as_input_zero() {
    // Two 10 × 10 × 2 plates, x −12 to −2 and 2 to 12, y −5 to 5, z −2 to 0: one base of
    // two solids. The tool, a 6 × 2 × 4 bar x −3 to 3, y −1 to 1, z −3 to 1, notches both
    // plates' inner edges through (1 × 2 × 2 each); its copy 3 along y the same. Each
    // plate: its notch by the tool [0, 1], by the copy [0, 2], the rest [0]; the bar's
    // middle and its ends above and below [1] and [2]. 4 × 4 removed.
    let mut k = kernel();
    let left = block(&mut k, [-12.0, -5.0, -2.0], [10.0, 10.0, 2.0]);
    let right = block(&mut k, [2.0, -5.0, -2.0], [10.0, 10.0, 2.0]);
    let base = k.boolean(BooleanOp::Fuse, &left, &right).unwrap();
    assert_eq!(base.history.result.solids, 2);
    let bar = block(&mut k, [-3.0, -1.0, -3.0], [6.0, 2.0, 4.0]);
    let along = Placement::Translation {
        offset: [0.0, 3.0, 0.0],
    };
    let (built, change) = step(&mut k, CopiesOp::Cut, &base.shape, &bar, &[along], true);
    assert_close("notched", change, -16.0, 1e-9);
    assert_eq!(
        built.history.cells,
        [vec![0], vec![0, 1], vec![0, 2], vec![1], vec![2]]
    );
    assert_eq!(
        changes_by_cells(&built.history, CopiesOp::Cut),
        [false, true, true]
    );
}

#[test]
fn a_hollow_tools_void_is_a_piece_the_base_alone_holds() {
    // The tool: a 4 × 4 × 4 cube x 0 to 4, y 0 to 4, z −3 to 1, less a 2 mm cube x 1 to 3,
    // y 1 to 3, z −2 to 0 meeting none of its faces: one solid with an inner shell, 56 mm³,
    // its void's top in the plane of the plate's top. Its copy 6 along x. In the plate, each cube's part (4 × 4 × 3) less its void (8) is
    // the copy's and the plate's, [0, 1] and [0, 2]; each void's core of plate is the
    // plate's alone, [0], as is the rest; each cube's top above the plate [1] and [2]. A
    // cut removes 2 × 40, leaving each core a free 2 mm cube; a fuse adds the two tops,
    // 2 × 16.
    let mut k = kernel();
    let base = plate(&mut k);
    let outer = block(&mut k, [0.0, 0.0, -3.0], [4.0, 4.0, 4.0]);
    let void = block(&mut k, [1.0, 1.0, -2.0], [2.0, 2.0, 2.0]);
    let hollow = k.boolean(BooleanOp::Cut, &outer, &void).unwrap().shape;
    assert_close("hollow", volume(&mut k, &hollow), 56.0, 1e-9);
    let along = Placement::Translation {
        offset: [6.0, 0.0, 0.0],
    };
    for (op, gained, solids) in [(CopiesOp::Cut, -80.0, 3), (CopiesOp::Fuse, 32.0, 1)] {
        let (built, change) = step(&mut k, op, &base, &hollow, &[along], true);
        assert_close(&format!("{op:?}"), change, gained, 1e-9);
        assert_eq!(built.history.result.solids, solids, "{op:?}");
        assert_eq!(
            built.history.cells,
            [vec![0], vec![0, 1], vec![0, 2], vec![1], vec![2]],
            "{op:?}"
        );
        assert_eq!(
            changes_by_cells(&built.history, op),
            [false, true, true],
            "{op:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------
// Copies that land on each other.
// ---------------------------------------------------------------------------------------

#[test]
fn copies_that_coincide_off_the_base_share_one_cell_and_the_later_adds_nothing() {
    // A 2 mm cube above the plate (z 5 to 7), apart from it, the tool, and a copy turned
    // 90° about the cube's own vertical axis (x, y = 1): the same cube. Their faces are one,
    // so the two are one piece, [1, 2]: a fuse adds the cube once (8), and by the rule the
    // copy adds nothing. Its moves cancelling to none, `before` 3 along x then 3 back, the
    // copy is the tool's own shape, given to OCCT twice: the same.
    let mut k = kernel();
    let base = plate(&mut k);
    let cube = block(&mut k, [0.0, 0.0, 5.0], [2.0, 2.0, 2.0]);
    let own = Placement::Rotation {
        axis: Axis {
            origin: [1.0, 1.0, 0.0],
            direction: [0.0, 0.0, 1.0],
        },
        angle: FRAC_PI_2,
    };
    let back = Placement::Moved {
        before: [3.0, 0.0, 0.0],
        then: Rigid::Translation {
            offset: [-3.0, 0.0, 0.0],
        },
    };
    for placement in [own, back] {
        let built = k
            .copies(CopiesOp::Fuse, &base, &cube, &[placement], true)
            .unwrap();
        assert_close(
            &format!("{placement:?}"),
            volume(&mut k, &built.shape),
            PLATE + 8.0,
            1e-9,
        );
        assert_eq!(built.history.cells, [vec![0], vec![1, 2]], "{placement:?}");
        assert_eq!(
            changes_by_cells(&built.history, CopiesOp::Fuse),
            [false, true, false]
        );
    }
}

#[test]
fn a_copy_whose_moves_cancel_is_the_tool_itself_and_cuts_nothing_more() {
    // A 4 mm pocket cube, x 0 to 4, z −2 to 2, the tool, and two copies whose moves cancel
    // to none (5 along y, then 5 back; 2 along x, then 2 back): each the tool's own shape.
    // One pocket, 4 × 4 × 2; every piece the tool holds, each copy holds too.
    let mut k = kernel();
    let base = plate(&mut k);
    let cube = block(&mut k, [0.0, 0.0, -2.0], [4.0, 4.0, 4.0]);
    let back = |offset: [f64; 3]| Placement::Moved {
        before: offset,
        then: Rigid::Translation {
            offset: offset.map(|v| -v),
        },
    };
    let (built, change) = step(
        &mut k,
        CopiesOp::Cut,
        &base,
        &cube,
        &[back([0.0, 5.0, 0.0]), back([2.0, 0.0, 0.0])],
        true,
    );
    assert_close("one pocket", change, -32.0, 1e-9);
    assert_eq!(
        built.history.cells,
        [vec![0], vec![0, 1, 2, 3], vec![1, 2, 3]]
    );
    assert_eq!(
        changes_by_cells(&built.history, CopiesOp::Cut),
        [false, true, false, false]
    );
}

#[test]
fn a_turn_a_hair_short_of_whole_lands_on_the_tool_and_cuts_nothing_more() {
    // A 2 mm pocket cube x 4 to 6, y −1 to 1, z −1 to 1, turned about z by 2π less 2e-12,
    // the least the check passes, either way: it moves 6 · 2e-12 mm, far inside OCCT's
    // tolerance, onto the tool. One pocket, 2 × 2 × 1; the copy holds what the tool holds.
    let mut k = kernel();
    let base = plate(&mut k);
    let cube = block(&mut k, [4.0, -1.0, -1.0], [2.0, 2.0, 2.0]);
    for angle in [TAU - 2e-12, -(TAU - 2e-12)] {
        let (built, change) = step(&mut k, CopiesOp::Cut, &base, &cube, &[turn(angle)], true);
        assert_close(&format!("{angle}"), change, -4.0, 1e-9);
        assert_eq!(
            built.history.cells,
            [vec![0], vec![0, 1, 2], vec![1, 2]],
            "{angle}"
        );
    }
}

#[test]
fn through_holes_turned_about_their_own_axis_are_one_hole_and_only_the_first_cuts() {
    // A ⌀2 pin through the plate (z −15 to 5), the tool, and three copies turned about its
    // own axis by 90°, 180°, and 270°: each the same hole, its seam elsewhere. One hole,
    // 10π; every piece of it the tool's and the three copies', above and below [1, 2, 3, 4].
    let mut k = kernel();
    let base = plate(&mut k);
    let pin = at(
        &mut k,
        Primitive::Cylinder {
            radius: 1.0,
            height: 20.0,
        },
        [0.0, 0.0, -15.0],
    );
    let spun = [turn(FRAC_PI_2), turn(PI), turn(3.0 * FRAC_PI_2)];
    let (built, change) = step(&mut k, CopiesOp::Cut, &base, &pin, &spun, true);
    assert_close("one hole", change, -10.0 * PI, 1e-9);
    assert_eq!(
        built.history.cells,
        [vec![0], vec![0, 1, 2, 3, 4], vec![1, 2, 3, 4]]
    );
    assert_eq!(
        changes_by_cells(&built.history, CopiesOp::Cut),
        [false, true, false, false, false]
    );
}

#[test]
fn tangent_holes_each_hold_their_own_core() {
    // ⌀2 pins through the plate at x 0 and x 2: tangent along a line, sharing no volume.
    // Each removes its own 10π: [0, 1] and [0, 2], and its ends above and below [1], [2].
    // And 1e-3 closer (x 1.999): a lens 1e-3 wide in both, held by both, the copy still
    // first of its own core.
    let mut k = kernel();
    let base = plate(&mut k);
    let pin = at(
        &mut k,
        Primitive::Cylinder {
            radius: 1.0,
            height: 20.0,
        },
        [0.0, 0.0, -15.0],
    );
    let beside = Placement::Translation {
        offset: [2.0, 0.0, 0.0],
    };
    let (built, change) = step(&mut k, CopiesOp::Cut, &base, &pin, &[beside], true);
    assert_close("tangent", change, -20.0 * PI, 1e-9);
    assert_eq!(
        built.history.cells,
        [vec![0], vec![0, 1], vec![0, 2], vec![1], vec![2]]
    );
    let closer = Placement::Translation {
        offset: [1.999, 0.0, 0.0],
    };
    let (built, change) = step(&mut k, CopiesOp::Cut, &base, &pin, &[closer], true);
    // The lens of two unit discs 1.999 apart: 2 acos(d/2) − (d/2) √(4 − d²), 4.2e-5 mm².
    let d: f64 = 1.999;
    let lens = 2.0 * libm::acos(d / 2.0) - d / 2.0 * libm::sqrt(4.0 - d * d);
    assert_close("overlapping", change, -(20.0 * PI - 10.0 * lens), 1e-9);
    assert_eq!(
        built.history.cells,
        [
            vec![0],
            vec![0, 1],
            vec![0, 1, 2],
            vec![0, 2],
            vec![1],
            vec![1, 2],
            vec![2]
        ]
    );
    assert_eq!(
        changes_by_cells(&built.history, CopiesOp::Cut),
        [false, true, true]
    );
}

// ---------------------------------------------------------------------------------------
// Determinism, and a worker's cells that name too much.
// ---------------------------------------------------------------------------------------

#[test]
fn the_cells_are_the_same_on_two_workers_and_twice_on_one() {
    // The 3 × 3 grid of ⌀2 through holes 1.2 apart, the tool first: 70-odd pieces, each
    // run's cells, and its whole history, alike.
    let run = |k: &mut KernelWorker| -> History {
        let base = plate(k);
        let pin = at(
            k,
            Primitive::Cylinder {
                radius: 1.0,
                height: 20.0,
            },
            [0.0, 0.0, -15.0],
        );
        let grid: Vec<Placement> = (0..3)
            .flat_map(|i| (0..3).map(move |j| (i, j)))
            .filter(|&ij| ij != (0, 0))
            .map(|(i, j)| Placement::Translation {
                offset: [1.2 * f64::from(i), 1.2 * f64::from(j), 0.0],
            })
            .collect();
        k.copies(CopiesOp::Cut, &base, &pin, &grid, true)
            .unwrap()
            .history
    };
    let (mut one, mut two) = (kernel(), kernel());
    let first = run(&mut one);
    assert!(first.cells.contains(&vec![0, 5]), "{:?}", first.cells);
    assert_eq!(first, run(&mut two));
    assert_eq!(first, run(&mut one));
}

#[test]
fn a_history_whose_cell_names_the_last_input_there_could_be_is_refused_in_words() {
    // A worker's cells checked before the core reads them (`History::validate`): a cell
    // held by input u32::MAX, of an operation of 3 inputs, is refused with the input named,
    // not a panic on adding 1 to it.
    let history = History {
        inputs: vec![InputHistory::default(); 3],
        cells: vec![vec![0], vec![0, u32::MAX]],
        ..History::default()
    };
    // Found by /break-it: worded as `input + 1` in u32, it overflowed (a panic in a debug
    // build, "input 0" in a release one); worded in u64, it's the input past the last.
    assert_eq!(
        history.validate(3),
        Err("cell 2 is held by input 4294967296, but the operation had 3".to_owned())
    );
}

// ---------------------------------------------------------------------------------------
// Random placements: each copy's verdict by the cells against the volume of each prefix.
// ---------------------------------------------------------------------------------------

/// A coordinate on the half-millimetre grid within `reach` of 0.
fn half(reach: i32) -> impl Strategy<Value = f64> {
    (-2 * reach..=2 * reach).prop_map(|i| f64::from(i) / 2.0)
}

/// A placement of the cube [−1, 1]³ that keeps it on the half-millimetre grid: moved
/// (in the plate, resting on it, half out, floating above), turned a quarter, a half, or
/// three quarters about an upright axis through a grid point, or mirrored in an upright
/// grid plane. So two copies either share a face's plane or are half a millimetre or more
/// apart, and every piece is at least 0.125 mm³: no sliver, nothing for the fuzzy value.
fn placement() -> impl Strategy<Value = Placement> {
    let height = prop_oneof![
        Just(0.0),
        Just(0.0),
        Just(1.0),
        Just(2.0),
        Just(-0.5),
        Just(0.5)
    ];
    prop_oneof![
        (half(3), half(3), height)
            .prop_map(|(x, y, z)| Placement::Translation { offset: [x, y, z] }),
        (half(2), half(2), 1..=3i32).prop_map(|(x, y, q)| Placement::Rotation {
            axis: Axis {
                origin: [x, y, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            angle: f64::from(q) * FRAC_PI_2,
        }),
        (half(2), any::<bool>()).prop_map(|(c, in_x)| Placement::Mirror {
            origin: if in_x { [c, 0.0, 0.0] } else { [0.0, c, 0.0] },
            normal: if in_x {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            },
        }),
    ]
}

/// The volume after each prefix of the request's inputs, the base's first: the base, then
/// with input 1, with inputs 1 and 2, and so on, the last the whole request, already built
/// (`whole`). `None` if the kernel refuses one.
fn prefixes(
    k: &mut KernelWorker,
    op: CopiesOp,
    (base, base_volume): (&ShapeData, f64),
    tool: &ShapeData,
    placements: &[Placement],
    with_tool: bool,
    whole: f64,
) -> Option<Vec<f64>> {
    let mut out = vec![base_volume];
    let inputs = usize::from(with_tool) + placements.len();
    for n in 1..inputs {
        let copies = &placements[..n - usize::from(with_tool)];
        let built = k.copies(op, base, tool, copies, with_tool).ok()?;
        out.push(volume(k, &built.shape));
    }
    out.push(whole);
    Some(out)
}

/// What one shard of a property found: its cases the kernel refused, and its cases with an
/// input that changes nothing.
struct Tally {
    refused: u32,
    idle: u32,
}

/// The port note's claim, checked against the volume rather than the faces, on `cases`
/// cases from `seed`: input k cuts (adds) by the core's cells rule exactly when the step of
/// inputs 1 to k removes (adds) more than the step of inputs 1 to k − 1. `on_grid`: every
/// piece is at least 0.125 mm³, so a step is 0.125 or more or under 1e-6.
fn cells_against_prefixes(
    k: &mut KernelWorker,
    (base, tool): (&ShapeData, &ShapeData),
    placements: impl Strategy<Value = Vec<Placement>>,
    (seed, cases): (u64, u32),
    on_grid: bool,
) -> Tally {
    let base_volume = volume(k, base);
    let worker = std::cell::RefCell::new(k);
    let refused = std::cell::Cell::new(0u32);
    let idle = std::cell::Cell::new(0u32);
    let config = ProptestConfig {
        cases,
        failure_persistence: None,
        rng_seed: proptest::test_runner::RngSeed::Fixed(seed),
        ..ProptestConfig::default()
    };
    let mut runner = proptest::test_runner::TestRunner::new(config);
    let ran = runner.run(
        &(placements, any::<bool>(), any::<bool>()),
        |(placements, cut, with_tool)| {
            prop_assume!(silico_protocol::check_copies(&placements, with_tool).is_ok());
            let op = if cut { CopiesOp::Cut } else { CopiesOp::Fuse };
            let k = &mut **worker.borrow_mut();
            let Ok(full) = k.copies(op, base, tool, &placements, with_tool) else {
                refused.set(refused.get() + 1);
                return Ok(());
            };
            let whole = volume(k, &full.shape);
            let Some(volumes) = prefixes(
                k,
                op,
                (base, base_volume),
                tool,
                &placements,
                with_tool,
                whole,
            ) else {
                refused.set(refused.get() + 1);
                return Ok(());
            };
            let inputs = volumes.len();
            let by_cells = changes_by_cells(&full.history, op);
            prop_assert_eq!(by_cells.len(), inputs, "the history's inputs");
            prop_assert!(!by_cells[0], "the base changes itself by the cells");
            if by_cells[1..].contains(&false) {
                idle.set(idle.get() + 1);
            }
            for input in 1..inputs {
                let step = volumes[input] - volumes[input - 1];
                let by_volume = match op {
                    CopiesOp::Cut => step < -1e-6,
                    CopiesOp::Fuse => step > 1e-6,
                };
                prop_assert!(
                    !on_grid || step.abs() < 1e-6 || step.abs() > 0.1,
                    "input {input} changed the volume by {step}, off the grid"
                );
                prop_assert_eq!(
                    by_cells[input],
                    by_volume,
                    "input {} of {:?} {:?} (tool {}): step {}, cells {:?}, prefix volumes {:?}",
                    input,
                    op,
                    placements,
                    with_tool,
                    step,
                    full.history.cells,
                    volumes
                );
            }
            Ok(())
        },
    );
    if let Err(failed) = ran {
        panic!("seed {seed:#x}: {failed}");
    }
    Tally {
        refused: refused.get(),
        idle: idle.get(),
    }
}

/// The cube property's cases in each of its five shards, 1000 in all, each shard on a
/// worker and a seed of its own, so each runs well inside a test's time limit on a slow
/// runner.
const CUBE_CASES: u32 = 200;

/// Shard `shard` of the cube property: the cube [−1, 1]³ cut from or fused to a
/// 12 × 12 × 4 plate (z −4 to 0) by up to four placements on the half-millimetre grid,
/// with or without the tool.
fn cube_shard(shard: u64) {
    let mut k = kernel();
    let base = block(&mut k, [-6.0, -6.0, -4.0], [12.0, 12.0, 4.0]);
    let cube = block(&mut k, [-1.0, -1.0, -1.0], [2.0, 2.0, 2.0]);
    let tally = cells_against_prefixes(
        &mut k,
        (&base, &cube),
        proptest::collection::vec(placement(), 1..5),
        (0x00ce_11ed + shard, CUBE_CASES),
        true,
    );
    // Only a step OCCT can't build (two pockets meeting at an edge, say) is let off: one
    // case in 20 at most. And at least one case in 10 has an input that changes nothing,
    // so the property is held on both sides. These seeds' shards: none refused, and 42,
    // 50, 42, 36, and 29 with an idle input, 199 in all.
    assert!(
        tally.refused <= CUBE_CASES / 20,
        "{} cases refused",
        tally.refused
    );
    assert!(
        tally.idle >= CUBE_CASES / 10,
        "only {} cases with an idle input",
        tally.idle
    );
}

#[test]
fn each_copy_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_1() {
    cube_shard(0);
}

#[test]
fn each_copy_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_2() {
    cube_shard(1);
}

#[test]
fn each_copy_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_3() {
    cube_shard(2);
}

#[test]
fn each_copy_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_4() {
    cube_shard(3);
}

#[test]
fn each_copy_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_5() {
    cube_shard(4);
}

/// A placement of a pin about the z axis that keeps its axis on the half-millimetre grid:
/// moved, turned a quarter, a half, or three quarters about an upright axis through a grid
/// point (its own, too), or mirrored in an upright grid plane.
fn pin_placement() -> impl Strategy<Value = Placement> {
    prop_oneof![
        (half(3), half(3)).prop_map(|(x, y)| Placement::Translation {
            offset: [x, y, 0.0]
        }),
        (half(2), half(2), 1..=3i32).prop_map(|(x, y, q)| Placement::Rotation {
            axis: Axis {
                origin: [x, y, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            angle: f64::from(q) * FRAC_PI_2,
        }),
        (half(2), any::<bool>()).prop_map(|(c, in_x)| Placement::Mirror {
            origin: if in_x { [c, 0.0, 0.0] } else { [0.0, c, 0.0] },
            normal: if in_x {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            },
        }),
    ]
}

/// The pin property's cases in each of its eight shards, 1000 in all, as the cube's.
const PIN_CASES: u32 = 125;

/// Shard `shard` of the pin property: the same claim for ⌀2 pins through a 12 × 12 × 2
/// plate (z −3 to 1 through z −2 to 0), their axes on the half-millimetre grid: holes and
/// bosses that overlap in lenses, touch along a line (centres 2 apart), land on each other,
/// or turn about their own axis, their seams elsewhere. A piece is at least a lens of two
/// unit discs 1.936 apart (the nearest a grid's centres come to 2 without reaching it,
/// √3.75), 0.0106 mm² · 1 mm, or a crescent left by several, far above 1e-6.
fn pin_shard(shard: u64) {
    let mut k = kernel();
    let base = block(&mut k, [-6.0, -6.0, -2.0], [12.0, 12.0, 2.0]);
    let pin = at(
        &mut k,
        Primitive::Cylinder {
            radius: 1.0,
            height: 4.0,
        },
        [0.0, 0.0, -3.0],
    );
    let tally = cells_against_prefixes(
        &mut k,
        (&base, &pin),
        proptest::collection::vec(pin_placement(), 1..6),
        (0x0000_d15c + shard, PIN_CASES),
        false,
    );
    // One case in 20 refused at most, and at least one in 20 with an idle input. These
    // seeds' shards: none refused, and 14, 13, 8, 11, 11, 17, 16, and 9 with an idle input,
    // 99 in all.
    assert!(
        tally.refused <= PIN_CASES / 20,
        "{} cases refused",
        tally.refused
    );
    assert!(
        tally.idle >= PIN_CASES / 20,
        "only {} cases with an idle input",
        tally.idle
    );
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_1() {
    pin_shard(0);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_2() {
    pin_shard(1);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_3() {
    pin_shard(2);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_4() {
    pin_shard(3);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_5() {
    pin_shard(4);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_6() {
    pin_shard(5);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_7() {
    pin_shard(6);
}

#[test]
fn each_pin_the_cells_say_cuts_or_adds_changes_the_volume_of_its_prefix_and_no_other_8() {
    pin_shard(7);
}
