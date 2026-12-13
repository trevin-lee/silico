//! M6.L2, the loft's matching (`silico_core::loft::match_sections`) and the fake kernel's
//! loft, attacked (`/break-it`): every `Ok` the matching gives must be faces `MakeFaces`'s
//! check takes, each loop sent enclosing the area its drawn loop encloses (a cut moves no
//! point off its curve, so the area is the drawn loop's, by the shoelace sum of
//! `silico_protocol::loop_area`); its refusals must be its own; it must not take forever at
//! the section cap; and the fake kernel must refuse every loft its bytes forge that a request
//! couldn't make.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
use std::time::Duration;

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::document::ElementId;
use silico_core::fake::FakeKernel;
use silico_core::kernel::{
    Blob, BuiltData, Curve, FaceRegions, Kernel, KernelRequest, LoftSection, Primitive, Region,
    ShapeData, SketchPlane,
};
use silico_core::loft::{LoopCurve, Matched, Problem, Refused, Section, match_sections};
use silico_core::pool::Outcome;
use silico_protocol::{FaceFrame, loop_area};

use super::within::within;

fn id(prefix: char, n: usize) -> ElementId {
    ElementId::new(&format!("{prefix}{n:07}")).unwrap()
}

fn level(z: f64) -> SketchPlane {
    SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, z],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    })
}

/// The loop of lines through `points` in order, its points and lines numbered from `first`.
fn polygon(points: &[[f64; 2]], first: usize) -> Vec<LoopCurve> {
    let m = points.len();
    (0..m)
        .map(|i| LoopCurve {
            id: id('n', first + i),
            ends: Some([id('p', first + i), id('p', first + (i + 1) % m)]),
            sent: Curve::Line {
                start: points[i],
                end: points[(i + 1) % m],
            },
        })
        .collect()
}

fn circle(center: [f64; 2], radius: f64, n: usize) -> Vec<LoopCurve> {
    vec![LoopCurve {
        id: id('c', n),
        ends: None,
        sent: Curve::Circle { center, radius },
    }]
}

fn face(plane: SketchPlane, outer: Vec<LoopCurve>) -> Section {
    Section::Face {
        plane,
        outer,
        hole: None,
    }
}

fn curves(drawn: &[LoopCurve]) -> Vec<Curve> {
    drawn.iter().map(|c| c.sent).collect()
}

/// The square [−5, 5]² walked counter-clockwise from (−5, −5), its right side bitten into by
/// an arc about (10, 0) through both its right corners: radius √50, so the arc runs clockwise
/// from −135° to −225° (a quarter turn) and dips to x = 10 − √50 ≈ 2.93. Its area by hand:
/// the square's 100 less the circle's segment of a quarter turn, (r²/2)(θ − sin θ) =
/// 25(π/2 − 1). Star-shaped about its centre (its curves' centroid by length, near (−0.24, 0)).
fn bitten_square(first: usize) -> Vec<LoopCurve> {
    let r = 50f64.sqrt();
    let p = [[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let line = |i: usize| LoopCurve {
        id: id('n', first + i),
        ends: Some([id('p', first + i), id('p', first + (i + 1) % 4)]),
        sent: Curve::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        },
    };
    vec![
        line(0),
        LoopCurve {
            id: id('a', first + 1),
            ends: Some([id('p', first + 1), id('p', first + 2)]),
            sent: Curve::Arc {
                center: [10.0, 0.0],
                start: p[1],
                end: p[2],
                radius: r,
                start_angle: -3.0 * FRAC_PI_4,
                end_angle: -5.0 * FRAC_PI_4,
            },
        },
        line(2),
        line(3),
    ]
}

const BITTEN_AREA: f64 = 100.0 - 25.0 * (FRAC_PI_2 - 1.0);

/// Each face section's outer loop sent, and hole sent.
fn sent_loops(matched: &[Matched]) -> Vec<(Vec<Curve>, Option<Vec<Curve>>)> {
    matched
        .iter()
        .filter_map(|m| match m {
            Matched::Face { regions, .. } => Some((
                regions.regions[0].outer.clone(),
                regions.regions[0].holes.first().cloned(),
            )),
            Matched::Point(_) => None,
        })
        .collect()
}

#[test]
fn the_bitten_square_is_a_valid_face_of_its_area_by_hand() {
    // The input itself, checked: MakeFaces takes it, and its area is the hand's.
    let drawn = curves(&bitten_square(1));
    let regions = FaceRegions {
        plane: level(0.0),
        regions: vec![Region {
            outer: drawn.clone(),
            holes: vec![],
        }],
    };
    regions.check().unwrap();
    let area = loop_area(&drawn, true);
    assert!(
        (area - BITTEN_AREA).abs() < 1e-12,
        "{area} against {BITTEN_AREA}"
    );
}

#[test]
fn a_clockwise_arc_in_an_outer_loop_is_sent_as_drawn_where_counts_agree() {
    // Broke (break-it): `seg` and `sent` take every arc as running counter-clockwise from its start to
    // its end, so the bite (a clockwise arc, as the profile walks a concave arc of an outer
    // loop) is sent as the other three quarters of its circle, bulging out to x = 10 + √50:
    // MakeFaces's check takes the face, and the loft is silently built through a section that
    // isn't the sketch's. Here the bitten square to the square 20 above (four curves each,
    // matched corner to corner).
    let square = polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], 11);
    let matched = match_sections(&[
        face(level(0.0), bitten_square(1)),
        face(level(20.0), square),
    ])
    .unwrap();
    let Matched::Face { regions, .. } = &matched[0] else {
        panic!("a point")
    };
    regions.check().unwrap();
    let area = loop_area(&regions.regions[0].outer, true);
    assert!(
        (area - BITTEN_AREA).abs() < 1e-9,
        "the bitten square was sent enclosing {area} mm², not its {BITTEN_AREA}"
    );
}

