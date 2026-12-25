//! Each check of what a mesher answers, failed in turn on two elements put together by hand
//! (docs/design/simulation.md, section 4.1).

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::vec3::{cross, dot, sub};

use super::super::*;
use super::block::{Case, block};
use super::body::facets;
use super::decks::one_element;

/// A pyramid 8 mm along each side of its base and 8 high, its apex over a corner of the base,
/// cut in two through that corner. Counted from 0, the base's corners are 0 to 3 and the apex
/// is 4; then come the base's four middles, that of the cut across it, and the four of the
/// edges up from its corners. Each middle is at its edge's.
pub(super) fn pyramid() -> Meshed {
    let on = |face, nodes| (1, Facet { face, nodes });
    let along = |edge, nodes| Piece { edge, nodes };
    Meshed {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [8.0, 0.0, 0.0],
            [8.0, 8.0, 0.0],
            [0.0, 8.0, 0.0],
            [0.0, 0.0, 8.0],
            [4.0, 0.0, 0.0],
            [8.0, 4.0, 0.0],
            [4.0, 8.0, 0.0],
            [0.0, 4.0, 0.0],
            [4.0, 4.0, 0.0],
            [0.0, 0.0, 4.0],
            [4.0, 0.0, 4.0],
            [4.0, 4.0, 4.0],
            [0.0, 4.0, 4.0],
        ],
        elements: vec![
            [0, 1, 2, 4, 5, 6, 9, 10, 11, 12],
            [0, 2, 3, 4, 9, 7, 8, 10, 12, 13],
        ],
        facets: vec![
            on(1, [0, 1, 2, 5, 6, 9]),
            on(1, [0, 2, 3, 9, 7, 8]),
            on(2, [0, 1, 4, 5, 11, 10]),
            on(3, [1, 2, 4, 6, 12, 11]),
            on(4, [2, 3, 4, 7, 13, 12]),
            on(5, [3, 0, 4, 8, 10, 13]),
        ],
        pieces: vec![
            along(1, [0, 1, 5]),
            along(2, [1, 2, 6]),
            along(3, [2, 3, 7]),
            along(4, [3, 0, 8]),
            along(5, [0, 4, 10]),
            along(6, [1, 4, 11]),
            along(7, [2, 4, 12]),
            along(8, [3, 4, 13]),
        ],
    }
}

/// The edges of each of the pyramid's faces: its base, and then its sides round it.
pub(super) fn sides_of_the_pyramid() -> Vec<Vec<u32>> {
    vec![
        vec![1, 2, 3, 4],
        vec![1, 6, 5],
        vec![2, 7, 6],
        vec![3, 8, 7],
        vec![4, 5, 8],
    ]
}

/// The two faces that each of a block's twelve edges joins, by [`facets`]' numbers.
const JOINS: [[u32; 2]; 12] = [
    [1, 3],
    [1, 4],
    [1, 5],
    [1, 6],
    [2, 3],
    [2, 4],
    [2, 5],
    [2, 6],
    [3, 5],
    [3, 6],
    [4, 5],
    [4, 6],
];

/// The edges of each of a block's faces.
pub(super) fn sides_of_a_block() -> Vec<Vec<u32>> {
    let of = |face| {
        let edges = (1..).zip(JOINS).filter(|(_, joins)| joins.contains(&face));
        edges.map(|(edge, _)| edge).collect()
    };
    (1..=6).map(of).collect()
}

/// What a mesher would answer for [`block`]'s mesh.
pub(super) fn whole(cells: [usize; 3], place: impl Fn([f64; 3]) -> [f64; 3]) -> Meshed {
    let mesh = block(cells, place);
    let facets = facets(cells);
    let mut sides: BTreeMap<[u32; 3], BTreeSet<u32>> = BTreeMap::new();
    for &Facet { face, nodes } in &facets {
        let [a, b, c, ab, bc, ca] = nodes;
        for mut side in [[a, b, ab], [b, c, bc], [c, a, ca]] {
            side.sort_unstable();
            sides.entry(side).or_default().insert(face);
        }
    }
    let pieces = sides.into_iter().filter_map(|(nodes, on)| {
        let (edge, _) = (1..)
            .zip(JOINS)
            .find(|(_, joins)| on == BTreeSet::from(*joins))?;
        Some(Piece { edge, nodes })
    });
    Meshed {
        nodes: mesh.nodes().to_vec(),
        elements: mesh.elements().to_vec(),
        facets: facets.into_iter().map(|facet| (1, facet)).collect(),
        pieces: pieces.collect(),
    }
}

