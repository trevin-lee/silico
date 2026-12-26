//! Where a solve's greatest stress and movement are (docs/design/simulation.md, section 8), on
//! nodes moved by hand.

use super::super::element::work;
use super::super::*;
use super::decks::one_element;
use super::meshed::{sides_of_a_block, whole};

/// A block 2 mm to a side about the origin, in 1 mm cells, but cut off at 0 along the axes that
/// `from` starts there; and its nodes moved by x³ − 3x and the like: out along x and z and in
/// along y.
///
/// Along each axis an element holds the one parabola through its three places. So the strain
/// along x is 3.5 at the middle, by (4 f(½) − 3 f(0) − f(1)), and 0.5 at the ends, by
/// (3 f(1) − 4 f(½) + f(0)), with a line between; it's the same along z, and along y its
/// opposite. At a modulus of 1 and a ratio of 0 those are the stresses, and there's no shear.
/// The von Mises stress of (3.5, −3.5, 3.5) is 7. The next most of any node's is where one of
/// the three is halfway to 0.5, at 2: along x or z, √40.75.
fn peaked(from: [f64; 3]) -> (Sound, Solved) {
    let cells = from.map(|from| if from == 0.0 { 1 } else { 2 });
    let place =
        |at: [f64; 3]| std::array::from_fn(|axis| from[axis] + at[axis] * (1.0 - from[axis]));
    let mesh = whole(cells, place).check(&sides_of_a_block()).unwrap();
    let f = |x: f64| 3.0 * x - x * x * x;
    let nodes = mesh.mesh().nodes().iter();
    let moved: Vec<_> = nodes.map(|&[x, y, z]| [f(x), -f(y), f(z)]).collect();
    let worked = work(mesh.mesh(), Lame::new(1.0, 0.0), &moved).unwrap();
    let solved = Solved {
        movements: moved,
        internal: worked.internal,
        stress: worked.stress,
        balance: Balance::default(),
        doubt: Doubt::default(),
        solves: 1,
        corrected: 0.0,
    };
    (mesh, solved)
}

/// The peak is told wherever it is: inside the block; and, where the block is cut off there, on
/// a face, on the edge of two, and at the corner of three, by the numbers of [`whole`]'s block.
#[test]
fn the_highest_stress_is_found_inside_the_body_and_on_its_skin() {
    let skin = |faces: &[u32], edges: &[u32]| Within::Skin {
        faces: faces.iter().copied().collect(),
        edges: edges.iter().copied().collect(),
    };
    for (from, within) in [
        ([-1.0, -1.0, -1.0], Within::Inside),
        ([0.0, -1.0, -1.0], skin(&[1], &[])),
        ([-1.0, -1.0, 0.0], skin(&[5], &[])),
        ([0.0, 0.0, -1.0], skin(&[1, 3], &[1])),
        ([0.0, 0.0, 0.0], skin(&[1, 3, 5], &[1, 3, 9])),
    ] {
        let (mesh, solved) = peaked(from);
        let highest = Greatest::stress(&mesh, &solved);
        assert_eq!(highest.place.point, [0.0; 3]);
        assert_eq!(highest.place.within, within);
        assert_eq!(
            mesh.mesh().nodes()[highest.place.node as usize],
            highest.place.point
        );
        assert!((highest.value - 7.0).abs() < 1e-12, "{}", highest.value);
        // Nowhere else comes near it.
        let sizes = solved.stress.iter().map(|at| von_mises(&at.mean));
        let near = sizes
            .filter(|size| *size > 40.75_f64.sqrt() + 1e-12)
            .count();
        assert_eq!(near, 1);
    }
}

/// A middle between two corners is on the skin as they are: on a face, or on the edge of two.
#[test]
fn a_middle_is_on_its_face_and_its_edge() {
    let (mesh, still) = peaked([-1.0; 3]);
    let within = |point: [f64; 3]| {
        let nodes = mesh.mesh().nodes();
        let node = nodes.iter().position(|at| *at == point).unwrap();
        let mut solved = still.clone();
        solved.movements.fill([0.0; 3]);
        solved.movements[node] = [1.0, 0.0, 0.0];
        Greatest::movement(&mesh, &solved).place.within
    };
    let skin = |faces: &[u32], edges: &[u32]| Within::Skin {
        faces: faces.iter().copied().collect(),
        edges: edges.iter().copied().collect(),
    };
    assert_eq!(within([-1.0, -0.5, 0.0]), skin(&[1], &[]));
    assert_eq!(within([-1.0, -1.0, -0.5]), skin(&[1, 3], &[1]));
    assert_eq!(within([-0.5, 0.0, 0.0]), Within::Inside);
}

