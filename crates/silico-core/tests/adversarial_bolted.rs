//! A bolted joint's arithmetic (`silico_core::bolted`), attacked (break-it): every number of
//! it out of its range, or not one, refused by name; joints its formulas can't read, each at
//! the last one they can; and joints made of the ends of every range at once, which come to
//! numbers or to what they need, and never to NaN, an infinity, or less than nothing.

use proptest::prelude::*;
use silico_core::bolted::{
    Bends, Check, End, Joint, Known, Load, Part, Plate, Preload, Recess, Roughness, Screw,
    Strength, Temperatures, Thread, Tightening, Turned, Unfit, Washer, Whose, shown, strength,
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
        head_sunk: Vec::new(),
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
            sunk: Vec::new(),
            washer: None,
            bearing_diameter: len(14.6),
            proof_load: Some(60_300.0),
            elastic_modulus: Some(210_000.0),
        },
        preload: Some(Preload {
            width: len(40.0),
            edge: len(20.0),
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
            moment: 0.0,
            on: vec![0],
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
        wall: len(20.0),
        elastic_modulus: Some(70_000.0),
        shear_strength: Some(180.0),
    }
}

/// [`joint`] with two of what it has one of: a washer under its nut too, a second plate, and
/// a second load.
fn doubled() -> Joint {
    let mut joint = joint();
    joint.plates.push(joint.plates[0].clone());
    joint.loads[0].on = vec![0, 1];
    joint.loads.push(joint.loads[0].clone());
    let under = joint.head_washer.clone();
    let End::Nut { washer, .. } = &mut joint.end else {
        unreachable!()
    };
    *washer = under;
    joint
}

