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

/// Whether `message` refuses what changes nothing (S7: a result whose volume is its base's to
/// within 1e-9 of it, or went the wrong way), of any feature that joins or cuts a base: "no
/// smaller" or "no larger" where no change was measured, or a change too small for the volume
/// to tell. By the message, as nothing else in the error tells it from another
/// `kernel_failed`.
pub fn changed_nothing(message: &str) -> bool {
    [
        " no smaller: ",
        " no larger: ",
        " that its volume can tell: ",
    ]
    .iter()
    .any(|said| message.contains(said))
}
