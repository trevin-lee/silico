//! What the crate's unit tests share: a block opened in a session on the fake kernel.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use silico_core::cache::Cache;
use silico_core::command::{SessionId, Sessions};
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::kernel::{Clients, Op};
use silico_core::sketch::SketchSolver;
use silico_core::{Error, ErrorCode};

/// A block, the M2.1 example's.
pub const BLOCK: &str = r#"{
  "silico": 1,
  "units": {"length": "mm", "resolution": "1nm"},
  "naming": 11,
  "features": [
    {"id": "k7f2qx3m", "type": "box", "v": 1, "name": "Block", "position": [0, 0, 0], "length": 40, "width": 20, "height": 10}
  ]
}
"#;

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
    let kernel = Arc::new(FakeKernel::new(1).unwrap());
    let refuses = Arc::clone(refusing);
    kernel.refuse(move |op| {
        (matches!(op, Op::Tessellate { .. }) && refuses.load(Ordering::SeqCst))
            .then(|| Error::new(ErrorCode::WorkerCrashed, "the worker crashed meshing"))
    });
    let secret = dir.path().join("secret");
    let solver = FakeSketches::new();
    let sessions = Arc::new(Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    ));
    let session = sessions.open(&path, false).wait().result.unwrap().session;
    (dir, sessions, session)
}
