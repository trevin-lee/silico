//! What a study's fixtures hold, and what they leave free (docs/design/simulation.md, sections
//! 2.3 and 2.4).

use std::collections::BTreeSet;

use silico_protocol::describe::FaceDescription;
use silico_protocol::vec3::{dot, norm};

use super::super::holds::HOLDING;
use super::super::*;
use super::block::block;
use super::body::{facets, flat, near, round, sides};
use super::judged::turned;
use crate::document::OriginAxis;

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

/// X turned towards Y by an angle whose sine is `sine`.
fn tilted(sine: f64) -> [f64; 3] {
    [(1.0 - sine * sine).sqrt(), sine, 0.0]
}

/// What rollers leave free, one on each of these normals.
pub(super) fn left(normals: &[[f64; 3]]) -> Freedom {
    let body: Vec<_> = normals.iter().map(|&normal| flat(normal, 100.0)).collect();
    let rollers: Vec<_> = (0..)
        .take(body.len())
        .map(|face| Fixture::Roller(vec![face]));
    Freedom::new(&body, &rollers.collect::<Vec<_>>()).unwrap()
}

/// Each motion as the design names it, by its axis where it has one.
fn named(freedom: &Freedom) -> Vec<String> {
    let name = |motion: &Motion| {
        let kind = match motion.kind {
            MotionKind::Slide => "slides along",
            MotionKind::Turn => "turns about",
        };
        match motion.axis() {
            Some(axis) => format!("{kind} {}", axis.as_str()),
            None => {
                let [x, y, z] = motion.direction.map(|c| (c * 1e9).round() / 1e9);
                format!("{kind} ({x}, {y}, {z})")
            }
        }
    };
    freedom.motions.iter().map(name).collect()
}

/// The design's table, each worked by hand.
#[test]
fn whats_left_free_is_named() {
    let table: [(&[[f64; 3]], &[&str]); 9] = [
        (
            &[],
            &[
                "slides along x",
                "slides along y",
                "slides along z",
                "turns about x",
                "turns about y",
                "turns about z",
            ],
        ),
        // One flat face: two slides in it, and the turn about its normal.
        (&[Z], &["slides along x", "slides along y", "turns about z"]),
        (
            &[[0.0, -1.0, 0.0]],
            &["slides along x", "slides along z", "turns about y"],
        ),
        (&[X], &["slides along y", "slides along z", "turns about x"]),
        // Z is in its plane, and X isn't: X less its part along (0.6, 0.8, 0) is
        // (0.64, −0.48, 0).
        (
            &[[0.6, 0.8, 0.0]],
            &[
                "slides along z",
                "slides along (0.8, -0.6, 0)",
                "turns about (0.6, 0.8, 0)",
            ],
        ),
        // X is in its plane, so what's left is square to both; and each is told by the way
        // that makes its first component positive.
        (
            &[[0.0, -0.6, -0.8]],
            &[
                "slides along x",
                "slides along (0, 0.8, -0.6)",
                "turns about (0, 0.6, 0.8)",
            ],
        ),
        // Two that meet: along the line they share. And opposite ones, which are one.
        (&[X, [0.6, 0.0, 0.8]], &["slides along y"]),
        (
            &[X, [-1.0, 0.0, 0.0]],
            &["slides along y", "slides along z", "turns about x"],
        ),
        (&[X, Y, Z], &[]),
    ];
    for (normals, free) in table {
        let left = left(normals);
        assert_eq!(named(&left), free, "{normals:?}");
        assert_eq!(left.nearly, None, "{normals:?}");
    }
}

