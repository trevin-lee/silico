//! The simulation worker with CalculiX's solver itself, `ccx`, as `pixi run ccx` builds it
//! (third_party/calculix): the golden decks (tests/golden/simulation) solved through the core's
//! client and the real worker, each answer read and judged by the core and held to values by
//! hand; and solves too long for their time or their memory, stopped partway.
//!
//! Each fails where there's no `ccx`. So a nextest run leaves them all out, and says so
//! (`default-filter`, .config/nextest.toml), and the CalculiX lane runs them, on Linux and
//! macOS (.github/workflows/calculix.yml):
//!   pixi run ccx && pixi run cargo test -p silico-simulation --test ccx
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/bench.rs"]
mod bench;
#[path = "common/golden.rs"]
mod golden;
#[path = "../../silico-kernel/tests/common/wait.rs"]
mod wait;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::process::Command;
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use silico_core::simulation::{Deck, Fault, Judged, Solved};
use silico_core::simulation_worker::{SolveLimits, SolverOutput, Solving};
use silico_core::worker::WorkerKiller;
use silico_core::{Error, ErrorCode};
use silico_protocol::Blob;
use silico_protocol::vec3::{norm, sub};

use bench::{AMPLE, Bench, ccx, runs, within_wait};
use wait::{WAIT, promptly};

/// All the environment `ccx` is given, by hand from section 4.2.
const ENVIRONMENT: [&str; 5] = [
    "CCX_NPROC_EQUATION_SOLVER=1",
    "CCX_NPROC_RESULTS=1",
    "CCX_NPROC_STIFFNESS=1",
    "OMP_NUM_THREADS=1",
    "OPENBLAS_NUM_THREADS=1",
];

fn study(name: &str) -> Solving<'_> {
    Solving {
        id: "y0000001",
        name,
        nodes: 0,
        elements: 0,
    }
}

/// `deck` solved by `ccx` through the worker, with nothing left once it has ended.
fn run(deck: &str, files: &[&str]) -> SolverOutput {
    let bench = Bench::new();
    let output = bench.workers_running(&ccx()).solve(
        Blob::inline(deck.as_bytes().to_vec()),
        files,
        study("Golden"),
        &|_| {},
    );
    bench.assert_nothing_left();
    output.unwrap()
}

/// What `ccx` prints and its results, started here on `threads` threads with nothing of
/// Silico's.
fn by_itself(deck: &Deck, threads: &str) -> (String, Vec<u8>) {
    let alone = tempfile::tempdir().unwrap();
    std::fs::write(alone.path().join("job.inp"), deck.text()).unwrap();
    let ended = Command::new(ccx())
        .args(["-i", "job"])
        .current_dir(alone.path())
        .env_clear()
        .env("OMP_NUM_THREADS", threads)
        .output()
        .unwrap();
    assert!(ended.status.success(), "{ended:?}");
    let results = std::fs::read(alone.path().join("job.frd")).unwrap();
    (String::from_utf8(ended.stdout).unwrap(), results)
}

/// What a golden deck's study comes to, by as many solves as it takes.
fn judged(name: &str) -> Result<Solved, Fault> {
    let study = golden::study(name);
    let moved = |deck: &Deck| run(deck.text(), &["job.frd"]).movements(deck);
    let deck = study.deck();
    let movements = moved(&deck)?;
    let mut judged = Judged::first(deck, movements)?;
    loop {
        match judged {
            Judged::Given(solve) => return Ok(solve),
            Judged::Again(so_far) => {
                let deck = study.again(so_far.loads());
                judged = so_far.and(&deck, &moved(&deck)?)?;
            }
        }
    }
}

/// A golden deck, and the answer to its study.
fn solved(name: &str) -> (Deck, Solved) {
    (golden::deck(name), judged(name).unwrap())
}

