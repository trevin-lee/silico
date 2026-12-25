//! A solid meshed by Gmsh with ten-node tetrahedra (docs/design/simulation.md, sections 4.1 and
//! 5), by a worker of its own started for each. The worker judges nothing of the mesh: whether
//! it's a whole one of the solid, the core checks.

use serde::{Deserialize, Serialize};

use crate::{InvalidParameter, MAX_LENGTH, ShapeData, format_number};

/// The most nodes a mesh may have. The worker counts them once the mesh is whole. While it's made,
/// it reads Gmsh's highest number for one, of the elements' corners alone, and stops a mesh once
/// that's past this. Gmsh numbers a few points it then throws away, but a mesh has several times as
/// many nodes as corners, so one stopped was far past it.
pub const MAX_MESH_NODES: u32 = 1_000_000;

/// A solid to mesh ([`crate::Op::MeshSolid`]). The worker has no sizes of its own, so these are
/// all a mesh depends on, but for [`MAX_MESH_NODES`]. A mesh comes close to them, and none is a
/// promise: some elements are larger than they ask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSolid {
    /// One solid, and nothing else.
    pub shape: ShapeData,
    /// The greatest element's size, in millimetres.
    pub size: f64,
    /// The least that a small feature or a tight curve may make one.
    pub least: f64,
    /// How many go round a full turn of a curve.
    pub per_turn: u32,
    /// How much larger one is to be, at most, for each millimetre away from a small one, in
    /// millimetres.
    pub growth: f64,
}

/// A solid's mesh ([`crate::Reply::SolidMeshed`]). Its nodes are counted from 0, and the
/// solid's faces and edges from 1, as `TopExp::MapShapes` numbers them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SolidMesh {
    /// Where each node is, in millimetres.
    pub nodes: Vec<[f64; 3]>,
    /// Each element's ten nodes, as CalculiX's C3D10 has them: its corners, then the middles
    /// from the first to the second, the second to the third, the third to the first, and from
    /// each of the three to the fourth.
    pub elements: Vec<[u32; 10]>,
    /// The skin's triangles: each one's face, its three corners, and the middles of its sides.
    pub facets: Vec<MeshFacet>,
    /// What lies along the solid's edges, each piece once.
    pub pieces: Vec<MeshPiece>,
}

/// One of the skin's triangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshFacet {
    pub face: u32,
    pub nodes: [u32; 6],
}

/// A piece of one of the solid's edges: its two ends, and its middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshPiece {
    pub edge: u32,
    pub nodes: [u32; 3],
}

impl MeshSolid {
    /// Nothing, if a mesher can be asked for this: a size and a least size above 0, the least no
    /// more than the size and neither past [`MAX_LENGTH`]; three elements round a turn or more,
    /// fewer closing no loop; and a growth above 0.
    pub fn check(&self) -> Result<(), InvalidParameter> {
        let invalid = |parameter, message| Err(InvalidParameter { parameter, message });
        for (parameter, length) in [("size", self.size), ("least", self.least)] {
            if !(length > 0.0 && length <= MAX_LENGTH) {
                return invalid(
                    parameter,
                    format!(
                        "a mesh's {parameter} must be above 0 and at most {} mm, got {}",
                        format_number(MAX_LENGTH),
                        format_number(length)
                    ),
                );
            }
        }
        if self.least > self.size {
            return invalid(
                "least",
                format!(
                    "a mesh's least size, {} mm, is more than its greatest, {} mm",
                    format_number(self.least),
                    format_number(self.size)
                ),
            );
        }
        if self.per_turn < 3 {
            return invalid(
                "per_turn",
                format!(
                    "a mesh needs three elements or more round a full turn, got {}",
                    self.per_turn
                ),
            );
        }
        if !(self.growth > 0.0 && self.growth.is_finite()) {
            return invalid(
                "growth",
                format!(
                    "a mesh's growth must be above 0 and finite, got {}",
                    format_number(self.growth)
                ),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Blob;

    fn asked() -> MeshSolid {
        MeshSolid {
            shape: ShapeData::unchecked(Blob::inline(vec![])),
            size: 5.0,
            least: 1.0,
            per_turn: 12,
            growth: 0.3,
        }
    }

    #[test]
    fn what_a_mesher_is_asked_for_is_checked_naming_the_value() {
        assert_eq!(asked().check(), Ok(()));
        let refused = |change: &dyn Fn(&mut MeshSolid)| {
            let mut asked = asked();
            change(&mut asked);
            asked.check().unwrap_err().parameter
        };
        for bad in [0.0, -0.0, -1.0, 1_000_000.1, f64::INFINITY, f64::NAN] {
            assert_eq!(refused(&|m| m.size = bad), "size", "{bad}");
            assert_eq!(refused(&|m| m.least = bad), "least", "{bad}");
        }
        assert_eq!(refused(&|m| m.least = 5.0f64.next_up()), "least");
        for few in 0..3 {
            assert_eq!(refused(&|m| m.per_turn = few), "per_turn", "{few}");
        }
        for bad in [0.0, -0.0, -0.3, f64::INFINITY, f64::NAN] {
            assert_eq!(refused(&|m| m.growth = bad), "growth", "{bad}");
        }
    }

    #[test]
    fn a_mesh_of_one_size_and_the_ends_of_each_range_can_be_asked_for() {
        for (size, least) in [
            (1.0, 1.0),
            (1e6, 1e-6),
            (f64::MIN_POSITIVE, f64::MIN_POSITIVE),
        ] {
            let mut asked = asked();
            (asked.size, asked.least) = (size, least);
            (asked.per_turn, asked.growth) = (3, f64::MIN_POSITIVE);
            assert_eq!(asked.check(), Ok(()), "{size} and {least}");
        }
    }
}
