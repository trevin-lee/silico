//! M6.12 on the fake kernel: what a hole's rebuild sends (docs/ports/hole.md, sections 7.3
//! and 7.4), each value by hand from the document's numbers: its section on the frame at its
//! first point, the revolution of it a whole turn, and one copies request with the tool, a
//! translation for each other point; which edits rebuild which steps (the keys); and the
//! rebuild's refusals (7.5). The geometry is the real kernel's (silico-kernel's
//! `hole_documents.rs`); the fake builds symbols, so only requests and outcomes are read.

use std::f64::consts::PI;
use std::time::Duration;

use silico_core::ErrorCode;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{Op, Placement};
use silico_core::recompute::FeatureOutcome;
use silico_protocol::{CopiesOp, Curve, FaceFrame, Rigid, SketchPlane};

use super::fake_named::{engine, published};
use super::holes::{NONE, at, counterbore, flat, hole, plate, pointed, points, through};
use super::pattern_docs::{failure, map, names, of, polar, with};
use super::sweeps::{box_at, pad, rectangle};

/// The plate, and hole `h0000001` ⌀6 through it at `at`'s points on xy.
fn plate_holes(points: &[[f64; 2]], extent: &str) -> Vec<String> {
    with(
        plate(),
        &[
            at("s0000002", "xy", points),
            hole("h0000001", "p0000001", "s0000002", "6", NONE, extent),
        ],
    )
}

/// Every copies request sent, in order: its boolean, placements, and whether it cut its
/// tool too.
fn cuts(kernel: &FakeKernel) -> Vec<(CopiesOp, Vec<Placement>, bool)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Copies {
                op,
                placements,
                with_tool,
                ..
            } => Some((op, placements, with_tool)),
            _ => None,
        })
        .collect()
}

