//! The simulation worker's client (docs/design/simulation.md, sections 4.2, 7.6, and 10.4): a
//! deck solved by CalculiX's solver, `ccx`, which the worker runs in a private directory. The
//! core makes the directory and removes it, sets the time and the memory, kills the worker and
//! `ccx` as one group, and words what went wrong. Whether what `ccx` left is an answer is for
//! its reader to say ([`SolverOutput::movements`]).

use std::io;
use std::os::unix::fs::DirBuilderExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use silico_protocol::{
    Blob, DeckSolved, Generation, MemoryWatch, Op, Printed, ProgramEnd, Reply, SolveDeck,
    format_significant,
};

use crate::simulation::{Answer, Deck, Fault, movements};
use crate::worker::{
    Advice, Executable, FAULTS, Worker, WorkerKiller, WorkerKind, broken_worker, describe_signal,
    disk_full, lock, shortage,
};
use crate::{Error, ErrorCode};

/// The environment variable naming the simulation worker, for when it isn't next to the
/// running executable.
pub const SIMULATION_WORKER_ENV: &str = "SILICO_SIMULATION_WORKER";

/// The environment variable naming CalculiX's solver, for when it isn't next to the running
/// executable.
pub const CCX_ENV: &str = "SILICO_CCX";

/// The most one solve may take.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolveLimits {
    /// `solve_seconds`.
    pub time: Duration,
    /// `solve_memory_share`, of this machine's memory.
    pub memory_share: f64,
}

impl Default for SolveLimits {
    /// An hour, and half the machine's memory (section 7.6).
    fn default() -> Self {
        Self {
            time: Duration::from_secs(3600),
            memory_share: 0.5,
        }
    }
}

/// What's solved, as its errors say it.
#[derive(Debug, Clone, Copy)]
pub struct Solving<'a> {
    /// The study's ID, `y0000001`.
    pub id: &'a str,
    /// Its name, `Bracket under load`.
    pub name: &'a str,
    pub nodes: u64,
    pub elements: u64,
}

/// What a solver that ended by itself gave.
#[derive(Debug, Clone, PartialEq)]
pub struct SolverOutput {
    /// The code it exited with. 0 isn't yet an answer: `ccx` exits with it for results cut
    /// short on a full disk.
    pub exit: i32,
    /// All it printed, and all it printed on its error stream.
    pub said: String,
    pub complained: String,
    /// Each file asked for, in the order asked: whole, or none if it isn't there.
    pub files: Vec<Option<Blob>>,
    pub millis: u64,
    /// The room left on the disk its files were on, in bytes.
    pub free: u64,
    /// The most memory it was seen to hold, or that nothing measured it.
    pub memory: MemoryWatch,
}

impl SolverOutput {
    /// Each node's movement, from its first file, `ccx`'s results for `deck`, if it's an answer
    /// to that (section 7.2). Whatever it says on its error stream is read as what it prints is.
    pub fn movements(&self, deck: &Deck) -> Result<Vec<[f64; 3]>, Fault> {
        let said = format!("{}{}", self.said, self.complained);
        let results = self.files.first().and_then(Option::as_ref);
        let answer = Answer {
            exit: self.exit,
            said: &said,
            results: results.map(Blob::as_bytes),
        };
        movements(deck, &answer)
    }
}

/// What stops a solve under way.
pub type StopSolve = Box<dyn Fn() + Send + Sync>;

/// What solves a study's deck.
pub trait Solver: Send + Sync {
    /// What `ccx` gave for `deck`, its first file the results it left. Once it has started,
    /// `started` is given what stops it. Stopped, it answers an error, or what it gave if it had
    /// just finished: the caller goes by its own having asked, and not by the answer.
    fn solve_deck(
        &self,
        deck: Blob,
        solving: Solving<'_>,
        started: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error>;
}

impl Solver for SimulationWorkers {
    fn solve_deck(
        &self,
        deck: Blob,
        solving: Solving<'_>,
        started: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error> {
        self.solve(deck, &["job.frd"], solving, &|worker| {
            started(Box::new(move || {
                worker.kill();
            }));
        })
    }
}

/// The simulation worker and the solver it runs, found once and started for each solve.
pub struct SimulationWorkers {
    programs: Mutex<Option<Programs>>,
    /// Where each solve's directory is made.
    directories: PathBuf,
    limits: SolveLimits,
}

#[derive(Clone)]
struct Programs {
    worker: Arc<Executable>,
    // SEAM: a result's key takes the solver's identity too (the design, 11.2; SIM.9). Then it's
    // held as the worker is, hashed, and checked before each solve.
    ccx: PathBuf,
}

impl Default for SimulationWorkers {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulationWorkers {
    /// The worker and the solver beside the running executable, or those [`SIMULATION_WORKER_ENV`]
    /// and [`CCX_ENV`] name, looked for at the first solve. Directories are made where the
    /// system keeps temporary files.
    pub fn new() -> Self {
        Self {
            programs: Mutex::new(None),
            directories: std::env::temp_dir(),
            limits: SolveLimits::default(),
        }
    }

