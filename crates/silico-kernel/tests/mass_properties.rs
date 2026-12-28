//! M4.5: `mass_properties` of real solids, rebuilt on kernel workers
//! (docs/design/m4.1-command-api.md, section 7): each solid's volume, area, and centre of
//! mass, and QM.3's mass (docs/design/quantities-and-materials.md, section 6), every expected
//! value by hand from its dimensions and its material's density.

use super::example;
use super::model::{checked, id, published};

use std::path::Path;

use silico_core::command::measure::mass_properties;
use silico_core::document::{FeatureId, Length, Measure};
use silico_core::pool::KernelPool;
use silico_core::recompute::{Model, Recompute};

const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// A box, a cylinder, and a sphere, apart, each a body.
const THREE: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "bbbbbbbb", "type": "box", "v": 1, "name": "Box", "position": [0, 0, 0], "length": 10, "width": 20, "height": 30},
    {"id": "cccccccc", "type": "cylinder", "v": 1, "name": "Cylinder", "position": [100, 0, 0], "radius": 2.5, "height": 10},
    {"id": "ssssssss", "type": "sphere", "v": 1, "name": "Sphere", "position": [300, 0, 0], "radius": 3}
  ]
}
"#;

fn model_of(text: &str) -> std::sync::Arc<Model> {
    let pool = KernelPool::start_on_demand(Path::new(WORKER), 2).unwrap();
    published(&Recompute::new(pool), checked(text))
}

/// A body's feature, volume, area, and centre of mass.
type Measured = (FeatureId, Measure, Measure, [Length; 3]);

/// `feature`'s, of `volume` and `area` (in millionths) and centre `center` (in nanometres).
fn body(feature: &str, volume: i128, area: i128, center: [i64; 3]) -> Measured {
    (
        id(feature),
        Measure::from_millionths(volume),
        Measure::from_millionths(area),
        center.map(Length::from_nm),
    )
}

/// The feature `feature`'s solid's, or each body's of `model`.
fn measured(model: &Model, feature: Option<&str>) -> Vec<Measured> {
    let feature = feature.map(id);
    let bodies = mass_properties(model, feature.as_ref()).unwrap().bodies;
    bodies
        .into_iter()
        .map(|body| (body.feature, body.volume, body.area, body.center_of_mass))
        .collect()
}

#[test]
fn each_bodys_volume_area_and_centre_are_its_dimensions() {
    let model = model_of(THREE);
    assert_eq!(
        measured(&model, None),
        [
            // 10 × 20 × 30: 6000, 2 × (200 + 300 + 600) = 2200, centred at (5, 10, 15).
            body(
                "bbbbbbbb",
                6_000_000_000,
                2_200_000_000,
                [5_000_000, 10_000_000, 15_000_000]
            ),
            // r 2.5, h 10: 62.5π = 196.349540849, and its side 50π (157.079632679) with its
            // two ends 12.5π (39.269908170): 62.5π again; centred halfway up.
            body(
                "cccccccc",
                196_349_541,
                196_349_541,
                [100_000_000, 0, 5_000_000]
            ),
            // r 3: 36π = 113.097335529 both, centred on its centre.
            body("ssssssss", 113_097_336, 113_097_336, [300_000_000, 0, 0]),
        ]
    );
}

#[test]
fn a_consumed_features_own_solid_and_the_cut_that_consumed_it_are_each_measured() {
    let model = model_of(example::EXAMPLE);
    // The 40 × 20 × 10 block: 8000, 2800, centred at (20, 10, 5).
    assert_eq!(
        measured(&model, Some("k7f2qx3m")),
        [body(
            "k7f2qx3m",
            8_000_000_000,
            2_800_000_000,
            [20_000_000, 10_000_000, 5_000_000]
        )]
    );
    // The pin, r 2.5, from z −1 to 11: 75π = 235.619449019; 60π + 12.5π = 72.5π =
    // 227.765467385; centred at z 5.
    assert_eq!(
        measured(&model, Some("a91cw0de")),
        [body(
            "a91cw0de",
            235_619_449,
            227_765_467,
            [20_000_000, 10_000_000, 5_000_000]
        )]
    );
    // The block less the hole: 8000 − 62.5π = 7803.650459151; 2800 less the two ends'
    // 12.5π, plus the wall's 50π, = 2800 + 37.5π = 2917.809724510; still centred.
    assert_eq!(
        measured(&model, None),
        [body(
            "m3tq8v0z",
            7_803_650_459,
            2_917_809_725,
            [20_000_000, 10_000_000, 5_000_000]
        )]
    );
}

