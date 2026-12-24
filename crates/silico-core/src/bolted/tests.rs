//! The joints docs/study/bolted-joints.md works by hand in its section 3, A to D, and the
//! branches docs/design/bolted-joints.md works in its section 4.6. Every expected number is
//! theirs, to the figures they show: A and D are published, and all were worked by scripts
//! apart from this code.

use proptest::prelude::*;

use super::give::{Cone, Layer, layers};
use super::*;

fn len(mm: f64) -> Length {
    Length::rounded(mm).unwrap()
}

/// `value` rounds to `expected` at the figures `expected` shows (`3.31543e-6`, `11942.2`).
#[track_caller]
fn reads(value: f64, expected: &str) {
    let digits = expected
        .split('e')
        .next()
        .unwrap()
        .chars()
        .filter(char::is_ascii_digit)
        .skip_while(|&digit| digit == '0')
        .count();
    let rounded: f64 = format!("{value:.*e}", digits - 1).parse().unwrap();
    let expected: f64 = expected.parse().unwrap();
    assert_eq!(rounded, expected, "{value} at {digits} figures");
}

const STEEL: Option<f64> = Some(210_000.0);
const ALUMINIUM: Option<f64> = Some(70_000.0);

/// A joint of `strength`'s, its clamp and all.
fn clamped(joint: &Joint) -> (Clamp, Vec<Check>) {
    let strength = strength(joint).unwrap();
    (strength.clamp.unwrap(), strength.checks)
}

#[track_caller]
fn checked(checks: &[Check], check: Checked) -> &Check {
    let mut found = checks.iter().filter(|c| c.check == check);
    let only = found.next().unwrap();
    assert!(found.next().is_none(), "one {}", check.as_str());
    only
}

/// One check's value, limit, and ratio.
#[track_caller]
fn check_reads(checks: &[Check], check: Checked, value: &str, limit: &str, ratio: &str) {
    let check = checked(checks, check);
    reads(check.value.clone().unwrap(), value);
    reads(check.limit.clone().unwrap(), limit);
    reads(check.ratio().unwrap(), ratio);
}

/// A: an M6 in aluminium, its locking nut a cylinder head's give ([ecss] 7.14 and 9.5.1).
fn joint_a(tightening: Tightening) -> Joint {
    let plate = |thickness| Plate {
        thickness: len(thickness),
        hole: len(6.5),
        elastic_modulus: Some(71_000.0),
        thermal_expansion: Some(22.0),
        yield_strength: None,
    };
    Joint {
        screw: Screw {
            thread: Thread {
                diameter: len(6.0),
                pitch: len(1.0),
            },
            shank: len(0.0),
            bearing_diameter: len(10.0),
            proof_strength: None,
            yield_strength: Some(950.0),
            tensile_strength: Some(1100.0),
            shear_strength: Some(655.0),
            elastic_modulus: Some(201_000.0),
            thermal_expansion: Some(16.8),
        },
        head_seat: len(6.5),
        head_washer: None,
        plates: vec![plate(2.0), plate(3.0)],
        end: End::Nut {
            seat: len(6.5),
            washer: None,
            bearing_diameter: len(10.0),
            proof_load: None,
            elastic_modulus: Some(201_000.0),
        },
        preload: Some(Preload {
            width: len(24.0),
            tightening,
            scatter: 0.0,
            face_friction: 0.3,
            roughness: Roughness::Under10,
        }),
        loads: vec![Load {
            axial: 1000.0,
            shear: 1000.0,
            entry: 0.5,
        }],
        temperatures: Some(Temperatures {
            assembly: 21.0,
            least: 4.0,
            most: 50.0,
        }),
    }
}

