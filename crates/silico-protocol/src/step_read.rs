//! What reading a STEP file gives (docs/ports/step-import.md, *The worker*): the solids the
//! file states, each counted at each place its assembly puts it and each either one sound
//! solid or what came instead, so that a solid that fails keeps its number and those after it
//! keep theirs; and what isn't a solid, counted. The STEP worker reads the file's bytes and
//! says what came as data; the words are here, for the core.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{
    Description, ElementCounts, Failure, InvalidParameter, LENGTH_TOLERANCE, MAX_LENGTH, ShapeData,
    ShapeSummary, Topology, format_number, format_significant,
};

/// The most bytes a STEP file may have: read at once, it takes some twenty times as many of
/// the worker's memory.
pub const MAX_STEP_FILE: usize = 256 * 1024 * 1024;

/// The most solids a STEP file may come to, each counted at each place its assembly puts it:
/// an assembly that holds a box twice, that one twice, and so on, comes to 2ⁿ of them in a
/// few kilobytes.
pub const MAX_STEP_SOLIDS: u32 = 1000;

/// The most products, representations, and solids a STEP file's assembly may come to, each
/// counted at each way down to it: OCCT goes every way, before it says how many solids there
/// are. A thousand solids, each its own product ten assemblies down and with a representation
/// at each, come to some 23,000.
pub const MAX_STEP_PLACES: u64 = 100_000;

/// The largest coordinate a STEP file's points may have, either way, in the file's own unit:
/// a kilometre in micrometres. Good files hold points far from their parts (a line's origin
/// 4 km away in one of NIST's), so this only keeps from OCCT the numbers it hangs or crashes
/// on; the solids themselves are held to a kilometre once they're read ([`StepSolid::far`]).
pub const MAX_STEP_COORDINATE: f64 = 1e9;

/// The least and the greatest a STEP file's unit of length may be, in millimetres: an
/// ångström to ten kilometres.
pub const STEP_LENGTH_UNITS: [f64; 2] = [1e-7, 1e7];

/// The least and the greatest its unit of angle may be, in radians: under a second of arc to a
/// little over a whole turn.
pub const STEP_ANGLE_UNITS: [f64; 2] = [1e-7, 7.0];

/// The largest tolerance an element of a solid read may have, in millimetres: as far as
/// healing may loosen one (`read.maxprecision.val`). OCCT calls valid a solid whose vertex
/// has one of 10¹⁵.
pub const MAX_STEP_TOLERANCE: f64 = 1.0;

/// The most entities a read names of what a STEP file states and it left out
/// ([`StepLeftOut::first`]).
pub const MAX_STEP_NAMED: usize = 100;

/// The most kinds a read names of those OCCT has no name for ([`StepUnknown::first`]). A file in
/// another schema, as a tool's catalogue is, may have dozens, which say nothing of a solid.
pub const MAX_STEP_UNKNOWN: usize = 20;

/// The longest name such a kind is given, in characters, the rest cut off: longer than any that
/// AP203, AP214, or AP242 has, the longest being 85.
pub const MAX_STEP_KIND: usize = 100;

/// How far a place may be from a turn and a move, as each entry of its turn's columns against
/// each other: rounding, through as deep an assembly as is read.
const RIGID: f64 = 1e-9;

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
    /// What came of each solid the file states, once however often it's placed, in the order
    /// they're first placed in.
    pub shapes: Vec<StepShape>,
    /// Each solid, once for each place the file's assembly puts it, in the order OCCT's reader
    /// comes to them: a solid's number is its place here, from 1.
    pub solids: Vec<StepSolid>,
    /// What came in no solid.
    pub loose: LooseShapes,
    /// What became of each use of a shape the file states, none passed by in silence.
    pub uses: StepUses,
    /// What of the file was left out: nothing if every solid it states came to each place it
    /// gives it.
    pub left_out: StepLeftOut,
    /// The kinds of statement OCCT has no name for: a note, and no part of what's left out.
    pub unknown: StepUnknown,
    /// The solids and shells the file holds as triangles, which aren't read.
    pub triangulated: u32,
    /// The other files it names, which are never opened.
    pub other_files: u32,
}

/// What became of the uses of a shape a STEP file states, counted: a part used in another, a
/// shape an item maps, one a relationship ties to another or places, or a transformation that
/// says where. Every one it states is one of these: the worker counts them in the file's text by
/// itself, and refuses the file if it has no account of one ([`StepFault::Unaccounted`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepUses {
    /// Those its solids stand by.
    pub placed: u32,
    /// Those only a drawing or a style makes, or that say something else of two parts, which
    /// put nothing anywhere.
    pub shown: u32,
    /// Those of what has no solid in it that OCCT goes through. One that it doesn't know, or
    /// makes nothing of, is named in [`StepRead::left_out`] by itself, and so is an item it
    /// doesn't go through that refers to one.
    pub bare: u32,
    /// Those left out, each named in [`StepRead::left_out`].
    pub left: u32,
}

/// What a STEP file states and its read left out, by its entities' numbers in the file: a use of
/// a shape that puts no solid where the file says one goes, or doesn't say where; a solid that
/// came to none of the places the file gives it, or not to each, or that it gives none; one that
/// OCCT doesn't know or makes nothing of, whatever holds it; what a shape lists that refers to a
/// solid and brings none in, or is a closed shell by itself; and what a part has for its shape
/// that isn't one. A copy lost may be named by its item and by its use, so this isn't a number of
/// solids.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepLeftOut {
    pub total: u32,
    /// The first [`MAX_STEP_NAMED`] of them, in order.
    pub first: Vec<u32>,
}

impl StepLeftOut {
    pub fn of(all: &BTreeSet<u32>) -> Self {
        Self {
            total: u32::try_from(all.len()).unwrap_or(u32::MAX),
            first: all.iter().copied().take(MAX_STEP_NAMED).collect(),
        }
    }

    /// What's wrong with it, if it isn't as [`Self::of`] makes one.
    fn fault(&self) -> Option<String> {
        let named = self.first.len();
        if named != MAX_STEP_NAMED.min(self.total as usize) {
            return Some(format!("{named} are named of {} left out", self.total));
        }
        let ordered = self.first.iter().zip(self.first.iter().skip(1));
        ordered
            .filter(|(one, next)| one >= next)
            .map(|(one, next)| format!("#{next} is named left out after #{one}"))
            .next()
    }
}

/// The kinds of statement in a STEP file that OCCT has no name for, and so reads nothing of. Most
/// have nothing to do with a solid, and one that does is named by itself where it's of a kind of
/// solid STEP has ([`StepLeftOut`]); but a kind misspelt, or a program's own, may be one that
/// nothing else says was in the file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepUnknown {
    /// How many kinds there are.
    pub total: u32,
    /// The first [`MAX_STEP_UNKNOWN`] of them, by name.
    pub first: Vec<StepUnknownKind>,
}

