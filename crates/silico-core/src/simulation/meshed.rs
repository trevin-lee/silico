//! What a mesher answers, and every check of it before anything reads it
//! (docs/design/simulation.md, section 4.1). A node is on a face because a facet says so,
//! and never because it's near one, so nothing here looks at where a node is but the
//! straightening ([`mend`](super::mend)).

use std::collections::{BTreeMap, BTreeSet};

use super::element::EDGES;
use super::mend::{Straightened, straighten};
use super::skin::{
    Facet, Outward, SIDES, faces_of_elements, faces_of_nodes, outward, sorted, stray,
};
use super::unsound::{Unsound, faces_said, nodes_said};
use super::{Mesh, number};

/// What a mesher answers for a study's body. Its nodes are counted from 0. The body's faces
/// and edges have their own numbers, from 1.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Meshed {
    pub nodes: Vec<[f64; 3]>,
    /// Each element's ten nodes, in a [`Mesh`]'s order.
    pub elements: Vec<[u32; 10]>,
    /// The skin's triangles, each after the number of the body it's on: 1, since a study has
    /// one body until connections join more (section 14).
    pub facets: Vec<(u32, Facet)>,
    pub pieces: Vec<Piece>,
}

/// A piece of one of the body's edges: the edge's number, and the three nodes of the facets'
/// side that lies along it, its two ends and its middle in any order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub edge: u32,
    pub nodes: [u32; 3],
}

/// A mesh that passed every check, its folded elements straightened. Only [`Meshed::check`]
/// makes one.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    mesh: Mesh,
    facets: Vec<Facet>,
    /// The same, by their nodes' numbers.
    pub(super) outward: Vec<Outward>,
    pieces: Vec<Piece>,
    straightened: Straightened,
}

