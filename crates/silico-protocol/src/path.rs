//! A sweep along a path: a profile's face swept along the curves of another sketch, the
//! kernel's request for the sweep (docs/ports/sweep.md, §7, *The kernel request*). The worker
//! sweeps each of the face's loops with OCCT's `BRepOffsetAPI_MakePipeShell`, set up as
//! FreeCAD's PartDesign Pipe sets it, and decides nothing (ARCHITECTURE.md, invariant 2): the
//! core says where the path starts and where it crosses each loop, and the worker refuses,
//! as data, a loop OCCT would place elsewhere. The rules for the request's values and for the
//! history the sweep reports live here, so the core refuses a bad request before sending it,
//! the worker refuses it again, and the core refuses a reply that breaks them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::faces::{MAX_FACE_CURVES, check_curve_at, unsigned};
use crate::history::{ElementKind, ElementRef, History, InputHistory};
use crate::primitive::{InvalidParameter, format_number};
use crate::{Curve, SketchPlane};

/// How the profile turns as it's swept: docs/ports/sweep.md, decision 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SweepOrientation {
    /// Keeping its angle to the path (FreeCAD's `Standard`, OCCT's corrected Frenet
    /// trihedron; SolidWorks' *Follow Path*, Fusion's *Perpendicular*).
    Follow,
    /// Parallel to where it starts (FreeCAD's `Fixed`, a constant trihedron on the global
    /// axes; SolidWorks' *Keep Normal Constant*, Fusion's *Parallel*).
    Fixed,
}

/// A sweep's path: the curves of one sketch, on its plane, in the sketch's coordinates, in
/// order from where the sweep starts, each walked from its start to its end, each curve's end
/// exactly the next one's start (as a sketch's points are shared). Open, from the first
/// curve's start to the last's end; closed, when the last ends where the first starts; or one
/// circle, closed, from its point at angle 0, `center + (radius, 0)`.
///
/// Its history numbers its curves as edges and its points as vertices, in order: each curve's
/// start, and an open path's last end after them (a circle's one point is its vertex).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweepPath {
    pub plane: SketchPlane,
    pub curves: Vec<Curve>,
}

/// A path's curve, for messages: `the path's curve 3`.
struct PathCurveName(usize);

impl std::fmt::Display for PathCurveName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the path's curve {}", self.0)
    }
}

fn invalid_path(message: String) -> InvalidParameter {
    InvalidParameter {
        parameter: "path",
        message,
    }
}

impl SweepPath {
    /// Whether it's closed: one circle, or its last curve ending exactly where its first
    /// starts.
    pub fn is_closed(&self) -> bool {
        match (self.curves.first(), self.curves.last()) {
            (Some(Curve::Circle { .. }), _) => true,
            (Some(first), Some(last)) => match (first.ends(), last.ends()) {
                (Some((start, _)), Some((_, end))) => start == end,
                _ => false,
            },
            _ => false,
        }
    }

    /// Its points, in order, as its history numbers them: each curve's start, and an open
    /// path's last end. A circle has none here; its history's one vertex is the circle's own.
    pub fn points(&self) -> Vec<[f64; 2]> {
        let mut points: Vec<[f64; 2]> = self
            .curves
            .iter()
            .filter_map(|c| c.ends().map(|(start, _)| start))
            .collect();
        if !self.is_closed()
            && let Some((_, end)) = self.curves.last().and_then(Curve::ends)
        {
            points.push(end);
        }
        points
    }

    /// How many vertices its history has: its points, or a circle's one.
    pub fn vertex_count(&self) -> usize {
        match self.curves.first() {
            Some(Curve::Circle { .. }) => 1,
            _ => self.points().len(),
        }
    }