/// None of the axes is in the plane square to (1, 2, 2) ÷ 3. X less its part along it is
/// (8, −2, −2) ÷ 9, which is (4, −1, −1) ÷ √18; and the one square to both is (0, 1, −1) ÷ √2.
#[test]
fn a_slant_with_no_axis_in_it_is_told_by_x() {
    let left = left(&[[1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0]]);
    let (eighteen, half) = (18.0_f64.sqrt(), 0.5_f64.sqrt());
    let by_hand = [
        (MotionKind::Slide, [4.0, -1.0, -1.0].map(|c| c / eighteen)),
        (MotionKind::Slide, [0.0, half, -half]),
        (MotionKind::Turn, [1.0, 2.0, 2.0].map(|c| c / 3.0)),
    ];
    assert_eq!(left.motions.len(), 3);
    for (motion, (kind, direction)) in left.motions.iter().zip(by_hand) {
        assert_eq!((motion.kind, motion.axis()), (kind, None));
        near(motion.direction, direction, 1e-15);
    }
}

/// A fixed face holds everything, wherever it is among them.
#[test]
fn a_fixed_face_leaves_nothing_free() {
    let body = [flat(X, 1.0), round(5.0, 1.0)];
    let (roller, fixed) = (Fixture::Roller(vec![0]), Fixture::Fixed(vec![1]));
    for fixtures in [
        vec![fixed.clone()],
        vec![roller.clone(), fixed.clone()],
        vec![fixed, roller],
    ] {
        assert_eq!(Freedom::new(&body, &fixtures).unwrap(), Freedom::default());
    }
}

/// Two rollers whose normals are 10⁻⁶ apart, a little under and a little over: the first is
/// one direction held, and the second is two. What's said of the first is the angle between
/// them, 5.72 × 10⁻⁵°, and between which two faces.
#[test]
fn two_rollers_hold_two_directions_past_the_holding_angle() {
    let (under, over) = (0.999e-6, 1.001e-6);
    assert_eq!(named(&left(&[X, tilted(over)])), ["slides along z"]);
    let near_miss = left(&[X, tilted(under)]);
    assert_eq!(
        named(&near_miss),
        ["slides along y", "slides along z", "turns about x"]
    );
    let nearly = near_miss.nearly.unwrap();
    let face = |face: u32| RollersFace {
        fixture: face as usize,
        face,
    };
    assert_eq!((nearly.face, nearly.to), (face(1), vec![face(0)]));
    assert!((nearly.degrees - under * 180.0 / std::f64::consts::PI).abs() < 1e-14);
    // The other way round they're as close.
    let opposite = tilted(under).map(|c| -c);
    let nearly = left(&[X, opposite]).nearly.unwrap();
    assert!((nearly.degrees - 5.723_848e-5).abs() < 1e-11);
    // An angle that would be shown as 0.000000° says nothing, and 8.73 × 10⁻⁹ is half of the
    // last place shown.
    assert_eq!(left(&[X, tilted(8.7e-9)]).nearly, None);
    assert!(left(&[X, tilted(8.8e-9)]).nearly.is_some());
}

/// The nearest of several, and what it's near to. A third face can be far from each of two and
/// yet all but in the plane of their normals; then it's told of both.
#[test]
fn the_face_that_came_nearest_is_told_with_what_it_is_near() {
    let face = |face: u32| RollersFace {
        fixture: face as usize,
        face,
    };
    // The second is the farthest from X, but towards Y, which the last holds. Of those that
    // lean towards Z the fourth is the first of the two that lean most.
    let up = |sine: f64| [(1.0 - sine * sine).sqrt(), 0.0, sine];
    let freedom = left(&[X, tilted(9e-7), up(3e-7), up(-6e-7), up(6e-7), Y]);
    assert_eq!(named(&freedom), ["slides along z"]);
    let nearly = freedom.nearly.unwrap();
    assert_eq!((nearly.face, nearly.to), (face(3), vec![face(0)]));
    assert!((nearly.degrees - 6e-7_f64.to_degrees()).abs() < 1e-14);
    // (0.6, 0.8, 4 × 10⁻⁷), which is 53° from X and 37° from Y.
    let between = [0.6, 0.8, 4e-7];
    let nearly = left(&[X, Y, between]).nearly.unwrap();
    assert_eq!((nearly.face, nearly.to), (face(2), vec![face(0), face(1)]));
    assert!((nearly.degrees - 4e-7_f64.to_degrees()).abs() < 1e-14);
}

