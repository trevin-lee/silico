//! M3.3: each constraint form M3.3 adds, through the bridge, in this process. Expected
//! values are worked out by hand: where each form puts a free point, from a start the
//! solver's first step takes straight there or close, and the degrees of freedom (unknowns
//! less independent equations).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::systems;

use std::collections::BTreeSet;
use std::f64::consts::{FRAC_PI_2, PI};
use std::path::Path;

use silico_core::sketch::{SketchSolver, SketchWorker};
use silico_protocol::{
    Algorithm, Geometry, PointOf, PointValues, SketchGeometry, SketchSystem, SolveStatus, Solved,
    SolverConstraint, Tag, Value,
};
use systems::Builder;

/// The solver meets each constraint to 1e-10 (its convergence); a point lands within a few
/// times that of where it must be.
const CLOSE: f64 = 1e-9;

fn solve(system: &SketchSystem) -> Solved {
    system.check().unwrap();
    silico_sketch::solve(system).unwrap()
}

/// Where `p` is at the values `v`.
fn at(s: &SketchSystem, v: &[f64], p: PointValues) -> [f64; 2] {
    let _ = s;
    [v[p.x.0 as usize], v[p.y.0 as usize]]
}

fn assert_at(got: [f64; 2], want: [f64; 2], tolerance: f64, what: &str) {
    assert!(
        (got[0] - want[0]).abs() <= tolerance && (got[1] - want[1]).abs() <= tolerance,
        "{what}: got {got:?}, want {want:?}"
    );
}

fn fixed_point_values(b: &mut Builder, x: f64, y: f64) -> PointValues {
    PointValues {
        x: b.fixed(x),
        y: b.fixed(y),
    }
}

/// A line the solver keeps, from `a` to `b`.
fn fixed_line(b: &mut Builder, from: (f64, f64), to: (f64, f64)) -> Geometry {
    let start = fixed_point_values(b, from.0, from.1);
    let end = fixed_point_values(b, to.0, to.1);
    b.add(SketchGeometry::Line { start, end })
}

/// A circle the solver keeps.
fn fixed_circle(b: &mut Builder, c: (f64, f64), r: f64) -> Geometry {
    let center = fixed_point_values(b, c.0, c.1);
    let radius = b.fixed(r);
    b.add(SketchGeometry::Circle { center, radius })
}

/// A free point, and its values.
fn free_point(b: &mut Builder, x: f64, y: f64) -> (Geometry, PointValues) {
    let p = b.point_values(x, y);
    (b.add(SketchGeometry::Point(p)), p)
}

fn solved_once(system: &SketchSystem) -> Solved {
    let solved = solve(system);
    assert_eq!(solved.status, SolveStatus::Success, "{solved:?}");
    assert!(solved.conflicting.is_empty() && solved.redundant.is_empty());
    solved
}

#[test]
fn an_angle_reversed_is_to_bs_direction_taken_from_its_end_to_its_start() {
    // A fixed line along +x, (0, 0) to (10, 0), and a line from its end, 10 long, its far
    // end free. 60° from the free line to the fixed one taken back (−x, 180°) puts the free
    // line at 120°: its end at (10, 0) + 10 (cos 120°, sin 120°) = (5, 5√3). Unreversed,
    // 60° to +x puts it at −60°: (15, −5√3). Each drawn near where it lands.
    let s3 = 3f64.sqrt();
    for (reversed, drawn, want) in [
        (true, (4.0, 7.0), [5.0, 5.0 * s3]),
        (false, (16.0, -7.0), [15.0, -5.0 * s3]),
    ] {
        let mut b = Builder::default();
        let fixed = fixed_line(&mut b, (0.0, 0.0), (10.0, 0.0));
        let start = fixed_point_values(&mut b, 10.0, 0.0);
        let end = b.point_values(drawn.0, drawn.1);
        let free = b.add(SketchGeometry::Line { start, end });
        let (sixty, ten) = (b.fixed(PI / 3.0), b.fixed(10.0));
        b.constrain(|tag| SolverConstraint::Angle {
            tag,
            a: free,
            b: fixed,
            reversed,
            value: sixty,
        });
        b.constrain(|tag| SolverConstraint::Distance {
            tag,
            a: PointOf::Start(free),
            b: PointOf::End(free),
            value: ten,
        });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        assert_eq!(solved.dofs, 0, "{reversed}");
        assert_at(at(&s, &solved.values, end), want, CLOSE, "the free end");
    }
}

