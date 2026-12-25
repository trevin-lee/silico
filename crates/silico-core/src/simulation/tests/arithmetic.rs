//! The stress and the forces an element's movements come to.

use std::f64::consts::SQRT_2;

use super::super::element::{Worked, work};
use super::super::*;

/// λ and μ are both 1 at a modulus of 2.5 and a ratio of a quarter: 0.625 ÷ (1.25 × 0.5),
/// and 2.5 ÷ 2.5. So a gradient g's stress is its trace on the diagonal, plus g + gᵀ.
fn simple() -> Lame {
    Lame::new(2.5, 0.25)
}

#[test]
fn a_material_has_lames_numbers() {
    assert_eq!(
        simple(),
        Lame {
            lambda: 1.0,
            mu: 1.0
        }
    );
    // By hand: 210,000 × 0.3 ÷ (1.3 × 0.4), and 210,000 ÷ 2.6.
    let steel = Lame::new(210_000.0, 0.3);
    assert!((steel.lambda - 121_153.846_153_846_16).abs() < 1e-9);
    assert!((steel.mu - 80_769.230_769_230_77).abs() < 1e-9);
}

#[track_caller]
fn close<const N: usize>(got: &[f64; N], expected: &[f64; N], within: f64) {
    for (got, by_hand) in got.iter().zip(expected) {
        assert!(
            (got - by_hand).abs() <= within,
            "{got:?} by hand {by_hand:?}, in {expected:?}"
        );
    }
}

/// Four corners, each midnode in the middle of its edge.
fn straight(corners: [[f64; 3]; 4]) -> Vec<[f64; 3]> {
    let middle = |[a, b]: [usize; 2]| -> [f64; 3] {
        std::array::from_fn(|axis| (corners[a][axis] + corners[b][axis]) / 2.0)
    };
    let mids = [[0, 1], [1, 2], [2, 0], [0, 3], [1, 3], [2, 3]].map(middle);
    corners.into_iter().chain(mids).collect()
}

const WHOLE: [u32; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];

fn worked(nodes: &[[f64; 3]], elements: &[[u32; 10]], moved: &[[f64; 3]]) -> Worked {
    let mesh = Mesh::new(nodes.to_vec(), elements.to_vec()).unwrap();
    work(&mesh, simple(), moved).unwrap()
}

/// Every place `x` moves to g · x, where g is
///
/// ```text
///  1  2  3
///  5  7 11
/// 13 17 23
/// ```
///
/// Its trace is 31, so the stress is 33, 45, and 77 along the axes, and the three shears are
/// xy 2 + 5, yz 11 + 17, and zx 13 + 3: no two alike, so none can stand in another's place.
const SHEARED: Tensor = [33.0, 45.0, 77.0, 7.0, 28.0, 16.0];

fn sheared(at: &[f64; 3]) -> [f64; 3] {
    let [x, y, z] = *at;
    [
        x + 2.0 * y + 3.0 * z,
        5.0 * x + 7.0 * y + 11.0 * z,
        13.0 * x + 17.0 * y + 23.0 * z,
    ]
}

#[test]
fn three_distinct_shears_are_each_in_their_own_place() {
    // No edge along an axis, and one midnode off its edge: a uniform strain stays uniform in
    // a curved element.
    let mut nodes = straight([[0.0; 3], [4.0, 0.5, 0.0], [1.0, 3.0, 0.25], [1.0, 1.0, 2.0]]);
    nodes[5][2] -= 0.25;
    let moved: Vec<_> = nodes.iter().map(sheared).collect();
    let worked = worked(&nodes, &[WHOLE], &moved);
    // √(((33 − 45)² + (45 − 77)² + (77 − 33)²) ÷ 2 + 3 (7² + 28² + 16²)) = √(1552 + 3267).
    let size = 4819.0_f64.sqrt();
    for stress in &worked.stress {
        close(&stress.mean, &SHEARED, 1e-11);
        close(
            &[von_mises(&stress.mean), stress.least, stress.greatest],
            &[size; 3],
            1e-11,
        );
    }
}

