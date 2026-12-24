//! Bolted joints' determinism reference: generated joints of every shape these formulas
//! read, some with numbers left out, each result's bits written to
//! `tests/determinism/joint-reference.json`, which every checked platform must give byte
//! for byte (ARCHITECTURE.md, invariant 5). The generator is integers and exact operations on
//! them, so its joints are the same everywhere.
//!
//! To write the reference again (after a deliberate change to the arithmetic, for review):
//! `SILICO_WRITE_JOINT_REFERENCE=1 cargo nextest run -p silico-core --lib
//! bolted::reference`.

use std::fmt::Write as _;

use super::*;
use crate::expr::tests::Rng;

const REFERENCE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/determinism/joint-reference.json"
);
const JOINTS: usize = 256;

/// `of` times a proportion from `least` to `most` hundredths, and up to a thousand
/// nanometres more, so lengths aren't all round.
fn about(rng: &mut Rng, of: Length, least: u64, most: u64) -> Length {
    let hundredths = (least + rng.below(most - least + 1)) as i64;
    Length::from_nm(of.nm() / 100 * hundredths + rng.below(1000) as i64)
}

/// From `least` to `most`, in thousandths.
fn number(rng: &mut Rng, least: u64, most: u64) -> f64 {
    (1000 * least + rng.below(1000 * (most - least) + 1)) as f64 / 1000.0
}

/// As [`number`], left out one time in 24.
fn maybe(rng: &mut Rng, least: u64, most: u64) -> Option<f64> {
    let number = number(rng, least, most);
    (rng.below(24) > 0).then_some(number)
}

fn washer(rng: &mut Rng, thread: Length) -> Washer {
    Washer {
        inner_diameter: about(rng, thread, 102, 110),
        outer_diameter: about(rng, thread, 180, 250),
        thickness: about(rng, thread, 10, 25),
        elastic_modulus: maybe(rng, 60_000, 220_000),
        thermal_expansion: maybe(rng, 9, 25),
    }
}

fn joint(rng: &mut Rng) -> Joint {
    let diameter = Length::from_nm(1_600_000 + rng.below(34_400_000) as i64);
    let bearing = |rng: &mut Rng| about(rng, diameter, 140, 180);
    let seat = |rng: &mut Rng| about(rng, diameter, 102, 130);
    let yes = |rng: &mut Rng| rng.below(2) == 0;
    let plates: Vec<Plate> = (0..1 + rng.below(4))
        .map(|_| Plate {
            thickness: about(rng, diameter, 10, 300),
            // Now and then wider than the force has spread to.
            hole: if rng.below(12) == 0 {
                about(rng, diameter, 140, 220)
            } else {
                about(rng, diameter, 102, 125)
            },
            elastic_modulus: maybe(rng, 45_000, 220_000),
            thermal_expansion: maybe(rng, 9, 25),
            yield_strength: maybe(rng, 100, 900),
        })
        .collect();
    let grip: i64 = plates.iter().map(|plate| plate.thickness.nm()).sum();
    let nut = yes(rng);
    let end = if nut {
        End::Nut {
            seat: seat(rng),
            washer: yes(rng).then(|| washer(rng, diameter)),
            bearing_diameter: bearing(rng),
            proof_load: maybe(rng, 1000, 500_000),
            elastic_modulus: maybe(rng, 60_000, 220_000),
        }
    } else {
        End::Tapped {
            engaged: about(rng, diameter, 0, 250),
            elastic_modulus: maybe(rng, 45_000, 220_000),
            shear_strength: maybe(rng, 60, 900),
        }
    };
    let friction = |rng: &mut Rng| (40 + rng.below(260)) as f64 / 1000.0;
    // From loose to about its proof, by a stress of up to 1,000 MPa on the bar.
    let bar = diameter.nm() as u64 / 1000 * (diameter.nm() as u64 / 1000) / 1_000_000;
    let force = number(rng, 1 + bar * 20, 2 + bar * 700);
    let tightening = if rng.below(3) > 0 {
        Tightening::Torque {
            // A sixth of the force times the diameter, the usual rule.
            torque: force * (diameter.nm() / 6) as f64 / 1e6,
            turned: if nut && yes(rng) {
                Turned::Nut
            } else {
                Turned::Head
            },
            thread_friction: friction(rng),
            head_friction: friction(rng),
        }
    } else {
        Tightening::Force {
            force,
            thread_friction: yes(rng).then(|| friction(rng)),
        }
    };
    let preload = (rng.below(12) > 0).then(|| Preload {
        width: about(rng, diameter, 130, 600),
        tightening,
        scatter: rng.below(400) as f64 / 1000.0,
        face_friction: friction(rng),
        roughness: [
            Roughness::Under10,
            Roughness::From10To40,
            Roughness::From40To160,
        ][rng.below(3) as usize],
    });
    let load = |rng: &mut Rng, most: u64| {
        if rng.below(4) == 0 {
            0.0
        } else {
            number(rng, 0, most)
        }
    };
    let loads = (0..rng.below(4))
        .map(|_| Load {
            axial: load(rng, 2 + bar * 300),
            shear: load(rng, 2 + bar * 60),
            entry: rng.below(1001) as f64 / 1000.0,
        })
        .collect();
    Joint {
        screw: Screw {
            thread: Thread {
                diameter,
                pitch: about(rng, diameter, 8, 22),
            },
            shank: Length::from_nm(if yes(rng) {
                0
            } else {
                rng.below(grip as u64) as i64
            }),
            bearing_diameter: bearing(rng),
            proof_strength: maybe(rng, 200, 1000),
            yield_strength: maybe(rng, 200, 1100),
            tensile_strength: maybe(rng, 400, 1300),
            shear_strength: maybe(rng, 240, 800),
            elastic_modulus: maybe(rng, 100_000, 220_000),
            thermal_expansion: maybe(rng, 9, 20),
        },
        head_seat: seat(rng),
        head_washer: yes(rng).then(|| washer(rng, diameter)),
        plates,
        end,
        preload,
        loads,
        temperatures: yes(rng).then(|| {
            let least = rng.below(100_000) as f64 / 1000.0 - 60.0;
            Temperatures {
                assembly: rng.below(30_000) as f64 / 1000.0,
                least,
                most: least + rng.below(150_000) as f64 / 1000.0,
            }
        }),
    }
}

