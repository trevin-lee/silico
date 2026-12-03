//! A thick solid: a solid hollowed by removing faces and offsetting the rest into a wall
//! (docs/ports/shell.md, §7, *The kernel*). OCCT builds it; what's refused is decided here,
//! from the values, the shape's counts, and what the bridge measured of OCCT's result.

use std::collections::BTreeMap;

use silico_protocol::{
    FaceOffset, LENGTH_TOLERANCE, OFFSET_DISTANCE_TOLERANCE, OffsetStatus, Operation, Refusal,
    THICK_SOLID_TOLERANCE, ThickJoin,
};

use crate::{Amount, Built, KernelError, Shape, amount_of, checked_result, ffi, history_of};

/// `shape`, one solid, hollowed: `faces` removed (numbered from 1 in OCCT's
/// `TopExp::MapShapes` order, as a fillet's edges; a set, so their order changes nothing) and
/// every other face offset by `thickness` (negative into the material), joined by `join`, at
/// FreeCAD's tolerance. The history is the solid's: each face kept and its offset generated,
/// each removed face modified into its rim.
///
/// Refused before OCCT: values [`silico_protocol::check_thick_solid`] refuses; a shape that
/// isn't one solid and nothing else (a face, an edge, or a vertex in no solid beside it); a
/// face it hasn't; and every face of it, which leaves nothing to offset
/// ([`silico_protocol::thick_solid_refusal`]).
/// Refused after: OCCT's offset not done, with its status; a result in which no face was
/// offset (OCCT gives the solid back unchanged when the wall passes its middle); offset faces
/// that don't lie the thickness from their faces, each named (a face offset through its
/// centre of curvature, which OCCT builds and calls valid); an offset face too narrow for
/// OCCT to hold apart (the wall as thick as the solid, or within twice its tolerance of it); and a result that's empty, inside out, or invalid, as every
/// operation's is checked.
pub fn thick_solid(
    shape: &Shape,
    faces: &[u32],
    thickness: f64,
    join: ThickJoin,
) -> Result<Built, KernelError> {
    silico_protocol::check_thick_solid(faces, thickness)?;
    let _span = tracing::debug_span!("thick_solid", faces = faces.len(), thickness).entered();
    let inner = shape.get()?;
    let counts = crate::element_counts(&ffi::count_elements(inner)?);
    let loose =
        silico_protocol::loose_elements(counts, &crate::topology(&ffi::topology(inner)?, counts)?);
    if let Some(refusal) = silico_protocol::thick_solid_refusal(counts, loose, faces) {
        return Err(KernelError::new(refusal));
    }
    // OCCT keeps the faces in the order it's given them, and its result can follow that
    // order (docs/ports/shell.md, §0): the same set always goes in the same order.
    let mut sorted = faces.to_vec();
    sorted.sort_unstable();
    let operation = Operation::ThickSolid;
    let how = ffi::ThickHow {
        thickness,
        join: match join {
            ThickJoin::Arc => ffi::ThickJoinKind::Arc,
            ThickJoin::Intersection => ffi::ThickJoinKind::Intersection,
        },
        tolerance: THICK_SOLID_TOLERANCE,
    };
    let mut entries = Vec::new();
    let mut offsets = Vec::new();
    let mut status = 0;
    let built = ffi::thick_solid(inner, &sorted, how, &mut entries, &mut offsets, &mut status)
        .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    let Some(result) = built.as_ref() else {
        return Err(KernelError::new(Refusal::OffsetNotDone {
            status: OffsetStatus::from_code(status),
        }));
    };
    if offsets.is_empty() {
        return Err(KernelError::new(Refusal::NothingOffset));
    }
    if let Some(off) = offsets_off(&offsets, thickness.abs()) {
        return Err(KernelError::new(off));
    }
    // An offset face too narrow for OCCT to hold apart: the wall as thick as the solid, its
    // offset landing on (or within twice the tolerance of) a removed face's plane (a 4 mm plate
    // shelled 4 inward with the intersection join), which OCCT calls valid, hollowing nothing.
    if offsets.iter().any(too_narrow) {
        return Err(KernelError::new(Refusal::ResultInvalid {
            operation,
            edges: Vec::new(),
        }));
    }
    match amount_of(result, &[inner])? {
        // An empty result or one turned inside out isn't a solid, whatever OCCT's check says
        // (both floors of a blind hole and the top, on patch 0001's order alone, §0).
        Amount::None | Amount::InsideOut => {
            return Err(KernelError::new(Refusal::ResultInvalid {
                operation,
                edges: Vec::new(),
            }));
        }
        Amount::Some => {}
    }
    let result = checked_result(&[shape], built, operation)?;
    let history = history_of(&[inner], result.get()?, &entries)?;
    Ok(Built {
        shape: result,
        history,
    })
}

