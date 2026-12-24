//! What reading a STEP file gives (docs/ports/step-import.md, *The worker*): the solids the
//! file states, each counted at each place its assembly puts it and each either one sound
//! solid or what came instead, so that a solid that fails keeps its number and those after it
//! keep theirs; and what isn't a solid, counted. The STEP worker reads the file's bytes and
//! says what came as data; the words are here, for the core.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    Description, ElementCounts, InvalidParameter, MAX_LENGTH, Refusal, ShapeData, ShapeSummary,
    Topology, format_number, format_significant,
};

/// The most bytes a STEP file may have: read at once, it takes some twenty times as many of
/// the worker's memory.
pub const MAX_STEP_FILE: usize = 256 * 1024 * 1024;

/// The most solids a STEP file may come to, each counted at each place its assembly puts it:
/// an assembly that holds a box twice, that one twice, and so on, comes to 2ⁿ of them in a
/// few kilobytes.
pub const MAX_STEP_SOLIDS: u32 = 1000;

/// The largest coordinate a STEP file's points may have, either way, in the file's own unit:
/// a kilometre in micrometres. Good files hold points far from their parts (a line's origin
/// 4 km away in one of NIST's), so this only keeps from OCCT the numbers it hangs or crashes
/// on; the solids themselves are held to a kilometre once they're read ([`SolidFault`]).
pub const MAX_STEP_COORDINATE: f64 = 1e9;

/// The largest tolerance an element of a solid read may have, in millimetres: as far as
/// healing may loosen one (`read.maxprecision.val`). OCCT calls valid a solid whose vertex
/// has one of 10¹⁵.
pub const MAX_STEP_TOLERANCE: f64 = 1.0;

/// Refused, unless a STEP file of `bytes` bytes may be read.
pub fn check_step_file(bytes: usize) -> Result<(), InvalidParameter> {
    if bytes <= MAX_STEP_FILE {
        return Ok(());
    }
    Err(InvalidParameter {
        parameter: "file",
        message: format!(
            "the STEP file is {bytes} bytes, more than the {MAX_STEP_FILE} Silico reads"
        ),
    })
}

/// A STEP file read ([`crate::Op::ReadStep`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRead {
    /// Each solid the file states, once for each place its assembly puts it, in the order
    /// OCCT's reader comes to them: a solid's number is its place here, from 1.
    pub solids: Vec<StepSolid>,
    /// What came in no solid.
    pub loose: StepLoose,
    /// Solids the file states that came to no place: in no product, or in one an assembly
    /// says it uses without saying where.
    pub unplaced: u64,
    /// The solids and shells the file holds as triangles, which aren't read.
    pub triangulated: u32,
    /// The other files it names, which are never opened.
    pub other_files: u32,
}

/// One solid a STEP file states, at one of its places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSolid {
    /// Its entity's number in the file (`#214`), 0 if OCCT made it of something the file
    /// doesn't call a solid.
    pub entity: u32,
    /// Its product's name, empty if it's in none or that has none; anything that isn't UTF-8
    /// replaced.
    pub product: String,
    pub came: StepCame,
}

/// What came of a solid a STEP file states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StepCame {
    /// One solid, closed, valid, of a volume above 0, within a kilometre, no tolerance past
    /// [`MAX_STEP_TOLERANCE`].
    Solid(Box<ReadSolid>),
    /// One solid that isn't sound.
    Faulty(SolidFault),
    /// Not one solid: what it came as, all 0 if as nothing.
    Otherwise(StepLoose),
}

/// A solid read: its shape, its measures, each element described, and how they bound each
/// other, which together are what an imported element's name is a number in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadSolid {
    pub shape: ShapeData,
    pub summary: ShapeSummary,
    pub description: Description,
    pub topology: Topology,
}

/// Why a solid read isn't sound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SolidFault {
    /// A shell of it has a free edge.
    Open,
    /// OCCT's `BRepCheck_Analyzer` finds it invalid.
    Invalid,
    /// Its volume isn't above 0, or isn't a number.
    Volume { volume: f64 },
    /// It reaches `distance` mm from the origin along an axis, past a kilometre.
    Far { distance: f64 },
    /// An element of it has a tolerance past [`MAX_STEP_TOLERANCE`].
    Tolerance { tolerance: f64 },
    /// The kernel refused it, or an element of it: its B-rep, or a measure of it.
    Refused(Box<Refusal>),
}

