//! A sweep along a path: a profile's face swept along the curves of another sketch, the
//! kernel's request for the sweep (docs/ports/sweep.md, §7, *The kernel request*). The worker
//! sweeps each of the face's loops with OCCT's `BRepOffsetAPI_MakePipeShell`, set up as
//! FreeCAD's PartDesign Pipe sets it, and decides nothing (ARCHITECTURE.md, invariant 2): the
//! core says where the path starts and where it crosses each loop, and the worker refuses,
//! as data, a loop OCCT would place elsewhere. The worker reports OCCT's history as OCCT gives
//! it, and the core pairs each element's sources from it and the result's topology
//! ([`History::paired_path_sweep`]). The rules for the request's values and for the history
//! the sweep reports live here, so the core refuses a bad request before sending it, the
//! worker refuses it again, and the core refuses a reply that breaks them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::faces::{check_curve_at, unsigned};
use crate::history::{ElementFate, ElementKind, ElementRef, Ends, History, InputHistory, Reported};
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

/// The most curves a sweep's path may have. OCCT's pipe along a path of arcs takes a time
/// that jumps past about a hundred of them: on the CI VM (2026-12-17), a disc along 101 arcs
/// built in 0.05 s and along 105 in 1.44 s, and a profile of 20 arcs along 100 arcs in 0.75
/// s, along 120 in 22.8 s, and along 300 not within the worker's minute; along lines, the
/// time grows with the square of the curves, a disc along 10,000 lines 26.9 s. A path of a
/// hundred curves is far more than a sweep's path has (docs/ports/sweep.md, section 7, *The
/// kernel's caps*). A cap can be loosened later, never tightened.
pub const MAX_SWEEP_PATH_CURVES: usize = 100;

/// The most edges a sweep's profile may have, whatever its path. OCCT's pipe takes a time
/// that grows with the square of the profile's edges: along one line, a 1000-gon took 1.45 s
/// on the CI VM (2026-12-17), a 2000-gon 4.8 s, a 4000-gon 19.1 s, and a 10,000-gon ran past
/// the worker's minute. The helix's cap (`MAX_HELIX_PROFILE_EDGES`), alike.
pub const MAX_SWEEP_PROFILE_EDGES: u32 = 500;

