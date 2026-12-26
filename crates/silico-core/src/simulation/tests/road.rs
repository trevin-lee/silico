//! A static study run whole, [`static_study`](crate::static_study)'s stages in turn, on a
//! mesher and a solver that answer what's worked by hand here.

use std::cell::Cell;
use std::sync::Mutex;

use silico_protocol::{Blob, FaceDescription, MemoryWatch, ShapeData};

use super::super::*;
use super::block::{SAID, recorded_of};
use super::body::{flat, near, sides};
use super::direct::Reads;
use super::judged::pulled;
use super::meshed::{pyramid, sides_of_a_block, sides_of_the_pyramid, whole};
use crate::document::Length;
use crate::mesh_worker::{Mesher, Meshing, NoMesh, StopMesh};
use crate::simulation_worker::{Solver, SolverOutput, Solving, StopSolve};
use crate::static_study::{Body, Called, StaticStudy, Stopped};
use crate::{Error, ErrorCode};

/// A mesher that answers this, and keeps the sizes it was asked for.
pub(super) struct Meshes {
    answer: Result<Meshed, NoMesh>,
    asked: Mutex<Vec<Sizes>>,
}

impl Meshes {
    pub(super) fn new(answer: Result<Meshed, NoMesh>) -> Self {
        Self {
            answer,
            asked: Mutex::default(),
        }
    }
}

impl Mesher for Meshes {
    fn mesh(
        &self,
        solid: &ShapeData,
        sizes: Sizes,
        meshing: Meshing<'_>,
        started: &dyn Fn(StopMesh),
    ) -> Result<Meshed, NoMesh> {
        assert_eq!(*solid, solid_of_the_study());
        assert_eq!((meshing.id, meshing.name), (ID, NAME));
        started(Box::new(|| {}));
        self.asked.lock().unwrap().push(sizes);
        self.answer.clone()
    }
}

/// A solver that answers the first deck it's given with this, and any after it as [`bar`]'s
/// would be; and keeps each.
pub(super) struct Solves {
    answer: Result<SolverOutput, Error>,
    asked: Mutex<Vec<String>>,
}

impl Solves {
    pub(super) fn new(answer: Result<SolverOutput, Error>) -> Self {
        Self {
            answer,
            asked: Mutex::default(),
        }
    }
}

