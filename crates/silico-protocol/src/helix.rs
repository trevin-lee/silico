//! A helix: a profile's face swept along a helix about an axis in its plane, the kernel's
//! request for the helix features (docs/ports/helix.md, section 7.3). The core works out the
//! turns from the document's integers, as a whole number and a part of one, so no
//! floating-point division decides how many edges the path has; the worker builds FreeCAD
//! 1.1.3's angle-0 helix from exactly them and decides nothing (ARCHITECTURE.md, invariant
//! 2). The rules for the values, and for the history a helix reports, live here, so the core
//! refuses a bad request before sending it, the worker refuses it again, and the core refuses
//! a reply that breaks them.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::history::{ElementKind, ElementRef, History, Reported};
use crate::primitive::{InvalidParameter, LENGTH_TOLERANCE, MAX_LENGTH, format_number};
use crate::sweep::{ANGULAR_TOLERANCE, check_point, check_unit};
use crate::vec3::dot;

/// The most path edges, whole turns and a part turn, a helix may have: what the kernel builds
/// well inside the worker's time (docs/ports/helix.md, decision 10). The document's own cap
/// (the gate's) is lower.
pub const MAX_HELIX_TURNS: u32 = 150;

/// How steep a helix may be: its pitch at most this many times its radius, its profile's
/// distance from the axis (the centre of the profile's box, as the kernel's build takes it).
/// OCCT's pipe crashes or hangs on steeper helices of many turns (FreeCAD 1.1.3's too): on
/// the CI VM (2026-12-12), a disc 1 mm from the axis swept 100 turns at a pitch of 628 mm
/// crashed, at 1000 mm hung past two minutes, and at 1e5 mm crashed at 3 turns, where discs
/// at 300 times the distance built, up to 150 turns; polygons of 40 and 500 edges at 149.9
/// times were refused as OCCT's failure after 11 to 13 s, not crashing. The design's own
/// limit for a document is lower, 100 times (docs/ports/helix.md, section 7.2), for the core
/// to check from the solved sketch: this one leaves room for the core's centre and OCCT's
/// box to differ in their last bits, so a helix the core sends is never refused here.
pub const MAX_HELIX_STEEPNESS: f64 = 150.0;

/// The least part of a turn a helix's last turn may be, where it has one: OCCT's pipe builds
/// a shorter one wrong (FreeCAD 1.1.3's too). On the CI VM (2026-12-12), the spring's 4 turns
/// and a part of 3e-6 or 1e-5 built right; of 5e-7 and 1e-6, invalid; and of 1e-7, a valid
/// solid 2.5e-6 of its volume too large, as if its part were 1e-5. FreeCAD drops a part of
/// 1e-7 or less (`Precision::Confusion()`), so between 1e-7 and this it builds them.
pub const MIN_HELIX_PART: f64 = 1e-5;

/// The most side faces a helix may have, its profile's edges times its turns, counted in
/// integers. The kernel worker's time for a helix grows faster than its side faces: on the
/// CI VM (2026-12-12), 4000 took it 12 s as a 40-gon swept 100 turns and 15 s as a 500-gon
/// swept 8, and a 100-gon swept 150 turns (15000) took 58.7 s, near its minute. The 500-gon
/// swept 8 took 31.5 s in the gate on GitHub's hosted runners, past the 30 s allowed there,
/// so the cap is 2000, half of what the CI VM's times would allow (docs/ports/helix.md,
/// section 7.3, *Side faces*).
pub const MAX_HELIX_SIDES: u64 = 2000;

/// The most edges a helix's profile may have, whatever its turns, the core's limit and the
/// kernel's alike (an integer, so no margin between them): a thread's or a spring's profile
/// has a few dozen at most. OCCT's pipe takes time that grows with the square of the
/// profile's edges, one turn of a 1000-gon 1.6 s and of a 3800-gon 24 s on the CI VM
/// (2026-12-12), and one turn of a 4000-gon crashes it (a segfault in
/// `BRepFill_Pipe::MakeShape`, whatever the stack). Within both caps the slowest is a
/// 500-gon swept 4 turns. A cap can be loosened later, never tightened.
pub const MAX_HELIX_PROFILE_EDGES: u32 = 500;

/// Which way a helix turns: by the right-hand rule about the direction it advances in, a
/// thread's words (SolidWorks' and Fusion's Thread; docs/ports/helix.md, decision 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hand {
    /// Counter-clockwise seen with the direction of advance toward the eye, as FreeCAD's
    /// `LeftHanded = False`.
    Right,
    /// Clockwise, seen so.
    Left,
}

/// How many edges a helix's path has, and so how many turns its history numbers: one for
/// each whole turn, and one for a part turn where there is one.
pub fn helix_turns(whole: u32, part: f64) -> u32 {
    whole.saturating_add(u32::from(part > 0.0))
}

fn invalid(parameter: &'static str, message: String) -> InvalidParameter {
    InvalidParameter { parameter, message }
}

/// Whether a helix can be asked for: its axis a point within a kilometre of the origin and a
/// unit direction; its pitch a length above OCCT's tolerance and at most a kilometre; its
/// turns `whole` and then `part` of one (0, or [`MIN_HELIX_PART`] at least and under 1), above
/// none and at most [`MAX_HELIX_TURNS`] edges; and its height, the pitch times the turns, at
/// most a kilometre. Whether the axis lies in the profile's plane depends on the profile, and the
/// worker checks it there ([`check_helix_axis_in_plane`]).
pub fn check_helix(
    origin: [f64; 3],
    direction: [f64; 3],
    pitch: f64,
    whole: u32,
    part: f64,
) -> Result<(), InvalidParameter> {
    check_point("axis", "axis's point", origin)?;
    check_unit("axis", "axis's direction", direction)?;
    if !(pitch > LENGTH_TOLERANCE && pitch <= MAX_LENGTH) {
        return Err(invalid(
            "pitch",
            format!(
                "the helix's pitch must be a length above 1e-7 mm and at most 1e6 mm (a kilometre), got {}",
                format_number(pitch)
            ),
        ));
    }
    if !(part == 0.0 || (MIN_HELIX_PART..1.0).contains(&part)) {
        return Err(invalid(
            "part",
            format!(
                "the helix's part turn must be 0, or at least {} and under 1, got {}: OCCT builds a sliver of a turn wrong",
                format_number(MIN_HELIX_PART),
                format_number(part)
            ),
        ));
    }
    let turns = helix_turns(whole, part);
    if turns == 0 || turns > MAX_HELIX_TURNS {
        return Err(invalid(
            "turns",
            format!(
                "the helix must turn at least once in part and at most {MAX_HELIX_TURNS} times, got {whole} and {} of a turn",
                format_number(part)
            ),
        ));
    }
    let height = pitch * (f64::from(whole) + part);
    if height.is_nan() || height > MAX_LENGTH {
        return Err(invalid(
            "pitch",
            format!(
                "the helix's height, its pitch {} times its {} turns, must be at most 1e6 mm (a kilometre), got {}",
                format_number(pitch),
                format_number(f64::from(whole) + part),
                format_number(height)
            ),
        ));
    }
    Ok(())
}

