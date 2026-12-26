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
use silico_kernel::gmsh_said::{Said, Whose};
use silico_kernel::growth::{Growth, Small};
use silico_protocol::{
    Failure, Generation, MAX_MESH_NODES, MeshFacet, MeshPiece, MeshSolid, Op, Operation, Refusal,
    Reply, RequestId, SolidMesh,
};

#[cxx::bridge(namespace = "silico")]
mod ffi {
    /// What a mesh is made to: the request's numbers, and the most nodes it may have.
    #[derive(Clone, Copy)]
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
        /// OCCT couldn't cut a face that has to be, before Gmsh was asked for any.
        Uncut = 6,
    }

    extern "Rust" {
        type Beside;
        /// Told of the edges' pieces: the two ends of each, and its edge, by Gmsh's number.
        fn edges_made(self: &mut Beside, ends: &[f64], edges: &[u32]);
        /// Told of the skin's triangles: the three corners of each.
        fn skin_made(self: &mut Beside, corners: &[f64]);
        /// The size an element there may have, `most` at the most.
        fn size_at(self: &Beside, x: f64, y: f64, z: f64, most: f64) -> f64;
        /// The same along this edge, for its own pieces to be made to.
        fn size_along(self: &Beside, edge: u32, x: f64, y: f64, z: f64, most: f64) -> f64;
    }

    unsafe extern "C++" {
        include!("silico-kernel/cpp/mesh.h");

        type MeshOut;
        fn mesh_solid(
            brep: &[u8],
            how: &MeshHow,
            beside: &mut Beside,
        ) -> Result<UniquePtr<MeshOut>>;
        fn end(self: &MeshOut) -> MeshEnd;
        fn words(self: &MeshOut) -> &CxxString;
        fn log(self: &MeshOut) -> &CxxVector<CxxString>;
        fn in_faces(self: &MeshOut) -> bool;
        fn uncut(self: &MeshOut) -> &[u32];
        fn crossed(self: &MeshOut) -> &[u32];
        fn bare(self: &MeshOut) -> &[u32];
        fn faces(self: &MeshOut) -> &[u32];
        fn edges(self: &MeshOut) -> &[u32];
        fn joined(self: &MeshOut) -> &[u32];
        fn count(self: &MeshOut) -> u64;
        fn nodes(self: &MeshOut) -> &[f64];
        fn elements(self: &MeshOut) -> &[u32];
        fn facets(self: &MeshOut) -> &[u32];
        fn pieces(self: &MeshOut) -> &[u32];
    }
}

/// How large an element may be beside what's meshed so far: nothing, then the edges, then the
/// skin.
struct Beside {
    how: ffi::MeshHow,
    made: Growth,
}

impl Beside {
    fn edges_made(&mut self, ends: &[f64], edges: &[u32]) {
        let (ends, _) = ends.as_chunks::<3>().0.as_chunks::<2>();
        let least = self.how.least;
        let pieces = ends.iter().zip(edges);
        self.grow_from(pieces.map(|(&ends, &edge)| Small::piece(edge, ends, least)));
    }

    fn skin_made(&mut self, corners: &[f64]) {
        let (corners, _) = corners.as_chunks::<3>().0.as_chunks::<3>();
        let least = self.how.least;
        self.grow_from(corners.iter().map(|&each| Small::triangle(each, least)));
    }

    fn grow_from(&mut self, made: impl Iterator<Item = Small>) {
        self.made = Growth::new(made, self.how.size, self.how.growth);
    }

    fn size_at(&self, x: f64, y: f64, z: f64, most: f64) -> f64 {
        self.made.at([x, y, z], most)
    }

