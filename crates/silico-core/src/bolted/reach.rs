//! How far each plate reaches about its screw (docs/design/bolted-joints.md, section 4.3): to
//! the plate's nearest edge, which the plates can press on each other no farther out than, and
//! half the way to a neighbouring screw, past which that one's force has the plate.
//!
//! The way to a clamped plate's edge is the least distance from the hole's axis, between the
//! plate's two ends, to a face that's neither the hole's, nor a flat one it opens in, nor a
//! neighbouring screw's hole's: the kernel measures it, once for each hole ([`from_axis`]),
//! and gives it up to a thousandth of a millimetre short of what it is where the face isn't a
//! plane, a cylinder, or a sphere, and never over
//! ([`NEAREST_WITHIN`](silico_protocol::NEAREST_WITHIN)), since a joint is safe only for as
//! much plate as there is.
//! Where the two faces the hole opens in are flat and meet, their edge is the plate's too, and
//! is worked out here ([`clamped`]). A tapped plate's is in the face the others sit on, whose
//! straight and round edges are worked out here ([`Edges`]).

use std::collections::BTreeSet;

use silico_protocol::vec3::{dot, sub};
use silico_protocol::{AxisLine, Nearest};

use super::hole::{Bodies, Hole, MEETS, Wall, length, nm};
use super::stack::{Clamped, Cut, Tapped};
use crate::document::Length;
use crate::lines::{parallel, point_to_line, segments_apart};

/// How far a plate reaches about a screw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// From the screw's axis to the plate's nearest edge, and never more. A neighbouring
    /// screw's hole isn't one: the plates press on each other past that hole.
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
    /// The plate's own face, by its number in its body: the very piece of it that's nearest.
    Face(u32),
    /// The plate's own edge, by its number in its body, where the two flat faces the hole opens
    /// in meet: neither face is the plate's side, and their edge is.
    Edge(u32),
    /// Another screw, by the wall it goes through in the same body.
    Screw(Wall),
}

/// The holes of `all` whose screws share `hole`'s plate with it: in the same body, on a
/// parallel axis, and beside it somewhere along it, each a whole hole. Any other hole there is
/// a face like the rest, as one across a bracket is, or one in line with this in a channel's
/// other ear; and so is a farther length of a neighbour's tapped hole, past a port or a gap that
/// parts it, which [`Hole`] leaves out: an edge of the plate, the safe way.
pub fn neighbours<'h>(
    hole: &Hole,
    all: impl IntoIterator<Item = &'h Hole>,
) -> Vec<(&'h Hole, Length)> {
    let [from, to] = hole.ends;
    let along = |at: [f64; 3]| nm(dot(sub(at, from), hole.along));
    let ends = along(to);
    let beside = |other: &&Hole| {
        // One hole may be two joints', each by another of its pieces.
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
/// between the plate's two ends, and the faces that aren't an edge of the plate for it. What a
/// neighbour's hole opens in isn't one of those, unless this one opens in it too.
pub fn from_axis(plate: &Clamped, beside: &[(&Hole, Length)]) -> AxisLine {
    let theirs = beside.iter().flat_map(|(other, _)| &other.own);
    let ours = plate.hole.own.iter().chain(&plate.hole.opens);
    let except: BTreeSet<u32> = ours.chain(theirs).copied().collect();
    let [from, to] = plate.ends;
    AxisLine {
        from,
        to,
        except: except.into_iter().collect(),
    }
}

/// How far a clamped plate reaches, `nearest` being what [`from_axis`] found.
pub fn clamped(
    bodies: &Bodies<'_>,
    plate: &Clamped,
    beside: &[(&Hole, Length)],
    nearest: &Nearest,
) -> Reach {
    let face = (
        length(nearest.distance),
        nearest.at,
        Bound::Face(nearest.face),
    );
    let toe = plate.hole.toe.iter().filter_map(|&edge| {
        // Between two planes, so it's straight.
        let line = bodies.of_wall(plate.hole.wall)?.edge(edge)?;
        let (far, at) = segments_apart(plate.ends, [line.start, line.end]);
        Some((length(far), at, Bound::Edge(edge)))
    });
    // Of a face and an edge as near, the face.
    let (edge, at, own) = toe.fold(face, |a, b| if b.0.nm() < a.0.nm() { b } else { a });
    let width = edge.nm().saturating_mul(2);
    // Twice half the way to the nearest neighbour, the first of those as near.
    let screw = beside.iter().min_by_key(|(_, apart)| apart.nm());
    let (width, from) = match screw {
        Some((other, apart)) if apart.nm() < width => (*apart, Bound::Screw(other.wall)),
        _ => (Length::from_nm(width), own),
    };
    Reach {
        edge,
        at,
        width,
        from,
    }
}

/// The edges of the face a tapped hole opens in, but the hole's own and its neighbours': what
/// the plates over it can press on ends at the nearest.
#[derive(Debug, Clone, PartialEq)]
pub struct Edges {
    /// How far each that's straight or a circle's is, the face over it, and where it's nearest.
    known: Vec<(Length, u32, [f64; 3])>,
    /// Every other, whose distance from the hole's middle in that face is the kernel's to
    /// measure.
    pub curved: Vec<Cut>,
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
            let past = read.piece_past(edge, opening.face).unwrap_or(opening.face);
            if opening.edges.contains(&edge) || theirs.contains(&past) {
                continue;
            }
            match read.span(edge, opening.center) {
                Some(span) => edges.known.push((length(span.near), past, span.at)),
                None => edges.curved.push(Cut { edge, past }),
            }
        }
        Some(edges)
    }

    /// How far the tapped plate reaches, `measured` being how far each of
    /// [`curved`](Edges::curved) is in turn, and where it's nearest: none if they aren't each
    /// measured. The cone the force takes ends on that face, so its width is twice the way to
    /// its edge, a neighbour or none.
    pub fn reach(&self, measured: &[(f64, [f64; 3])]) -> Option<Reach> {
        if measured.len() != self.curved.len() || measured.iter().any(|(far, _)| !far.is_finite()) {
            return None;
        }
        let curved = self.curved.iter().zip(measured);
        let curved = curved.map(|(cut, &(far, at))| (length(far), cut.past, at));
        let all = self.known.iter().copied().chain(curved);
        let (edge, over, at) = all.min_by_key(|(far, over, _)| (far.nm(), *over))?;
        Some(Reach {
            edge,
            at,
            width: Length::from_nm(edge.nm().saturating_mul(2)),
            from: Bound::Face(over),
        })
    }
}
