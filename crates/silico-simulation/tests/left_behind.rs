//! Whoever dies first, no solver and no directory is left (docs/design/simulation.md, section
//! 4.2).

use std::path::PathBuf;
use std::process::{Child, Command};

use rustix::process::{Pid, Signal, kill_process};
use silico_core::{Error, ErrorCode};

use crate::bench::{AMPLE, Bench, runs, within_wait};
use crate::wait::promptly;

fn send(pid: &str, signal: Signal) {
    let pid = Pid::from_raw(pid.parse().unwrap()).unwrap();
    kill_process(pid, signal).unwrap();
}

/// What a solver may be doing when what started it goes: waiting, with its streams open or
/// closed, or printing to a pipe nobody reads now, which it ignores.
const BUSY: [&str; 3] = ["sleep", "close\nsleep", "babble"];

/// What the core says of a solve whose worker got `signal` while its solver did `busy`. The
/// solve's time is ten times what this waits, so a worker that looks alive while the solver
/// holds its socket fails here.
fn solve_of_a_worker_sent(signal: Signal, busy: &'static str) -> Error {
    promptly("the solve of a worker sent a signal", move || {
        let bench = Bench::new();
        let deck = format!("pid {}\n{busy}", bench.pid_file().display());
        let pid_file = bench.pid_file();
        bench
            .run(&deck, &["job.frd"], AMPLE, &|worker| {
                let pid_file = pid_file.clone();
                std::thread::spawn(move || {
                    within_wait("the solver started", || pid_file.exists());
                    send(&worker.pid().to_string(), signal);
                });
            })
            .unwrap_err()
    })
}

#[test]
fn a_worker_killed_under_its_solver_is_a_crash_at_once() {
    for busy in BUSY {
        let error = solve_of_a_worker_sent(Signal::KILL, busy);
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
fn a_worker_asked_to_end_is_a_crash_by_what_asked_it() {
    // As if it hadn't been caught, so the advice is what a stop from outside gets.
    let error = solve_of_a_worker_sent(Signal::TERM, "sleep");
    assert_eq!(error.code(), ErrorCode::WorkerCrashed, "{error}");
    let cause = error.cause().unwrap();
    assert!(
        cause.starts_with("it was killed by signal 15 (SIGTERM)"),
        "{cause}"
    );
    let suggestion = error.suggestion().unwrap();
    assert!(
        suggestion.starts_with("try the request again: "),
        "{suggestion}"
    );
}

#[test]
fn a_worker_asked_to_end_leaves_nothing_by_itself() {
    for (busy, signal) in BUSY
        .into_iter()
        .zip([Signal::TERM, Signal::INT, Signal::HUP])
    {
        // Its core stopped, so what's killed and removed is the worker's doing.
        let (bench, mut core, worker, solver) = doomed(busy);
        send(&core.id().to_string(), Signal::STOP);
        send(&worker, signal);
        assert_ended(&bench, &worker, &solver);
        core.kill().unwrap();
        core.wait().unwrap();
    }
}

#[test]
fn a_solve_its_caller_stops_ends_at_once() {
    // Before the solver has started, and once it has.
    promptly("a solve stopped as it starts", || {
        let stopped = Bench::new().run("sleep", &[], AMPLE, &|worker| {
            assert!(worker.kill());
        });
        // Whichever it had got to.
        let code = stopped.unwrap_err().code();
        assert!(
            matches!(
                code,
                ErrorCode::WorkerCrashed | ErrorCode::WorkerUnavailable
            ),
            "{code:?}"
        );
    });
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
        let (bench, mut core, worker, solver) = doomed(busy);
        core.kill().unwrap();
        core.wait().unwrap();
        assert_ended(&bench, &worker, &solver);
    }
}

#[test]
fn a_core_and_its_worker_ended_together_leave_nothing() {
    for busy in BUSY {
        // What `pkill silico` sends, to both before either can act on the other's end: the
        // worker's waits for it, stopped, until the core has gone.
        let (bench, mut core, worker, solver) = doomed(busy);
        send(&worker, Signal::STOP);
        send(&worker, Signal::TERM);
        send(&core.id().to_string(), Signal::TERM);
        core.wait().unwrap();
        // The system continues a stopped group whose parent has gone, so it may have ended.
        let pid = Pid::from_raw(worker.parse().unwrap()).unwrap();
        let _ = kill_process(pid, Signal::CONT);
        assert_ended(&bench, &worker, &solver);
    }
}

/// A core in a process of its own (the test above again, by its name) solving a deck that does
/// `busy`, with its bench and the process IDs of its worker and its solver.
fn doomed(busy: &str) -> (Bench, Child, String, String) {
    let bench = Bench::new();
    let core = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "left_behind::a_core_killed_under_its_solver_leaves_nothing",
            "--nocapture",
        ])
        .env(DOOMED, busy)
        .env(DOOMED_AT, bench.root())
        .spawn()
        .unwrap();
    within_wait("the solver started", || bench.pid_file().exists());
    let worker = std::fs::read_to_string(bench.root().join("worker")).unwrap();
    let solver = std::fs::read_to_string(bench.pid_file()).unwrap();
    assert!(runs(&worker) && runs(&solver));
    assert_eq!(std::fs::read_dir(bench.solves()).unwrap().count(), 1);
    (bench, core, worker, solver)
}

fn assert_ended(bench: &Bench, worker: &str, solver: &str) {
    within_wait("the solver killed", || !runs(solver));
    within_wait("the worker ended", || !runs(worker));
    // The worker ends only once it has removed the directory.
    bench.assert_nothing_left();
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
