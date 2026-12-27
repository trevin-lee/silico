//! What an answer misses its loads by, in pairs of doubles, and the arithmetic of those; and
//! how stiff each node is by itself. The two elements' values were worked apart from this code,
//! in exact fractions, with √5 to 80 digits.

use super::super::missed::{FAR, NEAR};
use super::super::pairs::Pair;
use super::super::*;
use super::block::{Case, block, nearest, pairs};

/// Numbers that fill a double's 53 bits, of either sign, and no two alike.
fn wholes() -> impl Iterator<Item = i64> {
    let mut last = 1_u64;
    std::iter::repeat_with(move || {
        // Knuth's multiplier for 2⁶⁴ (MMIX).
        last = last
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let size = (last >> 11) as i64;
        if last & 1 == 0 { size } else { -size }
    })
    .take(1000)
}

fn whole(of: Pair) -> i128 {
    of.high as i128 + of.low as i128
}

/// Against whole numbers of 128 bits: a product of two doubles has 106 bits, and a pair holds
/// them all.
#[test]
fn a_product_of_two_doubles_is_exact() {
    for (a, b) in wholes().zip(wholes().skip(1)) {
        let product = Pair::from(a as f64) * b as f64;
        assert_eq!(
            whole(product),
            i128::from(a) * i128::from(b),
            "{a} times {b}"
        );
        assert_eq!(product, Pair::from(a as f64) * Pair::from(b as f64));
        assert_eq!(product.high, a as f64 * b as f64);
    }
}

/// The same of sums, which keep every bit of a number beside one 2⁴⁰ times as large, and give
/// it back once that's taken away.
#[test]
fn a_sum_keeps_what_a_double_would_drop() {
    let far = (1_i64 << 40) as f64;
    for (a, b) in wholes().zip(wholes().skip(1)) {
        let large = a as f64 * far;
        let sum = Pair::from(large) + Pair::from(b as f64);
        assert_eq!(
            whole(sum),
            (i128::from(a) << 40) + i128::from(b),
            "{a}, {b}"
        );
        assert_eq!(sum - Pair::from(large), Pair::from(b as f64));
        assert_eq!(Pair::from(b as f64) - sum, Pair::from(-large));
    }
}

/// Two that nearly undo each other leave what's in both of their low doubles: 1 + 2⁻⁵⁴ less
/// 1 − 2⁻¹⁰⁸ is 2⁻⁵⁴ + 2⁻¹⁰⁸.
#[test]
fn a_difference_of_two_that_are_close_keeps_both_low_doubles() {
    let small = f64::EPSILON / 4.0;
    let of = |high, low| Pair { high, low };
    let left = of(1.0, small) - of(1.0, -small * small);
    assert_eq!(left, of(small, small * small));
}

/// By hand: 2⁵⁴ less 1 is 3 times 6,004,799,503,160,661, so a third is that over 2⁵⁴ and then
/// a third of 2⁻⁵⁴. And 1 comes back of a third by every way that uses both of its doubles, to
/// 30 digits.
#[test]
fn a_quotient_has_a_pairs_digits() {
    let one = Pair::from(1.0);
    let third = one / Pair::from(3.0);
    let far = (1_i64 << 54) as f64;
    let by_hand = Pair {
        high: 6_004_799_503_160_661.0 / far,
        low: 1.0 / 3.0 / far,
    };
    assert_eq!(third, by_hand);
    for back in [
        third * 3.0,
        one / third - Pair::from(2.0),
        third * third * 9.0,
        third / Pair::from(3.0) / third * 3.0,
    ] {
        let off = (back - one).high.abs();
        assert!(off < 1e-30, "{off:e} of 1, by {back:?}");
    }
}

/// 1 ÷ (1 + t) is 1 − t + t² less what's t³ and smaller. With t = 2⁻⁵³, 1 − t is a double by
/// itself, and t² is a third one of the quotient's.
#[test]
fn a_quotient_has_a_third_double_in_it() {
    let small = f64::EPSILON / 2.0;
    let by = Pair {
        high: 1.0,
        low: small,
    };
    let by_hand = Pair {
        high: 1.0 - small,
        low: small * small,
    };
    assert_eq!(Pair::from(1.0) / by, by_hand);
}