/// A kind of statement that OCCT has no name for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepUnknownKind {
    /// What the file calls it (`XBLOCK`), its first [`MAX_STEP_KIND`] characters.
    pub kind: String,
    /// How many statements are of it.
    pub statements: u32,
}

impl StepUnknown {
    /// `all` such kinds, each with how many statements are of it. Kinds alike as far as they're
    /// named are one.
    pub fn of(all: &BTreeMap<&str, u32>) -> Self {
        let mut named: BTreeMap<String, u32> = BTreeMap::new();
        for (kind, statements) in all {
            let of = named.entry(kind.chars().take(MAX_STEP_KIND).collect());
            let of = of.or_default();
            *of = of.saturating_add(*statements);
        }
        Self {
            total: u32::try_from(named.len()).unwrap_or(u32::MAX),
            first: named
                .into_iter()
                .take(MAX_STEP_UNKNOWN)
                .map(|(kind, statements)| StepUnknownKind { kind, statements })
                .collect(),
        }
    }

    /// What's wrong with it, if it isn't as [`Self::of`] makes one.
    fn fault(&self) -> Option<String> {
        let named = self.first.len();
        if named != MAX_STEP_UNKNOWN.min(self.total as usize) {
            return Some(format!("{named} kinds are named of {} unknown", self.total));
        }
        for one in &self.first {
            let long = one.kind.chars().count();
            if long == 0 || long > MAX_STEP_KIND || one.statements == 0 {
                return Some(format!(
                    "an unknown kind's name is {long} characters, and {} statements are of it",
                    one.statements
                ));
            }
        }
        let ordered = self.first.iter().zip(self.first.iter().skip(1));
        ordered
            .filter(|(one, next)| one.kind >= next.kind)
            .map(|(one, next)| format!("the unknown kind {} is after {}", next.kind, one.kind))
            .next()
    }
}

/// What came of one solid a STEP file states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepShape {
    /// Its entity's number in the file (`#214`).
    pub entity: u32,
    /// Its product's name, or its id if it has no name, empty if it's in none or that has
    /// neither; anything that isn't UTF-8 replaced.
    pub product: String,
    pub came: StepCame,
}

/// A solid of a STEP file, at one of its places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepSolid {
    /// What it is, by its place in [`StepRead::shapes`].
    pub shape: u32,
    /// Where it is, of its shape's own frame.
    pub place: StepPlace,
    /// How far from the origin along an axis it reaches there, in mm, if that's past a
    /// kilometre: such a solid isn't sound. None too for one that didn't come as a solid.
    pub far: Option<f64>,
}

/// A place: a turn, then a move, as the rows of a matrix. A point's x there is the first
/// row's first three, each times the point's x, y, and z, and its fourth, in mm; and so on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StepPlace(pub [[f64; 4]; 3]);

/// What came of a solid a STEP file states.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StepCame {
    /// One solid, closed, valid, of a volume above 0, no tolerance past
    /// [`MAX_STEP_TOLERANCE`].
    Solid(Box<ReadSolid>),
    /// One solid that isn't sound.
    Faulty(SolidFault),
    /// Not one solid: what it came as, all 0 if as nothing.
    Otherwise(ShapeCounts),
}

/// A solid read, in its own frame: its shape, its measures, each element described, and how
/// they bound each other, which together are what an imported element's name is a number in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadSolid {
    pub shape: ShapeData,
    pub summary: ShapeSummary,
    pub description: Description,
    pub topology: Topology,
}

/// Why a solid read isn't sound, wherever it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SolidFault {
    /// A shell of it has a free edge.
    Open,
    /// OCCT's `BRepCheck_Analyzer` finds it invalid.
    Invalid,
    /// Its volume isn't one, for the area of its faces: below 0, a solid turned inside out or
    /// through itself; or none to speak of, one whose faces enclose as much one way as the
    /// other, or one no thicker on average than the [`LENGTH_TOLERANCE`] two points are one at.
    Volume { volume: f64, area: f64 },
    /// An element of it has a tolerance past [`MAX_STEP_TOLERANCE`].
    Tolerance { tolerance: f64 },
    /// The kernel refused it, or an element of it: its B-rep, or a measure of it.
    Refused(Box<Failure>),
}

/// Shapes in no solid, counted: each shell, face in no shell, wire in no face, edge in no
/// wire, and vertex in no edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LooseShapes {
    pub shells: u64,
    pub faces: u64,
    pub wires: u64,
    pub edges: u64,
    pub vertices: u64,
}

/// Solids counted, and what's in none of them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeCounts {
    pub solids: u64,
    pub loose: LooseShapes,
}

/// Why a STEP file isn't read at all. Entities are by their number in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StepFault {
    /// OCCT's reader finds no STEP in it, or none it can parse.
    NotStep,
    /// The file is damaged where it isn't known what rests on it, as OCCT says (`what`): a
    /// reference to an entity that isn't in it (OCCT takes another for it), a number two
    /// entities have, or a statement that can't be parsed (OCCT passes it by).
    Damaged { what: String },
    /// Something a solid rests on that isn't written as its kind is: a number that isn't one, a
    /// reference to nothing or to another kind, or too few of what it's made of (`what`, OCCT's
    /// words where it noted it).
    Unread { entity: u32, what: String },
    /// A point with a coordinate that isn't a finite number, or is past
    /// [`MAX_STEP_COORDINATE`].
    FarPoint { entity: u32, value: f64 },
    /// An assembly or a representation that holds itself.
    HoldsItself { entity: u32 },
    /// The assembly comes to more than [`MAX_STEP_PLACES`] places: this many at least.
    TooManyPlaces { places: u64 },
    /// A representation (`entity`) of solids, or that places one, whose lengths have no unit.
    NoLengthUnit { entity: u32 },
    /// A representation of solids whose angles have no unit, and `angle`, an entity of it that
    /// states one: a cone, or a curve or surface cut at an angle.
    NoAngleUnit { entity: u32, angle: u32 },
    /// A representation of solids, or that places one, whose lengths have two units, or one
    /// that's of something other than metres; or whose angles do, of radians, and one is stated:
    /// OCCT takes the last of two, and the number of whatever one is of.
    UnclearUnit { entity: u32 },
    /// A representation whose unit of length is outside [`STEP_LENGTH_UNITS`].
    LengthUnit { entity: u32, millimetres: f64 },
    /// A representation whose unit of angle is outside [`STEP_ANGLE_UNITS`].
    AngleUnit { entity: u32, radians: f64 },
    /// A solid, or what bounds one, that representations of two units hold, of length, or of
    /// angle where it states one: OCCT keeps it in the units it first reads it in.
    TwoUnits { entity: u32 },
    /// A placement that scales what it places, by `scale`: OCCT places it unscaled.
    Scales { entity: u32, scale: f64 },
    /// A placement that mirrors what it places: OCCT places it unmirrored.
    Mirrors { entity: u32 },
    /// A placement, or a frame one goes by, that gives only some of its axes, or not two or
    /// three ways: OCCT fills in the rest by a rule that isn't the standard's.
    AxesUnsaid { entity: u32 },
    /// A placement that's neither from a frame to a frame nor by an operator, for which OCCT
    /// leaves what it places where it was drawn; or that's by a frame only other shapes list,
    /// which OCCT takes as it is; or by an operator from a frame other than its shape's own
    /// origin, which OCCT makes nothing of.
    NoFrames { entity: u32 },
    /// A use of a part whose place is stated of a shape that's no part's, which OCCT leaves
    /// where it was drawn, or out; or not a part's alone but, by a definition that's no
    /// property's, something else's too, which OCCT crashes on.
    NoPart { entity: u32 },
    /// A solid OCCT read somewhere the file doesn't put it: `came`, how far along each axis its
    /// own origin was moved there, in mm; `put`, the same of a place the file does give it, or
    /// none if it gives it none. Where the shape it's in is tied to one that's mapped, OCCT moves
    /// only the mapped one; from one frame to another, neither of them the world's, it takes the
    /// two turns in the wrong order; and of the places a use gives, the first of another part's
    /// shape, it takes that part and the last's place.
    Misplaced {
        entity: u32,
        came: [f64; 3],
        put: Option<[f64; 3]>,
    },
    /// A solid OCCT read more often in one place than the file puts it there, as where a drawing
    /// is tied to the shape a map maps.
    Repeated { entity: u32 },
    /// A use of a shape (`entity`, already the file's number for it) that the file's text states
    /// and the reader has no account of, or the other way round, so that what became of what it
    /// places isn't known ([`StepRead::uses`]).
    Unaccounted { entity: u32 },
    /// The solids come to more than [`MAX_STEP_SOLIDS`].
    TooManySolids { solids: u64 },
    /// Marked where they stand, the solids that failed change the order of the rest, so
    /// nothing can be numbered; or one came of nothing the file calls a solid.
    Unnumbered,
}

