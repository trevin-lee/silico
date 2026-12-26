//! An edge's two sides ([`crate::Op::EdgeSides`], docs/design/simulation.md, section 8): at a
//! point of the edge, each of its two faces' outward normal there, and the way into that face
//! from the edge. A worker answers with those four directions and judges nothing: whether the
//! edge is a sharp inner one, and the angle inside the body between its faces, are the core's
//! to work out from them.

use serde::{Deserialize, Serialize};

use crate::distance::{check_element, check_point};
use crate::vec3::{cross, dot, norm};
use crate::{ElementRef, MAX_POINT_COORDINATE, NORMAL_LENGTH_TOLERANCE, Refusal};

/// An edge's two sides at `at`, the edge's own point nearest the one asked about, in order of
/// their faces' numbers. A face that closes on itself along the edge (a cylinder, at its seam)
/// is both sides, first the one it has where the edge runs along its own curve. A closed edge
/// that meets itself at a corner has other sides at that point where its curve starts than
/// where it ends: asked there exactly, they're the start's, and a hair back from it along the
/// end they're the end's.
///
/// Each normal is within a hundredth of a degree of what the face's surface has at `at`, and so
/// is the edge's own direction, which each way in is square to, of what its curve has; so the
/// angle between the faces is within two hundredths. Where one can't be told that near, no side
/// is given ([`SidesTrouble::NoNormal`], [`SidesTrouble::NoDirection`]). An edge that's
/// approximated runs a little out of its faces, which puts the angle out by half a degree more
/// at most, or no side is given. What isn't seen is an edge that ends in a hook, a hair long,
/// running straight back within several degrees (over a crease as sharp as a blade): each way in
/// is then the way out.
///
/// Where a surface closes to a point, or two of its sides run on into one another at its corner,
/// its normal there is told from a little way along the edge, in the first eighth of the piece of
/// a spline that's beside the point. What it has only nearer the point than that isn't seen:
///
/// - where it's no wider than 4e-5 mm for each degree of a spline across it and each of its
///   pieces across, and as much more as its weights are uneven, which a file's five decimals
///   could turn over (one of fewer can still turn such a corner over);
/// - far from the origin, where it's no wider than 1e-10 of how far that is, for each degree and
///   each piece again (1e-5 mm at 1e5 mm, for one of each), and more for one that's weighted
///   unevenly, or of more than the third degree either way;
/// - where it isn't quite a point, its poles in a file a hair apart or its profile a hair past its
///   axis: where it's narrower than as much as 50,000 such hairs, for each degree and each piece
///   again.
///
/// A wall that goes to and fro among the four places it's told from could be told wrong by
/// chance; one of ten million random ones was, by 0.012° (docs/design/simulation.md, section 8).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeSides {
    pub at: [f64; 3],
    pub sides: [EdgeSide; 2],
}

/// One side of an edge at a point: `face`, numbered from 1 in `TopExp::MapShapes` order, its
/// unit `normal` there, out of the body, and `into`, the unit vector along the face from the
/// edge into it, square to both the edge and the normal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EdgeSide {
    pub face: u32,
    pub normal: [f64; 3],
    pub into: [f64; 3],
}

/// Why an edge's sides can't be given at a point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SidesTrouble {
    /// The edge is a point, as where a surface closes (a sphere's pole, a cone's tip): it has
    /// no direction, so nothing is a side of it.
    Degenerate,
    /// The edge has `sides` sides, not two: none on no face, one where the shape is open, or
    /// more where solids touch along it. A face that closes on itself there is two of them.
    NotTwo { sides: u32 },
    /// The point is `distance` mm from the edge, too far to be on it. One is on it within
    /// `tolerance` of it, or within `vertex_tolerance` of the vertex the point is nearest
    /// (`tolerance` again, for an edge with no vertices).
    Off {
        distance: f64,
        tolerance: f64,
        vertex_tolerance: f64,
    },
    /// The edge has no direction at the point that can be told, though it isn't a point:
    /// rounding may have turned it (one 1e-5 mm long, 1e6 mm from the origin), or its curve
    /// turns too fast there, or it's turned so far from where its faces cross that the angle
    /// between them could be out by over half a degree, as in a hook that OCCT can leave at the end of an
    /// edge it approximates.
    NoDirection,
    /// `face` has no normal at the point that can be told, nor one it tends to along the edge:
    /// its surface is closed to a point all along it, or it's so thin beside the point that
    /// rounding, or how rough the body is, may have turned what's read of it, or it turns too
    /// fast there.
    NoNormal { face: u32 },
}

