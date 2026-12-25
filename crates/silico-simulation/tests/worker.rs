//! The worker's own side, with nobody between it and the test: what it refuses, and the
//! directory it removes once the core has gone.

use std::os::unix::net::UnixStream;
use std::path::Path;

use silico_protocol::{Blob, DebugOp, FailureKind, Op, ProgramEnd, Refusal, Reply, SolveDeck};
use silico_simulation::worker::Worker;

use crate::bench::PROGRAM;

/// A worker, and the core's end of its socket.
fn worker() -> (Worker, UnixStream) {
    let (core, socket) = UnixStream::pair().unwrap();
    (Worker::new(&socket).unwrap(), core)
}

fn deck(directory: &Path, text: &str) -> Op {
    Op::SolveDeck(Box::new(SolveDeck {
        deck: Blob::inline(text.as_bytes().to_vec()),
        directory: directory.into(),
        program: PROGRAM.into(),
        files: vec![],
        memory_share: 1.0,
    }))
}

#[test]
fn a_worker_whose_core_goes_after_the_answer_removes_the_directory() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("solve");
    std::fs::create_dir(&directory).unwrap();
    let (mut worker, _core) = worker();
    let Ok(Reply::DeckSolved(solved)) = worker.handle(deck(&directory, "write job.frd x\nexit 2"))
    else {
        panic!("not solved");
    };
    assert_eq!(solved.ended, ProgramEnd::Exited(2));
    // The core's to remove, while there is one.
    assert!(directory.join("job.frd").exists());
    drop(worker);
    assert!(!directory.exists());
}

#[test]
fn a_worker_never_runs_in_nor_removes_a_directory_that_was_not_made_for_it() {
    let root = tempfile::tempdir().unwrap();
    let at = |name: &str| root.path().join(name);
    std::fs::create_dir(at("theirs")).unwrap();
    std::fs::write(at("theirs/letter"), "dear").unwrap();
    std::fs::create_dir(at("empty")).unwrap();
    std::os::unix::fs::symlink(at("empty"), at("link")).unwrap();
    std::fs::write(at("file"), "").unwrap();
    for (name, problem) in [
        ("theirs", "it isn't empty"),
        ("link", "it isn't a directory"),
        ("file", "it isn't a directory"),
        ("missing", "No such file or directory (os error 2)"),
    ] {
        let (mut worker, _core) = worker();
        let failure = worker.handle(deck(&at(name), "exit 0")).unwrap_err();
        assert_eq!(
            failure.refusal,
            Refusal::Internal {
                what: format!("{} isn't a new directory: {problem}", at(name).display())
            }
        );
    }
    assert_eq!(std::fs::read(at("theirs/letter")).unwrap(), b"dear");
    assert!(at("empty").exists() && at("link").exists() && at("file").exists());
}

#[test]
fn a_worker_checks_a_deck_again_and_answers_no_other_workers_operation() {
    let (mut worker, _core) = worker();
    let refused = worker.handle(deck(Path::new("relative"), "")).unwrap_err();
    assert_eq!(refused.refusal.parameter(), Some("directory"));
    let refused = worker.handle(Op::DragEnd).unwrap_err();
    assert_eq!(refused.kind(), FailureKind::UnknownOp);
    let refused = worker.handle(Op::Debug(DebugOp::Abort)).unwrap_err();
    assert!(matches!(refused.refusal, Refusal::TestOperation { .. }));
    let data = Blob::inline(vec![1, 2]);
    assert_eq!(
        worker.handle(Op::Echo { data: data.clone() }),
        Ok(Reply::Echo { data })
    );
}
