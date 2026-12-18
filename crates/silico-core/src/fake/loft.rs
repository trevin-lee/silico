//! The fake kernel's loft (docs/ports/loft.md, §7): how its result numbers its elements, what
//! bounds what, each section's history, and the fake's measures, from its sections as the core
//! sends them (faces as `make_faces` makes one region, or points).
//!
//! The result, as the real kernel's rule has it (`check-loft-hand.py`'s `hand_counts`): a
//! ruled loft (or one of two sections, which OCCT rules however asked) has a wall for each
//! column in each span and every face section's loop; a smoothed one a wall for each column
//! and only its end sections' loops. Each column is a side edge in each span (or one through
//! a smoothed loft), each end face section an end face (none when closed), each point a
//! vertex, and a point meets each wall at a degenerate edge of its own, OCCT's edge at a
//! cone's apex: in a smoothed loft at every column, in a ruled one only where the next
//! section's piece in that column is curved (a circle, or an arc of one cut), a ruled
//! pyramid's flat walls meeting at the point alone.
//!
//! Numbered: the first end face, the walls span by span (each span's outer columns, then its
//! hole's), the last end face; the loops' edges section by section (outer, then hole), then
//! the side edges span by span, then the apex edges; the loops' vertices, then the points'.

use silico_protocol::{Curve, FaceFacts, LoopFacts, area_and_perimeter, vec3};

use super::{
    ElementCounts, ElementFate, ElementRef, FaceRegions, FacesLayout, InputHistory, Measured,
    Reported, Topology,
};

/// One of a loft's sections, as the fake holds it.
#[derive(Clone, Copy)]
pub(super) enum Section<'a> {
    Face(&'a FaceRegions),
    Point([f64; 3]),
}

/// What the bridge would measure of a section's faces ([`FaceFacts`]), from its regions: one
/// face for each region, and, for one, its loops' edges, each a curve, none at fault.
pub(super) fn facts(regions: &FaceRegions) -> FaceFacts {
    let one = regions.regions.len() == 1;
    let loops = if one {
        regions.regions[0]
            .loops()
            .map(|curves| LoopFacts {
                edges: number(curves.len()),
                problem: None,
            })
            .collect()
    } else {
        Vec::new()
    };
    FaceFacts {
        faces: number(regions.regions.len()),
        other: !one,
        loops,
    }
}