#[test]
fn a_clockwise_arc_in_an_outer_loop_is_cut_as_drawn_where_counts_differ() {
    // Broke (break-it): as above, where the loops are cut (the bitten square to a circle r 5 20 above):
    // the rays are cut against the arc's complement, which the ray to the right meets at
    // x ≈ 17 instead of 2.93.
    let matched = match_sections(&[
        face(level(0.0), bitten_square(1)),
        face(level(20.0), circle([0.0, 0.0], 5.0, 20)),
    ]);
    let matched = match matched {
        Ok(m) => m,
        Err(refused) => panic!(
            "a star-shaped section refused: {:?}, {}",
            refused,
            refused.message()
        ),
    };
    let Matched::Face { regions, .. } = &matched[0] else {
        panic!("a point")
    };
    regions.check().unwrap();
    let area = loop_area(&regions.regions[0].outer, true);
    assert!(
        (area - BITTEN_AREA).abs() < 1e-9,
        "the bitten square was sent enclosing {area} mm², not its {BITTEN_AREA}"
    );
}

#[test]
fn a_counter_clockwise_arc_bulging_out_is_sent_as_drawn() {
    // The control: the square's right side an arc bulging out (counter-clockwise about
    // (0, 0), radius √50, from −45° to 45°), its area 100 + 25(π/2 − 1); to the square, and to
    // the circle.
    let r = 50f64.sqrt();
    let p = [[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let mut loop_ = polygon(&p, 1);
    loop_[1] = LoopCurve {
        id: id('a', 2),
        ends: Some([id('p', 2), id('p', 3)]),
        sent: Curve::Arc {
            center: [0.0, 0.0],
            start: p[1],
            end: p[2],
            radius: r,
            start_angle: -FRAC_PI_4,
            end_angle: FRAC_PI_4,
        },
    };
    let want = 100.0 + 25.0 * (FRAC_PI_2 - 1.0);
    assert!((loop_area(&curves(&loop_), true) - want).abs() < 1e-12);
    for other in [
        polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], 11),
        circle([0.0, 0.0], 5.0, 20),
    ] {
        let matched =
            match_sections(&[face(level(0.0), loop_.clone()), face(level(20.0), other)]).unwrap();
        for (k, (outer, _)) in sent_loops(&matched).iter().enumerate() {
            FaceRegions {
                plane: level(0.0),
                regions: vec![Region {
                    outer: outer.clone(),
                    holes: vec![],
                }],
            }
            .check()
            .unwrap();
            if k == 0 {
                let area = loop_area(outer, true);
                assert!((area - want).abs() < 1e-9, "{area}");
            }
        }
    }
}

#[test]
fn a_hole_with_a_clockwise_arc_as_drawn_is_sent_as_drawn() {
    // A hole is walked clockwise, so its convex arcs run clockwise as drawn: the D-shaped hole
    // (an arc of r 2 about (0, 0) from 0 to −π, clockwise through −π/2, then its diameter
    // back), in the square 10, to the same 20 above; its area by hand 2π.
    let hole = |first: usize| {
        vec![
            LoopCurve {
                id: id('a', first),
                ends: Some([id('p', first), id('p', first + 1)]),
                sent: Curve::Arc {
                    center: [0.0, 0.0],
                    start: [2.0, 0.0],
                    end: [-2.0, 0.0],
                    radius: 2.0,
                    start_angle: 0.0,
                    end_angle: -PI,
                },
            },
            LoopCurve {
                id: id('n', first + 1),
                ends: Some([id('p', first + 1), id('p', first)]),
                sent: Curve::Line {
                    start: [-2.0, 0.0],
                    end: [2.0, 0.0],
                },
            },
        ]
    };
    let square = |first| polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], first);
    assert!((loop_area(&curves(&hole(1)), false) + 2.0 * PI).abs() < 1e-12);
    let sections = [
        Section::Face {
            plane: level(0.0),
            outer: square(10),
            hole: Some(hole(1)),
        },
        Section::Face {
            plane: level(20.0),
            outer: square(30),
            hole: Some(hole(20)),
        },
    ];
    let matched = match_sections(&sections).unwrap();
    for (k, (outer, hole)) in sent_loops(&matched).into_iter().enumerate() {
        let hole = hole.unwrap();
        FaceRegions {
            plane: level(20.0 * k as f64),
            regions: vec![Region {
                outer,
                holes: vec![hole.clone()],
            }],
        }
        .check()
        .unwrap();
        let area = loop_area(&hole, false);
        assert!((area + 2.0 * PI).abs() < 1e-9, "section {k}'s hole: {area}");
    }
}

#[test]
fn a_loft_that_turns_back_is_never_sent_clockwise() {
    // Broke (break-it): a triangle at z = 0, a triangle at z = 10, and a square on the plane x = 30
    // (from z = −15 to 15, so it crosses z = 10: no section has both neighbours wholly on one
    // side of it). Section 1's frame runs along the loft toward the square, down and out, so
    // its normal is −z, against section 0's +z, and `least_rotation` of two opposite normals
    // (their cross product exactly zero) is the identity; the counts differ, so the loops are
    // cut, and the rays carried by that identity onto section 1's frame (its y reversed) walk
    // it clockwise. The match is `Ok`, its section 1 an outer loop MakeFaces refuses as
    // clockwise: the matching's own promise (every walk counter-clockwise about the loft) is
    // broken, and the refusal that follows names the wrong cause. Now the half turn is about
    // y, the axis the loft bends about toward the square.
    let triangle = |first| polygon(&regular(3, 3.0, 0.0), first);
    let upright = SketchPlane::Face(FaceFrame {
        origin: [30.0, 0.0, 0.0],
        x: [0.0, 1.0, 0.0],
        y: [0.0, 0.0, 1.0],
    });
    let sections = [
        face(level(0.0), triangle(1)),
        face(level(10.0), triangle(11)),
        face(
            upright,
            polygon(
                &[[-15.0, -15.0], [15.0, -15.0], [15.0, 15.0], [-15.0, 15.0]],
                21,
            ),
        ),
    ];
    match match_sections(&sections) {
        Err(refused) => panic!("refused: {}", refused.message()),
        Ok(matched) => {
            for (k, m) in matched.iter().enumerate() {
                if let Matched::Face { regions, .. } = m
                    && let Err(e) = regions.check()
                {
                    panic!("section {k} sent as faces MakeFaces refuses: {}", e.message);
                }
            }
        }
    }
}

