//! M6.L3's cases at the matching level (docs/ports/loft.md, section 8's row): where the core
//! cuts each loop, given each section's frame, worked by hand. A plane turned 30° needs a face
//! or a turned construction plane to sketch on, so these hand the matching the frames
//! themselves. Every angle is about the loop's own centre, in its own sketch's frame.

use silico_core::document::ElementId;
use silico_core::loft::{Corner, LoopCurve, Matched, Problem, Refused, Section, match_sections};
use silico_protocol::{Curve, FaceFrame, SketchPlane};

fn id(prefix: char, n: usize) -> ElementId {
    ElementId::new(&format!("{prefix}{n:07}")).unwrap()
}

fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> SketchPlane {
    SketchPlane::Face(FaceFrame { origin, x, y })
}

fn level(z: f64) -> SketchPlane {
    frame([0.0, 0.0, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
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

/// The square of side `side` centred at `c`, counter-clockwise from its lower left corner.
fn square(c: [f64; 2], side: f64, first: usize) -> Vec<LoopCurve> {
    let h = side / 2.0;
    polygon(
        &[
            [c[0] - h, c[1] - h],
            [c[0] + h, c[1] - h],
            [c[0] + h, c[1] + h],
            [c[0] - h, c[1] + h],
        ],
        first,
    )
}

/// Where each curve sent starts, as an angle in degrees in [0, 360) about `centre`.
fn start_angles(sent: &[Curve], centre: [f64; 2]) -> Vec<f64> {
    let mut angles: Vec<f64> = sent
        .iter()
        .map(|curve| {
            let s = match *curve {
                Curve::Line { start, .. } | Curve::Arc { start, .. } => start,
                Curve::Circle { center, radius } => [center[0] + radius, center[1]],
            };
            let mut a = libm::atan2(s[1] - centre[1], s[0] - centre[0]).to_degrees();
            if a < -1e-9 {
                a += 360.0;
            }
            a
        })
        .collect();
    angles.sort_by(f64::total_cmp);
    angles
}

fn assert_angles(what: &str, got: &[f64], want: &[f64]) {
    let mut want = want.to_vec();
    want.sort_by(f64::total_cmp);
    assert_eq!(got.len(), want.len(), "{what}: {got:?} against {want:?}");
    for (g, w) in got.iter().zip(&want) {
        assert!((g - w).abs() < 1e-6, "{what}: {got:?} against {want:?}");
    }
}

/// The hole sent of section `k`, and the outer loop.
fn sent(matched: &[Matched], k: usize) -> (Vec<Curve>, Vec<Curve>) {
    let Matched::Face { regions, .. } = &matched[k] else {
        panic!("section {k} is a point");
    };
    let region = &regions.regions[0];
    (
        region.outer.clone(),
        region.holes.first().cloned().unwrap_or_default(),
    )
}

#[test]
fn a_bores_circle_is_cut_where_the_square_holes_corners_lie_carried_by_the_holes_centres() {
    // Squares 20 apart: the first with a hole r 2 at (5, 0), the second a square hole of side
    // 4 at (−5, −5). Each hole is moved from its own centre to its partner's, so the square
    // hole's corners cut the circle at 45°, 135°, 225°, and 315° about its centre, beside
    // its own vertex at 0°.
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: square([0.0, 0.0], 20.0, 1),
            hole: Some(circle([5.0, 0.0], 2.0, 1)),
        },
        Section::Face {
            plane: level(20.0),
            outer: square([0.0, 0.0], 20.0, 11),
            hole: Some(polygon(
                &[[-7.0, -7.0], [-7.0, -3.0], [-3.0, -3.0], [-3.0, -7.0]],
                21,
            )),
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let (_, bore) = sent(&matched, 0);
    assert_angles(
        "bore",
        &start_angles(&bore, [5.0, 0.0]),
        &[0.0, 45.0, 135.0, 225.0, 315.0],
    );
}

#[test]
fn a_turned_second_plane_carries_its_hole_by_a_quarter_turn_in_the_plane() {
    // The second section's plane turned +30° about y (its normal (sin 30°, 0, cos 30°)), its x
    // global Y, so the carry is a quarter turn: sketch (x, y) to (−y, x). Its hole the
    // rectangle 4 × 2 about (−5, −5), corners (−3, −6), (−3, −4), (−7, −4), (−7, −6), which
    // land at 63.435°, 116.565°, 243.435°, and 296.565° about the bore's centre (a turn the
    // other way, or a mirror, gives the same four angles but pairs them otherwise: each is
    // checked in its corner's column below).
    let (s, c) = (0.5, 0.866_025_403_784_438_6);
    let turned = frame([0.0, 0.0, 20.0], [0.0, 1.0, 0.0], [-c, 0.0, s]);
    let rectangle = [[-3.0, -6.0], [-7.0, -6.0], [-7.0, -4.0], [-3.0, -4.0]];
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: square([0.0, 0.0], 20.0, 1),
            hole: Some(circle([5.0, 0.0], 2.0, 1)),
        },
        Section::Face {
            plane: turned,
            outer: square([0.0, 0.0], 20.0, 11),
            hole: Some(polygon(&rectangle, 21)),
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let (_, bore) = sent(&matched, 0);
    let atan = libm::atan2(2.0, 1.0).to_degrees();
    assert_angles(
        "bore",
        &start_angles(&bore, [5.0, 0.0]),
        &[0.0, atan, 180.0 - atan, 180.0 + atan, 360.0 - atan],
    );
    // Each cut in its corner's column: the corner (x, y) of the second sketch carried to
    // (−y, x) about the holes' centres, so (−3, −6), 2 right and 1 below the centre, cuts at
    // the angle of (1, 2): 63.435°.
    let Matched::Face {
        hole_starts: first, ..
    } = &matched[0]
    else {
        unreachable!()
    };
    let Matched::Face {
        hole_starts: second,
        regions,
        ..
    } = &matched[1]
    else {
        unreachable!()
    };
    let hole = &regions.regions[0].holes[0];
    for (corner, angle) in [
        ([-3.0, -6.0], atan),
        ([-3.0, -4.0], 180.0 - atan),
        ([-7.0, -4.0], 180.0 + atan),
        ([-7.0, -6.0], 360.0 - atan),
    ] {
        let at = second
            .iter()
            .zip(hole)
            .find_map(|(start, curve)| {
                let Curve::Line { start: s, .. } = curve else {
                    return None;
                };
                ((s[0] - corner[0]).abs() < 1e-9 && (s[1] - corner[1]).abs() < 1e-9)
                    .then_some(start.column)
            })
            .unwrap_or_else(|| panic!("no corner {corner:?}"));
        let piece = first.iter().position(|s| s.column == at).unwrap();
        let got = start_angles(&[sent(&matched, 0).1[piece]], [5.0, 0.0])[0];
        assert!(
            (got - angle).abs() < 1e-6,
            "{corner:?}: {got} against {angle}"
        );
    }
}

#[test]
fn the_port_reviews_mirrored_hole_is_cut_by_the_least_rotation_not_occts_mirror() {
    // A square of 20 centred (0, 1) on XY with a hole r 2 at (0, −5), to a square of 20
    // centred (0, 0, 15) on XZ with a triangle hole (0, 12), (−2, 9), (1.5, 9) in its
    // sketch's coordinates: the carry is the identity in sketch coordinates, so the circle is
    // cut at 84.639025°, −151.155340°, and −30.596789° about its centre (OCCT's mirrored
    // turn would give −84.639°, 151.155°, and 30.597°).
    let xz = frame([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: square([0.0, 1.0], 20.0, 1),
            hole: Some(circle([0.0, -5.0], 2.0, 1)),
        },
        Section::Face {
            plane: xz,
            outer: square([0.0, 15.0], 20.0, 11),
            hole: Some(polygon(&[[0.0, 12.0], [1.5, 9.0], [-2.0, 9.0]], 21)),
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let (_, bore) = sent(&matched, 0);
    assert_angles(
        "mirrored",
        &start_angles(&bore, [0.0, -5.0]),
        &[0.0, 84.639_025, 360.0 - 151.155_340, 360.0 - 30.596_789],
    );
}

#[test]
fn the_port_reviews_pentagon_cuts_the_square_at_its_corners_angles_on_a_turned_plane() {
    // A square of 20 on XY to a regular pentagon of circumradius 8, its first vertex at 90°,
    // on a plane turned +30° about y, its x the turned X, centred (−5, 0, 20): the square is
    // cut at 18°, 90°, 162°, −126°, and −54° (OCCT's turn the other way gives 9.2276°, 90°,
    // 170.7724°, −104.5872°, and −75.4128°), beside its own corners.
    let (s, c) = (0.5, 0.866_025_403_784_438_6);
    let turned = frame([-5.0, 0.0, 20.0], [c, 0.0, -s], [0.0, 1.0, 0.0]);
    let pentagon: Vec<[f64; 2]> = (0..5)
        .map(|k| {
            let a = (90.0 + 72.0 * f64::from(k)).to_radians();
            [8.0 * libm::cos(a), 8.0 * libm::sin(a)]
        })
        .collect();
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: square([0.0, 0.0], 20.0, 1),
            hole: None,
        },
        Section::Face {
            plane: turned,
            outer: polygon(&pentagon, 11),
            hole: None,
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let (outer, _) = sent(&matched, 0);
    assert_angles(
        "pentagon",
        &start_angles(&outer, [0.0, 0.0]),
        &[18.0, 45.0, 90.0, 135.0, 162.0, 225.0, 234.0, 306.0, 315.0],
    );
}

#[test]
fn an_ls_corner_is_carried_along_the_ray_from_its_centre_of_length() {
    // An L with legs 10 × 6, its centre the centroid of its curves by length, (4.6, 4.6),
    // lofted to a circle r 10: the side edge from the L's corner (10, 0) ends at the circle's
    // centre plus 10 (5.4, −4.6)/|(5.4, −4.6)| = (7.612432305, −6.484664556) (from the area
    // centroid it would be (7.828232548, −6.222441256), from the box's centre (7.071067812,
    // −7.071067812)).
    let l = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 6.0],
        [6.0, 6.0],
        [6.0, 10.0],
        [0.0, 10.0],
    ];
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: polygon(&l, 1),
            hole: None,
        },
        Section::Face {
            plane: level(20.0),
            outer: circle([0.0, 0.0], 10.0, 1),
            hole: None,
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let Matched::Face {
        outer_starts: first,
        ..
    } = &matched[0]
    else {
        unreachable!()
    };
    let corner = first
        .iter()
        .find(|s| s.corner == Some(Corner::Point(id('p', 2))))
        .unwrap();
    let Matched::Face {
        outer_starts: second,
        regions,
        ..
    } = &matched[1]
    else {
        unreachable!()
    };
    let piece = second
        .iter()
        .position(|s| s.column == corner.column)
        .unwrap();
    let Curve::Arc { start, .. } = regions.regions[0].outer[piece] else {
        panic!("{:?}", regions.regions[0].outer[piece]);
    };
    assert!((start[0] - 7.612_432_305).abs() < 1e-7, "{start:?}");
    assert!((start[1] + 6.484_664_556).abs() < 1e-7, "{start:?}");
}

#[test]
fn a_u_whose_centre_a_ray_leaves_through_it_three_times_is_refused() {
    // A U 10 wide and 10 high, its walls 2 thick and its base 6: its centre by length (5, 5)
    // lies inside it, but the ray toward (1, 10) meets it three times.
    let u = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, 10.0],
        [8.0, 10.0],
        [8.0, 6.0],
        [2.0, 6.0],
        [2.0, 10.0],
        [0.0, 10.0],
    ];
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: polygon(&u, 1),
            hole: None,
        },
        Section::Face {
            plane: level(20.0),
            outer: circle([5.0, 5.0], 10.0, 1),
            hole: None,
        },
    ];
    assert_eq!(
        match_sections(&sections),
        Err(Refused::Section {
            section: 0,
            problem: Problem::NotStarShaped { hole: false },
        })
    );
}