impl ShapeCounts {
    /// Whether it's one solid and nothing else.
    pub fn is_one_solid(&self) -> bool {
        self.solids == 1 && self.loose == LooseShapes::default()
    }
}

/// `2 shells and 14 edges`, or `nothing`.
impl fmt::Display for ShapeCounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let loose = &self.loose;
        let counts: Vec<String> = [
            (self.solids, "solid", "solids"),
            (loose.shells, "shell", "shells"),
            (loose.faces, "face", "faces"),
            (loose.wires, "wire", "wires"),
            (loose.edges, "edge", "edges"),
            (loose.vertices, "vertex", "vertices"),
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

/// A measured `value` past `limit`, to say beside it: to six digits, or whole where those are
/// the limit's own.
fn past(value: f64, limit: f64) -> String {
    let said = format_significant(value);
    if said.trim_start_matches('-') == format_number(limit) {
        format_number(value)
    } else {
        said
    }
}

/// How many: `u64::MAX` is as many as were counted.
fn many(count: u64) -> String {
    if count == u64::MAX {
        format!("{count} or more")
    } else {
        count.to_string()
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
            SolidFault::Volume { volume, area } => write!(
                f,
                "has a volume of {} mm³ in {} mm² of faces, {}",
                format_significant(*volume),
                format_significant(*area),
                if *volume < -LENGTH_TOLERANCE * area {
                    "so it's inside out, or its faces cross"
                } else {
                    "which is none to speak of"
                }
            ),
            SolidFault::Tolerance { tolerance } => write!(
                f,
                "has a tolerance of {} mm, past {} mm",
                past(*tolerance, MAX_STEP_TOLERANCE),
                format_number(MAX_STEP_TOLERANCE)
            ),
            SolidFault::Refused(failure) => write!(
                f,
                "can't be used: {}",
                failure
                    .refusal
                    .describe(failure.cause.as_deref(), &|element| element.to_string())
                    .message
            ),
        }
    }
}

