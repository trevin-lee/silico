//! Folded elements straightened, and inverted ones refused (docs/design/simulation.md,
//! section 5.2). Places are whole millimetres, or halves, so everything here is exact.

use std::collections::BTreeSet;

use silico_protocol::vec3::{cross, dot, sub};

use super::super::element::{folded, judged};
use super::super::mend::straighten;
use super::super::*;
use super::meshed::{pyramid, sides_of_a_block, sides_of_the_pyramid, whole};

/// The ends of each of an element's edges, the lesser first, in its middles' order.
pub(super) const ENDS: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];

/// Which of an element's ten is the middle between two of its corners.
fn between(one: usize, other: usize) -> usize {
    let ends = [one.min(other), one.max(other)];
    4 + ENDS.iter().position(|edge| *edge == ends).unwrap()
}

/// The fourteen points, by how much of each corner is there: the ten nodes in their order,
/// and the four with (5 + 3√5) ÷ 20 of one corner and (5 − √5) ÷ 20 of each other.
pub(super) fn fourteen() -> [[f64; 4]; 14] {
    let root = 5.0_f64.sqrt();
    let (near, far) = ((5.0 + 3.0 * root) / 20.0, (5.0 - root) / 20.0);
    std::array::from_fn(|point| {
        std::array::from_fn(|corner| match point {
            0..4 => f64::from(corner == point),
            4..10 => f64::from(ENDS[point - 4].contains(&corner)) / 2.0,
            _ if corner == point - 10 => near,
            _ => far,
        })
    })
}

/// The Jacobian's determinant at a point, from its textbook form: along corner i's share the
/// place changes by (4Lᵢ − 1)xᵢ and 4Lⱼ times the middle between i and j for each other j, and
/// the determinant is the triple product of the last three corners', each less the first's.
pub(super) fn turned(places: &[[f64; 3]; 10], at: [f64; 4]) -> f64 {
    let along = |corner: usize| {
        let mut sum = places[corner].map(|c| (4.0 * at[corner] - 1.0) * c);
        for other in (0..4).filter(|other| *other != corner) {
            let middle = places[between(corner, other)];
            for (sum, c) in sum.iter_mut().zip(middle) {
                *sum += 4.0 * at[other] * c;
            }
        }
        sum
    };
    let [x, y, z] = [1, 2, 3].map(|corner| sub(along(corner), along(0)));
    dot(cross(x, y), z)
}

/// The twelve orders an element's corners can be in and leave it the right way out: those
/// that are an even number of swaps from the first.
fn orders() -> Vec<[usize; 4]> {
    let all = (0..256).map(|n| [n / 64, n / 16 % 4, n / 4 % 4, n % 4]);
    let even = |order: &[usize; 4]| {
        let apart = ENDS.iter().all(|&[a, b]| order[a] != order[b]);
        let swaps = ENDS.iter().filter(|&&[a, b]| order[a] > order[b]).count();
        apart && swaps.is_multiple_of(2)
    };
    all.filter(even).collect()
}

/// What's at each of an element's ten nodes, with its corners in this order instead.
fn reordered<T: Copy>(ten: &[T; 10], order: [usize; 4]) -> [T; 10] {
    std::array::from_fn(|node| match node.checked_sub(4) {
        None => ten[order[node]],
        Some(edge) => {
            let [a, b] = ENDS[edge].map(|corner| order[corner]);
            ten[between(a, b)]
        }
    })
}

