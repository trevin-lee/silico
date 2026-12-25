//! The whole road of a static study beneath the document (`silico_core::static_study`) held to
//! the answers by hand of docs/design/simulation.md, 16.1, as tests/simulation/cases.json has
//! them: each body built and described by the kernel's worker, and solved by the simulation
//! worker and CalculiX's solver itself, `ccx`. The mesh between them is a structured one
//! (cases/drawn.rs), until the mesh worker's client takes its place.
//!
//! Each fails where there's no `ccx` or no kernel worker, so a nextest run leaves them all out
//! (`default-filter`, .config/nextest.toml), and the CalculiX lane runs them, on Linux and
//! macOS (.github/workflows/calculix.yml):
//!   pixi run ccx && pixi run cargo build -p silico-kernel --bin silico-kernel-worker &&
//!   pixi run cargo test -p silico-simulation --test cases
//! It prints how far each value is from its own by hand, and what each solve cost.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/bench.rs"]
mod bench;
#[path = "cases/body.rs"]
mod body;
#[path = "cases/drawn.rs"]
mod drawn;
#[path = "cases/extremes.rs"]
mod extremes;
#[path = "cases/file.rs"]
mod file;
#[path = "cases/found.rs"]
mod found;
#[path = "cases/judged.rs"]
mod judged;
#[path = "../../silico-kernel/tests/common/wait.rs"]
mod wait;

use std::collections::BTreeMap;
use std::io::Write as _;

use silico_core::document::{Length, Proportion};
use silico_core::kernel::KernelWorker;
use silico_core::mesh_worker::Mesher;
use silico_core::simulation::{
    Along, Answer, Balance, Deck, Elastic, Fault, Fixture, ForceLoad, Held, Load, Loaded, Mesh,
    Share, Skin, Solved, Static, solved,
};
use silico_core::simulation_worker::{
    SimulationWorkers, SolveLimits, Solver, SolverOutput, Solving, StopSolve,
};
use silico_core::static_study::{Body, Called, StaticStudy, Stopped};
use silico_core::{Error, ErrorCode};
use silico_protocol::{Blob, FaceDescription, FaceOrientation, MemoryWatch, Surface};

use bench::{AMPLE, Bench, ccx};
use body::Built;
use drawn::{Drawer, between_ellipses};
use file::{Case, Expected, Kind, Shape, Where};
use found::{Found, Read, at_point};

/// The case of a mesh too large for the hosted Mac: 7 GB, of which a solve may have half
/// (section 7.6).
const LARGE: &str = "thin_plate_200000_nodes";

/// What meshes a case's body.
fn mesher<'a>(name: &'a str, shape: &'a Shape, built: &'a Built) -> impl Mesher + 'a {
    Drawer { name, shape, built }
}

/// Prints a line, whole, even among those of the tests that run beside this one.
fn say(line: &str) {
    let _ = std::io::stderr().write_all(format!("{line}\n").as_bytes());
}

/// What the cases run on: a kernel worker, the simulation worker, and `ccx`.
struct Road {
    kernel: KernelWorker,
    bench: Bench,
    shapes: BTreeMap<String, Shape>,
}

/// The workers, each solve's cost said as it ends.
struct Said(SimulationWorkers);

impl Solver for Said {
    fn solve_deck(
        &self,
        deck: Blob,
        solving: Solving<'_>,
        started: &dyn Fn(StopSolve),
    ) -> Result<SolverOutput, Error> {
        let output = self.0.solve_deck(deck, solving, started)?;
        let held = match output.memory {
            MemoryWatch::Watched {
                most: Some(most), ..
            } => format!("{} MB", most >> 20),
            _ => "memory not seen".to_string(),
        };
        say(&format!(
            "{}: {} nodes, {} elements, {} ms, {held}",
            solving.name, solving.nodes, solving.elements, output.millis
        ));
        Ok(output)
    }
}

impl Road {
    fn new(shapes: BTreeMap<String, Shape>) -> Self {
        Self {
            kernel: KernelWorker::start().unwrap(),
            bench: Bench::new(),
            shapes,
        }
    }

    fn solver(&self) -> Said {
        Said(self.bench.workers_running(&ccx()).within(SolveLimits {
            // What a study's own solve may have.
            memory_share: 0.5,
            ..AMPLE
        }))
    }