    /// The worker at `worker`, running the program at `ccx`, for tests and tools.
    pub fn at(worker: &Path, ccx: &Path) -> Result<Self, Error> {
        let programs = Programs {
            worker: Executable::of(worker, WorkerKind::Simulation)?,
            ccx: ccx.to_owned(),
        };
        Ok(Self {
            programs: Mutex::new(Some(programs)),
            ..Self::new()
        })
    }

    /// These, each solve held to `limits`.
    #[must_use]
    pub fn within(self, limits: SolveLimits) -> Self {
        Self { limits, ..self }
    }

    /// These, each solve's directory made in `directories`.
    #[must_use]
    pub fn in_directory(self, directories: &Path) -> Self {
        Self {
            directories: directories.to_owned(),
            ..self
        }
    }

    fn programs(&self) -> Result<Programs, Error> {
        let mut programs = lock(&self.programs);
        if let Some(programs) = programs.as_ref() {
            return Ok(programs.clone());
        }
        let found = Programs {
            worker: Executable::of(&worker_path()?, WorkerKind::Simulation)?,
            ccx: ccx_path()?,
        };
        *programs = Some(found.clone());
        Ok(found)
    }

    /// Solves `deck`, and gives what `ccx` gave, with the files named. Once it has started,
    /// `started` is given what stops it. Killed, it answers an error, or what `ccx` gave if it
    /// had just finished: the caller goes by its own having asked, and not by the answer.
    /// However it ends, no process and no directory is left once this returns, so a caller that
    /// stops a solve to exit waits for that first. A core that dies meanwhile leaves both to
    /// the worker, which only a SIGKILL to the two of them can stop; one that dies before the
    /// worker has read the deck leaves the directory, empty.
    pub fn solve(
        &self,
        deck: Blob,
        files: &[&str],
        solving: Solving<'_>,
        started: &dyn Fn(WorkerKiller),
    ) -> Result<SolverOutput, Error> {
        self.run(deck, files, started)
            .map_err(|error| solving.stopped(error, self.limits))
            .and_then(|solved| solving.output(solved, self.limits))
            .map_err(|error| error.with_feature(solving.id))
    }

