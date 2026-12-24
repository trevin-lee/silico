//! Smart Dimension driven by events, as a viewport sends them, against sketches written here.
//! Every expected value is worked by hand in the test's comment from the decisions (SD1 to
//! SD9, docs/design/m5.0-app.md, section 9, *Smart Dimension*), the study's §11, FreeCAD's
//! tool (SD4's distance, the parallel test), and plain geometry: never from the tool. Each
//! `sketch_add` it makes is put through the gate as the command puts it (`sketch_edit::add`),
//! and the next event sees the sketch it leaves.

use super::*;
use crate::command::sketch::{Region, SketchRead};
use crate::document::{Angle, Length, LineSide, SketchArc, SketchCircle};
use crate::sketch_states::{ConstraintState, SketchState, SketchStates};
use std::collections::BTreeMap;

/// Smart Dimension driven against a sketch, which takes each `sketch_add` it makes.
struct Dim {
    tool: SmartDimension,
    sketch: Sketch,
    revision: Revision,
    tolerance: f64,
    /// The sketch's states in the read each event comes with.
    states: SketchStates,
    ids: Counter,
    /// Each add's members, as made.
    made: Vec<Members>,
    /// Each add's expressions, as made (`Outcome::expressions`).
    expressions: Vec<BTreeMap<ElementId, String>>,
    /// The document's parameters, as the context gives them.
    parameters: Vec<crate::document::Parameter>,
    messages: Vec<Message>,
    left: bool,
    /// Which axes the pointer may take: both, as in a view square to the plane, unless a
    /// test says otherwise.
    axes: Axes,
}

impl Dim {
    fn new(sketch: Sketch) -> Self {
        Dim {
            tool: SmartDimension::new(),
            sketch,
            revision: Revision::OPENED,
            tolerance: TOLERANCE,
            // Each add an independent dimension: the solve takes a freedom.
            states: SketchStates {
                dofs: 1000,
                ..under()
            },
            ids: Counter::after(100),
            made: Vec::new(),
            expressions: Vec::new(),
            parameters: Vec::new(),
            messages: Vec::new(),
            left: false,
            axes: Axes::BOTH,
        }
    }

    fn send(&mut self, event: DimensionEvent) -> Outcome {
        let sketch_id = sketch_id();
        let context = Context {
            sketch_id: &sketch_id,
            revision: self.revision,
            sketch: &self.sketch,
            tolerance: self.tolerance,
            automatic_relations: true,
            construction: false,
            states: &self.states,
            axes: self.axes,
            parameters: &self.parameters,
            expressions: &NO_EXPRESSIONS,
        };
        let outcome = self.tool.handle(&context, &mut self.ids, event);
        if let Some(members) = &outcome.add {
            self.revision = self.revision.next().unwrap();
            self.tool.added(outcome.token.unwrap(), self.revision);
            let edited = sketch_edit::add(&self.sketch, members)
                .unwrap_or_else(|refused| panic!("the gate refused {members:?}: {refused:?}"));
            assert!(members.points.is_empty() && members.lines.is_empty());
            assert_eq!(members.constraints.len(), 1, "{members:?}");
            self.made.push(members.clone());
            self.expressions.push(outcome.expressions.clone());
            self.sketch = edited.sketch;
            self.states.dofs -= 1;
        }
        if let Some(message) = &outcome.message {
            self.messages.push(message.clone());
        }
        self.left |= outcome.left;
        outcome
    }

    fn to(&mut self, x: f64, y: f64) -> &mut Self {
        self.send(DimensionEvent::Move([x, y]));
        self
    }
    fn click(&mut self, x: f64, y: f64) -> &mut Self {
        self.to(x, y);
        self.send(DimensionEvent::Press([x, y]));
        self.send(DimensionEvent::Release([x, y]));
        self
    }
    fn right(&mut self, x: f64, y: f64) -> &mut Self {
        self.send(DimensionEvent::RightClick([x, y]));
        self
    }
    fn typed(&mut self, text: &str) -> &mut Self {
        self.send(DimensionEvent::Typed(text.to_owned()));
        self
    }
    fn enter(&mut self) -> &mut Self {
        self.send(DimensionEvent::Enter);
        self
    }
    fn escape(&mut self) -> &mut Self {
        self.send(DimensionEvent::Escape);
        self
    }

    /// The form of the last dimension placed.
    fn placed(&self) -> Form {
        self.made.last().unwrap().constraints[0].form.clone()
    }

    /// The Modify box's text, if it's open.
    fn modify(&self) -> Option<String> {
        self.tool.preview().modify.clone()
    }

    /// The dimension the preview shows.
    fn shown(&self) -> Option<Form> {
        self.tool.preview().dimension.clone()
    }
}

/// A read's states with the sketch in `state`, nothing flagged.
fn states(state: SketchState) -> SketchStates {
    SketchStates {
        state,
        dofs: 0,
        points: BTreeMap::new(),
        lines: BTreeMap::new(),
        circles: BTreeMap::new(),
        arcs: BTreeMap::new(),
        constraints: BTreeMap::new(),
        solve_problem: None,
    }
}

fn under() -> SketchStates {
    states(SketchState::UnderDefined)
}

fn mm(v: &str) -> Length {
    Length::parse(v).unwrap()
}

fn deg(v: &str) -> Angle {
    Angle::parse(v).unwrap()
}

fn with_point(mut s: Sketch, name: &str, at: [f64; 2]) -> Sketch {
    s.points.push(point(name, at[0], at[1]));
    s
}

fn with_circle(mut s: Sketch, name: &str, centre: [f64; 2], radius: f64) -> Sketch {
    // Its centre: `c` in place of its ID's first character.
    let c = format!("c{}", &name[1..]);
    s.points.push(point(&c, centre[0], centre[1]));
    s.circles.push(SketchCircle {
        id: id(name),
        center: id(&c),
        radius: Coordinate::new(radius).unwrap(),
        construction: false,
    });
    s
}

fn construction(mut s: Sketch, name: &str) -> Sketch {
    s.lines
        .iter_mut()
        .find(|l| l.id == id(name))
        .unwrap()
        .construction = true;
    s
}

// --- SD1: one pick ---------------------------------------------------------------------

#[test]
fn a_line_is_its_length_placed_with_the_value_typed() {
    // (10, 10) to (40, 50): 30 across, 40 up, so 50 long. Picked at its middle (25, 30),
    // placed off it at (60, 5): the box opens on "50"; 12.5 typed and Enter: `length` 12.5,
    // driving (SD2).
    let mut d = Dim::new(with_line(empty(), "n0000001", [10.0, 10.0], [40.0, 50.0]));
    d.click(25.0, 30.0).click(60.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("50"));
    assert_eq!(
        d.shown(),
        Some(Form::Length {
            line: el("n0000001"),
            value: mm("50"),
            driving: true
        })
    );
    d.typed("12.5").enter();
    assert_eq!(
        d.placed(),
        Form::Length {
            line: el("n0000001"),
            value: mm("12.5"),
            driving: true
        }
    );
    assert_eq!(d.modify(), None);
    // Busy until a read of the add's revision has come: the next event's.
    assert!(d.tool.busy());
    d.to(60.0, 5.0);
    assert!(!d.tool.busy());
}

#[test]
fn a_circle_is_its_diameter_and_an_arc_its_radius() {
    // A circle about (0, 30), radius 7: its diameter, 14 (SD8: no radius). An arc about
    // (50, 50) from (60, 50) to (50, 60): its radius, 10, picked at 45° on it,
    // (50 + 10/√2, 50 + 10/√2).
    let mut s = with_circle(empty(), "k0000001", [0.0, 30.0], 7.0);
    s.points.push(point("c0000002", 50.0, 50.0));
    s.points.push(point("q0000003", 60.0, 50.0));
    s.points.push(point("q0000004", 50.0, 60.0));
    s.arcs.push(SketchArc {
        id: id("a0000001"),
        center: id("c0000002"),
        start: id("q0000003"),
        end: id("q0000004"),
        construction: false,
    });
    let mut d = Dim::new(s);
    d.click(7.0, 30.0).click(20.0, 45.0).escape();
    assert_eq!(
        d.placed(),
        Form::Diameter {
            curve: el("k0000001"),
            value: mm("14"),
            driving: true
        }
    );
    let h = 10.0 / std::f64::consts::SQRT_2;
    d.click(50.0 + h, 50.0 + h).click(80.0, 80.0).escape();
    assert_eq!(
        d.placed(),
        Form::Radius {
            curve: el("a0000001"),
            value: mm("10"),
            driving: true
        }
    );
}

#[test]
fn a_point_or_an_axis_alone_places_nothing() {
    let mut d = Dim::new(with_point(empty(), "p0000001", [10.0, 10.0]));
    d.click(10.0, 10.0).click(30.0, 30.0);
    assert_eq!(d.modify(), None);
    assert_eq!(d.tool.preview().picks, vec![el("p0000001")]);
    d.escape().click(50.0, 0.2).click(30.0, 30.0);
    assert_eq!(d.tool.preview().picks, vec![Reference::XAxis]);
    assert_eq!(d.modify(), None);
    assert!(d.made.is_empty() && d.messages.is_empty());
}

#[test]
fn a_line_along_an_axis_is_picked_before_the_axis_whatever_its_id() {
    // Picked on it, the line is 0 from the pointer, and so is its axis. The sketch's own
    // curve is picked (Silico's rule: where a line lies along an axis it covers the axis, and
    // a tie never turns on a random ID), whether its ID sorts before the axes' names
    // ("aa…" < "x_axis" < "y_axis") or after them ("zz…"): placed off it, its length, 40.
    for name in ["aa000001", "zz000001"] {
        for (sketch, on, off) in along_the_axes(name) {
            let mut d = Dim::new(sketch);
            d.to(on[0], on[1]);
            assert_eq!(d.tool.preview().hover, Some(el(name)), "{name} at {on:?}");
            d.click(on[0], on[1]);
            assert_eq!(d.tool.preview().picks, vec![el(name)], "{name} at {on:?}");
            d.click(off[0], off[1]);
            assert_eq!(d.modify().as_deref(), Some("40"), "{name} at {on:?}");
            d.enter();
            assert_eq!(
                d.placed(),
                Form::Length {
                    line: el(name),
                    value: mm("40"),
                    driving: true
                }
            );
        }
    }
}

#[test]
fn a_line_along_an_axis_is_picked_where_its_foot_rounds() {
    // Picked at (14.12, 0) on (10, 0)-(50, 0): the line's foot there, 10 + 40 · (4.12 / 40),
    // rounds off the pointer by an ulp or two, the axis's foot doesn't; the line is picked
    // all the same, on either axis (the review's T1).
    for name in ["aa000001", "zz000001"] {
        for (from, to, at) in [
            ([10.0, 0.0], [50.0, 0.0], [14.12, 0.0]),
            ([0.0, 10.0], [0.0, 50.0], [0.0, 14.12]),
        ] {
            let mut d = Dim::new(with_line(empty(), name, from, to));
            d.click(at[0], at[1]);
            assert_eq!(d.tool.preview().picks, vec![el(name)], "{name} at {at:?}");
        }
    }
}

#[test]
fn a_line_along_the_x_axis_is_picked_with_the_pointer_on_it_anywhere_along_it() {
    // At (14.2842, 0) (the review's R1), and at a thousand places along it, (10.6, 0) to
    // (49.4, 0), past the ends' tolerance (0.5, inclusive): the line every time, never the
    // axis.
    for name in ["aa000001", "zz000001"] {
        let places =
            std::iter::once(14.2842).chain((0..1000).map(|k| 10.6 + 38.8 * f64::from(k) / 999.0));
        for x in places {
            let mut d = Dim::new(with_line(empty(), name, [10.0, 0.0], [50.0, 0.0]));
            d.click(x, 0.0);
            assert_eq!(d.tool.preview().picks, vec![el(name)], "{name} at ({x}, 0)");
        }
    }
}

#[test]
fn a_line_within_a_tenth_of_a_micrometre_of_an_axis_is_picked_for_it() {
    // As the Point tool's T4: (10, ±0.5e-7)-(50, ±0.5e-7) covers the x axis, so a pick 0.1
    // on its far side takes the line; at ±2e-7 it doesn't, and the axis, nearer, is taken.
    for (y, covered) in [
        (0.5e-7, true),
        (-0.5e-7, true),
        (2e-7, false),
        (-2e-7, false),
    ] {
        let mut d = Dim::new(with_line(empty(), "zz000001", [10.0, y], [50.0, y]));
        d.click(20.0, -0.1 * y.signum());
        let want = if covered {
            el("zz000001")
        } else {
            Reference::XAxis
        };
        assert_eq!(d.tool.preview().picks, vec![want], "at y {y}");
    }
}

#[test]
fn a_pick_as_near_a_line_beside_an_axis_as_the_axis_takes_the_line() {
    // (10, 0.5)-(50, 0.5) and a pick at (20, 0.25), exactly 0.25 from it and from the x
    // axis: the line, whatever its ID (the review's T6).
    for name in ["aa000001", "zz000001"] {
        let mut d = Dim::new(with_line(empty(), name, [10.0, 0.5], [50.0, 0.5]));
        d.click(20.0, 0.25);
        assert_eq!(d.tool.preview().picks, vec![el(name)], "{name}");
    }
}

#[test]
fn an_axis_is_picked_where_no_line_of_the_sketch_lies_on_it() {
    // Past the end of a line along an axis, (70, 0) and (0, 70) are 20 from the line and 0
    // from the axis: the axis. And with the line 0.3 off the axis, (10, 0.3) to (50, 0.3)
    // or (0.3, 10) to (0.3, 50), the pointer at (20, 0.1) or (0.1, 20) is 0.1 from the axis
    // and 0.2 from the line: the axis, the nearer, whatever the line's ID.
    for name in ["aa000001", "zz000001"] {
        let [(along_x, _, _), (along_y, _, _)] = along_the_axes(name);
        let off_x = with_line(empty(), name, [10.0, 0.3], [50.0, 0.3]);
        let off_y = with_line(empty(), name, [0.3, 10.0], [0.3, 50.0]);
        for (sketch, at, axis) in [
            (along_x, [70.0, 0.0], Reference::XAxis),
            (along_y, [0.0, 70.0], Reference::YAxis),
            (off_x, [20.0, 0.1], Reference::XAxis),
            (off_y, [0.1, 20.0], Reference::YAxis),
        ] {
            let mut d = Dim::new(sketch);
            // The pointer over it first: the preview shows the axis it would pick.
            d.to(at[0], at[1]);
            assert_eq!(
                d.tool.preview().hover,
                Some(axis.clone()),
                "{name} at {at:?}"
            );
            d.click(at[0], at[1]);
            assert_eq!(d.tool.preview().picks, vec![axis], "{name} at {at:?}");
        }
    }
}

#[test]
fn pick_ranks_the_origin_with_the_points_and_the_axes_with_the_curves() {
    // Sketch mode's selection's pick (C9), within 0.5. The empty sketch at (0.2, 0.1): the
    // origin, √0.05 = 0.224 off, though the x axis is nearer, 0.1 off (points first).
    assert_eq!(
        pick(&empty(), [0.2, 0.1], 0.5, Axes::BOTH),
        Some(Reference::Origin)
    );
    // A point at the origin's place, as near: the point (the sketch's own on a tie).
    let at_origin = with_point(empty(), "p0000001", [0.0, 0.0]);
    assert_eq!(
        pick(&at_origin, [0.2, 0.1], 0.5, Axes::BOTH),
        Some(el("p0000001"))
    );
    // A point at (0.4, 0), and (0.1, 0): the origin 0.1 off, the point 0.3: the origin.
    let beside = with_point(empty(), "p0000001", [0.4, 0.0]);
    assert_eq!(
        pick(&beside, [0.1, 0.0], 0.5, Axes::BOTH),
        Some(Reference::Origin)
    );
    // Far along an axis, 0.3 off it: the axis, anywhere along it.
    assert_eq!(
        pick(&empty(), [500.0, 0.3], 0.5, Axes::BOTH),
        Some(Reference::XAxis)
    );
    assert_eq!(
        pick(&empty(), [0.3, -700.0], 0.5, Axes::BOTH),
        Some(Reference::YAxis)
    );
    // A line along the x axis, (10, 0) to (50, 0), 0.2 off both at (30, 0.2): the line.
    let [(along_x, _, _), _] = along_the_axes("zz000001");
    assert_eq!(
        pick(&along_x, [30.0, 0.2], 0.5, Axes::BOTH),
        Some(el("zz000001"))
    );
    // A place that isn't finite picks nothing, at any tolerance: (0, ∞) is ∞ from the
    // origin and the x axis, which an infinite tolerance would otherwise reach.
    assert_eq!(pick(&empty(), [f64::INFINITY, 0.0], 0.5, Axes::BOTH), None);
    assert_eq!(pick(&empty(), [0.0, f64::NAN], 0.5, Axes::BOTH), None);
    assert_eq!(
        pick(&empty(), [0.0, f64::INFINITY], f64::INFINITY, Axes::BOTH),
        None
    );
    // Nothing 3 from everything. A tolerance below zero or not a number is 0, as Smart
    // Dimension takes it: nothing 0.14 off, and the origin exactly there.
    assert_eq!(pick(&empty(), [3.0, 3.0], 0.5, Axes::BOTH), None);
    assert_eq!(pick(&empty(), [0.1, 0.1], -1.0, Axes::BOTH), None);
    assert_eq!(pick(&empty(), [0.1, 0.1], f64::NAN, Axes::BOTH), None);
    assert_eq!(
        pick(&empty(), [0.0, 0.0], f64::NAN, Axes::BOTH),
        Some(Reference::Origin)
    );
}

#[test]
fn a_curve_is_found_by_picks_rule_with_no_point_in_its_way_and_an_arc_only_where_its_drawn() {
    // The quarter arc a0000001 of radius 10 about (0, 0), counter-clockwise from (10, 0) to
    // (0, 10), and the line n0000001 from (20, 0) to (20, 10).
    let mut quarter = empty();
    quarter.points = vec![
        point("c0000001", 0.0, 0.0),
        point("s0000001", 10.0, 0.0),
        point("e0000001", 0.0, 10.0),
    ];
    quarter.arcs = vec![arc("a0000001", "c0000001", "s0000001", "e0000001")];
    let quarter = with_line(quarter, "n0000001", [20.0, 0.0], [20.0, 10.0]);
    // (10, 0.5): its foot on the round at atan(0.05) = 2.86°, inside the sweep, and
    // √100.25 − 10 = 0.0125 off it: the arc, though its start (10, 0) is 0.5 off, which
    // `pick` takes first.
    assert_eq!(curve_at(&quarter, [10.0, 0.5], 0.7), Some(id("a0000001")));
    assert_eq!(
        pick(&quarter, [10.0, 0.5], 0.7, Axes::BOTH),
        Some(el("s0000001"))
    );
    // (10, −0.5): its foot at −2.86°, past the sweep's start, so on no arc, though the
    // arc's end (10, 0) is 0.5 off, within 0.7; nor on the line, 10 off. Nothing.
    assert_eq!(curve_at(&quarter, [10.0, -0.5], 0.7), None);
    // (−0.5, 10), past its other end, at 92.86°: nothing; (0.5, 10), at 87.14°: the arc.
    assert_eq!(curve_at(&quarter, [-0.5, 10.0], 0.7), None);
    assert_eq!(curve_at(&quarter, [0.5, 10.0], 0.7), Some(id("a0000001")));
    // (15, 5): the arc's round 15.81 − 10 = 5.81 off, the line 5: the line, within 6.
    assert_eq!(curve_at(&quarter, [15.0, 5.0], 6.0), Some(id("n0000001")));
    // No axis is a candidate: (30, 0.1) is 0.1 off the x axis and 10 off the line.
    assert_eq!(curve_at(&quarter, [30.0, 0.1], 0.5), None);
    // A tolerance below zero or not a number is 0, and a place that isn't finite is on
    // nothing: (20, 5) is on the line exactly, (20.1, 5) 0.1 off it.
    assert_eq!(curve_at(&quarter, [20.0, 5.0], -1.0), Some(id("n0000001")));
    assert_eq!(
        curve_at(&quarter, [20.0, 5.0], f64::NAN),
        Some(id("n0000001"))
    );
    assert_eq!(curve_at(&quarter, [20.1, 5.0], -1.0), None);
    assert_eq!(curve_at(&quarter, [f64::NAN, 5.0], 1.0), None);
    // As near two curves: the lower ID. The line n0000002 from (10, −5) to (10, 5) crosses
    // the arc's start; (10, 0.25) is 0.0031 off the arc and 0 off n0000002, so n0000002;
    // (10.2, 0) is 0.2 off both, so a0000001, before n0000002.
    let crossed = with_line(quarter, "n0000002", [10.0, -5.0], [10.0, 5.0]);
    assert_eq!(curve_at(&crossed, [10.0, 0.25], 0.5), Some(id("n0000002")));
    assert_eq!(curve_at(&crossed, [10.2, 0.0], 0.5), Some(id("a0000001")));
    // A round's centre is on no part of it, whatever its radius: the circle c0000002 of
    // radius 0.5 about (40, 0), and n0000003 from (40, −5) to (40, 5) through it. At (40, 0)
    // the line, 0 off, not the circle; at (40.25, 0.2), 0.25 off the line and
    // 0.5 − √0.1025 = 0.1798 off the circle, the circle; and with no line, at (40, 0)
    // nothing; and the quarter arc's centre (0, 0), 10 from n0000002, on no curve within 9.9.
    let mut ringed = with_line(empty(), "n0000003", [40.0, -5.0], [40.0, 5.0]);
    ringed.points.push(point("p0000002", 40.0, 0.0));
    ringed.circles.push(circle("c0000002", "p0000002", 0.5));
    assert_eq!(curve_at(&ringed, [40.0, 0.0], 0.7), Some(id("n0000003")));
    assert_eq!(curve_at(&ringed, [40.25, 0.2], 0.7), Some(id("c0000002")));
    ringed.lines.clear();
    assert_eq!(curve_at(&ringed, [40.0, 0.0], 0.7), None);
    assert_eq!(curve_at(&crossed, [0.0, 0.0], 9.9), None);
}

#[test]
fn an_axis_a_pick_doesnt_allow_drops_out_and_the_nearest_of_the_rest_is_taken() {
    // A line 0.3 above the x axis, (10, 0.3) to (50, 0.3), and a pick at (20, 0.1): the axis
    // 0.1 off, the line 0.2. With both axes allowed, the axis; with the x axis not, the line.
    let beside = with_line(empty(), "zz000001", [10.0, 0.3], [50.0, 0.3]);
    let no_x = Axes { x: false, y: true };
    assert_eq!(
        pick(&beside, [20.0, 0.1], 0.5, Axes::BOTH),
        Some(Reference::XAxis)
    );
    assert_eq!(pick(&beside, [20.0, 0.1], 0.5, no_x), Some(el("zz000001")));
    // With nothing else near, nothing; the y axis, allowed, still taken where it's near.
    assert_eq!(pick(&empty(), [20.0, 0.1], 0.5, no_x), None);
    assert_eq!(
        pick(&empty(), [0.1, 20.0], 0.5, no_x),
        Some(Reference::YAxis)
    );
    let no_y = Axes { x: true, y: false };
    assert_eq!(pick(&empty(), [0.1, 20.0], 0.5, no_y), None);
    // The origin is no axis: a pick at it takes it whatever the axes.
    let neither = Axes { x: false, y: false };
    assert_eq!(
        pick(&empty(), [0.1, 0.1], 0.5, neither),
        Some(Reference::Origin)
    );
}

#[test]
fn smart_dimension_takes_no_axis_its_context_disallows_and_its_hover_agrees() {
    // #484. A line 0.3 off the y axis, (0.3, 10) to (0.3, 50), and the pointer at (0.1, 20):
    // the axis 0.1 off, the line 0.2, both within the pick's 0.5. With both axes allowed
    // (the control), the hover and the pick are the axis, the nearer; with the y axis not,
    // the line. And mirrored onto the x axis: (10, 0.3) to (50, 0.3), the pointer at
    // (20, 0.1), the x axis 0.1 off and the line 0.2.
    for y_axis in [true, false] {
        let flip = |xy: Xy| if y_axis { xy } else { [xy[1], xy[0]] };
        let (from, to, at) = (flip([0.3, 10.0]), flip([0.3, 50.0]), flip([0.1, 20.0]));
        let (axis, without) = if y_axis {
            (Reference::YAxis, Axes { x: true, y: false })
        } else {
            (Reference::XAxis, Axes { x: false, y: true })
        };
        for (axes, want) in [(Axes::BOTH, axis.clone()), (without, el("zz000001"))] {
            let mut d = Dim::new(with_line(empty(), "zz000001", from, to));
            d.axes = axes;
            d.to(at[0], at[1]);
            assert_eq!(
                d.tool.preview().hover,
                Some(want.clone()),
                "hover, {axes:?}"
            );
            d.click(at[0], at[1]);
            assert_eq!(d.tool.preview().picks, vec![want], "pick, {axes:?}");
        }
    }
}

