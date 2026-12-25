//! Why a worker refused a request or failed it, as data (M2.0). A worker sends a
//! [`Refusal`]: the reason, the elements at fault as [`ElementRef`]s (every one), the
//! parameter at fault, and the values that matter, but no element names and no sentences.
//! The core names the elements (as the document names them) and has the refusal described
//! with those names ([`Refusal::describe`]): the message and the suggestion are written
//! here, from the data, so both ends say the same thing and the worker says none of it.
//! OCCT's own words, when it gave any, travel beside the refusal as its cause.

use serde::{Deserialize, Serialize};

use crate::path::loop_name;
use crate::{
    BooleanOp, DraftStatus, ElementKind, ElementRef, FaceOffset, FailureKind, ImageFault,
    LENGTH_TOLERANCE, LoftStatus, LooseElements, OFFSET_FIELD, OffsetStatus, PipeStatus,
    SidesTrouble, format_number, format_significant,
};

/// What to do when the kernel runs out of memory.
pub const OUT_OF_MEMORY: &str =
    "free some memory, or make the part or sketch simpler, and try again";

/// Why a request was refused or failed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Refusal {
    /// A shape with nothing in it was given where one was needed.
    NoShape,
    /// OCCT gave back nothing where it should have made something.
    NothingReturned { what: Returned },
    /// OCCT (or Silico's bridge to it) threw, doing `operation`; its words are the cause.
    /// `edges`, for a fillet or chamfer, the edges it was given.
    Occt {
        operation: Operation,
        edges: Vec<u32>,
    },
    /// OCCT did `operation`, but its result isn't valid, so it's refused. `edges`, for a
    /// fillet or chamfer, the edges it was given.
    ResultInvalid {
        operation: Operation,
        edges: Vec<u32>,
    },
    /// OCCT couldn't build a fillet or chamfer, and said where: `edges`, the given edges, in
    /// increasing order, in the contours whose surfaces it couldn't build and (a fillet's) in
    /// those reaching a corner it couldn't blend. Its words, where it threw, are the cause,
    /// which errors prefer to the message naming the edges (the edges are the error's
    /// elements either way).
    EdgesFailed {
        dressing: DressingKind,
        edges: Vec<u32>,
    },
    /// Bytes too few to hold a B-rep and its checksum.
    BrepTooShort,
    /// A B-rep whose checksum doesn't match.
    BrepCorrupted,
    /// A B-rep OCCT reads, but can't work on correctly.
    BrepDefect { defect: BrepDefect },
    /// The bridge reported a B-rep defect this side doesn't know.
    UnknownBrepDefect { code: u32 },
    /// A value the operation can't take: the worker's own guard, the same check the core
    /// makes before sending (the protocol's), so the message is that check's.
    InvalidParameter { parameter: String, message: String },
    /// OCCT merged a profile's corners `first` and `second` (1-based, next to each other),
    /// finding them within its tolerance as it measures, and made `sides` sides of
    /// `corners` corners.
    CornersMerged {
        corners: u32,
        sides: u32,
        first: u32,
        second: u32,
    },
    /// A boolean's input with nothing in it.
    BooleanInputEmpty { op: BooleanOp, role: Role },
    /// A boolean whose result has nothing in it, or no volume.
    BooleanResultEmpty { op: BooleanOp },
    /// A fillet or chamfer given no edges.
    NoEdges { dressing: DressingKind },
    /// An edge number the shape doesn't have; it has `count` edges.
    EdgeMissing { edge: u32, count: u32 },
    /// An edge listed more than once.
    EdgeTwice { edge: u32 },
    /// Edges OCCT can't fillet or chamfer, in increasing order, and why.
    EdgesRefused {
        dressing: DressingKind,
        troubles: Vec<EdgeTrouble>,
    },
    /// A mesh deflection that isn't a positive, finite length.
    DeflectionInvalid { deflection: f64 },
    /// A mesh deflection finer than this shape allows (`floor`).
    DeflectionTooFine { deflection: f64, floor: f64 },
    /// A shape whose extent is too large, or not finite, to mesh.
    ExtentNotFinite,
    /// Faces OCCT couldn't mesh, on a shape that isn't valid: the core's decision, from a
    /// mesh that says so (a worker never sends it). `faces`, the first of them, 1-based, in
    /// order, up to [`FACES_NAMED`]; `count`, how many there are, at least as many as `faces`
    /// lists (and more only when it lists [`FACES_NAMED`]).
    FacesUnmeshed { faces: Vec<u32>, count: u64 },
    /// A measure of the shape that isn't finite: which (`volume`, `center x`, ...).
    NotFinite { quantity: String, value: f64 },
    /// A description of the shape's elements that no shape has, finite but out of range (a
    /// direction that isn't a unit vector, a negative area, an edge of length 0 that isn't
    /// degenerated): the element, its `kind` and 1-based `number` in the shape (OCCT's
    /// `TopExp::MapShapes` order), as data, for the core to name; and `problem`, naming the
    /// value (`Description::validate`).
    DescriptionImpossible {
        kind: ElementKind,
        number: u32,
        problem: String,
    },
    /// Silico's bridge has no result check for an operation on this many shapes.
    ResultCheckMissing { inputs: u32 },
    /// Silico's bridge reported a history it shouldn't have.
    MalformedHistory { defect: HistoryDefect },
    /// Silico's own fillet or chamfer code had no edge to refuse.
    NoEdgeToRefuse { dressing: DressingKind },
    /// A test operation sent to a production worker.
    TestOperation { op: String },
    /// An operation another kind of worker answers (a sketch solve sent to the kernel
    /// worker, or a kernel operation to the sketch worker).
    OtherWorkersOp { op: String },
    /// The sketch worker's bridge threw (PlaneGCS itself never does): a bug in Silico; its
    /// words are the cause.
    SolverThrew,
    /// PlaneGCS's solution has a value that isn't finite, or is beyond a kilometre (or as
    /// many radians) from 0, so the next solve couldn't start from it: `value`, its place in
    /// the system.
    SolutionOutOfReach { value: u32 },
    /// Floating-point traps found on after `op` (trap-enable bits `mask`).
    FpTrapsOn { mask: u32, op: String },
    /// Something went wrong in the worker itself, in a test worker's words.
    Internal { what: String },
    /// A worker ran out of memory (OCCT's `Standard_OutOfMemory`, `std::bad_alloc` in the
    /// kernel's or the sketch worker's C++, or the render worker's GPU, lavapipe's being the
    /// machine's memory): a shortage, not the values' fault, so the same request may succeed
    /// once memory is free. Its words are the cause.
    OutOfMemory,
    /// A drag's move or end (`op`) with no drag under way in the sketch worker: none was
    /// begun, or one ended (by its end, a solve, a begin that found conflicts, or the
    /// worker's restart).
    NoDragSession { op: String },
    /// A sweep of a profile's faces that would make a flat "solid": a prism along their
    /// plane, or a revolution about an axis out of it (`parameter`, the request's field:
    /// `vector`, `direction`, or `axis`). The core never sends one; the kernel refuses it
    /// before OCCT, which builds a solid of volume 0 and calls it valid.
    SweepFlat { parameter: String, message: String },
    /// An export whose tolerance, in mm, is less than twice what rounding the shape's
    /// coordinates to the 32 bits a 3MF reader takes can move them (`rounding`, for a shape
    /// reaching `reach` mm from the origin): the rounding may take at most half of it
    /// (`export_deflection`).
    RoundingPastTolerance {
        tolerance: f64,
        rounding: f64,
        reach: f64,
    },
    /// An export's mesh of more `triangles`, in all, than the `limit` an export may have
    /// ([`crate::MAX_EXPORT_TRIANGLES`]); or, `unraised`, the mesh of the same shape with no
    /// face's deflection raised for its own tolerance (OCCT's `ForceFaceDeflection`), which
    /// the faces OCCT raised are compared with, the worker's limit holding for it too
    /// (docs/ports/mesh-export.md, rule 7).
    TooManyTriangles {
        triangles: u64,
        limit: u64,
        unraised: bool,
    },
    /// OCCT's `BRepExtrema_DistShapeShape` found no least distance between two elements
    /// ([`crate::Op::Distance`]): it isn't done.
    DistanceNotDone,
    /// An element a request names, by `parameter`, that its shape hasn't: `element`, of a
    /// shape with `count` of its kind ([`crate::Op::Distance`]). As [`Refusal::EdgeMissing`],
    /// it isn't the shape's, so it's named by its parameter and its number.
    ElementMissing {
        parameter: String,
        element: ElementRef,
        count: u32,
    },
    /// The render worker found no adapter its policy lets it draw on: under the default,
    /// no CPU adapter (Mesa's lavapipe, its compiled-in paths gone, or none built in).
    /// `cause` names what it looked for and what it found.
    NoAdapter { cause: String },
    /// The simulation worker couldn't start the solver, `program`, and the system's number for
    /// why: missing, not a program this machine runs, or the machine short of something.
    SolverNotStarted { program: String, errno: i32 },
    /// The system refused a worker something it asked for, `what` it was doing, with the
    /// system's number for why. The core sorts these, as it does its own: a full disk, or a
    /// machine short of files or processes, is no bug.
    SystemFailed { what: String, errno: i32 },
    /// A reply the worker made but couldn't send: `bytes` encoded, past the `limit` a frame
    /// may carry ([`crate::MAX_FRAME_LEN`]). Sent in the reply's place, so the worker goes
    /// on, rather than ending as if it had crashed.
    ReplyTooLarge { bytes: u64, limit: u64 },
    /// The shape of an operation on one solid (a thick solid's, a draft's) that isn't one
    /// solid and nothing else: it has `solids`, and `loose` faces, edges, and vertices in no
    /// solid (docs/ports/shell.md, §7; FreeCAD's Part Thickness takes exactly one solid,
    /// `a1bf6277f1`; docs/ports/draft.md, §7.1). OCCT would offset the solid alone, dropping
    /// the rest, and a loose face removed would leave the solid closed.
    NotOneSolid {
        operation: Operation,
        solids: u32,
        loose: LooseElements,
    },
    /// A thick solid that removes every one of the solid's `faces`: none is left to offset,
    /// and OCCT gives the solid back unchanged.
    EveryFaceRemoved { faces: u32 },
    /// OCCT's offset for a thick solid isn't done: `status`, `BRepOffset_MakeOffset::Error()`
    /// as it said it. OCCT names no face with it.
    OffsetNotDone { status: OffsetStatus },
    /// OCCT's thick solid offset no face: it gave the solid back as it was (a wall thicker
    /// than half the solid).
    NothingOffset,
    /// Offset faces that don't lie `thickness` (the request's, unsigned) from their faces,
    /// each by its input face, in increasing order, every one: OCCT offset each through its
    /// centre of curvature (docs/ports/shell.md, §2).
    OffsetsOff {
        offsets: Vec<FaceOffset>,
        thickness: f64,
    },
    /// A thick solid offset inward whose result reaches `distance` mm outside its input's
    /// tight bounding box on some side: OCCT carried a wall thicker than a floor or flange on
    /// a removed face past that face, where an inward wall takes material away and adds none
    /// (docs/ports/shell.md, §7, #735).
    ReachesOutside { distance: f64 },
    /// OCCT's sweep of the profile's loop `profile_loop` (0 its outer, then its holes, as the
    /// face holds them) along the path isn't done: `status`, `GetStatus()` as it said it.
    SweepNotDone {
        profile_loop: u32,
        status: PipeStatus,
    },
    /// OCCT would place the profile's loop `profile_loop` `abscissa` mm along the path from
    /// its first point, not `expected`, where the core finds the path crosses the profile's
    /// plane inside it (docs/ports/sweep.md, decision 6): OCCT takes the crossing nearest the
    /// loop's centre, which may be another. Refused before anything is swept, as no check of
    /// the result can see it.
    LoopMisplaced {
        profile_loop: u32,
        abscissa: f64,
        expected: f64,
    },
    /// OCCT's loft isn't done: `chain`, the loops it was lofting (0 the outer loops, 1 the
    /// hole's), and `status`, OCCT's status for it.
    LoftNotDone { chain: u32, status: LoftStatus },
    /// OCCT lofted `chain`'s loops (0 the outer loops, 1 the hole's) but left an end that
    /// isn't a point without its face: it found no plane for that end's loop.
    LoftNoEndFace { chain: u32 },
    /// OCCT's draft refused to add `face` (numbered from 1 in the input): `status`, as
    /// `BRepOffsetAPI_DraftAngle::Status()` said it, and `problem`, the input's element it
    /// blamed (`ProblematicShape()`), or none where it blamed nothing of the input's. A face
    /// other than `face` is one its tangent chain reached (docs/ports/draft.md, §2's I).
    DraftAddRefused {
        face: u32,
        status: DraftStatus,
        problem: Option<ElementRef>,
    },
    /// OCCT's draft added every face but couldn't build: `status`, and `problem`, the input's
    /// element it blamed, or none (docs/ports/draft.md, §2's L′).
    DraftBuildRefused {
        status: DraftStatus,
        problem: Option<ElementRef>,
    },
    /// A face OCCT's draft would draft (numbered from 1 in the input, listed or reached by
    /// tangency) comes to a point at edge `tip`, a degenerated edge (a cone's tip): its build
    /// would crash, as FreeCAD 1.1.3's does, so it's refused before it's built.
    DraftFaceComesToAPoint { face: u32, tip: u32 },
    /// A draft whose history doesn't map its input's faces, edges, and vertices one for one
    /// onto its result's (docs/ports/draft.md, decision 5): `fault`, the first way it doesn't.
    DraftNotOneToOne { fault: ImageFault },
    /// An operation on one solid whose result has `solids` solids, not one.
    ResultNotOneSolid { operation: Operation, solids: u32 },
    /// The sides of edge `edge` ([`crate::Op::EdgeSides`]) can't be given, and why: the edge
    /// hasn't two, or has none at the point asked about.
    EdgeSidesRefused { edge: u32, trouble: SidesTrouble },
}