#[test]
fn a_loft_that_turns_back_through_a_hair_off_opposite_is_sent_counter_clockwise() {
    // The case above with the square's plane turned 1e-6 rad more, so section 1's normal is
    // a hair off −z, and `least_rotation` turns a half turn about a true axis: every face
    // MakeFaces takes. Only normals opposite to within 1e-9 take the bend's half turn.
    let triangle = |first| polygon(&regular(3, 3.0, 0.0), first);
    let t = 1e-6;
    let upright = SketchPlane::Face(FaceFrame {
        origin: [30.0, 0.0, 0.0],
        x: [0.0, 1.0, 0.0],
        y: [libm::sin(t), 0.0, libm::cos(t)],
    });
    let tilted = SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, 10.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, libm::cos(t), libm::sin(t)],
    });
    let sections = [
        face(level(0.0), triangle(1)),
        face(tilted, triangle(11)),
        face(
            upright,
            polygon(
                &[[-15.0, -15.0], [15.0, -15.0], [15.0, 15.0], [-15.0, 15.0]],
                21,
            ),
        ),
    ];
    let matched = match_sections(&sections).unwrap();
    for m in &matched {
        if let Matched::Face { regions, .. } = m {
            regions.check().unwrap();
        }
    }
}

#[test]
fn a_hole_on_some_sections_only_is_sent_as_drawn_and_valid() {
    // The kernel refuses holes that differ in number; the matching sends each as drawn, a
    // valid face, on a frame along the loft or reversed.
    let square = |first| polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], first);
    let down = SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, 20.0],
        x: [-1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    });
    for (plane, hole) in [
        (level(20.0), circle([1.0, 0.0], 2.0, 50)),
        (
            down,
            polygon(&[[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]], 50),
        ),
    ] {
        let want = loop_area(&curves(&hole), false);
        let matched = match_sections(&[
            face(level(0.0), square(1)),
            Section::Face {
                plane,
                outer: square(11),
                hole: Some(hole),
            },
        ])
        .unwrap();
        let Matched::Face { regions, .. } = &matched[1] else {
            panic!()
        };
        regions.check().unwrap();
        let got = loop_area(&regions.regions[0].holes[0], false);
        assert!((got - want).abs() < 1e-12, "{got} against {want}");
    }
}

#[test]
fn no_sections_one_section_and_numbers_not_finite_never_panic() {
    let square = |first| polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], first);
    assert_eq!(match_sections(&[]), Ok(Vec::new()));
    assert_eq!(
        match_sections(&[Section::Point([0.0; 3])]),
        Ok(vec![Matched::Point([0.0; 3])])
    );
    assert_eq!(
        match_sections(&[face(level(0.0), square(1))]).map(|m| m.len()),
        Ok(1)
    );
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
        let _ = match_sections(&[face(level(0.0), square(1)), Section::Point([0.0, bad, 9.0])]);
        let _ = match_sections(&[
            face(level(0.0), square(1)),
            face(level(10.0), circle([bad, 0.0], 3.0, 20)),
        ]);
        let _ = match_sections(&[
            face(
                level(0.0),
                polygon(&[[-5.0, -5.0], [bad, -5.0], [5.0, 5.0]], 1),
            ),
            face(level(10.0), circle([0.0, 0.0], 3.0, 20)),
        ]);
    }
}

/// The regular polygon of `m` corners on the circle `r` about the origin, the first at `turn`.
fn regular(m: usize, r: f64, turn: f64) -> Vec<[f64; 2]> {
    (0..m)
        .map(|j| {
            let a = turn + TAU * j as f64 / m as f64;
            [r * libm::cos(a), r * libm::sin(a)]
        })
        .collect()
}

/// `count` sections 1 apart up z, alternately the same square (corners at 80°, 170°, 260°,
/// and 350°) and a triangle turned a thousandth of a degree more than the last: the loops'
/// counts differ, so they are cut; the triangles' corners make columns of their own, and
/// the squares' corners lie in four columns each.
fn squares_and_triangles(count: usize) -> Vec<Section> {
    (0..count)
        .map(|k| {
            let points = if k % 2 == 0 {
                regular(4, 10.0, 80f64.to_radians())
            } else {
                regular(3, 10.0, (k as f64 * 1e-3).to_radians())
            };
            face(level(k as f64), polygon(&points, k * 10 + 1))
        })
        .collect()
}

#[test]
fn a_cut_of_fifty_sections_has_a_column_for_each_corner_promptly() {
    // 25 triangles' 75 corners, each a column, and the squares' four, on every loop: 3,950
    // edges in all.
    let sections = squares_and_triangles(50);
    let matched = within(Duration::from_secs(5), move || match_sections(&sections)).unwrap();
    let counts: Vec<usize> = sent_loops(&matched).iter().map(|l| l.0.len()).collect();
    assert_eq!(counts.len(), 50);
    assert!(counts.iter().all(|&c| c == 79), "{counts:?}");
    for m in &matched {
        if let Matched::Face { regions, .. } = m {
            regions.check().unwrap();
        }
    }
}

#[test]
fn a_cut_at_the_section_cap_is_refused_promptly() {
    // Broke (break-it): the cut merged one pair of neighbouring columns a pass, each pass
    // starting over from the first column and asking every loop for its point on both (each a
    // ray's hits on the whole loop), so merging the squares' 2,000 corners into four columns
    // behind the triangles' 1,500 took thousands of passes of millions of rays. At the cap
    // (1,000 sections, which `check_loft` takes) the core's matching ran for minutes,
    // uncancellable (on the CI VM's debug build 200 of these sections took 22.6 s; 50, a third
    // of a second). Now one sweep, skipping each loop that keeps two columns apart, and its
    // 1,504 columns (the 500 triangles' corners and the squares' four) on 1,000 loops are past
    // the cap of 10,000 edges: refused as soon as the sweep has made 12 columns, the 11 behind
    // it apart for good, at least 11,000 edges.
    let sections = squares_and_triangles(1000);
    let refused = within(Duration::from_secs(5), move || match_sections(&sections)).unwrap_err();
    assert_eq!(refused, Refused::TooManyEdges { edges: 11_000 });
    assert_eq!(
        refused.message(),
        "the sections cut where each other's vertices fall would have at least 11000 edges in all; a loft takes at most 10000"
    );
}