/// Shapes counted: each solid; each shell in no solid, face in no shell, wire in no face,
/// edge in no wire, and vertex in no edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepLoose {
    pub solids: u64,
    pub shells: u64,
    pub faces: u64,
    pub wires: u64,
    pub edges: u64,
    pub vertices: u64,
}

/// Why a STEP file isn't read at all. Entities are by their number in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StepFault {
    /// OCCT's reader finds no STEP in it, or none it can parse.
    NotStep,
    /// A point with a coordinate that isn't a finite number, or is past
    /// [`MAX_STEP_COORDINATE`].
    FarPoint { entity: u32, value: f64 },
    /// An assembly or a representation that holds itself.
    HoldsItself { entity: u32 },
    /// A placement that scales what it places, by `scale`: OCCT places it unscaled.
    Scales { entity: u32, scale: f64 },
    /// A placement that mirrors what it places: OCCT places it unmirrored.
    Mirrors { entity: u32 },
    /// A solid whose lengths have no unit: `entity`, the solid's.
    NoLengthUnit { entity: u32 },
    /// A solid whose angles have no unit, in a file that states one (`angle`, the entity: a
    /// cone, or a curve or surface cut at an angle).
    NoAngleUnit { entity: u32, angle: u32 },
    /// The solids come to more than [`MAX_STEP_SOLIDS`].
    TooManySolids { solids: u64 },
    /// Marked where they stand, the solids that failed change the order of the rest, so
    /// nothing can be numbered.
    Unnumbered,
}

impl StepLoose {
    /// Whether it's one solid and nothing else.
    pub fn is_one_solid(&self) -> bool {
        *self
            == StepLoose {
                solids: 1,
                ..StepLoose::default()
            }
    }
}

/// `2 shells and 14 edges`, or `nothing`.
impl fmt::Display for StepLoose {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let counts: Vec<String> = [
            (self.solids, "solid", "solids"),
            (self.shells, "shell", "shells"),
            (self.faces, "face", "faces"),
            (self.wires, "wire", "wires"),
            (self.edges, "edge", "edges"),
            (self.vertices, "vertex", "vertices"),
        ]
        .into_iter()
        .filter(|&(n, ..)| n > 0)
        .map(|(n, one, many)| format!("{n} {}", if n == 1 { one } else { many }))
        .collect();
        match counts.as_slice() {
            [] => write!(f, "nothing"),
            [one] => write!(f, "{one}"),
            [first, last] => write!(f, "{first} and {last}"),
            [rest @ .., last] => write!(f, "{}, and {last}", rest.join(", ")),
        }
    }
}

/// `isn't closed: …`, said of the solid.
impl fmt::Display for SolidFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SolidFault::Open => write!(
                f,
                "isn't closed: a face of it is missing, or doesn't meet the next"
            ),
            SolidFault::Invalid => write!(f, "isn't valid, even healed"),
            SolidFault::Volume { volume } => {
                write!(
                    f,
                    "has a volume of {} mm³, which isn't above 0",
                    format_significant(*volume)
                )
            }
            SolidFault::Far { distance } => write!(
                f,
                "reaches {} mm from the origin, past {} mm",
                format_significant(*distance),
                format_number(MAX_LENGTH)
            ),
            SolidFault::Tolerance { tolerance } => write!(
                f,
                "has a tolerance of {} mm, past {} mm",
                format_significant(*tolerance),
                format_number(MAX_STEP_TOLERANCE)
            ),
            SolidFault::Refused(refusal) => write!(
                f,
                "can't be used: {}",
                refusal
                    .describe(None, &|element| element.to_string())
                    .message
            ),
        }
    }
}