fn because(cause: &str, faces: &[u32]) -> Unsound {
    Unsound {
        cause: cause.to_string(),
        faces: faces.to_vec(),
    }
}

/// What the pyramid's mesh is refused for once `change` is made to it.
#[track_caller]
fn refused(change: impl FnOnce(&mut Meshed)) -> Unsound {
    let mut meshed = pyramid();
    change(&mut meshed);
    meshed.check(&sides_of_the_pyramid()).unwrap_err()
}

/// Everything in it is as the mesher gave it, and nothing straightened.
#[test]
fn a_whole_mesh_is_taken_as_it_came() {
    let given = pyramid();
    let sound = given.clone().check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(sound.mesh().nodes(), given.nodes);
    assert_eq!(sound.mesh().elements(), given.elements);
    let facets: Vec<_> = given.facets.iter().map(|(_, facet)| *facet).collect();
    assert_eq!(sound.facets(), facets);
    assert_eq!(sound.pieces(), given.pieces);
    assert_eq!(*sound.straightened(), Straightened::default());
}

/// A block of 4 by 3 by 2 cells, some of whose nodes are inside it. A cell is six elements,
/// 144; each side of one on the block's skin is two facets, 2 · 2 (12 + 8 + 6); and each of
/// its edges on one of the block's is a piece, 4 (4 + 3 + 2).
#[test]
fn a_mesh_with_nodes_inside_it_passes() {
    let given = whole([4, 3, 2], |[x, y, z]| [4.0 * x, 3.0 * y, 2.0 * z]);
    assert_eq!(given.elements.len(), 144);
    assert_eq!(given.facets.len(), 104);
    assert_eq!(given.pieces.len(), 36);
    let sound = given.clone().check(&sides_of_a_block()).unwrap();
    assert_eq!(sound.mesh().nodes(), given.nodes);
    assert_eq!(*sound.straightened(), Straightened::default());
}

/// A mesh is one solid's own: each of its nodes is there, somewhere, and in an element.
#[test]
fn every_node_is_finite_and_in_an_element() {
    let none = refused(|mesh| mesh.elements.clear());
    assert_eq!(none, because("a study's mesh has no element", &[]));
    let nothing = Meshed::default().check(&[]).unwrap_err();
    assert_eq!(nothing, because("a study's mesh has no element", &[]));
    for place in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            refused(|mesh| mesh.nodes[7][1] = place),
            because("node 8 of a study's mesh isn't at a finite place", &[])
        );
    }
    assert_eq!(
        refused(|mesh| mesh.elements[1][4] = 14),
        because(
            "element 2 of a study's mesh has node 15, and the mesh has 14",
            &[]
        )
    );
    assert_eq!(
        refused(|mesh| mesh.nodes.push([1.0; 3])),
        because("node 15 of a study's mesh is in no element", &[])
    );
}

/// The cut across the base is both elements' edge. Where each gives it a middle of its own
/// the mesh is open there, though the two are at one place.
#[test]
fn an_edge_has_one_middle() {
    let two = refused(|mesh| {
        mesh.nodes.push(mesh.nodes[9]);
        mesh.elements[1][4] = 14;
    });
    assert_eq!(
        two,
        because(
            "in a study's mesh, nodes 1 and 3 have two middles between them, nodes 10 and 15",
            &[]
        )
    );
}

/// Gmsh's order has an element's last two middles the other way round, so the one between the
/// second and fourth corners, which the other element has too, is given to the third and
/// fourth.
#[test]
fn an_element_in_another_order_is_refused() {
    assert_eq!(
        refused(|mesh| mesh.elements[1].swap(8, 9)),
        because(
            "in a study's mesh, node 13 is the middle between nodes 3 and 5, and between nodes 4 and 5",
            &[]
        )
    );
}

