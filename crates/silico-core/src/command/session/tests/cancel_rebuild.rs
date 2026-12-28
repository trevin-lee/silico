//! `cancel` naming `rebuild` (decision 34 as amended 2026-10-31, docs/design/m4.1-command-api.md
//! section 6): whatever `status` reports running, `cancel` names by the key `status` reports it
//! under, and a rebuild and the one command waiting on it stop together, whichever is named.
//! Expected values come from that rule and the design's words: what `status` says, the
//! fake kernel's holds and its record of the boxes asked for, the file's bytes, and the
//! design's messages. Where a race decides the outcome (a rebuild's watcher recording what
//! it came to before or after its waiter wakes), the session is driven by hand so each
//! order runs every time.

use super::*;

/// What `cancel` naming `rebuild` answers when it stops one.
const STOPPED: Cancelled = Cancelled {
    command: Cancellable::Rebuild,
    stopped: true,
};

/// A refused cancel's one error, as its message and candidates: `invalid_input`, naming
/// `command`, as every refused cancel is.
fn refused(response: Response<Cancelled>) -> (String, Vec<String>) {
    let problems = response.result.unwrap_err();
    assert_eq!(problems.total(), 1);
    let error = &problems.errors()[0];
    assert_eq!(
        (error.code(), error.parameter(), error.suggestion()),
        (
            ErrorCode::InvalidInput,
            Some("command"),
            Some("cancel names the command it means; read status to see what's running")
        )
    );
    (error.message().to_owned(), error.candidates().to_vec())
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

fn status(f: &Fixture) -> Status {
    f.sessions.status(&f.id).result.unwrap()
}

/// The session's revision, as `status` gives it.
fn revision(f: &Fixture) -> Revision {
    f.sessions.status(&f.id).session.unwrap().revision
}

/// Waits until every rebuild's watcher has ended, so what each came to is recorded.
fn watchers_ended(f: &Fixture) {
    let session = f.session();
    ended(|| all_ended(&lock(&session.rebuilds).watchers));
}

fn is_longer_box(op: &Op) -> bool {
    matches!(op, Op::MakePrimitive(Primitive::Box { dx, .. }) if *dx > 40.5)
}

/// The block's length set to 41, against revision `at`.
fn longer_by_field(f: &Fixture, at: Revision) -> Running<FieldSet> {
    f.sessions.set_field(
        &f.id,
        at,
        id("k7f2qx3m"),
        "length".to_owned(),
        crate::document::json::read(b"41").unwrap(),
    )
}

/// Waits, without polling, until the rebuild `progress` counts has ended.
fn until_ended(progress: &crate::recompute::StepCounter) {
    let mut seen = 0;
    loop {
        let (count, changes) = progress.changed_since(seen);
        if count.ended {
            return;
        }
        seen = changes;
    }
}

/// `gate` shut: what reaches it says so on the first end, and waits for a word on the
/// second.
fn shut(gate: &Gate) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
    let (started, was_started) = mpsc::channel();
    let (through, wait) = mpsc::channel();
    gate.shut(started, wait);
    (was_started, through)
}

/// The published read the app makes each frame, refused with `message`, nothing published.
fn frame_refused(f: &Fixture, message: &str) {
    let refused = f.sessions.published(&f.id).result.unwrap_err();
    assert_eq!(refused.errors()[0].message(), message);
}

#[test]
fn a_rebuild_a_published_read_started_stops_by_name_and_no_frame_starts_it_again() {
    let f = opened(BOX);
    let hold = f.kernel.hold(is_box);
    // The app's frame: nothing published, but the revision's rebuild started, its box held.
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    // Nothing waits on it: no command running, no read, the rebuild running.
    let before = status(&f);
    assert_eq!(
        (
            before.running,
            before.reads,
            before.rebuild.revision,
            before.rebuild.state
        ),
        (None, vec![], Revision::OPENED, RebuildState::Running)
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    // Its box let go by the stop, never by the test; and once its watcher has recorded what
    // it came to, it's still `stopped`.
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    watchers_ended(&f);
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    // The next frame doesn't start it again: the box asked for once.
    frame_refused(
        &f,
        "session s1 has published no model yet: its rebuild was cancelled",
    );
    assert_eq!(f.made(is_box), 1);
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    // A check of the current model does, and answers.
    hold.release();
    let checked = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false })
        .wait();
    assert!(checked.result.unwrap().problems.is_empty());
    assert_eq!(f.made(is_box), 2);
    assert_eq!(status(&f).rebuild.state, RebuildState::Done);
}

