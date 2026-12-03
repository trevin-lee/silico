//! A thick solid: a solid hollowed by removing faces and offsetting the rest into a wall, the
//! kernel's request for the shell (docs/ports/shell.md, §7, *The kernel*). The worker runs
//! OCCT's `BRepOffsetAPI_MakeThickSolid` by join and decides nothing (ARCHITECTURE.md,
//! invariant 2). The rules for the values live here, so the core refuses a bad request before
//! sending it and the worker refuses it again.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::primitive::{InvalidParameter, LENGTH_TOLERANCE, MAX_LENGTH, format_number};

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

/// Why OCCT's offset stopped: `BRepOffset_MakeOffset::Error()`, as the worker read it. OCCT
/// names no face with it (docs/ports/shell.md, §1).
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
    /// A status this side doesn't know, by OCCT's number.
    Other {
        code: u32,
    },
}

impl OffsetStatus {
    /// The status from OCCT's number for it (`BRepOffset_Error`'s order in 7.9.3).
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
            OffsetStatus::Other { code } => format!("error {code}"),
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
    if faces.is_empty() {
        return Err(InvalidParameter {
            parameter: "faces",
            message: "a thick solid removes at least one face: OCCT's thick solid of none is the solid offset, not hollowed".to_owned(),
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
        assert_eq!(OffsetStatus::from_code(11).name(), "error 11");
    }
}