/// Three bodies in a part of EN AW-6082-T6: a cylinder of radius 10 by 20 with a hole of
/// radius 3 through it, cut by one of S355J2; a block of 40 × 20 × 10 of its own S355J2, less
/// a pin of radius 2.5 of the part's; and a cylinder of radius 5 by 10, of S355J2 too.
const WEIGHED: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "materials": [
    {"id": "a6082t05", "name": "EN AW-6082-T6", "density": 2700},
    {"id": "s355j216", "name": "S355J2", "density": 7850}
  ],
  "material": "a6082t05",
  "features": [
    {"id": "aaaaaaaa", "type": "cylinder", "v": 1, "name": "Bush", "position": [100, 0, 0], "radius": 10, "height": 20},
    {"id": "bbbbbbbb", "type": "cylinder", "v": 1, "name": "Bore", "position": [100, 0, -1], "radius": 3, "height": 22, "material": "s355j216"},
    {"id": "cccccccc", "type": "cut", "v": 1, "name": "Bored", "base": "aaaaaaaa", "tool": "bbbbbbbb"},
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10, "material": "s355j216"},
    {"id": "a91cw0de", "type": "cylinder", "v": 1, "name": "Pin", "position": [20, 10, -1], "radius": 2.5, "height": 12},
    {"id": "m3tq8v0z", "type": "cut", "v": 1, "name": "Hole", "base": "k7f2qx3m", "tool": "a91cw0de"},
    {"id": "dddddddd", "type": "cylinder", "v": 1, "name": "Stud", "position": [200, 0, 0], "radius": 5, "height": 10, "material": "s355j216"}
  ]
}
"#;

#[test]
fn a_body_weighs_its_volume_of_what_it_starts_as_whatever_was_cut_from_it() {
    // By hand (docs/design/quantities-and-materials.md, section 9), each volume to the
    // millionth its fingerprint holds, times its density, in millionths of a gram:
    // - the bush, π(10² − 3²) · 20 = 1820π = 5717.698630 mm³ of 2,700: 15,437,786.301, so
    //   15.437786 g (the bore's steel, its tool's, is gone with it);
    // - the block, 8000 − 62.5π = 7803.650459 of 7,850: 61,258,656.103, so 61.258656 g;
    // - the stud, 250π = 785.398163 of 7,850: 6,165,375.580, so 6.165376 g.
    let model = model_of(WEIGHED);
    let grams = |feature: Option<&str>| -> Vec<(FeatureId, String, String)> {
        let feature = feature.map(id);
        let bodies = mass_properties(&model, feature.as_ref()).unwrap().bodies;
        bodies
            .into_iter()
            .map(|body| {
                let (material, from) = body.material.unwrap();
                (
                    body.feature,
                    format!("{material}, {}", from.as_str()),
                    body.mass.unwrap().to_string(),
                )
            })
            .collect()
    };
    let of = |feature: &str, material: &str, mass: &str| {
        (id(feature), material.to_owned(), mass.to_owned())
    };
    assert_eq!(
        grams(None),
        [
            of("cccccccc", "a6082t05, part", "15.437786"),
            of("m3tq8v0z", "s355j216, feature", "61.258656"),
            of("dddddddd", "s355j216, feature", "6.165376"),
        ]
    );
    // The block before it's cut, 8,000 mm³ of 7,850: 62.8 g; the bore's own steel,
    // π · 3² · 22 = 198π = 622.035345 of 7,850: 4,882,977.458, so 4.882977 g.
    assert_eq!(
        grams(Some("k7f2qx3m")),
        [of("k7f2qx3m", "s355j216, feature", "62.8")]
    );
    assert_eq!(
        grams(Some("bbbbbbbb")),
        [of("bbbbbbbb", "s355j216, feature", "4.882977")]
    );
}
