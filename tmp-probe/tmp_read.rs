//! Reads the STEP file given by one STEP worker and prints how long it took.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use silico_core::step_worker::{StepReader, StepWorkers};
use silico_protocol::{Blob, StepCame};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let (size, start) = (bytes.len(), std::time::Instant::now());
    let read = StepWorkers::new().read_step(Blob::inline(bytes), &|_| {});
    let took = start.elapsed().as_millis();
    match read {
        Ok((read, _)) => {
            let mut volume = 0.0;
            let (mut faces, mut brep) = (0, 0);
            let mut other = Vec::new();
            for (_, shape) in read.placed() {
                match &shape.came {
                    StepCame::Solid(s) => {
                        volume += s.summary.volume;
                        faces += s.summary.faces;
                        brep += s.shape.brep().as_bytes().len();
                    }
                    c => other.push(format!("{c:?}")),
                }
            }
            other.truncate(2);
            println!("{path}: {size} bytes, {took} ms, {} shapes at {} places, {volume} mm3, {faces} faces, {brep} brep bytes, others {other:?}, loose {:?}, {:?}, left out {:?}, triangulated {}", read.shapes.len(), read.solids.len(), read.loose, read.uses, read.left_out, read.triangulated);
        }
        Err(e) => println!("{path}: {size} bytes, {took} ms: {e}"),
    }
}