/// Why the sides of the edge numbered `edge` can't be asked for at `point`, if they can't
/// ([`crate::Op::EdgeSides`]): the edge is numbered 0, which numbers nothing (edges are
/// numbered from 1), or the point isn't finite or is past [`MAX_POINT_COORDINATE`] of the
/// origin along an axis; the edge's reason first. The core's request, the worker, and the
/// fake kernel each refuse by it.
pub fn check_edge_sides(edge: u32, point: [f64; 3]) -> Result<(), Refusal> {
    check_element(ElementRef::edge(edge), "edge")?;
    check_point(point)
}

impl EdgeSides {
    /// What's wrong with it, if it's no edge's sides: a point that isn't finite or is past
    /// [`MAX_POINT_COORDINATE`] of the origin along an axis, a face numbered 0 or out of order,
    /// a direction that isn't a unit vector (within [`NORMAL_LENGTH_TOLERANCE`]), a way into a
    /// face that isn't square to its normal, or two faces that don't run along the edge
    /// against each other. A solid's do, seen each from outside; where they run the same way
    /// one of them is inside out, and nothing read from its normal would be true. Which way is
    /// all that's asked: an edge OCCT only approximates lies a little out of its own faces, so
    /// the two aren't quite opposite there.
    ///
    /// The worker checks what it answers by it, and the core what it's given. The core has no
    /// shape, so it can't check that `at` is on the edge asked about.
    pub fn fault(&self) -> Option<String> {
        // Written so NaN fails.
        if !self.at.iter().all(|c| c.abs() <= MAX_POINT_COORDINATE) {
            return Some(format!(
                "its point {:?} isn't within {MAX_POINT_COORDINATE} mm of the origin",
                self.at
            ));
        }
        let [a, b] = &self.sides;
        if a.face == 0 || a.face > b.face {
            return Some(format!(
                "its faces are numbered {} and {}, not from 1 in order",
                a.face, b.face
            ));
        }
        for side in &self.sides {
            for (what, direction) in [("normal", side.normal), ("way into it", side.into)] {
                // Written so NaN fails.
                let unit = (norm(direction) - 1.0).abs() <= NORMAL_LENGTH_TOLERANCE;
                if !unit {
                    return Some(format!(
                        "face {}'s {what} {direction:?} isn't a unit vector",
                        side.face
                    ));
                }
            }
            if dot(side.normal, side.into).abs() > NORMAL_LENGTH_TOLERANCE {
                return Some(format!(
                    "the way into face {}, {:?}, isn't square to its normal {:?}",
                    side.face, side.into, side.normal
                ));
            }
        }
        // Along the edge as each face's boundary runs, seen from outside: unit vectors.
        let along = |side: &EdgeSide| cross(side.normal, side.into);
        (dot(along(a), along(b)) >= 0.0).then(|| {
            format!(
                "faces {} and {} don't run along the edge against each other, as a solid's do: \
                 one may be inside out",
                a.face, b.face
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{EdgeSide, EdgeSides, check_edge_sides};
    use crate::{MAX_POINT_COORDINATE, Refusal};

    /// A box's top edge along y at (1, ·, 1): face 1 its side, out along x and down into it,
    /// face 2 its top, out along z and back into it.
    fn corner() -> EdgeSides {
        EdgeSides {
            at: [1.0, 0.5, 1.0],
            sides: [
                EdgeSide {
                    face: 1,
                    normal: [1.0, 0.0, 0.0],
                    into: [0.0, 0.0, -1.0],
                },
                EdgeSide {
                    face: 2,
                    normal: [0.0, 0.0, 1.0],
                    into: [-1.0, 0.0, 0.0],
                },
            ],
        }
    }

    #[test]
    fn an_edge_numbered_0_or_a_point_not_finite_or_too_far_isnt_asked_about() {
        let refused = |parameter: &str, message: &str| {
            Err(Refusal::InvalidParameter {
                parameter: parameter.to_owned(),
                message: message.to_owned(),
            })
        };
        // The edge's reason before the point's.
        assert_eq!(
            check_edge_sides(0, [f64::NAN; 3]),
            refused("edge", "elements are numbered from 1, so edge can't be 0")
        );
        for (point, shown) in [
            ([f64::NAN, 0.0, 0.0], "[NaN, 0.0, 0.0]"),
            ([0.0, f64::INFINITY, 0.0], "[0.0, inf, 0.0]"),
            (
                [0.0, 0.0, -1.000_000_000_001e12],
                "[0.0, 0.0, -1000000000001.0]",
            ),
        ] {
            assert_eq!(
                check_edge_sides(1, point),
                refused(
                    "point",
                    &format!(
                        "point {shown} must be finite and within 1000000000000 mm of the origin"
                    )
                )
            );
        }
        // At the bound, and the greatest number: asked.
        let most = MAX_POINT_COORDINATE;
        assert_eq!(check_edge_sides(u32::MAX, [-most, most, -0.0]), Ok(()));
    }

    #[test]
    fn a_solids_edge_has_nothing_wrong_with_it() {
        assert_eq!(corner().fault(), None);
        // A seam: one face twice, its ways opposite.
        let seam = EdgeSides {
            at: [2.0, 0.0, 5.0],
            sides: [1.0, -1.0].map(|way| EdgeSide {
                face: 3,
                normal: [1.0, 0.0, 0.0],
                into: [0.0, way, 0.0],
            }),
        };
        assert_eq!(seam.fault(), None);
        // A direction off a unit's length, and off square, by less than 1e-6: still one.
        let mut near = corner();
        near.sides[0].normal = [1.000_000_9, 0.0, 0.0];
        near.sides[1].into = [-1.0, 0.0, 9e-7];
        assert_eq!(near.fault(), None);
        // Square to the tolerance itself, and as far off as a point asked about may be.
        near.sides[1].into = [-1.0, 0.0, 1e-6];
        near.at = [MAX_POINT_COORDINATE, -MAX_POINT_COORDINATE, 0.0];
        assert_eq!(near.fault(), None);
    }

    #[test]
    fn what_no_edge_has_is_said_with_its_values() {
        type Change = fn(&mut EdgeSides);
        let cases: [(Change, &str); 13] = [
            (
                |s| s.at[2] = f64::NAN,
                "its point [1.0, 0.5, NaN] isn't within 1000000000000 mm of the origin",
            ),
            (
                |s| s.at[0] = f64::NEG_INFINITY,
                "its point [-inf, 0.5, 1.0] isn't within 1000000000000 mm of the origin",
            ),
            (
                |s| s.at[1] = -1.000_000_000_001e12,
                "its point [1.0, -1000000000001.0, 1.0] isn't within 1000000000000 mm of the origin",
            ),
            (
                |s| s.sides[0].face = 0,
                "its faces are numbered 0 and 2, not from 1 in order",
            ),
            (
                |s| s.sides[0].face = 3,
                "its faces are numbered 3 and 2, not from 1 in order",
            ),
            (
                |s| s.sides[0].normal = [1.000_002, 0.0, 0.0],
                "face 1's normal [1.000002, 0.0, 0.0] isn't a unit vector",
            ),
            (
                |s| s.sides[1].normal = [0.0, 0.0, 0.0],
                "face 2's normal [0.0, 0.0, 0.0] isn't a unit vector",
            ),
            (
                |s| s.sides[0].into = [0.0, 0.0, -0.999_998],
                "face 1's way into it [0.0, 0.0, -0.999998] isn't a unit vector",
            ),
            (
                |s| s.sides[1].into = [f64::NAN, 0.0, 0.0],
                "face 2's way into it [NaN, 0.0, 0.0] isn't a unit vector",
            ),
            (
                // 2e-6 off square either way, the vector still a unit's length.
                |s| s.sides[0].into = [2e-6, 0.0, -1.0],
                "the way into face 1, [2e-6, 0.0, -1.0], isn't square to its normal [1.0, 0.0, 0.0]",
            ),
            (
                |s| s.sides[1].into = [-1.0, 0.0, -2e-6],
                "the way into face 2, [-1.0, 0.0, -2e-6], isn't square to its normal [0.0, 0.0, 1.0]",
            ),
            (
                // The top turned inside out: its normal into the box.
                |s| s.sides[1].normal = [0.0, 0.0, -1.0],
                "faces 1 and 2 don't run along the edge against each other, as a solid's do: one may be inside out",
            ),
            (
                // Neither along the other nor against it: no edge has both.
                |s| {
                    s.sides[1].normal = [0.0, 1.0, 0.0];
                },
                "faces 1 and 2 don't run along the edge against each other, as a solid's do: one may be inside out",
            ),
        ];
        for (change, said) in cases {
            let mut sides = corner();
            change(&mut sides);
            assert_eq!(sides.fault().as_deref(), Some(said));
        }
    }
}
