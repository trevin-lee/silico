//! Smart Dimension, headless (docs/design/m5.0-app.md, section 9, *Smart Dimension*; the
//! decisions SD1 to SD9; docs/study/smart-dimension.md, §11 and *For M5.0 and the
//! maintainer*): a state machine from the pointer's and the Modify box's events to the
//! `sketch_add` of one driving dimension, with the preview the viewport draws, and the offer
//! the app makes when the dimension placed over-defines the sketch (SD7). Behaviour is
//! SolidWorks' as the decisions take it:
//!
//! - **Picks.** A click on a point (the origin among them, a circle's or an arc's centre too)
//!   or a curve (a line or an arc where it's drawn, a circle all round, an axis anywhere)
//!   picks it, up to two; a click on nothing, on what's picked, or once two are picked,
//!   places the dimension the preview shows there, and opens the Modify box. Esc undoes the
//!   last pick, and with none leaves the tool ([`Outcome::left`]). A right-click locks the
//!   kind the preview shows: the pointer then moves the dimension, not its kind, until a pick
//!   changes. After a distance to a centreline, the centreline stays picked for the next, as
//!   the help's "additional dimensions" have it.
//! - **What is placed** (SD1), measured on the newest read's coordinates:
//!   - one line: `length`; one circle: `diameter`; one arc: `radius` (SD8: no toggle);
//!   - two points: level within [`LEVEL`], `distance_x`; plumb within it, `distance_y`
//!     (FreeCAD's `76a84f63ab`); otherwise `distance_x` with the pointer above or below the
//!     box the two span, `distance_y` with it left or right of the box, `distance` elsewhere
//!     (inside it, or off a corner), FreeCAD's zones. `distance_x` and `distance_y` ordered
//!     so the value starts positive, `a` the point to the left (below), the order picked
//!     where they're level; `distance` in the order picked;
//!   - a point and a line: `point_line_distance`, its `side` the side of the line the point
//!     is on as drawn (facing from `from` to `to`; an axis faces +x or +y);
//!   - a circle or an arc with anything else: as its centre (to a centre by default);
//!   - two lines that aren't parallel: `angle`, by the quadrant the pointer is in about
//!     where they meet, among each line's along-ray (leaving the end nearer, FreeCAD's rule)
//!     and its opposite: between the along-rays, the angle θ; opposite, the reflex
//!     360 − θ; beside, 180 − θ, with `reversed` where one ray runs against its line
//!     (Fable's chain-angle decision, §3, superseding SD5). Lines that cross take θ in
//!     both vertical sectors (§4): opposite is θ too, as drawn. Structure decides first
//!     (Main's ruling): lines the sketch ties where they meet, an end of one a point of
//!     the other or held on it (`on`, `midpoint`, `symmetric` about it), never cross, so
//!     a T-junction keeps the quadrant rule however its end rounds; lines it doesn't tie
//!     cross where each is strictly inside the other, compared without tolerance; a line
//!     and an axis never;
//!   - two parallel lines ([`PARALLEL`], FreeCAD's test): `point_line_distance` from the
//!     second line's `from` to the first line (SD4); with an axis picked second, the first
//!     line's `from` to the axis, Silico's own choice (an axis has no `from`);
//!   - a point, or a parallel line, and a centreline (a construction line, or an axis):
//!     `point_line_distance` with the pointer on its side; across it, a diameter (a doubled
//!     distance), which isn't offered (SD3), nor are an arc's length and the Min and Max gaps.
//! - **The Modify box** opens on placing, holding the measured value rounded to the
//!   nanometre (or nanodegree), as the document writes it. It takes plain numbers only, read
//!   as the document reads a value (SD9): a JSON number, at most the quantity's decimals, no
//!   units, arithmetic, or expressions ([`read_typed`], which the app's box for editing a
//!   placed dimension reads with too). Enter places the dimension, `driving: true`, with the
//!   value typed (SD2); one the reader or the gate refuses is said, and the box stays open.
//!   Esc skips the box: the dimension is placed with the measured value, rounded by the core
//!   (SD2); if the gate refuses that, nothing is placed, and the box closes saying why. While
//!   it's open, each newer read measures its dimension again, its kind held: an untouched box
//!   shows the new value, a typed one keeps its text, and one the read leaves no dimension
//!   for closes, saying why.
//! - **Over-defining** (SD7). The add is made whatever the solve will find. Once the app has
//!   the `sketch` read of the revision the add made, [`offer`] gives SolidWorks' three
//!   choices if the dimension over-defines the sketch by its own row, as c3 as amended (Fable,
//!   2026-11-09, c3-refused-sketch-fable.md) has it: if it's flagged itself, or, with nothing
//!   between that read and the one it was placed on, it left the sketch's degrees of freedom
//!   where they were or higher (its row dependent) or newly had the solve refused, over
//!   defined or with no solution. The three: driven (`set_field` of its `driving` to false),
//!   leave it, or Cancel (`undo`). SolidWorks prompts for each dimension, so the offer is
//!   modal: no other dimension is placed, and the tool is [`busy`](SmartDimension::busy),
//!   until that read has come with no offer, or, with one
//!   ([`open_offer`](SmartDimension::open_offer)), until it's released (see `open_offer`).
//!   The app gives the tool each read ([`settle`](SmartDimension::settle)), so it settles
//!   without a pointer event.
//!   A dimension's value edited (`set_field`, M5.0 section 9: a dimension "placed or edited"
//!   that over-defines is applied and offered the three) is judged by [`offer`] too, as a
//!   [`PlacementKind::Edit`]: an edit changes a value and no row, so it's offered where it
//!   newly set a constraint in conflict (any, with nothing between the two reads; else the
//!   dimension itself) or, with nothing between, newly had the solve refused. SolidWorks' help gives the prompt only
//!   "when you add an over defining dimension", and says nothing of a value changed to
//!   over-define (docs/study/smart-dimension.md, §8); Silico applies the edit (SD7) and
//!   offers the same three.
//!
//! Adds are tracked as the sketch tools' are ([`super::SketchTool`]): each with a token the
//! viewport answers with the revision it made, or its refusal.

use super::adds::Adds;

use super::geometry::{cross, distance, dot, length, scale, sub, unit};
use super::infer::{View, pick_in};
use super::{AddToken, Axes, Context, Message, NewIds, Outcome, Xy, geometry};
use crate::command::Revision;
use crate::command::sketch::SketchRead;
use crate::document::json::{self, At, Node, Value};
use crate::document::sketch_edit::{self, Geo, Members};
use crate::document::{
    Angle, Decimal, DecimalError, ElementId, FeatureId, Form, Length, LineSide, Parameter,
    ParameterValue, Reference, SketchConstraint, evaluate_parameters, well_formed_name,
};
use crate::expr::{Expression, Field, Unit};
use crate::sketch_states::{ConstraintState, SketchState, SketchStates};
use crate::{Error, ErrorCode};
use std::collections::{BTreeMap, BTreeSet};

/// How nearly two lines' directions as drawn (each its `to` less its `from`, an axis's a
/// unit vector) must cross to nothing for the lines to be parallel, in square millimetres:
/// FreeCAD 1.1.3's, `Precision::Intersection()` on the same product in its dimension tool
/// (`calculateAngle`, CommandConstraints.cpp, at the clone's `876271d660`), which then
/// writes the distance SD4 takes. Lines a relation holds parallel are solved so.
pub const PARALLEL: f64 = 1e-9;

/// How nearly two points' y (or x) must agree for them to be level (or plumb), in
/// millimetres: FreeCAD's `Precision::Confusion()`, with which its tool gives such points
/// their horizontal (or vertical) distance wherever the pointer is (`76a84f63ab`).
pub const LEVEL: f64 = 1e-7;

/// How much of a refused number's text a message repeats, in characters.
const SHOWN: usize = 20;

/// What Smart Dimension takes: the pointer's events in the sketch's plane, a right-click,
/// and the Modify box's keys and text.
#[derive(Debug, Clone, PartialEq)]
pub enum DimensionEvent {
    Press(Xy),
    Move(Xy),
    Release(Xy),
    /// A right-click: locks the kind the preview shows.
    RightClick(Xy),
    /// Undoes the last pick; with the Modify box open, skips it.
    Escape,
    /// With the Modify box open, places the dimension with its text's value.
    Enter,
    /// The Modify box's text, whole, as it now reads.
    Typed(String),
    /// The press in progress ended without a release (focus lost, a navigation tool taking
    /// the drag, the tab hidden): dropped as if it had never happened, by
    /// [`Event::Cancel`](super::Event::Cancel)'s rule. What the press changed goes back to
    /// what it was before it (that a press is down, and the pointer, with what a pick there
    /// was allowed): the picks, the lock, and the Modify box, which a press doesn't change,
    /// stay. The press in progress is the first since the last event that wasn't a press or a
    /// move. Otherwise it's what [`settle`](SmartDimension::settle) is: the read is taken, as
    /// with every event, so the last placement's offer (SD7) and whether it's settled are
    /// what that read makes them. It adds nothing, and leaves nothing (`left` false). With no
    /// press in progress, it changes nothing a read doesn't.
    Cancel,
}

/// What the viewport draws for Smart Dimension.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DimensionPreview {
    /// Where the pointer is: where the dimension's text goes.
    pub pointer: Option<Xy>,
    /// What's picked, in the order picked.
    pub picks: Vec<Reference>,
    /// What a click here would pick.
    pub hover: Option<Reference>,
    /// The dimension a click here would place (or the Modify box's), as its form, with its
    /// measured value.
    pub dimension: Option<Form>,
    /// Whether a right-click has locked its kind.
    pub locked: bool,
    /// Why nothing is offered here, for what's picked.
    pub unavailable: Option<Message>,
    /// The Modify box's text, while it's open.
    pub modify: Option<String>,
}

/// A dimension placed, or its value edited, once the core answered the change: the sketch,
/// the constraint's ID, the revision the change made, the revision of the read it was made
/// on, and the change, with what [`offer`]'s rule reads of that read ([`PlacementKind`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub sketch: FeatureId,
    pub constraint: ElementId,
    pub revision: Revision,
    /// The revision of the read it was made on.
    pub read: Revision,
    pub kind: PlacementKind,
}

