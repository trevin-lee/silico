//! The fake kernel's sessions and the block, shared by the integration tests
//! (`tests/common`) and the crate's unit tests (`src/testing.rs`, which includes this file).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use silico_core::cache::Cache;
use silico_core::command::Sessions;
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

/// Sessions on the fake kernel, its meshing refused while `refusing` is set.
pub fn sessions(
    dir: &std::path::Path,
    refusing: &Arc<AtomicBool>,
) -> Arc<Sessions<impl Clients + use<>>> {
    let kernel = Arc::new(FakeKernel::new(1).unwrap());
    let refuses = Arc::clone(refusing);
    kernel.refuse(move |op| {
        (matches!(op, Op::Tessellate { .. }) && refuses.load(Ordering::SeqCst))
            .then(|| Error::new(ErrorCode::WorkerCrashed, "the worker crashed meshing"))
    });
    let secret = dir.join("secret");
    let solver = FakeSketches::new();
    Arc::new(Sessions::with_stand_ins(
        kernel,
        move |cache| Cache::with_secret(cache, &secret),
        move || Ok(Box::new(solver.clone()) as Box<dyn SketchSolver>),
    ))
}