/// On a straight element under a uniform stress S, a node's force is S times the integral of
/// its shape function's gradient: nothing at a corner, and at a midnode the volume times its
/// two corners' gradients. The tetrahedron 10 mm along each axis has 1000 ÷ 6 mm³ and
/// gradients (−1, −1, −1), (1, 0, 0), (0, 1, 0), and (0, 0, 1), over 10.
#[test]
fn a_uniform_stress_pushes_on_the_midnodes_alone() {
    let nodes = straight([
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ]);
    let moved: Vec<_> = nodes.iter().map(sheared).collect();
    let worked = worked(&nodes, &[WHOLE], &moved);
    let by_hand: [[f64; 3]; 10] = [
        [0.0; 3],
        [0.0; 3],
        [0.0; 3],
        [0.0; 3],
        // S times (0, −1, −1), (1, 1, 0), (−1, 0, −1), (−1, −1, 0), (1, 0, 1), (0, 1, 1).
        [-23.0, -73.0, -105.0],
        [40.0, 52.0, 44.0],
        [-49.0, -35.0, -93.0],
        [-40.0, -52.0, -44.0],
        [49.0, 35.0, 93.0],
        [23.0, 73.0, 105.0],
    ];
    for (force, by_hand) in worked.internal.iter().zip(by_hand) {
        close(force, &by_hand.map(|part| part * 100.0 / 6.0), 1e-10);
    }
}

/// A beam bent about z, whose stress is y MPa along x and nothing else: at a modulus E and a
/// ratio ν, with κ = 1 ÷ E, its places move by κxy, −κ(x² + ν(y² − z²)) ÷ 2, and −νκyz, which
/// ten nodes hold exactly. The strain along x is κy, along y and z −νκy, and no shear. Two
/// elements share the face opposite the origin, so each corner's own stress is told from any
/// other's: a point taken for another, or a mean of the four, would show.
#[test]
fn bending_on_two_elements_gives_each_corner_its_own() {
    let (nodes, elements) = pair();
    let moved: Vec<_> = nodes
        .iter()
        .map(|&[x, y, z]| {
            let (bend, ratio) = (1.0 / 2.5, 0.25);
            [
                bend * x * y,
                -bend * (x * x + ratio * (y * y - z * z)) / 2.0,
                -ratio * bend * y * z,
            ]
        })
        .collect();
    let worked = worked(&nodes, &elements, &moved);
    for (stress, [_, y, _]) in worked.stress.iter().zip(&nodes) {
        close(&stress.mean, &[*y, 0.0, 0.0, 0.0, 0.0, 0.0], 1e-11);
        close(&[stress.least, stress.greatest], &[*y; 2], 1e-11);
    }
}

/// The tetrahedron 10 mm along each axis, and the one past its slanted face, to (10, 10, 10).
fn pair() -> (Vec<[f64; 3]>, [[u32; 10]; 2]) {
    let mut nodes = straight([
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ]);
    nodes.extend([
        [10.0, 10.0, 10.0],
        [10.0, 5.0, 5.0],
        [5.0, 10.0, 5.0],
        [5.0, 5.0, 10.0],
    ]);
    // Its corners are 2, 3, 4, and 11, and its midnodes on the face the first's 6, 10, and 9.
    (nodes, [WHOLE, [1, 2, 3, 10, 5, 9, 8, 11, 12, 13]])
}

/// The first of the pair doesn't move, and the second is pulled along x by its distance from
/// the face they share, so the stress jumps there: 0 on one side; and on the other, whose
/// gradient is (1, 1, 1) along x, 3 along x, 1 along y and z, and shears of 1 in xy and zx.
/// A node of both has the mean, and keeps each side's own size, 0 and √(4 + 6), and which side
/// the greater is.
#[test]
fn a_shared_node_has_the_mean_and_keeps_the_least_and_the_greatest() {
    let (nodes, elements) = pair();
    let moved: Vec<_> = nodes
        .iter()
        .map(|[x, y, z]| [(x + y + z - 10.0).max(0.0), 0.0, 0.0])
        .collect();
    let worked = worked(&nodes, &elements, &moved);
    let full = [3.0, 1.0, 1.0, 1.0, 0.0, 1.0];
    let size = 10.0_f64.sqrt();
    let (first, second) = ([0, 4, 6, 7], [10, 11, 12, 13]);
    for (node, stress) in worked.stress.iter().enumerate() {
        let (part, least, greatest, side) = match node {
            _ if first.contains(&node) => (0.0, 0.0, 0.0, 0),
            _ if second.contains(&node) => (1.0, size, size, 1),
            _ => (0.5, 0.0, size, 1),
        };
        assert_eq!(stress.greatest_in, side, "node {node}");
        close(&stress.mean, &full.map(|by| by * part), 1e-12);
        close(&[stress.least, stress.greatest], &[least, greatest], 1e-12);
    }
}