    fn run(
        &self,
        deck: Blob,
        files: &[&str],
        started: &dyn Fn(WorkerKiller),
    ) -> Result<DeckSolved, Error> {
        let programs = self.programs()?;
        // Dropped in this order, however this ends: a solver still writing would put its files
        // back.
        struct Run {
            worker: Worker,
            directory: PrivateDirectory,
        }
        // The worker first, since starting it can take a while: until it has read the request
        // it can't remove a directory the core leaves.
        let worker = programs.worker.spawn()?;
        let mut run = Run {
            worker,
            directory: PrivateDirectory::new(&self.directories)?,
        };
        started(run.worker.killer());
        let request = SolveDeck {
            deck,
            directory: run.directory.path.clone().into_os_string(),
            program: programs.ccx.into_os_string(),
            files: files.iter().map(|&file| file.to_owned()).collect(),
            memory_share: self.limits.memory_share,
        };
        // The core's own values, so a wrong one is its bug.
        request
            .check()
            .map_err(|invalid| Error::bug(invalid.message).with_parameter(invalid.parameter))?;
        let op = Op::SolveDeck(Box::new(request));
        let reply = run.worker.call(Generation(0), op, self.limits.time)?;
        answered(reply, files.len())
    }
}

/// What the worker answered a deck that asked for `files` files, if it's an answer to it.
fn answered(reply: Reply, files: usize) -> Result<DeckSolved, Error> {
    match reply {
        Reply::DeckSolved(solved) => match solved.misfit(files) {
            None => Ok(*solved),
            Some(misfit) => Err(Error::new(
                ErrorCode::ProtocolError,
                "the simulation worker's answer doesn't fit the deck it was given",
            )
            .with_cause(misfit)
            .with_suggestion(broken_worker(WorkerKind::Simulation))),
        },
        other => Err(crate::kernel::unexpected_of(
            WorkerKind::Simulation,
            "SolveDeck",
            &other,
        )),
    }
}

/// The simulation worker executable: [`SIMULATION_WORKER_ENV`], or `silico-simulation-worker`
/// next to the running executable.
pub fn worker_path() -> Result<PathBuf, Error> {
    crate::worker::worker_path(
        SIMULATION_WORKER_ENV,
        "silico-simulation-worker",
        "simulation worker",
        "cargo build -p silico-simulation --bin silico-simulation-worker",
    )
}

/// CalculiX's solver: [`CCX_ENV`], or `ccx` next to the running executable.
pub fn ccx_path() -> Result<PathBuf, Error> {
    // SEAM: it's built into target/ccx, and nothing puts it beside Silico yet (SIM.9).
    crate::worker::worker_path(CCX_ENV, "ccx", "CalculiX solver", "pixi run ccx")
}

/// What to do about a solve that wanted more memory.
const LESS_MEMORY: &str = "set a larger mesh.size: fewer nodes need less memory, and a solid block needs several times what a thin part does at the same count";

/// What to do about a fault no study makes.
const REPORT: &str = "this is a fault in Silico or its solver, not in the study: report it with the deck, which export writes";

impl Solving<'_> {
    /// `error`, which came before any answer of the worker's, as this study's.
    fn stopped(&self, error: Error, limits: SolveLimits) -> Error {
        // The solve's own time, not a worker's that never started.
        if error.code() == ErrorCode::WorkerTimeout
            && error.advice() == Some(&Advice::SimplifyOrWait)
        {
            return error
                .with_message(format!(
                    "{}: the solve didn't finish in {}",
                    study(self.id, self.name),
                    seconds(limits.time)
                ))
                .reworded("set a larger mesh.size: fewer nodes are solved sooner");
        }
        let message = format!("{}: {}", study(self.id, self.name), error.message());
        let error = error.with_message(message);
        // Its values are the core's own, so all it can be refused for is its size: of a deck no
        // request carries, or of results no reply does.
        if error.code() == ErrorCode::InvalidInput {
            return error.with_parameter("mesh.size").with_suggestion(
                "set a larger mesh.size: fewer nodes make a smaller deck and smaller results",
            );
        }
        error
    }