/// A plain number of a joint: whose it is, its name, how to set it, and the least and the
/// most it may be.
type Number = (Whose, &'static str, fn(&mut Joint, f64), f64, f64);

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

fn head_washer(joint: &mut Joint) -> &mut Washer {
    joint.head_washer.as_mut().unwrap()
}

fn nut_washer(joint: &mut Joint) -> &mut Washer {
    match &mut joint.end {
        End::Nut { washer, .. } => washer.as_mut().unwrap(),
        End::Tapped { .. } => unreachable!(),
    }
}

fn turned(joint: &mut Joint) -> [&mut f64; 3] {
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

fn pull(joint: &mut Joint) -> (&mut f64, &mut Option<f64>) {
    match &mut preload(joint).tightening {
        Tightening::Force {
            force,
            thread_friction,
        } => (force, thread_friction),
        Tightening::Torque { .. } => unreachable!(),
    }
}

/// The end's modulus, and the nut's proof load or the plate's shear strength.
fn end_numbers(joint: &mut Joint) -> [&mut Option<f64>; 2] {
    match &mut joint.end {
        End::Nut {
            proof_load,
            elastic_modulus,
            ..
        } => [elastic_modulus, proof_load],
        End::Tapped {
            elastic_modulus,
            shear_strength,
            ..
        } => [elastic_modulus, shear_strength],
    }
}

fn temperatures(joint: &mut Joint) -> &mut Temperatures {
    joint.temperatures.as_mut().unwrap()
}

/// Each number at its least and its most is taken, and the next one past either is refused
/// by whose it is and its name, as nothing like a number is.
fn hold_their_ranges(base: fn() -> Joint, numbers: &[Number]) {
    assert!(strength(&base()).is_ok());
    for &(whose, name, set, least, most) in numbers {
        let with = |value: f64| {
            let mut joint = base();
            set(&mut joint, value);
            strength(&joint)
        };
        for value in [least, most] {
            let taken = with(value);
            assert!(taken.is_ok(), "{whose:?} {name} at {value}: {taken:?}");
        }
        let past = [least.next_down(), most.next_up()];
        for value in past.into_iter().chain([f64::INFINITY, f64::NEG_INFINITY]) {
            let what = name;
            let refused = Err(Unfit::Range { whose, what, value });
            assert_eq!(with(value), refused, "{name}");
        }
        let nan = with(f64::NAN);
        let named = matches!(
            nan,
            Err(Unfit::Range { whose: of, what, value })
                if of == whose && what == name && value.is_nan()
        );
        assert!(named, "{whose:?} {name}: {nan:?}");
    }
}

const SCREW: Whose = Whose::Part(Part::Screw);
const HEAD_WASHER: Whose = Whose::Part(Part::HeadWasher);
const FIRST: Whose = Whose::Part(Part::Plate(0));
const SECOND: Whose = Whose::Part(Part::Plate(1));
const NUT_WASHER: Whose = Whose::Part(Part::NutWasher);
const NUT: Whose = Whose::Part(Part::Nut);
const TAPPED: Whose = Whose::Part(Part::TappedPlate);

#[rustfmt::skip]
#[test]
fn a_number_out_of_its_range_is_refused_by_its_name() {
    use Whose::{Load, Preload, Temperatures};
    const FRICTION: f64 = f64::MIN_POSITIVE;
    hold_their_ranges(doubled, &[
        (SCREW, "proof_strength", |j, v| j.screw.proof_strength = Some(v), 1e-6, 1e6),
        (SCREW, "yield_strength", |j, v| j.screw.yield_strength = Some(v), 1e-6, 1e6),
        (SCREW, "tensile_strength", |j, v| j.screw.tensile_strength = Some(v), 1e-6, 1e6),
        (SCREW, "shear_strength", |j, v| j.screw.shear_strength = Some(v), 1e-6, 1e6),
        (SCREW, "elastic_modulus", |j, v| j.screw.elastic_modulus = Some(v), 1e-6, 1e7),
        (SCREW, "thermal_expansion", |j, v| j.screw.thermal_expansion = Some(v), -1e3, 1e3),
        (HEAD_WASHER, "elastic_modulus", |j, v| head_washer(j).elastic_modulus = Some(v), 1e-6, 1e7),
        (HEAD_WASHER, "thermal_expansion", |j, v| head_washer(j).thermal_expansion = Some(v), -1e3, 1e3),
        (FIRST, "yield_strength", |j, v| j.plates[0].yield_strength = Some(v), 1e-6, 1e6),
        (FIRST, "elastic_modulus", |j, v| j.plates[0].elastic_modulus = Some(v), 1e-6, 1e7),
        (FIRST, "thermal_expansion", |j, v| j.plates[0].thermal_expansion = Some(v), -1e3, 1e3),
        (SECOND, "yield_strength", |j, v| j.plates[1].yield_strength = Some(v), 1e-6, 1e6),
        (SECOND, "elastic_modulus", |j, v| j.plates[1].elastic_modulus = Some(v), 1e-6, 1e7),
        (SECOND, "thermal_expansion", |j, v| j.plates[1].thermal_expansion = Some(v), -1e3, 1e3),
        (NUT_WASHER, "elastic_modulus", |j, v| nut_washer(j).elastic_modulus = Some(v), 1e-6, 1e7),
        (NUT_WASHER, "thermal_expansion", |j, v| nut_washer(j).thermal_expansion = Some(v), -1e3, 1e3),
        (NUT, "elastic_modulus", |j, v| *end_numbers(j)[0] = Some(v), 1e-6, 1e7),
        (NUT, "proof_load", |j, v| *end_numbers(j)[1] = Some(v), 1e-6, 1e13),
        (Preload, "torque", |j, v| *turned(j)[0] = v, 1e-6, 1e16),
        (Preload, "thread_friction", |j, v| *turned(j)[1] = v, FRICTION, 1.0),
        (Preload, "head_friction", |j, v| *turned(j)[2] = v, FRICTION, 1.0),
        (Preload, "face_friction", |j, v| preload(j).face_friction = v, FRICTION, 1.0),
        (Preload, "scatter", |j, v| preload(j).scatter = v, 0.0, 1.0_f64.next_down()),
        (Load(0), "axial", |j, v| j.loads[0].axial = v, 1e-6, 1e9),
        (Load(0), "shear", |j, v| j.loads[0].shear = v, 1e-6, 1e9),
        (Load(0), "moment", |j, v| j.loads[0].moment = v, 1e-6, 1e16),
        (Load(0), "entry", |j, v| j.loads[0].entry = v, 0.0, 1.0),
        (Load(1), "axial", |j, v| j.loads[1].axial = v, 1e-6, 1e9),
        (Load(1), "shear", |j, v| j.loads[1].shear = v, 1e-6, 1e9),
        (Load(1), "moment", |j, v| j.loads[1].moment = v, 1e-6, 1e16),
        (Load(1), "entry", |j, v| j.loads[1].entry = v, 0.0, 1.0),
        (Temperatures, "assembly", |j, v| temperatures(j).assembly = v, -273.15, 1e4),
        (Temperatures, "least", |j, v| {
            temperatures(j).least = v;
            temperatures(j).most = 1e4;
        }, -273.15, 1e4),
        (Temperatures, "most", |j, v| {
            temperatures(j).least = -273.15;
            temperatures(j).most = v;
        }, -273.15, 1e4),
    ]);
    hold_their_ranges(pulled, &[
        (Preload, "force", |j, v| *pull(j).0 = v, 1e-6, 1e13),
        (Preload, "thread_friction", |j, v| *pull(j).1 = Some(v), FRICTION, 1.0),
        (TAPPED, "elastic_modulus", |j, v| *end_numbers(j)[0] = Some(v), 1e-6, 1e7),
        (TAPPED, "shear_strength", |j, v| *end_numbers(j)[1] = Some(v), 1e-6, 1e6),
    ]);
    // A load may be nothing, along the screw and across it, and tip nothing.
    let mut idle = joint();
    idle.loads[0].axial = 0.0;
    idle.loads[0].shear = 0.0;
    idle.loads[0].moment = 0.0;
    assert!(strength(&idle).is_ok());
}

/// The most it's used at is no colder than the least, and it needn't ever be at the
/// temperature it's put together at.
#[test]
fn temperatures_run_from_the_least_to_the_most() {
    let at = |assembly: f64, least: f64, most: f64| {
        let mut joint = joint();
        *temperatures(&mut joint) = Temperatures {
            assembly,
            least,
            most,
        };
        strength(&joint)
    };
    assert!(at(20.0, 60.0, 80.0).is_ok());
    assert!(at(20.0, 60.0, 60.0).is_ok());
    let (whose, what, value) = (Whose::Temperatures, "most", 59.9);
    let refused = Err(Unfit::Range { whose, what, value });
    assert_eq!(at(20.0, 60.0, value), refused);
}

#[test]
fn a_length_of_nothing_or_less_is_refused_by_its_name() {
    type Reach = fn(&mut Joint) -> &mut Length;
    let nut_seat: Reach = |j| match &mut j.end {
        End::Nut { seat, .. } => seat,
        End::Tapped { .. } => unreachable!(),
    };
    // Either part of what the head's sunk in, and the nut.
    let recess = Recess {
        across: len(18.0),
        depth: len(2.0),
    };
    let sunk = || {
        let mut joint = doubled();
        joint.head_sunk = vec![recess; 2];
        *nut_sunk(&mut joint) = vec![recess; 2];
        joint
    };
    fn nut_sunk(j: &mut Joint) -> &mut Vec<Recess> {
        match &mut j.end {
            End::Nut { sunk, .. } => sunk,
            End::Tapped { .. } => unreachable!(),
        }
    }
    let nut_bearing: Reach = |j| match &mut j.end {
        End::Nut {
            bearing_diameter, ..
        } => bearing_diameter,
        End::Tapped { .. } => unreachable!(),
    };
    let lengths: [(Whose, &str, Reach); 26] = [
        (SCREW, "diameter", |j| &mut j.screw.thread.diameter),
        (SCREW, "pitch", |j| &mut j.screw.thread.pitch),
        (SCREW, "bearing_diameter", |j| &mut j.screw.bearing_diameter),
        (SCREW, "seat", |j| &mut j.head_seat),
        (SCREW, "across", |j| &mut j.head_sunk[0].across),
        (SCREW, "depth", |j| &mut j.head_sunk[0].depth),
        (SCREW, "across", |j| &mut j.head_sunk[1].across),
        (SCREW, "depth", |j| &mut j.head_sunk[1].depth),
        (HEAD_WASHER, "inner_diameter", |j| {
            &mut head_washer(j).inner_diameter
        }),
        (HEAD_WASHER, "outer_diameter", |j| {
            &mut head_washer(j).outer_diameter
        }),
        (HEAD_WASHER, "thickness", |j| &mut head_washer(j).thickness),
        (FIRST, "thickness", |j| &mut j.plates[0].thickness),
        (FIRST, "hole", |j| &mut j.plates[0].hole),
        (SECOND, "thickness", |j| &mut j.plates[1].thickness),
        (SECOND, "hole", |j| &mut j.plates[1].hole),
        (NUT_WASHER, "inner_diameter", |j| {
            &mut nut_washer(j).inner_diameter
        }),
        (NUT_WASHER, "outer_diameter", |j| {
            &mut nut_washer(j).outer_diameter
        }),
        (NUT_WASHER, "thickness", |j| &mut nut_washer(j).thickness),
        (NUT, "seat", nut_seat),
        (NUT, "bearing_diameter", nut_bearing),
        (NUT, "across", |j| &mut nut_sunk(j)[0].across),
        (NUT, "depth", |j| &mut nut_sunk(j)[0].depth),
        (NUT, "across", |j| &mut nut_sunk(j)[1].across),
        (NUT, "depth", |j| &mut nut_sunk(j)[1].depth),
        (Whose::Preload, "width", |j| &mut preload(j).width),
        (Whose::Preload, "edge", |j| &mut preload(j).edge),
    ];
    let named = |joint: &Joint, whose: Whose, name: &str| {
        let refused = strength(joint).unwrap_err();
        let named = matches!(
            refused,
            Unfit::Range { whose: of, what, .. } if of == whose && what == name
        );
        assert!(named, "{whose:?} {name}: {refused:?}");
    };
    for (whose, name, reach) in lengths {
        for nm in [0, -1, i64::MIN, 1_000_000_000_001, i64::MAX] {
            let mut joint = sunk();
            *reach(&mut joint) = Length::from_nm(nm);
            named(&joint, whose, name);
        }
    }
    // A kilometre is as long as a length gets, the shank, a counterbore, and the thread in a
    // plate too; and the shank and the thread may be nothing, and not less.
    let kilometre = Length::from_nm(1_000_000_000_000);
    let mut far = joint();
    preload(&mut far).width = kilometre;
    preload(&mut far).edge = kilometre;
    far.plates[0].thickness = kilometre;
    far.screw.shank = kilometre;
    let recess = Recess {
        across: kilometre,
        depth: kilometre,
    };
    far.head_sunk = vec![recess; 100];
    *nut_sunk(&mut far) = vec![recess; 100];
    far.screw.bearing_diameter = kilometre;
    *nut_bearing(&mut far) = kilometre;
    assert!(strength(&far).is_ok());
    let mut held = pulled();
    let mut engage = |engaged: Length| {
        let End::Tapped { engaged: e, .. } = &mut held.end else {
            unreachable!()
        };
        *e = engaged;
        held.clone()
    };
    assert!(strength(&engage(kilometre)).is_ok());
    assert!(strength(&engage(len(0.0))).is_ok());
    let walled = |thick: Length| {
        let mut held = pulled();
        let End::Tapped { wall, .. } = &mut held.end else {
            unreachable!()
        };
        *wall = thick;
        held
    };
    assert!(strength(&walled(kilometre)).is_ok());
    for nm in [0, -1, 1_000_000_000_001] {
        named(&walled(Length::from_nm(nm)), TAPPED, "wall");
    }
    for nm in [-1, 1_000_000_000_001] {
        far.screw.shank = Length::from_nm(nm);
        named(&far, SCREW, "shank");
        named(&engage(Length::from_nm(nm)), TAPPED, "engaged");
    }
}

#[test]
fn a_joint_the_formulas_cannot_read_is_refused_and_the_last_one_they_can_is_not() {
    let nm = |length: Length, more: i64| Length::from_nm(length.nm() + more);
    // A pitch that leaves the screw no root: 10 / 1.226869 is 8.150829….
    let mut coarse = joint();
    coarse.screw.thread.pitch = len(8.150829);
    assert!(strength(&coarse).is_ok());
    coarse.screw.thread.pitch = len(8.15083);
    let rootless = |pitch| {
        Err(Unfit::Range {
            whose: Whose::Part(Part::Screw),
            what: "pitch",
            value: pitch,
        })
    };
    assert_eq!(strength(&coarse), rootless(8.15083));
    // Exactly none is none, and a nanometre more is a root: 1.226869 at a pitch of 1, and
    // 19 times both, which floats have a hair over none.
    for (diameter, pitch) in [(1_226_869, 1_000_000), (23_310_511, 19_000_000)] {
        let mut none = joint();
        none.screw.thread = Thread {
            diameter: Length::from_nm(diameter),
            pitch: Length::from_nm(pitch),
        };
        assert_eq!(strength(&none), rootless(pitch as f64 / 1e6));
        none.screw.thread.diameter = Length::from_nm(diameter + 1);
        assert!(strength(&none).is_ok());
    }

    // A shank as long as the grip, 2 + 12, and a nanometre more.
    let mut long = joint();
    long.screw.shank = len(14.0);
    assert!(strength(&long).is_ok());
    long.screw.shank = nm(long.screw.shank, 1);
    assert_eq!(strength(&long), Err(Unfit::Shank));

    // A head no wider than its washer's hole, or than the plate's; a washer than the
    // plate's, or its own; and the nut's side.
    let head = Err(Unfit::Seat(Part::Screw));
    let mut small = joint();
    small.screw.bearing_diameter = len(11.0);
    assert_eq!(strength(&small), head);
    small.screw.bearing_diameter = nm(len(11.0), 1);
    assert!(strength(&small).is_ok());
    small.screw.bearing_diameter = len(11.5);
    head_washer(&mut small).inner_diameter = len(11.5);
    assert_eq!(strength(&small), head);
    head_washer(&mut small).inner_diameter = nm(len(11.5), -1);
    assert!(strength(&small).is_ok());
    type Under = fn(&mut Joint) -> &mut Washer;
    let washers = [
        (Part::HeadWasher, head_washer as Under),
        (Part::NutWasher, nut_washer),
    ];
    for (part, washer) in washers {
        // The plate's hole, 11, and then its own, 13, which is wider.
        for (hole, across) in [(10.5, 11.0), (13.0, 13.0)] {
            let mut thin = doubled();
            washer(&mut thin).inner_diameter = len(hole);
            washer(&mut thin).outer_diameter = len(across);
            assert_eq!(strength(&thin), Err(Unfit::Seat(part)));
            washer(&mut thin).outer_diameter = nm(len(across), 1);
            assert!(strength(&thin).is_ok());
        }
    }
    let mut nut = joint();
    let End::Nut { seat, .. } = &mut nut.end else {
        unreachable!()
    };
    *seat = len(14.6);
    assert_eq!(strength(&nut), Err(Unfit::Seat(Part::Nut)));

    // An edge nearer than half the width is one they can read: a neighbouring screw's hole
    // counts for the one and not the other, so neither is held to the other here.
    let mut post = joint();
    preload(&mut post).width = len(60.0);
    preload(&mut post).edge = len(8.0);
    let under = strength(&post).unwrap().clamp.unwrap().under;
    assert_eq!(under[0].heel, Some(8.0));

    // A load on no plate, on one twice, out of order, past the last, on three, or on one of
    // two that a nut holds, which it can only pull apart from the other.
    let mut pulled = doubled();
    for on in [
        vec![],
        vec![1, 1],
        vec![1, 0],
        vec![0, 2],
        vec![2],
        vec![0, 1, 1],
        vec![0],
        vec![1],
    ] {
        pulled.loads[1].on = on;
        assert_eq!(strength(&pulled), Err(Unfit::On(1)));
    }
    pulled.loads[1].on = vec![0, 1];
    assert!(strength(&pulled).is_ok());
    // One off the tapped plate, whichever is said to be; and the only one a nut holds.
    let mut off = pulled.clone();
    off.end = tapped();
    preload(&mut off).tightening = Tightening::Force {
        force: 20_000.0,
        thread_friction: None,
    };
    for on in [vec![0], vec![1], vec![0, 1]] {
        off.loads[1].on = on;
        assert!(strength(&off).is_ok());
    }
    // Past the last: at a nut, one of two is refused whatever it is.
    off.loads[1].on = vec![2];
    assert_eq!(strength(&off), Err(Unfit::On(1)));
    pulled.plates.truncate(1);
    for load in &mut pulled.loads {
        load.on = vec![0];
    }
    assert!(strength(&pulled).is_ok());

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
        ] {
            prop_assert!(known(value), "{clamp:?}");
        }
        prop_assert!(!clamp.under.is_empty());
        for (place, under) in clamp.under.iter().enumerate() {
            // Each load's, in order, or the one of no load, which has no heel.
            prop_assert_eq!(under.load.is_some(), under.heel.is_some());
            prop_assert_eq!(under.load.unwrap_or(0), place);
            prop_assert!(under.heel.is_none_or(|heel| heel > 0.0), "{under:?}");
            prop_assert!(number(under.pull) && known(&under.screw_most), "{under:?}");
            let most = under.screw_most.as_ref();
            prop_assert!(most.map_or(true, |most| *most >= under.pull), "{under:?}");
            let bent = under.may_pry.iter();
            let sound = |bends: &Bends| number(bends.bends_from) && bends.body.nm() > 0;
            prop_assert!(bent.all(sound), "{under:?}");
        }
        for value in [clamp.nominal, clamp.least, clamp.most, clamp.settling] {
            prop_assert!(number(value), "{clamp:?}");
        }
        if let Ok(share) = clamp.share {
            prop_assert!(share <= 1.0, "{share}");
        }
        if let Some(Ok(heat)) = &clamp.heat {
            prop_assert!(heat.cold.is_finite() && heat.hot.is_finite(), "{heat:?}");
        }
        prop_assert!(clamp.least <= clamp.nominal && clamp.nominal <= clamp.most);
    }
    let ratios: Vec<Option<f64>> = strength.checks.iter().map(Check::ratio).collect();
    for (check, ratio) in strength.checks.iter().zip(&ratios) {
        prop_assert!(known(&check.value) && known(&check.limit), "{check:?}");
        prop_assert!(ratio.is_none_or(number), "{check:?}");
    }
    // The nearest its limit first, those with none last, and then by what's checked and
    // under which load.
    let ratio = |ratio: &Option<f64>| ratio.map_or(u64::MAX, |ratio| shown(ratio).to_bits());
    let checks = strength.checks.iter().zip(&ratios);
    let places: Vec<_> = checks
        .map(|(check, of)| (ratio(of), check.kind, check.load))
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
    prop::option::of(washer.prop_map(
        |(inner_diameter, outer_diameter, thickness, elastic_modulus, thermal_expansion)| Washer {
            inner_diameter,
            outer_diameter,
            thickness,
            elastic_modulus,
            thermal_expansion,
        },
    ))
}

