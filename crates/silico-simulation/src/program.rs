//! The solver's run: the deck written, the program started and watched, and what it left read
//! back (docs/design/simulation.md, section 4.2).

use std::fs::{File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::os::unix::fs::OpenOptionsExt as _;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt as _;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use silico_protocol::{
    Blob, DECK_JOB, DeckSolved, Failure, MAX_FRAME_LEN, MAX_PRINTED, Printed, ProgramEnd, Refusal,
    SolveDeck,
};

use crate::memory::{SAMPLE_EVERY, Watch};
use crate::worker::internal;

/// All the solver's environment holds: each of its numbers of threads, 1. More than one gives
/// other bits from run to run.
const ENVIRONMENT: [(&str, &str); 5] = [
    ("OMP_NUM_THREADS", "1"),
    ("CCX_NPROC_EQUATION_SOLVER", "1"),
    ("CCX_NPROC_STIFFNESS", "1"),
    ("CCX_NPROC_RESULTS", "1"),
    ("OPENBLAS_NUM_THREADS", "1"),
];

/// The most the files may take of a reply: a frame, less what the streams may.
const MOST_FILES: u64 = MAX_FRAME_LEN as u64 - 2 * MAX_PRINTED as u64 - 1024 * 1024;

/// The most a pipe holds: Linux lets a process raise one to 1 MiB, and macOS's are 64 KiB.
const PIPE_HOLDS: u64 = 1024 * 1024;

/// How often a program that closed its streams is asked whether it has ended.
const ASK_EVERY: Duration = Duration::from_millis(10);

/// Why there's nothing to answer with.
pub(crate) enum Unsolved {
    /// Nobody waits for an answer. The program is dead and reaped.
    CoreGone,
    Failed(Failure),
}

impl From<Failure> for Unsolved {
    fn from(failure: Failure) -> Self {
        Unsolved::Failed(failure)
    }
}

/// Runs `deck` in `directory`, a new one, and gives what became of it. When the core at the
/// other end of `core` goes, the program is killed.
pub(crate) fn solve(
    deck: &SolveDeck,
    directory: &Path,
    core: &UnixStream,
) -> Result<DeckSolved, Unsolved> {
    let input = format!("{DECK_JOB}.inp");
    write_new(&directory.join(&input), deck.deck.as_bytes())
        .map_err(|e| shortage(&e).unwrap_or_else(|| internal(format!("writing {input}: {e}"))))?;
    let mut memory = Watch::new(deck.memory_share).map_err(internal)?;
    let started = Instant::now();
    let mut running = Running(start(deck, directory)?);
    let mut printed = Stream::of(running.0.stdout.take().map(OwnedFd::from));
    let mut complained = Stream::of(running.0.stderr.take().map(OwnedFd::from));
    let ended = watch(
        &mut running.0,
        core,
        &mut memory,
        [&mut printed, &mut complained],
    )?;
    let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let files = match ended {
        ProgramEnd::Exited(_) => files(directory, &deck.files)?,
        ProgramEnd::Signalled(_) | ProgramEnd::PastMemory { .. } => vec![None; deck.files.len()],
    };
    let disk = rustix::fs::statvfs(directory)
        .map_err(|e| internal(format!("measuring the disk's free space: {e}")))?;
    Ok(DeckSolved {
        ended,
        printed: printed.printed(),
        complained: complained.printed(),
        files,
        millis,
        free: disk.f_bavail.saturating_mul(disk.f_frsize),
        memory: memory.report(),
    })
}

/// The program, killed and reaped when it's dropped, so nothing that goes wrong here leaves it
/// running.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // Neither does anything to one that has been reaped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(deck: &SolveDeck, directory: &Path) -> Result<Child, Failure> {
    Command::new(&deck.program)
        .args(["-i", DECK_JOB])
        .current_dir(directory)
        .env_clear()
        .envs(ENVIRONMENT)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            shortage(&e).unwrap_or_else(|| {
                Failure::new(Refusal::SolverNotStarted {
                    program: Path::new(&deck.program).display().to_string(),
                    cause: e.to_string(),
                })
            })
        })
}

/// Waits for the program to end, reading what it prints, sampling what it holds, and watching
/// for the core to go.
fn watch(
    child: &mut Child,
    core: &UnixStream,
    memory: &mut Watch,
    mut streams: [&mut Stream; 2],
) -> Result<ProgramEnd, Unsolved> {
    let mut sample_at = Instant::now();
    loop {
        let ended = child
            .try_wait()
            .map_err(|e| internal(format!("waiting for the solver: {e}")))?;
        if let Some(status) = ended {
            for stream in &mut streams {
                stream.drain();
            }
            return end_of(status).map_err(Unsolved::from);
        }
        if Instant::now() >= sample_at {
            // It hasn't been reaped, so its number is still its own.
            if let Some(held) = memory.sample(child.id()).map_err(internal)? {
                // It alone: this worker is in its group, and has the figure to report. The core
                // kills the group next.
                let _ = child.kill();
                let _ = child.wait();
                return Ok(ProgramEnd::PastMemory { held });
            }
            sample_at = Instant::now() + SAMPLE_EVERY;
        }
        let mut wait = sample_at.saturating_duration_since(Instant::now());
        if streams.iter().all(|stream| stream.pipe.is_none()) {
            // Nothing else says it has ended.
            wait = wait.min(ASK_EVERY);
        }
        let [core_spoke, first, second] = ready(core, &streams, wait)
            .map_err(|e| internal(format!("waiting for the solver: {e}")))?;
        // The core sends nothing while it waits for this answer, so what's there to read is the
        // end of its socket.
        if core_spoke {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Unsolved::CoreGone);
        }
        for (stream, ready) in streams.iter_mut().zip([first, second]) {
            if ready {
                stream.read();
            }
        }
    }
}

