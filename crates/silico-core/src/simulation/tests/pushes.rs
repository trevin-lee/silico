//! What a study's loads put on its mesh, by statics (docs/design/simulation.md, sections 2.1
//! and 2.2).

use std::f64::consts::PI;

use silico_protocol::{FaceDescription, FaceOrientation};

use super::super::loads::volumes_of;
use super::super::*;
use super::block::{Case, block};
use super::body::{facets, flat, near, round, sides};
use super::decks::one_element;

/// A block 40 × 20 × 10 in a corner of the axes, straight.
struct Block {
    cells: [usize; 3],
    mesh: Mesh,
    body: Vec<FaceDescription>,
}

impl Block {
    fn new() -> Self {
        let cells = [2, 2, 1];
        let mesh = block(cells, |[u, v, w]| [40.0 * u, 20.0 * v, 10.0 * w]);
        Self {
            cells,
            mesh,
            body: sides([40.0, 20.0, 10.0], |at| at),
        }
    }

    fn loaded(&self, loads: &[Load]) -> Loaded {
        let sound = Sound::unchecked(&self.mesh, &facets(self.cells));
        let skin = Skin::new(&sound);
        Loaded::new(&skin, &self.body, loads).unwrap()
    }
}

fn force(faces: &[u32], newtons: f64, share: Share, along: Along) -> ForceLoad {
    ForceLoad {
        faces: faces.to_vec(),
        newtons,
        share,
        along,
        reversed: false,
    }
}

/// What each of `force`'s faces has of it, to a double.
fn shared(force: &ForceLoad, body: &[FaceDescription]) -> Vec<(u32, [f64; 3])> {
    let shares = force.shares(body).unwrap().into_iter();
    shares
        .map(|(face, share)| (face, share.map(Pair::nearest)))
        .collect()
}

const DOWN: Along = Along::Direction([0.0, 0.0, -1.0]);

/// The sum of `loaded`'s forces on the nodes, and of their moments about the origin.
fn summed(mesh: &Mesh, loaded: &Loaded) -> ([f64; 3], [f64; 3]) {
    let mut all = Wrench::default();
    for (at, force) in mesh.nodes().iter().zip(&loaded.forces) {
        all.add(*at, force.map(Pair::nearest));
    }
    (all.force, all.moment([0.0; 3]))
}

/// 500 N into the end at x = 40 pushes back along x through its middle, (40, 10, 5), so its
/// moment about the origin is (0, −2500, 5000). Reversed it pulls. Along −z it's as much down,
/// with (−5000, 20,000, 0).
#[test]
fn a_force_acts_through_the_middle_of_its_face() {
    let block = Block::new();
    let into = Load::Force(force(&[2], 500.0, Share::Each, Along::Normal));
    let out = Load::Force(ForceLoad {
        reversed: true,
        ..force(&[2], 500.0, Share::Total, Along::Normal)
    });
    let down = Load::Force(force(&[2], 500.0, Share::Each, DOWN));
    let up = Load::Force(ForceLoad {
        reversed: true,
        ..force(&[2], 500.0, Share::Each, DOWN)
    });
    for (load, by_hand, moment) in [
        (into, [-500.0, 0.0, 0.0], [0.0, -2500.0, 5000.0]),
        (out, [500.0, 0.0, 0.0], [0.0, 2500.0, -5000.0]),
        (down, [0.0, 0.0, -500.0], [-5000.0, 20_000.0, 0.0]),
        (up, [0.0, 0.0, 500.0], [5000.0, -20_000.0, 0.0]),
    ] {
        let loaded = block.loaded(&[load]);
        near(loaded.loads[0].force, by_hand, 1e-11);
        near(loaded.loads[0].moment([0.0; 3]), moment, 1e-9);
        // About the face's own middle it has none.
        near(loaded.loads[0].moment([40.0, 10.0, 5.0]), [0.0; 3], 1e-9);
        let (force, about) = summed(&block.mesh, &loaded);
        near(force, by_hand, 1e-11);
        near(about, moment, 1e-9);
        let ShownLoad::Force(on) = &loaded.shown[0] else {
            panic!("{:?}", loaded.shown);
        };
        // The end is of 2 × 1 cells, and so of 5 × 3 nodes, and nothing else is pushed.
        assert_eq!(on.len(), 15);
        for (node, force) in (0..).zip(&loaded.forces) {
            assert!(on.contains(&node) || *force == [Pair::default(); 3]);
        }
    }
}

