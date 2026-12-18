//! A loft: a solid through sections in order (docs/ports/loft.md, §7, *The kernel request*).
//! OCCT builds it by the kernel's recipe (`cpp/loft.h`); what's refused is decided here, by
//! the request's rules (the protocol's), on the values and on what the bridge measured of
//! each section's face, before OCCT is asked.

use silico_protocol::{
    FaceFacts, LoftStatus, LoopFacts, LoopProblem, Operation, Refusal, check_loft_points,
    loft_built_ruled, loft_sections_refusal,
};

use crate::{Amount, Built, KernelError, Shape, amount_of, ffi, history_of, point3, refused};

/// One of a loft's sections: a face (as `make_faces` makes one region: its outer loop, then at
/// most one hole, each walked as the core matched it), or a point in model space.
#[derive(Clone, Copy)]
pub enum LoftPart<'a> {
    Face(&'a Shape),
    Point([f64; 3]),
}

/// The solid through `sections` in order, ruled or smoothed (at most degree 5), closed through
/// the first section again, with OCCT's matching off: one loft of the outer loops and one of
/// the holes. The history has section k as input k (a point a vertex), its raw form, facts
/// only: the first section's face modified into the first end face, and the last generating
/// the last; built ruled ([`silico_protocol::loft_built_ruled`]: OCCT rules two sections
/// however asked), every section edge and vertex kept and nothing more, which the core pairs
/// with the walls and side edges each bounds in the result
/// ([`silico_protocol::History::paired_loft`]); smoothed, OCCT's `Generated` too, each loop's
/// edge the wall through its column and each vertex its side edge.
///
/// Refused before OCCT: values [`silico_protocol::check_loft`] refuses, and sections
/// [`silico_protocol::loft_sections_refusal`] refuses by what the bridge measured of them.
/// Refused after: OCCT's loft not done, with its chain and status; an end that isn't a point
/// left without its face; and a result that's invalid, empty, or inside out. No self-overlap
/// check (decision 6, as amended): a loft that passes through itself where no rule of the
/// core's sees it is built as FreeCAD builds it, a known wrong result.
pub fn loft(sections: &[LoftPart], ruled: bool, closed: bool) -> Result<Built, KernelError> {
    let points: Vec<Option<[f64; 3]>> = sections
        .iter()
        .map(|part| match part {
            LoftPart::Point(point) => Some(*point),
            LoftPart::Face(_) => None,
        })
        .collect();
    check_loft_points(&points, ruled, closed).map_err(|invalid| refused(None, invalid))?;
    let _span = tracing::debug_span!("loft", sections = sections.len(), ruled, closed).entered();
    let mut maker = ffi::new_loft(ruled, closed)?;
    let mut facts = Vec::with_capacity(sections.len());
    for part in sections {
        match part {
            LoftPart::Face(face) => {
                let measured = maker.pin_mut().add_face(face.get()?)?;
                facts.push(Some(face_facts(&measured)?));
            }
            LoftPart::Point(point) => {
                maker.pin_mut().add_point(&point3(*point))?;
                facts.push(None);
            }
        }
    }
    if let Some(invalid) = loft_sections_refusal(&facts) {
        return Err(refused(None, invalid));
    }
    let operation = Operation::Loft;
    let mut entries = Vec::new();
    let mut end = ffi::LoftEnd {
        kind: ffi::LoftEndKind::Built,
        chain: 0,
        status: ffi::LoftStatusKind::Done,
        code: 0,
    };
    let built = maker
        .pin_mut()
        .build(
            loft_built_ruled(ruled, sections.len()),
            &mut entries,
            &mut end,
        )
        .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    let Some(result) = built.as_ref() else {
        return Err(KernelError::new(match end.kind {
            ffi::LoftEndKind::NoEndFace => Refusal::LoftNoEndFace { chain: end.chain },
            // Not done, or (the bridge's bug) built with no shape: OCCT's word for it.
            _ => Refusal::LoftNotDone {
                chain: end.chain,
                status: status(end.status, end.code),
            },
        }));
    };
    let invalid = || {
        KernelError::new(Refusal::ResultInvalid {
            operation: operation.clone(),
            edges: Vec::new(),
        })
    };
    if !matches!(amount_of(result, &[])?, Amount::Some) || !ffi::is_valid(result)? {
        return Err(invalid());
    }
    let mut inputs = Vec::with_capacity(sections.len());
    for k in 0..sections.len() {
        inputs.push(maker.section(u32::try_from(k).map_err(|_| invalid())?)?);
    }
    let history = history_of(&inputs, result, &entries)?;
    Ok(Built {
        shape: Shape::new(built).with_validity(true),
        history,
    })
}