/// A root's square is what it's the root of, to 30 digits, whether or not a double holds it; and
/// 0's is 0. What's 2⁻⁵⁴ over 1 has a root 2⁻⁵⁵ over, less 2⁻¹¹¹.
#[test]
fn a_root_has_a_pairs_digits() {
    for of in [2.0, 3.0, 1e-200, 7500.0, 1e200] {
        let of = Pair::from(of);
        let root = of.sqrt();
        let off = (root * root - of).high.abs();
        assert!(off < 1e-30 * of.high, "{off:e} of {of:?}");
    }
    assert_eq!(Pair::from(9.0).sqrt(), Pair::from(3.0));
    assert_eq!(Pair::default().sqrt(), Pair::default());
    let small = f64::EPSILON / 4.0;
    let over = Pair {
        high: 1.0,
        low: small,
    };
    let left = over.sqrt() - Pair::from(1.0);
    assert!((left.high / (small / 2.0) - 1.0).abs() < 1e-15, "{left:?}");
}

/// 5 less 20 times the one is √5, whose square is 5; and an element's four points' shares of
/// it add up to 1.
#[test]
fn the_points_are_where_root_five_puts_them() {
    let root = Pair::from(5.0) - FAR * 20.0;
    let off = (root * root - Pair::from(5.0)).high.abs();
    assert!(off < 1e-30, "{off:e}");
    let off = (NEAR + FAR * 3.0 - Pair::from(1.0)).high.abs();
    assert!(off < 1e-31, "{off:e}");
}

/// Two elements 40 mm across and an eighth thick that share a face, one midnode off its edge,
/// each corner and midnode where a deck can write it to the last digit; the first held whole
/// at two nodes, and at three more by one slanted roller, by two rollers, and along y.
fn thin() -> (Case, Vec<[f64; 3]>) {
    let nodes = vec![
        [0.0, 0.0, 0.0],
        [40.0, 0.5, 0.0625],
        [1.0, 30.0, 0.0],
        [2.0, 1.0, 0.125],
        [20.0, 0.25, 0.03125],
        [20.75, 15.25, 0.0390625],
        [0.5, 15.0, 0.0],
        [1.0, 0.5, 0.0625],
        [21.0, 0.75, 0.09375],
        [1.5, 15.5, 0.0625],
        [41.0, 31.0, 0.1875],
        [40.5, 15.75, 0.125],
        [21.0, 30.5, 0.09375],
        [21.5, 16.0, 0.15625],
    ];
    // All turned as one, which strains nothing, by up to 9 mm; and each a little of its own,
    // at most 2⁻²¹ mm.
    let moved = (0_i32..)
        .zip(&nodes)
        .map(|(node, [x, y, z])| {
            let own = |axis| f64::from((7 * node + 3 * axis + node * node * (axis + 1)) % 17 - 8);
            let little = [own(0), own(1), own(2)].map(|by| by / f64::from(1 << 24));
            [
                -0.25 * z - 0.0625 * y + little[0],
                0.0625 * x - 0.125 * z + little[1],
                0.125 * y + 0.25 * x + little[2],
            ]
        })
        .collect();
    let elements = vec![
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
        [1, 2, 3, 10, 5, 9, 8, 11, 12, 13],
    ];
    let mut case = Case::new(Mesh::new(nodes, elements).unwrap());
    // λ is 4 and μ is 12, exactly.
    case.material = Elastic {
        pascals: 27_000_000,
        poisson: Proportion::from_billionths(125_000_000),
    };
    let (slanted, y) = ([0.6, 0.0, 0.8], [0.0, 1.0, 0.0]);
    case.held = [
        (0, Held::All),
        (1, Held::One(slanted)),
        (2, Held::Two([slanted, y])),
        (6, Held::One(y)),
        (7, Held::All),
    ]
    .into();
    case.forces[5] = [3.0, 0.0, 0.0];
    case.forces[10] = [0.5, -0.25, 2.0];
    case.forces[13] = [0.0, 0.125, -1.0];
    (case, moved)
}

/// The forces that strain it are 10⁻⁸ of those they're differences of, so in doubles half their
/// digits are rounding. In pairs each is right to its last.
#[test]
fn what_a_thin_part_misses_by_is_right_to_the_last_digit() {
    let (case, moved) = thin();
    let deck = case.deck();
    assert_eq!(nearest(&deck.missed(&moved).unwrap()), MISSED);
    let worked = element::work(&deck.mesh, deck.material, &moved).unwrap();
    let mut farthest = 0.0_f64;
    for node in [3, 4, 5, 8, 9, 10, 11, 12, 13] {
        for axis in 0..3 {
            let in_doubles = case.forces[node][axis] - worked.internal[node][axis];
            farthest = farthest.max((in_doubles - MISSED[node][axis]).abs());
        }
    }
    assert!(farthest > 1e-11, "in doubles too: {farthest:e}");
}

