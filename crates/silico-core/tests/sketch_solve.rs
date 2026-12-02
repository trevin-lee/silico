//! M3.3: a document's sketch translated into the sketch worker's terms, and the worker's
//! answers read back (docs/design/m3.3-solving.md). The systems expected are written out by
//! hand from the design's rules; the answers read are made up here, standing in for the
//! worker, so each outcome is reached on purpose. Solving itself, through the worker, is
//! silico-sketch's tests/document.rs.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::fixture;

use fixture::{arc, circle, line, point};

use std::f64::consts::PI;

use silico_core::ErrorCode;
use silico_core::document::{Checked, FeatureId, LineSide, Operation, Sketch, read};
use silico_core::sketch::{
    ALGORITHMS, Answer, MAX_LOAD_RESOLVES, Measured, SketchSolution, SketchSolver, Translation,
    solve,
};
use silico_protocol::{
    Algorithm, Geometry, PointOf, PointValues, SketchGeometry, SketchSystem, SolveStatus, Solved,
    SolverConstraint, Tag, Value,
};

/// A document of one sketch with these lists.
fn text(
    points: &[String],
    lines: &[String],
    circles: &[String],
    arcs: &[String],
    constraints: &[String],
) -> String {
    fixture::document(&fixture::fields(
        &points.join(", "),
        &lines.join(", "),
        &circles.join(", "),
        &arcs.join(", "),
        &constraints.join(", "),
    ))
}

fn sketch_of(text: &str) -> Sketch {
    match &read(text.as_bytes()).unwrap().features[0].operation {
        Operation::Sketch(s) => s.clone(),
        other => panic!("{other:?}"),
    }
}

fn translate(text: &str) -> Translation {
    Translation::new(&sketch_of(text)).unwrap()
}

/// The constraints sent, without the arcs' rules.
fn sent(t: &Translation) -> Vec<SolverConstraint> {
    t.system
        .constraints
        .iter()
        .copied()
        .filter(|c| c.tag().is_some())
        .collect()
}

fn pv(x: u32) -> PointValues {
    PointValues {
        x: Value(x),
        y: Value(x + 1),
    }
}

#[test]
fn the_designs_example_translates_constraint_by_constraint_tagged_by_place() {
    // docs/design/m3.2-sketch-format.md's rectangle, as its file holds it. Values: the
    // origin and the axes' far ends (0..6), the four points sorted by ID (6..14, unknowns),
    // then each driving dimension's value as its constraint comes (14..18). Geometry: the
    // origin and the axes (0..3), the points (3..7), the lines sorted by ID (7..12).
    let points = [
        point("0a1b2c3d", 0.0, 0.0),
        point("2p3q4r5s", 0.0, 20.0),
        point("4e5f6g7h", 40.0, 0.0),
        point("8j9k0m1n", 40.0, 20.0),
    ];
    let lines = [
        line("6t7v8w9x", "0a1b2c3d", "4e5f6g7h"),
        line("a0b1c2d3", "4e5f6g7h", "8j9k0m1n"),
        line("e4f5g6h7", "0a1b2c3d", "8j9k0m1n"),
        line("j8k9m0n1", "8j9k0m1n", "2p3q4r5s"),
        line("p2q3r4s5", "2p3q4r5s", "0a1b2c3d"),
    ];
    let constraints = [
        r#"{"id": "c0d1e2f3", "type": "horizontal", "line": "6t7v8w9x"}"#,
        r#"{"id": "g4h5j6k7", "type": "length", "line": "6t7v8w9x", "value": 40, "driving": true}"#,
        r#"{"id": "m8n9p0q1", "type": "distance_x", "a": "origin", "b": "0a1b2c3d", "value": 0, "driving": true}"#,
        r#"{"id": "r2s3t4v5", "type": "vertical", "line": "a0b1c2d3"}"#,
        r#"{"id": "w6x7y8z9", "type": "length", "line": "a0b1c2d3", "value": 20, "driving": true}"#,
        r#"{"id": "x0y1z2a3", "type": "horizontal", "line": "j8k9m0n1"}"#,
        r#"{"id": "y4z5a6b7", "type": "distance_y", "a": "origin", "b": "0a1b2c3d", "value": 0, "driving": true}"#,
        r#"{"id": "z8a9b0c1", "type": "vertical", "line": "p2q3r4s5"}"#,
    ]
    .map(str::to_owned);
    let t = translate(&text(&points, &lines, &[], &[], &constraints));
    let s = &t.system;
    assert_eq!(
        s.values,
        [
            0.0, 0.0, 1.0, 0.0, 0.0, 1.0, // origin, the axes' ends
            0.0, 0.0, 0.0, 20.0, 40.0, 0.0, 40.0, 20.0, // the points
            40.0, 0.0, 20.0, 0.0, // the dimensions
        ]
    );
    assert_eq!(s.unknowns, (6..14).map(Value).collect::<Vec<_>>());
    assert_eq!(s.algorithms, ALGORITHMS);
    assert_eq!(s.geometry.len(), 12);
    assert_eq!(s.geometry[3], SketchGeometry::Point(pv(6)));
    assert_eq!(
        s.geometry[7],
        SketchGeometry::Line {
            start: pv(6),
            end: pv(10)
        }
    );
    let tag = Tag;
    assert_eq!(
        s.constraints,
        [
            SolverConstraint::Horizontal {
                tag: tag(1),
                line: Geometry(7)
            },
            SolverConstraint::Distance {
                tag: tag(2),
                a: PointOf::Start(Geometry(7)),
                b: PointOf::End(Geometry(7)),
                value: Value(14)
            },
            SolverConstraint::DistanceX {
                tag: tag(3),
                a: PointOf::Point(Geometry(0)),
                b: PointOf::Point(Geometry(3)),
                value: Value(15)
            },
            SolverConstraint::Vertical {
                tag: tag(4),
                line: Geometry(8)
            },
            SolverConstraint::Distance {
                tag: tag(5),
                a: PointOf::Start(Geometry(8)),
                b: PointOf::End(Geometry(8)),
                value: Value(16)
            },
            SolverConstraint::Horizontal {
                tag: tag(6),
                line: Geometry(10)
            },
            SolverConstraint::DistanceY {
                tag: tag(7),
                a: PointOf::Point(Geometry(0)),
                b: PointOf::Point(Geometry(3)),
                value: Value(17)
            },
            SolverConstraint::Vertical {
                tag: tag(8),
                line: Geometry(11)
            },
        ]
    );
    s.check().unwrap();
}

#[test]
fn the_files_order_doesnt_change_what_is_sent() {
    // The same sketch with every list reversed: sorted by ID, the same system.
    let points = [
        point("p0000001", 0.0, 0.0),
        point("p0000002", 10.0, 1.0),
        point("p0000003", 3.0, 7.0),
    ];
    let lines = [
        line("n0000001", "p0000001", "p0000002"),
        line("n0000002", "p0000002", "p0000003"),
    ];
    let constraints = [
        r#"{"id": "k0000001", "type": "horizontal", "line": "n0000001"}"#.to_owned(),
        r#"{"id": "k0000002", "type": "perpendicular", "a": "n0000001", "b": "n0000002"}"#
            .to_owned(),
    ];
    let rev = |v: &[String]| v.iter().rev().cloned().collect::<Vec<_>>();
    let forward = translate(&text(&points, &lines, &[], &[], &constraints));
    let backward = translate(&text(
        &rev(&points),
        &rev(&lines),
        &[],
        &[],
        &rev(&constraints),
    ));
    assert_eq!(forward.system, backward.system);
}

/// A line n1 from p1 (0, 0) to p2 (10, 0), a circle c1 about p3 (5, 10) of radius 10, and
/// an arc a1 about p3 from p2 to p4 (−5, 10): with these constraints.
fn shapes(constraints: &[&str]) -> String {
    text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 10.0, 0.0),
            point("p0000003", 5.0, 10.0),
            point("p0000004", -5.0, 10.0),
        ],
        &[line("n0000001", "p0000001", "p0000002")],
        &[circle("c0000001", "p0000003", 10.0)],
        &[arc("a0000001", "p0000003", "p0000002", "p0000004")],
        &constraints
            .iter()
            .map(|c| (*c).to_owned())
            .collect::<Vec<_>>(),
    )
}

