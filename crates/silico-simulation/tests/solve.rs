//! How each solver ends, and what the core says of it (docs/design/simulation.md, section
//! 10.4). Every solve here also leaves no process and no directory.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use silico_core::simulation_worker::{Left, SimulationWorkers, SolveLimits, Solving};
use silico_core::worker::WorkerKiller;
use silico_core::{Error, ErrorCode};
use silico_protocol::{Blob, MemoryWatch};

use crate::wait::{UNREACHED, WAIT};

pub const WORKER: &str = env!("CARGO_BIN_EXE_silico-simulation-worker");
pub const PROGRAM: &str = env!("CARGO_BIN_EXE_silico-simulation-test-program");

pub const BRACKET: Solving<'static> = Solving {
    feature: "y0000001",
    study: "y0000001 \"Bracket under load\"",
    nodes: 120_608,
    elements: 75_906,
};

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
        SimulationWorkers::at(Path::new(WORKER), Path::new(PROGRAM))
            .unwrap()
            .in_directory(&self.solves())
            .within(limits)
    }

    /// `deck` run by the test program, `started` given what stops it, with nothing left once
    /// it has ended.
    pub fn run(
        &self,
        deck: &str,
        files: &[&str],
        limits: SolveLimits,
        started: &dyn Fn(WorkerKiller),
    ) -> Result<Left, Error> {
        let deck = Blob::inline(deck.as_bytes().to_vec());
        let left = self.workers(limits).solve(deck, files, BRACKET, started);
        self.assert_nothing_left();
        left
    }

    fn solve(&self, deck: &str, files: &[&str]) -> Result<Left, Error> {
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
    let deadline = std::time::Instant::now() + WAIT;
    while !done() {
        assert!(
            std::time::Instant::now() < deadline,
            "not in {WAIT:?}: {what}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// `error` is this study's, of this kind, saying this.
fn assert_error(error: &Error, code: ErrorCode, parameter: Option<&str>, message: &str) {
    assert_eq!(error.code(), code, "{error}");
    assert_eq!(error.parameter(), parameter, "{error}");
    assert_eq!(error.feature(), Some("y0000001"), "{error}");
    assert!(error.suggestion().is_some(), "{error}");
    // Its times are the machine's: `after 0.3 s` reads `after … s`.
    let mut said = error.message().to_owned();
    if let Some((before, after)) = said.clone().split_once("after ")
        && let Some((_, rest)) = after.split_once(" s")
    {
        said = format!("{before}after … s{rest}");
    }
    assert_eq!(said, message, "{error}");
}

#[test]
fn a_solver_gets_one_thread_a_private_directory_and_nothing_else_of_silicos() {
    let bench = Bench::new();
    let left = bench.solve("environment", &[]).unwrap();
    let mut lines = left.said.lines();
    assert_eq!(lines.next(), Some("argument -i"));
    assert_eq!(lines.next(), Some("argument job"));
    let directory = lines.next().unwrap().strip_prefix("directory ").unwrap();
    // Links resolved, as the system gives a process its directory (macOS's /var is one).
    assert_eq!(
        Path::new(directory).parent(),
        Some(bench.solves().canonicalize().unwrap().as_path())
    );
    assert_eq!(
        lines.collect::<Vec<_>>(),
        [
            "mode 700",
            "variable CCX_NPROC_EQUATION_SOLVER=1",
            "variable CCX_NPROC_RESULTS=1",
            "variable CCX_NPROC_STIFFNESS=1",
            "variable OMP_NUM_THREADS=1",
            "variable OPENBLAS_NUM_THREADS=1",
            // The worker's socket isn't among them.
            "other descriptors 0",
        ]
    );
}

#[test]
fn a_solver_starts_with_no_floating_point_trap_on() {
    let left = Bench::new().solve("traps", &[]).unwrap();
    assert_eq!((left.exit, left.said.trim()), (0, "[NaN, inf, inf]"));
}

#[test]
fn what_a_solver_prints_and_writes_comes_back_with_the_code_it_ended_with() {
    let bench = Bench::new();
    let deck = "say Job finished\ncomplain careful\nwrite job.frd 1C\nwrite job.dat \nexit 3";
    let left = bench
        .solve(deck, &["job.frd", "spooles.out", "job.dat", "job.inp"])
        .unwrap();
    assert_eq!(left.exit, 3);
    assert_eq!(left.said, "Job finished\n");
    assert_eq!(left.complained, "careful\n");
    let some = |text: &str| Some(Blob::inline(text.as_bytes().to_vec()));
    assert_eq!(left.files, [some("1C"), None, some(""), some(deck)]);
    // The disk's room by another program, to within what else is written meanwhile.
    let df = std::process::Command::new("df")
        .args(["-Pk"])
        .arg(bench.solves())
        .output()
        .unwrap();
    let df = String::from_utf8(df.stdout).unwrap();
    let room: u64 = df
        .lines()
        .last()
        .unwrap()
        .split_whitespace()
        .nth(3)
        .unwrap()
        .parse()
        .unwrap();
    let apart = left.free.abs_diff(room * 1024);
    assert!(apart < 5_000_000_000, "{} and {}", left.free, room * 1024);
}

#[test]
fn half_a_file_comes_back_as_it_was_left_and_as_no_answer_by_itself() {
    // `ccx` exits with 0 for results a full disk cut short, so only their reader can tell.
    let left = Bench::new()
        .solve(
            "say Job finished\nwrite job.frd  -1         1 0.00",
            &["job.frd"],
        )
        .unwrap();
    assert_eq!(left.exit, 0);
    let half = left.files[0].as_ref().unwrap();
    assert_eq!(half.as_bytes(), b" -1         1 0.00");
}

#[test]
fn a_solver_that_never_ends_is_stopped_at_its_time() {
    let bench = Bench::new();
    // Once before, so the time isn't spent on macOS checking new programs.
    bench.solve("exit 0", &[]).unwrap();
    let limits = SolveLimits {
        time: Duration::from_secs(5),
        ..AMPLE
    };
    let stop = format!("signal {}", rustix::process::Signal::STOP.as_raw());
    for last in ["sleep", "babble", &stop] {
        let deck = format!("pid {}\n{last}", bench.pid_file().display());
        let error = bench.run(&deck, &["job.frd"], limits, &|_| {}).unwrap_err();
        assert_error(
            &error,
            ErrorCode::WorkerTimeout,
            None,
            "y0000001 \"Bracket under load\": the solve didn't finish in 5.0 s",
        );
        std::fs::remove_file(bench.pid_file()).expect("the program ran");
    }
}

#[test]
#[cfg(target_os = "linux")]
fn a_solver_past_its_memory_is_stopped_saying_what_it_held() {
    const MIB: u64 = 1024 * 1024;
    let info = std::fs::read_to_string("/proc/meminfo").unwrap();
    let total = info.lines().find_map(|line| line.strip_prefix("MemTotal:"));
    let total = total.unwrap().trim().strip_suffix(" kB").unwrap();
    let total = total.parse::<u64>().unwrap() * 1024;
    let limits = SolveLimits {
        memory_share: (64 * MIB) as f64 / total as f64,
        ..AMPLE
    };
    let bench = Bench::new();
    // Eight times the bound, and then it would wait.
    let deck = format!("pid {}\ngrow 512", bench.pid_file().display());
    let error = bench.run(&deck, &["job.frd"], limits, &|_| {}).unwrap_err();
    assert_eq!(error.code(), ErrorCode::ResourceExhausted, "{error}");
    assert_eq!(error.parameter(), Some("mesh.size"), "{error}");
    assert!(
        error.message().contains("the solve was stopped at 0."),
        "{error}"
    );
    let held = error.cause().unwrap().strip_prefix("it held ").unwrap();
    let held = held.split_once(' ').unwrap().0.replace(',', "");
    let held = held.parse::<u64>().unwrap();
    assert!((64 * MIB..600 * MIB).contains(&held), "{error}");
    assert!(bench.pid_file().exists());

    // Under the same bound, one that takes less is measured and left alone.
    let limits = SolveLimits {
        memory_share: 0.5,
        ..AMPLE
    };
    let left = bench.run("hold 32\nexit 0", &[], limits, &|_| {}).unwrap();
    let MemoryWatch::Watched { bound, .. } = left.memory else {
        panic!("{:?}", left.memory);
    };
    assert!(bound.abs_diff(total / 2) <= 1, "{bound} of {total}");
}

#[test]
#[cfg(not(target_os = "linux"))]
fn a_solver_whose_memory_nobody_measured_says_so() {
    // Any bound at all: nothing is measured, so nothing is stopped.
    let limits = SolveLimits {
        memory_share: f64::MIN_POSITIVE,
        ..AMPLE
    };
    let left = Bench::new()
        .run("hold 64\nexit 0", &[], limits, &|_| {})
        .unwrap();
    assert_eq!(left.memory, MemoryWatch::NotMeasured);
}

#[test]
fn a_solver_killed_by_nobody_ran_out_of_memory_and_one_that_faulted_crashed() {
    let bench = Bench::new();
    let killed = bench
        .solve("say solving\nsignal 9", &["job.frd"])
        .unwrap_err();
    assert_error(
        &killed,
        ErrorCode::ResourceExhausted,
        Some("mesh.size"),
        "y0000001 \"Bracket under load\": the solver was killed after … s, most likely by the \
         system for want of memory; 120,608 nodes and 75,906 elements need more",
    );
    assert_eq!(killed.cause(), Some("ccx was killed by signal 9 (SIGKILL)"));

    let crashed = bench
        .solve("say solving\ncomplain at node 7\nsignal 11", &["job.frd"])
        .unwrap_err();
    assert_error(
        &crashed,
        ErrorCode::WorkerCrashed,
        None,
        "y0000001 \"Bracket under load\": the solver crashed after … s",
    );
    assert_eq!(
        crashed.cause(),
        Some("ccx was killed by signal 11 (SIGSEGV); its last output:\nat node 7")
    );
}

#[test]
fn a_solver_that_was_refused_memory_says_so_in_two_ways() {
    let bench = Bench::new();
    let refused = "y0000001 \"Bracket under load\": the solver ran out of memory after … s; \
                   120,608 nodes and 75,906 elements need more";
    for deck in [
        "say *ERROR in u_calloc: error allocating memory\nexit 16",
        "complain ALLOCATE failure : bytes 800\nexit 255",
    ] {
        let error = bench.solve(deck, &["job.frd"]).unwrap_err();
        assert_error(
            &error,
            ErrorCode::ResourceExhausted,
            Some("mesh.size"),
            refused,
        );
    }
    // 255 without those words is a matrix it couldn't solve, for the answer's reader to say.
    let left = bench
        .solve(
            "say *ERROR in spooles\nwrite spooles.out singular\nexit 255",
            &["spooles.out"],
        )
        .unwrap();
    assert_eq!(left.exit, 255);
    assert_eq!(left.files[0].as_ref().unwrap().as_bytes(), b"singular");
}

#[test]
fn a_solver_that_closed_its_streams_is_still_waited_for() {
    let left = Bench::new()
        .solve(
            "say before\nclose\nwrite job.frd late\nexit 5",
            &["job.frd"],
        )
        .unwrap();
    assert_eq!((left.exit, left.said.as_str()), (5, "before\n"));
    assert_eq!(left.files[0].as_ref().unwrap().as_bytes(), b"late");
}

#[test]
fn a_solver_that_printed_more_than_is_kept_gives_no_answer() {
    // What was dropped could hold the complaint that tells a refused deck.
    let bench = Bench::new();
    let error = bench.solve("print 17\nexit 0", &[]).unwrap_err();
    assert_error(
        &error,
        ErrorCode::Internal,
        None,
        "y0000001 \"Bracket under load\": the solver printed more than Silico keeps",
    );
    assert_eq!(
        error.cause(),
        Some("17,825,792 bytes, and 16,777,216 are kept")
    );
    // The most that is kept, in full.
    let left = bench.solve("print 16\nexit 0", &[]).unwrap();
    assert_eq!(left.said.len(), 16 * 1024 * 1024);
}

#[test]
fn results_no_reply_can_carry_ask_for_fewer_nodes() {
    let error = Bench::new()
        .solve("hole job.frd 536870912", &["job.frd"])
        .unwrap_err();
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error}");
    assert_eq!(error.parameter(), Some("mesh.size"), "{error}");
    assert_eq!(error.feature(), Some("y0000001"), "{error}");
    assert!(error.message().contains("536870912 bytes"), "{error}");
}

#[test]
fn a_solver_that_leaves_a_child_with_its_streams_neither_holds_the_answer_nor_outlives_it() {
    let bench = Bench::new();
    let script = bench.root().join("ccx");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nsleep 1200 &\nprintf %s $! > '{}'\necho done\n",
            bench.pid_file().display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let left = SimulationWorkers::at(Path::new(WORKER), &script)
        .unwrap()
        .in_directory(&bench.solves())
        .solve(Blob::inline(vec![]), &[], BRACKET, &|_| {})
        .unwrap();
    assert_eq!((left.exit, left.said.as_str()), (0, "done\n"));
    assert!(bench.pid_file().exists());
    bench.assert_nothing_left();
}

#[test]
fn solves_at_once_keep_to_themselves() {
    let bench = Bench::new();
    let workers = bench.workers(AMPLE);
    std::thread::scope(|scope| {
        for n in 0..8 {
            let workers = &workers;
            scope.spawn(move || {
                let deck = format!("say {n}\nwrite job.frd {n}\nenvironment\nexit {n}");
                let deck = Blob::inline(deck.into_bytes());
                let left = workers.solve(deck, &["job.frd"], BRACKET, &|_| {}).unwrap();
                assert_eq!(left.exit, n);
                assert!(left.said.starts_with(&format!("{n}\n")), "{}", left.said);
                // Nor does one hold another's socket.
                assert!(
                    left.said.ends_with("other descriptors 0\n"),
                    "{}",
                    left.said
                );
                let file = left.files[0].as_ref().unwrap();
                assert_eq!(file.as_bytes(), n.to_string().as_bytes());
            });
        }
    });
    bench.assert_nothing_left();
}

#[test]
fn a_solve_runs_where_the_directorys_name_is_not_plain() {
    use std::os::unix::ffi::OsStrExt as _;
    let bench = Bench::new();
    let mut names = vec![std::ffi::OsStr::new("a b\n'\u{e9}")];
    // macOS makes no file whose name isn't UTF-8.
    if cfg!(target_os = "linux") {
        names.push(std::ffi::OsStr::from_bytes(b"not\xffutf-8"));
    }
    for name in names {
        let directory = bench.root().join(name);
        std::fs::create_dir(&directory).unwrap();
        let left = SimulationWorkers::at(Path::new(WORKER), Path::new(PROGRAM))
            .unwrap()
            .in_directory(&directory)
            .solve(
                Blob::inline(b"write job.frd 1C".to_vec()),
                &["job.frd"],
                BRACKET,
                &|_| {},
            )
            .unwrap();
        assert_eq!(left.files[0].as_ref().unwrap().as_bytes(), b"1C");
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    }
}

#[test]
fn a_solver_that_is_not_there_or_does_not_run_is_an_install_to_mend() {
    let bench = Bench::new();
    let text = bench.pid_file();
    std::fs::write(&text, "not a program").unwrap();
    for ccx in [Path::new("/nowhere/ccx"), &text] {
        let workers = SimulationWorkers::at(Path::new(WORKER), ccx).unwrap();
        let error = workers
            .in_directory(&bench.solves())
            .solve(Blob::inline(vec![]), &[], BRACKET, &|_| {})
            .unwrap_err();
        assert_error(
            &error,
            ErrorCode::WorkerUnavailable,
            None,
            "y0000001 \"Bracket under load\": the simulation worker can't do SolveDeck on this \
             machine",
        );
        let cause = error.cause().unwrap();
        assert!(cause.starts_with(&format!(
            "the solver {} couldn't be started: ",
            ccx.display()
        )));
    }
    let left: Vec<_> = std::fs::read_dir(bench.solves()).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_solve_with_nowhere_to_run_names_the_place() {
    let error = SimulationWorkers::at(Path::new(WORKER), Path::new(PROGRAM))
        .unwrap()
        .in_directory(Path::new("/nowhere/at/all"))
        .solve(Blob::inline(vec![]), &[], BRACKET, &|_| {})
        .unwrap_err();
    assert_error(
        &error,
        ErrorCode::IoFailed,
        None,
        "y0000001 \"Bracket under load\": couldn't make a directory for the solve in \
         /nowhere/at/all",
    );
}
