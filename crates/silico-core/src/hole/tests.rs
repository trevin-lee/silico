//! The hole's section and refusals, by hand (docs/ports/hole.md, sections 7.3, 7.5, 7.10):
//! each point worked from the design's tables, each message the design's example.

use super::*;
use crate::document::{DepthTo, DrillPoint, HoleExtent, HoleHead};

fn mm(text: &str) -> Length {
    Length::parse(text).unwrap()
}

fn deg(text: &str) -> Angle {
    Angle::parse(text).unwrap()
}

fn id(text: &str) -> FeatureId {
    FeatureId::new(text).unwrap()
}

/// tan 59°, half of 118°, by `libm` as the core works it.
fn tan59() -> f64 {
    libm::tan(silico_protocol::radians(59.0))
}

#[track_caller]
fn assert_points(section: &Section, want: &[(Role, [f64; 2])]) {
    assert_eq!(section.points.len(), want.len(), "{section:?}");
    for ((role, at), (want_role, want_at)) in section.points.iter().zip(want) {
        assert_eq!(role, want_role, "{section:?}");
        for k in 0..2 {
            assert!(
                (at[k] - want_at[k]).abs() <= 1e-12,
                "{role:?}: {at:?}, not {want_at:?}"
            );
        }
    }
}

#[test]
fn a_counterbores_section_is_section_73s_table_round_its_profile() {
    // ⌀6.6 through, a counterbore ⌀11 × 6.4 (iso4762.json's M6), 20 long.
    let section = section(
        mm("6.6"),
        HoleHead::Counterbore {
            diameter: mm("11"),
            depth: mm("6.4"),
        },
        End::Through { length: 20.0 },
    );
    assert_points(
        &section,
        &[
            (Role::Center, [0.0, 0.0]),
            (Role::BoreRim, [5.5, 0.0]),
            (Role::BoreCorner, [5.5, 6.4]),
            (Role::BoreStep, [3.3, 6.4]),
            (Role::Shoulder, [3.3, 20.0]),
            (Role::Bottom, [0.0, 20.0]),
        ],
    );
    assert_eq!(
        section.curves,
        [
            Role::Top,
            Role::BoreWall,
            Role::BoreFloor,
            Role::Wall,
            Role::Floor,
            Role::Axis
        ]
    );
}

#[test]
fn a_countersinks_cone_meets_the_wall_where_its_angle_says() {
    // ⌀6.6, a countersink ⌀13.4 × 90° (iso10642.json's M6): (6.7 − 3.3) / tan 45° = 3.4.
    let section = section(
        mm("6.6"),
        HoleHead::Countersink {
            diameter: mm("13.4"),
            angle: deg("90"),
        },
        End::Through { length: 10.0 },
    );
    assert_points(
        &section,
        &[
            (Role::Center, [0.0, 0.0]),
            (Role::SinkRim, [6.7, 0.0]),
            (Role::SinkStep, [3.3, 3.4]),
            (Role::Shoulder, [3.3, 10.0]),
            (Role::Bottom, [0.0, 10.0]),
        ],
    );
    assert_eq!(
        section.curves,
        [Role::Top, Role::Sink, Role::Wall, Role::Floor, Role::Axis]
    );
}

#[test]
fn a_drill_point_hangs_below_the_shoulder_or_ends_at_the_tip_as_depth_to_says() {
    // ⌀6, 10 deep, 118°: the cone 3/tan 59° = 1.802582 tall. To the shoulder its apex is
    // 11.802582 down; to the tip its apex is 10 down and its shoulder 8.197418.
    let h = 3.0 / tan59();
    assert!((h - 1.802582).abs() < 1e-6, "{h}");
    for (depth_to, shoulder, apex) in [
        (DepthTo::Shoulder, 10.0, 10.0 + h),
        (DepthTo::Tip, 10.0 - h, 10.0),
    ] {
        let section = section(
            mm("6"),
            HoleHead::None,
            End::Blind {
                depth: mm("10"),
                drill_point: DrillPoint::Angle {
                    angle: deg("118"),
                    depth_to,
                },
            },
        );
        assert_points(
            &section,
            &[
                (Role::Center, [0.0, 0.0]),
                (Role::Rim, [3.0, 0.0]),
                (Role::TipShoulder, [3.0, shoulder]),
                (Role::Apex, [0.0, apex]),
            ],
        );
        // `depth_to` moves two points and renames nothing.
        assert_eq!(
            section.curves,
            [Role::Top, Role::Wall, Role::Tip, Role::Axis]
        );
    }
}

#[test]
fn a_sections_region_is_its_points_in_order_counter_clockwise() {
    // The flat ⌀6, 10 deep: (0, 0), (3, 0), (3, 10), (0, 10), area +30 by the shoelace.
    let section = section(
        mm("6"),
        HoleHead::None,
        End::Blind {
            depth: mm("10"),
            drill_point: DrillPoint::Flat,
        },
    );
    let region = section.region();
    assert!(region.holes.is_empty());
    let ends: Vec<([f64; 2], [f64; 2])> = region.outer.iter().map(|c| c.ends().unwrap()).collect();
    assert_eq!(
        ends,
        [
            ([0.0, 0.0], [3.0, 0.0]),
            ([3.0, 0.0], [3.0, 10.0]),
            ([3.0, 10.0], [0.0, 10.0]),
            ([0.0, 10.0], [0.0, 0.0]),
        ]
    );
    let area: f64 = ends
        .iter()
        .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
        .sum::<f64>()
        / 2.0;
    assert_eq!(area, 30.0);
    assert!(section.faces(SketchPlane::Xy).check().is_ok());
    assert_eq!(
        section.point_roles(),
        [Role::Center, Role::Rim, Role::Shoulder, Role::Bottom]
    );
}