#[test]
fn smart_dimensions_hover_on_a_read_keeps_what_the_pointer_was_allowed() {
    // #508. The pointer at (0.1, 20), 0.1 off the y axis and 0.2 off the line (0.3, 10) to
    // (0.3, 50). A read with no pointer event (`settle`) works the hover out again there,
    // within the tolerance and of the axes the pointer's own event gave, whatever the read's
    // context gives (the pick's millimetres at the view's middle, say, in perspective).
    let sketch = with_line(empty(), "zz000001", [0.3, 10.0], [0.3, 50.0]);
    let line = Some(el("zz000001"));
    let without_y = Axes { x: true, y: false };
    let sketch_id = sketch_id();
    let states = under();
    let context = |tolerance, axes| Context {
        sketch_id: &sketch_id,
        revision: Revision::OPENED,
        sketch: &sketch,
        tolerance,
        automatic_relations: true,
        construction: false,
        states: &states,
        axes,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let reads = [
        (0.5, Axes::BOTH),
        (0.5, without_y),
        (0.05, Axes::BOTH),
        (0.0, without_y),
    ];
    // By the pointer's own: within 0.5, the axis, or the line where the axis isn't allowed;
    // within 0.05, nothing.
    for (tolerance, axes, hover) in [
        (0.5, Axes::BOTH, Some(Reference::YAxis)),
        (0.5, without_y, line),
        (0.05, Axes::BOTH, None),
    ] {
        let mut d = Dim::new(sketch.clone());
        (d.tolerance, d.axes) = (tolerance, axes);
        d.to(0.1, 20.0);
        assert_eq!(d.tool.preview().hover, hover, "{tolerance}, {axes:?}");
        for read in reads {
            d.tool.settle(&context(read.0, read.1));
            assert_eq!(
                d.tool.preview().hover,
                hover,
                "{tolerance}, {axes:?}, read with {read:?}"
            );
        }
    }
}

#[test]
fn smart_dimensions_hover_on_a_read_is_of_that_reads_sketch() {
    // The pointer at (0.1, 20), its own tolerance 0.5 and no y axis, over the line x = 0.3.
    // A read with the line moved to x = 5, 4.9 off: nothing, though the read's own 10 would
    // reach it. Moved back: the line, though the read's own 0 wouldn't. Gone: nothing,
    // though the read's own allowance would take the y axis.
    let without_y = Axes { x: true, y: false };
    let near = with_line(empty(), "zz000001", [0.3, 10.0], [0.3, 50.0]);
    let moved = with_line(empty(), "zz000001", [5.0, 10.0], [5.0, 50.0]);
    let line = Some(el("zz000001"));
    let mut d = Dim::new(near.clone());
    d.axes = without_y;
    d.to(0.1, 20.0);
    assert_eq!(d.tool.preview().hover, line);
    let sketch_id = sketch_id();
    let states = under();
    for (what, sketch, tolerance, axes, hover) in [
        ("moved", &moved, 10.0, without_y, None),
        ("moved back", &near, 0.0, Axes::BOTH, line),
        ("gone", &empty(), 10.0, Axes::BOTH, None),
    ] {
        d.tool.settle(&Context {
            sketch_id: &sketch_id,
            revision: Revision::OPENED,
            sketch,
            tolerance,
            automatic_relations: true,
            construction: false,
            states: &states,
            axes,
            parameters: &[],
            expressions: &NO_EXPRESSIONS,
        });
        assert_eq!(d.tool.preview().hover, hover, "{what}");
    }
}

#[test]
fn a_click_takes_its_own_allowance_not_that_of_the_pointers_event_before() {
    // The pointer still at (40.3, 30), 0.3 off q (40, 30), the view zoomed between its
    // events. Zoomed in after the press: the release's 0.05 doesn't reach q, so nothing is
    // picked or hovered.
    let q = Some(el("p0000002"));
    let at = [40.3, 30.0];
    let mut d = Dim::new(two_points());
    d.to(at[0], at[1]);
    d.send(DimensionEvent::Press(at));
    assert_eq!(d.tool.preview().hover, q);
    d.tolerance = 0.05;
    d.send(DimensionEvent::Release(at));
    assert!(d.tool.preview().picks.is_empty());
    assert_eq!(d.tool.preview().hover, None);
    // Zoomed out before the press: its 0.5 reaches q, and the click picks it.
    let mut d = Dim::new(two_points());
    d.tolerance = 0.05;
    d.to(at[0], at[1]);
    assert_eq!(d.tool.preview().hover, None);
    d.tolerance = TOLERANCE;
    d.send(DimensionEvent::Press(at));
    assert_eq!(d.tool.preview().hover, q);
    d.send(DimensionEvent::Release(at));
    assert_eq!(d.tool.preview().picks, vec![el("p0000002")]);
    // A right-click, zoomed in before it: nothing hovered.
    let mut d = Dim::new(two_points());
    d.to(at[0], at[1]);
    d.tolerance = 0.05;
    d.right(at[0], at[1]);
    assert_eq!(d.tool.preview().hover, None);
}

#[test]
fn a_click_takes_its_own_axes_not_those_of_the_pointers_event_before() {
    // The pointer still at (0.1, 20), 0.1 off the y axis and 0.2 off the line x = 0.3, both
    // within 0.5, the view turned between its events: the axis where the event's own axes
    // allow it, being nearer, and the line where they don't.
    let sketch = with_line(empty(), "zz000001", [0.3, 10.0], [0.3, 50.0]);
    let without_y = Axes { x: true, y: false };
    let at = [0.1, 20.0];
    for (before, own, want) in [
        (Axes::BOTH, without_y, el("zz000001")),
        (without_y, Axes::BOTH, Reference::YAxis),
    ] {
        let hovered = || {
            let mut d = Dim::new(sketch.clone());
            d.axes = before;
            d.to(at[0], at[1]);
            d
        };
        let mut d = hovered();
        d.send(DimensionEvent::Press(at));
        d.axes = own;
        d.send(DimensionEvent::Release(at));
        assert_eq!(d.tool.preview().picks, vec![want.clone()], "{own:?}");
        for event in [DimensionEvent::Press(at), DimensionEvent::RightClick(at)] {
            let mut d = hovered();
            d.axes = own;
            d.send(event);
            assert_eq!(d.tool.preview().hover, Some(want.clone()), "{own:?}");
        }
    }
}

#[test]
fn smart_dimensions_hover_after_a_key_keeps_what_the_pointer_was_allowed() {
    // #508. p (10, 10) picked, the pointer then 0.3 off q (40, 30), within its 0.5: q
    // hovered. Esc, given no tolerance (a key has no place on the screen to work one out
    // at), lets p go and keeps the pointer where it is, so q is still what a click there
    // picks.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0).to(40.3, 30.0);
    assert_eq!(d.tool.preview().hover, Some(el("p0000002")));
    d.tolerance = 0.0;
    d.escape();
    assert!(d.tool.preview().picks.is_empty());
    assert_eq!(d.tool.preview().hover, Some(el("p0000002")));
    d.tolerance = TOLERANCE;
    d.click(40.3, 30.0);
    assert_eq!(d.tool.preview().picks, vec![el("p0000002")]);
}

#[test]
fn a_point_at_the_origins_place_is_picked_over_the_origin_from_any_side() {
    // A point solved to (1e-15, 0), one place with the origin to the kernel (1e-7), clicked
    // at (−0.2, 0): the origin is 0.2 off and the point 0.2 + 1e-15, yet the point stands
    // for the origin and is picked. On its own side, (0.2, 0), it's nearer anyway.
    let solved = with_point(empty(), "p0000001", [1e-15, 0.0]);
    assert_eq!(
        pick(&solved, [-0.2, 0.0], 0.5, Axes::BOTH),
        Some(el("p0000001"))
    );
    assert_eq!(
        pick(&solved, [0.2, 0.0], 0.5, Axes::BOTH),
        Some(el("p0000001"))
    );
    // Within the tolerance of the origin but not of the point, which is 1e-15 farther: the
    // point all the same, at its place.
    assert_eq!(
        pick(&solved, [-0.5, 0.0], 0.5, Axes::BOTH),
        Some(el("p0000001"))
    );
    // A point 2e-7 off, past one place: the origin, 0.2 off, against 0.2000002.
    let apart = with_point(empty(), "p0000001", [2e-7, 0.0]);
    assert_eq!(
        pick(&apart, [-0.2, 0.0], 0.5, Axes::BOTH),
        Some(Reference::Origin)
    );
    // And a nearer point elsewhere still wins: (0.3, 0) clicked at (0.25, 0), 0.05 from it.
    let both = with_point(solved, "p0000002", [0.3, 0.0]);
    assert_eq!(
        pick(&both, [0.25, 0.0], 0.5, Axes::BOTH),
        Some(el("p0000002"))
    );
}

#[test]
fn a_point_as_near_as_the_origin_is_picked_over_it() {
    // A point at (2, 2), far past one place with the origin, clicked at (1, 1): √2 from
    // each, exactly, as (1, 1) and (−1, −1) give the same length. The tie goes to the
    // sketch's own point.
    let apart = with_point(empty(), "p0000001", [2.0, 2.0]);
    assert_eq!(
        pick(&apart, [1.0, 1.0], 1.5, Axes::BOTH),
        Some(el("p0000001"))
    );
    // A hair nearer the origin, it's the origin's.
    assert_eq!(
        pick(&apart, [0.999, 0.999], 1.5, Axes::BOTH),
        Some(Reference::Origin)
    );
}

// --- SD1: two points, by the pointer; signs and order ---------------------------------

/// Two points: p (10, 10), q (40, 30). The box they span: x 10 to 40, y 10 to 30.
fn two_points() -> Sketch {
    with_point(
        with_point(empty(), "p0000001", [10.0, 10.0]),
        "p0000002",
        [40.0, 30.0],
    )
}

#[test]
fn two_points_are_horizontal_above_the_box_vertical_beside_it_and_aligned_elsewhere() {
    // Above (25, 45) or below (25, -5): x(q) − x(p) = 30. Beside (55, 20) or (-5, 20):
    // y(q) − y(p) = 20. Inside (25, 20), or off a corner (60, 50): √(30² + 20²) = √1300 =
    // 36.05551275..., to the nanometre 36.055513.
    let cases: [([f64; 2], Form); 6] = [
        (
            [25.0, 45.0],
            Form::DistanceX {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("30"),
                driving: true,
            },
        ),
        (
            [25.0, -5.0],
            Form::DistanceX {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("30"),
                driving: true,
            },
        ),
        (
            [55.0, 20.0],
            Form::DistanceY {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("20"),
                driving: true,
            },
        ),
        (
            [-5.0, 20.0],
            Form::DistanceY {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("20"),
                driving: true,
            },
        ),
        (
            [25.0, 20.0],
            Form::Distance {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("36.055513"),
                driving: true,
            },
        ),
        (
            [60.0, 50.0],
            Form::Distance {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("36.055513"),
                driving: true,
            },
        ),
    ];
    for (at, want) in cases {
        let mut d = Dim::new(two_points());
        d.click(10.0, 10.0).click(40.0, 30.0).to(at[0], at[1]);
        assert_eq!(d.shown(), Some(want.clone()), "{at:?}");
        d.click(at[0], at[1]).escape();
        assert_eq!(d.placed(), want, "{at:?}");
    }
}

#[test]
fn horizontal_and_vertical_distances_start_positive_whichever_point_is_picked_first() {
    // q (40, 30) picked first: `a` is still p, to the left and below, so x(b) − x(a) = 30
    // and y(b) − y(a) = 20, both positive. `distance` keeps the order picked. Points to the
    // right and above, the other way: p' (40, 10), q' (10, 30): `distance_y` from p' (below)
    // to q', 20; `distance_x` from q' (left) to p', 30.
    let mut d = Dim::new(two_points());
    d.click(40.0, 30.0)
        .click(10.0, 10.0)
        .click(25.0, 45.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("30"),
            driving: true
        }
    );
    d.click(40.0, 30.0)
        .click(10.0, 10.0)
        .click(55.0, 20.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceY {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("20"),
            driving: true
        }
    );
    d.click(40.0, 30.0)
        .click(10.0, 10.0)
        .click(25.0, 20.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::Distance {
            a: el("p0000002"),
            b: el("p0000001"),
            value: mm("36.055513"),
            driving: true
        }
    );
    let crossed = with_point(
        with_point(empty(), "p0000001", [40.0, 10.0]),
        "p0000002",
        [10.0, 30.0],
    );
    let mut d = Dim::new(crossed);
    d.click(40.0, 10.0)
        .click(10.0, 30.0)
        .click(25.0, 45.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000002"),
            b: el("p0000001"),
            value: mm("30"),
            driving: true
        }
    );
    d.click(40.0, 10.0)
        .click(10.0, 30.0)
        .click(55.0, 20.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceY {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("20"),
            driving: true
        }
    );
}

#[test]
fn a_negative_value_typed_for_a_horizontal_distance_is_taken_as_typed() {
    // `distance_x` is signed: -30 flips q to the left of p, as the help's negative values do.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0)
        .click(40.0, 30.0)
        .click(25.0, 45.0)
        .typed("-30")
        .enter();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("-30"),
            driving: true
        }
    );
}

#[test]
fn the_origin_is_a_point_to_dimension_from() {
    // The origin and p (10, 10): above the box, x(p) − x(origin) = 10.
    let mut d = Dim::new(with_point(empty(), "p0000001", [10.0, 10.0]));
    d.click(0.1, 0.1)
        .click(10.0, 10.0)
        .click(5.0, 20.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: Reference::Origin,
            b: el("p0000001"),
            value: mm("10"),
            driving: true
        }
    );
}

#[test]
fn two_points_at_one_place_have_no_distance_but_a_horizontal_and_vertical_offset() {
    // p (10, 10) and p' 3e-7 mm right of it and above it: neither level nor plumb within
    // 1e-7, and √2·3e-7 = 4.2e-7 apart, 0 to the nanometre: no direction to hold them apart
    // in, so no `distance`; but `distance_x`, x(p') − x(p) = 0 to the nanometre, is a value
    // a signed form holds. Each picked where it's the nearest point: (9.9999, 9.9999), and
    // (10.000001, 10.000001). The box is x 10 to 10.0000003, so (10.0000001, 20) is above it.
    let s = with_point(
        with_point(empty(), "p0000001", [10.0, 10.0]),
        "p0000002",
        [10.0000003, 10.0000003],
    );
    let mut d = Dim::new(s);
    d.click(9.9999, 9.9999).click(10.000001, 10.000001);
    assert_eq!(d.tool.preview().picks, vec![el("p0000001"), el("p0000002")]);
    d.click(30.0, 30.0);
    assert_eq!(d.messages, vec![Message::NoDistance]);
    assert_eq!(d.modify(), None);
    d.click(10.0000001, 20.0).escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("0"),
            driving: true
        }
    );
}

#[test]
fn level_points_are_horizontal_and_plumb_ones_vertical_wherever_the_pointer_is() {
    // FreeCAD's 76a84f63ab. p (10, 10) and q (40, 10 + 5e-8), level within 1e-7: with the
    // pointer off the box's corner (60, 50), and inside its line, `distance_x` 30. p and
    // q' (10 + 5e-8, 40), plumb: `distance_y` 30 off its corner. q'' (40, 10 + 2e-7), not
    // level: off the corner, `distance`, √(30² + (2e-7)²) = 30 to the nanometre.
    let level = |dy: f64| {
        with_point(
            with_point(empty(), "p0000001", [10.0, 10.0]),
            "p0000002",
            [40.0, 10.0 + dy],
        )
    };
    for at in [[60.0, 50.0], [25.0, 10.0], [-5.0, 10.0]] {
        let mut d = Dim::new(level(5e-8));
        d.click(10.0, 10.0)
            .click(40.0, 10.0)
            .click(at[0], at[1])
            .escape();
        assert_eq!(
            d.placed(),
            Form::DistanceX {
                a: el("p0000001"),
                b: el("p0000002"),
                value: mm("30"),
                driving: true
            },
            "{at:?}"
        );
    }
    let plumb = with_point(
        with_point(empty(), "p0000001", [10.0, 10.0]),
        "p0000002",
        [10.0 + 5e-8, 40.0],
    );
    let mut d = Dim::new(plumb);
    d.click(10.0, 10.0)
        .click(10.0, 40.0)
        .click(60.0, 50.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceY {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("30"),
            driving: true
        }
    );
    let mut d = Dim::new(level(2e-7));
    d.click(10.0, 10.0)
        .click(40.0, 10.0)
        .click(60.0, 50.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::Distance {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("30"),
            driving: true
        }
    );
}

#[test]
fn coincident_points_keep_their_pick_order() {
    // a (10, 10) and the circle about (10, 10), radius 5, its centre c: level and plumb, so
    // `distance_x`, 0, where neither is to the left: in the order picked. (10, 10) picks a,
    // whose ID sorts before c's; (15, 10) the circle, measured at its centre.
    let s = with_point(
        with_circle(empty(), "k0000001", [10.0, 10.0], 5.0),
        "a0000001",
        [10.0, 10.0],
    );
    let mut d = Dim::new(s);
    d.click(10.0, 10.0)
        .click(15.0, 10.0)
        .click(30.0, 30.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("a0000001"),
            b: el("c0000001"),
            value: mm("0"),
            driving: true
        }
    );
    d.click(15.0, 10.0)
        .click(10.0, 10.0)
        .click(30.0, 30.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("c0000001"),
            b: el("a0000001"),
            value: mm("0"),
            driving: true
        }
    );
}

// --- SD1: a point and a line; side ----------------------------------------------------

#[test]
fn a_points_distance_from_a_line_is_on_the_side_it_is_drawn() {
    // The line from (10, 0) to (50, 0) faces +x: (30, 7) is 7 to its left, (30, -4) 4 to its
    // right. The line drawn the other way, from (50, 0) to (10, 0), faces −x: (30, 7) is to
    // its right. The order picked doesn't matter.
    let s = with_point(
        with_point(
            with_line(empty(), "n0000001", [10.0, 0.0], [50.0, 0.0]),
            "p0000001",
            [30.0, 7.0],
        ),
        "p0000002",
        [30.0, -4.0],
    );
    let pld = |point: &str, value: &str, side| Form::PointLineDistance {
        point: el(point),
        line: el("n0000001"),
        value: mm(value),
        side,
        driving: true,
    };
    let mut d = Dim::new(s.clone());
    d.click(30.0, 7.0)
        .click(20.0, 0.0)
        .click(40.0, 20.0)
        .escape();
    assert_eq!(d.placed(), pld("p0000001", "7", LineSide::Left));
    d.click(20.0, 0.0)
        .click(30.0, -4.0)
        .click(40.0, -20.0)
        .escape();
    assert_eq!(d.placed(), pld("p0000002", "4", LineSide::Right));
    let mut reversed = s;
    let l = reversed.lines.first_mut().unwrap();
    std::mem::swap(&mut l.from, &mut l.to);
    let mut d = Dim::new(reversed);
    d.click(30.0, 7.0)
        .click(20.0, 0.0)
        .click(40.0, 20.0)
        .escape();
    assert_eq!(d.placed(), pld("p0000001", "7", LineSide::Right));
}

#[test]
fn a_point_on_the_line_has_no_side_and_places_nothing() {
    // The line's own end, (10, 0), and a point on its extension, (70, 0).
    let s = with_point(
        with_line(empty(), "n0000001", [10.0, 0.0], [50.0, 0.0]),
        "p0000001",
        [70.0, 0.0],
    );
    let mut d = Dim::new(s);
    d.click(10.0, 0.0).click(30.0, 0.0).click(30.0, 20.0);
    assert_eq!(d.modify(), None);
    d.escape().escape().click(70.0, 0.0).click(30.0, 0.0);
    assert_eq!(d.tool.preview().unavailable, Some(Message::NoDistance));
    d.click(30.0, 20.0);
    assert_eq!(d.messages, vec![Message::NoDistance, Message::NoDistance]);
    assert!(d.made.is_empty());
}

// --- SD1: to a centre by default ------------------------------------------------------

#[test]
fn a_circle_with_anything_else_is_measured_at_its_centre() {
    // A circle about (30, 20), radius 5, picked on its edge at (35, 20):
    // - with the line (10, 0)-(50, 0): its centre 20 to the line's left;
    // - with the point (30, 50), plumb with the centre: centre to point, vertically, 30
    //   (FreeCAD's 76a84f63ab: wherever the pointer is);
    // - with the circle about (60, 60), radius 4, picked at (64, 60): centre to centre,
    //   √(30² + 40²) = 50.
    let s = with_circle(
        with_circle(
            with_point(
                with_line(empty(), "n0000001", [10.0, 0.0], [50.0, 0.0]),
                "p0000001",
                [30.0, 50.0],
            ),
            "k0000001",
            [30.0, 20.0],
            5.0,
        ),
        "k0000002",
        [60.0, 60.0],
        4.0,
    );
    let mut d = Dim::new(s);
    d.click(35.0, 20.0)
        .click(20.0, 0.0)
        .click(40.0, 30.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("c0000001"),
            line: el("n0000001"),
            value: mm("20"),
            side: LineSide::Left,
            driving: true
        }
    );
    d.click(35.0, 20.0)
        .click(30.0, 50.0)
        .click(10.0, 70.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::DistanceY {
            a: el("c0000001"),
            b: el("p0000001"),
            value: mm("30"),
            driving: true
        }
    );
    d.click(35.0, 20.0)
        .click(64.0, 60.0)
        .click(0.0, 100.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::Distance {
            a: el("c0000001"),
            b: el("c0000002"),
            value: mm("50"),
            driving: true
        }
    );
}

// --- SD1: a centreline's near side; SD3 -----------------------------------------------

#[test]
fn a_point_and_a_centreline_give_its_distance_on_its_side_and_nothing_across() {
    // A construction line from (0, -10) to (0, 40), facing +y; p (12, 5) is 12 to its right
    // (facing +y, +x is right). The pointer on p's side, (20, 5): `point_line_distance` 12;
    // across, (-20, 5): a diameter, not offered (SD3). On the line itself, (0, 5): its side.
    let s = construction(
        with_point(
            with_line(empty(), "n0000001", [0.0, -10.0], [0.0, 40.0]),
            "p0000001",
            [12.0, 5.0],
        ),
        "n0000001",
    );
    let want = Form::PointLineDistance {
        point: el("p0000001"),
        line: el("n0000001"),
        value: mm("12"),
        side: LineSide::Right,
        driving: true,
    };
    let mut d = Dim::new(s.clone());
    d.click(12.0, 5.0).click(0.0, 20.0).to(-20.0, 5.0);
    assert_eq!(d.shown(), None);
    assert_eq!(
        d.tool.preview().unavailable,
        Some(Message::AcrossCentreline)
    );
    d.click(-20.0, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    assert_eq!(d.modify(), None);
    d.to(0.0, 5.0);
    assert_eq!(d.shown(), Some(want.clone()));
    d.click(20.0, 5.0).escape();
    assert_eq!(d.placed(), want);
    // The same line, not construction: the same distance, from either side.
    let mut plain = s;
    plain.lines[0].construction = false;
    let mut d = Dim::new(plain);
    d.click(12.0, 5.0)
        .click(0.0, 20.0)
        .click(-20.0, 5.0)
        .escape();
    assert_eq!(d.placed(), want);
}

#[test]
fn an_axis_is_a_centreline() {
    // p (12, 5) and the y axis (facing +y): 12 to its right; across it, (-5, 5), nothing.
    let mut d = Dim::new(with_point(empty(), "p0000001", [12.0, 5.0]));
    d.click(12.0, 5.0).click(0.2, 30.0).click(-5.0, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    d.click(20.0, 5.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000001"),
            line: Reference::YAxis,
            value: mm("12"),
            side: LineSide::Right,
            driving: true
        }
    );
}

#[test]
fn a_lock_on_a_centrelines_near_side_holds_across_it() {
    // Right-clicked at (20, 5) on p's side, then placed across at (-20, 5): the lock holds
    // the kind, the pointer only moves the dimension.
    let mut d = Dim::new(with_point(empty(), "p0000001", [12.0, 5.0]));
    d.click(12.0, 5.0).click(0.2, 30.0).right(20.0, 5.0);
    assert!(d.tool.preview().locked);
    d.click(-20.0, 5.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000001"),
            line: Reference::YAxis,
            value: mm("12"),
            side: LineSide::Right,
            driving: true
        }
    );
}

#[test]
fn only_the_origin_and_the_axes_constrain_nothing() {
    let mut d = Dim::new(empty());
    d.click(0.1, 0.1).click(40.0, 0.2).click(30.0, 30.0);
    assert_eq!(d.messages, vec![Message::FixedOnly]);
    d.escape()
        .escape()
        .click(40.0, 0.2)
        .click(0.2, 40.0)
        .click(30.0, 30.0);
    assert_eq!(d.messages, vec![Message::FixedOnly, Message::FixedOnly]);
    assert!(d.made.is_empty());
}

// --- SD1, SD5: angles by the pointer --------------------------------------------------

/// A (`n000000a`) from (10, 10) to (30, 10), facing +x, and B (`n000000b`) from (10, 10) to
/// (20, 20), facing 45°, each with its own points: they meet at (10, 10).
fn corner() -> Sketch {
    with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [30.0, 10.0]),
        "n000000b",
        [10.0, 10.0],
        [20.0, 20.0],
    )
}

#[test]
fn a_corner_from_one_points_angle_is_the_quadrant_either_pick_order() {
    // A from (10, 10) to (30, 10), B from (10, 10) to (20, 20): both leave the vertex, so
    // their along-rays run along them, A's 0°, B's 45°, θ = 45. The pointer at (25, 13),
    // 11.3°: between, `{A, B, 45}`. At (5, 20), 116.6°: after B, before −A (180°),
    // 180 − 45 = 135 from B's ray to −A: `{B, A, reversed, 135}`. At (5, 6), 218.7°:
    // opposite, the reflex 315 from B round to A: `{B, A, 315}`. At (20, 5), 333.4°: between
    // −B (225°) and A, 135, written as its vertical twin: `{B, A, reversed, 135}`. Picked B
    // first, the same pointer gives the same forms: the rays' order is the geometry's.
    for picks in [[[20.0, 10.0], [15.0, 15.0]], [[15.0, 15.0], [20.0, 10.0]]] {
        for (at, want) in [
            ([25.0, 13.0], angle("n000000a", "n000000b", false, "45")),
            ([5.0, 20.0], angle("n000000b", "n000000a", true, "135")),
            ([5.0, 6.0], angle("n000000b", "n000000a", false, "315")),
            ([20.0, 5.0], angle("n000000b", "n000000a", true, "135")),
        ] {
            let mut d = Dim::new(corner());
            d.click(picks[0][0], picks[0][1])
                .click(picks[1][0], picks[1][1])
                .click(at[0], at[1])
                .escape();
            assert_eq!(d.placed(), want, "{picks:?} {at:?}");
        }
    }
}

#[test]
fn lines_that_dont_share_a_point_take_the_ends_nearer_where_they_meet() {
    // FreeCAD's nearest-end rule. A (10, 10)-(30, 10) and B (40, 20)-(50, 30), on
    // y = x − 20, meet at (30, 10): A's `to` is there, so A's along-ray runs back, 180°; B's
    // `from` (40, 20) is nearer than its `to`, so B's runs along it, 45°. Counter-clockwise
    // B's then A's, θ = 135, A's against its line. The pointer at (20, 20), 135° round from
    // (30, 10): between, `{B, A, reversed, 135}`. At (45, 12), 7.6°: before B's ray, beside,
    // `{A, B, 45}`. At (28, 2), 256°: opposite, the reflex from A's ray round to B's,
    // `{A, B, reversed, 225}`.
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [30.0, 10.0]),
        "n000000b",
        [40.0, 20.0],
        [50.0, 30.0],
    );
    for (at, want) in [
        ([20.0, 20.0], angle("n000000b", "n000000a", true, "135")),
        ([45.0, 12.0], angle("n000000a", "n000000b", false, "45")),
        ([28.0, 2.0], angle("n000000a", "n000000b", true, "225")),
    ] {
        let mut d = Dim::new(s.clone());
        d.click(20.0, 10.0)
            .click(45.0, 25.0)
            .click(at[0], at[1])
            .escape();
        assert_eq!(d.placed(), want, "{at:?}");
    }
}

#[test]
fn a_line_and_an_axis_make_an_angle_and_a_skipped_box_rounds_it_to_the_nanodegree() {
    // The line (10, 10)-(30, 20) faces atan(1/2) = 26.565051177077989...°, to the nanodegree
    // 26.565051177. With the x axis, picked second, it meets it at (-10, 0); the pointer at
    // (60, 5), 4.1° from there, is in x-to-line's sweep: `{x_axis, line}` 26.565051177.
    let mut d = Dim::new(with_line(empty(), "n0000001", [10.0, 10.0], [30.0, 20.0]));
    d.click(20.0, 15.0).click(80.0, 0.2).click(60.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("26.565051177"));
    d.escape();
    assert_eq!(
        d.placed(),
        Form::Angle {
            a: Reference::XAxis,
            b: el("n0000001"),
            reversed: false,
            value: deg("26.565051177"),
            driving: true
        }
    );
}

#[test]
fn a_right_click_locks_the_angle_the_preview_shows() {
    // Locked at (25, 13) (45, A to B), then placed at (5, 20), which unlocked gives
    // `{B, A, reversed, 135}`.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0)
        .click(15.0, 15.0)
        .right(25.0, 13.0)
        .to(5.0, 20.0);
    assert!(d.tool.preview().locked);
    assert_eq!(
        d.shown(),
        Some(Form::Angle {
            a: el("n000000a"),
            b: el("n000000b"),
            reversed: false,
            value: deg("45"),
            driving: true
        })
    );
    d.click(5.0, 20.0).escape();
    assert_eq!(
        d.placed(),
        Form::Angle {
            a: el("n000000a"),
            b: el("n000000b"),
            reversed: false,
            value: deg("45"),
            driving: true
        }
    );
}