/// The results past their heading, whose lines hold the date and the time.
fn past_heading(results: &[u8]) -> &[u8] {
    let nodes = results.windows(6).position(|bytes| bytes == b"    2C");
    &results[nodes.unwrap()..]
}

/// Each deck solved twice, by the worker's `ccx` and by one that's alone: the same bytes of
/// results, the words of one that finished, and its input as it was given. The core then gives an
/// answer to each, whose first solve balanced, but to the body adrift: more pushes that one way
/// than the other, and nothing holds it, so its answer never settles.
#[test]
fn every_golden_deck_comes_back_whole_and_is_judged_as_it_should_be() {
    let (mut given, mut refused) = (BTreeSet::new(), BTreeSet::new());
    for name in golden::names() {
        let deck = golden::deck(&name);
        let output = run(deck.text(), &["job.frd", "job.inp", "job.nothing"]);
        assert_eq!(output.exit, 0, "{name}: {}", output.said);
        assert!(output.said.contains("Job finished"), "{}", output.said);
        assert_eq!(output.complained, "", "{name}");
        let [Some(results), Some(input), None] = &output.files[..] else {
            panic!("{name}: {:?}", output.files);
        };
        assert!(input.as_bytes() == deck.text().as_bytes(), "{name}");

        let (_, left) = by_itself(&deck, "1");
        assert!(
            past_heading(results.as_bytes()) == past_heading(&left),
            "{name}'s results aren't those `ccx` leaves by itself"
        );

        output.movements(&deck).unwrap();
        match judged(&name) {
            Ok(solve) => {
                assert!(solve.balance.first <= 16.0, "{name}: {:?}", solve.balance);
                given.insert(name)
            }
            Err(fault) => {
                assert!(
                    matches!(fault, Fault::Unsettled { .. }),
                    "{name}: {fault:?}"
                );
                refused.insert(name)
            }
        };
    }
    assert_eq!(refused, ["adrift"].map(String::from).into());
    let sound = [
        "bar",
        "bar-turned",
        "cantilever",
        "loose",
        "one-element",
        "strip",
    ];
    assert_eq!(given, sound.map(String::from).into());
}

#[track_caller]
fn near(got: [f64; 3], by_hand: [f64; 3], within: f64) {
    let off = norm(sub(got, by_hand));
    assert!(off <= within, "{got:?}, not {by_hand:?}: {off:e} off");
}

/// Its twelve equations, integrated term by term and solved in fractions.
#[test]
fn one_element_moves_by_the_fractions_it_should() {
    let (_, solve) = solved("one-element");
    for (node, parts) in [
        (3, [150_852.0, 221_364.0, 22_412.0]),
        (7, [44_096.0, 72_007.0, 37_921.0]),
        (8, [55_016.0, 72_787.0, -20_839.0]),
        (9, [44_876.0, 82_927.0, -35_529.0]),
    ] {
        let by_hand = parts.map(|part: f64| part / 55_370_000.0);
        near(solve.movements[node], by_hand, 1e-15);
    }
}

/// A bar pulled by 100 MPa, and the same turned by 30° about (1, 2, 2) ÷ 3: every place goes
/// out along the bar by 100 ÷ 210,000 of how far along it is, and in across it by 0.3 times
/// that of how far across.
#[test]
fn a_bar_is_pulled_evenly_however_it_lies() {
    // Where the turn puts each axis, by Rodrigues' formula.
    let root = 3.0_f64.sqrt() / 2.0;
    let k = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
    let across = [[0.0, k[2], -k[1]], [-k[2], 0.0, k[0]], [k[1], -k[0], 0.0]];
    let turned: [[f64; 3]; 3] = std::array::from_fn(|of| {
        std::array::from_fn(|at| {
            let same = if of == at { root } else { 0.0 };
            same + across[of][at] / 2.0 + (1.0 - root) * k[of] * k[at]
        })
    });
    let straight = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let strain = 100.0 / 210_000.0;
    for (name, sides) in [("bar", straight), ("bar-turned", turned)] {
        let (deck, solve) = solved(name);
        for (at, moved) in deck.mesh().nodes().iter().zip(&solve.movements) {
            let mut by_hand = [0.0; 3];
            for (side, stretch) in sides.iter().zip([strain, -0.3 * strain, -0.3 * strain]) {
                let along = at[0] * side[0] + at[1] * side[1] + at[2] * side[2];
                for axis in 0..3 {
                    by_hand[axis] += stretch * along * side[axis];
                }
            }
            near(*moved, by_hand, 1e-13);
        }
    }
}

