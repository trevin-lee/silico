//! The mesh worker's client (docs/design/simulation.md, sections 4.1, 5, and 10.4): one solid
//! meshed by Gmsh, in a worker started for each mesh and stopped after it (silico-kernel's
//! `silico-mesh-worker`). The core sets the sizes and the time, and words what went wrong.
//! Whether what the mesher answers is a mesh of the body is for [`Meshed::check`] to say.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use silico_protocol::{Generation, MeshSolid, Op, Refusal, Reply, ShapeData, SolidMesh};

use crate::document::Length;
use crate::simulation::{Facet, Meshed, Piece, Sizes, Unsound};
use crate::simulation_worker::{grouped, seconds, study};
use crate::worker::{Advice, Executable, WorkerKind, lock};
use crate::{Error, ErrorCode};

/// The environment variable naming the mesh worker, for when it isn't next to the running
/// executable.
pub const MESH_WORKER_ENV: &str = "SILICO_MESH_WORKER";

/// The most one mesh may take: `mesh_seconds` (section 5.3).
pub const MESH_TIME: Duration = Duration::from_secs(900);

/// Whose body is meshed, as its errors say it.
#[derive(Debug, Clone, Copy)]
pub struct Meshing<'a> {
    /// The study's ID, `y0000001`.
    pub id: &'a str,
    /// Its name, `Bracket under load`.
    pub name: &'a str,
}

/// Why a body has no mesh.
#[derive(Debug, Clone, PartialEq)]
pub enum NoMesh {
    /// The mesher could make none at these sizes. It's said as an unsound one is, with the
    /// body's faces named as the document names them, which the caller knows.
    Unsound(Unsound),
    /// It ran out of time, memory, or nodes, or it crashed, or it never ran.
    Failed(Error),
}

/// What stops a mesh under way.
pub type StopMesh = Box<dyn Fn() + Send + Sync>;

/// What meshes a study's body.
pub trait Mesher: Send + Sync {
    /// A mesh of `solid`, one solid and nothing else, to `sizes`. Once it has started, `started`
    /// is given what stops it: stopped, it answers an error, and the caller knows it asked for
    /// that.
    fn mesh(
        &self,
        solid: &ShapeData,
        sizes: Sizes,
        meshing: Meshing<'_>,
        started: &dyn Fn(StopMesh),
    ) -> Result<Meshed, NoMesh>;
}

/// The mesh worker, found once and started for each mesh.
pub struct MeshWorkers {
    // SEAM: a result's key takes the mesher's identity too (the design, 11.2; SIM.9), which this
    // has.
    found: Mutex<Option<Arc<Executable>>>,
    time: Duration,
}

impl Default for MeshWorkers {
    fn default() -> Self {
        Self::new()
    }
}

impl MeshWorkers {
    /// The worker beside the running executable, or the one [`MESH_WORKER_ENV`] names, looked
    /// for at the first mesh.
    pub fn new() -> Self {
        Self {
            found: Mutex::new(None),
            time: MESH_TIME,
        }
    }

    /// The worker at `exe`, for tests and tools.
    pub fn at(exe: &Path) -> Result<Self, Error> {
        let exe = Executable::of(exe, WorkerKind::Mesh)?;
        Ok(Self {
            found: Mutex::new(Some(exe)),
            ..Self::new()
        })
    }

    /// These, each mesh stopped once it has taken `time`.
    #[must_use]
    pub fn within(self, time: Duration) -> Self {
        Self { time, ..self }
    }

    fn executable(&self) -> Result<Arc<Executable>, Error> {
        let mut found = lock(&self.found);
        if let Some(exe) = found.as_ref() {
            return Ok(Arc::clone(exe));
        }
        let exe = Executable::of(&worker_path()?, WorkerKind::Mesh)?;
        *found = Some(Arc::clone(&exe));
        Ok(exe)
    }

    fn run(
        &self,
        solid: &ShapeData,
        sizes: Sizes,
        started: &dyn Fn(StopMesh),
    ) -> Result<SolidMesh, Error> {
        let request = MeshSolid {
            shape: solid.clone(),
            size: sizes.size.mm(),
            least: sizes.least.mm(),
            per_turn: sizes.per_turn,
            growth: sizes.growth,
        };
        request.check().map_err(|invalid| {
            // The size is the study's, and the rest the core's own from it.
            Error::new(ErrorCode::InvalidInput, invalid.message)
                .with_parameter("mesh.size")
                .with_suggestion("set mesh.size to a length above 0, no more than 1 km")
        })?;
        let mut worker = self.executable()?.spawn()?;
        let killer = worker.killer();
        started(Box::new(move || {
            killer.kill();
        }));
        match worker.call(Generation(0), Op::MeshSolid(Box::new(request)), self.time)? {
            Reply::SolidMeshed(mesh) => Ok(*mesh),
            other => Err(crate::kernel::unexpected_of(
                WorkerKind::Mesh,
                "MeshSolid",
                &other,
            )),
        }
    }
}

