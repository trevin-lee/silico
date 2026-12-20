//! `fake_rebuild`'s rebuild for features as `String`s in `pattern_docs`'s document (naming
//! scheme 11), where `fake_rebuild` takes `&str`s in `sweeps`'s (which names no scheme): the
//! fake kernel and the fake sketch solver, and a document of features published by it.
#![allow(dead_code)]

use std::sync::Arc;

use silico_core::fake::FakeKernel;
use silico_core::recompute::{Model, Recompute};

pub use super::fake_rebuild::engine;
use super::model::WAIT;

pub fn published(engine: &Recompute<FakeKernel>, features: &[String]) -> Arc<Model> {
    super::pattern_docs::published(engine, features, WAIT)
}