/// B: an M10 × 40, 10.9, through two steel plates to a nut.
fn joint_b() -> Joint {
    let washer = Washer {
        inner_diameter: len(10.5),
        outer_diameter: len(20.0),
        thickness: len(2.0),
        elastic_modulus: STEEL,
        thermal_expansion: Some(11.5),
    };
    let plate = Plate {
        thickness: len(12.0),
        hole: len(11.0),
        elastic_modulus: STEEL,
        thermal_expansion: Some(11.5),
        yield_strength: Some(355.0),
    };
    Joint {
        screw: Screw {
            thread: Thread {
                diameter: len(10.0),
                pitch: len(1.5),
            },
            shank: len(0.0),
            bearing_diameter: len(15.33),
            proof_strength: Some(830.0),
            yield_strength: Some(940.0),
            tensile_strength: Some(1040.0),
            shear_strength: Some(624.0),
            elastic_modulus: STEEL,
            thermal_expansion: Some(11.5),
        },
        head_seat: len(11.0),
        head_washer: Some(washer.clone()),
        plates: vec![plate.clone(), plate],
        end: End::Nut {
            seat: len(11.0),
            washer: Some(washer),
            bearing_diameter: len(14.6),
            proof_load: Some(60_300.0),
            elastic_modulus: STEEL,
        },
        preload: Some(Preload {
            width: len(40.0),
            tightening: Tightening::Torque {
                torque: 55_000.0,
                turned: Turned::Head,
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
        temperatures: None,
    }
}

/// C: an M8 × 25, 8.8, through an aluminium plate and tapped into another.
fn joint_c() -> Joint {
    Joint {
        screw: Screw {
            thread: Thread {
                diameter: len(8.0),
                pitch: len(1.25),
            },
            shank: len(0.0),
            bearing_diameter: len(12.33),
            proof_strength: Some(580.0),
            yield_strength: Some(640.0),
            tensile_strength: Some(800.0),
            shear_strength: Some(480.0),
            elastic_modulus: STEEL,
            thermal_expansion: Some(11.5),
        },
        head_seat: len(9.0),
        head_washer: Some(Washer {
            inner_diameter: len(8.4),
            outer_diameter: len(16.0),
            thickness: len(1.6),
            elastic_modulus: STEEL,
            thermal_expansion: Some(11.5),
        }),
        plates: vec![Plate {
            thickness: len(10.0),
            hole: len(9.0),
            elastic_modulus: ALUMINIUM,
            thermal_expansion: Some(23.4),
            yield_strength: Some(250.0),
        }],
        end: End::Tapped {
            engaged: len(13.4),
            elastic_modulus: ALUMINIUM,
            shear_strength: Some(180.0),
        },
        preload: Some(Preload {
            width: len(30.0),
            tightening: Tightening::Torque {
                torque: 21_000.0,
                turned: Turned::Head,
                thread_friction: 0.12,
                head_friction: 0.12,
            },
            scatter: 0.25,
            face_friction: 0.15,
            roughness: Roughness::Under10,
        }),
        loads: vec![Load {
            axial: 2000.0,
            shear: 300.0,
            entry: 0.5,
        }],
        temperatures: Some(Temperatures {
            assembly: 20.0,
            least: -20.0,
            most: 80.0,
        }),
    }
}

impl Joint {
    fn preload(&mut self) -> &mut Preload {
        self.preload.as_mut().unwrap()
    }
}

#[test]
fn the_published_m6_joint_comes_to_the_standards_numbers() {
    // 80% of yield over the study's area, not the standard's rounded one.
    let force = 0.8 * 950.0 * Form::of(joint_a_thread()).stress_area();
    let joint = joint_a(Tightening::Force {
        force,
        thread_friction: None,
    });
    let (clamp, _) = clamped(&joint);
    reads(clamp.screw_give.clone().unwrap(), "3.06892e-6");
    reads(clamp.plates_give.clone().unwrap(), "1.12889e-6");
    reads(clamp.share.clone().unwrap(), "0.268923");
    reads(clamp.nominal, "15293.8");
    let heat = clamp.heat.unwrap().unwrap();
    reads(heat.most, "179.62");
    reads(heat.least, "-105.29");
    // How fast the force spreads, and how wide it gets, from what it's worked with.
    let spread = 0.362 + 0.032 * libm::log(0.5 / 2.0) + 0.153 * libm::log(2.4);
    reads(spread, "0.451585");
    let cone = Cone {
        start: len(10.0),
        width: len(24.0),
        slope: spread,
    };
    let give = cone.gives(&layers(&joint), true).unwrap();
    reads(give / clamp.plates_give.unwrap(), "1.00000000000");
}

fn joint_a_thread() -> Thread {
    Thread {
        diameter: len(6.0),
        pitch: len(1.0),
    }
}

/// The torque less what the locking nut takes, the frictions at their least and their most,
/// and then the standard's own sum: the most, warm; the least, cold, and settled by the 5%
/// of its nominal preload it takes, 764.69 N.
#[test]
fn the_published_m6_joints_torque_makes_the_standards_preload() {
    let made = |torque, thread_friction, head_friction| {
        let (clamp, _) = clamped(&joint_a(Tightening::Torque {
            torque,
            turned: Turned::Head,
            thread_friction,
            head_friction,
        }));
        (clamp.nominal, clamp.heat.unwrap().unwrap())
    };
    let (most, heat) = made(14_300.0 - 400.0, 0.086, 0.179);
    reads(most + heat.most, "12129.5");
    let (least, heat) = made(13_000.0 - 2000.0, 0.176, 0.296);
    reads(least + heat.least - 764.69, "4847.8");
}

/// Its nut is 1.25 diameters across the flats, which row 16's c1 takes to 0.5775 of a
/// tapped plate's strength.
#[test]
fn the_published_m6_joints_threads_strip_where_the_standard_has_them() {
    let form = Form::of(joint_a_thread());
    let nut = 3.8 * 1.25 - 1.25 * 1.25 - 2.61;
    reads(nut, "0.5775");
    reads(form.plate_turn() * 3.0, "49.480");
    reads(form.screw_turn() * 3.0, "34.760");
    let ratio = form.plate_turn() / form.screw_turn();
    let plate = 655.0 * form.plate_turn() * 3.0 * plate_bends(ratio) * nut;
    reads(plate, "16789");
    // The screw's goes first.
    reads(form.strips_at(3.0, 655.0, 655.0) * nut, "14100");
}

#[test]
fn joint_b_comes_to_its_hand_worked_numbers() {
    let (clamp, checks) = clamped(&joint_b());
    reads(clamp.screw_give.unwrap(), "3.49013e-6");
    reads(clamp.plates_give.unwrap(), "6.06145e-7");
    reads(clamp.share.unwrap(), "0.147975");
    reads(clamp.nominal, "33558");
    reads(clamp.least, "25168.5");
    reads(clamp.most, "41947.5");
    reads(clamp.settling, "3661.86");
    assert!(clamp.settling_counted);
    assert_eq!(clamp.heat, None);
    reads(clamp.left.unwrap(), "21506.6");
    assert_eq!(clamp.screw_most.len(), 1);
    reads(clamp.screw_most[0].clone().unwrap(), "42539.4");
    // 40 on 14.6: past 8/3.
    assert!(clamp.width_past_checked);

    check_reads(&checks, Checked::Tightening, "881.6", "940", "1.06624");
    check_reads(
        &checks,
        Checked::ScrewProof,
        "42539.4",
        "48131.4",
        "1.13145",
    );
    check_reads(&checks, Checked::NutProof, "42539.4", "60300", "1.41751");
    check_reads(&checks, Checked::HeadPressure, "194.132", "355", "1.82865");
    check_reads(&checks, Checked::NutPressure, "194.132", "355", "1.82865");
    check_reads(&checks, Checked::Slip, "2000", "2701.33", "1.35066");
    check_reads(&checks, Checked::Separation, "8000", "21506.6", "2.68833");
    let order: Vec<_> = checks.iter().map(|c| (c.check.as_str(), c.load)).collect();
    let expected = [
        ("tightening", None),
        ("screw_proof", Some(0)),
        ("slip", Some(0)),
        ("nut_proof", Some(0)),
        ("head_pressure", Some(0)),
        ("nut_pressure", Some(0)),
        ("separation", Some(0)),
    ];
    assert_eq!(order, expected);
    assert!(checks.iter().all(|check| !check.past_limit()));
}

#[test]
fn joint_c_comes_to_its_hand_worked_numbers() {
    let (clamp, checks) = clamped(&joint_c());
    reads(clamp.screw_give.unwrap(), "3.31543e-6");
    reads(clamp.plates_give.unwrap(), "8.28330e-7");
    reads(clamp.share.unwrap(), "0.199898");
    reads(clamp.nominal, "15923");
    reads(clamp.least, "11942.2");
    reads(clamp.most, "19903.7");
    reads(clamp.settling, "2413.27");
    let heat = clamp.heat.unwrap().unwrap();
    reads(heat.least, "-1148.71");
    reads(heat.most, "1723.07");
    reads(clamp.left.unwrap(), "8380.24");
    reads(clamp.screw_most[0].clone().unwrap(), "21826.7");
    // 30 on 12.33.
    assert!(!clamp.width_past_checked);

    check_reads(&checks, Checked::Tightening, "665.928", "640", "0.961065");
    check_reads(&checks, Checked::ScrewProof, "21826.7", "21233", "0.972798");
    check_reads(&checks, Checked::Stripping, "29286.8", "45119.9", "1.54062");
    check_reads(&checks, Checked::HeadPressure, "158.803", "250", "1.57427");
    check_reads(&checks, Checked::Slip, "300", "957.036", "3.19012");
    check_reads(&checks, Checked::Separation, "2000", "8380.24", "4.19012");
    let order: Vec<_> = checks.iter().map(|c| c.check.as_str()).collect();
    let expected = [
        "tightening",
        "screw_proof",
        "stripping",
        "head_pressure",
        "slip",
        "separation",
    ];
    assert_eq!(order, expected);
    let past: Vec<_> = checks.iter().map(Check::past_limit).collect();
    assert_eq!(past, [true, true, false, false, false, false]);
}

/// Shigley's Example 8-5, in inches and pounds: a force that spreads at 30° through a
/// washer and a steel plate, and half the thread's depth of cast iron.
#[test]
fn shigleys_joint_comes_to_the_published_stiffness_and_share() {
    let layer = |thickness, modulus| Layer {
        part: Part::Plate(0),
        thickness: len(thickness),
        hole: len(0.625),
        elastic_modulus: Some(modulus),
        thermal_expansion: None,
    };
    let steel = 30e6;
    let layers = [
        layer(0.0625, steel),
        layer(0.625, steel),
        layer(0.3125, 16e6),
    ];
    let cone = Cone {
        start: len(0.9375),
        width: len(100.0),
        slope: half_angle().1,
    };
    let plates = cone.gives(&layers, true).unwrap();
    reads(1.0 / plates, "1.7406e7");
    // The screw's give is the example's, its area over the grip, and not row 2's.
    let share = plates / (1.0 / (0.226 * steel) + plates);
    // Shigley's C is the screw's share: its stiffness over both.
    reads(share, "0.28033");
    reads(14_400.0 / ((1.0 - share) * 5000.0), "4.0018");
}

/// How much stiffer the plates are by Shigley's 30° than by VDI's fit, and by [wileman]'s
/// fit to finite elements (row 5), which knows one metal and no width: these are fits, and
/// they agree to within a tenth.
#[test]
fn the_plates_give_as_other_formulas_have_them() {
    let a = joint_a(Tightening::Force {
        force: 1.0,
        thread_friction: None,
    });
    for (joint, nut, start, width, expected) in [
        (&a, true, 10.0, 24.0, "1.073"),
        (&joint_b(), true, 14.6, 40.0, "1.076"),
        (&joint_c(), false, 12.33, 30.0, "1.081"),
    ] {
        let shigley = Cone {
            start: len(start),
            width: len(width),
            slope: half_angle().1,
        };
        let shigley = shigley.gives(&layers(joint), nut).unwrap();
        let ours = clamped(joint).0.plates_give.unwrap();
        reads(ours / shigley, expected);
    }
    let wileman = 71_000.0 * 6.5 * 0.78715 * libm::exp(0.62873 * 6.5 / 5.0);
    reads(wileman * clamped(&a).0.plates_give.unwrap(), "0.929");
}

#[test]
fn a_joint_with_no_temperatures_keeps_and_carries_what_tightening_leaves() {
    let mut joint = joint_c();
    joint.temperatures = None;
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.heat, None);
    reads(clamp.left.unwrap(), "9528.96");
    reads(clamp.screw_most[0].clone().unwrap(), "20103.6");
    let ratio = |check| checked(&checks, check).ratio().unwrap();
    reads(ratio(Checked::ScrewProof), "1.05618");
    reads(ratio(Checked::Separation), "4.76448");
    reads(ratio(Checked::Slip), "3.76448");
}

#[test]
fn a_screw_pulled_and_not_turned_has_no_twist() {
    let mut joint = joint_c();
    joint.preload().tightening = Tightening::Force {
        force: 15_923.0,
        thread_friction: None,
    };
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.nominal, 15_923.0);
    check_reads(&checks, Checked::Tightening, "543.691", "640", "1.17714");
    // Turned to the same force, its thread's friction twists it as the torque's does.
    joint.preload().tightening = Tightening::Force {
        force: 15_923.0,
        thread_friction: Some(0.12),
    };
    let (_, checks) = clamped(&joint);
    reads(
        checked(&checks, Checked::Tightening).ratio().unwrap(),
        "0.9611",
    );
}

#[test]
fn a_torque_at_the_nut_turns_against_the_nuts_own_ring() {
    let mut joint = joint_b();
    joint.preload().tightening = Tightening::Torque {
        torque: 55_000.0,
        turned: Turned::Nut,
        thread_friction: 0.12,
        head_friction: 0.12,
    };
    reads(clamped(&joint).0.nominal, "34012.5");
}

/// With no washer, what's turned rubs from the seat's edge, and the plate is borne on by
/// the head alone: the study's C without its washer, 21,827 N over 12.33 less 9.
#[test]
fn with_no_washer_the_head_turns_and_bears_on_the_plate() {
    let mut joint = joint_c();
    joint.head_washer = None;
    // The arm's head part, 0.12 × (12.33 + 9)/4, and the study's thread part, 0.696950.
    let nominal = 21_000.0 / (0.696_950 + 0.12 * 21.33 / 4.0);
    let (clamp, checks) = clamped(&joint);
    assert!((clamp.nominal / nominal - 1.0).abs() < 1e-6);
    let pressure = checked(&checks, Checked::HeadPressure);
    let most = clamp.screw_most[0].clone().unwrap();
    reads(most / pressure.value.clone().unwrap(), "55.786");
}

#[test]
fn plates_too_narrow_for_the_cone_have_a_sleeve() {
    let mut joint = joint_c();
    joint.preload().width = len(20.0);
    let (clamp, _) = clamped(&joint);
    reads(clamp.plates_give.unwrap(), "9.50331e-7");
    reads(clamp.share.unwrap(), "0.222781");
    reads(clamp.left.unwrap(), "8482.12");
    let mut joint = joint_b();
    joint.preload().width = len(24.0);
    let (clamp, _) = clamped(&joint);
    reads(clamp.plates_give.unwrap(), "6.81405e-7");
    reads(clamp.share.unwrap(), "0.163346");
}

/// 4 × length over E·π(b² − h²), layer by layer: a plate no wider than the head.
#[test]
fn plates_no_wider_than_the_head_are_a_sleeve_alone() {
    let mut joint = joint_c();
    joint.preload().width = len(12.33);
    let sleeve = |thickness: f64, hole: f64, modulus: f64| {
        4.0 * thickness / (modulus * PI * (12.33 * 12.33 - hole * hole))
    };
    let expected = sleeve(1.6, 8.4, 210_000.0) + sleeve(10.0, 9.0, 70_000.0);
    let gives = |joint: &Joint| clamped(joint).0.plates_give.unwrap();
    assert!((gives(&joint) / expected - 1.0).abs() < 1e-12);
    // Narrower still, it's as wide as the plate and not as the head.
    joint.preload().width = len(11.0);
    let sleeve = |thickness: f64, hole: f64, modulus: f64| {
        4.0 * thickness / (modulus * PI * (11.0 * 11.0 - hole * hole))
    };
    let expected = sleeve(1.6, 8.4, 210_000.0) + sleeve(10.0, 9.0, 70_000.0);
    assert!((gives(&joint) / expected - 1.0).abs() < 1e-12);
}

#[test]
fn a_plain_shank_stretches_less() {
    let mut joint = joint_b();
    joint.screw.shank = len(8.0);
    let (clamp, _) = clamped(&joint);
    reads(clamp.screw_give.unwrap(), "3.24667e-6");
    reads(clamp.share.unwrap(), "0.157325");
    reads(clamp.settling, "3893.26");
}

#[test]
fn settling_is_counted_by_roughness_and_which_way_the_load_goes() {
    use Roughness::{From10To40, From40To160, Under10};
    for (shear, roughness, settling, left) in [
        (0.0, Under10, "2051.28", "8742.23"),
        (0.0, From10To40, "2413.27", "8380.24"),
        (0.0, From40To160, "3137.25", "7656.26"),
        (300.0, Under10, "2413.27", "8380.24"),
        (300.0, From10To40, "3016.58", "7776.93"),
        (300.0, From40To160, "3981.89", "6811.62"),
    ] {
        let mut joint = joint_c();
        joint.loads[0].shear = shear;
        joint.preload().roughness = roughness;
        let (clamp, _) = clamped(&joint);
        reads(clamp.settling, settling);
        reads(clamp.left.unwrap(), left);
    }
    // One load across among others is enough; and with no load, one is allowed for.
    let mut joint = joint_c();
    joint.loads[0].shear = 0.0;
    joint.loads.push(joint_c().loads[0].clone());
    reads(clamped(&joint).0.settling, "2413.27");
    joint.loads.clear();
    reads(clamped(&joint).0.settling, "2413.27");
}

#[test]
fn a_screw_that_expands_more_than_its_plates_gains_in_the_cold() {
    let mut joint = joint_b();
    joint.screw.elastic_modulus = Some(193_000.0);
    joint.screw.thermal_expansion = Some(16.5);
    let End::Nut {
        elastic_modulus, ..
    } = &mut joint.end
    else {
        unreachable!()
    };
    *elastic_modulus = Some(200_000.0);
    joint.temperatures = Some(Temperatures {
        assembly: 20.0,
        least: -20.0,
        most: 80.0,
    });
    let (clamp, _) = clamped(&joint);
    reads(clamp.screw_give.unwrap(), "3.78831e-6");
    reads(clamp.share.unwrap(), "0.137934");
    let heat = clamp.heat.unwrap().unwrap();
    reads(heat.least, "1274.33");
    reads(heat.most, "-1911.50");
    reads(clamp.left.unwrap(), "19843.6");
    reads(clamp.screw_most[0].clone().unwrap(), "43773.6");
}

/// Exactly nothing, though the layers' lengths don't add up exactly in floats.
#[test]
fn a_joint_of_one_metal_gains_nothing_from_heat() {
    let mut joint = joint_b();
    joint.plates[0].thickness = len(12.3);
    joint.plates[1].thickness = len(0.7);
    joint.temperatures = Some(Temperatures {
        assembly: 20.0,
        least: -20.0,
        most: 80.0,
    });
    let heat = clamped(&joint).0.heat.unwrap().unwrap();
    // To the bit: not −0.
    assert_eq!(heat.least.to_bits(), 0);
    assert_eq!(heat.most.to_bits(), 0);
}

#[test]
fn each_layer_gives_by_its_own_modulus() {
    let mut joint = joint_b();
    joint.screw.elastic_modulus = Some(193_000.0);
    joint.head_washer.as_mut().unwrap().elastic_modulus = Some(205_000.0);
    joint.plates[1].elastic_modulus = ALUMINIUM;
    let End::Nut {
        elastic_modulus,
        washer,
        ..
    } = &mut joint.end
    else {
        unreachable!()
    };
    *elastic_modulus = Some(200_000.0);
    washer.as_mut().unwrap().elastic_modulus = Some(205_000.0);
    let (clamp, _) = clamped(&joint);
    reads(clamp.plates_give.unwrap(), "1.03277e-6");
    reads(clamp.share.unwrap(), "0.214219");
    reads(clamp.settling, "3111.34");
}

/// The screw carries all of a load that parts the plates, and no preload with it.
#[test]
fn a_load_past_parting_is_all_the_screws() {
    let mut joint = joint_c();
    joint.temperatures = None;
    joint.preload().tightening = Tightening::Force {
        force: 3000.0,
        thread_friction: None,
    };
    joint.loads[0].axial = 5000.0;
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.left, Ok(0.0));
    assert_eq!(clamp.screw_most, [Ok(5000.0)]);
    for check in [Checked::Separation, Checked::Slip] {
        let check = checked(&checks, check);
        assert_eq!(check.ratio(), Some(0.0));
        assert!(check.past_limit());
    }
}