/// A solid's face can be reversed, and the kernel's normal of it is out of the solid already:
/// half of a real one's are. So a force into it is as into any other.
#[test]
fn a_force_into_a_reversed_face_pushes_in() {
    let mut block = Block::new();
    block.body[1].orientation = FaceOrientation::Reversed;
    let into = Load::Force(force(&[2], 500.0, Share::Each, Along::Normal));
    near(
        block.loaded(&[into]).loads[0].force,
        [-500.0, 0.0, 0.0],
        1e-11,
    );
}

/// The kernel's normals are units to 10⁻⁶, and 500 N is 500 N whichever length one has.
#[test]
fn a_normal_a_little_long_pushes_with_what_was_typed() {
    let mut block = Block::new();
    block.body[1] = flat([1.0 + 1e-6, 0.0, 0.0], 200.0);
    let into = Load::Force(force(&[2], 500.0, Share::Each, Along::Normal));
    near(
        block.loaded(&[into]).loads[0].force,
        [-500.0, 0.0, 0.0],
        1e-11,
    );
}

/// Each node has its part of the area as the facet curves, and not a flat facet's. The bowed
/// facet of `skins.rs` has −1/100, 1/200, 1/200, 17/75, 37/150, and 17/75 of its 7/10, so of
/// 210 N down, whichever way it faces, they have −3, 1.5, 1.5, 68, 74, and 68.
#[test]
fn a_force_is_spread_as_its_facet_curves() {
    let straight = one_element();
    let tenth = |at: &[f64; 3]| at.map(|c| c / 10.0);
    let mut nodes: Vec<_> = straight.nodes().iter().map(tenth).collect();
    nodes[5] = [0.65, 0.65, 0.0];
    let mesh = Mesh::new(nodes, straight.elements().to_vec()).unwrap();
    let nodes = [0, 1, 2, 4, 5, 6];
    let sound = Sound::unchecked(&mesh, &[Facet { face: 1, nodes }]);
    let skin = Skin::new(&sound);
    let body = [flat([0.0, 0.0, -1.0], 0.7)];
    let load = Load::Force(force(&[1], 210.0, Share::Each, DOWN));
    let loaded = Loaded::new(&skin, &body, &[load]).unwrap();
    for (node, down) in nodes.into_iter().zip([-3.0, 1.5, 1.5, 68.0, 74.0, 68.0]) {
        let force = loaded.forces[node as usize].map(Pair::nearest);
        near(force, [0.0, 0.0, -down], 1e-11);
    }
}

/// `each` gives every face the whole force, and `total` gives it to them by area: the end at
/// x = 40 has 200 mm² and the side at y = 20 has 400, so of 600 N they take 200 and 400. The
/// shares are in the study's order, and known with no mesh.
#[test]
fn a_force_is_shared_as_its_study_says() {
    let block = Block::new();
    let shares = |force: &ForceLoad| shared(force, &block.body);
    let (each, total) = (
        force(&[4, 2], 600.0, Share::Each, DOWN),
        force(&[4, 2], 600.0, Share::Total, DOWN),
    );
    assert_eq!(
        shares(&each),
        [(4, [0.0, 0.0, -600.0]), (2, [0.0, 0.0, -600.0])]
    );
    let by_area = shares(&total);
    assert_eq!((by_area[0].0, by_area[1].0), (4, 2));
    near(by_area[0].1, [0.0, 0.0, -400.0], 1e-11);
    near(by_area[1].1, [0.0, 0.0, -200.0], 1e-11);
    // Square to each: the shares add to 600 N, and as forces to (−200, −400, 0).
    let into = force(&[2, 4], 600.0, Share::Total, Along::Normal);
    let loaded = block.loaded(&[Load::Force(into), Load::Force(total)]);
    near(loaded.loads[0].force, [-200.0, -400.0, 0.0], 1e-11);
    // Both faces are shown pushed, of 5 × 3 nodes each, 3 of them on both.
    assert!(matches!(&loaded.shown[0], ShownLoad::Force(on) if on.len() == 27));
    near(loaded.loads[1].force, [0.0, 0.0, -600.0], 1e-11);
    // 200 at (40, 10, 5) and 400 at (20, 20, 5), each down.
    let moment = [
        -200.0 * 10.0 - 400.0 * 20.0,
        200.0 * 40.0 + 400.0 * 20.0,
        0.0,
    ];
    near(loaded.loads[1].moment([0.0; 3]), moment, 1e-9);
    // The nodes on the edge the two share have both.
    near(
        summed(&block.mesh, &loaded).0,
        [-200.0, -400.0, -600.0],
        1e-11,
    );
    // No part of a force has the sign of a zero.
    let up = ForceLoad {
        reversed: true,
        ..force(&[2], 1.0, Share::Each, DOWN)
    };
    let bits = shares(&up)[0].1.map(f64::to_bits);
    assert_eq!(bits, [0.0, 0.0, 1.0].map(f64::to_bits));
}