/// What OCCT gave back nothing of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Returned {
    Shape,
    Brep,
    Face,
    Mesh,
}

/// The operation OCCT was doing, for what to suggest when it fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
    /// A primitive, by its name (`box`, `sphere`, ...).
    Primitive {
        name: String,
    },
    Translate,
    Extrusion,
    Revolve,
    Boolean {
        op: BooleanOp,
    },
    Dressing {
        dressing: DressingKind,
    },
    Tessellate,
    /// Anything else: reading or writing B-reps, measuring.
    Other,
    /// Faces made from a profile's regions.
    MakeFaces,
    /// A solid hollowed into a wall (a shell's).
    ThickSolid,
    /// A profile swept along a path.
    Sweep,
    /// A solid through sections (a loft's).
    Loft,
    /// Faces of a solid tapered about a neutral plane (a draft's).
    Draft,
    /// A profile swept along a helix.
    Helix,
}

/// A boolean's input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    Base,
    Tool,
}

/// A fillet, or a chamfer of one of the size kinds (for what to suggest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DressingKind {
    Fillet,
    Chamfer { kind: ChamferKind },
}

/// The kind of a [`ChamferSize`](crate::ChamferSize).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChamferKind {
    Equal,
    TwoDistances,
    DistanceAngle,
}

/// An edge OCCT can't fillet or chamfer, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EdgeTrouble {
    pub edge: u32,
    pub trouble: Trouble,
}

/// Why OCCT can't fillet or chamfer an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trouble {
    /// A point where a surface closes (a sphere's pole, a cone's tip).
    Degenerate,
    NoFace,
    /// The shape is open there.
    OneFace,
    /// Solids touch along it.
    ManyFaces,
    /// It ends where the shape touches itself or another solid at a point.
    SharedCorner,
    /// It continues smoothly into edge `far`, which ends at such a point.
    ChainToSharedCorner {
        far: u32,
    },
    /// Its faces are tangent there to OCCT, or it's a seam.
    Smooth,
}

/// What OCCT reads in a B-rep but can't work on correctly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrepDefect {
    MirrorOrScale,
    LocationNotFinite,
    FaceWithoutSurface,
    PointNotFinite,
    CurveNotFinite,
    SurfaceNotFinite,
}

/// What's wrong with a history the bridge reported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryDefect {
    UnknownInput,
    WrongKind,
    UnknownElement,
    UnknownRelation,
    /// A topology that doesn't fit the result: a list for each face and edge, each element
    /// the result's, none twice.
    BadTopology,
}

/// A refusal in words: what went wrong, and what to try, if anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub message: String,
    pub suggestion: Option<String>,
}

/// The most faces a refusal of unmeshed faces names as elements: the first, in order. A
/// mesh can have a face for every byte of it, and the error stays small.
pub const FACES_NAMED: usize = 100;

/// The most faces a refusal of unmeshed faces names in its words; the rest are counted.
const FACES_IN_WORDS: usize = 8;

/// What to try when a shape's geometry can't be meshed.
const UNUSABLE_GEOMETRY: &str = "the shape's geometry is broken (a value too large, or not a number): rebuild it from its inputs";
/// What to try for a B-rep OCCT can't work on.
const REBUILD: &str = "rebuild the shape from its inputs";
/// What to try when a boolean's result was refused as invalid.
const NEARLY_MEET: &str = "faces or edges of the two shapes nearly meet: move one so they clearly overlap or stay clearly apart";
/// What to try when OCCT couldn't make a profile's faces.
const FACES_FAILED: &str = "OCCT couldn't build the profile's curves as edges: move each arc's ends onto its circle, and its curves' ends further apart";
/// What to try when a profile's faces were refused as invalid.
const FACES_INVALID: &str = "OCCT finds the profile's curves crossing or touching within its tolerance (1e-7 mm): move them further apart";
/// What to try when an offset is refused.
const OFFSET: &str = "move the shape by a finite offset, no more than a kilometre each way";
/// What to do about a thick solid that reaches outside its input ([`Refusal::ReachesOutside`]).
pub const REACHES_OUTSIDE: &str =
    "make the wall thinner than the thinnest floor or flange the removed face bounds";
/// What to try when OCCT couldn't build a thick solid.
const THICK_SOLID: &str = "try a thinner wall, or remove fewer faces: OCCT can't offset a face by more than its radius, a fillet's included, or a wall thicker than the solid is wide";
/// What to try when OCCT couldn't sweep a profile along its path.
const SWEEP: &str = "OCCT couldn't sweep this profile along its path: keep the profile's corners and edges off the axes of the path's arcs";
/// What to try when a sweep along a path was refused as invalid.
const SWEEP_INVALID: &str = "the sweep crosses itself or holds no volume: make each arc of the path wider than the profile reaches toward its centre, and keep a fixed sweep from turning back toward the profile's plane";
/// What to try when OCCT would place a loop elsewhere than the path crosses it.
const LOOP_MISPLACED: &str = "make the path cross the profile's plane only once near the profile, or move the profile so the path crosses it nearest its centre";
/// What to try when OCCT couldn't sweep a helix.
const HELIX: &str = "try another pitch, or a profile further from the axis: OCCT sweeps a helix's profile along a path a hundred times as far out, and a helix very fine against its size, or very steep, is past what it can build";
/// What to try when a helix was refused as invalid.
const HELIX_INVALID: &str = "try a larger pitch, or other turns: a helix whose turns nearly meet, or whose last turn is a sliver, isn't a valid solid";
/// What to try when a thick solid was refused as invalid.
const THICK_SOLID_INVALID: &str = "try another thickness: a wall as thick as half the solid's width, or as thin as OCCT's tolerance, isn't a solid";
/// What to try when OCCT couldn't build a draft.
const DRAFT: &str = "make the angle smaller: drafted faces that would meet across the part, or shrink a face to nothing, can't be built";
/// What to try when a draft was refused as invalid.
const DRAFT_INVALID: &str = "make the angle smaller, or lean the faces the other way: drafted faces that meet or cross where the solid had room make no solid";
/// What to try when a draft's result changed what a draft keeps.
const REPORT_DRAFT: &str = "report it with the document: a draft keeps the solid's faces, edges, and vertices, each modified into one of its own, and OCCT's result didn't";

impl Refusal {
    /// What kind of failure it is.
    pub fn kind(&self) -> FailureKind {
        match self {
            Refusal::BrepTooShort
            | Refusal::BrepCorrupted
            | Refusal::BrepDefect { .. }
            | Refusal::InvalidParameter { .. }
            | Refusal::CornersMerged { .. }
            | Refusal::BooleanInputEmpty { .. }
            | Refusal::NoEdges { .. }
            | Refusal::EdgeMissing { .. }
            | Refusal::EdgeTwice { .. }
            | Refusal::EdgesRefused { .. }
            | Refusal::DeflectionInvalid { .. }
            | Refusal::DeflectionTooFine { .. }
            | Refusal::NoDragSession { .. }
            | Refusal::SweepFlat { .. }
            | Refusal::RoundingPastTolerance { .. }
            | Refusal::TooManyTriangles { .. }
            | Refusal::ElementMissing { .. }
            | Refusal::ReplyTooLarge { .. }
            | Refusal::NotOneSolid { .. }
            | Refusal::EveryFaceRemoved { .. }
            | Refusal::LoopMisplaced { .. }
            | Refusal::EdgeSidesRefused { .. } => FailureKind::InvalidInput,
            Refusal::ResultInvalid { .. }
            | Refusal::DescriptionImpossible { .. }
            | Refusal::ReachesOutside { .. } => FailureKind::InvalidResult,
            Refusal::NoShape
            | Refusal::NothingReturned { .. }
            | Refusal::Occt { .. }
            | Refusal::EdgesFailed { .. }
            | Refusal::UnknownBrepDefect { .. }
            | Refusal::BooleanResultEmpty { .. }
            | Refusal::ExtentNotFinite
            | Refusal::FacesUnmeshed { .. }
            | Refusal::NotFinite { .. }
            | Refusal::SolutionOutOfReach { .. }
            | Refusal::DistanceNotDone
            | Refusal::OffsetNotDone { .. }
            | Refusal::NothingOffset
            | Refusal::OffsetsOff { .. }
            | Refusal::SweepNotDone { .. }
            | Refusal::LoftNotDone { .. }
            | Refusal::LoftNoEndFace { .. }
            | Refusal::DraftAddRefused { .. }
            | Refusal::DraftBuildRefused { .. }
            | Refusal::DraftFaceComesToAPoint { .. }
            | Refusal::DraftNotOneToOne { .. }
            | Refusal::ResultNotOneSolid { .. } => FailureKind::KernelFailed,
            Refusal::NoAdapter { .. } | Refusal::SolverNotStarted { .. } => {
                FailureKind::Unavailable
            }
            Refusal::TestOperation { .. } | Refusal::OtherWorkersOp { .. } => {
                FailureKind::UnknownOp
            }
            Refusal::ResultCheckMissing { .. }
            | Refusal::MalformedHistory { .. }
            | Refusal::NoEdgeToRefuse { .. }
            | Refusal::FpTrapsOn { .. }
            | Refusal::SolverThrew
            | Refusal::SystemFailed { .. }
            | Refusal::Internal { .. } => FailureKind::Internal,
            Refusal::OutOfMemory => FailureKind::ResourceExhausted,
        }
    }

    /// Every element at fault, in order, each an element of the operation's one input shape.
    /// A fillet or chamfer OCCT failed on several edges names none, unless OCCT said which
    /// (`EdgesFailed`).
    /// An edge the shape doesn't have, and a profile's merged corners, aren't the shape's
    /// elements: those refusals name their parameter (`edges`, `profile`) and the numbers.
    pub fn elements(&self) -> Vec<ElementRef> {
        match self {
            Refusal::Occt { edges, .. } | Refusal::ResultInvalid { edges, .. } => match edges[..] {
                [edge] => vec![ElementRef::edge(edge)],
                _ => Vec::new(),
            },
            Refusal::EdgeTwice { edge } => vec![ElementRef::edge(*edge)],
            Refusal::EdgesFailed { edges, .. } => {
                edges.iter().map(|&e| ElementRef::edge(e)).collect()
            }
            Refusal::EdgesRefused { troubles, .. } => {
                troubles.iter().map(|t| ElementRef::edge(t.edge)).collect()
            }
            Refusal::FacesUnmeshed { faces, .. } => faces
                .iter()
                .take(FACES_NAMED)
                .map(|&face| ElementRef::face(face))
                .collect(),
            Refusal::DescriptionImpossible { kind, number, .. } => vec![ElementRef {
                kind: *kind,
                index: *number,
            }],
            Refusal::OffsetsOff { offsets, .. } => offsets
                .iter()
                .map(|off| ElementRef::face(off.face))
                .collect(),
            Refusal::DraftAddRefused { face, problem, .. } => {
                let face = ElementRef::face(*face);
                std::iter::once(face)
                    .chain(problem.filter(|&p| p != face))
                    .collect()
            }
            Refusal::DraftBuildRefused { problem, .. } => problem.iter().copied().collect(),
            Refusal::DraftFaceComesToAPoint { face, tip } => {
                vec![ElementRef::face(*face), ElementRef::edge(*tip)]
            }
            Refusal::DraftNotOneToOne { fault } => fault.input_elements(),
            Refusal::EdgeSidesRefused {
                edge,
                trouble: SidesTrouble::NoNormal { face },
            } => vec![ElementRef::edge(*edge), ElementRef::face(*face)],
            Refusal::EdgeSidesRefused { edge, .. } => vec![ElementRef::edge(*edge)],
            _ => Vec::new(),
        }
    }

    /// How many elements are at fault: as many as [`Refusal::elements`] names, except for
    /// unmeshed faces, which it names only the first of.
    pub fn elements_total(&self) -> u64 {
        match self {
            Refusal::FacesUnmeshed { count, .. } => *count,
            _ => self.elements().len() as u64,
        }
    }