/// The most side faces a sweep may have, its profile's edges times its path's curves,
/// counted in integers. The sweep and its measure together: a profile's arc along a path's
/// arc makes a torus's patch, which takes OCCT's precise measure about 10 ms on the CI VM
/// (2026-12-17), so 2000 of them took 19 to 25 s to measure and 4000 50 s, where 10,000 of
/// any other kind took under a second. At 1000, within the other two caps, the slowest, a
/// square with 496 round holes along two arcs, took 15 s, swept and measured
/// (docs/ports/sweep.md, section 7, *The kernel's caps*). A profile of 250 lines along 250
/// lines (62,500) crashed the worker after 33 s, the M6 milestone review's probe.
pub const MAX_SWEEP_SIDES: u64 = 1000;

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
    /// least one curve and at most [`MAX_SWEEP_PATH_CURVES`]; each curve's values as a profile's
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
        if self.curves.len() > MAX_SWEEP_PATH_CURVES {
            return Err(invalid_path(format!(
                "a path may have at most {MAX_SWEEP_PATH_CURVES} curves, got {}",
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

/// That a sweep's request can be made: its path sound ([`SweepPath::check`]), and its
/// placement a finite distance along the path, not below 0 (the worker compares it with where
/// OCCT places each of the face's loops: a face is one piece, so each of its loops lies where
/// the path crosses its plane inside the outer loop, and each is placed there).
pub fn check_sweep(path: &SweepPath, placement: f64) -> Result<(), InvalidParameter> {
    path.check()?;
    if !(placement.is_finite() && placement >= 0.0) {
        return Err(InvalidParameter {
            parameter: "placement",
            message: format!(
                "a sweep's placement must be a finite distance along the path, not below 0, got {}",
                format_number(placement)
            ),
        });
    }
    Ok(())
}

/// Whether a profile of `edges` edges can be swept along a path of `curves` curves: at most
/// [`MAX_SWEEP_PROFILE_EDGES`] edges (refused at `faces`), and at most [`MAX_SWEEP_SIDES`]
/// side faces, edges times curves, in integers (refused at `path`). The path's own cap is
/// [`SweepPath::check`]'s.
pub fn check_sweep_sides(edges: u32, curves: usize) -> Result<(), InvalidParameter> {
    if edges > MAX_SWEEP_PROFILE_EDGES {
        return Err(InvalidParameter {
            parameter: "faces",
            message: format!(
                "the sweep's profile has {edges} edges, and the kernel sweeps at most {MAX_SWEEP_PROFILE_EDGES}: use a simpler profile"
            ),
        });
    }
    let sides = u64::from(edges).saturating_mul(u64::try_from(curves).unwrap_or(u64::MAX));
    if sides <= MAX_SWEEP_SIDES {
        Ok(())
    } else {
        Err(invalid_path(format!(
            "the sweep's profile of {edges} edges along a path of {curves} curves makes {sides} side faces, and the kernel builds at most {MAX_SWEEP_SIDES}: use a path of fewer curves or a simpler profile"
        )))
    }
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

impl History {
    /// A sweep along a path's raw history, as the worker reports it, paired
    /// ([`History::paired_path_sweep`]), checked as any two-input history
    /// ([`History::validate`]), and checked by the sweep's rule
    /// ([`History::path_sweep_fault`]): the pairs, or what's wrong. The core's reader runs
    /// this on every reply and keeps the raw history, so what's cached is the worker's and
    /// the pairs are always the running core's; whatever names a sweep's elements must pair
    /// it again (M6.S4).
    pub fn checked_path_sweep(&self, closed: bool) -> Result<History, String> {
        let paired = self.paired_path_sweep(closed)?;
        paired.validate(2)?;
        match paired.path_sweep_fault(closed) {
            None => Ok(paired),
            Some(fault) => Err(fault),
        }
    }

    /// A sweep along a path's history paired (docs/ports/sweep.md, §3), from the history the
    /// worker reports, which is OCCT's alone (its *raw* form): the profile's face as input 0
    /// and the path as input 1 (its curves as edges, its points as vertices, [`SweepPath`]),
    /// each element kept if the result has it unchanged, and generating what OCCT's makers
    /// say it generated, each at its place in their answer: a profile edge its walls (faces),
    /// a profile vertex its rails (edges), a path curve its walls (faces), and a path point
    /// its section edges (every point, an open path's ends too); and, on an open path, the
    /// start and end faces as the history's `ends`, one each. Nothing else.
    ///
    /// Paired, as [`History::path_sweep_fault`] reads it, by the result's topology:
    ///
    /// - The profile's face is modified into the start face and generates the end face
    ///   (each at position 1), and generates each solid.
    /// - A profile edge generates its section edge at each point: the one of that point's
    ///   that bounds one of its walls; at an open path's start it's modified into it, and at
    ///   its end generates it, each at position 1, and at a joint at the joint's number
    ///   along the path (a closed path's point k, from 1, is joint k; an open path's is
    ///   k − 1).
    /// - A profile vertex generates its vertex at each point, as an edge does: the one its
    ///   rails and that point's section edges share. A vertex on an arc's axis, whose rail
    ///   there is a point, stays where it is: it's reported once, at the first point it's
    ///   at.
    /// - A path curve generates the rails that bound its walls, each at the place of its
    ///   profile vertex.
    /// - A joint (each point but an open path's two ends, which report nothing) keeps its
    ///   section edges and generates the vertices where the rails cross them, each at the
    ///   place of its profile vertex, but a vertex an earlier point has.
    ///
    /// The paired history has no `ends`. What's wrong with the raw form, if the core can't
    /// pair it: an element of a kind OCCT doesn't generate from it, an element modified,
    /// ends on a closed path, a path whose points don't fit its curves, an element reported
    /// for two of the profile's elements or two of the path's, or an element the topology
    /// doesn't have. So each element is paired once, and the pairing's work and its pairs are
    /// bounded by the reply's lists and the topology's. That the pairs keep the sweep's rule is
    /// [`History::path_sweep_fault`]'s to say.
    pub fn paired_path_sweep(&self, closed: bool) -> Result<History, String> {
        let (Some(profile), Some(path), 2) =
            (self.inputs.first(), self.inputs.get(1), self.inputs.len())
        else {
            return Err("the sweep's history isn't for a profile and a path".to_owned());
        };
        let [face] = profile.faces.as_slice() else {
            return Err(format!(
                "the sweep's profile has {} faces, not one",
                profile.faces.len()
            ));
        };
        let c = path.edges.len();
        let points = path.vertices.len();
        if c == 0 || points != (if closed { c } else { c + 1 }) {
            return Err(format!(
                "the path's history has {c} curves and {points} points, which isn't a{} path",
                if closed { " closed" } else { "n open" }
            ));
        }
        if closed && (!self.ends.start.is_empty() || !self.ends.end.is_empty()) {
            return Err("a sweep along a closed path reports a start or an end face".to_owned());
        }
        // What OCCT says each element generated: one kind, never modified.
        let raw = |source: &str, fate: &ElementFate, kind: ElementKind| {
            if !fate.modified.is_empty() {
                return Err(format!(
                    "{source} is modified, which OCCT's sweep never says"
                ));
            }
            match fate.generated.iter().find(|r| r.element.kind != kind) {
                Some(r) => Err(format!(
                    "{source} generates {}, but OCCT's sweep gives it only {}",
                    r.element,
                    kind.plural()
                )),
                None => Ok(fate.generated.clone()),
            }
        };
        if !face.generated.is_empty() || !face.modified.is_empty() {
            return Err(
                "the profile's face reports what it became, which its start and end say".to_owned(),
            );
        }
        let number = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let element = |kind, index| ElementRef { kind, index };
        let reported = |element, position| Reported { element, position };
        let walls: Vec<Vec<Reported>> = profile
            .edges
            .iter()
            .enumerate()
            .map(|(i, f)| {
                raw(
                    &format!("the profile's Edge{}", i + 1),
                    f,
                    ElementKind::Face,
                )
            })
            .collect::<Result<_, _>>()?;
        let rails: Vec<Vec<Reported>> = profile
            .vertices
            .iter()
            .enumerate()
            .map(|(j, f)| {
                raw(
                    &format!("the profile's Vertex{}", j + 1),
                    f,
                    ElementKind::Edge,
                )
            })
            .collect::<Result<_, _>>()?;
        let curve_walls: Vec<Vec<Reported>> = path
            .edges
            .iter()
            .enumerate()
            .map(|(k, f)| raw(&format!("the path's Edge{}", k + 1), f, ElementKind::Face))
            .collect::<Result<_, _>>()?;
        let sections: Vec<Vec<Reported>> = path
            .vertices
            .iter()
            .enumerate()
            .map(|(k, f)| raw(&format!("the path's Vertex{}", k + 1), f, ElementKind::Edge))
            .collect::<Result<_, _>>()?;
        if let Some(n) = path
            .edges
            .iter()
            .chain(&path.vertices)
            .position(|f| f.kept.is_some())
        {
            let what = if n < c {
                format!("Edge{}", n + 1)
            } else {
                format!("Vertex{}", n - c + 1)
            };
            return Err(format!("the path's {what} is kept"));
        }
        // Each element OCCT's makers report once on each side, as the rule has it
        // ([`History::path_sweep_fault`]): so each is paired once, and the pairs and the work
        // stay bounded by the reply's lists and the topology's, however a reply repeats one.
        let once = |side: &str, lists: [(&str, &[Vec<Reported>]); 2]| -> Result<(), String> {
            let mut seen = BTreeSet::new();
            for (word, lists) in lists {
                for (n, list) in (1u32..).zip(lists) {
                    if let Some(r) = list.iter().find(|r| !seen.insert(r.element)) {
                        return Err(format!(
                            "{} is reported for the {side}'s {word}{n} and for another of its elements",
                            r.element
                        ));
                    }
                }
            }
            Ok(())
        };
        once("profile", [("Edge", &walls), ("Vertex", &rails)])?;
        once("path", [("Edge", &curve_walls), ("Vertex", &sections)])?;
        let topology = &self.topology;
        let face_edges = |face: u32| {
            (face as usize)
                .checked_sub(1)
                .and_then(|i| topology.face_edges.get(i))
                .ok_or_else(|| format!("Face{face} isn't in the result's topology"))
        };
        let edge_vertices = |edge: u32| {
            (edge as usize)
                .checked_sub(1)
                .and_then(|i| topology.edge_vertices.get(i))
                .ok_or_else(|| format!("Edge{edge} isn't in the result's topology"))
        };
        // The edges bounding these faces; the vertices bounding these edges.
        let edges_of = |faces: &[Reported]| -> Result<BTreeSet<u32>, String> {
            let mut found = BTreeSet::new();
            for r in faces {
                found.extend(face_edges(r.element.index)?);
            }
            Ok(found)
        };
        let vertices_of = |edges: &[Reported]| -> Result<BTreeSet<u32>, String> {
            let mut found = BTreeSet::new();
            for r in edges {
                found.extend(edge_vertices(r.element.index)?);
            }
            Ok(found)
        };
        let section_vertices: Vec<BTreeSet<u32>> = sections
            .iter()
            .map(|s| vertices_of(s))
            .collect::<Result<_, _>>()?;
        // The point each section edge lies at, and the first each section vertex lies at; the
        // profile's vertex each rail is from, and the first whose rails end at each vertex.
        let mut section_at: BTreeMap<u32, usize> = BTreeMap::new();
        for (k, at) in sections.iter().enumerate() {
            section_at.extend(at.iter().map(|r| (r.element.index, k)));
        }
        let mut first_point: BTreeMap<u32, usize> = BTreeMap::new();
        for (k, here) in section_vertices.iter().enumerate() {
            for &v in here {
                first_point.entry(v).or_insert(k);
            }
        }
        let mut rail_of: BTreeMap<u32, usize> = BTreeMap::new();
        for (j, rails) in rails.iter().enumerate() {
            rail_of.extend(rails.iter().map(|r| (r.element.index, j)));
        }
        let is_end = |k: usize| !closed && (k == 0 || k + 1 == points);
        // How what lies at point k relates to the profile's element: an open path's start
        // modified, everything else generated, at an end's 1 or a joint's number.
        let at_point = |k: usize| -> (bool, u32) {
            let position = if closed {
                k + 1
            } else if is_end(k) {
                1
            } else {
                k
            };
            (!closed && k == 0, number(position))
        };
        let fate =
            |kept: Option<u32>, mut modified: Vec<Reported>, mut generated: Vec<Reported>| {
                modified.sort();
                generated.sort();
                ElementFate {
                    kept,
                    modified,
                    generated,
                }
            };

        // The profile's face: its start and end, and its solids.
        let mut generated: Vec<Reported> = (1..=self.result.solids)
            .map(|s| reported(element(ElementKind::Solid, s), 1))
            .collect();
        generated.extend(
            self.ends
                .end
                .iter()
                .map(|&f| reported(element(ElementKind::Face, f), 1)),
        );
        let modified = self
            .ends
            .start
            .iter()
            .map(|&f| reported(element(ElementKind::Face, f), 1))
            .collect();
        let faces = vec![fate(face.kept, modified, generated)];

        // The profile's edges: their walls, and their section edges at each point.
        let mut edges = Vec::with_capacity(walls.len());
        for (i, walls) in walls.iter().enumerate() {
            let bounding = edges_of(walls)?;
            let (mut modified, mut generated) = (Vec::new(), walls.clone());
            for &edge in &bounding {
                let Some(&k) = section_at.get(&edge) else {
                    continue;
                };
                let (start, position) = at_point(k);
                let r = reported(element(ElementKind::Edge, edge), position);
                if start {
                    modified.push(r)
                } else {
                    generated.push(r)
                }
            }
            edges.push(fate(profile.edges[i].kept, modified, generated));
        }

        // The profile's vertices: their rails, and their vertices at each point, each once,
        // at the first point it's at (a rail that is a point leaves it where it was).
        let mut rail_vertices = Vec::with_capacity(rails.len());
        let mut vertices = Vec::with_capacity(rails.len());
        for (j, rails) in rails.iter().enumerate() {
            let ends = vertices_of(rails)?;
            let (mut modified, mut generated) = (Vec::new(), rails.clone());
            for &v in &ends {
                let Some(&k) = first_point.get(&v) else {
                    continue;
                };
                let (start, position) = at_point(k);
                let r = reported(element(ElementKind::Vertex, v), position);
                if start {
                    modified.push(r)
                } else {
                    generated.push(r)
                }
            }
            vertices.push(fate(profile.vertices[j].kept, modified, generated));
            rail_vertices.push(ends);
        }

        // The path's curves: their walls, and the rails that bound them.
        let mut path_edges = Vec::with_capacity(c);
        for walls in &curve_walls {
            let bounding = edges_of(walls)?;
            let mut generated = walls.clone();
            generated.extend(bounding.iter().filter_map(|&edge| {
                rail_of
                    .get(&edge)
                    .map(|&j| reported(element(ElementKind::Edge, edge), number(j + 1)))
            }));
            path_edges.push(fate(None, Vec::new(), generated));
        }

        // The path's points: a joint's section edges, and the vertices where the rails cross
        // them but those an earlier point has; an end's nothing.
        // Each vertex where the rails cross a joint's section edges goes with the first
        // profile vertex whose rails end at it.
        let mut first_rail: BTreeMap<u32, usize> = BTreeMap::new();
        for (j, ends) in rail_vertices.iter().enumerate() {
            for &v in ends {
                first_rail.entry(v).or_insert(j);
            }
        }
        let mut path_vertices = Vec::with_capacity(points);
        for (k, here) in section_vertices.iter().enumerate() {
            let mut generated = Vec::new();
            if !is_end(k) {
                generated.extend(sections[k].iter().copied());
                generated.extend(here.iter().filter_map(|&v| {
                    let j = first_rail.get(&v)?;
                    (first_point.get(&v) == Some(&k))
                        .then(|| reported(element(ElementKind::Vertex, v), number(j + 1)))
                }));
            }
            path_vertices.push(fate(None, Vec::new(), generated));
        }

        Ok(History {
            inputs: vec![
                InputHistory {
                    faces,
                    edges,
                    vertices,
                },
                InputHistory {
                    faces: Vec::new(),
                    edges: path_edges,
                    vertices: path_vertices,
                },
            ],
            result: self.result,
            ends: Ends::default(),
            topology: self.topology.clone(),
            cells: self.cells.clone(),
        })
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
    /// The paired history has no `ends` (the raw history's are the profile face's start and
    /// end here).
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
        // What it generates of each kind for each path element (or none), the first of each,
        // read once: a lookup at each point, so a chain costs its fate's length, not its
        // length times the path's.
        let mut claimed: BTreeMap<(ElementKind, Option<ElementRef>), u32> = BTreeMap::new();
        for r in &fate.generated {
            claimed
                .entry((r.element.kind, by_path.get(&r.element).copied()))
                .or_insert(r.element.index);
        }
        let claimed_by = |kind, source: Option<ElementRef>| claimed.get(&(kind, source)).copied();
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
        // A rail's ends, as the topology lists them (validated: no repeats), read in place.
        let ends_of = |edge: u32| -> Result<&[u32], String> {
            (edge as usize)
                .checked_sub(1)
                .and_then(|i| self.topology.edge_vertices.get(i))
                .map(Vec::as_slice)
                .ok_or_else(|| format!("has a rail, Edge{edge}, the topology doesn't have"))
        };
        // Whether a rail's ends are a and b (one vertex, where they're one).
        let joins = |ends: &[u32], a: u32, b: u32| {
            if a == b {
                ends == [a]
            } else {
                ends.len() == 2 && ends.contains(&a) && ends.contains(&b)
            }
        };
        let first = at(0).ok_or("has no vertex where the path starts")?;
        let mut before = first;
        let (mut at_joints, mut at_end) = (0, 0);
        for n in 1..=c {
            let rail = claimed_by(ElementKind::Edge, Some(path_element(ElementKind::Edge, n)))
                .ok_or_else(|| format!("has no rail along the path's Edge{n}"))?;
            let ends = ends_of(rail)?;
            if closed && n == c {
                if !joins(ends, before, first) {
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
            if next == before || !joins(ends, before, next) {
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
    fn a_path_takes_a_hundred_curves_and_no_more() {
        // A zigzag of `n` lines, each point used once.
        let zigzag = |n: usize| {
            let at = |k: usize| [k as f64, (k % 2) as f64];
            path((0..n).map(|k| line(at(k), at(k + 1))).collect())
        };
        assert_eq!(MAX_SWEEP_PATH_CURVES, 100);
        assert!(zigzag(100).check().is_ok());
        let over = zigzag(101).check().unwrap_err();
        assert_eq!(over.parameter, "path");
        assert_eq!(over.message, "a path may have at most 100 curves, got 101");
    }

    #[test]
    fn a_profile_of_five_hundred_edges_and_a_thousand_side_faces_and_no_more_is_swept() {
        let refused = |edges: u32, curves: usize| match check_sweep_sides(edges, curves) {
            Ok(()) => "accepted",
            Err(invalid) => invalid.parameter,
        };
        assert_eq!((MAX_SWEEP_PROFILE_EDGES, MAX_SWEEP_SIDES), (500, 1000));
        assert_eq!(refused(500, 2), "accepted");
        assert_eq!(refused(500, 3), "path");
        assert_eq!(refused(10, 100), "accepted");
        assert_eq!(refused(11, 100), "path");
        assert_eq!(refused(100, 10), "accepted");
        assert_eq!(refused(101, 10), "path");
        assert_eq!(refused(1, 1000), "accepted");
        assert_eq!(refused(1, 1001), "path");
        assert_eq!(refused(501, 1), "faces");
        assert_eq!(refused(250, 250), "path");
        // No overflow at either end's extreme.
        assert_eq!(refused(500, usize::MAX), "path");
        assert_eq!(refused(u32::MAX, 1), "faces");
        assert_eq!(
            check_sweep_sides(250, 5).unwrap_err().message,
            "the sweep's profile of 250 edges along a path of 5 curves makes 1250 side faces, and the kernel builds at most 1000: use a path of fewer curves or a simpler profile"
        );
        assert_eq!(
            check_sweep_sides(501, 1).unwrap_err().message,
            "the sweep's profile has 501 edges, and the kernel sweeps at most 500: use a simpler profile"
        );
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
    fn the_placement_is_finite_and_not_below_0() {
        let p = open();
        assert!(check_sweep(&p, 0.0).is_ok());
        assert!(check_sweep(&p, -0.0).is_ok());
        assert!(check_sweep(&p, 2.5).is_ok());
        assert!(check_sweep(&p, f64::MIN_POSITIVE / 2.0).is_ok());
        for bad in [
            f64::NAN,
            -1.0,
            -f64::MIN_POSITIVE,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert_eq!(
                check_sweep(&p, bad).unwrap_err().parameter,
                "placement",
                "{bad:?}"
            );
        }
        assert_eq!(
            check_sweep(&p, -1.0).unwrap_err().message,
            "a sweep's placement must be a finite distance along the path, not below 0, got -1"
        );
        // The path is checked first.
        assert_eq!(
            check_sweep(&path(Vec::new()), f64::NAN)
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
