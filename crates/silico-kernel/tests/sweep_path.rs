//! M6.S3 on the kernel: sweeps whose paths the core read from sketches and placed against
//! their profiles (`profile::chain`, `path::place`), built by the kernel's sweep along a
//! path, each solid's volume, centre of mass, and tight box worked by hand. The profile is
//! on XY and the path on XZ (its sketch x global x, its y global z), as section 2's probes
//! of docs/ports/sweep.md have them; each path is drawn both ways, so the end the reader
//! starts from is the rule's, not the drawing's.

use std::f64::consts::{FRAC_PI_4, PI};

use silico_core::ErrorCode;
use silico_core::document::{ElementId, OriginPlane};
use silico_core::path::place;
use silico_core::profile::{Chain, CurveKind, Edge};
use silico_protocol::{
    Curve, FaceFrame, FreecadMeasures, SketchPlane, SweepOrientation, SweepPath,
};

use super::close::assert_close;
use super::draw::{Draw, messages, sweeping};
use super::kernel::kernel;
use super::sweep_along::clockwise;

/// Volumes and centres to this, relative; the sweep's own tolerance is 1e-7.
const PRECISE: f64 = 1e-7;

fn on_xz(mut d: Draw) -> Draw {
    d.sketch.plane = OriginPlane::Xz.into();
    d
}

/// The sweep of `profile`'s one region along `path`, as the core reads and places them,
/// measured as FreeCAD measures it; or the core's refusal.
fn swept(path: &Draw, profile: &Draw, orientation: SweepOrientation) -> FreecadMeasures {
    let chain = path
        .chain()
        .unwrap_or_else(|r| panic!("the path refused: {:#?}", messages(&r)));
    let made = profile.made();
    let placed = place(
        sweeping(),
        &chain,
        SketchPlane::Xz,
        SketchPlane::Xy,
        &made.regions[0],
        orientation,
    )
    .unwrap_or_else(|e| panic!("the core refused: {}", e.message()));
    let mut k = kernel();
    let faces = k.make_faces(&made.faces(SketchPlane::Xy)).unwrap();
    let built = k
        .sweep_along(&faces.shape, &placed.path, orientation, placed.placement)
        .unwrap_or_else(|e| panic!("the kernel refused: {} ({:?})", e.message(), e.cause()));
    k.measure_as_freecad(&built.shape).unwrap()
}

fn assert_measures(
    what: &str,
    m: &FreecadMeasures,
    volume: f64,
    centre: [f64; 3],
    box_: [[f64; 3]; 2],
) {
    assert_close(&format!("{what}: volume"), m.volume, volume, PRECISE);
    // Each coordinate to 1e-7 of the solid's size (some are 0).
    let size = box_[1]
        .iter()
        .zip(box_[0])
        .map(|(h, l)| h - l)
        .fold(0.0, f64::max);
    for k in 0..3 {
        assert!(
            (m.center[k] - centre[k]).abs() <= 1e-7 * size,
            "{what}: centre {:?}, want {centre:?}",
            m.center
        );
    }
    let Some(bounds) = m.bounds else {
        panic!("{what}: no box");
    };
    for side in 0..2 {
        for k in 0..3 {
            assert!(
                (bounds[side][k] - box_[side][k]).abs() <= 1e-6,
                "{what}: box {bounds:?}, want {box_:?}"
            );
        }
    }
}

fn disc(x: f64, y: f64, r: f64) -> Draw {
    let mut d = Draw::new();
    d.circle(x, y, r);
    d
}

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> Draw {
    let mut d = Draw::new();
    d.rectangle(x0, y0, x1, y1);
    d
}

/// A path of one line on XZ, from `a` to `b`.
fn line(a: (f64, f64), b: (f64, f64)) -> Draw {
    let mut d = on_xz(Draw::new());
    let (p, q) = (d.point(a.0, a.1), d.point(b.0, b.1));
    d.line(&p, &q);
    d
}

