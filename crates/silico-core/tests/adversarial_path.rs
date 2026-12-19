//! Break-it for M6.S3's path (`silico_core::path::place`) and its chain
//! (`silico_core::profile::chain`): hostile sketches read as a path, and hostile paths and
//! profiles placed against each other. Each expected value is worked by hand or comes from
//! an independent formula (a disc's reach along a direction, a circle's crossings of a
//! plane), never from the code under test.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::time::{Duration, Instant};

use proptest::prelude::*;
use silico_core::ErrorCode;
use silico_core::document::OriginPlane;
use silico_core::path::{Placed, place};
use silico_core::profile::{Chain, Region};
use silico_protocol::vec3::{norm, sub};
use silico_protocol::{Curve, FaceFrame, SketchPlane, SweepOrientation};

use super::draw::{Draw, feature, messages, sweeping};

// --- Helpers ----------------------------------------------------------------------------

fn on_xz(mut d: Draw) -> Draw {
    d.sketch.plane = OriginPlane::Xz.into();
    d
}

fn region(d: &Draw) -> Region {
    let p = d.made();
    assert_eq!(p.regions.len(), 1);
    p.regions[0].clone()
}

fn disc(x: f64, y: f64, r: f64) -> Region {
    let mut d = Draw::new();
    d.circle(x, y, r);
    region(&d)
}

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Region {
    let mut d = Draw::new();
    d.rectangle(x0, y0, x1, y1);
    region(&d)
}

fn chain(d: &Draw) -> Chain {
    d.chain()
        .unwrap_or_else(|r| panic!("refused: {:#?}", messages(&r)))
}

/// The chain's refusals, each checked for its code, feature, and suggestion.
fn refused_chain(d: &Draw) -> Vec<(String, Vec<String>)> {
    match d.chain() {
        Ok(c) => panic!("made a chain: {c:#?}"),
        Err(r) => {
            for e in r.errors() {
                assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
                assert_eq!(e.feature(), Some(super::draw::FEATURE), "{e}");
                assert!(e.suggestion().is_some(), "{e}");
            }
            r.errors()
                .iter()
                .map(|e| (e.message().to_owned(), e.elements().to_vec()))
                .collect()
        }
    }
}

/// `place`, its refusal checked for code, feature, elements, and suggestion.
fn placed_on(
    path: &Draw,
    path_plane: SketchPlane,
    profile_plane: SketchPlane,
    profile: &Region,
    orientation: SweepOrientation,
) -> Result<Placed, String> {
    place(
        sweeping(),
        &chain(path),
        path_plane,
        profile_plane,
        profile,
        orientation,
    )
    .map_err(|e| {
        assert_eq!(e.code(), ErrorCode::InvalidInput, "{e}");
        assert_eq!(e.feature(), Some(super::draw::FEATURE), "{e}");
        assert!(e.suggestion().is_some(), "{e}");
        assert!(!e.elements().is_empty(), "no elements named: {e}");
        e.message().to_owned()
    })
}

fn follow(path: &Draw, profile: &Region) -> Result<Placed, String> {
    placed_on(
        path,
        SketchPlane::Xz,
        SketchPlane::Xy,
        profile,
        SweepOrientation::Follow,
    )
}

/// The point `s` along a placed path from its first point, in model space, by the curves'
/// own definitions (a line's ends, an arc's centre, radius, and angles).
fn point_along(p: &Placed, mut s: f64) -> [f64; 3] {
    let n = p.path.curves.len();
    for (k, curve) in p.path.curves.iter().enumerate() {
        let (l, at): (f64, Box<dyn Fn(f64) -> [f64; 2]>) = match *curve {
            Curve::Line { start, end } => {
                let l = libm::hypot(end[0] - start[0], end[1] - start[1]);
                (
                    l,
                    Box::new(move |t| {
                        [
                            start[0] + (end[0] - start[0]) * t / l,
                            start[1] + (end[1] - start[1]) * t / l,
                        ]
                    }),
                )
            }
            Curve::Arc {
                center,
                radius,
                start_angle,
                end_angle,
                ..
            } => (
                radius * (end_angle - start_angle).abs(),
                Box::new(move |t| {
                    let a = start_angle + (end_angle - start_angle).signum() * t / radius;
                    [
                        center[0] + radius * libm::cos(a),
                        center[1] + radius * libm::sin(a),
                    ]
                }),
            ),
            Curve::Circle { center, radius } => (
                radius * TAU,
                Box::new(move |t| {
                    let a = t / radius;
                    [
                        center[0] + radius * libm::cos(a),
                        center[1] + radius * libm::sin(a),
                    ]
                }),
            ),
        };
        if s <= l || k == n - 1 {
            return p.path.plane.place(at(s.min(l)));
        }
        s -= l;
    }
    unreachable!("a placed path has a curve")
}

/// The number in `message` after `before` and up to the next " mm".
fn number_after(message: &str, before: &str) -> f64 {
    message
        .split(before)
        .nth(1)
        .and_then(|rest| rest.split(" mm").next())
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no number after {before:?} in {message}"))
}

