//! break-it (#707): the core's pairing of a real helix's raw history
//! (`History::checked_helix`), checked against where the hand puts each element, on the
//! profiles whose pairs the bridge once found by special cases: loops of two edges (each of
//! whose vertices the same two edges meet at), holes of every kind in one profile, a part
//! turn's last edge, the left hand and the reversed direction, and vertices a hair apart,
//! near the axis and far from it. The worker now reports only each edge's side faces and each
//! vertex's start, the first face's vertex nearest it; the core walks the rest from the
//! result's topology. Every pair must be where the screw motion puts it: each element where
//! turn b ends, the profile's turned b whole turns (or, the last of a half turn, half round)
//! and moved b pitches along the axis.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::f64::consts::PI;

use super::helix_profiles::{Z, closed, line, on, xz};
use silico_kernel::{
    Curve, ElementKind, ElementRef, FaceRegions, History, SketchPlane, describe_whole, helix,
    make_faces, summarize,
};
use silico_protocol::{Hand, helix_turns};

/// Where the screw motion takes `p` at the end of `b` of a helix's `turns` turns, whole turns
/// `whole` and a last half turn if `half`: up `b` pitches (down, reversed), and half round
/// about Z at the last end of a half turn.
fn moved(p: [f64; 3], b: u32, pitch: f64, whole: u32, half: bool, reversed: bool) -> [f64; 3] {
    let sign = if reversed { -1.0 } else { 1.0 };
    let turns = helix_turns(whole, if half { 0.5 } else { 0.0 });
    if half && b == turns {
        let rise = sign * pitch * (f64::from(whole) + 0.5);
        [-p[0], -p[1], p[2] + rise]
    } else {
        [p[0], p[1], p[2] + sign * pitch * f64::from(b)]
    }
}

/// Whether `a` and `b` agree to `tolerance` in each coordinate.
fn near(a: [f64; 3], b: [f64; 3], tolerance: f64) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= tolerance)
}

/// The least distance between two of `points`, infinite for fewer than two.
fn least_gap(points: &[[f64; 3]]) -> f64 {
    let mut least = f64::INFINITY;
    for (n, a) in points.iter().enumerate() {
        for b in &points[n + 1..] {
            let d = (0..3)
                .map(|k| (a[k] - b[k]) * (a[k] - b[k]))
                .sum::<f64>()
                .sqrt();
            least = least.min(d);
        }
    }
    least
}

/// The elements of `of` an input element's paired fate generates, by turn.
fn by_turn(history: &History, element: ElementRef, of: ElementKind) -> Vec<(u32, u32)> {
    let fate = history.fate(0, element).unwrap();
    let mut list: Vec<(u32, u32)> = fate
        .generated
        .iter()
        .filter(|r| r.element.kind == of)
        .map(|r| (r.position, r.element.index))
        .collect();
    list.sort_unstable();
    list
}

fn start(history: &History, element: ElementRef) -> u32 {
    let fate = history.fate(0, element).unwrap();
    assert_eq!(fate.modified.len(), 1, "{element}'s starts");
    fate.modified[0].element.index
}