/// A path of one arc on XZ about `c`, counter-clockwise from `start` to `end`, drawn with
/// its points in the order given or the other (`flip`), so either end has the least ID.
fn arc(c: (f64, f64), start: (f64, f64), end: (f64, f64), flip: bool) -> Draw {
    let mut d = on_xz(Draw::new());
    let centre = d.point(c.0, c.1);
    let (s, e) = if flip {
        let e = d.point(end.0, end.1);
        (d.point(start.0, start.1), e)
    } else {
        let s = d.point(start.0, start.1);
        (s, d.point(end.0, end.1))
    };
    d.arc(&centre, &s, &e);
    d
}

/// The quarter arc r 20 about (20, 0), from the origin up to (20, 20).
fn quarter(r: f64, flip: bool) -> Draw {
    arc((r, 0.0), (r, r), (0.0, 0.0), flip)
}

#[test]
fn a_path_beside_the_profile_sweeps_it_where_it_is_s7c() {
    // A disc r 2 at the origin, the path the line x = 10 from the plane up 20: the disc
    // keeps its place, a cylinder 4π · 20 from z 0 to 20, either way the line's drawn.
    for path in [
        line((10.0, 0.0), (10.0, 20.0)),
        line((10.0, 20.0), (10.0, 0.0)),
    ] {
        let m = swept(&path, &disc(0.0, 0.0, 2.0), SweepOrientation::Follow);
        assert_measures(
            "S7c",
            &m,
            80.0 * PI,
            [0.0, 0.0, 10.0],
            [[-2.0, -2.0, 0.0], [2.0, 2.0, 20.0]],
        );
    }
}

#[test]
fn a_square_beside_a_quarter_arc_turns_about_its_axis_s13() {
    // The square x 3 to 7, y −2 to 2, turned a quarter about the arc's axis, the line
    // x = 20, z = 0: radii 13 to 17 from it. By Pappus, 16 · 15 · π/2 = 120π; its centre on
    // the quarter's bisector, (2/3)(b³ − a³)/(b² − a²) · sin β / β from the axis, β = π/4.
    let (a, b, beta) = (13.0_f64, 17.0_f64, FRAC_PI_4);
    let d = 2.0 / 3.0 * (b * b * b - a * a * a) / (b * b - a * a) * libm::sin(beta) / beta;
    let along = d * libm::cos(beta);
    for flip in [false, true] {
        let m = swept(
            &quarter(20.0, flip),
            &square(3.0, -2.0, 7.0, 2.0),
            SweepOrientation::Follow,
        );
        assert_measures(
            "S13",
            &m,
            120.0 * PI,
            [20.0 - along, 0.0, along],
            [[3.0, -2.0, 0.0], [20.0, 2.0, 17.0]],
        );
        // Fixed, the square is carried up the arc unturned: 16 · 20 by Cavalieri, its
        // centre the square's (5, 0) moved by the arc's mean x over its height, 20 − 5π,
        // and half its rise.
        let m = swept(
            &quarter(20.0, flip),
            &square(3.0, -2.0, 7.0, 2.0),
            SweepOrientation::Fixed,
        );
        assert_measures(
            "S13 fixed",
            &m,
            320.0,
            [25.0 - 5.0 * PI, 0.0, 10.0],
            [[3.0, -2.0, 0.0], [27.0, 2.0, 20.0]],
        );
    }
}

