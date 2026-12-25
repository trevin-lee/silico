//! M5.11's sketch tools, headless (docs/design/m5.0-app.md, section 9, *Sketching*; #278's
//! decisions A to G; docs/study/sketch-tool-relations.md): the line, the corner and centre
//! rectangles, the circle, the centrepoint, 3-point, and tangent arcs, and the point, each a
//! state machine from the pointer's events, in the sketch's plane, to the `sketch_add` its
//! gesture makes, with the relations the pointer shows. No viewport, no thread, no session:
//! the viewport feeds a tool points in sketch millimetres, its pick tolerance, and the newest
//! `sketch` read; it draws the tool's [`Preview`], says its [`Message`], and sends its
//! [`Outcome::add`] as a `sketch_add` (`NewMembers::of`). Smart Dimension
//! ([`SmartDimension`]) sits beside them, from picks, a right-click, and the Modify box to the
//! `sketch_add` of one dimension, and the offer SD7 makes when it over-defines ([`offer`]);
//! the ten constraint tools ([`relate`]), from a selection in pick order to one edit; and
//! Extend Entities' hover, the end the pointer picks and the extension a click would make
//! ([`extend_end`], [`extend_preview`]).
//! Behaviour is SolidWorks', as the design takes it (docs/ux/solidworks.md, §4):
//!
//! - **Modes.** The first press decides: a press, a drag, and a release draws one entity;
//!   a press and release goes on clicking. A line's clicks make a chain, its segments
//!   sharing their points (D2), each segment added as it's clicked. A double-click, *End
//!   chain*, or Enter ends a chain and keeps the tool; a click on a point the sketch holds
//!   ends it there; Esc ends it and leaves the tool ([`Outcome::left`]). A click within the
//!   pick tolerance of the gesture's last point (a double-click's second click) adds nothing;
//!   a drag released within it of its press stays a drag, and draws nothing (too small).
//!   A press that ends with no release (the viewport's [`Event::Cancel`]) is dropped: the
//!   gesture is as it was before the press, a chain's points kept.
//! - **For construction** ([`Context::construction`]): each line, circle, and arc a tool
//!   adds is construction, and its preview says so; so is each new point it adds, since a
//!   hole goes at every point that isn't construction (docs/ports/hole.md, decision 2). A
//!   point a click shares is left as it is, and relations are as ever.
//! - **Points shared.** A click on a point of the sketch always shares it: structure, never a
//!   relation, whatever *Automatic relations* says and whether Ctrl is held (#278's F). The
//!   point tool clicked on a point adds nothing, and says so (#278's D).
//! - **Inferred relations** ([`infer`]'s order): the origin's `horizontal_points` and
//!   `vertical_points` (#278's A), `midpoint` (and `on` of a curve crossing there), `on` (two
//!   at a crossing); a line's `tangent_at` (`same`) to an arc it leaves, else `horizontal` or
//!   `vertical`, else `perpendicular` or `parallel` to a line at its start, each within 2°.
//!   Where a line leaves an arc near an axis, the tangent wins (the coordinator's rule, #335
//!   round 2): the line runs along the arc, and gets the axis's relation too only if the arc
//!   leaves along the axis exactly (its unit direction's other component at most 1e-9,
//!   about 1e-9 rad: an obround's join), so both hold where it's written. FreeCAD 1.1.3's
//!   `seekAutoConstraint` adds both whatever; its main, since `d77c9647c3`, skips the
//!   alignment wherever there's a tangency; this rule sits between them. Every one the
//!   pointer shows at the accepting click is added, and it shows none the sketch already
//!   fixes (#278's G as amended, [`implied`]): an inferred relation asserting two points
//!   level or plumb that the sketch already holds so, or reading only points it holds
//!   fixed, is left out before it's shown. Ctrl held, or *Automatic relations* off,
//!   suppresses them all, and only them (#278's F).
//! - **Points lined up** (#278's E, and the coordinator's decision of 2026-10-31, as
//!   SolidWorks wakes a point by hovering it): a point placed on nothing lines up only with
//!   a woken point, one the pointer has passed within the pick tolerance of while the tool's
//!   in use, or one the tool has added: the last [`WAKE`], the newest first, forgotten on
//!   Esc and with the tool. Lining up is a relation (`horizontal_points`, `vertical_points`)
//!   only for a lone point (the point tool's, and a circle's, an arc's, or a centre
//!   rectangle's centre), whose alignment is all it shows; a line's or an arc's end, or a
//!   rectangle's corner, only follows a dotted guide, as the help's horizontal line does.
//! - **A tool's own relations** stay with Ctrl and the setting: a rectangle's two
//!   `horizontal` and two `vertical`, a centre rectangle's `symmetric` about its one
//!   construction point (#278's C), and a tangent arc's `tangent_at` (#278's B: tangent arcs
//!   only, no normal zones).
//! - **Not built:** a tangency along an edge (`tangent`, or `tangent_on`: a line ended
//!   tangent on a circle, a circle drawn tangent to a curve), and `perpendicular` or
//!   `parallel` to a line the pointer only hovered (a line only shows them to a line ending
//!   at its start).
//!
//! **The sketch under a tool.** What a tool adds is taken to be in the sketch until a read
//! settles it. Each add comes with a token ([`Outcome::token`]); the viewport answers it with
//! the revision the add made ([`SketchTool::added`]), after which a read of that revision or
//! later decides (one without it was undone, rolled back, or removed by another client), or
//! with its refusal ([`SketchTool::refused`]), which forgets it. [`SketchTool::forget_pending`]
//! forgets every add and the gesture; another sketch starts the tool afresh. Each
//! event finds the gesture's points and curves in the newest read again: a chain's last
//! point where the solve put it, a chain whose last point is gone ended, and a point shared
//! that's gone a new point at its place.
//!
//! The pointer's positions are taken as given: one that isn't finite is refused
//! ([`Message::NotFinite`]); a click that would place a point past a kilometre, or draw
//! something the kernel can't (1e-7 mm or less), adds nothing and says why. The work an
//! event does is bounded: each curve's shape is found once, and crossings are tried among
//! the [`CROSSING_CURVES`] curves nearest the pointer only.