const QUARTER: [usize; 3] = [2, 3, 2];

/// A quarter of a tube about z, 20 long, bored to 30 and 50 outside, at 12 elements a turn.
fn quarter() -> (Mesh, Vec<FaceDescription>) {
    let mesh = block(QUARTER, |[u, v, w]| {
        let (radius, turn) = (30.0 + 20.0 * u, PI / 2.0 * v);
        [radius * libm::cos(turn), radius * libm::sin(turn), 20.0 * w]
    });
    let ends = PI / 4.0 * (50.0 * 50.0 - 30.0 * 30.0);
    let body = vec![
        round(30.0, PI / 2.0 * 30.0 * 20.0),
        round(50.0, PI / 2.0 * 50.0 * 20.0),
        flat([0.0, -1.0, 0.0], 400.0),
        flat([-1.0, 0.0, 0.0], 400.0),
        flat([0.0, 0.0, -1.0], ends),
        flat([0.0, 0.0, 1.0], ends),
    ];
    (mesh, body)
}

/// A force on a round face comes to what was typed, whatever the mesh's area is. The bore has
/// 300π mm² and an end 400π, so of 700 N they take 300 and 400. By the mesh's own area, which
/// at 12 elements a turn is 0.9999234 of the bore's, 300 N would be 299.98. (That's a
/// quadratic arc of 30° against a circle's, by Simpson's rule apart from this code.)
#[test]
fn a_force_on_a_round_face_is_what_was_typed() {
    let (mesh, body) = quarter();
    let sound = Sound::unchecked(&mesh, &facets(QUARTER));
    let skin = Skin::new(&sound);
    let both = force(&[1, 6], 700.0, Share::Total, DOWN);
    let shares = shared(&both, &body);
    near(shares[0].1, [0.0, 0.0, -300.0], 1e-12);
    near(shares[1].1, [0.0, 0.0, -400.0], 1e-12);
    let bore = Load::Force(force(&[1], 300.0, Share::Each, DOWN));
    let loaded = Loaded::new(&skin, &body, &[Load::Force(both), bore]).unwrap();
    near(loaded.loads[0].force, [0.0, 0.0, -700.0], 1e-11);
    near(loaded.loads[1].force, [0.0, 0.0, -300.0], 1e-11);
    // It acts through the bore's own middle. A quadratic arc of 30° at a radius of 30 has its
    // centroid 29.656189 from the axis, and the three of them, at 15°, 45°, and 75°, have
    // theirs at x = y = 19.097119. (A circle's would be 60 ÷ π, 19.098593.)
    let moment = [-5729.136, 5729.136, 0.0];
    near(loaded.loads[1].moment([0.0; 3]), moment, 0.01);
    let parts = skin.parts(1).unwrap().values();
    let area: f64 = parts.map(|part| part.area.nearest()).sum();
    let ratio = area / (300.0 * PI);
    assert!((ratio - 0.999_923_357).abs() < 1e-6, "{ratio}");
}