    /// Whether it can be swept along: its plane's frame sound ([`SketchPlane::check`]); at
    /// least one curve and at most [`MAX_FACE_CURVES`]; each curve's values as a profile's
    /// are checked (finite and within a kilometre, a line's and an arc's ends more than OCCT's
    /// tolerance apart, an arc's radius above it and its ends where its angles put them, less
    /// than a turn); a circle only as the whole path; each curve starting exactly where the
    /// one before ends (OCCT would sweep up to a gap, drop the rest, and call the solid valid,
    /// docs/ports/sweep.md, M6.S1's break-it); and each point joining at most two curves (a
    /// path ending on its own middle is a branch). Whether it's smooth, and where it starts,
    /// are the core's rules (§7).
    pub fn check(&self) -> Result<(), InvalidParameter> {
        self.plane.check()?;
        if self.curves.is_empty() {
            return Err(invalid_path("the path has no curve".to_owned()));
        }
        if self.curves.len() > MAX_FACE_CURVES {
            return Err(invalid_path(format!(
                "a path may have at most {MAX_FACE_CURVES} curves, got {}",
                self.curves.len()
            )));
        }
        for (i, c) in self.curves.iter().enumerate() {
            check_curve_at(c, &PathCurveName(i + 1), "path")?;
            if matches!(c, Curve::Circle { .. }) && self.curves.len() > 1 {
                return Err(invalid_path(format!(
                    "the path's curve {} is a circle in a path of {} curves: a circle is a path by itself",
                    i + 1,
                    self.curves.len()
                )));
            }
        }
        for (i, pair) in self.curves.windows(2).enumerate() {
            let (Some((_, end)), Some((start, _))) = (pair[0].ends(), pair[1].ends()) else {
                continue;
            };
            if end != start {
                return Err(invalid_path(format!(
                    "the path's curve {} ends at {end:?}, but curve {} starts at {start:?}: a path's curves follow on",
                    i + 1,
                    i + 2
                )));
            }
        }
        let mut seen: BTreeMap<(u64, u64), usize> = BTreeMap::new();
        for (n, p) in self.points().into_iter().enumerate() {
            let key = (unsigned(p[0]).to_bits(), unsigned(p[1]).to_bits());
            if let Some(before) = seen.insert(key, n + 1) {
                return Err(invalid_path(format!(
                    "the path comes back to its point {before} at {p:?} (its point {}): each of a path's points joins at most two curves",
                    n + 1
                )));
            }
        }
        Ok(())
    }
}

/// That a sweep's request can be made: its path sound ([`SweepPath::check`]), and a
/// placement for each of the profile's loops, at most one for each curve a profile may have,
/// each a finite distance along the path, not below 0, and each the same (the face's one
/// place; a zero is 0 or −0 alike) (the worker compares each with where
/// OCCT places its loop, and how many loops the face has is the worker's to count).
pub fn check_sweep(path: &SweepPath, placements: &[f64]) -> Result<(), InvalidParameter> {
    path.check()?;
    let invalid = |message: String| InvalidParameter {
        parameter: "placements",
        message,
    };
    if placements.is_empty() || placements.len() > MAX_FACE_CURVES {
        return Err(invalid(format!(
            "a sweep places each of the profile's loops, from 1 to {MAX_FACE_CURVES}, got {}",
            placements.len()
        )));
    }
    if let Some((n, &at)) = placements
        .iter()
        .enumerate()
        .find(|(_, at)| !(at.is_finite() && **at >= 0.0))
    {
        return Err(invalid(format!(
            "loop {}'s placement must be a finite distance along the path, not below 0, got {}",
            n + 1,
            format_number(at)
        )));
    }
    // A face is one piece: each of its loops lies where the path crosses its plane inside
    // the outer loop, so each is placed there (each loop's own pipe would otherwise carry
    // a hole from somewhere else).
    if let Some((n, &at)) = placements
        .iter()
        .enumerate()
        .find(|(_, at)| **at != placements[0])
    {
        return Err(invalid(format!(
            "loop {}'s placement is {}, but the outer loop's is {}: a face's loops are swept from one place",
            n + 1,
            format_number(at),
            format_number(placements[0])
        )));
    }
    Ok(())
}

/// A loop of a profile, for messages: its outer loop (0) or a hole, as the face holds them.
pub fn loop_name(index: u32) -> String {
    match index {
        0 => "the profile's outer loop".to_owned(),
        hole => format!("the profile's hole {hole}"),
    }
}

/// OCCT's status for a `BRepOffsetAPI_MakePipeShell` that isn't done (`GetStatus`), by its
/// name, or its number for one Silico doesn't know.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PipeStatus {
    NotDone,
    PlaneNotIntersectGuide,
    ImpossibleContact,
    Unknown { code: u32 },
}

