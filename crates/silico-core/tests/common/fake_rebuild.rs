//! For the feature tests on the fake kernel: a rebuild on it and the fake sketch solver, a
//! document of features (as `sweeps` writes one) published by it, and which it built.
#![allow(dead_code)]

use std::sync::Arc;

use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::{FeatureOutcome, Model, Recompute};

use super::sweeps::{checked_document, id};

/// On the fake kernel, and the fake sketch solver: a core test never needs the sketch
/// worker's binary (found by the council: two tests ran whatever build of it `target/` held,
/// or failed without one).
pub fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

pub fn published(engine: &Recompute<FakeKernel>, features: &[&str]) -> Arc<Model> {
    super::model::published(engine, checked_document(features))
}

/// Whether `feature` was built.
pub fn built(model: &Model, feature: &str) -> bool {
    matches!(
        model.outcome(&id(feature)),
        Some(FeatureOutcome::Built { .. })
    )
}