/// An element with corners at 0 and 8 along each axis, folded at one point alone, three ways.
/// With the first edge's middle at its quarter, the edge sets out from the first corner at no
/// speed: 4 · 2 − 8 = 0. With the middles of the first and third edges at (2, −1, 0) and
/// (2, 3, 0), the place changes by (4, 6, 0) both ways from the middle of the third, and its
/// two axes there are one. With those of the first and fifth at (6, 1, 2) and (7, 0, 3), the
/// determinant is −12.255 at the second of the four points inside, and 32 or more at all the
/// others (worked in fractions, apart from this code). Each is put in all twelve orders of its
/// corners, so that every one of the fourteen is in turn the only one it's folded at.
#[test]
fn an_element_is_judged_at_each_of_fourteen_points() {
    let corners = [[0.0; 3], [8.0, 0.0, 0.0], [0.0, 8.0, 0.0], [0.0, 0.0, 8.0]];
    let straight: [[f64; 3]; 10] = std::array::from_fn(|node| match node.checked_sub(4) {
        None => corners[node],
        Some(edge) => {
            let [a, b] = ENDS[edge].map(|corner| corners[corner]);
            [0, 1, 2].map(|axis| (a[axis] + b[axis]) / 2.0)
        }
    });
    let (judged, orders) = (judged(), orders());
    assert_eq!(orders.len(), 12);
    assert!(!folded(&straight, &judged));
    let mut at_the_corner = straight;
    at_the_corner[4] = [2.0, 0.0, 0.0];
    let mut at_the_middle = straight;
    at_the_middle[4] = [2.0, -1.0, 0.0];
    at_the_middle[6] = [2.0, 3.0, 0.0];
    let mut inside = straight;
    inside[4] = [6.0, 1.0, 2.0];
    inside[8] = [7.0, 0.0, 3.0];
    let mut folds = BTreeSet::new();
    for (bent, worth) in [
        (at_the_corner, 0.0),
        (at_the_middle, 0.0),
        (inside, -12.255),
    ] {
        for order in &orders {
            let places = reordered(&bent, *order);
            let worked = fourteen().map(|at| turned(&places, at));
            let under: Vec<_> = (0..14).filter(|&point| worked[point] <= 0.0).collect();
            let [point] = under[..] else {
                panic!("folded at {under:?} in the order {order:?}");
            };
            assert!((worked[point] - worth).abs() < 1e-3, "{}", worked[point]);
            assert!(folded(&places, &judged), "{point} isn't judged");
            folds.insert(point);
        }
    }
    assert_eq!(folds, (0..14).collect());
}

/// A mesher may give an element's corners in any of the twelve orders that leave it the right
/// way out. The pyramid's two elements share a side, and each one's twelve put that side's
/// corners in three orders, so between them it's in all six there are.
#[test]
fn an_elements_corners_can_be_in_any_order_that_leaves_it_the_right_way_out() {
    for element in 0..2 {
        for order in orders() {
            let mut meshed = pyramid();
            let has = meshed.elements[element];
            meshed.elements[element] = reordered(&has, order);
            let given = meshed.elements.clone();
            let sound = meshed.check(&sides_of_the_pyramid()).unwrap();
            assert_eq!(sound.mesh().elements(), given, "{element} as {order:?}");
        }
    }
}

/// Node 6, the middle of the first element's first edge, is moved by (−6, 3, 2), which is 7
/// long. Where a corner is at the origin, an edge to X sets out from it along 4 times its
/// middle, less X: here (−16, 12, 8), with (8, 8, 0) and (0, 0, 8) along the other two. So
/// the determinant is (−16 · 8 − 12 · 8) · 8 = −1,792 there. The second element hasn't the
/// node. The first has nodes on every face.
#[test]
fn a_folded_element_has_its_edges_straightened() {
    let mut bent = pyramid();
    bent.nodes[5] = [-2.0, 3.0, 2.0];
    let sound = bent.check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(sound.mesh().nodes(), pyramid().nodes);
    assert_eq!(sound.mesh().elements(), pyramid().elements);
    assert_eq!(
        *sound.straightened(),
        Straightened {
            elements: 1,
            faces: vec![1, 2, 3, 4, 5],
            farthest: 7.0,
        }
    );
}

/// With its first edge's middle at the quarter an element has a determinant of exactly 0 at
/// the corner, and 2⁻⁴⁰ past it, one of 2⁻³⁸ · 64. The first is no element, and the second is
/// one, left as it is to the bit.
#[test]
fn a_determinant_of_exactly_0_is_bad() {
    let mut bent = pyramid();
    bent.nodes[5] = [2.0, 0.0, 0.0];
    let mended = bent.clone().check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(mended.mesh().nodes(), pyramid().nodes);
    assert_eq!(mended.straightened().elements, 1);
    assert_eq!(mended.straightened().farthest, 2.0);
    bent.nodes[5][0] += 4096.0 * f64::EPSILON;
    let left = bent.clone().check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(left.mesh().nodes(), bent.nodes);
    assert_eq!(*left.straightened(), Straightened::default());
}

