//! The STEP worker: OCCT's STEP writer (docs/ports/step-export.md) and reader
//! (docs/ports/step-import.md) in a process of its own (silico-kernel's
//! `silico-step-worker`), so the kernel worker carries none of STEP's toolkits, and a hostile
//! file has no other worker's work to take with it. `export` writes STEP through a
//! [`StepExporter`], and a STEP file is read through a [`StepReader`]: the STEP worker, started
//! for each file ([`StepWorkers`]; files are rare, and a fresh process for each is
//! deterministic by construction), or a test's stand-in (the fake kernel, with the `fake`
//! feature).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use silico_protocol::{Blob, ExportStep, Generation, StepFile, StepRead};

use crate::Error;
use crate::kernel::KernelRequest;
use crate::worker::{Executable, Worker, WorkerKind, lock};

/// The environment variable naming the STEP worker executable, for when it isn't next to the
/// running one.
pub const STEP_WORKER_ENV: &str = "SILICO_STEP_WORKER";

/// What writes `export`'s STEP files.
pub trait StepExporter: Send + Sync {
    /// `export` written as one STEP file, and the identity of what wrote it (the STEP
    /// worker's build, as a kernel's identity is its worker's: an export's bytes are its
    /// writer's), checked as [`KernelRequest::export_step`] checks a reply. Once the writing
    /// has started, `started` is given what stops it (the worker killed), which a cancel or
    /// the session's close calls (decision 34): stopped, it answers an error, never a file.
    fn export_step(
        &self,
        export: ExportStep,
        started: &dyn Fn(StepStop),
    ) -> Result<(StepFile, String), Error>;
}

/// A shared exporter writes as it does.
impl<T: StepExporter + ?Sized> StepExporter for Arc<T> {
    fn export_step(
        &self,
        export: ExportStep,
        started: &dyn Fn(StepStop),
    ) -> Result<(StepFile, String), Error> {
        (**self).export_step(export, started)
    }
}

/// What reads STEP files.
pub trait StepReader: Send + Sync {
    /// `file`, a STEP file's bytes, read to its solids, and the identity of what read it (the
    /// STEP worker's build: what a file reads as is its reader's), checked as
    /// [`KernelRequest::read_step`] checks a reply. Once the reading has started, `started` is
    /// given what stops it, as an export's is ([`StepExporter::export_step`]).
    fn read_step(
        &self,
        file: Blob,
        started: &dyn Fn(StepStop),
    ) -> Result<(StepRead, String), Error>;
}

/// A shared reader reads as it does.
impl<T: StepReader + ?Sized> StepReader for Arc<T> {
    fn read_step(
        &self,
        file: Blob,
        started: &dyn Fn(StepStop),
    ) -> Result<(StepRead, String), Error> {
        (**self).read_step(file, started)
    }
}

/// What stops a STEP export or read under way (`started`, of [`StepExporter::export_step`] and
/// [`StepReader::read_step`]).
pub struct StepStop(Box<dyn Fn() + Send + Sync>);

impl StepStop {
    pub fn new(stop: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Box::new(stop))
    }

    /// Stops the export or the read.
    pub fn stop(&self) {
        (self.0)();
    }
}

/// The STEP worker, found once (the one [`STEP_WORKER_ENV`] names, or `silico-step-worker`
/// beside the running executable) and started for each export and each read, then stopped. Not
/// found, or not startable, either is `worker_unavailable`, saying how to build or name it.
#[derive(Default)]
pub struct StepWorkers {
    /// The executable, once found: its identity, and its stamp, so a build replaced under a
    /// running Silico is refused, not taken as this one.
    found: Mutex<Option<Arc<Executable>>>,
}

impl StepWorkers {
    pub fn new() -> Self {
        Self::default()
    }

    fn executable(&self) -> Result<Arc<Executable>, Error> {
        let mut found = lock(&self.found);
        if let Some(exe) = found.as_ref() {
            return Ok(Arc::clone(exe));
        }
        let exe = Executable::of(&worker_path()?, WorkerKind::Step)?;
        *found = Some(Arc::clone(&exe));
        Ok(exe)
    }

    /// `request` run on a worker started for it, and that worker's identity; `started` given
    /// what kills it, once it's running.
    fn run<T>(
        &self,
        request: KernelRequest<T>,
        started: &dyn Fn(StepStop),
    ) -> Result<(T, String), Error> {
        let exe = self.executable()?;
        let mut worker = exe.spawn()?;
        let killer = worker.killer();
        started(StepStop::new(move || {
            killer.kill();
        }));
        let result = request.run_on(&mut worker, Generation(0))?;
        Ok((result, exe.identity().to_owned()))
    }
}

impl StepExporter for StepWorkers {
    fn export_step(
        &self,
        export: ExportStep,
        started: &dyn Fn(StepStop),
    ) -> Result<(StepFile, String), Error> {
        self.run(KernelRequest::export_step(export)?, started)
    }
}

impl StepReader for StepWorkers {
    fn read_step(
        &self,
        file: Blob,
        started: &dyn Fn(StepStop),
    ) -> Result<(StepRead, String), Error> {
        self.run(KernelRequest::read_step(file)?, started)
    }
}

/// One STEP worker, for tests and tools: started at once and kept for its requests.
pub struct StepWorker {
    worker: Worker,
}

impl StepWorker {
    /// The STEP worker [`STEP_WORKER_ENV`] names, or `silico-step-worker` beside the running
    /// executable (or one directory up, where a test binary's worker is).
    pub fn start() -> Result<Self, Error> {
        Self::start_worker(&worker_path()?)
    }

    /// The STEP worker at `exe`.
    pub fn start_worker(exe: &Path) -> Result<Self, Error> {
        Ok(Self {
            worker: Worker::spawn_as(exe, WorkerKind::Step)?,
        })
    }

    /// [`KernelRequest::export_step`], run on this worker.
    pub fn export_step(&mut self, export: ExportStep) -> Result<StepFile, Error> {
        KernelRequest::export_step(export)?.run_on(&mut self.worker, Generation(0))
    }

    /// [`KernelRequest::read_step`], run on this worker.
    pub fn read_step(&mut self, file: Blob) -> Result<StepRead, Error> {
        KernelRequest::read_step(file)?.run_on(&mut self.worker, Generation(0))
    }
}

/// The STEP worker executable: [`STEP_WORKER_ENV`], or `silico-step-worker` next to the
/// running executable.
pub fn worker_path() -> Result<PathBuf, Error> {
    crate::worker::worker_path(
        STEP_WORKER_ENV,
        "silico-step-worker",
        "STEP worker",
        "cargo build -p silico-kernel --bin silico-step-worker",
    )
}
