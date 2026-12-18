//! A sweep along a path: a profile's face swept along another sketch's curves
//! (docs/ports/sweep.md, §7, *The kernel request*). OCCT builds it, one
//! `BRepOffsetAPI_MakePipeShell` for each of the face's loops, as FreeCAD's PartDesign Pipe
//! sets it up (`cpp/sweep.h`); what's refused is decided here: from the values; from where
//! OCCT would place each loop, which the bridge reports before anything is swept, against
//! where the core says the path crosses the profile's plane ([`placed_at`]); and from the
//! result.

use silico_protocol::{
    ElementCounts, Ends, LENGTH_TOLERANCE, Operation, PipeStatus, Refusal, SweepOrientation,
    SweepPath, check_sweep, check_sweep_sides,
};

use crate::{
    Amount, Built, KernelError, Returned, Shape, amount_of, assemble_history, checked_result,
    element_counts, face_curve, ffi, number, point3, refused, sweepable, topology,
};

/// `faces`, one face (a profile's region, [`crate::make_faces`]), swept along `path`, turning
/// as `orientation` says, at FreeCAD's tolerance, single-threaded. An open path starts at its
/// first curve's start, the profile swept from where it lies; on a closed one OCCT places each
/// loop where the path crosses the profile's plane nearest the loop's centre. `placement`
/// says where the core finds the path crosses the profile's plane, as a distance along the
/// path from its first point, where every loop of the face must be placed: OCCT's placement
/// of each is asked first (`BRepFill_SectionPlacement`, as the pipe asks it), and a loop
/// placed elsewhere ([`placed_at`]) is refused before anything is swept. The kernel never
/// works out the crossing itself (decision 6).
///
/// The history is OCCT's, as its makers give it (its raw form,
/// [`silico_protocol::History::paired_path_sweep`]): the face as input 0 and the path as
/// input 1, its curves as edges and its points as vertices in the request's order
/// ([`SweepPath`]), each element generating what OCCT says, and an open path's start and end
/// faces as its `ends`. The core pairs each element's sources from it and the result's
/// topology (ARCHITECTURE.md, invariant 2).
///
/// Refused before OCCT: the values [`check_sweep`] refuses; faces that aren't one face on a
/// plane, or one reversed or moved; a profile of more edges, or more side faces, than the
/// kernel builds ([`check_sweep_sides`]: OCCT's pipe takes past the worker's minute, or
/// crashes, on one). Refused after: a loop OCCT would place elsewhere
/// ([`Refusal::LoopMisplaced`]); a loop's pipe not done, with OCCT's status; OCCT's throw;
/// and a result that's invalid, empty, or inside out. Nothing checks that the solid doesn't
/// overlap itself: the core's exact rules stand in for OCCT's self-interference check, which
/// costs hundreds of times the sweep (decision 6, as amended).
pub fn sweep_along(
    faces: &Shape,
    path: &SweepPath,
    orientation: SweepOrientation,
    placement: f64,
) -> Result<Built, KernelError> {
    check_sweep(path, placement).map_err(|invalid| refused(None, invalid))?;
    let _span = tracing::debug_span!("sweep_along", curves = path.curves.len()).entered();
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
    check_sweep_sides(profile.edges, path.curves.len())
        .map_err(|invalid| refused(None, invalid))?;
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
    let how = || ffi::SweepHow {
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
    let operation = Operation::Sweep;
    let places = ffi::sweep_places(inner, &points, &curves, how())
        .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    if let Some(refusal) = misplaced(&places, placement, closed) {
        return Err(KernelError::new(refusal));
    }
    let mut entries = Vec::new();
    let mut facts = ffi::SweepFacts {
        not_done: -1,
        status: 0,
    };
    let mut ends = ffi::EndFaces {
        start: Vec::new(),
        end: Vec::new(),
    };
    let solid = ffi::sweep_along(
        inner,
        &points,
        &curves,
        how(),
        &mut entries,
        &mut ends,
        &mut facts,
    )
    .map_err(|e| KernelError::from(e).during(operation.clone()))?;
    if solid.is_null() {
        return Err(KernelError::new(unbuilt(&facts)));
    }
    let result = checked_result(&[faces], solid, operation.clone())?;
    match amount_of(result.get()?, &[])? {
        // A sweep with no volume (a fixed one folded back on itself) or turned inside out
        // (it crossed itself or was carried backward) isn't a solid, whatever OCCT's check
        // says.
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
    history.ends = Ends {
        start: ends.start,
        end: ends.end,
    };
    history.topology = topology(&ffi::topology(result.get()?)?, counts)?;
    Ok(Built {
        shape: result,
        history,
    })
}

/// Whether OCCT placed a loop at `abscissa` where the core expects it, at `expected`: within
/// [`LENGTH_TOLERANCE`] along the path, or, on a closed path of `length`, along it either way
/// round past its first point (a loop OCCT places just before the first point, at nearly
/// `length`, is at the core's 0).
pub(crate) fn placed_at(abscissa: f64, expected: f64, length: f64, closed: bool) -> bool {
    let mut apart = abscissa - expected;
    if closed {
        if apart > length / 2.0 {
            apart -= length;
        } else if apart < -length / 2.0 {
            apart += length;
        }
    }
    (-LENGTH_TOLERANCE..=LENGTH_TOLERANCE).contains(&apart)
}

/// Why the sweep isn't asked for, from where OCCT would place the face's loops: the face
/// reversed or moved, or the first loop OCCT would place elsewhere than `placement`.
fn misplaced(places: &ffi::SweepPlaces, placement: f64, closed: bool) -> Option<Refusal> {
    if places.moved {
        return Some(moved());
    }
    let (profile_loop, &abscissa) = places
        .placements
        .iter()
        .enumerate()
        .find(|(_, at)| !placed_at(**at, placement, places.length, closed))?;
    Some(Refusal::LoopMisplaced {
        profile_loop: number(profile_loop),
        abscissa,
        expected: placement,
    })
}

/// A face reversed or moved, not as [`crate::make_faces`] makes it.
fn moved() -> Refusal {
    Refusal::InvalidParameter {
        parameter: "faces".to_owned(),
        message: "a sweep along a path takes a profile's face as the kernel made it, not \
                  reversed or moved"
            .to_owned(),
    }
}

/// Why the bridge built nothing: a loop's pipe not done.
fn unbuilt(facts: &ffi::SweepFacts) -> Refusal {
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

    fn places(moved: bool, placements: &[f64], length: f64) -> ffi::SweepPlaces {
        ffi::SweepPlaces {
            moved,
            placements: placements.to_vec(),
            length,
        }
    }

    #[test]
    fn a_loop_is_placed_within_the_length_tolerance_and_round_a_closed_path_either_way() {
        // Open: 1e-7 either side is placed, past it isn't, and nothing wraps.
        assert!(placed_at(10.0, 10.0, 40.0, false));
        assert!(placed_at(10.0 + 0.9e-7, 10.0, 40.0, false));
        assert!(placed_at(10.0 - 0.9e-7, 10.0, 40.0, false));
        assert!(!placed_at(10.0 + 1.1e-7, 10.0, 40.0, false));
        assert!(!placed_at(10.0 - 1.1e-7, 10.0, 40.0, false));
        assert!(!placed_at(40.0, 0.0, 40.0, false));
        assert!(!placed_at(0.0, 40.0, 40.0, false));
        // Closed: OCCT's place at the path's end is the core's at its start, either way
        // round, to the same tolerance.
        assert!(placed_at(40.0, 0.0, 40.0, true));
        assert!(placed_at(0.0, 40.0, 40.0, true));
        assert!(placed_at(40.0 - 0.9e-7, 0.0, 40.0, true));
        assert!(placed_at(0.9e-7, 40.0, 40.0, true));
        assert!(!placed_at(40.0 - 1.1e-7, 0.0, 40.0, true));
        assert!(!placed_at(1.1e-7, 40.0, 40.0, true));
        // Away from the first point, a closed path's tolerance is the open path's, either
        // side, on a path whose length is even or odd.
        for length in [40.0, 41.0] {
            assert!(placed_at(10.0 + 0.9e-7, 10.0, length, true));
            assert!(placed_at(10.0 - 0.9e-7, 10.0, length, true));
            assert!(!placed_at(10.0 + 1.1e-7, 10.0, length, true));
            assert!(!placed_at(10.0 - 1.1e-7, 10.0, length, true));
        }
        // Half the path apart is apart either way.
        assert!(!placed_at(20.0, 0.0, 40.0, true));
        assert!(!placed_at(0.0, 20.0, 40.0, true));
        assert!(!placed_at(30.0, 5.0, 40.0, true));
        // Nothing past a whole turn is taken back further.
        assert!(!placed_at(80.0, 0.0, 40.0, true));
        // Not a number is never placed.
        assert!(!placed_at(f64::NAN, 0.0, 40.0, true));
    }

    #[test]
    fn a_misplaced_loop_is_the_first_placed_elsewhere_and_a_moved_face_comes_first() {
        let Some(Refusal::InvalidParameter { parameter, message }) =
            misplaced(&places(true, &[], 0.0), 1.0, false)
        else {
            panic!("a moved face wasn't refused");
        };
        assert_eq!(parameter, "faces");
        assert_eq!(
            message,
            "a sweep along a path takes a profile's face as the kernel made it, not reversed or moved"
        );
        assert_eq!(
            misplaced(&places(false, &[1.0, 1.0], 40.0), 1.0, false),
            None
        );
        assert_eq!(
            misplaced(&places(false, &[1.0, 65.5, 3.0], 80.0), 1.0, false),
            Some(Refusal::LoopMisplaced {
                profile_loop: 1,
                abscissa: 65.5,
                expected: 1.0,
            })
        );
        assert_eq!(
            misplaced(&places(false, &[7.0, 1.0], 80.0), 1.0, true),
            Some(Refusal::LoopMisplaced {
                profile_loop: 0,
                abscissa: 7.0,
                expected: 1.0,
            })
        );
        // Round a closed path, OCCT's end is the core's start.
        assert_eq!(
            misplaced(&places(false, &[80.0, 0.0], 80.0), 0.0, true),
            None
        );
        assert!(misplaced(&places(false, &[80.0], 80.0), 0.0, false).is_some());
    }

    #[test]
    fn nothing_built_says_which_pipe_wasnt_done() {
        let facts = |not_done: i32| ffi::SweepFacts {
            not_done,
            status: 1,
        };
        assert_eq!(
            unbuilt(&facts(0)),
            Refusal::SweepNotDone {
                profile_loop: 0,
                status: PipeStatus::NotDone,
            }
        );
        assert_eq!(
            unbuilt(&facts(2)),
            Refusal::SweepNotDone {
                profile_loop: 2,
                status: PipeStatus::NotDone,
            }
        );
        assert_eq!(
            unbuilt(&facts(-1)),
            Refusal::NothingReturned {
                what: Returned::Shape,
            }
        );
    }
}