/// The angle value the one sent constraint holds (a tangency at an end or a point).
fn angle_sent(t: &Translation) -> f64 {
    match sent(t)[..] {
        [
            SolverConstraint::TangentOn { angle, .. }
            | SolverConstraint::AngleViaPoint { angle, .. },
        ] => t.system.values[angle.0 as usize],
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn a_tangency_at_an_end_holds_the_angle_its_direction_and_end_give() {
    // The line's direction leaving `at` against the circle's own (counter-clockwise):
    // leaving its start (p1) it runs as drawn, so `same` is θ = 0; leaving its end (p2) it
    // runs back, so `same` is π. `opposite` is the other.
    for (at, direction, want) in [
        ("p0000001", "same", 0.0),
        ("p0000001", "opposite", PI),
        ("p0000002", "same", PI),
        ("p0000002", "opposite", 0.0),
    ] {
        let c = format!(
            r#"{{"id": "k0000001", "type": "tangent_on", "a": "n0000001", "at": "{at}", "b": "c0000001", "direction": "{direction}"}}"#
        );
        let t = translate(&shapes(&[&c]));
        assert_eq!(angle_sent(&t), want, "{at} {direction}");
        let SolverConstraint::TangentOn { a, point, b, .. } = sent(&t)[0] else {
            panic!()
        };
        // Geometry: origin, axes (0..3), the four points (3..7), the line (7), the circle
        // (8), the arc (9).
        assert_eq!((a, b), (Geometry(7), Geometry(8)));
        let end = if at == "p0000001" {
            PointOf::Start(a)
        } else {
            PointOf::End(a)
        };
        assert_eq!(point, end);
    }
}

#[test]
fn each_tangencys_angle_is_its_own_and_another_constraint_has_none() {
    // Sorted by ID: k1 at p1, `same` (θ 0); k2 a horizontal; k3 at p2, `same` (π).
    let t = translate(&shapes(&[
        r#"{"id": "k0000001", "type": "tangent_on", "a": "n0000001", "at": "p0000001", "b": "c0000001", "direction": "same"}"#,
        r#"{"id": "k0000002", "type": "horizontal", "line": "n0000001"}"#,
        r#"{"id": "k0000003", "type": "tangent_on", "a": "n0000001", "at": "p0000002", "b": "c0000001", "direction": "same"}"#,
    ]));
    assert_eq!(t.sent_angle(0), Some(0.0));
    assert_eq!(t.sent_angle(1), None);
    assert_eq!(t.sent_angle(2), Some(PI));
    assert_eq!(t.sent_angle(3), None);
}

#[test]
fn a_tangency_where_two_curves_meet_holds_the_angle_their_ends_give() {
    // Lines n1 from p1 to p2 and, each case, n2 between p2 and p3 one way or the other, or
    // n2 from p1: smooth (`same`) is θ = 0 when the shared point is one's end and the
    // other's start, π when both start or both end there.
    let points = [
        point("p0000001", 0.0, 0.0),
        point("p0000002", 10.0, 0.0),
        point("p0000003", 20.0, 1.0),
    ];
    for (second, at, direction, want) in [
        (("p0000002", "p0000003"), "p0000002", "same", 0.0),
        (("p0000003", "p0000002"), "p0000002", "same", PI),
        (("p0000002", "p0000003"), "p0000002", "opposite", PI),
        (("p0000003", "p0000002"), "p0000002", "opposite", 0.0),
        (("p0000001", "p0000003"), "p0000001", "same", PI),
        (("p0000003", "p0000001"), "p0000001", "same", 0.0),
    ] {
        let c = format!(
            r#"{{"id": "k0000001", "type": "tangent_at", "a": "n0000001", "b": "n0000002", "at": "{at}", "direction": "{direction}"}}"#
        );
        let t = translate(&text(
            &points,
            &[
                line("n0000001", "p0000001", "p0000002"),
                line("n0000002", second.0, second.1),
            ],
            &[],
            &[],
            &[c],
        ));
        assert_eq!(angle_sent(&t), want, "{second:?} at {at}, {direction}");
    }
}

#[test]
fn an_arcs_own_ends_mirror_about_a_line_its_centre_is_held_on_by_one_equation() {
    // FreeCAD's 365af33fc6, decided from the references: the arc a1 about p3 from p2 to p4,
    // its ends mirrored about a line through p3 (its end) or one an `on` holds p3 on, is one
    // equation; about a line nothing holds its centre on, two.
    let points = [
        point("p0000002", 10.0, 0.0),
        point("p0000003", 5.0, 10.0),
        point("p0000004", 0.0, 0.0),
        point("p0000005", 5.0, -10.0),
        point("p0000006", 5.1, 30.0),
    ];
    let arcs = [arc("a0000001", "p0000003", "p0000002", "p0000004")];
    let symmetric = r#"{"id": "k0000001", "type": "symmetric", "a": "p0000002", "b": "p0000004", "about": "n0000001"}"#;
    let on = r#"{"id": "k0000002", "type": "on", "point": "p0000003", "curve": "n0000001"}"#;
    for (from, constraints, one) in [
        ("p0000003", vec![symmetric], true),
        ("p0000006", vec![symmetric, on], true),
        ("p0000006", vec![symmetric], false),
    ] {
        let t = translate(&text(
            &points,
            &[line("n0000001", from, "p0000005")],
            &[],
            &arcs,
            &constraints
                .iter()
                .map(|c| (*c).to_owned())
                .collect::<Vec<_>>(),
        ));
        let first = sent(&t)[0];
        assert_eq!(
            matches!(first, SolverConstraint::MidpointOnLine { .. }),
            one,
            "{from} {constraints:?}: {first:?}"
        );
        assert_eq!(
            matches!(first, SolverConstraint::SymmetricLine { .. }),
            !one,
            "{first:?}"
        );
    }
    // The arc's ends named end first are its ends too; one of them with another point isn't.
    for (a, b, one) in [
        ("p0000004", "p0000002", true),
        ("p0000002", "p0000006", false),
        ("p0000006", "p0000002", false),
        ("p0000004", "p0000006", false),
        ("p0000006", "p0000004", false),
    ] {
        let t = translate(&text(
            &points,
            &[line("n0000001", "p0000003", "p0000005")],
            &[],
            &arcs,
            &[format!(
                r#"{{"id": "k0000001", "type": "symmetric", "a": "{a}", "b": "{b}", "about": "n0000001"}}"#
            )],
        ));
        let first = sent(&t)[0];
        assert_eq!(
            matches!(first, SolverConstraint::MidpointOnLine { .. }),
            one,
            "{a} {b}: {first:?}"
        );
        assert_eq!(
            matches!(first, SolverConstraint::SymmetricLine { .. }),
            !one,
            "{a} {b}: {first:?}"
        );
    }
    // The same ends about a point: two equations, whatever holds the centre.
    let t = translate(&text(
        &points,
        &[],
        &[],
        &arcs,
        &[r#"{"id": "k0000001", "type": "symmetric", "a": "p0000002", "b": "p0000004", "about": "p0000003"}"#.to_owned()],
    ));
    assert!(matches!(
        sent(&t)[0],
        SolverConstraint::SymmetricPoint { .. }
    ));
    // About the origin: mirrored through the sketch's origin, geometry 0.
    let t = translate(&text(
        &points,
        &[],
        &[],
        &arcs,
        &[r#"{"id": "k0000001", "type": "symmetric", "a": "p0000002", "b": "p0000004", "about": "origin"}"#.to_owned()],
    ));
    assert!(
        matches!(
            sent(&t)[0],
            SolverConstraint::SymmetricPoint {
                center: PointOf::Point(Geometry(0)),
                ..
            }
        ),
        "{:?}",
        sent(&t)
    );
}

#[test]
fn a_diameter_goes_as_half_and_reference_dimensions_not_at_all() {
    let t = translate(&shapes(&[
        r#"{"id": "k0000001", "type": "diameter", "curve": "c0000001", "value": 20.000001, "driving": true}"#,
        r#"{"id": "k0000002", "type": "length", "line": "n0000001", "value": 10, "driving": false}"#,
        r#"{"id": "k0000003", "type": "radius", "curve": "a0000001", "value": 3, "driving": true}"#,
    ]));
    match sent(&t)[..] {
        [
            SolverConstraint::Radius {
                tag: Tag(1),
                circle: Geometry(8),
                value: half,
            },
            SolverConstraint::Radius {
                tag: Tag(3),
                circle: Geometry(9),
                value: three,
            },
        ] => {
            assert_eq!(t.system.values[half.0 as usize], 20_000_001.0 / 1e6 / 2.0);
            assert_eq!(t.system.values[three.0 as usize], 3.0);
        }
        ref other => panic!("{other:?}"),
    }
}

#[test]
fn an_arcs_radius_and_angles_are_worked_out_from_its_points() {
    // The arc a1 about (5, 10) from (10, 0) to (−5, 10): radius √125, from atan2(−10, 5) to
    // atan2(0, −10) = π.
    let t = translate(&shapes(&[]));
    let SketchGeometry::Arc {
        radius,
        start_angle,
        end_angle,
        ..
    } = t.system.geometry[9]
    else {
        panic!()
    };
    let v = |x: Value| t.system.values[x.0 as usize];
    assert_eq!(v(radius), 125f64.sqrt());
    assert_eq!(v(start_angle), libm::atan2(-10.0, 5.0));
    assert_eq!(v(end_angle), PI);
    assert!(t.system.unknowns.contains(&radius) && t.system.unknowns.contains(&end_angle));
    assert!(
        t.system
            .constraints
            .contains(&SolverConstraint::ArcRules { arc: Geometry(9) })
    );
}

#[test]
fn an_arc_whose_ends_are_at_one_angle_is_refused_naming_it() {
    // From (10, 0) to (15, 0) about (5, 0): both at angle 0.
    let e = Translation::new(&sketch_of(&text(
        &[
            point("p0000001", 5.0, 0.0),
            point("p0000002", 10.0, 0.0),
            point("p0000003", 15.0, 0.0),
        ],
        &[],
        &[],
        &[arc("a0000001", "p0000001", "p0000002", "p0000003")],
        &[],
    )))
    .unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert_eq!(e.elements(), ["a0000001"]);
    assert_eq!(
        e.message(),
        "arc a0000001's start and end are at one angle from its centre, so it sweeps nothing, or a whole turn"
    );
}

#[test]
fn a_symmetry_of_two_points_drawn_at_one_place_is_refused_naming_it() {
    let e = Translation::new(&sketch_of(&text(
        &[
            point("p0000001", 3.0, 4.0),
            point("p0000002", 3.0, 4.0),
            point("p0000003", 0.0, 0.0),
        ],
        &[],
        &[],
        &[],
        &[r#"{"id": "k0000001", "type": "symmetric", "a": "p0000001", "b": "p0000002", "about": "p0000003"}"#.to_owned()],
    )))
    .unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidInput);
    assert_eq!(e.elements(), ["k0000001"]);
    assert_eq!(
        e.message(),
        "a symmetry of two points drawn at one place, (3, 4): the solver measures it by the line between them"
    );
}

#[test]
fn a_distance_or_a_tangency_at_a_circles_centre_between_points_at_one_place_is_refused() {
    // PlaneGCS measures each by the line between its two points, so drawn at one place they
    // gave 0/0 and were taken to conflict ("over_constrained"), though each holds once the
    // points are apart (the M3 review's RR1): a distance of 5 between two points both at
    // (3, 4); one from the origin to a point at (0, 0); a tangency at a line's end drawn on
    // the circle's centre.
    let distance = |a: &str| {
        format!(
            r#"{{"id": "k0000001", "type": "distance", "a": "{a}", "b": "p0000002", "value": 5, "driving": true}}"#
        )
    };
    let tangency = r#"{"id": "k0000001", "type": "tangent_on", "a": "n0000001", "at": "p0000002", "b": "c0000001", "direction": "same"}"#;
    let on = |curve: &str| {
        format!(r#"{{"id": "k0000001", "type": "on", "point": "p0000001", "curve": "{curve}"}}"#)
    };
    let cases = [
        (
            text(
                &[point("p0000001", 3.0, 4.0), point("p0000002", 3.0, 4.0)],
                &[],
                &[],
                &[],
                &[distance("p0000001")],
            ),
            "a distance between two points drawn at one place, (3, 4): the solver measures it by the line between them",
            "draw the two points apart, about as far apart as the distance says",
        ),
        (
            text(
                &[point("p0000002", 0.0, 0.0)],
                &[],
                &[],
                &[],
                &[distance("origin")],
            ),
            "a distance between two points drawn at one place, (0, 0): the solver measures it by the line between them",
            "draw the two points apart, about as far apart as the distance says",
        ),
        (
            text(
                &[
                    point("p0000001", -10.0, 1.0),
                    point("p0000002", 0.0, 0.0),
                    point("p0000003", 0.0, 0.0),
                ],
                &[line("n0000001", "p0000001", "p0000002")],
                &[circle("c0000001", "p0000003", 3.0)],
                &[],
                &[tangency.to_owned()],
            ),
            "a tangency at a point drawn on the circle's centre, (0, 0): the solver measures it by the line between them",
            "draw the point on the circle, away from its centre",
        ),
        (
            // The same on an arc about (0, 0) from (3, 0) to (0, 3).
            text(
                &[
                    point("p0000001", -10.0, 1.0),
                    point("p0000002", 0.0, 0.0),
                    point("p0000003", 0.0, 0.0),
                    point("p0000004", 3.0, 0.0),
                    point("p0000005", 0.0, 3.0),
                ],
                &[line("n0000001", "p0000001", "p0000002")],
                &[],
                &[arc("a0000001", "p0000003", "p0000004", "p0000005")],
                &[tangency.replace("c0000001", "a0000001")],
            ),
            "a tangency at a point drawn on the arc's centre, (0, 0): the solver measures it by the line between them",
            "draw the point on the arc, away from its centre",
        ),
        (
            // A point held on a circle, drawn at its centre (the M3 review's round 2).
            text(
                &[point("p0000001", 5.0, 5.0), point("p0000002", 5.0, 5.0)],
                &[],
                &[circle("c0000001", "p0000002", 3.0)],
                &[],
                &[on("c0000001")],
            ),
            "a point on a circle drawn at its centre, (5, 5): the solver measures it by the line between them",
            "draw the point on the circle, away from its centre",
        ),
        (
            text(
                &[
                    point("p0000001", 5.0, 5.0),
                    point("p0000002", 5.0, 5.0),
                    point("p0000003", 8.0, 5.0),
                    point("p0000004", 5.0, 8.0),
                ],
                &[],
                &[],
                &[arc("a0000001", "p0000002", "p0000003", "p0000004")],
                &[on("a0000001")],
            ),
            "a point on an arc drawn at its centre, (5, 5): the solver measures it by the line between them",
            "draw the point on the arc, away from its centre",
        ),
    ];
    for (document, message, suggestion) in &cases {
        let e = Translation::new(&sketch_of(document)).unwrap_err();
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{message}");
        assert_eq!(e.elements(), ["k0000001"]);
        assert_eq!(e.message(), *message);
        assert_eq!(e.suggestion(), Some(*suggestion));
    }
    // Apart, each translates: the points (3, 4) and (3, 9), the point (0, 5) from the
    // origin, the line's end (0, 3) on the circle.
    for document in [
        text(
            &[point("p0000001", 3.0, 4.0), point("p0000002", 3.0, 9.0)],
            &[],
            &[],
            &[],
            &[distance("p0000001")],
        ),
        text(
            &[point("p0000002", 0.0, 5.0)],
            &[],
            &[],
            &[],
            &[distance("origin")],
        ),
        text(
            &[
                point("p0000001", -10.0, 3.0),
                point("p0000002", 0.0, 3.0),
                point("p0000003", 0.0, 0.0),
            ],
            &[line("n0000001", "p0000001", "p0000002")],
            &[circle("c0000001", "p0000003", 3.0)],
            &[],
            &[tangency.to_owned()],
        ),
        text(
            &[point("p0000001", 5.0, 6.0), point("p0000002", 5.0, 5.0)],
            &[],
            &[circle("c0000001", "p0000002", 3.0)],
            &[],
            &[on("c0000001")],
        ),
    ] {
        Translation::new(&sketch_of(&document)).unwrap();
    }
}

// ---------------------------------------------------------------------------------------
// Reading what the worker found.

/// What a worker that solved `t` to `values` would answer.
fn answer(t: &Translation, values: Vec<f64>, status: SolveStatus) -> Solved {
    let mut tags: Vec<Tag> = sent(t).iter().filter_map(|c| c.tag()).collect();
    tags.sort_unstable();
    let solution = matches!(
        status,
        SolveStatus::Success | SolveStatus::SolvedExceptRedundant | SolveStatus::SolvedInvalid
    );
    Solved {
        dofs: 0,
        conflicting: Vec::new(),
        redundant: Vec::new(),
        partially_redundant: Vec::new(),
        free: Vec::new(),
        no_equations: false,
        status,
        algorithm: solution.then_some(Algorithm::DogLeg),
        values,
        residuals: tags.into_iter().map(|t| (t, Some(0.0))).collect(),
    }
}

fn read_back(t: &Translation, solved: &Solved) -> Result<SketchSolution, silico_core::Error> {
    t.check_reply(solved)?;
    t.read(solved)
}

/// The line n1 from p1 (0, 0) to p2 (10, 0), horizontal and 10 long, with these
/// constraints after.
fn ten(constraints: &[&str]) -> String {
    let mut all = vec![
        r#"{"id": "k0000001", "type": "horizontal", "line": "n0000001"}"#,
        r#"{"id": "k0000002", "type": "length", "line": "n0000001", "value": 10, "driving": true}"#,
    ];
    all.extend(constraints);
    text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 10.0, 0.0),
            point("p0000003", 4.0, 3.0),
        ],
        &[line("n0000001", "p0000001", "p0000002")],
        &[],
        &[],
        &all.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>(),
    )
}

#[test]
fn a_solution_is_read_back_by_id() {
    let t = translate(&ten(&[]));
    let mut values = t.system.values.clone();
    values[11] = 4.5; // p3's y, moved by the solve
    let solution = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap();
    let id = |s: &str| silico_core::document::ElementId::new(s).unwrap();
    assert_eq!(solution.point(&id("p0000003")), Some([4.0, 4.5]));
    assert_eq!(solution.point(&id("p0000002")), Some([10.0, 0.0]));
    // As the file holds them: coordinates, -0 kept apart from 0.
    let c = |v: f64| silico_core::document::Coordinate::new(v).unwrap();
    assert_eq!(solution.points[&id("p0000003")], [c(4.0), c(4.5)]);
    // A coordinate solved to -0 is -0 (round 2's tests lens).
    let mut values = t.system.values.clone();
    values[10] = -0.0;
    let negative = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap();
    assert_eq!(negative.points[&id("p0000003")], [c(-0.0), c(3.0)]);
    assert_ne!(negative.points[&id("p0000003")], [c(0.0), c(3.0)]);
    assert_eq!(solution.algorithm, Algorithm::DogLeg);
    assert!(solution.redundant.is_empty() && solution.references.is_empty());
}

#[test]
fn reference_dimensions_are_measured_on_the_solution() {
    // A reference length and horizontal distance of the line, p3's distance from it (on its
    // left, 3 away), and the angle from it to the y axis, stored on several turns: 1.1.3
    // keeps a reference angle on its stored value's turn, then reduces it with fmod.
    let t = translate(&ten(&[
        r#"{"id": "r0000001", "type": "length", "line": "n0000001", "value": 1, "driving": false}"#,
        r#"{"id": "r0000002", "type": "distance_x", "a": "p0000002", "b": "p0000001", "value": 0, "driving": false}"#,
        r#"{"id": "r0000003", "type": "point_line_distance", "point": "p0000003", "line": "n0000001", "value": 0, "side": "right", "driving": false}"#,
        r#"{"id": "r0000004", "type": "angle", "a": "n0000001", "b": "y_axis", "value": 90, "driving": false}"#,
        r#"{"id": "r0000005", "type": "angle", "a": "n0000001", "b": "y_axis", "value": -270, "driving": false}"#,
        r#"{"id": "r0000006", "type": "angle", "a": "n0000001", "b": "y_axis", "value": 359, "driving": false}"#,
        r#"{"id": "r0000007", "type": "angle", "a": "y_axis", "b": "n0000001", "value": 10, "driving": false}"#,
    ]));
    // Nothing reference is sent: the two driving constraints only.
    assert_eq!(sent(&t).len(), 2);
    let solution = read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap();
    let r = |s: &str| solution.references[&silico_core::document::ElementId::new(s).unwrap()];
    assert_eq!(r("r0000001"), Measured::Length(10.0));
    assert_eq!(r("r0000002"), Measured::Length(-10.0));
    assert_eq!(
        r("r0000003"),
        Measured::FromLine {
            distance: 3.0,
            side: LineSide::Left
        }
    );
    // 90° measured: stored 90 → 90; stored −270, a turn below → −270; stored 359, nearest
    // 90 + 360 = 450 → reduced to 90; from the y axis to the line, −90, near 10 → −90.
    let angle = |s: &str| match r(s) {
        Measured::Angle(a) => a,
        other => panic!("{other:?}"),
    };
    for (id, want) in [
        ("r0000004", 90.0),
        ("r0000005", -270.0),
        ("r0000006", 90.0),
        ("r0000007", -90.0),
    ] {
        assert!((angle(id) - want).abs() < 1e-12, "{id}: {}", angle(id));
    }
}

#[test]
fn a_reference_angle_reversed_measures_to_bs_direction_taken_back() {
    // Reversed, b runs from its end to its start: angle(d_a, −d_b). n1 runs along +x, the
    // y axis along +y. From n1 to the y axis taken back (−y): −90°, where unreversed it's
    // 90° (above). From the y axis to n1 taken back (−x): 90°, unreversed −90°. On the
    // stored value's turn as before: stored 270, the measure a turn above, 270.
    let t = translate(&ten(&[
        r#"{"id": "r0000004", "type": "angle", "a": "n0000001", "b": "y_axis", "reversed": true, "value": 0, "driving": false}"#,
        r#"{"id": "r0000005", "type": "angle", "a": "y_axis", "b": "n0000001", "reversed": true, "value": 0, "driving": false}"#,
        r#"{"id": "r0000006", "type": "angle", "a": "n0000001", "b": "y_axis", "reversed": true, "value": 270, "driving": false}"#,
    ]));
    let solution = read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap();
    let angle =
        |s: &str| match solution.references[&silico_core::document::ElementId::new(s).unwrap()] {
            Measured::Angle(a) => a,
            other => panic!("{other:?}"),
        };
    for (id, want) in [("r0000004", -90.0), ("r0000005", 90.0), ("r0000006", 270.0)] {
        assert!((angle(id) - want).abs() < 1e-12, "{id}: {}", angle(id));
    }
}

#[test]
fn conflicting_constraints_are_over_constrained_naming_them() {
    let t = translate(&ten(&[
        r#"{"id": "k0000003", "type": "length", "line": "n0000001", "value": 11, "driving": true}"#,
    ]));
    let mut solved = answer(&t, t.system.values.clone(), SolveStatus::Success);
    solved.conflicting = vec![Tag(2), Tag(3)];
    let e = read_back(&t, &solved).unwrap_err();
    assert_eq!(e.code(), ErrorCode::OverConstrained);
    assert_eq!(e.elements(), ["k0000002", "k0000003"]);
}

#[test]
fn a_solve_that_fails_is_solve_failed_and_one_on_unbuildable_geometry_names_it() {
    let t = translate(&ten(&[]));
    for status in [SolveStatus::Failed, SolveStatus::Converged] {
        let e = read_back(&t, &answer(&t, t.system.values.clone(), status)).unwrap_err();
        assert_eq!(e.code(), ErrorCode::SolveFailed, "{status:?}");
    }
    // The line collapsed onto its start.
    let mut values = t.system.values.clone();
    values[8] = 0.0;
    let e = read_back(&t, &answer(&t, values, SolveStatus::SolvedInvalid)).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidResult);
    assert_eq!(e.elements(), ["n0000001"]);
}

#[test]
fn redundant_constraints_that_agree_are_kept_and_named_and_ones_a_nanometre_off_conflict() {
    // A second length of 10 (agrees), or of 10.000001 (a nanometre off): PlaneGCS drops
    // either as redundant (its own tolerance is 1e-5); decision 5 keeps only the first.
    for (value, agrees) in [("10", true), ("10.000001", false)] {
        let c = format!(
            r#"{{"id": "k0000003", "type": "length", "line": "n0000001", "value": {value}, "driving": true}}"#
        );
        let t = translate(&ten(&[&c]));
        let mut solved = answer(
            &t,
            t.system.values.clone(),
            SolveStatus::SolvedExceptRedundant,
        );
        solved.redundant = vec![Tag(3)];
        let read = read_back(&t, &solved);
        if agrees {
            let id = silico_core::document::ElementId::new("k0000003").unwrap();
            assert_eq!(
                read.unwrap().redundant.into_keys().collect::<Vec<_>>(),
                [id]
            );
        } else {
            let e = read.unwrap_err();
            assert_eq!(e.code(), ErrorCode::OverConstrained);
            assert_eq!(e.elements(), ["k0000003"]);
        }
    }
}

#[test]
fn decision_fives_tolerance_on_a_ten_by_three_sketch_is_a_billionth_of_its_diagonal() {
    // ten()'s points span (0, 0) to (10, 3), joined into one part by a distance from p1 to
    // p3 (5, as drawn; ten()'s own rows leave p3 a part of its own): E = √109 = 10.44, so
    // the tolerance is max(1e-8, 1e-9 × 10.44) = 1.044e-8 mm. A redundant horizontal distance of 10, on a
    // solution with the line's end 0.9e-8 and 1.1e-8 mm off it, either side of that; a
    // redundant horizontal on one with the line turned 0.9e-9 and 1.1e-9 rad either way, its
    // end risen or fallen 9e-9 and 1.1e-8 mm (the gap a horizontal has is its line's rise,
    // whichever way: a fall of 1.1e-8 is as far off as a rise).
    for (off, agrees) in [(0.9e-8, true), (1.1e-8, false)] {
        let t = translate(&ten(&[
            r#"{"id": "k0000003", "type": "distance_x", "a": "p0000001", "b": "p0000002", "value": 10, "driving": true}"#,
            r#"{"id": "k0000004", "type": "distance", "a": "p0000001", "b": "p0000003", "value": 5, "driving": true}"#,
        ]));
        let mut values = t.system.values.clone();
        values[8] = 10.0 + off;
        let mut solved = answer(&t, values, SolveStatus::SolvedExceptRedundant);
        solved.partially_redundant = vec![Tag(3)];
        assert_eq!(read_back(&t, &solved).is_ok(), agrees, "{off}");
    }
    for (off, agrees) in [
        (0.9e-9, true),
        (1.1e-9, false),
        (-0.9e-9, true),
        (-1.1e-9, false),
    ] {
        // The line turned off horizontal by `off` radians at its end; the horizontal is the
        // redundant one.
        let t = translate(&ten(&[
            r#"{"id": "k0000003", "type": "distance", "a": "p0000001", "b": "p0000003", "value": 5, "driving": true}"#,
        ]));
        let mut values = t.system.values.clone();
        values[8] = 10.0 * libm::cos(off);
        values[9] = 10.0 * libm::sin(off);
        let mut solved = answer(&t, values, SolveStatus::SolvedExceptRedundant);
        solved.redundant = vec![Tag(1)];
        match read_back(&t, &solved) {
            Ok(_) => assert!(agrees, "{off}: kept"),
            Err(e) => {
                assert!(!agrees, "{off}: {e}");
                assert_eq!(
                    (e.code(), e.elements()),
                    (ErrorCode::OverConstrained, &["k0000001".to_owned()][..]),
                    "{off}: {e}"
                );
            }
        }
    }
}

/// `t` answered met, its constraint tagged `tag` dropped as redundant, with `values`.
fn dropping_tag(t: &Translation, values: Vec<f64>, tag: u32) -> Solved {
    let mut solved = answer(t, values, SolveStatus::SolvedExceptRedundant);
    solved.redundant = vec![Tag(tag)];
    solved
}

/// The index of the value `t` sends drawn as `v` (drawn values here are all distinct).
fn value_drawn(t: &Translation, v: f64) -> usize {
    t.system.values.iter().position(|&x| x == v).unwrap()
}

#[test]
fn a_sketchs_tolerance_is_its_extent_or_a_hundredth_of_a_nanometre() {
    // Decision 5 (Fable, 2026-10-18; its scale, 2026-10-20; per part, 2026-10-21): a
    // redundant constraint is met when its gap is within max(1e-8 mm, 1e-9 × E), E the
    // diagonal of the box around the points of the part of the sketch it's in. Hand values
    // throughout: 3-4-5 layouts give whole extents. Each sketch's points are joined into one
    // part by a row (a `distance` between them); the stand-in doesn't solve, so a joining
    // row's value needn't match the drawing.
    let held = |id: &str, x: f64| {
        format!(
            r#"{{"id": "{id}", "type": "distance_x", "a": "origin", "b": "p0000001", "value": {x}, "driving": true}}"#
        )
    };
    let joined = |id: &str, b: &str| {
        format!(
            r#"{{"id": "{id}", "type": "distance", "a": "p0000001", "b": "{b}", "value": 50, "driving": true}}"#
        )
    };
    // One point: E is 0, the tolerance 1e-8. Its x given twice, the solution 0.99e-8 and
    // 1.01e-8 off the dropped one.
    let t = translate(&text(
        &[point("p0000001", 3.25, 1.5)],
        &[],
        &[],
        &[],
        &[held("k0000001", 3.25), held("k0000002", 3.25)],
    ));
    let x = value_drawn(&t, 3.25);
    for (off, kept) in [(0.99e-8, true), (1.01e-8, false)] {
        let mut values = t.system.values.clone();
        values[x] += off;
        let got = read_back(&t, &dropping_tag(&t, values, 2));
        assert_eq!(got.is_ok(), kept, "one point, {off}: {got:?}");
    }
    // Two points, p1 30 right of and 40 above p2: E 50, the tolerance 5e-8, wherever the
    // pair is (position never counts): at the origin and a kilometre out. p1's x given
    // twice, the solution 4.9e-8 and 5.1e-8 off the dropped one.
    for (dx, dy) in [(0.0, 0.0), (999_000.0, -999_000.0)] {
        let x1 = 30.0 + dx;
        let t = translate(&text(
            &[point("p0000001", x1, 40.0 + dy), point("p0000002", dx, dy)],
            &[],
            &[],
            &[],
            &[
                held("k0000001", x1),
                held("k0000002", x1),
                joined("k0000003", "p0000002"),
            ],
        ));
        let x = value_drawn(&t, x1);
        for (off, kept) in [(4.9e-8, true), (5.1e-8, false)] {
            let mut values = t.system.values.clone();
            values[x] += off;
            let got = read_back(&t, &dropping_tag(&t, values, 2));
            assert_eq!(
                got.is_ok(),
                kept,
                "two points at ({dx}, {dy}), {off}: {got:?}"
            );
        }
    }
    // Three points, none at the box's corners: p1 (50, 100), p2 (0, 0), p3 (100, 0). The box
    // is (0, 0) to (100, 100), E = 100√2 = 141.42, the tolerance 1.4142e-7; the farthest
    // pair, p1 and either other, is only √12500 = 111.80 apart (1.118e-7). p1's x given
    // twice, the solution 1.3e-7 and 1.5e-7 off the dropped one: 1.3e-7 is kept by the box
    // and would be refused by the farthest pair.
    let t = translate(&text(
        &[
            point("p0000001", 50.0, 100.0),
            point("p0000002", 0.0, 0.0),
            point("p0000003", 100.0, 0.0),
        ],
        &[],
        &[],
        &[],
        &[
            held("k0000001", 50.0),
            held("k0000002", 50.0),
            joined("k0000003", "p0000002"),
            joined("k0000004", "p0000003"),
        ],
    ));
    let x = value_drawn(&t, 50.0);
    for (off, kept) in [(1.3e-7, true), (1.5e-7, false)] {
        let mut values = t.system.values.clone();
        values[x] += off;
        let got = read_back(&t, &dropping_tag(&t, values, 2));
        assert_eq!(got.is_ok(), kept, "no point at a corner, {off}: {got:?}");
    }
    // The extent is the solution's, not the drawing's: p1 drawn at (3, 4) and p2 at the
    // origin (E 5, the tolerance the floor, 1e-8), p1's x given twice as 300 and the
    // solution putting p1 at (300, 400), so E 500 and the tolerance 5e-7. The solution
    // 4e-7 and 6e-7 off the dropped one: 4e-7 is kept, which the drawing's 1e-8 would
    // refuse.
    let t = translate(&text(
        &[point("p0000001", 3.0, 4.0), point("p0000002", 0.0, 0.0)],
        &[],
        &[],
        &[],
        &[
            held("k0000001", 300.0),
            held("k0000002", 300.0),
            joined("k0000003", "p0000002"),
        ],
    ));
    let x = value_drawn(&t, 3.0);
    for (off, kept) in [(4e-7, true), (6e-7, false)] {
        let mut values = t.system.values.clone();
        values[x] = 300.0 + off;
        values[x + 1] = 400.0;
        let got = read_back(&t, &dropping_tag(&t, values, 2));
        assert_eq!(
            got.is_ok(),
            kept,
            "solved far from the drawing, {off}: {got:?}"
        );
    }
    // And the reverse: p1 drawn at (300, 400) (the drawing's E 500, its tolerance 5e-7),
    // p1's x given twice as 3 and the solution putting p1 at (3, 4), so E 5 and the
    // tolerance the floor, 1e-8. The solution 0.9e-8 and 4e-7 off the dropped one: 4e-7 is
    // refused, which the drawing's 5e-7 would keep.
    let t = translate(&text(
        &[point("p0000001", 300.0, 400.0), point("p0000002", 0.0, 0.0)],
        &[],
        &[],
        &[],
        &[
            held("k0000001", 3.0),
            held("k0000002", 3.0),
            joined("k0000003", "p0000002"),
        ],
    ));
    let x = value_drawn(&t, 300.0);
    for (off, kept) in [(0.9e-8, true), (4e-7, false)] {
        let mut values = t.system.values.clone();
        values[x] = 3.0 + off;
        values[x + 1] = 4.0;
        let got = read_back(&t, &dropping_tag(&t, values, 2));
        assert_eq!(
            got.is_ok(),
            kept,
            "drawn far from the solution, {off}: {got:?}"
        );
    }
    // A 50 mm line from the origin along x, and a circle centred at (120, 160), joined to
    // the line by a horizontal distance from its end: the box is (0, 0) to (120, 160), E
    // 200, the tolerance 2e-7, whether the circle's radius is 80 or 500 (a radius isn't the
    // extent). The line's length given twice, the solution 1.9e-7 and 2.1e-7 off the
    // dropped one.
    for radius in [80.0, 500.0] {
        let t = translate(&text(
            &[
                point("p0000001", 0.0, 0.0),
                point("p0000002", 50.0, 0.0),
                point("p0000003", 120.0, 160.0),
            ],
            &[line("n0000001", "p0000001", "p0000002")],
            &[circle("c0000001", "p0000003", radius)],
            &[],
            &[
                r#"{"id": "k0000001", "type": "length", "line": "n0000001", "value": 50, "driving": true}"#.to_owned(),
                r#"{"id": "k0000002", "type": "length", "line": "n0000001", "value": 50, "driving": true}"#.to_owned(),
                r#"{"id": "k0000003", "type": "distance_x", "a": "p0000002", "b": "p0000003", "value": 70, "driving": true}"#.to_owned(),
            ],
        ));
        let end = value_drawn(&t, 50.0);
        for (off, kept) in [(1.9e-7, true), (2.1e-7, false)] {
            let mut values = t.system.values.clone();
            values[end] += off;
            let got = read_back(&t, &dropping_tag(&t, values, 2));
            assert_eq!(got.is_ok(), kept, "radius {radius}, {off}: {got:?}");
            match got {
                Ok(s) => {
                    let gap = s.redundant.values().copied().next().unwrap();
                    assert!((gap - off).abs() < 1e-12, "{gap:e} for {off:e}");
                }
                Err(e) => {
                    assert!(e.message().contains("(k0000002), past the 2"), "{e}");
                    assert!(
                        e.message()
                            .contains("(1e-9 of the part's 2e2 mm extent, or 1e-8 mm at least)"),
                        "{e}"
                    );
                }
            }
        }
    }
    // A point on a 5 mm line's extension, 715 mm across: the line (1, 1) to (4, 5) and p3
    // at (430, 573) = (1, 1) + 143 × (3, 4), the point on the line dropped. The box is
    // (1, 1) to (430, 573), E 715 (143 × 5), the tolerance 7.15e-7. p3 moved δ across the
    // line, along its normal (−0.8, 0.6): a gap of δ. 7e-7 kept, 7.3e-7 refused; a
    // tolerance of the 5 mm line's would be the floor.
    let t = translate(&text(
        &[
            point("p0000001", 1.0, 1.0),
            point("p0000002", 4.0, 5.0),
            point("p0000003", 430.0, 573.0),
        ],
        &[line("n0000001", "p0000001", "p0000002")],
        &[],
        &[],
        &[
            r#"{"id": "k0000001", "type": "on", "point": "p0000003", "curve": "n0000001"}"#
                .to_owned(),
        ],
    ));
    let p3 = value_drawn(&t, 430.0);
    for (off, kept) in [(7e-7, true), (7.3e-7, false)] {
        let mut values = t.system.values.clone();
        values[p3] -= 0.8 * off;
        values[p3 + 1] += 0.6 * off;
        let got = read_back(&t, &dropping_tag(&t, values, 1));
        assert_eq!(got.is_ok(), kept, "the far point, {off}: {got:?}");
        if let Ok(s) = got {
            let gap = s.redundant.values().copied().next().unwrap();
            assert!((gap - off).abs() < 1e-12, "{gap:e} for {off:e}");
        }
    }
    // A line parallel to the x axis, 50 long, alone: E 50, the tolerance 5e-8. Its end
    // risen 4e-8 and 6e-8: the parallel's angle carried by the line (the axis can't move),
    // a gap as large as the rise; carried by the axis's 1, it would be fifty times less.
    let t = translate(&text(
        &[point("p0000001", 0.0, 0.0), point("p0000002", 50.0, 0.0)],
        &[line("n0000001", "p0000001", "p0000002")],
        &[],
        &[],
        &[r#"{"id": "k0000001", "type": "parallel", "a": "n0000001", "b": "x_axis"}"#.to_owned()],
    ));
    let rise = value_drawn(&t, 50.0) + 1;
    for (off, kept) in [(4e-8, true), (6e-8, false)] {
        let mut values = t.system.values.clone();
        values[rise] += off;
        let got = read_back(&t, &dropping_tag(&t, values, 1));
        assert_eq!(got.is_ok(), kept, "parallel to the axis, {off}: {got:?}");
    }
}

/// Two circles, c1 about p1 and c2 about `c2_center`, given `tangent` on `side` (k1) and,
/// if `equal`, `equal` (k2); and p3 at `p3`, its x given twice after them, from p1, which
/// joins it to the circles' part of the sketch (p1 is at the origin, so the dimensions are
/// p3's x). The points: p1 at the origin, p2 at `p2`, p3.
fn tangent_pair(
    p2: [f64; 2],
    radii: [f64; 2],
    c2_center: &str,
    side: &str,
    equal: bool,
    p3: [f64; 2],
) -> Translation {
    tangent_pair_from("p0000001", p2, radii, c2_center, side, equal, p3)
}

/// [`tangent_pair`], p3's x given from `from`: from the origin, p3 is a part of its own.
fn tangent_pair_from(
    from: &str,
    p2: [f64; 2],
    radii: [f64; 2],
    c2_center: &str,
    side: &str,
    equal: bool,
    p3: [f64; 2],
) -> Translation {
    let mut constraints = vec![format!(
        r#"{{"id": "k0000001", "type": "tangent", "a": "c0000001", "b": "c0000002", "side": "{side}"}}"#
    )];
    if equal {
        constraints.push(
            r#"{"id": "k0000002", "type": "equal", "a": "c0000001", "b": "c0000002"}"#.to_owned(),
        );
    }
    for id in ["k0000003", "k0000004"] {
        constraints.push(format!(
            r#"{{"id": "{id}", "type": "distance_x", "a": "{from}", "b": "p0000003", "value": {}, "driving": true}}"#,
            p3[0]
        ));
    }
    translate(&text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", p2[0], p2[1]),
            point("p0000003", p3[0], p3[1]),
        ],
        &[],
        &[
            circle("c0000001", "p0000001", radii[0]),
            circle("c0000002", c2_center, radii[1]),
        ],
        &[],
        &constraints,
    ))
}