/// Straightening moves middles, so none may be a corner, or be two edges' of one element.
#[test]
fn a_middle_is_one_edges_alone() {
    assert_eq!(
        refused(|mesh| mesh.elements[0][6] = 3),
        because(
            "in a study's mesh, node 4 is a corner, and the middle between nodes 1 and 3",
            &[]
        )
    );
    assert_eq!(
        refused(|mesh| mesh.elements[0][6] = 5),
        because(
            "in a study's mesh, node 6 is the middle between nodes 1 and 2, and between nodes 1 and 3",
            &[]
        )
    );
}

/// A body here has the number 1, and its faces 1 to 5.
#[test]
fn a_facet_is_on_a_face_of_the_body() {
    let of = "a facet of a study's mesh, of nodes 1, 2, 5, 6, 12, and 11, is on";
    for body in [0, 2, u32::MAX] {
        assert_eq!(
            refused(|mesh| mesh.facets[2].0 = body),
            because(&format!("{of} body {body}, and the mesh is of one"), &[])
        );
    }
    for face in [0, 6, u32::MAX] {
        assert_eq!(
            refused(|mesh| mesh.facets[2].1.face = face),
            because(&format!("{of} face {face} of its body, which has 5"), &[])
        );
    }
}

/// Each names the face the facet says it's on.
#[test]
fn a_facet_is_the_side_of_one_element() {
    let facet = |face, nodes| (1, Facet { face, nodes });
    // The same six nodes, from another corner and the other way round.
    assert_eq!(
        refused(|mesh| mesh.facets.push(facet(4, [4, 2, 1, 12, 6, 11]))),
        because(
            "a facet of a study's mesh, of nodes 5, 3, 2, 13, 7, and 12, is given twice",
            &[4]
        )
    );
    // Its middles are another side's.
    assert_eq!(
        refused(|mesh| mesh.facets[3].1.nodes[3] = 13),
        because(
            "a facet of a study's mesh, of nodes 2, 3, 5, 12, 13, and 14, is no element's side",
            &[3]
        )
    );
    // The cut between the two elements.
    let inside = refused(|mesh| mesh.facets.push(facet(1, [0, 2, 4, 9, 12, 10])));
    assert_eq!(inside.faces, [1]);
    assert!(
        inside
            .cause
            .ends_with(" is inside it, between two elements"),
        "{}",
        inside.cause
    );
}

/// The faces named are those with any of the side's three corners.
#[test]
fn a_mesh_is_closed() {
    assert_eq!(
        refused(|mesh| {
            mesh.facets.remove(1);
        }),
        because(
            "in a study's mesh, the side with corners 1, 3, and 4 is on one element alone, and no facet",
            &[1, 2, 3, 4, 5]
        )
    );
    // A third element on the cut between the two, its other three sides facets. Where its
    // nodes are isn't read until every check here is passed.
    let crowded = refused(|mesh| {
        mesh.nodes.extend([[1.0; 3]; 4]);
        mesh.elements.push([0, 2, 14, 4, 9, 15, 16, 10, 12, 17]);
        for nodes in [
            [0, 2, 14, 9, 15, 16],
            [2, 14, 4, 15, 17, 12],
            [14, 0, 4, 16, 10, 17],
        ] {
            mesh.facets.push((1, Facet { face: 1, nodes }));
        }
    });
    assert_eq!(
        crowded,
        because(
            "in a study's mesh, the side with corners 1, 3, and 5 is on more than two elements",
            &[1, 2, 3, 4, 5]
        )
    );
}

/// An open side at one corner of a block is said to be on the three faces that meet there, and
/// one inside it on none. The first facet is of the first cell, which is at the block's least
/// corner, and has that corner. The 22nd cell is one in from there on every axis, so none of
/// its elements reaches a face of a block of four cells each way.
#[test]
fn an_open_side_names_the_faces_it_reaches() {
    let cells = [4, 4, 4];
    let mut corner = whole(cells, |at| at);
    corner.facets.remove(0);
    let open = corner.check(&sides_of_a_block()).unwrap_err();
    assert!(
        open.cause
            .ends_with(" is on one element alone, and no facet")
    );
    assert_eq!(open.faces, [1, 3, 5]);
    let mut inside = whole(cells, |at| at);
    inside.elements.remove(21 * 6);
    let open = inside.check(&sides_of_a_block()).unwrap_err();
    assert!(
        open.cause
            .ends_with(" is on one element alone, and no facet")
    );
    assert!(open.faces.is_empty(), "{:?}", open.faces);
}