/// Waits up to `wait` for any of the core's socket and the two streams to have something to
/// read or to have closed, and says which have.
fn ready(core: &UnixStream, streams: &[&mut Stream; 2], wait: Duration) -> io::Result<[bool; 3]> {
    let mut polled = vec![(0, PollFd::new(core, PollFlags::IN))];
    for (at, stream) in (1..).zip(streams) {
        if let Some(pipe) = &stream.pipe {
            polled.push((at, PollFd::new(pipe, PollFlags::IN)));
        }
    }
    let (places, mut fds): (Vec<usize>, Vec<PollFd<'_>>) = polled.into_iter().unzip();
    let timeout = Timespec {
        tv_sec: i64::try_from(wait.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: i64::from(wait.subsec_nanos()),
    };
    match poll(&mut fds, Some(&timeout)) {
        Ok(_) => {}
        Err(Errno::INTR) => return Ok([false; 3]),
        Err(e) => return Err(e.into()),
    }
    let mut ready = [false; 3];
    for (place, fd) in places.into_iter().zip(&fds) {
        ready[place] = !fd.revents().is_empty();
    }
    Ok(ready)
}

fn end_of(status: ExitStatus) -> Result<ProgramEnd, Failure> {
    match (status.code(), status.signal()) {
        (Some(code), _) => Ok(ProgramEnd::Exited(code)),
        (None, Some(signal)) => Ok(ProgramEnd::Signalled(signal)),
        (None, None) => Err(internal(format!(
            "the solver ended as nothing does: {status}"
        ))),
    }
}

/// One of the program's streams, and what's been read of it.
struct Stream {
    /// None once it has closed.
    pipe: Option<File>,
    kept: Vec<u8>,
    bytes: u64,
}

impl Stream {
    fn of(pipe: Option<OwnedFd>) -> Self {
        Self {
            pipe: pipe.map(File::from),
            kept: Vec::new(),
            bytes: 0,
        }
    }

    /// Reads what's there, once: it blocks unless something is.
    fn read(&mut self) {
        let Some(pipe) = &mut self.pipe else {
            return;
        };
        let mut buffer = [0; 64 * 1024];
        match pipe.read(&mut buffer) {
            Ok(0) => self.pipe = None,
            Ok(read) => {
                self.bytes += read as u64;
                let room = MAX_PRINTED - self.kept.len();
                self.kept.extend_from_slice(&buffer[..read.min(room)]);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            // Not seen of a pipe. It's closed, so the loop can't spin on it.
            Err(e) => {
                tracing::warn!("the solver's stream couldn't be read: {e}");
                self.pipe = None;
            }
        }
    }

    /// Reads what an ended program left in the pipe. No more than a pipe holds, so a process it
    /// started, still printing, can't keep this going.
    fn drain(&mut self) {
        let most = self.bytes + PIPE_HOLDS;
        while self.bytes < most
            && let Some(pipe) = &self.pipe
        {
            let mut fds = [PollFd::new(pipe, PollFlags::IN)];
            match poll(&mut fds, Some(&Timespec::default())) {
                Err(Errno::INTR) => {}
                Ok(1..) => self.read(),
                Ok(0) | Err(_) => return,
            }
        }
    }

    fn printed(self) -> Printed {
        Printed {
            kept: Blob::inline(self.kept),
            bytes: self.bytes,
        }
    }
}

fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)
}

/// Each of `names` in `directory`, whole, or none where it isn't there. Their sizes are added
/// up first, so results no reply can carry are refused before they're read.
fn files(directory: &Path, names: &[String]) -> Result<Vec<Option<Blob>>, Failure> {
    let read = |name: &String, e: io::Error| internal(format!("reading {name}: {e}"));
    let mut found = Vec::with_capacity(names.len());
    let mut bytes = 0u64;
    for name in names {
        let file = open_file(&directory.join(name)).map_err(|e| read(name, e))?;
        if let Some((_, len)) = &file {
            bytes = bytes.saturating_add(*len);
        }
        found.push(file);
    }
    if bytes > MOST_FILES {
        return Err(Failure::new(Refusal::ReplyTooLarge {
            bytes,
            limit: MOST_FILES,
        }));
    }
    names
        .iter()
        .zip(found)
        .map(|(name, file)| {
            let Some((file, len)) = file else {
                return Ok(None);
            };
            let mut whole = Vec::new();
            // No more than was counted, though nothing should be writing to it now.
            file.take(len)
                .read_to_end(&mut whole)
                .map_err(|e| read(name, e))?;
            Ok(Some(Blob::inline(whole)))
        })
        .collect()
}

/// The file at `path` and its length, or none where there's no regular file. Opened without
/// waiting, which a FIFO would otherwise make it do, and never through a link.
fn open_file(path: &Path) -> io::Result<Option<(File, u64)>> {
    let flags = rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOFOLLOW;
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(path);
    let file = match opened {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) if e.raw_os_error() == Some(Errno::LOOP.raw_os_error()) => return Ok(None),
        Err(e) => return Err(e),
    };
    let found = file.metadata()?;
    Ok(found.is_file().then_some((file, found.len())))
}