    /// What the solver gave, if it ended by itself and for no want of memory.
    fn output(&self, solved: DeckSolved, limits: SolveLimits) -> Result<SolverOutput, Error> {
        if solved.memory == MemoryWatch::NotMeasured {
            tracing::warn!(
                "the solver's memory wasn't measured: Silico can't yet read it on this platform, \
                 so only the system bounded it"
            );
        }
        let study = study(self.id, self.name);
        let after = seconds(Duration::from_millis(solved.millis));
        let said = text(&solved.printed);
        let complained = text(&solved.complained);
        let want = format!(
            "{} nodes and {} elements need more",
            grouped(self.nodes),
            grouped(self.elements)
        );
        let exhausted = |message, cause, suggestion| {
            Err(Error::new(ErrorCode::ResourceExhausted, message)
                .with_parameter("mesh.size")
                .with_cause(cause)
                .with_suggestion(suggestion))
        };
        let exit = match solved.ended {
            ProgramEnd::Exited(exit) => exit,
            ProgramEnd::PastMemory { held } => {
                let bound = match solved.memory {
                    MemoryWatch::Watched { bound, .. } => {
                        format!(", and may hold {}", grouped(bound))
                    }
                    MemoryWatch::NotMeasured => String::new(),
                };
                return exhausted(
                    format!(
                        "{study}: the solve was stopped at {:.2} GB, {} this machine's memory, \
                         after {after}; {want}",
                        held as f64 / 1e9,
                        share(limits.memory_share)
                    ),
                    format!(
                        "it held {} bytes, resident and swapped{bound}",
                        grouped(held)
                    ),
                    LESS_MEMORY.to_owned(),
                );
            }
            ProgramEnd::Signalled(libc::SIGKILL) => {
                // What it held says how likely that is, so it goes with it.
                let held = match solved.memory {
                    MemoryWatch::Watched {
                        bound,
                        most: Some(most),
                    } => format!(
                        "the most it was seen to hold was {} bytes, and it may hold {}",
                        grouped(most),
                        grouped(bound)
                    ),
                    MemoryWatch::Watched { most: None, .. } | MemoryWatch::NotMeasured => {
                        "what it held wasn't measured".to_owned()
                    }
                };
                return exhausted(
                    format!(
                        "{study}: the solver was killed after {after}, most likely by the system \
                         for want of memory"
                    ),
                    format!(
                        "ccx was killed by {}; {held}",
                        describe_signal(libc::SIGKILL)
                    ),
                    format!(
                        "{LESS_MEMORY}; if it's killed at once, or on a small study too, check \
                         Silico's install (macOS kills a program whose code signature is broken)"
                    ),
                );
            }
            ProgramEnd::Signalled(signal) => {
                let error = Error::new(
                    ErrorCode::WorkerCrashed,
                    format!("{study}: the solver crashed after {after}"),
                )
                .with_cause(with_last_words(
                    format!("ccx was killed by {}", describe_signal(signal)),
                    &said,
                    &complained,
                ));
                return Err(if FAULTS.contains(&signal) {
                    error.with_suggestion(REPORT)
                } else {
                    error.with_advice(Advice::TryAgain {
                        once_more: false,
                        why: "the solver was stopped from outside, not by this study".to_owned(),
                    })
                });
            }
        };
        // Its own two ways to say it was refused memory (the solver study, section 4).
        if exit == 16 || exit == 255 && complained.contains("ALLOCATE failure") {
            return exhausted(
                format!("{study}: the solver ran out of memory after {after}; {want}"),
                with_last_words(format!("ccx exited with {exit}"), &said, &complained),
                LESS_MEMORY.to_owned(),
            );
        }
        // Its complaints are what tells a refused deck from an answer, so none may be missing.
        for (stream, printed) in [
            ("printed", &solved.printed),
            ("complained", &solved.complained),
        ] {
            if !printed.is_whole() {
                return Err(Error::bug(format!(
                    "{study}: the solver {stream} more than Silico keeps"
                ))
                .with_cause(format!(
                    "{} bytes, and {} are kept",
                    grouped(printed.bytes),
                    grouped(printed.kept.as_bytes().len() as u64)
                )));
            }
        }
        Ok(SolverOutput {
            exit,
            said,
            complained,
            files: solved.files,
            millis: solved.millis,
            free: solved.free,
            memory: solved.memory,
        })
    }
}

/// A study as messages name it: `y0000001 "Bracket under load"`.
pub(crate) fn study(id: &str, name: &str) -> String {
    format!("{id} \"{name}\"")
}

/// A stream's text. The solver writes ASCII, so what isn't text is shown as a replacement
/// character rather than refused.
fn text(printed: &Printed) -> String {
    String::from_utf8_lossy(printed.kept.as_bytes()).into_owned()
}

/// `cause`, and the last the solver printed: of its error stream, or of the other where that's
/// empty.
fn with_last_words(cause: String, said: &str, complained: &str) -> String {
    /// Each at most as many of, the lines and a line's characters.
    const LINES: usize = 10;
    const CHARACTERS: usize = 200;
    let lines = |text: &str| {
        let spoken = text.lines().filter(|line| !line.trim().is_empty());
        let mut last: Vec<String> = spoken
            .rev()
            .take(LINES)
            .map(|line| line.chars().take(CHARACTERS).collect())
            .collect();
        last.reverse();
        last.join("\n")
    };
    let words = match lines(complained) {
        words if words.is_empty() => lines(said),
        words => words,
    };
    if words.is_empty() {
        return cause;
    }
    format!("{cause}; its last output:\n{words}")
}

/// `212 s`, or `0.3 s` under ten.
fn seconds(time: Duration) -> String {
    let seconds = time.as_secs_f64();
    if seconds < 9.95 {
        format!("{seconds:.1} s")
    } else {
        format!("{seconds:.0} s")
    }
}

/// `half`, or `25% of`.
fn share(share: f64) -> String {
    if share == 0.5 {
        "half".to_owned()
    } else {
        format!("{}% of", format_significant(share * 100.0))
    }
}

/// `120,608`.
fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// A directory of the user's alone, removed with what's in it when it's dropped.
struct PrivateDirectory {
    path: PathBuf,
}

impl PrivateDirectory {
    /// One in `parent`. Making it fails where its name is taken, by anything, so it's new.
    fn new(parent: &Path) -> Result<Self, Error> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        /// Names tried, past those a process that had this one's ID left behind.
        const TRIES: usize = 1000;
        let failed = |e: io::Error| {
            let message = format!(
                "couldn't make a directory for the solve in {}",
                parent.display()
            );
            disk_full(&e, &message)
                .or_else(|| shortage(&e, &message))
                .unwrap_or_else(|| {
                    Error::new(ErrorCode::IoFailed, message)
                        .with_cause(e.to_string())
                        .with_suggestion(
                            "point TMPDIR at a directory Silico may write to, then start it again",
                        )
                })
        };
        // The solver runs elsewhere than here, so a relative path would name another place.
        let parent = std::path::absolute(parent).map_err(failed)?;
        for _ in 0..TRIES {
            let name = format!(
                "silico-solve-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = parent.join(name);
            match std::fs::DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(failed(e)),
            }
        }
        Err(failed(io::ErrorKind::AlreadyExists.into()))
    }
}

impl Drop for PrivateDirectory {
    fn drop(&mut self) {
        /// Some five seconds' worth.
        const TRIES: usize = 1000;
        if let Err(e) = removed(TRIES, || std::fs::remove_dir_all(&self.path)) {
            tracing::warn!(
                "a solve's directory is left behind, {}: {e}",
                self.path.display()
            );
        }
    }
}

/// A directory gone, by `remove`: tried again, up to `tries` times, while it finds something
/// new in it. A solver just killed ends within some 30 ms (the solver study, section 4), and
/// can finish making a file until it does.
fn removed(tries: usize, mut remove: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 1..tries {
        match remove().map_err(|e| (e.kind(), e)) {
            Err((io::ErrorKind::DirectoryNotEmpty, _)) => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err((io::ErrorKind::NotFound, _)) => return Ok(()),
            ended => return ended.map_err(|(_, e)| e),
        }
    }
    remove()
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::time::Instant;

    use super::*;

    const BRACKET: Solving<'static> = Solving {
        id: "y0000001",
        name: "Bracket under load",
        nodes: 120_608,
        elements: 75_906,
    };