#[test]
fn a_published_read_that_meets_a_newer_revisions_stop_leaves_it_stopped() {
    // A read of revision 2, which nothing has built, meets revision 3's rebuild started by a
    // check and stopped by its cancel. With the stop between the read's look at the session
    // and its look at the rebuilds, it started revision 2's rebuild, and the stop was lost
    // with it: the app's next frame then started revision 3's again (#857).
    let f = opened(BOX);
    assert_eq!(check_current(&f), Revision::OPENED);
    f.begin();
    assert_eq!(f.edit(SPHERE), Revision(2));
    let _hold = f.kernel.hold(is_longer_box);
    let answer = read_as_the_session_moves_on(&f, || {
        // Revision 2's rebuild, if the read has started it, over and recorded: the box below
        // is the only request running.
        let watchers = std::mem::replace(&mut lock(&f.session().rebuilds).watchers, Threads::new());
        watchers.join();
        assert_eq!(
            f.edit(&BOX.replace("\"length\": 40", "\"length\": 41")),
            Revision(3)
        );
        let check = f
            .sessions
            .check(&f.id, CheckModel::Current { fresh: false });
        assert!(f.kernel.wait_running(1, WAIT));
        assert_eq!(
            f.sessions
                .cancel(&f.id, Cancellable::Rebuild)
                .result
                .unwrap(),
            STOPPED
        );
        assert_eq!(
            check.wait().result.unwrap_err().errors(),
            [cancelled("check")]
        );
    });
    assert_eq!(
        read_of(answer),
        (Revision(2), Revision::OPENED, "k7f2qx3m".to_owned())
    );
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    // A frame since doesn't start it again.
    f.sessions.published(&f.id).result.unwrap();
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    assert_eq!(f.made(is_longer_box), 1);
}

#[test]
fn a_check_waiting_on_the_rebuild_cancel_names_answers_cancelled() {
    let f = opened(BOX);
    let _hold = f.kernel.hold(is_box);
    let check = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false });
    assert!(f.kernel.wait_running(1, WAIT));
    let before = status(&f);
    assert_eq!(
        (before.running, before.rebuild.state),
        (
            Some(RunningCommand::Command(SessionCommand::Check)),
            RebuildState::Running
        )
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    // As if it had been named.
    let answered = check.wait();
    assert_eq!(answered.result.unwrap_err().errors(), [cancelled("check")]);
    assert_eq!(answered.model, None);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    watchers_ended(&f);
    assert_eq!(f.made(is_box), 1);
    let after = status(&f);
    assert_eq!(
        (after.running, after.rebuild.state),
        (None, RebuildState::Stopped)
    );
}

#[test]
fn a_commit_waiting_on_the_rebuild_cancel_names_leaves_no_trace_and_the_transaction_open() {
    let f = opened(BOX);
    f.begin();
    // Inside the transaction an edit starts no rebuild.
    let edited = longer_by_field(&f, Revision::OPENED).wait();
    assert_eq!(edited.result.unwrap().commit, None);
    let two = Revision::OPENED.next().unwrap();
    let hold = f.kernel.hold(is_box);
    let commit = f.sessions.commit(&f.id);
    assert!(f.kernel.wait_running(1, WAIT));
    let before = status(&f);
    assert_eq!(
        (
            before.running,
            before.rebuild.revision,
            before.rebuild.state
        ),
        (
            Some(RunningCommand::Command(SessionCommand::Commit)),
            two,
            RebuildState::Running
        )
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    let answered = commit.wait();
    assert_eq!(answered.result.unwrap_err().errors(), [cancelled("commit")]);
    assert!(answered.session.unwrap().transaction);
    // Nothing written: the file as it was, the transaction open at the edit's revision.
    assert_eq!(f.file(), BOX);
    let after = status(&f);
    assert_eq!(
        after.transaction.map(|open| open.base),
        Some(Revision::OPENED)
    );
    assert_eq!(revision(&f), two);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(f.made(is_box), 1);
    // The next commit starts it again, and saves.
    hold.release();
    let committed = f.sessions.commit(&f.id).wait();
    assert!(committed.result.unwrap().written);
    assert!(f.file().contains("\"length\": 41"), "{}", f.file());
    assert_eq!(f.made(is_box), 2);
}

#[test]
fn an_edit_outside_a_transaction_waiting_on_its_candidate_cancel_names_answers_cancelled() {
    let f = opened(BOX);
    // Revision 1 built first, so its own state is `done`.
    let checked = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false })
        .wait();
    assert!(checked.result.unwrap().problems.is_empty());
    let _hold = f.kernel.hold(is_longer_box);
    let edit = longer_by_field(&f, Revision::OPENED);
    assert!(f.kernel.wait_running(1, WAIT));
    // Its candidate's rebuild is the session's revision's running, as status says.
    let before = status(&f);
    assert_eq!(
        (
            before.running,
            before.rebuild.revision,
            before.rebuild.state
        ),
        (
            Some(RunningCommand::Command(SessionCommand::SetField)),
            Revision::OPENED,
            RebuildState::Running
        )
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    let answered = edit.wait();
    assert_eq!(
        answered.result.unwrap_err().errors(),
        [cancelled("set_field")]
    );
    assert_eq!(answered.session.unwrap().revision, Revision::OPENED);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped candidate's box still runs"
    );
    watchers_ended(&f);
    // Never started again: the longer box asked for once. Revision 1 and its own state.
    assert_eq!(f.made(is_longer_box), 1);
    assert_eq!(f.file(), BOX);
    let after = status(&f);
    assert_eq!(
        (
            after.running,
            after.rebuild.revision,
            after.rebuild.state,
            revision(&f)
        ),
        (None, Revision::OPENED, RebuildState::Done, Revision::OPENED)
    );
}

