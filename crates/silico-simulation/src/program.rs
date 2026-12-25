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
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::fs::OFlags;
use rustix::io::{Errno, retry_on_intr};
use silico_protocol::{
    Blob, DECK_JOB, DeckSolved, Failure, MAX_FRAME_LEN, MAX_PRINTED, Printed, ProgramEnd, Refusal,
    SolveDeck,
};

use crate::memory::Watch;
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
const PIPE_HOLDS: u64 = 1_048_576;

/// How often a program that closed its streams is asked whether it has ended.
const ASK_EVERY: Duration = Duration::from_millis(10);

/// Why there's nothing to answer with.
pub(crate) enum Unsolved {
    /// Nobody waits for an answer.
    CoreGone,
    /// This process was asked to end, by this signal.
    Asked(i32),
    Failed(Failure),
}

impl From<Failure> for Unsolved {
    fn from(failure: Failure) -> Self {
        Unsolved::Failed(failure)
    }
}

/// Runs `deck` in its directory, a new one, and gives what became of it. The program is killed
/// when the core at the other end of `core` goes, or once `asked` holds the signal that asked
/// this process to end; however this returns, it's dead and reaped.
pub(crate) fn solve(
    deck: SolveDeck,
    core: &UnixStream,
    asked: &AtomicUsize,
) -> Result<DeckSolved, Unsolved> {
    let SolveDeck {
        deck,
        directory,
        program,
        files: names,
        memory_share,
    } = deck;
    let directory = Path::new(&directory);
    let input = format!("{DECK_JOB}.inp");
    write_new(&directory.join(&input), deck.as_bytes())
        .map_err(|e| failed(format!("writing {input}"), &e))?;
    // It can be hundreds of megabytes, and the solver reads its file.
    drop(deck);
    let mut memory = Watch::new(memory_share).map_err(|e| {
        failed(
            "reading the machine's memory from /proc/meminfo".to_owned(),
            &e,
        )
    })?;
    let started = Instant::now();
    let mut running = Running(start(Path::new(&program), directory)?);
    let mut printed = Stream::of(running.0.stdout.take().map(OwnedFd::from));
    let mut complained = Stream::of(running.0.stderr.take().map(OwnedFd::from));
    let ended = watch(
        &mut running.0,
        core,
        asked,
        &mut memory,
        [&mut printed, &mut complained],
    )?;
    let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let files = match ended {
        ProgramEnd::Exited(_) => files(directory, &names, MOST_FILES)?,
        ProgramEnd::Signalled(_) | ProgramEnd::PastMemory { .. } => vec![None; names.len()],
    };
    let disk = rustix::fs::statvfs(directory)
        .map_err(|e| failed("measuring the disk's free space".to_owned(), &e.into()))?;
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
/// running. `ccx` starts no other: what one that did left behind is in this worker's group, and
/// the core's to kill.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // Neither does anything to one that has been reaped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(program: &Path, directory: &Path) -> Result<Child, Failure> {
    Command::new(program)
        .args(["-i", DECK_JOB])
        .current_dir(directory)
        .env_clear()
        .envs(ENVIRONMENT)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| match e.raw_os_error() {
            Some(errno) => Failure::new(Refusal::SolverNotStarted {
                program: program.display().to_string(),
                errno,
            }),
            None => internal(format!("starting {}: {e}", program.display())),
        })
}