    /// The parameter at fault, as a dotted name (see `InvalidParameter::name`), if a value
    /// was refused.
    pub fn parameter(&self) -> Option<&str> {
        match self {
            Refusal::InvalidParameter { parameter, .. }
            | Refusal::SweepFlat { parameter, .. }
            | Refusal::ElementMissing { parameter, .. } => Some(parameter),
            Refusal::NoEdges { .. }
            | Refusal::EdgeMissing { .. }
            | Refusal::EdgeTwice { .. }
            | Refusal::EdgesRefused { .. } => Some("edges"),
            Refusal::DeflectionInvalid { .. } | Refusal::DeflectionTooFine { .. } => {
                Some("deflection")
            }
            Refusal::CornersMerged { .. } => Some("profile"),
            Refusal::RoundingPastTolerance { .. } | Refusal::TooManyTriangles { .. } => {
                Some("tolerance")
            }
            Refusal::BooleanInputEmpty { role, .. } => Some(role.name()),
            Refusal::NotOneSolid { .. } => Some("shape"),
            Refusal::EveryFaceRemoved { .. }
            | Refusal::DraftAddRefused { .. }
            | Refusal::DraftFaceComesToAPoint { .. } => Some("faces"),
            Refusal::DraftBuildRefused { .. } => Some("angle"),
            Refusal::NothingOffset
            | Refusal::OffsetsOff { .. }
            | Refusal::ReachesOutside { .. } => Some("thickness"),
            Refusal::LoopMisplaced { .. } => Some("path"),
            Refusal::EdgeSidesRefused { trouble, .. } => Some(match trouble {
                SidesTrouble::Degenerate | SidesTrouble::NotTwo { .. } => "edge",
                SidesTrouble::Off { .. }
                | SidesTrouble::NoDirection
                | SidesTrouble::NoNormal { .. } => "point",
            }),
            _ => None,
        }
    }

    /// The refusal in words, naming elements with `name`; `cause`, OCCT's words, if it
    /// gave any (some suggestions depend on them).
    pub fn describe(&self, cause: Option<&str>, name: &dyn Fn(ElementRef) -> String) -> Described {
        let edge = |n: u32| name(ElementRef::edge(n));
        let (message, suggestion): (String, Option<String>) = match self {
            Refusal::NoShape => ("shape is empty".to_owned(), None),
            Refusal::NothingReturned { what } => {
                let what = match what {
                    Returned::Shape => "shape",
                    Returned::Brep => "B-rep",
                    Returned::Face => "face",
                    Returned::Mesh => "mesh",
                };
                (format!("OCCT returned no {what}"), None)
            }
            Refusal::Occt { operation, edges } => (
                format!("OCCT couldn't {}", operation.verb()),
                occt_advice(operation, edges, cause, &edge),
            ),
            Refusal::EdgesFailed { dressing, edges } => {
                let named: Vec<String> = edges.iter().map(|&e| edge(e)).collect();
                (
                    format!("OCCT couldn't {} {}", dressing.name(), listed(&named)),
                    Some(failed_advice(*dressing, edges)),
                )
            }
            Refusal::ResultInvalid { operation, edges } => (
                match operation {
                    Operation::Primitive { name } => format!("the {name} isn't a valid solid"),
                    Operation::MakeFaces => "the profile's faces aren't valid".to_owned(),
                    other => format!("the {}'s result isn't a valid solid", other.noun()),
                },
                invalid_result_advice(operation, edges, &edge),
            ),
            Refusal::BrepTooShort => ("B-rep is too short to be one".to_owned(), None),
            Refusal::BrepCorrupted => (
                "B-rep is corrupted: its checksum doesn't match".to_owned(),
                None,
            ),
            Refusal::BrepDefect { defect } => {
                let (what, suggestion) = match defect {
                    BrepDefect::MirrorOrScale => (
                        "places a shape by a transformation that mirrors or scales, which OCCT can't model consistently",
                        REBUILD,
                    ),
                    BrepDefect::LocationNotFinite => (
                        "places a shape by a transformation whose values aren't finite",
                        REBUILD,
                    ),
                    BrepDefect::FaceWithoutSurface => (
                        "has a face with no surface, which OCCT can't operate on",
                        "rebuild the shape from its inputs; a mesh (a face of only triangles, as STEP or glTF import makes) can't be used as a solid yet",
                    ),
                    BrepDefect::PointNotFinite => {
                        ("has a vertex whose point or tolerance isn't finite", REBUILD)
                    }
                    BrepDefect::CurveNotFinite => (
                        "has an edge whose curve, parameter range, or tolerance isn't finite",
                        REBUILD,
                    ),
                    BrepDefect::SurfaceNotFinite => (
                        "has a face whose surface, mesh, or tolerance isn't finite",
                        REBUILD,
                    ),
                };
                (format!("B-rep {what}"), Some(suggestion.to_owned()))
            }
            Refusal::UnknownBrepDefect { code } => (
                format!("the bridge reported an unknown B-rep defect {code}"),
                None,
            ),
            Refusal::InvalidParameter { parameter, message } => (
                message.clone(),
                parameter
                    .strip_prefix(OFFSET_FIELD)
                    .is_some_and(|rest| rest.starts_with('.'))
                    .then(|| OFFSET.to_owned()),
            ),
            Refusal::CornersMerged {
                corners,
                sides,
                first,
                second,
            } => (
                format!(
                    "OCCT made the profile's {corners} corners into {sides} sides: corners {first} and {second} are within its tolerance ({} mm) of each other as it measures them",
                    format_number(LENGTH_TOLERANCE)
                ),
                Some("move those corners further apart, or make them one corner".to_owned()),
            ),
            Refusal::BooleanInputEmpty { op, role } => {
                let op = op.name().to_lowercase();
                let role = role.name();
                (
                    format!("the {op}'s {role} is empty"),
                    Some(format!(
                        "give the {op} a {role} with something in it: the operation that made it made nothing"
                    )),
                )
            }
            Refusal::BooleanResultEmpty { op } => (
                format!("the {}'s result is empty", op.name().to_lowercase()),
                // OCCT can find nothing for shapes that do overlap (where faces or edges
                // nearly meet, or across a torus's seam), so this doesn't claim more.
                Some(
                    match op {
                        BooleanOp::Fuse => "OCCT lost both shapes: rebuild them, or move one slightly",
                        BooleanOp::Cut => {
                            "OCCT found the tool removes all of the base: move or shrink the tool (if it doesn't, move it slightly); a boolean is built to a millionth of its size, so what the tool leaves of the base must be thicker than that"
                        }
                        BooleanOp::Common => {
                            "OCCT found no overlap: move the shapes so they overlap (if they already do, move one slightly); a boolean is built to a millionth of its size, so the overlap must be thicker than that"
                        }
                    }
                    .to_owned(),
                ),
            ),
            Refusal::NoEdges { dressing } => (
                format!("a {} needs at least one edge", dressing.name()),
                None,
            ),
            Refusal::EdgeMissing { edge: n, count } => {
                let has = match count {
                    0 => "the shape has no edges".to_owned(),
                    _ => format!("the shape has edges 1 to {count}"),
                };
                // Not one of the shape's elements, so a name from the shape (the namer's)
                // would be wrong: by its number, as the request gave it.
                (format!("edge {n} doesn't exist: {has}"), None)
            }
            Refusal::EdgeTwice { edge: n } => (format!("{} is listed twice", edge(*n)), None),
            Refusal::EdgesRefused { dressing, troubles } => {
                return refused_edges(*dressing, troubles, &edge);
            }
            Refusal::DeflectionInvalid { deflection } => (
                format!(
                    "mesh deflection must be a positive, finite length, got {}",
                    format_number(*deflection)
                ),
                None,
            ),
            Refusal::DeflectionTooFine { deflection, floor } => (
                format!(
                    "mesh deflection {} is too fine for this shape: use at least {}",
                    format_number(*deflection),
                    format_number(*floor)
                ),
                None,
            ),
            Refusal::ExtentNotFinite => (
                "the shape's extent is too large or not finite, so it can't be meshed".to_owned(),
                Some(UNUSABLE_GEOMETRY.to_owned()),
            ),
            Refusal::FacesUnmeshed { faces, count } => {
                // Named, a few; the rest counted, so the words stay short however many there
                // are (the error's elements name more).
                let mut named: Vec<String> = faces
                    .iter()
                    .take(FACES_IN_WORDS)
                    .map(|&f| name(ElementRef::face(f)))
                    .collect();
                let unnamed = count.saturating_sub(named.len() as u64);
                match unnamed {
                    0 => {}
                    1 => named.push("1 other face".to_owned()),
                    _ => named.push(format!("{unnamed} other faces")),
                }
                let these = match count {
                    1 => "this face",
                    _ => "these faces",
                };
                (
                    format!("{} couldn't be meshed", listed(&named)),
                    Some(format!(
                        "the shape isn't valid, and {these} of it can't be meshed: rebuild the shape from its inputs"
                    )),
                )
            }
            Refusal::NotFinite { quantity, value } => {
                (format!("the shape's {quantity} isn't finite ({value})"), None)
            }
            Refusal::DescriptionImpossible { problem, .. } => (
                format!("OCCT described an element as no element is: {problem}"),
                None,
            ),
            Refusal::ResultCheckMissing { inputs } => (
                format!("no result check for an operation on {inputs} shapes"),
                None,
            ),
            Refusal::MalformedHistory { defect } => (
                format!(
                    "the bridge reported a history {}",
                    match defect {
                        HistoryDefect::UnknownInput => "for an input the operation doesn't have",
                        HistoryDefect::WrongKind => "for an element of the wrong kind",
                        HistoryDefect::UnknownElement => "for an element the input doesn't have",
                        HistoryDefect::UnknownRelation => "with an unknown relation",
                        HistoryDefect::BadTopology => "whose topology doesn't fit the result",
                    }
                ),
                Some("this is a bug in Silico's kernel bridge: report it".to_owned()),
            ),
            Refusal::NoEdgeToRefuse { dressing } => (
                format!("no edge to refuse the {} for", dressing.name()),
                None,
            ),
            Refusal::TestOperation { op } => (
                format!("{op} is a test operation, not answered by this worker"),
                None,
            ),
            Refusal::OtherWorkersOp { op } => (
                format!("{op} is answered by another kind of worker, not this one"),
                Some("this is a bug in Silico: report it".to_owned()),
            ),
            Refusal::SolverThrew => (
                "the sketch worker's bridge to its solver failed".to_owned(),
                Some("this is a bug in Silico's sketch worker: report it".to_owned()),
            ),
            Refusal::SolutionOutOfReach { value } => (
                format!(
                    "the sketch solver's solution has a value that isn't finite or is more than {} from 0 (value {value})",
                    format_number(crate::MAX_LENGTH)
                ),
                Some(
                    "check the sketch's dimensions: they place geometry past a kilometre, or give it no size"
                        .to_owned(),
                ),
            ),
            Refusal::FpTrapsOn { mask, op } => (
                format!("floating-point traps are on (trap-enable bits {mask:#x}) after {op}"),
                None,
            ),
            Refusal::Internal { what } => (what.clone(), None),
            Refusal::OutOfMemory => (
                "the worker ran out of memory".to_owned(),
                Some(OUT_OF_MEMORY.to_owned()),
            ),
            Refusal::NoDragSession { op } => (
                format!("{op} needs a drag under way, and there's none"),
                Some(
                    "begin the drag again: a drag ends at its end, at a solve, or when the sketch worker restarts"
                        .to_owned(),
                ),
            ),
            Refusal::RoundingPastTolerance {
                tolerance,
                rounding,
                reach,
            } => (
                format!(
                    "an export's tolerance of {} mm is less than twice what rounding to the 32 \
                     bits a 3MF reader takes moves the part's coordinates, by up to {} mm as far \
                     as {} mm from the origin",
                    format_number(*tolerance),
                    format_number(*rounding),
                    format_number(*reach)
                ),
                Some(format!(
                    "export with a tolerance of at least {} mm, or move the part nearer the \
                     origin",
                    format_number(2.0 * rounding)
                )),
            ),
            Refusal::ElementMissing {
                parameter,
                element,
                count,
            } => (
                format!(
                    "{parameter}, {} {}, doesn't exist: its shape has {}",
                    one_of(element.kind),
                    element.index,
                    match count {
                        0 => format!("no {}", element.kind.plural()),
                        n => format!("{} 1 to {n}", element.kind.plural()),
                    }
                ),
                None,
            ),
            Refusal::NoAdapter { cause } => (
                format!("the render worker found nothing it may draw on: {cause}"),
                Some(
                    "build Silico in its pixi environment, which brings Mesa's lavapipe".to_owned(),
                ),
            ),
            Refusal::SolverNotStarted { program, errno } => (
                format!(
                    "the solver {program} couldn't be started: {}",
                    std::io::Error::from_raw_os_error(*errno)
                ),
                Some(
                    "check Silico's install: ccx, CalculiX's solver, goes beside Silico's workers"
                        .to_owned(),
                ),
            ),
            Refusal::SystemFailed { what, errno } => (
                format!("{what}: {}", std::io::Error::from_raw_os_error(*errno)),
                None,
            ),
            Refusal::DistanceNotDone => (
                "the kernel couldn't find the least distance between these elements".to_owned(),
                Some(
                    "report it with the document: the kernel couldn't measure this pair"
                        .to_owned(),
                ),
            ),
            Refusal::TooManyTriangles {
                triangles,
                limit,
                unraised: false,
            } => (
                format!(
                    "an export's mesh has {triangles} triangles, more than the {limit} an export \
                     may have"
                ),
                Some(
                    "export with a coarser tolerance, which makes fewer, or fewer parts at once"
                        .to_owned(),
                ),
            ),
            // Not the export's mesh, but one part's made only to be compared with: fewer parts
            // at once wouldn't make it smaller.
            Refusal::TooManyTriangles {
                triangles,
                limit,
                unraised: true,
            } => (
                format!(
                    "an export's unraised mesh, which the faces OCCT meshed more coarsely for \
                     their own tolerance are compared with, has {triangles} triangles, more \
                     than the {limit} an export's mesh may have"
                ),
                Some("export with a coarser tolerance, which makes fewer".to_owned()),
            ),
            Refusal::NotOneSolid {
                operation,
                solids,
                loose,
            } => {
                let counted = |n: u32, one: &str, many: &str| match n {
                    0 => None,
                    1 => Some(format!("1 {one}")),
                    n => Some(format!("{n} {many}")),
                };
                let outside: Vec<String> = [
                    counted(loose.faces, "face", "faces"),
                    counted(loose.edges, "edge", "edges"),
                    counted(loose.vertices, "vertex", "vertices"),
                ]
                .into_iter()
                .flatten()
                .collect();
                let noun = operation.noun();
                let each = match operation {
                    Operation::ThickSolid => "hollow",
                    Operation::Draft => "draft",
                    _ => "work on",
                };
                (
                    match outside.is_empty() {
                        true => format!(
                            "a {noun} is made of one solid, and the shape has {solids}"
                        ),
                        false => format!(
                            "a {noun} is made of one solid and nothing else, and the shape has {solids} and {} in no solid",
                            listed(&outside)
                        ),
                    },
                    Some(format!("{each} each solid on its own, with nothing loose beside it")),
                )
            }
            Refusal::EveryFaceRemoved { faces } => (
                format!(
                    "the thick solid removes every face of the solid ({faces}), leaving none to make a wall of"
                ),
                Some("keep at least one face".to_owned()),
            ),
            Refusal::OffsetNotDone { status } => (
                format!(
                    "OCCT couldn't build the thick solid: its offset stopped ({})",
                    status.name()
                ),
                Some(offset_advice(*status).to_owned()),
            ),
            Refusal::NothingOffset => (
                "the thick solid offset no face: OCCT gave the solid back unchanged".to_owned(),
                Some("make the wall thinner than half the solid's least width".to_owned()),
            ),
            Refusal::LoftNotDone { chain, status } => (
                format!(
                    "OCCT couldn't loft the sections' {}: {}",
                    loft_chain(*chain),
                    status.words()
                ),
                Some(LOFT_ADVICE.to_owned()),
            ),
            Refusal::LoftNoEndFace { chain } => (
                format!(
                    "OCCT lofted the sections' {} but couldn't close an end: it found no plane for that end's loop",
                    loft_chain(*chain)
                ),
                Some("make each end section flat, on its sketch's plane".to_owned()),
            ),
            Refusal::OffsetsOff { offsets, thickness } => {
                let off: Vec<String> = offsets
                    .iter()
                    .map(|o| {
                        let face = name(ElementRef::face(o.face));
                        match o.distance.is_finite() {
                            // To the nanometre, Silico's resolution: OCCT's round-off isn't
                            // worth saying.
                            true => format!(
                                "{face}'s lies {} mm from it",
                                format_number((o.distance * 1e6).round() / 1e6)
                            ),
                            false => format!("{face}'s couldn't be measured against it"),
                        }
                    })
                    .collect();
                (
                    format!(
                        "the thick solid's wall isn't {} mm from every face it offsets: {}, so the thickness passes the face's curvature",
                        format_number(*thickness),
                        listed(&off)
                    ),
                    Some("make the wall thinner than the face's least radius of curvature on the side it's thickened to, or thicken it the other way".to_owned()),
                )
            }
            Refusal::ReachesOutside { distance } => (
                format!(
                    "the thick solid reaches {} mm outside its input: the wall is thicker than a floor or flange on a removed face",
                    format_significant(*distance)
                ),
                Some(REACHES_OUTSIDE.to_owned()),
            ),
            Refusal::DraftAddRefused {
                face,
                status,
                problem,
            } => {
                let listed = name(ElementRef::face(*face));
                let status = status.name();
                match problem {
                    Some(p) if *p != ElementRef::face(*face) && p.kind == ElementKind::Face => (
                        format!(
                            "OCCT can't draft {listed}: {}, a face tangent to it, which a draft drafts with it, can't be drafted ({status})",
                            name(*p)
                        ),
                        Some(format!(
                            "draft the faces before what joins {listed} smoothly to {}, or leave {listed} out",
                            name(*p)
                        )),
                    ),
                    Some(p) if *p != ElementRef::face(*face) => (
                        format!(
                            "OCCT can't draft {listed}: it couldn't recompute {} ({status})",
                            name(*p)
                        ),
                        Some(format!("leave {listed} out, or make the angle smaller")),
                    ),
                    _ => (
                        format!("OCCT can't draft {listed} ({status})"),
                        Some(format!(
                            "leave {listed} out, or change the neutral plane: OCCT drafts only planes not parallel to the neutral plane, and cylinders and cones whose axis is the pull"
                        )),
                    ),
                }
            }
            Refusal::DraftBuildRefused { status, problem } => (
                match problem {
                    Some(p) => format!(
                        "OCCT couldn't build the draft: it couldn't recompute {} ({}), where drafted faces meet before their ends",
                        name(*p),
                        status.name()
                    ),
                    None => format!("OCCT couldn't build the draft ({})", status.name()),
                },
                Some(DRAFT.to_owned()),
            ),
            Refusal::DraftFaceComesToAPoint { face, tip } => {
                let face = name(ElementRef::face(*face));
                (
                    format!(
                        "OCCT can't draft {face}: it comes to a point at {}, as a cone's tip does, where OCCT's draft fails",
                        name(ElementRef::edge(*tip))
                    ),
                    Some(format!(
                        "leave {face} out, and any face that joins it smoothly, or end it short of its point with a face across it"
                    )),
                )
            }
            Refusal::DraftNotOneToOne { fault } => (
                format!(
                    "the draft's result doesn't map the solid's elements one for one: {}",
                    fault.words(name)
                ),
                Some(REPORT_DRAFT.to_owned()),
            ),
            Refusal::ResultNotOneSolid { operation, solids } => (
                format!("the {} made {solids} solids, not one", operation.noun()),
                Some(format!(
                    "report it with the document: a {} of one solid is one solid",
                    operation.noun()
                )),
            ),
            Refusal::EdgeSidesRefused { edge: n, trouble } => sides_refused(*n, trouble, name),
            Refusal::ReplyTooLarge { bytes, limit } => (
                format!(
                    "the worker's reply would be {bytes} bytes, more than the {limit} a reply may \
                     carry"
                ),
                Some(
                    "ask for less at once: a coarser tolerance, fewer elements or features, or a \
                     smaller part"
                        .to_owned(),
                ),
            ),
            Refusal::SweepNotDone {
                profile_loop,
                status,
            } => (
                format!(
                    "OCCT couldn't sweep {} along the path ({})",
                    loop_name(*profile_loop),
                    status.name()
                ),
                Some(SWEEP.to_owned()),
            ),
            Refusal::LoopMisplaced {
                profile_loop,
                abscissa,
                expected,
            } => (
                format!(
                    "OCCT would place {} {} mm along the path, not {} mm, where the path crosses the profile's plane inside it: OCCT takes the crossing nearest the loop's centre",
                    loop_name(*profile_loop),
                    // Exactly: the check refuses a tenth of a nanometre apart, so rounding
                    // could print one place twice.
                    format_number(*abscissa),
                    format_number(*expected)
                ),
                Some(LOOP_MISPLACED.to_owned()),
            ),
            Refusal::SweepFlat { parameter, message } => (
                message.clone(),
                Some(
                    if parameter == "axis" {
                        "turn the faces about a line in their plane"
                    } else {
                        "sweep the faces along a vector out of their plane"
                    }
                    .to_owned(),
                ),
            ),
        };
        Described {
            message,
            suggestion,
        }
    }
}

