//! `ReadStep`: a STEP file's bytes read to its solids by OCCT's plain reader
//! (docs/ports/step-import.md, *The worker*). A step at a time, each before anything it keeps
//! OCCT from: the file parsed; its points, assembly, and units checked, before anything is
//! transferred, since OCCT hangs or crashes on the first two and guesses at the third; the
//! whole transferred, healed; its solids counted, before any is gone through; and each solid
//! checked, before it's measured.

use std::collections::BTreeMap;

use silico_kernel::{KernelError, Shape};
use silico_protocol::{
    Blob, Failure, FailureKind, MAX_STEP_COORDINATE, MAX_STEP_SOLIDS, MAX_STEP_TOLERANCE,
    ReadSolid, Refusal, ShapeData, SolidFault, StepCame, StepFault, StepLoose, StepRead, StepSolid,
    check_step_file, holds_itself, unsound,
};

use super::ffi;

/// `file`'s solids, each sound or what it came as instead, and what in it isn't a solid;
/// refused ([`Refusal::StepNotRead`]) if it isn't STEP, or is a file Silico won't read.
pub(crate) fn read_step(file: &[u8]) -> Result<StepRead, Failure> {
    check_step_file(file.len()).map_err(super::invalid)?;
    let mut reading = ffi::step_reading(file).map_err(thrown)?;
    let Some(mut reading) = reading.as_mut() else {
        return Err(super::internal("the STEP reader couldn't be made"));
    };
    if !reading.parsed() {
        return Err(not_read(StepFault::NotStep));
    }
    if let Some(fault) = before(&reading)? {
        return Err(not_read(fault));
    }
    let numbered = reading
        .as_mut()
        .transfer(u64::from(MAX_STEP_SOLIDS))
        .map_err(thrown)?;
    if let Some(fault) = after(&reading, numbered)? {
        return Err(not_read(fault));
    }

    let mut products: BTreeMap<u32, String> = BTreeMap::new();
    let mut solids = Vec::with_capacity(reading.solids() as usize);
    for n in 0..reading.solids() {
        let entity = reading.entity(n).map_err(thrown)?;
        let came = if reading.came(n).map_err(thrown)? {
            solid(&reading, n)?
        } else {
            StepCame::Otherwise(loose(&reading.came_as(entity).map_err(thrown)?))
        };
        let product = match products.get(&entity) {
            Some(product) => product.clone(),
            None => {
                let product = reading.product(entity).map_err(thrown)?;
                products.insert(entity, product.clone());
                product
            }
        };
        solids.push(StepSolid {
            entity: label(&reading, entity)?,
            product,
            came,
        });
    }
    let counts = loose(&reading.counts().map_err(thrown)?);
    Ok(StepRead {
        solids,
        loose: StepLoose {
            solids: 0,
            ..counts
        },
        unplaced: reading.unplaced().map_err(thrown)?,
        triangulated: reading.triangulated().map_err(thrown)?,
        other_files: reading.other_files().map_err(thrown)?,
    })
}

/// What keeps the file from being transferred at all, if anything.
fn before(reading: &ffi::StepReading) -> Result<Option<StepFault>, Failure> {
    let far = reading.far_point(MAX_STEP_COORDINATE).map_err(thrown)?;
    if far.entity != 0 {
        return Ok(Some(StepFault::FarPoint {
            entity: label(reading, far.entity)?,
            value: far.value,
        }));
    }
    let holds: Vec<(u32, u32)> = reading
        .holds()
        .map_err(thrown)?
        .iter()
        .map(|hold| (hold.holder, hold.held))
        .collect();
    if let Some(entity) = holds_itself(&holds) {
        return Ok(Some(StepFault::HoldsItself {
            entity: label(reading, entity)?,
        }));
    }
    let no_unit = reading.no_unit().map_err(thrown)?;
    if no_unit.length != 0 {
        return Ok(Some(StepFault::NoLengthUnit {
            entity: label(reading, no_unit.length)?,
        }));
    }
    if no_unit.angle != 0 {
        return Ok(Some(StepFault::NoAngleUnit {
            entity: label(reading, no_unit.angle)?,
            angle: label(reading, no_unit.angle_stated)?,
        }));
    }
    Ok(None)
}

