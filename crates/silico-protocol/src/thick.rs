//! A thick solid: a solid hollowed by removing faces and offsetting the rest into a wall, the
//! kernel's request for the shell (docs/ports/shell.md, §7, *The kernel*). The worker runs
//! OCCT's `BRepOffsetAPI_MakeThickSolid` by join and decides nothing (ARCHITECTURE.md,
//! invariant 2). The rules for the values live here, so the core refuses a bad request before
//! sending it and the worker refuses it again.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::primitive::{InvalidParameter, LENGTH_TOLERANCE, MAX_LENGTH, format_number};
use crate::{ElementCounts, ElementRef, Operation, Refusal, Topology};

/// The tolerance a thick solid is built to, in mm: FreeCAD's (`Precision::Confusion()`, which
/// `PartDesign::Thickness` passes OCCT).
pub const THICK_SOLID_TOLERANCE: f64 = 1e-7;

/// How far an offset face's sampled points may lie from the thickness away from its face, in
/// mm, before it's refused as off its face ([`crate::Refusal::OffsetsOff`]): OCCT's own
/// tolerance. The probes' every true offset lay at the thickness to round-off, and a face
/// offset through its centre of curvature lands twice the overshoot away from where it
/// should (docs/ports/shell.md, §2), so one passed by more than half of this is caught.
pub const OFFSET_DISTANCE_TOLERANCE: f64 = LENGTH_TOLERANCE;

/// How the offset faces are joined where they part (outside at a convex edge, inside at a
/// concave one): FreeCAD's two. OCCT's third, tangent, returns the solid unchanged, and
/// FreeCAD never offers it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThickJoin {
    /// A tube on each edge and a ball on each vertex: rounded corners (Fusion's Rounded
    /// Offset).
    Arc,
    /// The neighbours extended until they meet: sharp corners (Fusion's Sharp Offset).
    Intersection,
}

impl ThickJoin {
    /// Its name in lower case, `arc` or `intersection`: the document's word, and the one a
    /// recompute key and the fake kernel's shape spell it with.
    pub fn word(self) -> &'static str {
        match self {
            ThickJoin::Arc => "arc",
            ThickJoin::Intersection => "intersection",
        }
    }
}

/// Why OCCT's offset stopped: `BRepOffset_MakeOffset::Error()`, as the worker read it, by its
/// name. OCCT names no face with it (docs/ports/shell.md, §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffsetStatus {
    /// Not done, and no error said: OCCT stopped without saying why.
    NoError,
    UnknownError,
    BadNormalsOnGeometry,
    C0Geometry,
    NullOffset,
    NotConnectedShell,
    CannotTrimEdges,
    CannotFuseVertices,
    CannotExtentEdge,
    UserBreak,
    MixedConnectivity,
    /// A status Silico's bridge doesn't know (one a later OCCT added): OCCT's own number for it.
    Other {
        code: u32,
    },
}

impl OffsetStatus {
    /// The status from the bridge's number for it: 0 to 10 for those it knows, each by its
    /// name in OCCT's `BRepOffset_Error` (in that enumeration's order in 7.9.3), and 1000 plus
    /// OCCT's own number for one it doesn't. (11 to 999 are never sent, and read as they are.)
    pub fn from_code(code: u32) -> Self {
        match code {
            0 => OffsetStatus::NoError,
            1 => OffsetStatus::UnknownError,
            2 => OffsetStatus::BadNormalsOnGeometry,
            3 => OffsetStatus::C0Geometry,
            4 => OffsetStatus::NullOffset,
            5 => OffsetStatus::NotConnectedShell,
            6 => OffsetStatus::CannotTrimEdges,
            7 => OffsetStatus::CannotFuseVertices,
            8 => OffsetStatus::CannotExtentEdge,
            9 => OffsetStatus::UserBreak,
            10 => OffsetStatus::MixedConnectivity,
            code if code >= 1000 => OffsetStatus::Other { code: code - 1000 },
            code => OffsetStatus::Other { code },
        }
    }