    fn printed(text: &str) -> Printed {
        Printed {
            kept: Blob::inline(text.as_bytes().to_vec()),
            bytes: text.len() as u64,
        }
    }

    /// One that ended so after 212 s, having printed this, under half of 16 GB.
    fn solved(ended: ProgramEnd, said: &str, complained: &str) -> DeckSolved {
        DeckSolved {
            ended,
            printed: printed(said),
            complained: printed(complained),
            files: vec![None],
            millis: 212_400,
            free: 1 << 40,
            memory: MemoryWatch::Watched {
                bound: 8_000_000_000,
                most: Some(8_001_536_000),
            },
        }
    }

    fn refused(solved: DeckSolved, limits: SolveLimits) -> Error {
        BRACKET.output(solved, limits).unwrap_err()
    }

    #[test]
    fn a_solve_past_its_memory_is_worded_as_the_design_has_it() {
        let ended = ProgramEnd::PastMemory {
            held: 8_001_536_000,
        };
        let error = refused(solved(ended, "", ""), SolveLimits::default());
        assert_eq!(error.code(), ErrorCode::ResourceExhausted);
        assert_eq!(error.parameter(), Some("mesh.size"));
        // Section 10.4, word for word.
        assert_eq!(
            error.message(),
            "y0000001 \"Bracket under load\": the solve was stopped at 8.00 GB, half this \
             machine's memory, after 212 s; 120,608 nodes and 75,906 elements need more"
        );
        assert_eq!(
            error.suggestion(),
            Some(
                "set a larger mesh.size: fewer nodes need less memory, and a solid block needs \
                 several times what a thin part does at the same count"
            )
        );
        assert_eq!(
            error.cause(),
            Some("it held 8,001,536,000 bytes, resident and swapped, and may hold 8,000,000,000")
        );
        let quarter = SolveLimits {
            memory_share: 0.25,
            ..SolveLimits::default()
        };
        let error = refused(solved(ended, "", ""), quarter);
        assert!(
            error
                .message()
                .contains("at 8.00 GB, 25% of this machine's memory, after"),
            "{error}"
        );
    }

    #[test]
    fn a_solve_out_of_time_says_how_much_it_had_and_a_worker_that_never_started_that() {
        let timeout = |advice| {
            let error = Error::new(ErrorCode::WorkerTimeout, "SolveDeck took too long");
            BRACKET.stopped(error.with_advice(advice), SolveLimits::default())
        };
        let ran = timeout(Advice::SimplifyOrWait);
        assert_eq!(
            ran.message(),
            "y0000001 \"Bracket under load\": the solve didn't finish in 3600 s"
        );
        assert_eq!(
            ran.suggestion(),
            Some("set a larger mesh.size: fewer nodes are solved sooner")
        );
        let unstarted = timeout(Advice::TryAgain {
            once_more: false,
            why: "it hadn't started".to_owned(),
        });
        assert_eq!(
            unstarted.message(),
            "y0000001 \"Bracket under load\": SolveDeck took too long"
        );
        assert_eq!(
            unstarted.suggestion(),
            Some("try the request again: it hadn't started")
        );
    }