fn number(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A loft's result, as the fake makes it, of sections the request's rules accept
/// (`check_loft`, `loft_sections_refusal`).
pub(super) struct Lofted {
    pub counts: ElementCounts,
    pub topology: Topology,
    /// Each section's history, in order.
    pub inputs: Vec<InputHistory>,
}

/// How a loft's sections lie, and how the result numbers what they make.
struct Numbers {
    n: usize,
    ruled: bool,
    closed: bool,
    /// The outer loop's edges, and the hole's (0 for none): a column each.
    outer: u32,
    hole: u32,
    /// The sections whose loops are the result's, in order, and the points.
    looped: Vec<usize>,
    points: Vec<usize>,
    first_end: Option<u32>,
    last_end: Option<u32>,
    /// Each point's columns that have an apex edge (see the module's note), by the point's
    /// place among the points, in the order the apex edges are numbered.
    apexed: Vec<(u32, u32)>,
    /// Where the walls, side edges, apex edges, and points' vertices start, less one.
    walls: u32,
    sides: u32,
    apexes: u32,
    point_vertices: u32,
    counts: ElementCounts,
}

impl Numbers {
    fn of(sections: &[Section], ruled: bool, closed: bool) -> Self {
        let n = sections.len();
        let ruled = silico_protocol::loft_built_ruled(ruled, n);
        let face = |k: usize| matches!(sections.get(k), Some(Section::Face(_)));
        let (mut outer, mut hole) = (0, 0);
        if let Some(Section::Face(regions)) =
            sections.iter().find(|s| matches!(s, Section::Face(_)))
            && let Some(region) = regions.regions.first()
        {
            outer = number(region.outer.len());
            hole = region.holes.first().map_or(0, |h| number(h.len()));
        }
        let looped: Vec<usize> = (0..n)
            .filter(|&k| face(k) && (ruled || k == 0 || k + 1 == n))
            .collect();
        let points: Vec<usize> = (0..n).filter(|&k| !face(k)).collect();
        let columns = outer + hole;
        let spans = number(if closed { n } else { n.saturating_sub(1) });
        let rows = if ruled { spans } else { 1 };
        let first_end = (!closed && face(0)).then_some(1);
        let walls = u32::from(first_end.is_some());
        let last_end = (!closed && face(n - 1)).then_some(walls + rows * columns + 1);
        let faces = walls + rows * columns + u32::from(last_end.is_some());
        let loops = number(looped.len()) * columns;
        let sides = loops;
        let apexes = sides + rows * columns;
        // A point's apex edge in column c: every column smoothed; ruled, where the piece
        // of the section beside the point is curved. A loft with a point has no hole (the
        // rebuild refuses one, `crate::loft_sections`), so its columns are the outer loop's.
        let curved = |k: usize, c: u32| match sections.get(k) {
            Some(Section::Face(regions)) => regions.regions.first().is_some_and(|region| {
                region
                    .outer
                    .get(c as usize)
                    .is_some_and(|curve| !matches!(curve, Curve::Line { .. }))
            }),
            _ => false,
        };
        let apexed: Vec<(u32, u32)> = points
            .iter()
            .enumerate()
            .flat_map(|(p, &k)| (0..columns).map(move |c| (p, k, c)))
            .filter(|&(_, k, c)| {
                let beside = if k == 0 { 1 } else { k.saturating_sub(1) };
                !ruled || curved(beside, c)
            })
            .map(|(p, _, c)| (number(p), c))
            .collect();
        let apex_count = number(apexed.len());
        Numbers {
            n,
            ruled,
            closed,
            outer,
            hole,
            apexed,
            counts: ElementCounts {
                solids: 1,
                faces,
                edges: apexes + apex_count,
                vertices: loops + number(points.len()),
            },
            looped,
            points,
            first_end,
            last_end,
            walls,
            sides,
            apexes,
            point_vertices: loops,
        }
    }

    fn columns(&self) -> u32 {
        self.outer + self.hole
    }

    /// The column after `c` round its loop.
    fn next(&self, c: u32) -> u32 {
        if c < self.outer {
            (c + 1) % self.outer
        } else {
            self.outer + (c - self.outer + 1) % self.hole.max(1)
        }
    }

    /// The spans (or the smoothed loft's one row) on each side of section `k`.
    fn rows_of(&self, k: usize) -> Vec<u32> {
        if !self.ruled {
            return vec![0];
        }
        let n = self.n;
        let mut rows = Vec::new();
        if k > 0 {
            rows.push(number(k - 1));
        } else if self.closed {
            rows.push(number(n - 1));
        }
        if k + 1 < n || self.closed {
            rows.push(number(k));
        }
        rows.sort_unstable();
        rows
    }

    /// The two sections a row joins: a span's, or a smoothed loft's ends.
    fn ends_of(&self, row: u32) -> (usize, usize) {
        if !self.ruled {
            return (0, self.n - 1);
        }
        let a = row as usize;
        (a, (a + 1) % self.n)
    }

    fn wall(&self, row: u32, c: u32) -> u32 {
        self.walls + row * self.columns() + c + 1
    }

    fn side(&self, row: u32, c: u32) -> u32 {
        self.sides + row * self.columns() + c + 1
    }

    fn looped_place(&self, k: usize) -> Option<u32> {
        self.looped.iter().position(|&j| j == k).map(number)
    }

    fn loop_edge(&self, k: usize, c: u32) -> Option<u32> {
        self.looped_place(k).map(|j| j * self.columns() + c + 1)
    }

    fn point_place(&self, k: usize) -> Option<u32> {
        self.points.iter().position(|&j| j == k).map(number)
    }

    /// Section `k`'s vertex in column `c`: its loop's, or its point.
    fn vertex(&self, k: usize, c: u32) -> Option<u32> {
        match self.looped_place(k) {
            Some(j) => Some(j * self.columns() + c + 1),
            None => self.point_place(k).map(|p| self.point_vertices + p + 1),
        }
    }

    /// The apex edge of the point section `k` in column `c`, if it has one.
    fn apex(&self, k: usize, c: u32) -> Option<u32> {
        let p = self.point_place(k)?;
        let at = self.apexed.iter().position(|&a| a == (p, c))?;
        Some(self.apexes + number(at) + 1)
    }
}

/// `list` sorted, each once.
fn set(mut list: Vec<u32>) -> Vec<u32> {
    list.sort_unstable();
    list.dedup();
    list
}

/// `list` in order, each once, where it first comes.
fn once(list: impl IntoIterator<Item = Option<u32>>) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for item in list.into_iter().flatten() {
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn reported(kind: fn(u32) -> ElementRef, list: &[u32]) -> Vec<Reported> {
    (1u32..)
        .zip(list)
        .map(|(position, &index)| Reported {
            element: kind(index),
            position,
        })
        .collect()
}

/// The fake's loft of `sections`, which the request's rules accept.
pub(super) fn lofted(sections: &[Section], ruled: bool, closed: bool) -> Lofted {
    let at = Numbers::of(sections, ruled, closed);
    let columns = at.columns();
    let rows = if at.ruled {
        number(if closed { at.n } else { at.n - 1 })
    } else {
        1
    };
    let mut topology = Topology::default();
    // Faces: the first end, the walls, the last end.
    let end_edges = |k: usize| {
        let all: Vec<u32> = (0..columns).filter_map(|c| at.loop_edge(k, c)).collect();
        let outer = set((0..at.outer).filter_map(|c| at.loop_edge(k, c)).collect());
        (all, outer)
    };
    if at.first_end.is_some() {
        let (all, outer) = end_edges(0);
        topology.face_edges.push(all);
        topology.outer_edges.push(outer);
    }
    for row in 0..rows {
        let (a, b) = at.ends_of(row);
        for c in 0..columns {
            let edges = once([
                at.loop_edge(a, c),
                Some(at.side(row, at.next(c))),
                at.loop_edge(b, c),
                Some(at.side(row, c)),
                at.apex(a, c),
                at.apex(b, c),
            ]);
            topology.outer_edges.push(set(edges.clone()));
            topology.face_edges.push(edges);
        }
    }
    if at.last_end.is_some() {
        let (all, outer) = end_edges(at.n - 1);
        topology.face_edges.push(all);
        topology.outer_edges.push(outer);
    }
    // Edges: the loops', the side edges, the apex edges.
    for &k in &at.looped {
        for c in 0..columns {
            topology
                .edge_vertices
                .push(once([at.vertex(k, c), at.vertex(k, at.next(c))]));
        }
    }
    for row in 0..rows {
        let (a, b) = at.ends_of(row);
        for c in 0..columns {
            topology
                .edge_vertices
                .push(once([at.vertex(a, c), at.vertex(b, c)]));
        }
    }
    for &k in &at.points {
        for c in 0..columns {
            if at.apex(k, c).is_some() {
                topology.edge_vertices.push(once([at.vertex(k, 0)]));
            }
        }
    }
    topology.solid_faces = vec![(1..=at.counts.faces).collect()];
    let inputs = sections
        .iter()
        .enumerate()
        .map(|(k, section)| input(&at, k, section))
        .collect();
    Lofted {
        counts: at.counts,
        topology,
        inputs,
    }
}

/// Section `k`'s history as the worker reports it, its raw form (`History::paired_loft`): its
/// face modified into the first end face, or generating the last; built ruled, each edge and
/// vertex kept as its loop's (a point's vertex as its point), and nothing more, the core
/// pairing each with what it bounds; smoothed, OCCT's answers, each edge rebuilt and
/// generating its column's one wall, each vertex generating its column's side edge, kept
/// where its section is an end, and a point's vertex kept and generating its side edges (never
/// its apex edges, which OCCT's `Generated` doesn't give).
fn input(at: &Numbers, k: usize, section: &Section) -> InputHistory {
    // Smoothed, the one row the walls and sides lie in.
    let rows = at.rows_of(k);
    match section {
        Section::Face(regions) => {
            let counts = FacesLayout::of(regions).counts;
            let edges = (0..counts.edges)
                .map(|c| ElementFate {
                    kept: at.loop_edge(k, c).filter(|_| at.ruled),
                    modified: Vec::new(),
                    generated: if at.ruled {
                        Vec::new()
                    } else {
                        reported(
                            ElementRef::face,
                            &rows.iter().map(|&row| at.wall(row, c)).collect::<Vec<_>>(),
                        )
                    },
                })
                .collect();
            let vertices = (0..counts.vertices)
                .map(|c| ElementFate {
                    kept: at.looped_place(k).and(at.vertex(k, c)),
                    modified: Vec::new(),
                    generated: if at.ruled {
                        Vec::new()
                    } else {
                        reported(
                            ElementRef::edge,
                            &rows.iter().map(|&row| at.side(row, c)).collect::<Vec<_>>(),
                        )
                    },
                })
                .collect();
            InputHistory {
                faces: vec![end_face(at, k)],
                edges,
                vertices,
            }
        }
        Section::Point(_) => InputHistory {
            faces: Vec::new(),
            edges: Vec::new(),
            vertices: vec![ElementFate {
                kept: at.vertex(k, 0),
                modified: Vec::new(),
                generated: if at.ruled {
                    Vec::new()
                } else {
                    let sides: Vec<u32> = rows
                        .iter()
                        .flat_map(|&row| (0..at.columns()).map(move |c| at.side(row, c)))
                        .collect();
                    reported(ElementRef::edge, &set(sides))
                },
            }],
        },
    }
}

/// Face section `k`'s face: modified into the first end face, or generating the last.
fn end_face(at: &Numbers, k: usize) -> ElementFate {
    let mut face = ElementFate::default();
    if k == 0
        && let Some(first) = at.first_end
    {
        face.modified = reported(ElementRef::face, &[first]);
    }
    if k + 1 == at.n
        && let Some(last) = at.last_end
    {
        face.generated = reported(ElementRef::face, &[last]);
    }
    face
}

/// The fake's measures of a loft, its own model: each span a frustum between its two
/// sections, (d/3)(A + B + √(AB)) for their areas A and B (a point's 0) and d the distance
/// between their centres (a section's box's centre, a point itself), centred between them;
/// its area the end faces' and each span's mean perimeter times d; its box the sections'.
/// Exact for a frustum of like sections, square to their centres' line.
pub(super) fn measured(sections: &[Section], closed: bool) -> Measured {
    let each: Vec<(Measured, f64, [f64; 3])> = sections
        .iter()
        .map(|section| match section {
            Section::Face(regions) => {
                let m = Measured::faces(regions);
                let perimeter: f64 = regions
                    .regions
                    .iter()
                    .flat_map(|r| r.loops())
                    .map(|curves| area_and_perimeter(curves).1)
                    .sum();
                let [low, high] = m.bounds;
                (m, perimeter, [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0))
            }
            Section::Point(p) => (
                Measured {
                    bounds: [*p, *p],
                    ..Measured::default()
                },
                0.0,
                *p,
            ),
        })
        .collect();
    let n = each.len();
    let spans = if closed { n } else { n.saturating_sub(1) };
    let mut out = Measured::default();
    if let Some((first, _, _)) = each.first() {
        out.bounds = first.bounds;
    }
    for (m, _, _) in &each {
        for k in 0..3 {
            out.bounds[0][k] = out.bounds[0][k].min(m.bounds[0][k]);
            out.bounds[1][k] = out.bounds[1][k].max(m.bounds[1][k]);
        }
    }
    if !closed {
        out.area += each.first().map_or(0.0, |(m, _, _)| m.area);
        out.area += each.last().map_or(0.0, |(m, _, _)| m.area);
    }
    for s in 0..spans {
        let (a, pa, ca) = &each[s];
        let (b, pb, cb) = &each[(s + 1) % n];
        let d = vec3::norm(vec3::sub(*cb, *ca));
        let volume = d / 3.0 * (a.area + b.area + (a.area * b.area).sqrt());
        out.volume += volume;
        out.area += d * (pa + pb) / 2.0;
        for k in 0..3 {
            out.moment[k] += volume * (ca[k] + cb[k]) / 2.0;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use silico_protocol::{Curve, Ends, FaceFrame, History, Region, SketchPlane};

    fn square(h: f64, clockwise: bool) -> Vec<Curve> {
        let mut p = [[-h, -h], [h, -h], [h, h], [-h, h]];
        if clockwise {
            p.reverse();
        }
        (0..4)
            .map(|i| Curve::Line {
                start: p[i],
                end: p[(i + 1) % 4],
            })
            .collect()
    }

    fn at(z: f64, outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> FaceRegions {
        FaceRegions {
            plane: SketchPlane::Face(FaceFrame {
                origin: [0.0, 0.0, z],
                x: [1.0, 0.0, 0.0],
                y: [0.0, 1.0, 0.0],
            }),
            regions: vec![Region { outer, holes }],
        }
    }

    /// The faces whose edges hold `edge`.
    fn faces_of(topology: &Topology, edge: u32) -> Vec<u32> {
        (1u32..)
            .zip(&topology.face_edges)
            .filter(|(_, edges)| edges.contains(&edge))
            .map(|(face, _)| face)
            .collect()
    }

    /// The edges whose vertices hold `vertex`.
    fn edges_of(topology: &Topology, vertex: u32) -> Vec<u32> {
        (1u32..)
            .zip(&topology.edge_vertices)
            .filter(|(_, vertices)| vertices.contains(&vertex))
            .map(|(edge, _)| edge)
            .collect()
    }

    fn indices(reported: &[Reported]) -> Vec<u32> {
        reported.iter().map(|r| r.element.index).collect()
    }

    /// The fake's loft of `sections` as the core reads it: the raw history the fake reports,
    /// paired and checked by the loft's rule (`History::checked_loft`).
    fn paired(sections: &[Section], ruled: bool, closed: bool) -> (Lofted, History) {
        let made = lofted(sections, ruled, closed);
        let raw = History {
            inputs: made.inputs.clone(),
            result: made.counts,
            ends: Ends::default(),
            topology: made.topology.clone(),
            cells: Vec::new(),
        };
        let checked = raw.checked_loft(ruled, closed).unwrap();
        (made, checked)
    }

    /// Section `k`'s paired history by the fake's own numbering, the oracle for the core's
    /// pairing (written before the worker left it to the core, as the fake reported it then):
    /// its face modified into the first end face, or generating the last; each edge kept where
    /// its loop is the result's and the loft ruled, and generating the walls it bounds (a
    /// smoothed loft's every section its column's one wall); each vertex kept as its loop's
    /// and generating its side edges; a point's vertex kept and generating the side edges from
    /// it, and, ruled, its apex edges.
    fn by_numbers(at: &Numbers, k: usize, section: &Section) -> InputHistory {
        let rows = at.rows_of(k);
        match section {
            Section::Face(regions) => {
                let counts = FacesLayout::of(regions).counts;
                let edges = (0..counts.edges)
                    .map(|c| ElementFate {
                        kept: at.loop_edge(k, c).filter(|_| at.ruled),
                        modified: Vec::new(),
                        generated: reported(
                            ElementRef::face,
                            &set(rows.iter().map(|&row| at.wall(row, c)).collect()),
                        ),
                    })
                    .collect();
                let vertices = (0..counts.vertices)
                    .map(|c| ElementFate {
                        kept: at.looped_place(k).and(at.vertex(k, c)),
                        modified: Vec::new(),
                        generated: reported(
                            ElementRef::edge,
                            &set(rows.iter().map(|&row| at.side(row, c)).collect()),
                        ),
                    })
                    .collect();
                InputHistory {
                    faces: vec![end_face(at, k)],
                    edges,
                    vertices,
                }
            }
            Section::Point(_) => {
                let mut generated: Vec<u32> = rows
                    .iter()
                    .flat_map(|&row| (0..at.columns()).map(move |c| (row, c)))
                    .map(|(row, c)| at.side(row, c))
                    .collect();
                if at.ruled {
                    generated.extend((0..at.columns()).filter_map(|c| at.apex(k, c)));
                }
                InputHistory {
                    faces: Vec::new(),
                    edges: Vec::new(),
                    vertices: vec![ElementFate {
                        kept: at.vertex(k, 0),
                        modified: Vec::new(),
                        generated: reported(ElementRef::edge, &set(generated)),
                    }],
                }
            }
        }
    }

    #[test]
    fn the_cores_pairing_of_the_raw_history_is_the_fakes_own_numbering() {
        // Every loft of the fake's cases: built ruled, the raw history keeps each section
        // element and generates nothing from an edge or a vertex, and the core's pairing of
        // it is the fake's own numbering of what each bounds; smoothed, the raw history is
        // that numbering already. Each passes the loft's rule.
        let sq = |z| at(z, square(5.0, false), vec![]);
        let holed = |z| at(z, square(5.0, false), vec![square(1.0, true)]);
        let (s0, s1, s2) = (sq(0.0), sq(10.0), sq(20.0));
        let (h0, h1, h2) = (holed(0.0), holed(10.0), holed(20.0));
        let (c0, c1) = (circle(0.0), circle(10.0));
        let below = Section::Point([0.0, 0.0, -10.0]);
        let above = Section::Point([0.0, 0.0, 30.0]);
        let face = Section::Face;
        let cases: Vec<(&str, Vec<Section>, bool, bool)> = vec![
            ("two squares", vec![face(&s0), face(&s1)], true, false),
            (
                "two squares asked smoothed",
                vec![face(&s0), face(&s1)],
                false,
                false,
            ),
            (
                "three squares",
                vec![face(&s0), face(&s1), face(&s2)],
                true,
                false,
            ),
            (
                "three squares smoothed",
                vec![face(&s0), face(&s1), face(&s2)],
                false,
                false,
            ),
            (
                "three squares closed",
                vec![face(&s0), face(&s1), face(&s2)],
                true,
                true,
            ),
            ("holed", vec![face(&h0), face(&h1), face(&h2)], true, false),
            (
                "holed smoothed",
                vec![face(&h0), face(&h1), face(&h2)],
                false,
                false,
            ),
            (
                "holed closed",
                vec![face(&h0), face(&h1), face(&h2)],
                true,
                true,
            ),
            (
                "point first",
                vec![below, face(&s0), face(&s1)],
                true,
                false,
            ),
            ("point last", vec![face(&s0), face(&s1), above], true, false),
            (
                "point last smoothed",
                vec![face(&s0), face(&s1), above],
                false,
                false,
            ),
            (
                "points both ends",
                vec![below, face(&s0), above],
                true,
                false,
            ),
            (
                "points both ends smoothed",
                vec![below, face(&s0), above],
                false,
                false,
            ),
            (
                "square to a point asked smoothed",
                vec![face(&s0), above],
                false,
                false,
            ),
            ("circle to a point", vec![face(&c0), above], true, false),
            (
                "point to two circles",
                vec![below, face(&c0), face(&c1)],
                true,
                false,
            ),
            (
                "point to two circles smoothed",
                vec![below, face(&c0), face(&c1)],
                false,
                false,
            ),
        ];
        for (what, sections, ruled, closed) in &cases {
            let (made, checked) = paired(sections, *ruled, *closed);
            let at = Numbers::of(sections, *ruled, *closed);
            let want: Vec<InputHistory> = sections
                .iter()
                .enumerate()
                .map(|(k, section)| by_numbers(&at, k, section))
                .collect();
            assert_eq!(checked.inputs, want, "{what}");
            if at.ruled {
                for (k, input) in made.inputs.iter().enumerate() {
                    for fate in input.edges.iter().chain(&input.vertices) {
                        assert!(fate.kept.is_some(), "{what}: section {k}");
                        assert!(fate.generated.is_empty(), "{what}: section {k}");
                    }
                }
            } else {
                assert_eq!(made.inputs, want, "{what}: smoothed is sent as paired");
            }
        }
    }

    #[test]
    fn each_section_names_the_walls_and_side_edges_its_elements_bound() {
        // Every kept edge generates exactly the walls the result's faces say it bounds (its
        // end face aside, which its face names), every generated wall holds it, and every
        // kept vertex generates exactly the edges that end at it but its loop's own: ruled,
        // smoothed, holed, a point at each end, and closed.
        let plain = |z| at(z, square(5.0, false), vec![]);
        let holed = |z| at(z, square(5.0, false), vec![square(1.0, true)]);
        // Each case: its faces, a point 10 below the first and 10 above the last or not,
        // ruled, closed.
        let cases = [
            (
                "ruled",
                [plain(0.0), plain(10.0), plain(20.0)],
                false,
                true,
                false,
            ),
            (
                "smoothed",
                [plain(0.0), plain(10.0), plain(20.0)],
                false,
                false,
                false,
            ),
            (
                "holed",
                [holed(0.0), holed(10.0), holed(20.0)],
                false,
                true,
                false,
            ),
            (
                "closed",
                [plain(0.0), plain(10.0), plain(20.0)],
                false,
                true,
                true,
            ),
            (
                "pointed",
                [plain(0.0), plain(10.0), plain(20.0)],
                true,
                true,
                false,
            ),
            (
                "pointed smoothed",
                [plain(0.0), plain(10.0), plain(20.0)],
                true,
                false,
                false,
            ),
        ];
        for (what, faces, pointed, ruled, closed) in &cases {
            let (ruled, closed) = (*ruled, *closed);
            let mut sections: Vec<Section> = faces.iter().map(Section::Face).collect();
            if *pointed {
                sections.insert(0, Section::Point([0.0, 0.0, -10.0]));
                sections.push(Section::Point([0.0, 0.0, 30.0]));
            }
            let (made, checked) = paired(&sections, ruled, closed);
            // The fake's own numbering, held to the result's boundaries here and the core's
            // pairing held to it above, so neither checks the pairing by its own algorithm.
            let at = Numbers::of(&sections, ruled, closed);
            let numbered: Vec<InputHistory> = sections
                .iter()
                .enumerate()
                .map(|(k, section)| by_numbers(&at, k, section))
                .collect();
            assert_eq!(checked.inputs, numbered, "{what}");
            let topology = &made.topology;
            for (k, input) in numbered.iter().enumerate() {
                let ends: Vec<u32> = input
                    .faces
                    .iter()
                    .flat_map(|f| {
                        indices(&f.modified)
                            .into_iter()
                            .chain(indices(&f.generated))
                    })
                    .collect();
                for (c, fate) in input.edges.iter().enumerate() {
                    let walls = indices(&fate.generated);
                    assert!(
                        !walls.is_empty(),
                        "{what}: section {k} edge {c} generates nothing"
                    );
                    if let Some(edge) = fate.kept {
                        let mut bounded: Vec<u32> = faces_of(topology, edge)
                            .into_iter()
                            .filter(|f| !ends.contains(f))
                            .collect();
                        bounded.sort_unstable();
                        assert_eq!(bounded, walls, "{what}: section {k} edge {c} ({edge})");
                    }
                }
                for (c, fate) in input.vertices.iter().enumerate() {
                    let Some(vertex) = fate.kept else { continue };
                    let loops: Vec<u32> = input.edges.iter().filter_map(|e| e.kept).collect();
                    let mut sides: Vec<u32> = edges_of(topology, vertex)
                        .into_iter()
                        .filter(|e| !loops.contains(e))
                        .collect();
                    sides.sort_unstable();
                    let mut generated = indices(&fate.generated);
                    generated.sort_unstable();
                    if ruled {
                        assert_eq!(
                            sides, generated,
                            "{what}: section {k} vertex {c} ({vertex})"
                        );
                    } else {
                        // Smoothed, an end section's edges aren't kept, and a point's apex
                        // edges are reported by nothing: the vertex's side edges are among
                        // the edges at it.
                        for side in &generated {
                            assert!(sides.contains(side), "{what}: section {k} vertex {c}");
                        }
                    }
                }
            }
        }
    }

    /// A clockwise triangle about the origin, a hole's way round.
    fn triangle() -> Vec<Curve> {
        let p = [[0.0, 1.0], [1.0, -1.0], [-1.0, -1.0]];
        (0..3)
            .map(|i| Curve::Line {
                start: p[i],
                end: p[(i + 1) % 3],
            })
            .collect()
    }

    fn circle(z: f64) -> FaceRegions {
        at(
            z,
            vec![Curve::Circle {
                center: [0.0, 0.0],
                radius: 5.0,
            }],
            vec![],
        )
    }

    fn counts(faces: u32, edges: u32, vertices: u32) -> ElementCounts {
        ElementCounts {
            solids: 1,
            faces,
            edges,
            vertices,
        }
    }

    #[test]
    fn a_lofts_counts_are_the_module_rules_by_hand() {
        // Each count by hand from the module's rule: a wall for each column in each span
        // (ruled; a smoothed loft one row), a loop for each face section (ruled; smoothed,
        // only its end sections'), a side edge for each column in each row, an end face for
        // each end that is a face (none when closed), a vertex for each loop's column and for
        // each point, and an apex edge for each point in each column where the loft is
        // smoothed or its loop is one circle.
        let sq = |z| at(z, square(5.0, false), vec![]);
        let (s0, s1, s2) = (sq(0.0), sq(10.0), sq(20.0));
        let (c0, c1) = (circle(0.0), circle(10.0));
        let below = Section::Point([0.0, 0.0, -10.0]);
        let above = Section::Point([0.0, 0.0, 30.0]);
        let face = Section::Face;
        let cases: [(&str, Vec<Section>, bool, bool, ElementCounts); 9] = [
            // 2 ends + 2 spans × 4 walls; 3 loops × 4 + 2 × 4 sides; 3 × 4.
            (
                "three squares ruled",
                vec![face(&s0), face(&s1), face(&s2)],
                true,
                false,
                counts(10, 20, 12),
            ),
            // 2 ends + 4 walls; the end loops' 2 × 4 + 4 sides; 2 × 4.
            (
                "three squares smoothed",
                vec![face(&s0), face(&s1), face(&s2)],
                false,
                false,
                counts(6, 12, 8),
            ),
            // No ends, 3 spans × 4 walls; 3 loops × 4 + 3 × 4 sides; 3 × 4.
            (
                "three squares closed",
                vec![face(&s0), face(&s1), face(&s2)],
                true,
                true,
                counts(12, 24, 12),
            ),
            // The last end alone + 2 × 4 walls; 2 loops × 4 + 2 × 4 sides, the pyramid's
            // walls meeting at the point with no apex edge; 2 × 4 + the point.
            (
                "point first, ruled",
                vec![below, face(&s0), face(&s1)],
                true,
                false,
                counts(9, 16, 9),
            ),
            (
                "point last, ruled",
                vec![face(&s0), face(&s1), above],
                true,
                false,
                counts(9, 16, 9),
            ),
            // The first end + 4 walls; the first loop's 4, the middle's none, 4 sides, and
            // the point's 4 apex edges; 4 + the point.
            (
                "point last, smoothed",
                vec![face(&s0), face(&s1), above],
                false,
                false,
                counts(5, 12, 5),
            ),
            // Two sections are ruled however asked: a pyramid, 5 faces, 8 edges, 5 vertices.
            (
                "square to a point, asked smoothed",
                vec![face(&s0), above],
                false,
                false,
                counts(5, 8, 5),
            ),
            // A cone: its base and its wall; the circle, the seam, the apex; the circle's
            // vertex and the point.
            (
                "circle to a point",
                vec![face(&c0), above],
                true,
                false,
                counts(2, 3, 2),
            ),
            // The base + 2 spans' walls; 2 circles, 2 seams, the apex; 2 vertices + the point.
            (
                "two circles to a point",
                vec![face(&c0), face(&c1), above],
                true,
                false,
                counts(3, 5, 3),
            ),
        ];
        for (what, sections, ruled, closed, expected) in &cases {
            let made = lofted(sections, *ruled, *closed);
            assert_eq!(made.counts, *expected, "{what}");
            // The topology lists as many of each as the counts.
            assert_eq!(
                made.topology.face_edges.len(),
                expected.faces as usize,
                "{what}"
            );
            assert_eq!(
                made.topology.edge_vertices.len(),
                expected.edges as usize,
                "{what}"
            );
        }
    }

    #[test]
    fn a_holed_lofts_walls_and_loops_go_round_by_hand() {
        // A square with a triangular hole, lofted ruled to the same 10 above: 7 columns, the
        // square's 0–3 and the hole's 4–6. Numbered by the module's rule: faces the bottom
        // (1), the walls (2–8, column c at c + 2), the top (9); edges the bottom's loops
        // (1–7, column c at c + 1), the top's (8–14), the side edges (15–21, column c at
        // c + 15); vertices the bottom's (1–7) and the top's (8–14). Loop edge c runs from
        // vertex c to the next round its own loop (3 to 0, 6 to 4), and wall c is bounded by
        // its two loop edges and the side edges at its two ends.
        let holed = |z| at(z, square(5.0, false), vec![triangle()]);
        let (bottom, top) = (holed(0.0), holed(10.0));
        let made = lofted(&[Section::Face(&bottom), Section::Face(&top)], true, false);
        assert_eq!(made.counts, counts(9, 21, 14));
        let walls: Vec<Vec<u32>> = vec![
            vec![1, 16, 8, 15],
            vec![2, 17, 9, 16],
            vec![3, 18, 10, 17],
            vec![4, 15, 11, 18],
            vec![5, 20, 12, 19],
            vec![6, 21, 13, 20],
            vec![7, 19, 14, 21],
        ];
        let mut faces = vec![(1..=7).collect::<Vec<u32>>()];
        faces.extend(walls);
        faces.push((8..=14).collect());
        assert_eq!(made.topology.face_edges, faces);
        let mut edges: Vec<Vec<u32>> = Vec::new();
        for first in [0, 7] {
            for (from, to) in [(1, 2), (2, 3), (3, 4), (4, 1), (5, 6), (6, 7), (7, 5)] {
                edges.push(vec![first + from, first + to]);
            }
        }
        edges.extend((1..=7).map(|v| vec![v, v + 7]));
        assert_eq!(made.topology.edge_vertices, edges);
    }

    fn near(what: &str, got: f64, want: f64) {
        assert!(
            (got - want).abs() <= 1e-9 * want.abs().max(1.0),
            "{what}: {got} against {want}"
        );
    }

    /// The measures, checked against the volume, area, the moment's z (x and y 0 by
    /// symmetry), and the box.
    fn check(what: &str, m: &Measured, volume: f64, area: f64, moment_z: f64, box_: [[f64; 3]; 2]) {
        near(&format!("{what} volume"), m.volume, volume);
        near(&format!("{what} area"), m.area, area);
        near(&format!("{what} moment x"), m.moment[0], 0.0);
        near(&format!("{what} moment y"), m.moment[1], 0.0);
        near(&format!("{what} moment z"), m.moment[2], moment_z);
        assert_eq!(m.bounds, box_, "{what} box");
    }

    #[test]
    fn a_lofts_measures_are_its_frustums_by_hand() {
        // Each span (d/3)(A + B + √(AB)), its centre halfway between its sections' centres;
        // the area each open end's and each span's d times its mean perimeter; the box the
        // sections'. Squares of side 10 at z 0 and 10 (A 100, P 40) and of side 20 at z 30
        // (A 400, P 80).
        let (a, b, c) = (
            at(0.0, square(5.0, false), vec![]),
            at(10.0, square(5.0, false), vec![]),
            at(30.0, square(10.0, false), vec![]),
        );
        let sections = [Section::Face(&a), Section::Face(&b), Section::Face(&c)];
        let box_ = [[-10.0, -10.0, 0.0], [10.0, 10.0, 30.0]];
        // a to b: d 10, (10/3)(300) = 1,000, its centre at z 5; lateral 10 × 40 = 400.
        // b to c: d 20, (20/3)(100 + 400 + 200) = 14,000/3, at z 20; lateral 20 × 60 = 1,200.
        // Open: the ends 100 + 400.
        check(
            "open",
            &measured(&sections, false),
            1000.0 + 14000.0 / 3.0,
            500.0 + 400.0 + 1200.0,
            1000.0 * 5.0 + 14000.0 / 3.0 * 20.0,
            box_,
        );
        // Closed: no ends, and c back to a: d 30, (30/3)(400 + 100 + 200) = 7,000, at z 15;
        // lateral 30 × 60 = 1,800.
        check(
            "closed",
            &measured(&sections, true),
            1000.0 + 14000.0 / 3.0 + 7000.0,
            400.0 + 1200.0 + 1800.0,
            1000.0 * 5.0 + 14000.0 / 3.0 * 20.0 + 7000.0 * 15.0,
            box_,
        );
        // A point 10 below a square at z 0, then a square at z 10: the point's span d 10,
        // (10/3)(0 + 100 + 0) = 1,000/3 at z −5, lateral 10 × 20 = 200; the squares' 1,000
        // at z 5, lateral 400; the ends the point's 0 and the top's 100; the box down to the
        // point.
        let point = Section::Point([0.0, 0.0, -10.0]);
        check(
            "pointed",
            &measured(&[point, Section::Face(&a), Section::Face(&b)], false),
            1000.0 / 3.0 + 1000.0,
            100.0 + 200.0 + 400.0,
            1000.0 / 3.0 * -5.0 + 1000.0 * 5.0,
            [[-5.0, -5.0, -10.0], [5.0, 5.0, 10.0]],
        );
    }

    /// `elements` at their places in a history's list, from 1.
    fn placed(elements: &[ElementRef]) -> Vec<Reported> {
        let mut out = Vec::new();
        for (i, element) in elements.iter().enumerate() {
            out.push(Reported {
                element: *element,
                position: u32::try_from(i + 1).unwrap(),
            });
        }
        out
    }

    fn fate(kept: Option<u32>, modified: &[ElementRef], generated: &[ElementRef]) -> ElementFate {
        ElementFate {
            kept,
            modified: placed(modified),
            generated: placed(generated),
        }
    }

    fn faces(list: &[u32]) -> Vec<ElementRef> {
        list.iter().map(|&i| ElementRef::face(i)).collect()
    }

    fn edges(list: &[u32]) -> Vec<ElementRef> {
        list.iter().map(|&i| ElementRef::edge(i)).collect()
    }

    /// A face section's history: its face's fate, then for each column its edge's kept
    /// number and the walls it generates, and its vertex's kept number and the side edges
    /// it generates.
    fn face_section(
        face: ElementFate,
        edge_fates: &[(Option<u32>, &[u32])],
        vertex_fates: &[(Option<u32>, &[u32])],
    ) -> InputHistory {
        InputHistory {
            faces: vec![face],
            edges: edge_fates
                .iter()
                .map(|&(kept, walls)| fate(kept, &[], &faces(walls)))
                .collect(),
            vertices: vertex_fates
                .iter()
                .map(|&(kept, sides)| fate(kept, &[], &edges(sides)))
                .collect(),
        }
    }

    fn point_section(kept: u32, generated: &[u32]) -> InputHistory {
        InputHistory {
            faces: Vec::new(),
            edges: Vec::new(),
            vertices: vec![fate(Some(kept), &[], &edges(generated))],
        }
    }

    #[test]
    fn each_sections_history_is_written_out_by_hand() {
        // Every number by hand from the numbering the tests above pin (the module's note), of
        // the fake's history as the core pairs it: section 0's face modified into the first
        // end face, the last's generating the last; each edge kept as its loop's edge where
        // the loft is ruled and generating the walls it bounds; each vertex kept as its
        // loop's and generating its side edges; a point's vertex kept and generating its side
        // edges, and, ruled, its apex edges (smoothed, nothing reports those, as the real
        // kernel has it).
        let sq = |z| at(z, square(5.0, false), vec![]);
        let (s0, s1, s2) = (sq(0.0), sq(10.0), sq(20.0));
        let (c0, c1) = (circle(0.0), circle(10.0));
        let none = ElementFate::default();

        // Two squares, ruled: faces the bottom 1, walls 2–5, the top 6; edges the bottom's
        // 1–4, the top's 5–8, the sides 9–12; vertices the bottom's 1–4, the top's 5–8.
        let (_, made) = paired(&[Section::Face(&s0), Section::Face(&s1)], true, false);
        assert_eq!(
            made.inputs,
            vec![
                face_section(
                    fate(None, &faces(&[1]), &[]),
                    &[
                        (Some(1), &[2]),
                        (Some(2), &[3]),
                        (Some(3), &[4]),
                        (Some(4), &[5])
                    ],
                    &[
                        (Some(1), &[9]),
                        (Some(2), &[10]),
                        (Some(3), &[11]),
                        (Some(4), &[12])
                    ],
                ),
                face_section(
                    fate(None, &[], &faces(&[6])),
                    &[
                        (Some(5), &[2]),
                        (Some(6), &[3]),
                        (Some(7), &[4]),
                        (Some(8), &[5])
                    ],
                    &[
                        (Some(5), &[9]),
                        (Some(6), &[10]),
                        (Some(7), &[11]),
                        (Some(8), &[12])
                    ],
                ),
            ],
            "two squares, ruled"
        );

        // Three squares, smoothed: one row, so faces the bottom 1, walls 2–5, the top 6;
        // edges the end loops' 1–4 and 5–8, the sides 9–12; vertices the ends' 1–4 and 5–8.
        // No section's edge is kept, each generating its column's one wall; the middle's
        // vertices aren't kept, but generate their column's side edge as the ends' do.
        let (_, made) = paired(
            &[Section::Face(&s0), Section::Face(&s1), Section::Face(&s2)],
            false,
            false,
        );
        let walls: [(Option<u32>, &[u32]); 4] =
            [(None, &[2]), (None, &[3]), (None, &[4]), (None, &[5])];
        assert_eq!(
            made.inputs,
            vec![
                face_section(
                    fate(None, &faces(&[1]), &[]),
                    &walls,
                    &[
                        (Some(1), &[9]),
                        (Some(2), &[10]),
                        (Some(3), &[11]),
                        (Some(4), &[12])
                    ],
                ),
                face_section(
                    none.clone(),
                    &walls,
                    &[(None, &[9]), (None, &[10]), (None, &[11]), (None, &[12])],
                ),
                face_section(
                    fate(None, &[], &faces(&[6])),
                    &walls,
                    &[
                        (Some(5), &[9]),
                        (Some(6), &[10]),
                        (Some(7), &[11]),
                        (Some(8), &[12])
                    ],
                ),
            ],
            "three squares, smoothed"
        );

        // Two squares and a point 10 above, ruled: faces the bottom 1, the first span's walls
        // 2–5, the second's 6–9 (no top face); edges the loops' 1–4 and 5–8, the first span's
        // sides 9–12, the second's 13–16, and no apex edges (a pyramid's walls meet at the
        // point); vertices the loops' 1–8 and the point 9. The middle square bounds a wall
        // on each side and has a side edge on each side of each vertex.
        let above = Section::Point([0.0, 0.0, 30.0]);
        let (_, made) = paired(
            &[Section::Face(&s0), Section::Face(&s1), above],
            true,
            false,
        );
        assert_eq!(
            made.inputs,
            vec![
                face_section(
                    fate(None, &faces(&[1]), &[]),
                    &[
                        (Some(1), &[2]),
                        (Some(2), &[3]),
                        (Some(3), &[4]),
                        (Some(4), &[5])
                    ],
                    &[
                        (Some(1), &[9]),
                        (Some(2), &[10]),
                        (Some(3), &[11]),
                        (Some(4), &[12])
                    ],
                ),
                face_section(
                    none.clone(),
                    &[
                        (Some(5), &[2, 6]),
                        (Some(6), &[3, 7]),
                        (Some(7), &[4, 8]),
                        (Some(8), &[5, 9])
                    ],
                    &[
                        (Some(5), &[9, 13]),
                        (Some(6), &[10, 14]),
                        (Some(7), &[11, 15]),
                        (Some(8), &[12, 16])
                    ],
                ),
                point_section(9, &[13, 14, 15, 16]),
            ],
            "two squares to a point, ruled"
        );

        // Two squares and a point 10 above, smoothed: one row, so faces the bottom 1 and the
        // walls 2–5 (no top face); edges the first loop's 1–4 (the middle's isn't the
        // result's), the sides 5–8, and the apex edges 9–12; vertices the first loop's 1–4
        // and the point 5. No edge is kept; the middle's vertices aren't either; the point
        // generates its four side edges and not its apex edges.
        let made = paired(
            &[Section::Face(&s0), Section::Face(&s1), above],
            false,
            false,
        )
        .1;
        assert_eq!(made.result, counts(5, 12, 5));
        let walls: [(Option<u32>, &[u32]); 4] =
            [(None, &[2]), (None, &[3]), (None, &[4]), (None, &[5])];
        assert_eq!(
            made.inputs,
            vec![
                face_section(
                    fate(None, &faces(&[1]), &[]),
                    &walls,
                    &[
                        (Some(1), &[5]),
                        (Some(2), &[6]),
                        (Some(3), &[7]),
                        (Some(4), &[8])
                    ],
                ),
                face_section(
                    none.clone(),
                    &walls,
                    &[(None, &[5]), (None, &[6]), (None, &[7]), (None, &[8])],
                ),
                point_section(5, &[5, 6, 7, 8]),
            ],
            "two squares to a point, smoothed"
        );

        // A point 10 below two circles, ruled: one column, the cone's wall 1, the cylinder's
        // 2, the top 3 (no bottom face); edges the circles 1 and 2, the seams 3 and 4, the
        // apex edge 5; vertices the circles' 1 and 2, the point 3.
        let below = Section::Point([0.0, 0.0, -10.0]);
        let (_, made) = paired(
            &[below, Section::Face(&c0), Section::Face(&c1)],
            true,
            false,
        );
        assert_eq!(
            made.inputs,
            vec![
                point_section(3, &[3, 5]),
                face_section(none, &[(Some(1), &[1, 2])], &[(Some(1), &[3, 4])]),
                face_section(
                    fate(None, &[], &faces(&[3])),
                    &[(Some(2), &[2])],
                    &[(Some(2), &[4])],
                ),
            ],
            "a point to two circles, ruled"
        );
    }
}
