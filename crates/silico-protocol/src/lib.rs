//! Message types shared by the core and the worker processes, and how they're framed on
//! the wire (ARCHITECTURE.md, Process model).
//!
//! A worker first sends an empty frame, saying it has started ([`write_started`]). The core
//! sends a [`Request`]; a worker answers with a [`Response`] carrying the same `id`. Each
//! message travels as one frame: a 4-byte little-endian length, then the message
//! encoded with `postcard` ([`frame`]). Both ends are Rust and always ship together, so
//! there's no version negotiation.

mod chamfer;
mod classify;
mod copies;
mod deck;
mod describe;
mod distance;
mod draft;
mod export;
mod faces;
pub mod frame;
mod helix;
mod history;
mod loft;
mod loft_history;
mod path;
mod primitive;
mod profile;
mod refusal;
mod render;
mod sides;
mod sketch;
mod step;
mod sweep;
mod thick;
pub mod vec3;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

pub use chamfer::ChamferSize;
pub use classify::{MAX_CLASSIFY_COORDINATE, PointPlace, check_classify_point};
pub use copies::{
    CopiesOp, CopiesRefused, MAX_COPIES, MAX_INSTANCES, Placement, Rigid, check_copies,
};
pub use deck::{DECK_JOB, DeckSolved, MAX_PRINTED, MemoryWatch, Printed, ProgramEnd, SolveDeck};
pub use describe::{
    DESCRIBE_BATCH, Description, EdgeCurve, EdgeDescription, FaceDescription, FaceOrientation,
    Impossible, Quantity, Surface, What, batches, describe_in_batches,
};
pub use distance::{
    Distance, MAX_POINT_COORDINATE, check_distance, check_point_distance, witness, witness_within,
};
pub use draft::{
    DRAFT_ANGLE_FLOOR, DraftStatus, DraftedData, ImageFault, check_draft, draft_faces,
    draft_refusal, drafted_fault,
};
pub use export::{
    DEFAULT_EXPORT_TOLERANCE, ExportMesh, MAX_EXPORT_TOLERANCE, MAX_EXPORT_TRIANGLES,
    MIN_EXPORT_TOLERANCE, check_export_tolerance, check_export_triangles, export_angle,
    export_deflection, export_rounding,
};
pub use faces::{
    ArcEnd, AreaMoments, Curve, FACE_FRAME_SQUARENESS, FaceFrame, FaceFrameError, FaceRegions,
    MAX_ARC_ANGLE, MAX_FACE_CURVES, MAX_FRAME_ORIGIN, MIN_AXIS_OFF_NORMAL, Region, SizeProblem,
    SketchPlane, area_and_perimeter, area_moments, distance, loop_area, on_circle,
    past_frame_reach, sliver,
};
pub use frame::{
    FrameError, FrameReader, MAX_FRAME_LEN, decode, encoded_len, write_message,
    write_message_within, write_started,
};
pub use helix::{
    Hand, MAX_HELIX_PROFILE_EDGES, MAX_HELIX_SIDES, MAX_HELIX_STEEPNESS, MAX_HELIX_TURNS,
    MIN_HELIX_PART, check_helix, check_helix_axis_in_plane, check_helix_axis_point,
    check_helix_sides, check_helix_steepness, helix_turns,
};
pub use history::{
    ElementCounts, ElementFate, ElementKind, ElementRef, Ends, History, InputHistory, Reported,
    Topology,
};
pub use loft::{
    FaceFacts, LoftSection, LoftStatus, LoopFacts, LoopProblem, MAX_LOFT_EDGES, MAX_LOFT_SECTIONS,
    check_loft, check_loft_points, loft_sections_refusal,
};
pub use loft_history::loft_built_ruled;
pub use path::{
    MAX_SWEEP_PATH_CURVES, MAX_SWEEP_PROFILE_EDGES, MAX_SWEEP_SIDES, PipeStatus, SweepOrientation,
    SweepPath, check_sweep, check_sweep_sides,
};
pub use primitive::{
    InvalidParameter, LENGTH_TOLERANCE, MAX_LENGTH, MIN_RELATIVE_DEFLECTION, OFFSET_FIELD,
    Primitive, SIZE_FIELD, check_offset, format_number, format_significant, mesh_floor,
};
pub use profile::{
    Axis, MAX_PROFILE_POINTS, Profile, ProfilePlane, check_fillet_radius, check_revolve,
    extrusion_vector, radians, side_of_line,
};
pub use refusal::{
    BrepDefect, ChamferKind, Described, DressingKind, EdgeTrouble, FACES_NAMED, HistoryDefect,
    OUT_OF_MEMORY, Operation, REACHES_OUTSIDE, Refusal, Returned, Role, Trouble,
};
pub use render::{
    Camera, Class, EDGE_BIT, F32_ROUNDING, Frame, HalfSpace, InView, InViewBody,
    MAX_RENDER_COORDINATE, MAX_RENDER_EDGES, MAX_RENDER_FACES, MAX_RENDER_SIDE,
    MAX_RENDER_TRIANGLES, MIN_EYE_DISTANCE, MIN_UP_ACROSS_VIEW, MIN_VIEW_HEIGHT,
    PRECISION_OF_PIXEL, PixelId, PointBox, Projection, RenderAdapter, RenderBody, RenderScene,
    ViewRegion, box_corners, box_of, check_bodies_in_view, check_render_mesh, corner_sec2,
    field_of_view_range, least_view_height, points_box, pyramid_slope, reach_of_box,
    reach_of_points,
};
pub use sides::{EdgeSide, EdgeSides, SidesTrouble, check_edge_sides};
pub use sketch::{
    Algorithm, DragBegin, Dragged, Follow, Geometry, MAX_DRAG_UNKNOWNS, MAX_JACOBIAN_ENTRIES,
    MAX_SKETCH_CONSTRAINTS, MAX_SKETCH_GEOMETRY, MAX_SKETCH_UNKNOWNS, MAX_SKETCH_VALUES, MAX_TAG,
    Moved, Part, Parts, Pin, PinAt, PointOf, PointValues, SketchGeometry, SketchSystem,
    SolveStatus, Solved, SolverConstraint, Tag, Value, arc_from_points, arc_from_points_or_unswept,
    check_drag_target, no_distance, squared_distance, unbuildable, within_reach,
};
pub use step::{
    ExportStep, StepCount, StepFile, StepPart, StepUnwritten, is_step_encoded, step_decoded,
    step_encoded,
};
pub use sweep::{
    ANGULAR_TOLERANCE, EndAtStart, MEASURE_PRECISION, SlitAt, SweepKind, THROUGH_ALL_FACTOR,
    check_axis_in_plane, check_leaves_plane, check_prism, check_revolution, check_through_all,
    end_at_start, is_whole_turn, slit_radius, through_all_length,
};
pub use thick::{
    FaceOffset, LooseElements, OFFSET_DISTANCE_TOLERANCE, OffsetStatus, THICK_SOLID_TOLERANCE,
    ThickJoin, check_thick_solid, loose_elements, thick_solid_faces, thick_solid_refusal,
};