    #[test]
    fn a_deck_or_results_too_large_to_send_ask_for_fewer_nodes() {
        let error = Error::new(ErrorCode::InvalidInput, "SolveDeck couldn't be sent");
        let error = BRACKET.stopped(
            error.with_suggestion("send smaller shapes"),
            SolveLimits::default(),
        );
        assert_eq!(
            error.message(),
            "y0000001 \"Bracket under load\": SolveDeck couldn't be sent"
        );
        assert_eq!(error.parameter(), Some("mesh.size"));
        assert_eq!(
            error.suggestion(),
            Some("set a larger mesh.size: fewer nodes make a smaller deck and smaller results")
        );
    }

    #[test]
    fn an_answer_to_another_deck_is_the_workers_fault() {
        let solved = solved(ProgramEnd::Exited(0), "", "");
        let reply = Reply::DeckSolved(Box::new(solved.clone()));
        assert_eq!(answered(reply, 1).unwrap(), solved);
        let mut two = solved;
        two.files.push(None);
        let misfit = answered(Reply::DeckSolved(Box::new(two)), 1).unwrap_err();
        assert_eq!(misfit.code(), ErrorCode::ProtocolError);
        assert_eq!(misfit.cause(), Some("2 files, and 1 were asked for"));
        let echo = Reply::Echo {
            data: Blob::inline(vec![]),
        };
        let other = answered(echo, 1).unwrap_err();
        assert_eq!(other.code(), ErrorCode::ProtocolError);
        assert!(other.message().contains("SolveDeck"), "{other}");
    }

    #[test]
    fn a_solver_stopped_by_a_signal_is_worded_by_whose_it_was() {
        let ended = |signal| {
            refused(
                solved(ProgramEnd::Signalled(signal), "", ""),
                SolveLimits::default(),
            )
        };
        for fault in FAULTS {
            let error = ended(fault);
            assert_eq!(error.code(), ErrorCode::WorkerCrashed, "{fault}");
            assert_eq!(error.suggestion(), Some(REPORT), "{fault}");
        }
        let outside = ended(libc::SIGTERM);
        assert_eq!(outside.code(), ErrorCode::WorkerCrashed);
        assert_eq!(
            outside.suggestion(),
            Some("try the request again: the solver was stopped from outside, not by this study")
        );
        assert_eq!(
            outside.cause(),
            Some("ccx was killed by signal 15 (SIGTERM)")
        );
    }

    #[test]
    fn a_solver_nobody_says_they_killed_is_reported_with_what_it_held() {
        // The system's most likely doing, for want of memory; but one killed holding next to
        // nothing needs another reading, and it's there to be had.
        let killed = |memory| {
            let mut killed = solved(ProgramEnd::Signalled(libc::SIGKILL), "", "");
            killed.memory = memory;
            refused(killed, SolveLimits::default())
        };
        let bound = 8_000_000_000;
        let small = killed(MemoryWatch::Watched {
            bound,
            most: Some(2_000_000),
        });
        assert_eq!(small.code(), ErrorCode::ResourceExhausted);
        assert_eq!(small.parameter(), Some("mesh.size"));
        assert_eq!(
            small.message(),
            "y0000001 \"Bracket under load\": the solver was killed after 212 s, most likely by \
             the system for want of memory"
        );
        assert_eq!(
            small.cause(),
            Some(
                "ccx was killed by signal 9 (SIGKILL); the most it was seen to hold was \
                 2,000,000 bytes, and it may hold 8,000,000,000"
            )
        );
        let suggestion = small.suggestion().unwrap();
        assert!(suggestion.starts_with(LESS_MEMORY), "{suggestion}");
        assert!(
            suggestion.contains("on a small study too, check Silico's install"),
            "{suggestion}"
        );
        let unseen = MemoryWatch::Watched { bound, most: None };
        for memory in [unseen, MemoryWatch::NotMeasured] {
            assert_eq!(
                killed(memory).cause(),
                Some("ccx was killed by signal 9 (SIGKILL); what it held wasn't measured")
            );
        }
    }