/// A face frame through `origin` with axes `x` and `y` (unit, square).
fn frame(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> SketchPlane {
    SketchPlane::Face(FaceFrame { origin, x, y })
}

// --- The chain --------------------------------------------------------------------------

#[test]
fn chain_closed_triangle_names_every_corner_the_closing_one_at_its_first_point() {
    // A triangle walked from its least point: three corners of 2π/3 rad each (a right
    // isosceles' are π/2, 3π/4, 3π/4: use an equilateral one so every turn is 2π/3).
    let mut d = on_xz(Draw::new());
    let h = 10.0 * libm::sqrt(3.0) / 2.0;
    let (a, b, c) = (d.point(0.0, 0.0), d.point(10.0, 0.0), d.point(5.0, h));
    d.line(&a, &b);
    d.line(&b, &c);
    d.line(&c, &a);
    let refused = refused_chain(&d);
    assert_eq!(refused.len(), 3, "{refused:#?}");
    let mut at: Vec<String> = refused.iter().map(|(_, e)| e[0].clone()).collect();
    at.sort();
    assert_eq!(at, [a.clone(), b.clone(), c.clone()]);
    for (message, _) in &refused {
        let turn: f64 = message
            .split("the path turns ")
            .nth(1)
            .and_then(|r| r.split(" rad").next())
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("no turn in {message}"));
        assert!((turn - 2.0 * PI / 3.0).abs() < 1e-9, "{message}");
    }
}

#[test]
fn chain_line_then_arc_doubling_back_tangentially_is_a_corner_of_a_half_turn() {
    // Up x = 0 to (0, 10), then an arc about (5, 10) leaving (0, 10) heading down (ccw from
    // angle π): a cusp, the headings opposite. Either the chain's corner rule (a turn of π) or
    // the meeting rule must refuse it; it is no path.
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(0.0, 0.0), d.point(0.0, 10.0));
    let (c, e) = (d.point(5.0, 10.0), d.point(10.0, 10.0));
    d.line(&a, &b);
    d.arc(&c, &b, &e);
    let refused = refused_chain(&d);
    assert!(!refused.is_empty());
}

#[test]
fn chain_d_shape_line_and_arc_on_the_same_two_points_is_closed_with_two_corners() {
    // A half disc: the line from (−10, 0) to (10, 0), the arc back over the top. Both
    // joints are square corners (π/2).
    let mut d = on_xz(Draw::new());
    let (c, l, r) = (d.point(0.0, 0.0), d.point(-10.0, 0.0), d.point(10.0, 0.0));
    d.line(&l, &r);
    d.arc(&c, &r, &l);
    let refused = refused_chain(&d);
    assert_eq!(refused.len(), 2, "{refused:#?}");
    for (m, _) in &refused {
        assert!(m.contains("turns 1.5707963"), "{m}");
    }
}

#[test]
fn chain_two_thousand_collinear_lines_is_one_chain_in_good_time() {
    let n = 2000;
    let mut d = on_xz(Draw::new());
    let points: Vec<String> = (0..=n).map(|k| d.point(0.0, k as f64)).collect();
    for k in 0..n {
        d.line(&points[k], &points[k + 1]);
    }
    let started = Instant::now();
    let made = chain(&d);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(made.curves.len(), n);
    assert!(!made.closed);
}

#[test]
fn chain_a_circle_beside_a_line_is_two_pieces() {
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(50.0, 0.0), d.point(50.0, 10.0));
    d.line(&a, &b);
    d.circle(0.0, 0.0, 5.0);
    let refused = refused_chain(&d);
    assert_eq!(refused.len(), 1, "{refused:#?}");
    assert!(
        refused[0].0.starts_with("the path is in 2 pieces"),
        "{refused:?}"
    );
}

#[test]
fn chain_two_circles_tangent_are_refused_not_walked() {
    let mut d = on_xz(Draw::new());
    d.circle(0.0, 0.0, 5.0);
    d.circle(10.0, 0.0, 5.0);
    assert!(!refused_chain(&d).is_empty());
}

#[test]
fn chain_with_a_solution_missing_a_point_is_an_internal_error_not_a_panic() {
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(0.0, 0.0), d.point(0.0, 10.0));
    d.line(&a, &b);
    let mut solution = d.solution();
    let id = d.sketch.points[1].id.clone();
    solution.points.remove(&id);
    let refused = silico_core::profile::chain(&feature(), &d.sketch, &solution).unwrap_err();
    assert_eq!(refused.errors()[0].code(), ErrorCode::Internal);
    assert!(
        refused.errors()[0].message().contains(&b),
        "{:?}",
        messages(&refused)
    );
}

#[test]
fn chain_open_ends_within_the_tolerance_but_not_one_point_break_the_path() {
    // A ring of two half arcs whose second joint is two points 5e-8 apart.
    let mut d = on_xz(Draw::new());
    let (c, r, l) = (d.point(0.0, 0.0), d.point(20.0, 0.0), d.point(-20.0, 0.0));
    let l2 = d.point(-20.0, 5e-8);
    d.arc(&c, &r, &l);
    d.arc(&c, &l2, &r);
    let refused = refused_chain(&d);
    assert!(
        refused
            .iter()
            .any(|(m, _)| m.contains("so the path breaks there")),
        "{refused:#?}"
    );
}