#[test]
fn two_points_made_level_and_one_above_the_other() {
    for level in [true, false] {
        let mut b = Builder::default();
        let a = b.fixed_point(1.0, 2.0);
        let (q, qv) = free_point(&mut b, 5.0, 7.0);
        let (pa, pq) = (PointOf::Point(a), PointOf::Point(q));
        b.constrain(|tag| {
            if level {
                SolverConstraint::HorizontalPoints { tag, a: pa, b: pq }
            } else {
                SolverConstraint::VerticalPoints { tag, a: pa, b: pq }
            }
        });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        // One equation on two unknowns; the step moves only the coordinate it reads.
        assert_eq!(solved.dofs, 1);
        let want = if level { [5.0, 2.0] } else { [1.0, 7.0] };
        assert_at(at(&s, &solved.values, qv), want, CLOSE, "the free point");
    }
}

#[test]
fn a_points_distance_from_a_line_keeps_the_side_it_starts_on() {
    // 1.1.3's distance is unsigned: from above the line the point lands 2 above it, from
    // below 2 below (the core checks the stored side after the solve).
    for (from, want) in [(5.0, 2.0), (-5.0, -2.0)] {
        let mut b = Builder::default();
        let line = fixed_line(&mut b, (0.0, 0.0), (10.0, 0.0));
        let (p, pv) = free_point(&mut b, 3.0, from);
        let two = b.fixed(2.0);
        b.constrain(|tag| SolverConstraint::PointLineDistance {
            tag,
            point: PointOf::Point(p),
            line,
            value: two,
        });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        assert_eq!(solved.dofs, 1);
        assert_at(at(&s, &solved.values, pv), [3.0, want], CLOSE, "the point");
    }
}

#[test]
fn a_point_on_a_circle_and_on_an_arcs_whole_circle() {
    // A point at (6, 8) put on a circle of radius 5 about the origin lands on it; one at
    // (−6, −8) on a quarter arc from 0° to 90° lands on the arc's circle but not the arc, in
    // the opposite quarter, as FreeCAD's PointOnObject puts it. (Where on the circle is
    // DogLeg's: its trust region doesn't take the first, radial step whole.)
    let mut b = Builder::default();
    let circle = fixed_circle(&mut b, (0.0, 0.0), 5.0);
    let center = fixed_point_values(&mut b, 0.0, 0.0);
    let arc = {
        let radius = b.fixed(5.0);
        let start_angle = b.fixed(0.0);
        let end_angle = b.fixed(FRAC_PI_2);
        let start = fixed_point_values(&mut b, 5.0, 0.0);
        let end = fixed_point_values(&mut b, 0.0, 5.0);
        b.add(SketchGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            start,
            end,
        })
    };
    let (p, pv) = free_point(&mut b, 6.0, 8.0);
    let (q, qv) = free_point(&mut b, -6.0, -8.0);
    b.constrain(|tag| SolverConstraint::PointOnCircle {
        tag,
        point: PointOf::Point(p),
        circle,
    });
    b.constrain(|tag| SolverConstraint::PointOnCircle {
        tag,
        point: PointOf::Point(q),
        circle: arc,
    });
    let s = b.system(Algorithm::DogLeg);
    let solved = solved_once(&s);
    assert_eq!(solved.dofs, 2);
    let radius = |p: [f64; 2]| (p[0] * p[0] + p[1] * p[1]).sqrt();
    let (p, q) = (at(&s, &solved.values, pv), at(&s, &solved.values, qv));
    assert!((radius(p) - 5.0).abs() <= CLOSE, "on the circle: {p:?}");
    assert!(
        (radius(q) - 5.0).abs() <= CLOSE,
        "on the arc's circle: {q:?}"
    );
    assert!(q[0] < 0.0 && q[1] < 0.0, "off the arc: {q:?}");
}

/// An arc about the origin the solver may change, from (r, 0) to (0, r), with its rules.
fn free_quarter_arc(b: &mut Builder, r: f64) -> (Geometry, Value) {
    let center = fixed_point_values(b, 0.0, 0.0);
    let radius = b.unknown(r);
    let start_angle = b.unknown(0.0);
    let end_angle = b.unknown(FRAC_PI_2);
    let start = b.point_values(r, 0.0);
    let end = b.point_values(0.0, r);
    let arc = b.add(SketchGeometry::Arc {
        center,
        radius,
        start_angle,
        end_angle,
        start,
        end,
    });
    b.constraints.push(SolverConstraint::ArcRules { arc });
    (arc, radius)
}

