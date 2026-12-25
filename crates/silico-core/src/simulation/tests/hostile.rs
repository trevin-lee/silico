//! Numbers at the ends of what a double holds, and rollers at every slant, read back out of
//! the deck by a reader that takes a line as `ccx` does; rollers all but parallel; and loads
//! on a block of any shape and place.

use proptest::prelude::*;
use silico_protocol::vec3::{dot, norm};

use super::super::*;
use super::block::{Case, block};
use super::body::{facets, flat};
use super::decks::one_element;
use super::helds::left;
use super::pushbacks::{at_a_corner, roller};

/// A deck's numbers, as `ccx` takes them: what's between commas, 20 characters at the most.
#[derive(Debug, Default)]
struct Taken {
    nodes: Vec<[f64; 3]>,
    forces: Vec<[f64; 3]>,
    /// The node, the component it settles, and what's times each of its components.
    rows: Vec<(u32, usize, [f64; 3])>,
}

fn taken(text: &str) -> Taken {
    let number = |part: &str| -> f64 {
        assert!(part.len() <= 20, "ccx drops the end of {part}");
        part.parse().unwrap()
    };
    let count = |part: &str| -> usize { part.parse().unwrap() };
    let mut taken = Taken::default();
    let mut card = "";
    for line in text.lines().filter(|line| !line.starts_with("**")) {
        if line.starts_with('*') {
            card = line.split(',').next().unwrap();
            continue;
        }
        let parts: Vec<_> = line.split(',').collect();
        match card {
            "*NODE" => {
                assert_eq!(count(parts[0]), taken.nodes.len() + 1);
                taken.nodes.push([1, 2, 3].map(|part| number(parts[part])));
            }
            "*BOUNDARY" => {
                for axis in count(parts[1])..=count(parts[2]) {
                    let mut along = [0.0; 3];
                    along[axis - 1] = 1.0;
                    taken
                        .rows
                        .push((count(parts[0]) as u32 - 1, axis - 1, along));
                }
            }
            // How many terms, on a line of its own, and then the terms.
            "*EQUATION" if parts.len() == 1 => {
                taken.rows.push((u32::MAX, count(parts[0]), [0.0; 3]));
            }
            "*EQUATION" => {
                let (node, settles, along) = taken.rows.last_mut().unwrap();
                assert_eq!(parts.len(), 3 * *settles, "{line}");
                *node = count(parts[0]) as u32 - 1;
                *settles = count(parts[1]) - 1;
                for term in parts.chunks(3) {
                    assert_eq!(count(term[0]) as u32 - 1, *node);
                    along[count(term[1]) - 1] = number(term[2]);
                }
            }
            "*CLOAD" => {
                taken.forces.resize(taken.nodes.len(), [0.0; 3]);
                taken.forces[count(parts[0]) - 1][count(parts[1]) - 1] = number(parts[2]);
            }
            _ => {}
        }
    }
    taken.forces.resize(taken.nodes.len(), [0.0; 3]);
    taken
}

/// The numbers that break things more often than any others do, among all the rest.
fn hostile() -> impl Strategy<Value = f64> {
    prop_oneof![
        prop::sample::select(vec![
            0.0,
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MAX,
            f64::MIN,
            f64::MIN_POSITIVE,
            5e-324,
            -5e-324,
            f64::EPSILON,
            1.0 + f64::EPSILON,
            -1.234_567_890_123_456_7e-102,
            1e6,
            -1e-7,
        ]),
        prop::num::f64::ANY,
        -1e3..1e3_f64,
    ]
}

/// One of those that's a number.
pub(super) fn finite() -> impl Strategy<Value = f64> {
    hostile().prop_filter("a number", |value| value.is_finite())
}

/// A unit direction: an axis, one a last bit off an axis, or any.
fn direction() -> impl Strategy<Value = [f64; 3]> {
    let part = || prop::sample::select(vec![0.0, -0.0, 1.0, -1.0, 1e-17, -1e-9, 0.6, 0.8, 1e-300]);
    [part(), part(), part()]
        .prop_filter("a direction has a length", |along| norm(*along) > 0.5)
        .prop_map(normalize)
}

/// How far a normal leans from another, from nothing to a little past the holding angle.
fn lean() -> impl Strategy<Value = [f64; 3]> {
    let part = || prop::sample::select(vec![0.0, 1e-16, -3e-7, 9.9e-7, -1.01e-6, 5e-6, 0.3]);
    [part(), part(), part()]
}

