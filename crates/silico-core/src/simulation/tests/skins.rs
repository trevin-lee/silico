//! What each node has of a face, against facets worked by hand and in exact fractions
//! (docs/design/simulation.md, section 2.1).

use silico_protocol::vec3::dot;

use super::super::loads::volumes_of;
use super::super::skin::{Part, outward};
use super::super::*;
use super::block::block;
use super::body::{facets, near};
use super::decks::one_element;

/// The six nodes of each side of the one element.
const BOTTOM: [u32; 6] = [0, 1, 2, 4, 5, 6];
const SLANTED: [u32; 6] = [1, 2, 3, 5, 9, 8];

/// What each of a facet's nodes has of it, in the order they're given.
fn parts(mesh: &Mesh, nodes: [u32; 6]) -> Vec<Part> {
    let sound = Sound::unchecked(mesh, &[Facet { face: 7, nodes }]);
    let skin = Skin::new(&sound);
    let parts = skin.parts(7).unwrap();
    let on: Vec<u32> = parts.keys().copied().collect();
    let mut by_number = nodes;
    by_number.sort_unstable();
    assert_eq!(on, by_number);
    nodes.map(|node| parts[&node]).to_vec()
}

fn outward_of(part: &Part) -> [f64; 3] {
    part.outward.map(Pair::nearest)
}

/// A flat facet with straight sides has none of its area at a corner and a third at each
/// middle (docs/ports/fem.md, 3.4): of 50 mm² below, and of (50, 50, 50) along its normal on
/// the slant, which is 50√3. All four sides are here, and out of the element, whichever way
/// round their nodes are given: the table from an element's sides to their nodes is tested
/// whole (docs/ports/fem.md, 6.2, from FreeCAD's `2d6aa10b69` and `45aef7b028`).
#[test]
fn a_flat_facet_has_a_third_of_its_area_at_each_middle() {
    let mesh = one_element();
    for (nodes, area) in [
        (BOTTOM, [0.0, 0.0, -50.0]),
        ([0, 1, 3, 4, 8, 7], [0.0, -50.0, 0.0]),
        (SLANTED, [50.0; 3]),
        ([0, 2, 3, 6, 9, 7], [-50.0, 0.0, 0.0]),
    ] {
        let size = silico_protocol::vec3::norm(area);
        for (at, part) in parts(&mesh, nodes).into_iter().enumerate() {
            let share = if at < 3 { 0.0 } else { 1.0 / 3.0 };
            let of = part.area.nearest();
            assert!((of - share * size).abs() < 1e-14, "{part:?}");
            near(outward_of(&part), area.map(|c| share * c), 1e-14);
        }
    }
}

/// Out is out of the element, whatever order the mesher gives a facet's nodes in, and to the
/// bit.
#[test]
fn a_facet_in_any_order_faces_out() {
    let mesh = one_element();
    let by_number = |nodes: [u32; 6]| {
        let mut parts: Vec<_> = nodes.into_iter().zip(parts(&mesh, nodes)).collect();
        parts.sort_by_key(|(node, _)| *node);
        parts
    };
    for side in [BOTTOM, SLANTED, [0, 1, 3, 4, 8, 7], [0, 2, 3, 6, 9, 7]] {
        let first = by_number(side);
        let mut order = side;
        for turn in 1..12 {
            order.rotate_left(1);
            if turn == 6 {
                order.reverse();
            }
            assert_eq!(by_number(order), first, "{order:?}");
        }
    }
}

/// A flat facet with one side bowed out. Its corners are (0, 0), (1, 0), and (0, 1), and the
/// middle of the side across from the first is moved out by d along x and y. So its Jacobian
/// is 1 + 4d(ξ + η), and by ∫ L₁ᵃL₂ᵇL₃ᶜ = a! b! c! ÷ (a + b + c + 2)! the corners have −d/15,
/// d/30, and d/30; the middles 1/6 + 2d/5 beside the bowed one, which has 1/6 + 8d/15; and
/// the whole 1/2 + 4d/3. At d = 0.15 that's −0.01, 0.005, and 0.005 at the corners.
#[test]
fn a_flat_facet_with_a_curved_side_is_worked_as_it_curves() {
    let straight = one_element();
    let mut nodes: Vec<_> = straight
        .nodes()
        .iter()
        .map(|at| at.map(|c| c / 10.0))
        .collect();
    nodes[5] = [0.65, 0.65, 0.0];
    let mesh = Mesh::new(nodes, straight.elements().to_vec()).unwrap();
    let bowed = parts(&mesh, BOTTOM);
    let sixth = 1.0 / 6.0;
    let by_hand = [
        -0.01,
        0.005,
        0.005,
        sixth + 0.06,
        sixth + 0.08,
        sixth + 0.06,
    ];
    for (part, by_hand) in bowed.iter().zip(by_hand) {
        let area = part.area.nearest();
        assert!((area - by_hand).abs() < 1e-15, "{area}, {by_hand}");
        near(outward_of(part), [0.0, 0.0, -by_hand], 1e-15);
    }
}