/// Which change a [`Placement`] is, with what [`offer`] reads of the read it was made on:
/// whether it was a refusal the prompt is for (over defined or no solution, its solve
/// refused), and, by the change, its freedoms or its constraints in conflict. Each is made
/// from that read's states by the core's own constructor, [`add_on`](Self::add_on) or
/// [`edit_on`](Self::edit_on), for Smart Dimension's adds and the app's edits alike.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementKind {
    /// The dimension added (`sketch_add`, as Smart Dimension places it), on a read with
    /// `dofs` degrees of freedom, where they count its constraints ([`freedoms`]). A driving
    /// dimension adds an equation, so one that leaves them where they were (or higher) is
    /// dependent, and offered.
    Add {
        before_prompted_refusal: bool,
        dofs: Option<i32>,
    },
    /// The dimension's value edited (`set_field` of its `value`), on a read that listed the
    /// constraints `before_conflicting` in conflict. An edit changes a value and no row, so
    /// it's offered where it newly sets a constraint in conflict, or newly has the solve
    /// refused (or, ending its group's conflict, uncovers one decision 5 hadn't judged;
    /// [`offer`]).
    Edit {
        before_prompted_refusal: bool,
        before_conflicting: BTreeSet<ElementId>,
    },
}

impl PlacementKind {
    /// A dimension added on a read in `states`: whether they're a refusal the prompt is for,
    /// and their freedoms where they count the constraints.
    pub fn add_on(states: &SketchStates) -> Self {
        PlacementKind::Add {
            before_prompted_refusal: prompted_refusal(states),
            dofs: freedoms(states),
        }
    }

    /// A dimension's value edited on a read in `states`: whether they're a refusal the
    /// prompt is for, and the constraints they list in conflict.
    pub fn edit_on(states: &SketchStates) -> Self {
        PlacementKind::Edit {
            before_prompted_refusal: prompted_refusal(states),
            before_conflicting: conflicting(states),
        }
    }

    /// Whether the read it was made on was a refusal the prompt is for.
    fn before_prompted_refusal(&self) -> bool {
        match self {
            PlacementKind::Add {
                before_prompted_refusal,
                ..
            }
            | PlacementKind::Edit {
                before_prompted_refusal,
                ..
            } => *before_prompted_refusal,
        }
    }
}

/// Smart Dimension, between events. Not `Clone`, as a sketch tool isn't.
#[derive(Debug)]
pub struct SmartDimension {
    adds: Adds,
    picks: Vec<Reference>,
    lock: Option<Measure>,
    pressed: bool,
    pointer: Option<PointerAt>,
    modify: Option<Modify>,
    placed: Option<Placed>,
    preview: DimensionPreview,
    /// What the press in progress changed, as it was before it, for
    /// [`DimensionEvent::Cancel`] to put back: none with no press in progress.
    before_press: Option<BeforePress>,
}

/// Smart Dimension before a press: whether a press was down, and the pointer.
#[derive(Debug, Clone, Copy)]
struct BeforePress {
    pressed: bool,
    pointer: Option<PointerAt>,
}

/// The pointer, as its last event gave it: where it is, and what the viewport allowed a pick
/// there ([`Context::tolerance`], [`Context::axes`]). Kept together, so whatever works the
/// hover out with no pointer event (a read, a key, a press cancelled) does it as that event
/// did: only the viewport knows how near the pointer things are drawn, and only with the
/// pointer (#508).
#[derive(Debug, Clone, Copy)]
struct PointerAt {
    at: Xy,
    tolerance: f64,
    axes: Axes,
}

/// The Modify box, open.
#[derive(Debug, Clone)]
struct Modify {
    /// The kind it measures, held while it's open.
    measure: Measure,
    /// Whether the person locked it: then a centreline's side doesn't govern it.
    locked: bool,
    /// Where it was placed.
    at: Xy,
    /// How many picks it measures.
    picks: usize,
    /// The dimension, measured on the newest read.
    form: Form,
    text: String,
    /// Whether the person has typed in it: then a newer read's value doesn't replace its
    /// text.
    touched: bool,
    /// The ID its add gives the dimension, drawn when its text is first read and kept while
    /// it's open (a refusal of its text names `constraints.<id>.value`), drawn again only if
    /// a newer read holds it.
    id: Option<ElementId>,
}

/// The last dimension placed: its add's token, its constraint, the revision the add made
/// once answered, the read it was placed on (its revision, and what [`offer`] reads of it,
/// [`PlacementKind::add_on`]'s), and whether its offer is settled (a read of its revision
/// has come with none) or open.
#[derive(Debug, Clone)]
struct Placed {
    token: AddToken,
    constraint: ElementId,
    revision: Option<Revision>,
    read: Revision,
    kind: PlacementKind,
    /// Its read has come with no offer: another dimension may be placed.
    settled: bool,
    /// Its read has come with an offer, which holds the tool until it's released.
    offer: Option<Offer>,
}

impl Placed {
    /// As the app reads it, in `sketch`, once its add is answered.
    fn placement(&self, sketch: &FeatureId) -> Option<Placement> {
        Some(Placement {
            sketch: sketch.clone(),
            constraint: self.constraint.clone(),
            revision: self.revision?,
            read: self.read,
            kind: self.kind.clone(),
        })
    }
}

/// An ID source for a step that places nothing ([`SmartDimension::settle`]).
struct NoIds;

impl NewIds for NoIds {
    fn next(&mut self, _: &dyn Fn(&ElementId) -> bool) -> Result<ElementId, Error> {
        Err(Error::bug(
            "Smart Dimension asked for an ID while settling a read",
        ))
    }
}

/// Which dimension of those a pick offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Measure {
    Length,
    Radius,
    Diameter,
    Distance,
    DistanceX,
    DistanceY,
    PointLine,
    /// The quadrant about the lines' meeting the pointer is in ([`Quadrant`]).
    Angle(Quadrant),
}

/// Of the four rays from where two lines meet, each line's along-ray (leaving the end
/// nearer the meeting) and its opposite, the quadrant a dimension's arc is in, taking the
/// along-rays in counter-clockwise order, `r1` then `r2` (Fable's chain-angle decision, §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quadrant {
    /// Between the along-rays, `r1` to `r2`: the angle θ between them.
    Between,
    /// From `r2` to −`r1`: 180 − θ.
    After,
    /// From −`r1` to −`r2`, opposite: the reflex, 360 − θ, from `r2` round to `r1`.
    Opposite,
    /// From −`r2` to `r1`: 180 − θ.
    Before,
}

/// A picked thing, as the read has it.
#[derive(Debug, Clone)]
enum Item {
    /// A point, or the origin.
    Point(Reference, Xy),
    /// A line, or an axis: where it starts and ends (an axis's a unit from the origin), its
    /// direction (to less from; an axis's unit), its `from` point (none for an axis, which is
    /// infinite), and whether it's a centreline (construction, or an axis).
    Line {
        reference: Reference,
        at: Xy,
        end: Xy,
        direction: Xy,
        from: Option<ElementId>,
        /// Its `to` point (none for an axis).
        to: Option<ElementId>,
        centreline: bool,
    },
    /// A circle or an arc: its centre point and where it is, and its radius.
    Round {
        curve: ElementId,
        arc: bool,
        centre: ElementId,
        centre_at: Xy,
        radius: f64,
    },
}

impl Item {
    fn of(view: &View<'_>, reference: &Reference) -> Option<Item> {
        let id = match reference {
            Reference::Origin => return Some(Item::Point(Reference::Origin, [0.0, 0.0])),
            Reference::XAxis | Reference::YAxis => {
                let direction = if *reference == Reference::XAxis {
                    [1.0, 0.0]
                } else {
                    [0.0, 1.0]
                };
                return Some(Item::Line {
                    reference: reference.clone(),
                    at: [0.0, 0.0],
                    end: direction,
                    direction,
                    from: None,
                    to: None,
                    centreline: true,
                });
            }
            Reference::Element(id) => id,
        };
        if let Some(at) = view.point(id) {
            return Some(Item::Point(reference.clone(), at));
        }
        let sketch = &view.sketch;
        match view.geo(reference)? {
            Geo::Line { from, to } => {
                let line = sketch.lines.iter().find(|l| &l.id == id)?;
                Some(Item::Line {
                    reference: reference.clone(),
                    at: from,
                    end: to,
                    direction: sub(to, from),
                    from: Some(line.from.clone()),
                    to: Some(line.to.clone()),
                    centreline: line.construction,
                })
            }
            Geo::Circle { center, radius } => {
                let circle = sketch.circles.iter().find(|c| &c.id == id)?;
                Some(Item::Round {
                    curve: id.clone(),
                    arc: false,
                    centre: circle.center.clone(),
                    centre_at: center,
                    radius,
                })
            }
            Geo::Arc { center, radius, .. } => {
                let arc = sketch.arcs.iter().find(|a| &a.id == id)?;
                Some(Item::Round {
                    curve: id.clone(),
                    arc: true,
                    centre: arc.center.clone(),
                    centre_at: center,
                    radius,
                })
            }
        }
    }

    /// As a second pick sees it: a circle or an arc as its centre (to a centre by default).
    fn centred(self) -> Item {
        match self {
            Item::Round {
                centre, centre_at, ..
            } => Item::Point(Reference::Element(centre), centre_at),
            other => other,
        }
    }

    fn is_centreline(&self) -> bool {
        matches!(
            self,
            Item::Line {
                centreline: true,
                ..
            }
        )
    }
}

/// A dimension offered: which, and its form with the measured value.
struct Offered {
    measure: Measure,
    form: Form,
}

/// Why no dimension is offered: something to say, or nothing (too little picked).
type NotOffered = Option<Message>;

impl Default for SmartDimension {
    fn default() -> Self {
        SmartDimension::new()
    }
}

impl SmartDimension {
    pub fn new() -> Self {
        SmartDimension {
            adds: Adds::new(),
            picks: Vec::new(),
            lock: None,
            pressed: false,
            pointer: None,
            modify: None,
            placed: None,
            preview: DimensionPreview::default(),
            before_press: None,
        }
    }

    /// What to draw now.
    pub fn preview(&self) -> &DimensionPreview {
        &self.preview
    }

    /// The Modify box's text, if it's open and the person has typed in it.
    pub fn typed(&self) -> Option<&str> {
        let modify = self.modify.as_ref().filter(|modify| modify.touched)?;
        Some(&modify.text)
    }

