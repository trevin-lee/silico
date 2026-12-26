//! An edge's two sides at a point (`Op::EdgeSides`, docs/design/simulation.md, section 8).
//! The bridge says what OCCT has of the edge there; whether it has two sides, whether the
//! point is on it, and which way each side goes are decided here.

use silico_protocol::vec3::{cross, dot, norm, normalize};
use silico_protocol::{EdgeSide, EdgeSides, ElementKind, ElementRef, Refusal, SidesTrouble};

use crate::{KernelError, Shape, ffi, point3, thrown, xyz};

/// How much less the way into either of an edge's faces may lean from the other face than their
/// normals are apart, as sines. They're the same where the edge runs just where its faces cross;
/// one that's approximated, as a STEP file's can be, runs a little out of them, and where it's
/// turned from their crossing, the way into each leans less. By this much the angle inside is out
/// by half a degree at most, however far apart the normals are: it's an edge turned 7° between two
/// faces square to each other, or 57° between two whose normals are a degree apart.
const LEANS_LESS: f64 = 0.008;

/// How far out of its faces an edge may run, as a sine: any farther, and there's no saying which
/// way is into them. It's for two whose normals are so near each other's, or its opposite, that
/// [`LEANS_LESS`] can't tell, so it's asked of the first alone.
const OUT_OF_FACE: f64 = 0.5;

/// The two sides of the edge numbered `edge` of `shape`, at its point nearest `point`: each of
/// its two faces' outward normal there, by the face's own surface, and the way into the face
/// from the edge, as near as [`EdgeSides`] says. Where a surface closes to a point on the edge
/// (a cone's tip), its normal is the one it tends to along it.
///
/// Refused, naming `edge` or `point`, by
/// [`check_edge_sides`](silico_protocol::check_edge_sides); naming `edge`, for one the shape
/// hasn't; for one that hasn't two sides, or none at the point, or a point off it
/// ([`Refusal::EdgeSidesRefused`]); and as an impossible description for sides no solid's edge
/// has ([`EdgeSides::fault`]), one face inside out against the other among them.
pub fn edge_sides(shape: &Shape, edge: u32, point: [f64; 3]) -> Result<EdgeSides, KernelError> {
    silico_protocol::check_edge_sides(edge, point).map_err(KernelError::new)?;
    let found = ffi::edge_at(shape.get()?, edge, &point3(point))
        .map_err(|e| KernelError::caused(thrown_at(edge, e.what()), Some(e.what().to_owned())))?;
    if edge > found.edges {
        return Err(KernelError::new(Refusal::ElementMissing {
            parameter: "edge".to_owned(),
            element: ElementRef::edge(edge),
            count: found.edges,
        }));
    }
    let sides = sides_of(&found)
        .map_err(|trouble| KernelError::new(Refusal::EdgeSidesRefused { edge, trouble }))?;
    match sides.fault() {
        None => Ok(sides),
        Some(problem) => Err(KernelError::new(Refusal::DescriptionImpossible {
            kind: ElementKind::Edge,
            number: edge,
            problem,
        })),
    }
}

/// [`thrown`], naming the edge: a study asks about many in turn.
fn thrown_at(edge: u32, what: &str) -> Refusal {
    match thrown(what) {
        Refusal::Occt { operation, .. } => Refusal::Occt {
            operation,
            edges: vec![edge],
        },
        other => other,
    }
}