impl Operation {
    /// What OCCT couldn't do: `build the fillet`, `extrude the profile`, ...
    fn verb(&self) -> String {
        match self {
            Operation::Primitive { name } => format!("make the {name}"),
            Operation::Translate => "move the shape".to_owned(),
            Operation::Extrusion => "extrude the profile".to_owned(),
            Operation::Revolve => "revolve the profile".to_owned(),
            Operation::Boolean { op } => format!("build the {}", op.name().to_lowercase()),
            Operation::Dressing { dressing } => format!("build the {}", dressing.name()),
            Operation::Tessellate => "mesh the shape".to_owned(),
            Operation::Other => "do it".to_owned(),
            Operation::MakeFaces => "make the profile's faces".to_owned(),
            Operation::ThickSolid => "build the thick solid".to_owned(),
            Operation::Sweep => "sweep the profile along its path".to_owned(),
            Operation::Loft => "loft the sections".to_owned(),
            Operation::Draft => "build the draft".to_owned(),
            Operation::Helix => "sweep the helix".to_owned(),
        }
    }

    /// The operation as a noun: `extrusion`, `fillet`, `cut`, ...
    fn noun(&self) -> String {
        match self {
            Operation::Primitive { name } => name.clone(),
            Operation::Translate => "translation".to_owned(),
            Operation::Extrusion => "extrusion".to_owned(),
            Operation::Revolve => "revolve".to_owned(),
            Operation::Boolean { op } => op.name().to_lowercase(),
            Operation::Dressing { dressing } => dressing.name().to_owned(),
            Operation::Tessellate => "mesh".to_owned(),
            Operation::Other => "operation".to_owned(),
            Operation::MakeFaces => "profile's faces".to_owned(),
            Operation::ThickSolid => "thick solid".to_owned(),
            Operation::Sweep => "sweep".to_owned(),
            Operation::Loft => "loft".to_owned(),
            Operation::Draft => "draft".to_owned(),
            Operation::Helix => "helix".to_owned(),
        }
    }
}

impl Role {
    /// `base` or `tool`, as the boolean's fields are named.
    pub fn name(self) -> &'static str {
        match self {
            Role::Base => "base",
            Role::Tool => "tool",
        }
    }
}

impl DressingKind {
    /// `fillet` or `chamfer`.
    pub fn name(self) -> &'static str {
        match self {
            DressingKind::Fillet => "fillet",
            DressingKind::Chamfer { .. } => "chamfer",
        }
    }

    /// What to suggest trying: a smaller size, or another.
    fn sizes(self) -> (&'static str, &'static str) {
        match self {
            DressingKind::Fillet => ("a smaller radius", "another radius"),
            DressingKind::Chamfer {
                kind: ChamferKind::Equal,
            } => ("a smaller size", "another size"),
            DressingKind::Chamfer {
                kind: ChamferKind::TwoDistances,
            } => ("smaller distances", "other distances"),
            DressingKind::Chamfer {
                kind: ChamferKind::DistanceAngle,
            } => ("a smaller distance or angle", "another distance or angle"),
        }
    }
}

/// What to try when OCCT couldn't build a boolean.
const BOOLEAN_ADVICE: &str = "check that the shapes are solids that overlap: a boolean is built to a millionth of its size, so a part thinner than that can't be";

/// What to try when OCCT threw doing `operation`.
fn occt_advice(
    operation: &Operation,
    edges: &[u32],
    cause: Option<&str>,
    edge: &dyn Fn(u32) -> String,
) -> Option<String> {
    match operation {
        Operation::Extrusion | Operation::Revolve => sweep_advice(operation),
        // The fuzzy value every boolean runs with (docs/ports/booleans.md).
        Operation::Boolean { .. } => Some(BOOLEAN_ADVICE.to_owned()),
        Operation::Dressing { dressing } => {
            // OCCT's "ChFi3d_Builder:only 2 faces", thrown only while taking an edge that
            // ends, or whose chain ends, on one joining more than two faces (where solids
            // touch along an edge): it fails whatever the size.
            let touching = cause.is_some_and(|c| c.contains("only 2 faces"));
            Some(blame(*dressing, edges, touching, edge))
        }
        Operation::Tessellate => Some(UNUSABLE_GEOMETRY.to_owned()),
        Operation::MakeFaces => Some(FACES_FAILED.to_owned()),
        Operation::ThickSolid => Some(THICK_SOLID.to_owned()),
        Operation::Sweep => Some(SWEEP.to_owned()),
        Operation::Loft => Some(LOFT_ADVICE.to_owned()),
        Operation::Draft => Some(DRAFT.to_owned()),
        Operation::Helix => Some(HELIX.to_owned()),
        Operation::Primitive { .. } | Operation::Translate | Operation::Other => None,
    }
}

