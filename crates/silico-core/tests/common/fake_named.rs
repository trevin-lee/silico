//! For the feature tests on the fake kernel under the naming scheme `pattern_docs` writes:
//! a rebuild on the fake kernel and the fake sketch solver, and a document of features
//! published by it.
#![allow(dead_code)]

use std::sync::Arc;
use std::time::Duration;

use silico_core::fake::FakeKernel;
use silico_core::recompute::{Model, Recompute};

pub use super::fake_rebuild::engine;

pub fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, Duration::from_secs(60))
}
