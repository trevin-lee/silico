//! For the tests of a rebuild, on the fake kernel and the real one: what it made of a feature.
#![allow(dead_code)]

use silico_core::Error;
use silico_core::document::FeatureId;
use silico_core::recompute::{FeatureOutcome, Model};

/// `feature`'s failure.
#[track_caller]
pub fn failed(model: &Model, feature: &str) -> Error {
    match model.outcome(&FeatureId::new(feature).unwrap()) {
        Some(FeatureOutcome::Failed(error)) => error.clone(),
        other => panic!("{feature}: {other:?}"),
    }
}
