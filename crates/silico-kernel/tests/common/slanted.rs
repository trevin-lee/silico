//! A slanted hole through a tube (docs/ports/booleans.md, "Known wrong results"), its volumes
//! by hand, for `slanted_cut.rs` and `slanted_cut_documents.rs`. The tube's walls are 65 and 75
//! from the z axis, |z| < 500; the rod is 50 in radius, its axis leaning 13° from z towards x
//! through (0, 50, `along`), so its side touches the plane y = 0, which holds the tube's axis.
//!
//! What the rod shares with a solid cylinder of radius ρ about z is ∫ over y from 0 to ρ of
//! the area where |x| < √(ρ² − y²), |z| < 500, and |x cos 13° − (z − along) sin 13°| < w, with
//! w = √(50² − (y − 50)²) the rod's half-width at y. At each x that's z from
//! (x cos 13° − w) / sin 13° + along to (x cos 13° + w) / sin 13° + along, each end held to
//! ±500, and an end held so integrates over x in closed form. The integral over y runs in t,
//! y = ρ (1 − cos t) / 2, which leaves no square root's end at 0 or at ρ.
// Each of the two files reads part of it.
#![allow(dead_code)]

use std::f64::consts::PI;

use silico_kernel::BooleanOp;
use silico_protocol::ShapeSummary;

use super::quadrature::integral;

/// The tube's walls, the rod's radius, and half the tube's length.
pub const BORE: f64 = 65.0;
pub const OUTSIDE: f64 = 75.0;
pub const ROD: f64 = 50.0;
pub const HALF_TUBE: f64 = 500.0;
/// The rod's length, past the tube's ends by far.
pub const ROD_LENGTH: f64 = 4000.0;
/// The rod's lean from the tube's axis, in degrees.
pub const LEAN: f64 = 13.0;

/// How near a volume must be to its value by hand, relatively. With the rod slid to 121 places
/// along the tube, OCCT's right ones came within 3e-5, inside what the fuzzy value allows
/// (8.5e-4: its 4.05e-3 times the cut's area); the least of its wrong ones here is 6.7% off.
const ASKED: f64 = 1e-4;

/// The tube: π (75² − 65²) · 1000.
pub fn tube_volume() -> f64 {
    PI * (OUTSIDE * OUTSIDE - BORE * BORE) * 2.0 * HALF_TUBE
}

/// The rod: π · 50² · 4000.
pub fn rod_volume() -> f64 {
    PI * ROD * ROD * ROD_LENGTH
}

/// What the rod, slid `along` the tube, shares with a solid cylinder of `radius` as long as
/// the tube, as the file's head has it.
fn shared_with_solid(radius: f64, along: f64) -> f64 {
    let lean = LEAN.to_radians();
    let (sin, cos) = (libm::sin(lean), libm::cos(lean));
    // ∫ of z held to ±500, over z.
    let held = |z: f64| {
        if z.abs() < HALF_TUBE {
            z * z / 2.0
        } else {
            HALF_TUBE * (z.abs() - HALF_TUBE / 2.0)
        }
    };
    integral(0.0, PI, 1000, |t| {
        let y = radius * (1.0 - libm::cos(t)) / 2.0;
        let x = (radius * radius - y * y).sqrt();
        let half_width = (ROD * ROD - (y - ROD) * (y - ROD)).sqrt();
        // The rod's side `w` off its axis, over x from −x to x: dx = tan 13° dz.
        let end = |w: f64| {
            let z = |x: f64| (x * cos + w) / sin + along;
            (held(z(x)) - held(z(-x))) * sin / cos
        };
        (end(half_width) - end(-half_width)) * radius * libm::sin(t) / 2.0
    })
}

/// What `op` of the tube and the rod slid `along` it measures by hand, and what OCCT's known
/// wrong answer does: it cuts the outside and leaves the bore whole, so it takes the rod to
/// share with the tube what it shares with a solid cylinder of the tube's outside.
pub fn right_and_wrong(op: BooleanOp, along: f64) -> [f64; 2] {
    let of_solid = shared_with_solid(OUTSIDE, along);
    [of_solid - shared_with_solid(BORE, along), of_solid].map(|shared| match op {
        BooleanOp::Common => shared,
        BooleanOp::Cut => tube_volume() - shared,
        BooleanOp::Fuse => tube_volume() + rod_volume() - shared,
    })
}

/// What `got`, `op` of the tube and the rod slid `along` it, misses: nothing if it's valid and
/// its volume the one by hand or, where it `may_be_known`, OCCT's known wrong answer's, so a
/// fixed OCCT passes and any other value fails.
pub fn miss(
    what: &str,
    got: &ShapeSummary,
    op: BooleanOp,
    along: f64,
    may_be_known: bool,
) -> Option<String> {
    let [right, wrong] = right_and_wrong(op, along);
    let is = |want: f64| (got.volume - want).abs() <= ASKED * want;
    let held = is(right) || (may_be_known && is(wrong));
    (!(got.valid && held))
        .then(|| format!("{what}: {got:?} for {right} (OCCT's known wrong answer: {wrong})"))
}