#[test]
fn equal_radii_of_circles_and_arcs_in_either_order() {
    // A circle of radius 5 the solver keeps, and a circle and two arcs of radius 3 each
    // made equal to it, or to each other, named in each order: all come to 5.
    let mut b = Builder::default();
    let five = fixed_circle(&mut b, (20.0, 0.0), 5.0);
    let center = fixed_point_values(&mut b, -20.0, 0.0);
    let r = b.unknown(3.0);
    let circle = b.add(SketchGeometry::Circle { center, radius: r });
    let (arc, ar) = free_quarter_arc(&mut b, 3.0);
    let (other, or) = {
        let (g, v) = free_quarter_arc(&mut b, 3.0);
        (g, v)
    };
    for (a, c) in [(five, circle), (arc, five), (arc, other)] {
        b.constrain(|tag| SolverConstraint::EqualRadius { tag, a, b: c });
    }
    let s = b.system(Algorithm::DogLeg);
    let solved = solved_once(&s);
    for v in [r, ar, or] {
        assert!(
            (solved.values[v.0 as usize] - 5.0).abs() <= CLOSE,
            "{solved:?}"
        );
    }
}

#[test]
fn a_line_tangent_to_a_circle_keeps_the_side_the_circle_is_on() {
    for (from, want) in [(3.0, 2.0), (-3.0, -2.0)] {
        let mut b = Builder::default();
        let line = fixed_line(&mut b, (0.0, 0.0), (10.0, 0.0));
        let center = b.point_values(5.0, from);
        let radius = b.fixed(2.0);
        let circle = b.add(SketchGeometry::Circle { center, radius });
        b.constrain(|tag| SolverConstraint::TangentLine { tag, line, circle });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        assert_eq!(solved.dofs, 1);
        assert_at(
            at(&s, &solved.values, center),
            [5.0, want],
            CLOSE,
            "the centre",
        );
    }
}

#[test]
fn circles_tangent_outside_and_inside() {
    // A circle of radius 3 at the origin, and one of radius 2 whose centre starts at (10, 0):
    // outside, the centres end 5 apart; inside, 1.
    for (internal, want) in [(false, 5.0), (true, 1.0)] {
        let mut b = Builder::default();
        let a = fixed_circle(&mut b, (0.0, 0.0), 3.0);
        let center = b.point_values(10.0, 0.0);
        let radius = b.fixed(2.0);
        let c = b.add(SketchGeometry::Circle { center, radius });
        b.constrain(|tag| SolverConstraint::TangentCircles {
            tag,
            a,
            b: c,
            internal,
        });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        assert_eq!(solved.dofs, 1);
        assert_at(
            at(&s, &solved.values, center),
            [want, 0.0],
            CLOSE,
            "the centre",
        );
    }
}

/// The points where lines from `p` touch a circle of radius `r` about the origin: those `t`
/// with |t| = r and t·(p − t) = 0, so t·p = r².
fn tangent_points(p: [f64; 2], r: f64) -> [[f64; 2]; 2] {
    let pp = p[0] * p[0] + p[1] * p[1];
    let (k, h) = (r * r / pp, r * (pp - r * r).sqrt() / pp);
    let perp = [-p[1], p[0]];
    [
        [k * p[0] + h * perp[0], k * p[1] + h * perp[1]],
        [k * p[0] - h * perp[0], k * p[1] - h * perp[1]],
    ]
}

#[test]
fn a_line_ending_tangent_on_a_circle_takes_the_tangent_its_direction_says() {
    // A line from (−20, 10.5), held there, ending on a circle of radius 10 about the origin
    // and tangent to it there: the roadmap's oracle case. With the angle π the line's own
    // direction is the opposite of the circle's (counter-clockwise) where they touch: the
    // upper tangent point, (0.248380314661, 9.996914885068); with 0 the same, the lower.
    let p = [-20.0, 10.5];
    let [lower, upper] = tangent_points(p, 10.0);
    assert!((upper[0] - 0.248_380_314_661).abs() < 1e-12, "{upper:?}");
    assert!((upper[1] - 9.996_914_885_068).abs() < 1e-12, "{upper:?}");
    for (angle, drawn, want) in [(PI, [0.5, 10.2], upper), (0.0, [-8.0, -6.0], lower)] {
        let mut b = Builder::default();
        let circle = fixed_circle(&mut b, (0.0, 0.0), 10.0);
        let start = fixed_point_values(&mut b, p[0], p[1]);
        let end = b.point_values(drawn[0], drawn[1]);
        let line = b.add(SketchGeometry::Line { start, end });
        let angle = b.fixed(angle);
        b.constrain(|tag| SolverConstraint::TangentOn {
            tag,
            a: line,
            point: PointOf::End(line),
            b: circle,
            angle,
        });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        // The end's two unknowns, and two equations under one tag.
        assert_eq!(solved.dofs, 0);
        assert_at(
            at(&s, &solved.values, end),
            want,
            CLOSE,
            "the tangent point",
        );
    }
}

