//! For the document tests on the real kernel: documents rebuilt on a pool of kernel workers,
//! their sketches solved as stored by the fake sketch solver.
#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use silico_core::document::FeatureId;
use silico_core::fake::FakeSketches;
use silico_core::pool::KernelPool;
use silico_core::recompute::{Model, Recompute};

use super::pattern_docs;

pub const WORKER: &str = env!("CARGO_BIN_EXE_silico-kernel-worker");

/// Long enough for any rebuild here, so one that hangs fails instead.
pub const HANG: Duration = Duration::from_secs(300);

/// A helix's volume against Pappus's, at scale 1 (section 7.8): only the helix tests
/// (helix_documents, adversarial_helix_documents) use it.
pub const VOLUME: f64 = 1e-5;

/// A rebuild on two kernel workers.
pub fn engine() -> Recompute<KernelPool> {
    let pool = KernelPool::start_workers(Path::new(WORKER), 2).unwrap();
    Recompute::new(pool).with_sketches(FakeSketches::new())
}

/// `features` rebuilt and published.
pub fn built(features: &[String]) -> Arc<Model> {
    pattern_docs::published(&engine(), features, HANG)
}

pub fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

/// The face, edge, and vertex counts of `feature`'s solid.
#[track_caller]
pub fn assert_counts(model: &Model, feature: &str, counts: [u32; 3]) {
    let s = pattern_docs::summary(model, feature);
    assert_eq!([s.faces, s.edges, s.vertices], counts, "{feature}");
}
