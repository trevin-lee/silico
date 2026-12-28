//! `ReadStep`: a STEP file's bytes read to its solids by OCCT's plain reader
//! (docs/ports/step-import.md, *The worker*). A step at a time, each before anything it keeps
//! OCCT from: its text gone through for what OCCT would misread; the file parsed; what its solids
//! rest on, its points, its assembly, its units, and its frames checked, and its solids counted
//! by where it puts them, before anything is transferred, since OCCT hangs or crashes on some
//! and guesses at the rest; the whole transferred, healed; its solids counted again as they came,
//! before any is measured, and held to where the file puts them; and what came of each checked,
//! once however often it's placed.
//! What a file is refused for is decided in [`rules`] and [`places`], from facts the C++ gives.

use std::collections::{BTreeMap, BTreeSet};
use std::pin::Pin;

use silico_kernel::worker::{check_description, check_finite};
use silico_kernel::{KernelError, Shape};
use silico_protocol::{
    Blob, Failure, FailureKind, LooseShapes, MAX_LENGTH, MAX_STEP_COORDINATE, MAX_STEP_PLACES,
    MAX_STEP_SOLIDS, MAX_STEP_TOLERANCE, ReadSolid, Refusal, ShapeCounts, ShapeData, SolidFault,
    StepCame, StepFault, StepLeftOut, StepPlace, StepRead, StepShape, StepSolid, StepUnknown,
    StepUses, check_step_file, unsound,
};

use super::ffi;

#[path = "places.rs"]
mod places;
#[path = "rules.rs"]
mod rules;
#[path = "uses.rs"]
mod uses;

use places::{Facts, Stands};
use rules::{Assembly, Reached};
use uses::{Fate, Stated};

/// `file`'s solids, each sound or what it came as instead, and what in it isn't a solid;
/// refused ([`Refusal::StepNotRead`]) if it isn't STEP, or is a file Silico won't read.
pub(crate) fn read_step(file: &[u8]) -> Result<StepRead, Failure> {
    check_step_file(file.len()).map_err(super::invalid)?;
    let not_read = |fault| Failure::new(Refusal::StepNotRead { fault });
    if !uses::begins_as_step(file) {
        return Err(not_read(StepFault::NotStep));
    }
    // Before OCCT has it, which crashes on a scope with nothing in it.
    let stated = uses::stated(file);
    if let Some(what) = stated.misread.clone() {
        return Err(not_read(StepFault::Damaged { what }));
    }
    // What holds what in it is listed only so far as it comes to more places than an assembly
    // may have.
    let mut reading = ffi::step_reading(file, MAX_STEP_PLACES).map_err(thrown)?;
    let Some(mut reading) = reading.as_mut() else {
        return Err(super::internal("the STEP reader couldn't be made"));
    };
    if !reading.parsed() {
        return Err(not_read(StepFault::NotStep));
    }
    let solids = reading.stated().map_err(thrown)?.into_iter();
    let solids = solids
        .map(|entity| reading.number(entity).map_err(thrown))
        .collect::<Result<BTreeSet<u32>, Failure>>()?;
    let over = stated.over(&solids);
    let stands = match before(&stated, &over, reading.as_mut())? {
        Ok(stands) => stands,
        Err(fault) => return Err(refused(&reading, fault)),
    };
    let (uses, mut left_out) = account(&stated, reading.as_mut(), &stands)?;
    // And each solid it states that OCCT doesn't know, and what refers to one it does and is gone
    // by.
    left_out.extend(stated.owed.difference(&solids));
    left_out.extend(stated.passed_by(&over, &solids));
    let numbered = reading.as_mut().transfer(MAX_STEP_PLACES).map_err(thrown)?;
    let left = match after(&reading, numbered, &stands)? {
        Ok(left) => left,
        Err(fault) => return Err(refused(&reading, fault)),
    };
    for entity in left {
        left_out.insert(reading.number(entity).map_err(thrown)?);
    }
    let shapes = (0..reading.shapes())
        .map(|n| shape(&reading, n))
        .collect::<Result<Vec<_>, Failure>>()?;
    let solids = (0..reading.solids())
        .map(|n| placed(&reading, n, &shapes))
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(StepRead {
        shapes,
        solids,
        loose: counts(&reading.counts().map_err(thrown)?).loose,
        uses,
        left_out: StepLeftOut::of(&left_out),
        unknown: unknown(&stated)?,
        triangulated: stated.triangulated,
        other_files: reading.other_files().map_err(thrown)?,
    })
}