/// What to try when OCCT's result of `operation` was refused as invalid.
fn invalid_result_advice(
    operation: &Operation,
    edges: &[u32],
    edge: &dyn Fn(u32) -> String,
) -> Option<String> {
    match operation {
        Operation::Primitive { name } => {
            Some(format!("give the {name} sizes nearer the model's scale"))
        }
        Operation::Extrusion | Operation::Revolve => sweep_advice(operation),
        Operation::Boolean { .. } => Some(NEARLY_MEET.to_owned()),
        Operation::Dressing { dressing } => Some(blame(*dressing, edges, false, edge)),
        Operation::MakeFaces => Some(FACES_INVALID.to_owned()),
        Operation::ThickSolid => Some(THICK_SOLID_INVALID.to_owned()),
        Operation::Sweep => Some(SWEEP_INVALID.to_owned()),
        Operation::Loft => Some(LOFT_INVALID.to_owned()),
        Operation::Draft => Some(DRAFT_INVALID.to_owned()),
        Operation::Helix => Some(HELIX_INVALID.to_owned()),
        Operation::Translate | Operation::Tessellate | Operation::Other => None,
    }
}

/// What to try when OCCT couldn't sweep a profile, or its sweep was refused.
fn sweep_advice(operation: &Operation) -> Option<String> {
    match operation {
        Operation::Extrusion => Some(
            "OCCT couldn't extrude this profile: change its length or direction slightly".to_owned(),
        ),
        Operation::Revolve => Some(
            "OCCT couldn't revolve this profile: move it slightly further from the axis, or onto it"
                .to_owned(),
        ),
        _ => None,
    }
}

/// What to try when OCCT can't loft the sections.
const LOFT_ADVICE: &str = "check that no section sits on a corner or another section, and that each section's loops are as the others'";

/// What to try when a loft's result is refused as invalid or empty.
const LOFT_INVALID: &str = "move or turn the sections so the loft doesn't pass through itself: a hole that leaves its outer loop, or sections that fold back, make no solid";

/// The loops a loft's chain lofts, in words: 0 the outer loops, 1 the holes.
fn loft_chain(chain: u32) -> String {
    match chain {
        0 => "outer loops".to_owned(),
        1 => "holes".to_owned(),
        chain => format!("loops {chain}"),
    }
}

/// What to try when OCCT's offset for a thick solid stopped with `status`.
fn offset_advice(status: OffsetStatus) -> &'static str {
    match status {
        OffsetStatus::NotConnectedShell => {
            "the faces left aren't connected to each other: remove fewer faces"
        }
        OffsetStatus::C0Geometry => {
            "a face to offset isn't smooth (its surface has a crease): remove that face, or rebuild it smooth"
        }
        OffsetStatus::BadNormalsOnGeometry => {
            "a face to offset has no normal somewhere (a point, or a seam it folds at): remove that face"
        }
        OffsetStatus::MixedConnectivity => {
            "two faces meet partly smoothly and partly at an angle along one edge: remove one of them, or rebuild them"
        }
        _ => THICK_SOLID,
    }
}

/// What a failed fillet or chamfer suggests about its edges: when there's one, it's the
/// one at fault; OCCT doesn't say which of several it was, or why. A size too large for the
/// faces beside the edge fails, but so do some small ones (on a cone's side) and some edges
/// at every size, so the suggestion offers a smaller size, another, and leaving the edge
/// out; or, for an edge `touching` where more than two faces meet, leaving it out.
fn blame(
    dressing: DressingKind,
    edges: &[u32],
    touching: bool,
    edge: &dyn Fn(u32) -> String,
) -> String {
    let operation = dressing.name();
    let (smaller, instead) = dressing.sizes();
    match edges {
        [one] if touching => format!(
            "{}, or an edge it continues smoothly into, ends where more than two faces meet (where solids touch along an edge), and OCCT can't {operation} it there: leave it out",
            edge(*one)
        ),
        [_] => failed_advice(dressing, edges),
        _ => format!(
            "{operation} the edges one at a time to find the one that fails; then, if its {operation} runs past a face beside it, try {smaller}, and if not, {instead}, or leave it out"
        ),
    }
}

/// What to try when OCCT named the edges it couldn't fillet or chamfer.
fn failed_advice(dressing: DressingKind, edges: &[u32]) -> String {
    let operation = dressing.name();
    let (smaller, instead) = dressing.sizes();
    let (beside, out) = match edges {
        [_] => ("the edge", "the edge"),
        _ => ("these edges", "them"),
    };
    format!(
        "if the {operation} runs past a face beside {beside}, try {smaller}; if not, try {instead}, or leave {out} out: OCCT can't {operation} some edges at any size"
    )
}

/// The refusal of edges OCCT can't fillet or chamfer: why for the first, and every one
/// named, in the message and in the suggestion, so one refusal says everything to leave out.
fn refused_edges(
    dressing: DressingKind,
    troubles: &[EdgeTrouble],
    edge: &dyn Fn(u32) -> String,
) -> Described {
    let operation = dressing.name();
    let Some(&EdgeTrouble {
        edge: first,
        trouble,
    }) = troubles.first()
    else {
        return Refusal::NoEdgeToRefuse { dressing }.describe(None, &|e| e.to_string());
    };
    let named: Vec<String> = troubles.iter().map(|t| edge(t.edge)).collect();
    let first = edge(first);
    let at_a_point = "where the shape touches itself or another solid at a point";
    let mut message = match trouble {
        Trouble::Degenerate => format!(
            "{first} is degenerate (a point where a surface closes, such as a sphere's pole or a cone's tip), so there's no corner to {operation}"
        ),
        Trouble::NoFace => format!("{first} is on no face, so there's no corner to {operation}"),
        Trouble::OneFace => format!(
            "{first} is on only one face (the shape is open there), so there's no corner to {operation}"
        ),
        Trouble::ManyFaces => format!(
            "{first} joins more than two faces (where solids touch along an edge), and OCCT can't {operation} it"
        ),
        Trouble::SharedCorner => {
            format!("{first} ends at a corner {at_a_point}, and OCCT can't {operation} it there")
        }
        Trouble::ChainToSharedCorner { far } => format!(
            "{first} continues smoothly into {}, which ends at a corner {at_a_point}, and OCCT can't {operation} there",
            edge(far)
        ),
        Trouble::Smooth => format!(
            "{first} joins faces OCCT treats as tangent there (recorded as tangent, or turning by less than 0.1 radian, 5.7°), or a face to itself at a seam: too shallow a corner for OCCT to {operation}"
        ),
    };
    if let Some(others) = named.get(1..)
        && !others.is_empty()
    {
        message.push_str(&format!(
            "; OCCT won't {operation} {} either",
            others.join(", ")
        ));
    }
    Described {
        message,
        suggestion: Some(format!("leave {} out of the {operation}", listed(&named))),
    }
}

/// Why an edge's sides can't be given, in words, and what to ask instead.
fn sides_refused(
    edge: u32,
    trouble: &SidesTrouble,
    name: &dyn Fn(ElementRef) -> String,
) -> (String, Option<String>) {
    let edge = name(ElementRef::edge(edge));
    let another_edge = "ask about an edge where two faces of a solid meet";
    let (message, suggestion) = match trouble {
        SidesTrouble::Degenerate => (
            format!(
                "{edge} is degenerate (a point where a surface closes, such as a sphere's pole or a cone's tip), so it has no sides"
            ),
            another_edge,
        ),
        SidesTrouble::NotTwo { sides: 0 } => (
            format!("{edge} is on no face, so it has no sides"),
            another_edge,
        ),
        SidesTrouble::NotTwo { sides: 1 } => (
            format!("{edge} has a face on one side only (the shape is open there)"),
            another_edge,
        ),
        SidesTrouble::NotTwo { sides } => (
            format!("faces lie on {sides} sides of {edge}, not 2 (solids touch along it)"),
            another_edge,
        ),
        SidesTrouble::Off {
            distance,
            tolerance,
            vertex_tolerance,
        } => (
            // Exactly: a point just past the tolerance would read as at it, rounded.
            format!(
                "the point is {} mm from {edge}, and a point is on it within {} mm{}",
                format_number(*distance),
                format_number(*tolerance),
                if vertex_tolerance > tolerance {
                    format!(
                        ", or within {} mm of its nearest vertex",
                        format_number(*vertex_tolerance)
                    )
                } else {
                    String::new()
                }
            ),
            "ask at a point on the edge",
        ),
        SidesTrouble::NoDirection => (
            format!("{edge} has no direction at the point that can be told"),
            "ask at another point of the edge",
        ),
        SidesTrouble::NoNormal { face } => (
            format!(
                "{} has no normal at the point that can be told, nor one it tends to along {edge}",
                name(ElementRef::face(*face))
            ),
            "ask at another point of the edge",
        ),
    };
    (message, Some(suggestion.to_owned()))
}