/// A beam's end goes down by FL³ ÷ 3EI for the bending and 6FL ÷ 5GA for the shear, here with a
/// Poisson's ratio of 0. A mesh is stiffer than the part it's of, by under 0.2% where it has a
/// single element through the depth (tests/simulation/cases.py).
#[test]
fn a_cantilever_bends_down_as_a_beam_does() {
    for (name, [width, depth], down) in [
        // 1000 N on 10 × 10 mm.
        ("cantilever", [10.0, 10.0], 1.904_762 + 0.011_429),
        // 0.01 N on 6 × 0.2 mm.
        ("strip", [6.0, 0.2], 3.968_254 + 0.000_010),
    ] {
        let (deck, solve) = solved(name);
        let end = [100.0, width / 2.0, depth / 2.0];
        let mut nodes = deck.mesh().nodes().iter();
        let end = nodes.position(|at| norm(sub(*at, end)) < 1e-9).unwrap();
        let part = -solve.movements[end][2] / down;
        assert!(part > 0.998 && part < 1.0, "{name} bends by {part} of it");
    }
}

/// Pulled by 1 MPa from both sides, 10 mm comes to 10 ÷ 210,000 mm more. Nothing holds it, so
/// only how far apart its ends are means anything.
#[test]
fn a_body_nothing_holds_stretches_as_it_should() {
    let (deck, solve) = solved("loose");
    let middle = |x: f64| {
        let mut nodes = deck.mesh().nodes().iter();
        solve.movements[nodes.position(|at| *at == [x, 5.0, 5.0]).unwrap()][0]
    };
    let apart = middle(10.0) - middle(0.0);
    assert!((apart - 10.0 / 210_000.0).abs() < 1e-15, "{apart}");
}

/// By hand: a deck that loads a node it hasn't got. `ccx` ends by itself, so what it said is
/// the reader's to judge.
#[test]
fn a_deck_the_solver_refuses_is_said_in_its_own_words() {
    let deck = golden::deck("bar");
    let bad = deck.text().replace("*CLOAD\n", "*CLOAD\n4000,1,1\n");
    let output = run(&bad, &["job.frd"]);
    assert_eq!(output.exit, 201, "{}", output.said);
    let Err(Fault::Refused { complaint }) = output.movements(&deck) else {
        panic!("{output:?}");
    };
    assert!(
        complaint.starts_with("*ERROR reading *CLOAD"),
        "{complaint}"
    );
}

