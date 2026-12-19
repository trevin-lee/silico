//! A thick solid: a solid hollowed by removing faces and offsetting the rest into a wall
//! (docs/ports/shell.md, §7, *The kernel*). OCCT builds it; what's refused is decided here,
//! from the values, the shape's counts, and what the bridge measured of OCCT's result.

use std::collections::BTreeMap;

use silico_protocol::{
    FaceOffset, LENGTH_TOLERANCE, OFFSET_DISTANCE_TOLERANCE, OffsetStatus, Operation, Refusal,
    THICK_SOLID_TOLERANCE, ThickJoin,
};

use crate::{
    Amount, Built, KernelError, QUICK_VOLUME_SLACK, Shape, amount_of, checked_result, ffi,
    history_of,
};

/// `shape`, one solid, hollowed: `faces` removed (numbered from 1 in OCCT's
/// `TopExp::MapShapes` order, as a fillet's edges; a set, so their order changes nothing) and
/// every other face offset by `thickness` (negative into the material), joined by `join`, at
/// FreeCAD's tolerance. The history is the solid's: each face kept and its offset generated,
/// each removed face modified into its rim.
///
/// Refused before OCCT: values [`silico_protocol::check_thick_solid`] refuses; a shape that
/// isn't one solid and nothing else (a face, an edge, or a vertex in no solid beside it); a
/// face it hasn't; and every face of it, which leaves nothing to offset
/// ([`silico_protocol::thick_solid_faces`]).
/// Refused after: OCCT's offset not done, with its status; a result in which no face was
/// offset (OCCT gives the solid back unchanged when the wall passes its middle); offset faces
/// that don't lie the thickness from their faces, each named (a face offset through its
/// centre of curvature, which OCCT builds and calls valid; a point past its face's surface's
/// end, where OCCT carried the offset on, measured only if it's nearer: docs/ports/shell.md,
/// section 7); an offset face too narrow for OCCT to hold apart (the wall as thick as the
/// solid, or within twice its tolerance of it); a wall offset inward whose result holds no
/// less than its base (`grew_inward`), or that reaches outside its base's box
/// (`reaches_outside`); and a result that's empty, inside out, or invalid, as
/// every operation's is checked.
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
    let topology = crate::topology(&ffi::topology(inner)?, counts)?;
    let sorted =
        silico_protocol::thick_solid_faces(counts, &topology, faces).map_err(KernelError::new)?;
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
    for offset in offsets.iter().filter(|o| o.past_end > 0) {
        tracing::debug!(
            face = offset.face,
            past_end = offset.past_end,
            samples = offset.samples,
            nearest_past_end = offset.nearest_past_end,
            "an offset face's points measured past its face's surface's end"
        );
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
    let measure = || -> Result<(f64, f64), KernelError> {
        let precision = silico_protocol::MEASURE_PRECISION;
        Ok((
            ffi::measure(inner, precision)?.volume,
            ffi::measure(result, precision)?.volume,
        ))
    };
    let quick = || -> Result<(f64, f64, f64), KernelError> {
        Ok((
            ffi::rough_amounts(inner)?.volume,
            ffi::rough_amounts(result)?.volume,
            ffi::bounding_diagonal(inner)?,
        ))
    };
    if grew_inward(thickness, quick, measure)? {
        return Err(KernelError::new(Refusal::ResultInvalid {
            operation,
            edges: Vec::new(),
        }));
    }
    let boxes = || -> Result<(ffi::Bounds, ffi::Bounds, f64), KernelError> {
        Ok((
            ffi::tight_bounds(inner)?,
            ffi::tight_bounds(result)?,
            ffi::max_tolerance(result)?,
        ))
    };
    if let Some(distance) = reaches_outside(thickness, boxes)? {
        return Err(KernelError::new(Refusal::ReachesOutside { distance }));
    }
    let result = checked_result(&[shape], built, operation)?;
    let history = history_of(&[inner], result.get()?, &entries)?;
    Ok(Built {
        shape: result,
        history,
    })
}

