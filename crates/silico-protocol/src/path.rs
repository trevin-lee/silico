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
/// each a finite distance along the path, not below 0 (the worker compares each with where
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
                let wanted: usize = want.iter().map(|(_, n)| n).sum();
                if want.iter().any(|&(k, n)| count(k) != n) || fate.generated.len() != wanted {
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
                        (ends, ends, c, joints, 0),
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
            joints * v + 2 * ends * v,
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
