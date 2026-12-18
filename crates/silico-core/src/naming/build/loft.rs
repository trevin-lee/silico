//! A loft's names (docs/ports/loft.md, section 3): every element of the loft step named from
//! its sections' sketches and its columns' causes, never from ranks along a curve, so a
//! name doesn't hang on which way a curve was drawn, where its arcs begin, or the loft's
//! direction.
//!
//! - **A wall face** by the ends of what it joins: ruled, both ends of its span, a face
//!   section's curve or a point section's point (the apex on its boundary), so a wall's
//!   name never hangs on what's at the span's other end; smooth, its curves on the first and
//!   last face sections; and, where two walls would be named alike (pieces of one cut
//!   curve), the causes of the two columns each lies between, the one it starts from and
//!   then the one it ends at, walked counter-clockwise about the loft's direction, the loft
//!   taken to run from the first of the wall's two ends, as its name writes them, to the
//!   other, in that order, not the builder's (Fable, 2026-12-13, N14): the order the
//!   matching walks every section's columns (a hole's too, though it's sent clockwise),
//!   turned round for a wall to a last point section's apex and for a closed loft's wall
//!   from its last section back to its first. No sketch's frame decides it, so a plane's
//!   `reversed` or x moves only that section's own columns, and a kept name lies
//!   counter-clockwise from its start cause's column to its end cause's. A loop of two
//!   columns has two walls between the same two, told apart by the walk's way alone, which
//!   no name shows: their causes are in the builder's order, so they stay alike (N3),
//!   unstable. Toggling `ruled` on a loft with a point section renames its walls, loudly
//!   (N14's residual).
//! - **A side edge** by its two ends, each a corner (its section's own vertex in the column)
//!   or else the curve that end cuts (a point section's apex its point), and, where neither
//!   end is a corner, the column's cause.
//! - **A vertex**: a corner by its point (a whole circle's by the circle's vertex, as the
//!   sketch's faces name it); a cut point by the column's cause and the curve it cuts; an
//!   apex by its point.
//! - **A section's edge**: an uncut curve's by the curve; a cut curve's piece from the faces
//!   it bounds, as the builder names an edge from above.
//! - **A degenerate edge** (both its ends at one apex): by the apex and the one wall it
//!   bounds, that wall's whole name a source, found by the topology's sets, never by a place
//!   among the wall's edges, which reversing the sections would swap.
//! - **The end faces**: the first section's face modified, the last's generated, as a pad's.
//!
//! A column's cause is its corner on the first section, if it has one there; or else, open,
//! its corner on the earliest section that has one; closed, its corner least by the ID
//! that names it (a point first on equal IDs), then by its sketch's ID.
//!
//! A name's sources are ordered by their role, then their section, then their name: a point
//! section's point first, then any other vertex (a corner, a circle's vertex, a cause), a
//! curve, a face (Fable, 2026-12-13, N14); an alike wall's two causes, in the walk's order,
//! are the one exception. So a name with one source of each role it has
//! keeps its order when the sections run the other way; one with two of a role from two
//! sections (a wall between two face sections, a corner-to-corner or cut-to-cut side edge,
//! a smooth side edge between two points) lists them the other way, a loud rename.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;
use std::sync::Arc;

use super::{Builder, MOST_SOURCES, element, element_ref, rank};
use crate::document::{ElementId, FeatureId};
use crate::kernel::{ElementKind, ElementRef, History, Topology};
use crate::loft::Corner;
use crate::naming::{ElementMap, Name, OpCode, Raw, Relation, Source, Stage, TypeWord};

/// One of a loft's sections, as its names read it: its sketch, and what the matching sent
/// of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoftSection {
    pub sketch: FeatureId,
    pub shape: LoftShape,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoftShape {
    /// A face: its outer loop's pieces and its hole's as sent (the outer counter-clockwise
    /// about the loft's direction, the hole clockwise).
    Face {
        outer: Vec<LoftPiece>,
        hole: Vec<LoftPiece>,
    },
    /// A point, by its ID.
    Point(ElementId),
}