/// Waits for the program to end, reading what it prints, sampling what it holds, and watching
/// for the core to go or this process to be asked to end. Where it fails the program may still
/// run: [`Running`] kills it.
fn watch(
    child: &mut Child,
    core: &UnixStream,
    asked: &AtomicUsize,
    memory: &mut Watch,
    mut streams: [&mut Stream; 2],
) -> Result<ProgramEnd, Unsolved> {
    loop {
        let waiting = |e: io::Error| failed("waiting for the solver".to_owned(), &e);
        let ended = child.try_wait().map_err(waiting)?;
        if let Some(status) = ended {
            for stream in &mut streams {
                stream.drain();
            }
            return end_of(status).map_err(Unsolved::from);
        }
        // Seen within a sample's time, since a signal needn't wake the wait below.
        let signal = asked.load(Ordering::SeqCst);
        if signal != 0 {
            return Err(Unsolved::Asked(i32::try_from(signal).unwrap_or(i32::MAX)));
        }
        // It hasn't been reaped, so its number is still its own.
        let sampled = memory.sample(child.id(), Instant::now());
        let past = sampled
            .map_err(|e| failed("reading what the solver holds from /proc".to_owned(), &e))?;
        if let Some(held) = past {
            // It alone: this worker is in its group, and has the figure to report. The core
            // kills the group next.
            let _ = child.kill();
            let _ = child.wait();
            return Ok(ProgramEnd::PastMemory { held });
        }
        let mut wait = memory.wait(Instant::now());
        if streams.iter().all(|stream| stream.pipe.is_none()) {
            // Nothing else says it has ended.
            wait = wait.min(ASK_EVERY);
        }
        let [core_spoke, first, second] = ready(core, &streams, wait).map_err(waiting)?;
        // The core sends nothing while it waits for this answer, so what's there to read is the
        // end of its socket.
        if core_spoke {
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
        let Some(pipe) = &self.pipe else {
            return;
        };
        let mut buffer = [0u8; 65_536];
        match retry_on_intr(|| rustix::io::read(pipe, &mut buffer)) {
            Ok(0) => self.pipe = None,
            Ok(read) => {
                self.bytes += read as u64;
                let room = MAX_PRINTED - self.kept.len();
                self.kept.extend_from_slice(&buffer[..read.min(room)]);
            }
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

/// Each of `names` in `directory`, whole, or none where it isn't there: `most` bytes together.
/// Their sizes are added up first, so results no reply can carry are refused before they're
/// read.
fn files(directory: &Path, names: &[String], most: u64) -> Result<Vec<Option<Blob>>, Failure> {
    let read = |name: &String, e: io::Error| failed(format!("reading {name}"), &e);
    let mut found = Vec::with_capacity(names.len());
    let mut bytes = 0u64;
    for name in names {
        let file = open_file(&directory.join(name)).map_err(|e| read(name, e))?;
        if let Some((_, len)) = &file {
            bytes = bytes.saturating_add(*len);
        }
        found.push(file);
    }
    if bytes > most {
        return Err(Failure::new(Refusal::ReplyTooLarge { bytes, limit: most }));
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
    let flags = OFlags::NONBLOCK.union(OFlags::NOFOLLOW);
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

/// What the system refused while this worker was `what`, by its number, for the core to sort: a
/// full disk or a machine short of files is no fault of Silico's. Memory this process couldn't
/// have for a file comes with no number.
fn failed(what: String, e: &io::Error) -> Failure {
    match (e.raw_os_error(), e.kind()) {
        (Some(errno), _) => Failure::new(Refusal::SystemFailed { what, errno }),
        (None, io::ErrorKind::OutOfMemory) => Failure::new(Refusal::OutOfMemory),
        (None, _) => internal(format!("{what}: {e}")),
    }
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
        // Three bytes, all that may come.
        let found = files(dir.path(), &names.map(str::to_owned), 3).unwrap();
        let some = |bytes: &[u8]| Some(Blob::inline(bytes.to_vec()));
        assert_eq!(
            found,
            [some(&[0, 0xff, b'\n']), None, some(&[]), None, None, None]
        );
        // One that can't be looked for isn't one that isn't there.
        let long = "j".repeat(300);
        let failure = files(dir.path(), std::slice::from_ref(&long), 3).unwrap_err();
        assert_eq!(
            failure.refusal,
            Refusal::SystemFailed {
                what: format!("reading {long}"),
                errno: Errno::NAMETOOLONG.raw_os_error()
            }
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
        let failure = files(dir.path(), &["a", "b"].map(str::to_owned), MOST_FILES).unwrap_err();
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
    fn what_the_system_refused_goes_to_the_core_by_its_number() {
        let what = || "writing job.inp".to_owned();
        assert_eq!(
            failed(what(), &Errno::NOSPC.into()).refusal,
            Refusal::SystemFailed {
                what: what(),
                errno: Errno::NOSPC.raw_os_error()
            }
        );
        let unroomed = io::ErrorKind::OutOfMemory.into();
        assert_eq!(failed(what(), &unroomed).refusal, Refusal::OutOfMemory);
        let short = io::Error::new(io::ErrorKind::WriteZero, "cut short");
        assert_eq!(
            failed(what(), &short).refusal,
            Refusal::Internal {
                what: "writing job.inp: cut short".to_owned()
            }
        );
    }

    #[test]
    fn what_a_program_said_before_it_was_seen_to_end_is_kept() {
        use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
        let mut child = Command::new("sh")
            .args(["-c", "echo out; echo err >&2; exit 4"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Ended before anything is read, and left to be reaped.
        let ended = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
        waitid(WaitId::Pid(Pid::from_child(&child)), ended).unwrap();
        let mut printed = Stream::of(child.stdout.take().map(OwnedFd::from));
        let mut complained = Stream::of(child.stderr.take().map(OwnedFd::from));
        let (core, _other) = UnixStream::pair().unwrap();
        let ended = watch(
            &mut child,
            &core,
            &AtomicUsize::new(0),
            &mut Watch::new(1.0).unwrap(),
            [&mut printed, &mut complained],
        );
        assert!(matches!(ended, Ok(ProgramEnd::Exited(4))));
        assert_eq!(printed.printed().kept.as_bytes(), b"out\n");
        assert_eq!(complained.printed().kept.as_bytes(), b"err\n");
    }

    #[test]
    fn a_stream_that_never_runs_dry_is_drained_only_so_far() {
        let zeros = File::open("/dev/zero").unwrap();
        let mut stream = Stream::of(Some(zeros.into()));
        stream.drain();
        let most = PIPE_HOLDS + 64 * 1024;
        assert!(
            (PIPE_HOLDS..most).contains(&stream.bytes),
            "{}",
            stream.bytes
        );
    }

    #[test]
    fn a_stream_that_cannot_be_read_is_closed() {
        // A directory opens and can't be read, as no pipe has been seen to do.
        let directory = File::open(scratch().path()).unwrap();
        let mut stream = Stream::of(Some(directory.into()));
        stream.read();
        assert!(stream.pipe.is_none());
        assert_eq!(stream.bytes, 0);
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