/// A line up x = X from (X, 0) to (X, 10), then an arc of radius `r` tangent to it there,
/// curving toward +x through `turn` rad, its centre and end computed in floating point
/// (the tangency left to rounding, as a solve leaves it).
fn line_then_tangent_arc(x: f64, r: f64, turn: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(x, 0.0), d.point(x, 10.0));
    let centre = d.point(x + r, 10.0);
    // Clockwise from angle π by `turn`: drawn counter-clockwise from the end to b.
    let e = d.point(
        x + r + r * libm::cos(PI - turn),
        10.0 + r * libm::sin(PI - turn),
    );
    d.line(&a, &b);
    d.arc(&centre, &e, &b);
    d
}

#[test]
fn chain_a_tangent_line_and_arc_far_from_the_origin_is_one_chain() {
    for x in [0.0, 1e3, 1e5, 9.99e5] {
        for r in [0.01, 1.0, 1234.5] {
            let made = chain(&line_then_tangent_arc(x, r, 1.0));
            assert_eq!(made.curves.len(), 2, "x {x} r {r}");
        }
    }
}

// --- Where an open path starts ------------------------------------------------------------

#[test]
fn an_open_paths_end_just_within_the_length_tolerance_of_the_plane_starts_it() {
    let profile = disc(0.0, 0.0, 2.0);
    let line = |z0: f64| {
        let mut d = on_xz(Draw::new());
        let (a, b) = (d.point(0.0, z0), d.point(0.0, 20.0));
        d.line(&a, &b);
        d
    };
    // Started at that end, as drawn, the profile placed at the path's start.
    for z0 in [9e-8, -9e-8] {
        let placed = follow(&line(z0), &profile).unwrap();
        assert_eq!(placed.path.plane, SketchPlane::Xz, "{z0}");
        assert_eq!(
            placed.path.curves,
            vec![Curve::Line {
                start: [0.0, z0],
                end: [0.0, 20.0]
            }],
            "{z0}"
        );
    }
    let off = follow(&line(1.1e-7), &profile).unwrap_err();
    assert!(
        off.starts_with("the path doesn't start on the profile's plane"),
        "{off}"
    );
}

#[test]
fn an_open_path_leaving_the_plane_at_a_tenth_of_the_rule_tolerance_is_refused_as_edge_on() {
    // A line from the origin along x rising 1e-10 per mm to (2000, 2e-7): its far end off
    // the plane (2e-7 past the length tolerance), so the origin starts it, edge on by the
    // rule's 1e-9.
    let profile = disc(0.0, 0.0, 2.0);
    let mut d = on_xz(Draw::new());
    let (a, b) = (d.point(0.0, 0.0), d.point(2000.0, 2e-7));
    d.line(&a, &b);
    let refused = follow(&d, &profile).unwrap_err();
    assert!(
        refused.starts_with("the path starts along the profile's plane"),
        "{refused}"
    );
}

#[test]
fn an_open_path_along_the_plane_drawn_from_its_far_end_names_the_point_it_starts_from() {
    // Drawn from (10, 0), outside the disc, to the origin, inside it: the walk starts at the
    // origin, the line's `to`, and runs along the plane from there.
    let mut d = on_xz(Draw::new());
    let (far, near) = (d.point(10.0, 0.0), d.point(0.0, 0.0));
    let l = d.line(&far, &near);
    let e = place(
        sweeping(),
        &chain(&d),
        SketchPlane::Xz,
        SketchPlane::Xy,
        &disc(0.0, 0.0, 2.0),
        SweepOrientation::Follow,
    )
    .unwrap_err();
    assert_eq!(
        e.message(),
        format!(
            "the path starts along the profile's plane at point {near}, so it would sweep the profile edge on"
        )
    );
    // Each in the path's sketch.
    assert_eq!(
        e.elements(),
        [
            format!("s0000002.sketch.Vertex.{near}"),
            format!("s0000002.sketch.Edge.{l}")
        ]
    );
}

// --- A closed path whose joint lies on the profile's plane -------------------------------

/// A ring of radius `r` about the origin on XZ, drawn as `k` arcs, its joints at
/// `alpha + 2πj/k`.
fn ring_of_arcs(r: f64, k: usize, alpha: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let c = d.point(0.0, 0.0);
    let points: Vec<String> = (0..k)
        .map(|j| {
            let a = alpha + TAU * j as f64 / k as f64;
            d.point(r * libm::cos(a), r * libm::sin(a))
        })
        .collect();
    for j in 0..k {
        d.arc(&c, &points[j], &points[(j + 1) % k]);
    }
    d
}