#[test]
fn a_line_and_an_arc_meeting_tangent_at_their_shared_point() {
    // A line ending at the origin, where an arc about (0, 5) starts (so the arc runs
    // counter-clockwise from there, along +x): held smooth (0) from a line coming from the
    // left, or a cusp (π) from one coming from the right, the line's free start comes level
    // with the origin.
    for (from, angle) in [(-10.0, 0.0), (10.0, PI)] {
        let mut b = Builder::default();
        let shared = fixed_point_values(&mut b, 0.0, 0.0);
        let start = PointValues {
            x: b.fixed(from),
            y: b.unknown(1.0),
        };
        let line = b.add(SketchGeometry::Line { start, end: shared });
        let center = fixed_point_values(&mut b, 0.0, 5.0);
        let radius = b.unknown(5.0);
        let start_angle = b.unknown(-FRAC_PI_2);
        let end_angle = b.unknown(0.0);
        let end = b.point_values(5.0, 5.0);
        let arc = b.add(SketchGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            start: shared,
            end,
        });
        b.constraints.push(SolverConstraint::ArcRules { arc });
        let angle = b.fixed(angle);
        b.constrain(|tag| SolverConstraint::AngleViaPoint {
            tag,
            a: line,
            b: arc,
            point: PointOf::End(line),
            angle,
        });
        let s = b.system(Algorithm::DogLeg);
        let solved = solved_once(&s);
        let y = solved.values[start.y.0 as usize];
        // An angle met to 1e-10 rad over a line 10 long: its start within 1e-9.
        assert!(y.abs() <= 1e-8, "the line's start at y = {y}");
    }
}

#[test]
fn points_symmetric_about_a_line_and_about_a_point() {
    // (1, 2) mirrored about the y axis is (−1, 2); about (3, 3), (5, 4).
    let mut b = Builder::default();
    let axis = fixed_line(&mut b, (0.0, 0.0), (0.0, 1.0));
    let a = b.fixed_point(1.0, 2.0);
    let m = b.fixed_point(3.0, 3.0);
    let (q, qv) = free_point(&mut b, -3.0, 5.0);
    let (r, rv) = free_point(&mut b, 4.0, 6.0);
    b.constrain(|tag| SolverConstraint::SymmetricLine {
        tag,
        a: PointOf::Point(a),
        b: PointOf::Point(q),
        line: axis,
    });
    b.constrain(|tag| SolverConstraint::SymmetricPoint {
        tag,
        a: PointOf::Point(a),
        b: PointOf::Point(r),
        center: PointOf::Point(m),
    });
    let s = b.system(Algorithm::DogLeg);
    let solved = solved_once(&s);
    // Two equations each, on two points' four unknowns.
    assert_eq!(solved.dofs, 0);
    assert_at(
        at(&s, &solved.values, qv),
        [-1.0, 2.0],
        CLOSE,
        "about the line",
    );
    assert_at(
        at(&s, &solved.values, rv),
        [5.0, 4.0],
        CLOSE,
        "about the point",
    );
}

#[test]
fn a_midpoint_on_a_line_is_one_equation() {
    // The middle of (1, 2) and a free point on the y axis: the free point's x comes to −1,
    // and its y, which the one equation doesn't read, stays.
    let mut b = Builder::default();
    let axis = fixed_line(&mut b, (0.0, 0.0), (0.0, 1.0));
    let a = b.fixed_point(1.0, 2.0);
    let (q, qv) = free_point(&mut b, -3.0, 5.0);
    b.constrain(|tag| SolverConstraint::MidpointOnLine {
        tag,
        a: PointOf::Point(a),
        b: PointOf::Point(q),
        line: axis,
    });
    let s = b.system(Algorithm::DogLeg);
    let solved = solved_once(&s);
    assert_eq!(solved.dofs, 1);
    assert_at(
        at(&s, &solved.values, qv),
        [-1.0, 5.0],
        CLOSE,
        "the free point",
    );
}

