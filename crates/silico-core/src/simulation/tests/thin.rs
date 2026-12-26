//! Where a mesh is thinnest, by elements worked by hand (docs/design/simulation.md, section
//! 10.4).

use std::collections::{BTreeMap, BTreeSet};

use silico_protocol::vec3::{cross, dot, sub};

use super::super::skin::{SIDES, sorted};
use super::super::*;
use super::block::{block, block_of};
use super::body::facets;
use super::corrected::between;

/// The mesh of `elements`, each its four corners' places in `corners`, whichever way round.
fn of_corners(corners: &[[f64; 3]], elements: &[[usize; 4]]) -> Mesh {
    let mut nodes = corners.to_vec();
    let mut middles = BTreeMap::new();
    let elements = elements.iter().map(|&(mut has)| {
        let [a, b, c, d] = has.map(|corner| corners[corner]);
        if dot(cross(sub(b, a), sub(c, a)), sub(d, a)) < 0.0 {
            has.swap(1, 2);
        }
        let edges = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]];
        let middles = edges.map(|ends| {
            let mut ends = ends.map(|end| has[end]);
            ends.sort_unstable();
            *middles.entry(ends).or_insert_with(|| {
                let [a, b] = ends.map(|end| corners[end]);
                nodes.push(std::array::from_fn(|axis| (a[axis] + b[axis]) / 2.0));
                nodes.len() - 1
            })
        });
        let has: Vec<_> = has.iter().chain(&middles).collect();
        std::array::from_fn(|at| *has[at] as u32)
    });
    let elements = elements.collect();
    Mesh::new(nodes, elements).unwrap()
}

/// `mesh`, each side that's one element's alone on the face `of` gives of its middle.
fn skinned(mesh: &Mesh, of: impl Fn([f64; 3]) -> u32) -> Sound {
    let mut sides: BTreeMap<_, Vec<[u32; 6]>> = BTreeMap::new();
    for has in mesh.elements() {
        for side in SIDES {
            let nodes = side.map(|node| has[node]);
            let corners = sorted([nodes[0], nodes[1], nodes[2]]);
            sides.entry(corners).or_default().push(nodes);
        }
    }
    let alone = sides.into_values().filter(|on| on.len() == 1).flatten();
    let facets = alone.map(|nodes| {
        let [a, b, c] = [nodes[0], nodes[1], nodes[2]].map(|node| mesh.nodes()[node as usize]);
        let middle = std::array::from_fn(|axis| (a[axis] + b[axis] + c[axis]) / 3.0);
        Facet {
            face: of(middle),
            nodes,
        }
    });
    Sound::unchecked(mesh, &facets.collect::<Vec<_>>())
}

#[track_caller]
fn is(thinnest: &Thinnest, thick: f64, wall: Option<&[u32]>) {
    let wall = wall.map(|faces| faces.iter().copied().collect::<BTreeSet<_>>());
    assert_eq!(thinnest.wall, wall);
    assert!((thinnest.thick / thick - 1.0).abs() < 1e-9, "{thinnest:?}");
}

/// A plate 50 × 10 × 1 out of a block with a layer a micron thick inside it. That's the thinnest
/// there is, and no wall: what's on both sides of it is the block. The plate's elements have a
/// side on its top or its bottom, 6 or 5, and the corner across from that on the other; each is
/// 10 × 1 ÷ √(10² + 1²) high, or, on its end, more.
#[test]
fn the_thinnest_wall_is_told_before_whats_thinner_inside() {
    let (x, z) = ([0.0, 5.0, 5.001, 10.0, 60.0], [0.0, 10.0, 11.0, 21.0]);
    let mesh = block_of(
        [4, 1, 3],
        |[x, _, z]| x < 3 || z == 1,
        |at| [between(&x, at[0]), 10.0 * at[1], between(&z, at[2])],
    );
    let sound = skinned(&mesh, |[x, _, z]| match x > 10.0 {
        true if z == 11.0 => 6,
        true if z == 10.0 => 5,
        _ => 1,
    });
    let thinnest = sound.thinnest();
    is(&thinnest, 10.0 / 101.0_f64.sqrt(), Some(&[5, 6]));
    let [x, y, z] = thinnest.middle;
    assert!(x > 10.0 && x < 60.0 && y > 0.0 && y < 10.0 && z > 10.0 && z < 11.0);
}

