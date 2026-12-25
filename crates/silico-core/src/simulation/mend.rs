//! Folded elements, straightened (docs/design/simulation.md, section 5.2). Where a curve is
//! tight, an element's midnodes can bend it until it folds. `ccx` solves such a mesh, and its
//! answer looks right and isn't, so a mesher's mesh is taken only once it has none.

use std::collections::BTreeSet;

use silico_protocol::vec3::{norm, sub};

use super::element::{self, EDGES};
use super::skin::{Facet, touching};
use super::unsound::Unsound;
use super::{Mesh, number};

/// What was straightened of a mesh, which every read of the mesh says.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Straightened {
    /// How many elements.
    pub elements: usize,
    /// The body's faces they touch, by number, each once.
    pub faces: Vec<u32>,
    /// The farthest a node was moved, in millimetres. It's always finite.
    pub farthest: f64,
}

/// Puts the midnodes of every folded element of `mesh` halfway along their edges. Refused
/// where any is still folded once its edges are straight, since those are inverted, or where
/// a midnode is too far from there for the distance to be worked out in doubles, over 10¹⁵⁴ mm.
///
/// A pass finds every folded element and only then moves nodes, so the elements' order
/// changes nothing. Moving a midnode can fold another element that has it, so passes go on
/// until one finds nothing to straighten. They end: a midnode is one edge's alone and is no
/// corner, as [`Meshed::check`](super::Meshed::check) proves first, so a straight edge stays
/// straight, and every pass but the last straightens at least one more.
pub(super) fn straighten(mesh: &mut Mesh, facets: &[Facet]) -> Result<Straightened, Unsound> {
    let points = element::judged();
    let (mut mended, mut inverted) = (Vec::new(), Vec::new());
    let mut farthest: f64 = 0.0;
    let mut sharing = None;
    // Every element, and then those with a node that the last pass moved: the rest are as they
    // were.
    let mut judging: BTreeSet<usize> = (0..mesh.elements.len()).collect();
    while !judging.is_empty() {
        let folded = judging.iter().copied().filter(|&element| {
            let places = mesh.elements[element].map(|node| mesh.nodes[node as usize]);
            element::folded(&places, &points)
        });
        let (bent, straight): (Vec<_>, Vec<_>) = folded
            .map(|element| (element, out_of_place(mesh, element)))
            .partition(|(_, out)| *out > 0.0);
        inverted.extend(straight.iter().map(|(element, _)| *element));
        judging = BTreeSet::new();
        if bent.is_empty() {
            break;
        }
        let far: Vec<_> = bent.iter().filter(|(_, out)| !out.is_finite()).collect();
        if !far.is_empty() {
            let far: Vec<_> = far.iter().map(|(element, _)| *element).collect();
            let what = "have a middle too far from its edge to measure";
            return Err(refused(mesh, &far, facets, what));
        }
        let sharing = sharing.get_or_insert_with(|| having(mesh));
        for (element, out) in bent {
            for (node, at) in halfway(mesh, element) {
                if mesh.nodes[node] != at {
                    mesh.nodes[node] = at;
                    judging.extend(&sharing[node]);
                }
            }
            farthest = farthest.max(out);
            mended.push(element);
        }
    }
    if !inverted.is_empty() {
        let what = "are inverted, folded with their edges straight";
        return Err(refused(mesh, &inverted, facets, what));
    }
    Ok(Straightened {
        elements: mended.len(),
        faces: touching(mesh, &mended, facets),
        farthest,
    })
}

/// The elements that have each node as a midnode.
fn having(mesh: &Mesh) -> Vec<Vec<usize>> {
    let mut having = vec![Vec::new(); mesh.nodes.len()];
    for (element, has) in mesh.elements.iter().enumerate() {
        for &middle in &has[4..] {
            having[middle as usize].push(element);
        }
    }
    having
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

/// How far the farthest of an element's midnodes is from halfway along its edge.
fn out_of_place(mesh: &Mesh, element: usize) -> f64 {
    let out = halfway(mesh, element).map(|(node, at)| norm(sub(at, mesh.nodes[node])));
    out.into_iter().fold(0.0, f64::max)
}

/// Why a mesh with these `elements` doesn't count.
fn refused(mesh: &Mesh, elements: &[usize], facets: &[Facet], what: &str) -> Unsound {
    let (count, all) = (elements.len(), mesh.elements.len());
    Unsound {
        cause: format!("elements of a study's mesh {what}: {count} of {all}"),
        faces: touching(mesh, elements, facets),
    }
}
