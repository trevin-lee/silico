//! A loft's history (docs/ports/loft.md, §3 and §7, *As built*): the worker reports facts
//! only, and the core derives and checks the rest (ARCHITECTURE.md, *Process model*).
//!
//! Built ruled ([`loft_built_ruled`]), the worker reports what the result keeps of each
//! section (every section edge and vertex, as the ruled loft's own boundaries) and the end
//! faces, and nothing it would have to read off the result's adjacency: OCCT's `Generated`
//! gives a ruled section's edge every wall of its column, the spans it doesn't bound too, so
//! a section's walls and side edges are where its kept elements lie in the result's topology,
//! which the core reads ([`History::paired_loft`]). Smoothed, the history is OCCT's
//! `Generated`, as sent. Either way the pairs are checked by the loft's rule
//! ([`History::loft_fault`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::history::{ElementFate, ElementKind, ElementRef, History, Reported};

/// Whether a loft of `sections` sections, asked `ruled` or not, is built ruled: asked so, or
/// of two sections, which OCCT rules however it's asked (docs/ports/loft.md, §2). The one
/// statement of it: the worker tells the bridge, and the core's reader, naming, and the fake
/// kernel pair and check a loft's history by it. Names are another matter: naming picks a
/// wall's and a side's name by the `ruled` the document asks (docs/design/m2.7-naming.md,
/// N14), so a smoothed square to a point keeps its smooth names though OCCT rules it.
pub fn loft_built_ruled(ruled: bool, sections: usize) -> bool {
    ruled || sections == 2
}

/// `indices`, in order, as elements of `kind` at their places from 1.
fn numbered(kind: ElementKind, indices: impl IntoIterator<Item = u32>) -> Vec<Reported> {
    (1u32..)
        .zip(indices)
        .map(|(position, index)| Reported {
            element: ElementRef { kind, index },
            position,
        })
        .collect()
}

/// For each element of a kind, the elements of the kind above it whose lists hold it: each
/// edge's faces from `face_edges`, or each vertex's edges from `edge_vertices`, each sorted.
fn holders(lists: &[Vec<u32>]) -> BTreeMap<u32, BTreeSet<u32>> {
    let mut found: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (holder, held) in (1u32..).zip(lists) {
        for &element in held {
            found.entry(element).or_default().insert(holder);
        }
    }
    found
}

/// A section element, by its section (from 0) and its number in the section (from 1).
type Source = (usize, u32);