/// Settling can take more than a short joint's preload: what's left is nothing, and not
/// less than it.
#[test]
fn a_short_rough_joint_settles_loose() {
    let washer = Washer {
        inner_diameter: len(5.3),
        outer_diameter: len(10.0),
        thickness: len(1.0),
        elastic_modulus: STEEL,
        thermal_expansion: None,
    };
    let plate = Plate {
        thickness: len(2.0),
        hole: len(5.5),
        elastic_modulus: STEEL,
        thermal_expansion: None,
        yield_strength: Some(355.0),
    };
    let mut joint = joint_b();
    joint.screw.thread = Thread {
        diameter: len(5.0),
        pitch: len(0.8),
    };
    joint.screw.bearing_diameter = len(6.9);
    joint.head_seat = len(5.5);
    joint.head_washer = Some(washer.clone());
    joint.plates = vec![plate.clone(), plate];
    joint.end = End::Nut {
        seat: len(5.5),
        washer: Some(washer),
        bearing_diameter: len(6.9),
        proof_load: None,
        elastic_modulus: STEEL,
    };
    joint.preload = Some(Preload {
        width: len(20.0),
        tightening: Tightening::Force {
            force: 6169.41,
            thread_friction: None,
        },
        scatter: 0.25,
        face_friction: 0.2,
        roughness: Roughness::From40To160,
    });
    // 75% of proof, as the design has it.
    let proof = 0.75 * 580.0 * Form::of(joint.screw.thread).stress_area();
    reads(proof, "6169.41");
    joint.loads[0].axial = 100.0;
    for loads in [joint.loads.clone(), Vec::new()] {
        joint.loads = loads;
        let (clamp, _) = clamped(&joint);
        reads(clamp.least - clamp.settling, "-525.26");
        assert_eq!(clamp.left, Ok(0.0));
    }
}

