//! What the crate's unit tests share: a block opened in a session on the fake kernel, from
//! the integration tests' own (`tests/common/fake.rs`).

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use silico_core::command::{SessionId, Sessions};
use silico_core::kernel::Clients;

#[path = "../tests/common/fake.rs"]
mod fake;
pub use fake::{BLOCK, sessions};

/// The block opened in a session on the fake kernel, its meshing refused while
/// `refusing` is set; and its directory, held so it stays.
pub fn opened(
    refusing: &Arc<AtomicBool>,
) -> (
    tempfile::TempDir,
    Arc<Sessions<impl Clients + 'static>>,
    SessionId,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("block.silico");
    std::fs::write(&path, BLOCK).unwrap();
    let sessions = fake::sessions(dir.path(), refusing);
    let session = sessions.open(&path, false).wait().result.unwrap().session;
    (dir, sessions, session)
}

/// The block of `session` made `length` mm long, in a transaction left open: an edit its file
/// hasn't.
pub fn edit<P: Clients + 'static>(sessions: &Sessions<P>, session: &SessionId, length: u32) {
    sessions.begin(session).wait().result.unwrap();
    let revision = sessions.status(session).session.unwrap().revision;
    let text = BLOCK.replace("\"length\": 40", &format!("\"length\": {length}"));
    let edited = sessions.replace_text(session, revision, text);
    edited.wait().result.unwrap();
}
