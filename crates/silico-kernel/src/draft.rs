//! A draft: faces of a solid tapered by an angle about a neutral plane (docs/ports/draft.md,
//! §7.1, *The kernel*). OCCT builds it; what's refused is decided here, from the values, the
//! shape's counts, what OCCT said, and the history it reported.

use std::collections::BTreeMap;

use silico_protocol::{DraftStatus, ElementRef, Operation, Refusal, Topology};

use crate::{Built, KernelError, Shape, checked_result, element_kind, ffi, history_of};

/// A drafted shape: the shape and its history, and `drafted`, the input's faces OCCT drafted
/// (each listed, and each its tangent chains reached: docs/ports/draft.md, decision 4),
/// numbered from 1, in increasing order.
pub struct Drafted {
    pub built: Built,
    pub drafted: Vec<u32>,
}

/// `shape`, one solid, its `faces` (numbered from 1 in OCCT's `TopExp::MapShapes` order, as a
/// fillet's edges; a set, so their order changes nothing) drafted by `angle` (radians; its
/// sign is the side the faces lean to) about the plane through `point` square to `normal`,
/// pulled along `pull`: OCCT's `BRepOffsetAPI_DraftAngle`, each face added in increasing
/// order, as FreeCAD 1.1.3's PartDesign Draft adds them. Every face tangent to one listed is
/// drafted with it (OCCT's way, decision 4). The history keeps every face, edge, and vertex,
/// each kept or modified one for one into its image (decision 5).
///
/// Refused before OCCT: values [`silico_protocol::check_draft`] refuses; a shape that isn't
/// one solid and nothing else; and a face it hasn't ([`silico_protocol::draft_refusal`]).
/// Refused by OCCT: a face it can't add (`DraftAddRefused`, naming the face and the element
/// OCCT blamed, which may be a face its tangent chain reached), with no face added after it;
/// a draft it can't build (`DraftBuildRefused`). Refused before OCCT builds it: a face it
/// would draft, listed or reached by tangency, that comes to a point (`DraftFaceComesToAPoint`,
/// a cone's tip), whose build crashes OCCT. Refused after: a result that isn't one
/// solid; one that's invalid, as every operation's is checked; and a history that doesn't map
/// the solid's elements one for one onto the result's (`HistoryNotOneToOne`). A draft that
/// drafts nothing is built: whether that's an error is the feature's to say, from `drafted`.
pub fn draft(
    shape: &Shape,
    faces: &[u32],
    angle: f64,
    point: [f64; 3],
    normal: [f64; 3],
    pull: [f64; 3],
) -> Result<Drafted, KernelError> {
    silico_protocol::check_draft(faces, angle, point, normal, pull)?;
    let _span = tracing::debug_span!("draft", faces = faces.len(), angle).entered();
    let inner = shape.get()?;
    let counts = crate::element_counts(&ffi::count_elements(inner)?);
    let topology = crate::topology(&ffi::topology(inner)?, counts)?;
    let loose = silico_protocol::loose_elements(counts, &topology);
    if let Some(refusal) = silico_protocol::draft_refusal(counts, loose, faces) {
        return Err(KernelError::new(refusal));
    }
    let tips = tips(inner, &topology)?;
    let pointed: Vec<u32> = tips.keys().copied().collect();
    // OCCT drafts the faces in the order it's given them, and a refusal names the first it
    // can't: the same set always goes in the same order.
    let mut sorted = faces.to_vec();
    sorted.sort_unstable();
    let operation = Operation::Draft;
    let point3 = |[x, y, z]: [f64; 3]| ffi::Point3 { x, y, z };
    let how = ffi::DraftHow {
        angle,
        point: point3(point),
        normal: point3(normal),
        pull: point3(pull),
    };
    let mut entries = Vec::new();
    let mut drafted = Vec::new();
    let mut report = ffi::DraftReport {
        stage: ffi::DraftStage::Built,
        face: 0,
        status: 0,
        problem_kind: ffi::Kind::Other,
        problem_index: 0,
        reached: Vec::new(),
    };
    let built = ffi::draft(
        inner,
        &sorted,
        how,
        &pointed,
        &mut entries,
        &mut drafted,
        &mut report,
    )
    .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    let Some(made) = built.as_ref() else {
        return Err(KernelError::new(refusal_of(&report, &tips)));
    };
    let solids = crate::element_counts(&ffi::count_elements(made)?).solids;
    if solids != 1 {
        return Err(KernelError::new(Refusal::ResultNotOneSolid {
            operation,
            solids,
        }));
    }
    let result = checked_result(&[shape], built, operation)?;
    let history = history_of(&[inner], result.get()?, &entries)?;
    if let Some(fault) = history.draft_fault() {
        return Err(KernelError::new(Refusal::HistoryNotOneToOne { fault }));
    }
    Ok(Drafted {
        built: Built {
            shape: result,
            history,
        },
        drafted,
    })
}

