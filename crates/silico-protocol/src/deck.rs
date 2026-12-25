//! A deck solved by CalculiX's solver, `ccx`, a program of its own that the simulation
//! worker runs (docs/design/simulation.md, section 4.2). The deck goes in as bytes, and what
//! the program printed and wrote comes back as bytes. The worker reads none of it: whether an
//! answer counts, and what a failure is, the core decides.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Blob, InvalidParameter};

/// The name of every deck's job. The program is run on `job.inp`, and its own files are named
/// from it: `job.frd`, `job.dat`, and so on.
pub const DECK_JOB: &str = "job";

/// How much of what the program prints a reply carries, of each of its two streams: 16 MiB.
/// The solver study's decks print a few kilobytes. A program that prints without end is still
/// read, so it isn't held up, and what it printed past this is counted and dropped.
pub const MAX_PRINTED: usize = 16 * 1024 * 1024;

/// A deck to solve ([`crate::Op::SolveDeck`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SolveDeck {
    /// The deck, written as `job.inp`.
    pub deck: Blob,
    /// Where the program runs: a new, empty directory of the user's alone. The core makes it
    /// and removes it. The worker removes it only where the core has gone, or may have: where the
    /// worker is asked to end.
    pub directory: OsString,
    /// The program: `ccx`, beside Silico's workers.
    pub program: OsString,
    /// The files to send back, by name.
    pub files: Vec<String>,
    /// The most memory the program may hold, as a share of this machine's.
    pub memory_share: f64,
}

/// What became of a deck ([`crate::Reply::DeckSolved`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckSolved {
    pub ended: ProgramEnd,
    pub printed: Printed,
    /// What it printed on its error stream.
    pub complained: Printed,
    /// Each file asked for, in the order asked: whole, as the program left it, or `None` if it
    /// isn't there. A program that didn't end by itself has a `None` for each.
    pub files: Vec<Option<Blob>>,
    /// How long it ran, in milliseconds.
    pub millis: u64,
    /// The room left on the directory's disk once it ended, in bytes. The program can exit
    /// with 0 having written its results short on a full disk.
    pub free: u64,
    pub memory: MemoryWatch,
}

/// How the program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProgramEnd {
    /// By itself, with this code.
    Exited(i32),
    /// By this signal, which the worker didn't send.
    Signalled(i32),
    /// The worker killed it, for holding `held` bytes, more than the bound.
    PastMemory { held: u64 },
}

/// One of the program's streams: the first [`MAX_PRINTED`] bytes, and how many there were.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Printed {
    pub kept: Blob,
    pub bytes: u64,
}

impl Printed {
    /// Whether this is all the program printed.
    pub fn is_whole(&self) -> bool {
        self.bytes == self.kept.as_bytes().len() as u64
    }
}

/// Whether the program's memory was watched while it ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MemoryWatch {
    /// Sampled against `bound` bytes. `most` is the most a sample found, resident and swapped
    /// together, or none where the program ended before one could be taken.
    Watched { bound: u64, most: Option<u64> },
    /// Not measured: Silico can't yet read what a process holds on this platform, so nothing
    /// but the system bounded it.
    NotMeasured,
}

impl SolveDeck {
    /// Nothing, if this can be run: absolute paths; a share of memory above 0 and at most 1;
    /// and the names of files in the directory itself, each once.
    pub fn check(&self) -> Result<(), InvalidParameter> {
        let invalid = |parameter, message| Err(InvalidParameter { parameter, message });
        for (parameter, path) in [("directory", &self.directory), ("program", &self.program)] {
            if !Path::new(path).is_absolute() {
                return invalid(
                    parameter,
                    format!("the {parameter} {path:?} isn't an absolute path"),
                );
            }
        }
        for (at, file) in self.files.iter().enumerate() {
            // One plain component is itself: `..`, `a/b`, `a/`, and an empty name aren't.
            let plain = Path::new(file).file_name() == Some(OsStr::new(file.as_str()));
            if !plain || file.contains('\0') {
                return invalid("files", format!("{file:?} isn't the name of a file"));
            }
            if self.files[..at].contains(file) {
                return invalid("files", format!("{file:?} is asked for twice"));
            }
        }
        if !(self.memory_share > 0.0 && self.memory_share <= 1.0) {
            return invalid(
                "memory_share",
                format!(
                    "the share of memory must be above 0 and at most 1, got {}",
                    self.memory_share
                ),
            );
        }
        Ok(())
    }
}

