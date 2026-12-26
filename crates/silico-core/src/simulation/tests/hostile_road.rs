//! What a caller, a mesher, or a solver could get wrong of a whole study: each is refused in
//! the study's own words, and the study that's right is run after it.

use silico_protocol::Blob;

use super::super::*;
use super::body::{flat, round, sides};
use super::corrected::logged;
use super::decks::one_element;
use super::meshed::{pyramid, sides_of_a_block, sides_of_the_pyramid};
use super::road::{BAR, ID, Meshes, Solves, bar, moved, pull, rollers, studied};
use crate::simulation_worker::SolverOutput;
use crate::static_study::{Outcome, Stopped};
use crate::{Error, ErrorCode};

/// The bar of road.rs under these, by a solver that answers `output`.
fn run(fixtures: &[Fixture], loads: &[Load], output: SolverOutput) -> Result<Outcome, Stopped> {
    let mesher = Meshes::new(Ok(bar().0));
    let solver = Solves::new(Ok(output));
    let body = sides(BAR, |at| at);
    studied(&body, &sides_of_a_block(), fixtures, loads, |study| {
        study.run(&mesher, &solver).map(|(_, outcome)| outcome)
    })
}

/// What refused it, before it was solved.
fn unsolved(stopped: Stopped) -> Error {
    match stopped {
        Stopped::Unready(error) | Stopped::Solving(error) => error,
        other => panic!("{other:?}"),
    }
}

/// A face the body hasn't is the caller's bug wherever a study names it, whatever else it names
/// that's right. Faces are counted from 1.
#[test]
fn a_face_the_body_hasnt_is_refused_wherever_its_named() {
    let force = |face, share, along| {
        Load::Force(ForceLoad {
            faces: vec![2, face],
            newtons: 1.0,
            share,
            along,
            reversed: false,
        })
    };
    let along_x = Along::Direction([1.0, 0.0, 0.0]);
    let right = rollers(&[1, 3, 5]);
    for face in [0, 7, u32::MAX] {
        let pressure = Load::Pressure {
            faces: vec![2, face],
            megapascals: 1.0,
            reversed: false,
        };
        for (fixtures, load) in [
            (rollers(&[1, 3, 5, face]), pull()),
            (vec![Fixture::Fixed(vec![1, face])], pull()),
            (right.clone(), force(face, Share::Each, Along::Normal)),
            (right.clone(), force(face, Share::Each, along_x)),
            (right.clone(), force(face, Share::Total, along_x)),
            (right.clone(), pressure),
        ] {
            let error = unsolved(run(&fixtures, std::slice::from_ref(&load), bar().1).unwrap_err());
            assert_eq!(
                (error.code(), error.feature()),
                (ErrorCode::Internal, Some(ID)),
                "{fixtures:?} {load:?}"
            );
            assert!(
                error.message().contains(&format!("face {face} ")),
                "{error}"
            );
        }
    }
    run(&right, &[pull()], bar().1).unwrap();
}

/// A round face has no one normal, so no roller, and no force square to it.
#[test]
fn a_face_that_isnt_flat_has_no_roller_and_no_normal_force() {
    let mut body = sides(BAR, |at| at);
    body[1] = round(5.0, 100.0);
    let into = Load::Force(ForceLoad {
        faces: vec![2],
        newtons: 1.0,
        share: Share::Total,
        along: Along::Normal,
        reversed: false,
    });
    for (fixtures, load) in [(rollers(&[2]), pull()), (rollers(&[1, 3, 5]), into)] {
        let (mesher, solver) = (Meshes::new(Ok(bar().0)), Solves::new(Ok(bar().1)));
        let stopped = studied(&body, &sides_of_a_block(), &fixtures, &[load], |study| {
            study.run(&mesher, &solver).unwrap_err()
        });
        let error = unsolved(stopped);
        assert_eq!(
            error.message(),
            "a study takes the normal of face 2 of its body, which has none"
        );
        assert_eq!(error.feature(), Some(ID));
    }
}