    #[test]
    fn what_a_solver_prints_need_not_be_text() {
        let mut solved = solved(ProgramEnd::Exited(0), "", "");
        solved.printed = Printed {
            kept: Blob::inline(b"node\xff 7\n".to_vec()),
            bytes: 8,
        };
        let output = BRACKET.output(solved, SolveLimits::default()).unwrap();
        assert_eq!(output.said, "node\u{fffd} 7\n");
    }

    #[test]
    fn only_its_own_two_words_for_it_say_a_solver_had_no_memory() {
        let ended = |exit, said: &str, complained: &str| {
            BRACKET.output(
                solved(ProgramEnd::Exited(exit), said, complained),
                SolveLimits::default(),
            )
        };
        let allocate = "ALLOCATE failure : bytes 800";
        for refused in [ended(16, "", ""), ended(255, "", allocate)] {
            assert_eq!(refused.unwrap_err().code(), ErrorCode::ResourceExhausted);
        }
        for (exit, said, complained) in [
            (0, "", ""),
            (255, "", ""),
            // Not on the stream it says it on, nor with the code it ends with.
            (255, allocate, ""),
            (0, "", allocate),
            (201, "*ERROR", ""),
        ] {
            let output = ended(exit, said, complained).unwrap();
            assert_eq!(
                (
                    output.exit,
                    output.said.as_str(),
                    output.complained.as_str()
                ),
                (exit, said, complained)
            );
        }
        // One cut short could have dropped the complaint, on either stream.
        for (stream, printed, complained) in [("printed", 1, 0), ("complained", 0, 1)] {
            let mut solved = solved(ProgramEnd::Exited(0), "", "");
            solved.printed.bytes = printed;
            solved.complained.bytes = complained;
            let error = refused(solved, SolveLimits::default());
            assert_eq!(error.code(), ErrorCode::Internal);
            assert_eq!(
                error.message(),
                format!(
                    "y0000001 \"Bracket under load\": the solver {stream} more than Silico keeps"
                )
            );
            assert_eq!(error.cause(), Some("1 bytes, and 0 are kept"));
        }
    }

    #[test]
    fn the_last_words_are_the_error_streams_first_and_short() {
        let last =
            |said: &str, complained: &str| with_last_words("it".to_owned(), said, complained);
        assert_eq!(last("", " \n"), "it");
        assert_eq!(last("said\n\n", "\n"), "it; its last output:\nsaid");
        assert_eq!(
            last("said", "complained\n"),
            "it; its last output:\ncomplained"
        );
        // The last ten of twelve, in order, and 200 characters of one.
        let twelve: Vec<String> = (1..=12).map(|n| n.to_string()).collect();
        assert_eq!(
            last(&twelve.join("\n"), ""),
            "it; its last output:\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12"
        );
        assert_eq!(
            last(&"\u{e9}".repeat(201), ""),
            format!("it; its last output:\n{}", "\u{e9}".repeat(200))
        );
    }

    #[test]
    fn memory_nobody_measured_is_warned_of() {
        let logged = |memory| {
            let log = tempfile::NamedTempFile::new().unwrap();
            let subscriber = tracing_subscriber::fmt()
                .with_writer(Arc::new(log.reopen().unwrap()))
                .finish();
            let mut solved = solved(ProgramEnd::Exited(0), "", "");
            solved.memory = memory;
            tracing::subscriber::with_default(subscriber, || {
                BRACKET.output(solved, SolveLimits::default()).unwrap();
            });
            std::fs::read_to_string(log.path()).unwrap()
        };
        let watched = MemoryWatch::Watched {
            bound: 8,
            most: Some(7),
        };
        assert_eq!(logged(watched), "");
        let warned = logged(MemoryWatch::NotMeasured);
        assert!(
            warned.contains("the solver's memory wasn't measured"),
            "{warned}"
        );
    }

    #[test]
    fn a_directory_something_is_still_written_to_is_removed_again() {
        use std::io::ErrorKind::{DirectoryNotEmpty, NotFound, PermissionDenied};
        // What each try meets, and how it ends, after how many.
        for (met, ended, tries) in [
            (vec![], None, 1),
            (vec![DirectoryNotEmpty, DirectoryNotEmpty], None, 3),
            // The worker got there first.
            (vec![NotFound], None, 1),
            (vec![DirectoryNotEmpty, NotFound], None, 2),
            (vec![PermissionDenied], Some(PermissionDenied), 1),
            (vec![DirectoryNotEmpty; 9], Some(DirectoryNotEmpty), 4),
        ] {
            let mut tried = 0;
            let began = Instant::now();
            let removed = removed(4, || {
                tried += 1;
                met.get(tried - 1).map_or(Ok(()), |&kind| Err(kind.into()))
            });
            assert_eq!(removed.err().map(|e| e.kind()), ended, "{met:?}");
            assert_eq!(tried, tries, "{met:?}");
            // Time for a solver to end between one and the next.
            let waits = met
                .iter()
                .take(3)
                .filter(|&&kind| kind == DirectoryNotEmpty);
            assert!(began.elapsed() >= Duration::from_millis(5) * waits.count() as u32);
        }
    }