/// Whether a helix's axis `direction` lies in its profile's plane, whose unit normal is
/// `normal`: square to it within OCCT's angular tolerance, as the kernel's build requires
/// (a twisted extrusion, an axis along the normal, and any between are out:
/// docs/ports/helix.md, decision 5). The core sends a line of the profile's own sketch, in
/// its plane to rounding.
pub fn check_helix_axis_in_plane(
    normal: [f64; 3],
    direction: [f64; 3],
) -> Result<(), InvalidParameter> {
    if dot(direction, normal).abs() <= ANGULAR_TOLERANCE {
        Ok(())
    } else {
        Err(invalid(
            "axis",
            format!(
                "the helix's axis {direction:?} leans out of its profile's plane (normal {normal:?}): it must lie in it"
            ),
        ))
    }
}

/// Whether a helix of `pitch` can sweep a profile whose centre lies `radius` from the axis
/// (along the direction the helix starts in, in the profile's plane, as the kernel's build
/// measures its path's radius): off the axis by more than OCCT's tolerance, and the pitch at
/// most [`MAX_HELIX_STEEPNESS`] times the radius. Whether every point of the profile is off
/// the axis is the core's to check, from the sketch.
pub fn check_helix_steepness(pitch: f64, radius: f64) -> Result<(), InvalidParameter> {
    if radius.is_nan() || radius <= LENGTH_TOLERANCE {
        return Err(invalid(
            "axis",
            format!(
                "the helix's profile must lie off its axis, and its centre lies {} mm from it",
                format_number(radius)
            ),
        ));
    }
    if pitch.is_nan() || pitch > MAX_HELIX_STEEPNESS * radius {
        return Err(invalid(
            "pitch",
            format!(
                "the helix's pitch must be at most {} times its profile's distance from the axis ({} mm), so at most {} mm, got {}: OCCT can't sweep a helix steeper",
                format_number(MAX_HELIX_STEEPNESS),
                format_number(radius),
                format_number(MAX_HELIX_STEEPNESS * radius),
                format_number(pitch)
            ),
        ));
    }
    Ok(())
}

/// Whether a profile of `edges` edges can be swept `turns` turns: at most
/// [`MAX_HELIX_PROFILE_EDGES`] edges, and at most [`MAX_HELIX_SIDES`] side faces.
pub fn check_helix_sides(edges: u32, turns: u32) -> Result<(), InvalidParameter> {
    if edges > MAX_HELIX_PROFILE_EDGES {
        return Err(invalid(
            "faces",
            format!(
                "the helix's profile has {edges} edges, and the kernel sweeps at most {MAX_HELIX_PROFILE_EDGES}: use a simpler profile"
            ),
        ));
    }
    let sides = u64::from(edges) * u64::from(turns);
    if sides <= MAX_HELIX_SIDES {
        Ok(())
    } else {
        Err(invalid(
            "turns",
            format!(
                "the helix's {turns} turns of a profile of {edges} edges make {sides} side faces, and the kernel builds at most {MAX_HELIX_SIDES}: use fewer turns or a simpler profile"
            ),
        ))
    }
}

/// Whether a helix's axis point, `off_plane` from its profile's plane, lies in it: within
/// OCCT's tolerance. (Its direction is checked by [`check_helix_axis_in_plane`].)
pub fn check_helix_axis_point(off_plane: f64) -> Result<(), InvalidParameter> {
    if off_plane <= LENGTH_TOLERANCE {
        Ok(())
    } else {
        Err(invalid(
            "axis",
            format!(
                "the helix's axis must lie in its profile's plane, and its point lies {} mm from it",
                format_number(off_plane)
            ),
        ))
    }
}

/// The kind of element a profile element of `kind` generates as its side in each turn: an
/// edge a face, a vertex an edge.
fn side_kind(kind: ElementKind) -> Option<ElementKind> {
    match kind {
        ElementKind::Edge => Some(ElementKind::Face),
        ElementKind::Vertex => Some(ElementKind::Edge),
        ElementKind::Face | ElementKind::Solid => None,
    }
}

