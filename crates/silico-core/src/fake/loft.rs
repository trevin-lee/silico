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
        let ruled = ruled || n == 2;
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
        // of the section beside the point is curved.
        let curved = |k: usize, c: u32| match sections.get(k) {
            Some(Section::Face(regions)) => regions.regions.first().is_some_and(|region| {
                let piece = if c < outer {
                    region.outer.get(c as usize)
                } else {
                    region
                        .holes
                        .first()
                        .and_then(|h| h.get((c - outer) as usize))
                };
                piece.is_some_and(|curve| !matches!(curve, Curve::Line { .. }))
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

/// Section `k`'s history: its face modified into the first end face, or generating the last;
/// each edge kept where its loop is the result's and the loft ruled, and generating the walls
/// it bounds (a smoothed loft's every section its column's one wall); each
/// vertex kept as its loop's and generating its side edges; a point's vertex kept and
/// generating the side edges from it and its apex edges.
fn input(at: &Numbers, k: usize, section: &Section) -> InputHistory {
    let rows = at.rows_of(k);
    match section {
        Section::Face(regions) => {
            let counts = FacesLayout::of(regions).counts;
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
            let edges = (0..counts.edges)
                .map(|c| ElementFate {
                    // A smoothed loft's edges are OCCT's own, rebuilt, never the section's.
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
                faces: vec![face],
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
            generated.extend((0..at.columns()).filter_map(|c| at.apex(k, c)));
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
    use silico_protocol::{Curve, FaceFrame, Region, SketchPlane};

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
            let made = lofted(&sections, ruled, closed);
            let topology = &made.topology;
            for (k, input) in made.inputs.iter().enumerate() {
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
                    if ruled || input.faces.is_empty() {
                        assert_eq!(
                            sides, generated,
                            "{what}: section {k} vertex {c} ({vertex})"
                        );
                    } else {
                        // Smoothed, an end section's edges aren't kept: the vertex's side
                        // edges are among the edges at it.
                        for side in &generated {
                            assert!(sides.contains(side), "{what}: section {k} vertex {c}");
                        }
                    }
                }
            }
        }
    }
}