/// The highest stress is of each node's average, whatever one of its elements has alone.
#[test]
fn the_highest_stress_is_of_the_average_and_not_of_one_element() {
    let (mesh, mut solved) = peaked([-1.0; 3]);
    let at = |mean, least, greatest| NodeStress {
        mean: [mean, 0.0, 0.0, 0.0, 0.0, 0.0],
        least,
        greatest,
        greatest_in: 0,
    };
    solved.stress.fill(at(0.0, 0.0, 0.0));
    solved.stress[17] = at(5.0, 4.0, 6.0);
    solved.stress[40] = at(4.5, 4.4, 9.0);
    let highest = Greatest::stress(&mesh, &solved);
    assert_eq!((highest.place.node, highest.value), (17, 5.0));
}

/// The longest movement is by its length, not by any one component. Of two that read the same
/// to the six digits shown it's the lower-numbered node's, though the other's is longer, and
/// though the other is on the skin and it isn't.
#[test]
fn of_nodes_alike_as_shown_the_lowest_is_the_place() {
    let (mesh, still) = peaked([-1.0; 3]);
    let longest = |moves: &[(usize, [f64; 3])]| {
        let mut solved = still.clone();
        solved.movements.fill([0.0; 3]);
        for &(node, moved) in moves {
            solved.movements[node] = moved;
        }
        let greatest = Greatest::movement(&mesh, &solved);
        (greatest.place.node, greatest.value)
    };
    // 3-4-12, by the hundredth: 0.13.
    let slanted = (17, [0.03, 0.04, 0.12]);
    let (node, value) = longest(&[slanted, (40, [0.0, -0.125, 0.0])]);
    assert!(
        node == 17 && (value - 0.13).abs() < 1e-16,
        "{node}: {value}"
    );
    assert_eq!(longest(&[slanted, (40, [0.0, -0.14, 0.0])]), (40, 0.14));
    // They read 0.47619, 0.47619, and 0.476191.
    let (one, alike, more) = (0.476_190_1, 0.476_190_4, 0.476_190_6);
    assert_eq!(
        longest(&[(17, [one, 0.0, 0.0]), (40, [alike, 0.0, 0.0])]),
        (17, one)
    );
    assert_eq!(
        longest(&[(17, [one, 0.0, 0.0]), (40, [more, 0.0, 0.0])]),
        (40, more)
    );
    // The middle of the block is node 62, and the last on its skin 124.
    let (inside, outside) = ((62, [1.0, 0.0, 0.0]), (124, [0.0, 1.0, 0.0]));
    assert_eq!(longest(&[inside, outside]), (62, 1.0));
    // Nothing moves: the first node, by nothing.
    assert_eq!(longest(&[]), (0, 0.0));
}

/// The Jacobian of a straight element is the same all over it. With a middle moved along each
/// axis by an eighth it's 1 − (ξ² + η² + ζ²) ÷ 4 + ξηζ ÷ 4: 1 at the first corner, and the
/// least, 3/4, at the three others.
#[test]
fn an_elements_jacobian_says_how_nearly_it_folds() {
    let straight = one_element();
    assert!((straight.jacobian_ratio(0).unwrap() - 1.0).abs() < 1e-15);
    let mut nodes: Vec<_> = straight
        .nodes()
        .iter()
        .map(|at| at.map(|c| c / 10.0))
        .collect();
    nodes[5][2] = 0.125;
    nodes[8][1] = 0.125;
    nodes[9][0] = 0.125;
    let bent = Mesh::new(nodes, straight.elements().to_vec()).unwrap();
    assert!((bent.jacobian_ratio(0).unwrap() - 0.75).abs() < 1e-15);
    assert_eq!(bent.jacobian_ratio(1), None);
    // Moved by 0.3 they turn it inside out at those three corners, and not all over.
    let mut nodes = bent.nodes().to_vec();
    nodes[5][2] = 0.3;
    nodes[8][1] = 0.3;
    nodes[9][0] = 0.3;
    let folded = Mesh::new(nodes, straight.elements().to_vec()).unwrap();
    assert_eq!(folded.jacobian_ratio(0), Some(0.0));
    let flat = straight.nodes().iter().map(|&[x, y, _]| [x, y, 0.0]);
    let flat = Mesh::new(flat.collect(), straight.elements().to_vec()).unwrap();
    assert_eq!(flat.jacobian_ratio(0), Some(0.0));
}
