//! M6.S3, a sweep's path (docs/ports/sweep.md, section 7, *The path*): a sketch's curves
//! read as one chain, and the chain placed against the profile, each rule on sketches drawn
//! by hand, each value worked by hand. The profile is on XY at the origin and the path on
//! XZ (its sketch x global x, its y global z), as section 2's probes have them.

use std::f64::consts::PI;

use silico_core::ErrorCode;
use silico_core::document::OriginPlane;
use silico_core::path::{Placed, place};
use silico_core::profile::{Chain, Region};
use silico_protocol::{Curve, SketchPlane, SweepOrientation};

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
    let corner = follow(&quarter(3.0), &region(&d)).unwrap_err();
    assert!(
        corner.starts_with("a corner of the profile touches the axis"),
        "{corner}"
    );
    // A square with an edge on it, x = 3.
    let edge = follow(&quarter(3.0), &square(-1.0, -2.0, 3.0, 2.0)).unwrap_err();
    assert!(
        edge.starts_with("an edge of the profile lies along the axis"),
        "{edge}"
    );
    // A square reaching away from the centre.
    assert!(follow(&quarter(3.0), &square(-10.0, -2.0, 0.0, 2.0)).is_ok());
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