/// The file descriptor a worker inherits its end of the socket pair as.
pub const WORKER_FD: i32 = 3;

/// The environment variable that tells a worker which descriptor its socket is. A worker
/// started without it wasn't started by the core, and refuses to run.
pub const WORKER_FD_ENV: &str = "SILICO_WORKER_FD";

/// The key of the line a worker writes to its log (stderr) after each request's own lines
/// and before its reply, `{"silico_request_done": <trace>}`: the core keeps the span the
/// request was asked in until it reads it, so every log line of the request goes under it.
pub const REQUEST_DONE: &str = "silico_request_done";

/// The longest log line of a worker's the core reads, in bytes: the rest of a longer line
/// is dropped, so a worker can't make the core buffer without limit, and what's left isn't a
/// line it can read. A worker keeps a line it writes of a size that grows with its request
/// within it.
pub const MAX_LOG_LINE: usize = 8 * 1024;

/// Identifies a request to a worker. Chosen by the core; the response carries it back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RequestId(pub u64);

/// The document generation a request belongs to. Results for a superseded generation are
/// discarded by the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Generation(pub u64);

/// Ties a worker's logs for a request to the core's span for it (ARCHITECTURE.md, Errors
/// and logging): the worker records it on its request span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TraceId(pub u64);

/// A request from the core to a worker. The three numbers are distinct types, so one
/// can't be passed for another; on the wire each is a plain number.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: RequestId,
    pub generation: Generation,
    pub trace: TraceId,
    pub op: Op,
}

