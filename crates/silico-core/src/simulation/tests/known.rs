//! The answer that's known, asked of a part with a hair in it (docs/design/simulation.md,
//! section 7.4), by the tests' own [`Direct`](super::direct::Direct) solver.

use silico_protocol::vec3::norm;

use super::super::fault::REPORT;
use super::super::known::{ASKED_PAST, Known, MOST_OFF};
use super::super::*;
use super::block::{Case, block};
use super::body::{near, sides};
use super::corrected::{Run, layered, logged, node, run, said, sound};
use super::direct::Reads;
use super::meshed::{sides_of_a_block, whole};
use super::road::{Meshes, studied};
use crate::ErrorCode;
use crate::static_study::{Outcome, Stopped};

/// A block 2 × 4 × 4, whose box is 6 across, so h is 3, about (1, 2, 2). Its answer moves the
/// farthest node by (3, 0, 4), so U is 5. The first corner is (−1, −2, −2) from the middle, and
/// (1, 1, 1) × that is (0, 1, −1): it's asked to move by 5 (1, 1, 1) + 5/3 of that. One across
/// the block turns the other way, and the middle not at all.
#[test]
fn the_known_answer_moves_and_turns_the_whole_part() {
    let mut case = Case::new(block([2, 2, 2], |[x, y, z]| [2.0 * x, 4.0 * y, 4.0 * z]));
    let [first, middle, last, held] =
        [[0.0; 3], [1.0, 2.0, 2.0], [2.0, 4.0, 4.0], [2.0, 0.0, 0.0]].map(|at| node(&case, at));
    let slant = [0.6, 0.0, 0.8];
    let mut movements = vec![[0.1; 3]; case.mesh.nodes().len()];
    movements[7] = [3.0, 0.0, 4.0];
    let moves = |case: &Case| Known::new(&case.deck(), &movements).unwrap().movements;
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

/// It may be a tenth of U off along any axis, either way, and no more.
#[test]
fn a_solver_may_be_a_tenth_off_what_its_asked() {
    let case = Case::new(block([1, 1, 1], |at| at));
    let movements = vec![[0.0, 0.0, 8.0]; case.mesh.nodes().len()];
    let known = Known::new(&case.deck(), &movements).unwrap();
    let off = |by: f64| {
        let mut back = known.movements.clone();
        back[3][1] += 0.4;
        back[5][2] += by;
        known.off(&back)
    };
    assert_eq!(MOST_OFF, 0.1);
    assert!((off(0.0).unwrap() - 0.05).abs() < 1e-15);
    assert!((off(-0.799).unwrap() - 0.799 / 8.0).abs() < 1e-15);
    for (by, share) in [(0.801, 0.801 / 8.0), (-40.0, 5.0)] {
        let Err(Fault::Strayed { off }) = off(by) else {
            panic!("{by} was let through");
        };
        assert!((off - share).abs() < 1e-14, "{off}");
    }
}

/// The layered bar, fixed at one end and pulled at the other.
fn pulled(thin: f64) -> Case {
    let mut case = Case::new(layered(thin, |at| at));
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 100.0, [100.0, 0.0, 0.0]);
    case
}

/// The bar is 101.0 mm across its corners, so past 20,000 of its layer where that's under 0.00505
/// mm. Then, and only then, the solver is asked for the known answer, once: the loads of that move
/// the bar as one, along what isn't held. And a layer in a stout bar is no neck, however thin.
#[test]
fn a_part_with_a_hair_in_it_is_asked_for_a_known_answer() {
    for (thin, asked) in [(0.0051, false), (0.005, true), (0.0001, true)] {
        let case = pulled(thin);
        assert_eq!(case.mesh.long() > ASKED_PAST, asked);
        let Run { solves, ended } = run(&case, sound);
        let solved = ended.unwrap();
        assert_eq!((solved.solves, solves.len()), (2, 2 + usize::from(asked)));
        assert_eq!(solved.off.is_some(), asked);
        let Some(off) = solved.off else { continue };
        assert!(off > 0.0 && off < 1e-6, "{off:e}");
        let farthest = solves[0].moved.iter().map(|by| norm(*by));
        let farthest = farthest.fold(0.0, f64::max);
        // Of the far corner, 50 along, 5 across, and 5 up from the middle.
        let far = node(&case, [100.0, 10.0, 10.0 + thin]);
        let turned = [0.0, 45.0, -45.0].map(|by| farthest * (1.0 + by / 50.497_5));
        near(solves[1].moved[far], turned, 1e-3 * farthest);
        // It's no part of what's given: the bar goes out by 100 × 100 ÷ 210,000, or a little
        // under for its end that can't draw in.
        assert!((solved.movements[far][0] / 0.047_619 - 1.0).abs() < 0.02);
    }
}

/// The known answer's own solve is held to its loads as any is, and is told by its name. One that's
/// given twice its load would come back 100% off.
#[test]
fn a_known_answer_to_another_load_is_a_fault() {
    let run = run(&pulled(0.0001), |solve, forces| {
        if solve == 2 {
            for force in forces {
                *force = force.map(|part| 2.0 * part);
            }
        }
    });
    assert_eq!(run.solves.len(), 2);
    let fault = run.ended.unwrap_err();
    assert!(
        matches!(
            fault,
            Fault::Unbalanced {
                solve: Solve::Known,
                of: Missed::Load,
                ..
            }
        ),
        "{fault:?}"
    );
    let error = fault.error("y0000001", "y0000001 \"Bracket\"");
    assert!(
        error
            .message()
            .contains("the solver's answer to the known movement doesn't balance"),
        "{error}"
    );
    assert_eq!(error.suggestion(), Some(REPORT));
}

/// Two wedges 40 mm long and 10 wide, each 20 deep at its far end, whose edges a web `thin` thick
/// joins, 10 long.
fn hinged(thin: f64) -> Meshed {
    let mut mesh = whole([3, 1, 1], |[x, y, z]| {
        // On a cell's middle too, so what's put there is moved to its edge's below.
        let (along, deep) = match (x * 6.0).round() {
            0.0 => (0.0, 20.0),
            2.0 => (40.0, thin),
            4.0 => (50.0, thin),
            6.0 => (90.0, 20.0),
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

/// What a study of that comes to, the one wedge's end fixed and 1 N down on the other's.
fn hung(thin: f64) -> Result<Outcome, Stopped> {
    let meshed = hinged(thin);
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
    assert_eq!(hung(0.02).unwrap().solved.off, None);

    let (stopped, log) = logged(|| hung(0.0001));
    let Err(Stopped::Reading(error)) = stopped else {
        panic!("{stopped:?}");
    };
    assert_eq!(error.code(), ErrorCode::InvalidResult);
    let asked = "y0000001 \"Bracket under load\": the arithmetic can't carry this solve: asked to move the part as one piece, which it should do exactly, the solver came back ";
    let off = error.message().strip_prefix(asked).unwrap();
    let off = off.strip_suffix("% off").unwrap().replace(',', "");
    assert!(off.parse::<f64>().unwrap() > 50.0, "{off}");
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
    // It was asked before the answer was corrected.
    let last = &log[log.len() - 2];
    assert!(last.contains("asked for a known answer"), "{log:#?}");
    assert!(said(last, "left").parse::<f64>().unwrap() < 16.0, "{last}");
}
