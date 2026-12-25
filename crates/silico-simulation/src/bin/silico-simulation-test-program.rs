//! What stands in for CalculiX's solver in tests. It's started as the solver is, `-i job` in a
//! directory that holds `job.inp`, and does what the deck says, a line at a time:
//!
//! | Line | |
//! |---|---|
//! | `say TEXT`, `complain TEXT` | prints a line, on its error stream for the second |
//! | `environment` | prints its arguments, its directory and who may use it, each variable it has, and how many descriptors it has but its streams |
//! | `traps` | takes the root of -1, divides by 0, and overflows |
//! | `write NAME TEXT` | writes a file, with no newline after it |
//! | `hole NAME BYTES` | makes a file this long that takes no room |
//! | `pid PATH` | writes its process ID to a file anywhere, whole at once |
//! | `hold MIB` | takes memory and keeps it |
//! | `grow MIB` | takes memory until it holds this much, then waits |
//! | `print MIB`, `rail MIB` | prints this much, on its error stream for the second |
//! | `babble` | prints without end, and goes on when nobody reads it |
//! | `close` | closes both its streams |
//! | `pause MILLISECONDS` | waits this long |
//! | `sleep` | waits longer than any test |
//! | `signal N` | ends itself by a signal |
//! | `exit N` | ends with a code |

use std::fmt::Write as _;
use std::hint::black_box;
use std::io::Write as _;
use std::os::fd::AsFd as _;
use std::process::ExitCode;
use std::time::Duration;

use rustix::process::{Signal, getpid, kill_process};

const MIB: usize = 1024 * 1024;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(problem) => {
            let _ = writeln!(std::io::stderr(), "the test program: {problem}");
            ExitCode::from(99)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let text = |e: std::io::Error| e.to_string();
    let mut held = Vec::new();
    for line in std::fs::read_to_string("job.inp").map_err(text)?.lines() {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let number = || rest.parse::<usize>().map_err(|e| format!("{line}: {e}"));
        match verb {
            "say" => say(rest)?,
            "complain" => writeln!(std::io::stderr(), "{rest}").map_err(text)?,
            "environment" => say(&environment()?)?,
            "traps" => say(&traps())?,
            "write" => {
                let (name, contents) = rest.split_once(' ').unwrap_or((rest, ""));
                std::fs::write(name, contents).map_err(text)?;
            }
            "hole" => {
                let (name, bytes) = rest.split_once(' ').ok_or("a hole has a length")?;
                let bytes = bytes.parse().map_err(|e| format!("{line}: {e}"))?;
                let file = std::fs::File::create(name).map_err(text)?;
                file.set_len(bytes).map_err(text)?;
            }
            "pid" => {
                let partial = format!("{rest}.partial");
                std::fs::write(&partial, std::process::id().to_string()).map_err(text)?;
                std::fs::rename(&partial, rest).map_err(text)?;
            }
            "hold" => held.push(memory(number()?)),
            "grow" => {
                for _ in 0..number()? {
                    held.push(memory(1));
                }
                wait();
            }
            "print" => {
                for _ in 0..number()? {
                    let _ = std::io::stdout().write_all(&[b'x'; MIB]);
                }
            }
            "rail" => {
                for _ in 0..number()? {
                    let _ = std::io::stderr().write_all(&[b'x'; MIB]);
                }
            }
            "babble" => loop {
                let _ = std::io::stdout().write_all(b"babble\n");
            },
            "close" => {
                // Over them, a descriptor that isn't the pipes'.
                let null = std::fs::File::open("/dev/null").map_err(text)?;
                rustix::stdio::dup2_stdout(null.as_fd()).map_err(|e| e.to_string())?;
                rustix::stdio::dup2_stderr(null.as_fd()).map_err(|e| e.to_string())?;
            }
            "pause" => std::thread::sleep(Duration::from_millis(number()? as u64)),
            "sleep" => wait(),
            "signal" => {
                let signal = Signal::from_named_raw(number()? as i32).ok_or("no such signal")?;
                // Rust's runtime takes the first SIGSEGV or SIGBUS, and puts back what the
                // system does with the next.
                loop {
                    kill_process(getpid(), signal).map_err(|e| e.to_string())?;
                }
            }
            "exit" => {
                let code = u8::try_from(number()?).map_err(|e| e.to_string())?;
                return Ok(ExitCode::from(code));
            }
            _ => return Err(format!("{line:?} is no instruction")),
        }
    }
    drop(black_box(held));
    Ok(ExitCode::SUCCESS)
}

fn say(text: &str) -> Result<(), String> {
    let mut out = std::io::stdout();
    writeln!(out, "{text}")
        .and_then(|()| out.flush())
        .map_err(|e| e.to_string())
}

/// Longer than any test waits, so none passes because this ended by itself.
fn wait() {
    std::thread::sleep(Duration::from_secs(1200));
}

/// `mib` MiB the system has to give: every page written.
fn memory(mib: usize) -> Vec<u8> {
    black_box(vec![1; mib * MIB])
}

fn environment() -> Result<String, String> {
    let mut text = String::new();
    for argument in std::env::args().skip(1) {
        let _ = writeln!(text, "argument {argument}");
    }
    let directory = std::env::current_dir().map_err(|e| e.to_string())?;
    let mode = {
        use std::os::unix::fs::PermissionsExt as _;
        let found = std::fs::metadata(&directory).map_err(|e| e.to_string())?;
        found.permissions().mode() & 0o777
    };
    let _ = writeln!(text, "directory {}", directory.display());
    let _ = writeln!(text, "mode {mode:o}");
    let variables: std::collections::BTreeMap<_, _> = std::env::vars_os().collect();
    for (name, value) in variables {
        let _ = writeln!(
            text,
            "variable {}={}",
            name.to_string_lossy(),
            value.to_string_lossy()
        );
    }
    // The descriptors it was started with but its three streams: those still open once the
    // listing has been read and closed.
    let listing = if cfg!(target_os = "linux") {
        "/proc/self/fd"
    } else {
        "/dev/fd"
    };
    let listed: Vec<_> = std::fs::read_dir(listing)
        .map_err(|e| e.to_string())?
        .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .collect();
    let left = listed
        .into_iter()
        .filter(|fd| *fd > 2 && std::fs::metadata(format!("{listing}/{fd}")).is_ok())
        .count();
    let _ = write!(text, "other descriptors {left}");
    Ok(text)
}

/// What a floating-point trap would kill this program for.
fn traps() -> String {
    let invalid = black_box(-1.0f64).sqrt();
    let by_zero = 1.0 / black_box(0.0f64);
    let overflow = black_box(f64::MAX) * 2.0;
    format!("{:?}", [invalid, by_zero, overflow])
}