/// The same four corners given to two elements, off by themselves: every side is on both, so
/// none is open and none is a facet. The second time they're in the same order, or with the
/// last three turned round once, or inside out. No side joins either to the pyramid, and
/// neither has a node on a face. There are as many of them as of the pyramid's, whose sides
/// come first, so they're the ones apart, whichever elements do.
#[test]
fn an_element_given_twice_by_itself_is_refused() {
    for second in [
        [14, 15, 16, 17, 18, 19, 20, 21, 22, 23],
        [14, 16, 17, 15, 20, 23, 21, 18, 19, 22],
        [15, 14, 16, 17, 18, 20, 19, 22, 21, 23],
    ] {
        for by in 0..4 {
            let twice = refused(|mesh| {
                mesh.nodes.extend(one_element().nodes());
                mesh.elements.push([14, 15, 16, 17, 18, 19, 20, 21, 22, 23]);
                mesh.elements.push(second);
                mesh.elements.rotate_left(by);
            });
            let apart = "elements of a study's mesh aren't joined to the rest by any side: 2 of 4";
            assert_eq!(twice, because(apart, &[]), "turned round by {by}");
        }
    }
}

/// A block whose skin is all one face, with an element more on one of its top's facets, the
/// right way out whichever way it lies: its fourth corner is 2 mm above one of the facet's, or
/// 2 mm below. Above, it's a part of the body. Below, it's on the same side of the facet as the
/// element that was there, though every side is on two elements or is a facet. Above but
/// inside out, it's on that side by its corners' order too, and is said to be inverted.
#[test]
fn an_element_folded_back_over_the_next_is_refused() {
    let stacked = |up: f64, right_way_out: bool| {
        let mut meshed = whole([2, 2, 2], |at| at.map(|c| 16.0 * c));
        meshed.pieces.clear();
        let top = |facet: &Facet| facet.nodes.map(|node| meshed.nodes[node as usize][2]);
        let mut facets = meshed.facets.iter();
        let at = facets.position(|(_, facet)| top(facet) == [16.0; 6]);
        let (_, Facet { nodes, .. }) = meshed.facets.remove(at.unwrap());
        let [a, b, c, ab, bc, ca] = nodes;
        let [d, ad, bd, cd] = [0, 1, 2, 3].map(|more| meshed.nodes.len() as u32 + more);
        let [p, q, r] = [a, b, c].map(|node| meshed.nodes[node as usize]);
        let s = [p[0], p[1], p[2] + up];
        let half = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|axis| (a[axis] + b[axis]) / 2.0);
        meshed.nodes.extend([s, half(p, s), half(q, s), half(r, s)]);
        let out = dot(cross(sub(q, p), sub(r, p)), sub(s, p)) > 0.0;
        meshed.elements.push(if out == right_way_out {
            [a, b, c, d, ab, bc, ca, ad, bd, cd]
        } else {
            [b, a, c, d, ab, ca, bc, bd, ad, cd]
        });
        let more = [
            [a, b, d, ab, bd, ad],
            [b, c, d, bc, cd, bd],
            [c, a, d, ca, ad, cd],
        ];
        let more = more.map(|nodes| (1, Facet { face: 1, nodes }));
        meshed.facets.extend(more);
        for (_, facet) in &mut meshed.facets {
            facet.face = 1;
        }
        let mut corners = [a, b, c].map(|node| node + 1);
        corners.sort_unstable();
        (meshed, corners)
    };
    let (above, _) = stacked(2.0, true);
    let sound = above.clone().check(&[vec![]]).unwrap();
    assert_eq!(sound.mesh().nodes(), above.nodes);
    assert_eq!(sound.mesh().elements(), above.elements);
    assert_eq!(*sound.straightened(), Straightened::default());
    let (below, [a, b, c]) = stacked(-2.0, true);
    let of = "in a study's mesh, two elements overlap, both on one side of the side with corners";
    assert_eq!(
        below.check(&[vec![]]).unwrap_err(),
        because(&format!("{of} {a}, {b}, and {c}"), &[1])
    );
    let (inverted, _) = stacked(2.0, false);
    assert_eq!(
        inverted.check(&[vec![]]).unwrap_err(),
        because(
            "elements of a study's mesh are inverted, folded with their edges straight: 1 of 49",
            &[1]
        )
    );
}