/// Every faces request's regions whose plane is a frame (a hole's: a sketch's are on xy).
fn hole_faces(kernel: &FakeKernel) -> Vec<(FaceFrame, Vec<Curve>)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::MakeFaces(regions) => match regions.plane {
                SketchPlane::Face(frame) => Some((frame, regions.regions.first()?.outer.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Every revolution sent: its axis's point and direction, its start, and its angle.
fn turns(kernel: &FakeKernel) -> Vec<([f64; 3], [f64; 3], f64, f64)> {
    kernel
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Revolution {
                axis, start, angle, ..
            } => Some((axis.origin, axis.direction, start, angle)),
            _ => None,
        })
        .collect()
}

fn line(start: [f64; 2], end: [f64; 2]) -> Curve {
    Curve::Line { start, end }
}

#[test]
fn a_hole_of_one_point_is_its_section_turned_and_cut_with_its_tool_and_no_copy() {
    // Decision 6: one copies request, its tool cut too, no placement. The section is the
    // flat ⌀6, 10 deep, on the frame at (5, 5, 0): its x the sketch's, +X; its y the hole's
    // direction, against xy's normal, −Z. Turned a whole turn about that y through (5, 5, 0).
    let engine = engine();
    let model = published(&engine, &plate_holes(&[[5.0, 5.0]], &flat("10", false)));
    assert!(matches!(
        model.outcome(&super::sweeps::id("h0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
    let kernel = engine.kernel();
    assert_eq!(cuts(kernel), [(CopiesOp::Cut, Vec::new(), true)]);
    let frame = FaceFrame {
        origin: [5.0, 5.0, 0.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, -1.0],
    };
    assert_eq!(
        hole_faces(kernel),
        [(
            frame,
            vec![
                line([0.0, 0.0], [3.0, 0.0]),
                line([3.0, 0.0], [3.0, 10.0]),
                line([3.0, 10.0], [0.0, 10.0]),
                line([0.0, 10.0], [0.0, 0.0]),
            ]
        )]
    );
    assert_eq!(
        turns(kernel),
        [([5.0, 5.0, 0.0], [0.0, 0.0, -1.0], 0.0, 360.0 * (PI / 180.0))]
    );
}

#[test]
fn each_other_point_is_a_copy_moved_from_the_first_in_id_order() {
    // Four points at (±10, ±10), listed out of ID order: taken in ID order, pa000001 the
    // tool's, each other a translation from it, by hand: (20, 0), (20, 20), (0, 20).
    let sketch = points(
        "s0000002",
        "xy",
        &[
            ("pa000003", [10.0, 10.0], false),
            ("pa000001", [-10.0, -10.0], false),
            ("pa000004", [-10.0, 10.0], false),
            ("pa000002", [10.0, -10.0], false),
        ],
    );
    let engine = engine();
    published(
        &engine,
        &with(
            plate(),
            &[
                sketch,
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through(false),
                ),
            ],
        ),
    );
    let moved = |offset| Placement::Translation { offset };
    assert_eq!(
        cuts(engine.kernel()),
        [(
            CopiesOp::Cut,
            vec![
                moved([20.0, 0.0, 0.0]),
                moved([20.0, 20.0, 0.0]),
                moved([0.0, 20.0, 0.0])
            ],
            true
        )]
    );
    assert_eq!(turns(engine.kernel())[0].0, [-10.0, -10.0, 0.0]);
}

#[test]
fn a_point_thats_construction_is_no_hole() {
    // Decision 2: three points, the middle one construction: two holes, at the others.
    let engine = engine();
    published(
        &engine,
        &with(
            plate(),
            &[
                points(
                    "s0000002",
                    "xy",
                    &[
                        ("pa000001", [-10.0, 0.0], false),
                        ("pa000002", [0.0, 0.0], true),
                        ("pa000003", [10.0, 0.0], false),
                    ],
                ),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through(false),
                ),
            ],
        ),
    );
    assert_eq!(
        cuts(engine.kernel()),
        [(
            CopiesOp::Cut,
            vec![Placement::Translation {
                offset: [20.0, 0.0, 0.0]
            }],
            true
        )]
    );
}

#[test]
fn a_reversed_hole_goes_along_the_sketchs_normal_and_a_drill_point_hangs_below_it() {
    // Reversed: y is +Z. To the shoulder at 118°, ⌀6 10 deep: the apex 10 + 3/tan 59° down.
    let engine = engine();
    published(
        &engine,
        &with(
            vec![
                rectangle("s0000001", "xy", [0.0, 0.0], 10.0, 10.0),
                pad("p0000001", None, "s0000001", &super::pattern_docs::up("20")),
            ],
            &[
                at("s0000002", "xy", &[[5.0, 5.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &pointed("10", "118", "shoulder", true),
                ),
            ],
        ),
    );
    let apex = 10.0 + 3.0 / libm::tan(59.0 * (PI / 180.0));
    let [(frame, curves)] = hole_faces(engine.kernel()).try_into().unwrap();
    assert_eq!(frame.y, [0.0, 0.0, 1.0]);
    assert_eq!(
        curves,
        [
            line([0.0, 0.0], [3.0, 0.0]),
            line([3.0, 0.0], [3.0, 10.0]),
            line([3.0, 10.0], [0.0, apex]),
            line([0.0, apex], [0.0, 0.0]),
        ]
    );
}

/// How many of each request the kernel was sent from `from` on: faces on a frame,
/// revolutions, and copies.
fn sent_since(kernel: &FakeKernel, from: usize) -> [usize; 3] {
    let calls = kernel.calls();
    let mut counts = [0; 3];
    for call in calls.get(from..).unwrap_or_default() {
        match &call.op {
            Op::MakeFaces(regions) if matches!(regions.plane, SketchPlane::Face(_)) => {
                counts[0] += 1;
            }
            Op::Revolution { .. } => counts[1] += 1,
            Op::Copies { .. } => counts[2] += 1,
            _ => {}
        }
    }
    counts
}

#[test]
fn moving_another_point_cuts_again_but_moving_the_first_draws_the_tool_again() {
    // Section 7.4's keys: the faces and their revolution keyed by the section and its frame
    // (the first point), the cut by the tool and the moves.
    let engine = engine();
    let two = |first: [f64; 2], second: [f64; 2]| plate_holes(&[first, second], &flat("5", false));
    published(&engine, &two([0.0, 0.0], [10.0, 0.0]));
    let kernel = engine.kernel();
    let before = kernel.calls().len();
    published(&engine, &two([0.0, 0.0], [12.0, 0.0]));
    assert_eq!(sent_since(kernel, before), [0, 0, 1]);
    let before = kernel.calls().len();
    published(&engine, &two([1.0, 0.0], [12.0, 0.0]));
    assert_eq!(sent_since(kernel, before), [1, 1, 1]);
}

#[test]
fn a_through_all_holes_point_moved_inside_its_points_box_cuts_again_alone() {
    // Through all, the section's length is the box round the base and the points': a point
    // moved inside the points' box leaves it, and the tool, as they were; one moved out of
    // it draws the section again.
    let engine = engine();
    let three = |third: [f64; 2]| plate_holes(&[[0.0, 0.0], [10.0, 10.0], third], &through(false));
    published(&engine, &three([5.0, 5.0]));
    let kernel = engine.kernel();
    let before = kernel.calls().len();
    published(&engine, &three([5.0, 4.0]));
    assert_eq!(sent_since(kernel, before), [0, 0, 1]);
    let before = kernel.calls().len();
    published(&engine, &three([5.0, 11.0]));
    assert_eq!(sent_since(kernel, before), [1, 1, 1]);
}

#[test]
fn a_points_id_changed_renames_its_holes_elements_and_builds_nothing_again() {
    // Its naming key holds every hole point's ID; its steps' keys none: the same solid,
    // named for the new point, the fake asked nothing more.
    let engine = engine();
    let named = |second: &str| {
        with(
            plate(),
            &[
                points(
                    "s0000002",
                    "xy",
                    &[
                        ("pa000001", [0.0, 0.0], false),
                        (second, [10.0, 0.0], false),
                    ],
                ),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &through(false),
                ),
            ],
        )
    };
    let model = published(&engine, &named("pa000002"));
    let first: Vec<String> = names(&map(&model, "h0000001"))
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    assert!(
        first
            .iter()
            .any(|n| n.contains("s0000002.sketch.Vertex.pa000002"))
    );
    let before = engine.kernel().calls().len();
    let model = published(&engine, &named("pb000002"));
    assert_eq!(sent_since(engine.kernel(), before), [0, 0, 0]);
    let renamed: Vec<String> = names(&map(&model, "h0000001"))
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    // (The plate's rectangle has a pa000002 of its own, in sketch s0000001.)
    assert!(
        !renamed
            .iter()
            .any(|n| n.contains("s0000002.sketch.Vertex.pa000002"))
    );
    assert_eq!(
        renamed,
        first
            .iter()
            .map(|n| n.replace(
                "s0000002.sketch.Vertex.pa000002",
                "s0000002.sketch.Vertex.pb000002"
            ))
            .collect::<Vec<_>>()
    );
}

#[test]
fn two_points_at_one_place_are_refused_at_the_rebuild_naming_both() {
    // Section 7.2: two points at one place once solved (the fake solves as stored) would cut
    // one hole twice: refused before any request, naming both, in ID order.
    let engine = engine();
    let model = published(
        &engine,
        &with(
            plate(),
            &[
                points(
                    "s0000003",
                    "xy",
                    &[
                        ("c0000002", [10.0, 15.0], false),
                        ("c0000001", [10.0, 15.0], false),
                        ("c0000003", [0.0, 0.0], false),
                    ],
                ),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000003",
                    "6",
                    NONE,
                    &through(false),
                ),
            ],
        ),
    );
    let error = failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sketch"));
    assert_eq!(error.elements(), ["c0000001", "c0000002"]);
    assert_eq!(
        error.message(),
        "hole h0000001's sketch s0000003 puts points c0000001 and c0000002 at one place, (10, 15), so two holes would be cut there"
    );
    assert!(cuts(engine.kernel()).is_empty());
}

#[test]
fn a_sketch_with_no_hole_point_or_none_fails_the_hole_at_the_rebuild_in_the_designs_words() {
    // Fable's ruling FQ1b (section 7.5): the gate takes it; the rebuild refuses the hole,
    // `invalid_input` at `sketch`, in the design's words, before any request; its base
    // builds; a pattern of the hole is blocked on it.
    for (sketch, all) in [
        (
            points(
                "s0000003",
                "xy",
                &[
                    ("pa000001", [5.0, 5.0], true),
                    ("pa000002", [-5.0, 5.0], true),
                ],
            ),
            "and all of its points are",
        ),
        (points("s0000003", "xy", &[]), "and it has none"),
    ] {
        let engine = engine();
        let model = published(
            &engine,
            &with(
                plate(),
                &[
                    sketch,
                    hole(
                        "h0000001",
                        "p0000001",
                        "s0000003",
                        "6",
                        NONE,
                        &through(false),
                    ),
                    polar("t0000001", "h0000001", &of("h0000001"), "z", "360", 4),
                ],
            ),
        );
        let error = failure(&model, "h0000001");
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        assert_eq!(error.feature(), Some("h0000001"), "{error:?}");
        assert_eq!(error.parameter(), Some("sketch"), "{error:?}");
        assert!(error.elements().is_empty(), "{error:?}");
        assert_eq!(
            error.message(),
            format!(
                "sketch s0000003 has no point a hole goes at: a hole goes at each of its points that isn't construction, {all}"
            )
        );
        assert_eq!(
            error.suggestion(),
            Some(
                "add a point to the sketch where the hole goes, or switch a point that's construction to a point that isn't"
            )
        );
        assert!(cuts(engine.kernel()).is_empty());
        assert!(matches!(
            model.outcome(&super::sweeps::id("p0000001")),
            Some(FeatureOutcome::Built { .. })
        ));
        match model.outcome(&super::sweeps::id("t0000001")) {
            Some(FeatureOutcome::Blocked { on }) => {
                assert_eq!(on, &super::sweeps::id("h0000001"));
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn a_through_all_hole_goes_through_the_box_round_its_base_and_its_points() {
    // A box 40 × 40 × 10 from (−20, −20, −10): through all of it, and of a point 30 above
    // its top, is 2.02 times the diagonal of the box from (−20, −20, −10) to (20, 20, 30).
    let engine = engine();
    published(
        &engine,
        &[
            box_at("k0000001", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
            points("s0000002", "xy", &[("pa000001", [0.0, 0.0], false)]),
            hole(
                "h0000001",
                "k0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    );
    let [(_, curves)] = hole_faces(engine.kernel()).try_into().unwrap();
    // The point is on xy, at z 0, inside the box: the box's own diagonal.
    let length = 2.02 * (40.0_f64 * 40.0 + 40.0 * 40.0 + 10.0 * 10.0).sqrt();
    assert_eq!(curves[1], line([3.0, 0.0], [3.0, length]));
    let engine = self::engine();
    published(
        &engine,
        &[
            box_at("k0000001", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
            points("s0000002", "xz", &[("pa000001", [0.0, 30.0], false)]),
            hole(
                "h0000001",
                "k0000001",
                "s0000002",
                "6",
                NONE,
                &through(true),
            ),
        ],
    );
    let [(_, curves)] = hole_faces(engine.kernel()).try_into().unwrap();
    let length = 2.02 * (40.0_f64 * 40.0 + 40.0 * 40.0 + 40.0 * 40.0).sqrt();
    assert_eq!(curves[1], line([3.0, 0.0], [3.0, length]));
}

#[test]
fn a_through_all_hole_past_a_kilometre_or_its_head_through_all_of_it_is_refused() {
    // Section 7.5's rebuild rows. A box a kilometre on each side: through all of it is
    // 2.02 · √3 km, past a kilometre: `extent`. A box 4 × 4 × 1: through all of it is
    // 2.02 · √33 = 11.6 mm, and a counterbore 20 deep reaches past it: `head.depth`.
    let model = published(
        &engine(),
        &[
            box_at("k0000001", [0.0, 0.0, -1e6], 1e6, 1e6, 1e6),
            points("s0000002", "xy", &[("pa000001", [5.0, 5.0], false)]),
            hole(
                "h0000001",
                "k0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    );
    let error = failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("extent"));
    assert!(
        error
            .message()
            .starts_with("hole h0000001 goes through all of its base k0000001 and its points"),
        "{}",
        error.message()
    );
    let model = published(
        &engine(),
        &[
            box_at("k0000001", [-2.0, -2.0, -1.0], 4.0, 4.0, 1.0),
            points("s0000002", "xy", &[("pa000001", [0.0, 0.0], false)]),
            hole(
                "h0000001",
                "k0000001",
                "s0000002",
                "1",
                &counterbore("2", "20"),
                &through(false),
            ),
        ],
    );
    let error = failure(&model, "h0000001");
    assert_eq!(error.parameter(), Some("head.depth"));
    assert_eq!(
        error.message(),
        format!(
            "hole h0000001's counterbore is 20 mm deep, deeper than the {} mm it goes through all of its base: the counterbore must end above the hole's shoulder",
            silico_protocol::format_number(libm::round(2.02 * 33.0_f64.sqrt() * 1e6) / 1e6)
        )
    );
}

#[test]
fn a_pattern_of_a_hole_copies_each_of_its_holes_moved_from_the_first() {
    // Decision 7: one copies step for the hole, each instance's copy of its first hole, then
    // of each other, moved from the first (pa000002 − pa000001 = (0, 10, 0)) before the
    // instance's placement (10 and 20 along x): four copies, not its tool, cut.
    let engine = engine();
    published(
        &engine,
        &with(
            plate_holes(&[[-15.0, -5.0], [-15.0, 5.0]], &through(false)),
            &[super::pattern_docs::linear_as(
                "t0000001",
                "h0000001",
                &of("h0000001"),
                &[super::pattern_docs::direction("x", "spacing", "10", 3)],
                "[]",
            )],
        ),
    );
    let moved = |x: f64| Placement::Moved {
        before: [0.0, 10.0, 0.0],
        then: Rigid::Translation {
            offset: [x, 0.0, 0.0],
        },
    };
    let along = |x: f64| Placement::Translation {
        offset: [x, 0.0, 0.0],
    };
    let sent = cuts(engine.kernel());
    assert_eq!(
        sent.last(),
        Some(&(
            CopiesOp::Cut,
            vec![along(10.0), moved(10.0), along(20.0), moved(20.0)],
            false
        ))
    );
}

#[test]
fn a_pattern_of_more_holes_than_a_thousand_in_all_is_refused_at_the_gate() {
    // Section 7.10: a hole of 500 points patterned by 3 is 1,500 holes against 1,000,
    // refused at the gate, naming the hole's place in copies.features.
    let points: Vec<[f64; 2]> = (0..500)
        .map(|i| [f64::from(i) * 0.05 - 12.0, 0.0])
        .collect();
    let document = super::pattern_docs::document(&with(
        plate_holes(&points, &through(false)),
        &[polar(
            "t0000001",
            "h0000001",
            &of("h0000001"),
            "z",
            "360",
            3,
        )],
    ));
    let invalid =
        silico_core::document::validate(&silico_core::document::read(document.as_bytes()).unwrap())
            .unwrap_err();
    let error = &invalid.errors()[0];
    assert_eq!(invalid.total(), 1, "{:?}", invalid.errors());
    assert_eq!(error.parameter(), Some("copies.features.0"));
    assert_eq!(
        error.message(),
        "polar_pattern t0000001 places 3 instances of hole h0000001's 500 holes, 1500 holes in all, more than the 1000 a pattern may have"
    );
    // 333 points by 3, 999 holes: taken.
    let document = super::pattern_docs::document(&with(
        plate_holes(&points[..333], &through(false)),
        &[polar(
            "t0000001",
            "h0000001",
            &of("h0000001"),
            "z",
            "360",
            3,
        )],
    ));
    silico_core::document::validate(&silico_core::document::read(document.as_bytes()).unwrap())
        .unwrap();
}

#[test]
fn a_through_all_holes_first_point_diameter_head_or_direction_changed_draws_its_section_again() {
    // The tests round's: every value of a through-all hole's faces step is in its key. Its
    // first point moved inside its points' box (the frame's origin), its diameter, its head,
    // and `reversed` (the frame's y), each changed in the same engine, draw the section again.
    let engine = engine();
    let holes = |first: [f64; 2], diameter: &str, head: &str, reversed: bool| {
        with(
            plate(),
            &[
                at("s0000002", "xy", &[first, [10.0, 10.0], [-10.0, -10.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    diameter,
                    head,
                    &through(reversed),
                ),
            ],
        )
    };
    published(&engine, &holes([0.0, 0.0], "6", NONE, false));
    let kernel = engine.kernel();
    let before = kernel.calls().len();
    published(&engine, &holes([1.0, 1.0], "6", NONE, false));
    assert_eq!(sent_since(kernel, before), [1, 1, 1]);
    assert_eq!(hole_faces(kernel).last().unwrap().0.origin, [1.0, 1.0, 0.0]);
    let before = kernel.calls().len();
    published(&engine, &holes([1.0, 1.0], "8", NONE, false));
    assert_eq!(sent_since(kernel, before), [1, 1, 1]);
    assert_eq!(
        hole_faces(kernel).last().unwrap().1[0],
        line([0.0, 0.0], [4.0, 0.0])
    );
    let before = kernel.calls().len();
    published(
        &engine,
        &holes([1.0, 1.0], "8", &counterbore("10", "2"), false),
    );
    assert_eq!(sent_since(kernel, before), [1, 1, 1]);
    assert_eq!(
        hole_faces(kernel).last().unwrap().1[0],
        line([0.0, 0.0], [5.0, 0.0])
    );
    let before = kernel.calls().len();
    published(
        &engine,
        &holes([1.0, 1.0], "8", &counterbore("10", "2"), true),
    );
    assert_eq!(sent_since(kernel, before), [1, 1, 1]);
    assert_eq!(hole_faces(kernel).last().unwrap().0.y, [0.0, 0.0, 1.0]);
}

#[test]
fn each_other_point_is_moved_from_the_first_in_3d_on_an_xz_sketch() {
    // On xz, a point (x, y) is at (x, 0, y): (−10, −2) and (10, −8) are 20 along X and −6
    // along Z apart, the first the revolution's point.
    let engine = engine();
    published(
        &engine,
        &with(
            plate(),
            &[
                points(
                    "s0000002",
                    "xz",
                    &[
                        ("pa000001", [-10.0, -2.0], false),
                        ("pa000002", [10.0, -8.0], false),
                    ],
                ),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "2",
                    NONE,
                    &through(false),
                ),
            ],
        ),
    );
    assert_eq!(
        cuts(engine.kernel()),
        [(
            CopiesOp::Cut,
            vec![Placement::Translation {
                offset: [20.0, 0.0, -6.0]
            }],
            true
        )]
    );
    assert_eq!(turns(engine.kernel())[0].0, [-10.0, 0.0, -2.0]);
}

#[test]
fn a_hole_switched_to_a_like_sketch_is_named_for_it() {
    // Section 7.6: a hole switched to another sketch renames every element, even where its
    // points' IDs and places are the same, and its steps are reused.
    let engine = engine();
    let on = |sketch: &str| {
        with(
            plate(),
            &[
                at(sketch, "xy", &[[0.0, 0.0]]),
                hole("h0000001", "p0000001", sketch, "6", NONE, &through(false)),
            ],
        )
    };
    published(&engine, &on("s0000002"));
    let before = engine.kernel().calls().len();
    let model = published(&engine, &on("s0000003"));
    assert_eq!(sent_since(engine.kernel(), before), [0, 0, 0]);
    let named: Vec<String> = names(&map(&model, "h0000001"))
        .into_iter()
        .map(|(_, n)| n)
        .collect();
    assert!(
        named
            .iter()
            .any(|n| n.contains("s0000003.sketch.Vertex.pa000001")),
        "{named:#?}"
    );
    assert!(
        !named.iter().any(|n| n.contains("s0000002.sketch")),
        "{named:#?}"
    );
}

#[test]
fn a_through_all_holes_base_is_summarized_once_its_faces_waiting_for_its_measure() {
    // The architecture round's: the faces step takes the base's box from the base's own
    // measure, never a second summary of it.
    let engine = engine();
    let model = published(&engine, &plate_holes(&[[0.0, 0.0]], &through(false)));
    assert!(matches!(
        model.outcome(&super::sweeps::id("h0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
    let shapes: Vec<_> = engine
        .kernel()
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Summarize { shape } => Some(shape),
            _ => None,
        })
        .collect();
    for (i, shape) in shapes.iter().enumerate() {
        assert!(
            !shapes[..i].contains(shape),
            "a shape was summarized twice ({} summaries in all)",
            shapes.len()
        );
    }
}

#[test]
fn points_more_than_a_kilometre_from_the_first_are_refused_in_the_holes_words() {
    // The robustness round's: a copy moved past a kilometre on an axis is past what a copies
    // request takes; refused before it, naming the first point and the far one.
    let model = published(
        &engine(),
        &with(
            plate(),
            &[
                at("s0000002", "xy", &[[-600000.0, 0.0], [600000.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &flat("5", false),
                ),
            ],
        ),
    );
    let error = failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sketch"));
    assert_eq!(error.elements(), ["pa000001", "pa000002"]);
    assert_eq!(
        error.message(),
        "hole h0000001's sketch s0000002 puts point pa000002 1200000 mm from its first point, pa000001, along x, past the 1000000 mm (a kilometre) a hole's points may be from its first"
    );
}

#[test]
fn a_through_all_holes_faces_ask_for_the_box_themselves_when_its_bases_measure_fails() {
    // The tests round's: a base whose summary fails releases the hole's faces, which ask for
    // it themselves and fail with the kernel's words, never left unrun.
    let engine = engine();
    engine.kernel().refuse(|op| match op {
        Op::Summarize { shape } => FakeKernel::describe(shape)
            .filter(|m| {
                m.contains("box(40, 40, 10)") && !m.contains("cut") && !m.contains("copies")
            })
            .map(|_| silico_core::Error::new(ErrorCode::KernelFailed, "Summarize failed")),
        _ => None,
    });
    let model = published(
        &engine,
        &[
            box_at("k0000001", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
            points("s0000002", "xy", &[("pa000001", [0.0, 0.0], false)]),
            hole(
                "h0000001",
                "k0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    );
    let error = failure(&model, "h0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed, "{error:?}");
    assert_eq!(error.message(), "Summarize failed");
}

#[test]
fn a_through_all_holes_faces_wait_for_its_bases_summary_not_its_description() {
    // The architecture round's: with the base's description held, the hole's faces, its
    // revolution, and its cut are all sent, its summary all they wait for.
    let engine = engine();
    let hold = engine
        .kernel()
        .hold(|op| matches!(op, Op::Describe { .. } | Op::DescribeAll { .. }));
    let run = engine.start(super::pattern_docs::checked(&plate_holes(
        &[[0.0, 0.0]],
        &through(false),
    )));
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    while cuts(engine.kernel()).is_empty() {
        assert!(
            std::time::Instant::now() < deadline,
            "the hole's cut wasn't sent while the base's description was held"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(hole_faces(engine.kernel()).len(), 1);
    // And the base summarized once: the hole's faces took its measure's summary.
    let shapes: Vec<_> = engine
        .kernel()
        .calls()
        .into_iter()
        .filter_map(|call| match call.op {
            Op::Summarize { shape } => Some(shape),
            _ => None,
        })
        .collect();
    for (i, shape) in shapes.iter().enumerate() {
        assert!(
            !shapes[..i].contains(shape),
            "a shape was summarized twice ({} summaries in all)",
            shapes.len()
        );
    }
    hold.release();
    assert!(matches!(
        run.wait_timeout(Duration::from_secs(60)),
        Ok(Ok(silico_core::recompute::RunOutcome::Published(_)))
    ));
}

#[test]
fn points_too_far_apart_along_y_are_refused_naming_y_and_a_kilometre_apart_are_not() {
    // The tests round's: every axis is checked, and a kilometre exactly is taken, as the
    // kernel's move takes it.
    let model = published(
        &engine(),
        &with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, -600000.0], [0.0, 600000.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &flat("5", false),
                ),
            ],
        ),
    );
    assert_eq!(
        failure(&model, "h0000001").message(),
        "hole h0000001's sketch s0000002 puts point pa000002 1200000 mm from its first point, pa000001, along y, past the 1000000 mm (a kilometre) a hole's points may be from its first"
    );
    let model = published(
        &engine(),
        &with(
            plate(),
            &[
                at("s0000002", "xy", &[[0.0, 0.0], [1000000.0, 0.0]]),
                hole(
                    "h0000001",
                    "p0000001",
                    "s0000002",
                    "6",
                    NONE,
                    &flat("5", false),
                ),
            ],
        ),
    );
    assert!(matches!(
        model.outcome(&super::sweeps::id("h0000001")),
        Some(FeatureOutcome::Built { .. })
    ));
}

#[test]
fn a_through_all_hole_away_from_the_origin_goes_through_its_own_box_only() {
    // Section 7.3: through all is 2.02 times the diagonal of the box round the base and the
    // hole points, and nothing else: a box 40 × 40 × 10 from (100, 100, −10), drilled at
    // (120, 120) on its top (xy), is 2.02 · √(40² + 40² + 10²) long, as the same box at the
    // origin is. The origin, outside that box, isn't in it.
    let engine = engine();
    published(
        &engine,
        &[
            box_at("k0000001", [100.0, 100.0, -10.0], 40.0, 40.0, 10.0),
            points("s0000002", "xy", &[("pa000001", [120.0, 120.0], false)]),
            hole(
                "h0000001",
                "k0000001",
                "s0000002",
                "6",
                NONE,
                &through(false),
            ),
        ],
    );
    let [(frame, curves)] = hole_faces(engine.kernel()).try_into().unwrap();
    assert_eq!(frame.origin, [120.0, 120.0, 0.0]);
    let length = 2.02 * (40.0_f64 * 40.0 + 40.0 * 40.0 + 10.0 * 10.0).sqrt();
    assert_eq!(curves[1], line([3.0, 0.0], [3.0, length]));
}

#[test]
fn through_all_holes_their_bases_measure_failed_are_drawn_side_by_side() {
    // M2.4's parallel branches: two through-all holes on one base step (two like boxes share
    // their step, and its measure) wait for its summary; when the measure fails, both are
    // released at once, and each asks for the box itself, side by side, not one after the
    // other. The base's first summary is refused, and those after it held: both are asked
    // and held at once.
    use std::sync::atomic::{AtomicUsize, Ordering};
    fn the_base(op: &Op) -> bool {
        match op {
            Op::Summarize { shape } => FakeKernel::describe(shape).is_some_and(|m| {
                m.contains("box(40, 40, 10)") && !m.contains("cut") && !m.contains("copies")
            }),
            _ => false,
        }
    }
    let engine = engine();
    let refused = AtomicUsize::new(0);
    engine.kernel().refuse(move |op| {
        (the_base(op) && refused.fetch_add(1, Ordering::SeqCst) == 0).then(|| {
            silico_core::Error::new(ErrorCode::KernelFailed, "the box couldn't be measured")
        })
    });
    let seen = AtomicUsize::new(0);
    let hold = engine
        .kernel()
        .hold(move |op| the_base(op) && seen.fetch_add(1, Ordering::SeqCst) >= 1);
    let run = engine.start(super::pattern_docs::checked(&[
        box_at("k0000001", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
        box_at("k0000002", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
        points("s0000002", "xy", &[("pa000001", [0.0, 0.0], false)]),
        hole(
            "h0000001",
            "k0000001",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
        hole(
            "h0000002",
            "k0000002",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
    ]));
    let side_by_side = engine.kernel().wait_running(2, Duration::from_secs(20));
    let summaries = engine
        .kernel()
        .asked()
        .into_iter()
        .filter(|call| the_base(&call.op))
        .count();
    hold.release();
    assert!(
        run.wait_timeout(Duration::from_secs(60)).is_ok(),
        "the recompute didn't finish"
    );
    assert_eq!(summaries, 3, "the measure's, then each hole's own");
    assert!(
        side_by_side,
        "the two holes' summaries weren't asked side by side"
    );
}

#[test]
fn through_all_holes_their_bases_measure_failed_wake_threads_that_had_nothing_to_do() {
    // As above, but the measure's summary is held until the round's other threads have had
    // nothing to do for a while, and only then refused: the two holes it releases are
    // given to those threads, each woken for one, not left to the measure's thread, which
    // can take one at a time. Each hole's own summary of the base is held, so the second
    // is asked only if another thread took its hole.
    use std::sync::atomic::{AtomicUsize, Ordering};
    fn the_base(op: &Op) -> bool {
        match op {
            Op::Summarize { shape } => FakeKernel::describe(shape).is_some_and(|m| {
                m.contains("box(40, 40, 10)") && !m.contains("cut") && !m.contains("copies")
            }),
            _ => false,
        }
    }
    let asked = |engine: &silico_core::recompute::Recompute<FakeKernel>| {
        engine
            .kernel()
            .asked()
            .into_iter()
            .filter(|call| the_base(&call.op))
            .count()
    };
    // Polls until the base has been summarized `n` times, for at most `timeout`: whether
    // it was.
    let wait_asked =
        |engine: &silico_core::recompute::Recompute<FakeKernel>, n: usize, timeout: Duration| {
            let deadline = std::time::Instant::now() + timeout;
            while asked(engine) < n {
                if std::time::Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            true
        };
    let engine = engine();
    let refused = AtomicUsize::new(0);
    engine.kernel().refuse(move |op| {
        (the_base(op) && refused.fetch_add(1, Ordering::SeqCst) == 0).then(|| {
            silico_core::Error::new(ErrorCode::KernelFailed, "the box couldn't be measured")
        })
    });
    let measures = AtomicUsize::new(0);
    let measure = engine
        .kernel()
        .hold(move |op| the_base(op) && measures.fetch_add(1, Ordering::SeqCst) == 0);
    let holes = AtomicUsize::new(0);
    let hold = engine
        .kernel()
        .hold(move |op| the_base(op) && holes.fetch_add(1, Ordering::SeqCst) >= 1);
    let run = engine.start(super::pattern_docs::checked(&[
        box_at("k0000001", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
        box_at("k0000002", [-20.0, -20.0, -10.0], 40.0, 40.0, 10.0),
        points("s0000002", "xy", &[("pa000001", [0.0, 0.0], false)]),
        hole(
            "h0000001",
            "k0000001",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
        hole(
            "h0000002",
            "k0000002",
            "s0000002",
            "6",
            NONE,
            &through(false),
        ),
    ]));
    let measuring = wait_asked(&engine, 1, Duration::from_secs(20));
    // The holes, taken before the measure, wait for it; every other thread finds nothing
    // ready and waits to be woken.
    std::thread::sleep(Duration::from_millis(200));
    measure.release();
    let side_by_side = wait_asked(&engine, 3, Duration::from_secs(20));
    let summaries = asked(&engine);
    hold.release();
    assert!(
        run.wait_timeout(Duration::from_secs(60)).is_ok(),
        "the recompute didn't finish"
    );
    assert!(measuring, "the base's measure wasn't asked");
    assert_eq!(summaries, 3, "the measure's, then each hole's own");
    assert!(
        side_by_side,
        "the two holes' summaries weren't asked side by side"
    );
}

/// The plate drilled twice: `h0000001` ⌀2 through at (−15, 5), and on it `h0000002` ⌀4
/// through under a ⌀6 × 2 counterbore at (−10, −10) and (−10, 10); then `t0000001`, a
/// linear pattern of `copies` on `h0000002`, 2 instances 15 apart along x.
fn two_holes_patterned(copies: &str) -> Vec<String> {
    with(
        plate(),
        &[
            points("s0000002", "xy", &[("pa000001", [-15.0, 5.0], false)]),
            hole(
                "h0000001",
                "p0000001",
                "s0000002",
                "2",
                NONE,
                &through(false),
            ),
            points(
                "s0000003",
                "xy",
                &[
                    ("pb000001", [-10.0, -10.0], false),
                    ("pb000002", [-10.0, 10.0], false),
                ],
            ),
            hole(
                "h0000002",
                "h0000001",
                "s0000003",
                "4",
                &counterbore("6", "2"),
                &through(false),
            ),
            super::pattern_docs::linear_as(
                "t0000001",
                "h0000002",
                copies,
                &[super::pattern_docs::direction("x", "spacing", "15", 2)],
                "[]",
            ),
        ],
    )
}

#[test]
fn a_pattern_of_two_holes_names_each_ones_copies_from_its_own_tool() {
    // Section 7.7 (decision 7): one copies step for each original, each instance's copies
    // named from that original's own tool (N10's `C`). So the counterbored hole's copies are
    // named alike whether it's copied alone or after the simple hole: each from its own
    // section (its bore's faces among them), never from the other's.
    let copies_of_the_second = |copies: &str| -> Vec<(silico_core::kernel::ElementKind, String)> {
        let model = published(&engine(), &two_holes_patterned(copies));
        let mut named: Vec<_> = names(&map(&model, "t0000001"))
            .into_iter()
            .filter(|(_, name)| name.contains("(C1 h0000002.hole."))
            .collect();
        named.sort();
        named
    };
    let alone = copies_of_the_second(&of("h0000002"));
    assert!(
        alone.iter().any(|(_, name)| name
            .contains("(C1 h0000002.hole.Face(G bore_floor s0000003.sketch.Vertex.pb000001))")),
        "{alone:?}"
    );
    let both =
        copies_of_the_second(r#"{"type": "features", "features": ["h0000001", "h0000002"]}"#);
    assert_eq!(both, alone);
}

#[test]
fn a_holes_cut_that_hangs_is_kept_for_the_session_until_check_with_fresh() {
    // The hole's cut is a copies request, as a pattern's copies step is (docs/ports/hole.md,
    // 7.4), so its hang is kept for the session as that step's is (docs/design/m6.0-patterns.md,
    // section 4.2, *A hang kept*): an edit downstream of it doesn't hold a worker for the
    // kernel's timeout at every rebuild, and `check` with `fresh` asks again.
    let kernel_engine = engine();
    kernel_engine.kernel().refuse(|op| {
        matches!(op, Op::Copies { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let features = plate_holes(&[[0.0, 0.0], [10.0, 0.0]], &through(false));
    for _ in 0..2 {
        let model = published(&kernel_engine, &features);
        let error = failure(&model, "h0000001");
        assert_eq!(error.code(), ErrorCode::WorkerTimeout);
        // The hole's own words, not a pattern's copies' (which say to lower a count).
        assert_eq!(
            error.suggestion(),
            Some(
                "check with fresh (silico check --fresh) to ask the kernel again; if the hole hangs again, change its diameter or head, or drill fewer points at once"
            ),
            "{error:?}"
        );
        assert_eq!(error.said().advice, Some("try_again"), "{error:?}");
    }
    // Asked once: the second rebuild took the hang kept.
    assert_eq!(cuts(kernel_engine.kernel()).len(), 1);
    // `check` with `fresh` asks again.
    let fresh = match kernel_engine
        .start_fresh(super::pattern_docs::checked(&features))
        .wait_timeout(Duration::from_secs(60))
    {
        Ok(Ok(silico_core::recompute::RunOutcome::Published(model))) => model,
        _ => panic!("not published"),
    };
    assert_eq!(failure(&fresh, "h0000001").code(), ErrorCode::WorkerTimeout);
    assert_eq!(cuts(kernel_engine.kernel()).len(), 2);
}

#[test]
fn a_holes_kept_hang_is_asked_again_once_its_points_change_and_never_for_another_failure() {
    // /break-it on the kept hang: it's kept by the cut's step, so moving a point (another
    // step) asks the kernel again; and a refusal that isn't a hang is never worded as one.
    let kernel_engine = engine();
    kernel_engine.kernel().refuse(|op| {
        matches!(op, Op::Copies { .. }).then(|| {
            silico_core::Error::new(ErrorCode::WorkerTimeout, "the kernel worker timed out")
        })
    });
    let at = |x: f64| plate_holes(&[[0.0, 0.0], [x, 0.0]], &through(false));
    published(&kernel_engine, &at(10.0));
    published(&kernel_engine, &at(10.0));
    assert_eq!(cuts(kernel_engine.kernel()).len(), 1);
    let moved = published(&kernel_engine, &at(12.0));
    assert_eq!(failure(&moved, "h0000001").code(), ErrorCode::WorkerTimeout);
    assert_eq!(cuts(kernel_engine.kernel()).len(), 2);

    let refusing = engine();
    refusing.kernel().refuse(|op| {
        matches!(op, Op::Copies { .. })
            .then(|| silico_core::Error::new(ErrorCode::KernelFailed, "Copies failed"))
    });
    let error = failure(&published(&refusing, &at(10.0)), "h0000001");
    assert_eq!(error.code(), ErrorCode::KernelFailed);
    assert!(
        !error
            .suggestion()
            .unwrap_or_default()
            .contains("check with fresh"),
        "{error:?}"
    );
}