#[test]
fn a_right_click_locks_a_horizontal_distance() {
    // Above the box, (25, 45): `distance_x`, locked; placed inside it, (25, 20), where
    // unlocked it's `distance`: still `distance_x` 30.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0)
        .click(40.0, 30.0)
        .right(25.0, 45.0)
        .click(25.0, 20.0);
    d.escape();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("30"),
            driving: true
        }
    );
    // Unlocked, the same placement is `distance`.
    d.click(10.0, 10.0)
        .click(40.0, 30.0)
        .click(25.0, 20.0)
        .escape();
    assert_eq!(d.placed().type_name(), "distance");
}

// --- Fable's chain-corner angles (§3): the quadrant among the four rays -----------------

/// A chain's corner: a from (-10, 10) to (10, 10), facing +x; b from (10, 10) on to (20, 20),
/// facing 45°, sharing the point (10, 10) (`t000000a`, a's `to`, b's `from`).
fn chain() -> Sketch {
    let mut s = empty();
    s.points.push(point("f000000a", -10.0, 10.0));
    s.points.push(point("t000000a", 10.0, 10.0));
    s.points.push(point("t000000b", 20.0, 20.0));
    s.lines.push(line("n000000a", "f000000a", "t000000a"));
    s.lines.push(line("n000000b", "t000000a", "t000000b"));
    s
}

fn angle(a: &str, b: &str, reversed: bool, value: &str) -> Form {
    Form::Angle {
        a: el(a),
        b: el(b),
        reversed,
        value: deg(value),
        driving: true,
    }
}

#[test]
fn a_chain_corners_angle_is_the_quadrant_the_pointer_is_in() {
    // Fable's §3. The vertex V is the shared (10, 10). a's along-ray leaves the end nearer
    // V, its `to`, so runs against a: 180°; b's leaves its `from`, along b: 45°. The four
    // rays: b's 45°, a's 180°, and their opposites 225° and 0°.
    // - Inside the corner, between the along-rays, (5, 12) at 158°: 135, counter-clockwise
    //   from b's ray to a's, a's running against a: `{b, a, reversed, 135}`.
    // - Adjacent, between a's direction 0° and b's 45°, (20, 12) at 11°: 180 − 135 = 45,
    //   both rays along their lines: `{a, b, 45}`.
    // - Opposite, between 225° and 360°, (12, 5) at 292°: the reflex, 360 − 135 = 225, from
    //   a's ray (180°) round to b's (45°): `{a, b, reversed, 225}`.
    for (at, want) in [
        ([5.0, 12.0], angle("n000000b", "n000000a", true, "135")),
        ([20.0, 12.0], angle("n000000a", "n000000b", false, "45")),
        ([12.0, 5.0], angle("n000000a", "n000000b", true, "225")),
    ] {
        let mut d = Dim::new(chain());
        d.click(0.0, 10.0)
            .click(15.0, 15.0)
            .click(at[0], at[1])
            .escape();
        assert_eq!(d.placed(), want, "{at:?}");
    }
}

#[test]
fn the_vertex_is_a_shared_point_exactly() {
    // Two lines ending at one point Q (-46.25, -6.635): a from P (-44.2, 0.744), b from
    // R (-43.014, -40.929). Their crossing, worked out, is (-46.25, -6.634999999999999), a
    // hair off Q; the vertex is Q itself. Both along-rays leave Q back along their lines: a's
    // toward P (74.5°), b's toward R (275.4°), so b's first, θ = 159.1°, both against (no
    // `reversed`). The pointer exactly on Q is no direction, between: `{b, a}`, 159.1. From
    // the worked-out crossing, it would be a hair straight down, 270°: beside, `{a, b,
    // reversed}`.
    let mut s = empty();
    s.points.push(point("f000000a", -44.2, 0.744));
    s.points.push(point("q0000001", -46.25, -6.635));
    s.points.push(point("f000000b", -43.014, -40.929));
    s.lines.push(line("n000000a", "f000000a", "q0000001"));
    s.lines.push(line("n000000b", "f000000b", "q0000001"));
    let mut d = Dim::new(s);
    d.click(-45.225, -2.9455)
        .click(-44.632, -23.782)
        .click(-46.25, -6.635)
        .escape();
    let Form::Angle {
        a,
        b,
        reversed,
        value,
        ..
    } = d.placed()
    else {
        panic!("{:?}", d.placed());
    };
    assert_eq!((a, b, reversed), (el("n000000b"), el("n000000a"), false));
    assert!(
        (159.0..160.0).contains(&value.degrees()),
        "{}",
        value.degrees()
    );
}

#[test]
fn the_pointer_on_the_vertex_is_between_the_along_rays() {
    // a (10, 10)-(2, 4) and b (10, 10)-(12, 2), each from its own point at (10, 10): both
    // leave it, a's ray at 216.87° (down and left), b's at 284.04°, θ = acos(32 / (10√68))
    // = 67.166°. The pointer exactly on the vertex is no direction: between, `{a, b}`. (The
    // angle of a zero vector from a's ray reads atan2(+0, −0) = 180° here, which would be
    // beside.)
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [2.0, 4.0]),
        "n000000b",
        [10.0, 10.0],
        [12.0, 2.0],
    );
    let mut d = Dim::new(s);
    d.click(6.0, 7.0)
        .click(11.0, 6.0)
        .click(10.0, 10.0)
        .escape();
    let Form::Angle {
        a,
        b,
        reversed,
        value,
        ..
    } = d.placed()
    else {
        panic!("{:?}", d.placed());
    };
    assert_eq!((a, b, reversed), (el("n000000a"), el("n000000b"), false));
    assert!(
        (67.16..67.17).contains(&value.degrees()),
        "{}",
        value.degrees()
    );
}

// --- SD4: two parallel lines ----------------------------------------------------------

#[test]
fn two_parallel_lines_are_the_second_lines_from_to_the_first_line() {
    // A (10, 10)-(50, 10) and B (20, 30)-(60, 30), both facing +x. B picked second: its
    // `from`, (20, 30), is 20 to A's left. A picked second: A's `from`, (10, 10), is 20 to
    // B's right. With the x axis picked second, which has no `from`, the line's `from` (10,
    // 10) to the axis: 10 to its left.
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [50.0, 10.0]),
        "n000000b",
        [20.0, 30.0],
        [60.0, 30.0],
    );
    let mut d = Dim::new(s);
    d.click(30.0, 10.0)
        .click(40.0, 30.0)
        .click(70.0, 20.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("f000000b"),
            line: el("n000000a"),
            value: mm("20"),
            side: LineSide::Left,
            driving: true
        }
    );
    d.click(40.0, 30.0)
        .click(30.0, 10.0)
        .click(70.0, 20.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("f000000a"),
            line: el("n000000b"),
            value: mm("20"),
            side: LineSide::Right,
            driving: true
        }
    );
    d.click(30.0, 10.0)
        .click(80.0, 0.2)
        .click(70.0, 5.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("f000000a"),
            line: Reference::XAxis,
            value: mm("10"),
            side: LineSide::Left,
            driving: true
        }
    );
}

#[test]
fn lines_are_parallel_by_freecads_test_to_its_edge() {
    // A (10, 10)-(50, 10): direction (40, 0). B from (20, 30) to (60, 30 + e): direction
    // (40, e), and A × B = 40e. FreeCAD's test is 40e < 1e-9: e = 2e-11 gives 8e-10,
    // parallel, the distance SD4 writes, B's `from` 20 to A's left. e = 3e-11 gives 1.2e-9,
    // not parallel: an angle. A to B sweeps e/40 = 7.5e-13 rad; they meet where
    // 30 + e(x − 20)/40 = 10, x = 20 − 800/e ≈ −2.67e13, each line's `from` the nearer, so
    // both along-rays run along. The pointer at (70, 31) is 21/2.67e13 ≈ 7.9e-13 rad round
    // from A, past B's ray: beside, `{B, A, reversed}`, 180 less 4.3e-11°, 180 to the
    // nanodegree.
    let s = |e: f64| {
        with_line(
            with_line(empty(), "n000000a", [10.0, 10.0], [50.0, 10.0]),
            "n000000b",
            [20.0, 30.0],
            [60.0, 30.0 + e],
        )
    };
    let mut d = Dim::new(s(2e-11));
    d.click(30.0, 10.0)
        .click(40.0, 30.0)
        .click(70.0, 31.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("f000000b"),
            line: el("n000000a"),
            value: mm("20"),
            side: LineSide::Left,
            driving: true
        }
    );
    let mut d = Dim::new(s(3e-11));
    d.click(30.0, 10.0)
        .click(40.0, 30.0)
        .click(70.0, 31.0)
        .escape();
    assert_eq!(
        d.placed(),
        Form::Angle {
            a: el("n000000b"),
            b: el("n000000a"),
            reversed: true,
            value: deg("180"),
            driving: true
        }
    );
}

#[test]
fn two_lines_in_line_have_no_distance() {
    // A (10, 10)-(30, 10) and B (40, 10)-(60, 10): B's `from` is on A's line.
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [30.0, 10.0]),
        "n000000b",
        [40.0, 10.0],
        [60.0, 10.0],
    );
    let mut d = Dim::new(s);
    d.click(20.0, 10.0).click(50.0, 10.0).click(40.0, 30.0);
    assert_eq!(d.messages, vec![Message::NoDistance]);
    assert!(d.made.is_empty());
}

// --- Esc, picks, hover ----------------------------------------------------------------

#[test]
fn escape_undoes_the_last_pick_then_leaves_the_tool() {
    // A and B picked; Esc drops B, so a click on nothing places A's length, 20. Esc with
    // nothing picked leaves the tool.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(15.0, 15.0);
    assert_eq!(d.tool.preview().picks, vec![el("n000000a"), el("n000000b")]);
    d.escape();
    assert_eq!(d.tool.preview().picks, vec![el("n000000a")]);
    assert!(!d.left);
    d.click(20.0, 40.0).escape();
    assert_eq!(
        d.placed(),
        Form::Length {
            line: el("n000000a"),
            value: mm("20"),
            driving: true
        }
    );
    d.click(20.0, 10.0).escape();
    assert!(!d.left);
    d.escape();
    assert!(d.left);
}

#[test]
fn a_new_pick_unlocks_the_kind() {
    // A's length locked with A alone; B picked then: the pair's kind is the pointer's again,
    // and the preview says so.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).right(20.0, 40.0);
    assert!(d.tool.preview().locked);
    d.click(15.0, 15.0);
    assert!(!d.tool.preview().locked);
}

#[test]
fn smart_dimensions_messages_say_what_to_do() {
    for (message, text) in [
        (
            Message::NoDistance,
            "they're at no distance from each other: there's no distance to dimension",
        ),
        (
            Message::AcrossCentreline,
            "a diameter across a centreline isn't offered: place the dimension on the point's side for its distance",
        ),
        (
            Message::FixedOnly,
            "the origin and the axes are fixed: dimension a member of the sketch",
        ),
        (
            Message::NotANumber,
            "type a plain number, as a document writes one: no units, arithmetic, or expressions",
        ),
        (
            Message::NewParameter("width".to_owned()),
            "no parameter is named width: make it, then use it here",
        ),
        (
            Message::ValueRefused(Error::new(ErrorCode::InvalidInput, "1e400 is too large")),
            "1e400 is too large",
        ),
        (
            Message::DimensionChanged,
            "the sketch changed what the dimension measures: place it again",
        ),
        (
            Message::Solving,
            "the last dimension is still solving: place this one once it has",
        ),
        (
            Message::OfferOpen,
            "the last dimension over-defines the sketch: make it driven, leave it, or cancel it before placing another",
        ),
    ] {
        assert_eq!(message.text(), text);
    }
}

#[test]
fn escape_mid_click_drops_the_press_with_the_pick() {
    // A and B picked; pressed on nothing at (20, 40), Esc, released there: the release is no
    // click, so A's length isn't placed.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(15.0, 15.0);
    d.send(DimensionEvent::Press([20.0, 40.0]));
    d.escape();
    d.send(DimensionEvent::Release([20.0, 40.0]));
    assert_eq!(d.modify(), None);
    assert_eq!(d.tool.preview().picks, vec![el("n000000a")]);
}

#[test]
fn escape_undoes_a_lock_with_its_pick() {
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0).click(40.0, 30.0).right(25.0, 45.0);
    assert!(d.tool.preview().locked);
    d.escape();
    assert!(!d.tool.preview().locked);
    d.click(40.0, 30.0).click(25.0, 20.0).escape();
    assert_eq!(d.placed().type_name(), "distance");
}

#[test]
fn the_preview_shows_what_a_click_would_pick_and_points_before_curves() {
    // Over A's end (10, 10), which B shares the place of: the point the nearest, ties by
    // ID, the line's `from` point A's own; over A's middle, the line.
    let mut d = Dim::new(corner());
    d.to(10.1, 10.0);
    assert_eq!(d.tool.preview().hover, Some(el("f000000a")));
    d.to(20.0, 10.2);
    assert_eq!(d.tool.preview().hover, Some(el("n000000a")));
    d.to(20.0, 12.0);
    assert_eq!(d.tool.preview().hover, None);
}

// --- SD9: the Modify box --------------------------------------------------------------

/// A 50 mm line's length in the Modify box.
fn boxed() -> Dim {
    let mut d = Dim::new(with_line(empty(), "n0000001", [10.0, 10.0], [40.0, 50.0]));
    d.click(25.0, 30.0).click(60.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("50"));
    d
}

#[test]
fn the_box_refuses_what_is_no_value_in_the_commands_words_and_stays_open() {
    // Section 7 (docs/design/m7.0-parameters.md): text that's no number, no number and a
    // unit word, no expression, and no name (a reserved word in any case is none) gets
    // section 4.1's string refusal at the dimension's path, `constraints.<id>.value`, the ID
    // the box drew for its add (the counter's first, t0000101), as `set_field` words it.
    for text in [
        "", "  ", "10/3", "3+4", "-inf", "+5", "[10]", "10,5", "1_000", "\"10\"", "true", "TRUE",
        "pi", "mm", "sin", "10 10", "Width=50", "10 mm mm",
    ] {
        let mut d = boxed();
        d.typed(text).enter();
        let [Message::ValueRefused(error)] = d.messages.as_slice() else {
            panic!("{text:?}: {:?}", d.messages);
        };
        assert_eq!(
            (
                error.code(),
                error.feature(),
                error.parameter(),
                error.message(),
                error.suggestion(),
            ),
            (
                ErrorCode::InvalidInput,
                Some("s0000001"),
                Some("constraints.t0000101.value"),
                "constraints.t0000101.value is a string, not a length in millimetres or an expression",
                Some(
                    "write a number, such as 10.5, or an expression starting with =, such as \"=width / 2\""
                ),
            ),
            "{text:?}"
        );
        assert_eq!(d.modify().as_deref(), Some(text), "{text:?}");
        assert!(d.made.is_empty(), "{text:?}");
        // Still open: a number typed then is placed, as the ID the refusal named.
        d.typed("12").enter();
        assert_eq!(
            d.placed(),
            Form::Length {
                line: el("n0000001"),
                value: mm("12"),
                driving: true
            },
            "{text:?}"
        );
        assert_eq!(d.made[0].constraints[0].id, id("t0000101"), "{text:?}");
    }
}

#[test]
fn the_box_reads_a_number_and_a_unit_word_of_its_kind_as_the_plain_number() {
    // `6 mm` is 6; `1 in` 25.4; `2.5 cm` 25; `-0.001 m` -1, refused then by the gate as a
    // length at most 0; `0.5ft` 152.4; `1e1 mm` 10. Sent as numbers, never `"=6 mm"`.
    for (text, want) in [
        ("6 mm", "6"),
        (" 1 in ", "25.4"),
        ("2.5 cm", "25"),
        ("0.5ft", "152.4"),
        ("1e1 mm", "10"),
        ("0.001 m", "1"),
    ] {
        let mut d = boxed();
        d.typed(text).enter();
        assert_eq!(d.messages, vec![], "{text:?}");
        assert_eq!(
            d.placed(),
            Form::Length {
                line: el("n0000001"),
                value: mm(want),
                driving: true
            },
            "{text:?}"
        );
        assert_eq!(d.expressions, vec![BTreeMap::new()], "{text:?}");
    }
    // An angle's unit at a length: section 4.3's words for another unit, quoted as typed,
    // with no suggestion and no cause.
    let mut d = boxed();
    d.typed(" 90 deg ").enter();
    let [Message::ValueRefused(error)] = d.messages.as_slice() else {
        panic!("{:?}", d.messages);
    };
    assert_eq!(
        (
            error.feature(),
            error.parameter(),
            error.message(),
            error.cause(),
            error.suggestion()
        ),
        (
            Some("s0000001"),
            Some("constraints.t0000101.value"),
            "\"90 deg\" is an angle, and constraints.t0000101.value is a length",
            None,
            None
        )
    );
    assert!(d.made.is_empty());
}

#[test]
fn the_box_sends_an_expression_or_a_bare_name_as_the_dimensions_text() {
    // `w` 40 mm: `=w / 2` is placed as `=w / 2` (its canonical text), the form holding the
    // measured 50 until the gate works it out; `w` alone is `=w`; `=( w-8 )/2` is written
    // `=(w - 8) / 2`.
    for (text, want) in [
        ("=w / 2", "=w / 2"),
        ("w", "=w"),
        ("  w  ", "=w"),
        ("=( w-8 )/2", "=(w - 8) / 2"),
        ("=2 in", "=2 in"),
    ] {
        let mut d = boxed();
        d.parameters = vec![length_parameter("w", "40")];
        d.typed(text).enter();
        assert_eq!(d.messages, vec![], "{text:?}");
        assert_eq!(
            d.placed(),
            Form::Length {
                line: el("n0000001"),
                value: mm("50"),
                driving: true
            },
            "{text:?}"
        );
        assert_eq!(
            d.expressions,
            vec![BTreeMap::from([(id("t0000101"), want.to_owned())])],
            "{text:?}"
        );
        // What the add sends: the value its expression.
        let new = crate::command::NewMembers::with_expressions(
            d.made.last().unwrap(),
            d.expressions.last().unwrap(),
        )
        .unwrap();
        let json::Value::Array(items) = &new.constraints.value else {
            panic!("{new:?}");
        };
        let json::Value::Object(fields) = &items[0].value else {
            panic!("{new:?}");
        };
        let value = fields.iter().find(|f| f.key == "value").unwrap();
        assert_eq!(
            value.value.value,
            json::Value::String(want.to_owned()),
            "{text:?}"
        );
    }
    // An expression of another kind, or one that reads no name a parameter has, or doesn't
    // read: refused at the dimension's path, nothing placed.
    for (text, says) in [
        (
            "=90",
            "\"=90\" has no unit, and constraints.t0000101.value is a length",
        ),
        (
            "=w * 1 deg",
            "\"=w * 1 deg\" is a quantity in mm deg, and constraints.t0000101.value is a length",
        ),
        ("=w + v", "v"),
    ] {
        let mut d = boxed();
        d.parameters = vec![length_parameter("w", "40")];
        d.typed(text).enter();
        let [Message::ValueRefused(error)] = d.messages.as_slice() else {
            panic!("{text:?}: {:?}", d.messages);
        };
        assert_eq!(
            (error.feature(), error.parameter()),
            (Some("s0000001"), Some("constraints.t0000101.value")),
            "{text:?}"
        );
        assert!(error.message().contains(says), "{text:?}: {error:?}");
        assert!(d.made.is_empty(), "{text:?}");
    }
}

#[test]
fn a_name_no_parameter_has_is_offered_and_nothing_is_placed() {
    // `width`, `=width`, and `null` (no reserved word) with no parameter of that name.
    for (text, name) in [("width", "width"), ("=width", "width"), ("null", "null")] {
        let mut d = boxed();
        d.parameters = vec![length_parameter("w", "40")];
        d.typed(text).enter();
        assert_eq!(
            d.messages,
            vec![Message::NewParameter(name.to_owned())],
            "{text:?}"
        );
        assert!(d.made.is_empty(), "{text:?}");
        assert_eq!(d.modify().as_deref(), Some(text), "{text:?}");
    }
    // `null`, where a parameter has that name, reads as `=null`.
    let mut d = boxed();
    d.parameters = vec![length_parameter("null", "40")];
    d.typed("null").enter();
    assert_eq!(
        d.expressions,
        vec![BTreeMap::from([(id("t0000101"), "=null".to_owned())])]
    );
}

/// A `length` parameter `name` of `value` mm.
fn length_parameter(name: &str, value: &str) -> crate::document::Parameter {
    crate::document::Parameter {
        name: name.to_owned(),
        kind: crate::document::ParameterKind::Length,
        value: crate::document::ParameterValue::Length(mm(value)),
        note: None,
    }
}

#[test]
fn the_box_reads_a_number_as_the_document_does() {
    // JSON's numbers, with whitespace about them, and exponents read exactly.
    for (text, want) in [
        ("12.5", "12.5"),
        (" 7 ", "7"),
        ("1e1", "10"),
        ("1.05E1", "10.5"),
        ("2.5e-1", "0.25"),
        ("0.000001", "0.000001"),
        ("1000000", "1000000"),
    ] {
        let mut d = boxed();
        d.typed(text).enter();
        assert_eq!(d.messages, vec![], "{text:?}");
        assert_eq!(
            d.placed(),
            Form::Length {
                line: el("n0000001"),
                value: mm(want),
                driving: true
            },
            "{text:?}"
        );
    }
}

#[test]
fn the_box_refuses_what_the_reader_or_the_gate_refuses_in_their_words() {
    // Past a nanometre, past what a length holds, past a kilometre (the gate's driving
    // length), zero and negative for a length (above 0), and zero written with a minus.
    for (text, says) in [
        ("0.0000001", "0.0000001 has more than 6 decimals"),
        ("1e400", "1e400 is too large"),
        ("1e13", "1e13 is too large"),
        ("-0", "-0 is zero written with a minus sign"),
        (
            "1000000.000001",
            "but it must be above 0 and at most 1000000 mm",
        ),
        ("1e7", "but it must be above 0 and at most 1000000 mm"),
        ("0", "but it must be above 0 and at most 1000000 mm"),
        ("-5", "but it must be above 0 and at most 1000000 mm"),
    ] {
        let mut d = boxed();
        d.typed(text).enter();
        assert_eq!(d.messages.len(), 1, "{text:?}");
        let Message::ValueRefused(error) = &d.messages[0] else {
            panic!("{text:?}: {:?}", d.messages);
        };
        assert!(error.message().contains(says), "{text:?}: {error:?}");
        assert_eq!(d.modify().as_deref(), Some(text));
        assert!(d.made.is_empty());
    }
}

#[test]
fn an_angles_box_reads_degrees_to_the_nanodegree_signed_within_a_turn() {
    // The corner's 45°: -30 and 360 taken (signed, at most a turn), 360.000000001 and 400
    // refused by the gate, 1e-10 past a nanodegree by the reader.
    for (text, ok) in [
        ("-30", true),
        ("360", true),
        ("30.000000001", true),
        ("360.000000001", false),
        ("400", false),
        ("0.0000000001", false),
    ] {
        let mut d = Dim::new(corner());
        d.click(20.0, 10.0).click(15.0, 15.0).click(25.0, 13.0);
        assert_eq!(d.modify().as_deref(), Some("45"));
        d.typed(text).enter();
        if ok {
            assert_eq!(
                d.placed(),
                Form::Angle {
                    a: el("n000000a"),
                    b: el("n000000b"),
                    reversed: false,
                    value: deg(text),
                    driving: true
                },
                "{text}"
            );
        } else {
            assert!(d.made.is_empty(), "{text}");
            assert!(
                matches!(d.messages[..], [Message::ValueRefused(_)]),
                "{text}: {:?}",
                d.messages
            );
        }
    }
}

#[test]
fn a_diameter_may_be_two_kilometres() {
    // The gate's driving diameter: at most twice a kilometre.
    let mut d = Dim::new(with_circle(empty(), "k0000001", [0.0, 30.0], 7.0));
    d.click(7.0, 30.0)
        .click(20.0, 45.0)
        .typed("2000000")
        .enter();
    assert_eq!(
        d.placed(),
        Form::Diameter {
            curve: el("k0000001"),
            value: mm("2000000"),
            driving: true
        }
    );
    d.click(7.0, 30.0)
        .click(20.0, 45.0)
        .typed("2000000.000001")
        .enter();
    assert_eq!(d.made.len(), 1);
    assert!(matches!(d.messages[..], [Message::ValueRefused(_)]));
}

// --- SD2: a skipped box ---------------------------------------------------------------

#[test]
fn a_skipped_box_writes_the_measured_value_rounded_to_the_nanometre() {
    // (10, 10) to (11, 11): √2 = 1.41421356237..., to the nanometre 1.414214. Enter on the
    // untouched box writes the same.
    let s = with_line(empty(), "n0000001", [10.0, 10.0], [11.0, 11.0]);
    let want = Form::Length {
        line: el("n0000001"),
        value: Length::from_nm(1_414_214),
        driving: true,
    };
    let mut d = Dim::new(s.clone());
    d.click(10.5, 10.5).click(20.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("1.414214"));
    d.escape();
    assert_eq!(d.placed(), want);
    let mut d = Dim::new(s);
    d.click(10.5, 10.5).click(20.0, 5.0).enter();
    assert_eq!(d.placed(), want);
}

#[test]
fn a_skipped_box_whose_measure_the_gate_refuses_places_nothing_and_keeps_the_picks() {
    // Points 1.8 km apart: a driving distance is at most a kilometre. Skipped, nothing is
    // placed, the box closes, the picks stay; placed again, 500000 typed is taken.
    let s = with_point(
        with_point(empty(), "p0000001", [-900_000.0, 0.0]),
        "p0000002",
        [900_000.0, 0.0],
    );
    let mut d = Dim::new(s);
    d.click(-900_000.0, 0.0)
        .click(900_000.0, 0.0)
        .click(0.0, 50.0);
    assert_eq!(d.modify().as_deref(), Some("1800000"));
    d.escape();
    assert!(d.made.is_empty());
    assert_eq!(d.modify(), None);
    assert!(matches!(d.messages[..], [Message::ValueRefused(_)]));
    assert_eq!(d.tool.preview().picks.len(), 2);
    d.click(0.0, 50.0).typed("500000").enter();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("500000"),
            driving: true
        }
    );
}

// --- The sketch under the tool ---------------------------------------------------------

#[test]
fn a_pick_the_read_no_longer_has_is_dropped_and_the_box_closed() {
    let mut d = boxed();
    d.sketch = with_line(empty(), "n0000002", [10.0, 10.0], [40.0, 50.0]);
    d.typed("12");
    assert_eq!(d.modify(), None);
    assert!(d.tool.preview().picks.is_empty());
    d.enter();
    assert!(d.made.is_empty());
}

/// IDs `t0000001` unless it's taken, then `t0000002`, and so on: a source that gives the
/// same ID again unless told it's taken.
struct Lowest;

impl NewIds for Lowest {
    fn next(&mut self, taken: &dyn Fn(&ElementId) -> bool) -> Result<ElementId, Error> {
        (1..)
            .map(|n| id(&format!("t{n:07}")))
            .find(|id| !taken(id))
            .ok_or_else(|| Error::new(ErrorCode::Internal, "none"))
    }
}