/// Three middles are out of place, round the corner at the origin. The edge across the base
/// sets out along 4 (5, 3, 0) − (8, 8, 0) = (12, 4, 0), and the base's last along 4 (1, 3, 0)
/// − (0, 8, 0) = (4, 4, 0). The second element is good between them, at (12 · 4 − 4 · 4) · 8 =
/// 256. The first isn't, between (−4, 0, 0) and (12, 4, 0), at −128. Once its edges are
/// straight the edge across sets out along (8, 8, 0), and the second element, which has it
/// too, comes to exactly 0: so a second pass straightens that. The first node moves 3, and
/// the other two √2.
#[test]
fn an_element_folded_by_straightening_another_is_straightened_too() {
    let mut bent = pyramid();
    bent.nodes[8] = [1.0, 3.0, 0.0];
    bent.nodes[9] = [5.0, 3.0, 0.0];
    // Without the first of the three, neither is folded, and both are left alone.
    let left = bent.clone().check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(left.mesh().nodes(), bent.nodes);
    assert_eq!(*left.straightened(), Straightened::default());
    bent.nodes[5] = [1.0, 0.0, 0.0];
    let sound = bent.check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(sound.mesh().nodes(), pyramid().nodes);
    assert_eq!(sound.straightened().elements, 2);
    assert_eq!(sound.straightened().farthest, 3.0);
}

/// Elements side by side round the origin, below one apex, the rest of their bases' corners
/// 4 mm apart along a line 8 mm off. The edge to each corner but the first and the last sets
/// out toward the next corner, its middle a quarter of the two added up, 1 mm from its place.
/// Between two such edges, an element is what it is between straight ones. Between one and a
/// straight one, its determinant is exactly 0 at the origin. So the last alone is folded, and
/// straightening it folds the one before, and so on to the second, a pass each. The first
/// never is. The second corner's edge sets out half as far again, its middle at (−4, 5, 0),
/// √5 mm from (−2, 4, 0), and is the last to be put back. (Five of them are worked in
/// fractions, apart from this code.) Were every element judged on every pass, ten thousand
/// would be a hundred million to judge. Nine million took more than the two minutes that
/// nextest gives a test.
#[test]
fn passes_go_on_until_none_is_folded() {
    let half = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|axis| (a[axis] + b[axis]) / 2.0);
    let judged = judged();
    for count in [5, 10_000] {
        let apex = [0.0, 0.0, 8.0];
        let corners: Vec<_> = (0..=count)
            .map(|n| [-4.0 * f64::from(n), 8.0, 0.0])
            .collect();
        // The origin, the apex, and the middle between them; and then, for each corner, the
        // corner, the middles from it to the origin and the apex, and that to the corner after.
        let mut nodes = vec![[0.0; 3], apex, half([0.0; 3], apex)];
        for (n, &corner) in corners.iter().enumerate() {
            nodes.extend([corner, half([0.0; 3], corner), half(corner, apex)]);
            nodes.extend(corners.get(n + 1).map(|next| half(corner, *next)));
        }
        let has = |n: u32| {
            let [a, b] = [3 + 4 * n, 7 + 4 * n];
            [0, a, b, 1, a + 1, a + 3, b + 1, 2, a + 2, b + 2]
        };
        let straight = Mesh::new(nodes, (0..count).map(has).collect()).unwrap();
        let mut mesh = straight.clone();
        for n in 1..count {
            mesh.nodes[4 + 4 * n as usize][0] -= 1.0;
        }
        mesh.nodes[8] = [-4.0, 5.0, 0.0];
        let folds = |has: &&[u32; 10]| {
            let places = has.map(|node| mesh.nodes[node as usize]);
            folded(&places, &judged)
        };
        let last = has(count - 1);
        assert_eq!(
            mesh.elements.iter().filter(folds).collect::<Vec<_>>(),
            [&last]
        );
        let straightened = straighten(&mut mesh, &[]).unwrap();
        assert_eq!(mesh, straight);
        assert_eq!(
            straightened,
            Straightened {
                elements: count as usize - 1,
                faces: Vec::new(),
                farthest: 5.0_f64.sqrt(),
            }
        );
    }
}

/// Three elements inside the block are folded, and the six of the last cell, where its three
/// greatest faces meet. Straightening the three puts the middle at (8, 12, 12) back, and folds
/// two that reach the least face along x. (Worked in fractions, apart from this code.) The
/// last cell's middle moves the farthest, by 2 along each axis.
#[test]
fn the_faces_of_every_pass_are_named() {
    let mut bent = cells();
    for (at, to) in [
        ([8.0, 12.0, 12.0], [9.0, 11.0, 13.0]),
        ([12.0, 16.0, 16.0], [12.0, 15.0, 13.0]),
        ([4.0, 12.0, 12.0], [6.0, 12.0, 12.0]),
    ] {
        *bent.nodes.iter_mut().find(|node| **node == at).unwrap() = to;
    }
    fold(&mut bent, 3);
    let sound = bent.check(&sides_of_a_block()).unwrap();
    assert_eq!(sound.mesh().nodes(), cells().nodes);
    assert_eq!(
        *sound.straightened(),
        Straightened {
            elements: 3 + 6 + 2,
            faces: vec![1, 2, 4, 6],
            farthest: 12.0_f64.sqrt(),
        }
    );
}