mod adds;
mod arc;
mod build;
mod circle;
mod dimension;
mod extend_entities;
mod geometry;
mod implied;
mod infer;
mod line;
mod point;
mod rectangle;
mod relate;
#[cfg(test)]
mod tests;

use crate::Error;
use crate::command::{FeatureIds, Revision};
use crate::document::sketch_edit::Members;
use crate::document::{ElementId, FeatureId, Parameter, Reference, Sketch};
use crate::sketch_states::SketchStates;
use adds::Adds;
use std::collections::BTreeMap;

pub use dimension::{
    DimensionEvent, DimensionPreview, LEVEL, Offer, OfferChoice, OfferRequest, PARALLEL, Placement,
    PlacementKind, SmartDimension, Typed, TypedField, TypedValue, driven_refusal, freedoms, offer,
    read_typed,
};
pub use extend_entities::{extend_end, extend_preview};
pub use implied::implied_by;
pub use infer::{ANGLE_TOLERANCE_DEGREES, CROSSING_CURVES, WAKE};
pub use relate::{NOTHING_SELECTED, RelateEdit, Related, RelationTool, relate};

/// A point or a vector in the sketch's plane, `[x, y]`, in millimetres.
pub type Xy = [f64; 2];

/// How many members a constraint tool's words name before counting the rest ("lines
/// ne000001, ne000002, ne000003, and 47 more"), as an error's elements read, so a toast for
/// a large selection stays short.
pub(crate) const NAMED: usize = 3;

/// Which tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    Line,
    CornerRectangle,
    CenterRectangle,
    Circle,
    CenterpointArc,
    ThreePointArc,
    TangentArc,
    Point,
}

impl ToolKind {
    pub const ALL: [ToolKind; 8] = [
        ToolKind::Line,
        ToolKind::CornerRectangle,
        ToolKind::CenterRectangle,
        ToolKind::Circle,
        ToolKind::CenterpointArc,
        ToolKind::ThreePointArc,
        ToolKind::TangentArc,
        ToolKind::Point,
    ];
}