    fn built(&mut self, name: &str) -> Built {
        Built::new(&mut self.kernel, name, &self.shapes[name])
    }
}

/// Every case that `which` picks, run and judged: all that's wrong with them, or nothing.
fn hold(which: impl Fn(&Case) -> bool) {
    let file = file::read();
    let mut road = Road::new(file.shapes);
    let picked: Vec<_> = file.cases.iter().filter(|case| which(case)).collect();
    assert!(!picked.is_empty());
    let wrong: Vec<_> = picked
        .iter()
        .flat_map(|case| held_to(case, &mut road))
        .collect();
    road.bench.assert_nothing_left();
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// What's wrong with `case`.
fn held_to(case: &Case, road: &mut Road) -> Vec<String> {
    let Some(name) = &case.shape else {
        let reads = le10(case, &road.solver());
        return judge(case, &[reads]);
    };
    let built = road.built(name);
    let shape = &road.shapes[name];
    let solver = road.solver();
    let size = Length::rounded(case.size.unwrap_or(shape.automatic_size)).unwrap();
    let on = On {
        case,
        name,
        shape,
        built: &built,
        solver: &solver,
    };

    if let Some(in_turn) = &case.in_turn {
        let mut wrong = Vec::new();
        let mut worst: f64 = 0.0;
        for row in &in_turn.rows {
            let found = on.run(std::slice::from_ref(&row.load), size).unwrap();
            let [push] = &found.outcome.reactions.fixtures[..] else {
                panic!("{} has one fixture", case.name);
            };
            let in_metres = |moment: [f64; 3]| moment.map(|part| part / 1000.0);
            for (what, came_to, by_hand, of) in [
                ("force", push.force, row.force, row.of[0]),
                (
                    "moment",
                    in_metres(push.moment([0.0; 3])),
                    row.moment,
                    row.of[1],
                ),
                (
                    "moment about",
                    in_metres(push.moment(in_turn.about)),
                    row.moment_about,
                    row.of[1],
                ),
            ] {
                for (came_to, by_hand) in came_to.into_iter().zip(by_hand) {
                    let missed = (came_to - by_hand).abs() / of;
                    worst = worst.max(missed);
                    if !judged::within(missed, in_turn.bound) {
                        wrong.push(format!(
                            "{}, {}: the {what} is {came_to}, and by hand {by_hand}, {} ({}): {missed:.2e} of {of}",
                            case.name, row.name, in_turn.formula, in_turn.source
                        ));
                    }
                }
            }
        }
        say(&format!(
            "  {} loads, the worst off by {worst:.2e}, of {:.1e} allowed",
            in_turn.rows.len(),
            in_turn.bound
        ));
        return wrong;
    }

    let loads = case.loads.as_deref().unwrap();
    if let Some(refused) = &case.refused {
        return match on.run(loads, size) {
            Err(Stopped::Reading(error)) => {
                say(&format!("  {error}: {}", error.cause().unwrap()));
                let right =
                    error.code() == ErrorCode::InvalidResult && error.message().contains(refused);
                if right {
                    Vec::new()
                } else {
                    vec![format!("{}: refused otherwise: {error}", case.name)]
                }
            }
            other => vec![format!("{}: not refused: {:?}", case.name, other.err())],
        };
    }
    let mut sizes = vec![size];
    if case
        .expected
        .iter()
        .any(|row| kind(case, row) == Kind::Smooth)
    {
        sizes.push(Length::rounded(size.mm() / 2.0).unwrap());
    }
    let meshes = sizes.into_iter().map(|size| {
        let found = on
            .run(loads, size)
            .unwrap_or_else(|stopped| panic!("{}: {stopped:?}", case.name));
        case.expected.iter().map(|row| found.read(row)).collect()
    });
    judge(case, &meshes.collect::<Vec<_>>())
}

fn kind(case: &Case, row: &Expected) -> Kind {
    row.kind.unwrap_or(case.kind)
}

/// What's wrong with `case`, given what each mesh of it found for each of its rows.
fn judge(case: &Case, meshes: &[Vec<Vec<Read>>]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (at, row) in case.expected.iter().enumerate() {
        assert_eq!(row.unit, row.what.unit(), "{}: {:?}", case.name, row.what);
        let found: Vec<_> = meshes.iter().map(|rows| rows[at].clone()).collect();
        let (line, off) = judged::judged(case, row, &found);
        say(&line);
        wrong.extend(off);
    }
    wrong
}

/// A case, on its body.
struct On<'a> {
    case: &'a Case,
    name: &'a str,
    shape: &'a Shape,
    built: &'a Built,
    solver: &'a dyn Solver,
}

