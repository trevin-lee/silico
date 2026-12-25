//! How far OCCT's booleans reach with FreeCAD's fuzzy value, by hand, and where one ends a
//! straight edge off its corner (docs/ports/booleans.md, "What the fuzzy value merges" and
//! "Corners left open").
//!
//! OCCT takes whatever is within its reach as touching, so a new edge can end short of its
//! corner, or past it, by anything within the tolerance that corner grows to. A face is
//! measured along its boundary, across from one side of it, so an end `g` off its corner
//! leaves the boundary of each of the edge's two faces open by `g`, and the face's area off
//! by at most `g` times how far the face reaches across there. Its share of the volume, a
//! third of its area times its height over a point inside the solid, is off by a third of
//! that times that height.

use silico_protocol::EdgeDescription;
use silico_protocol::vec3::{norm, sub};

/// OCCT's confusion, `Precision::Confusion()`: points closer than this are one point to it,
/// and every input's elements carry it as their tolerance. Elements a hair further apart are
/// two, but within both tolerances OCCT merges them anyway, and can be wrong with no fuzzy
/// value at all (`adversarial_copies.rs`'s fifth counterexample, 1.01e-7 apart).
pub const CONFUSION: f64 = 1e-7;

/// A boolean's fuzzy value: 1e-6 of the diagonal of the box round every input, `sides` its
/// sides (FreeCAD 1.1.3's automatic value).
pub fn fuzzy_of(sides: [f64; 3]) -> f64 {
    1e-6 * norm(sides)
}

/// How far a boolean reaches under the fuzzy value `fuzzy`: `BOPDS_DS::Init` adds half of it
/// to every element's own tolerance, so two elements interfere within `fuzzy` and both
/// tolerances.
pub fn reach_of(fuzzy: f64) -> f64 {
    fuzzy + 2.0 * CONFUSION
}

/// How far a straight edge's two ends are off its corners, added up. Its length differs from
/// its corners' span by the difference of its ends' offsets along it, and its middle is off
/// theirs by half the offsets' sum, so along the edge this is exact. Across it, it's the
/// offsets' sum: two ends off to opposite sides, the edge turned about its middle, read as
/// none (and a description says nothing that would tell).
pub fn ends_off(edge: &EdgeDescription) -> f64 {
    longer(edge).abs().max(2.0 * middle_off(edge))
}

/// How far the farther of a straight edge's two ends is off its corner: exact along the edge;
/// across it, if only one end is, half of it; and with both off at a slant, up to √2 times it
/// (both at 45° to the edge, outward and to one side).
pub fn farther_end_off(edge: &EdgeDescription) -> f64 {
    longer(edge).abs() / 2.0 + middle_off(edge)
}

/// How much longer an edge is than its corners are apart.
fn longer(edge: &EdgeDescription) -> f64 {
    edge.length - norm(sub(edge.end, edge.start))
}

/// How far an edge's middle is from the middle of its corners.
fn middle_off(edge: &EdgeDescription) -> f64 {
    let middle = [0, 1, 2].map(|k| f64::midpoint(edge.start[k], edge.end[k]));
    norm(sub(edge.middle, middle))
}