    /// OCCT's name for it, as its enumeration spells it, less `BRepOffset_`.
    pub fn name(self) -> String {
        match self {
            OffsetStatus::NoError => "NoError".to_owned(),
            OffsetStatus::UnknownError => "UnknownError".to_owned(),
            OffsetStatus::BadNormalsOnGeometry => "BadNormalsOnGeometry".to_owned(),
            OffsetStatus::C0Geometry => "C0Geometry".to_owned(),
            OffsetStatus::NullOffset => "NullOffset".to_owned(),
            OffsetStatus::NotConnectedShell => "NotConnectedShell".to_owned(),
            OffsetStatus::CannotTrimEdges => "CannotTrimEdges".to_owned(),
            OffsetStatus::CannotFuseVertices => "CannotFuseVertices".to_owned(),
            OffsetStatus::CannotExtentEdge => "CannotExtentEdge".to_owned(),
            OffsetStatus::UserBreak => "UserBreak".to_owned(),
            OffsetStatus::MixedConnectivity => "MixedConnectivity".to_owned(),
            OffsetStatus::Other { code } => format!("error {code}, unknown to Silico"),
        }
    }
}

/// An offset face that doesn't lie the thickness from its face: `face`, the input's face
/// (numbered from 1 in `TopExp::MapShapes` order), and `distance`, how far its offset lies
/// from its surface, in mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FaceOffset {
    pub face: u32,
    pub distance: f64,
}

/// A thick solid's values refused, before the shape is looked at: a `thickness` that isn't
/// finite, within OCCT's tolerance of none (OCCT's `NullOffset`), or past a kilometre either
/// way; and `faces` that are none (OCCT's thick solid of no face is the solid offset, not
/// hollowed: docs/ports/shell.md, §2), or name a face twice. Whether each face is the
/// shape's, and whether any is left, depends on the shape, and the worker checks it there.
pub fn check_thick_solid(faces: &[u32], thickness: f64) -> Result<(), InvalidParameter> {
    if !(thickness.is_finite()
        && thickness.abs() > LENGTH_TOLERANCE
        && thickness.abs() <= MAX_LENGTH)
    {
        return Err(InvalidParameter {
            parameter: "thickness",
            message: format!(
                "the thick solid's thickness must be a length above 1e-7 mm and at most 1e6 mm (a kilometre) either way, got {}",
                format_number(thickness)
            ),
        });
    }
    check_face_set(
        faces,
        "a thick solid removes at least one face: OCCT's thick solid of none is the solid offset, not hollowed",
    )
}

/// That `faces` names at least one face (else refused in `empty_message`'s words) and none
/// twice: an operation's faces, a set, as a thick solid's and a draft's are.
pub(crate) fn check_face_set(faces: &[u32], empty_message: &str) -> Result<(), InvalidParameter> {
    if faces.is_empty() {
        return Err(InvalidParameter {
            parameter: "faces",
            message: empty_message.to_owned(),
        });
    }
    let mut seen = BTreeSet::new();
    for &face in faces {
        if !seen.insert(face) {
            return Err(InvalidParameter {
                parameter: "faces",
                message: format!("face {face} is listed twice"),
            });
        }
    }
    Ok(())
}

/// How many of a shape's faces, edges, and vertices lie in none of its solids.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LooseElements {
    pub faces: u32,
    pub edges: u32,
    pub vertices: u32,
}

impl LooseElements {
    /// Whether there's any.
    pub fn any(self) -> bool {
        self.faces > 0 || self.edges > 0 || self.vertices > 0
    }
}