/// A pressure of 1 MPa in the bore pushes out: on its quarter by 600 N along x and along y,
/// the radius times the length, which the mesh gives exactly since only a curve's ends count.
/// It acts through the axis at half the length, so its moment about the origin is
/// (−6000, 6000, 0). Outside, reversed, it pulls out by 50 × 20.
#[test]
fn a_pressure_pushes_into_every_point_of_its_face() {
    let (mesh, body) = quarter();
    let sound = Sound::unchecked(&mesh, &facets(QUARTER));
    let skin = Skin::new(&sound);
    let pressure = |face, megapascals, reversed| Load::Pressure {
        faces: vec![face],
        megapascals,
        reversed,
    };
    let loads = [
        pressure(1, 1.0, false),
        pressure(1, 1.0, true),
        pressure(2, 2.0, true),
        pressure(6, 3.0, false),
    ];
    let loaded = Loaded::new(&skin, &body, &loads).unwrap();
    near(loaded.loads[0].force, [600.0, 600.0, 0.0], 1e-10);
    near(
        loaded.loads[0].moment([0.0; 3]),
        [-6000.0, 6000.0, 0.0],
        1e-9,
    );
    near(loaded.loads[1].force, [-600.0, -600.0, 0.0], 1e-10);
    near(loaded.loads[2].force, [2000.0, 2000.0, 0.0], 1e-10);
    // Down on the end, by 3 MPa on the mesh's own area of it. A quadratic arc of 30° through
    // three points of a circle has R² sin 15° (4 − cos 15°) ÷ 3 inside it, by Green's theorem,
    // where the circle has R² π ÷ 12, 1.0001553 of that.
    let arc = libm::sin(PI / 12.0) * (4.0 - libm::cos(PI / 12.0)) / 3.0;
    let end = 3.0 * (50.0 * 50.0 - 30.0 * 30.0) * arc;
    near(loaded.loads[3].force, [0.0, 0.0, -3.0 * end], 1e-10);
    assert!(matches!(&loaded.shown[1], ShownLoad::Pressure(on) if on.len() == 35));
    // On flat faces it's the same as a force of its area's worth, square to it.
    let block = Block::new();
    let loads = [
        pressure(2, 2.5, false),
        Load::Force(force(&[2], 500.0, Share::Each, Along::Normal)),
    ];
    for load in loads {
        let loaded = block.loaded(&[load]);
        let mut case = Case::new(block.mesh.clone());
        case.load([1.0, 0.0, 0.0], 40.0, [-2.5, 0.0, 0.0]);
        for (force, by_thirds) in loaded.forces.iter().zip(&case.forces) {
            near(force.map(Pair::nearest), *by_thirds, 1e-13);
        }
    }
}

/// A steel bar 100 × 10 × 10 weighs 0.0785 kg × 9.80665 m/s², 0.769822025 N, through its
/// middle, (50, 5, 5). A corner of a straight element has −1/20 of its weight, and a middle 1/5.
#[test]
fn gravity_is_the_bodys_weight_through_its_middle() {
    let cells = [4, 1, 1];
    let mesh = block(cells, |[u, v, w]| [100.0 * u, 10.0 * v, 10.0 * w]);
    let sound = Sound::unchecked(&mesh, &facets(cells));
    let skin = Skin::new(&sound);
    let body = sides([100.0, 10.0, 10.0], |at| at);
    let gravity = |kilograms, reversed| Load::Gravity {
        kilograms,
        acceleration: 9.80665,
        direction: [0.0, 0.0, -1.0],
        reversed,
    };
    let loads = [gravity(0.0785, false), gravity(0.157, true)];
    let loaded = Loaded::new(&skin, &body, &loads).unwrap();
    let weight = 0.769_822_025;
    near(loaded.loads[0].force, [0.0, 0.0, -weight], 1e-14);
    let moment = [-5.0 * weight, 50.0 * weight, 0.0];
    near(loaded.loads[0].moment([0.0; 3]), moment, 1e-12);
    near(loaded.loads[1].force, [0.0, 0.0, 2.0 * weight], 1e-14);
    // Together they lift by one weight.
    near(summed(&mesh, &loaded).0, [0.0, 0.0, weight], 1e-13);
    assert_eq!(loaded.shown, [ShownLoad::Gravity, ShownLoad::Gravity]);
    let one = one_element();
    let none = Sound::unchecked(&one, &[]);
    let none = Skin::new(&none);
    let loaded = Loaded::new(&none, &[], &[gravity(1.0, true)]).unwrap();
    for (node, force) in loaded.forces.iter().enumerate() {
        let share = if node < 4 { -0.05 } else { 0.2 };
        near(force.map(Pair::nearest), [0.0, 0.0, share * 9.80665], 1e-14);
    }
}

