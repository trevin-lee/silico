//! Silico's own reading of the corpus's STEP files (docs/ports/step-import.md, *The worker*),
//! held to two others': FreeCAD 1.1.3's solids of the same file, and the volume the file
//! itself states, worked out by the CAD system that wrote it.

use silico_core::step_worker::{StepReader, StepWorkers};
use silico_protocol::{Blob, StepCame, StepRead};

use crate::corpus::FileRead;

/// A solid as either side measured it.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
pub struct Solid {
    /// In mm³.
    pub volume: f64,
    pub faces: u32,
    pub edges: u32,
    pub vertices: u32,
}

/// How far a solid's volume may be from FreeCAD's, in proportion: both read with one OCCT,
/// and measure with rules of their own.
const AS_FREECAD: f64 = 1e-6;

/// How far a solid's volume may be from the one its file states, in proportion. The worst of
/// the 13 files that are met is 3.02e-6 out (docs/ports/step-import.md, *Healing is what makes
/// a real file usable*): a CAD system's own tolerance, not OCCT's.
const AS_STATED: f64 = 4e-6;

/// A cubic inch, in mm³.
const INCH: f64 = 25.4 * 25.4 * 25.4;

/// What a file states of its one solid's volume, in its own unit, and that unit in mm³.
struct Stated {
    file: &'static str,
    volume: f64,
    unit: f64,
    /// How far the healed solid is from it, in proportion, if it's further than
    /// [`AS_STATED`].
    off: Option<f64>,
}

const fn met(file: &'static str, volume: f64, unit: f64) -> Stated {
    Stated {
        file,
        volume,
        unit,
        off: None,
    }
}

/// Every volume above 0 the corpus's files state (`VOLUME_MEASURE`, a validation property of
/// the part).
const STATED: &[Stated] = &[
    met("nist_ctc_01_asme1_ap203.stp", 14_642_797.518_687_5, 1.0),
    met("nist_ctc_01_asme1_ap242-e1.stp", 14_644_822.636_113_8, 1.0),
    met("nist_ctc_02_asme1_ap242-e2.stp", 47_106_788.032_180_2, 1.0),
    Stated {
        file: "nist_ctc_02_asme1_rc.stp",
        volume: 47_101_527.474_98,
        unit: 1.0,
        off: Some(-2.106_05e-5),
    },
    met("nist_ctc_03_asme1_ap203.stp", 20.256_115_383_153, INCH),
    met("nist_ctc_03_asme1_ap242-e2.stp", 332_122.907_626_3, 1.0),
    met("nist_ctc_04_asme1_ap242-e1.stp", 17_519_780.220_394, 1.0),
    met("nist_ctc_05_asme1_ap203.stp", 774.691_593_579_675, INCH),
    met("nist_ctc_05_asme1_rd.stp", 774.691_225_159_2, INCH),
    met("nist_ftc_06_asme1_ap242-e2.stp", 3_323_556.505_261_43, 1.0),
    met("nist_ftc_07_asme1_ap242-e2.stp", 105.342_09, INCH),
    met("nist_ftc_09_asme1_rd.stp", 8.326_391_158_987, INCH),
    met("nist_stc_08_asme1_ap242-e3.stp", 503_592.175_239_539, 1.0),
    // The same part as nist_ftc_09_asme1_rd, whose own volume is met to 1e-10: this file's is
    // the one that's out.
    Stated {
        file: "nist_stc_09_asme1_ap242-e3.stp",
        volume: 8.327_615_055_831_2,
        unit: INCH,
        off: Some(-1.469_686e-4),
    },
    met("nist_stc_10_asme1_ap242-e2.stp", 188_312.244_641_244, 1.0),
];

/// The file whose one solid is triangles, which FreeCAD brings in as an invalid solid of a
/// volume below 0, and Silico leaves out and counts.
const TRIANGLES: &str = "nist_ftc_08_asme1_ap242-e1-tg.stp";

/// Every way Silico's reading of `files` differs from FreeCAD's, or from what a file states,
/// each file read by a STEP worker of its own; and a line saying how many were read.
pub fn differences(files: &[FileRead]) -> (Vec<String>, String) {
    let workers = StepWorkers::new();
    let mut found = Vec::new();
    let mut stated = 0;
    for file in files {
        let read = std::fs::read(&file.path)
            .map_err(|e| format!("can't read it: {e}"))
            .and_then(|bytes| {
                workers
                    .read_step(Blob::inline(bytes), &|_| {})
                    .map_err(|e| format!("Silico can't read it: {e}"))
            });
        let differs = match read {
            Ok((read, _)) => {
                stated += usize::from(STATED.iter().any(|s| s.file == file.name));
                compared(&file.name, &read, &file.solids)
            }
            Err(why) => vec![why],
        };
        found.extend(differs.iter().map(|how| format!("{}: {how}", file.name)));
    }
    let said = format!(
        "{} files read by Silico's STEP worker, {stated} of them held to the volume they state",
        files.len()
    );
    (found, said)
}

