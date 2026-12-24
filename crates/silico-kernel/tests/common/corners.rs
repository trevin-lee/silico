//! Where a boolean ends a straight edge off its corner (docs/ports/booleans.md, "Corners left
//! open").
//!
//! With FreeCAD's fuzzy value OCCT takes whatever is within it as touching, so a new edge can
//! end short of its corner, or past it, by anything within the tolerance that corner grows
//! to. A face is measured along its boundary, across from one side of it, so an end `g` off
//! its corner leaves the boundary of each of the edge's two faces open by `g`, and the face's
//! area off by at most `g` times how far the face reaches across there. Its share of the
//! volume, a third of its area times its height over a point inside the solid, is off by a
//! third of that times that height.

use silico_protocol::EdgeDescription;
use silico_protocol::vec3::{norm, sub};

/// How far a straight edge's ends are off its corners: how much its length differs from its
/// corners' span, and twice how far its middle is from theirs. So twice how far one end is
/// along the edge, or once across it, if the other is at its corner; and none, to rounding,
/// if both are.
pub fn gap(edge: &EdgeDescription) -> f64 {
    let span = norm(sub(edge.end, edge.start));
    (edge.length - span).abs() + 2.0 * middle_off(edge)
}

/// How far an edge's middle is from the middle of its corners.
pub fn middle_off(edge: &EdgeDescription) -> f64 {
    let middle = [0, 1, 2].map(|k| f64::midpoint(edge.start[k], edge.end[k]));
    norm(sub(edge.middle, middle))
}
