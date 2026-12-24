//! Sessions in a workspace (docs/design/m4.1-command-api.md, decision 26 and section 7's
//! `open`; docs/design/m4.9-mcp.md, *What's added*): `open`'s path and `render`'s `to`
//! relative to the workspace's root, and a path outside it, or one that reaches out of it
//! through a link, refused as `invalid_input` naming the field, with the design's message and
//! suggestion; the check made again where a session's file is read again and saved, and
//! where its `.silico-cache/` is opened; which session an `open` refused as open already
//! gives as its candidate (#524); and, with no workspace (the CLI), paths as the system
//! resolves them. Expected values are the design's text, the files' bytes as the
//! tests wrote them, and paths worked out by hand.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use silico_core::ErrorCode;
use silico_core::command::render::Render;
use silico_core::command::wire::Named;
use silico_core::command::{CheckModel, ModelChoice, Revision, SessionId, Sessions};
use silico_core::document::json::Node;
use silico_core::fake::{FakeKernel, FakeRenderer};
use silico_core::file::{Unresolved, Workspace};
use silico_core::kernel::{Op, Primitive};
use silico_core::views::NamedView;

use crate::calls::{BOX, Fixture, OUTSIDE, fixture, sessions_on};
use crate::sessions::{HANG, answer, id, refusal};

impl Fixture {
    /// The session `path` opened as, which must open.
    fn session_of(&self, path: impl Into<PathBuf>) -> SessionId {
        let response = answer(self.sessions.open(path, false));
        assert!(response.result.is_ok(), "{response:?}");
        response.session.unwrap().id
    }
}

/// The design's refusal of `given`, a path outside the workspace, in the request's `field`
/// (M4.1 section 7's `open` example, the path quoted as every message quotes one).
fn outside(given: &str, field: &str) -> (ErrorCode, String, Option<String>, Option<String>) {
    (
        ErrorCode::InvalidInput,
        format!("\"{given}\" is outside the workspace this server was started in"),
        Some(field.to_owned()),
        Some("give a path inside the workspace; a link out of it is refused too".to_owned()),
    )
}

/// The refusal of a command whose session's file, opened as `given`, now leads out of the
/// workspace.
fn outside_now(
    given: &str,
) -> (
    ErrorCode,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    (
        ErrorCode::InvalidInput,
        format!("\"{given}\" is outside the workspace this server was started in"),
        Some("path".to_owned()),
        Some(
            "it was inside the workspace when it was opened, and leads out of it now, through a link put on its path"
                .to_owned(),
        ),
        Some(
            "put the document back inside the workspace, or close the session and open one inside it: closing drops the text the session holds; to keep it, read it first with text, at the revision status gives"
                .to_owned(),
        ),
    )
}

/// The one error of a refused response: its code, message, parameter, cause, and suggestion.
fn refused_with_cause<T: std::fmt::Debug>(
    response: &silico_core::command::Response<T>,
) -> (
    ErrorCode,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let problems = response.result.as_ref().unwrap_err();
    assert_eq!(problems.total(), 1, "{problems:?}");
    let e = &problems.errors()[0];
    (
        e.code(),
        e.message().to_owned(),
        e.parameter().map(str::to_owned),
        e.cause().map(str::to_owned),
        e.suggestion().map(str::to_owned),
    )
}

/// The one error of a refused response: the field it names, and its candidates.
fn field_and_candidates<T: std::fmt::Debug>(
    response: &silico_core::command::Response<T>,
) -> (Option<&str>, Vec<&str>) {
    let problems = response.result.as_ref().unwrap_err();
    assert_eq!(problems.total(), 1, "{problems:?}");
    let e = &problems.errors()[0];
    let candidates = e.candidates().iter().map(String::as_str).collect();
    (e.parameter(), candidates)
}

fn value(text: &str) -> Node {
    silico_core::document::json::read(text.as_bytes()).unwrap()
}

/// `path` replaced by a link to `to`.
fn swap_for_link(path: &Path, to: &Path) {
    std::fs::remove_file(path).unwrap();
    std::os::unix::fs::symlink(to, path).unwrap();
}

#[test]
fn a_relative_path_is_opened_made_and_saved_in_the_workspace_and_named_as_given() {
    let f = fixture();
    f.file("part.silico", BOX);
    let response = answer(f.sessions.open("part.silico", false));
    let opened = response.result.as_ref().unwrap();
    assert_eq!(opened.path.as_deref(), Some("part.silico"));
    let session = response.session.unwrap();
    assert_eq!(session.path.as_deref(), Some("part.silico"));
    // An edit outside a transaction saves the file in the workspace, not one in the working
    // directory.
    let set = answer(f.sessions.set_field(
        &session.id,
        Revision::OPENED,
        id("k7f2qx3m"),
        "length".to_owned(),
        value("41"),
    ));
    assert!(set.result.unwrap().commit.unwrap().written);
    let saved = std::fs::read_to_string(f.work.join("part.silico")).unwrap();
    assert!(saved.contains("\"length\": 41,"), "{saved}");
    // An absolute path inside it, and a directory below its root.
    f.file("sub/b.silico", BOX);
    f.session_of(f.work.join("sub/b.silico"));
    // A new document, made in the workspace, relative to its root.
    let made = answer(f.sessions.open("new.silico", true));
    assert!(made.result.unwrap().created);
    assert!(f.work.join("new.silico").is_file());
    // A link inside it, to a file inside it, is no way out.
    std::os::unix::fs::symlink(f.work.join("new.silico"), f.work.join("alias.silico")).unwrap();
    // The file it leads to is open already, by another name: refused as that, not as out.
    let alias = answer(f.sessions.open("alias.silico", false));
    assert_eq!(
        refusal(&alias).1,
        "\"alias.silico\" is already open in session s3"
    );
}

#[test]
fn an_open_refused_as_open_already_gives_the_session_that_holds_the_file_as_its_candidate() {
    // #524: `part.silico` in s1 and `other.silico` in s2, 41 long by hand. The second opened
    // again, by its path, through a link to it, and through one to the directory: refused,
    // s2 the one candidate, and the session a client goes on in, reading no message.
    let f = fixture();
    f.file("part.silico", BOX);
    let other = longer();
    f.file("other.silico", &other);
    f.session_of("part.silico");
    f.session_of("other.silico");
    let link = |to: &str, at: &str| {
        std::os::unix::fs::symlink(f.work.join(to), f.work.join(at)).unwrap();
    };
    link("other.silico", "alias.silico");
    link(".", "here");
    for again in ["other.silico", "alias.silico", "here/other.silico"] {
        let refused = answer(f.sessions.open(again, false));
        assert_eq!(refused.session, None, "{again}");
        let (field, candidates) = field_and_candidates(&refused);
        assert_eq!((field, &candidates[..]), (Some("path"), &["s2"][..]));
        let holder = SessionId::parse(candidates[0]).unwrap();
        let text = answer(f.sessions.text(&holder, None)).result.unwrap();
        assert_eq!(text.text, other, "{again}");
    }
}

/// [`BOX`] 41 long, by hand.
fn longer() -> String {
    let longer = BOX.replace("\"length\": 40", "\"length\": 41");
    assert_ne!(longer, BOX);
    longer
}