#[test]
fn a_tapped_thread_strips_by_how_much_of_it_is_engaged() {
    let stripping = |engaged: f64| {
        let mut joint = joint_c();
        let End::Tapped { engaged: e, .. } = &mut joint.end else {
            unreachable!()
        };
        *e = len(engaged);
        // It needs no preload, and is all that's said without one.
        joint.preload = None;
        let strength = strength(&joint).unwrap();
        assert_eq!(strength.clamp, None);
        assert_eq!(strength.checks.len(), 1);
        strength.checks[0].clone()
    };
    let short = stripping(8.4);
    assert_eq!(short.check, Checked::Stripping);
    reads(short.limit.clone().unwrap(), "24422.7");
    reads(short.ratio().unwrap(), "0.833914");
    // Two pitches count for nothing, nor less.
    for engaged in [2.5, 1.0, 0.0] {
        assert_eq!(stripping(engaged).limit, Ok(0.0));
        assert_eq!(stripping(engaged).ratio(), Some(0.0));
    }
}

/// Row 16's two fits, at values worked apart from this code to every digit, and each held
/// past where it ends.
#[test]
fn threads_bend_by_the_strength_of_one_over_the_other() {
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} for {b}");
    // The study's joint C, R = 0.526566.
    reads(plate_bends(0.526566), "1.045735");
    close(plate_bends(0.4), 1.055_184);
    close(plate_bends(0.1), 1.055_184);
    close(plate_bends(0.9), 0.919_124);
    close(plate_bends(1.0), 0.897);
    close(plate_bends(3.0), 0.897);
    close(screw_bends(0.5), 0.897);
    close(screw_bends(1.0), 0.897);
    close(screw_bends(1.5), 1.104_331_25);
    close(screw_bends(2.0), 1.1668);
    close(screw_bends(2.2), 1.187);
    close(screw_bends(9.0), 1.187);
}