/// Each face of `shape` that comes to a point (one of its edges degenerated: a cone's tip, a
/// sphere's pole), with its first such edge in its own order. OCCT's draft build crashes on
/// one its adds reach, at any angle, as FreeCAD 1.1.3's does (break-it, M6.15), so such a
/// draft is refused before it's built.
fn tips(shape: &ffi::Shape, topology: &Topology) -> Result<BTreeMap<u32, u32>, KernelError> {
    let degenerate: Vec<bool> = ffi::edge_facts(shape)?
        .edges
        .iter()
        .map(|edge| edge.degenerate)
        .collect();
    let is_degenerate = |edge: u32| {
        (edge as usize)
            .checked_sub(1)
            .and_then(|i| degenerate.get(i))
            .copied()
            .unwrap_or(false)
    };
    Ok((1u32..)
        .zip(&topology.face_edges)
        .filter_map(|(face, edges)| {
            let tip = edges.iter().copied().find(|&edge| is_degenerate(edge))?;
            Some((face, tip))
        })
        .collect())
}

/// The refusal of a draft OCCT didn't build, from what the bridge reported of it, and the
/// faces that come to a point (`tips`).
fn refusal_of(report: &ffi::DraftReport, tips: &BTreeMap<u32, u32>) -> Refusal {
    let status = DraftStatus::from_code(report.status);
    let problem = element_kind(report.problem_kind)
        .filter(|_| report.problem_index > 0)
        .map(|kind| ElementRef {
            kind,
            index: report.problem_index,
        });
    match report.stage {
        ffi::DraftStage::Add => Refusal::DraftAddRefused {
            face: report.face,
            status,
            problem,
        },
        ffi::DraftStage::Reached => report
            .reached
            .iter()
            .find_map(|face| tips.get(face).map(|&edge| (*face, edge)))
            .map_or_else(
                || Refusal::Internal {
                    what: "the bridge stopped a draft for a face that comes to a point, but reached none".to_owned(),
                },
                |(face, tip)| Refusal::DraftFaceComesToAPoint { face, tip },
            ),
        _ => Refusal::DraftBuildRefused { status, problem },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built_refused(problem_kind: ffi::Kind, problem_index: u32) -> Refusal {
        let report = ffi::DraftReport {
            stage: ffi::DraftStage::Build,
            face: 0,
            status: 3,
            problem_kind,
            problem_index,
            reached: Vec::new(),
        };
        refusal_of(&report, &BTreeMap::new())
    }

    #[test]
    fn a_problem_numbered_zero_names_no_element_whatever_its_kind() {
        // Elements are numbered from 1: a kind with the number 0 is no element, so the
        // refusal names none rather than a Face0.
        assert_eq!(
            built_refused(ffi::Kind::Face, 0),
            Refusal::DraftBuildRefused {
                status: DraftStatus::from_code(3),
                problem: None,
            }
        );
        assert_eq!(
            built_refused(ffi::Kind::Face, 1),
            Refusal::DraftBuildRefused {
                status: DraftStatus::from_code(3),
                problem: Some(ElementRef {
                    kind: silico_protocol::ElementKind::Face,
                    index: 1,
                }),
            }
        );
    }
}