/// A facet whose three middles are all moved, out of its plane too, so ∫N n dA is of the
/// fourth degree, the most the rule has to take. The integrals are exact fractions, worked
/// apart from this code, 1/2880 of these, and they're those to 30 digits.
#[test]
fn a_facet_curved_every_way_is_worked_exactly() {
    let e = 1.0 / 8.0;
    let mut nodes: Vec<_> = one_element()
        .nodes()
        .iter()
        .map(|at| at.map(|c| c / 10.0))
        .collect();
    nodes[4] = [0.5, -e, e];
    nodes[5] = [0.5 + e, 0.5 + e, 2.0 * e];
    nodes[6] = [-e, 0.5, e / 2.0];
    let mesh = Mesh::new(nodes, one_element().elements().to_vec()).unwrap();
    // The element is above the facet, so out is down, and these are the integrals' opposites.
    let by_hand = [
        [29.0, 21.0, 56.0],
        [-92.0, 39.0, -16.0],
        [47.0, -64.0, -16.0],
        [68.0, 140.0, -776.0],
        [92.0, 64.0, -872.0],
        [216.0, 40.0, -776.0],
    ];
    for (part, by_hand) in parts(&mesh, BOTTOM).iter().zip(by_hand) {
        for (part, by_hand) in part.outward.iter().zip(by_hand) {
            let off = *part * 2880.0 - Pair::from(by_hand);
            assert!(off.nearest().abs() < 1e-27, "{off:?} of {by_hand}");
        }
    }
}

/// Over a closed skin n dA comes to nothing, and r · n dA to three times the volume within:
/// 24,000 mm³ of a block 40 × 30 × 20. So it is of the block bent by the squares of its
/// length, whose facets the mesh has exactly, since that map is a quadratic, and whose
/// Jacobian is 1.
#[test]
fn a_closed_skin_holds_the_volume_within_it() {
    let cells = [2, 3, 2];
    let straight = |[u, v, w]: [f64; 3]| [40.0 * u, 30.0 * v, 20.0 * w];
    let bent = |at: [f64; 3]| {
        let [x, y, z] = straight(at);
        let y = y + x * x / 100.0;
        [x, y, z + x * x / 200.0 - y / 5.0]
    };
    for mesh in [block(cells, straight), block(cells, bent)] {
        let sound = Sound::unchecked(&mesh, &facets(cells));
        let skin = Skin::new(&sound);
        let (mut all, mut volume) = ([0.0; 3], 0.0);
        for face in 1..=6 {
            for (&node, part) in skin.parts(face).unwrap() {
                for (sum, c) in all.iter_mut().zip(outward_of(part)) {
                    *sum += c;
                }
                volume += dot(mesh.nodes()[node as usize], outward_of(part)) / 3.0;
            }
        }
        near(all, [0.0; 3], 1e-11);
        assert!((volume - 24_000.0).abs() < 1e-9, "{volume}");
    }
}

/// A facet has the same parts wherever it stands, and an element the same volumes. These places
/// are whole 32nds of a millimetre, 10 m from the origin along each axis too, so a double holds
/// each of them, and how far each is from another, exactly: the parts are the same to the bit.
/// Summed from places as they stand, a side 1/16 mm long there would lose five of a pair's 32
/// digits. The block is that thin, flat and then bent.
#[test]
fn a_facet_far_from_the_origin_has_the_same_parts() {
    let cells = [4, 2, 1];
    for bend in [0.0, 1.0 / 64.0] {
        let [here, there] = [0.0, 10_000.0].map(|from| {
            block(cells, |[u, v, w]| {
                let [x, y] = [64.0 * u, 16.0 * v];
                [x + from, y - from, w / 16.0 + bend * x * x / 16.0 + from]
            })
        });
        let [here, there] = [&here, &there].map(|mesh| {
            let sound = Sound::unchecked(mesh, &facets(cells));
            let skin = Skin::new(&sound);
            let parts = |face| skin.parts(face).unwrap().clone();
            ([1, 2, 3, 4, 5, 6].map(parts), volumes_of(mesh))
        });
        assert_eq!(here, there);
    }
}

/// Each is the mesher's mistake, and none a panic or a face with no load.
#[test]
fn a_facet_that_isnt_a_side_of_one_element_is_refused() {
    let refused = |mesh: &Mesh, facets: &[Facet]| outward(mesh, facets).unwrap_err().cause;
    let facet = |nodes| Facet { face: 1, nodes };
    let mesh = one_element();
    // The middle of another side of the element, and a node past the mesh.
    assert_eq!(
        refused(&mesh, &[facet([0, 1, 2, 4, 5, 9])]),
        "a facet of a study's mesh, of nodes 1, 2, 3, 5, 6, and 10, is no element's side"
    );
    assert_eq!(
        refused(&mesh, &[facet(BOTTOM), facet([0, 1, 2, 4, 5, u32::MAX])]),
        "a facet of a study's mesh, of nodes 1, 2, 3, 5, 6, and 4294967296, is no element's side"
    );
    // Its corners in another order are the same facet.
    assert_eq!(
        refused(&mesh, &[facet(BOTTOM), facet([2, 1, 0, 5, 4, 6])]),
        "a facet of a study's mesh, of nodes 3, 2, 1, 6, 5, and 7, is given twice"
    );
    // Two elements on either side of the first one's slanted side.
    let mut nodes = mesh.nodes().to_vec();
    nodes.extend([
        [10.0; 3],
        [10.0, 5.0, 5.0],
        [5.0, 10.0, 5.0],
        [5.0, 5.0, 10.0],
    ]);
    let elements = vec![mesh.elements()[0], [1, 2, 3, 10, 5, 9, 8, 11, 12, 13]];
    let two = Mesh::new(nodes, elements).unwrap();
    assert!(refused(&two, &[facet(SLANTED)]).ends_with(" is inside it, between two elements"));
    assert!(outward(&two, &[facet(BOTTOM)]).is_ok());
    let one = Sound::unchecked(&mesh, &[facet(BOTTOM)]);
    let one = Skin::new(&one);
    assert_eq!(
        one.parts(4).unwrap_err().message(),
        "a study's mesh has no facet on face 4 of its body"
    );
}
