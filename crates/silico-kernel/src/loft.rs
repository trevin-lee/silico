//! A loft: a solid through sections in order (docs/ports/loft.md, §7, *The kernel request*).
//! OCCT builds it by the kernel's recipe (`cpp/loft.h`); what's refused is decided here, by
//! the request's rules (the protocol's), on the values and on what the bridge measured of
//! each section's face, before OCCT is asked.

use silico_protocol::{
    FaceFacts, LoftStatus, LoopFacts, LoopProblem, Operation, Refusal, check_loft_points,
    loft_sections_refusal,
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
/// the holes. The history has section k as input k (a point a vertex): each loop's edge
/// generating the walls it bounds (ruled; OCCT rules two sections however asked) or the wall
/// through its column (smoothed), each vertex its side edges, the first section's face
/// modified into the first end face, and the last generating the last.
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
                facts.push(Some(face_facts(&measured)));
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
        outcome: 0,
        chain: 0,
        status: 0,
    };
    let built = maker
        .pin_mut()
        .build(&mut entries, &mut end)
        .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    let Some(result) = built.as_ref() else {
        return Err(KernelError::new(match end.outcome {
            2 => Refusal::LoftNoEndFace { chain: end.chain },
            _ => Refusal::LoftNotDone {
                chain: end.chain,
                status: LoftStatus::from_code(end.status),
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

/// The bridge's measures of a section as the protocol's.
fn face_facts(measured: &ffi::LoftFace) -> FaceFacts {
    FaceFacts {
        faces: measured.faces,
        other: measured.other,
        loops: measured
            .loops
            .iter()
            .map(|l| LoopFacts {
                edges: l.edges,
                problem: match l.fault {
                    0 => None,
                    1 => Some(LoopProblem::NotClosed),
                    2 => Some(LoopProblem::EdgeTwice),
                    3 => Some(LoopProblem::NotOneLoop),
                    _ => Some(LoopProblem::Shared),
                },
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_fault_the_bridge_reports_is_its_problem() {
        let measured = ffi::LoftFace {
            faces: 1,
            other: false,
            loops: [0u8, 1, 2, 3, 4]
                .into_iter()
                .map(|fault| ffi::LoftLoop { edges: 4, fault })
                .collect(),
        };
        let problems: Vec<Option<LoopProblem>> = face_facts(&measured)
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
    }
}