#[test]
fn a_dimension_placed_before_a_read_shows_it_keeps_its_id_taken() {
    // Two lengths placed against the same read, the first unanswered: the second's ID isn't
    // the first's. Without the add kept, `Lowest` gives t0000001 twice.
    let sketch = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [30.0, 10.0]),
        "n000000b",
        [10.0, 40.0],
        [30.0, 40.0],
    );
    let sketch_id = sketch_id();
    let context = Context {
        sketch_id: &sketch_id,
        revision: Revision::OPENED,
        sketch: &sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let mut tool = SmartDimension::new();
    let mut ids = Lowest;
    let mut made = Vec::new();
    for (pick, place) in [([20.0, 10.0], [20.0, 20.0]), ([20.0, 40.0], [20.0, 50.0])] {
        for at in [pick, place] {
            tool.handle(&context, &mut ids, DimensionEvent::Press(at));
            tool.handle(&context, &mut ids, DimensionEvent::Release(at));
        }
        let out = tool.handle(&context, &mut ids, DimensionEvent::Escape);
        made.push(out.add.unwrap().constraints[0].id.clone());
        // No read of its revision comes: its offer dismissed, so the next is placed.
        tool.dismiss_offer();
    }
    assert_eq!(made, vec![id("t0000001"), id("t0000002")]);
}

#[test]
fn another_sketch_starts_the_tool_afresh() {
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0);
    let other = FeatureId::new("s0000002").unwrap();
    let context = Context {
        sketch_id: &other,
        revision: d.revision,
        sketch: &d.sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    d.tool
        .handle(&context, &mut d.ids, DimensionEvent::Move([50.0, 50.0]));
    assert!(d.tool.preview().picks.is_empty());
    assert!(!d.tool.busy());
}

#[test]
fn a_position_that_isnt_a_number_is_refused_and_changes_nothing() {
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0);
    for event in [
        DimensionEvent::Press([f64::NAN, 0.0]),
        DimensionEvent::Release([0.0, f64::INFINITY]),
        DimensionEvent::RightClick([f64::NAN, f64::NAN]),
        DimensionEvent::Move([f64::NEG_INFINITY, 0.0]),
    ] {
        let out = d.send(event.clone());
        assert_eq!(out.message, Some(Message::NotFinite), "{event:?}");
    }
    assert_eq!(d.tool.preview().picks, vec![el("n000000a")]);
}

#[test]
fn a_tolerance_that_isnt_a_positive_number_picks_only_what_is_exactly_there() {
    for tolerance in [f64::NAN, -1.0, 0.0] {
        let mut d = Dim::new(corner());
        d.tolerance = tolerance;
        d.click(20.0, 10.2);
        assert!(d.tool.preview().picks.is_empty(), "{tolerance}");
        d.click(20.0, 10.0);
        assert_eq!(d.tool.preview().picks, vec![el("n000000a")], "{tolerance}");
    }
}

#[test]
fn a_problem_the_gate_finds_elsewhere_is_the_cores_to_answer() {
    // The read holds a driving `length` of 0 on B (which no read would, but a merged one
    // might): the gate refuses that at B's constraint, not the new one, so A's length is
    // added and the core answers it.
    let mut sketch = corner();
    sketch.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::Length {
            line: el("n000000b"),
            value: Length::from_nm(0),
            driving: true,
        },
    });
    let sketch_id = sketch_id();
    let context = Context {
        sketch_id: &sketch_id,
        revision: Revision::OPENED,
        sketch: &sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let mut tool = SmartDimension::new();
    let mut ids = Counter::after(0);
    for at in [[20.0, 10.0], [20.0, 30.0]] {
        tool.handle(&context, &mut ids, DimensionEvent::Press(at));
        tool.handle(&context, &mut ids, DimensionEvent::Release(at));
    }
    let out = tool.handle(&context, &mut ids, DimensionEvent::Escape);
    assert_eq!(out.message, None);
    assert_eq!(
        out.add.unwrap().constraints[0].form,
        Form::Length {
            line: el("n000000a"),
            value: mm("20"),
            driving: true
        }
    );
    // Its own value refused is the tool's to say: the box stays open. (The first's offer
    // dismissed, as no read of its revision comes.)
    tool.dismiss_offer();
    for at in [[20.0, 10.0], [20.0, 30.0]] {
        tool.handle(&context, &mut ids, DimensionEvent::Press(at));
        tool.handle(&context, &mut ids, DimensionEvent::Release(at));
    }
    tool.handle(&context, &mut ids, DimensionEvent::Typed("0".to_owned()));
    let out = tool.handle(&context, &mut ids, DimensionEvent::Enter);
    assert_eq!(out.add, None);
    let Some(Message::ValueRefused(error)) = out.message else {
        panic!("{out:?}");
    };
    assert_eq!(error.parameter(), Some("constraints.t0000002.value"));
}

// --- Review #345: the box, the clicks, busy -------------------------------------------

/// p (30, 7) above the line from (10, 0) to (50, 0), facing +x.
fn point_over_line() -> Sketch {
    with_point(
        with_line(empty(), "n0000001", [10.0, 0.0], [50.0, 0.0]),
        "p0000001",
        [30.0, 7.0],
    )
}

#[test]
fn enter_on_an_untouched_box_places_the_measured_distance_from_a_line() {
    // B1: the box holds the value alone, "7", never the form's "7 left". The same for SD4's
    // lines (B's `from` 20 to A's left), a circle's centre and a line (20), and a centreline
    // (12 to its right).
    let mut d = Dim::new(point_over_line());
    d.click(30.0, 7.0).click(20.0, 0.0).click(40.0, 20.0);
    assert_eq!(d.modify().as_deref(), Some("7"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000001"),
            line: el("n0000001"),
            value: mm("7"),
            side: LineSide::Left,
            driving: true
        }
    );
    let parallel = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [50.0, 10.0]),
        "n000000b",
        [20.0, 30.0],
        [60.0, 30.0],
    );
    let mut d = Dim::new(parallel);
    d.click(30.0, 10.0).click(40.0, 30.0).click(70.0, 20.0);
    assert_eq!(d.modify().as_deref(), Some("20"));
    d.enter();
    assert_eq!(d.placed().type_name(), "point_line_distance");
    let circle_line = with_circle(
        with_line(empty(), "n0000001", [10.0, 0.0], [50.0, 0.0]),
        "k0000001",
        [30.0, 20.0],
        5.0,
    );
    let mut d = Dim::new(circle_line);
    d.click(35.0, 20.0).click(20.0, 0.0).click(40.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("20"));
    d.enter();
    assert_eq!(d.placed().type_name(), "point_line_distance");
    let mut d = Dim::new(centreline(12.0));
    d.click(12.0, 5.0).click(0.0, 20.0).click(20.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("12"));
    d.enter();
    assert_eq!(d.placed().type_name(), "point_line_distance");
}

/// A construction line from (0, -10) to (0, 40), facing +y, and p at (x, 5).
fn centreline(x: f64) -> Sketch {
    construction(
        with_point(
            with_line(empty(), "n0000001", [0.0, -10.0], [0.0, 40.0]),
            "p0000001",
            [x, 5.0],
        ),
        "n0000001",
    )
}

#[test]
fn an_untouched_box_follows_a_newer_read() {
    // R1: the line's end moved from (40, 50) to (70, 90) while the box is open: 60 across,
    // 80 up, 100 long. The untouched box now reads "100", and Enter places 100.
    let mut d = boxed();
    d.sketch.points[1].x = Coordinate::new(70.0).unwrap();
    d.sketch.points[1].y = Coordinate::new(90.0).unwrap();
    d.to(60.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("100"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::Length {
            line: el("n0000001"),
            value: mm("100"),
            driving: true
        }
    );
}

#[test]
fn a_typed_box_keeps_its_text_on_the_newest_side_and_order() {
    // R1: 5 typed for p's distance from the line, then p moved to (30, -7), below it: the
    // box keeps "5", and Enter places 5 on the line's right, the newest read's side.
    let mut d = Dim::new(point_over_line());
    d.click(30.0, 7.0)
        .click(20.0, 0.0)
        .click(40.0, 20.0)
        .typed("5");
    d.sketch.points[2].y = Coordinate::new(-7.0).unwrap();
    d.to(40.0, 20.0);
    assert_eq!(d.modify().as_deref(), Some("5"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000001"),
            line: el("n0000001"),
            value: mm("5"),
            side: LineSide::Right,
            driving: true
        }
    );
    // 20 typed for p (10, 10) and q (40, 30) horizontally, then q moved to (-20, 30), left
    // of p: the box keeps "20", and the order is q to p, so the value starts positive.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0)
        .click(40.0, 30.0)
        .click(25.0, 45.0)
        .typed("20");
    d.sketch.points[1].x = Coordinate::new(-20.0).unwrap();
    d.enter();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000002"),
            b: el("p0000001"),
            value: mm("20"),
            driving: true
        }
    );
}

#[test]
fn a_box_the_newer_read_leaves_no_dimension_closes_saying_why() {
    // R1: p moved onto the line, (30, 0): no distance. And p, measured from a centreline on
    // its side with the box placed at (20, 5), moved across it to (-12, 5): the box at
    // (20, 5) is then across, a diameter.
    let mut d = Dim::new(point_over_line());
    d.click(30.0, 7.0).click(20.0, 0.0).click(40.0, 20.0);
    d.sketch.points[2].y = Coordinate::new(0.0).unwrap();
    d.to(40.0, 20.0);
    assert_eq!(d.modify(), None);
    assert_eq!(d.messages, vec![Message::NoDistance]);
    d.enter();
    assert!(d.made.is_empty());
    let mut d = Dim::new(centreline(12.0));
    d.click(12.0, 5.0).click(0.0, 20.0).click(20.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("12"));
    d.sketch.points[2].x = Coordinate::new(-12.0).unwrap();
    d.typed("12");
    assert_eq!(d.modify(), None);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
}

#[test]
fn a_long_refused_number_is_cut_to_twenty_characters() {
    // 0.00000000000000000000000001 (28 characters) has more than 6 decimals: said as its
    // first 20, "0." and 18 zeros, then "…".
    let mut d = boxed();
    d.typed("0.00000000000000000000000001").enter();
    let Message::ValueRefused(error) = &d.messages[0] else {
        panic!("{:?}", d.messages);
    };
    assert_eq!(
        error.message(),
        "0.000000000000000000… has more than 6 decimals"
    );
}

#[test]
fn a_placing_click_may_land_on_something() {
    // T1: p and q picked, then a click on r (25, 45), above their box: it places, the
    // horizontal distance 30. The line picked, then clicked again: its length, 50.
    let mut d = Dim::new(with_point(two_points(), "p0000003", [25.0, 45.0]));
    d.click(10.0, 10.0).click(40.0, 30.0).click(25.0, 45.0);
    assert_eq!(
        d.shown(),
        Some(Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("30"),
            driving: true
        })
    );
    assert_eq!(d.modify().as_deref(), Some("30"));
    let mut d = Dim::new(with_line(empty(), "n0000001", [10.0, 10.0], [40.0, 50.0]));
    d.click(25.0, 30.0).click(25.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("50"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::Length {
            line: el("n0000001"),
            value: mm("50"),
            driving: true
        }
    );
}

#[test]
fn clicks_while_the_box_is_open_change_nothing() {
    // T2.
    let mut d = boxed();
    d.typed("12").click(60.0, 60.0).right(60.0, 60.0);
    assert_eq!(d.modify().as_deref(), Some("12"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::Length {
            line: el("n0000001"),
            value: mm("12"),
            driving: true
        }
    );
}

#[test]
fn busy_while_a_pick_a_press_or_the_box_is_held() {
    // T3.
    let mut d = Dim::new(corner());
    assert!(!d.tool.busy());
    d.click(20.0, 10.0);
    assert!(d.tool.busy());
    d.escape();
    assert!(!d.tool.busy());
    d.send(DimensionEvent::Press([50.0, 50.0]));
    assert!(d.tool.busy());
    d.send(DimensionEvent::Release([50.0, 50.0]));
    assert!(!d.tool.busy());
    d.click(20.0, 10.0).click(20.0, 40.0).escape();
    assert!(d.tool.busy(), "the box open");
    d.escape();
    assert!(d.left);
    assert!(!d.tool.busy());
}

#[test]
fn an_angle_is_about_where_the_lines_meet_in_x() {
    // T4, adjusted to §3: A (0, 0)-(10, 0) and B (110, 10)-(120, 20), on y = x − 100, meet
    // at (100, 0). A's `to` (10, 0) is the nearer end, so A's along-ray runs back, 180°; B's
    // `from`, along it, 45°: θ = 135, A's against. The pointer at (99, 0.5), 153.4° round
    // from (100, 0): between, `{B, A, reversed, 135}` (SD5 had the reflex, `{B, A, 315}`); at
    // (101, 0.5), 26.6°: beside, `{A, B, 45}`, as before.
    let s = with_line(
        with_line(empty(), "n000000a", [0.0, 0.0], [10.0, 0.0]),
        "n000000b",
        [110.0, 10.0],
        [120.0, 20.0],
    );
    for (at, want) in [
        ([99.0, 0.5], angle("n000000b", "n000000a", true, "135")),
        ([101.0, 0.5], angle("n000000a", "n000000b", false, "45")),
    ] {
        let mut d = Dim::new(s.clone());
        d.click(5.0, 0.0)
            .click(115.0, 15.0)
            .click(at[0], at[1])
            .escape();
        assert_eq!(d.placed(), want, "{at:?}");
    }
}

#[test]
fn crossing_lines_take_their_ends_by_freecads_tie() {
    // A (10, 20)-(30, 20) and B (10, 10)-(30, 30) cross at (20, 20), each at its middle:
    // each end as near, so FreeCAD's rule (its start only where strictly nearer) takes each
    // `to`, and both along-rays run back: A's 180°, B's 225°, θ = 45, both against (no
    // `reversed`). The pointer at (12, 18), 194°: between, `{A, B, 45}`. At (28, 22), 14°:
    // opposite, which crossing lines draw as θ too (Fable's §4), `{A, B, 45}`. At (12, 25),
    // 148°, and (28, 15), 328°: beside, `{B, A, reversed, 135}`.
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 20.0], [30.0, 20.0]),
        "n000000b",
        [10.0, 10.0],
        [30.0, 30.0],
    );
    for (at, want) in [
        ([12.0, 18.0], angle("n000000a", "n000000b", false, "45")),
        ([28.0, 22.0], angle("n000000a", "n000000b", false, "45")),
        ([12.0, 25.0], angle("n000000b", "n000000a", true, "135")),
        ([28.0, 15.0], angle("n000000b", "n000000a", true, "135")),
    ] {
        // Either pick order: the crossing test holds whichever sign `crossed` takes.
        for picks in [[[14.0, 20.0], [26.0, 26.0]], [[26.0, 26.0], [14.0, 20.0]]] {
            let mut d = Dim::new(s.clone());
            d.click(picks[0][0], picks[0][1])
                .click(picks[1][0], picks[1][1])
                .click(at[0], at[1])
                .escape();
            assert_eq!(d.placed(), want, "{picks:?} {at:?}");
        }
    }
}

#[test]
fn crossing_lines_read_their_angle_or_its_supplement_in_every_sector() {
    // Fable's §4, with no tie: A (10, 20)-(31, 20) and B (10, 10)-(31, 31) cross at
    // (20, 20), each `from` the nearer end (10 against 11, √200 against √242), so both
    // along-rays run along: A's 0°, B's 45°, θ = 45. Every sector reads θ or 180 − θ, never
    // a reflex: (28, 22) at 14°, between, `{A, B, 45}`; (12, 25) at 148°, beside,
    // `{B, A, reversed, 135}`; (12, 18) at 194°, opposite, θ again, `{A, B, 45}` (the
    // quadrant rule alone would give the reflex `{B, A, 315}`); (28, 15) at 328°, beside,
    // `{B, A, reversed, 135}`.
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 20.0], [31.0, 20.0]),
        "n000000b",
        [10.0, 10.0],
        [31.0, 31.0],
    );
    for (at, want) in [
        ([28.0, 22.0], angle("n000000a", "n000000b", false, "45")),
        ([12.0, 25.0], angle("n000000b", "n000000a", true, "135")),
        ([12.0, 18.0], angle("n000000a", "n000000b", false, "45")),
        ([28.0, 15.0], angle("n000000b", "n000000a", true, "135")),
    ] {
        // Either pick order: the crossing test holds whichever sign `crossed` takes.
        for picks in [[[14.0, 20.0], [26.0, 26.0]], [[26.0, 26.0], [14.0, 20.0]]] {
            let mut d = Dim::new(s.clone());
            d.click(picks[0][0], picks[0][1])
                .click(picks[1][0], picks[1][1])
                .click(at[0], at[1])
                .escape();
            assert_eq!(d.placed(), want, "{picks:?} {at:?}");
        }
    }
}

#[test]
fn a_crossing_a_nanometre_inside_an_end_counts_and_one_outside_doesnt() {
    // Main's exact test. A (10, 20)-(30, 20), and B upright at x = 30 ∓ 1 nm, from y 10 to
    // 31, meeting A at (x, 20). A's `to` is the nearer end, so A's along-ray runs back,
    // 180°; B's `from`, 90°. B's ray first, θ = 90, A's against. The pointer at (35, 15), 315°
    // round, is opposite. 1 nm inside A's end, the lines cross: θ, `{B, A, reversed, 90}`.
    // 1 nm outside it, they don't: the reflex from A's ray round to B's,
    // `{A, B, reversed, 270}`.
    for (x, want) in [
        (29.999999, angle("n000000b", "n000000a", true, "90")),
        (30.000001, angle("n000000a", "n000000b", true, "270")),
        // One ulp either side of 30: 21(x − 10) is 419.99999999999994 below 420, inside,
        // and 420.00000000000006 above it, outside. No tolerance, however small.
        (
            29.999999999999996,
            angle("n000000b", "n000000a", true, "90"),
        ),
        (
            30.000000000000004,
            angle("n000000a", "n000000b", true, "270"),
        ),
    ] {
        let s = with_line(
            with_line(empty(), "n000000a", [10.0, 20.0], [30.0, 20.0]),
            "n000000b",
            [x, 10.0],
            [x, 31.0],
        );
        let mut d = Dim::new(s);
        d.click(20.0, 20.0)
            .click(x, 25.0)
            .click(35.0, 15.0)
            .escape();
        assert_eq!(d.placed(), want, "{x}");
    }
}

#[test]
fn lines_that_only_meet_keep_the_quadrant_rule_opposite() {
    // Strictly inside both is exact: where the vertex is on one line's end, behind its start,
    // or on an axis, they don't cross, and the sector opposite the along-rays reads the
    // reflex. A is (10, 10)-(30, 10) in the first three.
    // - B from (30, 20) to A's middle (20, 10): B's `to` there, its ray back, 45°; A's tie,
    //   its `to`, 180°. θ = 135, both against. At (22.5, 5.67), 300°, opposite:
    //   `{A, B, 225}`.
    // - B from A's middle (20, 10) to (30, 0): its `from` there, 315°; A's 180°. θ = 135
    //   (A's first), A's against. At (22.5, 14.33), 60°, opposite: `{B, A, reversed, 225}`.
    // - B from (20, 15) to (30, 25), on y = x − 5, meeting A at (15, 10), half B's length
    //   behind its start: A's `from` nearer, 0°; B's `from`, 45°. θ = 45. At (10.3, 8.29),
    //   200°, opposite: `{B, A, 315}`.
    // - The line (-9.5, -10)-(11.5, 11), on y = x − 0.5, across the x axis at (0.5, 0),
    //   within one unit of the origin: its `from` nearer, 45°; the axis's +x. θ = 45. At
    //   (-4.2, -1.71), 200°, opposite: `{line, x_axis, 315}`.
    let a = || with_line(empty(), "n000000a", [10.0, 10.0], [30.0, 10.0]);
    let x_axis = Reference::XAxis;
    let cases = vec![
        (
            with_line(a(), "n000000b", [30.0, 20.0], [20.0, 10.0]),
            [[14.0, 10.0], [25.0, 15.0]],
            [22.5, 5.67],
            angle("n000000a", "n000000b", false, "225"),
        ),
        (
            with_line(a(), "n000000b", [20.0, 10.0], [30.0, 0.0]),
            [[14.0, 10.0], [25.0, 5.0]],
            [22.5, 14.33],
            angle("n000000b", "n000000a", true, "225"),
        ),
        (
            with_line(a(), "n000000b", [20.0, 15.0], [30.0, 25.0]),
            [[14.0, 10.0], [25.0, 20.0]],
            [10.3, 8.29],
            angle("n000000b", "n000000a", false, "315"),
        ),
        (
            with_line(empty(), "n0000001", [-9.5, -10.0], [11.5, 11.0]),
            [[5.0, 4.5], [40.0, 0.2]],
            [-4.2, -1.71],
            Form::Angle {
                a: el("n0000001"),
                b: x_axis,
                reversed: false,
                value: deg("315"),
                driving: true,
            },
        ),
    ];
    for (s, picks, at, want) in cases {
        let mut d = Dim::new(s);
        d.click(picks[0][0], picks[0][1])
            .click(picks[1][0], picks[1][1])
            .click(at[0], at[1])
            .escape();
        assert_eq!(d.placed(), want, "{picks:?} {at:?}");
    }
}

#[test]
fn lines_ending_at_one_place_dont_cross() {
    // A (8.425, 40.42)-(18.198, 42.895) and B (35.64, 49.099)-(18.198, 42.895) both end at
    // Q (18.198, 42.895): at one point the two share, or each `to` a point of its own there.
    // Either way they meet at an end, so they don't cross, though their crosses round (each
    // -17.462741999999906 against -17.462741999999913) to strictly inside both: the vertex
    // is found where an end of one is where an end of the other is, by coordinates, so a
    // single point and two coincident points run the same code. Both rays leave Q back
    // along their lines: B's to (35.64, 49.099), atan2(6.204, 17.442) = 19.5801245°; A's to
    // (8.425, 40.42), atan2(-2.475, -9.773) = 194.2112992°. B's first, θ = 174.6311746°,
    // both against. The pointer at (19.066, 37.971), 280° round from Q, is opposite: the
    // reflex, 360 − θ = 185.368825354, from A's ray round to B's: `{A, B, 185.368825354}`.
    for one_point in [true, false] {
        let b_end = if one_point { "t000000a" } else { "t000000b" };
        let mut s = empty();
        s.points.push(point("f000000a", 8.425, 40.42));
        s.points.push(point("t000000a", 18.198, 42.895));
        s.points.push(point("f000000b", 35.64, 49.099));
        if !one_point {
            s.points.push(point("t000000b", 18.198, 42.895));
        }
        s.lines.push(line("n000000a", "f000000a", "t000000a"));
        s.lines.push(line("n000000b", "f000000b", b_end));
        let mut d = Dim::new(s);
        d.click(13.3115, 41.6575)
            .click(26.919, 45.997)
            .click(19.066, 37.971)
            .escape();
        assert_eq!(
            d.placed(),
            angle("n000000a", "n000000b", false, "185.368825354"),
            "one point: {one_point}"
        );
    }
}

/// The point `length` from `from` at `deg`°.
fn toward(from: Xy, deg: f64, length: f64) -> Xy {
    let a = deg.to_radians();
    [
        from[0] + length * libm::cos(a),
        from[1] + length * libm::sin(a),
    ]
}

/// The slanted T's line A, (0, 0) to (7, 3), and B from `start`, perpendicular to A, to
/// its left (or right), 0.5 of (-3, 7) (or (3, -7)) long; B's start held on A by `on`, or
/// not.
fn slanted_t(start: Xy, left: bool, held: bool) -> Sketch {
    let off = if left { [-1.5, 3.5] } else { [1.5, -3.5] };
    let mut s = with_line(
        with_line(empty(), "n000000a", [0.0, 0.0], [7.0, 3.0]),
        "n000000b",
        start,
        [start[0] + off[0], start[1] + off[1]],
    );
    if held {
        s.constraints.push(SketchConstraint {
            id: id("k0000001"),
            form: Form::On {
                point: el("f000000b"),
                curve: el("n000000a"),
            },
        });
    }
    s
}

#[test]
fn a_slanted_t_held_on_its_line_never_crosses() {
    // Main's ruling: structure first. A (0, 0)-(7, 3) at φ = atan2(3, 7) = 23.2°; B starts
    // at A's k-th ninth, (7k/9, 3k/9), held there by `on`, and leaves perpendicular, to the
    // left (φ + 90) or the right (φ − 90). B's along-ray runs along it; A's from its
    // nearer end: `from` for k ≤ 4, `to` (φ + 180) for k ≥ 5. θ = 90 throughout. The
    // pointer 3 from B's start in the sector opposite the along-rays reads the reflex,
    // 270, never θ, though the bare cross test calls five of these crossing, as B's start
    // rounds a hair to one side of A or the other (k = 1, 2, 4, 8 left, k = 5 right):
    // - left, k ≤ 4: rays A φ, B φ + 90; opposite at φ + 225: `{B, A, 270}`;
    // - left, k ≥ 5: B φ + 90, A φ + 180, A's against; opposite at φ + 315:
    //   `{A, B, reversed, 270}`;
    // - right, k ≤ 4: B φ − 90, A φ; opposite at φ + 135: `{A, B, 270}`;
    // - right, k ≥ 5: A φ + 180, B φ + 270, A's against; opposite at φ + 45:
    //   `{B, A, reversed, 270}`.
    // Picked either way round: an end of the line picked first held on the second, or of the
    // second on the first.
    let phi = libm::atan2(3.0, 7.0).to_degrees();
    for k in 1..=8 {
        let start = [7.0 * f64::from(k) / 9.0, 3.0 * f64::from(k) / 9.0];
        let near_from = k <= 4;
        for left in [true, false] {
            let (turn, want) = match (left, near_from) {
                (true, true) => (225.0, angle("n000000b", "n000000a", false, "270")),
                (true, false) => (315.0, angle("n000000a", "n000000b", true, "270")),
                (false, true) => (135.0, angle("n000000a", "n000000b", false, "270")),
                (false, false) => (45.0, angle("n000000b", "n000000a", true, "270")),
            };
            let at = toward(start, phi + turn, 3.0);
            // A picked well away from B's start, B at its middle.
            let along_a = if near_from { 0.8 } else { 0.2 };
            let pick_a = [7.0 * along_a, 3.0 * along_a];
            let pick_b = if left {
                [start[0] - 0.75, start[1] + 1.75]
            } else {
                [start[0] + 0.75, start[1] - 1.75]
            };
            for picks in [[pick_a, pick_b], [pick_b, pick_a]] {
                let mut d = Dim::new(slanted_t(start, left, true));
                d.click(picks[0][0], picks[0][1])
                    .click(picks[1][0], picks[1][1])
                    .click(at[0], at[1])
                    .escape();
                assert_eq!(d.placed(), want, "k {k}, left {left}, {picks:?}");
            }
        }
    }
}