/// An operation for a worker. Lengths are in the document's unit (millimetres in v1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Op {
    /// A solid primitive. Replies with [`Reply::Shape`].
    MakePrimitive(Primitive),
    /// A shape's volume, area, center, topology counts, and validity (as `shape` says).
    /// Replies with [`Reply::Summary`].
    Summarize { shape: ShapeData },
    /// A shape measured as FreeCAD measures it, for comparing with FreeCAD. Replies with
    /// [`Reply::FreecadMeasures`].
    MeasureAsFreecad { shape: ShapeData },
    /// Rounds `edges` of `shape` with a constant `radius`. Edges are numbered from 1 in
    /// OCCT's `TopExp::MapShapes` order, as FreeCAD's `Edge1`, `Edge2`, and so on. Replies
    /// with [`Reply::Built`].
    Fillet {
        shape: ShapeData,
        edges: Vec<u32>,
        radius: f64,
    },
    /// Cuts `edges` of `shape` back by `size`, measured from each edge's lower-numbered
    /// face, or its higher-numbered one when `flip` is set. Edges are numbered as for
    /// [`Op::Fillet`]. Replies with [`Reply::Built`].
    Chamfer {
        shape: ShapeData,
        edges: Vec<u32>,
        size: ChamferSize,
        flip: bool,
    },
    /// `shape` moved by `offset`. Replies with [`Reply::Built`].
    Translate { shape: ShapeData, offset: [f64; 3] },
    /// `profile` swept into a solid along its normal by `length`, or along `direction`
    /// far enough to rise `length` along the normal. Replies with [`Reply::Built`], whose
    /// history is the profile's (docs/ports/extrude-revolve.md).
    Extrude {
        profile: Profile,
        length: f64,
        direction: Option<[f64; 3]>,
    },
    /// `profile` swept around `axis`, which lies in its plane, by `angle` degrees.
    /// Replies with [`Reply::Built`], whose history is the profile's.
    Revolve {
        profile: Profile,
        axis: Axis,
        angle: f64,
    },
    /// Fuses `tool` with `base`, cuts it from `base`, or keeps what they share. Replies
    /// with [`Reply::Built`], whose history has `base` as input 0 and `tool` as input 1.
    Boolean {
        op: BooleanOp,
        base: ShapeData,
        tool: ShapeData,
    },
    /// A triangle mesh of a shape for display, no further than `deflection` from its
    /// surface. Replies with [`Reply::Mesh`], or a deflection finer than the shape's floor is
    /// refused; with `at_least_the_floor`, meshes at the larger of the two, never refused for
    /// that, and replies with [`Reply::MeshAt`], saying which it used (M4.6's renders).
    Tessellate {
        shape: ShapeData,
        deflection: f64,
        at_least_the_floor: bool,
    },
    /// Sends `data` straight back as [`Reply::Echo`]: a health check, and the cheapest
    /// round trip, which the IPC benchmark measures.
    Echo { data: Blob },
    /// Operations only the test worker answers, for tests of how the core treats a worker
    /// that crashes, hangs, or misbehaves. The production worker refuses them all.
    Debug(DebugOp),
    /// A sketch diagnosed and solved by PlaneGCS: the sketch worker's operation, with the
    /// drag's three (it answers `Echo` too, and nothing else). It ends any drag under way,
    /// as FreeCAD's solve does. Replies with [`Reply::Solved`].
    Solve(SketchSystem),
    /// Starts a drag in the sketch worker, ending any under way: the whole sketch diagnosed
    /// for conflicts and degrees of freedom, and only the part its pins move
    /// ([`DragBegin::part`]) kept, the point pinned to the cursor; every other value stays
    /// where the drag began. Replies with [`Reply::DragStarted`].
    DragBegin(DragBegin),
    /// Moves the drag's cursor to `to`, and solves from where the drag started (never from
    /// the last move, so a move's result depends on the start and `to` alone). Replies with
    /// [`Reply::Moved`].
    DragMove { to: [f64; 2] },
    /// Ends the drag; the core then solves the sketch where the last move left it, as a
    /// normal solve. Replies with [`Reply::Done`].
    DragEnd,
    /// One move of a sketch's point, as a drag's begin, one move to `to`, and its end, in one
    /// request, ending any drag under way: a sketch edit's (an extend's), not an interactive
    /// drag, so it's held to a solve's limits ([`DragBegin::check_move`]), not the drag's
    /// [`MAX_DRAG_UNKNOWNS`], and runs under a solve's time. Replies with
    /// [`Reply::MovedOnce`].
    MoveOnce { begin: DragBegin, to: [f64; 2] },
    /// A face for each of a profile's regions, on the sketch's plane, each curve an edge
    /// and each point a vertex shared by the curves that meet there: one face, or a
    /// compound of them in the regions' order. Replies with [`Reply::Built`], whose history
    /// is the regions' ([`FaceRegions`]).
    MakeFaces(FaceRegions),
    /// `faces` (a profile's, as [`Op::MakeFaces`] makes them) moved by `start`, then swept
    /// along `vector` into a solid for each face: one solid, or a compound of them. Replies
    /// with [`Reply::Built`], whose history has the faces as its one input, each element's
    /// start counterpart `modified`, and its end and sides `generated`, its raw form, which the
    /// core pairs and checks ([`History::checked_sweep`], docs/ports/history.md).
    Prism {
        faces: ShapeData,
        start: [f64; 3],
        vector: [f64; 3],
    },
    /// `faces` swept from where they are along `direction` (a unit vector) through all of
    /// `base`: [`THROUGH_ALL_FACTOR`] times the diagonal of the tight box around both
    /// ([`through_all_length`]). `base` only sizes the prism: the history is the faces'
    /// alone, as [`Op::Prism`]'s.
    PrismThroughAll {
        faces: ShapeData,
        base: ShapeData,
        direction: [f64; 3],
    },
    /// `faces` turned `start` radians about `axis` (whose direction is a unit vector), then
    /// swept `angle` radians about it, right-handed: a whole turn when `angle` is one
    /// ([`is_whole_turn`]). Replies with [`Reply::Built`], whose history is as
    /// [`Op::Prism`]'s: an element whose end is its start (on the axis, or a whole turn's
    /// seam) reports both, and the core reports it once ([`History::paired_sweep`]).
    Revolution {
        faces: ShapeData,
        axis: Axis,
        start: f64,
        angle: f64,
    },
    /// The least distance between two elements as bounded: `first` of `shape`, and `second`
    /// of `other`, or of `shape` if there's no other, each a face, edge, or vertex numbered
    /// from 1 in `TopExp::MapShapes` order. OCCT's `BRepExtrema_DistShapeShape`, on one
    /// thread, at its default precision. Replies with [`Reply::Distance`].
    Distance {
        shape: ShapeData,
        first: ElementRef,
        other: Option<ShapeData>,
        second: ElementRef,
    },
    /// The geometry and measures of `shape`'s elements of `kind` numbered from `first` (from
    /// 1, in `TopExp::MapShapes` order), `count` of them or as many as there are
    /// (docs/design/m4.4-describe.md): one batch, at most [`DESCRIBE_BATCH`]. Replies with
    /// [`Reply::Described`].
    Describe {
        shape: ShapeData,
        kind: ElementKind,
        first: u32,
        count: u32,
    },
    /// A shape's solids meshed for export at `tolerance` mm, and its angular rule
    /// ([`export_angle`]), with where each face's nodes lie on the shape's edges and
    /// vertices; with `force_face_deflection`, no face's deflection raised for its own
    /// tolerance (OCCT's `ForceFaceDeflection`). Replies with [`Reply::ExportMesh`].
    ExportMesh {
        shape: ShapeData,
        tolerance: f64,
        force_face_deflection: bool,
    },
    /// Bodies written as a STEP file (docs/ports/step-export.md), boxed, as it's every
    /// part's shape, its strings checked by [`ExportStep::check`]. Replies with
    /// [`Reply::StepFile`].
    ExportStep(Box<ExportStep>),
    /// A scene drawn by the render worker, boxed, as it's every body's mesh. Replies with
    /// [`Reply::Rendered`].
    Render(Box<RenderScene>),
    /// Where `point` is against the shape, by OCCT's solid classifier (a camera's eye inside
    /// a body, M4.6), the point checked by [`check_classify_point`]. Replies with
    /// [`Reply::Classified`].
    Classify { shape: ShapeData, point: [f64; 3] },
    /// The least distance from `point` to `element` of `shape` as bounded, the element a
    /// face, edge, or vertex numbered from 1 in `TopExp::MapShapes` order, the point checked
    /// by [`check_point_distance`] (a centre's `center_to_element`, as FreeCAD's QuickMeasure
    /// measures a circle's centre against a face or an edge): a vertex made at the point and
    /// OCCT's `BRepExtrema_DistShapeShape` from it to the element, on one thread, at its
    /// default precision. Replies with [`Reply::Distance`], `from` the point.
    PointDistance {
        shape: ShapeData,
        element: ElementRef,
        point: [f64; 3],
    },
    /// The geometry and measures of every face, edge, and vertex of `shape`, of a shape that
    /// has at most [`DESCRIBE_BATCH`] of them in all: one request where [`Op::Describe`] would
    /// take three, a batch of each kind (docs/design/m4.4-describe.md). Named `Describe`, as
    /// it is one, so its refusals read, and are kept, as a batch's. A shape of more elements
    /// than a batch is refused before anything is described, as the worker's fault
    /// ([`Refusal::Internal`]): the core asks only of a shape its summary counts within one.
    /// Replies with [`Reply::DescribedAll`].
    DescribeAll { shape: ShapeData },
    /// A copy of `tool` at each of `placements`, fused into `base` or cut from it in one
    /// boolean, each copy a tool of its own (docs/ports/patterns.md, §7): a rigid move is a
    /// location, as [`Op::Translate`]'s, and a reflection a rebuilt copy, as FreeCAD's
    /// `makeElementTransform` makes one. With `with_tool`, the tool where it is is a tool of
    /// the boolean too, before its copies (a hole's, docs/ports/hole.md, §7.4); without, it's
    /// in the base already (a pattern's original). The values are checked by
    /// [`check_copies`]. Replies with [`Reply::Built`], whose history has `base` as input 0
    /// and then each tool of the boolean in turn: copy k (placed at `placements[k - 1]`) as
    /// input k, or, with the tool, the tool as input 1 and copy k as input k + 1; each copy's
    /// elements numbered as the tool's.
    Copies {
        base: ShapeData,
        tool: ShapeData,
        op: CopiesOp,
        placements: Vec<Placement>,
        with_tool: bool,
    },
    /// `shape`, one solid, hollowed: `faces` removed (numbered from 1 in `TopExp::MapShapes`
    /// order, as a fillet's edges) and every other face offset by `thickness` (negative into
    /// the material, as OCCT takes it), the offset faces joined by `join`
    /// (docs/ports/shell.md, §7). OCCT's `BRepOffsetAPI_MakeThickSolid` by join, on one
    /// thread, at [`THICK_SOLID_TOLERANCE`], in skin mode, with no global intersection. The
    /// values are checked by [`check_thick_solid`]. Replies with [`Reply::Built`], whose
    /// history is the solid's: each face kept and its offset generated, each removed face
    /// modified into its rim.
    ThickSolid {
        shape: ShapeData,
        faces: Vec<u32>,
        thickness: f64,
        join: ThickJoin,
    },
    /// `faces`, one face (a profile's region, as [`Op::MakeFaces`] makes it), swept along
    /// `path` (docs/ports/sweep.md, §7): each of its loops by OCCT's
    /// `BRepOffsetAPI_MakePipeShell`, set up as FreeCAD's PartDesign Pipe sets it, turning as
    /// `orientation` says, on one thread, the ends faced and the solid assembled, nothing sewn.
    /// An open path starts at its first curve's start; on a closed one OCCT places each loop.
    /// `placement` says where the core finds the path crosses the profile's plane, as a
    /// distance along the path from its first point, where each of the face's loops must be
    /// placed: a loop OCCT would place elsewhere is refused before anything is swept
    /// ([`Refusal::LoopMisplaced`]). The values are checked by [`check_sweep`]. Replies with
    /// [`Reply::Built`], whose history is OCCT's alone, its raw form: the face as input 0 and
    /// the path as input 1 (its curves as edges, its points as vertices, [`SweepPath`]), each
    /// element generating what OCCT's makers say, and an open path's start and end faces as
    /// its `ends`. The core pairs it ([`History::paired_path_sweep`]) and checks the pairs
    /// ([`History::checked_path_sweep`]); the worker never does.
    Sweep {
        faces: ShapeData,
        path: SweepPath,
        orientation: SweepOrientation,
        placement: f64,
    },
    /// `shape`, one solid, its `faces` (numbered from 1 in `TopExp::MapShapes` order, as a
    /// fillet's edges) drafted by `angle` radians about the plane through `point` square to
    /// the unit `normal`, pulled along the unit `pull` (docs/ports/draft.md, §7.1). OCCT's
    /// `BRepOffsetAPI_DraftAngle`, each face added in increasing order, its tangent faces
    /// drafted with it, and none added after a refusal. The values are checked by
    /// [`check_draft`]. Replies with [`Reply::Drafted`], whose history maps every face, edge,
    /// and vertex one for one onto the result's ([`History::draft_fault`]).
    Draft {
        shape: ShapeData,
        faces: Vec<u32>,
        angle: f64,
        point: [f64; 3],
        normal: [f64; 3],
        pull: [f64; 3],
    },
    /// `faces`, one face, swept along a helix about `axis` (its direction a unit vector, in
    /// the face's plane), FreeCAD 1.1.3's angle-0 helix (docs/ports/helix.md, section 7.3):
    /// `whole` turns and then `part` of one, each turn advancing `pitch` along the axis,
    /// against its direction when `reversed`, turning by `hand` about the direction it
    /// advances in. The axis's point is moved along the axis to the face's centre, which
    /// changes no point of the solid. The values are checked by [`check_helix`]. Replies with
    /// [`Reply::Built`], whose history has the face as its one input, its raw form: the face
    /// modified into the first face and generating the last (at the turns' number) and the
    /// solid; each edge generating its side face in each turn, at the turn's number; and each
    /// vertex modified into its start. The core pairs it by turn ([`History::paired_helix`])
    /// and checks the pairs ([`History::checked_helix`]).
    HelixSweep {
        faces: ShapeData,
        axis: Axis,
        pitch: f64,
        whole: u32,
        part: f64,
        hand: Hand,
        reversed: bool,
    },
    /// A solid through `sections` in order (docs/ports/loft.md, §7, *The kernel request*):
    /// OCCT's `BRepOffsetAPI_ThruSections`, ruled or smoothed, at most degree 5, its matching
    /// off, on one thread, one loft of the outer loops and one of the holes, a closed loft
    /// through the first section again. The values are checked by [`check_loft`] and the
    /// sections' faces by [`loft_sections_refusal`]. Replies with [`Reply::Built`], whose
    /// history has section k as input k (a point a vertex), its raw form: the first section's
    /// face modified into the first end face and the last generating the last; built ruled
    /// ([`loft_built_ruled`]), every section edge and vertex kept and nothing more, and
    /// smoothed, OCCT's `Generated`, each loop's edge the wall through its column and each
    /// vertex its side edge. The core pairs it ([`History::paired_loft`]) and checks the
    /// pairs ([`History::checked_loft`]); the worker never does.
    Loft {
        sections: Vec<LoftSection>,
        ruled: bool,
        closed: bool,
    },
    /// A deck solved by CalculiX's solver, a program of its own the simulation worker runs in
    /// a directory the core made, boxed, as it's the deck's bytes. The values are checked by
    /// [`SolveDeck::check`]. Replies with [`Reply::DeckSolved`].
    SolveDeck(Box<SolveDeck>),
    /// The two sides of an edge of `shape` at `point` (docs/design/simulation.md, section 8):
    /// each of its two faces' outward normal there and the way into that face from the edge,
    /// by the kernel's own curve and surfaces. The edge is numbered from 1 in
    /// `TopExp::MapShapes` order, and the values are checked by [`check_edge_sides`]. The
    /// point is one on the edge, a mesh's node: it's projected onto the edge, and refused
    /// farther from it than the edge's own tolerance, or [`LENGTH_TOLERANCE`] where that's
    /// more, unless it's within one of the edge's vertices' tolerances of that vertex. Replies
    /// with [`Reply::EdgeSides`]; an edge that hasn't two sides is refused
    /// ([`Refusal::EdgeSidesRefused`]).
    EdgeSides {
        shape: ShapeData,
        edge: u32,
        point: [f64; 3],
    },
}

