//! How each solver ends, and what the core says of it (docs/design/simulation.md, section
//! 10.4). Every solve here also leaves no process and no directory.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use silico_core::simulation_worker::{
    CCX_ENV, SIMULATION_WORKER_ENV, SimulationWorkers, SolveLimits, Solver, StopSolve, worker_path,
};
use silico_core::{Error, ErrorCode};
use silico_protocol::{Blob, MemoryWatch};

#[cfg(target_os = "linux")]
use crate::bench::machine_memory;
use crate::bench::{AMPLE, BRACKET, Bench, PROGRAM, WORKER};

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
    let output = bench.solve("environment", &[]).unwrap();
    let mut lines = output.said.lines();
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

/// The system's doing, not Silico's: it resets a program's floating-point settings as it
/// starts, which is why the worker may leave its own unchecked (`Traps::Unchecked`).
#[test]
fn a_solver_starts_with_no_floating_point_trap_on() {
    let output = Bench::new().solve("traps", &[]).unwrap();
    assert_eq!((output.exit, output.said.trim()), (0, "[NaN, inf, inf]"));
}

#[test]
fn what_a_solver_prints_and_writes_comes_back_with_the_code_it_ended_with() {
    let bench = Bench::new();
    let deck = "say Job finished\ncomplain careful\nwrite job.frd 1C\nwrite job.dat \nexit 3";
    let before = room(&bench.solves());
    let output = bench
        .solve(deck, &["job.frd", "spooles.out", "job.dat", "job.inp"])
        .unwrap();
    let after = room(&bench.solves());
    assert_eq!(output.exit, 3);
    assert_eq!(output.said, "Job finished\n");
    assert_eq!(output.complained, "careful\n");
    let some = |text: &str| Some(Blob::inline(text.as_bytes().to_vec()));
    assert_eq!(output.files, [some("1C"), None, some(""), some(deck)]);
    // What else is written meanwhile comes and goes.
    const APART: u64 = 500_000_000;
    let between = before.min(after).saturating_sub(APART)..=before.max(after) + APART;
    assert!(
        between.contains(&output.free),
        "{} {between:?}",
        output.free
    );
}

/// The room on `directory`'s disk for this user, in bytes, by another program.
fn room(directory: &Path) -> u64 {
    let df = Command::new("df")
        .arg("-Pk")
        .arg(directory)
        .output()
        .unwrap();
    let df = String::from_utf8(df.stdout).unwrap();
    let room = df.lines().last().unwrap().split_whitespace().nth(3);
    room.unwrap().parse::<u64>().unwrap() * 1024
}

/// Set for the process [`the_worker_and_the_solver_are_those_the_environment_names`] starts:
/// where its solve runs.
const FOUND: &str = "SILICO_TEST_FOUND_PROGRAMS";

#[test]
fn the_worker_and_the_solver_are_those_the_environment_names() {
    if let Some(solves) = std::env::var_os(FOUND) {
        let deck = Blob::inline(b"say found\nexit 3".to_vec());
        let output = SimulationWorkers::new()
            .in_directory(Path::new(&solves))
            .solve(deck, &[], BRACKET, &|_| {})
            .unwrap();
        assert_eq!((output.exit, output.said.as_str()), (3, "found\n"));
        return;
    }
    // This test again, in a process whose environment can be set.
    let bench = Bench::new();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "solve::the_worker_and_the_solver_are_those_the_environment_names",
        ])
        .env(FOUND, bench.solves())
        .env(SIMULATION_WORKER_ENV, WORKER)
        .env(CCX_ENV, PROGRAM)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

#[test]
fn the_worker_is_looked_for_by_its_name_beside_silico() {
    let whole = |path: &Path| path.canonicalize().unwrap();
    let found = worker_path().unwrap();
    assert_eq!(whole(&found), whole(Path::new(WORKER)));
}

#[test]
fn a_solve_says_how_long_its_solver_ran() {
    let began = Instant::now();
    let output = Bench::new().solve("pause 1500", &[]).unwrap();
    let most = began.elapsed().as_millis() as u64;
    assert!(
        (1500..=most).contains(&output.millis),
        "{} of {most}",
        output.millis
    );
}

/// As a study's solver, it's asked for its results alone, and hands on what stops it.
#[test]
fn a_studys_solver_gives_its_results_and_can_be_stopped() {
    let bench = Bench::new();
    let workers = bench.workers(AMPLE);
    let solve = |deck: &str, started: &dyn Fn(StopSolve)| {
        let deck = Blob::inline(deck.as_bytes().to_vec());
        workers.solve_deck(deck, BRACKET, started)
    };
    let output = solve("write job.dat no\nwrite job.frd yes", &|_| {}).unwrap();
    assert_eq!(output.files, [Some(Blob::inline(b"yes".to_vec()))]);

    // It would sleep past any test, and `AMPLE` allows it to. Whether its worker had greeted the
    // core by then is a race.
    let error = solve("sleep", &|stop| stop()).unwrap_err();
    let ended = [ErrorCode::WorkerUnavailable, ErrorCode::WorkerCrashed];
    assert!(ended.contains(&error.code()), "{error}");
    bench.assert_nothing_left();
}

#[test]
fn half_a_file_comes_back_as_it_was_left_and_as_no_answer_by_itself() {
    // `ccx` exits with 0 for results a full disk cut short, so only their reader can tell.
    let output = Bench::new()
        .solve(
            "say Job finished\nwrite job.frd  -1         1 0.00",
            &["job.frd"],
        )
        .unwrap();
    assert_eq!(output.exit, 0);
    let half = output.files[0].as_ref().unwrap();
    assert_eq!(half.as_bytes(), b" -1         1 0.00");
}