/// Three normals 0.9 × 10⁻⁶ from each other, in the order they come. From the first, the
/// second is too near and the third isn't; from the middle one, both are too near.
#[test]
fn three_normals_close_together_are_taken_in_their_order() {
    let [first, middle, last] = [0.0, 0.9e-6, 1.8e-6].map(tilted);
    assert_eq!(named(&left(&[first, middle, last])), ["slides along z"]);
    let from_the_middle = left(&[middle, first, last]);
    assert_eq!(
        named(&from_the_middle),
        ["slides along y", "slides along z", "turns about x"]
    );
}

/// A direction a rounding off an axis is that axis, and points along it: here −10⁻¹⁷ comes
/// first and isn't what settles its sign. One 1.1 × 10⁻⁶ off has no axis.
#[test]
fn a_rounding_off_an_axis_is_the_axis() {
    let slide = left(&[Z, [1.0, 1e-17, 0.0]]).motions[0];
    assert_eq!(slide.axis(), Some(OriginAxis::Y));
    assert_eq!(slide.direction[1], 1.0);
    let turn = |normal| left(&[normal]).motions[2];
    assert_eq!(turn(tilted(0.9e-6)).axis(), Some(OriginAxis::X));
    assert_eq!(turn(tilted(-1.1e-6)).axis(), None);
    // As it is, and not put on the axis.
    assert!((turn(tilted(0.9e-6)).direction[1] - 0.9e-6).abs() < 1e-20);
}

/// One roller on 1,000 faces in one plane whose normals differ in their last bits holds one
/// direction.
#[test]
fn faces_in_one_plane_hold_one_direction() {
    let bit = |value: f64, by: u64| f64::from_bits(value.to_bits() + by);
    let body: Vec<FaceDescription> = (0..1000)
        .map(|k| flat([bit(0.6, k % 3), bit(0.8, k % 5), 1e-17 * k as f64], 1.0))
        .collect();
    let freedom = Freedom::new(&body, &[Fixture::Roller((0..1000).collect())]).unwrap();
    assert_eq!(freedom.motions.len(), 3);
    assert_eq!(freedom.nearly, None);
}

/// How many of a 3 × 3 × 3 grid's nodes are held along one direction, two, and all: 4 inside
/// each of the three faces, 2 inside each of the three edges they share, and the corner.
#[test]
fn a_node_is_held_along_the_normals_of_the_faces_its_on() {
    for set in [|at| at, turned] {
        let cells = [1, 1, 1];
        let mesh = block(cells, |at| set(at.map(|c| 10.0 * c)));
        let skin = Skin::new(&mesh, &facets(cells)).unwrap();
        let body = sides([10.0; 3], set);
        let rollers = [Fixture::Roller(vec![0, 2]), Fixture::Roller(vec![4])];
        let holds = Holds::new(&skin, &body, &rollers).unwrap();
        let mut counts = [0; 3];
        for (&node, held) in &holds.held {
            let at = mesh.nodes()[node as usize];
            // The faces it's on, by where it is: each is through the origin.
            let on: Vec<_> = [X, Y, Z]
                .map(set)
                .into_iter()
                .filter(|&normal| dot(at, normal).abs() < 1e-9)
                .collect();
            let along = match held {
                Held::One(one) => vec![*one],
                Held::Two(two) => two.to_vec(),
                Held::All => [X, Y, Z].map(set).to_vec(),
            };
            assert_eq!(along.len(), on.len());
            counts[on.len() - 1] += 1;
            for (along, normal) in along.iter().zip(on) {
                // Out of the body, or the opposite where three hold it every way.
                assert!((dot(*along, normal).abs() - 1.0).abs() < 1e-14);
            }
        }
        assert_eq!(counts, [12, 6, 1]);
        let kinds: Vec<_> = holds.shown.iter().map(|fixture| fixture.kind).collect();
        assert_eq!(kinds, [FixtureKind::Roller; 2]);
        let on = |faces: &[u32]| -> BTreeSet<u32> { skin.nodes(faces).unwrap() };
        assert_eq!(holds.shown[0].nodes, on(&[0, 2]));
        assert_eq!(holds.shown[0].nodes.len(), 15);
        assert_eq!(holds.shown[1].nodes, on(&[4]));
    }
}