/// Sweeps `regions` about Z and checks every pair the core made of the worker's raw history
/// against the hand: or, where OCCT refuses the helix, that it's refused as data.
fn pairs_by_hand(
    what: &str,
    regions: &FaceRegions,
    pitch: f64,
    whole: u32,
    half: bool,
    hand: Hand,
    reversed: bool,
) {
    let faces = make_faces(regions).unwrap();
    let part = if half { 0.5 } else { 0.0 };
    let turns = helix_turns(whole, part);
    let built = match helix(&faces.shape, &Z, pitch, whole, part, hand, reversed) {
        Ok(built) => built,
        Err(refused) => panic!(
            "{what}: refused: {} ({:?})",
            refused.message(),
            refused.kind()
        ),
    };
    let summary = summarize(&built.shape).unwrap();
    assert!(summary.valid, "{what}: not valid");
    let paired = built
        .history
        .checked_helix(turns)
        .unwrap_or_else(|fault| panic!("{what}: the pairs break the rule: {fault}"));
    let profile = describe_whole(&faces.shape).unwrap();
    let result = describe_whole(&built.shape).unwrap();
    let [low, high] = summary.bounds.unwrap();
    let scale = (0..3)
        .map(|k| (high[k] - low[k]) * (high[k] - low[k]))
        .sum::<f64>()
        .sqrt();
    // 1e-5 of the result's size, but never more than a tenth of the least gap between two
    // of the profile's vertices or two of its edges' middles, so an element taken for its
    // neighbour (a far, short chord's two ends) is off by ten times the tolerance at least.
    let middles: Vec<[f64; 3]> = profile.edges.iter().map(|e| e.middle).collect();
    let tolerance = (1e-5 * scale)
        .min(least_gap(&profile.vertices) / 10.0)
        .min(least_gap(&middles) / 10.0);
    let at = |p, b| moved(p, b, pitch, whole, half, reversed);
    // Each edge: its start the profile's edge, its end where each turn ends the profile's
    // moved there; its middle tells them apart.
    for (i, profile_edge) in (1u32..).zip(&profile.edges) {
        let e = ElementRef::edge(i);
        let middle = profile_edge.middle;
        let edge = |n: u32| &result.edges[n as usize - 1];
        let got = edge(start(&paired, e)).middle;
        assert!(
            near(got, middle, tolerance),
            "{what}: Edge{i}'s start at {got:?}, not {middle:?}"
        );
        let ends = by_turn(&paired, e, ElementKind::Edge);
        assert_eq!(
            ends.iter().map(|x| x.0).collect::<Vec<_>>(),
            (1..=turns).collect::<Vec<_>>(),
            "{what}: Edge{i}'s ends"
        );
        for (b, n) in ends {
            let (got, want) = (edge(n).middle, at(middle, b));
            assert!(
                near(got, want, tolerance),
                "{what}: Edge{i} where turn {b} ends at {got:?}, not {want:?}"
            );
        }
    }
    // Each vertex: its start the profile's vertex, its ends moved, and its side in each turn
    // an edge from where the turn before ends to where this one does.
    for (j, &point) in (1u32..).zip(&profile.vertices) {
        let v = ElementRef {
            kind: ElementKind::Vertex,
            index: j,
        };
        let vertex = |n: u32| result.vertices[n as usize - 1];
        let got = vertex(start(&paired, v));
        assert!(
            near(got, point, tolerance),
            "{what}: Vertex{j}'s start at {got:?}, not {point:?}"
        );
        let ends = by_turn(&paired, v, ElementKind::Vertex);
        assert_eq!(ends.len(), turns as usize, "{what}: Vertex{j}'s ends");
        for (b, n) in ends {
            let (got, want) = (vertex(n), at(point, b));
            assert!(
                near(got, want, tolerance),
                "{what}: Vertex{j} where turn {b} ends at {got:?}, not {want:?}"
            );
        }
        let sides = by_turn(&paired, v, ElementKind::Edge);
        assert_eq!(sides.len(), turns as usize, "{what}: Vertex{j}'s sides");
        for (t, n) in sides {
            let side = &result.edges[n as usize - 1];
            let (from, to) = (at(point, t - 1), at(point, t));
            assert!(
                near(side.start, from, tolerance) && near(side.end, to, tolerance)
                    || near(side.start, to, tolerance) && near(side.end, from, tolerance),
                "{what}: Vertex{j}'s side in turn {t} runs {:?} to {:?}, not {from:?} to {to:?}",
                side.start,
                side.end
            );
        }
    }
}

/// The half of the unit disc about (`x`, 0) away from the axis, counter-clockwise: an arc
/// and the line back.
fn half_disc(x: f64) -> Vec<Curve> {
    vec![
        Curve::Arc {
            center: [x, 0.0],
            start: [x, -1.0],
            end: [x, 1.0],
            radius: 1.0,
            start_angle: -PI / 2.0,
            end_angle: PI / 2.0,
        },
        line([x, 1.0], [x, -1.0]),
    ]
}

/// [`half_disc`] walked clockwise, as a hole runs.
fn half_disc_hole(x: f64) -> Vec<Curve> {
    vec![
        line([x, -1.0], [x, 1.0]),
        Curve::Arc {
            center: [x, 0.0],
            start: [x, 1.0],
            end: [x, -1.0],
            radius: 1.0,
            start_angle: PI / 2.0,
            end_angle: -PI / 2.0,
        },
    ]
}