/// What a tool works against: the sketch, by its feature's ID; the newest `sketch` read's
/// members, as solved, and the revision of the model it read; the pick tolerance, in
/// millimetres, that the viewport gives (a few pixels at its zoom); whether *Automatic
/// relations* is on; whether the tool draws for construction; and the newest read's states,
/// which points it fixes.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub sketch_id: &'a FeatureId,
    pub revision: Revision,
    pub sketch: &'a Sketch,
    /// How near the pointer, in millimetres, a pick or a snap reaches, at the pointer's place
    /// (in a perspective view it differs across the view). Read with a pointer event alone:
    /// with none (a read, a key), Smart Dimension keeps the last one's.
    pub tolerance: f64,
    pub automatic_relations: bool,
    /// SolidWorks' *For construction* (X): every line, circle, and arc a tool adds is
    /// `construction: true`, and its [`Preview::construction`] says so, for the canvas to
    /// dash them; so is every new point the tool adds, a curve's or the Point tool's, since a
    /// hole goes at every point that isn't construction (docs/ports/hole.md, decision 2).
    /// Without it, only a centre rectangle's centre is construction. A point a click shares
    /// is left as it is, and the relations inferred are the same. Smart Dimension, which adds
    /// nothing, doesn't read it.
    pub construction: bool,
    /// The newest read's states: its points' (fully defined or not) are what a drawing tool
    /// reads to leave out an inferred relation the sketch already fixes (#278's G as amended,
    /// `implied`), and its constraints' and the sketch's are what Smart Dimension reads to
    /// judge whether the dimension it placed over-defines the sketch, and so offers what it
    /// may become (SD7). A sketch of free points has none to give: an empty read's are right.
    pub states: &'a SketchStates,
    /// Which of the axes the pointer may take ([`Axes`]): Smart Dimension's pick and its
    /// hover, and a drawing tool's snaps (an `on` of an axis, a crossing with one, an `on`
    /// beside a line's middle) and what its preview shows of them. The viewport allows each
    /// only where it draws it within the pick's points of the pointer on the screen, which
    /// the core can't see. Read with a pointer event alone, as `tolerance` is.
    /// [`Axes::BOTH`] in a view square to the plane, where the pick's millimetres are its
    /// points.
    pub axes: Axes,
    /// The document's parameters, as Smart Dimension's Modify box reads them
    /// ([`read_typed`]): an expression typed is worked out over them, and a name typed that
    /// none has is offered as a new one. A client with no parameters to give gives none.
    pub parameters: &'a [Parameter],
    /// The expressions the newest read's dimensions hold, by ID (`SketchRead::expressions`):
    /// Smart Dimension's offer for one holding an expression has Driven off (SD7, as Fable
    /// ruled; docs/design/m7.0-parameters.md, section 7).
    pub expressions: &'a BTreeMap<ElementId, String>,
}

/// The keys held with an event: Shift (a square), and Ctrl (no inferred relations).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
}

/// The pointer's and the keyboard's events, each pointer event at a place in the sketch's
/// plane, as the viewport sees them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    Press(Xy),
    Move(Xy),
    Release(Xy),
    /// The viewport's double-click, after the release of its second click.
    DoubleClick(Xy),
    /// Right-click > *End chain*.
    EndChain,
    Escape,
    Enter,
    /// The press in progress ended without a release (focus lost, a navigation tool taking
    /// the drag, the tab hidden): dropped as if it had never happened. The tool's gesture
    /// goes back to exactly what it was before that press, and its preview with it, until
    /// the next event draws it: a chain's points already placed stay, and the tool stays
    /// active. The press in progress is the first [`Press`](Event::Press) since the last
    /// event that wasn't a press or a move (a second press with no release between is part
    /// of it). What isn't the gesture's stays: the points the pointer woke (it was there),
    /// the adds already made and their tokens, and what the newest read settles (the
    /// gesture is found in it again, as at every event). It adds nothing, and leaves
    /// nothing (`left` false). With no press in progress, it does nothing. A centrepoint
    /// arc's sweep is the gesture's: the sweep a cancelled drag made is lost, so the next
    /// move turns the short way from the angle the pointer was at before the press.
    Cancel,
}

/// What an event did: the members to add, if it completed something (a `sketch_add`'s,
/// each list as the document writes a sketch's: `NewMembers::of`), and the token the
/// viewport answers it by ([`SketchTool::added`], [`SketchTool::refused`]); what the tool
/// says; and whether the tool was left (Esc).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    pub add: Option<Members>,
    /// Each of the add's dimensions whose value is an expression, by its ID: its text, `=`
    /// and the expression, which the add's `value` carries in its place
    /// ([`NewMembers::with_expressions`](crate::command::NewMembers::with_expressions)).
    pub expressions: BTreeMap<ElementId, String>,
    pub token: Option<AddToken>,
    pub message: Option<Message>,
    pub left: bool,
}

/// Which add the core answered: given with each add, naming the tool that made it (its
/// serial, unique in the process) and the add (in the order the tool made them), so an
/// answer given to another tool matches nothing there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AddToken {
    tool: u64,
    add: u64,
}

