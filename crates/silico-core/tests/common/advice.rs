//! What every refused boolean's suggestion ends with, written out by hand, not taken from
//! the function that writes it (`silico_protocol::boolean_advice`), so a test holds each
//! suggestion whole. The crates' own unit tests, which can't load this, write it out again.

/// What can go wrong with any boolean, after "this can" or "This can also".
pub const LEVEL: &str = "happen where two faces are nearly level with each other, here or earlier in the part. If they're meant to be level, give both the same value: one parameter, expression, or dimension, or numbers typed to 6 decimals. If they're meant to be apart, set them further apart.";

/// A suggestion whose own advice is `first`.
pub fn advice(first: &str) -> String {
    format!("{first}. This can also {LEVEL}")
}