/// The greatest is told from the last: here it's in the first; and where they're alike it's the
/// first's.
#[test]
fn the_element_whose_the_greatest_is_neednt_be_the_last() {
    let (nodes, [one, other]) = pair();
    let moved: Vec<_> = nodes
        .iter()
        .map(|[x, y, z]| [(x + y + z - 10.0).max(0.0), 0.0, 0.0])
        .collect();
    let still = vec![[0.0; 3]; nodes.len()];
    let turned = worked(&nodes, &[other, one], &moved);
    let alike = worked(&nodes, &[one, other], &still);
    for shared in [1, 2, 3, 5, 8, 9] {
        assert!(turned.stress[shared].greatest > 3.0);
        assert_eq!(turned.stress[shared].greatest_in, 0, "node {shared}");
        assert_eq!(alike.stress[shared].greatest_in, 0, "node {shared}");
    }
}

/// A node's force and both its sizes are sums over the elements that have it: the pair's are
/// each one's, worked alone.
#[test]
fn a_node_of_two_elements_has_what_each_puts_there() {
    let (nodes, elements) = pair();
    let moved: Vec<_> = nodes.iter().map(sheared).collect();
    let both = worked(&nodes, &elements, &moved);
    let mut sums = vec![[[0.0; 3]; 3]; nodes.len()];
    for has in elements {
        let places = has.map(|node| nodes[node as usize]);
        let moves = has.map(|node| moved[node as usize]);
        let alone = worked(&places, &[WHOLE], &moves);
        for (k, node) in has.into_iter().enumerate() {
            let parts = [alone.internal[k], alone.moving[k], alone.shaping[k]];
            for (sum, part) in sums[node as usize].iter_mut().zip(parts) {
                for axis in 0..3 {
                    sum[axis] += part[axis];
                }
            }
        }
    }
    for (node, [internal, moving, shaping]) in sums.iter().enumerate() {
        close(&both.internal[node], internal, 1e-9);
        close(&both.moving[node], moving, 1e-9);
        close(&both.shaping[node], shaping, 1e-9);
    }
}

/// `femtest/app/test_result.py`, FreeCAD's test of the von Mises stress at one node of a
/// cantilever: 283.2082, from these, with its Sxz and Syz the other way round.
#[test]
fn a_von_mises_stress_is_freecads() {
    let stress = [
        -4.52840e2, -1.94075e2, -1.94075e2, 6.11223e1, 6.92759e-5, -2.60754e1,
    ];
    assert!((von_mises(&stress) - 283.2082).abs() < 5e-5);
    // A pull alone is its own size; a shear alone, √3 times it, whichever it is.
    assert_eq!(von_mises(&[-7.0, 0.0, 0.0, 0.0, 0.0, 0.0]), 7.0);
    for part in 3..6 {
        let mut stress = [0.0; 6];
        stress[part] = 5.0;
        assert_eq!(von_mises(&stress), 75.0_f64.sqrt());
    }
    // The same every way is none.
    assert_eq!(von_mises(&[-9.0, -9.0, -9.0, 0.0, 0.0, 0.0]), 0.0);
}

