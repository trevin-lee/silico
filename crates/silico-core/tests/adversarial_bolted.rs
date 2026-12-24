//! A bolted joint's arithmetic (`silico_core::bolted`), attacked (break-it): every number of
//! it out of its range, or not one, refused by name; joints its formulas can't read, each at
//! the last one they can; and joints made of the ends of every range at once, which come to
//! numbers or to what they need, and never to NaN, an infinity, or less than nothing.

use proptest::prelude::*;
use silico_core::bolted::{
    Check, End, Joint, Known, Load, Part, Plate, Preload, Roughness, Screw, Strength, Temperatures,
    Thread, Tightening, Turned, Unfit, Washer, shown, strength,
};
use silico_core::document::Length;

fn len(mm: f64) -> Length {
    Length::rounded(mm).unwrap()
}

/// An M10 through a plate and into a nut, with a washer under its head, turned at the nut.
fn joint() -> Joint {
    Joint {
        screw: Screw {
            thread: Thread {
                diameter: len(10.0),
                pitch: len(1.5),
            },
            shank: len(3.0),
            bearing_diameter: len(15.33),
            proof_strength: Some(830.0),
            yield_strength: Some(940.0),
            tensile_strength: Some(1040.0),
            shear_strength: Some(624.0),
            elastic_modulus: Some(210_000.0),
            thermal_expansion: Some(11.5),
        },
        head_seat: len(11.0),
        head_washer: Some(Washer {
            inner_diameter: len(10.5),
            outer_diameter: len(20.0),
            thickness: len(2.0),
            elastic_modulus: Some(210_000.0),
            thermal_expansion: Some(11.5),
        }),
        plates: vec![Plate {
            thickness: len(12.0),
            hole: len(11.0),
            elastic_modulus: Some(70_000.0),
            thermal_expansion: Some(23.4),
            yield_strength: Some(250.0),
        }],
        end: End::Nut {
            seat: len(11.0),
            washer: None,
            bearing_diameter: len(14.6),
            proof_load: Some(60_300.0),
            elastic_modulus: Some(210_000.0),
        },
        preload: Some(Preload {
            width: len(40.0),
            tightening: Tightening::Torque {
                torque: 55_000.0,
                turned: Turned::Nut,
                thread_friction: 0.12,
                head_friction: 0.12,
            },
            scatter: 0.25,
            face_friction: 0.2,
            roughness: Roughness::Under10,
        }),
        loads: vec![Load {
            axial: 8000.0,
            shear: 2000.0,
            entry: 0.5,
        }],
        temperatures: Some(Temperatures {
            assembly: 20.0,
            least: -20.0,
            most: 80.0,
        }),
    }
}

fn tapped() -> End {
    End::Tapped {
        engaged: len(13.4),
        elastic_modulus: Some(70_000.0),
        shear_strength: Some(180.0),
    }
}