impl History {
    /// What's wrong with a helix's history of `turns` turns (already checked by
    /// [`History::validate`] for its one input, the profile's one face), if anything. The
    /// profile's face, and each of its edges and vertices:
    ///
    /// - is never kept: its start counterpart (on the pipe's first face) is its one
    ///   `modified` element, at position 1;
    /// - generates its counterpart where each turn ends, of its own kind, at the turn's
    ///   number (from 1; the last turn's is its end): an edge or a vertex one for every turn,
    ///   the face only its end, at position `turns`;
    /// - generates its side in each turn, of the next kind up, at the turn's number: an edge
    ///   a face, a vertex an edge; and the face the one solid, at position 1; and nothing
    ///   else.
    ///
    /// So the result has `2 + E · turns` faces, `E · (turns + 1) + V · turns` edges, and
    /// `V · (turns + 1)` vertices for a profile of `E` edges and `V` vertices, and one solid;
    /// `ends` are for M1's polygon sweeps, and are empty here. No result element is reported
    /// twice.
    pub fn helix_fault(&self, turns: u32) -> Option<String> {
        let [input] = self.inputs.as_slice() else {
            return Some(format!(
                "the helix's history has {} inputs, not the profile alone",
                self.inputs.len()
            ));
        };
        if !self.ends.start.is_empty() || !self.ends.end.is_empty() {
            return Some(
                "the helix reports whole-shape ends, but a helix reports each element's".to_owned(),
            );
        }
        if input.faces.len() != 1 || self.result.solids != 1 {
            return Some(format!(
                "the helix sweeps {} faces into {} solids, not one into one",
                input.faces.len(),
                self.result.solids
            ));
        }
        if turns > MAX_HELIX_TURNS {
            return Some(format!(
                "the helix's history is read as {turns} turns, more than the kernel builds ({MAX_HELIX_TURNS})"
            ));
        }
        let every_turn: Vec<u32> = (1..=turns).collect();
        let mut claimed = BTreeSet::new();
        for (kind, fates) in [
            (ElementKind::Face, &input.faces),
            (ElementKind::Edge, &input.edges),
            (ElementKind::Vertex, &input.vertices),
        ] {
            for (n, fate) in fates.iter().enumerate() {
                let what = || format!("{kind:?}{}", n + 1);
                if let Some(kept) = fate.kept {
                    return Some(format!(
                        "{} is kept as {kind:?}{kept}: a helix's start is modified, never kept",
                        what()
                    ));
                }
                let starts: Vec<u32> = fate.modified.iter().map(|r| r.position).collect();
                if starts != [1] {
                    return Some(format!(
                        "{} has start counterparts at {starts:?}, not one at 1",
                        what()
                    ));
                }
                // Each list is sorted by element, not by turn: the turns are compared as a set.
                let at = |of: Option<ElementKind>| -> Vec<u32> {
                    let mut positions: Vec<u32> = fate
                        .generated
                        .iter()
                        .filter(|r| Some(r.element.kind) == of)
                        .map(|r| r.position)
                        .collect();
                    positions.sort_unstable();
                    positions
                };
                let (ends, sides) = (at(Some(kind)), at(side_kind(kind)));
                let solids = at(Some(ElementKind::Solid));
                let (want_ends, want_sides, want_solids) = if kind == ElementKind::Face {
                    (vec![turns], Vec::new(), vec![1])
                } else {
                    (every_turn.clone(), every_turn.clone(), Vec::new())
                };
                if ends.len() + sides.len() + solids.len() != fate.generated.len() {
                    return Some(format!(
                        "{} generates an element neither where a turn ends nor its side",
                        what()
                    ));
                }
                for (got, want, name) in [
                    (ends, want_ends, "turns' ends"),
                    (sides, want_sides, "sides"),
                    (solids, want_solids, "solids"),
                ] {
                    if got != want {
                        return Some(format!(
                            "{} has {name} at turns {got:?}, not {want:?}",
                            what()
                        ));
                    }
                }
                for r in fate.modified.iter().chain(&fate.generated) {
                    if !claimed.insert(r.element) {
                        return Some(format!(
                            "{} is reported for {} and for another element",
                            r.element,
                            what()
                        ));
                    }
                }
            }
        }
        let (e, v, t) = (
            input.edges.len() as u64,
            input.vertices.len() as u64,
            u64::from(turns),
        );
        let want = (2 + e * t, e * (t + 1) + v * t, v * (t + 1));
        let got = (
            u64::from(self.result.faces),
            u64::from(self.result.edges),
            u64::from(self.result.vertices),
        );
        if got != want {
            return Some(format!(
                "the helix has {got:?} faces, edges, and vertices, where {turns} turns of its profile make {want:?}"
            ));
        }
        None
    }

    /// A helix's raw history, as the worker reports it, paired ([`History::paired_helix`]),
    /// checked as any one-input history ([`History::validate`]), and checked by the helix's
    /// rule for `turns` turns ([`History::helix_fault`]): the pairs, or what's wrong. The
    /// core's reader runs this on every reply and keeps the raw history, so what's cached is
    /// the worker's and the pairs are always the running core's; whatever names a helix's
    /// elements pairs it again. The worker runs it too, so a result that isn't a helix turn
    /// by turn is refused as OCCT's failure to sweep one.
    pub fn checked_helix(&self, turns: u32) -> Result<History, String> {
        let paired = self.paired_helix(turns)?;
        paired.validate(1)?;
        match paired.helix_fault(turns) {
            None => Ok(paired),
            Some(fault) => Err(fault),
        }
    }