/// Whether a wall offset inward (`thickness` below 0) holds no less than its base: OCCT's
/// wrong result where the wall passes the solid's middle but not everywhere, which it calls
/// valid (a pointed cone r 5 and 10 tall, its base removed, 5 inward with the arc join, its
/// cavity gone past 2√5: 262.143801, more than the cone's 250π/3 = 261.799388; FreeCAD 1.1.3
/// builds it so; docs/ports/shell.md, section 7, #731). An inward wall takes material away, so
/// its result holds less than its base. `quick` gives the base's and the result's quick
/// volumes and the base's bounding diagonal: a result below its base by more than
/// [`QUICK_VOLUME_SLACK`] of the diagonal cubed (as `amount_of` clears a volume) passes; any
/// other is measured precisely by `precise`, the base's volume and the result's, and passes
/// only if it's less. So a result that grew is refused where the quick measure's error is
/// within that slack, as it is on the shapes it was set by; where it isn't (OCCT's default
/// integration can be 1% off on a face trimmed by curves), a result that grew by less than
/// the error can pass on the quick measure.
/// An outward wall isn't judged: it can hold less than its base (a 1 × 2 × 3 box, a face
/// removed, 0.25 outward: 4.9375).
fn grew_inward(
    thickness: f64,
    quick: impl FnOnce() -> Result<(f64, f64, f64), KernelError>,
    precise: impl FnOnce() -> Result<(f64, f64), KernelError>,
) -> Result<bool, KernelError> {
    if thickness >= 0.0 {
        return Ok(false);
    }
    let (base, result, diagonal) = quick()?;
    if base - result > QUICK_VOLUME_SLACK * diagonal * diagonal * diagonal {
        return Ok(false);
    }
    let (base, result) = precise()?;
    tracing::debug!(
        base,
        result,
        "an inward wall's result measured precisely against its base"
    );
    // Not less: equal, more, or either not a number.
    Ok(result.partial_cmp(&base) != Some(std::cmp::Ordering::Less))
}

/// How far a wall offset inward reaches outside its base, if further than OCCT can tell: by
/// the tight boxes of the base and of the result, the most any side of the result's passes
/// the base's, refused past [`LENGTH_TOLERANCE`] and the result's largest tolerance
/// (`max_tolerance`, as the solid classifier takes it). An inward wall takes material away
/// and adds none, so its result lies inside its base; OCCT carries a wall thicker than a
/// floor or flange on a removed face past that face (a cup with a floor 1 thick, its bottom
/// removed, 4 inward: its floor's offset 3 below the bottom; docs/ports/shell.md, section 7,
/// #735). What such a wall does inside the box, a flange cut through, isn't seen; nor is a
/// removed face that doesn't lie on its base's box (a floor recessed in a foot ring, or a
/// part turned off the axes), nor an overshoot within the result's tolerance and 1e-7, which
/// OCCT can't tell from none. `boxes` gives the base's tight box, the result's, and the
/// result's largest tolerance, asked only for a wall offset inward: one offset outward
/// (`thickness` at least 0) reaches outside its base by design and isn't judged, nor is a
/// pair either of which is empty (an empty result is refused before).
fn reaches_outside(
    thickness: f64,
    boxes: impl FnOnce() -> Result<(ffi::Bounds, ffi::Bounds, f64), KernelError>,
) -> Result<Option<f64>, KernelError> {
    if thickness >= 0.0 {
        return Ok(None);
    }
    let (base, result, tolerance) = boxes()?;
    if !base.bounded || !result.bounded {
        return Ok(None);
    }
    let low = |b: &ffi::Bounds| [b.low.x, b.low.y, b.low.z];
    let high = |b: &ffi::Bounds| [b.high.x, b.high.y, b.high.z];
    let (base_low, base_high) = (low(&base), high(&base));
    let (result_low, result_high) = (low(&result), high(&result));
    let beyond = (0..3)
        .map(|i| (base_low[i] - result_low[i]).max(result_high[i] - base_high[i]))
        .fold(f64::NEG_INFINITY, f64::max);
    tracing::debug!(
        beyond,
        tolerance,
        "an inward wall's result against its base's box"
    );
    Ok((beyond > LENGTH_TOLERANCE + tolerance).then_some(beyond))
}

/// Whether an offset face is too narrow for OCCT to hold apart: its area at most twice OCCT's
/// tolerance times the diagonal of its box, so its mean width is at most twice the tolerance,
/// a tolerance on each of its sides, which OCCT can't tell from no width; or its area isn't a
/// number.
/// (The diagonal, not M1's perimeter of `silico_protocol::sliver`, as the bridge measures it
/// from the face's box at no further cost: the two differ by at most a factor of two on a
/// thin face, both well past any wall Silico builds.)
fn too_narrow(offset: &ffi::FaceDistance) -> bool {
    offset.area.is_nan() || offset.area <= 2.0 * LENGTH_TOLERANCE * offset.diagonal
}

