//! A static study run from its body to a judged stress (docs/design/simulation.md, sections 2
//! to 8), beneath the document: what a document says of a study is typed, and the faces it
//! names are found, by the caller. The arithmetic is [`simulation`](crate::simulation)'s, and
//! the mesh and the solve are workers', behind [`Mesher`] and [`Solver`].
//!
//! [`StaticStudy::run`] is the whole of it. Its steps are a run's stages (section 11.1), each a
//! call of its own, so that a session can say which it's at, keep the mesh, and stop a worker.
//! Reading a solve most often asks for another (section 7.4).
// SEAM: that session, its results, and the code `mesh_failed` are SIM.9's; a study's other needs
// (a material, a load that acts) and the names its faces are found by are SIM.8's.

use silico_protocol::{Blob, FaceDescription, ShapeData, format_number};

use crate::document::Length;
use crate::mesh_worker::{Mesher, Meshing, NoMesh, StopMesh};
use crate::simulation::{
    Deck, Elastic, Fault, Fixture, Freedom, Greatest, Holds, Judged, Load, Loaded, Motion,
    MotionKind, Nearly, Pair, Reactions, RollersFace, ShownLoad, Sizes, Skin, SoFar, Solved, Sound,
    Static, Wrench,
};
use crate::simulation_worker::{Solver, SolverOutput, Solving, StopSolve, study};
use crate::{Error, ErrorCode, listed};

/// What a static study is of, in its own order.
#[derive(Debug, Clone, Copy)]
pub struct StaticStudy<'a> {
    pub called: Called<'a>,
    pub body: Body<'a>,
    /// `mesh.size`, or what `automatic` comes to.
    pub size: Length,
    pub material: Elastic,
    pub fixtures: &'a [Fixture],
    pub loads: &'a [Load],
}

/// The body of a study: one solid, and its faces as the kernel describes them.
#[derive(Debug, Clone, Copy)]
pub struct Body<'a> {
    pub solid: &'a ShapeData,
    pub faces: &'a [FaceDescription],
    /// The numbers of each face's edges, a [`Topology`](silico_protocol::Topology)'s
    /// `face_edges`.
    pub face_edges: &'a [Vec<u32>],
}

/// What a study's errors call it and what it's of.
#[derive(Debug, Clone, Copy)]
pub struct Called<'a> {
    /// The study's ID, `y0000001`.
    pub id: &'a str,
    /// Its name, `Bracket under load`.
    pub name: &'a str,
    /// The feature its body starts at, `p0000001`.
    pub body: &'a str,
    /// Each fixture's name, `Roller 1`.
    pub fixtures: &'a [&'a str],
    /// Each of the body's faces' names, from the first.
    pub faces: &'a [&'a str],
}

/// What a run came to (section 8).
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub solved: Solved,
    /// What each load comes to, in the study's order, beside what balances them.
    pub loads: Vec<Wrench>,
    pub reactions: Reactions,
    pub highest_stress: Greatest,
    pub greatest_movement: Greatest,
}

/// Why a run came to nothing, by the stage it stopped at.
#[derive(Debug, Clone, PartialEq)]
pub enum Stopped {
    /// Before any: what the study still needs (section 10.3).
    Unready(Error),
    Meshing(NoMesh),
    Solving(Error),
    Reading(Error),
}

impl<'a> StaticStudy<'a> {
    /// Every stage in turn, and the mesh with what it came to.
    pub fn run(
        &self,
        mesher: &dyn Mesher,
        solver: &dyn Solver,
    ) -> Result<(Sound, Outcome), Stopped> {
        self.ready().map_err(Stopped::Unready)?;
        let mesh = self.mesh(mesher, &|_| {}).map_err(Stopped::Meshing)?;
        let mut posed = self.pose(&mesh).map_err(Stopped::Solving)?;
        let outcome = loop {
            let answered = posed.solve(solver, &|_| {}).map_err(Stopped::Solving)?;
            match answered.read().map_err(Stopped::Reading)? {
                Read::Outcome(outcome) => break *outcome,
                Read::Again(again) => posed = *again,
            }
        };
        Ok((mesh, outcome))
    }

    /// Whether the study's fixtures hold every motion of its body, which no solve can stand in
    /// for (section 2.4). A mesh alone needs none.
    pub fn ready(&self) -> Result<(), Error> {
        let freedom =
            Freedom::new(self.body.faces, self.fixtures).map_err(|error| self.its(error))?;
        match self.called.unheld(&freedom) {
            None => Ok(()),
            Some(error) => Err(self.its(error)),
        }
    }

    /// Meshes the body, and checks what the mesher answers against the body's own faces and
    /// edges. Once the mesher has started, `started` is given what stops it.
    pub fn mesh(&self, mesher: &dyn Mesher, started: &dyn Fn(StopMesh)) -> Result<Sound, NoMesh> {
        let Called { id, name, .. } = self.called;
        let _span = tracing::info_span!("mesh_study", study = id).entered();
        let meshing = Meshing { id, name };
        mesher
            .mesh(self.body.solid, Sizes::new(self.size), meshing, started)?
            .check(self.body.face_edges)
            .map_err(NoMesh::Unsound)
    }

