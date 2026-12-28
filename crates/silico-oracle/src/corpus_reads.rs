//! Silico's own reading of the corpus's STEP files (docs/ports/step-import.md, *The worker*),
//! held to two others': FreeCAD 1.1.3's solids of the same file, and the volume the file
//! itself states, worked out by the CAD system that wrote it.

use silico_core::kernel::KernelWorker;
use silico_core::step_worker::{StepReader, StepWorkers};
use silico_protocol::{Blob, ReadSolid, StepCame, StepRead};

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
/// and measure by one rule, on math libraries of their own.
const AS_FREECAD: f64 = 1e-9;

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

/// How many of the corpus's files state a volume, by hand: 13 that are met and 2 that aren't.
const HOLD_A_VOLUME: usize = 15;

/// Every way Silico's reading of `files`, the whole corpus, differs from FreeCAD's, or from
/// what a file states, each file read by a STEP worker of its own; and a line saying how many
/// were read.
pub fn differences(files: &[FileRead]) -> (Vec<String>, String) {
    let workers = StepWorkers::new();
    // As FreeCAD measures one: Silico's own rule is up to 6.5e-5 from it on these parts.
    let mut kernel = None;
    let mut volume = |solid: &ReadSolid| -> Result<f64, silico_core::Error> {
        let kernel = match &mut kernel {
            Some(kernel) => kernel,
            none => none.insert(KernelWorker::start()?),
        };
        Ok(kernel.measure_as_freecad(&solid.shape)?.volume)
    };
    let mut read = |file: &FileRead| -> Result<StepRead, String> {
        let bytes = std::fs::read(&file.path).map_err(|e| format!("can't read it: {e}"))?;
        let read = workers.read_step(Blob::inline(bytes), &|_| {});
        let (read, _) = read.map_err(|e| format!("Silico can't read it: {e}"))?;
        Ok(read)
    };
    all_compared(files, &mut read, &mut volume)
}

/// [`differences`], each file as `read` reads it, or why it can't, and each solid's `volume`.
fn all_compared(
    files: &[FileRead],
    read: &mut impl FnMut(&FileRead) -> Result<StepRead, String>,
    volume: &mut impl FnMut(&ReadSolid) -> Result<f64, silico_core::Error>,
) -> (Vec<String>, String) {
    let mut found = Vec::new();
    let (mut were_read, mut stated) = (0, 0);
    for file in files {
        let differs = match read(file) {
            Ok(read) => {
                were_read += 1;
                stated += usize::from(STATED.iter().any(|s| s.file == file.name));
                compared(&file.name, &read, &file.solids, volume)
            }
            Err(why) => vec![why],
        };
        found.extend(differs.iter().map(|how| format!("{}: {how}", file.name)));
    }
    // A corpus whose names changed would hold nothing to what it states.
    if stated != HOLD_A_VOLUME {
        found.push(format!(
            "{stated} files were held to the volume they state, not {HOLD_A_VOLUME}"
        ));
    }
    let said = format!(
        "{were_read} of {} files read by Silico's STEP worker, {stated} of them held to the \
         volume they state",
        files.len()
    );
    (found, said)
}

