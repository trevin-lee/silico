//! What a mesher is asked for (docs/design/simulation.md, sections 1.5 and 5.1).

use crate::document::{Fingerprint, Length, Measure};

/// The four sizes of a mesh. A mesher has none of its own, so these and the body's shape are
/// all a mesh is made from. What's asked for is what's shown: a length is rounded once, to
/// the nanometre, before either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sizes {
    /// The greatest element's.
    pub size: Length,
    /// The least that a small feature or a tight curve may make one.
    pub least: Length,
    /// How many go round a full turn of a curve.
    pub per_turn: u32,
    /// How much larger one may be for each millimetre away from a small one, in millimetres.
    pub growth: f64,
}

/// How many times the least size goes into the greatest.
const LEAST_IN_SIZE: i64 = 5;
const PER_TURN: u32 = 12;
const GROWTH: f64 = 0.3;

impl Sizes {
    /// The sizes a study's `size` asks for: its own length, or [`automatic_size`]'s.
    pub fn new(size: Length) -> Self {
        // To the nearest nanometre, and up from halfway between two.
        let up = i64::from(size.nm() % LEAST_IN_SIZE * 2 >= LEAST_IN_SIZE);
        let least = size.nm() / LEAST_IN_SIZE + up;
        Self {
            size,
            // A mesher takes 0 for no least size, and follows every small feature.
            least: Length::from_nm(least.max(1)),
            per_turn: PER_TURN,
            growth: GROWTH,
        }
    }
}

/// The size `automatic` is for a body, by what its fingerprint measures: the larger of
/// ∛volume ÷ 10 and √area ÷ 50. None where that's no length of a document's: of nothing, or
/// past the longest.
pub fn automatic_size(body: &Fingerprint) -> Option<Length> {
    let measured = |measure: Measure| measure.millionths() as f64 / 1e6;
    // Not `f64::cbrt`, whose last bit is each platform's own, and one bit makes another mesh.
    let by_volume = libm::cbrt(measured(body.volume)) / 10.0;
    let by_area = measured(body.area).sqrt() / 50.0;
    Length::rounded(by_volume.max(by_area)).filter(|size| size.nm() > 0)
}