impl Solver for Solves {
    fn solve_deck(
        &self,
        deck: Blob,
        solving: Solving<'_>,
        started: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error> {
        assert_eq!((solving.id, solving.name), (ID, NAME));
        started(Box::new(|| {}));
        let text = String::from_utf8(deck.as_bytes().to_vec()).unwrap();
        let said = format!("{} nodes, {} elements\n", solving.nodes, solving.elements);
        let mut asked = self.asked.lock().unwrap();
        asked.push(said + &text);
        if asked.len() == 1 || self.answer.is_err() {
            return self.answer.clone();
        }
        Reads::new(&pulled(|at| at).0.deck()).solve_deck(deck, solving, started)
    }
}

/// What `ccx` leaves once it has moved `mesh`'s nodes so.
pub(super) fn moved(mesh: &Mesh, movements: &[[f64; 3]]) -> SolverOutput {
    SolverOutput {
        exit: 0,
        said: SAID.to_string(),
        complained: String::new(),
        files: vec![Some(Blob::inline(recorded_of(mesh, movements)))],
        millis: 0,
        free: 0,
        memory: MemoryWatch::NotMeasured,
    }
}

pub(super) const ID: &str = "y0000001";
const NAME: &str = "Bracket under load";

fn solid_of_the_study() -> ShapeData {
    ShapeData::unchecked(Blob::inline(b"a bar".to_vec()))
}

/// Asks `with` for what it makes of a study of these, of steel, at a size of 2 mm.
pub(super) fn studied<T>(
    faces: &[FaceDescription],
    face_edges: &[Vec<u32>],
    fixtures: &[Fixture],
    loads: &[Load],
    with: impl FnOnce(StaticStudy<'_>) -> T,
) -> T {
    let names: Vec<_> = (1..=faces.len())
        .map(|n| format!("p0000001.pad.Face{n}"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    with(StaticStudy {
        called: Called {
            id: ID,
            name: NAME,
            body: "p0000001",
            fixtures: &["Roller 1", "Roller 2", "Roller 3"],
            faces: &names,
        },
        body: Body {
            solid: &solid_of_the_study(),
            faces,
            face_edges,
        },
        size: Length::from_nm(2_000_000),
        material: Elastic {
            pascals: 210_000_000_000,
            poisson: Proportion::from_billionths(300_000_000),
        },
        fixtures,
        loads,
    })
}

pub(super) const BAR: [f64; 3] = [100.0, 10.0, 10.0];

pub(super) fn rollers(faces: &[u32]) -> Vec<Fixture> {
    faces
        .iter()
        .map(|&face| Fixture::Roller(vec![face]))
        .collect()
}

/// 100 MPa pulling the bar's far end.
pub(super) fn pull() -> Load {
    Load::Pressure {
        faces: vec![2],
        megapascals: 100.0,
        reversed: true,
    }
}

/// A bar in a corner of the axes, on a roller on each of its three faces there and pulled along
/// itself by 100 MPa: how it's meshed, and what `ccx` would answer. It goes out by 100 ÷
/// 210,000 of its length, and in across itself by 0.3 of that.
pub(super) fn bar() -> (Meshed, SolverOutput) {
    let meshed = whole([5, 1, 1], |at| {
        std::array::from_fn(|axis| BAR[axis] * at[axis])
    });
    let mesh = Mesh::new(meshed.nodes.clone(), meshed.elements.clone()).unwrap();
    let strain = 100.0 / 210_000.0;
    let along = [strain, -0.3 * strain, -0.3 * strain];
    let movements = mesh.nodes().iter();
    let movements = movements.map(|at| std::array::from_fn(|axis| along[axis] * at[axis]));
    let output = moved(&mesh, &movements.collect::<Vec<_>>());
    (meshed, output)
}

/// Its stress is 100 MPa all over, so the first of its nodes has the highest; its far corner
/// moves by (0.0476190, −0.00142857, −0.00142857), whose length is 0.0476619; and what holds
/// it pushes back with the load's 10,000 N.
#[test]
fn a_bar_is_run_from_its_shape_to_its_stress() {
    let (meshed, output) = bar();
    let (mesher, solver) = (Meshes::new(Ok(meshed)), Solves::new(Ok(output)));
    let body = sides(BAR, |at| at);
    let (mesh, outcome) = studied(
        &body,
        &sides_of_a_block(),
        &rollers(&[1, 3, 5]),
        &[pull()],
        |study| study.run(&mesher, &solver).unwrap(),
    );
    assert_eq!(
        *mesher.asked.lock().unwrap(),
        [Sizes::new(Length::from_nm(2_000_000))]
    );
    let [asked, again] = &solver.asked.lock().unwrap()[..] else {
        panic!("not two solves");
    };
    assert!(!again.contains("** Load"), "{again}");
    // 11 × 3 × 3 places, and 6 elements in each of 5 cells.
    assert!(
        asked.starts_with("99 nodes, 30 elements\n** Units"),
        "{asked}"
    );
    for part in [
        "\n** Fixture 1: roller\n*NSET, NSET=H1\n",
        "\n** Fixture 3: roller\n*NSET, NSET=H3\n",
        "\n** Load 1: pressure\n*NSET, NSET=L1\n",
        "\n*ELASTIC\n210000,0.3\n",
    ] {
        assert!(asked.contains(part), "{part:?} isn't in {asked}");
    }

    let highest = &outcome.highest_stress;
    assert!((highest.value - 100.0).abs() < 1e-9, "{}", highest.value);
    assert_eq!(highest.place.node, 0);
    let farthest = &outcome.greatest_movement;
    assert!((farthest.value - 0.047_661_885_493_528).abs() < 1e-15);
    assert_eq!(farthest.place.point, BAR);
    let corner = Within::Skin {
        faces: [2, 4, 6].into(),
        edges: [6, 8, 12].into(),
    };
    assert_eq!(farthest.place.within, corner);
    assert_eq!(mesh.mesh().nodes().len(), outcome.solved.movements.len());

    near(outcome.loads[0].force, [10_000.0, 0.0, 0.0], 1e-8);
    let [end, side, below] = &outcome.reactions.fixtures[..] else {
        panic!("{:?}", outcome.reactions);
    };
    near(end.force, [-10_000.0, 0.0, 0.0], 1e-8);
    near(end.moment([0.0, 5.0, 5.0]), [0.0; 3], 1e-7);
    near(side.force, [0.0; 3], 1e-8);
    near(below.force, [0.0; 3], 1e-8);
}

/// A pyramid whose fourteen nodes are all on its five faces, and all five fixed: `ccx` has
/// nothing to solve, and isn't asked. Its base, 8 mm by 8, is pushed up by 2 MPa, 128 N
/// through (4, 4, 0), and its weight is 30 N through (3, 3, 2). So the loads turn by
/// (512 − 90, −512 + 90, 0) about the origin, and the fixture gives back both.
#[test]
fn a_body_held_every_way_at_every_node_is_answered_with_no_solve() {
    let up = Load::Pressure {
        faces: vec![1],
        megapascals: 2.0,
        reversed: false,
    };
    let weight = Load::Gravity {
        kilograms: 3.0,
        acceleration: 10.0,
        direction: [0.0, 0.0, -1.0],
        reversed: false,
    };
    let body: Vec<_> = (0..5).map(|_| flat([0.0, 0.0, -1.0], 64.0)).collect();
    let mesher = Meshes::new(Ok(pyramid()));
    let solver = Solves::new(Err(Error::bug("it was asked")));
    let loads = [up, weight];
    let run = |faces: Vec<u32>| {
        let fixtures = [Fixture::Fixed(faces)];
        studied(&body, &sides_of_the_pyramid(), &fixtures, &loads, |study| {
            study.run(&mesher, &solver)
        })
    };
    let (_, outcome) = run(vec![1, 2, 3, 4, 5]).unwrap();
    assert!(solver.asked.lock().unwrap().is_empty());
    let [held] = &outcome.reactions.fixtures[..] else {
        panic!("{:?}", outcome.reactions);
    };
    near(held.force, [0.0, 0.0, -98.0], 1e-12);
    near(held.moment([0.0; 3]), [-422.0, 422.0, 0.0], 1e-11);
    assert!(
        outcome
            .solved
            .movements
            .iter()
            .all(|moved| *moved == [0.0; 3])
    );
    for greatest in [outcome.highest_stress, outcome.greatest_movement] {
        assert_eq!((greatest.value, greatest.place.node), (0.0, 0));
    }
    assert_eq!(outcome.solved.balance, Balance::default());

    // With its base free but for its rim, the one node inside that isn't held can move.
    run(vec![2, 3, 4, 5]).unwrap_err();
    assert_eq!(solver.asked.lock().unwrap().len(), 1);
}

/// What a body is told that's left free to move, with nothing meshed.
fn unready(faces: &[FaceDescription], fixtures: &[Fixture]) -> Error {
    let mesher = Meshes::new(Ok(Meshed::default()));
    let solver = Solves::new(Err(Error::bug("it was asked")));
    let stopped = studied(faces, &[], fixtures, &[pull()], |study| {
        study.run(&mesher, &solver).unwrap_err()
    });
    assert!(mesher.asked.lock().unwrap().is_empty());
    match stopped {
        Stopped::Unready(error) => error,
        other => panic!("{other:?}"),
    }
}

/// Section 10.3's words for each count of directions held (2.4), an axis by its name and
/// another direction by its parts.
#[test]
fn a_body_that_can_move_is_refused_before_its_meshed() {
    let mut body = sides(BAR, |at| at);
    body.push(flat([0.6, 0.8, 0.0], 100.0));
    // Told from the last only past the millionth that an axis is said to.
    body.push(flat([0.6, 0.8, -1e-9], 100.0));
    for (fixtures, moves) in [
        (
            vec![],
            "slides along X, along Y, and along Z, and turns about X, about Y, and about Z",
        ),
        (
            rollers(&[1]),
            "slides along Y and along Z, and turns about X",
        ),
        (rollers(&[1, 2, 3]), "slides along Z"),
        (
            rollers(&[7]),
            "slides along Z and along (0.8, -0.6, 0), and turns about (0.6, 0.8, 0)",
        ),
        (
            rollers(&[8]),
            "slides along Z and along (0.8, -0.6, 0), and turns about (0.6, 0.8, 0)",
        ),
    ] {
        let by_hand = Error::new(
            ErrorCode::InvalidInput,
            format!("y0000001 \"Bracket under load\": p0000001 {moves}"),
        )
        .with_feature("y0000001")
        .with_parameter("fixtures")
        .with_suggestion(
            "fix a face, or hold it by rollers on three faces whose normals aren't in one plane",
        );
        assert_eq!(unready(&body, &fixtures), by_hand);
    }
}

/// A bar nothing holds, pulled at both ends: its stress is right wherever it has drifted to, and
/// it balances. So it's refused before it's solved, whichever stages the caller runs.
#[test]
fn a_body_that_can_move_is_never_posed() {
    let (mesher, solver) = (
        Meshes::new(Ok(bar().0)),
        Solves::new(Err(Error::bug("it was asked"))),
    );
    let both_ends = Load::Pressure {
        faces: vec![1, 2],
        megapascals: 100.0,
        reversed: true,
    };
    let body = sides(BAR, |at| at);
    let (posed, refused) = studied(&body, &sides_of_a_block(), &[], &[both_ends], |study| {
        let mesh = study.mesh(&mesher, &|_| {}).unwrap();
        let posed = study
            .pose(&mesh)
            .and_then(|posed| posed.solve(&solver, &|_| {}));
        (posed.unwrap_err(), study.ready().unwrap_err())
    });
    assert_eq!(posed, refused);
    assert_eq!(posed.parameter(), Some("fixtures"));
}

/// Where a roller all but holds the body, the cause says which, by how much, and what it's too
/// near (section 2.4). 5 × 10⁻⁸ rad is 0.00000286479°.
#[test]
fn a_roller_that_all_but_holds_a_body_is_named() {
    let body = [
        flat([1.0, 0.0, 0.0], 100.0),
        flat([0.0, 1.0, 0.0], 100.0),
        flat([1.0, 0.0, 5e-8], 100.0),
    ];
    let cause = |faces: &[u32]| unready(&body, &rollers(faces)).cause().map(str::to_string);
    assert_eq!(
        cause(&[1, 3]).unwrap(),
        "Roller 1's p0000001.pad.Face1 and Roller 2's p0000001.pad.Face3 are 0.000003° from \
         parallel, too close to hold p0000001 between them"
    );
    assert_eq!(
        cause(&[1, 2, 3]).unwrap(),
        "Roller 3's p0000001.pad.Face3 is 0.000003° from parallel to the line that Roller 1's \
         p0000001.pad.Face1 and Roller 2's p0000001.pad.Face2 leave free, too close to hold \
         p0000001 along it"
    );
    assert_eq!(cause(&[1, 2]), None);
}

/// Each says the stage it stopped at, and keeps the words of what stopped it.
#[test]
fn a_run_that_stops_says_at_which_stage() {
    let (meshed, output) = bar();
    let body = sides(BAR, |at| at);
    let run = |mesher: Result<Meshed, NoMesh>, solver, loads: &[Load]| {
        let (mesher, solver) = (Meshes::new(mesher), Solves::new(solver));
        let fixtures = rollers(&[1, 3, 5]);
        studied(&body, &sides_of_a_block(), &fixtures, loads, |study| {
            study.run(&mesher, &solver).unwrap_err()
        })
    };

    let crashed = Error::new(ErrorCode::WorkerCrashed, "it crashed");
    let failed = NoMesh::Failed(crashed.clone());
    assert_eq!(
        run(Err(failed.clone()), Ok(output.clone()), &[pull()]),
        Stopped::Meshing(failed)
    );
    // The mesh with one of its facets lost is no mesh of the body.
    let mut open = meshed.clone();
    let (_, lost) = open.facets.pop().unwrap();
    let Stopped::Meshing(NoMesh::Unsound(unsound)) = run(Ok(open), Ok(output.clone()), &[pull()])
    else {
        panic!("an open mesh was solved");
    };
    assert!(unsound.faces.contains(&lost.face), "{unsound:?}");

    assert_eq!(
        run(Ok(meshed.clone()), Err(crashed.clone()), &[pull()]),
        Stopped::Solving(crashed)
    );
    // A load on a face the body hasn't is the caller's bug, and no solve.
    let beyond = Load::Force(ForceLoad {
        faces: vec![7],
        newtons: 1.0,
        share: Share::Each,
        along: Along::Normal,
        reversed: false,
    });
    let Stopped::Solving(error) = run(Ok(meshed.clone()), Ok(output.clone()), &[beyond]) else {
        panic!("a face that isn't there was loaded");
    };
    assert_eq!(
        (error.code(), error.feature()),
        (ErrorCode::Internal, Some(ID))
    );

    // The answer to a pull of 100 MPa is none to one of 101. What `ccx` complains of on its
    // error stream is its refusal.
    let more = Load::Pressure {
        faces: vec![2],
        megapascals: 101.0,
        reversed: true,
    };
    let Stopped::Reading(error) = run(Ok(meshed.clone()), Ok(output.clone()), &[more]) else {
        panic!("a wrong answer was taken");
    };
    assert_eq!(
        (error.code(), error.feature()),
        (ErrorCode::InvalidResult, Some(ID))
    );
    assert!(
        error.message().starts_with(
            "y0000001 \"Bracket under load\": the solver's answer to the first solve doesn't balance"
        ),
        "{error}"
    );
    let refused = SolverOutput {
        complained: "*ERROR in e_c3d\n".to_string(),
        ..output.clone()
    };
    let Stopped::Reading(error) = run(Ok(meshed.clone()), Ok(refused), &[pull()]) else {
        panic!("a refused deck was read");
    };
    assert_eq!(error.cause(), Some("*ERROR in e_c3d"));
    let ended = SolverOutput {
        exit: 1,
        ..output.clone()
    };
    let Stopped::Reading(error) = run(Ok(meshed.clone()), Ok(ended), &[pull()]) else {
        panic!("an exit of 1 was taken for an answer");
    };
    assert_eq!(
        error.cause(),
        Some("ccx exited with 1, and said it finished")
    );
    let nothing = SolverOutput {
        files: vec![None],
        ..output
    };
    assert!(matches!(
        run(Ok(meshed), Ok(nothing), &[pull()]),
        Stopped::Reading(_)
    ));
}

/// Each stage that starts a worker hands on what stops it.
#[test]
fn a_stage_hands_on_what_stops_its_worker() {
    let (meshed, output) = bar();
    let (mesher, solver) = (Meshes::new(Ok(meshed)), Solves::new(Ok(output)));
    let handed = Cell::new(0);
    let hand = |stop: Box<dyn Fn() + Send + Sync>| {
        stop();
        handed.set(handed.get() + 1);
    };
    let body = sides(BAR, |at| at);
    let fixtures = rollers(&[1, 3, 5]);
    studied(&body, &sides_of_a_block(), &fixtures, &[pull()], |study| {
        let mesh = study.mesh(&mesher, &hand).unwrap();
        assert_eq!(handed.get(), 1);
        study.pose(&mesh).unwrap().solve(&solver, &hand).unwrap();
        assert_eq!(handed.get(), 2);
    });
}
