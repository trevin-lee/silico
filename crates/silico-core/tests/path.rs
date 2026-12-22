//! M6.S3, a sweep's path (docs/ports/sweep.md, section 7, *The path*): a sketch's curves
//! read as one chain, and the chain placed against the profile, each rule on sketches drawn
//! by hand, each value worked by hand. The profile is on XY at the origin and the path on
//! XZ (its sketch x global x, its y global z), as section 2's probes have them.

use std::f64::consts::PI;

use silico_core::ErrorCode;
use silico_core::document::OriginPlane;
use silico_core::path::{Placed, place};
use silico_core::profile::{Chain, Region};
use silico_protocol::vec3::{cross, dot, norm, normalize, sub};
use silico_protocol::{Curve, FaceFrame, SketchPlane, SweepOrientation};

use super::draw::{Draw, close, sweeping};
use super::paths::{chain, disc, on_xz, region, square};

fn refused_chain(d: &Draw) -> Vec<String> {
    match d.chain() {
        Ok(c) => panic!("made a chain: {c:#?}"),
        Err(r) => {
            for e in r.errors() {
                assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
                assert!(e.suggestion().is_some(), "{e}");
            }
            r.errors().iter().map(|e| e.message().to_owned()).collect()
        }
    }
}

fn placed(path: &Draw, profile: &Region, orientation: SweepOrientation) -> Result<Placed, String> {
    place(
        sweeping(),
        &chain(path),
        SketchPlane::Xz,
        SketchPlane::Xy,
        profile,
        orientation,
    )
    .map_err(|e| {
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
        assert!(e.suggestion().is_some(), "{e}");
        e.message().to_owned()
    })
}

/// The refusal of `path` followed with `profile`, whole.
fn refused(path: &Draw, profile: &Region) -> silico_core::Error {
    match place(
        sweeping(),
        &chain(path),
        SketchPlane::Xz,
        SketchPlane::Xy,
        profile,
        SweepOrientation::Follow,
    ) {
        Ok(p) => panic!("placed: {p:?}"),
        Err(e) => e,
    }
}

fn follow(path: &Draw, profile: &Region) -> Result<Placed, String> {
    placed(path, profile, SweepOrientation::Follow)
}

fn fixed(path: &Draw, profile: &Region) -> Result<Placed, String> {
    placed(path, profile, SweepOrientation::Fixed)
}

/// A path of one line on XZ, from (x0, z0) to (x1, z1).
fn line(x0: f64, z0: f64, x1: f64, z1: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(x0, z0), d.point(x1, z1));
    d.line(&a, &b);
    d
}

/// A path of one arc on XZ about (cx, cz), counter-clockwise from (sx, sz) to (ex, ez).
fn arc(cx: f64, cz: f64, start: (f64, f64), end: (f64, f64)) -> Draw {
    let mut d = on_xz(Draw::new());
    let c = d.point(cx, cz);
    let (s, e) = (d.point(start.0, start.1), d.point(end.0, end.1));
    d.arc(&c, &s, &e);
    d
}

fn first_point(p: &Placed) -> [f64; 2] {
    match p.path.curves[0] {
        Curve::Line { start, .. } | Curve::Arc { start, .. } => start,
        Curve::Circle { center, radius } => [center[0] + radius, center[1]],
    }
}

// --- The chain --------------------------------------------------------------------------

#[test]
fn a_sketch_with_no_curve_is_no_path() {
    let mut d = on_xz(Draw::new());
    let a = d.point(0.0, 0.0);
    let b = d.point(0.0, 1.0);
    d.construction_line(&a, &b);
    assert_eq!(
        refused_chain(&d),
        ["the sketch has no curves to make a path of"]
    );
}

#[test]
fn two_lines_apart_are_two_pieces_s16() {
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(0.0, 0.0), d.point(0.0, 10.0));
    let (c, e) = (d.point(5.0, 0.0), d.point(5.0, 10.0));
    let first = d.line(&a, &b);
    let second = d.line(&c, &e);
    assert_eq!(
        refused_chain(&d),
        [format!(
            "the path is in 2 pieces (line {first}; line {second}): a path is one chain of curves, each ending where the next starts"
        )]
    );
}

#[test]
fn a_t_is_a_branch_s20() {
    let mut d = on_xz(Draw::new());
    let (a, b, c, e) = (
        d.point(0.0, 0.0),
        d.point(0.0, 10.0),
        d.point(0.0, 20.0),
        d.point(10.0, 10.0),
    );
    d.line(&a, &b);
    d.line(&b, &c);
    d.line(&b, &e);
    assert_eq!(
        refused_chain(&d),
        [format!(
            "3 curve ends meet at point {b}: a path's points each join two curves"
        )]
    );
}

#[test]
fn a_figure_eight_crosses_itself() {
    // Two triangles sharing no point, their sides crossing at (5, 5).
    let mut d = on_xz(Draw::new());
    let corners = [(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)];
    let ids: Vec<String> = corners.iter().map(|&(x, z)| d.point(x, z)).collect();
    let lines: Vec<String> = (0..4).map(|k| d.line(&ids[k], &ids[(k + 1) % 4])).collect();
    let refused = refused_chain(&d);
    assert_eq!(
        refused,
        [format!("line {} and line {} cross", lines[0], lines[2])]
    );
}

/// A line up to (0, 10), then a line on at `angle` radians from straight on.
fn bent(angle: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(0.0, 0.0), d.point(0.0, 10.0));
    let c = d.point(10.0 * libm::sin(angle), 10.0 + 10.0 * libm::cos(angle));
    d.line(&a, &b);
    d.line(&b, &c);
    d
}

#[test]
fn a_corner_is_refused_naming_its_point_and_a_tangent_joint_is_one_chain() {
    let refused = refused_chain(&bent(PI / 2.0));
    assert_eq!(refused.len(), 1);
    assert!(
        refused[0].contains("rad at point p0000002, from line n0000004 to line n0000005"),
        "{refused:?}"
    );
    // A thousandth of a degree, 1.745e-5 rad, is a corner too.
    assert_eq!(refused_chain(&bent(1e-3_f64.to_radians())).len(), 1);
    // Either side of the 1e-6 rad tolerance.
    assert_eq!(refused_chain(&bent(2e-6)).len(), 1);
    assert!(!chain(&bent(5e-7)).closed);
    assert_eq!(chain(&bent(0.0)).curves.len(), 2);
    // A line and the quarter arc tangent to it, curving on.
    let mut d = on_xz(Draw::new());
    let (a, b, c, e) = (
        d.point(0.0, 0.0),
        d.point(0.0, 10.0),
        d.point(10.0, 10.0),
        d.point(10.0, 20.0),
    );
    d.line(&a, &b);
    d.arc(&c, &e, &b);
    let made = chain(&d);
    assert_eq!(made.curves.len(), 2);
    assert!(!made.closed);
}

#[test]
fn an_open_chain_walks_from_its_end_with_the_least_id_and_a_closed_one_from_its_least_point() {
    // Drawn from its top: the walk starts at the bottom point, the first drawn.
    let mut d = on_xz(Draw::new());
    let (bottom, middle, top) = (d.point(0.0, 0.0), d.point(0.0, 10.0), d.point(0.0, 20.0));
    d.line(&top, &middle);
    d.line(&middle, &bottom);
    let made = chain(&d);
    let points: Vec<String> = made.points().iter().map(|p| p.to_string()).collect();
    assert_eq!(points, [bottom.clone(), middle.clone(), top.clone()]);
    assert!(made.curves.iter().all(|e| e.reversed));
    // A circle drawn as two half arcs, the lower drawn first: from the first end point,
    // (10, 0), along the arc with the smaller ID there, the lower one walked backwards.
    let mut d = on_xz(Draw::new());
    let (c, right, left) = (d.point(0.0, 0.0), d.point(10.0, 0.0), d.point(-10.0, 0.0));
    let lower = d.arc(&c, &left, &right);
    let upper = d.arc(&c, &right, &left);
    let made = chain(&d);
    assert!(made.closed);
    let walked: Vec<(String, bool)> = made
        .curves
        .iter()
        .map(|e| (e.curve.to_string(), e.reversed))
        .collect();
    assert_eq!(walked, [(lower, true), (upper, true)]);
    let points: Vec<String> = made.points().iter().map(|p| p.to_string()).collect();
    assert_eq!(points, [right, left]);
    // A circle alone is closed, with no points.
    let mut d = on_xz(Draw::new());
    d.circle(0.0, 0.0, 20.0);
    let made = chain(&d);
    assert!(made.closed && made.points().is_empty());
}

// --- Where it starts --------------------------------------------------------------------

#[test]
fn a_path_off_the_profiles_plane_is_refused_with_each_ends_distance_s7_s7b() {
    let profile = disc(0.0, 0.0, 2.0);
    assert_eq!(
        follow(&line(0.0, -10.0, 0.0, 20.0), &profile),
        Err("the path doesn't start on the profile's plane: its ends, points p0000001 and p0000002, are 10 mm and 20 mm from it".to_owned())
    );
    assert_eq!(
        follow(&line(0.0, 5.0, 0.0, 25.0), &profile),
        Err("the path doesn't start on the profile's plane: its ends, points p0000001 and p0000002, are 5 mm and 25 mm from it".to_owned())
    );
}