#[test]
fn a_solver_that_never_ends_is_stopped_at_its_time() {
    let bench = Bench::new();
    // Once before, so the time isn't spent on macOS checking new programs.
    bench.solve("exit 0", &[]).unwrap();
    let stop = format!("signal {}", rustix::process::Signal::STOP.as_raw());
    for last in ["sleep", "babble", &stop] {
        let deck = format!("pid {}\n{last}", bench.pid_file().display());
        let within = |time| {
            let limits = SolveLimits { time, ..AMPLE };
            bench.run(&deck, &["job.frd"], limits, &|_| {}).unwrap_err()
        };
        let mut error = within(Duration::from_secs(4));
        let mut said = "4.0 s";
        if !bench.pid_file().exists() {
            // A machine so loaded that the time went before the solver had started.
            error = within(Duration::from_secs(30));
            said = "30 s";
        }
        assert_error(
            &error,
            ErrorCode::WorkerTimeout,
            None,
            &format!("y0000001 \"Bracket under load\": the solve didn't finish in {said}"),
        );
        std::fs::remove_file(bench.pid_file()).expect("the solver started");
    }
}

#[test]
#[cfg(target_os = "linux")]
fn a_solver_past_its_memory_is_stopped_saying_what_it_held() {
    const MIB: u64 = 1024 * 1024;
    let total = machine_memory();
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

    // One within its bound is measured and left alone.
    let limits = SolveLimits {
        memory_share: 0.5,
        ..AMPLE
    };
    let output = bench.run("hold 32\nexit 0", &[], limits, &|_| {}).unwrap();
    let MemoryWatch::Watched { bound, .. } = output.memory else {
        panic!("{:?}", output.memory);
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
    let output = Bench::new()
        .run("hold 64\nexit 0", &[], limits, &|_| {})
        .unwrap();
    assert_eq!(output.memory, MemoryWatch::NotMeasured);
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
         system for want of memory",
    );
    let cause = killed.cause().unwrap();
    assert!(
        cause.starts_with("ccx was killed by signal 9 (SIGKILL); "),
        "{cause}"
    );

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
    let output = bench
        .solve(
            "say *ERROR in spooles\nwrite spooles.out singular\nexit 255",
            &["spooles.out"],
        )
        .unwrap();
    assert_eq!(output.exit, 255);
    assert_eq!(output.files[0].as_ref().unwrap().as_bytes(), b"singular");
}

#[test]
fn a_solver_that_closed_its_streams_is_still_waited_for() {
    let output = Bench::new()
        .solve(
            "say before\nclose\nwrite job.frd late\nexit 5",
            &["job.frd"],
        )
        .unwrap();
    assert_eq!((output.exit, output.said.as_str()), (5, "before\n"));
    assert_eq!(output.files[0].as_ref().unwrap().as_bytes(), b"late");
}

#[test]
fn a_solver_that_printed_more_than_is_kept_gives_no_answer() {
    // What was dropped could hold the complaint that tells a refused deck. Each is far more than
    // a pipe holds, so a stream nobody reads until the end would never end.
    let bench = Bench::new();
    for (verb, stream) in [("print", "printed"), ("rail", "complained")] {
        let error = bench.solve(&format!("{verb} 17\nexit 0"), &[]).unwrap_err();
        assert_error(
            &error,
            ErrorCode::Internal,
            None,
            &format!("y0000001 \"Bracket under load\": the solver {stream} more than Silico keeps"),
        );
        assert_eq!(
            error.cause(),
            Some("17,825,792 bytes, and 16,777,216 are kept")
        );
    }
    // The most that is kept, in full, of both.
    let output = bench.solve("print 16\nrail 16\nexit 0", &[]).unwrap();
    let most = 16 * 1024 * 1024;
    assert_eq!((output.said.len(), output.complained.len()), (most, most));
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
    let workers = bench.workers_running_script(&format!(
        "sleep 1200 &\nprintf %s $! > '{}'\necho done",
        bench.pid_file().display()
    ));
    let output = workers
        .solve(Blob::inline(vec![]), &[], BRACKET, &|_| {})
        .unwrap();
    assert_eq!((output.exit, output.said.as_str()), (0, "done\n"));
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
                let output = workers.solve(deck, &["job.frd"], BRACKET, &|_| {}).unwrap();
                assert_eq!(output.exit, n);
                assert!(
                    output.said.starts_with(&format!("{n}\n")),
                    "{}",
                    output.said
                );
                // Nor does one hold another's socket.
                assert!(
                    output.said.ends_with("other descriptors 0\n"),
                    "{}",
                    output.said
                );
                let file = output.files[0].as_ref().unwrap();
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
        let output = SimulationWorkers::at(Path::new(WORKER), Path::new(PROGRAM))
            .unwrap()
            .in_directory(&directory)
            .solve(
                Blob::inline(b"write job.frd 1C".to_vec()),
                &["job.frd"],
                BRACKET,
                &|_| {},
            )
            .unwrap();
        assert_eq!(output.files[0].as_ref().unwrap().as_bytes(), b"1C");
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 0);
    }
}

#[test]
fn a_solver_that_is_not_there_or_does_not_run_is_an_install_to_mend() {
    let bench = Bench::new();
    let text = bench.pid_file();
    std::fs::write(&text, "not a program").unwrap();
    for ccx in [Path::new("/nowhere/ccx"), &text] {
        let error = bench
            .workers_running(ccx)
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