impl Outcome {
    fn added(members: Members) -> Self {
        Outcome {
            add: Some(members),
            ..Outcome::default()
        }
    }

    fn said(message: Message) -> Self {
        Outcome {
            message: Some(message),
            ..Outcome::default()
        }
    }

    fn left() -> Self {
        Outcome {
            left: true,
            ..Outcome::default()
        }
    }
}

/// What a tool says when a click adds nothing it might have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The point tool clicked on a point the sketch has (#278's D).
    PointThere(ElementId),
    /// A tangent arc pressed where no line or arc ends.
    NoEndToFollow,
    /// A tangent arc pressed where more than one line or arc ends: which to follow is
    /// unclear.
    SeveralEnds(ElementId),
    /// Something the kernel can't draw: 1e-7 mm or less.
    TooSmall,
    /// An arc through three points in a line, or a tangent arc to a point straight ahead.
    InLine,
    /// A point past a kilometre from the origin, or a radius past a kilometre.
    TooFar,
    /// A position that isn't a number.
    NotFinite,
    /// No new ID could be made.
    NoId(Error),
    /// Smart Dimension: what's picked is at one place, or a point on the line picked, or two
    /// lines in line: no distance to hold, nor a side or a direction to hold it in.
    NoDistance,
    /// Smart Dimension: the pointer across a centreline from the point, where SolidWorks
    /// places a diameter (a doubled distance), which isn't offered (SD3).
    AcrossCentreline,
    /// Smart Dimension: only the origin and the axes are picked, which are fixed.
    FixedOnly,
    /// The Modify box's text isn't a plain number (SD9), for a form that isn't a dimension:
    /// a dimension's box reads expressions and names too ([`read_typed`]).
    NotANumber,
    /// The Modify box's text is a name no parameter has: making it is offered (docs/design/
    /// m7.0-parameters.md, section 7), and nothing is placed until it's made.
    NewParameter(String),
    /// The Modify box's value, or the measured one, refused by the reader or the gate, in
    /// their words.
    ValueRefused(Error),
    /// Smart Dimension: a newer read changed what the open Modify box measures (a pick gone,
    /// lines made parallel), so it closed rather than carry its value onto another kind.
    DimensionChanged,
    /// Smart Dimension: the last dimension's solve hasn't been read, so its offer may yet
    /// come; no other is placed until it has (SD7's offer is modal).
    Solving,
    /// Smart Dimension: the last dimension's offer (SD7) is open: no other is placed until
    /// it's answered.
    OfferOpen,
    /// A constraint tool: every constraint the click would write is there already (C6), as
    /// the phrase says ("line ne000002 is already vertical").
    AllThere(String),
    /// A constraint tool: this many of the constraints the click would write were there
    /// already, and left out (C6).
    SomeThere(usize),
    /// A constraint tool: the relation is there already, as `said` says, and the `on`s it
    /// makes redundant, `removed`, were removed (C5 and C6 as amended, #478): the first
    /// [`NAMED`] named, the rest counted.
    RedundantRemoved {
        said: String,
        removed: Vec<ElementId>,
    },
}

impl Message {
    /// As the app shows it.
    pub fn text(&self) -> String {
        match self {
            Message::PointThere(id) => {
                format!("point {id} is already there: nothing was added")
            }
            Message::NoEndToFollow => {
                "a tangent arc starts at the end of a line or an arc: press on one".to_owned()
            }
            Message::SeveralEnds(id) => format!(
                "more than one line or arc ends at point {id}: start a tangent arc at an end only one has"
            ),
            Message::TooSmall => {
                "too small to draw: lines, arcs, and circles are larger than 1e-7 mm".to_owned()
            }
            Message::InLine => "the points are in a line: no arc passes through them".to_owned(),
            Message::TooFar => "a sketch is drawn within a kilometre of its origin".to_owned(),
            Message::NotFinite => "the pointer's position isn't a number".to_owned(),
            Message::NoId(error) => format!("no new ID could be made: {}", error.message()),
            Message::NoDistance => {
                "they're at no distance from each other: there's no distance to dimension"
                    .to_owned()
            }
            Message::AcrossCentreline => "a diameter across a centreline isn't offered: place the dimension on the point's side for its distance".to_owned(),
            Message::FixedOnly => {
                "the origin and the axes are fixed: dimension a member of the sketch".to_owned()
            }
            Message::NotANumber => "type a plain number, as a document writes one: no units, arithmetic, or expressions".to_owned(),
            Message::NewParameter(name) => {
                format!("no parameter is named {name}: make it, then use it here")
            }
            Message::ValueRefused(error) => error.message().to_owned(),
            Message::DimensionChanged => {
                "the sketch changed what the dimension measures: place it again".to_owned()
            }
            Message::Solving => {
                "the last dimension is still solving: place this one once it has".to_owned()
            }
            Message::OfferOpen => "the last dimension over-defines the sketch: make it driven, leave it, or cancel it before placing another".to_owned(),
            Message::AllThere(said) => format!("{said}: nothing was added"),
            Message::SomeThere(1) => {
                "1 of these constraints was already there: it wasn't added again".to_owned()
            }
            Message::SomeThere(n) => {
                format!("{n} of these constraints were already there: they weren't added again")
            }
            Message::RedundantRemoved { said, removed } => {
                let ids: Vec<String> = removed
                    .iter()
                    .take(NAMED)
                    .map(ElementId::to_string)
                    .collect();
                let (noun, was) = match removed.len() {
                    1 => ("constraint", "was"),
                    _ => ("constraints", "were"),
                };
                format!(
                    "{said}: nothing was added, and {noun} {}, which that makes redundant, {was} removed",
                    crate::listed_first(&ids, removed.len())
                )
            }
        }
    }
}

