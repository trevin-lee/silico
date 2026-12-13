//! M6.S3, a sweep's path (docs/ports/sweep.md, section 7, *The path*): a sketch's curves
//! read as one chain, and the chain placed against the profile, each rule on sketches drawn
//! by hand, each value worked by hand. The profile is on XY at the origin and the path on
//! XZ (its sketch x global x, its y global z), as section 2's probes have them.

use std::f64::consts::PI;

use silico_core::ErrorCode;
use silico_core::document::OriginPlane;
use silico_core::path::{Placed, place};
use silico_core::profile::{Chain, Region};
use silico_protocol::vec3::{cross, dot, normalize, sub};
use silico_protocol::{Curve, FaceFrame, SketchPlane, SweepOrientation};

use super::draw::{Draw, close, feature, messages};

fn on_xz(mut d: Draw) -> Draw {
    d.sketch.plane = OriginPlane::Xz.into();
    d
}

/// The profile's one region.
fn region(d: &Draw) -> Region {
    let p = d.made();
    assert_eq!(p.regions.len(), 1);
    p.regions[0].clone()
}

/// A circle of radius `r` about (x, y) on XY.
fn disc(x: f64, y: f64, r: f64) -> Region {
    let mut d = Draw::new();
    d.circle(x, y, r);
    region(&d)
}

/// A square from (x0, y0) to (x1, y1) on XY.
fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
    let mut d = Draw::new();
    d.rectangle(x0, y0, x1, y1);
    region(&d)
}

fn chain(d: &Draw) -> Chain {
    d.chain()
        .unwrap_or_else(|r| panic!("refused: {:#?}", messages(&r)))
}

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
        &feature(),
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
        &feature(),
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

#[test]
fn a_chain_of_no_curves_is_an_internal_error_not_a_panic() {
    let empty = Chain {
        plane: OriginPlane::Xz.into(),
        curves: Vec::new(),
        closed: false,
    };
    let e = place(
        &feature(),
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
    let s12 = follow(&quarter(3.0), &disc(0.0, 0.0, 5.0)).unwrap_err();
    assert!(
        s12.contains("(radius 3 mm), reaches 5 mm toward its centre, past the arc's axis"),
        "{s12}"
    );
    let s12c = follow(&quarter(5.0), &square(1.0, -5.0, 11.0, 5.0)).unwrap_err();
    assert!(
        s12c.contains("(radius 5 mm), reaches 11 mm toward its centre"),
        "{s12c}"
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
    assert_eq!(corner.elements(), ["a0000004", "p0000001"]);
    // A square with an edge on it: its right side, x 3, the rectangle's second line.
    let edge = refused(&quarter(3.0), &square(-1.0, -2.0, 3.0, 2.0));
    assert_eq!(
        edge.message(),
        "line n0000006 of the profile lies along the axis of arc a0000004 (radius 3 mm), which the sweep can't build"
    );
    assert_eq!(edge.elements(), ["a0000004", "n0000006"]);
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
        message
            .ends_with(" mm toward its centre, past the arc's axis: the sweep would cross itself"),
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
    // 3 toward the second's, which turns the other way.
    let (tight, first, second) = s_curve(2.5);
    for (profile, arc_id) in [
        (square(1.0, -1.0, 3.0, 1.0), first),
        (square(-3.0, -1.0, -1.0, 1.0), second),
    ] {
        let refused = follow(&tight, &profile).unwrap_err();
        assert_eq!(past_axis(&refused, &arc_id, "2.5"), 3.0, "{refused}");
    }
}

#[test]
fn the_stress_tests_sweep064_a_slot_past_a_34_degree_arcs_axis_is_refused() {
    // sweep064 of tests/determinism/stress-reference.json, which OCCT builds valid and the
    // self-interference check passes, its wedge past the axis swept inside out: a slot (two
    // arcs r 1.186 and two lines) with a square hole, on a plane through the path's start,
    // and an arc r 2.683 through 34°. Each sketch is drawn in its plane's frame; the profile
    // reaches 0.46337 past the arc's axis, 3.1465546 toward its centre (the hand checker's
    // reaches_past_axis on the same numbers: 3.146554590625047).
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
        &feature(),
        &chain(&path),
        SketchPlane::Face(path_frame),
        SketchPlane::Face(profile_frame),
        &region(&profile),
        SweepOrientation::Follow,
    )
    .unwrap_err();
    assert_eq!(refused.code(), ErrorCode::InvalidInput);
    let reach = past_axis(refused.message(), &arc_id, "2.6831805579619");
    assert!(close(reach, 3.146554590625047, 1e-9), "{reach}");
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