/// A node on a fixed face is fixed, whatever else holds it and wherever that comes.
#[test]
fn a_fixed_face_holds_its_nodes_every_way() {
    let cells = [1, 1, 1];
    let mesh = block(cells, |at| at);
    let skin = Skin::new(&mesh, &facets(cells)).unwrap();
    let body = sides([1.0; 3], |at| at);
    let (roller, fixed) = (Fixture::Roller(vec![0]), Fixture::Fixed(vec![2]));
    for fixtures in [[roller.clone(), fixed.clone()], [fixed, roller]] {
        let holds = Holds::new(&skin, &body, &fixtures).unwrap();
        // 9 on each, 3 of them on both.
        assert_eq!(holds.held.len(), 15);
        for (&node, held) in &holds.held {
            let at = mesh.nodes()[node as usize];
            let by_hand = if at[1] == 0.0 {
                Held::All
            } else {
                Held::One([-1.0, 0.0, 0.0])
            };
            assert_eq!(*held, by_hand, "{at:?}");
        }
    }
}

/// Two normals that aren't square hold two directions that are: the second less its part
/// along the first. So they are to the last bits even where that part is 1.1 × 10⁻⁶ long, and
/// its own rounding is one part in 10¹⁰ of it.
#[test]
fn the_directions_held_are_square_to_each_other() {
    let cells = [1, 1, 1];
    let mesh = block(cells, |at| at);
    let skin = Skin::new(&mesh, &facets(cells)).unwrap();
    let held = |one, other| {
        let mut body = sides([1.0; 3], |at| at);
        body[0] = flat(one, 1.0);
        body[2] = flat(other, 1.0);
        let holds = Holds::new(&skin, &body, &[Fixture::Roller(vec![0, 2])]).unwrap();
        let on_both = holds.held.values().find_map(|held| match held {
            Held::Two(two) => Some(*two),
            _ => None,
        });
        on_both.unwrap()
    };
    let [one, other] = held(X, [0.6, 0.8, 0.0]);
    near(one, X, 0.0);
    near(other, Y, 1e-16);
    let slant = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
    let by = 1.1 * HOLDING / 5.0_f64.sqrt();
    // Moved along (−2, 1, 0) ÷ √5, which is square to (1, 2, 2).
    let close = [slant[0] - 2.0 * by, slant[1] + by, slant[2]];
    let [one, other] = held(slant, close);
    assert!(dot(one, other).abs() < 1e-15, "{one:?} {other:?}");
    assert!((norm(other) - 1.0).abs() < 1e-15);
    near(other, [-2.0, 1.0, 0.0].map(|c| c / 5.0_f64.sqrt()), 1e-9);
}

/// A roller holds a face along its one normal, so a round one is the study's own error, and a
/// bug by the time it's here.
#[test]
fn a_roller_on_a_round_face_is_a_bug() {
    let cells = [1, 1, 1];
    let mesh = block(cells, |at| at);
    let skin = Skin::new(&mesh, &facets(cells)).unwrap();
    let mut body = sides([1.0; 3], |at| at);
    body[1] = round(5.0, 1.0);
    let rollers = [Fixture::Roller(vec![0, 1])];
    let words = "a study takes the normal of face 2 of its body, which has none";
    assert_eq!(
        Holds::new(&skin, &body, &rollers).unwrap_err().message(),
        words
    );
    assert_eq!(Freedom::new(&body, &rollers).unwrap_err().message(), words);
    // Fixed, it's a face like any other.
    let fixed = [Fixture::Fixed(vec![1])];
    assert_eq!(Holds::new(&skin, &body, &fixed).unwrap().held.len(), 9);
    // A face with no facet would hold nothing, and nobody would see it.
    let bare = Skin::new(&mesh, &[]).unwrap();
    assert!(Holds::new(&bare, &body, &fixed).is_err());
}