/// A relation the pointer shows, drawn as its glyph at `at`.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub at: Xy,
    pub relation: Relation,
}

/// The relations a pointer shows: each is added with the entity, but `Shared`, which is the
/// point itself, shared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Relation {
    /// On a point of the sketch, which the click shares (coincident, as structure).
    Shared(ElementId),
    /// At the origin (#278's A).
    Origin,
    Midpoint(ElementId),
    On(Reference),
    Horizontal,
    Vertical,
    /// Level with the point.
    HorizontalPoints(ElementId),
    /// Above or below the point.
    VerticalPoints(ElementId),
    Perpendicular(ElementId),
    Parallel(ElementId),
    /// Tangent to the curve (`tangent_at`, a smooth join).
    Tangent(ElementId),
}

/// An arc to draw: counter-clockwise from `start` to `end` about `center`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewArc {
    pub center: Xy,
    pub start: Xy,
    pub end: Xy,
}

/// A length the preview measures, for the canvas to label: its value is the distance from
/// `from` to `to`, which the canvas works out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewMeasure {
    pub from: Xy,
    pub to: Xy,
    pub kind: MeasureKind,
}

/// What a [`PreviewMeasure`] measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureKind {
    /// A line's length, or a rectangle's side.
    Length,
    /// A circle's or an arc's radius, from its centre to a point on it.
    Radius,
}

/// What the viewport draws for the tool: where the pointer snapped; the entity under way
/// (`points`, `lines`, `construction_points`, `circles`, and `arcs`: what the add would
/// make); the relations the pointer shows; the guides, which are no entity; and what the
/// entity under way measures.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Preview {
    pub pointer: Option<Xy>,
    pub points: Vec<Xy>,
    pub lines: Vec<[Xy; 2]>,
    pub construction_points: Vec<Xy>,
    pub circles: Vec<(Xy, f64)>,
    pub arcs: Vec<PreviewArc>,
    pub shown: Vec<Shown>,
    /// The segments drawn that are no entity, which the canvas draws in its guide style:
    /// the dotted inference lines, from each point the one placed lines up with; and the
    /// gesture's own, a centrepoint arc's radius from its centre to the start under way, a
    /// 3-point arc's chord from its start to the end under way (or to its other end, its
    /// three points in a line), and a tangent arc's straight line to an end straight ahead
    /// or behind, where no arc passes.
    pub guides: Vec<[Xy; 2]>,
    /// Whether the entity's `lines`, `circles`, and `arcs` are construction, as the add
    /// will make them ([`Context::construction`]): the canvas dashes them. Its new `points`
    /// are construction with them, as the add makes them; `construction_points` are those
    /// construction whatever it says (a centre rectangle's centre). The guides are guides
    /// whatever it says.
    pub construction: bool,
    /// What the entity under way measures, for the canvas to label, and nothing else: a
    /// line's length from its start to the pointer's end; a rectangle's width, then its
    /// height (its first side, then its second); a circle's radius from its centre to the
    /// rim the pointer sets; an arc's radius from its centre to the pointer's point on it
    /// (a centrepoint arc's start or end under way; a 3-point arc's third point, once it
    /// makes an arc, not while it's a chord; a tangent arc's end, where an arc passes).
    /// Empty for a point, and wherever nothing's under way. *For construction* doesn't
    /// change it.
    pub measures: Vec<PreviewMeasure>,
}