/// OCCT's status as the bridge named it, or by its number.
fn status(kind: ffi::LoftStatusKind, code: u32) -> LoftStatus {
    match kind {
        ffi::LoftStatusKind::Done => LoftStatus::Done,
        ffi::LoftStatusKind::NotDone => LoftStatus::NotDone,
        ffi::LoftStatusKind::NotSameTopology => LoftStatus::NotSameTopology,
        ffi::LoftStatusKind::ProfilesInconsistent => LoftStatus::ProfilesInconsistent,
        ffi::LoftStatusKind::WrongUsage => LoftStatus::WrongUsage,
        ffi::LoftStatusKind::Null3DCurve => LoftStatus::Null3DCurve,
        ffi::LoftStatusKind::Failed => LoftStatus::Failed,
        _ => LoftStatus::Other { code },
    }
}

/// The bridge's measures of a section as the protocol's.
fn face_facts(measured: &ffi::LoftFace) -> Result<FaceFacts, KernelError> {
    let mut loops = Vec::with_capacity(measured.loops.len());
    for l in &measured.loops {
        let problem = match l.fault {
            ffi::LoftLoopFault::None => None,
            ffi::LoftLoopFault::NotClosed => Some(LoopProblem::NotClosed),
            ffi::LoftLoopFault::EdgeTwice => Some(LoopProblem::EdgeTwice),
            ffi::LoftLoopFault::NotOneLoop => Some(LoopProblem::NotOneLoop),
            ffi::LoftLoopFault::Shared => Some(LoopProblem::Shared),
            // The bridge names only these; any other value is the bridge's bug.
            other => {
                return Err(KernelError::new(Refusal::InvalidParameter {
                    parameter: "sections".to_owned(),
                    message: format!(
                        "the bridge gave a section's loop a fault Silico doesn't know ({})",
                        other.repr
                    ),
                }));
            }
        };
        loops.push(LoopFacts {
            edges: l.edges,
            problem,
        });
    }
    Ok(FaceFacts {
        faces: measured.faces,
        other: measured.other,
        loops,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_fault_the_bridge_reports_is_its_problem() {
        let faults = [
            ffi::LoftLoopFault::None,
            ffi::LoftLoopFault::NotClosed,
            ffi::LoftLoopFault::EdgeTwice,
            ffi::LoftLoopFault::NotOneLoop,
            ffi::LoftLoopFault::Shared,
        ];
        let measured = |faults: &[ffi::LoftLoopFault]| ffi::LoftFace {
            faces: 1,
            other: false,
            loops: faults
                .iter()
                .map(|&fault| ffi::LoftLoop { edges: 4, fault })
                .collect(),
        };
        let problems: Vec<Option<LoopProblem>> = face_facts(&measured(&faults))
            .unwrap()
            .loops
            .iter()
            .map(|l| l.problem)
            .collect();
        assert_eq!(
            problems,
            [
                None,
                Some(LoopProblem::NotClosed),
                Some(LoopProblem::EdgeTwice),
                Some(LoopProblem::NotOneLoop),
                Some(LoopProblem::Shared)
            ]
        );
        let unknown = ffi::LoftLoopFault { repr: 9 };
        let error = face_facts(&measured(&[unknown])).unwrap_err();
        assert!(error.message().contains("(9)"), "{}", error.message());
    }

    #[test]
    fn each_status_the_bridge_reports_is_its_status() {
        for (kind, want) in [
            (ffi::LoftStatusKind::Done, LoftStatus::Done),
            (ffi::LoftStatusKind::NotDone, LoftStatus::NotDone),
            (
                ffi::LoftStatusKind::NotSameTopology,
                LoftStatus::NotSameTopology,
            ),
            (
                ffi::LoftStatusKind::ProfilesInconsistent,
                LoftStatus::ProfilesInconsistent,
            ),
            (ffi::LoftStatusKind::WrongUsage, LoftStatus::WrongUsage),
            (ffi::LoftStatusKind::Null3DCurve, LoftStatus::Null3DCurve),
            (ffi::LoftStatusKind::Failed, LoftStatus::Failed),
            (ffi::LoftStatusKind::Other, LoftStatus::Other { code: 7 }),
            (
                ffi::LoftStatusKind { repr: 200 },
                LoftStatus::Other { code: 7 },
            ),
        ] {
            assert_eq!(status(kind, 7), want);
        }
    }
}