    /// Whether something is under way: a pick held, a press down, the Modify box open, or a
    /// dimension placed that isn't settled: no read of its add's revision yet, or an offer
    /// open ([`open_offer`](Self::open_offer)). While that lasts no other dimension is
    /// placed: the offer is modal, as SolidWorks' prompt is, so each dimension's offer is
    /// judged against the read it was placed on, and each is answered before the next.
    pub fn busy(&self) -> bool {
        !self.picks.is_empty()
            || self.pressed
            || self.modify.is_some()
            || self.placed.as_ref().is_some_and(|p| !p.settled)
    }

    /// The core took the add `token` names, at `revision`.
    pub fn added(&mut self, token: AddToken, revision: Revision) {
        self.adds.added(token, revision);
        if let Some(placed) = &mut self.placed
            && placed.token == token
        {
            placed.revision = Some(revision);
        }
    }

    /// The core refused the add `token` names: it's forgotten.
    pub fn refused(&mut self, token: AddToken) {
        self.adds.refused(token);
        if self.placed.as_ref().is_some_and(|p| p.token == token) {
            self.placed = None;
        }
    }

    /// Forgets every add no read has shown, the last placement, and what's under way, as
    /// [`SketchTool::forget_pending`](super::SketchTool::forget_pending) does.
    pub fn forget_pending(&mut self) {
        self.adds.clear();
        self.placed = None;
        self.restart();
    }

    /// The person has answered the last placement's offer (the app calls this once Driven's
    /// or Cancel's request is sent, or on Leave), or the app dismisses it: it's forgotten,
    /// and the next dimension may be placed.
    pub fn dismiss_offer(&mut self) {
        self.placed = None;
    }

    /// The offer open for the last dimension placed (SD7), which the app shows and which
    /// holds the tool: one state for both. Made when the tool is given the read of the
    /// revision the add made, if [`offer`] gives one there. Released by
    /// [`dismiss_offer`](Self::dismiss_offer), by [`refused`](Self::refused) or
    /// [`forget_pending`](Self::forget_pending), by a context of another sketch, and by any
    /// read past the add's revision: the moment has passed, as such a read can't open one.
    /// Its requests are made against the add's revision, so once the session has moved on
    /// the core would refuse Driven and Cancel as a conflict, and Cancel sent again at the
    /// newer revision would undo whatever came since. A sketch still over defined shows so
    /// in its state.
    pub fn open_offer(&self) -> Option<&Offer> {
        self.placed.as_ref()?.offer.as_ref()
    }

    /// The last dimension placed, once the core has answered its add: for [`offer`].
    pub fn placement(&self) -> Option<Placement> {
        self.placed.as_ref()?.placement(self.adds.sketch()?)
    }

    /// The tool afresh: nothing picked, no box, no lock, no press to cancel.
    fn restart(&mut self) {
        self.picks.clear();
        self.lock = None;
        self.pressed = false;
        self.modify = None;
        self.before_press = None;
    }

    /// `event` against `context`, the sketch's states its read's ([`Context::states`]): what
    /// it added, said, or ended; the preview updated.
    pub fn handle(
        &mut self,
        context: &Context<'_>,
        ids: &mut dyn NewIds,
        event: DimensionEvent,
    ) -> Outcome {
        self.step(context, ids, Some(event))
    }

    /// A newer read, given with no event: what [`handle`](Self::handle) does with each
    /// read, so the app calls it as each read comes and the tool settles the last
    /// placement's offer (and [`busy`](Self::busy)) and measures its open box again without
    /// waiting for the pointer. What it says is the box's closing, if the read closes it.
    pub fn settle(&mut self, context: &Context<'_>) -> Outcome {
        self.step(context, &mut NoIds, None)
    }

    fn step(
        &mut self,
        context: &Context<'_>,
        ids: &mut dyn NewIds,
        event: Option<DimensionEvent>,
    ) -> Outcome {
        let _span = tracing::debug_span!("smart_dimension").entered();
        let states = context.states;
        if let Some(
            DimensionEvent::Press(at)
            | DimensionEvent::Move(at)
            | DimensionEvent::Release(at)
            | DimensionEvent::RightClick(at),
        ) = event
            && !geometry::finite(at)
        {
            return Outcome::said(Message::NotFinite);
        }
        if self.adds.settle(context) {
            self.placed = None;
            self.restart();
        }
        // An open offer is past its moment once a later read comes: its requests are against
        // the add's revision.
        if self.placed.as_ref().is_some_and(|p| {
            p.offer.is_some() && p.revision.is_some_and(|made| context.revision > made)
        }) {
            self.placed = None;
        }
        if let Some(placed) = &mut self.placed
            && placed.offer.is_none()
            && let Some(made) = placed.revision
            && context.revision >= made
        {
            // The add's own read decides whether an offer holds the tool; a later one, which
            // can't offer (the moment's past), settles it.
            let offer = if context.revision == made {
                placed.placement(context.sketch_id).and_then(|placement| {
                    offer_of(
                        context.sketch_id,
                        context.sketch,
                        states,
                        context.expressions,
                        made,
                        &placement,
                    )
                })
            } else {
                None
            };
            placed.settled = offer.is_none();
            placed.offer = offer;
        }
        let pending = self.adds.members();
        let view = View::of(context.sketch, &pending);
        let closed = self.revalidate(&view);
        let event = match event {
            Some(DimensionEvent::Cancel) => {
                if let Some(before) = self.before_press.take() {
                    self.pressed = before.pressed;
                    self.pointer = before.pointer;
                }
                // The rest is the read's, as `settle` takes it.
                None
            }
            Some(DimensionEvent::Press(_)) => {
                if self.before_press.is_none() {
                    self.before_press = Some(BeforePress {
                        pressed: self.pressed,
                        pointer: self.pointer,
                    });
                }
                event
            }
            Some(DimensionEvent::Move(_)) | None => event,
            Some(
                DimensionEvent::Release(_)
                | DimensionEvent::RightClick(_)
                | DimensionEvent::Escape
                | DimensionEvent::Enter
                | DimensionEvent::Typed(_),
            ) => {
                self.before_press = None;
                event
            }
        };
        if let Some(
            DimensionEvent::Press(at)
            | DimensionEvent::Move(at)
            | DimensionEvent::Release(at)
            | DimensionEvent::RightClick(at),
        ) = event
        {
            self.pointer = Some(PointerAt {
                at,
                tolerance: context.tolerance,
                axes: context.axes,
            });
        }
        let Some(event) = event else {
            self.preview = self.drawn(&view);
            return Outcome {
                message: closed,
                ..Outcome::default()
            };
        };
        let mut outcome = match event {
            DimensionEvent::Typed(text) => {
                if let Some(modify) = &mut self.modify {
                    modify.text = text;
                    modify.touched = true;
                }
                Outcome::default()
            }
            DimensionEvent::Enter => match self.modify.take() {
                Some(mut modify) => {
                    let placed = modify_id(&mut modify, &view, ids)
                        .and_then(|id| {
                            let (form, expression) =
                                typed(context, &id, &modify.form, &modify.text)?;
                            Ok((id, form, expression))
                        })
                        .and_then(|(id, form, expression)| {
                            self.place(&view, id, form, expression, context.revision, states)
                        });
                    placed.unwrap_or_else(|message| {
                        self.modify = Some(modify);
                        Outcome::said(message)
                    })
                }
                None => Outcome::default(),
            },
            DimensionEvent::Escape => match self.modify.take() {
                Some(mut modify) => modify_id(&mut modify, &view, ids)
                    .and_then(|id| {
                        self.place(&view, id, modify.form, None, context.revision, states)
                    })
                    .unwrap_or_else(Outcome::said),
                None if self.picks.pop().is_some() => {
                    self.lock = None;
                    self.pressed = false;
                    Outcome::default()
                }
                None => {
                    self.restart();
                    Outcome::left()
                }
            },
            // Taken above, as no event.
            DimensionEvent::Cancel => Outcome::default(),
            _ if self.modify.is_some() => Outcome::default(),
            DimensionEvent::Press(_) => {
                self.pressed = true;
                Outcome::default()
            }
            DimensionEvent::Move(_) => Outcome::default(),
            DimensionEvent::Release(at) if self.pressed => {
                self.pressed = false;
                self.click(&view, context.tolerance, context.axes, at)
            }
            DimensionEvent::Release(_) => Outcome::default(),
            DimensionEvent::RightClick(at) => {
                if let Ok(offered) = offered(&view, &self.picks, at, None, false) {
                    self.lock = Some(offered.measure);
                }
                Outcome::default()
            }
        };
        if outcome.message.is_none() {
            outcome.message = closed;
        }
        self.preview = self.drawn(&view);
        outcome
    }

    /// The picks and the box against `view`, a newer read: a pick it no longer has dropped
    /// (and the lock with it); the box's dimension measured again, its kind held, an
    /// untouched box's text with it, a typed one's kept. The box closes, saying why, if the
    /// read leaves it no dimension, or one of another kind (a pick dropped, lines made
    /// parallel), which a value typed for the first mustn't be carried onto.
    fn revalidate(&mut self, view: &View<'_>) -> Option<Message> {
        let before = self.picks.len();
        self.picks.retain(|r| Item::of(view, r).is_some());
        if self.picks.len() != before {
            self.lock = None;
        }
        let modify = self.modify.as_mut()?;
        if self.picks.len() != modify.picks {
            self.modify = None;
            return Some(Message::DimensionChanged);
        }
        match offered(
            view,
            &self.picks,
            modify.at,
            Some(modify.measure),
            modify.locked,
        ) {
            Ok(offered)
                if std::mem::discriminant(&offered.measure)
                    != std::mem::discriminant(&modify.measure) =>
            {
                self.modify = None;
                Some(Message::DimensionChanged)
            }
            Ok(offered) => {
                modify.measure = offered.measure;
                modify.form = offered.form;
                if !modify.touched {
                    modify.text = value_text(&modify.form).unwrap_or_default();
                }
                None
            }
            Err(said) => {
                self.modify = None;
                said
            }
        }
    }