/// A body is one solid, so its mesh is one piece, joined by its elements' sides: not the
/// pyramid twice, each with nodes of its own, which would halve every stress and balance the
/// loads; nor two that have only their apexes in common, or only an edge.
#[test]
fn a_body_meshed_twice_is_refused() {
    for shared in [&[][..], &[4], &[0, 4, 10]] {
        let twice = refused(|mesh| {
            let other = pyramid();
            let mut numbers = Vec::new();
            for (node, at) in (0..).zip(other.nodes) {
                if shared.contains(&node) {
                    numbers.push(node);
                } else {
                    numbers.push(mesh.nodes.len() as u32);
                    mesh.nodes.push(at);
                }
            }
            let more = |node: u32| numbers[node as usize];
            let elements = other.elements.iter().map(|has| has.map(more));
            mesh.elements.extend(elements);
            for (body, Facet { face, nodes }) in other.facets {
                let nodes = nodes.map(more);
                mesh.facets.push((body, Facet { face, nodes }));
            }
            for Piece { edge, nodes } in other.pieces {
                let nodes = nodes.map(more);
                // The one that both have is given once.
                if nodes != [0, 4, 10] {
                    mesh.pieces.push(Piece { edge, nodes });
                }
            }
        });
        let apart = "elements of a study's mesh aren't joined to the rest by any side: 2 of 4";
        assert_eq!(twice, because(apart, &[1, 2, 3, 4, 5]), "{shared:?}");
    }
}

/// Nor is it the pyramid with an element by itself, whose sides are all said to be on the
/// base. That's the one that's apart, whether its nodes and it come last or first.
#[test]
fn an_element_off_by_itself_is_refused() {
    let alone = one_element();
    let facets = [
        [0, 1, 2, 4, 5, 6],
        [0, 1, 3, 4, 8, 7],
        [1, 2, 3, 5, 9, 8],
        [2, 0, 3, 6, 7, 9],
    ];
    let facets = facets.map(|nodes| (1, Facet { face: 1, nodes }));
    let one = Meshed {
        nodes: alone.nodes().to_vec(),
        elements: alone.elements().to_vec(),
        facets: facets.to_vec(),
        pieces: vec![],
    };
    for [first, second] in [[pyramid(), one.clone()], [one, pyramid()]] {
        let mut both = first;
        let more = |node: u32| node + both.nodes.len() as u32;
        let elements = second.elements.iter().map(|has| has.map(more));
        both.elements.extend(elements);
        let facets = second.facets.iter().map(|&(body, Facet { face, nodes })| {
            let nodes = nodes.map(more);
            (body, Facet { face, nodes })
        });
        both.facets.extend(facets);
        let pieces = second.pieces.iter().map(|&Piece { edge, nodes }| {
            let nodes = nodes.map(more);
            Piece { edge, nodes }
        });
        both.pieces.extend(pieces);
        both.nodes.extend(second.nodes);
        let apart = "elements of a study's mesh aren't joined to the rest by any side: 1 of 3";
        assert_eq!(
            both.check(&sides_of_the_pyramid()).unwrap_err(),
            because(apart, &[1])
        );
    }
}

/// Every piece but the one with the most elements is apart: here two elements, each by
/// itself, one's sides on the base and the other's on the first of the sides round it.
#[test]
fn elements_each_by_itself_are_all_apart() {
    let strays = refused(|mesh| {
        for face in [1, 2] {
            let first = mesh.nodes.len() as u32;
            mesh.nodes.extend(one_element().nodes());
            let has = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
            mesh.elements.push(has.map(|node| first + node));
            for nodes in [
                [0, 1, 2, 4, 5, 6],
                [0, 1, 3, 4, 8, 7],
                [1, 2, 3, 5, 9, 8],
                [2, 0, 3, 6, 7, 9],
            ] {
                let nodes = nodes.map(|node| first + node);
                mesh.facets.push((1, Facet { face, nodes }));
            }
        }
    });
    let apart = "elements of a study's mesh aren't joined to the rest by any side: 2 of 4";
    assert_eq!(strays, because(apart, &[1, 2]));
}