/// An edge's two sides, from what the bridge found of it at a point, or why it hasn't them.
///
/// - **The point is on the edge** within the edge's tolerance, or within a tolerance of one of
///   its vertices, as OCCT has it.
/// - **A face lies to the left of its boundary** as that runs round it, looked at down its
///   surface's normal, so the way in is the normal crossed with the way the boundary runs.
/// - **Its surface's normal is out of the body** unless the face is reversed.
/// - **The edge runs where its faces cross,** so the way into each leans from the other by just
///   what their normals are apart. Where it's less by over [`LEANS_LESS`], or the edge runs out
///   of one of them by over [`OUT_OF_FACE`], its curve or a normal isn't the body's there, and
///   its direction is refused: OCCT can end an edge it approximates in a hook. (A normal turned
///   about the edge is square to it still, and nothing here says so.)
fn sides_of(found: &ffi::EdgeAt) -> Result<EdgeSides, SidesTrouble> {
    if found.degenerate {
        return Err(SidesTrouble::Degenerate);
    }
    // Before its sides are counted, so that a point asked of the wrong edge is told as that.
    let on = found.distance <= found.tolerance
        || found.vertices.iter().any(|v| v.distance <= v.tolerance);
    if !on {
        let nearest = found
            .vertices
            .iter()
            .min_by(|a, b| a.distance.total_cmp(&b.distance));
        return Err(SidesTrouble::Off {
            distance: found.distance,
            tolerance: found.tolerance,
            vertex_tolerance: nearest.map_or(found.tolerance, |v| v.tolerance),
        });
    }
    let [a, b] = &found.uses[..] else {
        return Err(SidesTrouble::NotTwo {
            sides: u32::try_from(found.uses.len()).unwrap_or(u32::MAX),
        });
    };
    if !found.has_direction {
        return Err(SidesTrouble::NoDirection);
    }
    let turned = |v: [f64; 3], back: bool| if back { v.map(|c| -c) } else { v };
    let side = |used: &ffi::EdgeUse| {
        if !used.has_normal {
            return Err(SidesTrouble::NoNormal { face: used.face });
        }
        let normal = xyz(&used.normal);
        let along = turned(xyz(&found.direction), used.against);
        Ok(EdgeSide {
            face: used.face,
            normal: turned(normal, used.reversed),
            into: normalize(cross(normal, along)),
        })
    };
    let [one, other] = [side(a)?, side(b)?];
    let apart = norm(cross(one.normal, other.normal));
    // Each written so NaN fails: along either normal, it has no way into that face.
    let leans =
        |from: &EdgeSide, to: &EdgeSide| apart - dot(from.into, to.normal).abs() <= LEANS_LESS;
    let along = dot(one.normal, xyz(&found.direction)).abs() <= OUT_OF_FACE;
    if !(leans(&one, &other) && leans(&other, &one) && along) {
        return Err(SidesTrouble::NoDirection);
    }
    Ok(EdgeSides {
        at: xyz(&found.at),
        sides: [one, other],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occts_exception_names_the_edge_and_running_out_of_memory_none() {
        let threw = thrown_at(
            7,
            "Standard_Failure: an edge with no curve on its face's surface",
        );
        assert_eq!(threw.elements(), [ElementRef::edge(7)]);
        assert_eq!(threw.kind(), silico_protocol::FailureKind::KernelFailed);
        assert_eq!(thrown_at(7, "std::bad_alloc"), Refusal::OutOfMemory);
    }

    fn used(face: u32, against: bool, reversed: bool, normal: [f64; 3]) -> ffi::EdgeUse {
        ffi::EdgeUse {
            face,
            against,
            reversed,
            has_normal: true,
            normal: point3(normal),
        }
    }

    /// A unit box's edge at (1, ·, 1), its curve along +y, as the bridge finds it a quarter of
    /// the way: Face2, x = 1, its surface's normal out along x; and Face6, z = 1, reversed,
    /// so its surface's normal is down into the box. Each runs round its face against the
    /// curve: x × −y = −z, down the side, and −z × −y = −x, back over the top.
    fn corner() -> ffi::EdgeAt {
        let vertex = |distance, tolerance| ffi::NearVertex {
            distance,
            tolerance,
        };
        ffi::EdgeAt {
            edges: 12,
            degenerate: false,
            at: point3([1.0, 0.25, 1.0]),
            distance: 0.0,
            tolerance: 1e-7,
            vertices: vec![vertex(0.75, 0.01), vertex(0.25, 0.02)],
            has_direction: true,
            direction: point3([0.0, 1.0, 0.0]),
            uses: vec![
                used(2, true, false, [1.0, 0.0, 0.0]),
                used(6, true, true, [0.0, 0.0, -1.0]),
            ],
        }
    }

    /// The box's corner: out along x and down, out along z and back.
    fn by_hand() -> EdgeSides {
        EdgeSides {
            at: [1.0, 0.25, 1.0],
            sides: [
                EdgeSide {
                    face: 2,
                    normal: [1.0, 0.0, 0.0],
                    into: [0.0, 0.0, -1.0],
                },
                EdgeSide {
                    face: 6,
                    normal: [0.0, 0.0, 1.0],
                    into: [-1.0, 0.0, 0.0],
                },
            ],
        }
    }

    #[test]
    fn a_side_goes_out_of_the_body_and_in_to_the_left_of_its_faces_boundary() {
        assert_eq!(sides_of(&corner()), Ok(by_hand()));
        assert_eq!(by_hand().fault(), None);
        // The curve the other way, and the boundaries along it.
        let mut back = corner();
        back.direction = point3([0.0, -1.0, 0.0]);
        for each in &mut back.uses {
            each.against = false;
        }
        assert_eq!(sides_of(&back), Ok(by_hand()));
        // The top not reversed: its surface's normal up, and its boundary along the curve,
        // z × y = −x.
        let mut forward = corner();
        forward.uses[1] = used(6, false, false, [0.0, 0.0, 1.0]);
        assert_eq!(sides_of(&forward), Ok(by_hand()));
    }

    #[test]
    fn an_edge_turned_from_where_its_faces_cross_has_no_direction() {
        // The edge's own along y, but turned out of the side, or of the top, or in. The way into
        // the face it's still in is as it was, and the way into the other is turned as it is, so
        // it leans from the first by the turn's cosine, not by 1: refused past acos(0.992),
        // 7.25225°.
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let turned = |degrees: f64| {
                let mut found = corner();
                let (out, along) = libm::sincos(degrees.to_radians());
                found.direction = point3([x * out, along, z * out]);
                sides_of(&found)
            };
            let sides = turned(7.25).unwrap();
            // sin 7.25° = 0.1261990.
            for (side, by) in sides.sides.iter().zip([x, z]) {
                assert!((norm(side.into) - 1.0).abs() < 1e-15);
                assert!(dot(side.into, side.normal).abs() < 1e-15);
                let other = if by == 0.0 { 0.126199 } else { 0.0 };
                assert!((side.into[1].abs() - other).abs() < 1e-6, "{side:?}");
            }
            assert_eq!(turned(7.26), Err(SidesTrouble::NoDirection));
        }
        // Out of both alike, the top and the side, each way in leans by
        // √((1 − 2s²)/(1 − s²)), s the sine it's out of each by: 0.992 at s = 0.1252439.
        let both = |s: f64| {
            let mut found = corner();
            found.direction = point3([s, libm::sqrt(1.0 - 2.0 * s * s), s]);
            sides_of(&found)
        };
        assert!(both(0.1252).is_ok());
        assert_eq!(both(0.1253), Err(SidesTrouble::NoDirection));
        // Between two faces whose normals are a degree apart, turned along them: it leans by
        // sin 1° times the turn's cosine, 0.008 less at 57.2067°. Turned any way at all where
        // they're 0.4° apart, whose sine is 0.007, but out of them: by 30°.
        let between = |apart: f64, direction: [f64; 3]| {
            let mut found = corner();
            let (up, out) = libm::sincos(apart.to_radians());
            found.uses = vec![
                used(2, true, false, [1.0, 0.0, 0.0]),
                used(6, false, false, [out, 0.0, up]),
            ];
            found.direction = point3(direction);
            sides_of(&found)
        };
        let nearly_smooth = |apart: f64, degrees: f64| {
            let (aside, along) = libm::sincos(degrees.to_radians());
            between(apart, [0.0, along, aside])
        };
        let out = |degrees: f64| {
            let (out, along) = libm::sincos(degrees.to_radians());
            between(0.4, [out, along, 0.0])
        };
        assert!(nearly_smooth(1.0, 57.15).is_ok());
        let refused = Err(SidesTrouble::NoDirection);
        assert_eq!(nearly_smooth(1.0, 57.25), refused);
        assert_eq!(nearly_smooth(1.0, 90.0), refused);
        assert!(nearly_smooth(0.4, 90.0).is_ok());
        for way in [1.0, -1.0] {
            assert!(out(way * 29.99).is_ok());
            assert_eq!(out(way * 30.01), refused);
            assert_eq!(out(way * 90.0), refused);
        }
        // A side without a normal is told first; and along a normal it has no way in.
        let mut found = corner();
        found.direction = point3([1.0, 0.0, 0.0]);
        found.uses[1].has_normal = false;
        assert_eq!(sides_of(&found), Err(SidesTrouble::NoNormal { face: 6 }));
        found.uses[1].has_normal = true;
        assert_eq!(sides_of(&found), refused);
        found.direction = point3([f64::NAN; 3]);
        assert_eq!(sides_of(&found), refused);
    }

    #[test]
    fn a_point_is_on_the_edge_within_its_tolerance_or_a_vertexs() {
        let at = |distance: f64, first: f64, last: f64| {
            let mut found = corner();
            found.distance = distance;
            found.vertices[0].distance = first;
            found.vertices[1].distance = last;
            sides_of(&found)
        };
        // On the edge to 1e-7; or at its first vertex to 0.01, or its last to 0.02.
        for (distance, first, last) in [
            (1e-7, 0.75, 0.25),
            (0.01, 0.01, 0.99),
            (0.02, 0.98, 0.02),
            (0.015, 0.01, 0.015),
        ] {
            let sides = at(distance, first, last);
            assert_eq!(sides, Ok(by_hand()), "{distance} {first} {last}");
        }
        // Off it: how far, and the tolerance of the vertex it's nearest.
        let past = 1e-7f64.next_up();
        for (distance, first, last, vertex_tolerance) in [
            (past, 0.75, 0.25, 0.02),
            (0.011, 0.011, 0.99, 0.01),
            (0.021, 0.98, 0.021, 0.02),
        ] {
            assert_eq!(
                at(distance, first, last),
                Err(SidesTrouble::Off {
                    distance,
                    tolerance: 1e-7,
                    vertex_tolerance,
                })
            );
        }
        // A curve with no vertex has the edge's alone, and no distance at all is off it.
        let mut bare = corner();
        bare.vertices.clear();
        assert_eq!(sides_of(&bare), Ok(by_hand()));
        bare.distance = f64::NAN;
        let Err(SidesTrouble::Off {
            distance,
            tolerance,
            vertex_tolerance,
        }) = sides_of(&bare)
        else {
            panic!("answered");
        };
        assert!(distance.is_nan());
        assert_eq!((tolerance, vertex_tolerance), (1e-7, 1e-7));
    }

    #[test]
    fn an_edge_without_two_sides_is_told_why_in_order() {
        // Each wrong in turn, all the rest still wrong with it, the first looked at last.
        let mut found = corner();
        found.uses[0].has_normal = false;
        found.uses[1].has_normal = false;
        let trouble = |found: &ffi::EdgeAt| sides_of(found).unwrap_err();
        assert_eq!(trouble(&found), SidesTrouble::NoNormal { face: 2 });
        found.uses[0].has_normal = true;
        assert_eq!(trouble(&found), SidesTrouble::NoNormal { face: 6 });
        found.has_direction = false;
        assert_eq!(trouble(&found), SidesTrouble::NoDirection);
        found.uses.push(used(7, false, false, [0.0, 0.0, 1.0]));
        assert_eq!(trouble(&found), SidesTrouble::NotTwo { sides: 3 });
        found.uses.truncate(1);
        assert_eq!(trouble(&found), SidesTrouble::NotTwo { sides: 1 });
        found.uses.clear();
        assert_eq!(trouble(&found), SidesTrouble::NotTwo { sides: 0 });
        // Off it, whatever it is: a mesh's piece numbered for the wrong edge.
        found.distance = 5.0;
        assert_eq!(
            trouble(&found),
            SidesTrouble::Off {
                distance: 5.0,
                tolerance: 1e-7,
                vertex_tolerance: 0.02,
            }
        );
        found.degenerate = true;
        assert_eq!(trouble(&found), SidesTrouble::Degenerate);
    }
}