#[test]
fn a_cancelled_commits_candidate_still_counting_shows_no_progress_beside_the_revisions_state() {
    // #423: an edit outside a transaction, its candidate held at the longer box past its
    // supersede (as the pool lets a running request go on for its grace), so its count runs
    // on after the stop. Stopped either way (`cancel` naming the rebuild, or the edit), the
    // candidate is no longer revision 1's rebuild: `status` gives revision 1's own `done`
    // with no progress beside it, while the candidate's count still runs and once it ends.
    // While the candidate runs, its progress is the revision's, as before.
    for named in [
        Cancellable::Rebuild,
        Cancellable::from(SessionCommand::SetField),
    ] {
        let f = opened(BOX);
        f.sessions
            .check(&f.id, CheckModel::Current { fresh: false })
            .wait()
            .result
            .unwrap();
        let hold = f.kernel.hold_past_supersede(is_longer_box);
        let edit = longer_by_field(&f, Revision::OPENED);
        assert!(f.kernel.wait_running(1, WAIT));
        // While it runs: revision 1's rebuild running, the candidate's count its progress (one
        // box, one step, held: none done, the box's running).
        assert_eq!(
            clockless_rebuild(status(&f).rebuild),
            Rebuild {
                revision: Revision::OPENED,
                state: RebuildState::Running,
                progress: Some(Progress {
                    done: 0,
                    steps: 1,
                    running: Some("k7f2qx3m box".to_owned()),
                    features: states(&[("k7f2qx3m", StepState::Running)]),
                    elapsed: Duration::ZERO,
                }),
            },
            "{named:?}"
        );
        let counter = f.session().newest.counter().unwrap();
        assert!(
            f.sessions.cancel(&f.id, named).result.unwrap().stopped,
            "{named:?}"
        );
        assert_eq!(
            edit.wait().result.unwrap_err().errors(),
            [cancelled("set_field")],
            "{named:?}"
        );
        // The candidate's count still runs: its box is held past the stop. (Forgotten by the
        // session as its commit was refused: read from what was taken while it ran.)
        assert!(!counter.now().ended, "{named:?}");
        assert!(f.session().newest.counter().is_none(), "{named:?}");
        let stopped = status(&f);
        assert_eq!(
            (
                stopped.rebuild.revision,
                stopped.rebuild.state,
                stopped.rebuild.progress
            ),
            (Revision::OPENED, RebuildState::Done, None),
            "{named:?}"
        );
        hold.release();
        until_ended(&counter);
        let ended = status(&f);
        assert_eq!(
            (
                ended.rebuild.revision,
                ended.rebuild.state,
                ended.rebuild.progress
            ),
            (Revision::OPENED, RebuildState::Done, None),
            "{named:?}"
        );
        assert_eq!(f.file(), BOX);
        // An edit in a transaction gives revision 2, the revision the cancelled save would
        // have given, and starts no rebuild (a transaction's waits for a read): nothing of
        // the candidate is revision 2's.
        f.begin();
        let edited = longer_by_field(&f, Revision::OPENED).wait();
        assert_eq!(
            edited.session.unwrap().revision,
            Revision::from_number(2).unwrap()
        );
        let next = status(&f);
        assert_eq!(
            (
                next.rebuild.revision,
                next.rebuild.state,
                next.rebuild.progress
            ),
            (Revision::from_number(2).unwrap(), RebuildState::Idle, None),
            "{named:?}"
        );
    }
}

#[test]
fn a_cancel_of_a_rebuild_none_running_or_of_a_command_with_only_the_rebuild_is_refused() {
    let f = opened(BOX);
    // Nothing running at all.
    assert_eq!(
        refused(f.sessions.cancel(&f.id, Cancellable::Rebuild)),
        ("no rebuild is running in session s1".to_owned(), vec![])
    );
    // Only the rebuild a published read started: a cancel of `check` names it.
    let hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    assert_eq!(
        refused(f.sessions.cancel(&f.id, SessionCommand::Check)),
        (
            "no check is running in session s1: rebuild is".to_owned(),
            names(&["rebuild"])
        )
    );
    // Let through, it publishes: a cancel that comes then is refused, naming nothing.
    hold.release();
    let checked = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false })
        .wait();
    assert!(checked.result.unwrap().problems.is_empty());
    assert_eq!(f.made(is_box), 1);
    assert_eq!(status(&f).rebuild.state, RebuildState::Done);
    assert_eq!(
        refused(f.sessions.cancel(&f.id, Cancellable::Rebuild)),
        ("no rebuild is running in session s1".to_owned(), vec![])
    );
}