#[test]
fn a_counterbore_as_deep_as_its_hole_is_refused_in_the_designs_words() {
    // Section 7.5's first example, a counterbore 10 deep in a hole 10 deep.
    let refusal = blind_refused(
        "h0000002",
        mm("6"),
        HoleHead::Counterbore {
            diameter: mm("8"),
            depth: mm("10"),
        },
        mm("10"),
        DrillPoint::Flat,
    )
    .unwrap();
    let error = refusal.into_error("h0000002");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.feature(), Some("h0000002"));
    assert_eq!(error.parameter(), Some("head.depth"));
    assert_eq!(
        error.message(),
        "hole h0000002's counterbore is 10 mm deep, as deep as the hole's 10 mm: the counterbore must end above the hole's shoulder"
    );
    assert_eq!(error.cause(), None);
    assert_eq!(
        error.suggestion(),
        Some("make the counterbore shallower than the hole, or the hole deeper")
    );
    // TestHole's 5 in a 10 is taken, and so is a nanometre shallower than the hole (1e-6,
    // past OCCT's 1e-7: the file's nanometres never come within it); one deeper refused.
    let deep = |depth: &str| {
        blind_refused(
            "h0000002",
            mm("6"),
            HoleHead::Counterbore {
                diameter: mm("8"),
                depth: mm(depth),
            },
            mm("10"),
            DrillPoint::Flat,
        )
    };
    assert_eq!(deep("5"), None);
    assert_eq!(deep("9.999999"), None);
    assert!(
        deep("12")
            .unwrap()
            .message
            .contains("12 mm deep, deeper than the hole's 10 mm")
    );
}

#[test]
fn a_countersink_meeting_the_wall_below_the_depth_is_refused_in_the_designs_words() {
    // Section 7.5's second example: a ⌀9 hole 1 deep, a countersink ⌀12 × 90°, whose cone
    // meets the wall (12 − 9) / 2 / tan 45° = 1.5 down.
    let refusal = blind_refused(
        "h0000002",
        mm("9"),
        HoleHead::Countersink {
            diameter: mm("12"),
            angle: deg("90"),
        },
        mm("1"),
        DrillPoint::Flat,
    )
    .unwrap();
    let error = refusal.into_error("h0000002");
    assert_eq!(error.parameter(), Some("head.diameter"));
    assert_eq!(
        error.message(),
        "hole h0000002's countersink, 12 mm across at 90°, meets the hole's wall 1.5 mm down, below the hole's 1 mm depth"
    );
    assert_eq!(
        error.cause(),
        Some(
            "a countersink's cone runs from its diameter down to the hole's at its angle, so its depth is (12 − 9) / 2 / tan 45° = 1.5 mm"
        )
    );
    assert_eq!(
        error.suggestion(),
        Some("give the countersink a smaller diameter or a wider angle, or deepen the hole")
    );
    // 2 deep, the cone's 1.5 is above it: taken.
    assert_eq!(
        blind_refused(
            "h0000002",
            mm("9"),
            HoleHead::Countersink {
                diameter: mm("12"),
                angle: deg("90"),
            },
            mm("2"),
            DrillPoint::Flat,
        ),
        None
    );
}

#[test]
fn a_drill_point_to_the_tip_too_tall_for_its_depth_is_refused_naming_extent_depth() {
    // ⌀6, 118°: the cone is 1.802582 tall. To the tip 1.8 down, its shoulder would be
    // 0.002582 above the sketch's plane (FreeCAD's "Invalid drill point", FH:1922); 1.9
    // down, 0.097418 below it, taken. Under a counterbore 1 deep the shoulder must be below
    // 1: 2.8 down leaves it at 0.997418, refused; 2.9, 1.097418, taken.
    let tip = |depth: &str, head| {
        blind_refused(
            "h0000001",
            mm("6"),
            head,
            mm(depth),
            DrillPoint::Angle {
                angle: deg("118"),
                depth_to: DepthTo::Tip,
            },
        )
    };
    let refused = tip("1.8", HoleHead::None).unwrap();
    assert_eq!(refused.parameter, "extent.depth");
    assert_eq!(
        refused.message,
        "hole h0000001's drill point is 1.802582 mm tall (118° on a 6 mm hole), so with its tip 1.8 mm down its shoulder is 0.002582 mm above the sketch's plane: it must be below the sketch's plane, by more than 1e-7 mm"
    );
    assert_eq!(
        refused.cause.as_deref(),
        Some(
            "a drill point's height is the hole's radius over tan of half its angle: 3 / tan 59° = 1.802582 mm"
        )
    );
    assert_eq!(tip("1.9", HoleHead::None), None);
    let bore = || HoleHead::Counterbore {
        diameter: mm("8"),
        depth: mm("1"),
    };
    let refused = tip("2.8", bore()).unwrap();
    assert_eq!(refused.parameter, "extent.depth");
    assert!(
        refused.message.contains(
            "its shoulder is 0.997418 mm down: it must be below the counterbore's floor, 1 mm down"
        ),
        "{}",
        refused.message
    );
    assert_eq!(tip("2.9", bore()), None);
    // A counterbore as deep as the tip itself is the counterbore's refusal, not the point's.
    assert_eq!(
        tip(
            "3",
            HoleHead::Counterbore {
                diameter: mm("8"),
                depth: mm("3"),
            }
        )
        .unwrap()
        .parameter,
        "head.depth"
    );
}

