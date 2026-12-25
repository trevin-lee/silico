//! The simulation worker's tests, as one test program: the real worker, driven by the core's
//! client, with a small program in the solver's place
//! (src/bin/silico-simulation-test-program.rs).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/bench.rs"]
mod bench;
#[path = "../../silico-core/tests/common/test_programs.rs"]
mod test_programs;
#[path = "../../silico-kernel/tests/common/wait.rs"]
mod wait;

#[path = "left_behind.rs"]
mod left_behind;
#[path = "solve.rs"]
mod solve;
#[path = "worker.rs"]
mod worker;

/// Every file in tests/ is built: this crate lists its test programs (`autotests = false`),
/// so a new file must be added as a module of one, or as one, or it would never run.
#[test]
fn every_test_file_is_built() {
    test_programs::assert_every_test_file_is_built(env!("CARGO_MANIFEST_DIR"));
}