#[test]
fn a_cut_whose_every_loop_is_asked_at_every_column_is_refused_promptly() {
    // Broke (review, round 2): 999 decagons of circumradius 2.5e-4 mm, each turned
    // 2πk/10,000, and a nonagon, so their corners tile 10,000 rays a hair more than 1e-7 mm
    // apart on every loop: none joined, and every loop's bound too near to skip a ray at any
    // column. 9,999 corners, 10 on the most, 10,000 edges at least before the cut, so taken
    // there; the cap was judged only after the sweep, 19.2 s of CPU later on the CI VM's debug
    // build. Now the sweep refuses once 12 columns are made, the 11 behind it apart for good:
    // at least 11,000 edges.
    let sections: Vec<Section> = (0..1000)
        .map(|k| {
            let points = if k == 999 {
                regular(9, 2.5e-4, 0.123)
            } else {
                regular(10, 2.5e-4, TAU * k as f64 / 10_000.0)
            };
            face(level(k as f64), polygon(&points, k * 20 + 1))
        })
        .collect();
    let refused = within(Duration::from_secs(5), move || match_sections(&sections)).unwrap_err();
    assert_eq!(refused, Refused::TooManyEdges { edges: 11_000 });
}

#[test]
fn edges_in_all_past_the_cap_are_refused_before_the_cut() {
    // 1,001 squares 1 apart: 4,004 edges, the same count everywhere, so walked, not cut:
    // taken. 2,501 squares: 10,004, past the cap, refused by their vertices alone, the
    // count a walk sends exactly.
    let squares = |count: usize| -> Vec<Section> {
        (0..count)
            .map(|k| face(level(k as f64), polygon(&regular(4, 10.0, 0.3), k * 10 + 1)))
            .collect()
    };
    assert!(match_sections(&squares(1001)).is_ok());
    assert_eq!(
        match_sections(&squares(2501)),
        Err(Refused::TooManyEdges { edges: 10_004 })
    );
    // A square with a square hole, 2 sections of 8: 16. 1,250 of them: 10,000, taken; 1,251
    // refused, the holes counted with the outer loops.
    let holed = |count: usize| -> Vec<Section> {
        (0..count)
            .map(|k| Section::Face {
                plane: level(k as f64),
                outer: polygon(&regular(4, 10.0, 0.3), k * 10 + 1),
                hole: Some(hole_loop(true, [0.0, 0.0], 2.0, k * 10 + 5)),
            })
            .collect()
    };
    assert!(match_sections(&holed(1250)).is_ok());
    assert_eq!(
        match_sections(&holed(1251)),
        Err(Refused::TooManyEdges { edges: 10_008 })
    );
}

#[test]
fn each_refusal_names_a_section_that_is_there_and_its_message_names_it() {
    // A section centred on its neighbour at the end, the plane holding the direction at the
    // end, a point first centred on the face after it, and a not-star-shaped loop in a long
    // chain: each names a section in range, its message the section's number.
    let square = |z: f64, first| {
        face(
            level(z),
            polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], first),
        )
    };
    let upright = SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, 30.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 0.0, 1.0],
    });
    let cases: Vec<(Vec<Section>, usize, Problem)> = vec![
        (
            vec![square(0.0, 1), square(10.0, 11), square(10.0, 21)],
            2,
            Problem::CentredOnNeighbour { hole: false },
        ),
        (
            vec![
                square(0.0, 1),
                square(10.0, 11),
                face(
                    upright,
                    polygon(&[[-5.0, 0.0], [5.0, 0.0], [5.0, 10.0], [-5.0, 10.0]], 21),
                ),
            ],
            2,
            Problem::PlaneHoldsDirection,
        ),
        (
            vec![Section::Point([0.0, 0.0, 10.0]), square(10.0, 1)],
            1,
            Problem::CentredOnNeighbour { hole: false },
        ),
    ];
    for (sections, section, problem) in cases {
        let refused = match_sections(&sections).unwrap_err();
        assert_eq!(refused, Refused::Section { section, problem });
        assert!(
            refused.message().contains(&format!("section {section}")),
            "{}",
            refused.message()
        );
    }
}

#[test]
fn a_point_alone_with_a_face_and_points_at_both_ends_are_matched() {
    // A point at each end of a circle (a lens of two cones), and of a square: the face sent
    // as drawn, the points as given.
    for outer in [
        circle([0.0, 0.0], 5.0, 1),
        polygon(&[[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]], 1),
    ] {
        let drawn = loop_area(&curves(&outer), true);
        let matched = match_sections(&[
            Section::Point([0.0, 0.0, -10.0]),
            face(level(0.0), outer),
            Section::Point([0.0, 0.0, 10.0]),
        ])
        .unwrap();
        assert_eq!(matched[0], Matched::Point([0.0, 0.0, -10.0]));
        assert_eq!(matched[2], Matched::Point([0.0, 0.0, 10.0]));
        let Matched::Face { regions, .. } = &matched[1] else {
            panic!()
        };
        regions.check().unwrap();
        let area = loop_area(&regions.regions[0].outer, true);
        assert!(
            (area - drawn).abs() < 1e-9 * drawn,
            "{area} against {drawn}"
        );
    }
}