/// What keeps the solids transferred from being gone through, if anything: too many, a
/// placement OCCT doesn't make as it's stated, or no order to number them in.
fn after(reading: &ffi::StepReading, numbered: bool) -> Result<Option<StepFault>, Failure> {
    let solids = reading.counts().map_err(thrown)?.solids;
    if solids > u64::from(MAX_STEP_SOLIDS) {
        return Ok(Some(StepFault::TooManySolids { solids }));
    }
    let rescaled = reading.rescaled().map_err(thrown)?;
    if rescaled.entity != 0 {
        let entity = label(reading, rescaled.entity)?;
        return Ok(Some(if rescaled.mirrors {
            StepFault::Mirrors { entity }
        } else {
            StepFault::Scales {
                entity,
                scale: rescaled.scale,
            }
        }));
    }
    Ok((!numbered).then_some(StepFault::Unnumbered))
}

/// The solid `n`, or why it isn't sound. Its B-rep is read back as the kernel reads one, so
/// what's measured is what's sent. What the kernel refuses of it is the solid's fault, and the
/// rest of the file's solids still come; a worker short of memory, or broken, is the request's.
fn solid(reading: &ffi::StepReading, n: u32) -> Result<StepCame, Failure> {
    if !reading.closed(n).map_err(thrown)? {
        return Ok(StepCame::Faulty(SolidFault::Open));
    }
    let tolerance = reading.tolerance(n).map_err(thrown)?;
    // One that isn't a number is past it too.
    if tolerance > MAX_STEP_TOLERANCE || tolerance.is_nan() {
        return Ok(StepCame::Faulty(SolidFault::Tolerance { tolerance }));
    }
    let brep = reading.brep(n).map_err(thrown)?;
    let Some(brep) = brep.as_ref() else {
        return Err(super::internal("the STEP reader returned no solid"));
    };
    let mut bytes = Vec::with_capacity(brep.len() + 4);
    bytes.extend_from_slice(brep.as_bytes());
    bytes.extend_from_slice(&silico_kernel::brep_checksum(brep.as_bytes()));
    match measured(bytes) {
        Ok(came) => Ok(came),
        Err(refused) => {
            let failure = super::failure(refused);
            match failure.kind() {
                FailureKind::InvalidInput
                | FailureKind::KernelFailed
                | FailureKind::InvalidResult => Ok(StepCame::Faulty(SolidFault::Refused(
                    Box::new(failure.refusal),
                ))),
                _ => Err(failure),
            }
        }
    }
}

/// The solid of `brep`, measured and described if it's valid.
fn measured(brep: Vec<u8>) -> Result<StepCame, KernelError> {
    let shape: Shape = silico_kernel::from_brep(&brep)?;
    if !shape.is_valid()? {
        return Ok(StepCame::Faulty(SolidFault::Invalid));
    }
    let summary = silico_kernel::summarize(&shape)?;
    if let Some(fault) = unsound(&summary) {
        return Ok(StepCame::Faulty(fault));
    }
    Ok(StepCame::Solid(Box::new(ReadSolid {
        description: silico_kernel::describe_whole(&shape)?,
        topology: silico_kernel::topology_of(&shape)?,
        shape: ShapeData::checked(Blob::inline(brep), true),
        summary,
    })))
}

/// The number in the file of the entity at `place` in its model.
fn label(reading: &ffi::StepReading, place: u32) -> Result<u32, Failure> {
    if place == 0 {
        return Ok(0);
    }
    reading.label(place).map_err(thrown)
}

fn loose(counts: &ffi::StepCounts) -> StepLoose {
    StepLoose {
        solids: counts.solids,
        shells: counts.shells,
        faces: counts.faces,
        wires: counts.wires,
        edges: counts.edges,
        vertices: counts.vertices,
    }
}

fn not_read(fault: StepFault) -> Failure {
    Failure::new(Refusal::StepNotRead { fault })
}

fn thrown(e: cxx::Exception) -> Failure {
    super::failure(KernelError::from(e))
}
