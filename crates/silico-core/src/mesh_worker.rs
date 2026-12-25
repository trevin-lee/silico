//! What meshes a study's body (docs/design/simulation.md, section 4.1).
// SEAM: the mesh worker's client, which is SIM.4's, has this trait, and replaces this file
// whole; what's said here of a mesher that's stopped as it finishes goes with it.

use silico_protocol::ShapeData;

use crate::Error;
use crate::simulation::{Meshed, Sizes, Unsound};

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
    /// is given what stops it. Stopped, it answers an error, or its mesh if it had just
    /// finished: the caller goes by its own having asked, and not by the answer.
    fn mesh(
        &self,
        solid: &ShapeData,
        sizes: Sizes,
        meshing: Meshing<'_>,
        started: &dyn Fn(StopMesh),
    ) -> Result<Meshed, NoMesh>;
}
