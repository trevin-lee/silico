//! How far each plate reaches about its screw (docs/design/bolted-joints.md, section 4.3): to
//! the plate's nearest edge, which the plates can press on each other no farther out than, and
//! half the way to a neighbouring screw, past which that one's force has the plate.
//!
//! The way to a clamped plate's edge is the least distance from the hole's axis, between the
//! plate's two ends, to a face that's neither the hole's, nor one it opens in, nor a
//! neighbouring screw's hole's: the kernel measures it, once for each hole ([`from_axis`]). A
//! tapped plate's is in the face the others sit on, whose straight and round edges are worked
//! out here ([`Edges`]).

use std::collections::BTreeSet;

use silico_protocol::vec3::{dot, sub};
use silico_protocol::{AxisLine, Nearest};

use super::hole::{Bodies, Hole, MEETS, Wall, length, nm};
use super::stack::{Clamped, Tapped};
use crate::document::Length;
use crate::lines::{parallel, point_to_line};

/// How far a plate reaches about a screw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// From the screw's axis to the plate's nearest edge. A neighbouring screw's hole isn't
    /// one: the plates press on each other past that hole.
    pub edge: Length,
    /// Where on that edge it's nearest.
    pub at: [f64; 3],
    /// How wide the force can spread in the plate.
    pub width: Length,
    pub from: Bound,
}

/// What keeps a plate's width where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    /// The plate's own face, by its number in its body.
    Face(u32),
    /// Another screw, by the wall it goes through in the same body.
    Screw(Wall),
}

/// The holes of `all` whose screws share `hole`'s plate with it: in the same body, on a
/// parallel axis, and beside it somewhere along it, each a whole hole. Any other hole there is
/// a face like the rest, as one across a bracket is, or one in line with this in a channel's
/// other ear.
pub fn neighbours<'h>(
    hole: &Hole,
    all: impl IntoIterator<Item = &'h Hole>,
) -> Vec<(&'h Hole, Length)> {
    let [from, to] = hole.ends;
    let along = |at: [f64; 3]| nm(dot(sub(at, from), hole.along));
    let ends = along(to);
    let beside = |other: &&Hole| {
        // One wall may be two joints', each by another of its pieces.
        if other.wall.body != hole.wall.body || hole.own.binary_search(&other.wall.face).is_ok() {
            return false;
        }
        let [a, b] = other.ends.map(along);
        a.max(b).min(ends) - a.min(b).max(0) > MEETS && parallel(hole.along, other.along)
    };
    let all = all.into_iter().filter(beside);
    all.map(|other| {
        let apart = point_to_line(other.ends[0], from, hole.along);
        (other, length(apart))
    })
    .collect()
}

/// What the kernel is asked of a clamped plate, and never of a tapped one: the hole's axis
/// between the plate's two ends, and the faces that aren't an edge of the plate for it.
pub fn from_axis(plate: &Clamped, beside: &[(&Hole, Length)]) -> AxisLine {
    let theirs = beside.iter().flat_map(|(other, _)| &other.own);
    let except: BTreeSet<u32> = plate.hole.own.iter().chain(theirs).copied().collect();
    let [from, to] = plate.ends;
    AxisLine {
        from,
        to,
        except: except.into_iter().collect(),
    }
}

/// How far a clamped plate reaches, `nearest` being what [`from_axis`] found.
pub fn clamped(beside: &[(&Hole, Length)], nearest: &Nearest) -> Reach {
    let edge = length(nearest.distance);
    // Twice half the way to the nearest neighbour, the first of those as near.
    let screw = beside.iter().min_by_key(|(_, apart)| apart.nm());
    let own = edge.nm().saturating_mul(2);
    match screw {
        Some((other, apart)) if apart.nm() < own => Reach {
            edge,
            at: nearest.at,
            width: *apart,
            from: Bound::Screw(other.wall),
        },
        _ => Reach {
            edge,
            at: nearest.at,
            width: Length::from_nm(own),
            from: Bound::Face(nearest.face),
        },
    }
}

/// The edges of the face a tapped hole opens in, but the hole's own and its neighbours': what
/// the plates over it can press on ends at the nearest.
#[derive(Debug, Clone, PartialEq)]
pub struct Edges {
    /// The way to each that's straight or a circle's, the face over it, and where it's nearest.
    known: Vec<(Length, u32, [f64; 3])>,
    /// Every other, whose distance from the hole's middle in that face is the kernel's to
    /// measure, and the face over it.
    pub curved: Vec<(u32, u32)>,
}

impl Edges {
    /// Of the face `tapped` opens in.
    pub fn of(bodies: &Bodies<'_>, tapped: &Tapped, beside: &[(&Hole, Length)]) -> Option<Edges> {
        let (read, opening) = (bodies.of_wall(tapped.hole.wall)?, &tapped.opening);
        let theirs: BTreeSet<u32> = beside
            .iter()
            .flat_map(|(other, _)| other.own.iter().copied())
            .collect();
        let mut edges = Edges {
            known: Vec::new(),
            curved: Vec::new(),
        };
        for &edge in read.edges(opening.face) {
            let over = read.past(edge, opening.face).unwrap_or(opening.face);
            let neighbours = theirs.contains(&over) && over != opening.face;
            if opening.edges.contains(&edge) || neighbours {
                continue;
            }
            match read.span(edge, opening.center) {
                Some(span) => edges.known.push((length(span.near), over, span.at)),
                None => edges.curved.push((edge, over)),
            }
        }
        Some(edges)
    }

    /// How far the tapped plate reaches, `measured` being the way to each of
    /// [`curved`](Edges::curved) in turn and where it's nearest: none if they aren't each
    /// measured. The cone the force takes ends on that face, so its width is twice the way to
    /// its edge, a neighbour or none.
    pub fn reach(&self, measured: &[(f64, [f64; 3])]) -> Option<Reach> {
        if measured.len() != self.curved.len() || measured.iter().any(|(way, _)| !way.is_finite()) {
            return None;
        }
        let curved = self.curved.iter().zip(measured);
        let curved = curved.map(|((_, over), &(way, at))| (length(way), *over, at));
        let ways = self.known.iter().copied().chain(curved);
        let (edge, over, at) = ways.min_by_key(|(way, over, _)| (way.nm(), *over))?;
        Some(Reach {
            edge,
            at,
            width: Length::from_nm(edge.nm().saturating_mul(2)),
            from: Bound::Face(over),
        })
    }
}
