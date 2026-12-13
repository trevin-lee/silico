//! For the draft's tests (draft.rs, adversarial_draft.rs): the neutral plane's usual axes,
//! angles, boxes, and the integral every volume by hand is worked from.

use silico_kernel::{Primitive, Shape, make};

pub const ORIGIN: [f64; 3] = [0.0, 0.0, 0.0];
pub const UP: [f64; 3] = [0.0, 0.0, 1.0];
pub const ALONG_X: [f64; 3] = [1.0, 0.0, 0.0];

pub fn radians(degrees: f64) -> f64 {
    degrees.to_radians()
}

/// tan 5°, the lean of a side drafted 5°.
pub fn t5() -> f64 {
    libm::tan(radians(5.0))
}

/// A `dx` by `dy` by `dz` box from the origin.
pub fn block(dx: f64, dy: f64, dz: f64) -> Shape {
    make(&Primitive::Box { dx, dy, dz }).unwrap()
}

/// The integral from `lo` to `hi` of the polynomial `poly` (coefficients from the constant).
pub fn integral(poly: &[f64], lo: f64, hi: f64) -> f64 {
    // Each term's powers by multiplication: `powi` isn't bit-identical across platforms.
    let (mut h, mut l, mut sum) = (hi, lo, 0.0);
    for (k, c) in (1u32..).zip(poly) {
        sum += c * (h - l) / f64::from(k);
        h *= hi;
        l *= lo;
    }
    sum
}