/// One curve sent of a section's loop: the drawn curve it is the whole or a piece of, the
/// column it starts from, and the section's own vertex there, if it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoftPiece {
    pub curve: ElementId,
    pub column: usize,
    pub corner: Option<Corner>,
}

/// Which of a face section's loops: the outer loops' columns and the holes' are apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Chain {
    Outer,
    Hole,
}

/// A section's element as the loft's history has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// Piece `piece` of a face section's `chain`.
    Edge { chain: Chain, piece: usize },
    /// The vertex piece `piece` starts from.
    Vertex { chain: Chain, piece: usize },
    /// A face section's face.
    Face,
    /// A point section's point.
    Apex,
}

impl ElementMap {
    /// The map of `feature`'s loft step (`operation`, a loft or loft cut), through `sections`
    /// in order, `faces` each face section's faces step's history in order, `lofted` the
    /// loft's (section k its input k), the raw history the worker reported, which the step's
    /// read has checked, paired here by the running core (`History::paired_loft`,
    /// ARCHITECTURE.md's *Process model*). A history that can't be paired, which the step's
    /// read refuses before it's kept, names every element by its number. The feature's fuse
    /// or cut then names its solid from its base's map and this one, as a pad's does.
    pub fn loft(
        feature: FeatureId,
        operation: OpCode,
        sections: &[LoftSection],
        faces: &[&History],
        lofted: &History,
        ruled: bool,
        closed: bool,
    ) -> Self {
        let mut builder = Builder::new(feature.clone(), operation, Stage::Sweep);
        let Ok(lofted) = lofted.paired_loft(ruled) else {
            builder.by_number(lofted);
            builder.settle(&[]);
            return builder.map;
        };
        let lofted = &lofted;
        // Paired by how OCCT built it, but named by how the document asks (N14): a smoothed
        // square to a point is built ruled and keeps its smooth names.
        let namer = Namer::new(sections, ruled, closed);
        // Each result element, and the section elements the history reports it from.
        let mut from: BTreeMap<ElementRef, BTreeSet<(usize, Part, bool)>> = BTreeMap::new();
        let mut face_histories = faces.iter();
        for (k, section) in sections.iter().enumerate() {
            let Some(input) = lofted.inputs.get(k) else {
                continue;
            };
            let parts: BTreeMap<ElementRef, Part> = match &section.shape {
                LoftShape::Point(_) => {
                    BTreeMap::from([(element(ElementKind::Vertex, 0), Part::Apex)])
                }
                LoftShape::Face { outer, hole, .. } => match face_histories.next() {
                    Some(history) => shape_parts(history, outer, hole),
                    None => BTreeMap::new(),
                },
            };
            for (kind, fates) in [
                (ElementKind::Face, &input.faces),
                (ElementKind::Edge, &input.edges),
                (ElementKind::Vertex, &input.vertices),
            ] {
                for (n, fate) in fates.iter().enumerate() {
                    let Some(&part) = parts.get(&element(kind, n)) else {
                        continue;
                    };
                    let kept = fate.kept.map(|kept| (element_ref(kind, kept), false));
                    let reported = fate
                        .modified
                        .iter()
                        .map(|r| (r.element, true))
                        .chain(fate.generated.iter().map(|r| (r.element, false)));
                    for (result, modified) in kept.into_iter().chain(reported) {
                        if result.kind != ElementKind::Solid {
                            from.entry(result).or_default().insert((k, part, modified));
                        }
                    }
                }
            }
        }
        // Each point section's apex, by the section it is, found by what the history says
        // the point became.
        let apexes: BTreeMap<ElementRef, usize> = from
            .iter()
            .filter(|(result, _)| result.kind == ElementKind::Vertex)
            .filter_map(|(&result, parts)| {
                parts
                    .iter()
                    .find_map(|&(k, part, _)| (part == Part::Apex).then_some((result, k)))
            })
            .collect();
        let topology = &lofted.topology;
        // Each element's name; the walls' last, so those named alike are found together.
        let mut walls: Vec<(ElementRef, Vec<Keyed>, Walk)> = Vec::new();
        for (&result, parts) in &from {
            let keyed = match result.kind {
                ElementKind::Face => match namer.wall(parts) {
                    Some((mut keyed, mut walk)) => {
                        // A ruled wall joins the two ends of its span: a point section's
                        // point too, the apex on its boundary. Its name writes the apex
                        // first, so a wall to a last point section's apex runs, as its name
                        // reads, against the loft's direction: its walk is turned round.
                        if ruled {
                            for k in apexes_on(topology, result, &apexes) {
                                if let Some(apex) = namer.apex(k) {
                                    keyed.push((APEX, k, apex, Relation::Generated));
                                    if k > walk.section {
                                        walk.turn();
                                    }
                                }
                            }
                        }
                        walls.push((result, keyed, walk));
                        continue;
                    }
                    None => namer.end_face(parts),
                },
                ElementKind::Edge => namer.edge(parts),
                ElementKind::Vertex => namer.vertex(parts),
                ElementKind::Solid => None,
            };
            if let Some(name) =
                keyed.and_then(|keyed| derived(&feature, operation, result.kind, keyed))
            {
                let name = builder.bounded(result, name);
                builder.set(result, name);
            }
        }
        let mut alike: BTreeMap<Vec<Keyed>, usize> = BTreeMap::new();
        for (_, keyed, _) in &walls {
            *alike.entry(sorted(keyed.clone())).or_default() += 1;
        }
        for (result, mut keyed, walk) in walls {
            if alike.get(&sorted(keyed.clone())).is_some_and(|&n| n > 1)
                && let (Some(from), Some(to)) = (
                    namer.cause(walk.chain, walk.from),
                    namer.cause(walk.chain, walk.to),
                )
            {
                // The two causes in the walk's order, the one it starts from and then the
                // one it ends at, written before the curves; a loop of two columns, whose
                // two walls lie between the same two, in the builder's order, so they stay
                // alike and unstable (N3).
                let mut pair = [from, to];
                if walk.two {
                    pair.sort();
                }
                let [(_, from), (_, to)] = pair;
                keyed.push((role(ElementKind::Vertex), 0, from, Relation::Generated));
                keyed.push((role(ElementKind::Vertex), 1, to, Relation::Generated));
            }
            if let Some(name) = derived(&feature, operation, ElementKind::Face, keyed) {
                let name = builder.bounded(result, name);
                builder.set(result, name);
            }
        }
        // Each edge with both ends at one apex (a wall's degenerate edge there): by the apex
        // and the one wall it bounds, never by a place among the wall's edges, which the
        // sections reversed would swap.
        for (e, ends) in topology.edge_vertices.iter().enumerate() {
            let ends: BTreeSet<u32> = ends.iter().copied().collect();
            let mut ends = ends.into_iter();
            let (Some(end), None) = (ends.next(), ends.next()) else {
                continue;
            };
            let Some(&k) = apexes.get(&element_ref(ElementKind::Vertex, end)) else {
                continue;
            };
            let edge = element(ElementKind::Edge, e);
            let mut bounding = topology
                .face_edges
                .iter()
                .enumerate()
                .filter(|(_, edges)| edges.contains(&edge.index))
                .map(|(f, _)| element(ElementKind::Face, f));
            let (Some(wall), None) = (bounding.next(), bounding.next()) else {
                continue;
            };
            let (Some(apex), Some(wall)) = (namer.apex(k), builder.primary(wall)) else {
                continue;
            };
            let keyed = vec![
                (APEX, k, apex, Relation::Generated),
                (role(ElementKind::Face), k, wall, Relation::Generated),
            ];
            if let Some(name) = derived(&feature, operation, ElementKind::Edge, keyed) {
                let name = builder.bounded(edge, name);
                builder.set(edge, name);
            }
        }
        builder.named_from_above(lofted);
        builder.named_from_below(lofted);
        builder.by_number(lofted);
        builder.settle(&[]);
        builder.map
    }
}