    /// The study put on `mesh`, which [`mesh`](Self::mesh) gave: what's held and loaded at each
    /// node, and the deck that says so. Refused where the study isn't [`ready`](Self::ready):
    /// a body adrift under loads that cancel balances, wherever it's got to.
    pub fn pose<'m>(&self, mesh: &'m Sound) -> Result<Posed<'a, 'm>, Error> {
        let _span = tracing::info_span!("pose_study", study = self.called.id).entered();
        self.ready()?;
        self.posed(mesh).map_err(|error| self.its(error))
    }

    fn posed<'m>(&self, mesh: &'m Sound) -> Result<Posed<'a, 'm>, Error> {
        let skin = Skin::new(mesh);
        let holds = Holds::new(&skin, self.body.faces, self.fixtures)?;
        let loaded = Loaded::new(&skin, self.body.faces, self.loads)?;
        let on = OnMesh {
            called: self.called,
            mesh,
            material: self.material,
            holds,
            loaded,
        };
        let deck = on.deck(&on.loaded.shown, &on.loaded.forces)?;
        Ok(Posed {
            on,
            deck,
            so_far: None,
        })
    }

    /// `error` as the study's own.
    fn its(&self, error: Error) -> Error {
        error.with_feature(self.called.id)
    }
}

/// A study on its mesh.
#[derive(Debug, Clone)]
struct OnMesh<'a, 'm> {
    called: Called<'a>,
    mesh: &'m Sound,
    material: Elastic,
    holds: Holds,
    loaded: Loaded,
}

impl OnMesh<'_, '_> {
    /// The study's deck with `forces` on its nodes, which are what `shown` puts there.
    fn deck(&self, shown: &[ShownLoad], forces: &[[Pair; 3]]) -> Result<Option<Deck>, Error> {
        Deck::write(&Static {
            mesh: self.mesh,
            material: self.material,
            fixtures: &self.holds.shown,
            loads: shown,
            held: &self.holds.held,
            forces,
        })
    }

    /// `error`, that the solver can't move the part as one piece, with where that's thinnest.
    fn thin(&self, error: Error) -> Error {
        let thinnest = self.mesh.thinnest();
        let faces = thinnest.wall.iter().flatten();
        let names =
            faces.filter_map(|face| self.called.faces.get((*face as usize).checked_sub(1)?));
        error
            .with_suggestion(thinnest.advice())
            .with_elements(names.copied())
    }

    /// What the study came to, `solved`.
    fn outcome(self, solved: Solved) -> Result<Outcome, Error> {
        let Self {
            called,
            mesh,
            holds,
            loaded,
            ..
        } = self;
        let reactions = Reactions::new(mesh.mesh(), &holds, &loaded, &solved.internal)
            .map_err(|error| error.with_feature(called.id))?;
        Ok(Outcome {
            loads: loaded.loads,
            reactions,
            highest_stress: Greatest::stress(mesh, &solved),
            greatest_movement: Greatest::movement(mesh, &solved),
            solved,
        })
    }
}

/// A study to be solved, or solved again.
#[derive(Debug, Clone)]
pub struct Posed<'a, 'm> {
    on: OnMesh<'a, 'm>,
    /// None where every node is held every way: then nothing moves, and nothing's solved.
    deck: Option<Deck>,
    /// What its solves have come to, where the deck is of another.
    so_far: Option<SoFar>,
}

impl<'a, 'm> Posed<'a, 'm> {
    /// Solves the deck, if there is one. Once the solver has started, `started` is given what
    /// stops it.
    pub fn solve(
        self,
        solver: &dyn Solver,
        started: &dyn Fn(StopSolve),
    ) -> Result<Answered<'a, 'm>, Error> {
        let Self { on, deck, so_far } = self;
        let Called { id, name, .. } = on.called;
        let _span = tracing::info_span!("solve_study", study = id).entered();
        let solving = Solving {
            id,
            name,
            nodes: on.mesh.mesh().nodes().len() as u64,
            elements: on.mesh.mesh().elements().len() as u64,
        };
        let answer = deck.map(|mut deck| {
            let text = Blob::inline(deck.take_text().into_bytes());
            let output = solver.solve_deck(text, solving, started)?;
            Ok((deck, output))
        });
        Ok(Answered {
            on,
            answer: answer.transpose()?,
            so_far,
        })
    }
}

/// A study with its solver's answer, not yet read.
#[derive(Debug, Clone)]
pub struct Answered<'a, 'm> {
    on: OnMesh<'a, 'm>,
    answer: Option<(Deck, SolverOutput)>,
    so_far: Option<SoFar>,
}

