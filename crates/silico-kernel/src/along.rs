//! A sweep along a path: a profile's face swept along another sketch's curves
//! (docs/ports/sweep.md, §7, *The kernel request*). OCCT builds it, one
//! `BRepOffsetAPI_MakePipeShell` for each of the face's loops, as FreeCAD's PartDesign Pipe
//! sets it up (`cpp/sweep.h`); what's refused is decided here, from the values, from where
//! OCCT would place each loop against where the core says it crosses the path, and from the
//! result.

use silico_protocol::{
    ElementCounts, Operation, PipeStatus, Refusal, SweepOrientation, SweepPath, check_sweep,
};

use crate::{
    Amount, Built, KernelError, Returned, Shape, amount_of, assemble_history, checked_result,
    element_counts, face_curve, ffi, number, point3, refused, sweepable, topology,
};

/// `faces`, one face (a profile's region, [`crate::make_faces`]), swept along `path`, turning
/// as `orientation` says, at FreeCAD's tolerance, single-threaded. An open path starts at its
/// first curve's start, the profile swept from where it lies; on a closed one OCCT places each
/// loop where the path crosses the profile's plane nearest the loop's centre. `placements`
/// says where the core expects each loop, its outer then its holes, as a distance along the
/// path from its first point; OCCT's placement is asked first (`BRepFill_SectionPlacement`,
/// as the pipe asks it), and a loop placed elsewhere, by more than OCCT's tolerance (round a
/// closed path either way), is refused before anything is swept. The kernel never works out
/// the crossing itself (decision 6).
///
/// The history has the face as input 0 and the path as input 1, its curves as edges and its
/// points as vertices in the request's order ([`SweepPath`]), each wall face, rail, and
/// element at a joint reported by both its profile element and its path element, and the
/// start and end (an open path's) by the profile's alone
/// ([`silico_protocol::History::path_sweep_fault`]).
///
/// Refused before OCCT: the values [`check_sweep`] refuses; faces that aren't one face on a
/// plane, or one reversed or moved; placements that aren't one for each of the face's loops. Refused after: a loop OCCT
/// would place elsewhere ([`Refusal::LoopMisplaced`]); a loop's pipe not done, with OCCT's
/// status; OCCT's throw; and a result that's invalid, empty, or inside out. Nothing checks
/// that the solid doesn't overlap itself: the core's exact rules stand in for OCCT's
/// self-interference check, which costs hundreds of times the sweep (decision 6, as amended).
pub fn sweep_along(
    faces: &Shape,
    path: &SweepPath,
    orientation: SweepOrientation,
    placements: &[f64],
) -> Result<Built, KernelError> {
    check_sweep(path, placements).map_err(|invalid| refused(None, invalid))?;
    let _span = tracing::debug_span!(
        "sweep_along",
        curves = path.curves.len(),
        loops = placements.len()
    )
    .entered();
    sweepable(faces)?;
    let inner = faces.get()?;
    let profile = element_counts(&ffi::count_elements(inner)?);
    if profile.faces != 1 {
        return Err(KernelError::new(Refusal::InvalidParameter {
            parameter: "faces".to_owned(),
            message: format!(
                "a sweep along a path takes one face, a profile's region, got {}",
                profile.faces
            ),
        }));
    }
    let closed = path.is_closed();
    let points: Vec<ffi::Point3> = path
        .points()
        .into_iter()
        .map(|p| point3(path.plane.place(p)))
        .collect();
    let n = path.curves.len();
    let curves: Vec<ffi::FaceCurve> = path
        .curves
        .iter()
        .enumerate()
        .map(|(i, curve)| {
            // Each curve from its point to the next; a closed path's last back to the first.
            let end = if closed { (i + 1) % n } else { i + 1 };
            face_curve(path.plane, curve, number(i), number(end), true).1
        })
        .collect();
    let plane = path.plane;
    let how = ffi::SweepHow {
        plane: ffi::FacePlane {
            origin: point3(plane.origin()),
            normal: point3(plane.normal()),
            x_axis: point3(plane.x_axis()),
        },
        orientation: match orientation {
            SweepOrientation::Follow => ffi::SweepMode::Follow,
            SweepOrientation::Fixed => ffi::SweepMode::Fixed,
        },
        closed,
    };
    let mut entries = Vec::new();
    let mut facts = ffi::SweepFacts {
        moved: false,
        loops: 0,
        misplaced: -1,
        abscissa: 0.0,
        not_done: -1,
        status: 0,
    };
    let operation = Operation::Sweep;
    let solid = ffi::sweep_along(
        inner,
        &points,
        &curves,
        how,
        placements,
        &mut entries,
        &mut facts,
    )
    .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    if solid.is_null() {
        return Err(KernelError::new(unbuilt(&facts, placements)));
    }
    let result = checked_result(&[faces], solid, operation.clone())?;
    match amount_of(result.get()?, &[])? {
        // A sweep with no volume (a fixed one folded back on itself) or turned inside out
        // isn't a solid, whatever OCCT's check says.
        Amount::None | Amount::InsideOut => {
            return Err(KernelError::new(Refusal::ResultInvalid {
                operation,
                edges: Vec::new(),
            }));
        }
        Amount::Some => {}
    }
    let counts = element_counts(&ffi::count_elements(result.get()?)?);
    let path_counts = ElementCounts {
        faces: 0,
        edges: number(n),
        vertices: number(path.vertex_count()),
        solids: 0,
    };
    let mut history = assemble_history(&[profile, path_counts], counts, &entries)?;
    history.topology = topology(&ffi::topology(result.get()?)?, counts)?;
    Ok(Built {
        shape: result,
        history,
    })
}