/// Where the file, which states what's `stated`, puts its solids; or what keeps it from being
/// transferred at all.
fn before(
    stated: &Stated,
    over: &BTreeSet<u32>,
    mut reading: Pin<&mut ffi::StepReading>,
) -> Result<Result<Stands, StepFault>, Failure> {
    for &kind in stated.kinds.keys() {
        let name = ffi::step_name(kind).map_err(thrown)?;
        if !name.is_empty() && name != kind {
            let what = format!("it calls a kind of entity {kind}, STEP's short name for it");
            return Ok(Err(StepFault::Damaged { what }));
        }
    }
    for noted in reading.noted().map_err(thrown)? {
        if let Some(fault) = rules::note_fault(&reading.note(noted).map_err(thrown)?) {
            return Ok(Err(fault));
        }
    }
    if let Some(what) = stated.unlike(&reading.statements().map_err(thrown)?) {
        return Ok(Err(StepFault::Damaged { what }));
    }
    let far = reading.far_point(MAX_STEP_COORDINATE).map_err(thrown)?;
    if far.entity != 0 {
        return Ok(Err(StepFault::FarPoint {
            entity: far.entity,
            value: far.value,
        }));
    }
    let links = reading.links().map_err(thrown)?;
    let assembly = Assembly::new(links, &reading.stated().map_err(thrown)?);
    if let Some(fault) = assembly.fault() {
        return Ok(Err(fault));
    }
    let reached = assembly.reached(&reading.as_mut().roots().map_err(thrown)?);
    let units = reading.units().map_err(thrown)?;
    let entities: Vec<u32> = reached.entities.iter().copied().collect();
    let shared = reading.shared(&entities).map_err(thrown)?;
    let fault = reached
        .units_fault(&units, &shared, |entity| reading.as_mut().angle_in(entity))
        .map_err(thrown)?;
    if let Some(fault) = fault {
        return Ok(Err(fault));
    }
    let facts = facts(over, reading, &assembly, reached, &units)?;
    Ok(places::stands(&assembly, &facts).and_then(|stands| {
        let solids = stands.solids();
        if solids > u64::from(MAX_STEP_SOLIDS) {
            return Err(StepFault::TooManySolids { solids });
        }
        Ok(stands)
    }))
}

/// The kinds OCCT has no name for that statements are `stated` to be of.
fn unknown(stated: &Stated) -> Result<StepUnknown, Failure> {
    let mut all = BTreeMap::new();
    for (&kind, &statements) in &stated.kinds {
        if ffi::step_name(kind).map_err(thrown)?.is_empty() {
            all.insert(kind, statements);
        }
    }
    Ok(StepUnknown::of(&all))
}

/// What the file, of whose statements those `over` a solid refer to one, says of where
/// `assembly`'s solids stand.
fn facts(
    over: &BTreeSet<u32>,
    mut reading: Pin<&mut ffi::StepReading>,
    assembly: &Assembly,
    reached: Reached,
    units: &[ffi::StepUnits],
) -> Result<Facts, Failure> {
    let mut placements = BTreeMap::new();
    for &one in &reached.placements {
        let goes_by = reading.as_mut().placement(one.entity, one.from, one.to);
        placements.insert(one, goes_by.map_err(thrown)?);
    }
    // Each once, however many parts it's the shape of.
    let roots = reached.roots.iter();
    let shapes: BTreeSet<u32> = roots.flat_map(|&root| assembly.shapes_of(root)).collect();
    let mut frames = BTreeMap::new();
    for shape in shapes {
        let of_it = reading.as_mut().frames_in(shape).map_err(thrown)?;
        frames.insert(shape, of_it);
    }
    let uses = reading.uses().map_err(thrown)?;
    let mut refer = BTreeSet::new();
    for end in uses.iter().flat_map(|one| [one.first, one.second]) {
        if end != 0 && over.contains(&reading.number(end).map_err(thrown)?) {
            refer.insert(end);
        }
    }
    Ok(Facts {
        reached,
        units: units
            .iter()
            .map(|one| (one.representation, one.length))
            .collect(),
        placements,
        frames,
        uses,
        over: refer,
    })
}