/// A plate as strong as the screw or stronger, so the screw's thread goes first: 480 over
/// 480, R = 1.404177, worked apart from this code.
#[test]
fn a_screw_weaker_than_its_plate_strips_its_own_thread() {
    let mut joint = joint_c();
    let End::Tapped { shear_strength, .. } = &mut joint.end else {
        unreachable!()
    };
    *shear_strength = Some(480.0);
    let checks = strength(&joint).unwrap().checks;
    let limit = checked(&checks, Checked::Stripping).limit.clone().unwrap();
    reads(limit, "87143.6");
}

#[test]
fn a_ratio_is_judged_as_its_reader_sees_it() {
    let check = |value: f64, limit: f64| Check {
        check: Checked::ScrewProof,
        load: None,
        value: Ok(value),
        limit: Ok(limit),
    };
    // 0.9999996 reads 1; 0.9999994 reads 0.999999.
    let one = check(1_000_000.0, 999_999.6);
    assert_eq!(shown(one.ratio().unwrap()), 1.0);
    assert!(!one.past_limit());
    let under = check(1_000_000.0, 999_999.4);
    assert_eq!(shown(under.ratio().unwrap()), 0.999_999);
    assert!(under.past_limit());
    // A value of nothing has no ratio, even against nothing.
    assert_eq!(check(0.0, 5.0).ratio(), None);
    assert_eq!(check(0.0, 0.0).ratio(), None);
    assert!(!check(0.0, 0.0).past_limit());
    assert_eq!(check(5.0, 0.0).ratio(), Some(0.0));
}