#[test]
fn a_t_held_at_a_lines_middle_never_crosses() {
    // A (0.1, 0.1)-(2.3, 5.9), at φ; B from A's middle M, held there by `midpoint` (the line
    // tool's middle snap), or by a `symmetric` of A's two ends about B's start, which holds
    // it at the middle as well; B leaves to the left, perpendicular, to M + (-2.9, 1.1), half
    // of A's direction turned. M's coordinates round so that the bare cross test calls them
    // crossing. Held, they never cross. A's own ends are equally near M, so which way A's
    // along-ray runs is the distances' rounding; either way B's runs along it (φ + 90), and
    // of the two sectors φ + 225 and φ + 315 either side of B's opposite, one is opposite
    // the along-rays, the reflex 270, and the other beside, 90. Were they crossing, the
    // opposite one would read θ, 90, too.
    let (p, q) = ([0.1, 0.1], [2.3, 5.9]);
    let d = [q[0] - p[0], q[1] - p[1]];
    let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    let holds = [
        Form::Midpoint {
            point: el("f000000b"),
            line: el("n000000a"),
        },
        Form::Symmetric {
            a: el("f000000a"),
            b: el("t000000a"),
            about: el("f000000b"),
        },
        Form::Symmetric {
            a: el("t000000a"),
            b: el("f000000a"),
            about: el("f000000b"),
        },
    ];
    let pick_a = [p[0] + d[0] * 0.15, p[1] + d[1] * 0.15];
    let pick_b = [m[0] - d[1] * 0.25, m[1] + d[0] * 0.25];
    for (hold, picks) in holds
        .into_iter()
        .flat_map(|hold| [[pick_a, pick_b], [pick_b, pick_a]].map(|picks| (hold.clone(), picks)))
    {
        let mut s = with_line(
            with_line(empty(), "n000000a", p, q),
            "n000000b",
            m,
            [m[0] - d[1] * 0.5, m[1] + d[0] * 0.5],
        );
        s.constraints.push(SketchConstraint {
            id: id("k0000001"),
            form: hold.clone(),
        });
        let phi = libm::atan2(d[1], d[0]).to_degrees();
        let mut values: Vec<String> = [225.0, 315.0]
            .into_iter()
            .map(|turn| {
                let at = toward(m, phi + turn, 2.0);
                let mut dim = Dim::new(s.clone());
                dim.click(picks[0][0], picks[0][1])
                    .click(picks[1][0], picks[1][1])
                    .click(at[0], at[1])
                    .escape();
                match dim.placed() {
                    Form::Angle { value, .. } => value.to_string(),
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        values.sort();
        assert_eq!(values, ["270", "90"], "{hold:?} {picks:?}");
    }
}

#[test]
fn only_a_hold_of_one_lines_end_on_the_other_ties_them() {
    // A (10, 10)-(20, 10) and B (15, 5)-(15, 15) truly cross at (15, 10), each at its
    // middle, so each `to` (FreeCAD's tie): A's ray 180°, B's 270°, θ = 90, both against.
    // The pointer at (18, 13), 45°, is opposite: crossing, θ, `{A, B, 90}`. Holds that tie
    // nothing between them leave it so:
    // - a point P (12, 10) of its own held `on` A (not an end of B);
    // - B's `to` held `on` a circle about (15, 20), radius 5 (not on A);
    // - a point P (15, 10) of its own held at A's middle by `symmetric` of A's ends (not an
    //   end of B);
    // - B's `to` (15, 15) the middle of A's `from` (10, 10) and a point Z (20, 20) by
    //   `symmetric` (not of A's two ends);
    // - a point P (15, 10) of its own held at A's middle by `midpoint` (not an end of B);
    // - B's `to` (15, 15) held at the middle of a third line C (10, 15)-(20, 15) by
    //   `midpoint` (not A's).
    let crossing = || {
        with_line(
            with_line(empty(), "n000000a", [10.0, 10.0], [20.0, 10.0]),
            "n000000b",
            [15.0, 5.0],
            [15.0, 15.0],
        )
    };
    let mut on_a = with_point(crossing(), "p0000001", [12.0, 10.0]);
    on_a.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::On {
            point: el("p0000001"),
            curve: el("n000000a"),
        },
    });
    let mut on_circle = with_circle(crossing(), "k0000002", [15.0, 20.0], 5.0);
    on_circle.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::On {
            point: el("t000000b"),
            curve: el("k0000002"),
        },
    });
    let mut about_p = with_point(crossing(), "p0000001", [15.0, 10.0]);
    about_p.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::Symmetric {
            a: el("f000000a"),
            b: el("t000000a"),
            about: el("p0000001"),
        },
    });
    let mut half_on_a = with_point(crossing(), "z0000001", [20.0, 20.0]);
    half_on_a.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::Symmetric {
            a: el("f000000a"),
            b: el("z0000001"),
            about: el("t000000b"),
        },
    });
    let mut middle_p = with_point(crossing(), "p0000001", [15.0, 10.0]);
    middle_p.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::Midpoint {
            point: el("p0000001"),
            line: el("n000000a"),
        },
    });
    let mut middle_c = with_line(crossing(), "n000000c", [10.0, 15.0], [20.0, 15.0]);
    middle_c.constraints.push(SketchConstraint {
        id: id("k0000001"),
        form: Form::Midpoint {
            point: el("t000000b"),
            line: el("n000000c"),
        },
    });
    for s in [on_a, on_circle, about_p, half_on_a, middle_p, middle_c] {
        let mut d = Dim::new(s.clone());
        d.click(17.0, 10.0)
            .click(15.0, 7.0)
            .click(18.0, 13.0)
            .escape();
        assert_eq!(
            d.placed(),
            angle("n000000a", "n000000b", false, "90"),
            "{:?}",
            s.constraints
        );
    }
}

#[test]
fn a_t_merely_near_its_line_is_geometry() {
    let phi = libm::atan2(3.0, 7.0).to_degrees();
    // B from A's fourth ninth, (28/9, 12/9), to the left, with no `on`: the sketch doesn't
    // tie them, so the cross test decides, on the bits. B's start rounds 1.8e-15 to A's
    // left, inside B, so they cross: the sector opposite (φ + 225) reads θ, `{A, B, 90}`.
    let start = [7.0 * 4.0 / 9.0, 3.0 * 4.0 / 9.0];
    let at = toward(start, phi + 225.0, 3.0);
    let mut d = Dim::new(slanted_t(start, true, false));
    d.click(5.6, 2.4)
        .click(start[0] - 0.75, start[1] + 1.75)
        .click(at[0], at[1])
        .escape();
    assert_eq!(d.placed(), angle("n000000a", "n000000b", false, "90"));
}

#[test]
fn a_right_click_locks_a_quadrant_beside_the_along_rays() {
    // The corner: at (5, 20), beside, `{B, A, reversed, 135}`, locked; placed at (25, 13),
    // where unlocked it's `{A, B, 45}`: the reversed 135 is kept.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(15.0, 15.0).right(5.0, 20.0);
    assert!(d.tool.preview().locked);
    d.click(25.0, 13.0).escape();
    assert_eq!(d.placed(), angle("n000000b", "n000000a", true, "135"));
}

#[test]
fn a_line_ending_on_anothers_middle_takes_the_others_to_end() {
    // A T: A (10, 10)-(30, 10) and B from A's middle (20, 10) to (30, 20). B's `from` is the
    // vertex, along it, 45°; A's ends are as near, so its `to` (FreeCAD's tie), 180°.
    // θ = 135, A's against. The pointer at (14, 5), 219.8°: after A's ray, beside,
    // `{A, B, 45}`. And, B ending on A, the lines don't cross (the vertex is inside A, not
    // B), so the sector opposite the along-rays keeps the quadrant rule's reflex: at
    // (22.5, 5.67), 300°, from A's ray round to B's, `{A, B, reversed, 225}`.
    let s = with_line(
        with_line(empty(), "n000000a", [10.0, 10.0], [30.0, 10.0]),
        "n000000b",
        [20.0, 10.0],
        [30.0, 20.0],
    );
    for (at, want) in [
        ([14.0, 5.0], angle("n000000a", "n000000b", false, "45")),
        ([22.5, 5.67], angle("n000000a", "n000000b", true, "225")),
    ] {
        let mut d = Dim::new(s.clone());
        d.click(14.0, 10.0)
            .click(25.0, 15.0)
            .click(at[0], at[1])
            .escape();
        assert_eq!(d.placed(), want, "{at:?}");
    }
}

#[test]
fn a_line_against_an_axis_is_measured_by_the_quadrant_too() {
    // The line (10, 10)-(0, 20), on y = 20 − x, meets the x axis at (20, 0); its `from` is
    // nearer, so its along-ray runs along it, 135°; the axis's, +x. θ = 135. The pointer at
    // (20, 5), 90°: between, `{x_axis, line, 135}`. At (5, 5), 161.6°: beside, SolidWorks'
    // "45 from horizontal", from the line's ray to −x: `{line, x_axis, reversed, 45}`, the
    // axis taken the other way. At (17, -9), 251.6°, opposite (between −x, 180°, and the
    // line's opposite, 315°): the reflex from the line's ray round to +x,
    // `{line, x_axis, 225}`. (The axis's ray is its own direction, whichever way the vertex
    // lies along it.)
    let s = with_line(empty(), "n0000001", [10.0, 10.0], [0.0, 20.0]);
    for (at, a, b, reversed, value) in [
        ([20.0, 5.0], "x_axis", "n0000001", false, "135"),
        ([5.0, 5.0], "n0000001", "x_axis", true, "45"),
        ([17.0, -9.0], "n0000001", "x_axis", false, "225"),
    ] {
        let mut d = Dim::new(s.clone());
        d.click(5.0, 15.0)
            .click(40.0, 0.2)
            .click(at[0], at[1])
            .escape();
        let reference = |text: &str| Reference::new(text).unwrap();
        assert_eq!(
            d.placed(),
            Form::Angle {
                a: reference(a),
                b: reference(b),
                reversed,
                value: deg(value),
                driving: true
            },
            "{at:?}"
        );
    }
}

#[test]
fn the_origin_is_picked_where_its_nearer_than_a_point_and_a_point_on_it_otherwise() {
    // T5. p (0.3, 0.3): at (0.1, 0.1) the origin is 0.14 away, p 0.28: the origin. At
    // (0.25, 0.25), p is nearer. A point exactly at (0, 0) is picked there, not the origin.
    let mut d = Dim::new(with_point(empty(), "p0000001", [0.3, 0.3]));
    d.click(0.1, 0.1);
    assert_eq!(d.tool.preview().picks, vec![Reference::Origin]);
    d.escape().click(0.25, 0.25);
    assert_eq!(d.tool.preview().picks, vec![el("p0000001")]);
    let mut d = Dim::new(with_point(empty(), "p0000001", [0.0, 0.0]));
    d.click(0.0, 0.0);
    assert_eq!(d.tool.preview().picks, vec![el("p0000001")]);
}

#[test]
fn a_point_on_a_centrelines_left_is_measured_from_its_left() {
    // T5. p (-12, 5), left of the construction line facing +y: 12 to its left with the
    // pointer at (-20, 5); at (20, 5), across, nothing.
    let mut d = Dim::new(centreline(-12.0));
    d.click(-12.0, 5.0).click(0.0, 20.0).click(20.0, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    // On the centreline itself, (0, 5): p's side, not across.
    d.to(0.0, 5.0);
    assert_eq!(d.tool.preview().unavailable, None);
    assert_eq!(d.shown().unwrap().type_name(), "point_line_distance");
    d.click(-20.0, 5.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000001"),
            line: el("n0000001"),
            value: mm("12"),
            side: LineSide::Left,
            driving: true
        }
    );
}

#[test]
fn a_centreline_stays_picked_for_the_next_dimension() {
    // The help's "additional dimensions": after p's 12 from the centreline, it stays picked;
    // q (25, 30) picked next is 25 from it. A plain line doesn't stay.
    let mut d = Dim::new(with_point(centreline(12.0), "p0000002", [25.0, 30.0]));
    d.click(12.0, 5.0)
        .click(0.0, 20.0)
        .click(20.0, 5.0)
        .escape();
    assert_eq!(d.tool.preview().picks, vec![el("n0000001")]);
    d.click(25.0, 30.0).click(30.0, 30.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000002"),
            line: el("n0000001"),
            value: mm("25"),
            side: LineSide::Right,
            driving: true
        }
    );
    let mut d = Dim::new(point_over_line());
    d.click(30.0, 7.0)
        .click(20.0, 0.0)
        .click(40.0, 20.0)
        .escape();
    assert!(d.tool.preview().picks.is_empty());
}

#[test]
fn a_parallel_line_across_a_centreline_is_refused_as_a_point_is() {
    // The construction line (0, -10)-(0, 40) and L (12, 0)-(12, 30), parallel. L picked
    // first, the centreline second: SD4, the centreline's `from` (0, -10) to L, 12 to its
    // left (L faces +y). The pointer on L's side, (20, 5): placed; across, (-20, 5): not.
    let s = with_line(centreline(50.0), "n0000002", [12.0, 0.0], [12.0, 30.0]);
    let mut d = Dim::new(s);
    d.click(12.0, 15.0).click(0.0, 20.0).click(-20.0, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    d.click(20.0, 5.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("f0000001"),
            line: el("n0000002"),
            value: mm("12"),
            side: LineSide::Left,
            driving: true
        }
    );
    // The centreline picked first, L second: SD4, L's `from` (12, 0) to the centreline
    // (facing +y), 12 to its right; across from L, (-20, 5), refused alike.
    let s = with_line(centreline(50.0), "n0000002", [12.0, 0.0], [12.0, 30.0]);
    let mut d = Dim::new(s);
    d.click(0.0, 20.0).click(12.0, 15.0).click(-20.0, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    d.click(20.0, 5.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("f0000002"),
            line: el("n0000001"),
            value: mm("12"),
            side: LineSide::Right,
            driving: true
        }
    );
}

#[test]
fn a_line_along_a_centreline_has_no_side_so_no_pointer_is_across_from_it() {
    // The construction line (0, -10)-(0, 40) and L (0, 50)-(0, 70), on its line. L picked
    // first, the centreline second: parallel, so SD4, the centreline's `from` (0, -10) to L,
    // which it's on: no distance, wherever the pointer is. L is on neither side of the
    // centreline, so the pointer on its right, (20, 5), or its left, (-20, 5), is never
    // across from it.
    let s = with_line(centreline(50.0), "n0000002", [0.0, 50.0], [0.0, 70.0]);
    let mut d = Dim::new(s);
    d.click(0.0, 60.0).click(0.0, 20.0).click(20.0, 5.0);
    assert_eq!(d.messages, vec![Message::NoDistance]);
    d.click(-20.0, 5.0);
    assert_eq!(d.messages, vec![Message::NoDistance, Message::NoDistance]);
    assert_eq!(d.modify(), None);
}

#[test]
fn a_pointer_a_subnormal_distance_across_a_centreline_is_across() {
    // p a nanometre left of the y axis, (-1e-6, 5): 0.000001 to its left. The pointer at
    // (1e-320, 5), a subnormal distance to its right, is across: refused. (The product of the
    // two sides, -1e-326, underflows to -0, which isn't below 0: the sides are compared by
    // sign.) At (-1e-320, 5), on p's side, it's placed.
    let mut d = Dim::new(with_point(empty(), "p0000001", [-1e-6, 5.0]));
    d.click(-1e-6, 5.0).click(0.2, 30.0).click(1e-320, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    assert_eq!(d.modify(), None);
    d.click(-1e-320, 5.0).escape();
    assert_eq!(
        d.placed(),
        Form::PointLineDistance {
            point: el("p0000001"),
            line: Reference::YAxis,
            value: mm("0.000001"),
            side: LineSide::Left,
            driving: true
        }
    );
    // A point a kilometre left of the y axis, (-1000000, 5), and the pointer at (1e-320, 5):
    // across. (Their quotient, -1e-326, underflows to -0 too.)
    let mut d = Dim::new(with_point(empty(), "p0000001", [-1_000_000.0, 5.0]));
    d.click(-1_000_000.0, 5.0)
        .click(0.2, 30.0)
        .click(1e-320, 5.0);
    assert_eq!(d.messages, vec![Message::AcrossCentreline]);
    assert_eq!(d.modify(), None);
}

#[test]
fn the_box_edge_is_inside_the_box_s_span() {
    // T5: (10, 45) is above the box, on its left edge's line: `distance_x`.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0).click(40.0, 30.0).to(10.0, 45.0);
    assert_eq!(d.shown().unwrap().type_name(), "distance_x");
}

#[test]
fn the_lock_goes_with_a_pick_the_read_drops() {
    // T5: p and q, locked horizontal; q gone from the newer read: the lock goes with it.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0).click(40.0, 30.0).right(25.0, 45.0);
    assert!(d.tool.preview().locked);
    d.sketch.points.pop();
    d.to(25.0, 45.0);
    assert_eq!(d.tool.preview().picks, vec![el("p0000001")]);
    assert!(!d.tool.preview().locked);
}

#[test]
fn another_sketch_forgets_the_placement() {
    // T5.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    assert!(d.tool.placement().is_some());
    let other = FeatureId::new("s0000002").unwrap();
    let context = Context {
        sketch_id: &other,
        revision: d.revision,
        sketch: &d.sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    d.tool
        .handle(&context, &mut d.ids, DimensionEvent::Move([50.0, 50.0]));
    assert_eq!(d.tool.placement(), None);
}

// --- Review #345, round 2 --------------------------------------------------------------

#[test]
fn a_box_whose_pick_the_read_drops_closes() {
    // Item 2: p and q measured horizontally, 20 typed; q gone from the newer read. With one
    // pick there's no distance; the 20 mustn't be carried onto anything else.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0)
        .click(40.0, 30.0)
        .click(25.0, 45.0)
        .typed("20");
    d.sketch.points.pop();
    d.to(25.0, 45.0);
    assert_eq!(d.modify(), None);
    assert_eq!(d.messages, vec![Message::DimensionChanged]);
    d.enter();
    assert!(d.made.is_empty());
}

#[test]
fn a_box_whose_lines_the_read_makes_parallel_closes() {
    // Item 2: the corner's 45° angle in the box, 30 typed; B's start moved to (10, 20), so B
    // runs (10, 20)-(20, 20), parallel to A: SD4's distance, another kind than the angle.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0)
        .click(15.0, 15.0)
        .click(25.0, 13.0)
        .typed("30");
    assert_eq!(d.shown().unwrap().type_name(), "angle");
    d.sketch.points[2].y = Coordinate::new(20.0).unwrap();
    d.to(25.0, 13.0);
    assert_eq!(d.modify(), None);
    assert_eq!(d.messages, vec![Message::DimensionChanged]);
    d.enter();
    assert!(d.made.is_empty());
}

#[test]
fn a_box_kept_through_a_newer_read_keeps_its_angles_order_as_one_kind() {
    // Item 2: Angle's order is one kind. The corner's box placed at (25, 13), {A, B} 45; B's
    // end moved to (20, 30), so A to B sweeps atan2(20, 10) = 63.43494882°: still an
    // angle, the box open on the new value.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(15.0, 15.0).click(25.0, 13.0);
    d.sketch.points[3].y = Coordinate::new(30.0).unwrap();
    d.to(25.0, 13.0);
    assert_eq!(d.modify().as_deref(), Some("63.434948823"));
    assert!(d.messages.is_empty());
}

#[test]
fn a_second_placement_waits_for_the_firsts_read() {
    // Item 3: the first placed, made revision 2; the reads still of revision 1, a second
    // placing click is refused, saying so, its picks kept. Once a read of revision 2 comes,
    // it's placed.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let made = d.revision;
    d.revision = Revision::OPENED;
    d.click(15.0, 15.0).click(30.0, 30.0);
    assert_eq!(d.messages, vec![Message::Solving]);
    assert_eq!(d.modify(), None);
    assert_eq!(d.tool.preview().picks, vec![el("n000000b")]);
    assert_eq!(d.made.len(), 1);
    d.revision = made;
    d.click(30.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("14.142136"));
    d.escape();
    assert_eq!(d.made.len(), 2);
}

#[test]
fn settle_takes_a_read_with_no_event() {
    // Item 5: placed, then the read of its revision given with no pointer event: settled,
    // so not busy. And a box the newer read changes the kind of closes there, saying why.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    assert!(d.tool.busy());
    let sketch_id = sketch_id();
    let context = Context {
        sketch_id: &sketch_id,
        revision: d.revision,
        sketch: &d.sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let out = d.tool.settle(&context);
    assert_eq!(out, Outcome::default());
    assert!(!d.tool.busy());
    d.click(20.0, 10.0).click(15.0, 15.0).click(25.0, 13.0);
    let mut newer = d.sketch.clone();
    newer.points[2].y = Coordinate::new(20.0).unwrap();
    let context = Context {
        sketch_id: &sketch_id,
        revision: d.revision,
        sketch: &newer,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let out = d.tool.settle(&context);
    assert_eq!(out.message, Some(Message::DimensionChanged));
    assert_eq!(out.add, None);
    assert_eq!(d.tool.preview().modify, None);
}

#[test]
fn a_box_typed_with_its_own_value_is_touched() {
    // Item 4: "50" typed over the measured 50; the line then 100 long: the box keeps "50",
    // as typed, and Enter places 50.
    let mut d = boxed();
    d.typed("50");
    d.sketch.points[1].x = Coordinate::new(70.0).unwrap();
    d.sketch.points[1].y = Coordinate::new(90.0).unwrap();
    d.to(60.0, 5.0);
    assert_eq!(d.modify().as_deref(), Some("50"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::Length {
            line: el("n0000001"),
            value: mm("50"),
            driving: true
        }
    );
}

#[test]
fn level_is_within_a_tenth_of_a_micrometre_not_at_it() {
    // Item 6: p (10, 0) and q (40, dy), the pointer off the box's corner (60, 50).
    // dy = 0.99e-7 < 1e-7: level, `distance_x` 30. dy = 1e-7 exactly: not, `distance`,
    // √(30² + 1e-14) = 30 to the nanometre.
    for (dy, kind) in [(0.99e-7, "distance_x"), (1e-7, "distance")] {
        let s = with_point(
            with_point(empty(), "p0000001", [10.0, 0.0]),
            "p0000002",
            [40.0, dy],
        );
        let mut d = Dim::new(s);
        d.click(10.0, 0.0)
            .click(40.0, 0.0)
            .click(60.0, 50.0)
            .escape();
        assert_eq!(d.placed().type_name(), kind, "{dy}");
    }
    // And plumb: p (0, 10) and q (dx, 40), off the corner (60, 50). dx = 1e-7 exactly: not
    // plumb, `distance`; 0.99e-7: plumb, `distance_y`.
    for (dx, kind) in [(0.99e-7, "distance_y"), (1e-7, "distance")] {
        let s = with_point(
            with_point(empty(), "p0000001", [0.0, 10.0]),
            "p0000002",
            [dx, 40.0],
        );
        let mut d = Dim::new(s);
        d.click(0.0, 10.0)
            .click(0.0, 40.0)
            .click(60.0, 50.0)
            .escape();
        assert_eq!(d.placed().type_name(), kind, "{dx}");
    }
}

// --- A press that ends with no release (DimensionEvent::Cancel) ----------------------------

#[test]
fn a_cancelled_press_picks_nothing_and_what_is_picked_stays() {
    // p (10, 10) picked; a press on q (40, 30), alone or moved off it, cancelled: q isn't
    // picked, by the cancel or by a release after it (whose press was cancelled), p stays
    // picked, and the pointer is where it was before the press. Then q clicked and the
    // dimension placed above the box: `distance_x` p to q, 40 − 10 = 30, as a twin that
    // never saw the press places it.
    let p = el("p0000001");
    let q = el("p0000002");
    let moves: [&[Xy]; 2] = [&[], &[[42.0, 33.0], [60.0, 55.0]]];
    for moves in moves {
        let mut d = Dim::new(two_points());
        d.click(10.0, 10.0).to(40.0, 30.0);
        let (preview, busy) = (d.tool.preview().clone(), d.tool.busy());
        d.send(DimensionEvent::Press([40.0, 30.0]));
        for &m in moves {
            d.to(m[0], m[1]);
        }
        assert_eq!(
            d.send(DimensionEvent::Cancel),
            Outcome::default(),
            "{moves:?}"
        );
        assert_eq!(d.tool.preview(), &preview, "{moves:?}");
        assert_eq!(d.tool.busy(), busy, "{moves:?}");
        d.send(DimensionEvent::Release([40.0, 30.0]));
        assert_eq!(d.tool.preview().picks, vec![p.clone()], "{moves:?}");
        d.click(40.0, 30.0).click(25.0, 45.0).escape();

        let mut twin = Dim::new(two_points());
        twin.click(10.0, 10.0).to(40.0, 30.0);
        twin.send(DimensionEvent::Release([40.0, 30.0]));
        twin.click(40.0, 30.0).click(25.0, 45.0).escape();
        assert_eq!(
            twin.placed(),
            Form::DistanceX {
                a: p.clone(),
                b: q.clone(),
                value: mm("30"),
                driving: true
            }
        );
        assert_eq!(d.made, twin.made, "{moves:?}");
        assert_eq!(d.messages, twin.messages, "{moves:?}");
        assert_eq!(d.tool.preview(), twin.tool.preview(), "{moves:?}");
        assert!(!d.left);

        // Not cancelled, the release would have picked q.
        let mut kept = Dim::new(two_points());
        kept.click(10.0, 10.0).to(40.0, 30.0);
        kept.send(DimensionEvent::Press([40.0, 30.0]));
        for &m in moves {
            kept.to(m[0], m[1]);
        }
        kept.send(DimensionEvent::Release([40.0, 30.0]));
        assert_eq!(kept.tool.preview().picks, vec![p.clone(), q.clone()]);
    }
}

#[test]
fn a_cancelled_press_puts_back_what_the_pointer_was_allowed_with_where_it_was() {
    // #508's comment. The line (0.3, 10) to (0.3, 50) and the pointer at (0.1, 20): the line
    // hovered, the y axis not allowed. A press at (30, 40), with other allowances (both axes;
    // a tolerance nothing is within), then cancelled: the pointer is back at (0.1, 20) with
    // its own, so the line is hovered again, by the cancel and by every read after it.
    let sketch = with_line(empty(), "zz000001", [0.3, 10.0], [0.3, 50.0]);
    let without_y = Axes { x: true, y: false };
    for (tolerance, axes) in [
        (TOLERANCE, Axes::BOTH),
        (0.05, without_y),
        (0.05, Axes::BOTH),
    ] {
        let mut d = Dim::new(sketch.clone());
        d.axes = without_y;
        d.to(0.1, 20.0);
        let before = d.tool.preview().clone();
        assert_eq!(before.hover, Some(el("zz000001")));
        (d.tolerance, d.axes) = (tolerance, axes);
        d.send(DimensionEvent::Press([30.0, 40.0]));
        assert_eq!(d.tool.preview().hover, None);
        // Twice: the second has no press to put back, as a read hasn't.
        for _ in 0..2 {
            assert_eq!(d.send(DimensionEvent::Cancel), Outcome::default());
            assert_eq!(d.tool.preview(), &before, "{tolerance}, {axes:?}");
        }
    }
    // The line gone from the sketch by the cancel (another client's edit, say): the hover is
    // worked out again there, not put back.
    let mut d = Dim::new(sketch);
    d.axes = without_y;
    d.to(0.1, 20.0);
    d.send(DimensionEvent::Press([30.0, 40.0]));
    d.sketch = empty();
    d.send(DimensionEvent::Cancel);
    assert_eq!(d.tool.preview().pointer, Some([0.1, 20.0]));
    assert_eq!(d.tool.preview().hover, None);
}

#[test]
fn a_cancel_with_no_press_in_progress_changes_nothing() {
    // p clicked (its press released), the pointer moved on to (50, 50): a cancel has no
    // press to put back, so the pointer stays at (50, 50) and p picked.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0).to(50.0, 50.0);
    let preview = d.tool.preview().clone();
    assert_eq!(d.send(DimensionEvent::Cancel), Outcome::default());
    assert_eq!(d.tool.preview(), &preview);
    assert_eq!(d.tool.preview().pointer, Some([50.0, 50.0]));
    assert_eq!(d.tool.preview().picks, vec![el("p0000001")]);
    // The Modify box open and typed in; a press (which the box ignores) cancelled: the box
    // and its text stay, and Enter places what was typed.
    d.click(40.0, 30.0).click(25.0, 45.0).typed("12");
    d.send(DimensionEvent::Press([70.0, 70.0]));
    assert_eq!(d.send(DimensionEvent::Cancel), Outcome::default());
    assert_eq!(d.modify().as_deref(), Some("12"));
    d.enter();
    assert_eq!(
        d.placed(),
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: mm("12"),
            driving: true
        }
    );
    // Esc mid-press undoes the last pick; a cancel after it puts nothing back.
    let mut d = Dim::new(two_points());
    d.click(10.0, 10.0).to(40.0, 30.0);
    d.send(DimensionEvent::Press([40.0, 30.0]));
    d.escape();
    d.send(DimensionEvent::Cancel);
    assert!(d.tool.preview().picks.is_empty());
    assert!(!d.tool.busy());
}

#[test]
fn a_cancel_puts_back_what_was_before_the_first_press_and_nothing_once_forgotten() {
    // Two presses on q (40, 30) with no release between (the first's lost), then a cancel:
    // as before the first, no press is down, so a release after it picks nothing.
    let mut d = Dim::new(two_points());
    d.to(70.0, 70.0);
    d.send(DimensionEvent::Press([40.0, 30.0]));
    d.send(DimensionEvent::Press([40.0, 30.0]));
    d.send(DimensionEvent::Cancel);
    assert_eq!(d.tool.preview().pointer, Some([70.0, 70.0]));
    d.send(DimensionEvent::Release([40.0, 30.0]));
    assert!(d.tool.preview().picks.is_empty());
    assert!(!d.tool.busy());
    // A press, then everything forgotten (`forget_pending`, as another sketch does): no
    // press to cancel, so the pointer stays where the press put it.
    let mut d = Dim::new(two_points());
    d.to(70.0, 70.0);
    d.send(DimensionEvent::Press([40.0, 30.0]));
    d.tool.forget_pending();
    d.send(DimensionEvent::Cancel);
    assert_eq!(d.tool.preview().pointer, Some([40.0, 30.0])); // A cancel, a move, and a cancel again: the second has no press to put back, so the
    // pointer stays where the move put it.
    let mut d = Dim::new(two_points());
    d.to(70.0, 70.0);
    d.send(DimensionEvent::Press([40.0, 30.0]));
    d.send(DimensionEvent::Cancel);
    d.to(65.0, 15.0);
    d.send(DimensionEvent::Cancel);
    assert_eq!(d.tool.preview().pointer, Some([65.0, 15.0]));
}

#[test]
fn a_cancelled_press_leaves_the_offer_as_the_read_makes_it() {
    // SD7: the add's read flags the dimension, so it's offered. A press on B, cancelled:
    // the offer stays open and holds the tool, a release after it picks nothing, and once
    // the app dismisses it the next dimension is placed.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let k = d.tool.placement().unwrap().constraint;
    d.states.state = SketchState::OverDefined;
    // The read refuses the solve, the dimension's own state flagged: offered, by `offer`'s
    // rule, c3 as amended (Fable, 2026-11-09, c3-refused-sketch-fable.md).
    d.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "conflict"));
    d.states
        .constraints
        .insert(k.clone(), ConstraintState::Conflicting);
    d.to(15.0, 15.0);
    let open = d.tool.open_offer().cloned().unwrap();
    d.send(DimensionEvent::Press([15.0, 15.0]));
    d.send(DimensionEvent::Cancel);
    assert_eq!(d.tool.open_offer(), Some(&open));
    assert!(d.tool.busy());
    d.send(DimensionEvent::Release([15.0, 15.0]));
    assert!(d.tool.preview().picks.is_empty());
    d.tool.dismiss_offer();
    d.click(15.0, 15.0).click(30.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("14.142136"));
    // A placement the core hasn't answered: a cancelled press leaves it unsettled, so the
    // next placing click waits for it.
    let sketch = corner();
    let sketch_id = sketch_id();
    let context = Context {
        sketch_id: &sketch_id,
        revision: Revision::OPENED,
        sketch: &sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let mut tool = SmartDimension::new();
    let mut ids = Counter::after(0);
    let mut send =
        |tool: &mut SmartDimension, event: DimensionEvent| tool.handle(&context, &mut ids, event);
    for at in [[20.0, 10.0], [20.0, 30.0]] {
        send(&mut tool, DimensionEvent::Press(at));
        send(&mut tool, DimensionEvent::Release(at));
    }
    assert!(send(&mut tool, DimensionEvent::Escape).add.is_some());
    send(&mut tool, DimensionEvent::Press([15.0, 15.0]));
    assert_eq!(send(&mut tool, DimensionEvent::Cancel), Outcome::default());
    assert!(tool.busy());
    for at in [[15.0, 15.0], [30.0, 30.0]] {
        send(&mut tool, DimensionEvent::Press(at));
        let out = send(&mut tool, DimensionEvent::Release(at));
        if at == [30.0, 30.0] {
            assert_eq!(out.message, Some(Message::Solving));
        }
    }
}

// --- Review #345, round 3 --------------------------------------------------------------

#[test]
fn a_dimension_that_leaves_a_sketchs_freedoms_where_they_were_is_offered_where_they_count_its_rows()
{
    // Item 1: placed on a read with 1000 freedoms; the add's read solved, nothing flagged,
    // its state the same: 1000 or more freedoms is a dependent dimension, offered; 999
    // isn't. A refused solve's freedoms count the constraints too (c3 as amended, Fable,
    // 2026-11-09, c3-refused-sketch-fable.md; c3 had them say nothing), but for a
    // translation's refusal (`invalid_input`), whose diagnosis is of the geometry alone. So
    // a solution that can't be built (`invalid_result`, the state invalid, so no prompt and
    // not newly refused) with 1000 is offered; a translation's refusal with 1000 isn't.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let placement = d.tool.placement().unwrap();
    assert_eq!(
        placement.kind,
        PlacementKind::Add {
            before_prompted_refusal: false,
            dofs: Some(1000)
        }
    );
    let made = placement.revision;
    let read = |dofs: i32, refused: Option<ErrorCode>| {
        let (own, of) = match refused {
            Some(_) => (ConstraintState::Unsolved, SketchState::Invalid),
            None => (ConstraintState::Satisfied, SketchState::UnderDefined),
        };
        let mut read = read_of(d.sketch.clone(), "t0000101", own, of);
        read.states.dofs = dofs;
        read.states.solve_problem = refused.map(|code| Error::new(code, "invalid"));
        read
    };
    assert!(offer(&read(1000, None), made, &placement).is_some());
    assert!(offer(&read(1001, None), made, &placement).is_some());
    assert_eq!(offer(&read(999, None), made, &placement), None);
    let unbuildable = read(1000, Some(ErrorCode::InvalidResult));
    assert!(offer(&unbuildable, made, &placement).is_some());
    let untranslated = read(1000, Some(ErrorCode::InvalidInput));
    assert_eq!(offer(&untranslated, made, &placement), None);
}

#[test]
fn a_later_read_settles_a_placement_and_the_next_is_placed() {
    // Item 2: the add made revision 2; the first read the tool sees is revision 3 (another
    // edit came first). It can't offer, so it settles: the next dimension is placed.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    d.revision = d.revision.next().unwrap();
    d.click(15.0, 15.0).click(30.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("14.142136"));
    assert!(d.messages.is_empty());
}

#[test]
fn a_later_read_that_flags_the_dimension_still_settles_it() {
    // A read past the add's revision can't offer (the moment's past: it may hold another
    // edit), so even one flagging the dimension settles the placement: the next is placed.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let k = d.tool.placement().unwrap().constraint;
    d.revision = d.revision.next().unwrap();
    d.states.state = SketchState::OverDefined;
    d.states.constraints.insert(k, ConstraintState::Conflicting);
    d.click(15.0, 15.0).click(30.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("14.142136"));
    assert!(d.messages.is_empty());
}

#[test]
fn a_placement_not_yet_answered_holds_the_next() {
    // Item 2: the add issued, the core's answer (`added`) not yet come: the next placing
    // click waits.
    let sketch = corner();
    let sketch_id = sketch_id();
    let context = Context {
        sketch_id: &sketch_id,
        revision: Revision::OPENED,
        sketch: &sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let mut tool = SmartDimension::new();
    let mut ids = Counter::after(0);
    let click = |tool: &mut SmartDimension, ids: &mut Counter, at: [f64; 2]| {
        tool.handle(&context, ids, DimensionEvent::Press(at));
        tool.handle(&context, ids, DimensionEvent::Release(at))
    };
    click(&mut tool, &mut ids, [20.0, 10.0]);
    click(&mut tool, &mut ids, [20.0, 30.0]);
    let out = tool.handle(&context, &mut ids, DimensionEvent::Escape);
    assert!(out.add.is_some());
    click(&mut tool, &mut ids, [15.0, 15.0]);
    let out = click(&mut tool, &mut ids, [30.0, 30.0]);
    assert_eq!(out.message, Some(Message::Solving));
    assert_eq!(tool.preview().modify, None);
}

#[test]
fn an_offer_holds_the_tool_until_its_dismissed() {
    // Item 3: the add's read flags the dimension: offered, so no other dimension is placed
    // (busy, and a placing click says why) until the app dismisses the offer.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let k = d.tool.placement().unwrap().constraint;
    d.states.state = SketchState::OverDefined;
    // The read refuses the solve, the dimension's own state flagged: offered, by `offer`'s
    // rule, c3 as amended (Fable, 2026-11-09, c3-refused-sketch-fable.md).
    d.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "conflict"));
    d.states
        .constraints
        .insert(k.clone(), ConstraintState::Conflicting);
    d.click(15.0, 15.0).click(30.0, 30.0);
    assert_eq!(d.messages, vec![Message::OfferOpen]);
    assert_eq!(d.modify(), None);
    assert!(d.tool.busy());
    let open = d.tool.open_offer().unwrap();
    assert_eq!(open.constraint, k);
    assert_eq!(open.state, ConstraintState::Conflicting);
    // Another placing click on the same read: still held.
    d.click(30.0, 30.0);
    assert_eq!(d.messages, vec![Message::OfferOpen, Message::OfferOpen]);
    d.tool.dismiss_offer();
    assert_eq!(d.tool.open_offer(), None);
    d.click(30.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("14.142136"));
}

#[test]
fn a_later_read_releases_an_open_offer() {
    // Round 5, item 1: offered; then a read past the add's revision, the dimension still in
    // it and the sketch still over defined: the moment has passed (Driven and Cancel are
    // made against the add's revision), so the offer is released, and the next dimension is
    // placed. The sketch's state shows it's still over defined.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let k = d.tool.placement().unwrap().constraint;
    d.states.state = SketchState::OverDefined;
    // The read refuses the solve, the dimension's own state flagged: offered, by `offer`'s
    // rule, c3 as amended (Fable, 2026-11-09, c3-refused-sketch-fable.md).
    d.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "conflict"));
    d.states
        .constraints
        .insert(k.clone(), ConstraintState::Conflicting);
    d.to(50.0, 50.0);
    assert!(d.tool.open_offer().is_some());
    d.revision = d.revision.next().unwrap();
    d.to(50.0, 50.0);
    assert!(d.sketch.constraints.iter().any(|c| c.id == k));
    assert_eq!(d.tool.open_offer(), None);
    assert!(!d.tool.busy());
    d.click(15.0, 15.0).click(30.0, 30.0);
    assert_eq!(d.modify().as_deref(), Some("14.142136"));
}