#[test]
fn two_vertices_a_billionth_of_a_radian_apart_merge_on_the_circle_and_are_refused() {
    // A loop with vertices at radii 5 and 3 from its centre, 1e-9 rad apart as seen from
    // it, lofted to a circle r 10: their rays cut the circle 1e-8 apart, within 1e-7, so they
    // are one column, which holds two vertices of one loop.
    let mut near = [3.0, 1e-9];
    let mut points = Vec::new();
    for _ in 0..20 {
        points = vec![[5.0, 0.0], near, [-4.0, 4.0], [-4.0, -4.0]];
        let c = silico_core::loft::loop_centre(&polygon(&points, 1));
        // The second vertex 3 from the centre, 1e-9 rad past the first's direction.
        let a = libm::atan2(0.0 - c[1], 5.0 - c[0]) + 1e-9;
        near = [c[0] + 3.0 * libm::cos(a), c[1] + 3.0 * libm::sin(a)];
    }
    let c = silico_core::loft::loop_centre(&polygon(&points, 1));
    let gap = libm::atan2(near[1] - c[1], near[0] - c[0]) - libm::atan2(0.0 - c[1], 5.0 - c[0]);
    assert!((gap - 1e-9).abs() < 1e-12, "{gap}");
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: polygon(&points, 1),
            hole: None,
        },
        Section::Face {
            plane: level(20.0),
            outer: circle([0.0, 0.0], 10.0, 1),
            hole: None,
        },
    ];
    assert_eq!(
        match_sections(&sections),
        Err(Refused::Section {
            section: 0,
            problem: Problem::VerticesInOneColumn { hole: false },
        })
    );
}