impl Sound {
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// As the mesher gave them, as [`pieces`](Self::pieces) are.
    pub fn facets(&self) -> &[Facet] {
        &self.facets
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    pub fn straightened(&self) -> &Straightened {
        &self.straightened
    }

    /// `mesh` with `facets` on it, and no more checked than that each is a side of one element.
    /// The tests of what's worked from a mesh have one facet of a skin, or none, and shapes no
    /// mesher makes.
    #[cfg(test)]
    pub(super) fn unchecked(mesh: &Mesh, facets: &[Facet]) -> Self {
        Self {
            outward: outward(mesh, facets).unwrap(),
            mesh: mesh.clone(),
            facets: facets.to_vec(),
            pieces: Vec::new(),
            straightened: Straightened::default(),
        }
    }
}

impl Meshed {
    /// The mesh, once it's proved to be a whole one of the body whose faces are `faces`, each
    /// the numbers of its edges, as a [`Topology`](silico_protocol::Topology)'s `face_edges`
    /// has them. Each node is first put where `ccx` will read it to be, so the mesh that's
    /// checked is the one that's solved.
    pub fn check(self, faces: &[Vec<u32>]) -> Result<Sound, Unsound> {
        let (nodes, elements) = (self.nodes.len(), self.elements.len());
        let _span = tracing::debug_span!("check_mesh", nodes, elements).entered();
        let nodes = self.nodes.into_iter().map(|at| at.map(number::read));
        let mut mesh = Mesh::new(nodes.collect(), self.elements).map_err(|error| Unsound {
            cause: error.message().to_string(),
            faces: Vec::new(),
        })?;
        check_middles(&mesh)?;
        let facets = on_the_body(self.facets, faces.len())?;
        let skin = outward(&mesh, &facets)?;
        let sides = sides(&mesh);
        check_closed(&sides, &skin, &facets)?;
        check_joined(&sides, &mesh, &facets)?;
        check_faces(&facets, faces.len())?;
        check_edges(&skin, &self.pieces, faces)?;
        let straightened = straighten(&mut mesh, &facets)?;
        check_apart(&sides, &facets)?;
        Ok(Sound {
            mesh,
            facets,
            outward: skin,
            pieces: self.pieces,
            straightened,
        })
    }
}

/// A side of an element, by its three corners.
struct Side {
    corners: [u32; 3],
    /// Whether they're in turn anticlockwise from outside the element.
    anticlockwise: bool,
    element: usize,
}

/// Every element's four sides, by their corners, so those that elements share are together.
fn sides(mesh: &Mesh) -> Vec<Side> {
    let mut sides = Vec::with_capacity(4 * mesh.elements.len());
    for (element, has) in mesh.elements.iter().enumerate() {
        for [a, b, c, ..] in SIDES {
            let [a, b, c] = [a, b, c].map(|node| has[node]);
            let corners = sorted([a, b, c]);
            sides.push(Side {
                corners,
                // From whichever is the least, they're in order.
                anticlockwise: [[a, b, c], [b, c, a], [c, a, b]].contains(&corners),
                element,
            });
        }
    }
    sides.sort_unstable_by_key(|side| (side.corners, side.element));
    sides
}

/// The sides with each three corners.
fn shared(sides: &[Side]) -> impl Iterator<Item = &[Side]> {
    sides.chunk_by(|a, b| a.corners == b.corners)
}

/// An edge has one middle, the same in every element that has the edge, which proves the
/// order an element's nodes are in. And a middle is one edge's alone, and no corner, so
/// moving it bends no other edge.
fn check_middles(mesh: &Mesh) -> Result<(), Unsound> {
    let unsound = |what: String| {
        Err(Unsound {
            cause: format!("in a study's mesh, {what}"),
            faces: Vec::new(),
        })
    };
    let mut corners = vec![false; mesh.nodes.len()];
    for [a, b, c, d, ..] in &mesh.elements {
        for &corner in [a, b, c, d] {
            corners[corner as usize] = true;
        }
    }
    // The ends of the edge that each node is the middle of.
    let mut edges = vec![None; mesh.nodes.len()];
    for has in &mesh.elements {
        for (ends, &middle) in EDGES.iter().zip(&has[4..]) {
            let ends = sorted(ends.map(|corner| has[corner]));
            if corners[middle as usize] {
                return unsound(format!(
                    "node {} is a corner, and the middle between nodes {}",
                    nodes_said(&[middle]),
                    nodes_said(&ends)
                ));
            }
            if let Some(other) = edges[middle as usize].replace(ends)
                && other != ends
            {
                return unsound(format!(
                    "node {} is the middle between nodes {}, and between nodes {}",
                    nodes_said(&[middle]),
                    nodes_said(&other),
                    nodes_said(&ends)
                ));
            }
        }
    }
    let mut middles: Vec<([u32; 2], u32)> = (0..)
        .zip(edges)
        .filter_map(|(middle, ends)| Some((ends?, middle)))
        .collect();
    middles.sort_unstable();
    for alike in middles.chunk_by(|a, b| a.0 == b.0) {
        if let &[(ends, one), (_, other), ..] = alike {
            return unsound(format!(
                "nodes {} have two middles between them, nodes {}",
                nodes_said(&ends),
                nodes_said(&[one, other])
            ));
        }
    }
    Ok(())
}

/// Each facet names the one body there is, and one of its faces, of which there are `faces`.
fn on_the_body(facets: Vec<(u32, Facet)>, faces: usize) -> Result<Vec<Facet>, Unsound> {
    let mut on = Vec::with_capacity(facets.len());
    for (body, facet) in facets {
        let face = facet.face;
        let what = if body != 1 {
            format!("is on body {body}, and the mesh is of one")
        } else if face == 0 || face as usize > faces {
            format!("is on face {face} of its body, which has {faces}")
        } else {
            on.push(facet);
            continue;
        };
        return Err(Unsound {
            // There's no such face to name.
            faces: Vec::new(),
            ..stray(facet, &what)
        });
    }
    Ok(on)
}

/// Every side of an element is a facet or another element's too. That a facet is on one
/// element alone is [`outward`]'s to check.
fn check_closed(sides: &[Side], skin: &[Outward], facets: &[Facet]) -> Result<(), Unsound> {
    let corners = |&Outward { nodes, .. }: &Outward| {
        let [a, b, c, ..] = nodes;
        sorted([a, b, c])
    };
    let skin: BTreeSet<_> = skin.iter().map(corners).collect();
    for alike in shared(sides) {
        let (side, what) = match alike {
            [side] if !skin.contains(&side.corners) => (side, "one element alone, and no facet"),
            [side, _, _, ..] => (side, "more than two elements"),
            _ => continue,
        };
        return Err(Unsound {
            cause: format!(
                "in a study's mesh, the side with corners {} is on {what}",
                nodes_said(&side.corners)
            ),
            faces: faces_of_nodes(&side.corners.into(), facets),
        });
    }
    Ok(())
}

/// The elements are all one piece, joined by the sides they share, since a body is one solid.
/// The body meshed twice over, or with an element off by itself, passes every other check. A
/// face's load is then shared among pieces that nothing joins, and still balances.
fn check_joined(sides: &[Side], mesh: &Mesh, facets: &[Facet]) -> Result<(), Unsound> {
    // A union-find of the elements.
    let mut parent: Vec<usize> = (0..mesh.elements.len()).collect();
    for alike in shared(sides) {
        if let [one, other] = alike {
            let [one, other] = [one, other].map(|side| root(&mut parent, side.element));
            parent[one] = other;
        }
    }
    let roots: Vec<_> = (0..parent.len())
        .map(|element| root(&mut parent, element))
        .collect();
    let mut sizes = vec![0_usize; roots.len()];
    for &root in &roots {
        sizes[root] += 1;
    }
    // The rest is the piece with the most elements, and of two alike the one with the first
    // side, whatever order the elements are in.
    let mut rest: Option<usize> = None;
    for root in sides.iter().map(|side| roots[side.element]) {
        if rest.is_none_or(|rest| sizes[root] > sizes[rest]) {
            rest = Some(root);
        }
    }
    let apart: Vec<usize> = (0..roots.len())
        .filter(|&element| Some(roots[element]) != rest)
        .collect();
    if apart.is_empty() {
        return Ok(());
    }
    Err(Unsound {
        cause: format!(
            "elements of a study's mesh aren't joined to the rest by any side: {} of {}",
            apart.len(),
            mesh.elements.len()
        ),
        faces: faces_of_elements(mesh, &apart, facets),
    })
}

/// The root of `i`'s tree in a union-find, shortening the path to it on the way.
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The two elements that share a side lie on opposite sides of it. With no element folded,
/// the order of its corners alone says which way out of it each side faces, so the two have a
/// side's corners in opposite orders. An element folded back over the next, the right way out,
/// passes every other check.
fn check_apart(sides: &[Side], facets: &[Facet]) -> Result<(), Unsound> {
    for alike in shared(sides) {
        if let [one, other] = alike
            && one.anticlockwise == other.anticlockwise
        {
            return Err(Unsound {
                cause: format!(
                    "in a study's mesh, two elements overlap, both on one side of the side with corners {}",
                    nodes_said(&one.corners)
                ),
                faces: faces_of_nodes(&one.corners.into(), facets),
            });
        }
    }
    Ok(())
}

/// Every one of the body's `faces` has a facet.
fn check_faces(facets: &[Facet], faces: usize) -> Result<(), Unsound> {
    let meshed: BTreeSet<_> = facets.iter().map(|facet| facet.face).collect();
    let bare: Vec<u32> = (1..)
        .take(faces)
        .filter(|face| !meshed.contains(face))
        .collect();
    if bare.is_empty() {
        return Ok(());
    }
    Err(Unsound {
        cause: format!(
            "a study's mesh has no facet on {} of its body's {faces} faces",
            bare.len()
        ),
        faces: bare,
    })
}

/// Each piece of an edge is a side of facets on the faces that edge joins, all of them and no
/// other; and where facets on two faces share a side, an edge has a piece there. So a facet
/// that's given another face's number is found. An edge can have no piece: a ball's pole and a
/// cone's tip are edges too, of no length. An edge with one face on both sides, as those and a
/// seam have, can have a piece on any side inside that face: nothing here says which are its.
fn check_edges(skin: &[Outward], pieces: &[Piece], faces: &[Vec<u32>]) -> Result<(), Unsound> {
    let mut edge_faces: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (face, edges) in (1..).zip(faces) {
        for &edge in edges {
            edge_faces.entry(edge).or_default().insert(face);
        }
    }
    // The faces of the facets that each side of one is a side of.
    let mut sides: BTreeMap<[u32; 3], BTreeSet<u32>> = BTreeMap::new();
    for facet in skin {
        let [a, b, c, ab, bc, ca] = facet.nodes;
        for side in [[a, b, ab], [b, c, bc], [c, a, ca]] {
            sides.entry(sorted(side)).or_default().insert(facet.face);
        }
    }
    let mut edged = BTreeSet::new();
    for &Piece { edge, nodes } in pieces {
        let its = edge_faces.get(&edge);
        let side = sorted(nodes);
        let again = !edged.insert(side);
        let what = match (its, sides.get(&side)) {
            (None, _) => "is on a body that has no such edge".to_string(),
            (_, None) => "is no facet's side".to_string(),
            (Some(its), Some(on)) if its != on => {
                let [its, on] = [its, on].map(faces_said);
                format!("lies on {on}, and its edge on {its}")
            }
            _ if again => "is where another is".to_string(),
            _ => continue,
        };
        return Err(Unsound {
            cause: format!(
                "in a study's mesh, a piece of edge {edge}, of nodes {}, {what}",
                nodes_said(&nodes)
            ),
            faces: its.into_iter().flatten().copied().collect(),
        });
    }
    for (side, on) in sides {
        if on.len() > 1 && !edged.contains(&side) {
            return Err(Unsound {
                cause: format!(
                    "in a study's mesh, facets on {} share a side, of nodes {}, and no edge has a piece there",
                    faces_said(&on),
                    nodes_said(&side)
                ),
                faces: on.into_iter().collect(),
            });
        }
    }
    Ok(())
}
