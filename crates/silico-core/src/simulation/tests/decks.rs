//! What the writer writes, and what the core takes `ccx` to read in it.

use proptest::prelude::*;

use super::super::number::written;
use super::super::*;
use super::block::{Case, block};

/// The corners of a tetrahedron 10 mm along each axis, and the middles of its edges.
pub(super) fn one_element() -> Mesh {
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
        [5.0, 0.0, 0.0],
        [5.0, 5.0, 0.0],
        [0.0, 5.0, 0.0],
        [0.0, 0.0, 5.0],
        [5.0, 0.0, 5.0],
        [0.0, 5.0, 5.0],
    ];
    Mesh::new(nodes, vec![[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]]).unwrap()
}

/// Every kind of line there is, by hand from section 6. Node 5 slides on a plane whose normal
/// is (0.6, 0, 0.8), so its z follows its x; node 6 slides along (−0.6, 0.8, 0), so its x
/// follows its y, by 0.6 ÷ 0.8, which is a last bit under 0.75 in doubles.
#[test]
fn a_deck_of_one_element_is_byte_for_byte_by_hand() {
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let mut case = Case::new(one_element());
    case.material.pascals = 70_000_000_000;
    case.fixtures = vec![
        ShownFixture {
            kind: FixtureKind::Fixed,
            nodes: [0].into(),
        },
        ShownFixture {
            kind: FixtureKind::Roller,
            nodes: [5, 4, 3, 2, 1].into(),
        },
    ];
    case.loads = vec![
        ShownLoad::Force([7, 9].into()),
        ShownLoad::Gravity,
        ShownLoad::Pressure([8].into()),
    ];
    case.held = [
        (5, Held::Two([z, [0.8, 0.6, 0.0]])),
        (4, Held::One([0.6, 0.0, 0.8])),
        (3, Held::Two([x, z])),
        (2, Held::One([0.0, -1.0, 0.0])),
        (1, Held::Two([y, z])),
        (0, Held::All),
    ]
    .into();
    case.forces[9] = [1.5, -0.0, 0.0];
    case.forces[7] = [0.0, -5.0 / 6.0, 1.0 / 819_200.0];
    let deck = case.deck();
    assert_eq!(deck.mesh(), &case.mesh);
    assert_eq!(deck.forces(), case.forces);
    assert_eq!(
        deck.text(),
        "\
** Units: mm, N, MPa, t, s
*NODE, NSET=Nall
1,0,0,0
2,10,0,0
3,0,10,0
4,0,0,10
5,5,0,0
6,5,5,0
7,0,5,0
8,0,0,5
9,5,0,5
10,0,5,5
*ELEMENT, TYPE=C3D10, ELSET=E1
1,1,2,3,4,5,6,7,8,9,10
** Fixture 1: fixed
*NSET, NSET=H1
1
** Fixture 2: roller
*NSET, NSET=H2
2,3,4,5,6
** Load 1: force
*NSET, NSET=L1
8,10
** Load 2: gravity
** Load 3: pressure
*NSET, NSET=L3
9
*MATERIAL, NAME=M1
*ELASTIC
70000,0.3
*SOLID SECTION, ELSET=E1, MATERIAL=M1
*BOUNDARY
1,1,3
2,2,3
3,2,2
4,1,1
4,3,3
6,3,3
*EQUATION
2
5,3,0.8,5,1,0.6
2
6,1,1,6,2,0.7499999999999999
*STEP
*STATIC, SOLVER=SPOOLES
*CLOAD
8,2,-0.8333333333333334
8,3,1.220703125e-6
10,1,1.5
*NODE OUTPUT, DOUBLE
U
*END STEP
"
    );
    // Nothing had to be rounded, so what `ccx` reads is what the study had.
    assert_eq!(deck.mesh, case.mesh);
    assert_eq!(deck.forces, case.forces);
}

/// A study nothing holds and nothing loads has no card for either.
#[test]
fn a_card_with_nothing_under_it_is_left_out() {
    let text = Case::new(one_element()).deck().text;
    let cards: Vec<_> = text.lines().filter(|line| line.starts_with('*')).collect();
    assert_eq!(
        cards,
        [
            "** Units: mm, N, MPa, t, s",
            "*NODE, NSET=Nall",
            "*ELEMENT, TYPE=C3D10, ELSET=E1",
            "*MATERIAL, NAME=M1",
            "*ELASTIC",
            "*SOLID SECTION, ELSET=E1, MATERIAL=M1",
            "*STEP",
            "*STATIC, SOLVER=SPOOLES",
            "*NODE OUTPUT, DOUBLE",
            "*END STEP",
        ]
    );
    assert!(text.ends_with("U\n*END STEP\n"));
}