/// `a`, `a and b`, or `a, b, and c`.
fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// The word for one element of `kind`, as a refusal names one by its number (`edge 13`).
fn one_of(kind: ElementKind) -> &'static str {
    match kind {
        ElementKind::Face => "face",
        ElementKind::Edge => "edge",
        ElementKind::Vertex => "vertex",
        ElementKind::Solid => "solid",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One of every refusal, with elements where it has them.
    fn every_refusal() -> Vec<Refusal> {
        let fillet = DressingKind::Fillet;
        let chamfer = DressingKind::Chamfer {
            kind: ChamferKind::DistanceAngle,
        };
        vec![
            Refusal::NoShape,
            Refusal::NothingReturned {
                what: Returned::Mesh,
            },
            Refusal::Occt {
                operation: Operation::Dressing { dressing: fillet },
                edges: vec![4],
            },
            Refusal::ResultInvalid {
                operation: Operation::Dressing { dressing: chamfer },
                edges: vec![4],
            },
            Refusal::EdgesFailed {
                dressing: fillet,
                edges: vec![2, 10],
            },
            Refusal::BrepTooShort,
            Refusal::BrepCorrupted,
            Refusal::BrepDefect {
                defect: BrepDefect::FaceWithoutSurface,
            },
            Refusal::UnknownBrepDefect { code: 9 },
            Refusal::InvalidParameter {
                parameter: "radius".to_owned(),
                message: "the fillet's radius must be a length above 1e-7 mm".to_owned(),
            },
            Refusal::CornersMerged {
                corners: 5,
                sides: 4,
                first: 2,
                second: 3,
            },
            Refusal::BooleanInputEmpty {
                op: BooleanOp::Cut,
                role: Role::Tool,
            },
            Refusal::BooleanResultEmpty {
                op: BooleanOp::Common,
            },
            Refusal::NoEdges { dressing: chamfer },
            Refusal::EdgeMissing {
                edge: 13,
                count: 12,
            },
            Refusal::EdgeTwice { edge: 2 },
            Refusal::EdgesRefused {
                dressing: fillet,
                troubles: vec![
                    EdgeTrouble {
                        edge: 3,
                        trouble: Trouble::ChainToSharedCorner { far: 9 },
                    },
                    EdgeTrouble {
                        edge: 5,
                        trouble: Trouble::Smooth,
                    },
                ],
            },
            Refusal::DeflectionInvalid { deflection: 0.0 },
            Refusal::DeflectionTooFine {
                deflection: 1e-9,
                floor: 1e-3,
            },
            Refusal::ExtentNotFinite,
            Refusal::FacesUnmeshed {
                faces: vec![7, 9],
                count: 2,
            },
            Refusal::NotFinite {
                quantity: "volume".to_owned(),
                value: f64::INFINITY,
            },
            Refusal::DescriptionImpossible {
                kind: ElementKind::Face,
                number: 1,
                problem: "the kernel's Face1's area is -1".to_owned(),
            },
            Refusal::ResultCheckMissing { inputs: 3 },
            Refusal::MalformedHistory {
                defect: HistoryDefect::WrongKind,
            },
            Refusal::NoEdgeToRefuse { dressing: fillet },
            Refusal::TestOperation {
                op: "DebugSleep".to_owned(),
            },
            Refusal::OtherWorkersOp {
                op: "Solve".to_owned(),
            },
            Refusal::SolverThrew,
            Refusal::SolutionOutOfReach { value: 7 },
            Refusal::FpTrapsOn {
                mask: 0x200,
                op: "Fillet".to_owned(),
            },
            Refusal::Internal {
                what: "socket closed".to_owned(),
            },
            Refusal::OutOfMemory,
            Refusal::NoDragSession {
                op: "DragMove".to_owned(),
            },
            Refusal::SweepFlat {
                parameter: "axis".to_owned(),
                message: "the revolution's axis leans out of the faces' plane".to_owned(),
            },
            Refusal::RoundingPastTolerance {
                tolerance: 1e-3,
                rounding: 5.16e-3,
                reach: 5e4,
            },
            Refusal::TooManyTriangles {
                triangles: 10_000_001,
                limit: 10_000_000,
                unraised: false,
            },
            Refusal::TooManyTriangles {
                triangles: 10_000_001,
                limit: 10_000_000,
                unraised: true,
            },
            Refusal::DistanceNotDone,
            Refusal::ElementMissing {
                parameter: "second".to_owned(),
                element: ElementRef::face(7),
                count: 6,
            },
            Refusal::NoAdapter {
                cause: "no CPU adapter; found [\"Apple M4 Pro\"]".to_owned(),
            },
            Refusal::SolverNotStarted {
                program: "/opt/silico/ccx".to_owned(),
                errno: 2,
            },
            Refusal::SystemFailed {
                what: "writing job.inp".to_owned(),
                errno: 28,
            },
            Refusal::ReplyTooLarge {
                bytes: 536_870_913,
                limit: 536_870_912,
            },
            Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 2,
                loose: LooseElements::default(),
            },
            Refusal::EveryFaceRemoved { faces: 6 },
            Refusal::OffsetNotDone {
                status: OffsetStatus::NotConnectedShell,
            },
            Refusal::NothingOffset,
            Refusal::OffsetsOff {
                offsets: vec![FaceOffset {
                    face: 1,
                    distance: 4.0,
                }],
                thickness: 6.0,
            },
            Refusal::ReachesOutside { distance: 3.0 },
            Refusal::SweepNotDone {
                profile_loop: 1,
                status: PipeStatus::NotDone,
            },
            Refusal::LoopMisplaced {
                profile_loop: 0,
                abscissa: 65.707963,
                expected: 45.707963,
            },
            Refusal::LoftNotDone {
                chain: 0,
                status: LoftStatus::Done,
            },
            Refusal::LoftNoEndFace { chain: 1 },
            Refusal::DraftAddRefused {
                face: 1,
                status: DraftStatus::FaceRecomputation,
                problem: Some(ElementRef::face(3)),
            },
            Refusal::DraftBuildRefused {
                status: DraftStatus::EdgeRecomputation,
                problem: Some(ElementRef::edge(2)),
            },
            Refusal::DraftFaceComesToAPoint { face: 1, tip: 3 },
            Refusal::DraftNotOneToOne {
                fault: ImageFault::NotOneImage {
                    element: ElementRef::edge(4),
                    images: 2,
                },
            },
            Refusal::ResultNotOneSolid {
                operation: Operation::Draft,
                solids: 2,
            },
            Refusal::EdgeSidesRefused {
                edge: 3,
                trouble: SidesTrouble::NoNormal { face: 2 },
            },
        ]
    }

    #[test]
    fn an_edges_sides_refused_say_why_and_what_to_ask_instead() {
        let edge = ElementRef::edge(7);
        let cases = [
            (
                SidesTrouble::Degenerate,
                "Edge7 is degenerate (a point where a surface closes, such as a sphere's pole or a cone's tip), so it has no sides",
                "ask about an edge where two faces of a solid meet",
                "edge",
                vec![edge],
            ),
            (
                SidesTrouble::NotTwo { sides: 0 },
                "Edge7 is on no face, so it has no sides",
                "ask about an edge where two faces of a solid meet",
                "edge",
                vec![edge],
            ),
            (
                SidesTrouble::NotTwo { sides: 1 },
                "Edge7 has a face on one side only (the shape is open there)",
                "ask about an edge where two faces of a solid meet",
                "edge",
                vec![edge],
            ),
            (
                SidesTrouble::NotTwo { sides: 4 },
                "faces lie on 4 sides of Edge7, not 2 (solids touch along it)",
                "ask about an edge where two faces of a solid meet",
                "edge",
                vec![edge],
            ),
            (
                SidesTrouble::Off {
                    distance: 1.000_000_1e-7,
                    tolerance: 1e-7,
                    vertex_tolerance: 1e-7,
                },
                "the point is 1.0000001e-7 mm from Edge7, and a point is on it within 1e-7 mm",
                "ask at a point on the edge",
                "point",
                vec![edge],
            ),
            // The vertex's tolerance is said only where it lets a point be farther.
            (
                SidesTrouble::Off {
                    distance: 0.011,
                    tolerance: 1e-7,
                    vertex_tolerance: 0.01,
                },
                "the point is 0.011 mm from Edge7, and a point is on it within 1e-7 mm, or within 0.01 mm of its nearest vertex",
                "ask at a point on the edge",
                "point",
                vec![edge],
            ),
            (
                SidesTrouble::NoDirection,
                "Edge7 has no direction at the point that can be told",
                "ask at another point of the edge",
                "point",
                vec![edge],
            ),
            (
                SidesTrouble::NoNormal { face: 2 },
                "Face2 has no normal at the point that can be told, nor one it tends to along Edge7",
                "ask at another point of the edge",
                "point",
                vec![edge, ElementRef::face(2)],
            ),
        ];
        for (trouble, message, suggestion, parameter, elements) in cases {
            let refused = Refusal::EdgeSidesRefused { edge: 7, trouble };
            let said = refused.describe(None, &|e| e.to_string());
            assert_eq!(said.message, message);
            assert_eq!(said.suggestion.as_deref(), Some(suggestion));
            assert_eq!(refused.parameter(), Some(parameter), "{trouble:?}");
            assert_eq!(refused.elements(), elements, "{trouble:?}");
            assert_eq!(refused.kind(), FailureKind::InvalidInput, "{trouble:?}");
        }
    }

    #[test]
    fn a_lofts_refusals_name_its_chain_and_say_what_to_do() {
        let said = |refusal: Refusal| {
            let d = refusal.describe(None, &|e| e.to_string());
            (d.message, d.suggestion)
        };
        assert_eq!(
            said(Refusal::LoftNotDone {
                chain: 0,
                status: LoftStatus::Done
            }),
            (
                "OCCT couldn't loft the sections' outer loops: OCCT failed inside the loft and caught its own error".to_owned(),
                Some(LOFT_ADVICE.to_owned())
            )
        );
        assert_eq!(
            said(Refusal::LoftNotDone {
                chain: 1,
                status: LoftStatus::WrongUsage
            })
            .0,
            "OCCT couldn't loft the sections' holes: OCCT's WrongUsage"
        );
        assert_eq!(
            said(Refusal::LoftNoEndFace { chain: 1 }),
            (
                "OCCT lofted the sections' holes but couldn't close an end: it found no plane for that end's loop".to_owned(),
                Some("make each end section flat, on its sketch's plane".to_owned())
            )
        );
        assert_eq!(loft_chain(0), "outer loops");
        assert_eq!(loft_chain(1), "holes");
        assert_eq!(loft_chain(2), "loops 2");
    }

    #[test]
    fn every_refusal_crosses_the_wire_and_says_something() {
        for refusal in every_refusal() {
            let bytes = postcard::to_allocvec(&refusal).unwrap();
            let back: Refusal = postcard::from_bytes(&bytes).unwrap();
            assert_eq!(back, refusal);
            let said = refusal.describe(None, &|e| e.to_string());
            assert!(!said.message.is_empty(), "{refusal:?}");
        }
    }

    #[test]
    fn a_thick_solids_refusals_say_what_was_wrong_and_what_to_try() {
        let said = |refusal: Refusal| {
            let d = refusal.describe(None, &|e| e.to_string());
            (d.message, d.suggestion.unwrap_or_default())
        };
        let alone = "hollow each solid on its own, with nothing loose beside it";
        assert_eq!(
            said(Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 2,
                loose: LooseElements::default()
            }),
            (
                "a thick solid is made of one solid, and the shape has 2".to_owned(),
                alone.to_owned()
            )
        );
        assert_eq!(
            said(Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 1,
                loose: LooseElements {
                    faces: 1,
                    edges: 3,
                    vertices: 0
                }
            })
            .0,
            "a thick solid is made of one solid and nothing else, and the shape has 1 and 1 face and 3 edges in no solid"
        );
        assert_eq!(
            said(Refusal::NotOneSolid {
                operation: Operation::ThickSolid,
                solids: 0,
                loose: LooseElements {
                    faces: 0,
                    edges: 0,
                    vertices: 1
                }
            })
            .0,
            "a thick solid is made of one solid and nothing else, and the shape has 0 and 1 vertex in no solid"
        );
        assert_eq!(
            said(Refusal::EveryFaceRemoved { faces: 6 }),
            (
                "the thick solid removes every face of the solid (6), leaving none to make a wall of"
                    .to_owned(),
                "keep at least one face".to_owned()
            )
        );
        assert_eq!(
            said(Refusal::NothingOffset),
            (
                "the thick solid offset no face: OCCT gave the solid back unchanged".to_owned(),
                "make the wall thinner than half the solid's least width".to_owned()
            )
        );
        // To six significant digits: OCCT's box's 1e-7 enlargement isn't worth saying
        // (3.0000001 reads 3).
        assert_eq!(
            said(Refusal::ReachesOutside {
                distance: 3.000_000_1
            }),
            (
                "the thick solid reaches 3 mm outside its input: the wall is thicker than a floor or flange on a removed face".to_owned(),
                "make the wall thinner than the thinnest floor or flange the removed face bounds".to_owned()
            )
        );
        assert!(
            said(Refusal::ReachesOutside {
                distance: 0.123_456_789
            })
            .0
            .starts_with("the thick solid reaches 0.123457 mm outside its input:")
        );
        // A small one to six significant digits, never 0.
        assert!(
            said(Refusal::ReachesOutside { distance: 2.3e-7 })
                .0
                .starts_with("the thick solid reaches 2.3e-7 mm outside its input:")
        );
        // Each status's advice: those OCCT says why for, and the rest.
        for (status, advice) in [
            (
                OffsetStatus::NotConnectedShell,
                "the faces left aren't connected to each other: remove fewer faces",
            ),
            (OffsetStatus::C0Geometry, "isn't smooth"),
            (
                OffsetStatus::BadNormalsOnGeometry,
                "has no normal somewhere",
            ),
            (
                OffsetStatus::MixedConnectivity,
                "partly smoothly and partly at an angle",
            ),
            (OffsetStatus::UnknownError, THICK_SOLID),
            (OffsetStatus::NoError, THICK_SOLID),
            (OffsetStatus::Other { code: 99 }, THICK_SOLID),
        ] {
            let (message, suggestion) = said(Refusal::OffsetNotDone { status });
            assert_eq!(
                message,
                format!(
                    "OCCT couldn't build the thick solid: its offset stopped ({})",
                    status.name()
                )
            );
            // Each says its own, and only the rest fall back to the general advice.
            if advice == THICK_SOLID || advice.contains(':') {
                assert_eq!(suggestion, advice, "{status:?}");
            } else {
                assert!(suggestion.contains(advice), "{status:?}: {suggestion}");
                assert_ne!(suggestion, THICK_SOLID, "{status:?}");
            }
        }
        let off = |distance: f64| {
            said(Refusal::OffsetsOff {
                offsets: vec![
                    FaceOffset { face: 1, distance },
                    FaceOffset {
                        face: 3,
                        distance: 5.000_000_000_4,
                    },
                ],
                thickness: 6.0,
            })
            .0
        };
        assert_eq!(
            off(3.999_999_999_999_999_6),
            "the thick solid's wall isn't 6 mm from every face it offsets: Face1's lies 4 mm from it and Face3's lies 5 mm from it, so the thickness passes the face's curvature"
        );
        assert_eq!(
            off(f64::NAN),
            "the thick solid's wall isn't 6 mm from every face it offsets: Face1's couldn't be measured against it and Face3's lies 5 mm from it, so the thickness passes the face's curvature"
        );
    }

    #[test]
    fn a_sweeps_refusals_name_the_loop_and_say_what_to_try() {
        let said = |refusal: Refusal| {
            let d = refusal.describe(None, &|e| e.to_string());
            (d.message, d.suggestion.unwrap_or_default())
        };
        assert_eq!(
            said(Refusal::SweepNotDone {
                profile_loop: 0,
                status: PipeStatus::NotDone,
            }),
            (
                "OCCT couldn't sweep the profile's outer loop along the path (PipeNotDone)"
                    .to_owned(),
                SWEEP.to_owned()
            )
        );
        assert_eq!(
            said(Refusal::SweepNotDone {
                profile_loop: 2,
                status: PipeStatus::from_code(7),
            })
            .0,
            "OCCT couldn't sweep the profile's hole 2 along the path (status 7, unknown to Silico)"
        );
        assert_eq!(
            said(Refusal::LoopMisplaced {
                profile_loop: 1,
                abscissa: 65.707_963_267_948_97,
                expected: 45.707_963_267_948_97,
            }),
            (
                "OCCT would place the profile's hole 1 65.70796326794897 mm along the path, not 45.70796326794897 mm, where the path crosses the profile's plane inside it: OCCT takes the crossing nearest the loop's centre"
                    .to_owned(),
                LOOP_MISPLACED.to_owned()
            )
        );
        for (code, status, name) in [
            (1, PipeStatus::NotDone, "PipeNotDone"),
            (
                2,
                PipeStatus::PlaneNotIntersectGuide,
                "PlaneNotIntersectGuide",
            ),
            (3, PipeStatus::ImpossibleContact, "ImpossibleContact"),
        ] {
            assert_eq!(PipeStatus::from_code(code), status);
            assert_eq!(status.name(), name);
        }
        assert_eq!(PipeStatus::from_code(0), PipeStatus::Other { code: 0 });
        assert_eq!(PipeStatus::from_code(1004), PipeStatus::Other { code: 4 });
        assert_eq!(PipeStatus::from_code(999), PipeStatus::Other { code: 999 });
        // OCCT's throw and an invalid result, as any operation's, with the sweep's advice.
        assert_eq!(
            said(Refusal::Occt {
                operation: Operation::Sweep,
                edges: Vec::new(),
            })
            .1,
            SWEEP
        );
        assert_eq!(
            said(Refusal::ResultInvalid {
                operation: Operation::Sweep,
                edges: Vec::new(),
            }),
            (
                "the sweep's result isn't a valid solid".to_owned(),
                SWEEP_INVALID.to_owned()
            )
        );
    }

    #[test]
    fn a_drafts_refusals_say_what_was_wrong_and_what_to_try() {
        let said = |refusal: Refusal| {
            let d = refusal.describe(None, &|e| e.to_string());
            (d.message, d.suggestion.unwrap_or_default())
        };
        let add = |face: u32, problem: Option<ElementRef>| Refusal::DraftAddRefused {
            face,
            status: DraftStatus::FaceRecomputation,
            problem,
        };
        let only = "OCCT drafts only planes not parallel to the neutral plane, and cylinders and cones whose axis is the pull";
        // The face itself, or nothing of the input's: what OCCT drafts.
        for problem in [Some(ElementRef::face(6)), None] {
            assert_eq!(
                said(add(6, problem)),
                (
                    "OCCT can't draft Face6 (FaceRecomputation)".to_owned(),
                    format!("leave Face6 out, or change the neutral plane: {only}")
                )
            );
        }
        // Another face: one its tangent chain reached (section 2's I), both named.
        assert_eq!(
            said(add(1, Some(ElementRef::face(3)))),
            (
                "OCCT can't draft Face1: Face3, a face tangent to it, which a draft drafts with it, can't be drafted (FaceRecomputation)".to_owned(),
                "draft the faces before what joins Face1 smoothly to Face3, or leave Face1 out"
                    .to_owned()
            )
        );
        // An edge or a vertex it couldn't recompute.
        assert_eq!(
            said(add(1, Some(ElementRef::edge(4)))).0,
            "OCCT can't draft Face1: it couldn't recompute Edge4 (FaceRecomputation)"
        );
        assert_eq!(
            said(Refusal::DraftBuildRefused {
                status: DraftStatus::EdgeRecomputation,
                problem: Some(ElementRef::edge(2)),
            }),
            (
                "OCCT couldn't build the draft: it couldn't recompute Edge2 (EdgeRecomputation), where drafted faces meet before their ends".to_owned(),
                DRAFT.to_owned()
            )
        );
        assert_eq!(
            said(Refusal::DraftBuildRefused {
                status: DraftStatus::Other { code: 7 },
                problem: None,
            })
            .0,
            "OCCT couldn't build the draft (error 7, unknown to Silico)"
        );
        // A face that comes to a point: refused before its build, which crashes.
        let tip = Refusal::DraftFaceComesToAPoint { face: 1, tip: 3 };
        assert_eq!(
            said(tip.clone()),
            (
                "OCCT can't draft Face1: it comes to a point at Edge3, as a cone's tip does, where OCCT's draft fails".to_owned(),
                "leave Face1 out, and any face that joins it smoothly, or end it short of its point with a face across it".to_owned()
            )
        );
        assert_eq!(tip.elements(), [ElementRef::face(1), ElementRef::edge(3)]);
        // A build refused names the element OCCT blamed; a history not one for one, the
        // input's elements at fault, earlier first.
        assert_eq!(
            Refusal::DraftBuildRefused {
                status: DraftStatus::EdgeRecomputation,
                problem: Some(ElementRef::edge(2)),
            }
            .elements(),
            [ElementRef::edge(2)]
        );
        assert_eq!(
            Refusal::DraftNotOneToOne {
                fault: ImageFault::Shared {
                    element: ElementRef::face(2),
                    other: 1,
                    image: 1,
                },
            }
            .elements(),
            [ElementRef::face(1), ElementRef::face(2)]
        );
        assert_eq!(
            said(Refusal::DraftNotOneToOne {
                fault: ImageFault::Shared {
                    element: ElementRef::face(2),
                    other: 1,
                    image: 1,
                },
            }),
            (
                "the draft's result doesn't map the solid's elements one for one: Face1 and Face2 have one image in the result, its face 1".to_owned(),
                REPORT_DRAFT.to_owned()
            )
        );
        assert_eq!(
            said(Refusal::ResultNotOneSolid {
                operation: Operation::Draft,
                solids: 2,
            }),
            (
                "the draft made 2 solids, not one".to_owned(),
                "report it with the document: a draft of one solid is one solid".to_owned()
            )
        );
        assert_eq!(
            said(Refusal::NotOneSolid {
                operation: Operation::Draft,
                solids: 2,
                loose: LooseElements::default(),
            }),
            (
                "a draft is made of one solid, and the shape has 2".to_owned(),
                "draft each solid on its own, with nothing loose beside it".to_owned()
            )
        );
        // The elements at fault: the face and the one blamed, once each.
        assert_eq!(
            add(1, Some(ElementRef::face(3))).elements(),
            [ElementRef::face(1), ElementRef::face(3)]
        );
        assert_eq!(
            add(6, Some(ElementRef::face(6))).elements(),
            [ElementRef::face(6)]
        );
        assert_eq!(add(6, None).elements(), [ElementRef::face(6)]);
        // A failed or invalid draft's advice.
        let occt = Refusal::Occt {
            operation: Operation::Draft,
            edges: Vec::new(),
        };
        assert_eq!(said(occt).1, DRAFT);
        let invalid = Refusal::ResultInvalid {
            operation: Operation::Draft,
            edges: Vec::new(),
        };
        assert_eq!(said(invalid).1, DRAFT_INVALID);
    }

    #[test]
    fn a_reply_too_large_says_its_size_and_the_limit_and_to_ask_for_less() {
        let said = Refusal::ReplyTooLarge {
            bytes: 536_870_913,
            limit: 536_870_912,
        }
        .describe(None, &|e| e.to_string());
        assert_eq!(
            said.message,
            "the worker's reply would be 536870913 bytes, more than the 536870912 a reply may carry"
        );
        assert_eq!(
            said.suggestion.as_deref(),
            Some(
                "ask for less at once: a coarser tolerance, fewer elements or features, or a smaller part"
            )
        );
    }

    #[test]
    fn too_many_triangles_says_whether_its_the_exports_mesh_or_the_unraised_one_compared_with() {
        // The M4.8 architecture review (a low): the worker's limit holds for the unraised
        // mesh too (docs/ports/mesh-export.md, rule 7, which it's made for), and its refusal
        // said "an export's mesh has" its triangles, though the export's mesh is the raised
        // one, and advised fewer parts at once, which doesn't make one part's unraised mesh
        // smaller. The export's form is the limits table's (docs/design/m4.1-command-api.md,
        // section 6: "a coarser one makes fewer, or export fewer parts"), word for word as
        // before; the unraised form, docs/ports/mesh-export.md's, says the same of the mesh
        // it is. Both are `invalid_input`, naming the tolerance.
        let said = |unraised| {
            let refusal = Refusal::TooManyTriangles {
                triangles: 12,
                limit: 11,
                unraised,
            };
            assert_eq!(refusal.kind(), FailureKind::InvalidInput);
            assert_eq!(refusal.parameter(), Some("tolerance"));
            refusal.describe(None, &|e| e.to_string())
        };
        let export = said(false);
        assert_eq!(
            export.message,
            "an export's mesh has 12 triangles, more than the 11 an export may have"
        );
        assert_eq!(
            export.suggestion.as_deref(),
            Some("export with a coarser tolerance, which makes fewer, or fewer parts at once")
        );
        let unraised = said(true);
        assert_eq!(
            unraised.message,
            "an export's unraised mesh, which the faces OCCT meshed more coarsely for their own \
             tolerance are compared with, has 12 triangles, more than the 11 an export's mesh \
             may have"
        );
        assert_eq!(
            unraised.suggestion.as_deref(),
            Some("export with a coarser tolerance, which makes fewer")
        );
    }

    #[test]
    fn an_empty_booleans_advice_fits_its_operation() {
        // The real kernel's tests reach a cut's and a common's (silico-kernel's
        // tests/boolean.rs); a fuse of two solids OCCT loses isn't reproduced, so its
        // words are held here.
        let said = |op| {
            Refusal::BooleanResultEmpty { op }
                .describe(None, &|e| e.to_string())
                .suggestion
        };
        let fuse = said(BooleanOp::Fuse).unwrap();
        assert!(fuse.starts_with("OCCT lost both shapes"), "{fuse}");
        let cut = said(BooleanOp::Cut).unwrap();
        assert!(cut.contains("removes all of the base"), "{cut}");
        let common = said(BooleanOp::Common).unwrap();
        assert!(common.starts_with("OCCT found no overlap"), "{common}");
        // The fuzzy value every boolean runs with: what's thinner than a millionth of the
        // boolean's size is lost (docs/ports/booleans.md).
        for words in [&cut, &common] {
            assert!(
                words.contains("built to a millionth of its size"),
                "{words}"
            );
        }
    }

    #[test]
    fn an_impossible_description_names_its_element_as_data() {
        // The element whose value no element has, by its kind and number in the shape: one
        // element at fault, as the core names it; no parameter.
        for (kind, number, element) in [
            (ElementKind::Face, 7, ElementRef::face(7)),
            (ElementKind::Edge, 1002, ElementRef::edge(1002)),
            (
                ElementKind::Vertex,
                3,
                ElementRef {
                    kind: ElementKind::Vertex,
                    index: 3,
                },
            ),
        ] {
            let refusal = Refusal::DescriptionImpossible {
                kind,
                number,
                problem: "p".to_owned(),
            };
            assert_eq!(refusal.elements(), [element]);
            assert_eq!(refusal.elements_total(), 1);
            assert_eq!(refusal.parameter(), None);
            assert_eq!(
                refusal.describe(None, &|e| format!("<{e}>")).message,
                "OCCT described an element as no element is: p"
            );
        }
    }

    #[test]
    fn the_elements_at_fault_are_named_only_as_the_namer_names_them() {
        // The core names elements (later, as the document does): every name in the words
        // comes from the namer it gives, and every element at fault is named. A value of a
        // description is named by the kernel's number for its element, said as the
        // kernel's ("the kernel's Face1's area"), never as a name.
        let name = |e: ElementRef| format!("<{e}>");
        for refusal in every_refusal() {
            let said = refusal.describe(Some("ChFi3d_Builder:only 2 faces"), &name);
            let text = format!("{} {}", said.message, said.suggestion.unwrap_or_default());
            let bare = text.replace('<', " <");
            for kind in ["Edge", "Face", "Vertex"] {
                let words: Vec<&str> = bare.split_whitespace().collect();
                for (i, word) in words.iter().enumerate() {
                    // A description's problem names its value by the kernel's own number
                    // ("the kernel's Face1's area"), as `Description::validate` words it.
                    let kernels = matches!(refusal, Refusal::DescriptionImpossible { .. })
                        && i > 0
                        && words[i - 1] == "kernel's";
                    assert!(
                        !word.starts_with(kind) || word.starts_with('<') || kernels,
                        "{refusal:?} names {word} itself: {text}"
                    );
                }
            }
            // Every element at fault is named; but OCCT failing on edges names none in its
            // words (the error lists it), a profile's merged corners are named by their
            // number in the request, as the request numbers them, and an impossible
            // description's words name its value by the kernel's number (the error lists the
            // element, named by the core).
            let unnamed = matches!(
                refusal,
                Refusal::ResultInvalid { .. }
                    | Refusal::Occt { .. }
                    | Refusal::CornersMerged { .. }
                    | Refusal::DescriptionImpossible { .. }
            );
            for element in refusal.elements() {
                if !unnamed {
                    assert!(text.contains(&name(element)), "{refusal:?}: {text}");
                }
            }
        }
    }

    #[test]
    fn every_refusal_is_the_kind_of_failure_it_was_before_it_was_data() {
        // From each refusal's kind before it was data (b4f2524), where the kernel built it
        // (invalid_input, new: failed, of_kind: invalid result or internal), not from
        // `kind()`.
        use FailureKind::{
            Internal, InvalidInput, InvalidResult, KernelFailed, ResourceExhausted, Unavailable,
            UnknownOp,
        };
        let kinds = [
            KernelFailed,      // NoShape
            KernelFailed,      // NothingReturned
            KernelFailed,      // Occt
            InvalidResult,     // ResultInvalid
            KernelFailed,      // EdgesFailed (OCCT's failure, as Occt)
            InvalidInput,      // BrepTooShort
            InvalidInput,      // BrepCorrupted
            InvalidInput,      // BrepDefect
            KernelFailed,      // UnknownBrepDefect
            InvalidInput,      // InvalidParameter
            InvalidInput,      // CornersMerged
            InvalidInput,      // BooleanInputEmpty
            KernelFailed,      // BooleanResultEmpty
            InvalidInput,      // NoEdges
            InvalidInput,      // EdgeMissing
            InvalidInput,      // EdgeTwice
            InvalidInput,      // EdgesRefused
            InvalidInput,      // DeflectionInvalid
            InvalidInput,      // DeflectionTooFine
            KernelFailed,      // ExtentNotFinite
            KernelFailed,      // FacesUnmeshed
            KernelFailed,      // NotFinite
            InvalidResult,     // DescriptionImpossible (new with M4.4: OCCT's result)
            Internal,          // ResultCheckMissing
            Internal,          // MalformedHistory
            Internal,          // NoEdgeToRefuse
            UnknownOp,         // TestOperation
            UnknownOp,         // OtherWorkersOp
            Internal,          // SolverThrew
            KernelFailed,      // SolutionOutOfReach
            Internal,          // FpTrapsOn
            Internal,          // Internal
            ResourceExhausted, // OutOfMemory
            InvalidInput,      // NoDragSession (new with M3.7: a request out of sequence)
            InvalidInput,      // SweepFlat
            InvalidInput,      // RoundingPastTolerance
            InvalidInput,      // TooManyTriangles
            InvalidInput,      // TooManyTriangles, the unraised mesh's
            KernelFailed,      // DistanceNotDone (new with M4.5)
            InvalidInput,      // ElementMissing (new with M4.5)
            Unavailable,       // NoAdapter
            Unavailable,       // SolverNotStarted (docs/design/simulation.md, 4.2)
            Internal,          // SystemFailed
            InvalidInput,      // ReplyTooLarge (new with the M4 review: was a crash)
            InvalidInput,      // NotOneSolid
            InvalidInput,      // EveryFaceRemoved
            KernelFailed,      // OffsetNotDone
            KernelFailed,      // NothingOffset
            KernelFailed,      // OffsetsOff
            InvalidResult,     // ReachesOutside (new with #735: OCCT's result)
            KernelFailed,      // SweepNotDone
            InvalidInput,      // LoopMisplaced
            KernelFailed,      // LoftNotDone (new with M6.L2)
            KernelFailed,      // LoftNoEndFace (new with M6.L2)
            KernelFailed,      // DraftAddRefused (new with M6.15)
            KernelFailed,      // DraftBuildRefused
            KernelFailed,      // DraftFaceComesToAPoint (break-it: its build crashed)
            KernelFailed,      // DraftNotOneToOne (docs/ports/draft.md, §7.4)
            KernelFailed,      // ResultNotOneSolid
            InvalidInput,      // EdgeSidesRefused (docs/design/simulation.md, section 8)
        ];
        let refusals = every_refusal();
        assert_eq!(refusals.len(), kinds.len());
        for (refusal, kind) in refusals.iter().zip(kinds) {
            assert_eq!(refusal.kind(), kind, "{refusal:?}");
        }
    }

    #[test]
    fn every_refusal_of_a_value_names_the_parameter_at_fault() {
        // One for each of `every_refusal`, in its order: the field of the operation a value
        // was refused for, as the request names it; none for anything else.
        let parameters = [
            None,               // NoShape
            None,               // NothingReturned
            None,               // Occt
            None,               // ResultInvalid
            None,               // EdgesFailed
            None,               // BrepTooShort
            None,               // BrepCorrupted
            None,               // BrepDefect
            None,               // UnknownBrepDefect
            Some("radius"),     // InvalidParameter
            Some("profile"),    // CornersMerged
            Some("tool"),       // BooleanInputEmpty
            None,               // BooleanResultEmpty
            Some("edges"),      // NoEdges
            Some("edges"),      // EdgeMissing
            Some("edges"),      // EdgeTwice
            Some("edges"),      // EdgesRefused
            Some("deflection"), // DeflectionInvalid
            Some("deflection"), // DeflectionTooFine
            None,               // ExtentNotFinite
            None,               // FacesUnmeshed
            None,               // NotFinite
            None,               // DescriptionImpossible
            None,               // ResultCheckMissing
            None,               // MalformedHistory
            None,               // NoEdgeToRefuse
            None,               // TestOperation
            None,               // OtherWorkersOp
            None,               // SolverThrew
            None,               // SolutionOutOfReach
            None,               // FpTrapsOn
            None,               // Internal
            None,               // OutOfMemory
            None,               // NoDragSession
            Some("axis"),       // SweepFlat
            Some("tolerance"),  // RoundingPastTolerance
            Some("tolerance"),  // TooManyTriangles
            Some("tolerance"),  // TooManyTriangles, the unraised mesh's
            None,               // DistanceNotDone
            Some("second"),     // ElementMissing
            None,               // NoAdapter
            None,               // SolverNotStarted
            None,               // SystemFailed
            None,               // ReplyTooLarge
            Some("shape"),      // NotOneSolid
            Some("faces"),      // EveryFaceRemoved
            None,               // OffsetNotDone
            Some("thickness"),  // NothingOffset
            Some("thickness"),  // OffsetsOff
            Some("thickness"),  // ReachesOutside
            None,               // SweepNotDone
            Some("path"),       // LoopMisplaced
            None,               // LoftNotDone
            None,               // LoftNoEndFace
            Some("faces"),      // DraftAddRefused
            Some("angle"),      // DraftBuildRefused
            Some("faces"),      // DraftFaceComesToAPoint
            None,               // DraftNotOneToOne
            None,               // ResultNotOneSolid
            Some("point"),      // EdgeSidesRefused, a face with no normal there
        ];
        let refusals = every_refusal();
        assert_eq!(refusals.len(), parameters.len());
        for (refusal, parameter) in refusals.iter().zip(parameters) {
            assert_eq!(refusal.parameter(), parameter, "{refusal:?}");
        }
        let base = Refusal::BooleanInputEmpty {
            op: BooleanOp::Fuse,
            role: Role::Base,
        };
        assert_eq!(base.parameter(), Some("base"));
    }

    #[test]
    fn a_failed_operation_suggests_what_fits_it() {
        let said = |refusal: Refusal| {
            refusal
                .describe(None, &|e| e.to_string())
                .suggestion
                .unwrap_or_default()
        };
        let occt = |operation| Refusal::Occt {
            operation,
            edges: Vec::new(),
        };
        let invalid = |operation| Refusal::ResultInvalid {
            operation,
            edges: Vec::new(),
        };
        let extrude = "OCCT couldn't extrude this profile: change its length or direction slightly";
        let revolve = "OCCT couldn't revolve this profile: move it slightly further from the axis, or onto it";
        assert_eq!(said(occt(Operation::Extrusion)), extrude);
        assert_eq!(said(invalid(Operation::Extrusion)), extrude);
        assert_eq!(said(occt(Operation::Revolve)), revolve);
        assert_eq!(said(invalid(Operation::Revolve)), revolve);
        assert_eq!(said(occt(Operation::Tessellate)), UNUSABLE_GEOMETRY);
        assert_eq!(
            said(occt(Operation::Boolean { op: BooleanOp::Cut })),
            "check that the shapes are solids that overlap: a boolean is built to a millionth of its size, so a part thinner than that can't be"
        );
        assert_eq!(
            said(invalid(Operation::Boolean { op: BooleanOp::Cut })),
            NEARLY_MEET
        );
        assert_eq!(
            said(invalid(Operation::Primitive {
                name: "sphere".to_owned()
            })),
            "give the sphere sizes nearer the model's scale"
        );
        // An offset refused: how far.
        assert_eq!(
            said(Refusal::InvalidParameter {
                parameter: "offset.y".to_owned(),
                message: String::new(),
            }),
            OFFSET
        );
        assert_eq!(
            said(Refusal::InvalidParameter {
                parameter: "offsets".to_owned(),
                message: String::new(),
            }),
            ""
        );
        // OCCT failing, with no words of its own: what it couldn't do.
        let message = |operation| occt(operation).describe(None, &|e| e.to_string()).message;
        assert_eq!(
            message(Operation::Extrusion),
            "OCCT couldn't extrude the profile"
        );
        assert_eq!(
            message(Operation::Dressing {
                dressing: DressingKind::Fillet
            }),
            "OCCT couldn't build the fillet"
        );
        assert_eq!(
            message(Operation::Tessellate),
            "OCCT couldn't mesh the shape"
        );
        // A profile's faces: what OCCT couldn't do, and an invalid result said as faces,
        // not a solid.
        assert_eq!(
            message(Operation::MakeFaces),
            "OCCT couldn't make the profile's faces"
        );
        assert_eq!(said(occt(Operation::MakeFaces)), FACES_FAILED);
        let faces = invalid(Operation::MakeFaces).describe(None, &|e| e.to_string());
        assert_eq!(faces.message, "the profile's faces aren't valid");
        assert_eq!(faces.suggestion.as_deref(), Some(FACES_INVALID));
        assert_eq!(
            invalid(Operation::MakeFaces).kind(),
            crate::FailureKind::InvalidResult
        );
    }

    #[test]
    fn an_edge_the_shape_doesnt_have_is_written_by_its_number_without_the_namer() {
        let asked = std::cell::RefCell::new(Vec::new());
        let name = |e: ElementRef| {
            asked.borrow_mut().push(e);
            format!("<{e}>")
        };
        for (edge, count, words) in [
            (13, 12, "edge 13 doesn't exist: the shape has edges 1 to 12"),
            (0, 12, "edge 0 doesn't exist: the shape has edges 1 to 12"),
            (1, 0, "edge 1 doesn't exist: the shape has no edges"),
            (
                u32::MAX,
                1,
                "edge 4294967295 doesn't exist: the shape has edges 1 to 1",
            ),
        ] {
            let said = Refusal::EdgeMissing { edge, count }.describe(None, &name);
            assert_eq!(said.message, words);
            assert_eq!(said.suggestion, None);
        }
        assert!(asked.borrow().is_empty(), "named {:?}", asked.borrow());
    }

    #[test]
    fn faces_that_cant_be_meshed_are_each_named() {
        let said = |faces: Vec<u32>| {
            let count = faces.len() as u64;
            let refusal = Refusal::FacesUnmeshed { faces, count };
            let elements = refusal.elements();
            (refusal.describe(None, &|e| e.to_string()), elements)
        };
        let (one, elements) = said(vec![3]);
        assert_eq!(one.message, "Face3 couldn't be meshed");
        assert_eq!(
            one.suggestion.as_deref(),
            Some(
                "the shape isn't valid, and this face of it can't be meshed: rebuild the shape from its inputs"
            )
        );
        assert_eq!(elements, [ElementRef::face(3)]);
        let (two, elements) = said(vec![3, 8]);
        assert_eq!(two.message, "Face3 and Face8 couldn't be meshed");
        assert!(
            two.suggestion
                .is_some_and(|s| s.contains("these faces of it can't be meshed"))
        );
        assert_eq!(elements, [ElementRef::face(3), ElementRef::face(8)]);
        // Many: a few named in the words, the rest counted; the first hundred are elements.
        let many = Refusal::FacesUnmeshed {
            faces: (1..=100).collect(),
            count: 1_000_000,
        };
        let words = many.describe(None, &|e| e.to_string()).message;
        assert_eq!(
            words,
            "Face1, Face2, Face3, Face4, Face5, Face6, Face7, Face8, and 999992 other faces couldn't be meshed"
        );
        assert_eq!(many.elements().len(), FACES_NAMED);
        assert_eq!(many.elements()[99], ElementRef::face(100));
        // One beyond those named in the words is one face.
        let nine = Refusal::FacesUnmeshed {
            faces: (1..=9).collect(),
            count: 9,
        };
        assert_eq!(
            nine.describe(None, &|e| e.to_string()).message,
            "Face1, Face2, Face3, Face4, Face5, Face6, Face7, Face8, and 1 other face couldn't be meshed"
        );
    }

    #[test]
    fn the_edges_occt_couldnt_fillet_are_each_named() {
        let said = |edges: Vec<u32>| {
            let refusal = Refusal::EdgesFailed {
                dressing: DressingKind::Fillet,
                edges,
            };
            (
                refusal.describe(None, &|e| e.to_string()),
                refusal.elements(),
            )
        };
        let (one, elements) = said(vec![2]);
        assert_eq!(one.message, "OCCT couldn't fillet Edge2");
        assert_eq!(
            one.suggestion.as_deref(),
            Some(
                "if the fillet runs past a face beside the edge, try a smaller radius; if not, try another radius, or leave the edge out: OCCT can't fillet some edges at any size"
            )
        );
        assert_eq!(elements, [ElementRef::edge(2)]);
        let (three, elements) = said(vec![2, 4, 10]);
        assert_eq!(
            three.message,
            "OCCT couldn't fillet Edge2, Edge4, and Edge10"
        );
        assert_eq!(
            three.suggestion.as_deref(),
            Some(
                "if the fillet runs past a face beside these edges, try a smaller radius; if not, try another radius, or leave them out: OCCT can't fillet some edges at any size"
            )
        );
        assert_eq!(
            elements,
            [
                ElementRef::edge(2),
                ElementRef::edge(4),
                ElementRef::edge(10)
            ]
        );
    }

    #[test]
    fn every_edge_refused_is_an_element_at_fault() {
        let refused = Refusal::EdgesRefused {
            dressing: DressingKind::Fillet,
            troubles: vec![
                EdgeTrouble {
                    edge: 3,
                    trouble: Trouble::Smooth,
                },
                EdgeTrouble {
                    edge: 5,
                    trouble: Trouble::OneFace,
                },
            ],
        };
        assert_eq!(
            refused.elements(),
            [ElementRef::edge(3), ElementRef::edge(5)]
        );
        // OCCT failing on one edge blames it; on several, it doesn't say which.
        let on = |edges: Vec<u32>| Refusal::Occt {
            operation: Operation::Dressing {
                dressing: DressingKind::Fillet,
            },
            edges,
        };
        assert_eq!(on(vec![4]).elements(), [ElementRef::edge(4)]);
        assert!(on(vec![4, 6]).elements().is_empty());
    }
}