/// A load that's no number, or a fixture with no face, is the caller's bug, whether or not
/// there's anything to solve.
#[test]
fn a_study_with_nothing_to_solve_is_refused_as_any_is() {
    let body: Vec<_> = (0..5).map(|_| flat([0.0, 0.0, -1.0], 64.0)).collect();
    let press = |megapascals| Load::Pressure {
        faces: vec![1],
        megapascals,
        reversed: false,
    };
    // The pyramid of meshed.rs held at every node, and then with its base's middle free.
    for faces in [vec![1, 2, 3, 4, 5], vec![2, 3, 4, 5]] {
        let refused = |more: Option<Fixture>, load: &Load| {
            let mesher = Meshes::new(Ok(pyramid()));
            let solver = Solves::new(Err(Error::bug("it was asked")));
            let fixtures: Vec<_> = [Fixture::Fixed(faces.clone())]
                .into_iter()
                .chain(more)
                .collect();
            let loads = std::slice::from_ref(load);
            let stopped = studied(&body, &sides_of_the_pyramid(), &fixtures, loads, |study| {
                study.run(&mesher, &solver).unwrap_err()
            });
            let error = unsolved(stopped);
            assert_eq!(error.code(), ErrorCode::Internal);
            error.message().to_string()
        };
        assert_eq!(
            refused(None, &press(f64::NAN)),
            "a study's deck was given NaN"
        );
        assert_eq!(
            refused(Some(Fixture::Fixed(vec![])), &press(1.0)),
            "a study's set H2 has no node"
        );
    }
}

/// With no load, or loads that meet their opposites, nothing is all there is to find.
#[test]
fn a_study_with_nothing_on_it_comes_to_nothing() {
    let mesh = bar().0;
    let mesh = Mesh::new(mesh.nodes, mesh.elements).unwrap();
    let still = moved(&mesh, &vec![[0.0; 3]; mesh.nodes().len()]);
    let push = Load::Pressure {
        faces: vec![2],
        megapascals: 100.0,
        reversed: false,
    };
    for loads in [vec![], vec![pull(), push]] {
        let outcome = run(&rollers(&[1, 3, 5]), &loads, still.clone()).unwrap();
        assert_eq!(outcome.loads.len(), loads.len());
        for greatest in [&outcome.highest_stress, &outcome.greatest_movement] {
            assert_eq!((greatest.value, greatest.place.node), (0.0, 0));
        }
        for fixture in &outcome.reactions.fixtures {
            assert_eq!(fixture.force, [0.0; 3]);
        }
    }
    // Under one of them alone, that same answer is wrong.
    let stopped = run(&rollers(&[1, 3, 5]), &[pull()], still).unwrap_err();
    assert!(matches!(stopped, Stopped::Reading(_)), "{stopped:?}");
}

/// A solver's files cut off, swapped, or missing, or one of an answer to another mesh.
#[test]
fn an_answer_that_isnt_this_studys_is_refused() {
    let right = bar().1;
    let whole = right.files[0].clone().unwrap().as_bytes().to_vec();
    let mesh = one_element();
    let of_another = moved(&mesh, &vec![[0.0; 3]; mesh.nodes().len()]);
    let mut answers = vec![vec![], vec![None], of_another.files];
    for keeps in [0, 1, whole.len() / 2, whole.len() - 1] {
        answers.push(vec![Some(Blob::inline(whole[..keeps].to_vec()))]);
    }
    for files in answers {
        let output = SolverOutput {
            files,
            ..right.clone()
        };
        let stopped = run(&rollers(&[1, 3, 5]), &[pull()], output).unwrap_err();
        let Stopped::Reading(error) = stopped else {
            panic!("{stopped:?}");
        };
        assert_eq!(
            (error.code(), error.feature()),
            (ErrorCode::InvalidResult, Some(ID))
        );
    }
    run(&rollers(&[1, 3, 5]), &[pull()], right).unwrap();
}

/// The log's last line of a study that comes to nothing is why.
#[test]
fn a_study_that_comes_to_nothing_is_logged_with_why() {
    let nothing = SolverOutput {
        files: vec![None],
        ..bar().1
    };
    let (stopped, log) = logged(|| run(&rollers(&[1, 3, 5]), &[pull()], nothing));
    let Err(Stopped::Reading(error)) = stopped else {
        panic!("{stopped:?}");
    };
    let last = log.last().unwrap();
    assert!(last.contains("a study came to nothing"), "{last}");
    assert!(last.contains(error.message()), "{last}");
}

/// A fixture or a face the caller gave no name is said by its number.
#[test]
fn what_has_no_name_is_said_by_its_number() {
    let mut body = vec![flat([0.0, 0.0, 1.0], 100.0); 3];
    body.push(flat([0.0, 5e-8, 1.0], 100.0));
    let fixtures: Vec<_> = (0..4).map(|n| Fixture::Roller(vec![n + 1])).collect();
    let error = studied(&body, &[], &fixtures, &[], |mut study| {
        study.called.faces = &[];
        study.ready().unwrap_err()
    });
    assert_eq!(
        error.cause(),
        Some(
            "Roller 1's face 1 and fixture 4's face 4 are 0.000003° from parallel, too close \
             to hold p0000001 between them"
        )
    );
}
