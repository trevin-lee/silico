//! What each fixture pushes with, by statics (docs/design/simulation.md, section 7.5).

use silico_protocol::vec3::norm;

use super::super::holds::On;
use super::super::reactions::shared;
use super::super::*;
use super::block::{Case, block, nearest, pairs};
use super::body::{facets, flat, near, sides};
use super::decks::one_element;
use super::judged::{answered, turned};

const X: [f64; 3] = [1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const Z: [f64; 3] = [0.0, 0.0, 1.0];

/// A bar 100 × 10 × 10 on three rollers, pulled along itself by a pressure of −100 MPa on its
/// end, or by the 10,000 N that comes to, and weighed by nothing; put where `set` says. Its
/// faces are the document's, its nodes' forces and what holds them are worked here, and its
/// movements are the formula's: out by 100 ÷ 210,000 of its length and in by 0.3 of that
/// across it.
fn pulled(set: impl Fn([f64; 3]) -> [f64; 3] + Copy, load: Load) -> (Reactions, Vec<Wrench>) {
    let cells = [5, 1, 1];
    let straight = |[u, v, w]: [f64; 3]| [100.0 * u, 10.0 * v, 10.0 * w];
    let mesh = block(cells, |at| set(straight(at)));
    let sound = Sound::unchecked(&mesh, &facets(cells));
    let skin = Skin::new(&sound);
    let body = sides([100.0, 10.0, 10.0], set);
    let rollers = [1, 3, 5].map(|face| Fixture::Roller(vec![face]));
    let holds = Holds::new(&skin, &body, &rollers).unwrap();
    let loaded = Loaded::new(&skin, &body, &[load]).unwrap();
    let mut case = Case::new(mesh.clone());
    case.fixtures = holds.shown.clone();
    case.loads = loaded.shown.clone();
    case.held = holds.held.clone();
    case.forces = nearest(&loaded.forces);
    let deck = case.deck();
    let strain = 100.0 / 210_000.0;
    let straight = block(cells, straight);
    let moved = straight
        .nodes()
        .iter()
        .map(|&[x, y, z]| set([strain * x, -0.3 * strain * y, -0.3 * strain * z]));
    let solved = answered(&deck, &moved.collect::<Vec<_>>()).unwrap();
    let reactions = Reactions::new(&mesh, &holds, &loaded, &solved.internal).unwrap();
    (reactions, loaded.loads)
}

/// The roller on the end pushes back by 10,000 N through the end's middle, and the two on the
/// sides by nothing. So does a bar turned 30° about (1, 2, 2) ÷ 3, whose rollers are at a
/// slant. What's left together is rounding, and isn't put to 0.
#[test]
fn a_pulled_bar_is_held_back_by_its_end() {
    let pressure = Load::Pressure {
        faces: vec![2],
        megapascals: 100.0,
        reversed: true,
    };
    let force = Load::Force(ForceLoad {
        faces: vec![2],
        newtons: 10_000.0,
        share: Share::Each,
        along: Along::Normal,
        reversed: true,
    });
    for set in [|at| at, turned] {
        for load in [&pressure, &force] {
            let (reactions, loads) = pulled(set, load.clone());
            let back = set([-10_000.0, 0.0, 0.0]);
            let [end, side, below] = &reactions.fixtures[..] else {
                panic!("{:?}", reactions.fixtures);
            };
            near(end.force, back, 1e-8);
            near(end.moment(set([0.0, 5.0, 5.0])), [0.0; 3], 1e-7);
            // About the origin: (0, 5, 5) × (−10,000, 0, 0).
            near(end.moment([0.0; 3]), set([0.0, -50_000.0, 50_000.0]), 1e-7);
            for idle in [side, below] {
                near(idle.force, [0.0; 3], 1e-8);
            }
            near(loads[0].force, back.map(|c| -c), 1e-8);
            // The last row is what the others come to, about any point.
            let mut sum = Wrench::default();
            for row in loads.iter().chain(&reactions.fixtures) {
                sum.join(row);
            }
            assert_eq!(reactions.unbalanced, sum);
            let left = norm(sum.force);
            assert!(left < 1e-8, "{left}");
            near(sum.moment([10.0, 20.0, 30.0]), [0.0; 3], 1e-6);
        }
    }
}

/// The one element's three sides that its first corner is on: square to z, y, and x.
const SQUARE: [[u32; 6]; 3] = [[0, 1, 2, 4, 5, 6], [0, 1, 3, 4, 8, 7], [0, 2, 3, 6, 9, 7]];

/// What `fixtures` push with on the one element, whose first corner is on three faces with
/// these normals, where the stress puts `internal` on that corner under `load`, and nothing on
/// any other node.
pub(super) fn at_a_corner(
    normals: [[f64; 3]; 3],
    fixtures: &[Fixture],
    load: [f64; 3],
    internal: [f64; 3],
) -> Vec<[f64; 3]> {
    let mesh = one_element();
    let facets: Vec<_> = (1..)
        .zip(SQUARE)
        .map(|(face, nodes)| Facet { face, nodes })
        .collect();
    let sound = Sound::unchecked(&mesh, &facets);
    let skin = Skin::new(&sound);
    let body = normals.map(|normal| flat(normal, 50.0));
    let holds = Holds::new(&skin, &body, fixtures).unwrap();
    let at_the_corner = |force| {
        let mut forces = vec![[0.0; 3]; 10];
        forces[0] = force;
        forces
    };
    let loaded = Loaded {
        forces: pairs(&at_the_corner(load)),
        loads: Vec::new(),
        shown: Vec::new(),
    };
    let reactions = Reactions::new(&mesh, &holds, &loaded, &at_the_corner(internal)).unwrap();
    // The corner is at the origin, so none has a moment there.
    for fixture in &reactions.fixtures {
        assert_eq!(fixture.moment([0.0; 3]), [0.0; 3]);
    }
    reactions
        .fixtures
        .iter()
        .map(|fixture| fixture.force)
        .collect()
}

pub(super) fn roller(faces: &[u32]) -> Fixture {
    Fixture::Roller(faces.to_vec())
}

/// A roller on each of the three faces.
fn each() -> [Fixture; 3] {
    [1, 2, 3].map(|face| roller(&[face]))
}

/// A corner's load goes to what holds it: what the fixtures give is the force of the stress
/// less the load there.
#[test]
fn a_load_on_a_held_node_goes_to_its_fixtures() {
    let fixed = [Fixture::Fixed(vec![1])];
    let pushed = at_a_corner([Z; 3], &fixed, [1.0, 2.0, -7.0], [4.0, 0.0, 1.0]);
    assert_eq!(pushed, [[3.0, -2.0, 8.0]]);
    // A roller gives what's along its normal, and the rest is no fixture's.
    let pushed = at_a_corner([Z; 3], &[roller(&[1])], [1.0, 2.0, -7.0], [4.0, 0.0, 1.0]);
    assert_eq!(pushed, [[0.0, 0.0, 8.0]]);
}

/// The one element fixed on its three square sides, which have all ten of its nodes, so no
/// deck is written and no stress worked out. 10 N of weight through (2.5, 2.5, 2.5) turns by
/// (−25, 25, 0) about the origin, and 30 N along x through the bottom's middle,
/// (10/3, 10/3, 0), by (0, 0, −100). The fixture pushes back both.
#[test]
fn a_body_held_at_every_node_pushes_back_all_its_loads() {
    let mesh = one_element();
    let facets: Vec<_> = (1..)
        .zip(SQUARE)
        .map(|(face, nodes)| Facet { face, nodes })
        .collect();
    let sound = Sound::unchecked(&mesh, &facets);
    let skin = Skin::new(&sound);
    let body = [Z, Y, X].map(|normal| flat(normal.map(|c| -c), 50.0));
    let holds = Holds::new(&skin, &body, &[Fixture::Fixed(vec![1, 2, 3])]).unwrap();
    assert_eq!(holds.held.len(), 10);
    let weight = Load::Gravity {
        kilograms: 2.0,
        acceleration: 5.0,
        direction: [0.0, 0.0, -1.0],
        reversed: false,
    };
    let push = Load::Force(ForceLoad {
        faces: vec![1],
        newtons: 30.0,
        share: Share::Each,
        along: Along::Direction(X),
        reversed: false,
    });
    let loaded = Loaded::new(&skin, &body, &[weight, push]).unwrap();
    let reactions = Reactions::new(&mesh, &holds, &loaded, &[[0.0; 3]; 10]).unwrap();
    near(reactions.fixtures[0].force, [-30.0, 0.0, 10.0], 1e-12);
    near(
        reactions.fixtures[0].moment([0.0; 3]),
        [25.0, -25.0, 100.0],
        1e-11,
    );
    near(reactions.unbalanced.force, [0.0; 3], 1e-12);
    near(reactions.unbalanced.moment([0.0; 3]), [0.0; 3], 1e-11);
}

/// Fixed fixtures share a node equally, however many of its faces each has, and leave the
/// rollers nothing.
#[test]
fn fixed_fixtures_share_a_node_equally() {
    let fixtures = [
        roller(&[3]),
        Fixture::Fixed(vec![1, 2]),
        Fixture::Fixed(vec![1]),
    ];
    let pushed = at_a_corner([Z, X, Y], &fixtures, [0.0; 3], [2.0, 4.0, 6.0]);
    assert_eq!(pushed, [[0.0; 3], [1.0, 2.0, 3.0], [1.0, 2.0, 3.0]]);
}

/// Rollers share a node along their normals. Along X and (0.6, 0.8, 0), a force of (1, 1, 0)
/// is a quarter of the first and 1.25 of the second. Square ones each have their own part.
#[test]
fn rollers_share_a_node_along_their_normals() {
    let two = [roller(&[1]), roller(&[2])];
    let slant = [0.6, 0.8, 0.0];
    let pushed = at_a_corner([X, slant, Z], &two, [0.0; 3], [1.0, 1.0, 5.0]);
    near(pushed[0], [0.25, 0.0, 0.0], 1e-15);
    near(pushed[1], [0.75, 1.0, 0.0], 1e-15);
    let pushed = at_a_corner([Y, Z, X], &each(), [0.0; 3], [1.0, 2.0, 3.0]);
    assert_eq!(pushed, [[0.0, 2.0, 0.0], [0.0, 0.0, 3.0], [1.0, 0.0, 0.0]]);
}

/// Only within 10⁻⁶ are two normals one. X, Y, and (0.96, 0.28, 0), which is 16° from X, are
/// three that hold two directions. A Aᵀ is ((1.9216, 0.2688), (0.2688, 1.0784)), of determinant
/// 2, so of (25, 0) X has 25 × 1.0784 ÷ 2, Y −25 × 0.2688 ÷ 2, and the third 0.96 × 13.48 −
/// 0.28 × 3.36, which is 12.
#[test]
fn a_normal_apart_from_the_others_has_its_own_share() {
    let normals = [X, Y, [0.96, 0.28, 0.0]];
    let pushed = at_a_corner(normals, &each(), [0.0; 3], [25.0, 0.0, 0.0]);
    let by_hand = [[13.48, 0.0, 0.0], [0.0, -3.36, 0.0], [11.52, 3.36, 0.0]];
    for (pushed, by_hand) in pushed.iter().zip(by_hand) {
        near(*pushed, by_hand, 1e-13);
    }
    // So is one a little past the limit from the first, in the plane the first two hold. Of 2 N
    // along X it has half along its own normal, and not along the first's.
    let past = [1.0, 1.1e-6, 0.0];
    let pushed = at_a_corner([X, Y, past], &each(), [0.0; 3], [2.0, 0.0, 0.0]);
    near(pushed[0], X, 1e-11);
    near(pushed[2], past, 1e-11);
}

/// A normal within the limit of two is the first one's. Along Z and 1.6 × 10⁻⁶ from it, 1.6 N
/// along X is 10⁶ of the second less 10⁶ of the first, and the third shares the first's.
#[test]
fn a_normal_near_two_others_is_the_first() {
    let normals = [Z, [1.6e-6, 0.0, 1.0], [0.8e-6, 0.0, 1.0]];
    let pushed = at_a_corner(normals, &each(), [0.0; 3], [1.6, 0.0, 0.0]);
    let by_hand = [[0.0, 0.0, -5e5], [1.6, 0.0, 1e6], [0.0, 0.0, -5e5]];
    for (pushed, by_hand) in pushed.iter().zip(by_hand) {
        near(*pushed, by_hand, 1e-3);
    }
}

/// Three normals in one plane, 120° apart, hold two directions, and a force there can be
/// written along them in many ways. The smallest gives each two thirds of its part along that
/// normal, since n nᵀ over the three adds to 3/2 of the plane's unit.
#[test]
fn more_normals_than_directions_take_the_smallest_shares() {
    let half = 3.0_f64.sqrt() / 2.0;
    let normals = [X, [-0.5, half, 0.0], [-0.5, -half, 0.0]];
    let force = [6.0, 9.0, 4.0];
    let pushed = at_a_corner(normals, &each(), [0.0; 3], force);
    for (pushed, normal) in pushed.iter().zip(normals) {
        let by = 2.0 / 3.0 * silico_protocol::vec3::dot(force, normal);
        near(*pushed, normal.map(|c| by * c), 1e-13);
    }
}

/// Where there are more normals than directions and two rollers have one of them, the smallest
/// is over the normals: along X, 120° from it, and 240°, a force of 6 N along X is 4, −2, and
/// −2 of them, by two thirds of its parts. The two on X then have 2 each. (The smallest over
/// the rollers would give those 2.4.)
#[test]
fn a_normal_two_rollers_have_counts_once_among_the_shares() {
    let root = 3.0_f64.sqrt();
    let normals = [X, [-0.5, root / 2.0, 0.0], [-0.5, -root / 2.0, 0.0]];
    let four = [roller(&[1]), roller(&[1]), roller(&[2]), roller(&[3])];
    let pushed = at_a_corner(normals, &four, [0.0; 3], [6.0, 0.0, 0.0]);
    let by_hand = [
        [2.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [1.0, -root, 0.0],
        [1.0, root, 0.0],
    ];
    for (pushed, by_hand) in pushed.iter().zip(by_hand) {
        near(*pushed, by_hand, 1e-14);
    }
}

/// Rollers with one normal share its part equally, whichever way round each has it, and one
/// that has it on two faces counts once. Normals 0.9 × 10⁻⁶ apart are one, the first.
#[test]
fn rollers_with_one_normal_share_it_equally() {
    let two = [roller(&[1, 2]), roller(&[3])];
    let down = [0.0, 0.0, -1.0];
    let pushed = at_a_corner([Z, Z, down], &two, [0.0; 3], [5.0, 5.0, 8.0]);
    assert_eq!(pushed, [[0.0, 0.0, 4.0]; 2]);
    let near_z = [0.9e-6, 0.0, 1.0];
    let pushed = at_a_corner([Z, Y, near_z], &two, [0.0; 3], [5.0, 6.0, 8.0]);
    assert_eq!(pushed, [[0.0, 6.0, 4.0], [0.0, 0.0, 4.0]]);
    // Past the holding angle they're two. Along X and Z the force is (5, 8), and a normal
    // 2 × 10⁻⁶ from Z needs 2.5 million newtons to give 5 of them along X, as Z does to take
    // the rest away. Their sum is still what the node has.
    let apart = [2e-6, 0.0, 1.0];
    let pushed = at_a_corner([Z, Y, apart], &two, [0.0; 3], [5.0, 6.0, 8.0]);
    near(pushed[1], [5.0, 0.0, 2.5e6], 1e-3);
    let sum: [f64; 3] = std::array::from_fn(|axis| pushed[0][axis] + pushed[1][axis]);
    near(sum, [5.0, 6.0, 8.0], 1e-8);
}

/// Two normals 2 × 10⁻⁶ apart with a third across them. By hand 1 N along Z is 5 × 10⁵ of the
/// third, whose part along X takes −2.5 × 10¹¹ of the second to undo, and that one's along Y
/// 2.5 × 10¹¹ of the first. So the rows they're worked from have to be square to each other to
/// the last bits: made so once, not twice, the parts come to 39 N along X.
#[test]
fn shares_past_the_limit_still_come_to_the_nodes_force() {
    let normals = [Y, [2e-6, 1.0, 0.0], [1.0, 0.0, 2e-6]];
    let pushed = at_a_corner(normals, &each(), [0.0; 3], [0.0, 0.0, 1.0]);
    near(pushed[2], [5e5, 0.0, 1.0], 1e-3);
    let sum: [f64; 3] = std::array::from_fn(|axis| pushed.iter().map(|part| part[axis]).sum());
    near(sum, [0.0, 0.0, 1.0], 1e-3);
}

/// Two normals nearer each other than the limit are two all the same where the later one holds
/// a direction those before it don't. X and Y hold two here, a third face's normal is
/// 0.5 × 10⁻⁶ out of their plane, and a fourth's 1.2 × 10⁻⁶, which holds Z. With c₃ + c₄ = s,
/// X has −0.6 s and Y −0.8 s, and c₃ ÷ 2 + 1.2 c₄ has to be 1.09 × 10⁶; of those the smallest
/// is c₃ = −10⁵ and c₄ = 9.5 × 10⁵.
#[test]
fn a_normal_that_holds_a_direction_is_never_taken_for_another() {
    let normals = [X, Y, [0.6, 0.8, 0.5e-6], [0.6, 0.8, 1.2e-6]];
    let on: Vec<_> = (0..)
        .zip(normals)
        .map(|(fixture, normal)| On {
            fixture,
            along: Some(normal),
        })
        .collect();
    let by_hand = [
        [-510_000.0, 0.0, 0.0],
        [0.0, -680_000.0, 0.0],
        [-60_000.0, -80_000.0, -0.05],
        [570_000.0, 760_000.0, 1.14],
    ];
    let shared = shared(&on, [0.0, 0.0, 1.09]);
    assert_eq!(shared.len(), 4);
    for (at, ((part, rollers), by_hand)) in shared.iter().zip(by_hand).enumerate() {
        assert_eq!(*rollers, [at].into());
        near(*part, by_hand, 1e-3);
    }
}

/// The parts add up to what the node has along what's held, whatever the normals: a third all
/// but in the plane of the first two holds no direction, and gives none of what's across it.
#[test]
fn a_normal_that_holds_no_direction_gives_only_whats_held() {
    let between = [0.6, 0.8, 9e-7];
    let pushed = at_a_corner([X, Y, between], &each(), [0.0; 3], [100.0, -50.0, 1e6]);
    let sum: [f64; 3] = std::array::from_fn(|axis| pushed.iter().map(|part| part[axis]).sum());
    near(sum, [100.0, -50.0, 0.0], 1e-12);
    // In that plane the smallest shares are 94, −58, and 10.
    let by_hand = [[94.0, 0.0, 0.0], [0.0, -58.0, 0.0], [6.0, 8.0, 0.0]];
    for (pushed, by_hand) in pushed.iter().zip(by_hand) {
        near(*pushed, by_hand, 1e-9);
    }
    assert!(pushed.iter().all(|part| part[2] == 0.0), "{pushed:?}");
}

/// A moment is about the point it's asked for: 3 N along x at (0, 0, 2) turns by 6 N·mm about
/// y there, and about (0, 0, 2) by nothing.
#[test]
fn a_moment_is_about_the_point_asked_for() {
    let mut wrench = Wrench::default();
    wrench.add([0.0, 0.0, 2.0], [3.0, 0.0, 0.0]);
    assert_eq!(wrench.moment([0.0; 3]), [0.0, 6.0, 0.0]);
    assert_eq!(wrench.moment([0.0, 0.0, 2.0]), [0.0; 3]);
    assert_eq!(wrench.moment([5.0, 1.0, 0.0]), [0.0, 6.0, 3.0]);
    // A second, equal and opposite and 1 mm along y from it, leaves a couple, which is the
    // same about every point.
    wrench.add([0.0, 1.0, 2.0], [-3.0, 0.0, 0.0]);
    assert_eq!(wrench.force, [0.0; 3]);
    assert_eq!(wrench.moment([0.0; 3]), [0.0, 0.0, 3.0]);
    assert_eq!(wrench.moment([7.0, 8.0, 9.0]), [0.0, 0.0, 3.0]);
}

/// Holds of another mesh, with a node this one hasn't, are a bug and no panic.
#[test]
fn holds_of_another_mesh_are_a_bug() {
    let cells = [2, 2, 2];
    let mesh = block(cells, |at| at);
    let sound = Sound::unchecked(&mesh, &facets(cells));
    let skin = Skin::new(&sound);
    let holds = Holds::new(&skin, &sides([1.0; 3], |at| at), &[roller(&[2])]).unwrap();
    let one = one_element();
    let still = |nodes: usize| vec![[0.0; 3]; nodes];
    let loaded = |nodes: usize| Loaded {
        forces: pairs(&still(nodes)),
        loads: Vec::new(),
        shown: Vec::new(),
    };
    let bare = Sound::unchecked(&one, &[]);
    let nothing = Holds::new(&Skin::new(&bare), &[], &[]).unwrap();
    // The least that's past this one: its eleventh node.
    let past = Holds {
        group: [(10, 0)].into(),
        groups: vec![Vec::new()],
        ..nothing.clone()
    };
    assert!(Reactions::new(&one, &nothing, &loaded(10), &still(10)).is_ok());
    for (holds, loaded, internal) in [
        (&holds, loaded(10), still(10)),
        (&past, loaded(10), still(10)),
        (&nothing, loaded(9), still(10)),
        (&nothing, loaded(11), still(10)),
        (&nothing, loaded(10), still(9)),
        (&nothing, loaded(10), still(11)),
    ] {
        let error = Reactions::new(&one, holds, &loaded, &internal).unwrap_err();
        assert_eq!(error.code(), crate::ErrorCode::Internal);
        assert_eq!(
            error.message(),
            "a study's holds, its loads, or its answer isn't of its mesh of 10 nodes"
        );
    }
}