impl Op {
    /// The operation's name, for logs and errors.
    pub fn name(&self) -> &'static str {
        match self {
            Op::MakePrimitive(primitive) => primitive.op_name(),
            Op::Summarize { .. } => "Summarize",
            Op::MeasureAsFreecad { .. } => "MeasureAsFreecad",
            Op::Fillet { .. } => "Fillet",
            Op::Chamfer { .. } => "Chamfer",
            Op::Translate { .. } => "Translate",
            Op::Extrude { .. } => "Extrude",
            Op::Revolve { .. } => "Revolve",
            Op::Boolean { op, .. } => op.name(),
            Op::Tessellate { .. } => "Tessellate",
            Op::Describe { .. } => "Describe",
            Op::Distance { .. } => "Distance",
            Op::ExportMesh { .. } => "ExportMesh",
            Op::ExportStep(_) => "ExportStep",
            Op::Render(_) => "Render",
            Op::Classify { .. } => "Classify",
            Op::PointDistance { .. } => "PointDistance",
            Op::Solve(_) => "Solve",
            Op::SolveDeck(_) => "SolveDeck",
            Op::EdgeSides { .. } => "EdgeSides",
            Op::DragBegin(_) => "DragBegin",
            Op::DragMove { .. } => "DragMove",
            Op::DragEnd => "DragEnd",
            Op::MoveOnce { .. } => "MoveOnce",
            Op::MakeFaces(_) => "MakeFaces",
            Op::Prism { .. } => "Prism",
            Op::PrismThroughAll { .. } => "PrismThroughAll",
            Op::DescribeAll { .. } => "Describe",
            Op::Copies { op, .. } => match op {
                CopiesOp::Fuse => "FuseCopies",
                CopiesOp::Cut => "CutCopies",
            },
            Op::Revolution { .. } => "Revolution",
            Op::ThickSolid { .. } => "ThickSolid",
            Op::Sweep { .. } => "Sweep",
            Op::Draft { .. } => "Draft",
            Op::HelixSweep { .. } => "HelixSweep",
            Op::Loft { .. } => "Loft",
            Op::Echo { .. } => "Echo",
            Op::Debug(op) => op.name(),
        }
    }
}