/// What became of the uses of a shape that are `stated`, counted, and the numbers of those left
/// out, one that isn't written as its kind is among them; refused if the text states a use that
/// `stands` has no account of, or it goes by one that the text doesn't state ([`uses`], the rule).
fn account(
    stated: &Stated,
    mut reading: Pin<&mut ffi::StepReading>,
    stands: &Stands,
) -> Result<(StepUses, BTreeSet<u32>), Failure> {
    let mut misread = BTreeSet::new();
    for noted in reading.as_mut().noted_uses().map_err(thrown)? {
        if rules::note_fault(&reading.note(noted).map_err(thrown)?).is_some() {
            misread.insert(noted.entity);
        }
    }
    let accounted = stands.uses().iter();
    let accounted = accounted
        .map(|(entity, fate)| {
            let number = reading.number(entity).map_err(thrown)?;
            // What one not written as its kind is says isn't known, whatever it was taken for.
            let is_lost = misread.contains(&entity) && stated.uses.contains(&number);
            Ok((number, if is_lost { Fate::Left } else { fate }))
        })
        .collect::<Result<BTreeMap<u32, Fate>, Failure>>()?;
    uses::account(&stated.uses, &accounted).map_err(|entity| {
        Failure::new(Refusal::StepNotRead {
            fault: StepFault::Unaccounted { entity },
        })
    })
}