/// Where a tool's new members' IDs come from: fresh ones, none `taken`, never one given
/// before (a `sketch_add`'s contract: a fresh random ID, never one a removal freed).
pub trait NewIds {
    fn next(&mut self, taken: &dyn Fn(&ElementId) -> bool) -> Result<ElementId, Error>;
}

/// IDs from the system's randomness, as the core draws a feature's and an edit's.
pub struct SystemIds(FeatureIds);

impl SystemIds {
    pub fn new() -> Self {
        SystemIds(FeatureIds::system())
    }
}

impl Default for SystemIds {
    fn default() -> Self {
        SystemIds::new()
    }
}

impl NewIds for SystemIds {
    fn next(&mut self, taken: &dyn Fn(&ElementId) -> bool) -> Result<ElementId, Error> {
        self.0.next_member(taken)
    }
}

/// A sketch tool, between events. Not `Clone`: a copy would give the same tokens as the tool
/// it copied.
#[derive(Debug)]
pub struct SketchTool {
    state: State,
    preview: Preview,
    /// What the tool has added that the newest read may not hold yet, for the next click to
    /// share or find (a chain's last point, a point clicked twice), each add in turn with
    /// the revision it made once the core has answered ([`SketchTool::added`]).
    adds: Adds,
    /// The points the pointer has woken, the newest first, at most [`WAKE`] (#278's E).
    woken: Vec<ElementId>,
    /// The gesture and its preview before the press in progress, for [`Event::Cancel`] to
    /// put back: none with no press in progress.
    before_press: Option<BeforePress>,
    /// The classes of the newest view, built once for it ([`implied::ViewClasses`]).
    classes: implied::ViewClasses,
}

/// A tool's gesture and preview as they were before a press.
#[derive(Debug)]
struct BeforePress {
    state: State,
    preview: Preview,
}

#[derive(Debug, Clone)]
enum State {
    Line(line::Line),
    CornerRectangle(rectangle::Rectangle),
    CenterRectangle(rectangle::Rectangle),
    Circle(circle::Circle),
    CenterpointArc(arc::Centerpoint),
    ThreePointArc(arc::ThreePoint),
    TangentArc(arc::Tangent),
    Point(point::Point),
}

/// What a tool's step has: the sketch it snaps to, the pointer there, the keys held, where
/// new IDs come from, and whether its curves are construction.
struct Step<'v, 's, 'i> {
    pointer: infer::Pointer<'v, 's>,
    shift: bool,
    ids: &'i mut dyn NewIds,
    construction: bool,
}

impl SketchTool {
    pub fn new(kind: ToolKind) -> Self {
        let state = match kind {
            ToolKind::Line => State::Line(line::Line::default()),
            ToolKind::CornerRectangle => State::CornerRectangle(rectangle::Rectangle::corner()),
            ToolKind::CenterRectangle => State::CenterRectangle(rectangle::Rectangle::centre()),
            ToolKind::Circle => State::Circle(circle::Circle::default()),
            ToolKind::CenterpointArc => State::CenterpointArc(arc::Centerpoint::default()),
            ToolKind::ThreePointArc => State::ThreePointArc(arc::ThreePoint::default()),
            ToolKind::TangentArc => State::TangentArc(arc::Tangent::default()),
            ToolKind::Point => State::Point(point::Point::default()),
        };
        SketchTool {
            state,
            preview: Preview::default(),
            adds: Adds::new(),
            woken: Vec::new(),
            before_press: None,
            classes: implied::ViewClasses::default(),
        }
    }

    pub fn kind(&self) -> ToolKind {
        match &self.state {
            State::Line(_) => ToolKind::Line,
            State::CornerRectangle(_) => ToolKind::CornerRectangle,
            State::CenterRectangle(_) => ToolKind::CenterRectangle,
            State::Circle(_) => ToolKind::Circle,
            State::CenterpointArc(_) => ToolKind::CenterpointArc,
            State::ThreePointArc(_) => ToolKind::ThreePointArc,
            State::TangentArc(_) => ToolKind::TangentArc,
            State::Point(_) => ToolKind::Point,
        }
    }

    /// What to draw now.
    pub fn preview(&self) -> &Preview {
        &self.preview
    }