    /// A helix's history of `turns` turns paired (docs/ports/helix.md, section 7.3), from the
    /// history the worker reports (its *raw* form): OCCT's answers, and what only geometry
    /// can tell. The profile's face is modified into the pipe's first face (position 1), and
    /// generates its last face (position `turns`) and the solid (position 1), as OCCT's pipe
    /// says; each profile edge generates its side face in each turn, at the turn's number, as
    /// the pipe says of it and the path's edge for that turn; each profile vertex is modified
    /// into its start, the first face's vertex at its point (position 1); and nothing else.
    /// Each element as the result has it, through `ShapeFix_Solid`'s reshape.
    ///
    /// Paired, as [`History::helix_fault`] reads it, by the result's topology, turn 0 the
    /// first face:
    ///
    /// - A profile edge is modified into its start, the one edge its side face in turn 1 and
    ///   the first face share (position 1), and generates, where each turn t ends, the one
    ///   edge its side faces in turns t and t + 1 share, or, in the last turn, its side face
    ///   and the last face (position t).
    /// - A profile vertex generates its side in each turn t, the one edge that holds the
    ///   vertex where turn t − 1 ends (its start, for turn 1), lies on a face of turn t, and
    ///   on none of turn t − 1 (position t); and where turn t ends, the side's other vertex
    ///   (position t), the last turn's on the last face.
    ///
    /// The face's history is as sent. What's wrong with the raw form, if the core can't pair
    /// it: the face's first or last face not one, an edge or a vertex kept, an edge modified
    /// or generating anything but one face in each turn, a vertex generating anything or
    /// modified into anything but one vertex, a face reported for two turns or two elements,
    /// a start reported for two vertices, or a pair the topology doesn't give as one element.
    /// Every repeat is refused before anything is paired, and each vertex is walked through
    /// once, so the pairing's work and its pairs are bounded by the reply's lists and the
    /// topology's. That the pairs keep the helix's rule is [`History::helix_fault`]'s to say.
    pub fn paired_helix(&self, turns: u32) -> Result<History, String> {
        if turns == 0 || turns > MAX_HELIX_TURNS {
            return Err(format!(
                "a helix has from 1 to {MAX_HELIX_TURNS} turns, not {turns}"
            ));
        }
        let [input] = self.inputs.as_slice() else {
            return Err(format!(
                "the helix's history has {} inputs, not the profile alone",
                self.inputs.len()
            ));
        };
        let [face] = input.faces.as_slice() else {
            return Err(format!(
                "the helix's profile has {} faces, not one",
                input.faces.len()
            ));
        };
        let only = |list: &[Reported], kind: ElementKind, what: &str| -> Result<u32, String> {
            let found: Vec<u32> = list
                .iter()
                .filter(|r| r.element.kind == kind)
                .map(|r| r.element.index)
                .collect();
            match found.as_slice() {
                [one] => Ok(*one),
                _ => Err(format!(
                    "the profile's face reports {} {what} faces, not one",
                    found.len()
                )),
            }
        };
        let first = only(&face.modified, ElementKind::Face, "first")?;
        let last = only(&face.generated, ElementKind::Face, "last")?;
        // Each face OCCT reports once: the first, the last, and each edge's side in each turn.
        let mut turn_of: BTreeMap<u32, u32> = BTreeMap::new();
        let mut claim = |face: u32, turn: u32, what: &dyn Fn() -> String| {
            if turn_of.insert(face, turn).is_some() {
                Err(format!(
                    "Face{face} is reported for {} and for another",
                    what()
                ))
            } else {
                Ok(())
            }
        };
        claim(first, 0, &|| "the first face".to_owned())?;
        if last == first {
            return Err(format!("Face{last} is both the first face and the last"));
        }
        let mut sides: Vec<Vec<u32>> = Vec::with_capacity(input.edges.len());
        for (i, fate) in (1u32..).zip(&input.edges) {
            if fate.kept.is_some() || !fate.modified.is_empty() {
                return Err(format!(
                    "the profile's Edge{i} reports its start, which the core reads from the result"
                ));
            }
            if let Some(r) = fate
                .generated
                .iter()
                .find(|r| r.element.kind != ElementKind::Face)
            {
                return Err(format!(
                    "the profile's Edge{i} generates {}, but the helix's pipe gives it only faces",
                    r.element
                ));
            }
            if fate.generated.len() as u64 != u64::from(turns) {
                return Err(format!(
                    "the profile's Edge{i} generates {} faces, not one in each of {turns} turns",
                    fate.generated.len()
                ));
            }
            let mut by_turn: Vec<Option<u32>> = vec![None; fate.generated.len()];
            for r in &fate.generated {
                let slot = (r.position as usize)
                    .checked_sub(1)
                    .and_then(|t| by_turn.get_mut(t));
                match slot {
                    Some(slot @ None) => *slot = Some(r.element.index),
                    _ => {
                        return Err(format!(
                            "the profile's Edge{i} generates {} at turn {}, not one face in each of turns 1 to {turns}",
                            r.element, r.position
                        ));
                    }
                }
            }
            let faces: Vec<u32> = by_turn.into_iter().flatten().collect();
            for (t, &side) in (1u32..).zip(&faces) {
                claim(side, t, &|| format!("the profile's Edge{i} in turn {t}"))?;
            }
            sides.push(faces);
        }
        if turn_of.contains_key(&last) {
            return Err(format!(
                "Face{last} is the last face, and reported for another"
            ));
        }
        let mut starts: BTreeMap<u32, u32> = BTreeMap::new();
        for (j, fate) in (1u32..).zip(&input.vertices) {
            let start = match (
                fate.kept,
                fate.modified.as_slice(),
                fate.generated.is_empty(),
            ) {
                (None, [r], true) if r.element.kind == ElementKind::Vertex && r.position == 1 => {
                    r.element.index
                }
                _ => {
                    return Err(format!(
                        "the profile's Vertex{j} reports more than its start, one vertex at position 1, which the core pairs from"
                    ));
                }
            };
            if let Some(k) = starts.insert(start, j) {
                return Err(format!(
                    "Vertex{start} is the start of both the profile's Vertex{k} and its Vertex{j}"
                ));
            }
        }
        // The result's lists, by number; none for a number the topology hasn't.
        let topology = &self.topology;
        let edges_of = |face: u32| -> &[u32] {
            (face as usize)
                .checked_sub(1)
                .and_then(|f| topology.face_edges.get(f))
                .map_or(&[], Vec::as_slice)
        };
        let vertices_of = |edge: u32| -> &[u32] {
            (edge as usize)
                .checked_sub(1)
                .and_then(|e| topology.edge_vertices.get(e))
                .map_or(&[], Vec::as_slice)
        };
        let edge_set = |face: u32| -> BTreeSet<u32> { edges_of(face).iter().copied().collect() };
        // The one edge face `a` shares with face `b`, whose edges are `of_b`.
        let shared = |a: u32, (b, of_b): (u32, &BTreeSet<u32>), what: &dyn Fn() -> String| {
            let found: BTreeSet<u32> = edges_of(a)
                .iter()
                .copied()
                .filter(|e| of_b.contains(e))
                .collect();
            match found.len() {
                1 => Ok(found.into_iter().next().unwrap_or_default()),
                n => Err(format!(
                    "Face{a} and Face{b} share {n} edges, not one, {}",
                    what()
                )),
            }
        };
        let (first_edges, last_edges) = (edge_set(first), edge_set(last));
        let reported = |kind, index, position| Reported {
            element: ElementRef { kind, index },
            position,
        };
        let mut paired = self.clone();
        let [out] = paired.inputs.as_mut_slice() else {
            return Err("the helix's history isn't the profile's alone".to_owned());
        };
        for ((i, fate), faces) in (1u32..).zip(&mut out.edges).zip(&sides) {
            let mut generated = Vec::with_capacity(2 * faces.len());
            // The face before this turn's side, and its edges: the first face's, built once.
            let mut before: (u32, Option<BTreeSet<u32>>) = (first, None);
            for (t, &side) in (1u32..).zip(faces) {
                let of_before = before.1.as_ref().unwrap_or(&first_edges);
                let start = shared(side, (before.0, of_before), &|| {
                    format!("where the profile's Edge{i} starts turn {t}")
                })?;
                if t == 1 {
                    fate.modified = vec![reported(ElementKind::Edge, start, 1)];
                } else {
                    generated.push(reported(ElementKind::Edge, start, t - 1));
                }
                generated.push(reported(ElementKind::Face, side, t));
                before = (side, Some(edge_set(side)));
            }
            let end = shared(before.0, (last, &last_edges), &|| {
                format!("where the profile's Edge{i} ends the last turn")
            })?;
            generated.push(reported(ElementKind::Edge, end, turns));
            generated.sort();
            fate.generated = generated;
        }
        // Each edge's turns: of the faces of each turn it lies on, the first face turn 0.
        let mut edge_turns: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for (&face, &turn) in &turn_of {
            for &edge in edges_of(face) {
                edge_turns.entry(edge).or_default().insert(turn);
            }
        }
        let vertices_on = |edges: &BTreeSet<u32>| -> BTreeSet<u32> {
            edges
                .iter()
                .flat_map(|&e| vertices_of(e).iter().copied())
                .collect()
        };
        let (first_vertices, last_vertices) = (vertices_on(&first_edges), vertices_on(&last_edges));
        if let Some((start, j)) = starts.iter().find(|(v, _)| !first_vertices.contains(v)) {
            return Err(format!(
                "the profile's Vertex{j} starts at Vertex{start}, which isn't on the first face"
            ));
        }
        let mut holders: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (edge, vertices) in (1u32..).zip(&topology.edge_vertices) {
            for &vertex in vertices {
                // Once for each edge, an edge listing its vertex twice (a loop) included.
                let held = holders.entry(vertex).or_default();
                if held.last() != Some(&edge) {
                    held.push(edge);
                }
            }
        }
        // Each vertex where a turn ends walked through once, so the walks are bounded by the
        // topology's lists.
        let mut walked: BTreeSet<u32> = starts.keys().copied().collect();
        for (j, fate) in (1u32..).zip(&mut out.vertices) {
            let Some(&Reported { element, .. }) = fate.modified.first() else {
                continue;
            };
            let mut at = element.index;
            let mut generated = Vec::new();
            for t in 1..=turns {
                let found: Vec<u32> = holders
                    .get(&at)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|e| {
                        edge_turns
                            .get(e)
                            .is_some_and(|on| on.contains(&t) && !on.contains(&(t - 1)))
                    })
                    .collect();
                let [side] = found.as_slice() else {
                    return Err(format!(
                        "the profile's Vertex{j} has {} sides in turn {t}, not one",
                        found.len()
                    ));
                };
                let next = match vertices_of(*side) {
                    [a, b] if *a == at && b != a => *b,
                    [a, b] if *b == at && b != a => *a,
                    _ => {
                        return Err(format!(
                            "the profile's Vertex{j}'s side in turn {t}, Edge{side}, isn't an edge from Vertex{at} to another vertex"
                        ));
                    }
                };
                if !walked.insert(next) {
                    return Err(format!(
                        "Vertex{next} is where the profile's Vertex{j} ends turn {t}, and reported for another"
                    ));
                }
                generated.push(reported(ElementKind::Edge, *side, t));
                generated.push(reported(ElementKind::Vertex, next, t));
                at = next;
            }
            if !last_vertices.contains(&at) {
                return Err(format!(
                    "the profile's Vertex{j} ends its last turn at Vertex{at}, which isn't on the last face"
                ));
            }
            generated.sort();
            fate.generated = generated;
        }
        Ok(paired)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ElementCounts, ElementFate, ElementRef, Ends, InputHistory, Reported};

    const Z: [f64; 3] = [0.0, 0.0, 1.0];

    fn refused(result: Result<(), InvalidParameter>) -> &'static str {
        match result {
            Err(invalid) => invalid.parameter,
            Ok(()) => "accepted",
        }
    }

    #[test]
    fn a_helix_takes_a_pitch_turns_and_a_height_within_their_ranges() {
        let check = |pitch, whole, part| refused(check_helix([0.0; 3], Z, pitch, whole, part));
        assert_eq!(check(5.0, 4, 0.0), "accepted");
        assert_eq!(check(5.0, 0, 0.25), "accepted");
        assert_eq!(check(5.0, 0, MIN_HELIX_PART), "accepted");
        // The pitch: above OCCT's tolerance, at most a kilometre, finite.
        assert_eq!(check(1e-7, 4, 0.0), "pitch");
        assert_eq!(check(1.0000001e-7, 4, 0.0), "accepted");
        assert_eq!(check(0.0, 4, 0.0), "pitch");
        assert_eq!(check(-5.0, 4, 0.0), "pitch");
        assert_eq!(check(1e6, 1, 0.0), "accepted");
        assert_eq!(check(1.0000001e6, 1, 0.0), "pitch");
        assert_eq!(check(f64::NAN, 4, 0.0), "pitch");
        assert_eq!(check(f64::INFINITY, 4, 0.0), "pitch");
        // The part turn: at least 0, under 1, finite.
        assert_eq!(check(5.0, 4, 0.999_999_999), "accepted");
        assert_eq!(check(5.0, 4, 1.0), "part");
        assert_eq!(check(5.0, 4, -1e-9), "part");
        assert_eq!(check(5.0, 4, -0.0), "accepted");
        assert_eq!(check(5.0, 4, f64::NAN), "part");
        // A sliver: under MIN_HELIX_PART, but not none.
        assert_eq!(check(5.0, 4, MIN_HELIX_PART), "accepted");
        assert_eq!(check(5.0, 4, 0.999_999e-5), "part");
        assert_eq!(check(5.0, 4, 1e-7), "part");
        assert_eq!(check(5.0, 0, 1e-9), "part");
        // The turns: above none, at most MAX_HELIX_TURNS edges, a part turn an edge.
        assert_eq!(check(5.0, 0, 0.0), "turns");
        assert_eq!(check(5.0, MAX_HELIX_TURNS, 0.0), "accepted");
        assert_eq!(check(5.0, MAX_HELIX_TURNS - 1, 0.5), "accepted");
        assert_eq!(check(5.0, MAX_HELIX_TURNS, 0.5), "turns");
        assert_eq!(check(5.0, MAX_HELIX_TURNS + 1, 0.0), "turns");
        assert_eq!(check(5.0, u32::MAX, 0.5), "turns");
        // The height, the pitch times the turns: at most a kilometre.
        assert_eq!(check(1e4, 100, 0.0), "accepted");
        assert_eq!(check(1e4, 100, 0.01), "pitch");
    }

    #[test]
    fn a_helix_axis_is_a_point_within_a_kilometre_and_a_unit_direction() {
        let check = |origin, direction| refused(check_helix(origin, direction, 5.0, 4, 0.0));
        assert_eq!(check([1e6, -1e6, 0.0], Z), "accepted");
        assert_eq!(check([1.0000001e6, 0.0, 0.0], Z), "axis");
        assert_eq!(check([f64::NAN, 0.0, 0.0], Z), "axis");
        assert_eq!(check([0.0; 3], [0.0, 0.0, 2.0]), "axis");
        assert_eq!(check([0.0; 3], [0.0; 3]), "axis");
        assert_eq!(check([0.0; 3], [0.0, f64::NAN, 1.0]), "axis");
    }

    #[test]
    fn a_helix_axis_lies_in_its_profiles_plane_to_occts_angular_tolerance() {
        let normal = [0.0, -1.0, 0.0];
        let leaning = |lean: f64| {
            let d = [0.0, lean, 1.0];
            let size = dot(d, d).sqrt();
            refused(check_helix_axis_in_plane(normal, d.map(|c| c / size)))
        };
        assert_eq!(leaning(0.0), "accepted");
        assert_eq!(leaning(1e-15), "accepted");
        assert_eq!(leaning(0.9e-12), "accepted");
        assert_eq!(leaning(1.1e-12), "axis");
        assert_eq!(leaning(1e-9), "axis");
        assert_eq!(leaning(1.0), "axis");
        assert_eq!(
            refused(check_helix_axis_in_plane(normal, [0.0, 1.0, 0.0])),
            "axis"
        );
    }

    #[test]
    fn a_helix_rises_at_most_a_hundred_and_fifty_times_its_radius_a_turn() {
        let check = |pitch, radius| refused(check_helix_steepness(pitch, radius));
        assert_eq!(check(150.0, 1.0), "accepted");
        assert_eq!(check(150.00001, 1.0), "pitch");
        assert_eq!(check(1.5, 0.01), "accepted");
        assert_eq!(check(1.5000001, 0.01), "pitch");
        assert_eq!(check(5.0, f64::NAN), "axis");
        assert_eq!(check(5.0, 1e-7), "axis");
        assert_eq!(check(1e-5, 1.0000001e-7), "accepted");
        assert_eq!(check(f64::NAN, 1.0), "pitch");
    }

    #[test]
    fn a_helix_has_at_most_its_cap_of_side_faces_and_its_axis_point_in_its_plane() {
        assert_eq!(refused(check_helix_sides(40, 50)), "accepted");
        assert_eq!(refused(check_helix_sides(40, 51)), "turns");
        assert_eq!(refused(check_helix_sides(20, 100)), "accepted");
        assert_eq!(refused(check_helix_sides(21, 100)), "turns");
        assert_eq!(refused(check_helix_sides(500, 4)), "accepted");
        assert_eq!(refused(check_helix_sides(500, 5)), "turns");
        assert_eq!(refused(check_helix_sides(501, 1)), "faces");
        assert_eq!(refused(check_helix_sides(4000, 1)), "faces");
        assert_eq!(refused(check_helix_sides(500, u32::MAX)), "turns");
        assert_eq!(refused(check_helix_sides(u32::MAX, u32::MAX)), "faces");
        assert_eq!(refused(check_helix_axis_point(0.0)), "accepted");
        assert_eq!(refused(check_helix_axis_point(1e-7)), "accepted");
        assert_eq!(refused(check_helix_axis_point(1.0000001e-7)), "axis");
        assert_eq!(refused(check_helix_axis_point(f64::NAN)), "axis");
    }

    #[test]
    fn a_part_turn_is_an_edge_of_its_own() {
        assert_eq!(helix_turns(4, 0.0), 4);
        assert_eq!(helix_turns(4, 0.5), 5);
        assert_eq!(helix_turns(0, 1e-9), 1);
        assert_eq!(helix_turns(u32::MAX, 0.5), u32::MAX);
    }

    /// The history a helix of `turns` turns of a profile of `e` edges, each edge i from vertex
    /// i to vertex i + 1 (the last back to 1; one edge, a circle, from its one vertex), keeps
    /// by its rule, numbered as the fake kernel numbers it, with the result's topology by
    /// that numbering: edge i where turn b ends (b 0 the start) is edge b·E + i, vertex j's
    /// side in turn t edge E·(T + 1) + (t − 1)·V + j, vertex j where turn b ends vertex
    /// b·V + j; edge i's side in turn t face (t − 1)·E + i, bounded by its edge where the turn
    /// before ends and where this one does, and its vertices' sides in the turn; the first
    /// face E·T + 1 and the last E·T + 2.
    fn history(e: u32, turns: u32) -> History {
        let v = e;
        let r = |kind, index, position| Reported {
            element: ElementRef { kind, index },
            position,
        };
        let fate = |start, mut generated: Vec<Reported>| {
            generated.sort();
            ElementFate {
                kept: None,
                modified: vec![start],
                generated,
            }
        };
        use ElementKind::{Edge, Face, Solid, Vertex};
        History {
            inputs: vec![InputHistory {
                faces: vec![fate(
                    r(Face, e * turns + 1, 1),
                    vec![r(Face, e * turns + 2, turns), r(Solid, 1, 1)],
                )],
                edges: (1..=e)
                    .map(|i| {
                        fate(
                            r(Edge, i, 1),
                            (1..=turns)
                                .flat_map(|t| [r(Edge, t * e + i, t), r(Face, (t - 1) * e + i, t)])
                                .collect(),
                        )
                    })
                    .collect(),
                vertices: (1..=v)
                    .map(|j| {
                        fate(
                            r(Vertex, j, 1),
                            (1..=turns)
                                .flat_map(|t| {
                                    [
                                        r(Vertex, t * v + j, t),
                                        r(Edge, e * (turns + 1) + (t - 1) * v + j, t),
                                    ]
                                })
                                .collect(),
                        )
                    })
                    .collect(),
            }],
            result: ElementCounts {
                faces: 2 + e * turns,
                edges: e * (turns + 1) + v * turns,
                vertices: v * (turns + 1),
                solids: 1,
            },
            ends: Ends::default(),
            topology: topology(e, turns),
            cells: Vec::new(),
        }
    }

    /// The topology of [`history`]'s numbering.
    fn topology(e: u32, turns: u32) -> crate::Topology {
        let v = e;
        let ends = |i: u32| -> Vec<u32> { if e == 1 { vec![1] } else { vec![i, i % e + 1] } };
        let bound = |b: u32, i: u32| b * e + i;
        let side = |t: u32, j: u32| e * (turns + 1) + (t - 1) * v + j;
        let vertex = |b: u32, j: u32| b * v + j;
        let mut face_edges: Vec<Vec<u32>> = Vec::new();
        for t in 1..=turns {
            for i in 1..=e {
                face_edges.push(
                    [bound(t - 1, i), bound(t, i)]
                        .into_iter()
                        .chain(ends(i).into_iter().map(|j| side(t, j)))
                        .collect(),
                );
            }
        }
        for b in [0, turns] {
            face_edges.push((1..=e).map(|i| bound(b, i)).collect());
        }
        let mut edge_vertices: Vec<Vec<u32>> = Vec::new();
        for b in 0..=turns {
            for i in 1..=e {
                edge_vertices.push(ends(i).into_iter().map(|j| vertex(b, j)).collect());
            }
        }
        for t in 1..=turns {
            for j in 1..=v {
                edge_vertices.push(vec![vertex(t - 1, j), vertex(t, j)]);
            }
        }
        let outer_edges = face_edges
            .iter()
            .map(|list| {
                let mut list = list.clone();
                list.sort_unstable();
                list
            })
            .collect();
        crate::Topology {
            face_edges,
            outer_edges,
            edge_vertices,
            solid_faces: vec![(1..=e * turns + 2).collect()],
        }
    }

    /// `paired`'s raw form, as the worker reports it: the face's as it is, each edge's side
    /// faces alone, and each vertex's start alone.
    fn raw(paired: &History) -> History {
        let mut raw = paired.clone();
        for fate in &mut raw.inputs[0].edges {
            fate.modified.clear();
            fate.generated
                .retain(|r| r.element.kind == ElementKind::Face);
        }
        for fate in &mut raw.inputs[0].vertices {
            fate.generated.clear();
        }
        raw
    }

    #[test]
    fn a_helixs_raw_history_is_paired_by_its_topology_into_its_rule() {
        for (e, turns) in [(1, 1), (1, 4), (2, 3), (4, 4), (3, 30), (4, 1)] {
            let want = history(e, turns);
            assert_eq!(want.validate(1), Ok(()), "{e} edges, {turns} turns");
            let raw = raw(&want);
            assert_ne!(raw, want);
            assert_eq!(
                raw.paired_helix(turns),
                Ok(want.clone()),
                "{e} edges, {turns} turns"
            );
            assert_eq!(
                raw.checked_helix(turns),
                Ok(want),
                "{e} edges, {turns} turns"
            );
        }
        // Read as another number of turns, it's paired into a history the rule refuses, or not
        // paired at all.
        let raw = raw(&history(4, 3));
        assert!(raw.checked_helix(2).is_err());
        assert!(raw.checked_helix(4).is_err());
    }

    /// A change to one element's fate.
    type Change<'a> = dyn Fn(&mut ElementFate) + 'a;

    #[test]
    fn a_raw_history_the_core_cant_pair_is_refused_saying_why() {
        let good = raw(&history(4, 3));
        let pair = |change: &dyn Fn(&mut History)| {
            let mut h = good.clone();
            change(&mut h);
            h.paired_helix(3).map(|_| ()).unwrap_err()
        };
        let r = |kind, index, position| Reported {
            element: ElementRef { kind, index },
            position,
        };
        use ElementKind::{Edge, Face, Vertex};
        assert_eq!(
            good.paired_helix(0).map(|_| ()),
            Err("a helix has from 1 to 150 turns, not 0".to_owned())
        );
        assert_eq!(
            good.paired_helix(MAX_HELIX_TURNS + 1).map(|_| ()),
            Err("a helix has from 1 to 150 turns, not 151".to_owned())
        );
        assert_eq!(
            good.paired_helix(3)
                .unwrap()
                .helix_fault(u32::MAX)
                .as_deref(),
            Some(
                "the helix's history is read as 4294967295 turns, more than the kernel builds (150)"
            )
        );
        assert_eq!(
            pair(&|h| h.inputs.push(InputHistory::default())),
            "the helix's history has 2 inputs, not the profile alone"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].faces.push(ElementFate::default())),
            "the helix's profile has 2 faces, not one"
        );
        // The face's first and last faces, one each and not one face.
        assert_eq!(
            pair(&|h| h.inputs[0].faces[0].modified.clear()),
            "the profile's face reports 0 first faces, not one"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].faces[0]
                .generated
                .retain(|r| r.element.kind != Face)),
            "the profile's face reports 0 last faces, not one"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].faces[0].generated[0].element.index = 13),
            "Face13 is both the first face and the last"
        );
        // Each edge: one face in each turn, nothing else.
        assert_eq!(
            pair(&|h| h.inputs[0].edges[1].kept = Some(2)),
            "the profile's Edge2 reports its start, which the core reads from the result"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].edges[1].modified = vec![r(Edge, 2, 1)]),
            "the profile's Edge2 reports its start, which the core reads from the result"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].edges[0].generated[0] = r(Edge, 5, 1)),
            "the profile's Edge1 generates Edge5, but the helix's pipe gives it only faces"
        );
        assert_eq!(
            pair(&|h| {
                h.inputs[0].edges[0].generated.pop();
            }),
            "the profile's Edge1 generates 2 faces, not one in each of 3 turns"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].edges[0].generated[2].position = 1),
            "the profile's Edge1 generates Face9 at turn 1, not one face in each of turns 1 to 3"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].edges[0].generated[2].position = 4),
            "the profile's Edge1 generates Face9 at turn 4, not one face in each of turns 1 to 3"
        );
        // Each face reported once.
        assert_eq!(
            pair(&|h| h.inputs[0].edges[1].generated[0].element.index = 1),
            "Face1 is reported for the profile's Edge2 in turn 1 and for another"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].edges[1].generated[0].element.index = 13),
            "Face13 is reported for the profile's Edge2 in turn 1 and for another"
        );
        assert_eq!(
            pair(&|h| h.inputs[0].edges[1].generated[0].element.index = 14),
            "Face14 is the last face, and reported for another"
        );
        // Each vertex: its start alone, a vertex at 1, the start of no other.
        let changes: [(usize, &Change<'_>); 6] = [
            (1, &|f: &mut ElementFate| f.kept = Some(1)),
            (2, &|f: &mut ElementFate| f.modified.clear()),
            (3, &|f: &mut ElementFate| f.modified[0].position = 2),
            (4, &|f: &mut ElementFate| f.modified[0] = r(Edge, 4, 1)),
            (1, &|f: &mut ElementFate| f.generated.push(r(Edge, 17, 1))),
            (2, &|f: &mut ElementFate| f.modified.push(r(Vertex, 9, 1))),
        ];
        for (j, change) in changes {
            assert_eq!(
                pair(&|h| change(&mut h.inputs[0].vertices[j - 1])),
                format!(
                    "the profile's Vertex{j} reports more than its start, one vertex at position 1, which the core pairs from"
                )
            );
        }
        assert_eq!(
            pair(&|h| h.inputs[0].vertices[3].modified[0].element.index = 2),
            "Vertex2 is the start of both the profile's Vertex2 and its Vertex4"
        );
        // A start off the first face, or a vertex the walk reaches twice.
        assert_eq!(
            pair(&|h| h.inputs[0].vertices[3].modified[0].element.index = 5),
            "the profile's Vertex4 starts at Vertex5, which isn't on the first face"
        );
    }

    #[test]
    fn a_topology_that_doesnt_give_one_element_for_a_pair_is_refused_naming_it() {
        // 4 edges, 3 turns: faces 1–12 the sides (turn t's (t − 1)·4 + i), 13 the first, 14
        // the last; edges 1–16 where the turns end (b·4 + i), 17–28 the vertices' sides;
        // vertices 1–16.
        let good = raw(&history(4, 3));
        let pair = |change: &dyn Fn(&mut crate::Topology)| {
            let mut h = good.clone();
            change(&mut h.topology);
            h.paired_helix(3).map(|_| ()).unwrap_err()
        };
        // Edge1's side in turn 1 and the first face share nothing, or two edges.
        assert_eq!(
            pair(&|t| t.face_edges[0].retain(|&e| e != 1)),
            "Face1 and Face13 share 0 edges, not one, where the profile's Edge1 starts turn 1"
        );
        assert_eq!(
            pair(&|t| t.face_edges[0].push(2)),
            "Face1 and Face13 share 2 edges, not one, where the profile's Edge1 starts turn 1"
        );
        assert_eq!(
            pair(&|t| t.face_edges[4].retain(|&e| e != 5)),
            "Face5 and Face1 share 0 edges, not one, where the profile's Edge1 starts turn 2"
        );
        assert_eq!(
            pair(&|t| t.face_edges[13].retain(|&e| e != 13)),
            "Face9 and Face14 share 0 edges, not one, where the profile's Edge1 ends the last turn"
        );
        // A face the topology hasn't shares nothing.
        assert_eq!(
            pair(&|t| t.face_edges.truncate(12)),
            "Face1 and Face13 share 0 edges, not one, where the profile's Edge1 starts turn 1"
        );
        // Vertex1's side in turn 1, edge 17: missing, doubled, a point, or on the first face.
        assert_eq!(
            pair(&|t| t.edge_vertices[16] = vec![2, 6]),
            "the profile's Vertex1 has 0 sides in turn 1, not one"
        );
        assert_eq!(
            pair(&|t| {
                t.edge_vertices.push(vec![1, 7]);
                t.face_edges[0].push(29);
            }),
            "the profile's Vertex1 has 2 sides in turn 1, not one"
        );
        assert_eq!(
            pair(&|t| t.edge_vertices[16] = vec![1]),
            "the profile's Vertex1's side in turn 1, Edge17, isn't an edge from Vertex1 to another vertex"
        );
        // A side from the vertex back to itself, which the walk would otherwise take as its
        // own end.
        assert_eq!(
            pair(&|t| t.edge_vertices[16] = vec![1, 1]),
            "the profile's Vertex1's side in turn 1, Edge17, isn't an edge from Vertex1 to another vertex"
        );
        // The walk reaching a vertex twice: Vertex1's side in turn 1 ending where Vertex2's
        // starts.
        assert_eq!(
            pair(&|t| t.edge_vertices[16] = vec![1, 2]),
            "Vertex2 is where the profile's Vertex1 ends turn 1, and reported for another"
        );
        // The last turn ending off the last face: its edges 15 and 16 leaving out vertex 16.
        assert_eq!(
            pair(&|t| {
                t.edge_vertices[14] = vec![15, 14];
                t.edge_vertices[15] = vec![14, 13];
            }),
            "the profile's Vertex4 ends its last turn at Vertex16, which isn't on the last face"
        );
    }

    fn fault(history: &History, turns: u32) -> String {
        history.helix_fault(turns).unwrap_or_default()
    }

    #[test]
    fn a_helix_history_by_its_rule_has_no_fault() {
        for (e, turns) in [(1, 1), (1, 4), (4, 4), (3, 30), (4, 1)] {
            assert_eq!(
                history(e, turns).helix_fault(turns),
                None,
                "{e} edges, {turns} turns"
            );
        }
    }

    #[test]
    fn a_helix_history_off_its_rule_is_faulted() {
        let good = history(4, 3);
        let edit = |change: &dyn Fn(&mut History)| {
            let mut h = good.clone();
            change(&mut h);
            fault(&h, 3)
        };
        assert!(
            fault(&good, 4).contains("Face1 has turns' ends at turns [3], not [4]"),
            "a history of 3 turns read as 4"
        );
        assert!(edit(&|h| h.inputs[0].edges[1].kept = Some(2)).contains("Edge2 is kept as Edge2"),);
        assert!(
            edit(&|h| h.inputs[0].vertices[0].modified.clear())
                .contains("Vertex1 has start counterparts at [], not one at 1")
        );
        assert!(
            edit(&|h| h.inputs[0].edges[0].modified[0].position = 2)
                .contains("Edge1 has start counterparts at [2], not one at 1")
        );
        // A turn's end missing, reported twice, or at a turn the helix hasn't.
        assert!(
            edit(&|h| h.inputs[0].edges[2]
                .generated
                .retain(|r| !(r.element.kind == ElementKind::Edge && r.position == 2)))
            .contains("Edge3 has turns' ends at turns [1, 3], not [1, 2, 3]")
        );
        assert!(
            edit(&|h| {
                for r in &mut h.inputs[0].vertices[3].generated {
                    if r.element.kind == ElementKind::Vertex && r.position == 3 {
                        r.position = 4;
                    }
                }
            })
            .contains("Vertex4 has turns' ends at turns [1, 2, 4], not [1, 2, 3]")
        );
        assert!(
            edit(&|h| {
                for r in &mut h.inputs[0].edges[0].generated {
                    if r.element.kind == ElementKind::Face && r.position == 1 {
                        r.position = 2;
                    }
                }
            })
            .contains("Edge1 has sides at turns [2, 2, 3], not [1, 2, 3]")
        );
        // The face: its end at the last turn, and its one solid.
        assert!(
            edit(&|h| h.inputs[0].faces[0]
                .generated
                .retain(|r| r.element.kind != ElementKind::Solid))
            .contains("Face1 has solids at turns [], not [1]")
        );
        assert!(
            edit(&|h| {
                for r in &mut h.inputs[0].faces[0].generated {
                    if r.element.kind == ElementKind::Face {
                        r.position = 1;
                    }
                }
            })
            .contains("Face1 has turns' ends at turns [1], not [3]")
        );
        // Anything else generated.
        assert!(
            edit(&|h| h.inputs[0].vertices[0].generated.push(Reported {
                element: ElementRef::face(1),
                position: 1,
            }))
            .contains("Vertex1 generates an element neither where a turn ends nor its side")
        );
        // An element reported for two.
        assert!(
            edit(&|h| h.inputs[0].edges[1].modified[0].element = ElementRef::edge(1))
                .contains("Edge1 is reported for Edge2 and for another element")
        );
        assert!(edit(&|h| h.result.solids = 2).contains("not one into one"));
        assert!(edit(&|h| h.inputs.push(InputHistory::default())).contains("has 2 inputs"));
        assert!(edit(&|h| h.ends.start.push(1)).contains("whole-shape ends"));
        assert!(edit(&|h| h.ends.end.push(1)).contains("whole-shape ends"));
        assert!(
            edit(&|h| h.result.edges += 1)
                .contains("the helix has (14, 29, 16) faces, edges, and vertices, where 3 turns of its profile make (14, 28, 16)")
        );
    }
}