/// What each node has of a mesh's volume, in cubic millimetres: of a tetrahedron with three
/// edges of 10 mm that meet square, 1,000 ÷ 6 in all, a corner has −1/20 and a middle 1/5; and
/// of a block's elements, the block's.
#[test]
fn the_nodes_share_their_meshs_volume() {
    let (volumes, whole) = volumes_of(&one_element());
    assert!((whole.nearest() - 1000.0 / 6.0).abs() < 1e-12);
    for (node, volume) in volumes.iter().enumerate() {
        let by_hand = if node < 4 { -25.0 / 3.0 } else { 100.0 / 3.0 };
        let volume = volume.nearest();
        assert!((volume - by_hand).abs() < 1e-12, "node {node}: {volume}");
    }
    let bar = block([4, 1, 1], |[u, v, w]| [100.0 * u, 10.0 * v, 10.0 * w]);
    assert!((volumes_of(&bar).1.nearest() - 10_000.0).abs() < 1e-9);
}

/// An element with a middle moved along each axis by an eighth, whose Jacobian's determinant,
/// 1 − (ξ² + η² + ζ²) ÷ 4 + ξηζ ÷ 4, is a cubic. So ∫N dV is of the fifth degree, the most the
/// rule has to take. Its shares of the weight are exact fractions, worked apart from this
/// code, and its nodes' of the volume are those to 30 digits; the volume is 89/576.
#[test]
fn a_curved_elements_weight_is_worked_exactly() {
    let mut nodes: Vec<_> = one_element()
        .nodes()
        .iter()
        .map(|at| at.map(|c| c / 10.0))
        .collect();
    nodes[5][2] = 0.125;
    nodes[8][1] = 0.125;
    nodes[9][0] = 0.125;
    let mesh = Mesh::new(nodes, one_element().elements().to_vec()).unwrap();
    let sound = Sound::unchecked(&mesh, &[]);
    let skin = Skin::new(&sound);
    let load = Load::Gravity {
        kilograms: 2.0,
        acceleration: 5.0,
        direction: [0.6, 0.0, 0.8],
        reversed: false,
    };
    let loaded = Loaded::new(&skin, &[], &[load]).unwrap();
    let (first, corner) = ([-43.0, 890.0], [-65.0, 1246.0]);
    let (beside, across) = ([633.0, 3115.0], [618.0, 3115.0]);
    let by_hand = [
        first, corner, corner, corner, beside, across, beside, beside, across, across,
    ];
    let (volumes, whole) = volumes_of(&mesh);
    for ((force, volume), [part, of]) in loaded.forces.iter().zip(volumes).zip(by_hand) {
        let share = part / of;
        near(
            force.map(Pair::nearest),
            [6.0 * share, 0.0, 8.0 * share],
            1e-14,
        );
        let off = volume / whole - Pair::from(part) / Pair::from(of);
        assert!(off.nearest().abs() < 1e-30, "{off:?}");
    }
}

