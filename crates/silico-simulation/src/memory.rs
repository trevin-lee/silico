//! What the solver holds, sampled while it runs against its share of the machine's memory
//! (docs/design/simulation.md, sections 4.2 and 7.6).

use std::io;
use std::time::{Duration, Instant};

use rustix::io::Errno;
use silico_protocol::MemoryWatch;

/// How long between two samples.
const SAMPLE_EVERY: Duration = Duration::from_millis(250);

/// The bound one program is held to, and the most a sample has found.
pub(crate) struct Watch {
    /// In bytes; none where this platform's memory can't be read.
    bound: Option<u64>,
    most: Option<u64>,
    /// When the next sample is due; none before the first, which is at once.
    due: Option<Instant>,
}

impl Watch {
    /// Holds a program to `share` of this machine's memory.
    pub fn new(share: f64) -> io::Result<Self> {
        Ok(Self {
            bound: machine()?.map(|machine| share_of(machine, share)),
            most: None,
            due: None,
        })
    }

    /// How long after `now` the next sample is due.
    pub fn wait(&self, now: Instant) -> Duration {
        self.due
            .map_or(Duration::ZERO, |due| due.saturating_duration_since(now))
    }

    /// Samples what process `pid` holds, if that's due at `now`, and gives it if it's more than
    /// the bound.
    pub fn sample(&mut self, pid: u32, now: Instant) -> io::Result<Option<u64>> {
        if !self.wait(now).is_zero() {
            return Ok(None);
        }
        self.due = now.checked_add(SAMPLE_EVERY);
        let Some(bound) = self.bound else {
            return Ok(None);
        };
        Ok(held(pid)?.filter(|&held| self.past(held, bound)))
    }

    /// Notes that `held` bytes were held, and says whether that's more than `bound`.
    fn past(&mut self, held: u64, bound: u64) -> bool {
        self.most = self.most.max(Some(held));
        held > bound
    }

    /// What the reply says of it.
    pub fn report(&self) -> MemoryWatch {
        match self.bound {
            Some(bound) => MemoryWatch::Watched {
                bound,
                most: self.most,
            },
            None => MemoryWatch::NotMeasured,
        }
    }
}

/// `share` of `machine` bytes, in whole bytes.
fn share_of(machine: u64, share: f64) -> u64 {
    (machine as f64 * share) as u64
}

/// This machine's memory, in bytes, or none on a platform where neither it nor what a process
/// holds is read.
fn machine() -> io::Result<Option<u64>> {
    // SEAM: on macOS, a process's memory (its physical footprint, compressed and swapped pages
    // among it) and the machine's. Neither is in the standard library. How they're read (a
    // system call of Silico's own, a new dependency, or macOS's `footprint` program) is the
    // maintainer's to choose (docs/roadmap/simulation.md, *For the maintainer*, 3). Until then
    // nothing is measured there, and the reply says so.
    if cfg!(not(target_os = "linux")) {
        return Ok(None);
    }
    let info = std::fs::read_to_string("/proc/meminfo")?;
    match kilobytes(&info, "MemTotal")? {
        Some(bytes) => Ok(Some(bytes)),
        None => Err(unread("/proc/meminfo has no MemTotal".to_owned())),
    }
}

/// What process `pid` holds, in bytes, or none if it has ended. Linux's alone: elsewhere
/// there's no bound to hold it to ([`machine`]).
fn held(pid: u32) -> io::Result<Option<u64>> {
    match std::fs::read(format!("/proc/{pid}/status")) {
        // Its first line is the program's name cut to 15 bytes, perhaps through a character.
        Ok(status) => held_in(&String::from_utf8_lossy(&status)),
        Err(e) => unread_status(e),
    }
}

/// What a process whose status couldn't be read holds: nothing if it's because it has gone,
/// before its file was opened or while it was read.
fn unread_status(e: io::Error) -> io::Result<Option<u64>> {
    match Errno::from_io_error(&e) {
        Some(Errno::NOENT | Errno::SRCH) => Ok(None),
        _ => Err(e),
    }
}

/// What a process's `/proc/PID/status` says it holds: its resident pages and its swapped ones
/// together, since the resident ones alone stop growing once it swaps. None of a process that
/// has ended and waits to be reaped, whose status has no memory in it. A kernel built without
/// swap has no line for it, and nothing is swapped there.
fn held_in(status: &str) -> io::Result<Option<u64>> {
    let Some(resident) = kilobytes(status, "VmRSS")? else {
        return Ok(None);
    };
    let swapped = kilobytes(status, "VmSwap")?.unwrap_or(0);
    Ok(Some(resident.saturating_add(swapped)))
}

/// The bytes on the line `name:  1234 kB` of one of `/proc`'s files, or none if it has no such
/// line. One that isn't a number of kilobytes is refused, never read as 0.
fn kilobytes(text: &str, name: &str) -> io::Result<Option<u64>> {
    let mut lines = text.lines();
    let Some(value) = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(':')) else {
        return Ok(None);
    };
    value
        .strip_suffix("kB")
        .and_then(|count| count.trim().parse::<u64>().ok())
        .and_then(|count| count.checked_mul(1024))
        .map(Some)
        .ok_or_else(|| {
            let value = value.trim();
            unread(format!("{name} isn't a number of kilobytes: {value:?}"))
        })
}