#[test]
fn numbers_are_shown_to_six_figures() {
    for (value, expected) in [
        (21_826.714_3, 21_826.7),
        (3.315_426_9e-6, 3.315_43e-6),
        (0.0, 0.0),
        (-1_148.713_4, -1148.71),
        // Halfway in binary too: to the even digit.
        (1_000_000.5, 1_000_000.0),
        (1_000_005.0, 1_000_000.0),
        (1_000_015.0, 1_000_020.0),
        (9_999_996.0, 10_000_000.0),
    ] {
        assert_eq!(shown(value), expected);
    }
    assert_eq!(shown(-0.0).to_bits(), 0);
}

/// A plate with a hole as wide as the force has spread to has none of itself under it.
#[test]
fn a_hole_wider_than_the_force_has_no_give() {
    let mut joint = joint_b();
    // The force comes to the second plate, from the nut, 16.6594 across.
    joint.plates[1].hole = len(16.65);
    assert!(clamped(&joint).0.plates_give.is_ok());
    joint.plates[1].hole = len(16.67);
    let needs = Needs::from([Missing::Reach(Part::Plate(1))]);
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.plates_give, Err(needs.clone()));
    assert_eq!(clamp.share, Err(needs.clone()));
    assert_eq!(clamp.screw_most, [Err(needs.clone())]);
    // It settles by the rule of thumb, as with a modulus left out.
    assert!(!clamp.settling_counted);
    assert_eq!(clamp.settling, 0.05 * clamp.nominal);
    assert_eq!(checked(&checks, Checked::ScrewProof).value, Err(needs));
    // Nor has a sleeve no wider than the hole.
    let mut joint = joint_c();
    joint.preload().width = len(9.0);
    let needs = Needs::from([Missing::Reach(Part::Plate(0))]);
    assert_eq!(clamped(&joint).0.plates_give, Err(needs));
}

