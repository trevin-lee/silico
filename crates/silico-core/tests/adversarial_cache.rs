//! break-it: the M2.5 rebuild cache under hostile disks. Entries replaced by FIFOs,
//! directories, unreadable files, forged bytes with a sound seal, and entries planted under
//! another's seal; symlinks planted where the cache writes its partial files; a cache
//! directory removed mid-run, made read-only, or with a file where a subdirectory goes;
//! sessions racing on one cache; and keys whose parts run together. And the cache's
//! format, by hand: measures kept and taken back (refusals kept only as invalid input or an
//! invalid result, worded by this core; anything else a worker's reply couldn't give,
//! measured again), and entries of the format before. Expected values are written by hand:
//! which kernel calls a session makes, and the fake's description of each shape.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::cache;
use super::cache_format;
use super::example;
use super::model;
use super::model::WAIT;
use super::sweeps;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cache::{HOLE, Scratch, calls, example_with_pin, hole, session, subdirectory_files};
use cache_format::{
    Entry, KeptDescription, MAGIC, Measure, decode, encode, encode_with, entry_path, entry_path_in,
};
use example::EXAMPLE;
use model::{checked, made, published};
use serde::Serialize;
use sha2::{Digest, Sha256};
use silico_core::cache::Cache;
use silico_core::document::FeatureId;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{
    ElementKind, Generation, History, InputHistory, Kernel, KernelRequest, ShapeSummary,
};
use silico_core::pool::Pending;
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};
use silico_core::{Error, ErrorCode};
use silico_protocol::{Failure, Operation, Refusal};

fn built(model: &Model, id: &str) -> (String, Arc<silico_core::recompute::Built>) {
    match model.outcome(&FeatureId::new(id).unwrap()) {
        Some(FeatureOutcome::Built { key, built }) => (key.to_string(), Arc::clone(built)),
        other => panic!("{id}: {other:?}"),
    }
}

/// A measure refused, as a worker refuses it, with `refusal`.
fn refused(refusal: Refusal) -> Measure {
    Measure::Refused {
        op: "Summarize".to_owned(),
        failure: Failure::new(refusal),
    }
}

/// Rewrites the block's entry in `dir`, sealed as its own writer would, with `measure`.
fn forge_block(dir: &Path, model: &Model, measure: Measure) -> PathBuf {
    let (key, _) = built(model, "k7f2qx3m");
    let path = entry_path(dir, &key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    entry.measure = measure;
    std::fs::write(&path, encode(dir, &entry)).unwrap();
    path
}

/// How many measures a session asked of its kernel.
fn measures(engine: &Recompute<FakeKernel>) -> usize {
    engine
        .kernel()
        .calls()
        .iter()
        .filter(|call| call.op.name() == "Summarize")
        .count()
}

/// The first session's model, built into `dir`.
fn seed(dir: &Path) -> Arc<Model> {
    let model = published(&session(dir), checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    model
}

// ---------------------------------------------------------------------------------------
// Entries that aren't regular files.

// Once: `Cache::get` opens the entry with `std::fs::read`, which on a FIFO blocks in
// open(2) until a writer appears. The recompute thread reads every entry before any step
// runs, so the recompute never finishes, cancel and supersede can't reach it, and every later
// recompute of the document blocks on the same FIFO. A symlink to a FIFO does the same, and
// a symlink to /dev/zero reads until memory runs out (not run here: it would exhaust the
// machine's memory). Expected: a non-regular file is a miss with a warning.
#[test]
fn entry_replaced_by_a_fifo_is_a_miss_not_a_hang() {
    let dir = Scratch::new("fifo");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    assert!(
        path.is_file(),
        "the derived entry path is wrong: {}",
        path.display()
    );
    std::fs::remove_file(&path).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let second = session(&dir.0);
    let run = second.start(checked(EXAMPLE));
    let outcome = run.wait_timeout(WAIT);
    let hung = outcome.is_err();
    // Free a recompute blocked opening the FIFO, whatever happened, and close it, giving its
    // read end of file. Opened for reading and writing, a FIFO pairs with a reader or a
    // writer and never waits for one itself on Linux and macOS (POSIX leaves it undefined),
    // unlike an open for writing alone, which waits for a reader: one that never came, from
    // a recompute hung for another reason, would hang the test rather than fail it.
    drop(
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path),
    );
    if let Err(run) = outcome {
        let _ = run.wait_timeout(WAIT);
    }
    assert!(
        !hung,
        "a FIFO in place of an entry hung the recompute (still waiting after {WAIT:?})"
    );
}

#[test]
fn entry_that_is_a_directory_is_a_miss_and_every_recompute_still_builds() {
    let dir = Scratch::new("entry-dir");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("inside"), b"x").unwrap();
    for _ in 0..2 {
        let next = session(&dir.0);
        let model = published(&next, checked(EXAMPLE));
        assert_eq!(calls(&next), ["MakeBox"]);
        assert_eq!(hole(&model), HOLE);
    }
    // The directory is left as it was: never removed, never written into.
    assert!(path.join("inside").is_file());
    // And the partial files whose renames it refused were removed.
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.to_string_lossy().contains(".partial-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn an_entry_larger_than_any_entry_is_a_miss_without_reading_it() {
    // A sparse file of 64 GiB at the block's entry: read whole, it would exhaust memory.
    let dir = Scratch::new("huge");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    let sound = std::fs::read(&path).unwrap();
    std::fs::File::create(&path)
        .unwrap()
        .set_len(64 << 30)
        .unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    assert_eq!(calls(&next), ["MakeBox"]);
    assert_eq!(hole(&model), HOLE);
    assert_eq!(std::fs::read(&path).unwrap(), sound);
}

#[test]
fn unreadable_entry_is_a_miss_and_is_written_over() {
    let dir = Scratch::new("unreadable");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    let sound = std::fs::read(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&path).is_ok() {
        // Running as root: permissions don't bite.
        return;
    }
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    assert_eq!(calls(&next), ["MakeBox"]);
    assert_eq!(hole(&model), HOLE);
    // Renamed over: the entry is readable and sound again.
    assert_eq!(std::fs::read(&path).unwrap(), sound);
}

#[test]
fn entry_symlinked_to_another_keys_entry_is_a_miss() {
    let dir = Scratch::new("symlink-other");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let (hole_key, _) = built(&model, "m3tq8v0z");
    let path = entry_path(&dir.0, &box_key);
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(entry_path(&dir.0, &hole_key), &path).unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    assert_eq!(calls(&next), ["MakeBox"]);
    assert_eq!(hole(&model), HOLE);
    assert_eq!(
        FakeKernel::describe(&built(&model, "k7f2qx3m").1.shape).unwrap(),
        "box(40, 20, 10)"
    );
    // The hole's entry the link pointed to is still sound: the next session hits it.
    let third = session(&dir.0);
    published(&third, checked(EXAMPLE));
    assert!(calls(&third).is_empty(), "{:?}", calls(&third));
}

// ---------------------------------------------------------------------------------------
// Where the cache writes.

// Once: `write_entry` makes its partial file with `File::create` at a predictable name
// (`.partial-<pid>-<n>`, n counting from 0), which follows a symlink already there: the
// target, anywhere the user can write, is truncated and filled with the entry's bytes, and
// the rename then leaves the entry as a symlink to it. A project archive that unpacks
// `.silico-cache/<xx>/.partial-<pid>-<n>` links (for every pid) destroys the file they
// point at the first time the document is rebuilt. Expected: the partial file is created
// exclusively (O_CREAT | O_EXCL, which doesn't follow a link), so the victim is untouched.
#[test]
fn a_planted_partial_file_symlink_doesnt_clobber_a_file_outside_the_cache() {
    // Learn the entries' subdirectories from a probe cache with the same secret: keys depend
    // only on the secret, the kernel, the platform, and the steps.
    let dir = Scratch::new("partial-symlink");
    let probe = Scratch::new("partial-probe");
    published(
        &Recompute::with_cache(
            FakeKernel::new(2).unwrap(),
            Cache::with_secret(&probe.0, &dir.secret()),
        ),
        checked(EXAMPLE),
    );
    let subdirs: Vec<String> = std::fs::read_dir(&probe.0)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!subdirs.is_empty());
    let outside = Scratch::new("partial-victim");
    std::fs::create_dir_all(&outside.0).unwrap();
    let victim = outside.0.join("precious.txt");
    std::fs::write(&victim, b"the user's work").unwrap();
    let pid = std::process::id();
    for sub in &subdirs {
        let sub = dir.0.join(sub);
        std::fs::create_dir_all(&sub).unwrap();
        // The write counter is the process's: other tests in the same process may have
        // used some numbers, so cover plenty.
        for n in 0..2000 {
            std::os::unix::fs::symlink(&victim, sub.join(format!(".partial-{pid}-{n}"))).unwrap();
        }
    }
    let engine = session(&dir.0);
    let model = published(&engine, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    assert_eq!(
        std::fs::read(&victim).unwrap(),
        b"the user's work",
        "a cache write followed a planted symlink and overwrote a file outside the cache"
    );
}

#[test]
fn a_read_only_subdirectory_fails_nothing_and_other_entries_are_kept() {
    let dir = Scratch::new("ro-subdir");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    std::fs::remove_file(&path).unwrap();
    let sub = path.parent().unwrap().to_owned();
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o555)).unwrap();
    if std::fs::write(sub.join("probe"), b"").is_ok() {
        return; // root
    }
    for _ in 0..2 {
        let next = session(&dir.0);
        let model = published(&next, checked(EXAMPLE));
        assert_eq!(hole(&model), HOLE);
        assert_eq!(calls(&next), ["MakeBox"]);
    }
    // No partial file left behind in the subdirectory it couldn't write.
    std::fs::set_permissions(&sub, std::fs::Permissions::from_mode(0o755)).unwrap();
    let left: Vec<_> = std::fs::read_dir(&sub)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert!(
        left.iter()
            .all(|p| !p.to_string_lossy().contains(".partial-")),
        "{left:?}"
    );
}