impl DeckSolved {
    /// What's wrong with this as an answer to a deck that asked for `files` files, if
    /// anything: that many, and none of a program that didn't end by itself; no stream longer
    /// than it counts; and a bound that was passed where it says so.
    pub fn misfit(&self, files: usize) -> Option<String> {
        if self.files.len() != files {
            return Some(format!(
                "{} files, and {files} were asked for",
                self.files.len()
            ));
        }
        if !matches!(self.ended, ProgramEnd::Exited(_)) && self.files.iter().any(Option::is_some) {
            return Some("a file of a program that didn't end by itself".to_owned());
        }
        for (stream, printed) in [("printed", &self.printed), ("complained", &self.complained)] {
            if printed.bytes < printed.kept.as_bytes().len() as u64 {
                return Some(format!("more {stream} than it counts"));
            }
        }
        match (self.ended, self.memory) {
            (ProgramEnd::PastMemory { held }, MemoryWatch::Watched { bound, .. })
                if held <= bound =>
            {
                Some(format!(
                    "a program stopped at {held} bytes, and it may hold {bound}"
                ))
            }
            (ProgramEnd::PastMemory { .. }, MemoryWatch::NotMeasured) => {
                Some("a program stopped for memory nobody measured".to_owned())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> SolveDeck {
        SolveDeck {
            deck: Blob::inline(b"*STEP\n".to_vec()),
            directory: "/tmp/one".into(),
            program: "/opt/silico/ccx".into(),
            files: vec!["job.frd".to_owned(), "spooles.out".to_owned()],
            memory_share: 0.5,
        }
    }

    #[test]
    fn a_deck_is_checked_before_it_is_run() {
        assert_eq!(deck().check(), Ok(()));
        let refused = |change: &dyn Fn(&mut SolveDeck)| {
            let mut deck = deck();
            change(&mut deck);
            let refused = deck.check().unwrap_err();
            (refused.parameter, refused.message)
        };
        for path in ["", "one", "./one", "../one"] {
            assert_eq!(
                refused(&|d| d.directory = path.into()),
                (
                    "directory",
                    format!("the directory {path:?} isn't an absolute path")
                )
            );
            assert_eq!(refused(&|d| d.program = path.into()).0, "program");
        }
        // Nothing but a name in the directory itself.
        for name in [
            "",
            ".",
            "..",
            "/",
            "/etc/passwd",
            "a/b",
            "../job.frd",
            "job.frd/",
            "job\0.frd",
        ] {
            assert_eq!(
                refused(&|d| d.files = vec!["job.frd".to_owned(), name.to_owned()]),
                ("files", format!("{name:?} isn't the name of a file"))
            );
        }
        assert_eq!(
            refused(&|d| d.files = ["a", "b", "a"].map(str::to_owned).to_vec()),
            ("files", "\"a\" is asked for twice".to_owned())
        );
        for share in [0.0, -0.0, -0.5, 1.000_000_1, f64::INFINITY, f64::NAN] {
            assert_eq!(
                refused(&|d| d.memory_share = share),
                (
                    "memory_share",
                    format!("the share of memory must be above 0 and at most 1, got {share}")
                )
            );
        }
        for share in [f64::MIN_POSITIVE, 1.0] {
            let mut deck = deck();
            deck.memory_share = share;
            assert_eq!(deck.check(), Ok(()));
        }
    }

    #[test]
    fn an_answer_fits_the_deck_it_answers() {
        let printed = |text: &str| Printed {
            kept: Blob::inline(text.as_bytes().to_vec()),
            bytes: text.len() as u64,
        };
        let watched = MemoryWatch::Watched {
            bound: 100,
            most: Some(7),
        };
        let solved = DeckSolved {
            ended: ProgramEnd::Exited(0),
            printed: printed("Job finished"),
            complained: printed(""),
            files: vec![Some(Blob::inline(vec![1])), None],
            millis: 12,
            free: 0,
            memory: watched,
        };
        assert_eq!(solved.misfit(2), None);
        let misfit = |change: &dyn Fn(&mut DeckSolved)| {
            let mut solved = solved.clone();
            change(&mut solved);
            solved.misfit(2)
        };
        assert_eq!(
            misfit(&|s| s.files.truncate(1)).as_deref(),
            Some("1 files, and 2 were asked for")
        );
        assert_eq!(
            misfit(&|s| s.ended = ProgramEnd::Signalled(9)).as_deref(),
            Some("a file of a program that didn't end by itself")
        );
        // Stopped for its memory: only past a bound that was watched, and with no file.
        let stopped = |held, memory| {
            misfit(&|s| {
                s.files = vec![None, None];
                s.ended = ProgramEnd::PastMemory { held };
                s.memory = memory;
            })
        };
        assert_eq!(stopped(101, watched), None);
        assert_eq!(
            stopped(100, watched).as_deref(),
            Some("a program stopped at 100 bytes, and it may hold 100")
        );
        assert_eq!(
            stopped(101, MemoryWatch::NotMeasured).as_deref(),
            Some("a program stopped for memory nobody measured")
        );
        // A stream cut short says so; one that counts fewer than it carries is wrong, however
        // the program ended.
        assert_eq!(
            misfit(&|s| {
                s.files = vec![None, None];
                s.ended = ProgramEnd::PastMemory { held: 101 };
                s.complained = Printed {
                    kept: Blob::inline(vec![7]),
                    bytes: 0,
                };
            })
            .as_deref(),
            Some("more complained than it counts")
        );
        assert_eq!(misfit(&|s| s.printed.bytes = 13), None);
        assert_eq!(
            misfit(&|s| s.printed.bytes = 11).as_deref(),
            Some("more printed than it counts")
        );
        assert!(printed("abc").is_whole());
        let mut cut = printed("abc");
        cut.bytes = 4;
        assert!(!cut.is_whole());
    }
}
