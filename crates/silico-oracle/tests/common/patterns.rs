//! For the pattern oracle's tests (M6.4): a pattern file of their own, written and loaded.
#![allow(dead_code)]

use silico_oracle::features::{self, Cases};

/// A document of `features` (JSON, after the header), under scheme 11.
pub fn document(features: &str) -> Vec<u8> {
    format!(
        "{{\"silico\": 1, \"units\": {{\"length\": \"mm\", \"resolution\": \"1nm\"}}, \"naming\": 11, \"features\": [{features}]}}"
    )
    .into_bytes()
}

/// The document of `text` loaded as the pattern file of a directory of its own.
pub fn load(text: &str) -> Result<Option<Cases>, String> {
    // A directory of each call's own (tests run at once), removed however the call ends.
    let temp = tempfile::Builder::new()
        .prefix("silico-pattern-cases-")
        .tempdir()
        .unwrap();
    std::fs::write(temp.path().join(features::PATTERNS), document(text)).unwrap();
    features::load_patterns(temp.path())
}