#[test]
fn anchored_sqp_meets_the_constraints_as_near_the_start_as_they_let_it() {
    // FreeCAD's last resort, alone: a point drawn at (3, 4), 10 from the origin. Anchored
    // where it starts, the solve keeps the distance and moves it no further than it must:
    // straight out, to (6, 8).
    let mut b = Builder::default();
    let origin = b.fixed_point(0.0, 0.0);
    let (p, pv) = free_point(&mut b, 3.0, 4.0);
    let ten = b.fixed(10.0);
    b.constrain(|tag| SolverConstraint::Distance {
        tag,
        a: PointOf::Point(origin),
        b: PointOf::Point(p),
        value: ten,
    });
    let s = b.system(Algorithm::AnchoredSqp);
    let solved = solved_once(&s);
    assert_eq!(solved.algorithm, Some(Algorithm::AnchoredSqp));
    assert_at(at(&s, &solved.values, pv), [6.0, 8.0], 1e-7, "the point");
}

/// Two of each kind of curve, two points, and a value of each dimension's kind, all free but the
/// dimensions, drawn where no two are level, plumb, parallel, square, tangent, or equal, so no
/// constraint on them is at a value where its equation says nothing (or says it twice over).
struct Scattered {
    b: Builder,
    lines: [Geometry; 2],
    circles: [Geometry; 2],
    arcs: [Geometry; 2],
    points: [PointOf; 2],
    length: Value,
    angle: Value,
}

fn scattered() -> Scattered {
    let mut b = Builder::default();
    let lines = [
        b.line((0.0, 0.0), (17.0, 3.0)),
        b.line((5.0, 21.0), (13.0, 33.0)),
    ];
    let mut circle = |x: f64, y: f64, r: f64| {
        let center = b.point_values(x, y);
        let radius = b.unknown(r);
        b.add(SketchGeometry::Circle { center, radius })
    };
    let circles = [circle(41.0, 7.0, 6.0), circle(58.0, 29.0, 9.0)];
    // Each arc drawn by its own rules, from 0.3 to 2.1 radians.
    let mut arc = |x: f64, y: f64, r: f64| {
        let (from, to) = (0.3_f64, 2.1_f64);
        let center = b.point_values(x, y);
        let start = b.point_values(x + r * libm::cos(from), y + r * libm::sin(from));
        let end = b.point_values(x + r * libm::cos(to), y + r * libm::sin(to));
        let [radius, start_angle, end_angle] = [r, from, to].map(|v| b.unknown(v));
        b.add(SketchGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
            start,
            end,
        })
    };
    let arcs = [arc(83.0, 11.0, 8.0), arc(97.0, 37.0, 5.0)];
    let points =
        [(3.0, 47.0), (29.0, 53.0)].map(|(x, y)| PointOf::Point(free_point(&mut b, x, y).0));
    let (length, angle) = (b.fixed(12.0), b.fixed(1.1));
    Scattered {
        b,
        lines,
        circles,
        arcs,
        points,
        length,
        angle,
    }
}

/// Which constraint it is, so the test can say one of [`every_constraint`]'s is missing. (A new
/// one doesn't compile until it's given its place here and its equations in `rows`.)
fn which(c: &SolverConstraint) -> usize {
    use SolverConstraint as S;
    match c {
        S::ArcRules { .. } => 0,
        S::Coincident { .. } => 1,
        S::Horizontal { .. } => 2,
        S::Vertical { .. } => 3,
        S::DistanceX { .. } => 4,
        S::DistanceY { .. } => 5,
        S::Distance { .. } => 6,
        S::PointOnLine { .. } => 7,
        S::Parallel { .. } => 8,
        S::Perpendicular { .. } => 9,
        S::Angle { .. } => 10,
        S::EqualLength { .. } => 11,
        S::Radius { .. } => 12,
        S::HorizontalPoints { .. } => 13,
        S::VerticalPoints { .. } => 14,
        S::PointLineDistance { .. } => 15,
        S::PointOnCircle { .. } => 16,
        S::EqualRadius { .. } => 17,
        S::TangentLine { .. } => 18,
        S::TangentCircles { .. } => 19,
        S::TangentOn { .. } => 20,
        S::AngleViaPoint { .. } => 21,
        S::SymmetricLine { .. } => 22,
        S::MidpointOnLine { .. } => 23,
        S::SymmetricPoint { .. } => 24,
    }
}

