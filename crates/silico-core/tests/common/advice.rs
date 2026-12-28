//! What every refused boolean's suggestion ends with, written out by hand, so a test holds
//! each suggestion whole and these words are held in one place (the core's are
//! `silico_protocol::boolean_advice`'s).

/// What can go wrong with any boolean, after "this can" or "This can also".
pub const LEVEL: &str = "happen where two faces are nearly level with each other, here or earlier in the part. If they're meant to be level, give both the same value: one parameter, expression, or dimension, or numbers typed to 6 decimals. If they're meant to be apart, set them further apart.";

/// A suggestion whose own advice is `first`.
pub fn advice(first: &str) -> String {
    format!("{first}. This can also {LEVEL}")
}