#[test]
fn a_drill_point_whose_tip_is_past_a_kilometre_is_refused_at_its_angle() {
    // ⌀6, 1e-6° wide: its cone is 3 / tan 5e-7° ≈ 3.4e8 mm tall, past a kilometre.
    let refused = blind_refused(
        "h0000001",
        mm("6"),
        HoleHead::None,
        mm("10"),
        DrillPoint::Angle {
            angle: deg("0.000001"),
            depth_to: DepthTo::Shoulder,
        },
    )
    .unwrap();
    assert_eq!(refused.parameter, "extent.drill_point.angle");
    assert!(
        refused
            .message
            .contains("past the 1000000 mm (a kilometre) a hole may reach")
    );
}

#[test]
fn each_value_is_refused_alone_at_its_field_by_the_files_integers() {
    let blind = |depth: &str, angle: &str| HoleExtent::Blind {
        depth: mm(depth),
        drill_point: DrillPoint::Angle {
            angle: deg(angle),
            depth_to: DepthTo::Shoulder,
        },
        reversed: false,
    };
    let fields = |diameter: &str, head: HoleHead, extent: HoleExtent| -> Vec<&'static str> {
        values_refused("h0000001", mm(diameter), head, extent)
            .into_iter()
            .map(|r| r.parameter)
            .collect()
    };
    assert!(fields("6", HoleHead::None, blind("10", "118")).is_empty());
    // A kilometre is taken, a nanometre past it isn't; 0 isn't.
    assert!(fields("1000000", HoleHead::None, blind("1000000", "118")).is_empty());
    assert_eq!(
        fields("1000000.000001", HoleHead::None, blind("0", "118")),
        ["diameter", "extent.depth"]
    );
    // 180° and 0° aren't a cone's; 179.999999999 is.
    assert_eq!(
        fields("6", HoleHead::None, blind("10", "180")),
        ["extent.drill_point.angle"]
    );
    assert_eq!(
        fields("6", HoleHead::None, blind("10", "0")),
        ["extent.drill_point.angle"]
    );
    assert!(fields("6", HoleHead::None, blind("10", "179.999999999")).is_empty());
    // A head as wide as its hole, or a nanometre narrower, is refused; a nanometre wider is
    // taken (its floor is 0.5 nm, past OCCT's 0.1).
    let bore = |diameter: &str, depth: &str| HoleHead::Counterbore {
        diameter: mm(diameter),
        depth: mm(depth),
    };
    assert_eq!(
        fields(
            "6",
            bore("6", "0"),
            HoleExtent::ThroughAll { reversed: false }
        ),
        ["head.diameter", "head.depth"]
    );
    assert!(
        fields(
            "6",
            bore("6.000001", "1"),
            HoleExtent::ThroughAll { reversed: false }
        )
        .is_empty()
    );
    let sink = |diameter: &str, angle: &str| HoleHead::Countersink {
        diameter: mm(diameter),
        angle: deg(angle),
    };
    assert_eq!(
        fields(
            "6",
            sink("5.999999", "180"),
            HoleExtent::ThroughAll { reversed: false }
        ),
        ["head.diameter", "head.angle"]
    );
    let narrow = values_refused(
        "h0000001",
        mm("6"),
        sink("5.999999", "90"),
        HoleExtent::ThroughAll { reversed: false },
    );
    assert_eq!(
        narrow[0].message,
        "hole h0000001's countersink is 5.999999 mm across, narrower than the hole's 6 mm: a countersink is wider than its hole"
    );
}

#[test]
fn a_through_all_hole_is_drawn_to_its_length_or_refused_when_its_head_reaches_it() {
    let length = 2.02 * 1200.0_f64.sqrt();
    let bore = |depth: &str| HoleHead::Counterbore {
        diameter: mm("11"),
        depth: mm(depth),
    };
    let section = through("h0000001", mm("6.6"), bore("6.4"), length).unwrap();
    assert_eq!(section.points[4], (Role::Shoulder, [3.3, length]));
    let refused = through("h0000001", mm("6.6"), bore("100"), length).unwrap_err();
    assert_eq!(refused.parameter, "head.depth");
    assert_eq!(
        refused.message,
        format!(
            "hole h0000001's counterbore is 100 mm deep, deeper than the {} mm it goes through all of its base: the counterbore must end above the hole's shoulder",
            silico_protocol::format_number(libm::round(length * 1e6) / 1e6)
        )
    );
}

#[test]
fn a_through_all_length_past_a_kilometre_is_refused_naming_extent() {
    // A base 600 km on each side... a box 4e5 mm across each way: its diagonal 6.93e5, 2.02
    // times it 1.4e6, past a kilometre.
    let frame = silico_protocol::FaceFrame {
        origin: [0.0; 3],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, -1.0],
    };
    let error = through_faces(
        &id("h0000001"),
        &id("p0000001"),
        Some([[0.0; 3], [4e5, 4e5, 4e5]]),
        &[[0.0; 3], [0.0; 3]],
        frame,
        mm("6"),
        HoleHead::None,
    )
    .unwrap_err();
    assert_eq!(error.parameter(), Some("extent"));
    assert_eq!(error.feature(), Some("h0000001"));
    assert!(
        error
            .message()
            .starts_with("hole h0000001 goes through all of its base p0000001 and its points, 692820.323028 mm across"),
        "{}",
        error.message()
    );
    // Its points count in the box: a point 100 above a 10 mm cube's top makes the box 110
    // high, so the hole reaches past the cube's far side, as a pocket's profile counts.
    let faces = through_faces(
        &id("h0000001"),
        &id("p0000001"),
        Some([[0.0; 3], [10.0, 10.0, 10.0]]),
        &[[5.0, 5.0, 110.0], [5.0, 5.0, 110.0]],
        frame,
        mm("6"),
        HoleHead::None,
    )
    .unwrap();
    let want = 2.02 * (10.0_f64 * 10.0 + 10.0 * 10.0 + 110.0 * 110.0).sqrt();
    let deepest = faces
        .points()
        .map(|p| p[1])
        .fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(deepest, want);
}

