//! Comparing a measured value with an expected one, to a relative tolerance, and a point
//! with one worked out by hand.
#![allow(dead_code)]

use super::numbers::relative_error;

/// Fails, saying `what` and both values, unless `got` is within `tolerance` of `want`,
/// relative to `want`.
pub fn assert_close(what: &str, got: f64, want: f64, tolerance: f64) {
    assert!(
        relative_error(got, want) <= tolerance,
        "{what}: got {got}, want {want} (relative error {:e})",
        relative_error(got, want)
    );
}

/// How far a point worked out by hand may be from where OCCT puts it, in millimetres.
pub const NEAR: f64 = 1e-9;

/// Fails, saying `what` and both points, unless `got` is within [`NEAR`] of `want` along
/// each axis.
pub fn assert_near(what: &str, got: [f64; 3], want: [f64; 3]) {
    let off = (0..3).map(|i| (got[i] - want[i]).abs()).fold(0.0, f64::max);
    assert!(off <= NEAR, "{what}: got {got:?}, want {want:?}");
}