impl PipeStatus {
    /// The bridge's numbers: OCCT's names in order from 1 (done, its 0, is never reported),
    /// and 1000 past OCCT's own number for one Silico doesn't know, which reads back as
    /// OCCT's number.
    pub fn from_code(code: u32) -> Self {
        match code {
            1 => PipeStatus::NotDone,
            2 => PipeStatus::PlaneNotIntersectGuide,
            3 => PipeStatus::ImpossibleContact,
            code => PipeStatus::Unknown {
                code: code.checked_sub(1000).unwrap_or(code),
            },
        }
    }

    /// OCCT's name for it.
    pub fn name(self) -> String {
        match self {
            PipeStatus::NotDone => "PipeNotDone".to_owned(),
            PipeStatus::PlaneNotIntersectGuide => "PlaneNotIntersectGuide".to_owned(),
            PipeStatus::ImpossibleContact => "ImpossibleContact".to_owned(),
            PipeStatus::Unknown { code } => format!("status {code}, unknown to Silico"),
        }
    }
}

/// Every element an input element's fate reports, modified or generated, but its solid.
fn reported(fate: &crate::ElementFate) -> impl Iterator<Item = ElementRef> + '_ {
    fate.modified
        .iter()
        .chain(&fate.generated)
        .map(|r| r.element)
        .filter(|e| e.kind != ElementKind::Solid)
}

/// An input's fates by kind, with their kind.
fn fates_of(input: &InputHistory) -> [(ElementKind, &[crate::ElementFate]); 3] {
    [
        (ElementKind::Face, &input.faces),
        (ElementKind::Edge, &input.edges),
        (ElementKind::Vertex, &input.vertices),
    ]
}