#[test]
fn a_cancel_of_the_rebuild_while_a_command_runs_with_none_is_refused_naming_the_command() {
    // `text` held as it starts, no rebuild running: refused, naming `text`. Then, a
    // published read's rebuild running beside it: both, as status lists them, the queued
    // command first.
    let f = opened(BOX);
    let (started, was_started) = mpsc::channel();
    let (through, wait) = mpsc::channel();
    f.session().gate.shut(started, wait);
    let text = f.sessions.text(&f.id, None);
    was_started.recv_timeout(WAIT).unwrap();
    assert_eq!(
        refused(f.sessions.cancel(&f.id, Cancellable::Rebuild)),
        (
            "no rebuild is running in session s1: text is".to_owned(),
            names(&["text"])
        )
    );
    let _hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    assert_eq!(
        refused(f.sessions.cancel(&f.id, SessionCommand::Check)),
        (
            "no check is running in session s1: text, rebuild are".to_owned(),
            names(&["text", "rebuild"])
        )
    );
    // The rebuild stops; `text`, which waits on nothing, is left alone and answers.
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    through.send(()).unwrap();
    assert_eq!(text.wait().result.unwrap().text, BOX);
}

#[test]
fn a_published_distance_held_in_the_kernel_survives_a_cancel_of_the_rebuild_and_answers() {
    let f = opened(BOX);
    let faces = || {
        [
            "k7f2qx3m.box.Face1".to_owned(),
            "k7f2qx3m.box.Face2".to_owned(),
        ]
    };
    let checked = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false })
        .wait();
    assert!(checked.result.unwrap().problems.is_empty());
    // What the fake measures for the pair, unheld: the answer the held read must give.
    let measured = f
        .sessions
        .distance(&f.id, ModelChoice::Published, faces(), None)
        .wait()
        .result
        .unwrap();
    // Revision 2, inside a transaction: no rebuild yet, and nothing running in the kernel.
    f.begin();
    longer_by_field(&f, Revision::OPENED).wait().result.unwrap();
    assert!(f.kernel.wait_idle(WAIT));
    // Both held before the read is sent: a published read starts the revision's rebuild
    // as it starts (decision 13), so the distance's own read starts revision 2's, and a
    // request is held only if its hold exists when the request starts.
    let measuring = f.kernel.hold(|op| op.name() == "Distance");
    let _boxes = f.kernel.hold(is_box);
    let distance = f
        .sessions
        .distance(&f.id, ModelChoice::Published, faces(), None);
    // The distance and revision 2's box, each held: the two requests there are.
    assert!(f.kernel.wait_running(2, WAIT));
    assert_eq!(lock(&f.session().rebuilds).last_number, 2);
    // The app's frame finds that rebuild running, starts none, and answers revision 1's.
    let frame = f.sessions.published(&f.id).result.unwrap();
    assert_eq!(frame.revision, Revision::OPENED);
    assert_eq!(lock(&f.session().rebuilds).last_number, 2);
    let before = status(&f);
    assert_eq!(
        (
            before.running,
            before.reads,
            before.rebuild.revision,
            before.rebuild.state
        ),
        (
            None,
            vec![ReadCommand::Distance],
            Revision::OPENED.next().unwrap(),
            RebuildState::Running
        )
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    // The read, on a kernel client of its own, is left alone: let through, it answers.
    measuring.release();
    let answered = distance.wait();
    assert_eq!(answered.model.unwrap().revision, Revision::OPENED);
    assert_eq!(answered.result.unwrap(), measured);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    let after = status(&f);
    assert_eq!(
        (after.reads, after.rebuild.state),
        (vec![], RebuildState::Stopped)
    );
    // The box of revision 2 asked for once, the box of revision 1 once before it.
    assert_eq!(f.made(is_longer_box), 1);
    assert_eq!(f.made(is_box), 2);
}

#[test]
fn the_designs_refusal_is_a_cancel_of_check_while_an_edit_runs_before_its_rebuild_starts() {
    // The design's example (section 7), byte for byte: `set_field` held as it starts, so no
    // rebuild runs, and status reports the edit alone.
    let f = opened(BOX);
    let (started, was_started) = mpsc::channel();
    let (through, wait) = mpsc::channel();
    f.session().gate.shut(started, wait);
    let edit = longer_by_field(&f, Revision::OPENED);
    was_started.recv_timeout(WAIT).unwrap();
    let before = status(&f);
    assert_eq!(
        (before.running, before.rebuild.state),
        (
            Some(RunningCommand::Command(SessionCommand::SetField)),
            RebuildState::Idle
        )
    );
    let refused = f
        .sessions
        .cancel(&f.id, SessionCommand::Check)
        .result
        .unwrap_err();
    assert_eq!(refused.total(), 1);
    let text = crate::command::wire::write(
        &crate::command::wire::ToWire::to_wire(&refused.errors()[0]),
        crate::command::wire::Layout::Canonical,
    )
    .unwrap()
        + "\n";
    let designed = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/contract/commands/examples/cancel/refused-not-running.json"),
    )
    .unwrap();
    assert_eq!(text, designed);
    // Stopped before it did anything.
    assert!(
        f.sessions
            .cancel(&f.id, SessionCommand::SetField)
            .result
            .unwrap()
            .stopped
    );
    through.send(()).unwrap();
    assert_eq!(
        edit.wait().result.unwrap_err().errors(),
        [cancelled("set_field")]
    );
    assert_eq!(f.file(), BOX);
}