/// The bits of each number, either zero as 0.
fn bits(of: &[[f64; 3]]) -> Vec<u64> {
    let parts = of.iter().flatten();
    parts.map(|part| (part + 0.0).to_bits()).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// One number that isn't, anywhere, and there's no mesh, or no deck.
    #[test]
    fn a_number_that_isnt_one_is_refused(
        node in 0..10_usize,
        axis in 0..3_usize,
        bad in prop::sample::select(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY]),
    ) {
        let mut places = one_element().nodes().to_vec();
        places[node][axis] = bad;
        prop_assert!(Mesh::new(places, one_element().elements().to_vec()).is_err());
        let mut case = Case::new(one_element());
        case.forces[node][axis] = bad;
        let refused = Deck::write(&case.study()).unwrap_err();
        prop_assert_eq!(refused.code(), crate::ErrorCode::Internal);
    }

    /// Whatever the numbers, what `ccx` reads in a deck is what the core judges its answer by,
    /// to the bit; and that's what the study had, but for the digits 20 characters can't hold.
    #[test]
    fn a_deck_says_what_the_core_takes_it_to_say(
        places in prop::array::uniform10([finite(), finite(), finite()]),
        forces in prop::array::uniform10([finite(), finite(), finite()]),
        one in direction(),
        other in direction(),
    ) {
        let mesh = Mesh::new(places.to_vec(), one_element().elements().to_vec());
        let mut case = Case::new(mesh.unwrap());
        case.forces = forces.to_vec();
        case.held.insert(3, Held::One(one));
        case.held.insert(4, Held::All);
        let square = cross(one, other);
        let two = (norm(square) > 0.1).then(|| [one, normalize(square)]);
        case.held.extend(two.map(|two| (7, Held::Two(two))));
        let deck = case.deck();
        let study = places.iter().chain(&forces).flatten();
        let wrote = deck.mesh.nodes().iter().chain(&deck.forces).flatten();
        for (had, wrote) in study.zip(wrote) {
            if format!("{had:e}").len() <= 20 {
                prop_assert_eq!(wrote, had);
            } else {
                // Half of the thirteenth digit's place, or, among the subnormals, less.
                let within = 5e-13 * had.abs() + f64::MIN_POSITIVE;
                prop_assert!((wrote - had).abs() <= within, "{had:e} as {wrote:e}");
            }
        }
        let taken = taken(&deck.text);
        prop_assert_eq!(bits(&taken.nodes), bits(deck.mesh.nodes()));
        prop_assert_eq!(bits(&taken.forces), bits(&deck.forces));
        prop_assert_eq!(taken.rows.len(), deck.rows.len());
        for row in &deck.rows {
            let (_, _, along) = taken
                .rows
                .iter()
                .find(|(node, settles, _)| (*node, *settles) == (row.node, row.settles))
                .unwrap();
            // One held alone doesn't move, whichever way along itself its row points.
            let alone = row.along.iter().filter(|part| **part != 0.0).count() == 1;
            let sign = if alone { row.along[row.settles] } else { 1.0 };
            prop_assert_eq!(bits(&[row.along.map(|part| part / sign)]), bits(&[*along]));
        }
        // What two rollers leave free is square to both, in the rows as in the rollers.
        if let Some(two) = two {
            let rows = deck.rows.iter().filter(|row| row.node == 7);
            let [along] = free(&rows.map(|row| row.along).collect::<Vec<_>>())[..] else {
                panic!("two rollers leave more than one way free");
            };
            for roller in two {
                prop_assert!(dot(roller, along).abs() < 1e-15);
            }
        }
    }

    /// Three rollers that meet at a node, some of them all but parallel. What's left free is
    /// square to each normal, by the holding angle. And what the three push with adds up to
    /// the node's force less its part along what's free, to what rounding is worth in the
    /// greatest share, which can be 10¹⁵ N.
    #[test]
    fn rollers_push_with_what_they_hold_and_no_more(
        from in [direction(), direction()],
        picked in prop::array::uniform3(0..2_usize),
        leans in [lean(), lean(), lean()],
        force in prop::array::uniform3(-1e3..1e3_f64),
    ) {
        let normals: [[f64; 3]; 3] = std::array::from_fn(|at| {
            let (from, lean) = (from[picked[at]], leans[at]);
            normalize(std::array::from_fn(|axis| from[axis] + lean[axis]))
        });
        let freedom = left(&normals);
        let slides = freedom.motions.iter().filter(|motion| motion.kind == MotionKind::Slide);
        let mut held = force;
        for Motion { direction, .. } in slides {
            prop_assert!((norm(*direction) - 1.0).abs() < 1e-15);
            for normal in normals {
                prop_assert!(dot(*direction, normal).abs() < 1.000_001e-6, "{normals:?}");
            }
            let along = dot(force, *direction);
            held = std::array::from_fn(|axis| held[axis] - along * direction[axis]);
        }
        if let Some(Nearly { degrees, .. }) = freedom.nearly {
            prop_assert!(degrees > 0.5e-6 && degrees < 5.7296e-5, "{degrees}");
        }
        let rollers = [1, 2, 3].map(|face| roller(&[face]));
        let pushed = at_a_corner(normals, &rollers, [0.0; 3], force);
        let greatest = pushed.iter().flatten().fold(1e3_f64, |most, part| most.max(part.abs()));
        for axis in 0..3 {
            let sum: f64 = pushed.iter().map(|part| part[axis]).sum();
            let off = (sum - held[axis]).abs();
            prop_assert!(off < 1e-14 * greatest, "{pushed:?}, {held:?}, {normals:?}");
        }
    }

    /// A block sheared, stretched, and moved keeps its faces flat and its middles its middles.
    /// So a force acts through its face's, and gravity through the block's; and one pressure
    /// all over it comes to nothing.
    #[test]
    fn loads_act_through_the_middles_of_any_block(
        sides in prop::array::uniform3(0.1..100.0_f64),
        shear in prop::array::uniform3(-2.0..2.0_f64),
        put in prop::array::uniform3(-1e4..1e4_f64),
        along in direction(),
    ) {
        let place = |[u, v, w]: [f64; 3]| {
            let [x, y, z] = [sides[0] * u, sides[1] * v, sides[2] * w];
            [put[0] + x + shear[0] * y + shear[1] * z, put[1] + y + shear[2] * z, put[2] + z]
        };
        let cells = [1, 2, 1];
        let mesh = block(cells, place);
        let sound = Sound::unchecked(&mesh, &facets(cells));
        let skin = Skin::new(&sound);
        // What each measures and faces isn't asked of any of these.
        let body = vec![flat([1.0, 0.0, 0.0], 1.0); 6];
        let direct = |face| Load::Force(ForceLoad {
            faces: vec![face],
            newtons: 100.0,
            share: Share::Each,
            along: Along::Direction(along),
            reversed: false,
        });
        let mut loads: Vec<_> = (1..=6).map(direct).collect();
        loads.push(Load::Gravity {
            kilograms: 10.0,
            acceleration: 10.0,
            direction: along,
            reversed: false,
        });
        let middles = [
            [0.0, 0.5, 0.5],
            [1.0, 0.5, 0.5],
            [0.5, 0.0, 0.5],
            [0.5, 1.0, 0.5],
            [0.5, 0.5, 0.0],
            [0.5, 0.5, 1.0],
            [0.5, 0.5, 0.5],
        ];
        let loaded = Loaded::new(&skin, &body, &loads).unwrap();
        for (wrench, middle) in loaded.loads.iter().zip(middles) {
            for axis in 0..3 {
                prop_assert!((wrench.force[axis] - 100.0 * along[axis]).abs() < 1e-10);
                // At 10⁴ from the origin a place is rounded by 10⁻¹², which moves the middle
                // of a facet 0.1 across by up to 10⁻⁸ of what 100 N acts at.
                let turned = wrench.moment(place(middle))[axis];
                prop_assert!(turned.abs() < 2e-6, "{turned}");
            }
        }
        let all = Load::Pressure {
            faces: (1..=6).collect(),
            megapascals: 1.0,
            reversed: false,
        };
        let all = Loaded::new(&skin, &body, &[all]).unwrap().loads[0];
        // Of forces that come to 200,000 N at the most, on faces of up to 100 by 500 mm.
        for axis in 0..3 {
            prop_assert!(all.force[axis].abs() < 1e-7, "{:?}", all.force);
            prop_assert!(all.moment(put)[axis].abs() < 1e-3, "{:?}", all.moment(put));
        }
    }
}