/// The middle across the base is at (1, 1, 0), so that edge sets out backwards, along
/// (−4, −4, 0), and both elements are folded there. That of the base's last edge is half a
/// millimetre out of place, which alone folds nothing. Both elements are found before the
/// first is straightened, so both are, and the last edge with them, though straightening the
/// first would have mended the second. Whichever is first in the mesh, the answer is the same.
#[test]
fn every_folded_element_is_found_before_any_is_straightened() {
    let mut bent = pyramid();
    bent.nodes[8] = [0.0, 4.5, 0.0];
    let alone = bent.clone().check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(alone.mesh().nodes(), bent.nodes);
    bent.nodes[9] = [1.0, 1.0, 0.0];
    for _ in 0..2 {
        let sound = bent.clone().check(&sides_of_the_pyramid()).unwrap();
        assert_eq!(sound.mesh().nodes(), pyramid().nodes);
        assert_eq!(sound.straightened().elements, 2);
        // 3 along x and y.
        assert_eq!(sound.straightened().farthest, 18.0_f64.sqrt());
        bent.elements.swap(0, 1);
    }
}

/// A block of cells 8 mm each way, four along each axis.
fn cells() -> Meshed {
    whole([4, 4, 4], |at| at.map(|c| 32.0 * c))
}

/// Moves the middle of a cell's long diagonal, which only its six elements have, by −2 along
/// each axis, to its quarter: so all six are folded, at exactly 0. `cell` is the number of
/// cells before it along every axis.
fn fold(meshed: &mut Meshed, cell: u8) {
    let from = [8.0 * f64::from(cell) + 4.0; 3];
    let node = meshed.nodes.iter_mut().find(|at| **at == from).unwrap();
    *node = from.map(|c| c - 2.0);
}

/// Turns an element inside out, by its first two corners. Its edges are the same ones.
fn invert(meshed: &mut Meshed, element: usize) {
    let [a, b, c, d, ab, bc, ca, ad, bd, cd] = meshed.elements[element];
    meshed.elements[element] = [b, a, c, d, ab, ca, bc, bd, ad, cd];
}

/// The faces an element touches are those with any of its nodes. The first cell is where the
/// block's three least faces meet, and the next along the diagonal reaches none.
#[test]
fn what_was_straightened_names_its_faces() {
    for (folds, elements, faces) in [
        (&[0][..], 6, vec![1, 3, 5]),
        (&[1][..], 6, vec![]),
        (&[0, 1, 3][..], 18, vec![1, 2, 3, 4, 5, 6]),
    ] {
        let mut bent = cells();
        for &cell in folds {
            fold(&mut bent, cell);
        }
        let sound = bent.check(&sides_of_a_block()).unwrap();
        assert_eq!(sound.mesh().nodes(), cells().nodes);
        let farthest = 12.0_f64.sqrt();
        assert_eq!(
            *sound.straightened(),
            Straightened {
                elements,
                faces,
                farthest,
            }
        );
    }
}

/// One element's corners the wrong way round, as the solver study had it, which `ccx` solves
/// with 1.09 times the movement in perfect balance: straightening can't mend that. A cell has
/// six elements in a row, and the 22nd is the second along the diagonal.
#[test]
fn an_inverted_element_is_refused_by_its_faces() {
    let refused = |meshed: Meshed| {
        let Unsound { cause, faces } = meshed.check(&sides_of_a_block()).unwrap_err();
        let of = "elements of a study's mesh are inverted, folded with their edges straight: ";
        (cause.strip_prefix(of).unwrap().to_string(), faces)
    };
    let mut one = cells();
    invert(&mut one, 0);
    assert_eq!(refused(one), ("1 of 384".to_string(), vec![1, 3, 5]));
    let mut inside = cells();
    invert(&mut inside, 21 * 6);
    assert_eq!(refused(inside), ("1 of 384".to_string(), vec![]));
    // The other is in the last cell, and is folded with five good ones first. All six are
    // straightened before either is refused, so both are counted.
    let mut two = cells();
    invert(&mut two, 0);
    invert(&mut two, 63 * 6);
    fold(&mut two, 3);
    let all = vec![1, 2, 3, 4, 5, 6];
    assert_eq!(refused(two), ("2 of 384".to_string(), all));
}