#[test]
fn a_client_names_the_rebuild_by_its_word_and_reads_the_answer_as_the_decision_writes_it() {
    // Through `call`, as MCP's server sends it: the request's text, the envelope's.
    let f = opened(BOX);
    let cancel = |text: &str| {
        let crate::command::Call::Running(calling) = f.sessions.call("cancel", text) else {
            panic!("cancel is a command");
        };
        calling.wait()
    };
    let request = r#"{"session": "s1", "command": "rebuild"}"#;
    let refused = cancel(request);
    assert!(!refused.ok);
    assert!(
        refused
            .text
            .contains(r#""message": "no rebuild is running in session s1""#),
        "{}",
        refused.text
    );
    let _hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    let stopped = cancel(request);
    assert!(stopped.ok, "{}", stopped.text);
    assert!(
        stopped
            .text
            .contains(r#""result": {"command": "rebuild", "stopped": true}"#),
        "{}",
        stopped.text
    );
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
}

#[test]
fn the_command_queued_behind_a_stopped_waiter_starts_the_rebuild_again_and_answers() {
    // Nothing of the stop reaches the commands queued behind the one waiting: the next that
    // needs the current model starts the rebuild again, and a second cancel, with nothing
    // running, is refused.
    let f = opened(BOX);
    let hold = f.kernel.hold(is_box);
    let check = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false });
    assert!(f.kernel.wait_running(1, WAIT));
    // The check is past the gate, waiting: the elements read, queued behind it, is held at
    // the gate as it starts.
    let (was_started, through) = shut(&f.session().gate);
    let listed = f
        .sessions
        .elements(&f.id, ModelChoice::Current, None, None, 10);
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    assert_eq!(
        check.wait().result.unwrap_err().errors(),
        [cancelled("check")]
    );
    was_started.recv_timeout(WAIT).unwrap();
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    // Let through, the elements read starts its own rebuild, its box held again.
    through.send(()).unwrap();
    assert!(f.kernel.wait_running(1, WAIT));
    assert_eq!(status(&f).rebuild.state, RebuildState::Running);
    hold.release();
    let answered = listed.wait();
    assert_eq!(answered.model.unwrap().revision, Revision::OPENED);
    assert!(answered.result.is_ok());
    assert_eq!(f.made(is_box), 2);
    assert_eq!(status(&f).rebuild.state, RebuildState::Done);
    assert_eq!(
        refused(f.sessions.cancel(&f.id, Cancellable::Rebuild)),
        ("no rebuild is running in session s1".to_owned(), vec![])
    );
}

#[test]
fn an_older_revisions_rebuild_status_doesnt_report_is_not_the_rebuild_cancel_names() {
    // The rule is what status reports: revision 1's rebuild runs (a frame started it, its
    // box held), then an edit inside a transaction makes revision 2, whose rebuild nothing
    // has started. Status reports revision 2's, `none`, so a cancel of the rebuild is
    // refused; the next frame starts revision 2's, which supersedes revision 1's, and that
    // one is the rebuild running.
    let f = opened(BOX);
    let _hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    f.begin();
    longer_by_field(&f, Revision::OPENED).wait().result.unwrap();
    let two = Revision::OPENED.next().unwrap();
    let before = status(&f);
    assert_eq!(
        (before.rebuild.revision, before.rebuild.state),
        (two, RebuildState::Idle)
    );
    assert_eq!(
        refused(f.sessions.cancel(&f.id, Cancellable::Rebuild)),
        ("no rebuild is running in session s1".to_owned(), vec![])
    );
    frame_refused(&f, "session s1 has published no model yet");
    assert_eq!(status(&f).rebuild.state, RebuildState::Running);
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    assert!(
        f.kernel.wait_idle(WAIT),
        "a stopped rebuild's box still runs"
    );
    let after = status(&f);
    assert_eq!(
        (after.rebuild.revision, after.rebuild.state),
        (two, RebuildState::Stopped)
    );
}

// ---- Races, each order run by hand ----

/// Revision 1's rebuild started on `session`'s engine, as `start_unless_newer` starts it,
/// but with no thread watching it: the test says when it's recorded ([`watch`]).
fn started_unwatched(
    session: &Arc<Session<FakeClient>>,
    text: &str,
) -> (Label, crate::recompute::Run) {
    let mut rebuilds = lock(&session.rebuilds);
    let label = rebuilds.numbered(Label::new(Revision::OPENED, Reached::default()));
    let run = rebuilds
        .engine
        .begin(checked(text), crate::recompute::Reads::Kept);
    rebuilds.running = Some(label.clone());
    (label, run)
}

#[test]
fn a_rebuild_stopped_after_its_engine_published_but_before_its_watcher_recorded_publishes_nothing()
{
    // The cancel finds it running (its watcher hasn't recorded), so it says `stopped`; its
    // engine had published. Recorded after, its model must not make it `done`: the cancel
    // said it stopped, and status, and a published read, must agree.
    let kernel = FakeKernel::new(2).unwrap();
    let (session, _jobs) = session(&kernel);
    let (label, run) = started_unwatched(&session, BOX);
    until_ended(&run.progress());
    assert!(lock(&session.rebuilds).stop_running(Revision::OPENED, true, None));
    watch(&Arc::downgrade(&session), &label, run);
    let rebuilds = lock(&session.rebuilds);
    assert_eq!(
        rebuilds.state(Revision::OPENED).state,
        RebuildState::Stopped
    );
    assert!(rebuilds.published.is_none());
}

