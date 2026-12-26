//! Meshes no mesher should answer with: any one number of it wrong, an entry missing or given
//! twice, nodes on top of each other, and places at the ends of what a double holds.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::super::*;
use super::block::Case;
use super::hostile::finite;
use super::mended::{ENDS, fourteen, turned};
use super::meshed::{pyramid, sides_of_the_pyramid};

/// What the pyramid is refused for once `change` is made to it, which is said in words that
/// are a mesh's own and names no face that isn't there.
#[track_caller]
fn refused(what: &str, change: impl FnOnce(&mut Meshed)) -> Unsound {
    let mut meshed = pyramid();
    change(&mut meshed);
    let Err(unsound) = meshed.check(&sides_of_the_pyramid()) else {
        panic!("taken, with {what}");
    };
    let Unsound { cause, faces } = &unsound;
    assert!(cause.contains("a study's mesh"), "{what}: {cause}");
    assert!(faces.iter().all(|face| (1..=5).contains(face)), "{what}");
    unsound
}

/// Every number in a mesh that says which node, face, edge, or body.
fn numbers(meshed: &mut Meshed) -> Vec<&mut u32> {
    let mut all: Vec<_> = meshed.elements.iter_mut().flatten().collect();
    for (body, facet) in &mut meshed.facets {
        all.extend([body, &mut facet.face]);
        all.extend(&mut facet.nodes);
    }
    for piece in &mut meshed.pieces {
        all.push(&mut piece.edge);
        all.extend(&mut piece.nodes);
    }
    all
}

/// None of the hundred is there for nothing: each is in turn every other number there is one
/// of, the first there isn't, and the greatest. An element's nodes are all on its facets here,
/// and every facet has a piece; no side of one is another's but for one node; and no two edges
/// join the same two faces.
#[test]
fn a_mesh_with_any_one_number_wrong_is_refused() {
    let count = numbers(&mut pyramid()).len();
    assert_eq!(count, 2 * 10 + 6 * (2 + 6) + 8 * (1 + 3));
    for at in 0..count {
        for wrong in (0..=14).chain([i32::MAX as u32, u32::MAX - 1, u32::MAX]) {
            if *numbers(&mut pyramid())[at] != wrong {
                refused(&format!("number {at} as {wrong}"), |mesh| {
                    *numbers(mesh)[at] = wrong;
                });
            }
        }
    }
}

/// So is one with an entry of any of its lists missing, or there twice.
#[test]
fn a_mesh_with_any_entry_missing_or_twice_is_refused() {
    let Meshed {
        nodes,
        elements,
        facets,
        pieces,
    } = pyramid();
    for (at, node) in nodes.into_iter().enumerate() {
        refused("a node missing", |mesh| {
            mesh.nodes.remove(at);
        });
        refused("a node twice", |mesh| mesh.nodes.insert(at, node));
    }
    for (at, element) in elements.into_iter().enumerate() {
        refused("an element missing", |mesh| {
            mesh.elements.remove(at);
        });
        refused("an element twice", |mesh| mesh.elements.push(element));
    }
    for (at, facet) in facets.into_iter().enumerate() {
        refused("a facet missing", |mesh| {
            mesh.facets.remove(at);
        });
        refused("a facet twice", |mesh| mesh.facets.push(facet));
    }
    for (at, piece) in pieces.into_iter().enumerate() {
        refused("a piece missing", |mesh| {
            mesh.pieces.remove(at);
        });
        refused("a piece twice", |mesh| mesh.pieces.push(piece));
    }
    let open = refused("no facets", |mesh| mesh.facets.clear());
    let said = "in a study's mesh, the side with corners 1, 2, and 3 is on one element alone, and no \
                facet";
    assert_eq!((open.cause.as_str(), open.faces.len()), (said, 0));
}

/// Any two of the pyramid's corners at one place leave an element flat, or turn one over. All
/// its nodes at one place leave both flat.
#[test]
fn corners_on_top_of_each_other_are_refused() {
    let folded = "elements of a study's mesh are inverted, ";
    for at in 0..5 {
        for other in (0..5).filter(|other| *other != at) {
            let what = format!("corner {at} on {other}");
            let unsound = refused(&what, |mesh| mesh.nodes[at] = mesh.nodes[other]);
            assert!(unsound.cause.starts_with(folded), "{}", unsound.cause);
            assert!(!unsound.faces.is_empty(), "{what}");
        }
    }
    let one = refused("one place", |mesh| mesh.nodes.fill([3.0; 3]));
    assert!(one.cause.ends_with(" 2 of 2"), "{}", one.cause);
}