impl Mesher for MeshWorkers {
    fn mesh(
        &self,
        solid: &ShapeData,
        sizes: Sizes,
        meshing: Meshing<'_>,
        started: &dyn Fn(StopMesh),
    ) -> Result<Meshed, NoMesh> {
        let _span = tracing::debug_span!("mesh", study = meshing.id).entered();
        match self.run(solid, sizes, started) {
            Ok(mesh) => Ok(meshed(mesh)),
            Err(error) => Err(meshing.no_mesh(error, sizes.size, self.time)),
        }
    }
}

/// The worker's mesh as the core's checks take it. A study has one body (the design, 14), so
/// it's the first.
fn meshed(mesh: SolidMesh) -> Meshed {
    let facet = |facet: silico_protocol::MeshFacet| Facet {
        face: facet.face,
        nodes: facet.nodes,
    };
    let piece = |piece: silico_protocol::MeshPiece| Piece {
        edge: piece.edge,
        nodes: piece.nodes,
    };
    Meshed {
        nodes: mesh.nodes,
        elements: mesh.elements,
        facets: mesh.facets.into_iter().map(|f| (1, facet(f))).collect(),
        pieces: mesh.pieces.into_iter().map(piece).collect(),
    }
}

/// What to do about a mesh that wanted more memory.
const LESS_MEMORY: &str = "set a larger mesh.size: fewer nodes need less memory";

impl Meshing<'_> {
    /// `error`, of a mesh to `size` that had `time`, as this study's.
    fn no_mesh(&self, error: Error, size: Length, time: Duration) -> NoMesh {
        let study = study(self.id, self.name);
        let refusal = error.worker_failure().map(|(_, failure)| failure);
        if let Some(failure) = refusal
            && let Refusal::MeshFailed { faces } = &failure.refusal
        {
            return NoMesh::Unsound(Unsound {
                cause: match &failure.cause {
                    Some(words) => format!("the mesher couldn't mesh it: {words}"),
                    None => "the mesher couldn't mesh it, and didn't say why".to_owned(),
                },
                faces: faces.clone(),
            });
        }
        let refusal = refusal.map(|failure| failure.refusal.clone());
        let error = match (refusal, error.code(), error.advice()) {
            (
                Some(Refusal::TooManyNodes {
                    nodes,
                    limit,
                    whole,
                }),
                ..,
            ) => {
                let error = Error::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "{study}: at {size} mm the mesh {} {} nodes, and a study's may have {}",
                        if whole { "has" } else { "would have more than" },
                        grouped(nodes),
                        grouped(limit)
                    ),
                )
                .with_parameter("mesh.size");
                // One stopped part way says nothing of how many it would have had.
                error.with_suggestion(match whole {
                    true => format!(
                        "set mesh.size to {} mm or more",
                        fitting(size, nodes, limit)
                    ),
                    false => "set a larger mesh.size".to_owned(),
                })
            }
            (Some(Refusal::OutOfMemory), ..) => error
                .with_message(format!("{study}: the mesher ran out of memory"))
                .with_parameter("mesh.size")
                .with_suggestion(LESS_MEMORY),
            // Its own time, not a worker's that never started.
            (_, ErrorCode::WorkerTimeout, Some(Advice::SimplifyOrWait)) => error
                .with_message(format!(
                    "{study}: the mesh wasn't made in {}",
                    seconds(time)
                ))
                .reworded("set another mesh.size: a larger one is meshed sooner"),
            (
                _,
                ErrorCode::WorkerCrashed,
                Some(Advice::TryAgain {
                    once_more: true, ..
                }),
            ) => {
                let killed = Error::new(
                    ErrorCode::ResourceExhausted,
                    format!(
                        "{study}: the mesher was killed, most likely by the system for want of \
                         memory"
                    ),
                )
                .with_parameter("mesh.size")
                .with_suggestion(LESS_MEMORY);
                match error.cause() {
                    Some(cause) => killed.with_cause(cause),
                    None => killed,
                }
            }
            (_, ErrorCode::WorkerCrashed, Some(Advice::ChangeTheValues { .. })) => error
                .with_message(format!("{study}: the mesher crashed"))
                .reworded("set another mesh.size: at this one the mesher would crash again"),
            _ => {
                let message = format!("{study}: {}", error.message());
                error.with_message(message)
            }
        };
        NoMesh::Failed(error.with_feature(self.id))
    }
}