/// `sources` in words: `section 0's Edge1, section 1's Edge3`, or `nothing`.
fn listed(kind: &str, sources: &[Source]) -> String {
    if sources.is_empty() {
        return "nothing".to_owned();
    }
    sources
        .iter()
        .map(|(k, i)| format!("section {k}'s {kind}{i}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The sections `sources` are elements of, sorted, each as often as it has one among them:
/// exactly one element of each of some sections where it equals their list.
fn sections_of(sources: &[Source]) -> Vec<usize> {
    let mut of: Vec<usize> = sources.iter().map(|&(k, _)| k).collect();
    of.sort_unstable();
    of
}

impl History {
    /// A loft's raw history, as the worker reports it, paired ([`History::paired_loft`]),
    /// checked as any history of its sections ([`History::validate`]), and checked by the
    /// loft's rule ([`History::loft_fault`]): the pairs, or what's wrong. `ruled` is what the
    /// request asked; the sections are the history's inputs, whose count the caller checks
    /// (the core's reader against the request's sections, a cached entry against its step).
    /// The core's reader runs this on every reply and keeps the raw history, so what's cached
    /// is the worker's and the pairs are always the running core's; whatever names a loft's
    /// elements pairs it again.
    pub fn checked_loft(&self, ruled: bool, closed: bool) -> Result<History, String> {
        let paired = self.paired_loft(ruled)?;
        paired.validate(paired.inputs.len())?;
        match paired.loft_fault(ruled, closed) {
            None => Ok(paired),
            Some(fault) => Err(fault),
        }
    }

    /// A loft's history paired (docs/ports/loft.md, §3), from the history the worker reports
    /// (its *raw* form), section k as input k. Built ruled ([`loft_built_ruled`], by the
    /// request's `ruled` and the history's sections, never by what's kept: a smoothed loft
    /// keeps its end sections' vertices too, and there the result's boundaries aren't OCCT's
    /// answer), the worker reports each section element the result keeps, and each section's
    /// face as the end face it became, and nothing else; paired, by the result's topology:
    ///
    /// - each kept section edge generates the faces whose edges hold it, less the faces the
    ///   sections' faces report (the end faces): its walls, one in each span it bounds;
    /// - each kept section vertex generates the edges whose vertices hold it, less the edges
    ///   any section keeps: its side edges, one in each span it's on, and a point's apex
    ///   edges too;
    ///
    /// each at its place from 1 in element order. Smoothed, the history is as sent: OCCT's
    /// own answers. What's wrong with a ruled raw form, if the core can't pair it: a section's
    /// edge or vertex that reports what it became, which the core reads from the result, or a
    /// result element two section elements keep. That the pairs keep the loft's rule is
    /// [`History::loft_fault`]'s to say.
    pub fn paired_loft(&self, ruled: bool) -> Result<History, String> {
        if !loft_built_ruled(ruled, self.inputs.len()) {
            return Ok(self.clone());
        }
        let mut ends = BTreeSet::new();
        let mut kept_edges = BTreeSet::new();
        for (k, input) in self.inputs.iter().enumerate() {
            for fate in &input.faces {
                ends.extend(fate.kept);
                ends.extend(
                    fate.modified
                        .iter()
                        .chain(&fate.generated)
                        .filter(|r| r.element.kind == ElementKind::Face)
                        .map(|r| r.element.index),
                );
            }
            for (kind, fates) in [("Edge", &input.edges), ("Vertex", &input.vertices)] {
                if let Some(i) = fates
                    .iter()
                    .position(|f| !f.modified.is_empty() || !f.generated.is_empty())
                {
                    return Err(format!(
                        "section {k}'s {kind}{} reports what it became, which the core reads from a ruled loft's result",
                        i + 1
                    ));
                }
            }
            kept_edges.extend(input.edges.iter().filter_map(|f| f.kept));
        }
        // No element kept twice, so no wall or side is paired more than once for each section
        // element that bounds it: the pairs are bounded by the topology's lists.
        self.loft_keepers()?;
        let edge_faces = holders(&self.topology.face_edges);
        let vertex_edges = holders(&self.topology.edge_vertices);
        let held = |by: &BTreeMap<u32, BTreeSet<u32>>, element: u32, less: &BTreeSet<u32>| {
            by.get(&element)
                .into_iter()
                .flatten()
                .copied()
                .filter(|holder| !less.contains(holder))
                .collect::<Vec<u32>>()
        };
        let mut paired = self.clone();
        for input in &mut paired.inputs {
            for fate in &mut input.edges {
                if let Some(edge) = fate.kept {
                    fate.generated = numbered(ElementKind::Face, held(&edge_faces, edge, &ends));
                }
            }
            for fate in &mut input.vertices {
                if let Some(vertex) = fate.kept {
                    fate.generated =
                        numbered(ElementKind::Edge, held(&vertex_edges, vertex, &kept_edges));
                }
            }
        }
        Ok(paired)
    }

    /// Each result edge and vertex a section keeps, and which section's element keeps it; or
    /// the first kept by two section elements, which no loft's history has. [`History::paired_loft`]
    /// asks it before pairing, so each kept element is paired once and the pairs are bounded
    /// by the topology's lists, however many section elements a reply says keep one element.
    fn loft_keepers(&self) -> Result<[BTreeMap<u32, Source>; 2], String> {
        let mut keepers: [BTreeMap<u32, Source>; 2] = [BTreeMap::new(), BTreeMap::new()];
        for (k, input) in self.inputs.iter().enumerate() {
            for ((word, fates), kept_by) in [("Edge", &input.edges), ("Vertex", &input.vertices)]
                .into_iter()
                .zip(keepers.iter_mut())
            {
                for (i, fate) in (1u32..).zip(fates.iter()) {
                    let Some(kept) = fate.kept else { continue };
                    if let Some(&(j, l)) = kept_by.get(&kept) {
                        return Err(format!(
                            "{word}{kept} is kept by both section {j}'s {word}{l} and section {k}'s {word}{i}"
                        ));
                    }
                    kept_by.insert(kept, (k, i));
                }
            }
        }
        Ok(keepers)
    }

    /// What's wrong with a loft's paired history ([`History::paired_loft`]), if anything, for
    /// a loft asked `ruled` and `closed`, its sections the history's inputs, as
    /// docs/ports/loft.md, §3 and §7 (*As built*), have it. It has two sections or more, each
    /// a face (one face, its loops' edges and vertices) or a point (one vertex), a point only
    /// first or last, never in a closed loft, and not every section one, as
    /// [`check_loft`](crate::check_loft) asks of a request; no section element is modified but an open loft's first face, which is
    /// modified into one face, the first end face, and generates nothing; its last face
    /// generates one face, the last end face; no other face reports anything, and no
    /// section's face is kept. A face's edges generate
    /// faces only, and its vertices edges only. The result is one solid, with no whole-shape
    /// ends, and every vertex is kept by one section element.
    ///
    /// Built ruled ([`loft_built_ruled`]): every section edge and vertex is kept, each as its
    /// own element; every face but the end faces is a wall, generated by exactly one edge of
    /// each face section of one span (sections k and k + 1, or, closed, the last and the
    /// first); every edge no section keeps is a side, generated by exactly one vertex of each
    /// section of one span, or, with both its ends at a point section's point, generated by
    /// that point alone.
    ///
    /// Smoothed (OCCT's answers, as the real kernel gives them): no section edge is kept, and
    /// each generates one face, its column's wall; each face section's vertex generates one
    /// edge, its column's side; an end section's vertices (a point's too) are kept, and a
    /// middle section's not; every face but the end faces is a wall, generated by exactly one
    /// edge of each face section; every edge any vertex generates is a side, generated by
    /// exactly one vertex of each section, a point's among them (a point generates its side
    /// edges, never its apex edges, which nothing reports, nor the end loops' rebuilt edges).
    pub fn loft_fault(&self, ruled: bool, closed: bool) -> Option<String> {
        let n = self.inputs.len();
        let built_ruled = loft_built_ruled(ruled, n);
        if n < 2 {
            return Some(format!(
                "the loft's history has {n} sections, not two or more"
            ));
        }
        if !self.ends.start.is_empty() || !self.ends.end.is_empty() {
            return Some(
                "the loft reports whole-shape ends, but a loft's end faces are its sections' faces'"
                    .to_owned(),
            );
        }
        if self.result.solids != 1 {
            return Some(format!(
                "the loft's result has {} solids, not one",
                self.result.solids
            ));
        }
        let point = |k: usize| self.inputs.get(k).is_some_and(|s| s.faces.is_empty());
        for (k, input) in self.inputs.iter().enumerate() {
            let (f, e, v) = (input.faces.len(), input.edges.len(), input.vertices.len());
            let shaped = if f == 0 {
                e == 0 && v == 1
            } else {
                f == 1 && e > 0 && v > 0
            };
            if !shaped {
                return Some(format!(
                    "section {k} has {f} faces, {e} edges, and {v} vertices, neither one face's nor a point's"
                ));
            }
        }
        if let Some(k) = (1..n - 1).find(|&k| point(k)) {
            return Some(format!(
                "section {k} is a point, but only a loft's first or last section may be"
            ));
        }
        if let Some(k) = (0..n).find(|&k| closed && point(k)) {
            return Some(format!(
                "section {k} is a point, but a closed loft's sections are faces"
            ));
        }
        if (0..n).all(point) {
            return Some("every section is a point, but a loft has a face among them".to_owned());
        }
        // Each section's face: the ends it reports.
        let mut first_end = None;
        let mut last_end = None;
        for (k, input) in self.inputs.iter().enumerate() {
            let Some(face) = input.faces.first() else {
                continue;
            };
            if let Some(kept) = face.kept {
                return Some(format!(
                    "section {k}'s face is kept as Face{kept}, which no loft's is"
                ));
            }
            if let Some(r) = face
                .generated
                .iter()
                .find(|r| r.element.kind != ElementKind::Face)
            {
                return Some(format!(
                    "section {k}'s face generates {}, not a face",
                    r.element
                ));
            }
            let first = !closed && k == 0;
            let last = !closed && k + 1 == n;
            let (m, g) = (face.modified.len(), face.generated.len());
            if (m, g) != (usize::from(first), usize::from(last)) {
                let want = match (first, last) {
                    (true, false) => "modified into the first end face alone",
                    (false, true) => "generating the last end face alone",
                    _ => {
                        "nothing, as only an open loft's first and last sections report an end face"
                    }
                };
                return Some(format!(
                    "section {k}'s face is modified into {m} faces and generates {g}, not {want}"
                ));
            }
            if first {
                first_end = face.modified.first().map(|r| r.element.index);
            }
            if last {
                last_end = face.generated.first().map(|r| r.element.index);
            }
        }
        if let (Some(a), Some(b)) = (first_end, last_end)
            && a == b
        {
            return Some(format!("Face{a} is both end faces"));
        }
        let ends: BTreeSet<u32> = first_end.into_iter().chain(last_end).collect();
        // Each section's edges and vertices.
        for (k, input) in self.inputs.iter().enumerate() {
            let end_section = k == 0 || k + 1 == n;
            for (word, fates, generates) in [
                ("Edge", &input.edges, ElementKind::Face),
                ("Vertex", &input.vertices, ElementKind::Edge),
            ] {
                for (i, fate) in (1u32..).zip(fates.iter()) {
                    let what = format!("section {k}'s {word}{i}");
                    if !fate.modified.is_empty() {
                        return Some(format!("{what} is modified, which no loft's is"));
                    }
                    if let Some(r) = fate.generated.iter().find(|r| r.element.kind != generates) {
                        return Some(format!(
                            "{what} generates {}, not {}",
                            r.element,
                            generates.a_word()
                        ));
                    }
                    if let Some(fault) =
                        element_fault(built_ruled, &what, generates, fate, point(k), end_section)
                    {
                        return Some(fault);
                    }
                }
            }
        }
        let [kept_edges, kept_vertices] = match self.loft_keepers() {
            Ok(keepers) => keepers,
            Err(fault) => return Some(fault),
        };
        if let Some(v) = (1..=self.result.vertices).find(|v| !kept_vertices.contains_key(v)) {
            return Some(format!("Vertex{v} is kept by no section's vertex"));
        }
        // What generates each result face and edge.
        let mut generators: [BTreeMap<u32, Vec<Source>>; 2] = [BTreeMap::new(), BTreeMap::new()];
        for (k, input) in self.inputs.iter().enumerate() {
            for (fates, by) in [&input.edges, &input.vertices]
                .into_iter()
                .zip(generators.iter_mut())
            {
                for (i, fate) in (1u32..).zip(fates.iter()) {
                    for r in &fate.generated {
                        by.entry(r.element.index).or_default().push((k, i));
                    }
                }
            }
        }
        let [face_sources, edge_sources] = generators;
        let none: Vec<Source> = Vec::new();
        // The sections of each span (smoothed, the one row through every section), and their
        // face sections: each a set, looked up by the sorted sections of what generates an
        // element, so a thousand spans cost no more than one.
        let spans: BTreeSet<Vec<usize>> = if built_ruled {
            let mut spans: BTreeSet<Vec<usize>> = (1..n).map(|k| vec![k - 1, k]).collect();
            if closed && n > 2 {
                spans.insert(vec![0, n - 1]);
            }
            spans
        } else {
            BTreeSet::from([(0..n).collect()])
        };
        let faced_spans: BTreeSet<Vec<usize>> = spans
            .iter()
            .map(|span| span.iter().copied().filter(|&k| !point(k)).collect())
            .collect();
        for f in 1..=self.result.faces {
            let sources = face_sources.get(&f).unwrap_or(&none);
            if ends.contains(&f) {
                if let Some(&(k, i)) = sources.first() {
                    return Some(format!(
                        "Face{f} is an end face, but section {k}'s Edge{i} generates it"
                    ));
                }
                continue;
            }
            if !faced_spans.contains(&sections_of(sources)) {
                return Some(format!(
                    "Face{f} is generated by {}, not by one edge of each face section{}",
                    listed("Edge", sources),
                    if built_ruled { " of one span" } else { "" }
                ));
            }
        }
        // A point section's kept vertex: its apex.
        let apexes: BTreeMap<u32, usize> = self
            .inputs
            .iter()
            .enumerate()
            .filter(|&(k, _)| point(k))
            .filter_map(|(k, input)| Some((input.vertices.first()?.kept?, k)))
            .collect();
        if !built_ruled {
            // Smoothed, no section edge is kept (each was judged above), and an edge no vertex
            // generates (a rebuilt end loop's, an apex edge) is no side: only what the
            // vertices generate is looked at.
            for (e, sources) in &edge_sources {
                if !spans.contains(&sections_of(sources)) {
                    return Some(format!(
                        "Edge{e} is generated by {}, not by one vertex of each section",
                        listed("Vertex", sources)
                    ));
                }
            }
            return None;
        }
        for e in 1..=self.result.edges {
            let sources = edge_sources.get(&e).unwrap_or(&none);
            if let Some(&(k, i)) = kept_edges.get(&e) {
                if let Some(&(j, l)) = sources.first() {
                    return Some(format!(
                        "Edge{e} is section {k}'s Edge{i}, but section {j}'s Vertex{l} generates it too"
                    ));
                }
                continue;
            }
            let ends_at: BTreeSet<u32> = (e as usize)
                .checked_sub(1)
                .and_then(|at| self.topology.edge_vertices.get(at))
                .into_iter()
                .flatten()
                .copied()
                .collect();
            let apex = match ends_at.iter().collect::<Vec<_>>().as_slice() {
                [only] => apexes.get(only).copied(),
                _ => None,
            };
            if let Some(k) = apex {
                if sources.as_slice() != [(k, 1)] {
                    return Some(format!(
                        "Edge{e} has both ends at section {k}'s point, but is generated by {}, not by the point alone",
                        listed("Vertex", sources)
                    ));
                }
                continue;
            }
            if !spans.contains(&sections_of(sources)) {
                return Some(format!(
                    "Edge{e} is generated by {}, not by one vertex of each section of one span",
                    listed("Vertex", sources)
                ));
            }
        }
        None
    }
}

/// What's wrong with section element `what`'s fate (an edge, generating faces, or a vertex,
/// generating edges), by the rule of its loft, built ruled or smoothed, for a point section
/// or not, an end section or not; nothing for an element the rule asks nothing more of here.
fn element_fault(
    built_ruled: bool,
    what: &str,
    generates: ElementKind,
    fate: &ElementFate,
    point: bool,
    end_section: bool,
) -> Option<String> {
    let edge = generates == ElementKind::Face;
    if built_ruled {
        return fate.kept.is_none().then(|| {
            format!(
                "{what} isn't kept, but a ruled loft keeps every section's {}",
                if edge { "edges" } else { "vertices" }
            )
        });
    }
    if edge && let Some(kept) = fate.kept {
        return Some(format!(
            "{what} is kept as Edge{kept}, but a smoothed loft rebuilds every section's edges"
        ));
    }
    if !point && fate.generated.len() != 1 {
        return Some(format!(
            "{what} generates {} {}, not its column's one {}",
            fate.generated.len(),
            generates.plural(),
            if edge { "wall" } else { "side edge" }
        ));
    }
    if !edge {
        match (fate.kept, end_section) {
            (None, true) => {
                return Some(format!(
                    "{what} isn't kept, but an end section's vertices are"
                ));
            }
            (Some(kept), false) => {
                return Some(format!(
                    "{what} is kept as Vertex{kept}, but a smoothed loft's middle sections keep nothing"
                ));
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{ElementCounts, Ends, InputHistory, Topology};

    fn at(kind: ElementKind, list: &[u32]) -> Vec<Reported> {
        numbered(kind, list.iter().copied())
    }

    fn fate(kept: Option<u32>, generated: Vec<Reported>) -> ElementFate {
        ElementFate {
            kept,
            modified: Vec::new(),
            generated,
        }
    }

    /// A square section's history: its face's fate, then its four edges' and vertices'.
    fn square(
        face: ElementFate,
        edges: [(Option<u32>, &[u32]); 4],
        vertices: [(Option<u32>, &[u32]); 4],
    ) -> InputHistory {
        InputHistory {
            faces: vec![face],
            edges: edges
                .iter()
                .map(|&(kept, walls)| fate(kept, at(ElementKind::Face, walls)))
                .collect(),
            vertices: vertices
                .iter()
                .map(|&(kept, sides)| fate(kept, at(ElementKind::Edge, sides)))
                .collect(),
        }
    }

    fn first() -> ElementFate {
        ElementFate {
            modified: at(ElementKind::Face, &[1]),
            ..ElementFate::default()
        }
    }

    fn last() -> ElementFate {
        fate(None, at(ElementKind::Face, &[6]))
    }

    /// A box-like loft of two squares, by hand: faces the bottom 1, the walls 2–5 (wall c
    /// on side c), the top 6; edges the bottom's 1–4, the top's 5–8, the sides 9–12 (side c
    /// from corner c); vertices the bottom's 1–4 and the top's 5–8.
    fn box_topology() -> Topology {
        let next = |c: u32| (c + 1) % 4;
        let mut face_edges = vec![vec![1, 2, 3, 4]];
        face_edges.extend((0..4).map(|c| vec![c + 1, 9 + next(c), 5 + c, 9 + c]));
        face_edges.push(vec![5, 6, 7, 8]);
        let mut edge_vertices: Vec<Vec<u32>> = (0..4).map(|c| vec![c + 1, next(c) + 1]).collect();
        edge_vertices.extend((0..4).map(|c| vec![5 + c, 5 + next(c)]));
        edge_vertices.extend((0..4).map(|c| vec![c + 1, 5 + c]));
        let outer_edges = face_edges
            .iter()
            .map(|edges| {
                let mut sorted = edges.clone();
                sorted.sort_unstable();
                sorted
            })
            .collect();
        Topology {
            face_edges,
            outer_edges,
            edge_vertices,
            solid_faces: vec![(1..=6).collect()],
        }
    }

    fn history(inputs: Vec<InputHistory>, topology: Topology, counts: [u32; 3]) -> History {
        History {
            inputs,
            result: ElementCounts {
                faces: counts[0],
                edges: counts[1],
                vertices: counts[2],
                solids: 1,
            },
            ends: Ends::default(),
            topology,
            cells: Vec::new(),
        }
    }

    const NOTHING: &[u32] = &[];

    /// Two squares ruled, as the worker reports them: each edge and vertex kept, nothing more.
    fn two_squares_raw() -> History {
        history(
            vec![
                square(
                    first(),
                    [
                        (Some(1), NOTHING),
                        (Some(2), NOTHING),
                        (Some(3), NOTHING),
                        (Some(4), NOTHING),
                    ],
                    [
                        (Some(1), NOTHING),
                        (Some(2), NOTHING),
                        (Some(3), NOTHING),
                        (Some(4), NOTHING),
                    ],
                ),
                square(
                    last(),
                    [
                        (Some(5), NOTHING),
                        (Some(6), NOTHING),
                        (Some(7), NOTHING),
                        (Some(8), NOTHING),
                    ],
                    [
                        (Some(5), NOTHING),
                        (Some(6), NOTHING),
                        (Some(7), NOTHING),
                        (Some(8), NOTHING),
                    ],
                ),
            ],
            box_topology(),
            [6, 12, 8],
        )
    }

    /// The same, paired by hand: edge c of each square generates wall 2 + c, and vertex c
    /// side 9 + c.
    fn two_squares() -> History {
        history(
            vec![
                square(
                    first(),
                    [
                        (Some(1), &[2]),
                        (Some(2), &[3]),
                        (Some(3), &[4]),
                        (Some(4), &[5]),
                    ],
                    [
                        (Some(1), &[9]),
                        (Some(2), &[10]),
                        (Some(3), &[11]),
                        (Some(4), &[12]),
                    ],
                ),
                square(
                    last(),
                    [
                        (Some(5), &[2]),
                        (Some(6), &[3]),
                        (Some(7), &[4]),
                        (Some(8), &[5]),
                    ],
                    [
                        (Some(5), &[9]),
                        (Some(6), &[10]),
                        (Some(7), &[11]),
                        (Some(8), &[12]),
                    ],
                ),
            ],
            box_topology(),
            [6, 12, 8],
        )
    }

    /// Three squares smoothed, as the real kernel reports them (docs/ports/loft.md, §7): the
    /// box's numbering, every section's edge c generating wall 2 + c and its vertex c side
    /// 9 + c, no edge kept, the end sections' vertices kept and the middle's not.
    fn three_smoothed() -> History {
        let walls: [(Option<u32>, &[u32]); 4] =
            [(None, &[2]), (None, &[3]), (None, &[4]), (None, &[5])];
        history(
            vec![
                square(
                    first(),
                    walls,
                    [
                        (Some(1), &[9]),
                        (Some(2), &[10]),
                        (Some(3), &[11]),
                        (Some(4), &[12]),
                    ],
                ),
                square(
                    ElementFate::default(),
                    walls,
                    [(None, &[9]), (None, &[10]), (None, &[11]), (None, &[12])],
                ),
                square(
                    last(),
                    walls,
                    [
                        (Some(5), &[9]),
                        (Some(6), &[10]),
                        (Some(7), &[11]),
                        (Some(8), &[12]),
                    ],
                ),
            ],
            box_topology(),
            [6, 12, 8],
        )
    }

    /// A cone, a circle to a point above it, ruled, by hand: faces the base 1 and the wall
    /// 2; edges the circle 1, the seam 2, and the apex edge 3; vertices the circle's 1 and the
    /// point 2.
    fn cone_topology() -> Topology {
        Topology {
            face_edges: vec![vec![1], vec![1, 2, 3]],
            outer_edges: vec![vec![1], vec![1, 2, 3]],
            edge_vertices: vec![vec![1], vec![1, 2], vec![2]],
            solid_faces: vec![vec![1, 2]],
        }
    }

    fn cone(point: &[u32]) -> History {
        let circle = InputHistory {
            faces: vec![first()],
            edges: vec![fate(Some(1), at(ElementKind::Face, &[2]))],
            vertices: vec![fate(Some(1), at(ElementKind::Edge, &[2]))],
        };
        let apex = InputHistory {
            faces: Vec::new(),
            edges: Vec::new(),
            vertices: vec![fate(Some(2), at(ElementKind::Edge, point))],
        };
        history(vec![circle, apex], cone_topology(), [2, 3, 2])
    }

    #[test]
    fn loft_built_ruled_is_asked_so_or_two_sections() {
        assert!(loft_built_ruled(true, 3));
        assert!(loft_built_ruled(false, 2));
        assert!(!loft_built_ruled(false, 3));
        assert!(!loft_built_ruled(false, 1000));
    }

    #[test]
    fn a_ruled_raw_history_is_paired_by_what_each_kept_element_bounds() {
        // Ruled, or two sections asked smoothed: the box's walls and sides by hand.
        for ruled in [true, false] {
            assert_eq!(two_squares_raw().paired_loft(ruled), Ok(two_squares()));
            assert_eq!(
                two_squares_raw().checked_loft(ruled, false),
                Ok(two_squares())
            );
        }
        // A cone: the circle's edge its wall, not the base it also bounds; its vertex the
        // seam, not the circle it's on; the point the seam and its apex edge.
        let mut raw = cone(NOTHING);
        raw.inputs[0].edges[0].generated.clear();
        raw.inputs[0].vertices[0].generated.clear();
        assert_eq!(raw.checked_loft(true, false), Ok(cone(&[2, 3])));
    }

    #[test]
    fn a_smoothed_history_is_as_sent_though_it_keeps_vertices() {
        // Keyed by how it's built, never by what's kept: a smoothed loft's end vertices are
        // kept, and there the result's boundaries aren't OCCT's answer. Asked smoothed, three
        // sections are paired as sent; the same history taken as ruled is paired by
        // boundaries and fails, as its edges report what they generated.
        let smoothed = three_smoothed();
        assert_eq!(smoothed.paired_loft(false), Ok(smoothed.clone()));
        assert_eq!(smoothed.checked_loft(false, false), Ok(smoothed.clone()));
        assert_eq!(
            smoothed.paired_loft(true),
            Err(
                "section 0's Edge1 reports what it became, which the core reads from a ruled loft's result"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_ruled_raw_history_that_reports_what_an_edge_or_vertex_became_cant_be_paired() {
        let mut raw = two_squares_raw();
        raw.inputs[1].vertices[2].generated = at(ElementKind::Edge, &[11]);
        assert_eq!(
            raw.checked_loft(true, false),
            Err(
                "section 1's Vertex3 reports what it became, which the core reads from a ruled loft's result"
                    .to_owned()
            )
        );
        let mut raw = two_squares_raw();
        raw.inputs[0].edges[3].modified = at(ElementKind::Edge, &[4]);
        assert_eq!(
            raw.paired_loft(false),
            Err(
                "section 0's Edge4 reports what it became, which the core reads from a ruled loft's result"
                    .to_owned()
            )
        );
        // Paired, then validated: a kept number the result hasn't.
        let mut raw = two_squares_raw();
        raw.inputs[0].edges[0].kept = Some(99);
        assert_eq!(
            raw.checked_loft(true, false),
            Err("input 1 Edge1 is kept as Edge99, which the result doesn't have".to_owned())
        );
    }

    #[test]
    fn each_sound_history_keeps_the_lofts_rule() {
        assert_eq!(two_squares().loft_fault(true, false), None);
        assert_eq!(two_squares().loft_fault(false, false), None);
        assert_eq!(three_smoothed().loft_fault(false, false), None);
        assert_eq!(cone(&[2, 3]).loft_fault(true, false), None);
    }

    /// `history` tampered by `change`, and its fault, for a loft asked `ruled`.
    fn fault(history: History, ruled: bool, change: impl FnOnce(&mut History)) -> String {
        let mut history = history;
        change(&mut history);
        history.loft_fault(ruled, false).unwrap_or_default()
    }

    #[test]
    fn each_clause_of_the_lofts_rule_names_what_breaks_it() {
        let face = ElementKind::Face;
        let edge = ElementKind::Edge;
        type Tamper = Box<dyn FnOnce(&mut History)>;
        let cases: Vec<(&str, History, bool, Tamper)> = vec![
            (
                "the loft reports whole-shape ends, but a loft's end faces are its sections' faces'",
                two_squares(),
                true,
                Box::new(|h| h.ends.start = vec![1]),
            ),
            (
                "the loft's result has 2 solids, not one",
                two_squares(),
                true,
                Box::new(|h| h.result.solids = 2),
            ),
            (
                "section 1 has 0 faces, 1 edges, and 1 vertices, neither one face's nor a point's",
                cone(&[2, 3]),
                true,
                Box::new(|h| h.inputs[1].edges.push(ElementFate::default())),
            ),
            (
                "section 0 has 2 faces, 4 edges, and 4 vertices, neither one face's nor a point's",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].faces.push(ElementFate::default())),
            ),
            (
                "section 0 has 1 faces, 4 edges, and 0 vertices, neither one face's nor a point's",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].vertices.clear()),
            ),
            (
                "section 0 has 1 faces, 0 edges, and 4 vertices, neither one face's nor a point's",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].edges.clear()),
            ),
            (
                "section 1 is a point, but only a loft's first or last section may be",
                three_smoothed(),
                false,
                Box::new(|h| {
                    let middle = &mut h.inputs[1];
                    middle.faces.clear();
                    middle.edges.clear();
                    middle.vertices.truncate(1);
                }),
            ),
            (
                "every section is a point, but a loft has a face among them",
                two_squares(),
                true,
                Box::new(|h| {
                    for (k, section) in h.inputs.iter_mut().enumerate() {
                        section.faces.clear();
                        section.edges.clear();
                        section.vertices = vec![fate(Some(k as u32 + 1), Vec::new())];
                    }
                }),
            ),
            (
                "section 0's face is kept as Face1, which no loft's is",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].faces[0].kept = Some(1)),
            ),
            (
                "section 1's face generates Solid1, not a face",
                two_squares(),
                true,
                Box::new(move |h| {
                    h.inputs[1].faces[0].generated = vec![Reported {
                        element: ElementRef {
                            kind: ElementKind::Solid,
                            index: 1,
                        },
                        position: 1,
                    }];
                }),
            ),
            (
                "section 0's face is modified into 0 faces and generates 0, not modified into the first end face alone",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].faces[0].modified.clear()),
            ),
            (
                "section 1's face is modified into 0 faces and generates 2, not generating the last end face alone",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[1].faces[0].generated = at(face, &[1, 6])),
            ),
            (
                "section 1's face is modified into 0 faces and generates 1, not nothing, as only an open loft's first and last sections report an end face",
                three_smoothed(),
                false,
                Box::new(move |h| h.inputs[1].faces[0].generated = at(face, &[6])),
            ),
            (
                "Face1 is both end faces",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[1].faces[0].generated = at(face, &[1])),
            ),
            (
                "section 0's Edge1 is modified, which no loft's is",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[0].edges[0].modified = at(edge, &[1])),
            ),
            (
                "section 0's Edge2 generates Edge9, not a face",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[0].edges[1].generated = at(edge, &[9])),
            ),
            (
                "section 1's Vertex1 generates Face2, not an edge",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[1].vertices[0].generated = at(face, &[2])),
            ),
            (
                "section 1's Edge3 isn't kept, but a ruled loft keeps every section's edges",
                two_squares(),
                true,
                Box::new(|h| h.inputs[1].edges[2].kept = None),
            ),
            (
                "section 0's Vertex4 isn't kept, but a ruled loft keeps every section's vertices",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].vertices[3].kept = None),
            ),
            (
                "section 2's Edge1 is kept as Edge5, but a smoothed loft rebuilds every section's edges",
                three_smoothed(),
                false,
                Box::new(|h| h.inputs[2].edges[0].kept = Some(5)),
            ),
            (
                "section 1's Edge2 generates 2 faces, not its column's one wall",
                three_smoothed(),
                false,
                Box::new(move |h| h.inputs[1].edges[1].generated = at(face, &[3, 4])),
            ),
            (
                "section 0's Vertex3 generates 0 edges, not its column's one side edge",
                three_smoothed(),
                false,
                Box::new(|h| h.inputs[0].vertices[2].generated.clear()),
            ),
            (
                "section 2's Vertex1 isn't kept, but an end section's vertices are",
                three_smoothed(),
                false,
                Box::new(|h| h.inputs[2].vertices[0].kept = None),
            ),
            (
                "section 1's Vertex2 is kept as Vertex2, but a smoothed loft's middle sections keep nothing",
                three_smoothed(),
                false,
                Box::new(|h| h.inputs[1].vertices[1].kept = Some(2)),
            ),
            (
                "Edge1 is kept by both section 0's Edge1 and section 1's Edge2",
                two_squares(),
                true,
                Box::new(|h| h.inputs[1].edges[1].kept = Some(1)),
            ),
            (
                "Vertex5 is kept by both section 0's Vertex1 and section 1's Vertex1",
                two_squares(),
                true,
                Box::new(|h| h.inputs[0].vertices[0].kept = Some(5)),
            ),
            (
                "Vertex9 is kept by no section's vertex",
                two_squares(),
                true,
                Box::new(|h| h.result.vertices = 9),
            ),
            (
                "Face6 is an end face, but section 1's Edge1 generates it",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[1].edges[0].generated = at(face, &[2, 6])),
            ),
            (
                "Face3 is generated by section 0's Edge2, not by one edge of each face section of one span",
                two_squares(),
                true,
                Box::new(|h| h.inputs[1].edges[1].generated.clear()),
            ),
            (
                "Face7 is generated by nothing, not by one edge of each face section of one span",
                two_squares(),
                true,
                Box::new(|h| h.result.faces = 7),
            ),
            (
                "Face2 is generated by section 0's Edge1, section 2's Edge1, not by one edge of each face section",
                three_smoothed(),
                false,
                Box::new(move |h| h.inputs[1].edges[0].generated = at(face, &[3])),
            ),
            (
                "Edge1 is section 0's Edge1, but section 0's Vertex1 generates it too",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[0].vertices[0].generated = at(edge, &[1, 9])),
            ),
            (
                "Edge3 has both ends at section 1's point, but is generated by nothing, not by the point alone",
                cone(&[2]),
                true,
                Box::new(|_| {}),
            ),
            (
                "Edge3 has both ends at section 1's point, but is generated by section 0's Vertex1, section 1's Vertex1, not by the point alone",
                cone(&[2, 3]),
                true,
                Box::new(move |h| h.inputs[0].vertices[0].generated = at(edge, &[2, 3])),
            ),
            (
                "Edge9 is generated by section 0's Vertex1, not by one vertex of each section of one span",
                two_squares(),
                true,
                Box::new(move |h| h.inputs[1].vertices[0].generated = at(edge, &[10])),
            ),
            (
                "Edge9 is generated by section 0's Vertex1, section 2's Vertex1, not by one vertex of each section",
                three_smoothed(),
                false,
                Box::new(move |h| h.inputs[1].vertices[0].generated = at(edge, &[10])),
            ),
        ];
        for (want, history, ruled, change) in cases {
            assert_eq!(fault(history, ruled, change), want);
        }
    }
}