/// Why the bridge built nothing: placements that aren't one for each loop, a loop OCCT would
/// place elsewhere, or a loop's pipe not done.
fn unbuilt(facts: &ffi::SweepFacts, placements: &[f64]) -> Refusal {
    if facts.moved {
        return Refusal::InvalidParameter {
            parameter: "faces".to_owned(),
            message: "a sweep along a path takes a profile's face as the kernel made it, not reversed or moved"
                .to_owned(),
        };
    }
    if facts.loops as usize != placements.len() {
        return Refusal::InvalidParameter {
            parameter: "placements".to_owned(),
            message: format!(
                "a sweep places each of the profile's loops, and its face has {}, got {} placements",
                facts.loops,
                placements.len()
            ),
        };
    }
    if let Ok(profile_loop) = u32::try_from(facts.misplaced) {
        return Refusal::LoopMisplaced {
            profile_loop,
            abscissa: facts.abscissa,
            expected: placements
                .get(profile_loop as usize)
                .copied()
                .unwrap_or(f64::NAN),
        };
    }
    if let Ok(profile_loop) = u32::try_from(facts.not_done) {
        return Refusal::SweepNotDone {
            profile_loop,
            status: PipeStatus::from_code(facts.status),
        };
    }
    Refusal::NothingReturned {
        what: Returned::Shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(loops: u32, misplaced: i32, not_done: i32) -> ffi::SweepFacts {
        ffi::SweepFacts {
            moved: false,
            loops,
            misplaced,
            abscissa: 65.5,
            not_done,
            status: 1,
        }
    }

    #[test]
    fn nothing_built_says_why_first_the_count_then_the_place_then_the_pipe() {
        // A face reversed or moved before anything.
        let moved = ffi::SweepFacts {
            moved: true,
            ..facts(2, 0, 0)
        };
        let Refusal::InvalidParameter { parameter, .. } = unbuilt(&moved, &[1.0]) else {
            panic!("a moved face wasn't refused first");
        };
        assert_eq!(parameter, "faces");
        let Refusal::InvalidParameter { parameter, message } = unbuilt(&facts(2, 0, 0), &[1.0])
        else {
            panic!("a count that differs wasn't refused first");
        };
        assert_eq!(parameter, "placements");
        assert_eq!(
            message,
            "a sweep places each of the profile's loops, and its face has 2, got 1 placements"
        );
        assert_eq!(
            unbuilt(&facts(2, 1, 0), &[1.0, 2.5]),
            Refusal::LoopMisplaced {
                profile_loop: 1,
                abscissa: 65.5,
                expected: 2.5,
            }
        );
        assert_eq!(
            unbuilt(&facts(1, -1, 0), &[1.0]),
            Refusal::SweepNotDone {
                profile_loop: 0,
                status: PipeStatus::NotDone,
            }
        );
        assert_eq!(
            unbuilt(&facts(1, -1, -1), &[1.0]),
            Refusal::NothingReturned {
                what: Returned::Shape,
            }
        );
    }
}