/// A steel cube of eight-node bricks, `side` along each edge, held on one face and pulled at a
/// far corner. A cube is the most a direct solver has to fill in for its nodes.
fn cube(side: usize) -> String {
    let across = side + 1;
    let node = |x: usize, y: usize, z: usize| 1 + x + across * (y + across * z);
    let every = |most: usize| {
        (0..most).flat_map(move |z| (0..most).flat_map(move |y| (0..most).map(move |x| [x, y, z])))
    };
    let mut text = String::from("*NODE, NSET=Nall\n");
    for [x, y, z] in every(across) {
        writeln!(text, "{},{x},{y},{z}", node(x, y, z)).unwrap();
    }
    text.push_str("*ELEMENT, TYPE=C3D8, ELSET=E1\n");
    for (number, [x, y, z]) in (1..).zip(every(side)) {
        write!(text, "{number}").unwrap();
        for z in [z, z + 1] {
            for (x, y) in [(x, y), (x + 1, y), (x + 1, y + 1), (x, y + 1)] {
                write!(text, ",{}", node(x, y, z)).unwrap();
            }
        }
        text.push('\n');
    }
    text.push_str(
        "*MATERIAL, NAME=M1\n*ELASTIC\n210000,0.3\n*SOLID SECTION, ELSET=E1, MATERIAL=M1\n\
         *BOUNDARY\n",
    );
    for [_, y, z] in every(across).filter(|[x, ..]| *x == 0) {
        writeln!(text, "{},1,3", node(0, y, z)).unwrap();
    }
    let far = node(side, side, side);
    writeln!(
        text,
        "*STEP\n*STATIC, SOLVER=SPOOLES\n*CLOAD\n{far},1,1000\n*NODE OUTPUT, DOUBLE\nU\n*END STEP"
    )
    .unwrap();
    text
}

/// How many bricks the long solves' cube has along each edge: 132,651 nodes. Its whole solve
/// takes 236 s on talos, and up to 6.4 GB, of which it holds 1.2 GB after 10 s (x86, one thread,
/// 2026-12-25): several times [`WAIT`], so one that nothing stopped is still at it when that's
/// up.
const LONG: usize = 50;

/// The cube solved within `limits` by a solve that has to be stopped: its error, and what
/// `look` made of `ccx` at it, given its process ID and what stops the solve. It's gone, and
/// its directory with it.
fn stopped<T: Send + 'static>(
    limits: SolveLimits,
    look: impl FnOnce(&str, &WorkerKiller) -> T + Send + 'static,
) -> (Error, T) {
    // Once before, so the time isn't spent on macOS checking new programs.
    run(golden::deck("one-element").text(), &[]);
    let (bench, error, seen) = promptly("the stopped solve", move || {
        let bench = Bench::new();
        let (sees, seen) = mpsc::channel();
        let look = Mutex::new(Some(look));
        let error = bench
            .workers_running(&ccx())
            .within(limits)
            .solve(
                Blob::inline(cube(LONG).into_bytes()),
                &["job.frd"],
                study("Cube"),
                &|worker| {
                    let (sees, look) = (sees.clone(), look.lock().unwrap().take().unwrap());
                    std::thread::spawn(move || {
                        let mut pid = None;
                        within_wait("ccx started", || {
                            pid = solver_of(&worker);
                            pid.is_some()
                        });
                        let pid = pid.unwrap();
                        let looked = look(&pid, &worker);
                        sees.send((pid, looked)).unwrap();
                    });
                },
            )
            .unwrap_err();
        // Seen while it ran, or never.
        let seen = seen.recv_timeout(WAIT / 6);
        (bench, error, seen)
    });
    let (pid, looked) = seen.unwrap_or_else(|_| panic!("ccx wasn't seen at the solve: {error}"));
    // The core's kill of the group doesn't wait for the solver to be gone.
    within_wait("ccx gone", || !runs(&pid));
    bench.assert_nothing_left();
    (error, looked)
}

/// The `ccx` that `worker` has started, once it is that program and no longer the worker's
/// own fork.
fn solver_of(worker: &WorkerKiller) -> Option<String> {
    let listed = ps(&["-axww", "-o", "ppid=,pid=,command="]);
    listed.lines().find_map(|line| {
        let (parent, rest) = line.trim_start().split_once(' ')?;
        let (pid, command) = rest.trim_start().split_once(' ')?;
        let solving = command.trim_end().ends_with("ccx -i job");
        (parent == worker.pid().to_string() && solving).then(|| pid.to_owned())
    })
}

fn ps(arguments: &[&str]) -> String {
    let listed = Command::new("ps").args(arguments).output().unwrap();
    String::from_utf8_lossy(&listed.stdout).into_owned()
}