    /// Whether a gesture is under way: a press held, or a chain or an entity begun.
    pub fn busy(&self) -> bool {
        match &self.state {
            State::Line(t) => t.busy(),
            State::CornerRectangle(t) | State::CenterRectangle(t) => t.busy(),
            State::Circle(t) => t.busy(),
            State::CenterpointArc(t) => t.busy(),
            State::ThreePointArc(t) => t.busy(),
            State::TangentArc(t) => t.busy(),
            State::Point(t) => t.busy(),
        }
    }

    /// The tool's gesture begun afresh, its kind kept: nothing under way, no press to cancel.
    fn restart(&mut self) {
        let fresh = SketchTool::new(self.kind());
        self.state = fresh.state;
        self.before_press = None;
    }

    /// Forgets everything it added that no read has shown, and the gesture under way, which
    /// may name it: a full reset, so no click finds a member the sketch hasn't.
    pub fn forget_pending(&mut self) {
        self.adds.clear();
        self.restart();
    }

    /// The core took the add `token` names, at `revision`: once a read of that revision or
    /// later is given, the read says whether the sketch holds it.
    pub fn added(&mut self, token: AddToken, revision: Revision) {
        self.adds.added(token, revision);
    }

    /// The core refused the add `token` names: it's forgotten, so no click finds its
    /// members. A gesture that names them finds them gone at the next event (a chain ends
    /// there; a point it shared is placed anew).
    pub fn refused(&mut self, token: AddToken) {
        self.adds.refused(token);
    }

    /// The tool brought up to `context`: started afresh in another sketch; its adds a read
    /// at or past their revision has settled forgotten, and what the read holds of the rest
    /// left to the read; and the gesture's points and curves found in the sketch again.
    fn settle(&mut self, context: &Context<'_>) {
        if self.adds.settle(context) {
            self.woken.clear();
            self.restart();
        }
    }

    /// `ids` woken, the first the newest, the oldest past [`WAKE`] forgotten.
    fn wake(&mut self, ids: impl DoubleEndedIterator<Item = ElementId>) {
        for id in ids.rev() {
            self.woken.retain(|w| *w != id);
            self.woken.insert(0, id);
        }
        self.woken.truncate(WAKE);
    }

    /// `event`, with `keys` held, against `context`: what it added, said, or ended; the
    /// preview updated. What it adds is taken to be in the sketch, for the events after it,
    /// until a read settles it ([`added`](Self::added), [`forget_pending`](Self::forget_pending)).
    pub fn handle(
        &mut self,
        context: &Context<'_>,
        ids: &mut dyn NewIds,
        event: Event,
        keys: Modifiers,
    ) -> Outcome {
        let _span = tracing::debug_span!("sketch_tool", tool = ?self.kind()).entered();
        if let Event::Press(at) | Event::Move(at) | Event::Release(at) | Event::DoubleClick(at) =
            event
            && !geometry::finite(at)
        {
            return Outcome::said(Message::NotFinite);
        }
        self.settle(context);
        if event == Event::Cancel {
            // The gesture as it was before the press, found in the newest read below.
            let Some(before) = self.before_press.take() else {
                return Outcome::default();
            };
            self.state = before.state;
            self.preview = before.preview;
            self.preview.construction = context.construction;
        }
        let pending = self.adds.members();
        let view = infer::View::of(context.sketch, &pending);
        self.classes.keep_for(&view.sketch, context.states);
        let tolerance = if context.tolerance.is_finite() && context.tolerance > 0.0 {
            context.tolerance
        } else {
            0.0
        };
        match &mut self.state {
            State::Line(t) => t.revalidate(&view),
            State::CornerRectangle(t) | State::CenterRectangle(t) => t.revalidate(&view),
            State::Circle(t) => t.revalidate(&view),
            State::CenterpointArc(t) => t.revalidate(&view),
            State::ThreePointArc(t) => t.revalidate(&view),
            State::TangentArc(t) => t.revalidate(&view),
            State::Point(_) => {}
        }
        match event {
            Event::Cancel => return Outcome::default(),
            Event::Press(_) => {
                if self.before_press.is_none() {
                    self.before_press = Some(BeforePress {
                        state: self.state.clone(),
                        preview: self.preview.clone(),
                    });
                }
            }
            Event::Move(_) => {}
            Event::Release(_)
            | Event::DoubleClick(_)
            | Event::EndChain
            | Event::Escape
            | Event::Enter => self.before_press = None,
        }
        if let Event::Press(at) | Event::Move(at) | Event::Release(at) = event {
            self.wake(view.points_near(at, tolerance).into_iter());
        }
        let woken = self.woken.clone();
        let mut step = Step {
            pointer: infer::Pointer {
                view: &view,
                tolerance,
                infer: context.automatic_relations && !keys.ctrl,
                woken: &woken,
                classes: &self.classes,
                axes: context.axes,
            },
            shift: keys.shift,
            ids,
            construction: context.construction,
        };
        let mut preview = Preview {
            construction: context.construction,
            ..Preview::default()
        };
        let mut outcome = match &mut self.state {
            State::Line(t) => t.handle(&mut step, event, &mut preview),
            State::CornerRectangle(t) | State::CenterRectangle(t) => {
                t.handle(&mut step, event, &mut preview)
            }
            State::Circle(t) => t.handle(&mut step, event, &mut preview),
            State::CenterpointArc(t) => t.handle(&mut step, event, &mut preview),
            State::ThreePointArc(t) => t.handle(&mut step, event, &mut preview),
            State::TangentArc(t) => t.handle(&mut step, event, &mut preview),
            State::Point(t) => t.handle(&mut step, event, &mut preview),
        };
        self.preview = preview;
        if let Some(added) = &outcome.add {
            // The pointer was at each point the tool placed: they're woken too.
            self.wake(added.points.iter().rev().map(|p| p.id.clone()));
            outcome.token = Some(self.adds.issue(added));
        }
        if outcome.left {
            self.woken.clear();
        }
        outcome
    }
}