/// The refusal of the offset faces that don't lie `thickness` from their faces, if any does:
/// each face once, at the first of its offsets that's off, in increasing order.
///
/// Every point of a true offset lies `thickness` from its face's surface. A point whose
/// nearest point on the surface is on one of its ends lies past the surface, where OCCT
/// carried the offset on (the intersection join's, or a removed face's cap's, extension of a
/// B-spline wall: `BRepOffset_Tool`'s `EnlargeGeometry`), and is at least `thickness` from
/// it, further by how far past the end it lies. So an offset is off where a point whose
/// nearest point isn't on an end lies further or nearer than `thickness` by more than the
/// tolerance, or has no nearest point (its distance not a number), or where a point whose
/// nearest point is on an end lies nearer by more than it (docs/ports/shell.md, section 7).
fn offsets_off(offsets: &[ffi::FaceDistance], thickness: f64) -> Option<Refusal> {
    let mut off: BTreeMap<u32, f64> = BTreeMap::new();
    for offset in offsets {
        let near = (offset.distance - thickness).abs() <= OFFSET_DISTANCE_TOLERANCE;
        let past_end_nearer = offset.nearest_past_end < thickness - OFFSET_DISTANCE_TOLERANCE;
        if !near {
            off.entry(offset.face).or_insert(offset.distance);
        } else if past_end_nearer {
            off.entry(offset.face).or_insert(offset.nearest_past_end);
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
            nearest_past_end: f64::INFINITY,
            samples: 9,
            past_end: 0,
            area: 1.0,
            diagonal: 1.0,
        }
    }

    /// `at`'s offset with some of its points measured past its face's surface's end, the
    /// nearest of them `nearest`.
    fn past_end(face: u32, distance: f64, nearest: f64) -> ffi::FaceDistance {
        ffi::FaceDistance {
            nearest_past_end: nearest,
            past_end: 3,
            ..at(face, distance)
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
    fn a_point_past_its_surfaces_end_is_off_only_if_it_lies_nearer_than_the_thickness() {
        let tolerance = OFFSET_DISTANCE_TOLERANCE;
        // Further past the end, by any amount, or within the tolerance of the thickness: a
        // loft's wall carried on by the intersection join (P15-H).
        assert_eq!(
            offsets_off(
                &[
                    past_end(1, 2.0, 2.0),
                    past_end(2, 2.0, 2.6),
                    past_end(3, 2.0, 1e6),
                    past_end(4, 2.0, 2.0 - 0.9 * tolerance),
                    past_end(5, 2.0 + 0.9 * tolerance, f64::INFINITY),
                ],
                2.0
            ),
            None
        );
        // Exactly the tolerance nearer: not off, as a point not past an end isn't at exactly
        // the tolerance either way.
        assert_eq!(offsets_off(&[past_end(1, 2.0, 2.0 - tolerance)], 2.0), None);
        // Nearer by more than the tolerance: off, at the nearest such point; and a point whose
        // nearest isn't on an end, off, is reported before it, past the end or not.
        let Some(Refusal::OffsetsOff { offsets, .. }) = offsets_off(
            &[
                past_end(3, 2.0, 1.0),
                past_end(1, 2.0, 2.0 - 2.0 * tolerance),
                past_end(2, 2.6, 1.0),
                past_end(4, f64::NAN, 2.5),
            ],
            2.0,
        ) else {
            panic!("an offset past its end nearer than the thickness wasn't refused");
        };
        let found: Vec<(u32, f64)> = offsets.iter().map(|o| (o.face, o.distance)).collect();
        assert_eq!(found[..3], [(1, 2.0 - 2.0 * tolerance), (2, 2.6), (3, 1.0)]);
        assert_eq!(found[3].0, 4);
        assert!(found[3].1.is_nan());
    }

    #[test]
    fn an_offset_face_narrower_than_the_tolerance_or_unmeasured_is_too_narrow() {
        let face = |area: f64, diagonal: f64| ffi::FaceDistance {
            area,
            diagonal,
            ..at(1, 2.0)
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

    #[test]
    fn an_inward_wall_holding_no_less_than_its_base_is_refused_and_an_outward_one_never_judged() {
        let quick = |base: f64, result: f64, diagonal: f64| {
            move || -> Result<(f64, f64, f64), KernelError> { Ok((base, result, diagonal)) }
        };
        let precise = |base: f64, result: f64| {
            move || -> Result<(f64, f64), KernelError> { Ok((base, result)) }
        };
        let unasked = || -> Result<(f64, f64), KernelError> {
            panic!("measured precisely where the quick measure settles it")
        };
        let unasked_quick =
            || -> Result<(f64, f64, f64), KernelError> { panic!("an outward wall measured") };
        // Diagonal 10: the quick measure settles a result below its base by more than 0.01.
        assert!(!grew_inward(-1.0, quick(100.0, 99.0, 10.0), unasked).unwrap());
        assert!(!grew_inward(-1.0, quick(100.0, 100.0 - 0.0101, 10.0), unasked).unwrap());
        // Within it, or above: measured precisely, less passing, equal or more refused.
        assert!(!grew_inward(-1.0, quick(100.0, 99.995, 10.0), precise(100.0, 99.995)).unwrap());
        assert!(grew_inward(-1.0, quick(100.0, 99.995, 10.0), precise(100.0, 100.0)).unwrap());
        assert!(grew_inward(-1.0, quick(100.0, 101.0, 10.0), precise(100.0, 101.0)).unwrap());
        assert!(grew_inward(-1.0, quick(100.0, 101.0, 10.0), precise(100.0, f64::NAN)).unwrap());
        // The precise measure decides where the quick one doesn't settle it: the cone 5 inward
        // with the arc join, its quick volume within 0.014 of its base's.
        assert!(
            grew_inward(
                -5.0,
                quick(261.8, 261.79, 11.18),
                precise(261.799388, 262.143801)
            )
            .unwrap()
        );
        assert!(!grew_inward(-5.0, quick(261.8, 262.2, 11.18), precise(261.8, 261.7)).unwrap());
        // Exactly 1e-5 of the diagonal cubed below: not settled quickly, so measured.
        let settled = QUICK_VOLUME_SLACK * 10.0 * 10.0 * 10.0;
        assert!(grew_inward(-1.0, quick(0.0, -settled, 10.0), precise(0.0, 0.0)).unwrap());
        // Outward: never judged, whatever it holds (the box 0.25 outward holds 4.9375 < 6).
        assert!(!grew_inward(0.25, unasked_quick, unasked).unwrap());
        assert!(!grew_inward(1.0, unasked_quick, unasked).unwrap());
    }

    #[test]
    fn a_failed_measure_is_the_refusal_not_a_pass() {
        // Either measure's failure comes back as it was, never as a pass.
        let refused = |e: KernelError| e.refusal().clone();
        let failed_quick = || -> Result<(f64, f64, f64), KernelError> {
            Err(KernelError::new(Refusal::NothingOffset))
        };
        let unasked = || -> Result<(f64, f64), KernelError> {
            panic!("measured precisely after the quick measure failed")
        };
        assert_eq!(
            grew_inward(-1.0, failed_quick, unasked).map_err(refused),
            Err(Refusal::NothingOffset)
        );
        let not_done = Refusal::OffsetNotDone {
            status: OffsetStatus::from_code(1),
        };
        let failed =
            || -> Result<(f64, f64), KernelError> { Err(KernelError::new(not_done.clone())) };
        assert_eq!(
            grew_inward(
                -1.0,
                || -> Result<(f64, f64, f64), KernelError> { Ok((1.0, 1.0, 1.0)) },
                failed
            )
            .map_err(refused),
            Err(not_done.clone())
        );
    }

    fn boxed(low: [f64; 3], high: [f64; 3]) -> ffi::Bounds {
        let point = |p: [f64; 3]| ffi::Point3 {
            x: p[0],
            y: p[1],
            z: p[2],
        };
        ffi::Bounds {
            bounded: true,
            low: point(low),
            high: point(high),
        }
    }

    #[test]
    fn a_shapes_largest_tolerance_is_its_elements_own() {
        // A box OCCT makes holds every element at Precision::Confusion(), 1e-7.
        let block = crate::make(&silico_protocol::Primitive::Box {
            dx: 20.0,
            dy: 20.0,
            dz: 20.0,
        })
        .unwrap();
        assert_eq!(ffi::max_tolerance(block.get().unwrap()).unwrap(), 1e-7);
        // NIST CTC 01: its largest vertex, edge, or face tolerance 0.00335, by FreeCAD 1.1.3
        // (tests/adversarial_classify.rs, a_real_part_is_classified_as_freecad_classifies_it).
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/brep/nist_ctc_01_asme1_ap242-e1.brep");
        let mut text = std::fs::read(path).unwrap();
        text.extend_from_slice(&crc32fast::hash(&text).to_le_bytes());
        let part = crate::from_text_brep(&text).unwrap();
        let tolerance = ffi::max_tolerance(part.get().unwrap()).unwrap();
        assert!((tolerance - 0.00335).abs() < 5e-6, "{tolerance}");
    }

    #[test]
    fn an_inward_wall_reaching_past_its_bases_box_further_than_occt_can_tell_is_refused() {
        // The base 80 × 30 × 80 (the cup), the result's largest tolerance 1e-4: it may pass
        // the base's box by 1e-7 + 1e-4 on any side.
        let (base_low, base_high) = ([-40.0, 0.0, -40.0], [40.0, 30.0, 40.0]);
        let tolerance = 1e-4;
        let allowed = LENGTH_TOLERANCE + tolerance;
        let judged = |base: ([f64; 3], [f64; 3]), result: ([f64; 3], [f64; 3]), tolerance| {
            reaches_outside(-4.0, move || {
                Ok((boxed(base.0, base.1), boxed(result.0, result.1), tolerance))
            })
            .unwrap()
        };
        let reaching =
            |low: [f64; 3], high: [f64; 3]| judged((base_low, base_high), (low, high), tolerance);
        // Inside, or on it: passes.
        assert_eq!(reaching(base_low, base_high), None);
        assert_eq!(reaching([-30.0, 5.0, -30.0], [30.0, 20.0, 30.0]), None);
        // Just under what's allowed past each side, either end: passes.
        for axis in 0..3 {
            let (mut low, mut high) = (base_low, base_high);
            low[axis] -= 0.9 * allowed;
            assert_eq!(reaching(low, base_high), None, "low {axis}");
            high[axis] += 0.9 * allowed;
            assert_eq!(reaching(base_low, high), None, "high {axis}");
        }
        // Just over: refused, by how far.
        for axis in 0..3 {
            let (mut low, mut high) = (base_low, base_high);
            low[axis] -= 1.1 * allowed;
            let past = reaching(low, base_high).unwrap();
            assert!((past - 1.1 * allowed).abs() < 1e-12, "low {axis}: {past}");
            high[axis] += 1.1 * allowed;
            let past = reaching(base_low, high).unwrap();
            assert!((past - 1.1 * allowed).abs() < 1e-12, "high {axis}: {past}");
        }
        // Exactly what's allowed past (a corner at 0, so the subtraction is exact): passes.
        let at_zero = ([0.0; 3], [80.0, 30.0, 80.0]);
        let past = |by: f64, tolerance| judged(at_zero, ([-by, 0.0, 0.0], at_zero.1), tolerance);
        assert_eq!(past(allowed, tolerance), None);
        // Both terms count: past the tolerance alone by half of 1e-7 passes; past 1e-7 and a
        // tolerance of 1e-5 by 5e-5 is refused, though it's within 1e-4.
        assert_eq!(past(tolerance + 0.5e-7, tolerance), None);
        assert_eq!(past(5e-5, 1e-5), Some(5e-5));
        // The base's size takes no part: a base 1,000 across, 2e-4 past, refused.
        let large = ([0.0; 3], [1_000.0; 3]);
        assert_eq!(
            judged(large, ([-2e-4, 0.0, 0.0], large.1), tolerance),
            Some(2e-4)
        );
        // The cup at 4 inward: 3 below its bottom, the furthest of its sides.
        assert_eq!(
            reaching([-40.0, -3.0, -40.0], [40.0, 30.5, 40.0]),
            Some(3.0)
        );
        // An outward wall isn't judged, however far it reaches, nor its boxes asked for.
        let unasked = || -> Result<(ffi::Bounds, ffi::Bounds, f64), KernelError> {
            panic!("an outward wall's boxes asked for")
        };
        assert_eq!(reaches_outside(4.0, unasked).unwrap(), None);
        // Nor a pair either of which is empty.
        let outward = boxed([-44.0, -4.0, -44.0], [44.0, 30.0, 44.0]);
        // Empty, with corners that would be refused if they were judged.
        let empty = || ffi::Bounds {
            bounded: false,
            ..boxed([-100.0; 3], [100.0; 3])
        };
        assert_eq!(
            reaches_outside(-4.0, || Ok((
                boxed(base_low, base_high),
                empty(),
                tolerance
            )))
            .unwrap(),
            None
        );
        assert_eq!(
            reaches_outside(-4.0, move || Ok((empty(), outward, tolerance))).unwrap(),
            None
        );
        // The boxes' failure comes back as it was.
        let failed = || -> Result<(ffi::Bounds, ffi::Bounds, f64), KernelError> {
            Err(KernelError::new(Refusal::NothingOffset))
        };
        assert_eq!(
            reaches_outside(-4.0, failed).map_err(|e| e.refusal().clone()),
            Err(Refusal::NothingOffset)
        );
    }
}