#[test]
fn a_path_starts_at_its_end_on_the_plane_however_its_drawn_s7c() {
    let profile = disc(0.0, 0.0, 2.0);
    for path in [line(10.0, 0.0, 10.0, 20.0), line(10.0, 20.0, 10.0, 0.0)] {
        let p = follow(&path, &profile).unwrap();
        assert_eq!(p.placement, 0.0);
        assert_eq!(
            p.path.curves,
            [Curve::Line {
                start: [10.0, 0.0],
                end: [10.0, 20.0]
            }]
        );
    }
}

#[test]
fn of_two_ends_on_the_plane_the_one_inside_or_on_the_profile_starts() {
    // A half circle about (5, 0), from the origin up and over to (10, 0), each way.
    let up_and_over = || arc(5.0, 0.0, (10.0, 0.0), (0.0, 0.0));
    let starts = |profile: &Region| follow(&up_and_over(), profile).map(|p| first_point(&p));
    assert_eq!(starts(&disc(0.0, 0.0, 2.0)), Ok([0.0, 0.0]));
    assert_eq!(starts(&disc(10.0, 0.0, 2.0)), Ok([10.0, 0.0]));
    // On the outer loop: a disc about (−2, 0) through the origin.
    assert_eq!(starts(&disc(-2.0, 0.0, 2.0)), Ok([0.0, 0.0]));
    let both = starts(&disc(5.0, 0.0, 20.0)).unwrap_err();
    assert!(both.contains("and both inside the profile"), "{both}");
    let neither = starts(&disc(30.0, 0.0, 2.0)).unwrap_err();
    assert!(
        neither.contains("and neither inside the profile"),
        "{neither}"
    );
}

#[test]
fn a_path_walked_from_its_far_end_runs_against_each_curve_as_drawn() {
    // Two lines on XZ through (0, 0), (0, 10), and (0, 20), drawn downward, top to middle
    // and middle to bottom. The chain walks from its end with the least ID; the sweep starts
    // from its end on the profile's plane, z = 0, the bottom. With the top drawn first, the
    // chain walks down, with each line as drawn, and the sweep walks it back up, against
    // each: middle to bottom, then top to middle, both reversed. With the bottom drawn first,
    // the chain already walks up, against each line, and the sweep keeps that walk.
    let downward = |top_first: bool| {
        let mut d = on_xz(Draw::new());
        let (top, middle, bottom) = if top_first {
            let top = d.point(0.0, 20.0);
            let middle = d.point(0.0, 10.0);
            (top, middle, d.point(0.0, 0.0))
        } else {
            let bottom = d.point(0.0, 0.0);
            let middle = d.point(0.0, 10.0);
            (d.point(0.0, 20.0), middle, bottom)
        };
        let upper = d.line(&top, &middle);
        let lower = d.line(&middle, &bottom);
        (d, [lower, upper], [bottom, middle, top])
    };
    for top_first in [true, false] {
        let (d, [lower, upper], [bottom, middle, top]) = downward(top_first);
        let placed = follow(&d, &disc(0.0, 0.0, 2.0)).unwrap();
        assert_eq!(first_point(&placed), [0.0, 0.0], "top first {top_first}");
        let walked: Vec<(String, Option<[String; 2]>, bool)> = placed
            .edges
            .iter()
            .map(|e| {
                (
                    e.curve.to_string(),
                    e.ends.as_ref().map(|[a, b]| [a.to_string(), b.to_string()]),
                    e.reversed,
                )
            })
            .collect();
        assert_eq!(
            walked,
            [
                (lower, Some([bottom, middle.clone()]), true),
                (upper, Some([middle, top]), true),
            ],
            "top first {top_first}"
        );
    }
}

#[test]
fn a_path_starting_along_the_plane_is_refused() {
    // A line on XY's plane, z = 0, then nothing: both ends on it, one inside.
    let profile = disc(0.0, 0.0, 2.0);
    let refused = follow(&line(0.0, 0.0, 10.0, 0.0), &profile).unwrap_err();
    assert!(
        refused.starts_with("the path starts along the profile's plane at point p0000001"),
        "{refused}"
    );
}

// --- A closed path ----------------------------------------------------------------------

#[test]
fn a_closed_path_is_placed_where_it_crosses_inside_the_profile_s8_s8c() {
    let mut ring = on_xz(Draw::new());
    ring.circle(0.0, 0.0, 20.0);
    // S8: the profile at the circle's own start, angle 0.
    assert_eq!(follow(&ring, &disc(20.0, 0.0, 2.0)).unwrap().placement, 0.0);
    // S8c: half a turn along, 20π.
    let p = follow(&ring, &disc(-20.0, 0.0, 2.0)).unwrap();
    assert!(close(p.placement, 20.0 * PI, 1e-12), "{}", p.placement);
}

#[test]
fn a_closed_path_meeting_the_plane_inside_at_no_point_or_two_or_touching_it_is_refused() {
    let mut ring = on_xz(Draw::new());
    ring.circle(0.0, 0.0, 20.0);
    let none = follow(&ring, &disc(0.0, 0.0, 2.0)).unwrap_err();
    assert_eq!(
        none,
        "the closed path doesn't meet the profile's plane inside the profile"
    );
    let two = follow(&ring, &disc(0.0, 0.0, 30.0)).unwrap_err();
    assert!(two.contains("at 2 points inside the profile"), "{two}");
    // A ring r 20 resting on the plane at the origin, its tangent in it.
    let mut resting = on_xz(Draw::new());
    resting.circle(0.0, 20.0, 20.0);
    let touch = follow(&resting, &disc(0.0, 0.0, 2.0)).unwrap_err();
    assert!(touch.contains("touches the profile's plane"), "{touch}");
    // A closed path is never swept fixed.
    let fixed_ring = fixed(&ring, &disc(20.0, 0.0, 2.0)).unwrap_err();
    assert!(
        fixed_ring.starts_with("a closed path can't be swept fixed"),
        "{fixed_ring}"
    );
}

#[test]
fn a_closed_path_running_along_the_plane_over_the_profile_is_refused() {
    // A stadium on XZ: its lower side the line z = 0 from (−10, 0) to (10, 0), right over a
    // disc at the origin, its ends round arcs r 5 up to the line z = 10.
    let mut d = on_xz(Draw::new());
    let (a, b, c, e) = (
        d.point(-10.0, 0.0),
        d.point(10.0, 0.0),
        d.point(10.0, 10.0),
        d.point(-10.0, 10.0),
    );
    let (right, left) = (d.point(10.0, 5.0), d.point(-10.0, 5.0));
    d.line(&a, &b);
    d.arc(&right, &b, &c);
    d.line(&c, &e);
    d.arc(&left, &e, &a);
    let along = follow(&d, &disc(0.0, 0.0, 2.0)).unwrap_err();
    assert!(
        along.contains("touches the profile's plane inside the profile on line"),
        "{along}"
    );
}

#[test]
fn a_closed_path_crossing_inside_and_touching_inside_meets_it_twice() {
    // On XZ, walked from the left: up x = −5 (crossing at x −5, inside the disc r 10), over
    // a half circle r 10 about (5, 5), down x = 15 (crossing outside), a half circle r 2.5
    // under (12.5, −20), up x = 10, a half circle r 5 about (5, −5) whose top touches the
    // plane at (5, 0, 0), inside, down x = 0, and a half circle r 2.5 under (−2.5, −20).
    let mut d = on_xz(Draw::new());
    let p = |d: &mut Draw, x: f64, z: f64| d.point(x, z);
    let (l0, l1) = (p(&mut d, -5.0, -20.0), p(&mut d, -5.0, 5.0));
    let (r0, r1) = (p(&mut d, 15.0, 5.0), p(&mut d, 15.0, -20.0));
    let (u0, u1) = (p(&mut d, 10.0, -20.0), p(&mut d, 10.0, -5.0));
    let (v0, v1) = (p(&mut d, 0.0, -5.0), p(&mut d, 0.0, -20.0));
    let (top, right, bump, left) = (
        p(&mut d, 5.0, 5.0),
        p(&mut d, 12.5, -20.0),
        p(&mut d, 5.0, -5.0),
        p(&mut d, -2.5, -20.0),
    );
    d.line(&l0, &l1);
    d.arc(&top, &r0, &l1);
    d.line(&r0, &r1);
    d.arc(&right, &u0, &r1);
    d.line(&u0, &u1);
    let touching = d.arc(&bump, &u1, &v0);
    d.line(&v0, &v1);
    d.arc(&left, &l0, &v1);
    let profile = disc(0.0, 0.0, 10.0);
    let twice = follow(&d, &profile).unwrap_err();
    assert!(twice.contains("at 2 points inside the profile"), "{twice}");
    // A smaller disc holds the crossing alone, and the path is placed there. The walk leaves
    // (−5, −20) along the arc, whose ID is the smaller there, so it meets the crossing 20
    // before its end, 80 + 20π round: at 60 + 20π.
    let placed = follow(&d, &disc(-5.0, 0.0, 2.0)).unwrap();
    assert_eq!(first_point(&placed), [-5.0, -20.0]);
    assert!(
        close(placed.placement, 60.0 + 20.0 * PI, 1e-12),
        "{}",
        placed.placement
    );
    // And a disc about the touch alone is refused as a touch, on the bump's arc.
    let touch = follow(&d, &disc(5.0, 0.0, 2.0)).unwrap_err();
    assert!(
        touch.contains(&format!(
            "touches the profile's plane inside the profile on arc {touching}"
        )),
        "{touch}"
    );
}