/// A builder's failure as what the tool says: an ID the source couldn't make, or (a bug)
/// a coordinate that isn't finite.
fn failed(error: Error) -> Outcome {
    Outcome::said(Message::NoId(error))
}

/// Whether `at` is within a kilometre of the origin, as the gate's points are.
fn within_reach(at: Xy) -> bool {
    at[0].abs() <= silico_protocol::MAX_LENGTH && at[1].abs() <= silico_protocol::MAX_LENGTH
}

/// An internal error for a value the tools made that isn't finite.
fn not_finite(what: &str) -> Error {
    Error::bug(format!(
        "a sketch tool made {what} that isn't a finite number"
    ))
}

/// Which of the axes a pick, a snap, or an inference may take, the x axis and the y axis:
/// for sketch mode's selection, Smart Dimension, and the drawing tools alike
/// ([`Context::axes`]), each only where the viewport draws it within the pick's points of
/// the pointer on the screen, which the core can't see (in a view oblique to the plane, the
/// pick's millimetres reach farther one way than its points do).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axes {
    pub x: bool,
    pub y: bool,
}

impl Axes {
    /// Either axis may be picked.
    pub const BOTH: Axes = Axes { x: true, y: true };
}

/// What a click at `at` picks of `sketch`, within `tolerance` millimetres, as Smart Dimension
/// picks: a point of the sketch, or the origin where it's nearer (the point on a tie, and
/// a point at the origin's place always); else the nearest curve, a line or an arc where
/// it's drawn, a circle all round, an axis `axes` allows anywhere along it but where a line
/// of the sketch lies along it (the sketch's own curve on a tie); else nothing. An axis
/// `axes` doesn't allow drops out, so the nearest of the rest is taken. Sketch mode's
/// selection hits the origin and the axes by it (the constraint tools' C9), so the two rank
/// them by one rule. A tolerance that isn't a finite number above 0 is taken as 0, as Smart
/// Dimension takes one; a place that isn't finite picks nothing.
pub fn pick(sketch: &Sketch, at: Xy, tolerance: f64, axes: Axes) -> Option<Reference> {
    infer::pick_in(
        &infer::View::of(sketch, &Members::default()),
        tolerance,
        at,
        axes,
    )
}

/// The curve of `sketch` a click at `at` is on, within `tolerance` millimetres, for trim,
/// split, and extend: [`pick`]'s rule for curves, a line or an arc where it's drawn (a place
/// whose foot on an arc's round is past its sweep is on no arc, however near its end), a
/// circle all round, the nearest, ties in ID order; with no point of the sketch in its way,
/// as there is for [`pick`], and no axis a candidate. A tolerance that isn't a finite number
/// above 0 is taken as 0, as [`pick`] takes one; a place that isn't finite is on nothing.
pub fn curve_at(sketch: &Sketch, at: Xy, tolerance: f64) -> Option<ElementId> {
    infer::curve_in(&infer::View::of(sketch, &Members::default()), tolerance, at)
}