#[test]
fn a_file_where_a_subdirectory_goes_fails_nothing() {
    let dir = Scratch::new("file-subdir");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    let sub = path.parent().unwrap().to_owned();
    std::fs::remove_dir_all(&sub).unwrap();
    std::fs::write(&sub, b"not a directory").unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    // Whatever else shared that subdirectory missed too; nothing failed.
    assert!(calls(&next).contains(&"MakeBox"));
}

#[test]
fn a_cache_directory_removed_while_a_step_runs_is_made_again() {
    let dir = Scratch::new("removed-mid-run");
    let engine = session(&dir.0);
    let hold = engine.kernel().hold(|op| op.name() == "Cut");
    let run = engine.start(checked(EXAMPLE));
    // Wait until the box, the pin, and its move are written, and no write is under way (the
    // cut, held, runs while its input's entry is written); the cut is held.
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        let all = subdirectory_files(&dir.0);
        let partial = |p: &PathBuf| p.to_string_lossy().contains(".partial-");
        if all.iter().filter(|p| !partial(p)).count() == 3 && !all.iter().any(partial) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{all:?}");
        std::thread::yield_now();
    }
    assert!(engine.kernel().wait_running(1, WAIT));
    std::fs::remove_dir_all(&dir.0).unwrap();
    hold.release();
    let model = match run.wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        _ => panic!("not published"),
    };
    assert_eq!(hole(&model), HOLE);
    let (hole_key, _) = built(&model, "m3tq8v0z");
    assert!(entry_path(&dir.0, &hole_key).is_file());
    drop(engine);
    // The others were lost with the directory; the cut is a hit.
    let next = session(&dir.0);
    let again = published(&next, checked(EXAMPLE));
    assert_eq!(calls(&next), ["MakeBox", "MakeCylinder", "Translate"]);
    assert_eq!(hole(&again), HOLE);
}

#[test]
fn a_cache_directory_that_is_a_dangling_symlink_fails_nothing() {
    let dir = Scratch::new("dangling");
    std::os::unix::fs::symlink(dir.0.with_extension("nowhere"), &dir.0).unwrap();
    let engine = session(&dir.0);
    let model = published(&engine, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    let _ = std::fs::remove_file(&dir.0);
}

/// The messages of the warnings logged in this process, in order: set as its subscriber, so
/// each test that sets it needs a process of its own (nextest runs each in one).
fn warnings_kept() -> Arc<std::sync::Mutex<Vec<String>>> {
    use tracing::field::{Field, Visit};
    use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};

    struct Message(String);
    impl Visit for Message {
        fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
            if field.name() == "message" {
                self.0 = format!("{value:?}");
            }
        }
    }
    struct Warnings(Arc<std::sync::Mutex<Vec<String>>>);
    impl<S: tracing::Subscriber> Layer<S> for Warnings {
        fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
            if *event.metadata().level() == tracing::Level::WARN {
                let mut message = Message(String::new());
                event.record(&mut message);
                self.0.lock().unwrap().push(message.0);
            }
        }
    }
    let kept = Arc::default();
    tracing::subscriber::set_global_default(
        tracing_subscriber::registry().with(Warnings(Arc::clone(&kept))),
    )
    .unwrap();
    kept
}