impl StepFault {
    /// What it says, and what to try.
    pub fn describe(&self) -> (String, String) {
        const EXPORT: &str = "export the file again as STEP (AP203, AP214, or AP242)";
        match self {
            StepFault::NotStep => (
                "the file isn't a STEP file Silico can read".to_owned(),
                EXPORT.to_owned(),
            ),
            StepFault::FarPoint { entity, value } => (
                if value.is_finite() {
                    format!(
                        "the STEP file's point #{entity} has a coordinate of {}, past {}",
                        format_significant(*value),
                        format_number(MAX_STEP_COORDINATE)
                    )
                } else {
                    format!(
                        "the STEP file's point #{entity} has a coordinate that isn't a finite \
                         number ({value})"
                    )
                },
                format!("the file is damaged: {EXPORT}"),
            ),
            StepFault::HoldsItself { entity } => (
                format!("the STEP file's assembly holds itself, at #{entity}"),
                format!("the file is damaged: {EXPORT}"),
            ),
            StepFault::Scales { entity, scale } => (
                format!(
                    "the STEP file's placement #{entity} scales what it places by {}, and a part \
                     is placed at its own size",
                    format_significant(*scale)
                ),
                "scale the part itself in the program that made it, and export it again".to_owned(),
            ),
            StepFault::Mirrors { entity } => (
                format!(
                    "the STEP file's placement #{entity} mirrors what it places, and a part is \
                     placed as it is"
                ),
                "mirror the part itself in the program that made it, and export it again"
                    .to_owned(),
            ),
            StepFault::NoLengthUnit { entity } => (
                format!("the STEP file gives no unit for the lengths of its solid #{entity}"),
                "export it again with a length unit".to_owned(),
            ),
            StepFault::NoAngleUnit { entity, angle } => (
                format!(
                    "the STEP file gives no unit for the angles of its solid #{entity}, and #{angle} \
                     states one"
                ),
                "export it again with an angle unit".to_owned(),
            ),
            StepFault::TooManySolids { solids } => (
                format!(
                    "the STEP file comes to {} solids, more than the {MAX_STEP_SOLIDS} Silico reads",
                    if *solids == u64::MAX {
                        format!("{solids} or more")
                    } else {
                        solids.to_string()
                    }
                ),
                "export the parts you need, or fewer of them at a time".to_owned(),
            ),
            StepFault::Unnumbered => (
                "the STEP file's solids can't be told apart from those that failed".to_owned(),
                format!("export each part to a file of its own: {EXPORT}"),
            ),
        }
    }
}

impl StepRead {
    /// Whether it can be trusted, saying what's wrong if not: at most [`MAX_STEP_SOLIDS`]
    /// solids, one that came as a solid sound as [`StepCame::Solid`] says, one that didn't
    /// not said to have, and each solid's tables those of one shape
    /// ([`ReadSolid::validate`]).
    pub fn validate(&self) -> Result<(), String> {
        if self.solids.len() > MAX_STEP_SOLIDS as usize {
            return Err(format!("it has {} solids", self.solids.len()));
        }
        if self.loose.solids != 0 {
            return Err(format!("it counts {} solids as loose", self.loose.solids));
        }
        for (n, solid) in self.solids.iter().enumerate() {
            let fault = match &solid.came {
                StepCame::Solid(read) => read.validate().err(),
                StepCame::Otherwise(counts) if counts.is_one_solid() => {
                    Some("it's one solid said to be something else".to_owned())
                }
                _ => None,
            };
            if let Some(fault) = fault {
                return Err(format!("solid {}: {fault}", n + 1));
            }
        }
        Ok(())
    }
}

impl ReadSolid {
    /// Whether it's a sound solid whose summary, description, and topology agree, saying
    /// what's wrong if not.
    pub fn validate(&self) -> Result<(), String> {
        let summary = &self.summary;
        if self.shape.valid() != Some(true) || !summary.valid {
            return Err("it isn't said to be valid".to_owned());
        }
        if let Some(fault) = unsound(summary) {
            return Err(format!("it {fault}"));
        }
        let described = [
            ("faces", summary.faces, self.description.faces.len()),
            ("edges", summary.edges, self.description.edges.len()),
            (
                "vertices",
                summary.vertices,
                self.description.vertices.len(),
            ),
        ];
        for (kind, counted, described) in described {
            if u64::from(counted) != described as u64 {
                return Err(format!(
                    "it describes {described} {kind}, and its summary counts {counted}"
                ));
            }
        }
        self.description.validate(1).map_err(|e| e.problem)?;
        self.topology.validate(ElementCounts {
            faces: summary.faces,
            edges: summary.edges,
            vertices: summary.vertices,
            solids: 1,
        })
    }
}

