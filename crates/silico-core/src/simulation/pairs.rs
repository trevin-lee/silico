//! Numbers held as pairs of doubles, which carry about 32 digits to a double's 16. What an
//! answer misses its loads by is worked in them ([`Deck::missed`](super::Deck::missed)): in
//! doubles, a thin part's would be mostly the rounding of working it out.
//!
//! The arithmetic is Dekker's and Knuth's, made of sums, products, and quotients of doubles,
//! each rounded as IEEE 754 has it, so its bits are the same on every platform. It asks for
//! no fused multiply-add, which x86-64 has only as a call of a library's. A number past 10³⁰⁰
//! comes out as one that isn't finite.

use std::ops::{Add, Div, Mul, Sub};

/// `high` + `low`, where `high` is the double nearest to that.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Pair {
    pub high: f64,
    pub low: f64,
}

impl Pair {
    /// a + b, to the bit.
    fn sum(a: f64, b: f64) -> Self {
        let high = a + b;
        let of_b = high - a;
        Self {
            high,
            low: (a - (high - of_b)) + (b - of_b),
        }
    }

    /// a · b, to the bit: each is split into two halves, whose products have no rounding.
    fn product(a: f64, b: f64) -> Self {
        let high = a * b;
        let ([a, a_left], [b, b_left]) = (halves(a), halves(b));
        Self {
            high,
            low: ((a * b - high) + a * b_left + a_left * b) + a_left * b_left,
        }
    }

    /// `high` + `low`, where `high` is the larger by far, put as a pair is.
    fn settled(high: f64, low: f64) -> Self {
        let sum = high + low;
        Self {
            high: sum,
            low: low - (sum - high),
        }
    }
}

/// `a` as two doubles of 26 bits each.
fn halves(a: f64) -> [f64; 2] {
    // 2²⁷ + 1.
    let carried = 134_217_729.0 * a;
    let upper = carried - (carried - a);
    [upper, a - upper]
}

impl From<f64> for Pair {
    fn from(high: f64) -> Self {
        Self { high, low: 0.0 }
    }
}

impl Add for Pair {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let high = Self::sum(self.high, other.high);
        let low = Self::sum(self.low, other.low);
        let sum = Self::settled(high.high, high.low + low.high);
        Self::settled(sum.high, sum.low + low.low)
    }
}

impl Sub for Pair {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + Self {
            high: -other.high,
            low: -other.low,
        }
    }
}

impl Mul for Pair {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let whole = Self::product(self.high, other.high);
        let across = self.high * other.low + self.low * other.high;
        Self::settled(whole.high, whole.low + across)
    }
}

impl Mul<f64> for Pair {
    type Output = Self;

    fn mul(self, by: f64) -> Self {
        let whole = Self::product(self.high, by);
        Self::settled(whole.high, whole.low + self.low * by)
    }
}

impl Div for Pair {
    type Output = Self;

    /// By long division, a double of the quotient at a time.
    fn div(self, by: Self) -> Self {
        let first = self.high / by.high;
        let left = self - by * first;
        let second = left.high / by.high;
        let left = left - by * second;
        Self::settled(first, second) + Self::from(left.high / by.high)
    }
}
