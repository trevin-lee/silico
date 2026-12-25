//! Whoever dies first, no solver and no directory is left (docs/design/simulation.md, section
//! 4.2).

use std::path::PathBuf;
use std::process::Command;

use rustix::process::{Pid, Signal, kill_process};
use silico_core::ErrorCode;

use crate::solve::{AMPLE, Bench, runs, within_wait};
use crate::wait::promptly;

fn kill(pid: u32) {
    let pid = Pid::from_raw(pid as i32).unwrap();
    kill_process(pid, Signal::KILL).unwrap();
}

/// What a solver may be doing when what started it goes: waiting, or printing to a pipe nobody
/// reads now, which it ignores.
const BUSY: [&str; 2] = ["sleep", "babble"];

#[test]
fn a_worker_killed_under_its_solver_is_a_crash_at_once() {
    for busy in BUSY {
        // The solve's time is ten times what this waits, so a worker that looks alive while
        // the solver holds its socket fails here.
        let error = promptly("the solve of a killed worker", move || {
            let bench = Bench::new();
            let deck = format!("pid {}\n{busy}", bench.pid_file().display());
            let pid_file = bench.pid_file();
            bench
                .run(&deck, &["job.frd"], AMPLE, &|worker| {
                    let pid_file = pid_file.clone();
                    std::thread::spawn(move || {
                        within_wait("the solver started", || pid_file.exists());
                        kill(worker.pid());
                    });
                })
                .unwrap_err()
        });
        assert_eq!(error.code(), ErrorCode::WorkerCrashed, "{error}");
        assert_eq!(error.parameter(), None, "{error}");
        assert_eq!(
            error.message(),
            "y0000001 \"Bracket under load\": the simulation worker crashed during SolveDeck"
        );
        let cause = error.cause().unwrap();
        assert!(
            cause.starts_with("it was killed by signal 9 (SIGKILL)"),
            "{cause}"
        );
    }
}

#[test]
fn a_solve_its_caller_stops_ends_at_once() {
    promptly("a stopped solve", || {
        let bench = Bench::new();
        let deck = format!("pid {}\nsleep", bench.pid_file().display());
        let pid_file = bench.pid_file();
        let stopped = bench.run(&deck, &[], AMPLE, &|worker| {
            let pid_file = pid_file.clone();
            std::thread::spawn(move || {
                within_wait("the solver started", || pid_file.exists());
                assert!(worker.kill());
            });
        });
        assert_eq!(stopped.unwrap_err().code(), ErrorCode::WorkerCrashed);
    });
}

/// Set for the core that [`a_core_killed_under_its_solver_leaves_nothing`] kills: what its
/// solver does, and the root of its bench.
const DOOMED: &str = "SILICO_TEST_DOOMED_CORE";
const DOOMED_AT: &str = "SILICO_TEST_DOOMED_AT";

#[test]
fn a_core_killed_under_its_solver_leaves_nothing() {
    if let Some(busy) = std::env::var_os(DOOMED) {
        return doomed_core(busy.to_str().unwrap());
    }
    for busy in BUSY {
        // This test again, in a process of its own to kill.
        let bench = Bench::new();
        let mut core = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "left_behind::a_core_killed_under_its_solver_leaves_nothing",
                "--nocapture",
            ])
            .env(DOOMED, busy)
            .env(DOOMED_AT, bench.root())
            .spawn()
            .unwrap();
        let worker_file = bench.root().join("worker");
        within_wait("the solver started", || bench.pid_file().exists());
        let worker = std::fs::read_to_string(&worker_file).unwrap();
        let solver = std::fs::read_to_string(bench.pid_file()).unwrap();
        assert!(runs(&worker) && runs(&solver));
        assert_eq!(std::fs::read_dir(bench.solves()).unwrap().count(), 1);

        core.kill().unwrap();
        core.wait().unwrap();
        within_wait("the solver killed", || !runs(&solver));
        within_wait("the worker ended", || !runs(&worker));
        // The worker ends only once it has removed the directory.
        bench.assert_nothing_left();
    }
}

/// Solves until it's killed, saying which process its worker is.
fn doomed_core(busy: &str) {
    let bench = Bench::at(PathBuf::from(std::env::var_os(DOOMED_AT).unwrap()));
    let worker_file = bench.root().join("worker");
    let deck = format!("pid {}\n{busy}", bench.pid_file().display());
    let ended = bench.run(&deck, &["job.frd"], AMPLE, &|worker| {
        std::fs::write(&worker_file, worker.pid().to_string()).unwrap();
    });
    panic!("this core was to be killed: {ended:?}");
}