#[test]
fn a_ring_of_two_half_arcs_is_placed_at_its_joint_on_the_plane_inside_the_profile() {
    for (k, x) in [(2, 20.0), (2, -20.0), (4, 20.0), (4, -20.0)] {
        let ring = ring_of_arcs(20.0, k, 0.0);
        let p = follow(&ring, &disc(x, 0.0, 2.0))
            .unwrap_or_else(|e| panic!("{k} arcs, disc at x {x}: {e}"));
        let at = point_along(&p, p.placement);
        assert!(
            norm(sub(at, [x, 0.0, 0.0])) < 1e-6,
            "{k} arcs, disc at {x}: placed at {at:?}"
        );
    }
}

#[test]
fn a_ring_of_arcs_crossing_a_tilted_profile_plane_at_a_joint_is_placed_there() {
    // The profile's plane through the origin, its x (cos α, 0, sin α) and y the model's y:
    // the ring on XZ crosses it at angle α and α + π, the joint at α.
    for alpha in [0.1, 0.5, 1.0, 2.0, 2.5, -0.7] {
        for k in [2, 3, 5] {
            let ring = ring_of_arcs(20.0, k, alpha);
            let plane = frame(
                [0.0; 3],
                [libm::cos(alpha), 0.0, libm::sin(alpha)],
                [0.0, 1.0, 0.0],
            );
            let p = placed_on(
                &ring,
                SketchPlane::Xz,
                plane,
                &disc(20.0, 0.0, 2.0),
                SweepOrientation::Follow,
            )
            .unwrap_or_else(|e| panic!("α {alpha}, {k} arcs: {e}"));
            let at = point_along(&p, p.placement);
            let want = [20.0 * libm::cos(alpha), 0.0, 20.0 * libm::sin(alpha)];
            assert!(
                norm(sub(at, want)) < 1e-6,
                "α {alpha}, {k} arcs: placed at {at:?}, want {want:?}"
            );
        }
    }
}

#[test]
fn a_ring_of_two_half_arcs_with_a_square_past_its_axis_at_the_joint_is_refused() {
    // The square x −5 to 22 holds the joint (20, 0) and not (−20, 0), and reaches 5 past
    // the ring's axis, the model's y through the origin: 25 toward the centre from the path,
    // less the ring's radius, 20.
    let ring = ring_of_arcs(20.0, 2, 0.0);
    let refused = follow(&ring, &square(-5.0, -2.0, 22.0, 2.0)).unwrap_err();
    assert!(refused.contains("past the arc's axis"), "{refused}");
    assert!(
        (number_after(&refused, "reaches ") - 5.0).abs() < 1e-9,
        "{refused}"
    );
}

/// The stadium of path.rs's edge-on test, its lower side the line z = `z` from (−10, z)
/// to (10, z), its ends half circles r 5 up to the line z = 10 + z.
fn stadium(z: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let (a, b, c, e) = (
        d.point(-10.0, z),
        d.point(10.0, z),
        d.point(10.0, 10.0 + z),
        d.point(-10.0, 10.0 + z),
    );
    let (right, left) = (d.point(10.0, 5.0 + z), d.point(-10.0, 5.0 + z));
    d.line(&a, &b);
    d.arc(&right, &b, &c);
    d.line(&c, &e);
    d.arc(&left, &e, &a);
    d
}

#[test]
fn a_closed_stadium_whose_side_lies_a_nanometre_above_the_plane_over_the_profile_is_edge_on() {
    // As the stadium on z = 0, but its lower side at z = 1e-9, under the length tolerance
    // (and OCCT's IntTol): the profile would be swept edge on, as there.
    let refused = follow(&stadium(1e-9), &disc(0.0, 0.0, 2.0)).unwrap_err();
    // Broke (low), fixed: "the closed path doesn't meet the profile's plane inside the
    // profile": a line 1e-9 off the plane, which an open path's end would be taken as on
    // (within the length tolerance) and OCCT's placement snaps to (IntTol, 1e-5), was read
    // as never meeting it (`meetings_of` took a line in the plane only at heights exactly
    // equal and 0), so the user was told to move the path onto a plane it already lies on.
    assert!(
        refused.contains("touches the profile's plane inside the profile on line"),
        "{refused}"
    );
}