prop_compose! {
    fn screw()(
        // From 100 nm across, so every pitch leaves a root.
        diameter in length().prop_map(|diameter| diameter.max(Length::from_nm(100))),
        pitch in 1i64..=81,
        shank in prop_oneof![Just(0), 0i64..20_000_000],
        bearing_diameter in length(),
        strengths in (maybe(1e-6, 1e6), maybe(1e-6, 1e6), maybe(1e-6, 1e6), maybe(1e-6, 1e6)),
        elastic_modulus in maybe(1e-6, 1e7),
        thermal_expansion in maybe(-1000.0, 1000.0),
    ) -> Screw {
        Screw {
            thread: Thread {
                diameter,
                pitch: Length::from_nm(diameter.nm() / 100 * pitch),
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

/// What a seat's sunk in.
fn sunk() -> impl Strategy<Value = Vec<Recess>> {
    let recess = (length(), length()).prop_map(|(across, depth)| Recess { across, depth });
    prop::collection::vec(recess, 0..3)
}

fn end() -> impl Strategy<Value = End> {
    let nut = (
        length(),
        sunk(),
        washer(),
        length(),
        maybe(1e-6, 1e13),
        maybe(1e-6, 1e7),
    );
    let tapped = (length(), length(), maybe(1e-6, 1e7), maybe(1e-6, 1e6));
    prop_oneof![
        nut.prop_map(
            |(seat, sunk, washer, bearing_diameter, proof_load, elastic_modulus)| {
                End::Nut {
                    seat,
                    sunk,
                    washer,
                    bearing_diameter,
                    proof_load,
                    elastic_modulus,
                }
            }
        ),
        tapped.prop_map(
            |(engaged, wall, elastic_modulus, shear_strength)| End::Tapped {
                engaged,
                wall,
                elastic_modulus,
                shear_strength,
            }
        ),
    ]
}

fn friction() -> impl Strategy<Value = f64> {
    number(f64::MIN_POSITIVE, 1.0)
}

fn tightening() -> impl Strategy<Value = Tightening> {
    let turned = prop_oneof![Just(Turned::Head), Just(Turned::Nut)];
    let torque = (number(1e-6, 1e16), turned, friction(), friction());
    let torque =
        torque.prop_map(
            |(torque, turned, thread_friction, head_friction)| Tightening::Torque {
                torque,
                turned,
                thread_friction,
                head_friction,
            },
        );
    let force = (number(1e-6, 1e13), prop::option::of(friction()));
    let force = force.prop_map(|(force, thread_friction)| Tightening::Force {
        force,
        thread_friction,
    });
    prop_oneof![torque, force]
}

prop_compose! {
    fn preloaded()(
        (width, edge) in (length(), length()),
        tightening in tightening(),
        scatter in number(0.0, 1.0_f64.next_down()),
        face_friction in friction(),
        roughness in prop_oneof![
            Just(Roughness::Under10),
            Just(Roughness::From10To40),
            Just(Roughness::From40To160),
        ],
    ) -> Preload {
        Preload { width, edge, tightening, scatter, face_friction, roughness }
    }
}

prop_compose! {
    fn load()(
        axial in prop_oneof![Just(0.0), number(1e-6, 1e9)],
        shear in prop_oneof![Just(0.0), number(1e-6, 1e9)],
        entry in number(0.0, 1.0),
        moment in prop_oneof![Just(0.0), number(1e-6, 1e16)],
        on in Just(vec![0]),
    ) -> Load {
        Load { axial, shear, moment, entry, on }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    /// Whatever the numbers, in their ranges, a joint comes to an answer that is one. Most
    /// are cut to fit: each seat and hole under what's over it, and the shank to the grip.
    #[test]
    fn the_ends_of_every_range_come_to_numbers(
        mut screw in screw(),
        mut washer in washer(),
        mut plates in prop::collection::vec(plate(), 1..4),
        mut end in end(),
        mut preload in prop::option::weighted(0.9, preloaded()),
        mut loads in prop::collection::vec(load(), 0..3),
        at in prop::option::of((number(-273.15, 1e4), number(-273.15, 1e4), number(0.0, 1.0))),
        head_sunk in sunk(),
        fits in prop::bool::weighted(0.9),
        reaches in prop::bool::weighted(0.8),
    ) {
        // Under `over` by a nanometre at least, where there's room.
        let cut = |hole: &mut Length, over: Length| {
            *hole = (*hole).min(Length::from_nm((over.nm() - 1).max(1)));
        };
        let mut ends = vec![(screw.bearing_diameter, &mut washer)];
        if let End::Nut { washer, bearing_diameter, .. } = &mut end {
            ends.push((*bearing_diameter, washer));
        }
        let mut narrowest = preload.as_ref().map_or(screw.bearing_diameter, |preload| preload.width);
        let mut seats = Vec::new();
        for (bearing, washer) in ends {
            narrowest = narrowest.min(bearing);
            let mut over = bearing;
            if let Some(washer) = washer.as_mut().filter(|_| fits) {
                cut(&mut washer.inner_diameter, bearing.min(washer.outer_diameter));
                over = over.min(washer.outer_diameter);
            }
            let mut seat = over;
            cut(&mut seat, over);
            seats.push(seat);
        }
        let head_seat = seats[0];
        if let End::Nut { seat, washer, .. } = &mut end {
            *seat = seats[1];
            if let Some(washer) = washer.as_mut().filter(|_| reaches) {
                cut(&mut washer.inner_diameter, narrowest);
            }
        } else if let Some(Tightening::Torque { turned, .. }) =
            preload.as_mut().map(|preload| &mut preload.tightening)
        {
            *turned = Turned::Head;
        }
        if reaches {
            if let Some(washer) = &mut washer {
                cut(&mut washer.inner_diameter, narrowest);
            }
            for plate in &mut plates {
                cut(&mut plate.hole, narrowest);
            }
        }
        if fits {
            let grip: i64 = plates.iter().map(|plate| plate.thickness.nm()).sum();
            screw.shank = screw.shank.min(Length::from_nm(grip));
        }
        // Each on the last plate, and the first where there's another.
        let last = plates.len() - 1;
        for load in &mut loads {
            load.on = if last == 0 { vec![0] } else { vec![0, last] };
        }
        let joint = Joint {
            screw,
            head_seat,
            head_sunk,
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
            Err(Unfit::Shank | Unfit::Seat(_)) => {}
            Err(unfit) => prop_assert!(false, "{unfit:?}"),
        }
    }
}