    /// A click at `at`: a pick within `tolerance` of what `axes` allows ([`pick_in`]), while
    /// fewer than two are picked and it's on something not picked; else the dimension
    /// placed, its Modify box opened, unless the last placement's offer isn't settled (the
    /// offer is modal).
    fn click(&mut self, view: &View<'_>, tolerance: f64, axes: Axes, at: Xy) -> Outcome {
        if self.picks.len() < 2
            && let Some(hit) = pick_in(view, tolerance, at, axes)
            && !self.picks.contains(&hit)
        {
            self.picks.push(hit);
            self.lock = None;
            return Outcome::default();
        }
        let locked = self.lock == Some(Measure::PointLine);
        match offered(view, &self.picks, at, self.lock, locked) {
            Ok(_) if self.placed.as_ref().is_some_and(|p| p.offer.is_some()) => {
                Outcome::said(Message::OfferOpen)
            }
            Ok(_) if self.placed.as_ref().is_some_and(|p| !p.settled) => {
                Outcome::said(Message::Solving)
            }
            Ok(offered) => {
                self.modify = Some(Modify {
                    measure: offered.measure,
                    locked,
                    at,
                    picks: self.picks.len(),
                    text: value_text(&offered.form).unwrap_or_default(),
                    form: offered.form,
                    touched: false,
                    id: None,
                });
                Outcome::default()
            }
            Err(Some(message)) => Outcome::said(message),
            Err(None) => Outcome::default(),
        }
    }

    /// `form` added as a new constraint, unless the gate, given the sketch with it, refuses
    /// the constraint itself (its value out of range, its `side`, what it names): the add,
    /// its token, and the tool afresh for the next dimension, a centreline it measured from
    /// kept picked; else the gate's words. A problem the gate finds elsewhere (a limit,
    /// another member) is the core's to answer, so the add is made and its refusal comes
    /// back ([`refused`](Self::refused)). `read` is the revision of the read it's placed on,
    /// and `states` that read's.
    fn place(
        &mut self,
        view: &View<'_>,
        id: ElementId,
        form: Form,
        expression: Option<String>,
        read: Revision,
        states: &SketchStates,
    ) -> Result<Outcome, Message> {
        let members = Members {
            constraints: vec![SketchConstraint {
                id: id.clone(),
                form,
            }],
            ..Members::default()
        };
        let constraint = &members.constraints[0];
        if let Err(refused) = sketch_edit::add(&view.sketch, &members) {
            let own = format!("constraints.{id}");
            let about = |e: &Error| {
                e.parameter()
                    .is_some_and(|p| p == own || p.starts_with(&format!("{own}.")))
            };
            if let Some(error) = refused.errors.into_iter().find(about) {
                return Err(Message::ValueRefused(error));
            }
        }
        // The help's centreline dimensions: "Select other lines or points in the sketch to
        // create additional dimensions."
        let kept = match &constraint.form {
            Form::PointLineDistance { .. } => self
                .picks
                .iter()
                .find(|r| Item::of(view, r).is_some_and(|i| i.is_centreline()))
                .cloned(),
            _ => None,
        };
        let token = self.adds.issue(&members);
        self.placed = Some(Placed {
            token,
            constraint: id.clone(),
            revision: None,
            read,
            kind: PlacementKind::add_on(states),
            settled: false,
            offer: None,
        });
        self.restart();
        self.picks.extend(kept);
        Ok(Outcome {
            add: Some(members),
            expressions: expression.into_iter().map(|e| (id.clone(), e)).collect(),
            token: Some(token),
            ..Outcome::default()
        })
    }

    /// The preview, at the pointer, with what a click there would pick by what the viewport
    /// allowed it there ([`PointerAt`], [`pick_in`]).
    fn drawn(&self, view: &View<'_>) -> DimensionPreview {
        let mut preview = DimensionPreview {
            pointer: self.pointer.map(|pointer| pointer.at),
            picks: self.picks.clone(),
            locked: self.lock.is_some(),
            ..DimensionPreview::default()
        };
        if let Some(modify) = &self.modify {
            preview.dimension = Some(modify.form.clone());
            preview.modify = Some(modify.text.clone());
            return preview;
        }
        let Some(PointerAt {
            at,
            tolerance,
            axes,
        }) = self.pointer
        else {
            return preview;
        };
        if self.picks.len() < 2 {
            preview.hover = pick_in(view, tolerance, at, axes).filter(|r| !self.picks.contains(r));
        }
        let locked = self.lock == Some(Measure::PointLine);
        match offered(view, &self.picks, at, self.lock, locked) {
            Ok(offered) => preview.dimension = Some(offered.form),
            Err(message) => preview.unavailable = message,
        }
        preview
    }
}

/// A dimension's value as the document writes it, and the Modify box shows it: none for a
/// form with none.
fn value_text(form: &Form) -> Option<String> {
    match form {
        Form::Angle { value, .. } => Some(value.to_string()),
        Form::Length { value, .. }
        | Form::Distance { value, .. }
        | Form::DistanceX { value, .. }
        | Form::DistanceY { value, .. }
        | Form::PointLineDistance { value, .. }
        | Form::Radius { value, .. }
        | Form::Diameter { value, .. } => Some(value.to_string()),
        _ => None,
    }
}

/// The dimension `picks` offer with the pointer at `at`, `lock` the kind locked, if any and
/// if it's one of theirs; or why none. `held`: a lock holds a distance across a centreline
/// too, the pointer then moving only the dimension.
fn offered(
    view: &View<'_>,
    picks: &[Reference],
    at: Xy,
    lock: Option<Measure>,
    held: bool,
) -> Result<Offered, NotOffered> {
    let items: Vec<Item> = picks.iter().filter_map(|r| Item::of(view, r)).collect();
    match items.as_slice() {
        [one] => single(one),
        [first, second] => {
            let (first, second) = (first.clone().centred(), second.clone().centred());
            if picks.iter().all(|r| r.element().is_none()) {
                return Err(Some(Message::FixedOnly));
            }
            let side_at = (!held).then_some(at);
            match (&first, &second) {
                (Item::Point(..), Item::Point(..)) => points(&first, &second, at, lock),
                (Item::Point(..), Item::Line { .. }) => point_line(&first, &second, side_at),
                (Item::Line { .. }, Item::Point(..)) => point_line(&second, &first, side_at),
                (Item::Line { .. }, Item::Line { .. }) => {
                    let tied = tied(view, &first, &second);
                    lines(&first, &second, at, side_at, lock, tied)
                }
                _ => Err(None),
            }
        }
        _ => Err(None),
    }
}

/// One pick: a line's length, a circle's diameter, an arc's radius (SD1, SD8); nothing for
/// a point or an axis.
fn single(item: &Item) -> Result<Offered, NotOffered> {
    let element = |r: &Reference| r.element().is_some();
    match item {
        Item::Line {
            reference,
            direction,
            ..
        } if element(reference) => Ok(Offered {
            measure: Measure::Length,
            form: Form::Length {
                line: reference.clone(),
                value: rounded(length(*direction))?,
                driving: true,
            },
        }),
        Item::Round {
            curve, arc, radius, ..
        } => {
            let curve = Reference::Element(curve.clone());
            Ok(if *arc {
                Offered {
                    measure: Measure::Radius,
                    form: Form::Radius {
                        curve,
                        value: rounded(*radius)?,
                        driving: true,
                    },
                }
            } else {
                Offered {
                    measure: Measure::Diameter,
                    form: Form::Diameter {
                        curve,
                        value: rounded(2.0 * *radius)?,
                        driving: true,
                    },
                }
            })
        }
        _ => Err(None),
    }
}

/// Two points: the locked kind; else level within [`LEVEL`], `distance_x`, plumb within it,
/// `distance_y` (FreeCAD's `76a84f63ab`, level first); else `distance_x` with the pointer
/// above or below the box they span, `distance_y` with it left or right of it, `distance`
/// elsewhere. `distance_x` and `distance_y` with `a` the point to the left (below), so the
/// value starts positive, the order picked where they're level with each other; `distance`
/// in the order picked, refused where the two are at one place (no direction to hold them
/// apart in).
fn points(
    first: &Item,
    second: &Item,
    at: Xy,
    lock: Option<Measure>,
) -> Result<Offered, NotOffered> {
    let (Item::Point(a, p), Item::Point(b, q)) = (first, second) else {
        return Err(None);
    };
    let within = |v: f64, i: usize| p[i].min(q[i]) <= v && v <= p[i].max(q[i]);
    let measure = match lock {
        Some(m @ (Measure::Distance | Measure::DistanceX | Measure::DistanceY)) => m,
        _ if (p[1] - q[1]).abs() < LEVEL => Measure::DistanceX,
        _ if (p[0] - q[0]).abs() < LEVEL => Measure::DistanceY,
        _ if within(at[0], 0) && !within(at[1], 1) => Measure::DistanceX,
        _ if within(at[1], 1) && !within(at[0], 0) => Measure::DistanceY,
        _ => Measure::Distance,
    };
    let form = match measure {
        Measure::DistanceX => distance_along(DistanceAxis::X, (a, *p), (b, *q)).map_err(Some)?,
        Measure::DistanceY => distance_along(DistanceAxis::Y, (a, *p), (b, *q)).map_err(Some)?,
        _ => {
            let value = rounded(distance(*p, *q))?;
            if value.nm() == 0 {
                return Err(Some(Message::NoDistance));
            }
            Form::Distance {
                a: a.clone(),
                b: b.clone(),
                value,
                driving: true,
            }
        }
    };
    Ok(Offered { measure, form })
}

/// Which of the sketch's axes a dimension of two points runs along ([`distance_along`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DistanceAxis {
    /// `distance_x`.
    X,
    /// `distance_y`.
    Y,
}

/// The driving dimension of two points along an axis, `first` and `second` each a point and
/// where it is, as Smart Dimension writes `distance_x` and `distance_y`, and Fix each
/// point's two from the origin (the constraint tools' C2): the difference rounded to the
/// nanometre (SD2), `a` the point to the left (below), so the value is never negative,
/// `first` where they're level (plumb) at the nanometre. Ordered by the rounded difference,
/// so a point a fraction of a nanometre either side of level is written the one way (Fix of
/// it again is C6's repeat). One writer, so the two tools can't spell one dimension two
/// ways.
pub(super) fn distance_along(
    axis: DistanceAxis,
    first: (&Reference, Xy),
    second: (&Reference, Xy),
) -> Result<Form, Message> {
    let ((a, p), (b, q)) = (first, second);
    let i = match axis {
        DistanceAxis::X => 0,
        DistanceAxis::Y => 1,
    };
    let signed = Length::rounded(q[i] - p[i]).ok_or(Message::TooFar)?;
    let value = signed
        .nm()
        .checked_abs()
        .map(Length::from_nm)
        .ok_or(Message::TooFar)?;
    let (a, b) = if signed.nm() < 0 {
        (b.clone(), a.clone())
    } else {
        (a.clone(), b.clone())
    };
    Ok(match axis {
        DistanceAxis::X => Form::DistanceX {
            a,
            b,
            value,
            driving: true,
        },
        DistanceAxis::Y => Form::DistanceY {
            a,
            b,
            value,
            driving: true,
        },
    })
}

