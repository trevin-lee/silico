//! Where the most of something is among a mesh's nodes (docs/design/simulation.md, section 8).

use std::collections::BTreeSet;

use silico_protocol::format_significant;
use silico_protocol::vec3::norm;

use super::{Solved, Sound, von_mises};

/// Where a node of a mesh is.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    /// Counted from 0.
    pub node: u32,
    pub point: [f64; 3],
    pub within: Within,
}

/// Where on its body a node is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Within {
    /// Inside, on no face of it.
    Inside,
    /// On these faces and these edges of it, by their numbers.
    Skin {
        faces: BTreeSet<u32>,
        edges: BTreeSet<u32>,
    },
}

impl Sound {
    /// Where `node` is: on the faces whose facets have it, and the edges whose pieces do.
    fn place(&self, node: u32) -> Place {
        let faces = self.facets().iter().filter(|on| on.nodes.contains(&node));
        let faces: BTreeSet<u32> = faces.map(|on| on.face).collect();
        let edges = self.pieces().iter().filter(|on| on.nodes.contains(&node));
        let edges = edges.map(|on| on.edge).collect();
        Place {
            node,
            point: self.mesh().nodes()[node as usize],
            within: match faces.is_empty() {
                true => Within::Inside,
                false => Within::Skin { faces, edges },
            },
        }
    }
}

/// The most of something that any node of a mesh has, inside the body or on its skin.
#[derive(Debug, Clone, PartialEq)]
pub struct Greatest {
    pub value: f64,
    pub place: Place,
}

impl Greatest {
    /// The highest von Mises stress, in megapascals, of `solved`'s average at each node of
    /// `mesh`. What the elements there have of their own is that node's
    /// [`NodeStress`](super::NodeStress).
    pub fn stress(mesh: &Sound, solved: &Solved) -> Self {
        Self::of(mesh, solved.stress.iter().map(|at| von_mises(&at.mean)))
    }

    /// The longest movement, in millimetres.
    pub fn movement(mesh: &Sound, solved: &Solved) -> Self {
        Self::of(mesh, solved.movements.iter().map(|moved| norm(*moved)))
    }

    /// The greatest of `values`, one for each node. Of nodes whose are alike as they're shown,
    /// to six digits, it's the lowest-numbered: which one a last bit favours says nothing.
    fn of(mesh: &Sound, values: impl Iterator<Item = f64> + Clone) -> Self {
        let greatest = values.clone().fold(0.0, f64::max);
        let shown = format_significant(greatest);
        let first = (0..)
            .zip(values)
            .find(|(_, value)| format_significant(*value) == shown);
        let (node, value) = first.unwrap_or((0, greatest));
        Self {
            value,
            place: mesh.place(node),
        }
    }
}