#[test]
fn a_waiter_whose_rebuild_was_stopped_and_recorded_before_it_woke_answers_cancelled_never_starting_it_again()
 {
    // A check of the current model waits on revision 1's rebuild, its box held. The cancel
    // stops it under the lock but tells no one; the watcher records the end and tells the
    // waiter, who wakes to find no rebuild running and none failed: it must answer
    // `cancelled`, not start the rebuild again (which would undo the stop silently).
    let kernel = FakeKernel::new(2).unwrap();
    let (session, _jobs) = session(&kernel);
    let hold = kernel.hold(is_box);
    let (said, answered) = mpsc::channel();
    let waiter = {
        let session = Arc::clone(&session);
        std::thread::spawn(move || {
            let stop = Ticket::new(SessionCommand::Check);
            let model = session.model(&stop, Revision::OPENED, &checked(BOX), &Reached::default());
            let _ = said.send(model.map(|_| ()));
        })
    };
    assert!(kernel.wait_running(1, WAIT));
    // Taken once the waiter waits: it holds the lock from the start until its wait.
    assert!(lock(&session.rebuilds).stop_running(Revision::OPENED, true, None));
    let answer = answered.recv_timeout(WAIT).unwrap();
    assert_eq!(answer.unwrap_err().errors(), [cancelled("check")]);
    waiter.join().unwrap();
    assert!(
        kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(
        kernel
            .calls()
            .iter()
            .filter(|call| is_box(&call.op))
            .count(),
        1
    );
    assert_eq!(
        lock(&session.rebuilds).state(Revision::OPENED).state,
        RebuildState::Stopped
    );
    drop(hold);
}

#[test]
fn an_edits_candidate_stopped_and_recorded_before_its_commit_woke_answers_cancelled_never_starting_it_again()
 {
    // As above, for an edit outside a transaction: its candidate's outcome, superseded, is
    // taken before the commit wakes to look for a stop, so it must pass through the stop
    // before it's matched, or the candidate starts again.
    let kernel = FakeKernel::new(2).unwrap();
    let (session, _jobs) = session(&kernel);
    let hold = kernel.hold(is_box);
    let (said, answered) = mpsc::channel();
    let committing = {
        let session = Arc::clone(&session);
        std::thread::spawn(move || {
            let stop = Ticket::new(SessionCommand::SetField);
            let longer = BOX.replace("\"length\": 40", "\"length\": 41");
            let model =
                session.candidate_model(&stop, Revision::OPENED.next().unwrap(), &checked(&longer));
            let _ = said.send(model.map(|_| ()));
        })
    };
    assert!(kernel.wait_running(1, WAIT));
    // The candidate counts as the session's revision's rebuild running.
    assert!(lock(&session.rebuilds).stop_running(Revision::OPENED, true, None));
    let answer = answered.recv_timeout(WAIT).unwrap();
    assert_eq!(answer.unwrap_err().errors(), [cancelled("set_field")]);
    committing.join().unwrap();
    assert!(
        kernel.wait_idle(WAIT),
        "the stopped candidate's box still runs"
    );
    assert_eq!(
        kernel
            .calls()
            .iter()
            .filter(|call| is_box(&call.op))
            .count(),
        1
    );
    drop(hold);
}

#[test]
fn a_cancel_of_the_rebuild_after_a_newer_one_superseded_it_stops_the_newer_one() {
    // A fresh check supersedes the rebuild a published read started; the cancel stops the
    // one running then, the fresh check's, and the check answers `cancelled`. The one it
    // superseded, recorded late, never hides the stop.
    let f = opened(BOX);
    let _hold = f.kernel.hold(is_box);
    // Each rebuild's watcher says it's there as it starts, then waits: so the second word is
    // the fresh check's, started once the frame's is running.
    let (watching, through) = shut(&f.session().watching);
    frame_refused(&f, "session s1 has published no model yet");
    watching.recv_timeout(WAIT).unwrap();
    let fresh = f.sessions.check(&f.id, CheckModel::Current { fresh: true });
    watching.recv_timeout(WAIT).unwrap();
    assert_eq!(lock(&f.session().rebuilds).last_number, 2);
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    assert_eq!(
        fresh.wait().result.unwrap_err().errors(),
        [cancelled("check")]
    );
    through.send(()).unwrap();
    through.send(()).unwrap();
    assert!(
        f.kernel.wait_idle(WAIT),
        "a stopped rebuild's box still runs"
    );
    watchers_ended(&f);
    // Neither started again: two rebuilds in all.
    assert_eq!(lock(&f.session().rebuilds).last_number, 2);
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    frame_refused(
        &f,
        "session s1 has published no model yet: its rebuild was cancelled",
    );
}

// ---- Round 1's findings ----

#[test]
fn a_check_running_but_not_yet_waiting_when_the_rebuild_is_cancelled_answers_cancelled() {
    // A published read's rebuild runs, its box held; a check is the queued command running,
    // held as it starts, before it asks for a model. The cancel stops the rebuild; let
    // through, the check answers `cancelled`, never starting the rebuild again.
    let f = opened(BOX);
    let hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    let (was_started, through) = shut(&f.session().gate);
    let check = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false });
    was_started.recv_timeout(WAIT).unwrap();
    assert_eq!(
        status(&f).running,
        Some(RunningCommand::Command(SessionCommand::Check))
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    through.send(()).unwrap();
    let Ok(answered) = check.wait_timeout(WAIT) else {
        panic!("the check started the stopped rebuild again");
    };
    assert_eq!(answered.result.unwrap_err().errors(), [cancelled("check")]);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(f.made(is_box), 1);
    assert_eq!(lock(&f.session().rebuilds).last_number, 1);
    assert_eq!(status(&f).rebuild.state, RebuildState::Stopped);
    drop(hold);
}