/// The solids that came to not every place the file gives them; or what keeps those transferred
/// from being gone through: too many, no order to number them in, or one that isn't where the
/// file puts it.
fn after(
    reading: &ffi::StepReading,
    numbered: bool,
    stands: &Stands,
) -> Result<Result<BTreeSet<u32>, StepFault>, Failure> {
    // One a drawing brings again where it stands is the same solid, so they're counted placed;
    // but past the places an assembly may have, none was gone through to be.
    let all = reading.counts().map_err(thrown)?.solids;
    let solids = if all > MAX_STEP_PLACES {
        all
    } else {
        u64::from(reading.solids())
    };
    if solids > u64::from(MAX_STEP_SOLIDS) {
        return Ok(Err(StepFault::TooManySolids { solids }));
    }
    if !numbered {
        return Ok(Err(StepFault::Unnumbered));
    }
    let came = (0..reading.solids())
        .map(|n| {
            let shape = reading.shape_of(n).map_err(thrown)?;
            Ok((reading.entity(shape).map_err(thrown)?, place(reading, n)?))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    Ok(stands.left(&reading.stated().map_err(thrown)?, &came))
}

/// Where the `n`th solid is.
fn place(reading: &ffi::StepReading, n: u32) -> Result<StepPlace, Failure> {
    let ffi::StepPlaced { rows } = reading.place(n).map_err(thrown)?;
    Ok(StepPlace(
        [0, 1, 2].map(|row| [0, 1, 2, 3].map(|k| rows[4 * row + k])),
    ))
}

/// What came of the `n`th shape: the solid, or why it isn't sound.
fn shape(reading: &ffi::StepReading, n: u32) -> Result<StepShape, Failure> {
    let entity = reading.entity(n).map_err(thrown)?;
    let ffi::StepProduct { name, id } = reading.product(n).map_err(thrown)?;
    let came = if reading.came(n).map_err(thrown)? {
        solid(reading, n)?
    } else {
        StepCame::Otherwise(counts(&reading.came_as(n).map_err(thrown)?))
    };
    Ok(StepShape {
        entity: reading.number(entity).map_err(thrown)?,
        product: if name.trim().is_empty() { id } else { name },
        came,
    })
}

/// The `n`th shape's solid, or why it isn't sound. One that's invalid once its B-rep is read
/// back may only have healed edges a last digit past their tolerances, so it's settled, and
/// sent if that makes it valid.
fn solid(reading: &ffi::StepReading, n: u32) -> Result<StepCame, Failure> {
    if !reading.closed(n).map_err(thrown)? {
        return Ok(StepCame::Faulty(SolidFault::Open));
    }
    match as_sent(reading, n, false)? {
        StepCame::Faulty(SolidFault::Invalid) => as_sent(reading, n, true),
        came => Ok(came),
    }
}

/// The `n`th shape's solid, `settled` or as it came, or why it isn't sound. Its B-rep is read
/// back as the kernel reads one, so what's measured is what's sent. What the kernel refuses of
/// it is the solid's fault, and the rest of the file's solids still come; a worker short of
/// memory, or broken, is the read's.
fn as_sent(reading: &ffi::StepReading, n: u32, settled: bool) -> Result<StepCame, Failure> {
    let brep = sealed(&reading.brep(n, settled).map_err(thrown)?)?;
    measured(brep).or_else(of_the_solid)
}

/// `failure`, of a solid measured, as the solid's fault, or as the request's.
fn of_the_solid(failure: Failure) -> Result<StepCame, Failure> {
    match failure.kind() {
        FailureKind::InvalidInput | FailureKind::KernelFailed | FailureKind::InvalidResult => {
            Ok(StepCame::Faulty(SolidFault::Refused(Box::new(failure))))
        }
        FailureKind::UnknownOp
        | FailureKind::Internal
        | FailureKind::ResourceExhausted
        | FailureKind::Unavailable => Err(failure),
    }
}

/// OCCT's bytes of a solid with the checksum the kernel's have.
fn sealed(brep: &cxx::UniquePtr<cxx::CxxString>) -> Result<Vec<u8>, Failure> {
    let Some(brep) = brep.as_ref() else {
        return Err(super::internal("the STEP reader returned no solid"));
    };
    Ok(silico_kernel::seal_brep(brep.as_bytes()))
}

/// The solid of `brep`, measured and described if it's sound, each value one the core takes.
fn measured(brep: Vec<u8>) -> Result<StepCame, Failure> {
    let of_kernel = |refused: KernelError| super::failure(refused);
    let shape: Shape = silico_kernel::from_brep(&brep).map_err(of_kernel)?;
    let tolerance = silico_kernel::max_tolerance(&shape).map_err(of_kernel)?;
    if tolerance > MAX_STEP_TOLERANCE {
        return Ok(StepCame::Faulty(SolidFault::Tolerance { tolerance }));
    }
    if !shape.is_valid().map_err(of_kernel)? {
        return Ok(StepCame::Faulty(SolidFault::Invalid));
    }
    let summary = silico_kernel::summarize(&shape).map_err(of_kernel)?;
    check_finite(&summary)?;
    if let Some(fault) = unsound(&summary) {
        return Ok(StepCame::Faulty(fault));
    }
    let description = silico_kernel::describe_whole(&shape).map_err(of_kernel)?;
    check_description(1, &description)?;
    Ok(StepCame::Solid(Box::new(ReadSolid {
        description,
        topology: silico_kernel::topology_of(&shape).map_err(of_kernel)?,
        shape: ShapeData::checked(Blob::inline(brep), true),
        summary,
    })))
}

/// The `n`th solid: which of `shapes` it is, and where. One whose shape's box, there, reaches
/// past a kilometre is measured there, since the box may reach further than the solid.
fn placed(reading: &ffi::StepReading, n: u32, shapes: &[StepShape]) -> Result<StepSolid, Failure> {
    let shape = reading.shape_of(n).map_err(thrown)?;
    let place = place(reading, n)?;
    let bounds = match shapes.get(shape as usize).map(|shape| &shape.came) {
        Some(StepCame::Solid(solid)) => solid.summary.bounds,
        _ => None,
    };
    let far = match bounds {
        Some(bounds) if place.reach(bounds) > MAX_LENGTH => {
            let there = sealed(&reading.brep_there(n).map_err(thrown)?)?;
            silico_kernel::from_brep(&there)
                .and_then(|there| silico_kernel::summarize(&there))
                .map_err(super::failure)?
                .bounds
                .map(|bounds| StepPlace::HERE.reach(bounds))
                .filter(|&reach| reach > MAX_LENGTH)
        }
        _ => None,
    };
    Ok(StepSolid { shape, place, far })
}

fn counts(counts: &ffi::StepCounts) -> ShapeCounts {
    ShapeCounts {
        solids: counts.solids,
        loose: LooseShapes {
            shells: counts.shells,
            faces: counts.faces,
            wires: counts.wires,
            edges: counts.edges,
            vertices: counts.vertices,
        },
    }
}

/// The file refused for `fault`, its entities by the file's own numbers.
fn refused(reading: &ffi::StepReading, fault: StepFault) -> Failure {
    match rules::by_number(fault, |index| reading.number(index)) {
        Ok(fault) => Failure::new(Refusal::StepNotRead { fault }),
        Err(threw) => thrown(threw),
    }
}

fn thrown(e: cxx::Exception) -> Failure {
    super::failure(KernelError::from(e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_kernel_refuses_of_a_solid_is_its_fault_and_a_workers_trouble_is_the_reads() {
        let not_finite = Failure::new(Refusal::NotFinite {
            quantity: "area".to_owned(),
            value: f64::INFINITY,
        });
        assert_eq!(
            of_the_solid(not_finite.clone()),
            Ok(StepCame::Faulty(SolidFault::Refused(Box::new(not_finite))))
        );
        let broken = Failure::new(Refusal::Internal {
            what: "the reader returned no solid".to_owned(),
        });
        let out_of_memory = Failure::new(Refusal::OutOfMemory);
        for of_the_read in [broken, out_of_memory] {
            assert_eq!(of_the_solid(of_the_read.clone()), Err(of_the_read));
        }
    }
}