/// What reading an answer comes to.
#[derive(Debug, Clone)]
pub enum Read<'a, 'm> {
    Outcome(Box<Outcome>),
    /// What's to be solved before there's an outcome: what the answer misses, or one that's
    /// known.
    Again(Box<Posed<'a, 'm>>),
}

impl<'a, 'm> Answered<'a, 'm> {
    /// Reads the answer, judges it, and gives what it comes to, or what's to be solved first.
    pub fn read(self) -> Result<Read<'a, 'm>, Error> {
        let Called { id, name, .. } = self.on.called;
        let _span = tracing::info_span!("read_study", study = id).entered();
        let judged = match self.answer {
            None => Solved::still(self.on.mesh.mesh()).map(Judged::Given),
            Some((deck, output)) => judge(deck, &output, self.so_far),
        };
        let judged = judged.map_err(|fault| {
            let error = fault.error(id, &study(id, name));
            let error = match fault {
                Fault::Strayed { .. } => self.on.thin(error),
                _ => error,
            };
            tracing::info!(%error, "a study came to nothing");
            error
        })?;
        match judged {
            Judged::Given(solved) => {
                let outcome = self.on.outcome(solved)?;
                tracing::info!(
                    solves = outcome.solved.solves,
                    last_correction = outcome.solved.last_correction,
                    "a study was answered"
                );
                Ok(Read::Outcome(Box::new(outcome)))
            }
            Judged::Again(so_far) => {
                let deck = self.on.deck(&[], so_far.loads());
                Ok(Read::Again(Box::new(Posed {
                    deck: deck.map_err(|error| error.with_feature(id))?,
                    on: self.on,
                    so_far: Some(*so_far),
                })))
            }
        }
    }
}

/// Judges `output`, the solver's answer to `deck`: the study's own, or, with something of it
/// solved `so_far`, the next.
fn judge(deck: Deck, output: &SolverOutput, so_far: Option<SoFar>) -> Result<Judged, Fault> {
    let movements = output.movements(&deck)?;
    match so_far {
        None => Judged::first(deck, movements),
        Some(so_far) => so_far.and(&deck, &movements),
    }
}

impl Called<'_> {
    /// The error it is that `freedom` leaves the body a way to move, if it does (sections 2.4
    /// and 10.3).
    fn unheld(&self, freedom: &Freedom) -> Option<Error> {
        if freedom.motions.is_empty() {
            return None;
        }
        let ways = |kind, word: &str| {
            let ways = freedom.motions.iter().filter(|way| way.kind == kind);
            listed(
                &ways
                    .map(|way| format!("{word} {}", line(way)))
                    .collect::<Vec<_>>(),
            )
        };
        let mut moves = format!("slides {}", ways(MotionKind::Slide, "along"));
        // Never without a slide: rollers that stop every slide stop every turn too.
        let turns = ways(MotionKind::Turn, "about");
        if !turns.is_empty() {
            moves = format!("{moves}, and turns {turns}");
        }
        let error = Error::new(
            ErrorCode::InvalidInput,
            format!("{}: {} {moves}", study(self.id, self.name), self.body),
        )
        .with_parameter("fixtures")
        .with_suggestion(
            "fix a face, or hold it by rollers on three faces whose normals aren't in one plane",
        );
        Some(match &freedom.nearly {
            None => error,
            Some(nearly) => error.with_cause(self.nearly(nearly)),
        })
    }

    /// Why a roller that seems to hold the body one way more doesn't.
    fn nearly(&self, Nearly { face, to, degrees }: &Nearly) -> String {
        let near = self.face(face);
        let to: Vec<_> = to.iter().map(|face| self.face(face)).collect();
        let body = self.body;
        match &to[..] {
            [one] => format!(
                "{one} and {near} are {degrees:.6}° from parallel, too close to hold {body} between them"
            ),
            _ => format!(
                "{near} is {degrees:.6}° from parallel to the line that {} leave free, too close to hold {body} along it",
                listed(&to)
            ),
        }
    }

    /// `Roller 1's p0000001.pad.Face(…)`.
    fn face(&self, of: &RollersFace) -> String {
        let fixture = match self.fixtures.get(of.fixture) {
            Some(name) => (*name).to_string(),
            None => format!("fixture {}", of.fixture + 1),
        };
        let face = (of.face as usize).checked_sub(1);
        match face.and_then(|face| self.faces.get(face)) {
            Some(name) => format!("{fixture}'s {name}"),
            None => format!("{fixture}'s face {}", of.face),
        }
    }
}

/// The line a body moves along or turns about: `Y`, or `(0.8, -0.6, 0)`.
fn line(way: &Motion) -> String {
    match way.axis() {
        Some(axis) => axis.as_str().to_uppercase(),
        // A millionth is as near as an axis is told from a direction beside it.
        None => {
            let parts = way
                .direction
                .map(|part| format_number((part * 1e6).round() / 1e6 + 0.0));
            format!("({})", parts.join(", "))
        }
    }
}