/// A face section's faces shape's elements, each as the section's part it is, from its
/// faces step's history: edges are the pieces sent, outer loop then hole, and vertices each
/// piece's start (a whole circle has none sent: its one vertex is the circle edge's).
fn shape_parts(
    history: &History,
    outer: &[LoftPiece],
    hole: &[LoftPiece],
) -> BTreeMap<ElementRef, Part> {
    let mut parts = BTreeMap::new();
    let Some(input) = history.inputs.first() else {
        return parts;
    };
    let pieces: Vec<(Chain, usize)> = (0..outer.len())
        .map(|piece| (Chain::Outer, piece))
        .chain((0..hole.len()).map(|piece| (Chain::Hole, piece)))
        .collect();
    for (&(chain, piece), fate) in pieces.iter().zip(&input.edges) {
        if let Some(kept) = fate.kept {
            parts.insert(
                element_ref(ElementKind::Edge, kept),
                Part::Edge { chain, piece },
            );
        }
    }
    // The points sent: each loop's pieces' starts, but a whole circle's.
    let points = pieces.iter().filter(|&&(chain, _)| {
        let count = if chain == Chain::Outer {
            outer.len()
        } else {
            hole.len()
        };
        count > 1
    });
    for (&(chain, piece), fate) in points.zip(&input.vertices) {
        if let Some(kept) = fate.kept {
            parts.insert(
                element_ref(ElementKind::Vertex, kept),
                Part::Vertex { chain, piece },
            );
        }
    }
    // A whole circle's vertex, from its edge.
    for &(chain, piece) in &pieces {
        let count = if chain == Chain::Outer {
            outer.len()
        } else {
            hole.len()
        };
        if count != 1 {
            continue;
        }
        let edge = parts
            .iter()
            .find_map(|(&e, &p)| (p == Part::Edge { chain, piece }).then_some(e));
        let vertex = edge
            .and_then(|e| {
                history
                    .topology
                    .edge_vertices
                    .get(e.index.checked_sub(1)? as usize)
            })
            .and_then(|ends| ends.first());
        if let Some(&v) = vertex {
            parts.insert(
                element_ref(ElementKind::Vertex, v),
                Part::Vertex { chain, piece },
            );
        }
    }
    parts.insert(element(ElementKind::Face, 0), Part::Face);
    parts
}