#[test]
fn a_major_arc_from_the_profile_sweeps_from_the_end_inside_it() {
    // A 2 × 2 square at the origin, the path the major arc about (5, 3) from the origin
    // over the top to (10, 0): both ends on the plane, the origin's inside the square, so
    // the sweep starts there whichever end is drawn first. The arc turns 2π − 2 atan(5/3);
    // the square, at an angle to it, sweeps its area times the rate its centroid's normal
    // turns, n · (a × (g − c)) = 5, per radian: 20 per radian.
    //
    // Its centre: each point q of the square turns about the axis (5, y, 3) along +y, at the
    // rate w(q) = 5 − x, so the solid's moment about the axis's point c is
    // ∫₀ᵀ R(θ) m dθ, m = ∫ w (q − c) dA = (−304/3, 0, −60) over the square. With
    // cos T = −8/17 and sin T = −15/17, that's (m_x sin T + m_z (1 − cos T), 0,
    // −m_x (1 − cos T) + m_z sin T) = (20/17, 0, 10300/51), over the volume 20T. Its box:
    // each point turns clockwise in XZ from its start, through 180°, 90°, and 0°, to its
    // end, so the box reaches the far point's radius √45 left, up, and right; it ends
    // lowest at the square's far corner, turned to z = 3 − 66/17 = −15/17. From the other
    // end the square would turn the other way, under the plane, the same volume elsewhere.
    let turn = 2.0 * PI - 2.0 * libm::atan2(5.0, 3.0);
    let far = libm::sqrt(45.0);
    for flip in [false, true] {
        let m = swept(
            &arc((5.0, 3.0), (10.0, 0.0), (0.0, 0.0), flip),
            &square(-1.0, -1.0, 1.0, 1.0),
            SweepOrientation::Follow,
        );
        assert_measures(
            "the major arc",
            &m,
            20.0 * turn,
            [5.0 + 1.0 / (17.0 * turn), 0.0, 3.0 + 515.0 / (51.0 * turn)],
            [[5.0 - far, -1.0, -15.0 / 17.0], [5.0 + far, 1.0, 3.0 + far]],
        );
    }
}

#[test]
fn a_ring_sweeps_the_same_torus_wherever_the_profile_sits_on_it_s8_s8c() {
    // A disc r 2 round the ring r 20 on XZ, at its circle's start (S8) and half a turn on
    // (S8c): 160π², the same torus.
    let mut ring = on_xz(Draw::new());
    ring.circle(0.0, 0.0, 20.0);
    for x in [20.0, -20.0] {
        let m = swept(&ring, &disc(x, 0.0, 2.0), SweepOrientation::Follow);
        assert_measures(
            "S8",
            &m,
            160.0 * PI * PI,
            [0.0, 0.0, 0.0],
            [[-22.0, -2.0, -22.0], [22.0, 2.0, 22.0]],
        );
    }
}

#[test]
fn a_profile_touching_an_arcs_axis_or_reaching_away_from_it_is_built_s12b() {
    // S12b: a disc r 3 along the quarter arc r 3, touching its axis: 9π · 3 · π/2.
    let m = swept(
        &quarter(3.0, false),
        &disc(0.0, 0.0, 3.0),
        SweepOrientation::Follow,
    );
    assert_close("S12b", m.volume, 13.5 * PI * PI, PRECISE);
    // The square x −4 to 0 reaching away from the arc's centre: 16 · 5 · π/2.
    let m = swept(
        &quarter(3.0, true),
        &square(-4.0, -2.0, 0.0, 2.0),
        SweepOrientation::Follow,
    );
    assert_close("reaching away", m.volume, 40.0 * PI, PRECISE);
}

#[test]
fn s12bs_disc_as_two_half_circles_and_a_square_reaching_away_are_built() {
    // S12b's disc as two half circles joined at (3, 0), on the axis, smoothly: 13.5π².
    let mut halves = Draw::new();
    let (c, right, left) = (
        halves.point(0.0, 0.0),
        halves.point(3.0, 0.0),
        halves.point(-3.0, 0.0),
    );
    halves.arc(&c, &right, &left);
    halves.arc(&c, &left, &right);
    let m = swept(&quarter(3.0, false), &halves, SweepOrientation::Follow);
    assert_close("S12b in halves", m.volume, 13.5 * PI * PI, PRECISE);
    // Section 2's square 10, x −11 to −1, along S12c's arc r 5, reaching away from its
    // centre: its centroid 11 from the axis, 100 · 11 · π/2 = 550π.
    let m = swept(
        &quarter(5.0, false),
        &square(-11.0, -5.0, -1.0, 5.0),
        SweepOrientation::Follow,
    );
    assert_close("reaching away", m.volume, 550.0 * PI, PRECISE);
}