/// Every constraint on `s`'s geometry, each on each kind of curve it takes.
fn every_constraint(s: &Scattered) -> Vec<SolverConstraint> {
    use SolverConstraint as S;
    let tag = Tag(1);
    let ([line, other], [circle, second], [arc, next]) = (s.lines, s.circles, s.arcs);
    let ([p, q], value) = (s.points, s.length);
    let (start, end, angle) = (PointOf::Start(line), PointOf::End(line), s.angle);
    let mut all = vec![
        S::ArcRules { arc },
        S::Coincident { tag, a: p, b: q },
        S::Horizontal { tag, line },
        S::Vertical { tag, line },
        S::DistanceX {
            tag,
            a: p,
            b: q,
            value,
        },
        S::DistanceY {
            tag,
            a: p,
            b: q,
            value,
        },
        S::Distance {
            tag,
            a: p,
            b: q,
            value,
        },
        S::PointOnLine {
            tag,
            point: p,
            line,
        },
        S::Parallel {
            tag,
            a: line,
            b: other,
        },
        S::Perpendicular {
            tag,
            a: line,
            b: other,
        },
        S::EqualLength {
            tag,
            a: line,
            b: other,
        },
        S::HorizontalPoints { tag, a: p, b: q },
        S::VerticalPoints { tag, a: p, b: q },
        S::PointLineDistance {
            tag,
            point: p,
            line,
            value,
        },
        S::SymmetricLine {
            tag,
            a: p,
            b: q,
            line,
        },
        S::MidpointOnLine {
            tag,
            a: p,
            b: q,
            line,
        },
        S::SymmetricPoint {
            tag,
            a: start,
            b: end,
            center: p,
        },
    ];
    for reversed in [false, true] {
        all.push(S::Angle {
            tag,
            a: line,
            b: other,
            reversed,
            value: angle,
        });
    }
    for round in [circle, arc] {
        all.push(S::Radius {
            tag,
            circle: round,
            value,
        });
        all.push(S::PointOnCircle {
            tag,
            point: p,
            circle: round,
        });
        all.push(S::TangentLine {
            tag,
            line,
            circle: round,
        });
    }
    for (a, b) in [(circle, second), (circle, arc), (arc, circle), (arc, next)] {
        all.push(S::EqualRadius { tag, a, b });
        for internal in [false, true] {
            all.push(S::TangentCircles {
                tag,
                a,
                b,
                internal,
            });
        }
    }
    // An end tangency: a line's end or an arc's, on a line, a circle, or an arc.
    for (a, point, b) in [
        (line, end, other),
        (line, end, circle),
        (line, start, arc),
        (arc, PointOf::End(arc), line),
        (arc, PointOf::Start(arc), circle),
        (arc, PointOf::End(arc), next),
    ] {
        all.push(S::TangentOn {
            tag,
            a,
            point,
            b,
            angle,
        });
        all.push(S::AngleViaPoint {
            tag,
            a,
            b,
            point,
            angle,
        });
    }
    all
}

#[test]
fn each_constraint_alone_takes_the_freedoms_its_equations_say() {
    // #843: an edit is judged by how many of the constraints' equations repeat the others,
    // counted from `rows`, so each must be the freedoms PlaneGCS takes for it: its unknowns less
    // the rank, on geometry that's free, on the worker. The geometry alone: two lines and two
    // points of 4 and 2 values each, two circles of 3, and two arcs of 9, each less its own four
    // rules (none of the arcs' given where it's an arc's rules that are asked about), 36 values
    // in all and 28 freedoms.
    let mut worker =
        SketchWorker::start_worker(Path::new(env!("CARGO_BIN_EXE_silico-sketch-worker"))).unwrap();
    let mut free = |rules: bool, constraint: Option<SolverConstraint>| {
        let s = scattered();
        let mut b = s.b;
        if rules {
            let rules = s.arcs.map(|arc| SolverConstraint::ArcRules { arc });
            b.constraints.extend(rules);
        }
        b.constraints.extend(constraint);
        let system = b.system(Algorithm::DogLeg);
        system.check().unwrap();
        worker.solve(system).unwrap().dofs
    };
    let (alone, unruled) = (free(true, None), free(false, None));
    assert_eq!((alone, unruled), (28, 36));
    let mut seen = BTreeSet::new();
    for constraint in every_constraint(&scattered()) {
        seen.insert(which(&constraint));
        let rules = constraint.tag().is_some();
        let before = if rules { alone } else { unruled };
        let taken = before - free(rules, Some(constraint));
        assert_eq!(taken, constraint.rows() as i32, "{constraint:?}");
    }
    assert_eq!(seen, (0..=24).collect());
}