#[test]
fn a_closed_stadium_whose_side_lies_just_under_the_plane_is_never_placed_edge_on() {
    // The lower side h under the plane: each half circle (centre 5 − h above it, r 5) meets
    // z = 0 at d = √(10h − h²) out from its foot, the line–arc joint (±10, −h), leaving
    // the plane at sin φ = d / 5 (4.5e-4 for h 1e-7), past the rule's 1e-9. The profile is
    // a sliver triangle holding that crossing, its base at 0.1d and its apex at 1.2d out
    // from the joint, so its area centre, 0.467d out, is nearer the joint than the
    // crossing: OCCT's placement, which the core mirrors, takes the joint (within IntTol,
    // 1e-5, of the plane), where the path heads along ±x, in the profile's plane. The
    // triangle lies wholly on one side of the arc's fold, so the reach rule passes it on
    // one of the two sides (whichever way the edge-on start orients the normal).
    for h in [1e-7, 5e-6] {
        let d = libm::sqrt(10.0 * h - h * h);
        for side in [1.0, -1.0] {
            let mut t = Draw::new();
            t.polygon(&[
                (side * (10.0 + 0.1 * d), -0.3 * d),
                (side * (10.0 + 1.2 * d), 0.0),
                (side * (10.0 + 0.1 * d), 0.3 * d),
            ]);
            let got = follow(&stadium(-h), &region(&t));
            // Broke (high), fixed: Ok on one side (h 1e-7 and 5e-6, the +x side), placed at
            // the joint, where the path's heading lies in the profile's plane:
            // `closed_placement` checked `leaves` at the crossing, then moved the placement
            // to the snapped end without checking it there, so the profile was swept edge on
            // from its placement (what the stadium on z = 0 is refused for). On the real
            // kernel (silico-kernel's adversarial_sweep_path.rs) h 1e-7 was built invalid and
            // refused, and h 5e-6 was built valid at 3.42e-7 mm³, 3,400 times less than the
            // triangle swept square to the path.
            match &got {
                Ok(p) => {
                    let at = point_along(p, p.placement);
                    panic!(
                        "h {h}, side {side}: placed at {at:?}, {} along, where the path runs along the profile's plane",
                        p.placement
                    );
                }
                Err(refused) if side > 0.0 => assert!(
                    refused.starts_with("the closed path would be placed on arc ")
                        && refused.contains(" at point p0000002, ")
                        && refused.contains("runs along the plane there"),
                    "h {h}: {refused}"
                ),
                Err(_) => {}
            }
        }
    }
}

#[test]
fn a_square_centred_on_the_crossing_beside_a_snapped_joint_is_placed_at_the_crossing() {
    // The tests review's probe: the stadium 5e-6 under the plane, a 2e-3 square centred on
    // the right half circle's crossing, d out from the joint: OCCT's centre for it (its
    // corners' mean) is the crossing itself, nearer than the joint, so it's placed there.
    let h = 5e-6;
    let d = libm::sqrt(10.0 * h - h * h);
    let p = follow(
        &stadium(-h),
        &square(10.0 + d - 1e-3, -1e-3, 10.0 + d + 1e-3, 1e-3),
    )
    .unwrap();
    let at = point_along(&p, p.placement);
    assert!(norm(sub(at, [10.0 + d, 0.0, 0.0])) < 1e-9, "{at:?}");
}

#[test]
fn a_closed_path_in_the_profiles_own_plane_is_refused_saying_it_lies_in_it() {
    // A circle path on XY around a disc profile on XY: it never leaves the plane. Whatever
    // the refusal, it must not say the path doesn't meet the plane: it lies in it.
    let mut ring = Draw::new();
    ring.circle(0.0, 0.0, 20.0);
    let refused = placed_on(
        &ring,
        SketchPlane::Xy,
        SketchPlane::Xy,
        &disc(20.0, 0.0, 2.0),
        SweepOrientation::Follow,
    )
    .unwrap_err();
    // Broke, fixed: "the closed path doesn't meet the profile's plane inside the profile":
    // the circle lies wholly in the plane, its rim through the disc, so the message told the
    // user the opposite of what's wrong (`meetings_of` saw an amplitude of 0 and returned
    // no meeting at all).
    assert!(
        !refused.contains("doesn't meet the profile's plane"),
        "{refused}"
    );
}

// --- Too tight, far from the origin --------------------------------------------------------

/// A quarter arc of radius `r` on XZ about (x + r, 0), from (x, 0) up to (x + r, r).
fn quarter_at(x: f64, r: f64) -> Draw {
    let mut d = on_xz(Draw::new());
    let (c, s, e) = (d.point(x + r, 0.0), d.point(x, 0.0), d.point(x + r, r));
    d.arc(&c, &e, &s);
    d
}

#[test]
fn a_disc_touching_the_axis_smoothly_far_from_the_origin_is_kept() {
    for x in [1e3, 123456.789, 9.99e5] {
        for r in [0.3, 1.0, 7.7] {
            let p = follow(&quarter_at(x, r), &disc(x, 0.0, r));
            assert!(p.is_ok(), "x {x} r {r}: {p:?}");
        }
    }
}

#[test]
fn a_disc_a_micron_past_the_axis_far_from_the_origin_is_refused() {
    for x in [1e3, 123456.789, 9.99e5] {
        for r in [0.3, 1.0, 7.7] {
            let refused = follow(&quarter_at(x, r), &disc(x, 0.0, r + 1e-3)).unwrap_err();
            assert!(
                refused.contains("past the arc's axis"),
                "x {x} r {r}: {refused}"
            );
        }
    }
}

#[test]
fn a_square_with_an_edge_on_the_axis_far_from_the_origin_is_refused_as_along_the_axis() {
    for x in [1e3, 123456.789, 9.99e5] {
        let refused =
            follow(&quarter_at(x, 3.0), &square(x - 1.0, -2.0, x + 3.0, 2.0)).unwrap_err();
        assert!(
            refused.starts_with("line n0000006 of the profile lies along the axis"),
            "x {x}: {refused}"
        );
    }
}