#[test]
fn a_commit_running_but_not_yet_waiting_when_the_rebuild_is_cancelled_leaves_no_trace() {
    // As above, a commit inside a transaction: revision 2's rebuild started by a frame, the
    // commit held as it starts.
    let f = opened(BOX);
    f.begin();
    longer_by_field(&f, Revision::OPENED).wait().result.unwrap();
    let two = Revision::OPENED.next().unwrap();
    let hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    let (was_started, through) = shut(&f.session().gate);
    let commit = f.sessions.commit(&f.id);
    was_started.recv_timeout(WAIT).unwrap();
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    through.send(()).unwrap();
    let Ok(answered) = commit.wait_timeout(WAIT) else {
        panic!("the commit started the stopped rebuild again");
    };
    assert_eq!(answered.result.unwrap_err().errors(), [cancelled("commit")]);
    assert!(answered.session.unwrap().transaction);
    assert_eq!(f.file(), BOX);
    assert_eq!(revision(&f), two);
    assert_eq!(
        status(&f).transaction.map(|open| open.base),
        Some(Revision::OPENED)
    );
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(f.made(is_box), 1);
    drop(hold);
}

#[test]
fn an_edits_candidate_stopped_after_its_engine_published_answers_cancelled() {
    // The candidate's engine has published; its watcher, held, hasn't recorded it. Stopped
    // then, its outcome, a model, is recorded once the watcher is let through: the commit
    // must take it as stopped, not return it.
    let kernel = FakeKernel::new(2).unwrap();
    let (session, _jobs) = session(&kernel);
    let (watching, through) = shut(&session.watching);
    let (said, answered) = mpsc::channel();
    let committing = {
        let session = Arc::clone(&session);
        std::thread::spawn(move || {
            let stop = Ticket::new(SessionCommand::SetField);
            let longer = BOX.replace("\"length\": 40", "\"length\": 41");
            let model =
                session.candidate_model(&stop, Revision::OPENED.next().unwrap(), &checked(&longer));
            let _ = said.send(model.map(|_| ()));
        })
    };
    watching.recv_timeout(WAIT).unwrap();
    until_ended(&session.newest.counter().unwrap());
    assert!(lock(&session.rebuilds).stop_running(Revision::OPENED, true, None));
    through.send(()).unwrap();
    let answer = answered.recv_timeout(WAIT).unwrap();
    assert_eq!(answer.unwrap_err().errors(), [cancelled("set_field")]);
    committing.join().unwrap();
    // Never started again.
    assert_eq!(lock(&session.rebuilds).last_number, 1);
}

#[test]
fn an_edit_whose_candidate_is_cancelled_after_its_engine_published_saves_nothing() {
    // The same through the sessions: the edit's candidate built, its watcher held, then the
    // rebuild cancelled by name. The edit answers `cancelled` and the file is as it was.
    let f = opened(BOX);
    let (watching, through) = shut(&f.session().watching);
    let edit = longer_by_field(&f, Revision::OPENED);
    watching.recv_timeout(WAIT).unwrap();
    until_ended(&f.session().newest.counter().unwrap());
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    through.send(()).unwrap();
    let answered = edit.wait();
    assert_eq!(
        answered.result.unwrap_err().errors(),
        [cancelled("set_field")]
    );
    assert_eq!(answered.session.unwrap().revision, Revision::OPENED);
    assert_eq!(f.file(), BOX);
    assert_eq!(lock(&f.session().rebuilds).last_number, 1);
}

#[test]
fn a_candidate_rebuilding_for_a_document_the_gate_refused_is_reported_running_and_stops_by_name() {
    // The session holds a document the gate refuses; a valid text replaces it outside a
    // transaction, its candidate's box held. Status reports the candidate running, whatever
    // the held document is, and cancel names it.
    let f = opened(FLAT);
    let _hold = f.kernel.hold(is_box);
    let replaced = f
        .sessions
        .replace_text(&f.id, Revision::OPENED, BOX.to_owned());
    assert!(f.kernel.wait_running(1, WAIT));
    let before = status(&f);
    assert!(!before.gated);
    // One box, one step, held: none done, the box's running.
    assert_eq!(
        (before.running, clockless_rebuild(before.rebuild)),
        (
            Some(RunningCommand::Command(SessionCommand::ReplaceText)),
            Rebuild {
                revision: Revision::OPENED,
                state: RebuildState::Running,
                progress: Some(Progress {
                    done: 0,
                    steps: 1,
                    running: Some("k7f2qx3m box".to_owned()),
                    features: states(&[("k7f2qx3m", StepState::Running)]),
                    elapsed: Duration::ZERO,
                }),
            }
        )
    );
    assert_eq!(
        refused(f.sessions.cancel(&f.id, SessionCommand::Check)),
        (
            "no check is running in session s1: replace_text, rebuild are".to_owned(),
            names(&["replace_text", "rebuild"])
        )
    );
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    assert_eq!(
        replaced.wait().result.unwrap_err().errors(),
        [cancelled("replace_text")]
    );
    assert_eq!(f.file(), FLAT);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped candidate's box still runs"
    );
    let after = status(&f);
    assert_eq!(
        (after.running, after.rebuild.state),
        (None, RebuildState::Idle)
    );
}