/// Section 7.4's sizes, on one curved element that moves every way, against the same formulas
/// worked apart from this code: whole 3 × 3 matrices, at 60 digits, in Python's decimals. λ is
/// 3 and μ is 2.
#[test]
fn what_rounding_is_worth_is_worked_as_the_design_has_it() {
    let nodes = [
        [0.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [1.0, 3.0, 0.0],
        [1.0, 1.0, 2.0],
        [2.0, 0.0, 0.25],
        [2.5, 1.5, 0.0],
        [0.5, 1.5, -0.125],
        [0.5, 0.5, 1.0],
        [2.5, 0.75, 1.0],
        [1.0, 2.0, 1.0],
    ];
    let moved = [
        [1.0, -2.0, 3.0],
        [2.0, 1.0, -1.0],
        [-3.0, 2.0, 1.0],
        [1.0, 1.0, -2.0],
        [0.0, -1.0, 2.0],
        [3.0, -2.0, 1.0],
        [-1.0, 1.0, 2.0],
        [2.0, 0.0, -3.0],
        [1.0, -3.0, 1.0],
        [-2.0, 1.0, 1.0],
    ]
    .map(|moved: [f64; 3]| moved.map(|by| by / 1024.0));
    let mesh = Mesh::new(nodes.to_vec(), vec![WHOLE]).unwrap();
    let material = Lame {
        lambda: 3.0,
        mu: 2.0,
    };
    let worked = work(&mesh, material, &moved).unwrap();
    let agree = |got: &[[f64; 3]], expected: &[[f64; 3]; 10]| {
        for (got, expected) in got.iter().zip(expected) {
            close(got, expected, 1e-14);
        }
    };
    agree(&worked.internal, &INTERNAL);
    agree(&worked.moving, &MOVING);
    agree(&worked.shaping, &SHAPING);
    // λ below 0 counts by its size in what rounding is worth: here −1, worked apart again.
    let below = Lame {
        lambda: -1.0,
        mu: 2.0,
    };
    agree(&work(&mesh, below, &moved).unwrap().shaping, &SHAPING_BELOW);
    // And the stress at its corners, by the linear field through its four points.
    for (stress, expected) in worked.stress.iter().zip(&CORNERS) {
        close(&stress.mean, expected, 1e-15);
    }
}

/// λ is below 0 at a Poisson's ratio below 0, and a size isn't: at −0.25 and a modulus of 1.5,
/// λ is −1/3 and μ is 1, and the sizes are those of a λ of 1/3.
#[test]
fn a_size_takes_a_negative_lame_number_without_its_sign() {
    let material = Lame::new(1.5, -0.25);
    close(&[material.lambda, material.mu], &[-1.0 / 3.0, 1.0], 1e-15);
    let nodes = straight([
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ]);
    let mesh = Mesh::new(nodes, vec![WHOLE]).unwrap();
    let moved: Vec<_> = mesh.nodes().iter().map(sheared).collect();
    let below = work(&mesh, material, &moved).unwrap();
    let above = Lame {
        lambda: -material.lambda,
        mu: material.mu,
    };
    let above = work(&mesh, above, &moved).unwrap();
    assert_eq!(below.moving, above.moving);
    assert_ne!(below.internal, above.internal);
}

/// A folded element is refused, whichever way: turned inside out, flat, or with one midnode
/// so far out of place that one of its four points turns inside out.
#[test]
fn a_folded_element_is_refused() {
    let nodes = straight([
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ]);
    let folded = |nodes: Vec<[f64; 3]>, elements: &[[u32; 10]]| {
        let moved = vec![[0.0; 3]; nodes.len()];
        let mesh = Mesh::new(nodes, elements.to_vec()).unwrap();
        work(&mesh, simple(), &moved).unwrap_err()
    };
    let turned = [1, 0, 2, 3, 4, 6, 5, 8, 7, 9];
    assert_eq!(
        folded(nodes.clone(), &[WHOLE, turned]),
        Fault::Folded { element: 1 }
    );
    let flat = nodes.iter().map(|[x, y, _]| [*x, *y, 0.0]).collect();
    assert_eq!(folded(flat, &[WHOLE]), Fault::Folded { element: 0 });
    // The first edge's midnode moved d past its middle makes the slope along that edge
    // 10 − 4d ÷ √5 at the point nearest the second corner: 0 at d = 5.59.
    let bent = |by: f64| {
        let mut nodes = nodes.clone();
        nodes[4][0] += by;
        nodes
    };
    assert_eq!(folded(bent(5.6), &[WHOLE]), Fault::Folded { element: 0 });
    worked(&bent(5.58), &[WHOLE], &[[0.0; 3]; 10]);
}

/// What's left free at a node, by what holds it: the axes; two square to one; the one square
/// to two; and none.
#[test]
fn whats_free_is_square_to_whats_held() {
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(free(&[]), [x, y, z]);
    assert_eq!(free(&[x]), [y, z]);
    assert_eq!(free(&[y]), [x, [0.0, 0.0, -1.0]]);
    assert_eq!(free(&[z]), [x, y]);
    assert_eq!(free(&[x, y]), [z]);
    assert_eq!(free(&[x, y, z]), Vec::<[f64; 3]>::new());
    // Square to (1, 1, 0) ÷ √2: z, whose part of it is the least, and that crossed with z.
    let half = SQRT_2 / 2.0;
    let across = free(&[[half, half, 0.0]]);
    assert_eq!(across.len(), 2);
    close(&across[0], &z, 1e-15);
    close(&across[1], &[half, -half, 0.0], 1e-15);
}

const INTERNAL: [[f64; 3]; 10] = [
    [
        0.0032232352846051186,
        0.0028510746787185387,
        0.008777743832921996,
    ],
    [
        -0.0005184743006927446,
        0.004614528193769717,
        -0.002151692204748086,
    ],
    [
        -0.0014672152695909318,
        0.006134637143404237,
        -0.0051672639393618965,
    ],
    [
        0.0025965541551602033,
        0.005361592242852016,
        0.004447035293849319,
    ],
    [
        -0.004481017369277707,
        0.0035062980763265693,
        0.017479111297335512,
    ],
    [
        0.009239493942454437,
        -0.009399490449641218,
        0.005477400341333871,
    ],
    [
        -0.008447849473968467,
        -0.0015588547642763136,
        0.016353348406005393,
    ],
    [
        0.009793024677434687,
        -0.0006792502243157966,
        -0.03718616836907365,
    ],
    [
        0.0010386950895535539,
        -0.012275739710072559,
        -0.01059646210676471,
    ],
    [
        -0.010976446735678151,
        0.0014452048132348081,
        0.0025669474485022483,
    ],
];

const MOVING: [[f64; 3]; 10] = [
    [
        0.038551642032625955,
        0.04431200055292385,
        0.05101690317608846,
    ],
    [
        0.02992635629752113,
        0.01957735529596105,
        0.022491027284889185,
    ],
    [
        0.018392394695466108,
        0.041542181195201776,
        0.03801153540134494,
    ],
    [
        0.021853101083648057,
        0.023528820830691497,
        0.06463489533713172,
    ],
    [
        0.06837317305637237,
        0.08556946528945783,
        0.09420399924849437,
    ],
    [
        0.06491881546859317,
        0.06409095762363322,
        0.08807905000766603,
    ],
    [0.0702318275654678, 0.07344651630466152, 0.11207572369916889],
    [0.07289730320067511, 0.0667342561317102, 0.11474402509997197],
    [
        0.06933804152429589,
        0.057388236501923234,
        0.10382297156393505,
    ],
    [
        0.04749354795570303,
        0.07526293761637001,
        0.09327940278921525,
    ],
];

const SHAPING: [[f64; 3]; 10] = [
    [0.2693999484985161, 0.266014543089961, 0.4043980653939168],
    [
        0.18222539729789905,
        0.16403262010487765,
        0.17344270108559118,
    ],
    [0.1859699700170118, 0.2612133296616342, 0.22183502991670268],
    [0.17515400669400907, 0.19346813053817277, 0.401849674942815],
    [0.4509596356478006, 0.5095745090630035, 0.6504935483813876],
    [0.46122565198945137, 0.4321054618604978, 0.4687532374860105],
    [0.5202356189217408, 0.48553571169968124, 0.7012766703185933],
    [0.5229658236546969, 0.49797873581626206, 0.9106626516717572],
    [0.4278593146067192, 0.4202349994990464, 0.5620192335650563],
    [0.38440203848286614, 0.46946658959616083, 0.5331765568575454],
];

const CORNERS: [Tensor; 4] = [
    [
        -0.03008066800493612,
        -0.01295274514337019,
        -0.059586980071161505,
        -0.0003738101338930234,
        -0.002727845876571185,
        0.00927995876423939,
    ],
    [
        0.0015028401092183942,
        -0.018748091258200376,
        0.0010801614548104515,
        0.010503167637581112,
        -0.008169325747010098,
        -0.009231482647960648,
    ],
    [
        0.03417780487903928,
        0.02379405696081982,
        0.02219790809182904,
        -0.012163070466092956,
        -0.0014070583176276138,
        -0.004290323786504831,
    ],
    [
        -0.0006292815777149107,
        0.007618512308909559,
        0.0008752397877742186,
        -0.015070410500022348,
        0.012610377178420317,
        0.0093458581946477,
    ],
];

/// The same where λ is −1 and μ is 2.
const SHAPING_BELOW: [[f64; 3]; 10] = [
    [
        0.19424400988595109,
        0.21888825436226242,
        0.27635269166478427,
    ],
    [0.1351736000775318, 0.13517350118272037, 0.131843223434653],
    [
        0.17029692136161248,
        0.15509122890935667,
        0.16445306019847847,
    ],
    [0.16439704743427078, 0.18519111624034854, 0.2643189029246033],
    [0.3618946466577489, 0.3927303028141093, 0.447557283313805],
    [0.32565058353764154, 0.3490216377208657, 0.3289756781331699],
    [0.3866935061570547, 0.3834644526675676, 0.4712324773211566],
    [0.4093701071186251, 0.41574358242765264, 0.6255383823721521],
    [0.34399493324187874, 0.3728940771225443, 0.37589221296487446],
    [0.3457303837469784, 0.34790318794566727, 0.4025177291602577],
];