#[test]
fn a_closed_s_bend_whose_inflection_lies_in_the_plane_at_the_profile_is_refused() {
    // On XZ: an arc r 5 about (0, 5) from (0, 10) down its left to the origin, heading +x,
    // and on through the inflection along an arc r 5 about (0, −5) down its right to
    // (0, −10); then round under (0, −18) r 8, up x = 8 (crossing at x 8, outside the disc
    // r 2), and over (0, 2) r 8 back to (0, 10).
    let mut d = on_xz(Draw::new());
    let (origin, high, low) = (d.point(0.0, 0.0), d.point(0.0, 10.0), d.point(0.0, -10.0));
    let (foot, head) = (d.point(8.0, -18.0), d.point(8.0, 2.0));
    let (upper, lower, under, over) = (
        d.point(0.0, 5.0),
        d.point(0.0, -5.0),
        d.point(0.0, -18.0),
        d.point(0.0, 2.0),
    );
    d.arc(&upper, &high, &origin);
    d.arc(&lower, &low, &origin);
    d.arc(&under, &low, &foot);
    d.line(&foot, &head);
    d.arc(&over, &head, &high);
    let made = chain(&d);
    assert!(made.closed);
    let inflection = follow(&d, &disc(0.0, 0.0, 2.0)).unwrap_err();
    assert!(
        inflection.contains("touches the profile's plane inside the profile"),
        "{inflection}"
    );
    // The crossing at x 8 alone is a path's start.
    assert!(follow(&d, &disc(8.0, 0.0, 2.0)).is_ok());
}

/// A closed path on XZ: an arc r 5 about (4, 3) up its left from (0, 6) round to the
/// joint at (8, 0), the line on along (0.6, 0.8) to (20, 16), an arc r 5 about (16, 19)
/// over to (12, 22), and the line back to (0, 6). Its joint stored `off` from (8, 0): moved
/// toward the first arc's centre and back along the path, by a residue.
fn tilted_stadium(off: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let (u, t) = ((0.8, -0.6), (0.6, 0.8));
    let (c1, c2) = (d.point(4.0, 3.0), d.point(16.0, 19.0));
    let j = d.point(
        8.0 - off * u.0 - 0.375 * off * t.0,
        -off * u.1 - 0.375 * off * t.1,
    );
    let (j2, k, m) = (d.point(20.0, 16.0), d.point(12.0, 22.0), d.point(0.0, 6.0));
    d.line(&j, &j2);
    d.arc(&c2, &j2, &k);
    d.line(&k, &m);
    d.arc(&c1, &m, &j);
    d
}

#[test]
fn a_closed_path_crossing_the_plane_at_a_joint_is_placed_there_whatever_its_rounding() {
    // The robustness review's probe: the joint's line ends at the stored point, its arc at
    // its own, a residue either side of the plane; each must not leave the crossing to the
    // other: the closed path is placed at the joint for each, as without one. The walk
    // starts at the joint, the chain's least point, so the placement is 0, or the whole way
    // round, 40 + 10π, the same place.
    let profile = disc(8.0, 0.0, 2.0);
    let total = 40.0 + 10.0 * PI;
    for off in [0.0, 1e-14, 1e-12, 1e-8, -1e-12, -1e-8] {
        let p = follow(&tilted_stadium(off), &profile)
            .unwrap_or_else(|e| panic!("off {off}: {e}"))
            .placement;
        assert!(p.min(total - p).abs() <= 1e-7, "off {off}: {p}");
    }
}

/// SW-10's path (docs/ports/sweep.md, section 7, *A crossing at a joint can be lost or
/// counted twice*): with s the sine of its slope, c = √(1 − s²), u = (c, −s) and n = (s, c)
/// on XZ (height the sketch's y), J = (0, `h_j`) and K = J + 20u, a line J to K; an arc
/// about C1 = K + 5n from K to M = K + 10n; a line from M to S = C2 + (5 + `rho`)n,
/// C2 = J + 5n; and an arc about C2 from S back to J. The last arc's radius is its start's,
/// 5 + ρ, so its drawn end, J, lies ρ inside its circle, a solve's residue: its height there
/// is J's less ρc, where the line's is J's. The path crosses the plane at J, falling at the
/// slope s, and again near K, outside the disc.
fn sw10(rho: f64, h_j: f64, s: f64) -> Draw {
    let c = (1.0 - s * s).sqrt();
    let (u, n) = ([c, -s], [s, c]);
    let at = |p: [f64; 2], k: f64, d: [f64; 2]| [p[0] + k * d[0], p[1] + k * d[1]];
    let j = [0.0, h_j];
    let k = at(j, 20.0, u);
    let (c1, m) = (at(k, 5.0, n), at(k, 10.0, n));
    let c2 = at(j, 5.0, n);
    let s_ = at(c2, 5.0 + rho, n);
    let mut d = on_xz(Draw::new());
    let [pj, pk, pc1, pm, pc2, ps] = [j, k, c1, m, c2, s_].map(|q| d.point(q[0], q[1]));
    d.line(&pj, &pk);
    d.arc(&pc1, &pk, &pm);
    d.line(&pm, &ps);
    d.arc(&pc2, &ps, &pj);
    d
}

#[test]
fn a_crossing_at_a_joint_is_lost_or_counted_twice_known_wrong_reason_refusals_sw10() {
    // Known wrong-reason refusals, kept as the code has them (Fable's ruling, 2026-12-19:
    // recorded, not mended). Each curve takes a crossing up to 1e-7 along it past its ends,
    // and two finds within 2e-7 are one. At J the line's height is h_J, the arc's drawn
    // end's h_J − ρ (to 1e-14): a height e on a curve's far side moves its crossing e/s
    // past its end; on its near side, e/s inside it.
    let profile = disc(0.0, 0.0, 1.0);
    // ρ −1e-10, h_J −5e-11: the line starts 5e-11 below and falls, the arc ends 5e-11
    // above, each crossing 5e-11/s past its own end. At s 4e-4 that's 1.25e-7, past the
    // slack: neither finds it, and the path is refused as meeting the plane nowhere inside.
    assert_eq!(
        follow(&sw10(-1e-10, -5e-11, 4e-4), &profile).unwrap_err(),
        "the closed path doesn't meet the profile's plane inside the profile"
    );
    // At s 6e-4, 8.3e-8, within it: found once. The rules after the placement then judge
    // the path as placed (`clear_of_axes` follows `closed_placement`), and refuse it: the
    // arc about C2 has its axis at x = 5s, through C2, square to XZ, and the disc reaches
    // x = 1 toward it, so the profile reaches 1 − 5s past the axis, worked by hand. That
    // refusal, never either of the meeting's, says the crossing was found once.
    let found = |rho: f64, h_j: f64, s: f64| {
        let why = format!("ρ {rho}, h_J {h_j}, s {s}");
        let e = follow(&sw10(rho, h_j, s), &profile).unwrap_err();
        let past = format!("reaches {:.3} mm past the arc's axis", 1.0 - 5.0 * s);
        assert!(e.contains(&past), "{why}: {e}, not {past}");
    };
    found(-1e-10, -5e-11, 6e-4);
    // ρ +1e-10, h_J +5e-11: the line starts 5e-11 above and the arc ends 5e-11 below, each
    // crossing 5e-11/s inside itself: both find it, 1e-10/s apart. At s 4e-4 that's 2.5e-7,
    // past the 2e-7 that makes two finds one: refused as meeting the plane twice.
    let twice = follow(&sw10(1e-10, 5e-11, 4e-4), &profile).unwrap_err();
    assert!(twice.contains("at 2 points inside the profile"), "{twice}");
    // At s 6e-4, 1.67e-7 apart: one find.
    found(1e-10, 5e-11, 6e-4);
    // J exactly on the plane: the line finds it at its start, the arc 1e-10/s before its end,
    // 2.5e-7 at s 4e-4: twice.
    let twice = follow(&sw10(1e-10, 0.0, 4e-4), &profile).unwrap_err();
    assert!(twice.contains("at 2 points inside the profile"), "{twice}");
    // The control, no residue: found once, at J.
    found(0.0, 0.0, 4e-4);
}

#[test]
fn a_chain_of_no_curves_is_an_internal_error_not_a_panic() {
    let empty = Chain {
        plane: OriginPlane::Xz.into(),
        curves: Vec::new(),
        closed: false,
    };
    let e = place(
        sweeping(),
        &empty,
        SketchPlane::Xz,
        SketchPlane::Xy,
        &disc(0.0, 0.0, 2.0),
        SweepOrientation::Follow,
    )
    .unwrap_err();
    assert_eq!(e.code(), ErrorCode::Internal);
}

#[test]
fn a_profile_holds_a_crossing_or_an_end_within_its_arcs_bulge_not_its_chord() {
    // A D whose arc r 5 about (17, 0) bulges past x 20, its line at x 17: the ring r 20
    // crosses the plane inside it at (20, 0, 0), its own start, only by the arc.
    let mut d = Draw::new();
    let (c, low, high) = (d.point(17.0, 0.0), d.point(17.0, -5.0), d.point(17.0, 5.0));
    d.arc(&c, &low, &high);
    d.line(&high, &low);
    let mut ring = on_xz(Draw::new());
    ring.circle(0.0, 0.0, 20.0);
    assert_eq!(follow(&ring, &region(&d)).unwrap().placement, 0.0);
    // A D r 2 about (−1, 0) bulging to x 1 holds the origin, one end of the half circle
    // over (5, 0), only by its arc: the sweep starts there.
    let mut d = Draw::new();
    let (c, low, high) = (d.point(-1.0, 0.0), d.point(-1.0, -2.0), d.point(-1.0, 2.0));
    d.arc(&c, &low, &high);
    d.line(&high, &low);
    let up_and_over = arc(5.0, 0.0, (10.0, 0.0), (0.0, 0.0));
    let p = follow(&up_and_over, &region(&d)).unwrap();
    assert_eq!(first_point(&p), [0.0, 0.0]);
}