/// Whether an offset face is too narrow for OCCT to hold apart: its area at most twice OCCT's
/// tolerance times the diagonal of its box, so its mean width is at most twice the tolerance,
/// where the tolerance spheres of the vertices on its two sides touch and OCCT merges them (a
/// pocket 2e-7 deep comes back with its four short edges gone); or its area isn't a number.
/// (The diagonal, not M1's perimeter of `silico_protocol::sliver`, as the bridge measures it
/// from the face's box at no further cost: the two differ by at most a factor of two on a
/// thin face, both well past any wall Silico builds.)
fn too_narrow(offset: &ffi::FaceDistance) -> bool {
    offset.area.is_nan() || offset.area <= 2.0 * LENGTH_TOLERANCE * offset.diagonal
}

/// The refusal of the offset faces that don't lie `thickness` from their faces, if any does:
/// each face once, at the first of its offsets that's off, in increasing order. A distance
/// that isn't a number (OCCT's projection found no point) is off.
fn offsets_off(offsets: &[ffi::FaceDistance], thickness: f64) -> Option<Refusal> {
    let mut off: BTreeMap<u32, f64> = BTreeMap::new();
    for offset in offsets {
        let near = (offset.distance - thickness).abs() <= OFFSET_DISTANCE_TOLERANCE;
        if !near {
            off.entry(offset.face).or_insert(offset.distance);
        }
    }
    (!off.is_empty()).then(|| Refusal::OffsetsOff {
        offsets: off
            .into_iter()
            .map(|(face, distance)| FaceOffset { face, distance })
            .collect(),
        thickness,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(face: u32, distance: f64) -> ffi::FaceDistance {
        ffi::FaceDistance {
            face,
            distance,
            area: 1.0,
            diagonal: 1.0,
        }
    }

    #[test]
    fn an_offset_is_off_past_the_tolerance_either_way_or_unmeasured() {
        let tolerance = OFFSET_DISTANCE_TOLERANCE;
        assert_eq!(
            offsets_off(
                &[
                    at(1, 2.0),
                    at(2, 2.0 + 0.9 * tolerance),
                    at(3, 2.0 - 0.9 * tolerance),
                ],
                2.0
            ),
            None
        );
        let Some(Refusal::OffsetsOff { offsets, thickness }) = offsets_off(
            &[
                at(4, 4.0),
                at(1, 2.0 + 2.0 * tolerance),
                at(1, 9.0),
                at(3, 2.0),
                at(2, f64::NAN),
            ],
            2.0,
        ) else {
            panic!("offsets off weren't refused");
        };
        assert_eq!(thickness, 2.0);
        let faces: Vec<u32> = offsets.iter().map(|o| o.face).collect();
        assert_eq!(faces, [1, 2, 4], "each face once, in order");
        assert_eq!(
            offsets[0].distance,
            2.0 + 2.0 * tolerance,
            "the first that's off"
        );
        assert!(offsets[1].distance.is_nan());
        assert_eq!(offsets[2].distance, 4.0);
    }

    #[test]
    fn an_offset_face_narrower_than_the_tolerance_or_unmeasured_is_too_narrow() {
        let face = |area: f64, diagonal: f64| ffi::FaceDistance {
            face: 1,
            distance: 2.0,
            area,
            diagonal,
        };
        // 12 long: a face 2e-8 or 2e-7 wide (area 2.4e-7, 2.4e-6) is, one 0.1 wide isn't.
        assert!(too_narrow(&face(2.4e-7, 12.0)));
        assert!(too_narrow(&face(2.4e-6, 12.0)));
        assert!(!too_narrow(&face(2.4e-6 * 1.001, 12.0)));
        assert!(!too_narrow(&face(1.2, 12.0)));
        assert!(too_narrow(&face(0.0, 12.0)));
        assert!(too_narrow(&face(f64::NAN, 12.0)));
        // A small face isn't narrow for being small: 1e-3 square.
        assert!(!too_narrow(&face(1e-6, 1.5e-3)));
    }
}