/// The pyramid's first element is inside out, and its second is folded by the middle of the
/// base's last edge: (0, 1, 0) sets that out along 4 (0, 1, 0) − (0, 8, 0), backwards. The
/// middle between the two is in its place, or the least a double can be from it, which has no
/// length once it's squared. Straightening the second puts it back, and the first, judged
/// again, is still one.
#[test]
fn an_inverted_element_beside_a_folded_one_is_counted_once() {
    for off in [0.0, 5e-324] {
        let mut bent = pyramid();
        invert(&mut bent, 0);
        bent.nodes[8] = [0.0, 1.0, 0.0];
        bent.nodes[9][2] = off;
        let cause = bent.check(&sides_of_the_pyramid()).unwrap_err().cause;
        assert!(cause.ends_with(": 1 of 2"), "{cause}");
    }
}

/// The middle of an edge along the block's own, which two elements have, is 10¹⁵⁴ mm back
/// along it. A double holds that squared, so it's put back and how far is said. It doesn't
/// hold the square of 1.4 times as much. Then there's no distance to say, and the mesh is
/// refused by the two faces that meet there. The last cell is folded each time too, by a middle
/// that's near, and isn't what's wrong.
#[test]
fn a_middle_too_far_away_to_measure_is_refused() {
    let away = |far: f64| {
        let mut bent = cells();
        fold(&mut bent, 3);
        let mut nodes = bent.nodes.iter_mut();
        *nodes.find(|at| **at == [12.0, 0.0, 0.0]).unwrap() = [-far, 0.0, 0.0];
        bent.check(&sides_of_a_block())
    };
    let sound = away(1e154).unwrap();
    assert_eq!(sound.mesh().nodes(), cells().nodes);
    assert_eq!(sound.straightened().elements, 6 + 2);
    assert_eq!(sound.straightened().farthest, 1e154);
    assert_eq!(
        away(1.4e154).unwrap_err(),
        Unsound {
            cause: "elements of a study's mesh have a middle too far from its edge to measure: \
                    2 of 384"
                .to_string(),
            faces: vec![3, 5],
        }
    );
}

/// The pyramid pressed flat, each middle still at its edge's: both elements are exactly 0.
#[test]
fn an_element_with_no_volume_is_refused() {
    let mut flat = pyramid();
    for at in &mut flat.nodes {
        at[2] = 0.0;
    }
    assert_eq!(
        flat.check(&sides_of_the_pyramid()).unwrap_err(),
        Unsound {
            cause: "elements of a study's mesh are inverted, folded with their edges straight: \
                    2 of 2"
                .to_string(),
            faces: vec![1, 2, 3, 4, 5],
        }
    );
}

/// The elements in three orders, and the facets and pieces too, give the same bytes.
#[test]
fn the_order_of_the_elements_changes_nothing() {
    let mut bent = cells();
    fold(&mut bent, 0);
    fold(&mut bent, 2);
    // On the block's own edge, where a cell's has two elements round it, and past its quarter.
    let edge = bent.nodes.iter_mut().find(|at| **at == [12.0, 0.0, 0.0]);
    *edge.unwrap() = [9.0, 0.5, 0.0];
    let first = bent.clone().check(&sides_of_a_block()).unwrap();
    assert_eq!(first.straightened().elements, 6 + 6 + 2);
    let bits = |sound: &Sound| {
        let numbers = sound.mesh().nodes().iter().flatten();
        numbers.map(|c| c.to_bits()).collect::<Vec<_>>()
    };
    for by in [1, 191] {
        bent.elements.rotate_left(by);
        bent.elements.reverse();
        bent.facets.rotate_left(by);
        bent.pieces.reverse();
        let again = bent.clone().check(&sides_of_a_block()).unwrap();
        assert_eq!(bits(&again), bits(&first));
        assert_eq!(again.straightened(), first.straightened());
    }
}

/// A block sheared by the square of its length, x² ÷ 64 along y, which its elements have
/// exactly: their edges are curved, and every determinant is what it was. Nothing is moved.
#[test]
fn a_curved_element_is_left_as_it_is() {
    let curved = whole([4, 4, 4], |at| {
        let [x, y, z] = at.map(|c| 32.0 * c);
        [x, y + x * x / 64.0, z]
    });
    let sound = curved.clone().check(&sides_of_a_block()).unwrap();
    assert_eq!(sound.mesh().nodes(), curved.nodes);
    assert_eq!(*sound.straightened(), Straightened::default());
}
