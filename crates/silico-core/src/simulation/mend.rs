//! Folded elements, straightened (docs/design/simulation.md, section 5.2). Where a curve is
//! tight, an element's midnodes can bend it until it folds. `ccx` solves such a mesh, and its
//! answer looks right and isn't, so none ever reaches it.

use silico_protocol::vec3::{norm, sub};

use super::element::{self, EDGES};
use super::meshed::Unsound;
use super::skin::{Facet, touched};
use super::{Mesh, number};

/// What was straightened of a mesh, which every read of the mesh says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Straightened {
    /// How many elements.
    pub elements: usize,
    /// The body's faces they touch, by number, each once.
    pub faces: Vec<u32>,
    /// The farthest a node was moved, in millimetres.
    pub farthest: f64,
}

/// Puts the midnodes of every folded element of `mesh` halfway along their edges. Refused
/// where any is still folded once its edges are straight: those are inverted.
///
/// A pass finds every folded element and only then moves nodes, so the elements' order
/// changes nothing. Moving a midnode can fold another element that has it, so passes go on
/// until one finds nothing to straighten. They end: a midnode is one edge's alone and is no
/// corner, as [`Meshed::check`](super::Meshed::check) proves first, so a straight edge stays
/// straight, and every pass but the last straightens at least one more.
pub(super) fn straighten(mesh: &mut Mesh, facets: &[Facet]) -> Result<Straightened, Unsound> {
    let points = element::judged();
    let mut elements = Vec::new();
    let mut farthest: f64 = 0.0;
    loop {
        let folded = (0..mesh.elements.len()).filter(|&element| {
            let places = mesh.elements[element].map(|node| mesh.nodes[node as usize]);
            element::folded(&places, &points)
        });
        let (bent, inverted): (Vec<_>, Vec<_>) = folded.partition(|&element| {
            let middles = halfway(mesh, element);
            middles.iter().any(|&(node, at)| mesh.nodes[node] != at)
        });
        for &element in &bent {
            for (node, at) in halfway(mesh, element) {
                farthest = farthest.max(norm(sub(at, mesh.nodes[node])));
                mesh.nodes[node] = at;
            }
        }
        if !bent.is_empty() {
            elements.extend(bent);
        } else if inverted.is_empty() {
            return Ok(Straightened {
                elements: elements.len(),
                faces: touching(mesh, &elements, facets),
                farthest,
            });
        } else {
            return Err(Unsound {
                cause: format!(
                    "elements of a study's mesh are inverted, folded with their edges straight: {} of {}",
                    inverted.len(),
                    mesh.elements.len()
                ),
                faces: touching(mesh, &inverted, facets),
            });
        }
    }
}

/// Each midnode of an element, with the place halfway along its edge, as `ccx` reads it.
fn halfway(mesh: &Mesh, element: usize) -> [(usize, [f64; 3]); 6] {
    let has = mesh.elements[element].map(|node| node as usize);
    std::array::from_fn(|edge| {
        let [a, b] = EDGES[edge].map(|corner| mesh.nodes[has[corner]]);
        let at = std::array::from_fn(|axis| number::read((a[axis] + b[axis]) / 2.0));
        (has[4 + edge], at)
    })
}

/// The faces that have a node of any of `elements`.
fn touching(mesh: &Mesh, elements: &[usize], facets: &[Facet]) -> Vec<u32> {
    let nodes = elements.iter().flat_map(|&element| mesh.elements[element]);
    touched(&nodes.collect(), facets)
}