/// What one move found ([`Op::MoveOnce`]): the constraints in conflict, which leave it
/// unmade, as a drag's begin refuses them; or where the move left the sketch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MovedOnce {
    /// The constraints in conflict, by tag, in increasing order.
    Conflicting(Vec<Tag>),
    /// Where the move left the sketch, as a drag's move reports it.
    Moved(Moved),
}

/// Which boolean [`Op::Boolean`] performs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BooleanOp {
    /// Everything in either shape.
    Fuse,
    /// The base, less what's in the tool.
    Cut,
    /// What's in both.
    Common,
}

impl BooleanOp {
    /// Every boolean.
    pub const ALL: [BooleanOp; 3] = [BooleanOp::Fuse, BooleanOp::Cut, BooleanOp::Common];

    /// Its name in lower case, `fuse`, `cut`, `common`: what a recompute key (M2.5 keeps
    /// them on disk) and a fake kernel's shape spell it with, so changing it changes every
    /// key (see recompute's `Step::key`).
    pub fn word(self) -> &'static str {
        match self {
            BooleanOp::Fuse => "fuse",
            BooleanOp::Cut => "cut",
            BooleanOp::Common => "common",
        }
    }

    /// The operation's name, for logs and errors.
    pub fn name(&self) -> &'static str {
        match self {
            BooleanOp::Fuse => "Fuse",
            BooleanOp::Cut => "Cut",
            BooleanOp::Common => "Common",
        }
    }
}

/// A test operation (see [`Op::Debug`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DebugOp {
    /// Sleep, then reply [`Reply::Done`].
    Sleep { millis: u64 },
    /// Abort the process.
    Abort,
    /// Crash with a segmentation fault.
    Segfault,
    /// Write bytes that aren't a valid frame.
    Garbage,
    /// Turn floating-point traps on (only possible on Linux), which the worker must notice
    /// after the request.
    EnableFpTraps,
    /// First send a reply out of turn, then the real one.
    ReplyOutOfTurn(OutOfTurn),
    /// From now on, answer operations wrongly in this way.
    Misbehave(Misbehavior),
    /// Throw `std::bad_alloc` in the worker's C++, as an allocation that fails does, and
    /// reply with the refusal the worker reads it as (the sketch worker's).
    ThrowBadAlloc,
}

/// How [`DebugOp::Misbehave`] makes the test worker answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Misbehavior {
    /// A mesh whose triangle names a vertex that isn't there.
    BadMesh,
    /// [`Reply::Done`] to every operation, whatever it asked for.
    WrongReply,
    /// A history that names an element the result doesn't have.
    BadHistory,
    /// A history for no inputs at all.
    HistoryForNoInputs,
    /// A refusal of every fillet as one of edge 7, whichever edges it lists: a refusal
    /// that doesn't fit its request.
    ForgedRefusal,
    /// Every batch of a description answered with as many sound elements of its kind as it
    /// asks for, the kind's total `u32::MAX`: a worker that, unchecked against the shape's
    /// summary, would have its client ask batch after batch without end.
    EndlessDescription,
}

/// How [`DebugOp::ReplyOutOfTurn`]'s extra reply is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutOfTurn {
    /// It carries the previous request's id.
    WrongId,
    /// It carries this request's id, with another generation.
    WrongGeneration,
}