#[test]
fn a_concave_bite_toward_the_centre_doesnt_count_its_circles_far_side() {
    // A rectangle x −5 to 2.5, y −2 to 2, with a half-disc bite r 1 about (2.5, 0) taken
    // from its right side: its reach toward the centre (+x) is 2.5, at the corners, under
    // the arc's radius 3. The bite's circle reaches 3.5 at (3.5, 0), which isn't on the
    // bite: counting it would refuse the profile.
    let mut d = Draw::new();
    let (p0, p1, p2, p3) = (
        d.point(-5.0, -2.0),
        d.point(2.5, -2.0),
        d.point(2.5, 2.0),
        d.point(-5.0, 2.0),
    );
    let (b0, b1, bc) = (d.point(2.5, -1.0), d.point(2.5, 1.0), d.point(2.5, 0.0));
    d.line(&p0, &p1);
    d.line(&p1, &b0);
    d.arc(&bc, &b1, &b0); // counter-clockwise from (2.5, 1) round the left to (2.5, −1)
    d.line(&b1, &p2);
    d.line(&p2, &p3);
    d.line(&p3, &p0);
    let bitten = region(&d);
    assert!(follow(&quarter_at(0.0, 3.0), &bitten).is_ok());
    // A bulge the other way, the arc round the right to (3.5, 0), reaches 3.5 from the arc's
    // centre, 0.5 past its axis at 3: refused.
    let mut d = Draw::new();
    let (p0, p1, p2, p3) = (
        d.point(-5.0, -2.0),
        d.point(2.5, -2.0),
        d.point(2.5, 2.0),
        d.point(-5.0, 2.0),
    );
    let (b0, b1, bc) = (d.point(2.5, -1.0), d.point(2.5, 1.0), d.point(2.5, 0.0));
    d.line(&p0, &p1);
    d.line(&p1, &b0);
    d.arc(&bc, &b0, &b1);
    d.line(&b1, &p2);
    d.line(&p2, &p3);
    d.line(&p3, &p0);
    let bulged = region(&d);
    let refused = follow(&quarter_at(0.0, 3.0), &bulged).unwrap_err();
    assert!(
        (number_after(&refused, "reaches ") - 0.5).abs() < 1e-9,
        "{refused}"
    );
}

#[test]
fn placing_the_same_path_twice_gives_the_same_bits() {
    let ring = ring_of_arcs(20.0, 5, 0.3);
    let plane = frame(
        [0.0; 3],
        [libm::cos(0.3), 0.0, libm::sin(0.3)],
        [0.0, 1.0, 0.0],
    );
    let once = placed_on(
        &ring,
        SketchPlane::Xz,
        plane,
        &disc(20.0, 0.0, 2.0),
        SweepOrientation::Follow,
    )
    .unwrap();
    let again = placed_on(
        &ring,
        SketchPlane::Xz,
        plane,
        &disc(20.0, 0.0, 2.0),
        SweepOrientation::Follow,
    )
    .unwrap();
    assert_eq!(once.placement.to_bits(), again.placement.to_bits());
    assert_eq!(once, again);
}

// --- Properties ---------------------------------------------------------------------------