/// The faces, edges, and vertices of a shape of `counts` in none of its solids, by its
/// `topology` (each solid's faces, their edges, and those edges' vertices).
pub fn loose_elements(counts: ElementCounts, topology: &Topology) -> LooseElements {
    let faces: BTreeSet<u32> = topology.solid_faces.iter().flatten().copied().collect();
    let edges: BTreeSet<u32> = faces
        .iter()
        .filter_map(|&f| topology.face_edges.get((f as usize).checked_sub(1)?))
        .flatten()
        .copied()
        .collect();
    let vertices: BTreeSet<u32> = edges
        .iter()
        .filter_map(|&e| topology.edge_vertices.get((e as usize).checked_sub(1)?))
        .flatten()
        .copied()
        .collect();
    let outside = |all: u32, inside: &BTreeSet<u32>| all.saturating_sub(inside.len() as u32);
    LooseElements {
        faces: outside(counts.faces, &faces),
        edges: outside(counts.edges, &edges),
        vertices: outside(counts.vertices, &vertices),
    }
}

/// The faces a thick solid removes (their values already checked by [`check_thick_solid`])
/// from a shape of `counts` and `topology`, in increasing order, or its refusal before it's
/// built ([`thick_solid_refusal`]). The kernel and the fake kernel both start by it, and give
/// the faces in this order: OCCT keeps them in the order it's given them, and its result can
/// follow that order (docs/ports/shell.md, §0), so the same set always goes in the same order.
pub fn thick_solid_faces(
    counts: ElementCounts,
    topology: &Topology,
    faces: &[u32],
) -> Result<Vec<u32>, Refusal> {
    increasing_unless(
        thick_solid_refusal(counts, loose_elements(counts, topology), faces),
        faces,
    )
}

/// `faces` in increasing order, unless `refusal` refuses them.
pub(crate) fn increasing_unless(
    refusal: Option<Refusal>,
    faces: &[u32],
) -> Result<Vec<u32>, Refusal> {
    match refusal {
        Some(refusal) => Err(refusal),
        None => {
            let mut increasing = faces.to_vec();
            increasing.sort_unstable();
            Ok(increasing)
        }
    }
}

/// The refusal of a thick solid removing `faces` (their values already checked by
/// [`check_thick_solid`]) of a shape of `counts` with `loose` elements in no solid
/// ([`loose_elements`]), if it's refused before it's built: a shape that isn't one solid and
/// nothing else, then a face it hasn't, then every face of it.
pub fn thick_solid_refusal(
    counts: ElementCounts,
    loose: LooseElements,
    faces: &[u32],
) -> Option<Refusal> {
    one_solid_refusal(Operation::ThickSolid, counts, loose, faces).or_else(|| {
        // The faces are distinct (checked first), so as many as the solid has are all of it.
        (faces.len() >= counts.faces as usize).then_some(Refusal::EveryFaceRemoved {
            faces: counts.faces,
        })
    })
}