impl DebugOp {
    pub fn name(&self) -> &'static str {
        match self {
            DebugOp::Sleep { .. } => "DebugSleep",
            DebugOp::Abort => "DebugAbort",
            DebugOp::Segfault => "DebugSegfault",
            DebugOp::Garbage => "DebugGarbage",
            DebugOp::EnableFpTraps => "DebugEnableFpTraps",
            DebugOp::ReplyOutOfTurn(OutOfTurn::WrongId) => "DebugReplyWithWrongId",
            DebugOp::ReplyOutOfTurn(OutOfTurn::WrongGeneration) => "DebugReplyWithWrongGeneration",
            DebugOp::Misbehave(Misbehavior::BadMesh) => "DebugMisbehaveBadMesh",
            DebugOp::Misbehave(Misbehavior::WrongReply) => "DebugMisbehaveWrongReply",
            DebugOp::Misbehave(Misbehavior::BadHistory) => "DebugMisbehaveBadHistory",
            DebugOp::Misbehave(Misbehavior::HistoryForNoInputs) => {
                "DebugMisbehaveHistoryForNoInputs"
            }
            DebugOp::Misbehave(Misbehavior::ForgedRefusal) => "DebugMisbehaveForgedRefusal",
            DebugOp::Misbehave(Misbehavior::EndlessDescription) => {
                "DebugMisbehaveEndlessDescription"
            }
            DebugOp::ThrowBadAlloc => "DebugThrowBadAlloc",
        }
    }
}

/// A worker's answer to the request with the same `id`, echoing its `generation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub id: RequestId,
    pub generation: Generation,
    pub result: Result<Reply, Failure>,
}

/// A successful result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    /// A shape a worker made from nothing (a primitive).
    Shape(ShapeData),
    /// A shape an operation made from other shapes, with what it did to them.
    Built(BuiltData),
    Summary(ShapeSummary),
    FreecadMeasures(FreecadMeasures),
    Mesh(Mesh),
    Echo {
        data: Blob,
    },
    /// The operation succeeded and has nothing to return.
    Done,
    /// What the sketch worker found ([`Op::Solve`]).
    Solved(Solved),
    /// A drag's diagnosis ([`Op::DragBegin`]): the degrees of freedom left, and the
    /// constraints in conflict, by tag, in increasing order. Constraints in conflict mean no
    /// drag was started, as FreeCAD refuses to drag such a sketch.
    DragStarted {
        dofs: i32,
        conflicting: Vec<Tag>,
    },
    /// Where a drag's move left the sketch ([`Op::DragMove`]).
    Moved(Moved),
    /// What one move found ([`Op::MoveOnce`]).
    MovedOnce(MovedOnce),
    /// A batch of a shape's elements ([`Op::Describe`]): how many of the kind asked for the
    /// shape has, and those asked for, in the description's list for that kind (its others
    /// empty).
    Described {
        total: u32,
        description: Description,
    },
    /// The least distance between two elements ([`Op::Distance`]), or a point and an element
    /// ([`Op::PointDistance`]).
    Distance(Distance),
    /// A shape's solids meshed for export ([`Op::ExportMesh`]), boxed, as it's many lists.
    ExportMesh(Box<ExportMesh>),
    /// Bodies written as a STEP file ([`Op::ExportStep`]), boxed, as it's the file.
    StepFile(Box<StepFile>),
    /// A scene drawn ([`Op::Render`]): the image, an 8-bit sRGB PNG, and the ID buffer, one
    /// pair a pixel row by row from the top left, if the scene asked for it.
    Rendered {
        #[serde(with = "serde_bytes")]
        png: Vec<u8>,
        ids: Option<Vec<PixelId>>,
    },
    /// Where a point is against a shape ([`Op::Classify`]).
    Classified {
        place: PointPlace,
    },
    /// A display mesh, and the deflection it was meshed at ([`Op::Tessellate`] with
    /// `at_least_the_floor`).
    MeshAt(MeshAt),
    /// Every element of a shape ([`Op::DescribeAll`]), each described, from the first of each
    /// kind: its lists' lengths are its counts.
    DescribedAll(Description),
    /// A draft's result ([`Op::Draft`]): the shape, its history, and the faces drafted.
    Drafted(DraftedData),
    /// How a deck's solver ended, and what it left ([`Op::SolveDeck`]), boxed, as it's its
    /// files.
    DeckSolved(Box<DeckSolved>),
    /// An edge's two sides at a point ([`Op::EdgeSides`]).
    EdgeSides(EdgeSides),
}

impl Reply {
    /// The kind of reply, for messages (never its contents, which can be megabytes).
    pub fn kind(&self) -> &'static str {
        match self {
            Reply::Shape(_) => "Shape",
            Reply::Built(_) => "Built",
            Reply::Summary(_) => "Summary",
            Reply::FreecadMeasures(_) => "FreecadMeasures",
            Reply::Mesh(_) => "Mesh",
            Reply::Described { .. } => "Described",
            Reply::Distance(_) => "Distance",
            Reply::ExportMesh(_) => "ExportMesh",
            Reply::StepFile(_) => "StepFile",
            Reply::Rendered { .. } => "Rendered",
            Reply::Classified { .. } => "Classified",
            Reply::MeshAt { .. } => "MeshAt",
            Reply::DescribedAll(_) => "DescribedAll",
            Reply::Drafted(_) => "Drafted",
            Reply::Solved(_) => "Solved",
            Reply::DeckSolved(_) => "DeckSolved",
            Reply::EdgeSides(_) => "EdgeSides",
            Reply::DragStarted { .. } => "DragStarted",
            Reply::Moved(_) => "Moved",
            Reply::MovedOnce(_) => "MovedOnce",
            Reply::Echo { .. } => "Echo",
            Reply::Done => "Done",
        }
    }
}

/// What a solid is, from [`Op::Summarize`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeSummary {
    pub volume: f64,
    pub area: f64,
    pub center: [f64; 3],
    pub faces: u32,
    pub edges: u32,
    pub vertices: u32,
    /// The lowest and highest corners of the tight bounding box of its geometry (as a
    /// [`FreecadMeasures`]'s); none for a shape with nothing in it.
    pub bounds: Option<[[f64; 3]; 2]>,
    /// Whether OCCT's `BRepCheck_Analyzer` finds the shape valid.
    pub valid: bool,
}

/// A solid measured as FreeCAD measures it, from [`Op::MeasureAsFreecad`], so the FreeCAD
/// oracle compares like with like. The volume, area, and center are by OCCT's default
/// integration, a fixed number of points per face, as FreeCAD's `Shape.Volume`, `Area`, and
/// `CenterOfMass`: on a face trimmed by curves they can be 1% off, where a
/// [`ShapeSummary`]'s are precise. The bounds are the lowest and highest corners of the
/// tight bounding box of its geometry, as `Shape.optimalBoundingBox(False, False)`; none
/// for a shape with nothing in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FreecadMeasures {
    pub volume: f64,
    pub area: f64,
    pub center: [f64; 3],
    pub bounds: Option<[[f64; 3]; 2]>,
}