/// The size, to two figures, at which a mesh of `nodes` nodes at `size` would have `limit`, if
/// they went as an edge's do, with the size itself. A plate's go with its square and a block's
/// with its cube, but a real part's with as little as its 0.9th power, since its holes and
/// fillets are followed however large the size is (docs/study/simulation-mesher.md, section 2).
fn fitting(size: Length, nodes: u64, limit: u64) -> Length {
    let larger = size.nm() as f64 * (nodes as f64 / limit as f64);
    let larger = larger.ceil() as u64;
    let unit = 10u64.pow(larger.max(1).ilog10().saturating_sub(1));
    Length::from_nm((larger.div_ceil(unit) * unit) as i64)
}

/// The mesh worker executable: [`MESH_WORKER_ENV`], or `silico-mesh-worker` next to the running
/// executable.
pub fn worker_path() -> Result<PathBuf, Error> {
    crate::worker::worker_path(
        MESH_WORKER_ENV,
        "silico-mesh-worker",
        "mesh worker",
        "cargo build -p silico-kernel --bin silico-mesh-worker",
    )
}

#[cfg(test)]
mod tests {
    use silico_protocol::Failure;

    use super::*;

    const BRACKET: Meshing<'static> = Meshing {
        id: "y0000001",
        name: "Bracket under load",
    };

    fn size(nm: i64) -> Length {
        Length::from_nm(nm)
    }

    /// What a mesh at 5 mm that a worker refused so is worded as.
    fn refused(refusal: Refusal, cause: Option<&str>) -> NoMesh {
        let failure = Failure {
            refusal,
            cause: cause.map(str::to_owned),
        };
        let error = Error::new(ErrorCode::KernelFailed, "MeshSolid failed")
            .with_worker_failure("MeshSolid", failure);
        BRACKET.no_mesh(error, size(5_000_000), MESH_TIME)
    }

    fn failed(no_mesh: NoMesh) -> Error {
        match no_mesh {
            NoMesh::Failed(error) => error,
            NoMesh::Unsound(unsound) => panic!("{unsound:?}"),
        }
    }

    #[test]
    fn a_body_the_mesher_cannot_mesh_keeps_its_faces_and_the_meshers_words() {
        let refusal = Refusal::MeshFailed { faces: vec![2, 9] };
        assert_eq!(
            refused(refusal, Some("Invalid boundary mesh (overlapping facets)")),
            NoMesh::Unsound(Unsound {
                cause: "the mesher couldn't mesh it: Invalid boundary mesh (overlapping facets)"
                    .to_owned(),
                faces: vec![2, 9],
            })
        );
        // As Gmsh leaves a body whose skin is open: nothing made, and nothing said.
        assert_eq!(
            refused(Refusal::MeshFailed { faces: vec![] }, None),
            NoMesh::Unsound(Unsound {
                cause: "the mesher couldn't mesh it, and didn't say why".to_owned(),
                faces: vec![],
            })
        );
    }

    #[test]
    fn too_many_nodes_gives_both_counts_and_a_size_that_fits_where_it_is_known() {
        let too_many = |whole| {
            failed(refused(
                Refusal::TooManyNodes {
                    nodes: 1_204_118,
                    limit: 1_000_000,
                    whole,
                },
                None,
            ))
        };
        let whole = too_many(true);
        assert_eq!(whole.code(), ErrorCode::InvalidInput);
        assert_eq!(whole.parameter(), Some("mesh.size"));
        assert_eq!(
            whole.message(),
            "y0000001 \"Bracket under load\": at 5 mm the mesh has 1,204,118 nodes, and a study's may have 1,000,000"
        );
        // 5 × 1.204118 = 6.02059
        assert_eq!(whole.suggestion(), Some("set mesh.size to 6.1 mm or more"));
        let stopped = too_many(false);
        assert_eq!(
            stopped.message(),
            "y0000001 \"Bracket under load\": at 5 mm the mesh would have more than 1,204,118 nodes, and a study's may have 1,000,000"
        );
        assert_eq!(stopped.suggestion(), Some("set a larger mesh.size"));
    }

    #[test]
    fn a_size_that_fits_is_two_figures_and_never_under() {
        // The size, the nodes at it, and the size for a million, by hand: 5 × 4 = 20;
        // 5 × 4.000001 is just over; 0.02 × 9 = 0.18; 99.5 × 1.000001 is just over 99.5;
        // 0.000001 × 1.5 is 1.5 nm, and lengths are whole ones.
        for (nm, nodes, fits) in [
            (5_000_000, 4_000_000, 20_000_000),
            (5_000_000, 4_000_001, 21_000_000),
            (20_000, 9_000_000, 180_000),
            (99_500_000, 1_000_001, 100_000_000),
            (1, 1_500_000, 2),
        ] {
            assert_eq!(fitting(size(nm), nodes, 1_000_000), size(fits), "{nm}");
        }
    }

    #[test]
    fn a_mesher_short_of_memory_asks_for_a_larger_size_however_it_is_known() {
        let said = refused(Refusal::OutOfMemory, Some("std::bad_alloc"));
        let killed = Error::new(ErrorCode::WorkerCrashed, "the mesh worker crashed")
            .with_cause("killed by signal 9 (SIGKILL)")
            .with_advice(Advice::TryAgain {
                once_more: true,
                why: "it was killed".to_owned(),
            });
        let killed = BRACKET.no_mesh(killed, size(5_000_000), MESH_TIME);
        for (no_mesh, message, cause) in [
            (
                said,
                "y0000001 \"Bracket under load\": the mesher ran out of memory",
                None,
            ),
            (
                killed,
                "y0000001 \"Bracket under load\": the mesher was killed, most likely by the system for want of memory",
                Some("killed by signal 9 (SIGKILL)"),
            ),
        ] {
            let error = failed(no_mesh);
            assert_eq!(error.message(), message);
            assert_eq!(error.cause(), cause);
            assert_eq!(error.parameter(), Some("mesh.size"));
            assert_eq!(error.suggestion(), Some(LESS_MEMORY));
        }
    }

    #[test]
    fn a_mesher_that_stops_says_whose_doing_it_was() {
        let stopped = |code, advice| {
            let error = Error::new(code, "MeshSolid stopped").with_advice(advice);
            failed(BRACKET.no_mesh(error, size(5_000_000), Duration::from_secs(900)))
        };
        let again = || Advice::TryAgain {
            once_more: false,
            why: "it was stopped from outside".to_owned(),
        };
        for (code, advice, message, suggestion) in [
            (
                ErrorCode::WorkerTimeout,
                Advice::SimplifyOrWait,
                "the mesh wasn't made in 900 s",
                "set another mesh.size: a larger one is meshed sooner",
            ),
            (
                ErrorCode::WorkerCrashed,
                Advice::ChangeTheValues {
                    why: "these crashed the mesher".to_owned(),
                },
                "the mesher crashed",
                "set another mesh.size: at this one the mesher would crash again",
            ),
            // Neither its time nor the study's doing: as the worker client words it.
            (
                ErrorCode::WorkerTimeout,
                again(),
                "MeshSolid stopped",
                "try the request again: it was stopped from outside",
            ),
            (
                ErrorCode::WorkerCrashed,
                again(),
                "MeshSolid stopped",
                "try the request again: it was stopped from outside",
            ),
        ] {
            let error = stopped(code, advice);
            assert_eq!(error.code(), code);
            assert_eq!(
                error.message(),
                format!("y0000001 \"Bracket under load\": {message}")
            );
            assert_eq!(error.suggestion(), Some(suggestion));
            assert_eq!(error.parameter(), None);
        }
    }

    #[test]
    fn the_workers_mesh_is_the_first_bodys() {
        let mesh = SolidMesh {
            nodes: vec![[1.0, 2.0, 3.0]],
            elements: vec![[9, 8, 7, 6, 5, 4, 3, 2, 1, 0]],
            facets: vec![silico_protocol::MeshFacet {
                face: 4,
                nodes: [5, 4, 3, 2, 1, 0],
            }],
            pieces: vec![silico_protocol::MeshPiece {
                edge: 12,
                nodes: [2, 0, 1],
            }],
        };
        assert_eq!(
            meshed(mesh),
            Meshed {
                nodes: vec![[1.0, 2.0, 3.0]],
                elements: vec![[9, 8, 7, 6, 5, 4, 3, 2, 1, 0]],
                facets: vec![(
                    1,
                    Facet {
                        face: 4,
                        nodes: [5, 4, 3, 2, 1, 0],
                    }
                )],
                pieces: vec![Piece {
                    edge: 12,
                    nodes: [2, 0, 1],
                }],
            }
        );
    }

    #[test]
    fn the_mesher_is_looked_for_by_its_own_name_and_variable() {
        // SILICO_MESH_WORKER isn't set for tests, so it's looked for beside this build, which may
        // have one.
        match worker_path() {
            Ok(path) => assert!(path.ends_with("silico-mesh-worker"), "{}", path.display()),
            Err(missing) => {
                assert_eq!(missing.code(), ErrorCode::WorkerUnavailable, "{missing}");
                let said = format!("{missing} {:?}", missing.suggestion());
                for word in ["mesh worker", "silico-mesh-worker", MESH_WORKER_ENV] {
                    assert!(said.contains(word), "{word}: {said}");
                }
            }
        }
    }
}