/// Every face without a facet is named, whether its facets say they're on another or the body
/// has more faces than the mesh was made for.
#[test]
fn every_face_has_a_facet() {
    assert_eq!(
        refused(|mesh| mesh.facets[4].1.face = 3),
        because(
            "a study's mesh has no facet on 1 of its body's 5 faces",
            &[4]
        )
    );
    let mut seven = sides_of_the_pyramid();
    seven.extend([vec![], vec![]]);
    assert_eq!(
        pyramid().check(&seven).unwrap_err(),
        because(
            "a study's mesh has no facet on 2 of its body's 7 faces",
            &[6, 7]
        )
    );
}

/// Half the base is said to be on the side along the first edge, which joins those two. The
/// base has a facet still, and no facet is out of place. The piece of the third edge finds it.
#[test]
fn a_facet_given_another_faces_number_is_found() {
    assert_eq!(
        refused(|mesh| mesh.facets[1].1.face = 2),
        because(
            "in a study's mesh, a piece of edge 3, of nodes 3, 4, and 8, lies on faces 2 and 4, \
             and its edge on faces 1 and 4",
            &[1, 4]
        )
    );
}

/// In the middle of a face no edge's piece is there to find it, and what does is that its
/// sides are where two faces meet. The facet is on the top of a block of 3 by 3 cells, in the
/// middle one, and says it's on the bottom.
#[test]
fn a_facet_in_the_middle_of_a_face_given_anothers_number_is_found() {
    let mut meshed = whole([3, 3, 1], |at| at);
    let middle = |facet: &Facet| {
        let mut places = facet.nodes.iter().map(|&node| meshed.nodes[node as usize]);
        facet.face == 6 && places.all(|[x, y, _]| (x - 0.5).abs() < 0.2 && (y - 0.5).abs() < 0.2)
    };
    let mut facets = meshed.facets.iter();
    let at = facets.position(|(_, facet)| middle(facet)).unwrap();
    meshed.facets[at].1.face = 5;
    let found = meshed.check(&sides_of_a_block()).unwrap_err();
    assert_eq!(found.faces, [5, 6]);
    let said = "in a study's mesh, facets on faces 5 and 6 share a side, of nodes ";
    assert!(found.cause.starts_with(said), "{}", found.cause);
}

/// Where two faces meet an edge of the body runs, and has a piece there.
#[test]
fn an_edge_has_a_piece_wherever_two_faces_meet() {
    assert_eq!(
        refused(|mesh| {
            mesh.pieces.remove(3);
        }),
        because(
            "in a study's mesh, facets on faces 1 and 5 share a side, of nodes 1, 4, and 9, and \
             no edge has a piece there",
            &[1, 5]
        )
    );
    assert_eq!(refused(|mesh| mesh.pieces.clear()).faces, [1, 2]);
}

/// Each names the faces its edge joins, where the body has the edge.
#[test]
fn a_piece_is_where_its_edges_faces_meet() {
    for edge in [0, 9, u32::MAX] {
        let of = format!("in a study's mesh, a piece of edge {edge}, of nodes 2, 3, and 7,");
        assert_eq!(
            refused(|mesh| mesh.pieces[1].edge = edge),
            because(&format!("{of} is on a body that has no such edge"), &[])
        );
    }
    assert_eq!(
        refused(|mesh| mesh.pieces[0].nodes = [0, 1, 6]),
        because(
            "in a study's mesh, a piece of edge 1, of nodes 1, 2, and 7, is no facet's side",
            &[1, 2]
        )
    );
    // Across the base, between its two facets.
    assert_eq!(
        refused(|mesh| mesh.pieces[0].nodes = [0, 2, 9]),
        because(
            "in a study's mesh, a piece of edge 1, of nodes 1, 3, and 10, lies on face 1, and \
             its edge on faces 1 and 2",
            &[1, 2]
        )
    );
    // The first two edges, each given the other's number.
    let swapped = refused(|mesh| {
        mesh.pieces[0].edge = 2;
        mesh.pieces[1].edge = 1;
    });
    assert_eq!(
        swapped,
        because(
            "in a study's mesh, a piece of edge 2, of nodes 1, 2, and 6, lies on faces 1 and 2, \
             and its edge on faces 1 and 3",
            &[1, 3]
        )
    );
    let again = Piece {
        edge: 1,
        nodes: [5, 1, 0],
    };
    assert_eq!(
        refused(|mesh| mesh.pieces.push(again)),
        because(
            "in a study's mesh, a piece of edge 1, of nodes 6, 2, and 1, is where another is",
            &[1, 2]
        )
    );
}