/// Radii biased to the edges: tiny, unit, and large.
fn radius() -> impl Strategy<Value = f64> {
    prop_oneof![
        1e-3..1e-1f64,
        0.5..5.0f64,
        5.0..500.0f64,
        Just(1.0),
        Just(3.0),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1000, .. ProptestConfig::default() })]

    /// A circle path of radius `r` about (cx, cz) on XZ crosses z = 0 at cx ± √(r² − cz²);
    /// a disc at one crossing, small enough to hold it alone, places the path there.
    #[test]
    fn a_circle_path_is_placed_at_the_crossing_inside_its_disc(
        r in radius(),
        cx in -100.0..100.0f64,
        lean in -0.95..0.95f64,
        right in any::<bool>(),
    ) {
        let cz = lean * r;
        let half = libm::sqrt(r * r - cz * cz);
        let x = if right { cx + half } else { cx - half };
        let mut d = on_xz(Draw::new());
        d.circle(cx, cz, r);
        let p = follow(&d, &disc(x, 0.0, half * 0.5)).map_err(TestCaseError::fail)?;
        let at = point_along(&p, p.placement);
        prop_assert!(
            norm(sub(at, [x, 0.0, 0.0])) < 1e-6 * r.max(1.0),
            "placed at {at:?}, the crossing ({x}, 0, 0)"
        );
    }

    /// A ring of k arcs whose joint lies on a tilted profile plane, the disc there.
    #[test]
    fn a_ring_of_arcs_is_placed_at_its_joint_on_any_tilted_plane(
        r in radius(),
        k in 2usize..7,
        alpha in -PI..PI,
    ) {
        let ring = ring_of_arcs(r, k, alpha);
        let plane = frame(
            [0.0; 3],
            [libm::cos(alpha), 0.0, libm::sin(alpha)],
            [0.0, 1.0, 0.0],
        );
        let p = placed_on(
            &ring,
            SketchPlane::Xz,
            plane,
            &disc(r, 0.0, r * 0.2),
            SweepOrientation::Follow,
        )
        .map_err(TestCaseError::fail)?;
        let at = point_along(&p, p.placement);
        let want = [r * libm::cos(alpha), 0.0, r * libm::sin(alpha)];
        prop_assert!(norm(sub(at, want)) < 1e-6 * r.max(1.0), "placed at {at:?}, want {want:?}");
    }

    /// An arc of radius R from the origin, leaving XY along +z and curving toward the
    /// direction (cos β, sin β, 0); a disc of radius ρ about (sx, sy) on XY reaches
    /// (sx, sy)·d + ρ toward the arc's centre. Refused past the axis exactly when that is
    /// more than R, and the refusal says how far past, that less R.
    #[test]
    fn follow_refuses_a_disc_exactly_when_it_reaches_past_the_arcs_centre(
        big_r in radius(),
        beta in -PI..PI,
        rho_frac in 0.01..2.0f64,
        sx_frac in -1.5..1.5f64,
        sy_frac in -1.5..1.5f64,
    ) {
        let (rho, sx, sy) = (rho_frac * big_r, sx_frac * big_r, sy_frac * big_r);
        let dir = [libm::cos(beta), libm::sin(beta), 0.0];
        let reach = sx * dir[0] + sy * dir[1] + rho;
        prop_assume!((reach - big_r).abs() > 1e-6 * big_r.max(1.0));
        // The path's sketch: x along d, y along +z; the arc about (R, 0), clockwise from the
        // origin (angle π) through 60° to angle 2π/3, drawn counter-clockwise from its end.
        let plane = frame([0.0; 3], dir, [0.0, 0.0, 1.0]);
        let mut d = Draw::new();
        let (c, s, e) = (
            d.point(big_r, 0.0),
            d.point(0.0, 0.0),
            d.point(big_r + big_r * libm::cos(2.0 * PI / 3.0), big_r * libm::sin(2.0 * PI / 3.0)),
        );
        d.arc(&c, &e, &s);
        let got = placed_on(&d, plane, SketchPlane::Xy, &disc(sx, sy, rho), SweepOrientation::Follow);
        if reach > big_r {
            let refused = got.err().ok_or_else(|| TestCaseError::fail(format!("kept a disc reaching {reach} past R {big_r}")))?;
            prop_assert!(refused.contains("past the arc's axis"), "{}", refused);
            let said = number_after(&refused, "reaches ");
            let past = reach - big_r;
            // To the rounding of the coordinates it's worked from (the reach toward the centre's
            // scale), far under the least `past` the assumption above lets through.
            prop_assert!((said - past).abs() <= 1e-9 * reach.abs().max(1.0), "said {said}, past by {past}: {refused}");
        } else {
            prop_assert!(got.is_ok(), "refused a disc reaching {reach} short of R {big_r}: {got:?}");
        }
    }

    /// A fixed arc on XZ from the origin, leaving at γ from +z toward +x and turning toward
    /// +x through θ: its heading's z component, cos(γ + t), is least at the end, or −1 past
    /// a half turn. Refused as turning back exactly when that is below 0.
    #[test]
    fn fixed_refuses_an_arc_exactly_when_its_heading_dips_below_the_plane(
        r in radius(),
        gamma in -1.4..1.4f64,
        theta in 0.01..6.2f64,
    ) {
        prop_assume!((gamma + theta - FRAC_PI_2).abs() > 1e-6);
        let a0 = PI - gamma;
        let c = [r * libm::cos(gamma), -r * libm::sin(gamma)];
        let end = [c[0] + r * libm::cos(a0 - theta), c[1] + r * libm::sin(a0 - theta)];
        // The end on the plane would make the start ambiguous: keep it clear.
        prop_assume!(end[1].abs() > 1e-3 * r.max(1.0));
        let mut d = on_xz(Draw::new());
        let (cc, s, e) = (d.point(c[0], c[1]), d.point(0.0, 0.0), d.point(end[0], end[1]));
        d.arc(&cc, &e, &s);
        let got = placed_on(
            &d,
            SketchPlane::Xz,
            SketchPlane::Xy,
            &square(-r * 0.01, -r * 0.01, r * 0.01, r * 0.01),
            SweepOrientation::Fixed,
        );
        let lowest = if gamma + theta >= PI { -1.0 } else { libm::cos(gamma + theta) };
        if lowest < 0.0 {
            let refused = got.err().ok_or_else(|| TestCaseError::fail("kept an arc turning back".to_owned()))?;
            prop_assert!(refused.contains("turns back toward the profile's plane"), "{}", refused);
        } else {
            prop_assert!(got.is_ok(), "{got:?}");
        }
    }

    /// A line then an arc tangent to it, at any offset and radius, with the arc's end
    /// computed in floating point: one chain, never a corner.
    #[test]
    fn a_line_and_a_tangent_arc_are_one_chain_at_any_offset(
        x in prop_oneof![-1e5..1e5f64, Just(9.99e5), Just(-9.99e5)],
        r in radius(),
        turn in 0.01..3.0f64,
    ) {
        let made = line_then_tangent_arc(x, r, turn).chain();
        prop_assert!(made.is_ok(), "{:?}", made.err().map(|r| messages(&r)));
    }
}