/// A block's own thin layer is no wall, nor are the elements above and below it, whose corners
/// across are inside it or on a side square to them. So it's the layer's that's told.
#[test]
fn a_body_with_no_wall_is_as_thin_as_its_thinnest_element() {
    let z = [0.0, 50.0, 50.001, 100.001];
    let mesh = block([1, 1, 3], |at| {
        [100.0 * at[0], 100.0 * at[1], between(&z, at[2])]
    });
    let thinnest = Sound::unchecked(&mesh, &facets([1, 1, 3])).thinnest();
    is(&thinnest, 0.001, None);
    assert!((thinnest.middle[2] - 50.0005).abs() < 1e-3, "{thinnest:?}");
}

/// A cube of 20 cut into cells of 10, each into one element inside and one at every other of its
/// corners, the cube's own among them. The three sides that one has on the skin are square to each
/// other: it's 10 ÷ √3 high over the fourth, the thinnest there is, and no wall.
#[test]
fn a_corner_is_no_wall() {
    let at = |[x, y, z]: [usize; 3]| x + 3 * y + 9 * z;
    let corners = (0..27).map(|n| [n % 3, n / 3 % 3, n / 9].map(|c| 10.0 * f64::from(c)));
    let corners: Vec<_> = corners.collect();
    let mut elements = Vec::new();
    for cell in 0..8 {
        let mut inside = Vec::new();
        for corner in 0..8 {
            let [low, up] = [cell, corner].map(|n| [n & 1, n >> 1 & 1, n >> 2]);
            let place: [usize; 3] = std::array::from_fn(|axis| low[axis] + up[axis]);
            if place.iter().sum::<usize>() % 2 == 1 {
                inside.push(at(place));
                continue;
            }
            // And the three beside it.
            let mut has = [at(place); 4];
            for axis in 0..3 {
                let mut beside = place;
                beside[axis] = low[axis] + 1 - up[axis];
                has[axis + 1] = at(beside);
            }
            elements.push(has);
        }
        elements.push(inside.try_into().unwrap());
    }
    let sound = skinned(&of_corners(&corners, &elements), |_| 1);
    is(&sound.thinnest(), 10.0 / 3.0_f64.sqrt(), None);
}

/// One flat element by itself, 0.3 mm high over its 50 mm² bottom, has both its largest sides on
/// the skin. It lies between the faces those are on, which may be one, as a pin's is.
#[test]
fn a_wall_one_element_thick_is_between_its_two_largest_sides() {
    let corners = [
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [2.0, 2.0, 0.3],
    ];
    let mesh = of_corners(&corners, &[[0, 1, 2, 3]]);
    // The side across the bottom's slant is the largest of the three above it.
    let apart = skinned(&mesh, |[x, y, z]| match (z > 0.0, x + y > 6.0) {
        (false, _) => 4,
        (true, true) => 2,
        (true, false) => 3,
    });
    is(&apart.thinnest(), 0.3, Some(&[2, 4]));
    let one = skinned(&mesh, |_| 1);
    is(&one.thinnest(), 0.3, Some(&[1]));
    assert_eq!(one.thinnest().middle, [3.0, 3.0, 0.075]);
}

/// Section 10.4's words, with a size in millimetres however small it is, and never an exponent.
#[test]
fn what_to_do_about_a_thin_part_is_said_with_where() {
    let advice = |thick, wall| {
        let middle = [100.0, 40.0, 2.0];
        let thinnest = Thinnest {
            thick,
            middle,
            wall,
        };
        thinnest.advice()
    };
    assert_eq!(
        advice(0.000_123_4, Some([3, 7].into())),
        "most often this comes of two pieces of the body joined by a wall or a neck far thinner than either. The thinnest wall here is 0.00012 mm thick, near (100, 40, 2): thicken it, or take it away. If the body has no such joint, it may be a fault in Silico: report it with the deck, which export writes"
    );
    assert!(advice(2.04e-8, Some([3].into())).contains(" is 0.00000002 mm thick, near "));
    assert_eq!(
        advice(0.005, None),
        "most often this comes of two pieces of the body joined by a wall or a neck far thinner than either. The thinnest element here is 0.005 mm high, near (100, 40, 2). If the body has no such joint, it may be a fault in Silico: report it with the deck, which export writes"
    );
}