/// `e` as a refusal, if it says the machine is short of something: room on the disk, memory,
/// processes, or open files.
fn shortage(e: &io::Error) -> Option<Failure> {
    use io::ErrorKind::{QuotaExceeded, StorageFull};
    if matches!(e.kind(), StorageFull | QuotaExceeded) {
        return Some(Failure::new(Refusal::DiskFull {
            cause: e.to_string(),
        }));
    }
    let short = [Errno::NOMEM, Errno::AGAIN, Errno::MFILE, Errno::NFILE];
    let raw = e.raw_os_error()?;
    short
        .iter()
        .any(|errno| errno.raw_os_error() == raw)
        .then(|| Failure {
            refusal: Refusal::OutOfMemory,
            cause: Some(e.to_string()),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn a_file_comes_back_whole_or_not_at_all() {
        let dir = scratch();
        let at = |name: &str| dir.path().join(name);
        std::fs::write(at("job.frd"), [0, 0xff, b'\n']).unwrap();
        std::fs::write(at("empty"), []).unwrap();
        std::fs::create_dir(at("directory")).unwrap();
        std::os::unix::fs::symlink(at("job.frd"), at("link")).unwrap();
        let made = Command::new("mkfifo").arg(at("fifo")).status().unwrap();
        assert!(made.success());
        let names = ["job.frd", "missing", "empty", "directory", "link", "fifo"];
        let found = files(dir.path(), &names.map(str::to_owned)).unwrap();
        let some = |bytes: &[u8]| Some(Blob::inline(bytes.to_vec()));
        assert_eq!(
            found,
            [some(&[0, 0xff, b'\n']), None, some(&[]), None, None, None]
        );
    }

    #[test]
    fn files_no_reply_could_carry_are_refused_unread() {
        let dir = scratch();
        // Holes, so it takes no room: one byte more than two files may have together.
        for (name, len) in [("a", MOST_FILES), ("b", 1)] {
            let file = File::create(dir.path().join(name)).unwrap();
            file.set_len(len).unwrap();
        }
        let failure = files(dir.path(), &["a", "b"].map(str::to_owned)).unwrap_err();
        assert_eq!(
            failure.refusal,
            Refusal::ReplyTooLarge {
                bytes: MOST_FILES + 1,
                limit: MOST_FILES
            }
        );
        // The most files and the most print fit a frame, with room for the rest of the reply.
        assert_eq!(
            MOST_FILES + 2 * MAX_PRINTED as u64 + 1024 * 1024,
            u64::from(MAX_FRAME_LEN)
        );
    }

    #[test]
    fn a_shortage_is_told_from_a_fault() {
        let refused = |errno: Errno| shortage(&errno.into()).map(|failure| failure.refusal);
        for full in [Errno::NOSPC, Errno::DQUOT] {
            assert!(
                matches!(refused(full), Some(Refusal::DiskFull { .. })),
                "{full:?}"
            );
        }
        for short in [Errno::NOMEM, Errno::AGAIN, Errno::MFILE, Errno::NFILE] {
            assert_eq!(refused(short), Some(Refusal::OutOfMemory), "{short:?}");
        }
        for other in [Errno::NOENT, Errno::ACCESS, Errno::NOEXEC, Errno::IO] {
            assert_eq!(refused(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_stream_past_the_most_is_counted_and_cut() {
        let (reader, mut writer) = io::pipe().unwrap();
        let mut stream = Stream::of(Some(reader.into()));
        stream.kept = vec![b'x'; MAX_PRINTED - 2];
        stream.bytes = stream.kept.len() as u64;
        writer.write_all(b"abc").unwrap();
        stream.read();
        writer.write_all(b"d").unwrap();
        // What's there is drained without waiting for the end, which hasn't come.
        stream.drain();
        assert!(stream.pipe.is_some());
        drop(writer);
        stream.drain();
        assert!(stream.pipe.is_none());
        let printed = stream.printed();
        assert_eq!(printed.kept.as_bytes().len(), MAX_PRINTED);
        assert!(printed.kept.as_bytes().ends_with(b"xab"));
        assert_eq!(printed.bytes, MAX_PRINTED as u64 + 2);
        assert!(!printed.is_whole());
    }
}