#[test]
fn s13s_arc_and_its_mirror_swept_fixed_rise_parallel_through_the_joint() {
    // S13's quarter arc r 20 from the origin to (20, 20), where it runs parallel to the
    // plane, and its mirror in z = 20 on to (40, 40), rising again: the square x 3 to 7
    // carried unturned, 16 · 40 = 640 by Cavalieri. Its centre: the square's (5, 0) moved by
    // the path's mean x over its height, ((400 − 100π) + (400 + 100π)) / 40 = 20, at half
    // its rise.
    for flip in [false, true] {
        let mut d = on_xz(Draw::new());
        let (start, joint, end) = if flip {
            let e = d.point(40.0, 40.0);
            let j = d.point(20.0, 20.0);
            (d.point(0.0, 0.0), j, e)
        } else {
            let s = d.point(0.0, 0.0);
            let j = d.point(20.0, 20.0);
            (s, j, d.point(40.0, 40.0))
        };
        let (low, high) = (d.point(20.0, 0.0), d.point(20.0, 40.0));
        d.arc(&low, &joint, &start);
        d.arc(&high, &joint, &end);
        let m = swept(&d, &square(3.0, -2.0, 7.0, 2.0), SweepOrientation::Fixed);
        assert_measures(
            "S13 and its mirror, fixed",
            &m,
            640.0,
            [25.0, 0.0, 20.0],
            [[3.0, -2.0, 0.0], [47.0, 2.0, 40.0]],
        );
    }
}

/// The 40 × 40 rectangle on XZ about the origin with corners rounded r 10, its points and
/// curves drawn from the `k`th on, so each draws a different point first.
fn rounded(k: usize) -> Draw {
    let corners = [
        (-10.0, -20.0),
        (10.0, -20.0),
        (20.0, -10.0),
        (20.0, 10.0),
        (10.0, 20.0),
        (-10.0, 20.0),
        (-20.0, 10.0),
        (-20.0, -10.0),
    ];
    let centres = [(10.0, -10.0), (10.0, 10.0), (-10.0, 10.0), (-10.0, -10.0)];
    let mut d = on_xz(Draw::new());
    let mut ids = vec![String::new(); 8];
    for i in 0..8 {
        let j = (i + k) % 8;
        ids[j] = d.point(corners[j].0, corners[j].1);
    }
    let centre_ids: Vec<String> = centres.iter().map(|&(x, z)| d.point(x, z)).collect();
    for i in 0..8 {
        let j = (i + k) % 8;
        let next = &ids[(j + 1) % 8];
        if j.is_multiple_of(2) {
            d.line(&ids[j], next);
        } else {
            d.arc(&centre_ids[j / 2], &ids[j], next);
        }
    }
    d
}

#[test]
fn a_closed_path_started_anywhere_on_its_loop_sweeps_the_same_solid() {
    // A disc r 2 at (20, 0, 0) round the rounded rectangle (S8b): 4π(80 + 20π), centred on
    // the origin, whichever point the path's walk starts from.
    let mut placements = Vec::new();
    for k in 0..8 {
        let path = rounded(k);
        let profile = disc(20.0, 0.0, 2.0);
        let placed = place(
            sweeping(),
            &path.chain().unwrap(),
            SketchPlane::Xz,
            SketchPlane::Xy,
            &profile.made().regions[0],
            SweepOrientation::Follow,
        )
        .unwrap();
        placements.push(placed.placement);
        let m = swept(&path, &profile, SweepOrientation::Follow);
        assert_measures(
            &format!("S8b drawn from {k}"),
            &m,
            4.0 * PI * (80.0 + 20.0 * PI),
            [0.0, 0.0, 0.0],
            [[-22.0, -2.0, -22.0], [22.0, 2.0, 22.0]],
        );
    }
    placements.sort_by(f64::total_cmp);
    placements.dedup();
    assert!(placements.len() > 1, "{placements:?}");
}