/// What nothing moves misses the whole of its loads by, where it's free, to the bit: a pair's, and
/// not the doubles in its deck. A third of a double is in no double.
#[test]
fn what_doesnt_move_misses_all_its_load() {
    let mut case = Case::new(block([2, 1, 1], |[x, y, z]| [2.0 * x, y, z]));
    case.fix([1.0, 0.0, 0.0], 0.0);
    case.load([1.0, 0.0, 0.0], 2.0, [0.3, -0.7, 1.1]);
    let still = vec![[0.0; 3]; case.forces.len()];
    let mut loads = pairs(&case.forces);
    for load in &mut loads {
        *load = load.map(|along| along / Pair::from(3.0));
    }
    assert!(loads.iter().flatten().any(|along| along.low != 0.0));
    let deck = case.write_under(&loads).unwrap().unwrap();
    assert_eq!(deck.missed(&still).unwrap(), loads);
}

/// The second element's own midnode is put past the end of its edge, as none of a mesher's is
/// once its mesh is checked.
#[test]
fn a_folded_element_has_no_miss_and_no_stiffness() {
    let (case, moved) = thin();
    let mut deck = case.deck();
    deck.mesh.nodes[12][0] += 200.0;
    let folded = Fault::Folded { element: 1 };
    assert_eq!(deck.missed(&moved).unwrap_err(), folded);
    assert_eq!(
        element::stiffness(&deck.mesh, deck.material).unwrap_err(),
        folded
    );
    // Flat, the first has no volume at all, to the bit.
    let mut deck = case.deck();
    for node in &mut deck.mesh.nodes {
        node[2] = 0.0;
    }
    let flat = Fault::Folded { element: 0 };
    assert_eq!(deck.missed(&moved).unwrap_err(), flat);
}

/// By hand, on the tetrahedron 10 mm along each axis, with λ and μ both 1. The second corner's
/// shape function is L(2L − 1), L being x ÷ 10, so its gradient is (4L − 1) ÷ 10 along x, whose
/// square's integral is 1 mm: the block is λ + 2μ along x and μ along y and z. The midnode
/// between the second and third has 4 L M, M being y ÷ 10, and its gradient is
/// (4M, 4L, 0) ÷ 10. The integrals of L², of M², and of L M are 100 ÷ 6, the same, and half
/// that, so the block is (λ + μ) times 8/3 along x and y and 4/3 across them, and 16/3 μ along
/// all three.
#[test]
fn a_nodes_own_stiffness_is_what_moving_it_takes() {
    let middle = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|axis| (a[axis] + b[axis]) / 2.0);
    let [o, x, y, z] = [
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
    ];
    let mut nodes = vec![o, x, y, z];
    for (a, b) in [(o, x), (x, y), (y, o), (o, z), (x, z), (y, z)] {
        nodes.push(middle(a, b));
    }
    let mut case = Case::new(Mesh::new(nodes, vec![[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]]).unwrap());
    case.material = Elastic {
        pascals: 2_500_000,
        poisson: Proportion::from_billionths(250_000_000),
    };
    let deck = case.deck();
    let stiffness = element::stiffness(&deck.mesh, deck.material).unwrap();
    let corner = [3.0, 1.0, 1.0, 0.0, 0.0, 0.0];
    let midnode = [32.0, 32.0, 16.0, 8.0, 0.0, 0.0].map(|by| by / 3.0);
    for (node, by_hand) in [(1, corner), (5, midnode)] {
        for (got, by_hand) in stiffness[node].iter().zip(by_hand) {
            assert!(
                (got - by_hand).abs() < 1e-13,
                "{:?} at node {node}",
                stiffness[node]
            );
        }
    }
}

/// And on the thin pair, where a node has both elements' and none of the six parts is another's.
#[test]
fn a_nodes_own_stiffness_is_every_elements_that_has_it() {
    let (case, _) = thin();
    let deck = case.deck();
    let stiffness = element::stiffness(&deck.mesh, deck.material).unwrap();
    assert_eq!(stiffness.len(), STIFFNESS.len());
    for (node, (got, expected)) in stiffness.iter().zip(&STIFFNESS).enumerate() {
        for (got, expected) in got.iter().zip(expected) {
            assert!(
                (got - expected).abs() < 1e-9,
                "{got} and not {expected}, at node {node}"
            );
        }
    }
}