#[test]
fn an_add_with_an_edit_before_it_is_judged_through_the_tool_by_its_own_state() {
    // Round 5, item 2: placed on revision 1's read; the core answers the add as revision 3
    // (an edit came between); the tool given revision 3's read, its freedoms not dropped
    // (which across one add would offer). Satisfied: no offer, settled. Redundant, partially
    // redundant, or conflicting: offered.
    for (state, offered) in [
        (ConstraintState::Satisfied, false),
        (ConstraintState::Redundant, true),
        (ConstraintState::PartiallyRedundant, true),
        (ConstraintState::Conflicting, true),
    ] {
        let sketch = corner();
        let sketch_id = sketch_id();
        let one = Revision::OPENED;
        let three = one.next().unwrap().next().unwrap();
        let context = Context {
            sketch_id: &sketch_id,
            revision: one,
            sketch: &sketch,
            tolerance: TOLERANCE,
            automatic_relations: true,
            construction: false,
            states: &under(),
            axes: Axes::BOTH,
            parameters: &[],
            expressions: &NO_EXPRESSIONS,
        };
        let mut tool = SmartDimension::new();
        let mut ids = Counter::after(0);
        for at in [[20.0, 10.0], [20.0, 30.0]] {
            tool.handle(&context, &mut ids, DimensionEvent::Press(at));
            tool.handle(&context, &mut ids, DimensionEvent::Release(at));
        }
        let out = tool.handle(&context, &mut ids, DimensionEvent::Escape);
        let members = out.add.unwrap();
        let k = members.constraints[0].id.clone();
        tool.added(out.token.unwrap(), three);
        let after = sketch_edit::add(&sketch, &members).unwrap().sketch;
        let mut states = under();
        states.constraints.insert(k, state);
        let context = Context {
            sketch_id: &sketch_id,
            revision: three,
            sketch: &after,
            tolerance: TOLERANCE,
            automatic_relations: true,
            construction: false,
            states: &states,
            axes: Axes::BOTH,
            parameters: &[],
            expressions: &NO_EXPRESSIONS,
        };
        tool.settle(&context);
        let placement = tool.placement().unwrap();
        assert_eq!(placement.read, one, "{state:?}");
        assert_eq!(placement.revision, three, "{state:?}");
        assert_eq!(tool.open_offer().is_some(), offered, "{state:?}");
        assert_eq!(tool.busy(), offered, "{state:?}");
    }
}

#[test]
fn a_placement_knows_the_read_it_was_placed_on() {
    // Placed on a read of revision 1, its add made revision 2; the next placed on revision
    // 2's read, its add revision 3.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let placement = d.tool.placement().unwrap();
    let two = Revision::OPENED.next().unwrap();
    assert_eq!(placement.read, Revision::OPENED);
    assert_eq!(placement.revision, two);
    d.click(15.0, 15.0).click(30.0, 30.0).escape();
    let placement = d.tool.placement().unwrap();
    assert_eq!(placement.read, two);
    assert_eq!(placement.revision, two.next().unwrap());
}

#[test]
fn with_an_edit_between_its_read_and_its_add_a_dimension_is_judged_by_its_own_state_and_with_none_by_its_freedoms()
 {
    // Round 4, item 1. Placed on revision 1's read (1000 freedoms, nothing flagged, under
    // defined); an agent's edit made revision 2, the add revision 3.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let adjacent = d.tool.placement().unwrap();
    let three = adjacent.revision.next().unwrap();
    let between = Placement {
        revision: three,
        ..adjacent.clone()
    };
    let read = |states: &[(&str, ConstraintState)], dofs: i32, of: SketchState| {
        let mut read = read_with(d.sketch.clone(), states, of);
        read.states.dofs = dofs;
        read
    };
    // An agent's line came between: 4 freedoms more, the dimension took 1, so 1003, and
    // nothing's flagged. Compared with the read before, the freedoms didn't drop, which
    // with nothing between would offer it; with the line between, the dimension is
    // satisfied: not offered.
    let line = read(
        &[("t0000101", ConstraintState::Satisfied)],
        1003,
        SketchState::UnderDefined,
    );
    assert!(offer(&line, adjacent.revision, &adjacent).is_some());
    assert_eq!(offer(&line, three, &between), None);
    // An agent's constraint came between, taking a freedom, and the dimension repeats it:
    // 999, lower than before, which with nothing between wouldn't count it dependent. Its
    // own state, redundant, offers it.
    let constraint = read(
        &[("t0000101", ConstraintState::Redundant)],
        999,
        SketchState::FullyDefined,
    );
    assert!(offer(&constraint, three, &between).is_some());
    // And with the agent's constraint the one in conflict, the solve refused, the dimension
    // `unsolved`: not the dimension's doing, so with the agent's edit between, not offered.
    // With nothing between, the add took the solve to a refusal: offered for that, by
    // `offer`'s rule, c3 as amended (Fable, 2026-11-09, c3-refused-sketch-fable.md), though it
    // took a freedom (999, of 1000).
    let mut theirs = read(
        &[
            ("t0000101", ConstraintState::Unsolved),
            ("k0000009", ConstraintState::Conflicting),
        ],
        999,
        SketchState::OverDefined,
    );
    theirs.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "conflict"));
    assert!(offer(&theirs, adjacent.revision, &adjacent).is_some());
    assert_eq!(offer(&theirs, three, &between), None);
}

#[test]
fn a_solved_add_taking_a_freedom_is_not_offered_though_the_moved_pick_newly_over_defines() {
    // #429 round 1, T2. Placed on a read with 1000 freedoms, under defined, nothing flagged.
    // The add's read solved, 999 freedoms (it took one: independent), and PlaneGCS's contest
    // moved its pick to k0000009, a dimension elsewhere, now redundant, so the sketch is
    // newly over defined, solved. Its freedoms dropped, it isn't flagged, and the solve isn't
    // refused: not offered, whatever the state's word.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let placement = d.tool.placement().unwrap();
    let mut moved = read_with(
        d.sketch.clone(),
        &[
            ("t0000101", ConstraintState::Satisfied),
            ("k0000009", ConstraintState::Redundant),
        ],
        SketchState::OverDefined,
    );
    moved.states.dofs = 999;
    assert_eq!(offer(&moved, placement.revision, &placement), None);
}

// --- #345's mutants -----------------------------------------------------------------------

#[test]
fn lines_crossing_by_exactly_freecads_bound_are_not_parallel() {
    // A (0, 5)-(D, 5), D = 1e-9 · 2^30, direction (D, 0); B (20, 1)-(30, 1 + 2^-30), direction
    // (10, 2^-30): each exact (2^30 a power of two, 1 + 2^-30 a double). A × B = D · 2^-30, the
    // double 1e-9 exactly, FreeCAD's `Precision::Intersection()` itself: parallel only below
    // it, so an angle, not SD4's distance. (B is a unit off the x axis, so a pick finds it.)
    let turn = 1_073_741_824.0;
    let s = with_line(
        with_line(empty(), "n000000a", [0.0, 5.0], [1e-9 * turn, 5.0]),
        "n000000b",
        [20.0, 1.0],
        [30.0, 1.0 + 1.0 / turn],
    );
    // A picked 0.3 off its middle, more than the tolerance from both its ends and the y axis.
    let mut d = Dim::new(s);
    d.click(0.537, 5.3)
        .click(25.0, 1.0)
        .click(25.0, 3.0)
        .escape();
    assert_eq!(d.placed().type_name(), "angle");
}

#[test]
fn a_pointer_on_the_first_along_ray_is_between() {
    // The corner: A's ray +x, B's 45°. The pointer at (25, 10), on A's ray, 0° round from
    // it: between, `{A, B, 45}`, not 360° round, beside.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0)
        .click(15.0, 15.0)
        .click(25.0, 10.0)
        .escape();
    assert_eq!(d.placed(), angle("n000000a", "n000000b", false, "45"));
}

#[test]
fn a_refused_number_of_twenty_characters_is_said_whole() {
    // 0.000000000000000001, "0." and 18 digits: 20 characters, said whole, with no "…".
    let mut d = boxed();
    d.typed("0.000000000000000001").enter();
    let Message::ValueRefused(error) = &d.messages[0] else {
        panic!("{:?}", d.messages);
    };
    assert_eq!(
        error.message(),
        "0.000000000000000001 has more than 6 decimals"
    );
}

#[test]
fn the_preview_has_the_pointer_and_hovers_nothing_once_two_are_picked() {
    // p and q picked; the pointer over a third point r (25, 45): the preview is there, and
    // shows no hover, since a click there places rather than picks.
    let mut d = Dim::new(with_point(two_points(), "p0000003", [25.0, 45.0]));
    d.to(10.0, 10.0);
    assert_eq!(d.tool.preview().pointer, Some([10.0, 10.0]));
    assert_eq!(d.tool.preview().hover, Some(el("p0000001")));
    d.click(10.0, 10.0).click(40.0, 30.0).to(25.0, 45.0);
    assert_eq!(d.tool.preview().pointer, Some([25.0, 45.0]));
    assert_eq!(d.tool.preview().hover, None);
}

// --- SD7: the offer ------------------------------------------------------------------

/// A read of the sketch `members` with the constraint `k` in `state`, the sketch in `of`.
fn read_of(members: Sketch, k: &str, state: ConstraintState, of: SketchState) -> SketchRead {
    read_with(members, &[(k, state)], of)
}

/// A read of the sketch `members` with each constraint named in its state, the sketch in
/// `of`.
fn read_with(
    members: Sketch,
    constraints: &[(&str, ConstraintState)],
    of: SketchState,
) -> SketchRead {
    let mut states = states(of);
    for (k, state) in constraints {
        states.constraints.insert(id(k), *state);
    }
    SketchRead {
        sketch: sketch_id(),
        // Every sketch here is on XY (`tests::empty`).
        plane: Ok(silico_protocol::SketchPlane::Xy),
        members,
        states,
        regions: Vec::<Region>::new(),
        profile_problems: Vec::new(),
        profile_problems_total: 0,
        expressions: BTreeMap::new(),
    }
}

#[test]
fn a_placement_is_known_once_its_add_is_answered_and_forgotten_if_refused() {
    let mut d = Dim::new(corner());
    let sketch_id = sketch_id();
    let context = Context {
        sketch_id: &sketch_id,
        revision: d.revision,
        sketch: &d.sketch,
        tolerance: TOLERANCE,
        automatic_relations: true,
        construction: false,
        states: &under(),
        axes: Axes::BOTH,
        parameters: &[],
        expressions: &NO_EXPRESSIONS,
    };
    let mut tool = SmartDimension::new();
    for at in [[20.0, 10.0], [20.0, 30.0]] {
        tool.handle(&context, &mut d.ids, DimensionEvent::Press(at));
        tool.handle(&context, &mut d.ids, DimensionEvent::Release(at));
    }
    let out = tool.handle(&context, &mut d.ids, DimensionEvent::Escape);
    let token = out.token.unwrap();
    let k = out.add.unwrap().constraints[0].id.clone();
    assert_eq!(tool.placement(), None);
    let made = Revision::OPENED.next().unwrap();
    tool.added(token, made);
    assert_eq!(
        tool.placement(),
        Some(Placement {
            sketch: sketch_id.clone(),
            constraint: k,
            revision: made,
            read: Revision::OPENED,
            kind: PlacementKind::Add {
                before_prompted_refusal: false,
                dofs: Some(0)
            },
        })
    );
    tool.refused(token);
    assert_eq!(tool.placement(), None);
}

#[test]
fn an_add_that_over_defines_or_unsolves_the_sketch_is_offered_driven_leave_or_cancel() {
    // The corner with `length` of A, 25, driving, placed as t0000101 at revision 2 on a read
    // under defined, solved, 1000 freedoms. A read of revision 2 refused, over defined or
    // with no solution, 0 freedoms, offers it, whatever state the solve gave the dimension
    // itself (PlaneGCS may flag another of its group): the solve newly refused.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let placement = d.tool.placement().unwrap();
    assert_eq!(placement.constraint, id("t0000101"));
    assert!(matches!(
        placement.kind,
        PlacementKind::Add {
            before_prompted_refusal: false,
            ..
        }
    ));
    let made = Revision::OPENED.next().unwrap();
    assert_eq!(placement.revision, made);
    for sketch_state in [SketchState::OverDefined, SketchState::NoSolution] {
        for state in [
            ConstraintState::Conflicting,
            ConstraintState::Redundant,
            ConstraintState::Satisfied,
            ConstraintState::Unsolved,
        ] {
            // Refused (a conflict, or no solution) as M3.3 refuses it: offered by the solve
            // newly refused, whatever the dimension's own state, by `offer`'s rule, c3 as
            // amended (Fable, 2026-11-09, c3-refused-sketch-fable.md).
            let code = match sketch_state {
                SketchState::NoSolution => ErrorCode::SolveFailed,
                _ => ErrorCode::OverConstrained,
            };
            let mut read = read_of(d.sketch.clone(), "t0000101", state, sketch_state);
            read.states.solve_problem = Some(Error::new(code, "refused"));
            let offer = offer(&read, made, &placement).unwrap();
            assert_eq!(offer.constraint, id("t0000101"));
            assert_eq!(offer.state, state);
            assert_eq!(offer.sketch_state, sketch_state);
            assert_eq!(
                offer.request(OfferChoice::Driven),
                Some(OfferRequest::SetField {
                    revision: made,
                    feature: sketch_id(),
                    field: "constraints.t0000101.driving".to_owned(),
                    value: json::read(b"false")
                        .map(|mut n| {
                            json::unplace(&mut n);
                            n
                        })
                        .unwrap(),
                })
            );
            assert_eq!(offer.request(OfferChoice::Leave), None);
            assert_eq!(
                offer.request(OfferChoice::Cancel),
                Some(OfferRequest::Undo {
                    revision: made,
                    to: None
                })
            );
        }
    }
    assert_eq!(
        OfferChoice::ALL,
        [OfferChoice::Driven, OfferChoice::Leave, OfferChoice::Cancel]
    );
}

#[test]
fn an_add_on_a_solved_sketch_is_offered_by_its_freedoms_whatever_the_contest_newly_flags() {
    // The corner's `length` of A placed as t0000101 on a read with D freedoms. Solved after
    // it: offered exactly when the freedoms didn't drop, whatever the contest newly flags. D −
    // 1 with k0000009 newly flagged redundant (the contest's pick moved to another member of a
    // group): not offered. D, nothing new flagged, over defined: offered (dependent).
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let placement = d.tool.placement().unwrap();
    let made = placement.revision;
    let PlacementKind::Add {
        dofs: Some(dofs), ..
    } = placement.kind
    else {
        panic!("{placement:?}")
    };
    let solved = |states: &[(&str, ConstraintState)], freedoms: i32, of: SketchState| {
        let mut read = read_with(d.sketch.clone(), states, of);
        read.states.dofs = freedoms;
        read
    };
    let moved_pick = solved(
        &[
            ("t0000101", ConstraintState::Satisfied),
            ("k0000009", ConstraintState::Redundant),
        ],
        dofs - 1,
        SketchState::FullyDefined,
    );
    assert_eq!(offer(&moved_pick, made, &placement), None);
    let dependent = solved(
        &[("t0000101", ConstraintState::Redundant)],
        dofs,
        SketchState::OverDefined,
    );
    assert!(offer(&dependent, made, &placement).is_some());
}