/// `path`'s curves as a chain the reader could have made, closed, its curves and points
/// named in walking order.
fn chain_of(path: &SweepPath) -> Chain {
    let id = |kind: char, k: usize| ElementId::new(&format!("{kind}{k:07}")).unwrap();
    let n = path.curves.len();
    let curves = path
        .curves
        .iter()
        .enumerate()
        .map(|(k, curve)| {
            let (kind, center) = match curve {
                Curve::Line { .. } => (CurveKind::Line, None),
                Curve::Arc { .. } => (CurveKind::Arc, Some(id('c', k + 1))),
                Curve::Circle { .. } => (CurveKind::Circle, Some(id('c', k + 1))),
            };
            Edge {
                curve: id('n', k + 1),
                kind,
                center,
                ends: Some([id('p', k + 1), id('p', (k + 1) % n + 1)]),
                reversed: false,
                sent: *curve,
            }
        })
        .collect();
    Chain {
        plane: OriginPlane::Xz.into(),
        curves,
        closed: true,
    }
}

#[test]
fn the_core_places_a_loop_at_the_joint_or_the_crossing_as_occt_does() {
    // M6.S2's snap cases (sweep_along.rs, whose hand values that test holds to OCCT's own
    // placements to 1e-9): a circle r 2 on a plane near the joint at (20, 0, 10) of the
    // clockwise rounded rectangle, 20 + 5π along. The core's pick, from the same frames,
    // is each to 1e-9.
    let path = chain_of(&clockwise());
    let joint = 20.0 + 5.0 * PI;
    let (sin, cos) = (0.5, 0.75f64.sqrt());
    let x = [cos, 0.0, -sin];
    let n = [sin, 0.0, cos];
    let foot = |d: f64| [20.0 - d * n[0], 0.0, 10.0 - d * n[2]];
    let level = [1.0, 0.0, 0.0];
    // Each: its frame's origin and x, the circle's centre along x, and OCCT's place.
    type Case<'a> = (&'a str, [f64; 3], [f64; 3], f64, f64);
    let cases: Vec<Case> = vec![
        (
            "square, after",
            [20.0, 0.0, 10.0 - 5e-6],
            level,
            0.0,
            joint + 5e-6,
        ),
        (
            "square, before",
            [20.0 - 1.25e-12, 0.0, 10.0 + 5e-6],
            level,
            0.0,
            joint - 5e-6,
        ),
        (
            "turned 5e-6 after, past the foot",
            foot(5e-6),
            x,
            -1.0,
            joint,
        ),
        (
            "turned 5e-6 after, the crossing's side",
            foot(5e-6),
            x,
            1.0,
            joint + 5e-6 / cos,
        ),
        (
            "turned 5e-6 before, past the foot",
            foot(-5e-6),
            x,
            1.0,
            joint,
        ),
        (
            "turned 5e-6 before, the crossing's side",
            foot(-5e-6),
            x,
            -1.0,
            joint - 5e-6 / cos,
        ),
        ("turned 9.9e-6 after", foot(9.9e-6), x, -1.0, joint),
        ("turned 0.999e-5 after", foot(0.999e-5), x, -1.0, joint),
        (
            "turned 1.001e-5 after",
            foot(1.001e-5),
            x,
            -1.0,
            joint + 1.001e-5 / cos,
        ),
        (
            "turned 1.2e-5 after",
            foot(1.2e-5),
            x,
            -1.0,
            joint + 1.2e-5 / cos,
        ),
    ];
    for (what, origin, x, center, at) in cases {
        let frame = FaceFrame {
            origin,
            x,
            y: [0.0, 1.0, 0.0],
        };
        let region = disc(center, 0.0, 2.0).made().regions[0].clone();
        let placed = place(
            sweeping(),
            &path,
            SketchPlane::Xz,
            SketchPlane::Face(frame),
            &region,
            SweepOrientation::Follow,
        )
        .unwrap_or_else(|e| panic!("{what}: {}", e.message()));
        assert!(
            (placed.placement - at).abs() < 1e-9,
            "{what}: the core places it at {}, OCCT at {at}",
            placed.placement
        );
    }
}

