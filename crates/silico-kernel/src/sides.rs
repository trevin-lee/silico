//! An edge's two sides at a point (`Op::EdgeSides`, docs/design/simulation.md, section 8).
//! The bridge says what OCCT has of the edge there; whether it has two sides, whether the
//! point is on it, and which way each side goes are decided here.

use silico_protocol::vec3::{cross, dot, normalize};
use silico_protocol::{EdgeSide, EdgeSides, ElementKind, ElementRef, Refusal, SidesTrouble};

use crate::{KernelError, Shape, ffi, point3, thrown, xyz};

/// How far out of either of its faces an edge's curve may go where it's asked about, in radians.
/// An edge OCCT approximates is off them by far less, but for a hook no longer than its
/// tolerance that one can end in: where an intersection meets a crease of a surface, it may end
/// a hair past it, going back. By this much the angle inside is out by 0.23° at most, and by
/// 0.08° where the faces' normals are a degree apart.
const OUT_OF_FACE: f64 = 0.003;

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
/// - **The edge runs along both its faces,** so square to both normals: where it's out of one by
///   over [`OUT_OF_FACE`], its curve or a normal isn't the body's there, and its direction is
///   refused. Nothing else says so of either.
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
    let sides = [side(a)?, side(b)?];
    let along =
        |used: &ffi::EdgeUse| dot(xyz(&used.normal), xyz(&found.direction)).abs() <= OUT_OF_FACE;
    if !(along(a) && along(b)) {
        return Err(SidesTrouble::NoDirection);
    }
    Ok(EdgeSides {
        at: xyz(&found.at),
        sides,
    })
}

#[cfg(test)]
mod tests {
    use silico_protocol::vec3::norm;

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
    fn an_edge_that_goes_out_of_a_face_has_no_direction() {
        // The edge's own along y, but a hair out of the side, or of the top, or in: in is
        // square to it and the normal, and a unit. Then more.
        for (x, z) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let turned = |by: f64| {
                let mut found = corner();
                let long = libm::sqrt(1.0 - by * by);
                found.direction = point3([x * by, long, z * by]);
                sides_of(&found)
            };
            let sides = turned(0.0029).unwrap();
            for (side, by) in sides.sides.iter().zip([x, z]) {
                assert!((norm(side.into) - 1.0).abs() < 1e-15);
                assert!(dot(side.into, side.normal).abs() < 1e-15);
                // The other of the two is all that turns it: by · 0.0029 of it is along y.
                let other = if by == 0.0 { 0.0029 } else { 0.0 };
                assert!((side.into[1].abs() - other).abs() < 1e-6, "{side:?}");
            }
            assert_eq!(turned(0.0031), Err(SidesTrouble::NoDirection));
        }
        // Whichever of the two is without a normal, that's told first.
        let mut found = corner();
        found.direction = point3([1.0, 0.0, 0.0]);
        found.uses[1].has_normal = false;
        assert_eq!(sides_of(&found), Err(SidesTrouble::NoNormal { face: 6 }));
        found.uses[1].has_normal = true;
        found.direction = point3([f64::NAN; 3]);
        assert_eq!(sides_of(&found), Err(SidesTrouble::NoDirection));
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
