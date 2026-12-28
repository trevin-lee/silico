//! The joints docs/study/bolted-joints.md works by hand in its section 3, A to D, the
//! branches docs/design/bolted-joints.md works in its section 4.6, and, from its section 10,
//! loads that tip a joint and plates thin enough to bend. Their expected numbers are theirs,
//! to the figures they show: A and D are published, and all were worked by scripts apart from
//! this code. A test with a number of its own says how that's worked.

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
fn checked(checks: &[Check], kind: CheckKind) -> &Check {
    let mut found = checks.iter().filter(|check| check.kind == kind);
    let only = found.next().unwrap();
    assert!(found.next().is_none(), "one {}", kind.as_str());
    only
}

/// One check's value, limit, and ratio.
#[track_caller]
fn check_reads(checks: &[Check], kind: CheckKind, value: &str, limit: &str, ratio: &str) {
    let check = checked(checks, kind);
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
        head_sunk: Vec::new(),
        head_washer: None,
        plates: vec![plate(2.0), plate(3.0)],
        end: End::Nut {
            seat: len(6.5),
            sunk: Vec::new(),
            washer: None,
            bearing_diameter: len(10.0),
            proof_load: None,
            elastic_modulus: Some(201_000.0),
        },
        preload: Some(Preload {
            width: len(24.0),
            edge: len(12.0),
            tightening,
            scatter: 0.0,
            face_friction: 0.3,
            roughness: Roughness::Under10,
        }),
        loads: vec![Load {
            axial: 1000.0,
            shear: 1000.0,
            entry: 0.5,
            moment: 0.0,
            on: vec![0, 1],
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
        head_sunk: Vec::new(),
        head_washer: Some(washer.clone()),
        plates: vec![plate.clone(), plate],
        end: End::Nut {
            seat: len(11.0),
            sunk: Vec::new(),
            washer: Some(washer),
            bearing_diameter: len(14.6),
            proof_load: Some(60_300.0),
            elastic_modulus: STEEL,
        },
        preload: Some(Preload {
            width: len(40.0),
            edge: len(20.0),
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
            moment: 0.0,
            on: vec![0, 1],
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
        head_sunk: Vec::new(),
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
            wall: len(20.0),
            elastic_modulus: ALUMINIUM,
            shear_strength: Some(180.0),
        },
        preload: Some(Preload {
            width: len(30.0),
            edge: len(15.0),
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
    reads(heat.hot, "179.62");
    reads(heat.cold, "-105.29");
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
    reads(most + heat.hot, "12129.5");
    let (least, heat) = made(13_000.0 - 2000.0, 0.176, 0.296);
    reads(least + heat.cold - 764.69, "4847.8");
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
    let plate = 655.0 * form.plate_turn() * 3.0 * plate_thread_factor(ratio) * nut;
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
    assert_eq!(clamp.under.len(), 1);
    reads(clamp.under[0].screw_most.clone().unwrap(), "42539.4");
    // 40 on 14.6: past 8/3.
    assert!(clamp.width_past_checked);

    check_reads(&checks, CheckKind::Tightening, "881.6", "940", "1.06624");
    check_reads(
        &checks,
        CheckKind::ScrewProof,
        "42539.4",
        "48131.4",
        "1.13145",
    );
    check_reads(&checks, CheckKind::NutProof, "42539.4", "60300", "1.41751");
    check_reads(
        &checks,
        CheckKind::HeadPressure,
        "194.132",
        "355",
        "1.82865",
    );
    check_reads(&checks, CheckKind::NutPressure, "194.132", "355", "1.82865");
    check_reads(&checks, CheckKind::Slip, "2000", "2701.33", "1.35066");
    check_reads(&checks, CheckKind::Separation, "8000", "21506.6", "2.68833");
    let order: Vec<_> = checks.iter().map(|c| (c.kind.as_str(), c.load)).collect();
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
    reads(heat.cold, "-1148.71");
    reads(heat.hot, "1723.07");
    reads(clamp.left.unwrap(), "8380.24");
    reads(clamp.under[0].screw_most.clone().unwrap(), "21826.7");
    // 30 on 12.33.
    assert!(!clamp.width_past_checked);

    check_reads(&checks, CheckKind::Tightening, "665.928", "640", "0.961065");
    check_reads(
        &checks,
        CheckKind::ScrewProof,
        "21826.7",
        "21233",
        "0.972798",
    );
    check_reads(
        &checks,
        CheckKind::Stripping,
        "29286.8",
        "45119.9",
        "1.54062",
    );
    check_reads(
        &checks,
        CheckKind::HeadPressure,
        "158.803",
        "250",
        "1.57427",
    );
    check_reads(&checks, CheckKind::Slip, "300", "957.036", "3.19012");
    check_reads(&checks, CheckKind::Separation, "2000", "8380.24", "4.19012");
    let order: Vec<_> = checks.iter().map(|c| c.kind.as_str()).collect();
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

/// B, pulled up to 33,558 N, so 41,947.5 at the most, clamping `plates`, under one load of
/// `axial` on those at `on`.
fn joint_of(plates: &[f64], on: &[usize], axial: f64) -> Joint {
    let mut joint = joint_b();
    joint.preload().tightening = Tightening::Force {
        force: 33_558.0,
        thread_friction: None,
    };
    let plate = joint.plates[0].clone();
    let plates = plates.iter().map(|&thickness| Plate {
        thickness: len(thickness),
        ..plate.clone()
    });
    joint.plates = plates.collect();
    joint.loads[0].axial = axial;
    joint.loads[0].on = on.to_vec();
    joint
}

/// The plates of `joint` that may bend under its one load, and from what pull.
#[track_caller]
fn pries(joint: &Joint) -> Vec<(usize, f64)> {
    let clamp = clamped(joint).0;
    let [under] = &clamp.under[..] else {
        panic!("one load")
    };
    under
        .may_pry
        .iter()
        .map(|bends| (bends.plate, bends.bends_from))
        .collect()
}

/// A plate as thick as its screw is taken to stay flat. One of 4 under an M10 bends from
/// 41,947.5·4/(5·10), and each plate is judged for itself.
#[test]
fn a_plate_thinner_than_its_screw_may_pry_past_a_part_of_the_preload() {
    let of = |plates: [f64; 2], axial| pries(&joint_of(&plates, &[0, 1], axial));
    assert_eq!(of([12.0, 12.0], 40_000.0), []);
    assert_eq!(of([10.0, 10.0], 40_000.0), []);
    // Exactly as much, and 0.9999997 of it, which is shown as 1, and 0.999997.
    for load in [3355.8, 3355.801] {
        assert_eq!(of([4.0, 4.0], load), []);
    }
    assert_eq!(of([4.0, 4.0], 3355.81), [(0, 3355.8), (1, 3355.8)]);
    assert_eq!(of([9.999999, 9.999999], 8000.0), []);
    let [(0, first), (1, second)] = of([9.999999, 9.999999], 8400.0)[..] else {
        panic!("both")
    };
    reads(first, "8389.499161");
    assert_eq!(first, second);
    assert_eq!(of([4.0, 8.0], 5000.0), [(0, 3355.8)]);
    assert_eq!(of([4.0, 8.0], 7000.0), [(0, 3355.8), (1, 6711.6)]);
    assert_eq!(of([4.0, 20.0], 12_000.0), [(0, 3355.8)]);
    assert_eq!(of([20.0, 4.0], 12_000.0), [(1, 3355.8)]);
}

/// A plate bends from a part of what tightening leaves at the most, 41,947.5·4/50, and not of
/// what heat adds to that: here aluminium plates at 80 °C, which grow more than their screw.
#[test]
fn heat_doesnt_move_what_a_plate_bends_from() {
    let mut joint = joint_of(&[4.0, 4.0], &[0, 1], 3360.0);
    for plate in &mut joint.plates {
        plate.thermal_expansion = Some(23.4);
    }
    joint.temperatures = Some(Temperatures {
        assembly: 20.0,
        least: 20.0,
        most: 80.0,
    });
    let clamp = clamped(&joint).0;
    assert!(clamp.under[0].screw_most.clone().unwrap() > clamp.most);
    assert_eq!(pries(&joint), [(0, 3355.8), (1, 3355.8)]);
}

/// A plate the load isn't on isn't bent by it: a gasket between two others, or a washer
/// plate over them. A tapped plate is never one that pries.
#[test]
fn only_a_plate_the_load_is_on_may_pry() {
    let of = |plates: &[f64], on: &[usize]| -> Vec<usize> {
        let bends = pries(&joint_of(plates, on, 12_000.0));
        bends.into_iter().map(|(plate, _)| plate).collect()
    };
    assert_eq!(of(&[12.0, 4.0, 12.0], &[0, 2]), [0; 0]);
    assert_eq!(of(&[12.0, 4.0, 12.0], &[1, 2]), [1]);
    assert_eq!(of(&[12.0, 4.0, 12.0], &[0, 1]), [1]);
    assert_eq!(of(&[4.0, 12.0, 12.0], &[1, 2]), [0; 0]);
    assert_eq!(of(&[4.0, 12.0, 12.0], &[0, 2]), [0]);
    let tapped = |on: &[usize]| -> Vec<usize> {
        let mut joint = joint_of(&[12.0, 4.0], on, 12_000.0);
        joint.end = joint_c().end;
        let End::Tapped { wall, .. } = &mut joint.end else {
            unreachable!()
        };
        *wall = len(4.0);
        pries(&joint).into_iter().map(|(plate, _)| plate).collect()
    };
    assert_eq!(tapped(&[0]), [0; 0]);
    assert_eq!(tapped(&[1]), [1]);
    assert_eq!(tapped(&[0, 1]), [1]);
}

/// What a seat's sunk in: `(across, depth)` each, going out.
fn recesses(parts: &[(f64, f64)]) -> Vec<Recess> {
    let recess = |&(across, depth): &(f64, f64)| Recess {
        across: len(across),
        depth: len(depth),
    };
    parts.iter().map(recess).collect()
}

/// A plate is as thick as it is round the counterbore, not under the head: 6.4 and 3.6, and
/// 6 between two of 2, against a screw of 10.
#[test]
fn a_counterbore_leaves_its_plate_as_thick() {
    let deep = |depth: f64| recesses(&[(18.0, depth)]);
    let mut joint = joint_of(&[6.4, 12.0], &[0, 1], 12_000.0);
    joint.head_sunk = deep(3.6);
    assert_eq!(pries(&joint), []);
    joint.head_sunk = deep(3.599999);
    let [(0, from)] = pries(&joint)[..] else {
        panic!("the first")
    };
    reads(from, "8389.499161");
    // The first plate's, at the head, is the first's alone: 41,947.5·6.4/50.
    let mut joint = joint_of(&[6.4, 6.4], &[0, 1], 12_000.0);
    joint.head_sunk = deep(3.6);
    assert_eq!(pries(&joint), [(1, 5369.28)]);
    // The second plate's, at the nut, is the second's alone.
    let mut joint = joint_of(&[6.4, 6.4], &[0, 1], 12_000.0);
    joint.end = nut_sunk(joint.end, deep(3.6));
    assert_eq!(pries(&joint), [(0, 5369.28)]);
    let mut joint = joint_of(&[6.0], &[0], 12_000.0);
    joint.head_sunk = deep(2.0);
    joint.end = nut_sunk(joint.end, deep(2.0));
    assert_eq!(pries(&joint), []);
    joint.end = nut_sunk(joint.end, deep(1.999999));
    assert_eq!(pries(&joint).len(), 1);
}

fn nut_sunk(mut end: End, parts: Vec<Recess>) -> End {
    let End::Nut { sunk, .. } = &mut end else {
        unreachable!()
    };
    *sunk = parts;
    end
}

/// How thick the first plate of two is taken to be, and from what part of the most preload it
/// may bend, with `left` under a head bearing 15.33 across, or 14.6 for a nut's, sunk in
/// `parts`: under all of that preload, a plate of 10 or more bends from none.
fn counted(left: f64, parts: &[(f64, f64)], at_nut: bool) -> Option<(f64, f64)> {
    let mut joint = joint_of(&[left, 12.0], &[0, 1], 41_947.5);
    if at_nut {
        joint.plates.reverse();
        joint.end = nut_sunk(joint.end, recesses(parts));
    } else {
        joint.head_sunk = recesses(parts);
    }
    let clamp = clamped(&joint).0;
    match clamp.under[0].may_pry[..] {
        [] => None,
        [bends] => {
            assert_eq!(bends.plate, usize::from(at_nut));
            Some((bends.body.mm(), shown(bends.bends_from / clamp.most)))
        }
        _ => panic!("the other is 12 thick"),
    }
}

/// A recess counts as plate up to 1.5 times as wide as its head bears, 22.995 for 15.33, or as
/// its nut does, 21.9 for 14.6; and with at least 0.4 of the screw's diameter left under it, 4 of
/// 10. Joint B's washers, 20 across, change neither.
#[test]
fn a_recess_counts_as_plate_up_to_a_width_and_over_enough_of_it() {
    assert_eq!(counted(4.0, &[(22.995, 6.0)], false), None);
    assert_eq!(counted(4.0, &[(22.996, 6.0)], false), Some((4.0, 0.08)));
    // 1.5 times the washer.
    assert_eq!(counted(4.0, &[(30.0, 6.0)], false), Some((4.0, 0.08)));
    assert_eq!(
        counted(3.999999, &[(22.995, 6.0)], false),
        Some((3.999999, 0.08))
    );
    assert_eq!(counted(4.0, &[(21.9, 6.0)], true), None);
    assert_eq!(counted(4.0, &[(21.900001, 6.0)], true), Some((4.0, 0.08)));
    assert_eq!(
        counted(3.999999, &[(21.9, 6.0)], true),
        Some((3.999999, 0.08))
    );
    // Going out, each part whole or not at all, to the first too wide: none past that counts,
    // though it's narrower.
    let parts = [(18.0, 5.0), (30.0, 5.0)];
    assert_eq!(counted(4.0, &parts, false), Some((9.0, 0.18)));
    let parts = [(18.0, 3.0), (20.0, 1.0), (22.996, 0.5), (18.0, 9.0)];
    assert_eq!(counted(4.0, &parts, false), Some((8.0, 0.16)));
    assert_eq!(counted(4.0, &[(18.0, 3.0), (22.995, 3.0)], false), None);
    // Of the screw's own diameter: 8 under an M20. 41,947.5·5/(5·20).
    let coarse = |left: f64, depth: f64| {
        let mut joint = joint_of(&[left, 30.0], &[0, 1], 41_947.5);
        joint.screw.thread.diameter = len(20.0);
        joint.head_sunk = recesses(&[(18.0, depth)]);
        pries(&joint)
    };
    assert_eq!(coarse(8.0, 12.0), []);
    assert_eq!(coarse(7.999999, 12.000001).len(), 1);
    assert_eq!(coarse(5.0, 20.0), [(0, 2097.375)]);
}

/// The counterbored plates CalculiX ran under an M10's head
/// (docs/study/simulation-bolted-joint.md): what's
/// left, how wide the recess is, and how deep. Each whose screw came out over its most here is
/// said to bend from a twentieth of the preload or less, where the least load it was over at was
/// all of it.
#[test]
fn a_counterbore_that_put_more_on_the_screw_is_said_to_bend() {
    let of = |left, across, thick: f64| counted(left, &[(across, thick - left)], false);
    assert_eq!(of(4.0, 22.995, 10.0), None);
    assert_eq!(of(4.0, 22.995, 15.0), None);
    assert_eq!(of(6.4, 18.0, 15.0), None);
    assert_eq!(of(2.5, 22.995, 15.0), Some((2.5, 0.05)));
    assert_eq!(of(1.5, 18.0, 15.0), Some((1.5, 0.03)));
    assert_eq!(of(2.5, 18.0, 10.0), Some((2.5, 0.05)));
    assert_eq!(of(2.5, 18.0, 15.0), Some((2.5, 0.05)));
}

/// A check under a load that pulls on a plate with a counterbore counted in it says so, and no
/// other does: not a load across it, nor one on other plates, nor a recess that isn't counted.
#[test]
fn a_check_says_where_a_counterbores_depth_is_counted() {
    let whole = |joint: &Joint| -> Vec<bool> {
        let checks = clamped(joint).1;
        let of_loads = checks.iter().filter(|check| check.load.is_some());
        let says = |check: &Check| check.assumes.contains(&Assumes::CounterboreWhole);
        let mut said: Vec<_> = of_loads.map(|check| (check.load, says(check))).collect();
        said.sort_unstable();
        // Every check of a load says the same.
        said.dedup();
        said.into_iter().map(|(_, says)| says).collect()
    };
    let mut joint = joint_of(&[4.0, 12.0, 12.0], &[0, 2], 8000.0);
    joint.head_sunk = recesses(&[(18.0, 8.0)]);
    let load = joint.loads[0].clone();
    let across = Load {
        axial: 0.0,
        ..load.clone()
    };
    let other = Load {
        on: vec![1, 2],
        ..load.clone()
    };
    let tips = Load {
        axial: 0.0,
        moment: 36_000.0,
        ..load.clone()
    };
    joint.loads = vec![load, across, other, tips];
    assert_eq!(whole(&joint), [true, false, false, true]);
    // And of one that may bend all the same, 9 thick: from 41,947.5·9/50, under 8,000.
    joint.head_sunk = recesses(&[(18.0, 5.0)]);
    assert_eq!(clamped(&joint).0.under[0].may_pry.len(), 1);
    assert_eq!(whole(&joint), [true, false, false, true]);
    joint.head_sunk = recesses(&[(23.0, 8.0)]);
    assert_eq!(whole(&joint), [false; 4]);
    joint.end = nut_sunk(joint.end, recesses(&[(18.0, 8.0)]));
    assert_eq!(whole(&joint), [true, false, true, true]);
    // It's after the plates that are taken to stay flat, and before a guess at settling.
    joint.plates[0].elastic_modulus = None;
    let checks = clamped(&joint).1;
    let separation = checks
        .iter()
        .find(|check| (check.kind, check.load) == (CheckKind::Separation, Some(0)));
    let said = separation.unwrap().assumes.iter().map(|a| a.as_str());
    let expected = [
        "no_moment",
        "plates_flat",
        "counterbore_whole",
        "settling_guessed",
    ];
    assert_eq!(said.collect::<Vec<_>>(), expected);
}

/// Whether a plate may bend turns on the pull alone: not on where along the screw it comes
/// in, nor on whether the screw's force is known, nor on parting; and a load across the
/// screw bends none.
#[test]
fn what_may_pry_is_said_whatever_else_is_known() {
    let mut joint = joint_of(&[4.0, 4.0], &[0, 1], 12_000.0);
    let load = |axial, entry| Load {
        axial,
        entry,
        ..joint_of(&[4.0, 4.0], &[0, 1], 0.0).loads[0].clone()
    };
    joint.loads = vec![load(12_000.0, 0.0), load(0.0, 0.5), load(12_000.0, 1.0)];
    let bent = |joint: &Joint| -> Vec<usize> {
        let clamp = clamped(joint).0;
        let plates = clamp.under.iter().map(|under| under.may_pry.len());
        plates.collect()
    };
    assert_eq!(bent(&joint), [2, 0, 2]);
    joint.plates[1].elastic_modulus = None;
    assert!(clamped(&joint).0.under[2].screw_most.is_err());
    assert_eq!(bent(&joint), [2, 0, 2]);
    joint.loads.clear();
    assert_eq!(bent(&joint), [0]);
    // 3,750 at the most, under the load.
    let mut parted = joint_of(&[4.0, 4.0], &[0, 1], 5000.0);
    parted.preload().tightening = Tightening::Force {
        force: 3000.0,
        thread_friction: None,
    };
    assert_eq!(pries(&parted), [(0, 300.0), (1, 300.0)]);
    assert_eq!(clamped(&parted).0.under[0].screw_most, Ok(5000.0));
}

/// A load of nothing bends no plate, one of −0 too, which a joint may hold: what a plate bends
/// from, over that, is −∞, and so under 1.
#[test]
fn a_load_of_minus_nothing_bends_no_plate() {
    let mut joint = joint_of(&[4.0, 4.0], &[0, 1], -0.0);
    joint.loads[0].moment = -0.0;
    assert_eq!(pries(&joint), []);
}

/// A load that tips the joint levers about where the plates' far side presses: as far out as
/// the plates reach, or 1.5 of their thickness where that's nearer. 18 for plates of 12.
#[test]
fn a_load_that_tips_the_joint_pulls_by_its_moment_over_the_heel() {
    let pull = |joint: &Joint| clamped(joint).0.under[0].pull;
    let heel = |joint: &Joint| clamped(joint).0.under[0].heel.unwrap();
    // N·m, beside 2,000 N along the screw.
    let of = |plates: &[f64], on: &[usize], moment: f64, edge| {
        let mut joint = joint_of(plates, on, 2000.0);
        joint.loads[0].moment = 1000.0 * moment;
        joint.preload().edge = len(edge);
        joint
    };
    assert_eq!(pull(&of(&[12.0, 12.0], &[0, 1], 0.0, 20.0)), 2000.0);
    assert_eq!(pull(&of(&[12.0, 12.0], &[0, 1], 36.0, 20.0)), 4000.0);
    assert_eq!(pull(&of(&[12.0, 12.0], &[0, 1], 72.0, 200.0)), 6000.0);
    assert_eq!(heel(&of(&[12.0, 12.0], &[0, 1], 0.0, 200.0)), 18.0);
    // The edge is nearer, however wide the plates that are clamped are, 40 here: the way is
    // to the tapped plate's too.
    assert_eq!(heel(&of(&[12.0, 12.0], &[0, 1], 0.0, 17.999999)), 17.999999);
    assert_eq!(pull(&of(&[12.0, 12.0], &[0, 1], 48.0, 12.0)), 6000.0);
    assert_eq!(pull(&of(&[12.0, 12.0], &[0, 1], 48.0, 8.0)), 8000.0);
    // Screws 20 apart leave the force 20 to spread in, and the plates press past them.
    let mut close = of(&[12.0, 12.0], &[0, 1], 36.0, 20.0);
    close.preload().width = len(20.0);
    assert_eq!(pull(&close), 4000.0);
    // The thinnest of those it's on: 12 for a plate of 8, whichever it is, and not one
    // between them.
    assert_eq!(
        heel(&of(&[12.0, 9.999999], &[0, 1], 0.0, 200.0)),
        14.9999985
    );
    assert_eq!(pull(&of(&[12.0, 8.0], &[0, 1], 24.0, 20.0)), 4000.0);
    assert_eq!(pull(&of(&[8.0, 12.0], &[0, 1], 24.0, 20.0)), 4000.0);
    assert_eq!(pull(&of(&[12.0, 4.0, 12.0], &[0, 2], 36.0, 20.0)), 4000.0);
    assert_eq!(pull(&of(&[12.0, 4.0, 12.0], &[1, 2], 12.0, 20.0)), 4000.0);
    // As thick as it is round the counterbore: 6.4 and 5.6. Of one too wide, 6 and none: 9.
    let mut sunk = of(&[6.4, 12.0], &[0, 1], 36.0, 20.0);
    sunk.head_sunk = recesses(&[(18.0, 5.6)]);
    assert_eq!(pull(&sunk), 4000.0);
    let mut wide = of(&[6.0, 12.0], &[0, 1], 36.0, 20.0);
    wide.head_sunk = recesses(&[(23.0, 6.0)]);
    assert_eq!(pull(&wide), 6000.0);
    // The tapped plate, as thick as its wall is long, counts where the load pulls the other
    // off it.
    let tapped = |plates: &[f64], on: &[usize], moment, long| {
        let mut joint = of(plates, on, moment, 20.0);
        joint.end = joint_c().end;
        let End::Tapped { wall, .. } = &mut joint.end else {
            unreachable!()
        };
        *wall = len(long);
        pull(&joint)
    };
    assert_eq!(tapped(&[12.0], &[0], 24.0, 4.0), 6000.0);
    assert_eq!(tapped(&[12.0], &[0], 36.0, 12.0), 4000.0);
    assert_eq!(tapped(&[12.0], &[0], 36.0, 30.0), 4000.0);
    assert_eq!(tapped(&[12.0, 12.0], &[0, 1], 36.0, 4.0), 4000.0);
}

/// Each load is judged on the plates it pulls apart: 36 N·m over the outer two's heel of 18,
/// and over the 6 of the thin one between them.
#[test]
fn each_load_levers_on_its_own_plates() {
    let mut joint = joint_of(&[12.0, 4.0, 12.0], &[0, 2], 2000.0);
    joint.loads[0].moment = 36_000.0;
    let second = Load {
        on: vec![1, 2],
        ..joint.loads[0].clone()
    };
    joint.loads.push(second);
    let of_load = |under: &Under| {
        let bent = under.may_pry.iter().map(|bends| bends.plate).collect();
        (under.load, under.heel, under.pull, bent)
    };
    let under: Vec<_> = clamped(&joint).0.under.iter().map(of_load).collect();
    let expected = [
        (Some(0), Some(18.0), 4000.0, vec![]),
        (Some(1), Some(6.0), 8000.0, vec![1]),
    ];
    assert_eq!(under, expected);
}

/// B's 8,000 N with what acting 18 off the axis tips it by, over a heel of 18: 16,000 on the
/// screw's axis, which its force and separation read. Slip reads the load, as before. B's
/// numbers in 40 digits, by a script of the study's formulas alone: 21,506.64621 left, so
/// 1.344165388 of the pull; and at the most 41,947.51819 + 0.1479747572·(0.5·8,000 + 8,000),
/// what the moment pulls taken whole.
#[test]
fn a_moment_loads_the_screw_and_not_the_plates() {
    let mut joint = joint_b();
    joint.loads[0].moment = 144_000.0;
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.under[0].pull, 16_000.0);
    reads(clamp.under[0].screw_most.clone().unwrap(), "43723.2");
    check_reads(
        &checks,
        CheckKind::Separation,
        "16000",
        "21506.6",
        "1.34417",
    );
    check_reads(&checks, CheckKind::Slip, "2000", "2701.33", "1.35066");
    // An entry of 1 is the share of the 4,000 more that comes in, and 0 of as much less.
    for (entry, most) in [(1.0, "44315.1"), (0.0, "43131.3")] {
        joint.loads[0].entry = entry;
        reads(clamped(&joint).0.under[0].screw_most.clone().unwrap(), most);
    }
    // Past parting, 3,750 at the most, the screw has all of the pull.
    let mut parted = joint_of(&[12.0, 12.0], &[0, 1], 5000.0);
    parted.loads[0].moment = 90_000.0;
    parted.preload().tightening = Tightening::Force {
        force: 3000.0,
        thread_friction: None,
    };
    assert_eq!(clamped(&parted).0.under[0].screw_most, Ok(10_000.0));
    // A thin plate's flag reads it too, over a heel of 6: 1,200 is under 4 mm's 3,355.8, and
    // 1,200 and 14,400/6 isn't.
    let mut thin = joint_of(&[4.0, 4.0], &[0, 1], 1200.0);
    assert_eq!(pries(&thin), []);
    thin.loads[0].moment = 14_400.0;
    assert_eq!(clamped(&thin).0.under[0].pull, 3600.0);
    assert_eq!(pries(&thin), [(0, 3355.8), (1, 3355.8)]);
}

/// A shelf on B: 2,000 N across the screw, hung 200 out from the faces that meet, and nothing
/// along it. By statics alone the heel, 18 out, holds the screw at 400,000/18, more than the
/// 21,506.64621 left: it opens, though it wouldn't slip, 0.2·21,506.64621 against 2,000. The
/// screw has 41,947.51819 + 0.1479747572·22,222.2 = 45,235.8461 of its 830·57.98959690, at
/// whichever `entry`, there being nothing along it to come in anywhere.
#[test]
fn a_load_hung_out_from_the_plates_opens_them() {
    let mut joint = joint_b();
    joint.loads[0].axial = 0.0;
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.under[0].pull, 0.0);
    let separation = checked(&checks, CheckKind::Separation);
    assert_eq!(separation.ratio(), None);
    assert_eq!(separation.assumes, [Assumes::NoMoment]);
    joint.loads[0].moment = 400_000.0;
    let (clamp, checks) = clamped(&joint);
    reads(clamp.under[0].pull, "22222.2222222");
    check_reads(
        &checks,
        CheckKind::Separation,
        "22222.2",
        "21506.6",
        "0.967799",
    );
    assert!(checked(&checks, CheckKind::Separation).past_limit());
    check_reads(&checks, CheckKind::Slip, "2000", "4301.33", "2.15066");
    check_reads(
        &checks,
        CheckKind::ScrewProof,
        "45235.8",
        "48131.4",
        "1.06401",
    );
    for entry in [0.0, 1.0] {
        joint.loads[0].entry = entry;
        assert_eq!(clamped(&joint).0.under, clamp.under);
    }
}

/// Two plates of 10 at 42,000 N ± 5%, 2,000 N across and 495 N·m, so 33,000 over a heel of
/// 15: past the screw's proof, wherever a load along it would come in. The share is 10 mm
/// plates' by the same script, 0.1548477719, so 44,100 + 5,109.9765 against 48,131.36543.
#[test]
fn a_load_that_only_tips_loads_the_screw_at_any_entry() {
    let mut joint = joint_of(&[10.0, 10.0], &[0, 1], 0.0);
    joint.loads[0].moment = 495_000.0;
    joint.preload().scatter = 0.05;
    joint.preload().tightening = Tightening::Force {
        force: 42_000.0,
        thread_friction: None,
    };
    for entry in [0.0, 0.5, 1.0] {
        joint.loads[0].entry = entry;
        let (clamp, checks) = clamped(&joint);
        assert_eq!(clamp.under[0].pull, 33_000.0);
        check_reads(
            &checks,
            CheckKind::ScrewProof,
            "49210.0",
            "48131.4",
            "0.978081",
        );
        assert!(checked(&checks, CheckKind::ScrewProof).past_limit());
    }
}

/// Two M10s side by side, 16,000 N hung 36 in front of both: each has half of it and half of
/// what it tips by, 288 N·m, so 24,000 over its heel of 18, and 21,506.64621 left.
#[test]
fn screws_side_by_side_each_take_their_part_of_the_moment() {
    let mut joint = joint_b();
    joint.loads[0].moment = 288_000.0;
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.under[0].pull, 24_000.0);
    check_reads(
        &checks,
        CheckKind::Separation,
        "24000",
        "21506.6",
        "0.896110",
    );
}

/// Each check says what of its load it takes for granted, wherever there's a force: slip that
/// nothing turns the plates, if there's a force across to do it, and that they stay flat; and
/// tightening, the thread, and a check of no load, nothing.
#[test]
fn a_check_says_what_it_assumes() {
    let said = |joint: &Joint| -> Vec<(&str, Option<usize>, Vec<&str>)> {
        let (_, mut checks) = clamped(joint);
        checks.sort_by_key(|check| (check.load, check.kind));
        let said = checks.iter().map(|check| {
            let assumes = check.assumes.iter().map(|a| a.as_str()).collect();
            (check.kind.as_str(), check.load, assumes)
        });
        said.collect()
    };
    let (untipped, untwisted, flat) = ("no_moment", "no_twist", "plates_flat");
    // Along, across, and how hard it tips: what the screw's checks say, and what slip does.
    let cases: [([f64; 3], Vec<&str>, Vec<&str>); 7] = [
        (
            [8000.0, 2000.0, 0.0],
            vec![untipped, flat],
            vec![untwisted, flat],
        ),
        ([8000.0, 0.0, 0.0], vec![untipped, flat], vec![flat]),
        ([8000.0, 2000.0, 1000.0], vec![flat], vec![untwisted, flat]),
        ([0.0, 2000.0, 0.0], vec![untipped], vec![untwisted]),
        ([0.0, 0.0, 36_000.0], vec![flat], vec![flat]),
        ([0.0, 0.0, 0.0], vec![], vec![]),
        ([0.0, 2000.0, 1000.0], vec![flat], vec![untwisted, flat]),
    ];
    let mut joint = joint_b();
    let load = joint.loads[0].clone();
    let loads = cases.iter().map(|&([axial, shear, moment], ..)| Load {
        axial,
        shear,
        moment,
        ..load.clone()
    });
    joint.loads = loads.collect();
    let mut expected = vec![("tightening", None, vec![])];
    for (place, (_, of_screw, of_slip)) in cases.iter().enumerate() {
        for kind in [
            "screw_proof",
            "nut_proof",
            "separation",
            "slip",
            "head_pressure",
            "nut_pressure",
        ] {
            let assumes = if kind == "slip" { of_slip } else { of_screw };
            expected.push((kind, Some(place), assumes.clone()));
        }
    }
    assert_eq!(said(&joint), expected);
    assert_eq!(clamped(&joint).0.under[4].pull, 2000.0);
    // C has a thread to strip, and here no load.
    let mut bare = joint_c();
    bare.loads.clear();
    let (clamp, _) = clamped(&bare);
    let [under] = &clamp.under[..] else {
        panic!("no load is one case")
    };
    assert_eq!((under.load, under.heel, under.pull), (None, None, 0.0));
    // The preload's most, 19,903.7, and the 1,723.07 that heat adds.
    reads(under.screw_most.clone().unwrap(), "21626.8");
    assert!(said(&bare).iter().all(|(_, _, assumes)| assumes.is_empty()));
}

/// With no preload nothing says what a load does, so each check it'd have wants one, and only
/// the thread is judged: C's 100,000 N on a screw that breaks at 29,286.8 is no pass.
#[test]
fn a_load_with_no_preload_has_checks_that_want_one() {
    let said = |joint: &Joint| {
        let strength = strength(joint).unwrap();
        assert_eq!(strength.clamp, None);
        let checks = strength.checks.into_iter();
        let (known, wanting): (Vec<_>, Vec<_>) = checks.partition(|check| check.value.is_ok());
        for check in &wanting {
            let preload = Needs::from([Missing::Preload]);
            assert_eq!(
                (&check.value, &check.limit),
                (&Err(preload.clone()), &Err(preload))
            );
            assert_eq!((&check.assumes[..], check.past_limit()), (&[][..], false));
        }
        let named = |checks: Vec<Check>| -> Vec<(&str, Option<usize>)> {
            let named = checks.iter().map(|check| (check.kind.as_str(), check.load));
            named.collect()
        };
        (named(known), named(wanting))
    };
    let mut joint = joint_c();
    joint.preload = None;
    joint.loads[0].axial = 100_000.0;
    let stripping = vec![("stripping", None)];
    let wanting = ["screw_proof", "separation", "slip", "head_pressure"];
    let wanting: Vec<_> = wanting.iter().map(|kind| (*kind, Some(0))).collect();
    assert_eq!(said(&joint), (stripping.clone(), wanting));
    joint.loads.clear();
    assert_eq!(said(&joint), (stripping, vec![]));
    // A nut has two more, and each load all six, in the checks' order and then the loads'.
    let mut joint = joint_b();
    joint.preload = None;
    joint.loads.push(joint.loads[0].clone());
    let kinds = [
        "screw_proof",
        "nut_proof",
        "separation",
        "slip",
        "head_pressure",
        "nut_pressure",
    ];
    let wanting = kinds
        .iter()
        .flat_map(|kind| [(*kind, Some(0)), (*kind, Some(1))]);
    assert_eq!(said(&joint), (vec![], wanting.collect()));
    // They're the ones it would have with a preload.
    for with in [joint_b(), joint_c()] {
        let of_loads = |checks: Vec<Check>| -> Vec<_> {
            let of_loads = checks.iter().filter(|check| check.load.is_some());
            let mut kinds: Vec<_> = of_loads.map(|check| (check.kind, check.load)).collect();
            kinds.sort();
            kinds
        };
        let without = Joint {
            preload: None,
            ..with.clone()
        };
        let [with, without] = [with, without].map(|joint| strength(&joint).unwrap().checks);
        assert_eq!(of_loads(without), of_loads(with));
    }
}

/// Where a modulus is missing 5% settles, more than which every joint worked loses, so what's
/// judged against what's left says so: B's 25,168.5 less 1,677.9 against 22,500, a ratio of
/// 1.04403, where the 3,661.86 it loses would leave 0.956. What reads no settling doesn't.
#[test]
fn a_check_of_whats_left_says_its_settling_is_guessed() {
    let mut joint = joint_b();
    joint.loads[0].axial = 22_500.0;
    let guessed = |joint: &Joint| -> Vec<&str> {
        let checks = clamped(joint).1;
        let mut guessed: Vec<_> = checks
            .iter()
            .filter(|check| check.assumes.contains(&Assumes::SettlingGuessed))
            .map(|check| check.kind)
            .collect();
        guessed.sort();
        guessed.into_iter().map(CheckKind::as_str).collect()
    };
    assert_eq!(guessed(&joint), [""; 0]);
    joint.plates[0].elastic_modulus = None;
    assert_eq!(guessed(&joint), ["separation", "slip"]);
    let checks = clamped(&joint).1;
    reads(
        checked(&checks, CheckKind::Separation).ratio().unwrap(),
        "1.04403",
    );
    let assumes: Vec<_> = checked(&checks, CheckKind::Separation)
        .assumes
        .iter()
        .collect();
    let expected = [
        Assumes::NoMoment,
        Assumes::PlatesFlat,
        Assumes::SettlingGuessed,
    ];
    assert_eq!(assumes, expected.iter().collect::<Vec<_>>());
    // What a moment alone pulls is judged against it too, and a load across alone isn't.
    let mut hung = joint.clone();
    hung.loads[0].axial = 0.0;
    hung.loads[0].moment = 144_000.0;
    assert_eq!(guessed(&hung), ["separation", "slip"]);
    hung.loads[0].shear = 0.0;
    assert_eq!(guessed(&hung), ["separation"]);
    hung.loads[0].moment = 0.0;
    hung.loads[0].shear = 2000.0;
    assert_eq!(guessed(&hung), ["slip"]);
    // Nothing across it is nothing to slip, and nothing left known is nothing to qualify.
    joint.loads[0].shear = 0.0;
    assert_eq!(guessed(&joint), ["separation"]);
    joint.temperatures = Some(Temperatures {
        assembly: 20.0,
        least: 0.0,
        most: 20.0,
    });
    assert_eq!(guessed(&joint), [""; 0]);
}

/// The widest joint these formulas have been checked against is 100 on 37.5, 8/3 exactly
/// ([wileman]), and isn't past itself.
#[test]
fn the_widest_joint_checked_is_not_past_what_was_checked() {
    let mut joint = joint_c();
    joint.preload().width = len(32.88); // 12.33 × 8/3
    assert!(!clamped(&joint).0.width_past_checked);
    joint.preload().width = Length::from_nm(32_880_001);
    assert!(clamped(&joint).0.width_past_checked);
}

/// The nut presses on π/4·(14.6² − 10.5²), and the head still on its washer's ring.
#[test]
fn a_nut_with_no_washer_presses_on_its_own_ring() {
    let mut joint = joint_b();
    let End::Nut { seat, washer, .. } = &mut joint.end else {
        unreachable!()
    };
    *seat = len(10.5);
    *washer = None;
    let (clamp, checks) = clamped(&joint);
    let most = clamp.under[0].screw_most.clone().unwrap();
    let over = |kind| most / checked(&checks, kind).value.clone().unwrap();
    reads(over(CheckKind::NutPressure), "80.825");
    reads(over(CheckKind::HeadPressure), "219.126");
}

/// B turned end for end: the same plates, squeezed the same.
#[test]
fn the_force_starts_from_a_head_narrower_than_the_nut() {
    let mut joint = joint_b();
    let End::Nut {
        bearing_diameter, ..
    } = &mut joint.end
    else {
        unreachable!()
    };
    std::mem::swap(bearing_diameter, &mut joint.screw.bearing_diameter);
    reads(clamped(&joint).0.plates_give.unwrap(), "6.06145e-7");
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
    reads(clamp.under[0].screw_most.clone().unwrap(), "20103.6");
    let ratio = |check| checked(&checks, check).ratio().unwrap();
    reads(ratio(CheckKind::ScrewProof), "1.05618");
    reads(ratio(CheckKind::Separation), "4.76448");
    reads(ratio(CheckKind::Slip), "3.76448");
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
    check_reads(&checks, CheckKind::Tightening, "543.691", "640", "1.17714");
    // Turned to the same force, its thread's friction twists it as the torque's does.
    joint.preload().tightening = Tightening::Force {
        force: 15_923.0,
        thread_friction: Some(0.12),
    };
    let (_, checks) = clamped(&joint);
    reads(
        checked(&checks, CheckKind::Tightening).ratio().unwrap(),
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
    let pressure = checked(&checks, CheckKind::HeadPressure);
    let most = clamp.under[0].screw_most.clone().unwrap();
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

/// A joint may have lengths at which VDI's fit rounds to exactly 0. These were found by a
/// search: 0.362 + 0.032·ln(1/399,979/2) is −0.0729540642, and 0.153·ln(644,346.09384/399,979)
/// as much above 0. The force then goes straight, a sleeve 399,979 across about a hole of
/// 99,979: 4 × 1/(210,000·π × 300,000 × 499,958), from the difference and the sum of the two.
#[test]
fn a_force_that_spreads_by_exactly_nothing_goes_straight() {
    let plate = Layer {
        part: Part::Plate(0),
        thickness: len(1.0),
        hole: len(99_979.0),
        elastic_modulus: STEEL,
        thermal_expansion: None,
    };
    let width = Length::from_nm(644_346_093_840);
    let cone = Cone::vdi(1_000_000, len(399_979.0), width, true);
    assert_eq!(cone.slope, 0.0);
    reads(cone.gives(&[plate], true).unwrap(), "4.04237e-17");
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
        // What tips the joint slides nothing.
        for moment in [0.0, 1000.0] {
            joint.loads[0].moment = moment;
            let (clamp, _) = clamped(&joint);
            reads(clamp.settling, settling);
            reads(clamp.left.unwrap(), left);
        }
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
    reads(heat.cold, "1274.33");
    reads(heat.hot, "-1911.50");
    reads(clamp.left.unwrap(), "19843.6");
    reads(clamp.under[0].screw_most.clone().unwrap(), "43773.6");
}

/// Used only warmer than it was put together, a joint in aluminium only gains, so it keeps
/// what it does with no temperatures; and only colder, it only loses.
#[test]
fn heat_on_one_side_of_the_assembly_only_gains_or_only_loses() {
    let at = |least, most| {
        let mut joint = joint_c();
        joint.temperatures = Some(Temperatures {
            assembly: 20.0,
            least,
            most,
        });
        clamped(&joint).0
    };
    let warm = at(60.0, 80.0);
    reads(warm.left.unwrap(), "9528.96");
    reads(warm.under[0].screw_most.clone().unwrap(), "21826.7");
    // 9,528.96 less twice 1,148.71, as −60 is twice as far as −20.
    let cold = at(-60.0, -20.0);
    reads(cold.left.unwrap(), "7231.53");
    reads(cold.under[0].screw_most.clone().unwrap(), "20103.6");
}

/// Exactly nothing, though the layers' lengths don't add up exactly in floats.
#[test]
fn a_joint_of_one_metal_gains_nothing_from_heat() {
    let mut joint = joint_b();
    joint.plates[0].thickness = len(12.3);
    joint.plates[1].thickness = len(0.7);
    for (least, most) in [(-20.0, 80.0), (-60.0, -20.0), (60.0, 80.0)] {
        joint.temperatures = Some(Temperatures {
            assembly: 20.0,
            least,
            most,
        });
        let heat = clamped(&joint).0.heat.unwrap().unwrap();
        // To the bit: not −0.
        assert_eq!(heat.cold.to_bits(), 0);
        assert_eq!(heat.hot.to_bits(), 0);
    }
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
    assert_eq!(clamp.under[0].screw_most, Ok(5000.0));
    for check in [CheckKind::Separation, CheckKind::Slip] {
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
        sunk: Vec::new(),
        washer: Some(washer),
        bearing_diameter: len(6.9),
        proof_load: None,
        elastic_modulus: STEEL,
    };
    joint.preload = Some(Preload {
        width: len(20.0),
        edge: len(10.0),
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
        // It needs no preload and no load, and is all that's said without them.
        joint.preload = None;
        joint.loads.clear();
        let strength = strength(&joint).unwrap();
        assert_eq!(strength.clamp, None);
        assert_eq!(strength.checks.len(), 1);
        strength.checks[0].clone()
    };
    let short = stripping(8.4);
    assert_eq!(short.kind, CheckKind::Stripping);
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
    reads(plate_thread_factor(0.526566), "1.045735");
    close(plate_thread_factor(0.4), 1.055_184);
    close(plate_thread_factor(0.1), 1.055_184);
    close(plate_thread_factor(0.9), 0.919_124);
    close(plate_thread_factor(1.0), 0.897);
    close(plate_thread_factor(3.0), 0.897);
    close(screw_thread_factor(0.5), 0.897);
    close(screw_thread_factor(1.0), 0.897);
    close(screw_thread_factor(1.5), 1.104_331_25);
    close(screw_thread_factor(2.0), 1.1668);
    close(screw_thread_factor(2.2), 1.187);
    close(screw_thread_factor(9.0), 1.187);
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
    let limit = checked(&checks, CheckKind::Stripping)
        .limit
        .clone()
        .unwrap();
    reads(limit, "87143.6");
}

#[test]
fn a_ratio_is_judged_as_its_reader_sees_it() {
    let check = |value: f64, limit: f64| Check {
        kind: CheckKind::ScrewProof,
        load: None,
        value: Ok(value),
        limit: Ok(limit),
        assumes: Vec::new(),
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
    let reach = |plate, width| Missing::Reach {
        part: Part::Plate(plate),
        width: Length::from_nm(width),
    };
    // The force comes to the second plate, from the nut, 16.6594376… across.
    joint.plates[1].hole = Length::from_nm(16_659_437);
    assert!(clamped(&joint).0.plates_give.is_ok());
    joint.plates[1].hole = Length::from_nm(16_659_438);
    let needs = Needs::from([reach(1, 16_659_438)]);
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.plates_give, Err(needs.clone()));
    assert_eq!(clamp.share, Err(needs.clone()));
    assert_eq!(clamp.under[0].screw_most, Err(needs.clone()));
    // It settles by the rule of thumb, as with a modulus left out.
    assert!(!clamp.settling_counted);
    assert_eq!(clamp.settling, 0.05 * clamp.nominal);
    assert_eq!(
        checked(&checks, CheckKind::ScrewProof).value,
        Err(needs.clone())
    );
    // Wider than the force is halfway, 29.016…, where the head's half of it ends and this
    // plate starts: still only the nut's comes to it.
    joint.plates[1].hole = len(30.0);
    assert_eq!(clamped(&joint).0.plates_give, Err(needs));
    // Nor has a sleeve no wider than the hole.
    let mut joint = joint_c();
    joint.preload().width = len(9.0);
    let sleeve = reach(0, 9_000_000);
    let needs = Needs::from([sleeve]);
    assert_eq!(clamped(&joint).0.plates_give, Err(needs));
    // It needs its modulus as well as a narrower hole, and says both.
    joint.plates[0].elastic_modulus = None;
    let modulus = Missing::Key {
        part: Part::Plate(0),
        key: Key::ElasticModulus,
    };
    let needs = Needs::from([sleeve, modulus]);
    assert_eq!(clamped(&joint).0.plates_give, Err(needs));
    // One plate, with a washer at the head alone: each end's force comes to it, 16.5707148…
    // across from the head and 14.6 from the nut.
    let mut joint = joint_b();
    joint.plates.truncate(1);
    joint.loads[0].on = vec![0];
    joint.plates[0].hole = len(17.0);
    let End::Nut { washer, .. } = &mut joint.end else {
        unreachable!()
    };
    *washer = None;
    let needs = Needs::from([reach(0, 16_570_715), reach(0, 14_600_000)]);
    assert_eq!(clamped(&joint).0.plates_give, Err(needs));
}

/// Nor has one as wide as the plates, where the force has just come to be: from 13.2 to 20, 6.8
/// more, in the first plate's 8.5 at 2 × 0.4 for each millimetre. Rounded, 0.8 × 8.5 is a hair
/// over 6.8, but the force is no wider than the plates.
#[test]
fn a_hole_as_wide_as_the_plates_has_no_give_where_the_force_fills_them() {
    let layer = |place, thickness, hole| Layer {
        part: Part::Plate(place),
        thickness: len(thickness),
        hole: len(hole),
        elastic_modulus: STEEL,
        thermal_expansion: None,
    };
    let cone = Cone {
        start: len(13.2),
        width: len(20.0),
        slope: 0.4,
    };
    assert_eq!(6.8 / (2.0 * cone.slope), 8.5);
    assert!(2.0 * cone.slope * 8.5 > 6.8);
    let layers = [layer(0, 8.5, 9.0), layer(1, 5.0, 20.0)];
    let reach = Missing::Reach {
        part: Part::Plate(1),
        width: len(20.0),
    };
    assert_eq!(cone.gives(&layers, false), Err(Needs::from([reach])));
}

/// Two things left out are named together, whichever number needs both.
#[test]
fn everything_left_out_is_named_at_once() {
    use Key::{ElasticModulus, ShearStrength, ThermalExpansion};
    let mut joint = joint_c();
    for (part, key, value) in optional(&mut joint) {
        let expands = key == ThermalExpansion && part != Part::HeadWasher;
        if expands || matches!(key, ElasticModulus | ShearStrength) {
            *value = None;
        }
    }
    let needs = |all: &[(Part, Key)]| -> Needs {
        let missing = all.iter().map(|&(part, key)| Missing::Key { part, key });
        missing.collect()
    };
    let (screw, washer) = (Part::Screw, Part::HeadWasher);
    let (plate, tapped) = (Part::Plate(0), Part::TappedPlate);
    let of_screw = needs(&[(screw, ElasticModulus), (tapped, ElasticModulus)]);
    let of_plates = needs(&[(washer, ElasticModulus), (plate, ElasticModulus)]);
    let gives: Needs = of_screw.union(&of_plates).copied().collect();
    let expand = needs(&[(screw, ThermalExpansion), (plate, ThermalExpansion)]);
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.screw_give, Err(of_screw));
    assert_eq!(clamp.plates_give, Err(of_plates));
    assert_eq!(clamp.share, Err(gives.clone()));
    assert_eq!(clamp.left, Err(gives.union(&expand).copied().collect()));
    let shear = needs(&[(screw, ShearStrength), (tapped, ShearStrength)]);
    let stripping = checked(&checks, CheckKind::Stripping);
    assert_eq!(stripping.limit, Err(shear));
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
    use CheckKind::{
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
            let expected: Vec<CheckKind> = match (part, key) {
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
                let found = checked(&checks_without, check.kind);
                if expected.contains(&check.kind) {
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
                under: clamp
                    .under
                    .iter()
                    .map(|under| Under {
                        screw_most: known(
                            elastic || key == Key::ThermalExpansion,
                            &under.screw_most,
                        ),
                        ..under.clone()
                    })
                    .collect(),
                ..clamp.clone()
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
        moment: 0.0,
        on: vec![0],
    };
    joint.loads = vec![load(2000.0, 0.5), load(2000.0, 0.0), load(0.0, 0.5)];
    let (clamp, _) = clamped(&joint);
    assert!(clamp.under[0].screw_most.is_err());
    assert_eq!(clamp.under[1].screw_most, Ok(clamp.most));
    assert_eq!(clamp.under[2].screw_most, Ok(clamp.most));
    // But what a moment pulls is shared, wherever the load along the screw comes in.
    joint.loads = vec![Load {
        moment: 1000.0,
        ..load(0.0, 0.0)
    }];
    assert!(clamped(&joint).0.under[0].screw_most.is_err());
    joint.loads.clear();
    let (clamp, checks) = clamped(&joint);
    assert_eq!(clamp.under.len(), 1);
    assert_eq!(clamp.under[0].screw_most, Ok(clamp.most));
    // With no load, the screw and the plate are judged on the preload, and nothing on a load.
    let order: Vec<_> = checks.iter().map(|c| (c.kind.as_str(), c.load)).collect();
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
            moment: 0.0,
            on: vec![0],
        }];
        clamped(&joint).0
    };
    let load = |axial, shear| Load {
        axial,
        shear,
        entry: 0.5,
        moment: 0.0,
        on: vec![0],
    };
    joint.loads = vec![load(0.0, 300.0), load(2000.0, 300.0), load(2000.0, 300.0)];
    let (clamp, checks) = clamped(&joint);
    let expected = [alone(0.0, 300.0), alone(2000.0, 300.0)];
    assert_eq!(clamp.under[0].screw_most, expected[0].under[0].screw_most);
    assert_eq!(clamp.under[1].screw_most, expected[1].under[0].screw_most);
    assert_eq!(clamp.under[2].screw_most, expected[1].under[0].screw_most);
    let of = |kind| {
        let of_kind = checks.iter().filter(|c| c.kind == kind);
        of_kind.map(|c| c.load).collect::<Vec<_>>()
    };
    assert_eq!(of(CheckKind::ScrewProof), [Some(1), Some(2), Some(0)]);
    assert_eq!(of(CheckKind::Separation), [Some(1), Some(2), Some(0)]);
    let last = checks.last().unwrap();
    assert_eq!((last.kind, last.load), (CheckKind::Separation, Some(0)));
    assert_eq!(last.ratio(), None);
}

/// Two loads whose ratios read the same keep their order, though the second's is less by a
/// hair.
#[test]
fn checks_that_read_the_same_keep_their_loads_order() {
    let mut joint = joint_c();
    let load = |axial| Load {
        axial,
        shear: 300.0,
        entry: 0.5,
        moment: 0.0,
        on: vec![0],
    };
    joint.loads = vec![load(2000.0), load(2000.0001)];
    let (_, checks) = clamped(&joint);
    let parting = checks.iter().filter(|c| c.kind == CheckKind::Separation);
    let parting: Vec<_> = parting.collect();
    assert!(parting[0].ratio() > parting[1].ratio());
    for (place, check) in parting.into_iter().enumerate() {
        reads(check.ratio().unwrap(), "4.19012");
        assert_eq!(check.load, Some(place));
    }
}

/// 4/(E·π(a² − h²)) along the way, by slices thin enough: the plates' give with none of the
/// formula's logarithms.
fn integrated(layers: &[Layer], cone: &Cone, two: bool) -> f64 {
    const SLICES: usize = 2_000;
    let grip: f64 = layers.iter().map(|layer| layer.thickness.mm()).sum();
    let full = (cone.width.mm() - cone.start.mm()) / (2.0 * cone.slope);
    // Where what's under the force bends, so no slice is astride it: as it gets as wide as
    // the plates, and halfway.
    let bends = if two {
        vec![full, grip / 2.0, grip - full]
    } else {
        vec![full]
    };
    let mut start = 0.0;
    let mut sum = 0.0;
    for layer in layers {
        let end = start + layer.thickness.mm();
        let within = bends.iter().filter(|&&at| at > start && at < end);
        let mut cuts: Vec<f64> = within.copied().chain([start, end]).collect();
        cuts.sort_by(f64::total_cmp);
        let (hole, modulus) = (layer.hole.mm(), layer.elastic_modulus.unwrap());
        for piece in cuts.windows(2) {
            let slice = (piece[1] - piece[0]) / SLICES as f64;
            for i in 0..SLICES {
                let at = piece[0] + (i as f64 + 0.5) * slice;
                let from = if two { at.min(grip - at) } else { at };
                let across = (cone.start.mm() + 2.0 * cone.slope * from).min(cone.width.mm());
                sum += slice * 4.0 / (modulus * PI * (across * across - hole * hole));
            }
        }
        start = end;
    }
    sum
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
        prop_assert!((give / by_slices - 1.0).abs() < 5e-6, "{give} and {by_slices}");
    }
}

#[test]
fn a_place_past_any_the_kernel_makes_is_as_far_as_there_is() {
    let nm = hole::nm;
    assert_eq!([nm(1.5), nm(-0.000_002_4)], [1_500_000, -2]);
    let farthest = i64::MAX / 4;
    for (mm, far) in [
        (1e300, farthest),
        (-1e300, -farthest),
        (f64::INFINITY, farthest),
        (f64::NEG_INFINITY, -farthest),
        // Nowhere is far from everywhere.
        (f64::NAN, farthest),
        // Lengths, but past it.
        (4e12, farthest),
        (-4e12, -farthest),
    ] {
        assert_eq!(nm(mm), far, "{mm}");
    }
}