#[test]
fn no_offer_where_the_add_took_a_freedom_flagged_nothing_of_its_own_nor_newly_refused_the_solve() {
    // Placed on a read with 1000 freedoms, under defined; each read here has 0.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let placement = d.tool.placement().unwrap();
    let made = placement.revision;
    let read = |of| read_of(d.sketch.clone(), "t0000101", ConstraintState::Satisfied, of);
    // Nothing flagged, the sketch still solved.
    for of in [SketchState::UnderDefined, SketchState::FullyDefined] {
        assert_eq!(offer(&read(of), made, &placement), None, "{of:?}");
    }
    // A solution that can't be built (`invalid_result`): refused, but invalid, which no
    // prompt is for (SolidWorks gives none), so not newly refused as the prompt counts it.
    let mut unbuildable = read_of(
        d.sketch.clone(),
        "t0000101",
        ConstraintState::Unsolved,
        SketchState::Invalid,
    );
    unbuildable.states.solve_problem = Some(Error::new(ErrorCode::InvalidResult, "invalid"));
    assert_eq!(offer(&unbuildable, made, &placement), None);
    // Refused over defined before it, by k0000009, which the add's read flags still, and
    // nothing more: not this one's doing.
    let mut same = read_with(
        d.sketch.clone(),
        &[
            ("t0000101", ConstraintState::Unsolved),
            ("k0000009", ConstraintState::Conflicting),
        ],
        SketchState::OverDefined,
    );
    same.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "conflict"));
    let earlier = Placement {
        kind: PlacementKind::Add {
            before_prompted_refusal: true,
            dofs: Some(1000),
        },
        ..placement.clone()
    };
    assert_eq!(offer(&same, made, &earlier), None);
    let mut over = read_of(
        d.sketch.clone(),
        "t0000101",
        ConstraintState::Conflicting,
        SketchState::OverDefined,
    );
    over.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "conflict"));
    // A read of an older model, or a newer one: not the add's.
    assert_eq!(offer(&over, Revision::OPENED, &placement), None);
    assert_eq!(offer(&over, made.next().unwrap(), &placement), None);
    // Another sketch's read.
    let mut elsewhere = over.clone();
    elsewhere.sketch = FeatureId::new("s0000002").unwrap();
    assert_eq!(offer(&elsewhere, made, &placement), None);
    // Already driven, or gone.
    let mut driven = over.clone();
    if let Form::Length { driving, .. } = &mut driven.members.constraints.last_mut().unwrap().form {
        *driving = false;
    }
    assert_eq!(offer(&driven, made, &placement), None);
    let mut gone = over;
    gone.members.constraints.clear();
    assert_eq!(offer(&gone, made, &placement), None);
}

#[test]
fn what_a_dimension_is_placed_on_is_the_reads() {
    // Placed on a read with 1000 freedoms: refused with no solution, or over defined, a
    // refusal the prompt is for, its freedoms counting the constraints; over defined but
    // solved (a dimension repeating others), no refusal; refused invalid (a solution that
    // can't be built), no refusal the prompt is for, its freedoms counting the constraints;
    // a translation's refusal, neither, and no freedoms to compare.
    let cases = [
        (
            SketchState::NoSolution,
            Some(ErrorCode::SolveFailed),
            true,
            Some(1000),
        ),
        (
            SketchState::OverDefined,
            Some(ErrorCode::OverConstrained),
            true,
            Some(1000),
        ),
        (SketchState::OverDefined, None, false, Some(1000)),
        (
            SketchState::Invalid,
            Some(ErrorCode::InvalidResult),
            false,
            Some(1000),
        ),
        (
            SketchState::Invalid,
            Some(ErrorCode::InvalidInput),
            false,
            None,
        ),
    ];
    for (of, problem, prompted, dofs) in cases {
        let mut d = Dim::new(corner());
        d.states.state = of;
        d.states.solve_problem = problem.map(|code| Error::new(code, "refused"));
        d.click(20.0, 10.0).click(20.0, 30.0).escape();
        let placement = d.tool.placement().unwrap();
        assert_eq!(
            placement.kind,
            PlacementKind::Add {
                before_prompted_refusal: prompted,
                dofs
            },
            "{of:?} {problem:?}"
        );
    }
}

#[test]
fn a_placement_is_busy_until_its_read_comes_or_it_is_dismissed() {
    // Placed against revision 1, answered as revision 2: busy while the reads are of 1.
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    let made = d.revision;
    d.revision = Revision::OPENED;
    d.to(50.0, 50.0);
    assert!(d.tool.busy());
    d.tool.dismiss_offer();
    assert!(!d.tool.busy());
    assert_eq!(d.tool.placement(), None);
    d.revision = made;
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    assert!(d.tool.busy());
    d.to(50.0, 50.0);
    assert!(!d.tool.busy());
    assert!(d.tool.placement().is_some());
}

#[test]
fn forget_pending_forgets_the_placement_and_what_is_under_way() {
    let mut d = Dim::new(corner());
    d.click(20.0, 10.0).click(20.0, 30.0).escape();
    d.click(20.0, 10.0);
    d.tool.forget_pending();
    assert_eq!(d.tool.placement(), None);
    assert!(!d.tool.busy());
    d.to(50.0, 50.0);
    assert!(d.tool.preview().picks.is_empty());
}

// --- SD7: an edit of a dimension's value -----------------------------------------------

/// A read of `members` with each constraint in its state, the sketch in `of`, with `dofs`
/// freedoms, its solve refused as M3.3 refuses it: `solve_failed` with no solution,
/// `over_constrained` where a constraint conflicts; an over defined sketch with only
/// redundant ones (a dimension that agrees) solved.
fn edit_read(
    members: &Sketch,
    constraints: &[(&str, ConstraintState)],
    of: SketchState,
    dofs: i32,
) -> SketchRead {
    let mut read = read_with(members.clone(), constraints, of);
    read.states.dofs = dofs;
    let conflict = constraints
        .iter()
        .any(|(_, s)| *s == ConstraintState::Conflicting);
    read.states.solve_problem = if of == SketchState::NoSolution {
        Some(Error::new(ErrorCode::SolveFailed, "no solution"))
    } else if conflict {
        Some(Error::new(ErrorCode::OverConstrained, "conflict"))
    } else {
        None
    };
    read
}

#[test]
fn an_edit_that_leaves_the_sketch_as_it_was_offers_nothing() {
    // A fully defined sketch (0 freedoms), its dimension's value changed: the edit's read is
    // fully defined, 0 freedoms, nothing flagged. An add would be dependent there (freedoms
    // not lowered: offered); an edit adds no equation, so nothing is offered. Likewise an
    // under defined sketch left at 3 freedoms, and a value that frees one (degenerate
    // geometry, 1 freedom from 0): freedoms are never an edit's measure.
    let cases = [
        (SketchState::FullyDefined, SketchState::FullyDefined, 0),
        (SketchState::FullyDefined, SketchState::FullyDefined, 1),
        (SketchState::UnderDefined, SketchState::UnderDefined, 3),
    ];
    for (before, after, dofs) in cases {
        let (sketch, edit) = edit_on(&states_at(before, dofs, None, &[]));
        let read = edit_read(
            &sketch,
            &[("t0000101", ConstraintState::Satisfied)],
            after,
            dofs,
        );
        assert_eq!(
            offer(&read, edit.revision, &edit),
            None,
            "{before:?} {dofs}"
        );
        // The same read after an add on a read with those freedoms: dependent, offered.
        let add = Placement {
            kind: PlacementKind::Add {
                before_prompted_refusal: false,
                dofs: Some(dofs),
            },
            ..edit.clone()
        };
        assert!(
            offer(&read, edit.revision, &add).is_some(),
            "{before:?} {dofs}"
        );
    }
}

#[test]
fn an_edit_that_over_defines_or_unsolves_the_sketch_is_offered_driven_leave_or_cancel() {
    // Fully defined, solved, nothing flagged; the edit's read refused: over defined, the
    // dimension itself in conflict (an edit can't make a row redundant, so its read is over
    // defined only by a conflict), or with no solution, nothing flagged: the solve newly
    // refused. Driven and Cancel are made against the edit's revision, 3: Cancel undoes the
    // edit.
    let three = Revision::OPENED.next().unwrap().next().unwrap();
    for (after, own) in [
        (SketchState::OverDefined, ConstraintState::Conflicting),
        (SketchState::NoSolution, ConstraintState::Unsolved),
    ] {
        let (sketch, edit) = edit_on(&states(SketchState::FullyDefined));
        assert_eq!(edit.revision, three);
        let read = edit_read(&sketch, &[("t0000101", own)], after, 0);
        assert!(read.states.solve_problem.is_some(), "{after:?}");
        let offered = offer(&read, three, &edit).unwrap();
        assert_eq!(offered.constraint, id("t0000101"), "{after:?}");
        assert_eq!(offered.state, own, "{after:?}");
        assert_eq!(offered.sketch_state, after);
        assert_eq!(
            offered.request(OfferChoice::Driven),
            Some(OfferRequest::SetField {
                revision: three,
                feature: sketch_id(),
                field: "constraints.t0000101.driving".to_owned(),
                value: json::read(b"false")
                    .map(|mut n| {
                        json::unplace(&mut n);
                        n
                    })
                    .unwrap(),
            })
        );
        assert_eq!(offered.request(OfferChoice::Leave), None);
        assert_eq!(
            offered.request(OfferChoice::Cancel),
            Some(OfferRequest::Undo {
                revision: three,
                to: None
            })
        );
    }
    // Over defined or unsolvable before the edit: over defined by k0000009, a dimension that
    // agrees (redundant, solved), or by its conflict (refused), or with no solution
    // (refused). The edit's read has k0000009 redundant and nothing in conflict, over
    // defined (solved) or with no solution (refused): from a solve to no solution is the
    // solve newly refused, offered; a refused solve before, or a solved one after: not.
    let agreeing = || {
        states_at(
            SketchState::OverDefined,
            0,
            None,
            &[("k0000009", ConstraintState::Redundant)],
        )
    };
    let in_conflict = || conflict(0, &[("k0000009", ConstraintState::Conflicting)]);
    let unsolvable = || {
        states_at(
            SketchState::NoSolution,
            0,
            Some(ErrorCode::SolveFailed),
            &[],
        )
    };
    for (before, after, offered) in [
        (agreeing(), SketchState::OverDefined, false),
        (agreeing(), SketchState::NoSolution, true),
        (in_conflict(), SketchState::OverDefined, false),
        (in_conflict(), SketchState::NoSolution, false),
        (unsolvable(), SketchState::OverDefined, false),
        (unsolvable(), SketchState::NoSolution, false),
    ] {
        let (sketch, edit) = edit_on(&before);
        let own = match after {
            SketchState::NoSolution => ConstraintState::Unsolved,
            _ => ConstraintState::Satisfied,
        };
        let read = edit_read(
            &sketch,
            &[("t0000101", own), ("k0000009", ConstraintState::Redundant)],
            after,
            0,
        );
        assert_eq!(
            offer(&read, three, &edit).is_some(),
            offered,
            "{before:?} {after:?}"
        );
    }
    // A redundant t0000101 that agrees (over defined, solved, it flagged), edited to
    // disagree: over defined still, it flagged still, now conflicting, the solve refused.
    // Neither the state's word nor the flags are new; its conflict and the refusal are:
    // offered.
    let (sketch, edit) = edit_on(&states_at(
        SketchState::OverDefined,
        0,
        None,
        &[("t0000101", ConstraintState::Redundant)],
    ));
    let disagrees = edit_read(
        &sketch,
        &[("t0000101", ConstraintState::Conflicting)],
        SketchState::OverDefined,
        0,
    );
    assert!(disagrees.states.solve_problem.is_some());
    assert_eq!(
        offer(&disagrees, three, &edit).map(|o| (o.state, o.sketch_state)),
        Some((ConstraintState::Conflicting, SketchState::OverDefined))
    );
    // Edited to another value that agrees: solved, as before: not.
    let agrees = edit_read(
        &sketch,
        &[("t0000101", ConstraintState::Redundant)],
        SketchState::OverDefined,
        0,
    );
    assert_eq!(offer(&agrees, three, &edit), None);
}

#[test]
fn an_edit_is_offered_where_it_newly_sets_a_constraint_in_conflict_or_newly_refuses_the_solve() {
    // `offer`'s rule for an edit, c3 as amended (Fable, 2026-11-09,
    // c3-refused-sketch-fable.md). Under defined, solved, nothing flagged; the edit's read
    // flags a relation redundant, the sketch still under defined at the same 3 freedoms,
    // solved: nothing in conflict, not offered. The same read over defined, solved, a
    // dimension redundant: an edit's read is so where its value took the solution to a
    // configuration at which rows that were independent depend (a triangle flattened, say:
    // for a solved sketch the diagnosis is taken again at the solution, M3.4's load),
    // agreeing there, the freedoms up by one. Nothing in conflict and the solve not refused,
    // so not offered: the edited dimension needn't be in the new group, SolidWorks prompts
    // for no edit, and the state says over defined (which offered the edit once, under the
    // old rule; it's no measure now).
    let (sketch, edit) = edit_on(&states_at(SketchState::UnderDefined, 3, None, &[]));
    let read = edit_read(
        &sketch,
        &[
            ("t0000101", ConstraintState::Satisfied),
            ("k0000009", ConstraintState::Redundant),
        ],
        SketchState::UnderDefined,
        3,
    );
    assert_eq!(offer(&read, edit.revision, &edit), None);
    let over = edit_read(
        &sketch,
        &[
            ("t0000101", ConstraintState::Satisfied),
            ("k0000009", ConstraintState::Redundant),
        ],
        SketchState::OverDefined,
        4,
    );
    assert_eq!(offer(&over, edit.revision, &edit), None);
    // k0000009 conflicting before: the solve refused. The edit's read puts the dimension in
    // conflict too: newly, offered, though the state isn't new; k0000009 alone, as before:
    // not.
    let (sketch, edit) = edit_on(&conflict(
        0,
        &[
            ("t0000101", ConstraintState::Unsolved),
            ("k0000009", ConstraintState::Conflicting),
        ],
    ));
    let flags_it = edit_read(
        &sketch,
        &[
            ("t0000101", ConstraintState::Conflicting),
            ("k0000009", ConstraintState::Conflicting),
        ],
        SketchState::OverDefined,
        0,
    );
    assert_eq!(
        offer(&flags_it, edit.revision, &edit).map(|o| o.state),
        Some(ConstraintState::Conflicting)
    );
    let same = edit_read(
        &sketch,
        &[
            ("t0000101", ConstraintState::Unsolved),
            ("k0000009", ConstraintState::Conflicting),
        ],
        SketchState::OverDefined,
        0,
    );
    assert_eq!(offer(&same, edit.revision, &edit), None);
    // With another change between the edit's read and the edit, the edit is judged by its
    // dimension's own state: newly in conflict, offered; not in conflict, not.
    let between = Placement {
        revision: edit.revision.next().unwrap(),
        ..edit
    };
    assert!(offer(&flags_it, between.revision, &between).is_some());
    assert_eq!(offer(&same, between.revision, &between), None);
    // But an edit's dimension in conflict already in the read before: not offered again,
    // whichever client's change came between.
    let in_conflict_before = Placement {
        kind: PlacementKind::Edit {
            before_prompted_refusal: true,
            before_conflicting: [id("k0000009"), id("t0000101")].into_iter().collect(),
        },
        ..between
    };
    assert_eq!(
        offer(&flags_it, in_conflict_before.revision, &in_conflict_before),
        None
    );
    // An add's is judged by its own flag alone, as before: offered.
    let added = Placement {
        kind: PlacementKind::Add {
            before_prompted_refusal: true,
            dofs: Some(0),
        },
        ..in_conflict_before
    };
    assert!(offer(&flags_it, added.revision, &added).is_some());
}

// --- SD7 by the dimension's own row: c3 as amended (Fable, 2026-11-09,
// c3-refused-sketch-fable.md) -----------------------------------------------------------

/// States in `of` with `dofs` freedoms, each constraint named in its state, the solve refused
/// with `problem`, if any.
fn states_at(
    of: SketchState,
    dofs: i32,
    problem: Option<ErrorCode>,
    constraints: &[(&str, ConstraintState)],
) -> SketchStates {
    let mut states = states(of);
    states.dofs = dofs;
    states.solve_problem = problem.map(|code| Error::new(code, "refused"));
    for (k, state) in constraints {
        states.constraints.insert(id(k), *state);
    }
    states
}

/// A read of the sketch `members` in the states `states`.
fn read_on(members: &Sketch, states: SketchStates) -> SketchRead {
    SketchRead {
        states,
        ..read_with(members.clone(), &[], SketchState::UnderDefined)
    }
}

/// The corner's `length` of A, 25, placed as t0000101 by the tool (its add revision 2) on a
/// read in the states `before`: the sketch it leaves, and its placement.
fn placed_on(before: SketchStates) -> (Sketch, Placement) {
    let mut d = Dim::new(corner());
    d.states = before;
    d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
    let placement = d.tool.placement().unwrap();
    assert_eq!(placement.constraint, id("t0000101"));
    (d.sketch, placement)
}

/// That `length`'s value edited (`set_field`, revision 3) on revision 2's read, in the states
/// `before`, as the app records an edit (`Edited::of`): the sketch, and the edit's placement.
fn edit_on(before: &SketchStates) -> (Sketch, Placement) {
    let (sketch, added) = placed_on(under());
    let edit = Placement {
        revision: added.revision.next().unwrap(),
        read: added.revision,
        kind: PlacementKind::edit_on(before),
        ..added
    };
    (sketch, edit)
}

/// States refused `over_constrained`, over defined, with `dofs` freedoms.
fn conflict(dofs: i32, constraints: &[(&str, ConstraintState)]) -> SketchStates {
    states_at(
        SketchState::OverDefined,
        dofs,
        Some(ErrorCode::OverConstrained),
        constraints,
    )
}

#[test]
fn a_dependent_add_on_a_refused_sketch_is_offered_by_its_freedoms_whatever_its_own_state() {
    // #429 round 1, R1, by hand. Placed on a read refused `over_constrained` by k0000009,
    // in conflict elsewhere, 5 freedoms. The add's read refused alike, 5 freedoms still: the
    // dimension's row is dependent, so offered, whichever of its group the contest left out:
    // it (redundant), or its partner k0000008 (it `unsolved`, which its own state alone
    // wouldn't offer). The solve was refused already, so not newly.
    use ConstraintState::{Conflicting, Redundant, Unsolved};
    let (sketch, placement) = placed_on(conflict(5, &[("k0000009", Conflicting)]));
    for (own, partner) in [(Unsolved, Redundant), (Redundant, Unsolved)] {
        let after = read_on(
            &sketch,
            conflict(
                5,
                &[
                    ("t0000101", own),
                    ("k0000008", partner),
                    ("k0000009", Conflicting),
                ],
            ),
        );
        assert_eq!(
            offer(&after, placement.revision, &placement).map(|o| o.state),
            Some(own)
        );
    }
}

#[test]
fn an_add_newly_refusing_an_over_defined_sketch_that_solved_is_offered() {
    // #429 round 1, R3, by hand. Placed on a read over defined but solved (k0000009, a
    // dimension repeating another, redundant), 4 freedoms. The add's read refused
    // `over_constrained`, k0000009 and k0000008 conflicting (the reduced solve failing lists
    // the whole group), the dimension in no group, `unsolved`, 3 freedoms: independent, and
    // not flagged, but the solve is newly refused: offered.
    use ConstraintState::{Conflicting, Redundant, Unsolved};
    let before = states_at(
        SketchState::OverDefined,
        4,
        None,
        &[("k0000009", Redundant)],
    );
    let (sketch, placement) = placed_on(before);
    let after = read_on(
        &sketch,
        conflict(
            3,
            &[
                ("t0000101", Unsolved),
                ("k0000008", Conflicting),
                ("k0000009", Conflicting),
            ],
        ),
    );
    assert_eq!(
        offer(&after, placement.revision, &placement).map(|o| o.state),
        Some(Unsolved)
    );
}

#[test]
fn a_redundant_dimension_edited_into_conflict_on_a_refused_sketch_is_offered() {
    // #429 round 1, R2, by hand. Edited on a read refused `over_constrained` by k0000009,
    // the dimension agreeing with k0000008, and redundant, the contest's pick. Edited to
    // disagree: it and k0000008 conflicting (a group left in conflict lists every member):
    // newly in conflict, offered, though it was flagged before.
    use ConstraintState::{Conflicting, Redundant};
    let (sketch, edit) = edit_on(&conflict(
        3,
        &[("t0000101", Redundant), ("k0000009", Conflicting)],
    ));
    let after = read_on(
        &sketch,
        conflict(
            3,
            &[
                ("t0000101", Conflicting),
                ("k0000008", Conflicting),
                ("k0000009", Conflicting),
            ],
        ),
    );
    assert_eq!(
        offer(&after, edit.revision, &edit).map(|o| o.state),
        Some(Conflicting)
    );
}

#[test]
fn an_edit_is_offered_for_any_constraint_it_newly_sets_in_conflict_and_with_a_change_between_for_its_own()
 {
    // #429 round 1, T1. Edited on a read refused by k0000009 in conflict, the dimension
    // `unsolved` and k0000008, its partner, the contest's pick, redundant. The edit's read:
    // k0000008 newly conflicting, the dimension `unsolved` still (decision 5 lists the pick
    // alone). An edit changes no row, so whatever newly conflicts is taken for its doing
    // (`offer`'s doc has the one case where it isn't): offered. A constraint newly
    // redundant, k0000009 conflicting as before, nothing new in conflict: not offered. With
    // another change between, the attribution is lost: judged by the dimension's own state,
    // `unsolved`, not offered; newly conflicting itself, offered; conflicting before too, not.
    use ConstraintState::{Conflicting, Redundant, Unsolved};
    let (sketch, edit) = edit_on(&conflict(
        3,
        &[
            ("t0000101", Unsolved),
            ("k0000008", Redundant),
            ("k0000009", Conflicting),
        ],
    ));
    let partner = read_on(
        &sketch,
        conflict(
            3,
            &[
                ("t0000101", Unsolved),
                ("k0000008", Conflicting),
                ("k0000009", Conflicting),
            ],
        ),
    );
    assert_eq!(
        offer(&partner, edit.revision, &edit).map(|o| o.state),
        Some(Unsolved)
    );
    let same = read_on(
        &sketch,
        conflict(
            3,
            &[
                ("t0000101", Unsolved),
                ("k0000007", Redundant),
                ("k0000008", Redundant),
                ("k0000009", Conflicting),
            ],
        ),
    );
    assert_eq!(offer(&same, edit.revision, &edit), None);
    let between = Placement {
        revision: edit.revision.next().unwrap(),
        ..edit.clone()
    };
    assert_eq!(offer(&partner, between.revision, &between), None);
    let own = read_on(
        &sketch,
        conflict(
            3,
            &[
                ("t0000101", Conflicting),
                ("k0000008", Conflicting),
                ("k0000009", Conflicting),
            ],
        ),
    );
    assert!(offer(&own, between.revision, &between).is_some());
    let (_, already) = edit_on(&conflict(
        3,
        &[
            ("t0000101", Conflicting),
            ("k0000008", Conflicting),
            ("k0000009", Conflicting),
        ],
    ));
    let already = Placement {
        revision: already.revision.next().unwrap(),
        ..already
    };
    assert_eq!(offer(&own, already.revision, &already), None);
}

#[test]
fn an_edit_with_a_change_between_is_not_offered_for_its_own_redundancy() {
    // #429 round 2, T7. Edited on a read refused by k0000009 in conflict, the dimension
    // `unsolved`, with another change between the edit and its read, so the edit is judged
    // by its dimension's own state. That state newly redundant, or partially redundant, is
    // flagged but in no conflict, and an edit changes no row, so a repetition isn't its
    // doing: not offered. Newly conflicting, it is.
    use ConstraintState::{Conflicting, PartiallyRedundant, Redundant, Unsolved};
    let (sketch, edit) = edit_on(&conflict(
        3,
        &[("t0000101", Unsolved), ("k0000009", Conflicting)],
    ));
    let between = Placement {
        revision: edit.revision.next().unwrap(),
        ..edit
    };
    for (own, offered) in [
        (Redundant, false),
        (PartiallyRedundant, false),
        (Conflicting, true),
    ] {
        let after = read_on(
            &sketch,
            conflict(3, &[("t0000101", own), ("k0000009", Conflicting)]),
        );
        assert_eq!(
            offer(&after, between.revision, &between).is_some(),
            offered,
            "{own:?}"
        );
    }
}

#[test]
fn each_of_an_adds_three_reasons_offers_it_alone() {
    // An add is offered for its row dependent (the freedoms where they were), for its own
    // flag, or for the solve newly refused; each alone offers it, and none offers nothing.
    // Placed on a read with 5 freedoms: one refused `over_constrained` (k0000009 in
    // conflict), so no read newly refuses the solve; one over defined but solved (k0000009 a
    // dimension repeating another, redundant), and one refused `invalid` (a solution that
    // can't be built), so a read refused over defined newly refuses it. The add's read is
    // refused `over_constrained`, k0000009 in conflict, and:
    // - the dimension `unsolved`, 5 freedoms: the rank alone;
    // - it conflicting, 4 freedoms: its own flag alone;
    // - it `unsolved`, 4 freedoms: neither, so offered only where the solve is newly refused.
    use ConstraintState::{Conflicting, Redundant, Unsolved};
    let befores = [
        (conflict(5, &[("k0000009", Conflicting)]), false),
        (
            states_at(
                SketchState::OverDefined,
                5,
                None,
                &[("k0000009", Redundant)],
            ),
            true,
        ),
        (
            states_at(
                SketchState::Invalid,
                5,
                Some(ErrorCode::InvalidResult),
                &[("k0000009", Unsolved)],
            ),
            true,
        ),
    ];
    for (before, newly_refused) in befores {
        let (sketch, placement) = placed_on(before.clone());
        for (own, dofs, offered) in [
            (Unsolved, 5, true),
            (Conflicting, 4, true),
            (Unsolved, 4, newly_refused),
        ] {
            let after = read_on(
                &sketch,
                conflict(dofs, &[("t0000101", own), ("k0000009", Conflicting)]),
            );
            assert_eq!(
                offer(&after, placement.revision, &placement).is_some(),
                offered,
                "{before:?} {own:?} {dofs}"
            );
        }
    }
}

#[test]
fn an_add_on_or_to_a_translations_refusal_is_never_judged_by_its_freedoms() {
    // A translation's refusal (`invalid_input`) diagnoses the geometry alone, so its freedoms
    // count no constraint and compare with nothing. Placed on one with 8, the add's read that
    // refusal again with 8: not offered (invalid, no prompt, the dimension not flagged).
    // Placed on a solved read with 3, the add's read a translation's refusal with 8: not
    // offered. Placed on a read refused `invalid_result` with 3 (its diagnosis counts the
    // constraints), the add's read refused `over_constrained` with 3: dependent, offered. A
    // load's refusal is `invalid_result`, whose diagnosis counts the constraints
    // (`Translation::solve`), and compares: its third case.
    use ConstraintState::{Conflicting, Unsolved};
    let untranslated = |dofs| {
        states_at(
            SketchState::Invalid,
            dofs,
            Some(ErrorCode::InvalidInput),
            &[],
        )
    };
    let after = |dofs| {
        states_at(
            SketchState::Invalid,
            dofs,
            Some(ErrorCode::InvalidInput),
            &[("t0000101", Unsolved)],
        )
    };
    let (sketch, placement) = placed_on(untranslated(8));
    let read = read_on(&sketch, after(8));
    assert_eq!(offer(&read, placement.revision, &placement), None);
    let (sketch, placement) = placed_on(states_at(SketchState::UnderDefined, 3, None, &[]));
    let read = read_on(&sketch, after(8));
    assert_eq!(offer(&read, placement.revision, &placement), None);
    // A solution that can't be built, or one a load can't translate again: `invalid_result`,
    // with the first solve's diagnosis.
    let unbuildable = states_at(SketchState::Invalid, 3, Some(ErrorCode::InvalidResult), &[]);
    let (sketch, placement) = placed_on(unbuildable);
    let read = read_on(
        &sketch,
        conflict(3, &[("t0000101", Unsolved), ("k0000009", Conflicting)]),
    );
    assert!(offer(&read, placement.revision, &placement).is_some());
}