// --- Too tight (follow) -----------------------------------------------------------------

/// A quarter arc of radius `r` about (r, 0), from the origin up to (r, r).
fn quarter(r: f64) -> Draw {
    arc(r, 0.0, (r, r), (0.0, 0.0))
}

#[test]
fn a_profile_past_an_arcs_axis_is_refused_naming_the_arc_radius_and_reach_s12_s12c() {
    // S12: the disc r 5 about the path's start reaches 5 toward the centre of the arc r 3,
    // 2 past its axis.
    let s12 = follow(&quarter(3.0), &disc(0.0, 0.0, 5.0)).unwrap_err();
    assert!(
        s12.contains(
            "(radius 3 mm), reaches 2 mm past the arc's axis, where it would move backward through its own plane"
        ),
        "{s12}"
    );
    // S12c: the square to x 11 reaches 11 toward the centre of the arc r 5, 6 past its axis.
    let s12c = follow(&quarter(5.0), &square(1.0, -5.0, 11.0, 5.0)).unwrap_err();
    assert!(
        s12c.contains("(radius 5 mm), reaches 6 mm past the arc's axis"),
        "{s12c}"
    );
}

#[test]
fn a_profile_wholly_past_an_arcs_axis_is_refused_s12d() {
    // S12d (the M6 milestone review's port case, Fable's ruling FQ1a): the square x 25 to 29
    // beside the quarter arc r 20 about (20, 0), wholly past its axis, x 20, so the turn
    // carries every point of it down, backward through its own plane. It reaches 29 − 20 = 9
    // past the axis. (FreeCAD 1.1.3 builds it valid, 56π: a recorded parity gap,
    // docs/ports/sweep.md, section 2.)
    let wholly = refused(&quarter(20.0), &square(25.0, -2.0, 29.0, 2.0));
    assert_eq!(wholly.code(), ErrorCode::InvalidInput);
    assert_eq!(wholly.parameter(), Some("path"));
    assert_eq!(
        wholly.message(),
        "the profile, carried along arc a0000004 (radius 20 mm), reaches 9 mm past the arc's axis, where it would move backward through its own plane"
    );
    assert_eq!(wholly.elements(), ["s0000002.sketch.Edge.a0000004"]);
    assert_eq!(
        wholly.suggestion(),
        Some(
            "give the arc a larger radius, or keep the profile nearer the path on the arc's inside"
        )
    );
    // After a line up 10, the arc r 20 about (20, 10): carried up first, the square is past
    // the arc's axis, x 20, by the same 9 when it turns.
    let mut d = on_xz(Draw::new());
    let (start, joint, centre, end) = (
        d.point(0.0, 0.0),
        d.point(0.0, 10.0),
        d.point(20.0, 10.0),
        d.point(20.0, 30.0),
    );
    d.line(&start, &joint);
    let arc_id = d.arc(&centre, &end, &joint);
    let after_line = refused(&d, &square(25.0, -2.0, 29.0, 2.0));
    assert_eq!(
        after_line.message(),
        format!(
            "the profile, carried along arc {arc_id} (radius 20 mm), reaches 9 mm past the arc's axis, where it would move backward through its own plane"
        )
    );
    assert_eq!(
        after_line.elements(),
        [format!("s0000002.sketch.Edge.{arc_id}")]
    );
}

#[test]
fn a_profile_touching_the_axis_smoothly_is_kept_at_a_corner_or_along_an_edge_refused() {
    // S12b: a circle r 3 along the arc r 3, touching its axis at a point.
    assert!(follow(&quarter(3.0), &disc(0.0, 0.0, 3.0)).is_ok());
    // A diamond with a corner on the axis.
    let mut d = Draw::new();
    d.polygon(&[(3.0, 0.0), (0.0, 3.0), (-3.0, 0.0), (0.0, -3.0)]);
    let corner = refused(&quarter(3.0), &region(&d));
    assert_eq!(
        corner.message(),
        "the profile's corner at point p0000001 touches the axis of arc a0000004 (radius 3 mm), which the sweep can't build"
    );
    // Each in its own sketch: the path's arc, and the profile's point.
    assert_eq!(
        corner.elements(),
        [
            "s0000002.sketch.Edge.a0000004",
            "s0000001.sketch.Vertex.p0000001"
        ]
    );
    // A square with an edge on it: its right side, x 3, the rectangle's second line.
    let edge = refused(&quarter(3.0), &square(-1.0, -2.0, 3.0, 2.0));
    assert_eq!(
        edge.message(),
        "line n0000006 of the profile lies along the axis of arc a0000004 (radius 3 mm), which the sweep can't build"
    );
    assert_eq!(
        edge.elements(),
        [
            "s0000002.sketch.Edge.a0000004",
            "s0000001.sketch.Edge.n0000006"
        ]
    );
    // A square reaching away from the centre.
    assert!(follow(&quarter(3.0), &square(-10.0, -2.0, 0.0, 2.0)).is_ok());
}

#[test]
fn s12bs_disc_as_two_half_circles_joined_on_the_axis_is_kept() {
    // The joint at (3, 0) lies on the axis, but the half circles meet smoothly there.
    let mut d = Draw::new();
    let (c, right, left) = (d.point(0.0, 0.0), d.point(3.0, 0.0), d.point(-3.0, 0.0));
    d.arc(&c, &right, &left);
    d.arc(&c, &left, &right);
    assert!(follow(&quarter(3.0), &region(&d)).is_ok());
}

/// The reach in a refusal of a profile past `arc`'s axis, rounded to 1e-12, its radius
/// written `radius` to as many digits as given.
fn past_axis(message: &str, arc: &str, radius: &str) -> f64 {
    let prefix = format!("the profile, carried along arc {arc} (radius {radius}");
    assert!(message.starts_with(&prefix), "{message}");
    assert!(
        message.ends_with(
            " mm past the arc's axis, where it would move backward through its own plane"
        ),
        "{message}"
    );
    let reach: f64 = message
        .split("), reaches ")
        .nth(1)
        .and_then(|rest| rest.split(" mm").next())
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no reach in {message}"));
    libm::round(reach * 1e12) / 1e12
}

/// S14's S-curve with arcs of radius `r`: from the origin up and curving toward +x through
/// 30° about (r, 0), then curving back through 30° about the other side.
fn s_curve(r: f64) -> (Draw, String, String) {
    let half = r * libm::sqrt(3.0) / 2.0;
    let mut d = on_xz(Draw::new());
    let (start, joint, end) = (
        d.point(0.0, 0.0),
        d.point(r - half, r / 2.0),
        d.point(2.0 * r - 2.0 * half, r),
    );
    let (first_centre, second_centre) = (d.point(r, 0.0), d.point(r - 2.0 * half, r));
    let first = d.arc(&first_centre, &joint, &start);
    let second = d.arc(&second_centre, &joint, &end);
    (d, first, second)
}

#[test]
fn each_arc_of_an_s_curve_is_checked_on_its_own_side_s14() {
    // S14: a square x 1 to 3 inside the first arc's turn and outside the second's, r 20.
    let (s14, _, _) = s_curve(20.0);
    assert!(follow(&s14, &square(1.0, -1.0, 3.0, 1.0)).is_ok());
    assert!(follow(&s14, &square(-3.0, -1.0, -1.0, 1.0)).is_ok());
    // At r 2.5 the square reaches 3 toward the first arc's centre, and the mirrored square
    // 3 toward the second's, which turns the other way: each 3 − 2.5 = 0.5 past its axis.
    let (tight, first, second) = s_curve(2.5);
    for (profile, arc_id) in [
        (square(1.0, -1.0, 3.0, 1.0), first),
        (square(-3.0, -1.0, -1.0, 1.0), second),
    ] {
        let refused = follow(&tight, &profile).unwrap_err();
        assert_eq!(past_axis(&refused, &arc_id, "2.5"), 0.5, "{refused}");
    }
}

