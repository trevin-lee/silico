//! The mesh worker (docs/design/simulation.md, 4.1 and 5; ARCHITECTURE.md's Process model): one
//! solid meshed with ten-node tetrahedra by Gmsh. A worker of its own, started for each mesh: a
//! mesher can crash, hang, or take a gigabyte, and no other worker carries Gmsh. It answers only
//! `MeshSolid`; every other operation is another worker's. It judges nothing of a mesh but how
//! many nodes it has: the core checks the rest.

// FFI crate (silico-kernel, its Gmsh bridge): `unsafe` is permitted here, as at the library's
// root (see ARCHITECTURE.md).
#![allow(unsafe_code)]

use std::io::Write;
use std::process::ExitCode;

use silico_kernel::KernelError;
use silico_protocol::{
    Failure, Generation, MAX_MESH_NODES, MeshFacet, MeshPiece, MeshSolid, Op, Operation, Refusal,
    Reply, RequestId, SolidMesh,
};

#[cxx::bridge(namespace = "silico")]
mod ffi {
    /// What a mesh is made to: the request's numbers, and the most nodes it may have.
    struct MeshHow {
        size: f64,
        least: f64,
        per_turn: u32,
        growth: f64,
        most_nodes: u64,
    }

    /// How a mesh ended.
    #[repr(u8)]
    #[derive(Debug)]
    enum MeshEnd {
        Meshed = 0,
        /// Gmsh, or OCCT on its behalf, made none.
        Failed = 1,
        /// Whole, with more nodes than it may have.
        TooMany = 2,
        /// Stopped, sure to have more.
        Stopped = 3,
        /// Refused memory.
        OutOfMemory = 4,
        /// What the worker counts on of Gmsh or OCCT wasn't so.
        Fault = 5,
    }

    unsafe extern "C++" {
        include!("silico-kernel/cpp/mesh.h");

        type MeshOut;
        fn mesh_solid(brep: &[u8], how: &MeshHow) -> Result<UniquePtr<MeshOut>>;
        fn end(self: &MeshOut) -> MeshEnd;
        fn words(self: &MeshOut) -> &CxxString;
        fn at_fault(self: &MeshOut) -> &[u32];
        fn count(self: &MeshOut) -> u64;
        fn nodes(self: &MeshOut) -> &[f64];
        fn elements(self: &MeshOut) -> &[u32];
        fn facets(self: &MeshOut) -> &[u32];
        fn pieces(self: &MeshOut) -> &[u32];
    }
}

fn main() -> ExitCode {
    silico_kernel::worker::run(|_: RequestId, _: Generation, op: Op, _: &mut dyn Write| handle(op))
}

/// An operation for the mesh worker: `MeshSolid` answered; anything else refused as another
/// worker's.
fn handle(op: Op) -> Result<Reply, Failure> {
    match op {
        Op::MeshSolid(asked) => Ok(Reply::SolidMeshed(Box::new(mesh(
            &asked,
            MAX_MESH_NODES.into(),
        )?))),
        other => Err(Failure::new(Refusal::OtherWorkersOp {
            op: other.name().to_owned(),
        })),
    }
}

/// The mesh `asked` for, of `most_nodes` nodes at most. Refused if a size can't be meshed to, the
/// B-rep is refused as the kernel refuses one, or the shape isn't one solid and nothing else.
fn mesh(asked: &MeshSolid, most_nodes: u64) -> Result<SolidMesh, Failure> {
    asked.check().map_err(|invalid| {
        Failure::new(Refusal::InvalidParameter {
            parameter: invalid.parameter.to_owned(),
            message: invalid.message,
        })
    })?;
    let brep = asked.shape.brep().as_bytes();
    let shape = silico_kernel::from_brep(brep).map_err(failure)?;
    silico_kernel::check_one_solid(&shape, Operation::Tessellate).map_err(failure)?;
    drop(shape);
    // Read again by the bridge, from the body the checksum was of.
    let (body, _) = brep.split_last_chunk::<4>().unwrap_or((brep, &[0; 4]));
    let how = ffi::MeshHow {
        size: asked.size,
        least: asked.least,
        per_turn: asked.per_turn,
        growth: asked.growth,
        most_nodes,
    };
    let _span = tracing::debug_span!("gmsh", size = how.size, least = how.least).entered();
    let made = ffi::mesh_solid(body, &how).map_err(|e| failure(KernelError::from(e)))?;
    let Some(made) = made.as_ref() else {
        return Err(internal("the mesher's bridge returned nothing"));
    };
    let words = made.words().to_string_lossy();
    let refusal = match made.end() {
        ffi::MeshEnd::Meshed => return read(made),
        ffi::MeshEnd::TooMany | ffi::MeshEnd::Stopped => Refusal::TooManyNodes {
            nodes: made.count(),
            limit: most_nodes,
            whole: made.end() == ffi::MeshEnd::TooMany,
        },
        ffi::MeshEnd::OutOfMemory => Refusal::OutOfMemory,
        ffi::MeshEnd::Failed => Refusal::MeshFailed {
            faces: made.at_fault().to_vec(),
        },
        _ => return Err(internal(&words)),
    };
    Err(Failure {
        refusal,
        cause: (!words.is_empty()).then(|| words.into_owned()),
    })
}

/// The bridge's mesh, its lists each cut into its elements.
fn read(made: &ffi::MeshOut) -> Result<SolidMesh, Failure> {
    let uneven = || internal("the mesher's bridge returned a list cut short");
    let (nodes, []) = made.nodes().as_chunks::<3>() else {
        return Err(uneven());
    };
    let (elements, []) = made.elements().as_chunks::<10>() else {
        return Err(uneven());
    };
    let (facets, []) = made.facets().as_chunks::<7>() else {
        return Err(uneven());
    };
    let (pieces, []) = made.pieces().as_chunks::<4>() else {
        return Err(uneven());
    };
    Ok(SolidMesh {
        nodes: nodes.to_vec(),
        elements: elements.to_vec(),
        facets: facets
            .iter()
            .map(|&[face, a, b, c, ab, bc, ca]| MeshFacet {
                face,
                nodes: [a, b, c, ab, bc, ca],
            })
            .collect(),
        pieces: pieces
            .iter()
            .map(|&[edge, from, to, middle]| MeshPiece {
                edge,
                nodes: [from, to, middle],
            })
            .collect(),
    })
}

fn failure(e: KernelError) -> Failure {
    Failure {
        refusal: e.refusal().clone(),
        cause: e.cause().map(str::to_owned),
    }
}

fn internal(what: &str) -> Failure {
    Failure::new(Refusal::Internal {
        what: what.to_owned(),
    })
}