impl<'a> On<'a> {
    /// The whole road, under `loads`, on a mesh of `size`.
    fn run(&self, loads: &[file::Load], size: Length) -> Result<Found<'a>, Stopped> {
        let Self {
            case,
            name,
            shape,
            built,
            solver,
        } = *self;
        let loads: Vec<_> = loads.iter().map(|load| self.load(load)).collect();
        let fixtures = case.fixtures.iter().flatten();
        let fixtures: Vec<_> = fixtures
            .map(|fixture| match fixture {
                file::Fixture::Fixed { faces } => Fixture::Fixed(built.numbers(faces)),
                file::Fixture::Roller { faces } => Fixture::Roller(built.numbers(faces)),
            })
            .collect();
        let called: Vec<_> = (1..=fixtures.len())
            .map(|n| format!("Fixture {n}"))
            .collect();
        let study = StaticStudy {
            called: Called {
                id: "y0000001",
                name: &case.name,
                body: "p0000001",
                fixtures: &called.iter().map(String::as_str).collect::<Vec<_>>(),
                faces: &built.names.iter().map(String::as_str).collect::<Vec<_>>(),
            },
            body: Body {
                solid: &built.solid,
                faces: &built.faces,
                face_edges: &built.face_edges,
            },
            size,
            material: elastic(case),
            fixtures: &fixtures,
            loads: &loads,
        };
        let (mesh, outcome) = study.run(&mesher(name, shape, built), solver)?;
        assert_eq!(mesh.straightened().elements, 0, "{}", case.name);
        said(&case.name, &outcome.solved.balance);
        let mut shares = BTreeMap::new();
        if let [Load::Force(force)] = &loads[..] {
            for (face, share) in force.shares(&built.faces).unwrap() {
                shares.insert(built.names[face as usize - 1].clone(), share);
            }
        }
        Ok(Found {
            case,
            built,
            shares,
            mesh,
            outcome,
        })
    }

    /// A load as the core has it. The mass is by hand, as the density by the volume.
    fn load(&self, load: &file::Load) -> Load {
        let built = self.built;
        let direction = |along: &file::Along| match along {
            file::Along::Normal => panic!("a normal is no one direction"),
            file::Along::X => [1.0, 0.0, 0.0],
            file::Along::Y => [0.0, 1.0, 0.0],
            file::Along::Z => [0.0, 0.0, 1.0],
            file::Along::Plane(name) => self.shape.planes[name],
            file::Along::Face(name) => match built.faces[built.number(name) as usize - 1].surface {
                Surface::Plane { normal, .. } => normal,
                _ => panic!("{name} isn't flat"),
            },
        };
        match load {
            file::Load::Force {
                force,
                share,
                faces,
                along,
                reversed,
            } => Load::Force(ForceLoad {
                faces: built.numbers(faces),
                newtons: *force,
                share: match share {
                    file::Share::Each => Share::Each,
                    file::Share::Total => Share::Total,
                },
                along: match along {
                    file::Along::Normal => Along::Normal,
                    along => Along::Direction(direction(along)),
                },
                reversed: *reversed,
            }),
            file::Load::Pressure {
                pressure,
                faces,
                reversed,
            } => Load::Pressure {
                faces: built.numbers(faces),
                megapascals: *pressure,
                reversed: *reversed,
            },
            file::Load::Gravity {
                acceleration,
                along,
                reversed,
            } => Load::Gravity {
                // The volume is in mm³.
                kilograms: self.case.material.density.unwrap() * self.shape.volume * 1e-9,
                acceleration: *acceleration,
                direction: direction(along),
                reversed: *reversed,
            },
        }
    }
}

fn elastic(case: &Case) -> Elastic {
    let whole = |value: f64| value.round() as i64;
    Elastic {
        pascals: whole(case.material.elastic_modulus * 1e6),
        poisson: Proportion::from_billionths(whole(case.material.poisson_ratio * 1e9)),
    }
}