/// What keeps a solid of these measures from being sound, if anything: its volume, or how
/// far from the origin it reaches.
pub fn unsound(summary: &ShapeSummary) -> Option<SolidFault> {
    let volume = summary.volume;
    if !(volume.is_finite() && volume > 0.0) {
        return Some(SolidFault::Volume { volume });
    }
    // No bounds is a shape with nothing in it, which has no volume either.
    let distance = summary
        .bounds
        .iter()
        .flatten()
        .flatten()
        .fold(0.0, |far: f64, x| {
            if x.is_nan() || x.abs() > far {
                x.abs()
            } else {
                far
            }
        });
    // A distance that isn't a number is past it too.
    (distance > MAX_LENGTH || distance.is_nan()).then_some(SolidFault::Far { distance })
}

/// An entity of a STEP file that holds itself, by what `holds` what (each a pair: an entity,
/// and one it holds), or none: the first one come back to, going into each entity in order,
/// and into what it holds in the order given.
pub fn holds_itself(holds: &[(u32, u32)]) -> Option<u32> {
    let mut held: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(holder, one) in holds {
        held.entry(holder).or_default().push(one);
    }
    // The way gone into, each entity with how many of those it holds have been looked at, and
    // the entities on it; and those come out of, with no way back found.
    let mut way: Vec<(u32, usize)> = Vec::new();
    let mut on_the_way = BTreeSet::new();
    let mut done = BTreeSet::new();
    for &start in held.keys() {
        if done.contains(&start) {
            continue;
        }
        way.push((start, 0));
        on_the_way.insert(start);
        while let Some((at, looked_at)) = way.last_mut() {
            let at = *at;
            let next = held.get(&at).and_then(|held| held.get(*looked_at)).copied();
            *looked_at += 1;
            match next {
                Some(next) if on_the_way.contains(&next) => return Some(next),
                Some(next) if done.contains(&next) => {}
                Some(next) => {
                    way.push((next, 0));
                    on_the_way.insert(next);
                }
                None => {
                    way.pop();
                    on_the_way.remove(&at);
                    done.insert(at);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Blob, EdgeCurve, EdgeDescription, FaceDescription, FaceOrientation, LoftStatus, Surface,
    };

    #[test]
    fn a_file_of_256_mib_is_read_and_one_byte_more_isnt() {
        assert_eq!(MAX_STEP_FILE, 268_435_456);
        assert_eq!(check_step_file(0), Ok(()));
        assert_eq!(check_step_file(268_435_456), Ok(()));
        let past = check_step_file(268_435_457).unwrap_err();
        assert_eq!(past.parameter, "file");
        assert_eq!(
            past.message,
            "the STEP file is 268435457 bytes, more than the 268435456 Silico reads"
        );
    }

    #[test]
    fn counts_are_said_by_kind_each_in_its_number() {
        let nothing = StepLoose::default();
        assert_eq!(nothing.to_string(), "nothing");
        let shell = StepLoose {
            shells: 1,
            ..nothing
        };
        assert_eq!(shell.to_string(), "1 shell");
        let two = StepLoose {
            shells: 2,
            edges: 14,
            ..nothing
        };
        assert_eq!(two.to_string(), "2 shells and 14 edges");
        let all = StepLoose {
            solids: 3,
            shells: 1,
            faces: 2,
            wires: 1,
            edges: 1,
            vertices: 5,
        };
        assert_eq!(
            all.to_string(),
            "3 solids, 1 shell, 2 faces, 1 wire, 1 edge, and 5 vertices"
        );
    }

    #[test]
    fn one_solid_is_one_and_nothing_beside_it() {
        let one = StepLoose {
            solids: 1,
            ..StepLoose::default()
        };
        assert!(one.is_one_solid());
        assert!(!StepLoose::default().is_one_solid());
        for beside in [
            StepLoose { solids: 2, ..one },
            StepLoose { shells: 1, ..one },
            StepLoose { faces: 1, ..one },
            StepLoose { wires: 1, ..one },
            StepLoose { edges: 1, ..one },
            StepLoose { vertices: 1, ..one },
        ] {
            assert!(!beside.is_one_solid(), "{beside:?}");
        }
    }

    #[test]
    fn a_solids_fault_says_whats_wrong_with_it() {
        let said = [
            (
                SolidFault::Open,
                "isn't closed: a face of it is missing, or doesn't meet the next",
            ),
            (SolidFault::Invalid, "isn't valid, even healed"),
            (
                SolidFault::Volume { volume: -6000.0 },
                "has a volume of -6000 mm³, which isn't above 0",
            ),
            (
                SolidFault::Far {
                    distance: 1_000_010.0,
                },
                "reaches 1000010 mm from the origin, past 1000000 mm",
            ),
            (
                SolidFault::Tolerance { tolerance: 1e15 },
                "has a tolerance of 1e15 mm, past 1 mm",
            ),
            (
                SolidFault::Refused(Box::new(Refusal::LoftNotDone {
                    chain: 0,
                    status: LoftStatus::Done,
                })),
                "can't be used: OCCT couldn't loft the sections' outer loops: OCCT failed inside \
                 the loft and caught its own error",
            ),
        ];
        for (fault, words) in said {
            assert_eq!(fault.to_string(), words);
        }
    }

    #[test]
    fn a_file_not_read_says_why_by_its_entitys_number_and_what_to_do() {
        let export = "export the file again as STEP (AP203, AP214, or AP242)";
        let damaged = format!("the file is damaged: {export}");
        let said = [
            (
                StepFault::NotStep,
                "the file isn't a STEP file Silico can read",
                export,
            ),
            (
                StepFault::FarPoint {
                    entity: 17,
                    value: -2e9,
                },
                "the STEP file's point #17 has a coordinate of -2e9, past 1e9",
                &damaged,
            ),
            (
                StepFault::FarPoint {
                    entity: 17,
                    value: f64::NAN,
                },
                "the STEP file's point #17 has a coordinate that isn't a finite number (NaN)",
                &damaged,
            ),
            (
                StepFault::FarPoint {
                    entity: 9,
                    value: f64::NEG_INFINITY,
                },
                "the STEP file's point #9 has a coordinate that isn't a finite number (-inf)",
                &damaged,
            ),
            (
                StepFault::HoldsItself { entity: 5 },
                "the STEP file's assembly holds itself, at #5",
                &damaged,
            ),
            (
                StepFault::Scales {
                    entity: 88,
                    scale: 2.0,
                },
                "the STEP file's placement #88 scales what it places by 2, and a part is placed at \
                 its own size",
                "scale the part itself in the program that made it, and export it again",
            ),
            (
                StepFault::Mirrors { entity: 88 },
                "the STEP file's placement #88 mirrors what it places, and a part is placed as it is",
                "mirror the part itself in the program that made it, and export it again",
            ),
            (
                StepFault::NoLengthUnit { entity: 214 },
                "the STEP file gives no unit for the lengths of its solid #214",
                "export it again with a length unit",
            ),
            (
                StepFault::NoAngleUnit {
                    entity: 214,
                    angle: 30,
                },
                "the STEP file gives no unit for the angles of its solid #214, and #30 states one",
                "export it again with an angle unit",
            ),
            (
                StepFault::TooManySolids { solids: 1024 },
                "the STEP file comes to 1024 solids, more than the 1000 Silico reads",
                "export the parts you need, or fewer of them at a time",
            ),
            (
                StepFault::TooManySolids { solids: u64::MAX },
                "the STEP file comes to 18446744073709551615 or more solids, more than the 1000 \
                 Silico reads",
                "export the parts you need, or fewer of them at a time",
            ),
            (
                StepFault::Unnumbered,
                "the STEP file's solids can't be told apart from those that failed",
                "export each part to a file of its own: export the file again as STEP (AP203, \
                 AP214, or AP242)",
            ),
        ];
        for (fault, message, suggestion) in said {
            assert_eq!(
                fault.describe(),
                (message.to_owned(), suggestion.to_owned())
            );
            // The refusal says the same.
            let refused = Refusal::StepNotRead { fault }.describe(None, &|e| e.to_string());
            assert_eq!(refused.message, message);
            assert_eq!(refused.suggestion.as_deref(), Some(suggestion));
        }
    }

    /// The summary of a 10 × 20 × 30 box from the origin.
    fn boxed() -> ShapeSummary {
        ShapeSummary {
            volume: 6000.0,
            area: 2200.0,
            center: [5.0, 10.0, 15.0],
            faces: 6,
            edges: 12,
            vertices: 8,
            bounds: Some([[0.0; 3], [10.0, 20.0, 30.0]]),
            valid: true,
        }
    }

    #[test]
    fn a_volume_above_0_is_sound_and_no_other() {
        assert_eq!(unsound(&boxed()), None);
        let of = |volume: f64| unsound(&ShapeSummary { volume, ..boxed() });
        assert_eq!(of(f64::MIN_POSITIVE), None);
        for volume in [0.0, -0.0, -6000.0, f64::INFINITY] {
            assert_eq!(of(volume), Some(SolidFault::Volume { volume }));
        }
        assert!(matches!(
            of(f64::NAN),
            Some(SolidFault::Volume { volume }) if volume.is_nan()
        ));
    }

    #[test]
    fn a_solid_within_a_kilometre_either_way_is_sound_and_one_past_it_isnt() {
        let of = |low: [f64; 3], high: [f64; 3]| {
            unsound(&ShapeSummary {
                bounds: Some([low, high]),
                ..boxed()
            })
        };
        assert_eq!(of([-1e6; 3], [1e6; 3]), None);
        for k in 0..3 {
            let mut low = [0.0; 3];
            low[k] = -1_000_000.5;
            assert_eq!(
                of(low, [10.0; 3]),
                Some(SolidFault::Far {
                    distance: 1_000_000.5
                })
            );
            let mut high = [10.0; 3];
            high[k] = 2e6;
            // The farther of two past it.
            assert_eq!(of(low, high), Some(SolidFault::Far { distance: 2e6 }));
            // One that isn't a number, among others that are.
            high[k] = f64::NAN;
            assert!(matches!(
                of([0.0; 3], high),
                Some(SolidFault::Far { distance }) if distance.is_nan()
            ));
        }
        // No bounds is a shape with nothing in it: only its volume is judged.
        assert_eq!(
            unsound(&ShapeSummary {
                bounds: None,
                ..boxed()
            }),
            None
        );
    }

    #[test]
    fn a_ring_is_found_wherever_it_is_and_nothing_else_is_one() {
        // Nothing, a chain, and a diamond (1 holds 4 by two ways) hold no ring.
        assert_eq!(holds_itself(&[]), None);
        assert_eq!(holds_itself(&[(1, 2), (2, 3), (3, 4)]), None);
        assert_eq!(holds_itself(&[(1, 2), (1, 3), (2, 4), (3, 4)]), None);
        // The same pair twice: an assembly that uses a part twice.
        assert_eq!(holds_itself(&[(1, 2), (1, 2)]), None);
        // One that holds itself; two that hold each other; a ring below a root, come back to
        // at 2, and one no lower entity leads to.
        assert_eq!(holds_itself(&[(7, 7)]), Some(7));
        assert_eq!(holds_itself(&[(1, 2), (2, 1)]), Some(1));
        assert_eq!(holds_itself(&[(1, 2), (2, 3), (3, 4), (4, 2)]), Some(2));
        assert_eq!(holds_itself(&[(1, 2), (5, 9), (9, 5)]), Some(5));
        // One past a branch already gone through.
        assert_eq!(
            holds_itself(&[(1, 2), (2, 3), (1, 4), (4, 3), (4, 1)]),
            Some(1)
        );
    }

    #[test]
    fn a_deep_assembly_and_a_wide_one_are_gone_through_once() {
        // 200,000 deep: no recursion. 2⁶⁰ ways down through 60 pairs: each entity once.
        let deep: Vec<(u32, u32)> = (0..200_000).map(|n| (n, n + 1)).collect();
        assert_eq!(holds_itself(&deep), None);
        let wide: Vec<(u32, u32)> = (0..60).flat_map(|n| [(n, n + 1), (n, n + 1)]).collect();
        assert_eq!(holds_itself(&wide), None);
        let mut ring = deep;
        ring.push((200_000, 100_000));
        assert_eq!(holds_itself(&ring), Some(100_000));
    }

    /// A solid whose tables agree: one face, bounded by one edge with one vertex (a cap closed
    /// by nothing, which nothing here looks at).
    fn read() -> ReadSolid {
        ReadSolid {
            shape: ShapeData::checked(Blob::inline(vec![1]), true),
            summary: ShapeSummary {
                faces: 1,
                edges: 1,
                vertices: 1,
                ..boxed()
            },
            description: Description {
                faces: vec![FaceDescription {
                    surface: Surface::Other,
                    area: 4.0,
                    centroid: [0.0; 3],
                    orientation: FaceOrientation::Forward,
                }],
                edges: vec![EdgeDescription {
                    curve: EdgeCurve::Other,
                    length: 3.0,
                    start: [0.0; 3],
                    end: [0.0; 3],
                    middle: [1.0; 3],
                }],
                vertices: vec![[0.0; 3]],
            },
            topology: Topology {
                face_edges: vec![vec![1]],
                outer_edges: vec![vec![1]],
                edge_vertices: vec![vec![1]],
                solid_faces: vec![vec![1]],
            },
        }
    }

    fn stated(came: StepCame) -> StepSolid {
        StepSolid {
            entity: 1,
            product: String::new(),
            came,
        }
    }

    fn file(solids: Vec<StepSolid>) -> StepRead {
        StepRead {
            solids,
            loose: StepLoose::default(),
            unplaced: 0,
            triangulated: 0,
            other_files: 0,
        }
    }

    #[test]
    fn a_reply_whose_tables_agree_is_taken() {
        assert_eq!(read().validate(), Ok(()));
        let mut good = file(vec![
            stated(StepCame::Solid(Box::new(read()))),
            stated(StepCame::Faulty(SolidFault::Open)),
            stated(StepCame::Otherwise(StepLoose::default())),
            stated(StepCame::Otherwise(StepLoose {
                solids: 2,
                ..StepLoose::default()
            })),
        ]);
        good.loose.shells = 3;
        good.unplaced = u64::MAX;
        assert_eq!(good.validate(), Ok(()));
        assert_eq!(file(vec![]).validate(), Ok(()));
        let failed = stated(StepCame::Otherwise(StepLoose::default()));
        assert_eq!(file(vec![failed.clone(); 1000]).validate(), Ok(()));
        assert_eq!(
            file(vec![failed; 1001]).validate(),
            Err("it has 1001 solids".to_owned())
        );
    }

    #[test]
    fn a_reply_that_contradicts_itself_isnt_taken_and_says_which_solid() {
        let of = |change: &dyn Fn(&mut ReadSolid)| {
            let mut solid = read();
            change(&mut solid);
            file(vec![
                stated(StepCame::Solid(Box::new(read()))),
                stated(StepCame::Solid(Box::new(solid))),
            ])
            .validate()
            .unwrap_err()
        };
        let not_valid = "solid 2: it isn't said to be valid";
        assert_eq!(of(&|s| s.summary.valid = false), not_valid);
        for shape in [
            ShapeData::unchecked(Blob::inline(vec![1])),
            ShapeData::checked(Blob::inline(vec![1]), false),
        ] {
            assert_eq!(of(&|s| s.shape = shape.clone()), not_valid);
        }
        assert_eq!(
            of(&|s| s.summary.volume = 0.0),
            "solid 2: it has a volume of 0 mm³, which isn't above 0"
        );
        assert_eq!(
            of(&|s| s.summary.faces = 2),
            "solid 2: it describes 1 faces, and its summary counts 2"
        );
        assert_eq!(
            of(&|s| s.summary.edges = 0),
            "solid 2: it describes 1 edges, and its summary counts 0"
        );
        assert_eq!(
            of(&|s| s.description.vertices.clear()),
            "solid 2: it describes 0 vertices, and its summary counts 1"
        );
        // The description's own check, and the topology's, each in its own words.
        assert!(of(&|s| s.description.edges[0].length = f64::NAN).starts_with("solid 2: "),);
        assert!(of(&|s| s.topology.solid_faces.clear()).starts_with("solid 2: "));
        // A solid said to have come as something else, and one counted in no solid.
        assert_eq!(
            file(vec![stated(StepCame::Otherwise(StepLoose {
                solids: 1,
                ..StepLoose::default()
            }))])
            .validate(),
            Err("solid 1: it's one solid said to be something else".to_owned())
        );
        let mut loose = file(vec![]);
        loose.loose.solids = 1;
        assert_eq!(
            loose.validate(),
            Err("it counts 1 solids as loose".to_owned())
        );
    }
}