#[test]
fn the_stress_tests_sweep064_a_slot_past_a_34_degree_arcs_axis_is_refused() {
    // sweep064 of tests/determinism/stress-reference.json, which OCCT builds valid and the
    // self-interference check passes, its wedge past the axis swept inside out: a slot (two
    // arcs r 1.186 and two lines) with a square hole, on a plane through the path's start,
    // and an arc r 2.683 through 34°. Each sketch is drawn in its plane's frame; the profile
    // reaches 0.46337 past the arc's axis, 3.1465546 toward its centre (the hand checker's
    // reaches_past_axis on the same numbers: 3.146554590625047), less the arc's radius, its
    // start's distance from its centre.
    let o = [14.258208276325334, 17.124436505849225, 14.484871033162648];
    let n = [0.4196413069782161, 0.8803557867023731, -0.2210765982578445];
    let x = [
        -0.5245609631796971,
        0.036441314938166436,
        -0.8505926325060462,
    ];
    let profile_frame = FaceFrame {
        origin: o,
        x,
        y: normalize(cross(n, x)),
    };
    let centre = [11.714921504305558, 16.275892293969743, 14.590336773475775];
    let axis = [-0.19277521238952872, 0.6672176139738591, 0.719484796984066];
    let end = [13.42971213656614, 17.997868771848708, 13.452906334386139];
    let path_x = normalize(sub(o, centre));
    let path_frame = FaceFrame {
        origin: centre,
        x: path_x,
        y: normalize(cross(axis, path_x)),
    };
    let local = |f: &FaceFrame, p: [f64; 3]| {
        let w = sub(p, f.origin);
        (dot(w, f.x), dot(w, f.y))
    };
    let mut path = Draw::new();
    let at = |d: &mut Draw, f: &FaceFrame, p: [f64; 3]| {
        let (u, v) = local(f, p);
        d.point(u, v)
    };
    let (c, s, e) = (
        at(&mut path, &path_frame, centre),
        at(&mut path, &path_frame, o),
        at(&mut path, &path_frame, end),
    );
    let arc_id = path.arc(&c, &s, &e);
    let slot = [
        [14.239600638891348, 16.841231306780095, 13.32179058437907],
        [12.482688765039505, 17.962857551824165, 14.453332151077618],
        [13.945687132259296, 17.861222874453755, 16.82563150210507],
        [15.702599006111141, 16.739596629409686, 15.694089935406524],
    ];
    let slot_centres = [
        [13.361144701965426, 17.40204442930213, 13.887561367728344],
        [14.824143069185219, 17.30040975193172, 16.259860718755796],
    ];
    let hole = [
        [14.468648278916922, 17.199867957683125, 15.184700115338591],
        [14.028395975918686, 17.480928462101776, 15.468245231113292],
        [13.716639492233725, 17.50258622355073, 14.96272197114555],
        [14.15689179523196, 17.221525719132078, 14.679176855370848],
    ];
    let mut profile = Draw::new();
    let corners: Vec<String> = slot
        .iter()
        .map(|&p| at(&mut profile, &profile_frame, p))
        .collect();
    let centres: Vec<String> = slot_centres
        .iter()
        .map(|&p| at(&mut profile, &profile_frame, p))
        .collect();
    profile.arc(&centres[0], &corners[0], &corners[1]);
    profile.line(&corners[1], &corners[2]);
    profile.arc(&centres[1], &corners[2], &corners[3]);
    profile.line(&corners[3], &corners[0]);
    let square: Vec<String> = hole
        .iter()
        .map(|&p| at(&mut profile, &profile_frame, p))
        .collect();
    for k in 0..4 {
        profile.line(&square[k], &square[(k + 1) % 4]);
    }
    let refused = place(
        sweeping(),
        &chain(&path),
        SketchPlane::Face(path_frame),
        SketchPlane::Face(profile_frame),
        &region(&profile),
        SweepOrientation::Follow,
    )
    .unwrap_err();
    assert_eq!(refused.code(), ErrorCode::InvalidInput);
    let reach = past_axis(refused.message(), &arc_id, "2.6831805579619");
    let radius = norm(sub(o, centre));
    assert!(close(reach, 3.146554590625047 - radius, 1e-9), "{reach}");
}

// --- Fixed ------------------------------------------------------------------------------

#[test]
fn a_fixed_path_that_turns_back_or_runs_along_the_plane_is_refused() {
    let profile = square(3.0, -2.0, 7.0, 2.0);
    // S13: the quarter arc r 20 ends parallel to the plane: kept.
    assert!(fixed(&quarter(20.0), &profile).is_ok());
    // A half turn comes back down.
    let half = fixed(
        &arc(20.0, 0.0, (40.0, 0.0), (0.0, 0.0)),
        &square(-2.0, -2.0, 2.0, 2.0),
    )
    .unwrap_err();
    assert!(
        half.contains("turns back toward the profile's plane"),
        "{half}"
    );
    // S5's path: up, a quarter arc r 10 over, and a line along the plane.
    let mut d = on_xz(Draw::new());
    let (a, b, c, e, f) = (
        d.point(0.0, 0.0),
        d.point(0.0, 30.0),
        d.point(10.0, 30.0),
        d.point(10.0, 40.0),
        d.point(30.0, 40.0),
    );
    d.line(&a, &b);
    d.arc(&c, &e, &b);
    let last = d.line(&e, &f);
    let along = fixed(&d, &disc(0.0, 0.0, 2.0)).unwrap_err();
    assert_eq!(
        along,
        format!(
            "line {last} runs along the profile's plane: swept fixed, the profile would slide within its own plane"
        )
    );
    // The same path followed is fine.
    assert!(follow(&d, &disc(0.0, 0.0, 2.0)).is_ok());
}

#[test]
fn a_fixed_arc_just_past_a_quarter_turn_or_past_three_quarters_turns_back() {
    let profile = square(-2.0, -2.0, 2.0, 2.0);
    // About (20, 0), from the origin up and over, ending heading down by a millionth.
    let delta = 1e-6;
    let (sin, cos) = (libm::sin(delta), libm::cos(delta));
    let just_past = arc(20.0, 0.0, (20.0 + 20.0 * sin, 20.0 * cos), (0.0, 0.0));
    let refused = fixed(&just_past, &profile).unwrap_err();
    assert!(
        refused.contains("turns back toward the profile's plane"),
        "{refused}"
    );
    // Stopped a millionth short of the quarter, heading up by a millionth at its end: kept.
    let short = arc(20.0, 0.0, (20.0 - 20.0 * sin, 20.0 * cos), (0.0, 0.0));
    assert!(fixed(&short, &profile).is_ok());
    // Past three quarters: up, over, down through the plane, and climbing again at its end,
    // so only its middle turns back.
    let three = arc(20.0, 0.0, (20.0 - 20.0 * sin, -20.0 * cos), (0.0, 0.0));
    let refused = fixed(&three, &profile).unwrap_err();
    assert!(
        refused.contains("turns back toward the profile's plane"),
        "{refused}"
    );
}

// --- Each rule at its edges -------------------------------------------------------------

/// `path` on `path_plane` placed against `profile` on `profile_plane`, followed.
fn follow_on(
    path: &Draw,
    path_plane: SketchPlane,
    profile_plane: SketchPlane,
    profile: &Region,
) -> Result<Placed, String> {
    place(
        sweeping(),
        &chain(path),
        path_plane,
        profile_plane,
        profile,
        SweepOrientation::Follow,
    )
    .map_err(|e| {
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
        e.message().to_owned()
    })
}

/// XY's plane raised to height `z`.
fn raised(z: f64) -> SketchPlane {
    SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, z],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    })
}

#[test]
fn a_fixed_path_leaving_the_plane_against_its_normal_rises_from_it() {
    // Straight down from XY's plane: it leaves along −z, and never turns back up toward it.
    assert!(fixed(&line(0.0, 0.0, 0.0, -10.0), &disc(0.0, 0.0, 2.0)).is_ok());
}

#[test]
fn a_path_leaving_the_plane_by_exactly_the_rule_tolerance_starts_along_it() {
    // From the origin to (1, 1e-9): its unit heading's z is exactly 1e-9, the tolerance,
    // not more, so it starts along XY's plane.
    let refused = follow(&line(0.0, 0.0, 1.0, 1e-9), &disc(0.0, 0.0, 0.5)).unwrap_err();
    assert_eq!(
        refused,
        "the path starts along the profile's plane at point p0000001, so it would sweep the profile edge on"
    );
}

#[test]
fn a_ring_crossing_a_yz_profile_at_30_degrees_is_placed_there_and_leaves_toward_minus_x() {
    // A circle r 9 on XZ about (−9 cos 30°, 0) crosses YZ's plane at 30°, (0, 0, 4.5), and
    // at 330°, (0, 0, −4.5); the profile, a disc r 1 about (0, 4.5) of YZ, holds the first,
    // 9 · π/6 along. The circle heads (−sin 30°, 0, cos 30°) there, leaving toward −x, so the
    // profile carried round keeps to the side away from its centre: kept.
    let mut ring = on_xz(Draw::new());
    ring.circle(-9.0 * libm::cos(PI / 6.0), 0.0, 9.0);
    let p = follow_on(
        &ring,
        SketchPlane::Xz,
        SketchPlane::Yz,
        &disc(0.0, 4.5, 1.0),
    )
    .unwrap();
    assert!(close(p.placement, 1.5 * PI, 1e-9), "{}", p.placement);
}

#[test]
fn an_arcs_heading_where_it_crosses_a_yz_profile_decides_the_side_the_profile_keeps_to() {
    // A circle r 5 on XZ about (−5 cos 160°, 0), drawn as two arcs, from −145° round to
    // 180° and on to 215°: the first crosses YZ's plane at 160°, (0, 0, 5 sin 160°), 305°
    // along it, where a disc r 1 of YZ holds it, and heads (−sin 160°, 0, cos 160°), toward
    // −x; the second crosses at 200°, outside it. Kept, at 5 · 305° in radians.
    let (r, at) = (5.0, 160f64.to_radians());
    let cx = -r * libm::cos(at);
    let on = |angle: f64| {
        let a = angle.to_radians();
        (cx + r * libm::cos(a), r * libm::sin(a))
    };
    let mut d = on_xz(Draw::new());
    let (s, e) = (on(-145.0), on(180.0));
    let (start, end, centre) = (d.point(s.0, s.1), d.point(e.0, e.1), d.point(cx, 0.0));
    d.arc(&centre, &start, &end);
    d.arc(&centre, &end, &start);
    let profile = disc(0.0, r * libm::sin(at), 1.0);
    let p = follow_on(&d, SketchPlane::Xz, SketchPlane::Yz, &profile).unwrap();
    assert!(
        close(p.placement, r * 305f64.to_radians(), 1e-9),
        "{}",
        p.placement
    );
}