impl StepFault {
    /// What it says, and what to try.
    pub fn describe(&self) -> (String, String) {
        const EXPORT: &str = "export the file again as STEP (AP203, AP214, or AP242)";
        const EACH: &str = "export each part to a STEP file of its own (AP203, AP214, or AP242)";
        const AS_ONE: &str = "export the solids where they stand as one part, with no assembly, \
                              mapped shape, or drawing, to STEP (AP203, AP214, or AP242)";
        const FEWER: &str = "export the parts you need, or fewer of them at a time";
        let damaged = || format!("the file is damaged: {EXPORT}");
        // To a millionth of a millimetre, nearer than two places that differ.
        let moved = |by: &[f64; 3]| {
            let [x, y, z] = by.map(|x| format_number((x * 1e6).round() / 1e6 + 0.0));
            format!("({x}, {y}, {z}) mm")
        };
        let unit = |entity: u32, what: &str, size: f64, name: &str, [least, most]: [f64; 2]| {
            format!(
                "the STEP file's unit of {what} for its representation #{entity} is {} {name}, \
                 and Silico reads one from {} to {} {name}",
                past(size, if size < least { least } else { most }),
                format_number(least),
                format_number(most)
            )
        };
        match self {
            StepFault::NotStep => (
                "the file isn't a STEP file Silico can read".to_owned(),
                EXPORT.to_owned(),
            ),
            StepFault::Damaged { what } => (
                format!("the STEP file doesn't hold together ({what})"),
                damaged(),
            ),
            StepFault::Unread { entity, what } => (
                format!("the STEP file's entity #{entity} isn't written as its kind is ({what})"),
                damaged(),
            ),
            StepFault::FarPoint { entity, value } => (
                if value.is_finite() {
                    format!(
                        "the STEP file's point #{entity} has a coordinate of {}, past {}",
                        past(*value, MAX_STEP_COORDINATE),
                        format_number(MAX_STEP_COORDINATE)
                    )
                } else {
                    format!(
                        "the STEP file's point #{entity} has a coordinate that isn't a finite \
                         number ({value})"
                    )
                },
                damaged(),
            ),
            StepFault::HoldsItself { entity } => (
                format!("the STEP file's assembly holds itself, at #{entity}"),
                damaged(),
            ),
            StepFault::TooManyPlaces { places } => (
                format!(
                    "the STEP file's assembly comes to at least {places} parts, shapes, and \
                     solids, more than the {MAX_STEP_PLACES} Silico reads"
                ),
                FEWER.to_owned(),
            ),
            StepFault::NoLengthUnit { entity } => (
                format!(
                    "the STEP file gives no unit for the lengths of its representation #{entity}"
                ),
                "export it again with a length unit".to_owned(),
            ),
            StepFault::NoAngleUnit { entity, angle } => (
                format!(
                    "the STEP file gives no unit for the angles of its representation #{entity}, \
                     and #{angle} states one"
                ),
                "export it again with an angle unit".to_owned(),
            ),
            StepFault::UnclearUnit { entity } => (
                format!(
                    "the STEP file gives the lengths or the angles of its representation \
                     #{entity} two units, or one that isn't of metres or of radians, so what size \
                     they are isn't known"
                ),
                "export it again with one length unit and one angle unit".to_owned(),
            ),
            StepFault::LengthUnit {
                entity,
                millimetres,
            } => (
                unit(*entity, "length", *millimetres, "mm", STEP_LENGTH_UNITS),
                damaged(),
            ),
            StepFault::AngleUnit { entity, radians } => (
                unit(*entity, "angle", *radians, "radians", STEP_ANGLE_UNITS),
                damaged(),
            ),
            StepFault::TwoUnits { entity } => (
                format!(
                    "the STEP file's entity #{entity} is of solids measured in two different \
                     units, so it has two sizes"
                ),
                EACH.to_owned(),
            ),
            StepFault::Scales { entity, scale } => (
                format!(
                    "the STEP file's placement #{entity} scales what it places by {}, and a part \
                     is placed at its own size",
                    past(*scale, 1.0)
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
            StepFault::AxesUnsaid { entity } => (
                format!(
                    "the STEP file's placement #{entity} doesn't say which way each of its axes \
                     points, so what it places could come turned or mirrored"
                ),
                "place the part itself in the program that made it, and export it again".to_owned(),
            ),
            StepFault::NoFrames { entity } => (
                format!(
                    "the STEP file's placement #{entity} gives no two frames of the shapes it's \
                     between to place by, nor an operator from its shape's own origin, so where it \
                     puts a part isn't known"
                ),
                "place the part itself in the program that made it, and export it again".to_owned(),
            ),
            StepFault::NoPart { entity } => (
                format!(
                    "the STEP file's use #{entity} of a part places a shape that's no part's, or \
                     not a part's alone, so what stands there isn't known"
                ),
                damaged(),
            ),
            StepFault::Misplaced {
                entity,
                came,
                put: Some(put),
            } => (
                format!(
                    "the STEP file's solid #{entity} was read moved by {}, and by the file's \
                     placements and frames it's moved by {}, or turned another way",
                    moved(came),
                    moved(put)
                ),
                AS_ONE.to_owned(),
            ),
            StepFault::Misplaced {
                entity,
                came,
                put: None,
            } => (
                format!(
                    "the STEP file's solid #{entity} was read moved by {}, and the file doesn't \
                     say where it stands",
                    moved(came)
                ),
                AS_ONE.to_owned(),
            ),
            StepFault::Repeated { entity } => (
                format!(
                    "the STEP file's solid #{entity} was read more often in one place than the \
                     file puts it there"
                ),
                AS_ONE.to_owned(),
            ),
            StepFault::Unaccounted { entity } => (
                format!(
                    "the STEP file's entity #{entity} puts a part or a shape somewhere by the \
                     file's text or by OCCT's reading of it, and not by both, so what became of \
                     it isn't known"
                ),
                AS_ONE.to_owned(),
            ),
            StepFault::TooManySolids { solids } => (
                format!(
                    "the STEP file comes to {} solids, more than the {MAX_STEP_SOLIDS} Silico reads",
                    many(*solids)
                ),
                FEWER.to_owned(),
            ),
            StepFault::Unnumbered => (
                "the STEP file's solids can't be told apart".to_owned(),
                EACH.to_owned(),
            ),
        }
    }
}

impl StepPlace {
    /// A shape's own frame: no turn, and no move.
    pub const HERE: StepPlace = StepPlace([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ]);

    /// Whether it turns and moves, and does nothing else: each number finite, its turn's
    /// columns each a unit long and square to each other, and right-handed.
    pub fn is_rigid(&self) -> bool {
        let rows = &self.0;
        let column = |k: usize| rows.map(|row| row[k]);
        let [x, y, z] = [column(0), column(1), column(2)];
        let square = |a, b| crate::vec3::dot(a, b).abs() <= RIGID;
        let unit = |a| (crate::vec3::dot(a, a) - 1.0).abs() <= RIGID;
        column(3).iter().all(|x| x.is_finite())
            && [x, y, z].into_iter().all(unit)
            && square(x, y)
            && square(y, z)
            && square(z, x)
            && crate::vec3::dot(crate::vec3::cross(x, y), z) > 0.0
    }

    /// The farthest from the origin along an axis that a shape within `bounds` (its least and
    /// greatest corners) can reach here: its box's farthest corner, which the shape itself may
    /// fall short of.
    pub fn reach(&self, [low, high]: [[f64; 3]; 2]) -> f64 {
        self.0
            .iter()
            .flat_map(|row| {
                // The least and the greatest along the row, each axis's end taken apart.
                [f64::min, f64::max].map(|pick| {
                    (0..3).fold(row[3], |at, k| at + pick(row[k] * low[k], row[k] * high[k]))
                })
            })
            .fold(0.0, |far: f64, x| far.max(x.abs()))
    }
}

impl StepRead {
    /// Each solid with what it is, in order.
    pub fn placed(&self) -> impl Iterator<Item = (&StepSolid, &StepShape)> {
        self.solids
            .iter()
            .filter_map(|solid| Some((solid, self.shapes.get(solid.shape as usize)?)))
    }

    /// Whether it can be trusted, saying what's wrong if not: at most [`MAX_STEP_SOLIDS`]
    /// solids, each a turn and a move from its shape's own frame, the shapes in the order
    /// they're placed in and none unplaced, a shape that came as a solid sound as
    /// [`StepCame::Solid`] says, one that didn't not said to have, and each solid's tables
    /// those of one shape ([`ReadSolid::validate`]); what's left out named in order, each use
    /// said to be among it; and the unknown kinds named in order, each of some statement.
    pub fn validate(&self) -> Result<(), String> {
        if self.solids.len() > MAX_STEP_SOLIDS as usize {
            return Err(format!("it has {} solids", self.solids.len()));
        }
        if let Some(fault) = self.left_out.fault().or_else(|| self.unknown.fault()) {
            return Err(fault);
        }
        if self.uses.left > self.left_out.total {
            return Err(format!(
                "{} uses are left out, of {} left out",
                self.uses.left, self.left_out.total
            ));
        }
        for (n, shape) in self.shapes.iter().enumerate() {
            let fault = match &shape.came {
                StepCame::Solid(read) => read.validate().err(),
                StepCame::Otherwise(counts) if counts.is_one_solid() => {
                    Some("it's one solid said to be something else".to_owned())
                }
                _ => None,
            };
            if let Some(fault) = fault {
                return Err(format!("shape {n}: {fault}"));
            }
        }
        let mut placed = 0;
        for (n, solid) in self.solids.iter().enumerate() {
            let shape = solid.shape as usize;
            if shape == placed {
                placed += 1;
            }
            let fault = match self.shapes.get(shape) {
                None => Some(format!("it's shape {shape} of {}", self.shapes.len())),
                Some(_) if shape > placed => Some(format!(
                    "it's shape {shape}, and shape {placed} isn't placed"
                )),
                _ if !solid.place.is_rigid() => Some(format!(
                    "its place isn't a turn and a move: {:?}",
                    solid.place.0
                )),
                Some(shape) => solid.far.and_then(|far| match shape.came {
                    // A distance that isn't a number is past it too.
                    StepCame::Solid(_) if far > MAX_LENGTH || far.is_nan() => None,
                    StepCame::Solid(_) => Some(format!("it's said to reach {far} mm, too far")),
                    _ => Some("it's said to be too far, and it isn't a solid".to_owned()),
                }),
            };
            if let Some(fault) = fault {
                return Err(format!("solid {}: {fault}", n + 1));
            }
        }
        if placed < self.shapes.len() {
            return Err(format!("shape {placed} is placed nowhere"));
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

/// What keeps a solid of these measures from being sound, if anything: its volume, by its mean
/// thickness (volume over area), as a boolean's result is judged.
pub fn unsound(summary: &ShapeSummary) -> Option<SolidFault> {
    let &ShapeSummary { volume, area, .. } = summary;
    let sound = volume.is_finite() && volume > LENGTH_TOLERANCE * area;
    (!sound).then_some(SolidFault::Volume { volume, area })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Blob, EdgeCurve, EdgeDescription, FaceDescription, FaceOrientation, LoftStatus, Refusal,
        Surface,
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
        let of = |solids: u64, loose: LooseShapes| ShapeCounts { solids, loose }.to_string();
        let none = LooseShapes::default();
        assert_eq!(of(0, none), "nothing");
        assert_eq!(of(0, LooseShapes { shells: 1, ..none }), "1 shell");
        let two = LooseShapes {
            shells: 2,
            edges: 14,
            ..none
        };
        assert_eq!(of(0, two), "2 shells and 14 edges");
        let all = LooseShapes {
            shells: 1,
            faces: 2,
            wires: 1,
            edges: 1,
            vertices: 5,
        };
        assert_eq!(
            of(3, all),
            "3 solids, 1 shell, 2 faces, 1 wire, 1 edge, and 5 vertices"
        );
    }

    #[test]
    fn one_solid_is_one_and_nothing_beside_it() {
        let none = LooseShapes::default();
        let one = |solids: u64, loose: LooseShapes| ShapeCounts { solids, loose }.is_one_solid();
        assert!(one(1, none));
        assert!(!one(0, none) && !one(2, none));
        for beside in [
            LooseShapes { shells: 1, ..none },
            LooseShapes { faces: 1, ..none },
            LooseShapes { wires: 1, ..none },
            LooseShapes { edges: 1, ..none },
            LooseShapes {
                vertices: 1,
                ..none
            },
        ] {
            assert!(!one(1, beside), "{beside:?}");
        }
    }

    #[test]
    fn a_solids_fault_says_whats_wrong_with_it() {
        let refused = |cause: Option<&str>| {
            SolidFault::Refused(Box::new(Failure {
                refusal: Refusal::LoftNotDone {
                    chain: 0,
                    status: LoftStatus::Done,
                },
                cause: cause.map(str::to_owned),
            }))
        };
        let said = [
            (
                SolidFault::Open,
                "isn't closed: a face of it is missing, or doesn't meet the next",
            ),
            (SolidFault::Invalid, "isn't valid, even healed"),
            (
                SolidFault::Volume {
                    volume: -6000.0,
                    area: 2200.0,
                },
                "has a volume of -6000 mm³ in 2200 mm² of faces, so it's inside out, or its \
                 faces cross",
            ),
            (
                SolidFault::Volume {
                    volume: -5e-14,
                    area: 800.0,
                },
                "has a volume of -5e-14 mm³ in 800 mm² of faces, which is none to speak of",
            ),
            (
                SolidFault::Tolerance { tolerance: 1e15 },
                "has a tolerance of 1e15 mm, past 1 mm",
            ),
            (
                SolidFault::Tolerance {
                    tolerance: 1.000_000_1,
                },
                "has a tolerance of 1.0000001 mm, past 1 mm",
            ),
            (
                refused(None),
                "can't be used: OCCT couldn't loft the sections' outer loops: OCCT failed inside \
                 the loft and caught its own error",
            ),
        ];
        for (fault, words) in said {
            assert_eq!(fault.to_string(), words);
        }
        // What OCCT said of it is kept, for the core to say as an error's cause.
        let SolidFault::Refused(kept) = refused(Some("StdFail_NotDone")) else {
            panic!("a refusal");
        };
        assert_eq!(kept.cause.as_deref(), Some("StdFail_NotDone"));
    }

    #[test]
    fn a_file_not_read_says_why_by_its_entitys_number_and_what_to_do() {
        let export = "export the file again as STEP (AP203, AP214, or AP242)";
        let damaged = format!("the file is damaged: {export}");
        let fewer = "export the parts you need, or fewer of them at a time";
        let each = "export each part to a STEP file of its own (AP203, AP214, or AP242)";
        let as_one = "export the solids where they stand as one part, with no assembly, mapped \
                      shape, or drawing, to STEP (AP203, AP214, or AP242)";
        let said = [
            (
                StepFault::NotStep,
                "the file isn't a STEP file Silico can read",
                export,
            ),
            (
                StepFault::Unread {
                    entity: 214,
                    what: "Parameter n0.3 (magnitude) not a Real".to_owned(),
                },
                "the STEP file's entity #214 isn't written as its kind is (Parameter n0.3 \
                 (magnitude) not a Real)",
                &damaged,
            ),
            (
                StepFault::Damaged {
                    what: "Unresolved Reference, Ent.Id.#18 Param.n0 2 (Id.#21)".to_owned(),
                },
                "the STEP file doesn't hold together (Unresolved Reference, Ent.Id.#18 Param.n0 \
                 2 (Id.#21))",
                &damaged,
            ),
            (
                StepFault::NoPart { entity: 71 },
                "the STEP file's use #71 of a part places a shape that's no part's, or not a \
                 part's alone, so what stands there isn't known",
                &damaged,
            ),
            // To a millionth, and no −0.
            (
                StepFault::Misplaced {
                    entity: 214,
                    came: [0.0, -0.0, 12.000_000_4],
                    put: Some([-4e-7, 25.4, -0.000_002]),
                },
                "the STEP file's solid #214 was read moved by (0, 0, 12) mm, and by the file's \
                 placements and frames it's moved by (0, 25.4, -2e-6) mm, or turned another way",
                as_one,
            ),
            (
                StepFault::Misplaced {
                    entity: 214,
                    came: [1.5, 0.0, -1e9],
                    put: None,
                },
                "the STEP file's solid #214 was read moved by (1.5, 0, -1e9) mm, and the file \
                 doesn't say where it stands",
                as_one,
            ),
            (
                StepFault::Repeated { entity: 214 },
                "the STEP file's solid #214 was read more often in one place than the file puts \
                 it there",
                as_one,
            ),
            (
                StepFault::Unaccounted { entity: 214 },
                "the STEP file's entity #214 puts a part or a shape somewhere by the file's text \
                 or by OCCT's reading of it, and not by both, so what became of it isn't known",
                as_one,
            ),
            (
                StepFault::TwoUnits { entity: 214 },
                "the STEP file's entity #214 is of solids measured in two different units, so it \
                 has two sizes",
                each,
            ),
            (
                StepFault::FarPoint {
                    entity: 17,
                    value: -2e9,
                },
                "the STEP file's point #17 has a coordinate of -2e9, past 1e9",
                &damaged,
            ),
            // Rounded, it would be the limit: it's said whole.
            (
                StepFault::FarPoint {
                    entity: 17,
                    value: -1_000_000_100.0,
                },
                "the STEP file's point #17 has a coordinate of -1.0000001e9, past 1e9",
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
                StepFault::TooManyPlaces { places: 163_838 },
                "the STEP file's assembly comes to at least 163838 parts, shapes, and solids, more \
                 than the 100000 Silico reads",
                fewer,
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
                StepFault::Scales {
                    entity: 88,
                    scale: 1.000_000_000_1,
                },
                "the STEP file's placement #88 scales what it places by 1.0000000001, and a part \
                 is placed at its own size",
                "scale the part itself in the program that made it, and export it again",
            ),
            (
                StepFault::Mirrors { entity: 88 },
                "the STEP file's placement #88 mirrors what it places, and a part is placed as it is",
                "mirror the part itself in the program that made it, and export it again",
            ),
            (
                StepFault::AxesUnsaid { entity: 88 },
                "the STEP file's placement #88 doesn't say which way each of its axes \
                 points, so what it places could come turned or mirrored",
                "place the part itself in the program that made it, and export it again",
            ),
            (
                StepFault::NoFrames { entity: 88 },
                "the STEP file's placement #88 gives no two frames of the shapes it's between to \
                 place by, nor an operator from its shape's own origin, so where it puts a part \
                 isn't known",
                "place the part itself in the program that made it, and export it again",
            ),
            (
                StepFault::NoLengthUnit { entity: 214 },
                "the STEP file gives no unit for the lengths of its representation #214",
                "export it again with a length unit",
            ),
            (
                StepFault::UnclearUnit { entity: 214 },
                "the STEP file gives the lengths or the angles of its representation #214 two \
                 units, or one that isn't of metres or of radians, so what size they are isn't \
                 known",
                "export it again with one length unit and one angle unit",
            ),
            (
                StepFault::NoAngleUnit {
                    entity: 214,
                    angle: 30,
                },
                "the STEP file gives no unit for the angles of its representation #214, and #30 \
                 states one",
                "export it again with an angle unit",
            ),
            (
                StepFault::LengthUnit {
                    entity: 214,
                    millimetres: 1e300,
                },
                "the STEP file's unit of length for its representation #214 is 1e300 mm, and \
                 Silico reads one from 1e-7 to 1e7 mm",
                &damaged,
            ),
            // Rounded, each would be the limit it's past.
            (
                StepFault::LengthUnit {
                    entity: 214,
                    millimetres: 10_000_001.0,
                },
                "the STEP file's unit of length for its representation #214 is 1.0000001e7 mm, \
                 and Silico reads one from 1e-7 to 1e7 mm",
                &damaged,
            ),
            (
                StepFault::LengthUnit {
                    entity: 214,
                    millimetres: 0.999_999_9e-7,
                },
                "the STEP file's unit of length for its representation #214 is 9.999999e-8 mm, \
                 and Silico reads one from 1e-7 to 1e7 mm",
                &damaged,
            ),
            (
                StepFault::AngleUnit {
                    entity: 214,
                    radians: -0.0174533,
                },
                "the STEP file's unit of angle for its representation #214 is -0.0174533 radians, \
                 and Silico reads one from 1e-7 to 7 radians",
                &damaged,
            ),
            (
                StepFault::TooManySolids { solids: 1024 },
                "the STEP file comes to 1024 solids, more than the 1000 Silico reads",
                fewer,
            ),
            (
                StepFault::TooManySolids { solids: u64::MAX },
                "the STEP file comes to 18446744073709551615 or more solids, more than the 1000 \
                 Silico reads",
                fewer,
            ),
            (
                StepFault::Unnumbered,
                "the STEP file's solids can't be told apart",
                each,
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
    fn a_solid_thicker_than_the_tolerance_is_sound_and_no_other() {
        // A box of 6000 mm³ in 2200 mm². Of that area, 2.2e-4 mm³ is 1e-7 mm on average.
        assert_eq!(unsound(&boxed()), None);
        let of = |volume: f64| unsound(&ShapeSummary { volume, ..boxed() });
        assert_eq!(of(2.21e-4), None);
        for volume in [2.19e-4, 5e-14, 0.0, -0.0, -6000.0, f64::INFINITY] {
            let area = 2200.0;
            assert_eq!(of(volume), Some(SolidFault::Volume { volume, area }));
        }
        assert!(matches!(
            of(f64::NAN),
            Some(SolidFault::Volume { volume, .. }) if volume.is_nan()
        ));
        // As thick as the tolerance itself is as good as nothing, and a last digit more isn't:
        // 1e-6 mm³ in 10 mm² is 1e-7 mm. And nothing at all is nothing.
        assert_eq!(LENGTH_TOLERANCE * 10.0, 1e-6);
        let in_area = |volume: f64, area: f64| {
            unsound(&ShapeSummary {
                volume,
                area,
                ..boxed()
            })
        };
        for (volume, area) in [(1e-6, 10.0), (0.0, 0.0)] {
            let none = SolidFault::Volume { volume, area };
            assert_eq!(in_area(volume, area), Some(none));
        }
        assert_eq!(in_area(1e-6_f64.next_up(), 10.0), None);
        // However small it is: a cube of 1 µm.
        let small = ShapeSummary {
            volume: 1e-9,
            area: 6e-6,
            ..boxed()
        };
        assert_eq!(unsound(&small), None);
    }

    /// No turn, moved by `by`.
    fn moved(by: [f64; 3]) -> StepPlace {
        StepPlace([
            [1.0, 0.0, 0.0, by[0]],
            [0.0, 1.0, 0.0, by[1]],
            [0.0, 0.0, 1.0, by[2]],
        ])
    }

    /// Turned 60° about z, then moved by `by`: x goes to (½, √3⁄2, 0), and y to (−√3⁄2, ½, 0).
    fn turned(by: [f64; 3]) -> StepPlace {
        let h = 3f64.sqrt() / 2.0;
        StepPlace([
            [0.5, -h, 0.0, by[0]],
            [h, 0.5, 0.0, by[1]],
            [0.0, 0.0, 1.0, by[2]],
        ])
    }

    #[test]
    fn a_place_is_a_turn_and_a_move_and_nothing_else() {
        // As it is, moved, turned, turned half round about x, and out by a rounding.
        for place in [
            moved([0.0; 3]),
            moved([1e9, -3.0, 0.0]),
            turned([1.0, 2.0, 3.0]),
            StepPlace([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0, 0.0],
            ]),
            StepPlace([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0 + 4e-10, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ]),
        ] {
            assert!(place.is_rigid(), "{place:?}");
        }
        // A mirror in each axis's plane, and in the origin; a scale, along one axis or all; a
        // shear each way; a column of nothing; and what isn't a number.
        let with = |row: usize, column: usize, value: f64| {
            let mut place = moved([0.0; 3]);
            place.0[row][column] = value;
            place
        };
        let mut hostile = vec![
            StepPlace([
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, -1.0, 0.0, 0.0],
                [0.0, 0.0, -1.0, 0.0],
            ]),
            StepPlace([
                [2.0, 0.0, 0.0, 0.0],
                [0.0, 2.0, 0.0, 0.0],
                [0.0, 0.0, 2.0, 0.0],
            ]),
        ];
        for k in 0..3 {
            hostile.extend([-1.0, 2.0, 0.0, 1.0 + 1e-8, f64::NAN].map(|x| with(k, k, x)));
            hostile.extend([1e-8, -1e-8, f64::NAN].map(|x| with(k, (k + 1) % 3, x)));
            hostile.extend([1e-8, f64::INFINITY].map(|x| with(k, (k + 2) % 3, x)));
            hostile.extend([f64::NAN, f64::INFINITY].map(|x| with(k, 3, x)));
        }
        for place in hostile {
            assert!(!place.is_rigid(), "{place:?}");
        }
    }

    #[test]
    fn a_places_reach_is_its_boxs_farthest_corner() {
        // Where it is, a 10 × 20 × 30 box reaches its farthest side: 30, or 1005 moved 1000
        // below; and either way along an axis.
        let box_ = [[0.0; 3], [10.0, 20.0, 30.0]];
        assert_eq!(moved([0.0; 3]).reach(box_), 30.0);
        assert_eq!(moved([0.0, -1000.0, 0.0]).reach(box_), 1000.0);
        assert_eq!(moved([0.0, 1000.0, 0.0]).reach(box_), 1020.0);
        assert_eq!(
            moved([-1000.0, 0.0, 0.0]).reach([[-5.0; 3], [5.0; 3]]),
            1005.0
        );
        // Turned 60° about z, its corner (10, 20) is at y = 10·√3⁄2 + 20·½ and (0, 20) at
        // x = −20·√3⁄2, each then moved.
        let h = 3f64.sqrt() / 2.0;
        let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-12 * b, "{a} for {b}");
        close(turned([0.0, 100.0, 0.0]).reach(box_), 110.0 + 10.0 * h);
        close(turned([-100.0, 0.0, 0.0]).reach(box_), 100.0 + 20.0 * h);
        close(turned([0.0, 0.0, 100.0]).reach(box_), 130.0);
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

    fn stated(came: StepCame) -> StepShape {
        StepShape {
            entity: 1,
            product: String::new(),
            came,
        }
    }

    fn sound() -> StepShape {
        stated(StepCame::Solid(Box::new(read())))
    }

    fn at(shape: u32) -> StepSolid {
        StepSolid {
            shape,
            place: moved([0.0; 3]),
            far: None,
        }
    }

    /// `shapes`, placed as `solids` says.
    fn file(shapes: Vec<StepShape>, solids: Vec<StepSolid>) -> StepRead {
        StepRead {
            shapes,
            solids,
            loose: LooseShapes::default(),
            uses: StepUses::default(),
            left_out: StepLeftOut::default(),
            unknown: StepUnknown::default(),
            triangulated: 0,
            other_files: 0,
        }
    }

    const NOTHING: ShapeCounts = ShapeCounts {
        solids: 0,
        loose: LooseShapes {
            shells: 0,
            faces: 0,
            wires: 0,
            edges: 0,
            vertices: 0,
        },
    };

    #[test]
    fn a_reply_whose_tables_agree_is_taken() {
        assert_eq!(read().validate(), Ok(()));
        let mut good = file(
            vec![
                sound(),
                stated(StepCame::Faulty(SolidFault::Open)),
                stated(StepCame::Otherwise(NOTHING)),
                stated(StepCame::Otherwise(ShapeCounts {
                    solids: 2,
                    ..NOTHING
                })),
            ],
            // The first placed again after the others, turned; and too far.
            vec![
                at(0),
                at(1),
                at(2),
                StepSolid {
                    place: turned([1.0; 3]),
                    ..at(0)
                },
                at(3),
                StepSolid {
                    place: moved([0.0, 1e6, 0.0]),
                    far: Some(1_000_020.0),
                    ..at(0)
                },
            ],
        );
        good.loose.shells = 3;
        good.left_out = StepLeftOut {
            total: u32::MAX,
            first: (1..=100).collect(),
        };
        good.uses.left = u32::MAX;
        assert_eq!(good.validate(), Ok(()));
        // Each solid with its shape, in order.
        let shapes: Vec<&StepCame> = good.placed().map(|(_, shape)| &shape.came).collect();
        assert_eq!(shapes.len(), 6);
        assert_eq!(shapes[3], &good.shapes[0].came);
        assert_eq!(shapes[4], &good.shapes[3].came);
        assert_eq!(file(vec![], vec![]).validate(), Ok(()));
        let failed = stated(StepCame::Otherwise(NOTHING));
        assert_eq!(
            file(vec![failed.clone()], vec![at(0); 1000]).validate(),
            Ok(())
        );
        assert_eq!(
            file(vec![failed], vec![at(0); 1001]).validate(),
            Err("it has 1001 solids".to_owned())
        );
    }

    #[test]
    fn what_was_left_out_is_named_in_order_and_past_a_hundred_counted() {
        let of = |entities: std::ops::RangeInclusive<u32>| StepLeftOut::of(&entities.collect());
        assert_eq!(StepLeftOut::of(&BTreeSet::new()), StepLeftOut::default());
        let hundred: Vec<u32> = (7..=106).collect();
        for (all, total) in [(7..=106, 100), (7..=107, 101)] {
            let left = of(all);
            assert_eq!((left.total, &left.first), (total, &hundred));
        }
        let read = |total, first: &[u32], left| StepRead {
            uses: StepUses {
                left,
                ..StepUses::default()
            },
            left_out: StepLeftOut {
                total,
                first: first.to_vec(),
            },
            ..file(vec![], vec![])
        };
        assert_eq!(read(2, &[4, 9], 2).validate(), Ok(()));
        for (wrong, says) in [
            (read(3, &[4, 9], 2), "2 are named of 3 left out"),
            (read(101, &[4], 0), "1 are named of 101 left out"),
            (read(1, &[4, 9], 0), "2 are named of 1 left out"),
            (read(2, &[9, 4], 0), "#4 is named left out after #9"),
            (read(2, &[4, 4], 0), "#4 is named left out after #4"),
            (read(2, &[4, 9], 3), "3 uses are left out, of 2 left out"),
        ] {
            assert_eq!(wrong.validate(), Err(says.to_owned()));
        }
    }

    #[test]
    fn unknown_kinds_are_named_in_order_each_once_and_past_twenty_counted() {
        assert_eq!(StepUnknown::of(&BTreeMap::new()), StepUnknown::default());
        let kind = |kind: &str, statements| StepUnknownKind {
            kind: kind.to_owned(),
            statements,
        };
        let some = BTreeMap::from([("XBLOCK", 2), ("TACTILE_NOTE", 1)]);
        assert_eq!(
            StepUnknown::of(&some),
            StepUnknown {
                total: 2,
                first: vec![kind("TACTILE_NOTE", 1), kind("XBLOCK", 2)],
            }
        );
        let names: Vec<String> = (10..31).map(|n| format!("KIND_{n}")).collect();
        for (many, total) in [(20, 20), (21, 21)] {
            let all = names.iter().take(many).map(|name| (name.as_str(), 3));
            let unknown = StepUnknown::of(&all.collect());
            assert_eq!((unknown.total, unknown.first.len()), (total, 20));
            assert_eq!(unknown.first.last(), Some(&kind("KIND_29", 3)));
        }
        // A name of a hundred characters is whole, and two that differ only past them are one
        // kind.
        let long = "K".repeat(100);
        let [one, other] = ["A", "B"].map(|end| format!("{long}{end}"));
        let all = [(&long, 1), (&one, 2), (&other, u32::MAX)];
        let all = all.map(|(name, statements)| (name.as_str(), statements));
        assert_eq!(
            StepUnknown::of(&BTreeMap::from(all)),
            StepUnknown {
                total: 1,
                first: vec![kind(&long, u32::MAX)],
            }
        );

        let read = |total, first: Vec<StepUnknownKind>| StepRead {
            unknown: StepUnknown { total, first },
            ..file(vec![], vec![])
        };
        let twenty = || names.iter().take(20).map(|name| kind(name, 1)).collect();
        for good in [
            read(1, vec![kind(&long, 1)]),
            read(2, vec![kind("A", 1), kind("B", u32::MAX)]),
            read(20, twenty()),
            read(u32::MAX, twenty()),
        ] {
            assert_eq!(good.validate(), Ok(()));
        }
        for (wrong, says) in [
            (read(1, vec![]), "0 kinds are named of 1 unknown"),
            (
                read(0, vec![kind("A", 1)]),
                "1 kinds are named of 0 unknown",
            ),
            (
                read(21, vec![kind("A", 1)]),
                "1 kinds are named of 21 unknown",
            ),
            (
                read(1, vec![kind(&one, 1)]),
                "an unknown kind's name is 101 characters, and 1 statements are of it",
            ),
            (
                read(1, vec![kind("", 1)]),
                "an unknown kind's name is 0 characters, and 1 statements are of it",
            ),
            (
                read(1, vec![kind("A", 0)]),
                "an unknown kind's name is 1 characters, and 0 statements are of it",
            ),
            (
                read(2, vec![kind("B", 1), kind("A", 1)]),
                "the unknown kind A is after B",
            ),
            (
                read(2, vec![kind("A", 1), kind("A", 1)]),
                "the unknown kind A is after A",
            ),
        ] {
            assert_eq!(wrong.validate(), Err(says.to_owned()));
        }
    }

    #[test]
    fn a_reply_whose_places_contradict_it_isnt_taken() {
        let two = || vec![sound(), stated(StepCame::Faulty(SolidFault::Invalid))];
        let far = |shape: u32, far: f64| StepSolid {
            far: Some(far),
            ..at(shape)
        };
        let mirrored = StepSolid {
            place: StepPlace([
                [-1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ]),
            ..at(1)
        };
        for (solids, wrong) in [
            (vec![at(0), at(1), at(2)], "solid 3: it's shape 2 of 2"),
            (
                vec![at(1), at(0)],
                "solid 1: it's shape 1, and shape 0 isn't placed",
            ),
            (vec![at(0), at(0)], "shape 1 is placed nowhere"),
            (vec![], "shape 0 is placed nowhere"),
            (
                vec![at(0), mirrored],
                "solid 2: its place isn't a turn and a move: [[-1.0, 0.0, 0.0, 0.0], [0.0, 1.0, \
                 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]",
            ),
            (
                vec![far(0, 1e6), at(1)],
                "solid 1: it's said to reach 1000000 mm, too far",
            ),
            (
                vec![at(0), far(1, 2e6)],
                "solid 2: it's said to be too far, and it isn't a solid",
            ),
        ] {
            assert_eq!(file(two(), solids).validate(), Err(wrong.to_owned()));
        }
        // A distance that isn't a number is past it.
        assert_eq!(
            file(two(), vec![far(0, f64::NAN), at(1)]).validate(),
            Ok(())
        );
    }

    #[test]
    fn a_reply_that_contradicts_itself_isnt_taken_and_says_which_shape() {
        let of = |change: &dyn Fn(&mut ReadSolid)| {
            let mut solid = read();
            change(&mut solid);
            file(
                vec![sound(), stated(StepCame::Solid(Box::new(solid)))],
                vec![at(0), at(1)],
            )
            .validate()
            .unwrap_err()
        };
        let not_valid = "shape 1: it isn't said to be valid";
        assert_eq!(of(&|s| s.summary.valid = false), not_valid);
        for shape in [
            ShapeData::unchecked(Blob::inline(vec![1])),
            ShapeData::checked(Blob::inline(vec![1]), false),
        ] {
            assert_eq!(of(&|s| s.shape = shape.clone()), not_valid);
        }
        assert_eq!(
            of(&|s| s.summary.volume = 0.0),
            "shape 1: it has a volume of 0 mm³ in 2200 mm² of faces, which is none to speak of"
        );
        assert_eq!(
            of(&|s| s.summary.faces = 2),
            "shape 1: it describes 1 faces, and its summary counts 2"
        );
        assert_eq!(
            of(&|s| s.summary.edges = 0),
            "shape 1: it describes 1 edges, and its summary counts 0"
        );
        assert_eq!(
            of(&|s| s.description.vertices.clear()),
            "shape 1: it describes 0 vertices, and its summary counts 1"
        );
        // The description's own check, and the topology's, each in its own words.
        assert!(of(&|s| s.description.edges[0].length = f64::NAN).starts_with("shape 1: "));
        assert!(of(&|s| s.topology.solid_faces.clear()).starts_with("shape 1: "));
        // A solid said to have come as something else.
        let one = StepCame::Otherwise(ShapeCounts {
            solids: 1,
            ..NOTHING
        });
        assert_eq!(
            file(vec![stated(one)], vec![at(0)]).validate(),
            Err("shape 0: it's one solid said to be something else".to_owned())
        );
    }
}