#[test]
fn circles_of_every_scale_on_a_tilted_and_a_reversed_plane_are_one_column() {
    // A circle to a circle, the second's plane tilted 30° and then reversed: one column if
    // their vertices carry onto each other, else two arcs each; the faces always valid, the
    // circle's area kept, at 1e-6 mm and at 1e5 mm.
    for scale in [1e-6, 1e-3, 1.0, 1e3, 1e5] {
        let (c, s) = (libm::cos(PI / 6.0), libm::sin(PI / 6.0));
        for x in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]] {
            let tilted = SketchPlane::Face(FaceFrame {
                origin: [0.0, 0.0, 4.0 * scale],
                x,
                y: [0.0, c, s],
            });
            let sections = [
                face(level(0.0), circle([0.0, 0.0], scale, 1)),
                face(tilted, circle([0.0, 0.0], 2.0 * scale, 2)),
            ];
            let matched = match_sections(&sections).unwrap();
            for (k, (outer, _)) in sent_loops(&matched).iter().enumerate() {
                let r = scale * (1.0 + k as f64);
                let area = loop_area(outer, true);
                assert!(
                    (area - PI * r * r).abs() <= 1e-9 * PI * r * r,
                    "scale {scale}, x {x:?}, section {k}: {area}"
                );
                if let Matched::Face { regions, .. } = &matched[k] {
                    regions.check().unwrap();
                }
            }
        }
    }
}

// The property: sections drawn at random as the profile would give them (polygons with
// corners pulled in, regular polygons with arcs of their circle between corners, circles, and
// half discs; a centred hole on every one or none; tilted, reversed, and far-off planes; tiny
// and huge scales; a point at either end), stacked up z (a loft that turns back is
// `a_loft_that_turns_back_is_never_sent_clockwise`'s), matched. Every `Ok` must be faces MakeFaces's check
// takes, each loop the same in count as its fellows', and enclosing the drawn loop's area;
// and the matching the same twice.

#[derive(Debug, Clone)]
struct Drawn {
    kind: u8,
    m: usize,
    turn: f64,
    pull: Vec<f64>,
    size: f64,
    centre: [f64; 2],
    tilt: f64,
    tilt_about: f64,
    reversed: bool,
}

fn drawn_strategy() -> impl Strategy<Value = Drawn> {
    (
        0u8..4,
        3usize..8,
        0.0..TAU,
        prop::collection::vec(0.6f64..1.0, 8),
        0.5f64..2.0,
        (-0.3f64..0.3, -0.3f64..0.3),
        prop_oneof![Just(0.0), 0.0f64..0.9, Just(1e-6)],
        0.0..TAU,
        any::<bool>(),
    )
        .prop_map(
            |(kind, m, turn, pull, size, centre, tilt, tilt_about, reversed)| Drawn {
                kind,
                m,
                turn,
                pull,
                size,
                centre: [centre.0, centre.1],
                tilt,
                tilt_about,
                reversed,
            },
        )
}

/// The outer loop `d` draws about `c` at size `r`, its IDs from `first`: counter-clockwise.
fn outer_loop(d: &Drawn, c: [f64; 2], r: f64, first: usize) -> Vec<LoopCurve> {
    let at = |a: f64, radius: f64| [c[0] + radius * libm::cos(a), c[1] + radius * libm::sin(a)];
    match d.kind {
        // Corners pulled in toward the centre, each in its own sector.
        0 => {
            let points: Vec<[f64; 2]> = (0..d.m)
                .map(|j| at(d.turn + TAU * j as f64 / d.m as f64, r * d.pull[j]))
                .collect();
            polygon(&points, first)
        }
        // A regular polygon, every other side an arc of its circle (counter-clockwise).
        1 => {
            let angles: Vec<f64> = (0..d.m)
                .map(|j| d.turn + TAU * j as f64 / d.m as f64)
                .collect();
            let points: Vec<[f64; 2]> = angles.iter().map(|&a| at(a, r)).collect();
            (0..d.m)
                .map(|j| {
                    let next = (j + 1) % d.m;
                    let ends = Some([id('p', first + j), id('p', first + next)]);
                    if j % 2 == 1 {
                        LoopCurve {
                            id: id('a', first + j),
                            ends,
                            sent: Curve::Arc {
                                center: c,
                                start: points[j],
                                end: points[next],
                                radius: r,
                                start_angle: angles[j],
                                end_angle: angles[j] + TAU / d.m as f64,
                            },
                        }
                    } else {
                        LoopCurve {
                            id: id('n', first + j),
                            ends,
                            sent: Curve::Line {
                                start: points[j],
                                end: points[next],
                            },
                        }
                    }
                })
                .collect()
        }
        2 => circle(c, r, first),
        // A half disc: its arc counter-clockwise from `turn`, then its diameter back.
        _ => {
            let (a, b) = (at(d.turn, r), at(d.turn + PI, r));
            vec![
                LoopCurve {
                    id: id('a', first),
                    ends: Some([id('p', first), id('p', first + 1)]),
                    sent: Curve::Arc {
                        center: c,
                        start: a,
                        end: b,
                        radius: r,
                        start_angle: d.turn,
                        end_angle: d.turn + PI,
                    },
                },
                LoopCurve {
                    id: id('n', first + 1),
                    ends: Some([id('p', first + 1), id('p', first)]),
                    sent: Curve::Line { start: b, end: a },
                },
            ]
        }
    }
}

/// A hole about `c`: a circle of `r`, or a square of circumradius `r` walked clockwise.
fn hole_loop(square: bool, c: [f64; 2], r: f64, first: usize) -> Vec<LoopCurve> {
    if square {
        let points: Vec<[f64; 2]> = (0..4)
            .rev()
            .map(|j| {
                let a = FRAC_PI_4 + FRAC_PI_2 * f64::from(j);
                [c[0] + r * libm::cos(a), c[1] + r * libm::sin(a)]
            })
            .collect();
        polygon(&points, first)
    } else {
        circle(c, r, first)
    }
}