#[test]
fn an_asymmetric_profile_is_placed_at_the_joint_or_the_crossing_by_occts_own_centre() {
    // The snap case "turned 5e-6 after": the plane 5e-6 under the joint at (20, 0, 10),
    // turned 30°. The joint's foot is the frame's origin and the crossing lies 5e-6 tan 30°
    // along its x, 5e-6 / cos 30° on along the path, so OCCT takes the joint where its
    // loop's centre lies at x below about −2.9e-6, and the crossing otherwise. OCCT's
    // centre isn't the area's (the port review's probe): a trapezoid's is its corners' mean, x +0.02, where its area's is at
    // −0.0217, so it's placed at the crossing; a D of r 1 about (−0.423, 0), its line on
    // the left, has its centre at the mean of ten points on each span of it as one
    // B-spline, x −0.00135, where its area's is at +0.00141, so it's placed at the joint.
    let path = chain_of(&clockwise());
    let joint = 20.0 + 5.0 * PI;
    let (sin, cos) = (0.5, 0.75f64.sqrt());
    let x = [cos, 0.0, -sin];
    let n = [sin, 0.0, cos];
    let d = 5e-6;
    let frame = FaceFrame {
        origin: [20.0 - d * n[0], 0.0, 10.0 - d * n[2]],
        x,
        y: [0.0, 1.0, 0.0],
    };
    let mut trapezoid = Draw::new();
    trapezoid.polygon(&[(-2.98, -1.0), (2.02, -1.0), (2.02, 1.0), (-0.98, 1.0)]);
    let mut d_shape = Draw::new();
    let (c, low, high) = (
        d_shape.point(-0.423, 0.0),
        d_shape.point(-0.423, -1.0),
        d_shape.point(-0.423, 1.0),
    );
    d_shape.arc(&c, &low, &high);
    d_shape.line(&high, &low);
    // The D moved right so OCCT's centre is at x +0.0005: placed at the crossing, where
    // its half circle as one span, or with weights all 1, would put it at x −0.137 or
    // −0.042 and take the joint.
    let mut d_right = Draw::new();
    let x0 = -0.4211481732949327;
    let (c, low, high) = (
        d_right.point(x0, 0.0),
        d_right.point(x0, -1.0),
        d_right.point(x0, 1.0),
    );
    d_right.arc(&c, &low, &high);
    d_right.line(&high, &low);
    // A 4 × 2 rectangle about the joint's foot, its centre x 0: placed at the crossing,
    // whole and with its bottom split at x −1, the halves joined into one span by OCCT,
    // first and second or last and first; but with the halves its last two edges, at the
    // B-spline's seam, five spans, its centre (−0.2, −0.2), so at the joint.
    let rectangle = |corners: &[(f64, f64)]| {
        let mut r = Draw::new();
        r.polygon(corners);
        r
    };
    let whole = rectangle(&[(-2.0, -1.0), (2.0, -1.0), (2.0, 1.0), (-2.0, 1.0)]);
    let split = rectangle(&[
        (-2.0, -1.0),
        (-1.0, -1.0),
        (2.0, -1.0),
        (2.0, 1.0),
        (-2.0, 1.0),
    ]);
    let wrap = rectangle(&[
        (-1.0, -1.0),
        (2.0, -1.0),
        (2.0, 1.0),
        (-2.0, 1.0),
        (-2.0, -1.0),
    ]);
    let seam = rectangle(&[
        (2.0, -1.0),
        (2.0, 1.0),
        (-2.0, 1.0),
        (-2.0, -1.0),
        (-1.0, -1.0),
    ]);
    // Its left side split at y 0 and pushed out by e: on this frame, off by 0.866 e along
    // model x and 0.5 e along z, so OCCT joins the halves (at degree 1) to e 1.1547e-7, each
    // coordinate to 1e-7, and the rectangle is placed at the crossing; past that, five
    // spans, its centre x −0.4, at the joint.
    let left = |e: f64| {
        rectangle(&[
            (-2.0 - e, 0.0),
            (-2.0, -1.0),
            (2.0, -1.0),
            (2.0, 1.0),
            (-2.0, 1.0),
        ])
    };
    let (left_in, left_out) = (left(1.1e-7), left(1.2e-7));
    // The port review's probe: a D of r 1 about (c, 0), its half circle first, then its top
    // to (c − 4, 1) through a point h above it, and its back and bottom. After the arc the
    // B-spline is of degree 2, its knot removed twice (`path`'s `Run`). Split 0.4 from
    // its end, about (1.268, 0): joined, its centre x −0.079, at the joint; split 5e-8 above,
    // off by 2.2e-7 at the second removal though by 5e-8 at degree 1, so kept, its centre x
    // +0.079, at the crossing. Split at its middle, about (1.398, 0): 1.5e-7 above, off by
    // 7.5e-8 and then nothing, so joined though past 1e-7 at degree 1, its centre x +0.051,
    // at the crossing; 2.1e-7 above, kept, x −0.058, at the joint.
    let through = |c: f64, joints: &[(f64, f64)], second_first: bool| {
        let mut p = Draw::new();
        let (centre, low, high) = (p.point(c, 0.0), p.point(c, -1.0), p.point(c, 1.0));
        let mut top = vec![high.clone()];
        top.extend(joints.iter().map(|&(x, h)| p.point(x, 1.0 + h)));
        top.push(p.point(c - 4.0, 1.0));
        let bottom = p.point(c - 4.0, -1.0);
        p.arc(&centre, &low, &high);
        for (k, pair) in top.windows(2).enumerate() {
            // Its top's second line named first, the loop is walked from it, so its first
            // line is added last, before it.
            if second_first && k == 1 {
                p.line_named("a0000000", &pair[0], &pair[1]);
            } else {
                p.line(&pair[0], &pair[1]);
            }
        }
        p.line(&top[top.len() - 1], &bottom);
        p.line(&bottom, &low);
        p
    };
    let probe = |c: f64, split: f64, h: f64| through(c, &[(split, h)], false);
    let (probe_joined, probe_kept) = (probe(1.268, 0.868, 0.0), probe(1.268, 0.868, 5e-8));
    let middle_joined = probe(1.398, -0.602, 1.5e-7);
    let middle_kept = probe(1.398, -0.602, 2.1e-7);
    // Its top's first line added last, before the second, at degree 2 as the second is
    // after the arc: split at its middle, joined 1.5e-7 above, kept 2.1e-7 above, as above.
    let wrap_joined = through(1.398, &[(-0.602, 1.5e-7)], true);
    let wrap_kept = through(1.398, &[(-0.602, 2.1e-7)], true);
    // Its top in three lines, each joint tested against what the last removal left (the
    // port review's probe and its kin; `path`'s `Run`, whose counts the core's unit test
    // holds to a transcription of OCCT's into Python): 0.2, 0.2, and 3.6 long, the first
    // joint 1.5e-7 above, joined with its pole averaged 1.5e-7 above the line, so the
    // second is kept, x +0.079, at the crossing (tested with the joined pair one fresh line,
    // joined, x −0.079, at the joint); about (1.19, 0), 0.4, 0.8, and 2.8 long, the first joint 1.5e-7 above,
    // its knot left at 1, so the second, in line, is joined, x +0.0008, at the crossing
    // (tested between fresh lines, kept, x −0.0007, at the joint).
    let row_in_line = through(1.268, &[(1.068, 0.0), (0.868, 0.0)], false);
    let row_averaged = through(1.268, &[(1.068, 1.5e-7), (0.868, 0.0)], false);
    let row_reaching = through(1.19, &[(0.79, 1.5e-7), (-0.01, 0.0)], false);
    let crossing = joint + d / cos;
    let mut k = kernel();
    for (what, profile, want) in [
        ("trapezoid", &trapezoid, crossing),
        ("D", &d_shape, joint),
        ("D moved right", &d_right, crossing),
        ("rectangle", &whole, crossing),
        ("rectangle, split", &split, crossing),
        ("rectangle, split across its first edge", &wrap, crossing),
        ("rectangle, split at its seam", &seam, joint),
        ("rectangle, its left side 1.1e-7 out", &left_in, crossing),
        ("rectangle, its left side 1.2e-7 out", &left_out, joint),
        ("probe, in line", &probe_joined, joint),
        ("probe, 5e-8 above", &probe_kept, crossing),
        (
            "probe split at its middle, 1.5e-7 above",
            &middle_joined,
            crossing,
        ),
        (
            "probe split at its middle, 2.1e-7 above",
            &middle_kept,
            joint,
        ),
        (
            "probe from its top's second line, 1.5e-7 above",
            &wrap_joined,
            crossing,
        ),
        (
            "probe from its top's second line, 2.1e-7 above",
            &wrap_kept,
            joint,
        ),
        ("probe's top in three, in line", &row_in_line, joint),
        (
            "probe's top in three, a pole averaged off the line",
            &row_averaged,
            crossing,
        ),
        (
            "probe's top in three, a knot left at 1",
            &row_reaching,
            crossing,
        ),
    ] {
        let made = profile.made();
        let placed = place(
            sweeping(),
            &path,
            SketchPlane::Xz,
            SketchPlane::Face(frame),
            &made.regions[0],
            SweepOrientation::Follow,
        )
        .unwrap_or_else(|e| panic!("{what}: the core refused: {}", e.message()));
        let faces = k.make_faces(&made.faces(SketchPlane::Face(frame))).unwrap();
        k.sweep_along(
            &faces.shape,
            &placed.path,
            SweepOrientation::Follow,
            placed.placement,
        )
        .unwrap_or_else(|e| {
            panic!(
                "{what}: placed {}, the kernel refused: {} ({:?})",
                placed.placement,
                e.message(),
                e.cause()
            )
        });
        assert!(
            (placed.placement - want).abs() <= 1e-9,
            "{what}: {} for {want}",
            placed.placement
        );
    }
}

