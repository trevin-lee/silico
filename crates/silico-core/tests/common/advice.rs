//! What every refused boolean's suggestion ends with, written out by hand, not taken from
//! the function that writes it (`silico_protocol::boolean_advice`), so a test holds each
//! suggestion whole. The crates' own unit tests, which can't load this, write it out again.

/// What can go wrong with any boolean, after "two nearly level faces can" (or "can also").
pub const LEVEL: &str = "do this, here or earlier in the part. If they should be level, give both the same value, to 6 decimals; if not, set them further apart.";

/// A suggestion whose own advice is `first`.
pub fn advice(first: &str) -> String {
    format!("{first}. Two nearly level faces can also {LEVEL}")
}