/// `ccx` reads 16 numbers of a line, and the most a set's can hold.
#[test]
fn a_set_has_sixteen_nodes_to_a_line() {
    let written = |count: u32| {
        let mut case = Case::new(block([2, 1, 1], |at| at));
        case.loads = vec![ShownLoad::Force((0..count).collect())];
        let text = case.deck().text;
        let set = text.split("NSET=L1\n").nth(1).unwrap();
        set.split("*MATERIAL").next().unwrap().to_string()
    };
    let sixteen = "1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16\n";
    assert_eq!(written(16), sixteen);
    assert_eq!(written(17), format!("{sixteen}17\n"));
    assert_eq!(
        written(33),
        format!("{sixteen}17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32\n33\n")
    );
}

/// Three components, the greatest first: (1, 2, 2) ÷ 3, whose y is the first of its two
/// greatest. And two rollers square to each other whose line is (2, −2, 1) ÷ 3, so x moves,
/// and y and z follow it by −1 and a half: the products are of thirds, and none rounds.
#[test]
fn a_roller_at_a_slant_is_an_equation_with_its_greatest_component_first() {
    let third = 1.0 / 3.0;
    let twice = 2.0 / 3.0;
    let mut case = Case::new(one_element());
    case.held = [
        (0, Held::One([third, twice, twice])),
        (
            1,
            Held::Two([[third, twice, twice], [twice, third, -twice]]),
        ),
        (2, Held::One([-twice, third, twice])),
    ]
    .into();
    let deck = case.deck();
    let equations = deck.text.split("*EQUATION\n").nth(1).unwrap();
    assert_eq!(
        equations.split("*STEP").next().unwrap(),
        "\
3
1,2,0.6666666666666666,1,1,0.3333333333333333,1,3,0.6666666666666666
2
2,2,1,2,1,1
2
2,3,1,2,1,-0.5
3
3,1,-0.6666666666666666,3,2,0.3333333333333333,3,3,0.6666666666666666
"
    );
    assert!(!deck.text.contains("*BOUNDARY"));
    let rows: Vec<_> = deck
        .rows
        .iter()
        .map(|row| (row.node, row.settles, row.along))
        .collect();
    assert_eq!(
        rows,
        [
            (0, 1, [third, twice, twice]),
            (1, 1, [1.0, 1.0, 0.0]),
            (1, 2, [-0.5, 0.0, 1.0]),
            (2, 0, [-twice, third, twice]),
        ]
    );
}

/// `ccx` reads 20 characters. Each text is the shortest decimal that reads back as its
/// double, by Python's `repr`, laid out by hand; one that's longer than 20 characters is
/// rounded by hand to the most digits that fit.
#[test]
fn a_number_never_passes_twenty_characters() {
    for (value, expected) in [
        (0.0, "0"),
        (-0.0, "0"),
        (1.0, "1"),
        (-300.0, "-300"),
        (12.5, "12.5"),
        (0.0001, "0.0001"),
        (0.000_012_5, "1.25e-5"),
        (1e19, "10000000000000000000"),
        (1e20, "1e20"),
        (-1e19, "-1e19"),
        (1.5e300, "1.5e300"),
        (0.1 + 0.2, "0.30000000000000004"),
        // Exactly 20.
        (-0.1 - 0.2, "-0.30000000000000004"),
        (0.1 * 0.1, "0.010000000000000002"),
        (1.234_567_890_123_456e-5, "1.234567890123456e-5"),
        // 21, plain or not, so a digit goes: here the last, and the zeros before it.
        (-0.1 * 0.1, "-0.01"),
        // The first two of FreeCAD's three (`test_mesh.py`, `test_writeAbaqus_precision`):
        // a whole number of exactly 20, its sign among them; and one of 13 decimals.
        (-5_000_000_000_000_000_000.1, "-5000000000000000000"),
        (-1.123_456_789_123_456e-14, "-1.1234567891235e-14"),
        // Its third, the narrowest: two signs and three digits of exponent leave 13 digits.
        (-1.234_567_890_123_456e-102, "-1.234567890123e-102"),
        (1.234_567_890_123_456e-102, "1.2345678901235e-102"),
        // Fifteen digits of the greatest double round past it.
        (f64::MAX, "1.7976931348623e308"),
    ] {
        let (text, read) = written(value).unwrap();
        assert_eq!(text, expected, "{value:e}");
        assert_eq!(read.to_bits(), (expected.parse::<f64>().unwrap()).to_bits());
    }
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(written(value), None);
    }
}