// Review, M6.S4 round 2: a refusal of `place` that names a closed path's curves names the
// first hundred and counts them all, as every refusal's elements are listed. Since the M6
// milestone review (R9-M), a path of more than a hundred curves is refused for them first,
// naming none (docs/ports/sweep.md, section 7, *The kernel's caps*), so a closed path's
// refusal lists every curve: a ring of a hundred, all of them, in the order the chain walks.
#[test]
fn a_closed_ring_of_120_arcs_is_refused_for_its_curves_and_one_of_100_swept_fixed_lists_all() {
    let swept_fixed = |ring: &Draw| {
        place(
            sweeping(),
            &chain(ring),
            SketchPlane::Xz,
            SketchPlane::Xy,
            &disc(20.0, 0.0, 2.0),
            SweepOrientation::Fixed,
        )
        .unwrap_err()
    };
    let e = swept_fixed(&ring_of_arcs(20.0, 120, 0.0));
    assert_eq!(
        e.message(),
        "the path, sketch s0000002, has 120 curves, more than the 100 a sweep follows"
    );
    assert_eq!(e.parameter(), Some("path"));
    assert!(e.elements().is_empty(), "{e}");
    assert_eq!(e.elements_total(), 0, "{e}");
    let ring = ring_of_arcs(20.0, 100, 0.0);
    // The chain walks from its least-ID point, the first on the ring, along the smaller-ID
    // of its two arcs, the first drawn: the arcs in the order drawn.
    let arcs: Vec<String> = ring.sketch.arcs.iter().map(|a| a.id.to_string()).collect();
    assert_eq!(arcs.len(), 100);
    let e = swept_fixed(&ring);
    assert!(
        e.message()
            .starts_with("a closed path can't be swept fixed"),
        "{e}"
    );
    assert_eq!(e.elements().len(), 100, "{e}");
    assert_eq!(e.elements_total(), 100, "{e}");
    for (k, element) in e.elements().iter().enumerate() {
        assert!(
            element.ends_with(&format!(".sketch.Edge.{}", arcs[k])),
            "{k}: {element}"
        );
    }
}

// Review, M6.S4 round 2: the pieces' refusal names at most a hundred curves, a piece of
// more cut short and counted: one piece of 150 lines up x = 0, and one line apart at
// x = 50, names the first piece's first 100 lines and counts its other 50 and the piece
// apart.
#[test]
fn a_piece_of_150_lines_beside_a_line_apart_names_at_most_100_curves() {
    let mut d = on_xz(Draw::new());
    let points: Vec<String> = (0..=150).map(|k| d.point(0.0, k as f64)).collect();
    for k in 0..150 {
        d.line(&points[k], &points[k + 1]);
    }
    let (a, b) = (d.point(50.0, 0.0), d.point(50.0, 10.0));
    d.line(&a, &b);
    let refused = refused_chain(&d);
    assert_eq!(refused.len(), 1, "{refused:#?}");
    let (message, elements) = &refused[0];
    assert_eq!(message.matches("line n").count(), 100, "{message}");
    // The piece's first 100 lines, in ID order: the first drawn first, the 100th last.
    let lines: Vec<String> = d.sketch.lines.iter().map(|l| l.id.to_string()).collect();
    assert!(
        message.starts_with(&format!("the path is in 2 pieces (line {}, ", lines[0])),
        "{message}"
    );
    assert!(
        message.contains(&format!(
            "line {}, and 50 more; and 1 more piece)",
            lines[99]
        )),
        "{message}"
    );
    assert!(
        message.contains(", and 50 more; and 1 more piece)"),
        "{message}"
    );
    // Every curve is still an element: the 150 and the line apart.
    assert_eq!(elements.len(), 151);
}

// Review, M6.S4 round 4: a piece's curves are named in ID order, not in the order a walk
// meets them: a chain drawn from its middle, l1 then l2 above it and l3 below, is named
// l1, l2, l3, whichever way a walk from l1 goes first.
#[test]
fn a_piece_drawn_from_its_middle_is_named_in_id_order() {
    let mut d = on_xz(Draw::new());
    let p: Vec<String> = (0..4).map(|k| d.point(0.0, k as f64 * 10.0)).collect();
    let l1 = d.line(&p[1], &p[2]);
    let l2 = d.line(&p[2], &p[3]);
    let l3 = d.line(&p[0], &p[1]);
    let (a, b) = (d.point(50.0, 0.0), d.point(50.0, 10.0));
    let l4 = d.line(&a, &b);
    let refused = refused_chain(&d);
    assert_eq!(refused.len(), 1, "{refused:#?}");
    assert!(
        refused[0].0.starts_with(&format!(
            "the path is in 2 pieces (line {l1}, line {l2}, line {l3}; line {l4})"
        )),
        "{}",
        refused[0].0
    );
}