    fn size_along(&self, edge: u32, x: f64, y: f64, z: f64, most: f64) -> f64 {
        self.made.along(edge, [x, y, z], most)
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
    let mut beside = Beside {
        how,
        made: Growth::default(),
    };
    let made = ffi::mesh_solid(body, &how, &mut beside);
    let made = made.map_err(|e| failure(KernelError::from(e)))?;
    let Some(made) = made.as_ref() else {
        return Err(internal("the mesher's bridge returned nothing"));
    };
    let mut words = made.words().to_string_lossy().into_owned();
    let refusal = match made.end() {
        ffi::MeshEnd::Meshed => return read(made),
        ffi::MeshEnd::TooMany | ffi::MeshEnd::Stopped => Refusal::TooManyNodes {
            nodes: made.count(),
            limit: most_nodes,
            whole: made.end() == ffi::MeshEnd::TooMany,
        },
        ffi::MeshEnd::OutOfMemory => Refusal::OutOfMemory,
        ffi::MeshEnd::Uncut => Refusal::FacesNotCut {
            faces: made.uncut().to_vec(),
        },
        ffi::MeshEnd::Failed => {
            let said = Said {
                thrown: std::mem::take(&mut words),
                log: made
                    .log()
                    .iter()
                    .map(|line| line.to_string_lossy().into_owned())
                    .collect(),
                crossed: made.crossed().to_vec(),
                bare: made.bare().to_vec(),
                in_faces: made.in_faces(),
            };
            let fault = whose(made)?.fault(&said);
            words = fault.words;
            Refusal::MeshFailed { faces: fault.faces }
        }
        _ => return Err(internal(&words)),
    };
    Err(Failure {
        refusal,
        cause: (!words.is_empty()).then_some(words),
    })
}

/// Whose each of Gmsh's surfaces and curves is.
fn whose(made: &ffi::MeshOut) -> Result<Whose, Failure> {
    let (faces, []) = made.faces().as_chunks::<2>() else {
        return Err(uneven());
    };
    let (edges, []) = made.edges().as_chunks::<2>() else {
        return Err(uneven());
    };
    let (joined, []) = made.joined().as_chunks::<2>() else {
        return Err(uneven());
    };
    Ok(Whose::new(faces, edges, joined))
}

/// The bridge's mesh, its lists each cut into its elements.
fn read(made: &ffi::MeshOut) -> Result<SolidMesh, Failure> {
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

fn uneven() -> Failure {
    internal("the mesher's bridge returned a list cut short")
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use silico_kernel::{make_box, to_brep};
    use silico_protocol::{Blob, ShapeData};

    use super::*;

    /// A block of these sides meshed to `size`, with `most_nodes` at most.
    fn block(sides: [f64; 3], size: f64, most_nodes: u64) -> Result<SolidMesh, Refusal> {
        let [x, y, z] = sides;
        let brep = to_brep(&make_box(x, y, z).unwrap()).unwrap();
        let asked = MeshSolid {
            shape: ShapeData::unchecked(Blob::inline(brep)),
            size,
            least: size / 5.0,
            per_turn: 12,
            growth: 0.3,
        };
        mesh(&asked, most_nodes).map_err(|failure| failure.refusal)
    }

    /// What it's refused for: how many nodes, and whether it was whole.
    fn too_many(sides: [f64; 3], size: f64, most_nodes: u64) -> (u64, bool) {
        match block(sides, size, most_nodes) {
            Err(Refusal::TooManyNodes {
                nodes,
                limit,
                whole,
            }) if limit == most_nodes => (nodes, whole),
            other => panic!("{other:?}"),
        }
    }

    /// The nodes of a mesh's skin.
    fn skin(mesh: &SolidMesh) -> u64 {
        let nodes: BTreeSet<u32> = mesh.facets.iter().flat_map(|f| f.nodes).collect();
        nodes.len() as u64
    }

    #[test]
    fn a_mesh_past_the_most_nodes_is_stopped_as_soon_as_it_is_sure_to_be() {
        // 10 × 20 × 30 at 5 mm: 2, 4, and 6 pieces along its edges, 48 in all.
        const BLOCK: [f64; 3] = [10.0, 20.0, 30.0];
        let whole = block(BLOCK, 5.0, u64::MAX).unwrap();
        // Before anything is meshed, by its edges alone.
        assert_eq!(too_many(BLOCK, 5.0, 47), (48, false));
        // Its edges have 44 nodes, so it's as the faces are meshed that there are 49.
        assert_eq!(too_many(BLOCK, 5.0, 48), (49, false));
        // Once the faces are done, by the nodes its skin will have, the middles counted before
        // they're made.
        let skin = skin(&whole);
        assert!(skin > 150, "{skin}");
        assert_eq!(too_many(BLOCK, 5.0, skin - 1), (skin, false));
        // Once it's whole, by all of them.
        let all = whole.nodes.len() as u64;
        assert!(all > skin);
        assert_eq!(too_many(BLOCK, 5.0, all - 1), (all, true));
        // And as many as it may have are few enough.
        assert_eq!(block(BLOCK, 5.0, all).unwrap(), whole);
    }

    #[test]
    fn a_mesh_with_room_for_its_skin_alone_is_stopped_part_way_through_the_volume() {
        // A cube of 24 elements a side has more corners inside it than its skin has nodes.
        const CUBE: [f64; 3] = [24.0; 3];
        let Err(Refusal::TooManyNodes { nodes: skin, .. }) = block(CUBE, 1.0, 10_000) else {
            panic!("its skin has 10,000 nodes or fewer")
        };
        assert_eq!(too_many(CUBE, 1.0, skin), (skin + 1, false));
    }

    #[test]
    fn a_mesh_after_one_stopped_in_the_volume_is_made_as_if_it_was_the_first() {
        // Gmsh is left locked by whatever stops it there, and gives back nothing for the next.
        const BLOCK: [f64; 3] = [10.0, 20.0, 30.0];
        const CUBE: [f64; 3] = [24.0; 3];
        let first = block(BLOCK, 5.0, u64::MAX).unwrap();
        let Err(Refusal::TooManyNodes { nodes: skin, .. }) = block(CUBE, 1.0, 10_000) else {
            panic!("its skin has 10,000 nodes or fewer")
        };
        assert_eq!(too_many(CUBE, 1.0, skin), (skin + 1, false));
        assert_eq!(block(BLOCK, 5.0, u64::MAX).unwrap(), first);
    }
}