/// A stadium on XZ split at (5, 0) on its right side: lines from (5, −10) up to (5, 0) and
/// on to (5, 10), an arc r 5 about (0, 10) over to (−5, 10), the line down to (−5, −10),
/// and an arc r 5 about (0, −10) under, back to (5, −10). Walked from (5, 0) up, or, if not
/// `from_the_joint`, from (5, −10) along the lower arc, the other way round: up the left
/// side from its foot, along the upper arc, down from (5, 10) to the joint, 30 + 10π along,
/// and on down. 40 + 10π round.
fn split_stadium(from_the_joint: bool) -> Draw {
    let mut d = on_xz(Draw::new());
    let (joint, low) = if from_the_joint {
        let joint = d.point(5.0, 0.0);
        (joint, d.point(5.0, -10.0))
    } else {
        let low = d.point(5.0, -10.0);
        (d.point(5.0, 0.0), low)
    };
    let (high, left_high, left_low) = (
        d.point(5.0, 10.0),
        d.point(-5.0, 10.0),
        d.point(-5.0, -10.0),
    );
    let (upper_centre, lower_centre) = (d.point(0.0, 10.0), d.point(0.0, -10.0));
    d.line(&joint, &high);
    d.line(&low, &joint);
    d.arc(&upper_centre, &high, &left_high);
    d.line(&left_high, &left_low);
    d.arc(&lower_centre, &left_low, &low);
    d
}

#[test]
fn a_closed_path_is_placed_at_its_joint_on_the_plane_or_its_crossing_a_rounding_off_it() {
    // A disc r 2 about (5, 0) on XY's plane raised to `z` holds the stadium's right side
    // where it crosses; its left side crosses at x −5, outside.
    let at = |from_the_joint: bool, z: f64| {
        follow_on(
            &split_stadium(from_the_joint),
            SketchPlane::Xz,
            raised(z),
            &disc(5.0, 0.0, 2.0),
        )
        .unwrap_or_else(|e| panic!("{from_the_joint} {z}: {e}"))
        .placement
    };
    // On the plane, the joint, the walk's start: the line from it finds it at its start, and
    // the line into it at its end, the whole way round, one meeting. The line from (5, −10)
    // reaches the plane only at its end, so it isn't taken as lying in it, its far end, held
    // by the disc as seen along z, a second meeting.
    assert_eq!(at(true, 0.0), 0.0);
    // 5e-8 below the joint: the line up from it finds its crossing 5e-9 of its length
    // before its start, within the length tolerance's 1e-8 of it, at its start, as the line
    // into the joint does at its end: one meeting, and it at the joint.
    assert_eq!(at(true, -5e-8), 0.0);
    // 5e-7 above: the line up finds it 5e-7 along, and the line into the joint 5e-8 of its
    // length past its end, beyond the tolerance's 1e-8: one meeting, not two.
    assert!(close(at(true, 5e-7), 5e-7, 1e-15), "{}", at(true, 5e-7));
    // The other way round, the joint 30 + 10π along: 5e-8 below it the line down to it finds
    // its crossing 5e-9 of its length past its end, within the tolerance, at the joint, and
    // the line on from it at 5e-8, one meeting, 5e-8 apart: placed at the joint.
    assert!(close(at(false, -5e-8), 30.0 + 10.0 * PI, 1e-12));
    // 5e-8 below (5, 10), the upper arc's end: it finds the plane 1e-8 rad, 5e-8 along, past its
    // end, within the tolerance, at its end, which OCCT's snap holds; not on the line on.
    assert!(close(at(false, 10.0 - 5e-8), 20.0 + 10.0 * PI, 1e-12));
    // 5e-8 above (5, −10), the walk's start, the lower arc's: it finds the plane 1e-8 rad, 5e-8
    // along, before its start, a whole turn less, within the tolerance, at its start.
    assert_eq!(at(false, -10.0 + 5e-8), 0.0);
}

#[test]
fn a_closed_path_lying_in_the_profiles_plane_meets_it_on_an_arc_where_nearest_its_centre() {
    // A stadium on XY's plane: an arc r 5 about (10, 0) from (10, −5) round through (15, 0)
    // to (10, 5), the line to (−10, 5), an arc r 5 about (−10, 0) round to (−10, −5), and
    // the line back. A disc r 1 about (15, 0) holds only the first arc's point nearest it,
    // a quarter turn along: the path touches the plane there, running along it.
    let mut d = Draw::new();
    let (a, b, c, e) = (
        d.point(10.0, -5.0),
        d.point(10.0, 5.0),
        d.point(-10.0, 5.0),
        d.point(-10.0, -5.0),
    );
    let (right, left) = (d.point(10.0, 0.0), d.point(-10.0, 0.0));
    let first = d.arc(&right, &a, &b);
    d.line(&b, &c);
    d.arc(&left, &c, &e);
    d.line(&e, &a);
    assert_eq!(
        follow_on(&d, SketchPlane::Xy, SketchPlane::Xy, &disc(15.0, 0.0, 1.0)),
        Err(format!(
            "the closed path touches the profile's plane inside the profile on arc {first}, running along it, so it would sweep the profile edge on"
        ))
    );
}

#[test]
fn a_profile_a_rounding_past_a_large_arcs_axis_is_within_its_radius_scaled_tolerance() {
    // A disc reaching 5e-9 past the axis of an arc r 100: within 1e-9 · 100.
    assert!(follow(&quarter(100.0), &disc(0.0, 0.0, 100.0 + 5e-9)).is_ok());
}

#[test]
fn a_closed_path_placed_mid_arc_is_placed_there_and_clears_both_arcs() {
    // A stadium on XZ: an arc r 5 about the origin from (0, −5) up through (5, 0) to (0, 5),
    // the line to (−20, 5), an arc r 5 about (−20, 0) round to (−20, −5), and the line back:
    // placed at (5, 0), halfway round the first arc, 2.5π along, a disc r 4.9 there clears
    // both arcs' axes by 0.1.
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(0.0, -5.0), d.point(0.0, 5.0));
    let (c, e) = (d.point(-20.0, 5.0), d.point(-20.0, -5.0));
    let (right, left) = (d.point(0.0, 0.0), d.point(-20.0, 0.0));
    d.arc(&right, &a, &b);
    d.line(&b, &c);
    d.arc(&left, &c, &e);
    d.line(&e, &a);
    let p = follow(&d, &disc(5.0, 0.0, 4.9)).unwrap();
    assert!(close(p.placement, 2.5 * PI, 1e-12), "{}", p.placement);
}

#[test]
fn a_closed_path_placed_mid_arc_meets_its_next_arc_where_the_rest_of_the_turn_brings_it() {
    // An egg on XZ: an arc r 5 about the origin, its lines tangent to it and to an arc r 8
    // about (−20, 0), each tangent's normal (0.15, ±√(1 − 0.15²)), 3/20 off the vertical.
    // Placed at (5, 0), mid first arc, a square from x 1 to 11 reaches 4 toward the first
    // arc's centre, 1 short of its axis, and, carried round, 4 toward the second's, 4 short
    // of it. Turned on by the first arc's part before the placement again, it'd reach about
    // 1.9 past the second's axis.
    let k = (1.0f64 - 0.15 * 0.15).sqrt();
    let mut d = on_xz(Draw::new());
    let low = d.point(0.75, -5.0 * k);
    let (high, left_high, left_low) = (
        d.point(0.75, 5.0 * k),
        d.point(-20.0 + 1.2, 8.0 * k),
        d.point(-20.0 + 1.2, -8.0 * k),
    );
    let (right, left) = (d.point(0.0, 0.0), d.point(-20.0, 0.0));
    d.arc(&right, &low, &high);
    d.line(&high, &left_high);
    d.arc(&left, &left_high, &left_low);
    d.line(&left_low, &low);
    let p = follow(&d, &square(1.0, -1.0, 11.0, 1.0)).unwrap();
    let half = libm::atan2(5.0 * k, 0.75);
    assert!(close(p.placement, 5.0 * half, 1e-12), "{}", p.placement);
}

#[test]
fn a_closed_path_placed_along_a_line_carries_the_profile_the_rest_of_it_before_an_arc() {
    // tilted_stadium's path, walked from (8, 0) round its first arc, 20 + 10π to (20, 16),
    // and back down its line along (−0.6, −0.8): a disc r 2 on XY's plane raised to z, about
    // the line's crossing `back` from (20, 16), carried the rest of the line, then round the
    // arcs r 5, keeps off their axes, tilted to the path. Carried farther, it'd reach past.
    for back in [10.0, 0.5] {
        let (x, z) = (20.0 - 0.6 * back, 16.0 - 0.8 * back);
        let p = follow_on(
            &tilted_stadium(0.0),
            SketchPlane::Xz,
            raised(z),
            &disc(x, 0.0, 2.0),
        )
        .unwrap_or_else(|e| panic!("{back}: {e}"));
        assert!(
            close(p.placement, 20.0 + 10.0 * PI + back, 1e-9),
            "{back}: {}",
            p.placement
        );
    }
}