proptest! {
    /// Whatever the double: at most 20 characters, which read as the double the core takes;
    /// the double itself where its shortest text fits; and never off by more than half of the
    /// thirteenth digit's place.
    #[test]
    fn a_number_reads_back_as_the_core_takes_it(bits in any::<u64>()) {
        let value = f64::from_bits(bits);
        prop_assume!(value.is_finite());
        let (text, read) = written(value).unwrap();
        prop_assert!(text.len() <= 20, "{text}");
        prop_assert_eq!(text.parse::<f64>().unwrap(), read);
        if format!("{value:e}").len() <= 20 {
            prop_assert_eq!(read, value);
        }
        if value.is_normal() {
            prop_assert!(((read - value) / value).abs() <= 5e-13, "{value:e} as {text}");
        }
    }
}

/// The modulus and Poisson's ratio are the document's own digits, down to its last.
#[test]
fn a_material_is_written_by_its_own_digits() {
    let written = |pascals: i64, billionths: i64| {
        let mut case = Case::new(one_element());
        case.material = Elastic {
            pascals,
            poisson: Proportion::from_billionths(billionths),
        };
        Deck::write(&case.study()).map(|deck| {
            let deck = deck.unwrap();
            let line = deck.text.split("*ELASTIC\n").nth(1).unwrap();
            (line.lines().next().unwrap().to_string(), deck.material)
        })
    };
    for (pascals, billionths, expected) in [
        (70_000_000_000, 330_000_000, ["70000", "0.33"]),
        (1, 1, ["0.000001", "0.000000001"]),
        (68_900_001_000, -300_000_000, ["68900.001", "-0.3"]),
        // The most a document's numbers go to, of 20 characters.
        (i64::MAX, 0, ["9223372036854.775807", "0"]),
    ] {
        let (line, material) = written(pascals, billionths).unwrap();
        assert_eq!(line, expected.join(","));
        let [modulus, poisson] = expected.map(|text| text.parse().unwrap());
        assert_eq!(material, Lame::new(modulus, poisson));
    }
    // 21 characters, and no digit of the document's is dropped to fit.
    let refused = written(i64::MIN, 0).unwrap_err();
    assert_eq!(refused.code(), crate::ErrorCode::Internal);
    assert_eq!(
        refused.message(),
        "-9223372036854.775808 doesn't fit a study's deck"
    );
}

/// The core judges by the numbers `ccx` reads. −0.010000000000000002 is 21 characters, and
/// 16 of its digits read as −0.01.
#[test]
fn a_number_that_lost_digits_is_what_the_core_works_with() {
    let long = -0.1 * 0.1;
    assert_ne!(long, -0.01);
    let mut nodes = one_element().nodes().to_vec();
    nodes[0] = [long, 0.0, 0.0];
    let mut case = Case::new(Mesh::new(nodes, one_element().elements().to_vec()).unwrap());
    case.forces[3] = [0.0, long, 0.0];
    let y = (1.0 - long * long).sqrt();
    case.held = [(5, Held::One([long, y, 0.0]))].into();
    let deck = case.deck();
    assert_eq!(deck.mesh.nodes()[0], [-0.01, 0.0, 0.0]);
    assert_eq!(deck.forces[3], [0.0, -0.01, 0.0]);
    assert_eq!(deck.rows[0].along, [-0.01, y, 0.0]);
}