#[test]
fn a_cancel_of_the_rebuild_wakes_the_command_waiting_before_its_watcher_records_anything() {
    // The watcher held before its first look, so it records nothing and tells no one: only
    // the cancel can wake the check waiting on the rebuild.
    let f = opened(BOX);
    let (watching, through) = shut(&f.session().watching);
    let _hold = f.kernel.hold(is_box);
    let check = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false });
    watching.recv_timeout(WAIT).unwrap();
    assert!(f.kernel.wait_running(1, WAIT));
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    let Ok(answered) = check.wait_timeout(WAIT) else {
        panic!("the cancel never woke the check");
    };
    assert_eq!(answered.result.unwrap_err().errors(), [cancelled("check")]);
    through.send(()).unwrap();
}

#[test]
fn a_cancel_of_the_rebuild_wakes_the_client() {
    // Revision 1's rebuild started by hand, with no thread watching it and no read or
    // command running: nothing but the cancel itself can wake the client.
    let f = opened(BOX);
    // The first disk comparison ended, so none wakes the client meanwhile.
    disk_reaches(&f, Disk::Unchanged);
    let _hold = f.kernel.hold(is_box);
    let (_label, run) = started_unwatched(&f.session(), BOX);
    assert!(f.kernel.wait_running(1, WAIT));
    let woken = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    {
        let woken = Arc::clone(&woken);
        f.sessions.on_change(move || {
            woken.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
    }
    assert_eq!(woken.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    assert!(woken.load(std::sync::atomic::Ordering::SeqCst) >= 1);
    drop(run);
}

#[test]
fn an_edit_outside_a_transaction_running_when_the_rebuild_is_cancelled_answers_cancelled() {
    // A frame's rebuild of revision 1 runs, its box held; `set_field`, outside a
    // transaction, is the queued command running, held as it starts. The cancel stops the
    // rebuild; let through, the edit asks for its candidate's model and answers
    // `cancelled`, building nothing: the file and the revision as they were.
    let f = opened(BOX);
    let hold = f.kernel.hold(is_box);
    frame_refused(&f, "session s1 has published no model yet");
    assert!(f.kernel.wait_running(1, WAIT));
    let (was_started, through) = shut(&f.session().gate);
    let edit = longer_by_field(&f, Revision::OPENED);
    was_started.recv_timeout(WAIT).unwrap();
    assert_eq!(
        f.sessions
            .cancel(&f.id, Cancellable::Rebuild)
            .result
            .unwrap(),
        STOPPED
    );
    through.send(()).unwrap();
    let Ok(answered) = edit.wait_timeout(WAIT) else {
        panic!("the edit's candidate was held: it rebuilt after the stop");
    };
    assert_eq!(
        answered.result.unwrap_err().errors(),
        [cancelled("set_field")]
    );
    assert_eq!(answered.session.unwrap().revision, Revision::OPENED);
    assert_eq!(f.file(), BOX);
    assert_eq!(revision(&f), Revision::OPENED);
    assert!(
        f.kernel.wait_idle(WAIT),
        "the stopped rebuild's box still runs"
    );
    assert_eq!(f.made(is_longer_box), 0);
    assert_eq!(lock(&f.session().rebuilds).last_number, 1);
    drop(hold);
}

#[test]
fn a_refused_cancel_of_the_rebuild_leaves_the_command_running_then_to_answer() {
    // Nothing rebuilding: the cancel is refused, naming the check held as it starts, and
    // the check, let through, rebuilds and answers as if no cancel had come.
    let f = opened(BOX);
    let (was_started, through) = shut(&f.session().gate);
    let check = f
        .sessions
        .check(&f.id, CheckModel::Current { fresh: false });
    was_started.recv_timeout(WAIT).unwrap();
    assert_eq!(
        refused(f.sessions.cancel(&f.id, Cancellable::Rebuild)),
        (
            "no rebuild is running in session s1: check is".to_owned(),
            names(&["check"])
        )
    );
    through.send(()).unwrap();
    let answered = check.wait();
    assert!(answered.result.unwrap().problems.is_empty());
    assert_eq!(answered.model.unwrap().revision, Revision::OPENED);
    assert_eq!(f.made(is_box), 1);
    assert_eq!(status(&f).rebuild.state, RebuildState::Done);
}