/// A ball's one face meets itself along an edge, whose pieces are on that face alone.
#[test]
fn an_edge_can_join_a_face_to_itself() {
    let mesh = one_element();
    let on = |nodes| (1, Facet { face: 1, nodes });
    let meshed = Meshed {
        nodes: mesh.nodes().to_vec(),
        elements: mesh.elements().to_vec(),
        facets: vec![
            on([0, 1, 2, 4, 5, 6]),
            on([0, 1, 3, 4, 8, 7]),
            on([1, 2, 3, 5, 9, 8]),
            on([0, 2, 3, 6, 9, 7]),
        ],
        pieces: vec![Piece {
            edge: 1,
            nodes: [1, 4, 0],
        }],
    };
    let sound = meshed.check(&[vec![1]]).unwrap();
    assert_eq!(sound.pieces().len(), 1);
}

/// One element as a pointed cone: its side is face 1, with the rim (1), the seam (2), which
/// joins the side to itself, and the tip (3), an edge of no length, with no piece.
/// Its base is face 2, with the rim. A piece of the rim that's given the seam's number is on
/// the base too, where the seam isn't.
#[test]
fn a_cones_seam_and_tip_are_told_from_its_rim() {
    let mesh = one_element();
    let on = |face, nodes| (1, Facet { face, nodes });
    let along = |edge, nodes| Piece { edge, nodes };
    let mut cone = Meshed {
        nodes: mesh.nodes().to_vec(),
        elements: mesh.elements().to_vec(),
        facets: vec![
            on(2, [0, 1, 2, 4, 5, 6]),
            on(1, [0, 1, 3, 4, 8, 7]),
            on(1, [1, 2, 3, 5, 9, 8]),
            on(1, [0, 2, 3, 6, 9, 7]),
        ],
        pieces: vec![
            along(1, [0, 1, 4]),
            along(1, [1, 2, 5]),
            along(1, [2, 0, 6]),
            along(2, [0, 3, 7]),
        ],
    };
    let faces = [vec![1, 2, 3], vec![1]];
    assert!(cone.clone().check(&faces).is_ok());
    cone.pieces[0].edge = 2;
    assert_eq!(
        cone.check(&faces).unwrap_err(),
        because(
            "in a study's mesh, a piece of edge 2, of nodes 1, 2, and 5, lies on faces 1 and 2, \
             and its edge on face 1",
            &[1]
        )
    );
}

/// A mesher may give a facet's six nodes in any order.
#[test]
fn a_facets_nodes_can_be_in_any_order() {
    let mut meshed = pyramid();
    for (_, facet) in &mut meshed.facets {
        facet.nodes.rotate_left(2);
        facet.nodes.swap(0, 3);
    }
    let given = meshed.clone().facets.into_iter().map(|(_, facet)| facet);
    let sound = meshed.check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(sound.facets(), given.collect::<Vec<_>>());
}

/// `ccx` reads 20 characters of a number, so −1.2345678901234567 × 10⁻⁵ is put in a deck
/// with the 15 digits there's room for beside its sign, its point, and `e-5`. The node is put
/// there before anything is checked, and the deck then changes nothing.
#[test]
fn a_node_is_where_its_deck_will_say() {
    let mut meshed = pyramid();
    meshed.nodes[5] = [4.0, -1.234_567_890_123_456_7e-5, 0.0];
    let sound = meshed.check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(
        sound.mesh().nodes()[5],
        [4.0, -1.234_567_890_123_46e-5, 0.0]
    );
    assert_eq!(*sound.straightened(), Straightened::default());
    assert_eq!(Case::new(sound.mesh().clone()).deck().mesh, *sound.mesh());
}