impl History {
    /// What's wrong with a sweep along a path's history (already checked by
    /// [`History::validate`] for its two inputs, the profile's face and the path), if anything,
    /// by docs/ports/sweep.md, §3. With `C` the path's curves, `J` its joints (each point
    /// where two curves meet: all of a closed path's, an open path's but its two ends), and
    /// `E` and `V` the profile's edges and vertices:
    ///
    /// - The profile's face is never kept. On an open path it's modified into the start face
    ///   and generates the end face; on either it generates its solid, exactly one.
    /// - Each profile edge generates a wall face along each curve (`C`) and a section edge at
    ///   each joint (`J`); on an open path it's modified into its start edge and generates
    ///   its end edge too. Each profile vertex generates a rail edge along each curve and a
    ///   vertex at each joint, and on an open path its start and end vertices.
    /// - Each path curve generates the wall face of each profile edge along it (`E`) and the
    ///   rail of each profile vertex (`V`); each joint the section edge of each profile edge
    ///   and the vertex of each profile vertex. An open path's two ends report nothing (they
    ///   are never a source, §3), nor is a path element kept or modified.
    /// - Every face, edge, and vertex of the result is reported by exactly one profile
    ///   element; those along the path (walls, rails, and what lies at a joint) by exactly one
    ///   path element too, and no two of them by the same pair; the start and end, by none.
    /// - The result has exactly those: `C·E` walls and two ends; `C·V` rails, `J·E` section
    ///   edges and the ends' `2E`; `J·V` vertices and the ends' `2V`; and one solid.
    /// - But a profile vertex on an arc's axis (S12b's, a revolve's on its axis): its rail
    ///   along that arc is a point (an edge whose one vertex is the one before), so its
    ///   vertex stays, reported once, at the first point it's at, and the point at the arc's
    ///   end has no vertex of its own, from it or from the path: the result has that many
    ///   fewer vertices. Each vertex's rails are walked from its start, each from the vertex
    ///   before to its own, by the result's topology ([`History::vertex_chain`]).
    ///
    /// `ends` are for M1's polygon sweeps, and are empty here.
    pub fn path_sweep_fault(&self, closed: bool) -> Option<String> {
        let (Some(profile), Some(path)) = (self.inputs.first(), self.inputs.get(1)) else {
            return Some("the sweep's history isn't for a profile and a path".to_owned());
        };
        if !self.ends.start.is_empty() || !self.ends.end.is_empty() {
            return Some(
                "the sweep reports whole-shape ends, but a sweep along a path reports each element's"
                    .to_owned(),
            );
        }
        if profile.faces.len() != 1 {
            return Some(format!(
                "the sweep's profile has {} faces, not one",
                profile.faces.len()
            ));
        }
        let c = path.edges.len();
        let points = path.vertices.len();
        let joints = if closed { c } else { c.saturating_sub(1) };
        if c == 0 || points != (if closed { c } else { c + 1 }) {
            return Some(format!(
                "the path's history has {c} curves and {points} points, which isn't a{} path",
                if closed { " closed" } else { "n open" }
            ));
        }
        let ends = usize::from(!closed);
        let (e, v) = (profile.edges.len(), profile.vertices.len());
        // What each path element claims, and which path element claims it.
        let mut by_path: BTreeMap<ElementRef, ElementRef> = BTreeMap::new();
        for (kind, fates) in fates_of(path) {
            for (n, fate) in fates.iter().enumerate() {
                let what = ElementRef {
                    kind,
                    index: u32::try_from(n + 1).unwrap_or(u32::MAX),
                };
                let end = kind == ElementKind::Vertex && !closed && (n == 0 || n + 1 == points);
                if fate.kept.is_some() || !fate.modified.is_empty() {
                    return Some(format!("the path's {what} is kept or modified"));
                }
                let count = |k: ElementKind| {
                    fate.generated
                        .iter()
                        .filter(|r| r.element.kind == k)
                        .count()
                };
                let want = match (kind, end) {
                    (ElementKind::Edge, _) => [(ElementKind::Face, e), (ElementKind::Edge, v)],
                    (ElementKind::Vertex, false) => {
                        [(ElementKind::Edge, e), (ElementKind::Vertex, v)]
                    }
                    _ => [(ElementKind::Edge, 0), (ElementKind::Vertex, 0)],
                };
                // A joint's vertices may be fewer: a rail that is a point on an arc's axis leaves
                // its vertex at an earlier point (the profile's chain below says which).
                let fewer = |k: ElementKind, n: usize| {
                    if k == ElementKind::Vertex {
                        count(k) <= n
                    } else {
                        count(k) == n
                    }
                };
                let wanted: usize = want
                    .iter()
                    .map(|&(k, n)| if fewer(k, n) { count(k) } else { n })
                    .sum();
                if want.iter().any(|&(k, n)| !fewer(k, n)) || fate.generated.len() != wanted {
                    return Some(format!(
                        "the path's {what} generates {} elements, not {}",
                        fate.generated.len(),
                        want.iter()
                            .map(|(k, n)| format!("{n} {}", k.plural()))
                            .collect::<Vec<_>>()
                            .join(" and ")
                    ));
                }
                for r in &fate.generated {
                    if by_path.insert(r.element, what).is_some() {
                        return Some(format!(
                            "{} is reported for the path's {what} and for another of its elements",
                            r.element
                        ));
                    }
                }
            }
        }
        // Each result element's one profile source, and each (profile, path) pair once.
        // How many of the profile's vertices' points have no vertex of their own.
        let mut collapsed = 0;
        let mut by_profile: BTreeSet<ElementRef> = BTreeSet::new();
        let mut pairs: BTreeSet<(ElementRef, ElementRef)> = BTreeSet::new();
        for (kind, fates) in fates_of(profile) {
            for (n, fate) in fates.iter().enumerate() {
                let what = ElementRef {
                    kind,
                    index: u32::try_from(n + 1).unwrap_or(u32::MAX),
                };
                if fate.kept.is_some() {
                    return Some(format!(
                        "the profile's {what} is kept: a sweep's start is modified, never kept"
                    ));
                }
                let along = |k: ElementKind| {
                    fate.generated
                        .iter()
                        .filter(|r| r.element.kind == k && by_path.contains_key(&r.element))
                        .count()
                };
                let off = |k: ElementKind| {
                    fate.generated
                        .iter()
                        .filter(|r| r.element.kind == k && !by_path.contains_key(&r.element))
                        .count()
                };
                let solids = fate
                    .generated
                    .iter()
                    .filter(|r| r.element.kind == ElementKind::Solid)
                    .count();
                // (modified, its own kind generated off the path (its end), along the path
                // of the next kind up (walls, rails), its own kind along it (at joints),
                // solids), as the rule above.
                let (want, got) = match kind {
                    ElementKind::Face => (
                        (ends, ends, 0, 0, 1),
                        (
                            fate.modified.len(),
                            off(ElementKind::Face),
                            along(ElementKind::Face),
                            0,
                            solids,
                        ),
                    ),
                    ElementKind::Edge => (
                        (ends, ends, c, joints, 0),
                        (
                            fate.modified.len(),
                            off(ElementKind::Edge),
                            along(ElementKind::Face),
                            along(ElementKind::Edge),
                            solids,
                        ),
                    ),
                    _ => (
                        {
                            // Its rails, walked from its start: where one is a point (the
                            // vertex on an arc's axis), its vertex stays, and the point at the
                            // rail's end has none of its own.
                            let (at_joints, at_end) =
                                match self.vertex_chain(fate, &by_path, closed, c) {
                                    Ok(collapsed) => collapsed,
                                    Err(fault) => {
                                        return Some(format!("the profile's {what} {fault}"));
                                    }
                                };
                            collapsed += at_joints + at_end;
                            (ends, ends - at_end, c, joints - at_joints, 0)
                        },
                        (
                            fate.modified.len(),
                            off(ElementKind::Vertex),
                            along(ElementKind::Edge),
                            along(ElementKind::Vertex),
                            solids,
                        ),
                    ),
                };
                let total = got.1 + got.2 + got.3 + got.4;
                if got != want || total != fate.generated.len() {
                    return Some(format!(
                        "the profile's {what} has {} start, {} end, {} along the path, {} at its joints, and {} solids, of {} generated: not the sweep's",
                        got.0,
                        got.1,
                        got.2,
                        got.3,
                        got.4,
                        fate.generated.len()
                    ));
                }
                if let Some(start) = fate
                    .modified
                    .iter()
                    .find(|r| by_path.contains_key(&r.element))
                {
                    return Some(format!(
                        "the profile's {what} starts at {}, which the path reports too",
                        start.element
                    ));
                }
                for element in reported(fate) {
                    if !by_profile.insert(element) {
                        return Some(format!(
                            "{element} is reported for the profile's {what} and for another of its elements"
                        ));
                    }
                    if let Some(&source) = by_path.get(&element)
                        && !pairs.insert((what, source))
                    {
                        return Some(format!(
                            "the profile's {what} and the path's {source} are both the sources of two elements"
                        ));
                    }
                }
            }
        }
        if let Some(lost) = by_path.keys().find(|e| !by_profile.contains(e)) {
            return Some(format!(
                "{lost} is reported for the path but for no element of the profile"
            ));
        }
        let want = (
            c * e + 2 * ends,
            c * v + joints * e + 2 * ends * e,
            (joints * v + 2 * ends * v).saturating_sub(collapsed),
            1,
        );
        let got = (
            self.result.faces as usize,
            self.result.edges as usize,
            self.result.vertices as usize,
            self.result.solids as usize,
        );
        if got != want {
            return Some(format!(
                "the sweep has {got:?} faces, edges, vertices, and solids, but its profile and path make {want:?}"
            ));
        }
        if by_profile.len() != got.0 + got.1 + got.2 {
            return Some(format!(
                "the profile reports {} of the result's {} faces, edges, and vertices",
                by_profile.len(),
                got.0 + got.1 + got.2
            ));
        }
        None
    }
}