/// Words of `/proc`'s that say nothing here: no number of the system's, so a bug.
fn unread(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program's status on Linux 6.8, cut to what's near its memory.
    const RUNNING: &str = "Name:\tccx\nState:\tR (running)\nVmPeak:\t  400000 kB\n\
        VmRSS:\t  300000 kB\nRssAnon:\t  290000 kB\nVmSwap:\t   50000 kB\nThreads:\t1\n";

    #[test]
    fn a_process_holds_its_resident_and_its_swapped_memory() {
        // 350,000 KiB by hand.
        assert_eq!(held_in(RUNNING).unwrap(), Some(358_400_000));
        // No swap in the kernel.
        let unswapped = RUNNING.replace("VmSwap:\t   50000 kB\n", "");
        assert_eq!(held_in(&unswapped).unwrap(), Some(307_200_000));
        // Ended, and not yet reaped.
        let zombie = "Name:\tccx\nState:\tZ (zombie)\nThreads:\t1\n";
        assert_eq!(held_in(zombie).unwrap(), None);
    }

    #[test]
    fn a_figure_that_cannot_be_read_is_never_a_0() {
        for (line, value) in [
            ("VmRSS:\t kB", "kB"),
            ("VmRSS:\t-1 kB", "-1 kB"),
            ("VmRSS:\t12 MB", "12 MB"),
            ("VmRSS:\t12", "12"),
            // More than 64 bits of bytes.
            ("VmRSS:\t18014398509481984 kB", "18014398509481984 kB"),
        ] {
            assert_eq!(
                held_in(line).unwrap_err().to_string(),
                format!("VmRSS isn't a number of kilobytes: {value:?}")
            );
        }
        assert_eq!(
            held_in("VmRSS:\t1 kB\nVmSwap:\tnone\n")
                .unwrap_err()
                .to_string(),
            "VmSwap isn't a number of kilobytes: \"none\""
        );
        // A name another line's begins with isn't taken for it.
        assert_eq!(kilobytes("VmRSSx:\t1 kB\n", "VmRSS").unwrap(), None);
    }

    #[test]
    fn a_program_is_past_its_bound_only_above_it() {
        assert_eq!(share_of(16_000_000_000, 0.5), 8_000_000_000);
        assert_eq!(share_of(16_000_000_001, 1.0), 16_000_000_001);
        assert_eq!(share_of(3, 0.5), 1);
        let mut watch = Watch {
            bound: Some(8),
            most: None,
            due: None,
        };
        // The most so far is kept, past the bound or not.
        for (held, past, most) in [(7, false, 7), (9, true, 9), (8, false, 9)] {
            assert_eq!(watch.past(held, 8), past, "{held}");
            assert_eq!(
                watch.report(),
                MemoryWatch::Watched {
                    bound: 8,
                    most: Some(most)
                }
            );
        }
        let unmeasured = Watch {
            bound: None,
            most: None,
            due: None,
        };
        assert_eq!(unmeasured.report(), MemoryWatch::NotMeasured);
    }

    #[test]
    fn a_sample_is_due_at_once_and_then_every_quarter_of_a_second() {
        let mut watch = Watch::new(1.0).unwrap();
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let wait = |watch: &Watch, millis| watch.wait(at(millis)).as_millis();
        assert_eq!(wait(&watch, 0), 0);
        watch.sample(std::process::id(), at(0)).unwrap();
        assert_eq!(wait(&watch, 0), 250);
        // One asked for sooner isn't taken, and moves nothing.
        watch.sample(std::process::id(), at(249)).unwrap();
        assert_eq!((wait(&watch, 249), wait(&watch, 251)), (1, 0));
        // From when it was taken, not from when it was due.
        watch.sample(std::process::id(), at(300)).unwrap();
        assert_eq!(wait(&watch, 300), 250);
    }

    #[test]
    fn only_a_process_that_has_gone_holds_nothing() {
        for gone in [Errno::NOENT, Errno::SRCH] {
            assert_eq!(unread_status(gone.into()).unwrap(), None);
        }
        let unread = unread_status(Errno::NFILE.into()).unwrap_err();
        assert_eq!(
            unread.raw_os_error(),
            Some(Errno::NFILE.raw_os_error()),
            "{unread}"
        );
        assert!(unread_status(super::unread("no number".to_owned())).is_err());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn this_test_is_held_to_its_share_and_measured() {
        let pid = std::process::id();
        let mut all = Watch::new(1.0).unwrap();
        assert_eq!(all.sample(pid, Instant::now()).unwrap(), None);
        let MemoryWatch::Watched {
            bound,
            most: Some(most),
        } = all.report()
        else {
            panic!("{:?}", all.report());
        };
        // A Rust program holds more than 100 kB, and less than the machine has.
        assert!(100_000 < most && most < bound, "{most} of {bound}");
        // One byte under what it held is past it, and a sample keeps the most.
        let mut under = Watch {
            bound: Some(1),
            most: Some(u64::MAX - 1),
            due: None,
        };
        assert!(under.sample(pid, Instant::now()).unwrap().unwrap() > 100_000);
        assert_eq!(under.most, Some(u64::MAX - 1));
        // One that has ended holds nothing, which isn't a 0.
        let mut child = std::process::Command::new("true").spawn().unwrap();
        while std::fs::read_to_string(format!("/proc/{}/status", child.id()))
            .unwrap()
            .lines()
            .all(|line| !line.starts_with("State:\tZ"))
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(held(child.id()).unwrap(), None);
        child.wait().unwrap();
        assert_eq!(held(u32::MAX).unwrap(), None);
    }

    #[test]
    #[cfg(not(target_os = "linux"))]
    fn nothing_is_measured_here_and_the_report_says_so() {
        let mut watch = Watch::new(0.5).unwrap();
        let sampled = watch.sample(std::process::id(), Instant::now());
        assert_eq!(sampled.unwrap(), None);
        assert_eq!(watch.report(), MemoryWatch::NotMeasured);
    }
}