fn circle(x: f64, z: f64, radius: f64) -> Vec<Curve> {
    vec![Curve::Circle {
        center: [x, z],
        radius,
    }]
}

#[test]
fn a_half_disc_left_handed_and_reversed_with_a_half_turn_pairs_by_hand() {
    let regions = xz(half_disc(10.0));
    pairs_by_hand("half disc", &regions, 5.0, 2, true, Hand::Left, true);
    pairs_by_hand(
        "half disc, right",
        &regions,
        5.0,
        3,
        false,
        Hand::Right,
        false,
    );
}

#[test]
fn an_annulus_of_two_circles_pairs_by_hand() {
    let regions = on(
        SketchPlane::Xz,
        circle(10.0, 0.0, 2.0),
        vec![circle(10.0, 0.0, 1.0)],
    );
    pairs_by_hand("annulus", &regions, 5.0, 3, true, Hand::Right, false);
}

#[test]
fn a_square_with_a_half_disc_hole_pairs_by_hand() {
    // The hole's two vertices each where the same two edges meet: the case the bridge once
    // told apart by which side began where the last ended.
    let regions = on(
        SketchPlane::Xz,
        closed(&[[8.5, -2.0], [12.0, -2.0], [12.0, 2.0], [8.5, 2.0]]),
        vec![half_disc_hole(10.0)],
    );
    pairs_by_hand(
        "square, half disc hole",
        &regions,
        5.0,
        2,
        true,
        Hand::Right,
        false,
    );
    pairs_by_hand(
        "square, half disc hole, left",
        &regions,
        5.0,
        2,
        false,
        Hand::Left,
        true,
    );
}

#[test]
fn a_profile_with_a_circle_a_half_disc_and_a_triangle_for_holes_pairs_by_hand() {
    let regions = on(
        SketchPlane::Xz,
        closed(&[[6.0, -2.0], [15.0, -2.0], [15.0, 2.0], [6.0, 2.0]]),
        vec![
            circle(7.5, 0.0, 0.8),
            half_disc_hole(10.0),
            closed(&[[12.5, -1.0], [13.5, 1.0], [14.5, -1.0]]),
        ],
    );
    pairs_by_hand("three holes", &regions, 6.0, 3, true, Hand::Right, false);
}

#[test]
fn a_twelve_sided_polygon_pairs_by_hand() {
    let corner = |i: u32| {
        let a = 2.0 * PI * f64::from(i % 12) / 12.0;
        [10.0 + 1.5 * libm::cos(a), 1.5 * libm::sin(a)]
    };
    let regions = xz((0..12).map(|i| line(corner(i), corner(i + 1))).collect());
    pairs_by_hand("12-gon", &regions, 5.0, 2, true, Hand::Left, false);
}

#[test]
fn a_square_with_a_corner_cut_a_micrometre_pairs_by_hand() {
    // Two vertices 1.4 µm apart: each vertex's start is the first face's vertex nearest it,
    // and each walk must stay on its own.
    let regions = xz(closed(&[
        [9.5, -0.5],
        [10.5, -0.5],
        [10.5, 0.5 - 1e-3],
        [10.5 - 1e-3, 0.5],
        [9.5, 0.5],
    ]));
    pairs_by_hand("cut corner", &regions, 5.0, 3, true, Hand::Right, false);
}

#[test]
fn a_short_chord_far_from_the_axis_builds_and_pairs_by_hand() {
    // 300 from the axis, a chord of 0.01: where OCCT raises tolerances far out, one first-face
    // vertex's tolerance can hold its neighbour (the bridge's old `the_nearest`). The real
    // kernel builds it (the review's run, 2026-12-18), so a pairing that goes wrong here, a
    // start shared or a tie the worker refuses, fails this test rather than passing as a
    // refusal.
    let regions = xz(closed(&[
        [300.0, -0.5],
        [301.0, -0.5],
        [301.0, 0.5],
        [300.99, 0.5],
        [300.0, 0.5],
    ]));
    let faces = make_faces(&regions).unwrap();
    if let Err(refused) = helix(&faces.shape, &Z, 10.0, 2, 0.5, Hand::Right, false) {
        panic!("the far chord is refused: {}", refused.message());
    }
    pairs_by_hand("far chord", &regions, 10.0, 2, true, Hand::Right, false);
}