/// A determinant is a length cubed, so it's there at 10⁹⁰ mm and at 10⁻⁹⁰. At 10¹¹⁰ it's
/// past what a double holds, and at 10⁻¹²⁰ under it: no mesh to work with, and no panic.
#[test]
fn a_mesh_past_a_doubles_reach_is_refused() {
    let sized = |size: f64| {
        let mut meshed = pyramid();
        for at in &mut meshed.nodes {
            *at = at.map(|c| c * size);
        }
        meshed.check(&sides_of_the_pyramid())
    };
    for size in [1e-90, 1e-6, 1e6, 1e90] {
        assert_eq!(
            *sized(size).unwrap().straightened(),
            Straightened::default()
        );
    }
    for size in [1e-120, 1e110] {
        let cause = sized(size).unwrap_err().cause;
        assert!(cause.ends_with(" 2 of 2"), "{cause}");
    }
}

/// An edge's number is only its name, so any will do that the body and the pieces both have.
/// The body's faces are what they're given as: none, and there's no face for a facet.
#[test]
fn the_bodys_own_numbers_are_taken_as_they_are() {
    let names = [0, 9, u32::MAX, 7, 6, 5, 4, 3];
    let name = |edge: u32| names[edge as usize - 1];
    let sides = sides_of_the_pyramid();
    let sides: Vec<Vec<u32>> = sides
        .iter()
        // Each of them twice, too.
        .map(|edges| edges.iter().chain(edges).map(|edge| name(*edge)).collect())
        .collect();
    let mut meshed = pyramid();
    for piece in &mut meshed.pieces {
        piece.edge = name(piece.edge);
    }
    assert!(meshed.check(&sides).is_ok());
    let none = pyramid().check(&[]).unwrap_err();
    assert!(
        none.cause
            .ends_with(" is on face 1 of its body, which has 0")
    );
}

/// How a node is moved from its place in the pyramid.
#[derive(Debug, Clone, Copy)]
enum Moved {
    Not,
    By([f64; 3]),
    To([f64; 3]),
}

fn moved() -> impl Strategy<Value = Moved> {
    let part = || prop::sample::select(vec![0.0, 0.5, -1.0, 2.0, -3.0, 4.0, 1e-9, 5e-324]);
    prop_oneof![
        3 => Just(Moved::Not),
        3 => [part(), part(), part()].prop_map(Moved::By),
        1 => [finite(), finite(), finite()].prop_map(Moved::To),
    ]
}

impl Moved {
    fn put(self, at: [f64; 3]) -> [f64; 3] {
        match self {
            Moved::Not => at,
            Moved::By(by) => [0, 1, 2].map(|axis| at[axis] + by[axis]),
            Moved::To(to) => to,
        }
    }
}

/// The pyramid with its nodes from `first` on moved.
fn with(first: usize, moves: &[Moved]) -> Meshed {
    let mut meshed = pyramid();
    for (at, moved) in meshed.nodes[first..].iter_mut().zip(moves) {
        *at = moved.put(*at);
    }
    meshed
}

/// Each element's least determinant at the fourteen points, worked apart from the code, and
/// what rounding could make of one that's 0: anything, where it's near a double's greatest.
fn least(nodes: &[[f64; 3]]) -> [(f64, f64); 2] {
    [0, 1].map(|element| {
        let places = pyramid().elements[element].map(|node| nodes[node as usize]);
        let sizes = places.iter().flatten().map(|c| c.abs());
        let most = sizes.fold(0.0, f64::max);
        let turned = fourteen().map(|at| turned(&places, at));
        let least = turned.into_iter().fold(f64::INFINITY, f64::min);
        let cubed = if most > 1e100 {
            f64::INFINITY
        } else {
            most * most * most
        };
        (least, 1e-10 * cubed)
    })
}