#[test]
fn a_profiles_arc_holds_a_crossing_by_its_bulge_whichever_way_its_loop_turns() {
    // A keyhole: an arc r 5 about the origin from (−3, −4) round through (5, 0) to (−3, 4),
    // and its chord; a ring r 20 about (−19, 0) crosses XY's plane at (1, 0), inside it.
    let mut keyhole = Draw::new();
    let (o, low, high) = (
        keyhole.point(0.0, 0.0),
        keyhole.point(-3.0, -4.0),
        keyhole.point(-3.0, 4.0),
    );
    keyhole.arc(&o, &low, &high);
    keyhole.line(&high, &low);
    let mut ring = on_xz(Draw::new());
    ring.circle(-19.0, 0.0, 20.0);
    assert!(follow(&ring, &region(&keyhole)).is_ok());
    // A rectangle (−8, −8) to (8, 3) notched from its top by an arc r 5 about (0, 3) down
    // through (0, −2): a ring r 20 about (−18, 0) crosses at (2, 0), in the notch, so
    // outside it, and at (−38, 0), outside too.
    let mut notched = Draw::new();
    let corners = [(-8.0, -8.0), (8.0, -8.0), (8.0, 3.0), (5.0, 3.0)];
    let p: Vec<String> = corners.iter().map(|&(x, y)| notched.point(x, y)).collect();
    let (left, top_left, centre) = (
        notched.point(-5.0, 3.0),
        notched.point(-8.0, 3.0),
        notched.point(0.0, 3.0),
    );
    notched.line(&p[0], &p[1]);
    notched.line(&p[1], &p[2]);
    notched.line(&p[2], &p[3]);
    notched.arc(&centre, &left, &p[3]);
    notched.line(&left, &top_left);
    notched.line(&top_left, &p[0]);
    let mut ring = on_xz(Draw::new());
    ring.circle(-18.0, 0.0, 20.0);
    assert_eq!(
        follow(&ring, &region(&notched)),
        Err("the closed path doesn't meet the profile's plane inside the profile".to_owned())
    );
}

/// The turn from a unit heading `a` to `b`, as the chain and the profile's outline take it.
fn turn(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::atan2((a[0] * b[1] - a[1] * b[0]).abs(), a[0] * b[0] + a[1] * b[1])
}

/// `(x, y)` as a unit heading, as the chain and the outline make one.
fn unit(x: f64, y: f64) -> [f64; 2] {
    let k = 1.0 / (x * x + y * y).sqrt();
    [x * k, y * k]
}

#[test]
fn a_path_joint_turning_exactly_the_joint_tolerance_is_smooth() {
    // A line along x to (1, 0), then one to (2, t), t found so that the turn between them,
    // as worked, is the tolerance, 1e-6, to the bit: a smooth joint, not a corner.
    let t = 1.0000000000003333e-6;
    assert_eq!(turn([1.0, 0.0], unit(1.0, t)), 1e-6);
    let mut d = on_xz(Draw::new());
    let (a, b, c) = (d.point(0.0, 0.0), d.point(1.0, 0.0), d.point(2.0, t));
    d.line(&a, &b);
    d.line(&b, &c);
    assert_eq!(chain(&d).curves.len(), 2);
}

#[test]
fn a_profiles_joint_turning_exactly_the_joint_tolerance_on_an_arcs_axis_is_no_corner() {
    // A profile on XY's plane, its frame's origin at (3, 0, 0) on the axis of the quarter arc
    // r 3 about it: lines from (−e, −1) up to the origin and on to (−e, 1), e found so that
    // they turn the tolerance, 1e-6, to the bit, closed round by (−5, 1) and (−5, −1). Its
    // joint at the origin touches the axis, all of it on the path's side; no corner there,
    // so kept, as a smooth touch is.
    let e = 5.000000000000416e-7;
    assert_eq!(turn(unit(e, 1.0), unit(-e, 1.0)), 1e-6);
    let mut d = Draw::new();
    d.polygon(&[(0.0, 0.0), (-e, 1.0), (-5.0, 1.0), (-5.0, -1.0), (-e, -1.0)]);
    let frame = SketchPlane::Face(FaceFrame {
        origin: [3.0, 0.0, 0.0],
        x: [1.0, 0.0, 0.0],
        y: [0.0, 1.0, 0.0],
    });
    assert!(follow_on(&quarter(3.0), SketchPlane::Xz, frame, &region(&d)).is_ok());
}

#[test]
fn a_profiles_arc_round_more_than_half_a_turn_holds_a_crossing_by_its_far_side() {
    // A pac-man: an arc r 5 about (0, −3) from 30° round through 180° to 330°, and its mouth,
    // lines to its centre and out again. The ring r 20 about (−23, 0) crosses XY's plane at
    // (−3, 0), inside it: the ray from there along x meets the arc's far side at (4, 0),
    // above the mouth.
    let mut d = Draw::new();
    let at = |angle: f64| {
        let a = angle.to_radians();
        (5.0 * libm::cos(a), -3.0 + 5.0 * libm::sin(a))
    };
    let (s, e) = (at(30.0), at(330.0));
    let (centre, start, end) = (d.point(0.0, -3.0), d.point(s.0, s.1), d.point(e.0, e.1));
    d.arc(&centre, &start, &end);
    d.line(&end, &centre);
    d.line(&centre, &start);
    let mut ring = on_xz(Draw::new());
    ring.circle(-23.0, 0.0, 20.0);
    assert!(follow(&ring, &region(&d)).is_ok());
}

#[test]
fn a_ring_placed_at_its_start_keeps_its_start_over_its_end_the_same_distance_away() {
    // The ring r 20 on XZ about (0, 1e-6): its start, angle 0, (20, 0, 1e-6), is within the
    // snap of XY's plane, and its end, the whole way round, the same place but for the sine
    // of 2π's rounding, 4.9e-15 lower. A disc r 101 about (120, 0) holds its crossing just
    // before its end, 100 and two roundings away, and puts its start and its end each 100
    // and a rounding away, the same to the bit. OCCT's pick, the start first and then each
    // only where strictly nearer, keeps the start.
    let mut ring = on_xz(Draw::new());
    ring.circle(0.0, 1e-6, 20.0);
    assert_eq!(
        follow(&ring, &disc(120.0, 0.0, 101.0)).unwrap().placement,
        0.0
    );
}

#[test]
fn a_closed_path_placed_at_an_arcs_end_carries_the_profile_round_to_that_arc_last() {
    // A D on XZ: an arc r 2 about the origin from (0, −2) up to (2, 0), its end on XY's plane
    // to the bit; up to (2, 10); an arc r 6 over to (−10, 10); down to (−10, 1); an arc r 3
    // round to (−7, −2); and back to (0, −2). Placed at the first arc's end, a disc r 2.5
    // about it is carried round the rest, the arcs r 6 and r 3 clear by 3.5 and 0.5, and last
    // along the first arc, whose axis it reaches 0.5 past.
    let mut d = on_xz(Draw::new());
    let start = d.point(0.0, -2.0);
    let (joint, top_right, top_left) =
        (d.point(2.0, 0.0), d.point(2.0, 10.0), d.point(-10.0, 10.0));
    let (left_low, bottom) = (d.point(-10.0, 1.0), d.point(-7.0, -2.0));
    let (a, b, c) = (d.point(0.0, 0.0), d.point(-4.0, 10.0), d.point(-7.0, 1.0));
    let first = d.arc(&a, &start, &joint);
    d.line(&joint, &top_right);
    d.arc(&b, &top_right, &top_left);
    d.line(&top_left, &left_low);
    d.arc(&c, &left_low, &bottom);
    d.line(&bottom, &start);
    let refused = follow(&d, &disc(2.0, 0.0, 2.5)).unwrap_err();
    assert_eq!(past_axis(&refused, &first, "2"), 0.5, "{refused}");
}

#[test]
fn a_closed_path_placed_at_its_largest_arcs_end_is_carried_from_there_to_its_smallest() {
    // A loop on XZ: an arc r 3 about the origin from (0, −3) up to (3, 0), its end on XY's
    // plane to the bit; up to (3, 10); an arc r 2 about (1, 10) over to (−1, 10); down to
    // (−1, −2); and an arc r 1 about (0, −2) round to (0, −3). Placed at the first arc's end,
    // a disc r 1.5 about it is carried from there: clear of the r 2 arc's axis by 0.5, and
    // 0.5 past the r 1 arc's. Carried from the first arc's start instead, a quarter turn
    // early, every later arc's axis would sit level with the first arc's centre, 3 from the
    // disc, and all would be clear.
    let mut d = on_xz(Draw::new());
    let start = d.point(0.0, -3.0);
    let (joint, top_right, top_left) = (d.point(3.0, 0.0), d.point(3.0, 10.0), d.point(-1.0, 10.0));
    let left_low = d.point(-1.0, -2.0);
    let (a, b, c) = (d.point(0.0, 0.0), d.point(1.0, 10.0), d.point(0.0, -2.0));
    d.arc(&a, &start, &joint);
    d.line(&joint, &top_right);
    d.arc(&b, &top_right, &top_left);
    d.line(&top_left, &left_low);
    let last = d.arc(&c, &left_low, &start);
    let refused = follow(&d, &disc(3.0, 0.0, 1.5)).unwrap_err();
    assert_eq!(past_axis(&refused, &last, "1"), 0.5, "{refused}");
    // A disc r 0.9 stays clear of all three axes, and is kept.
    assert!(follow(&d, &disc(3.0, 0.0, 0.9)).is_ok());
}

#[test]
fn a_profile_reaching_past_an_arcs_axis_by_exactly_its_tolerance_is_kept() {
    // The quarter arc r 953.67431640625, whose tolerance, 1e-9 · r, is 2⁻²⁰ to the bit, and
    // a disc about the path's start reaching exactly 2⁻²⁰ past its axis: within it.
    let r = 953.67431640625;
    let tolerance = 1.0 / 1_048_576.0;
    assert_eq!(1e-9 * r, tolerance);
    let reach = r + tolerance;
    assert_eq!(reach - r, tolerance);
    assert!(follow(&quarter(r), &disc(0.0, 0.0, reach)).is_ok());
    // A rounding farther is past it.
    let farther = follow(&quarter(r), &disc(0.0, 0.0, reach.next_up())).unwrap_err();
    assert!(farther.contains("past the arc's axis"), "{farther}");
}