#[test]
fn every_curve_sent_says_its_column_and_its_sections_own_vertex_there() {
    // L6: the square's corners and the circle's vertex at 0° are five columns. On the square,
    // every column but the circle's has its corner, and the cut at (5, 0) none; on the
    // circle, the column at 0° has the circle's own vertex, the rest none.
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: square([0.0, 0.0], 10.0, 1),
            hole: None,
        },
        Section::Face {
            plane: level(20.0),
            outer: circle([0.0, 0.0], 5.0, 1),
            hole: None,
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let starts = |k: usize| match &matched[k] {
        Matched::Face { outer_starts, .. } => outer_starts.clone(),
        Matched::Point(_) => panic!(),
    };
    let (square, round) = (starts(0), starts(1));
    assert_eq!(
        square.iter().map(|s| s.column).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    assert_eq!(
        round.iter().map(|s| s.column).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    let corners: Vec<Option<Corner>> = square.iter().map(|s| s.corner.clone()).collect();
    assert_eq!(
        corners.iter().filter(|c| c.is_none()).count(),
        1,
        "{corners:?}"
    );
    for n in 1..=4 {
        assert!(
            corners.contains(&Some(Corner::Point(id('p', n)))),
            "{corners:?}"
        );
    }
    let circled: Vec<Option<Corner>> = round.iter().map(|s| s.corner.clone()).collect();
    assert_eq!(
        circled.iter().filter(|c| c.is_some()).collect::<Vec<_>>(),
        [&Some(Corner::Circle(id('c', 1)))]
    );
    // The two are in one column: the square's cut and the circle's vertex.
    let cut = square.iter().position(|s| s.corner.is_none()).unwrap();
    let vertex = round.iter().position(|s| s.corner.is_some()).unwrap();
    assert_eq!(square[cut].column, round[vertex].column);
}

#[test]
fn a_shallow_d_hole_lofted_to_a_circle_is_cut_into_three_walls_where_occts_snap_makes_two() {
    // docs/ports/loft.md, section 2's recorded divergence (the lofts oracle's case): squares
    // of side 10, the first round a shallow D, the line from (−2, 0) to (2, 0) and the arc
    // r 6 about (0, −√32) above it, the second 10 up round a circle r 1 at the origin. By
    // hand: the arc's half angle is asin(1/3), its length 12 asin(1/3) = 4.077668, and its
    // centroid 6 (1/3) / asin(1/3) − √32 = 0.228843 up; weighted by length with the line's
    // (4, at y 0), the D's centre is (0, 0.115264). Its vertices lie at atan2(∓0.115264, ±2):
    // 356.701585° and 183.298415°; the circle's vertex's ray, at 0°, meets its arc at
    // x = √(36 − (0.115264 + √32)²) = 1.637881. The holes are moved centre to centre on
    // parallel planes, so each is cut at 0°, 183.298415°, and 356.701585° about its own
    // centre: three walls each, which with the squares' four and the two ends make 9 faces.
    // OCCT's polar method snaps the cut at 0° to the vertex 3.3° away (within its 10%), and
    // FreeCAD builds 8.
    let root = libm::sqrt(32.0);
    let d = vec![
        LoopCurve {
            id: id('a', 1),
            ends: Some([id('p', 1), id('p', 2)]),
            sent: Curve::Arc {
                center: [0.0, -root],
                start: [-2.0, 0.0],
                end: [2.0, 0.0],
                radius: 6.0,
                start_angle: libm::atan2(root, -2.0),
                end_angle: libm::atan2(root, 2.0),
            },
        },
        LoopCurve {
            id: id('n', 1),
            ends: Some([id('p', 2), id('p', 1)]),
            sent: Curve::Line {
                start: [2.0, 0.0],
                end: [-2.0, 0.0],
            },
        },
    ];
    let sections = vec![
        Section::Face {
            plane: level(0.0),
            outer: square([0.0, 0.0], 10.0, 11),
            hole: Some(d),
        },
        Section::Face {
            plane: level(10.0),
            outer: square([0.0, 0.0], 10.0, 21),
            hole: Some(circle([0.0, 0.0], 1.0, 1)),
        },
    ];
    let matched = match_sections(&sections).unwrap();
    let half = libm::asin(1.0 / 3.0);
    let length = 12.0 * half;
    let centre = [0.0, length * (2.0 / half - root) / (4.0 + length)];
    assert!((centre[1] - 0.115264).abs() < 1e-6);
    let cuts = [0.0, 183.298415, 356.701585];
    let (outer, hole) = sent(&matched, 0);
    assert_angles(
        "first square",
        &start_angles(&outer, [0.0, 0.0]),
        &[45.0, 135.0, 225.0, 315.0],
    );
    assert_angles("D", &start_angles(&hole, centre), &cuts);
    let on_arc = hole.iter().any(|curve| {
        let Curve::Arc { start, end, .. } = *curve else {
            return false;
        };
        [start, end]
            .iter()
            .any(|p| (p[0] - 1.637881).abs() < 1e-6 && (p[1] - 0.115264).abs() < 1e-6)
    });
    assert!(on_arc, "the D's arc isn't cut at 0°: {hole:?}");
    let (outer, hole) = sent(&matched, 1);
    assert_angles(
        "second square",
        &start_angles(&outer, [0.0, 0.0]),
        &[45.0, 135.0, 225.0, 315.0],
    );
    assert_angles("circle", &start_angles(&hole, [0.0, 0.0]), &cuts);
}