#[test]
fn subdirectories_planted_as_links_are_never_read_or_written_through_and_said_once() {
    // Found by the M4 milestone's mutation run: a read whose entry's subdirectory is a link
    // not checked for one, and the check saying no link ever, passed every test (each read
    // missed anyway, and each write failed at the link). Every subdirectory name, `00` to
    // `ff`, a link to a directory elsewhere: the example rebuilds whole, by the kernel,
    // nothing is written elsewhere, and the cache says once, and only, that a directory of
    // it is a link; never that it couldn't read or write an entry.
    let dir = Scratch::new("subdirectory-links");
    let elsewhere = Scratch::new("subdirectory-links-elsewhere");
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::create_dir_all(&elsewhere.0).unwrap();
    for i in 0..=255 {
        std::os::unix::fs::symlink(&elsewhere.0, dir.0.join(format!("{i:02x}"))).unwrap();
    }
    let warnings = warnings_kept();
    let engine = session(&dir.0);
    let model = published(&engine, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    assert_eq!(
        calls(&engine),
        ["Cut", "MakeBox", "MakeCylinder", "Translate"]
    );
    assert_eq!(std::fs::read_dir(&elsewhere.0).unwrap().count(), 0);
    assert_eq!(
        *warnings.lock().unwrap(),
        ["a directory of the cache is a link: keeping no results through it"]
    );
}

#[test]
fn subdirectories_planted_as_files_fail_each_read_and_write_and_each_is_said() {
    // Found by the M4 milestone's mutation run (caught there only by a test that timed out
    // under load): a read whose entry's subdirectory can't be opened, for any reason, taken
    // silently as a link's passed every test. Every subdirectory name a file: the example
    // rebuilds whole, by the kernel, each of its four steps (box, cylinder, move, cut)
    // warned of once as unread and once as unwritten, for the system's reason, and nothing
    // said of a link.
    let dir = Scratch::new("subdirectory-files");
    std::fs::create_dir_all(&dir.0).unwrap();
    for i in 0..=255 {
        std::fs::write(dir.0.join(format!("{i:02x}")), b"a file").unwrap();
    }
    let warnings = warnings_kept();
    let engine = session(&dir.0);
    let model = published(&engine, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    assert_eq!(
        calls(&engine),
        ["Cut", "MakeBox", "MakeCylinder", "Translate"]
    );
    let warnings = warnings.lock().unwrap().clone();
    let said = |start: &str| warnings.iter().filter(|w| w.starts_with(start)).count();
    let unread = "couldn't read a cache entry: Not a directory";
    let unwritten = "couldn't write a cache entry: Not a directory";
    assert_eq!((said(unread), said(unwritten)), (4, 4), "{warnings:?}");
    assert_eq!(warnings.len(), 8, "{warnings:?}");
}

// ---------------------------------------------------------------------------------------
// Damage at every byte.

#[test]
fn an_entry_cut_at_every_length_or_with_any_byte_flipped_is_a_miss() {
    let dir = Scratch::new("every-byte");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    let sound = std::fs::read(&path).unwrap();
    let mut damaged: Vec<(String, Vec<u8>)> = Vec::new();
    for len in 0..sound.len() {
        damaged.push((format!("cut at {len}"), sound[..len].to_vec()));
    }
    for i in 0..sound.len() {
        let mut bytes = sound.clone();
        bytes[i] ^= 0x80;
        damaged.push((format!("byte {i} flipped"), bytes));
    }
    let mut extra = sound.clone();
    extra.push(0);
    damaged.push(("a byte appended".to_owned(), extra));
    for (what, bytes) in damaged {
        std::fs::write(&path, &bytes).unwrap();
        let next = session(&dir.0);
        let model = published(&next, checked(EXAMPLE));
        assert_eq!(calls(&next), ["MakeBox"], "{what}");
        assert_eq!(hole(&model), HOLE, "{what}");
        assert_eq!(std::fs::read(&path).unwrap(), sound, "{what}");
    }
}

// Once: a cache hit's history is never checked. The core checks every history a worker
// sends (`History::validate`, kernel.rs `read_built`: it must be for the operation's
// inputs and name only elements the result has) and calls one that isn't a protocol error;
// a history read back from disk skips that, though it crossed a process boundary just as a
// worker's did. An entry with a sound seal (written by another build of the core, or a
// tool, of the same user's) holding a cut's history for five inputs, naming Face999, is
// published as the cut's history. Expected: an entry whose history doesn't validate for its
// step is a miss, rebuilt.
#[test]
fn an_entry_with_a_sound_seal_but_an_inconsistent_history_is_a_miss() {
    let dir = Scratch::new("forged-history");
    let model = seed(&dir.0);
    let (hole_key, hole_built) = built(&model, "m3tq8v0z");
    let path = entry_path(&dir.0, &hole_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    let history = entry.history.as_mut().expect("a cut has a history");
    assert_eq!(history.inputs.len(), 2);
    history
        .inputs
        .extend((0..3).map(|_| InputHistory::default()));
    history.ends.start = vec![999];
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    let (_, got) = built(&model, "m3tq8v0z");
    let checked = got.history.as_ref().map(|h| h.validate(2));
    assert_eq!(
        checked,
        Some(Ok(())),
        "a cache hit published a history the core refuses from a worker"
    );
    assert_eq!(got.history, hole_built.history);
    assert_eq!(calls(&next), ["Cut"]);
}

// A step's entry carrying the wrong kind of result: a make step's entry (no history) holding
// a history, or an operation's holding none. Only a forged or buggy writer makes these; a
// hit must still be shaped like what the step makes.
// Once: same root cause as above, nothing checks a hit's shape against its step.
#[test]
fn an_operations_entry_with_no_history_is_a_miss() {
    let dir = Scratch::new("forged-no-history");
    let model = seed(&dir.0);
    let (hole_key, hole_built) = built(&model, "m3tq8v0z");
    let path = entry_path(&dir.0, &hole_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    entry.history = None;
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    let (_, got) = built(&model, "m3tq8v0z");
    assert_eq!(
        got.history, hole_built.history,
        "a cut published from the cache with no history"
    );
}

/// The example rebuilt by a new session after `edit` was made to `feature`'s entry (sealed
/// as its writer would), and the session's calls.
fn forged(
    name: &str,
    feature: &str,
    edit: impl FnOnce(&mut Entry),
) -> (Vec<&'static str>, Arc<Model>) {
    let dir = Scratch::new(name);
    let model = seed(&dir.0);
    let (key, _) = built(&model, feature);
    let path = entry_path(&dir.0, &key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    edit(&mut entry);
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    (calls(&next), model)
}

#[test]
fn a_hit_keeps_the_validity_the_worker_reported() {
    // The fake makes only valid shapes: an entry saying the block isn't valid is a hit, and
    // says so, rather than vouching for a shape the worker refused to.
    let (calls, model) = forged("invalid", "k7f2qx3m", |entry| entry.valid = false);
    assert!(calls.is_empty(), "{calls:?}");
    assert_eq!(built(&model, "k7f2qx3m").1.shape.valid(), Some(false));
}

#[test]
fn each_way_a_hits_history_can_misfit_its_step_is_a_miss() {
    // Feature, the step its entry is for, and one fault each.
    type Fault = fn(&mut Entry);
    let faults: [(&str, &str, &str, Fault); 5] = [
        ("cut-extra-input", "m3tq8v0z", "Cut", |e| {
            e.history
                .as_mut()
                .unwrap()
                .inputs
                .push(InputHistory::default());
        }),
        ("cut-unknown-end", "m3tq8v0z", "Cut", |e| {
            e.history.as_mut().unwrap().ends.start = vec![999];
        }),
        ("move-extra-input", "a91cw0de", "Translate", |e| {
            e.history
                .as_mut()
                .unwrap()
                .inputs
                .push(InputHistory::default());
        }),
        ("move-no-history", "a91cw0de", "Translate", |e| {
            e.history = None
        }),
        ("make-empty-history", "k7f2qx3m", "MakeBox", |e| {
            e.history = Some(History::default());
        }),
    ];
    for (name, feature, step, fault) in faults {
        let fresh = seed(&Scratch::new(&format!("{name}-fresh")).0);
        let (calls, model) = forged(name, feature, fault);
        assert_eq!(calls, [step], "{name}");
        assert_eq!(
            built(&model, feature).1.history,
            built(&fresh, feature).1.history,
            "{name}"
        );
    }
}

#[test]
fn a_makes_entry_with_a_history_is_a_miss() {
    let dir = Scratch::new("forged-make-history");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let (_, hole_built) = built(&model, "m3tq8v0z");
    let path = entry_path(&dir.0, &box_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    assert!(entry.history.is_none());
    entry.history = hole_built.history.clone();
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    assert_eq!(calls(&next), ["MakeBox"]);
    assert_eq!(built(&model, "k7f2qx3m").1.history, None);
}

// A sweep's entry whose history holds together (History::validate) but breaks the sweep's
// rule (History::sweep_fault, design S3): a worker's reply with it would be refused, so a
// hit with it is a miss too.
#[test]
fn a_sweeps_entry_whose_history_breaks_the_sweeps_rule_is_a_miss() {
    let dir = Scratch::new("forged-sweep-rule");
    let text = sweeps::document(&[
        &sweeps::rectangle("ssssssss", "xy", [0.0, 0.0], 4.0, 2.0),
        &sweeps::pad("pppppppp", None, "ssssssss", sweeps::TEN),
    ]);
    let session = || {
        Recompute::with_cache(FakeKernel::new(2).unwrap(), cache::cache(&dir.0))
            .with_sketches(FakeSketches::new())
    };
    let first = session();
    let model = published(&first, checked(&text));
    // A pad with no base: its solid is its prism's.
    assert_eq!(calls(&first), ["MakeFaces", "Prism"]);
    let (prism_key, fresh) = built(&model, "pppppppp");
    drop(first);
    let path = entry_path(&dir.0, &prism_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    let history = entry.history.as_mut().expect("a prism has a history");
    // A prism's face generates its solid as its side; one that doesn't still holds
    // together, but isn't a sweep's.
    let face = &mut history.inputs[0].faces[0];
    let sides = face.generated.len();
    face.generated
        .retain(|r| r.element.kind != ElementKind::Solid);
    assert_eq!(face.generated.len(), sides - 1);
    assert_eq!(history.validate(1), Ok(()));
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session();
    let model = published(&next, checked(&text));
    assert_eq!(calls(&next), ["Prism"]);
    assert_eq!(built(&model, "pppppppp").1.history, fresh.history);
}

// Once: a helix's entry was checked only for holding together, not for the helix's rule
// (`History::helix_fault`, now `History::checked_helix`, which pairs the raw history first),
// which `read_helix` holds every worker's reply to, so a sealed
// entry whose history broke it was published and its turns named from it. Expected: a miss,
// as a sweep's is.
#[test]
fn a_helixs_entry_whose_history_breaks_the_helixs_rule_is_a_miss() {
    let dir = Scratch::new("forged-helix-rule");
    let helix = r#"{"id": "xxxxxxxx", "type": "helix", "v": 1, "name": "Coil", "sketch": "ssssssss", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 5, "height": 10, "reversed": false}, "hand": "right"}"#;
    let text = sweeps::document(&[
        &sweeps::rectangle("ssssssss", "xz", [5.0, 0.0], 2.0, 2.0),
        helix,
    ]);
    let session = || {
        Recompute::with_cache(FakeKernel::new(2).unwrap(), cache::cache(&dir.0))
            .with_sketches(FakeSketches::new())
    };
    let first = session();
    let model = published(&first, checked(&text));
    assert_eq!(calls(&first), ["HelixSweep", "MakeFaces"]);
    let (helix_key, fresh) = built(&model, "xxxxxxxx");
    drop(first);
    let path = entry_path(&dir.0, &helix_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    let history = entry.history.as_mut().expect("a helix has a history");
    // A helix's face generates its solid as its side; one that doesn't still holds
    // together, but isn't a helix's of 2 turns.
    let face = &mut history.inputs[0].faces[0];
    let sides = face.generated.len();
    face.generated
        .retain(|r| r.element.kind != ElementKind::Solid);
    assert_eq!(face.generated.len(), sides - 1);
    assert_eq!(history.validate(1), Ok(()));
    assert!(history.paired_helix(2).is_ok());
    assert!(history.checked_helix(2).is_err());
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session();
    let model = published(&next, checked(&text));
    assert_eq!(calls(&next), ["HelixSweep"]);
    assert_eq!(built(&model, "xxxxxxxx").1.history, fresh.history);
}

// #707: a helix's entry keeps the worker's raw history, which the core pairs by turn
// (`History::paired_helix`). One that holds together but can't be paired (here, its first
// edge reporting the start the core reads from the result, as the bridge once derived it) is
// a miss, as a worker's reply with it would be refused.
#[test]
fn a_helixs_entry_whose_history_cant_be_paired_is_a_miss() {
    let dir = Scratch::new("unpaired-helix");
    let helix = r#"{"id": "xxxxxxxx", "type": "helix", "v": 1, "name": "Coil", "sketch": "ssssssss", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 5, "height": 10, "reversed": false}, "hand": "right"}"#;
    let text = sweeps::document(&[
        &sweeps::rectangle("ssssssss", "xz", [5.0, 0.0], 2.0, 2.0),
        helix,
    ]);
    let session = || {
        Recompute::with_cache(FakeKernel::new(2).unwrap(), cache::cache(&dir.0))
            .with_sketches(FakeSketches::new())
    };
    let first = session();
    let model = published(&first, checked(&text));
    assert_eq!(calls(&first), ["HelixSweep", "MakeFaces"]);
    let (helix_key, fresh) = built(&model, "xxxxxxxx");
    drop(first);
    let path = entry_path(&dir.0, &helix_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    let history = entry.history.as_mut().expect("a helix has a history");
    let paired = history.paired_helix(2).unwrap();
    history.inputs[0].edges[0] = paired.inputs[0].edges[0].clone();
    assert_eq!(history.validate(1), Ok(()));
    assert_eq!(
        history.paired_helix(2).map(|_| ()),
        Err(
            "the profile's Edge1 reports its start, which the core reads from the result"
                .to_owned()
        )
    );
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session();
    let model = published(&next, checked(&text));
    assert_eq!(calls(&next), ["HelixSweep"]);
    assert_eq!(built(&model, "xxxxxxxx").1.history, fresh.history);
}

// The control for the forged entry above: a sound helix's entry, of 2.5 turns so its
// history's part turn counts, is a hit, its result the kernel's, with no kernel call.
#[test]
fn a_sound_helixs_entry_of_a_part_turn_is_a_hit() {
    let dir = Scratch::new("sound-helix");
    let helix = r#"{"id": "xxxxxxxx", "type": "helix", "v": 1, "name": "Coil", "sketch": "ssssssss", "axis": "y_axis", "extent": {"type": "pitch_height", "pitch": 5, "height": 12.5, "reversed": false}, "hand": "right"}"#;
    let text = sweeps::document(&[
        &sweeps::rectangle("ssssssss", "xz", [5.0, 0.0], 2.0, 2.0),
        helix,
    ]);
    let session = || {
        Recompute::with_cache(FakeKernel::new(2).unwrap(), cache::cache(&dir.0))
            .with_sketches(FakeSketches::new())
    };
    let first = session();
    let model = published(&first, checked(&text));
    assert_eq!(calls(&first), ["HelixSweep", "MakeFaces"]);
    let (_, fresh) = built(&model, "xxxxxxxx");
    drop(first);
    let next = session();
    let model = published(&next, checked(&text));
    assert!(calls(&next).is_empty(), "{:?}", calls(&next));
    let (_, cached) = built(&model, "xxxxxxxx");
    assert_eq!(cached.history, fresh.history);
    assert_eq!(cached.shape.brep(), fresh.shape.brep());
}

// Review, M6.S4: a path sweep's entry is checked as the worker's reply is (its history
// paired with its path and judged by the path sweep's rule, `History::checked_path_sweep`),
// but nothing showed it. Expected: an entry whose history holds together but can't be
// paired, its first path curve generating no wall, is a miss, the sweep run again and its
// history the kernel's; and a sound entry a hit.
#[test]
fn a_path_sweeps_entry_whose_history_cant_be_paired_is_a_miss() {
    use super::path_sweeps::{annulus, path_sweep, tube_path};
    let dir = Scratch::new("forged-path-sweep");
    let path = tube_path(20.0, 10.0, 30.0);
    let sweep = path_sweep("e0000001", "sweep", None, "s0000001", "s0000002", "follow");
    let text = sweeps::document(&[&annulus(), &path, &sweep]);
    let session = || {
        Recompute::with_cache(FakeKernel::new(2).unwrap(), cache::cache(&dir.0))
            .with_sketches(FakeSketches::new())
    };
    let first = session();
    let model = published(&first, checked(&text));
    let sent = calls(&first);
    assert!(sent.contains(&"Sweep"), "{sent:?}");
    let (key, fresh) = built(&model, "e0000001");
    drop(first);
    // A sound entry: a hit, no kernel call.
    let again = session();
    let model = published(&again, checked(&text));
    assert!(calls(&again).is_empty(), "{:?}", calls(&again));
    assert_eq!(built(&model, "e0000001").1.history, fresh.history);
    drop(again);
    // The path's first curve, na000001, generates the walls along it; one that generates
    // none still holds together, but isn't a sweep along that path.
    let entry_at = entry_path(&dir.0, &key);
    let mut entry = decode(&std::fs::read(&entry_at).unwrap());
    let history = entry.history.as_mut().expect("a sweep has a history");
    let curve = &mut history.inputs[1].edges[0];
    assert!(!curve.generated.is_empty());
    curve.generated.clear();
    assert_eq!(history.validate(2), Ok(()));
    assert!(history.checked_path_sweep(false).is_err());
    std::fs::write(&entry_at, encode(&dir.0, &entry)).unwrap();
    let next = session();
    let model = published(&next, checked(&text));
    assert_eq!(calls(&next), ["Sweep"]);
    assert_eq!(built(&model, "e0000001").1.history, fresh.history);
}

// M6 review (LO-7): a loft's entry is checked as the worker's reply is, its raw history
// paired by the running core and judged by the loft's rule (`History::checked_loft`).
// Expected: a sound entry is a hit; an entry whose history holds together but can't be
// paired (a ruled section's edge reporting the walls it generated, as the bridge did before
// the core paired them) is a miss, the loft run again and its history the kernel's.
#[test]
fn a_lofts_entry_whose_history_cant_be_paired_is_a_miss() {
    let dir = Scratch::new("forged-loft");
    let plane = r#"{"id": "w0000001", "type": "plane", "v": 1, "name": "Plane", "method": {"type": "offset", "from": "xy", "distance": 30}, "reversed": false}"#;
    let top = sweeps::rectangle("s0000002", "xy", [-10.0, -10.0], 20.0, 20.0).replace(
        r#""plane": "xy""#,
        r#""plane": {"feature": "w0000001", "x": "+x", "reversed": false}"#,
    );
    let loft = r#"{"id": "f0000001", "type": "loft", "v": 1, "name": "Loft", "sections": ["s0000001", "s0000002"], "ruled": true, "closed": false}"#;
    let features = [
        sweeps::rectangle("s0000001", "xy", [-5.0, -5.0], 10.0, 10.0),
        plane.to_owned(),
        top,
        loft.to_owned(),
    ];
    let text = format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"naming\": 11, \"features\": [{}]}}",
        features.join(", ")
    );
    let session = || {
        Recompute::with_cache(FakeKernel::new(2).unwrap(), cache::cache(&dir.0))
            .with_sketches(FakeSketches::new())
    };
    let first = session();
    let model = published(&first, checked(&text));
    let sent = calls(&first);
    assert!(sent.contains(&"Loft"), "{sent:?}");
    let (key, fresh) = built(&model, "f0000001");
    drop(first);
    // A sound entry: a hit, no kernel call.
    let again = session();
    let model = published(&again, checked(&text));
    assert!(calls(&again).is_empty(), "{:?}", calls(&again));
    assert_eq!(built(&model, "f0000001").1.history, fresh.history);
    drop(again);
    // The first square's first edge, kept, reporting the wall it bounds: it holds together,
    // but a ruled loft's worker reports no such thing, so the core can't pair it.
    let entry_at = entry_path(&dir.0, &key);
    let mut entry = decode(&std::fs::read(&entry_at).unwrap());
    let history = entry.history.as_mut().expect("a loft has a history");
    let paired = history.checked_loft(true, false).unwrap();
    let edge = &mut history.inputs[0].edges[0];
    assert!(edge.kept.is_some() && edge.generated.is_empty());
    edge.generated = paired.inputs[0].edges[0].generated.clone();
    assert!(!edge.generated.is_empty());
    assert_eq!(history.validate(2), Ok(()));
    assert!(history.checked_loft(true, false).is_err());
    std::fs::write(&entry_at, encode(&dir.0, &entry)).unwrap();
    let next = session();
    let model = published(&next, checked(&text));
    assert_eq!(calls(&next), ["Loft"]);
    assert_eq!(built(&model, "f0000001").1.history, fresh.history);
}

// Once: an entry's checksum was a bare SHA-256, and its key a hash of public parts (the
// kernel's identity, the same for every user of a release, the platform, and the document's
// steps), so anyone could write an entry every check passes. A `.silico-cache/` committed
// or copied with a document, holding another shape under a step's key, was published as
// that feature's result, and vouched valid, with no kernel call; nothing in the document's
// text shows it. Expected: an entry sealed with any secret but this user's is a miss.
#[test]
fn a_planted_entry_with_another_shape_isnt_taken_for_the_features_result() {
    let dir = Scratch::new("planted-shape");
    let model = seed(&dir.0);
    let (hole_key, _) = built(&model, "m3tq8v0z");
    let (_, block) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &hole_key);
    let mut entry = decode(&std::fs::read(&path).unwrap());
    entry.brep = block.shape.brep().as_bytes().to_vec();
    // Sealed by someone else: the old format's bare checksum, or another secret.
    let unsealed = {
        let payload = postcard::to_allocvec(&entry).unwrap();
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&Sha256::digest(&payload));
        bytes.extend_from_slice(&payload);
        bytes
    };
    for (who, planted) in [
        ("a bare checksum", unsealed),
        ("another secret", encode_with(&[7; 32], &entry)),
    ] {
        std::fs::write(&path, planted).unwrap();
        let next = session(&dir.0);
        let model = published(&next, checked(EXAMPLE));
        assert_eq!(
            hole(&model),
            HOLE,
            "{who}: a planted entry replaced the cut"
        );
        assert_eq!(calls(&next), ["Cut"], "{who}");
    }
    // The same entry sealed with the user's own secret is taken (so the planted ones
    // above were refused for their seal alone).
    std::fs::write(&path, encode(&dir.0, &entry)).unwrap();
    let next = session(&dir.0);
    assert_eq!(hole(&published(&next, checked(EXAMPLE))), "box(40, 20, 10)");
    assert!(calls(&next).is_empty());
}

// ---------------------------------------------------------------------------------------
// Keys.

/// The fake kernel under an identity of the test's choosing.
struct Named(FakeKernel, String);

impl Kernel for Named {
    fn identity(&self) -> &str {
        &self.1
    }

    fn generation(&self) -> Generation {
        self.0.generation()
    }

    fn advance(&self, generation: Generation) {
        self.0.advance(generation);
    }

    fn submit<T: Send + 'static>(
        &self,
        generation: Generation,
        request: KernelRequest<T>,
    ) -> Pending<T> {
        self.0.submit(generation, request)
    }
}

// Once: an entry's key hashes the kernel's identity, the platform, and the step joined by
// newlines, with no lengths, so a newline in either moves the boundary: kernel `k\np` on
// platform `q` and kernel `k` on platform `p\nq` hash the same bytes and share every entry,
// though the module promises a result is used "only by the same kernel ... on the same kind
// of machine". `Kernel::identity` is any implementer's string and `Cache::for_platform` takes
// any string. Expected: the second session misses every step.
#[test]
fn identity_and_platform_with_newlines_dont_share_entries() {
    let dir = Scratch::new("newline-key");
    let first = Recompute::with_cache(
        Named(FakeKernel::new(2).unwrap(), "k\np".to_owned()),
        Cache::for_platform(&dir.0, "q", &dir.secret()),
    );
    published(&first, checked(EXAMPLE));
    let second = Recompute::with_cache(
        Named(FakeKernel::new(2).unwrap(), "k".to_owned()),
        Cache::for_platform(&dir.0, "p\nq", &dir.secret()),
    );
    published(&second, checked(EXAMPLE));
    assert_eq!(
        made(&second.kernel().0.calls()).len(),
        4,
        "another kernel on another platform was served the first's entries"
    );
}

#[test]
fn an_empty_identity_and_platform_still_key_by_step() {
    let dir = Scratch::new("empty-key");
    let engine = Recompute::with_cache(
        Named(FakeKernel::new(2).unwrap(), String::new()),
        Cache::for_platform(&dir.0, "", &dir.secret()),
    );
    let model = published(&engine, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    let model = published(&engine, example_with_pin("3"));
    assert_eq!(
        hole(&model),
        "cut(box(40, 20, 10), translate(cylinder(3, 12), 20, 10, -1))"
    );
}

// ---------------------------------------------------------------------------------------
// Sessions racing.

#[test]
fn sessions_racing_on_one_cache_leave_only_sound_entries() {
    let dir = Scratch::new("race");
    let radii = ["2.5", "3", "1", "2.5", "3", "1", "2.5", "3"];
    for round in 0..10 {
        let barrier = Arc::new(std::sync::Barrier::new(radii.len()));
        let threads: Vec<_> = radii
            .iter()
            .map(|radius| {
                let dir = dir.0.clone();
                let barrier = Arc::clone(&barrier);
                let radius = (*radius).to_owned();
                std::thread::spawn(move || {
                    let engine = session(&dir);
                    barrier.wait();
                    let model = published(&engine, example_with_pin(&radius));
                    hole(&model)
                })
            })
            .collect();
        for (thread, radius) in threads.into_iter().zip(radii) {
            assert_eq!(
                thread.join().unwrap(),
                format!("cut(box(40, 20, 10), translate(cylinder({radius}, 12), 20, 10, -1))"),
                "round {round}"
            );
        }
    }
    // One box, three pins, three moves, three cuts: ten entries, no partial files left.
    let all = subdirectory_files(&dir.0);
    assert!(
        all.iter()
            .all(|p| !p.to_string_lossy().contains(".partial-")),
        "{all:?}"
    );
    assert_eq!(all.len(), 10, "{all:?}");
    // And all of them are hits, with the right shapes.
    let last = session(&dir.0);
    for radius in ["1", "2.5", "3"] {
        let model = published(&last, example_with_pin(radius));
        assert_eq!(
            hole(&model),
            format!("cut(box(40, 20, 10), translate(cylinder({radius}, 12), 20, 10, -1))")
        );
    }
    assert!(calls(&last).is_empty(), "{:?}", calls(&last));
}

#[test]
fn a_reader_racing_a_writer_never_takes_a_partial_entry() {
    // One thread rewrites an entry with alternating sound bytes and garbage, as fast as it
    // can, by rename (as the cache does); sessions reading it only ever get the right
    // shape.
    let dir = Scratch::new("race-reader");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    let path = entry_path(&dir.0, &box_key);
    let sound = std::fs::read(&path).unwrap();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let (path, stop, sound) = (path.clone(), Arc::clone(&stop), sound.clone());
        std::thread::spawn(move || {
            let tmp = path.with_extension("tmp");
            let mut n = 0u64;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let bytes = if n.is_multiple_of(2) {
                    sound.clone()
                } else {
                    let mut b = sound.clone();
                    b[sound.len() - 1] ^= 1;
                    b
                };
                std::fs::write(&tmp, bytes).unwrap();
                let _ = std::fs::rename(&tmp, &path);
                n += 1;
            }
        })
    };
    for _ in 0..50 {
        let next = session(&dir.0);
        let model = published(&next, checked(EXAMPLE));
        assert_eq!(hole(&model), HOLE);
        assert_eq!(
            FakeKernel::describe(&built(&model, "k7f2qx3m").1.shape).unwrap(),
            "box(40, 20, 10)"
        );
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    writer.join().unwrap();
}

// ---------------------------------------------------------------------------------------
// Hits and failures together.

#[test]
fn a_hit_downstream_of_a_step_that_now_fails_is_blocked_as_solidworks_does() {
    let dir = Scratch::new("hit-after-failure");
    let model = seed(&dir.0);
    let (box_key, _) = built(&model, "k7f2qx3m");
    std::fs::remove_file(entry_path(&dir.0, &box_key)).unwrap();
    let next = session(&dir.0);
    next.kernel().refuse(|op| {
        (op.name() == "MakeBox").then(|| Error::new(ErrorCode::KernelFailed, "MakeBox failed"))
    });
    let model = published(&next, checked(EXAMPLE));
    // The cut's entry is still on disk, but the block failed: the hole is blocked on it, and
    // the pin stays a body.
    assert_eq!(calls(&next), ["MakeBox"]);
    assert!(matches!(
        model.outcome(&FeatureId::new("k7f2qx3m").unwrap()),
        Some(FeatureOutcome::Failed(_))
    ));
    assert_eq!(
        model.outcome(&FeatureId::new("m3tq8v0z").unwrap()),
        Some(&FeatureOutcome::Blocked {
            on: FeatureId::new("k7f2qx3m").unwrap()
        })
    );
    assert_eq!(model.bodies(), [FeatureId::new("a91cw0de").unwrap()]);
    // And no failure was written: the next session builds the block.
    let third = session(&dir.0);
    let model = published(&third, checked(EXAMPLE));
    assert_eq!(calls(&third), ["MakeBox"]);
    assert_eq!(hole(&model), HOLE);
}

#[test]
fn an_entry_written_by_a_superseded_recompute_is_sound() {
    let dir = Scratch::new("superseded");
    let engine = session(&dir.0);
    let hold = engine.kernel().hold(|op| op.name() == "Cut");
    let first = engine.start(checked(EXAMPLE));
    // Once the held Cut has started, so the steps before it have been written (waiting for
    // any request to run let the second start supersede the first before it wrote anything).
    let deadline = std::time::Instant::now() + WAIT;
    while !engine.kernel().calls().iter().any(|c| c.op.name() == "Cut") {
        assert!(
            std::time::Instant::now() < deadline,
            "the Cut never started"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let second = engine.start(example_with_pin("3"));
    hold.release();
    assert!(matches!(
        first.wait_timeout(WAIT),
        Ok(Ok(RunOutcome::Superseded))
    ));
    let model = match second.wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        _ => panic!("not published"),
    };
    assert_eq!(
        hole(&model),
        "cut(box(40, 20, 10), translate(cylinder(3, 12), 20, 10, -1))"
    );
    drop(engine);
    let next = session(&dir.0);
    let model = published(&next, checked(EXAMPLE));
    assert_eq!(hole(&model), HOLE);
    // Whatever the superseded run wrote is sound; whatever it didn't is built now.
    let again = session(&dir.0);
    published(&again, checked(EXAMPLE));
    assert!(calls(&again).is_empty());
}

// ---------------------------------------------------------------------------------------
// Measures kept: what's written, and what's taken back, as a worker's reply is checked.

/// The example built in `dir` by a session whose kernel refuses every measure with
/// `failure`, as a worker would.
fn seed_refusing(dir: &Path, failure: Failure) -> Arc<Model> {
    let engine = session(dir);
    engine
        .kernel()
        .refuse_as_worker(move |op| (op.name() == "Summarize").then(|| failure.clone()));
    published(&engine, checked(EXAMPLE))
}

#[test]
fn a_refusal_kept_on_disk_is_written_as_the_worker_said_it_and_kernel_failed_is_written_unmeasured()
{
    let not_finite = Refusal::NotFinite {
        quantity: "volume".to_owned(),
        value: f64::INFINITY,
    };
    for (refusal, kept) in [
        (Refusal::BrepCorrupted, true),
        (
            Refusal::ResultInvalid {
                operation: Operation::Other,
                edges: Vec::new(),
            },
            true,
        ),
        (not_finite, false),
        (Refusal::OutOfMemory, false),
    ] {
        let dir = Scratch::new(&format!(
            "written-{kept}-{:?}",
            std::mem::discriminant(&refusal)
        ));
        let given = Failure {
            refusal,
            cause: Some("OCCT's words".to_owned()),
        };
        let model = seed_refusing(&dir.0, given.clone());
        for id in ["k7f2qx3m", "a91cw0de", "m3tq8v0z"] {
            let (key, _) = built(&model, id);
            let entry = decode(&std::fs::read(entry_path(&dir.0, &key)).unwrap());
            match entry.measure {
                Measure::Refused { op, failure } => {
                    assert!(kept, "{given:?}: {id} kept refused");
                    assert_eq!(op, "Summarize");
                    assert_eq!(failure, given, "as the worker said it");
                }
                Measure::Unmeasured => assert!(!kept, "{given:?}: {id} written unmeasured"),
                Measure::Measured { .. } => panic!("{given:?}: {id} measured"),
            }
        }
    }
    // A refusal that isn't a worker's (a fake's own error, of a code the cache would keep):
    // nothing to word it again from, so unmeasured.
    let dir = Scratch::new("written-not-a-workers");
    let engine = session(&dir.0);
    engine.kernel().refuse(|op| {
        (op.name() == "Summarize").then(|| Error::new(ErrorCode::InvalidInput, "not a worker's"))
    });
    let model = published(&engine, checked(EXAMPLE));
    let (key, _) = built(&model, "k7f2qx3m");
    let entry = decode(&std::fs::read(entry_path(&dir.0, &key)).unwrap());
    assert!(matches!(entry.measure, Measure::Unmeasured));
}

#[test]
fn a_kept_refusal_this_core_wouldnt_keep_is_measured_again_not_made_again() {
    // An entry keeping a refusal of a kind the cache doesn't keep (a measure not finite, a
    // shortage, a worker's bug, an operation it doesn't answer: one an older Silico kept,
    // or one hand-made) is worded now and judged now: the solid's measure is asked again,
    // once, and nothing is made again.
    for refusal in [
        Refusal::NotFinite {
            quantity: "volume".to_owned(),
            value: f64::NAN,
        },
        Refusal::OutOfMemory,
        Refusal::Internal {
            what: "a bug".to_owned(),
        },
        Refusal::TestOperation {
            op: "Abort".to_owned(),
        },
    ] {
        let dir = Scratch::new(&format!(
            "never-kept-{:?}",
            std::mem::discriminant(&refusal)
        ));
        let model = seed(&dir.0);
        let path = forge_block(&dir.0, &model, refused(refusal.clone()));
        let next = session(&dir.0);
        let again = published(&next, checked(EXAMPLE));
        assert!(calls(&next).is_empty(), "{refusal:?}: {:?}", calls(&next));
        assert_eq!(measures(&next), 1, "{refusal:?}");
        assert!(again.drift().is_empty(), "{refusal:?}: {:?}", again.drift());
        assert!(
            again
                .fingerprint(&FeatureId::new("k7f2qx3m").unwrap())
                .is_some()
        );
        // Written measured.
        assert!(matches!(
            decode(&std::fs::read(&path).unwrap()).measure,
            Measure::Measured { .. }
        ));
    }
}

#[test]
fn a_kept_description_refusal_this_core_wouldnt_keep_is_described_again() {
    // As a summary's: an entry keeping a refusal of the block's description of a kind the
    // cache doesn't keep is worded now and judged now. Its summary is taken back, and only
    // its description is asked again, its three batches; nothing is made or summarized, and
    // the entry is written over, described.
    for refusal in [
        Refusal::NotFinite {
            quantity: "the kernel's Face1's area".to_owned(),
            value: f64::NAN,
        },
        Refusal::OutOfMemory,
        Refusal::Internal {
            what: "a bug".to_owned(),
        },
        Refusal::TestOperation {
            op: "Abort".to_owned(),
        },
    ] {
        let dir = Scratch::new(&format!(
            "never-kept-description-{:?}",
            std::mem::discriminant(&refusal)
        ));
        let model = seed(&dir.0);
        let (_, block) = built(&model, "k7f2qx3m");
        let path = forge_block(
            &dir.0,
            &model,
            Measure::Measured {
                summary: block.summary().unwrap().clone(),
                description: KeptDescription::Refused {
                    op: "Describe".to_owned(),
                    failure: Failure::new(refusal.clone()),
                },
            },
        );
        let next = session(&dir.0);
        let again = published(&next, checked(EXAMPLE));
        assert!(calls(&next).is_empty(), "{refusal:?}: {:?}", calls(&next));
        assert_eq!(measures(&next), 0, "{refusal:?}");
        let describes = next
            .kernel()
            .calls()
            .iter()
            .filter(|call| call.op.name() == "Describe")
            .count();
        // The block (26 elements) described again in one request.
        assert_eq!(describes, 1, "{refusal:?}");
        assert_eq!(
            again.description(&FeatureId::new("k7f2qx3m").unwrap()),
            block.description(),
            "{refusal:?}"
        );
        assert!(matches!(
            decode(&std::fs::read(&path).unwrap()).measure,
            Measure::Measured {
                description: KeptDescription::Described(_),
                ..
            }
        ));
    }
}

#[test]
fn a_kept_refusal_is_worded_by_the_core_that_reads_it() {
    // Kept as the worker said it, a refusal is worded on reading by this core: the entry
    // holds no words of its own (here, of an invalid result: the message names the
    // operation it was for, and the cause is the refusal's).
    let dir = Scratch::new("worded-on-read");
    let model = seed(&dir.0);
    forge_block(
        &dir.0,
        &model,
        refused(Refusal::ResultInvalid {
            operation: Operation::Other,
            edges: Vec::new(),
        }),
    );
    let next = session(&dir.0);
    let again = published(&next, checked(EXAMPLE));
    assert!(next.kernel().calls().is_empty(), "{:?}", calls(&next));
    let drift = again.drift();
    assert_eq!(drift.len(), 1, "{drift:?}");
    assert_eq!(drift[0].code(), ErrorCode::InvalidResult);
    assert_eq!(drift[0].feature(), Some("k7f2qx3m"));
    assert_eq!(
        drift[0].message(),
        "Summarize gave an invalid result, which was refused"
    );
}

#[test]
fn a_kept_refusal_of_a_kind_this_silico_doesnt_know_is_an_entry_that_doesnt_hold_together() {
    // A later Silico's refusal (a variant past this one's last) doesn't parse: the entry is
    // rebuilt, and written over in this one's terms. The same entry with a variant this one
    // knows (a damaged B-rep, by its number) is taken back, kept: so only the variant fails.
    #[derive(Serialize)]
    enum LaterMeasure {
        _Unmeasured,
        _Summary(ShapeSummary),
        Refused { op: String, failure: LaterFailure },
    }
    #[derive(Serialize)]
    struct LaterFailure {
        /// A refusal's variant, by number.
        refusal: u32,
        cause: Option<String>,
    }
    #[derive(Serialize)]
    struct LaterEntry {
        key: [u8; 32],
        brep: Vec<u8>,
        valid: bool,
        history: Option<History>,
        measure: LaterMeasure,
        drafted: Option<Vec<u32>>,
    }
    // The variant number postcard gives a damaged B-rep's refusal (no fields of its own).
    let known = postcard::to_allocvec(&Refusal::BrepCorrupted).unwrap();
    assert_eq!(known.len(), 1);
    for (refusal, taken) in [(10_000, false), (u32::from(known[0]), true)] {
        let dir = Scratch::new(&format!("later-refusal-{refusal}"));
        let model = seed(&dir.0);
        let (key, _) = built(&model, "k7f2qx3m");
        let path = entry_path(&dir.0, &key);
        let entry = decode(&std::fs::read(&path).unwrap());
        let later = LaterEntry {
            key: entry.key,
            brep: entry.brep,
            valid: entry.valid,
            history: entry.history,
            measure: LaterMeasure::Refused {
                op: "Summarize".to_owned(),
                failure: LaterFailure {
                    refusal,
                    cause: None,
                },
            },
            drafted: entry.drafted,
        };
        std::fs::write(&path, encode(&dir.0, &later)).unwrap();
        let next = session(&dir.0);
        let again = published(&next, checked(EXAMPLE));
        if taken {
            assert!(next.kernel().calls().is_empty(), "{:?}", calls(&next));
            assert_eq!(again.drift().len(), 1);
            assert_eq!(again.drift()[0].code(), ErrorCode::InvalidInput);
        } else {
            assert_eq!(calls(&next), ["MakeBox"]);
            assert!(again.drift().is_empty());
            assert!(matches!(
                decode(&std::fs::read(&path).unwrap()).measure,
                Measure::Measured { .. }
            ));
        }
    }
}

#[test]
fn a_kept_summary_no_shape_has_is_measured_again() {
    // Found by break-it (from M2.6): a kept summary was taken back as it was, though the
    // core refuses one no shape has from a worker. A NaN volume gave no fingerprint, and the
    // solid was never measured again.
    let dir = Scratch::new("nan-summary");
    let model = seed(&dir.0);
    let (_, block) = built(&model, "k7f2qx3m");
    let mut summary = block.summary().unwrap().clone();
    summary.volume = f64::NAN;
    let description = block.description().unwrap().clone();
    forge_block(
        &dir.0,
        &model,
        Measure::Measured {
            summary,
            description: KeptDescription::Described(description),
        },
    );
    let next = session(&dir.0);
    let again = published(&next, checked(EXAMPLE));
    assert!(calls(&next).is_empty(), "{:?}", calls(&next));
    assert_eq!(measures(&next), 1);
    assert!(
        again
            .fingerprint(&FeatureId::new("k7f2qx3m").unwrap())
            .is_some()
    );
    // Measured again whole: the kept description goes with the summary no shape has.
    let (_, remeasured) = built(&again, "k7f2qx3m");
    assert_eq!(remeasured.summary(), block.summary());
    assert_eq!(remeasured.description(), block.description());
}

#[test]
fn a_kept_description_no_worker_could_send_is_described_again_its_summary_kept() {
    // As a summary no shape has: a description the core would refuse from a worker (here a
    // face of area -1, its summary sound) isn't taken back from the cache. The summary is
    // sound, so it's kept: the block is described again, in one request (its 26 elements
    // within a batch), not summarized again, and the model holds the kernel's description,
    // not the planted one, which is written over on disk.
    let dir = Scratch::new("bad-description");
    let model = seed(&dir.0);
    let (_, block) = built(&model, "k7f2qx3m");
    let summary = block.summary().unwrap().clone();
    let mut description = block.description().unwrap().clone();
    description.faces[2].area = -1.0;
    let path = forge_block(
        &dir.0,
        &model,
        Measure::Measured {
            summary,
            description: KeptDescription::Described(description),
        },
    );
    let next = session(&dir.0);
    let again = published(&next, checked(EXAMPLE));
    assert!(calls(&next).is_empty(), "{:?}", calls(&next));
    assert_eq!(measures(&next), 0);
    let describes = next
        .kernel()
        .calls()
        .iter()
        .filter(|call| call.op.name() == "Describe")
        .count();
    // The block (26 elements) described again in one request.
    assert_eq!(describes, 1);
    assert!(again.drift().is_empty(), "{:?}", again.drift());
    let (_, remeasured) = built(&again, "k7f2qx3m");
    assert_eq!(remeasured.summary(), block.summary());
    assert_eq!(remeasured.description(), block.description());
    match decode(&std::fs::read(&path).unwrap()).measure {
        Measure::Measured {
            description: KeptDescription::Described(kept),
            ..
        } => assert_eq!(Some(&kept), block.description()),
        _ => panic!("the block's entry isn't written described"),
    }
}

#[test]
fn an_entry_of_the_format_before_is_never_looked_for_and_a_name_of_this_one_holding_it_is_rebuilt()
{
    // Each format's magic is part of every entry's key: an older format's entry for a step
    // ("silico cache 7") lives elsewhere, so this one never reads it. Planted where the format
    // before keeps the block, it's left as it was (the cache's bound evicts it in time), and
    // the block is made and written in this format.
    let dir = Scratch::new("format-before");
    let model = seed(&dir.0);
    let (key, _) = built(&model, "k7f2qx3m");
    let old = entry_path_in(&dir.0, b"silico cache 7\n", &key);
    let new = entry_path(&dir.0, &key);
    assert_ne!(old, new);
    let mut bytes = b"silico cache 7\n".to_vec();
    bytes.extend([7; 32]);
    bytes.extend(b"a payload of the format before");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, &bytes).unwrap();
    std::fs::remove_file(&new).unwrap();
    let next = session(&dir.0);
    let again = published(&next, checked(EXAMPLE));
    assert_eq!(calls(&next), ["MakeBox"]);
    assert_eq!(hole(&again), HOLE);
    assert_eq!(std::fs::read(&old).unwrap(), bytes);
    assert!(std::fs::read(&new).unwrap().starts_with(MAGIC));
    // An entry of this format's name holding the format before's bytes doesn't hold
    // together: rebuilt, and written over in this format.
    let text = std::fs::read(&new).unwrap();
    let text = [b"silico cache 7\n".as_slice(), &text[MAGIC.len()..]].concat();
    std::fs::write(&new, &text).unwrap();
    let third = session(&dir.0);
    published(&third, checked(EXAMPLE));
    assert_eq!(calls(&third), ["MakeBox"]);
    assert!(std::fs::read(&new).unwrap().starts_with(MAGIC));
}