/// A mesh that was taken is one with nothing folded in it, that's taken again as it is, and
/// that its deck says to the bit.
fn settled(sound: &Sound) {
    for (least, rounding) in least(sound.mesh().nodes()) {
        assert!(least >= -rounding, "{least}");
    }
    let again = Meshed {
        nodes: sound.mesh().nodes().to_vec(),
        // In the order they were taken in.
        elements: sound.mesh().elements().to_vec(),
        ..pyramid()
    };
    let again = again.check(&sides_of_the_pyramid()).unwrap();
    assert_eq!(again.mesh(), sound.mesh());
    assert_eq!(*again.straightened(), Straightened::default());
    assert_eq!(Case::new(sound.mesh().clone()).deck().mesh, *sound.mesh());
}

/// Whether `cause` is that a middle is too far away, and `meshed` has a node that is. A
/// double holds the squares of three parts of 7 × 10¹⁵³ added up, and a middle and its edge
/// can be half of that each way.
fn too_far(cause: &str, meshed: &Meshed) -> bool {
    let mut places = meshed.nodes.iter().flatten();
    cause.starts_with("elements of a study's mesh have a middle too far ")
        && places.any(|c| c.abs() > 3.5e153)
}

/// A thing or two wrong with a mesh: a number, an entry of a list left out or given again, or
/// a node's place. Each says which by a number that's taken round the list.
#[derive(Debug, Clone, Copy)]
enum Wrong {
    Number(usize, u32),
    Without(usize),
    Again(usize),
    Node(usize, Moved),
}

impl Wrong {
    fn put(self, meshed: &mut Meshed) {
        fn without<T>(list: &mut Vec<T>, at: usize) {
            if !list.is_empty() {
                list.remove(at % list.len());
            }
        }
        fn again<T: Copy>(list: &mut Vec<T>, at: usize) {
            list.extend(list.get(at % list.len().max(1)).copied());
        }
        match self {
            Wrong::Number(at, wrong) => {
                let mut numbers = numbers(meshed);
                let count = numbers.len().max(1);
                if let Some(number) = numbers.get_mut(at % count) {
                    **number = wrong;
                }
            }
            Wrong::Without(at) => match at % 3 {
                0 => without(&mut meshed.elements, at / 3),
                1 => without(&mut meshed.facets, at / 3),
                _ => without(&mut meshed.pieces, at / 3),
            },
            Wrong::Again(at) => match at % 3 {
                0 => again(&mut meshed.elements, at / 3),
                1 => again(&mut meshed.facets, at / 3),
                _ => again(&mut meshed.pieces, at / 3),
            },
            Wrong::Node(at, moved) => {
                let node = &mut meshed.nodes[at % 14];
                *node = moved.put(*node);
            }
        }
    }
}

fn wrong() -> impl Strategy<Value = Wrong> {
    let number = prop_oneof![9 => 0..14_u32, 1 => prop::sample::select(vec![14, u32::MAX])];
    prop_oneof![
        4 => (any::<usize>(), number).prop_map(|(at, wrong)| Wrong::Number(at, wrong)),
        1 => any::<usize>().prop_map(Wrong::Without),
        1 => any::<usize>().prop_map(Wrong::Again),
        2 => (any::<usize>(), moved()).prop_map(|(at, moved)| Wrong::Node(at, moved)),
    ]
}

/// What a mesh says, whatever order its lists are in, and its facets' and pieces' nodes.
type Said = (
    BTreeSet<[u32; 10]>,
    BTreeSet<(u32, BTreeSet<u32>)>,
    BTreeSet<(u32, BTreeSet<u32>)>,
);

fn said(elements: &[[u32; 10]], facets: &[Facet], pieces: &[Piece]) -> Said {
    let facets = facets.iter().map(|of| (of.face, of.nodes.into()));
    let pieces = pieces.iter().map(|of| (of.edge, of.nodes.into()));
    (
        elements.iter().copied().collect(),
        facets.collect(),
        pieces.collect(),
    )
}