/// Where a point lies off a line, as Smart Dimension measures a `point_line_distance`: the
/// line's unit direction, the point's signed distance off it (to its left, facing along it,
/// positive), that distance rounded to the nanometre, and the side it's on.
pub(super) struct Off {
    pub(super) along: Xy,
    pub(super) off: f64,
    pub(super) distance: Length,
    pub(super) side: LineSide,
}

/// Why a point has no side of a line ([`off_line`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NotOff {
    /// The line has no direction: no length.
    NoDirection,
    /// The point is on the line at the nanometre.
    OnIt,
    /// The distance is past what a length holds.
    TooFar,
}

/// Where `point` lies off the line through `start` along `direction` ([`Off`]): refused
/// where the line has no length, or the point is on it at the nanometre (no side to hold it
/// on), as Smart Dimension refuses a distance of a point on its line. The constraint tools'
/// Tangent reads a round's side of a line the same way.
pub(super) fn off_line(start: Xy, direction: Xy, point: Xy) -> Result<Off, NotOff> {
    let along = unit(direction).ok_or(NotOff::NoDirection)?;
    let off = cross(along, sub(point, start));
    let distance = Length::rounded(off.abs()).ok_or(NotOff::TooFar)?;
    if distance.nm() == 0 {
        return Err(NotOff::OnIt);
    }
    let side = if off > 0.0 {
        LineSide::Left
    } else {
        LineSide::Right
    };
    Ok(Off {
        along,
        off,
        distance,
        side,
    })
}

/// Whether the pointer `at` is across `line` from `off`, a signed distance from it (to its
/// left, facing along it, positive): their signs compared, never their product, which
/// underflows to 0 for a pointer a subnormal distance from the line and a point a
/// nanometre from it.
fn across(line_at: Xy, along: Xy, off: f64, at: Xy) -> bool {
    let side = cross(along, sub(at, line_at));
    (side < 0.0 && off > 0.0) || (side > 0.0 && off < 0.0)
}

/// A point and a line: `point_line_distance`, the side the point is on as drawn; refused
/// for a point on the line (at the nanometre: no side to hold it on). With the pointer `at`
/// across a centreline from the point, a diameter, which isn't offered (SD3); `at` none
/// where the side doesn't govern (a lock, or SD4's lines, which check their own).
fn point_line(point: &Item, line: &Item, at: Option<Xy>) -> Result<Offered, NotOffered> {
    let (
        Item::Point(p_ref, p),
        Item::Line {
            reference,
            at: start,
            direction,
            centreline,
            ..
        },
    ) = (point, line)
    else {
        return Err(None);
    };
    let Off {
        along,
        off,
        distance: value,
        side,
    } = off_line(*start, *direction, *p).map_err(|not| match not {
        NotOff::NoDirection => None,
        NotOff::OnIt => Some(Message::NoDistance),
        NotOff::TooFar => Some(Message::TooFar),
    })?;
    if let Some(at) = at
        && *centreline
        && across(*start, along, off, at)
    {
        return Err(Some(Message::AcrossCentreline));
    }
    Ok(Offered {
        measure: Measure::PointLine,
        form: Form::PointLineDistance {
            point: p_ref.clone(),
            line: reference.clone(),
            value,
            side,
            driving: true,
        },
    })
}

/// Whether the place `over / under` along `line`, from its start (0) to its end (1), is
/// strictly inside it, as the two crosses stand, with no division and without tolerance
/// (Main's decision: 1 nm inside an end crosses, 1 nm outside doesn't). Never for an axis,
/// which runs through every vertex.
fn inside(line: &Item, over: f64, under: f64) -> bool {
    let Item::Line { from, .. } = line else {
        return false;
    };
    from.is_some() && over != 0.0 && (over > 0.0) == (under > 0.0) && over.abs() < under.abs()
}

/// Whether the sketch ties two lines where they meet (Main's ruling, structure before
/// geometry): an end of one is held on the other by `on` or `midpoint`, as a snap or the
/// line tool leaves it, or by a `symmetric` of the other's two ends about it (its middle,
/// as `midpoint` holds it). Such lines never cross, whatever their coordinates' last bits
/// say. A hold counts as the document writes it, met by the coordinates or not: structure
/// first.
/// An end that's a point of the other line is tied too, but needs no look at the document:
/// a point has one pair of coordinates, so the lines meet exactly there, at a shared end,
/// which [`lines`] finds without arithmetic and never counts as crossing.
fn tied(view: &View<'_>, first: &Item, second: &Item) -> bool {
    let line = |item: &Item| match item {
        Item::Line {
            reference,
            from,
            to,
            ..
        } => Some((reference.clone(), [from.clone(), to.clone()])),
        _ => None,
    };
    let (Some((a, a_ends)), Some((b, b_ends))) = (line(first), line(second)) else {
        return false;
    };
    let ends = |e: &[Option<ElementId>; 2]| e.iter().flatten().cloned().collect::<Vec<_>>();
    let (a_ends, b_ends) = (ends(&a_ends), ends(&b_ends));
    // The end `end` held on the line `on`, whose ends are `on_ends`.
    let held = |end: &ElementId, on: &Reference, on_ends: &[ElementId]| {
        let end = Reference::Element(end.clone());
        let an_end = |r: &Reference| r.element().is_some_and(|id| on_ends.contains(id));
        view.sketch.constraints.iter().any(|c| match &c.form {
            Form::On { point, curve } => *point == end && curve == on,
            Form::Midpoint { point, line } => *point == end && line == on,
            // The gate refuses `a` and `b` the same, so two ends are the line's two.
            Form::Symmetric { a, b, about } => *about == end && an_end(a) && an_end(b),
            _ => false,
        })
    };
    a_ends.iter().any(|p| held(p, &b, &b_ends)) || b_ends.iter().any(|p| held(p, &a, &a_ends))
}

/// Two lines: parallel ([`PARALLEL`], FreeCAD's test), the second's `from` to the first
/// (SD4), or the first's `from` to an axis picked second, Silico's own choice (an axis has
/// no `from`); refused, as a point is, with the pointer `side_at` across a centreline from
/// the other line. Otherwise the angle, by the quadrant the pointer is in, or the one
/// locked (Fable's chain-angle decision, §3, superseding SD5):
/// - the vertex is where the lines meet: a point they share exactly, else their crossing;
/// - each line's along-ray leaves the end nearer the vertex (FreeCAD's `calculateAngle`:
///   its start where that's strictly nearer, else its end), an axis's along it;
/// - the along-rays in counter-clockwise order, `r1` then `r2`, θ the sweep between them:
///   between them, θ; opposite, the reflex 360 − θ, or θ where the lines cross (both
///   vertical sectors are drawn, Fable's §4): not `tied` ([`tied`]), and each strictly
///   inside the other; either quadrant beside, 180 − θ;
/// - written so the value is the sweep counter-clockwise from the first ray to the second,
///   `a` the first ray's line and `b` the second's, `reversed` where exactly one of the two
///   rays runs against its line (`b` taken the other way gives the same angle as `a`).
fn lines(
    first: &Item,
    second: &Item,
    at: Xy,
    side_at: Option<Xy>,
    lock: Option<Measure>,
    tied: bool,
) -> Result<Offered, NotOffered> {
    let (
        Item::Line {
            reference: ra,
            at: pa,
            end: ea,
            direction: da,
            from: fa,
            ..
        },
        Item::Line {
            reference: rb,
            at: pb,
            end: eb,
            direction: db,
            from: fb,
            ..
        },
    ) = (first, second)
    else {
        return Err(None);
    };
    let crossed = cross(*da, *db);
    if crossed.abs() < PARALLEL {
        // A centreline and a line on its other side: a diameter, not offered (SD3).
        let centreline = match (first.is_centreline(), second.is_centreline()) {
            (true, false) => Some((*pa, *da, *pb)),
            (false, true) => Some((*pb, *db, *pa)),
            _ => None,
        };
        if let (Some(at), Some((c_at, c_dir, other))) = (side_at, centreline)
            && let Some(along) = unit(c_dir)
            && across(c_at, along, cross(along, sub(other, c_at)), at)
        {
            return Err(Some(Message::AcrossCentreline));
        }
        // SD4: a point of one, the other's line; an axis has no `from`.
        let (from, at_from, line) = match (fb, fa) {
            (Some(from), _) => (from, *pb, first),
            (None, Some(from)) => (from, *pa, second),
            (None, None) => return Err(None),
        };
        let point = Item::Point(Reference::Element(from.clone()), at_from);
        return point_line(&point, line, None);
    }
    // The vertex: an end the two share exactly, else where the lines cross, pa + t·da.
    let shared = [*pa, *ea]
        .into_iter()
        .find(|p| fa.is_some() && fb.is_some() && (*p == *pb || *p == *eb));
    // Where the lines meet along each, pa + t·da and pb + s·db: t and s as the exact ratios
    // of their crosses to `crossed`.
    let between = sub(*pb, *pa);
    let (t_over, s_over) = (cross(between, *db), cross(between, *da));
    let t = t_over / crossed;
    let vertex = shared.unwrap_or([pa[0] + t * da[0], pa[1] + t * da[1]]);
    // Crossing: lines the sketch doesn't tie, the vertex strictly inside both segments (an
    // axis, or an end they share where they are, isn't).
    let crossing = !tied
        && shared.is_none()
        && inside(first, t_over, crossed)
        && inside(second, s_over, crossed);
    // Each along-ray's sign: +1 leaving `from` (strictly nearer the vertex), −1 leaving `to`;
    // an axis's runs along it.
    let sign = |from: &Option<ElementId>, start: Xy, end: Xy| {
        if from.is_none() || distance(vertex, start) < distance(vertex, end) {
            1.0
        } else {
            -1.0
        }
    };
    let (sa, sb) = (sign(fa, *pa, *ea), sign(fb, *pb, *eb));
    let (ray_a, ray_b) = (scale(*da, sa), scale(*db, sb));
    // The along-rays in counter-clockwise order: (line, ray's sign, ray).
    let (r1, r2) = if cross(ray_a, ray_b) > 0.0 {
        ((ra, sa, ray_a), (rb, sb, ray_b))
    } else {
        ((rb, sb, ray_b), (ra, sa, ray_a))
    };
    let from_r1 = |v: Xy| {
        let d = libm::atan2(cross(r1.2, v), dot(r1.2, v)).to_degrees();
        if d < 0.0 { d + 360.0 } else { d }
    };
    let theta = from_r1(r2.2);
    let quadrant = match lock {
        Some(Measure::Angle(quadrant)) => quadrant,
        _ => {
            let toward = sub(at, vertex);
            let turned = from_r1(toward);
            if length(toward) == 0.0 || turned <= theta {
                Quadrant::Between
            } else if turned <= 180.0 {
                Quadrant::After
            } else if turned <= 180.0 + theta {
                Quadrant::Opposite
            } else {
                Quadrant::Before
            }
        }
    };
    // Exactly one ray against its line: `reversed`.
    let odd = r1.1 != r2.1;
    let (a, b, reversed, value) = match quadrant {
        Quadrant::Between => (r1.0, r2.0, odd, theta),
        // Crossing lines draw both vertical sectors: the one opposite is θ too (§4).
        Quadrant::Opposite if crossing => (r1.0, r2.0, odd, theta),
        Quadrant::Opposite => (r2.0, r1.0, odd, 360.0 - theta),
        Quadrant::After | Quadrant::Before => (r2.0, r1.0, !odd, 180.0 - theta),
    };
    let value = Angle::rounded(value).ok_or(Some(Message::TooFar))?;
    Ok(Offered {
        measure: Measure::Angle(quadrant),
        form: Form::Angle {
            a: a.clone(),
            b: b.clone(),
            reversed,
            value,
            driving: true,
        },
    })
}