/// A number's bits, or null for one that isn't known.
fn bits(value: &Known) -> String {
    match value {
        Ok(value) => {
            assert!(value.is_finite() && *value >= 0.0, "{value}");
            format!("\"{:016x}\"", value.to_bits())
        }
        Err(needs) => {
            assert!(!needs.is_empty());
            "null".to_owned()
        }
    }
}

fn line(strength: &Strength) -> String {
    let mut line = String::from("{");
    if let Some(clamp) = &strength.clamp {
        for (name, value) in [
            ("screw_give", &clamp.screw_give),
            ("plates_give", &clamp.plates_give),
            ("share", &clamp.share),
            ("nominal", &Ok(clamp.nominal)),
            ("least", &Ok(clamp.least)),
            ("most", &Ok(clamp.most)),
            ("settling", &Ok(clamp.settling)),
            ("left", &clamp.left),
        ] {
            write!(line, "\"{name}\": {}, ", bits(value)).unwrap();
        }
        let heat = match &clamp.heat {
            Some(Ok(heat)) => {
                let bits = |value: f64| format!("\"{:016x}\"", value.to_bits());
                format!("[{}, {}]", bits(heat.least), bits(heat.most))
            }
            Some(Err(_)) => "null".to_owned(),
            None => "[]".to_owned(),
        };
        let screw_most: Vec<String> = clamp.screw_most.iter().map(bits).collect();
        let screw_most = screw_most.join(", ");
        write!(line, "\"heat\": {heat}, \"screw_most\": [{screw_most}], ").unwrap();
    }
    let checks: Vec<String> = strength
        .checks
        .iter()
        .map(|check| {
            let load = check
                .load
                .map_or_else(|| "null".to_owned(), |load| load.to_string());
            format!(
                "[\"{}\", {load}, {}, {}]",
                check.check.as_str(),
                bits(&check.value),
                bits(&check.limit)
            )
        })
        .collect();
    write!(line, "\"checks\": [{}]}}", checks.join(", ")).unwrap();
    line
}

/// Every generated joint's strength is the reference's bits on this platform; and the
/// joints cover what the module says.
#[test]
fn generated_joints_come_to_the_references_bits() {
    let mut rng = Rng(8);
    let mut lines = Vec::new();
    let (mut nuts, mut unknown, mut sleeves, mut parted, mut out_of_reach) = (0, 0, 0, 0, 0);
    for i in 0..JOINTS {
        let joint = joint(&mut rng);
        let strength = strength(&joint).unwrap_or_else(|unfit| panic!("{i}: {unfit:?}"));
        nuts += usize::from(joint.nut().is_some());
        if let (Some(clamp), Some(preload)) = (&strength.clamp, &joint.preload) {
            unknown += usize::from(clamp.share.is_err());
            parted += usize::from(clamp.left == Ok(0.0));
            sleeves += usize::from(preload.width <= joint.screw.bearing_diameter);
            let needs = clamp.plates_give.as_ref().err();
            let reaches = |needs: &Needs| needs.iter().any(|n| matches!(n, Missing::Reach(_)));
            out_of_reach += usize::from(needs.is_some_and(reaches));
        }
        lines.push(format!("  \"joint_{i:03}\": {}", line(&strength)));
    }
    let text = format!("{{\n{}\n}}\n", lines.join(",\n"));
    if std::env::var_os("SILICO_WRITE_JOINT_REFERENCE").is_some() {
        std::fs::write(REFERENCE, &text).unwrap();
        return;
    }
    let counts = [nuts, unknown, sleeves, parted, out_of_reach];
    assert!(
        counts
            .iter()
            .zip([100, 40, 5, 4, 5])
            .all(|(got, want)| *got >= want),
        "nuts, unknown gives, sleeves, nothing left, and holes out of reach: {counts:?}"
    );

    let reference = std::fs::read_to_string(REFERENCE).unwrap();
    if reference != text {
        let want: Vec<&str> = reference.lines().collect();
        let got: Vec<&str> = text.lines().collect();
        let differing: Vec<String> = want
            .iter()
            .zip(&got)
            .filter(|(want, got)| want != got)
            .map(|(want, got)| format!("reference {want}\n     this {got}"))
            .collect();
        panic!(
            "{} of {} lines differ from {REFERENCE} (first 3):\n{}",
            differing.len() + want.len().abs_diff(got.len()),
            want.len(),
            differing
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}