/// How far a [`Mesh`] normal's length may be from 1: about ten times what rounding a unit
/// vector to 32-bit floats can leave (√3 · 2⁻²⁴, about 1e-7).
pub const NORMAL_LENGTH_TOLERANCE: f64 = 1e-6;

/// A display mesh and the deflection it was meshed at, which is the one asked, or the
/// shape's floor ([`mesh_floor`]) when that's coarser.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshAt {
    pub mesh: Mesh,
    pub deflection: f64,
}

/// A triangle mesh of a shape's faces, and polylines along its edges, for display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,
    /// One per position: the unit normal of its face's surface there, pointing out of the
    /// solid, for smooth shading. 32-bit, as OCCT keeps them. OCCT gets a few wrong, as
    /// FreeCAD shows them (a tiny ball's or hollow's pole, a needle's apex): see
    /// docs/ports/tessellation.md.
    pub normals: Vec<[f32; 3]>,
    /// Vertex indices, three per triangle, wound counterclockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// How many triangles belong to each face, in OCCT's face order. A count of 0 is a face
    /// OCCT couldn't mesh: on a valid shape, a sliver too narrow for its tolerance, missing
    /// from the display (export and inspection decide what that means for them).
    pub face_triangles: Vec<u32>,
    /// Whether the shape is valid, checked when a face couldn't be meshed (a count of 0),
    /// and only then: the core decides from it whether to leave such faces out (a valid
    /// shape's sliver) or refuse the mesh (on a shape that isn't valid, a face that can't be
    /// meshed says something is broken).
    pub valid: Option<bool>,
    /// The points of every edge's polyline, one edge after another, split by
    /// `edge_point_counts`. Flat, so every value on the wire costs no more than a few times
    /// its size to read (a list of lists would let a few bytes cost a whole empty list).
    pub edge_points: Vec<[f64; 3]>,
    /// How many of `edge_points` belong to each edge: the first count is `Edge1`'s, as
    /// [`Op::Fillet`] numbers them.
    pub edge_point_counts: Vec<u32>,
    /// Each vertex's point, exact (OCCT's `BRep_Tool::Pnt`, not a mesh's): the first is
    /// `Vertex1`'s, in `TopExp::MapShapes` order, as naming and `describe` number them. What
    /// the app picks a vertex by (M5.7).
    pub vertex_points: Vec<[f64; 3]>,
}

impl Mesh {
    /// What the core decides from the faces OCCT couldn't mesh: nothing, if there are none
    /// or the shape is valid (they're left out, slivers too narrow to show); a refusal, if it
    /// isn't, naming the first [`FACES_NAMED`] and counting them all, so it costs no more
    /// than a few times the mesh however many there are.
    pub fn refusal(&self) -> Option<Refusal> {
        if self.valid != Some(false) {
            return None;
        }
        Some(Refusal::FacesUnmeshed {
            faces: self.unmeshed().take(FACES_NAMED).collect(),
            count: self.unmeshed().count() as u64,
        })
    }

    /// The faces OCCT couldn't mesh, numbered from 1 (`Face1`), in order: those with no
    /// triangles.
    pub fn unmeshed_faces(&self) -> Vec<u32> {
        self.unmeshed().collect()
    }

    /// The faces OCCT couldn't mesh, as [`Mesh::unmeshed_faces`] lists them, without
    /// collecting them.
    pub fn unmeshed(&self) -> impl Iterator<Item = u32> + '_ {
        (1u32..)
            .zip(&self.face_triangles)
            .filter(|&(_, &count)| count == 0)
            .map(|(face, _)| face)
    }

    /// The face of each triangle, from the per-face counts: what a picked triangle belongs
    /// to. Counted from 0, so face 0 is the element `Face1`. Triangles the counts don't
    /// account for (in a mesh that fails [`Mesh::validate`]) are left out.
    pub fn triangle_faces(&self) -> Vec<u32> {
        let mut faces = Vec::with_capacity(self.triangles.len());
        for (face, &count) in (0u32..).zip(&self.face_triangles) {
            let left = self.triangles.len().saturating_sub(faces.len());
            faces.extend(std::iter::repeat_n(face, (count as usize).min(left)));
        }
        faces
    }

    /// Each edge's polyline, in order: the first is `Edge1`. An edge whose points aren't
    /// there (in a mesh that fails [`Mesh::validate`]) is empty.
    pub fn edges(&self) -> impl Iterator<Item = &[[f64; 3]]> {
        let mut start = 0usize;
        self.edge_point_counts.iter().map(move |&count| {
            let end = start.saturating_add(count as usize);
            let points = self.edge_points.get(start..end).unwrap_or(&[]);
            start = end;
            points
        })
    }

    /// Checks that the mesh is consistent: every index names a vertex, every vertex has a
    /// normal, the per-face counts and per-edge counts add up, every coordinate (a vertex's
    /// point's too) is finite, and every normal is a unit vector (to [`NORMAL_LENGTH_TOLERANCE`]). Run it before
    /// indexing a mesh that came from another process.
    pub fn validate(&self) -> Result<(), String> {
        match (self.face_triangles.contains(&0), self.valid) {
            (true, None) => {
                return Err("a face has no triangles, but the shape wasn't checked".to_owned());
            }
            (false, Some(_)) => {
                return Err("the shape was checked, but every face has triangles".to_owned());
            }
            _ => {}
        }
        let vertices = self.positions.len();
        if self.normals.len() != vertices {
            return Err(format!(
                "{} normals for {vertices} vertices",
                self.normals.len()
            ));
        }
        if let Some(t) = self
            .triangles
            .iter()
            .find(|t| t.iter().any(|&i| i as usize >= vertices))
        {
            return Err(format!(
                "triangle {t:?} names a vertex past the {vertices} there are"
            ));
        }
        let counted: u64 = self.face_triangles.iter().map(|&n| u64::from(n)).sum();
        if counted != self.triangles.len() as u64 {
            return Err(format!(
                "faces account for {counted} triangles, but there are {}",
                self.triangles.len()
            ));
        }
        let edge_points: u64 = self.edge_point_counts.iter().map(|&n| u64::from(n)).sum();
        if edge_points != self.edge_points.len() as u64 {
            return Err(format!(
                "edges account for {edge_points} points, but there are {}",
                self.edge_points.len()
            ));
        }
        let finite = |p: &[f64; 3]| p.iter().all(|c| c.is_finite());
        if !self.positions.iter().chain(&self.edge_points).all(finite) {
            return Err("a coordinate isn't finite".to_owned());
        }
        if let Some(v) = self.vertex_points.iter().position(|p| !finite(p)) {
            return Err(format!("Vertex{}'s point isn't finite", v + 1));
        }
        if !self.normals.iter().flatten().all(|c| c.is_finite()) {
            return Err("a normal isn't finite".to_owned());
        }
        if let Some(n) = self.normals.iter().find(|n| {
            let length = n
                .iter()
                .map(|&c| f64::from(c) * f64::from(c))
                .sum::<f64>()
                .sqrt();
            (length - 1.0).abs() > NORMAL_LENGTH_TOLERANCE
        }) {
            return Err(format!("the normal {n:?} isn't a unit vector"));
        }
        Ok(())
    }
}