/// The plane through (0, 0, `z`) with its normal z tilted `tilt` about the horizontal axis
/// at `about`, reversed if asked.
fn plane(on: [f64; 3], tilt: f64, about: f64, reversed: bool) -> Option<SketchPlane> {
    let (ca, sa) = (libm::cos(about), libm::sin(about));
    let (ct, st) = (libm::cos(tilt), libm::sin(tilt));
    // The normal turned `tilt` about the axis (cos about, sin about, 0).
    let n = [sa * st, -ca * st, ct];
    let axis = if reversed {
        [-1.0, 0.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let frame = FaceFrame::from_normal(on, n, axis).ok()?;
    Some(SketchPlane::Face(frame))
}

/// Two areas alike: to 1e-7 of the area, and past that to the rounding of coordinates `reach`
/// from the origin over a loop `size` across (each point moved by an ulp moves the area by
/// about its perimeter times it).
fn area_close(got: f64, want: f64, reach: f64, size: f64) -> bool {
    (got - want).abs() <= 1e-7 * want.abs() + 64.0 * f64::EPSILON * reach * 10.0 * size
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    #[test]
    fn every_match_is_faces_makefaces_takes_of_the_drawn_areas(
        drawn in prop::collection::vec(drawn_strategy(), 2..5),
        scale in prop_oneof![Just(1e-4), Just(1e-2), Just(1.0), Just(1e2), Just(1e4)],
        far in prop_oneof![Just(0.0), Just(1e5), Just(-3.7e5)],
        spacing in 1.0f64..4.0,
        holes in 0u8..3,
        first_point in any::<bool>(),
        last_point in any::<bool>(),
    ) {
        let mut sections = Vec::new();
        let mut drawn_areas: Vec<Option<(f64, Option<f64>)>> = Vec::new();
        let n = drawn.len();
        if first_point {
            sections.push(Section::Point([far, 0.0, -spacing * scale]));
            drawn_areas.push(None);
        }
        for (k, d) in drawn.iter().enumerate() {
            // Each section's plane through (far, 0, z), its loop about that point (moved a
            // little in its plane), so the sections stack up z however their planes tilt.
            let on = [far, 0.0, spacing * scale * k as f64];
            let Some(plane) = plane(on, d.tilt, d.tilt_about, d.reversed) else {
                return Ok(());
            };
            let SketchPlane::Face(frame) = plane else {
                return Ok(());
            };
            let from = [0, 1, 2].map(|i| on[i] - frame.origin[i]);
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let c = [
                dot(from, frame.x) + d.centre[0] * scale,
                dot(from, frame.y) + d.centre[1] * scale,
            ];
            let r = d.size * scale;
            let outer = outer_loop(d, c, r, k * 100 + 1);
            let hole = match holes {
                0 => None,
                h => Some(hole_loop(h == 2, c, 0.15 * r, k * 100 + 50)),
            };
            // The input itself, as MakeFaces would take it on its own plane.
            let input = FaceRegions {
                plane,
                regions: vec![Region {
                    outer: curves(&outer),
                    holes: hole.iter().map(|h| curves(h)).collect(),
                }],
            };
            prop_assume!(input.check().is_ok());
            drawn_areas.push(Some((
                loop_area(&curves(&outer), true),
                hole.as_ref().map(|h| loop_area(&curves(h), false)),
            )));
            sections.push(Section::Face { plane, outer, hole });
        }
        if last_point {
            sections.push(Section::Point([
                far,
                0.0,
                spacing * scale * n as f64 + spacing * scale,
            ]));
            drawn_areas.push(None);
        }
        let first = match_sections(&sections);
        let again = match_sections(&sections);
        prop_assert_eq!(&first, &again, "the matching differs between two runs");
        let matched = match first {
            Ok(m) => m,
            Err(refused) => {
                // A section in range, if it names one.
                if let Refused::Section { section, .. } = refused {
                    prop_assert!(section < sections.len(), "{:?}", refused);
                }
                let _ = refused.message();
                return Ok(());
            }
        };
        prop_assert_eq!(matched.len(), sections.len());
        let mut counts: Vec<(usize, usize)> = Vec::new();
        for (k, (m, want)) in matched.iter().zip(&drawn_areas).enumerate() {
            match (m, want, &sections[k]) {
                (Matched::Point(p), None, Section::Point(q)) => prop_assert_eq!(p, q),
                (
                    Matched::Face { regions, outer_from, hole_from, .. },
                    Some((outer_area, hole_area)),
                    Section::Face { outer, hole, .. },
                ) => {
                    if let Err(e) = regions.check() {
                        prop_assert!(false, "section {} sent as faces MakeFaces refuses: {}", k, e.message);
                    }
                    let region = &regions.regions[0];
                    prop_assert_eq!(outer_from.len(), region.outer.len());
                    prop_assert!(outer_from.iter().all(|&f| f < outer.len()));
                    let sent = loop_area(&region.outer, true);
                    prop_assert!(
                        area_close(sent, *outer_area, far.abs() + 10.0 * scale, scale),
                        "section {}'s outer loop sent enclosing {}, drawn {}",
                        k, sent, outer_area
                    );
                    if let (Some(want), Some(drawn_hole)) = (hole_area, hole) {
                        prop_assert_eq!(region.holes.len(), 1);
                        prop_assert_eq!(hole_from.len(), region.holes[0].len());
                        prop_assert!(hole_from.iter().all(|&f| f < drawn_hole.len()));
                        let sent = loop_area(&region.holes[0], false);
                        prop_assert!(
                            area_close(sent, *want, far.abs() + 10.0 * scale, scale),
                            "section {}'s hole sent enclosing {}, drawn {}",
                            k, sent, want
                        );
                    }
                    counts.push((
                        region.outer.len(),
                        region.holes.first().map_or(0, Vec::len),
                    ));
                }
                other => prop_assert!(false, "section {} matched as {:?}", k, other.0),
            }
        }
        prop_assert!(
            counts.iter().all(|&c| c == counts[0]),
            "the loops' counts differ: {:?}",
            counts
        );
    }
}

// The fake kernel's loft, from bytes a request couldn't make.

fn run<T: Send + std::fmt::Debug + 'static>(
    kernel: &FakeKernel,
    request: KernelRequest<T>,
) -> Result<T, silico_core::Error> {
    match kernel.submit(kernel.generation(), request).wait() {
        Outcome::Done(result) => result,
        Outcome::Superseded => panic!("superseded"),
    }
}

fn fake_faces(kernel: &FakeKernel, plane: SketchPlane, regions: Vec<Region>) -> BuiltData {
    run(
        kernel,
        KernelRequest::make_faces(&FaceRegions { plane, regions }).unwrap(),
    )
    .unwrap()
}

fn square_curves(h: f64, clockwise: bool) -> Vec<Curve> {
    let mut p = [[-h, -h], [h, -h], [h, h], [-h, h]];
    if clockwise {
        p.reverse();
    }
    (0..4)
        .map(|i| Curve::Line {
            start: p[i],
            end: p[(i + 1) % 4],
        })
        .collect()
}

fn one(outer: Vec<Curve>, holes: Vec<Vec<Curve>>) -> Vec<Region> {
    vec![Region { outer, holes }]
}

fn text(shape: &ShapeData) -> String {
    String::from_utf8(shape.brep().as_bytes().to_vec()).unwrap()
}

fn forged(text: &str) -> ShapeData {
    ShapeData::checked(Blob::inline(text.as_bytes().to_vec()), true)
}

/// The fake's lines of a loft of the square 5 at 0 to the square 10 at 10, its faces' lines
/// and its loft line; and of the square at 0 to a point.
fn fake_lofts(kernel: &FakeKernel) -> (String, String) {
    let a = fake_faces(kernel, level(0.0), one(square_curves(5.0, false), vec![]));
    let b = fake_faces(kernel, level(10.0), one(square_curves(10.0, false), vec![]));
    let two = run(
        kernel,
        KernelRequest::loft(
            &[
                LoftSection::Face(a.shape.clone()),
                LoftSection::Face(b.shape),
            ],
            true,
            false,
        )
        .unwrap(),
    )
    .unwrap();
    let cone = run(
        kernel,
        KernelRequest::loft(
            &[
                LoftSection::Face(a.shape),
                LoftSection::Point([0.0, 0.0, 7.0]),
            ],
            true,
            false,
        )
        .unwrap(),
    )
    .unwrap();
    (text(&two.shape), text(&cone.shape))
}

#[test]
fn the_fakes_own_lofts_read_back() {
    let kernel = FakeKernel::new(1).unwrap();
    let (two, cone) = fake_lofts(&kernel);
    for t in [&two, &cone] {
        assert!(FakeKernel::describe(&forged(t)).is_some(), "{t}");
        assert!(t.ends_with('\n'));
    }
    assert!(two.contains("\nloft 0 2 ruled open\n"), "{two}");
    assert!(
        cone.contains("\npoint 0 0 7\nloft 0 2 ruled open\n"),
        "{cone}"
    );
}

#[test]
fn forged_loft_and_point_lines_are_refused_never_read() {
    let kernel = FakeKernel::new(1).unwrap();
    let (two, cone) = fake_lofts(&kernel);
    let lines: Vec<&str> = two.lines().collect();
    let (header, fa, fb) = (lines[0], lines[1], lines[2]);
    let holed = text(
        &fake_faces(
            &kernel,
            level(10.0),
            one(square_curves(10.0, false), vec![square_curves(2.0, true)]),
        )
        .shape,
    );
    let fh = holed.lines().nth(1).unwrap().to_owned();
    let two_regions = text(
        &fake_faces(
            &kernel,
            level(10.0),
            vec![
                Region {
                    outer: square_curves(1.0, false),
                    holes: vec![],
                },
                Region {
                    outer: vec![Curve::Circle {
                        center: [5.0, 0.0],
                        radius: 1.0,
                    }],
                    holes: vec![],
                },
            ],
        )
        .shape,
    );
    let f2 = two_regions.lines().nth(1).unwrap().to_owned();
    let triangle = text(
        &fake_faces(
            &kernel,
            level(10.0),
            one(
                vec![
                    Curve::Line {
                        start: [-5.0, -5.0],
                        end: [5.0, -5.0],
                    },
                    Curve::Line {
                        start: [5.0, -5.0],
                        end: [0.0, 5.0],
                    },
                    Curve::Line {
                        start: [0.0, 5.0],
                        end: [-5.0, -5.0],
                    },
                ],
                vec![],
            ),
        )
        .shape,
    );
    let ft = triangle.lines().nth(1).unwrap().to_owned();
    let shape = |body: &[&str]| format!("{header}\n{}\n", body.join("\n"));
    let cases: Vec<(&str, String)> = vec![
        (
            "a count past its steps",
            shape(&[fa, fb, "loft 0 3 ruled open"]),
        ),
        ("one section", shape(&[fa, fb, "loft 1 1 ruled open"])),
        ("no section", shape(&[fa, "loft 1 0 ruled open"])),
        ("closed of two", shape(&[fa, fb, "loft 0 2 ruled closed"])),
        (
            "closed and smooth",
            shape(&[fa, fb, fa, "loft 0 3 smooth closed"]),
        ),
        (
            "a word not the fake's",
            shape(&[fa, fb, "loft 0 2 ruled ajar"]),
        ),
        (
            "a word not the fake's",
            shape(&[fa, fb, "loft 0 2 Ruled open"]),
        ),
        (
            "a first that overflows",
            shape(&[fa, fb, "loft 18446744073709551615 2 ruled open"]),
        ),
        ("a negative first", shape(&[fa, fb, "loft -1 3 ruled open"])),
        ("too few fields", shape(&[fa, fb, "loft 0 2 ruled"])),
        (
            "too many fields",
            shape(&[fa, fb, "loft 0 2 ruled open open"]),
        ),
        (
            "a stray point before",
            shape(&["point 0 0 5", fa, fb, "loft 1 2 ruled open"]),
        ),
        (
            "a stray point after",
            shape(&[fa, fb, "loft 0 2 ruled open", "point 0 0 5"]),
        ),
        ("a point alone", shape(&["point 0 0 5"])),
        (
            "a point between",
            shape(&[fa, "point 0 0 5", fb, "loft 0 3 ruled open"]),
        ),
        (
            "every section a point",
            shape(&["point 0 0 5", "point 0 0 9", "loft 0 2 ruled open"]),
        ),
        (
            "a point in a closed loft",
            shape(&["point 0 0 -5", fa, fb, "loft 0 3 ruled closed"]),
        ),
        (
            "a point not a number",
            shape(&[fa, "point NaN 0 7", "loft 0 2 ruled open"]),
        ),
        (
            "a point not finite",
            shape(&[fa, "point inf 0 7", "loft 0 2 ruled open"]),
        ),
        (
            "a point past a kilometre",
            shape(&[fa, "point 0 0 1000001", "loft 0 2 ruled open"]),
        ),
        (
            "a point of two coordinates",
            shape(&[fa, "point 0 7", "loft 0 2 ruled open"]),
        ),
        (
            "a point written otherwise",
            shape(&[fa, "point 0 0 7.0", "loft 0 2 ruled open"]),
        ),
        (
            "a point written otherwise",
            shape(&[fa, "point 0 0 +7", "loft 0 2 ruled open"]),
        ),
        (
            "a loft of a loft",
            shape(&[fa, fb, "loft 0 2 ruled open", fa, "loft 2 2 ruled open"]),
        ),
        (
            "two lofts of one pair",
            shape(&[fa, fb, "loft 0 2 ruled open", "loft 0 2 ruled open"]),
        ),
        (
            "faces of two regions",
            shape(&[fa, &f2, "loft 0 2 ruled open"]),
        ),
        (
            "counts that differ",
            shape(&[fa, &ft, "loft 0 2 ruled open"]),
        ),
        ("a hole on one", shape(&[fa, &fh, "loft 0 2 ruled open"])),
        (
            "a hole and a point",
            shape(&[&fh, "point 0 0 30", "loft 0 2 ruled open"]),
        ),
        (
            "the loft line twice in a row",
            format!("{}loft 0 2 ruled open\n", two),
        ),
        ("no newline at the end", two.trim_end().to_owned()),
        (
            "the cone's point line dropped",
            cone.replace("point 0 0 7\n", ""),
        ),
    ];
    for (what, bytes) in cases {
        let shape = forged(&bytes);
        assert_eq!(FakeKernel::describe(&shape), None, "{what}: read\n{bytes}");
        assert_eq!(FakeKernel::counts(&shape), None, "{what}: counted");
        let error = run(&kernel, KernelRequest::summarize(&shape)).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{what}: {error:?}");
    }
    // And the fake still lofts.
    let (again, _) = fake_lofts(&kernel);
    assert_eq!(again, two);
}

#[test]
fn a_forged_loft_count_of_the_largest_integer_is_refused() {
    // Broke (break-it): `Symbolic::read` sizes a loft step by `.then_some(count + 1)`, which evaluates
    // `count + 1` whether or not the loft's indices hold: a count of usize::MAX overflows and
    // panics ("attempt to add with overflow", fake.rs) on bytes a test hands the fake, where
    // every other forged line is refused as `invalid_input`.
    let kernel = FakeKernel::new(1).unwrap();
    let (two, _) = fake_lofts(&kernel);
    let bytes = two.replace(
        "loft 0 2 ruled open",
        "loft 0 18446744073709551615 ruled open",
    );
    let read = std::panic::catch_unwind(|| FakeKernel::describe(&forged(&bytes)));
    assert_eq!(read.ok(), Some(None), "read, or panicked");
}

#[test]
fn a_fake_loft_of_sections_that_arent_one_face_is_refused_naming_sections() {
    let kernel = FakeKernel::new(1).unwrap();
    let square = fake_faces(&kernel, level(0.0), one(square_curves(5.0, false), vec![]));
    let block = run(
        &kernel,
        KernelRequest::make(Primitive::Box {
            dx: 1.0,
            dy: 1.0,
            dz: 1.0,
        })
        .unwrap(),
    )
    .unwrap();
    let moved = run(
        &kernel,
        KernelRequest::translate(&square.shape, [0.0, 0.0, 10.0]).unwrap(),
    )
    .unwrap();
    let garbage = ShapeData::checked(Blob::inline(b"not a shape".to_vec()), true);
    let cases: [(ShapeData, &str); 3] = [
        (block, "section 1 isn't one face"),
        (moved.shape, "section 1 isn't one face"),
        (garbage, ""),
    ];
    for (other, words) in cases {
        let error = run(
            &kernel,
            KernelRequest::loft(
                &[
                    LoftSection::Face(square.shape.clone()),
                    LoftSection::Face(other),
                ],
                true,
                false,
            )
            .unwrap(),
        )
        .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidInput, "{error:?}");
        if !words.is_empty() {
            assert_eq!(error.parameter(), Some("sections"), "{error:?}");
            assert!(error.message().contains(words), "{}", error.message());
        }
    }
}