/// What the nodes are given of a load adds up to it, and so far from the origin as well, to 30
/// digits: of a force, by either way of sharing it; of a pressure, to it times the face its mesh
/// has; and of gravity, to the weight. In doubles it would to 16, and what's missing or over would
/// pass for a load of the study's.
#[test]
fn what_the_nodes_are_given_adds_up_to_what_was_typed() {
    for from in [0.0, 1000.3] {
        let mesh = block([4, 2, 1], |[u, v, w]| {
            [40.0 * u + from, 20.0 * v - from, 0.07 * w + from]
        });
        let sound = Sound::unchecked(&mesh, &facets([4, 2, 1]));
        let body = sides([40.0, 20.0, 0.07], |at| at);
        let across = |axis: usize| {
            let places = || mesh.nodes().iter().map(|at| at[axis]);
            let least = places().fold(f64::INFINITY, f64::min);
            Pair::from(places().fold(f64::NEG_INFINITY, f64::max)) - Pair::from(least)
        };
        let share = |share| Load::Force(force(&[6], 500.0, share, DOWN));
        let pressure = Load::Pressure {
            faces: vec![6],
            megapascals: 0.1,
            reversed: false,
        };
        let gravity = Load::Gravity {
            kilograms: 0.0785,
            acceleration: 9.80665,
            direction: [0.0, 0.0, -1.0],
            reversed: false,
        };
        for (load, whole) in [
            (share(Share::Each), Pair::from(500.0)),
            (share(Share::Total), Pair::from(500.0)),
            (pressure, across(0) * across(1) * 0.1),
            (gravity, Pair::from(0.0785) * 9.80665),
        ] {
            let loaded = Loaded::new(&Skin::new(&sound), &body, &[load]).unwrap();
            let down = loaded.forces.iter().map(|force| force[2]);
            let off = down.fold(whole, |sum, down| sum + down);
            assert!(off.nearest().abs() < 1e-27, "{off:?} of {whole:?}");
        }
    }
}

/// Two names that find one face push on it once, where there's one way to read them.
#[test]
fn a_face_found_twice_is_pushed_once() {
    let block = Block::new();
    let pressure = |faces: &[u32]| Load::Pressure {
        faces: faces.to_vec(),
        megapascals: 1.0,
        reversed: false,
    };
    let total = |faces: &[u32]| Load::Force(force(faces, 600.0, Share::Total, DOWN));
    let twice = block.loaded(&[pressure(&[2, 4, 2]), total(&[2, 4, 2])]);
    let once = block.loaded(&[pressure(&[2, 4]), total(&[2, 4])]);
    assert_eq!(twice, once);
    // A pressure is shown on every face it's on: 15 and 15 nodes, 3 of them on both.
    assert!(matches!(&once.shown[0], ShownLoad::Pressure(on) if on.len() == 27));
}

/// Each is what the study's own checks stop with words of their own, so here it's a bug, and
/// never a face that takes nothing.
#[test]
fn a_load_its_study_should_have_refused_is_a_bug() {
    let (mesh, body) = quarter();
    let sound = Sound::unchecked(&mesh, &facets(QUARTER));
    let skin = Skin::new(&sound);
    let refused = |force: ForceLoad| {
        let error = Loaded::new(&skin, &body, &[Load::Force(force)]).unwrap_err();
        assert_eq!(error.code(), crate::ErrorCode::Internal);
        error.message().to_string()
    };
    assert_eq!(
        refused(force(&[6, 1, 6], 1.0, Share::Each, DOWN)),
        "a force that each face takes has one face twice"
    );
    assert_eq!(
        refused(force(&[6, 1], 1.0, Share::Total, Along::Normal)),
        "a study takes the normal of face 1 of its body, which has none"
    );
    assert_eq!(
        refused(force(&[7], 1.0, Share::Each, DOWN)),
        "a study names face 7 of its body, which has 6"
    );
    // Faces are numbered from 1.
    assert_eq!(
        refused(force(&[0], 1.0, Share::Each, DOWN)),
        "a study names face 0 of its body, which has 6"
    );
    let bare = [flat([1.0, 0.0, 0.0], 0.0)];
    let none = force(&[1, 1], 600.0, Share::Total, DOWN).shares(&bare);
    assert_eq!(
        none.unwrap_err().message(),
        "a force is shared by the areas of faces that have none"
    );
    // A face within the solid has a normal, and no side that's out.
    let mut inside = body.clone();
    inside[5].orientation = FaceOrientation::Internal;
    assert!(
        force(&[6], 1.0, Share::Each, Along::Normal)
            .shares(&inside)
            .is_err()
    );
    // One the mesh has no facet of.
    let bare = Sound::unchecked(&mesh, &facets(QUARTER)[..1]);
    let bare = Skin::new(&bare);
    let on = |face| {
        Loaded::new(
            &bare,
            &body,
            &[Load::Force(force(&[face], 1.0, Share::Each, DOWN))],
        )
    };
    let missing = (1..=6).filter(|&face| on(face).is_err()).count();
    assert_eq!(missing, 5);
}