/// Every number a part may leave out.
fn optional(joint: &mut Joint) -> Vec<(Part, Key, &mut Option<f64>)> {
    use Key::{
        ElasticModulus, ProofLoad, ProofStrength, ShearStrength, TensileStrength, ThermalExpansion,
        YieldStrength,
    };
    let screw = &mut joint.screw;
    let mut all = vec![
        (Part::Screw, ProofStrength, &mut screw.proof_strength),
        (Part::Screw, YieldStrength, &mut screw.yield_strength),
        (Part::Screw, TensileStrength, &mut screw.tensile_strength),
        (Part::Screw, ShearStrength, &mut screw.shear_strength),
        (Part::Screw, ElasticModulus, &mut screw.elastic_modulus),
        (Part::Screw, ThermalExpansion, &mut screw.thermal_expansion),
    ];
    let mut washers: Vec<(Part, &mut Washer)> = Vec::new();
    washers.extend(joint.head_washer.as_mut().map(|w| (Part::HeadWasher, w)));
    match &mut joint.end {
        End::Tapped {
            elastic_modulus,
            shear_strength,
            ..
        } => {
            all.push((Part::TappedPlate, ElasticModulus, elastic_modulus));
            all.push((Part::TappedPlate, ShearStrength, shear_strength));
        }
        End::Nut {
            washer,
            proof_load,
            elastic_modulus,
            ..
        } => {
            washers.extend(washer.as_mut().map(|w| (Part::NutWasher, w)));
            all.push((Part::Nut, ProofLoad, proof_load));
            all.push((Part::Nut, ElasticModulus, elastic_modulus));
        }
    }
    for (part, washer) in washers {
        all.push((part, ElasticModulus, &mut washer.elastic_modulus));
        all.push((part, ThermalExpansion, &mut washer.thermal_expansion));
    }
    for (i, plate) in joint.plates.iter_mut().enumerate() {
        let part = Part::Plate(i);
        all.push((part, YieldStrength, &mut plate.yield_strength));
        all.push((part, ElasticModulus, &mut plate.elastic_modulus));
        all.push((part, ThermalExpansion, &mut plate.thermal_expansion));
    }
    all
}

/// Each number left out in turn: what reads it says so by name, and nothing else moves.
#[test]
fn a_number_left_out_is_named_by_what_needs_it() {
    use Checked::{
        HeadPressure, NutPressure, NutProof, ScrewProof, Separation, Slip, Stripping, Tightening,
    };
    let mut b = joint_b();
    b.temperatures = joint_c().temperatures;
    let mut left_out = 0;
    for whole in [b, joint_c()] {
        let (clamp, checks) = clamped(&whole);
        for i in 0..optional(&mut whole.clone()).len() {
            let mut joint = whole.clone();
            let (part, key) = {
                let mut all = optional(&mut joint);
                let (part, key, value) = &mut all[i];
                assert!(value.take().is_some());
                (*part, *key)
            };
            left_out += 1;
            let needs = Needs::from([Missing::Key { part, key }]);
            let (without, checks_without) = clamped(&joint);
            let of_clamp = [
                ScrewProof,
                NutProof,
                HeadPressure,
                NutPressure,
                Separation,
                Slip,
            ];
            let last = Part::Plate(whole.plates.len() - 1);
            let expected: Vec<Checked> = match (part, key) {
                (Part::Screw, Key::ProofStrength) => vec![ScrewProof],
                (Part::Nut, Key::ProofLoad) => vec![NutProof],
                (Part::Screw, Key::YieldStrength) => vec![Tightening],
                (Part::Screw, Key::TensileStrength) => vec![Stripping],
                (_, Key::ShearStrength) => vec![Stripping],
                (Part::Plate(0), Key::YieldStrength) => vec![HeadPressure],
                (part, Key::YieldStrength) if part == last => vec![NutPressure],
                (_, Key::ElasticModulus | Key::ThermalExpansion) => of_clamp.to_vec(),
                other => unreachable!("{other:?}"),
            };
            for check in &checks {
                let found = checked(&checks_without, check.check);
                if expected.contains(&check.check) {
                    assert_eq!(found.ratio(), None);
                    let missing = [&found.value, &found.limit];
                    let named = missing.iter().filter(|k| ***k == Err(needs.clone()));
                    assert_eq!(named.count(), 1, "{part:?} {key:?} {found:?}");
                } else {
                    assert_eq!(found, check, "{part:?} {key:?}");
                }
            }
            let missing = Err(needs.clone());
            let elastic = key == Key::ElasticModulus;
            let of_screw = matches!(part, Part::Screw | Part::Nut | Part::TappedPlate);
            let known = |gone: bool, was: &Known| if gone { missing.clone() } else { was.clone() };
            let expected = Clamp {
                screw_give: known(elastic && of_screw, &clamp.screw_give),
                plates_give: known(elastic && !of_screw, &clamp.plates_give),
                share: known(elastic, &clamp.share),
                settling: if elastic {
                    0.05 * clamp.nominal
                } else {
                    clamp.settling
                },
                settling_counted: !elastic,
                heat: if elastic || key == Key::ThermalExpansion {
                    Some(Err(needs))
                } else {
                    clamp.heat.clone()
                },
                left: known(elastic || key == Key::ThermalExpansion, &clamp.left),
                screw_most: clamp
                    .screw_most
                    .iter()
                    .map(|most| known(elastic || key == Key::ThermalExpansion, most))
                    .collect(),
                ..clamp
            };
            assert_eq!(without, expected, "{part:?} {key:?}");
        }
    }
    // The screw's 6, the nut's 2, the washers' 4, and the plates' 6; and 6, 2, 2, and 3.
    assert_eq!(left_out, 18 + 13);
}