#[test]
fn a_fake_loft_at_the_cap_is_built_and_measured_by_its_frusta() {
    // 1,000 squares of side 10, 1 apart: a prism 999 high, 99,900 mm³ by its frusta; the
    // fake's counts the kernel's rule's (ruled: two end faces and four walls a span; four
    // edges a section and four side edges a span; four vertices a section).
    let kernel = FakeKernel::new(1).unwrap();
    let sections: Vec<LoftSection> = (0..1000)
        .map(|k| {
            LoftSection::Face(
                fake_faces(
                    &kernel,
                    level(k as f64),
                    one(square_curves(5.0, false), vec![]),
                )
                .shape,
            )
        })
        .collect();
    let built = run(
        &kernel,
        KernelRequest::loft(&sections, true, false).unwrap(),
    )
    .unwrap();
    let counts = built.history.result;
    assert_eq!(
        (counts.faces, counts.edges, counts.vertices),
        (2 + 4 * 999, 4 * 1000 + 4 * 999, 4 * 1000)
    );
    let summary = run(&kernel, KernelRequest::summarize(&built.shape)).unwrap();
    assert!(
        (summary.volume - 99_900.0).abs() < 1e-6,
        "{}",
        summary.volume
    );
    let mut past = sections.clone();
    past.push(sections[0].clone());
    let Err(error) = KernelRequest::loft(&past, true, false) else {
        panic!("1,001 sections sent")
    };
    assert_eq!(error.code(), ErrorCode::InvalidInput);
    assert_eq!(error.parameter(), Some("sections"));
}