/// `mm`, rounded to the nanometre, as the core rounds a measured value (SD2).
fn rounded(mm: f64) -> Result<Length, NotOffered> {
    Length::rounded(mm).ok_or(Some(Message::TooFar))
}

/// A value as a value box reads it ([`read_typed`]): a length in millimetres, an angle in
/// degrees, or a `number` parameter's number, as its field holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedValue {
    Length(Length),
    Angle(Angle),
    Number(Decimal),
}

impl TypedValue {
    /// The value as the document writes it, as `set_field` of a dimension's `value` takes
    /// it: its number, unplaced.
    pub fn node(&self) -> Node {
        let number = match self {
            TypedValue::Length(value) => value.to_string(),
            TypedValue::Angle(value) => value.to_string(),
            TypedValue::Number(value) => value.plain().to_owned(),
        };
        Node {
            at: At::UNPLACED,
            value: Value::Number(number),
        }
    }
}

/// The field a value box's text is typed into (docs/design/m7.0-parameters.md, section 7):
/// the feature it's a field of (none for a parameter's value), its path as the commands'
/// refusals name it (`constraints.kb000004.value`, `parameters.holes.value`), what it holds
/// (a length, an angle, or a `number` parameter's number), the expression it holds now, if
/// it holds one, and the document's parameters.
#[derive(Debug, Clone, Copy)]
pub struct TypedField<'a> {
    pub feature: Option<&'a FeatureId>,
    pub path: &'a str,
    pub kind: Field,
    pub expression: Option<&'a str>,
    pub parameters: &'a [Parameter],
}

impl<'a> TypedField<'a> {
    /// The `value` of the dimension of form `form` at `path` in the sketch `sketch`, holding
    /// `expression` if it does; none for a form that isn't a driving dimension: a relation,
    /// or a reference dimension, whose value is the solve's.
    pub fn dimension(
        sketch: &'a FeatureId,
        path: &'a str,
        form: &Form,
        expression: Option<&'a str>,
        parameters: &'a [Parameter],
    ) -> Option<Self> {
        // The forms that are dimensions are `Form::driving`'s; a reference dimension's value
        // is the solve's, so it has no box, as a relation has none (Fable's ruling;
        // docs/design/m7.0-parameters.md, section 7).
        let kind = match (form.driving(), form) {
            (Some(true), Form::Angle { .. }) => Field::Angle,
            (Some(true), _) => Field::Length,
            _ => return None,
        };
        Some(TypedField {
            feature: Some(sketch),
            path,
            kind,
            expression,
            parameters,
        })
    }

    /// `error`, at this field: its feature, and its path.
    fn at(&self, error: Error) -> Error {
        let error = error.with_parameter(self.path);
        match self.feature {
            Some(feature) => error.with_feature(feature.as_str()),
            None => error,
        }
    }

    /// Section 4.1's refusal of a string that's no expression, here.
    fn string_refused(&self) -> Message {
        Message::ValueRefused(crate::document::string_refused(
            self.feature.map(FeatureId::as_str),
            self.path,
            At::UNPLACED,
            self.kind,
        ))
    }
}

/// What a value box's text gives its field ([`read_typed`], section 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    /// A number, sent as the field's number ([`TypedValue::node`]).
    Value(TypedValue),
    /// An expression, `=` and its canonical text, sent as the field's string.
    Expression(String),
    /// A name no parameter has: the box offers to make it (`add_parameter`, then the field
    /// as `=name`). Nothing is sent unless the person takes the offer.
    NewParameter(String),
    /// A number typed where the field holds `expression`: refused by default, the box
    /// showing the expression, `value` replacing it only if the person chooses. No command's
    /// refusal: the box's words are the app's.
    Held {
        expression: String,
        value: TypedValue,
    },
    /// A number typed where the field is `=name` alone and `name`'s own value is a number of
    /// the field's kind: `set_parameter` of `name` to `value`, SolidWorks' global variables
    /// being two-way. The box's choice, never a command's.
    SetParameter { name: String, value: TypedValue },
}

impl Typed {
    /// What `set_field` of the field takes, if this is sent as it stands: a value's number or
    /// an expression's string; none for an offer or a held value, which the box answers.
    pub fn node(&self) -> Option<Node> {
        match self {
            Typed::Value(value) => Some(value.node()),
            Typed::Expression(text) => Some(Node {
                at: At::UNPLACED,
                value: Value::String(text.clone()),
            }),
            Typed::NewParameter(_) | Typed::Held { .. } | Typed::SetParameter { .. } => None,
        }
    }
}

/// What a value box's `text` gives `field` (SD9, widened by docs/design/m7.0-parameters.md,
/// section 7). The text is text, never JSON; its outer spaces are trimmed.
/// - `=…` is read as an expression of the field's kind, over the document's parameters, and
///   sent as its canonical text; a name no parameter has, alone, is offered as a new one.
/// - A bare name, not a reserved word in any case, is read as `=name`.
/// - A plain number is read as the document reads one (SD9): one JSON number, at most the
///   quantity's decimals (6 for millimetres, 9 for degrees), in range; refused, it's
///   [`Message::ValueRefused`], repeated to its first [`SHOWN`] characters.
/// - An optional `-`, a number, and one unit word of the field's kind (`6 mm`, `1 in`) is
///   read as the plain number it evaluates to, rounded as the kind is written; one of
///   another kind is refused in section 4.3's words, quoted as typed, with no suggestion.
///   A text of that shape whose number passes a literal's bounds (section 2.1) is refused
///   in section 4.1's words for the number, quoted the same way, before its unit word's
///   kind is looked at: `"1e400 mm" writes 1e400, whose plain decimal is longer than the
///   32 characters a number may be`.
/// - Anything else (empty text, `true`, `Width=50`) gets section 4.1's string refusal, as
///   the commands word it.
///
/// A number typed where the field holds an expression is answered as data
/// ([`Typed::Held`], or [`Typed::SetParameter`] at a bare parameter whose value is a
/// number). The range the field itself allows (a length above 0, an angle within a turn)
/// is the gate's, which the add or the `set_field` meets.
pub fn read_typed(field: &TypedField<'_>, text: &str) -> Result<Typed, Message> {
    let text = text.trim();
    if text.starts_with('=') {
        return expression_typed(field, text);
    }
    if well_formed_name(text) && !crate::expr::is_reserved(text) {
        return expression_typed(field, &format!("={text}"));
    }
    let value = if let Ok(node) = json::read(text.as_bytes())
        && let Value::Number(number) = node.value
    {
        number_typed(field, &number)?
    } else {
        match Expression::parse(&format!("={text}")) {
            Ok(literal) if literal.is_unit_literal() => unit_typed(field, text, &literal)?,
            _ => {
                return Err(past_bounds(field, text).unwrap_or_else(|| field.string_refused()));
            }
        }
    };
    let Some(expression) = field.expression else {
        return Ok(Typed::Value(value));
    };
    // At `=name`, `name` a number of the field's kind: the box may set it.
    let bare = Expression::parse(expression)
        .ok()
        .and_then(|e| e.bare_name().map(str::to_owned));
    let parameter = bare.and_then(|name| field.parameters.iter().find(|p| p.name == name));
    let own = parameter.filter(|p| {
        matches!(
            (&p.value, field.kind),
            (ParameterValue::Length(_), Field::Length)
                | (ParameterValue::Angle(_), Field::Angle)
                | (ParameterValue::Number(_), Field::Number)
        )
    });
    Ok(match own {
        Some(parameter) => Typed::SetParameter {
            name: parameter.name.clone(),
            value,
        },
        None => Typed::Held {
            expression: expression.to_owned(),
            value,
        },
    })
}