/// The centre and radius values of `t`'s second circle, c2.
fn second_circle(t: &Translation) -> (PointValues, Value) {
    t.system
        .geometry
        .iter()
        .filter_map(|g| match *g {
            SketchGeometry::Circle { center, radius } => Some((center, radius)),
            _ => None,
        })
        .nth(1)
        .unwrap()
}

/// `t` read back with p3's x (drawn `x`) moved `off` and `values` changed by `set`, its
/// second x dimension dropped as redundant.
fn p3_moved(
    t: &Translation,
    x: f64,
    off: f64,
    set: impl Fn(&mut Vec<f64>),
) -> Result<SketchSolution, silico_core::Error> {
    let mut values = t.system.values.clone();
    let at = value_drawn(t, x);
    values[at] += off;
    set(&mut values);
    let last = sent(t).iter().filter_map(|c| c.tag()).max().unwrap();
    read_back(t, &dropping_tag(t, values, last.0))
}

#[test]
fn a_sketchs_tolerance_is_a_nanometre_squared_over_its_tightest_circle_tangency() {
    // Decision 5's third term (Fable, 2026-10-21; per part, and T at least 1e-5,
    // 2026-10-21): PlaneGCS measures a circle tangency in mm², so ε = max(1e-8 mm, 1e-9 × E,
    // 1e-9 mm² / max(T, 1e-5 mm)), T the least d + (r1 + r2) outside or d + |r1 − r2|
    // inside over the tangencies of the part of the sketch the redundant row is in, d the
    // centres' distance; none when the centres are concentric to PlaneGCS (d² < 1e-14),
    // where it measures r1 − r2 in mm. The term reaches every redundant row in the part:
    // here p3's x, given twice from p1, the circle c1's centre, and nothing else to do with
    // the circles. Every value a power of two, so T and ε are exact.
    let refused = |got: Result<SketchSolution, silico_core::Error>, what: &str| {
        let e = got.expect_err(what);
        assert_eq!(
            (e.code(), e.elements()),
            (ErrorCode::OverConstrained, &["k0000004".to_owned()][..]),
            "{what}: {e}"
        );
        e.message().to_owned()
    };
    // Kept, its gap the move within the spacing of doubles at p3's x, `x`.
    let kept = |got: Result<SketchSolution, silico_core::Error>, x: f64, off: f64, what: &str| {
        let s = got.unwrap_or_else(|e| panic!("{what}: {e}"));
        let gaps: Vec<f64> = s.redundant.values().copied().collect();
        assert!(
            gaps.len() == 1 && (gaps[0] - off).abs() <= x * f64::EPSILON,
            "{what}: {gaps:?}"
        );
    };
    // U1, inside: c1 r 1 about (0, 0), c2 r 1.03125 about (0.03125, 0): d 0.03125, |r1 −
    // r2| 0.03125, T 0.0625, ε = 1e-9 / 0.0625 = 1.6e-8 (E = √(0.03125² + 0.01²) = 0.0328,
    // 3.3e-11). 1.5e-8 kept; 1.7e-8 refused.
    let t = tangent_pair(
        [0.03125, 0.0],
        [1.0, 1.03125],
        "p0000002",
        "inside",
        false,
        [0.01, 0.01],
    );
    kept(
        p3_moved(&t, 0.01, 1.5e-8, |_| ()),
        0.01,
        1.5e-8,
        "inside, 1.5e-8",
    );
    let m = refused(p3_moved(&t, 0.01, 1.7e-8, |_| ()), "inside, 1.7e-8");
    assert!(
        m.contains("(k0000004), past the 1.6e-8 mm of the part"),
        "{m}"
    );
    assert!(
        m.contains(
            "1e-9 mm² over the 6.25e-2 mm of its tightest circle tangency (1e-5 mm at the least), or 1e-8 mm at least"
        ),
        "{m}"
    );
    // The same, c2 about (0.53125, 0) with r 1.53125: T 1.0625, the term 9.4e-10, E 0.53,
    // so ε is the floor. 0.99e-8 kept; 1.01e-8 refused.
    let t = tangent_pair(
        [0.53125, 0.0],
        [1.0, 1.53125],
        "p0000002",
        "inside",
        false,
        [0.01, 0.01],
    );
    kept(
        p3_moved(&t, 0.01, 0.99e-8, |_| ()),
        0.01,
        0.99e-8,
        "loose inside, 0.99e-8",
    );
    let m = refused(p3_moved(&t, 0.01, 1.01e-8, |_| ()), "loose inside, 1.01e-8");
    assert!(m.contains("past the 1e-8 mm"), "{m}");
    assert!(
        m.contains("over the 1.0625e0 mm of its tightest circle tangency (1e-5 mm at the least), or 1e-8 mm at least"),
        "{m}"
    );
    // The tightest of two: U1's circles and a third, c3, r 1 about (2, 0), tangent outside
    // c1 and given first: T = min(2 + 2, 0.0625), ε 1.6e-8 still (E = √(2² + 0.01²), 2e-9).
    // 1.5e-8 kept; 1.7e-8 refused. The loosest's T, 4, would give the floor.
    let t = translate(&text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 0.03125, 0.0),
            point("p0000003", 0.01, 0.01),
            point("p0000004", 2.0, 0.0),
        ],
        &[],
        &[
            circle("c0000001", "p0000001", 1.0),
            circle("c0000002", "p0000002", 1.03125),
            circle("c0000003", "p0000004", 1.0),
        ],
        &[],
        &[
            r#"{"id": "k0000001", "type": "tangent", "a": "c0000001", "b": "c0000003", "side": "outside"}"#.to_owned(),
            r#"{"id": "k0000002", "type": "tangent", "a": "c0000001", "b": "c0000002", "side": "inside"}"#.to_owned(),
            r#"{"id": "k0000003", "type": "distance_x", "a": "p0000001", "b": "p0000003", "value": 0.01, "driving": true}"#.to_owned(),
            r#"{"id": "k0000004", "type": "distance_x", "a": "p0000001", "b": "p0000003", "value": 0.01, "driving": true}"#.to_owned(),
        ],
    ));
    kept(
        p3_moved(&t, 0.01, 1.5e-8, |_| ()),
        0.01,
        1.5e-8,
        "two tangencies, 1.5e-8",
    );
    let m = refused(p3_moved(&t, 0.01, 1.7e-8, |_| ()), "two tangencies, 1.7e-8");
    assert!(m.contains("past the 1.6e-8 mm"), "{m}");
    // U2, outside: both radii 0.015625, centres 0.03125 apart: T = 0.03125 + 0.03125 =
    // 0.0625, ε 1.6e-8 (|r1 − r2| would give T 0.03125, ε 3.2e-8, and keep 1.7e-8).
    let t = tangent_pair(
        [0.03125, 0.0],
        [0.015625, 0.015625],
        "p0000002",
        "outside",
        false,
        [0.01, 0.01],
    );
    kept(
        p3_moved(&t, 0.01, 1.5e-8, |_| ()),
        0.01,
        1.5e-8,
        "outside, 1.5e-8",
    );
    let m = refused(p3_moved(&t, 0.01, 1.7e-8, |_| ()), "outside, 1.7e-8");
    assert!(m.contains("past the 1.6e-8 mm"), "{m}");
    assert!(m.contains("over the 6.25e-2 mm of its tightest"), "{m}");
    // U3, concentric: c1 and c2 both about p1, radii 100, tangent inside and equal (they
    // agree). PlaneGCS measures the tangency as r1 − r2 in mm: no term. p3 at (30, 40): E
    // 50, ε 5e-8. 4.9e-8 kept; 5.1e-8 refused, its message without a tangency.
    let t = tangent_pair(
        [0.0, 0.0],
        [100.0, 100.0],
        "p0000001",
        "inside",
        true,
        [30.0, 40.0],
    );
    kept(
        p3_moved(&t, 30.0, 4.9e-8, |_| ()),
        30.0,
        4.9e-8,
        "concentric, 4.9e-8",
    );
    let m = refused(p3_moved(&t, 30.0, 5.1e-8, |_| ()), "concentric, 5.1e-8");
    // (p3 moved, E is 50.00000003.)
    assert!(m.contains("past the 5.0000000"), "{m}");
    assert!(m.contains("(1e-9 of the part's 5.0000000"), "{m}");
    assert!(m.contains("e1 mm extent, or 1e-8 mm at least)"), "{m}");
    // c2's radius solved 1e-10 larger: d + |r1 − r2| is 1e-10, and 1e-9 / 1e-10 would be
    // a 10 mm tolerance. Still concentric to PlaneGCS: refused.
    let r2 = second_circle(&t).1.0 as usize;
    let m = refused(
        p3_moved(&t, 30.0, 5.1e-8, |v| v[r2] = 100.0 + 1e-10),
        "concentric, its radii 1e-10 apart",
    );
    assert!(!m.contains("circle tangency"), "{m}");
    // At the switch's edge, RECORDED BEHAVIOUR (what PlaneGCS holds there): c2 about its own
    // p2, drawn at the origin and solved to (2e-7, 0). d² = 4e-14, the mm² form: T = 2e-7,
    // which counts as 1e-5, so ε = 1e-9 / 1e-5 = 1e-4 (not 1e-9 / 2e-7 = 5e-3). 5.1e-8
    // kept, its gap reported; 0.99e-4 kept; 1.01e-4 refused.
    let t = tangent_pair(
        [0.0, 0.0],
        [100.0, 100.0],
        "p0000002",
        "inside",
        true,
        [30.0, 40.0],
    );
    let p2 = second_circle(&t).0.x.0 as usize;
    kept(
        p3_moved(&t, 30.0, 5.1e-8, |v| v[p2] = 2e-7),
        30.0,
        5.1e-8,
        "centres 2e-7 apart, 5.1e-8",
    );
    kept(
        p3_moved(&t, 30.0, 0.99e-4, |v| v[p2] = 2e-7),
        30.0,
        0.99e-4,
        "centres 2e-7 apart, 0.99e-4",
    );
    let m = refused(
        p3_moved(&t, 30.0, 1.01e-4, |v| v[p2] = 2e-7),
        "centres 2e-7 apart, 1.01e-4",
    );
    assert!(m.contains("past the 1e-4 mm"), "{m}");
    assert!(
        m.contains("over the 2e-7 mm of its tightest circle tangency (1e-5 mm at the least)"),
        "{m}"
    );
    // Below the switch: centres solved 9e-8 apart, d² = 8.1e-15 < 1e-14, so PlaneGCS
    // measures r1 − r2 in mm and there's no tangency term. ε is 1e-9 × E (E = 50), 5e-8, and
    // 5.1e-8 is refused, with no tangency clause. (Counting any d² above 0 would give
    // T = 9e-8 and ε = 1.1e-2, keeping it.)
    let p2 = second_circle(&t).0.x.0 as usize;
    let e = p3_moved(&t, 30.0, 5.1e-8, |v| v[p2] = 9e-8)
        .expect_err("centres 9e-8 apart are concentric to PlaneGCS");
    assert_eq!(e.code(), ErrorCode::OverConstrained, "{e}");
    assert!(!e.message().contains("circle tangency"), "{e}");
}

