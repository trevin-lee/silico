//! A piece that hangs from the rest of its body by a hair (docs/design/simulation.md, section
//! 7.4), by the tests' own [`Direct`](super::direct::Direct) solver.

use silico_protocol::vec3::{dot, norm, sub};

use super::super::*;
use super::block::{Case, block_of};
use super::corrected::{between, run, sound};
use super::judged::turned;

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

/// The solver leaves the far block 4.5% of how far the part moves from its place, and the correction
/// leaves it there: rounding holds it, and not the leaf. So two solves agree, and it's given.
///
/// It's here so that whatever comes to see it fails this, and the design's 7.4 is put right with it.
#[test]
fn a_block_on_a_leaf_a_hair_thick_is_given_in_the_wrong_place() {
    let (case, by_hand) = on_a_leaf(0.5, 0.000_36, turned);
    let solved = run(&case, sound).ended.unwrap();
    assert_eq!(solved.solves, 2);
    let off = off(&solved.movements, &by_hand);
    assert!(off > 0.04, "{off:e}");
}

/// 0.008 mm thick and a tenth as long, the leaf is a joint like any other: the far block is
/// first solved wrong by 0.05% of how far the part moves, and one correction puts it right.
#[test]
fn a_block_on_a_stouter_leaf_is_put_right() {
    let (case, by_hand) = on_a_leaf(0.05, 0.008, turned);
    let run = run(&case, sound);
    let first = off(&run.solves[0].moved, &by_hand);
    assert!(first > 1e-4, "{first:e}");
    let solved = run.ended.unwrap();
    let off = off(&solved.movements, &by_hand);
    assert!(off < 1e-5, "{off:e}");
}