/// An operation the worker refused or that failed: why, as data, and OCCT's words, if it
/// gave any. The core names the elements at fault and writes the error from it, adding the
/// feature it knows about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    pub refusal: Refusal,
    /// OCCT's own words, such as `StdFail_NotDone`, when it threw.
    pub cause: Option<String>,
}

impl Failure {
    /// A failure without words from OCCT.
    pub fn new(refusal: Refusal) -> Self {
        Self {
            refusal,
            cause: None,
        }
    }

    /// What kind of failure it is.
    pub fn kind(&self) -> FailureKind {
        self.refusal.kind()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FailureKind {
    /// The request's values were invalid.
    InvalidInput,
    /// The kernel refused or failed the operation.
    KernelFailed,
    /// The kernel performed the operation, but the result isn't valid, so the worker
    /// refused it.
    InvalidResult,
    /// This worker doesn't perform that operation.
    UnknownOp,
    /// Something went wrong in the worker itself, such as floating-point traps found
    /// switched on after the request.
    Internal,
    /// The worker ran short of something (memory): not the values' fault, so the same
    /// request may succeed later.
    ResourceExhausted,
    /// The worker lacks what it needs to do any such operation on this machine (the render
    /// worker, an adapter to draw on): not the values' fault, and it won't change by asking
    /// again.
    Unavailable,
}

impl FailureKind {
    /// The kind's word, its name in snake case (`kernel_failed`): the worker's, as a
    /// worker's log says what it refused. Not the core's error code, which the core words
    /// from the kind its own way (`unknown_op` is an `internal` error there).
    pub const fn word(self) -> &'static str {
        match self {
            FailureKind::InvalidInput => "invalid_input",
            FailureKind::KernelFailed => "kernel_failed",
            FailureKind::InvalidResult => "invalid_result",
            FailureKind::UnknownOp => "unknown_op",
            FailureKind::Internal => "internal",
            FailureKind::ResourceExhausted => "resource_exhausted",
            FailureKind::Unavailable => "unavailable",
        }
    }
}

/// A shape as it crosses the worker boundary: OCCT's binary B-rep (with its checksum), and
/// whether OCCT's `BRepCheck_Analyzer` finds the whole shape valid, if that's known. A
/// worker checks each shape it makes and says; the core sends the shape back as it got it,
/// and the worker takes its word, so a shape a worker made is never checked as a whole
/// again (the check costs as much as the shape is large). A shape no worker has vouched
/// for (a file, an import) is [`ShapeData::unchecked`], and each worker given it checks
/// it.
///
/// The fields are private so validity can't be claimed by accident: a
/// [`ShapeData::checked`] is only ever made from a worker's word, given live in a reply
/// or replayed from where the core stored that reply (the cache, M2, stores the validity
/// with the B-rep, under the same checksum).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShapeData {
    brep: Blob,
    valid: Option<bool>,
}

impl ShapeData {
    /// A shape whose validity isn't known.
    pub fn unchecked(brep: Blob) -> Self {
        Self { brep, valid: None }
    }

    /// A shape whose validity a worker has checked: in its reply, or rebuilt from a stored
    /// reply. Never from a guess.
    pub fn checked(brep: Blob, valid: bool) -> Self {
        Self {
            brep,
            valid: Some(valid),
        }
    }

    pub fn brep(&self) -> &Blob {
        &self.brep
    }

    /// Whether the whole shape is valid, if a worker has checked it.
    pub fn valid(&self) -> Option<bool> {
        self.valid
    }
}

/// A shape an operation made, and its [`History`], as they cross the worker boundary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuiltData {
    pub shape: ShapeData,
    pub history: History,
}

/// Bytes carried by a message, such as a serialized shape. Sent inline in the frame for
/// now; a shared-memory variant can be added for large payloads without changing any
/// message that carries a `Blob`.
///
/// Its bytes are shared: a copy of a blob (of a request that names a shape, queued for a
/// worker beside others naming the same one) is a count, not the bytes again. On the wire
/// they're written as `serde_bytes` writes a `Vec<u8>`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Blob {
    Inline(#[serde(with = "shared_bytes")] Arc<Vec<u8>>),
}

impl Blob {
    pub fn inline(bytes: Vec<u8>) -> Self {
        Blob::Inline(Arc::new(bytes))
    }

    pub fn as_bytes(&self) -> &[u8] {
        match self {
            Blob::Inline(bytes) => bytes,
        }
    }

    /// The bytes, taken: without a copy when no other blob shares them.
    pub fn into_bytes(self) -> Vec<u8> {
        match self {
            Blob::Inline(bytes) => Arc::unwrap_or_clone(bytes),
        }
    }
}

/// A blob's shared bytes, written and read exactly as `serde_bytes` writes and reads a
/// `Vec<u8>`.
mod shared_bytes {
    use std::sync::Arc;

    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(
        bytes: &Arc<Vec<u8>>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serde_bytes::serialize(bytes.as_slice(), serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Arc<Vec<u8>>, D::Error> {
        serde_bytes::deserialize::<Vec<u8>, D>(deserializer).map(Arc::new)
    }
}

impl std::fmt::Debug for Blob {
    /// The length, not the bytes: a shape can be megabytes.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Blob::Inline(bytes) => write!(f, "Blob::Inline({} bytes)", bytes.len()),
        }
    }
}