#[test]
fn a_candidate_works_on_the_file_the_open_asked_for_however_it_was_reached() {
    // #524: s1's `part.silico` changed outside it, s1's own path still leading to the file
    // asked for: by a save that renames a new file over it, which s1 hasn't read; by a
    // second hard link; and moved, a link to it left at s1's path. Going on in s1, as the
    // candidate says, reads that file, and an edit there is saved to it.
    // What's done in the workspace, the path then opened, and the text it holds.
    type Case = (&'static str, fn(&Path), &'static str, String);
    let cases: [Case; 3] = [
        (
            "saved by a rename",
            |work| {
                std::fs::write(work.join("new"), longer()).unwrap();
                std::fs::rename(work.join("new"), work.join("part.silico")).unwrap();
            },
            "part.silico",
            longer(),
        ),
        (
            "a hard link",
            |work| std::fs::hard_link(work.join("part.silico"), work.join("b.silico")).unwrap(),
            "b.silico",
            BOX.to_owned(),
        ),
        (
            "moved, a link to it left",
            |work| {
                std::fs::rename(work.join("part.silico"), work.join("b.silico")).unwrap();
                std::os::unix::fs::symlink(work.join("b.silico"), work.join("part.silico"))
                    .unwrap();
            },
            "b.silico",
            BOX.to_owned(),
        ),
    ];
    for (what, change, asked, text) in cases {
        let f = fixture();
        f.file("part.silico", BOX);
        let s1 = f.session_of("part.silico");
        change(&f.work);
        let refused = answer(f.sessions.open(asked, false));
        assert_eq!(
            field_and_candidates(&refused),
            (Some("path"), vec!["s1"]),
            "{what}"
        );
        let read = answer(f.sessions.text(&s1, None));
        assert_eq!(read.result.unwrap().text, text, "{what}");
        let set = answer(f.sessions.set_field(
            &s1,
            read.session.unwrap().revision,
            id("k7f2qx3m"),
            "length".to_owned(),
            value("42"),
        ));
        assert!(set.result.unwrap().commit.unwrap().written, "{what}");
        let saved = std::fs::read_to_string(f.work.join(asked)).unwrap();
        assert!(saved.contains("\"length\": 42,"), "{what}: {saved}");
    }
}