    #[test]
    fn times_shares_and_counts_read_as_people_write_them() {
        for (millis, said) in [
            (0, "0.0 s"),
            (300, "0.3 s"),
            (9_940, "9.9 s"),
            (9_950, "10 s"),
            (212_400, "212 s"),
            (3_600_000, "3600 s"),
        ] {
            assert_eq!(seconds(Duration::from_millis(millis)), said);
        }
        for (count, said) in [
            (0, "0"),
            (999, "999"),
            (1_000, "1,000"),
            (75_906, "75,906"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(grouped(count), said);
        }
        assert_eq!(share(0.5), "half");
        assert_eq!(share(1.0), "100% of");
        // 7.000000000000001 as doubles have it.
        assert_eq!(share(0.07), "7% of");
    }

    #[test]
    fn a_solves_directory_is_new_the_users_alone_and_gone_with_what_is_in_it() {
        let parent = tempfile::tempdir().unwrap();
        // Names this process would take, taken: by files, which stay as they are.
        let taken: Vec<PathBuf> = (0..200)
            .map(|n| {
                let name = format!("silico-solve-{}-{n}", std::process::id());
                parent.path().join(name)
            })
            .collect();
        for path in &taken {
            std::fs::write(path, "theirs").unwrap();
        }
        let first = PrivateDirectory::new(parent.path()).unwrap();
        let second = PrivateDirectory::new(parent.path()).unwrap();
        assert_ne!(first.path, second.path);
        for made in [first, second] {
            let path = made.path.clone();
            assert!(path.is_absolute());
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
            std::fs::create_dir(path.join("deep")).unwrap();
            std::fs::write(path.join("deep/job.frd"), "1C").unwrap();
            drop(made);
            assert!(!path.exists());
        }
        for path in &taken {
            assert_eq!(std::fs::read(path).unwrap(), b"theirs");
        }
    }

    #[test]
    fn a_directory_a_dying_solver_still_writes_to_is_removed() {
        let parent = tempfile::tempdir().unwrap();
        // Many, since a removal can win the race it's retried for.
        for _ in 0..50 {
            let made = PrivateDirectory::new(parent.path()).unwrap();
            let path = made.path.clone();
            let (started, writing) = std::sync::mpsc::channel();
            let writer = std::thread::spawn(move || {
                // Files put back as fast as they're removed, for a while or until there's
                // nowhere to.
                let end = Instant::now() + Duration::from_millis(50);
                let mut names = 0..;
                while Instant::now() < end
                    && names
                        .next()
                        .is_some_and(|n: u32| std::fs::write(path.join(n.to_string()), "").is_ok())
                {
                    let _ = started.send(());
                }
            });
            writing.recv().unwrap();
            drop(made);
            writer.join().unwrap();
            assert_eq!(std::fs::read_dir(parent.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn the_solver_is_looked_for_by_its_own_name_and_variable() {
        // SILICO_CCX isn't set for tests, so it's looked for beside this build, which may have
        // one.
        match ccx_path() {
            Ok(path) => assert!(path.ends_with("ccx"), "{}", path.display()),
            Err(missing) => {
                assert_eq!(missing.code(), ErrorCode::WorkerUnavailable, "{missing}");
                let said = format!("{missing} {:?}", missing.suggestion());
                for word in ["CalculiX solver", "looks for ccx", CCX_ENV, "pixi run ccx"] {
                    assert!(said.contains(word), "{word}: {said}");
                }
            }
        }
    }

    #[test]
    fn a_directory_that_cannot_be_made_names_where() {
        let parent = tempfile::tempdir().unwrap();
        let missing = parent.path().join("missing");
        let error = PrivateDirectory::new(&missing).err().unwrap();
        assert_eq!(error.code(), ErrorCode::IoFailed);
        assert_eq!(
            error.message(),
            format!(
                "couldn't make a directory for the solve in {}",
                missing.display()
            )
        );
    }
}