#[test]
fn a_redundant_constraints_tolerance_is_its_parts_of_the_sketch() {
    // Decision 5 per part (Fable, 2026-10-21): E and T are taken over the part of the sketch
    // the dropped row is in, its unknowns joined by every row sent (kept, dropped, or an
    // arc's rules); the origin's and axes' values and the dimensions' are fixed and join
    // nothing. And T counts as 1e-5 mm at the least, so the tangency term is at most 1e-4.
    let refused = |got: Result<SketchSolution, silico_core::Error>, id: &str, what: &str| {
        let e = got.expect_err(what);
        assert_eq!(
            (e.code(), e.elements()),
            (ErrorCode::OverConstrained, &[id.to_owned()][..]),
            "{what}: {e}"
        );
        e.message().to_owned()
    };
    let kept = |got: Result<SketchSolution, silico_core::Error>, off: f64, what: &str| {
        let s = got.unwrap_or_else(|e| panic!("{what}: {e}"));
        let gaps: Vec<f64> = s.redundant.values().copied().collect();
        assert!(
            gaps.len() == 1 && (gaps[0] - off).abs() <= 1e-12,
            "{what}: {gaps:?}"
        );
    };
    let row = |id: &str, kind: &str, a: &str, b: &str, value: f64| {
        format!(
            r#"{{"id": "{id}", "type": "{kind}", "a": "{a}", "b": "{b}", "value": {value}, "driving": true}}"#
        )
    };

    // C1a, two parts: p1 (0, 0) and p2 (30, 40) joined by a distance of 50 (k1); p3
    // (1000, 0) held from the origin (k4, k5). p1's x given twice from the origin (k2, k3,
    // the second dropped): its part's box is p1 and p2's, E 50, ε 5e-8, where the sketch's
    // (0, 0) to (1000, 40) would give E 1000.8 and ε 1e-6. 4.9e-8 kept with that gap; 5.1e-8
    // refused naming k3 (p1 moved 5.1e-8 right shrinks the box to 29.99999995 × 40: E
    // 49.99999997, so the message gives 4.9999999...).
    let two_parts = |twice: &str, other: &str, x: f64, other_x: f64| {
        translate(&text(
            &[
                point("p0000001", 0.0, 0.0),
                point("p0000002", 30.0, 40.0),
                point("p0000003", 1000.0, 0.0),
            ],
            &[],
            &[],
            &[],
            &[
                row("k0000001", "distance", "p0000001", "p0000002", 50.0),
                row("k0000002", "distance_x", "origin", twice, x),
                row("k0000003", "distance_x", "origin", twice, x),
                row("k0000004", "distance_x", "origin", other, other_x),
                row("k0000005", "distance_y", "origin", other, 0.0),
            ],
        ))
    };
    let t = two_parts("p0000001", "p0000003", 0.0, 1000.0);
    let x1 = pv_of(&t, 0).x.0 as usize;
    let moved = |t: &Translation, at: usize, off: f64| {
        let mut values = t.system.values.clone();
        values[at] += off;
        read_back(t, &dropping_tag(t, values, 3))
    };
    kept(moved(&t, x1, 4.9e-8), 4.9e-8, "C1a, p1's x 4.9e-8 off");
    let m = refused(moved(&t, x1, 5.1e-8), "k0000003", "C1a, p1's x 5.1e-8 off");
    assert!(
        m.contains("by up to 5.1e-8 mm (k0000003), past the 4.9999999"),
        "{m}"
    );
    assert!(m.contains("of the part's 4.9999999"), "{m}");
    assert!(!m.contains("circle tangency"), "{m}");
    // p3's x given twice instead: its part is p3 alone, E 0, the floor 1e-8.
    let t = two_parts("p0000003", "p0000001", 1000.0, 0.0);
    let x3 = pv_of(&t, 2).x.0 as usize;
    kept(moved(&t, x3, 0.99e-8), 0.99e-8, "C1a, p3's x 0.99e-8 off");
    let m = refused(
        moved(&t, x3, 1.01e-8),
        "k0000003",
        "C1a, p3's x 1.01e-8 off",
    );
    assert!(m.contains("past the 1e-8 mm"), "{m}");
    assert!(m.contains("of the part's 0e0 mm extent"), "{m}");

    // C1b, a tangency in another part doesn't count: U1's circles (T 0.0625, 1.6e-8) and p3
    // (0.01, 0.01), its x given twice from the origin: p3 is a part of its own, ε the floor:
    // 0.99e-8 kept, 1.01e-8 refused without a tangency. Given from p1 instead, the circles'
    // part: ε 1.6e-8, 1.5e-8 kept, 1.7e-8 refused with the tangency's clause.
    let u1 = |from: &str| {
        tangent_pair_from(
            from,
            [0.03125, 0.0],
            [1.0, 1.03125],
            "p0000002",
            "inside",
            false,
            [0.01, 0.01],
        )
    };
    let t = u1("origin");
    kept(
        p3_moved(&t, 0.01, 0.99e-8, |_| ()),
        0.99e-8,
        "C1b apart, 0.99e-8",
    );
    let m = refused(
        p3_moved(&t, 0.01, 1.01e-8, |_| ()),
        "k0000004",
        "C1b apart, 1.01e-8",
    );
    assert!(m.contains("past the 1e-8 mm"), "{m}");
    assert!(!m.contains("circle tangency"), "{m}");
    let t = u1("p0000001");
    kept(
        p3_moved(&t, 0.01, 1.5e-8, |_| ()),
        1.5e-8,
        "C1b joined, 1.5e-8",
    );
    let m = refused(
        p3_moved(&t, 0.01, 1.7e-8, |_| ()),
        "k0000004",
        "C1b joined, 1.7e-8",
    );
    assert!(m.contains("past the 1.6e-8 mm"), "{m}");
    assert!(
        m.contains("over the 6.25e-2 mm of its tightest circle tangency (1e-5 mm at the least)"),
        "{m}"
    );

    // C1c, the dropped row joins as a kept one would: p1 (0, 0) and p2 (30, 40) each held
    // from the origin (k1 to k4), and the distance between them, 50, dropped (k5). Their
    // part is both, E 50, ε 5e-8 (parts of the kept rows alone would leave p1 a part of its
    // own, E 0, the floor). p2 moved along (0.6, 0.8), the distance's direction: a gap of
    // the move. 4.9e-8 kept; 5.1e-8 refused, naming the distance.
    let t = translate(&text(
        &[point("p0000001", 0.0, 0.0), point("p0000002", 30.0, 40.0)],
        &[],
        &[],
        &[],
        &[
            row("k0000001", "distance_x", "origin", "p0000001", 0.0),
            row("k0000002", "distance_y", "origin", "p0000001", 0.0),
            row("k0000003", "distance_x", "origin", "p0000002", 30.0),
            row("k0000004", "distance_y", "origin", "p0000002", 40.0),
            row("k0000005", "distance", "p0000001", "p0000002", 50.0),
        ],
    ));
    let p2 = pv_of(&t, 1);
    let along = |off: f64| {
        let mut values = t.system.values.clone();
        values[p2.x.0 as usize] += 0.6 * off;
        values[p2.y.0 as usize] += 0.8 * off;
        read_back(&t, &dropping_tag(&t, values, 5))
    };
    kept(along(4.9e-8), 4.9e-8, "C1c, 4.9e-8");
    let m = refused(along(5.1e-8), "k0000005", "C1c, 5.1e-8");
    assert!(m.contains("past the 5.0000000"), "{m}");

    // C1d, the cap, exact in doubles: c2 about (2⁻¹⁸, 0), radii 1 and 1 + 2⁻¹⁸, inside:
    // T = 2⁻¹⁸ + 2⁻¹⁸ = 2⁻¹⁷ = 7.62939453125e-6, which counts as 1e-5: ε = 1e-9 / 1e-5 =
    // 1e-4 (uncapped, 1e-9 / 2⁻¹⁷ = 1.31e-4 would keep 1.01e-4). E is p1 to p3, 0.014.
    let tiny = 1.0 / 262_144.0;
    let t = tangent_pair(
        [tiny, 0.0],
        [1.0, 1.0 + tiny],
        "p0000002",
        "inside",
        false,
        [0.01, 0.01],
    );
    kept(
        p3_moved(&t, 0.01, 0.99e-4, |_| ()),
        0.99e-4,
        "C1d 2⁻¹⁷, 0.99e-4",
    );
    let m = refused(
        p3_moved(&t, 0.01, 1.01e-4, |_| ()),
        "k0000004",
        "C1d 2⁻¹⁷, 1.01e-4",
    );
    assert!(m.contains("past the 1e-4 mm"), "{m}");
    assert!(
        m.contains(
            "over the 7.62939453125e-6 mm of its tightest circle tangency (1e-5 mm at the least)"
        ),
        "{m}"
    );
    // Above the cap: c2 about (2⁻¹⁶, 0), radii 1 and 1 + 2⁻¹⁶: T = 2⁻¹⁵, ε = 1e-9 × 2¹⁵ =
    // 3.2768e-5 exactly. 3.2e-5 kept, 3.3e-5 refused.
    let small = 1.0 / 65_536.0;
    let t = tangent_pair(
        [small, 0.0],
        [1.0, 1.0 + small],
        "p0000002",
        "inside",
        false,
        [0.01, 0.01],
    );
    kept(
        p3_moved(&t, 0.01, 3.2e-5, |_| ()),
        3.2e-5,
        "C1d 2⁻¹⁵, 3.2e-5",
    );
    let m = refused(
        p3_moved(&t, 0.01, 3.3e-5, |_| ()),
        "k0000004",
        "C1d 2⁻¹⁵, 3.3e-5",
    );
    assert!(m.contains("past the 3.2768e-5 mm"), "{m}");
    // The double root, equal radii inside, from three landings: c2 about (2⁻²², 0) (d² =
    // 5.7e-14, the mm² form), (2⁻¹⁸, 0), and (9.5e-6, 0): T = d, each under 1e-5, so ε =
    // 1e-4 for all three (uncapped: 4.2e-3, 2.6e-4, and 1.05e-4, each keeping 1.01e-4).
    for d in [1.0 / 4_194_304.0, tiny, 9.5e-6] {
        let t = tangent_pair(
            [d, 0.0],
            [1.0, 1.0],
            "p0000002",
            "inside",
            false,
            [0.01, 0.01],
        );
        kept(
            p3_moved(&t, 0.01, 0.99e-4, |_| ()),
            0.99e-4,
            &format!("C1d equal radii, d {d:e}, 0.99e-4"),
        );
        let m = refused(
            p3_moved(&t, 0.01, 1.01e-4, |_| ()),
            "k0000004",
            &format!("C1d equal radii, d {d:e}, 1.01e-4"),
        );
        assert!(m.contains("past the 1e-4 mm"), "{d:e}: {m}");
    }
}

#[test]
fn a_refusal_reports_its_worst_row_against_that_rows_part() {
    // Two parts, each with a disagreeing row dropped: p1 (0, 0) and p2 (30, 40), joined by
    // a distance (k1), p1's x given twice (k2, k3); and p3 (0, −1000), a part of its own,
    // its x given twice (k4, k5) and its y once (k6). k3's window is 5e-8 (E 50), k5's the
    // floor, 1e-8 (E 0). The message gives the row with the largest gap, and its part's
    // window; on a tie, the lower tag's. Both rows are named.
    let row = |id: &str, kind: &str, a: &str, b: &str, value: f64| {
        format!(
            r#"{{"id": "{id}", "type": "{kind}", "a": "{a}", "b": "{b}", "value": {value}, "driving": true}}"#
        )
    };
    let t = translate(&text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 30.0, 40.0),
            point("p0000003", 0.0, -1000.0),
        ],
        &[],
        &[],
        &[],
        &[
            row("k0000001", "distance", "p0000001", "p0000002", 50.0),
            row("k0000002", "distance_x", "origin", "p0000001", 0.0),
            row("k0000003", "distance_x", "origin", "p0000001", 0.0),
            row("k0000004", "distance_x", "origin", "p0000003", 0.0),
            row("k0000005", "distance_x", "origin", "p0000003", 0.0),
            row("k0000006", "distance_y", "origin", "p0000003", -1000.0),
        ],
    ));
    let (x1, x3) = (pv_of(&t, 0).x.0 as usize, pv_of(&t, 2).x.0 as usize);
    let refused = |off1: f64, off3: f64| {
        let mut values = t.system.values.clone();
        values[x1] += off1;
        values[x3] += off3;
        let mut solved = answer(&t, values, SolveStatus::SolvedExceptRedundant);
        solved.redundant = vec![Tag(3), Tag(5)];
        let e = read_back(&t, &solved).unwrap_err();
        assert_eq!(
            (e.code(), e.elements()),
            (
                ErrorCode::OverConstrained,
                &["k0000003".to_owned(), "k0000005".to_owned()][..]
            ),
            "{off1:e}, {off3:e}: {e}"
        );
        e.message().to_owned()
    };
    // k3 the worse: p1's part, E 49.99999996 with p1 moved.
    let m = refused(6e-8, 2e-8);
    assert!(
        m.contains("by up to 6e-8 mm (k0000003), past the 4.9999999"),
        "{m}"
    );
    assert!(m.contains("of the part's 4.9999999"), "{m}");
    // k5 the worse: p3's part, E 0.
    let m = refused(6e-8, 9e-8);
    assert!(
        m.contains("by up to 9e-8 mm (k0000005), past the 1e-8 mm"),
        "{m}"
    );
    assert!(m.contains("of the part's 0e0 mm extent"), "{m}");
    // A tie, 6e-8 each, exact (both moved from 0): the lower tag, k3.
    let m = refused(6e-8, 6e-8);
    assert!(
        m.contains("by up to 6e-8 mm (k0000003), past the 4.9999999"),
        "{m}"
    );
}

