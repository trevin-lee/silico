//! The core's typed layer over a fresh kernel worker.
#![allow(dead_code)]

use std::path::Path;

use silico_core::kernel::KernelWorker;
use silico_core::mesh_worker::MeshWorkers;
use silico_core::step_worker::StepWorker;

/// A newly started kernel worker.
pub fn kernel() -> KernelWorker {
    KernelWorker::start_worker(Path::new(env!("CARGO_BIN_EXE_silico-kernel-worker"))).unwrap()
}

/// A newly started STEP worker.
pub fn step() -> StepWorker {
    StepWorker::start_worker(Path::new(env!("CARGO_BIN_EXE_silico-step-worker"))).unwrap()
}

/// The mesh worker, started for each mesh.
pub fn mesher() -> MeshWorkers {
    MeshWorkers::at(Path::new(env!("CARGO_BIN_EXE_silico-mesh-worker"))).unwrap()
}