/// C with the plates' modulus left out and no temperatures: 5% of the nominal settles.
#[test]
fn a_joint_whose_plates_give_isnt_known_settles_by_a_twentieth() {
    let mut joint = joint_c();
    joint.temperatures = None;
    joint.plates[0].elastic_modulus = None;
    let (clamp, _) = clamped(&joint);
    reads(clamp.left.unwrap(), "11146.1");
}

/// The share matters to a load the screw feels a part of, and not to one that comes in where
/// the plates meet, nor to one of nothing.
#[test]
fn a_load_the_screw_feels_none_of_needs_no_share() {
    let mut joint = joint_c();
    joint.temperatures = None;
    joint.plates[0].elastic_modulus = None;
    let load = |axial, entry| Load {
        axial,
        shear: 0.0,
        entry,
    };
    joint.loads = vec![load(2000.0, 0.5), load(2000.0, 0.0), load(0.0, 0.5)];
    let (clamp, _) = clamped(&joint);
    assert!(clamp.screw_most[0].is_err());
    assert_eq!(clamp.screw_most[1], Ok(clamp.most));
    assert_eq!(clamp.screw_most[2], Ok(clamp.most));
    joint.loads.clear();
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.screw_most, [Ok(clamp.most)]);
    // With no load, the screw and the plate are judged on the preload, and nothing on a load.
    let order: Vec<_> = checks.iter().map(|c| (c.check.as_str(), c.load)).collect();
    let expected = [
        ("tightening", None),
        ("screw_proof", None),
        ("stripping", None),
        ("head_pressure", None),
    ];
    assert_eq!(order, expected);
}

/// Each load is a case of its own, in its order where two are as near their limit; one of
/// nothing goes last.
#[test]
fn loads_are_judged_one_by_one() {
    let mut joint = joint_c();
    let alone = |axial, shear| {
        let mut joint = joint_c();
        joint.loads = vec![Load {
            axial,
            shear,
            entry: 0.5,
        }];
        clamped(&joint).0
    };
    let load = |axial, shear| Load {
        axial,
        shear,
        entry: 0.5,
    };
    joint.loads = vec![load(0.0, 300.0), load(2000.0, 300.0), load(2000.0, 300.0)];
    let (clamp, checks) = clamped(&joint);
    let expected = [alone(0.0, 300.0), alone(2000.0, 300.0)];
    assert_eq!(clamp.screw_most[0], expected[0].screw_most[0]);
    assert_eq!(clamp.screw_most[1], expected[1].screw_most[0]);
    assert_eq!(clamp.screw_most[2], expected[1].screw_most[0]);
    let of = |check| {
        let of_check = checks.iter().filter(|c| c.check == check);
        of_check.map(|c| c.load).collect::<Vec<_>>()
    };
    assert_eq!(of(Checked::ScrewProof), [Some(1), Some(2), Some(0)]);
    assert_eq!(of(Checked::Separation), [Some(1), Some(2), Some(0)]);
    let last = checks.last().unwrap();
    assert_eq!((last.check, last.load), (Checked::Separation, Some(0)));
    assert_eq!(last.ratio(), None);
}

/// 4/(E·π(a² − h²)) along the way, by slices thin enough: the plates' give with none of the
/// formula's logarithms.
fn integrated(layers: &[Layer], cone: &Cone, two: bool) -> f64 {
    const SLICES: usize = 40_000;
    let grip: f64 = layers.iter().map(|layer| layer.thickness.mm()).sum();
    let slice = grip / SLICES as f64;
    (0..SLICES)
        .map(|i| {
            let at = (i as f64 + 0.5) * slice;
            let from = if two { at.min(grip - at) } else { at };
            let across = (cone.start.mm() + 2.0 * cone.slope * from).min(cone.width.mm());
            let mut end = 0.0;
            let layer = layers
                .iter()
                .find(|layer| {
                    end += layer.thickness.mm();
                    at < end
                })
                .unwrap();
            let hole = layer.hole.mm();
            slice * 4.0 / (layer.elastic_modulus.unwrap() * PI * (across * across - hole * hole))
        })
        .sum()
}

proptest! {
    /// Any layers, any room, by one cone or two: the closed form is the integral.
    #[test]
    fn the_plates_give_is_the_integral_along_the_cone(
        thicknesses in prop::collection::vec((1u32..40, 0u32..200, 1u32..4), 1..6),
        width in 160u32..800,
        slope in 0.2f64..0.7,
        two: bool,
    ) {
        let layers: Vec<Layer> = thicknesses
            .iter()
            .enumerate()
            .map(|(i, &(thickness, hole, modulus))| Layer {
                part: Part::Plate(i),
                thickness: Length::from_nm(i64::from(thickness) * 1_000_000),
                hole: Length::from_nm(8_000_000 + i64::from(hole) * 10_000),
                elastic_modulus: Some(f64::from(modulus) * 70_000.0),
                thermal_expansion: None,
            })
            .collect();
        let cone = Cone {
            start: len(15.0),
            width: Length::from_nm(i64::from(width) * 100_000),
            slope,
        };
        let give = cone.gives(&layers, two).unwrap();
        let by_slices = integrated(&layers, &cone, two);
        prop_assert!((give / by_slices - 1.0).abs() < 2e-4, "{give} and {by_slices}");
    }
}
