//! The sizes a mesher is asked for, by hand (docs/design/simulation.md, sections 1.5 and 5.1).

use super::super::*;
use crate::document::{Fingerprint, Length, Measure};

/// A body of this volume and area, in millionths of a mm³ and of a mm².
fn body(volume: i128, area: i128) -> Fingerprint {
    Fingerprint {
        volume: Measure::from_millionths(volume),
        area: Measure::from_millionths(area),
        center: None,
        bbox: None,
        faces: 6,
        edges: 12,
        vertices: 8,
    }
}

/// The automatic size of one, in nanometres.
fn automatic(volume: i128, area: i128) -> Option<i64> {
    automatic_size(&body(volume, area)).map(Length::nm)
}

const WHOLE: i128 = 1_000_000;

/// A 10 mm cube has 1,000 mm³ and 600 mm²: 10 ÷ 10 is over √600 ÷ 50 = 0.49.
#[test]
fn a_cubes_size_is_by_its_volume() {
    assert_eq!(automatic(1_000 * WHOLE, 600 * WHOLE), Some(1_000_000));
}

/// A plate 200 by 200 by 1 has 40,000 mm³ and 80,800 mm²: ∛40,000 ÷ 10 = 3.42 is under
/// √80,800 ÷ 50 = 284.2534080… ÷ 50 = 5.6850681….
#[test]
fn a_thin_plates_size_is_by_its_area() {
    assert_eq!(automatic(40_000 * WHOLE, 80_800 * WHOLE), Some(5_685_068));
}

/// The bracket's, 20,739.435948 mm³ and 9,930.398194 mm² (docs/walkthrough/m4.md): 27.4746591…
/// ÷ 10, to the nanometre, as section 1.5 has it.
#[test]
fn the_brackets_size_is_the_designs() {
    let size = automatic(20_739_435_948, 9_930_398_194);
    assert_eq!(size, Some(2_747_466));
}

/// Of 1,000 k³ mm³ and 2,500 k² mm² both come to k mm: to 2 here. Then each in turn is made
/// the larger, by 20.1³ = 8,120.601 and 100.5² = 10,100.25.
#[test]
fn either_side_of_the_larger_of() {
    let (volume, area) = (8_000 * WHOLE, 10_000 * WHOLE);
    assert_eq!(automatic(volume, area), Some(2_000_000));
    assert_eq!(automatic(8_120_601_000, area), Some(2_010_000));
    assert_eq!(automatic(volume, 10_100_250_000), Some(2_010_000));
}

/// A body of nothing has none, nor one of less than nothing, nor one whose size is past what a
/// length holds.
#[test]
fn a_body_past_measuring_has_no_automatic_size() {
    assert_eq!(automatic(0, 0), None);
    // ∛10⁻⁶ ÷ 10 = 0.001 mm, and √10⁻⁶ ÷ 50 = 0.00002: as little as a measure says.
    assert_eq!(automatic(1, 0), Some(1_000));
    assert_eq!(automatic(0, 1), Some(20));
    assert_eq!(automatic(0, i128::MAX), None);
    assert_eq!(automatic(i128::MIN, i128::MIN), None);
    assert_eq!(automatic(i128::MIN, 0), None);
}

/// The bracket's, as section 11's example has them: the least is a fifth, 0.5494932.
#[test]
fn the_other_sizes_follow_from_the_greatest() {
    let sizes = Sizes::new(Length::from_nm(2_747_466));
    assert_eq!(
        sizes,
        Sizes {
            size: Length::from_nm(2_747_466),
            least: Length::from_nm(549_493),
            per_turn: 12,
            growth: 0.3,
        }
    );
}

/// To the nearest nanometre, and never none, since a mesher takes a least of 0 for no least.
#[test]
fn the_least_size_is_a_fifth_to_the_nanometre() {
    let least = |nm| Sizes::new(Length::from_nm(nm)).least.nm();
    for (size, fifth) in [
        (5, 1),
        (6, 1),
        (7, 1),
        (8, 2),
        (9, 2),
        (10, 2),
        (3_000_000, 600_000),
        (4, 1),
        (2, 1),
        (1, 1),
        // 9,223,372,036,854,775,807, which has 2 over.
        (i64::MAX, 1_844_674_407_370_955_161),
    ] {
        assert_eq!(least(size), fifth, "{size}");
    }
}