/// The sections whose apex lies on face `face`'s boundary, by `topology`'s sets alone.
fn apexes_on(
    topology: &Topology,
    face: ElementRef,
    apexes: &BTreeMap<ElementRef, usize>,
) -> BTreeSet<usize> {
    let Some(edges) = face
        .index
        .checked_sub(1)
        .and_then(|f| topology.face_edges.get(f as usize))
    else {
        return BTreeSet::new();
    };
    edges
        .iter()
        .filter_map(|&e| {
            e.checked_sub(1)
                .and_then(|e| topology.edge_vertices.get(e as usize))
        })
        .flatten()
        .filter_map(|&v| apexes.get(&element_ref(ElementKind::Vertex, v)).copied())
        .collect()
}

/// The columns a wall lies between on its loop (`chain`), counter-clockwise about the
/// loft's direction as its name reads, from its first end to its other; the section of its
/// first curve; and whether that loop has two columns only.
struct Walk {
    chain: Chain,
    from: usize,
    to: usize,
    section: usize,
    two: bool,
}

impl Walk {
    /// The same two columns the other way round.
    fn turn(&mut self) {
        std::mem::swap(&mut self.from, &mut self.to);
    }
}

/// What a loft's names are made of: its sections, and each column's corner on each.
struct Namer<'a> {
    sections: &'a [LoftSection],
    ruled: bool,
    closed: bool,
}

impl<'a> Namer<'a> {
    fn new(sections: &'a [LoftSection], ruled: bool, closed: bool) -> Self {
        Namer {
            sections,
            ruled,
            closed,
        }
    }