#[test]
fn two_points_at_one_place_are_refused_in_the_designs_words() {
    let (a, b, c) = (
        ElementId::new("c0000001").unwrap(),
        ElementId::new("c0000002").unwrap(),
        ElementId::new("c0000003").unwrap(),
    );
    let error = coincident(
        &id("h0000001"),
        &id("s0000003"),
        &[
            (&a, [40.0, 20.0], [40.0, 20.0, 0.0]),
            (&b, [40.0, 20.0], [40.0, 20.0, 0.0]),
            (&c, [0.0, 0.0], [0.0, 0.0, 0.0]),
        ],
    )
    .unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sketch"));
    assert_eq!(
        error.message(),
        "hole h0000001's sketch s0000003 puts points c0000001 and c0000002 at one place, (40, 20), so two holes would be cut there"
    );
    assert_eq!(error.elements(), ["c0000001", "c0000002"]);
    assert_eq!(error.elements_total(), 2);
    assert_eq!(
        error.cause(),
        Some("the two points are 0 mm apart once the sketch is solved, within OCCT's 1e-7 mm")
    );
    assert_eq!(
        error.suggestion(),
        Some(
            "merge the points into one (silico fmt --merge-touching, or Coincident in the sketch), or move one of them"
        )
    );
    // 1e-7 apart is one place to OCCT; 2e-7 isn't. A pair after the first point is found
    // too, not only pairs with it.
    let near = |apart: f64| {
        coincident(
            &id("h0000001"),
            &id("s0000003"),
            &[
                (&c, [5.0, 0.0], [5.0, 0.0, 0.0]),
                (&a, [0.0, 0.0], [0.0, 0.0, 0.0]),
                (&b, [apart, 0.0], [apart, 0.0, 0.0]),
            ],
        )
    };
    assert_eq!(near(1e-7).unwrap().elements(), ["c0000001", "c0000002"]);
    assert!(near(2e-7).is_none());
}

#[test]
fn a_sketch_with_no_point_that_isnt_construction_is_refused_in_the_designs_words() {
    let sketch = |points: &str| -> Sketch {
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{{"id": "s0000004", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{points}], "lines": [], "circles": [], "arcs": [], "constraints": []}}]}}"#
        );
        match crate::document::read(text.as_bytes())
            .unwrap()
            .features
            .remove(0)
            .operation
        {
            crate::document::Operation::Sketch(sketch) => sketch,
            other => panic!("{other:?}"),
        }
    };
    let all = sketch(r#"{"id": "pa000001", "x": 0, "y": 0, "construction": true}"#);
    let refused = no_point("s0000004", &all).unwrap();
    assert_eq!(refused.parameter, "sketch");
    assert_eq!(
        refused.message,
        "sketch s0000004 has no point a hole goes at: a hole goes at each of its points that isn't construction, and all of its points are"
    );
    assert_eq!(
        refused.suggestion,
        "add a point to the sketch where the hole goes, or switch a point that's construction to a point that isn't"
    );
    assert!(
        no_point("s0000004", &sketch(""))
            .unwrap()
            .message
            .ends_with("and it has none")
    );
    // A point that isn't construction is a hole point; the points are taken in ID order,
    // whatever order the file lists them in.
    let two = sketch(
        r#"{"id": "pb000001", "x": 0, "y": 0, "construction": false}, {"id": "pa000001", "x": 1, "y": 0, "construction": false}, {"id": "pc000001", "x": 2, "y": 0, "construction": true}"#,
    );
    assert_eq!(no_point("s0000004", &two), None);
    assert_eq!(too_many_points("s0000004", &two), None);
    // The cap isn't the rebuild's, nor the lack of a point the gate's.
    assert_eq!(too_many_points("s0000004", &all), None);
    assert_eq!(too_many_points("s0000004", &sketch("")), None);
    let ids: Vec<&str> = hole_points(&two)
        .into_iter()
        .map(ElementId::as_str)
        .collect();
    assert_eq!(ids, ["pa000001", "pb000001"]);
}