/// How Silico's reading of `file` differs from FreeCAD's solids, and from what it states, each
/// solid's `volume` measured as FreeCAD measures it.
fn compared(
    file: &str,
    read: &StepRead,
    freecad: &[Solid],
    volume: &mut impl FnMut(&ReadSolid) -> Result<f64, silico_core::Error>,
) -> Vec<String> {
    let mut found = Vec::new();
    let mut solids = Vec::new();
    for (n, (solid, shape)) in read.placed().enumerate() {
        match &shape.came {
            StepCame::Solid(_) if solid.far.is_some() => {
                found.push(format!("solid {} is too far", n + 1));
            }
            StepCame::Solid(sound) => match volume(sound) {
                Ok(volume) => solids.push(Solid {
                    volume,
                    faces: sound.summary.faces,
                    edges: sound.summary.edges,
                    vertices: sound.summary.vertices,
                }),
                Err(e) => found.push(format!("solid {} can't be measured: {e}", n + 1)),
            },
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
    use std::path::PathBuf;

    use super::*;
    use silico_protocol::{
        Blob, Description, LooseShapes, ReadSolid, ShapeData, ShapeSummary, SolidFault,
        StepLeftOut, StepPlace, StepShape, StepSolid, StepUnknown, StepUses, Topology,
    };

    fn read(shapes: Vec<StepCame>, triangulated: u32) -> StepRead {
        StepRead {
            solids: (0..)
                .zip(&shapes)
                .map(|(shape, _)| StepSolid {
                    shape,
                    place: StepPlace::HERE,
                    far: None,
                })
                .collect(),
            shapes: shapes
                .into_iter()
                .map(|came| StepShape {
                    entity: 1,
                    product: String::new(),
                    came,
                })
                .collect(),
            loose: LooseShapes::default(),
            uses: StepUses::default(),
            left_out: StepLeftOut::default(),
            unknown: StepUnknown::default(),
            triangulated,
            other_files: 0,
        }
    }

    /// [`compared`], each solid's volume the one it's said to have.
    fn compared(file: &str, read: &StepRead, freecad: &[Solid]) -> Vec<String> {
        super::compared(file, read, freecad, &mut |solid| Ok(solid.summary.volume))
    }

    const BOX: Solid = Solid {
        volume: 6000.0,
        faces: 6,
        edges: 12,
        vertices: 8,
    };

    /// `solid` as it's read: only its measures are looked at.
    fn sound(solid: Solid) -> StepCame {
        StepCame::Solid(Box::new(ReadSolid {
            shape: ShapeData::checked(Blob::inline(vec![]), true),
            summary: ShapeSummary {
                volume: solid.volume,
                area: 0.0,
                center: [0.0; 3],
                faces: solid.faces,
                edges: solid.edges,
                vertices: solid.vertices,
                bounds: None,
                valid: true,
            },
            description: Description {
                faces: vec![],
                edges: vec![],
                vertices: vec![],
            },
            topology: Topology::default(),
        }))
    }

    #[test]
    fn a_solid_alike_is_no_difference_and_any_other_is_one() {
        let of = |solids: &[Solid], freecad: &[Solid]| {
            compared(
                "part.stp",
                &read(solids.iter().copied().map(sound).collect(), 0),
                freecad,
            )
            .len()
        };
        assert_eq!(of(&[BOX], &[BOX]), 0);
        assert_eq!(of(&[BOX, BOX], &[BOX]), 1);
        assert_eq!(of(&[BOX], &[BOX, BOX]), 1);
        for other in [
            Solid { faces: 7, ..BOX },
            Solid { edges: 13, ..BOX },
            Solid { vertices: 9, ..BOX },
            Solid {
                volume: 6000.01,
                ..BOX
            },
        ] {
            assert_eq!(of(&[other], &[BOX]), 1, "{other:?}");
        }
    }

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
        let mut far = read(vec![sound(BOX)], 0);
        far.solids[0].far = Some(2e6);
        assert_eq!(compared("part.stp", &far, &[]), ["solid 1 is too far"]);
    }

    #[test]
    fn a_file_is_held_to_the_volume_it_states() {
        // 14,642,797.5186875 mm³, and 20.256115383153 in³ = 331,938.26… mm³, as their files say.
        let of = |file: &str, volume: f64| {
            let solid = Solid { volume, ..BOX };
            compared(file, &read(vec![sound(solid)], 0), &[solid])
        };
        let (metric, inch) = ("nist_ctc_01_asme1_ap203.stp", "nist_ctc_03_asme1_ap203.stp");
        let stated = 14_642_797.518_687_5;
        assert_eq!(of(metric, stated), [""; 0]);
        assert_eq!(of(metric, stated * (1.0 + 3e-6)), [""; 0]);
        assert_eq!(
            of(metric, stated * (1.0 + 5e-6)),
            [format!(
                "it states {stated} mm³, and Silico read [{}]",
                stated * (1.0 + 5e-6)
            )]
        );
        assert_eq!(of(inch, 20.256_115_383_153 * 16_387.064), [""; 0]);
        assert_eq!(of(inch, 20.256_115_383_153).len(), 1);
        // One that isn't met is held to where it was found, 2.10605e-5 short, and no nearer.
        let off = "nist_ctc_02_asme1_rc.stp";
        assert_eq!(of(off, 47_101_527.474_98 * (1.0 - 2.106_05e-5)), [""; 0]);
        assert_eq!(of(off, 47_101_527.474_98).len(), 1);
        // Nor the other, found at the 8.326391158987 in³ that nist_ftc_09_asme1_rd states of the
        // same part.
        let off = "nist_stc_09_asme1_ap242-e3.stp";
        assert_eq!(of(off, 8.326_391_158_987 * 16_387.064), [""; 0]);
        assert_eq!(of(off, 8.327_615_055_831_2 * 16_387.064).len(), 1);
    }

    #[test]
    fn a_file_is_counted_if_its_read_and_if_it_states_a_volume_besides() {
        let file = |name: &str| FileRead {
            name: name.to_owned(),
            path: PathBuf::new(),
            solids: vec![Solid {
                volume: 14_642_797.518_687_5,
                ..BOX
            }],
        };
        // The first states that volume, the next none, and the last isn't read, though it states
        // one.
        let last = "nist_ctc_01_asme1_ap242-e1.stp";
        let files = ["nist_ctc_01_asme1_ap203.stp", "part.stp", last].map(file);
        let (found, said) = all_compared(
            &files,
            &mut |file| {
                if file.name == last {
                    return Err("it's gone".to_owned());
                }
                Ok(read(file.solids.iter().copied().map(sound).collect(), 0))
            },
            &mut |solid| Ok(solid.summary.volume),
        );
        assert_eq!(
            found,
            [
                "nist_ctc_01_asme1_ap242-e1.stp: it's gone",
                "1 files were held to the volume they state, not 15"
            ]
        );
        assert_eq!(
            said,
            "2 of 3 files read by Silico's STEP worker, 1 of them held to the volume they state"
        );
    }

    #[test]
    fn as_many_files_state_a_volume_as_were_counted() {
        assert_eq!(STATED.len(), HOLD_A_VOLUME);
        assert_eq!(STATED.iter().filter(|s| s.off.is_none()).count(), 13);
        // None of them held to it is a difference.
        let (found, said) = differences(&[]);
        assert_eq!(
            found,
            ["0 files were held to the volume they state, not 15"]
        );
        assert_eq!(
            said,
            "0 of 0 files read by Silico's STEP worker, 0 of them held to the volume they state"
        );
    }

    #[test]
    fn the_triangles_are_left_out_and_counted() {
        assert_eq!(compared(TRIANGLES, &read(vec![], 1), &[BOX]), [""; 0]);
        assert_eq!(compared(TRIANGLES, &read(vec![], 0), &[BOX]).len(), 1);
        assert_eq!(
            compared(TRIANGLES, &read(vec![sound(BOX)], 1), &[BOX]).len(),
            1
        );
    }

    #[test]
    fn volumes_are_the_same_within_their_proportion_only() {
        assert!(within(1.0 + 0.9e-9, 1.0, AS_FREECAD) && !within(1.0 + 1.1e-9, 1.0, AS_FREECAD));
        assert!(!within(f64::NAN, 1.0, AS_FREECAD) && !within(-1.0, 1.0, AS_FREECAD));
    }
}