#[test]
fn a_fixed_arc_starting_down_by_exactly_the_rule_tolerance_doesnt_turn_back() {
    // A plane through the origin whose normal is (1, 0, 1e-9) to the bit: its frame's x
    // (0, 1, 0) and y (−1e-9, 0, 1). The path on XZ: a line from the origin to (−3e-9, 1),
    // leaving the plane toward −x by 2e-9, then an arc r 10 about (−10 − 3e-9, 1) from its
    // angle 0, heading (0, 0, 1) to the bit, a quarter turn on: its heading along −(1, 0,
    // 1e-9), the way the line leaves, starts at exactly −1e-9 and climbs. Not below the
    // tolerance, so it doesn't turn back.
    let plane = SketchPlane::Face(FaceFrame {
        origin: [0.0, 0.0, 0.0],
        x: [0.0, 1.0, 0.0],
        y: [-1e-9, 0.0, 1.0],
    });
    let mut d = on_xz(Draw::new());
    let (o, s) = (d.point(0.0, 0.0), d.point(-3e-9, 1.0));
    let (c, e) = (d.point(-10.0 - 3e-9, 1.0), d.point(-10.0 - 3e-9, 11.0));
    d.line(&o, &s);
    d.arc(&c, &s, &e);
    let placed = place(
        sweeping(),
        &chain(&d),
        SketchPlane::Xz,
        plane,
        &disc(0.0, 0.0, 1.0),
        SweepOrientation::Fixed,
    );
    assert!(placed.is_ok(), "{placed:?}");
}

#[test]
fn a_chain_or_region_not_as_the_profile_makes_them_is_an_internal_error() {
    let internal = |chain: &Chain, profile: &Region| {
        let e = place(
            sweeping(),
            chain,
            SketchPlane::Xz,
            SketchPlane::Xy,
            profile,
            SweepOrientation::Follow,
        )
        .unwrap_err();
        assert_eq!(e.code(), ErrorCode::Internal, "{e}");
    };
    let path = chain(&line(0.0, 0.0, 0.0, 10.0));
    let profile = disc(0.0, 0.0, 2.0);
    assert!(follow(&line(0.0, 0.0, 0.0, 10.0), &profile).is_ok());
    // A line of no length.
    let mut point = path.clone();
    point.curves[0].sent = Curve::Line {
        start: [0.0, 0.0],
        end: [0.0, 0.0],
    };
    internal(&point, &profile);
    // An arc whose angles are one, and one with a radius not a number.
    let arc = |radius: f64, end_angle: f64| Curve::Arc {
        center: [1.0, 0.0],
        start: [0.0, 0.0],
        end: [0.0, 0.0],
        radius,
        start_angle: PI,
        end_angle,
    };
    for sent in [arc(1.0, PI), arc(f64::NAN, 0.5 * PI)] {
        let mut bad = path.clone();
        bad.curves[0].sent = sent;
        internal(&bad, &profile);
        let mut bad = profile.clone();
        bad.outer.curves[0].sent = sent;
        internal(&path, &bad);
    }
    // The same curves, and a line of no length, as one of a square's four, so the outer
    // loop's own lengths are what refuses them, not its being one curve.
    let four = square(1.0, -1.0, 11.0, 1.0);
    assert!(follow(&line(0.0, 0.0, 0.0, 10.0), &four).is_ok());
    let nothing = Curve::Line {
        start: [11.0, -1.0],
        end: [11.0, -1.0],
    };
    for sent in [nothing, arc(1.0, PI), arc(f64::NAN, 0.5 * PI)] {
        let mut bad = four.clone();
        bad.outer.curves[1].sent = sent;
        internal(&path, &bad);
    }
    // A profile whose outer loop is one line, or none.
    let mut lone = profile.clone();
    lone.outer.curves[0].sent = Curve::Line {
        start: [-2.0, 0.0],
        end: [2.0, 0.0],
    };
    internal(&path, &lone);
    let mut empty = profile.clone();
    empty.outer.curves.clear();
    internal(&path, &empty);
}

// --- The kernel's caps (section 7, *The kernel's caps*) ----------------------------------

/// The regular `n`-gon of circumradius `r` about (cx, 0), its first corner on +x, drawn
/// into `d`.
fn draw_polygon(d: &mut Draw, n: usize, cx: f64, r: f64) {
    let points: Vec<String> = (0..n)
        .map(|k| {
            let a = 2.0 * PI * k as f64 / n as f64;
            d.point(cx + r * libm::cos(a), r * libm::sin(a))
        })
        .collect();
    for k in 0..n {
        d.line(&points[k], &points[(k + 1) % n]);
    }
}

/// The `n`-gon of circumradius 5 on XY as the profile's one region.
fn polygon(n: usize) -> Region {
    let mut d = Draw::new();
    draw_polygon(&mut d, n, 0.0, 5.0);
    region(&d)
}

/// `m` collinear lines of 1 mm on XZ up from (0, z0).
fn lines_up(m: usize, z0: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let points: Vec<String> = (0..=m).map(|i| d.point(0.0, z0 + i as f64)).collect();
    for i in 0..m {
        d.line(&points[i], &points[i + 1]);
    }
    d
}

fn assert_capped(error: &silico_core::Error, parameter: &str, message: &str, suggestion: &str) {
    assert_eq!(error.code(), ErrorCode::InvalidInput, "{error}");
    assert_eq!(error.feature(), Some(super::draw::FEATURE));
    assert_eq!(error.parameter(), Some(parameter), "{error}");
    assert_eq!(error.message(), message);
    assert!(error.elements().is_empty(), "{:?}", error.elements());
    assert_eq!(error.suggestion(), Some(suggestion));
}

#[test]
fn a_sweep_past_the_kernels_caps_is_refused_before_the_kernel_naming_the_sketch() {
    // The M6 milestone review's sweep (R9-M): a profile of 250 lines along 250 collinear
    // lines, 62,500 side faces, crashed the kernel worker after 33 s on every rebuild. The
    // path's cap, 100 curves, refuses it first.
    assert_capped(
        &refused(&lines_up(250, 0.0), &polygon(250)),
        "path",
        "the path, sketch s0000002, has 250 curves, more than the 100 a sweep follows",
        "draw the path with at most 100 curves",
    );
    // 101 × 10 = 1010 side faces, past the 1000.
    assert_capped(
        &refused(&lines_up(10, 0.0), &polygon(101)),
        "path",
        "the profile's 101 curves along the path's 10, sketch s0000002, would make 1010 side faces, more than the 1000 a sweep makes",
        "draw the path or the profile with fewer curves",
    );
    assert_capped(
        &refused(&lines_up(3, 0.0), &polygon(500)),
        "path",
        "the profile's 500 curves along the path's 3, sketch s0000002, would make 1500 side faces, more than the 1000 a sweep makes",
        "draw the path or the profile with fewer curves",
    );
    let too_many_edges = |error: &silico_core::Error| {
        assert_capped(
            error,
            "sketch",
            "the profile, sketch s0000001, has 501 curves, more than the 500 a sweep along a path sweeps",
            "draw the profile with at most 500 curves",
        );
    };
    too_many_edges(&refused(&lines_up(1, 0.0), &polygon(501)));
    // The profile's caps come first: 501 curves along 250 is the profile's refusal.
    too_many_edges(&refused(&lines_up(250, 0.0), &polygon(501)));
    // Every loop's curves count: a square with a 497-gon hole has 501.
    let mut holed = Draw::new();
    holed.rectangle(-10.0, -10.0, 10.0, 10.0);
    draw_polygon(&mut holed, 497, 0.0, 5.0);
    let holed = region(&holed);
    assert_eq!(holed.holes.len(), 1);
    too_many_edges(&refused(&lines_up(1, 0.0), &holed));
    // The caps come before the path's placement: a path of 250 lines off the profile's
    // plane, which the placement refuses at 100, is refused for its curves.
    assert!(
        follow(&lines_up(100, 5.0), &polygon(4))
            .unwrap_err()
            .starts_with("the path doesn't start on the profile's plane"),
    );
    assert_eq!(
        refused(&lines_up(250, 5.0), &polygon(4)).message(),
        "the path, sketch s0000002, has 250 curves, more than the 100 a sweep follows"
    );
}

#[test]
fn a_sweep_at_the_kernels_caps_is_placed() {
    for (edges, curves) in [(500, 2), (100, 10), (10, 100), (500, 1), (4, 100)] {
        let placed = follow(&lines_up(curves, 0.0), &polygon(edges))
            .unwrap_or_else(|e| panic!("{edges} × {curves}: {e}"));
        assert_eq!(placed.path.curves.len(), curves, "{edges} × {curves}");
        assert_eq!(placed.placement, 0.0);
    }
    // A square with a 496-gon hole beside the path's start is 500 curves; along 2 lines,
    // 1000 side faces.
    let mut holed = Draw::new();
    holed.rectangle(-10.0, -10.0, 20.0, 10.0);
    draw_polygon(&mut holed, 496, 10.0, 5.0);
    assert!(follow(&lines_up(2, 0.0), &region(&holed)).is_ok());
}