const MISSED: [[f64; 3]; 14] = [
    [0.0, 0.0, 0.0],
    [
        -0.001_480_699_556_506_959_7,
        0.000_226_509_171_950_089_4,
        0.001_110_524_667_380_219_6,
    ],
    [0.003_131_668_233_447_254, 0.0, -0.002_348_751_175_085_44],
    [
        -0.005_256_848_342_083_331,
        -0.002_703_551_635_586_472,
        0.027_812_612_051_487_814,
    ],
    [
        -0.019_382_738_978_673_36,
        -0.027_503_701_100_531_318,
        0.016_766_882_739_946_18,
    ],
    [
        2.989_297_281_792_300_7,
        0.006_554_293_287_341_343,
        -0.029_328_351_071_972_63,
    ],
    [-0.013_148_918_426_401_94, 0.0, 0.016_778_631_774_858_208],
    [0.0, 0.0, 0.0],
    [
        0.027_883_880_118_328_48,
        0.031_475_381_810_401_94,
        -0.017_165_872_003_535_282,
    ],
    [
        0.015_896_126_238_680_46,
        0.029_370_584_976_265_12,
        -0.015_366_148_264_071_282,
    ],
    [
        0.505_201_345_076_103,
        -0.246_448_588_763_222_7,
        1.995_433_258_460_627,
    ],
    [
        -0.003_454_743_273_923_994_7,
        -0.004_127_247_410_032_516,
        0.005_006_306_134_643_835_4,
    ],
    [
        -0.008_498_057_360_744_419,
        -0.002_639_617_421_290_258_2,
        0.006_858_069_102_828_097,
    ],
    [
        0.011_024_653_856_653_476,
        0.116_056_376_419_704_6,
        -0.976_635_106_659_291_4,
    ],
];

/// Along xx, yy, zz, xy, yz, and zx, in newtons a millimetre.
const STIFFNESS: [Tensor; 14] = [
    [
        10_041.068_774_614_398,
        10_041.269_065_307_444,
        23_428.820_527_039_85,
        0.086_305_739_215_743_98,
        55.762_082_357_326_51,
        20.723_419_877_916_836,
    ],
    [
        6_033.462_967_944_735,
        6_033.261_669_511_44,
        14_076.927_900_330_114,
        -0.139_257_633_575_009_9,
        29.853_214_550_026_497,
        -38.113_844_121_731_454,
    ],
    [
        6_251.853_753_912_018,
        6_252.213_668_832_423_5,
        14_587.246_890_087_776,
        -0.035_411_345_110_213_23,
        -32.304_414_838_538_56,
        9.890_729_611_248_046,
    ],
    [
        18_347.031_450_594_87,
        18_346.938_263_004_802,
        42_808.890_053_452_18,
        0.149_128_124_388_154_12,
        -34.490_950_618_792_965,
        -65.291_919_330_921_08,
    ],
    [
        28_342.708_732_241_066,
        28_342.929_243_832_186,
        66_131.424_978_567_93,
        -0.042_887_510_641_929_08,
        141.451_949_913_485_55,
        -9.653_577_693_500_342,
    ],
    [
        49_242.265_478_776_59,
        49_242.523_457_152_645,
        114_894.905_198_996_48,
        -0.036_679_942_645_513_44,
        -10.332_752_697_511_628,
        -112.754_571_373_773_27,
    ],
    [
        28_124.192_335_492_655,
        28_124.804_484_606_797,
        65_622.256_022_159_77,
        0.076_390_232_960_115_02,
        69.011_242_634_329_14,
        46.093_400_075_544_99,
    ],
    [
        29_307.103_791_546_99,
        29_307.440_410_003_82,
        68_381.571_221_398_89,
        0.380_978_302_646_058_2,
        66.493_842_612_403_04,
        -12.323_208_202_338_97,
    ],
    [
        46_976.109_611_314_62,
        46_976.380_297_057_585,
        109_607.439_692_069_31,
        -0.006_004_927_530_612_067,
        -29.415_300_626_919_784,
        -108.055_297_027_325_4,
    ],
    [
        47_901.725_697_212_02,
        47_901.891_244_692_92,
        111_766.975_435_809_4,
        -0.030_509_798_635_468_093,
        -6.151_396_031_239_977,
        -122.891_249_919_506_21,
    ],
    [
        5_361.565_925_432_927_5,
        5_361.672_779_949_811,
        12_510.139_202_123_273,
        0.046_012_303_967_775_15,
        29.759_185_433_685_815,
        11.054_344_956_794_782,
    ],
    [
        15_324.792_185_264_869,
        15_324.450_747_512_028,
        35_755.394_889_180_05,
        -0.145_870_766_268_955_45,
        78.708_376_545_806_46,
        -35.230_638_104_029_005,
    ],
    [
        15_438.520_702_812_271,
        15_439.490_668_186_789,
        36_022.083_357_684_554,
        -0.016_759_356_774_455_77,
        -3.103_356_849_021_638_6,
        27.620_148_985_004_274,
    ],
    [
        47_067.364_775_463_844,
        47_067.337_019_697_73,
        109_822.311_045_754_38,
        0.258_332_435_553_792_65,
        -3.921_501_359_543_005_3,
        -103.534_206_038_621_5,
    ],
];