/// A plain number of a joint: its name, how to reach it, and the least and the most it may
/// be.
type Number = (&'static str, fn(&mut Joint) -> &mut f64, f64, f64);

fn preload(joint: &mut Joint) -> &mut Preload {
    joint.preload.as_mut().unwrap()
}

/// The joint tapped and pulled: every number that isn't in [`joint`].
fn pulled() -> Joint {
    let mut joint = joint();
    joint.end = tapped();
    preload(&mut joint).tightening = Tightening::Force {
        force: 30_000.0,
        thread_friction: Some(0.12),
    };
    joint
}

fn torque(joint: &mut Joint) -> [&mut f64; 3] {
    match &mut preload(joint).tightening {
        Tightening::Torque {
            torque,
            thread_friction,
            head_friction,
            ..
        } => [torque, thread_friction, head_friction],
        Tightening::Force { .. } => unreachable!(),
    }
}

fn force(joint: &mut Joint) -> [&mut f64; 2] {
    match &mut preload(joint).tightening {
        Tightening::Force {
            force,
            thread_friction,
        } => [force, thread_friction.as_mut().unwrap()],
        Tightening::Torque { .. } => unreachable!(),
    }
}

/// The end's modulus, and the nut's proof load or the plate's shear strength.
fn end_numbers(joint: &mut Joint) -> [&mut f64; 2] {
    let (modulus, other) = match &mut joint.end {
        End::Nut {
            proof_load,
            elastic_modulus,
            ..
        } => (elastic_modulus, proof_load),
        End::Tapped {
            elastic_modulus,
            shear_strength,
            ..
        } => (elastic_modulus, shear_strength),
    };
    [modulus, other].map(|number| number.as_mut().unwrap())
}

/// Each number at its least and its most is taken, and the next one past either is refused
/// by its name, as nothing like a number is.
fn hold_their_ranges(base: fn() -> Joint, numbers: &[Number]) {
    assert!(strength(&base()).is_ok());
    for &(name, reach, least, most) in numbers {
        let with = |value: f64| {
            let mut joint = base();
            *reach(&mut joint) = value;
            strength(&joint)
        };
        for value in [least, most] {
            assert!(with(value).is_ok(), "{name} at {value}");
        }
        let past = [least.next_down(), most.next_up()];
        for value in past
            .into_iter()
            .chain([-1.0, f64::INFINITY, f64::NEG_INFINITY])
        {
            let refused = Err(Unfit::Range { what: name, value });
            assert_eq!(with(value), refused, "{name}");
        }
        let nan = with(f64::NAN);
        let named =
            matches!(nan, Err(Unfit::Range { what, value }) if what == name && value.is_nan());
        assert!(named, "{name}: {nan:?}");
    }
}

#[test]
fn a_number_out_of_its_range_is_refused_by_its_name() {
    const FRICTION: f64 = f64::MIN_POSITIVE;
    hold_their_ranges(
        joint,
        &[
            (
                "proof_strength",
                |j| j.screw.proof_strength.as_mut().unwrap(),
                1e-6,
                1e6,
            ),
            (
                "yield_strength",
                |j| j.screw.yield_strength.as_mut().unwrap(),
                1e-6,
                1e6,
            ),
            (
                "tensile_strength",
                |j| j.screw.tensile_strength.as_mut().unwrap(),
                1e-6,
                1e6,
            ),
            (
                "shear_strength",
                |j| j.screw.shear_strength.as_mut().unwrap(),
                1e-6,
                1e6,
            ),
            (
                "elastic_modulus",
                |j| j.screw.elastic_modulus.as_mut().unwrap(),
                1e-6,
                1e7,
            ),
            (
                "elastic_modulus",
                |j| j.plates[0].elastic_modulus.as_mut().unwrap(),
                1e-6,
                1e7,
            ),
            (
                "yield_strength",
                |j| j.plates[0].yield_strength.as_mut().unwrap(),
                1e-6,
                1e6,
            ),
            (
                "elastic_modulus",
                |j| {
                    j.head_washer
                        .as_mut()
                        .unwrap()
                        .elastic_modulus
                        .as_mut()
                        .unwrap()
                },
                1e-6,
                1e7,
            ),
            (
                "elastic_modulus",
                |j| end_numbers(j).into_iter().next().unwrap(),
                1e-6,
                1e7,
            ),
            (
                "proof_load",
                |j| end_numbers(j).into_iter().nth(1).unwrap(),
                1e-6,
                1e13,
            ),
            (
                "torque",
                |j| torque(j).into_iter().next().unwrap(),
                1e-6,
                1e13,
            ),
            (
                "thread_friction",
                |j| torque(j).into_iter().nth(1).unwrap(),
                FRICTION,
                1.0,
            ),
            (
                "head_friction",
                |j| torque(j).into_iter().nth(2).unwrap(),
                FRICTION,
                1.0,
            ),
            (
                "face_friction",
                |j| &mut preload(j).face_friction,
                FRICTION,
                1.0,
            ),
            (
                "scatter",
                |j| &mut preload(j).scatter,
                0.0,
                1.0_f64.next_down(),
            ),
            ("axial", |j| &mut j.loads[0].axial, 1e-6, 1e9),
            ("shear", |j| &mut j.loads[0].shear, 1e-6, 1e9),
            ("entry", |j| &mut j.loads[0].entry, 0.0, 1.0),
        ],
    );
    hold_their_ranges(
        pulled,
        &[
            (
                "force",
                |j| force(j).into_iter().next().unwrap(),
                1e-6,
                1e13,
            ),
            (
                "thread_friction",
                |j| force(j).into_iter().nth(1).unwrap(),
                FRICTION,
                1.0,
            ),
            (
                "elastic_modulus",
                |j| end_numbers(j).into_iter().next().unwrap(),
                1e-6,
                1e7,
            ),
            (
                "shear_strength",
                |j| end_numbers(j).into_iter().nth(1).unwrap(),
                1e-6,
                1e6,
            ),
        ],
    );
    // A load may be nothing, along the screw and across it.
    let mut idle = joint();
    idle.loads[0].axial = 0.0;
    idle.loads[0].shear = 0.0;
    assert!(strength(&idle).is_ok());
}

/// An expansion may be either side of 0, and a temperature is no colder than there is.
#[test]
fn expansions_and_temperatures_have_ranges_of_their_own() {
    let expands = |value: f64| {
        let mut joint = joint();
        joint.plates[0].thermal_expansion = Some(value);
        strength(&joint)
    };
    for value in [-1000.0, 0.0, 1000.0] {
        assert!(expands(value).is_ok());
    }
    for value in [-1000.1, 1000.1, f64::INFINITY] {
        let what = "thermal_expansion";
        assert_eq!(expands(value), Err(Unfit::Range { what, value }));
    }
    let at = |assembly: f64, least: f64, most: f64| {
        let mut joint = joint();
        joint.temperatures = Some(Temperatures {
            assembly,
            least,
            most,
        });
        strength(&joint)
    };
    assert!(at(-273.15, -273.15, -273.15).is_ok());
    // It's never at the temperature it's put together at, and that's no fault.
    assert!(at(20.0, 60.0, 80.0).is_ok());
    let refused = |what, value| Err(Unfit::Range { what, value });
    assert_eq!(at(-273.2, 0.0, 0.0), refused("assembly", -273.2));
    assert_eq!(at(0.0, -300.0, 0.0), refused("least", -300.0));
    // The most under the least.
    assert_eq!(at(0.0, 20.0, 19.9), refused("most", 19.9));
    assert_eq!(at(0.0, 20.0, 1e5), refused("most", 1e5));
}

#[test]
fn a_length_of_nothing_or_less_is_refused_by_its_name() {
    type Reach = fn(&mut Joint) -> &mut Length;
    let lengths: [(&str, Reach); 10] = [
        ("diameter", |j| &mut j.screw.thread.diameter),
        ("pitch", |j| &mut j.screw.thread.pitch),
        ("bearing_diameter", |j| &mut j.screw.bearing_diameter),
        ("seat", |j| &mut j.head_seat),
        ("inner_diameter", |j| {
            &mut j.head_washer.as_mut().unwrap().inner_diameter
        }),
        ("outer_diameter", |j| {
            &mut j.head_washer.as_mut().unwrap().outer_diameter
        }),
        ("thickness", |j| {
            &mut j.head_washer.as_mut().unwrap().thickness
        }),
        ("thickness", |j| &mut j.plates[0].thickness),
        ("hole", |j| &mut j.plates[0].hole),
        ("width", |j| &mut preload(j).width),
    ];
    for (name, reach) in lengths {
        for nm in [0, -1, i64::MIN, 1_000_000_000_001, i64::MAX] {
            let mut joint = joint();
            *reach(&mut joint) = Length::from_nm(nm);
            let refused = strength(&joint).unwrap_err();
            let named = matches!(refused, Unfit::Range { what, .. } if what == name);
            assert!(named, "{name} at {nm}: {refused:?}");
        }
    }
    // A kilometre is as long as a length gets.
    let mut far = joint();
    preload(&mut far).width = Length::from_nm(1_000_000_000_000);
    assert!(strength(&far).is_ok());
    // The shank and the thread in a plate may be nothing, and not less.
    let mut plain = joint();
    plain.screw.shank = Length::from_nm(-1);
    let refused = strength(&plain).unwrap_err();
    assert!(matches!(refused, Unfit::Range { what: "shank", .. }));
    let mut loose = joint();
    loose.preload = None;
    loose.end = End::Tapped {
        engaged: Length::from_nm(-1),
        elastic_modulus: None,
        shear_strength: None,
    };
    let refused = strength(&loose).unwrap_err();
    assert!(matches!(
        refused,
        Unfit::Range {
            what: "engaged",
            ..
        }
    ));
}

#[test]
fn a_joint_the_formulas_cannot_read_is_refused_and_the_last_one_they_can_is_not() {
    let nm = |length: Length, more: i64| Length::from_nm(length.nm() + more);
    // A pitch that leaves the screw no root: 10 / 1.226869 is 8.150829….
    let mut coarse = joint();
    coarse.screw.thread.pitch = len(8.150829);
    assert!(strength(&coarse).is_ok());
    coarse.screw.thread.pitch = len(8.15083);
    let refused = strength(&coarse).unwrap_err();
    assert!(matches!(refused, Unfit::Range { what: "pitch", .. }));

    // A shank as long as the grip, 2 + 12, and a nanometre more.
    let mut long = joint();
    long.screw.shank = len(14.0);
    assert!(strength(&long).is_ok());
    long.screw.shank = nm(long.screw.shank, 1);
    assert_eq!(strength(&long), Err(Unfit::Shank));

    // A head no wider than its washer's hole, or than the plate's; a washer than the
    // plate's; and the nut's side.
    let head = Err(Unfit::Seat(Part::Screw));
    let mut small = joint();
    small.screw.bearing_diameter = len(11.0);
    assert_eq!(strength(&small), head);
    small.screw.bearing_diameter = nm(len(11.0), 1);
    assert!(strength(&small).is_ok());
    small.head_washer.as_mut().unwrap().inner_diameter = len(12.0);
    assert_eq!(strength(&small), head);
    let mut thin = joint();
    thin.head_washer.as_mut().unwrap().outer_diameter = len(11.0);
    assert_eq!(strength(&thin), head);
    let mut nut = joint();
    let End::Nut { seat, .. } = &mut nut.end else {
        unreachable!()
    };
    *seat = len(14.6);
    assert_eq!(strength(&nut), Err(Unfit::Seat(Part::Nut)));

    let mut bare = joint();
    bare.plates.clear();
    assert_eq!(strength(&bare), Err(Unfit::NoPlate));
    let mut plate = joint();
    plate.end = tapped();
    assert_eq!(strength(&plate), Err(Unfit::NoNut));
    // With no preload there's nothing to turn.
    plate.preload = None;
    assert!(strength(&plate).is_ok());
}

/// Everything a strength says, each a number that is one or what it needs.
fn sound(strength: &Strength) -> Result<(), TestCaseError> {
    let number = |value: f64| value.is_finite() && value >= 0.0 && shown(value).is_finite();
    let known = |known: &Known| match known {
        Ok(value) => number(*value),
        Err(needs) => !needs.is_empty(),
    };
    if let Some(clamp) = &strength.clamp {
        for value in [
            &clamp.screw_give,
            &clamp.plates_give,
            &clamp.share,
            &clamp.left,
        ]
        .into_iter()
        .chain(&clamp.screw_most)
        {
            prop_assert!(known(value), "{clamp:?}");
        }
        for value in [clamp.nominal, clamp.least, clamp.most, clamp.settling] {
            prop_assert!(number(value), "{clamp:?}");
        }
        if let Ok(share) = clamp.share {
            prop_assert!(share <= 1.0, "{share}");
        }
        if let Some(Ok(heat)) = &clamp.heat {
            prop_assert!(heat.least.is_finite() && heat.most.is_finite(), "{heat:?}");
        }
        prop_assert!(clamp.least <= clamp.nominal && clamp.nominal <= clamp.most);
    }
    let ratios: Vec<Option<f64>> = strength.checks.iter().map(Check::ratio).collect();
    for (check, ratio) in strength.checks.iter().zip(&ratios) {
        prop_assert!(known(&check.value) && known(&check.limit), "{check:?}");
        prop_assert!(ratio.is_none_or(number), "{check:?}");
    }
    // The nearest its limit first, and those with none last.
    let places: Vec<f64> = ratios
        .iter()
        .map(|ratio| ratio.map_or(f64::INFINITY, shown))
        .collect();
    prop_assert!(places.is_sorted(), "{places:?}");
    Ok(())
}

/// Lengths at the ends of their range and about a screw's size.
fn length() -> impl Strategy<Value = Length> {
    prop_oneof![
        Just(1),
        Just(2),
        Just(1_000_000_000_000),
        1_000_000i64..40_000_000,
        1i64..=1_000_000_000_000,
    ]
    .prop_map(Length::from_nm)
}

/// A number from `least` to `most`, its ends among them, or left out.
fn maybe(least: f64, most: f64) -> impl Strategy<Value = Option<f64>> {
    prop_oneof![
        1 => Just(None),
        3 => Just(Some(least)),
        3 => Just(Some(most)),
        6 => (least..most).prop_map(Some),
    ]
}

fn number(least: f64, most: f64) -> impl Strategy<Value = f64> {
    prop_oneof![Just(least), Just(most), least..most]
}

fn washer() -> impl Strategy<Value = Option<Washer>> {
    let washer = (
        length(),
        length(),
        length(),
        maybe(1e-6, 1e7),
        maybe(-1000.0, 1000.0),
    );
    prop::option::of(
        washer.prop_map(
            |(a, b, thickness, elastic_modulus, thermal_expansion)| Washer {
                inner_diameter: a.min(b),
                outer_diameter: a.max(b),
                thickness,
                elastic_modulus,
                thermal_expansion,
            },
        ),
    )
}

prop_compose! {
    fn screw()(
        diameter in length(),
        pitch in 1i64..81,
        shank in prop_oneof![Just(0), 0i64..20_000_000],
        bearing_diameter in length(),
        strengths in (maybe(1e-6, 1e6), maybe(1e-6, 1e6), maybe(1e-6, 1e6), maybe(1e-6, 1e6)),
        elastic_modulus in maybe(1e-6, 1e7),
        thermal_expansion in maybe(-1000.0, 1000.0),
    ) -> Screw {
        Screw {
            thread: Thread {
                diameter,
                pitch: Length::from_nm((diameter.nm() / 100 * pitch).max(1)),
            },
            shank: Length::from_nm(shank),
            bearing_diameter,
            proof_strength: strengths.0,
            yield_strength: strengths.1,
            tensile_strength: strengths.2,
            shear_strength: strengths.3,
            elastic_modulus,
            thermal_expansion,
        }
    }
}

prop_compose! {
    fn plate()(
        thickness in length(),
        hole in length(),
        elastic_modulus in maybe(1e-6, 1e7),
        thermal_expansion in maybe(-1000.0, 1000.0),
        yield_strength in maybe(1e-6, 1e6),
    ) -> Plate {
        Plate { thickness, hole, elastic_modulus, thermal_expansion, yield_strength }
    }
}

fn end() -> impl Strategy<Value = End> {
    let nut = (
        length(),
        washer(),
        length(),
        maybe(1e-6, 1e13),
        maybe(1e-6, 1e7),
    );
    let tapped = (length(), maybe(1e-6, 1e7), maybe(1e-6, 1e6));
    prop_oneof![
        nut.prop_map(
            |(seat, washer, bearing_diameter, proof_load, elastic_modulus)| {
                End::Nut {
                    seat,
                    washer,
                    bearing_diameter,
                    proof_load,
                    elastic_modulus,
                }
            }
        ),
        tapped.prop_map(|(engaged, elastic_modulus, shear_strength)| End::Tapped {
            engaged,
            elastic_modulus,
            shear_strength,
        }),
    ]
}

prop_compose! {
    fn preloaded()(
        width in length(),
        force in number(1e-6, 1e13),
        frictions in (number(1e-9, 1.0), number(1e-9, 1.0), number(1e-9, 1.0)),
        way in 0..3,
        scatter in number(0.0, 0.999_999_999),
    ) -> Preload {
        let (thread_friction, head_friction, face_friction) = frictions;
        let tightening = match way {
            0 => Tightening::Torque {
                torque: force,
                turned: Turned::Head,
                thread_friction,
                head_friction,
            },
            1 => Tightening::Force { force, thread_friction: Some(thread_friction) },
            _ => Tightening::Force { force, thread_friction: None },
        };
        let roughness = Roughness::From40To160;
        Preload { width, tightening, scatter, face_friction, roughness }
    }
}

prop_compose! {
    fn load()(
        axial in prop_oneof![Just(0.0), number(1e-6, 1e9)],
        shear in prop_oneof![Just(0.0), number(1e-6, 1e9)],
        entry in number(0.0, 1.0),
    ) -> Load {
        Load { axial, shear, entry }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// Whatever the numbers, in their ranges, a joint comes to an answer that is one. Its
    /// seats are cut to fit, so most aren't refused for them.
    #[test]
    fn the_ends_of_every_range_come_to_numbers(
        screw in screw(),
        washer in washer(),
        plates in prop::collection::vec(plate(), 1..4),
        mut end in end(),
        preload in prop::option::of(preloaded()),
        loads in prop::collection::vec(load(), 0..3),
        at in prop::option::of((number(-273.15, 1e4), number(-273.15, 1e4), number(0.0, 1.0))),
    ) {
        let nm = |length: Length| length.nm();
        let under = |bearing: Length, washer: &mut Option<Washer>| {
            if let Some(washer) = washer {
                washer.inner_diameter = Length::from_nm(nm(washer.inner_diameter).min(nm(bearing) - 1));
            }
            let over = washer.as_ref().map_or(bearing, |washer| washer.outer_diameter.min(bearing));
            Length::from_nm(nm(over) - 1)
        };
        let mut washer = washer;
        let head_seat = under(screw.bearing_diameter, &mut washer);
        if let End::Nut { seat, washer, bearing_diameter, .. } = &mut end {
            *seat = under(*bearing_diameter, washer);
        }
        let joint = Joint {
            screw,
            head_seat,
            head_washer: washer,
            plates,
            end,
            preload,
            loads,
            temperatures: at.map(|(assembly, least, up)| Temperatures {
                assembly,
                least,
                most: least + up * (1e4 - least),
            }),
        };
        match strength(&joint) {
            Ok(strength) => sound(&strength)?,
            // Two nanometres is as narrow as a head with a hole under it gets.
            Err(Unfit::Shank | Unfit::Seat(_)) => {}
            Err(Unfit::Range { what, .. }) => {
                prop_assert!(["seat", "inner_diameter", "pitch"].contains(&what), "{what}");
            }
            Err(unfit) => prop_assert!(false, "{unfit:?}"),
        }
    }
}