impl History {
    /// A profile vertex's chain along the path (`c` curves), by its rails and the result's
    /// topology: from its start (an open path's modified vertex, or a closed path's vertex at
    /// its first point), each rail along curve n (the one the path's curve n claims) runs
    /// from the vertex before to the vertex at point n (the one the path's point n + 1
    /// claims, or an open path's end, off the path), or is a point (its one vertex the one
    /// before: a vertex on an arc's axis), when point n has no vertex of its own; a closed
    /// path's last rail comes back to its first vertex. How many joints, and ends, have no
    /// vertex of their own, or what's wrong.
    fn vertex_chain(
        &self,
        fate: &crate::ElementFate,
        by_path: &BTreeMap<ElementRef, ElementRef>,
        closed: bool,
        c: usize,
    ) -> Result<(usize, usize), String> {
        let path_element = |kind, n: usize| ElementRef {
            kind,
            index: u32::try_from(n).unwrap_or(u32::MAX),
        };
        let claimed_by = |kind, source: Option<ElementRef>| {
            fate.generated
                .iter()
                .find(|r| r.element.kind == kind && by_path.get(&r.element).copied() == source)
                .map(|r| r.element.index)
        };
        // The vertex it has at point k (from 0), if any.
        let at = |k: usize| -> Option<u32> {
            match (closed, k) {
                (false, 0) => fate
                    .modified
                    .iter()
                    .find(|r| r.element.kind == ElementKind::Vertex)
                    .map(|r| r.element.index),
                (false, k) if k == c => claimed_by(ElementKind::Vertex, None),
                (_, k) => claimed_by(
                    ElementKind::Vertex,
                    Some(path_element(ElementKind::Vertex, k + 1)),
                ),
            }
        };
        let ends_of = |edge: u32| -> Result<Vec<u32>, String> {
            let mut ends = (edge as usize)
                .checked_sub(1)
                .and_then(|i| self.topology.edge_vertices.get(i))
                .ok_or_else(|| format!("has a rail, Edge{edge}, the topology doesn't have"))?
                .clone();
            ends.sort_unstable();
            ends.dedup();
            Ok(ends)
        };
        let set = |a: u32, b: u32| {
            let mut ends = vec![a.min(b), a.max(b)];
            ends.dedup();
            ends
        };
        let first = at(0).ok_or("has no vertex where the path starts")?;
        let mut before = first;
        let (mut at_joints, mut at_end) = (0, 0);
        for n in 1..=c {
            let rail = claimed_by(ElementKind::Edge, Some(path_element(ElementKind::Edge, n)))
                .ok_or_else(|| format!("has no rail along the path's Edge{n}"))?;
            let ends = ends_of(rail)?;
            if closed && n == c {
                if ends != set(before, first) {
                    return Err(format!(
                        "has its last rail, Edge{rail}, not from Vertex{before} back to Vertex{first}"
                    ));
                }
                break;
            }
            if ends == [before] {
                if at(n).is_some() {
                    return Err(format!(
                        "has a vertex of its own at the path's point {}, though its rail there, Edge{rail}, is a point",
                        n + 1
                    ));
                }
                if !closed && n == c {
                    at_end += 1;
                } else {
                    at_joints += 1;
                }
                continue;
            }
            let next = at(n).ok_or_else(|| {
                format!(
                    "has no vertex at the path's point {} where its rail Edge{rail} ends",
                    n + 1
                )
            })?;
            if next == before || ends != set(before, next) {
                return Err(format!(
                    "has its rail Edge{rail} not from Vertex{before} to Vertex{next}"
                ));
            }
            before = next;
        }
        Ok((at_joints, at_end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
        Curve::Line { start, end }
    }

    fn path(curves: Vec<Curve>) -> SweepPath {
        SweepPath {
            plane: SketchPlane::Xz,
            curves,
        }
    }

    /// An open L of two lines, and a closed triangle.
    fn open() -> SweepPath {
        path(vec![
            line([0.0, 0.0], [0.0, 10.0]),
            line([0.0, 10.0], [5.0, 10.0]),
        ])
    }

    fn triangle() -> SweepPath {
        path(vec![
            line([0.0, 0.0], [4.0, 0.0]),
            line([4.0, 0.0], [0.0, 3.0]),
            line([0.0, 3.0], [0.0, 0.0]),
        ])
    }

    #[test]
    fn a_paths_points_are_its_curves_starts_and_an_open_ones_last_end() {
        assert!(!open().is_closed());
        assert_eq!(open().points(), [[0.0, 0.0], [0.0, 10.0], [5.0, 10.0]]);
        assert_eq!(open().vertex_count(), 3);
        assert!(triangle().is_closed());
        assert_eq!(triangle().points(), [[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]]);
        assert_eq!(triangle().vertex_count(), 3);
        let ring = path(vec![Curve::Circle {
            center: [0.0, 0.0],
            radius: 2.0,
        }]);
        assert!(ring.is_closed());
        assert!(ring.points().is_empty());
        assert_eq!(ring.vertex_count(), 1);
        assert!(!path(Vec::new()).is_closed());
    }

    #[test]
    fn a_path_that_isnt_one_chain_is_refused_naming_where() {
        assert!(open().check().is_ok());
        assert!(triangle().check().is_ok());
        let refused = |p: SweepPath| p.check().unwrap_err();
        let none = refused(path(Vec::new()));
        assert_eq!(
            (none.parameter, none.message.as_str()),
            ("path", "the path has no curve")
        );
        let gap = refused(path(vec![
            line([0.0, 0.0], [0.0, 10.0]),
            line([0.0, 10.5], [5.0, 10.5]),
        ]));
        assert!(
            gap.message.starts_with("the path's curve 1 ends at"),
            "{}",
            gap.message
        );
        let with_circle = refused(path(vec![
            Curve::Circle {
                center: [0.0, 0.0],
                radius: 2.0,
            },
            line([2.0, 0.0], [2.0, 5.0]),
        ]));
        assert!(with_circle.message.contains("a circle is a path by itself"));
        // A path back on its own middle point: a branch.
        let branch = refused(path(vec![
            line([0.0, 0.0], [0.0, 10.0]),
            line([0.0, 10.0], [5.0, 10.0]),
            line([5.0, 10.0], [0.0, 10.0]),
        ]));
        assert!(
            branch.message.contains("comes back to its point 2"),
            "{}",
            branch.message
        );
        let curve = refused(path(vec![line([0.0, 0.0], [0.0, 0.0])]));
        assert!(
            curve.message.starts_with("the path's curve 1"),
            "{}",
            curve.message
        );
    }

    #[test]
    fn placements_are_one_for_each_loop_finite_not_below_0_and_one_place() {
        let p = open();
        assert!(check_sweep(&p, &[0.0]).is_ok());
        assert!(check_sweep(&p, &[2.5, 2.5, 2.5]).is_ok());
        assert!(check_sweep(&p, &[0.0, -0.0]).is_ok());
        for bad in [
            vec![],
            vec![f64::NAN],
            vec![-1.0],
            vec![f64::INFINITY],
            vec![0.0; MAX_FACE_CURVES + 1],
        ] {
            assert_eq!(
                check_sweep(&p, &bad).unwrap_err().parameter,
                "placements",
                "{bad:?}"
            );
        }
        let apart = check_sweep(&p, &[2.5, 2.5, 3.0]).unwrap_err();
        assert_eq!(apart.parameter, "placements");
        assert_eq!(
            apart.message,
            "loop 3's placement is 3, but the outer loop's is 2.5: a face's loops are swept from one place"
        );
        // The path is checked first.
        assert_eq!(
            check_sweep(&path(Vec::new()), &[0.0])
                .unwrap_err()
                .parameter,
            "path"
        );
    }

    #[test]
    fn a_loop_and_a_pipe_status_are_named() {
        assert_eq!(loop_name(0), "the profile's outer loop");
        assert_eq!(loop_name(2), "the profile's hole 2");
        assert_eq!(PipeStatus::from_code(1), PipeStatus::NotDone);
        assert_eq!(PipeStatus::from_code(2), PipeStatus::PlaneNotIntersectGuide);
        assert_eq!(PipeStatus::from_code(3), PipeStatus::ImpossibleContact);
        assert_eq!(PipeStatus::from_code(1004), PipeStatus::Unknown { code: 4 });
        assert_eq!(PipeStatus::from_code(7), PipeStatus::Unknown { code: 7 });
        assert_eq!(PipeStatus::NotDone.name(), "PipeNotDone");
        assert_eq!(
            PipeStatus::PlaneNotIntersectGuide.name(),
            "PlaneNotIntersectGuide"
        );
        assert_eq!(PipeStatus::ImpossibleContact.name(), "ImpossibleContact");
        assert_eq!(
            PipeStatus::Unknown { code: 4 }.name(),
            "status 4, unknown to Silico"
        );
    }
}