#[test]
fn a_session_whose_path_leads_elsewhere_is_no_candidate_and_closed_the_file_opens() {
    // #524: s1's `part.silico` changed outside its session, whose claim is left behind: its
    // next command would read another file, or none, and an edit there would be saved to it.
    // So it's named, but no candidate: closed, as the suggestion says, the file it was,
    // `old.silico` now, opens, holding its own text.
    type Case = (&'static str, fn(&Path));
    let cases: [Case; 4] = [
        ("moved, another document put at its path", |work| {
            std::fs::rename(work.join("part.silico"), work.join("old.silico")).unwrap();
            std::fs::write(work.join("part.silico"), longer()).unwrap();
        }),
        ("moved, a copy of it put at its path", |work| {
            std::fs::rename(work.join("part.silico"), work.join("old.silico")).unwrap();
            std::fs::write(work.join("part.silico"), BOX).unwrap();
        }),
        ("moved", |work| {
            std::fs::rename(work.join("part.silico"), work.join("old.silico")).unwrap()
        }),
        // Two more names for the file, one outside the workspace, where s1's path leads now:
        // the same file, but s1's every command is refused.
        ("its path led out of the workspace", |work| {
            let out = work.join("../outside/hard.silico");
            std::fs::hard_link(work.join("part.silico"), work.join("old.silico")).unwrap();
            std::fs::hard_link(work.join("part.silico"), &out).unwrap();
            swap_for_link(&work.join("part.silico"), &out);
        }),
    ];
    for (what, change) in cases {
        let f = fixture();
        f.file("part.silico", BOX);
        let s1 = f.session_of("part.silico");
        change(&f.work);
        let refused = answer(f.sessions.open("old.silico", false));
        assert_eq!(refused.session, None, "{what}");
        assert_eq!(
            refused_with_cause(&refused),
            (
                ErrorCode::InvalidInput,
                "\"old.silico\" is already open in session s1".to_owned(),
                Some("path".to_owned()),
                None,
                Some(
                    "close session s1, which this client opened, then open again: s1 claims it, but may hold another file, or none"
                        .to_owned()
                ),
            ),
            "{what}"
        );
        assert_eq!(
            field_and_candidates(&refused),
            (Some("path"), vec![]),
            "{what}"
        );
        answer(f.sessions.close(&s1)).result.unwrap();
        let old = f.session_of("old.silico");
        let read = answer(f.sessions.text(&old, None)).result.unwrap();
        assert_eq!(read.text, BOX, "{what}");
    }
}

/// The refusal of an `open` with `create` of `part.silico`, whose session, s1, has lost its
/// file: what s1 holds, and to read it before s1 is closed.
fn lost_its_file() -> (
    ErrorCode,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    (
        ErrorCode::InvalidInput,
        "\"part.silico\" is already open in session s1".to_owned(),
        Some("path".to_owned()),
        Some("session s1's file is gone from this path, and s1 holds its text".to_owned()),
        Some(
            "read that text first if it's wanted, with text at the revision status gives, since closing s1 drops it; then close s1, which this client opened, and open again"
                .to_owned(),
        ),
    )
}

/// The refusal of an `open` of a path where there's no file.
fn no_file() -> (ErrorCode, String, Option<String>, Option<String>) {
    (
        ErrorCode::IoFailed,
        "couldn't be read: No such file or directory (os error 2)".to_owned(),
        Some("path".to_owned()),
        Some("check the file's name, and that it's a regular file this user may read".to_owned()),
    )
}

/// A new document's text, in canonical form.
const NEW: &str = "{\n  \"silico\": 1,\n  \"units\": {\"length\": \"mm\", \"resolution\": \"1nm\"},\n  \"naming\": 11,\n  \"features\": []\n}\n";

#[test]
fn a_new_document_where_a_sessions_file_was_deleted_says_to_read_its_text_before_closing_it() {
    // #524: `part.silico` deleted outside s1, which holds the last copy of its text. A new
    // document asked for there says so, and s1 is no candidate, since its next command that
    // reads its file is refused. Following the advice, BOX is kept, then s1 closed.
    let f = fixture();
    let part = f.file("part.silico", BOX);
    let s1 = f.session_of("part.silico");
    // Rebuilt, so its cache is there, and nothing but the opens below changes the directory.
    let check = CheckModel::Current { fresh: false };
    answer(f.sessions.check(&s1, check)).result.unwrap();
    std::fs::remove_file(&part).unwrap();
    let directory = std::fs::File::open(&f.work).unwrap();
    directory.set_modified(std::time::UNIX_EPOCH).unwrap();
    let refused = answer(f.sessions.open("part.silico", true));
    assert_eq!(refused.session, None);
    assert_eq!(refused_with_cause(&refused), lost_its_file());
    assert_eq!(field_and_candidates(&refused).1, Vec::<&str>::new());
    // Nothing was made there, not even for an instant: s1's next command could have reloaded
    // it, the empty document in place of the text s1 holds.
    let modified = std::fs::metadata(&f.work).unwrap().modified().unwrap();
    assert_eq!(modified, std::time::UNIX_EPOCH);
    // Opened as it is, there's no file, and no session to close.
    let plain = answer(f.sessions.open("part.silico", false));
    assert_eq!(refusal(&plain), no_file());
    assert_eq!(field_and_candidates(&plain).1, Vec::<&str>::new());
    assert_eq!(
        refusal(&answer(f.sessions.text(&s1, None))).0,
        ErrorCode::IoFailed
    );
    let revision = f.sessions.status(&s1).session.unwrap().revision;
    let kept = answer(
        f.sessions
            .text_at(&s1, None, Some(Named::Revision(revision))),
    );
    assert_eq!(kept.result.unwrap().text, BOX);
    answer(f.sessions.close(&s1)).result.unwrap();
    let made = answer(f.sessions.open("part.silico", true));
    let new = made.session.unwrap().id;
    let text = answer(f.sessions.text(&new, None)).result.unwrap().text;
    assert_eq!(text, NEW);
    // Made, it's its session's: opened again, that's what to go on in.
    let again = answer(f.sessions.open("part.silico", false));
    assert_eq!(field_and_candidates(&again).1, [new.to_string()]);
}

#[test]
fn a_new_document_where_a_transactions_file_was_deleted_says_so_and_its_text_saves_elsewhere() {
    // #524: as above, with an edit in s1's open transaction, 41 long: the same words, the
    // edited text read as they say, `close` refused while it's open, and a commit elsewhere
    // keeping it and letting `part.silico` go.
    let f = fixture();
    let part = f.file("part.silico", BOX);
    let s1 = f.session_of("part.silico");
    let base = answer(f.sessions.begin(&s1)).result.unwrap().base;
    let set = f
        .sessions
        .set_field(&s1, base, id("k7f2qx3m"), "length".to_owned(), value("41"));
    answer(set).result.unwrap();
    std::fs::remove_file(&part).unwrap();
    let refused = answer(f.sessions.open("part.silico", true));
    assert_eq!(refused_with_cause(&refused), lost_its_file());
    let revision = f.sessions.status(&s1).session.unwrap().revision;
    let held = answer(
        f.sessions
            .text_at(&s1, None, Some(Named::Revision(revision))),
    );
    let held = held.result.unwrap().text;
    assert!(held.contains("\"length\": 41,"), "{held}");
    assert_eq!(
        refusal(&answer(f.sessions.close(&s1))),
        (
            ErrorCode::InvalidInput,
            "a transaction is open in session s1".to_owned(),
            Some("session".to_owned()),
            Some("commit or roll back the transaction, then close the session".to_owned()),
        )
    );
    let saved = answer(f.sessions.save_as(&s1, "kept.silico", false));
    assert!(saved.result.unwrap().written);
    let kept = std::fs::read_to_string(f.work.join("kept.silico")).unwrap();
    assert!(kept.contains("\"length\": 41,"), "{kept}");
    let made = answer(f.sessions.open("part.silico", true));
    assert!(made.result.unwrap().created);
}

#[test]
fn a_save_as_where_a_sessions_file_was_deleted_says_to_read_its_text_before_closing_it() {
    // #524: s2, an untitled part, saved as `part.silico`, deleted outside s1, which holds the
    // last copy of its text: the refusal says so. Following it, BOX is kept, s1 closed, and
    // s2's commit made again saves there. (With the file there, the ordinary words:
    // session_save_as.rs.)
    let f = fixture();
    let part = f.file("part.silico", BOX);
    let s1 = f.session_of("part.silico");
    std::fs::remove_file(&part).unwrap();
    let s2 = answer(f.sessions.open_untitled()).session.unwrap().id;
    answer(f.sessions.begin(&s2)).result.unwrap();
    for replace in [false, true] {
        let refused = answer(f.sessions.save_as(&s2, "part.silico", replace));
        assert_eq!(
            refused_with_cause(&refused),
            (
                ErrorCode::InvalidInput,
                "\"part.silico\" is open in session s1".to_owned(),
                Some("path".to_owned()),
                Some("session s1's file is gone from this path, and s1 holds its text".to_owned()),
                Some(
                    "give another path; or, to save here, read session s1's text first if it's wanted, with text at the revision its status gives, since closing s1 drops it, then close s1 and commit again"
                        .to_owned()
                ),
            )
        );
    }
    let revision = f.sessions.status(&s1).session.unwrap().revision;
    let kept = answer(
        f.sessions
            .text_at(&s1, None, Some(Named::Revision(revision))),
    );
    assert_eq!(kept.result.unwrap().text, BOX);
    answer(f.sessions.close(&s1)).result.unwrap();
    let saved = answer(f.sessions.save_as(&s2, "part.silico", false));
    assert!(saved.result.unwrap().written);
    assert_eq!(std::fs::read_to_string(&part).unwrap(), NEW);
}

#[test]
fn a_new_document_is_its_sessions_from_before_its_file_is_there() {
    // A path opened again and again as a new document is made there: no open finds its file
    // before its session has claimed it, so none takes it, perhaps part written, and has it
    // removed as the new document's own open is refused.
    let f = fixture();
    for n in 0..50 {
        let name = format!("new{n}.silico");
        let (made, met) = std::thread::scope(|scope| {
            let met = scope.spawn(|| {
                // Bounded, so a document that isn't made can't leave the scope waiting for ever.
                (0..1_000_000)
                    .map(|_| answer(f.sessions.open(name.as_str(), false)))
                    .find(|met| met.result.is_ok() || refusal(met).0 != ErrorCode::IoFailed)
            });
            let made = answer(f.sessions.open(name.as_str(), true));
            (made, met.join().unwrap().unwrap())
        });
        assert!(made.result.is_ok(), "{n}: {made:?}");
        let new = made.session.unwrap().id;
        assert_eq!(
            refusal(&met).1,
            format!("\"{name}\" is already open in session {new}")
        );
        answer(f.sessions.close(&new)).result.unwrap();
    }
}

#[test]
fn an_open_as_its_sessions_file_is_removed_and_written_anew_offers_the_session_or_names_none() {
    use std::sync::atomic::{AtomicBool, Ordering};
    // #524: a program that saves by removing the file first. An open finds no file, naming
    // no session, or finds one and gives s1, whatever's there by the time it's asked after;
    // and s1 goes on with what was written.
    let f = fixture();
    let part = f.file("part.silico", BOX);
    let s1 = f.session_of("part.silico");
    let (text, done) = (longer(), AtomicBool::new(false));
    let refused: Vec<_> = std::thread::scope(|scope| {
        scope.spawn(|| {
            // Bounded, so a panic in the opens can't leave the scope waiting for ever.
            for _ in 0..1_000_000 {
                std::fs::remove_file(&part).unwrap();
                std::fs::write(&part, &text).unwrap();
                if done.load(Ordering::Relaxed) {
                    break;
                }
            }
        });
        let refused = (0..400)
            .map(|_| answer(f.sessions.open("part.silico", false)))
            .collect();
        done.store(true, Ordering::Relaxed);
        refused
    });
    let mut offered = 0;
    for (n, refused) in refused.iter().enumerate() {
        let (_, _, _, cause, suggestion) = refused_with_cause(refused);
        let candidates = field_and_candidates(refused).1;
        if refusal(refused).0 == ErrorCode::IoFailed {
            assert_eq!(
                (refusal(refused), candidates),
                (no_file(), vec![]),
                "open {n}"
            );
            continue;
        }
        assert_eq!(candidates, ["s1"], "open {n}");
        // Its close offered only while a file is there.
        let gone = cause.is_some();
        assert_eq!(
            !gone,
            suggestion.unwrap().ends_with("or close it first"),
            "open {n}"
        );
        offered += 1;
    }
    assert!(offered > 0);
    let now = answer(f.sessions.text(&s1, None)).result.unwrap();
    assert_eq!(now.text, text);
}

#[test]
fn a_file_moved_onto_another_sessions_path_has_no_candidate_until_the_session_it_left_closes() {
    // #524: s1's `part.silico` renamed over s2's `other.silico`: s1 claims the file there and
    // s2 its path, and neither works on it (s1's path leads to nothing, and s2 is refused the
    // file, s1's). s1 closed, s2 does: its next command reloads it, BOX.
    let f = fixture();
    f.file("part.silico", BOX);
    f.file("other.silico", &longer());
    let s1 = f.session_of("part.silico");
    let s2 = f.session_of("other.silico");
    std::fs::rename(f.work.join("part.silico"), f.work.join("other.silico")).unwrap();
    let refused = answer(f.sessions.open("other.silico", false));
    assert_eq!(
        refusal(&refused).1,
        "\"other.silico\" is already open in session s1"
    );
    assert_eq!(field_and_candidates(&refused), (Some("path"), vec![]));
    let gone = refusal(&answer(f.sessions.text(&s1, None)));
    assert_eq!(gone.0, ErrorCode::IoFailed, "{gone:?}");
    assert_eq!(
        refusal(&answer(f.sessions.text(&s2, None))).1,
        "\"other.silico\" is already open in session s1"
    );
    answer(f.sessions.close(&s1)).result.unwrap();
    let refused = answer(f.sessions.open("other.silico", false));
    assert_eq!(field_and_candidates(&refused), (Some("path"), vec!["s2"]));
    let text = answer(f.sessions.text(&s2, None)).result.unwrap();
    assert_eq!(text.text, BOX);
}

#[test]
fn an_open_while_its_sessions_path_is_saved_over_gives_the_session_every_time() {
    use std::sync::atomic::{AtomicBool, Ordering};
    // #524: new files renamed over s1's path without pause as it's opened again, so the file
    // an open found is often no longer what's there: s1 is the candidate each time, by the
    // path the open asked for.
    let f = fixture();
    f.file("part.silico", BOX);
    f.session_of("part.silico");
    let (new, part) = (f.work.join("new"), f.work.join("part.silico"));
    let (text, done) = (longer(), AtomicBool::new(false));
    let refused: Vec<_> = std::thread::scope(|scope| {
        scope.spawn(|| {
            // Bounded, so a panic in the opens can't leave the scope waiting for ever.
            for _ in 0..1_000_000 {
                if done.load(Ordering::Relaxed) {
                    break;
                }
                std::fs::write(&new, &text).unwrap();
                std::fs::rename(&new, &part).unwrap();
            }
        });
        let refused = (0..200)
            .map(|_| answer(f.sessions.open("part.silico", false)))
            .collect();
        done.store(true, Ordering::Relaxed);
        refused
    });
    for (n, refused) in refused.iter().enumerate() {
        assert_eq!(
            field_and_candidates(refused),
            (Some("path"), vec!["s1"]),
            "open {n}"
        );
    }
}

#[test]
fn a_session_whose_path_links_to_another_sessions_path_is_no_candidate() {
    // #524: as above, and a link to the moved file left at s1's path. That path leads to
    // s1's own file, but at s2's path, so each session is refused the file as the other's:
    // neither goes on until one closes.
    let f = fixture();
    f.file("part.silico", BOX);
    f.file("other.silico", &longer());
    let s1 = f.session_of("part.silico");
    let s2 = f.session_of("other.silico");
    let [part, other] = ["part.silico", "other.silico"].map(|name| f.work.join(name));
    std::fs::rename(&part, &other).unwrap();
    std::os::unix::fs::symlink(&other, &part).unwrap();
    for (session, path, holder) in [(&s1, "part", "s2"), (&s2, "other", "s1")] {
        assert_eq!(
            refusal(&answer(f.sessions.text(session, None))).1,
            format!("\"{path}.silico\" is already open in session {holder}")
        );
    }
    for asked in ["other.silico", "part.silico"] {
        let refused = answer(f.sessions.open(asked, false));
        assert_eq!(
            refusal(&refused).1,
            format!("\"{asked}\" is already open in session s1")
        );
        assert_eq!(field_and_candidates(&refused), (Some("path"), vec![]));
    }
    answer(f.sessions.close(&s1)).result.unwrap();
    let refused = answer(f.sessions.open("part.silico", false));
    assert_eq!(field_and_candidates(&refused), (Some("path"), vec!["s2"]));
    let text = answer(f.sessions.text(&s2, None)).result.unwrap();
    assert_eq!(text.text, BOX);
}

#[test]
fn a_session_in_a_transaction_is_the_candidate_and_its_commit_finds_a_change() {
    // #524: s1 with a transaction open, its file as it holds it, then saved over by a
    // rename: s1 is the candidate both times. Nothing is reloaded inside its transaction
    // (the design's section 4): it holds BOX still, and its edit's commit is the conflict.
    let f = fixture();
    f.file("part.silico", BOX);
    let s1 = f.session_of("part.silico");
    let begun = answer(f.sessions.begin(&s1)).result.unwrap();
    let candidates = || {
        let refused = answer(f.sessions.open("part.silico", false));
        let candidates = field_and_candidates(&refused).1;
        candidates
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(candidates(), ["s1"]);
    std::fs::write(f.work.join("new"), longer()).unwrap();
    std::fs::rename(f.work.join("new"), f.work.join("part.silico")).unwrap();
    assert_eq!(candidates(), ["s1"]);
    let text = answer(f.sessions.text(&s1, None)).result.unwrap();
    assert_eq!(text.text, BOX);
    let set = f.sessions.set_field(
        &s1,
        begun.base,
        id("k7f2qx3m"),
        "length".to_owned(),
        value("42"),
    );
    answer(set).result.unwrap();
    let commit = answer(f.sessions.commit(&s1));
    assert_eq!(refusal(&commit).0, ErrorCode::Conflict);
}

#[test]
fn no_other_refusal_of_an_open_and_no_other_refusal_naming_a_holder_carries_a_candidate() {
    use std::os::unix::ffi::OsStrExt as _;
    // #524: a candidate says "go on in this session", so no other refusal of an `open` has
    // one, nor a Save As onto a file s2 holds, or a command that finds s2's file at its own
    // path, where s2 is no fix.
    let f = fixture();
    f.file("part.silico", BOX);
    f.file("other.silico", BOX);
    std::fs::create_dir(f.work.join("sub")).unwrap();
    let s1 = f.session_of("part.silico");
    f.session_of("other.silico");
    // One byte past the 64 MiB, 4 × 16, Silico reads of a document.
    std::fs::File::create(f.work.join("long.silico"))
        .unwrap()
        .set_len(4 * 16 * 1024 * 1024 + 1)
        .unwrap();
    let not_utf8 = std::ffi::OsStr::from_bytes(b"a\xff.silico");
    for (given, create, field, says) in [
        (
            "missing.silico".as_ref(),
            false,
            "path",
            "couldn't be read: ",
        ),
        ("sub".as_ref(), false, "path", "it isn't a regular file"),
        (
            "long.silico".as_ref(),
            false,
            "path",
            " bytes Silico reads of a document",
        ),
        (not_utf8, false, "path", " isn't UTF-8, "),
        (
            "../outside/part.silico".as_ref(),
            false,
            "path",
            " is outside the workspace ",
        ),
        (
            "../outside/new.silico".as_ref(),
            true,
            "path",
            " is outside the workspace ",
        ),
        (
            "nowhere/new.silico".as_ref(),
            true,
            "path",
            "couldn't be made: ",
        ),
        ("sub/".as_ref(), true, "path", " names no file to make"),
        ("part.silico".as_ref(), true, "create", " already exists"),
    ] {
        let refused = answer(f.sessions.open(given, create));
        let message = refusal(&refused).1;
        assert!(
            message.contains(says),
            "{given:?}, create {create}: {message}"
        );
        assert_eq!(
            field_and_candidates(&refused),
            (Some(field), vec![]),
            "{given:?}, create {create}"
        );
    }
    answer(f.sessions.begin(&s1)).result.unwrap();
    let saved = answer(f.sessions.save_as(&s1, "other.silico", true));
    assert_eq!(refusal(&saved).1, "\"other.silico\" is open in session s2");
    assert_eq!(field_and_candidates(&saved), (Some("path"), vec![]));
    answer(f.sessions.rollback(&s1)).result.unwrap();
    swap_for_link(&f.work.join("part.silico"), &f.work.join("other.silico"));
    let found = answer(f.sessions.text(&s1, None));
    assert_eq!(
        refusal(&found).1,
        "\"part.silico\" is already open in session s2"
    );
    assert_eq!(field_and_candidates(&found), (Some("path"), vec![]));
}

#[test]
fn a_path_out_through_dot_dot_is_refused_whether_or_not_anything_is_there() {
    let f = fixture();
    // A `..` is taken as the system takes it, after the directory before it: `sub` is there.
    std::fs::create_dir(f.work.join("sub")).unwrap();
    for given in [
        "../outside/part.silico",
        "../outside/missing.silico",
        "sub/../../outside/part.silico",
        "..",
    ] {
        let response = answer(f.sessions.open(given, false));
        assert_eq!(refusal(&response), outside(given, "path"), "{given}");
        assert_eq!(response.session, None, "{given}");
    }
    // Made: refused before anything is made.
    let response = answer(f.sessions.open("../outside/new.silico", true));
    assert_eq!(refusal(&response), outside("../outside/new.silico", "path"));
    assert!(!f.outside.join("new.silico").exists());
    // A file inside that isn't there is what it was: `io_failed`.
    let missing = answer(f.sessions.open("missing.silico", false));
    let (code, message, parameter, _) = refusal(&missing);
    assert_eq!(
        (code, parameter.as_deref()),
        (ErrorCode::IoFailed, Some("path"))
    );
    assert!(message.starts_with("couldn't be read: "), "{message}");
    assert_eq!(f.theirs(), OUTSIDE);
}

#[test]
fn an_absolute_path_out_of_the_workspace_is_refused() {
    let f = fixture();
    let given = f.outside.join("part.silico");
    let response = answer(f.sessions.open(&given, false));
    assert_eq!(refusal(&response), outside(given.to_str().unwrap(), "path"));
    // The root's parent, and a sibling whose name starts with the root's.
    let sibling = f.work.with_file_name("work2");
    std::fs::create_dir(&sibling).unwrap();
    std::fs::write(sibling.join("part.silico"), BOX).unwrap();
    let given = sibling.join("part.silico");
    let response = answer(f.sessions.open(&given, true));
    assert_eq!(refusal(&response), outside(given.to_str().unwrap(), "path"));
    assert_eq!(std::fs::read_to_string(&given).unwrap(), BOX);
}

#[test]
fn a_link_out_of_the_workspace_to_a_file_or_a_directory_is_refused() {
    let f = fixture();
    std::os::unix::fs::symlink(f.outside.join("part.silico"), f.work.join("link.silico")).unwrap();
    std::os::unix::fs::symlink(&f.outside, f.work.join("out")).unwrap();
    // A link to nothing, outside: refused as out, not as a file missing.
    std::os::unix::fs::symlink(f.outside.join("none.silico"), f.work.join("gone.silico")).unwrap();
    for given in [
        "link.silico",
        "out/part.silico",
        "out/missing.silico",
        "gone.silico",
    ] {
        let response = answer(f.sessions.open(given, false));
        assert_eq!(refusal(&response), outside(given, "path"), "{given}");
    }
    // Made through a link out: nothing made.
    let response = answer(f.sessions.open("out/new.silico", true));
    assert_eq!(refusal(&response), outside("out/new.silico", "path"));
    assert!(!f.outside.join("new.silico").exists());
    assert_eq!(f.theirs(), OUTSIDE);
}

#[test]
fn a_file_swapped_for_a_link_out_after_open_is_refused_as_it_is_read_again() {
    let f = fixture();
    let path = f.file("part.silico", BOX);
    let s = f.session_of("part.silico");
    swap_for_link(&path, &f.outside.join("part.silico"));
    // Each queued command reads the file again first (decision 2): refused, not reloaded.
    for response in [
        refused_with_cause(&answer(f.sessions.text(&s, None))),
        refused_with_cause(&answer(
            f.sessions.check(&s, CheckModel::Current { fresh: false }),
        )),
    ] {
        assert_eq!(response, outside_now("part.silico"));
    }
    assert_eq!(
        f.sessions.status(&s).session.unwrap().revision,
        Revision::OPENED
    );
    // The file put back, it's read again, as it was.
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, BOX).unwrap();
    let text = answer(f.sessions.text(&s, None));
    assert_eq!(text.result.unwrap().text, BOX);
    assert_eq!(f.theirs(), OUTSIDE);
}

#[test]
fn a_directory_swapped_for_a_link_out_after_open_is_refused_as_the_file_is_read_again() {
    let f = fixture();
    f.file("sub/part.silico", BOX);
    let s = f.session_of("sub/part.silico");
    std::fs::rename(f.work.join("sub"), f.work.join("moved")).unwrap();
    std::os::unix::fs::symlink(&f.outside, f.work.join("sub")).unwrap();
    let response = answer(f.sessions.text(&s, None));
    assert_eq!(
        refused_with_cause(&response),
        outside_now("sub/part.silico")
    );
}

#[test]
fn a_commit_after_its_file_was_swapped_for_a_link_out_is_refused_and_writes_nothing() {
    let f = fixture();
    let path = f.file("part.silico", BOX);
    let s = f.session_of("part.silico");
    answer(f.sessions.begin(&s)).result.unwrap();
    answer(f.sessions.set_field(
        &s,
        Revision::OPENED,
        id("k7f2qx3m"),
        "length".to_owned(),
        value("41"),
    ))
    .result
    .unwrap();
    swap_for_link(&path, &f.outside.join("part.silico"));
    let response = answer(f.sessions.commit(&s));
    assert_eq!(refused_with_cause(&response), outside_now("part.silico"));
    assert!(response.session.unwrap().transaction);
    assert_eq!(f.theirs(), OUTSIDE);
}

#[test]
fn a_save_whose_file_was_swapped_for_a_link_out_as_it_rebuilt_is_refused_and_writes_nothing() {
    let f = fixture();
    let path = f.file("part.silico", BOX);
    let s = f.session_of("part.silico");
    // The edit's commit read the file before the swap (inside then), and saves it after:
    // the save finds where the file leads now.
    let hold = f
        .kernel
        .hold(|op| matches!(op, Op::MakePrimitive(Primitive::Box { .. })));
    let running = f.sessions.set_field(
        &s,
        Revision::OPENED,
        id("k7f2qx3m"),
        "length".to_owned(),
        value("41"),
    );
    assert!(f.kernel.wait_running(1, HANG));
    // To a file with the bytes the session read, so only where it leads is wrong.
    std::fs::write(f.outside.join("part.silico"), BOX).unwrap();
    swap_for_link(&path, &f.outside.join("part.silico"));
    hold.release();
    let response = answer(running);
    assert_eq!(refused_with_cause(&response), outside_now("part.silico"));
    assert_eq!(response.session.unwrap().revision, Revision::OPENED);
    assert_eq!(
        std::fs::read_to_string(f.outside.join("part.silico")).unwrap(),
        BOX
    );
}

#[test]
fn a_save_through_a_link_swapped_in_is_refused_by_the_file_layer_itself() {
    // `file::save_within` checks the file it would write, where it's found: a file swapped for
    // a link out since its session read it.
    let f = fixture();
    let path = f.file("part.silico", BOX);
    std::fs::write(f.outside.join("part.silico"), BOX).unwrap();
    let workspace = Workspace::new(&f.work).unwrap();
    let within = silico_core::file::Within {
        workspace: &workspace,
        given: Path::new("part.silico"),
    };
    silico_core::file::save_within(&path, BOX.as_bytes(), b"{}", Some(within)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
    swap_for_link(&path, &f.outside.join("part.silico"));
    let e = silico_core::file::save_within(&path, BOX.as_bytes(), b"{}", Some(within))
        .unwrap_err()
        .error;
    assert_eq!(
        (
            e.code(),
            e.message().to_owned(),
            e.parameter().map(str::to_owned),
            e.cause().map(str::to_owned),
            e.suggestion().map(str::to_owned),
        ),
        outside_now("part.silico")
    );
    assert_eq!(
        std::fs::read_to_string(f.outside.join("part.silico")).unwrap(),
        BOX
    );
    // With no workspace (the CLI's `save_over`), the link is saved through, as it always was.
    silico_core::file::save_over(&path, BOX.as_bytes(), b"{}").unwrap();
    assert_eq!(
        std::fs::read_to_string(f.outside.join("part.silico")).unwrap(),
        "{}"
    );
}

#[test]
fn a_cache_directory_that_leads_out_of_the_workspace_is_never_opened() {
    let f = fixture();
    f.file("part.silico", BOX);
    f.file("sub/part.silico", BOX);
    let theirs = f.outside.join("cache");
    std::fs::create_dir(&theirs).unwrap();
    std::os::unix::fs::symlink(&theirs, f.work.join(".silico-cache")).unwrap();
    let linked = f.session_of("part.silico");
    let plain = f.session_of("sub/part.silico");
    // Both build; only the one inside opens its cache.
    for s in [linked, plain] {
        let check = answer(f.sessions.check(&s, CheckModel::Current { fresh: false }));
        assert!(check.result.unwrap().problems.is_empty());
    }
    assert_eq!(
        *f.caches.lock().unwrap(),
        [f.work.join("sub/.silico-cache")]
    );
    assert_eq!(std::fs::read_dir(&theirs).unwrap().count(), 0);
    // A link to a cache directory inside the workspace is no way out: opened.
    std::fs::create_dir(f.work.join("kept")).unwrap();
    std::fs::remove_file(f.work.join(".silico-cache")).unwrap();
    f.file("third/part.silico", BOX);
    std::os::unix::fs::symlink(f.work.join("kept"), f.work.join("third/.silico-cache")).unwrap();
    f.session_of("third/part.silico");
    assert_eq!(
        f.caches.lock().unwrap().last(),
        Some(&f.work.join("third/.silico-cache"))
    );
}

fn view(to: &str) -> Render {
    Render {
        view: Some(NamedView::Front),
        camera: None,
        width: 40,
        height: 30,
        highlight: vec![],
        to: Some(PathBuf::from(to)),
        replace: false,
    }
}

#[test]
fn a_renders_to_is_relative_to_the_workspace_and_refused_outside_it() {
    let Fixture {
        _dir,
        work,
        outside: out,
        sessions,
        ..
    } = fixture();
    let renderer = Arc::new(FakeRenderer::new());
    let sessions = sessions.rendering(Arc::clone(&renderer));
    std::fs::write(work.join("part.silico"), BOX).unwrap();
    let s = answer(sessions.open("part.silico", false))
        .session
        .unwrap()
        .id;
    let done = answer(sessions.render(&s, ModelChoice::Current, view("view.png")));
    let rendering = done.result.unwrap();
    // Answered as the request gave it, relative to the workspace.
    assert_eq!(rendering.result.path, Some(PathBuf::from("view.png")));
    assert_eq!(std::fs::read(work.join("view.png")).unwrap(), b"PNG 40x30");
    std::os::unix::fs::symlink(&out, work.join("out")).unwrap();
    for given in [
        "../outside/view.png",
        "out/view.png",
        "../outside/none/view.png",
    ] {
        let response = answer(sessions.render(&s, ModelChoice::Current, view(given)));
        assert_eq!(refusal(&response), outside(given, "to"), "{given}");
    }
    let given = out.join("view.png");
    let response = answer(sessions.render(&s, ModelChoice::Current, view(given.to_str().unwrap())));
    assert_eq!(refusal(&response), outside(given.to_str().unwrap(), "to"));
    // Refused before anything was drawn.
    assert_eq!(renderer.sent().len(), 1);
    assert!(!out.join("view.png").exists());
}

#[test]
fn an_exports_path_is_relative_to_the_workspace_and_refused_outside_it() {
    // As a render's `to`: written inside the workspace, answered as given; refused outside
    // it, or through a link out of it, before anything is meshed.
    use silico_core::command::export::{Export, ExportFormat};
    let Fixture {
        _dir,
        work,
        outside: out,
        kernel,
        sessions,
        ..
    } = fixture();
    kernel.answer_instead(|op| match op {
        Op::ExportMesh { .. } => Some(silico_protocol::Reply::ExportMesh(Box::new(
            crate::export_report::tetra(),
        ))),
        _ => None,
    });
    std::fs::write(work.join("part.silico"), BOX).unwrap();
    let s = answer(sessions.open("part.silico", false))
        .session
        .unwrap()
        .id;
    let export = |path: &str| Export {
        format: ExportFormat::ThreeMf {
            tolerance: silico_core::document::Length::from_nm(100_000),
        },
        path: PathBuf::from(path),
        replace: false,
        features: None,
    };
    let done = answer(sessions.export(&s, export("part.3mf")))
        .result
        .unwrap();
    assert_eq!(done.path, PathBuf::from("part.3mf"));
    assert!(work.join("part.3mf").is_file());
    let meshed = || {
        kernel
            .calls()
            .iter()
            .filter(|c| matches!(c.op, Op::ExportMesh { .. }))
            .count()
    };
    assert_eq!(meshed(), 1);
    std::os::unix::fs::symlink(&out, work.join("out")).unwrap();
    for given in ["../outside/part.3mf", "out/part.3mf"] {
        let response = answer(sessions.export(&s, export(given)));
        assert_eq!(refusal(&response), outside(given, "path"), "{given}");
    }
    assert_eq!(meshed(), 1);
    assert!(!out.join("part.3mf").exists());
}

/// `path`, a path through its links, as a path relative to the working directory.
fn relative_to_working_directory(path: &Path) -> PathBuf {
    let cwd = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
    let mut relative = PathBuf::new();
    for _ in cwd.components().skip(1) {
        relative.push("..");
    }
    relative.join(path.strip_prefix("/").unwrap())
}

#[test]
fn without_a_workspace_paths_resolve_as_the_system_resolves_them() {
    // The CLI's sessions: no workspace, so a relative path is the working directory's, and
    // a path anywhere, through any link, opens, and its cache directory, a link or not, is
    // opened.
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let (work, elsewhere) = (root.join("work"), root.join("elsewhere"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("part.silico"), BOX).unwrap();
    std::os::unix::fs::symlink(elsewhere.join("part.silico"), work.join("link.silico")).unwrap();
    std::fs::create_dir(elsewhere.join("cache")).unwrap();
    std::os::unix::fs::symlink(elsewhere.join("cache"), work.join(".silico-cache")).unwrap();
    std::fs::write(work.join("own.silico"), BOX).unwrap();
    let (_kernel, sessions, caches) = sessions_on(&root, |_| {});
    assert!(sessions.workspace().is_none());
    let relative = relative_to_working_directory(&work.join("own.silico"));
    let given = relative.to_str().unwrap().to_owned();
    let response = answer(sessions.open(&relative, false));
    assert_eq!(response.result.unwrap().path, Some(given));
    let response = answer(sessions.open(work.join("link.silico"), false));
    let s = response.session.unwrap().id;
    assert!(
        answer(sessions.check(&s, CheckModel::Current { fresh: false }))
            .result
            .is_ok()
    );
    assert_eq!(
        *caches.lock().unwrap(),
        [work.join(".silico-cache"), elsewhere.join(".silico-cache")]
    );
    // And the file layer's resolution is the system's.
    assert_eq!(
        silico_core::file::resolve(None, &work.join("link.silico")).unwrap(),
        elsewhere.join("part.silico")
    );
    assert!(matches!(
        silico_core::file::resolve(None, &work.join("missing.silico")),
        Err(Unresolved::Unreachable(_))
    ));
}

#[test]
fn a_workspace_is_a_directory_given_once_before_any_document_opens() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("file"), "").unwrap();
    let code = |result: Result<Sessions<Arc<FakeKernel>>, silico_core::Error>| match result {
        Ok(_) => panic!("given a workspace"),
        Err(e) => (e.code(), e.message().to_owned()),
    };
    let (_, sessions, _) = sessions_on(&root, |_| {});
    assert_eq!(
        code(sessions.in_workspace(&root.join("file"))),
        (
            ErrorCode::InvalidInput,
            format!(
                "the workspace \"{}\" isn't a directory",
                root.join("file").display()
            )
        )
    );
    let (_, sessions, _) = sessions_on(&root, |_| {});
    let (missing, message) = code(sessions.in_workspace(&root.join("missing")));
    assert_eq!(missing, ErrorCode::IoFailed);
    assert!(message.starts_with("the workspace \""), "{message}");
    // Once only.
    let (_, sessions, _) = sessions_on(&root, |_| {});
    let sessions = sessions.in_workspace(&root).unwrap();
    assert_eq!(sessions.workspace().unwrap().root(), root);
    assert_eq!(
        code(sessions.in_workspace(&root)),
        (
            ErrorCode::InvalidInput,
            "these sessions can't be given a workspace now".to_owned()
        )
    );
    // Not once a document has been asked to open: those opened before would be outside its
    // rule.
    let (_, sessions, _) = sessions_on(&root, |_| {});
    let _ = answer(sessions.open(root.join("none.silico"), false));
    assert_eq!(
        code(sessions.in_workspace(&root)).1,
        "these sessions can't be given a workspace now"
    );
    // Its root through its links: a relative root, or one through a link, is held as the
    // directory it is.
    std::os::unix::fs::symlink(&root, root.join("link")).unwrap();
    assert_eq!(Workspace::new(&root.join("link")).unwrap().root(), root);
}

/// `cache_clear` called by name on session `s`, which must run: its result, as a value.
fn cleared_by_name(f: &Fixture, s: &str) -> serde_json::Value {
    let cleared = f.call("cache_clear", &format!(r#"{{"session": "{s}"}}"#));
    assert!(cleared.ok, "{}", cleared.text);
    crate::calls::envelope(&cleared)["result"].clone()
}

/// `cache_clear` called by name on session `s`, open on `path` at revision 1, refused for
/// a cache that leads out of the workspace through `link` (from the workspace's root): the
/// refusal, as the envelope carries it (written out by hand).
fn refused_by_name(f: &Fixture, s: &str, path: &str, link: &str) {
    let cleared = f.call("cache_clear", &format!(r#"{{"session": "{s}"}}"#));
    assert!(!cleared.ok, "{}", cleared.text);
    assert_eq!(
        cleared.text,
        format!(
            r#"{{"ok": false, "session": {{"id": "{s}", "path": "{path}", "revision": 1, "transaction": false, "reloaded": false}}, "model": null, "errors": [{{"code": "invalid_input", "message": "the rebuild cache beside \"{path}\" leads out of the workspace, through a link, so it isn't cleared", "feature": null, "elements": [], "elements_total": 0, "parameter": null, "cause": "\"{link}\" is a link that leads out of the workspace", "suggestion": "remove the link, or clear the cache from inside the workspace", "candidates": [], "ranking": [], "advice": null}}], "total": 1}}"#
        )
    );
}

#[test]
fn cache_clears_refusal_names_the_link_that_leads_out_past_one_that_stays_inside() {
    // `real/sub/part.silico` opened; then `real` swapped for a link to `other`, inside the
    // workspace, whose `sub` is a link out: the first link on the cache's way stays in, so
    // the refusal's cause names the second, `real/sub`, where the way leads out.
    let f = fixture();
    f.file("real/sub/part.silico", BOX);
    assert!(f.open("real/sub/part.silico", false).ok);
    std::fs::create_dir_all(f.outside.join("sub")).unwrap();
    std::fs::rename(f.work.join("real"), f.outside.join("real-was")).unwrap();
    std::fs::create_dir(f.work.join("other")).unwrap();
    std::os::unix::fs::symlink(f.outside.join("sub"), f.work.join("other/sub")).unwrap();
    std::os::unix::fs::symlink(f.work.join("other"), f.work.join("real")).unwrap();
    refused_by_name(&f, "s1", "real/sub/part.silico", "real/sub");
}

#[test]
fn cache_clears_refusal_names_the_first_link_out_where_two_on_its_way_lead_out() {
    // `sub/part.silico` opened; then `sub` moved out and a link put in its place, and the
    // cache's own name there a link out too: both lead out, and the cause names the first,
    // `sub`, where the way leaves the workspace.
    let f = fixture();
    f.file("sub/part.silico", BOX);
    assert!(f.open("sub/part.silico", false).ok);
    let moved = f.outside.join("sub");
    std::fs::rename(f.work.join("sub"), &moved).unwrap();
    std::os::unix::fs::symlink(&moved, f.work.join("sub")).unwrap();
    let theirs = f.outside.join("cache");
    std::fs::create_dir(&theirs).unwrap();
    // Whatever the rebuild kept there, if anything, gone first.
    let _ = std::fs::remove_dir_all(moved.join(".silico-cache"));
    std::os::unix::fs::symlink(&theirs, moved.join(".silico-cache")).unwrap();
    refused_by_name(&f, "s1", "sub/part.silico", "sub");
}

#[test]
fn cache_clears_refusal_of_a_workspace_swapped_out_under_it_names_no_link_below_its_root() {
    // The workspace's root itself swapped for a link out after `part.silico` opened: the
    // cache leads out, but no link below the root does, so the cause can name none and
    // says only that a link on the way leads out.
    let f = fixture();
    f.file("part.silico", BOX);
    assert!(f.open("part.silico", false).ok);
    std::fs::rename(&f.work, f.root.join("work-was")).unwrap();
    std::os::unix::fs::symlink(&f.outside, &f.work).unwrap();
    let cleared = f.call("cache_clear", r#"{"session": "s1"}"#);
    assert!(!cleared.ok, "{}", cleared.text);
    let error = &crate::calls::envelope(&cleared)["errors"][0];
    assert_eq!(error["code"], "invalid_input");
    assert_eq!(
        error["message"],
        "the rebuild cache beside \"part.silico\" leads out of the workspace, through a link, so it isn't cleared"
    );
    assert_eq!(
        error["cause"],
        "a link on its way leads out of the workspace"
    );
    assert_eq!(error["parameter"], serde_json::Value::Null);
}

/// The entry-named files at `cache`: `ab/` and `cd/`, each holding one named by 62 hex
/// digits, as the cache names its entries.
fn plant_entries(cache: &Path) -> Vec<PathBuf> {
    ["ab", "cd"]
        .into_iter()
        .map(|sub| {
            std::fs::create_dir_all(cache.join(sub)).unwrap();
            let entry = cache.join(sub).join(crate::cache_control::NAME);
            std::fs::write(&entry, b"theirs").unwrap();
            entry
        })
        .collect()
}

#[test]
fn cache_clear_through_a_cache_directory_linked_out_of_the_workspace_removes_nothing() {
    // `.silico-cache` beside the document is a link to a directory outside, holding files
    // named as entries are: the session's engine got a stand-in that keeps nothing, and a
    // clear removes none of them and is refused, saying why (never `removed: 0`, as an
    // empty cache's), the link named from the workspace's root, never where it leads.
    let f = fixture();
    f.file("part.silico", BOX);
    let theirs = f.outside.join("cache");
    let planted = plant_entries(&theirs);
    std::os::unix::fs::symlink(&theirs, f.work.join(".silico-cache")).unwrap();
    assert!(f.open("part.silico", false).ok);
    let check = f.call(
        "check",
        r#"{"session": "s1", "model": "current", "fresh": true}"#,
    );
    assert!(check.ok, "{}", check.text);
    refused_by_name(&f, "s1", "part.silico", ".silico-cache");
    for entry in &planted {
        assert_eq!(std::fs::read(entry).unwrap(), b"theirs", "{entry:?}");
    }
    assert_eq!(crate::cache_control::entries(&theirs), planted);
    // Never opened, so nothing was written through it either.
    assert!(f.caches.lock().unwrap().is_empty());
}

#[test]
fn cache_clears_refusal_of_a_cache_linked_out_is_the_designs_example() {
    // The design's `bracket.silico`, its `.silico-cache` a link out: the refusal, written as
    // the error contract writes it, is the example's text byte for byte.
    use silico_core::command::wire::{Layout, ToWire, write};
    let f = fixture();
    f.file("bracket.silico", BOX);
    std::fs::create_dir(f.outside.join("cache")).unwrap();
    std::os::unix::fs::symlink(f.outside.join("cache"), f.work.join(".silico-cache")).unwrap();
    let s = answer(f.sessions.open("bracket.silico", false))
        .result
        .unwrap()
        .session;
    let problems = answer(f.sessions.cache_clear(&s)).result.unwrap_err();
    assert_eq!(problems.total(), 1);
    let text = write(&problems.errors()[0].to_wire(), Layout::Canonical).unwrap() + "\n";
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/contract/commands/examples/cache_clear/refused-leads-out.json");
    assert_eq!(text, std::fs::read_to_string(path).unwrap());
}

#[test]
fn cache_clear_after_its_directory_is_swapped_for_a_link_out_removes_nothing_through_it() {
    // A document in `sub/`, its cache opened inside the workspace and cleared there, named
    // from the workspace's root; then `sub` moved outside and a link to it put in its place:
    // the cache now leads out, and a clear removes nothing through it, refused, naming `sub`.
    let f = fixture();
    f.file("sub/part.silico", BOX);
    assert!(f.open("sub/part.silico", false).ok);
    let fresh = r#"{"session": "s1", "model": "current", "fresh": true}"#;
    assert!(f.call("check", fresh).ok);
    let cache = f.work.join("sub/.silico-cache");
    // One entry: the box, the document's one step.
    assert_eq!(crate::cache_control::entries(&cache).len(), 1);
    assert_eq!(
        cleared_by_name(&f, "s1"),
        serde_json::json!({"directory": "sub/.silico-cache", "removed": 1})
    );
    assert!(crate::cache_control::entries(&cache).is_empty());
    // Built anew, the entry kept again.
    assert!(f.call("check", fresh).ok);
    assert_eq!(crate::cache_control::entries(&cache).len(), 1);
    let moved = f.outside.join("sub");
    std::fs::rename(f.work.join("sub"), &moved).unwrap();
    std::os::unix::fs::symlink(&moved, f.work.join("sub")).unwrap();
    let kept = crate::cache_control::entries(&moved.join(".silico-cache"));
    assert_eq!(kept.len(), 1);
    refused_by_name(&f, "s1", "sub/part.silico", "sub");
    assert_eq!(
        crate::cache_control::entries(&moved.join(".silico-cache")),
        kept
    );
}

#[test]
fn cache_clear_of_a_stand_in_whose_documents_directory_is_swapped_out_removes_nothing() {
    let f = fixture();
    f.file("sub/part.silico", BOX);
    let theirs = f.outside.join("cache");
    std::fs::create_dir_all(&theirs).unwrap();
    let link = f.work.join("sub/.silico-cache");
    std::os::unix::fs::symlink(&theirs, &link).unwrap();
    assert!(f.open("sub/part.silico", false).ok);
    assert!(f.caches.lock().unwrap().is_empty());
    std::fs::remove_file(&link).unwrap();
    let moved = f.outside.join("sub");
    std::fs::rename(f.work.join("sub"), &moved).unwrap();
    std::os::unix::fs::symlink(&moved, f.work.join("sub")).unwrap();
    let planted = plant_entries(&moved.join(".silico-cache"));
    refused_by_name(&f, "s1", "sub/part.silico", "sub");
    for entry in &planted {
        assert_eq!(std::fs::read(entry).unwrap(), b"theirs", "{entry:?}");
    }
}

#[test]
fn cache_clear_of_a_cache_that_led_out_as_it_opened_and_is_inside_as_it_clears_clears_it() {
    // Whether a clear goes through is decided as it clears: `.silico-cache` a link out as the
    // session opens (its engine's cache a stand-in, writing nothing there), then the link
    // replaced by a directory inside the workspace holding two entries: the clear removes
    // them, as it would any cache inside the workspace, and what's outside is untouched.
    let f = fixture();
    f.file("part.silico", BOX);
    let theirs = f.outside.join("cache");
    let planted = plant_entries(&theirs);
    let link = f.work.join(".silico-cache");
    std::os::unix::fs::symlink(&theirs, &link).unwrap();
    assert!(f.open("part.silico", false).ok);
    // The stand-in: no cache opened.
    assert!(f.caches.lock().unwrap().is_empty());
    std::fs::remove_file(&link).unwrap();
    let inside = plant_entries(&link);
    assert_eq!(inside.len(), 2);
    assert_eq!(
        cleared_by_name(&f, "s1"),
        serde_json::json!({"directory": ".silico-cache", "removed": 2})
    );
    assert!(crate::cache_control::entries(&link).is_empty());
    assert_eq!(crate::cache_control::entries(&theirs), planted);
}