/// `text`, starting with `=`, read as [`read_typed`] reads an expression: refused as the
/// gate refuses it at the field, if it doesn't read, reads a name no parameter has (but a
/// name alone, which is offered), or isn't the field's kind over the parameters' values.
fn expression_typed(field: &TypedField<'_>, text: &str) -> Result<Typed, Message> {
    let refused = |error: Error| Message::ValueRefused(field.at(error));
    let expression = Expression::parse(text).map_err(refused)?;
    let values = evaluate_parameters(field.parameters);
    let names: Vec<(&str, Option<crate::expr::Quantity>)> = field
        .parameters
        .iter()
        .zip(values)
        .map(|(p, value)| (p.name.as_str(), value))
        .collect();
    if let Some(name) = expression
        .names()
        .into_iter()
        .find(|name| names.iter().all(|(n, _)| n != name))
    {
        // A name alone is offered as a new parameter only where `add_parameter` would take
        // it: spelled as a name may be (section 2.5) and no parameter's but for case (section
        // 4.2). Otherwise it's refused as the gate refuses it.
        let twin = names.iter().any(|(n, _)| n.eq_ignore_ascii_case(name));
        if expression.bare_name().is_some() && well_formed_name(name) && !twin {
            return Ok(Typed::NewParameter(name.to_owned()));
        }
        let scope: Vec<(&str, crate::expr::Quantity)> = names
            .iter()
            .filter_map(|(n, value)| value.map(|value| (*n, value)))
            .collect();
        return Err(refused(expression.broken(name, scope.as_slice())));
    }
    // A parameter with no value of its own is the gate's to refuse, by its own name: the
    // expression is sent as it reads.
    if names
        .iter()
        .all(|(n, value)| value.is_some() || !expression.names().contains(n))
    {
        let scope: Vec<(&str, crate::expr::Quantity)> = names
            .iter()
            .filter_map(|(n, value)| value.map(|value| (*n, value)))
            .collect();
        expression
            .evaluate_as(scope.as_slice(), field.kind, field.path)
            .map_err(refused)?;
    }
    Ok(Typed::Expression(expression.canonical().to_owned()))
}

/// `text` (trimmed, as typed), an optional `-`, a number, and one unit word, of any kind
/// (`1e400 mm`), whose number passes a literal's bounds (section 2.1): refused in section
/// 4.1's words for the number, `text` quoted with no `=`, the number as written without its
/// sign, before the unit word's kind is looked at (Fable's ruling). None for any other text.
fn past_bounds(field: &TypedField<'_>, text: &str) -> Option<Message> {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let end = crate::expr::number_end(unsigned.as_bytes(), 0);
    let number = unsigned.get(..end)?;
    let unit = unsigned.get(end..)?;
    if !number.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    // Its shape, the number put by one that reads: a unit literal, or no such text. A unit
    // literal negated is one too (`is_unit_literal`), so the sign is left off.
    if !Expression::parse(&format!("=1{unit}")).is_ok_and(|e| e.is_unit_literal()) {
        return None;
    }
    let what = format!("\"{text}\"");
    let message = match crate::expr::literal(number).err()? {
        crate::expr::Bound::Digits => crate::expr::too_many_digits(&what, number),
        crate::expr::Bound::Plain => crate::expr::too_long_plain(&what, number),
    };
    Some(Message::ValueRefused(
        field.at(Error::new(ErrorCode::InvalidInput, message)),
    ))
}

/// `number`, a JSON number's text, read as the field's kind holds it (SD9).
fn number_typed(field: &TypedField<'_>, number: &str) -> Result<TypedValue, Message> {
    let shown = if number.chars().count() > SHOWN {
        format!("{}…", number.chars().take(SHOWN).collect::<String>())
    } else {
        number.to_owned()
    };
    let refused = |e: &dyn std::fmt::Display, unit: &str| {
        Message::ValueRefused(
            Error::new(ErrorCode::InvalidInput, format!("{shown} {e}")).with_suggestion(format!(
                "type a value in {unit}, as the document writes one"
            )),
        )
    };
    match field.kind {
        Field::Angle => Angle::parse(number)
            .map(TypedValue::Angle)
            .map_err(|e| refused(&e, "degrees, to 9 decimals")),
        Field::Length => Length::parse(number)
            .map(TypedValue::Length)
            .map_err(|e| refused(&e, "millimetres, to 6 decimals")),
        Field::Number => Decimal::parse(number).map(TypedValue::Number).map_err(|e| {
            // The bounds are the expression language's (section 2.1), named once there.
            let said = match e {
                DecimalError::Digits => format!(
                    "has more than the {} significant digits a number may have",
                    crate::expr::SIGNIFICANT_DIGITS
                ),
                DecimalError::Plain => format!(
                    "is longer than the {} characters a number may be written plainly",
                    crate::expr::PLAIN_CHARACTERS
                ),
                DecimalError::NegativeZero => "is zero written with a minus sign".to_owned(),
                DecimalError::Malformed => "isn't a number".to_owned(),
            };
            refused(&said, "a plain number")
        }),
        Field::Proportion | Field::Count => Err(field.string_refused()),
    }
}

/// `text` (trimmed, as typed), a number and a unit word read as `literal`, as the plain
/// number it evaluates to in the field's kind, rounded as the kind is written; or refused in
/// section 4.3's words for another unit, quoted as typed, with no suggestion.
fn unit_typed(
    field: &TypedField<'_>,
    text: &str,
    literal: &Expression,
) -> Result<TypedValue, Message> {
    let none: [(&str, crate::expr::Quantity); 0] = [];
    let refused = |message: String| {
        Message::ValueRefused(field.at(Error::new(ErrorCode::InvalidInput, message)))
    };
    let value = literal
        .evaluate(none.as_slice())
        .map_err(|e| Message::ValueRefused(field.at(e)))?;
    let (want, what) = match field.kind {
        Field::Length => (Unit::LENGTH, "a length"),
        Field::Angle => (Unit::ANGLE, "an angle"),
        _ => (Unit::NONE, "a number with no unit"),
    };
    if value.unit != want {
        return Err(refused(format!(
            "\"{text}\" is {}, and {} is {what}",
            value.unit.phrase(),
            field.path
        )));
    }
    let beyond = || {
        refused(format!(
            "\"{text}\" is {value}, beyond what {} can hold",
            field.path
        ))
    };
    match field.kind {
        Field::Length => Length::rounded(value.value)
            .map(TypedValue::Length)
            .ok_or_else(beyond),
        Field::Angle => Angle::rounded(value.value)
            .map(TypedValue::Angle)
            .ok_or_else(beyond),
        // No unit word is a number's: refused above.
        _ => Err(field.string_refused()),
    }
}

/// `measured` with the value the Modify box's `text` gives it ([`read_typed`]), its
/// dimension to be added as `id` in the sketch `context` reads: a number as its value, or an
/// expression, carried by the add in its `value`'s place, with the value it has now (the
/// gate works it out again). A name no parameter has is offered, and nothing is placed.
fn typed(
    context: &Context<'_>,
    id: &ElementId,
    measured: &Form,
    text: &str,
) -> Result<(Form, Option<String>), Message> {
    let path = format!("constraints.{id}.value");
    let Some(field) =
        TypedField::dimension(context.sketch_id, &path, measured, None, context.parameters)
    else {
        return Err(Message::NotANumber);
    };
    let (value, expression) = match read_typed(&field, text)? {
        Typed::Value(value) => (Some(value), None),
        Typed::Expression(expression) => (None, Some(expression)),
        Typed::NewParameter(name) => return Err(Message::NewParameter(name)),
        // None: a dimension being placed holds no expression.
        Typed::Held { value, .. } | Typed::SetParameter { value, .. } => (Some(value), None),
    };
    let mut form = measured.clone();
    match (&mut form, value) {
        (_, None) => {}
        (Form::Angle { value, .. }, Some(TypedValue::Angle(typed))) => *value = typed,
        (
            Form::Length { value, .. }
            | Form::Distance { value, .. }
            | Form::DistanceX { value, .. }
            | Form::DistanceY { value, .. }
            | Form::PointLineDistance { value, .. }
            | Form::Radius { value, .. }
            | Form::Diameter { value, .. },
            Some(TypedValue::Length(typed)),
        ) => *value = typed,
        _ => return Err(Message::NotANumber),
    }
    Ok((form, expression))
}

/// The ID `modify`'s add gives its dimension: the one it holds, or, if it holds none or a
/// newer read (`view`) holds it, one drawn from `ids`, kept.
fn modify_id(
    modify: &mut Modify,
    view: &View<'_>,
    ids: &mut dyn NewIds,
) -> Result<ElementId, Message> {
    let taken = view.ids();
    if let Some(id) = &modify.id
        && !taken.contains(id)
    {
        return Ok(id.clone());
    }
    let id = ids.next(&|id| taken.contains(id)).map_err(Message::NoId)?;
    modify.id = Some(id.clone());
    Ok(id)
}

/// SolidWorks' choices for a dimension that over-defines (SD7; docs/ux/solidworks.md, §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferChoice {
    /// Make it driven: `set_field` of its `driving` to false.
    Driven,
    /// Leave it driving: nothing is sent.
    Leave,
    /// Cancel: `undo` of its add, or of its edit.
    Cancel,
}

impl OfferChoice {
    /// The three, in SolidWorks' order.
    pub const ALL: [OfferChoice; 3] =
        [OfferChoice::Driven, OfferChoice::Leave, OfferChoice::Cancel];
}

/// What a choice sends, each made against the revision the add made (decision 12), so a
/// session that has moved on since refuses it as a `conflict` rather than change something
/// else; or, for a dimension made driven later (a client's own control, such as the app's
/// over-defined card), the revision of the read it was offered on, to the same end.
#[derive(Debug, Clone, PartialEq)]
pub enum OfferRequest {
    /// `set_field`: the sketch's `constraints.ID.driving` set to `false`.
    SetField {
        revision: Revision,
        feature: FeatureId,
        field: String,
        value: Node,
    },
    /// `undo` of one step: the add, or the edit.
    Undo {
        revision: Revision,
        to: Option<Revision>,
    },
}

/// The offer SD7 makes for a dimension placed, or edited, that over-defines the sketch: the
/// dimension, its state in the read, the sketch's state, and what each choice sends.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub constraint: ElementId,
    pub state: ConstraintState,
    pub sketch_state: SketchState,
    placement: Placement,
    /// Why Driven is off, where the read the offer is judged on holds an expression for the
    /// dimension (docs/design/m7.0-parameters.md, section 7, Fable's SD7 ruling): the
    /// refusal `set_field` would give its `driving` set to false ([`driven_refusal`]).
    driven_refused: Option<Error>,
}

