//! Two shapes compared by what they are, not by how FreeCAD measures them (#538). FreeCAD's
//! volume, area, and center are OCCT's default, fixed-order integration, which on a face
//! trimmed by an intersection curve can be off by 1.2%, and by another amount on each side,
//! as the two OCCT builds approximate those curves a hair differently: two shapes alike to
//! 1e-9 can measure 1e-4 apart. Silico's kernel measures a shape precisely
//! ([`ShapeSummary`]) and reads what FreeCAD writes (`exportBrep`, through
//! `silico-brep-convert`), so here it measures both.

use std::path::{Path, PathBuf};

use serde::Serialize;
use silico_core::kernel::{KernelWorker, ShapeSummary};

use crate::case::Shape;
use crate::compare::{Measured, Outcome};
use crate::freecad::{self, Scratch};
use crate::silico;

/// A shape FreeCAD builds and measures as it does a case's, and writes to `brep`.
#[derive(Serialize)]
struct Exported<'a> {
    shape: &'a Shape,
    brep: &'a Path,
}

/// What Silico and FreeCAD made of a pair of shapes, or why one can't be measured precisely.
pub type Pair = Result<(Outcome, Outcome), String>;

/// Each of `pairs`, Silico's shape and FreeCAD's, each built by its side: its volume, area,
/// and center as Silico's kernel measures them precisely, and the rest as that side has it.
pub fn precisely(pairs: &[(&Shape, &Shape)]) -> Result<Vec<Pair>, String> {
    if pairs.is_empty() {
        return Ok(Vec::new());
    }
    let scratch = Scratch::new()?;
    let breps: Vec<PathBuf> = (0..pairs.len())
        .map(|i| scratch.path(&format!("{i}.brep")))
        .collect();
    let jobs: Vec<Exported> = pairs
        .iter()
        .zip(&breps)
        .map(|((_, shape), brep)| Exported { shape, brep })
        .collect();
    let theirs = freecad::run(&jobs)?;
    Ok(pairs
        .iter()
        .zip(theirs)
        .zip(&breps)
        .map(|(((ours, _), theirs), brep)| pair(ours, theirs, brep))
        .collect())
}

/// `ours` built by Silico, and FreeCAD's `theirs`, whose shape is at `brep`.
fn pair(ours: &Shape, theirs: Outcome, brep: &Path) -> Pair {
    let theirs = match theirs {
        Outcome::Built(theirs) => theirs,
        Outcome::Failed(why) | Outcome::Lost(why) => return Err(format!("FreeCAD's: {why}")),
    };
    let ours = summary(ours).map_err(|e| format!("Silico's: {e}"))?;
    let written = Shape::Brep {
        path: brep.to_string_lossy().into_owned(),
    };
    let measured = summary(&written).map_err(|e| format!("FreeCAD's, read by Silico: {e}"))?;
    Ok((
        Outcome::Built(Measured {
            volume: ours.volume,
            area: ours.area,
            bounds: ours.bounds,
            center: Some(ours.center),
            faces: ours.faces,
            edges: ours.edges,
            vertices: ours.vertices,
            valid: ours.valid,
        }),
        Outcome::Built(Measured {
            volume: measured.volume,
            area: measured.area,
            center: theirs.center.map(|_| measured.center),
            ..theirs
        }),
    ))
}

/// `shape` built and measured on a worker of its own, so a shape that crashes it costs no
/// other.
fn summary(shape: &Shape) -> Result<ShapeSummary, silico_core::Error> {
    let mut kernel = KernelWorker::start()?;
    let built = silico::build(&mut kernel, shape)?;
    kernel.summarize(&built)
}