#[test]
fn an_add_on_a_refused_sketch_is_offered_for_any_flag_of_its_own_and_an_edit_only_for_a_conflict() {
    // #429 round 1, T3. Placed on a read refused `over_constrained` by k0000009, 5 freedoms;
    // the add's read refused alike, 4 freedoms (its row independent), so neither its freedoms
    // nor a newly refused solve offer it: its own flag does, conflicting, redundant, or partially
    // redundant. An edit on the same read whose read has its dimension newly redundant or
    // partially redundant, not in conflict, isn't offered (an edit changes no row, so only a
    // conflict is its doing); newly in conflict, it is.
    use ConstraintState::{Conflicting, PartiallyRedundant, Redundant};
    let before = conflict(5, &[("k0000009", Conflicting)]);
    let (sketch, placement) = placed_on(before.clone());
    let (_, edit) = edit_on(&before);
    for own in [Conflicting, Redundant, PartiallyRedundant] {
        let after = read_on(
            &sketch,
            conflict(4, &[("t0000101", own), ("k0000009", Conflicting)]),
        );
        assert_eq!(
            offer(&after, placement.revision, &placement).map(|o| o.state),
            Some(own)
        );
        assert_eq!(
            offer(&after, edit.revision, &edit).is_some(),
            own == Conflicting,
            "{own:?}"
        );
    }
}

// --- The Modify box's reading, for a placed dimension's edit too ---------------------

/// Each dimension a document holds, with its current value: every length kind at 7 mm,
/// the angle at 45°.
fn dimensions() -> Vec<Form> {
    let v = mm("7");
    vec![
        Form::Length {
            line: el("n0000001"),
            value: v,
            driving: true,
        },
        Form::Distance {
            a: el("p0000001"),
            b: el("p0000002"),
            value: v,
            driving: true,
        },
        Form::DistanceX {
            a: el("p0000001"),
            b: el("p0000002"),
            value: v,
            driving: true,
        },
        Form::DistanceY {
            a: el("p0000001"),
            b: el("p0000002"),
            value: v,
            driving: true,
        },
        Form::PointLineDistance {
            point: el("p0000001"),
            line: el("n0000001"),
            value: v,
            side: LineSide::Right,
            driving: true,
        },
        Form::Radius {
            curve: el("k0000001"),
            value: v,
            driving: true,
        },
        Form::Diameter {
            curve: el("k0000001"),
            value: v,
            driving: true,
        },
        Form::Angle {
            a: el("n0000001"),
            b: el("n0000002"),
            reversed: true,
            value: deg("45"),
            driving: true,
        },
    ]
}

/// The refusal's words, for a value refused.
fn refusal(read: Result<Typed, Message>) -> String {
    match read {
        Err(Message::ValueRefused(error)) => error.message().to_owned(),
        other => panic!("not refused as a value: {other:?}"),
    }
}

/// `form`'s value as a placed dimension `kb000004`'s, in the sketch `s0000001`, holding
/// `expression`, over `parameters`.
fn field<'a>(
    sketch: &'a FeatureId,
    form: &Form,
    expression: Option<&'a str>,
    parameters: &'a [crate::document::Parameter],
) -> TypedField<'a> {
    TypedField::dimension(
        sketch,
        "constraints.kb000004.value",
        form,
        expression,
        parameters,
    )
    .unwrap()
}

#[test]
fn an_edit_box_reads_each_dimensions_value_as_the_document_does() {
    let sketch = sketch_id();
    for form in dimensions() {
        let angle = matches!(form, Form::Angle { .. });
        let read_typed = |text: &str| read_typed(&field(&sketch, &form, None, &[]), text);
        // 12.5, read as the form's quantity, whatever its current value, and written for
        // `set_field` as the document writes it.
        let read = read_typed("12.5").unwrap();
        let want = if angle {
            TypedValue::Angle(deg("12.5"))
        } else {
            TypedValue::Length(mm("12.5"))
        };
        assert_eq!(read, Typed::Value(want.clone()), "{form:?}");
        assert_eq!(
            read.node(),
            Some(json::Node {
                at: json::At::UNPLACED,
                value: json::Value::Number("12.5".to_owned()),
            }),
            "{form:?}"
        );
        // An exponent is read exactly and written out plainly: 1.05e1 is 10.5.
        assert_eq!(
            read_typed(" 1.05e1 ").unwrap().node().unwrap().value,
            json::Value::Number("10.5".to_owned()),
            "{form:?}"
        );
        // A unit word of the form's kind: 12.5 mm, or 12.5 deg, is 12.5.
        let unit = if angle { "12.5 deg" } else { "12.5 mm" };
        assert_eq!(read_typed(unit).unwrap(), Typed::Value(want), "{form:?}");
        // JSON's other values, and text, get the string refusal in the form's kind's words.
        let what = if angle {
            "an angle in degrees"
        } else {
            "a length in millimetres"
        };
        for text in ["true", "\"5\"", "", "[1]"] {
            assert_eq!(
                refusal(read_typed(text)),
                format!("constraints.kb000004.value is a string, not {what} or an expression"),
                "{form:?} {text:?}"
            );
        }
        // Past the quantity's decimals: a length's 6 (nanometres), an angle's 9
        // (nanodegrees); seven decimals are an angle's to hold.
        if angle {
            assert_eq!(
                read_typed("0.0000001").unwrap(),
                Typed::Value(TypedValue::Angle(Angle::from_ndeg(100)))
            );
            assert!(
                refusal(read_typed("0.0000000001"))
                    .contains("0.0000000001 has more than 9 decimals"),
                "{form:?}"
            );
        } else {
            assert!(
                refusal(read_typed("0.0000001")).contains("0.0000001 has more than 6 decimals"),
                "{form:?}"
            );
        }
        // Past what a document holds, i64::MAX units: 9223372036854.775807 mm, or
        // 9223372036.854775807°. 1e10 is a length's to hold, too large for an angle; 1e13
        // too large for either.
        if angle {
            assert!(refusal(read_typed("1e10")).contains("1e10 is too large"));
        } else {
            assert_eq!(
                read_typed("1e10").unwrap(),
                Typed::Value(TypedValue::Length(Length::from_nm(10_000_000_000_000_000)))
            );
        }
        assert!(
            refusal(read_typed("1e13")).contains("1e13 is too large"),
            "{form:?}"
        );
        // A refused number of 24 characters is repeated to its first 20.
        assert!(
            refusal(read_typed("0.0000000000000000000001"))
                .starts_with("0.000000000000000000… has more than"),
            "{form:?}"
        );
    }
}

#[test]
fn a_form_that_isnt_a_dimension_is_no_field() {
    let sketch = sketch_id();
    let horizontal = Form::Horizontal {
        line: el("n0000001"),
    };
    assert!(
        TypedField::dimension(
            &sketch,
            "constraints.kb000004.value",
            &horizontal,
            None,
            &[]
        )
        .is_none()
    );
}

#[test]
fn a_reference_dimension_is_no_field_and_a_driving_one_is_its_kinds() {
    // Fable's ruling (docs/design/m7.0-parameters.md, section 7): a reference dimension has
    // no Modify box, as a relation has none. Each of the eight forms driving: the angle an
    // angle field, the other seven a length field; each made a reference: none.
    let sketch = sketch_id();
    for form in dimensions() {
        let angle = matches!(form, Form::Angle { .. });
        let driving =
            TypedField::dimension(&sketch, "constraints.kb000004.value", &form, None, &[])
                .unwrap_or_else(|| panic!("{form:?}"));
        assert_eq!(
            driving.kind,
            if angle {
                crate::expr::Field::Angle
            } else {
                crate::expr::Field::Length
            },
            "{form:?}"
        );
        let mut reference = form.clone();
        match &mut reference {
            Form::Length { driving, .. }
            | Form::Distance { driving, .. }
            | Form::DistanceX { driving, .. }
            | Form::DistanceY { driving, .. }
            | Form::PointLineDistance { driving, .. }
            | Form::Radius { driving, .. }
            | Form::Diameter { driving, .. }
            | Form::Angle { driving, .. } => *driving = false,
            other => panic!("not a dimension: {other:?}"),
        }
        assert!(
            TypedField::dimension(&sketch, "constraints.kb000004.value", &reference, None, &[])
                .is_none(),
            "{reference:?}"
        );
    }
}

#[test]
fn a_number_past_a_literals_bounds_with_a_unit_word_is_refused_in_the_literals_words() {
    // Fable's ruling (docs/design/m7.0-parameters.md, sections 4.1 and 7): an optional `-`,
    // a number, and one unit word, of any kind, whose number passes a literal's bounds, is
    // refused in section 4.1's words for the number, quoted as typed (trimmed) with no `=`,
    // the number without its sign, before the unit word's kind is looked at.
    let sketch = sketch_id();
    let length = Form::Length {
        line: el("n0000001"),
        value: mm("10"),
        driving: true,
    };
    let angle = Form::Angle {
        a: el("n0000001"),
        b: el("n0000002"),
        reversed: false,
        value: deg("45"),
        driving: true,
    };
    const PATH: &str = "constraints.kb000004.value";
    let plain = |t: &str, n: &str| {
        format!(
            "\"{t}\" writes {n}, whose plain decimal is longer than the 32 characters a number may be"
        )
    };
    let refused = |form: &Form, text: &str| -> Error {
        match read_typed(&field(&sketch, form, None, &[]), text) {
            Err(Message::ValueRefused(error)) => error,
            other => panic!("{text:?}: {other:?}"),
        }
    };
    let literal_words = |error: &Error| {
        (
            error.code(),
            error.feature().map(str::to_owned),
            error.parameter().map(str::to_owned),
            error.message().to_owned(),
            error.cause().map(str::to_owned),
            error.suggestion().map(str::to_owned),
        )
    };
    let want = |message: String| {
        (
            ErrorCode::InvalidInput,
            Some("s0000001".to_owned()),
            Some(PATH.to_owned()),
            message,
            None,
            None,
        )
    };
    // 1e400's plain decimal is 401 characters; 1e32's 33; 1e-40's 0.000…1, 42.
    for (text, quoted, number) in [
        ("1e400 mm", "1e400 mm", "1e400"),
        ("1e32 mm", "1e32 mm", "1e32"),
        ("1e-40 mm", "1e-40 mm", "1e-40"),
        ("-1e400 mm", "-1e400 mm", "1e400"),
        (" 1e400 mm ", "1e400 mm", "1e400"),
        ("1e400mm", "1e400mm", "1e400"),
        // An angle's unit word at a length: the literal's words, not "is an angle".
        ("1e400 deg", "1e400 deg", "1e400"),
    ] {
        assert_eq!(
            literal_words(&refused(&length, text)),
            want(plain(quoted, number)),
            "{text:?}"
        );
    }
    // 0.123456789012345678: 18 significant digits.
    assert_eq!(
        literal_words(&refused(&length, "0.123456789012345678 mm")),
        want(
            "\"0.123456789012345678 mm\" writes 0.123456789012345678, with more than the 17 significant digits a number may have"
                .to_owned()
        )
    );
    // At an angle dimension, the same words.
    assert_eq!(
        literal_words(&refused(&angle, "1e400 mm")),
        want(plain("1e400 mm", "1e400"))
    );
    // 1e31 fits (32 characters): past what a length holds, as before.
    assert_eq!(
        refused(&length, "1e31 mm").message(),
        format!("\"1e31 mm\" is 1e31 mm, beyond what {PATH} can hold")
    );
    // Not that shape: the string refusal, unchanged.
    let string = format!("{PATH} is a string, not a length in millimetres or an expression");
    for text in ["1e400 mm + 1", "1e400 furlongs", "1e400 MM", "1e400 mm mm"] {
        assert_eq!(refused(&length, text).message(), string, "{text:?}");
    }
    // At the `number` parameter `holes`: the same words, `feature` null.
    let holes = TypedField {
        feature: None,
        path: "parameters.holes.value",
        kind: crate::expr::Field::Number,
        expression: None,
        parameters: &[],
    };
    let Err(Message::ValueRefused(error)) = read_typed(&holes, "1e400 mm") else {
        panic!("not refused");
    };
    assert_eq!(
        literal_words(&error),
        (
            ErrorCode::InvalidInput,
            None,
            Some("parameters.holes.value".to_owned()),
            plain("1e400 mm", "1e400"),
            None,
            None
        )
    );
    // A number alone: the document's words, unchanged.
    assert!(
        refused(&length, "1e400")
            .message()
            .contains("1e400 is too large"),
        "1e400"
    );
}

#[test]
fn the_design_examples_of_the_modify_boxs_core() {
    // docs/design/m7.0-parameters.md, sections 7 and 10, each as written there.
    let sketch = sketch_id();
    let length = Form::Length {
        line: el("n0000001"),
        value: mm("10"),
        driving: true,
    };
    // `6 mm` sent as 6 and `1 in` as 25.4, numbers.
    for (text, number) in [("6 mm", "6"), ("1 in", "25.4")] {
        assert_eq!(
            read_typed(&field(&sketch, &length, None, &[]), text)
                .unwrap()
                .node()
                .unwrap()
                .value,
            json::Value::Number(number.to_owned()),
            "{text:?}"
        );
    }
    // `90 deg` at a length dimension, in section 4.3's words, quoted as typed.
    let Err(Message::ValueRefused(error)) =
        read_typed(&field(&sketch, &length, None, &[]), "90 deg")
    else {
        panic!("not refused");
    };
    assert_eq!(
        (
            error.code(),
            error.feature(),
            error.parameter(),
            error.message(),
            error.cause(),
            error.suggestion()
        ),
        (
            ErrorCode::InvalidInput,
            Some("s0000001"),
            Some("constraints.kb000004.value"),
            "\"90 deg\" is an angle, and constraints.kb000004.value is a length",
            None,
            None
        )
    );
    // `Width=50` at a length dimension: section 4.1's string refusal at its path.
    let Err(Message::ValueRefused(error)) =
        read_typed(&field(&sketch, &length, None, &[]), "Width=50")
    else {
        panic!("not refused");
    };
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("constraints.kb000004.value"),
            "constraints.kb000004.value is a string, not a length in millimetres or an expression",
            Some(
                "write a number, such as 10.5, or an expression starting with =, such as \"=width / 2\""
            ),
        )
    );
    // At an angle dimension, kb000007, in the angle's words.
    let angle = Form::Angle {
        a: el("n0000001"),
        b: el("n0000002"),
        reversed: false,
        value: deg("30"),
        driving: true,
    };
    let at_angle =
        TypedField::dimension(&sketch, "constraints.kb000007.value", &angle, None, &[]).unwrap();
    let Err(Message::ValueRefused(error)) = read_typed(&at_angle, "Width=50") else {
        panic!("not refused");
    };
    assert_eq!(
        (error.parameter(), error.message(), error.suggestion()),
        (
            Some("constraints.kb000007.value"),
            "constraints.kb000007.value is a string, not an angle in degrees or an expression",
            Some(
                "write a number, such as 45, or an expression starting with =, such as \"=360 deg / n\""
            ),
        )
    );
    // `6 mm` at the `number` parameter `holes`: `feature` null, cause and suggestion null.
    let holes = TypedField {
        feature: None,
        path: "parameters.holes.value",
        kind: crate::expr::Field::Number,
        expression: None,
        parameters: &[],
    };
    let Err(Message::ValueRefused(error)) = read_typed(&holes, "6 mm") else {
        panic!("not refused");
    };
    assert_eq!(
        (
            error.code(),
            error.feature(),
            error.parameter(),
            error.message(),
            error.cause(),
            error.suggestion()
        ),
        (
            ErrorCode::InvalidInput,
            None,
            Some("parameters.holes.value"),
            "\"6 mm\" is a length, and parameters.holes.value is a number with no unit",
            None,
            None
        )
    );
    // A plain number there is its number.
    assert_eq!(
        read_typed(&holes, "4").unwrap().node().unwrap().value,
        json::Value::Number("4".to_owned())
    );
}

#[test]
fn an_expression_typed_is_worked_out_unless_it_reads_a_parameter_with_no_value() {
    // `w` 40; `bad` "=nowhere * 2", which has no value (it reads a name no parameter has).
    let sketch = sketch_id();
    let w = length_parameter("w", "40");
    let bad = crate::document::Parameter {
        name: "bad".to_owned(),
        kind: crate::document::ParameterKind::Length,
        value: crate::document::ParameterValue::Expression("=nowhere * 2".to_owned()),
        note: None,
    };
    let length = Form::Length {
        line: el("n0000001"),
        value: mm("15"),
        driving: true,
    };
    let with_bad = [w.clone(), bad];
    let at = field(&sketch, &length, None, &with_bad);
    // Reading `bad`, it's sent as it reads, for the gate to refuse by `bad`'s own name.
    assert_eq!(
        read_typed(&at, "=bad + w").unwrap(),
        Typed::Expression("=bad + w".to_owned())
    );
    // Not reading it, it's worked out: an angle at a length is refused here, as it is with
    // no `bad` at all.
    let alone = [w];
    let refusal = |parameters: &[crate::document::Parameter]| match read_typed(
        &field(&sketch, &length, None, parameters),
        "=w * 1 deg / 1 mm",
    ) {
        Err(Message::ValueRefused(error)) => error,
        other => panic!("{other:?}"),
    };
    assert_eq!(refusal(&with_bad), refusal(&alone));
}

#[test]
fn a_number_typed_where_an_expression_drives_the_dimension_is_answered_as_data() {
    // `width` 40, `pitch` 10, `hole_y` "=(width - pitch) / 2" (15).
    let sketch = sketch_id();
    let parameters = vec![
        length_parameter("width", "40"),
        length_parameter("pitch", "10"),
        crate::document::Parameter {
            name: "hole_y".to_owned(),
            kind: crate::document::ParameterKind::Length,
            value: crate::document::ParameterValue::Expression("=(width - pitch) / 2".to_owned()),
            note: None,
        },
    ];
    let length = Form::Length {
        line: el("n0000001"),
        value: mm("15"),
        driving: true,
    };
    // At `=hole_y`, whose own value is an expression: held, carrying `=hole_y`.
    let at = field(&sketch, &length, Some("=hole_y"), &parameters);
    for text in ["12", "12 mm"] {
        assert_eq!(
            read_typed(&at, text).unwrap(),
            Typed::Held {
                expression: "=hole_y".to_owned(),
                value: TypedValue::Length(mm("12")),
            },
            "{text:?}"
        );
        assert_eq!(read_typed(&at, text).unwrap().node(), None);
    }
    // At `=width / 2`: held too.
    let at = field(&sketch, &length, Some("=width / 2"), &parameters);
    assert!(matches!(read_typed(&at, "12").unwrap(), Typed::Held { .. }));
    // At `=width`, whose own value is a number: `set_parameter` of `width` is offered.
    let at = field(&sketch, &length, Some("=width"), &parameters);
    assert_eq!(
        read_typed(&at, "45").unwrap(),
        Typed::SetParameter {
            name: "width".to_owned(),
            value: TypedValue::Length(mm("45")),
        }
    );
    // An expression typed there replaces it, as sent.
    assert_eq!(
        read_typed(&at, "=pitch * 2").unwrap(),
        Typed::Expression("=pitch * 2".to_owned())
    );
    // `=hole_y` typed reads: 15 mm, a length.
    assert_eq!(
        read_typed(&field(&sketch, &length, None, &parameters), "hole_y").unwrap(),
        Typed::Expression("=hole_y".to_owned())
    );
}

// --- Any events at all -----------------------------------------------------------------

mod property {
    use proptest::prelude::*;
    use proptest::test_runner::RngSeed;

    use super::*;

    /// Something of every kind to pick: two lines meeting, a parallel one, a construction
    /// line, a circle, an arc, lone points (two at one place), and points far apart.
    fn busy() -> Sketch {
        let mut s = construction(
            with_line(corner(), "n000000c", [-20.0, -20.0], [-20.0, 40.0]),
            "n000000c",
        );
        s = with_line(s, "n000000d", [15.0, 30.0], [35.0, 30.0]);
        s = with_circle(s, "k0000001", [40.0, -20.0], 6.0);
        s.points.push(point("c0000009", 50.0, 50.0));
        s.points.push(point("q0000003", 60.0, 50.0));
        s.points.push(point("q0000004", 50.0, 60.0));
        s.arcs.push(SketchArc {
            id: id("a0000001"),
            center: id("c0000009"),
            start: id("q0000003"),
            end: id("q0000004"),
            construction: false,
        });
        s = with_point(s, "p0000001", [5.0, 45.0]);
        s = with_point(s, "p0000002", [5.0, 45.0]);
        s = with_point(s, "p0000003", [-900_000.0, 0.0]);
        with_point(s, "p0000004", [900_000.0, 1.0])
    }

    fn coordinate() -> impl Strategy<Value = f64> {
        prop_oneof![
            8 => -40.0..70.0f64,
            3 => prop::sample::select(vec![
                0.0, 5.0, 10.0, 15.0, 20.0, 30.0, 40.0, 45.0, 50.0, 60.0, -20.0,
            ]),
            1 => prop::sample::select(vec![
                -900_000.0, 900_000.0, 1e300, f64::NAN, f64::INFINITY, 1e-300,
            ]),
        ]
    }

    fn text() -> impl Strategy<Value = String> {
        prop_oneof![
            3 => prop::sample::select(vec![
                "10", "-10", "0", "-0", "45", "360", "400", "1e400", "0.0000001", "abc", "",
                "10/3", "1e7", "2.5", "1000000", "0.000001",
            ])
            .prop_map(str::to_owned),
            1 => ".{0,12}",
        ]
    }

    fn event() -> impl Strategy<Value = DimensionEvent> {
        let at = || (coordinate(), coordinate()).prop_map(|(x, y)| [x, y]);
        prop_oneof![
            4 => at().prop_map(DimensionEvent::Press),
            4 => at().prop_map(DimensionEvent::Move),
            4 => at().prop_map(DimensionEvent::Release),
            1 => at().prop_map(DimensionEvent::RightClick),
            2 => Just(DimensionEvent::Escape),
            2 => Just(DimensionEvent::Enter),
            2 => text().prop_map(DimensionEvent::Typed),
            1 => Just(DimensionEvent::Cancel),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 600,
            failure_persistence: None,
            rng_seed: RngSeed::Fixed(0x5d_1300),
            ..ProptestConfig::default()
        })]

        /// Whatever the events and the tolerance: nothing panics; every add the tool makes
        /// is one driving dimension the gate takes (`Dim::send` puts each through it, the
        /// next event against the sketch it leaves), and writes as a request's lists.
        #[test]
        fn any_events_make_only_driving_dimensions_the_gate_takes(
            events in prop::collection::vec(event(), 0..48),
            tolerance in prop::sample::select(vec![0.0, 1e-9, 0.5, 5.0, 1e3, f64::NAN, -1.0]),
        ) {
            let mut d = Dim::new(busy());
            d.tolerance = tolerance;
            for event in events {
                d.send(event);
            }
            for members in &d.made {
                prop_assert!(crate::command::NewMembers::of(members).is_ok());
                prop_assert_eq!(members.constraints[0].form.driving(), Some(true));
            }
        }
    }
}

/// `set_field`'s refusal of `constraints.<k>.driving` set to false where `k` holds
/// `expression`, as section 4.3 words it: what Driven says where it's off.
fn driven_refused(k: &str, expression: &str) -> Error {
    Error::new(
        ErrorCode::InvalidInput,
        format!(
            "constraints.{k} is driven by \"{expression}\": write its value as a number before making it a reference"
        ),
    )
    .with_feature("s0000001")
    .with_parameter(format!("constraints.{k}.driving"))
}

#[test]
fn driven_is_off_where_the_read_the_offer_is_judged_on_holds_an_expression_for_the_dimension() {
    // Fable's SD7 ruling (docs/design/m7.0-parameters.md, section 7). The edit's read, over
    // defined with t0000101 in conflict, offers it whatever its expressions say; Driven is
    // off, saying `set_field`'s refusal, only where that read holds an expression for
    // t0000101 itself. Leave and Cancel are as for any dimension.
    let three = Revision::OPENED.next().unwrap().next().unwrap();
    let (sketch, edit) = edit_on(&states(SketchState::FullyDefined));
    let mut read = edit_read(
        &sketch,
        &[("t0000101", ConstraintState::Conflicting)],
        SketchState::OverDefined,
        0,
    );
    let driven = OfferRequest::driven(three, sketch_id(), &id("t0000101"));
    // An edit typed as a number in place of an expression: its read, after it, holds none.
    // The read decides, not what the dimension held before: on.
    let on = offer(&read, three, &edit).unwrap();
    assert_eq!(on.driven_refusal(), None);
    assert_eq!(on.request(OfferChoice::Driven), Some(driven.clone()));
    // Another dimension's expression alone: on.
    read.expressions = BTreeMap::from([(id("k0000009"), "=w".to_owned())]);
    let on = offer(&read, three, &edit).unwrap();
    assert_eq!(on.driven_refusal(), None);
    assert_eq!(on.request(OfferChoice::Driven), Some(driven));
    // Its own: off, saying why; nothing sent for it.
    read.expressions = BTreeMap::from([(id("t0000101"), "=w".to_owned())]);
    let off = offer(&read, three, &edit).unwrap();
    assert_eq!(off.constraint, id("t0000101"));
    assert_eq!(
        off.driven_refusal(),
        Some(&driven_refused("t0000101", "=w"))
    );
    assert_eq!(off.request(OfferChoice::Driven), None);
    assert_eq!(off.request(OfferChoice::Leave), None);
    assert_eq!(
        off.request(OfferChoice::Cancel),
        Some(OfferRequest::Undo {
            revision: three,
            to: None
        })
    );
    // The refusal is the one the commands word: the same function's.
    assert_eq!(
        driven_refusal("s0000001", "constraints.t0000101", "=w"),
        driven_refused("t0000101", "=w")
    );
}

#[test]
fn smart_dimensions_own_offer_has_driven_off_where_its_read_holds_the_dimensions_expression() {
    // The add's read (revision 2), refused over defined with t0000101 in conflict, given to
    // the tool as its context: the tool's open offer is the one `offer` gives the same read,
    // Driven off where the context's expressions hold t0000101's, on where they don't.
    let made = Revision::OPENED.next().unwrap();
    for (expressions, refused) in [
        (BTreeMap::new(), None),
        (
            BTreeMap::from([(id("t0000101"), "=w / 2".to_owned())]),
            Some(driven_refused("t0000101", "=w / 2")),
        ),
    ] {
        let mut d = Dim::new(corner());
        d.click(20.0, 10.0).click(20.0, 30.0).typed("25").enter();
        let added = d.tool.placement().unwrap();
        assert_eq!(
            (added.constraint.clone(), added.revision),
            (id("t0000101"), made)
        );
        let mut read = read_of(
            d.sketch.clone(),
            "t0000101",
            ConstraintState::Conflicting,
            SketchState::OverDefined,
        );
        read.states.solve_problem = Some(Error::new(ErrorCode::OverConstrained, "refused"));
        read.expressions = expressions;
        let sketch_id = sketch_id();
        let context = Context {
            sketch_id: &sketch_id,
            revision: made,
            sketch: &read.members,
            tolerance: TOLERANCE,
            automatic_relations: true,
            construction: false,
            states: &read.states,
            axes: Axes::BOTH,
            parameters: &[],
            expressions: &read.expressions,
        };
        d.tool.settle(&context);
        let open = d.tool.open_offer().unwrap().clone();
        assert_eq!(Some(open.clone()), offer(&read, made, &added));
        assert_eq!(open.driven_refusal(), refused.as_ref());
        assert_eq!(
            open.request(OfferChoice::Driven).is_some(),
            refused.is_none()
        );
    }
}
