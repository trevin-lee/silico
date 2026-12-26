//! A mesher for tests, with no Gmsh: whatever solid it's given it answers one tetrahedron, which
//! says the four sizes it was asked for by where its corners are ([`answer`]), so a mesh made to
//! other sizes is another mesh.

use std::sync::{Mutex, PoisonError};

use silico_protocol::ShapeData;

use crate::mesh_worker::{Mesher, Meshing, NoMesh, StopMesh};
use crate::simulation::{Facet, Meshed, Piece, Sizes};

/// The faces of the body [`answer`]'s mesh is one of, each the numbers of its edges, as
/// [`Meshed::check`] takes them.
pub const FACES: [[u32; 3]; 4] = [[1, 2, 3], [1, 5, 4], [2, 6, 5], [3, 4, 6]];

/// The fake mesher. It keeps each solid it was given, with the sizes.
#[derive(Default)]
pub struct FakeMesher {
    asked: Mutex<Vec<(ShapeData, Sizes)>>,
}

impl FakeMesher {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every solid it was asked to mesh, in order, and the sizes.
    pub fn asked(&self) -> Vec<(ShapeData, Sizes)> {
        let asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clone()
    }
}

impl Mesher for FakeMesher {
    fn mesh(
        &self,
        solid: &ShapeData,
        sizes: Sizes,
        _: Meshing<'_>,
        started: &dyn Fn(StopMesh),
    ) -> Result<Meshed, NoMesh> {
        started(Box::new(|| {}));
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.push((solid.clone(), sizes));
        Ok(answer(sizes))
    }
}

/// One tetrahedron, with its corners at the origin, at x `size`, at y `least`, and at x
/// `per_turn`, y `growth`, and z 1 mm.
pub fn answer(sizes: Sizes) -> Meshed {
    let corners = [
        [0.0; 3],
        [sizes.size.mm(), 0.0, 0.0],
        [0.0, sizes.least.mm(), 0.0],
        [f64::from(sizes.per_turn), sizes.growth, 1.0],
    ];
    let [a, b, c, d] = corners;
    let ends = [[a, b], [b, c], [c, a], [a, d], [b, d], [c, d]];
    let middles = ends.map(|[from, to]| std::array::from_fn(|axis| (from[axis] + to[axis]) / 2.0));
    // The faces' corners and middles, and the edges' ends and middles, each in number order.
    let facets = [
        [0, 1, 2, 4, 5, 6],
        [0, 1, 3, 4, 8, 7],
        [1, 2, 3, 5, 9, 8],
        [2, 0, 3, 6, 7, 9],
    ];
    let pieces = [
        [0, 1, 4],
        [1, 2, 5],
        [2, 0, 6],
        [0, 3, 7],
        [1, 3, 8],
        [2, 3, 9],
    ];
    Meshed {
        nodes: corners.into_iter().chain(middles).collect(),
        elements: vec![[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]],
        facets: (1..)
            .zip(facets)
            .map(|(face, nodes)| (1, Facet { face, nodes }))
            .collect(),
        pieces: (1..)
            .zip(pieces)
            .map(|(edge, nodes)| Piece { edge, nodes })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use silico_protocol::Blob;

    use super::*;
    use crate::document::Length;

    #[test]
    fn it_answers_a_sound_mesh_that_says_each_size_it_was_asked_for() {
        let mesher = FakeMesher::new();
        let solid = ShapeData::unchecked(Blob::inline(vec![7]));
        let bracket = Meshing {
            id: "y0000001",
            name: "Bracket under load",
        };
        let sizes = Sizes::new(Length::from_nm(5_000_000));
        let meshed = mesher.mesh(&solid, sizes, bracket, &|_| {}).unwrap();
        // Section 5.1's: a fifth of the size, 12 to a turn, and 0.3 mm larger a millimetre.
        let corners = [[0.0; 3], [5.0, 0.0, 0.0], [0.0, 1.0, 0.0], [12.0, 0.3, 1.0]];
        // Each edge's middle, by hand: the first three corners' three edges, then each one's to
        // the last. Compared before the check, which straightens a folded element by moving its
        // middles onto its edges.
        let middles = [
            [2.5, 0.0, 0.0],
            [2.5, 0.5, 0.0],
            [0.0, 0.5, 0.0],
            [6.0, 0.15, 0.5],
            [8.5, 0.15, 0.5],
            [6.0, 0.65, 0.5],
        ];
        assert_eq!(meshed.nodes, [&corners[..], &middles].concat());
        let sound = meshed.check(&FACES.map(Vec::from)).unwrap();
        assert_eq!(sound.mesh().nodes()[..4], corners);
        assert_eq!(mesher.asked(), [(solid, sizes)]);
    }
}