/// The first element given again and then left out leaves the two in the other order, which
/// is the same mesh.
#[test]
fn the_elements_can_be_in_any_order() {
    let mut meshed = pyramid();
    Wrong::Again(0).put(&mut meshed);
    Wrong::Without(0).put(&mut meshed);
    let sound = meshed.check(&sides_of_the_pyramid()).unwrap();
    let [first, second] = pyramid().elements[..] else {
        panic!("it has two");
    };
    assert_eq!(sound.mesh().elements(), [second, first]);
    settled(&sound);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// The node is named, whatever's wrong with the rest of the mesh.
    #[test]
    fn a_place_that_isnt_one_is_refused(
        node in 0..14_usize,
        axis in 0..3_usize,
        bad in prop::sample::select(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY]),
    ) {
        let unsound = refused("a place that isn't one", |mesh| {
            mesh.nodes[node][axis] = bad;
            mesh.facets.clear();
        });
        let said = format!("node {} of a study's mesh isn't at a finite place", node + 1);
        prop_assert_eq!(unsound.cause, said);
    }

    /// With its corners in place no element is inverted, so wherever the middles are the mesh
    /// is mended: each is left where it was, or is halfway along its edge. It's refused only
    /// where one is some 10¹⁵⁴ mm away, and how far has no number.
    #[test]
    fn middles_anywhere_at_all_are_mended(moves in prop::array::uniform9(moved())) {
        let bent = with(5, &moves);
        let sound = match bent.clone().check(&sides_of_the_pyramid()) {
            Ok(sound) => sound,
            Err(Unsound { cause, .. }) => {
                prop_assert!(too_far(&cause, &bent), "{cause}");
                return Ok(());
            }
        };
        settled(&sound);
        let nodes = sound.mesh().nodes();
        prop_assert_eq!(&nodes[..5], &bent.nodes[..5]);
        for ((at, given), half) in nodes.iter().zip(&bent.nodes).zip(pyramid().nodes) {
            // To the digits a deck has room for.
            let left = at.iter().zip(given).all(|(at, given)| {
                (at - given).abs() <= 5e-13 * given.abs() + f64::MIN_POSITIVE
            });
            prop_assert!(left || *at == half, "{at:?}, given {given:?}");
        }
        let Straightened { elements, farthest, .. } = *sound.straightened();
        prop_assert!(farthest.is_finite());
        prop_assert_eq!(elements == 0, farthest == 0.0);
    }

    /// Wherever the corners are too, a mesh that's taken has nothing folded in it, and one is
    /// refused only where an element is folded with its edges straight, or a node is past
    /// measuring from.
    #[test]
    fn corners_anywhere_are_taken_or_refused_for_what_they_are(
        moves in prop::collection::vec(moved(), 14),
    ) {
        let bent = with(0, &moves);
        let mut straight = bent.nodes.clone();
        for has in &bent.elements {
            for (ends, middle) in ENDS.iter().zip(&has[4..]) {
                let [a, b] = ends.map(|corner| straight[has[corner] as usize]);
                straight[*middle as usize] = [0, 1, 2].map(|axis| (a[axis] + b[axis]) / 2.0);
            }
        }
        match bent.clone().check(&sides_of_the_pyramid()) {
            Ok(sound) => settled(&sound),
            Err(Unsound { cause, faces }) => {
                prop_assert!(!faces.is_empty());
                let mut least = least(&straight).into_iter();
                let inverted = cause.starts_with("elements of a study's mesh are inverted, ")
                    && least.any(|(least, rounding)| least <= rounding);
                prop_assert!(inverted || too_far(&cause, &bent), "{cause}");
            }
        }
    }

    /// Up to three things wrong at once: the mesh is refused, or it's the same one, its lists
    /// or a facet's or a piece's nodes in another order, with nothing folded in it. (Four can
    /// make another one of the same body: half the base said to be on the side beside it, and
    /// the pieces of that side's edges given to suit.)
    #[test]
    fn a_mesh_with_a_few_things_wrong_is_refused_or_the_same(
        wrongs in prop::collection::vec(wrong(), 1..=3),
    ) {
        let mut meshed = pyramid();
        for wrong in wrongs {
            wrong.put(&mut meshed);
        }
        match meshed.check(&sides_of_the_pyramid()) {
            Ok(sound) => {
                settled(&sound);
                let given = pyramid();
                let facets: Vec<_> = given.facets.iter().map(|(_, facet)| *facet).collect();
                prop_assert_eq!(
                    said(sound.mesh().elements(), sound.facets(), sound.pieces()),
                    said(&given.elements, &facets, &given.pieces)
                );
            }
            Err(Unsound { cause, .. }) => {
                prop_assert!(cause.contains("a study's mesh"), "{cause}");
            }
        }
    }
}