    fn pieces(&self, k: usize, chain: Chain) -> &'a [LoftPiece] {
        match self.sections.get(k).map(|s| &s.shape) {
            Some(LoftShape::Face { outer, .. }) if chain == Chain::Outer => outer,
            Some(LoftShape::Face { hole, .. }) if chain == Chain::Hole => hole,
            _ => &[],
        }
    }

    fn piece(&self, k: usize, chain: Chain, piece: usize) -> Option<&'a LoftPiece> {
        self.pieces(k, chain).get(piece)
    }

    /// Section `k`'s piece starting at `column` of `chain`.
    fn piece_at(&self, k: usize, chain: Chain, column: usize) -> Option<&'a LoftPiece> {
        self.pieces(k, chain).iter().find(|p| p.column == column)
    }

    fn sketch(&self, k: usize) -> Option<&'a FeatureId> {
        self.sections.get(k).map(|s| &s.sketch)
    }

    fn curve(&self, k: usize, id: &ElementId) -> Option<Arc<Name>> {
        Some(Arc::new(Name::Sketch {
            feature: self.sketch(k)?.clone(),
            kind: ElementKind::Edge,
            id: id.clone(),
        }))
    }

    /// A corner of section `k`'s, as its sketch's faces name it.
    fn corner(&self, k: usize, corner: &Corner) -> Option<Arc<Name>> {
        let sketch = self.sketch(k)?;
        Some(Arc::new(match corner {
            Corner::Point(id) => Name::Sketch {
                feature: sketch.clone(),
                kind: ElementKind::Vertex,
                id: id.clone(),
            },
            Corner::Circle(id) => Name::Upper {
                feature: sketch.clone(),
                operation: OpCode::Sketch,
                kind: ElementKind::Vertex,
                upper: self.curve(k, id)?,
                more: Vec::new(),
                place: None,
                nth: Raw(NonZeroU32::MIN),
            },
        }))
    }

    /// The point a point section is.
    fn apex(&self, k: usize) -> Option<Arc<Name>> {
        match &self.sections.get(k)?.shape {
            LoftShape::Point(id) => Some(Arc::new(Name::Sketch {
                feature: self.sketch(k)?.clone(),
                kind: ElementKind::Vertex,
                id: id.clone(),
            })),
            LoftShape::Face { .. } => None,
        }
    }

    /// The face a face section's sketch's faces name its one region.
    fn face(&self, k: usize) -> Option<Arc<Name>> {
        Some(Arc::new(Name::Element {
            feature: self.sketch(k)?.clone(),
            made: TypeWord::Operation(OpCode::Sketch),
            element: element_ref(ElementKind::Face, 1),
        }))
    }

    /// Column `column` of `chain`'s cause, and the section it's on.
    fn cause(&self, chain: Chain, column: usize) -> Option<(usize, Arc<Name>)> {
        let corners: Vec<(usize, &Corner)> = (0..self.sections.len())
            .filter_map(|k| {
                let corner = self.piece_at(k, chain, column)?.corner.as_ref()?;
                Some((k, corner))
            })
            .collect();
        let closed = self.closed;
        let (k, corner) = match corners.first() {
            Some(&(0, corner)) => (0, corner),
            Some(&first) if !closed => first,
            _ => *corners.iter().min_by(|a, b| {
                let key = |&(k, corner): &(usize, &Corner)| {
                    let (id, rank) = match corner {
                        Corner::Point(id) => (id, 0),
                        Corner::Circle(id) => (id, 1),
                    };
                    (id.clone(), rank, self.sketch(k).cloned())
                };
                key(a).cmp(&key(b))
            })?,
        };
        Some((k, self.corner(k, corner)?))
    }

    /// A wall's sources, if `parts` make one (the edges it was made from): its curves on the
    /// sections it joins (ruled, every one it was made from; smooth, the first and last),
    /// and the columns it lies between, counter-clockwise about the loft's direction as its
    /// name reads (a ruled wall to a last apex is turned round by its caller, which finds the
    /// apex).
    fn wall(&self, parts: &BTreeSet<(usize, Part, bool)>) -> Option<(Vec<Keyed>, Walk)> {
        let edges: Vec<(usize, Chain, usize)> = parts
            .iter()
            .filter_map(|&(k, part, _)| match part {
                Part::Edge { chain, piece } => Some((k, chain, piece)),
                _ => None,
            })
            .collect();
        let &(k0, chain, piece) = edges.first()?;
        let chosen: Vec<&(usize, Chain, usize)> = if self.ruled {
            edges.iter().collect()
        } else {
            let last = edges.iter().max_by_key(|e| e.0)?;
            let first = edges.iter().min_by_key(|e| e.0)?;
            if first == last {
                vec![first]
            } else {
                vec![first, last]
            }
        };
        let keyed = chosen
            .into_iter()
            .map(|&(k, chain, piece)| {
                let p = self.piece(k, chain, piece)?;
                Some((
                    role(ElementKind::Edge),
                    k,
                    self.curve(k, &p.curve)?,
                    Relation::Generated,
                ))
            })
            .collect::<Option<Vec<Keyed>>>()?;
        // Its first curve's piece's start and end columns as sent, every section's walking
        // the same columns: an outer loop is sent counter-clockwise about the loft's
        // direction, a hole clockwise, so a hole's are taken the other way round.
        let pieces = self.pieces(k0, chain);
        let start = pieces.get(piece)?.column;
        let end = pieces.get((piece + 1) % pieces.len())?.column;
        let (from, to) = if chain == Chain::Hole {
            (end, start)
        } else {
            (start, end)
        };
        let mut walk = Walk {
            chain,
            from,
            to,
            section: k0,
            two: pieces.len() == 2,
        };
        // A closed loft's wall from its last section back to its first: its name writes the
        // first's curve first, against the loft's direction.
        let last = self.sections.len().saturating_sub(1);
        if self.closed
            && last > 0
            && edges.iter().any(|e| e.0 == 0)
            && edges.iter().any(|e| e.0 == last)
        {
            walk.turn();
        }
        Some((keyed, walk))
    }

    /// An end face's source: the first section's face modified, the last's generated.
    fn end_face(&self, parts: &BTreeSet<(usize, Part, bool)>) -> Option<Vec<Keyed>> {
        let &(k, _, modified) = parts.iter().find(|(_, part, _)| *part == Part::Face)?;
        let relation = if modified {
            Relation::Modified
        } else {
            Relation::Generated
        };
        Some(vec![(role(ElementKind::Face), k, self.face(k)?, relation)])
    }

    /// An edge's sources: a section's whole curve's by the curve (a cut curve's pieces are
    /// named from above), or a side edge's by its ends.
    fn edge(&self, parts: &BTreeSet<(usize, Part, bool)>) -> Option<Vec<Keyed>> {
        if let Some(&(k, Part::Edge { chain, piece }, _)) = parts
            .iter()
            .find(|(_, part, _)| matches!(part, Part::Edge { .. }))
        {
            let p = self.piece(k, chain, piece)?;
            let pieces = self.pieces(k, chain);
            let cut = pieces.iter().filter(|q| q.curve == p.curve).count() > 1;
            if cut {
                return None;
            }
            return Some(vec![(
                role(ElementKind::Edge),
                k,
                self.curve(k, &p.curve)?,
                Relation::Generated,
            )]);
        }
        // A side edge, from the vertices it runs between.
        let ends: Vec<(usize, Part)> = parts
            .iter()
            .filter(|(_, part, _)| matches!(part, Part::Vertex { .. } | Part::Apex))
            .map(|&(k, part, _)| (k, part))
            .collect();
        let (chain, column) = ends.iter().find_map(|&(k, part)| match part {
            Part::Vertex { chain, piece } => Some((chain, self.piece(k, chain, piece)?.column)),
            _ => None,
        })?;
        let chosen: Vec<(usize, Part)> = if self.ruled {
            ends
        } else {
            let first = *ends.iter().min_by_key(|e| e.0)?;
            let last = *ends.iter().max_by_key(|e| e.0)?;
            if first == last {
                vec![first]
            } else {
                vec![first, last]
            }
        };
        let mut keyed = Vec::new();
        let mut cornered = false;
        for (k, part) in chosen {
            match part {
                Part::Vertex { chain, piece } => {
                    let p = self.piece(k, chain, piece)?;
                    match &p.corner {
                        Some(corner) => {
                            cornered = true;
                            keyed.push((
                                role(ElementKind::Vertex),
                                k,
                                self.corner(k, corner)?,
                                Relation::Generated,
                            ));
                        }
                        None => keyed.push((
                            role(ElementKind::Edge),
                            k,
                            self.curve(k, &p.curve)?,
                            Relation::Generated,
                        )),
                    }
                }
                Part::Apex => keyed.push((APEX, k, self.apex(k)?, Relation::Generated)),
                Part::Edge { .. } | Part::Face => {}
            }
        }
        if !cornered {
            let (k, cause) = self.cause(chain, column)?;
            keyed.push((role(ElementKind::Vertex), k, cause, Relation::Generated));
        }
        Some(keyed)
    }

    /// A vertex's sources: a corner by its point, a cut point by its column's cause and the
    /// curve it cuts, an apex by its point.
    fn vertex(&self, parts: &BTreeSet<(usize, Part, bool)>) -> Option<Vec<Keyed>> {
        let &(k, part, _) = parts
            .iter()
            .find(|(_, part, _)| matches!(part, Part::Vertex { .. } | Part::Apex))?;
        match part {
            Part::Apex => Some(vec![(APEX, k, self.apex(k)?, Relation::Generated)]),
            Part::Vertex { chain, piece } => {
                let p = self.piece(k, chain, piece)?;
                match &p.corner {
                    Some(corner) => Some(vec![(
                        role(ElementKind::Vertex),
                        k,
                        self.corner(k, corner)?,
                        Relation::Generated,
                    )]),
                    None => {
                        let (ck, cause) = self.cause(chain, p.column)?;
                        Some(vec![
                            (role(ElementKind::Vertex), ck, cause, Relation::Generated),
                            (
                                role(ElementKind::Edge),
                                k,
                                self.curve(k, &p.curve)?,
                                Relation::Generated,
                            ),
                        ])
                    }
                }
            }
            Part::Edge { .. } | Part::Face => None,
        }
    }
}