#[test]
fn an_arcs_rules_join_its_ends_to_its_centre() {
    // An arc's rules (sent untagged) join its nine values: a1 about p1 (0, 0) from p2
    // (50, 0) to p3 (0, 50), and p2's x given twice from the origin, the second dropped,
    // nothing else joining p2 to anything. Its part is the arc's: the box (0, 0) to (50,
    // 50), E 50√2 = 70.71, ε 7.07e-8 (without the rules p2 would be a part of its own, E 0,
    // the floor). p2's x moved 6.9e-8 kept, 7.2e-8 refused.
    let t = translate(&text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 50.0, 0.0),
            point("p0000003", 0.0, 50.0),
        ],
        &[],
        &[],
        &[arc("a0000001", "p0000001", "p0000002", "p0000003")],
        &[
            r#"{"id": "k0000001", "type": "distance_x", "a": "origin", "b": "p0000002", "value": 50, "driving": true}"#.to_owned(),
            r#"{"id": "k0000002", "type": "distance_x", "a": "origin", "b": "p0000002", "value": 50, "driving": true}"#.to_owned(),
        ],
    ));
    let x2 = pv_of(&t, 1).x.0 as usize;
    let moved = |off: f64| {
        let mut values = t.system.values.clone();
        values[x2] += off;
        read_back(&t, &dropping_tag(&t, values, 2))
    };
    let s = moved(6.9e-8).unwrap_or_else(|e| panic!("{e}"));
    let gaps: Vec<f64> = s.redundant.values().copied().collect();
    assert!(
        gaps.len() == 1 && (gaps[0] - 6.9e-8).abs() <= 1e-12,
        "{gaps:?}"
    );
    let e = moved(7.2e-8).unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (ErrorCode::OverConstrained, &["k0000002".to_owned()][..]),
        "{e}"
    );
    assert!(e.message().contains("past the 7.07"), "{e}");
}

/// The values of `t`'s `i`th point, in ID order.
fn pv_of(t: &Translation, i: usize) -> PointValues {
    t.system
        .geometry
        .iter()
        .skip(3)
        .filter_map(|g| match *g {
            SketchGeometry::Point(p) => Some(p),
            _ => None,
        })
        .nth(i)
        .unwrap()
}

#[test]
fn an_outside_tangency_solved_concentric_is_an_invalid_result_naming_it_and_its_circles() {
    // PlaneGCS 1.1.3 measures a circle tangency as r1 − r2 when its centres are under 1e-7
    // apart (d² < 1e-14), whatever side it's given: an inside tangency's form. So a solve can
    // meet an outside tangency with the circles on one centre, d = 0 where it must be
    // r1 + r2 = 20. c1 r 10 about p1 (0, 0), c2 r 12 about p2, tangent outside (k1); p3 at
    // (5, 5), its x given twice (k3, k4), there for tangent_pair's sake.
    let refused = |t: &Translation, values: Vec<f64>, what: &str| {
        let e = read_back(t, &answer(t, values, SolveStatus::Success)).expect_err(what);
        assert_eq!(
            (e.code(), e.elements()),
            (
                ErrorCode::InvalidResult,
                &[
                    "k0000001".to_owned(),
                    "c0000001".to_owned(),
                    "c0000002".to_owned()
                ][..]
            ),
            "{what}: {e}"
        );
        assert!(e.message().contains("concentric"), "{what}: {e}");
        assert!(
            e.suggestion().is_some_and(|s| s.contains("inside")),
            "{what}: {e}"
        );
    };
    // Drawn 30 apart, answered as drawn: outside, not concentric, kept.
    let t = tangent_pair(
        [30.0, 0.0],
        [10.0, 12.0],
        "p0000002",
        "outside",
        false,
        [5.0, 5.0],
    );
    read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap();
    let p2 = second_circle(&t).0;
    let at = |x: f64| {
        let mut v = t.system.values.clone();
        v[p2.x.0 as usize] = x;
        v[p2.y.0 as usize] = 0.0;
        v
    };
    // Solved onto p1: refused.
    refused(&t, at(0.0), "on one centre");
    // 9e-8 apart, d² = 8.1e-15 < 1e-14: concentric to PlaneGCS, refused.
    refused(&t, at(9e-8), "9e-8 apart");
    // 1.1e-7 apart, d² = 1.21e-14: PlaneGCS's mm² form, which a solve can't meet 20 off,
    // so this answer is the boundary alone: not refused as concentric.
    read_back(&t, &answer(&t, at(1.1e-7), SolveStatus::Success)).unwrap();
    // c2 drawn about p1 itself, the port reviewer's case: refused as drawn.
    let t = tangent_pair(
        [30.0, 0.0],
        [10.0, 12.0],
        "p0000001",
        "outside",
        false,
        [5.0, 5.0],
    );
    refused(&t, t.system.values.clone(), "one centre point");
    // Inside, on one centre, is PlaneGCS's form met (r1 = r2): kept.
    let t = tangent_pair(
        [30.0, 0.0],
        [10.0, 10.0],
        "p0000001",
        "inside",
        false,
        [5.0, 5.0],
    );
    read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap();
}

#[test]
fn a_direction_is_carried_by_the_smaller_lever_of_its_own_lines() {
    // Decision 5: an angle's gap is the angle carried by the smaller lever of its own two
    // curves. n1, 50 mm along the x axis, and n2, 1 mm, parallel to it 7 above, its end
    // raised by δ, so the two are δ rad apart (atan(δ) and δ agree to 1e-23 here). The
    // points span (0, 0) to (50, 7): E = √2549 = 50.49, the tolerance 5.05e-8. Carried by
    // n2's 1 mm, the gap is δ: 4e-8 is kept, reported as 4e-8, and 6e-8 is
    // over-constrained; carried by n1's 50 mm it would be 2e-6, refused.
    let t = translate(&text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 50.0, 0.0),
            point("p0000003", 2.0, 7.0),
            point("p0000004", 3.0, 7.0),
        ],
        &[
            line("n0000001", "p0000001", "p0000002"),
            line("n0000002", "p0000003", "p0000004"),
        ],
        &[],
        &[],
        &[
            r#"{"id": "k0000001", "type": "parallel", "a": "n0000001", "b": "n0000002"}"#
                .to_owned(),
        ],
    ));
    let rise = value_drawn(&t, 3.0) + 1;
    for (off, kept) in [(4e-8, true), (6e-8, false)] {
        let mut values = t.system.values.clone();
        values[rise] += off;
        match read_back(&t, &dropping_tag(&t, values, 1)) {
            Ok(s) => {
                assert!(kept, "{off}: kept");
                let gap = s.redundant.values().copied().next().unwrap();
                assert!((gap - off).abs() < 1e-12, "{gap:e} for {off:e}");
            }
            Err(e) => {
                assert!(!kept, "{off}: {e}");
                assert_eq!(
                    (e.code(), e.elements()),
                    (ErrorCode::OverConstrained, &["k0000001".to_owned()][..]),
                    "{e}"
                );
            }
        }
    }
}

#[test]
fn a_solution_on_the_wrong_side_of_a_line_is_an_invalid_result_naming_the_constraint() {
    // p3 is 3 left of the line; held 3 to its right, a solve that keeps it left is refused
    // (1.1.3's distance has no side), and one that moves it right isn't.
    let t = translate(&ten(&[
        r#"{"id": "k0000003", "type": "point_line_distance", "point": "p0000003", "line": "n0000001", "value": 3, "side": "right", "driving": true}"#,
    ]));
    let e = read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidResult);
    assert_eq!(e.elements(), ["k0000003"]);
    let mut values = t.system.values.clone();
    values[11] = -3.0;
    read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap();
    // Exactly on the line is on neither side: a driving distance is above 0 (the gate), so
    // held on either side, a solution there is refused.
    for side in ["left", "right"] {
        let t = translate(&ten(&[&format!(
            r#"{{"id": "k0000003", "type": "point_line_distance", "point": "p0000003", "line": "n0000001", "value": 3, "side": "{side}", "driving": true}}"#
        )]));
        let mut values = t.system.values.clone();
        values[11] = 0.0;
        let e = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap_err();
        assert_eq!(
            (e.code(), e.elements()),
            (ErrorCode::InvalidResult, &["k0000003".to_owned()][..]),
            "{side}"
        );
    }
}

#[test]
fn a_reply_that_doesnt_answer_the_request_is_a_protocol_error() {
    let t = translate(&ten(&[]));
    let good = answer(&t, t.system.values.clone(), SolveStatus::Success);
    type Spoil = Box<dyn Fn(&mut Solved)>;
    let spoilt: [(&str, Spoil); 6] = [
        (
            "short",
            Box::new(|s| {
                s.values.pop();
            }),
        ),
        ("a fixed value moved", Box::new(|s| s.values[12] = 11.0)),
        ("a tag not sent", Box::new(|s| s.conflicting = vec![Tag(9)])),
        ("free fixed value", Box::new(|s| s.free = vec![Value(0)])),
        (
            "residuals missing",
            Box::new(|s| {
                s.residuals.pop();
            }),
        ),
        ("no algorithm", Box::new(|s| s.algorithm = None)),
    ];
    t.check_reply(&good).unwrap();
    for (what, spoil) in spoilt {
        let mut s = good.clone();
        spoil(&mut s);
        assert_eq!(
            t.check_reply(&s).unwrap_err().code(),
            ErrorCode::ProtocolError,
            "{what}"
        );
    }
}

#[test]
fn a_reply_whose_residuals_or_algorithm_dont_fit_its_request_is_a_protocol_error() {
    // The M3 review's lows (tests, round 1): the reply check's residual-tag rule and its
    // algorithm rule were unexercised. The reply contract: residuals for exactly the tags
    // sent, once each, in order; and an algorithm named exactly when the status is a
    // solution (a failure, Failed or Converged, names none).
    let t = translate(&ten(&[]));
    let good = answer(&t, t.system.values.clone(), SolveStatus::Success);
    // The horizontal and the length: two tags, so the residuals' order and tags can be wrong.
    assert_eq!(good.residuals.len(), 2);
    t.check_reply(&good).unwrap();
    type Spoil = Box<dyn Fn(&mut Solved)>;
    let spoilt: [(&str, Spoil); 4] = [
        (
            "residuals out of order",
            Box::new(|s| s.residuals.reverse()),
        ),
        (
            "a residual for a tag not sent",
            Box::new(|s| s.residuals[1].0 = Tag(9)),
        ),
        (
            "one tag's residual twice",
            Box::new(|s| s.residuals[1].0 = s.residuals[0].0),
        ),
        (
            "a residual too many",
            Box::new(|s| s.residuals.push((Tag(9), Some(0.0)))),
        ),
    ];
    for (what, spoil) in spoilt {
        let mut s = good.clone();
        spoil(&mut s);
        assert_eq!(
            t.check_reply(&s).unwrap_err().code(),
            ErrorCode::ProtocolError,
            "{what}"
        );
    }
    // A solution names its algorithm, whichever solution it is.
    for status in [
        SolveStatus::Success,
        SolveStatus::SolvedExceptRedundant,
        SolveStatus::SolvedInvalid,
    ] {
        let mut unnamed = answer(&t, t.system.values.clone(), status);
        unnamed.algorithm = None;
        assert_eq!(
            t.check_reply(&unnamed).unwrap_err().code(),
            ErrorCode::ProtocolError,
            "{status:?} by no algorithm"
        );
    }
    for status in [SolveStatus::Failed, SolveStatus::Converged] {
        let failed = answer(&t, t.system.values.clone(), status);
        assert_eq!(failed.algorithm, None);
        t.check_reply(&failed).unwrap();
        for algorithm in [Algorithm::DogLeg, Algorithm::AnchoredSqp] {
            let mut named = failed.clone();
            named.algorithm = Some(algorithm);
            assert_eq!(
                t.check_reply(&named).unwrap_err().code(),
                ErrorCode::ProtocolError,
                "{status:?} by {algorithm:?}"
            );
        }
    }
}

#[test]
fn a_solve_stopper_shows_as_what_it_is() {
    // The milestone's mutants: its Debug, which test output and any client prints, could
    // write nothing. It shows its type, having nothing else it can show (a closure).
    let stopper = silico_core::sketch::SolveStopper::new(|| {});
    assert_eq!(format!("{stopper:?}"), "SolveStopper");
}

/// A stand-in for the worker: answers with `answer`, made from the system it's sent.
struct Standing(Box<dyn Fn(&SketchSystem) -> Solved + Send>);

impl SketchSolver for Standing {
    fn solve(&mut self, system: SketchSystem) -> Result<Solved, silico_core::Error> {
        Ok((self.0)(&system))
    }
}

#[test]
fn a_solve_to_geometry_the_file_cant_hold_is_refused_as_an_invalid_result() {
    // A solve that lands on geometry the gate refuses is refused, so its save never writes a
    // file that can't be opened again (`holdable`, from the solve's load path; the M3
    // review's mutants found a second check after it that no input could reach, which went).
    // Here the worker says it solved, with every unknown scaled by 5e-9: n0000001, from the
    // origin to (5e-8, 0), is a line with a length, so the solution reads and builds, but
    // shorter than the gate's floor, the length tolerance 1e-7 (#90: the gate floored at the
    // tolerance), so the file it writes would be refused.
    let text = ten(&[]);
    let checked = Checked::new(read(text.as_bytes()).unwrap()).unwrap();
    let feature = FeatureId::new(fixture::FEATURE).unwrap();
    let mut collapses = Standing(Box::new(|s: &SketchSystem| {
        let t = Translation::new(&sketch_of(&ten(&[]))).unwrap();
        let mut values = s.values.clone();
        for v in &s.unknowns {
            values[v.0 as usize] *= 5e-9;
        }
        answer(&t, values, SolveStatus::Success)
    }));
    let e = solve(&checked, &feature, &mut collapses).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidResult, "{e}");
    assert_eq!(e.feature(), Some(fixture::FEATURE), "{e}");
    assert!(
        e.message()
            .starts_with("the sketch solves to geometry its file can't hold: "),
        "{e}"
    );
    assert!(e.elements().iter().any(|n| n == "n0000001"), "{e:?}");
}

#[test]
fn solving_a_documents_sketch_names_the_feature_in_its_errors() {
    let text = ten(&[]);
    let checked = Checked::new(read(text.as_bytes()).unwrap()).unwrap();
    let feature = FeatureId::new(fixture::FEATURE).unwrap();
    let mut fails = Standing(Box::new(|s: &SketchSystem| {
        let t = Translation::new(&sketch_of(&ten(&[]))).unwrap();
        assert_eq!(&t.system, s);
        answer(&t, s.values.clone(), SolveStatus::Failed)
    }));
    let e = solve(&checked, &feature, &mut fails).unwrap_err();
    assert_eq!(
        (e.code(), e.feature()),
        (ErrorCode::SolveFailed, Some(fixture::FEATURE))
    );
    let mut solves = Standing(Box::new(|s: &SketchSystem| {
        let t = Translation::new(&sketch_of(&ten(&[]))).unwrap();
        answer(&t, s.values.clone(), SolveStatus::Success)
    }));
    assert_eq!(
        solve(&checked, &feature, &mut solves).unwrap().points.len(),
        3
    );
    let missing = FeatureId::new("zzzzzzzz").unwrap();
    assert_eq!(
        solve(&checked, &missing, &mut solves).unwrap_err().code(),
        ErrorCode::InvalidInput
    );
}

// ---------------------------------------------------------------------------------------
// The council's round 1: every form's gap, references on moved geometry, the second
// solve's branches, and a symmetry collapsed.

/// The square p1 (0, 0), p2 (10, 0), p3 (10, 10), p4 (0, 10) with sides n1 to n4 running
/// round it; p5 (5, 0), the middle of n1; p6 (20, 0); p7 (5, 10); n5 from p5 to p7. Circles
/// c1 about p1 of radius 10, c2 about p6 of radius 10 (outside c1, touching), c3 about p5 of
/// radius 5 (inside c1, touching); the arc a1 about p1 from p2 to p4. With `constraint`.
/// Values: the origin and axes (0..6), p1..p7 (6..20), c1, c2, c3 (20, 21, 22), a1's
/// radius and angles (23..26), then the constraint's dimensions.
fn shapes2(constraint: &str) -> String {
    let p = |i: u32, x: f64, y: f64| point(&format!("p000000{i}"), x, y);
    text(
        &[
            p(1, 0.0, 0.0),
            p(2, 10.0, 0.0),
            p(3, 10.0, 10.0),
            p(4, 0.0, 10.0),
            p(5, 5.0, 0.0),
            p(6, 20.0, 0.0),
            p(7, 5.0, 10.0),
        ],
        &[
            line("n0000001", "p0000001", "p0000002"),
            line("n0000002", "p0000002", "p0000003"),
            line("n0000003", "p0000003", "p0000004"),
            line("n0000004", "p0000004", "p0000001"),
            line("n0000005", "p0000005", "p0000007"),
        ],
        &[
            circle("c0000001", "p0000001", 10.0),
            circle("c0000002", "p0000006", 10.0),
            circle("c0000003", "p0000005", 5.0),
        ],
        &[arc("a0000001", "p0000001", "p0000002", "p0000004")],
        &[constraint.to_owned()],
    )
}

