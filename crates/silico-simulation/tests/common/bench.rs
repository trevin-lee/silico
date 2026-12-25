//! A bench for a solve: the real worker, a small program in the solver's place
//! (src/bin/silico-simulation-test-program.rs), a directory where its solves run, and the
//! check that each leaves no process and no directory.
#![allow(dead_code)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use silico_core::Error;
use silico_core::simulation_worker::{
    CCX_ENV, SimulationWorkers, SolveLimits, SolverOutput, Solving,
};
use silico_core::worker::WorkerKiller;
use silico_protocol::Blob;

use crate::wait::{UNREACHED, WAIT};

pub const WORKER: &str = env!("CARGO_BIN_EXE_silico-simulation-worker");
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_silico-simulation-test-program");

pub const BRACKET: Solving<'static> = Solving {
    id: "y0000001",
    name: "Bracket under load",
    nodes: 120_608,
    elements: 75_906,
};

/// `ccx`: the one [`CCX_ENV`] names, or the one `pixi run ccx` left in this checkout.
pub fn ccx() -> PathBuf {
    let ccx = std::env::var_os(CCX_ENV).map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/ccx/ccx")),
        PathBuf::from,
    );
    assert!(
        ccx.is_file(),
        "no CalculiX solver at {}: build it with pixi run ccx, or name one with {CCX_ENV}",
        ccx.display()
    );
    ccx
}

/// Limits no test here reaches.
pub const AMPLE: SolveLimits = SolveLimits {
    time: UNREACHED,
    memory_share: 1.0,
};

/// Where a test's solves run, and beside it what they say.
pub struct Bench {
    root: PathBuf,
    /// Removes it, where this test made it.
    _made: Option<tempfile::TempDir>,
}

impl Bench {
    pub fn new() -> Self {
        let made = tempfile::tempdir().unwrap();
        std::fs::create_dir(made.path().join("solves")).unwrap();
        Self {
            root: made.path().to_owned(),
            _made: Some(made),
        }
    }

    /// One another process made.
    pub fn at(root: PathBuf) -> Self {
        Self { root, _made: None }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn solves(&self) -> PathBuf {
        self.root.join("solves")
    }

    /// Where a deck's `pid` line writes, outside the directory it runs in.
    pub fn pid_file(&self) -> PathBuf {
        self.root.join("pid")
    }

    pub fn workers(&self, limits: SolveLimits) -> SimulationWorkers {
        self.workers_running(Path::new(PROGRAM)).within(limits)
    }

    /// Workers running `program` in the solver's place, within [`AMPLE`] limits.
    pub fn workers_running(&self, program: &Path) -> SimulationWorkers {
        SimulationWorkers::at(Path::new(WORKER), program)
            .unwrap()
            .in_directory(&self.solves())
            .within(AMPLE)
    }

    /// Workers running a shell script in the solver's place.
    pub fn workers_running_script(&self, body: &str) -> SimulationWorkers {
        let script = self.root.join("ccx");
        std::fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        self.workers_running(&script)
    }

    /// `deck` run by the test program, `started` given what stops it, with nothing left once
    /// it has ended.
    pub fn run(
        &self,
        deck: &str,
        files: &[&str],
        limits: SolveLimits,
        started: &dyn Fn(WorkerKiller),
    ) -> Result<SolverOutput, Error> {
        let deck = Blob::inline(deck.as_bytes().to_vec());
        let output = self.workers(limits).solve(deck, files, BRACKET, started);
        self.assert_nothing_left();
        output
    }

    /// `deck` run within [`AMPLE`] limits by a solve nobody stops.
    pub fn solve(&self, deck: &str, files: &[&str]) -> Result<SolverOutput, Error> {
        self.run(deck, files, AMPLE, &|_| {})
    }

    /// No directory of a solve, and, where its deck said its process ID, no process.
    pub fn assert_nothing_left(&self) {
        let left: Vec<_> = std::fs::read_dir(self.solves()).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
        if let Ok(pid) = std::fs::read_to_string(self.pid_file()) {
            // The core's kill of the group doesn't wait for the solver to be gone.
            within_wait(&format!("process {pid} gone"), || !runs(&pid));
        }
    }
}

/// This machine's memory, in bytes, as the system says it.
#[cfg(target_os = "linux")]
pub fn machine_memory() -> u64 {
    let info = std::fs::read_to_string("/proc/meminfo").unwrap();
    let total = info.lines().find_map(|line| line.strip_prefix("MemTotal:"));
    let total = total.unwrap().trim().strip_suffix(" kB").unwrap();
    total.parse::<u64>().unwrap() * 1024
}

/// Whether process `pid` runs: not gone, nor a zombie its new parent hasn't reaped.
pub fn runs(pid: &str) -> bool {
    let state = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    let state = String::from_utf8(state.stdout).unwrap();
    !state.trim().is_empty() && !state.trim().starts_with('Z')
}

pub fn within_wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < deadline, "not in {WAIT:?}: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}