/// What rounding did to a solve (section 7.4).
fn said(name: &str, balance: &Balance) {
    say(&format!(
        "  {name}: the worst force off by {:.2} roundings and the worst hold by {:.2}; rounding is worth {:.1e} of the load",
        balance.missed,
        balance.slipped,
        balance.rounding / balance.loaded
    ));
}

/// NAFEMS LE10, whose holds no study can ask for: the deck, the solve, and the stress alone.
fn le10(case: &Case, solver: &dyn Solver) -> Vec<Vec<Read>> {
    // Its top, and all the rest of its skin.
    let face_edges = [vec![1], vec![1]];
    let face = |side: &[[f64; 3]; 6]| {
        if side.iter().all(|at| at[2] == 300.0) {
            1
        } else {
            2
        }
    };
    let mesh = between_ellipses(12).meshed(&face_edges, face);
    let mesh = mesh.check(&face_edges).unwrap();

    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let nodes = (0..).zip(mesh.mesh().nodes());
    let held = nodes.filter_map(|(node, &[x, y, z])| {
        let (out, round) = (x / 3250.0, y / 2750.0);
        let outer = (out * out + round * round - 1.0).abs() < 1e-9;
        let stops = [x == 0.0 || outer, y == 0.0 || outer, outer && z == 0.0];
        let along: Vec<_> = axes
            .into_iter()
            .zip(stops)
            .filter(|(_, stops)| *stops)
            .map(|(axis, _)| axis)
            .collect();
        let held = match along[..] {
            [] => return None,
            [one] => Held::One(one),
            [one, other] => Held::Two([one, other]),
            _ => Held::All,
        };
        Some((node, held))
    });
    let down = Load::Pressure {
        faces: vec![1],
        megapascals: 1.0,
        reversed: false,
    };
    let described = FaceDescription {
        surface: Surface::Other,
        area: 0.0,
        centroid: [0.0; 3],
        orientation: FaceOrientation::Forward,
    };
    let loaded = Loaded::new(&Skin::new(&mesh), &[described.clone(), described], &[down]).unwrap();
    let deck = Deck::write(&Static {
        mesh: &mesh,
        material: elastic(case),
        fixtures: &[],
        loads: &loaded.shown,
        held: &held.collect(),
        forces: &loaded.forces,
    });
    let solve = answered(&deck.unwrap(), mesh.mesh(), &case.name, solver).unwrap();
    said(&case.name, &solve.balance);
    let read = |row: &Expected| match row.at {
        Where::At(point) => vec![at_point(&mesh, &solve, row, point)],
        _ => panic!("{} is read at a point", case.name),
    };
    case.expected.iter().map(read).collect()
}

/// `deck` solved, and its answer read and judged by the core.
fn answered(deck: &Deck, mesh: &Mesh, name: &str, solver: &dyn Solver) -> Result<Solved, Fault> {
    let solving = Solving {
        id: "y0000001",
        name,
        nodes: mesh.nodes().len() as u64,
        elements: mesh.elements().len() as u64,
    };
    let text = Blob::inline(deck.text().as_bytes().to_vec());
    let output = solver.solve_deck(text, solving, &|_| {}).unwrap();
    let said = format!("{}{}", output.said, output.complained);
    let answer = Answer {
        exit: output.exit,
        said: &said,
        results: output.files[0].as_ref().map(Blob::as_bytes),
    };
    solved(deck, &answer)
}

/// Whether a case takes two meshes.
fn is_smooth(case: &Case) -> bool {
    case.expected
        .iter()
        .any(|row| kind(case, row) == Kind::Smooth)
}

#[test]
fn each_exact_answer_is_met_on_one_mesh() {
    hold(|case| {
        case.kind == Kind::Exact && !is_smooth(case) && case.in_turn.is_none() && case.name != LARGE
    });
}

#[test]
fn a_block_under_each_load_in_turn_is_held_as_statics_say() {
    hold(|case| case.in_turn.is_some());
}

/// Half the size, and at most half the error.
#[test]
fn each_smooth_answer_is_neared_as_the_mesh_is_refined() {
    hold(is_smooth);
}

#[test]
fn a_theorys_and_a_published_answer_are_met_within_their_own_error() {
    hold(|case| !is_smooth(case) && case.kind != Kind::Exact);
}

#[test]
#[cfg(target_os = "linux")]
fn a_mesh_of_200_000_nodes_is_solved_and_balances() {
    hold(|case| case.name == LARGE);
}