/// The refusal of a sketch's driving dimension, `member` (`constraints.ID`) of the sketch
/// `sketch`, holding `expression` (its `"=…"`), made a reference (docs/design/
/// m7.0-parameters.md, section 4.3): a reference's value is the solve's, so the expression
/// would be dropped without a word, as FreeCAD drops it (expressions.md K3). Worded here
/// once, for `set_field` of its `driving` to false and for SD7's offer, whose Driven it
/// turns off ([`Offer::driven_refusal`]).
pub fn driven_refusal(sketch: &str, member: &str, expression: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "{member} is driven by \"{expression}\": write its value as a number before making it a reference"
        ),
    )
    .with_feature(sketch)
    .with_parameter(format!("{member}.driving"))
}

impl OfferRequest {
    /// The dimension `constraint` of the sketch `sketch` made driven, against `revision`: a
    /// `set_field` of its `driving` to `false`, as the prompt's Driven sends it.
    pub fn driven(revision: Revision, sketch: FeatureId, constraint: &ElementId) -> Self {
        OfferRequest::SetField {
            revision,
            feature: sketch,
            field: format!("constraints.{constraint}.driving"),
            value: Node {
                at: At::UNPLACED,
                value: Value::Bool(false),
            },
        }
    }
}

impl Offer {
    /// What `choice` sends: none for leaving it, nor for Driven where it's off
    /// ([`Offer::driven_refusal`]).
    pub fn request(&self, choice: OfferChoice) -> Option<OfferRequest> {
        let revision = self.placement.revision;
        match choice {
            OfferChoice::Driven if self.driven_refused.is_some() => None,
            OfferChoice::Driven => Some(OfferRequest::driven(
                revision,
                self.placement.sketch.clone(),
                &self.placement.constraint,
            )),
            OfferChoice::Leave => None,
            OfferChoice::Cancel => Some(OfferRequest::Undo { revision, to: None }),
        }
    }

    /// Why Driven is off: the dimension holds an expression in the read the offer was judged
    /// on, so `set_field` would refuse its `driving` set to false, with this error. Leave and
    /// Cancel are as for any dimension.
    pub fn driven_refusal(&self) -> Option<&Error> {
        self.driven_refused.as_ref()
    }
}

/// Whether a sketch in `state` is one the over-defining prompt is for: over defined (a
/// conflict, or a driving dimension repeating others) or with no solution, as SolidWorks'
/// prompt repairs "the over defined or unsolvable state".
fn prompted(state: SketchState) -> bool {
    matches!(state, SketchState::OverDefined | SketchState::NoSolution)
}

/// Whether `states` are a refusal the over-defining prompt is for: over defined or with no
/// solution, the solve refused. What a [`Placement`] records of the read it was made on, for
/// Smart Dimension's adds and the app's edits alike ([`PlacementKind`]'s constructors).
fn prompted_refusal(states: &SketchStates) -> bool {
    states.solve_problem.is_some() && prompted(states.state)
}

/// A read's degrees of freedom, where they count its constraints: PlaneGCS's, for every
/// answer but a translation's refusal of the sketch as drawn (`invalid_input`), which no
/// solve follows, so its diagnosis is of the geometry alone (`Diagnosed::untranslated`) and
/// compares with nothing. A solution a load can't translate again is `invalid_result`, with
/// the first solve's diagnosis, which counts them (`Translation::solve`).
pub fn freedoms(states: &SketchStates) -> Option<i32> {
    let untranslated = states
        .solve_problem
        .as_ref()
        .is_some_and(|e| e.code() == ErrorCode::InvalidInput);
    (!untranslated).then_some(states.dofs)
}

/// The constraints `states` list in conflict: what a [`PlacementKind::Edit`] records of the
/// read it was made on.
fn conflicting(states: &SketchStates) -> BTreeSet<ElementId> {
    states
        .constraints
        .iter()
        .filter(|(_, s)| **s == ConstraintState::Conflicting)
        .map(|(id, _)| id.clone())
        .collect()
}

/// The offer for `placement`, given `read`, the `sketch` read of the model at `revision`:
/// only for a read of the model the add (or the edit) made (an older one doesn't hold it,
/// and a newer one is past the moment), of its sketch, where the dimension is there and
/// still driving, and over-defines it by its own row (SD7), as c3 as amended (Fable,
/// 2026-11-09, c3-refused-sketch-fable.md) has it. With *before* the read the change was made
/// on, *after* this one, and the two *adjacent* where the change is the only one between them
/// (its revision the next after that read's):
/// - an add ([`PlacementKind::Add`]) is offered where its row is dependent: adjacent, and
///   *after*'s degrees of freedom where *before*'s were or higher, both counting the
///   constraints ([`freedoms`]); or where the dimension is flagged itself (conflicting,
///   redundant, or partially redundant), on any read;
/// - an edit ([`PlacementKind::Edit`]) is offered where, adjacent, any constraint is newly
///   in conflict (in *after*, not in *before*); not adjacent, where the dimension itself is;
/// - either is offered, adjacent, where *after* is a refusal the prompt is for, over defined
///   or with no solution, its solve refused (`prompted_refusal`), and *before* wasn't.
///
/// With nothing between, the offer doesn't depend on which member of a dependent group
/// PlaneGCS's greedy contest flags, which follows the IDs' order. A driving dimension adds a
/// row and no unknown, and the freedoms are PlaneGCS's unknowns less the rank of the rows
/// (or, with nothing free, less the rows it didn't find redundant), on a solved read and a
/// refused one alike:
/// - an independent row raises the rank, so the freedoms drop, and it's in no group, so it's
///   never flagged: not offered;
/// - a dependent one with something free leaves the rank, and the freedoms, where they were:
///   offered, whichever member is flagged;
/// - a dependent one with nothing free leaves the freedoms where they were if its group is
///   resolved as redundant, and is flagged itself if its group is left in conflict, which
///   lists every member: offered.
///
/// So a sketch already over defined, left so, offers each dimension that adds to it, as
/// SolidWorks prompts for each. One add is a known miss (c3 as amended, §4, its first item):
/// an independent one on a sketch already refused that makes PlaneGCS's reduced solve fail.
/// Every group the sketch had is then listed in conflict, its own row in none; its rank rose
/// and the solve was refused before, so it isn't offered, though the sketch's conflicts grew.
/// No ID enters, and the state stays over defined (silico-sketch's
/// `an_independent_add_that_fails_a_refused_sketchs_reduced_solve_is_never_offered_a_known_miss`).
///
/// A translation's refusal (`invalid_input`) diagnoses the geometry alone, so its freedoms
/// count no constraint and compare with nothing: an add on or to one isn't judged by them.
///
/// An edit changes a value and no row. For a solved sketch the diagnosis is taken again at
/// its solution (M3.4's load), so an edit that moves the solution can move the rank and the
/// groups with it: a configuration grown degenerate makes rows dependent that weren't,
/// agreeing there, so a dimension reads newly redundant and the sketch over defined, solved,
/// with a freedom more. That isn't offered: nothing is in conflict or refused, the edited
/// dimension needn't be in the new group, and SolidWorks prompts for no edit; the state says
/// it. What an edit is offered for is what it newly made unsolvable: any constraint newly in
/// conflict, or the solve newly refused, which between adjacent reads follow from the edited
/// value alone, but for one case: an edit that ends the conflict its own group was in lets
/// decision 5 run (a conflict PlaneGCS lists is refused before it), and a disagreement it
/// then finds in another group, there before but unjudged (`redundant`, PlaneGCS's word),
/// reads as newly in conflict. The dimension is offered: it is dependent, agreeing with its
/// group again, so the offer is true of it, and wrong only in laying it to the edit. No ID
/// enters either way.
///
/// Where another change came between (another client's edit, an agent's, landing first),
/// its flags, freedoms, and state would be taken for the dimension's (an added line raising
/// the freedoms, an added constraint lowering them), so the dimension is judged by its own
/// state alone, which can follow the contest's pick: an add offered if it's flagged, an edit
/// if it's newly in conflict (a dimension over-defining already isn't offered again for
/// another client's timing). The tool places nothing while its last offer is unsettled, so
/// its own adds never come between.
///
/// A value that makes the geometry degenerate (circles tangent through a point, for one)
/// lowers the rank at the new solution (the diagnosis is taken again at the solution, by
/// M3.4's load), so an add placing it reads as dependent and is offered: the first-order
/// fact, as the diagnosis reads it (item 32's Addendum 5), not a false offer.
pub fn offer(read: &SketchRead, revision: Revision, placement: &Placement) -> Option<Offer> {
    offer_of(
        &read.sketch,
        &read.members,
        &read.states,
        &read.expressions,
        revision,
        placement,
    )
}

/// [`offer`], from a read's parts: the sketch's ID, its members, its states, and the
/// expressions its dimensions hold, by ID.
fn offer_of(
    sketch: &FeatureId,
    members: &crate::document::Sketch,
    states: &SketchStates,
    expressions: &BTreeMap<ElementId, String>,
    revision: Revision,
    placement: &Placement,
) -> Option<Offer> {
    if revision != placement.revision || *sketch != placement.sketch {
        return None;
    }
    let driving = members
        .constraints
        .iter()
        .find(|SketchConstraint { id, .. }| *id == placement.constraint)
        .and_then(|c| c.form.driving())?;
    let state = *states.constraints.get(&placement.constraint)?;
    let adjacent = placement.read.next() == Some(placement.revision);
    let newly_refused =
        adjacent && prompted_refusal(states) && !placement.kind.before_prompted_refusal();
    let by_the_change = match &placement.kind {
        PlacementKind::Add { dofs, .. } => {
            let dependent = adjacent
                && matches!(
                    (dofs, freedoms(states)),
                    (Some(before), Some(after)) if after >= *before
                );
            dependent || state.flagged()
        }
        PlacementKind::Edit {
            before_conflicting, ..
        } => {
            let newly_conflicting = |id: &ElementId, s: ConstraintState| {
                s == ConstraintState::Conflicting && !before_conflicting.contains(id)
            };
            if adjacent {
                states
                    .constraints
                    .iter()
                    .any(|(id, s)| newly_conflicting(id, *s))
            } else {
                newly_conflicting(&placement.constraint, state)
            }
        }
    };
    (driving && (newly_refused || by_the_change)).then(|| Offer {
        constraint: placement.constraint.clone(),
        state,
        sketch_state: states.state,
        placement: placement.clone(),
        driven_refused: expressions.get(&placement.constraint).map(|expression| {
            driven_refusal(
                sketch.as_str(),
                &format!("constraints.{}", placement.constraint),
                expression,
            )
        }),
    })
}