/// FreeCAD's own test of its writer (`femtest/app/test_mesh.py`, `tetra10_mesh.inp`): its
/// element's nodes 1 to 10 reach the deck as 2, 1, 3, 4, 5, 7, 6, 9, 8, 10. In that order it
/// has the 432 mm³ worked by hand in docs/ports/fem.md, 2.2, and each midnode is the middle
/// of the edge the order says it's on.
#[test]
fn freecads_element_has_its_volume_in_this_order() {
    let corners = [
        [6.0, 12.0, 18.0],
        [0.0, 0.0, 18.0],
        [12.0, 0.0, 18.0],
        [6.0, 6.0, 0.0],
    ];
    let mids = [
        [3.0, 6.0, 18.0],
        [6.0, 0.0, 18.0],
        [9.0, 6.0, 18.0],
        [6.0, 9.0, 9.0],
        [3.0, 3.0, 9.0],
        [9.0, 3.0, 9.0],
    ];
    let nodes: Vec<[f64; 3]> = corners.into_iter().chain(mids).collect();
    let mesh = Mesh::new(nodes, vec![[1, 0, 2, 3, 4, 6, 5, 8, 7, 9]]).unwrap();
    let case = Case::new(mesh);
    let deck = case.deck();
    assert!(deck.text.contains("\n1,2,1,3,4,5,7,6,9,8,10\n"));
    let nodes = case.mesh.nodes();
    let of = |k: usize| nodes[case.mesh.elements()[0][k] as usize];
    for (mid, [a, b]) in [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]]
        .into_iter()
        .enumerate()
    {
        let middle: [f64; 3] = std::array::from_fn(|axis| (of(a)[axis] + of(b)[axis]) / 2.0);
        assert_eq!(of(4 + mid), middle);
    }
    // Pulled out by 1 mm for each mm along x, its stress is 1 MPa, and the work of the forces
    // on its nodes is the stress times the strain times the volume.
    let moved: Vec<[f64; 3]> = case
        .mesh
        .nodes()
        .iter()
        .map(|at| [at[0], 0.0, 0.0])
        .collect();
    let worked = element::work(&case.mesh, Lame::new(1.0, 0.0), &moved).unwrap();
    let work: f64 = moved
        .iter()
        .zip(&worked.internal)
        .map(|(u, f)| u[0] * f[0])
        .sum();
    assert!((work - 432.0).abs() < 1e-10, "{work}");
}

/// What the core made wrong is a bug of its own, said as one, and never a panic.
#[test]
fn a_study_that_doesnt_fit_its_mesh_is_a_bug() {
    let bug = |result: Result<(), crate::Error>, words: &str| {
        let error = result.unwrap_err();
        assert_eq!(error.code(), crate::ErrorCode::Internal);
        assert_eq!(error.message(), words);
    };
    let nodes = one_element().nodes().to_vec();
    let mesh = |nodes: &[[f64; 3]], elements: &[[u32; 10]]| {
        Mesh::new(nodes.to_vec(), elements.to_vec()).map(|_| ())
    };
    let whole = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
    bug(mesh(&nodes, &[]), "a study's mesh has no element");
    let past = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10];
    bug(
        mesh(&nodes, &[past]),
        "element 1 of a study's mesh has node 11, and the mesh has 10",
    );
    let mut more = nodes.clone();
    more.push([1.0; 3]);
    bug(
        mesh(&more, &[whole]),
        "node 11 of a study's mesh is in no element",
    );
    more[10] = [0.0, f64::NAN, 0.0];
    bug(
        mesh(&more, &[whole, past]),
        "node 11 of a study's mesh isn't at a finite place",
    );
    let written = |change: &dyn Fn(&mut Case)| {
        let mut case = Case::new(one_element());
        change(&mut case);
        Deck::write(&case.study()).map(|_| ())
    };
    bug(
        written(&|case| case.forces.push([0.0; 3])),
        "a study has 11 nodes' forces, and its mesh has 10 nodes",
    );
    bug(
        written(&|case| case.held = [(10, Held::All)].into()),
        "a study holds node 11, and its mesh has 10",
    );
    bug(
        written(&|case| case.forces[2][1] = f64::INFINITY),
        "a study's deck was given inf",
    );
    bug(
        written(&|case| case.held = [(0, Held::One([f64::NAN, 0.0, 1.0]))].into()),
        "a study's deck was given NaN",
    );
    bug(
        written(&|case| case.held = [(4, Held::One([0.0, -0.0, 0.0]))].into()),
        "a study holds node 5 along no direction",
    );
    let x = [1.0, 0.0, 0.0];
    bug(
        written(&|case| case.held = [(4, Held::Two([x, x.map(|part| -part)]))].into()),
        "a study holds node 5 along one direction twice",
    );
}