/// How Silico's reading of `file` differs from FreeCAD's solids, and from what it states.
fn compared(file: &str, read: &StepRead, freecad: &[Solid]) -> Vec<String> {
    let mut found = Vec::new();
    let mut solids = Vec::new();
    for (n, solid) in read.solids.iter().enumerate() {
        match &solid.came {
            StepCame::Solid(sound) => solids.push(Solid {
                volume: sound.summary.volume,
                faces: sound.summary.faces,
                edges: sound.summary.edges,
                vertices: sound.summary.vertices,
            }),
            StepCame::Faulty(fault) => found.push(format!("solid {} {fault}", n + 1)),
            StepCame::Otherwise(counts) => {
                found.push(format!("solid {} came as {counts}", n + 1));
            }
        }
    }
    if file == TRIANGLES {
        if !solids.is_empty() || read.triangulated == 0 {
            found.push(format!(
                "its one solid is triangles, and Silico read {solids:?}, counting {} \
                 triangulated",
                read.triangulated
            ));
        }
        return found;
    }
    let alike = |a: &Solid, b: &Solid| {
        (a.faces, a.edges, a.vertices) == (b.faces, b.edges, b.vertices)
            && within(a.volume, b.volume, AS_FREECAD)
    };
    if solids.len() != freecad.len() || !solids.iter().zip(freecad).all(|(a, b)| alike(a, b)) {
        found.push(format!("Silico read {solids:?}, and FreeCAD {freecad:?}"));
    }
    if let Some(stated) = STATED.iter().find(|s| s.file == file) {
        let volume = stated.volume * stated.unit;
        let (volume, bound) = match stated.off {
            None => (volume, AS_STATED),
            // Held to where it was found, to the digits it's written with.
            Some(off) => (volume * (1.0 + off), 1e-9),
        };
        match solids.as_slice() {
            [one] if within(one.volume, volume, bound) => {}
            _ => found.push(format!(
                "it states {volume} mm³, and Silico read {:?}",
                solids.iter().map(|s| s.volume).collect::<Vec<_>>()
            )),
        }
    }
    found
}

fn within(a: f64, b: f64, proportion: f64) -> bool {
    (a - b).abs() <= proportion * b.abs()
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_protocol::{SolidFault, StepLoose, StepSolid};

    fn read(solids: Vec<StepCame>, triangulated: u32) -> StepRead {
        StepRead {
            solids: solids
                .into_iter()
                .map(|came| StepSolid {
                    entity: 1,
                    product: String::new(),
                    came,
                })
                .collect(),
            loose: StepLoose::default(),
            unplaced: 0,
            triangulated,
            other_files: 0,
        }
    }

    const BOX: Solid = Solid {
        volume: 6000.0,
        faces: 6,
        edges: 12,
        vertices: 8,
    };

    #[test]
    fn a_solid_that_failed_or_never_came_is_a_difference() {
        let open = read(vec![StepCame::Faulty(SolidFault::Open)], 0);
        assert_eq!(
            compared("part.stp", &open, &[BOX]),
            [
                "solid 1 isn't closed: a face of it is missing, or doesn't meet the next",
                "Silico read [], and FreeCAD [Solid { volume: 6000.0, faces: 6, edges: 12, vertices: 8 }]",
            ]
        );
        assert_eq!(compared("part.stp", &read(vec![], 0), &[]), [""; 0]);
    }

    #[test]
    fn the_triangles_are_left_out_and_counted() {
        assert_eq!(compared(TRIANGLES, &read(vec![], 1), &[BOX]), [""; 0]);
        assert_eq!(compared(TRIANGLES, &read(vec![], 0), &[BOX]).len(), 1);
    }

    #[test]
    fn volumes_are_the_same_within_their_proportion_only() {
        assert!(within(1.000_000_9, 1.0, AS_FREECAD) && !within(1.000_001_1, 1.0, AS_FREECAD));
        assert!(!within(f64::NAN, 1.0, AS_FREECAD) && !within(-1.0, 1.0, AS_FREECAD));
    }
}