#[test]
fn more_than_a_thousand_hole_points_are_refused() {
    let points = |n: usize| -> Sketch {
        let listed: Vec<String> = (0..n)
            .map(|i| format!(r#"{{"id": "p{i:07}", "x": {i}, "y": 0, "construction": false}}"#))
            .collect();
        let text = format!(
            r#"{{"silico": 1, "units": {{"length": "mm", "resolution": "1nm"}}, "features": [{{"id": "s0000004", "type": "sketch", "v": 1, "name": "S", "plane": "xy", "points": [{}], "lines": [], "circles": [], "arcs": [], "constraints": []}}]}}"#,
            listed.join(", ")
        );
        match crate::document::read(text.as_bytes())
            .unwrap()
            .features
            .remove(0)
            .operation
        {
            crate::document::Operation::Sketch(sketch) => sketch,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(too_many_points("s0000004", &points(1000)), None);
    assert_eq!(no_point("s0000004", &points(1001)), None);
    let refused = too_many_points("s0000004", &points(1001)).unwrap();
    assert_eq!(
        refused.message,
        "sketch s0000004 has 1001 points a hole goes at, past the 1000 holes one hole feature cuts"
    );
}

#[test]
fn the_warnings_words_name_one_hole_or_several_points() {
    let points = ["e0000005", "e0000006", "e0000007"].map(|p| ElementId::new(p).unwrap());
    assert_eq!(
        changed_nothing_message(&id("h0000001"), &id("s0000003"), &[&points[0]], &[]),
        "hole h0000001: the hole at point e0000005 of sketch s0000003 removes nothing (no face of it is in the result)"
    );
    assert_eq!(
        changed_nothing_message(
            &id("h0000001"),
            &id("s0000003"),
            &points.iter().collect::<Vec<_>>(),
            &[]
        ),
        "hole h0000001: the holes at points e0000005, e0000006, and e0000007 of sketch s0000003 remove nothing (no face of theirs is in the result)"
    );
}

#[test]
fn a_cone_so_slender_occt_would_build_a_cylinder_is_refused_at_its_angle() {
    // OCCT turns a line whose length is within 1e-7 of its length along the axis into a
    // cylinder (`GeomAdaptor_SurfaceOfRevolution`). A ⌀0.002 drill point at 0.01°: its side
    // is 0.001/sin 0.005° long and 0.001/tan 0.005° along the hole, apart by 0.001 · tan
    // 0.0025° = 4.4e-8 (break-it's needle, built as a cylinder): refused. At 1° they're
    // 8.7e-6 apart: taken.
    let needle = |angle: &str| {
        blind_refused(
            "h0000001",
            mm("0.002"),
            HoleHead::None,
            mm("1"),
            DrillPoint::Angle {
                angle: deg(angle),
                depth_to: DepthTo::Shoulder,
            },
        )
    };
    let refused = needle("0.01").unwrap();
    assert_eq!(refused.parameter, "extent.drill_point.angle");
    assert_eq!(
        refused.message,
        "hole h0000001's drill point, 0.01° on a 0.002 mm hole, is too slender for OCCT to build as a cone"
    );
    assert_eq!(needle("1"), None);
    // A countersink a micron wider than its ⌀6 hole at 0.0000229°: its cone 5 mm deep and
    // 1e-6 across, its side within 1e-13 of its depth: refused at its angle, blind or
    // through all.
    let sink = HoleHead::Countersink {
        diameter: mm("6.000002"),
        angle: deg("0.0000229"),
    };
    let blind = blind_refused("h0000001", mm("6"), sink, mm("10"), DrillPoint::Flat).unwrap();
    assert_eq!(blind.parameter, "head.angle");
    assert_eq!(
        blind.message,
        "hole h0000001's countersink, 6.000002 mm across at 0.0000229°, is too slender for OCCT to build as a cone"
    );
    assert_eq!(
        through("h0000001", mm("6"), sink, 20.0)
            .unwrap_err()
            .parameter,
        "head.angle"
    );
}

#[test]
fn a_through_all_section_the_faces_request_would_refuse_is_refused_in_a_holes_words() {
    // Break-it's: ⌀1 nm under a ⌀100 nm countersink at 179.999°, through 3.5e-6 mm: a
    // section enclosing almost no area, which the faces request refuses; refused here first,
    // at `diameter`, in the hole's words.
    let refused = through(
        "h0000001",
        Length::from_nm(1),
        HoleHead::Countersink {
            diameter: Length::from_nm(100),
            angle: Angle::from_ndeg(179_999_000_000),
        },
        3.5e-6,
    )
    .unwrap_err();
    assert_eq!(refused.parameter, "diameter");
    assert!(
        refused
            .message
            .starts_with("the hole's profile can't be built from its values: "),
        "{}",
        refused.message
    );
}

#[test]
fn a_drill_point_to_the_tip_whose_shoulder_is_within_1e7_of_the_plane_is_the_drill_points_refusal()
{
    // ⌀6 at 90.000000955°: the cone is 3 / tan 45.0000004775° = 2.99999995 tall, by hand
    // (tan(45° + ε) = 1 + 2ε). To the tip 3 down, its shoulder is 5e-8 below the plane,
    // within 1e-7: refused, at extent.depth, not by the catch-all; 3.000001 down, 1.05e-6
    // below: taken.
    let tip = |depth: &str| {
        blind_refused(
            "h0000001",
            mm("6"),
            HoleHead::None,
            mm(depth),
            DrillPoint::Angle {
                angle: deg("90.000000955"),
                depth_to: DepthTo::Tip,
            },
        )
    };
    let h = 3.0 / libm::tan(silico_protocol::radians(90.000000955) / 2.0);
    assert!((3.0 - h - 5e-8).abs() < 1e-10, "{h}");
    let refused = tip("3").unwrap();
    assert_eq!(refused.parameter, "extent.depth");
    assert!(
        refused
            .message
            .starts_with("hole h0000001's drill point is 3 mm tall (90.000000955° on a 6 mm hole)"),
        "{}",
        refused.message
    );
    assert_eq!(tip("3.000001"), None);
}

#[test]
fn a_drill_point_to_the_tip_whose_shoulder_is_in_a_countersinks_cone_is_refused() {
    // ⌀6 under a ⌀12 90° countersink: the cone meets the wall (12/2 − 6/2) / tan 45° = 3 mm
    // down (FH:1861–1868). The 118° drill point is 3 / tan 59° = 3 / 1.66427948235 =
    // 1.80258185708 mm tall. To the tip 4 down, its shoulder is 2.197418 down, inside the
    // countersink's cone: refused (FH:1922). 5 down, 3.197418: taken. Depths are whole
    // nanometres: 4.802581 down leaves the shoulder 8.6e-7 above the cone's bottom, refused;
    // 4.802582, 1.43e-7 below it, past the 1e-7 the shoulder must clear, taken.
    let tip = |depth: &str, angle: &str| {
        blind_refused(
            "h0000001",
            mm("6"),
            HoleHead::Countersink {
                diameter: mm("12"),
                angle: deg(angle),
            },
            mm(depth),
            DrillPoint::Angle {
                angle: deg("118"),
                depth_to: DepthTo::Tip,
            },
        )
    };
    let refused = tip("4", "90").expect("a shoulder inside the countersink's cone is refused");
    assert_eq!(refused.parameter, "extent.depth");
    assert_eq!(
        refused.message,
        "hole h0000001's drill point is 1.802582 mm tall (118° on a 6 mm hole), so with its tip 4 mm down its shoulder is 2.197418 mm down: it must be below the countersink, 3 mm down, by more than 1e-7 mm"
    );
    assert_eq!(tip("5", "90"), None);
    let refused = tip("4.802581", "90").expect("a shoulder just above the cone's bottom");
    assert_eq!(refused.parameter, "extent.depth");
    assert!(
        refused
            .message
            .ends_with("it must be below the countersink, 3 mm down, by more than 1e-7 mm"),
        "{}",
        refused.message
    );
    assert_eq!(tip("4.802582", "90"), None);
    // Within 1e-7 below it: a countersink of 89.999998225°, 1.775e-6° under 90, half of it
    // 1.549e-8 rad under 45°, so its tan is 1 − 3.098e-8 (tan(45° − ε) = 1 − 2ε) and its
    // cone 3 / (1 − 3.098e-8) = 3.0000000929 deep. With the tip 4.802582 down, the shoulder,
    // 3.0000001429 down, is 5.0e-8 below the cone: refused; 4.802583 down, 1.05e-6: taken.
    let refused = tip("4.802582", "89.999998225").expect("a shoulder within 1e-7 of the cone");
    assert_eq!(refused.parameter, "extent.depth");
    assert!(
        refused.message.contains("it must be below the countersink"),
        "{}",
        refused.message
    );
    assert_eq!(tip("4.802583", "89.999998225"), None);
}

#[test]
fn the_warning_names_ten_points_and_counts_the_rest() {
    let points: Vec<ElementId> = (1..=12)
        .map(|i| ElementId::new(&format!("e{i:07}")).unwrap())
        .collect();
    let listed: Vec<&ElementId> = points.iter().collect();
    assert_eq!(
        changed_nothing_message(&id("h0000001"), &id("s0000003"), &listed, &[]),
        "hole h0000001: the holes at points e0000001, e0000002, e0000003, e0000004, e0000005, e0000006, e0000007, e0000008, e0000009, e0000010, and 2 more of sketch s0000003 remove nothing (no face of theirs is in the result)"
    );
}

#[test]
fn a_first_point_past_a_kilometre_of_the_origin_or_a_far_point_along_z_is_refused() {
    // `too_far`'s two branches by hand: a first point 1.2 km out on z, where its revolution's
    // axis can't be (reachable from a face sketch's frame); and a point 1.2 km from the first
    // along z.
    let (a, b) = (
        ElementId::new("pa000001").unwrap(),
        ElementId::new("pa000002").unwrap(),
    );
    let error = too_far(
        &id("h0000001"),
        &id("s0000002"),
        &[(&a, [0.0, 0.0], [0.0, 0.0, 1.2e6])],
    )
    .unwrap();
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.feature(), Some("h0000001"));
    assert_eq!(error.parameter(), Some("sketch"));
    assert_eq!(error.elements(), ["pa000001"]);
    assert_eq!(
        error.message(),
        "hole h0000001's first point, pa000001 of sketch s0000002, is 1200000 mm from the model's origin along z, past the 1000000 mm (a kilometre) a hole's axis may be"
    );
    let error = too_far(
        &id("h0000001"),
        &id("s0000002"),
        &[
            (&a, [0.0, 0.0], [0.0, 0.0, -6e5]),
            (&b, [0.0, 0.0], [0.0, 0.0, 6e5]),
        ],
    )
    .unwrap();
    assert!(
        error
            .message()
            .contains("1200000 mm from its first point, pa000001, along z")
    );
    assert_eq!(
        too_far(
            &id("h0000001"),
            &id("s0000002"),
            &[
                (&a, [0.0, 0.0], [0.0; 3]),
                (&b, [0.0, 0.0], [0.0, 0.0, 1e6])
            ],
        ),
        None
    );
}

#[test]
fn the_warnings_words_say_a_hole_that_landed_on_an_earlier_one_after_any_that_missed() {
    // M6.0 section 4.3's rule (Fable, 2026-12-03): a hole each of whose faces in the result
    // is also the base's or an earlier hole's removes nothing too, in words of its own,
    // after a clause for those that missed.
    let points = ["e0000005", "e0000006", "e0000007"].map(|p| ElementId::new(p).unwrap());
    assert_eq!(
        changed_nothing_message(&id("h0000001"), &id("s0000003"), &[], &[&points[1]]),
        "hole h0000001: the hole at point e0000006 of sketch s0000003 removes nothing (each of its faces in the result is also the base's or an earlier hole's)"
    );
    assert_eq!(
        changed_nothing_message(
            &id("h0000001"),
            &id("s0000003"),
            &[&points[0]],
            &[&points[1], &points[2]]
        ),
        "hole h0000001: the hole at point e0000005 of sketch s0000003 removes nothing (no face of it is in the result); the holes at points e0000006 and e0000007 of sketch s0000003 remove nothing (each face of theirs in the result is also the base's or an earlier hole's)"
    );
}

#[test]
fn a_heads_diameter_of_a_kilometre_is_taken_and_a_nanometre_more_is_refused() {
    // Section 7.1: every length a hole holds is at most a kilometre. A counterbore exactly
    // 1000000 mm across on a ⌀6 hole is wider than its hole and within the bound: taken. A
    // nanometre more is refused at its diameter, in the bound's words.
    let bore = |across: &str| HoleHead::Counterbore {
        diameter: mm(across),
        depth: mm("1"),
    };
    let through = HoleExtent::ThroughAll { reversed: false };
    let taken = values_refused("h0000001", mm("6"), bore("1000000"), through);
    assert!(taken.is_empty(), "{taken:?}");
    let refused = values_refused("h0000001", mm("6"), bore("1000000.000001"), through);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].parameter, "head.diameter");
    assert_eq!(
        refused[0].message,
        "hole head.diameter must be at most 1000000 mm (a kilometre), got 1000000.000001"
    );
}

#[test]
fn a_drill_points_shoulder_exactly_at_the_sketchs_plane_is_said_to_be_at_it() {
    // Section 7.5: a drill point to the tip whose shoulder is within 1e-7 mm of the sketch's
    // plane, or above it, is refused. ⌀482000.005457 at 30°: its cone is 241000.0027285 /
    // tan 15° = 899424.254807 mm tall (by hand, to 5e-11), so with its tip 899424.254807
    // down its shoulder is at the plane itself, neither down nor above it. In f64 the two are
    // the same number (checked first), which is the boundary between "down" and "above".
    let diameter = mm("482000.005457");
    let angle = deg("30");
    let depth = mm("899424.254807");
    let h = diameter.mm() / 2.0 / libm::tan(silico_protocol::radians(30.0) / 2.0);
    assert_eq!(
        depth.mm(),
        h,
        "the case's cone is no longer its depth in f64"
    );
    let refused = blind_refused(
        "h0000001",
        diameter,
        HoleHead::None,
        depth,
        DrillPoint::Angle {
            angle,
            depth_to: DepthTo::Tip,
        },
    )
    .unwrap();
    assert_eq!(refused.parameter, "extent.depth");
    assert_eq!(
        refused.message,
        "hole h0000001's drill point is 899424.254807 mm tall (30° on a 482000.005457 mm hole), so with its tip 899424.254807 mm down its shoulder is at the sketch's plane: it must be below the sketch's plane, by more than 1e-7 mm"
    );
}

#[test]
fn a_through_all_countersink_ending_exactly_1e7_above_the_length_is_refused_as_within_it() {
    // Section 7.5: a head within 1e-7 mm of the hole's end, or past it, is refused. A
    // countersink a nanometre wider than its ⌀6 hole at 118°: its cone is 0.0000005 / tan 59°
    // ≈ 3.004e-7 deep (by hand). Through all of a length exactly 1e-7 more than that (the
    // sum is exact in f64 here: the cone's depth lies in [2^-22, 2^-21), where 1e-7 is a
    // whole number of its units, checked first), it ends 1e-7 above the hole's end: within
    // OCCT's tolerance, so refused at its diameter, never drawn.
    let sink = HoleHead::Countersink {
        diameter: mm("6.000001"),
        angle: deg("118"),
    };
    let cone = (6.000001 / 2.0 - 3.0) / libm::tan(silico_protocol::radians(118.0) / 2.0);
    assert!((cone - 3.004e-7).abs() < 1e-10, "{cone}");
    let length = cone + LENGTH_TOLERANCE;
    assert_eq!(length - cone, LENGTH_TOLERANCE, "not 1e-7 apart in f64");
    let refused = through("h0000001", mm("6"), sink, length).unwrap_err();
    assert_eq!(refused.parameter, "head.diameter");
    assert!(
        refused
            .message
            .starts_with("hole h0000001's countersink, 6.000001 mm across at 118°, meets the hole's wall 0 mm down, within 1e-7 mm of the "),
        "{}",
        refused.message
    );
}

#[test]
fn a_through_all_countersink_meeting_the_wall_at_the_holes_end_is_said_to_meet_it_there() {
    // Section 7.5's countersink, ⌀12 × 90° on a ⌀9 hole: its cone meets the wall (12 − 9) / 2
    // / tan 45° = 1.5 down. Through all of exactly that length (as f64 works the cone), it
    // meets the wall at the hole's end, neither below it nor short of it.
    let sink = HoleHead::Countersink {
        diameter: mm("12"),
        angle: deg("90"),
    };
    let cone = (12.0 / 2.0 - 4.5) / libm::tan(silico_protocol::radians(90.0) / 2.0);
    assert!((cone - 1.5).abs() < 1e-12, "{cone}");
    let refused = through("h0000001", mm("9"), sink, cone).unwrap_err();
    assert_eq!(refused.parameter, "head.diameter");
    assert_eq!(
        refused.message,
        "hole h0000001's countersink, 12 mm across at 90°, meets the hole's wall 1.5 mm down, at the 1.5 mm it goes through all of its base"
    );
}

#[test]
fn a_drill_point_to_the_shoulder_is_refused_only_past_a_kilometre() {
    // Section 7.5: a drill point to the shoulder whose tip is past a kilometre down. ⌀6,
    // 118°, 600 m deep: its tip is 600001.802582 down, well within a kilometre: taken.
    let shoulder = |diameter: &str, depth: &str| {
        blind_refused(
            "h0000001",
            mm(diameter),
            HoleHead::None,
            mm(depth),
            DrillPoint::Angle {
                angle: deg("118"),
                depth_to: DepthTo::Shoulder,
            },
        )
    };
    assert_eq!(shoulder("6", "600000"), None);
    // ⌀6.016367 at 118°: its cone is 3.0081835 / tan 59° = 1.807498999958 tall (by hand), so
    // 999998.192501 deep its tip is 4.2e-11 short of a kilometre, which f64 adds up to
    // exactly 1000000 (checked first): a tip at a kilometre, not past it, is taken.
    let h = 6.016367 / 2.0 / tan59();
    assert!((h - 1.807498999958).abs() < 1e-11, "{h}");
    assert_eq!(
        999998.192501 + h,
        MAX_LENGTH,
        "the case's tip isn't 1e6 in f64"
    );
    assert_eq!(shoulder("6.016367", "999998.192501"), None);
    // A nanometre deeper is past it.
    assert_eq!(
        shoulder("6.016367", "999998.192502").unwrap().parameter,
        "extent.drill_point.angle"
    );
}

#[test]
fn a_cone_is_slender_by_its_own_side_against_its_own_length_along_the_hole() {
    // Section 7.5's last row. A drill point's side, of a hole of radius r at angle A, is
    // r / sin(A/2) long and r / tan(A/2) along the hole: apart by r · tan(A/4) (by hand), its
    // own cone's, whatever the hole's depth or its other curves.
    let shoulder = |diameter: &str, angle: &str, depth: &str| {
        blind_refused(
            "h0000001",
            mm(diameter),
            HoleHead::None,
            mm(depth),
            DrillPoint::Angle {
                angle: deg(angle),
                depth_to: DepthTo::Shoulder,
            },
        )
    };
    // ⌀0.002 at 1°, 10 deep: 0.001 · tan 0.25° = 4.4e-6 apart, past 1e-7: a cone, taken
    // (the depth below its shoulder isn't its cone's).
    assert!((0.001 * libm::tan(silico_protocol::radians(0.25)) - 4.3634e-6).abs() < 1e-9);
    assert_eq!(shoulder("0.002", "1", "10"), None);
    // ⌀2 at 30°, 10 deep: 1 · tan 7.5° = 0.13 apart: taken.
    assert_eq!(shoulder("2", "30", "10"), None);
    // ⌀0.0002 at 0.1°, 1 deep: 0.0001 · tan 0.025° = 4.4e-8 apart, within 1e-7: a needle
    // OCCT would build as a cylinder, refused at its angle.
    assert!((0.0001 * libm::tan(silico_protocol::radians(0.025)) - 4.3633e-8).abs() < 1e-11);
    let refused = shoulder("0.0002", "0.1", "1").unwrap();
    assert_eq!(refused.parameter, "extent.drill_point.angle");
    assert_eq!(
        refused.message,
        "hole h0000001's drill point, 0.1° on a 0.0002 mm hole, is too slender for OCCT to build as a cone"
    );
}

#[test]
fn a_through_all_length_past_a_kilometre_says_the_length_it_would_be() {
    // A base 4e5 mm on each side: 4e5 · √3 = 692820.323028 across, and through all of it
    // 2.02 times that, 1399497.052516 (by hand), which the refusal says.
    let frame = silico_protocol::FaceFrame {
        origin: [0.0; 3],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, -1.0],
    };
    let error = through_faces(
        &id("h0000001"),
        &id("p0000001"),
        Some([[0.0; 3], [4e5, 4e5, 4e5]]),
        &[[0.0; 3], [0.0; 3]],
        frame,
        mm("6"),
        HoleHead::None,
    )
    .unwrap_err();
    assert_eq!(
        error.message(),
        "hole h0000001 goes through all of its base p0000001 and its points, 692820.323028 mm across, which is 1399497.052516 mm: a hole may go at most 1000000 mm (a kilometre)"
    );
}

#[test]
fn two_points_at_one_place_a_hair_below_zero_are_placed_at_0_not_minus_0() {
    // A place to the nanometre: (−1e-8, −2e-8) is (0, 0), written as the file writes 0,
    // never "-0".
    let (a, b) = (
        ElementId::new("c0000001").unwrap(),
        ElementId::new("c0000002").unwrap(),
    );
    let error = coincident(
        &id("h0000001"),
        &id("s0000003"),
        &[
            (&a, [-1e-8, -2e-8], [-1e-8, -2e-8, 0.0]),
            (&b, [0.0, 0.0], [0.0, 0.0, 0.0]),
        ],
    )
    .unwrap();
    assert_eq!(
        error.message(),
        "hole h0000001's sketch s0000003 puts points c0000001 and c0000002 at one place, (0, 0), so two holes would be cut there"
    );
}