/// The refusal of `operation` on `faces` of a shape of `counts` with `loose` elements in no
/// solid ([`loose_elements`]), an operation on one solid and some of its faces, or none (a thick
/// solid's, a draft's, a mesh's): a shape that isn't one solid and nothing else, then the first face
/// listed that it hasn't.
pub fn one_solid_refusal(
    operation: Operation,
    counts: ElementCounts,
    loose: LooseElements,
    faces: &[u32],
) -> Option<Refusal> {
    if counts.solids != 1 || loose.any() {
        Some(Refusal::NotOneSolid {
            operation,
            solids: counts.solids,
            loose,
        })
    } else {
        faces
            .iter()
            .find(|&&f| f == 0 || f > counts.faces)
            .map(|&face| Refusal::ElementMissing {
                parameter: "faces".to_owned(),
                element: ElementRef::face(face),
                count: counts.faces,
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thickness_is_a_length_either_way() {
        for thickness in [2.0, -2.0, 1e-6, -1e-6, MAX_LENGTH, -MAX_LENGTH] {
            assert_eq!(check_thick_solid(&[6], thickness), Ok(()), "{thickness}");
        }
        for thickness in [
            0.0,
            -0.0,
            1e-7,
            -1e-7,
            MAX_LENGTH * 1.5,
            -MAX_LENGTH * 1.5,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let refused = check_thick_solid(&[6], thickness).unwrap_err();
            assert_eq!(refused.parameter, "thickness", "{thickness}");
        }
    }

    #[test]
    fn faces_are_at_least_one_and_none_twice() {
        assert_eq!(check_thick_solid(&[], 2.0).unwrap_err().parameter, "faces");
        assert_eq!(
            check_thick_solid(&[], 2.0).unwrap_err().message,
            "a thick solid removes at least one face: OCCT's thick solid of none is the solid offset, not hollowed"
        );
        let twice = check_thick_solid(&[3, 6, 3], 2.0).unwrap_err();
        assert_eq!(twice.parameter, "faces");
        assert_eq!(twice.message, "face 3 is listed twice");
        assert_eq!(check_thick_solid(&[6, 3], 2.0), Ok(()));
    }

    #[test]
    fn every_status_reads_back_from_its_number() {
        let named = [
            "NoError",
            "UnknownError",
            "BadNormalsOnGeometry",
            "C0Geometry",
            "NullOffset",
            "NotConnectedShell",
            "CannotTrimEdges",
            "CannotFuseVertices",
            "CannotExtentEdge",
            "UserBreak",
            "MixedConnectivity",
        ];
        for (code, name) in (0u32..).zip(named) {
            assert_eq!(OffsetStatus::from_code(code).name(), name);
        }
        assert_eq!(
            OffsetStatus::from_code(11),
            OffsetStatus::Other { code: 11 }
        );
        // One the bridge doesn't know comes as 1000 plus OCCT's number, and says OCCT's.
        assert_eq!(
            OffsetStatus::from_code(1011),
            OffsetStatus::Other { code: 11 }
        );
        assert_eq!(
            OffsetStatus::from_code(1011).name(),
            "error 11, unknown to Silico"
        );
    }

    fn counts(faces: u32, edges: u32, vertices: u32, solids: u32) -> ElementCounts {
        ElementCounts {
            faces,
            edges,
            vertices,
            solids,
        }
    }

    #[test]
    fn loose_elements_are_those_no_solids_faces_reach() {
        // Two faces, the first a solid's, with edges 1 and 2 (vertices 1, 2, 3); the second
        // loose, with edge 3 (vertices 3, 4); edge 4 and vertex 5 on nothing.
        let topology = Topology {
            face_edges: vec![vec![1, 2], vec![3]],
            outer_edges: vec![vec![1, 2], vec![3]],
            edge_vertices: vec![vec![1, 2], vec![2, 3], vec![3, 4], vec![]],
            solid_faces: vec![vec![1]],
        };
        assert_eq!(
            loose_elements(counts(2, 4, 5, 1), &topology),
            LooseElements {
                faces: 1,
                edges: 2,
                vertices: 2
            }
        );
        let closed = Topology {
            face_edges: vec![vec![1]],
            outer_edges: vec![vec![1]],
            edge_vertices: vec![vec![1]],
            solid_faces: vec![vec![1]],
        };
        assert_eq!(
            loose_elements(counts(1, 1, 1, 1), &closed),
            LooseElements::default()
        );
    }

    /// A cube's topology: vertex v (1 to 8) at corner v - 1's bits, each edge two corners
    /// one bit apart, and each face the edges whose corners share a bit's value.
    fn cube_topology() -> Topology {
        let mut corners = Vec::new();
        for a in 0u32..8 {
            for bit in [1, 2, 4] {
                if a & bit == 0 {
                    corners.push([a, a | bit]);
                }
            }
        }
        let mut face_edges = Vec::new();
        for bit in [1, 2, 4] {
            for side in [0, bit] {
                face_edges.push(
                    (1u32..)
                        .zip(&corners)
                        .filter(|(_, [a, b])| a & bit == side && b & bit == side)
                        .map(|(edge, _)| edge)
                        .collect::<Vec<_>>(),
                );
            }
        }
        Topology {
            outer_edges: face_edges.clone(),
            face_edges,
            edge_vertices: corners.iter().map(|[a, b]| vec![a + 1, b + 1]).collect(),
            solid_faces: vec![(1..=6).collect()],
        }
    }

    #[test]
    fn faces_go_to_occt_in_increasing_order_unless_the_shape_refuses_them() {
        let cube = cube_topology();
        let six = counts(6, 12, 8, 1);
        assert_eq!(loose_elements(six, &cube), LooseElements::default());
        assert_eq!(thick_solid_faces(six, &cube, &[5, 2, 3]), Ok(vec![2, 3, 5]));
        assert_eq!(
            crate::draft_faces(six, &cube, &[4, 1, 3, 2]),
            Ok(vec![1, 2, 3, 4])
        );
        // Every face: a draft drafts them, a thick solid has nothing left to offset.
        let every = [6, 5, 4, 3, 2, 1];
        assert_eq!(
            crate::draft_faces(six, &cube, &every),
            Ok(vec![1, 2, 3, 4, 5, 6])
        );
        assert_eq!(
            thick_solid_faces(six, &cube, &every),
            Err(Refusal::EveryFaceRemoved { faces: 6 })
        );
        let missing = Err(Refusal::ElementMissing {
            parameter: "faces".to_owned(),
            element: ElementRef::face(7),
            count: 6,
        });
        assert_eq!(crate::draft_faces(six, &cube, &[3, 7, 0]), missing);
        assert_eq!(thick_solid_faces(six, &cube, &[3, 7, 0]), missing);
        // A seventh face beside the solid, on an edge and two vertices of its own: the loose
        // elements read from the topology, before the face missing.
        let mut beside = cube.clone();
        beside.face_edges.push(vec![13]);
        beside.outer_edges.push(vec![13]);
        beside.edge_vertices.push(vec![9, 10]);
        let loose = LooseElements {
            faces: 1,
            edges: 1,
            vertices: 2,
        };
        let seven = counts(7, 13, 10, 1);
        assert_eq!(
            crate::draft_faces(seven, &beside, &[99]),
            Err(Refusal::NotOneSolid {
                operation: Operation::Draft,
                solids: 1,
                loose
            })
        );
        assert_eq!(
            thick_solid_faces(seven, &beside, &[99]),
            Err(Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 1,
                loose
            })
        );
    }

    #[test]
    fn a_thick_solid_is_refused_in_the_kernels_order() {
        let none = LooseElements::default();
        let cube = counts(6, 12, 8, 1);
        assert_eq!(thick_solid_refusal(cube, none, &[6]), None);
        assert_eq!(thick_solid_refusal(cube, none, &[1, 2, 3, 4, 5]), None);
        assert_eq!(
            thick_solid_refusal(counts(12, 24, 16, 2), none, &[99]),
            Some(Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 2,
                loose: none
            }),
            "two solids, before the face"
        );
        for (loose, what) in [
            (
                LooseElements {
                    faces: 0,
                    edges: 1,
                    vertices: 0,
                },
                "a loose edge",
            ),
            (
                LooseElements {
                    faces: 0,
                    edges: 0,
                    vertices: 1,
                },
                "a loose vertex",
            ),
            (
                LooseElements {
                    faces: 1,
                    edges: 0,
                    vertices: 0,
                },
                "a loose face",
            ),
        ] {
            assert_eq!(
                thick_solid_refusal(counts(6, 13, 9, 1), loose, &[6]),
                Some(Refusal::NotOneSolid {
                    operation: Operation::ThickSolid,
                    solids: 1,
                    loose
                }),
                "{what}"
            );
        }
        // A face missing is said before every face (face 6 is kept, and face 7 isn't one).
        assert_eq!(
            thick_solid_refusal(cube, none, &[1, 2, 3, 4, 5, 7]),
            Some(Refusal::ElementMissing {
                parameter: "faces".to_owned(),
                element: ElementRef::face(7),
                count: 6
            })
        );
        for face in [0, 7] {
            assert_eq!(
                thick_solid_refusal(cube, none, &[3, face]),
                Some(Refusal::ElementMissing {
                    parameter: "faces".to_owned(),
                    element: ElementRef::face(face),
                    count: 6
                })
            );
        }
        assert_eq!(
            thick_solid_refusal(cube, none, &[1, 2, 3, 4, 5, 6]),
            Some(Refusal::EveryFaceRemoved { faces: 6 })
        );
    }
}