#[test]
fn a_profile_corner_on_an_arcs_axis_is_refused_by_the_core_as_occt_cant_build_it() {
    // The rule's probes (docs/ports/sweep.md, section 7, Fable's ruling): a profile corner of
    // only 1e-3 rad at (3, 0), on the axis of the quarter arc r 3, and a half disc whose arc
    // meets its diameter at a right angle there. OCCT builds neither right, swept along the
    // arc as the core would send it: it throws on the first and makes the second invalid. So
    // the rule isn't narrowed: the core refuses both, naming the corner on the axis.
    let t = libm::tan(5e-4);
    let mut shallow = Draw::new();
    shallow.polygon(&[
        (3.0, 0.0),
        (3.0 - 2.0 * t, 2.0),
        (-1.0, 2.0),
        (-1.0, -2.0),
        (3.0 - 2.0 * t, -2.0),
    ]);
    let mut half = Draw::new();
    let (c, a, b) = (
        half.point(1.0, 0.0),
        half.point(3.0, 0.0),
        half.point(-1.0, 0.0),
    );
    half.arc(&c, &a, &b);
    half.line(&b, &a);
    let path = quarter(3.0, false);
    let chain = path.chain().unwrap();
    let mut k = kernel();
    for (what, profile) in [("shallow", &shallow), ("half disc", &half)] {
        let made = profile.made();
        let refused = place(
            sweeping(),
            &chain,
            SketchPlane::Xz,
            SketchPlane::Xy,
            &made.regions[0],
            SweepOrientation::Follow,
        )
        .unwrap_err();
        assert!(
            refused
                .message()
                .starts_with("the profile's corner at point ")
                && refused.message().contains(" touches the axis of arc "),
            "{what}: {}",
            refused.message()
        );
        // The path as the core would send it, from the origin up.
        let sent = SweepPath {
            plane: SketchPlane::Xz,
            curves: vec![Curve::Arc {
                center: [3.0, 0.0],
                start: [0.0, 0.0],
                end: [3.0, 3.0],
                radius: 3.0,
                start_angle: PI,
                end_angle: PI / 2.0,
            }],
        };
        let faces = k.make_faces(&made.faces(SketchPlane::Xy)).unwrap();
        let Err(e) = k.sweep_along(&faces.shape, &sent, SweepOrientation::Follow, 0.0) else {
            panic!("{what}: OCCT built it");
        };
        match what {
            "shallow" => assert!(
                e.cause().is_some_and(|c| c.contains("zero norm")),
                "{what}: {} {:?}",
                e.message(),
                e.cause()
            ),
            _ => assert_eq!(
                e.code(),
                ErrorCode::InvalidResult,
                "{what}: {}",
                e.message()
            ),
        }
    }
}
