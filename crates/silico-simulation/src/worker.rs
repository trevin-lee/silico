//! The worker's side of a solve: its loop, and the directory that isn't left behind.

use std::io;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use silico_protocol::{Failure, Op, Refusal, Reply, SolveDeck};

use crate::program::{self, Unsolved};

/// The worker computes nothing itself, so it checks no floating-point traps. The solver starts
/// with none on, since a program's floating-point settings are reset as it starts.
pub const PLATFORM: silico_worker::Platform = silico_worker::Platform {
    traps: silico_worker::Traps::Unchecked,
    built_from: "Rust alone; the solver is a program of its own",
};

/// The worker process.
pub fn run() -> ExitCode {
    let socket = match silico_worker::start(&PLATFORM) {
        Ok(socket) => socket,
        Err(code) => return code,
    };
    let mut worker = match Worker::new(&socket) {
        Ok(worker) => worker,
        Err(e) => {
            tracing::error!("the core's socket couldn't be shared: {e}");
            return ExitCode::FAILURE;
        }
    };
    let served = silico_worker::serve(socket, &PLATFORM, |_, _, op, _| worker.handle(op));
    // The core has gone, or can't be spoken to. Before that's logged, since the log went to the
    // core too.
    drop(worker);
    silico_worker::ended(served)
}

/// What the worker keeps between requests. Dropped, it removes the last solve's directory.
pub struct Worker {
    /// The core's socket, watched while a solver runs.
    core: UnixStream,
    /// The last solve's directory, for the worker to remove if the core has gone. The core
    /// removes it otherwise, after it has killed this worker.
    directory: Option<PathBuf>,
}

impl Worker {
    /// A worker whose core is at the other end of `socket`.
    pub fn new(socket: &UnixStream) -> io::Result<Self> {
        Ok(Self {
            core: socket.try_clone()?,
            directory: None,
        })
    }

    /// Runs a deck, or answers the echo every worker does. Anything else is another worker's
    /// (or a test operation).
    pub fn handle(&mut self, op: Op) -> Result<Reply, Failure> {
        match op {
            Op::SolveDeck(deck) => self.solve(&deck),
            Op::Echo { data } => Ok(Reply::Echo { data }),
            Op::Debug(_) => Err(Failure::new(Refusal::TestOperation {
                op: op.name().to_owned(),
            })),
            _ => Err(Failure::new(Refusal::OtherWorkersOp {
                op: op.name().to_owned(),
            })),
        }
    }

    fn solve(&mut self, deck: &SolveDeck) -> Result<Reply, Failure> {
        deck.check().map_err(|invalid| {
            Failure::new(Refusal::InvalidParameter {
                parameter: invalid.parameter.to_owned(),
                message: invalid.message,
            })
        })?;
        let directory = Path::new(&deck.directory);
        // Before it's one to remove, with whatever is in it.
        if let Err(problem) = new_directory(directory) {
            return Err(internal(format!(
                "{} isn't a new directory: {problem}",
                directory.display()
            )));
        }
        self.directory = Some(directory.to_owned());
        match program::solve(deck, directory, &self.core) {
            Ok(solved) => Ok(Reply::DeckSolved(Box::new(solved))),
            Err(Unsolved::Failed(failure)) => Err(failure),
            Err(Unsolved::CoreGone) => {
                self.remove_directory();
                // Nobody reads it. Writing it ends the loop.
                Err(internal("the core has gone".to_owned()))
            }
        }
    }

    fn remove_directory(&mut self) {
        // What can't be removed is left: there's nobody to tell. It's already gone if the core
        // had got as far as removing it.
        if let Some(directory) = self.directory.take() {
            let _ = std::fs::remove_dir_all(directory);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.remove_directory();
    }
}

/// Nothing, if `directory` is a directory, not a link to one, with nothing in it.
fn new_directory(directory: &Path) -> Result<(), String> {
    let found = std::fs::symlink_metadata(directory).map_err(|e| e.to_string())?;
    if !found.is_dir() {
        return Err("it isn't a directory".to_owned());
    }
    let mut held = std::fs::read_dir(directory).map_err(|e| e.to_string())?;
    match held.next() {
        None => Ok(()),
        Some(_) => Err("it isn't empty".to_owned()),
    }
}

pub(crate) fn internal(what: String) -> Failure {
    Failure::new(Refusal::Internal { what })
}