/// [`shapes2`] with `constraint` (k0000001) and rows after it that join the whole fixture
/// into one part of the sketch, each met as drawn: p2 to p7 dimensioned from p1 by their x
/// and y (k0000002 to k0000013), p2 on c1 and on c2 (k0000014, k0000015), and p1 on c3
/// (k0000016), so every circle's radius joins too; the arc joins by its rules.
fn shapes2_joined(constraint: &str) -> String {
    let mut text = shapes2(constraint);
    let mut id = 1;
    let mut join = |form: String| {
        id += 1;
        text = text.replace("]}]}", &format!(r#", {{"id": "k{id:07}", {form}}}]}}]}}"#));
    };
    for (p, x, y) in [
        (2, 10, 0),
        (3, 10, 10),
        (4, 0, 10),
        (5, 5, 0),
        (6, 20, 0),
        (7, 5, 10),
    ] {
        for (kind, v) in [("distance_x", x), ("distance_y", y)] {
            join(format!(
                r#""type": "{kind}", "a": "p0000001", "b": "p000000{p}", "value": {v}, "driving": true"#
            ));
        }
    }
    for (p, c) in [(2, 1), (2, 2), (1, 3)] {
        join(format!(
            r#""type": "on", "point": "p000000{p}", "curve": "c000000{c}""#
        ));
    }
    text
}

#[test]
fn every_form_redundant_and_met_is_kept_and_a_nanometre_off_is_over_constrained() {
    // Each form alone, drawn exactly met, answered as PlaneGCS dropping it as redundant:
    // kept, and named redundant. Then one value it reads moved, chosen by hand so the move
    // is the form's own measure: a gap as large as the move, a distance outright, or a
    // direction's angle (a tenth of the move, over a 10 mm line) carried by its smaller
    // lever, 10 mm, or a horizontal's rise or a vertical's run. The fixture's extent, by
    // hand from shapes2, joined into one part (shapes2_joined), so every form's part is the
    // whole fixture: its points span (0, 0) to (20, 10), so E = √500 = 22.36 and
    // decision 5's tolerance is max(1e-8, 1e-9 × √500) = 2.236e-8 (moving a value by that
    // changes E by at most as much, the tolerance by 2e-17). A move of the tolerance is then
    // exactly its gap: 1% within it is kept, 1% past it is over-constrained, naming it. A
    // measure off by more than 1% either way fails one or the other (round 2's and 3's tests
    // lens; doubles at 10 mm are 1.8e-15 apart, far inside the margin).
    let cases: [(&str, usize); 29] = [
        (r#""type": "horizontal", "line": "n0000001""#, 9),
        (r#""type": "vertical", "line": "n0000002""#, 10),
        (
            r#""type": "horizontal_points", "a": "p0000001", "b": "p0000002""#,
            9,
        ),
        (
            r#""type": "vertical_points", "a": "p0000002", "b": "p0000003""#,
            10,
        ),
        (
            r#""type": "length", "line": "n0000001", "value": 10, "driving": true"#,
            8,
        ),
        (
            r#""type": "distance", "a": "p0000001", "b": "p0000002", "value": 10, "driving": true"#,
            8,
        ),
        (
            r#""type": "distance_x", "a": "p0000001", "b": "p0000002", "value": 10, "driving": true"#,
            8,
        ),
        (
            r#""type": "distance_y", "a": "p0000002", "b": "p0000003", "value": 10, "driving": true"#,
            11,
        ),
        (
            r#""type": "point_line_distance", "point": "p0000004", "line": "n0000001", "value": 10, "side": "left", "driving": true"#,
            13,
        ),
        (
            r#""type": "on", "point": "p0000005", "curve": "n0000001""#,
            15,
        ),
        (
            r#""type": "on", "point": "p0000002", "curve": "c0000001""#,
            8,
        ),
        (
            r#""type": "parallel", "a": "n0000001", "b": "n0000003""#,
            11,
        ),
        (
            r#""type": "perpendicular", "a": "n0000001", "b": "n0000002""#,
            10,
        ),
        (
            r#""type": "angle", "a": "n0000001", "b": "n0000002", "value": 90, "driving": true"#,
            10,
        ),
        // Reversed: from n1 (+x) to n2 taken back (−y), −90°, met as drawn.
        (
            r#""type": "angle", "a": "n0000001", "b": "n0000002", "reversed": true, "value": -90, "driving": true"#,
            10,
        ),
        (
            r#""type": "radius", "curve": "c0000001", "value": 10, "driving": true"#,
            20,
        ),
        (
            r#""type": "diameter", "curve": "c0000001", "value": 20, "driving": true"#,
            20,
        ),
        (r#""type": "equal", "a": "n0000001", "b": "n0000002""#, 11),
        (r#""type": "equal", "a": "c0000001", "b": "c0000002""#, 21),
        (
            r#""type": "tangent", "a": "n0000003", "b": "c0000001", "side": "left""#,
            20,
        ),
        (
            r#""type": "tangent", "a": "c0000001", "b": "c0000002", "side": "outside""#,
            21,
        ),
        (
            r#""type": "tangent", "a": "c0000001", "b": "c0000003", "side": "inside""#,
            22,
        ),
        // n3 ends at p4, on c1's top, leaving it along +x where c1 runs along −x.
        (
            r#""type": "tangent_on", "a": "n0000003", "at": "p0000004", "b": "c0000001", "direction": "opposite""#,
            13,
        ),
        // n2 and a1 both start at p2, both running along +y: a cusp.
        (
            r#""type": "tangent_at", "a": "n0000002", "b": "a0000001", "at": "p0000002", "direction": "opposite""#,
            10,
        ),
        (
            r#""type": "symmetric", "a": "p0000001", "b": "p0000006", "about": "p0000002""#,
            17,
        ),
        (
            r#""type": "symmetric", "a": "p0000001", "b": "p0000002", "about": "n0000005""#,
            8,
        ),
        (
            r#""type": "midpoint", "point": "p0000005", "line": "n0000001""#,
            14,
        ),
        // The right side of a line: p6 and c2's centre are 10 right of n2 (running +y).
        (
            r#""type": "point_line_distance", "point": "p0000006", "line": "n0000002", "value": 10, "side": "right", "driving": true"#,
            16,
        ),
        (
            r#""type": "tangent", "a": "n0000002", "b": "c0000002", "side": "right""#,
            21,
        ),
    ];
    for (form, moved) in cases {
        let t = translate(&shapes2_joined(&format!(r#"{{"id": "k0000001", {form}}}"#)));
        let mut met = answer(
            &t,
            t.system.values.clone(),
            SolveStatus::SolvedExceptRedundant,
        );
        met.redundant = vec![Tag(1)];
        let kept = read_back(&t, &met).unwrap_or_else(|e| panic!("{form}: {e}"));
        assert_eq!(kept.redundant.len(), 1, "{form}");
        let moved_by = |step: f64| {
            let mut off = met.clone();
            off.values[moved] += step;
            read_back(&t, &off)
        };
        // Both ways: a gap is a distance, so a value moved down is as far off as one moved
        // up (a signed measure, a horizontal's fall or a distance short of its value, is
        // otherwise met however far it falls).
        let tolerance = 1e-9 * 500f64.sqrt();
        for way in [1.0, -1.0] {
            assert!(
                moved_by(way * 0.99 * tolerance).is_ok(),
                "{form}, {way}: just within the tolerance"
            );
            let e = moved_by(way * 1.01 * tolerance).unwrap_err();
            assert_eq!(
                (e.code(), e.elements()),
                (ErrorCode::OverConstrained, &["k0000001".to_owned()][..]),
                "{form}, {way}: {e}"
            );
        }
    }
}

#[test]
fn a_tangency_inside_is_sent_internal_and_outside_not() {
    for (side, internal) in [("inside", true), ("outside", false)] {
        let t = translate(&shapes2(&format!(
            r#"{{"id": "k0000001", "type": "tangent", "a": "c0000001", "b": "c0000003", "side": "{side}"}}"#
        )));
        match sent(&t)[..] {
            [SolverConstraint::TangentCircles { internal: got, .. }] => {
                assert_eq!(got, internal, "{side}")
            }
            ref other => panic!("{other:?}"),
        }
    }
}

#[test]
fn an_angle_reversed_is_sent_reversed_and_one_without_it_not() {
    for (reversed, field) in [(true, r#""reversed": true, "#), (false, "")] {
        let t = translate(&shapes2(&format!(
            r#"{{"id": "k0000001", "type": "angle", "a": "n0000001", "b": "n0000002", {field}"value": 90, "driving": true}}"#
        )));
        match sent(&t)[..] {
            [SolverConstraint::Angle { reversed: got, .. }] => assert_eq!(got, reversed),
            ref other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_circle_left_on_the_other_side_of_its_tangent_line_is_an_invalid_result() {
    // c1 is left of n3 (n3 runs −x at y 10, c1 below it); held right of it, a solve that
    // leaves it there is refused, naming the tangency; held left, it stands.
    for (side, refused, (a, b)) in [
        ("right", true, ("n0000003", "c0000001")),
        ("left", false, ("n0000003", "c0000001")),
        ("right", true, ("c0000001", "n0000003")),
        ("left", false, ("c0000001", "n0000003")),
    ] {
        let t = translate(&shapes2(&format!(
            r#"{{"id": "k0000001", "type": "tangent", "a": "{a}", "b": "{b}", "side": "{side}"}}"#
        )));
        let got = read_back(
            &t,
            &answer(&t, t.system.values.clone(), SolveStatus::Success),
        );
        match got {
            Err(e) => {
                assert!(refused, "{side}: {e}");
                assert_eq!(
                    (e.code(), e.elements()),
                    (ErrorCode::InvalidResult, &["k0000001".to_owned()][..])
                );
            }
            Ok(_) => assert!(!refused, "{side}"),
        }
    }
}

#[test]
fn every_reference_form_is_measured_on_the_solution_not_the_drawing() {
    // p3 drawn at (10, 10) solved to (4, 7), c1's radius drawn 10 solved to 6: each
    // reference reads the solution. By hand: p1 → p3 is (4, 7), so distance_y 7, distance
    // √65, distance_x 4; n1 (p1 → p2) is 10 long; p3 is 7 left of n1; n1 to n2 (p2 → p3,
    // (−6, 7)) turns atan2(7, −6); c1's radius 6, diameter 12.
    let refs = [
        r#"{"id": "r0000001", "type": "distance_y", "a": "p0000001", "b": "p0000003", "value": 0, "driving": false}"#,
        r#"{"id": "r0000002", "type": "distance", "a": "p0000001", "b": "p0000003", "value": 0, "driving": false}"#,
        r#"{"id": "r0000003", "type": "radius", "curve": "c0000001", "value": 0, "driving": false}"#,
        r#"{"id": "r0000004", "type": "diameter", "curve": "c0000001", "value": 0, "driving": false}"#,
        r#"{"id": "r0000005", "type": "distance_x", "a": "p0000001", "b": "p0000003", "value": 0, "driving": false}"#,
        r#"{"id": "r0000006", "type": "length", "line": "n0000001", "value": 0, "driving": false}"#,
        r#"{"id": "r0000007", "type": "point_line_distance", "point": "p0000003", "line": "n0000001", "value": 0, "side": "right", "driving": false}"#,
        r#"{"id": "r0000008", "type": "angle", "a": "n0000001", "b": "n0000002", "value": 0, "driving": false}"#,
        r#"{"id": "r0000009", "type": "distance_y", "a": "p0000003", "b": "p0000002", "value": 0, "driving": false}"#,
        r#"{"id": "r0000010", "type": "distance_x", "a": "p0000003", "b": "p0000002", "value": 0, "driving": false}"#,
    ];
    let mut text = shapes2(refs[0]);
    for r in &refs[1..] {
        text = text.replace("]}]}", &format!(", {r}]}}]}}"));
    }
    let t = translate(&text);
    assert!(sent(&t).is_empty(), "references are never sent");
    let mut values = t.system.values.clone();
    (values[10], values[11], values[20]) = (4.0, 7.0, 6.0);
    let s = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap();
    let r = |id: &str| s.references[&silico_core::document::ElementId::new(id).unwrap()];
    assert_eq!(r("r0000001"), Measured::Length(7.0));
    assert_eq!(r("r0000002"), Measured::Length(65f64.sqrt()));
    assert_eq!(r("r0000003"), Measured::Length(6.0));
    assert_eq!(r("r0000004"), Measured::Length(12.0));
    assert_eq!(r("r0000005"), Measured::Length(4.0));
    assert_eq!(r("r0000006"), Measured::Length(10.0));
    assert_eq!(
        r("r0000007"),
        Measured::FromLine {
            distance: 7.0,
            side: LineSide::Left
        }
    );
    assert_eq!(
        r("r0000008"),
        Measured::Angle(libm::atan2(7.0, -6.0).to_degrees())
    );
    // Signed, b's less a's, from a point off the origin: p3 (4, 7) to p2 (10, 0).
    assert_eq!(r("r0000009"), Measured::Length(-7.0));
    assert_eq!(r("r0000010"), Measured::Length(6.0));
    // The solved radii, by ID: c1's 6, c3's 5 as drawn; nothing for an ID that isn't a
    // circle's.
    let id = |s: &str| silico_core::document::ElementId::new(s).unwrap();
    assert_eq!(s.radius(&id("c0000001")), Some(6.0));
    assert_eq!(s.radius(&id("c0000003")), Some(5.0));
    assert_eq!(s.radius(&id("p0000001")), None);
}

#[test]
fn a_symmetry_the_solution_collapses_is_an_invalid_result_naming_it() {
    // p1 and p6 mirrored about p7; a solution putting p6 and p7 on p1 (the robustness
    // review's way there: a point held on what it's mirrored about) can't be solved from
    // again: refused, naming it.
    let t = translate(&shapes2(
        r#"{"id": "k0000001", "type": "symmetric", "a": "p0000001", "b": "p0000006", "about": "p0000007"}"#,
    ));
    let mut values = t.system.values.clone();
    (values[16], values[17], values[18], values[19]) = (0.0, 0.0, 0.0, 0.0);
    let e = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (ErrorCode::InvalidResult, &["k0000001".to_owned()][..])
    );
}

#[test]
fn a_symmetry_about_a_point_the_solution_brings_within_occts_tolerance_is_collapsed() {
    // As above, but p6 left 6e-8 mm from p1 and p7 between them, 3e-8 from each: within OCCT's
    // 1e-7 mm, one place, so the symmetry is collapsed as at one place to the bit (the tests
    // review's evil version kept the bitwise test for a symmetry about a point). At 1.2e-7
    // from p1, p7 between them, it isn't.
    let t = translate(&shapes2(
        r#"{"id": "k0000001", "type": "symmetric", "a": "p0000001", "b": "p0000006", "about": "p0000007"}"#,
    ));
    let mut values = t.system.values.clone();
    (values[16], values[17], values[18], values[19]) = (6e-8, 0.0, 3e-8, 0.0);
    let e = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (ErrorCode::InvalidResult, &["k0000001".to_owned()][..])
    );
    let mut values = t.system.values.clone();
    (values[16], values[17], values[18], values[19]) = (1.2e-7, 0.0, 6e-8, 0.0);
    read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap();
}

#[test]
fn a_circle_or_arc_that_cant_be_built_is_named_and_a_free_circle_listed() {
    let t = translate(&shapes2(
        r#"{"id": "k0000001", "type": "horizontal", "line": "n0000001"}"#,
    ));
    for (at, value, named) in [
        (20, 0.0, "c0000001"),
        (21, -1.0, "c0000002"),
        (23, 0.0, "a0000001"),
    ] {
        let mut v = t.system.values.clone();
        v[at] = value;
        let e = read_back(&t, &answer(&t, v, SolveStatus::Success)).unwrap_err();
        assert_eq!(
            (e.code(), e.elements()),
            (ErrorCode::InvalidResult, &[named.to_owned()][..]),
            "{at}"
        );
    }
    // An arc whose ends the solution puts at one place.
    let mut v = t.system.values.clone();
    (v[12], v[13]) = (10.0, 0.0);
    let e = read_back(&t, &answer(&t, v, SolveStatus::Success)).unwrap_err();
    assert!(e.elements().contains(&"a0000001".to_owned()), "{e}");
    // A circle whose radius the solver finds free is free geometry.
    let mut free = answer(&t, t.system.values.clone(), SolveStatus::Success);
    free.free = vec![Value(21)];
    let s = read_back(&t, &free).unwrap();
    assert_eq!(
        s.free.into_iter().collect::<Vec<_>>(),
        [silico_core::document::ElementId::new("c0000002").unwrap()]
    );
    // A point with either coordinate free is free: p3's x alone, then its y alone.
    for at in [10, 11] {
        let mut free = answer(&t, t.system.values.clone(), SolveStatus::Success);
        free.free = vec![Value(at)];
        let s = read_back(&t, &free).unwrap();
        assert_eq!(
            s.free.into_iter().collect::<Vec<_>>(),
            [silico_core::document::ElementId::new("p0000003").unwrap()],
            "{at}"
        );
    }
    // An arc with its radius or either angle free is free: values 23, 24, and 25 (it's the
    // last curve, after the three circles' radii, 20 to 22).
    for at in [23, 24, 25] {
        let mut free = answer(&t, t.system.values.clone(), SolveStatus::Success);
        free.free = vec![Value(at)];
        let s = read_back(&t, &free).unwrap();
        assert_eq!(
            s.free.into_iter().collect::<Vec<_>>(),
            [silico_core::document::ElementId::new("a0000001").unwrap()],
            "{at}"
        );
    }
    // With no equations to diagnose, PlaneGCS lists no free values, and every point,
    // circle, and arc is free (FreeCAD's reading): shapes2's arc, three circles, and seven
    // points. (The flag alone is what's tested: a real worker wouldn't send it for this
    // sketch, which has a constraint.)
    let mut none = answer(&t, t.system.values.clone(), SolveStatus::Success);
    none.no_equations = true;
    let s = read_back(&t, &none).unwrap();
    let mut every = vec!["a0000001".to_owned()];
    every.extend((1..=3).map(|i| format!("c000000{i}")));
    every.extend((1..=7).map(|i| format!("p000000{i}")));
    assert_eq!(
        s.free.iter().map(ToString::to_string).collect::<Vec<_>>(),
        every
    );
    // Free values out of order are a reply that can't be trusted.
    let mut unordered = answer(&t, t.system.values.clone(), SolveStatus::Success);
    unordered.free = vec![Value(21), Value(20)];
    assert_eq!(
        t.check_reply(&unordered).unwrap_err().code(),
        ErrorCode::ProtocolError
    );
}

/// A stand-in worker that answers from a script, one answer per request, and records what
/// it was sent.
struct Scripted {
    answers: Vec<Result<Solved, silico_core::Error>>,
    sent: Vec<SketchSystem>,
    distrusted: usize,
}

impl SketchSolver for Scripted {
    fn distrust(&mut self) {
        self.distrusted += 1;
    }

    fn solve(&mut self, system: SketchSystem) -> Result<Solved, silico_core::Error> {
        self.sent.push(system);
        if self.answers.is_empty() {
            panic!("asked once too often");
        }
        self.answers.remove(0)
    }
}

#[test]
fn after_a_solved_conflict_the_second_solve_stands_only_when_it_solves() {
    let t = translate(&ten(&[
        r#"{"id": "k0000003", "type": "length", "line": "n0000001", "value": 11, "driving": true}"#,
    ]));
    // p3 (values 10, 11) moved by each conflicting solve: a solve that leaves the drawing
    // where it was is its own load, and isn't solved again (asserted last).
    let mut moved = t.system.values.clone();
    moved[11] = 2.5;
    let conflict = |status| {
        let mut a = answer(&t, moved.clone(), status);
        a.conflicting = vec![Tag(2), Tag(3)];
        a
    };
    let clean = answer(&t, moved.clone(), SolveStatus::Success);
    let run = |answers: Vec<Result<Solved, silico_core::Error>>| {
        let mut s = Scripted {
            answers,
            sent: Vec::new(),
            distrusted: 0,
        };
        let got = t.solve(&mut s).map(Answer::into_outcome);
        assert_eq!(
            s.distrusted,
            usize::from(matches!(&got, Err(e) if e.code() == ErrorCode::ProtocolError)),
            "a worker is distrusted exactly when its reply can't be trusted"
        );
        (got, s.sent)
    };
    // The first conflicting but solved, the second clean: the second stands, sent from the
    // first's solution.
    let (got, sent) = run(vec![Ok(conflict(SolveStatus::Success)), Ok(clean.clone())]);
    assert!(got.unwrap().is_ok());
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].values, moved);
    // The second conflicting too, or failing, or the worker refusing its start: the first's
    // refusal stands, naming its constraints (a refusal writes no file; its load solves the
    // drawing again).
    let mut elsewhere = conflict(SolveStatus::Success);
    elsewhere.conflicting = vec![Tag(3)];
    for second in [
        Ok(conflict(SolveStatus::Success)),
        Ok(elsewhere),
        Ok(answer(&t, moved.clone(), SolveStatus::Failed)),
        Err(silico_core::Error::new(ErrorCode::InvalidInput, "refused")),
    ] {
        let (got, sent) = run(vec![Ok(conflict(SolveStatus::Success)), second]);
        let e = got.unwrap().unwrap_err();
        assert_eq!(
            (e.code(), e.elements()),
            (
                ErrorCode::OverConstrained,
                &["k0000002".to_owned(), "k0000003".to_owned()][..]
            )
        );
        assert_eq!(sent.len(), 2);
    }
    // The worker failing on the second (a crash, a timeout), or a second reply that can't
    // be trusted: that's the error, as for the first, not hidden behind the first's (round
    // 2's robustness review).
    let (got, _) = run(vec![
        Ok(conflict(SolveStatus::Success)),
        Err(silico_core::Error::new(ErrorCode::WorkerCrashed, "gone")),
    ]);
    assert_eq!(got.unwrap_err().code(), ErrorCode::WorkerCrashed);
    let mut short = answer(&t, t.system.values.clone(), SolveStatus::Success);
    short.values.pop();
    let (got, _) = run(vec![Ok(conflict(SolveStatus::Success)), Ok(short)]);
    assert_eq!(got.unwrap_err().code(), ErrorCode::ProtocolError);
    // An untrusted first reply is the error, and the worker distrusted (the closure checks).
    let mut short_first = answer(&t, t.system.values.clone(), SolveStatus::Success);
    short_first.values.pop();
    let (got, sent) = run(vec![Ok(short_first)]);
    assert_eq!(got.unwrap_err().code(), ErrorCode::ProtocolError);
    assert_eq!(sent.len(), 1);
    // No second solve after a conflict the solver didn't solve, or a refusal of another
    // kind.
    // No second solve after a conflict the solver didn't solve, a refusal of another kind,
    // or a solve that leaves the drawing where it was (its load would be the same solve).
    let mut unmoved = answer(&t, t.system.values.clone(), SolveStatus::Success);
    unmoved.conflicting = vec![Tag(2), Tag(3)];
    for first in [
        conflict(SolveStatus::Failed),
        answer(&t, t.system.values.clone(), SolveStatus::Failed),
        unmoved,
        answer(&t, t.system.values.clone(), SolveStatus::Success),
    ] {
        let (_, sent) = run(vec![Ok(first)]);
        assert_eq!(sent.len(), 1);
    }
}

#[test]
fn a_solve_stands_only_where_a_load_of_its_own_file_gives_it_back() {
    // M3.4: a sketch is solved on every load from the solution its file stores, so the
    // answer that stands must be one its own file gives back: a load that leaves the file
    // where it was. PlaneGCS picks what it drops where it diagnoses: the line horizontal
    // twice, k0000003 dropped from the drawing, may be kept from the solution, and the
    // solve move. p3, free, is values 10 and 11 (drawn at y 3): the scripted solves move it.
    let t = translate(&ten(&[
        r#"{"id": "k0000003", "type": "horizontal", "line": "n0000001"}"#,
    ]));
    let at = |y: f64| {
        let mut v = t.system.values.clone();
        v[11] = y;
        v
    };
    let dropping = |tag: u32, y: f64| {
        let mut a = answer(&t, at(y), SolveStatus::SolvedExceptRedundant);
        a.redundant = vec![Tag(tag)];
        a
    };
    let conflict = |y: f64| {
        let mut a = answer(&t, at(y), SolveStatus::Success);
        a.conflicting = vec![Tag(1), Tag(3)];
        a
    };
    let run = |answers: Vec<Solved>| {
        let mut s = Scripted {
            answers: answers.into_iter().map(Ok).collect(),
            sent: Vec::new(),
            distrusted: 0,
        };
        let got = t.solve(&mut s).unwrap();
        assert_eq!(s.distrusted, 0);
        let starts: Vec<f64> = s.sent.iter().map(|system| system.values[11]).collect();
        (got, starts)
    };
    let redundant_of = |got: &Answer| {
        let s = got.outcome().unwrap();
        (
            s.point(&silico_core::document::ElementId::new("p0000003").unwrap())
                .unwrap()[1],
            s.redundant
                .keys()
                .map(|id| id.as_str().to_owned())
                .collect::<Vec<_>>(),
        )
    };
    // Dropped, and the load from its solution doesn't move it: the load's answer stands,
    // naming what the load's diagnosis dropped (k0000001), as every later load will; not
    // the drawing's pick (break-it on the first solve again, which kept the drawing's pick:
    // a save and its load named different ones).
    let (got, starts) = run(vec![dropping(3, 4.0), dropping(1, 4.0)]);
    assert_eq!(redundant_of(&got), (4.0, vec!["k0000001".to_owned()]));
    assert_eq!(starts, [3.0, 4.0]);
    // Nothing dropped and moved: checked by a load all the same (the council, when only a
    // solve that dropped constraints was checked: an arc, nothing repeated, whose load
    // moved it); moved by the first load, which the second doesn't move: the second load
    // stands.
    let (got, starts) = run(vec![
        answer(&t, at(4.0), SolveStatus::Success),
        dropping(1, 5.0),
        dropping(3, 5.0),
    ]);
    assert_eq!(redundant_of(&got), (5.0, vec!["k0000003".to_owned()]));
    assert_eq!(starts, [3.0, 4.0, 5.0]);
    // Called conflicting, then conflicting again but moved, then not moved and solved: the
    // third stands (one solve again wasn't enough, M3.3's break-it).
    let (got, starts) = run(vec![conflict(4.0), conflict(5.0), dropping(1, 5.0)]);
    assert_eq!(redundant_of(&got), (5.0, vec!["k0000001".to_owned()]));
    assert_eq!(starts, [3.0, 4.0, 5.0]);
    // Refused on the drawing, and no load reaches a solved fixed point: the drawing's
    // refusal stands, naming what it names (a refusal writes no file, so its load solves
    // the drawing again and refuses alike).
    let mut other = conflict(5.0);
    other.conflicting = vec![Tag(3)];
    let (got, starts) = run(vec![conflict(4.0), conflict(5.0), other]);
    let e = got.into_outcome().unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (
            ErrorCode::OverConstrained,
            &["k0000001".to_owned(), "k0000003".to_owned()][..]
        )
    );
    assert_eq!(starts, [3.0, 4.0, 5.0]);
    // Solved Ok on the drawing, and refused by the load that doesn't move it: refused as
    // the load refuses it (break-it on the first solve again, which kept the first answer:
    // a save Ok whose every load was refused).
    let (got, starts) = run(vec![dropping(3, 4.0), conflict(4.0)]);
    let e = got.into_outcome().unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (
            ErrorCode::OverConstrained,
            &["k0000001".to_owned(), "k0000003".to_owned()][..]
        )
    );
    assert_eq!(starts, [3.0, 4.0]);
    // Solved Ok on the drawing, every load moving it: MAX_LOAD_RESOLVES loads, then refused
    // as a solution that doesn't settle (the council, when the first answer stood where
    // loads didn't settle: never the first, whose own file loads elsewhere).
    let moving: Vec<Solved> = (0..=MAX_LOAD_RESOLVES)
        .map(|i| dropping(3, 4.0 + i as f64))
        .collect();
    let (got, starts) = run(moving);
    let e = got.into_outcome().unwrap_err();
    assert_eq!(e.code(), ErrorCode::SolveFailed);
    assert!(
        e.message()
            .starts_with("the sketch's solution doesn't settle on load"),
        "{e}"
    );
    assert_eq!(starts.len(), 1 + MAX_LOAD_RESOLVES);
    // Refused on the drawing, every load moving it: the drawing's refusal stands.
    let mut moving = vec![conflict(4.0)];
    moving.extend((1..=MAX_LOAD_RESOLVES).map(|i| conflict(4.0 + i as f64)));
    let (got, starts) = run(moving);
    assert_eq!(
        got.into_outcome().unwrap_err().code(),
        ErrorCode::OverConstrained
    );
    assert_eq!(starts.len(), 1 + MAX_LOAD_RESOLVES);
    // Solved Ok on the drawing, and the load from its solution reaches none: that load's
    // refusal stands, since it leaves the file as it is and every load gives it (break-it
    // on the first solve again, which kept the first answer: a far triangle saved Ok whose
    // every load failed).
    let (got, starts) = run(vec![
        dropping(3, 4.0),
        answer(&t, at(4.0), SolveStatus::Failed),
    ]);
    assert_eq!(
        got.into_outcome().unwrap_err().code(),
        ErrorCode::SolveFailed
    );
    assert_eq!(starts, [3.0, 4.0]);
    // Solved Ok on the drawing, moved and refused by the first load, and the load from
    // there reaches none: refused, as the last load refused it (break-it, when the first
    // answer stood where a load failed: the first stood, Ok, and every load of its file was
    // refused).
    let (got, starts) = run(vec![
        dropping(3, 4.0),
        conflict(5.0),
        answer(&t, at(5.0), SolveStatus::Failed),
    ]);
    assert_eq!(
        got.into_outcome().unwrap_err().code(),
        ErrorCode::SolveFailed
    );
    assert_eq!(starts, [3.0, 4.0, 5.0]);
    // A solve that leaves the drawing where it was is its own load: no solve again.
    let (got, starts) = run(vec![dropping(3, 3.0)]);
    assert_eq!(redundant_of(&got), (3.0, vec!["k0000003".to_owned()]));
    assert_eq!(starts, [3.0]);
    // A refusal of another kind on the drawing: no solve again (a load from an invalid
    // result would measure sides from where that result put them).
    let mut flat = dropping(3, 4.0);
    flat.values[8] = 0.0;
    let (got, starts) = run(vec![flat]);
    assert_eq!(
        got.into_outcome().unwrap_err().code(),
        ErrorCode::InvalidResult
    );
    assert_eq!(starts, [3.0]);
}

#[test]
fn a_solution_its_load_cant_translate_is_an_invalid_result_with_the_first_solves_freedoms() {
    // A point p1 held `on` a circle about p2 (4, 6), radius 5, drawn on it at (7, 10): the
    // drawing translates and solves. Five unknowns (the points' four and the radius), one
    // row: PlaneGCS's 4 freedoms. The worker says it solved, nothing flagged, but with p1 at
    // the circle's centre (every other value as drawn), finite, so the reply is taken; the
    // file a save would write holds it (the gate reads no coincidence), and the load's
    // translation refuses that file, as it refuses such a drawing: the solver measures a
    // point on a circle by the line from its centre. The next solve can't measure the
    // solution, so it's the result's fault, `invalid_result` (as `holdable`'s and a collapsed
    // symmetry's are), never `invalid_input`, which is kept for the drawing's refusal before
    // any solve, whose diagnosis is of the geometry alone. Its message and element are the
    // translation's, and its diagnosis the first solve's, which counts the constraint: 4
    // freedoms, by which an add on it is judged. The load never asks the worker, so the
    // script's second reply is left.
    //
    // Its suggestion isn't the translation's (#429's round 3, R5): that one says to draw the
    // point away from the centre, but it was drawn away, and the constraints brought it there,
    // so an agent redrawing it gets this refusal again. It names the constraints, as
    // `holdable`'s does for a curve they make too small.
    let text = text(
        &[point("p0000001", 7.0, 10.0), point("p0000002", 4.0, 6.0)],
        &[],
        &[circle("c0000001", "p0000002", 5.0)],
        &[],
        &[
            r#"{"id": "k0000001", "type": "on", "point": "p0000001", "curve": "c0000001"}"#
                .to_owned(),
        ],
    );
    let sketch = sketch_of(&text);
    let t = Translation::new(&sketch).unwrap();
    let at = |v: f64| t.system.values.iter().position(|&w| w == v).unwrap();
    let mut values = t.system.values.clone();
    values[at(7.0)] = 4.0;
    values[at(10.0)] = 6.0;
    let mut centred = answer(&t, values, SolveStatus::Success);
    centred.dofs = 4;
    let unused = answer(&t, t.system.values.clone(), SolveStatus::Success);
    let mut s = Scripted {
        answers: vec![Ok(centred), Ok(unused)],
        sent: Vec::new(),
        distrusted: 0,
    };
    let got = t.solve(&mut s).unwrap();
    assert_eq!((s.sent.len(), s.answers.len(), s.distrusted), (1, 1, 0));
    let e = got.outcome().unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidResult, "{e}");
    assert_eq!(
        e.message(),
        "the sketch solves to geometry the next solve can't measure: a point on a circle drawn at its centre, (4, 6): the solver measures it by the line between them"
    );
    assert_eq!(e.elements(), ["k0000001"]);
    assert_eq!(
        e.suggestion(),
        Some(
            "change the constraints that bring it there: the solve, not where it was placed, makes it unmeasurable"
        )
    );
    assert!(!e.suggestion().unwrap().contains("draw"), "{e}");
    let states = silico_core::sketch_states::states(&sketch, got.diagnosed().unwrap()).unwrap();
    assert_eq!(
        (states.state, states.dofs),
        (silico_core::sketch_states::SketchState::Invalid, 4)
    );
    assert_eq!(silico_core::sketch_tools::freedoms(&states), Some(4));
}

#[test]
fn a_circles_solved_radius_is_where_the_solve_again_starts() {
    // The council, on the first check by load: a circle's radius is a value the solve moves
    // and the file stores, so a load starts from the solved radius, and a load that moves
    // only the radius hasn't settled. A circle about p1, held at the origin, drawn radius 2,
    // its radius given as 3 twice (one dropped).
    let t = translate(&text(
        &[point("p0000001", 0.0, 0.0)],
        &[],
        &[circle("c0000001", "p0000001", 2.0)],
        &[],
        &[
            r#"{"id": "k0000001", "type": "distance_x", "a": "origin", "b": "p0000001", "value": 0, "driving": true}"#.to_owned(),
            r#"{"id": "k0000002", "type": "distance_y", "a": "origin", "b": "p0000001", "value": 0, "driving": true}"#.to_owned(),
            r#"{"id": "k0000003", "type": "radius", "curve": "c0000001", "value": 3, "driving": true}"#.to_owned(),
            r#"{"id": "k0000004", "type": "radius", "curve": "c0000001", "value": 3, "driving": true}"#.to_owned(),
        ],
    ));
    let radius = t.system.values.iter().position(|&v| v == 2.0).unwrap();
    let at = |r: f64| {
        let mut v = t.system.values.clone();
        v[radius] = r;
        let mut a = answer(&t, v, SolveStatus::SolvedExceptRedundant);
        a.redundant = vec![Tag(4)];
        a
    };
    let run = |answers: Vec<Solved>| {
        let mut s = Scripted {
            answers: answers.into_iter().map(Ok).collect(),
            sent: Vec::new(),
            distrusted: 0,
        };
        let got = t.solve(&mut s).unwrap();
        let starts: Vec<f64> = s.sent.iter().map(|system| system.values[radius]).collect();
        let solved = got
            .into_outcome()
            .unwrap()
            .radius(&silico_core::document::ElementId::new("c0000001").unwrap())
            .unwrap();
        (solved, starts)
    };
    // The first load starts from the solved radius, 3, and leaves it there: settled.
    let near = 3.0 + f64::EPSILON * 2.0;
    assert_eq!(run(vec![at(3.0), at(3.0)]), (3.0, vec![2.0, 3.0]));
    // A load that moves the radius alone, by two ulps, hasn't settled: the next load starts
    // from the moved radius, and its answer stands.
    assert_eq!(
        run(vec![at(3.0), at(near), at(near)]),
        (near, vec![2.0, 3.0, near])
    );
}

/// `t` answered met with its one constraint dropped as redundant, its values `values`.
fn redundant(t: &Translation, values: Vec<f64>) -> Solved {
    let mut met = answer(t, values, SolveStatus::SolvedExceptRedundant);
    met.redundant = vec![Tag(1)];
    met
}

#[test]
fn a_symmetry_about_a_slanted_line_off_the_origin_is_measured_as_its_mirror() {
    // Round 1's mutants: the mirror's arithmetic ran only about lines from the origin, or
    // along an axis, where q − a and q + a project alike. Here the line runs from (1, 2)
    // along (3, 4); q (1, 7) mirrors to (5.8, 3.4) (q − a = (0, 5), along the line 20/25 =
    // 0.8 of (3, 4), so the foot is (3.4, 5.2), and the mirror 2 · foot − q).
    let t = translate(&text(
        &[
            point("p0000001", 1.0, 2.0),
            point("p0000002", 4.0, 6.0),
            point("p0000003", 1.0, 7.0),
            point("p0000004", 5.8, 3.4),
        ],
        &[line("n0000001", "p0000001", "p0000002")],
        &[],
        &[],
        &[r#"{"id": "k0000001", "type": "symmetric", "a": "p0000003", "b": "p0000004", "about": "n0000001"}"#.to_owned()],
    ));
    let met = redundant(&t, t.system.values.clone());
    read_back(&t, &met).unwrap_or_else(|e| panic!("met: {e}"));
    // p4's x is value 12 (points by ID from 6): moved past decision 5's 1e-8 mm, it isn't.
    let mut off = met.clone();
    off.values[12] += 1.01e-8;
    let e = read_back(&t, &off).unwrap_err();
    assert_eq!(e.code(), ErrorCode::OverConstrained, "{e}");
    let mut within = met;
    within.values[12] += 0.99e-8;
    read_back(&t, &within).unwrap();
}

#[test]
fn a_midpoint_on_a_slanted_line_is_measured_from_the_lines_middle() {
    // Round 1's mutants: the middle's y was taken only of lines along y = 0. Here the line
    // runs from (2, 4) to (8, 10); its middle is (5, 7).
    let t = translate(&text(
        &[
            point("p0000001", 2.0, 4.0),
            point("p0000002", 8.0, 10.0),
            point("p0000003", 5.0, 7.0),
        ],
        &[line("n0000001", "p0000001", "p0000002")],
        &[],
        &[],
        &[
            r#"{"id": "k0000001", "type": "midpoint", "point": "p0000003", "line": "n0000001"}"#
                .to_owned(),
        ],
    ));
    let met = redundant(&t, t.system.values.clone());
    read_back(&t, &met).unwrap_or_else(|e| panic!("met: {e}"));
    // p3's y (value 11) a micrometre off the middle: over-constrained.
    let mut off = met;
    off.values[11] += 1e-6;
    assert_eq!(
        read_back(&t, &off).unwrap_err().code(),
        ErrorCode::OverConstrained
    );
}

#[test]
fn an_arcs_own_ends_mirrored_about_a_slanted_line_off_the_origin_are_measured_by_their_middle() {
    // Round 1's mutants: the arc's ends' middle (MidpointOnLine) was taken only about lines
    // through the origin, where the middle scaled stays on the line. Here the arc is about
    // c (3, 4), on a line from c along (2, 1); its ends are c ± √5 (−1, 2), a radius 5
    // either side of the line, mirrored about it, their middle c.
    let r5 = 5f64.sqrt();
    let t = translate(&text(
        &[
            point("p0000001", 3.0, 4.0),
            point("p0000002", 5.0, 5.0),
            point("p0000003", 3.0 + r5, 4.0 - 2.0 * r5),
            point("p0000004", 3.0 - r5, 4.0 + 2.0 * r5),
        ],
        &[line("n0000001", "p0000001", "p0000002")],
        &[],
        &[arc("a0000001", "p0000001", "p0000003", "p0000004")],
        &[r#"{"id": "k0000001", "type": "symmetric", "a": "p0000003", "b": "p0000004", "about": "n0000001"}"#.to_owned()],
    ));
    assert!(
        matches!(sent(&t)[0], SolverConstraint::MidpointOnLine { .. }),
        "{:?}",
        sent(&t)
    );
    let met = redundant(&t, t.system.values.clone());
    read_back(&t, &met).unwrap_or_else(|e| panic!("met: {e}"));
    // p3's x (value 10) a micrometre off: its middle leaves the line.
    let mut off = met;
    off.values[10] += 1e-6;
    assert_eq!(
        read_back(&t, &off).unwrap_err().code(),
        ErrorCode::OverConstrained
    );
}

#[test]
fn an_arc_ending_tangent_on_a_line_is_measured_against_the_line() {
    // Round 1's mutants: a tangency ending on a line (`off_curve` of a line) was never
    // measured. The arc about (5, 5) runs counter-clockwise from (0, 5) to (5, 0), the
    // circle's bottom, where it runs along +x, as the line from (0, 0) to (10, 0) does.
    let points = [
        point("p0000001", 0.0, 0.0),
        point("p0000002", 10.0, 0.0),
        point("p0000003", 5.0, 5.0),
        point("p0000004", 0.0, 5.0),
        point("p0000005", 5.0, 0.0),
    ];
    let mut kept = Vec::new();
    for direction in ["same", "opposite"] {
        let t = translate(&text(
            &points,
            &[line("n0000001", "p0000001", "p0000002")],
            &[],
            &[arc("a0000001", "p0000003", "p0000004", "p0000005")],
            &[format!(
                r#"{{"id": "k0000001", "type": "tangent_on", "a": "a0000001", "at": "p0000005", "b": "n0000001", "direction": "{direction}"}}"#
            )],
        ));
        let met = redundant(&t, t.system.values.clone());
        if read_back(&t, &met).is_ok() {
            kept.push(direction);
            // p5's y (value 15) a micrometre off the line: over-constrained.
            let mut off = met;
            off.values[15] += 1e-6;
            assert_eq!(
                read_back(&t, &off).unwrap_err().code(),
                ErrorCode::OverConstrained,
                "{direction}"
            );
        }
    }
    // The arc meets the line one way: tangent in that direction, opposite to the other.
    assert_eq!(kept.len(), 1, "{kept:?}");
}

#[test]
fn a_reference_distance_to_a_point_on_its_line_keeps_its_stored_side() {
    // Round 1's mutants: a point exactly on its line is on neither side, so the side
    // stored stays (left here); nothing tested it.
    let t = translate(&ten(&[
        r#"{"id": "r0000001", "type": "point_line_distance", "point": "p0000003", "line": "n0000001", "value": 3, "side": "left", "driving": false}"#,
    ]));
    let mut values = t.system.values.clone();
    values[11] = 0.0; // p3 onto n1
    let s = read_back(&t, &answer(&t, values, SolveStatus::Success)).unwrap();
    assert_eq!(
        s.references[&silico_core::document::ElementId::new("r0000001").unwrap()],
        Measured::FromLine {
            distance: 0.0,
            side: LineSide::Left
        }
    );
}

// Council round 6 (tests): the concentric-outside refusal on an arc, once per curve when two
// tangencies share one, and with the centres apart along y as well as x.

#[test]
fn an_arc_held_outside_tangent_on_its_circles_centre_is_an_invalid_result() {
    // Circle c1 r 10 and arc a1 r 12, both about p1 at the origin, held tangent outside: on
    // one centre they can't touch outside.
    let t = translate(&text(
        &[
            point("p0000001", 0.0, 0.0),
            point("p0000002", 12.0, 0.0),
            point("p0000003", 0.0, 12.0),
        ],
        &[],
        &[circle("c0000001", "p0000001", 10.0)],
        &[arc("a0000001", "p0000001", "p0000002", "p0000003")],
        &[r#"{"id": "k0000001", "type": "tangent", "a": "c0000001", "b": "a0000001", "side": "outside"}"#.to_owned()],
    ));
    let e = read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (
            ErrorCode::InvalidResult,
            &[
                "k0000001".to_owned(),
                "c0000001".to_owned(),
                "a0000001".to_owned()
            ][..]
        ),
        "{e}"
    );
}

#[test]
fn two_concentric_outside_tangencies_name_each_curve_once() {
    // c1, c2, c3 about one centre, c1 held outside tangent to c2 and to c3: both refused,
    // c1 named once.
    let t = translate(&text(
        &[point("p0000001", 0.0, 0.0)],
        &[],
        &[
            circle("c0000001", "p0000001", 10.0),
            circle("c0000002", "p0000001", 12.0),
            circle("c0000003", "p0000001", 14.0),
        ],
        &[],
        &[
            r#"{"id": "k0000001", "type": "tangent", "a": "c0000001", "b": "c0000002", "side": "outside"}"#.to_owned(),
            r#"{"id": "k0000002", "type": "tangent", "a": "c0000001", "b": "c0000003", "side": "outside"}"#.to_owned(),
        ],
    ));
    let e = read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap_err();
    assert_eq!(
        (e.code(), e.elements()),
        (
            ErrorCode::InvalidResult,
            &[
                "k0000001".to_owned(),
                "c0000001".to_owned(),
                "c0000002".to_owned(),
                "k0000002".to_owned(),
                "c0000003".to_owned()
            ][..]
        ),
        "{e}"
    );
}

#[test]
fn an_outside_tangency_with_its_centres_apart_along_y_is_kept() {
    // r 10 and 12, their centres 30 apart vertically: not concentric, kept.
    let t = tangent_pair(
        [0.0, 30.0],
        [10.0, 12.0],
        "p0000002",
        "outside",
        false,
        [5.0, 5.0],
    );
    read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap();
}

// ---------------------------------------------------------------------------------------
// M3's milestone mutants (core sketch.rs): each test fails under the one named.

#[test]
fn circles_whose_centres_are_exactly_the_concentric_bound_apart_are_not_concentric() {
    // `squared < CONCENTRIC_TANGENCY`, not `<=` (sketch.rs concentric_outside): p2 at
    // (6.999999999999979e-8, 7.141428428542871e-8) is d² = 1e-14 exactly from p1 (their
    // squares sum to the double 1e-14), PlaneGCS's mm² form, so the outside tangency isn't
    // refused as concentric there; the next double down in x is.
    let t = tangent_pair(
        [30.0, 0.0],
        [10.0, 12.0],
        "p0000002",
        "outside",
        false,
        [5.0, 5.0],
    );
    let p2 = second_circle(&t).0;
    let (x, y) = (6.999999999999979e-8f64, 7.141428428542871e-8f64);
    assert_eq!(x * x + y * y, 1e-14);
    assert!(x.next_down() * x.next_down() + y * y < 1e-14);
    let at = |x: f64| {
        let mut v = t.system.values.clone();
        v[p2.x.0 as usize] = x;
        v[p2.y.0 as usize] = y;
        v
    };
    read_back(&t, &answer(&t, at(x), SolveStatus::Success)).unwrap();
    let e = read_back(&t, &answer(&t, at(x.next_down()), SolveStatus::Success)).unwrap_err();
    assert_eq!(e.code(), ErrorCode::InvalidResult, "{e}");
    assert!(e.message().contains("concentric"), "{e}");
}

#[test]
fn a_reference_dimension_from_the_origin_is_measured_from_it() {
    // The origin arm of `point_at`: p3 is drawn at (4, 3), so its distances from the origin
    // are 4 across, 3 up, and 5.
    let t = translate(&ten(&[
        r#"{"id": "r0000001", "type": "distance_x", "a": "origin", "b": "p0000003", "value": 0, "driving": false}"#,
        r#"{"id": "r0000002", "type": "distance_y", "a": "origin", "b": "p0000003", "value": 0, "driving": false}"#,
        r#"{"id": "r0000003", "type": "distance", "a": "p0000003", "b": "origin", "value": 1, "driving": false}"#,
    ]));
    let solution = read_back(
        &t,
        &answer(&t, t.system.values.clone(), SolveStatus::Success),
    )
    .unwrap();
    let r = |s: &str| solution.references[&silico_core::document::ElementId::new(s).unwrap()];
    assert_eq!(r("r0000001"), Measured::Length(4.0));
    assert_eq!(r("r0000002"), Measured::Length(3.0));
    assert_eq!(r("r0000003"), Measured::Length(5.0));
}

#[test]
fn a_point_exactly_on_its_line_keeps_the_side_its_reference_distance_gives() {
    // `d > 0.0`, not `>=`, in the reference point-line distance: p4 at (5, 0) is on the
    // line n1 from (0, 0) to (10, 0) exactly (its signed distance is 0), so the side
    // stays the one given, right or left; off the line it's where the point is.
    for (y, given, want) in [
        (0.0, "right", LineSide::Right),
        (0.0, "left", LineSide::Left),
        (1.0, "right", LineSide::Left),
        (-1.0, "left", LineSide::Right),
    ] {
        let t = translate(&text(
            &[
                point("p0000001", 0.0, 0.0),
                point("p0000002", 10.0, 0.0),
                point("p0000004", 5.0, y),
            ],
            &[line("n0000001", "p0000001", "p0000002")],
            &[],
            &[],
            &[format!(
                r#"{{"id": "r0000001", "type": "point_line_distance", "point": "p0000004", "line": "n0000001", "value": 0, "side": "{given}", "driving": false}}"#
            )],
        ));
        let solution = read_back(
            &t,
            &answer(&t, t.system.values.clone(), SolveStatus::Success),
        )
        .unwrap();
        assert_eq!(
            solution.references[&silico_core::document::ElementId::new("r0000001").unwrap()],
            Measured::FromLine {
                distance: y.abs(),
                side: want
            },
            "{y} {given}"
        );
    }
}

#[test]
fn a_redundant_vertical_distance_between_points_off_the_x_axis_is_met_by_their_difference() {
    // DistanceY's gap, p(b).y − p(a).y − value (not p(b).y + p(a).y): from p3 (4, 3) up to
    // p4 (7, 8) is 5; dropped as redundant, met as drawn (gap 0), and 5 + 1e-6 isn't.
    for (value, kept) in [("5", true), ("5.000001", false)] {
        let t = translate(&text(
            &[point("p0000003", 4.0, 3.0), point("p0000004", 7.0, 8.0)],
            &[],
            &[],
            &[],
            &[format!(
                r#"{{"id": "k0000001", "type": "distance_y", "a": "p0000003", "b": "p0000004", "value": {value}, "driving": true}}"#
            )],
        ));
        let read = read_back(&t, &dropping_tag(&t, t.system.values.clone(), 1));
        match read {
            Ok(solution) => {
                assert!(kept, "{value}: kept");
                let id = silico_core::document::ElementId::new("k0000001").unwrap();
                assert_eq!(solution.redundant[&id], 0.0);
            }
            Err(e) => {
                assert!(!kept, "{value}: {e}");
                assert_eq!(e.code(), ErrorCode::OverConstrained, "{e}");
            }
        }
    }
}

#[test]
fn a_redundant_symmetry_about_a_point_off_the_x_axis_mirrors_in_both_coordinates() {
    // SymmetricPoint's gap, one point's distance from the other's mirror image 2m − b (not
    // m + … in y): p3 (2, 5) and p4 (6, 7) about p5 (4, 6) are mirror images (gap 0), and
    // with p4 at (6, 7.001) the gap is 0.001.
    for (y4, gap) in [(7.0, Some(0.0)), (7.001, None)] {
        let t = translate(&text(
            &[
                point("p0000003", 2.0, 5.0),
                point("p0000004", 6.0, y4),
                point("p0000005", 4.0, 6.0),
            ],
            &[],
            &[],
            &[],
            &[
                r#"{"id": "k0000001", "type": "symmetric", "a": "p0000003", "b": "p0000004", "about": "p0000005"}"#.to_owned(),
            ],
        ));
        match (
            read_back(&t, &dropping_tag(&t, t.system.values.clone(), 1)),
            gap,
        ) {
            (Ok(solution), Some(want)) => {
                let id = silico_core::document::ElementId::new("k0000001").unwrap();
                assert_eq!(solution.redundant[&id], want);
            }
            (Err(e), None) => assert_eq!(e.code(), ErrorCode::OverConstrained, "{e}"),
            (other, _) => panic!("{y4}: {other:?}"),
        }
    }
}

#[test]
fn a_redundant_tangency_between_two_arcs_is_carried_by_their_radii() {
    // A tangency's gap is its turn carried by the smaller lever of its curves, and an arc's
    // lever is its radius (lever_of's circle and arc arm): two arcs of radius 5 meeting at
    // p3 (0, 5), a about the origin from (5, 0) to p3, b about (0, 10) from p3 to (5, 10),
    // their normals there opposite. Of the two directions a tangent_at can be given, the
    // one the drawing meets is kept with gap 0; without an arc's lever the gap isn't a
    // number, and neither is kept.
    let mut kept = 0;
    for direction in ["same", "opposite"] {
        let t = translate(&text(
            &[
                point("p0000001", 0.0, 0.0),
                point("p0000002", 5.0, 0.0),
                point("p0000003", 0.0, 5.0),
                point("p0000004", 0.0, 10.0),
                point("p0000005", 5.0, 10.0),
            ],
            &[],
            &[],
            &[
                arc("a0000001", "p0000001", "p0000002", "p0000003"),
                arc("a0000002", "p0000004", "p0000003", "p0000005"),
            ],
            &[format!(
                r#"{{"id": "k0000001", "type": "tangent_at", "a": "a0000001", "b": "a0000002", "at": "p0000003", "direction": "{direction}"}}"#
            )],
        ));
        if let Ok(solution) = read_back(&t, &dropping_tag(&t, t.system.values.clone(), 1)) {
            let id = silico_core::document::ElementId::new("k0000001").unwrap();
            assert!(solution.redundant[&id].abs() < 1e-12, "{direction}");
            kept += 1;
        }
    }
    assert_eq!(kept, 1);
}