/// The environment process `pid` was started with, sorted.
fn environment(pid: &str) -> Vec<String> {
    let mut variables: Vec<String> = if cfg!(target_os = "linux") {
        let all = std::fs::read_to_string(format!("/proc/{pid}/environ")).unwrap();
        all.split_terminator('\0').map(str::to_owned).collect()
    } else {
        // After its command, for a program that isn't the system's own.
        let shown = ps(&["-Eww", "-o", "command=", "-p", pid]);
        let (_, all) = shown.split_once(" -i job").unwrap();
        all.split_whitespace().map(str::to_owned).collect()
    };
    variables.sort();
    variables
}

/// How many CPUs `ccx` said it would use, for each part of a solve that can share them.
fn cpus(said: &str) -> Vec<&str> {
    said.lines()
        .filter_map(|line| line.trim_start().strip_prefix("Using up to "))
        .map(|rest| rest.split_once(' ').unwrap().0)
        .collect()
}

/// Set for the process [`ccx_has_one_thread_whatever_silicos_own_environment_says`] starts.
const CALLED: &str = "SILICO_TEST_CALLED_WITH_THREADS";

/// Another count of threads gives other bytes (the solver study, section 2), and a caller may
/// have set one for programs of its own.
#[test]
fn ccx_has_one_thread_whatever_silicos_own_environment_says() {
    let golden = golden::deck("cantilever");
    if std::env::var_os(CALLED).is_some() {
        let said = run(golden.text(), &[]).said;
        let cpus = cpus(&said);
        assert!(
            cpus.len() >= 4 && cpus.iter().all(|cpus| *cpus == "1"),
            "{said}"
        );

        let limits = SolveLimits {
            time: WAIT / 2,
            ..AMPLE
        };
        let (error, (environment, stopped)) =
            stopped(limits, |pid, worker| (environment(pid), worker.kill()));
        assert_eq!(environment, ENVIRONMENT);
        assert!(stopped);
        assert_eq!(error.code(), ErrorCode::WorkerCrashed, "{error}");
        return;
    }

    // What it would say, given two.
    let (two, _) = by_itself(&golden, "2");
    assert!(cpus(&two).contains(&"2"), "{two}");

    // This test again, in a process whose environment can be set.
    let mut again = Command::new(std::env::current_exe().unwrap());
    again
        .args([
            "--exact",
            "ccx_has_one_thread_whatever_silicos_own_environment_says",
        ])
        .env(CALLED, "1");
    for variable in ENVIRONMENT {
        again.env(variable.split_once('=').unwrap().0, "2");
    }
    let out = again.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
}

#[test]
fn a_solve_past_its_time_is_stopped_partway() {
    let limits = SolveLimits {
        time: Duration::from_secs(10),
        ..AMPLE
    };
    let (error, ()) = stopped(limits, |_, _| ());
    assert_eq!(error.code(), ErrorCode::WorkerTimeout, "{error}");
    assert_eq!(
        error.message(),
        "y0000001 \"Cube\": the solve didn't finish in 10 s"
    );
}

#[test]
#[cfg(target_os = "linux")]
fn a_solve_past_its_memory_is_stopped_partway() {
    const BOUND: u64 = 256 << 20;
    let limits = SolveLimits {
        memory_share: BOUND as f64 / bench::machine_memory() as f64,
        ..AMPLE
    };
    let (error, ()) = stopped(limits, |_, _| ());
    assert_eq!(error.code(), ErrorCode::ResourceExhausted, "{error}");
    assert_eq!(error.parameter(), Some("mesh.size"), "{error}");
    let held = error.cause().unwrap().strip_prefix("it held ").unwrap();
    let held: u64 = held
        .split_once(' ')
        .unwrap()
        .0
        .replace(',', "")
        .parse()
        .unwrap();
    assert!((BOUND..4 * BOUND).contains(&held), "{error}");
}
