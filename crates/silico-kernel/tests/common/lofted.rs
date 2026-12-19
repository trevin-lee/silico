//! For the loft's document tests on the real kernel (loft_documents.rs,
//! adversarial_loft_documents.rs; docs/ports/loft.md): what a rebuild made of a feature.
#![allow(dead_code)]

use silico_core::recompute::{FeatureOutcome, Model};

use super::sweeps::id;

/// A built feature's volume, faces, edges, and vertices, and whether its solid is valid.
pub fn built(model: &Model, feature: &str) -> (f64, u32, u32, u32, bool) {
    match model.outcome(&id(feature)) {
        Some(FeatureOutcome::Built { built, .. }) => {
            let summary = built.summary().unwrap();
            (
                summary.volume,
                summary.faces,
                summary.edges,
                summary.vertices,
                summary.valid,
            )
        }
        other => panic!("{feature}: {other:?}"),
    }
}

/// `actual` within `relative` of `expected`.
pub fn near(what: &str, actual: f64, expected: f64, relative: f64) {
    assert!(
        (actual - expected).abs() <= relative * expected.abs(),
        "{what}: {actual} against {expected}"
    );
}