/// A source as the builder orders it (by its role, then by section, then by name), and how
/// its element came of it.
type Keyed = (u8, usize, Arc<Name>, Relation);

/// The role of a point section's point, an apex: the first a name's sources are ordered by
/// (Fable, 2026-12-13, N14), so a name with one apex lists it first whichever way the
/// sections run, never tied with a corner of the first section.
const APEX: u8 = 0;

/// The role of any other source of `kind`, after an apex: a vertex (a corner, a circle's
/// vertex, a column's cause), then a curve, then a face.
fn role(kind: ElementKind) -> u8 {
    rank(kind) + 1
}

fn sorted(mut keyed: Vec<Keyed>) -> Vec<Keyed> {
    keyed.sort();
    keyed.dedup();
    keyed
}

/// `feature`'s element of `kind` named from `keyed`, in their order, at most five.
fn derived(
    feature: &FeatureId,
    operation: OpCode,
    kind: ElementKind,
    keyed: Vec<Keyed>,
) -> Option<Name> {
    let mut sources = sorted(keyed)
        .into_iter()
        .take(MOST_SOURCES)
        .map(|(_, _, name, relation)| Source {
            relation,
            place: None,
            position: Raw(None),
            name,
        });
    let first = sources.next()?;
    Some(Name::Derived {
        feature: feature.clone(),
        operation,
        kind,
        first,
        more: sources.collect(),
    })
}
