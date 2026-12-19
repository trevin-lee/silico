//! For the feature tests on the fake kernel: a rebuild on it and the fake sketch solver, a
//! document of features (as `sweeps` writes one) published by it, and what it made of each.
#![allow(dead_code)]

use std::sync::Arc;

use silico_core::Error;
use silico_core::fake::{FakeKernel, FakeSketches};
use silico_core::recompute::{FeatureOutcome, Model, Recompute, RunOutcome};

use super::model::WAIT;
use super::sweeps::{checked_document, id};

pub fn engine() -> Recompute<FakeKernel> {
    Recompute::new(FakeKernel::new(2).unwrap()).with_sketches(FakeSketches::new())
}

pub fn published(engine: &Recompute<FakeKernel>, features: &[&str]) -> Arc<Model> {
    match engine.start(checked_document(features)).wait_timeout(WAIT) {
        Ok(Ok(RunOutcome::Published(model))) => model,
        Ok(other) => panic!("not published: {other:?}"),
        Err(_) => panic!("the recompute didn't finish"),
    }
}

/// Whether `feature` was built.
pub fn built(model: &Model, feature: &str) -> bool {
    matches!(
        model.outcome(&id(feature)),
        Some(FeatureOutcome::Built { .. })
    )
}

/// `feature`'s failure.
pub fn failed(model: &Model, feature: &str) -> Error {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}
