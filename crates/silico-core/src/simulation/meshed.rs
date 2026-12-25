//! What a mesher answers, and every check of it before anything reads it
//! (docs/design/simulation.md, section 4.1). A node is on a face because a facet says so,
//! and never because it's near one, so nothing here looks at where a node is but the
//! straightening ([`mend`](super::mend)).

use std::collections::{BTreeMap, BTreeSet};

use super::element::EDGES;
use super::mend::{Straightened, straighten};
use super::skin::{Facet, SIDES, outward, sorted, stray, touched};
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

/// A mesh that passed every check, its folded elements straightened.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub mesh: Mesh,
    /// As the mesher gave them, as `pieces` are.
    pub facets: Vec<Facet>,
    pub pieces: Vec<Piece>,
    pub straightened: Straightened,
}

/// Why a mesh doesn't count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsound {
    pub cause: String,
    /// The body's faces where that is, by number, each once. Empty where it isn't known.
    pub faces: Vec<u32>,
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
        check_closed(&mesh, &skin)?;
        check_faces(&skin, faces.len())?;
        check_edges(&skin, &self.pieces, faces)?;
        let straightened = straighten(&mut mesh, &facets)?;
        check_apart(&mesh, &facets)?;
        Ok(Sound {
            mesh,
            facets,
            pieces: self.pieces,
            straightened,
        })
    }
}

/// `nodes` as they're said, from 1.
pub(super) fn said<const N: usize>(nodes: [u32; N]) -> String {
    listed(nodes.map(|node| u64::from(node) + 1))
}

fn listed(numbers: impl IntoIterator<Item = impl ToString>) -> String {
    let numbers = numbers.into_iter().map(|number| number.to_string());
    numbers.collect::<Vec<_>>().join(", ")
}

/// An edge has one middle, the same in every element that has the edge, which proves the
/// order an element's nodes are in. And a middle is one edge's alone, and no corner, so
/// moving it bends no other edge.
fn check_middles(mesh: &Mesh) -> Result<(), Unsound> {
    let bug = |what: String| {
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
                return bug(format!(
                    "node {} is a corner, and the middle between nodes {}",
                    said([middle]),
                    said(ends)
                ));
            }
            if let Some(other) = edges[middle as usize].replace(ends)
                && other != ends
            {
                return bug(format!(
                    "node {} is the middle between nodes {}, and between nodes {}",
                    said([middle]),
                    said(other),
                    said(ends)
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
            return bug(format!(
                "nodes {} have two middles between them, nodes {}",
                said(ends),
                said([one, other])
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
fn check_closed(mesh: &Mesh, skin: &[Facet]) -> Result<(), Unsound> {
    let corners = |[a, b, c, ..]: [u32; 6]| sorted([a, b, c]);
    let facets: BTreeSet<_> = skin.iter().map(|facet| corners(facet.nodes)).collect();
    let sides = |has: &[u32; 10]| SIDES.map(|side| corners(side.map(|node| has[node])));
    let mut sides: Vec<_> = mesh.elements.iter().flat_map(sides).collect();
    sides.sort_unstable();
    for alike in sides.chunk_by(|a, b| a == b) {
        let (&side, what) = match alike {
            [side] if !facets.contains(side) => (side, "one element alone, and no facet"),
            [side, _, _, ..] => (side, "more than two elements"),
            _ => continue,
        };
        return Err(Unsound {
            cause: format!(
                "in a study's mesh, the side with corners {} is on {what}",
                said(side)
            ),
            faces: touched(&side.into(), skin),
        });
    }
    Ok(())
}

/// The two elements that share a side lie on opposite sides of it. With no element folded,
/// the order of its corners alone says which way out of it each side faces, so the two have a
/// side's corners in opposite orders. Two elements with the same four corners, off by
/// themselves, pass every other check.
fn check_apart(mesh: &Mesh, facets: &[Facet]) -> Result<(), Unsound> {
    let mut sides = Vec::with_capacity(4 * mesh.elements.len());
    for has in &mesh.elements {
        for [a, b, c, ..] in SIDES {
            // Round from the least, which leaves the one order or the other.
            let [a, b, c] = [a, b, c].map(|node| has[node]);
            sides.extend([[a, b, c], [b, c, a], [c, a, b]].into_iter().min());
        }
    }
    sides.sort_unstable();
    match sides.windows(2).find(|two| two[0] == two[1]) {
        Some(&[side, _]) => Err(Unsound {
            cause: format!(
                "in a study's mesh, two elements overlap, both on one side of the side with corners {}",
                said(sorted(side))
            ),
            faces: touched(&side.into(), facets),
        }),
        _ => Ok(()),
    }
}

/// Every one of the body's `faces` has a facet.
fn check_faces(skin: &[Facet], faces: usize) -> Result<(), Unsound> {
    let meshed: BTreeSet<_> = skin.iter().map(|facet| facet.face).collect();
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
/// that's given another face's number is found.
fn check_edges(skin: &[Facet], pieces: &[Piece], faces: &[Vec<u32>]) -> Result<(), Unsound> {
    let mut joined: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (face, edges) in (1..).zip(faces) {
        for &edge in edges {
            joined.entry(edge).or_default().insert(face);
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
        let its = joined.get(&edge);
        let side = sorted(nodes);
        let again = !edged.insert(side);
        let what = match (its, sides.get(&side)) {
            (None, _) => "and its body has no such edge".to_string(),
            (_, None) => "is no facet's side".to_string(),
            (Some(its), Some(on)) if its != on => {
                let [its, on] = [its, on].map(listed);
                format!("lies on faces {on}, and that edge joins faces {its}")
            }
            _ if again => "is where another is".to_string(),
            _ => continue,
        };
        return Err(Unsound {
            cause: format!(
                "in a study's mesh, a piece of edge {edge}, of nodes {}, {what}",
                said(nodes)
            ),
            faces: its.into_iter().flatten().copied().collect(),
        });
    }
    for (side, on) in sides {
        if on.len() > 1 && !edged.contains(&side) {
            return Err(Unsound {
                cause: format!(
                    "in a study's mesh, facets on faces {} share a side, of nodes {}, and no edge has a piece there",
                    listed(&on),
                    said(side)
                ),
                faces: on.into_iter().collect(),
            });
        }
    }
    Ok(())
}