/// The text goes to the solver: the deck then has none, and all that its answer is judged by.
#[test]
fn a_decks_text_is_taken_and_not_copied() {
    let whole = Case::new(one_element()).deck();
    let mut deck = whole.clone();
    assert_eq!(deck.take_text(), whole.text());
    assert_eq!(deck.text(), "");
    assert_eq!((deck.mesh(), deck.forces()), (whole.mesh(), whole.forces()));
}

/// `ccx` warns of a deck with nothing free, and has no answer to it (`mastruct.c`), so there's
/// none. One node on a roller is enough to have one. What's wrong with a study is as wrong
/// where nothing can move.
#[test]
fn a_study_with_nothing_free_has_no_deck() {
    let written = |change: &dyn Fn(&mut Case)| {
        let mut case = Case::new(one_element());
        case.held = (0..10).map(|node| (node, Held::All)).collect();
        change(&mut case);
        Deck::write(&case.study())
    };
    assert_eq!(written(&|_| {}), Ok(None));
    let one_free = Held::Two([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let deck = written(&|case| _ = case.held.insert(9, one_free)).unwrap();
    assert!(deck.is_some());

    let bug = |refused: Result<Option<Deck>, crate::Error>, words: &str| {
        let error = refused.unwrap_err();
        assert_eq!(error.code(), crate::ErrorCode::Internal);
        assert_eq!(error.message(), words);
    };
    bug(
        written(&|case| case.forces[2][1] = f64::NAN),
        "a study's deck was given NaN",
    );
    bug(
        written(&|case| case.loads = vec![ShownLoad::Pressure([].into())]),
        "a study's set L1 has no node",
    );
}

/// A fixture or a load that lost its nodes would be solved without, and balance: `ccx` drops
/// an empty set without a word, and no card of the deck names one. FreeCAD's deck does, so
/// there `ccx` stops (docs/ports/fem.md, section 5: an error, for a support or a load that
/// finds no nodes).
#[test]
fn a_fixture_or_a_load_that_lost_its_nodes_is_a_bug() {
    let refused = |change: &dyn Fn(&mut Case)| {
        let mut case = Case::new(one_element());
        case.fix([0.0, 0.0, 1.0], 0.0);
        assert!(Deck::write(&case.study()).is_ok());
        change(&mut case);
        let error = Deck::write(&case.study()).unwrap_err();
        assert_eq!(error.code(), crate::ErrorCode::Internal);
        error.message().to_string()
    };
    let roller = |nodes: &[u32]| ShownFixture {
        kind: FixtureKind::Roller,
        nodes: nodes.iter().copied().collect(),
    };
    assert_eq!(
        refused(&|case| case.fixtures.push(roller(&[]))),
        "a study's set H2 has no node"
    );
    assert_eq!(
        refused(&|case| case.loads.push(ShownLoad::Force([].into()))),
        "a study's set L1 has no node"
    );
    assert_eq!(
        refused(&|case| case.loads = vec![ShownLoad::Gravity, ShownLoad::Pressure([].into())]),
        "a study's set L2 has no node"
    );
    // The sets are only shown, so what they say has to be so: node 4 isn't in the plane.
    assert_eq!(
        refused(&|case| case.fixtures.push(roller(&[2, 3]))),
        "fixture 2 of a study has node 4, and nothing holds it"
    );
    // Whichever node it is, and not only the last: node 5 is in it.
    assert_eq!(
        refused(&|case| case.fixtures.push(roller(&[2, 3, 4]))),
        "fixture 2 of a study has node 4, and nothing holds it"
    );
    assert_eq!(
        refused(&|case| case.held.retain(|&node, _| node != 1)),
        "fixture 1 of a study has node 2, and nothing holds it"
    );
    // A fixed face's node is held every way, whatever else is there (section 2.3): FreeCAD
    // holds its set along 1, 2, and 3. Held as a roller holds it, it would balance too.
    let x = [1.0, 0.0, 0.0];
    for held in [Held::One(x), Held::Two([x, [0.0, 1.0, 0.0]])] {
        assert_eq!(
            refused(&|case| case.held.extend([(1, held)])),
            "fixture 1 of a study has node 2, and it isn't held every way"
        );
        let mut case = Case::new(one_element());
        case.fixtures.push(roller(&[1]));
        case.held.insert(1, held);
        assert!(Deck::write(&case.study()).is_ok());
    }
    assert_eq!(
        refused(&|case| case.loads.push(ShownLoad::Force([3, 10].into()))),
        "a study's set L1 has node 11, and its mesh has 10"
    );
}
